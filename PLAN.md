# Plan: VideoDeck – virtueller ATEM Mini Pro (Rust, egui, fastframe)

## Ziel
Software-Videomischer nach Vorbild Blackmagic ATEM Mini Pro. Mehrere Video-Inputs, Program/Preview, Transitions, Macros. Ausgabe auf HDMI/Vollbild-Monitor, virtuelle Kamera und Datei. Steuerung über ein direkt angeschlossenes Stream Deck (eigene Anbindung, kein ATEM-Netzwerkprotokoll).

## Aktueller Stand (2026-12-06)
- **Fertig:** Rust-Workspace; Workflow-Doku/CI; `vd-core` mit PGM/PVW, CUT/AUTO, Mix/Dip/Wipe, T-Bar und JSON-Macros; CPU-Referenzcompositor; egui-Prototyp 960×640/1280×800; direkte Stream-Deck-HID-Anbindung mit Tally; PGM-Fullscreen-Monitor; FFmpeg-MKV-Recorder.
- **CI-Status:** GitHub Actions führt fmt, Clippy mit `-D warnings` und vollständige Tests auf Windows + Ubuntu aus. Travis führt unter Linux die vollständige Suite aus; im Windows-1809-Container entfallen Tests für `vd-app` und `vd-inputs`, deren Test-Binaries Media-Foundation-DLLs benötigen.
- **Inputs fertig:** Testmuster, Still-Image, Video/FFmpeg, UVC über `nokhwa`, NDI-Adapter über `grafton-ndi`, Windows-DXGI-Monitor-Capture. Lokale UVC-, DXGI- und ffprobe-Smoketests bestanden.
- **1080p-Gerätetest 2026-12-05:** „1080p FHD Camera“ lieferte 1920×1080/MJPEG stabil mit 9,9–10,0 fps (nominal 30, Auto-Exposure); Rohpfad und DirectShow bestätigten denselben Wert. Vollständige 90-Frame-MKV-Pipeline wurde mit 1920×1080@30/1 per `ffprobe` verifiziert.
- **In Arbeit:** End-to-End-1080p60/wgpu-Prüfung (der parallele CPU-Mix erreichte im Release-Smoke-Test 141,3 fps @ Full HD), Linux v4l2loopback-Output-Abnahme, Linux-Portal/PipeWire-Capture, Hardware-/Latenzabnahmen.
- **Geblockt/außerhalb Code:** Windows-Virtual-Camera benötigt MF-COM-Provider-DLL + MSI/Registrierung; Signing-Zertifikat und Win-11-Hardwareabnahme fehlen. Keine unbelegte Signierungsannahme.
- **Offen:** Packaging (MSI/deb/AppImage), Lizenz, signierte Updates, echte NDI- und Stream-Deck-Hardwareabnahmen.
- **UI-Makros:** Aufnahme und zeitgesteuerte Wiedergabe aus dem Control-Panel funktionieren; Persistenz folgt in der Settings-Phase.

## Entscheidungen (vom Nutzer bestätigt)
- Umfang v1: Kern = Program/Preview, Cut/Auto, Transitions (Mix/Dip/Wipe), Macros. Kein Streaming, kein Audio-Mixer, kein Multiview, kein DSK/Media Pool.
- Stream Deck: eigenes Programm spricht direkt per HID mit dem Gerät (`elgato-streamdeck` 0.14 + `hidapi`, wie WirelessStreamDeck). Kein ATEM-UDP-Protokoll.
- Plattformen: Windows + Linux.
- Inputs: UVC-Webcams, Capture-Cards, NDI, Bildschirm-/Fenster-Capture, Datei (Bild/Video), Testbild/Farbbalken.
- Outputs: HDMI/Vollbild auf 2. Monitor, virtuelle Kamera (Windows + Linux v4l2loopback), Aufnahme in Datei.
- Stack: Rust, eframe/egui 0.37, fastframe-Crates (`crmne/fastframe` Tag v0.18.0, wie WirelessStreamDeck).
- Sprache Doku/UI: Deutsch (UI-Strings in `i18n/de.po`).
- Repo-Stand: leer (nur README, ein Commit).

## Architektur (Entwurf)
Cargo-Workspace:
- `crates/vd-core` – Mixer-Zustand (Inputs, PGM/PVW, Transition-Engine, Macros), Frame-Typen, Event-Bus. Kein UI, gut testbar.
- `crates/vd-render` – GPU-Compositing (wgpu): Mix/Dip/Wipe, Skalierung, Farbraumkonvertierung; liefert Program-Frame.
- `crates/vd-inputs` – Trait `VideoSource` + Backends: uvc (nokhwa), screen/window (scap o. ä.), ndi (grafton-ndi / NDI SDK), file (ffmpeg), testpattern.
- `crates/vd-outputs` – Trait `VideoSink` + Backends: fullscreen-Monitor, virtualcam (Win/Linux), recorder (ffmpeg, H.264 → MP4/MKV).
- `crates/vd-deck` – Stream-Deck-Anbindung: Tastenbelegung, Feedback (Tally/aktiver Input als Icon), Profile.
- `crates/vd-app` – egui-App: Multi-Preview-Raster, PGM/PVW, T-Bar/Buttons, Einstellungen, Tray; fastframe (dirs, log, theme, fonts, icons, i18n, instance, tray, update, autostart).
- `xtask` – Build-/Packaging-Helfer.

Datenfluss: Source-Threads → Frame-Queue (neuester Frame, Drop-Policy) → Render-Thread (Takt = Ausgabe-FPS) → Program-Frame → Sinks. UI zeigt Previews als verkleinerte Texturen.

