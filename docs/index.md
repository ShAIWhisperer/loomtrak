---
title: LoomTrak Documentation
description: LoomTrak is a dual-engine retro tracker for FastTracker II XM and ProTracker MOD modules, built from scratch in Rust.
---

<div class="lt-hero" markdown>
<div class="lt-hero-copy" markdown>

# LoomTrak

**A dual-engine retro tracker for FastTracker II XM and ProTracker MOD modules — built from scratch in Rust.**

Play and edit XM and MOD songs in real time, design instruments and samples,
arrange with a non-destructive Pattern Matrix, launch clips in Live Jam, and
export to XM, MOD and WAV. Scream Tracker 3 (S3M) and Impulse Tracker (IT)
modules open too, converted into the XM engine on load.

<div class="lt-buttons">
<a class="md-button md-button--primary" href="BUILDING_AND_CLI/#quick-start">Get started</a>
<a class="md-button" href="USER_GUIDE/">User Guide</a>
<a class="md-button" href="MIDI_AND_LAUNCHKEY/">MIDI &amp; Launchkey</a>
<a class="md-button" href="https://github.com/franticnick/loomtrak">GitHub</a>
</div>

<div class="lt-pills">
<span class="lt-pill">MIT License</span>
<span class="lt-pill">Rust 1.85+</span>
<span class="lt-pill">XM + ProTracker MOD</span>
<span class="lt-pill">Linux · macOS · Windows</span>
<span class="lt-pill">v0.6.3</span>
</div>

</div>
<div class="lt-hero-art" markdown>
![LoomTrak icon](assets/brand/loomtrak-256.png)
</div>
</div>

![LoomTrak playing the built-in Neon Circuit demo](assets/screenshots/playing.png){ .lt-shot }

<p style="text-align:center;font-size:0.8rem;opacity:0.75;">The built-in Neon Circuit demo: patterns, samples and the Starter Kit are generated procedurally in Rust.</p>

## What is LoomTrak?

LoomTrak is a from-scratch, retro-styled music tracker with a resizable FullHD
VGA interface. It stays faithful to classic **FastTracker II (XM)** and
**ProTracker (MOD)** workflows while making everyday composition fast and
discoverable.

<div class="grid cards" markdown>

