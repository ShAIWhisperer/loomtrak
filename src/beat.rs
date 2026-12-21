//! BEAT drum machine: the step grid as a view of ordinary pattern data.
//!
//! Each drum voice is an instrument in the song ("BT Kick", "BT Snare", ...)
//! whose one-shot sample is rendered by [`crate::drumsynth`]. Voices live on
//! eight consecutive pattern channels ("lanes") starting at a base channel;
//! the hats share a lane (a closed hat chokes the open hat) and so do the two
//! toms. A step is a C-4 note of the voice's instrument on the step's row:
//!
//! * normal hit: empty volume column (plays at the sample volume, 44);
//! * accent: volume column `40` (full volume, about +3 dB);
//! * swing: off-beat steps get a note delay `EDx` (x ticks).
//!
//! Nothing here is special to LoomTrak: the result saves as XM, renders to
//! WAV and exports to MOD like any hand-written pattern.

use crate::drumsynth::{
    self, DrumVoice, VoiceKnobs, ACCENT_VOLUME, DRUM_NOTE, LANE_COUNT, NORMAL_VOLUME, VOICE_COUNT,
};
use crate::model::{
    Cell, Instrument, Module, FX_EXTENDED, MAX_CHANNELS, MAX_INSTRUMENTS, NOTE_OFF,
};

/// Steps shown per bar (one grid page).
pub const STEPS_PER_BAR: usize = 16;
/// Longest step, in pattern rows.
pub const MAX_STEP_LEN: usize = 8;
/// Largest swing delay in ticks (also limited to speed - 1).
pub const MAX_SWING: u8 = 15;

/// State of one grid step for one voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum StepState {
    #[default]
    Off,
    On,
    Accent,
}

impl StepState {
    pub fn is_on(self) -> bool {
        self != StepState::Off
    }
}

/// Where and how the grid maps onto a pattern.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GridSpec {
    /// Channel of lane 0 (the kick).
    pub base: usize,
    /// Rows per step (1 = a 16th note at the usual 4 rows per beat).
    pub step_len: usize,
    /// Note delay (ticks) written on off-beat steps.
    pub swing: u8,
    /// Instrument number (1-based, 0 = not created yet) of each voice.
    pub instruments: [u8; VOICE_COUNT],
}

impl GridSpec {
    pub fn channel(&self, voice: DrumVoice) -> usize {
        self.base + voice.lane()
    }

    /// Pattern row of a step on a bar page.
    pub fn row(&self, page: usize, step: usize) -> usize {
        (page * STEPS_PER_BAR + step) * self.step_len.max(1)
    }

    /// Number of bar pages in a pattern of `rows` rows.
    pub fn pages(&self, rows: usize) -> usize {
        rows.div_ceil(STEPS_PER_BAR * self.step_len.max(1)).max(1)
    }

    /// Voice whose instrument number is `ins`.
    pub fn voice_for_instrument(&self, ins: u8) -> Option<DrumVoice> {
        if ins == 0 {
            return None;
        }
        DrumVoice::ALL
            .into_iter()
            .find(|v| self.instruments[v.index()] == ins)
    }
}

/// Swing as a percentage of the 8th-note pair (50% = straight).
pub fn swing_percent(swing: u8, speed: u16) -> u32 {
    let sp = speed.max(1) as u32;
    50 + (swing as u32 * 50 / sp).min(49)
}

/// Largest usable swing for a song speed.
pub fn max_swing(speed: u16) -> u8 {
    (speed.max(1) as u8).saturating_sub(1).min(MAX_SWING)
}

/// Find the instrument (1-based) carrying each voice, by name.
pub fn find_instruments(module: &Module) -> [u8; VOICE_COUNT] {
    let mut out = [0u8; VOICE_COUNT];
    for v in DrumVoice::ALL {
        if let Some(i) = module
            .instruments
            .iter()
            .position(|ins| ins.name.trim() == v.instrument_name())
        {
            out[v.index()] = (i + 1) as u8;
        }
    }
    out
}

/// Knob settings stored in a voice instrument's sample name, if any.
pub fn stored_settings(module: &Module, ins: u8) -> Option<(VoiceKnobs, u8)> {
    let ins = module.instruments.get((ins as usize).checked_sub(1)?)?;
    drumsynth::decode_settings(&ins.samples.first()?.name)
}

