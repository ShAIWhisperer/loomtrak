//! Core tracker data model: modules, patterns, cells, instruments and samples.
//!
//! The representation mirrors the XM file format closely so that loading and
//! saving is lossless for the features FastTracker II supports. All sample data
//! is held as mono `f32` in the range [-1.0, 1.0].

use std::path::PathBuf;

pub const MAX_CHANNELS: usize = 32;
pub const MAX_PATTERNS: usize = 256;
pub const MAX_ORDERS: usize = 256;
pub const MAX_INSTRUMENTS: usize = 128;
pub const MAX_ENVELOPE_POINTS: usize = 12;
pub const MAX_SAMPLES_PER_INSTRUMENT: usize = 16;
pub const DEFAULT_ROWS: usize = 64;
pub const MAX_ROWS: usize = 1024;
pub const MIN_BPM: u16 = 32;
pub const MAX_BPM: u16 = 255;
pub const MAX_SPEED: u16 = 31;

/// XM pattern note value for "note off" / key off.
pub const NOTE_OFF: u8 = 97;
/// Maximum sample length in frames (FT2's 16-bit sample limit).
pub const MAX_SAMPLE_FRAMES: usize = 65535 * 2;

// XM effect numbers (stored in [`Cell::effect`]).
pub const FX_ARPEGGIO: u8 = 0x00;
pub const FX_PORTA_UP: u8 = 0x01;
pub const FX_PORTA_DOWN: u8 = 0x02;
pub const FX_TONE_PORTA: u8 = 0x03;
pub const FX_VIBRATO: u8 = 0x04;
pub const FX_TONE_PORTA_VOL_SLIDE: u8 = 0x05;
pub const FX_VIBRATO_VOL_SLIDE: u8 = 0x06;
pub const FX_TREMOLO: u8 = 0x07;
pub const FX_SET_PANNING: u8 = 0x08;
pub const FX_SAMPLE_OFFSET: u8 = 0x09;
pub const FX_VOLUME_SLIDE: u8 = 0x0A;
pub const FX_POSITION_JUMP: u8 = 0x0B;
pub const FX_SET_VOLUME: u8 = 0x0C;
pub const FX_PATTERN_BREAK: u8 = 0x0D;
pub const FX_EXTENDED: u8 = 0x0E;
pub const FX_SET_SPEED: u8 = 0x0F;
pub const FX_SET_GLOBAL_VOLUME: u8 = 0x10;
pub const FX_GLOBAL_VOLUME_SLIDE: u8 = 0x11;
pub const FX_KEY_OFF: u8 = 0x14;
pub const FX_SET_ENVELOPE_POS: u8 = 0x15;
pub const FX_PANNING_SLIDE: u8 = 0x19;
pub const FX_MULTI_RETRIG: u8 = 0x1B;
pub const FX_TREMOR: u8 = 0x1D;
pub const FX_EXTRA_FINE_PORTA: u8 = 0x21;
/// `Nxx`: set a live synth's ENV MOD (unused letter in FT2; samples ignore it).
pub const FX_SYNTH_ENV_MOD: u8 = 0x17;
/// `Oxx`: set a live synth's filter CUTOFF ("open").
pub const FX_SYNTH_CUTOFF: u8 = 0x18;
/// `Qxx`: set a live synth's RESONANCE.
pub const FX_SYNTH_RESONANCE: u8 = 0x1A;
/// `Sxy`: set another live synth control (x selects, y is the value).
pub const FX_SYNTH_PARAM: u8 = 0x1C;

/// The effect letter FT2 shows for an XM effect number.
pub fn effect_to_char(effect: u8) -> char {
    match effect {
        0..=9 => (b'0' + effect) as char,
        0x0A => 'A',
        0x0B => 'B',
        0x0C => 'C',
        0x0D => 'D',
        0x0E => 'E',
        0x0F => 'F',
        0x10 => 'G',
        0x11 => 'H',
        0x12 => 'I',
        0x13 => 'J',
        0x14 => 'K',
        0x15 => 'L',
        0x16 => 'M',
        0x17 => 'N',
        0x18 => 'O',
        0x19 => 'P',
        0x1A => 'Q',
        0x1B => 'R',
        0x1C => 'S',
        0x1D => 'T',
        0x1E => 'U',
        0x1F => 'V',
        0x20 => 'W',
        0x21 => 'X',
        _ => '?',
    }
}

/// Parse the letter shown in the pattern effect column.
///
/// Note that FT2's XM effect numbers are not a plain hex run: I/J/M/N/O/Q/S/U/V/W
/// are unused in XM files, while K/L/P/R/T/X are the commands at 0x14/15/19/1B/1D/21.
/// LoomTrak uses N/O/Q/S to automate live synth instruments (ACID-1).
pub fn effect_from_char(c: char) -> Option<u8> {
    let c = c.to_ascii_uppercase();
    match c {
        '0'..='9' => Some(c as u8 - b'0'),
        'A' => Some(0x0A),
        'B' => Some(0x0B),
        'C' => Some(0x0C),
        'D' => Some(0x0D),
        'E' => Some(0x0E),
        'F' => Some(0x0F),
        'G' => Some(0x10),
        'H' => Some(0x11),
        'K' => Some(0x14),
        'L' => Some(0x15),
        'N' => Some(FX_SYNTH_ENV_MOD),
        'O' => Some(FX_SYNTH_CUTOFF),
        'P' => Some(0x19),
        'Q' => Some(FX_SYNTH_RESONANCE),
        'R' => Some(0x1B),
        'S' => Some(FX_SYNTH_PARAM),
        'T' => Some(0x1D),
        'X' => Some(0x21),
        _ => None,
    }
}

