//! Bitwig-style contextual help overlay.
//!
//! F1 (or the `?` button on any dialog) opens a visual guide for the screen
//! or dialog currently in front of the user: an annotated schematic with
//! numbered pins plus a plain-language legend and key shortcuts.

use super::app::{wrap_text, Action, App, Dialog, FileMode, Hotspot, Screen};
use super::fb::*;

/// Everything the contextual help knows how to explain.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HelpTarget {
    Pattern,
    Instrument,
    Sample,
    Orders,
    Arranger,
    Jam,
    HelpScreen,
    Tutorial,
    Visualizer,
    Beat,
    Acid,
    FileOpen,
    FileSave,
    FileSaveProject,
    FileExportWav,
    FileExportPatternWav,
    FileExportMod,
    FileImport,
    FxAssist,
    PatternTools,
    SoundLab,
    WavExport,
    LanePicker,
    SongInfo,
    AudioMonitor,
    MasterFx,
    Confirm,
    Prompt,
    Message,
}

impl HelpTarget {
    pub const SCREEN_TOPICS: &'static [HelpTarget] = &[
        HelpTarget::Pattern,
        HelpTarget::Instrument,
        HelpTarget::Sample,
        HelpTarget::Orders,
        HelpTarget::Arranger,
        HelpTarget::Jam,
        HelpTarget::HelpScreen,
        HelpTarget::Tutorial,
        HelpTarget::Visualizer,
        HelpTarget::Beat,
        HelpTarget::Acid,
    ];

    pub const ALL: &'static [HelpTarget] = &[
        HelpTarget::Pattern,
        HelpTarget::Instrument,
        HelpTarget::Sample,
        HelpTarget::Orders,
        HelpTarget::Arranger,
        HelpTarget::Jam,
        HelpTarget::HelpScreen,
        HelpTarget::Tutorial,
        HelpTarget::Visualizer,
        HelpTarget::Beat,
        HelpTarget::Acid,
        HelpTarget::FileOpen,
        HelpTarget::FileSave,
        HelpTarget::FileSaveProject,
        HelpTarget::FileExportWav,
        HelpTarget::FileExportPatternWav,
        HelpTarget::FileExportMod,
        HelpTarget::FileImport,
        HelpTarget::FxAssist,
        HelpTarget::PatternTools,
        HelpTarget::SoundLab,
        HelpTarget::WavExport,
        HelpTarget::LanePicker,
        HelpTarget::SongInfo,
        HelpTarget::AudioMonitor,
        HelpTarget::MasterFx,
        HelpTarget::Confirm,
        HelpTarget::Prompt,
        HelpTarget::Message,
    ];

    pub fn for_screen(screen: Screen) -> HelpTarget {
        match screen {
            Screen::Pattern => HelpTarget::Pattern,
            Screen::Instrument => HelpTarget::Instrument,
            Screen::Sample => HelpTarget::Sample,
            Screen::Orders => HelpTarget::Orders,
            Screen::Arranger => HelpTarget::Arranger,
            Screen::Jam => HelpTarget::Jam,
            Screen::Help => HelpTarget::HelpScreen,
            Screen::Tutorial => HelpTarget::Tutorial,
            Screen::Visualizer => HelpTarget::Visualizer,
            Screen::Beat => HelpTarget::Beat,
            Screen::Acid => HelpTarget::Acid,
        }
    }

    pub fn for_dialog(dialog: &Dialog) -> HelpTarget {
        match dialog {
            Dialog::File(st) => match st.mode {
                FileMode::OpenModule => HelpTarget::FileOpen,
                FileMode::SaveModule => HelpTarget::FileSave,
                FileMode::SaveProject => HelpTarget::FileSaveProject,
                FileMode::ExportWav => HelpTarget::FileExportWav,
                FileMode::ExportPatternWav => HelpTarget::FileExportPatternWav,
                FileMode::ExportMod => HelpTarget::FileExportMod,
                FileMode::ImportSample => HelpTarget::FileImport,
            },
            Dialog::Confirm { .. } => HelpTarget::Confirm,
            Dialog::Message { .. } => HelpTarget::Message,
            Dialog::Prompt { .. } => HelpTarget::Prompt,
            Dialog::FxAssist(_) => HelpTarget::FxAssist,
            Dialog::PatternTools(_) => HelpTarget::PatternTools,
            Dialog::SoundLab(_) => HelpTarget::SoundLab,
            Dialog::WavExport => HelpTarget::WavExport,
            Dialog::LanePicker(_) => HelpTarget::LanePicker,
            Dialog::SongInfo => HelpTarget::SongInfo,
            Dialog::AudioMonitor => HelpTarget::AudioMonitor,
            Dialog::MasterFx => HelpTarget::MasterFx,
        }
    }

    pub fn is_dialog(self) -> bool {
        !Self::SCREEN_TOPICS.contains(&self)
    }
}

/// State of the help overlay; the underlying screen/dialog stays untouched.
#[derive(Clone, Debug)]
pub struct ContextHelpState {
    pub target: HelpTarget,
    /// If help was opened over a dialog, keep that topic in the topic cycle.
    pub dialog_topic: Option<HelpTarget>,
}

impl ContextHelpState {
    pub fn new(target: HelpTarget) -> Self {
        Self {
            target,
            dialog_topic: if target.is_dialog() {
                Some(target)
            } else {
                None
            },
        }
    }

    fn total_topics(&self) -> usize {
        HelpTarget::SCREEN_TOPICS.len() + usize::from(self.dialog_topic.is_some())
    }

    fn position(&self) -> usize {
        if self.dialog_topic == Some(self.target) {
            HelpTarget::SCREEN_TOPICS.len()
        } else {
            HelpTarget::SCREEN_TOPICS
                .iter()
                .position(|&t| t == self.target)
                .unwrap_or(0)
        }
    }

    pub fn nav_label(&self) -> String {
        format!(
            "TOPIC {:02}/{:02}",
            self.position() + 1,
            self.total_topics()
        )
    }