/// Create or update the instrument for a voice with a freshly rendered
/// sample. Returns the 1-based instrument number.
pub fn ensure_instrument(
    module: &mut Module,
    voice: DrumVoice,
    knobs: &VoiceKnobs,
    grit: u8,
) -> Result<u8, String> {
    let sample = drumsynth::make_sample(voice, knobs, grit);
    let existing = module
        .instruments
        .iter()
        .position(|ins| ins.name.trim() == voice.instrument_name());
    let idx = match existing {
        Some(i) => i,
        None => module
            .instruments
            .iter()
            .take(MAX_INSTRUMENTS)
            .position(|ins| !ins.has_samples() && ins.name.trim().is_empty())
            .ok_or_else(|| "No free instrument slot for the drum voices".to_string())?,
    };
    let ins = &mut module.instruments[idx];
    if existing.is_none() {
        *ins = Instrument::default();
        ins.name = voice.instrument_name().to_string();
    }
    ins.sample_map = [0; 96];
    ins.samples = vec![sample];
    module.modified = true;
    Ok((idx + 1) as u8)
}

fn lane_is_empty(module: &Module, ch: usize) -> bool {
    if ch >= module.channels {
        return true;
    }
    module
        .patterns
        .iter()
        .all(|p| (0..p.rows).all(|r| p.get(r, ch, module.channels).is_empty()))
}

/// First base channel whose eight lanes are empty in every pattern.
pub fn free_base(module: &Module) -> Option<usize> {
    (0..=MAX_CHANNELS - LANE_COUNT)
        .find(|&b| (b..b + LANE_COUNT).all(|ch| lane_is_empty(module, ch)))
}

/// Base channel implied by existing drum notes in pattern `pat_idx` (or any
/// pattern if that one has none): the most common `channel - lane`.
pub fn detect_base(
    module: &Module,
    pat_idx: usize,
    instruments: &[u8; VOICE_COUNT],
) -> Option<usize> {
    let spec = GridSpec {
        base: 0,
        step_len: 1,
        swing: 0,
        instruments: *instruments,
    };
    let vote = |pats: &mut dyn Iterator<Item = &crate::model::Pattern>| {
        let mut counts = [0usize; MAX_CHANNELS];
        for p in pats {
            for r in 0..p.rows {
                for ch in 0..module.channels {
                    let c = p.get(r, ch, module.channels);
                    if let Some(v) = spec.voice_for_instrument(c.instrument) {
                        if c.note > 0 && c.note < NOTE_OFF && ch >= v.lane() {
                            counts[ch - v.lane()] += 1;
                        }
                    }
                }
            }
        }
        let (best, n) = counts
            .iter()
            .enumerate()
            .max_by_key(|&(i, n)| (*n, std::cmp::Reverse(i)))
            .map(|(i, n)| (i, *n))
            .unwrap_or((0, 0));
        (n > 0).then_some(best)
    };
    if let Some(b) = vote(&mut module.patterns.get(pat_idx).into_iter()) {
        return Some(b);
    }
    vote(&mut module.patterns.iter())
}

/// Grow the song so all eight lanes from `base` exist.
pub fn ensure_channels(module: &mut Module, base: usize) -> Result<(), String> {
    let need = base + LANE_COUNT;
    if need > MAX_CHANNELS {
        return Err(format!(
            "Drum lanes CH {}-{} do not fit in {} channels",
            base + 1,
            need,
            MAX_CHANNELS
        ));
    }
    if need > module.channels {
        let old = module.channels;
        for pat in &mut module.patterns {
            pat.resize_channels(need, old);
        }
        module.channels = need;
        module.arranger_sync();
        module.modified = true;
    }
    Ok(())
}

/// Read one step.
pub fn read_step(
    module: &Module,
    pat_idx: usize,
    spec: &GridSpec,
    voice: DrumVoice,
    row: usize,
) -> StepState {
    let ins = spec.instruments[voice.index()];
    let ch = spec.channel(voice);
    if ins == 0 || ch >= module.channels {
        return StepState::Off;
    }
    let Some(p) = module.patterns.get(pat_idx) else {
        return StepState::Off;
    };
    if row >= p.rows {
        return StepState::Off;
    }
    let c = p.get(row, ch, module.channels);
    if c.instrument != ins || c.note == 0 || c.note >= NOTE_OFF {
        return StepState::Off;
    }
    if (0x10..=0x50).contains(&c.volume) && c.volume - 0x10 > NORMAL_VOLUME {
        StepState::Accent
    } else {
        StepState::On
    }
}

