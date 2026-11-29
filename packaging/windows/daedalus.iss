; Inno Setup script for daedalus. Built by scripts/package-windows.ps1:
;   iscc /DAppVersion=<ver> /DSourceExe=<path\exe> /DOutDir=<dist> [/DAppName= /DExeName=
;        /DIconFile= /DOutBase= /DAppUserModelId= /DAppIdStr=] daedalus.iss
; Each edition passes its own AppIdStr, so editions install side by side.
; Per-user install by default (no admin prompt); can be switched to all users.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef SourceExe
  #define SourceExe "..\..\target\dist\daedalus.exe"
#endif
#ifndef SourceLs
  #define SourceLs "..\..\target\dist\daedalus-ls.exe"
#endif
#ifndef OutDir
  #define OutDir "..\..\dist"
#endif
#ifndef AppName
  #define AppName "Daedalus"
#endif
#ifndef ExeName
  #define ExeName "daedalus.exe"
#endif
#ifndef IconFile
  #define IconFile "..\icons\daedalus.ico"
#endif
#ifndef OutBase
  #define OutBase "daedalus-" + AppVersion + "-windows-x64-setup"
#endif
#ifndef AppUserModelId
  #define AppUserModelId "dev.daedalus.IDEA"
#endif
#ifndef AppIdStr
  ; The all-languages build keeps its original id, so existing installs upgrade.
  #define AppIdStr "{{6B0F3C2E-6D1A-4E8B-9F2C-DAED0A1D5EA1}"
#endif

[Setup]
AppId={#AppIdStr}
AppName={#AppName}
AppVersion={#AppVersion}
AppPublisher=daedalus
DefaultDirName={autopf}\{#AppName}
DefaultGroupName={#AppName}
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir={#OutDir}
OutputBaseFilename={#OutBase}
SetupIconFile={#IconFile}
UninstallDisplayIcon={app}\{#ExeName}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=no

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "addtopath"; Description: "Add {#ExeName} to PATH"; Flags: unchecked

[Files]
Source: "{#SourceExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceLs}"; DestDir: "{app}"; DestName: "daedalus-ls.exe"; Flags: ignoreversion
Source: "{#IconFile}"; DestDir: "{app}"; DestName: "daedalus.ico"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion isreadme

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#ExeName}"; IconFilename: "{app}\daedalus.ico"; AppUserModelID: "{#AppUserModelId}"
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#ExeName}"; IconFilename: "{app}\daedalus.ico"; AppUserModelID: "{#AppUserModelId}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addtopath; Check: NeedsAddPath(ExpandConstant('{app}'))

[Run]
Filename: "{app}\{#ExeName}"; Description: "{cm:LaunchProgram,{#AppName}}"; Flags: nowait postinstall skipifsilent

[Code]
function NeedsAddPath(Dir: string): Boolean;
var
  Path: string;
begin
  if not RegQueryStringValue(HKCU, 'Environment', 'Path', Path) then
    Path := '';
  Result := Pos(';' + Uppercase(Dir) + ';', ';' + Uppercase(Path) + ';') = 0;
end;
