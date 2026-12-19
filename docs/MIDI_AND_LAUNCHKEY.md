# MIDI Keyboard & Novation Launchkey Mini MK3

LoomTrak turns any connected MIDI keyboard into a first-class tracker input for
previewing instruments, step-writing patterns, live-recording at the playhead,
and controlling the **Novation Launchkey Mini MK3** transport, pads and knobs.
This guide explains every supported message, mode, mapping and LED color.

!!! tip "In-app help"
    Press **`F1`** while a dialog is open (or click **`?`** in its header) for
    visual contextual help. On the main screens, `F1` opens the annotated
    screen guide. The **`MANUAL`** tab has the complete key reference.

---

## 1. Quick start

1. **Connect your keyboard and launch LoomTrak.** LoomTrak scans and opens
   every available MIDI input port at startup. If you plug a device in later,
   click **`RESCAN`** in the top bar (or press **`Ctrl+Shift+R`**) — no restart
   needed.
2. Start LoomTrak normally (do **not** pass `--no-midi`).

    On Linux/macOS/Windows the available port names are printed to the
    terminal, for example:

    ```text
    loomtrak: MIDI input: Midi Through:Midi Through Port-0 14:0, Launchkey Mini MK3:Launchkey Mini MK3 MIDI Port 32:0, Launchkey Mini MK3:Launchkey Mini MK3 DAW Port 32:1
    ```

    The same list appears in the status bar, followed by **`Launchkey ready`**
    when a Launchkey port is detected and configured.

3. Play the keys. They audition the selected instrument (or selected sample on
   `F4 Sample`, or the generated sound while **Sound Lab** is open).
4. To write notes:

    - **Step entry:** `F2 Pattern`, press `Space` for **EDIT ON** (amber border),
      put the cursor in the note column and make sure playback is stopped.
    - **Live record:** press `Ctrl+R` / **REC** (red border), start playback
      (`F5`/`F6`/`F7`), then play. Notes are written at the playing row on the
      selected channel.

---

## 2. How MIDI input works

- **All input ports are opened.** LoomTrak connects to every MIDI input port
  reported by the operating system MIDI backend:
  - Linux: ALSA sequencer (`midir`)
  - macOS: CoreMIDI
  - Windows: WinMM
- **Startup scan + `RESCAN`.** Ports are enumerated when the GUI starts.
  LoomTrak does not poll for hot-plugs continuously, but top-bar **`RESCAN`**
  (or **`Ctrl+Shift+R`**) closes every MIDI port, drains stale events and
  reopens all currently available inputs, re-applying Launchkey DAW setup and
  pad LEDs. The virtual `Midi Through` port on Linux is harmless and can be
  ignored (or disable all MIDI input with `--no-midi`).
- **Threading.** Incoming bytes are parsed on the MIDI callback thread and
  delivered to the UI frame loop as events. The UI thread applies them to
  previews, the pattern editor, transport and Launchkey feedback.
- **Port classification.** Port names containing `Launchkey` or `Launch Key`
  (case-insensitive) are treated as Novation Launchkey ports:
  - **Main / performing port** — keys, Drum/Custom pads, custom knobs.
  - **DAW port** — names containing `DAW`, `MIDI 2`, `MIDI In 2`, `MIDIIN2`,
    `MIDIOut2`, ` in 2`, `#2`, or `,0,1]`. LoomTrak also opens this port for
    output to configure DAW mode and drive the pad LEDs.
  - Every other port is treated as a **generic MIDI keyboard**.
- **Channels.** Generic keyboard notes are accepted on **any MIDI channel**;
  the keyboard's channel setting does not need to be changed. (Launchkey
  Session-pad recognition specifically uses the Launchkey's default channel 1,
  and Drum pads send on channel 10.)
- **Note range.** MIDI note numbers **12–107** map to XM notes **C-0–B-7**
  (XM note values 1–96). Notes outside this range are ignored. Middle C
  (MIDI note 60) maps to XM **C-4** (note value 49).
- **No device required.** LoomTrak runs normally with no MIDI hardware; use
  `--no-midi` to skip MIDI initialization entirely for tests or headless use.

### Supported MIDI messages

