//! Application state, editing operations, file workflows and action dispatch.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::demo::build_demo_song;
use crate::engine::{Engine, PlayMode};
use crate::model::*;
use crate::wav;
use crate::wavexport::{self, WavExportHandle, WavExportOutcome};
use crate::{load_module, save_module};

use super::fx_assist::{self, FxAssistState};
use super::layout::*;
use super::tutorial;

/// Scale intervals (semitones above the root) offered by Jam scale-lock.
pub const JAM_SCALES: [(&str, &[i32]); 6] = [
    ("CHROMATIC", &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11]),
    ("MINOR", &[0, 2, 3, 5, 7, 8, 10]),
    ("MAJOR", &[0, 2, 4, 5, 7, 9, 11]),
    ("DORIAN", &[0, 2, 3, 5, 7, 9, 10]),
    ("PENTA MIN", &[0, 3, 5, 7, 10]),
    ("PENTA MAJ", &[0, 2, 4, 7, 9]),
];
pub const JAM_ROOT_NAMES: [&str; 12] = [
    "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
];

/// Snap an XM note byte (1..=96) to the nearest note of a scale rooted at
/// `root` (0 = C). Ties prefer the lower note; out-of-range notes are skipped.
pub fn snap_note_to_scale(note: u8, root: u8, scale_idx: usize) -> u8 {
    if note == 0 || note >= NOTE_OFF {
        return note;
    }
    let (_, intervals) = JAM_SCALES[scale_idx % JAM_SCALES.len()];
    let pc = (note as i32 - 1).rem_euclid(12);
    let root = (root % 12) as i32;
    for d in 0..=6 {
        let deltas: &[i32] = if d == 0 { &[0] } else { &[-d, d] };
        for &delta in deltas {
            let npc = (pc + delta).rem_euclid(12);
            if intervals
                .iter()
                .any(|&iv| (root + iv).rem_euclid(12) == npc)
            {
                let new_note = note as i32 + delta;
                if (1..=96).contains(&new_note) {
                    return new_note as u8;
                }
            }
        }
    }
    note
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Screen {
    Pattern,
    Instrument,
    Sample,
    Orders,
    Arranger,
    Jam,
    Help,
    Tutorial,
}

impl Screen {
    pub fn title(&self) -> &'static str {
        match self {
            Screen::Pattern => "PATTERN",
            Screen::Instrument => "INSTRUMENT",
            Screen::Sample => "SAMPLE",
            Screen::Orders => "ORDERS",
            Screen::Arranger => "ARRANGER",
            Screen::Jam => "JAM",
            Screen::Help => "HELP",
            Screen::Tutorial => "TUTORIAL",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EnvKind {
    Vol,
    Pan,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NumField {
    VolSustain,
    VolLoopStart,
    VolLoopEnd,
    PanSustain,
    PanLoopStart,
    PanLoopEnd,
    Fadeout,
    VibType,
    VibSweep,
    VibDepth,
    VibRate,
    SmpVolume,
    SmpFinetune,
    SmpPanning,
    SmpRelNote,
    SmpLoopStart,
    SmpLoopLength,
}

impl NumField {
    pub fn is_signed_decimal(self) -> bool {
        matches!(self, NumField::SmpRelNote)
    }
    pub fn is_decimal(self) -> bool {
        matches!(
            self,
            NumField::VolSustain
                | NumField::VolLoopStart
                | NumField::VolLoopEnd
                | NumField::PanSustain
                | NumField::PanLoopStart
                | NumField::PanLoopEnd
                | NumField::SmpVolume
                | NumField::SmpPanning
                | NumField::SmpLoopStart
                | NumField::SmpLoopLength
        )
    }
    pub fn max_digits(self) -> usize {
        match self {
            NumField::SmpLoopStart | NumField::SmpLoopLength => 6,
            NumField::Fadeout => 3,
            NumField::SmpVolume | NumField::SmpPanning => 3,
            NumField::SmpFinetune => 2,
            NumField::SmpRelNote => 4,
            _ => 2,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Tab(Screen),
    PlaySong,
    PlayPattern,
    PlayFromCursor,
    Stop,
    PauseResume,
    InstrPrev,
    InstrNext,
    SamplePrev,
    SampleNext,
    OrderSelect(usize),
    ChannelMute(usize),
    ChannelSolo(usize),
    /// Dedicated sidebar mixer buttons: never remapped by Shift.
    MixerMute(usize),
    MixerSolo(usize),
    OrderAdd,
    OrderRemove,
    OrderMoveUp,
    OrderMoveDown,
    OrderPatternDec,
    OrderPatternInc,
    NewPattern,
    ChanDec,
    ChanInc,
    SpeedDec,
    SpeedInc,
    BpmDec,
    BpmInc,
    RestartDec,
    RestartInc,
    RowsDec,
    RowsInc,
    ToggleLinear,
    RenameModule,
    RenameInstrument,
    RenameSample,
    EnvSelect(EnvKind),
    EnvToggle(EnvKind, u8),
    NumFieldSelect(NumField),
    VibTypeCycle,
    SampleSelect(usize),
    SampleImport,
    SampleNew,
    SampleDelete,
    SampleLoopCycle,
    SampleBitsCycle,
    SampleNormalize,
    SampleReverse,
    SampleCrop,
    SampleSilence,
    SampleFadeIn,
    SampleFadeOut,
    SampleAmpUp,
    SampleAmpDown,
    SampleLoopSel,
    SampleLoopOff,
    SampleClearSel,
    ExportMod,
    ExportWav,
    JamClip(usize),
    JamLaunch(usize),
    JamPlaySelected,
    JamPagePrev,
    JamPageNext,
    JamScaleCycle,
    JamRootCycle,
    JamScaleLockToggle,
    FileEntry(usize),
    FileUp,
    FileConfirm,
    FileCancel,
    FileFocusFilename,
    FileFocusList,
    FxAssistSelect(usize),
    FxAssistSetControl(usize, u8),
    FxAssistStep(usize, i32),
    FxAssistSetParam(u8),
    FxAssistApply,
    FxAssistApplyNext,
    FxAssistClear,
    FxAssistCancel,
    ArrangerPickLane,
    ArrangerClearLane,
    ArrangerOffLane,
    ArrangerMaterializeSlot,
    LanePickChoose(usize),
    LanePickCancel,
    SongInfo,
    SongInfoName,
    SongInfoTracker,
    SongInfoClose,
    OpenTutorial,
    TutorialPrev,
    TutorialNext,
    TutorialOpenTarget,
    TutorialExit,
    SaveProject,
    WavExportCancel,
    ConfirmYes,
    ConfirmNo,
    PromptOk,
    PromptCancel,
    DialogOk,
}

#[derive(Clone, Debug)]
pub struct Hotspot {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub action: Action,
}

impl Hotspot {
    pub fn hit(&self, x: i32, y: i32) -> bool {
        rect_contains(self.x, self.y, self.w, self.h, x, y)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum FileMode {
    OpenModule,
    SaveModule,
    SaveProject,
    ExportWav,
    ExportMod,
    ImportSample,
}

#[derive(Clone, Debug)]
pub struct FileEntry {
    pub name: String,
    pub path: PathBuf,
    pub is_dir: bool,
}

#[derive(Clone, Debug)]
pub struct FileState {
    pub mode: FileMode,
    pub dir: PathBuf,
    pub entries: Vec<FileEntry>,
    pub selected: usize,
    pub scroll: usize,
    pub filename: String,
    pub filename_focus: bool,
    pub error: Option<String>,
}

#[derive(Clone, Debug)]
pub enum ConfirmAction {
    OpenPath(PathBuf),
    NewModule,
    DeleteSample,
    SaveOverwrite { path: PathBuf, mode: FileMode },
}

#[derive(Clone, Debug)]
pub enum PromptAction {
    RenameModule,
    RenameTracker,
    RenameInstrument(u8),
    RenameSample(u8, usize),
}

#[derive(Clone, Debug)]
pub enum Dialog {
    File(FileState),
    Confirm {
        title: String,
        message: String,
        action: ConfirmAction,
    },
    Message {
        title: String,
        lines: Vec<String>,
        error: bool,
    },
    Prompt {
        title: String,
        value: String,
        action: PromptAction,
        max_len: usize,
        help: String,
    },
    FxAssist(FxAssistState),
    /// Background WAV export in progress; progress lives in `App::wav_export`.
    WavExport,
    /// Picker for changing one Song Arranger channel-lane source.
    LanePicker(LanePickerState),
    /// Read-only song metadata overview with rename actions.
    SongInfo,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanePickerState {
    pub slot: usize,
    pub ch: usize,
    pub selected: usize,
    pub scroll: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub struct NumEditState {
    pub field: NumField,
    pub buffer: [char; 8],
    pub len: usize,
}

impl NumEditState {
    pub fn as_string(&self) -> String {
        self.buffer[..self.len].iter().collect()
    }
    fn push(&mut self, c: char) -> bool {
        if self.len >= 7 {
            return false;
        }
        self.buffer[self.len] = c;
        self.len += 1;
        true
    }
    fn pop(&mut self) -> bool {
        if self.len == 0 {
            return false;
        }
        self.len -= 1;
        true
    }
}

#[derive(Clone)]
pub struct PatternSnapshot {
    pub pattern_idx: usize,
    pub pattern: Pattern,
}

/// Rectangular block selection in the pattern editor. All coordinates are
/// inclusive and stored as (anchor, active end) so the block can be extended in
/// any direction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PatternSelection {
    pub anchor_row: usize,
    pub anchor_ch: usize,
    pub row: usize,
    pub ch: usize,
}

impl PatternSelection {
    pub fn bounds(&self) -> (usize, usize, usize, usize) {
        (
            self.anchor_row.min(self.row),
            self.anchor_row.max(self.row),
            self.anchor_ch.min(self.ch),
            self.anchor_ch.max(self.ch),
        )
    }
}

/// Copied pattern block: row-major cells with their dimensions.
#[derive(Clone, Debug)]
pub struct PatternClip {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<Vec<Cell>>,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DragState {
    None,
    EnvPoint { env: EnvKind, idx: usize },
    WaveSelect { anchor: usize },
    WaveLoop { anchor: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScrollTarget {
    PatternRows,
    FileList,
    OrdersMain,
    SidebarOrders,
    DeckOrders,
    LanePicker,
}

#[derive(Clone, Copy, Debug)]
pub struct ScrollDrag {
    pub target: ScrollTarget,
    /// Pointer offset from the thumb's top edge when the drag began.
    pub grab: i32,
}

pub struct App {
    pub engine: Arc<Mutex<Engine>>,
    pub screen: Screen,
    pub dialog: Option<Dialog>,
    pub hotspots: Vec<Hotspot>,
    pub quit: bool,

    // Pattern editor
    pub cursor_row: usize,
    pub cursor_channel: usize,
    /// Character position inside a 10-character cell payload:
    /// 0=note, 1..2=instrument, 3..5=volume, 6..8=effect command/param hi/lo.
    pub cursor_pos: usize,
    pub scroll_row: usize,
    pub scroll_channel: usize,
    pub edit_mode: bool,
    pub octave: u8,
    pub selected_order: usize,
    pub order_scroll: usize,
    pub deck_order_scroll: usize,
    /// Independent viewport offset for the persistent sidebar Orders list.
    pub side_order_scroll: usize,
    /// When true the pattern editor follows the playing order and row.
    pub follow_playback: bool,
    /// Pattern block selection and clipboard.
    pub pattern_sel: Option<PatternSelection>,
    pub pattern_clip: Option<PatternClip>,
    /// Live Jam clip launcher state.
    pub jam_page: usize,
    pub jam_scale: usize,
    pub jam_root: u8,
    pub jam_scale_lock: bool,
    pub jam_last_note: Option<u8>,
    pub selected_instrument: u8,
    pub selected_sample: usize,
    pub inst_list_scroll: usize,
    /// First channel shown in the deck's channel/mixer panel (page of 10).
    pub ch_page: usize,

    // Instrument editor
    pub env_edit: EnvKind,
    pub env_point_sel: Option<usize>,
    pub selected_field: Option<NumField>,
    pub num_edit: Option<NumEditState>,

    // Sample editor
    pub wave_sel: Option<(usize, usize)>,
    pub drag: DragState,

    // Scrollbar dragging (all vertical lists/pattern rows) and channel bar drag
    pub scroll_drag: Option<ScrollDrag>,
    pub pat_ch_drag: Option<i32>,
    pub fx_assist_last_def: Option<usize>,
    pub fx_drag: Option<usize>,

    // Background WAV export job (while Dialog::WavExport is open)
    pub wav_export: Option<WavExportHandle>,

    // Song Arranger viewport (vertical slot scroll; channels reuse scroll_channel)
    pub arr_scroll: usize,
    /// Last guided-tutorial lesson index (persists across Ctrl+T toggles).
    pub tutorial_step: usize,

    // Undo / redo
    pub undo: Vec<PatternSnapshot>,
    pub redo: Vec<PatternSnapshot>,

    // Input state
    pub mouse_prev_down: bool,
    pub preview_active: bool,
    pub preview_note: Option<u8>,

    // MIDI keyboard input state
    pub midi_keys_down: Vec<u8>,
    pub midi_sustained: Vec<u8>,
    pub midi_sustain: bool,
    pub midi_active_note: Option<u8>,

    // Status / environment
    pub status: Option<(String, Instant)>,
    pub last_dir: PathBuf,
    pub audio_ok: bool,
    pub audio_label: String,

    // Screenshot mode
    pub screenshot_path: Option<PathBuf>,
}

impl App {
    pub fn new(
        engine: Arc<Mutex<Engine>>,
        audio_ok: bool,
        audio_label: String,
        module_path: Option<&Path>,
    ) -> Self {
        let last_dir = module_path
            .and_then(|p| p.parent().map(|x| x.to_path_buf()))
            .filter(|p| !p.as_os_str().is_empty())
            .or_else(|| std::env::current_dir().ok())
            .unwrap_or_else(|| PathBuf::from("."));
        let mut app = App {
            engine,
            screen: Screen::Pattern,
            dialog: None,
            hotspots: Vec::new(),
            quit: false,
            cursor_row: 0,
            cursor_channel: 0,
            cursor_pos: 0,
            scroll_row: 0,
            scroll_channel: 0,
            edit_mode: true,
            octave: 4,
            selected_order: 0,
            order_scroll: 0,
            deck_order_scroll: 0,
            side_order_scroll: 0,
            follow_playback: true,
            pattern_sel: None,
            pattern_clip: None,
            jam_page: 0,
            jam_scale: 1,
            jam_root: 0,
            jam_scale_lock: true,
            jam_last_note: None,
            selected_instrument: 1,
            selected_sample: 0,
            inst_list_scroll: 0,
            ch_page: 0,
            env_edit: EnvKind::Vol,
            env_point_sel: None,
            selected_field: None,
            num_edit: None,
            wave_sel: None,
            drag: DragState::None,
            scroll_drag: None,
            pat_ch_drag: None,
            fx_assist_last_def: None,
            fx_drag: None,
            wav_export: None,
            arr_scroll: 0,
            tutorial_step: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            mouse_prev_down: false,
            preview_active: false,
            preview_note: None,
            midi_keys_down: Vec::new(),
            midi_sustained: Vec::new(),
            midi_sustain: false,
            midi_active_note: None,
            status: None,
            last_dir,
            audio_ok,
            audio_label,
            screenshot_path: None,
        };
        app.clamp_all();
        app
    }

    pub fn lock(&self) -> std::sync::MutexGuard<'_, Engine> {
        self.engine.lock().unwrap_or_else(|p| p.into_inner())
    }

    pub fn set_status(&mut self, msg: impl Into<String>) {
        self.status = Some((msg.into(), Instant::now()));
    }

    pub fn status_message(&self) -> Option<&str> {
        match &self.status {
            Some((s, t)) if t.elapsed() < Duration::from_secs(4) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn current_instrument_number(&self) -> u8 {
        self.selected_instrument.clamp(1, MAX_INSTRUMENTS as u8)
    }

    pub fn clamp_selection(&mut self) {
        let __engine_arc = Arc::clone(&self.engine);
        let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let ch = eng.module.channels.max(1);
        if self.cursor_channel >= ch {
            self.cursor_channel = ch - 1;
        }
        let pat_idx = eng.module.pattern_for_order(
            self.selected_order
                .min(eng.module.orders.len().saturating_sub(1)),
        );
        let rows = eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
        if self.cursor_row >= rows {
            self.cursor_row = rows.saturating_sub(1);
        }
        let max_scroll_ch = ch.saturating_sub(PAT_VISIBLE_CHANNELS);
        if self.scroll_channel > max_scroll_ch {
            self.scroll_channel = max_scroll_ch;
        }
        if self.cursor_channel < self.scroll_channel {
            self.scroll_channel = self.cursor_channel;
        } else if self.cursor_channel >= self.scroll_channel + PAT_VISIBLE_CHANNELS {
            self.scroll_channel = self.cursor_channel + 1 - PAT_VISIBLE_CHANNELS;
        }
        if self.cursor_row < self.scroll_row {
            self.scroll_row = self.cursor_row;
        } else if self.cursor_row >= self.scroll_row + PAT_VISIBLE_ROWS {
            self.scroll_row = self.cursor_row + 1 - PAT_VISIBLE_ROWS;
        }
        if self.selected_order >= eng.module.orders.len() {
            self.selected_order = eng.module.orders.len().saturating_sub(1);
        }
        let ins = eng
            .module
            .instruments
            .get((self.selected_instrument.max(1) - 1) as usize);
        let n_samples = ins.map(|i| i.samples.len()).unwrap_or(0);
        if n_samples == 0 {
            self.selected_sample = 0;
        } else if self.selected_sample >= n_samples {
            self.selected_sample = n_samples - 1;
        }
        self.selected_instrument = self.selected_instrument.clamp(1, MAX_INSTRUMENTS as u8);
        let pages = ch.div_ceil(DECK_CH_VISIBLE).max(1);
        if self.ch_page >= pages {
            self.ch_page = pages - 1;
        }
    }

    pub fn clamp_all(&mut self) {
        self.clamp_selection();
    }

    // ---- Pattern block operations ------------------------------------------

    pub fn begin_pattern_selection(&mut self) {
        if self.pattern_sel.is_none() {
            self.pattern_sel = Some(PatternSelection {
                anchor_row: self.cursor_row,
                anchor_ch: self.cursor_channel,
                row: self.cursor_row,
                ch: self.cursor_channel,
            });
        }
    }

    pub fn update_pattern_selection(&mut self) {
        if let Some(sel) = self.pattern_sel.as_mut() {
            sel.row = self.cursor_row;
            sel.ch = self.cursor_channel;
        }
    }

    /// Clear all cells in the current rectangular selection (single undo step).
    pub fn pattern_clear_selection(&mut self) -> bool {
        let Some(sel) = self.pattern_sel else {
            return false;
        };
        let (r0, r1, c0, c1) = sel.bounds();
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return false;
        };
        let channels = eng.module.channels.max(1);
        let r1 = r1.min(pat.rows.saturating_sub(1));
        let c1 = c1.min(channels - 1);
        if r0 > r1 || c0 > c1 {
            return false;
        }
        let mut cleared = 0usize;
        for r in r0..=r1 {
            for c in c0..=c1 {
                if !pat.get(r, c, channels).is_empty() {
                    cleared += 1;
                }
            }
        }
        if cleared == 0 {
            drop(eng);
            self.set_status("Selection is already empty");
            return false;
        }
        self.push_undo(pat_idx, &pat);
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            for r in r0..=r1 {
                for c in c0..=c1 {
                    if let Some(cell) = p.get_mut(r, c, channels) {
                        cell.clear();
                    }
                }
            }
        }
        eng.module.modified = true;
        drop(eng);
        self.set_status(format!("Cleared {cleared} cell(s) in selection"));
        true
    }

    pub fn clear_pattern_selection(&mut self) {
        if self.pattern_sel.take().is_some() {
            self.set_status("Selection cleared");
        }
    }

    /// Copy the selected block (or the current cell when nothing is selected)
    /// to the pattern clipboard; if `cut`, clear the source cells.
    pub fn pattern_copy(&mut self, cut: bool) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        let channels = eng.module.channels.max(1);
        let (r0, r1, c0, c1) = match self.pattern_sel {
            Some(sel) => {
                let (a, b, c, d) = sel.bounds();
                (
                    a.min(pat.rows.saturating_sub(1)),
                    b.min(pat.rows.saturating_sub(1)),
                    c.min(channels - 1),
                    d.min(channels - 1),
                )
            }
            None => (
                self.cursor_row.min(pat.rows.saturating_sub(1)),
                self.cursor_row.min(pat.rows.saturating_sub(1)),
                self.cursor_channel.min(channels - 1),
                self.cursor_channel.min(channels - 1),
            ),
        };
        if r0 > r1 || c0 > c1 {
            return;
        }
        let mut cells = Vec::with_capacity(r1 - r0 + 1);
        let mut non_empty = 0usize;
        for r in r0..=r1 {
            let mut row = Vec::with_capacity(c1 - c0 + 1);
            for c in c0..=c1 {
                let cell = pat.get(r, c, channels);
                if !cell.is_empty() {
                    non_empty += 1;
                }
                row.push(cell);
            }
            cells.push(row);
        }
        let rows = cells.len();
        let cols = cells.first().map(|r| r.len()).unwrap_or(0);
        self.pattern_clip = Some(PatternClip { rows, cols, cells });
        if cut && non_empty > 0 {
            self.push_undo(pat_idx, &pat);
            if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        if let Some(cell) = p.get_mut(r, c, channels) {
                            cell.clear();
                        }
                    }
                }
            }
            eng.module.modified = true;
        }
        drop(eng);
        let action = if cut { "Cut" } else { "Copied" };
        self.set_status(format!(
            "{action} {rows}x{cols} block ({non_empty} non-empty cells)"
        ));
    }

    pub fn pattern_paste(&mut self) {
        let Some(clip) = self.pattern_clip.clone() else {
            self.set_status("Clipboard is empty");
            return;
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        let channels = eng.module.channels.max(1);
        let top = self.cursor_row.min(pat.rows.saturating_sub(1));
        let left = self.cursor_channel.min(channels - 1);
        self.push_undo(pat_idx, &pat);
        let mut pasted = 0usize;
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            for r in 0..clip.rows {
                let dst_row = top + r;
                if dst_row >= pat.rows {
                    break;
                }
                for c in 0..clip.cols {
                    let dst_ch = left + c;
                    if dst_ch >= channels {
                        break;
                    }
                    if let Some(cell) = p.get_mut(dst_row, dst_ch, channels) {
                        *cell = clip.cells[r][c];
                        pasted += 1;
                    }
                }
            }
        }
        eng.module.modified = true;
        drop(eng);
        let end_row = (top + clip.rows - 1).min(pat.rows - 1);
        let end_ch = (left + clip.cols - 1).min(channels - 1);
        self.pattern_sel = Some(PatternSelection {
            anchor_row: top,
            anchor_ch: left,
            row: end_row,
            ch: end_ch,
        });
        self.cursor_row = top;
        self.cursor_channel = left;
        self.cursor_pos = 0;
        self.ensure_cursor_visible();
        self.set_status(format!("Pasted {} cell(s)", pasted));
    }

    pub fn pattern_select_all(&mut self) {
        let (rows, channels) = {
            let a = Arc::clone(&self.engine);
            let eng = a.lock().unwrap_or_else(|p| p.into_inner());
            let pat_idx = self.current_pattern_index(&eng.module);
            (
                eng.module
                    .patterns
                    .get(pat_idx)
                    .map(|p| p.rows)
                    .unwrap_or(64),
                eng.module.channels.max(1),
            )
        };
        self.cursor_row = 0;
        self.cursor_channel = 0;
        self.cursor_pos = 0;
        self.pattern_sel = Some(PatternSelection {
            anchor_row: 0,
            anchor_ch: 0,
            row: rows.saturating_sub(1),
            ch: channels.saturating_sub(1),
        });
        self.ensure_cursor_visible();
        self.set_status(format!("Selected whole pattern ({}x{})", rows, channels));
    }

    /// Transpose notes in the selected block, or the whole pattern when no
    /// block is selected. Notes that would leave the C-0..B-7 range are skipped.
    pub fn pattern_transpose(&mut self, delta: i32) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        let channels = eng.module.channels.max(1);
        let (r0, r1, c0, c1) = match self.pattern_sel {
            Some(sel) => {
                let (a, b, c, d) = sel.bounds();
                (
                    a.min(pat.rows.saturating_sub(1)),
                    b.min(pat.rows.saturating_sub(1)),
                    c.min(channels - 1),
                    d.min(channels - 1),
                )
            }
            None => (0, pat.rows.saturating_sub(1), 0, channels - 1),
        };
        let mut changed = 0usize;
        let mut skipped = 0usize;
        let mut updates: Vec<(usize, usize, u8)> = Vec::new();
        for r in r0..=r1 {
            for c in c0..=c1 {
                let cell = pat.get(r, c, channels);
                if cell.note > 0 && cell.note < NOTE_OFF {
                    let new_note = cell.note as i32 + delta;
                    if (1..=96).contains(&new_note) {
                        updates.push((r, c, new_note as u8));
                    } else {
                        skipped += 1;
                    }
                }
            }
        }
        if !updates.is_empty() {
            self.push_undo(pat_idx, &pat);
            if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                for (r, c, note) in &updates {
                    if let Some(cell) = p.get_mut(*r, *c, channels) {
                        cell.note = *note;
                        changed += 1;
                    }
                }
            }
            eng.module.modified = true;
        }
        drop(eng);
        if changed == 0 {
            self.set_status(if skipped > 0 {
                "No notes transposed (out of range)"
            } else {
                "No notes to transpose"
            });
        } else if skipped > 0 {
            self.set_status(format!(
                "Transposed {changed} note(s) by {delta:+}; skipped {skipped} out of range"
            ));
        } else {
            self.set_status(format!(
                "Transposed {changed} note(s) by {delta:+} semitone(s)"
            ));
        }
    }

    /// Linearly interpolate set-volume and same-effect parameters between the
    /// first and last rows of the selected block.
    pub fn pattern_interpolate(&mut self) {
        let Some(sel) = self.pattern_sel else {
            self.set_status("Select a block spanning at least two rows to interpolate");
            return;
        };
        let (r0, r1, c0, c1) = sel.bounds();
        if r1 <= r0 {
            self.set_status("Select at least two rows to interpolate");
            return;
        }
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        let channels = eng.module.channels.max(1);
        if r1 >= pat.rows || c0 >= channels {
            drop(eng);
            self.set_status("Selection is outside the pattern");
            return;
        }
        let c1 = c1.min(channels - 1);
        let span = (r1 - r0) as i32;
        // Plan changes from the unmodified pattern so each channel's endpoints stay stable.
        let mut vol_updates: Vec<(usize, usize, u8)> = Vec::new();
        let mut fx_updates: Vec<(usize, usize, u8, u8)> = Vec::new();
        for ch in c0..=c1 {
            let first = pat.get(r0, ch, channels);
            let last = pat.get(r1, ch, channels);
            // Volume interpolation for set-volume cells.
            if (0x10..=0x50).contains(&first.volume) && (0x10..=0x50).contains(&last.volume) {
                let v0 = (first.volume - 0x10) as i32;
                let v1 = (last.volume - 0x10) as i32;
                for r in r0 + 1..r1 {
                    let cell = pat.get(r, ch, channels);
                    if cell.volume == 0 || (0x10..=0x50).contains(&cell.volume) {
                        let t = (r - r0) as i32;
                        let v = v0
                            + ((v1 - v0) * t + if v1 >= v0 { span / 2 } else { -span / 2 }) / span;
                        vol_updates.push((r, ch, 0x10 + v.clamp(0, 64) as u8));
                    }
                }
            }
            // Effect-parameter interpolation when both ends use the same effect.
            let has_first = first.effect != 0 || first.param != 0;
            let has_last = last.effect != 0 || last.param != 0;
            if has_first && has_last && first.effect == last.effect {
                let p0 = first.param as i32;
                let p1 = last.param as i32;
                for r in r0 + 1..r1 {
                    let cell = pat.get(r, ch, channels);
                    if (cell.effect == 0 && cell.param == 0) || cell.effect == first.effect {
                        let t = (r - r0) as i32;
                        let v = p0
                            + ((p1 - p0) * t + if p1 >= p0 { span / 2 } else { -span / 2 }) / span;
                        fx_updates.push((r, ch, first.effect, v.clamp(0, 255) as u8));
                    }
                }
            }
        }
        if vol_updates.is_empty() && fx_updates.is_empty() {
            drop(eng);
            self.set_status(
                "Nothing to interpolate (need matching set-volumes or effect endpoints)",
            );
            return;
        }
        self.push_undo(pat_idx, &pat);
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            for (r, ch, volume) in &vol_updates {
                if let Some(cell) = p.get_mut(*r, *ch, channels) {
                    cell.volume = *volume;
                }
            }
            for (r, ch, effect, param) in &fx_updates {
                if let Some(cell) = p.get_mut(*r, *ch, channels) {
                    cell.effect = *effect;
                    cell.param = *param;
                }
            }
        }
        eng.module.modified = true;
        let total = vol_updates.len() + fx_updates.len();
        drop(eng);
        self.set_status(format!(
            "Interpolated {total} cell value(s) across {} rows",
            span + 1
        ));
    }

    // ---- FX Assist ---------------------------------------------------------

    /// Open the retro FX picker/parameter editor for the pattern cell under the
    /// cursor. Existing effects load into their matching entry; empty cells use
    /// the last effect chosen in the session (default: Set Volume).
    pub fn open_fx_assist(&mut self) {
        let (pat_idx, rows, channels, cell) = {
            let eng = self.lock();
            let pat_idx = self.current_pattern_index(&eng.module);
            let rows = eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
            let channels = eng.module.channels.max(1);
            let row = self.cursor_row.min(rows.saturating_sub(1));
            let ch = self.cursor_channel.min(channels - 1);
            let cell = eng
                .module
                .pattern_at(pat_idx)
                .map(|p| p.get(row, ch, eng.module.channels))
                .unwrap_or_default();
            (pat_idx, rows, channels, cell)
        };
        let (def_index, param) = if cell.has_effect() {
            if let Some(idx) = fx_assist::find_def_for(cell.effect, cell.param) {
                (idx, cell.param)
            } else {
                let idx = self
                    .fx_assist_last_def
                    .unwrap_or_else(fx_assist::default_def_index);
                (idx, fx_assist::defs()[idx].default_param)
            }
        } else {
            let idx = self
                .fx_assist_last_def
                .unwrap_or_else(fx_assist::default_def_index);
            (idx, fx_assist::defs()[idx].default_param)
        };
        let def_index = def_index.min(fx_assist::defs().len() - 1);
        self.fx_assist_last_def = Some(def_index);
        let row = self.cursor_row.min(rows.saturating_sub(1));
        let ch = self.cursor_channel.min(channels.saturating_sub(1));
        self.dialog = Some(Dialog::FxAssist(FxAssistState {
            def_index,
            param,
            active_control: 0,
            target_pat: pat_idx,
            target_row: row,
            target_ch: ch,
        }));
        self.fx_drag = None;
        self.set_status("FX Assist: pick an effect, shape params, Enter inserts");
    }

    /// Write effect/param into the cell captured when FX Assist opened.
    fn fx_assist_write_cell(&mut self, effect: u8, param: u8) -> Option<(usize, usize)> {
        let (pat_idx, row, ch) = match self.dialog.as_ref() {
            Some(Dialog::FxAssist(st)) => (st.target_pat, st.target_row, st.target_ch),
            _ => return None,
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let channels = eng.module.channels;
        let pat = eng.module.patterns.get(pat_idx)?.clone();
        if row >= pat.rows || ch >= channels {
            return None;
        }
        if let Some(existing) = pat.cells.get(row * channels + ch) {
            if existing.effect == effect && existing.param == param {
                return Some((row, ch));
            }
        }
        self.push_undo(pat_idx, &pat);
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            if let Some(cell) = p.get_mut(row, ch, channels) {
                cell.effect = effect;
                cell.param = param;
            }
        }
        eng.module.modified = true;
        Some((row, ch))
    }

    pub fn fx_assist_apply(&mut self) {
        let Some((effect, param, def_idx, code)) = self.dialog.as_ref().and_then(|d| match d {
            Dialog::FxAssist(st) => Some((st.def().effect, st.param, st.def_index, st.def().code)),
            _ => None,
        }) else {
            return;
        };
        let Some((row, ch)) = self.fx_assist_write_cell(effect, param) else {
            return;
        };
        self.fx_assist_last_def = Some(def_idx);
        self.dialog = None;
        self.fx_drag = None;
        if effect == 0 && param == 0 {
            self.set_status(format!("Cleared FX at row {row:02X} ch {:02X}", ch + 1));
        } else {
            self.set_status(format!(
                "Inserted FX {} {:02X} at row {:02X} ch {:02X}",
                code,
                param,
                row,
                ch + 1
            ));
        }
    }

    /// Apply to the current row, advance the cursor one row and keep the dialog
    /// open for rapid entry along a pattern column.
    pub fn fx_assist_apply_next(&mut self) {
        let Some((effect, param, def_idx, code, active_control)) =
            self.dialog.as_ref().and_then(|d| match d {
                Dialog::FxAssist(st) => Some((
                    st.def().effect,
                    st.param,
                    st.def_index,
                    st.def().code,
                    st.active_control,
                )),
                _ => None,
            })
        else {
            return;
        };
        let Some((row, ch)) = self.fx_assist_write_cell(effect, param) else {
            return;
        };
        self.fx_assist_last_def = Some(def_idx);
        self.cursor_channel = ch;
        self.cursor_row = row;
        let (pat_idx, rows) = {
            let eng = self.lock();
            let pat_idx = self.current_pattern_index(&eng.module);
            let rows = eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
            (pat_idx, rows)
        };
        let next_row = (row + 1) % rows.max(1);
        self.cursor_row = next_row;
        self.ensure_cursor_visible();
        let (new_def, new_param) = {
            let eng = self.lock();
            let cell = eng
                .module
                .pattern_at(pat_idx)
                .map(|p| p.get(next_row, ch, eng.module.channels))
                .unwrap_or_default();
            if cell.has_effect() {
                if let Some(idx) = fx_assist::find_def_for(cell.effect, cell.param) {
                    (idx, cell.param)
                } else {
                    (def_idx, param)
                }
            } else {
                (def_idx, param)
            }
        };
        let active_control =
            active_control.min(fx_assist::defs()[new_def].controls.len().saturating_sub(1));
        self.dialog = Some(Dialog::FxAssist(FxAssistState {
            def_index: new_def,
            param: new_param,
            active_control,
            target_pat: pat_idx,
            target_row: next_row,
            target_ch: ch,
        }));
        self.fx_drag = None;
        self.set_status(format!(
            "Inserted FX {} {:02X}; next row ready",
            code, param
        ));
    }

    pub fn fx_assist_clear(&mut self) {
        let Some((row, ch)) = self.fx_assist_write_cell(0, 0) else {
            self.dialog = None;
            self.fx_drag = None;
            return;
        };
        self.dialog = None;
        self.fx_drag = None;
        self.set_status(format!("Cleared FX at row {row:02X} ch {:02X}", ch + 1));
    }

    pub fn fx_assist_move_selection(&mut self, delta: i32) {
        let idx = match self.dialog.as_ref() {
            Some(Dialog::FxAssist(st)) => {
                ((st.def_index as i32 + delta).rem_euclid(fx_assist::defs().len() as i32)) as usize
            }
            _ => return,
        };
        self.execute_action(Action::FxAssistSelect(idx));
    }

    pub fn fx_assist_cycle_control(&mut self, dir: i32) {
        if let Some(Dialog::FxAssist(st)) = self.dialog.as_mut() {
            st.cycle_control(dir);
        }
    }

    pub fn fx_assist_adjust_active(&mut self, dir: i32) {
        if let Some(Dialog::FxAssist(st)) = self.dialog.as_mut() {
            let n = st.step_count();
            if n == 0 {
                return;
            }
            let c = st.active_control.min(n - 1);
            let step = st
                .def()
                .controls
                .get(c)
                .map(|x| (x.step as i32).max(1))
                .unwrap_or(1);
            st.step_control(c, dir * step);
        }
    }

    pub fn fx_assist_set_active_fraction(&mut self, quarter: u8) {
        if let Some(Dialog::FxAssist(st)) = self.dialog.as_mut() {
            let n = st.step_count();
            if n == 0 {
                return;
            }
            let c = st.active_control.min(n - 1);
            let max = st.def().controls[c].field.max();
            let q = quarter.min(4) as u16;
            let value = ((max as u16 * q + 2) / 4) as u8;
            st.set_control(c, value);
        }
    }

    /// Keep the pattern editor's order/pattern and row viewport on the
    /// currently playing position. Called once per UI frame while playing.
    pub fn update_playback_follow(&mut self) {
        if !self.follow_playback || self.dialog.is_some() {
            return;
        }
        if self.screen == Screen::Jam {
            let info = {
                let a = Arc::clone(&self.engine);
                let eng = a.lock().unwrap_or_else(|p| p.into_inner());
                if eng.playing && eng.mode == PlayMode::Jam {
                    Some((eng.song_pos, eng.module.orders.len().max(1)))
                } else {
                    None
                }
            };
            if let Some((song_pos, len)) = info {
                let pages = self.jam_page_count(len);
                self.jam_page = (song_pos / JAM_PER_PAGE).min(pages - 1);
            }
            return;
        }
        if self.screen != Screen::Pattern {
            return;
        }
        let info = {
            let __engine_arc = Arc::clone(&self.engine);
            let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            if !eng.playing {
                None
            } else {
                let pat_idx = eng.pattern_index;
                let rows = eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
                Some((
                    eng.mode,
                    eng.song_pos,
                    pat_idx,
                    eng.row,
                    rows,
                    eng.module.orders.clone(),
                ))
            }
        };
        let Some((mode, song_pos, played_pat, played_row, played_rows, orders)) = info else {
            return;
        };
        if orders.is_empty() {
            return;
        }
        // In song mode follow the playing order; in pattern mode make sure the
        // played pattern is the one on screen (select an order that contains it
        // if the user clicked a different order meanwhile).
        let target_order = if matches!(mode, PlayMode::Song | PlayMode::Jam) {
            song_pos.min(orders.len() - 1)
        } else {
            let cur_pat = {
                let __engine_arc = Arc::clone(&self.engine);
                let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                self.current_pattern_index(&eng.module)
            };
            if cur_pat == played_pat {
                self.selected_order.min(orders.len() - 1)
            } else {
                orders
                    .iter()
                    .position(|&p| p as usize == played_pat)
                    .unwrap_or(self.selected_order.min(orders.len() - 1))
            }
        };
        if target_order != self.selected_order {
            self.select_order(target_order);
        }
        // Keep the playhead visible with a few rows of lead-in, scrolling one
        // row at a time once it reaches the lead margin.
        let rows = played_rows.max(1);
        if rows <= PAT_VISIBLE_ROWS {
            self.scroll_row = 0;
        } else {
            let lead = 6usize;
            let target = played_row.min(rows - 1).saturating_sub(lead);
            self.scroll_row = target.min(rows - PAT_VISIBLE_ROWS);
        }
    }

    pub fn toggle_follow_playback(&mut self) {
        self.follow_playback = !self.follow_playback;
        let msg = if self.follow_playback {
            "Playback follow ON"
        } else {
            "Playback follow OFF (Ctrl+F to resume)"
        };
        self.set_status(msg);
    }

    pub fn current_pattern_index(&self, module: &Module) -> usize {
        module.pattern_for_order(
            self.selected_order
                .min(module.orders.len().saturating_sub(1)),
        )
    }

    pub fn visible_channels(&self) -> usize {
        PAT_VISIBLE_CHANNELS
    }

    /// Scroll the pattern channel viewport to `scroll`, keeping the cursor
    /// channel inside the visible 7-channel window so editing can continue
    /// immediately after using the scrollbar.
    pub fn set_pattern_channel_scroll(&mut self, scroll: usize) {
        let total = self.lock().module.channels.max(1);
        let max_scroll = total.saturating_sub(PAT_VISIBLE_CHANNELS);
        let s = scroll.min(max_scroll);
        self.scroll_channel = s;
        if self.cursor_channel < s {
            self.cursor_channel = s;
        } else if self.cursor_channel >= s + PAT_VISIBLE_CHANNELS {
            self.cursor_channel = (s + PAT_VISIBLE_CHANNELS - 1).min(total - 1);
        }
    }

    /// Step the pattern channel viewport by `delta` channels.
    pub fn scroll_pattern_channels(&mut self, delta: i32) {
        let target = (self.scroll_channel as i32 + delta).max(0) as usize;
        self.set_pattern_channel_scroll(target);
    }

    pub fn ensure_cursor_visible(&mut self) {
        let max_scroll_ch = self
            .lock()
            .module
            .channels
            .saturating_sub(PAT_VISIBLE_CHANNELS);
        if self.scroll_channel > max_scroll_ch {
            self.scroll_channel = max_scroll_ch;
        }
        if self.cursor_channel < self.scroll_channel {
            self.scroll_channel = self.cursor_channel;
        } else if self.cursor_channel >= self.scroll_channel + PAT_VISIBLE_CHANNELS {
            self.scroll_channel = self.cursor_channel + 1 - PAT_VISIBLE_CHANNELS;
        }
        if self.cursor_row < self.scroll_row {
            self.scroll_row = self.cursor_row;
        } else if self.cursor_row >= self.scroll_row + PAT_VISIBLE_ROWS {
            self.scroll_row = self.cursor_row + 1 - PAT_VISIBLE_ROWS;
        }
    }

    // ---- Selection helpers -------------------------------------------------

    pub fn select_instrument(&mut self, number: u8) {
        let n = number.clamp(1, MAX_INSTRUMENTS as u8);
        if n != self.selected_instrument {
            self.selected_instrument = n;
            self.selected_sample = 0;
            self.env_point_sel = None;
            self.wave_sel = None;
            self.selected_field = None;
            self.num_edit = None;
        }
    }

    pub fn select_sample(&mut self, idx: usize) {
        let n_samples = {
            let __engine_arc = Arc::clone(&self.engine);
            let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            eng.module
                .instruments
                .get((self.selected_instrument - 1) as usize)
                .map(|i| i.samples.len())
                .unwrap_or(0)
        };
        if n_samples == 0 {
            self.selected_sample = 0;
        } else {
            self.selected_sample = idx.min(n_samples - 1);
        }
        self.wave_sel = None;
        self.env_point_sel = None;
        self.selected_field = None;
        self.num_edit = None;
    }

    pub fn select_order(&mut self, order: usize) {
        let len = self.lock().module.orders.len();
        if len == 0 {
            self.selected_order = 0;
            return;
        }
        self.selected_order = order.min(len - 1);
        let pat_idx = {
            let __engine_arc = Arc::clone(&self.engine);
            let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            eng.module.pattern_for_order(self.selected_order)
        };
        let rows = {
            let __engine_arc = Arc::clone(&self.engine);
            let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64)
        };
        if self.cursor_row >= rows {
            self.cursor_row = rows.saturating_sub(1);
        }
        let max_scroll = len.saturating_sub(ORDERS_VISIBLE);
        if self.order_scroll > max_scroll {
            self.order_scroll = max_scroll;
        }
        if self.selected_order < self.order_scroll {
            self.order_scroll = self.selected_order;
        } else if self.selected_order >= self.order_scroll + ORDERS_VISIBLE {
            self.order_scroll = self.selected_order + 1 - ORDERS_VISIBLE;
        }
        let max_deck_scroll = len.saturating_sub(DECK_ORDER_VISIBLE);
        if self.deck_order_scroll > max_deck_scroll {
            self.deck_order_scroll = max_deck_scroll;
        }
        if self.selected_order < self.deck_order_scroll {
            self.deck_order_scroll = self.selected_order;
        } else if self.selected_order >= self.deck_order_scroll + DECK_ORDER_VISIBLE {
            self.deck_order_scroll = self.selected_order + 1 - DECK_ORDER_VISIBLE;
        }
        let max_side_scroll = len.saturating_sub(SIDEBAR_ORDERS_VISIBLE);
        if self.side_order_scroll > max_side_scroll {
            self.side_order_scroll = max_side_scroll;
        }
        if self.selected_order < self.side_order_scroll {
            self.side_order_scroll = self.selected_order;
        } else if self.selected_order >= self.side_order_scroll + SIDEBAR_ORDERS_VISIBLE {
            self.side_order_scroll = self.selected_order + 1 - SIDEBAR_ORDERS_VISIBLE;
        }
    }

    /// Apply a scrollbar offset to one of the order lists, keeping the selected
    /// order inside that list's visible window and synchronizing the other
    /// order-list scroll fields so thumbnails and views stay consistent.
    pub fn apply_order_scroll(&mut self, target: ScrollTarget, offset: usize) {
        let len = self.lock().module.orders.len();
        if len == 0 {
            return;
        }
        let visible = match target {
            ScrollTarget::OrdersMain => ORDERS_VISIBLE,
            ScrollTarget::SidebarOrders => SIDEBAR_ORDERS_VISIBLE,
            ScrollTarget::DeckOrders => DECK_ORDER_VISIBLE,
            _ => return,
        };
        if self.lock().playing && self.follow_playback {
            self.follow_playback = false;
            self.set_status("Playback follow paused (Ctrl+F to resume)");
        }
        let s = offset.min(len.saturating_sub(visible));
        let last = (s + visible - 1).min(len - 1);
        let sel = self.selected_order.min(len - 1);
        self.selected_order = if sel < s {
            s
        } else if sel > last {
            last
        } else {
            sel
        };
        match target {
            ScrollTarget::OrdersMain => self.order_scroll = s,
            ScrollTarget::SidebarOrders => self.side_order_scroll = s,
            ScrollTarget::DeckOrders => self.deck_order_scroll = s,
            _ => {}
        }
        self.order_scroll =
            visible_scroll_offset(self.order_scroll, self.selected_order, len, ORDERS_VISIBLE);
        self.deck_order_scroll = visible_scroll_offset(
            self.deck_order_scroll,
            self.selected_order,
            len,
            DECK_ORDER_VISIBLE,
        );
        self.side_order_scroll = visible_scroll_offset(
            self.side_order_scroll,
            self.selected_order,
            len,
            SIDEBAR_ORDERS_VISIBLE,
        );
        self.clamp_selection();
    }

    /// Apply the pattern vertical row scrollbar offset, keeping the edit cursor
    /// inside the visible row window.
    pub fn set_pattern_rows_scroll_from_bar(&mut self, offset: usize, rows: usize) {
        if rows == 0 {
            return;
        }
        if self.lock().playing && self.follow_playback {
            self.follow_playback = false;
            self.set_status("Playback follow paused (Ctrl+F to resume)");
        }
        let s = offset.min(rows.saturating_sub(PAT_VISIBLE_ROWS));
        self.scroll_row = s;
        let last = (s + PAT_VISIBLE_ROWS - 1).min(rows - 1);
        let row = self.cursor_row.min(rows - 1);
        self.cursor_row = if row < s {
            s
        } else if row > last {
            last
        } else {
            row
        };
    }

    // ---- Pattern editing ---------------------------------------------------

    pub fn push_undo(&mut self, pattern_idx: usize, pattern: &Pattern) {
        self.undo.push(PatternSnapshot {
            pattern_idx,
            pattern: pattern.clone(),
        });
        if self.undo.len() > 100 {
            self.undo.remove(0);
        }
        self.redo.clear();
    }

    pub fn do_undo(&mut self) {
        let Some(snap) = self.undo.pop() else {
            self.set_status("Nothing to undo");
            return;
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(current) = eng.module.patterns.get(snap.pattern_idx).cloned() {
            self.redo.push(PatternSnapshot {
                pattern_idx: snap.pattern_idx,
                pattern: current,
            });
            eng.module.patterns[snap.pattern_idx] = snap.pattern;
            eng.module.modified = true;
        }
        drop(eng);
        self.set_status("Undo");
        self.clamp_all();
    }

    pub fn do_redo(&mut self) {
        let Some(snap) = self.redo.pop() else {
            self.set_status("Nothing to redo");
            return;
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(current) = eng.module.patterns.get(snap.pattern_idx).cloned() {
            self.undo.push(PatternSnapshot {
                pattern_idx: snap.pattern_idx,
                pattern: current,
            });
            eng.module.patterns[snap.pattern_idx] = snap.pattern;
            eng.module.modified = true;
        }
        drop(eng);
        self.set_status("Redo");
        self.clamp_all();
    }

    pub fn cursor_cell(&self, eng: &Engine) -> Cell {
        let pat_idx = self.current_pattern_index(&eng.module);
        eng.module
            .pattern_at(pat_idx)
            .map(|p| p.get(self.cursor_row, self.cursor_channel, eng.module.channels))
            .unwrap_or_default()
    }

    // ---- Numeric field helpers --------------------------------------------

    pub fn active_env<'a>(&self, ins: &'a Instrument) -> &'a Envelope {
        match self.env_edit {
            EnvKind::Vol => &ins.vol_env,
            EnvKind::Pan => &ins.pan_env,
        }
    }

    pub fn active_env_mut<'a>(&self, ins: &'a mut Instrument) -> &'a mut Envelope {
        match self.env_edit {
            EnvKind::Vol => &mut ins.vol_env,
            EnvKind::Pan => &mut ins.pan_env,
        }
    }

    pub fn num_field_value(&self, eng: &Engine, field: NumField) -> i32 {
        let ins_idx = (self.selected_instrument.max(1) - 1) as usize;
        let Some(ins) = eng.module.instruments.get(ins_idx) else {
            return 0;
        };
        let smp = ins.samples.get(self.selected_sample);
        match field {
            NumField::VolSustain => ins.vol_env.sustain as i32,
            NumField::VolLoopStart => ins.vol_env.loop_start as i32,
            NumField::VolLoopEnd => ins.vol_env.loop_end as i32,
            NumField::PanSustain => ins.pan_env.sustain as i32,
            NumField::PanLoopStart => ins.pan_env.loop_start as i32,
            NumField::PanLoopEnd => ins.pan_env.loop_end as i32,
            NumField::Fadeout => ins.fadeout as i32,
            NumField::VibType => ins.vibrato.kind as i32,
            NumField::VibSweep => ins.vibrato.sweep as i32,
            NumField::VibDepth => ins.vibrato.depth as i32,
            NumField::VibRate => ins.vibrato.rate as i32,
            NumField::SmpVolume => smp.map(|s| s.volume as i32).unwrap_or(0),
            NumField::SmpFinetune => smp.map(|s| s.finetune as i32).unwrap_or(0),
            NumField::SmpPanning => smp.map(|s| s.panning as i32).unwrap_or(0),
            NumField::SmpRelNote => smp.map(|s| s.rel_note as i32).unwrap_or(0),
            NumField::SmpLoopStart => smp.map(|s| s.loop_start as i32).unwrap_or(0),
            NumField::SmpLoopLength => smp.map(|s| s.loop_length as i32).unwrap_or(0),
        }
    }

    /// Apply a raw numeric entry (value already parsed according to field format).
    pub fn set_num_field(&mut self, eng: &mut Engine, field: NumField, value: i32) {
        let ins_idx = (self.selected_instrument.max(1) - 1) as usize;
        let sample_idx = self.selected_sample;
        let Some(ins) = eng.module.instruments.get_mut(ins_idx) else {
            return;
        };
        let mut changed = true;
        match field {
            NumField::VolSustain => {
                let last = ins.vol_env.points.len().saturating_sub(1) as i32;
                ins.vol_env.sustain = value.clamp(0, last.max(0)) as u8;
            }
            NumField::VolLoopStart => {
                let last = ins.vol_env.points.len().saturating_sub(1) as i32;
                let v = value.clamp(0, last.max(0)) as u8;
                ins.vol_env.loop_start = v;
                if ins.vol_env.loop_end < v {
                    ins.vol_env.loop_end = v;
                }
            }
            NumField::VolLoopEnd => {
                let last = ins.vol_env.points.len().saturating_sub(1) as i32;
                let v = value.clamp(0, last.max(0)) as u8;
                ins.vol_env.loop_end = v.max(ins.vol_env.loop_start);
            }
            NumField::PanSustain => {
                let last = ins.pan_env.points.len().saturating_sub(1) as i32;
                ins.pan_env.sustain = value.clamp(0, last.max(0)) as u8;
            }
            NumField::PanLoopStart => {
                let last = ins.pan_env.points.len().saturating_sub(1) as i32;
                let v = value.clamp(0, last.max(0)) as u8;
                ins.pan_env.loop_start = v;
                if ins.pan_env.loop_end < v {
                    ins.pan_env.loop_end = v;
                }
            }
            NumField::PanLoopEnd => {
                let last = ins.pan_env.points.len().saturating_sub(1) as i32;
                let v = value.clamp(0, last.max(0)) as u8;
                ins.pan_env.loop_end = v.max(ins.pan_env.loop_start);
            }
            NumField::Fadeout => ins.fadeout = value.clamp(0, 0x0FFF) as u16,
            NumField::VibType => ins.vibrato.kind = value.clamp(0, 3) as u8,
            NumField::VibSweep => ins.vibrato.sweep = value.clamp(0, 255) as u8,
            NumField::VibDepth => ins.vibrato.depth = value.clamp(0, 255) as u8,
            NumField::VibRate => ins.vibrato.rate = value.clamp(0, 255) as u8,
            NumField::SmpVolume
            | NumField::SmpFinetune
            | NumField::SmpPanning
            | NumField::SmpRelNote
            | NumField::SmpLoopStart
            | NumField::SmpLoopLength => {
                let Some(smp) = ins.samples.get_mut(sample_idx) else {
                    return;
                };
                let len = smp.data.len();
                match field {
                    NumField::SmpVolume => smp.volume = value.clamp(0, 64) as u8,
                    NumField::SmpFinetune => smp.finetune = value.clamp(-128, 127) as i8,
                    NumField::SmpPanning => smp.panning = value.clamp(0, 255) as u8,
                    NumField::SmpRelNote => smp.rel_note = value.clamp(-128, 127) as i8,
                    NumField::SmpLoopStart => {
                        smp.loop_start = value.clamp(0, len as i32) as u32;
                        if (smp.loop_start as usize) + (smp.loop_length as usize) > len {
                            smp.loop_length = (len - smp.loop_start as usize) as u32;
                        }
                    }
                    NumField::SmpLoopLength => {
                        let start = smp.loop_start as usize;
                        smp.loop_length = value.clamp(0, len.saturating_sub(start) as i32) as u32;
                    }
                    _ => {}
                }
            }
        }
        let _ = &mut changed;
        eng.module.modified = true;
    }

    /// Feed a character into the currently selected numeric field.
    pub fn num_field_input(&mut self, c: char) -> bool {
        let Some(field) = self.selected_field else {
            return false;
        };
        let c = c.to_ascii_uppercase();
        let allowed = if field.is_signed_decimal() && c == '-' {
            self.num_edit.as_ref().map(|e| e.len == 0).unwrap_or(true)
        } else if field.is_decimal() || field.is_signed_decimal() {
            c.is_ascii_digit()
        } else {
            c.is_ascii_hexdigit()
        };
        if !allowed {
            return false;
        }
        if field.is_signed_decimal()
            && c == '-'
            && self.num_edit.as_ref().map(|e| e.len > 0).unwrap_or(false)
        {
            return false;
        }
        let max_digits = field.max_digits();
        let state = self.num_edit.get_or_insert(NumEditState {
            field,
            buffer: [' '; 8],
            len: 0,
        });
        if state.field != field {
            *state = NumEditState {
                field,
                buffer: [' '; 8],
                len: 0,
            };
        }
        if state.len >= max_digits {
            // Start over when the digit budget is full.
            state.len = 0;
        }
        if !state.push(c) {
            return false;
        }
        let text = state.as_string();
        let value = if field.is_signed_decimal() || field.is_decimal() {
            text.parse::<i32>().unwrap_or(0)
        } else {
            i32::from_str_radix(&text, 16).unwrap_or(0)
        };
        let value = if field == NumField::SmpFinetune {
            // Two hex digits represent a signed byte (00..FF -> -128..127).
            let b = value as u8;
            b as i8 as i32
        } else {
            value
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        self.set_num_field(&mut eng, field, value);
        true
    }

    pub fn num_field_backspace(&mut self) {
        let Some(field) = self.selected_field else {
            return;
        };
        if let Some(state) = self.num_edit.as_mut() {
            if state.field == field {
                if state.pop() {
                    let text = state.as_string();
                    let value = if field.is_signed_decimal() || field.is_decimal() {
                        if text == "-" || text.is_empty() {
                            0
                        } else {
                            text.parse::<i32>().unwrap_or(0)
                        }
                    } else if text.is_empty() {
                        0
                    } else {
                        i32::from_str_radix(&text, 16).unwrap_or(0)
                    };
                    let value = if field == NumField::SmpFinetune {
                        value as u8 as i8 as i32
                    } else {
                        value
                    };
                    let __engine_arc = Arc::clone(&self.engine);
                    let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    self.set_num_field(&mut eng, field, value);
                }
            }
        }
    }

    pub fn clear_num_edit(&mut self) {
        self.num_edit = None;
    }

    // ---- Instrument screen actions ----------------------------------------

    pub fn env_toggle_flag(&mut self, kind: EnvKind, flag: u8) {
        let ins_idx = (self.selected_instrument - 1) as usize;
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
            let env = match kind {
                EnvKind::Vol => &mut ins.vol_env,
                EnvKind::Pan => &mut ins.pan_env,
            };
            if env.points.is_empty() {
                // Give empty envelopes a sensible default shape when first enabled.
                let center = match kind {
                    EnvKind::Vol => 64,
                    EnvKind::Pan => 32,
                };
                env.points = vec![(0, center), (63, center)];
            }
            env.flags ^= flag;
            if env.loop_start as usize >= env.points.len() {
                env.loop_start = 0;
            }
            if env.loop_end as usize >= env.points.len() {
                env.loop_end = env.points.len().saturating_sub(1) as u8;
            }
            if env.loop_end < env.loop_start {
                env.loop_end = env.loop_start;
            }
            ins.vol_env.points.truncate(MAX_ENVELOPE_POINTS);
            ins.pan_env.points.truncate(MAX_ENVELOPE_POINTS);
            eng.module.modified = true;
        }
        drop(eng);
        self.env_point_sel = None;
    }

    pub fn env_cycle_sustain_after_point_change(&mut self, kind: EnvKind, chosen_idx: usize) {
        let ins_idx = (self.selected_instrument - 1) as usize;
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
            let env = match kind {
                EnvKind::Vol => &mut ins.vol_env,
                EnvKind::Pan => &mut ins.pan_env,
            };
            let last = env.points.len().saturating_sub(1) as u8;
            let _ = chosen_idx;
            env.sustain = env.sustain.min(last);
            env.loop_start = env.loop_start.min(last);
            env.loop_end = env.loop_end.clamp(env.loop_start, last);
        }
    }

    // ---- Sample operations -------------------------------------------------

    pub fn selected_sample_mut<'a>(&self, ins: &'a mut Instrument) -> Option<&'a mut Sample> {
        ins.samples.get_mut(self.selected_sample)
    }

    pub fn selected_sample_ref<'a>(&self, ins: &'a Instrument) -> Option<&'a Sample> {
        ins.samples.get(self.selected_sample)
    }

    pub fn sample_op(&mut self, op: SampleOp) {
        let ins_idx = (self.selected_instrument - 1) as usize;
        let smp_idx = self.selected_sample;
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let Some(ins) = eng.module.instruments.get_mut(ins_idx) else {
            return;
        };
        let Some(smp) = ins.samples.get_mut(smp_idx) else {
            drop(eng);
            self.set_status("No sample selected");
            return;
        };
        let len = smp.data.len();
        let sel = self.wave_sel;
        let mut msg = String::new();
        match op {
            SampleOp::Normalize => {
                let peak = smp.data.iter().fold(0.0f32, |a, b| a.max(b.abs()));
                if peak > 1e-6 {
                    let gain = 0.95 / peak;
                    for x in &mut smp.data {
                        *x = (*x * gain).clamp(-1.0, 1.0);
                    }
                    msg = format!("Normalized (gain x{:.2})", gain);
                }
            }
            SampleOp::Reverse => {
                smp.data.reverse();
                if smp.loop_type != LoopType::None && smp.loop_length > 0 {
                    let end = smp.loop_start + smp.loop_length;
                    if end as usize <= len {
                        smp.loop_start = (len as u32).saturating_sub(end);
                    }
                }
                self.wave_sel = None;
                msg = "Reversed sample".into();
            }
            SampleOp::Crop => {
                if let Some((a, b)) = sel {
                    let (a, b) = (a.min(len), b.min(len));
                    if b > a + 1 {
                        smp.data = smp.data[a..b].to_vec();
                        let new_len = smp.data.len() as u32;
                        if smp.loop_type != LoopType::None && smp.loop_length > 0 {
                            let ls = smp.loop_start;
                            let le = ls + smp.loop_length;
                            if ls >= a as u32 && le <= b as u32 {
                                smp.loop_start = ls - a as u32;
                            } else {
                                smp.loop_type = LoopType::None;
                                smp.loop_start = 0;
                                smp.loop_length = 0;
                            }
                        }
                        smp.loop_start = smp.loop_start.min(new_len);
                        smp.loop_length = smp.loop_length.min(new_len - smp.loop_start);
                        self.wave_sel = None;
                        msg = format!("Cropped to {} frames", new_len);
                    } else {
                        msg = "Selection too small to crop".into();
                    }
                } else {
                    msg = "Select a range on the waveform first".into();
                }
            }
            SampleOp::Silence => {
                if let Some((a, b)) = sel {
                    for x in &mut smp.data[a.min(len)..b.min(len)] {
                        *x = 0.0;
                    }
                    msg = "Silenced selection".into();
                } else {
                    for x in &mut smp.data {
                        *x = 0.0;
                    }
                    msg = "Cleared sample".into();
                }
            }
            SampleOp::FadeIn | SampleOp::FadeOut => {
                let (a, b) = sel.unwrap_or((0, len));
                let (a, b) = (a.min(len), b.min(len));
                let n = (b - a).max(1);
                for i in 0..(b - a) {
                    let g = i as f32 / n as f32;
                    let g = if op == SampleOp::FadeIn { g } else { 1.0 - g };
                    smp.data[a + i] *= g;
                }
                msg = if op == SampleOp::FadeIn {
                    "Applied fade in".into()
                } else {
                    "Applied fade out".into()
                };
            }
            SampleOp::AmpUp => {
                for x in &mut smp.data {
                    *x = (*x * 1.25).clamp(-1.0, 1.0);
                }
                msg = "Amplified +25%".into();
            }
            SampleOp::AmpDown => {
                for x in &mut smp.data {
                    *x *= 0.8;
                }
                msg = "Attenuated -20%".into();
            }
            SampleOp::LoopSel => {
                if let Some((a, b)) = sel {
                    let (a, b) = (a.min(len), b.min(len));
                    if b > a + 1 {
                        smp.loop_start = a as u32;
                        smp.loop_length = (b - a) as u32;
                        smp.loop_type = LoopType::Forward;
                        msg = format!("Loop set {}+{}", a, b - a);
                    } else {
                        msg = "Selection too small for a loop".into();
                    }
                } else {
                    msg = "Select a loop range first".into();
                }
            }
            SampleOp::LoopOff => {
                smp.loop_type = LoopType::None;
                smp.loop_start = 0;
                smp.loop_length = 0;
                msg = "Loop disabled".into();
            }
            SampleOp::ClearSel => {
                self.wave_sel = None;
                msg = "Selection cleared".into();
            }
        }
        if !msg.is_empty() {
            eng.module.modified = true;
        }
        drop(eng);
        if !msg.is_empty() {
            self.set_status(msg);
        }
    }

    // ---- Undo helpers for sample delete etc. (not tracked) -----------------

    // ---- File workflows ----------------------------------------------------

    pub fn module_display_name(&self) -> String {
        let __engine_arc = Arc::clone(&self.engine);
        let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if eng.module.name.is_empty() {
            "untitled".to_string()
        } else {
            eng.module.name.clone()
        }
    }

    pub fn sanitize_filename(s: &str, default: &str, ext: &str) -> String {
        let mut out: String = s
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.' | '(' | ')') {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        out = out.trim().replace(' ', "_");
        if out.is_empty() {
            out = default.to_string();
        }
        if !out.to_lowercase().ends_with(ext) {
            out.push_str(ext);
        }
        out
    }

    pub fn default_save_name(&self) -> String {
        let name = self.module_display_name();
        Self::sanitize_filename(&name, "untitled", ".xm")
    }

    pub fn default_save_project_name(&self) -> String {
        let name = self.module_display_name();
        Self::sanitize_filename(&name, "untitled", ".loomtrak")
    }

    pub fn default_export_name(&self) -> String {
        let name = self.module_display_name();
        Self::sanitize_filename(&name, "song", ".wav")
    }

    pub fn default_export_mod_name(&self) -> String {
        let name = self.module_display_name();
        Self::sanitize_filename(&name, "song", ".mod")
    }

    pub fn open_file_browser(&mut self, mode: FileMode) {
        let dir = if self.last_dir.is_dir() {
            self.last_dir.clone()
        } else {
            std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
        };
        let filename = match mode {
            FileMode::SaveModule => self.default_save_name(),
            FileMode::SaveProject => self.default_save_project_name(),
            FileMode::ExportWav => self.default_export_name(),
            FileMode::ExportMod => self.default_export_mod_name(),
            _ => String::new(),
        };
        let mut state = FileState {
            mode,
            dir: dir.clone(),
            entries: Vec::new(),
            selected: 0,
            scroll: 0,
            filename,
            filename_focus: matches!(
                mode,
                FileMode::SaveModule
                    | FileMode::SaveProject
                    | FileMode::ExportWav
                    | FileMode::ExportMod
            ),
            error: None,
        };
        Self::refresh_file_entries(&mut state);
        self.dialog = Some(Dialog::File(state));
    }

    fn file_matches_mode(mode: FileMode, name: &str) -> bool {
        let lower = name.to_ascii_lowercase();
        match mode {
            FileMode::OpenModule => {
                lower.ends_with(".xm") || lower.ends_with(".mod") || lower.ends_with(".loomtrak")
            }
            FileMode::SaveModule => lower.ends_with(".xm"),
            FileMode::SaveProject => lower.ends_with(".loomtrak"),
            FileMode::ExportWav | FileMode::ImportSample => lower.ends_with(".wav"),
            FileMode::ExportMod => lower.ends_with(".mod"),
        }
    }

    pub fn refresh_file_entries(state: &mut FileState) {
        let mut entries = Vec::new();
        if let Some(parent) = state.dir.parent() {
            entries.push(FileEntry {
                name: "..".into(),
                path: parent.to_path_buf(),
                is_dir: true,
            });
        }
        let mut dirs: Vec<FileEntry> = Vec::new();
        let mut files: Vec<FileEntry> = Vec::new();
        if let Ok(rd) = std::fs::read_dir(&state.dir) {
            for e in rd.flatten() {
                let path = e.path();
                let name = e.file_name().to_string_lossy().to_string();
                if name.starts_with('.') {
                    continue;
                }
                let is_dir = path.is_dir();
                if is_dir {
                    dirs.push(FileEntry {
                        name,
                        path,
                        is_dir: true,
                    });
                } else if Self::file_matches_mode(state.mode, &name)
                    || state.mode == FileMode::SaveModule
                        && name.to_ascii_lowercase().ends_with(".xm")
                {
                    files.push(FileEntry {
                        name,
                        path,
                        is_dir: false,
                    });
                }
            }
        }
        dirs.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        });
        files.sort_by(|a, b| {
            a.name
                .to_ascii_lowercase()
                .cmp(&b.name.to_ascii_lowercase())
        });
        entries.extend(dirs);
        entries.extend(files);
        state.entries = entries;
        state.selected = state.selected.min(state.entries.len().saturating_sub(1));
        state.error = None;
    }

    pub fn file_cancel(&mut self) {
        self.dialog = None;
        self.set_status("Cancelled");
    }

    pub fn file_confirm(&mut self) {
        let Some(Dialog::File(state)) = self.dialog.as_mut() else {
            return;
        };
        match state.mode {
            FileMode::SaveModule
            | FileMode::SaveProject
            | FileMode::ExportWav
            | FileMode::ExportMod => {
                let fname = state.filename.trim().to_string();
                if fname.is_empty() {
                    state.error = Some("Enter a file name".into());
                    return;
                }
                if fname.contains('/') || fname.contains('\\') || fname == "." || fname == ".." {
                    state.error = Some("File name must not contain path separators".into());
                    return;
                }
                let ext = match state.mode {
                    FileMode::SaveModule => ".xm",
                    FileMode::SaveProject => ".loomtrak",
                    FileMode::ExportMod => ".mod",
                    _ => ".wav",
                };
                let mut fname = fname;
                if !fname.to_ascii_lowercase().ends_with(ext) {
                    fname.push_str(ext);
                }
                let path = state.dir.join(&fname);
                let mode = state.mode;
                if path.exists() {
                    self.dialog = Some(Dialog::Confirm {
                        title: "Confirm overwrite".into(),
                        message: format!("{} already exists.\nOverwrite it?", path.display()),
                        action: ConfirmAction::SaveOverwrite { path, mode },
                    });
                } else {
                    self.dialog = None;
                    self.perform_save(path, mode);
                }
            }
            FileMode::OpenModule | FileMode::ImportSample => {
                if let Some(entry) = state.entries.get(state.selected).cloned() {
                    if entry.is_dir {
                        self.file_enter_dir(entry.path);
                    } else {
                        let path = entry.path.clone();
                        let mode = state.mode;
                        self.dialog = None;
                        match mode {
                            FileMode::OpenModule => self.confirm_or_open_module(path),
                            FileMode::ImportSample => self.import_sample_from(path),
                            _ => {}
                        }
                    }
                }
            }
        }
    }

    pub fn file_enter_dir(&mut self, dir: PathBuf) {
        if let Some(Dialog::File(state)) = self.dialog.as_mut() {
            state.dir = dir;
            state.selected = 0;
            state.scroll = 0;
            Self::refresh_file_entries(state);
        }
    }

    pub fn file_go_parent(&mut self) {
        let parent = match self.dialog.as_ref() {
            Some(Dialog::File(state)) => state.dir.parent().map(|p| p.to_path_buf()),
            _ => None,
        };
        if let Some(p) = parent {
            self.file_enter_dir(p);
        }
    }

    pub fn file_click_entry(&mut self, idx: usize) {
        let Some(Dialog::File(state)) = self.dialog.as_mut() else {
            return;
        };
        let Some(entry) = state.entries.get(idx).cloned() else {
            return;
        };
        state.selected = idx;
        match state.mode {
            FileMode::OpenModule | FileMode::ImportSample => {
                if entry.is_dir {
                    self.file_enter_dir(entry.path);
                } else {
                    let mode = state.mode;
                    let path = entry.path.clone();
                    self.dialog = None;
                    match mode {
                        FileMode::OpenModule => self.confirm_or_open_module(path),
                        FileMode::ImportSample => self.import_sample_from(path),
                        _ => {}
                    }
                }
            }
            FileMode::SaveModule
            | FileMode::SaveProject
            | FileMode::ExportWav
            | FileMode::ExportMod => {
                if entry.is_dir {
                    self.file_enter_dir(entry.path);
                } else {
                    if let Some(Dialog::File(state)) = self.dialog.as_mut() {
                        state.filename = entry.name.clone();
                        state.filename_focus = true;
                        state.error = None;
                    }
                }
            }
        }
    }

    pub fn confirm_or_open_module(&mut self, path: PathBuf) {
        let modified = self.lock().module.modified;
        if modified {
            self.dialog = Some(Dialog::Confirm {
                title: "Unsaved changes".into(),
                message: "The current module has unsaved changes.\nDiscard them and open the selected file?".into(),
                action: ConfirmAction::OpenPath(path),
            });
        } else {
            self.load_module_from(&path);
        }
    }

    pub fn load_module_from(&mut self, path: &Path) {
        match load_module(path) {
            Ok(module) => {
                let name = module.name.clone();
                {
                    let __engine_arc = Arc::clone(&self.engine);
                    let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    eng.stop();
                    eng.set_module(module);
                }
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        self.last_dir = parent.to_path_buf();
                    }
                }
                self.undo.clear();
                self.redo.clear();
                self.pattern_sel = None;
                self.pattern_clip = None;
                self.selected_order = 0;
                self.order_scroll = 0;
                self.deck_order_scroll = 0;
                self.side_order_scroll = 0;
                self.cursor_row = 0;
                self.cursor_channel = 0;
                self.cursor_pos = 0;
                self.scroll_row = 0;
                self.scroll_channel = 0;
                self.arr_scroll = 0;
                self.selected_instrument = 1;
                self.selected_sample = 0;
                self.wave_sel = None;
                self.env_point_sel = None;
                self.selected_field = None;
                self.num_edit = None;
                self.clamp_all();
                let shown = if name.is_empty() {
                    path.display().to_string()
                } else {
                    name
                };
                self.set_status(format!("Loaded '{}'", shown));
            }
            Err(e) => {
                self.dialog = Some(Dialog::Message {
                    title: "Load failed".into(),
                    lines: wrap_text(&format!("{e}"), 62),
                    error: true,
                });
            }
        }
    }

    pub fn perform_save(&mut self, path: PathBuf, mode: FileMode) {
        match mode {
            FileMode::SaveProject => {
                let result = {
                    let __engine_arc = Arc::clone(&self.engine);
                    let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    let r = crate::project::write_project(&path, &eng.module);
                    if r.is_ok() {
                        eng.module.path = Some(path.clone());
                        eng.module.modified = false;
                    }
                    r
                };
                match result {
                    Ok(()) => {
                        if let Some(parent) = path.parent() {
                            if !parent.as_os_str().is_empty() {
                                self.last_dir = parent.to_path_buf();
                            }
                        }
                        self.set_status(format!("Saved project {}", path.display()));
                    }
                    Err(e) => {
                        self.dialog = Some(Dialog::Message {
                            title: "Project save failed".into(),
                            lines: wrap_text(&format!("{e}"), 62),
                            error: true,
                        });
                    }
                }
            }
            FileMode::SaveModule => {
                let (result, flattened) = {
                    let __engine_arc = Arc::clone(&self.engine);
                    let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    let had_arranger = eng.module.has_arranger_overrides();
                    let r = save_module(&path, &eng.module);
                    if r.is_ok() {
                        eng.module.path = Some(path.clone());
                        eng.module.modified = false;
                    }
                    (r, had_arranger)
                };
                match result {
                    Ok(()) => {
                        if let Some(parent) = path.parent() {
                            if !parent.as_os_str().is_empty() {
                                self.last_dir = parent.to_path_buf();
                            }
                        }
                        if flattened {
                            self.set_status(format!(
                                "Saved {} (arranger flattened to patterns; use Save Project to keep the matrix)",
                                path.display()
                            ));
                        } else {
                            self.set_status(format!("Saved {}", path.display()));
                        }
                    }
                    Err(e) => {
                        self.dialog = Some(Dialog::Message {
                            title: "Save failed".into(),
                            lines: wrap_text(&format!("{e}"), 62),
                            error: true,
                        });
                    }
                }
            }
            FileMode::ExportWav => self.start_wav_export(path),
            FileMode::ExportMod => {
                let module = { self.lock().module.clone() };
                match crate::modfile::save_mod(&path, &module) {
                    Ok(report) => {
                        if let Some(parent) = path.parent() {
                            if !parent.as_os_str().is_empty() {
                                self.last_dir = parent.to_path_buf();
                            }
                        }
                        let summary = format!(
                            "Exported ProTracker MOD: {} ({} ch, {} patterns, {} samples, {} orders)",
                            path.display(),
                            report.channels_used,
                            report.patterns_written,
                            report.sample_slots,
                            report.orders_written
                        );
                        if report.warnings.is_empty() {
                            self.set_status(summary);
                        } else {
                            let mut lines = vec![summary, String::new()];
                            for w in &report.warnings {
                                lines.extend(wrap_text(&format!("- {w}"), 60));
                            }
                            self.dialog = Some(Dialog::Message {
                                title: "MOD exported with changes".into(),
                                lines,
                                error: false,
                            });
                        }
                    }
                    Err(e) => {
                        self.dialog = Some(Dialog::Message {
                            title: "MOD export failed".into(),
                            lines: wrap_text(&format!("{e}"), 62),
                            error: true,
                        });
                    }
                }
            }
            _ => {}
        }
    }

    /// Start a non-blocking WAV render on a background thread and show the
    /// progress dialog. The module is cloned, so playback/editing can continue
    /// conceptually and cancelling never leaves a partial destination file.
    pub fn start_wav_export(&mut self, path: PathBuf) {
        let module = { self.lock().module.clone() };
        let job = wavexport::spawn_wav_export(
            module,
            path,
            wavexport::EXPORT_SAMPLE_RATE,
            wavexport::EXPORT_MAX_SECONDS,
        );
        self.wav_export = Some(job);
        self.dialog = Some(Dialog::WavExport);
        self.set_status("Rendering WAV...");
    }

    pub fn cancel_wav_export(&mut self) {
        if let Some(job) = self.wav_export.as_ref() {
            job.cancel();
            self.set_status("Cancelling WAV export...");
        }
    }

    /// Poll the background exporter once per UI frame. On completion it closes
    /// the progress modal and reports success, cancellation or an error.
    pub fn poll_wav_export(&mut self) {
        let Some(outcome) = self.wav_export.as_mut().and_then(|j| j.take_outcome()) else {
            return;
        };
        self.wav_export = None;
        if matches!(self.dialog, Some(Dialog::WavExport)) {
            self.dialog = None;
        }
        match outcome {
            WavExportOutcome::Completed(done) => {
                if let Some(parent) = done.path.parent() {
                    if !parent.as_os_str().is_empty() {
                        self.last_dir = parent.to_path_buf();
                    }
                }
                self.set_status(format!(
                    "Exported {} ({:.1}s)",
                    done.path.display(),
                    done.seconds
                ));
            }
            WavExportOutcome::Cancelled => {
                self.set_status("WAV export cancelled");
            }
            WavExportOutcome::Failed(e) => {
                self.dialog = Some(Dialog::Message {
                    title: "Export failed".into(),
                    lines: wrap_text(&e, 62),
                    error: true,
                });
            }
        }
    }

    // ---- Song Arranger -----------------------------------------------------

    pub fn ensure_arranger_visible(&mut self) {
        let total = self.lock().module.orders.len().max(1);
        if self.selected_order < self.arr_scroll {
            self.arr_scroll = self.selected_order;
        } else if self.selected_order >= self.arr_scroll + ARR_VISIBLE {
            self.arr_scroll = self.selected_order + 1 - ARR_VISIBLE;
        }
        let max_scroll = total.saturating_sub(ARR_VISIBLE);
        if self.arr_scroll > max_scroll {
            self.arr_scroll = max_scroll;
        }
    }

    pub fn select_arranger_slot(&mut self, slot: usize) {
        let len = self.lock().module.orders.len().max(1);
        self.selected_order = slot.min(len - 1);
        self.ensure_arranger_visible();
    }

    pub fn select_arranger_cell(&mut self, slot: usize, ch: usize) {
        let (len, channels) = {
            let eng = self.lock();
            (eng.module.orders.len().max(1), eng.module.channels.max(1))
        };
        self.selected_order = slot.min(len - 1);
        self.cursor_channel = ch.min(channels - 1);
        self.ensure_cursor_visible();
        self.ensure_arranger_visible();
    }

    pub fn open_lane_picker(&mut self) {
        let (slot, ch, cur) = {
            let eng = self.lock();
            let slot = self
                .selected_order
                .min(eng.module.orders.len().saturating_sub(1));
            let ch = self
                .cursor_channel
                .min(eng.module.channels.saturating_sub(1));
            (slot, ch, eng.module.lane_ref(slot, ch))
        };
        let selected = match cur {
            LaneRef::Primary => 0,
            LaneRef::Off => 1,
            LaneRef::Pattern(p) => 2 + p as usize,
        };
        let mut state = LanePickerState {
            slot,
            ch,
            selected,
            scroll: 0,
        };
        // Center the selected entry in the visible list.
        let visible = LANE_PICKER_VISIBLE;
        if state.selected >= visible {
            state.scroll = state.selected + 1 - visible;
        }
        self.dialog = Some(Dialog::LanePicker(state));
    }

    pub fn lane_picker_apply(&mut self, choice: usize) {
        let Some(Dialog::LanePicker(state)) = self.dialog.as_ref() else {
            return;
        };
        let (slot, ch) = (state.slot, state.ch);
        let patterns_len = self.lock().module.patterns.len();
        let lane = match choice {
            0 => LaneRef::Primary,
            1 => LaneRef::Off,
            n if n >= 2 && n - 2 < patterns_len => LaneRef::Pattern((n - 2) as u16),
            _ => LaneRef::Primary,
        };
        self.dialog = None;
        self.set_arranger_lane(slot, ch, lane);
    }

    pub fn set_arranger_lane(&mut self, slot: usize, ch: usize, lane: LaneRef) {
        let (changed, primary, ch_count) = {
            let mut eng = self.lock();
            let changed = eng.module.set_lane_ref(slot, ch, lane);
            let primary = eng.module.pattern_for_order(slot);
            let ch_count = eng.module.channels;
            if changed {
                eng.module.modified = true;
            }
            (changed, primary, ch_count)
        };
        let _ = ch_count;
        if !changed {
            self.set_status("Lane unchanged");
            return;
        }
        let desc = match lane {
            LaneRef::Primary => format!("Primary (P{:02X})", primary),
            LaneRef::Off => "OFF (silent)".to_string(),
            LaneRef::Pattern(p) if p as usize == primary => {
                format!("Primary (P{:02X})", primary)
            }
            LaneRef::Pattern(p) => format!("P{:02X}", p),
        };
        self.set_status(format!(
            "Arranger slot {:02X} ch {:02X} -> {}",
            slot,
            ch + 1,
            desc
        ));
    }

    pub fn arranger_clear_lane(&mut self) {
        let (slot, ch) = {
            let eng = self.lock();
            (
                self.selected_order
                    .min(eng.module.orders.len().saturating_sub(1)),
                self.cursor_channel
                    .min(eng.module.channels.saturating_sub(1)),
            )
        };
        self.set_arranger_lane(slot, ch, LaneRef::Primary);
    }

    pub fn arranger_off_lane(&mut self) {
        let (slot, ch, cur) = {
            let eng = self.lock();
            let slot = self
                .selected_order
                .min(eng.module.orders.len().saturating_sub(1));
            let ch = self
                .cursor_channel
                .min(eng.module.channels.saturating_sub(1));
            (slot, ch, eng.module.lane_ref(slot, ch))
        };
        let lane = if cur == LaneRef::Off {
            LaneRef::Primary
        } else {
            LaneRef::Off
        };
        self.set_arranger_lane(slot, ch, lane);
    }

    /// Turn the selected arranger slot into a new full pattern: creates a
    /// unique copy of the slot's primary pattern, overlays all resolved lane
    /// content into it, assigns it to the slot and clears that slot's lane
    /// overrides. This is LoomTrak's "Make Unique / bake slot" operation.
    pub fn arranger_materialize_slot(&mut self) {
        let slot = {
            let eng = self.lock();
            self.selected_order
                .min(eng.module.orders.len().saturating_sub(1))
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let channels = eng.module.channels.max(1);
        if eng.module.patterns.len() >= MAX_PATTERNS {
            drop(eng);
            self.set_status("Pattern limit reached (256)");
            return;
        }
        let primary = eng.module.pattern_for_order(slot);
        let rows = eng
            .module
            .pattern_at(primary)
            .map(|p| p.rows)
            .unwrap_or(DEFAULT_ROWS);
        let mut pat = Pattern::new(rows, channels);
        for ch in 0..channels {
            for row in 0..rows {
                pat.set(row, ch, channels, eng.module.arranger_cell(slot, ch, row));
            }
        }
        let new_idx = eng.module.patterns.len();
        eng.module.patterns.push(pat);
        if slot < eng.module.orders.len() {
            eng.module.orders[slot] = new_idx as u16;
        }
        if let Some(arr) = eng.module.arranger.as_mut() {
            if let Some(lanes) = arr.slots.get_mut(slot) {
                for lane in lanes.iter_mut() {
                    *lane = LaneRef::Primary;
                }
            }
        }
        eng.module.sanitize_arranger();
        eng.module.modified = true;
        drop(eng);
        self.set_status(format!(
            "Slot {:02X} materialized as new pattern P{:02X}",
            slot, new_idx
        ));
        self.clamp_all();
    }

    pub fn lane_picker_move(&mut self, delta: i32) {
        let pattern_count = self.lock().module.patterns.len();
        let total = 2 + pattern_count;
        if let Some(Dialog::LanePicker(st)) = self.dialog.as_mut() {
            st.selected = (st.selected as i32 + delta).rem_euclid(total as i32) as usize;
            let visible = LANE_PICKER_VISIBLE;
            if st.selected < st.scroll {
                st.scroll = st.selected;
            } else if st.selected >= st.scroll + visible {
                st.scroll = st.selected + 1 - visible;
            }
            let max_scroll = total.saturating_sub(visible);
            st.scroll = st.scroll.min(max_scroll);
        }
    }

    pub fn quick_save(&mut self) {
        let path = self.lock().module.path.clone();
        if let Some(path) = path {
            let mode = if path
                .extension()
                .map(|e| e.eq_ignore_ascii_case("loomtrak"))
                .unwrap_or(false)
            {
                FileMode::SaveProject
            } else {
                FileMode::SaveModule
            };
            self.perform_save(path, mode);
        } else {
            self.open_file_browser(FileMode::SaveModule);
        }
    }

    pub fn import_sample_from(&mut self, path: PathBuf) {
        let wav_data = match wav::load_wav_file(&path) {
            Ok(w) => w,
            Err(e) => {
                self.dialog = Some(Dialog::Message {
                    title: "Import failed".into(),
                    lines: wrap_text(&format!("{}: {e}", path.display()), 62),
                    error: true,
                });
                return;
            }
        };
        let stem = path
            .file_stem()
            .map(|s| s.to_string_lossy().to_string())
            .unwrap_or_else(|| "Sample".into());
        let new_sample = wav::wav_to_sample(&wav_data, &stem);
        let frames = new_sample.data.len();
        let ins_idx = (self.selected_instrument - 1) as usize;
        let mut failed = false;
        let mut idx_out = 0usize;
        {
            let __engine_arc = Arc::clone(&self.engine);
            let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                if let Some(idx) = ins.add_sample(new_sample) {
                    idx_out = idx;
                    if ins.name.is_empty() {
                        ins.name = stem.chars().take(22).collect();
                    }
                    eng.module.modified = true;
                } else {
                    failed = true;
                }
            } else {
                failed = true;
            }
        }
        if failed {
            self.dialog = Some(Dialog::Message {
                title: "Import failed".into(),
                lines: vec!["This instrument already has the maximum of 16 samples.".into()],
                error: true,
            });
            return;
        }
        if let Some(parent) = path.parent() {
            self.last_dir = parent.to_path_buf();
        }
        self.selected_sample = idx_out;
        self.wave_sel = None;
        self.set_status(format!(
            "Imported '{}' ({} frames) into sample {}",
            stem,
            frames,
            idx_out + 1
        ));
    }

    pub fn new_blank_sample(&mut self) {
        let ins_idx = (self.selected_instrument - 1) as usize;
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
            let sample = Sample {
                name: "New Sample".into(),
                data: vec![0.0; 256],
                volume: 64,
                finetune: 0,
                panning: 128,
                rel_note: 0,
                loop_start: 0,
                loop_length: 0,
                loop_type: LoopType::None,
                bits: 16,
            };
            if let Some(idx) = ins.add_sample(sample) {
                if ins.name.is_empty() {
                    ins.name = "Instrument".into();
                }
                eng.module.modified = true;
                drop(eng);
                self.selected_sample = idx;
                self.set_status("Added blank sample (256 frames)");
            } else {
                drop(eng);
                self.set_status("Instrument already has 16 samples");
            }
        }
    }

    pub fn delete_selected_sample(&mut self) {
        let ins_idx = (self.selected_instrument - 1) as usize;
        let smp_idx = self.selected_sample;
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
            if smp_idx < ins.samples.len() {
                ins.remove_sample(smp_idx);
                eng.module.modified = true;
            }
        }
        drop(eng);
        self.wave_sel = None;
        self.clamp_selection();
        self.set_status("Deleted sample");
    }

    pub fn module_modified(&self) -> bool {
        self.lock().module.modified
    }

    // ---- Order / song settings ---------------------------------------------

    pub fn add_order(&mut self) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if eng.module.orders.len() >= MAX_ORDERS {
            drop(eng);
            self.set_status("Order list is full (256)");
            return;
        }
        let source_slot = self.selected_order.min(eng.module.orders.len() - 1);
        let insert_at = (self.selected_order + 1).min(eng.module.orders.len());
        let pat = eng.module.pattern_for_order(source_slot) as u16;
        eng.module
            .arranger_insert_slot(insert_at, Some(source_slot));
        eng.module.orders.insert(insert_at, pat);
        eng.module.sanitize_arranger();
        eng.module.modified = true;
        drop(eng);
        self.selected_order = insert_at;
        self.set_status("Added order");
    }

    pub fn remove_order(&mut self) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if eng.module.orders.len() <= 1 {
            drop(eng);
            self.set_status("Song must keep at least one order");
            return;
        }
        let idx = self.selected_order.min(eng.module.orders.len() - 1);
        eng.module.arranger_remove_slot(idx);
        eng.module.orders.remove(idx);
        eng.module.sanitize_arranger();
        if eng.module.restart_pos as usize >= eng.module.orders.len() {
            eng.module.restart_pos = 0;
        }
        eng.module.modified = true;
        drop(eng);
        let new_len = {
            let __engine_arc = Arc::clone(&self.engine);
            let g = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            let n = g.module.orders.len();
            n
        };
        self.selected_order = idx.min(new_len.saturating_sub(1));
        self.clamp_all();
        self.set_status("Removed order");
    }

    pub fn move_order(&mut self, delta: isize) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let len = eng.module.orders.len();
        if len < 2 {
            drop(eng);
            return;
        }
        let idx = self.selected_order.min(len - 1) as isize;
        let ni = idx + delta;
        if ni < 0 || ni >= len as isize {
            drop(eng);
            return;
        }
        eng.module.orders.swap(idx as usize, ni as usize);
        eng.module.arranger_swap_slots(idx as usize, ni as usize);
        eng.module.modified = true;
        drop(eng);
        self.selected_order = ni as usize;
    }

    pub fn change_order_pattern(&mut self, delta: i32) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let len = eng.module.orders.len();
        if len == 0 || eng.module.patterns.is_empty() {
            drop(eng);
            return;
        }
        let idx = self.selected_order.min(len - 1);
        let cur = eng.module.orders[idx] as i32;
        let np = eng.module.patterns.len() as i32;
        let next = (cur + delta).rem_euclid(np);
        eng.module.orders[idx] = next as u16;
        eng.module.sanitize_arranger();
        eng.module.modified = true;
    }

    pub fn add_new_pattern(&mut self) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if eng.module.patterns.len() >= MAX_PATTERNS {
            drop(eng);
            self.set_status("Pattern limit reached (256)");
            return;
        }
        let channels = eng.module.channels;
        let idx = eng.module.patterns.len();
        eng.module
            .patterns
            .push(Pattern::new(DEFAULT_ROWS, channels));
        if eng.module.orders.len() < MAX_ORDERS {
            let insert_at = (self.selected_order + 1).min(eng.module.orders.len());
            if eng.module.orders.len() == 1 && eng.module.orders[0] == 0 && idx == 1 {
                // Append; keeping order 0 is expected.
            }
            eng.module.arranger_insert_slot(insert_at, None);
            eng.module.orders.insert(insert_at, idx as u16);
            eng.module.sanitize_arranger();
            self.selected_order = insert_at;
        }
        eng.module.modified = true;
        drop(eng);
        self.set_status(format!("Created pattern {:02X}", idx));
        self.clamp_all();
    }

    pub fn adjust_song_param(&mut self, what: &str, delta: i32) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        match what {
            "speed" => {
                eng.module.speed =
                    (eng.module.speed as i32 + delta).clamp(1, MAX_SPEED as i32) as u16;
            }
            "bpm" => {
                eng.module.bpm =
                    (eng.module.bpm as i32 + delta).clamp(MIN_BPM as i32, MAX_BPM as i32) as u16;
            }
            "restart" => {
                let last = eng.module.orders.len().saturating_sub(1) as i32;
                let cur = eng.module.restart_pos as i32;
                eng.module.restart_pos = (cur + delta).clamp(0, last.max(0)) as u16;
            }
            "channels" => {
                let new_ch =
                    (eng.module.channels as i32 + delta).clamp(1, MAX_CHANNELS as i32) as usize;
                if new_ch != eng.module.channels {
                    let old = eng.module.channels;
                    for pat in &mut eng.module.patterns {
                        pat.resize_channels(new_ch, old);
                    }
                    eng.module.channels = new_ch;
                    eng.module.arranger_sync();
                }
            }
            "rows" => {
                let pat_idx = self.current_pattern_index(&eng.module);
                let channels = eng.module.channels;
                if let Some(pat) = eng.module.patterns.get_mut(pat_idx) {
                    let new_rows = (pat.rows as i32 + delta).clamp(1, MAX_ROWS as i32) as usize;
                    if new_rows != pat.rows {
                        pat.resize_rows(new_rows, channels);
                    }
                }
            }
            _ => {}
        }
        eng.module.modified = true;
        let ch = eng.module.channels;
        let pat_idx = self.current_pattern_index(&eng.module);
        let rows = eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
        drop(eng);
        if self.cursor_channel >= ch {
            self.cursor_channel = ch - 1;
        }
        if self.cursor_row >= rows {
            self.cursor_row = rows - 1;
        }
        self.clamp_all();
    }

    pub fn toggle_pause(&mut self) {
        let result = {
            let __engine_arc = Arc::clone(&self.engine);
            let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            eng.toggle_pause()
        };
        match result {
            Some(true) => self.set_status("Paused - press P or PAUSE button to resume"),
            Some(false) => self.set_status("Resumed"),
            None => self.set_status("Nothing is playing"),
        }
    }

    pub fn toggle_linear(&mut self) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let new = !eng.module.linear();
        eng.module.set_linear(new);
        eng.module.modified = true;
        drop(eng);
        self.set_status(if new {
            "Engine: XM linear periods"
        } else {
            "Engine: ProTracker Amiga periods"
        });
    }

    pub fn new_module(&mut self) {
        let module = Module::new(4);
        {
            let __engine_arc = Arc::clone(&self.engine);
            let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            eng.stop();
            eng.set_module(module);
        }
        self.undo.clear();
        self.redo.clear();
        self.pattern_sel = None;
        self.pattern_clip = None;
        self.selected_order = 0;
        self.order_scroll = 0;
        self.deck_order_scroll = 0;
        self.side_order_scroll = 0;
        self.cursor_row = 0;
        self.cursor_channel = 0;
        self.cursor_pos = 0;
        self.scroll_row = 0;
        self.scroll_channel = 0;
        self.arr_scroll = 0;
        self.selected_instrument = 1;
        self.selected_sample = 0;
        self.wave_sel = None;
        self.env_point_sel = None;
        self.screen = Screen::Pattern;
        self.set_status("New empty 4-channel module");
    }

    // ---- Prompts ------------------------------------------------------------

    pub fn open_rename_module(&mut self) {
        let value = self.lock().module.name.clone();
        self.dialog = Some(Dialog::Prompt {
            title: "Module name".into(),
            value,
            action: PromptAction::RenameModule,
            max_len: 20,
            help: "Enter = accept   Esc = cancel".into(),
        });
    }

    pub fn open_rename_tracker(&mut self) {
        let value = self.lock().module.tracker.clone();
        self.dialog = Some(Dialog::Prompt {
            title: "Author / Tracker (XM tracker field)".into(),
            value,
            action: PromptAction::RenameTracker,
            max_len: 20,
            help: "20 chars - stored in XM tracker field / projects   Enter=OK  Esc=cancel".into(),
        });
    }

    pub fn open_song_info(&mut self) {
        self.dialog = Some(Dialog::SongInfo);
    }

    pub fn open_rename_instrument(&mut self) {
        let n = self.selected_instrument;
        let value = self
            .lock()
            .module
            .instruments
            .get((n - 1) as usize)
            .map(|i| i.name.clone())
            .unwrap_or_default();
        self.dialog = Some(Dialog::Prompt {
            title: format!("Instrument {:02X} name", n),
            value,
            action: PromptAction::RenameInstrument(n),
            max_len: 22,
            help: "Enter = accept   Esc = cancel".into(),
        });
    }

    pub fn open_rename_sample(&mut self) {
        let n = self.selected_instrument;
        let si = self.selected_sample;
        let value = self
            .lock()
            .module
            .instruments
            .get((n - 1) as usize)
            .and_then(|i| i.samples.get(si))
            .map(|s| s.name.clone())
            .unwrap_or_default();
        self.dialog = Some(Dialog::Prompt {
            title: format!("Sample name (instrument {:02X}, sample {})", n, si + 1),
            value,
            action: PromptAction::RenameSample(n, si),
            max_len: 22,
            help: "Enter = accept   Esc = cancel".into(),
        });
    }

    pub fn commit_prompt(&mut self) {
        let Some(Dialog::Prompt { value, action, .. }) = self.dialog.take() else {
            return;
        };
        let trimmed = value.trim().to_string();
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        match action {
            PromptAction::RenameModule => eng.module.name = trimmed.chars().take(20).collect(),
            PromptAction::RenameTracker => {
                eng.module.tracker = if trimmed.is_empty() {
                    format!("LoomTrak {}", env!("CARGO_PKG_VERSION"))
                } else {
                    trimmed.chars().take(20).collect()
                };
            }
            PromptAction::RenameInstrument(n) => {
                if let Some(ins) = eng.module.instruments.get_mut((n - 1) as usize) {
                    ins.name = trimmed.chars().take(22).collect();
                }
            }
            PromptAction::RenameSample(n, si) => {
                if let Some(ins) = eng.module.instruments.get_mut((n - 1) as usize) {
                    if let Some(s) = ins.samples.get_mut(si) {
                        s.name = trimmed.chars().take(22).collect();
                    }
                }
            }
        }
        eng.module.modified = true;
        drop(eng);
        self.set_status("Renamed");
    }

    // ---- Live Jam clip launcher -------------------------------------------

    pub fn jam_page_count(&self, order_count: usize) -> usize {
        order_count.div_ceil(JAM_PER_PAGE).max(1)
    }

    /// Point the Jam page at the playing clip (when Jam is active) or at the
    /// selected order otherwise.
    pub fn sync_jam_page_to_focus(&mut self) {
        let (playing_jam, song_pos, len) = {
            let a = Arc::clone(&self.engine);
            let eng = a.lock().unwrap_or_else(|p| p.into_inner());
            (
                eng.playing && eng.mode == PlayMode::Jam,
                eng.song_pos,
                eng.module.orders.len().max(1),
            )
        };
        let focus = if playing_jam {
            song_pos
        } else {
            self.selected_order
        };
        let pages = self.jam_page_count(len);
        self.jam_page = (focus / JAM_PER_PAGE).min(pages - 1);
    }

    pub fn jam_change_page(&mut self, delta: i32) {
        let len = self.lock().module.orders.len().max(1);
        let pages = self.jam_page_count(len).max(1);
        let new_page = (self.jam_page as i32 + delta).clamp(0, pages as i32 - 1) as usize;
        if new_page != self.jam_page {
            if self.lock().playing && self.follow_playback {
                self.follow_playback = false;
                self.set_status("Playback follow paused (Ctrl+F to resume)");
            }
            self.jam_page = new_page;
            self.set_status(format!("Jam page {}/{}", new_page + 1, pages));
        }
    }

    pub fn jam_clip(&mut self, order: usize, immediate: bool) {
        let len = self.lock().module.orders.len().max(1);
        let target = order.min(len - 1);
        let pages = self.jam_page_count(len);
        let already_jam = {
            let a = Arc::clone(&self.engine);
            let eng = a.lock().unwrap_or_else(|p| p.into_inner());
            eng.playing && eng.mode == PlayMode::Jam
        };
        if already_jam && !immediate {
            let a = Arc::clone(&self.engine);
            let mut eng = a.lock().unwrap_or_else(|p| p.into_inner());
            eng.queue_jam_order(target);
            drop(eng);
            let pat = self.lock().module.pattern_for_order(target);
            self.set_status(format!(
                "Queued clip {:02X} (pattern {:02X}) for next pattern boundary",
                target, pat
            ));
        } else {
            let a = Arc::clone(&self.engine);
            let mut eng = a.lock().unwrap_or_else(|p| p.into_inner());
            eng.stop();
            eng.play_jam(target);
            drop(eng);
            self.selected_order = target;
            self.jam_page = (target / JAM_PER_PAGE).min(pages - 1);
            self.follow_playback = true;
            let pat = self.lock().module.pattern_for_order(target);
            self.set_status(format!(
                "Jam: playing clip {:02X} (pattern {:02X})",
                target, pat
            ));
        }
    }

    /// Preview a note in the Jam screen using the scale-lock settings.
    pub fn jam_preview_note(&mut self, raw_note: u8) {
        let note = if self.jam_scale_lock {
            snap_note_to_scale(raw_note, self.jam_root, self.jam_scale)
        } else {
            raw_note
        };
        self.jam_last_note = Some(note);
        let a = Arc::clone(&self.engine);
        let mut eng = a.lock().unwrap_or_else(|p| p.into_inner());
        eng.preview_note_on(self.selected_instrument, note);
        drop(eng);
        self.preview_active = true;
        self.preview_note = Some(note);
    }

    // ---- Action dispatch ----------------------------------------------------

    pub fn execute_action(&mut self, action: Action) {
        match action {
            Action::Tab(s) => {
                self.screen = s;
                self.num_edit = None;
                self.selected_field = None;
                self.pattern_sel = None;
                if s == Screen::Jam {
                    self.sync_jam_page_to_focus();
                }
            }
            Action::PlaySong => {
                self.follow_playback = true;
                let (order, _) = {
                    let __engine_arc = Arc::clone(&self.engine);
                    let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    eng.stop();
                    let len = eng.module.orders.len().max(1);
                    let start = 0.min(len - 1);
                    eng.play_song(start, 0);
                    (start, 0)
                };
                self.selected_order = order;
                self.set_status("Playing song");
            }
            Action::PlayPattern => {
                self.follow_playback = true;
                let pat = {
                    let __engine_arc = Arc::clone(&self.engine);
                    let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    eng.stop();
                    let pat = eng.module.pattern_for_order(
                        self.selected_order
                            .min(eng.module.orders.len().saturating_sub(1)),
                    );
                    eng.play_pattern(pat, 0);
                    pat
                };
                self.set_status(format!("Playing pattern {:02X}", pat));
            }
            Action::PlayFromCursor => {
                self.follow_playback = true;
                let (order, row) = (self.selected_order, self.cursor_row);
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                eng.stop();
                eng.play_song(order, row);
                drop(eng);
                self.set_status(format!("Playing from order {:02X}, row {:02X}", order, row));
            }
            Action::PauseResume => self.toggle_pause(),
            Action::Stop => {
                self.lock().stop();
                self.preview_active = false;
                self.preview_note = None;
                self.set_status("Stopped");
            }
            Action::InstrPrev => {
                let n = if self.selected_instrument <= 1 {
                    MAX_INSTRUMENTS as u8
                } else {
                    self.selected_instrument - 1
                };
                self.select_instrument(n);
            }
            Action::InstrNext => {
                let n = if self.selected_instrument as usize >= MAX_INSTRUMENTS {
                    1
                } else {
                    self.selected_instrument + 1
                };
                self.select_instrument(n);
            }
            Action::SamplePrev => {
                let count = self
                    .lock()
                    .module
                    .instruments
                    .get((self.selected_instrument - 1) as usize)
                    .map(|i| i.samples.len())
                    .unwrap_or(0);
                if count > 0 {
                    let n = if self.selected_sample == 0 {
                        count - 1
                    } else {
                        self.selected_sample - 1
                    };
                    self.select_sample(n);
                }
            }
            Action::SampleNext => {
                let count = self
                    .lock()
                    .module
                    .instruments
                    .get((self.selected_instrument - 1) as usize)
                    .map(|i| i.samples.len())
                    .unwrap_or(0);
                if count > 0 {
                    let n = (self.selected_sample + 1) % count;
                    self.select_sample(n);
                }
            }
            Action::OrderSelect(order) => {
                if self.lock().playing && self.follow_playback {
                    self.follow_playback = false;
                    self.set_status("Playback follow paused (Ctrl+F to resume)");
                }
                self.select_order(order);
                if self.screen == Screen::Pattern {
                    let pat = {
                        let __engine_arc = Arc::clone(&self.engine);
                        let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                        eng.module.pattern_for_order(self.selected_order)
                    };
                    let _ = pat;
                }
            }
            Action::ChannelMute(ch) | Action::MixerMute(ch) => {
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                if ch < eng.module.channels.min(MAX_CHANNELS) {
                    eng.mute[ch] = !eng.mute[ch];
                    let muted = eng.mute[ch];
                    drop(eng);
                    self.set_status(if muted {
                        format!("Channel {} muted", ch + 1)
                    } else {
                        format!("Channel {} unmuted", ch + 1)
                    });
                }
            }
            Action::ChannelSolo(ch) | Action::MixerSolo(ch) => {
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                if ch < eng.module.channels.min(MAX_CHANNELS) {
                    eng.solo[ch] = !eng.solo[ch];
                    let solo = eng.solo[ch];
                    drop(eng);
                    self.set_status(if solo {
                        format!("Channel {} soloed", ch + 1)
                    } else {
                        format!("Channel {} un-soloed", ch + 1)
                    });
                }
            }
            Action::FxAssistSelect(idx) => {
                if let Some(Dialog::FxAssist(st)) = self.dialog.as_mut() {
                    st.select_def(idx);
                }
                if idx < fx_assist::defs().len() {
                    self.fx_assist_last_def = Some(idx);
                }
            }
            Action::FxAssistSetControl(control, value) => {
                if let Some(Dialog::FxAssist(st)) = self.dialog.as_mut() {
                    st.set_control(control, value);
                }
            }
            Action::FxAssistStep(control, delta) => {
                if let Some(Dialog::FxAssist(st)) = self.dialog.as_mut() {
                    st.step_control(control, delta);
                }
            }
            Action::FxAssistSetParam(value) => {
                if let Some(Dialog::FxAssist(st)) = self.dialog.as_mut() {
                    st.set_param_raw(value);
                }
            }
            Action::FxAssistApply => self.fx_assist_apply(),
            Action::FxAssistApplyNext => self.fx_assist_apply_next(),
            Action::FxAssistClear => self.fx_assist_clear(),
            Action::FxAssistCancel => {
                self.dialog = None;
                self.fx_drag = None;
                self.set_status("FX Assist closed");
            }
            Action::WavExportCancel => self.cancel_wav_export(),
            Action::ArrangerPickLane => self.open_lane_picker(),
            Action::ArrangerClearLane => self.arranger_clear_lane(),
            Action::ArrangerOffLane => self.arranger_off_lane(),
            Action::ArrangerMaterializeSlot => self.arranger_materialize_slot(),
            Action::LanePickChoose(choice) => self.lane_picker_apply(choice),
            Action::LanePickCancel => {
                self.dialog = None;
                self.set_status("Lane picker closed");
            }
            Action::SongInfo => self.open_song_info(),
            Action::SongInfoName => self.open_rename_module(),
            Action::SongInfoTracker => self.open_rename_tracker(),
            Action::SongInfoClose => {
                self.dialog = None;
                self.set_status("Song info closed");
            }
            Action::OpenTutorial => {
                let total = tutorial::step_count();
                if total > 0 {
                    self.tutorial_step = self.tutorial_step.min(total - 1);
                }
                self.screen = Screen::Tutorial;
                self.set_status("Guided tutorial - Left/Right lessons, Enter next, Esc exit");
            }
            Action::TutorialPrev => {
                self.tutorial_step = self.tutorial_step.saturating_sub(1);
            }
            Action::TutorialNext => {
                let total = tutorial::step_count();
                if total == 0 {
                    return;
                }
                if self.tutorial_step + 1 < total {
                    self.tutorial_step += 1;
                } else {
                    self.screen = Screen::Pattern;
                    self.set_status("Tutorial complete - happy tracking! Press Ctrl+T to reopen.");
                }
            }
            Action::TutorialOpenTarget => {
                let total = tutorial::step_count();
                if total == 0 {
                    return;
                }
                let step = self.tutorial_step.min(total - 1);
                if let Some(target) = tutorial::STEPS[step].target {
                    self.screen = target;
                    self.set_status("Opened from tutorial - press Ctrl+T to return to the tour");
                }
            }
            Action::TutorialExit => {
                self.screen = Screen::Pattern;
                self.set_status("Tutorial closed - press Ctrl+T to reopen");
            }
            Action::SaveProject => self.open_file_browser(FileMode::SaveProject),
            Action::OrderAdd => self.add_order(),
            Action::OrderRemove => self.remove_order(),
            Action::OrderMoveUp => self.move_order(-1),
            Action::OrderMoveDown => self.move_order(1),
            Action::OrderPatternDec => self.change_order_pattern(-1),
            Action::OrderPatternInc => self.change_order_pattern(1),
            Action::NewPattern => self.add_new_pattern(),
            Action::ChanDec => self.adjust_song_param("channels", -1),
            Action::ChanInc => self.adjust_song_param("channels", 1),
            Action::SpeedDec => self.adjust_song_param("speed", -1),
            Action::SpeedInc => self.adjust_song_param("speed", 1),
            Action::BpmDec => self.adjust_song_param("bpm", -1),
            Action::BpmInc => self.adjust_song_param("bpm", 1),
            Action::RestartDec => self.adjust_song_param("restart", -1),
            Action::RestartInc => self.adjust_song_param("restart", 1),
            Action::RowsDec => self.adjust_song_param("rows", -4),
            Action::RowsInc => self.adjust_song_param("rows", 4),
            Action::ToggleLinear => self.toggle_linear(),
            Action::RenameModule => self.open_rename_module(),
            Action::RenameInstrument => self.open_rename_instrument(),
            Action::RenameSample => self.open_rename_sample(),
            Action::EnvSelect(kind) => {
                self.env_edit = kind;
                self.env_point_sel = None;
            }
            Action::EnvToggle(kind, flag) => self.env_toggle_flag(kind, flag),
            Action::NumFieldSelect(field) => {
                self.selected_field = Some(field);
                self.num_edit = Some(NumEditState {
                    field,
                    buffer: [' '; 8],
                    len: 0,
                });
            }
            Action::VibTypeCycle => {
                let ins_idx = (self.selected_instrument - 1) as usize;
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    ins.vibrato.kind = (ins.vibrato.kind + 1) & 3;
                    eng.module.modified = true;
                }
            }
            Action::SampleSelect(i) => self.select_sample(i),
            Action::SampleImport => {
                self.screen = Screen::Instrument;
                self.open_file_browser(FileMode::ImportSample);
            }
            Action::SampleNew => self.new_blank_sample(),
            Action::SampleDelete => {
                let has_sample = {
                    let __engine_arc = Arc::clone(&self.engine);
                    let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    eng.module
                        .instruments
                        .get((self.selected_instrument - 1) as usize)
                        .map(|i| self.selected_sample < i.samples.len())
                        .unwrap_or(false)
                };
                if has_sample {
                    self.dialog = Some(Dialog::Confirm {
                        title: "Delete sample".into(),
                        message: "Delete the selected sample from this instrument?".into(),
                        action: ConfirmAction::DeleteSample,
                    });
                }
            }
            Action::SampleLoopCycle => {
                let ins_idx = (self.selected_instrument - 1) as usize;
                let smp_idx = self.selected_sample;
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    if let Some(s) = ins.samples.get_mut(smp_idx) {
                        let len = s.data.len() as u32;
                        s.loop_type = match s.loop_type {
                            LoopType::None => {
                                if s.loop_length < 2 && len >= 2 {
                                    s.loop_start = 0;
                                    s.loop_length = len;
                                }
                                if s.loop_length >= 2 {
                                    LoopType::Forward
                                } else {
                                    LoopType::None
                                }
                            }
                            LoopType::Forward => {
                                if s.loop_length >= 2 {
                                    LoopType::PingPong
                                } else {
                                    LoopType::None
                                }
                            }
                            LoopType::PingPong => {
                                s.loop_start = 0;
                                s.loop_length = 0;
                                LoopType::None
                            }
                        };
                        if s.loop_type == LoopType::None {
                            s.loop_start = 0;
                            s.loop_length = 0;
                        }
                        eng.module.modified = true;
                    }
                }
            }
            Action::SampleBitsCycle => {
                let ins_idx = (self.selected_instrument - 1) as usize;
                let smp_idx = self.selected_sample;
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    if let Some(s) = ins.samples.get_mut(smp_idx) {
                        s.bits = if s.bits == 8 { 16 } else { 8 };
                        eng.module.modified = true;
                    }
                }
            }
            Action::SampleNormalize => self.sample_op(SampleOp::Normalize),
            Action::SampleReverse => self.sample_op(SampleOp::Reverse),
            Action::SampleCrop => self.sample_op(SampleOp::Crop),
            Action::SampleSilence => self.sample_op(SampleOp::Silence),
            Action::SampleFadeIn => self.sample_op(SampleOp::FadeIn),
            Action::SampleFadeOut => self.sample_op(SampleOp::FadeOut),
            Action::SampleAmpUp => self.sample_op(SampleOp::AmpUp),
            Action::SampleAmpDown => self.sample_op(SampleOp::AmpDown),
            Action::SampleLoopSel => self.sample_op(SampleOp::LoopSel),
            Action::SampleLoopOff => self.sample_op(SampleOp::LoopOff),
            Action::SampleClearSel => self.sample_op(SampleOp::ClearSel),
            Action::ExportMod => self.open_file_browser(FileMode::ExportMod),
            Action::ExportWav => self.open_file_browser(FileMode::ExportWav),
            Action::JamClip(order) => self.jam_clip(order, false),
            Action::JamLaunch(order) => self.jam_clip(order, true),
            Action::JamPlaySelected => {
                let order = self.selected_order;
                self.jam_clip(order, true);
            }
            Action::JamPagePrev => self.jam_change_page(-1),
            Action::JamPageNext => self.jam_change_page(1),
            Action::JamScaleCycle => {
                self.jam_scale = (self.jam_scale + 1) % JAM_SCALES.len();
                self.set_status(format!("Jam scale: {}", JAM_SCALES[self.jam_scale].0));
            }
            Action::JamRootCycle => {
                self.jam_root = (self.jam_root + 1) % 12;
                self.set_status(format!(
                    "Jam root: {}",
                    JAM_ROOT_NAMES[self.jam_root as usize]
                ));
            }
            Action::JamScaleLockToggle => {
                self.jam_scale_lock = !self.jam_scale_lock;
                self.set_status(if self.jam_scale_lock {
                    "Jam scale lock ON"
                } else {
                    "Jam scale lock OFF"
                });
            }
            Action::FileEntry(i) => self.file_click_entry(i),
            Action::FileUp => self.file_go_parent(),
            Action::FileConfirm => self.file_confirm(),
            Action::FileCancel => self.file_cancel(),
            Action::FileFocusFilename => {
                if let Some(Dialog::File(state)) = self.dialog.as_mut() {
                    state.filename_focus = true;
                    state.error = None;
                }
            }
            Action::FileFocusList => {
                if let Some(Dialog::File(state)) = self.dialog.as_mut() {
                    state.filename_focus = false;
                }
            }
            Action::ConfirmYes => self.confirm_yes(),
            Action::ConfirmNo => {
                self.dialog = None;
                self.set_status("Cancelled");
            }
            Action::PromptOk => self.commit_prompt(),
            Action::PromptCancel => {
                self.dialog = None;
                self.num_edit = None;
            }
            Action::DialogOk => {
                self.dialog = None;
            }
        }
    }

    pub fn confirm_yes(&mut self) {
        let Some(Dialog::Confirm { action, .. }) = self.dialog.take() else {
            return;
        };
        match action {
            ConfirmAction::OpenPath(path) => self.load_module_from(&path),
            ConfirmAction::NewModule => self.new_module(),
            ConfirmAction::DeleteSample => self.delete_selected_sample(),
            ConfirmAction::SaveOverwrite { path, mode } => self.perform_save(path, mode),
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SampleOp {
    Normalize,
    Reverse,
    Crop,
    Silence,
    FadeIn,
    FadeOut,
    AmpUp,
    AmpDown,
    LoopSel,
    LoopOff,
    ClearSel,
}

/// Wrap text into lines of at most `width` characters for dialogs.
pub fn wrap_text(text: &str, width: usize) -> Vec<String> {
    let mut lines = Vec::new();
    for raw in text.lines() {
        let mut line = String::new();
        for word in raw.split_whitespace() {
            if line.is_empty() {
                if word.chars().count() > width {
                    let mut chunk = String::new();
                    for ch in word.chars() {
                        chunk.push(ch);
                        if chunk.chars().count() >= width {
                            lines.push(std::mem::take(&mut chunk));
                        }
                    }
                    line = chunk;
                } else {
                    line.push_str(word);
                }
            } else if line.chars().count() + 1 + word.chars().count() <= width {
                line.push(' ');
                line.push_str(word);
            } else {
                lines.push(std::mem::take(&mut line));
                line.push_str(word);
            }
        }
        lines.push(line);
    }
    if lines.is_empty() {
        lines.push(String::new());
    }
    lines
}

/// Create the default startup module (the built-in demo).
pub fn startup_module() -> Module {
    build_demo_song()
}