-   :material-waveform:{ .lg .middle } __Dual engine: XM + ProTracker__

    ---

    Switch between FT2 linear periods (**XM-LIN**) and classic ProTracker
    Amiga periods (**PT-AMI**). XM/MOD load with the matching engine; change
    it from the top-bar badge or Orders screen.

    [:octicons-arrow-right-24: Effects & formats](REFERENCE.md#supported-effects)

-   :material-piano:{ .lg .middle } __Fast pattern editing__

    ---

    EDIT vs REC are clearly separated (amber vs red). Use edit step
    (`Ctrl+1`–`9`), insert/delete row, mouse-drag block selection (with edge
    auto-scroll and channel-header track selection), whole-track copy/paste with
    copy scopes, Pattern Tools, pattern wrap, chord mode, global undo/redo and
    **FX Assist** to edit without memorizing hex.

    [:octicons-arrow-right-24: Pattern editor](USER_GUIDE.md#4-pattern-editor-basics-f2)

-   :material-midi:{ .lg .middle } __MIDI & Launchkey Mini MK3__

    ---

    Any MIDI keyboard previews, step-records and live-records. The Novation
    Launchkey Mini MK3 gets automatic DAW setup, transport, Session/Drum pads,
    multicolor RGB LED feedback and 8 mapped knobs with Shift modifiers.

    [:octicons-arrow-right-24: MIDI & Launchkey guide](MIDI_AND_LAUNCHKEY.md)

-   :material-tune:{ .lg .middle } __Sound Lab & Starter Kit__

    ---

    Design mono samples offline with Synth, Drum, FX and CHIP (NES 2A03, C64
    SID, 4-bit wavetable) models, preview them raw or from MIDI, and Add/Replace them into instruments. The framed 96-note
    sample map supports click-cycle, drag-paint and **MAP ALL**, with
    New/Duplicate/Move instrument buttons. The 28-instrument Starter Kit provides drums,
    basses, leads, pads and FX — all procedural.
    The sidebar **INSTRUMENTS** list shows all 128 slots with names and sample
    counts, so instrument-name credits and MOD sample names are always visible.

    [:octicons-arrow-right-24: Instruments & samples](USER_GUIDE.md#6-instruments-f3-and-samples-f4)

-   :material-tune-vertical:{ .lg .middle } __Mixer & master volume__

    ---

    Per-channel 0–200% faders, VU meters, mute/solo, and a **MSTR** master
    strip (default 100% = unity gain, boost to 200%). Mixer levels apply to
    playback, previews and GUI WAV exports. The clickable **AUDIO** strip shows
    DSP load, pre-limiter peak and limiter/clip counters and opens the
    **Audio Monitor & Limiter** dialog with ceiling presets and limiter bypass.

    [:octicons-arrow-right-24: Mixer & engine](USER_GUIDE.md#9-mixer-engine-and-song-info)

-   :material-chart-line:{ .lg .middle } __Visualizer (`Ctrl+K`)__

    ---

    Watch the song play: triggered oscilloscopes for every channel (click to
    mute), a 40-band LED spectrum analyzer with falling peak caps, and a
    mid/side stereo vectorscope with a correlation meter. Click the deck
    **SCOPE** box on any screen to flip it to a mini spectrum. `Ctrl+Shift+G`
    recolours everything with ten skins, from Retro Amber to Vaporwave.

    [:octicons-arrow-right-24: Visualizer](USER_GUIDE.md#8b-visualizer-and-crt-display-ctrlk-vis-ctrlg)

-   :material-music-box-multiple:{ .lg .middle } __BEAT drum machine (`Ctrl+Shift+B`)__

    ---

    A 16-step grid of synthesized analog-style drums with five kits, per-voice
    knobs, accents, swing, presets and a genre-aware randomizer. Every hit is
    an ordinary pattern note, so beats save as XM and export to WAV.

    [:octicons-arrow-right-24: BEAT drum machine](USER_GUIDE.md#8d-beat-drum-machine-ctrlshiftb-beat)

-   :material-sine-wave:{ .lg .middle } __ACID-1 synth (`Ctrl+Shift+A`)__

    ---

    A live acid bass synth with a resonant squelchy filter, accent and slide,
    played from a 16-step grid that writes straight into your pattern.
    Randomize a line, twist the knobs, record the sweep.

    [:octicons-arrow-right-24: Acid Lab](USER_GUIDE.md#8e-acid-1-synth-and-the-acid-lab-ctrlshifta-acid)

-   :material-grid:{ .lg .middle } __Arranger, Live Jam & projects__

    ---

    Reuse channel columns from other patterns in the Matrix, launch clips on
    the fly with optional scale lock, and keep lanes non-destructively in
    native `.loomtrak` projects while XM/MOD exports flatten normally.

    [:octicons-arrow-right-24: Orders & Arranger](USER_GUIDE.md#7-orders-song-settings-and-the-song-arranger-f12-matrix)

-   :material-help-circle:{ .lg .middle } __Contextual help & tutorial__

    ---

    Press **`F1`** (or **`?`** in any dialog) for a Bitwig-inspired visual
    guide: annotated screen map, numbered legend and shortcuts. The MANUAL
    tab holds the full cheat sheet, and **LoomTrak Academy** teaches in 10
    lessons.

    [:octicons-arrow-right-24: Help & tutorial](HELP_AND_TUTORIAL.md)

-   :material-console:{ .lg .middle } __CLI & background export__

    ---

    Render WAVs, export MODs, print module info, generate the demo or export
    the Starter Kit from the command line. In the GUI, WAV export runs in the
    background with progress and safe cancel.

    [:octicons-arrow-right-24: Building & CLI](BUILDING_AND_CLI.md)

</div>

## Quick start

### Download a release

Grab the latest build from **[GitHub Releases](https://github.com/franticnick/loomtrak/releases)**:

- **Linux x64:** `.deb`, `AppImage`, or portable `.tar.gz`
- **Linux ARM64 / Raspberry Pi:** `.deb` or portable `.tar.gz` (64-bit Raspberry Pi OS; Pi 4/5 recommended)
- **Arch Linux x64:** `.pkg.tar.zst`
- **macOS:** universal `.dmg` or app `.zip` (Intel + Apple Silicon)
- **Windows x64:** Inno Setup installer `.exe` or portable `.zip`

### Or build and run

```bash
git clone https://github.com/franticnick/loomtrak.git
cd loomtrak
cargo build --release
./target/release/loomtrak
```

On Linux you also need `build-essential`, `pkg-config` and `libasound2-dev`;
see [Building & CLI](BUILDING_AND_CLI.md) for every platform and option.

### Your first 60 seconds

| Step | Action |
|---|---|
| 1 | Press **`F5`** to play the built-in *Neon Circuit* demo. |
| 2 | Press **`P`** to pause/resume in place; **`F8`** stops. |
| 3 | Press **`Ctrl+T`** for the 10-lesson **LoomTrak Academy** tour. |
| 4 | Press **`F1`** (or top-bar **`? HELP`**) for visual help on the current screen, or **`?`** in any dialog. |
| 5 | Press **`F2`**, **`Space`** for EDIT, then **`Enter`** on a cell for **FX Assist**. |
| 6 | Explore **`F12` Orders**, **MATRIX** (`Ctrl+Shift+M`), and **JAM** (`Ctrl+J`). |
| 7 | **`F10`** saves XM, **`F11`** exports WAV, **`Ctrl+Shift+S`** saves `.loomtrak`, **`Ctrl+M`** exports MOD. |

---

## Explore the documentation

| Guide | What you will find |
|---|---|
| [User Guide](USER_GUIDE.md) | Step-by-step workflow from first launch to composing, arranging, jamming, mixing and exporting, with recipes and key tables. |
| [MIDI & Launchkey Mini MK3](MIDI_AND_LAUNCHKEY.md) | Every MIDI message, preview/step/live-record rule, sustain and chord behavior, Launchkey buttons, pads, LED colors, knobs (including Shift mappings), Sound Lab audition and troubleshooting. |
| [Reference](REFERENCE.md) | Complete keybindings, contextual help, 38 XM effects, MOD support/export details, WAV/streaming behavior, CLI and testing coverage. |
| [Help & Tutorial](HELP_AND_TUTORIAL.md) | How `F1` / dialog `?` contextual help works, the MANUAL reference screen, and all 10 LoomTrak Academy lessons. |
| [Building & CLI](BUILDING_AND_CLI.md) | Dependencies, build commands, GUI options, every CLI command, headless screenshots, testing and publishing docs. |
| [Project & License](PROJECT_AND_LICENSE.md) | MIT license, Terms of Use, third-party notices, dependencies and contributing links. |

---

## A look inside

| | |
|---|---|
| ![Pattern editor](assets/screenshots/pattern.png) | ![Song Arranger](assets/screenshots/arranger.png) |
| **Pattern editor** — centered continuous playback follow with dimmed neighbouring patterns, beat/bar row bands, edit step, toolbar and VU meters | **Song Arranger** — per-channel pattern lane matrix |
| ![Instrument editor](assets/screenshots/instrument.png) | ![Sample editor](assets/screenshots/sample.png) |
| **Instrument editor** — envelopes (click-drag, right-click delete), vibrato and framed sample map | **Sample editor** — waveform, loop lane and selection |
| ![FX Assist](assets/screenshots/fx-assist.png) | ![Live Jam](assets/screenshots/jam.png) |
| **FX Assist** — effects by name with sliders and presets | **Live Jam** — clip grid with scale lock |
| ![Sound Lab](assets/screenshots/soundlab.png) | ![Orders & song settings](assets/screenshots/orders.png) |
| **Sound Lab** — offline sample designer with live waveform preview | **Orders** — sequence, song settings, engine and export |
| ![Contextual help](assets/screenshots/context-help.png) | ![WAV export progress](assets/screenshots/wav-export.png) |
| **Contextual help** — F1 annotated map and numbered guide | **WAV export** — background rendering with safe cancel |
| ![Audio Monitor & Limiter](assets/screenshots/audio-monitor.png) | ![Guided tutorial](assets/screenshots/tutorial.png) |
| **Audio Monitor & Limiter** — live DSP/peak meters, ceiling and limiter counters | **LoomTrak Academy** — 10 interactive lessons from welcome to export |
| ![Visualizer](assets/screenshots/visualizer.png) | ![Lane Source picker](assets/screenshots/lane-picker.png) |
| **Visualizer** — per-channel scopes, 40-band spectrum and stereo vectorscope | **Arranger lane picker** — reuse a channel column from another pattern |

---

## Open source

LoomTrak is released under the **MIT License**. The runtime uses a small,
permissive dependency set (CPAL, midir, minifb, font8x8 and libc). See
[Project & License](PROJECT_AND_LICENSE.md) for terms, notices and credits.

**Found a bug or have an idea?** Open an issue on
[GitHub](https://github.com/franticnick/loomtrak/issues) — and press `F1`
inside the app whenever something is not obvious.
