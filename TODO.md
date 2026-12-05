# TODO

Offene Aufgaben außerhalb des laufenden Codes (Owner, Abnahmen, Entscheidungen). Plan: [PLAN.md](PLAN.md).

## Entscheidungen
- [ ] Commit-Trailer: Brain-Regel (kein `Co-Authored-By`) vs. Copilot-CLI-Standard – vor erstem Commit klären.
- [ ] Lizenz des Projekts festlegen (`LICENSE`).
- [x] App-ID festgelegt: `io.github.moonyxk.VideoDeck`; Bundle/Packaging-Metadaten bleiben offen.
- [x] Travis-Linux-/Windows-Fehler in Clippy bzw. Windows-GNU-Toolchain behoben.
- [x] Travis-Windows-1809-Testfehler behoben: Media-Foundation-gebundene Tests aus dem Containerlauf ausgenommen; GitHub Actions deckt sie auf `windows-latest` ab.

## Spikes (siehe [docs/SPIKES.md](docs/SPIKES.md))
- [x] S1–S5 und S8 recherchiert/entschieden und dokumentiert.
- [ ] S1: MF-Virtual-Camera/COM-DLL implementieren und signed/unsigned auf sauberem Win-11 testen.
- [ ] S2: YUYV → v4l2loopback-Paket/Integration testen.
- [ ] S3: NDI-Runtime-Discovery und End-to-End-Quelle testen.
- [ ] S6: GPU-Compositor + 1080p60-Messung.
- [ ] S7: realen 2. Monitor, VSync/Tearing und Cursor testen.
- [ ] S8: NVENC/AMF/QSV/VAAPI/h264_mf-Encoder-Matrix, 60-Minuten-/Crash-Test.
- [ ] S9: Stream-Deck-Hardware, Hotplug, Linux-udev und Konfliktfälle.
- [ ] Makros als JSON laden/speichern (UI-Aufnahme/-Wiedergabe besteht bereits im Speicher).

## Owner / Release
- [ ] NDI-SDK-Lizenz und Redistribution klären (S3).
- [ ] Code-Signing-Zertifikat für Windows-Release/Virtual-Cam-Treiber (je nach S1).
- [ ] GitHub-Secrets/Variablen für Release und signierte Updates (`fastframe-update`) anlegen.
- [ ] FFmpeg-/NDI-Nachlizenz- und Attributionstexte für Release prüfen.
- [ ] MSI/deb/AppImage plus Linux-udev/v4l2loopback-Hinweise fertigstellen.

## Hardware-Abnahmen
- [ ] Stream Deck (HID-Feedback, Koexistenz mit Elgato-Software/WirelessStreamDeck).
- [ ] UVC-Capture-Card (HDMI → USB) auf Windows und Linux.
- [ ] Virtuelle Kamera in OBS, Zoom/Teams, Browser (Windows + Linux).
- [ ] Fullscreen-Ausgabe auf zweitem Monitor/HDMI.
- [ ] 1080p60-End-to-End-Latenz und Frame-Drops über reale Capture-Card messen.
- [x] „1080p FHD Camera“ bei 1920×1080 testen: Roh-/Decode-/DirectShow-Baseline und MKV-Pipeline abgeschlossen (real 9,9–10,0 fps bei nominal 30/1; Auto-Exposure).
- [ ] Falls 30 fps benötigt werden: Kamera-/Exposure-Steuerung um manuellen Exposure-Modus erweitern und unter besserer Beleuchtung erneut messen.