| Message | Status | What LoomTrak does |
|---|---|---|
| Note On, velocity 1–127 | `0x9n` | Preview, step entry and/or live recording (see below). |
| Note On, velocity 0 | `0x9n` | Treated exactly like **Note Off** for that note. |
| Note Off | `0x8n` | Releases the key; stops the preview (sound and sample-preview playhead) or schedules/records note-off behavior. Releasing the last held key always clears the preview voice. |
| Control Change 64 | `0xBn` | **Sustain pedal**: value ≥ 64 = down, < 64 = up. |
| Control Change 120 / 123 | `0xBn` | All Sound Off / All Notes Off: clears held and sustained notes and stops previews. |
| Program Change | `0xCn` | Parsed but not interpreted (no sound change). |
| Real-time Start (`0xFA`) | — | If stopped, starts playback from the cursor. |
| Real-time Continue (`0xFB`) | — | If playing and paused, resumes playback. |
| Real-time Stop (`0xFC`) | — | If playing, stops playback. |
| Pitch bend, aftertouch, MIDI clock, other CCs | — | Ignored by the generic MIDI handler (Launchkey controls are listed in section 5). |

> **Velocity note:** The Note On velocity value distinguishes a strike from a
> release (0 = Note Off), but does **not** scale preview loudness or stored
> notes: XM pattern cells have no velocity column. Preview/recording uses the
> selected instrument/sample and its programmed volume/envelopes.

---

## 3. Previewing and auditioning

- **Selected instrument by default.** Note-on starts a preview of the selected
  instrument's mapped sample with the current octave/transpose and the
  instrument's volume/panning envelopes and auto-vibrato.
- **Sample screen (`F4`).** With the Sample editor active, MIDI notes preview
  the **currently selected sample directly**, ignoring the instrument sample
  map.
- **Jam screen (`Ctrl+J`).** Preview notes are snapped to the active root and
  scale when **SCALE LOCK** is on; the Jam panel's NOTE readout updates. Notes
  are only previews (they do not write patterns in Jam).
- **Sound Lab dialog.** While **Sound Lab** is open, MIDI/Launchkey note-ons
  audition the freshly generated sample directly (raw preview), even before it
  is added to an instrument. Note-offs stop the preview; releasing the newest
  key falls back to an earlier held MIDI key if present. CC120/CC123 also stop
  the preview. No pattern cells are written while the dialog is open.
- **Monophonic preview.** LoomTrak keeps a single preview voice. Holding
  several keys plays the most recent one; releasing it falls back to the most
  recently held key still down. Releasing all keys stops the preview.
- **Sustain.** While CC64 ≥ 64, a key release keeps the note sounding and is
  remembered; when the pedal returns below 64, all released-but-sustained keys
  are released and the preview falls back to any still-held key.
