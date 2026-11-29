# Packaging

How to build installable packages. Architecture: [[Architecture]] · deps: [[Dependencies]].

Version comes from `[workspace.package] version` in `Cargo.toml` — bump it there only.
Builds use the `dist` profile (release + `codegen-units = 1` + stripped symbols).

| OS | Command (run on that OS) | Output in `dist/` |
|---|---|---|
| Linux | `scripts/package-linux` | `.tar.gz` (with `install.sh`, to `~/.local`), `.deb`, `.AppImage` if `appimagetool` is installed |
| macOS | `scripts/package-macos` | universal (Apple Silicon + Intel) `.app` in `.dmg` and `.zip` |
| Windows | `.\scripts\package-windows.ps1` | portable `.zip`, `-setup.exe` if Inno Setup is installed |

`--no-build` / `-NoBuild` repackages the last build.

**Editions:** `EDITION=<slug>` (Windows: `-Edition <slug>`) packages one of the 15 editions from `packaging/editions.tsv`, with its own name, command (`daedalus-<slug>`), app ID, accent icon and installer ID, so editions install side by side. `scripts/build-editions [--package] [slugs…]` builds them one after another. See [[Editions]].

## All three at once: GitHub Actions
`.github/workflows/release.yml` builds, tests and packages on real Linux (Ubuntu 22.04), macOS 15 and Windows machines.
- **Run it by hand:** Actions › release › Run workflow → packages appear as artifacts. The `editions` box limits the matrix (e.g. `rust,go`; `default` = all-languages build); the full run is 16 builds × 3 systems.
- **Publish:** `git tag v0.2.0 && git push --tags` → a GitHub release with all packages and `SHA256SUMS.txt`.
- Needs a GitHub repository (none is set up yet).

## Signing (optional)
Unsigned builds work, but users see warnings (macOS: right-click › Open the first time; Windows: SmartScreen "More info › Run anyway").
- **macOS:** secrets `MACOS_CERT_P12` (base64 Developer ID .p12), `MACOS_CERT_PASSWORD`, `MACOS_SIGN_IDENTITY`. Locally: `MACOS_SIGN_IDENTITY=… MACOS_NOTARY_PROFILE=… scripts/package-macos`.
- **Windows:** secrets `WINDOWS_SIGN_PFX_BASE64`, `WINDOWS_SIGN_PASSWORD`.

## Files
- `packaging/icons/` — app icon (SVG, PNG 16–1024, `.ico`), made by `scripts/make-icons.py` from the in-app logo.
- `packaging/linux/dev.daedalus.IDEA.desktop` — menu entry.
- `packaging/macos/Info.plist` — bundle template (`@VERSION@` filled in).
- `packaging/windows/daedalusIDEA.iss` — Inno Setup installer (per-user, optional desktop icon and PATH entry).

## Known gaps
- The Windows `.exe` has no embedded icon (needs a resource crate such as `winres` — not approved); the installer and shortcuts use the `.ico`.
- The window icon at runtime is still egui's default.
- macOS and Windows builds have not been compiled yet (no such machine here); the first CI run is their first build.