    /// Step forward/back through the screen topics (plus the dialog topic when
    /// help was opened over a dialog).
    pub fn step(&mut self, delta: i32) {
        let total = self.total_topics() as i32;
        let pos = (self.position() as i32 + delta).rem_euclid(total) as usize;
        self.target = if pos < HelpTarget::SCREEN_TOPICS.len() {
            HelpTarget::SCREEN_TOPICS[pos]
        } else {
            self.dialog_topic.unwrap_or(HelpTarget::Pattern)
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tone {
    Header,
    Panel,
    Accent,
    Sidebar,
    Status,
    Danger,
    Good,
    Muted,
}

#[derive(Clone, Copy, Debug)]
pub struct HelpBlock {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub label: &'static str,
    pub tone: Tone,
}

#[derive(Clone, Copy, Debug)]
pub struct HelpItem {
    pub title: &'static str,
    pub text: &'static str,
}

#[derive(Clone, Copy, Debug)]
pub struct HelpKey {
    pub keys: &'static str,
    pub desc: &'static str,
}

#[derive(Clone, Copy)]
pub struct HelpTopic {
    pub title: &'static str,
    pub tagline: &'static str,
    pub summary: &'static str,
    pub blocks: &'static [HelpBlock],
    pub items: &'static [HelpItem],
    pub keys: &'static [HelpKey],
}

const fn b(x: f32, y: f32, w: f32, h: f32, label: &'static str, tone: Tone) -> HelpBlock {
    HelpBlock {
        x,
        y,
        w,
        h,
        label,
        tone,
    }
}

const fn i(title: &'static str, text: &'static str) -> HelpItem {
    HelpItem { title, text }
}

const fn k(keys: &'static str, desc: &'static str) -> HelpKey {
    HelpKey { keys, desc }
}

// ---------------------------------------------------------------------------
// Screen topics
// ---------------------------------------------------------------------------

static PATTERN_BLOCKS: &[HelpBlock] = &[
    b(0.00, 0.00, 1.00, 0.11, "TOP BAR / TRANSPORT", Tone::Header),
    b(0.00, 0.11, 0.715, 0.19, "DECK: INST + MODULE", Tone::Panel),
    b(
        0.00,
        0.30,
        0.715,
        0.08,
        "TABS: F2-F4 F12 MATRIX JAM",
        Tone::Accent,
    ),
    b(
        0.00,
        0.38,
        0.715,
        0.42,
        "ROWS x CHANNELS x COLUMNS",
        Tone::Panel,
    ),
    b(
        0.00,
        0.80,
        0.715,
        0.10,
        "PATTERN TOOLBAR + CH BAR",
        Tone::Accent,
    ),
    b(0.715, 0.11, 0.285, 0.25, "INSTRUMENTS", Tone::Sidebar),
    b(0.715, 0.36, 0.285, 0.34, "MIXER + MSTR", Tone::Sidebar),
    b(0.715, 0.70, 0.285, 0.18, "INSPECTOR", Tone::Sidebar),
    b(0.00, 0.90, 0.715, 0.10, "STATUS BAR", Tone::Status),
];
static PATTERN_ITEMS: &[HelpItem] = &[
    i("Top bar / transport", "F5-F8 transport, P pause, REC; RESCAN reopens MIDI, PAT WAV exports this pattern; ? HELP opens overlay."),
    i("Deck", "Current instrument/sample, waveform and deck order list; pattern, speed, BPM, global volume, engine and scope."),
    i("Tabs", "Switch editors: F2 Pattern, F3 Instrument, F4 Sample, F12 Orders, MATRIX arranger, JAM clip launcher."),
    i("Pattern grid", "Rows x channels (8 visible); centered smooth follow scroll rotates the pattern stream (dimmed neighbours above/below) through a soft red playhead band that lights rows/notes as they pass. Amber=EDIT, red=REC. Drag to select (edge auto-scroll); click a channel header for its track."),
    i("Toolbar & channel bar", "TOOLS, STEP, WRAP, REC, CP, CHORD, EDIT, UNDO/REDO; header click selects track; bar scrolls channels."),
    i("Sidebar Instruments", "All 128 slots with names/sample counts; click or wheel selects one (author messages live here)."),
    i("Sidebar Mixer", "Volume/fader 0-200%, VU, M mute, S solo; MSTR master, FX rack. AUDIO strip: DSP/peak/limiter."),
    i("Inspector", "Live state, selection, clipboard, follow and tools, plus always-visible UNDO/REDO buttons with counts."),
    i("Status bar", "Hints/messages on the left; octave, channel, instrument, edit step, EDIT/REC and copy scope on the right."),
];
static PATTERN_KEYS: &[HelpKey] = &[
    k("F5/F6/F7/F8", "Play song/pattern/cursor/stop"),
    k("Space", "EDIT (stopped entry) / JAZZ"),
    k("Ctrl+R", "Arm live REC while playing"),
    k("P / Esc", "Pause-resume / stop"),
    k("Arrows / Tab", "Move cell / channel"),
    k("Ctrl+1-9/0", "Edit step rows (0 = stay)"),
    k("Shift+Arrows", "Select block / drag mouse"),
    k("Enter", "FX Assist on current cell"),
    k("Ctrl+Z / Y", "Undo / redo (Shift+Z redo)"),
];

static INSTRUMENT_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.22,
        "TOP BAR / DECK / TABS",
        Tone::Header,
    ),
    b(0.00, 0.23, 0.42, 0.11, "INS HEADER+FLAGS", Tone::Accent),
    b(0.00, 0.35, 0.42, 0.23, "ENVELOPE GRAPH", Tone::Panel),
    b(0.00, 0.59, 0.42, 0.11, "ENV FIELDS + VIB", Tone::Panel),
    b(0.00, 0.71, 0.42, 0.14, "SAMPLE MAP 96", Tone::Panel),
    b(0.44, 0.23, 0.22, 0.40, "SAMPLES", Tone::Panel),
    b(0.44, 0.64, 0.22, 0.21, "PROPS", Tone::Panel),
    b(0.00, 0.85, 0.715, 0.08, "SAMPLE PREVIEW", Tone::Accent),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.94, 0.715, 0.06, "STATUS BAR", Tone::Status),
];
static INSTRUMENT_ITEMS: &[HelpItem] = &[
    i("Top bar / deck / tabs", "Transport, tabs and deck summary. F1 opens this overlay; F3 is Instrument, F4 is Sample."),
    i("Instrument header", "Instrument number/name + Rename; VOL/PAN pick which envelope is edited; ON/SUS/LOOP toggle flags."),
    i("Envelope graph", "Click to add a point (max 12), drag to move, click to select; Delete or right-click deletes. S marks sustain."),
    i("Fields & vibrato", "SUS/LPS/LPE/fadeout numeric fields; VIB waveform, sweep, depth, rate. Click a field to type digits."),
    i("Sample map", "96-note map: click cycles one cell, drag paints the selected sample, MAP ALL assigns every note. Yellow = selected sample."),
    i("Sample list & actions", "Up to 16 samples: select, Import WAV/New/Delete/Name; New Ins, Dup Ins, Dup Smp, To New Ins; Sound Lab, Starter Kit."),
    i("Sample properties", "Selected sample volume, finetune, panning, relative note, loop mode, start/length and 8/16-bit storage."),
    i("Sample preview", "Live preview: PLAY/Space starts or stops; moving playhead, shaded loop region; piano keys also preview."),
    i("Sidebar", "Instruments, Mixer faders/MSTR and Inspector with Undo/Redo buttons; help sits above."),
    i("Status bar", "Context hints and messages; right side shows instrument/sample counts and active envelope."),
];
static INSTRUMENT_KEYS: &[HelpKey] = &[
    k("F3 / F4", "Instrument / Sample screen"),
    k("Piano keys", "Preview selected instrument"),
    k("Click graph", "Add / drag envelope points"),
    k("Del / R-click", "Remove envelope point"),
    k("Shift+V / P", "Envelope Vol / Pan"),
    k("Shift+E/S/L", "Toggle ON / SUS / LOOP"),
    k("Ctrl+I", "Import WAV sample"),
    k("Ctrl+Up/Down", "Prev / next instrument"),
    k("Space", "Play / stop sample preview"),
];

static SAMPLE_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.20,
        "TOP + TABS + SAMPLE HEADER",
        Tone::Header,
    ),
    b(
        0.00,
        0.21,
        0.715,
        0.31,
        "WAVEFORM + LOOP/SEL LANES",
        Tone::Panel,
    ),
    b(
        0.00,
        0.53,
        0.715,
        0.12,
        "EDIT OPS (NORM/FADE/LOOP)",
        Tone::Accent,
    ),
    b(
        0.00,
        0.715,
        0.715,
        0.12,
        "PROPS: VOL/FINE/PAN/BITS",
        Tone::Panel,
    ),
    b(
        0.00,
        0.79,
        0.715,
        0.13,
        "STATS: LEN/PEAK/RMS/SEL",
        Tone::Panel,
    ),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.94, 0.715, 0.06, "STATUS BAR", Tone::Status),
];
static SAMPLE_ITEMS: &[HelpItem] = &[
    i("Sample header", "Sound Lab opens the sample designer; Starter Kit loads 28 sounds; Name, < >, Import WAV, New and Delete."),
    i("Waveform & lanes", "Top lane sets loop range by dragging; middle lane shows selection; drag waveform to select. Delete clears."),
    i("Edit operations", "Normalize, Reverse, Crop, Silence, Fade In/Out, Amp +/-, LoopSel and LoopOff act on the selection."),
    i("Sample parameters", "Name, Volume, Finetune, Panning, Relative Note, Loop mode and 8/16-bit Bits. Click a field and type digits."),
    i("Stats strip", "Frames, duration at C-4, peak/RMS/DC, zero crossings, loop details and selection percentage."),
    i("Sidebar", "Instruments, Mixer faders/M/S/MSTR and Inspector with Undo/Redo; help overlays without losing edits."),
    i("Status bar", "Live playhead on waveform; Space/PLAY previews selected sample; piano keys audition; loop/sel stats."),
];
static SAMPLE_KEYS: &[HelpKey] = &[
    k("Left / Right", "Previous / next sample"),
    k("Tab", "Next sample (or field)"),
    k("Delete", "Clear waveform selection"),
    k("Mouse drag", "Select range / drag loop lane"),
    k("Piano keys", "Preview selected sample"),
    k("Space", "Play / stop sample preview"),
    k("Ctrl+I", "Import WAV sample"),
    k("F3 / F4", "Instrument / Sample screen"),
    k("Ctrl+Z / Y", "Undo / redo any edit"),
];

static ORDERS_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.18,
        "TOP BAR / DECK / TABS",
        Tone::Header,
    ),
    b(0.00, 0.19, 0.32, 0.72, "ORDER LIST", Tone::Panel),
    b(0.34, 0.19, 0.32, 0.11, "NAME", Tone::Accent),
    b(0.34, 0.31, 0.32, 0.20, "TIMING/ENG", Tone::Panel),
    b(0.34, 0.52, 0.32, 0.12, "ORD ACTIONS", Tone::Accent),
    b(0.34, 0.65, 0.32, 0.15, "PAT + PLAY", Tone::Panel),
    b(0.34, 0.81, 0.32, 0.10, "EXPORT NOTES", Tone::Panel),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.94, 0.715, 0.06, "STATUS BAR", Tone::Status),
];
static ORDERS_ITEMS: &[HelpItem] = &[
    i("Top bar / deck / tabs", "Transport, engine badge, tabs and deck summary; F12 opens this Orders screen."),
    i("Order list", "Each slot shows order, pattern, rows and event count. * selected, > playing; click or wheel; scrollbar pages."),
    i("Name", "Song name and Rename Module button. XM/MOD store 20 chars; .loomtrak projects keep the full name."),
    i("Timing & engine", "Channels/Speed/BPM/Restart steppers; click the engine button (or top badge) to switch XM linear / PT Amiga."),
    i("Order actions", "+Ord / -Ord add or remove slots; Up/Down reorder; New creates a pattern; Exp MOD / Exp WAV open exporters."),
    i("Pattern + transport", "Order pattern assigns Pxx to the selected slot; Pattern rows changes by 4; Play Song/Pattern/From Cursor."),
    i("Engine & export notes", "MOD export: 4 channels, 31 samples, 64 rows, 8-bit samples, warnings for unsupported effects; limits clamp."),
    i("Sidebar", "Orders stay in the deck list and this F12 screen; sidebar shows Instruments, Mixer faders/M/S/MSTR and Inspector."),
    i("Status bar", "Hints and recent messages; right side shows selected order/pattern information."),
];
static ORDERS_KEYS: &[HelpKey] = &[
    k("Up / Down", "Select order (wraps)"),
    k("PgUp / PgDn", "Page orders"),
    k("Home / End", "First / last order"),
    k("Left / Right", "Previous / next pattern"),
    k("Insert/Delete", "Add / remove order"),
    k("Ctrl+Up/Down", "Move order earlier/later"),
    k("Space", "Play song / stop"),
    k("F5 / F6 / F7", "Song / pattern / from cursor"),
    k("Ctrl+M", "Export ProTracker MOD"),
];