/// Render a pattern note byte (`0` = empty, `1..=96` = C-0..B-7, `97` = off).
pub fn note_to_string(note: u8) -> String {
    match note {
        0 => "...".to_string(),
        NOTE_OFF => "OFF".to_string(),
        1..=96 => {
            let n = note - 1;
            let names = ['C', 'C', 'D', 'D', 'E', 'F', 'F', 'G', 'G', 'A', 'A', 'B'];
            let sharps = [
                false, true, false, true, false, false, true, false, true, false, true, false,
            ];
            let semi = (n % 12) as usize;
            let octave = n / 12;
            if sharps[semi] {
                format!("{}-{}", names[semi], octave).replace('-', "#")
            } else {
                format!("{}-{}", names[semi], octave)
            }
        }
        _ => "???".to_string(),
    }
}

/// Text label for the note column, always exactly three characters.
pub fn note_label(note: u8) -> [char; 3] {
    let s = note_to_string(note);
    let mut out = [' '; 3];
    for (i, c) in s.chars().take(3).enumerate() {
        out[i] = c;
    }
    out
}

/// Convert an internal XM note (0 = C-0 ... 95 = B-7) to its MIDI-style and
/// frequency information; returns the semitone index relative to C-4 (=0).
pub fn note_semitone_offset(note: u8) -> i32 {
    if note == 0 || note > 96 {
        0
    } else {
        note as i32 - 1 - 48
    }
}

/// A single pattern cell. Uses the XM field encodings directly.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Cell {
    /// 0 = empty, 1..=96 = C-0..B-7, 97 = key off.
    pub note: u8,
    /// 0 = empty, 1..=128 = instrument number.
    pub instrument: u8,
    /// XM volume-column byte (0x10..=0x50 set volume, 0x60.. groups, 0 = empty).
    pub volume: u8,
    /// XM effect number (0..=0x21). 0 with param 0 means no effect.
    pub effect: u8,
    /// Effect parameter byte.
    pub param: u8,
}

impl Cell {
    pub fn is_empty(&self) -> bool {
        self.note == 0
            && self.instrument == 0
            && self.volume == 0
            && self.effect == 0
            && self.param == 0
    }

    pub fn clear(&mut self) {
        *self = Cell::default();
    }

    pub fn has_effect(&self) -> bool {
        self.effect != 0 || self.param != 0
    }

    /// Decoded text for the volume column (always 2 characters).
    ///
    /// * `0x10..=0x50` -> two hex digits of the physical volume (00..40)
    /// * `0x60..` groups -> command letter + hex nibble (e.g. `D1`, `P8`)
    pub fn volume_label(&self) -> [char; 2] {
        let v = self.volume;
        match v {
            0 => ['.', '.'],
            0x10..=0x50 => {
                let vol = v - 0x10;
                [hex_digit(vol >> 4), hex_digit(vol & 0xF)]
            }
            0x60..=0x6F => ['D', hex_digit(v & 0xF)],
            0x70..=0x7F => ['U', hex_digit(v & 0xF)],
            0x80..=0x8F => ['F', hex_digit(v & 0xF)],
            0x90..=0x9F => ['G', hex_digit(v & 0xF)],
            0xA0..=0xAF => ['S', hex_digit(v & 0xF)],
            0xB0..=0xBF => ['W', hex_digit(v & 0xF)],
            0xC0..=0xCF => ['P', hex_digit(v & 0xF)],
            0xD0..=0xDF => ['L', hex_digit(v & 0xF)],
            0xE0..=0xEF => ['R', hex_digit(v & 0xF)],
            0xF0..=0xFF => ['T', hex_digit(v & 0xF)],
            _ => ['?', '?'],
        }
    }

    /// Text for effect + parameter: effect letter followed by two hex digits.
    pub fn effect_label(&self) -> [char; 3] {
        if !self.has_effect() {
            [' ', '.', '.']
        } else {
            [
                effect_to_char(self.effect),
                hex_digit(self.param >> 4),
                hex_digit(self.param & 0xF),
            ]
        }
    }

    /// Instrument text: two hex digits, or `..` when empty.
    pub fn instrument_label(&self) -> [char; 2] {
        if self.instrument == 0 {
            ['.', '.']
        } else if self.instrument <= 0x7F {
            [
                hex_digit(self.instrument >> 4),
                hex_digit(self.instrument & 0xF),
            ]
        } else {
            ['8', '0']
        }
    }

    /// Volume-column command letter (upper case) for editing.
    pub fn volume_command(&self) -> Option<char> {
        match self.volume {
            0x10..=0x50 => Some('V'),
            0x60..=0x6F => Some('D'),
            0x70..=0x7F => Some('U'),
            0x80..=0x8F => Some('F'),
            0x90..=0x9F => Some('G'),
            0xA0..=0xAF => Some('S'),
            0xB0..=0xBF => Some('W'),
            0xC0..=0xCF => Some('P'),
            0xD0..=0xDF => Some('L'),
            0xE0..=0xEF => Some('R'),
            0xF0..=0xFF => Some('T'),
            _ => None,
        }
    }
}

pub fn hex_digit(v: u8) -> char {
    const DIGITS: &[u8; 16] = b"0123456789ABCDEF";
    DIGITS[(v & 0xF) as usize] as char
}

