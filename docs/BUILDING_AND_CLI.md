---
title: Building, CLI & Publishing
description: Build LoomTrak from source, use every GUI and CLI option, run tests, and build the documentation site.
---

# Building, CLI & Publishing

This page covers installing LoomTrak, building from source, every command-line
option, headless screenshots, testing and building this documentation site.

---

## Quick start

### Requirements

- **Rust 1.85 or newer** (edition 2021, MSRV 1.85). Install via
  [rustup](https://rustup.rs/).
- **Linux build tools and ALSA headers** (for audio output), plus `pkg-config`:

    === "Debian / Ubuntu"
        ```bash
        sudo apt-get install -y build-essential pkg-config libasound2-dev
        ```

    === "Fedora"
        ```bash
        sudo dnf install -y gcc pkgconf-pkg-config alsa-lib-devel
        ```

    === "Arch Linux"
        ```bash
        sudo pacman -S --needed base-devel pkgconf alsa-lib
        ```

- A working **X11 or Wayland** desktop session for the window. `minifb` loads
  X11/Wayland client libraries dynamically at runtime.
- **macOS and Windows** are supported by the upstream `cpal`/`minifb` crates,
  but LoomTrak is currently built and tested primarily on Linux.

### Prebuilt packages

Download the latest release from
**[GitHub Releases](https://github.com/franticnick/loomtrak/releases)**:

| Platform | Packages |
|---|---|
| Linux x64 | `.deb`, `AppImage`, portable `.tar.gz` |
| Linux ARM64 / Raspberry Pi | `.deb`, portable `.tar.gz` (`linux-aarch64`; 64-bit Raspberry Pi OS, Pi 4/5 recommended) |
| Arch Linux x64 | `.pkg.tar.zst` (`sudo pacman -U ...`) |
| macOS | universal `.dmg` / app `.zip` (Intel + Apple Silicon) |
| Windows x64 | Inno Setup installer `.exe`, portable `.zip` |

### Build from source

```bash
git clone https://github.com/franticnick/loomtrak.git
cd loomtrak
cargo build --release
./target/release/loomtrak
```

On Windows the binary is `target\release\loomtrak.exe`. Open a module directly:

```bash
./target/release/loomtrak song.xm
./target/release/loomtrak song.mod
./target/release/loomtrak project.loomtrak
```

Release builds use thin LTO, one codegen unit, symbol stripping and
`panic = "abort"` (see `Cargo.toml`).

The app opens with the built-in procedurally synthesized demo **“Neon
Circuit”**, stopped and ready to play. If no audio output device is available,
playback, VU meters and scopes continue in a silent clock-driven mode.

!!! tip "First launch"
    Press **`F5`** to play, **`Ctrl+T`** for the interactive tour, and **`F1`**
    (or **`?`** in any dialog) for contextual visual help. See the
    [User Guide](USER_GUIDE.md) for the full workflow.

---

## GUI options

```text
loomtrak [OPTIONS] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.loomtrak]
```

| Option | Description |
|---|---|
| `--screenshot FILE.ppm` | Render the initial screen (or open dialog) to a binary PPM and exit; needs no display |
| `--screen NAME` | Initial editor screen: `pattern`, `instrument`, `sample`, `orders`, `arranger`, `jam`, `help`, `tutorial`, `vis`, `beat`, `acid` (with `--screenshot`, `beat` loads the PUNCH kit and the DISCO preset and starts playback briefly so the playhead shows; `acid` loads the demo line if the song has no ACID-1 instrument) |
| `--crt LOOK` | CRT display look for this session: `off`, `clean`, `arcade` (overrides the saved look; with `--screenshot` the PPM is 1920×1080 through the CRT) |
| `--skin NAME` | Colour skin for this session: `default`, `amber`, `phosphor`, `funky`, `disco`, `hiphop`, `rock`, `modern`, `futuristic`, `vaporwave` (full names such as `"Retro Amber"` work too; overrides the saved skin and applies to `--screenshot`) |
| `--dialog NAME` | Open a dialog immediately (useful with `--screenshot`): `open`, `save`, `project`, `export`, `import`, `message`, `confirm`, `prompt`, `fxassist`, `tools`, `soundlab`, `soundlab-chip`, `lanepicker`, `info`, `audio`, `masterfx`, `help` |
| `--mute-audio` | Do not open an audio device (testing/headless) |
| `--no-midi` | Do not connect MIDI input ports |
| `--scale 1\|2` | Initial window scale: `1` = 960×540, `2` = 1920×1080 (default 2; default **1 on Linux ARM64**); the window is freely resizable with aspect-fit scaling |
| `--help`, `-h` | Print CLI help (depending on argument position; see `loomtrak --help`) |

Examples:

```bash
# Render the Pattern contextual help screen headlessly
./target/release/loomtrak --screenshot pattern-help.ppm --screen pattern --dialog help

# Render the Pattern screen headlessly
./target/release/loomtrak --screenshot pattern.ppm --screen pattern --mute-audio --no-midi

# Render the Visualizer in the Disco skin, and the pattern editor in Retro
# Amber through the ARCADE CRT (1920x1080)
./target/release/loomtrak --skin disco --screen vis --screenshot disco-vis.ppm
./target/release/loomtrak --skin amber --crt arcade --screenshot amber-crt.ppm

# Measure the skin remap cost per frame (release build)
cargo test --release --test skin_tests -- --ignored --nocapture
```

The window is a 960×540 logical 16:9 canvas that scales with aspect-fit
letterboxing to any window size. Every scrollbar supports click-to-jump, thumb
dragging and mouse wheel; the right sidebar keeps the Instruments list, AUDIO
strip, Mixer and Inspector visible on every screen.

---

## CLI commands

```text
loomtrak [OPTIONS] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.loomtrak]   Open GUI
loomtrak render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]
loomtrak info <FILE>                                  Print module metadata (+ S3M/IT import notes)
loomtrak export-mod <FILE> [-o OUT.mod]               Export 4-channel MOD
loomtrak demo [OUT.xm]                                Write built-in demo XM
loomtrak acid-demo [OUT] [--bare]                     Write the ACID-1 synth demo groove
loomtrak samplepack [DIR]                             Export Starter Kit WAVs + starter.xm
loomtrak help | --help                                Show help
loomtrak version | --version                          Show version
```

### `loomtrak render`

Render a module/project to a **16-bit stereo WAV** using the offline engine.

| Option | Default | Notes |
|---|---|---|
| `-o`, `--output OUT.wav` | input path with `.wav` extension | Output WAV path |
| `--rate HZ` | `44100` | 8000–192000 Hz |
| `--duration`, `--seconds SECS` | `600.0` | 0.1–7200 seconds; safety cap for looping songs |

- Plays from order 0 row 0 through the song; stops when playback would leave
  the last order, or at `--duration` for looping songs (`Bxx` jumps).
- The last 5 ms are faded to avoid end clicks.
- Prints rendered duration, frame count, peak and RMS.
- CLI rendering uses the module data directly with default mixer settings
  (unity master/channel gain, no mute/solo). GUI `F11` export captures your
  live master/channel/mute/solo mix instead.

```bash
./target/release/loomtrak render assets/demo.xm -o demo.wav --rate 48000 --duration 60
```

### `loomtrak info`

Prints name, tracker/author, channels, orders/restart, patterns (first 8 with
rows/event counts), speed/BPM, arranger overrides, frequency engine, estimated
duration, order list and up to 16 non-empty instruments with sample details and
envelope summaries.

```bash
./target/release/loomtrak info assets/demo.xm
```

### `loomtrak export-mod`

Export a module as a **4-channel ProTracker MOD** (`-o` / `--output`, default
input path with `.mod`). Arranger lanes are flattened first; samples convert to
8-bit; octave folding, 64-row/pattern limits and unsupported-effect warnings are
printed. The output is validated by the test suite and decodes in libopenmpt.

```bash
./target/release/loomtrak export-mod song.xm -o song.mod
```

### `loomtrak demo`

Write the built-in **Neon Circuit** demo as an XM file (default `demo.xm`).

```bash
./target/release/loomtrak demo demo.xm
```

### `loomtrak acid-demo`

Writes a demo groove for the **ACID-1** live synth: the acid line with
accents, slides and `Oxx` filter sweeps plus kick, snare and hats (4
channels, 6 orders, ~45 s). The default output is `acid_demo.loomtrak`, a
project that keeps the synth live. With an `.xm` name the synth is bounced to
a sample (the command prints which instrument was bounced). `--bare` writes
only the acid line on one pattern (64 rows, rising cutoff), handy for
listening to the synth alone.

```bash
./target/release/loomtrak acid-demo acid.loomtrak
./target/release/loomtrak render acid.loomtrak -o acid.wav --duration 45
```

### `loomtrak samplepack`

Write the 28-instrument **Starter Kit** to a directory (default
`starter-kit/`): 28 mono 16-bit 8363 Hz WAV files (`01_kick_tight.wav`,
`02_kick_deep.wav`, …) plus `starter.xm` with the kit loaded into instruments
01–28 and an empty pattern.

```bash
./target/release/loomtrak samplepack my-pack
```

### `loomtrak help` / `version`

Print the built-in usage text or version string. Shell examples in these docs
assume the binary is on `PATH` or called as `./target/release/loomtrak`.

---

## Audio, MIDI and platform notes

- **Audio backend:** CPAL opens an output stream; on Linux this uses ALSA
  (PipeWire systems normally provide the ALSA compatibility layer). LoomTrak
  requests a 1024-frame fixed buffer (~23 ms at 44.1 kHz, or four 256-frame
  ALSA periods) with a 512-frame buffer and then the device default as
  fallbacks. This keeps keyboard preview responsive while giving the audio
  callback enough slack to avoid underrun clicks under CPU load. If no audio
  device is available it runs in silent clock mode.
- **MIDI input:** all MIDI input ports are opened at startup unless
  `--no-midi` is passed; Launchkey ports are configured automatically.
  Top-bar **`RESCAN`** / `Ctrl+Shift+R` closes and reopens MIDI ports for
  devices plugged in after launch. See [MIDI & Launchkey](MIDI_AND_LAUNCHKEY.md).
- **Raspberry Pi / ARM64 Linux:** build and run on 64-bit Raspberry Pi OS (Pi
  4/5 recommended) with the same prerequisites; use `rustup` for Rust 1.85+.
  Release builds include `loomtrak_*_arm64.deb` and
  `LoomTrak-*-linux-aarch64.tar.gz`; the GUI defaults to `--scale 1` (960×540)
  on ARM64, pass `--scale 2` for FullHD.
- **File formats:** XM 1.04 load/save, ProTracker MOD load and 4-channel export,
  native `.loomtrak` projects (XM data + arranger matrix), WAV import and
  render. Details and limits are in the [Reference](REFERENCE.md).

---

## Browser build (WebAssembly)

`web/` holds a small crate that compiles LoomTrak to WebAssembly and a page
that runs it: same screens, CRT, skins and visualizer, Web Audio output, keyboard and
mouse input, and opening XM / MOD / `.loomtrak` files from a picker or by drag
and drop.

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked
web/build.sh
python3 -m http.server -d web/dist 8080   # then open http://localhost:8080
```

Every push to `main` rebuilds this and publishes it to GitHub Pages at
`/play/`, next to this documentation (`.github/workflows/docs.yml`).

Browser limits: WAV export, saving and MIDI need the desktop app, and the
browser keeps Ctrl+N, Ctrl+T and Ctrl+W for itself. The CRT renders on one
thread in the browser and drops to 960x540 output if 1920x1080 frames are slow.
The **SKIN** button (or `Ctrl+Shift+G` on the canvas) cycles colour skins; the
page remembers the last one in `localStorage`.

## Testing

```bash
cargo test               # 273 tests: 179 library unit + 94 integration (81 UI + 7 Acid Lab + 6 skin)
cargo test --release
cargo build --release
```

The suite covers XM/MOD/WAV parsers and round-trips, pattern machinery
(loops/delays/breaks/jumps), envelopes and volume/panning behavior, ping-pong
playback, pattern editing and block operations, playback follow, dual-engine
toggle, FX Assist mapping and UI flow, instrument/sample editing, Live Jam,
Arranger lanes and `.loomtrak` projects, pause/resume, Song Info, guided
tutorial, contextual help topics/maps/dialog `?`/navigation, visualizer FFT/
scopes/spectrum, BEAT drum synthesis (determinism, no NaN/clipping, kick pitch
drop, decays, spectral brightness) and the BEAT grid (steps, accents, swing,
kits, randomize, XM round trip), interactive
scrollbars, mixer volume/master scaling and fader drag/reset, Launchkey
mapping/LED feedback, background WAV export progress/cancel, aspect-fit mouse
mapping, single-pattern WAV export, sample-map paint/MAP ALL, instrument/sample
workflow actions, MIDI rescan request/state reset, transparent lookahead
limiter ceiling/waveform preservation, audio monitor DSP load/peak/counters and limiter settings, alternating channel-lane backgrounds and beat/bar row bands, all eight demo lanes populated, soft full-width pattern play-row tint,
centered continuous follow rotation/neighbouring-pattern context/row progress, every screen/dialog render, embedded application icon decoding, and the
ACID-1 live synth (DSP, engine/mixer paths, project `SYNT` chunk, XM/MOD
bounce) plus Acid Lab editing (`tests/acid_lab_tests.rs`).

Compatibility cross-checks performed during development (libopenmpt/ffmpeg
decode checks, ProTracker MOD comparisons against libxmp test modules, live X11
GUI verification) are documented in
[Reference → Testing and verification](REFERENCE.md#testing-and-verification).

---

## Documentation site

This site is built with [MkDocs](https://www.mkdocs.org/) and
[Material for MkDocs](https://squidfunk.github.io/mkdocs-material/), and is
deployed to GitHub Pages by `.github/workflows/docs.yml` on pushes to `main`
and manual dispatches.

### Build or preview locally

```bash
python3 -m venv .venv-docs
.venv-docs/bin/pip install -r docs/requirements.txt
.venv-docs/bin/mkdocs serve        # live preview at http://127.0.0.1:8000
.venv-docs/bin/mkdocs build --strict
```

The site source lives in `docs/`; configuration is `mkdocs.yml`.
`tools/mkdocs_hooks.py` copies the repository `assets/` tree (screenshots,
icons) into the built site after MkDocs finishes, so Markdown image links like
`../assets/screenshots/pattern.png` work on both GitHub and the published site.

### Refreshing documentation screenshots

The images in `assets/screenshots/` are 960×540 palette PNGs rendered from the
current release. Most screens have a direct headless command:

```bash
./target/release/loomtrak --screenshot pattern.ppm --screen pattern
./target/release/loomtrak --screenshot instrument.ppm --screen instrument
./target/release/loomtrak --screenshot fx-assist.ppm --dialog fxassist
./target/release/loomtrak --screenshot audio-monitor.ppm --dialog audio
./target/release/loomtrak --screenshot master-fx.ppm --dialog masterfx
./target/release/loomtrak --screenshot beat.ppm --screen beat
./target/release/loomtrak --screenshot acid-lab.ppm --screen acid
```

Live states (`playing.png`, an active `audio-monitor.png` and `wav-export.png`)
are captured with the app in playback or WAV-export state. Re-render affected
images whenever UI layout, hints or dialogs change, and keep the PNGs in
`assets/screenshots/` in sync with the docs and README.

### Publishing to GitHub Pages

1. In the GitHub repository open **Settings → Pages**.
2. Under **Build and deployment** choose **Source: GitHub Actions**.
3. Push to `main` (changing `docs/`, `mkdocs.yml`, `assets/` or the workflow)
   or run **Actions → Docs → Run workflow**.
4. The workflow builds with `mkdocs build --strict`, uploads the `site/`
   artifact and deploys it.

The expected public URL is **<https://shaiwhisperer.github.io/loomtrak/>**
(project Pages URL for `franticnick/loomtrak`).

---

## Release packaging

Pushing a version tag (`v*`) runs `.github/workflows/release.yml`, which builds
and publishes:

- Linux x64 `.deb`, `AppImage` and portable `.tar.gz`
- Linux ARM64 / Raspberry Pi `.deb` and portable `.tar.gz` (built on an ARM64 runner)
- Arch Linux `.pkg.tar.zst`
- macOS universal `.dmg` and app `.zip`
- Windows Inno Setup installer and portable `.zip`

The same workflow runs `cargo test --locked` before packaging. Local packaging
sources live under `packaging/` (`arch/PKGBUILD`, `windows/loomtrak.iss`,
`linux/` Debian assets).

---

See also: [Project & License](PROJECT_AND_LICENSE.md) ·
[Reference](REFERENCE.md) · [Back to docs home](index.md)
