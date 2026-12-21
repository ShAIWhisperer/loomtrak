//! Application state, editing operations, file workflows and action dispatch.

use crate::time::{Duration, Instant};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use crate::demo::build_demo_song;
use crate::engine::master_fx::{FxModule, FxParam, FxPreset, MasterFxSettings};
use crate::engine::{
    Engine, PlayMode, DEFAULT_CHANNEL_VOLUME, DEFAULT_MASTER_VOLUME, MAX_CHANNEL_VOLUME,
    MAX_MASTER_VOLUME,
};
use crate::model::*;
use crate::starter;
use crate::synth;
use crate::wav;
use crate::wavexport::{self, WavExportHandle, WavExportOutcome};

use super::acid_lab::{AcidAction, AcidLabState};
use super::beat::{BeatAction, BeatState};
use super::context_help::{ContextHelpState, HelpTarget};
use super::crt::{CrtParam, CrtPreset, CrtSettings, LEVEL_MAX};
use super::fx_assist::{self, FxAssistState};
use super::layout::*;
use super::pattern_tools::{ParamKind, PatternToolsState, ToolKind};
use super::skin::Skin;
use super::sound_lab::SoundLabState;
use super::tutorial;
use super::visualizer::VisState;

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

/// Upper bound for the Renoise-style edit step (rows skipped after entering
/// a note or note-off). `0` keeps the cursor on the current row.
pub const MAX_EDIT_STEP: usize = 64;

/// Which mixer fader is currently being dragged with the mouse.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixerTarget {
    Master,
    Channel(usize),
}

/// Where a live-recorded note came from, so key releases can write note-offs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiveNoteSource {
    Midi(u8),
    Keyboard,
}

/// One note currently held down while live recording, anchored to the pattern
/// position where it was recorded. `channel_end` covers chord-spread notes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LiveRecordedNote {
    pub source: LiveNoteSource,
    pub pattern_idx: usize,
    pub channel: usize,
    pub channel_end: usize,
    pub row: usize,
}

/// Chord intervals (semitones above the root) for tracker-native chord spread.
pub static CHORD_TYPES: [(&str, &[i32]); 8] = [
    ("MAJOR", &[0, 4, 7]),
    ("MINOR", &[0, 3, 7]),
    ("DIM", &[0, 3, 6]),
    ("SUS4", &[0, 5, 7]),
    ("SUS2", &[0, 2, 7]),
    ("MIN7", &[0, 3, 7, 10]),
    ("MAJ7", &[0, 4, 7, 11]),
    ("OCTAVE", &[0, 12]),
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
    Visualizer,
    Beat,
    Acid,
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
            Screen::Visualizer => "VISUALIZER",
            Screen::Beat => "BEAT",
            Screen::Acid => "ACID LAB",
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
    pub fn label(self) -> &'static str {
        match self {
            NumField::VolSustain => "sustain point",
            NumField::VolLoopStart | NumField::PanLoopStart => "loop start",
            NumField::VolLoopEnd | NumField::PanLoopEnd => "loop end",
            NumField::PanSustain => "sustain point",
            NumField::Fadeout => "fadeout",
            NumField::VibType | NumField::VibSweep | NumField::VibDepth | NumField::VibRate => {
                "vibrato"
            }
            NumField::SmpVolume => "sample volume",
            NumField::SmpFinetune => "sample finetune",
            NumField::SmpPanning => "sample panning",
            NumField::SmpRelNote => "sample relative note",
            NumField::SmpLoopStart => "sample loop start",
            NumField::SmpLoopLength => "sample loop length",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Tab(Screen),
    /// BEAT drum machine screen commands.
    Beat(BeatAction),
    /// Acid Lab (ACID tab) controls.
    Acid(AcidAction),
    /// Cycle the CRT look OFF -> CLEAN -> ARCADE (Ctrl+G).
    CrtCycle,
    CrtPreset(CrtPreset),
    CrtAdjust(CrtParam, i8),
    CrtSet(CrtParam, u8),
    /// Step through the colour skins (Ctrl+Shift+G; VIS SKIN `<` / `>`).
    SkinNext,
    SkinPrev,
    /// Toggle the deck's master SCOPE between waveform and spectrum.
    DeckScopeToggle,
    PlaySong,
    PlayPattern,
    PlayFromCursor,
    Stop,
    PauseResume,
    ToggleRecord,
    Undo,
    Redo,
    ToggleSamplePreview,
    ToggleEditMode,
    EditStepDec,
    EditStepInc,
    TogglePatternWrap,
    CycleCopyScope,
    ToggleChordMode,
    CycleChordType,
    OpenPatternTools,
    OpenSoundLab,
    OpenAudioMonitor,
    AudioToggleLimiter,
    AudioSetCeiling(usize),
    AudioResetCounters,
    AudioLowerMaster,
    AudioClose,
    /// Open the Master FX rack dialog (Ctrl+B or the mixer `FX` button).
    OpenMasterFx,
    MasterFxClose,
    /// Rack master switch (bypass the whole chain).
    MasterFxToggleRack,
    MasterFxToggleModule(FxModule),
    MasterFxPreset(FxPreset),
    /// Step a parameter by `delta` steps (see `FxParam::step`).
    MasterFxAdjust(FxParam, i32),
    /// Set a parameter to an absolute value (level-bar click).
    MasterFxSet(FxParam, i32),
    /// Focus a parameter row for keyboard editing.
    MasterFxSelect(FxParam),
    SoundLabSelectPreset(usize),
    /// Jump to the first preset of a category (index into `SoundModel::ALL`).
    SoundLabCategory(usize),
    /// Focus a CHIP parameter page (index into `synth::CHIP_PAGES`).
    SoundLabPage(usize),
    SoundLabStep(usize, i32),
    SoundLabPreview,
    SoundLabReseed,
    SoundLabAdd,
    SoundLabReplace,
    SoundLabCancel,
    PatternToolSelect(usize),
    PatternToolStep(usize, i32),
    PatternToolApply,
    PatternToolCancel,
    OpenContextHelp,
    ContextHelpPrev,
    ContextHelpNext,
    ContextHelpClose,
    ContextHelpFull,
    ContextHelpTour,
    InstrPrev,
    InstrNext,
    SamplePrev,
    SampleNext,
    OrderSelect(usize),
    InstrumentSelect(usize),
    ChannelMute(usize),
    ChannelSolo(usize),
    /// Dedicated sidebar mixer buttons: never remapped by Shift.
    MixerMute(usize),
    MixerSolo(usize),
    /// Step the master output gain (percent) and reset it to 100%.
    MixerMasterStep(i32),
    MixerMasterReset,
    /// Reset one channel's mixer fader to 100%.
    MixerVolumeReset(usize),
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
    LoadStarterKit,
    EnvSelect(EnvKind),
    EnvToggle(EnvKind, u8),
    NumFieldSelect(NumField),
    VibTypeCycle,
    SampleSelect(usize),
    SampleImport,
    SampleNew,
    SampleDelete,
    SampleDuplicate,
    SampleMapAll,
    NewInstrument,
    DuplicateInstrument,
    MoveSampleNewInstrument,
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
    ExportPatternWav,
    RescanMidi,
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
    ExportPatternWav,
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
    LoadStarterKit,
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
    /// Selection batch tools (fill, reverse, fade, echo, log interpolate).
    PatternTools(PatternToolsState),
    /// Offline sample designer (Synth / Drum / FX).
    SoundLab(SoundLabState),
    /// Background WAV export in progress; progress lives in `App::wav_export`.
    WavExport,
    /// Picker for changing one Song Arranger channel-lane source.
    LanePicker(LanePickerState),
    /// Read-only song metadata overview with rename actions.
    SongInfo,
    /// Master FX rack: filter, bitcrusher, delay and reverb on the output.
    MasterFx,
    /// Live audio diagnostics (DSP load, peak, limiter/clip counters) and
    /// anti-clipping protection settings.
    AudioMonitor,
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

/// Approximate heap footprint of a full-module undo snapshot. Used only to
/// bound undo memory for large modules; exact accounting is not needed.
pub(crate) fn module_memory_cost(module: &Module) -> usize {
    let mut bytes = std::mem::size_of::<Module>() * 2;
    bytes += module.name.len() + module.tracker.len();
    bytes += module.orders.len() * std::mem::size_of::<u16>();
    if let Some(arr) = &module.arranger {
        bytes += arr
            .slots
            .iter()
            .map(|s| 24 + s.len() * std::mem::size_of::<LaneRef>())
            .sum::<usize>();
    }
    for pat in &module.patterns {
        bytes += std::mem::size_of::<Pattern>() + pat.cells.len() * std::mem::size_of::<Cell>();
    }
    for ins in &module.instruments {
        bytes += std::mem::size_of::<Instrument>() + ins.name.len();
        bytes += (ins.vol_env.points.capacity() + ins.pan_env.points.capacity())
            * std::mem::size_of::<(u16, u16)>();
        for smp in &ins.samples {
            bytes += std::mem::size_of::<Sample>()
                + smp.name.len()
                + smp.data.len() * std::mem::size_of::<f32>();
        }
    }
    bytes
}

/// Full-module snapshot used for edits outside the pattern data (samples,
/// instruments, sample map, envelopes, orders, arranger, song settings).
pub struct ModuleSnapshot {
    pub module: Box<Module>,
    pub bytes: usize,
}

impl ModuleSnapshot {
    pub fn new(module: Module) -> Self {
        let bytes = module_memory_cost(&module);
        Self {
            module: Box::new(module),
            bytes,
        }
    }
}

/// One undo/redo history entry. Pattern edits keep a cheap per-pattern
/// snapshot; every other module edit stores a full module snapshot so undo
/// works uniformly across all editors.
pub enum UndoKind {
    Pattern(PatternSnapshot),
    Module(ModuleSnapshot),
}

/// One history entry with a short user-facing label ("Undo: reverse sample").
pub struct UndoEntry {
    pub label: &'static str,
    pub kind: UndoKind,
}

impl UndoEntry {
    fn memory_cost(&self) -> usize {
        match &self.kind {
            UndoKind::Pattern(snap) => {
                std::mem::size_of::<PatternSnapshot>()
                    + snap.pattern.cells.len() * std::mem::size_of::<Cell>()
            }
            UndoKind::Module(snap) => snap.bytes,
        }
    }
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

/// Which cell fields a clipboard operation copies/cuts/pastes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CopyScope {
    /// Note, instrument, volume and effect columns.
    All,
    /// Note and instrument columns only (target volume/fx are preserved).
    NoteIns,
    /// Note column only (target instrument/volume/fx are preserved).
    NoteOnly,
}

impl CopyScope {
    pub fn label(self) -> &'static str {
        match self {
            CopyScope::All => "ALL",
            CopyScope::NoteIns => "NOTE+INS",
            CopyScope::NoteOnly => "NOTE",
        }
    }

    pub fn short_label(self) -> &'static str {
        match self {
            CopyScope::All => "ALL",
            CopyScope::NoteIns => "N+I",
            CopyScope::NoteOnly => "NOTE",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            CopyScope::All => "ALL (note, instrument, volume, fx)",
            CopyScope::NoteIns => "NOTE+INS (keep target volume/fx)",
            CopyScope::NoteOnly => "NOTE only (keep target instrument/volume/fx)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            CopyScope::All => CopyScope::NoteIns,
            CopyScope::NoteIns => CopyScope::NoteOnly,
            CopyScope::NoteOnly => CopyScope::All,
        }
    }
}

fn scope_has_content(cell: Cell, scope: CopyScope) -> bool {
    match scope {
        CopyScope::All => !cell.is_empty(),
        CopyScope::NoteIns => cell.note != 0 || cell.instrument != 0,
        CopyScope::NoteOnly => cell.note != 0,
    }
}

fn merge_scoped_cell(dst: &mut Cell, src: Cell, scope: CopyScope) {
    match scope {
        CopyScope::All => *dst = src,
        CopyScope::NoteIns => {
            dst.note = src.note;
            dst.instrument = src.instrument;
        }
        CopyScope::NoteOnly => {
            dst.note = src.note;
        }
    }
}

fn clear_scoped_cell(cell: &mut Cell, scope: CopyScope) {
    match scope {
        CopyScope::All => cell.clear(),
        CopyScope::NoteIns => {
            cell.note = 0;
            cell.instrument = 0;
        }
        CopyScope::NoteOnly => {
            cell.note = 0;
        }
    }
}

/// Copied pattern block: row-major cells with their dimensions and copy scope.
#[derive(Clone, Debug)]
pub struct PatternClip {
    pub rows: usize,
    pub cols: usize,
    pub cells: Vec<Vec<Cell>>,
    pub scope: CopyScope,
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
    SidebarInstruments,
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
    /// Sub-row pixel offset (0..PAT_ROW_H-1) for smooth follow scrolling.
    pub pattern_scroll_offset_px: i32,
    /// True while the pattern view is centered on the playing row (smooth
    /// follow with neighbouring pattern context).
    pub pattern_centered_follow: bool,
    /// Signed top row index of the centered follow viewport (may be negative
    /// to show the tail of the previous order/pattern above row 0).
    pub pattern_view_top: i32,
    pub scroll_channel: usize,
    pub edit_mode: bool,
    /// Rows to advance after step-entering a note or note-off (0 = stay).
    pub edit_step: usize,
    /// When stepping past the last row, continue into the next order/pattern.
    pub pattern_wrap_next: bool,
    /// Spread entered notes into chords across the current and following channels.
    pub chord_mode: bool,
    /// Index into `CHORD_TYPES`.
    pub chord_type: usize,
    /// Remember the last Pattern Tools selection.
    pub last_pattern_tool: usize,
    /// Remember the last Sound Lab preset selection.
    pub last_sound_lab_preset: usize,
    /// Arm live recording of MIDI/computer-keyboard notes during playback.
    pub live_record: bool,
    pub octave: u8,
    pub selected_order: usize,
    pub order_scroll: usize,
    pub deck_order_scroll: usize,
    /// Independent viewport offset for the persistent sidebar Instruments list.
    pub side_instr_scroll: usize,
    /// When true the pattern editor follows the playing order and row.
    pub follow_playback: bool,
    /// Pattern block selection and clipboard.
    pub pattern_sel: Option<PatternSelection>,
    pub pattern_clip: Option<PatternClip>,
    /// Field filter used by block and whole-track copy/cut/paste.
    pub copy_scope: CopyScope,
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

    // Sidebar mixer fader drag (master or a channel), scrollbars and channel bar
    pub mixer_drag: Option<MixerTarget>,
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

    // Undo / redo (global module history; pattern edits use cheap snapshots)
    pub undo: Vec<UndoEntry>,
    pub redo: Vec<UndoEntry>,
    /// One module snapshot per numeric-field editing session.
    pub num_edit_undo_pushed: bool,
    /// One module snapshot per envelope/sample-loop mouse drag.
    pub drag_undo_pushed: bool,