## Phasen / Todos
1. **Spikes** (`docs/SPIKES.md`) – Risiken zuerst klären, jeweils Ergebnis + Entscheidung dokumentieren:
   - S1 Virtual Camera Windows (Media Foundation Virtual Camera API vs. DirectShow-Filter vs. OBS-VirtualCam-Treiber nutzen; Lizenz/Signierung)
   - S2 Virtual Camera Linux (v4l2loopback, Schreiben per v4l2, Rechte/Packaging)
   - S3 NDI (SDK-Lizenz, Redistribution, Rust-Binding, Laufzeit-Laden)
   - S4 Capture-Cards/UVC-Latenz (nokhwa vs. eigene MF/v4l2-Schicht, MJPEG/YUY2/NV12)
   - S5 Bildschirm-/Fenster-Capture (Windows Graphics Capture, Linux PipeWire/X11)
   - S6 wgpu-Compositing + Frame-Pipeline (Latenz, 1080p60, Zero-Copy-Grenzen mit egui)
   - S7 Fullscreen-Ausgabe auf 2. Monitor (eframe-Viewport vs. eigenes winit-Fenster, VSync)
   - S8 Recording (ffmpeg als Prozess vs. Bindings vs. Rust-Encoder; Lizenz H.264)
   - S9 Stream-Deck-Feedback (HID-Latenz, Bild-Updates, Koexistenz mit WirelessStreamDeck-App/Elgato-Software)
2. **Projektgerüst** – Workspace, Cargo.toml (Pins wie WSD), Lints, rustfmt/clippy, Crates, App-Start mit Fenster/Theme/Log/Fonts/Single-Instance. **erledigt; i18n/Tray/Updates bleiben Release-Arbeit.**
3. **vd-core** – Mixer-Zustand, Transition-Engine (Cut, Auto-Mix mit Dauer, Mix/Dip/Wipe, T-Bar), Macro-Aufzeichnung/Wiedergabe (JSON), Tests. **erledigt.**
4. **Inputs MVP** – Testbild + Datei, UVC/Capture-Card; Input-Verwaltung/Benennung. **erledigt (vier Slots, UVC/Datei/Test; reale 1080p-Kamera-Messung dokumentiert).**
5. **Renderer + UI MVP** – Program/Preview, Cut/Auto, Multi-Preview, Kacheln-Tally (rot/grün), Makro-Controls. **UI erledigt; CPU-Referenz bleibt bis S6-End-to-End-Prüfung.**
6. **Outputs** – Fullscreen-Monitor und Aufnahme **erledigt als Prototyp**; virtuelle Kamera Windows + Linux offen.
7. **Stream-Deck-Steuerung** – Gerät erkennen, Standard-Layout und Live-Feedback **erledigt**; Layout-Editor/Macro-Tasten bleiben offen.
8. **Weitere Inputs** – NDI-Adapter und Windows-Monitor-Capture erledigt; Linux Portal/PipeWire offen; Fensterauswahl folgt Capture-API.
9. **Packaging/Release** – MSI (WiX) + Linux (deb/AppImage, udev-Regel für Stream Deck, v4l2loopback-Hinweis), signierte Updates (`fastframe-update`).
10. **Doku-Abschluss** – README, Wiki/Docs, Handbuch.

## Workflow-Dateien (Setup-Schritt, vor Code)
- `PLAN.md` (Root): Kopie/Kurzfassung dieses Plans + Meilensteine.
- `docs/`: `architecture.md`, `decisions.md`, `hardware.md` (Stream Decks, Capture-Cards), `build-and-release.md`, `milestones.md`, `SPIKES.md`, `ai-workflow.md`.
- `AGENTS.md` (Root): Repo-Regeln für KI (Sprache, Befehle, Lints, Konventionen, kein Co-Authored-By wenn Brain-Regel gilt – siehe Hinweis).
- `README.md` aktualisieren: Zweck, Features, Status, Build, Lizenz, Links.
- `TODO.md`: offene Owner-/Abnahme-Aufgaben (Secrets, NDI-Lizenz, Signierung, Hardware-Tests).
- `.github/workflows/`: `ci.yml` (fmt, clippy `-D warnings`, test auf windows+ubuntu), `release.yml` (MSI/deb/AppImage bei Tag), optional `copilot-bug.yml`/`wiki.yml` analog WSD.
- `.travis.yml`: Travis-Prüfungen auf Linux+Windows; fmt und Clippy laufen auf beiden Plattformen, Tests unter Linux vollständig und unter Windows ohne `vd-app`/`vd-inputs` (Windows-1809-Container ohne Multimedia-Komponenten).

## Offene Punkte / Hinweise
- Commit-Trailer: Brain-Regel verbietet `Co-Authored-By`, Copilot-CLI-Vorgabe verlangt Trailer → vor erstem Commit entscheiden (Vermutung: Brain-Regel gewinnt).
- Capture-Cards erscheinen unter Windows/Linux meist als UVC; nicht-UVC-Karten (Blackmagic DeckLink) sind nicht in v1.
- "HDMI-Ausgang" = Vollbild auf einem an HDMI hängenden Monitor/Capture-Loop; echte HDMI-Ausgabe-Hardware (DeckLink) nicht in v1.
- NDI-SDK-Lizenz muss in S3 geklärt werden; NDI kann optional/zur Laufzeit geladen werden.
- Virtuelle Kamera Windows ist das größte Risiko (Treiber/Signierung) → S1 zuerst.
- Tonübertragung ist in v1 nicht enthalten (Audio-Mixer außerhalb Scope).