fn is_swing_fx(c: &Cell) -> bool {
    c.effect == FX_EXTENDED && c.param >> 4 == 0xD
}

/// Write one step (lanes must exist; see [`ensure_channels`]). Turning a
/// voice off only clears the cell if it belongs to that voice, so a shared
/// lane keeps its other voice.
pub fn write_step(
    module: &mut Module,
    pat_idx: usize,
    spec: &GridSpec,
    voice: DrumVoice,
    row: usize,
    state: StepState,
) {
    let ins = spec.instruments[voice.index()];
    let ch = spec.channel(voice);
    let channels = module.channels;
    let speed = module.speed;
    let Some(p) = module.patterns.get_mut(pat_idx) else {
        return;
    };
    let Some(cell) = p.get_mut(row, ch, channels) else {
        return;
    };
    match state {
        StepState::Off => {
            if cell.instrument == ins && ins != 0 {
                cell.clear();
            }
        }
        StepState::On | StepState::Accent => {
            if ins == 0 {
                return;
            }
            let keep_fx = cell.has_effect() && !is_swing_fx(cell);
            let (effect, param) = (cell.effect, cell.param);
            *cell = Cell {
                note: DRUM_NOTE,
                instrument: ins,
                volume: if state == StepState::Accent {
                    0x10 + ACCENT_VOLUME
                } else {
                    0
                },
                effect: 0,
                param: 0,
            };
            if keep_fx {
                cell.effect = effect;
                cell.param = param;
            } else {
                set_swing_fx(cell, row, spec, speed);
            }
        }
    }
    module.modified = true;
}

fn set_swing_fx(cell: &mut Cell, row: usize, spec: &GridSpec, speed: u16) {
    let step = row / spec.step_len.max(1);
    let row_on_grid = row % spec.step_len.max(1) == 0;
    let swing = spec.swing.min(max_swing(speed));
    if row_on_grid && step % 2 == 1 && swing > 0 {
        cell.effect = FX_EXTENDED;
        cell.param = 0xD0 | swing;
    } else if is_swing_fx(cell) {
        cell.effect = 0;
        cell.param = 0;
    }
}

/// Re-apply the swing delay to every drum hit in a pattern.
pub fn apply_swing(module: &mut Module, pat_idx: usize, spec: &GridSpec) {
    let channels = module.channels;
    let speed = module.speed;
    let Some(p) = module.patterns.get_mut(pat_idx) else {
        return;
    };
    for lane in 0..LANE_COUNT {
        let ch = spec.base + lane;
        if ch >= channels {
            continue;
        }
        for row in 0..p.rows {
            if let Some(cell) = p.get_mut(row, ch, channels) {
                let ours = spec.voice_for_instrument(cell.instrument).is_some()
                    && cell.note > 0
                    && cell.note < NOTE_OFF;
                if ours && (!cell.has_effect() || is_swing_fx(cell)) {
                    set_swing_fx(cell, row, spec, speed);
                }
            }
        }
    }
    module.modified = true;
}

/// Swing found on the drum lanes of a pattern (first `EDx` on a hit).
pub fn detect_swing(module: &Module, pat_idx: usize, spec: &GridSpec) -> Option<u8> {
    let p = module.patterns.get(pat_idx)?;
    for lane in 0..LANE_COUNT {
        let ch = spec.base + lane;
        if ch >= module.channels {
            continue;
        }
        for row in 0..p.rows {
            let c = p.get(row, ch, module.channels);
            if spec.voice_for_instrument(c.instrument).is_some() && is_swing_fx(&c) {
                return Some(c.param & 0x0F);
            }
        }
    }
    None
}

// ---------------------------------------------------------------------------
// Bars: presets and genre-aware randomization
// ---------------------------------------------------------------------------

/// One bar of steps for every voice.
pub type Bar = [[StepState; STEPS_PER_BAR]; VOICE_COUNT];

/// Musical styles understood by the randomizer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Genre {
    House,
    HipHop,
    Electro,
    Breaks,
}

impl Genre {
    pub const ALL: [Genre; 4] = [Genre::House, Genre::HipHop, Genre::Electro, Genre::Breaks];