    // Input state
    pub mouse_prev_down: bool,
    pub mouse_prev_right_down: bool,
    /// Active left-button drag selecting a rectangular pattern block.
    pub pattern_drag_active: bool,
    pub pattern_drag_moved: bool,
    /// SAMPLE MAP mouse gesture (click cycles one cell; drag paints selected sample).
    pub map_drag_active: bool,
    pub map_drag_start: usize,
    pub map_drag_last: usize,
    pub map_drag_moved: bool,
    pub map_drag_changed: bool,
    pub map_drag_before: Option<Module>,
    /// Set by Action::RescanMidi; the UI loop owns the MIDI handles.
    pub midi_rescan_requested: bool,
    pub preview_active: bool,
    pub sample_preview_active: bool,
    pub preview_note: Option<u8>,
    /// True when the active engine preview was started by a MIDI note-on, so
    /// release always clears it even if another UI flag changed meanwhile.
    pub midi_preview_owned: bool,

    // MIDI keyboard input state
    pub midi_keys_down: Vec<u8>,
    pub midi_sustained: Vec<u8>,
    pub midi_sustain: bool,
    pub midi_active_note: Option<u8>,
    /// Notes recorded live and still held (for note-off insertion on release).
    pub live_recorded: Vec<LiveRecordedNote>,

    // Novation Launchkey Mini integration state
    pub launchkey_connected: bool,
    pub launchkey_shift: bool,
    /// Last pad layout reported by the Launchkey (1 Drum, 2 Session, ...).
    pub launchkey_pad_mode: u8,
    /// Stop/Solo/Mute pad-row mode: 0 Clips, 1 Stop, 2 Solo, 3 Mute.
    pub launchkey_ssm_mode: u8,
    pub launchkey_knob_last: [u8; 8],
    /// Last pad LED color sent per physical pad slot (0..16) and pad mode.
    pub launchkey_led_cache: [u8; 16],
    pub launchkey_led_mode: u8,

    // Status / environment
    pub status: Option<(String, Instant)>,
    pub last_dir: PathBuf,
    pub audio_ok: bool,
    pub audio_label: String,

    /// Contextual help overlay (F1 / dialog `?`); sits above dialog and screen.
    pub context_help: Option<ContextHelpState>,

    /// Keyboard-focused parameter row in the Master FX dialog.
    pub master_fx_sel: FxParam,

    // Screenshot mode
    pub screenshot_path: Option<PathBuf>,

    /// CRT monitor emulation settings (persisted in display.conf).
    pub crt: CrtSettings,
    /// Output supersampling factor the CRT used for the last frame.
    pub crt_factor: usize,
    /// Colour skin applied to every frame after rendering (display.conf).
    pub skin: Skin,
    /// Save CRT/skin changes to the preferences file (off for screenshots/tests).
    pub persist_prefs: bool,
    /// Spectrum analyzer / correlation state for the VIS screen and deck.
    pub vis: VisState,
    /// Acid Lab (ACID tab) state.
    pub acid: AcidLabState,
    /// Deck master view shows the spectrum instead of the waveform.
    pub deck_spectrum: bool,
    /// BEAT drum machine state (kit, knobs, grid view settings).
    pub beat: BeatState,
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
            pattern_scroll_offset_px: 0,
            pattern_centered_follow: false,
            pattern_view_top: 0,
            scroll_channel: 0,
            edit_mode: false,
            edit_step: 1,
            pattern_wrap_next: false,
            chord_mode: false,
            chord_type: 0,
            last_pattern_tool: 0,
            last_sound_lab_preset: 0,
            live_record: false,
            octave: 4,
            selected_order: 0,
            order_scroll: 0,
            deck_order_scroll: 0,
            side_instr_scroll: 0,
            follow_playback: true,
            pattern_sel: None,
            pattern_clip: None,
            copy_scope: CopyScope::All,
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
            mixer_drag: None,
            scroll_drag: None,
            pat_ch_drag: None,
            fx_assist_last_def: None,
            fx_drag: None,
            wav_export: None,
            arr_scroll: 0,
            tutorial_step: 0,
            undo: Vec::new(),
            redo: Vec::new(),
            num_edit_undo_pushed: false,
            drag_undo_pushed: false,
            mouse_prev_down: false,
            mouse_prev_right_down: false,
            pattern_drag_active: false,
            pattern_drag_moved: false,
            map_drag_active: false,
            map_drag_start: 0,
            map_drag_last: 0,
            map_drag_moved: false,
            map_drag_changed: false,
            map_drag_before: None,
            midi_rescan_requested: false,
            preview_active: false,
            sample_preview_active: false,
            preview_note: None,
            midi_preview_owned: false,
            midi_keys_down: Vec::new(),
            midi_sustained: Vec::new(),
            midi_sustain: false,
            midi_active_note: None,
            live_recorded: Vec::new(),
            launchkey_connected: false,
            launchkey_shift: false,
            launchkey_pad_mode: 2,
            launchkey_ssm_mode: 0,
            launchkey_knob_last: [0xFF; 8],
            launchkey_led_cache: [0xFF; 16],
            launchkey_led_mode: 0xFF,
            context_help: None,
            master_fx_sel: FxParam::FilterCutoff,
            status: None,
            last_dir,
            audio_ok,
            audio_label,
            screenshot_path: None,
            crt: CrtSettings::default(),
            crt_factor: 1,
            skin: Skin::Default,
            persist_prefs: false,
            vis: VisState::new(),
            acid: AcidLabState::default(),
            deck_spectrum: false,
            beat: BeatState::default(),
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

    /// Replace the CRT settings, persist them and report the new look.
    pub fn set_crt(&mut self, crt: CrtSettings) {
        self.crt = crt;
        self.save_display_prefs();
        if self.crt.enabled {
            self.set_status(format!(
                "CRT display: {} (Ctrl+G cycles, VIS tab to fine-tune)",
                self.crt.label()
            ));
        } else {
            self.set_status("CRT display: OFF (Ctrl+G to turn on)");
        }
    }

    /// Change one CRT parameter; adjusting while off switches the effect on.
    pub fn set_crt_param(&mut self, p: CrtParam, value: u8) {
        let mut crt = self.crt;
        crt.set(p, value.min(LEVEL_MAX));
        crt.enabled = true;
        self.crt = crt;
        self.save_display_prefs();
        self.set_status(format!(
            "CRT {} = {}  ({})",
            p.label(),
            crt.get(p),
            crt.label()
        ));
    }

    /// Write the CRT look and skin to display.conf (interactive sessions only).
    fn save_display_prefs(&self) {
        if self.persist_prefs {
            super::prefs::save_display(&super::prefs::DisplayPrefs {
                crt: self.crt,
                skin: self.skin,
            });
        }
    }

    /// Switch the colour skin, persist it and report it on the status line.
    pub fn set_skin(&mut self, skin: Skin) {
        self.skin = skin;
        self.save_display_prefs();
        self.set_status(format!(
            "Skin: {}  (Ctrl+Shift+G cycles skins)",
            skin.name()
        ));
    }

    /// Advance the spectrum analyzer once per UI frame.
    pub fn update_visuals(&mut self) {
        let engine = Arc::clone(&self.engine);
        let eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        self.vis.update(&eng);
    }

    /// Topic for F1 / `?` based on the active dialog, or the active screen.
    pub fn current_help_target(&self) -> HelpTarget {
        if let Some(dialog) = &self.dialog {
            HelpTarget::for_dialog(dialog)
        } else {
            HelpTarget::for_screen(self.screen)
        }
    }

    /// Open the contextual visual help overlay for the current screen/dialog.
    pub fn open_context_help(&mut self) {
        if self.context_help.is_some() {
            return;
        }
        let target = self.current_help_target();
        self.lock().stop_preview();
        self.preview_active = false;
        self.sample_preview_active = false;
        self.preview_note = None;
        self.midi_preview_owned = false;
        self.midi_active_note = None;
        self.midi_keys_down.clear();
        self.midi_sustained.clear();
        self.midi_sustain = false;
        self.mixer_drag = None;
        self.fx_drag = None;
        self.context_help = Some(ContextHelpState::new(target));
    }

    pub fn close_context_help(&mut self) {
        self.context_help = None;
    }

    pub fn cycle_context_help(&mut self, delta: i32) {
        if let Some(state) = self.context_help.as_mut() {
            state.step(delta);
        }
    }

