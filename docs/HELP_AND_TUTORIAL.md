---
title: Contextual Help & Guided Tutorial
description: How LoomTrak's F1 visual contextual help, dialog ? buttons, MANUAL reference and LoomTrak Academy tutorial work.
---

# Contextual Help & Guided Tutorial

LoomTrak has three layers of built-in help, designed to explain every detail
right where you need it:

| Layer | Open it with | Best for |
|---|---|---|
| **Contextual visual help** | `F1`, top-bar `? HELP F1`, or **`?`** in any dialog | Understanding the exact screen or dialog in front of you |
| **MANUAL tab** | Click `MANUAL` in the tab bar | A permanent full-screen key and effect cheat sheet |
| **LoomTrak Academy** | `Ctrl+T` | A guided, 10-lesson interactive tour |

---

## Contextual visual help (`F1` / `?`)

![Contextual help overlay on the Pattern screen](../assets/screenshots/context-help.png)

Press **`F1`** on any of the 8 main screens, click the top-bar
**`? HELP F1`** button, or press **`F1`** / click the **`?`** button in the
top-right of **any dialog**. A Bitwig-inspired overlay opens on top of the
current screen/dialog without changing anything underneath.

### What the overlay shows

- **SCREEN MAP (left):** a schematic of the current screen/device with numbered
  yellow pins marking each region. Small blocks such as `JAM`, `MSTR`, `PRESETS`
  or `SLIDERS / -+ / CHIPS` map directly to the numbered guide.
- **KEY SHORTCUTS (left):** the most useful keys and mouse actions for that
  context, each with a one-line description.
- **Summary (right):** a one-line tagline and a short paragraph explaining what
  the screen/dialog is for.
- **Numbered guide (right):** one entry per pin — what the region does, how to
  interact with it, and important details specific to that screen/dialog.
- **Header:** `? CONTEXT HELP - <topic>` with `TOPIC 01/08` (or `/09` when
  opened over a dialog) on the right.
- **Footer:** `< PREV`, `NEXT >`, and `CLOSE [F1]`; on screens, **`MANUAL`**
  and **`TOUR`** shortcuts appear too.

### Opening, navigating and closing

| Action | Keys / controls |
|---|---|
| Open help for the current screen | `F1`, top-bar `? HELP F1` |
| Open help for the current dialog | `F1` while the dialog is open, or click its **`?`** button |
| Next / previous topic | `Right`/`Down`/`PgDn` or `NEXT >`; `Left`/`Up`/`PgUp` or `< PREV`; mouse wheel |
| Close help and return | `Esc` or `F1` (or `CLOSE [F1]`) |
| Open the full MANUAL screen | `MANUAL` button (available when no dialog is underneath) |
| Open LoomTrak Academy | `TOUR` button (available when no dialog is underneath) |
| Cycle through screens | Prev/Next visits Pattern, Instrument, Sample, Orders, Arranger, Jam, Manual, Tutorial, Visualizer, BEAT, Acid Lab; a dialog topic is appended when help was opened over a dialog |

- **Your state is preserved.** Opening help over a screen never changes the
  screen; opening help over a dialog keeps the dialog and all unsaved input
  underneath. Closing help returns to it exactly as it was.
- **Underlying controls are blocked.** Only the help overlay's own buttons are
  clickable while it is open; MIDI/Launchkey input and piano notes are ignored
  so nothing is accidentally played or recorded.
- **Playback is not stopped.** Contextual help only stops preview voices; song
  playback and recording state stay as they were. Sound Lab and other previews
  are silenced when help opens.

### Covered topics

**Screens:** Pattern, Instrument, Sample, Orders, Arranger / Matrix, Live Jam,
Manual, Guided Tutorial, Visualizer, BEAT drum machine, Acid Lab (ACID-1 synth).

**Dialogs:**

- File dialogs: Open module, Save XM, Save `.loomtrak` project, Export WAV,
  Export MOD, Import WAV
- FX Assist
- Pattern Tools
- Sound Lab
- Exporting WAV progress dialog
- Lane Source picker
- Song Info
- Audio Monitor & Limiter
- Confirm, Text Prompt and Message dialogs

Each dialog's top-right **`?`** button uses the same hot-corner convention, so
you can open dialog-specific help without leaving your work. F1 while a dialog
is open does the same thing; F1 or Esc then closes help and returns to the
dialog.

!!! tip "Headless screenshot"
    `loomtrak --screenshot help.ppm --screen pattern --dialog help` renders the
    contextual overlay for any selected `--screen`.

---

## MANUAL tab

![MANUAL key reference screen](../assets/screenshots/help.png)

Click **`MANUAL`** in the tab bar to open the full-screen static key reference.
It collects:

- Global keys (playback, files, export, undo, tools, Sound Lab, tutorial, MIDI rescan);
- Mouse behavior for every screen and sidebar;
- Pattern editing, block selection, copy/paste scopes, Pattern Tools and chord
  shortcuts;
- Piano key mapping and volume-column commands;
- Effect letters and parameter examples;
- Window/resize, sidebar, engine/export and file/CLI reminders.

`F1` on the MANUAL screen explains the MANUAL screen itself with the
contextual overlay, and `Ctrl+T` opens the tutorial from there.

---

## LoomTrak Academy (`Ctrl+T`)

Press **`Ctrl+T`** anywhere outside a text prompt to open the interactive
10-lesson tour. It remembers the current lesson while LoomTrak is running, so
you can return with `Ctrl+T` after trying something in an editor.

| # | Lesson | What it teaches | OPEN target |
|---:|---|---|---|
| 1 | Welcome to LoomTrak | Layout, sidebar, how to navigate the tour | Pattern |
| 2 | Listen and move around | F5/F6/F7/F8 transport, pause/resume, playback follow | Pattern |
| 3 | Enter notes in Pattern | Piano keys, edit step, row insert/delete, EDIT vs REC, chord/toolbar | Pattern |
| 4 | Blocks, copy and transpose | Block selection, copy scopes, track copy/paste, Pattern Tools, transpose | Pattern |
| 5 | FX Assist: no hex typing | Effect picker, sliders, chips, presets, apply/apply-next | Pattern |
| 6 | Instruments and samples | Envelopes, sample editor, Starter Kit, Sound Lab, WAV import | Instrument |
| 7 | Orders and the Arranger | Order list, song settings, Song Arranger lanes and To Pat | Matrix |
| 8 | Live Jam and the mixer | Clip queue/launch, scale lock, mixer faders and MSTR | Jam |
| 9 | Files, projects and export | Open/save, `.loomtrak` projects, MOD/WAV export, Song Info | Orders |
| 10 | Dual engine and next steps | XM-LIN vs PT-AMI and where to go next | — |

### Tutorial controls

| Input | Action |
|---|---|
| `Left` / `Right` (or `Up`/`Down`, `PgUp`/`PgDn`) | Previous / next lesson |
| `Enter` / `Space` | Next lesson (or finish at the last lesson) |
| `Home` / `End` | First / last lesson |
| `OPEN <TARGET>` button | Jump to the editor described by the lesson |
| `EXIT TOUR` or `Esc` | Exit to the Pattern screen |
| `Ctrl+T` | Open the tour, or return to the remembered lesson / close it |
| `F1` | Open contextual help for the tutorial screen |

Lessons open in a clean layout with a title, explanation, **TRY IT** steps and
a **KEYS** strip. Finishing the last lesson returns to Pattern with a
completion message.

---

See also: [User Guide](USER_GUIDE.md) · [MIDI & Launchkey](MIDI_AND_LAUNCHKEY.md) ·
[Reference](REFERENCE.md)
