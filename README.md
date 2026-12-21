# LoomTrak

<img src="assets/icons/loomtrak-128.png" alt="LoomTrak icon: a cyan L, yellow waveform and magenta playhead on a dark rounded tile" width="128" align="right">

**A dual-engine retro tracker for FastTracker II XM and ProTracker MOD modules — built from scratch in Rust.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Documentation](https://img.shields.io/badge/docs-shaiwhisperer.github.io%2Floomtrak-blue.svg)](https://shaiwhisperer.github.io/loomtrak/)
[![Rust 1.85+](https://img.shields.io/badge/rust-1.85%2B-orange.svg)](https://www.rust-lang.org/)
[![Version 0.6.3](https://img.shields.io/badge/version-0.6.3-informational.svg)](Cargo.toml)
[![Tests: 273 passing](https://img.shields.io/badge/tests-273%20passing-brightgreen.svg)](#testing)
[![Release](https://img.shields.io/github/v/release/franticnick/loomtrak)](https://github.com/franticnick/loomtrak/releases)

LoomTrak fuses the classic **FastTracker II (XM)** and **ProTracker (MOD)**
workflows into one friendly, FullHD-oriented, VGA-style desktop tracker. It
plays XM and MOD modules in real time (and opens Scream Tracker 3 **S3M** and
Impulse Tracker **IT** modules by converting them), lets you compose and edit patterns,
instruments and samples, arranges songs with a non-destructive per-channel
**Pattern Matrix**, launches clips in **Live Jam**, and exports to XM, MOD and
WAV — all in a native binary with a small, permissive dependency set.

New to trackers? You do not need a manual to get started: press **`Ctrl+T`** in
the app for the interactive **LoomTrak Academy** tutorial, or follow the
[Quick start](#quick-start) below.

![LoomTrak playing the built-in Neon Circuit demo](assets/screenshots/playing.png)

**New: CRT monitor mode and the Visualizer.** Press **`Ctrl+G`** for a
curved, scanlined, glowing CRT tube, and **`Ctrl+K`** for per-channel
oscilloscopes, an LED spectrum analyzer and a stereo vectorscope:

![The VIS screen through the ARCADE CRT look](assets/screenshots/crt-arcade.jpg)

**New: skins.** Press **`Ctrl+Shift+G`** to recolour the whole tracker:
Retro Amber, Green Phosphor, Funky 70s, Disco, Hip Hop, Rock, Modern,
Futuristic and Vaporwave (see the [skin gallery](#skins)).

![All ten skins on the Visualizer screen](assets/screenshots/skins/all-skins.jpg)

**Full documentation site:** **[shaiwhisperer.github.io/loomtrak](https://shaiwhisperer.github.io/loomtrak/)** —
including the complete [MIDI & Launchkey Mini MK3 guide](docs/MIDI_AND_LAUNCHKEY.md).

**Jump to:** [Quick start](#quick-start) · [Features](#whats-inside) ·
[Screenshots](#screenshots) · [Documentation](#documentation) ·
[Building](#building-from-source) · [CLI](#command-line) · [Testing](#testing) ·
[License & terms](#license-terms-and-third-party-software)

**▶ Play it in your browser: [shaiwhisperer.github.io/loomtrak/play](https://shaiwhisperer.github.io/loomtrak/play/)**
(no install; WAV export, saving and MIDI need the desktop app)

---

## Quick start

### Prebuilt packages

Download the latest release from
**[GitHub Releases](https://github.com/franticnick/loomtrak/releases)**:

- **Linux x64:** `.deb` package, `AppImage`, or portable `.tar.gz`
- **Linux ARM64 / Raspberry Pi:** `.deb` package or portable `.tar.gz` (64-bit Raspberry Pi OS / Debian arm64; Pi 4/5 recommended)
- **Arch Linux x64:** `.pkg.tar.zst` package (`sudo pacman -U ...`)
- **macOS:** universal `.dmg` / `app` zip (Intel + Apple Silicon)
- **Windows x64:** Inno Setup installer `.exe` or portable `.zip`

Or build from source below.

### 1. Install prerequisites

- **Rust 1.85 or newer** (edition 2021) — install with [rustup](https://rustup.rs/).
- **Linux build tools and ALSA headers** (for audio output), plus `pkg-config`:
  - Debian/Ubuntu: `sudo apt-get install -y build-essential pkg-config libasound2-dev`
  - Fedora: `sudo dnf install -y gcc pkgconf-pkg-config alsa-lib-devel`
  - Arch: `sudo pacman -S --needed base-devel pkgconf alsa-lib`
- A working **X11 or Wayland** desktop session for the window. `minifb` loads
  X11/Wayland client libraries dynamically at runtime.
- **macOS and Windows** are supported by the upstream `cpal`/`minifb` crates,
  but LoomTrak has currently only been tested on Linux.

### 2. Clone, build and run

```bash
git clone https://github.com/franticnick/loomtrak.git
cd loomtrak
cargo build --release
./target/release/loomtrak
```

On Windows the binary is `target\release\loomtrak.exe`. You can also open a
module directly:

```bash
./target/release/loomtrak song.xm
./target/release/loomtrak song.mod
./target/release/loomtrak song.s3m      # Scream Tracker 3, converted on load
./target/release/loomtrak song.it       # Impulse Tracker, converted on load
./target/release/loomtrak project.loomtrak
```

The app opens with the built-in procedurally synthesized demo song
**“Neon Circuit”**, stopped and ready to play. If no audio output device is
available, playback, VU meters and scopes still move in a silent clock-driven
mode.

### 3. Your first 60 seconds

| Step | What to do |
|---|---|
| 1 | Press **`F5`** to play the demo song — the Pattern view follows the playing order, pattern and row. |
| 2 | Press **`P`** or the top-bar **`PAUSE`** button to freeze/resume playback in place. |
| 3 | Press **`Ctrl+T`** to open **LoomTrak Academy**, 10 interactive lessons with **OPEN …** buttons that jump to the editor being discussed. |
| 4 | Press **`F1`** (or the top-bar **`? HELP`** button) for visual contextual help on whatever is on screen; dialogs also have a **`?`** button. The **`MANUAL`** tab holds the full key reference, or open the written [User Guide](docs/USER_GUIDE.md). |
| 5 | Press **`F2`** for Pattern, **`Space`** for edit mode, and **`Enter`** on a cell to open **FX Assist** — pick effects and tweak values without memorizing hex. |
| 6 | Explore **`F12` Orders**, the **`MATRIX`** Song Arranger (`Ctrl+Shift+M`), and **`JAM`** (`Ctrl+J`). |
| 7 | Press **`F10`** to save XM, **`F11`** to export WAV (with a progress dialog and Cancel), **`Ctrl+Shift+S`** to save a native `.loomtrak` project, or **`Ctrl+M`** to export a 4-channel ProTracker MOD. |

---

## What's inside

- **Dual-engine identity** — the top bar shows and toggles the frequency
  engine: **`XM-LIN`** (FT2 linear periods) or **`PT-AMI`** (ProTracker/Amiga
  periods). XM files open with the XM engine and MOD files with ProTracker;
  switching applies to the song, pattern, preview, Jam, WAV and CLI renderers.
- **FT2-style replayer** — 32 channels, tick timing (`2.5 / BPM`), linear and
  Amiga period tables, 8/16-bit samples, forward and ping-pong loops,
  volume/panning envelopes with sustain/loop/fade-out, auto-vibrato, and the XM
  effect set (`0`–`F`, `G`, `H`, `K`, `L`, `P`, `R`, `T`, `X`) including
  volume-column commands. The mixer uses 4-point cubic interpolation,
  constant-power panning and a transparent lookahead peak limiter (2 ms
  lookahead, 0.98 ceiling, 80 ms release, fully linear below the ceiling);
  output defaults to unity gain with 0–200% master and per-channel mixer
  faders.
- **FullHD-ready resizable VGA UI** — a 960×540 logical 16:9 canvas that opens
  at 1920×1080 and scales with aspect-fit letterboxing to any window size. A
  persistent right sidebar keeps a scrollable **INSTRUMENTS** list (all 128
  slots with names and sample counts, click/wheel to select — handy for reading
  module-author messages; deck **ORDER** list and `F12` handle song order), a
  10-channel **Mixer** with per-channel volume readouts/faders (0–200%), **M**
  (mute) and **S** (solo) buttons plus a **MSTR** master-output strip, a
  clickable **AUDIO** strip (calm DSP load bar, held pre-limiter peak in dBFS,
  limiter-hit `L` and hard-clip `C` counters) opening an **Audio Monitor &
  Limiter** dialog with limiter ON/OFF, ceiling presets (-0.2/-1/-3/-6 dBFS),
  manual `MSTR -5%` and counter reset, and a
  context **Inspector** visible on every screen, including always-visible **UNDO/REDO** buttons with history counts. Every scrollbar supports
  click-to-jump, thumb dragging and mouse wheel. A top-bar **`? HELP F1`**
  button opens contextual help from anywhere.
- **Contextual visual help (`F1` / `?`)** — Bitwig-inspired overlay that
  explains exactly what is on screen: an annotated schematic with numbered
  pins, a plain-language legend for every region, and key/mouse shortcuts.
  Works on all 8 screens and every dialog (each dialog header has a **`?`**
  button); opening help preserves the dialog underneath, `Esc`/`F1` returns,
  and `Left`/`Right`/wheel browse topics. The **`MANUAL`** tab keeps the full
  static key reference.
- **Pattern editor** — 8 channels × 35 rows at a time (plus toolbar) with a horizontal channel
  scrollbar for up to 32 channels, piano-key entry, key-off, hex editing,
  edit/keyjazz modes (starts in safe JAZZ/audition; EDIT = step entry when stopped,
  REC = live record while playing, with distinct toolbar/border indicators), subtle alternating channel-lane backgrounds, beat-row background bands every 4 rows (slightly stronger on every 16-row bar), per-channel VUs, global undo/redo, automatic centered playback follow that scrolls the pattern stream continuously in pixel steps (dimmed neighbouring patterns above/below keep song loops rotating seamlessly),
  block selection with mouse drag (auto-scrolls at grid edges), clicking a channel
  header for its whole track, or `Shift+Arrows`, plus copy/cut/paste, linear interpolation (`Ctrl+E`),
  transpose shortcuts, Renoise-style **edit step** (`Ctrl+1`–`9`/`0`,
  `Ctrl+-`/`=`, 0–64 rows), **insert/delete row** (`Insert`, `Shift+Delete`),
  and **live recording** (`REC` button or `Ctrl+R`) that captures MIDI and
  computer-keyboard notes at the playing row while the song or pattern plays,
  with a soft red-tinted playhead band centered across the grid.
  Whole-track copy/cut/paste (`Ctrl+Shift+C`/`X`/`V`) and a copy scope filter
  (`Ctrl+Shift+F`: all fields, note+instrument, or note only) make reusing
  tracks fast. A clickable pattern toolbar exposes TOOLS, edit STEP, WRAP,
  REC, copy scope, CHORD, EDIT and UNDO/REDO controls; **Pattern Tools** (`Ctrl+P`) add Fill
  Down, Reverse, Fade In/Out, Echo and logarithmic interpolation; pattern wrap
  continues step entry into the next order; chord mode (`Ctrl+H`) spreads
  entered/live notes across channels. Top-bar **PAT WAV** (or `Ctrl+Shift+W`)
  exports just the current pattern as WAV.
- **FX Assist (`Enter`)** — a retro effect picker/editor overlay for all 38 XM
  effect entries. Browse by name and category, use sliders, steppers, quick
  chips, presets, mouse wheel or keyboard, and see the resulting hex byte and
  plain-English summary before applying. Every write is undoable.
- **Instrument & sample editors** — up to 16 samples per instrument, 12-point
  volume and panning envelopes with mouse editing (click-drag points; right-click
  removes a point), sustain/loop flags, fade-out, auto-vibrato, a framed 96-note
  sample map, waveform display, drag selection, loop lane, normalize, reverse,
  crop, silence, fades, amplify, loop modes and 8/16-bit storage. Sample-map cells
  cycle on click, paint on drag and fill from **MAP ALL** (yellow digits mark the
  selected sample, subtle blue frames mark other mapped notes, unmapped cells stay
  dim);
  **New Ins** / **Dup Ins** / **Dup Smp** / **To New Ins** streamline multi-sample
  instruments, and a first sample added to an empty instrument maps all notes
  automatically. Instrument, sample, envelope, order, arranger and song-setting edits
  all join the global undo/redo history (`Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z`) with
  labeled status messages (e.g. `Undo: reverse sample`). The built-in **Starter Kit** button loads 28 procedurally synthesized
  instruments (drums, bass, leads, pads/keys, FX) into slots 01–28; the same bank
  can be exported with `loomtrak samplepack DIR` as mono WAVs + `starter.xm`.
  **Sound Lab** (`Ctrl+Shift+D` or the header button) is an offline sample
  designer with Synth, Drum, FX and **CHIP** presets, waveform preview, live
  raw-sample audition, and Add/Replace into the selected instrument. The CHIP
  category renders authentic 8-bit voices: NES 2A03 pulse (12.5/25/50/75%),
  4-bit stepped triangle and 15-bit LFSR noise (long and 93-step "metallic"
  short mode at the NTSC period rates); C64 SID pulse with PWM sweep, saw,
  triangle, noise and combined waveforms through a resonant LP/BP/HP filter
  sweep with SID-table ADSR; and Game Boy/Namco-style 32-step 4-bit wavetables
  with morphing — plus baked arpeggios, pitch sweeps and vibrato. Chip samples
  play in tune at C-4 and sustain on click-free loops (18 presets such as NES
  Pulse Lead 25%, SID Filter Bass, GB Wave Bass, Chip Arp Major, 8-bit Kick). On `F3`, the bottom
  **SAMPLE PREVIEW** panel has a shaded loop region, two-tone waveform, live
  moving playhead and **PLAY/STOP [Space]** (click the waveform too); `F4`
  shows the same live playhead on its waveform editor.
- **MIDI keyboard input** — USB/MIDI keyboards are detected automatically at
  startup (all available input ports); top-bar **RESCAN** (or `Ctrl+Shift+R`)
  reconnects devices plugged in later without restarting. Notes preview the selected instrument or
  sample, apply envelopes/auto-vibrato, and step-record into the pattern when
  EDIT is on in the note column; arm **REC** (`Ctrl+R`) to live-record at the
  playing row (row-quantized) while playback runs. Sustain pedal (CC64) is
  supported, and released live notes write `OFF` at the release row. Use
  `--no-midi` to disable MIDI input.
- **Novation Launchkey Mini integration** — auto-detected and configured for
  DAW mode: Play/Record/Scene/Stop-Solo-Mute buttons, Shift+track navigation,
  mixer pads with **multicolor RGB LED feedback** (mute, solo, stop, Jam clip
  and drum-pad states), and 8 mapped knobs (Tempo, live **Swing**, Speed,
  Global Volume, Edit Step, Instrument, Channel, Order). Hold Launchkey Shift
  for **Master volume** (knob 4) and the selected channel's **mixer fader**
  (knob 7). Drum-layout pads play/record notes; built-in Arp, Fixed Chord,
  Transpose and Octave feed notes normally.
- **Song Arranger / Pattern Matrix (`MATRIX`)** — per-channel lanes let you
  reuse a channel column from another pattern (`*P03`), keep the slot's
  **Primary** pattern (`P00`), or silence it (`OFF`). Layer songs without
  duplicating whole patterns; **To Pat** materializes a slot into a new pattern.
  Lanes play in Song, Jam and WAV renders; native **`.loomtrak` projects**
  preserve them non-destructively, while XM/MOD export flattens them.
- **Live Jam clip launcher (`Ctrl+J`)** — paginated clip grid (40 clips/page)
  with queued/playing/selected states, immediate launch (`Shift+click`), and
  optional scale lock for previewing notes on the piano keys.
- **Files & export** — load XM, 31-sample ProTracker MOD, Scream Tracker 3
  **S3M**, Impulse Tracker **IT** (including IT 2.14/2.15 compressed samples)
  and `.loomtrak` projects; S3M/IT are converted into the XM engine on load
  (effects, envelopes, sample maps and channel panning are translated; see
  [S3M and IT import](docs/REFERENCE.md#s3m-and-it-import) for what is
  approximated) and save as XM — quick save never overwrites the original
  `.s3m`/`.it`/`.mod`; save XM 1.04; export 4-channel ProTracker MOD; import WAV samples;
  export 16-bit stereo WAV in the background with a progress dialog, safe
  Cancel, atomic temp-file rename and the live master/channel/mute/solo mix
  plus the Master FX rack.
  Built-in file browser, overwrite
  confirmation, unsaved-changes prompt and editable Song Info
  (`I` — title, author/tracker, format, counts, engine, arranger overrides and
  estimated length).
- **CRT monitor emulation (`Ctrl+G`)** — re-renders the VGA canvas at
  1920×1080 through a CRT model: smooth **scanlines**, **barrel curvature**
  with rounded tube corners and bezel, an **aperture-grille phosphor mask**,
  **bloom/glow** with **phosphor persistence** (moving traces leave short
  trails) and a **vignette**. `Ctrl+G` cycles **OFF → CLEAN → ARCADE**; the
  VIS tab fine-tunes CURVE, SCAN, GLOW, MASK, VIGN and TRAIL (0–10 each). Mouse
  clicks are mapped back through the curvature, so every control stays
  clickable. Settings persist in `display.conf` (`~/.config/loomtrak/` on
  Linux, `~/Library/Application Support/loomtrak/` on macOS,
  `%APPDATA%\loomtrak\` on Windows). Rendering is table-driven and
  multithreaded (about 4 ms a frame at 1080p on 4 cores); small windows use a
  960×540 buffer automatically.
- **Skins (`Ctrl+Shift+G`)** — ten colour themes for every screen and dialog:
  **Default** (the FastTracker blue), the monochrome terminal looks **Retro
  Amber** and **Green Phosphor** (lovely with the CRT on), **Funky 70s**
  (brown, mustard, avocado, burnt orange), **Disco** (violet, magenta, gold),
  **Hip Hop** (gold on black), **Rock** (blood red, black, steel), **Modern**
  (flat graphite with one azure accent), **Futuristic** (neon cyan on violet)
  and **Vaporwave** (orchid, sky blue, mint). A skin is a perceptual colour
  remap of the finished frame: each UI colour is classified by role (panel
  chrome, backgrounds, text, accents, meters) and moved to the skin's palette
  with its lightness kept, so text stays readable (checked by contrast tests)
  and meters keep a clear low → high ramp. It costs well under a millisecond
  a frame and is skipped entirely for Default. Pick one on the VIS tab
  (**SKIN `<` `>`** with a palette swatch) or with `--skin NAME`; the choice
  is saved in `display.conf` next to the CRT look. The browser build has a
  **SKIN** button.
- **Master FX rack (`Ctrl+B` / mixer `FX` button)** — a master effects chain
  on the stereo output: **Filter** (resonant state-variable LP/HP/BP, 20 Hz–20
  kHz, glitch-free sweeps) → **Crusher** (1–16 bit quantiser, sample-rate
  reduction, mix) → **Delay** (tempo-synced 1/32…1/2 incl. dotted/triplet or
  free ms, feedback up to 90%, damping, ping-pong) → **Reverb** (Freeverb-style
  comb/allpass hall: size, damping, pre-delay, mix) → limiter. Per-module ON
  switches, a rack bypass and presets **LO-FI**, **DUB DELAY**, **BIG HALL**,
  **TELEPHONE** and **8-BIT**. Everything is off by default (bit-identical
  output), switches crossfade without clicks, previews pass through it, `F11`
  and pattern WAV exports render it (letting delay/reverb tails ring out), and
  `.loomtrak` projects remember it. The `FX` button lights green while the rack
  is colouring the sound.
- **ACID-1 live bass synth + Acid Lab (`Ctrl+Shift+A` / `ACID` tab)** — an
  original monophonic acid bass voice that runs live inside the mixer:
  band-limited (PolyBLEP) saw/square oscillator → resonant 4-pole ladder
  low-pass (stable at full resonance, soft-clipped for squelch) → drive. Knobs
  **TUNE, CUTOFF, RESO, ENV MOD, DECAY, ACCENT, DIST, GATE, WAVE**; accents
  punch level and filter (and build up on consecutive accents), slides glide
  in a constant ~60 ms without retriggering. The **Acid Lab** is a 16/32-step
  grid (note, octave up/down, accent, slide, rest) with scale-aware
  **RANDOMIZE**, transpose, length, presets (**SQUELCH**, **RUBBER**,
  **SCREAM**, **DUBBY**) and a one-click **DEMO**; every edit is written
  straight into the pattern (accent = volume column `40`, slide = `3xx`) and
  knob moves can be recorded as `Oxx`/`Qxx`/`Nxx`/`Sxy` automation. Synth
  channels go through channel volume/pan, mute/solo, scopes, the Master FX
  rack, limiter and WAV export; `.loomtrak` projects keep the synth live, plain
  XM/MOD saves bounce it to a sample. One voice costs about 0.25% of a core.
- **Visualizer (`Ctrl+K` / `VIS` tab)** — zero-crossing-triggered
  **oscilloscopes for every channel** (click one to mute it), a 40-band **LED
  spectrum analyzer** (2048-point FFT, 30 Hz–18 kHz, falling peak caps), a
  mid/side **stereo vectorscope** with a phase **correlation meter**, and the
  CRT control panel. Click the deck's **SCOPE** box on any screen to flip it to
  a mini spectrum.
- **BEAT drum machine (`Ctrl+Shift+B` / `BEAT` tab)** — a 16-step grid with ten
  synthesized analog-style drums: a pitch-swept boom/punch kick with click and
  drive, a two-tone snare with "snappy" noise, a multi-burst clap, closed/open
  hats and a cymbal built from six detuned square oscillators through band-pass
  filters, two toms, a rimshot and a two-square cowbell. Five original kits
  (**BOOM**, **PUNCH**, **LO-FI**, **ELECTRO**, **CRUNCH**), per-voice knobs
  (tune, pitch drop, decay, click, drive, tone, snappy, spread, level) plus a
  kit-wide **GRIT**, accents, swing, step length, per-voice mute/solo, six
  preset beats and a genre-aware randomizer (house, hip hop, electro, breaks).
  The grid is just a view of the pattern: every hit is a C-4 note of a `BT …`
  instrument on eight drum channels (accent = volume `40`, swing = `EDx`), so
  beats save as XM, render to WAV and play anywhere.
- **Built-in demo & learning** — the procedurally synthesized eight-channel
  *Neon Circuit* demo (all eight lanes populated in the startup view), the
  10-lesson in-app tutorial, the written [User Guide](docs/USER_GUIDE.md),
  this README and the complete [Reference](docs/REFERENCE.md).
- **CLI** — render modules to WAV, export MOD, print module info, write the
  demo song (and the ACID-1 demo groove), and render UI screenshots headlessly
  for documentation and testing.
- **App icon & desktop entry** — a custom pixel-art icon embedded into the X11
  window (and packaged as PNG/SVG/ICO with a `.desktop` launcher for Wayland
  and menus).

---

## Screenshots

| | |
|---|---|
| ![Pattern editor](assets/screenshots/pattern.png) | ![Song Arranger](assets/screenshots/arranger.png) |
| Pattern editor with centered playback follow, beat/bar row bands, channel scrollbar and VU meters | Song Arranger: per-channel pattern lane matrix |
| ![FX Assist](assets/screenshots/fx-assist.png) | ![Live Jam](assets/screenshots/jam.png) |
| FX Assist: effect picker, sliders, chips and presets | Live Jam clip launcher with scale lock |
| ![Instrument editor](assets/screenshots/instrument.png) | ![Sample editor](assets/screenshots/sample.png) |
| Instrument editor: envelopes, vibrato and framed sample map | Sample editor: waveform, loop lane and selection |
| ![Guided tutorial](assets/screenshots/tutorial.png) | ![WAV export progress](assets/screenshots/wav-export.png) |
| LoomTrak Academy interactive tutorial | Background WAV export with progress and Cancel |
| ![Sound Lab](assets/screenshots/soundlab.png) | ![Contextual help](assets/screenshots/context-help.png) |
| Sound Lab offline sample designer | Contextual F1 help: annotated screen map, numbered guide and shortcuts |
| ![Manual / key reference](assets/screenshots/help.png) | ![Orders and song settings](assets/screenshots/orders.png) |
| MANUAL tab: complete full-screen key reference | Orders, song settings, dual engine and export |
| ![Audio Monitor & Limiter](assets/screenshots/audio-monitor.png) | ![Song Info](assets/screenshots/song-info.png) |
| Audio Monitor & Limiter: DSP load, held peak, limiter ceiling and counters | Song Info: format, engine, counts and estimated length |
| ![Visualizer](assets/screenshots/visualizer.png) | ![CRT ARCADE look](assets/screenshots/crt-arcade.jpg) |
| Visualizer: channel scopes, spectrum, vectorscope and CRT controls | The same screen through the ARCADE CRT look |
| ![BEAT drum machine](assets/screenshots/beat.png) | |
| BEAT drum machine: step grid, kits, voice knobs, presets and randomizer | |

More screens are in [`assets/screenshots/`](assets/screenshots) (Lane Source
picker, file dialogs and more).

### Skins

`Ctrl+Shift+G` cycles skins from any screen; the VIS tab has a picker. These
were rendered with `loomtrak --skin NAME --screenshot FILE.ppm` (add
`--screen vis` or `--crt arcade` for other views).

| | |
|---|---|
| ![Retro Amber skin](assets/screenshots/skins/retro-amber.png) | ![Green Phosphor skin](assets/screenshots/skins/green-phosphor.png) |
| **Retro Amber**: a monochrome amber terminal (VIS tab) | **Green Phosphor**: a P1 green terminal (pattern editor) |
| ![Funky 70s skin](assets/screenshots/skins/funky-70s.png) | ![Disco skin](assets/screenshots/skins/disco.png) |
| **Funky 70s**: brown, mustard, avocado and burnt orange | **Disco**: violet chrome, magenta, gold and aqua |
| ![Rock skin](assets/screenshots/skins/rock.png) | ![Futuristic skin](assets/screenshots/skins/futuristic.png) |
| **Rock**: blood-red chrome, steel and flame accents | **Futuristic**: neon cyan and pink on deep violet |

---

## Documentation

| Document | What it covers |
|---|---|
| [Documentation website](https://shaiwhisperer.github.io/loomtrak/) | Searchable GitHub Pages site built with MkDocs Material: home, User Guide, MIDI & Launchkey, Reference, Help & Tutorial, Building & CLI, Project & License. |
| [Quick start](#quick-start) | Install prerequisites, build in two commands, first 60 seconds in the app. |
| [User Guide](docs/USER_GUIDE.md) | Friendly walkthrough from first launch to arranging, jamming and exporting, with workflow recipes and a key-reference table. |
| [MIDI & Launchkey Mini MK3](docs/MIDI_AND_LAUNCHKEY.md) | Exhaustive MIDI keyboard + Launchkey integration guide: every message, preview/step/live-record rule, sustain, pads, LED colors, knobs, Shift modifiers and troubleshooting. |
| [Reference](docs/REFERENCE.md) | Complete controls, 38 effects, MOD support/export details, CLI options, test coverage and scope/known differences. |
| [Help & Tutorial](docs/HELP_AND_TUTORIAL.md) | How `F1` / dialog `?` contextual help works, the `MANUAL` reference screen, and all 10 LoomTrak Academy lessons. |
| [Building & CLI](docs/BUILDING_AND_CLI.md) | Platform requirements, build/run, GUI options, every CLI command, testing, release packaging and docs-site publishing. |
| [Project & License](docs/PROJECT_AND_LICENSE.md) | MIT license, Terms of Use, dependency inventory, credits and contributing links. |
| **In-app help & tutorial** | Press **`F1`** (or click **`?`** in any dialog) for the visual contextual overlay; **`MANUAL`** tab for the full key reference; **`Ctrl+T`** for the 10-lesson **LoomTrak Academy**. |
| [Terms of Use](TERMS_OF_USE.md) | No-warranty / limitation-of-liability terms and user responsibilities. |
| [Third-party notices](THIRD_PARTY.md) | Full dependency inventory (all 156 lockfile packages + the 41 in the Linux build), licenses, system libraries and references. |
| [License texts](THIRD_PARTY_LICENSES.md) | Verbatim license/notice files from the pinned third-party crates. |

> **Documentation website:** [shaiwhisperer.github.io/loomtrak](https://shaiwhisperer.github.io/loomtrak/)
> is built with MkDocs Material from the Markdown sources in `docs/` and deployed
> by `.github/workflows/docs.yml`. For first-time publishing, open
> **Settings → Pages → Build and deployment** and set **Source** to
> **GitHub Actions**, then push to `main` or run **Actions → Docs → Run workflow**.
> Local preview: `pip install -r docs/requirements.txt && mkdocs serve`.

---

## Building from source

### Requirements

- **Rust 1.85+** with Cargo (`edition = "2021"`), built with stable Rust
  during development.
- **Linux:** a C compiler, `pkg-config`, ALSA development files
  (`libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora/Arch
  `alsa-lib`) and a working X11 or Wayland session. `cpal` uses ALSA for audio;
  `minifb` loads X11/Wayland libraries dynamically at runtime.
- **Raspberry Pi / ARM64:** 64-bit Raspberry Pi OS (Pi 4/5 recommended) works
  with the same prerequisites; install Rust via `rustup` (the distro package may
  be older than MSRV 1.85). ARM64 defaults to the 960×540 window (`--scale 1`);
  pass `--scale 2` for FullHD. Release packages include `linux-aarch64` `.deb`
  and `.tar.gz`.
- **macOS / Windows:** CPAL and minifb support both platforms, but this project
  has only been built and tested on Linux so far. On Windows the icon is
  provided as [`assets/icons/loomtrak.ico`](assets/icons/loomtrak.ico) for
  packaging into an `.exe` resource.

### Build commands

```bash
cargo build --release          # optimized binary at target/release/loomtrak
cargo run --release            # build and launch immediately
cargo test                     # 273 tests: 179 unit + 94 integration (81 UI + 7 Acid Lab + 6 skin)
```

Release builds use thin LTO, one codegen unit, symbol stripping and
`panic = "abort"` (see `Cargo.toml`).

### Application icon and desktop launcher

The icon is a 32×32 pixel-art tile (plus a hand-tuned 16×16 version) defined as
text grids in [`assets/icons/`](assets/icons): a cyan beveled **L**, a yellow
waveform, a magenta playhead and three pattern-note cells. The same grids are
decoded at runtime for the window icon and rendered into
`loomtrak-{16,32,48,64,128,256,512}.png`, `loomtrak.svg`, and a multi-resolution
Windows `loomtrak.ico`.

- **X11:** LoomTrak sets `_NET_WM_ICON` automatically from both embedded sizes.
- **Wayland:** clients cannot set a runtime icon, so compositors use the
  installed `.desktop` entry and icon theme; LoomTrak sets its Wayland app_id to
  `loomtrak` to match.

To add LoomTrak to your application menu, dock and file associations:

```bash
install -Dm755 target/release/loomtrak ~/.local/bin/loomtrak
install -Dm644 assets/loomtrak.desktop ~/.local/share/applications/loomtrak.desktop
for s in 16 32 48 64 128 256 512; do
  install -Dm644 "assets/icons/loomtrak-$s.png" \
    "$HOME/.local/share/icons/hicolor/${s}x${s}/apps/loomtrak.png"
done
install -Dm644 assets/icons/loomtrak.svg ~/.local/share/icons/hicolor/scalable/apps/loomtrak.svg
```

Packagers can copy the same files from `assets/` (`loomtrak.ico` for Windows);
PNG/ICO/SVG files are generated from the canonical `.txt` grids.

---

## Command line

```text
loomtrak [OPTIONS] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.loomtrak]
                                             Open the tracker GUI (optionally with a module/project)
loomtrak render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]
                                             Render a module to 16-bit stereo WAV
loomtrak info <FILE>                         Print module, pattern and instrument details
                                             (plus S3M/IT import notes)
loomtrak export-mod <FILE> [-o OUT.mod]      Export a module as 4-channel ProTracker MOD
loomtrak demo [OUT.xm]                       Write the built-in "Neon Circuit" as XM
loomtrak acid-demo [OUT] [--bare]            Write the ACID-1 demo groove (.loomtrak keeps the
                                             synth live, .xm bounces it); --bare = acid line only
loomtrak samplepack [DIR]                    Export Starter Kit WAV samples + starter.xm
loomtrak help | --help                       Show help
loomtrak version | --version                 Show version
```

GUI options (mainly for testing and documentation):

```text
--screenshot FILE.ppm    Render one screen to a binary PPM and exit (needs no display)
--screen NAME            pattern | instrument | sample | orders | arranger | jam | help | tutorial | vis | beat | acid
--crt LOOK               off | clean | arcade — CRT look for this session; with --screenshot
                         the PPM is written at 1920×1080 through the CRT
--skin NAME              default | amber | phosphor | funky | disco | hiphop | rock | modern |
                         futuristic | vaporwave — colour skin for this session (full names
                         such as "Retro Amber" also work); applies to --screenshot too
--dialog NAME            open | save | project | export | import | message | confirm | prompt | fxassist | tools | soundlab | soundlab-chip | lanepicker | info | audio | masterfx | help
--mute-audio             Do not open an audio device
--no-midi                Do not connect MIDI input ports
--scale 1|2              Initial window scale: 1 = 960×540, 2 = 1920×1080
                         (default 2; the window is freely resizable)
```

Quick examples (run from the repository root):

```bash
# Write the demo XM, convert it to MOD, and render both
./target/release/loomtrak demo demo.xm
./target/release/loomtrak export-mod demo.xm -o demo.mod
./target/release/loomtrak render demo.mod -o demo.wav --rate 48000 --duration 60

# Inspect a module
./target/release/loomtrak info assets/demo.xm

# Render any editor screen without opening a window
./target/release/loomtrak --screenshot jam.ppm --screen jam

# The ACID-1 synth demo: write it, render it, screenshot the Acid Lab
./target/release/loomtrak acid-demo acid.loomtrak
./target/release/loomtrak render acid.loomtrak -o acid.wav --duration 45
./target/release/loomtrak --screenshot acid.ppm --screen acid

# Compatibility check with ffmpeg/libopenmpt (external tool, not bundled)
ffmpeg -i assets/demo.xm -f null -
```

WAV export stops when playback would leave the last song order; for modules
that loop forever via `Bxx` jumps it stops at `--duration` (default 600 s) with
a 5 ms fade. GUI WAV export (`F11`, *Orders → Exp WAV*, or the file browser
Export button) runs in the background with a progress dialog and safe Cancel,
streams to a temporary file and renames it into place on success. See the
[Reference](docs/REFERENCE.md#command-line) for full option details.

---

## Project layout

```text
src/
  model.rs       Module, Pattern, Cell, Instrument, Sample, Envelope, XM effect IDs
  xm.rs          XM 1.04 parser and writer (packed patterns, envelopes, 8/16-bit delta samples)
  modfile.rs     ProTracker-style 31-sample MOD loader and 4-channel MOD exporter
  s3m.rs         Scream Tracker 3 S3M loader + S3M/IT effect conversion shared with it.rs
  it.rs          Impulse Tracker IT loader (instruments, envelopes, IT2.14/2.15 decompression)
  project.rs     Native .loomtrak project container (embedded XM + arranger lanes + master FX + synth chunks)
  wav.rs         RIFF/WAVE reader (PCM 8/16/24/32, float32, mono/stereo), 16-bit writer and streaming writer
  wavexport.rs   Background WAV song export thread with progress, cancellation and safe rename
  engine.rs      FT2-style tick replayer, envelopes, effects, preview, cubic mixer, Jam mode, VU/scope
  engine/master_fx.rs  Master FX rack DSP: SVF filter, bitcrusher, tempo-synced delay, Freeverb-style reverb
  midi.rs        Channel-aware MIDI parsing, port classification, Launchkey DAW setup, CC64 sustain
  demo.rs        Procedural samples and the built-in "Neon Circuit" demo module
  starter.rs     Procedural 28-instrument Starter Kit bank (drums, bass, leads, pads/keys, FX)
  synth.rs       Offline Sound Lab synthesizer (Synth/Drum/FX/Chip parameters + presets)
  livesynth/     Live synth instruments played inside the mixer
    mod.rs         SynthPatch/SynthVoice engine enums, LiveVoice trait, XM/MOD bounce
    acid.rs        ACID-1 voice: PolyBLEP osc, ZDF 4-pole ladder, envelopes, accent, slide
    acid_seq.rs    16/32-step acid line <-> pattern mapping, randomizer, demo line
    demo.rs        ACID-1 demo groove (`loomtrak acid-demo`)
    engine_tests.rs Engine-level synth tests (mixer, mute/solo, slide, accent, automation)
  chipsynth.rs   CHIP voices: NES 2A03 pulse/triangle/LFSR noise, C64 SID waves/filter/ADSR, 4-bit wavetables, seamless loops
  drumsynth.rs   BEAT drum voices: analog-style kick/snare/clap/hats/toms/rim/cowbell/cymbal synthesis and kits
  beat.rs        BEAT step grid <-> pattern mapping: drum lanes, BT instruments, accents, swing, presets, randomizer
  audio.rs       CPAL real-time output stream (f32/i16/u16 device formats)
  error.rs       Error type
  ui/
    fb.rs          960x540 logical framebuffer, VGA palette, 8x8 bitmap font, primitives
    tutorial.rs    LoomTrak Academy guided-tour lessons and target links
    context_help.rs Contextual F1 / ? help topics, annotated maps and overlay renderer
    fx_assist.rs   Effect catalog, semantic parameter fields, presets and modal geometry
    pattern_tools.rs Pattern Tools definitions (fill/reverse/fade/echo/log interp) and dialog state
    sound_lab.rs   Sound Lab preset/parameter dialog state
    icon.rs        Embedded 16px/32px icon grids and X11 _NET_WM_ICON buffer
    layout.rs      Shared pixel geometry, envelope/waveform mapping, Jam grid constants
    app.rs         Application state, dual-engine/file/Jam/pattern-block/Arranger/FX Assist/export operations
    input.rs       Keyboard/mouse state machine, keyjazz, selection/drag handling, Jam keys, dialogs
    render.rs      All screen drawing (including sidebar/panels) and hotspots
    visualizer.rs  VIS screen: channel scopes, FFT spectrum, vectorscope, CRT panel
    acid_lab.rs    ACID screen: step grid, knobs, presets, randomizer, live scope
    beat.rs        BEAT screen: step grid, kit/knob panel, presets/randomize, keys and drawing
    crt.rs         CRT post-process (scanlines, curvature, mask, glow, persistence)
    skin.rs        Colour skins: cached OKLab role/hue remap of the finished frame
    prefs.rs       display.conf preferences (CRT look and skin) in the platform config dir
    mod.rs         Argument parsing, headless screenshots, resizable minifb event loop, icon setup
tests/
  acid_lab_tests.rs 7 integration tests for the Acid Lab (shortcut, grid, knobs, record, project/XM bounce)
  ui_tests.rs    81 integration tests for editing, mouse block selection/header track select/edge auto-scroll, clipboard scopes, pattern tools, chords, Starter Kit, Sound Lab, sample-map paint/MAP ALL, instrument/sample workflow actions, envelope graph click/drag with shared ticks and right-click point delete, Launchkey mapping/LEDs, edit/record modes, live recording, global undo/redo history and labels, MIDI rescan/pattern WAV actions, transport, mixer volume/master controls, audio monitor/clipping counters/limiter settings, transparent lookahead limiter and smooth full-width play-row tint/follow scroll, alternating channel-lane shading and beat-row background bands, contextual F1/dialog help, dialogs, file I/O, Arranger, Jam, BEAT drum machine grid/kits/swing/randomize, rendering
  skin_tests.rs  6 integration tests for skins: every rendered colour of every screen/dialog
                 mapped by every skin (Default bit-identical), Ctrl+Shift+G, the VIS picker
                 (also through CRT curvature) and --skin screenshots
docs/
  index.md                GitHub Pages home page (MkDocs Material)
  USER_GUIDE.md           Friendly walkthrough, workflow recipes and key reference
  MIDI_AND_LAUNCHKEY.md   Complete MIDI keyboard + Novation Launchkey Mini MK3 guide
  REFERENCE.md            Complete controls, effects, MOD format/export, CLI, testing and scope
  HELP_AND_TUTORIAL.md    F1 / ? contextual help, MANUAL tab and LoomTrak Academy lessons
  BUILDING_AND_CLI.md     Install, build, GUI/CLI options, testing, docs build, release packaging
  PROJECT_AND_LICENSE.md  MIT license, terms, dependency notices, credits and contributing
  requirements.txt        Pinned MkDocs / Material versions for the docs site
  stylesheets/extra.css   Retro VGA documentation theme overrides
  assets/brand/           Logo/favicon copies used by MkDocs theme
mkdocs.yml        GitHub Pages documentation site configuration
assets/
  demo.xm        Generated sample of the built-in demo (regenerate with `loomtrak demo`)
  loomtrak.desktop
  icons/         Pixel grids, PNG sizes, SVG, Windows ICO
  screenshots/   UI screenshots used in the docs (skins/ holds the skin gallery)
tools/
  mkdocs_hooks.py                  Copies repo assets/screenshots into the built docs site
  update-third-party-licenses.py   Regenerates THIRD_PARTY.md and THIRD_PARTY_LICENSES.md
packaging/
  arch/PKGBUILD          Arch Linux package recipe
  windows/loomtrak.iss   Inno Setup installer script (Windows x64)
.github/workflows/
  release.yml            Tag-triggered Linux x64 + ARM64 (.deb/tar.gz), AppImage, Arch, macOS and Windows builds
  docs.yml               Builds and deploys the MkDocs Material docs site to GitHub Pages on main
```

---

## Testing

```bash
cargo test          # 273 tests: 179 library unit tests + 94 integration tests (81 UI + 7 Acid Lab + 6 skin)
cargo test --release
cargo build --release
```

The suite covers XM/MOD/WAV parsing and round-trips, S3M/IT import (synthetic
modules, IT2.14/2.15 decompression known-answer vectors and compressor round
trips, truncated/corrupt-file robustness), pattern loops/delays/
breaks/jumps, envelope and panning/volume behavior, ping-pong playback, pattern
editing and block operations, playback follow, dual-engine toggle, FX Assist
mapping and UI flow, instrument/sample editing, Live Jam, Arranger lanes and
`.loomtrak` projects, pause/resume, Song Info, guided tutorial, contextual help
topics/maps/dialog `?` navigation, visualizer FFT/scopes/spectrum, the ACID-1
synth (pitch accuracy, filter stability at full resonance, accent build-up,
constant-time legato slides, gate, automation, mixer/mute/FX/export paths,
project round-trip and XM/MOD bounce) and Acid Lab editing, interactive
scrollbars, background WAV export progress/cancel, aspect-fit mouse mapping for
resized windows, every screen/dialog render, and application-icon decoding.

Detailed compatibility cross-checks performed during development (libopenmpt /
ffmpeg decode checks, ProTracker MOD comparisons against libxmp test modules,
and live X11 GUI verification) are recorded in
[`docs/REFERENCE.md`](docs/REFERENCE.md#testing-and-verification).

If you change dependencies, regenerate the third-party notices (requires Python
3 with the crate sources extracted by Cargo):

```bash
python3 tools/update-third-party-licenses.py
```

---

## Compatibility and scope

LoomTrak is a from-scratch tracker, not a cycle-exact reproduction of the 1990s
binaries. It loads and saves XM, loads/exports classic 31-sample ProTracker
MODs, opens S3M and IT modules by converting them to the XM engine (Adlib/OPL
instruments, IT new-note actions, filters and pitch envelopes are not
supported), and stores native `.loomtrak` projects with arranger-lane data. It does
not implement 15-sample Soundtracker MODs, Startrekker FLT8 split patterns,
ADPCM/OXM compressed XM samples, XM stereo samples, or XI instruments. MOD
export is explicitly loss-aware and prints a conversion report. See
[Scope and known differences](docs/REFERENCE.md#scope-and-known-differences-from-the-original-trackers)
for the full list of limits and design choices.

---

## Contributing

Issues, bug reports and pull requests are welcome on
[GitHub](https://github.com/franticnick/loomtrak). Before submitting a change:

1. Keep the retro, dependency-light design; avoid new heavyweight or copyleft
   dependencies. All Rust dependencies must remain permissively licensed
   (MIT/Apache-2.0-compatible); run `python3 tools/update-third-party-licenses.py`
   if dependencies change.
2. Run `cargo fmt --check`, `cargo test` and `cargo build --release`.
3. Update docs/screenshots when behavior or controls change.
4. By contributing, you agree your contribution is licensed under the
   project's MIT License.

---

## License, terms and third-party software

- **License:** LoomTrak is released under the **MIT License** — see
  [`LICENSE`](LICENSE). `Cargo.toml` declares `license = "MIT"`.
- **Terms of Use:** see [`TERMS_OF_USE.md`](TERMS_OF_USE.md). LoomTrak is
  provided **“as is”, without warranties of any kind**; you use it at your own
  risk and are responsible for backing up your work, safe listening volume,
  and having the rights to any music/samples you load or distribute. To the
  fullest extent permitted by law, the authors, contributors and distributors
  are **not liable for any loss, damage or other liability** connected with
  the software.
- **Third-party software:** direct dependencies are `cpal` (Apache-2.0),
  `minifb` (MIT OR Apache-2.0), `font8x8` (MIT), `libc` (MIT OR Apache-2.0)
  and `midir` (MIT). All 194 third-party packages pinned in `Cargo.lock` use
  permissive licenses; the Linux build compiles 42 of them. Full inventory,
  system-library notes and behavioral references are in
  [`THIRD_PARTY.md`](THIRD_PARTY.md); verbatim license and notice texts are in
  [`THIRD_PARTY_LICENSES.md`](THIRD_PARTY_LICENSES.md). No GPL/LGPL/AGPL code is
  required or copied by this repository's build.
- **Community credits:** the **Visualizer** (VIS tab: channel scopes, 40-band
  FFT spectrum, stereo vectorscope and deck SCOPE toggle) was ported from
  [ShAIWhisperer's LoomTrak fork](https://github.com/ShAIWhisperer/loomtrak)
  (MIT) — thank you!
- **Name & independence:** LoomTrak is an independent project and is not
  affiliated with or endorsed by the authors or rights holders of FastTracker
  II or ProTracker. “FastTracker”, “FastTracker II” and “ProTracker” are used
  only to describe file-format and workflow compatibility. The name “LoomTrak”
  was chosen after checking web/trademark searches, package registries and
  domain/DNS availability.

<p align="center"><sub>Built with Rust · XM + MOD · dual-engine retro tracker</sub></p>