- **Computer piano keys share the preview.** The computer keys
  `Z S X D C V G B H N J M` (lower octave) and
  `Q 2 W 3 E R 5 T 6 Y 7 U` (upper octave) audition the same instrument/sample;
  `[`/`]` (or `-`/`=`) change octave and `1` / `` ` `` / `Backspace` write note
  off during editing. A MIDI note-off falls back to the most recent held MIDI
  key, not a computer key.
- **Previews stop on transport/mode changes.** Starting playback, loading a
  module, opening contextual help, or switching instrument preview state stops
  active previews. Closing a dialog or returning from help restores normal MIDI
  behavior.

---

## 4. Writing notes with MIDI

### Step entry (stopped)

Requirements:

1. Active screen is **`F2 Pattern`**.
2. **EDIT ON** (amber border, `Space` or toolbar **EDIT**).
3. Edit cursor is in the **note column** (`cursor_pos == 0`).
4. Playback is **stopped or paused** (`step_entry_allowed`).

Each incoming MIDI Note On writes the mapped XM note using the selected
instrument at the cursor, then advances the cursor by the current **edit step**
(`Ctrl+1`–`9` / `Ctrl+0`, `Ctrl+-`/`=`, 0–64 rows). **Chord mode** (`Ctrl+H`)
spreads the chord intervals across the cursor channel and following channels.
Notes outside C-0..B-7 are skipped. Note releases do not write `OFF` during
step entry (use the note-off keys or write `OFF` explicitly); MIDI **Note Off**
only affects preview/sustain.

### Live recording (playing)

Requirements:

1. Active screen is **`F2 Pattern`**.
2. **REC armed** (red border, top-bar/toolbar **REC**, `Ctrl+R`, or Launchkey
   **Record**).
3. Transport is playing and **not paused**.

Each note-on is recorded at the currently playing pattern and row on the
**selected channel** (the pattern cursor channel), using the selected
instrument. Recording is **row-quantized**; the cursor column and edit step do
not affect live recording. Chord mode writes the full chord range.

On key release (or sustain-pedal release), LoomTrak writes **`OFF`** at the
release row when:

- the release row is later than the note-on row in the same pattern;
- the target cell is still empty;
- no other held live-recorded note on that channel/range is still active.

Every live-recording change is undoable with `Ctrl+Z`. Stopping playback clears
held-note state. If **EDIT is on while playback runs but REC is off**, incoming
notes only audition and the status bar shows
`Playback: keys audition only - press REC to record live`.

!!! info "REC while stopped"
    On the Pattern screen, arming **REC** while stopped waits for playback; it
    does not write notes at the cursor. Start playback (`F5`/`F6`/`F7`) or
    press the Launchkey **Record** button, which arms REC and starts a pattern
    loop when stopped.

### Sustain pedal and note-off timing

- CC64 ≥ 64 delays live-recorded note-offs until the pedal is released; notes
  held by the pedal remain active while you play new notes.
- CC120 / CC123 immediately clears held/sustained notes and stops MIDI
  previews (and Sound Lab previews).
- Pausing or stopping transport does not retroactively write note-offs.

---

## 5. Novation Launchkey Mini MK3

### Automatic detection and DAW setup

When one or more Launchkey ports are present at startup:

1. LoomTrak classifies the performing port and DAW port by name (see section 2).
2. It opens each detected Launchkey **DAW output port** and sends:
   - `9F 0C 7F` — enter **DAW mode** (channel 16 Note On note 12 velocity 127)
   - `BF 03 02` — select **Session** pad layout
   - `BF 09 03` — select **Pan pot** knob mode
3. The status bar appends **`Launchkey ready`** and stderr prints
   `loomtrak: Launchkey controls mapped`.
4. On exit, LoomTrak sends `9F 0C 00` to return the Launchkey to standalone
   mode.

If the DAW output cannot be opened (for example it is held by another DAW),
LoomTrak still receives input from the performing port; transport/pad controls
that require the DAW port will not be configured, and the terminal reports
`could not open MIDI output '…'`. Close other DAW software and restart
LoomTrak.

### Transport and control buttons

| Input | Action |
|---|---|
| **Play** (Ch16 CC 115, press) | Stopped: play from cursor order/row. Playing: pause if paused, otherwise stop. `Shift + Play`: loop current pattern (`F6`). |
| **Record** (Ch16 CC 117, press) | If REC off: arm live recording; when stopped, also starts a pattern loop (`F6`-like) and sets status `Launchkey Record: live recording (pattern loop)`. If REC on: disarm; playback continues. |
| **>` Scene Launch** (Ch16 CC 104) | On `JAM`: launch selected clip. Other screens: play/loop current pattern. |
| **Stop/Solo/Mute** (Ch16 CC 105) | Cycle the bottom pad row mode: `CLIPS` → `STOP` → `SOLO` → `MUTE` → `CLIPS`; status shows the new mode. |
| **Shift** (CC 108) | Tracked while value ≥ 64; modifies Play, track navigation, and knobs 4 and 7. |
| **Arp / Fixed Chord** (Shift + track left/right; CC 103 / 102) | With Shift held: previous/next channel (wraps). Plain press is consumed and does nothing. Without Shift these are hardware-side functions (Arp / Fixed Chord). |
| **Stop** fallback (Ch16 CC 116) | Stops playback (optional full-size Launchkey transport). |
| **Play Pattern** fallback (Ch16 CC 118) | Plays/loops the current pattern (optional full-size Launchkey transport). |
| **Standalone Play/Stop** (MIDI Real-time `0xFA`/`0xFB`/`0xFC`) | Firmware 1.2+: Start plays from cursor when stopped; Continue resumes when paused; Stop stops playback. |
| **Pad layout report** (Ch16 CC 3) | Tracked pad layout: `1` Drum, `2` Session, `3` Scale Chords, `4` User Chords, `5`–`8` Custom 0–3, `9` Device Select, `10` Navigation. Default is Session (`2`). |
| **Pot mode report** (Ch16 CC 9) | Consumed (no action). |

