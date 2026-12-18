# LoomTrak User Guide

Welcome to **LoomTrak**, a dual-engine retro tracker for FastTracker II XM and
ProTracker MOD modules. This guide teaches the workflow from first launch to
arranging and exporting a song.

There are three ways to learn:

- **In the app:** press **`Ctrl+T`** for the 10-lesson **LoomTrak Academy**
  guided tour (Left/Right move between lessons; the **OPEN …** button jumps
  straight to the editor being described). Press **`F1`** for the compact key
  reference.
- **In this guide:** read the chapters below or jump to the
  [workflow recipes](#workflow-recipes).
- **Deep reference:** see the [Reference](REFERENCE.md) for complete controls,
  effects, MOD format/export details and CLI options; build and install steps
  are in the [README](../README.md#quick-start).

---

## 1. First launch

```bash
cargo build --release
./target/release/loomtrak                 # opens with the Neon Circuit demo
./target/release/loomtrak song.xm         # open an XM
./target/release/loomtrak song.mod        # open a ProTracker MOD
./target/release/loomtrak song.loomtrak   # open a native project
```

The default window opens at 1920×1080 from a 960×540 logical VGA-style canvas
and is freely resizable (16:9 content scales with aspect-fit letterboxing).
Use `--scale 1` if you prefer a 960×540 window on a small display. If no audio
device is available, playback and VU meters continue in silent clock mode.
On X11 the window icon (a cyan L, yellow waveform and magenta playhead) is set
automatically. To get a desktop-menu/dock launcher—and an icon under Wayland,
where compositors read it from the installed entry—install
`assets/loomtrak.desktop` and `assets/icons/` as shown in the README.

The demo song starts stopped. Press **`F5`** to play it, **`P`** to pause/resume,
and **`F8`** to stop.

---

## 2. The screen at a glance

- **Top bar:** LoomTrak logo, engine badge (`XM-LIN` / `PT-AMI`), song name
  (click it or press `I` for Song Info), transport buttons **PLAY**, **PTN**,
  **STOP**, **PAUSE/RESUME**, transport state and `F1 HELP`.
- **Deck (top strip):**
  - *Instrument panel*: selected instrument/sample, volume/finetune/panning,
    fadeout/vibrato summary and sample waveform preview.
  - *Module panel*: order/pattern, row/speed/BPM, channels/global volume,
    engine mode, elapsed time and oscilloscope.
  - *Order list*: compact song order overview (click an order to jump).
  - *Channels panel*: 10 VU/note meters per page; click a row to mute,
    Shift+click to solo, wheel to page.
- **Tabs:** `F2 PATTERN`, `F3 INST`, `F4 SAMPLE`, `F12 ORDERS`, `MATRIX`
  (Song Arranger), `JAM` (Live Jam), `F1 HELP`. The guided tour is available
  from `Ctrl+T` and listed on the Help screen.
- **Main editor (left, 640 px logical):** the active screen.
- **Persistent right sidebar:**
  - **ORDERS** list with playing/queued/selected markers (click or wheel).
  - **MIXER** — 10 channels per page: channel, note, instrument, VU, **M**
    (always mutes) and **S** (always solos). Wheel pages banks.
  - **INSPECTOR** — engine/playback state, screen context, current cell,
    selection/clipboard, loop/envelope/lane details and quick tips.
- **Status bar (bottom, full width):** contextual hints, recent status
  messages and right-side cursor/engine information.

**Scrollbars:** every list scrollbar (file browser, Orders list, sidebar/deck
orders, Pattern rows, Lane picker) supports clicking the track to jump,
dragging the thumb, and the mouse wheel over the list. Pattern/Arranger channel
bars additionally have `<`/`>` arrow buttons.

---

## 3. Transport, pause and playback follow

| Key / mouse | Action |
|---|---|
| `F5` | Play song from order 0 (or from selected order using Orders screen) |
| `F6` | Loop the current pattern |
| `F7` | Play from the cursor's order and row |
| `F8` | Stop (clears pause) |
| `P` or `Pause` | Pause / resume in place |
| `Esc` | Stop when playing; otherwise cancel selection/dialog or return to Pattern |
| `Ctrl+F` | Toggle playback follow |
| `Ctrl+J` | Open Live Jam |

**Pause** freezes row, tick, fractional frame timing, envelopes, effect memory
and sample positions. While paused the audio goes silent and VU meters decay;
piano previews can still sound. Resuming continues exactly where you stopped.
Starting playback again or pressing Stop clears pause.

When playback follow is on, the Pattern screen scrolls the playing order,
pattern and row into view. Clicking an order or scrolling rows pauses follow;
press `Ctrl+F` to re-enable it.

---

## 4. Pattern editor basics (`F2`)

### Entering notes

- **`Space`** toggles **EDIT** mode (keys write into the pattern) and **JAZZ**
  mode (keys audition only). The status bar and tab info show which is active.
- Piano rows:
  - lower octave: `Z S X D C V G B H N J M`
  - upper octave: `Q 2 W 3 E R 5 T 6 Y 7 U`
- Number row keys plus `2`, `3`, `5`, `6`, `7` are the upper-row sharps.
- `1` or `` ` `` writes **OFF** (note off). `Backspace` also writes note off.
- `[` / `]` (or `-` / `=`) change octave; the current octave is shown in the
  status bar. Notes beyond the 96-note XM range are skipped.
- Note entry writes the current instrument number and advances one row.

### Moving and editing

| Key | Action |
|---|---|
| Arrows | Move cursor/cell; Left/Right walks note → instrument → volume → effect digits |
| `Tab` / `Shift+Tab` | Next / previous channel (wraps) |
| `PgUp` / `PgDn` | Jump 16 rows |
| `Home` / `End` | First / last row |
| `Delete` | Clear cell, or the selected block if a selection exists |
| Hex `0-9 A-F` | Edit instrument, volume-range digits, effect parameter digits |
| Effect letters (`0-9 A-H K L P R T X`) | Write effect command in the effect column |
| `Space` | Toggle EDIT/JAZZ |

In the volume column, `0`–`4` followed by a hex digit sets volume `00`–`40`.
Command letters are also accepted there: `D/U` volume slide, `F/G` fine volume
slide, `S/W` vibrato speed/depth, `P` panning, `L/R` pan slide, `T` tone
portamento, `V` set volume.

### Channel scrollbar

The pattern shows 7 channels × 36 rows. Under the rows is a horizontal channel
bar:

```
< CH 01-07/16 [========thumb========] >
```

- Click `<` / `>` to step one channel.
- Click the track to jump to that area.
- Drag the thumb.
- Swipe horizontally (trackpad/wheel) over the pattern grid.
- Scrolling moves the cursor into the visible window. `Tab` and `Shift+Tab`
  still cycle every channel.

### Blocks, copy/paste, transpose and undo

- **`Shift+Arrows`**, **`Shift+PgUp/PgDn`**, **`Shift+Home/End`** extend a
  rectangular selection; **`Shift+Left/Right`** extend by channels.
- **`Ctrl+C` / `Ctrl+X` / `Ctrl+V`** copy / cut / paste whole cells (note,
  instrument, volume, effect + parameter). Paste anchors at the cursor cell and
  clips to pattern bounds.
- **`Ctrl+A`** selects the entire pattern.
- **`Ctrl+E`** interpolates set-volume cells or matching effect parameters
  across the first and last selected rows (needs at least two rows).
- **`Ctrl+Shift+Up/Down`** transposes selected notes ±1 semitone;
  **`Ctrl+Shift+PgUp/PgDn`** transposes ±12. With no selection, the whole
  pattern is transposed; notes are clamped to the valid range.
- **`Ctrl+Z` / `Ctrl+Y`** undo/redo pattern edits and block operations.

---

## 5. FX Assist — effects without typing hex (`Enter`)

Put the cursor on any cell and press **`Enter`** (FX Assist edits the cell's
effect column and remembers the cell's target even if playback follow moves the
screen).

| Control | Action |
|---|---|
| Effect list | 38 XM effects (base commands + `E1`–`EE` and `X1`/`X2` subcommands) grouped by colour: pitch, volume, pan, timing, sample/FX |
| `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End` | Choose effect |
| `Tab` / `Shift+Tab` | Switch between the two parameter controls |
| `Left`/`Right` (or `-`/`=`) | Step active control |
| `1`–`5` | Quick values 0 / 25% / 50% / 75% / MAX |
| Sliders | Click or drag; mouse wheel over a slider adjusts it |
| Chips / Quick Presets | One-click values (e.g., Major/Minor/Octave arps, Vibrato presets, pan positions, volume levels, BPM 125/150) |
| `Enter` | Insert effect and close |
| `Shift+Enter` | Insert, advance one row and keep FX Assist open |
| `Esc` | Cancel |
| **CLEAR FX** | Remove the effect from the cell (undoable) |

FX Assist chooses human-friendly controls:

- `0` Arpeggio → X/Y semitone offsets
- `1`/`2`/`3` → slide/tone-porta speed
- `4`/`7` → Vibrato/Tremolo speed and depth
- `8` → Panning with L/C/R readout
- `9` → sample offset in ×256-frame steps
- `A`/`H`/`P` → volume/global/pan slide up-right vs down-left
- `B` → order, `C`/`G` → volume 0–64, `D` → decimal row (written as BCD `D32`)
- `F` → auto-detects **Speed 1–31** vs **BPM 32–255**
- `E1`–`EE` / `X1`/`X2` → fixed subcommand with only the nibble exposed
- `K` → tick, `L` → envelope position, `R`/`T` → two-nibble controls

The panel shows the resulting 3-character cell FX, target pattern/row/channel
and a plain-English summary before you commit. Every insert pushes an undo
snapshot.

---

## 6. Instruments (`F3`) and samples (`F4`)

### Instrument editor

- 80 visible instrument slots (up to 128 in the file); `Ctrl+Up/Down` or the
  `<` / `>` buttons change instrument. `Rename` sets the instrument name.
- **Preview:** with no numeric field active, play the piano keys
  (`Z S X D C V G B H N J M` / `Q 2 W 3 E R 5 T 6 Y 7 U`, octave with `[`/`]`)
  to audition the selected instrument. Volume/panning envelopes and
  auto-vibrato apply to the preview; fade-out runs after key-off during
  playback. In `F4` the keys preview the selected sample directly.
- **MIDI keyboard:** connect any USB/MIDI keyboard before or after launching
  LoomTrak — all MIDI input ports are opened automatically (use `--no-midi` to
  disable). Play notes to audition the selected instrument/sample; with
  Pattern EDIT on and the cursor in the note column, MIDI notes are recorded
  and advance the row. The sustain pedal (CC64) holds released notes.
- **Envelopes:** `VOL` / `PAN` select the envelope; click the graph to add a
  point (envelope switches on), drag points to move them, `Delete` removes the
  selected point (two points minimum). `ON`, `SUS`, `LOOP` toggle flags.
  With no field selected, `Shift+V`/`Shift+P` select the envelope and
  `Shift+E`/`Shift+S`/`Shift+L` toggle On/Sustain/Loop.
  Numeric fields edit sustain/loop points, fadeout, vibrato type/sweep/depth/
  rate.
- **Sample map:** grid of octaves 0–7 × 12 semitones; click a cell to cycle the
  sample assigned to that note.
- **Sample list:** up to 16 samples per instrument; `Import WAV`, `New`,
  `Delete`, `Name`. Fields edit volume, finetune, panning, relative note, loop
  start/length, loop type and 8/16-bit storage.
- The bottom strip previews the selected sample's waveform with loop markers.

### Sample editor

- Drag in the waveform body to select a range; the selection lane shows
  `start..end (frames)`.
- Drag in the top **loop lane** to set loop start/length directly (forward
  loop); handles show the loop.
- Operations: `Norm`, `Reverse`, `Crop` (to selection), `Silence`, `FadeIn`,
  `FadeOut`, `Amp+`, `Amp-`, `LoopSel` (loop from selection), `LoopOff`,
  `ClrSel`. `Loop:` cycles Off → Forward → Ping-pong; `Bits:` toggles 8/16.
- The bottom **Sample Stats** panel shows frames, duration, peak, RMS, DC
  offset, zero crossings, loop/selection info and sample parameters.
- `Ctrl+I` imports a WAV into the current instrument from anywhere.

---

## 7. Orders, song settings and the Song Arranger (`F12` / `MATRIX`)

### Orders & song settings (`F12`)

- Left list of orders: click/Up/Down/PgUp/PgDn/Home/End selects. `Insert` adds
  an order copying the current one; `Delete` removes it; `Ctrl+Up/Down` moves
  it. `Left`/`Right` assigns the previous/next pattern to the selected order.
- Song Settings: `Name` + **Rename Module**, `Channels`, `Speed`, `BPM`,
  `Restart order`, `Engine` toggle, order actions (`+Ord`, `-Ord`, `Up`,
  `Down`, `New`, `Exp MOD`, `Exp WAV`), `Order pattern` and `Pattern rows`
  steppers, and transport buttons.

### Song Arranger / Pattern Matrix (`MATRIX` tab or `Ctrl+Shift+M`)

The Arranger is a grid of **song slots** (rows, one per order) × **channels**
(7 columns at a time with the horizontal channel bar). Each cell is a channel
lane:

- **`P00`** — **Primary**: plays that channel from the slot's primary pattern
  (`orders[slot]`), the pattern still edited in the Pattern screen.
- **`*P03`** — **Pattern override**: borrows this channel column from another
  source pattern.
- **`OFF`** — silences this channel in this slot.

Example: keep drums on Pattern 00 channels 1–2 for the whole song, then swap
only the lead column on channels 3–7 in later slots without duplicating the
drum data.

| Input | Action |
|---|---|
| `Up`/`Down`, `PgUp`/`PgDn`, `Home`/`End` | Select slot |
| `Left`/`Right`, `Tab`/`Shift+Tab` | Move channel cursor |
| `Enter` or click a cell | Open **Lane Source** picker: Primary / OFF / any pattern (with row/event counts) |
| `Delete`/`Backspace` | Reset lane to Primary |
| `O` | Toggle lane OFF / Primary |
| `Insert` | Add slot after selected (copies its lanes) |
| `Ctrl+Delete` | Remove selected slot |
| `Ctrl+Up`/`Ctrl+Down` | Move selected slot |
| `U` or **To Pat** | Materialize resolved slot into a new unique pattern, clear its overrides |
| Mouse wheel | Scroll slots; horizontal wheel/trackpad pages channels |
| Buttons | `+Slot`, `-Slot`, `Up`, `Down`, `Pick`, `To Pat`, `Save Proj` |

Notes:

- Pattern screen channel headers show `Pxx`/`OFF` badges for overridden lanes
  in the selected slot. The Pattern editor always edits the slot's primary
  pattern.
- Playback resolves lanes per channel in Song, Play From Cursor, Live Jam and
  WAV/CLI renders. Slot length follows the primary pattern; shorter source
  lanes read as empty rows, longer ones are clipped.
- `To Pat` is the fast "make unique": it combines the primary pattern with the
  slot's effective lanes into a new pattern and assigns it to that slot.
- Slot/lane operations are structural (like order edits) and are not part of
  the pattern undo stack.

---

## 8. Live Jam (`Ctrl+J` / `JAM`)

- 40 clips per page in a 4×10 grid; one clip per order/arranger slot, showing
  order, pattern, rows and resolved event count.
- **Click** a clip: if stopped, plays it now; if Jam is already playing, it is
  queued for the next pattern boundary (yellow `QUEUED`).
- **Shift+click** launches it immediately. `Space` plays/stops; `Enter` launches
  the selected clip; `Left`/`Right` page.
- Jam loops the current clip (pattern loops like `E6x` still work) and switches
  to the queued clip at the pattern boundary.
- **Scale Lock:** `LOCK` on/off, `ROOT` cycles C–B, scale cycles Chromatic,
  Minor, Major, Dorian, Penta Min, Penta Maj. Piano keys preview the selected
  instrument snapped to the scale (octave shared with Pattern `[`/`]`).
- Right panel shows state, clip, queued next clip, page controls, tips.

---

## 9. Mixer, engine and Song Info

- Sidebar **MIXER** and deck **CHANNELS** page through 10-channel banks with
  the wheel. In the sidebar, **M always mutes** and **S always solos** (even if
  Shift is held). Shift+click solo still works on deck channel rows.
- **Dual engine:** click the top-bar `XM-LIN` / `PT-AMI` badge, or use
  *Orders → Engine*.
  - **XM-LIN** (FastTracker II linear periods): even 64-unit-per-semitone
    spacing; consistent slide speed across octaves; default for `.xm`.
  - **PT-AMI** (ProTracker/Amiga periods): classic period table; slides feel
    smaller at low notes and larger at high notes; default for `.mod`.
  - Only pitch/period math and slide/vibrato scaling change. Timing, effects,
    envelopes, mixer, channels, Jam and pattern flow stay identical. Switch
    while stopped for clean A/B comparison.
- **Song Info (`I` or click the song name):** name, author/tracker field,
  format, source path/size, modified state, engine, channels, speed/BPM,
  patterns/orders, instruments/samples, arranger overrides and estimated
  length. Buttons **Rename Name** and **Edit Author** (`N`/`T` shortcuts while
  open). XM stores a 20-char module name and 20-char **tracker/author** string;
  LoomTrak's `.loomtrak` projects keep both. MOD has only a 20-char title.
  `loomtrak info FILE` prints a terminal summary.

---

## 10. Files, projects, export and WAV progress

- **`F9` Open:** file browser lists `.xm`, `.mod` and `.loomtrak`. Enter or
  click opens; Backspace goes to parent; Tab switches list/filename in save
  dialogs.
- **`F10` Save XM:** standard XM 1.04. If arranger overrides are active they
  are flattened into full patterns and orders (status bar notes this).
- **`Ctrl+Shift+S` Save Project:** native `.loomtrak` file storing XM data plus
  the non-destructive arranger matrix. `Ctrl+S` quick-saves in the format of the
  current path (`.loomtrak` stays native; XM stays XM).
- **`Ctrl+M` Export MOD:** 4-channel 31-sample 8-bit MOD with conversion
  warnings. Arranger lanes are flattened first. MOD limits apply (64 rows,
  octave folding, loss of envelopes/panning/unsupported effects).
- **`F11` Export WAV:** 44.1 kHz 16-bit stereo render. Runs on a background
  thread with the **EXPORTING WAV** dialog: segmented progress bar, rendered
  seconds vs. estimated length, extended-render mode for looping songs hitting
  the 600 s cap, and **CANCEL EXPORT** (`Esc`). Cancel/error leaves an existing
  destination file untouched and removes temporary `.part` files.
- **Import WAV:** `Ctrl+I` or Sample editor Import. RIFF/WAVE 8/16/24/32-bit PCM
  and float32, mono/stereo.
- **New (`Ctrl+N`):** asks before discarding unsaved changes.
- **Overwrite protection:** saving/exporting over an existing file shows a
  confirmation dialog. `loomtrak` itself never overwrites silently.

---

## 11. Command line quick reference

```text
loomtrak [OPTIONS] [FILE.xm|FILE.mod|FILE.loomtrak]   Open GUI (with module/project)
loomtrak render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]
loomtrak info <FILE>                                  Print module metadata
loomtrak export-mod <FILE> [-o OUT.mod]               Export 4-channel MOD
loomtrak demo [OUT.xm]                                Write built-in demo song
loomtrak help | --help                                Show CLI help
loomtrak version                                      Show version
```

GUI options: `--screenshot FILE.ppm`, `--screen pattern|instrument|sample|orders|arranger|jam|help|tutorial`,
`--dialog open|save|project|export|import|message|confirm|prompt|fxassist|lanepicker|info`,
`--mute-audio`, `--scale 1|2`.

---

## Workflow recipes

### A. Make your first edit in 60 seconds

1. Launch LoomTrak (demo loads), press `F5` to hear it, `F8` to stop.
2. Press `F2` to open Pattern. Ensure status shows **EDIT** (`Space`).
3. Move to an empty row with arrows, press `Z` to write a C-4 note.
4. Press `Enter` on that cell to open FX Assist, pick `4 Vibrato`, click
   **Classic**, press `Enter` to insert.
5. Press `F5`. If you don't like it, `Ctrl+Z` undoes the effect.

### B. Repeat a part and change one channel (Arranger)

1. Press `Ctrl+Shift+M` to open Matrix. Existing orders show `Pxx` in every
   channel (Primary).
2. Click a cell for another channel in a later slot, choose a source pattern
   (e.g., `P02`) in the Lane Source picker.
3. Click another cell and press `O` to mute that channel for a breakdown.
4. Press `F5` to hear the mixed arrangement.
5. Select the slot and press `U` (**To Pat**) to bake it into a new unique
   pattern for detailed editing in Pattern.
6. Save non-destructively with `Ctrl+Shift+S` (`.loomtrak`), or save XM with
   `F10` (lanes flatten).

### C. Give a pattern a quick variation

1. In Orders (`F12`), select the order you want to vary and press `New` (or
   use Arranger **To Pat**).
2. In Pattern, `Ctrl+E` interpolates volume/effect columns between two rows.
3. Select a block with `Shift+Arrows`, press `Ctrl+Shift+Up/Down` to transpose
   it, or `Ctrl+C`/`Ctrl+V` to repeat it.
4. `Ctrl+Z` reverts any step you dislike.

### D. Program an effect column fast with FX Assist

1. Put the cursor on a row and press `Enter`.
2. Choose `0 Arpeggio`, click **Major** preset, press `Shift+Enter`: the effect
   is inserted and the picker moves to the next row keeping your settings.
3. Repeat `Shift+Enter` down the column, changing presets or sliders as needed.
4. Press `Esc` when done; `Ctrl+Z` steps back through every insert.

### E. Jam a layered arrangement and snap to scale

1. Press `Ctrl+J` (while the song is stopped or playing).
2. Pick a root and scale, enable `LOCK`, and press piano keys to audition
   notes snapped to key.
3. Click a clip to queue it for the next pattern boundary, or Shift+click to
   launch immediately.
4. Use the sidebar Mixer `M`/`S` buttons to audition channels, and wheel to
   page banks.

### F. Export while watching progress

1. Press `F11` (or Orders → `Exp WAV`), choose a filename, press Enter.
2. Watch the **EXPORTING WAV** dialog: segmented bar, rendered/estimated
   seconds. For loops past the estimate it switches to extended render.
3. Press `CANCEL EXPORT` (or `Esc`) if needed; an existing output file remains
   untouched and temporary files are cleaned up.

---

## Keyboard reference (most used)

| Key | Action |
|---|---|
| `F1` | Help / key reference |
| `F2`/`F3`/`F4` | Pattern / Instrument / Sample |
| `F5`/`F6`/`F7`/`F8` | Play song / Play pattern / Play from cursor / Stop |
| `P` / `Pause` | Pause/resume playback |
| `F9`/`F10`/`F11` | Open / Save XM / Export WAV |
| `F12` | Orders & song settings |
| `Ctrl+T` | Guided tutorial (LoomTrak Academy) |
| `Ctrl+J` | Live Jam |
| `Ctrl+Shift+M` | Song Arranger / Matrix |
| `Ctrl+Shift+S` | Save native `.loomtrak` project |
| `Ctrl+M` | Export ProTracker MOD |
| `Ctrl+I` | Import WAV sample |
| `Ctrl+O`/`Ctrl+S`/`Ctrl+N` | Open / Quick save / New |
| `Ctrl+Z`/`Ctrl+Y` | Undo / Redo |
| `Ctrl+F` | Toggle playback follow |
| `I` | Song Info |
| `Esc` | Cancel / stop / back to Pattern |

For the complete effect table, ProTracker MOD loader/exporter details, limits,
and architecture, see the [README](../README.md) and the in-app `F1` Help.