    /// Toggle one-shot/looped audition of the currently selected sample at
    /// C-4 (used by the F3 sample preview PLAY button, waveform click and
    /// Space on F3/F4). The live playhead reads the engine preview position.
    pub fn toggle_sample_preview(&mut self) {
        let ins = self.current_instrument_number();
        let sample_idx = self.selected_sample;
        let active = {
            let eng = self.lock();
            eng.preview_sample_pos(ins, sample_idx).is_some()
        };
        if active {
            self.lock().stop_preview();
            self.sample_preview_active = false;
            self.preview_active = false;
            self.preview_note = None;
            self.midi_preview_owned = false;
            self.midi_active_note = None;
            self.set_status("Sample preview stopped");
            return;
        }
        let has_sample = {
            let eng = self.lock();
            eng.module
                .instrument(ins)
                .and_then(|i| i.samples.get(sample_idx))
                .map(|s| !s.data.is_empty())
                .unwrap_or(false)
        };
        if !has_sample {
            self.set_status("No sample to preview");
            return;
        }
        let started = {
            let mut eng = self.lock();
            eng.preview_sample_on(ins, sample_idx, 49);
            eng.preview_sample_pos(ins, sample_idx).is_some()
        };
        if started {
            self.sample_preview_active = true;
            self.preview_active = false;
            self.preview_note = None;
            self.midi_preview_owned = false;
            self.midi_active_note = None;
            self.midi_keys_down.clear();
            self.midi_sustained.clear();
            self.set_status("Sample preview playing - PLAY/Space stops");
        }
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
        self.push_undo_labeled(pat_idx, &pat, "clear selection");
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
        let scope = self.copy_scope;
        let mut cells = Vec::with_capacity(r1 - r0 + 1);
        let mut non_empty = 0usize;
        for r in r0..=r1 {
            let mut row = Vec::with_capacity(c1 - c0 + 1);
            for c in c0..=c1 {
                let cell = pat.get(r, c, channels);
                if scope_has_content(cell, scope) {
                    non_empty += 1;
                }
                row.push(cell);
            }
            cells.push(row);
        }
        let rows = cells.len();
        let cols = cells.first().map(|r| r.len()).unwrap_or(0);
        self.pattern_clip = Some(PatternClip {
            rows,
            cols,
            cells,
            scope,
        });
        if cut && non_empty > 0 {
            self.push_undo_labeled(pat_idx, &pat, "cut block");
            if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                for r in r0..=r1 {
                    for c in c0..=c1 {
                        if let Some(cell) = p.get_mut(r, c, channels) {
                            clear_scoped_cell(cell, scope);
                        }
                    }
                }
            }
            eng.module.modified = true;
        }
        drop(eng);
        let action = if cut { "Cut" } else { "Copied" };
        self.set_status(format!(
            "{action} {rows}x{cols} block [{}] ({non_empty} non-empty cells)",
            scope.label()
        ));
    }

    /// Copy/cut the whole current track (all rows of the current channel).
    /// Ignoring a block selection makes full-track transfer a single shortcut.
    pub fn pattern_copy_track(&mut self, cut: bool) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        let channels = eng.module.channels.max(1);
        let ch = self.cursor_channel.min(channels - 1);
        let scope = self.copy_scope;
        let rows = pat.rows;
        let mut cells = Vec::with_capacity(rows);
        let mut non_empty = 0usize;
        for r in 0..rows {
            let cell = pat.get(r, ch, channels);
            if scope_has_content(cell, scope) {
                non_empty += 1;
            }
            cells.push(vec![cell]);
        }
        self.pattern_clip = Some(PatternClip {
            rows,
            cols: 1,
            cells,
            scope,
        });
        if cut && non_empty > 0 {
            self.push_undo_labeled(pat_idx, &pat, "cut track");
            if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                for r in 0..rows {
                    if let Some(cell) = p.get_mut(r, ch, channels) {
                        clear_scoped_cell(cell, scope);
                    }
                }
            }
            eng.module.modified = true;
        }
        drop(eng);
        let action = if cut { "Cut" } else { "Copied" };
        self.set_status(format!(
            "{action} track ch {:02} ({} rows, {} non-empty) [{}]",
            ch + 1,
            rows,
            non_empty,
            scope.label()
        ));
    }

    pub fn cycle_copy_scope(&mut self) {
        self.copy_scope = self.copy_scope.next();
        self.set_status(format!("Copy scope: {}", self.copy_scope.description()));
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
        self.push_undo_labeled(pat_idx, &pat, "paste block");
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
                        merge_scoped_cell(cell, clip.cells[r][c], clip.scope);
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
        self.set_status(format!(
            "Pasted {} cell(s) [{}]",
            pasted,
            clip.scope.label()
        ));
    }

    /// Paste the clipboard anchored at row 0 of the current track (channel).
    /// The clipboard's captured scope decides which fields are merged.
    pub fn pattern_paste_track(&mut self) {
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
        let left = self.cursor_channel.min(channels - 1);
        self.push_undo_labeled(pat_idx, &pat, "paste track");
        let mut pasted = 0usize;
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            for r in 0..clip.rows {
                if r >= pat.rows {
                    break;
                }
                for c in 0..clip.cols {
                    let dst_ch = left + c;
                    if dst_ch >= channels {
                        break;
                    }
                    if let Some(cell) = p.get_mut(r, dst_ch, channels) {
                        merge_scoped_cell(cell, clip.cells[r][c], clip.scope);
                        pasted += 1;
                    }
                }
            }
        }
        eng.module.modified = true;
        drop(eng);
        let end_row = (clip.rows.saturating_sub(1)).min(pat.rows.saturating_sub(1));
        let end_ch = (left + clip.cols - 1).min(channels - 1);
        self.pattern_sel = Some(PatternSelection {
            anchor_row: 0,
            anchor_ch: left,
            row: end_row,
            ch: end_ch,
        });
        self.cursor_row = 0;
        self.cursor_channel = left;
        self.cursor_pos = 0;
        self.ensure_cursor_visible();
        self.set_status(format!(
            "Pasted {} cell(s) into track [{}]",
            pasted,
            clip.scope.label()
        ));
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
            self.push_undo_labeled(pat_idx, &pat, "transpose");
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
        match self.interpolate_selection_result(false) {
            Ok(msg) | Err(msg) => self.set_status(msg),
        }
    }

    /// Logarithmically interpolate set-volume endpoints (effects stay linear).
    pub fn pattern_log_interpolate(&mut self) {
        match self.interpolate_selection_result(true) {
            Ok(msg) | Err(msg) => self.set_status(msg),
        }
    }

    fn interpolate_selection_result(&mut self, logarithmic: bool) -> Result<String, String> {
        let Some(sel) = self.pattern_sel else {
            return Err("Select a block spanning at least two rows to interpolate".into());
        };
        let (r0, r1, c0, c1) = sel.bounds();
        if r1 <= r0 {
            return Err("Select at least two rows to interpolate".into());
        }
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return Err("No pattern to interpolate".into());
        };
        let channels = eng.module.channels.max(1);
        if r1 >= pat.rows || c0 >= channels {
            return Err("Selection is outside the pattern".into());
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
                        let v = if logarithmic && v0 > 0 && v1 > 0 {
                            let ratio = v1 as f32 / v0 as f32;
                            (v0 as f32 * ratio.powf(t as f32 / span as f32)).round() as i32
                        } else {
                            v0 + ((v1 - v0) * t + if v1 >= v0 { span / 2 } else { -span / 2 })
                                / span
                        };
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
            return Err(
                "Nothing to interpolate (need matching set-volumes or effect endpoints)".into(),
            );
        }
        self.push_undo_labeled(pat_idx, &pat, "interpolate");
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
        Ok(format!(
            "Interpolated {total} cell value(s) across {} rows",
            span + 1
        ))
    }

    // ---- Sound Lab (offline sample designer) ------------------------------

    pub fn open_sound_lab(&mut self) {
        {
            let __engine_arc = Arc::clone(&self.engine);
            let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            eng.stop_preview();
        }
        self.preview_active = false;
        self.sample_preview_active = false;
        self.preview_note = None;
        self.midi_preview_owned = false;
        self.midi_keys_down.clear();
        self.midi_sustained.clear();
        self.midi_sustain = false;
        self.midi_active_note = None;
        let state = SoundLabState::new(self.last_sound_lab_preset);
        self.dialog = Some(Dialog::SoundLab(state));
        self.set_status("Sound Lab: Up/Dn preset Tab field Space preview Enter add");
    }

    pub fn sound_lab_stop_preview(&mut self) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        eng.stop_raw_preview();
        self.midi_keys_down.clear();
        self.midi_active_note = None;
    }

    pub fn sound_lab_select_preset(&mut self, idx: usize) {
        if let Some(Dialog::SoundLab(st)) = self.dialog.as_mut() {
            st.select_preset(idx);
        }
        if let Some(Dialog::SoundLab(st)) = self.dialog.as_ref() {
            self.last_sound_lab_preset = st.preset_index;
        }
        self.sound_lab_stop_preview();
    }

    /// Jump to the previous/next Sound Lab category (SYNTH/DRUM/FX/CHIP).
    pub fn sound_lab_cycle_category(&mut self, dir: i32) {
        let idx = match self.dialog.as_ref() {
            Some(Dialog::SoundLab(st)) => {
                let mut probe = st.clone();
                probe.cycle_category(dir);
                probe.preset_index
            }
            _ => return,
        };
        self.sound_lab_select_preset(idx);
    }

    /// Open Sound Lab directly on the first CHIP preset.
    pub fn open_sound_lab_chip(&mut self) {
        self.last_sound_lab_preset = synth::first_preset_of(synth::SoundModel::Chip);
        self.open_sound_lab();
    }

    pub fn sound_lab_cycle_control(&mut self, dir: i32) {
        if let Some(Dialog::SoundLab(st)) = self.dialog.as_mut() {
            st.cycle_control(dir);
        }
    }

    pub fn sound_lab_step(&mut self, param_idx: usize, delta: i32) {
        if let Some(Dialog::SoundLab(st)) = self.dialog.as_mut() {
            let param = synth::SoundParam::from_index(param_idx);
            st.step_param(param, delta);
        }
        self.sound_lab_stop_preview();
    }

    pub fn sound_lab_step_active(&mut self, delta: i32) {
        if let Some(Dialog::SoundLab(st)) = self.dialog.as_mut() {
            st.step_active(delta);
        }
        self.sound_lab_stop_preview();
    }

    pub fn sound_lab_reseed(&mut self) {
        if let Some(Dialog::SoundLab(st)) = self.dialog.as_mut() {
            st.reseed();
        }
        self.sound_lab_stop_preview();
    }

    pub fn sound_lab_preview_note(&mut self, note: u8) {
        let Some(Dialog::SoundLab(st)) = self.dialog.as_ref() else {
            return;
        };
        let sample = synth::generate_sound(&st.params, st.preset_name());
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        eng.preview_raw_sample(sample, note);
    }

    pub fn sound_lab_preview(&mut self) {
        let note = 1 + self.octave.min(7) * 12;
        self.sound_lab_preview_note(note);
    }

    pub fn sound_lab_apply(&mut self, replace: bool) {
        let Some(Dialog::SoundLab(st)) = self.dialog.as_ref() else {
            return;
        };
        let preset_name = st.preset_name();
        let sample = synth::generate_sound(&st.params, preset_name);
        let ins_idx = (self.selected_instrument.clamp(1, MAX_INSTRUMENTS as u8) - 1) as usize;
        let mut added_idx: Option<usize> = None;
        let mut error: Option<String> = None;
        let mut before: Option<Module> = None;
        {
            let __engine_arc = Arc::clone(&self.engine);
            let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            eng.stop_raw_preview();
            match eng.module.instruments.get(ins_idx).map(|i| i.samples.len()) {
                None => error = Some("No selected instrument".into()),
                Some(count) if replace && self.selected_sample >= count => {
                    error = Some(format!(
                        "Instrument {:02X} has no sample {} to replace - use Add Sample",
                        ins_idx + 1,
                        self.selected_sample + 1
                    ));
                }
                Some(count) if !replace && count >= MAX_SAMPLES_PER_INSTRUMENT => {
                    error = Some(
                        "Instrument already has 16 samples - replace or delete one first".into(),
                    );
                }
                Some(_) => {
                    before = Some(eng.module.clone());
                    if replace {
                        let si = self.selected_sample;
                        if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                            ins.samples[si] = sample;
                            if ins.name.is_empty() {
                                ins.name = preset_name.chars().take(22).collect();
                            }
                        }
                    } else if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                        added_idx = ins.add_sample(sample);
                        if let Some(idx) = added_idx {
                            if idx == 0 {
                                ins.sample_map = [0; 96];
                            }
                            if ins.name.is_empty() {
                                ins.name = preset_name.chars().take(22).collect();
                            }
                        }
                    }
                    if added_idx.is_some() || replace {
                        eng.module.modified = true;
                    } else {
                        error = Some("Could not add sample to instrument".into());
                        before = None;
                    }
                }
            }
        }
        if let Some(msg) = error {
            if let Some(Dialog::SoundLab(st)) = self.dialog.as_mut() {
                st.message = msg;
            }
            return;
        }
        if let Some(before) = before {
            self.record_module_undo_labeled(
                before,
                if replace {
                    "Sound Lab replace"
                } else {
                    "Sound Lab add"
                },
            );
        }
        self.dialog = None;
        if let Some(idx) = added_idx {
            self.selected_sample = idx;
        }
        self.wave_sel = None;
        if let Some(idx) = added_idx {
            if idx > 0 {
                self.set_status(format!(
                    "Added '{}' as sample {:02X} - use SAMPLE MAP or MAP ALL to assign notes",
                    preset_name, idx
                ));
            } else {
                self.set_status(format!(
                    "Added sample '{}' (mapped to all notes)",
                    preset_name
                ));
            }
        } else {
            self.set_status(format!("Replaced sample '{}'", preset_name));
        }
    }

    // ---- Pattern Tools (selection batch operations) ------------------------

    pub fn open_pattern_tools(&mut self) {
        let (rows, selection_height) = {
            let __engine_arc = Arc::clone(&self.engine);
            let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            let pat_idx = self.current_pattern_index(&eng.module);
            let rows = eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
            let sel_h = self
                .pattern_sel
                .map(|s| {
                    let (r0, r1, _, _) = s.bounds();
                    r1.saturating_sub(r0) + 1
                })
                .unwrap_or(1);
            (rows, sel_h)
        };
        let echo_offset = selection_height.max(1).min(rows.saturating_sub(1).max(1));
        let mut state = PatternToolsState::new(rows, echo_offset, self.last_pattern_tool);
        state.echo_offset = echo_offset;
        self.dialog = Some(Dialog::PatternTools(state));
        self.set_status("Pattern Tools: Up/Down tool  Tab control  Left/Right adjust  Enter apply");
    }

    pub fn pattern_tools_select(&mut self, idx: usize) {
        if let Some(Dialog::PatternTools(st)) = self.dialog.as_mut() {
            st.select_tool(idx);
        }
        if let Some(Dialog::PatternTools(st)) = self.dialog.as_ref() {
            self.last_pattern_tool = st.tool_index;
        }
    }

    pub fn pattern_tools_step(&mut self, param_idx: usize, delta: i32) {
        if let Some(Dialog::PatternTools(st)) = self.dialog.as_mut() {
            let param = ParamKind::from_index(param_idx);
            st.step_param(param, delta);
        }
    }

    pub fn pattern_tools_step_active(&mut self, delta: i32) {
        if let Some(Dialog::PatternTools(st)) = self.dialog.as_mut() {
            st.step_active(delta);
        }
    }

    pub fn pattern_tools_cycle_control(&mut self, dir: i32) {
        if let Some(Dialog::PatternTools(st)) = self.dialog.as_mut() {
            st.cycle_control(dir);
        }
    }

    pub fn pattern_tools_apply(&mut self) {
        let Some((kind, fill_end, echo_offset, echo_copies, echo_decay)) =
            self.dialog.as_ref().and_then(|d| match d {
                Dialog::PatternTools(st) => Some((
                    st.tool().kind,
                    st.fill_end_row,
                    st.echo_offset,
                    st.echo_copies,
                    st.echo_decay,
                )),
                _ => None,
            })
        else {
            return;
        };
        match self.apply_pattern_tool(kind, fill_end, echo_offset, echo_copies, echo_decay) {
            Ok(msg) => {
                self.dialog = None;
                self.set_status(msg);
            }
            Err(msg) => {
                if let Some(Dialog::PatternTools(st)) = self.dialog.as_mut() {
                    st.message = msg;
                }
            }
        }
    }

    fn apply_pattern_tool(
        &mut self,
        kind: ToolKind,
        fill_end_row: usize,
        echo_offset: usize,
        echo_copies: usize,
        echo_decay: usize,
    ) -> Result<String, String> {
        if kind == ToolKind::LogInterpolate {
            return self.interpolate_selection_result(true);
        }
        let Some(sel) = self.pattern_sel else {
            return Err("Select a block first (Shift+Arrows), then apply".into());
        };
        let (r0, r1, c0, c1) = sel.bounds();
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return Err("No pattern to edit".into());
        };
        let channels = eng.module.channels.max(1);
        if r0 >= pat.rows || c0 >= channels {
            return Err("Selection is outside the pattern".into());
        }
        let r1 = r1.min(pat.rows - 1);
        let c1 = c1.min(channels - 1);
        match kind {
            ToolKind::FillDown => {
                let tile_h = r1 - r0 + 1;
                let end_row = fill_end_row.min(pat.rows - 1);
                if end_row <= r1 {
                    return Err(format!(
                        "End row {:02X} must be below selection end {:02X}",
                        end_row, r1
                    ));
                }
                let mut updates = Vec::new();
                for dest in r1 + 1..=end_row {
                    let src_row = r0 + ((dest - r0) % tile_h);
                    for c in c0..=c1 {
                        updates.push((dest, c, pat.get(src_row, c, channels)));
                    }
                }
                self.push_undo_labeled(pat_idx, &pat, "pattern tool");
                if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                    for (r, c, cell) in &updates {
                        p.set(*r, *c, channels, *cell);
                    }
                }
                eng.module.modified = true;
                Ok(format!(
                    "Filled rows {:02X}-{:02X} from {:02X}-{:02X} ({} cells)",
                    r1 + 1,
                    end_row,
                    r0,
                    r1,
                    updates.len()
                ))
            }
            ToolKind::Reverse => {
                if r1 <= r0 {
                    return Err("Select at least two rows to reverse".into());
                }
                let height = r1 - r0 + 1;
                let mut updates = Vec::new();
                for c in c0..=c1 {
                    for i in 0..height / 2 {
                        let a = r0 + i;
                        let b = r1 - i;
                        let ca = pat.get(a, c, channels);
                        let cb = pat.get(b, c, channels);
                        updates.push((a, c, cb));
                        updates.push((b, c, ca));
                    }
                }
                self.push_undo_labeled(pat_idx, &pat, "pattern tool");
                if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                    for (r, c, cell) in &updates {
                        p.set(*r, *c, channels, *cell);
                    }
                }
                eng.module.modified = true;
                Ok(format!(
                    "Reversed rows {:02X}-{:02X} in {} channel(s)",
                    r0,
                    r1,
                    c1 - c0 + 1
                ))
            }
            ToolKind::FadeOut | ToolKind::FadeIn => {
                if r1 <= r0 {
                    return Err("Select at least two rows to fade".into());
                }
                let span = (r1 - r0) as f32;
                let mut updates = Vec::new();
                for c in c0..=c1 {
                    let edge = if kind == ToolKind::FadeOut {
                        pat.get(r0, c, channels)
                    } else {
                        pat.get(r1, c, channels)
                    };
                    let base = if (0x10..=0x50).contains(&edge.volume) {
                        edge.volume - 0x10
                    } else {
                        64
                    };
                    for r in r0..=r1 {
                        let t = (r - r0) as f32 / span;
                        let f = if kind == ToolKind::FadeOut {
                            1.0 - t
                        } else {
                            t
                        };
                        let vol = ((base as f32 * f).round() as i32).clamp(0, 64) as u8;
                        let mut cell = pat.get(r, c, channels);
                        cell.volume = 0x10 + vol;
                        updates.push((r, c, cell));
                    }
                }
                self.push_undo_labeled(pat_idx, &pat, "pattern tool");
                if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                    for (r, c, cell) in &updates {
                        p.set(*r, *c, channels, *cell);
                    }
                }
                eng.module.modified = true;
                Ok(format!(
                    "Faded volume {} across rows {:02X}-{:02X} in {} channel(s)",
                    if kind == ToolKind::FadeOut {
                        "OUT"
                    } else {
                        "IN"
                    },
                    r0,
                    r1,
                    c1 - c0 + 1
                ))
            }
            ToolKind::Echo => {
                let offset = echo_offset.max(1);
                let copies = echo_copies.clamp(1, 16);
                let decay = echo_decay.clamp(5, 100) as f32 / 100.0;
                let mut updates = Vec::new();
                for n in 1..=copies {
                    let factor = decay.powi(n as i32);
                    for r in r0..=r1 {
                        for c in c0..=c1 {
                            let src = pat.get(r, c, channels);
                            if src.is_empty() {
                                continue;
                            }
                            let dest = r + n * offset;
                            if dest >= pat.rows {
                                continue;
                            }
                            let base = if (0x10..=0x50).contains(&src.volume) {
                                src.volume - 0x10
                            } else {
                                64
                            };
                            let vol = ((base as f32 * factor).round() as i32).clamp(0, 64) as u8;
                            let mut cell = src;
                            cell.volume = 0x10 + vol;
                            updates.push((dest, c, cell));
                        }
                    }
                }
                if updates.is_empty() {
                    return Err(
                        "No cells echoed (selection empty or offset past pattern end)".into(),
                    );
                }
                self.push_undo_labeled(pat_idx, &pat, "pattern tool");
                if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                    for (r, c, cell) in &updates {
                        p.set(*r, *c, channels, *cell);
                    }
                }
                eng.module.modified = true;
                Ok(format!(
                    "Echoed {} cell(s): {} copies, offset {}, decay {}%",
                    updates.len(),
                    copies,
                    offset,
                    echo_decay
                ))
            }
            ToolKind::LogInterpolate => unreachable!(),
        }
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
        self.push_undo_labeled(pat_idx, &pat, "FX Assist");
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
        let next_row = (row + self.edit_step.max(1)) % rows.max(1);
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
            self.pattern_centered_follow = false;
            self.pattern_view_top = self.scroll_row as i32;
            self.pattern_scroll_offset_px = 0;
            return;
        }
        if self.screen == Screen::Jam {
            self.pattern_centered_follow = false;
            self.pattern_view_top = self.scroll_row as i32;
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
            self.pattern_centered_follow = false;
            self.pattern_view_top = self.scroll_row as i32;
            self.pattern_scroll_offset_px = 0;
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
                // While paused, snap the visual follow position to the exact
                // paused row instead of freezing between two rows.
                let progress = if eng.paused { 0.0 } else { eng.row_progress() };
                Some((
                    eng.mode,
                    eng.song_pos,
                    pat_idx,
                    eng.row,
                    progress,
                    rows,
                    eng.module.orders.clone(),
                ))
            }
        };
        let Some((mode, song_pos, played_pat, played_row, progress, played_rows, orders)) = info
        else {
            self.pattern_centered_follow = false;
            self.pattern_view_top = self.scroll_row as i32;
            self.pattern_scroll_offset_px = 0;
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
        // Centered smooth follow: keep the active row centered and scroll the
        // pattern stream continuously through it. Neighbouring orders/patterns
        // are rendered above and below so pattern/order wraps stay seamless.
        let rows = played_rows.max(1);
        let (top, offset) = crate::ui::layout::centered_scroll_origin(played_row, progress);
        self.pattern_centered_follow = true;
        self.pattern_view_top = top;
        self.pattern_scroll_offset_px = offset.clamp(0, crate::ui::layout::PAT_ROW_H - 1);
        let max_scroll = rows.saturating_sub(PAT_VISIBLE_ROWS) as i32;
        self.scroll_row = top.clamp(0, max_scroll.max(0)) as usize;
    }

    /// Active sub-row pixel offset for the pattern grid (zero when follow is
    /// off or the pattern screen is not showing).
    pub fn pattern_scroll_offset(&self) -> i32 {
        if self.follow_playback && self.screen == Screen::Pattern {
            self.pattern_scroll_offset_px
        } else {
            0
        }
    }

    /// Signed top row index of the pattern grid currently drawn on screen.
    pub fn pattern_view_top_row(&self) -> i32 {
        if self.follow_playback && self.screen == Screen::Pattern && self.pattern_centered_follow {
            self.pattern_view_top
        } else {
            self.scroll_row as i32
        }
    }

    pub fn toggle_follow_playback(&mut self) {
        self.follow_playback = !self.follow_playback;
        if !self.follow_playback {
            self.pattern_scroll_offset_px = 0;
            self.pattern_centered_follow = false;
            self.pattern_view_top = self.scroll_row as i32;
        }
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
    /// channel inside the visible 8-channel window so editing can continue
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
        let total = {
            let eng = self.lock();
            eng.module.instruments.len().min(MAX_INSTRUMENTS).max(1)
        };
        let idx = (self.selected_instrument as usize - 1).min(total - 1);
        self.side_instr_scroll = visible_scroll_offset(
            self.side_instr_scroll,
            idx,
            total,
            SIDEBAR_INSTRUMENTS_VISIBLE,
        );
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
        self.clamp_selection();
    }

    /// Apply the sidebar instrument scrollbar offset, keeping the selected
    /// instrument inside the visible window.
    pub fn apply_instrument_scroll(&mut self, offset: usize) {
        let total = {
            let eng = self.lock();
            eng.module.instruments.len().min(MAX_INSTRUMENTS).max(1)
        };
        let visible = SIDEBAR_INSTRUMENTS_VISIBLE;
        let s = offset.min(total.saturating_sub(visible));
        let last = (s + visible - 1).min(total - 1);
        let sel = (self.selected_instrument.saturating_sub(1) as usize).min(total - 1);
        let new_sel = if sel < s {
            s
        } else if sel > last {
            last
        } else {
            sel
        };
        self.side_instr_scroll = s;
        self.select_instrument((new_sel + 1) as u8);
        self.side_instr_scroll =
            visible_scroll_offset(self.side_instr_scroll, new_sel, total, visible);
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

    pub const UNDO_MAX_ENTRIES: usize = 100;
    /// Approximate memory budget for stored module snapshots (64 MiB).
    pub const UNDO_MAX_BYTES: usize = 64 * 1024 * 1024;

    fn push_undo_entry(&mut self, label: &'static str, kind: UndoKind) {
        self.undo.push(UndoEntry { label, kind });
        self.redo.clear();
        self.trim_undo_history();
    }

    fn trim_undo_history(&mut self) {
        while self.undo.len() > Self::UNDO_MAX_ENTRIES {
            self.undo.remove(0);
        }
        let mut total: usize = self.undo.iter().map(UndoEntry::memory_cost).sum();
        while self.undo.len() > 1 && total > Self::UNDO_MAX_BYTES {
            let removed = self.undo.remove(0);
            total = total.saturating_sub(removed.memory_cost());
        }
    }

    pub fn push_undo(&mut self, pattern_idx: usize, pattern: &Pattern) {
        self.push_undo_labeled(pattern_idx, pattern, "pattern edit");
    }

    pub fn push_undo_labeled(
        &mut self,
        pattern_idx: usize,
        pattern: &Pattern,
        label: &'static str,
    ) {
        self.push_undo_entry(
            label,
            UndoKind::Pattern(PatternSnapshot {
                pattern_idx,
                pattern: pattern.clone(),
            }),
        );
    }

    /// Record a previously captured module snapshot as one undo step.
    pub fn record_module_undo(&mut self, module: Module) {
        self.record_module_undo_labeled(module, "edit");
    }

    pub fn record_module_undo_labeled(&mut self, module: Module, label: &'static str) {
        self.push_undo_entry(label, UndoKind::Module(ModuleSnapshot::new(module)));
    }

    /// Capture the current module as a module-level undo step.
    pub fn push_module_undo(&mut self, label: &'static str) {
        let module = { self.lock().module.clone() };
        self.record_module_undo_labeled(module, label);
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }

    fn restore_module_snapshot(&mut self, snap: ModuleSnapshot) -> UndoKind {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        // Keep the current file path (saving is not an undoable edit), and mark
        // the restored content as unsaved.
        let path = eng.module.path.clone();
        let current = ModuleSnapshot::new(eng.module.clone());
        let mut restored = *snap.module;
        restored.path = path;
        restored.modified = true;
        let transport_ok = !eng.playing
            || (eng.song_pos < restored.orders.len()
                && eng.pattern_index < restored.patterns.len());
        eng.module = restored;
        if eng.playing && !transport_ok {
            eng.stop();
        }
        drop(eng);
        UndoKind::Module(current)
    }

    pub fn do_undo(&mut self) {
        let Some(UndoEntry { label, kind }) = self.undo.pop() else {
            self.set_status("Nothing to undo");
            return;
        };
        match kind {
            UndoKind::Pattern(snap) => {
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(current) = eng.module.patterns.get(snap.pattern_idx).cloned() {
                    self.redo.push(UndoEntry {
                        label,
                        kind: UndoKind::Pattern(PatternSnapshot {
                            pattern_idx: snap.pattern_idx,
                            pattern: current,
                        }),
                    });
                    eng.module.patterns[snap.pattern_idx] = snap.pattern;
                    eng.module.modified = true;
                }
                drop(eng);
            }
            UndoKind::Module(snap) => {
                let redo_kind = self.restore_module_snapshot(snap);
                self.redo.push(UndoEntry {
                    label,
                    kind: redo_kind,
                });
                self.env_point_sel = None;
                self.wave_sel = None;
                self.num_edit = None;
                self.selected_field = None;
                self.num_edit_undo_pushed = false;
                self.drag = DragState::None;
            }
        }
        self.set_status(format!("Undo: {label}"));
        self.clamp_all();
    }

    pub fn do_redo(&mut self) {
        let Some(UndoEntry { label, kind }) = self.redo.pop() else {
            self.set_status("Nothing to redo");
            return;
        };
        match kind {
            UndoKind::Pattern(snap) => {
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                if let Some(current) = eng.module.patterns.get(snap.pattern_idx).cloned() {
                    self.undo.push(UndoEntry {
                        label,
                        kind: UndoKind::Pattern(PatternSnapshot {
                            pattern_idx: snap.pattern_idx,
                            pattern: current,
                        }),
                    });
                    self.trim_undo_history();
                    eng.module.patterns[snap.pattern_idx] = snap.pattern;
                    eng.module.modified = true;
                }
                drop(eng);
            }
            UndoKind::Module(snap) => {
                let undo_kind = self.restore_module_snapshot(snap);
                self.undo.push(UndoEntry {
                    label,
                    kind: undo_kind,
                });
                self.trim_undo_history();
                self.env_point_sel = None;
                self.wave_sel = None;
                self.num_edit = None;
                self.selected_field = None;
                self.num_edit_undo_pushed = false;
                self.drag = DragState::None;
            }
        }
        self.set_status(format!("Redo: {label}"));
        self.clamp_all();
    }

    pub fn cursor_cell(&self, eng: &Engine) -> Cell {
        let pat_idx = self.current_pattern_index(&eng.module);
        eng.module
            .pattern_at(pat_idx)
            .map(|p| p.get(self.cursor_row, self.cursor_channel, eng.module.channels))
            .unwrap_or_default()
    }

    // ---- Edit step, live record and line operations ------------------------

    /// True while playback is actively advancing (not stopped or paused).
    pub fn playback_running(&self) -> bool {
        let eng = self.lock();
        eng.playing && !eng.paused
    }

    /// Step entry is only allowed when playback is not running; during
    /// playback, REC (live recording) is the only way notes enter a pattern.
    pub fn step_entry_allowed(&self) -> bool {
        !self.playback_running()
    }

    pub fn toggle_edit_mode(&mut self) {
        self.edit_mode = !self.edit_mode;
        if self.edit_mode {
            self.set_status("EDIT ON - step entry when stopped; REC records live during playback");
        } else {
            self.set_status("EDIT OFF (JAZZ) - keys audition only; press REC to record");
        }
    }

    pub fn set_edit_step(&mut self, step: usize) {
        self.edit_step = step.min(MAX_EDIT_STEP);
        self.set_status(format!("Edit step {}", self.edit_step));
    }

    pub fn adjust_edit_step(&mut self, delta: i32) {
        let step = (self.edit_step as i32 + delta).clamp(0, MAX_EDIT_STEP as i32) as usize;
        self.set_edit_step(step);
    }

    /// Advance the step-entry cursor by the current edit step. A step of zero
    /// leaves the cursor in place (useful for overdubbing the same row). With
    /// pattern wrap enabled, stepping past the last row continues into the next
    /// order/pattern.
    pub fn advance_cursor_after_entry(&mut self, rows: usize) {
        if self.edit_step == 0 {
            return;
        }
        let cur_rows = rows.max(1);
        let target = self.cursor_row + self.edit_step;
        if !self.pattern_wrap_next || target < cur_rows {
            self.cursor_row = target % cur_rows;
            self.ensure_cursor_visible();
            return;
        }
        let order_rows: Vec<usize> = {
            let __engine_arc = Arc::clone(&self.engine);
            let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            let len = eng.module.orders.len();
            let mut rows_per_order = Vec::with_capacity(len);
            for o in 0..len {
                let pidx = eng.module.pattern_for_order(o);
                rows_per_order.push(
                    eng.module
                        .pattern_at(pidx)
                        .map(|p| p.rows)
                        .unwrap_or(64)
                        .max(1),
                );
            }
            rows_per_order
        };
        if order_rows.is_empty() || self.selected_order + 1 >= order_rows.len() {
            self.cursor_row = target % cur_rows;
            self.ensure_cursor_visible();
            return;
        }
        let mut rem = target - cur_rows;
        let mut order = self.selected_order + 1;
        while order + 1 < order_rows.len() && rem >= order_rows[order] {
            rem -= order_rows[order];
            order += 1;
        }
        let next_rows = order_rows[order];
        self.select_order(order);
        self.cursor_row = rem % next_rows;
        self.ensure_cursor_visible();
    }

    pub fn toggle_pattern_wrap(&mut self) {
        self.pattern_wrap_next = !self.pattern_wrap_next;
        self.set_status(if self.pattern_wrap_next {
            "Pattern wrap: continues into next order/pattern"
        } else {
            "Pattern wrap: wraps within current pattern"
        });
    }

    pub fn chord_name(&self) -> &'static str {
        CHORD_TYPES[self.chord_type % CHORD_TYPES.len()].0
    }

    pub fn chord_intervals(&self) -> &'static [i32] {
        CHORD_TYPES[self.chord_type % CHORD_TYPES.len()].1
    }

    pub fn chord_width(&self) -> usize {
        self.chord_intervals().len().max(1)
    }

    /// Expand a root note (1..=96) into the active chord's playable notes.
    pub fn chord_notes_for(&self, root: u8) -> Vec<u8> {
        let mut notes = Vec::new();
        if root == 0 || root >= NOTE_OFF {
            return notes;
        }
        for &iv in self.chord_intervals() {
            let n = root as i32 + iv;
            if (1..=96).contains(&n) {
                notes.push(n as u8);
            }
        }
        notes
    }

    pub fn toggle_chord_mode(&mut self) {
        self.chord_mode = !self.chord_mode;
        if self.chord_mode {
            self.set_status(format!(
                "Chord mode ON: {} (spread across channels)",
                self.chord_name()
            ));
        } else {
            self.set_status("Chord mode OFF");
        }
    }

    pub fn cycle_chord_type(&mut self) {
        self.chord_type = (self.chord_type + 1) % CHORD_TYPES.len();
        if self.chord_mode {
            self.set_status(format!("Chord type: {}", self.chord_name()));
        } else {
            self.set_status(format!(
                "Chord type: {} (enable CHORD to use)",
                self.chord_name()
            ));
        }
    }

    pub fn toggle_live_record(&mut self) {
        self.live_record = !self.live_record;
        if !self.live_record {
            self.clear_live_record_state();
            self.set_status("Live record OFF");
        } else if self.screen == Screen::Pattern {
            self.set_status("Live record ON - F5/F6 to play, notes write to playing row");
        } else {
            self.set_status("Live record ON - open F2 Pattern and play to record");
        }
    }

    pub fn clear_live_record_state(&mut self) {
        self.live_recorded.clear();
    }

    /// True when live recording can accept a note right now.
    pub fn live_recording_active(&self) -> bool {
        if !self.live_record || self.screen != Screen::Pattern || self.dialog.is_some() {
            return false;
        }
        let __engine_arc = Arc::clone(&self.engine);
        let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        eng.playing && !eng.paused
    }

    fn playing_position(&self) -> Option<(usize, usize)> {
        let __engine_arc = Arc::clone(&self.engine);
        let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        if eng.playing && !eng.paused {
            Some((eng.pattern_index, eng.row))
        } else {
            None
        }
    }

    fn ranges_overlap(a0: usize, a1: usize, b0: usize, b1: usize) -> bool {
        a0 <= b1 && b0 <= a1
    }

    /// Write a live-recorded note (or chord spread across channels) on the
    /// cursor channel at the playing row.
    pub fn record_live_note(&mut self, note: u8, source: LiveNoteSource) {
        let Some((pat_idx, row)) = self.playing_position() else {
            return;
        };
        let notes = if self.chord_mode {
            self.chord_notes_for(note)
        } else {
            vec![note]
        };
        if notes.is_empty() {
            return;
        }
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let channels = eng.module.channels;
        let ch0 = self.cursor_channel.min(channels.saturating_sub(1));
        let ins = self.current_instrument_number();
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        if row >= pat.rows || channels == 0 {
            return;
        }
        let mut writes: Vec<(usize, u8)> = Vec::new();
        for (i, &n) in notes.iter().enumerate() {
            let ch = ch0 + i;
            if ch >= channels {
                break;
            }
            writes.push((ch, n));
        }
        if writes.is_empty() {
            return;
        }
        let ch_end = writes.last().map(|w| w.0).unwrap_or(ch0);
        let changed = writes.iter().any(|&(ch, n)| {
            let existing = pat.get(row, ch, channels);
            existing.note != n || existing.instrument != ins
        });
        if changed {
            self.push_undo_labeled(pat_idx, &pat, "live record");
            if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                for &(ch, n) in &writes {
                    if let Some(cell) = p.get_mut(row, ch, channels) {
                        cell.note = n;
                        cell.instrument = ins;
                    }
                }
            }
            eng.module.modified = true;
        }
        drop(eng);
        // An XM channel is monophonic: a new note replaces older held notes on
        // any channel it overlaps.
        self.live_recorded.retain(|n| {
            n.pattern_idx != pat_idx || !Self::ranges_overlap(n.channel, n.channel_end, ch0, ch_end)
        });
        self.live_recorded.push(LiveRecordedNote {
            source,
            pattern_idx: pat_idx,
            channel: ch0,
            channel_end: ch_end,
            row,
        });
    }

    /// Write an explicit note-off at the playing position while live recording.
    pub fn record_live_note_off_at_playhead(&mut self) {
        let Some((pat_idx, row)) = self.playing_position() else {
            return;
        };
        let width = if self.chord_mode {
            self.chord_width()
        } else {
            1
        };
        let channels = self.lock().module.channels.max(1);
        let ch0 = self.cursor_channel.min(channels - 1);
        let ch1 = (ch0 + width.saturating_sub(1)).min(channels - 1);
        self.write_live_note_off_range(pat_idx, row, ch0, ch1, true);
    }

    /// Handle a released live-recorded key. Removes it from the held list and,
    /// when it was the last held note on its channel range, writes note-offs at
    /// the current release row (unless that row already holds another note).
    pub fn release_live_recorded(&mut self, source: LiveNoteSource) {
        let Some(pos) = self.live_recorded.iter().position(|n| n.source == source) else {
            return;
        };
        let entry = self.live_recorded.remove(pos);
        let Some((pat_idx, row)) = self.playing_position() else {
            return;
        };
        if pat_idx != entry.pattern_idx || row <= entry.row {
            return;
        }
        if self.live_recorded.iter().any(|n| {
            n.pattern_idx == pat_idx
                && Self::ranges_overlap(n.channel, n.channel_end, entry.channel, entry.channel_end)
        }) {
            return;
        }
        self.write_live_note_off_range(
            entry.pattern_idx,
            row,
            entry.channel,
            entry.channel_end,
            false,
        );
    }

    fn write_live_note_off_range(
        &mut self,
        pat_idx: usize,
        row: usize,
        ch0: usize,
        ch1: usize,
        overwrite: bool,
    ) {
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let channels = eng.module.channels.max(1);
        let ch0 = ch0.min(channels - 1);
        let ch1 = ch1.min(channels - 1);
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        if row >= pat.rows || ch0 > ch1 {
            return;
        }
        let mut targets = Vec::new();
        for ch in ch0..=ch1 {
            let cell = pat.get(row, ch, channels);
            if !overwrite && cell.note != 0 {
                continue;
            }
            if cell.note == NOTE_OFF && cell.instrument == 0 {
                continue;
            }
            targets.push(ch);
        }
        if targets.is_empty() {
            return;
        }
        self.push_undo_labeled(pat_idx, &pat, "live note-off");
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            for ch in targets {
                if let Some(c) = p.get_mut(row, ch, channels) {
                    c.note = NOTE_OFF;
                    c.instrument = 0;
                }
            }
        }
        eng.module.modified = true;
    }

    // ---- Launchkey pad LED feedback ---------------------------------------

    const LK_OFF: u8 = 0;
    const LK_RED: u8 = 5;
    const LK_ORANGE: u8 = 9;
    const LK_YELLOW: u8 = 13;
    const LK_GREEN: u8 = 19;
    const LK_CYAN: u8 = 37;
    const LK_BLUE: u8 = 45;

    fn launchkey_session_led_note(slot: usize) -> u8 {
        if slot < 8 {
            96 + slot as u8
        } else {
            112 + (slot - 8) as u8
        }
    }

    fn launchkey_drum_led_note(slot: usize) -> u8 {
        const TOP: [u8; 8] = [40, 41, 42, 43, 48, 49, 50, 51];
        const BOTTOM: [u8; 8] = [36, 37, 38, 39, 44, 45, 46, 47];
        if slot < 8 {
            TOP[slot]
        } else {
            BOTTOM[slot - 8]
        }
    }

    fn launchkey_session_pad_colors(&self) -> [u8; 16] {
        let eng = self.lock();
        let channels = eng.module.channels.min(8);
        let orders_len = eng.module.orders.len();
        let playing_jam = eng.playing && eng.mode == PlayMode::Jam;
        let queued = eng.queued_jam_order;
        let mut out = [Self::LK_OFF; 16];
        for col in 0..8 {
            if col >= channels {
                continue;
            }
            // Top row: channel mute state (blue = active, yellow = muted).
            out[col] = if eng.mute[col] {
                Self::LK_YELLOW
            } else {
                Self::LK_BLUE
            };
            // Bottom row: current Stop/Solo/Mute/Clips pad mode.
            out[8 + col] = match self.launchkey_ssm_mode {
                0 => {
                    let order = self.jam_page * JAM_PER_PAGE + col;
                    if order < orders_len {
                        if playing_jam && eng.song_pos == order {
                            Self::LK_GREEN
                        } else if queued == Some(order) {
                            Self::LK_YELLOW
                        } else if self.selected_order == order {
                            Self::LK_ORANGE
                        } else {
                            Self::LK_CYAN
                        }
                    } else {
                        Self::LK_OFF
                    }
                }
                1 => Self::LK_RED,
                2 => {
                    if eng.solo[col] {
                        Self::LK_BLUE
                    } else {
                        Self::LK_OFF
                    }
                }
                _ => {
                    if eng.mute[col] {
                        Self::LK_YELLOW
                    } else {
                        Self::LK_BLUE
                    }
                }
            };
        }
        out
    }

    fn launchkey_drum_pad_colors(&self) -> [u8; 16] {
        let idle = if self.live_record {
            Self::LK_RED
        } else if self.edit_mode {
            Self::LK_ORANGE
        } else {
            Self::LK_BLUE
        };
        let mut out = [Self::LK_OFF; 16];
        for (slot, color) in out.iter_mut().enumerate() {
            let note = Self::launchkey_drum_led_note(slot);
            *color = if self.midi_keys_down.contains(&note) {
                Self::LK_GREEN
            } else {
                idle
            };
        }
        out
    }

    /// Compute changed Launchkey pad LED messages for the current state.
    /// Session pads show mute/mixer/clip state; Drum pads show the current
    /// EDIT/REC state and light green while held. Unsupported custom layouts
    /// leave the device LEDs alone.
    pub fn launchkey_led_updates(&mut self) -> Vec<[u8; 3]> {
        let mode = self.launchkey_pad_mode;
        if mode != 1 && mode != 2 {
            if self.launchkey_led_mode != mode {
                self.launchkey_led_mode = mode;
                self.launchkey_led_cache = [0xFF; 16];
            }
            return Vec::new();
        }
        if self.launchkey_led_mode != mode {
            self.launchkey_led_mode = mode;
            self.launchkey_led_cache = [0xFF; 16];
        }
        let colors = if mode == 2 {
            self.launchkey_session_pad_colors()
        } else {
            self.launchkey_drum_pad_colors()
        };
        // Session static colour is Note On channel 1; Drum static is channel 10.
        let status = if mode == 2 { 0x90u8 } else { 0x99u8 };
        let mut messages = Vec::new();
        for slot in 0..16 {
            let color = colors[slot];
            if self.launchkey_led_cache[slot] == color {
                continue;
            }
            self.launchkey_led_cache[slot] = color;
            let note = if mode == 2 {
                Self::launchkey_session_led_note(slot)
            } else {
                Self::launchkey_drum_led_note(slot)
            };
            messages.push([status, note, color]);
        }
        messages
    }

    /// Insert a blank row at the cursor row in the current channel, shifting
    /// the data below down (the last row is dropped).
    pub fn insert_pattern_row(&mut self) {
        let pat_idx = {
            let __engine_arc = Arc::clone(&self.engine);
            let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            self.current_pattern_index(&eng.module)
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let channels = eng.module.channels;
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        let ch = self.cursor_channel;
        let row = self.cursor_row;
        if ch >= channels || row >= pat.rows {
            return;
        }
        self.push_undo_labeled(pat_idx, &pat, "insert row");
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            for r in (row + 1..p.rows).rev() {
                let prev = p.get(r - 1, ch, channels);
                p.set(r, ch, channels, prev);
            }
            p.set(row, ch, channels, Cell::default());
        }
        eng.module.modified = true;
        drop(eng);
        self.set_status(format!("Inserted row at {:02X}", row));
    }

    /// Delete the row under the cursor in the current channel, shifting the
    /// data below up (the last row becomes empty).
    pub fn delete_pattern_row(&mut self) {
        let pat_idx = {
            let __engine_arc = Arc::clone(&self.engine);
            let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            self.current_pattern_index(&eng.module)
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let channels = eng.module.channels;
        let Some(pat) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        let ch = self.cursor_channel;
        let row = self.cursor_row;
        if ch >= channels || row >= pat.rows {
            return;
        }
        self.push_undo_labeled(pat_idx, &pat, "delete row");
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            for r in row..p.rows.saturating_sub(1) {
                let next = p.get(r + 1, ch, channels);
                p.set(r, ch, channels, next);
            }
            p.set(p.rows - 1, ch, channels, Cell::default());
        }
        eng.module.modified = true;
        drop(eng);
        self.set_status(format!("Deleted row at {:02X}", row));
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
        let old = self.num_field_value(&eng, field);
        let before = if !self.num_edit_undo_pushed {
            Some(eng.module.clone())
        } else {
            None
        };
        self.set_num_field(&mut eng, field, value);
        let changed = self.num_field_value(&eng, field) != old;
        drop(eng);
        if changed {
            self.num_edit_undo_pushed = true;
            if let Some(before) = before {
                self.record_module_undo_labeled(before, field.label());
            }
        }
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
                    let old = self.num_field_value(&eng, field);
                    let before = if !self.num_edit_undo_pushed {
                        Some(eng.module.clone())
                    } else {
                        None
                    };
                    self.set_num_field(&mut eng, field, value);
                    let changed = self.num_field_value(&eng, field) != old;
                    drop(eng);
                    if changed {
                        self.num_edit_undo_pushed = true;
                        if let Some(before) = before {
                            self.record_module_undo_labeled(before, field.label());
                        }
                    }
                }
            }
        }
    }

    pub fn clear_num_edit(&mut self) {
        self.num_edit = None;
        self.num_edit_undo_pushed = false;
    }

    // ---- Instrument screen actions ----------------------------------------

    pub fn env_toggle_flag(&mut self, kind: EnvKind, flag: u8) {
        let ins_idx = (self.selected_instrument - 1) as usize;
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let before = eng.module.clone();
        let mut changed = false;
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
            changed = true;
        }
        drop(eng);
        if changed {
            self.record_module_undo_labeled(before, "envelope flag");
        }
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
        let undo_label = match op {
            SampleOp::Normalize => "normalize sample",
            SampleOp::Reverse => "reverse sample",
            SampleOp::Crop => "crop sample",
            SampleOp::Silence => "silence sample",
            SampleOp::FadeIn | SampleOp::FadeOut => "fade sample",
            SampleOp::AmpUp | SampleOp::AmpDown => "amplify sample",
            SampleOp::LoopSel => "set sample loop",
            SampleOp::LoopOff => "clear sample loop",
            SampleOp::ClearSel => "sample edit",
        };
        let before = if matches!(op, SampleOp::ClearSel) {
            None
        } else {
            Some(eng.module.clone())
        };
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
        let mut changed = false;
        match op {
            SampleOp::Normalize => {
                let peak = smp.data.iter().fold(0.0f32, |a, b| a.max(b.abs()));
                if peak > 1e-6 {
                    let gain = 0.95 / peak;
                    for x in &mut smp.data {
                        *x = (*x * gain).clamp(-1.0, 1.0);
                    }
                    msg = format!("Normalized (gain x{:.2})", gain);
                    changed = true;
                }
            }
            SampleOp::Reverse => {
                if len > 1 {
                    smp.data.reverse();
                    if smp.loop_type != LoopType::None && smp.loop_length > 0 {
                        let end = smp.loop_start + smp.loop_length;
                        if end as usize <= len {
                            smp.loop_start = (len as u32).saturating_sub(end);
                        }
                    }
                    self.wave_sel = None;
                    msg = "Reversed sample".into();
                    changed = true;
                }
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
                        changed = true;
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
                    changed = len > 0;
                } else {
                    for x in &mut smp.data {
                        *x = 0.0;
                    }
                    msg = "Cleared sample".into();
                    changed = len > 0;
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
                changed = b > a;
            }
            SampleOp::AmpUp => {
                if len > 0 {
                    for x in &mut smp.data {
                        *x = (*x * 1.25).clamp(-1.0, 1.0);
                    }
                    msg = "Amplified +25%".into();
                    changed = true;
                }
            }
            SampleOp::AmpDown => {
                if len > 0 {
                    for x in &mut smp.data {
                        *x *= 0.8;
                    }
                    msg = "Attenuated -20%".into();
                    changed = true;
                }
            }
            SampleOp::LoopSel => {
                if let Some((a, b)) = sel {
                    let (a, b) = (a.min(len), b.min(len));
                    if b > a + 1 {
                        smp.loop_start = a as u32;
                        smp.loop_length = (b - a) as u32;
                        smp.loop_type = LoopType::Forward;
                        msg = format!("Loop set {}+{}", a, b - a);
                        changed = true;
                    } else {
                        msg = "Selection too small for a loop".into();
                    }
                } else {
                    msg = "Select a loop range first".into();
                }
            }
            SampleOp::LoopOff => {
                if smp.loop_type != LoopType::None || smp.loop_start != 0 || smp.loop_length != 0 {
                    smp.loop_type = LoopType::None;
                    smp.loop_start = 0;
                    smp.loop_length = 0;
                    msg = "Loop disabled".into();
                    changed = true;
                }
            }
            SampleOp::ClearSel => {
                self.wave_sel = None;
                msg = "Selection cleared".into();
            }
        }
        if changed {
            eng.module.modified = true;
        }
        drop(eng);
        if changed {
            if let Some(before) = before {
                self.record_module_undo_labeled(before, undo_label);
            }
        }
        if !msg.is_empty() {
            self.set_status(msg);
        }
    }

    // ---- File workflows ----------------------------------------------------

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

    pub fn default_export_pattern_name(&self) -> String {
        let name = self.module_display_name();
        let full = Self::sanitize_filename(&name, "song", ".wav");
        let stem = full.strip_suffix(".wav").unwrap_or("song");
        let pat = {
            let eng = self.lock();
            self.current_pattern_index(&eng.module)
        };
        format!("{stem}_P{pat:02X}.wav")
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
            FileMode::ExportPatternWav => self.default_export_pattern_name(),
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
                    | FileMode::ExportPatternWav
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
                lower.ends_with(".xm")
                    || lower.ends_with(".mod")
                    || lower.ends_with(".s3m")
                    || lower.ends_with(".it")
                    || lower.ends_with(".loomtrak")
            }
            FileMode::SaveModule => lower.ends_with(".xm"),
            FileMode::SaveProject => lower.ends_with(".loomtrak"),
            FileMode::ExportWav | FileMode::ExportPatternWav | FileMode::ImportSample => {
                lower.ends_with(".wav")
            }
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
            | FileMode::ExportPatternWav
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
            | FileMode::ExportPatternWav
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
        let result = crate::load_module_with_notes(path);
        let fx = crate::project::read_project_master_fx(path);
        self.adopt_loaded_module(result, fx, Some(path), &path.display().to_string());
    }

    /// Load a module from in-memory bytes (browser file picker / drag & drop).
    pub fn load_module_data(&mut self, label: &str, data: &[u8]) {
        let result = crate::load_module_bytes_with_notes(data);
        let fx = if crate::project::is_project_data(data) {
            crate::project::parse_project_master_fx(data)
        } else {
            None
        };
        self.adopt_loaded_module(result, fx, None, label);
    }

    fn adopt_loaded_module(
        &mut self,
        result: crate::error::Result<(Module, Vec<String>)>,
        master_fx: Option<crate::engine::master_fx::MasterFxSettings>,
        path: Option<&Path>,
        label: &str,
    ) {
        match result {
            Ok((module, import_notes)) => {
                let name = module.name.clone();
                {
                    let __engine_arc = Arc::clone(&self.engine);
                    let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                    eng.stop();
                    eng.set_module(module);
                    // Projects remember the master FX rack; XM/MOD files and
                    // older projects keep the current (session) rack.
                    if let Some(fx) = master_fx {
                        eng.set_master_fx(fx);
                    }
                }
                if let Some(parent) = path.and_then(|p| p.parent()) {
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
                self.side_instr_scroll = 0;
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
                    label.to_string()
                } else {
                    name
                };
                if import_notes.is_empty() {
                    self.set_status(format!("Loaded '{}'", shown));
                } else {
                    self.set_status(format!(
                        "Loaded '{}' (converted to XM; {} import note(s), see `loomtrak info`)",
                        shown,
                        import_notes.len()
                    ));
                }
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
                let (module, fx) = {
                    let eng = self.lock();
                    (eng.module.clone(), eng.master_fx())
                };
                let result = crate::project::write_project_with_fx(&path, &module, Some(&fx));
                if result.is_ok() {
                    let mut eng = self.lock();
                    eng.module.path = Some(path.clone());
                    eng.module.modified = false;
                }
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
                let (module, flattened) = {
                    let eng = self.lock();
                    (eng.module.clone(), eng.module.has_arranger_overrides())
                };
                let result = crate::save_module_with_report(&path, &module);
                let bounced = result
                    .as_ref()
                    .ok()
                    .and_then(|c| crate::livesynth::bounce_summary(c));
                let result = result.map(|_| ());
                if result.is_ok() {
                    let mut eng = self.lock();
                    eng.module.path = Some(path.clone());
                    eng.module.modified = false;
                }
                match result {
                    Ok(()) => {
                        if let Some(parent) = path.parent() {
                            if !parent.as_os_str().is_empty() {
                                self.last_dir = parent.to_path_buf();
                            }
                        }
                        if let Some(b) = bounced {
                            self.set_status(format!(
                                "Saved {} ({b}; save a project to keep them live)",
                                path.display()
                            ));
                        } else if flattened {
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
            FileMode::ExportPatternWav => self.start_pattern_wav_export(path),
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

    /// Set the user master output gain (0..=200%, 100% = unity).
    pub fn set_master_volume(&mut self, volume: u8) {
        let v = volume.min(MAX_MASTER_VOLUME);
        self.lock().set_master_volume(v);
        self.set_status(format!("Master volume {}%", v));
    }

    /// Set one channel's mixer fader gain (0..=200%, 100% = unity).
    pub fn set_channel_mix_volume(&mut self, ch: usize, volume: u8) {
        let channels = {
            let mut eng = self.lock();
            if ch >= eng.module.channels.min(MAX_CHANNELS) {
                return;
            }
            let v = volume.min(MAX_CHANNEL_VOLUME);
            eng.set_channel_volume(ch, v);
            v
        };
        self.set_status(format!("Channel {:02} volume {}%", ch + 1, channels));
    }

    /// Start a non-blocking WAV render on a background thread and show the
    /// progress dialog. The module and live mixer settings are cloned, so
    /// playback/editing can continue conceptually and cancelling never leaves
    /// a partial destination file.
    pub fn start_wav_export(&mut self, path: PathBuf) {
        if cfg!(target_arch = "wasm32") {
            self.set_status("WAV export needs the desktop app (browser build)");
            return;
        }
        let (module, mix) = {
            let eng = self.lock();
            (eng.module.clone(), eng.mix_snapshot())
        };
        let job = wavexport::spawn_wav_export_mix(
            module,
            path,
            wavexport::EXPORT_SAMPLE_RATE,
            wavexport::EXPORT_MAX_SECONDS,
            mix,
        );
        self.wav_export = Some(job);
        self.dialog = Some(Dialog::WavExport);
        self.set_status("Rendering WAV...");
    }

    /// Render only the currently selected pattern/order slot to WAV.
    pub fn start_pattern_wav_export(&mut self, path: PathBuf) {
        if cfg!(target_arch = "wasm32") {
            self.set_status("WAV export needs the desktop app (browser build)");
            return;
        }
        let (module, mix, pat_idx) = {
            let eng = self.lock();
            let pat_idx = self.current_pattern_index(&eng.module);
            (eng.module.clone(), eng.mix_snapshot(), pat_idx)
        };
        let job = wavexport::spawn_wav_export_pattern_mix(
            module,
            path,
            wavexport::EXPORT_SAMPLE_RATE,
            wavexport::EXPORT_MAX_SECONDS,
            mix,
            pat_idx,
        );
        self.wav_export = Some(job);
        self.dialog = Some(Dialog::WavExport);
        self.set_status(format!("Rendering pattern P{pat_idx:02X} WAV..."));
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
        let (changed, primary, before) = {
            let mut eng = self.lock();
            let will_change = eng.module.lane_ref(slot, ch) != lane;
            let before = if will_change {
                Some(eng.module.clone())
            } else {
                None
            };
            let changed = eng.module.set_lane_ref(slot, ch, lane);
            let primary = eng.module.pattern_for_order(slot);
            if changed {
                eng.module.modified = true;
            }
            (changed, primary, before)
        };
        if !changed {
            self.set_status("Lane unchanged");
            return;
        }
        if let Some(before) = before {
            self.record_module_undo_labeled(before, "arranger lane");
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
        let before = eng.module.clone();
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
        self.record_module_undo_labeled(before, "materialize slot");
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
        if let Some(path) = path
            .as_ref()
            .filter(|p| !crate::path_is_native_save_format(p))
        {
            // Imported MOD/S3M/IT: never write XM data under the original
            // file name and extension. Offer "Save XM" with <stem>.xm instead.
            self.open_file_browser(FileMode::SaveModule);
            let stem = path
                .file_stem()
                .map(|s| s.to_string_lossy().to_string())
                .unwrap_or_default();
            if let Some(Dialog::File(state)) = self.dialog.as_mut() {
                if let Some(parent) = path.parent().filter(|p| p.is_dir()) {
                    state.dir = parent.to_path_buf();
                    Self::refresh_file_entries(state);
                }
                state.filename = Self::sanitize_filename(&stem, "untitled", ".xm");
            }
            self.set_status("Imported module: choose a file name to save it as XM");
            return;
        }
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
        let mut before: Option<Module> = None;
        {
            let __engine_arc = Arc::clone(&self.engine);
            let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            let can_add = eng
                .module
                .instruments
                .get(ins_idx)
                .map(|i| i.samples.len() < MAX_SAMPLES_PER_INSTRUMENT)
                .unwrap_or(false);
            if can_add {
                before = Some(eng.module.clone());
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    if let Some(idx) = ins.add_sample(new_sample) {
                        idx_out = idx;
                        if idx == 0 {
                            ins.sample_map = [0; 96];
                        }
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
        if let Some(before) = before {
            self.record_module_undo_labeled(before, "import sample");
        }
        if let Some(parent) = path.parent() {
            self.last_dir = parent.to_path_buf();
        }
        self.selected_sample = idx_out;
        self.wave_sel = None;
        if idx_out > 0 {
            self.set_status(format!(
                "Imported '{}' ({} frames) as sample {:02X} - use SAMPLE MAP or MAP ALL to assign notes",
                stem,
                frames,
                idx_out
            ));
        } else {
            self.set_status(format!(
                "Imported '{}' ({} frames) as sample 00 (mapped to all notes)",
                stem, frames
            ));
        }
    }

    /// Ask before replacing a non-empty instrument bank; load immediately on
    /// a fresh blank module. Patterns/orders and instruments beyond the kit are
    /// kept.
    pub fn request_load_starter_kit(&mut self) {
        let has_content = {
            let __engine_arc = Arc::clone(&self.engine);
            let eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            eng.module
                .instruments
                .iter()
                .any(|i| i.has_samples() || !i.name.is_empty())
        };
        if has_content {
            self.dialog = Some(Dialog::Confirm {
                title: "Load Starter Kit".into(),
                message: format!(
                    "Replace instruments 01-{:02X} with the built-in Starter Kit?\nPatterns, orders and other instruments are kept.",
                    starter::STARTER_KIT_COUNT
                ),
                action: ConfirmAction::LoadStarterKit,
            });
        } else {
            self.load_starter_kit();
        }
    }

    /// Replace the first Starter Kit instrument slots with the procedurally
    /// generated bank (drums, bass, leads, pads/keys, FX).
    pub fn load_starter_kit(&mut self) {
        let kit = starter::build_starter_instruments();
        let count = kit.len();
        let before = {
            let __engine_arc = Arc::clone(&self.engine);
            let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            let before = eng.module.clone();
            for (i, ins) in kit.into_iter().enumerate() {
                if i < eng.module.instruments.len() {
                    eng.module.instruments[i] = ins;
                }
            }
            eng.module.modified = true;
            eng.stop_preview();
            before
        };
        self.record_module_undo_labeled(before, "Starter Kit");
        self.preview_active = false;
        self.sample_preview_active = false;
        self.preview_note = None;
        self.midi_preview_owned = false;
        self.midi_active_note = None;
        self.midi_keys_down.clear();
        self.midi_sustained.clear();
        self.selected_instrument = 1;
        self.selected_sample = 0;
        self.inst_list_scroll = 0;
        self.wave_sel = None;
        self.env_point_sel = None;
        self.env_edit = EnvKind::Vol;
        self.selected_field = None;
        self.num_edit = None;
        self.set_status(format!(
            "Starter Kit loaded: {} instruments (F3 to browse, keys preview)",
            count
        ));
    }

    pub fn new_blank_sample(&mut self) {
        let ins_idx = (self.selected_instrument - 1) as usize;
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
        let mut added = None;
        let mut before = None;
        {
            let __engine_arc = Arc::clone(&self.engine);
            let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            let can_add = eng
                .module
                .instruments
                .get(ins_idx)
                .map(|i| i.samples.len() < MAX_SAMPLES_PER_INSTRUMENT)
                .unwrap_or(false);
            if can_add {
                before = Some(eng.module.clone());
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    if let Some(idx) = ins.add_sample(sample) {
                        if idx == 0 {
                            ins.sample_map = [0; 96];
                        }
                        if ins.name.is_empty() {
                            ins.name = "Instrument".into();
                        }
                        eng.module.modified = true;
                        added = Some(idx);
                    }
                }
            }
        }
        if let Some(idx) = added {
            if let Some(before) = before {
                self.record_module_undo_labeled(before, "new sample");
            }
            self.selected_sample = idx;
            if idx > 0 {
                self.set_status(format!(
                    "Added blank sample as {:02X} - use SAMPLE MAP or MAP ALL to assign notes",
                    idx
                ));
            } else {
                self.set_status("Added blank sample (256 frames, mapped to all notes)");
            }
        } else {
            self.set_status("Instrument already has 16 samples");
        }
    }

    pub fn delete_selected_sample(&mut self) {
        let ins_idx = (self.selected_instrument - 1) as usize;
        let smp_idx = self.selected_sample;
        let mut before = None;
        let mut changed = false;
        {
            let __engine_arc = Arc::clone(&self.engine);
            let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
            let exists = eng
                .module
                .instruments
                .get(ins_idx)
                .map(|ins| smp_idx < ins.samples.len())
                .unwrap_or(false);
            if exists {
                before = Some(eng.module.clone());
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    ins.remove_sample(smp_idx);
                    eng.module.modified = true;
                    changed = true;
                }
            }
        }
        if changed {
            if let Some(before) = before {
                self.record_module_undo_labeled(before, "delete sample");
            }
        }
        self.wave_sel = None;
        self.clamp_selection();
        self.set_status("Deleted sample");
    }

    /// True when an instrument slot has no user content.
    fn instrument_is_empty(ins: &Instrument) -> bool {
        ins.samples.is_empty()
            && ins.name.is_empty()
            && ins.sample_map.iter().all(|&v| v == 0)
            && ins.vol_env.points.is_empty()
            && ins.pan_env.points.is_empty()
            && ins.vol_env.flags == 0
            && ins.pan_env.flags == 0
            && ins.fadeout == 0
            && ins.vibrato.kind == 0
            && ins.vibrato.sweep == 0
            && ins.vibrato.depth == 0
            && ins.vibrato.rate == 0
    }

    fn copy_name(base: &str, fallback: &str) -> String {
        let mut base = if base.trim().is_empty() {
            fallback.to_string()
        } else {
            base.trim().to_string()
        };
        if base.chars().count() > 17 {
            base = base.chars().take(17).collect();
        }
        format!("{base} Copy").chars().take(22).collect()
    }

    fn first_empty_instrument_except(module: &Module, skip: Option<usize>) -> Option<usize> {
        (0..module.instruments.len())
            .find(|&i| Some(i) != skip && Self::instrument_is_empty(&module.instruments[i]))
    }

    /// Select an unused instrument slot (or the current one if already empty).
    pub fn new_instrument(&mut self) {
        let cur = (self.current_instrument_number() - 1) as usize;
        let target = {
            let eng = self.lock();
            if Self::instrument_is_empty(&eng.module.instruments[cur]) {
                Some(cur)
            } else {
                Self::first_empty_instrument_except(&eng.module, Some(cur))
            }
        };
        match target {
            Some(idx) => {
                self.selected_instrument = (idx + 1) as u8;
                self.selected_sample = 0;
                self.env_point_sel = None;
                self.selected_field = None;
                self.num_edit = None;
                if let Some(parent) = self.selected_instrument.checked_sub(1) {
                    self.inst_list_scroll = visible_scroll_offset(
                        self.inst_list_scroll,
                        parent as usize,
                        MAX_INSTRUMENTS,
                        SIDEBAR_INSTRUMENTS_VISIBLE,
                    );
                }
                self.set_status(format!(
                    "Instrument {:02X} ready - add or import a sample",
                    idx + 1
                ));
            }
            None => self.set_status("All 128 instruments are in use"),
        }
    }

    pub fn duplicate_instrument(&mut self) {
        let cur = (self.current_instrument_number() - 1) as usize;
        let mut eng = self.lock();
        let Some(target) = Self::first_empty_instrument_except(&eng.module, Some(cur)) else {
            drop(eng);
            self.set_status("All 128 instruments are in use");
            return;
        };
        let before = eng.module.clone();
        let mut copy = eng.module.instruments[cur].clone();
        copy.name = Self::copy_name(&copy.name, "Instrument");
        let name = copy.name.clone();
        eng.module.instruments[target] = copy;
        eng.module.modified = true;
        drop(eng);
        self.record_module_undo_labeled(before, "duplicate instrument");
        self.selected_instrument = (target + 1) as u8;
        self.selected_sample = 0;
        self.env_point_sel = None;
        self.inst_list_scroll = visible_scroll_offset(
            self.inst_list_scroll,
            target,
            MAX_INSTRUMENTS,
            SIDEBAR_INSTRUMENTS_VISIBLE,
        );
        self.set_status(format!(
            "Duplicated instrument {:02X} to {:02X} '{}'",
            cur + 1,
            target + 1,
            name
        ));
    }

    pub fn duplicate_sample(&mut self) {
        let ins_idx = (self.current_instrument_number() - 1) as usize;
        let smp_idx = self.selected_sample;
        let mut eng = self.lock();
        let Some(ins) = eng.module.instruments.get(ins_idx) else {
            drop(eng);
            self.set_status("No instrument selected");
            return;
        };
        if smp_idx >= ins.samples.len() {
            drop(eng);
            self.set_status("No sample selected");
            return;
        }
        if ins.samples.len() >= MAX_SAMPLES_PER_INSTRUMENT {
            drop(eng);
            self.set_status("Instrument already has 16 samples");
            return;
        }
        let before = eng.module.clone();
        let mut copy = ins.samples[smp_idx].clone();
        let source_name = copy.name.clone();
        copy.name = Self::copy_name(&copy.name, "Sample");
        let name = copy.name.clone();
        let new_idx = {
            let ins = eng.module.instruments.get_mut(ins_idx).unwrap();
            ins.samples.push(copy);
            ins.samples.len() - 1
        };
        eng.module.modified = true;
        drop(eng);
        self.record_module_undo_labeled(before, "duplicate sample");
        self.selected_sample = new_idx;
        self.wave_sel = None;
        self.set_status(format!(
            "Duplicated sample {:02X} '{}' to {:02X} '{}'",
            smp_idx, source_name, new_idx, name
        ));
    }

    pub fn move_sample_to_new_instrument(&mut self) {
        let ins_idx = (self.current_instrument_number() - 1) as usize;
        let smp_idx = self.selected_sample;
        let mut eng = self.lock();
        let Some(sample_len) = eng.module.instruments.get(ins_idx).map(|i| i.samples.len()) else {
            drop(eng);
            self.set_status("No instrument selected");
            return;
        };
        if smp_idx >= sample_len {
            drop(eng);
            self.set_status("No sample selected");
            return;
        }
        let Some(target) = Self::first_empty_instrument_except(&eng.module, Some(ins_idx)) else {
            drop(eng);
            self.set_status("All 128 instruments are in use");
            return;
        };
        let before = eng.module.clone();
        let moved = {
            let ins = eng.module.instruments.get_mut(ins_idx).unwrap();
            let sample = ins.samples[smp_idx].clone();
            let moved_name = sample.name.clone();
            ins.remove_sample(smp_idx);
            if ins.samples.is_empty() && ins.name == moved_name {
                ins.name.clear();
            }
            let mut new_ins = Instrument::default();
            new_ins.name = moved_name.chars().take(22).collect();
            new_ins.samples.push(sample);
            new_ins.sample_map = [0; 96];
            eng.module.instruments[target] = new_ins;
            moved_name
        };
        eng.module.modified = true;
        drop(eng);
        self.record_module_undo_labeled(before, "move sample to instrument");
        self.selected_instrument = (target + 1) as u8;
        self.selected_sample = 0;
        self.wave_sel = None;
        self.env_point_sel = None;
        self.selected_field = None;
        self.num_edit = None;
        self.inst_list_scroll = visible_scroll_offset(
            self.inst_list_scroll,
            target,
            MAX_INSTRUMENTS,
            SIDEBAR_INSTRUMENTS_VISIBLE,
        );
        self.set_status(format!(
            "Moved sample '{}' to new instrument {:02X}",
            moved,
            target + 1
        ));
    }

    pub fn sample_map_assign_all(&mut self) {
        let ins_idx = (self.current_instrument_number() - 1) as usize;
        let smp_idx = self.selected_sample;
        let mut eng = self.lock();
        let Some(ins) = eng.module.instruments.get(ins_idx) else {
            drop(eng);
            self.set_status("No instrument selected");
            return;
        };
        if smp_idx >= ins.samples.len() {
            drop(eng);
            self.set_status("No sample selected to map");
            return;
        }
        let before = eng.module.clone();
        if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
            ins.sample_map = [smp_idx as u8; 96];
        }
        eng.module.modified = true;
        drop(eng);
        self.record_module_undo_labeled(before, "map all notes");
        self.set_status(format!("Mapped all 96 notes to sample {:02X}", smp_idx));
    }

    /// Clear transient MIDI/key preview state before reconnecting devices.
    pub fn reset_midi_after_rescan(&mut self) {
        self.launchkey_connected = false;
        self.launchkey_shift = false;
        self.launchkey_led_cache = [0xFF; 16];
        self.launchkey_led_mode = 0xFF;
        self.midi_keys_down.clear();
        self.midi_sustained.clear();
        self.midi_sustain = false;
        self.midi_active_note = None;
        self.preview_active = false;
        self.sample_preview_active = false;
        self.preview_note = None;
        self.midi_preview_owned = false;
        self.lock().stop_preview();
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
        let before = eng.module.clone();
        eng.module
            .arranger_insert_slot(insert_at, Some(source_slot));
        eng.module.orders.insert(insert_at, pat);
        eng.module.sanitize_arranger();
        eng.module.modified = true;
        drop(eng);
        self.record_module_undo_labeled(before, "add order");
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
        let before = eng.module.clone();
        eng.module.arranger_remove_slot(idx);
        eng.module.orders.remove(idx);
        eng.module.sanitize_arranger();
        if eng.module.restart_pos as usize >= eng.module.orders.len() {
            eng.module.restart_pos = 0;
        }
        eng.module.modified = true;
        drop(eng);
        self.record_module_undo_labeled(before, "remove order");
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
        let before = eng.module.clone();
        eng.module.orders.swap(idx as usize, ni as usize);
        eng.module.arranger_swap_slots(idx as usize, ni as usize);
        eng.module.modified = true;
        drop(eng);
        self.record_module_undo_labeled(before, "move order");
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
        if next == cur {
            return;
        }
        let before = eng.module.clone();
        eng.module.orders[idx] = next as u16;
        eng.module.sanitize_arranger();
        eng.module.modified = true;
        drop(eng);
        self.record_module_undo_labeled(before, "change order pattern");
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
        let before = eng.module.clone();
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
        self.record_module_undo_labeled(before, "new pattern");
        self.set_status(format!("Created pattern {:02X}", idx));
        self.clamp_all();
    }

    pub fn adjust_song_param(&mut self, what: &str, delta: i32) {
        let undo_label = match what {
            "speed" => "song speed",
            "bpm" => "song BPM",
            "restart" => "restart order",
            "channels" => "channel count",
            "rows" => "pattern rows",
            _ => "song setting",
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let before = eng.module.clone();
        let mut changed = false;
        match what {
            "speed" => {
                let next = (eng.module.speed as i32 + delta).clamp(1, MAX_SPEED as i32) as u16;
                if next != eng.module.speed {
                    eng.module.speed = next;
                    changed = true;
                }
            }
            "bpm" => {
                let next =
                    (eng.module.bpm as i32 + delta).clamp(MIN_BPM as i32, MAX_BPM as i32) as u16;
                if next != eng.module.bpm {
                    eng.module.bpm = next;
                    changed = true;
                }
            }
            "restart" => {
                let last = eng.module.orders.len().saturating_sub(1) as i32;
                let cur = eng.module.restart_pos as i32;
                let next = (cur + delta).clamp(0, last.max(0)) as u16;
                if next != eng.module.restart_pos {
                    eng.module.restart_pos = next;
                    changed = true;
                }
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
                    changed = true;
                }
            }
            "rows" => {
                let pat_idx = self.current_pattern_index(&eng.module);
                let channels = eng.module.channels;
                if let Some(pat) = eng.module.patterns.get_mut(pat_idx) {
                    let new_rows = (pat.rows as i32 + delta).clamp(1, MAX_ROWS as i32) as usize;
                    if new_rows != pat.rows {
                        pat.resize_rows(new_rows, channels);
                        changed = true;
                    }
                }
            }
            _ => {}
        }
        if changed {
            eng.module.modified = true;
        }
        let ch = eng.module.channels;
        let pat_idx = self.current_pattern_index(&eng.module);
        let rows = eng.module.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
        drop(eng);
        if changed {
            self.record_module_undo_labeled(before, undo_label);
        }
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
        let before = eng.module.clone();
        let new = !eng.module.linear();
        eng.module.set_linear(new);
        eng.module.modified = true;
        drop(eng);
        self.record_module_undo_labeled(before, "engine toggle");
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
        self.side_instr_scroll = 0;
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

    pub fn open_audio_monitor(&mut self) {
        self.dialog = Some(Dialog::AudioMonitor);
        self.set_status("Audio monitor: L limiter  Left/Right ceiling  M mstr -5%  R reset");
    }

    // ---- Master FX rack ---------------------------------------------------

    pub fn open_master_fx(&mut self) {
        self.dialog = Some(Dialog::MasterFx);
        self.set_status("Master FX: arrows edit, Space on/off, B bypass");
    }

    pub fn close_master_fx(&mut self) {
        self.dialog = None;
        let fx = self.lock().master_fx();
        self.set_status(format!("Master FX closed ({})", fx.active_summary()));
    }

    /// Apply new rack settings to the live engine (exports copy them from
    /// there through the mixer snapshot).
    pub fn set_master_fx(&mut self, fx: MasterFxSettings) {
        self.lock().set_master_fx(fx);
    }

    fn update_master_fx(&mut self, fx: MasterFxSettings, changed: Option<FxParam>) {
        self.set_master_fx(fx);
        match changed {
            Some(p) => self.master_fx_param_status(&fx, p),
            None => self.set_status(format!("Master FX: {}", fx.active_summary())),
        }
    }

    fn master_fx_param_status(&mut self, fx: &MasterFxSettings, p: FxParam) {
        let bpm = self.lock().bpm;
        let module = p.module();
        let state = if fx.module_on(module) {
            ""
        } else {
            " (module OFF)"
        };
        self.set_status(format!(
            "{} {}: {}{}",
            module.label(),
            p.label(),
            p.display(fx, bpm),
            state
        ));
    }

    pub fn toggle_master_fx_rack(&mut self) {
        let mut fx = self.lock().master_fx();
        fx.enabled = !fx.enabled;
        self.set_master_fx(fx);
        self.set_status(if fx.enabled {
            format!("Master FX rack ON ({})", fx.active_summary())
        } else {
            "Master FX rack BYPASSED - dry output".to_string()
        });
    }

    pub fn toggle_master_fx_module(&mut self, m: FxModule) {
        let mut fx = self.lock().master_fx();
        let on = !fx.module_on(m);
        fx.set_module_on(m, on);
        if on && !fx.enabled {
            // Switching a module on should be audible right away.
            fx.enabled = true;
        }
        self.set_master_fx(fx);
        self.set_status(format!(
            "Master FX {} {}  [{}]",
            m.label(),
            if on { "ON" } else { "OFF" },
            fx.active_summary()
        ));
    }

    pub fn apply_master_fx_preset(&mut self, p: FxPreset) {
        self.set_master_fx(p.settings());
        self.set_status(format!(
            "Master FX preset {}  [{}]",
            p.label(),
            p.settings().active_summary()
        ));
    }

    pub fn adjust_master_fx_param(&mut self, p: FxParam, steps: i32) {
        let mut fx = self.lock().master_fx();
        let (lo, hi) = p.range();
        let next = if p.is_discrete() && p.range() == (0, 1) {
            // Two-state switches toggle with either direction.
            if steps == 0 {
                p.get(&fx)
            } else {
                1 - p.get(&fx)
            }
        } else {
            (p.get(&fx) + steps * p.step()).clamp(lo, hi)
        };
        p.set(&mut fx, next);
        self.update_master_fx(fx, Some(p));
    }

    /// Move the keyboard focus through the rack's parameter rows.
    pub fn step_master_fx_selection(&mut self, delta: i32) {
        let n = FxParam::ALL.len() as i32;
        let idx = (self.master_fx_sel.index() as i32 + delta).rem_euclid(n);
        self.master_fx_sel = FxParam::ALL[idx as usize];
        let fx = self.lock().master_fx();
        self.master_fx_param_status(&fx, self.master_fx_sel);
    }

    pub fn toggle_audio_limiter(&mut self) {
        let enabled = {
            let mut eng = self.lock();
            let next = !eng.limiter_enabled();
            eng.set_limiter_enabled(next);
            next
        };
        self.set_status(if enabled {
            "Limiter ON (transparent lookahead peak limiter)"
        } else {
            "Limiter OFF - output is hard-clamped and clipping is counted"
        });
    }

    pub fn set_audio_limiter_ceiling(&mut self, preset: usize) {
        let ceiling = crate::engine::LIMITER_CEILING_PRESETS
            [preset.min(crate::engine::LIMITER_CEILING_PRESETS.len() - 1)];
        let db = {
            let mut eng = self.lock();
            eng.set_limiter_ceiling(ceiling);
            eng.limiter_ceiling_db()
        };
        self.set_status(format!("Limiter ceiling {:.1} dBFS", db));
    }

    pub fn reset_audio_counters(&mut self) {
        self.lock().reset_audio_counters();
        self.set_status("Audio limiter/clip counters reset");
    }

    pub fn lower_master_five(&mut self) {
        let next = self.lock().master_volume.saturating_sub(5);
        self.set_master_volume(next);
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
        let undo_label = match &action {
            PromptAction::RenameModule => "rename module",
            PromptAction::RenameTracker => "rename author",
            PromptAction::RenameInstrument(_) => "rename instrument",
            PromptAction::RenameSample(..) => "rename sample",
        };
        let __engine_arc = Arc::clone(&self.engine);
        let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
        let before = eng.module.clone();
        let mut changed = false;
        match action {
            PromptAction::RenameModule => {
                let new_name: String = trimmed.chars().take(20).collect();
                if eng.module.name != new_name {
                    eng.module.name = new_name;
                    changed = true;
                }
            }
            PromptAction::RenameTracker => {
                let new_tracker = if trimmed.is_empty() {
                    format!("LoomTrak {}", env!("CARGO_PKG_VERSION"))
                } else {
                    trimmed.chars().take(20).collect()
                };
                if eng.module.tracker != new_tracker {
                    eng.module.tracker = new_tracker;
                    changed = true;
                }
            }
            PromptAction::RenameInstrument(n) => {
                if let Some(ins) = eng.module.instruments.get_mut((n - 1) as usize) {
                    let new_name: String = trimmed.chars().take(22).collect();
                    if ins.name != new_name {
                        ins.name = new_name;
                        changed = true;
                    }
                }
            }
            PromptAction::RenameSample(n, si) => {
                if let Some(ins) = eng.module.instruments.get_mut((n - 1) as usize) {
                    if let Some(s) = ins.samples.get_mut(si) {
                        let new_name: String = trimmed.chars().take(22).collect();
                        if s.name != new_name {
                            s.name = new_name;
                            changed = true;
                        }
                    }
                }
            }
        }
        if changed {
            eng.module.modified = true;
        }
        drop(eng);
        if changed {
            self.record_module_undo_labeled(before, undo_label);
        }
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
        self.sample_preview_active = false;
        self.preview_active = true;
        self.preview_note = Some(note);
        self.midi_preview_owned = false;
    }

    // ---- Action dispatch ----------------------------------------------------

    pub fn execute_action(&mut self, action: Action) {
        match action {
            Action::CrtCycle => self.set_crt(self.crt.cycled()),
            Action::Beat(a) => self.beat_action(a),
            Action::SkinNext => self.set_skin(self.skin.next()),
            Action::SkinPrev => self.set_skin(self.skin.prev()),
            Action::CrtPreset(p) => {
                let mut next = CrtSettings::preset(p);
                if p == CrtPreset::Off {
                    // Keep the tuned values so turning back on restores them.
                    next = CrtSettings {
                        enabled: false,
                        ..self.crt
                    };
                }
                self.set_crt(next);
            }
            Action::CrtAdjust(p, delta) => {
                let v = (self.crt.get(p) as i32 + delta as i32).clamp(0, LEVEL_MAX as i32);
                self.set_crt_param(p, v as u8);
            }
            Action::CrtSet(p, v) => {
                // Clicking the lit top segment again steps down by one.
                let v = if self.crt.enabled && self.crt.get(p) == v {
                    v.saturating_sub(1)
                } else {
                    v
                };
                self.set_crt_param(p, v);
            }
            Action::DeckScopeToggle => {
                self.deck_spectrum = !self.deck_spectrum;
                self.set_status(if self.deck_spectrum {
                    "Deck view: SPECTRUM (click again for the waveform scope)"
                } else {
                    "Deck view: SCOPE waveform (click again for the spectrum)"
                });
            }
            Action::Tab(s) => {
                if s != self.screen && (self.sample_preview_active || self.preview_active) {
                    self.lock().stop_preview();
                    self.sample_preview_active = false;
                    self.preview_active = false;
                    self.preview_note = None;
                    self.midi_preview_owned = false;
                }
                self.screen = s;
                self.num_edit = None;
                self.selected_field = None;
                self.pattern_sel = None;
                self.pattern_drag_active = false;
                self.pattern_drag_moved = false;
                self.map_drag_active = false;
                self.map_drag_moved = false;
                self.map_drag_changed = false;
                self.map_drag_before = None;
                if s == Screen::Jam {
                    self.sync_jam_page_to_focus();
                }
                if s == Screen::Beat {
                    self.beat_sync();
                }
                if s == Screen::Acid {
                    self.acid_enter();
                }
            }
            Action::Acid(a) => self.acid_action(a),
            Action::PlaySong => {
                self.clear_live_record_state();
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
                self.clear_live_record_state();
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
                self.clear_live_record_state();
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
            Action::ToggleRecord => self.toggle_live_record(),
            Action::Undo => {
                self.do_undo();
                self.clamp_all();
            }
            Action::Redo => {
                self.do_redo();
                self.clamp_all();
            }
            Action::ToggleSamplePreview => self.toggle_sample_preview(),
            Action::ToggleEditMode => self.toggle_edit_mode(),
            Action::EditStepDec => self.adjust_edit_step(-1),
            Action::EditStepInc => self.adjust_edit_step(1),
            Action::TogglePatternWrap => self.toggle_pattern_wrap(),
            Action::CycleCopyScope => self.cycle_copy_scope(),
            Action::ToggleChordMode => self.toggle_chord_mode(),
            Action::CycleChordType => self.cycle_chord_type(),
            Action::OpenPatternTools => self.open_pattern_tools(),
            Action::OpenSoundLab => self.open_sound_lab(),
            Action::OpenAudioMonitor => self.open_audio_monitor(),
            Action::AudioToggleLimiter => self.toggle_audio_limiter(),
            Action::AudioSetCeiling(idx) => self.set_audio_limiter_ceiling(idx),
            Action::AudioResetCounters => self.reset_audio_counters(),
            Action::AudioLowerMaster => self.lower_master_five(),
            Action::AudioClose => {
                self.dialog = None;
                self.set_status("Audio monitor closed");
            }
            Action::OpenMasterFx => self.open_master_fx(),
            Action::MasterFxClose => self.close_master_fx(),
            Action::MasterFxToggleRack => self.toggle_master_fx_rack(),
            Action::MasterFxToggleModule(m) => self.toggle_master_fx_module(m),
            Action::MasterFxPreset(p) => self.apply_master_fx_preset(p),
            Action::MasterFxAdjust(p, delta) => {
                self.master_fx_sel = p;
                self.adjust_master_fx_param(p, delta);
            }
            Action::MasterFxSet(p, v) => {
                self.master_fx_sel = p;
                let mut fx = self.lock().master_fx();
                p.set(&mut fx, v);
                self.update_master_fx(fx, Some(p));
            }
            Action::MasterFxSelect(p) => {
                self.master_fx_sel = p;
                let fx = self.lock().master_fx();
                self.master_fx_param_status(&fx, p);
            }
            Action::SoundLabSelectPreset(idx) => self.sound_lab_select_preset(idx),
            Action::SoundLabCategory(idx) => {
                let model = synth::SoundModel::ALL[idx.min(synth::SoundModel::ALL.len() - 1)];
                self.sound_lab_select_preset(synth::first_preset_of(model));
            }
            Action::SoundLabPage(page) => {
                if let Some(Dialog::SoundLab(st)) = self.dialog.as_mut() {
                    st.select_page(page);
                }
            }
            Action::SoundLabStep(param, delta) => self.sound_lab_step(param, delta),
            Action::SoundLabPreview => self.sound_lab_preview(),
            Action::SoundLabReseed => self.sound_lab_reseed(),
            Action::SoundLabAdd => self.sound_lab_apply(false),
            Action::SoundLabReplace => self.sound_lab_apply(true),
            Action::SoundLabCancel => {
                self.sound_lab_stop_preview();
                self.dialog = None;
                self.set_status("Sound Lab closed");
            }
            Action::PatternToolSelect(idx) => self.pattern_tools_select(idx),
            Action::PatternToolStep(param, delta) => self.pattern_tools_step(param, delta),
            Action::PatternToolApply => self.pattern_tools_apply(),
            Action::PatternToolCancel => {
                self.dialog = None;
                self.set_status("Pattern Tools closed");
            }
            Action::Stop => {
                self.lock().stop();
                self.clear_live_record_state();
                self.preview_active = false;
                self.sample_preview_active = false;
                self.preview_note = None;
                self.midi_preview_owned = false;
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
            Action::InstrumentSelect(idx) => {
                let n = (idx.min(MAX_INSTRUMENTS - 1) + 1) as u8;
                self.select_instrument(n);
            }
            Action::OpenContextHelp => self.open_context_help(),
            Action::ContextHelpPrev => self.cycle_context_help(-1),
            Action::ContextHelpNext => self.cycle_context_help(1),
            Action::ContextHelpClose => self.close_context_help(),
            Action::ContextHelpFull => {
                self.context_help = None;
                self.dialog = None;
                self.screen = Screen::Help;
                self.set_status("Manual - press F1 or ? for contextual help on any screen");
            }
            Action::ContextHelpTour => {
                self.context_help = None;
                self.dialog = None;
                self.execute_action(Action::OpenTutorial);
            }
            Action::MixerMasterStep(delta) => {
                let cur = self.lock().master_volume as i32;
                let next = (cur + delta).clamp(0, MAX_MASTER_VOLUME as i32) as u8;
                self.set_master_volume(next);
            }
            Action::MixerMasterReset => self.set_master_volume(DEFAULT_MASTER_VOLUME),
            Action::MixerVolumeReset(ch) => {
                self.set_channel_mix_volume(ch, DEFAULT_CHANNEL_VOLUME);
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
                self.num_edit_undo_pushed = false;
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
                let before = eng.module.clone();
                let mut changed = false;
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    ins.vibrato.kind = (ins.vibrato.kind + 1) & 3;
                    eng.module.modified = true;
                    changed = true;
                }
                drop(eng);
                if changed {
                    self.record_module_undo_labeled(before, "vibrato type");
                }
            }
            Action::SampleSelect(i) => self.select_sample(i),
            Action::SampleImport => {
                self.screen = Screen::Instrument;
                self.open_file_browser(FileMode::ImportSample);
            }
            Action::SampleNew => self.new_blank_sample(),
            Action::SampleDuplicate => self.duplicate_sample(),
            Action::SampleMapAll => self.sample_map_assign_all(),
            Action::NewInstrument => self.new_instrument(),
            Action::DuplicateInstrument => self.duplicate_instrument(),
            Action::MoveSampleNewInstrument => self.move_sample_to_new_instrument(),
            Action::LoadStarterKit => self.request_load_starter_kit(),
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
                let before = eng.module.clone();
                let mut changed = false;
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    if let Some(s) = ins.samples.get_mut(smp_idx) {
                        let len = s.data.len() as u32;
                        let old_type = s.loop_type;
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
                        if s.loop_type != old_type {
                            eng.module.modified = true;
                            changed = true;
                        }
                    }
                }
                drop(eng);
                if changed {
                    self.record_module_undo_labeled(before, "sample loop type");
                }
            }
            Action::SampleBitsCycle => {
                let ins_idx = (self.selected_instrument - 1) as usize;
                let smp_idx = self.selected_sample;
                let __engine_arc = Arc::clone(&self.engine);
                let mut eng = __engine_arc.lock().unwrap_or_else(|p| p.into_inner());
                let before = eng.module.clone();
                let mut changed = false;
                if let Some(ins) = eng.module.instruments.get_mut(ins_idx) {
                    if let Some(s) = ins.samples.get_mut(smp_idx) {
                        s.bits = if s.bits == 8 { 16 } else { 8 };
                        eng.module.modified = true;
                        changed = true;
                    }
                }
                drop(eng);
                if changed {
                    self.record_module_undo_labeled(before, "sample bit depth");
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
            Action::ExportPatternWav => self.open_file_browser(FileMode::ExportPatternWav),
            Action::RescanMidi => {
                self.midi_rescan_requested = true;
                self.set_status("Rescanning MIDI inputs...");
            }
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
            ConfirmAction::LoadStarterKit => self.load_starter_kit(),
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
