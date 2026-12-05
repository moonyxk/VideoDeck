# Spikes

Zeitlich begrenzte Untersuchungen riskanter Themen. Pro Spike: Frage, Ergebnis, Entscheidung, Akzeptanz. Entscheidungen auch in [decisions.md](decisions.md).

| ID | Thema | Status | Priorität |
|---|---|---|---|
| S1 | Virtual Camera Windows | recherchiert; Implementierung offen | hoch |
| S2 | Virtual Camera Linux | YUYV/FFmpeg-Pfad implementiert; Hardwaretest offen | mittel |
| S3 | NDI | Adapter fertig; Runtime-End-to-End offen | mittel |
| S4 | UVC/Capture-Card-Latenz | Adapter + lokaler UVC-Smoke fertig; Capture-Card offen | hoch |
| S5 | Bildschirm-/Fenster-Capture | Windows/DXGI fertig; Linux Portal offen | mittel |
| S6 | wgpu-Compositing + Frame-Pipeline | CPU-Mix 141,3 fps @ Full HD gemessen; End-to-End offen | hoch |
| S7 | Fullscreen-Ausgabe 2. Monitor | Prototyp fertig; Hardwaretest offen | mittel |
| S8 | Recording | Prototyp fertig; Encoder-Matrix offen | mittel |
| S9 | Stream-Deck-Feedback | Prototyp fertig; Hardwaretest offen | mittel |

