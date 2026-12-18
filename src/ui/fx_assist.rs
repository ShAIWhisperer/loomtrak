//! FX Assist: a retro-styled effect picker and parameter editor for pattern cells.
//!
//! The pattern effect column still stores standard XM effect/param bytes; FX
//! Assist is only a friendly front end that presents effects by name and turns
//! human parameters (volume, row, pan position, semitones, ...) into the right
//! hexadecimal byte.

use crate::model::*;

use super::fb::{SCREEN_H, SCREEN_W};

/// How a control maps to the XM parameter byte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxField {
    /// High nibble (0..=15).
    Hi,
    /// Low nibble (0..=15).
    Lo,
    /// Low nibble with a smaller maximum (e.g. waveform 0..=3 or toggle 0..=1).
    LoMax(u8),
    /// Direct parameter byte with a semantic maximum (0..=max).
    Direct { max: u8 },
    /// Binary-coded decimal byte (used by `Dxx` pattern break rows).
    Bcd { max: u8 },
}

impl FxField {
    pub fn max(self) -> u8 {
        match self {
            FxField::Hi | FxField::Lo => 15,
            FxField::LoMax(m) => m,
            FxField::Direct { max } | FxField::Bcd { max } => max,
        }
    }

    pub fn get(self, param: u8) -> u8 {
        match self {
            FxField::Hi => param >> 4,
            FxField::Lo => param & 0x0F,
            FxField::LoMax(m) => (param & 0x0F).min(m),
            FxField::Direct { max } => param.min(max),
            FxField::Bcd { max } => {
                let tens = (param >> 4) as u16;
                let ones = (param & 0x0F) as u16;
                ((tens * 10 + ones).min(max as u16)) as u8
            }
        }
    }

    pub fn set(self, param: u8, value: u8) -> u8 {
        match self {
            FxField::Hi => (param & 0x0F) | (value.min(15) << 4),
            FxField::Lo => (param & 0xF0) | value.min(15),
            FxField::LoMax(m) => (param & 0xF0) | (value.min(m) & 0x0F),
            FxField::Direct { max } => value.min(max),
            FxField::Bcd { max } => {
                let v = value.min(max);
                ((v / 10) << 4) | (v % 10)
            }
        }
    }
}

#[derive(Clone, Copy)]
pub struct FxControl {
    pub label: &'static str,
    pub field: FxField,
    pub step: u8,
}

const fn ctl(label: &'static str, field: FxField, step: u8) -> FxControl {
    FxControl { label, field, step }
}

#[derive(Clone, Copy)]
pub struct FxDef {
    /// Two-character code shown in the picker (`0`, `A`, `E4`, `X1`, ...).
    pub code: &'static str,
    /// XM effect number stored in `Cell::effect`.
    pub effect: u8,
    /// For `Exy`/`Xxy` sub-effects the high nibble is fixed to this value.
    pub fixed_hi: Option<u8>,
    pub name: &'static str,
    pub category: &'static str,
    pub desc: &'static str,
    pub default_param: u8,
    pub controls: &'static [FxControl],
}

