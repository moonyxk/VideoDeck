# VideoDeck

Virtueller Videomischer nach Vorbild des **Blackmagic Design ATEM Mini Pro**. Rust, egui und fastframe; direkte Steuerung über ein angeschlossenes **Stream Deck**.

> Status: **funktionierender Desktop-Prototyp**, noch keine Release-/Hardwareabnahme. Die virtuelle Kamera unter Windows und Linux-Screen-Capture über PipeWire sind nicht abgeschlossen. Stand/Restarbeiten: [PLAN.md](PLAN.md) und [TODO.md](TODO.md).

## Im Prototyp vorhanden
- Program/Preview, `CUT`, `AUTO`, T-Bar und Mix/Dip/Wipe
- vier konfigurierbare Inputs: Testbild, UVC/Webcam/Capture-Card, NDI, Bilddatei/FFmpeg-Video, Windows-DXGI-Monitor-Capture
- Borderless-Fullscreen-Programausgabe auf wählbarem Monitor
- Aufnahme des Program-Out über externes FFmpeg nach MKV
- Makro-Aufnahme und zeitversetzte Wiedergabe direkt in der UI
- direktes Stream-Deck-HID mit PGM/PVW-Tally und Keys für Inputs, CUT/AUTO/MIX/DIP/WIPE
- JSON-Transitions/Macros im `vd-core`

## Noch offen
- Windows Virtual Camera (Media-Foundation-COM-Provider, Installation/Signierung)
- Linux Virtual Camera / v4l2loopback und Linux-Screen-Capture über Portal/PipeWire
- Linux v4l2loopback ist als FFmpeg-YUYV-Pfad integriert, aber noch nicht auf realer v4l2loopback-Hardware abgenommen
- wgpu/1080p60-End-to-End; aktuell paralleler CPU-Referenzpfad in Preview-Auflösung
- Hardware-/Latenzabnahmen, GPU-Encoding-Set, Packaging und Lizenz
- Audio, Streaming, Multiview, DSK und Media Pool sind ausdrücklich außerhalb v1

## Voraussetzungen
- Rust stable; FFmpeg mit H.264-Encoder für Aufnahme/Datei-Input
- Windows 11: Hardwarekameras nutzen Media Foundation
- Linux: libudev/HID/V4L2-Entwicklungspakete; v4l2loopback wird extern installiert
- NDI: separat installierte NDI-6-Runtime; wird zur Laufzeit geladen

Unter Windows kann VideoDeck FFmpeg im Hintergrund per WinGet installieren. Derselbe Installer ist auch direkt nutzbar:

```powershell
.\install.ps1 -Background -Quiet -Json
.\install.ps1 -Action Check -Json
```

Wichtige Parameter: `-Action Install|Check`, `-Scope User|Machine`, `-PackageId`, `-Source`, `-Force`, `-TimeoutSeconds`, `-LogPath`, `-StatusFile`, `-Background`, `-Json`. Der Standard ist `Gyan.FFmpeg` aus der WinGet-Quelle.

## Entwicklung
```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo run -p vd-app
```

Die CI wird in `.github/workflows/ci.yml` und als Travis-Basis in `.travis.yml` auf Windows und Linux gespiegelt.

Optionale Smoke-Tests mit lokaler Hardware:
```powershell
cargo test -p vd-inputs captures_first_camera_frame --all-features -- --ignored
cargo test -p vd-inputs captures_first_monitor_frame --all-features -- --ignored
cargo test -p vd-outputs ffmpeg_recording_smoke_test -- --ignored
cargo test -p vd-app ui_capture -- --ignored
```

## Dokumentation
- [PLAN.md](PLAN.md) – Plan, aktueller Stand und Phasen
- [TODO.md](TODO.md) – offene Owner-/Abnahmeaufgaben
- [AGENTS.md](AGENTS.md) – Regeln für KI-Agenten
- [docs/](docs/) – Architektur, Design, Entscheidungen, Hardware, Build, [Spikes](docs/SPIKES.md)
