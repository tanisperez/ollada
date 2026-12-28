# Windows packaging

| File | Purpose |
| --- | --- |
| `ollada.iss` | Inno Setup installer, for the current user, without administrator rights |
| `console.manifest`, `merge-manifest.ps1` | keep a double click from opening a console window |

`ollada.exe` is a console binary, so a terminal waits for `ollada --help` and reads its exit code.
`merge-manifest.ps1` runs after the release build and before packaging.

## Images

The installer adds Ollada to the "Open with" list of the images it opens and to the Default apps page
of Windows. It never makes itself the default: Windows only lets the user choose that. Its extensions
are the ones of `crates/ollada-core/src/format.rs`; a test of `ollada-core` compares both lists.

## Testing it

On Windows, with Inno Setup 6:

```powershell
cargo build --release
powershell -File packaging\windows\merge-manifest.ps1 target\release\ollada.exe
ISCC.exe /DAppVersion=0.1.0 /DSourceExe=%CD%\target\release\ollada.exe packaging\windows\ollada.iss
```