static ARRANGER_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.19,
        "TOP BAR / DECK / TABS",
        Tone::Header,
    ),
    b(0.00, 0.20, 0.715, 0.10, "ARRANGER ACTIONS", Tone::Accent),
    b(
        0.00,
        0.31,
        0.715,
        0.55,
        "SLOTS x CHANNELS LANES",
        Tone::Panel,
    ),
    b(0.00, 0.87, 0.715, 0.06, "CHANNEL BAR", Tone::Accent),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.94, 0.715, 0.06, "STATUS BAR", Tone::Status),
];
static ARRANGER_ITEMS: &[HelpItem] = &[
    i("Top bar / deck / tabs", "Transport, song header, tabs and sidebar remain live while arranging; Ctrl+Shift+M opens Matrix."),
    i("Arranger actions", "+Slot/-Slot add/remove slots; Up/Down move; Pick edits selected cell; To Pat bakes slot; Save Proj writes .loomtrak."),
    i("Matrix grid", "Row = song slot/order, column = channel. Pxx slot's primary pattern; *Pxx borrowed pattern; OFF silenced. Red = playing."),
    i("Channel bar", "< > arrows, track click and thumb drag scroll 8 visible channels of up to 32; shared with the Pattern screen."),
    i("Sidebar", "Instruments, Mixer faders/M/S/MSTR and Inspector stay available; F1 help sits above and preserves edits."),
    i("Status bar", "Hints and messages; inspector shows selected slot, primary pattern, current lane and store format."),
];
static ARRANGER_KEYS: &[HelpKey] = &[
    k("Up / Down", "Select slot"),
    k("Left / Right", "Select channel (Tab too)"),
    k("Enter / click", "Pick lane source"),
    k("Delete", "Reset cell to Primary"),
    k("O", "Silence lane (OFF)"),
    k("U", "Bake To Pat (new pattern)"),
    k("Ins/Ctrl+Del", "Add / remove slot"),
    k("Ctrl+Up/Down", "Move slot"),
    k("Ctrl+Shift+S", "Save .loomtrak project"),
];

static JAM_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.20,
        "TOP BAR / DECK / TABS",
        Tone::Header,
    ),
    b(0.00, 0.21, 0.57, 0.72, "4x10 CLIP GRID", Tone::Panel),
    b(0.585, 0.21, 0.125, 0.68, "JAM", Tone::Accent),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.94, 0.715, 0.06, "STATUS BAR", Tone::Status),
];
static JAM_ITEMS: &[HelpItem] = &[
    i("Top bar / deck / tabs", "Transport, song header and tabs; Ctrl+J opens Jam from anywhere outside a dialog."),
    i("Clip grid", "40 clips/page = song orders/slots. Click queues the clip for the next pattern boundary; Shift+click launches now."),
    i("Jam panel", "STATE/CLIP/NEXT readout, PLAY/STOP, page << >>, scale lock/root/scale and current preview note; tips at the bottom."),
    i("Scale lock", "LOCK snaps piano-key previews to root + scale (Chromatic, Minor, Major, Dorian, Penta Min/Maj); octave is shared."),
    i("Sidebar & status", "Instruments, Mixer and Inspector stay live; status shows hints and selected clip/scale summary."),
];
static JAM_KEYS: &[HelpKey] = &[
    k("Space", "Play selected / stop Jam"),
    k("Enter", "Launch selected clip"),
    k("Left / Right", "Previous / next page"),
    k("Up / Down", "Select clip"),
    k("Click / Shift", "Queue / launch immediately"),
    k("Piano keys", "Preview in scale (LOCK)"),
    k("Ctrl+J", "Open Live Jam"),
];

static VIS_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.20,
        "TOP BAR / DECK / TABS",
        Tone::Header,
    ),
    b(0.00, 0.21, 0.715, 0.34, "CHANNEL SCOPES", Tone::Panel),
    b(0.00, 0.56, 0.345, 0.37, "SPECTRUM", Tone::Good),
    b(0.348, 0.56, 0.152, 0.37, "STEREO", Tone::Accent),
    b(0.503, 0.56, 0.212, 0.37, "CRT DISPLAY + SKIN", Tone::Accent),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.94, 0.715, 0.06, "STATUS BAR", Tone::Status),
];
static VIS_ITEMS: &[HelpItem] = &[
    i("Top bar / deck / tabs", "Transport and song header. Click the deck SCOPE box to flip it to a mini spectrum; Ctrl+K opens this screen."),
    i("Channel scopes", "Triggered oscilloscope per channel (post volume, auto-gain). Click to mute/unmute; the cursor channel has a brighter frame."),
    i("Spectrum", "40 LED bars, 30 Hz-18 kHz (2048-point FFT, +3 dB/oct tilt) with falling white peak caps."),
    i("Stereo", "Mid/side vectorscope: mono is a vertical line, wide stereo spreads out. COR: +1 mono, 0 wide, -1 out of phase."),
    i("CRT display + skin", "OFF/CLEAN/ARCADE presets, then CURVE, SCAN, GLOW, MASK, VIGN and TRAIL (phosphor trails). SKIN < > picks a colour theme. Both are saved."),
    i("Sidebar", "Instruments, Mixer and Inspector stay live; the Inspector shows the CRT output size and stereo correlation."),
    i("Status bar", "Hints and messages; CRT and skin changes report the active look here."),
];
static VIS_KEYS: &[HelpKey] = &[
    k("Ctrl+K", "Open the Visualizer"),
    k("Ctrl+G", "Cycle CRT OFF/CLEAN/ARCADE"),
    k("Ctrl+Shift+G", "Cycle colour skins"),
    k("Click scope", "Mute / unmute channel"),
    k("- / + / bar", "Adjust a CRT setting"),
    k("F5 / F8", "Play song / stop"),
];

static BEAT_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.26,
        "TOP BAR / DECK / TABS",
        Tone::Header,
    ),
    b(0.00, 0.27, 0.715, 0.055, "KIT / SWING / BARS", Tone::Accent),
    b(0.00, 0.33, 0.715, 0.33, "STEP GRID", Tone::Panel),
    b(0.00, 0.67, 0.385, 0.30, "VOICE KNOBS", Tone::Good),
    b(0.39, 0.67, 0.325, 0.30, "PATTERNS", Tone::Accent),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.97, 0.715, 0.03, "STATUS BAR", Tone::Status),
];
static BEAT_ITEMS: &[HelpItem] = &[
    i("Top bar / deck / tabs", "Transport and song header. Ctrl+Shift+B opens BEAT from any screen; F6 plays the pattern."),
    i("Kit / swing / bars", "Kits re-render all ten BT instruments. SWING writes EDx note delays on off-beat steps; STEP sets rows per step."),
    i("Step grid", "Click a step: on, accent, off. Shift+click toggles accent. M/S mute or solo the voice's lane channel."),
    i("Voice knobs", "Tune, decay, tone, snappy, click, drive and level of the selected voice; GRIT crunches the whole kit."),
    i("Patterns", "Six presets plus genre-aware RANDOMIZE (house, hip hop, electro, breaks). ALL BARS repeats edits in every bar."),
    i("Sidebar", "The BT instruments appear in the instrument list; the mixer shows the drum lanes (CH shown in LANES)."),
    i("Status bar", "Hints, and kit / swing / step length on the right."),
];
static BEAT_KEYS: &[HelpKey] = &[
    k("Ctrl+Shift+B", "Open the BEAT drum machine"),
    k("Arrows", "Move the step cursor"),
    k("Space / A", "Toggle step / accent"),
    k("Tab  - / +", "Pick and turn a knob"),
    k("K  [ ]", "Next kit, swing down/up"),
    k("1-6  R  G", "Preset, randomize, style"),
    k("M / S", "Mute / solo the voice lane"),
    k("PgUp / PgDn", "Previous / next bar"),
    k("Del  Shift+Del", "Clear voice / all steps"),
];
static ACID_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.26,
        "TOP BAR / DECK / TABS",
        Tone::Header,
    ),
    b(0.00, 0.27, 0.715, 0.035, "CHANNEL / PRESETS", Tone::Panel),
    b(0.00, 0.31, 0.715, 0.22, "STEP GRID", Tone::Good),
    b(
        0.00,
        0.535,
        0.715,
        0.11,
        "UP DOWN ACC SLIDE GATE",
        Tone::Accent,
    ),
    b(0.00, 0.652, 0.715, 0.033, "BUTTONS", Tone::Panel),
    b(0.00, 0.69, 0.715, 0.155, "KNOBS", Tone::Accent),
    b(0.00, 0.85, 0.715, 0.085, "SCOPE / LEGEND", Tone::Good),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.94, 0.715, 0.06, "STATUS BAR", Tone::Status),
];
static ACID_ITEMS: &[HelpItem] = &[
    i("Top bar / deck / tabs", "Transport and song header; the ACID tab or Ctrl+Shift+A opens this screen."),
    i("Channel / presets", "Pick the pattern channel and ACID-1 instrument, load a preset or the DEMO line."),
    i("Step grid", "16 steps per page (up to 32). Click a cell to set the note; it is written into the pattern at once."),
    i("Up / down / acc / slide / gate", "Toggle octave up/down, accent (volume column 40), slide (3xx glide) and gate (note or rest)."),
    i("Buttons", "RANDOMIZE in the chosen scale, CLEAR, LEN, transpose, PLAY and REC (records knob moves as effects)."),
    i("Knobs", "TUNE, CUTOFF, RESO, ENV MOD, DECAY, ACCENT, DIST, GATE, WAVE. Drag, scroll or use the -/+ bars."),
    i("Scope / legend", "Live output of the synth channel plus the pattern mapping cheat sheet."),
    i("Sidebar", "Instruments, Mixer and Inspector stay live; the Inspector counts notes, accents and slides."),
    i("Status bar", "Hints and the value of the knob you last touched."),
];
static ACID_KEYS: &[HelpKey] = &[
    k("Ctrl+Shift+A", "Open the Acid Lab"),
    k("Piano keys", "Set step note and advance"),
    k("Up/Dn, Sh+Up/Dn", "Semitone / octave up-down"),
    k("A / L / Del", "Accent / slide / rest"),
    k("Tab / - / =", "Select and turn a knob"),
    k("F / [ / ]", "Randomize / step length"),
    k("PgUp / PgDn", "Transpose the line"),
    k("Space / K", "Play-stop / record knobs"),
];

