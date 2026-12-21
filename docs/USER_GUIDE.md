# LoomTrak User Guide

Welcome to **LoomTrak**, a dual-engine retro tracker for FastTracker II XM and
ProTracker MOD modules. This guide teaches the workflow from first launch to
arranging and exporting a song.

There are four ways to learn:

- **Contextual visual help:** press **`F1`** (or the top-bar **`? HELP`**
  button) on any screen, or click **`?`** in any dialog / press **`F1`** while
  a dialog is open. The overlay explains every region of what is in front of
  you with an annotated map and numbered guide.
- **In the app:** press **`Ctrl+T`** for the 10-lesson **LoomTrak Academy**
  guided tour (Left/Right move between lessons; the **OPEN …** button jumps
  straight to the editor being described). The **`MANUAL`** tab has the
  compact full-screen key reference.
- **In this guide:** read the chapters below or jump to the
  [workflow recipes](#workflow-recipes).
- **Deep reference:** see the [Reference](REFERENCE.md) for complete controls,
  effects, MOD format/export details and CLI options; build and install steps
  are in [Building & CLI](BUILDING_AND_CLI.md#quick-start).
- **MIDI & Launchkey:** see the dedicated
  [MIDI Keyboard & Launchkey Mini MK3 guide](MIDI_AND_LAUNCHKEY.md) for every
  message, pad LED color, knob mapping and troubleshooting step.

---

## 1. First launch

```bash
cargo build --release
./target/release/loomtrak                 # opens with the Neon Circuit demo
./target/release/loomtrak song.xm         # open an XM
./target/release/loomtrak song.mod        # open a ProTracker MOD
./target/release/loomtrak song.s3m        # open a Scream Tracker 3 module (converted)
./target/release/loomtrak song.it         # open an Impulse Tracker module (converted)
./target/release/loomtrak song.loomtrak   # open a native project
```

The default window opens at 1920×1080 from a 960×540 logical VGA-style canvas
and is freely resizable (16:9 content scales with aspect-fit letterboxing).
On Linux ARM64 (e.g. Raspberry Pi OS) it defaults to the 960×540 window to keep
software scaling light (`--scale 2` for FullHD). Use `--scale 1` on any small
display. If no audio device is available, playback and VU meters continue in
silent clock mode.
On X11 the window icon (a cyan L, yellow waveform and magenta playhead) is set
automatically. To get a desktop-menu/dock launcher—and an icon under Wayland,
where compositors read it from the installed entry—install
`assets/loomtrak.desktop` and `assets/icons/` as shown in the README.

The built-in eight-channel demo song starts stopped, with all eight lanes
populated in the initial pattern view. Press **`F5`** to play it, **`P`** to
pause/resume, and **`F8`** to stop.

---

## 2. The screen at a glance

- **Top bar:** LoomTrak logo, engine badge (`XM-LIN` / `PT-AMI`), song name
  (click it or press `I` for Song Info), transport buttons **PLAY**, **PTN**,
  **STOP**, **PAUSE/RESUME**, **REC**, transport state, **`RESCAN`** (reconnect
  MIDI inputs), **`PAT WAV`** (export the current pattern as WAV once) and the
  **`? HELP F1`** button (opens contextual visual help for the current screen).
- **Deck (top strip):**
  - *Instrument panel*: selected instrument/sample, volume/finetune/panning,
    fadeout/vibrato summary and sample waveform preview.
  - *Module panel*: order/pattern, row/speed/BPM, channels/global volume,
    engine mode, elapsed time and oscilloscope.
  - *Order list*: compact song order overview (click an order to jump).
  - *Channels panel*: 10 VU/note meters per page; click a row to mute,
    Shift+click to solo, wheel to page.
- **Tabs:** `F2 PATTERN`, `F3 INST`, `F4 SAMPLE`, `F12 ORDERS`, `MATRIX`
  (Song Arranger), `JAM` (Live Jam), `MANUAL` (full key reference). The guided
  tour is available from `Ctrl+T` and listed on the MANUAL screen.
- **Main editor (left, 686 px logical):** the active screen.
- **Persistent right sidebar:**
  - **INSTRUMENTS** — scrollable list of all 128 instrument slots (`01`–`80`
    hex) with each instrument's name (or its first sample name when unnamed)
    and non-empty sample count. The active instrument is highlighted and marked
    `>`; click a row or use the wheel to select it, drag the scrollbar or click
    its track to browse. Unused slots show `--`. This is also the fastest way to
    read instrument-name messages and credits embedded in XM/MOD modules (MOD
    sample names appear as instrument names too). Order navigation lives in the
    deck **ORDER** list and the full `F12 ORDERS` screen.
  - **AUDIO strip** — compact always-visible monitor between Instruments and
    Mixer: smoothed DSP load bar/percent, held pre-limiter peak (`-inf`/whole
    dB, slowly released and refreshed 8×/sec so digits stay calm), `L`
    limiter-hit count and `C` hard-clip count. Click anywhere on it to open
    **Audio Monitor & Limiter**.
  - **MIXER** — 10 channels per page: channel, note, instrument, numeric
    volume + draggable fader (0–200%; click the number to reset 100%), VU,
    **M** (always mutes) and **S** (always solos). The bottom **MSTR** strip
    controls master output (0–200%) with **−**/**+** or dragging; click its
    percentage to reset 100%. Wheel pages banks.
  - **INSPECTOR** — engine/playback state, screen context, current cell,
    selection/clipboard, loop/envelope/lane details, quick tips and always-visible
    **UNDO**/**REDO** buttons showing history counts.
- **Status bar (bottom, full width):** contextual hints, recent status
  messages and right-side cursor/engine information.

**Scrollbars:** every list scrollbar (file browser, Orders list, sidebar
instrument list, deck order list, Pattern rows, Lane picker) supports clicking
the track to jump, dragging the thumb, and the mouse wheel over the list.
Pattern/Arranger channel bars additionally have `<`/`>` arrow buttons.

### Contextual help (`F1`, `?` buttons and `MANUAL`)

LoomTrak's help is modelled on Bitwig's contextual popups: it explains the
screen or dialog you are looking at instead of dumping a generic key list.

- **Open:** press **`F1`** on any screen, click the top-bar **`? HELP F1`**
  button, or press **`F1`** / click the **`?`** button in the top-right of any
  dialog. Every dialog has this **`?`** button; the help overlay preserves the
  dialog and its unsaved input underneath.
- **What you see:** the left side is an annotated **SCREEN MAP** of the current
  screen/device with numbered pins, plus a **KEY SHORTCUTS** list. The right
  side gives a short summary and a numbered plain-language legend matching each
  pin. Current topic and position (`TOPIC 03/09`) appear in the header.
- **Browse:** use **`< PREV`** / **`NEXT >`**, `Left`/`Right` (also
  `Up`/`Down`/`PgUp`/`PgDn`) or the mouse wheel to cycle all 8 screen topics
  (and the current dialog topic when help was opened over a dialog).
- **Close:** `Esc` or `F1` closes the overlay and returns to the exact screen
  or dialog state underneath. Piano/MIDI notes and Launchkey shortcuts are
  ignored while help is open.
- **Full manual / tour:** on a screen (not over a dialog) the footer also has
  **`MANUAL`** (opens the full-screen cheat sheet on the `MANUAL` tab) and
  **`TOUR`** (opens LoomTrak Academy).
- **Coverage:** Pattern, Instrument, Sample, Orders, Live Jam, Song Arranger,
  MANUAL, Tutorial, all file open/save/project/WAV/MOD/import dialogs, FX Assist,
  Pattern Tools, Sound Lab, WAV export progress, Lane Source picker, Song Info,
  Audio Monitor & Limiter, Confirm, Prompt and Message dialogs.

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

When playback follow is on, the Pattern screen keeps the playing row centered
and scrolls the pattern stream continuously in small pixel steps between rows.
Rows from the previous and next order/pattern appear dimmed above and below the
current pattern, so looping songs and repeated patterns rotate seamlessly
through the center playhead instead of jumping at pattern boundaries. A soft
translucent red playhead band stays centered while rows pass through it; row
numbers blend toward yellow and every cell column (note, instrument, volume and
effect) warms strongly toward pale golden-cream light as it overlaps the band,
while rows outside the band are dimmed 20% during playback so the active row
stands out clearly. Stopping restores full-brightness editing text, and the
highlight follows the grid smoothly without bouncing at row switches. Pausing
snaps the centered view to the exact paused row; when paused or stopped the row
number in the first column is highlighted yellow (the paused playhead row, or
the cursor row when stopped). Clicking an order or scrolling rows pauses follow;
press `Ctrl+F` to re-enable it.

---

## 4. Pattern editor basics (`F2`)

### Entering notes

- **`Space`** toggles **EDIT** mode (step entry / pattern editing) and **JAZZ**
  mode (keys audition only). LoomTrak starts in **JAZZ** with **REC** off, so
  MIDI and piano keys only audition until you explicitly enable EDIT or REC.
- **EDIT vs REC — two distinct modes:**
  - **EDIT ON** (amber border, toolbar `EDIT ON`, status `EDIT`): when playback
    is stopped/paused, piano/MIDI keys step-enter at the cursor and advance by
    the edit step. **While playback is running, EDIT alone only auditions** —
    it never writes at the cursor during playback.
  - **REC ON** (red border, top-bar/toolbar `REC`, status `REC`): live recording.
    While playing, MIDI/keyboard notes are written at the **playing row** on the
    selected channel (regardless of cursor column). When stopped, REC waits for
    playback; if EDIT is also on, stop-step entry still works.
  - If EDIT is on during playback but REC is off, trying to play keys shows
    “Playback: keys audition only - press REC to record live”. Press Space or
    the toolbar `EDIT` button to leave EDIT; press `Ctrl+R`, `REC`, or the
    Launchkey Record button to arm live recording.
- Piano rows:
  - lower octave: `Z S X D C V G B H N J M`
  - upper octave: `Q 2 W 3 E R 5 T 6 Y 7 U`
- Number row keys plus `2`, `3`, `5`, `6`, `7` are the upper-row sharps.
- `1` or `` ` `` writes **OFF** (note off). `Backspace` also writes note off.
- `[` / `]` (or `-` / `=`) change octave; the current octave is shown in the
  status bar. Notes beyond the 96-note XM range are skipped.
- In EDIT mode while stopped, note entry writes the current instrument number
  and advances by the current **edit step** (see below; default 1 row). While
  playing, use REC to record at the playhead instead.

### Edit step (Renoise-style note spacing)

- **`Ctrl+1`–`Ctrl+9`** set the edit step directly to 1–9 rows; **`Ctrl+0`**
  sets it to 0 (the cursor stays on the same row, handy for overdubbing).
- **`Ctrl+-`** / **`Ctrl+=`** decrease/increase the edit step (range 0–64).
- The status bar shows `STEPn`, and every note or note-off entry – from the
  computer keyboard or MIDI – advances the cursor by that many rows.
- Example: press `Ctrl+4` and enter notes to place them every 4th row; press
  `Ctrl+0` to stack/overwrite the same row, then `Ctrl+1` to return to single
  stepping. FX Assist `Shift+Enter` also advances by the edit step (at least
  one row).

### Live recording while playing (`REC`)

- Click the top-bar **`REC`** button or press **`Ctrl+R`** to arm live
  recording (the Pattern grid gets a red border and the status bar shows
  `REC`). REC stays armed until toggled off.
- Start playback with `F5` (song), `F6` (pattern loop) or `F7` (from cursor)
  and play notes on a MIDI keyboard or the computer piano keys. Each note is
  written on the selected channel (`Tab` / cursor channel) at the currently
  playing pattern and row, using the selected instrument. Recording is row
  quantized, works even when the edit cursor is in another column, and does
  not move the edit cursor.
- When a recorded key is released, LoomTrak writes `OFF` at the release row if
  it is later than the note-on row and that cell is still empty. With the MIDI
  sustain pedal (CC64) held, the note-off is delayed until the pedal is
  released.
- Live recording only happens while playback is running on the Pattern screen;
  stopping playback clears held-note state, and every recorded note or note-off
  is undoable with `Ctrl+Z`. With REC off (or playback stopped), step editing
  works exactly as before.

### Pattern toolbar

The clickable strip directly under the pattern rows exposes the main editing
modes without remembering every shortcut:

```
[TOOLS] STEP [-] 1 [+] [WRAP] [REC] [CP:ALL] [CHORD] [MAJOR] SEL 4x2
```

- **`TOOLS`** opens Pattern Tools (`Ctrl+P`).
- **`EDIT ON/OFF`** toggles step-edit mode (`Space`); amber means EDIT, red means REC.
- **`STEP -/+`** decreases/increases the edit step.
- **`WRAP`** toggles advancing into the next order/pattern at the row boundary
  (`Ctrl+W`).
- **`REC`** toggles live recording (`Ctrl+R`).
- **`CP:`** cycles the copy scope (`Ctrl+Shift+F`).
- **`CHORD`** toggles chord mode (`Ctrl+H`); the adjacent button cycles the
  chord type (`Ctrl+Shift+H`).
- **`SEL`** shows the current selection size (or `SEL --`).

### Pattern Tools (`Ctrl+P`)

Select a block with `Shift+Arrows` or by dragging the mouse across cells (Pattern Tools operate on the selection),
then press **`Ctrl+P`** or click **`TOOLS`**. Choose a tool with `Up`/`Down`
(or click it), switch controls with `Tab`, adjust with `Left`/`Right` (or the
`-`/`+` buttons), and press `Enter` to apply. `Esc` closes. Every apply is a
single undo step.

| Tool | What it does |
|---|---|
| **FILL DOWN** | Treats the selected rows as a tile and repeats it downward through `End row` (default: pattern end). |
| **REVERSE** | Reverses the selected rows vertically in each selected channel. |
| **FADE OUT** | Writes a linear set-volume fade from the top cell's volume (or 64) down to 0 across the selection. |
| **FADE IN** | Writes a linear set-volume fade from 0 up to the bottom cell's volume (or 64). |
| **ECHO** | Repeats selected non-empty cells after the selection with `Offset` rows (default: selection height), `Copies` (default 3) and `Decay` (default 50%) applied to set-volume each repeat. |
| **LOG INTERP** | Logarithmic volume interpolation between matching set-volume endpoints (same rules as `Ctrl+E`, effects interpolate linearly). |

Tools need a block selection; applying without one shows an inline message in
the dialog and keeps it open.

### Pattern wrap (`Ctrl+W` / `WRAP`)

When note or note-off entry with the edit step reaches past the last row:

- **WRAP off** (default) — the cursor returns to row 0 of the current pattern.
- **WRAP on** — the cursor continues into the next order/pattern at the exact
  row offset (including multi-row edit steps). At the last order it wraps within
  the current pattern.

### Chord mode (`Ctrl+H` / `CHORD`)

XM channels are monophonic, so chord mode spreads a chord across the current
channel and the following channels. Enable **`CHORD`** (`Ctrl+H`) and cycle the
type with **`Ctrl+Shift+H`** or the type button:

`MAJOR`, `MINOR`, `DIM`, `SUS4`, `SUS2`, `MIN7`, `MAJ7`, `OCTAVE`.

- Piano-key and MIDI step entry writes the root on the cursor channel and the
  remaining intervals on the next channels (notes outside C-0..B-7 are skipped;
  entry stops at the last module channel).
- Note-off entry (`1` / `` ` `` / `Backspace`) writes `OFF` across the same
  chord channels.
- Live recording writes chords across channels too and writes `OFF` on all of
  those channels when the key is released (respecting sustain).
- Chord writes are a single undo step and do not disturb volume/effect columns.

### Novation Launchkey Mini

LoomTrak auto-detects Launchkey Mini MK3 ports (names containing
`Launchkey`/`LAUNCHKEY`) and configures the DAW port for DAW mode with Session
pads and Pan pot mode. The status bar shows `Launchkey ready`.

!!! info "Full MIDI & Launchkey reference"
    See [MIDI Keyboard & Launchkey Mini MK3](MIDI_AND_LAUNCHKEY.md) for all
    supported MIDI messages, recording/sustain rules, pad layouts, LED color
    tables, knob formulas, Shift modifiers and troubleshooting.

| Launchkey control | LoomTrak action |
|---|---|
| **Play** | Start from the cursor order/row; while playing, press again to stop. While paused it resumes. |
| **Shift + Play** | Loop the current pattern (`F6`). |
| **Record** | Arm live recording; if stopped, also starts the pattern loop. Press again to disarm (playback continues). |
| **Shift** | Modifies Play and Shift+Arp/Fixed Chord buttons. |
| **>` Scene Launch** | Loop the current pattern; on the Jam screen launches the selected clip. |
| **Stop/Solo/Mute** | Cycles the bottom pad row: `CLIPS` → `STOP` → `SOLO` → `MUTE` → `CLIPS`. |
| **Shift + Arp** (Track left) | Previous channel. |
| **Shift + Fixed Chord** (Track right) | Next channel. |
| **Arp / Fixed Chord / Transpose / Octave** | Hardware-side functions: their generated/transposed notes arrive as normal MIDI notes, so preview, step entry and live recording work. |

Pad LED feedback (Session layout, static colors):

- **Top row:** blue = channel unmuted, yellow = muted (channels beyond the
  song's channel count stay off). Mute state updates from both the keyboard and
  the pads.
- **Bottom row:**
  - `CLIPS`: orange = selected order, green = playing Jam clip, yellow = queued
    Jam clip, cyan = existing order, off = no order.
  - `STOP`: red for existing channels.
  - `SOLO`: blue on soloed channels, off otherwise.
  - `MUTE`: yellow on muted channels, blue on unmuted channels.
- **Drum layout:** idle pads are blue, orange while EDIT is on, red while REC is
  armed, and held pads light green. Custom layouts leave the device LEDs alone.
- LEDs are refreshed automatically as mute/solo/order/playback/pad-layout state
  changes.

Pads (Session layout, default):

- **Top row (8 pads)** — toggle **mute** on channels 1–8.
- **Bottom row (8 pads)** — depends on the Stop/Solo/Mute mode:
  - `CLIPS`: launch/queue Jam clips on the current Jam page (orders page*40 + 1–8).
  - `STOP`: immediately stop the sounding voice on that channel.
  - `SOLO`: toggle solo on that channel.
  - `MUTE`: toggle mute on that channel.
- To play drums/notes with the pads, hold **Shift + Drum pad** on the
  Launchkey to switch it to Drum layout (pads send notes 36–51 on channel 10).
  LoomTrak tracks the reported pad layout; Drum and Custom pads play and record
  as normal MIDI notes.

Knobs (CC 21–28; absolute 0–127):

| Knob | Controls | Range |
|---|---|---|
| 1 | **Tempo** (live BPM) | 40–240 BPM |
| 2 | **Swing** (live row-pair swing; 50 = straight) | 20–80% |
| 3 | **Speed** (ticks per row, live) | 1–31 |
| 4 | **Global volume** (XM song global; `Shift` = **Master volume**) | 0–64 (`Shift`: 0–200%) |
| 5 | **Edit step** | 0–64 rows |
| 6 | **Instrument** | 1–128 |
| 7 | **Channel** (pattern cursor channel; `Shift` = selected channel's **mixer volume**) | 1–channels (`Shift`: 0–200%) |
| 8 | **Order** (selected pattern order) | all orders |

Each knob movement shows its value in the status bar. Swing and global volume
are live performance values; Tempo and Speed also update the song header.
Hold Launchkey **Shift** while turning knob 4 to set Master volume, or knob 7
to set the selected channel's mixer fader without changing channels. On-screen,
the sidebar Mixer provides the same faders and a MSTR strip. Standalone Play
Start/Stop real-time messages (firmware 1.2+) are handled too.

### Moving and editing

| Key | Action |
|---|---|
| Arrows | Move cursor/cell; Left/Right walks note → instrument → volume → effect digits |
| `Tab` / `Shift+Tab` | Next / previous channel (wraps) |
| `PgUp` / `PgDn` | Jump 16 rows |
| `Home` / `End` | First / last row |
| `Insert` | Insert a blank row at the cursor in the current channel, shifting rows below down (EDIT mode) |
| `Delete` | Clear cell, or the selected block if a selection exists |
| `Shift+Delete` | Delete the cursor row in the current channel, shifting rows below up (EDIT mode) |
| `Ctrl+1`–`Ctrl+9` / `Ctrl+0` | Set edit step 1–9 / 0 rows |
| `Ctrl+-` / `Ctrl+=` | Decrease / increase edit step (0–64) |
| `Ctrl+R` or top-bar `REC` | Arm / disarm live recording while playing (red border) |
| `Space` or toolbar `EDIT` | Toggle EDIT (amber border, stopped step entry) / JAZZ (audition) |
| `Ctrl+P` or `TOOLS` button | Open Pattern Tools (fill, reverse, fade, echo, log interp) |
| `Ctrl+W` or `WRAP` button | Toggle pattern wrap into next order/pattern |
| `Ctrl+H` / `Ctrl+Shift+H` | Toggle chord mode / cycle chord type |
| `Ctrl+Shift+C` / `Ctrl+Shift+X` / `Ctrl+Shift+V` | Copy / cut / paste the whole current track |
| `Ctrl+Shift+F` | Cycle copy scope: `ALL` → `NOTE+INS` → `NOTE` |
| Hex `0-9 A-F` | Edit instrument, volume-range digits, effect parameter digits |
| Effect letters (`0-9 A-H K L P R T X`) | Write effect command in the effect column |
| `Space` | Toggle EDIT/JAZZ |

In the volume column, `0`–`4` followed by a hex digit sets volume `00`–`40`.
Command letters are also accepted there: `D/U` volume slide, `F/G` fine volume
slide, `S/W` vibrato speed/depth, `P` panning, `L/R` pan slide, `T` tone
portamento, `V` set volume.

### Channel scrollbar

The pattern shows 8 channels × 35 rows (odd-numbered lanes such as CH01/CH03
use a darker background than even-numbered lanes CH02/CH04, so columns are
easier to follow; every fourth row has a subtle full-row background band, with
row 0/16 bar rows slightly stronger, matching the highlighted row numbers), a
clickable toolbar strip, then a horizontal channel bar:

```
< CH 01-08/16 [========thumb========] >
```

- Click `<` / `>` to step one channel.
- Click the track to jump to that area.
- Drag the thumb.
- Swipe horizontally (trackpad/wheel) over the pattern grid.
- Scrolling moves the cursor into the visible window. `Tab` and `Shift+Tab`
  still cycle every channel.

### Blocks, copy/paste, transpose and undo

- **Mouse drag** — press the left button on a pattern cell and drag across
  rows/channels to select a rectangular block; release to keep it (a single
  click just moves the cursor). Dragging up/left works too, `Shift+click`
  extends from the current anchor, and dragging above/below the grid
  auto-scrolls while extending the block to the edge row. Click a **channel
  header** (`CH01`…) to select that channel's whole track (Shift+click still
  toggles mute). The status bar confirms the block/track size and the selection
  is ready for `Ctrl+C`/`Ctrl+X`, Delete or Pattern Tools.
- **`Shift+Arrows`**, **`Shift+PgUp/PgDn`**, **`Shift+Home/End`** extend a
  rectangular selection; **`Shift+Left/Right`** extend by channels.
- **`Ctrl+C` / `Ctrl+X` / `Ctrl+V`** copy / cut / paste whole cells (note,
  instrument, volume, effect + parameter). Paste anchors at the cursor cell and
  clips to pattern bounds.
- **`Ctrl+Shift+C` / `Ctrl+Shift+X` / `Ctrl+Shift+V`** copy / cut / paste the
  **whole current track** (all rows of the current channel). Whole-track paste
  anchors at row 0 of the destination channel and clips to pattern bounds.
- **`Ctrl+Shift+F`** cycles the **copy scope** (also shown as `CP:...` in the
  status bar and Inspector):
  - `ALL` — note, instrument, volume, effect + parameter (default);
  - `NOTE+INS` — note and instrument only; target volume/effect are preserved;
  - `NOTE` — note column only; target instrument/volume/effect are preserved.
  The scope is captured when copying and applies to both block and whole-track
  copy/cut/paste. Cut clears only the fields in scope (e.g. `NOTE` cut clears
  the note while leaving the track's instrument/volume/fx intact).
- **`Ctrl+A`** selects the entire pattern.
- **`Ctrl+E`** interpolates set-volume cells or matching effect parameters
  across the first and last selected rows (needs at least two rows).
- **`Ctrl+Shift+Up/Down`** transposes selected notes ±1 semitone;
  **`Ctrl+Shift+PgUp/PgDn`** transposes ±12. With no selection, the whole
  pattern is transposed; notes are clamped to the valid range.
- **Global undo/redo** — **`Ctrl+Z`** / **`Ctrl+Y`** (or **`Ctrl+Shift+Z`** to redo) and the **UNDO**/**REDO** buttons in the sidebar Inspector (also on the Pattern toolbar) undo/redo every edit: pattern cells, blocks, tools, live recording, envelopes, sample map, numeric fields, sample operations (normalize/reverse/crop/fade/loop), sample add/delete/duplicate/import/move, instrument new/duplicate, Sound Lab Add/Replace, Starter Kit, orders, arranger lanes/To Pat, song settings, renames and engine toggle. One mouse drag, sample-map paint drag or numeric-field typing session is a single undo step, and the status shows what changed (e.g. `Undo: reverse sample`, `Redo: map all notes`).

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

- 128 instrument slots (displayed in hex `01`–`80`); `Ctrl+Up/Down`, the
  `<` / `>` buttons, or clicking/wheeling the sidebar **INSTRUMENTS** list
  change instrument. `Rename` sets the instrument name. The sidebar list shows
  instrument names (falling back to the first sample name) and sample counts.
- **Preview:** with no numeric field active, play the piano keys
  (`Z S X D C V G B H N J M` / `Q 2 W 3 E R 5 T 6 Y 7 U`, octave with `[`/`]`)
  to audition the selected instrument. Volume/panning envelopes and
  auto-vibrato apply to the preview; fade-out runs after key-off during
  playback. In `F4` the keys preview the selected sample directly.
- **Live sample preview (bottom panel):** `F3`'s **SAMPLE PREVIEW** shows the
  selected sample with a shaded loop region, subtle grid, two-tone waveform,
  frame/time/loop readout and a **moving playhead** while it sounds. Click
  **PLAY [Space]** (or the waveform itself) or press `Space` to start/stop
  auditioning the selected sample at C-4; the button switches to **STOP** while
  playing and shows live frame/percentage. Looped samples wrap/bounce the
  playhead inside the loop range. Piano-key/MIDI previews also move the
  playhead when they sound the displayed sample.
- **MIDI keyboard:** all available MIDI input ports are scanned and opened at
  startup. If you connect a keyboard later, click **`RESCAN`** in the top bar or
  press **`Ctrl+Shift+R`** to close and reopen all ports (Launchkey DAW mode is
  re-applied automatically; use `--no-midi` to disable MIDI). Play
  notes to audition the selected instrument/sample. With
  Pattern EDIT on, the cursor in the note column, and playback stopped/paused,
  MIDI notes are step-recorded and advance by the edit step. During playback
  only **REC** (`Ctrl+R`) writes notes (live at the playing row);
  EDIT without REC just auditions. The sustain pedal (CC64) holds released notes
  and delays live note-offs.
- **Envelopes:** `VOL` / `PAN` select the envelope; click the graph to add a
  point (envelope switches on), drag points to move them, and `Delete` or
  right-click removes a point (two points minimum). `ON`, `SUS`, `LOOP` toggle flags.
  With no field selected, `Shift+V`/`Shift+P` select the envelope and
  `Shift+E`/`Shift+S`/`Shift+L` toggle On/Sustain/Loop.
  Numeric fields edit sustain/loop points, fadeout, vibrato type/sweep/depth/
  rate.
- **Sample map:** 8 octave rows × 12 semitone columns of framed cells; each cell
  shows the sample slot in hex for that note (yellow digits and a brighter frame
  mark the selected sample, a subtle blue frame marks other mapped notes, and
  unmapped cells stay dim). Click a cell to cycle `00 → 01 → …`, press and drag
  across cells to **paint** the currently selected sample, or click **`MAP ALL`** to assign all
  96 notes to the selected sample in one step. Adding a first sample to an empty
  instrument maps all notes automatically; adding a second/later sample keeps
  the existing map and reminds you to assign notes (F3 piano/MIDI keys follow
  this map; F4 previews the selected sample directly).
- **Sample list:** up to 16 samples per instrument; `Import WAV`, `New`,
  `Delete`, `Name`. The bottom workflow row adds **`New Ins`** (selects the
  first empty instrument slot ready for a sample), **`Dup Ins`** (duplicates the
  current instrument to a free slot), **`Dup Smp`** (duplicates the selected
  sample) and **`To New Ins`** (moves the selected sample into a new instrument,
  mapped to all notes). Fields edit volume, finetune, panning, relative note,
  loop start/length, loop type and 8/16-bit storage.
- **Starter Kit:** click **`Starter Kit`** in the Instrument (or Sample) screen
  header to load 28 procedurally synthesized instruments into slots 01–28:
  - *Drums (01–12):* Kick Tight, Kick Deep, Snare, Clap, Rimshot, Closed Hat,
    Open Hat, Ride, Crash, Tom Low, Tom Mid, Tom High
  - *Bass (13–16):* Sub Bass, Saw Bass, Square Bass, Acid Bass
  - *Leads (17–20):* Pulse Lead, Saw Lead, Square Lead, Chip Lead
  - *Pads/keys (21–25):* Warm Pad, String Pad, Organ, Bell, Pluck
  - *FX (26–28):* Riser, Downlifter, Impact

  On a fresh module it loads immediately; if any instrument already has samples
  or a name, a confirmation asks before replacing slots 01–28 (patterns, orders
  and instruments beyond 28 are kept). All sounds are generated in code — no
  external audio assets. From a terminal, `loomtrak samplepack DIR` exports the
  same kit as mono WAV files plus a loadable `starter.xm`.
- **Sound Lab (`Ctrl+Shift+D` or the `Sound Lab` header button):** an offline
  sample designer with 33 presets across four categories, picked with the
  **SYNTH / DRUM / FX / CHIP** tabs above the list (or `PgUp`/`PgDn`):
  - *Synth:* Sub Sine, Saw Bass, Pulse Lead, Chip Square, Synth Pluck, Soft Bell
  - *Drum:* Kick, Snare, Clap, Hat, Tom
  - *FX:* Riser, Downlifter, Noise Sweep, Laser
  - *Chip:* NES Pulse Lead 25%, NES Thin Pulse 12.5%, NES Triangle Bass, NES
    Noise Hat, NES Noise Snare, NES Metal Snare, 8-bit Kick, Laser Zap, Chip Arp
    Major, Chip Arp Minor, SID PWM Lead, SID Filter Bass, SID Saw Brass, SID
    Saw+Tri Lead, SID Noise Snare, GB Wave Bass, Wavetable Bell, Wave Morph Organ

  Use `Up`/`Down` (or click) to choose a preset, `Tab` to switch controls,
  `Left`/`Right` (or the `-`/`+` buttons; hold `Shift` for 5× steps) to edit,
  `Space` (or any MIDI keyboard / Launchkey note) to preview the generated
  sound through the engine, `R` to reseed noise, `Enter` to add the sample to
  the selected instrument, and `Shift+Enter` to replace the selected sample.
  MIDI note-off stops the preview (falling back to an earlier held note if
  any); `Esc` closes and stops preview.
  The dialog shows a live waveform preview, frames/loop mode, target instrument
  and inline errors (e.g. instrument full at 16 samples, or replacing an empty
  slot). The target line spells out both actions before you commit — e.g.
  `Add: S03 I01 "Kick" (2/16)   Repl: S02 "Pulse Lead"` — and the footer buttons
  read `ADD TO I01 [Enter]` and `REPLACE S02 [Shift+Enter]` so appending to the
  instrument is never confused with overwriting a sample.

  Parameters per model:
  - *Synth:* Waveform (Sine/Triangle/Saw/Square/Pulse), Loop ON (short looped
    waveform) or OFF (one-shot), Harmonics (1–16), Pulse Width (5–95%),
    Sub Mix, and for one-shots: Pitch Start/End (±24 semitones), Pitch Time,
    Attack, Decay, Length.
  - *Drum:* Pitch Start/End (Hz), Pitch Decay, Length, Body Decay, Noise Mix,
    Noise Decay, Noise Tone, Click, Seed.
  - *FX:* Duration, Start Hz, End Hz, Tone Mix, Noise Filter, Seed.
  - *Chip:* authentic 8-bit voices rendered as samples, with parameters on
    **TONE / ENV / FILTER / MOD** page tabs (click a tab or just keep pressing
    `Tab` — the page flips as you go; only the controls that apply to the chosen
    chip and waveform are shown):
    - **NES 2A03** — pulse with the hardware 12.5/25/50/75% duty sequences, the
      32-step 4-bit stepped triangle (no volume control, just like the real
      chip), and LFSR noise in long (32767-step) or short 93-step "metallic"
      mode at the NTSC noise period rates (`Noise Rate` $0–$F). Volume 1–15,
      hardware-style Decay (one 4-bit step every n/240 s) down to a Sustain
      level, and a 4-bit Volume toggle for stepped or smooth fades.
    - **C64 SID** — pulse with Pulse Width and a PWM sweep (Depth/Rate), saw,
      triangle, 23-bit LFSR noise and the AND-combined SAW+TRI, PULSE+TRI and
      PULSE+SAW waveforms; SID-table Attack/Decay/Sustain/Release; a resonant
      LOW/BAND/HIGH-PASS filter whose cutoff sweeps from Cutoff to Cutoff End.
    - **WAVETABLE** (Game Boy / Namco style) — 32-step 4-bit tables (SINE,
      TRIANGLE, SAW, SQUARE, PULSE 25%, BELL, ORGAN, BASS) with optional
      morphing to a second table (one-shots morph once, loops ping-pong).
    - **MOD page** for every chip — baked Arpeggio (0-4-7 major, 0-3-7 minor,
      octave, fifth, sus, dim, 7th…) at 1–12 frames per step, Pitch Sweep
      (±48 semitones gliding onto the note — kicks and lasers) and Vibrato.

    Chip samples play **in tune at C-4** (they render at 33452 Hz with relative
    note +24 and a small finetune shown as `FT` under the controls), and
    sustained sounds loop on exact waveform/modulation cycles so held notes
    never click. The waveform view marks the loop and adds a 2-cycle zoom.

  Generated samples are ordinary mono XM samples; Add appends as the next
  sample slot (auto-mapping all notes when it becomes sample `00` of an empty
  instrument), while Replace overwrites the selected sample index. When Add
  creates a later sample (`01`+), the status reminds you to map notes via
  **SAMPLE MAP** or **MAP ALL**. Sample operations and Sound Lab Add/Replace are
  undoable with the global undo/redo history.
- The bottom **SAMPLE PREVIEW** panel is a live audition view: **PLAY [Space]** or clicking the waveform starts/stops the selected sample, the loop region is shaded, and a moving playhead shows the position with a frame/percent readout. The **SAMPLE STATS** strip on F4 lists frames/duration, peak/RMS/DC, zero crossings, loop and selection details.

### Sample editor

- Drag in the waveform body to select a range; the selection lane shows
  `start..end (frames)`.
- Press `Space` to start/stop previewing the selected sample at C-4; the waveform
  body shows a moving playhead while it sounds (piano keys preview it too).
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
  steppers, and transport buttons. For a single pattern instead of the whole
  song, use the top-bar **`PAT WAV`** button (or `Ctrl+Shift+W`).

### Song Arranger / Pattern Matrix (`MATRIX` tab or `Ctrl+Shift+M`)

The Arranger is a grid of **song slots** (rows, one per order) × **channels**
(8 columns at a time with the horizontal channel bar). Each cell is a channel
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
- Slot/lane operations (including To Pat) are undoable with the global
  undo/redo history (`Ctrl+Z` / `Ctrl+Y` or sidebar buttons).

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

## 8b. Visualizer and CRT display (`Ctrl+K` / `VIS`, `Ctrl+G`)

The **VIS** tab turns LoomTrak into a light show while it plays:

- **Channel scopes** — one oscilloscope per channel, triggered on rising zero
  crossings so waveforms stand still, with gentle auto-gain for quiet parts.
  Click a scope to mute/unmute that channel; the cursor channel has a brighter
  frame.
- **Spectrum** — 40 LED bars from 30 Hz to 18 kHz with white peak caps that
  hold and fall.
- **Stereo** — a mid/side vectorscope (mono is a vertical line, wide stereo
  spreads sideways) with a correlation meter (`+1` mono, `0` wide, `-1` out of
  phase).
- **CRT display** — **OFF / CLEAN / ARCADE** presets plus six 0–10 controls:
  **CURVE** (tube curvature), **SCAN** (scanlines), **GLOW** (bloom),
  **MASK** (RGB phosphor stripes), **VIGN** (vignette) and **TRAIL** (phosphor
  persistence). Use `-`/`+` or click a level bar segment.

`Ctrl+G` cycles the CRT look from any screen. The CRT renders a 1920×1080
image when the window is at least 1440×810 (otherwise 960×540, which drops
scanlines and keeps it light on a Raspberry Pi). Clicks are mapped through the
curvature, so buttons work exactly where you see them. Your look is saved
automatically. Click the deck's **SCOPE** box on any screen to switch it to a
mini spectrum.

### Skins (`Ctrl+Shift+G`)

A **skin** recolours the whole tracker: every screen, dialog and help
overlay. Press **`Ctrl+Shift+G`** on any screen (even with a dialog open) to
step through them, or use the **SKIN** picker at the bottom of the VIS tab's
CRT DISPLAY panel: `<` and `>` step back and forward, clicking the name steps
forward, and the swatch strip under it shows the skin's palette (background,
panel chrome, then the accent colours). The status bar names the new skin.

| Skin | Look |
|---|---|
| **Default** | The original FastTracker-style blue |
| **Retro Amber** | Monochrome amber terminal; meters run dim amber → bright amber → hot orange |
| **Green Phosphor** | Monochrome P1 green terminal; meters run green → lime → yellow-white |
| **Funky 70s** | Brown panels, burnt-orange chrome, mustard, avocado and salmon |
| **Disco** | Violet chrome, hot magenta, gold and aqua |
| **Hip Hop** | Gold on black with bold red; meters run gold → orange → red |
| **Rock** | Black with blood-red chrome, steel and silver text, flame accents |
| **Modern** | Flat graphite greys with a single azure accent and muted editor colours |
| **Futuristic** | Neon cyan, mint and pink on deep violet |
| **Vaporwave** | Orchid chrome on purple with sky blue, mint and pastel yellow |

The monochrome skins look best with the CRT on (`Ctrl+G` to ARCADE). The skin
is saved in `display.conf` together with the CRT look, so it comes back next
time; `--skin NAME` picks one for a single session (and for `--screenshot`).

How it works: the UI is drawn as usual, then every pixel of the finished
frame is passed through the skin before the CRT pass. Each colour is
classified by role (dark backgrounds, blue panel chrome, grey and white text,
cyan/yellow/green/magenta accents, meter colours) using its lightness,
saturation and hue, and moved to the skin's colour for that role with its
lightness kept, so text stays as readable as in the default look. A small
cache keeps this well under a millisecond per frame; the Default skin skips
it completely.

---

## 8c. Master FX rack (`Ctrl+B` / mixer `FX`)

Give the whole song a sound: lo-fi grit, dub echoes, a big hall. Press
**`Ctrl+B`** or click the **FX** button at the end of the mixer's **MSTR** row
to open the **MASTER FX RACK**. The chain runs on the stereo output in this
order, after the master volume and before the limiter:

**FILTER → CRUSHER → DELAY → REVERB → limiter**

- **FILTER** — resonant low-pass / high-pass / band-pass. Sweep **CUTOFF**
  (20 Hz–20 kHz) while the song plays; **RESO** adds a peak. Changes glide
  smoothly, so live sweeps never click.
- **CRUSHER** — **BITS** (1–16) for crunchy quantisation, **RATE** (1/2…1/32)
  for aliasing sample-and-hold grit, **MIX** to blend with the clean sound.
- **DELAY** — **TIME** locks to the song BPM: 1/32, 1/16, dotted 1/16, 1/8
  triplet, 1/8, dotted 1/8, 1/4 triplet, 1/4, dotted 1/4, 1/2, or **FREE**
  (then the **FREE** row sets milliseconds). **FDBK** (up to 90%) sets the
  number of repeats, **DAMP** darkens each repeat, **PING** bounces echoes
  between left and right.
- **REVERB** — **SIZE** (decay; the panel shows an estimated decay time),
  **DAMP** (darker tail), **PRE** pre-delay 0–100 ms and **MIX**.

For Delay and Reverb, **MIX 50%** keeps the dry sound at full level and adds
the effect at full level; 100% is effect only.

**Using it:** click a module's **ON** button (or its box in the chain line at
the top) to switch it on; **RACK ON / BYPASS** switches the whole chain for
quick A/B listening. Use the **−**/**+** steppers or click a level bar
segment. Keyboard: `Up`/`Down` pick a row, `Left`/`Right` adjust (`Shift` for
bigger steps), `Space` toggles the selected module, `F` `C` `D` `R` toggle
Filter/Crusher/Delay/Reverb, `B` bypasses, `1`–`6` load the presets **INIT**,
**LO-FI**, **DUB DELAY**, **BIG HALL**, **TELEPHONE** and **8-BIT**.
`Esc`/`Enter` (or `Ctrl+B` again) closes the rack; it keeps running.

The **FX** button glows green while the rack is changing the sound. Everything
is off by default. What you hear is what you export: `F11` and pattern WAV
exports render through the same rack and let delay/reverb tails ring out after
the last row. Stop clears echoes and reverb tails; Pause freezes them.
The rack stays as you set it when you load another song, and `.loomtrak`
projects save it (XM/MOD files cannot).

---

## 8d. BEAT drum machine (`Ctrl+Shift+B` / `BEAT`)

Program drums the way you would on a classic analog box, and get ordinary
tracker data out of it. Press **`Ctrl+Shift+B`** or click the **BEAT** tab.

**The grid.** Ten rows (KICK, SNARE, CLAP, CL HAT, OP HAT, LO TOM, HI TOM,
RIM, COWBELL, CYMBAL) by 16 steps. Click a step to switch it on, click again
for an **accent** (brighter, with a white bar), and once more to clear it.
**Shift+click** toggles the accent directly. Keyboard: arrows move the yellow
cursor, `Space` cycles the step, `A` toggles the accent. The `M`/`S` buttons
mute or solo that drum's channel, exactly like the mixer.

**Sounds.** Every drum is synthesized: an 808-style boom or 909-style punch
kick (pitch sweep, click, drive), a snare with tone and "snappy" noise, a
multi-burst clap, metallic hats and cymbal, toms, rimshot and cowbell. Pick a
kit at the top — **BOOM**, **PUNCH**, **LO-FI**, **ELECTRO** or **CRUNCH** —
then shape the selected voice in the **VOICE** panel: click a voice name to
select and hear it, then use `-`/`+` or click the level bars (keyboard: `Tab`
picks a knob, `-`/`=` turns it, `Enter` plays the voice). **GRIT** adds lo-fi
crunch to the whole kit. Each change re-renders that drum's sample in the song
immediately, even while it plays.

**Groove.** **SWING** delays every off-beat 16th by a few ticks (`[`/`]`);
the box shows ticks and the swing percentage. **STEP** sets how many pattern
rows one step lasts (1 row = a 16th note at the usual 4 rows per beat).
**BAR** pages through the 16-step bars of a long pattern (`PgUp`/`PgDn`);
with **ALL BARS** lit (the default) every edit repeats in every bar.

**Instant beats.** **PRESETS** (`1`–`6`): HOUSE, DISCO, BOOM BAP, ELECTRO,
BREAKBEAT and TECHNO. **RANDOMIZE** writes a fresh beat in the chosen style —
house, hip hop, electro or breaks — keeping the important hits (like the
downbeat kick and backbeat snare) and rolling the dice on the rest. Press `R`
again for another take, `G` to change the style. **CLR ROW** (`Del`) clears
the selected drum, **CLEAR** (`Shift+Del`) clears them all.

**What it writes.** The grid is just a friendly view of the pattern:

- each drum is an instrument named `BT Kick`, `BT Snare`, … (created the
  first time you add a step or pick a kit);
- the drums use eight channels — kick, snare, clap, hats (closed and open
  share a channel, so a closed hat cuts an open one off), toms, rim, cowbell,
  cymbal — after the channels your song already uses (**LANES** shows them,
  `<`/`>` moves them);
- a step is a `C-4` note, an accent sets the volume column to `40`, and swing
  adds an `EDx` note delay.

So you can switch to the Pattern editor and keep editing by hand, undo with
`Ctrl+Z`, save as XM, export WAV, or use the drums in Jam and the Arranger.
Press **F6** (or the **PLAY** button) to loop the pattern; the playing step
lights up and the grid follows the playing bar.

## 8e. ACID-1 synth and the Acid Lab (`Ctrl+Shift+A` / `ACID`)

**ACID-1** is a live acid bass synthesizer built into LoomTrak: a buzzy saw
(or hollow square) wave through a resonant, squelchy filter, with **accent**
and **slide** — the ingredients of a classic acid line. It is an instrument
like any other, except it plays a synth voice instead of a sample, so channel
volume, panning, mute/solo, the scopes, the Master FX rack and WAV export all
work with it.

**Instant acid in three clicks:**

1. Press **`Ctrl+Shift+A`** (or click the **`ACID`** tab).
2. Click **`DEMO`**. LoomTrak creates an ACID-1 instrument, writes a 16-step
   line with accents, slides and a rising filter sweep into the current
   pattern, and starts playing it. (If every channel already has music, it adds
   a channel so nothing is overwritten.)
3. While it plays, drag the **CUTOFF**, **RESO** and **ENV MOD** knobs up and
   down. That is the acid sound.

**The step grid.** Each column is one row of the pattern (one 16th note at
speed 6). Click in the piano roll to set a step's note; the toggle rows under
it set **UP**/**DOWN** (octave), **ACC** (accent: louder and brighter, and
several in a row get more intense), **SLIDE** (glide smoothly into the next
step without re-attacking; sliding into a rest just holds the note) and
**GATE** (note or rest). With the keyboard: type notes on the piano keys (the
step advances), `A` accent, `L` slide, `Del` rest, `Up`/`Down` semitone,
`Shift+Up`/`Down` octave, `PgUp`/`PgDn` transpose, `[`/`]` loop length.

**Knobs.** `TUNE`, `CUTOFF`, `RESO`, `ENV MOD`, `DECAY`, `ACCENT`, `DIST`,
`GATE` (how long each note holds; `HOLD` = legato) and `WAVE` (saw/square).
Drag a knob up/down, use the mouse wheel, click its bar, or press `Tab` and
`-`/`=`. Presets: **SQUELCH** (classic), **RUBBER** (deep and round),
**SCREAM** (bright, distorted lead) and **DUBBY** (dark, long decay).

**RANDOM** (or `F`) writes a fresh line in the chosen scale (click the scale
name to cycle minor pentatonic, minor, Phrygian, Dorian and blues). Press it
until something grabs you, then tweak single steps. **CLEAR** empties the
line; every edit is undoable with `Ctrl+Z`.

**Record knob moves.** Turn on **REC** (or press `K`), play the pattern and
move a knob: LoomTrak writes the moves into the pattern as effects (`Oxx`
cutoff, `Qxx` resonance, `Nxx` env mod, `Sxy` others) so the sweep plays back
every time. You can also type those effects on the Pattern screen.

**On the Pattern screen** an acid line is ordinary tracker data: the note with
the ACID-1 instrument, `40` in the volume column for an accent, `3xx` (or a
volume-column `Fx`) on the note a slide goes into, and `===` to end a note.

**Saving.** Save a **`.loomtrak` project** (`Ctrl+Shift+S`) to keep ACID-1
live. Plain XM (`F10`) and MOD (`Ctrl+M`) cannot store a synth, so LoomTrak
**bounces** it into a sample in the saved file (the status line tells you);
slides, accents and filter sweeps are then not part of that sample. WAV export
always uses the live synth.

---

## 9. Mixer, engine and Song Info

- Sidebar **MIXER** and deck **CHANNELS** page through 10-channel banks with
  the wheel. In the sidebar, **M always mutes** and **S always solos** (even if
  Shift is held). Shift+click solo still works on deck channel rows.
- **Master volume and per-channel faders:** each sidebar mixer row shows the
  channel gain as a number (000–200) and a horizontal fader. Click/drag the
  fader to set 0–200%; click the numeric value to reset that channel to 100%.
  The **MSTR** strip at the bottom of the mixer panel controls master output:
  drag the bar, use the **−**/**+** buttons (5% steps), or click the percentage
  to reset 100%. Default 100% is unity gain (already louder than earlier
  builds, which had a fixed lower master gain); raise it toward 200% to boost
  quiet songs or lower it for headroom. Multi-channel tracker mixes can sum
  above full scale, so LoomTrak runs the final output through a transparent
  lookahead peak limiter (2 ms lookahead, 80 ms release, default 0.98 ceiling):
  material below the ceiling stays linear and over-ceiling peaks are turned
  down smoothly instead of distorting. The fader levels multiply on top of
  XM sample/pattern volume and global volume, so they never rewrite pattern
  data. Mixer state (master, channel faders, mute/solo) is preserved when you
  load another module in the same session and is captured by GUI WAV export.
  It is live session state, not stored in XM/MOD (or `.loomtrak`).
- **Audio monitor & limiter settings:** the sidebar **AUDIO** strip shows
  smoothed DSP load (engine render time vs. audio buffer, with a bar), the
  stereo peak before the limiter in dBFS, `L` (frames caught by the limiter)
  and `C` (hard-clipped frames when the limiter is off). Peak and counters use
  a slow-release hold and refresh 8×/sec so the readout stays easy on the eyes;
  the peak is green while the limiter protects it, yellow if the limiter is
  bypassed, and red only when hard clips are counted. Click the strip to open
  **Audio Monitor & Limiter**:
  - live meters and advice (green healthy, yellow high DSP load / limiter
    catching peaks / bypassed, red hard clipping);
  - **LIMITER ON/OFF** click or `L` — bypassing hard-clamps at 0 dBFS and
    counts hard clips;
  - ceiling presets **-0.2 / -1 / -3 / -6 dBFS** click or `Left`/`Right`
    (lower ceilings give more headroom before limiting);
  - **MSTR -5%** click or `M` to lower master manually (no hidden auto-gain)
    and **RESET COUNTERS** click or `R`;
  - `Esc`/`Enter`/CLOSE returns to the screen. `F1` or the dialog `?` opens
    contextual help.
- **Dual engine:** click the top-bar `XM-LIN` / `PT-AMI` badge, or use
  *Orders → Engine*.
  - **XM-LIN** (FastTracker II linear periods): even 64-unit-per-semitone
    spacing; consistent slide speed across octaves; default for `.xm`.
  - **PT-AMI** (ProTracker/Amiga periods): classic period table; slides feel
    smaller at low notes and larger at high notes; default for `.mod` and
    `.s3m` (`.it` files use their own linear/Amiga slide flag).
  - Only pitch/period math and slide/vibrato scaling change. Timing, effects,
    envelopes, mixer, channels, Jam and pattern flow stay identical. Switch
    while stopped for clean A/B comparison.
- **Song Info (`I` or click the song name):** name, author/tracker field,
  format, source path/size, modified state, engine, channels, speed/BPM,
  patterns/orders, instruments/samples, arranger overrides and estimated
  length. Buttons **Rename Name** and **Edit Author** (`N`/`T` shortcuts while
  open). XM stores a 20-char module name and 20-char **tracker/author** string;
  LoomTrak's `.loomtrak` projects keep both. MOD has only a 20-char title.
  For imported S3M/IT songs the Format row reads *Scream Tracker 3 S3M* or
  *Impulse Tracker IT*. `loomtrak info FILE` prints a terminal summary.

---

## 10. Files, projects, export and WAV progress

- **`F9` Open:** file browser lists `.xm`, `.mod`, `.s3m`, `.it` and
  `.loomtrak`. Enter or click opens; Backspace goes to parent; Tab switches
  list/filename in save dialogs.
- **Opening S3M and IT songs:** Scream Tracker 3 and Impulse Tracker modules
  are converted into LoomTrak's XM engine as they load: notes, instruments,
  samples (including IT 2.14/2.15 compressed ones), envelopes, channel panning
  and effects are translated to their closest XM equivalents. The status bar
  says how many conversion notes were recorded; `loomtrak info song.it` lists
  them (for example "panbrello (Yxy) is not supported and was dropped").
  Adlib FM instruments, IT new-note actions, filters and pitch envelopes are
  not supported. See [S3M and IT import](REFERENCE.md#s3m-and-it-import) for
  the full conversion table and what is approximated.
- **`F10` Save XM:** standard XM 1.04. If arranger overrides are active they
  are flattened into full patterns and orders (status bar notes this).
- **`Ctrl+Shift+S` Save Project:** native `.loomtrak` file storing XM data plus
  the non-destructive arranger matrix and the Master FX rack settings. `Ctrl+S` quick-saves in the format of the
  current path (`.loomtrak` stays native; XM stays XM). Songs opened from
  `.mod`, `.s3m` or `.it` are never overwritten in place: `Ctrl+S` opens
  *Save XM* with `<name>.xm` in the same folder.
- **`Ctrl+M` Export MOD:** 4-channel 31-sample 8-bit MOD with conversion
  warnings. Arranger lanes are flattened first. MOD limits apply (64 rows,
  octave folding, loss of envelopes/panning/unsupported effects).
- **`F11` Export WAV:** 44.1 kHz 16-bit stereo render. Render uses the mixer
  state at the moment export starts (master volume, per-channel faders,
  mute/solo and the Master FX rack), so the file matches what you hear. Runs on a background thread
  with the **EXPORTING WAV** dialog: segmented progress bar, rendered seconds
  vs. estimated length, extended-render mode for looping songs hitting the
  600 s cap, and **CANCEL EXPORT** (`Esc`). Cancel/error leaves an existing
  destination file untouched and removes temporary `.part` files.
- **Import WAV:** `Ctrl+I` or Sample editor Import. RIFF/WAVE 8/16/24/32-bit PCM
  and float32, mono/stereo.
- **New (`Ctrl+N`):** asks before discarding unsaved changes.
- **Overwrite protection:** saving/exporting over an existing file shows a
  confirmation dialog. `loomtrak` itself never overwrites silently.

---

## 11. Command line quick reference

```text
loomtrak [OPTIONS] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.loomtrak]
                                                      Open GUI (with module/project)
