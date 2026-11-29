# Build and package daedalus (or one edition) for Windows (x64). Run in PowerShell
# on Windows with the Rust MSVC toolchain (Visual Studio Build Tools).
#   dist\<app>-<ver>-windows-x64.zip           portable: exe + icon + README
#   dist\<app>-<ver>-windows-x64-setup.exe     installer, when Inno Setup (iscc) is installed
# <app> = daedalus or daedalus-<slug> (packaging\editions.tsv).
# Signing (optional): $env:WINDOWS_SIGN_PFX = path to .pfx, $env:WINDOWS_SIGN_PASSWORD
# Usage: .\scripts\package-windows.ps1 [-Edition <slug>] [-NoBuild]   ($env:EDITION works too)
param([string]$Edition = $env:EDITION, [switch]$NoBuild)
# This repo's edition unless another is asked for.
if (-not $Edition) { $Edition = 'web' }
$ErrorActionPreference = 'Stop'

$Root = Split-Path -Parent $PSScriptRoot
if ($Edition) {
    $Row = Get-Content (Join-Path $Root 'packaging\editions.tsv') |
        Where-Object { $_ -notmatch '^#' -and ($_ -split "`t")[1] -eq $Edition } | Select-Object -First 1
    if (-not $Row) { throw "unknown edition '$Edition' (see packaging\editions.tsv)" }
    $F = $Row -split "`t"
    $App = "daedalus-$Edition"; $Product = $F[2]; $AppId = $F[3]; $Accent = $F[4]
    $Bin = "daedalus-$Edition"; $Features = @('--no-default-features', '--features', "edition-$Edition")
    $InstallerId = "daedalus-$Edition"
} else {
    $App = 'daedalus'; $Product = 'Daedalus'; $AppId = 'dev.daedalus.IDEA'
    $Bin = 'daedalus'; $Features = @(); $InstallerId = ''
}
$Cargo = Get-Content (Join-Path $Root 'Cargo.toml') -Raw
if ($Cargo -notmatch '(?ms)^\[workspace\.package\].*?^version\s*=\s*"([^"]+)"') { throw 'version not found in Cargo.toml' }
$Version = $Matches[1]
$Dist = Join-Path $Root 'dist'
New-Item -ItemType Directory -Force -Path $Dist | Out-Null

if (-not $NoBuild) {
    cargo build --profile dist -p daedalus-app --target x86_64-pc-windows-msvc @Features
    if ($LASTEXITCODE -ne 0) { throw 'cargo build failed' }
    $Built = Join-Path $Root 'target\x86_64-pc-windows-msvc\dist\daedalus.exe'
    if ($Bin -ne 'daedalus') { Copy-Item $Built (Join-Path $Root "target\x86_64-pc-windows-msvc\dist\$Bin.exe") -Force }
}
$Exe = Join-Path $Root "target\x86_64-pc-windows-msvc\dist\$Bin.exe"
if (-not (Test-Path $Exe)) { throw "missing $Exe (build first)" }

# The repo's own edition uses its committed brand icon; another edition gets
# the logo in its accent (needs Python + Pillow), the committed icon otherwise.
$Ico = Join-Path $Root 'packaging\icons\daedalus.ico'
$Own = Join-Path $Root 'packaging\icons\EDITION'
if ($Edition -and (Test-Path $Own) -and ((Get-Content $Own -Raw).Trim() -eq $Edition)) {
    # the repo's own edition: committed v2 brand icon
} elseif ($Edition) {
    $IconDir = Join-Path ([System.IO.Path]::GetTempPath()) "$App-icons"
    $py = Get-Command python -ErrorAction SilentlyContinue
    if ($py) { & $py.Source -I (Join-Path $Root 'scripts\make-icons.py') $Accent $IconDir $Edition | Out-Null }
    if ($py -and $LASTEXITCODE -eq 0 -and (Test-Path "$IconDir\daedalus.ico")) { $Ico = "$IconDir\daedalus.ico" }
    else { Write-Warning "Pillow missing; $Product uses the default icon" }
}

function Sign-File($Path) {
    if (-not $env:WINDOWS_SIGN_PFX) { return }
    $signtool = Get-Command signtool.exe -ErrorAction SilentlyContinue
    if (-not $signtool) { Write-Warning 'signtool.exe not found; not signed'; return }
    & $signtool.Source sign /f $env:WINDOWS_SIGN_PFX /p $env:WINDOWS_SIGN_PASSWORD `
        /fd SHA256 /tr http://timestamp.digicert.com /td SHA256 $Path
    if ($LASTEXITCODE -ne 0) { throw "signing $Path failed" }
}
Sign-File $Exe

# ---- portable zip ----------------------------------------------------------------
$Name = "$App-$Version-windows-x64"
$Stage = Join-Path ([System.IO.Path]::GetTempPath()) $Name
Remove-Item -Recurse -Force $Stage -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Path $Stage | Out-Null
$Ls = Join-Path (Split-Path $Exe) 'daedalus-ls.exe'
Copy-Item $Exe, $Ls, $Ico, (Join-Path $Root 'README.md') $Stage
$Zip = Join-Path $Dist "$Name.zip"
Remove-Item $Zip -ErrorAction SilentlyContinue
Compress-Archive -Path (Join-Path $Stage '*') -DestinationPath $Zip
Remove-Item -Recurse -Force $Stage
Write-Host "built $Zip"

# ---- installer (Inno Setup) ------------------------------------------------------
$Iscc = (Get-Command iscc.exe -ErrorAction SilentlyContinue).Source
if (-not $Iscc) {
    $Default = "${env:ProgramFiles(x86)}\Inno Setup 6\ISCC.exe"
    if (Test-Path $Default) { $Iscc = $Default }
}
if ($Iscc) {
    $Iss = Join-Path $Root 'packaging\windows\daedalus.iss'
    $Defs = @("/DAppVersion=$Version", "/DSourceExe=$Exe", "/DSourceLs=$(Join-Path (Split-Path $Exe) 'daedalus-ls.exe')", "/DOutDir=$Dist", "/DAppName=$Product",
        "/DExeName=$Bin.exe", "/DIconFile=$Ico", "/DOutBase=$Name-setup", "/DAppUserModelId=$AppId")
    if ($InstallerId) { $Defs += "/DAppIdStr=$InstallerId" }
    & $Iscc /Q @Defs $Iss
    if ($LASTEXITCODE -ne 0) { throw 'Inno Setup failed' }
    $Setup = Join-Path $Dist "$Name-setup.exe"
    Sign-File $Setup
    Write-Host "built $Setup"
} else {
    Write-Host 'skipped installer (Inno Setup not found: winget install JRSoftware.InnoSetup)'
}