static HELP_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.19,
        "TOP BAR / DECK / TABS",
        Tone::Header,
    ),
    b(0.00, 0.20, 0.32, 0.72, "GLOBAL KEYS", Tone::Panel),
    b(0.34, 0.20, 0.32, 0.72, "PATTERN KEYS", Tone::Panel),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.94, 0.715, 0.06, "STATUS BAR", Tone::Status),
];
static HELP_ITEMS: &[HelpItem] = &[
    i("Top bar / tabs", "MANUAL is this full cheat-sheet screen; click tabs or press F2-F4/F12 to return to editors."),
    i("Left columns", "Global keys, mouse/window tips, Mixer/MSTR, block tips and engine/export notes; scroll down for more sections."),
    i("Right columns", "Pattern editor keys, piano mapping, volume-column commands, effect letters, Live Jam and sample operations."),
    i("Sidebar", "Instruments, Mixer and Inspector remain visible on the manual screen; contextual help overlays above it."),
    i("Status bar", "Hints and messages. Press F1 or `? HELP` on any screen/dialog for the visual contextual guide."),
];
static HELP_KEYS: &[HelpKey] = &[
    k("F1", "Contextual visual help"),
    k("Ctrl+T", "LoomTrak Academy tour"),
    k("F2/F3/F4", "Pattern / Instr / Sample"),
    k("F12", "Orders & song settings"),
    k("F9/F10/F11", "Open / Save XM / Export WAV"),
    k("Ctrl+Shift+S", "Save .loomtrak project"),
    k("Ctrl+M", "Export ProTracker MOD"),
    k("Esc", "Stop / close / back to Pattern"),
    k("Ctrl+Shift+W/R", "Pattern WAV / rescan MIDI"),
];

static TUTORIAL_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        0.715,
        0.19,
        "TOP BAR / DECK / TABS",
        Tone::Header,
    ),
    b(
        0.00,
        0.20,
        0.715,
        0.64,
        "LESSON / TRY IT / KEYS",
        Tone::Panel,
    ),
    b(
        0.00,
        0.85,
        0.715,
        0.08,
        "PREV / NEXT / OPEN / EXIT",
        Tone::Accent,
    ),
    b(0.715, 0.00, 0.285, 0.93, "SIDEBAR", Tone::Sidebar),
    b(0.00, 0.94, 0.715, 0.06, "STATUS BAR", Tone::Status),
];
static TUTORIAL_ITEMS: &[HelpItem] = &[
    i("Top bar / deck / tabs", "Transport and editors stay reachable; Ctrl+T returns to the tour at the same lesson."),
    i("Lesson card", "Title, explanation, TRY IT checklist and KEYS strip. OPEN jumps to the editor the lesson describes."),
    i("Footer controls", "PREV/NEXT move lessons, OPEN <screen> opens the linked editor, EXIT TOUR (Esc) returns to Pattern."),
    i("Sidebar", "Instruments, Mixer and Inspector remain live; F1 opens contextual help for this lesson."),
    i("Status bar", "Hints and lesson navigation reminders; tutorial progress is remembered while LoomTrak stays open."),
];
static TUTORIAL_KEYS: &[HelpKey] = &[
    k("Ctrl+T", "Open / return / close tour"),
    k("Left / Right", "Previous / next lesson"),
    k("Enter / Space", "Next lesson"),
    k("Home / End", "First / last lesson"),
    k("Esc", "Exit tour to Pattern"),
    k("F1", "Contextual help for this screen"),
];

// ---------------------------------------------------------------------------
// Dialog topics
// ---------------------------------------------------------------------------

static FILE_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        1.00,
        0.12,
        "MODAL HEADER + ? HELP",
        Tone::Header,
    ),
    b(0.00, 0.14, 1.00, 0.10, "CURRENT DIRECTORY", Tone::Accent),
    b(0.00, 0.26, 0.90, 0.40, "FILE LIST + SCROLLBAR", Tone::Panel),
    b(0.00, 0.68, 0.75, 0.11, "FILENAME FIELD", Tone::Panel),
    b(0.00, 0.81, 1.00, 0.08, "HINT / ERROR", Tone::Panel),
    b(
        0.00,
        0.90,
        1.00,
        0.10,
        "UP / CONFIRM / CANCEL",
        Tone::Accent,
    ),
];
static FILE_ITEMS: &[HelpItem] = &[
    i("Header", "Title tells you the mode (open, save, export, import). `?` or F1 opens this help; F1/Esc closes help only."),
    i("Current directory", "Shows the folder being browsed. Up button or Backspace moves to the parent directory."),
    i("File list", "Directories show [DIR]; xm/mod/s3m/it/loomtrak or wav files by mode. Click or use arrows/PgUp/PgDn; scrollbar drags."),
    i("Filename field", "Save/export modes: press Tab to focus, type the filename; Tab returns to the list; existing files ask to overwrite."),
    i("Hint / error", "Contextual instructions or validation error. Check the target folder and filename extension."),
    i("Footer buttons", "Up goes to parent; confirm button (Open/Import/Save/Export) or Enter executes; Cancel or Esc closes."),
];
static FILE_KEYS: &[HelpKey] = &[
    k("Enter", "Confirm selected file / name"),
    k("Esc", "Cancel dialog"),
    k("Up / Down", "Move selection / focus"),
    k("PgUp / PgDn", "Page file list"),
    k("Home / End", "First / last entry"),
    k("Backspace", "Parent folder / delete char"),
    k("Tab", "Switch list / filename"),
    k("Click / wheel", "Select / scroll files"),
];

static FX_BLOCKS: &[HelpBlock] = &[
    b(0.00, 0.00, 1.00, 0.11, "FX ASSIST HEADER + ?", Tone::Header),
    b(0.00, 0.13, 0.36, 0.67, "EFFECT CATALOG", Tone::Panel),
    b(0.38, 0.13, 0.62, 0.17, "EFFECT INFO + CELL", Tone::Panel),
    b(0.38, 0.31, 0.62, 0.33, "SLIDERS / -+ / CHIPS", Tone::Accent),
    b(0.38, 0.65, 0.62, 0.15, "PRESETS + RESULT", Tone::Panel),
    b(
        0.00,
        0.82,
        1.00,
        0.18,
        "APPLY / +NEXT / CLEAR / CLOSE",
        Tone::Header,
    ),
];
static FX_ITEMS: &[HelpItem] = &[
    i("Header", "Shows target pattern, row and channel; `?` or F1 opens this help without changing the cell."),
    i("Effect catalog", "All 38 XM effects by category (colored bars). Selected item yellow; Up/Down/PgUp/PgDn/Home/End or click."),
    i("Effect info / cell", "Effect code, name, category, description and the exact hex byte that will be written to the cell."),
    i("Controls", "Tab selects a parameter; Left/Right, -/+, sliders, wheel and fraction chips (keys 1-5) set it; RESULT updates live."),
    i("Presets & result", "Quick presets for common effects. RESULT explains the parameter in plain language; TARGET confirms destination."),
    i("Footer actions", "Enter/APPLY writes and closes; Shift+Enter/APPLY+NEXT writes and advances one row; CLEAR FX empties; Esc cancels."),
];
static FX_KEYS: &[HelpKey] = &[
    k("Enter", "Apply and close"),
    k("Shift+Enter", "Apply and next row"),
    k("Up / Down", "Choose effect"),
    k("Tab", "Next parameter"),
    k("Left / Right", "Adjust parameter"),
    k("1-5", "Quick fraction values"),
    k("Wheel", "Adjust active control"),
    k("Esc", "Cancel without writing"),
];

static TOOLS_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        1.00,
        0.12,
        "PATTERN TOOLS HEADER + ?",
        Tone::Header,
    ),
    b(0.00, 0.14, 0.32, 0.68, "TOOL LIST", Tone::Panel),
    b(0.34, 0.14, 0.66, 0.50, "TOOL INFO + PARAMS", Tone::Panel),
    b(0.34, 0.65, 0.66, 0.12, "SELECTION REQUIRED", Tone::Accent),
    b(0.00, 0.80, 1.00, 0.20, "APPLY / CLOSE", Tone::Header),
];
static TOOLS_ITEMS: &[HelpItem] = &[
    i("Header", "Shows the selected block size (rows x channels) or NO SELECTION; `?` or F1 opens this help."),
    i("Tool list", "Fill Down, Reverse, Fade Out, Fade In, Echo, Log Interp. Click or Up/Down/PgUp/PgDn/Home/End to choose."),
    i("Tool detail", "Description, current selection bounds and parameters (end row, echo offset/copies/decay, fade curve, etc.)."),
    i("Selection required", "Every tool operates on a Pattern block selection: close help, Esc, then Shift+Arrows in Pattern."),
    i("Footer actions", "APPLY/Enter runs on the selection (undo with Ctrl+Z); CLOSE/Esc cancels; Tab selects params, Left/Right adjusts."),
];
static TOOLS_KEYS: &[HelpKey] = &[
    k("Up / Down", "Choose tool"),
    k("Tab", "Next parameter"),
    k("Left / Right", "Adjust parameter"),
    k("Enter", "Apply to selection"),
    k("Esc", "Close without applying"),
];

