# LoomTrak Reference

Complete keybindings, effect coverage, command-line options, file-format
details, test coverage and known differences from the original trackers.

- New here? Start with the [README](../README.md) and [Quick start](../README.md#quick-start).
- Prefer a guided walkthrough? Read the [User Guide](USER_GUIDE.md) or press
  **`Ctrl+T`** inside the app for the 10-lesson **LoomTrak Academy** tutorial.
- Press **`F1`** inside LoomTrak for the compact on-screen key reference.

## Contents

1. [Command line](#command-line) — GUI flags, examples and WAV export behavior
2. [Controls](#controls) — global keys, MIDI keyboard, tutorial, Song Info, dual engine,
   pattern editing, FX Assist, instruments/samples, Orders, Song Arranger and
   Live Jam
3. [Supported effects](#supported-effects) — the 38 XM effect entries
4. [ProTracker MOD support](#protracker-mod-support) — loading, playback and
   [4-channel MOD export](#protracker-mod-export)
5. [Testing and verification](#testing-and-verification) — test coverage and
   compatibility cross-checks
6. [Scope and known differences from the original trackers](#scope-and-known-differences-from-the-original-trackers)

---

## Command line

```text
loomtrak [OPTIONS] [FILE.xm|FILE.mod|FILE.loomtrak]
                                             Open the tracker GUI (optionally with a module/project)
loomtrak render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]
                                             Render a module to 16-bit stereo WAV
loomtrak info <FILE>                         Print module, pattern and instrument details
loomtrak export-mod <FILE> [-o OUT.mod]      Export a module as 4-channel ProTracker MOD
loomtrak demo [OUT.xm]                       Write the built-in "Neon Circuit" as XM
loomtrak help | --help                       Show help
loomtrak version | --version                 Show version
```

GUI options (mainly for testing and documentation):

```text
--screenshot FILE.ppm    Render one screen to a binary PPM and exit (needs no display)
--screen NAME            pattern | instrument | sample | orders | arranger | jam | help | tutorial
--dialog NAME            open | save | project | export | import | message | confirm | prompt | fxassist | lanepicker | info
--mute-audio             Do not open an audio device
--no-midi                Do not connect MIDI input ports
--scale 1|2              Initial window scale: 1 = 960×540, 2 = 1920×1080
                         (default 2; the window is freely resizable)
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
runs on a background thread and shows a retro **EXPORTING WAV** dialog with a
segmented progress bar, rendered seconds vs. estimated song length, an
extended-render indicator for looping songs, and a **CANCEL EXPORT** button
(`Esc` also cancels). The interface stays responsive while rendering. The
exporter streams 16-bit PCM into a hidden temporary file and renames it into
place on success, so cancelling or an error never deletes an existing output
file and leaves no partial `.part` file behind.

![WAV export progress dialog](../assets/screenshots/wav-export.png)

MOD export prints conversion notes to stderr (CLI) or shows a summary dialog
(GUI); see [ProTracker MOD export](#protracker-mod-export).

## Controls

Press **F1** inside the app for this reference on screen.

### Global

| Key | Action |
|---|---|
| `F1` / `F2` / `F3` / `F4` / `F12` | Help / Pattern editor / Instrument editor / Sample editor / Orders & song settings |
| `Ctrl+J` or the `JAM` tab | Live Jam clip launcher |
| `F5` / `F6` / `F7` / `F8` | Play song / Play pattern / Play from cursor order+row / Stop |
| `P` or `Pause`, or top-bar `PAUSE`/`RESUME` | Pause / resume playback in place (position, row, tick, envelopes and sample offsets freeze; audio goes silent until resumed) |
| `I`, or click the song name in the top bar | Open **Song Info**: name, author/tracker, format, source path/size, engine, channels, speed/BPM, patterns/orders, instruments/samples, arranger overrides and estimated length, with **Rename Name** and **Edit Author** buttons |
| `F9` / `F10` / `F11` | Open module / Save module as XM / Export song to WAV |
| `Ctrl+M` | Export as ProTracker MOD |
| `Ctrl+O` / `Ctrl+S` / `Ctrl+N` | Open / Quick save / New module |
| `Ctrl+I` | Import a WAV sample into the current instrument |
| `Ctrl+Z` / `Ctrl+Y` | Undo / Redo pattern edits |
| `Ctrl+F` | Toggle pattern-view follow during playback |
| `Ctrl+T` | Open the Guided Tutorial (LoomTrak Academy); remembers the last lesson |
| `Ctrl+Shift+M` or the `MATRIX` tab | Open the Song Arranger / channel-lane matrix |
| `Ctrl+Shift+S` | Save a native `.loomtrak` project (keeps arranger lanes) |
| `Ctrl+Up` / `Ctrl+Down` | Previous / next instrument (previous / next slot on Orders & Matrix screens) |
| `Esc` | Close dialog / cancel numeric edit / clear selection / stop playback / back to pattern |
| Mouse wheel over sidebar | Orders list steps selection; mixer pages 10-channel banks |
| Window edges/corners | Resize freely; 16:9 content scales with aspect-fit letterboxing |

### MIDI keyboard input

LoomTrak connects automatically to **all available MIDI input ports** at
startup (ALSA sequencer on Linux, CoreMIDI on macOS, WinMM on Windows); the
connected port names are printed to stderr and shown in the status bar. Pass
`--no-midi` to disable MIDI input.

- Note-on previews the selected instrument (`F4` previews the selected sample
  directly; `JAM` applies scale lock when enabled). Volume/panning envelopes and
  auto-vibrato are applied to MIDI previews too.
- With `F2` Pattern, EDIT on and the cursor in the note column, incoming MIDI
  notes are written at the cursor using the selected instrument and advance one
  row. Notes outside the XM range (C-0..B-7) are ignored.
- The sustain pedal (CC64) holds notes after key release; CC120/CC123 clear
  sounding notes. Velocity, aftertouch, pitch bend and MIDI clock are not
  interpreted (velocity 0 note-on is treated as note-off).
- Computer-keyboard piano keys and MIDI notes share the monophonic preview; a
  MIDI note-off/release falls back to the most recent held MIDI key, if any.

### Guided tutorial (`Ctrl+T`) and written guide

Press `Ctrl+T` anywhere (outside text prompts) to open **LoomTrak Academy**, a
10-lesson interactive tour: welcome, transport/pause, pattern entry, blocks,
FX Assist, instruments/samples, Orders/Arranger, Live Jam/mixer, files/
projects/export, and the dual engine. Move with `Left`/`Right` (or
`Enter`/`Space`/`Home`/`End`), press the **OPEN …** button to jump to the
editor a lesson describes, and `Ctrl+T` returns to the same lesson when you
come back. The Help screen (`F1`) also mentions `Ctrl+T`.

For a printable/readable walkthrough with workflow recipes (first edit in 60
seconds, making a variation, arranger layering, FX Assist columns, Live Jam
auditioning, exporting safely, and a full key reference), see
[`docs/USER_GUIDE.md`](USER_GUIDE.md).

![Guided tutorial](../assets/screenshots/tutorial.png)

### Song info and author metadata

Press `I` or click the module name in the top bar to open **Song Info**. It
shows the module name, author/tracker field, format (`.xm`, `.mod`,
`.loomtrak` or unsaved), source path and file size, modified state, frequency
engine, channel count, speed/BPM, pattern/order counts, used instruments and
samples, arranger lane overrides and estimated song length. **Rename Name**
edits the 20-character module title; **Edit Author** edits the 20-character
tracker/author string.

XM has no dedicated author field: it stores a 20-character module name and a
20-character tracker string, and many XM authors put their name in the tracker
string. LoomTrak labels that field **Author/Tracker** and writes it back to the
XM header and to `.loomtrak` projects. MOD files only store a 20-character
title, so the loader marks their tracker as `MOD import`; editing it is kept in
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
| `Space` | Toggle edit mode (off = keyjazz only) |
| `Enter` | Open **FX Assist** for the cursor cell (effect picker + parameter editor) |
| Arrow keys | Move row and cell cursor; Left/Right walks every digit |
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
| `Ctrl+A` | Select the whole pattern |
| `Ctrl+E` | Interpolate set-volume and same-effect parameters across a multi-row selection |
| `Ctrl+Shift+Up/Down` | Transpose selected notes (or whole pattern) ±1 semitone |
| `Ctrl+Shift+PgUp/PgDn` | Transpose selected notes (or whole pattern) ±12 semitones |

Note entry writes the current instrument number and advances to the next row.
With edit mode off, piano keys audition the selected instrument without
changing the pattern. Out-of-range notes are skipped by transposition; notes
outside the current selection are untouched. Interpolation needs a selection
spanning at least two rows: if the first and last rows have set-volume cells
(or the same effect), the rows between them are filled linearly.

**Playback follow:** while playing, the pattern view automatically follows the
playing order/pattern and scrolls so the playhead row (red gutter) stays visible
with a few rows of lead-in. Starting playback re-enables follow. Scrolling the
pattern with the mouse wheel or clicking an order while playing pauses follow
so you can browse freely; press `Ctrl+F` to toggle/re-enable it.

**Block selection:** selected cells are highlighted in deep blue; the edit
cursor stays visible inside the block. Copy/paste and clearing operate on whole
cells (all columns: note, instrument, volume, effect/param). Paste anchors the
block at the cursor cell/channel and clips to pattern bounds.

**Channel navigation:** the pattern editor shows 7 channels at a time. The
strip under the rows (`< CH 01-07/16 [thumb] >`) is a live horizontal channel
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

### Instrument editor

- Click the envelope graph to add a point (envelopes switch on automatically);
  drag points to edit them. Points stay sorted by tick; `Delete` removes the
  selected point (minimum two points remain).
- Piano keys (`Z S X D C V G B H N J M` and `Q 2 W 3 E R 5 T 6 Y 7 U`, with
  `[`/`]` changing octave) preview the selected instrument using the current
  sample map. Hold a key to sustain a looped sample; releasing stops it.
  Volume/panning envelopes and auto-vibrato are applied to previews; fade-out
  runs when a note is keyed off (`OFF`/`1`/`Kxx`) during pattern/song playback.
- `Tab` switches between volume and panning envelopes. The `VOL`/`PAN` buttons
  select the active envelope; `ON`, `SUS`, `LOOP` toggle flags. Keyboard
  shortcuts when no field is selected: `Shift+V`/`Shift+P` select envelope,
  `Shift+E`/`Shift+S`/`Shift+L` toggle On/Sustain/Loop (plain letters are
  piano keys).
- `SUS`, `LPS`, `LPE`, `FADE`, `SWP`, `DEP`, `RATE` are clickable numeric
  fields — click and type digits (decimal for envelope indices, hex for fadeout
  and vibrato values). `Enter` or `Esc` finishes editing; `Backspace` deletes
  the last digit. `VIB` cycles sine/square/ramp+/ramp−.
- Click any cell of the **Sample Map** to cycle that note through the
  instrument's samples. Rows are octaves 0–7, columns are C, C#, D, … B.
- The sample list selects the active sample; `Import WAV`, `New`, `Delete` and
  `Name` manage samples. Sample fields (volume, finetune, panning, relative
  note, loop start/length) are editable below, along with loop type and storage
  bit depth.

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
  directly (rather than following the instrument's sample map).

### Orders & song settings (`F12`)

| Input | Action |
|---|---|
| `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End` | Select order |
| `Ctrl+Up`/`Ctrl+Down` or `Up`/`Down` buttons | Move selected order earlier/later |
| `Left`/`Right` | Previous/next pattern assigned to the selected order |
| `Insert` / `Delete` | Add an order / remove the selected order |
| `Space` | Play song / stop |
| Mouse buttons | `+Ord`, `-Ord`, `Up`, `Down`, `New`, `Exp MOD`, `Exp WAV`, pattern/rows steppers, speed/BPM/channels/restart steppers, engine toggle, transport |

The left list shows every order with its pattern number, pattern length and
non-empty event count; the playing order is highlighted red. Orders, the mixer
and the inspector are also available in the persistent right sidebar on every
screen, and the orders and mixer panels extend to the full available height.

### Song Arranger / Pattern Matrix (`MATRIX` / `Ctrl+Shift+M`)

The Arranger screen is a bird’s-eye grid of **song slots** (rows, one per order)
against **channels** (7 columns at a time with the shared horizontal channel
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
- Arranger slot functions are not part of the Undo stack (they are structural
  operations like order edits); save a `.loomtrak` project before large
  rearrangements.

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

Notable FT2 behaviors reproduced: effect-parameter memory, pattern-loop row
bookkeeping, pattern-delay repeats without re-reading notes, note delay/cut
tick timing, retrigger counting, key-off handling, envelope sustain/loop
initialization, and linear vs. Amiga period tables with 96-note × 16-finetune
resolution. The mixer uses 4-point cubic interpolation, constant-power panning
and a gentle soft limiter.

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

## Testing and verification

```bash
cargo test                 # library unit tests + UI integration tests (75 tests)
cargo build --release
```

The suite covers the XM/MOD/WAV parsers, XM round-trips (16-bit, 8-bit,
ping-pong loops, envelopes, sample maps), MOD round-trips/conversions, pattern
machinery (loops, delays, breaks, jumps, out-of-range `Bxx`), envelope
sustain/loop, panning/volume effects, ping-pong playback, pattern
editing/undo/block copy/paste/transpose/interpolation, playback follow, dual
engine toggle, channel pager, transport, dialogs, save/open/overwrite, WAV and
MOD import/export, sample operations, envelope/sample-map mouse editing, Live
Jam clip launch/queue/paging/scale lock, sidebar orders/mixer interactions,
FX Assist catalog/parameter mapping/BCD rows/slider dragging/keyboard flow and
apply/undo, Guided Tutorial navigation/targets/lesson memory, Song Info metadata and author/tracker editing, pause/resume freezing and resume state, interactive scrollbars (click/drag/wheel across files, orders, pattern rows and lane picker), Song Arranger lane resolution, per-channel engine playback,
slot insert/copy/remove/canonicalization, `.loomtrak` project round-trips,
flattening/dedupe/pattern-limit errors, lane picker/To Pat UI flow and project
shortcuts, background WAV export progress/cancellation and streaming header
updates, pattern channel scrollbar arrows/track/thumb drag/Shift+Tab/horizontal
wheel, aspect-fit mouse coordinate mapping for resized/letterboxed windows, and
rendering of every screen and dialog, plus embedded application-icon grid/buffer decoding and X11 `_NET_WM_ICON` layout.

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

- The audio path is floating-point with 4-point cubic interpolation and a soft
  limiter, so it is not sample-for-sample identical to FT2's integer mixer.
  Effect timing and behavior follow FT2's tick model; tiny differences in
  vibrato/auto-vibrato rounding or interpolation remain possible.
- The UI is an original 960×540 logical pixel-art layout (16:9, opened at
  1920×1080 and freely resizable), not a pixel-identical copy of either
  DOS/Amiga tracker UI. Seven channels × 36 rows are shown at once with
  horizontal row scrolling and a draggable channel scrollbar under the rows;
  the pattern and Jam grids extend down to the status bar, and the deck/sidebar
  mixer pages through 10-channel banks.
- File support covers XM load/save, 31-sample ProTracker-style MOD load/export,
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

