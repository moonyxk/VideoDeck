# Entscheidungen

Format: Datum – Entscheidung – Grund.

- 2026-12-04 – **v1-Umfang:** Program/Preview, Cut/Auto, Mix/Dip/Wipe, Macros. – Fokus auf Kern; Streaming/Audio/Multiview/DSK später.
- 2026-12-04 – **Stream Deck:** eigene direkte HID-Anbindung (`elgato-streamdeck`), kein ATEM-UDP-Protokoll. – Nutzerwunsch, gleiche Technik wie WirelessStreamDeck.
- 2026-12-04 – **Plattformen:** Windows + Linux. – Nutzerwunsch.
- 2026-12-04 – **Stack:** Rust, eframe/egui 0.37, fastframe Tag `v0.18.0`. – Konsistent mit WirelessStreamDeck.
- 2026-12-04 – **Sprache:** Deutsch für Doku und UI. – Nutzerwunsch/Konvention.
- 2026-12-04 – **HDMI-Ausgang:** Vollbild auf einem Monitor/HDMI-Anschluss; keine Capture-/Playback-Hardware (DeckLink) in v1. – Machbar ohne Spezialtreiber.
- 2026-12-05 – **Windows Virtual Camera:** eigene MF-Virtual-Camera mit COM-Media-Source-DLL ab Windows 11; DirectShow nur Fallback; keine OBS-Abhängigkeit. – Plattform-/Lizenz-/Lebenszyklusgrenzen.
- 2026-12-05 – **Linux Virtual Camera:** v4l2loopback `exclusive_caps=1`, YUYV, direkte V4L2-Ausgabe. – Browserkompatibilität; externes Kernel-Modul.
- 2026-12-05 – **NDI:** `grafton-ndi`, Runtime extern installiert und zur Laufzeit geladen. – SDK-Redistribution vorerst vermeiden.
- 2026-12-05 – **UVC:** `nokhwa` 0.10.11 als erster Adapter; eigene MF/V4L2-Schicht nur bei nachgewiesenem Latenz-/Hotplug-Problem.
- 2026-12-05 – **Screen Capture:** `windows-capture` unter Windows; `ashpd`/PipeWire unter Linux. – Native APIs statt Screenshot-Polling.
- 2026-12-05 – **Recording:** externer FFmpeg-Prozess, MKV default, Encoder zur Laufzeit; kein gebündeltes GPL/Non-Free-Binary. – Crash-Recovery und Lizenzgrenzen.
- 2026-12-06 – **Travis Windows 1809:** Tests von `vd-app` und `vd-inputs` werden dort ausgelassen; GitHub Actions führt sie vollständig auf `windows-latest` aus. – Das Travis-Image enthält keine GUI-/Multimedia-Komponenten und damit nicht die von diesen Test-Binaries benötigten Media-Foundation-DLLs.