static LAB_BLOCKS: &[HelpBlock] = &[
    b(0.00, 0.00, 1.00, 0.10, "SOUND LAB HEADER + ?", Tone::Header),
    b(0.00, 0.12, 0.26, 0.72, "PRESET TABS", Tone::Panel),
    b(
        0.28,
        0.12,
        0.72,
        0.22,
        "WAVEFORM + LOOP/1-SHOT",
        Tone::Panel,
    ),
    b(
        0.28,
        0.35,
        0.72,
        0.07,
        "TARGET + MIDI PREVIEW",
        Tone::Accent,
    ),
    b(
        0.28,
        0.43,
        0.72,
        0.39,
        "PARAMETERS (CHIP PAGES)",
        Tone::Panel,
    ),
    b(
        0.00,
        0.83,
        1.00,
        0.11,
        "PREVIEW/ADD/REPLACE/RESEED/CLOSE",
        Tone::Header,
    ),
];
static LAB_ITEMS: &[HelpItem] = &[
    i("Header", "Model (SYNTH/DRUM/FX/CHIP), preset number/name and target instrument/sample; `?` or F1 opens help."),
    i("Preset list", "SYNTH/DRUM/FX/CHIP tabs (click or PgUp/PgDn) over that type's presets; Up/Down/Home/End or click loads one."),
    i("Waveform preview", "Live waveform, frames and LOOP/ONE-SHOT. CHIP adds the loop range, a 2-cycle zoom and C-4 tuning (REL +24, FT)."),
    i("Target + MIDI preview", "Shows Add sample slot/count and Replace target sample; MIDI/Launchkey notes audition while open; note-off stops."),
    i("Parameters", "Tab picks a control; Left/Right or -/+ adjusts (Shift = 5x). CHIP: NES/SID/wavetable voice on TONE/ENV/FILTER/MOD pages."),
    i("Footer actions", "Space previews; Enter adds to target instrument; Shift+Enter overwrites selected sample; R reseeds; Esc closes. Errors inline."),
];
static LAB_KEYS: &[HelpKey] = &[
    k("Up / Down", "Previous / next preset"),
    k("PgUp / PgDn", "Previous / next sound type"),
    k("Tab", "Next parameter (flips pages)"),
    k("Left / Right", "Adjust (Shift = 5x)"),
    k("Space", "Preview raw sample"),
    k("Enter", "Add sample to instrument"),
    k("Shift+Enter", "Replace selected sample"),
    k("R", "Reseed noise source"),
    k("Esc", "Close Sound Lab"),
];
static LAB_SUMMARY: &str = "Design a sample offline with Synth, Drum, FX or Chip (NES, C64 SID, wavetable) models, audition it via preview or MIDI, then add or replace it.";

static WAV_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        1.00,
        0.12,
        "EXPORT WAV HEADER + ?",
        Tone::Header,
    ),
    b(0.00, 0.14, 1.00, 0.18, "FILE + STATUS", Tone::Panel),
    b(0.00, 0.34, 1.00, 0.18, "SEGMENTED PROGRESS", Tone::Accent),
    b(
        0.00,
        0.54,
        1.00,
        0.25,
        "DETAIL + MIXDOWN NOTES",
        Tone::Panel,
    ),
    b(0.00, 0.82, 1.00, 0.15, "CANCEL EXPORT / Esc", Tone::Header),
];
static WAV_ITEMS: &[HelpItem] = &[
    i("Header", "EXPORTING WAV title and `?` help; Esc also cancels the render when help is closed."),
    i("File + status", "Destination filename and phase: offline 44.1 kHz mixdown, extended/looped render, or Cancelling."),
    i("Progress bar", "36 segments fill as frames render; extended mode switches on if a looping song passes the estimate."),
    i("Detail + notes", "Percent, rendered vs estimated seconds (or 600 s safety cap). Export captures current master, faders, mute and solo."),
    i("Cancel", "CANCEL EXPORT/Esc stops safely: any existing destination file is untouched and temporary .part files are removed."),
];
static WAV_KEYS: &[HelpKey] = &[
    k("Esc", "Cancel export"),
    k("Click cancel", "Stop rendering safely"),
    k("F11", "Start another export later"),
];

static LANE_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        1.00,
        0.12,
        "LANE SOURCE HEADER + ?",
        Tone::Header,
    ),
    b(0.00, 0.14, 1.00, 0.13, "CURRENT LANE", Tone::Accent),
    b(
        0.00,
        0.29,
        1.00,
        0.52,
        "PRIMARY / OFF / PATTERNS",
        Tone::Panel,
    ),
    b(
        0.00,
        0.83,
        1.00,
        0.11,
        "ENTER CHOOSE / ESC CANCEL",
        Tone::Header,
    ),
];
static LANE_ITEMS: &[HelpItem] = &[
    i("Header", "Shows which song slot and channel lane is being edited; `?` or F1 opens help."),
    i("Current lane", "Your current source for this cell: PRIMARY (slot's main pattern), OFF (silence), or a borrowed Pxx pattern."),
    i("Source list", "PRIMARY, OFF, then every pattern with row/event counts. Click or arrows/PgUp/PgDn/Home/End; scrollbar drags."),
    i("Footer", "Enter or click chooses the highlighted source and closes; Esc or CANCEL closes without changing. XM/MOD flatten lanes."),
];
static LANE_KEYS: &[HelpKey] = &[
    k("Up / Down", "Move selection"),
    k("PgUp / PgDn", "Page list"),
    k("Home / End", "First / last choice"),
    k("Enter / click", "Choose source"),
    k("Esc", "Cancel without change"),
];
static LANE_SUMMARY: &str = "Pick which pattern feeds one channel lane in a song slot. Overrides are stored in .loomtrak projects; XM/MOD saves flatten them.";

static INFO_BLOCKS: &[HelpBlock] = &[
    b(0.00, 0.00, 1.00, 0.11, "SONG INFO HEADER + ?", Tone::Header),
    b(
        0.00,
        0.13,
        1.00,
        0.28,
        "NAME / AUTHOR / FORMAT / SOURCE / FILE",
        Tone::Panel,
    ),
    b(
        0.00,
        0.42,
        1.00,
        0.40,
        "ENGINE / TIMING / STRUCTURE / CONTENT / LENGTH",
        Tone::Panel,
    ),
    b(
        0.00,
        0.84,
        1.00,
        0.16,
        "RENAME NAME / EDIT AUTHOR / CLOSE",
        Tone::Header,
    ),
];
static INFO_ITEMS: &[HelpItem] = &[
    i("Header", "SONG INFO overview and `?` help; opens with I or a click on the song name in the top bar."),
    i("Identity", "Name, Author/Tracker, Format, Source path and file size/state. XM/MOD store 20-char name and tracker fields."),
    i("Music stats", "Engine, channels/ticks/BPM, patterns used/orders/restart, instruments/samples/overrides and estimated length."),
    i("Footer actions", "Rename Name (N) and Edit Author (T) open text prompts; Close (Esc/Enter/Space) returns to the screen."),
];
static INFO_KEYS: &[HelpKey] = &[
    k("N", "Rename module"),
    k("T", "Edit author/tracker"),
    k("Esc/Enter/Space", "Close Song Info"),
    k("I", "Open Song Info"),
];

static AUDIO_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        1.00,
        0.11,
        "AUDIO MONITOR HEADER + ?",
        Tone::Header,
    ),
    b(0.00, 0.13, 1.00, 0.16, "DSP LOAD / OUT PEAK", Tone::Panel),
    b(
        0.00,
        0.31,
        1.00,
        0.23,
        "LIMITER STATUS / COUNTERS",
        Tone::Accent,
    ),
    b(
        0.00,
        0.56,
        1.00,
        0.27,
        "LIMITER / CEILING / MSTR / RESET",
        Tone::Panel,
    ),
    b(0.00, 0.85, 1.00, 0.15, "ADVICE + CLOSE", Tone::Header),
];
static AUDIO_ITEMS: &[HelpItem] = &[
    i("Header", "AUDIO MONITOR & LIMITER opens from the right-sidebar AUDIO strip (or `--dialog audio`); `?` or F1 opens this help."),
    i("DSP & peak meters", "DSP: engine render time / audio buffer (green/yellow/red by load). PEAK: held pre-limiter peak, refreshed 8x/s; green while the limiter protects, yellow if bypassed, red on hard clips."),
    i("Protection & counters", "Limiter ON/OFF, ceiling, live gain reduction. L counts frames above the ceiling while limiting; C counts frames over 0 dBFS hard-clamped while bypassed."),
    i("Settings", "Toggle limiter (L), pick ceiling -0.2 / -1 / -3 / -6 dBFS, lower master by 5% manually (M), or reset counters (R)."),
    i("Advice + close", "Warnings flag hard clips, high DSP load or heavy limiting; Esc, Enter or CLOSE returns to the screen."),
];
static AUDIO_KEYS: &[HelpKey] = &[
    k("L", "Toggle limiter on / off"),
    k("Left / Right", "Cycle ceiling preset"),
    k("M", "Lower master volume 5%"),
    k("R", "Reset limiter/clip counters"),
    k("Esc / Enter", "Close audio monitor"),
    k("F1 / ?", "Contextual help"),
];

static MASTER_FX_BLOCKS: &[HelpBlock] = &[
    b(
        0.00,
        0.00,
        1.00,
        0.06,
        "MASTER FX RACK HEADER + ?",
        Tone::Header,
    ),
    b(
        0.00,
        0.07,
        1.00,
        0.06,
        "RACK ON/BYPASS + CHAIN + OUT",
        Tone::Accent,
    ),
    b(0.00, 0.14, 1.00, 0.06, "PRESETS 1-6", Tone::Sidebar),
    b(0.00, 0.21, 0.49, 0.21, "FILTER", Tone::Panel),
    b(0.51, 0.21, 0.49, 0.21, "CRUSHER", Tone::Panel),
    b(0.00, 0.44, 0.49, 0.35, "DELAY", Tone::Panel),
    b(0.51, 0.44, 0.49, 0.35, "REVERB", Tone::Panel),
    b(
        0.00,
        0.81,
        1.00,
        0.19,
        "TEMPO INFO + KEYS + CLOSE",
        Tone::Header,
    ),
];
static MASTER_FX_ITEMS: &[HelpItem] = &[
    i("Header", "Opens with Ctrl+B or the FX button on the mixer MSTR row (lit green while the rack colours the sound)."),
    i("Rack + chain", "RACK ON/BYPASS switches the whole chain. Click a chain box to toggle that module; OUT shows the output peak."),
    i("Presets", "INIT (all off), LO-FI, DUB DELAY, BIG HALL, TELEPHONE and 8-BIT. Keys 1-6 load them; edit freely afterwards."),
    i("Filter", "Resonant state-variable LP / HP / BP. CUTOFF sweeps 20 Hz-20 kHz; RESO adds a peak. Changes glide, no clicks."),
    i("Crusher", "BITS quantises (1-16 bit), RATE holds samples (1/N rate) for aliasing grit, MIX blends with the dry signal."),
    i("Delay", "TIME syncs to BPM (1/32..1/2, dotted, triplet) or FREE ms. FDBK max 90%, DAMP darkens, PING bounces L/R."),
    i("Reverb", "Freeverb-style hall: SIZE (decay), DAMP (high cut), PRE delay 0-100 ms and MIX (50% = dry and wet full)."),
    i("Info + keys", "Shows beat/delay length. The rack runs before the limiter on live output and every WAV export; projects save it."),
];
static MASTER_FX_KEYS: &[HelpKey] = &[
    k("Up / Down", "Select parameter row"),
    k("Left / Right", "Adjust (Shift = bigger steps)"),
    k("Space", "Selected module on / off"),
    k("F / C / D / R", "Filter/Crusher/Delay/Reverb"),
    k("B", "Bypass the whole rack"),
    k("1-6", "Load a preset"),
    k("Esc / Enter", "Close the rack"),
    k("Ctrl+B", "Open Master FX"),
    k("F1 / ?", "Contextual help"),
];