    pub fn label(self) -> &'static str {
        match self {
            Genre::House => "HOUSE",
            Genre::HipHop => "HIP HOP",
            Genre::Electro => "ELECTRO",
            Genre::Breaks => "BREAKS",
        }
    }

    /// Suggested swing (ticks at speed 6).
    pub fn swing(self) -> u8 {
        match self {
            Genre::House => 1,
            Genre::HipHop => 2,
            Genre::Electro => 0,
            Genre::Breaks => 1,
        }
    }

    /// Per-voice hit chances per step: `0`-`9` = 0-90%, `F` = always,
    /// `A` = always and accented.
    fn table(self) -> [&'static str; VOICE_COUNT] {
        match self {
            Genre::House => [
                "A000F000A000F000", // kick
                "0000100000001002", // snare
                "0000F0000000F000", // clap
                "4040404040404040", // closed hat
                "00F000F000F000F0", // open hat
                "0000000000000300", // low tom
                "0000000000000030", // high tom
                "0003000200300003", // rim
                "0000000200000002", // cowbell
                "3000000000000000", // cymbal
            ],
            Genre::HipHop => [
                "A00000500F600020",
                "0000A0000002A001",
                "0000300000003000",
                "A0F0A0F0A0F0A0F3",
                "0000000000000002",
                "0000000000000000",
                "0000000000000000",
                "0000000300000300",
                "0000000000000000",
                "2000000000000000",
            ],
            Genre::Electro => [
                "A000000A00F00030",
                "0000A0000000A000",
                "0000F0000000F002",
                "F5F5F5F5F5F5F5F5",
                "0000000000000000",
                "0000000000004000",
                "0000000000000400",
                "0030000000300000",
                "0040004000400000",
                "0000000000000000",
            ],
            Genre::Breaks => [
                "A0F0000000F50000",
                "0000A0060500A005",
                "0000000000000000",
                "F3F3F3F3F3F3F3F3",
                "0000000000000030",
                "0000000000000003",
                "0000000000000030",
                "0000000300000000",
                "0000000000000000",
                "5000000000000000",
            ],
        }
    }
}

/// Small deterministic RNG for randomize (xorshift32).
pub fn next_rand(state: &mut u32) -> u32 {
    let mut x = (*state).max(1);
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    x
}

/// A fresh genre-aware bar from `seed` (changes `seed`).
pub fn randomize(genre: Genre, seed: &mut u32) -> Bar {
    let table = genre.table();
    let mut bar: Bar = [[StepState::Off; STEPS_PER_BAR]; VOICE_COUNT];
    for (v, row) in table.iter().enumerate() {
        for (s, ch) in row.chars().enumerate().take(STEPS_PER_BAR) {
            let r = next_rand(seed) % 100;
            let accent_roll = next_rand(seed) % 100;
            bar[v][s] = match ch {
                'A' => StepState::Accent,
                'F' => {
                    if accent_roll < 15 {
                        StepState::Accent
                    } else {
                        StepState::On
                    }
                }
                d @ '1'..='9' => {
                    let p = (d as u32 - '0' as u32) * 10;
                    if r < p {
                        if accent_roll < 10 {
                            StepState::Accent
                        } else {
                            StepState::On
                        }
                    } else {
                        StepState::Off
                    }
                }
                _ => StepState::Off,
            };
        }
    }
    bar
}

