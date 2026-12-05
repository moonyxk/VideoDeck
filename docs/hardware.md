# Hardware

## Stream Deck
- Direkte HID-Steuerung über `elgato-streamdeck` / `hidapi`.
- Linux: udev-Regel nötig (`70-streamdeck.rules`, Vorlage aus WirelessStreamDeck).
- Gerät ist exklusiv: Elgato-Software oder WirelessStreamDeck-App dürfen es nicht gleichzeitig öffnen (Spike S9).

## Video-Eingänge
- UVC-Webcams und HDMI→USB-Capture-Cards (erscheinen als UVC; Spike S4).
- Lokaler Smoke-Test am 2026-12-05: verfügbare UVC-Kamera konnte einen Frame bei 320×180 liefern.
- Geräte-Test **„1080p FHD Camera“** (`2B7E:C668`, Windows `usbvideo`) am 2026-12-05:
  - advertised modes: MJPEG 1920×1080@30, YUYV 1920×1080@5.
  - reale Lieferung im aktuellen Raum: Roh-MJPEG 90 Frames / 9,042 s = **10,0 fps**; MJPEG→RGBA 90 Frames / 9,044–9,076 s = **9,9–10,0 fps**, maximal 144,3 ms zwischen Frames.
  - DirectShow/FFmpeg-Bestätigung: 50 MJPEG-Frames / 5,10 s = **9,8 fps** bei gemeldetem 30/1-Modus.
  - Kamera meldet Auto-Exposure `-6` (Automatic); Ausschalten von Backlight Compensation änderte den Messwert nicht (60 Rohframes in 6,029 s = 10,0 fps). Der 10-fps-Wert ist daher Kamera-/Belichtungseigenschaft dieser Umgebung, nicht Decode-Engpass.
  - Vollständiger Pipeline-Test: 90 Ausgabeframes 1920×1080@30 in MKV; 30–31 eindeutige Kamera-Frames wurden korrekt wiederverwendet. `ffprobe` bestätigte 1920×1080, 30/1, 90 Frames.
- Nicht in v1: Blackmagic DeckLink und andere Karten mit eigenem SDK.
- Windows-Monitor-Capture über DXGI Desktop Duplication ist implementiert; der lokale 320×180-Smoke-Test bestand.

## Ausgänge
- HDMI = Vollbild auf zweitem Monitor (Spike S7).
- Virtuelle Kamera: Windows (Spike S1), Linux `v4l2loopback` (Spike S2).
- Aufnahme in MKV über externes FFmpeg (Spike S8); 16×16 ffprobe-Smoke-Test bestand.
