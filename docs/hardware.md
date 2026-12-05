# Hardware

## Stream Deck
- Direkte HID-Steuerung über `elgato-streamdeck` / `hidapi`.
- Linux: udev-Regel nötig (`70-streamdeck.rules`, Vorlage aus WirelessStreamDeck).
- Gerät ist exklusiv: Elgato-Software oder WirelessStreamDeck-App dürfen es nicht gleichzeitig öffnen (Spike S9).

## Video-Eingänge
- UVC-Webcams und HDMI→USB-Capture-Cards (erscheinen als UVC; Spike S4).
- Lokaler Smoke-Test am 2026-12-05: verfügbare UVC-Kamera konnte einen Frame bei 320×180 liefern.
- Nicht in v1: Blackmagic DeckLink und andere Karten mit eigenem SDK.
- Windows-Monitor-Capture über DXGI Desktop Duplication ist implementiert; der lokale 320×180-Smoke-Test bestand.

## Ausgänge
- HDMI = Vollbild auf zweitem Monitor (Spike S7).
- Virtuelle Kamera: Windows (Spike S1), Linux `v4l2loopback` (Spike S2).
- Aufnahme in MKV über externes FFmpeg (Spike S8); 16×16 ffprobe-Smoke-Test bestand.
