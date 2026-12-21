//! Guided in-app tutorial content for LoomTrak Academy.

use super::app::Screen;

pub struct TutorialStep {
    pub title: &'static str,
    pub body: &'static [&'static str],
    pub try_it: &'static [&'static str],
    pub keys: &'static [&'static str],
    pub target: Option<Screen>,
    pub target_label: &'static str,
}

pub static STEPS: &[TutorialStep] = &[
    TutorialStep {
        title: "WELCOME TO LOOMTRAK",
        body: &[
            "LoomTrak is a dual-engine retro tracker for XM and ProTracker MOD modules. It opens with the built-in Neon Circuit demo so you can hear something immediately.",
            "The top bar holds transport and the XM-LIN / PT-AMI engine badge. The right sidebar keeps the instrument list, Mixer and Inspector visible on every screen; the area below the deck is the active editor.",
            "This tour takes about five minutes. Move with Left/Right or the buttons below. F1 opens visual context help for whatever is on screen, the MANUAL tab has the full key reference, and Ctrl+T always brings you back here.",
        ],
        try_it: &[
            "Press F5 at any time to hear the demo song.",
            "Press I (or click the song name) to inspect Song Info.",
            "Press F1 later for visual help on any screen, or open MANUAL for the full key map.",
        ],
        keys: &["Ctrl+T Tutorial", "F1 Help", "F2-F4 Editors"],
        target: Some(Screen::Pattern),
        target_label: "PATTERN",
    },
    TutorialStep {
        title: "LISTEN AND MOVE AROUND",
        body: &[
            "F5 plays the whole song, F6 loops the current pattern, F7 plays from the cursor order and row, and F8 stops. Esc also stops when playback is active.",
            "P (or the top-bar PAUSE/RESUME button) freezes playback exactly in place - row, tick, envelopes and sample positions. Press it again to continue; audio is silent while paused.",
            "While playing, the Pattern view follows the playing order, pattern and row automatically; the active row stays centered while the pattern stream rotates continuously in smooth pixel steps (dimmed neighbouring patterns above/below keep loops seamless) through a soft red playhead band. Ctrl+F toggles that follow mode; clicking an order or scrolling the rows pauses it while you browse.",
        ],
        try_it: &[
            "Press F5 to start the Neon Circuit demo.",
            "Press P to pause, then P again to resume.",
            "Press F8 to stop cleanly.",
        ],
        keys: &["F5/F6/F7 Play", "F8 Stop", "P Pause"],
        target: Some(Screen::Pattern),
        target_label: "PATTERN",
    },
    TutorialStep {
        title: "ENTER NOTES IN PATTERN",
        body: &[
            "F2 opens the Pattern editor. LoomTrak starts in JAZZ/audition (EDIT OFF, REC OFF): keys only sound. Space turns EDIT ON (amber border) for stopped step entry; while playing, EDIT alone never writes - arm REC (red border) to live-record at the playhead.",
            "Piano keys: Z S X D C V G B H N J M play the lower octave; Q 2 W 3 E R 5 T 6 Y 7 U play the upper octave. 1 or ` writes note off (OFF).",
            "Arrow keys move the cursor; Tab and Shift+Tab change channel; [ and ] change octave. Delete clears the cell or selected block. In instrument/volume/effect columns, hex digits edit values directly.",
            "Ctrl+1-9/0 sets the edit step (how many rows note entry advances; 0 stays on the row), Ctrl+-/= adjusts it up to 64. Insert adds a blank row in the channel and Shift+Delete removes one. Ctrl+W continues step entry into the next order/pattern.",
            "Arm REC (top-bar button or Ctrl+R) while F5/F6 plays to live-record MIDI or piano-key notes at the playing row, quantized to the row; key release writes OFF. Ctrl+H toggles chord mode (spreads chords across channels; Ctrl+Shift+H cycles type). The toolbar under the rows has clickable TOOLS/STEP/WRAP/REC/CP/CHORD buttons.",
        ],
        try_it: &[
            "Open Pattern (F2) and press Space: the border turns amber and EDIT ON lights up.",
            "Press Z to place a C-4 note; press 1 for a note off.",
            "Press Enter on a cell to open FX Assist.",
        ],
        keys: &["Space Edit", "Ctrl+1-9 Step", "Ctrl+R Rec"],
        target: Some(Screen::Pattern),
        target_label: "PATTERN",
    },
    TutorialStep {
        title: "BLOCKS, COPY AND TRANSPOSE",
        body: &[
            "Hold Shift+Arrows (or Shift+PgUp/PgDn/Home/End) to select a rectangular block; Shift+Left/Right adds whole channels. You can also drag across cells with the mouse (Shift+click extends; drag past top/bottom edges to auto-scroll), or click a channel header to select its whole track. Selected cells highlight in deep blue.",
            "Ctrl+C / Ctrl+X / Ctrl+V copy, cut and paste whole cells. Ctrl+Shift+C/X/V copy/cut/paste the whole current track. Ctrl+A selects the whole pattern; Delete clears the selection.",
            "Ctrl+Shift+F cycles the copy scope: ALL (note/instrument/volume/fx), NOTE+INS (keeps target volume/fx), or NOTE (keeps target instrument/volume/fx). The scope applies to block and track copy/cut/paste.",
            "With a block selected, press Ctrl+P (or click TOOLS in the pattern toolbar) for Pattern Tools: Fill Down, Reverse, Fade In/Out, Echo and Log Interp.",
            "Ctrl+E interpolates set-volume or effect parameters between the first and last selected rows. Ctrl+Shift+Up/Down transposes notes by one semitone; Ctrl+Shift+PgUp/PgDn by one octave. Ctrl+Z / Ctrl+Y (or the UNDO/REDO buttons) undo and redo edits across the whole app.",
        ],
        try_it: &[
            "Drag across a few cells with the mouse (or select with Shift+Down).",
            "Press Ctrl+C, click elsewhere and press Ctrl+V.",
            "Make a block and try Ctrl+Shift+Up to transpose it.",
        ],
        keys: &["Ctrl+C/X/V", "Ctrl+P Tools", "Ctrl+H Chord"],
        target: Some(Screen::Pattern),
        target_label: "PATTERN",
    },
    TutorialStep {
        title: "FX ASSIST: NO HEX TYPING",
        body: &[
            "Put the cursor on any cell and press Enter to open FX Assist: all 38 XM effects by name and category, with plain-language controls instead of raw hex.",
            "Drag sliders, use -/+ steppers, click quick chips (0 / 25% / 50% / 75% / MAX, or keys 1-5), or click Quick Presets. Tab picks the parameter, Left/Right adjusts it, and Up/Down changes the effect.",
            "Enter inserts and closes; Shift+Enter inserts and advances one row while keeping the panel open. Every apply is undoable with Ctrl+Z. The cell still stores a standard XM effect and parameter byte.",
        ],
        try_it: &[
            "Open Pattern (F2), move to a row and press Enter.",
            "Pick Vibrato (4), then try the Classic or Wide preset.",
            "Insert with Enter and press F5 to hear the effect.",
        ],
        keys: &["Enter FX Assist", "Shift+Enter Next", "Esc Cancel"],
        target: Some(Screen::Pattern),
        target_label: "PATTERN",
    },
    TutorialStep {
        title: "INSTRUMENTS AND SAMPLES",
        body: &[
            "F3 edits instruments: up to 16 samples each, mouse-editable volume/panning envelopes (click to add, drag to move), ON/SUS/LOOP flags, fadeout, auto-vibrato and a 96-note sample map. Click the map to cycle a cell, drag to paint the selected sample, or press MAP ALL; New Ins/Dup Ins/Dup Smp/To New Ins handle multi-sample workflow.",
            "F4 edits samples: drag the waveform to select, drag the top lane to create a loop, and use Norm, Reverse, Crop, Silence, FadeIn/FadeOut, Amp +/-, LoopSel and LoopOff. The bottom strip shows RMS/peak/loop stats and a live playhead while previewing. F3's SAMPLE PREVIEW has a shaded loop region, moving playhead and PLAY/Space button.",
            "Click Starter Kit in the Instrument or Sample header to load 28 code-generated sounds (drums, bass, leads, pads/keys, FX); it asks before replacing existing instruments. Sound Lab (Ctrl+Shift+D) opens a sample designer with Synth/Drum/FX presets, live waveform preview, Space audition and Add/Replace. Ctrl+I imports a WAV. Every instrument, sample, envelope and sample-map edit is undoable (Ctrl+Z / Redo).",
        ],
        try_it: &[
            "Press F3 and click the envelope graph to add a point.",
            "Drag that point to shape the envelope.",
            "Press F4 and drag across the waveform to select a region.",
        ],
        keys: &["F3 Instrument", "F4 Sample", "Ctrl+I WAV"],
        target: Some(Screen::Instrument),
        target_label: "INSTRUMENT",
    },
    TutorialStep {
        title: "ORDERS AND THE ARRANGER",
        body: &[
            "F12 Orders manages song structure: Up/Down select, Left/Right assign a pattern, Insert/Delete add or remove slots, Ctrl+Up/Down reorder. Song Settings changes Channels, Speed, BPM, Restart and Engine.",
            "MATRIX (Ctrl+Shift+M) arranges patterns per channel. Each slot x channel cell is Primary (the slot's pattern), a source pattern such as *P02, or OFF. Click or Enter picks a lane source; Del resets it; O toggles OFF.",
            "Lanes let you reuse a drum pattern under many sections, swap only a lead lane, or mute a channel in one section. To Pat (U) bakes a resolved slot into a new unique pattern; Insert copies a slot's lanes; Ctrl+Up/Down moves slots.",
        ],
        try_it: &[
            "Open the Arranger with Ctrl+Shift+M.",
            "Click a cell, choose another source pattern, and press F5.",
            "Press O on one cell to silence that channel in that slot.",
        ],
        keys: &["F12 Orders", "Ctrl+Shift+M", "U To Pat"],
        target: Some(Screen::Arranger),
        target_label: "MATRIX",
    },
    TutorialStep {
        title: "LIVE JAM AND THE MIXER",
        body: &[
            "Ctrl+J opens Live Jam: a 4x10 grid of clips, one per order/arranger slot. Click a clip to queue it for the next pattern boundary; Shift+click launches it immediately. Space plays/stops; Left/Right changes page.",
            "Scale Lock snaps piano previews to the chosen root and scale (Chromatic, Minor, Major, Dorian, Penta Min/Maj), so you can audition ideas in key while a clip loops.",
            "The persistent sidebar Mixer shows 10 channels at a time. Drag a channel's volume bar (0-200%) or click its numeric value to reset to 100%; M always mutes, S always solos, and the mouse wheel pages channel banks. The bottom MSTR strip controls master output: drag it, use -/+, or click the percentage to reset 100%. Default 100% is unity; up to 200% boosts quiet material. Levels apply to Song, Pattern, Jam and WAV export. On a Launchkey, Shift+Knob 4 adjusts Master and Shift+Knob 7 adjusts the selected channel.",
        ],
        try_it: &[
            "Press F5, then Ctrl+J to open Jam while the song plays.",
            "Drag a channel volume bar while the demo plays.",
            "Click a clip to queue it and wait for the boundary.",
        ],
        keys: &["Ctrl+J Jam", "Drag Vol/M", "Shift+Knob 4"],
        target: Some(Screen::Jam),
        target_label: "JAM",
    },
    TutorialStep {
        title: "FILES, PROJECTS AND EXPORT",
        body: &[
            "F9 opens files, F10 saves standard XM. Ctrl+Shift+S saves a native .loomtrak project, which keeps the Song Arranger matrix non-destructively. Ctrl+S quick-saves in the format of the current path. F11 exports the song to WAV, Ctrl+Shift+W exports just the current pattern, and RESCAN (Ctrl+Shift+R) reconnects MIDI devices plugged in after launch.",
            "Saving XM and exporting MOD flatten active arranger lanes into normal patterns. Ctrl+M exports ProTracker MOD; F11 exports 16-bit stereo WAV on a background thread with a progress bar and a safe Cancel button (Esc).",
            "Press I or click the song name to open Song Info: name, author/tracker, format, source path, size, engine, counts and duration. Rename Name and Edit Author live there. XM stores the 20-char author/tracker field; .loomtrak projects keep it too.",
        ],
        try_it: &[
            "Press I and use Edit Author to add your name.",
            "Press F11 and watch the WAV progress dialog; try Cancel.",
            "Press Ctrl+Shift+S to save a .loomtrak project copy.",
        ],
        keys: &["F9/F10 Files", "F11 WAV", "I Song Info"],
        target: Some(Screen::Orders),
        target_label: "ORDERS",
    },
    TutorialStep {
        title: "DUAL ENGINE AND NEXT STEPS",
        body: &[
            "The top-bar badge shows XM-LIN (FastTracker II linear periods) or PT-AMI (ProTracker/Amiga periods). Click it, or use Orders > Engine, to switch. XM files load XM-LIN; MOD files load PT-AMI.",
            "Only the pitch/period math changes: slides, vibrato and tone portamento respond differently because the period table changes. Timing, effects, envelopes, mixer and Jam are identical. Switch while stopped for clean A/B listening.",
            "You have finished the tour! Press F1 for visual context help on any screen or dialog, open the MANUAL tab for the full key reference, or read docs/USER_GUIDE.md for recipes and deeper explanations. Load your own XM/MOD/S3M/IT with F9, or keep experimenting with Neon Circuit.",
        ],
        try_it: &[
            "Click the XM-LIN / PT-AMI badge to compare both engines.",
            "Try Song Info (I) and add an author name.",
            "Save your work with Ctrl+Shift+S (.loomtrak).",
        ],
        keys: &["XM-LIN / PT-AMI", "F1 Help", "Ctrl+T Tour"],
        target: None,
        target_label: "",
    },
];

pub fn step_count() -> usize {
    STEPS.len()
}
