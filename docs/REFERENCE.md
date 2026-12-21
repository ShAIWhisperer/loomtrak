# LoomTrak Reference

Complete keybindings, effect coverage, command-line options, file-format
details, test coverage and known differences from the original trackers.

- New here? Start with the [docs home](index.md) and [Quick start](BUILDING_AND_CLI.md#quick-start).
- Prefer a guided walkthrough? Read the [User Guide](USER_GUIDE.md) or press
  **`Ctrl+T`** inside the app for the 10-lesson **LoomTrak Academy** tutorial.
- Press **`F1`** (or **`?`** in any dialog) for the visual contextual help overlay; the **`MANUAL`** tab is the full key reference.
- Using a MIDI keyboard or Launchkey Mini MK3? The dedicated
  [MIDI & Launchkey guide](MIDI_AND_LAUNCHKEY.md) explains every message,
  pad layout, LED color, knob mapping and troubleshooting step.

## Contents

1. [Command line](#command-line) — GUI flags, examples and WAV export behavior
2. [Controls](#controls) — global keys, contextual help, MIDI keyboard, tutorial, Song Info, dual engine,
   pattern editing, FX Assist, instruments/samples, Orders, Song Arranger,
   Live Jam, the [Master FX rack](#master-fx-rack-ctrlb-mixer-fx), the
   [BEAT drum machine](#beat-drum-machine-ctrlshiftb-beat-tab) and the
   [ACID-1 synth / Acid Lab](#acid-1-live-synth-and-acid-lab-ctrlshifta-acid-tab)
3. [Supported effects](#supported-effects) — the 38 XM effect entries plus
   [synth automation](#synth-automation-effects)
4. [ProTracker MOD support](#protracker-mod-support) — loading, playback and
   [4-channel MOD export](#protracker-mod-export)
5. [S3M and IT import](#s3m-and-it-import) — Scream Tracker 3 / Impulse
   Tracker loading, effect conversion and what is approximated
6. [Testing and verification](#testing-and-verification) — test coverage and
   compatibility cross-checks
7. [Scope and known differences from the original trackers](#scope-and-known-differences-from-the-original-trackers)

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
loomtrak acid-demo [OUT] [--bare]            Write the ACID-1 demo groove: .loomtrak (default
                                             acid_demo.loomtrak) keeps the synth live, .xm bounces
                                             it to a sample; --bare = the acid line on its own
loomtrak samplepack [DIR]                    Export Starter Kit WAV samples + starter.xm
loomtrak help | --help                       Show help
loomtrak version | --version                 Show version
```

GUI options (mainly for testing and documentation):

```text
--screenshot FILE.ppm    Render one screen to a binary PPM and exit (needs no display)
--screen NAME            pattern | instrument | sample | orders | arranger | jam | help | tutorial | vis | beat | acid
--crt LOOK               off | clean | arcade (CRT look; screenshots become 1920×1080)
--skin NAME              default | amber | phosphor | funky | disco | hiphop | rock | modern |
                         futuristic | vaporwave (colour skin; also full names like "Retro Amber")
--dialog NAME            open | save | project | export | import | message | confirm | prompt | fxassist | tools | soundlab | soundlab-chip | lanepicker | info | audio | masterfx | help
--mute-audio             Do not open an audio device
--no-midi                Do not connect MIDI input ports
--scale 1|2              Initial window scale: 1 = 960×540, 2 = 1920×1080
                         (default 2; default 1 on Linux ARM64; freely resizable)
```

Examples:

```bash
# Write the demo XM, convert it to MOD, and render both
./target/release/loomtrak demo demo.xm
./target/release/loomtrak export-mod demo.xm -o demo.mod
./target/release/loomtrak render demo.mod -o demo.wav --rate 48000 --duration 60

# Inspect a module
./target/release/loomtrak info assets/demo.xm

# Render any editor screen without opening a window
./target/release/loomtrak --screenshot jam.ppm --screen jam

# Compatibility check with ffmpeg/libopenmpt
ffmpeg -i assets/demo.xm -f null -
```

WAV export stops when playback would leave the last song order; for modules
that loop forever via `Bxx` jumps it stops at `--duration` (default 600 s).
The last 5 ms are faded to avoid end clicks.

GUI WAV export (`F11`, *Orders → Exp WAV*, or the file browser Export button)
captures the current mixer state (master volume, per-channel faders, mute and
solo) so the mixdown matches live playback. Top-bar **`PAT WAV`** (or
`Ctrl+Shift+W`) is a separate export mode that renders only the currently
selected pattern/order slot **once** (suggested filename `<song>_Pxx.wav`),
ignoring other orders and arranger lane overrides; it uses the same background
progress dialog, mixer snapshot and safe cancel. It runs on a background thread and
shows a retro **EXPORTING WAV** dialog with a segmented progress bar, rendered
seconds vs. estimated song length, an extended-render indicator for looping
songs, and a **CANCEL EXPORT** button (`Esc` also cancels). The interface stays
responsive while rendering. The exporter streams 16-bit PCM into a hidden
temporary file and renames it into place on success, so cancelling or an error
never deletes an existing output file and leaves no partial `.part` file
behind.

![WAV export progress dialog](../assets/screenshots/wav-export.png)

MOD export prints conversion notes to stderr (CLI) or shows a summary dialog
(GUI); see [ProTracker MOD export](#protracker-mod-export).

## Controls

Press **F1** inside the app for the visual contextual help overlay on the current screen or dialog; the **MANUAL** tab opens this full reference. Every dialog header also has a **`?`** button.

### Global

| Key | Action |
|---|---|
| `F1` | Toggle contextual visual help for the current screen or dialog (top-bar `? HELP F1` and dialog `?` buttons do the same) |
| `F2` / `F3` / `F4` / `F12` | Pattern editor / Instrument editor / Sample editor / Orders & song settings |
| `Ctrl+J` or the `JAM` tab | Live Jam clip launcher |
| `Ctrl+K` or the `VIS` tab | Visualizer: per-channel scopes (click = mute), 40-band spectrum analyzer, stereo vectorscope/correlation, CRT controls; click the deck `SCOPE` box to flip it to a mini spectrum |
| `Ctrl+G` | Cycle the CRT display look OFF → CLEAN → ARCADE (settings saved to `display.conf`) |
| `Ctrl+Shift+B` or the `BEAT` tab | **BEAT** drum machine: 16-step grid of synthesized drums written into the current pattern (see [BEAT drum machine](#beat-drum-machine-ctrlshiftb-beat-tab)) |
| `Ctrl+Shift+G` | Cycle the colour skin (works on every screen, over dialogs and F1 help; saved to `display.conf`) |
| `Ctrl+Shift+A` or the `ACID` tab | **Acid Lab**: ACID-1 live bass synth with a 16/32-step accent/slide grid |
| `Ctrl+B` or the mixer `FX` button | Open the **Master FX** rack (filter, bitcrusher, delay, reverb on the master output and WAV exports); `Ctrl+B` again closes it |
| `F5` / `F6` / `F7` / `F8` | Play song / Play pattern / Play from cursor order+row / Stop |
| `P` or `Pause`, or top-bar `PAUSE`/`RESUME` | Pause / resume playback in place (position, row, tick, envelopes and sample offsets freeze; audio goes silent until resumed) |
| `I`, or click the song name in the top bar | Open **Song Info**: name, author/tracker, format, source path/size, engine, channels, speed/BPM, patterns/orders, instruments/samples, arranger overrides and estimated length, with **Rename Name** and **Edit Author** buttons |
| `F9` / `F10` / `F11` | Open module / Save module as XM / Export song to WAV |
| `Ctrl+Shift+W` or top-bar `PAT WAV` | Export only the current pattern to WAV once |
| `Ctrl+Shift+R` or top-bar `RESCAN` | Close and reopen all MIDI inputs (re-applies Launchkey DAW setup) |
| `Ctrl+M` | Export as ProTracker MOD |
| `Ctrl+O` / `Ctrl+S` / `Ctrl+N` | Open / Quick save / New module |
| `Ctrl+I` | Import a WAV sample into the current instrument |
| `Ctrl+Z` / `Ctrl+Y` / `Ctrl+Shift+Z` | Undo / Redo any module edit (pattern, instrument, sample, arranger, orders, song settings); visible UNDO/REDO buttons live in the sidebar Inspector and Pattern toolbar |
| `Ctrl+F` | Toggle pattern-view follow during playback |
| `Ctrl+R` | Arm / disarm live recording (`REC`); top-bar/toolbar `REC` buttons also toggle it |
| `Ctrl+H` / `Ctrl+Shift+H` | Toggle chord mode (spread notes across channels) / cycle chord type |
| `Ctrl+P` | Open Pattern Tools (on the Pattern screen) |
| `Ctrl+W` | Toggle pattern wrap into the next order/pattern (on the Pattern screen) |
| `Ctrl+T` | Open the Guided Tutorial (LoomTrak Academy); remembers the last lesson |
| `Ctrl+Shift+M` or the `MATRIX` tab | Open the Song Arranger / channel-lane matrix |
| `Ctrl+Shift+S` | Save a native `.loomtrak` project (keeps arranger lanes) |
| `Ctrl+Up` / `Ctrl+Down` | Previous / next instrument (previous / next slot on Orders & Matrix screens) |
| `Esc` | Close dialog / cancel numeric edit / clear selection / stop playback / back to pattern |
| Help overlay `Left`/`Right`/`Up`/`Down`, `PgUp`/`PgDn`, wheel | Previous / next contextual help topic |
| Help overlay `Esc` / `F1` | Close help and return to the screen/dialog untouched |
| Mouse wheel over sidebar | Instruments list steps selection; mixer pages 10-channel banks |
| Sidebar mixer volume bar / numeric readout | Drag channel fader 0–200%; click the number to reset that channel to 100% |
| Sidebar `MSTR` strip | Drag master output 0–200%; `-`/`+` step 5%; click the percentage to reset 100% |
| Sidebar `AUDIO` strip | Smoothed DSP load bar, held/slow-release pre-limiter peak (`-inf`/whole dBFS, 8 Hz refresh), limiter-hit `L` and hard-clip `C` counts; click to open **Audio Monitor & Limiter** |
| Sidebar `FX` button (end of the `MSTR` row) | Opens the Master FX rack; lit green while the rack is enabled with at least one module on (yellow: modules on but rack bypassed) |
| Master FX dialog | `Up`/`Down` select a parameter, `Left`/`Right` adjust (`Shift` = bigger steps), `Space` toggles the selected module, `F`/`C`/`D`/`R` toggle Filter/Crusher/Delay/Reverb, `B` bypasses the rack, `1`–`6` load presets, `Esc`/`Enter`/CLOSE; click chain boxes/`ON` buttons, `-`/`+` steppers or level-bar segments |
| Audio Monitor & Limiter dialog | `L` toggle limiter, `Left`/`Right` ceiling preset (-0.2/-1/-3/-6 dBFS), `M` lower MSTR by 5%, `R` reset counters, `Esc`/`Enter`/CLOSE |
| Window edges/corners | Resize freely; 16:9 content scales with aspect-fit letterboxing |

### MIDI keyboard input

LoomTrak connects automatically to **all available MIDI input ports** at
startup (ALSA sequencer on Linux, CoreMIDI on macOS, WinMM on Windows); the
connected port names are printed to stderr and shown in the status bar. Pass
`--no-midi` to disable MIDI input.

- Note-on previews the selected instrument (`F4` previews the selected sample
  directly; `JAM` applies scale lock when enabled). Volume/panning envelopes and
  auto-vibrato are applied to MIDI previews too.
- With `F2` Pattern, EDIT on, the cursor in the note column, and playback
  stopped/paused, incoming MIDI notes are step-written at the cursor using the
  selected instrument and advance by the edit step. During playback, EDIT
  without REC only auditions; REC records live at the playhead. Notes outside
  the XM range (C-0..B-7) are ignored.
- With `REC` armed (`Ctrl+R` / top-bar `REC`) while playback runs on `F2`
  Pattern, MIDI and computer-keyboard notes are **live-recorded** at the
  playing pattern/row on the selected channel (row-quantized, regardless of
  cursor column); key release writes `OFF` at the release row if later and
  still empty. Stopping playback clears held-note state.
- The sustain pedal (CC64) holds notes after key release (and delays live
  note-offs until pedal-up); CC120/CC123 clear sounding notes. Velocity,
  aftertouch, pitch bend and MIDI clock are not interpreted (velocity 0 note-on
  is treated as note-off).
- Computer-keyboard piano keys and MIDI notes share the monophonic preview; a
  MIDI note-off/release falls back to the most recent held MIDI key, if any.
- All MIDI input ports are opened at startup; top-bar **`RESCAN`** (or
  `Ctrl+Shift+R`) closes and reopens them on demand for devices plugged in
  later, re-applying Launchkey DAW mode. Use `--no-midi` to disable MIDI.

### Novation Launchkey Mini

Ports whose names contain `Launchkey` are classified as the performing port
(keys, Drum/Custom pads, custom knobs) or the DAW port (`DAW`, `MIDI 2`, `#2`,
`MIDIIN2`). When a Launchkey is present at startup LoomTrak opens its DAW output
port, sends DAW-mode enable (`9F 0C 7F`), selects the Session pad layout
(`BF 03 02`) and Pan pot mode (`BF 09 03`), and appends `Launchkey ready` to the
status bar. On exit it sends DAW-mode off (`9F 0C 00`).

Transport and control buttons:

| Input | Action |
|---|---|
| Ch16 CC 115 (Play, press) | If stopped: play from cursor order/row (`Shift` = loop pattern). If playing: pause resume when paused, otherwise stop. |
| Ch16 CC 117 (Record, press) | Toggle live recording; when stopped the first press also starts a pattern loop. |
| Ch16 CC 104 (`>` Scene Launch) | Play/loop current pattern; on `JAM` launches the selected clip. |
| Ch16 CC 105 (Stop/Solo/Mute) | Cycle bottom-pad mode `CLIPS` → `STOP` → `SOLO` → `MUTE` → `CLIPS`. |
| CC 108 (Shift) | Tracks Shift state for Play, track navigation, Master volume (knob 4) and selected-channel mixer fader (knob 7). |
| CC 103 / CC 102 (Left/Right; Shift+Arp / Shift+Fixed Chord) | Previous / next channel when Shift is held. |
| Ch16 CC 116 / 118 | Optional Stop / Play-pattern fallbacks (full-size Launchkey transport). |
| MIDI Real-time `0xFA`/`0xFB`/`0xFC` | Start / continue-resume / stop (standalone Play button firmware 1.2+). |
| Ch16 CC 3 (pad layout report) | Tracked: 1 Drum, 2 Session, 5–8 Custom, 9 Device Select, 10 Navigation. |
| Ch16 CC 9 (pot mode report) | Consumed. |

Launchkey's built-in **Arp**, **Fixed Chord**, **Transpose** and **Octave**
controls work in the keyboard hardware and send ordinary MIDI notes/CCs into
LoomTrak, so preview, step entry and live recording capture their output
without extra mapping.

Pads:

- **Drum layout (CC3 = 1):** pads send notes 36–51 on channel 10 and are
  handled like any MIDI note (preview / step / live record).
- **Session layout (default, CC3 = 2):** pads send high notes on channel 1.
  Top-row notes 96–103 toggle mute on channels 1–8. Bottom-row notes 112–119
  perform the current Stop/Solo/Mute mode action on channels 1–8:
  `CLIPS` launches/queues Jam order `jam_page*40 + pad`, `STOP` silences the
  channel immediately, `SOLO` toggles solo, `MUTE` toggles mute.
- Device Select/Navigation pad notes are consumed so they do not play piano
  notes. Custom/Custom-mode pads pass through as normal notes/CCs.

Pad LED feedback (differential updates sent each UI frame, only on change):
Session layout uses static-colour Note On channel 1 LEDs (notes 96–103 top row,
112–119 bottom row). Top row shows mute state (blue unmuted, yellow muted).
Bottom row shows the active Stop/Solo/Mute mode: `CLIPS` (orange selected
order, green playing Jam clip, yellow queued, cyan existing, off missing),
`STOP` (red), `SOLO` (blue soloed, off otherwise), `MUTE` (yellow muted, blue
unmuted). Drum layout uses channel 10 LEDs on pad notes 36–51 with idle color
blue (audition), orange (EDIT), red (REC), turning green while a pad is held.
When the pad layout changes, all 16 LEDs are refreshed for the new layout;
Custom/Custom-mode layouts leave device LEDs unchanged. Launchkey Play/Record/
Shift buttons have no LEDs per Novation's implementation guide.

Knobs (CC 21–28, absolute value 0–127; accepted on the Launchkey ports in both
DAW and custom/user knob modes):

| Knob | Function | Mapping |
|---|---|---|
| 1 | Tempo | 40–240 BPM (`bpm` updated live and in the song header) |
| 2 | Swing | 20–80% row-pair swing; 50% = straight (`40–240`-style center around 64) |
| 3 | Speed | 1–31 ticks/row (live and in the song header) |
| 4 | Global volume (`Shift`: Master volume) | 0–64 global (`Shift`: 0–200% master gain) |
| 5 | Edit step | 0–64 rows |
| 6 | Instrument | 1–128 |
| 7 | Channel (`Shift`: selected channel mixer volume) | 1–module channels (`Shift`: 0–200%) |
| 8 | Order | 1–order count (selects an order) |

Swing timing stretches even rows to `2*s` and shortens odd rows to `2*(1-s)` of
the base tick, preserving average tempo. Swing is a live performance setting
(not stored in XM/MOD); it resets to 50 when a new module is loaded. Master
gain and per-channel faders are also live session settings (0–200%, 100% =
unity); they survive loading another module in the same session and are
captured by GUI WAV export. Knob movements show their values in the status bar.

### Guided tutorial (`Ctrl+T`) and written guide

Press `Ctrl+T` anywhere (outside text prompts) to open **LoomTrak Academy**, a
10-lesson interactive tour: welcome, transport/pause, pattern entry, blocks,
FX Assist, instruments/samples, Orders/Arranger, Live Jam/mixer, files/
projects/export, and the dual engine. Move with `Left`/`Right` (or
`Enter`/`Space`/`Home`/`End`), press the **OPEN …** button to jump to the
editor a lesson describes, and `Ctrl+T` returns to the same lesson when you
come back. The MANUAL tab and contextual help topics also mention `Ctrl+T`.

For a printable/readable walkthrough with workflow recipes (first edit in 60
seconds, making a variation, arranger layering, FX Assist columns, Live Jam
auditioning, exporting safely, and a full key reference), see
[`docs/USER_GUIDE.md`](USER_GUIDE.md).

![Guided tutorial](../assets/screenshots/tutorial.png)

### Contextual help (`F1`, `?` buttons, `MANUAL`)

Press **`F1`** on any main screen, click the top-bar **`? HELP F1`** button, or
press **`F1`** / click the **`?`** button in the top-right of any dialog to open
the visual context help overlay. It stays on top of the current screen/dialog
(dialog state is preserved), dims the background, and shows:

- **SCREEN MAP** — annotated schematic of the current screen/device with
  numbered pins matching the legend; plus a **KEY SHORTCUTS** panel.
- **Guide** — a tagline, short summary and numbered plain-language items
  explaining every mapped region, control and shortcut in context.
- **Topic navigation** — `TOPIC nn/mm` in the header; `< PREV` / `NEXT >`,
  arrow/Page keys or mouse wheel cycle the 8 screen topics (Pattern, Instrument,
  Sample, Orders, Arranger, Jam, Manual, Tutorial) and, when opened over a
  dialog, that dialog's topic.
- **Closing** — `Esc` or `F1` (or CLOSE) returns to the screen/dialog exactly as
  it was. MIDI/Launchkey input is ignored while help is open.
- **Footer actions** — over a screen only: **MANUAL** opens the full-screen
  cheat-sheet (`MANUAL` tab) and **TOUR** opens LoomTrak Academy (`Ctrl+T`).
  Over a dialog only CLOSE is shown so dialog input is never discarded.

Dialog topics cover File (open/save/project/WAV export/MOD export/import),
FX Assist, Pattern Tools, Sound Lab, WAV export progress, Lane Source picker,
Song Info, Confirm, Prompt and Message dialogs. `--dialog help` opens the
overlay for the selected `--screen` in headless screenshots.

### Song info and author metadata

Press `I` or click the module name in the top bar to open **Song Info**. It
shows the module name, author/tracker field, format (`.xm`, `.mod`, `.s3m`,
`.it`, `.loomtrak` or unsaved), source path and file size, modified state, frequency
engine, channel count, speed/BPM, pattern/order counts, used instruments and
samples, arranger lane overrides and estimated song length. **Rename Name**
edits the 20-character module title; **Edit Author** edits the 20-character
tracker/author string.

XM has no dedicated author field: it stores a 20-character module name and a
20-character tracker string, and many XM authors put their name in the tracker
string. LoomTrak labels that field **Author/Tracker** and writes it back to the
XM header and to `.loomtrak` projects. MOD files only store a 20-character
title, so the loader marks their tracker as `MOD import` (S3M and IT files
are marked `S3M import` / `IT import`); editing it is kept in
memory/projects only and is not written to exported `.mod` files (MOD has no
field for it). From a terminal, `loomtrak info FILE` also prints module
details including tracker, counts, speed/BPM, engine, duration, order list,
instruments and arranger override count.

### Dual-engine badge

The top bar shows `XM-LIN` (cyan) or `PT-AMI` (green) next to the LoomTrak
logo. Clicking it toggles the frequency engine:
- **XM linear** — FT2-style linear period table (`XM-LIN`).
- **ProTracker / Amiga** — classic Amiga period table (`PT-AMI`).

The same toggle is available in *Orders → Engine*. Newly loaded XM files
default to XM linear; loaded MOD files default to ProTracker periods. Switching
applies to subsequently triggered notes and pattern effects.

### Pattern editor

| Key | Action |
|---|---|
| `Space` | Toggle EDIT (step entry; amber border) / JAZZ audition (starts OFF); tool bar `EDIT` button mirrors it |
| `Enter` | Open **FX Assist** for the cursor cell (effect picker + parameter editor) |
| `Ctrl+1`–`Ctrl+9` / `Ctrl+0` | Set edit step 1–9 / 0 rows (0 = stay on row) |
| `Ctrl+-` / `Ctrl+=` | Decrease / increase edit step (0–64) |
| `Ctrl+R` or `REC` button | Arm / disarm live recording during playback |
| `Ctrl+P` or `TOOLS` button | Open Pattern Tools (fill, reverse, fade, echo, log interp) |
| `Ctrl+W` or `WRAP` button | Toggle pattern wrap into next order/pattern |
| `Ctrl+H` / `Ctrl+Shift+H` | Toggle chord mode / cycle chord type |
| `Insert` | Insert a blank row at the cursor in the current channel (EDIT mode; shifts down) |
| `Shift+Delete` | Delete the cursor row in the current channel (EDIT mode; shifts up) |
| Arrow keys | Move row and cell cursor; Left/Right walks every digit |
| Mouse drag in grid | Select a rectangular block (press, drag across rows/channels, release; drag above/below edges to auto-scroll; `Shift+click` extends) |
| Click channel header (`CHxx`) | Select the whole channel track (all rows); Shift+click still toggles mute |
| `Shift+Up/Down`, `Shift+PgUp/PgDn`, `Shift+Home/End` | Extend block selection by rows |
| `Shift+Left/Right` | Extend block selection by channel |
| `Tab` / `Shift+Tab` | Next / previous channel |
| Channel scrollbar | Click `<`/`>`, click track to jump, drag thumb, or swipe horizontally over the grid |
| `PgUp` / `PgDn`, `Home` / `End` | Move 16 rows, first/last row |
| `[` / `]` (or `-` / `=`) | Octave down / up (0–7) |
| `Z S X D C V G B H N J M` | Piano keys, lower octave (C … B) |
| `Q 2 W 3 E R 5 T 6 Y 7 U` | Piano keys, upper octave (C … B) |
| `1` or `` ` `` | Note off (writes `OFF`) |
| `Delete` | Clear cell, or the whole selected block |
| Hex digits | Edit instrument (01–80), volume, or effect parameter at the cursor |
| `Ctrl+C` / `Ctrl+X` / `Ctrl+V` | Copy / cut / paste the selected block (or current cell) |
| `Ctrl+Shift+C` / `Ctrl+Shift+X` / `Ctrl+Shift+V` | Copy / cut / paste the whole current track (all rows of the current channel; paste anchors at row 0) |
| `Ctrl+Shift+F` | Cycle copy scope: `ALL` → `NOTE+INS` → `NOTE` |
| `Ctrl+A` | Select the whole pattern |
| `Ctrl+E` | Interpolate set-volume and same-effect parameters across a multi-row selection |
| `Ctrl+Shift+Up/Down` | Transpose selected notes (or whole pattern) ±1 semitone |
| `Ctrl+Shift+PgUp/PgDn` | Transpose selected notes (or whole pattern) ±12 semitones |

**EDIT vs REC modes:** LoomTrak starts in JAZZ (EDIT off, REC off), where MIDI
and piano keys only audition. **EDIT ON** (amber pattern border, toolbar
`EDIT ON`, status `EDIT`) enables step entry and manual edits; while stopped or
paused, note entry writes the current instrument number and advances by the
current **edit step** (0–64 rows; default 1). Use `Ctrl+1`–`9` to jump every
2nd/4th/etc. row, `Ctrl+0` to stay on the same row, and `Ctrl+-`/`Ctrl+=` to
adjust. The status bar shows `STEPn`. Note-off entry and MIDI step entry use
the same step. **While playback is running, EDIT alone does not write notes**
(keys audition only and show a “press REC” hint); arm **REC** (`Ctrl+R`, red
border) for live recording at the playing row. Out-of-range notes are skipped
by transposition; notes outside the current selection are untouched.
Interpolation needs a selection spanning at least two rows: if the first and
last rows have set-volume cells (or the same effect), the rows between them are
filled linearly.

**Live recording (`REC` / `Ctrl+R`):** while the song, pattern or Jam is
playing (not paused) on the `F2` Pattern screen, armed REC writes incoming MIDI
and computer-keyboard notes on the selected channel at the playing pattern and
row, using the selected instrument. Recording is quantized to the current row,
works even when the cursor is in a non-note column, and does not move the edit
cursor. On key release, `OFF` is written at the release row when it is later
than the note-on row and the cell is still empty (MIDI sustain delays this
until pedal-up). The pattern grid gets a red border while armed (amber when
EDIT is on without REC), the status bar shows `REC`, and stopping playback
clears held-note tracking. Every recorded write pushes an undo snapshot. With
REC off, playback keys audition only; stopped EDIT step entry and manual edits
are unchanged.

**Line editing:** in EDIT mode, `Insert` inserts a blank row in the current
channel at the cursor (shifting rows below down and dropping the last row);
`Shift+Delete` deletes the cursor row and shifts rows below up (clearing the
last row). Both are undoable with `Ctrl+Z`.

**Pattern toolbar:** the clickable strip under the rows shows `TOOLS`, edit
`STEP -/+`, `WRAP`, `REC`, `CP:` copy scope, `CHORD` + chord type, `EDIT`,
`UNDO`/`REDO` and the current selection size. Each button triggers the same
action as its shortcut. The sidebar Inspector also shows global Undo/Redo
buttons with history counts on every screen.

**Pattern Tools (`Ctrl+P` / `TOOLS`):** operate on the current block selection
(`Shift+Arrows` or mouse drag). The modal lists FILL DOWN (repeat the selected rows down to
`End row`), REVERSE (reverse selected rows per channel), FADE OUT / FADE IN
(write a linear set-volume ramp across selected rows using the top/bottom
volume or 64), ECHO (repeat selected non-empty cells with `Offset` rows,
`Copies`, and `Decay %` applied to set-volume), and LOG INTERP (logarithmic
volume interpolation between matching set-volume endpoints; effects stay
linear). Use Up/Down to choose a tool, Tab to switch controls, Left/Right or
the `-`/`+` buttons to adjust, Enter to apply, Esc to close. Applying without
a selection shows an inline error and keeps the dialog open. Each apply pushes
one undo snapshot.

**Pattern wrap (`Ctrl+W` / `WRAP`):** when note/note-off entry advances past
the last row, off returns to row 0 of the current pattern; on continues into
the next order/pattern at the exact offset (and wraps in place at the last
order).

**Chord mode (`Ctrl+H` / `CHORD`):** spreads notes across the current and
following channels using the selected chord type (`Ctrl+Shift+H` or the type
button cycles MAJOR, MINOR, DIM, SUS4, SUS2, MIN7, MAJ7, OCTAVE). Applies to
keyboard/MIDI step entry, note-off entry and live recording; notes outside
C-0..B-7 or beyond the last channel are skipped, and live note-offs cover the
same chord channels.

**Playback follow:** while playing, the pattern view automatically keeps the
active row centered vertically and scrolls the pattern stream continuously
pixel-by-pixel using the engine's sub-row progress rather than jumping one full
row at a time (musical row events remain row-quantized). Rows from the previous
and next order/pattern are shown dimmed above and below the current pattern so
the grid rotates continuously through the playhead; on a looping song or
repeated/looped pattern those neighbours wrap around and the rows flow across
pattern and order boundaries without snapping. The soft translucent red
playhead band stays centered while the pattern scrolls through it. Rows and
notes illuminate softly as they pass through the band: row numbers blend
smoothly toward yellow and note/instrument/volume/effect glyphs warm strongly
toward pale golden-cream light by their overlap with the band (including the
normally-yellow instrument digits), so every column lights up clearly and
smoothly without flipping abruptly or bouncing on row switches. During
playback, text on rows outside the playhead band is dimmed 20% (not shown as
strongly) so the currently active row stands out more clearly; when stopped,
editing text returns to full brightness. Pausing snaps the centered view to the
exact paused row; pausing/stopping restores the yellow row-number highlight
(paused playhead row, or the cursor's selected row when stopped) so the line is
clear when motion stops. Starting playback re-enables follow. Scrolling the
pattern with the mouse wheel or clicking an order while playing pauses follow
so you can browse freely; press `Ctrl+F` to toggle/re-enable it.

**Block selection:** drag the mouse across the pattern grid (or use
`Shift+Arrows` / `Shift+click`) to select a rectangular block; dragging past
the top or bottom edge auto-scrolls the pattern while extending the block.
Clicking a channel header selects that channel's whole track. Selected cells
are highlighted in deep blue and the edit cursor stays visible inside the block. Copy/paste and clearing operate on whole
cells (all columns: note, instrument, volume, effect/param). Paste anchors the
block at the cursor cell/channel and clips to pattern bounds.

**Track clipboard and copy scopes:** `Ctrl+Shift+C` / `Ctrl+Shift+X` /
`Ctrl+Shift+V` copy, cut and paste the entire current channel track without
needing a selection; whole-track paste starts at row 0 of the destination
channel and clips to pattern bounds. `Ctrl+Shift+F` cycles the copy scope
shown as `CP:...` in the status bar and Inspector: `ALL` copies note,
instrument, volume and effect+param; `NOTE+INS` copies note+instrument only;
`NOTE` copies only the note column. The scope is stored with the clipboard at
copy time and applies to both block and track operations: pasting merges only
the fields in scope, leaving target instrument/volume/fx untouched as
appropriate, and cutting clears only those fields.

**Channel navigation:** the pattern editor shows 8 channels at a time, with
alternating subtle background shading on even-numbered lanes (CH02, CH04, ...)
while odd lanes stay darker so columns are easier to distinguish. Row
backgrounds also mark beats: every 4th row has a subtle full-row band and
every 16th row (0, 16, 32, ...) is slightly stronger, echoing the row-number
colors so you can trace the current line across all channels. The
strip under the rows (`< CH 01-08/16 [thumb] >`) is a live horizontal channel
scrollbar: click the arrows to step one channel, click the track to jump,
drag the thumb, or use a horizontal wheel/trackpad swipe over the pattern grid.
Scrolling brings the cursor into the visible window so you can keep editing
immediately; `Tab` and `Shift+Tab` still cycle channels and wrap around.

### FX Assist (`Enter`)

Pressing `Enter` in the Pattern editor opens a retro-styled **FX ASSIST**
overlay for the cursor cell. It writes the same standard XM effect/parameter
byte that manual hex typing would, but lets you work with names and real
values:

- **Effect picker:** all 38 supported XM effect entries (`0`–`9`, `A`–`D`,
  `E1`–`EE`, `F`, `G`, `H`, `K`, `L`, `P`, `R`, `T`, `X1`, `X2`) are visible in
  two color-coded columns (pitch, volume, pan, timing, sample/FX). Existing
  cell effects load into their matching entry; empty cells remember the last
  effect you used (initially *Set Volume*).
- **Human-friendly parameters:** each effect exposes one or two controls with
  sliders, `-`/`+` steppers and large readouts:
  - `0` Arpeggio → X/Y semitone offsets; `4`/`7` Vibrato/Tremolo → speed/depth
  - `C`/`G` volume → `0..64`; `8` Panning → `L… CENTER …R`; `P` → right/left
  - `D` Pattern Break → decimal row `0..63` (written as BCD `D32` for row 32)
  - `F` → `Speed 1..31` or `BPM 32..255` automatically; `B` → order number
  - `E1`–`EE`/`X1`/`X2` → fixed sub-command with just the nibble exposed
  - `9` Sample Offset shows the ×256-frame step; `R`/`T` expose both nibbles.
- **Fast input:** click or drag sliders; use `-`/`+`; click quick fraction
  chips (`0`, `25%`, `50%`, `75%`, `MAX`; numeric values for nibbles) or press
  `1`–`5`; click curated effect presets such as *Major/Minor/Octave* arps,
  vibrato depth presets, pan positions, volume levels or `BPM 125/150`.
- **Keyboard:** `Up`/`Down` (and `PgUp`/`PgDn`, `Home`/`End`) choose an effect;
  `Tab` switches between the two controls; `Left`/`Right` (or `-`/`=`) step the
  active control; mouse wheel adjusts the control under the pointer. `Enter`
  applies and closes, `Shift+Enter` applies and advances one row with the
  overlay still open (great for programming an effect column quickly), `Esc`
  cancels, and **CLEAR FX** removes the cell's effect.
- **Live preview/summary:** the panel shows the resulting 3-character cell FX
  (`037`, `C30`, `D32`, …), a plain-English summary and the target
  pattern/row/channel before you commit. Applying pushes an undo snapshot, so
  `Ctrl+Z` restores the previous cell.

FX Assist edits the effect column; volume-column shortcuts (`V`, `D/U`, `F/G`,
`S/W`, `P`, `L/R`, `T`) remain direct one-letter entries.

### Starter Kit

The Instrument and Sample screen headers include a **`Starter Kit`** button.
On a fresh module it immediately loads 28 procedurally synthesized instruments
into slots 01–28; on a non-empty module it asks for confirmation and replaces
only slots 01–28 (patterns, orders and later instruments are kept).

- 01–12 Drums: Kick Tight, Kick Deep, Snare, Clap, Rimshot, Closed Hat, Open Hat,
  Ride, Crash, Tom Low, Tom Mid, Tom High
- 13–16 Bass: Sub Bass, Saw Bass, Square Bass, Acid Bass
- 17–20 Leads: Pulse Lead, Saw Lead, Square Lead, Chip Lead
- 21–25 Pads/Keys: Warm Pad, String Pad, Organ, Bell, Pluck
- 26–28 FX: Riser, Downlifter, Impact

All samples are deterministic code-generated oscillators/noise/envelopes
(looped waveforms for bass/leads/pads/pluck, one-shots for drums/Bell/FX) with
sample maps set to the instrument's sample. `loomtrak samplepack [DIR]` writes
them as 16-bit mono 8363 Hz WAV files (`01_kick_tight.wav` … `28_impact.wav`)
plus a pre-filled `starter.xm`. `DIR` defaults to `starter-kit`.

### Sound Lab (offline sample designer)

Open with `Ctrl+Shift+D` or the **`Sound Lab`** button in the Instrument/Sample
headers. The modal generates a plain mono XM sample from parameters, previews
it directly through the engine, and can **Add** (append to the selected
instrument) or **Replace** (overwrite the selected sample index). The target
line spells out both actions (e.g. `Add: S03 I01 "Kick" (2/16)   Repl: S02
"Pulse Lead"`) and the footer buttons are labeled `ADD TO I01 [Enter]` and
`REPLACE S02 [Shift+Enter]`, so appending is never confused with overwriting.
Adding a first sample to an empty instrument auto-maps all notes; adding a
later sample leaves the map intact and reminds you to map notes.

Controls: category tabs **SYNTH / DRUM / FX / CHIP** above the preset list
(click, or `PgUp`/`PgDn` for the previous/next category); the list shows that
category's presets (33 in total, colored by model) — click one, or `Up`/`Down`
to cycle through all presets, `Home`/`End` jump to first/last, `Tab` /
`Shift+Tab` select a parameter, `Left`/`Right` (or `-`/`+`, `[`/`]`, `-`/`=`),
`Shift` = 5× step, `Space` previews at the current octave, `R` reseeds noise,
`Enter` adds, `Shift+Enter` replaces, `Esc` closes and stops preview. MIDI
keyboard (and Launchkey) note-on/off events also audition the generated sound
directly while the dialog is open—note-off stops it, falling back to an earlier
held note if any. Applying
on an empty instrument slot with Replace shows an inline error; adding when the
instrument already has 16 samples also reports an inline error.

Presets:
- **Synth:** Sub Sine, Saw Bass, Pulse Lead, Chip Square, Synth Pluck, Soft Bell
- **Drum:** Kick, Snare, Clap, Hat, Tom
- **FX:** Riser, Downlifter, Noise Sweep, Laser
- **Chip:** NES Pulse Lead 25%, NES Thin Pulse 12.5%, NES Triangle Bass, NES
  Noise Hat, NES Noise Snare, NES Metal Snare (short-mode noise), 8-bit Kick,
  Laser Zap, Chip Arp Major, Chip Arp Minor, SID PWM Lead, SID Filter Bass, SID
  Saw Brass, SID Saw+Tri Lead, SID Noise Snare, GB Wave Bass, Wavetable Bell,
  Wave Morph Organ

Parameter sets:
- **Synth (Loop ON, 64-frame looped waveform):** Waveform (Sine, Triangle, Saw,
  Square, Pulse), Loop, Harmonics 1–16, Pulse Width 5–95%, Sub Mix 0–64.
- **Synth (Loop OFF, one-shot):** above plus Pitch Start/End (-24..+24 st),
  Pitch Time 5–500 ms, Attack 0–300 ms, Decay 0–100%, Length 40–2000 ms.
- **Drum:** Pitch Start/End 30–2000 Hz, Pitch Decay 5–500 ms, Length 30–1500 ms,
  Body Decay 10–1000 ms, Noise Mix 0–64, Noise Decay 5–500 ms, Noise Tone 0–100%,
  Click 0–64, Seed 0–255.
- **FX:** Duration 100–2000 ms, Start/End 40–4000 Hz, Tone Mix 0–64, Noise
  Filter 5–100%, Seed 0–255.
- **Chip (CHIP category):** parameters are grouped on page tabs —
  **TONE / ENV / FILTER / MOD** — shown above the controls (click a tab, or
  `Tab` through every field and the page flips automatically). Only the
  controls that apply to the current chip/waveform are shown; dependent fields
  (Arp Speed, Sweep Time, Vib Rate, PWM Rate, Morph Time, Sustain, the filter
  cutoffs) appear once their parent is switched on.
  - *TONE:* Chip (NES 2A03, C64 SID, WAVETABLE), Wave, Noise Rate ($0–$F, the
    NTSC noise period table: 447 kHz … 440 Hz LFSR clock), Pulse Width 5–95%,
    PWM Depth 0–45% and PWM Rate 0.5–8 Hz (SID pulse waves), Morph To
    (OFF/table) and Morph Time 50–2000 ms (wavetable), Pitch ±36 st, Loop,
    Length 20–2000 ms (one-shot).
  - *ENV:* NES/wavetable: Volume 1–15, Decay OFF/1–16 (one 4-bit volume step
    every n/240 s, hardware-style), Sustain 0–15 (the level the decay stops at),
    4-bit Volume ON/OFF (stepped vs smooth). SID: Attack/Decay/Release 0–15
    with the SID's rate tables (2 ms–8 s / 6 ms–24 s) and Sustain 0–15. The NES
    triangle has no volume control on hardware, so it has no ENV page.
  - *FILTER (SID):* Filter OFF/LOW-PASS/BAND-PASS/HIGH-PASS, Cutoff and
    Cutoff End 50–12000 Hz (exponential sweep), Resonance 0–15, Sweep Time
    10–2000 ms.
  - *MOD:* Arpeggio (OFF, 0-4-7 MAJ, 0-3-7 MIN, 0-4-7-12, 0-3-7-12, 0-12 OCT,
    0-7 5TH, 0-5-7 SUS, 0-3-6 DIM, 0-4-7-11) with Arp Speed 1–12 frames of
    1/60 s, Pitch Sweep ±48 st gliding to the note over Sweep Time 10–1000 ms,
    Vibrato 0–100 cents at Vib Rate 0.5–12 Hz.

  Waveforms: NES — PULSE 12.5/25/50/75% (the 2A03 8-step duty sequences),
  TRIANGLE (32-step, 16-level 4-bit), NOISE LONG (15-bit LFSR, 32767 steps) and
  NOISE SHORT (93-step metallic mode). SID — PULSE, SAW, TRIANGLE (12-bit from a
  24-bit accumulator), NOISE (23-bit LFSR, 8 output taps), SAW+TRI, PULSE+TRI,
  PULSE+SAW (AND-combined). WAVETABLE — 32-entry 4-bit tables SINE, TRIANGLE,
  SAW, SQUARE, PULSE 25%, BELL, ORGAN, BASS; morphing re-quantizes every step
  to 4 bits (one-shots morph A→B, loops ping-pong A→B→A).

  Tuning and loops: chip samples render at 33452 Hz (4 × 8363) with relative
  note **+24**, so a C-4 cycle is exactly 128 frames and every duty/triangle/
  wavetable step falls on whole frames; finetune (shown as `FT` under the
  controls) trims the remaining ~2 cents so C-4 plays C-4. Sustained sounds
  loop a whole number of waveform cycles; with arpeggio/vibrato/PWM/morph the
  loop spans whole modulation cycles and the pitch is nudged by a fraction of a
  cent so the phase meets exactly at the seam. NES noise loops a whole number
  of LFSR periods. Long envelopes are time-compressed to fit the 131070-frame
  sample limit. The waveform view shows the loop range plus a 2-cycle zoom.

All parameters/clamping and generation are deterministic for a given seed.
Sample operations and Sound Lab Add/Replace join the global undo stack.
`--dialog soundlab` opens the dialog for headless screenshots/tests;
`--dialog soundlab-chip` opens it on the first CHIP preset.

### Instrument editor

- The persistent sidebar **INSTRUMENTS** panel lists all 128 instrument slots
  (`01`–`80` hex) with instrument names (or first sample name when unnamed) and
  non-empty sample counts. Click or wheel to select an instrument; the list
  scrolls to follow selection and supports scrollbar click/drag. Unused slots
  show `--`. Instrument names include MOD sample names, making embedded module
  author messages easy to read.
- Click the envelope graph to add a point (envelopes switch on automatically);
  drag points to edit them. Points stay sorted by tick; `Delete` removes the
  selected point or right-click removes the hovered point (minimum two points
  remain).
- Piano keys (`Z S X D C V G B H N J M` and `Q 2 W 3 E R 5 T 6 Y 7 U`, with
  `[`/`]` changing octave) preview the selected instrument using the current
  sample map. Hold a key to sustain a looped sample; releasing stops it.
  Volume/panning envelopes and auto-vibrato are applied to previews; fade-out
  runs when a note is keyed off (`OFF`/`1`/`Kxx`) during pattern/song playback.
- **Live sample preview (bottom panel):** shows the selected sample with loop
  region shading, grid, two-tone min/max waveform, frame/duration/loop readout
  and a moving playhead. Click **PLAY/STOP [Space]**, click the waveform, or
  press `Space` to audition the selected sample at C-4; looped samples wrap
  (forward) or bounce (ping-pong) the playhead inside the loop; one-shot
  playheads disappear when the sample ends.
- `Tab` switches between volume and panning envelopes. The `VOL`/`PAN` buttons
  select the active envelope; `ON`, `SUS`, `LOOP` toggle flags. Keyboard
  shortcuts when no field is selected: `Shift+V`/`Shift+P` select envelope,
  `Shift+E`/`Shift+S`/`Shift+L` toggle On/Sustain/Loop (plain letters are
  piano keys).
- `SUS`, `LPS`, `LPE`, `FADE`, `SWP`, `DEP`, `RATE` are clickable numeric
  fields — click and type digits (decimal for envelope indices, hex for fadeout
  and vibrato values). `Enter` or `Esc` finishes editing; `Backspace` deletes
  the last digit. `VIB` cycles sine/square/ramp+/ramp−.
- **Sample Map:** 96 framed cells = octaves 0–7 (rows) × C, C#, D, … B (columns).
  Each cell stores the sample slot in hex; yellow digits with a brighter frame
  mark cells mapped to the selected sample, a subtle blue frame marks other
  mapped notes, and unmapped cells stay dim. A single click cycles one cell,
  pressing and dragging **paints** the
  selected sample across every visited cell (one undo step per drag), and the
  **`MAP ALL`** button assigns all 96 notes to the selected sample in one undo
  step. Adding a first sample to an empty instrument auto-maps all notes to
  sample `00`; adding a later sample keeps existing mappings and shows a hint to
  map notes via SAMPLE MAP or MAP ALL. (F3 piano/MIDI keys follow the map; F4
  previews the selected sample directly.)
- The sample list selects the active sample; `Import WAV`, `New`, `Delete` and
  `Name` manage samples. The workflow row offers **`New Ins`** (select the
  first empty instrument slot), **`Dup Ins`** (copy the current instrument to a
  free slot with a ` Copy` name), **`Dup Smp`** (append a copy of the selected
  sample) and **`To New Ins`** (move the selected sample into a new instrument
  mapped to all notes). All are undoable; `To New Ins` removes the sample from
  the source instrument and remaps its sample map. Sample fields (volume,
  finetune, panning, relative note, loop start/length) are editable below,
  along with loop type and storage bit depth.

### Sample editor

- Drag in the waveform body to select a range; the selection lane shows
  `start..end (frames)`.
- Drag in the top **loop lane** to set `loop start` and `loop length` directly
  (creates a forward loop). Handles show the active loop.
- Buttons: `Norm`, `Reverse`, `Crop` (to selection), `Silence` (selection or
  whole sample), `FadeIn`/`FadeOut` (selection or whole sample), `Amp+`/`Amp-`,
  `LoopSel` (loop from selection), `LoopOff`, `ClrSel`; `Loop:` cycles
  Off → Forward → Ping-pong, `Bits:` toggles 8/16-bit storage.
- Numeric fields for volume, finetune, panning, rel. note, loop start and loop
  length work like the instrument-editor fields.
- With no field selected, piano keys preview the currently selected sample
  directly (rather than following the instrument's sample map); `Space`
  starts/stops a C-4 preview of the selected sample. The waveform body draws a
  moving playhead while the sample sounds.

### Orders & song settings (`F12`)

| Input | Action |
|---|---|
| `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End` | Select order |
| `Ctrl+Up`/`Ctrl+Down` or `Up`/`Down` buttons | Move selected order earlier/later |
| `Left`/`Right` | Previous/next pattern assigned to the selected order |
| `Insert` / `Delete` | Add an order / remove the selected order |
| `Space` | Play song / stop |
| Mouse buttons | `+Ord`, `-Ord`, `Up`, `Down`, `New`, `Exp MOD`, `Exp WAV` (whole song), pattern/rows steppers, speed/BPM/channels/restart steppers, engine toggle, transport; top-bar `PAT WAV` exports the current pattern |

The left list shows every order with its pattern number, pattern length and
non-empty event count; the playing order is highlighted red. On every screen
the deck **ORDER** list provides quick order selection/jumps (click or wheel),
so the persistent sidebar is free for the **INSTRUMENTS** list, **MIXER** and
**INSPECTOR**. The sidebar mixer combines per-channel 0–200% volume readouts
and draggable faders, Mute/Solo buttons, VU meters, and a footer **MSTR** strip
for 0–200% master output. Default 100% master is unity gain; values above 100%
boost quiet material while the transparent lookahead peak limiter protects the
output without waveshaping peaks below its ceiling (default -0.2 dBFS; presets
-1/-3/-6 dBFS in the Audio dialog). The clickable **AUDIO** strip between
Instruments and Mixer shows smoothed engine DSP load (render time vs. audio
buffer), the stereo peak measured *before* the limiter (peak-hold with slow
release and an 8 Hz display refresh), cumulative limiter-hit frames (`L`) and
hard-clip frames (`C`, counted when the limiter is bypassed), and opens the
**Audio Monitor & Limiter** dialog. The peak readout stays green while the
limiter protects the output, turns yellow when the limiter is bypassed, and
red only when hard clipping is counted. There you can toggle the
limiter, choose a ceiling preset, lower MSTR by 5% manually (no hidden
auto-gain), or reset both counters. Session settings apply to live playback;
offline WAV export uses the default limiter ceiling.

![Audio Monitor & Limiter](../assets/screenshots/audio-monitor.png)

### Song Arranger / Pattern Matrix (`MATRIX` / `Ctrl+Shift+M`)

The Arranger screen is a bird’s-eye grid of **song slots** (rows, one per order)
against **channels** (8 columns at a time with the shared horizontal channel
scrollbar). Each cell is a channel lane and shows where that channel’s data
comes from in that slot:

- **`P00` (Primary, dim colored text)** — play this channel from the slot’s
  primary pattern (`orders[slot]`, still edited normally in the Pattern
  screen). Existing XM/MOD files start in this identity layout.
- **`*P03` (override, highlighted)** — borrow this channel column from source
  pattern `P03` (or any pattern). Edits to the source pattern immediately feed
  every lane that references it.
- **`OFF`** — silence this channel in this slot without touching any pattern.

This makes layering cheap: keep drums on Pattern 00 in channels 1–2 for the
whole song, override channels 3–7 with different lead/bass patterns in later
slots, or turn individual lanes off for a breakdown. The Pattern editor shows
`P03`/`OFF` badges in channel headers whenever the selected slot overrides a
lane, so it is clear that the displayed primary pattern is not what plays for
that lane.

**Grid controls**

| Input | Action |
|---|---|
| `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End` | Select song slot |
| `Left`/`Right`, `Tab` / `Shift+Tab` | Move the channel cursor across all channels |
| `Enter` or click a lane cell | Open **Lane Source** picker (Primary / OFF / any source pattern, with row/event counts) |
| `Delete` / `Backspace` | Reset the selected lane to Primary |
| `O` | Toggle the selected lane between OFF and Primary |
| `Insert` / `Ctrl+Delete` | Insert a slot (copies the current slot’s lanes) / remove the selected slot |
| `Ctrl+Up` / `Ctrl+Down` | Move the selected slot up/down |
| `U` or `To Pat` button | Materialize the resolved slot (primary + lane overrides) into a new unique pattern and clear that slot’s overrides |
| Mouse wheel | Scroll slots vertically; horizontal wheel/trackpad swipes scroll channels |
| Header buttons | `+Slot`, `-Slot`, `Up`, `Down`, `Pick`, `To Pat`, `Save Proj` |

**Playback resolves lanes per channel:** Song, pattern-from-cursor (`F7`), Live
Jam clips and offline WAV/CLI renders read `Primary`/`Pattern`/`OFF` per channel
while using the slot’s primary pattern length (shorter source lanes read as
empty rows; longer lanes are clipped to the slot length). Channel state,
effect memory, follows, jumps/breaks, mute/solo and FX Assist continue to work.

**Saving and compatibility**

- **Save Project** (`Ctrl+Shift+S`, Arranger `Save Proj`, or
  `--dialog project`) writes a native **`.loomtrak`** file containing the XM
  module data plus the arranger lane matrix. Open it with `F9`, the Open
  dialog (`.loomtrak` files are listed), the CLI, or pass it as a GUI argument.
  `Ctrl+S` quick-saves projects natively once the current path ends in
  `.loomtrak`.
- **Save XM** (`F10`) and **mod export** (`Ctrl+M` / `export-mod`) flatten
  arranger overrides into full patterns for each slot, deduplicating identical
  resolved patterns against existing patterns and each other; orders are
  remapped. A status message notes that the arranger was flattened. If
  flattening would exceed the 256-pattern XM limit, saving fails with a clear
  message suggesting a `.loomtrak` project.
- **Opening XM/MOD** creates the identity layout (no arranger layer). The
  Pattern screen always edits the selected slot’s primary pattern; use *To Pat*
  to bake a mixed slot into a new editable pattern.
- Arranger lane overrides, materialize (`To Pat`), order edits and song-setting
  changes are undoable through the global Undo/Redo history (`Ctrl+Z` /
  `Ctrl+Y` / buttons in the sidebar Inspector).

### Live Jam (`Ctrl+J` / `JAM` tab)

- **Grid:** up to 40 clips per page (4 columns × 10 rows), one clip per order/arranger slot; event counts reflect resolved lanes.
  Each card shows order number, pattern number, row count and event count.
  - **Click** a clip: if Jam is stopped, starts playing that order immediately;
    if Jam is already playing, the clip is **queued** for the next pattern
    boundary (shown yellow `QUEUED (NEXT)`).
  - **Shift+click** a clip: launches it immediately.
  - States: playing clips are red `PLAYING`, the queued clip has a yellow
    border, and the selected clip `PLAY` will launch from is blue-bordered.
- **Right panel:** `PLAY` starts the selected clip, `STOP` stops; `PAGE n/m`
  and `<<`/`>>` page through long songs; `NEXT` shows the queued clip or `--`.
- **Jam behavior:** Jam loops the current order on itself. At the end of the
  pattern (or earlier if the pattern has a break/jump), it switches to the
  queued order if one exists, otherwise it restarts the current clip. Pattern
  loops (`E6x`) still work inside the clip. Switching to the Pattern screen
  while Jam plays follows the playing clip when playback follow is on.
- **Scale lock:** `LOCK` toggles scale snapping, `ROOT` cycles C…B, and the
  scale button cycles `CHROMATIC`, `MINOR`, `MAJOR`, `DORIAN`, `PENTA MIN`,
  `PENTA MAJ`. Piano keys (`Z S X D C V G B H N J M`, `Q 2 W 3 E R 5 T 6 Y 7 U`)
  preview the selected instrument snapped to the nearest scale note (ties
  prefer the lower note when lock is on). The `NOTE` line shows the last note
  played. The key octave is shared with the Pattern editor (`[`/`]`).
- **Keys:** `Space` play/stop, `Enter` launch selected clip now, `Up`/`Down`
  select clip, `Left`/`Right` previous/next page, `Esc` stops/leaves via global
  behaviour. Mouse wheel over the grid or panel also pages clips.

![Live Jam clip launcher](../assets/screenshots/jam.png)

### Skins (`Ctrl+Shift+G`)

Ten colour themes: `default`, `amber` (Retro Amber), `phosphor` (Green
Phosphor), `funky` (Funky 70s), `disco`, `hiphop` (Hip Hop), `rock`, `modern`,
`futuristic` and `vaporwave`. Select with `Ctrl+Shift+G`, the VIS tab's
**SKIN** `<` / `>` picker (the name box steps forward; the swatch strip shows
the palette), `--skin NAME`, or the browser build's **SKIN** button.

- **Pipeline:** `render` → skin remap of the 960×540 frame → CRT post-process.
  Screens never know about skins; anything drawn later is themed too.
- **Mapping:** each source colour is converted to OKLab/OKLCH. Its sRGB HSV
  saturation (unchanged by dimming, so the darkened screen behind a modal maps
  consistently) separates neutrals from chromatic colours. Neutrals keep their
  lightness and take the skin's tint; chromatic colours are placed between
  seven hue anchors of the default look (red, orange, yellow, green, cyan,
  blue chrome, magenta) and take the skin's colour for those anchors (hue,
  chroma ratio and part of the lightness ratio). Lightness is then lifted
  between the skin's background floor and text ceiling and the colour is
  gamut-clipped by reducing chroma.
- **Guarantees (tested):** Default is the identity and skips the pass
  (bit-identical frames); every colour used by every screen and dialog maps to
  a valid colour in every skin; text/background pairs with at least 4.5:1
  contrast in the default look keep at least 4.5:1; meter green/yellow/red,
  the pattern note/instrument/volume/effect colours and the cursor bar vs play
  row stay distinguishable.
- **Cost:** a 4096-slot open-addressing cache (allocated once, never per
  frame) plus run detection over 8-pixel chunks: about 0.3–0.5 ms per frame in
  release builds.
- **Persistence:** `display.conf` gains a `skin=KEY` line; files without it
  load with the Default skin.

### Master FX rack (`Ctrl+B` / mixer `FX`)

A master effects chain on the stereo bus. Signal flow:
`mix → MSTR gain → FILTER → CRUSHER → DELAY → REVERB → lookahead limiter → output`.
The limiter and peak meter see the FX output, so resonant or wet settings stay
protected. Sample/instrument previews (keyjazz, Sound Lab) pass through the
rack too, so what you audition matches what you will hear.

| Module | Parameters | Notes |
|---|---|---|
| FILTER | `MODE` LP/HP/BP, `CUTOFF` 0–100 (log 20 Hz–20 kHz), `RESO` 0–100% (Q 0.5–16) | Topology-preserving state-variable filter; cutoff, resonance and even mode changes are smoothed per sample (no zipper noise) |
| CRUSHER | `BITS` 1–16, `RATE` FULL…1/32 (sample-and-hold factor), `MIX` 0–100% | `n` bits give exactly 2ⁿ signed levels; silence stays silent |
| DELAY | `TIME` 1/32, 1/16, 1/16., 1/8T, 1/8, 1/8., 1/4T, 1/4, 1/4., 1/2 or FREE; `FREE` 10–2000 ms; `FDBK` 0–90%; `DAMP` 0–100%; `MIX`; `PING` | Synced times use the live song BPM (one beat = 60/BPM s, so `Fxx` tempo changes glide the echo); damping is a low-pass in the feedback path; ping-pong feeds a mono sum left, then bounces right/left |
| REVERB | `SIZE`, `DAMP`, `PRE` 0–100 ms, `MIX` | Freeverb topology (8 damped combs + 4 allpasses per side, sample-rate scaled); wet level is trimmed by size; the dialog shows an RT60 estimate |

`MIX` on Delay/Reverb is an equal-level balance: 0% dry only, 50% dry and wet
both at full level, 100% wet only. Every module has an `ON` switch and the
rack has a master `RACK ON`/`BYPASS` switch; all switches crossfade over about
12 ms. Presets: `INIT` (all off), `LO-FI`, `DUB DELAY`, `BIG HALL`,
`TELEPHONE`, `8-BIT`.

- **Defaults:** every module is off, which is a bit-exact passthrough (playback
  and exports are identical to a build without the rack).
- **Realtime safety:** delay (4 s) and reverb buffers are allocated when the
  engine is created or the output rate changes; processing never allocates.
- **Tails:** stopping playback, starting a song and loading a module clear the
  FX memory; pausing freezes it. After a preview note or the natural end of
  the song, delay/reverb tails keep ringing until they fall below about
  −100 dBFS.
- **WAV export:** `F11` and pattern WAV exports copy the live rack (with the
  master/channel mix) into the export engine and keep rendering up to 10 s of
  delay/reverb tail after the song ends.
- **Persistence:** the rack is a session mixer setting kept across song loads.
  `.loomtrak` projects store it in an optional `MSFX` chunk after the embedded
  XM (older LoomTrak builds ignore it; opening a project restores it). XM and
  MOD files cannot store it, so opening them keeps the current rack.

### BEAT drum machine (`Ctrl+Shift+B` / `BEAT` tab)

A 16-step drum machine whose grid is a view of the current pattern. Drums are
synthesized analog-style voices rendered into ordinary one-shot samples.

**Voices and knobs** (all knobs 0–15; `GRIT` is kit-wide):

| Voice | Instrument | Lane | Knobs | Synthesis |
|---|---|---|---|---|
| KICK | `BT Kick` | +0 | TUNE, DROP, DECAY, CLICK, DRIVE, LEVEL | sine with exponential pitch sweep (36–77 Hz end pitch, up to 8× start), click burst, tanh drive |
| SNARE | `BT Snare` | +1 | TUNE, TONE, SNAPPY, DECAY, LEVEL | two detuned tones with a short pitch bend + high-passed/low-passed noise |
| CLAP | `BT Clap` | +2 | TONE, SPREAD, DECAY, LEVEL | band-passed noise, three short bursts then a tail |
| CL HAT / OP HAT | `BT Closed Hat`, `BT Open Hat` | +3 (shared) | TONE, DECAY, LEVEL | six detuned square oscillators + noise through band-pass and high-pass |
| LO TOM / HI TOM | `BT Low Tom`, `BT High Tom` | +4 (shared) | TUNE, DROP, DECAY, LEVEL | sine with pitch drop and a noise thump |
| RIM | `BT Rim` | +5 | TUNE, DECAY, LEVEL | two short sines + tick, high-passed |
| COWBELL | `BT Cowbell` | +6 | TUNE, DECAY, LEVEL | two square waves through a band-pass, two-stage decay |
| CYMBAL | `BT Cymbal` | +7 | TONE, DECAY, LEVEL | metallic square cluster + noise, two band-passes with different decays |

Samples render at 33452 Hz with relative note +24 (the CHIP convention), so a
C-4 plays them at their designed pitch; they are trimmed below −66 dBFS and
end with a 2 ms fade. Noise is seeded per voice, so the same knobs always give
the same sample. Each sample name stores its settings (`BT <6 hex knobs>
G<grit>`), so a saved XM reopens with its knobs. Kits: **BOOM** (long sub kick,
soft snare), **PUNCH** (tight clicky kick, bright snare), **LO-FI** (dusty,
GRIT 8), **ELECTRO** (zappy kick, laser toms), **CRUNCH** (overdriven, GRIT 4).

**Pattern mapping**

| Grid | Pattern data |
|---|---|
| Voice row | Instrument named `BT …` (created in free instrument slots on first use or when a kit is applied) |
| Lane | Channel `base + lane`; eight lanes. The hats share a lane (a closed hat chokes the open hat) and so do the toms |
| Step on | Note `C-4`, the voice's instrument, empty volume column (sample volume 44) |
| Accent | Volume column `40` (64, about +3.3 dB) |
| Swing | `EDx` note delay on off-beat steps (x = swing ticks, capped at speed−1) |
| Step length | Rows per step (1 = 16th at 4 rows/beat, 2 = 8th, ...); step *n* of bar *b* is row `(16·b + n) · len` |
| Bars | A 64-row pattern holds four 16-step bars; `ALL BARS` repeats edits in each |

The base channel is found from existing `BT` notes; otherwise the first eight
empty channels are used (the song grows if needed — the demo gets CH 09–16).
`LANES <`/`>` moves the drum lanes and their notes. Only the drum lanes are
touched; another effect already in a drum cell is kept (swing then skips that
cell). Because it is plain pattern data, beats save as XM, render to WAV and
undo/redo like any edit. MOD export keeps only channels 1–4 and folds notes
into MOD's range, so drum lanes past channel 4 are dropped there.

**Controls**

| Input | Action |
|---|---|
| Click step | Off → on → accent → off |
| `Shift`+click step | Toggle accent |
| Click voice name | Select the voice (and its instrument) and audition it |
| `M` / `S` buttons | Mute / solo the voice's lane channel (same as the mixer) |
| `Up`/`Down`, `Left`/`Right` | Move the voice / step cursor |
| `Space` / `A` | Cycle the step / toggle accent |
| `Enter` | Audition the selected voice |
| `Tab` / `Shift+Tab`, `-` / `=` | Pick a knob row / turn it (consecutive tweaks are one undo step) |
| `K` / `Shift+K` | Next / previous kit |
| `[` / `]` | Swing down / up |
| `,` / `.` | Step length shorter / longer |
| `PgUp` / `PgDn` | Previous / next bar (pauses playback follow) |
| `L` | Toggle ALL BARS |
| `1`–`6` | Presets HOUSE, DISCO, BOOM BAP, ELECTRO, BREAKBEAT, TECHNO |
| `R` / `G` / `Shift+G` | Randomize in the current style / next / previous style |
| `Del` / `Shift+Del` | Clear the selected voice / every drum step |
| `PLAY`/`STOP` button, `F6` / `F8` | Play the pattern / stop; while following, the grid shows the playing bar and a playhead |

### ACID-1 live synth and Acid Lab (`Ctrl+Shift+A` / `ACID` tab)

**ACID-1** is an original monophonic bass synthesizer that runs live inside
the mixer (an instrument with a synth patch instead of samples). Signal path:
PolyBLEP saw or square oscillator → resonant 4-pole ladder low-pass
(zero-delay-feedback, soft-clipped input, stable up to self-oscillation) →
amp envelope → drive/soft clip. One voice per channel; one voice costs about
0.25% of one CPU core at 44.1 kHz on the development machine.

| Knob | Range | What it does |
|---|---|---|
| `TUNE` | ±12 semitones | Fine pitch offset of the whole line |
| `CUTOFF` | ~50 Hz – 10 kHz (log) | Filter base frequency |
| `RESO` | 0–100% | Filter resonance (100% = whistling squelch) |
| `ENV MOD` | 0–100% | How far the filter envelope opens the filter |
| `DECAY` | 0.2–2.5 s | Filter envelope decay (accented notes use a short fixed decay) |
| `ACCENT` | 0–100% | Accent strength: extra level and filter kick; consecutive accents charge up and get brighter |
| `DIST` | 0–100% | Drive into a soft clipper |
| `GATE` | 8–100% of a row, or `HOLD` | How long a note's gate stays open before release |
| `WAVE` | `SAW` / `SQUARE` | Oscillator shape |

**Pattern mapping** (everything is ordinary tracker data, so you can edit it
on the Pattern screen too):

| Pattern data | Meaning for ACID-1 |
|---|---|
| Note + ACID-1 instrument | Note on; gate open for `GATE` × row length |
| Volume column `40` (0x50) | Accent (an empty volume column plays at volume 48) |
| `3xx`, `5xy` or volume column `Fx` on a note | Slide: legato glide from the previous note in a constant ~60 ms, no envelope retrigger; the previous note's gate stays open into it |
| `3xx` / volume `Fx` on a row without a note | Tie: keep the gate open through that row |
| `===` (note-off) or `K00` | Release the gate |
| `Oxx` / `Qxx` / `Nxx` / `Sxy` | Knob automation (see [synth automation effects](#synth-automation-effects)) |
| Pitch effects (`0xy`, `1xx`, `2xx`, `4xy`, `E5x`, `Xxy`…) | Work as usual: the voice follows the channel pitch |
| Channel volume, `Cxx`, `Axy`, panning, mixer, mute/solo | Work as usual on the synth output |

**Acid Lab screen.** Top row: channel `CH`, instrument `INS` (`NEW` creates an
ACID-1), `LEN` 1–32 steps, `KEY` (transpose) and the randomizer scale. The
grid shows 16 steps (a second page appears for lengths above 16): a one-octave
piano roll (click to set a note), the note names, and toggle rows `UP`,
`DOWN` (octave), `ACC` (accent), `SLIDE` (glide into the next step; into a
rest it ties) and `GATE` (note or rest). Buttons: presets `SQUELCH`,
`RUBBER`, `SCREAM`, `DUBBY`, `DEMO`, `RANDOM`, `CLEAR`, `REC` and
`PLAY`/`STOP`. Knobs respond to vertical drag, the mouse wheel and the `-`/`+`
bars under them. The footer shows the synth channel scope and the mapping
legend. Every edit writes the line into the current pattern's channel (tiled
over all rows, undoable with `Ctrl+Z`) and the pattern plays it at once. If
the chosen channel already holds other music when ACID-1 is created, a new
channel is added instead of overwriting it. Synth automation and other
effects already in the channel are kept.

| Key (Acid Lab) | Action |
|---|---|
| Piano keys (`Z S X…`, `Q 2 W…`) | Set the selected step's note (upper row = octave up) and advance |
| `Left` / `Right` / `Home` / `End` | Select step |
| `Up` / `Down` | Selected note ± 1 semitone |
| `Shift+Up` / `Shift+Down` | Toggle octave up / down |
| `A` / `L` | Toggle accent / slide |
| `Del` / `Backspace` / `.` | Toggle note ↔ rest |
| `PgUp` / `PgDn` | Transpose the line ± 1 semitone |
| `Tab` / `Shift+Tab` | Select knob |
| `-` / `=` (`Shift` = coarse) | Turn the selected knob |
| `F` | Randomize in the selected scale |
| `[` / `]` | Shorter / longer loop |
| `Space` | Play / stop the pattern |
| `K` | Record knob moves into the pattern (`REC`) |

**RANDOMIZE** is scale-aware (minor pentatonic, minor, Phrygian, Dorian,
blues): the downbeat always plays, root/fifth anchors dominate, about a
quarter of the notes are accented and slides only connect two notes.

**Saving.** `.loomtrak` projects keep ACID-1 live in an optional `SYNT` chunk
(format below). Plain XM saves (`F10`) and MOD export (`Ctrl+M`) **bounce**
every synth instrument to a sample (one C-3 note rendered with the current
knobs) and remove the synth-only effect letters; the status line or MOD
report says which instruments were bounced. Slides, accents and filter
automation are not part of a bounced sample. WAV export (`F11`, pattern WAV
and `loomtrak render`) always uses the live synth.

`SYNT` chunk (after the embedded XM and the optional `MSFX` chunk, same
4-byte tag + little-endian u32 length framing):

```text
u8  version (1)
u8  count
count × {
  u8  instrument index (0-based)
  u8  engine (1 = ACID-1; unknown engines are skipped)
  u8  patch version (1)
  u8  payload length (9 for ACID-1)
  payload: wave, tune, cutoff, resonance, env mod, decay, accent, drive, gate (u8 each, 0–255)
}
```

The XM inside the project carries the bounced samples, so builds without
ACID-1 still open the project and play a sample instead of silence.

## Supported effects

| Effect | Meaning |
|---|---|
| `0xy` | Arpeggio (x, y semitone offsets) |
| `1xx` / `2xx` | Portamento up / down |
| `3xx` | Tone portamento (with memory) |
| `4xy` | Vibrato (speed x, depth y) |
| `5xy` | Tone portamento + volume slide |
| `6xy` | Vibrato + volume slide |
| `7xy` | Tremolo |
| `8xx` | Set panning (0–255) |
| `9xx` | Sample offset (xx × 256 frames, with memory) |
| `Axy` | Volume slide |
| `Bxx` | Position jump (order xx; out-of-range wraps to order 0) |
| `Cxx` | Set volume (0–64) |
| `Dxx` | Pattern break (decimal-coded row, `00`–`63`) |
| `Exy` | Extended: `E1x`/`E2x` fine portamento, `E3x` glissando, `E4x` vibrato waveform, `E5x` set finetune, `E6x` pattern loop, `E7x` tremolo waveform, `E8x` set panning, `E9x` retrigger, `EAx`/`EBx` fine volume slide, `ECx` note cut, `EDx` note delay, `EEx` pattern delay |
| `Fxx` | Set speed (`01`–`1F`) or BPM (`20`–`FF`) |
| `Gxx` | Set global volume (0–64) |
| `Hxy` | Global volume slide |
| `Kxx` | Key off (at tick `xx & 31`; `K00` at tick 0) |
| `Lxx` | Set envelope position |
| `Pxy` | Panning slide |
| `Rxy` | Multi-retrigger (speed x, volume modifier y) |
| `Txy` | Tremor |
| `Xxy` | Extra fine portamento (`X1x` up, `X2x` down) |

### Synth automation effects

These letters are unused by FastTracker II. On ACID-1 instruments they move
knobs from the pattern (the knob keeps the new value); on sample instruments
they do nothing, and XM/MOD saves strip them.

| Effect | Meaning |
|---|---|
| `Nxx` | Set `ENV MOD` (00–FF) |
| `Oxx` | Set `CUTOFF` (00–FF) |
| `Qxx` | Set `RESO` (00–FF) |
| `Sxy` | Set another knob to `y × 17`: `x` = 1 `DECAY`, 2 `ACCENT`, 3 `DIST`, 4 `GATE`, 5 `WAVE` (`y` 0 = saw, else square), 6 `TUNE` (`y` 8 = in tune, about 1.6 semitones per step) |

Notable FT2 behaviors reproduced: effect-parameter memory, pattern-loop row
bookkeeping, pattern-delay repeats without re-reading notes, note delay/cut
tick timing, retrigger counting, key-off handling, envelope sustain/loop
initialization, and linear vs. Amiga period tables with 96-note × 16-finetune
resolution. The mixer uses 4-point cubic interpolation, constant-power panning
and a transparent stereo-linked lookahead peak limiter: signals below its
ceiling (default 0.98, configurable from -0.2 to -6 dBFS in the Audio dialog)
stay fully linear, and over-ceiling peaks are turned down smoothly over a 2 ms
lookahead with an 80 ms release instead of being waveshaped. This keeps busy
multi-channel tracker mixes clean while still preventing hard clipping. The
sidebar **AUDIO** strip and the **Audio Monitor & Limiter** dialog report DSP
load, pre-limiter peak and limiter/clip frame counters; bypassing the limiter
hard-clamps at 0 dBFS and increments the hard-clip counter.
User master gain (0–200%, default 100% = unity) and per-channel faders
(0–200%, default 100%) multiply on top of XM sample, volume column and
global-volume levels without modifying pattern data.

## ProTracker MOD support

`.mod` files with the classic 31-sample ProTracker layout load directly through
`loomtrak file.mod`, `F9` in the GUI, `loomtrak info file.mod`, or
`loomtrak render file.mod`. The loader handles:

- **Signatures:** `M.K.`, `M!K!`, `4CHN`, `FLT4` (4 channels), `6CHN` (6),
  `8CHN`/`OCTA` (8), `5CHN`–`9CHN` and `10CH`–`32CH`/`32CN` extended counts.
- **Sample layout:** all 31 sample headers are read up front; signed 8-bit
  sample data is decoded to normalized mono floats, loop start/length words are
  converted to frames (loops of one word or less are ignored as in ProTracker),
  and the finetune nibble and default volume are preserved. Each MOD sample
  becomes instrument 1–31 with one sample mapped to all 96 notes.
- **Pattern/sample placement:** MOD has no pattern-count field. The loader
  derives the sample-data offset from the file length and the total sample
  header sizes, so files with extra unreferenced patterns stored before the
  sample data (for example *Crystals*) still decode their samples correctly; it
  falls back to highest-order + 1 for unusual or truncated files.
- **Effects:** `0`–`F` map onto the XM replayer: arpeggio, portamento up/down,
  tone portamento, vibrato, tone-porta + volume slide, vibrato + volume slide,
  tremolo, set panning (`8xx` and `E8x`), sample offset, volume slide, position
  jump (`Bxx`), set volume (`Cxx`), pattern break (`Dxx`, BCD preserved),
  extended effects (`E1x`/`E2x` fine portamento, `E3x` glissando, `E4x` vibrato
  waveform, `E5x` set finetune, `E6x` pattern loop, `E7x` tremolo waveform,
  `E9x` retrigger, `EAx`/`EBx` fine volume slide, `ECx` note cut, `EDx` note
  delay, `EEx` pattern delay) and `Fxx` speed/BPM. `Bxx` combines with `Dxx` on
  another channel even when the break sits on a lower-numbered channel, and
  out-of-range `Bxx` wraps to order 0 as in ProTracker.
- **Playback mode:** imported MODs use the ProTracker/Amiga period engine, 6
  ticks/row and 125 BPM unless pattern `Fxx` commands change them. `F5`/`F6`/
  `F7`/Jam and `loomtrak render` play all channels through the same mixer,
  envelopes and effects as XM modules.

Not supported: 15-sample Soundtracker `.mod` files, Startrekker `FLT8`
split-pattern files, and compressed/compacted MOD variants.

### ProTracker MOD export

LoomTrak can also write 4-channel, 31-sample `.mod` files (`M.K.`), from the
GUI (`Ctrl+M`, *Orders → Exp MOD*), or CLI:

```bash
./target/release/loomtrak export-mod module.xm -o module.mod
```

Because MOD is much more limited than XM, the exporter is deliberately
loss-aware and reports every conversion it made:

- Channels 5+ are omitted; only channels 1–4 are exported.
- Orders are truncated to 128 and patterns remapped densely in order of first
  use; patterns are padded/truncated to the 64-row MOD layout.
- Each distinct (instrument, sample) pair used by exported cells becomes a MOD
  sample slot (up to 31; exceeding this is an error, not silent truncation).
- Notes are folded by octaves into MOD's three-octave range (`C-1`–`B-3` in
  ProTracker naming / `C-2`–`B-4` in LoomTrak terms); a warning is shown when
  folding occurs.
- Samples become signed 8-bit mono; lengths are rounded to whole words, longer
  samples are truncated, ping-pong loops become forward loops, panning is reset
  to center, and finetune is rounded to 1/8-semitone steps.
- Instrument envelopes, fadeout and per-channel panning are not represented.
- Volume-column set-volume, slides, panning and tone portamento are moved into
  the effect column when it is free; otherwise they are dropped with a warning.
  Unsupported XM effects (`K`, `L`, `P`, `R`, `T`, `X`, BPM changes via `Fxx >=
  20`, key-off) are dropped and listed in the report.
- Export notes appear in a GUI dialog or on stderr from the CLI, and the written
  MOD is validated by the round-trip test suite and decodable by libopenmpt.

## S3M and IT import

Scream Tracker 3 (`.s3m`) and Impulse Tracker (`.it`) modules open everywhere
a module can be opened: `loomtrak song.s3m`, `F9` in the GUI (the Open dialog
lists `.xm`, `.mod`, `.s3m`, `.it` and `.loomtrak`), `loomtrak info`,
`loomtrak render` and `loomtrak export-mod`. The file type is detected from its
content (`SCRM` at offset 0x2C for S3M, `IMPM` at offset 0 for IT), not only the
extension.

LoomTrak's replayer is FastTracker II-style, so S3M/IT songs are **converted
into the XM song model on load** (like MODs). After loading, the song plays,
edits and renders like any XM, and it **saves as XM** (or as a `.loomtrak`
project). Quick save (`Ctrl+S`) never writes XM data over the original
`.s3m`/`.it`/`.mod` file: it opens *Save XM* with `<name>.xm` in the same
folder instead. Song Info shows the source format (*Scream Tracker 3 S3M* /
*Impulse Tracker IT*), the Author/Tracker field reads `S3M import` / `IT
import`, and `loomtrak info` prints a list of **import notes** describing every
lossy conversion that was made. Like other players, LoomTrak keeps a song
whose sample data is cut off by the end of the file (the sample is shortened)
or whose compressed sample is damaged (that sample is left silent); both are
listed as import notes. Files with broken headers or pattern data are rejected
with an error.

### What is read

**S3M:** song name, order list (`+++` markers skipped, stops at `---`), initial
speed, tempo and global volume, stereo/mono flag, channel settings (disabled
channels are dropped; only channels that carry pattern data are kept and
compacted, rounded up to an even count) and the default channel pan table,
PCM instruments (8/16-bit, signed/unsigned per the file-format field, stereo
mixed down to mono, forward loops, default volume, C2Spd), packed 64-row
patterns with notes, note cuts, instruments, volumes and effects.

**IT:** song name, order list, initial speed/tempo/global volume, linear/Amiga
slide flag, stereo flag, channel panning (surround → centre; muted channels
dropped; more than 32 used channels keeps the first 32), sample mode and
instrument mode, IT 2.x and old IT 1.x instrument headers, the 120-key
note→sample table, volume and panning envelopes (loop and sustain), fadeout,
auto-vibrato, IT samples (8/16-bit, signed/unsigned, big-endian, delta,
**IT 2.14 and IT 2.15 compressed** 8- and 16-bit samples, stereo mixed down,
forward/ping-pong loops, sustain loops, C5Speed, default volume/pan, sample and
instrument global volume) and packed patterns of any row count up to 1024,
including the volume column.

### Effect conversion

| S3M / IT | Becomes (XM) | Notes |
| --- | --- | --- |
| `Axx` speed | `Fxx` | capped at 31 |
| `Bxx` jump | `Bxx` | |
| `Cxx` break | `Dxx` | S3M row is BCD, IT row is decimal; rows > 63 break to row 0 |
| `Dxy` volume slide | `Axy`, `EAx` / `EBx` | `DxF` / `DFx` fine slides become `EAx` / `EBx` |
| `Exx` / `Fxx` portamento | `2xx` / `1xx`, `E2x` / `E1x`, `X2x` / `X1x` | `EFx` fine, `EEx` extra fine |
| `Gxx` tone portamento | `3xx` | |
| `Hxy` / `Uxy` vibrato | `4xy` | `U` (fine) is ¼ depth, rounded; IT without *Old Effects* is ½ depth |
| `Ixy` tremor | `Txy` | on/off times shifted by one tick (XM counts x+1/y+1) |
| `Jxy` arpeggio | `0xy` | |
| `Kxy` / `Lxy` | `6xy` / `5xy` | fine slide variants become `400`/`300` + volume-column fine slide |
| `Oxx` offset | `9xx` | |
| `Pxy` (IT) pan slide | `Pxy` | nibbles swapped and scaled; fine pan slides dropped |
| `Qxy` retrigger | `Rxy` | |
| `Rxy` tremolo | `7xy` | |
| `S1x` `S2x` `S3x` `S4x` | `E3x` `E5x` `E4x` `E7x` | |
| `S8x` pan | `8xx` | `x × 17` |
| `SBx` `SCx` `SDx` `SEx` | `E6x` `ECx` `EDx` `EEx` | |
| `Txx` tempo (≥ 0x20) | `Fxx` | IT tempo slides `T0x`/`T1x` dropped |
| `Vxx` global volume | `Gxx` | IT 0–128 halved |
| `Wxy` (IT) global vol slide | `Hxy` | halved; fine variants dropped |
| `Xxx` pan | `8xx` | S3M `X00`–`X80` doubled, `XA4` surround → centre |
| note cut `^^^` | `EC0` | or volume 0 / key off when the effect column is busy |
| IT note off / note fade | key off | |

IT volume column: volume, fine and normal volume slides, panning and vibrato
depth map to the XM volume column; pitch slides (`e`/`f`) and tone portamento
(`g`) move to the effect column when it is free (tone portamento otherwise
falls back to the coarser XM volume-column `Fx`).

### What is approximated

- **Effect memory.** ST3 shares one "last parameter" per channel, IT shares
  memory between `D`/`K`/`L`, `E`/`F` and `H`/`U`; XM keeps separate memories.
  Zero parameters (`D00`, `E00`, `F00`, `J00`, `K00`, `I00`, `H00`, …) are
  resolved at load time by walking each pattern channel top to bottom. Memory
  is reset at every pattern start, so a zero parameter that relies on a
  previous pattern falls back to XM's own memory.
- **Channel default panning.** XM has no per-channel pan (a sample's pan is
  applied whenever an instrument is triggered), so the S3M/IT channel pan is
  written as a volume-column `Px` (16 steps) — or `8xx` when the volume column
  is busy — on rows that trigger an instrument without its own default pan.
  Pan changes made by effects are tracked only within the same pattern.
- **Initial global volume** becomes `Gxx` on row 0 of the first pattern in the
  order list (when an effect slot is free).
- **C2Spd / C5Speed** become an XM relative note + finetune (1/128 semitone).
- **IT instruments:** per-key transposition in the note→sample table is kept by
  giving each (sample, transpose) pair its own sample slot while the
  instrument needs at most 16 slots, and dropped otherwise; keys mapped to no
  sample play an empty (silent) slot. Envelopes with more than 12 nodes are
  reduced to the 12 most significant ones (loop and sustain nodes kept); an
  IT sustain *loop* becomes an XM sustain point at its start. Fadeout is scaled
  ×32 (capped at XM's 0xFFF). Instruments with fadeout but no volume envelope
  get a flat sustained envelope so key off fades instead of cutting.
- **Volumes:** IT sample and instrument global volume are folded into the
  sample data. Channel volume (`Mxx`/`Nxy`, channel volume table), mix volume
  and pan separation are ignored.
- **Samples:** stereo samples are mixed down to mono; an IT sustain loop is used
  as the normal loop when there is no normal loop (it then keeps looping after
  key off). Samples longer than 131,070 frames are truncated.
- **Fast volume slides** (ST3 3.00 / S3M flag 0x40) are converted as normal
  slides; IT `Hxy`/`Rxy` depth scaling and auto-vibrato sweep are approximate.

### Not supported

Adlib/OPL FM instruments in S3M (kept as named, empty placeholder
instruments), packed (ADPCM) S3M samples, IT new-note actions / duplicate
checks, pitch and filter envelopes, resonant filters and MIDI macros (`Zxx`,
`S9x`), panbrello (`Yxy`, `S5x`), random volume/pan variation, high sample
offset (`SAx`), fine pattern delay (`S6x`), `S7x` envelope/NNA controls, tempo
slides, and the IT song message (the XM model has no comment field). Each
dropped feature is listed in the import notes.

## Testing and verification

```bash
cargo test                 # library unit tests + integration tests (273 tests)
cargo build --release
```

The suite covers the XM/MOD/WAV parsers, S3M/IT import (synthetic S3M and
IT files built in memory: headers, orders with `+++`/`---` markers, 8/16-bit
signed/unsigned/stereo/looped samples, packed patterns with IT mask/last-value
reuse, effect and volume-column conversion, channel panning, instrument
keyboard maps and envelope reduction, rendering and XM save/re-parse; IT2.14/
IT2.15 decompression against hand-derived bit-level vectors and a test-only
reference compressor round-tripping random, smooth and extreme 8/16-bit data
across block boundaries with all three bit-width change methods; truncation at
every byte length and random corruption never panic), XM round-trips (16-bit, 8-bit,
ping-pong loops, envelopes, sample maps), MOD round-trips/conversions, pattern
machinery (loops, delays, breaks, jumps, out-of-range `Bxx`), envelope
sustain/loop, panning/volume effects, ping-pong playback, pattern
editing/global undo/redo labeled actions/mouse block selection/edge auto-scroll/channel-header track selection/block copy/paste/transpose/interpolation, sample-map click/paint/MAP ALL, instrument/sample new-duplicate-move workflow, single-pattern WAV export, MIDI rescan request, transparent lookahead limiter response/ceiling, audio monitor peak/counters/DSP load/limiter settings, alternating channel-lane shading, beat/bar background bands and eight-channel demo coverage, soft full-width pattern play-row tint, centered continuous follow rotation with neighbouring pattern context/row progress, pause/stop row-line snap and static row-number highlight, playback follow, dual
engine toggle, channel pager, transport, dialogs, save/open/overwrite, WAV and
MOD import/export, sample operations, envelope/sample-map mouse editing, Live
Jam clip launch/queue/paging/scale lock, sidebar instrument list/mixer interactions, master/per-channel mixer volume scaling and fader drag/reset controls, Launchkey Shift+knob mixer mapping, export mixer snapshot, contextual help topics/maps/text-fit checks and F1/dialog `?`/topic navigation/underlying-state preservation,
FX Assist catalog/parameter mapping/BCD rows/slider dragging/keyboard flow and
apply/undo, Guided Tutorial navigation/targets/lesson memory, Song Info metadata and author/tracker editing, pause/resume freezing and resume state, interactive scrollbars (click/drag/wheel across files, orders, pattern rows and lane picker), Song Arranger lane resolution, per-channel engine playback,
slot insert/copy/remove/canonicalization, `.loomtrak` project round-trips,
flattening/dedupe/pattern-limit errors, lane picker/To Pat UI flow and project
shortcuts, background WAV export progress/cancellation and streaming header
updates, pattern channel scrollbar arrows/track/thumb drag/Shift+Tab/horizontal
wheel, aspect-fit mouse coordinate mapping for resized/letterboxed windows, and
BEAT drum synthesis (deterministic output for every kit voice, no NaN or clipping at extreme knobs, kick pitch drop and TUNE direction, decays ending in silence, closed hat brighter than snare brighter than kick by spectral centroid, multi-burst clap envelope, settings round-trip through sample names) and the BEAT grid (lane/instrument setup, step toggle/accent/undo, shared hat lane choke, ALL BARS, mute/solo lanes, swing `EDx` write/removal and speed cap, step length, kit re-render and knob undo coalescing, randomize/preset value ranges, XM round trip, MOD export and WAV render, playhead follow, Ctrl+Shift+B/tab/F1 topic),
rendering of every screen and dialog, colour skins (identity Default, every rendered colour of every screen/dialog mapped by every skin, text contrast per skin, meter/column distinguishability, bounded cache, `display.conf` round-trip and old files, `Ctrl+Shift+G`, the VIS picker through CRT curvature and `--skin` screenshots), plus embedded application-icon grid/buffer decoding and X11 `_NET_WM_ICON` layout.
rendering of every screen and dialog, plus embedded application-icon grid/buffer decoding and X11 `_NET_WM_ICON` layout.
The ACID-1 synth is covered by DSP tests (pitch within 3 cents, no NaN or
denormals at full resonance, constant-time legato slide without envelope
retrigger, accent level/filter boost and accent build-up, gate release, knob
sync keeping automation), engine tests through the mixer (pitch, mute/solo,
keyjazz preview, Master FX, slide/tie gate hold, accent volume column,
`Oxx`/`Sxy` automation, sample instruments unaffected, WAV render), project
`SYNT` round-trip, XM/MOD bounce, and Acid Lab UI tests (shortcut, tab, grid
clicks, keyboard step entry, knobs drag/wheel/bars, randomize, record, demo).

Cross-checks performed during development:

- `ffmpeg` (libopenmpt) decodes `assets/demo.xm` produced by the writer and the
  exported `.mod`; our render of the demo is 43.91 s vs. 43.98 s from
  libopenmpt, with 0.97 RMS-envelope correlation.
- Real ProTracker MODs from the libxmp test suite (including *flowerpower*,
  *ponylips*, *blue damage*, *Ode to Protracker*, *InstrSwapRetrigger*,
  *PatLoop-Break* and OpenMPT's Porta/Amiga-limit tests) were compared against
  libopenmpt renders. Song lengths match closely (e.g. *flowerpower* 108.32 s
  vs. 108.42 s, *ponylips* 124.81 s vs. 124.90 s, *blue damage* 44.81 s vs.
  44.90 s) and long-song RMS envelopes correlate at up to 1.00. This testing
  caught and fixed two real loader bugs: double BCD conversion of `Dxx` and
  sample data being read from unreferenced pattern slots. Test fixtures are not
  redistributed.
- The live GUI was exercised under X11 with synthetic mouse/keyboard events:
  playback with real audio, playback follow, pattern note entry, undo, block
  editing, envelope point editing, waveform selection and loop creation, and
  Live Jam launching/queueing across a pattern boundary. The resizable
  FullHD UI was verified live under Xvfb at 1920×1080, 1280×900 and 1600×800,
  including aspect-fit letterboxing and click mapping after resize.

## Scope and known differences from the original trackers

LoomTrak is a from-scratch tracker that fuses FastTracker II-style XM authoring
and playback with ProTracker-style MOD handling; it is not a cycle-exact
reconstruction of either 1990s binary:

- The audio path is floating-point with 4-point cubic interpolation and a
  transparent lookahead limiter, so it is not sample-for-sample identical to
  FT2's integer mixer.
  Effect timing and behavior follow FT2's tick model; tiny differences in
  vibrato/auto-vibrato rounding or interpolation remain possible.
- The UI is an original 960×540 logical pixel-art layout (16:9, opened at
  1920×1080 and freely resizable), not a pixel-identical copy of either
  DOS/Amiga tracker UI. Eight channels × 35 rows are shown at once (plus a clickable toolbar) with
  horizontal row scrolling and a draggable channel scrollbar under the rows;
  the pattern and Jam grids extend down to the status bar, and the deck/sidebar
  mixer pages through 10-channel banks.
- File support covers XM load/save, 31-sample ProTracker-style MOD load/export,
  S3M and IT loading (converted to XM, see [S3M and IT import](#s3m-and-it-import)),
  native `.loomtrak` projects, and WAV import/export. It does not implement XI
  instrument files, ADPCM/OXM compressed XM samples, XM stereo samples (skipped
  on load), 15-sample Soundtracker MODs, Startrekker `FLT8` split-pattern MODs,
  or every legacy tracker format. MOD export is intentionally lossy as detailed
  above. XM and MOD cannot represent per-channel lane references or slot
  mutes, so those are preserved only in `.loomtrak` projects and flattened on
  XM/MOD export; lane source patterns differing in length are clipped/padded to
  the slot primary pattern length, and flattening over 256 patterns is an
  error rather than silent truncation.
- Samples per instrument are limited to 16, instruments to 128, channels to 32,
  patterns/orders to 256 each. Very large patterns (e.g. 1024 rows × many
  channels) may exceed the XM packed-size field when saving; the app reports
  the error instead of truncating.
- Live Jam uses existing orders/patterns as clips; it does not record audio
  clips. Scale lock previews notes only; it does not auto-write notes while
  playing. FX Assist is a friendly editor for standard XM effect bytes (it
  does not add new playback effects); volume-column shortcuts remain manual.
  Free-form automation lanes and drag-and-drop loading remain future roadmap
  items.