Launchkey's built-in **Arp**, **Fixed Chord**, **Transpose** and **Octave**
controls run inside the keyboard hardware and emit ordinary MIDI notes/CCs.
LoomTrak sees them as normal keyboard input, so preview, step entry and live
recording capture their output automatically.

### Pads: Session layout (default)

Session pads send high notes on **MIDI channel 1**. LoomTrak consumes them as
controls while the reported layout is Session (`CC3 = 2`):

| Pads | Notes | Action |
|---|---|---|
| Top row (8 pads) | 96–103 | Toggle **mute** on channels 1–8 (`Action::ChannelMute`). |
| Bottom row (8 pads) | 112–119 | Depends on the Stop/Solo/Mute pad mode below. |

Bottom row modes (cycle with the Launchkey **Stop/Solo/Mute** button):

| Mode | Bottom-row action |
|---|---|
| `CLIPS` (default) | Queue Jam clip for next pattern boundary on the current Jam page: order = `jam_page * 40 + column` (column 0–7). Missing orders show a status message and do nothing. |
| `STOP` | Immediately silence the sounding voice on that channel (`Engine::stop_channel`). |
| `SOLO` | Toggle solo on that channel. |
| `MUTE` | Toggle mute on that channel. |

Channels beyond the song's channel count appear off and their top-row pad does
nothing. Device Select/Navigation layouts (`CC3 = 9`) consume notes 64–71 and
80–87 on channel 1 so they do not sound as piano notes. Other layouts (Scale
Chords, User Chords, Custom 0–3) pass pad notes and CCs through as normal MIDI
input — drum/scale-chord pads play and record like keyboard notes.

### Pads: Drum layout

Switch the Launchkey to **Drum** layout from the hardware (for example hold
**Shift + Drum pad**). The device reports `CC3 = 1`; LoomTrak tracks it and
stops treating high session notes as mixer controls.

- Drum pads send MIDI notes **36–51 on channel 10** and are handled as normal
  MIDI notes: preview, step entry and live recording all work (including Sound
  Lab preview while that dialog is open).
- Custom layouts leave pad notes passing through normally.

### Pad LED feedback

LoomTrak sends **differential** LED updates once per UI frame: only pads whose
color changed since the previous frame are transmitted. When the pad layout
changes, the internal cache is cleared and all 16 LEDs are refreshed for the new
layout. Only **Session** (`CC3 = 2`) and **Drum** (`CC3 = 1`) layouts are
colored; all other layouts leave the device LEDs untouched. Launchkey
Play/Record/Shift buttons have no LEDs per Novation's implementation guide.

Novation static color IDs used by LoomTrak: `0` off, `5` red, `9` orange,
`13` yellow, `19` green, `37` cyan, `45` blue.

**Session layout LEDs** (Note On status `0x90` on channel 1; physical top-row
pads = notes 96–103, bottom-row pads = notes 112–119):

| Pad | Color | Meaning |
|---|---|---|
| Top row | Blue | Channel 1–8 is unmuted. |
| Top row | Yellow | Channel is muted. |
| Top row | Off | Channel does not exist in the song (beyond `module.channels`). |
| Bottom row · `CLIPS` | Green | This Jam clip/order is currently playing (`eng.song_pos`). |
| Bottom row · `CLIPS` | Yellow | This clip is queued for the next pattern boundary. |
| Bottom row · `CLIPS` | Orange | This order is the selected order (when not playing/queued). |
| Bottom row · `CLIPS` | Cyan | Order exists. |
| Bottom row · `CLIPS` | Off | No order at this pad position. |
| Bottom row · `STOP` | Red | Channel exists (1–8). |
| Bottom row · `STOP` | Off | Channel does not exist. |
| Bottom row · `SOLO` | Blue | Channel is soloed. |
| Bottom row · `SOLO` | Off | Channel is not soloed. |
| Bottom row · `MUTE` | Yellow | Channel is muted. |
| Bottom row · `MUTE` | Blue | Channel is unmuted. |

