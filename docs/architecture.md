# Architektur

Stand: Prototyp plus Zielarchitektur (siehe [PLAN.md](../PLAN.md)).

## Crates
| Crate | Aufgabe |
|---|---|
| `vd-core` | Mixer-Zustand (Inputs, Program/Preview), Frame-Format, Transition-Engine (Cut, Auto, Mix/Dip/Wipe, T-Bar), Macros. Kein UI/GPU/Hardware. |
| `vd-render` | Getesteter CPU-Referenzkompositor; danach wgpu-Compositing, Skalierung, YUV→RGB, Transition-Shader. |
| `vd-inputs` | Trait `VideoSource`; Testbild/Still/FFmpeg, UVC (`nokhwa`), optionale NDI-Runtime (`grafton-ndi`), Windows-DXGI-Screen-Capture. |
| `vd-outputs` | Trait `VideoSink`; Recorder über FFmpeg und Linux-v4l2loopback-Pfad (Fullscreen als egui-Viewport im App-Prozess). |
| `vd-deck` | Stream-Deck-HID: Erkennung, Tastenmapping, rotes PGM-/grünes PVW-Feedback. |
| `vd-app` | egui/eframe-Control-Surface, Inputwahl, fastframe (dirs, log, fonts, instance), Fullscreen-Ausgabe und Recorder-UI. |
| `xtask` | Geplanter Build-/Packaging-Helfer. |

## Datenfluss
```
Aktuell: SourceRead in `SourcePump`-Worker (DXGI besitzt zusätzlich eigenen DXGI-Thread)
   → neuester Frame pro Input → paralleler CPU-Referenzrenderer
   → Program-Frame → Sinks (Fullscreen, VirtualCam, Recorder)
UI: Preview-Texturen (verkleinert) ; Deck: Zustandsänderungen ↔ vd-core
```
- Steuerung (UI oder Stream Deck) wirkt über Befehle auf `vd-core`.
- Jede Source läuft in einem `SourcePump`-Worker; nur der neueste Frame bleibt sichtbar.
- Frames werden aktuell in Preview-Auflösung RGBA verarbeitet. 1080p60/wgpu ist offen.

## Mini-Pro-Vorbild (v1-Umfang)
Mehrere Inputs, Program/Preview, Cut/Auto, Transitions Mix/Dip/Wipe, Macros. Ausgeschlossen in v1: Streaming, Audio-Mixer, Multiview-Ausgabe, DSK, Media Pool, ATEM-Netzwerkprotokoll.