static CONFIRM_BLOCKS: &[HelpBlock] = &[
    b(0.00, 0.00, 1.00, 0.16, "CONFIRM HEADER + ?", Tone::Header),
    b(
        0.00,
        0.20,
        1.00,
        0.44,
        "QUESTION / CONSEQUENCE",
        Tone::Panel,
    ),
    b(
        0.00,
        0.70,
        1.00,
        0.20,
        "YES [Enter/Y] / NO [Esc/N]",
        Tone::Accent,
    ),
];
static CONFIRM_ITEMS: &[HelpItem] = &[
    i("Header / `?`", "Title of the confirmation; `?` or F1 opens this help while keeping the question open underneath."),
    i("Message", "Read the consequence: discarding unsaved changes, overwriting a file, deleting a sample, or replacing instruments."),
    i("Buttons", "Yes/Enter/Y confirms; No/Esc/N/Backspace cancels. Clicking a button works too."),
];
static CONFIRM_KEYS: &[HelpKey] = &[
    k("Enter / Y", "Confirm action"),
    k("Esc / N", "Cancel action"),
    k("?", "Open this help"),
];

static PROMPT_BLOCKS: &[HelpBlock] = &[
    b(0.00, 0.00, 1.00, 0.16, "PROMPT HEADER + ?", Tone::Header),
    b(
        0.00,
        0.20,
        1.00,
        0.24,
        "TEXT INPUT FIELD + CURSOR",
        Tone::Accent,
    ),
    b(0.00, 0.48, 1.00, 0.16, "COUNT / MAX / HELP", Tone::Panel),
    b(
        0.00,
        0.70,
        1.00,
        0.20,
        "OK [Enter] / CANCEL [Esc]",
        Tone::Header,
    ),
];
static PROMPT_ITEMS: &[HelpItem] = &[
    i("Header", "Names what is being renamed (module, instrument, sample, author/tracker); `?` opens this help."),
    i("Input", "Type characters; Backspace deletes; Space inserts a space; yellow cursor marks the next position."),
    i("Counter / help", "Shows current length / maximum characters and what the field stores (XM 20 chars, .loomtrak full text)."),
    i("Buttons", "OK/Enter commits the new name and closes; Cancel/Esc discards and keeps the old value."),
];
static PROMPT_KEYS: &[HelpKey] = &[
    k("Type", "Enter new text"),
    k("Backspace", "Delete last character"),
    k("Enter", "Commit and close"),
    k("Esc", "Cancel without change"),
    k("?", "Open this help"),
];

static MESSAGE_BLOCKS: &[HelpBlock] = &[
    b(0.00, 0.00, 1.00, 0.16, "MESSAGE HEADER + ?", Tone::Header),
    b(
        0.00,
        0.20,
        1.00,
        0.44,
        "MESSAGE / CONVERSION NOTES",
        Tone::Panel,
    ),
    b(0.00, 0.70, 1.00, 0.20, "OK [Enter/Space/Esc]", Tone::Accent),
];
static MESSAGE_ITEMS: &[HelpItem] = &[
    i("Header", "Title of the information or error message; `?` or F1 opens this help without dismissing it."),
    i("Message body", "Explains a result, save/export detail, conversion warning or error. Red text marks errors; wrapped lines read in order."),
    i("OK button", "Enter, Space or Esc closes the message; clicking OK works too. Read warnings before continuing."),
];
static MESSAGE_KEYS: &[HelpKey] = &[
    k("Enter/Space/Esc", "Close message"),
    k("?", "Open this help"),
];

// ---------------------------------------------------------------------------
// Topic lookup
// ---------------------------------------------------------------------------

static FILE_OPEN_SUMMARY: &str = "Pick an XM, MOD, S3M, IT or .loomtrak file to load. S3M/IT are converted on load and save as XM. Folders open with Enter or click; unsaved changes are confirmed first.";
static FILE_SAVE_SUMMARY: &str = "Save the song as standard FastTracker II XM 1.04. Enter a filename; saving over an existing file asks for confirmation.";
static FILE_PROJECT_SUMMARY: &str = "Save a native .loomtrak project containing the XM data plus the non-destructive Song Arranger matrix.";
static FILE_WAV_SUMMARY: &str = "Choose the destination filename for a 44.1 kHz 16-bit stereo WAV mixdown. Rendering runs on a background thread with progress.";
static FILE_PATTERN_WAV_SUMMARY: &str = "Export only the currently selected pattern/order slot as a 44.1 kHz stereo WAV once, using the live master, faders, mute and solo; other orders and arranger lanes are ignored.";
static FILE_MOD_SUMMARY: &str = "Choose the destination filename for a 4-channel ProTracker MOD export. Conversion limits and warnings are reported afterwards.";
static FILE_IMPORT_SUMMARY: &str = "Pick a WAV file to import into the selected instrument as a new sample. Supports 8/16/24/32-bit PCM and float, mono or stereo.";