**Drum layout LEDs** (Note On status `0x99` on channel 10; pads 36–51):

| Pad state | Color |
|---|---|
| Held pad (note currently down in `midi_keys_down`) | Green |
| Idle, REC armed (`live_record` on) | Red |
| Idle, REC off, EDIT on (`edit_mode` on) | Orange |
| Idle, audition/JAZZ mode (EDIT off, REC off) | Blue |

Mute/solo state, Jam clip state, order selection, playback position, pad-layout
changes, EDIT and REC all trigger updated LED messages automatically.

### Knobs

Knobs send **CC 21–28** with absolute values 0–127 on Launchkey ports (accepted
on both performing and DAW ports, in DAW and custom/user knob modes). Each knob
stores its last value and ignores repeated identical CC values; movement shows
the new value in the status bar. All ranges scale the incoming 0–127 value.

| Knob | CC | Function | Mapping / notes |
|---|---|---|---|
| 1 | 21 | **Tempo** | 40–240 BPM (`40 + round(v*200/127)`); updates live and writes `module.bpm` (marked modified). |
| 2 | 22 | **Swing** | 20–80% row-pair swing; 50% = straight; live performance setting (not saved). |
| 3 | 23 | **Speed** | 1–31 ticks/row; updates live and writes `module.speed` (marked modified). |
| 4 | 24 | **Global volume** | 0–64 XM global volume (`round(v*64/127)`); live, refreshed channel gains. |
| 4 + Shift | 24 | **Master volume** | 0–200% master output gain (`round(v*200/127)`); default 100% = unity. |
| 5 | 25 | **Edit step** | 0–64 rows (`round(v*64/127)`). |
| 6 | 26 | **Instrument** | 1–128 (`1 + round(v*127/127)`); selects active instrument. |
| 7 | 27 | **Channel** | 1–channels (`floor(v*channels/128)`); moves the pattern cursor channel. |
| 7 + Shift | 27 | **Channel mixer volume** | 0–200% (`round(v*200/127)`) applied to the active cursor channel; also sets the mixer bank page to show that channel. |
| 8 | 28 | **Order** | 0..order count-1 (`floor(v*orders/128)`); selects a song order. |

!!! note "Saved vs live"
    Tempo and Speed also update the song header (and mark the module modified
    for saving). Swing, global volume, master volume, per-channel mixer volume,
    edit step and cursor selections are live performance/session settings, not
    written into XM/MOD files. Master and channel fader levels are preserved
    across module loads in the same session and captured by GUI WAV export.

---

## 6. Workflows

### Step-record a melody

1. `F2` Pattern → `Space` to turn on **EDIT** (amber border).
2. Put the cursor in the note column on the row where you want to start.
3. Set the edit step (`Ctrl+1`–`9`, `Ctrl+0` for stay-on-row).
4. Play MIDI keys: each note is written with the selected instrument and the
   cursor advances by the edit step. Use `Ctrl+Z` to undo a mistake.

### Live-record while a pattern loops

1. `F2` Pattern, arm **REC** (`Ctrl+R`, top-bar **REC**, or Launchkey Record).
2. Start `F6` (pattern loop) or `F5`/`F7`; if using Launchkey Record from stop,
   it arms REC and starts the pattern loop for you.
3. Play MIDI notes (or Launchkey piano/pads). Notes land on the playing row.
4. Release keys to write `OFF`; with sustain held, the OFF is delayed until the
   pedal is released.
5. Press **REC**/`Ctrl+R` again to disarm (playback continues), then `F8`/Stop.

### Control the mixer with Launchkey

- Hold **Shift** and turn **knob 4** to set Master volume (0–200%).
- Select a channel in the pattern (`Tab` or knob 7), then hold **Shift** and
  turn **knob 7** to set that channel's mixer fader.
- Use **Session** top-row pads 1–8 to mute channels, or cycle the bottom row to
  `SOLO`/`MUTE` with the Stop/Solo/Mute button.

### Play drums with Launchkey