### S1 – Virtual Camera Windows
- **Frage:** Media Foundation Virtual Camera API, DirectShow-Filter oder OBS-Treiber?
- **Ergebnis (2026-12-05):** Zielpfad ist eine eigene Media-Foundation-Virtual-Camera mit kleiner COM-Media-Source-DLL ab Windows 11 Build 22000. `MFCreateVirtualCamera` benötigt die registrierte CLSID-DLL; Frame Server lädt sie als Local Service. DirectShow bleibt nur ein Windows-10-/Legacy-Fallback. Eine OBS-Abhängigkeit wird verworfen (GPL und Mehrinstanz-/Lebenszyklusrisiko).
- **Quellen:** [MFCreateVirtualCamera](https://learn.microsoft.com/en-us/windows/win32/api/mfvirtualcamera/nf-mfvirtualcamera-mfcreatevirtualcamera), [VCamSample Windows-10-Grenze](https://github.com/smourier/VCamSample/issues/11#issuecomment-2630260051), [LOCAL SERVICE / Frame Server](https://github.com/microsoft/Windows-Camera/issues/51#issuecomment-1652263785), [Virtual-Camera-Lebenszeit](https://github.com/smourier/VCamSample/issues/14#issuecomment-3024003452), [Microsoft-Sample](https://github.com/microsoft/Windows-Camera/tree/main/Samples/VirtualCamera), [Rust-Referenz](https://github.com/ganondorofu/deskport/tree/main/vcam/src).
- **Offen:** Signing/Smart-App-Control-/WDAC-Verhalten und reale Latenz sind nicht verifiziert. Kein Kernel-Treiber in v1.
- **Akzeptanz:** sauberes Win-11; DLL unter `C:\Program Files`; `MFCreateVirtualCamera(CurrentUser + Session)`; 1080p30 NV12/YUY2; sichtbar in Camera App, Chrome, OBS, Zoom/Teams (auch Remote-Empfang); zwei Consumer; Latenz; saubere Deinstallation.

### S2 – Virtual Camera Linux
- **Frage:** Ausgabepfad, Pixel-Format, Rechte und Packaging für v4l2loopback.
- **Ergebnis:** Modul mit `exclusive_caps=1`; Ausgabe YUYV (Chromium-kompatibel), nicht RGBA. Direkter V4L2-Schreibpfad; FFmpeg-v4l2 nur Fallback. Modul bleibt Distro-Abhängigkeit und wird nicht in AppImage gebündelt.
- **Stand:** FFmpeg-YUYV-Fallback ist unter Linux im `vd-outputs`-Sink verdrahtet; die direkte v4l2-Write-Variante und der reale Modul-/Browsertest folgen.
- **Quellen:** [v4l2loopback](https://github.com/umlaeute/v4l2loopback), [Chromium V4L2](https://chromium.googlesource.com/chromium/src/+/main/media/capture/video/linux/v4l2_capture_delegate.cc), [OBS V4L2-Ausgabe](https://github.com/obsproject/obs-studio/tree/master/plugins/linux-v4l2), [v4l2r](https://github.com/AdventuresInRust/v4l2r).
- **Akzeptanz:** Ubuntu 24.04 / 0.12.x und 0.15.x; 1080p30 YUYV zehn Minuten; `v4l2-ctl`, Chrome, Firefox, Zoom, OBS; Secure Boot; kein Consumer.

### S3 – NDI
- **Frage:** Lizenz, Redistribution, Rust-Binding und Laufzeitladung.
- **Ergebnis:** `grafton-ndi` 3.x, Laufzeitladung von `Processing.NDI.Lib.x64.dll` bzw. `libndi.so.6`; Runtime vom Nutzer installieren. Keine NDI-Binaries in v1 bundlen.
- **Stand:** Discovery, Receiver, RGBX/RGBA-Ausgabe und Input-Auswahl sind implementiert; eine NDI-Runtime war in der lokalen Umgebung nicht verfügbar.
- **Quellen:** [NDI-Lizenz](https://docs.ndi.video/all/developing-with-ndi/sdk/licensing.md), [Distribution](https://docs.ndi.video/all/developing-with-ndi/sdk/software-distribution), [grafton-ndi](https://github.com/GrantSparks/grafton-ndi), [NDI Receive](https://docs.ndi.video/all/developing-with-ndi/sdk/ndi-recv.md).
- **Blocker:** EULA-PDF und Linux-Redistribution nicht vollständig geprüft; NDI®-Attribution ist Pflicht; „NDI“ nicht im Produktnamen verwenden.
- **Akzeptanz:** Build ohne Runtime, klare Installationsmeldung; Runtime erkannt; 1080p60-UYVY senden/empfangen; `NDI_RUNTIME_DIR_V6`; About-Text.

### S4 – UVC/Capture-Card-Latenz
- **Frage:** `nokhwa` oder eigene MF/V4L2-Schicht?
- **Ergebnis:** v1 beginnt mit `nokhwa` 0.10.11, Raw-Frame-Zugriff und explizitem MJPEG-Decode. Bei nachgewiesenem Latenz-/Hotplug-Problem folgt eine eigene MF-Source-Reader- bzw. V4L2-Schicht.
- **Stand:** Adapter, Discovery, Input-Worker und 320×180-Smoke mit einer lokalen UVC-Kamera bestanden.
- **Geräte-Test 2026-12-05:** „1080p FHD Camera“ unterstützt MJPEG 1080p30 (YUYV 1080p5), lieferte aber in der aktuellen Auto-Exposure-Umgebung stabil 9,9–10,0 reale Frames/s. Rohdaten und MJPEG→RGBA ergaben praktisch denselben Wert; FFmpeg/DirectShow bestätigte 9,8 fps. Maximaler Frame-Abstand 144,3 ms, keine Stalls. Backlight Compensation aus blieb bei 10,0 fps. Der Test ist reproduzierbar und ignoriert in normalen CI-Läufen.
- **Pipeline-Test:** 90 Frames 1920×1080@30 wurden durch `SourcePump` und FFmpeg-Recorder als MKV geschrieben; 30–31 eindeutige Kamera-Frames wurden bei 10 Hz aktualisiert und im 30-Hz-Output wiederverwendet; `ffprobe` bestätigte 1920×1080, 30/1, 90 Frames.
- **Quellen:** [nokhwa](https://github.com/l1npengtul/nokhwa), [MF_LOW_LATENCY](https://learn.microsoft.com/en-us/windows/win32/medfound/mf-low-latency), [Source Reader](https://learn.microsoft.com/en-us/windows/win32/medfound/source-reader-attributes).
- **Akzeptanz:** NV12/YUY2- und MJPEG-HDMI-Dongle 30 Minuten; 1080p60; Drop-Counter, CPU und Latenz; unplug/replug; Windows 11 + Linux.

### S5 – Bildschirm-/Fenster-Capture
- **Frage:** Geeignete Windows-/Linux-API ohne Screenshot-Polling.
- **Ergebnis:** Windows `windows-capture` 2.x (WGC, DXGI-Fallback); Linux `ashpd` Portal + `pipewire`. `scap` nur als Referenz; `xcap` ist ungeeignet.
- **Stand:** DXGI-Monitor-Capture, Worker und lokaler 320×180-Smoke bestanden. Linux Portal/PipeWire ist offen.
- **Quellen:** [windows-capture](https://github.com/NiiightmareXD/windows-capture), [WGC](https://learn.microsoft.com/en-us/uwp/api/windows.graphics.capture.graphicscapturesession), [ScreenCast Portal](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.ScreenCast.html), [ashpd](https://docs.rs/ashpd/latest/ashpd/desktop/screencast/).
- **Akzeptanz:** Monitor/Fenster 1080p60; statischer Inhalt; UAC/Secure Desktop; GNOME/KDE/wlroots; Restore-Token beim zweiten Start; X11-Fallback.

### S6 – wgpu-Compositing + Frame-Pipeline
- **Frage:** Mix/Dip/Wipe als Shader, YUV→RGB, 1080p60, Upload, egui-Texturen, Drop-Policy.
- **Stand:** `vd-render` besitzt einen getesteten parallelen CPU-Referenzkompositor. Am 2026-12-05 lief der Release-Smoke-Test für 60 Full-HD-Mixes in 0,425 s (141,3 fps). Das misst nur Compositing, nicht Capture, Decode, egui-Upload oder GPU-Readback.
- **Entscheidung:** CPU-Pfad bleibt zunächst fallback/Referenz. wgpu wird nur verpflichtend, wenn End-to-End-1080p60 trotz parallelem Mix keine stabile Queue zeigt.
- **Akzeptanz:** Referenzpixel gleich, 1080p60 ohne wachsende Queue, gemessene End-to-End-Latenz, auslastungsgrenzierter Texture-Upload.

### S7 – Fullscreen-Ausgabe auf 2. Monitor
- **Frage:** eframe-Viewport vs. eigenes Fenster, Monitorwahl, VSync/Tearing.
- **Stand:** Prototyp nutzt `egui::show_viewport_immediate` + `with_monitor(index)` und Borderless Fullscreen; Esc/Close beendet. 640×360-Testsignal wird letterboxed hochskaliert.
- **Akzeptanz:** Monitor 2, VSync/Tearing beobachten, 1920×1080, Cursor ausblenden, Esc-Recovery.

### S8 – Recording
- **Frage:** FFmpeg-Prozess vs. Bindings; H.264-Lizenz, Hardware-Encoder, Container.
- **Entscheidung:** externer FFmpeg-Prozess, MKV default, Encoder zur Laufzeit; kein gebündeltes GPL/Non-Free-Binary. LGPL-Build bevorzugt.
- **Stand:** `vd-outputs` liefert RGBA→FFmpeg; die UI startet/stopt `target/recordings/*.mkv` und zeichnet das Prototypsignal auf.
- **Quellen:** [FFmpeg legal](https://ffmpeg.org/legal.html), [Media Foundation H.264](https://learn.microsoft.com/en-us/windows/win32/medfound/h-264-video-encoder), [OBS Format Guide](https://obsproject.com/kb/audio-video-formats-guide).
- **Akzeptanz:** 60 Minuten 1080p60 je Encoder; Crash-Recovery; VLC/Windows/Browser; Start ohne GPU; Lizenzinventar.

### S9 – Stream-Deck-Feedback
- **Frage:** HID-Latenz, Tally, Koexistenz mit Elgato/WirelessStreamDeck.
- **Stand:** `vd-deck` scannt direkt über `elgato-streamdeck`/`hidapi`; 0–3 = Inputs, danach CUT/AUTO/MIX/DIP/WIPE; PGM rot, PVW grün.
- **Akzeptanz:** Mini/MK2/XL, Hotplug, Linux-udev, Bildwechsel-Latenz, Exklusivitätskonflikte, Reconnect.