loomtrak render <FILE> [-o OUT.wav] [--rate HZ] [--duration SECS]
loomtrak info <FILE>                                  Print module metadata (+ S3M/IT import notes)
loomtrak export-mod <FILE> [-o OUT.mod]               Export 4-channel MOD
loomtrak demo [OUT.xm]                                Write built-in demo song
loomtrak acid-demo [OUT] [--bare]                     Write the ACID-1 demo groove (.loomtrak)
loomtrak help | --help                                Show CLI help
loomtrak version                                      Show version
```

GUI options: `--screenshot FILE.ppm`, `--screen pattern|instrument|sample|orders|arranger|jam|help|tutorial|vis|acid`,
`--dialog open|save|project|export|import|message|confirm|prompt|fxassist|tools|soundlab|soundlab-chip|lanepicker|info|audio|help`,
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
4. Use the sidebar Mixer `M`/`S` buttons and volume faders to balance
   channels, and wheel to page banks.

### F. Export while watching progress

1. Press `F11` (or Orders → `Exp WAV`), choose a filename, press Enter.
2. Watch the **EXPORTING WAV** dialog: segmented bar, rendered/estimated
   seconds. For loops past the estimate it switches to extended render.
3. Press `CANCEL EXPORT` (or `Esc`) if needed; an existing output file remains
   untouched and temporary files are cleaned up.
4. To render **only the current pattern once**, use top-bar `PAT WAV` or
   `Ctrl+Shift+W` instead of `F11`; the dialog suggests `<song>_Pxx.wav`.

---

## Keyboard reference (most used)

| Key | Action |
|---|---|
| `F1` | Contextual visual help for current screen/dialog (`Esc`/`F1` closes; `?` button in dialogs) |
| `F2`/`F3`/`F4` | Pattern / Instrument / Sample |
| `F5`/`F6`/`F7`/`F8` | Play song / Play pattern / Play from cursor / Stop |
| `P` / `Pause` | Pause/resume playback |
| `F9`/`F10`/`F11` | Open / Save XM / Export WAV |
| `F12` | Orders & song settings |
| `Ctrl+T` | Guided tutorial (LoomTrak Academy) |
| `Ctrl+J` | Live Jam |
| `Ctrl+K` | Visualizer (channel scopes, spectrum, vectorscope, CRT panel) |
| `Ctrl+Shift+B` | BEAT drum machine (16-step grid, synthesized kits, presets, randomize) |
| `Ctrl+G` | Cycle CRT display look: OFF / CLEAN / ARCADE |
| `Ctrl+Shift+G` | Cycle colour skins (Default, Retro Amber, Green Phosphor, Funky 70s, Disco, Hip Hop, Rock, Modern, Futuristic, Vaporwave) |
| `Ctrl+Shift+A` | Acid Lab (ACID-1 live bass synth + step grid) |
| `Ctrl+B` | Master FX rack: filter, bitcrusher, delay, reverb (also the mixer `FX` button) |
| `Ctrl+Shift+M` | Song Arranger / Matrix |
| `Ctrl+Shift+S` | Save native `.loomtrak` project |
| `Ctrl+M` | Export ProTracker MOD |
| `Ctrl+I` | Import WAV sample |
| `Ctrl+O`/`Ctrl+S`/`Ctrl+N` | Open / Quick save / New |
| `Ctrl+Z`/`Ctrl+Y`/`Ctrl+Shift+Z` | Undo / Redo (global edits; Shift+Z redoes; status names the action) |
| `Ctrl+Shift+W` | Export the current pattern to WAV (`PAT WAV`) |
| `Ctrl+Shift+R` | Rescan MIDI inputs (`RESCAN`) |
| `Ctrl+F` | Toggle playback follow |
| `I` | Song Info |
| `Esc` | Cancel / stop / back to Pattern |

For the complete effect table, ProTracker MOD loader/exporter details, limits,
and architecture, see [Building & CLI](BUILDING_AND_CLI.md), the [Reference](REFERENCE.md), the `MANUAL` tab, or press `F1` for contextual help.