Switch to Drum layout with hardware **Shift + Drum pad**. Pads send notes 36–51
on channel 10; select a drum instrument (for example from the **Starter Kit**)
and play or live-record them. Pad LEDs turn green while held and show
blue/orange/red for JAZZ/EDIT/REC idle state.

### Audition Sound Lab sounds

Open **Sound Lab** (`Ctrl+Shift+D` or the Instrument/Sample header button).
Play MIDI/Launchkey keys to hear the generated sample raw; release to stop, or
press another key while holding the first. Adding/replacing the sample still
requires the dialog's Enter buttons.

---

## 7. Troubleshooting

| Symptom | Likely cause | Fix |
|---|---|---|
| No notes / no MIDI input | App started with `--no-midi`, port not present at startup, or MIDI unavailable | Start without `--no-midi`; check terminal for `loomtrak: MIDI input:` or `MIDI input unavailable`; connect device and click **RESCAN** (`Ctrl+Shift+R`). |
| Keyboard plugged in after launch does nothing | New port has not been opened yet | Click top-bar **RESCAN** or press **`Ctrl+Shift+R`** (no restart needed). |
| Launchkey shows in terminal but no `Launchkey ready` | Port name does not contain `Launchkey`/`Launch Key`, or no DAW output port could be opened | Check port naming; close other DAW/MIDI software using the DAW port and press **RESCAN** (`Ctrl+Shift+R`). |
| Launchkey transport/pads not controlling LoomTrak | Not in DAW mode or DAW port busy | Ensure `Launchkey ready` appears; restart after closing other DAWs. |
| Pads don't play piano notes | Session layout pads are mixer/clip controls | Hold **Shift + Drum pad** on the Launchkey to switch to Drum layout, or choose a Custom layout. |
| Pad LEDs don't change | Custom layout or hardware unplugged; only Session/Drum layouts are colored | Use Session or Drum layout; LEDs refresh automatically on layout change. |
| Knobs don't change values | CC values not arriving on Launchkey ports, or knob mode not reporting CC 21–28 | Use DAW/Pan pot mode (set automatically at startup); try knobs on both ports; values are absolute 0–127. |
| Notes preview but do not enter pattern | EDIT off / JAZZ default, cursor not in note column, or playback running with REC off | Press `Space` for EDIT ON while stopped, move cursor to note column, or arm REC during playback. |
| Live record not writing | REC not armed, playback stopped, not on `F2 Pattern`, or paused | Arm REC, start playback on Pattern screen, play while playing (not paused). |
| Sound Lab doesn't preview MIDI | Contextual help overlay open, or non-Sound-Lab dialog stealing input | Close help (`Esc`/`F1`); keep Sound Lab open while playing. |
| Recorded note-offs missing | Sustain pedal still held, or release happened on the same row as note-on | Release CC64; note-off is only written on a later row when the cell is empty. |
| Linux `Midi Through` listed | ALSA virtual port | Harmless; ignore or use `--no-midi` to disable all MIDI. |

---

## 8. Technical quick reference

- **Parsing:** Note On/Off (`0x9n`/`0x8n`, velocity 0 Note On → Note Off),
  Control Change (`0xBn`), Program Change (`0xCn`, ignored), Real-time
  `0xFA`/`0xFB`/`0xFC`. Other status bytes and running-status data bytes are
  ignored.
- **Launchkey output messages:** `9F 0C 7F` (DAW on), `BF 03 02` (Session
  layout), `BF 09 03` (Pan pot mode), `9F 0C 00` on exit (DAW off).
- **LED status bytes:** Session = `0x90` channel 1; Drum = `0x99` channel 10.
- **Pad LED note maps:** Session notes 96–103 (top) and 112–119 (bottom);
  Drum notes 36–51.
- **Pad layout tracking:** Ch16 CC 3; pot mode Ch16 CC 9 consumed.
- **Input guard:** MIDI and Launchkey input are ignored while the contextual
  help overlay is open; MIDI keys preview Sound Lab only while Sound Lab is the
  active dialog. Other dialogs ignore MIDI input.

See also: [User Guide](USER_GUIDE.md) · [Reference](REFERENCE.md) ·
[Help & Tutorial](HELP_AND_TUTORIAL.md) · [Back to docs home](index.md)