pub fn topic(target: HelpTarget) -> HelpTopic {
    match target {
        HelpTarget::Pattern => HelpTopic {
            title: "PATTERN EDITOR",
            tagline: "Compose patterns by step or live recording",
            summary: "Write notes row by row or live-record while playing. EDIT (amber border) enters notes while stopped; REC (red border) captures MIDI/keyboard notes at the playhead.",
            blocks: PATTERN_BLOCKS,
            items: PATTERN_ITEMS,
            keys: PATTERN_KEYS,
        },
        HelpTarget::Instrument => HelpTopic {
            title: "INSTRUMENT EDITOR",
            tagline: "Shape volume/panning envelopes and sample maps",
            summary: "Define instrument behaviour: envelope points and flags, vibrato, 96-note sample map and up to 16 samples with the Starter Kit and Sound Lab one click away.",
            blocks: INSTRUMENT_BLOCKS,
            items: INSTRUMENT_ITEMS,
            keys: INSTRUMENT_KEYS,
        },
        HelpTarget::Sample => HelpTopic {
            title: "SAMPLE EDITOR",
            tagline: "View, trim, loop and process audio samples",
            summary: "Inspect the waveform, drag selection and loop ranges, apply destructive edits with undo, and tune playback properties for the selected sample.",
            blocks: SAMPLE_BLOCKS,
            items: SAMPLE_ITEMS,
            keys: SAMPLE_KEYS,
        },
        HelpTarget::Orders => HelpTopic {
            title: "ORDERS & SONG SETTINGS",
            tagline: "Arrange the order list and song header",
            summary: "Build the song sequence, assign patterns, tune channels/speed/BPM/restart, switch the period engine and launch exports from one screen.",
            blocks: ORDERS_BLOCKS,
            items: ORDERS_ITEMS,
            keys: ORDERS_KEYS,
        },
        HelpTarget::Arranger => HelpTopic {
            title: "SONG ARRANGER / MATRIX",
            tagline: "Layer patterns per channel without duplicating them",
            summary: "Every slot (song row) has one lane per channel: use the slot's primary pattern, borrow another pattern, or silence the lane. Lanes play in Song, Jam and WAV; .loomtrak keeps them.",
            blocks: ARRANGER_BLOCKS,
            items: ARRANGER_ITEMS,
            keys: ARRANGER_KEYS,
        },
        HelpTarget::Jam => HelpTopic {
            title: "LIVE JAM",
            tagline: "Launch and queue clips on the fly",
            summary: "A clip is an order/slot. Queue clips to switch at the next pattern boundary or launch immediately; add optional scale lock to play in key. Mute/solo and mixer faders stay live.",
            blocks: JAM_BLOCKS,
            items: JAM_ITEMS,
            keys: JAM_KEYS,
        },
        HelpTarget::HelpScreen => HelpTopic {
            title: "MANUAL / KEY REFERENCE",
            tagline: "Full-screen cheat sheet for LoomTrak",
            summary: "The MANUAL tab keeps the complete keyboard, mouse, effect and engine reference on one page. For task-specific guidance, press F1 anywhere for the visual contextual help.",
            blocks: HELP_BLOCKS,
            items: HELP_ITEMS,
            keys: HELP_KEYS,
        },
        HelpTarget::Tutorial => HelpTopic {
            title: "GUIDED TUTORIAL",
            tagline: "LoomTrak Academy in 10 short lessons",
            summary: "Interactive lessons cover transport, editing, blocks, FX Assist, instruments/samples, Orders/Arranger, Live Jam/mixer, files/export and the dual engine. OPEN buttons jump straight to each editor.",
            blocks: TUTORIAL_BLOCKS,
            items: TUTORIAL_ITEMS,
            keys: TUTORIAL_KEYS,
        },
        HelpTarget::Visualizer => HelpTopic {
            title: "VISUALIZER & CRT",
            tagline: "Watch every channel glow",
            summary: "Triggered oscilloscopes for every channel, an LED spectrum analyzer with peak hold, a stereo vectorscope with phase correlation, and the CRT and colour skin controls. Ctrl+G cycles the CRT look, Ctrl+Shift+G the skin, from any screen.",
            blocks: VIS_BLOCKS,
            items: VIS_ITEMS,
            keys: VIS_KEYS,
        },
        HelpTarget::Beat => HelpTopic {
            title: "BEAT LAB DRUM MACHINE",
            tagline: "Program drums on a 16-step grid",
            summary: "Synthesized analog-style drums on a 16-step grid. Every step is a C-4 note of a BT drum instrument on the drum lanes, so beats save and export like any pattern.",
            blocks: BEAT_BLOCKS,
            items: BEAT_ITEMS,
            keys: BEAT_KEYS,
        },
        HelpTarget::Acid => HelpTopic {
            title: "ACID LAB",
            tagline: "ACID-1 live bass synth + 16-step line",
            summary: "Live mono bass synth: saw/square into a resonant 4-pole filter with envelope, accent and slide. Steps land in the pattern, so mixer, FX rack and WAV export hear it.",
            blocks: ACID_BLOCKS,
            items: ACID_ITEMS,
            keys: ACID_KEYS,
        },
        HelpTarget::FileOpen => HelpTopic {
            title: "OPEN MODULE / PROJECT",
            tagline: "Load XM, MOD, S3M, IT or .loomtrak",
            summary: FILE_OPEN_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileSave => HelpTopic {
            title: "SAVE MODULE AS XM",
            tagline: "Write standard FastTracker II XM",
            summary: FILE_SAVE_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileSaveProject => HelpTopic {
            title: "SAVE LOOMTRAK PROJECT",
            tagline: "Keep arranger lanes natively",
            summary: FILE_PROJECT_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileExportWav => HelpTopic {
            title: "EXPORT SONG TO WAV",
            tagline: "Render a stereo mixdown",
            summary: FILE_WAV_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileExportPatternWav => HelpTopic {
            title: "EXPORT PATTERN TO WAV",
            tagline: "Render one pattern once",
            summary: FILE_PATTERN_WAV_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileExportMod => HelpTopic {
            title: "EXPORT AS PROTRAKER MOD",
            tagline: "Write a 4-channel 31-sample MOD",
            summary: FILE_MOD_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FileImport => HelpTopic {
            title: "IMPORT WAV SAMPLE",
            tagline: "Turn a WAV file into a tracker sample",
            summary: FILE_IMPORT_SUMMARY,
            blocks: FILE_BLOCKS,
            items: FILE_ITEMS,
            keys: FILE_KEYS,
        },
        HelpTarget::FxAssist => HelpTopic {
            title: "FX ASSIST",
            tagline: "Pick and tune XM effects without hex",
            summary: "Choose any of the 38 XM effects by name, adjust semantic parameters with sliders, buttons, chips or keys, and preview the exact effect byte before writing it.",
            blocks: FX_BLOCKS,
            items: FX_ITEMS,
            keys: FX_KEYS,
        },
        HelpTarget::PatternTools => HelpTopic {
            title: "PATTERN TOOLS",
            tagline: "Transform the selected block in one action",
            summary: "Fill Down, Reverse, Fade Out, Fade In, Echo and Log Interp operate on the Pattern block selection. Adjust the tool's parameters, preview the selection bounds, then apply (undoable).",
            blocks: TOOLS_BLOCKS,
            items: TOOLS_ITEMS,
            keys: TOOLS_KEYS,
        },
        HelpTarget::SoundLab => HelpTopic {
            title: "SOUND LAB",
            tagline: "Design a new mono sample offline",
            summary: LAB_SUMMARY,
            blocks: LAB_BLOCKS,
            items: LAB_ITEMS,
            keys: LAB_KEYS,
        },
        HelpTarget::WavExport => HelpTopic {
            title: "EXPORTING WAV",
            tagline: "Background mixdown with progress and safe cancel",
            summary: "The song is rendered on a worker thread with the mixer state captured when export starts. Progress, extended-loop mode and safe cancellation are shown while the UI stays responsive.",
            blocks: WAV_BLOCKS,
            items: WAV_ITEMS,
            keys: WAV_KEYS,
        },
        HelpTarget::LanePicker => HelpTopic {
            title: "LANE SOURCE PICKER",
            tagline: "Choose what plays in one Arranger cell",
            summary: LANE_SUMMARY,
            blocks: LANE_BLOCKS,
            items: LANE_ITEMS,
            keys: LANE_KEYS,
        },
        HelpTarget::SongInfo => HelpTopic {
            title: "SONG INFO",
            tagline: "Inspect metadata and song statistics",
            summary: "Read song identity and format details, engine/timing, structure, content and estimated length; rename the module or edit the author/tracker field right here.",
            blocks: INFO_BLOCKS,
            items: INFO_ITEMS,
            keys: INFO_KEYS,
        },
        HelpTarget::AudioMonitor => HelpTopic {
            title: "AUDIO MONITOR & LIMITER",
            tagline: "Watch DSP load, peaks, clipping and protection",
            summary: "Live diagnostics for the audio engine: engine DSP load, pre-limiter peak, limiter gain reduction, limiter hits and hard-clip counters, plus controls to prevent clipping.",
            blocks: AUDIO_BLOCKS,
            items: AUDIO_ITEMS,
            keys: AUDIO_KEYS,
        },
        HelpTarget::MasterFx => HelpTopic {
            title: "MASTER FX RACK",
            tagline: "Filter, bitcrusher, delay and reverb on the master bus",
            summary: "A master effects chain on the stereo output: Filter > Crusher > Delay > Reverb, then the limiter. Everything you hear, previews and WAV exports included, passes through it.",
            blocks: MASTER_FX_BLOCKS,
            items: MASTER_FX_ITEMS,
            keys: MASTER_FX_KEYS,
        },
        HelpTarget::Confirm => HelpTopic {
            title: "CONFIRM ACTION",
            tagline: "Approve or cancel a consequential action",
            summary: "A yes/no question appears before discarding changes, overwriting files, deleting samples or replacing the Starter Kit instruments. `?` or F1 explains this dialog.",
            blocks: CONFIRM_BLOCKS,
            items: CONFIRM_ITEMS,
            keys: CONFIRM_KEYS,
        },
        HelpTarget::Prompt => HelpTopic {
            title: "TEXT PROMPT",
            tagline: "Rename a module, instrument, sample or author",
            summary: "Type a new string within the shown character limit. The dialog remembers the original value if you cancel with Esc or Cancel.",
            blocks: PROMPT_BLOCKS,
            items: PROMPT_ITEMS,
            keys: PROMPT_KEYS,
        },
        HelpTarget::Message => HelpTopic {
            title: "MESSAGE",
            tagline: "Information, export summary or error details",
            summary: "Displays info, save/export details, conversion warnings or an error. Read the lines, then close with OK (Enter, Space or Esc).",
            blocks: MESSAGE_BLOCKS,
            items: MESSAGE_ITEMS,
            keys: MESSAGE_KEYS,
        },
    }
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

const MODAL_W: i32 = 924;
const MODAL_H: i32 = 500;

fn spot(spots: &mut Vec<Hotspot>, x: i32, y: i32, w: i32, h: i32, action: Action) {
    spots.push(Hotspot { x, y, w, h, action });
}

fn darken(f: &mut Frame, factor: f32) {
    for p in f.px.iter_mut() {
        let r = ((*p >> 16) & 0xFF) as f32 * factor;
        let g = ((*p >> 8) & 0xFF) as f32 * factor;
        let b = (*p & 0xFF) as f32 * factor;
        *p = ((r as u32) << 16) | ((g as u32) << 8) | (b as u32);
    }
}

fn tone_colors(tone: Tone) -> (u32, u32, u32) {
    match tone {
        Tone::Header => (0x001850, LBLUE, WHITE),
        Tone::Panel => (0x0A1430, 0x3A5A8A, LGRAY),
        Tone::Accent => (0x2A2400, YELLOW, YELLOW),
        Tone::Sidebar => (0x101828, 0x4A6A9A, LCYAN),
        Tone::Status => (0x000044, PANEL_LINE, LGRAY),
        Tone::Danger => (0x3A0A0A, LRED, LRED),
        Tone::Good => (0x0A2A14, LGREEN, LGREEN),
        Tone::Muted => (0x0A0A12, PANEL_LINE_DIM, DGRAY),
    }
}

fn draw_map_block(
    f: &mut Frame,
    map_x: i32,
    map_y: i32,
    map_w: i32,
    map_h: i32,
    block: &HelpBlock,
    num: usize,
) {
    let bx = map_x + (block.x * map_w as f32).round() as i32;
    let by = map_y + (block.y * map_h as f32).round() as i32;
    let mut bw = (block.w * map_w as f32).round() as i32;
    let mut bh = (block.h * map_h as f32).round() as i32;
    if bw < 8 {
        bw = 8;
    }
    if bh < 8 {
        bh = 8;
    }
    if bx + bw > map_x + map_w - 1 {
        bw = (map_x + map_w - 1 - bx).max(8);
    }
    if by + bh > map_y + map_h - 1 {
        bh = (map_y + map_h - 1 - by).max(8);
    }
    let (fill, border, text_col) = tone_colors(block.tone);
    f.fill(bx, by, bw, bh, fill);
    f.rect(bx, by, bw, bh, border);

    // Numbered pin, always visible even in tiny blocks.
    let badge_w = 16;
    let badge_h = 11;
    let badge_x = bx + 2;
    let badge_y = by + ((bh - badge_h) / 2).clamp(0, (bh - badge_h).max(0));
    f.fill(badge_x, badge_y, badge_w, badge_h, YELLOW);
    f.rect(badge_x, badge_y, badge_w, badge_h, WHITE);
    let num_txt = num.to_string();
    let nx = badge_x + (badge_w - num_txt.chars().count() as i32 * 8).max(0) / 2;
    f.text(nx, badge_y + 1, &num_txt, BLACK);

    let tx = badge_x + badge_w + 3;
    let avail = ((bx + bw - tx - 2) / 8).max(0) as usize;
    if avail >= 3 {
        let ty = by + (bh - 8) / 2;
        f.text_lim(tx, ty, block.label, text_col, avail);
    }
}

/// Draw the complete contextual help overlay (darkens everything below it).
pub fn draw(f: &mut Frame, app: &App, state: &ContextHelpState, spots: &mut Vec<Hotspot>) {
    darken(f, 0.44);
    let x = (SCREEN_W as i32 - MODAL_W) / 2;
    let y = (SCREEN_H as i32 - MODAL_H) / 2;
    let topic = topic(state.target);
    let page = topic;

    // Window frame + header.
    f.fill(x + 3, y + 3, MODAL_W, MODAL_H, BLACK);
    f.fill(x, y, MODAL_W, MODAL_H, PANEL_BG);
    f.rect(x, y, MODAL_W, MODAL_H, WHITE);
    f.fill(x + 1, y + 1, MODAL_W - 2, 15, PANEL_HEAD);
    let head = format!("? CONTEXT HELP  -  {}", page.title);
    f.text_lim(x + 8, y + 4, &head, YELLOW, ((MODAL_W - 170) / 8) as usize);
    let nav = state.nav_label();
    f.text(
        x + MODAL_W - 10 - nav.chars().count() as i32 * 8,
        y + 4,
        &nav,
        LCYAN,
    );
    f.hline(x + 1, y + 16, MODAL_W - 2, PANEL_LINE);

    // ---- Left column: annotated visual map + shortcuts ------------------
    let lx = x + 12;
    let lw = 386;
    let ly = y + 24;
    f.text(lx, ly, "SCREEN MAP", LBLUE);
    f.text_lim(lx + 104, ly, "- pins match the guide ->", 0x557799, 34);
    let map_x = lx;
    let map_y = y + 38;
    let map_w = lw;
    let map_h = 226;
    f.fill(map_x, map_y, map_w, map_h, 0x000008);
    f.rect(map_x, map_y, map_w, map_h, PANEL_LINE);
    for (idx, block) in page.blocks.iter().enumerate() {
        draw_map_block(f, map_x, map_y, map_w, map_h, block, idx + 1);
    }

    let sy = map_y + map_h + 8;
    f.hline(lx, sy, lw, PANEL_LINE_DIM);
    f.text(lx, sy + 6, "KEY SHORTCUTS", LBLUE);
    for (idx, key) in page.keys.iter().take(9).enumerate() {
        let ry = sy + 20 + idx as i32 * 11;
        f.fill(lx, ry - 1, 124, 10, 0x000030);
        f.rect(lx, ry - 1, 124, 10, PANEL_LINE_DIM);
        f.text_lim(lx + 3, ry, key.keys, YELLOW, 15);
        f.text_lim(lx + 130, ry, key.desc, LGRAY, 31);
    }
    let nav_y = y + MODAL_H - 56;
    f.text_lim(
        lx,
        nav_y,
        "Left/Right or wheel: switch topics.",
        0x6688AA,
        46,
    );
    f.text_lim(
        lx,
        nav_y + 12,
        "F1 / Esc: close and return untouched.",
        0x6688AA,
        46,
    );

    // ---- Right column: tagline, summary, numbered legend ----------------
    let rx = x + 12 + lw + 12;
    let rw = MODAL_W - 24 - lw - 12;
    let mut cy = y + 24;
    f.text_lim(rx, cy, page.tagline, YELLOW, (rw / 8) as usize);
    cy += 12;
    for line in wrap_text(page.summary, 60).iter().take(3) {
        f.text_lim(rx, cy, line, WHITE, (rw / 8) as usize);
        cy += 10;
    }
    cy += 4;
    f.hline(rx, cy, rw, PANEL_LINE_DIM);
    cy += 8;

    let footer_y = y + MODAL_H - 34;
    let content_limit = footer_y - 6;
    for (idx, item) in page.items.iter().enumerate() {
        let num = idx + 1;
        let need = 12 + 10 + 5;
        if cy + need > content_limit {
            break;
        }
        // Numbered badge matching the map pin.
        let badge_w = 16;
        f.fill(rx, cy, badge_w, 11, YELLOW);
        f.rect(rx, cy, badge_w, 11, WHITE);
        let ntxt = num.to_string();
        let nx = rx + (badge_w - ntxt.chars().count() as i32 * 8).max(0) / 2;
        f.text(nx, cy + 1, &ntxt, BLACK);
        f.text_lim(rx + 20, cy + 1, item.title, LCYAN, ((rw - 20) / 8) as usize);
        cy += 12;
        let lines = wrap_text(item.text, 58);
        for line in lines {
            if cy + 10 > content_limit {
                break;
            }
            f.text_lim(rx + 20, cy, &line, LGRAY, ((rw - 20) / 8) as usize);
            cy += 10;
        }
        cy += 5;
    }

    // ---- Footer buttons -------------------------------------------------
    let fy = footer_y;
    f.button(x + 12, fy, 68, 18, "< PREV", WHITE, 0x000066, false);
    spot(spots, x + 12, fy, 68, 18, Action::ContextHelpPrev);
    f.button(x + 86, fy, 68, 18, "NEXT >", WHITE, 0x000066, false);
    spot(spots, x + 86, fy, 68, 18, Action::ContextHelpNext);

    let mut right = x + MODAL_W - 12;
    let close_w = 92;
    right -= close_w;
    f.button(right, fy, close_w, 18, "CLOSE [F1]", WHITE, 0x000066, false);
    spot(spots, right, fy, close_w, 18, Action::ContextHelpClose);

    let tip = if app.dialog.is_some() {
        "Close help to return to the dialog underneath."
    } else {
        "Left/Right or wheel switch topics; F1/Esc closes."
    };
    let mut tip_chars = 52;
    if app.dialog.is_none() {
        let manual_w = 76;
        right -= 6 + manual_w;
        f.button(right, fy, manual_w, 18, "MANUAL", WHITE, 0x000066, false);
        spot(spots, right, fy, manual_w, 18, Action::ContextHelpFull);
        let tour_w = 62;
        right -= 6 + tour_w;
        f.button(right, fy, tour_w, 18, "TOUR", WHITE, 0x000066, false);
        spot(spots, right, fy, tour_w, 18, Action::ContextHelpTour);
        tip_chars = ((right - 8 - (x + 162)) / 8).max(10) as usize;
    }
    f.text_lim(x + 162, fy + 5, tip, 0x6688AA, tip_chars);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_help_topic_is_complete_and_balanced() {
        for &target in HelpTarget::ALL {
            let t = topic(target);
            assert!(!t.title.is_empty(), "empty title for {target:?}");
            assert!(!t.tagline.is_empty(), "empty tagline for {target:?}");
            assert!(!t.summary.is_empty(), "empty summary for {target:?}");
            assert!(!t.items.is_empty(), "no items for {target:?}");
            assert!(!t.keys.is_empty(), "no keys for {target:?}");
            assert_eq!(
                t.blocks.len(),
                t.items.len(),
                "map pins/items mismatch for {target:?}"
            );
            assert!(
                t.blocks.len() <= 10,
                "too many legend items for {target:?}: {}",
                t.blocks.len()
            );
            for block in t.blocks {
                assert!(
                    block.x >= 0.0
                        && block.y >= 0.0
                        && block.w > 0.0
                        && block.h > 0.0
                        && block.x + block.w <= 1.001
                        && block.y + block.h <= 1.001,
                    "map block out of bounds in {target:?}: {}",
                    block.label
                );
            }
        }
    }

    #[test]
    fn every_help_topic_fits_its_columns() {
        // Mirror draw()'s layout estimate to catch text overflow in tests.
        for &target in HelpTarget::ALL {
            let t = topic(target);
            let summary_lines = wrap_text(t.summary, 60).len().min(3) as i32;
            let mut cy = 12 + summary_lines * 10 + 4 + 8;
            for item in t.items {
                let lines = wrap_text(item.text, 58).len() as i32;
                cy += 12 + lines * 10 + 5;
            }
            assert!(
                cy <= MODAL_H - 34 - 6 - 24,
                "help legend too tall for {target:?}: {cy} > {}",
                MODAL_H - 34 - 6 - 24
            );
            for key in t.keys {
                assert!(
                    key.keys.chars().count() <= 15,
                    "shortcut key too long for {target:?}: {}",
                    key.keys
                );
                assert!(
                    key.desc.chars().count() <= 31,
                    "shortcut description too long for {target:?}: {}",
                    key.desc
                );
            }
            assert!(t.keys.len() <= 9, "too many shortcuts for {target:?}");
        }
    }

    #[test]
    fn topic_cycle_visits_screens_and_dialog_topic() {
        let mut state = ContextHelpState::new(HelpTarget::Pattern);
        assert_eq!(state.target, HelpTarget::Pattern);
        state.step(1);
        assert_eq!(state.target, HelpTarget::Instrument);
        state.step(-1);
        assert_eq!(state.target, HelpTarget::Pattern);

        let mut over_dialog = ContextHelpState::new(HelpTarget::SoundLab);
        assert!(over_dialog.dialog_topic == Some(HelpTarget::SoundLab));
        assert_eq!(over_dialog.position(), HelpTarget::SCREEN_TOPICS.len());
        over_dialog.step(1);
        assert_eq!(over_dialog.target, HelpTarget::Pattern);
        over_dialog.step(-1);
        assert_eq!(over_dialog.target, HelpTarget::SoundLab);
    }
}