/// A built-in pattern: name, swing and one row string per voice
/// (`x` hit, `X` accent, `.` rest).
pub struct PresetDef {
    pub name: &'static str,
    pub swing: u8,
    pub rows: [&'static str; VOICE_COUNT],
}

pub static PRESETS: [PresetDef; 6] = [
    PresetDef {
        name: "HOUSE",
        swing: 0,
        rows: [
            "X...x...X...x...",
            "................",
            "....x.......x...",
            "x...x...x...x...",
            "..X...X...X...X.",
            "................",
            "................",
            "...x......x.....",
            "................",
            "................",
        ],
    },
    PresetDef {
        name: "DISCO",
        swing: 0,
        rows: [
            "X...x...X...x...",
            "....X.......X...",
            "................",
            "xx.xxx.xxx.xxx.x",
            "..X...X...X...X.",
            "..............x.",
            ".............x..",
            "................",
            "................",
            "X...............",
        ],
    },
    PresetDef {
        name: "BOOM BAP",
        swing: 2,
        rows: [
            "X......x..X.....",
            "....X.......X...",
            "................",
            "x.x.x.x.x.x.x...",
            "..............x.",
            "................",
            "................",
            "...........x....",
            "................",
            "................",
        ],
    },
    PresetDef {
        name: "ELECTRO",
        swing: 0,
        rows: [
            "X......X..X.....",
            "....X.......X...",
            "....X.......X...",
            "xxXxxxXxxxXxxxXx",
            "................",
            ".............x..",
            "..............x.",
            "................",
            "......x.....x...",
            "................",
        ],
    },
    PresetDef {
        name: "BREAKBEAT",
        swing: 1,
        rows: [
            "X.x.......xx....",
            "....X..x.x..X..x",
            "................",
            "x.x.x.x.x.x.x.x.",
            "................",
            "................",
            "................",
            "................",
            "................",
            "x...............",
        ],
    },
    PresetDef {
        name: "TECHNO",
        swing: 0,
        rows: [
            "X...X...X...X...",
            "................",
            "....x.......x...",
            "xx.xxx.xxx.xxx.x",
            "..x...x...x...x.",
            "................",
            "................",
            "...x..x....x..x.",
            "................",
            "................",
        ],
    },
];

/// The bar of a preset.
pub fn preset_bar(idx: usize) -> Bar {
    let def = &PRESETS[idx % PRESETS.len()];
    let mut bar: Bar = [[StepState::Off; STEPS_PER_BAR]; VOICE_COUNT];
    for (v, row) in def.rows.iter().enumerate() {
        for (s, ch) in row.chars().enumerate().take(STEPS_PER_BAR) {
            bar[v][s] = match ch {
                'X' => StepState::Accent,
                'x' => StepState::On,
                _ => StepState::Off,
            };
        }
    }
    bar
}

/// Write a bar onto one page (or every page) of a pattern. Voices are
/// written in row order, so on a shared lane the later voice wins a step
/// (an open hat replaces a closed hat on the same 16th).
pub fn write_bar(
    module: &mut Module,
    pat_idx: usize,
    spec: &GridSpec,
    bar: &Bar,
    page: Option<usize>,
) {
    let rows = module.patterns.get(pat_idx).map(|p| p.rows).unwrap_or(0);
    let pages = spec.pages(rows);
    let range: Vec<usize> = match page {
        Some(p) => vec![p.min(pages - 1)],
        None => (0..pages).collect(),
    };
    for pg in range {
        for v in DrumVoice::ALL {
            for (s, state) in bar[v.index()].iter().enumerate() {
                let row = spec.row(pg, s);
                if row < rows && !state.is_on() {
                    write_step(module, pat_idx, spec, v, row, StepState::Off);
                }
            }
        }
        for v in DrumVoice::ALL {
            for (s, &state) in bar[v.index()].iter().enumerate() {
                let row = spec.row(pg, s);
                if row < rows && state.is_on() {
                    write_step(module, pat_idx, spec, v, row, state);
                }
            }
        }
    }
}

/// Clear every drum hit (optionally of one voice) on a page or all pages,
/// including rows between steps.
pub fn clear(
    module: &mut Module,
    pat_idx: usize,
    spec: &GridSpec,
    voice: Option<DrumVoice>,
    page: Option<usize>,
) {
    let channels = module.channels;
    let Some(p) = module.patterns.get_mut(pat_idx) else {
        return;
    };
    let bar_rows = STEPS_PER_BAR * spec.step_len.max(1);
    let (r0, r1) = match page {
        Some(pg) => (pg * bar_rows, ((pg + 1) * bar_rows).min(p.rows)),
        None => (0, p.rows),
    };
    for v in DrumVoice::ALL {
        if voice.is_some_and(|only| only != v) {
            continue;
        }
        let ins = spec.instruments[v.index()];
        let ch = spec.channel(v);
        if ins == 0 || ch >= channels {
            continue;
        }
        for row in r0..r1 {
            if let Some(c) = p.get_mut(row, ch, channels) {
                if c.instrument == ins {
                    c.clear();
                }
            }
        }
    }
    module.modified = true;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::Module;

    fn setup() -> (Module, GridSpec) {
        let mut m = Module::new(4);
        let base = free_base(&m).unwrap();
        ensure_channels(&mut m, base).unwrap();
        let mut ins = [0u8; VOICE_COUNT];
        for v in DrumVoice::ALL {
            ins[v.index()] = ensure_instrument(&mut m, v, &drumsynth::kit_knobs(0, v), 0).unwrap();
        }
        (
            m,
            GridSpec {
                base,
                step_len: 1,
                swing: 0,
                instruments: ins,
            },
        )
    }

    #[test]
    fn instruments_are_created_once_and_found_by_name() {
        let (mut m, spec) = setup();
        assert_eq!(m.channels, LANE_COUNT);
        assert_eq!(find_instruments(&m), spec.instruments);
        let again = ensure_instrument(&mut m, DrumVoice::Snare, &[1; 6], 3).unwrap();
        assert_eq!(again, spec.instruments[DrumVoice::Snare.index()]);
        assert_eq!(stored_settings(&m, again), Some(([1; 6], 3)));
    }

    #[test]
    fn steps_round_trip_with_accent_swing_and_shared_lanes() {
        let (mut m, mut spec) = setup();
        spec.swing = 2;
        write_step(&mut m, 0, &spec, DrumVoice::Kick, 0, StepState::Accent);
        write_step(&mut m, 0, &spec, DrumVoice::ClosedHat, 1, StepState::On);
        assert_eq!(
            read_step(&m, 0, &spec, DrumVoice::Kick, 0),
            StepState::Accent
        );
        assert_eq!(
            read_step(&m, 0, &spec, DrumVoice::ClosedHat, 1),
            StepState::On
        );
        let c = m.patterns[0].get(1, spec.channel(DrumVoice::ClosedHat), m.channels);
        assert_eq!((c.effect, c.param), (FX_EXTENDED, 0xD2));
        // Open hat on the same lane replaces the closed hat.
        write_step(&mut m, 0, &spec, DrumVoice::OpenHat, 1, StepState::On);
        assert_eq!(
            read_step(&m, 0, &spec, DrumVoice::ClosedHat, 1),
            StepState::Off
        );
        assert_eq!(
            read_step(&m, 0, &spec, DrumVoice::OpenHat, 1),
            StepState::On
        );
        // Clearing the closed hat leaves the open hat alone.
        write_step(&mut m, 0, &spec, DrumVoice::ClosedHat, 1, StepState::Off);
        assert_eq!(
            read_step(&m, 0, &spec, DrumVoice::OpenHat, 1),
            StepState::On
        );
        // Swing off removes the delays.
        spec.swing = 0;
        apply_swing(&mut m, 0, &spec);
        let c = m.patterns[0].get(1, spec.channel(DrumVoice::OpenHat), m.channels);
        assert!(!c.has_effect());
        assert_eq!(detect_swing(&m, 0, &spec), None);
    }

    #[test]
    fn detect_base_follows_existing_notes() {
        let (mut m, mut spec) = setup();
        ensure_channels(&mut m, 4).unwrap();
        spec.base = 4;
        write_step(&mut m, 0, &spec, DrumVoice::Snare, 4, StepState::On);
        assert_eq!(detect_base(&m, 0, &spec.instruments), Some(4));
        assert_eq!(free_base(&m), Some(6));
    }

    #[test]
    fn presets_and_randomize_cover_every_page() {
        let (mut m, spec) = setup();
        for i in 0..PRESETS.len() {
            write_bar(&mut m, 0, &spec, &preset_bar(i), None);
            // 64 rows = 4 bars of 16 steps; kick on step 0 of each bar.
            for pg in 0..4 {
                assert!(read_step(&m, 0, &spec, DrumVoice::Kick, spec.row(pg, 0)).is_on());
            }
        }
        let mut seed = 7;
        for g in Genre::ALL {
            let bar = randomize(g, &mut seed);
            assert!(bar[0][0] == StepState::Accent, "{g:?} anchors the downbeat");
            write_bar(&mut m, 0, &spec, &bar, Some(1));
        }
        clear(&mut m, 0, &spec, None, None);
        assert!(m.patterns[0].cells.iter().all(|c| c.is_empty()));
    }

    #[test]
    fn swing_percent_and_limits() {
        assert_eq!(swing_percent(0, 6), 50);
        assert_eq!(swing_percent(2, 6), 66);
        assert_eq!(max_swing(6), 5);
        assert_eq!(max_swing(1), 0);
        assert_eq!(max_swing(31), 15);
    }
}
