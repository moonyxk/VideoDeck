# Build und Release

## Lokal
```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo run -p vd-app
```
Linux benötigt u. a. `libudev-dev`, `libhidapi-dev`/`libusb`, `libv4l-dev`, Clang/libclang, X11/Wayland/PipeWire-Entwicklungspakete und NASM (siehe `ci.yml`).

## CI
- `.github/workflows/ci.yml`: fmt, clippy (`-D warnings`), Tests auf Windows und Ubuntu.
- `.travis.yml`: fmt und Clippy (`-D warnings`) auf Linux und Windows; vollständige Tests auf Linux. Travis' Windows-Server-1809-Image enthält keine GUI-/Multimedia-Komponenten. Die Test-Binaries von `vd-app` und `vd-inputs` importieren `mf.dll`, `mfreadwrite.dll` und `mfplat.dll`; diese Tests werden deshalb im Travis-Windows-Container ausgelassen. GitHub Actions führt die vollständige Windows-Testsuite auf `windows-latest` aus. Der Travis-Windows-Job verwendet die MSVC-Toolchain, damit aktuelle Windows-Crates nicht vom fehlenden GNU-Werkzeug `dlltool.exe` abhängen.
- `.github/workflows/release.yml`: bei Tag `v*` Release-Binaries bauen und als Artefakte anhängen. MSI/deb/AppImage folgen mit Phase „Packaging“.
- FFmpeg wird nicht gebündelt. Aufnahme benötigt eine vom Nutzer installierte H.264-fähige FFmpeg-Version.
- Windows: `install.ps1` kann FFmpeg per WinGet prüfen/installieren. VideoDeck extrahiert dieselbe eingebettete Datei in das App-State-Verzeichnis und startet sie bei Bedarf versteckt mit `-Background -Json`; Abschluss steht in `status.json`.
- Die NDI-Runtime wird nicht gebündelt. `NDI_RUNTIME_DIR_V6` kann den Pfad angeben.

## Geplant
- Windows: MSI (WiX), signierte Updates (`fastframe-update`).
- Linux: deb/AppImage, udev-Regel, Hinweis auf `v4l2loopback`.