pub fn parse_hex_digit(c: char) -> Option<u8> {
    match c {
        '0'..='9' => Some(c as u8 - b'0'),
        'a'..='f' => Some(c as u8 - b'a' + 10),
        'A'..='F' => Some(c as u8 - b'A' + 10),
        _ => None,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum LoopType {
    #[default]
    None,
    Forward,
    PingPong,
}

impl LoopType {
    pub fn label(&self) -> &'static str {
        match self {
            LoopType::None => "OFF",
            LoopType::Forward => "FWD",
            LoopType::PingPong => "PING",
        }
    }
}

#[derive(Clone, Debug)]
pub struct Sample {
    pub name: String,
    /// Mono PCM in [-1.0, 1.0].
    pub data: Vec<f32>,
    /// Default volume 0..=64.
    pub volume: u8,
    /// Finetune -128..=127 (16 units = 1/8 semitone).
    pub finetune: i8,
    /// Panning 0..=255 (128 = center).
    pub panning: u8,
    /// Relative note in semitones.
    pub rel_note: i8,
    /// Loop start in frames.
    pub loop_start: u32,
    /// Loop length in frames.
    pub loop_length: u32,
    pub loop_type: LoopType,
    /// Preferred storage bit depth when saving XM (8 or 16).
    pub bits: u8,
}

impl Default for Sample {
    fn default() -> Self {
        Sample {
            name: String::new(),
            data: Vec::new(),
            volume: 64,
            finetune: 0,
            panning: 128,
            rel_note: 0,
            loop_start: 0,
            loop_length: 0,
            loop_type: LoopType::None,
            bits: 16,
        }
    }
}

impl Sample {
    pub fn is_empty(&self) -> bool {
        self.data.is_empty()
    }

    pub fn frames(&self) -> usize {
        self.data.len()
    }

    /// Loop end in frames (clamped).
    pub fn loop_end(&self) -> usize {
        let start = self.loop_start as usize;
        let len = self.loop_length as usize;
        match self.loop_type {
            LoopType::None => 0,
            _ => start.saturating_add(len).min(self.data.len()),
        }
    }

    /// True when loop parameters describe a usable loop.
    pub fn has_valid_loop(&self) -> bool {
        self.loop_type != LoopType::None
            && self.loop_length >= 2
            && (self.loop_start as usize) < self.data.len()
            && (self.loop_start as usize + self.loop_length as usize) <= self.data.len()
    }

    /// Default panning as a normalized 0..1 value.
    pub fn pan_norm(&self) -> f32 {
        self.panning as f32 / 255.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvelopeFlag {
    On = 1,
    Sustain = 2,
    Loop = 4,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Envelope {
    /// Up to 12 points: (tick, value). Values are 0..=64.
    pub points: Vec<(u16, u16)>,
    pub sustain: u8,
    pub loop_start: u8,
    pub loop_end: u8,
    pub flags: u8,
}

impl Default for Envelope {
    fn default() -> Self {
        Envelope {
            points: Vec::new(),
            sustain: 0,
            loop_start: 0,
            loop_end: 0,
            flags: 0,
        }
    }
}

impl Envelope {
    pub fn enabled(&self) -> bool {
        self.flags & EnvelopeFlag::On as u8 != 0 && !self.points.is_empty()
    }

    pub fn sustain_enabled(&self) -> bool {
        self.enabled() && self.flags & EnvelopeFlag::Sustain as u8 != 0
    }

    pub fn loop_enabled(&self) -> bool {
        self.enabled() && self.flags & EnvelopeFlag::Loop as u8 != 0
    }

    pub fn point_count(&self) -> usize {
        self.points.len().min(MAX_ENVELOPE_POINTS)
    }

    /// Ensure an envelope is always in a valid, editable state for the UI.
    pub fn normalized(&self) -> Envelope {
        let mut e = self.clone();
        e.points.truncate(MAX_ENVELOPE_POINTS);
        if e.points.is_empty() {
            e.points = vec![(0, 64), (63, 48)];
        }
        let last = e.points.len() as u8 - 1;
        e.sustain = e.sustain.min(last);
        e.loop_start = e.loop_start.min(last);
        e.loop_end = e.loop_end.min(last);
        if e.loop_end < e.loop_start {
            e.loop_end = e.loop_start;
        }
        e
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Vibrato {
    /// 0 = sine, 1 = square, 2 = ramp up, 3 = ramp down.
    pub kind: u8,
    pub sweep: u8,
    pub depth: u8,
    pub rate: u8,
}

impl Default for Vibrato {
    fn default() -> Self {
        Vibrato {
            kind: 0,
            sweep: 0,
            depth: 0,
            rate: 0,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Instrument {
    pub name: String,
    /// Note-to-sample map for 96 notes; values are 0-based indices into `samples`.
    pub sample_map: [u8; 96],
    pub samples: Vec<Sample>,
    pub vol_env: Envelope,
    pub pan_env: Envelope,
    pub vibrato: Vibrato,
    /// Volume fadeout after key-off (0..=4095 in XM, 0..=32768 internal).
    pub fadeout: u16,
    /// Live synth engine; when set the instrument plays this voice instead
    /// of its samples (see [`crate::livesynth`]).
    pub synth: Option<crate::livesynth::SynthPatch>,
}

impl Default for Instrument {
    fn default() -> Self {
        Instrument {
            name: String::new(),
            sample_map: [0; 96],
            samples: Vec::new(),
            vol_env: Envelope::default(),
            pan_env: Envelope::default(),
            vibrato: Vibrato::default(),
            fadeout: 0,
            synth: None,
        }
    }
}

impl Instrument {
    pub fn is_empty(&self) -> bool {
        self.synth.is_none() && self.samples.iter().all(|s| s.is_empty())
    }

    /// True for live synth instruments.
    pub fn is_synth(&self) -> bool {
        self.synth.is_some()
    }

    pub fn has_samples(&self) -> bool {
        !self.samples.is_empty() && self.samples.iter().any(|s| !s.is_empty())
    }

    /// Sample index selected for a given XM note byte (1..=96).
    pub fn sample_for_note(&self, note: u8) -> Option<usize> {
        if note == 0 || note > 96 || self.samples.is_empty() {
            return None;
        }
        let idx = self.sample_map[(note - 1) as usize] as usize;
        if idx < self.samples.len() {
            Some(idx)
        } else {
            None
        }
    }

    /// Add a sample and return its index; up to 16 samples per instrument.
    pub fn add_sample(&mut self, sample: Sample) -> Option<usize> {
        if self.samples.len() >= MAX_SAMPLES_PER_INSTRUMENT {
            return None;
        }
        self.samples.push(sample);
        Some(self.samples.len() - 1)
    }

    /// Remap any notes pointing at `idx` to sample 0 after removal.
    pub fn remove_sample(&mut self, idx: usize) {
        if idx >= self.samples.len() {
            return;
        }
        self.samples.remove(idx);
        for v in self.sample_map.iter_mut() {
            if *v as usize == idx {
                *v = 0;
            } else if *v as usize > idx {
                *v -= 1;
            }
        }
        if self.samples.is_empty() {
            self.sample_map = [0; 96];
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pattern {
    pub rows: usize,
    /// Flattened row-major cells for `channels` channels. Length is rows * channels.
    pub cells: Vec<Cell>,
}

impl Pattern {
    pub fn new(rows: usize, channels: usize) -> Self {
        let rows = rows.clamp(1, MAX_ROWS);
        let channels = channels.clamp(1, MAX_CHANNELS);
        Pattern {
            rows,
            cells: vec![Cell::default(); rows * channels],
        }
    }

    pub fn get(&self, row: usize, channel: usize, channels: usize) -> Cell {
        if row >= self.rows || channel >= channels {
            return Cell::default();
        }
        self.cells
            .get(row * channels + channel)
            .copied()
            .unwrap_or_default()
    }

    pub fn set(&mut self, row: usize, channel: usize, channels: usize, cell: Cell) {
        if row < self.rows && channel < channels {
            let idx = row * channels + channel;
            if idx < self.cells.len() {
                self.cells[idx] = cell;
            }
        }
    }

    pub fn get_mut(&mut self, row: usize, channel: usize, channels: usize) -> Option<&mut Cell> {
        if row < self.rows && channel < channels {
            let idx = row * channels + channel;
            if idx < self.cells.len() {
                return Some(&mut self.cells[idx]);
            }
        }
        None
    }

    /// Change the row count, preserving existing cell content.
    pub fn resize_rows(&mut self, new_rows: usize, channels: usize) {
        let new_rows = new_rows.clamp(1, MAX_ROWS);
        let channels = channels.clamp(1, MAX_CHANNELS);
        let old_rows = self.rows;
        let mut cells = vec![Cell::default(); new_rows * channels];
        let copy_rows = old_rows.min(new_rows);
        for r in 0..copy_rows {
            for c in 0..channels {
                let src = r * channels + c;
                if src < self.cells.len() {
                    cells[src] = self.cells[src];
                }
            }
        }
        self.rows = new_rows;
        self.cells = cells;
    }

    /// Resize the channel count, preserving cell data by row/channel index.
    pub fn resize_channels(&mut self, new_channels: usize, old_channels: usize) {
        let new_channels = new_channels.clamp(1, MAX_CHANNELS);
        let mut cells = vec![Cell::default(); self.rows * new_channels];
        for r in 0..self.rows {
            for c in 0..new_channels.min(old_channels) {
                let src = r * old_channels + c;
                if src < self.cells.len() {
                    cells[r * new_channels + c] = self.cells[src];
                }
            }
        }
        self.cells = cells;
    }
}

/// Per-channel source of a slot lane in the Song Arranger.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneRef {
    /// Use the slot's primary pattern (`orders[slot]`) for this channel.
    Primary,
    /// Silence this channel in this slot (play an empty lane).
    Off,
    /// Borrow this channel column from another source pattern.
    Pattern(u16),
}

/// Non-destructive Song Arranger matrix layered over the classic order list.
/// Slots correspond 1:1 to orders; each slot has one lane per channel. The
/// primary pattern (orders[slot]) remains editable in the Pattern screen and
/// lanes can override individual channels from other source patterns or mute
/// them with `Off`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Arranger {
    pub slots: Vec<Vec<LaneRef>>,
}

impl Arranger {
    pub fn identity(slot_count: usize, channels: usize) -> Self {
        let channels = channels.max(1);
        Arranger {
            slots: vec![vec![LaneRef::Primary; channels]; slot_count],
        }
    }

    /// Resize the matrix to the current order/channel counts, padding with
    /// Primary lanes and truncating removed slots/channels.
    pub fn sync(&mut self, slot_count: usize, channels: usize) {
        let channels = channels.max(1);
        self.slots
            .resize_with(slot_count, || vec![LaneRef::Primary; channels]);
        for lanes in &mut self.slots {
            lanes.resize(channels, LaneRef::Primary);
        }
    }
}

#[derive(Clone, Debug)]
pub struct Module {
    pub name: String,
    pub tracker: String,
    pub version: u16,
    /// Song order list (values index into `patterns`).
    pub orders: Vec<u16>,
    pub restart_pos: u16,
    pub channels: usize,
    pub patterns: Vec<Pattern>,
    /// Fixed 128 instrument slots (FT2's instrument range).
    pub instruments: Vec<Instrument>,
    /// Bit 0 = linear frequency table.
    pub flags: u16,
    /// Initial ticks per row (1..=31).
    pub speed: u16,
    /// Initial beats per minute (32..=255).
    pub bpm: u16,
    /// Optional Song Arranger lanes. `None` is the classic XM/MOD identity
    /// layout (every channel uses its order's pattern).
    pub arranger: Option<Arranger>,
    pub path: Option<PathBuf>,
    pub modified: bool,
}

impl Default for Module {
    fn default() -> Self {
        Module::new(4)
    }
}

impl Module {
    pub fn new(channels: usize) -> Self {
        let channels = channels.clamp(2, MAX_CHANNELS);
        let mut instruments = Vec::with_capacity(MAX_INSTRUMENTS);
        for _ in 0..MAX_INSTRUMENTS {
            instruments.push(Instrument::default());
        }
        Module {
            name: String::new(),
            tracker: format!("LoomTrak {}", env!("CARGO_PKG_VERSION")),
            version: 0x0104,
            orders: vec![0],
            restart_pos: 0,
            channels,
            patterns: vec![Pattern::new(DEFAULT_ROWS, channels)],
            instruments,
            flags: 1,
            speed: 6,
            bpm: 125,
            arranger: None,
            path: None,
            modified: false,
        }
    }

    pub fn linear(&self) -> bool {
        self.flags & 1 != 0
    }

    pub fn set_linear(&mut self, linear: bool) {
        if linear {
            self.flags |= 1;
        } else {
            self.flags &= !1;
        }
    }

    pub fn song_length(&self) -> usize {
        self.orders.len().max(1)
    }

    pub fn pattern_at(&self, idx: usize) -> Option<&Pattern> {
        self.patterns.get(idx)
    }

    pub fn pattern_at_mut(&mut self, idx: usize) -> Option<&mut Pattern> {
        self.patterns.get_mut(idx)
    }

    /// Current pattern number played at an order position.
    pub fn pattern_for_order(&self, order: usize) -> usize {
        self.orders
            .get(order)
            .copied()
            .unwrap_or(0)
            .min(self.patterns.len().saturating_sub(1) as u16) as usize
    }

    /// Get a cell at an absolute order position.
    pub fn cell_at_order(&self, order: usize, row: usize, channel: usize) -> Cell {
        let p = self.pattern_for_order(order);
        self.pattern_at(p)
            .map(|pat| pat.get(row, channel, self.channels))
            .unwrap_or_default()
    }

    /// Lane source for a slot/channel. Missing or identity entries report
    /// `Primary`.
    pub fn lane_ref(&self, slot: usize, channel: usize) -> LaneRef {
        let Some(arr) = self.arranger.as_ref() else {
            return LaneRef::Primary;
        };
        let Some(lane) = arr.slots.get(slot).and_then(|l| l.get(channel)).copied() else {
            return LaneRef::Primary;
        };
        match lane {
            LaneRef::Pattern(p) => {
                if (p as usize) < self.patterns.len() && p as usize != self.pattern_for_order(slot)
                {
                    LaneRef::Pattern(p)
                } else {
                    LaneRef::Primary
                }
            }
            other => other,
        }
    }

    /// Set a slot/channel lane and canonicalize: a reference to the slot's
    /// primary pattern becomes `Primary`, and an identity matrix drops back to
    /// `None` so normal songs stay XM-native. Returns true when effective state
    /// changed.
    pub fn set_lane_ref(&mut self, slot: usize, channel: usize, lane: LaneRef) -> bool {
        if slot >= self.orders.len() || channel >= self.channels {
            return false;
        }
        let primary = self.pattern_for_order(slot);
        let lane = match lane {
            LaneRef::Pattern(p) if (p as usize) >= self.patterns.len() || p as usize == primary => {
                LaneRef::Primary
            }
            other => other,
        };
        if self.lane_ref(slot, channel) == lane {
            return false;
        }
        let slots = self.orders.len();
        let channels = self.channels;
        let arr = self
            .arranger
            .get_or_insert_with(|| Arranger::identity(slots, channels));
        arr.sync(slots, channels);
        arr.slots[slot][channel] = lane;
        let any_override = arr
            .slots
            .iter()
            .flatten()
            .any(|l| !matches!(l, LaneRef::Primary));
        if !any_override {
            self.arranger = None;
        }
        true
    }

    pub fn arranger_override_count(&self) -> usize {
        let Some(arr) = self.arranger.as_ref() else {
            return 0;
        };
        let mut count = 0;
        for slot in 0..self.orders.len().min(arr.slots.len()) {
            for ch in 0..self.channels {
                if self.lane_ref(slot, ch) != LaneRef::Primary {
                    count += 1;
                }
            }
        }
        count
    }

    pub fn slot_has_overrides(&self, slot: usize) -> bool {
        (0..self.channels).any(|ch| self.lane_ref(slot, ch) != LaneRef::Primary)
    }

    pub fn has_arranger_overrides(&self) -> bool {
        self.arranger_override_count() > 0
    }

    /// Count non-empty cells in a slot after applying lane overrides (used by
    /// Jam cards and summaries).
    pub fn slot_event_count(&self, slot: usize) -> usize {
        if !self.slot_has_overrides(slot) {
            let pat = self.pattern_for_order(slot);
            return self
                .pattern_at(pat)
                .map(|p| p.cells.iter().filter(|c| !c.is_empty()).count())
                .unwrap_or(0);
        }
        let rows = self
            .pattern_at(self.pattern_for_order(slot))
            .map(|p| p.rows)
            .unwrap_or(0);
        let mut count = 0;
        for ch in 0..self.channels {
            for row in 0..rows {
                if !self.arranger_cell(slot, ch, row).is_empty() {
                    count += 1;
                }
            }
        }
        count
    }

    /// Resolve the pattern cell that plays for a slot/channel/row, honoring
    /// lane overrides. Slot length always follows the slot's primary pattern;
    /// shorter source lanes read as empty rows and longer ones are clipped.
    pub fn arranger_cell(&self, slot: usize, channel: usize, row: usize) -> Cell {
        match self.lane_ref(slot, channel) {
            LaneRef::Primary => self.cell_at_order(slot, row, channel),
            LaneRef::Off => Cell::default(),
            LaneRef::Pattern(p) => self
                .pattern_at(p as usize)
                .map(|pat| pat.get(row, channel, self.channels))
                .unwrap_or_default(),
        }
    }

    /// Keep arranger slot/lane dimensions matched to orders and channels.
    /// Does not canonicalize identity state; call `sanitize_arranger` for that.
    pub fn arranger_sync(&mut self) {
        if let Some(arr) = self.arranger.as_mut() {
            arr.sync(self.orders.len(), self.channels);
        }
    }

    /// Insert an arranger slot alongside an order edit. When `copy_from` is
    /// Some, that slot's lanes are duplicated; otherwise the new slot starts
    /// as Primary lanes. Does nothing if the module has no arranger yet.
    pub fn arranger_insert_slot(&mut self, insert_at: usize, copy_from: Option<usize>) {
        let slots = self.orders.len();
        let channels = self.channels;
        let Some(arr) = self.arranger.as_mut() else {
            return;
        };
        arr.sync(slots, channels);
        let lanes = copy_from
            .and_then(|i| arr.slots.get(i).cloned())
            .unwrap_or_else(|| vec![LaneRef::Primary; channels]);
        let at = insert_at.min(arr.slots.len());
        arr.slots.insert(at, lanes);
    }

    pub fn arranger_remove_slot(&mut self, idx: usize) {
        if let Some(arr) = self.arranger.as_mut() {
            if idx < arr.slots.len() {
                arr.slots.remove(idx);
            }
        }
    }

    pub fn arranger_swap_slots(&mut self, a: usize, b: usize) {
        if let Some(arr) = self.arranger.as_mut() {
            if a < arr.slots.len() && b < arr.slots.len() {
                arr.slots.swap(a, b);
            }
        }
    }

    /// Drop invalid/non-effective lanes and remove the arranger layer entirely
    /// when every lane is Primary.
    pub fn sanitize_arranger(&mut self) {
        let Some(mut arr) = self.arranger.take() else {
            return;
        };
        arr.sync(self.orders.len(), self.channels);
        let mut any = false;
        for slot in 0..arr.slots.len() {
            let primary = self.pattern_for_order(slot);
            for ch in 0..self.channels {
                let lane = arr.slots[slot][ch];
                let norm = match lane {
                    LaneRef::Pattern(p)
                        if (p as usize) >= self.patterns.len() || p as usize == primary =>
                    {
                        LaneRef::Primary
                    }
                    other => {
                        if matches!(other, LaneRef::Pattern(_) | LaneRef::Off) {
                            any = true;
                        }
                        other
                    }
                };
                arr.slots[slot][ch] = norm;
            }
        }
        if any {
            self.arranger = Some(arr);
        }
    }

    /// Produce a standard XM/MOD-compatible module by materializing each
    /// arranger slot into a full pattern and remapping orders. Source patterns
    /// are kept; identical resolved slots dedupe against existing patterns and
    /// each other. Fails with a clear message when the 256-pattern limit would
    /// be exceeded.
    pub fn flatten_arrangement(&self) -> std::result::Result<Module, String> {
        if self.arranger.is_none() || !self.has_arranger_overrides() {
            let mut out = self.clone();
            out.arranger = None;
            return Ok(out);
        }
        let mut out = self.clone();
        out.arranger = None;
        let mut patterns = self.patterns.clone();
        let mut orders: Vec<u16> = Vec::with_capacity(self.orders.len());
        for slot in 0..self.orders.len() {
            let primary = self.pattern_for_order(slot);
            if !self.slot_has_overrides(slot) {
                orders.push(primary as u16);
                continue;
            }
            let rows = self
                .pattern_at(primary)
                .map(|p| p.rows)
                .unwrap_or(DEFAULT_ROWS);
            let channels = self.channels.max(1);
            let mut resolved = Pattern::new(rows, channels);
            for ch in 0..channels {
                for row in 0..rows {
                    resolved.set(row, ch, channels, self.arranger_cell(slot, ch, row));
                }
            }
            if let Some(idx) = patterns
                .iter()
                .position(|p| p.rows == resolved.rows && p.cells == resolved.cells)
            {
                orders.push(idx as u16);
            } else {
                if patterns.len() >= MAX_PATTERNS {
                    return Err(format!(
                        "Arranger flattening needs more than {} patterns; remove overrides or save a .loomtrak project",
                        MAX_PATTERNS
                    ));
                }
                let idx = patterns.len();
                patterns.push(resolved);
                orders.push(idx as u16);
            }
        }
        out.patterns = patterns;
        out.orders = orders;
        out.sanitize();
        Ok(out)
    }

    /// Number of patterns that are non-empty or referenced.
    pub fn used_patterns(&self) -> usize {
        self.patterns.len()
    }

    pub fn instrument(&self, number: u8) -> Option<&Instrument> {
        if number == 0 {
            return None;
        }
        self.instruments.get((number - 1) as usize)
    }

    pub fn instrument_mut(&mut self, number: u8) -> Option<&mut Instrument> {
        if number == 0 {
            return None;
        }
        self.instruments.get_mut((number - 1) as usize)
    }

    /// Highest non-empty instrument slot (0-based index).
    pub fn highest_instrument_index(&self) -> Option<usize> {
        self.instruments
            .iter()
            .rposition(|i| !i.is_empty() || !i.name.is_empty())
    }

    /// Highest instrument referenced by any cell of any pattern (0-based).
    pub fn highest_used_instrument_in_patterns(&self) -> Option<usize> {
        let mut highest: Option<usize> = None;
        for pattern in &self.patterns {
            for cell in &pattern.cells {
                if cell.instrument > 0 {
                    let idx = (cell.instrument - 1) as usize;
                    if idx < MAX_INSTRUMENTS {
                        highest = Some(highest.map_or(idx, |h| h.max(idx)));
                    }
                }
            }
        }
        highest
    }

    /// Highest pattern index referenced by the order list.
    pub fn highest_order_pattern(&self) -> usize {
        self.orders.iter().copied().max().unwrap_or(0) as usize
    }

    /// Approximate song duration in seconds at the initial tempo (for display).
    pub fn rough_duration_secs(&self) -> f32 {
        let ticks_per_row = self.speed.max(1) as f32;
        let bpm = self.bpm.clamp(MIN_BPM, MAX_BPM) as f32;
        let sec_per_tick = 2.5 / bpm;
        let mut total_ticks = 0.0f32;
        for &p in &self.orders {
            let rows = self.pattern_at(p as usize).map(|x| x.rows).unwrap_or(0) as f32;
            total_ticks += rows * ticks_per_row;
        }
        total_ticks * sec_per_tick
    }

    /// Look up the sample to play for an instrument number and XM note byte.
    pub fn sample_for(&self, instrument: u8, note: u8) -> Option<(&Sample, usize, usize)> {
        let ins_idx = (instrument.checked_sub(1)?) as usize;
        let ins = self.instruments.get(ins_idx)?;
        let smp_idx = ins.sample_for_note(note)?;
        let smp = ins.samples.get(smp_idx)?;
        if smp.data.is_empty() {
            return None;
        }
        Some((smp, smp_idx, ins_idx))
    }

    /// Normalize/repair invariants after loading untrusted files.
    pub fn sanitize(&mut self) {
        self.channels = self.channels.clamp(1, MAX_CHANNELS);
        if self.patterns.is_empty() {
            self.patterns
                .push(Pattern::new(DEFAULT_ROWS, self.channels));
        }
        if self.patterns.len() > MAX_PATTERNS {
            self.patterns.truncate(MAX_PATTERNS);
        }
        for pat in &mut self.patterns {
            pat.rows = pat.rows.clamp(1, MAX_ROWS);
            let needed = pat.rows * self.channels;
            if pat.cells.len() < needed {
                pat.cells.resize(needed, Cell::default());
            } else if pat.cells.len() > needed {
                pat.cells.truncate(needed);
            }
        }
        if self.instruments.len() < MAX_INSTRUMENTS {
            self.instruments
                .resize_with(MAX_INSTRUMENTS, Instrument::default);
        } else if self.instruments.len() > MAX_INSTRUMENTS {
            self.instruments.truncate(MAX_INSTRUMENTS);
        }
        if self.orders.is_empty() {
            self.orders.push(0);
        }
        if self.orders.len() > MAX_ORDERS {
            self.orders.truncate(MAX_ORDERS);
        }
        let max_pat = self.patterns.len() as u16 - 1;
        for o in &mut self.orders {
            if *o > max_pat {
                *o = 0;
            }
        }
        self.sanitize_arranger();
        self.restart_pos = self
            .restart_pos
            .min(self.orders.len().saturating_sub(1) as u16);
        self.speed = self.speed.clamp(1, MAX_SPEED);
        self.bpm = self.bpm.clamp(MIN_BPM, MAX_BPM);
        for ins in &mut self.instruments {
            ins.samples.truncate(MAX_SAMPLES_PER_INSTRUMENT);
            for s in &mut ins.samples {
                s.volume = s.volume.min(64);
                if s.data.len() > MAX_SAMPLE_FRAMES {
                    s.data.truncate(MAX_SAMPLE_FRAMES);
                }
                if s.loop_type != LoopType::None {
                    let len = s.data.len() as u32;
                    if s.loop_start >= len {
                        s.loop_start = 0;
                        s.loop_length = 0;
                        s.loop_type = LoopType::None;
                    } else if s.loop_start.saturating_add(s.loop_length) > len {
                        s.loop_length = len - s.loop_start;
                    }
                    if s.loop_length < 2 {
                        s.loop_type = LoopType::None;
                    }
                }
            }
            for v in ins.sample_map.iter_mut() {
                if *v as usize >= ins.samples.len() {
                    *v = 0;
                }
            }
            ins.vol_env = sanitize_envelope(&ins.vol_env);
            ins.pan_env = sanitize_envelope(&ins.pan_env);
        }
    }
}

fn sanitize_envelope(env: &Envelope) -> Envelope {
    let mut e = env.clone();
    e.points.truncate(MAX_ENVELOPE_POINTS);
    for p in &mut e.points {
        p.0 = p.0.min(0x7FFF);
        p.1 = p.1.min(64);
    }
    e
}

/// A compact description of a module used by `loomtrak info`.
pub fn describe_module(m: &Module) -> String {
    let used_inst = m.highest_instrument_index().map(|i| i + 1).unwrap_or(0);
    format!(
        "{} | {} ch | {} patterns | {} orders | {} instruments | {} ticks/row {} BPM | {}",
        if m.name.is_empty() {
            "(untitled)"
        } else {
            &m.name
        },
        m.channels,
        m.patterns.len(),
        m.orders.len(),
        used_inst,
        m.speed,
        m.bpm,
        if m.linear() { "linear" } else { "Amiga" }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn note_names() {
        assert_eq!(note_to_string(0), "...");
        assert_eq!(note_to_string(1), "C-0");
        assert_eq!(note_to_string(2), "C#0");
        assert_eq!(note_to_string(13), "C-1");
        assert_eq!(note_to_string(49), "C-4");
        assert_eq!(note_to_string(96), "B-7");
        assert_eq!(note_to_string(NOTE_OFF), "OFF");
    }

    #[test]
    fn effect_letters_round_trip() {
        for e in 0..=9u8 {
            assert_eq!(effect_from_char(effect_to_char(e)), Some(e));
        }
        for e in [
            0x0A, 0x0B, 0x0C, 0x0D, 0x0E, 0x0F, 0x10, 0x11, 0x14, 0x15, 0x19, 0x1B, 0x1D, 0x21,
        ] {
            assert_eq!(effect_from_char(effect_to_char(e)), Some(e));
        }
        assert_eq!(effect_from_char('Z'), None);
    }

    #[test]
    fn volume_labels() {
        let mut c = Cell::default();
        assert_eq!(c.volume_label(), ['.', '.']);
        c.volume = 0x10;
        assert_eq!(c.volume_label(), ['0', '0']);
        c.volume = 0x50;
        assert_eq!(c.volume_label(), ['4', '0']);
        c.volume = 0x6F;
        assert_eq!(c.volume_label(), ['D', 'F']);
        c.volume = 0xF1;
        assert_eq!(c.volume_label(), ['T', '1']);
    }

    #[test]
    fn arranger_lanes_resolve_and_flatten_into_patterns() {
        let mut m = Module::new(2);
        m.patterns[0].resize_rows(4, 2);
        m.patterns.push(Pattern::new(4, 2));
        m.orders = vec![0];
        m.patterns[0].set(
            0,
            0,
            2,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        m.patterns[1].set(
            0,
            1,
            2,
            Cell {
                note: 55,
                ..Cell::default()
            },
        );
        assert!(!m.has_arranger_overrides());
        assert_eq!(m.arranger_cell(0, 1, 0).note, 0);
        // Override ch 1 from pattern 1 and mute ch 0.
        m.set_lane_ref(0, 1, LaneRef::Pattern(1));
        m.set_lane_ref(0, 0, LaneRef::Off);
        assert_eq!(m.arranger_override_count(), 2);
        assert_eq!(m.arranger_cell(0, 0, 0).note, 0);
        assert_eq!(m.arranger_cell(0, 1, 0).note, 55);
        // Explicitly pointing at the primary pattern canonicalizes to Primary.
        m.set_lane_ref(0, 0, LaneRef::Primary);
        m.set_lane_ref(0, 1, LaneRef::Pattern(0));
        assert!(!m.has_arranger_overrides());
        assert!(m.arranger.is_none());

        m.set_lane_ref(0, 1, LaneRef::Pattern(1));
        let flat = m.flatten_arrangement().unwrap();
        assert!(flat.arranger.is_none());
        assert_eq!(flat.orders.len(), 1);
        let resolved_idx = flat.orders[0] as usize;
        let pat = flat.pattern_at(resolved_idx).unwrap();
        assert_eq!(pat.get(0, 0, 2).note, 49);
        assert_eq!(pat.get(0, 1, 2).note, 55);
        // Second slot without overrides still uses the source pattern directly.
        m.orders.push(1);
        let flat2 = m.flatten_arrangement().unwrap();
        assert_eq!(flat2.orders.len(), 2);
        assert_eq!(flat2.pattern_for_order(1), 1);
        assert_eq!(
            flat2
                .pattern_at(flat2.pattern_for_order(0))
                .unwrap()
                .get(0, 1, 2)
                .note,
            55
        );
    }

    #[test]
    fn arranger_slot_sync_and_canonicalization() {
        let mut m = Module::new(3);
        m.patterns.push(Pattern::new(64, 3));
        m.orders = vec![0, 1];
        assert!(m.set_lane_ref(1, 2, LaneRef::Pattern(0)));
        assert_eq!(m.lane_ref(1, 2), LaneRef::Pattern(0));
        // Copy-insert duplicates lanes; a blank new-pattern slot starts Primary.
        m.arranger_insert_slot(2, Some(1));
        m.orders.insert(2, 1);
        assert_eq!(m.lane_ref(1, 2), LaneRef::Pattern(0));
        assert_eq!(m.lane_ref(2, 2), LaneRef::Pattern(0));
        m.arranger_insert_slot(1, None);
        m.orders.insert(1, 1);
        assert_eq!(m.lane_ref(1, 2), LaneRef::Primary);
        assert_eq!(m.lane_ref(2, 2), LaneRef::Pattern(0));
        assert_eq!(m.lane_ref(3, 2), LaneRef::Pattern(0));
        // Removing slots keeps the remaining lanes aligned.
        m.arranger_remove_slot(3);
        m.orders.remove(3);
        m.sanitize_arranger();
        assert_eq!(m.arranger_override_count(), 1);
        let _ = m.set_lane_ref(2, 2, LaneRef::Primary);
        assert!(m.arranger.is_none());
        // Growing channels pads lanes with Primary and shrinking truncates.
        m.set_lane_ref(0, 1, LaneRef::Off);
        m.channels = 4;
        m.patterns[0].resize_channels(4, 3);
        m.patterns[1].resize_channels(4, 3);
        m.arranger_sync();
        assert_eq!(m.lane_ref(0, 3), LaneRef::Primary);
        m.channels = 3;
        m.arranger_sync();
        m.sanitize_arranger();
        assert_eq!(m.arranger_override_count(), 1);
    }

    #[test]
    fn flatten_reports_pattern_limit() {
        let mut m = Module::new(2);
        m.patterns.clear();
        for i in 0..MAX_PATTERNS {
            let mut pat = Pattern::new(4, 2);
            pat.set(
                0,
                0,
                2,
                Cell {
                    effect: FX_SET_PANNING,
                    param: i as u8,
                    ..Cell::default()
                },
            );
            pat.set(
                0,
                1,
                2,
                Cell {
                    effect: FX_SET_PANNING,
                    param: 255u8.wrapping_sub(i as u8),
                    ..Cell::default()
                },
            );
            m.patterns.push(pat);
        }
        m.orders = vec![0];
        m.set_lane_ref(0, 1, LaneRef::Pattern(1));
        assert!(m.flatten_arrangement().is_err());
    }

    #[test]
    fn pattern_resizing_preserves_cells() {
        let mut p = Pattern::new(64, 4);
        let mut c = Cell::default();
        c.note = 49;
        p.set(10, 2, 4, c);
        p.resize_channels(8, 4);
        assert_eq!(p.get(10, 2, 8), c);
        assert!(p.get(10, 4, 8).is_empty());
        p.resize_rows(32, 8);
        assert_eq!(p.get(10, 2, 8), c);
        assert_eq!(p.cells.len(), 32 * 8);
    }
}