static FX_DEFS: &[FxDef] = &[
    FxDef {
        code: "0",
        effect: FX_ARPEGGIO,
        fixed_hi: None,
        name: "Arpeggio",
        category: "PITCH",
        desc: "Cycle root, +X and +Y semitones each tick. Classic chiptune chord arpeggio.",
        default_param: 0x37,
        controls: &[
            ctl("X offset", FxField::Hi, 1),
            ctl("Y offset", FxField::Lo, 1),
        ],
    },
    FxDef {
        code: "1",
        effect: FX_PORTA_UP,
        fixed_hi: None,
        name: "Porta Up",
        category: "PITCH",
        desc: "Slide pitch up while the note plays. Higher parameter = faster slide.",
        default_param: 0x08,
        controls: &[ctl("Speed", FxField::Direct { max: 255 }, 1)],
    },
    FxDef {
        code: "2",
        effect: FX_PORTA_DOWN,
        fixed_hi: None,
        name: "Porta Down",
        category: "PITCH",
        desc: "Slide pitch down while the note plays. Higher parameter = faster slide.",
        default_param: 0x08,
        controls: &[ctl("Speed", FxField::Direct { max: 255 }, 1)],
    },
    FxDef {
        code: "3",
        effect: FX_TONE_PORTA,
        fixed_hi: None,
        name: "Tone Porta",
        category: "PITCH",
        desc: "Glide from the previous note to the new note. X = gliding speed.",
        default_param: 0x08,
        controls: &[ctl("Speed", FxField::Direct { max: 255 }, 1)],
    },
    FxDef {
        code: "4",
        effect: FX_VIBRATO,
        fixed_hi: None,
        name: "Vibrato",
        category: "PITCH",
        desc: "Wobble pitch around the note: X = speed, Y = depth.",
        default_param: 0x44,
        controls: &[ctl("Speed", FxField::Hi, 1), ctl("Depth", FxField::Lo, 1)],
    },
    FxDef {
        code: "5",
        effect: FX_TONE_PORTA_VOL_SLIDE,
        fixed_hi: None,
        name: "Tone Porta+Vol",
        category: "PITCH",
        desc: "Tone portamento (using the last 3xx speed) plus volume slide: X up / Y down.",
        default_param: 0x01,
        controls: &[
            ctl("Vol slide up", FxField::Hi, 1),
            ctl("Vol slide down", FxField::Lo, 1),
        ],
    },
    FxDef {
        code: "6",
        effect: FX_VIBRATO_VOL_SLIDE,
        fixed_hi: None,
        name: "Vibrato+Vol",
        category: "PITCH",
        desc: "Vibrato (using 4xy memory) plus volume slide: X up / Y down.",
        default_param: 0x01,
        controls: &[
            ctl("Vol slide up", FxField::Hi, 1),
            ctl("Vol slide down", FxField::Lo, 1),
        ],
    },
    FxDef {
        code: "7",
        effect: FX_TREMOLO,
        fixed_hi: None,
        name: "Tremolo",
        category: "VOLUME",
        desc: "Wobble channel volume around the note: X = speed, Y = depth.",
        default_param: 0x44,
        controls: &[ctl("Speed", FxField::Hi, 1), ctl("Depth", FxField::Lo, 1)],
    },
    FxDef {
        code: "8",
        effect: FX_SET_PANNING,
        fixed_hi: None,
        name: "Set Panning",
        category: "PAN",
        desc: "Position the channel in stereo: 0 = hard left, 128 = center, 255 = right.",
        default_param: 0x80,
        controls: &[ctl("Position", FxField::Direct { max: 255 }, 8)],
    },
    FxDef {
        code: "9",
        effect: FX_SAMPLE_OFFSET,
        fixed_hi: None,
        name: "Sample Offset",
        category: "SAMPLE",
        desc: "Start the sample X * 256 frames in. Great for skipping intro silence or slicing.",
        default_param: 0x04,
        controls: &[ctl("Offset (x256)", FxField::Direct { max: 255 }, 1)],
    },
    FxDef {
        code: "A",
        effect: FX_VOLUME_SLIDE,
        fixed_hi: None,
        name: "Volume Slide",
        category: "VOLUME",
        desc: "Slide channel volume each tick: X = slide up, Y = slide down (use one side).",
        default_param: 0x01,
        controls: &[
            ctl("Slide up", FxField::Hi, 1),
            ctl("Slide down", FxField::Lo, 1),
        ],
    },
    FxDef {
        code: "B",
        effect: FX_POSITION_JUMP,
        fixed_hi: None,
        name: "Position Jump",
        category: "TIMING",
        desc: "Jump to order X at the end of this row. Combine with Dxx to land on a row.",
        default_param: 0x00,
        controls: &[ctl("Order", FxField::Direct { max: 255 }, 1)],
    },
    FxDef {
        code: "C",
        effect: FX_SET_VOLUME,
        fixed_hi: None,
        name: "Set Volume",
        category: "VOLUME",
        desc: "Set channel volume to 0..64 (0 = silent, 64 = full).",
        default_param: 0x20,
        controls: &[ctl("Volume", FxField::Direct { max: 64 }, 4)],
    },
    FxDef {
        code: "D",
        effect: FX_PATTERN_BREAK,
        fixed_hi: None,
        name: "Pattern Break",
        category: "TIMING",
        desc: "Break to row X of the next order. Rows are entered in decimal (BCD in XM).",
        default_param: 0x00,
        controls: &[ctl("Row", FxField::Bcd { max: 63 }, 4)],
    },
    FxDef {
        code: "E1",
        effect: FX_EXTENDED,
        fixed_hi: Some(1),
        name: "Fine Porta Up",
        category: "PITCH",
        desc: "Small pitch slide up once at tick 0. X = amount.",
        default_param: 0x14,
        controls: &[ctl("Amount", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "E2",
        effect: FX_EXTENDED,
        fixed_hi: Some(2),
        name: "Fine Porta Down",
        category: "PITCH",
        desc: "Small pitch slide down once at tick 0. X = amount.",
        default_param: 0x24,
        controls: &[ctl("Amount", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "E3",
        effect: FX_EXTENDED,
        fixed_hi: Some(3),
        name: "Glissando",
        category: "PITCH",
        desc: "Turn semitone-quantized tone portamento on (1) or off (0).",
        default_param: 0x31,
        controls: &[ctl("Enabled", FxField::LoMax(1), 1)],
    },
    FxDef {
        code: "E4",
        effect: FX_EXTENDED,
        fixed_hi: Some(4),
        name: "Vibrato Wave",
        category: "PITCH",
        desc: "Pick vibrato waveform: 0 sine, 1 square, 2 ramp up, 3 ramp down.",
        default_param: 0x40,
        controls: &[ctl("Waveform", FxField::LoMax(3), 1)],
    },
    FxDef {
        code: "E5",
        effect: FX_EXTENDED,
        fixed_hi: Some(5),
        name: "Set Finetune",
        category: "PITCH",
        desc: "Override sample finetune for the next note. 8 = no change.",
        default_param: 0x58,
        controls: &[ctl("Finetune", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "E6",
        effect: FX_EXTENDED,
        fixed_hi: Some(6),
        name: "Pattern Loop",
        category: "TIMING",
        desc: "00 marks loop start; 01..0F loops back that many times.",
        default_param: 0x60,
        controls: &[ctl("Loop count", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "E7",
        effect: FX_EXTENDED,
        fixed_hi: Some(7),
        name: "Tremolo Wave",
        category: "VOLUME",
        desc: "Pick tremolo waveform: 0 sine, 1 square, 2 ramp up, 3 ramp down.",
        default_param: 0x70,
        controls: &[ctl("Waveform", FxField::LoMax(3), 1)],
    },
    FxDef {
        code: "E8",
        effect: FX_EXTENDED,
        fixed_hi: Some(8),
        name: "Set Panning E8",
        category: "PAN",
        desc: "Compact panning nibble: 0 = left, 8 = center, F = right (value x 17).",
        default_param: 0x88,
        controls: &[ctl("Position (x17)", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "E9",
        effect: FX_EXTENDED,
        fixed_hi: Some(9),
        name: "Retrigger",
        category: "SAMPLE",
        desc: "Retrigger the note every X ticks at the current volume.",
        default_param: 0x94,
        controls: &[ctl("Interval", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "EA",
        effect: FX_EXTENDED,
        fixed_hi: Some(0xA),
        name: "Fine Vol Up",
        category: "VOLUME",
        desc: "Fine volume slide up once at tick 0. X = amount.",
        default_param: 0xA4,
        controls: &[ctl("Amount", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "EB",
        effect: FX_EXTENDED,
        fixed_hi: Some(0xB),
        name: "Fine Vol Down",
        category: "VOLUME",
        desc: "Fine volume slide down once at tick 0. X = amount.",
        default_param: 0xB4,
        controls: &[ctl("Amount", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "EC",
        effect: FX_EXTENDED,
        fixed_hi: Some(0xC),
        name: "Note Cut",
        category: "TIMING",
        desc: "Cut the note at tick X (0 cuts immediately).",
        default_param: 0xC4,
        controls: &[ctl("Cut tick", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "ED",
        effect: FX_EXTENDED,
        fixed_hi: Some(0xD),
        name: "Note Delay",
        category: "TIMING",
        desc: "Delay the note trigger by X ticks.",
        default_param: 0xD2,
        controls: &[ctl("Delay ticks", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "EE",
        effect: FX_EXTENDED,
        fixed_hi: Some(0xE),
        name: "Pattern Delay",
        category: "TIMING",
        desc: "Hold this row for X extra ticks (repeats the row).",
        default_param: 0xE1,
        controls: &[ctl("Extra ticks", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "F",
        effect: FX_SET_SPEED,
        fixed_hi: None,
        name: "Speed / BPM",
        category: "TIMING",
        desc: "01..1F sets ticks per row (speed); 20..FF sets tempo in BPM.",
        default_param: 0x06,
        controls: &[ctl("Value", FxField::Direct { max: 255 }, 1)],
    },
    FxDef {
        code: "G",
        effect: FX_SET_GLOBAL_VOLUME,
        fixed_hi: None,
        name: "Global Volume",
        category: "VOLUME",
        desc: "Set song global volume 0..64 (affects all channels).",
        default_param: 0x20,
        controls: &[ctl("Volume", FxField::Direct { max: 64 }, 4)],
    },
    FxDef {
        code: "H",
        effect: FX_GLOBAL_VOLUME_SLIDE,
        fixed_hi: None,
        name: "Global Vol Slide",
        category: "VOLUME",
        desc: "Slide global volume each tick: X = up, Y = down.",
        default_param: 0x01,
        controls: &[
            ctl("Slide up", FxField::Hi, 1),
            ctl("Slide down", FxField::Lo, 1),
        ],
    },
    FxDef {
        code: "K",
        effect: FX_KEY_OFF,
        fixed_hi: None,
        name: "Key Off",
        category: "TIMING",
        desc: "Release the note at tick X (0..31); envelope release/fadeout begins.",
        default_param: 0x00,
        controls: &[ctl("Tick", FxField::Direct { max: 31 }, 1)],
    },
    FxDef {
        code: "L",
        effect: FX_SET_ENVELOPE_POS,
        fixed_hi: None,
        name: "Envelope Position",
        category: "VOLUME",
        desc: "Jump the volume/pan envelope to tick X on this channel.",
        default_param: 0x10,
        controls: &[ctl("Position", FxField::Direct { max: 255 }, 1)],
    },
    FxDef {
        code: "P",
        effect: FX_PANNING_SLIDE,
        fixed_hi: None,
        name: "Panning Slide",
        category: "PAN",
        desc: "Slide panning each tick: X = right, Y = left.",
        default_param: 0x01,
        controls: &[
            ctl("Slide right", FxField::Hi, 1),
            ctl("Slide left", FxField::Lo, 1),
        ],
    },
    FxDef {
        code: "R",
        effect: FX_MULTI_RETRIG,
        fixed_hi: None,
        name: "Multi Retrigger",
        category: "SAMPLE",
        desc: "Retrigger every Y ticks; X alters volume (1..5 cut, 9..F boost).",
        default_param: 0x04,
        controls: &[
            ctl("Volume mod", FxField::Hi, 1),
            ctl("Interval", FxField::Lo, 1),
        ],
    },
    FxDef {
        code: "T",
        effect: FX_TREMOR,
        fixed_hi: None,
        name: "Tremor",
        category: "VOLUME",
        desc: "Gate volume on/off: X = on ticks, Y = off ticks.",
        default_param: 0x22,
        controls: &[
            ctl("On ticks", FxField::Hi, 1),
            ctl("Off ticks", FxField::Lo, 1),
        ],
    },
    FxDef {
        code: "X1",
        effect: FX_EXTRA_FINE_PORTA,
        fixed_hi: Some(1),
        name: "Extra Fine Up",
        category: "PITCH",
        desc: "Very fine pitch slide up at tick 0. X = amount.",
        default_param: 0x11,
        controls: &[ctl("Amount", FxField::LoMax(15), 1)],
    },
    FxDef {
        code: "X2",
        effect: FX_EXTRA_FINE_PORTA,
        fixed_hi: Some(2),
        name: "Extra Fine Down",
        category: "PITCH",
        desc: "Very fine pitch slide down at tick 0. X = amount.",
        default_param: 0x21,
        controls: &[ctl("Amount", FxField::LoMax(15), 1)],
    },
];

pub fn defs() -> &'static [FxDef] {
    FX_DEFS
}

pub fn def_index(code: &str) -> Option<usize> {
    FX_DEFS.iter().position(|d| d.code == code)
}

pub fn default_def_index() -> usize {
    def_index("C").unwrap_or(0)
}

/// Find the picker entry matching a cell's effect/param.
pub fn find_def_for(effect: u8, param: u8) -> Option<usize> {
    if let Some(idx) = FX_DEFS.iter().position(|d| {
        d.effect == effect
            && match d.fixed_hi {
                Some(hi) => (param >> 4) == hi,
                None => effect != FX_EXTENDED && effect != FX_EXTRA_FINE_PORTA,
            }
    }) {
        return Some(idx);
    }
    // Unlisted E/X sub-nibble: keep the right base effect family.
    FX_DEFS
        .iter()
        .position(|d| d.effect == effect && d.fixed_hi.is_some())
}

pub fn category_color(category: &str) -> u32 {
    use super::fb::{LBLUE, LCYAN, LGRAY, LGREEN, LMAGENTA, YELLOW};
    match category {
        "PITCH" => LCYAN,
        "VOLUME" => LGREEN,
        "PAN" => LBLUE,
        "TIMING" => YELLOW,
        "SAMPLE" => LMAGENTA,
        _ => LGRAY,
    }
}

/// Human-readable value display for a control.
pub fn format_control_value(def: &FxDef, ctrl: &FxControl, value: u8) -> String {
    match (def.code, ctrl.field) {
        ("F", FxField::Direct { .. }) => {
            if value <= 31 {
                format!("Speed {value}")
            } else {
                format!("BPM {value}")
            }
        }
        ("C" | "G", FxField::Direct { .. }) => format!("{value}/64"),
        ("8", FxField::Direct { .. }) => {
            if value == 128 {
                "CENTER (128)".to_string()
            } else if value < 128 {
                let d = (128 - value) as u16;
                format!("L{} ({}%)", d, d * 100 / 128)
            } else {
                let d = (value - 128) as u16;
                format!("R{} ({}%)", d, d * 100 / 127)
            }
        }
        ("D", FxField::Bcd { .. }) => format!("Row {value}"),
        ("B", FxField::Direct { .. }) => format!("Order {:02X}", value),
        ("E8", FxField::LoMax(_)) => format!("{value:X}  (pan {})", value * 17),
        (_, FxField::Hi | FxField::Lo) => format!("{value:X} hex ({value})"),
        (_, FxField::LoMax(_)) => format!("{value:X} hex ({value})"),
        (_, FxField::Direct { .. }) => format!("{value:02X} hex ({value})"),
        (_, FxField::Bcd { .. }) => format!("{value}"),
    }
}

/// Compact summary of the whole effect, e.g. "Vibrato  speed 4, depth 8".
pub fn effect_summary(def: &FxDef, param: u8) -> String {
    let mut parts: Vec<String> = Vec::new();
    for ctrl in def.controls.iter().take(2) {
        let v = ctrl.field.get(param);
        let shown = match (def.code, ctrl.field) {
            ("F", _) => {
                if v <= 31 {
                    format!("speed {v}")
                } else {
                    format!("BPM {v}")
                }
            }
            ("C" | "G", _) => format!("volume {v}/64"),
            ("D", _) => format!("row {v}"),
            ("B", _) => format!("order {:02X}", v),
            ("8", _) => format!("pan {v}"),
            ("E8", _) => format!("pan {}", v * 17),
            _ => format!("{} {v:X}", ctrl.label.to_ascii_lowercase()),
        };
        parts.push(shown);
    }
    if parts.is_empty() {
        format!("{} ({})", def.name, def.code)
    } else {
        format!("{}: {}", def.name, parts.join(", "))
    }
}

/// Curated presets for popular effects (raw XM parameter bytes).
pub fn presets_for(index: usize) -> &'static [(u8, &'static str)] {
    match FX_DEFS.get(index).map(|d| d.code) {
        Some("0") => &[(0x37, "Major"), (0x47, "Minor"), (0x0C, "Octave")],
        Some("1") | Some("2") | Some("3") => &[(0x04, "Slow"), (0x10, "Mid"), (0x40, "Fast")],
        Some("4") | Some("7") => &[(0x22, "Gentle"), (0x44, "Classic"), (0x88, "Wide")],
        Some("8") => &[
            (0x00, "Left"),
            (0x40, "25%"),
            (0x80, "Center"),
            (0xC0, "75%"),
            (0xFF, "Right"),
        ],
        Some("A") | Some("H") => &[
            (0x01, "Down 1"),
            (0x02, "Down 2"),
            (0x10, "Up 1"),
            (0x20, "Up 2"),
        ],
        Some("B") => &[(0x00, "Ord 00"), (0x02, "Ord 02"), (0x04, "Ord 04")],
        Some("C") | Some("G") => &[
            (0x00, "0%"),
            (0x10, "25%"),
            (0x20, "50%"),
            (0x30, "75%"),
            (0x40, "Full"),
        ],
        Some("D") => &[
            (0x00, "Row 0"),
            (0x08, "Row 8"),
            (0x16, "Row 16"),
            (0x32, "Row 32"),
            (0x48, "Row 48"),
        ],
        Some("F") => &[
            (0x03, "Spd 3"),
            (0x06, "Spd 6"),
            (0x08, "Spd 8"),
            (0x7D, "BPM 125"),
            (0x96, "BPM 150"),
        ],
        Some("P") => &[
            (0x01, "Left 1"),
            (0x04, "Left 4"),
            (0x10, "Right 1"),
            (0x40, "Right 4"),
        ],
        Some("T") => &[(0x11, "1/1"), (0x22, "2/2"), (0x33, "3/3"), (0x44, "4/4")],
        Some("9") => &[(0x04, "1K"), (0x0F, "4K"), (0x1E, "8K")],
        _ => &[],
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FxAssistState {
    pub def_index: usize,
    pub param: u8,
    pub active_control: usize,
    pub target_pat: usize,
    pub target_row: usize,
    pub target_ch: usize,
}

impl FxAssistState {
    pub fn def(&self) -> &'static FxDef {
        &FX_DEFS[self.def_index.min(FX_DEFS.len() - 1)]
    }

    pub fn select_def(&mut self, idx: usize) {
        if idx >= FX_DEFS.len() {
            return;
        }
        let old_def = self.def();
        let old_param = self.param;
        let def = &FX_DEFS[idx];
        let mut param = def.default_param;
        if let Some(hi) = def.fixed_hi {
            if old_def.effect == def.effect && old_def.fixed_hi.is_some() {
                param = (hi << 4) | (old_param & 0x0F);
            }
        }
        self.def_index = idx;
        self.param = param;
        self.active_control = 0;
    }

    pub fn set_param_raw(&mut self, value: u8) {
        let def = self.def();
        self.param = if let Some(hi) = def.fixed_hi {
            let mut low = value & 0x0F;
            if let Some(FxControl {
                field: FxField::LoMax(m),
                ..
            }) = def.controls.first()
            {
                low = low.min(*m);
            }
            (hi << 4) | low
        } else {
            value
        };
    }

    pub fn set_control(&mut self, control_idx: usize, value: u8) {
        if let Some(ctrl) = self.def().controls.get(control_idx).copied() {
            self.param = ctrl.field.set(self.param, value);
            self.active_control = control_idx;
        }
    }

    pub fn step_control(&mut self, control_idx: usize, delta: i32) {
        let Some(ctrl) = self.def().controls.get(control_idx).copied() else {
            return;
        };
        let max = ctrl.field.max() as i32;
        let cur = ctrl.field.get(self.param) as i32;
        let next = (cur + delta).clamp(0, max) as u8;
        self.param = ctrl.field.set(self.param, next);
        self.active_control = control_idx;
    }

    pub fn step_count(&self) -> usize {
        self.def().controls.len().min(2)
    }

    pub fn cycle_control(&mut self, dir: i32) {
        let n = self.step_count();
        if n == 0 {
            return;
        }
        let cur = self.active_control.min(n - 1) as i32;
        self.active_control = (cur + dir).rem_euclid(n as i32) as usize;
    }
}

/// Preset fraction values for the per-control quick chips (0, 25%, 50%, 75%, MAX).
pub fn fraction_presets(max: u8) -> Vec<u8> {
    let mut out = Vec::with_capacity(5);
    for step in 0..=4u8 {
        let v = ((max as u16 * step as u16 + 2) / 4) as u8;
        if !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// Label for a quick fraction chip. Small nibble fields show their numeric
/// values; byte/volume/pan controls show percentages.
pub fn fraction_chip_label(field: FxField, value: u8, max: u8) -> String {
    if value == 0 {
        return "0".to_string();
    }
    if value == max {
        return "MAX".to_string();
    }
    match field {
        FxField::Hi | FxField::Lo | FxField::LoMax(_) => format!("{value}"),
        _ => {
            let pct = (value as u16 * 100 + (max as u16) / 2) / max.max(1) as u16;
            format!("{pct}%")
        }
    }
}

// ---------------------------------------------------------------------------
// Layout shared by renderer and mouse hit-testing
// ---------------------------------------------------------------------------

pub const MODAL_W: i32 = 880;
pub const MODAL_H: i32 = 448;
pub const LIST_COLS: usize = 2;
pub const LIST_ROWS: usize = 19;
pub const ITEM_W: i32 = 164;
pub const ITEM_H: i32 = 15;
pub const ITEM_STEP: i32 = 18;

pub fn modal_origin() -> (i32, i32) {
    (
        (SCREEN_W as i32 - MODAL_W) / 2,
        (SCREEN_H as i32 - MODAL_H) / 2,
    )
}

pub fn item_rect(index: usize) -> (i32, i32, i32, i32) {
    let (mx, my) = modal_origin();
    let col = index / LIST_ROWS;
    let row = index % LIST_ROWS;
    (
        mx + 12 + col as i32 * (ITEM_W + 4),
        my + 32 + row as i32 * ITEM_STEP,
        ITEM_W,
        ITEM_H,
    )
}

/// Absolute y of a parameter control's label row.
pub fn control_block_y(control_idx: usize) -> i32 {
    let (_, my) = modal_origin();
    my + 78 + control_idx as i32 * 56
}

/// Absolute slider rectangle for a parameter control.
pub fn slider_rect(control_idx: usize) -> (i32, i32, i32, i32) {
    let (mx, _) = modal_origin();
    (mx + 408, control_block_y(control_idx) + 14, 418, 8)
}

/// Convert an absolute x coordinate over a slider into a field value.
pub fn slider_value_at(control_idx: usize, x: i32, field: FxField) -> u8 {
    let (sx, _, sw, _) = slider_rect(control_idx);
    let frac = ((x - sx) as f32 / sw.max(1) as f32).clamp(0.0, 1.0);
    (frac * field.max() as f32).round() as u8
}

/// Hit-test a slider (with a little vertical slack for comfortable clicking).
pub fn slider_at(control_count: usize, x: i32, y: i32) -> Option<usize> {
    for idx in 0..control_count.min(2) {
        let (sx, sy, sw, sh) = slider_rect(idx);
        if x >= sx - 2 && x <= sx + sw + 2 && y >= sy - 7 && y <= sy + sh + 7 {
            return Some(idx);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bcd_field_roundtrip() {
        let field = FxField::Bcd { max: 63 };
        for row in [0u8, 1, 8, 16, 32, 47, 63] {
            let p = field.set(0, row);
            assert_eq!(field.get(p), row);
            assert!(p >> 4 <= 6 && p & 0x0F <= 9, "BCD nibbles for row {row}");
        }
        // Out-of-range rows clamp; engine-compatible BCD for 32 is 0x32.
        assert_eq!(field.set(0, 200), 0x63);
    }

    #[test]
    fn nibble_and_direct_fields() {
        let mut p = 0x34;
        p = FxField::Hi.set(p, 7);
        assert_eq!(p, 0x74);
        p = FxField::Lo.set(p, 0x0A);
        assert_eq!(p, 0x7A);
        assert_eq!(FxField::LoMax(3).get(0xEF), 3);
        assert_eq!(FxField::LoMax(3).set(0x41, 9), 0x43);
        assert_eq!(FxField::Direct { max: 64 }.set(0x41, 99), 64);
    }

    #[test]
    fn definitions_are_consistent() {
        assert_eq!(defs().len(), 38);
        let mut seen = std::collections::HashSet::new();
        for (i, d) in defs().iter().enumerate() {
            assert!(seen.insert(d.code), "duplicate code {}", d.code);
            assert!(!d.controls.is_empty(), "{} has no controls", d.code);
            assert!(d.controls.len() <= 2, "{} has too many controls", d.code);
            if let Some(hi) = d.fixed_hi {
                assert_eq!(d.default_param >> 4, hi, "{} default high nibble", d.code);
                let base = if d.effect == FX_EXTENDED { 'E' } else { 'X' };
                assert_eq!(effect_to_char(d.effect), base, "{} base effect", d.code);
            } else if d.effect == 0x0E || d.effect == 0x21 {
                panic!("base E/X must carry fixed_hi: {}", d.code);
            }
            let p = d.controls[0].field.set(d.default_param, 0);
            let shown = format_control_value(d, &d.controls[0], d.controls[0].field.get(p));
            assert!(!shown.is_empty());
            let _ = effect_summary(d, d.default_param);
            let _ = presets_for(i);
        }
        // Sanity: all fixed sub-effect entries exist for both E and X families.
        assert!(def_index("E1").is_some());
        assert!(def_index("EE").is_some());
        assert!(def_index("X2").is_some());
        assert_eq!(defs()[def_index("C").unwrap()].name, "Set Volume");
    }

    #[test]
    fn state_selection_and_controls() {
        let mut st = FxAssistState {
            def_index: def_index("4").unwrap(),
            param: 0x44,
            active_control: 0,
            target_pat: 0,
            target_row: 0,
            target_ch: 0,
        };
        st.step_control(0, 3); // speed 4 + 3 = 7
        assert_eq!(st.param, 0x74);
        st.step_control(1, -2); // depth 4 - 2 = 2
        assert_eq!(st.param, 0x72);
        st.set_control(0, 200); // clamps to F
        assert_eq!(st.param, 0xF2);
        // Switching E sub-effects preserves the low nibble.
        let e1 = def_index("E1").unwrap();
        let e6 = def_index("E6").unwrap();
        st.select_def(e1);
        st.set_control(0, 7);
        assert_eq!(st.param, 0x17);
        st.select_def(e6);
        assert_eq!(st.param, 0x67);
        // Pattern break BCD mapping via control.
        st.select_def(def_index("D").unwrap());
        st.set_control(0, 32);
        assert_eq!(st.param, 0x32);
        assert_eq!(FxField::Bcd { max: 63 }.get(st.param), 32);
        // Raw preset respects fixed high nibble.
        st.select_def(def_index("E4").unwrap());
        st.set_param_raw(0x2F);
        assert_eq!(st.param, 0x43);
    }

    #[test]
    fn slider_hit_testing_and_fractions() {
        let (sx, sy, sw, _) = slider_rect(0);
        assert_eq!(slider_at(2, sx + sw / 2, sy + 2), Some(0));
        assert_eq!(slider_at(2, sx, sy), Some(0));
        assert_eq!(slider_at(1, sx + sw / 2, sy + 60), None);
        assert_eq!(fraction_presets(64), vec![0, 16, 32, 48, 64]);
        assert_eq!(fraction_presets(1), vec![0, 1]);
        assert_eq!(fraction_chip_label(FxField::Direct { max: 64 }, 0, 64), "0");
        assert_eq!(
            fraction_chip_label(FxField::Direct { max: 64 }, 16, 64),
            "25%"
        );
        assert_eq!(
            fraction_chip_label(FxField::Direct { max: 64 }, 64, 64),
            "MAX"
        );
        assert_eq!(fraction_chip_label(FxField::LoMax(3), 1, 3), "1");
        assert_eq!(fraction_chip_label(FxField::LoMax(1), 1, 1), "MAX");
        assert_eq!(slider_value_at(0, sx + sw, FxField::Direct { max: 64 }), 64);
        assert_eq!(slider_value_at(0, sx, FxField::Direct { max: 64 }), 0);
    }
}
