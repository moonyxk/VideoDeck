# AGENTS.md – Regeln für KI-Agenten in VideoDeck

VideoDeck ist ein virtueller Videomischer nach Vorbild des Blackmagic ATEM Mini Pro (Rust, egui, fastframe). Plan: [`PLAN.md`](PLAN.md). Doku: [`docs/`](docs/).

## Sprache
- Doku, UI-Texte, Commit-Nachrichten und Antworten: **Deutsch**. Code, Bezeichner, Befehle: Englisch.
- UI ist deutsch. Neue Strings bleiben bis zur i18n-Migration im Code; eine spätere `i18n/de.po` wird UTF-8 mit Edit-Tool gepflegt (nicht per PowerShell-Pipe).

## Workflow
1. Vor Arbeitsbeginn `PLAN.md`, `TODO.md` und relevante `docs/*` lesen.
2. Größere Features zuerst planen; riskante Themen als Spike in `docs/SPIKES.md` klären (Ergebnis + Entscheidung eintragen).
3. Entscheidungen mit Begründung in `docs/decisions.md`; Architekturänderungen in `docs/architecture.md`.
4. Nach jedem Schritt `PLAN.md` (Status) und `TODO.md` (offene Owner-/Abnahmeaufgaben) aktualisieren.
5. Relevante Doku im selben Change aktualisieren; `README.md` bei Nutzer-sichtbaren Änderungen.

## Struktur
```
crates/vd-core     Mixer-Zustand, Transitions, Macros (kein UI)
crates/vd-render   CPU-Referenzcompositor (wgpu folgt)
crates/vd-inputs   VideoSource-Trait + Backends
crates/vd-outputs  VideoSink-Trait + Backends
crates/vd-deck     Stream-Deck-Anbindung (HID)
crates/vd-app      egui/eframe-App
xtask              Build-/Packaging-Helfer
```
Alle sechs Crates existieren; `xtask` folgt in der Packaging-Phase.

## Befehle
```powershell
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features -- -D warnings
cargo test --workspace --all-features
cargo run -p vd-app
```

## Konventionen
- Stack: eframe/egui 0.37, fastframe-Crates `crmne/fastframe` Tag `v0.18.0`, `elgato-streamdeck` für Stream Decks.
- `egui::Id::new` ist deprecated → `egui::Id::NULL.with(...)`.
- `vd-core` bleibt frei von UI-, GPU- und Hardware-Abhängigkeiten und gut testbar.
- Plattformen: Windows + Linux. Plattformcode hinter `cfg` und Traits kapseln.
- Videopfad: nur neuester Frame zählt (Drop-Policy), nie blockierend auf Sources warten.
- Clippy muss mit `-D warnings` sauber sein.

## Grenzen
- Keine Secrets, Tokens oder Schlüssel committen.
- Kein `Co-Authored-By` in Commits (Vorgabe des Nutzers/Second Brain).
- Nichts erfinden; Unsicheres mit `(Vermutung)` kennzeichnen.
