//! Master FX rack on the stereo output bus.
//!
//! Signal flow (after the master volume, before the lookahead limiter):
//!
//! ```text
//! mix -> MSTR gain -> FILTER -> CRUSHER -> DELAY -> REVERB -> limiter -> out
//! ```
//!
//! - **Filter**: resonant TPT state-variable filter (LP / HP / BP) with a
//!   logarithmic 20 Hz..20 kHz cutoff. Cutoff, resonance and even the mode
//!   are smoothed per sample, so sweeps never zipper or click.
//! - **Crusher**: bit-depth quantiser (1..16 bits, signed integer steps) plus
//!   sample-and-hold rate reduction and a dry/wet mix.
//! - **Delay**: stereo or ping-pong echo, tempo-synced to the song BPM (one
//!   beat = 60 / BPM seconds) or free in milliseconds, with a damped
//!   (low-passed) feedback path capped at 90%.
//! - **Reverb**: Freeverb-style network (8 damped combs + 4 allpasses per
//!   side) with size, damping, pre-delay and mix.
//!
//! Every module has its own ON switch and the rack has a master bypass. All
//! switches crossfade over ~12 ms. When the rack is bypassed or every module
//! is off (the default), [`MasterFx::process`] returns its input untouched,
//! so playback and WAV exports stay bit-identical to a build without the rack.
//!
//! All buffers are allocated in [`MasterFx::new`] / [`MasterFx::configure`]
//! (sized for the longest delay at the current mix rate); processing a frame
//! never allocates, so the rack is safe to run inside the audio callback.
//!
//! Settings are plain integer steps ([`MasterFxSettings`]) so they are cheap to
//! copy, compare, show in the UI, ship to the WAV export thread and persist.

use std::f32::consts::PI;

/// Longest delay the delay line can hold (tempo-synced 1/2 at 32 BPM is
/// 3.75 s; the free time tops out at 2 s).
pub const DELAY_MAX_SECONDS: f32 = 4.0;
/// Longest reverb pre-delay in milliseconds.
pub const REVERB_PREDELAY_MAX_MS: u8 = 100;
/// Highest delay feedback in percent; keeps the echo loop well below runaway.
pub const DELAY_FEEDBACK_MAX: u8 = 90;
/// Free delay time range in milliseconds.
pub const DELAY_MS_MIN: u16 = 10;
pub const DELAY_MS_MAX: u16 = 2000;
/// Longest tail the offline WAV export renders after the song ends while the
/// delay or reverb is still ringing.
pub const FX_TAIL_MAX_SECONDS: f64 = 10.0;

/// Delay time choices: label and length in beats (quarter notes). The last
/// entry is the free millisecond mode.
pub const DELAY_TIMES: [(&str, f32); 11] = [
    ("1/32", 0.125),
    ("1/16", 0.25),
    ("1/16.", 0.375),
    ("1/8T", 1.0 / 3.0),
    ("1/8", 0.5),
    ("1/8.", 0.75),
    ("1/4T", 2.0 / 3.0),
    ("1/4", 1.0),
    ("1/4.", 1.5),
    ("1/2", 2.0),
    ("FREE", 0.0),
];
/// Index of the free (milliseconds) delay mode in [`DELAY_TIMES`].
pub const DELAY_TIME_FREE: u8 = (DELAY_TIMES.len() - 1) as u8;

/// Filter mode labels, indexed by [`MasterFxSettings::filter_mode`].
pub const FILTER_MODES: [&str; 3] = ["LP", "HP", "BP"];

/// Settings encoding version used by [`MasterFxSettings::to_bytes`].
const SETTINGS_VERSION: u8 = 1;
const SETTINGS_LEN: usize = 23;

/// User-facing rack settings. Every value is an integer step so the struct is
/// `Copy + Eq`, travels inside `MixSnapshot` and persists losslessly.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MasterFxSettings {
    /// Rack master switch (false = whole rack bypassed).
    pub enabled: bool,
    pub filter_on: bool,
    /// 0 = low-pass, 1 = high-pass, 2 = band-pass.
    pub filter_mode: u8,
    /// 0..=100 mapped logarithmically onto 20 Hz..20 kHz.
    pub filter_cutoff: u8,
    /// 0..=100 resonance (Q 0.5..16).
    pub filter_reso: u8,
    pub crush_on: bool,
    /// 1..=16 bits.
    pub crush_bits: u8,
    /// 1..=32 sample-and-hold factor (1 = full rate).
    pub crush_down: u8,
    /// 0..=100 % wet.
    pub crush_mix: u8,
    pub delay_on: bool,
    /// Index into [`DELAY_TIMES`].
    pub delay_time: u8,
    /// Free delay time in ms (used when `delay_time` is FREE).
    pub delay_ms: u16,
    /// 0..=90 % feedback.
    pub delay_feedback: u8,
    /// 0..=100 % high-frequency damping in the feedback path.
    pub delay_damp: u8,
    /// 0..=100 dry/wet balance (50 = both at full level).
    pub delay_mix: u8,
    pub delay_pingpong: bool,
    pub reverb_on: bool,
    /// 0..=100 room size.
    pub reverb_size: u8,
    /// 0..=100 high-frequency damping.
    pub reverb_damp: u8,
    /// 0..=100 ms pre-delay.
    pub reverb_predelay: u8,
    /// 0..=100 dry/wet balance (50 = both at full level).
    pub reverb_mix: u8,
}

impl Default for MasterFxSettings {
    /// Rack enabled, every module off: a bit-exact passthrough.
    fn default() -> Self {
        Self {
            enabled: true,
            filter_on: false,
            filter_mode: 0,
            filter_cutoff: 70,
            filter_reso: 20,
            crush_on: false,
            crush_bits: 8,
            crush_down: 4,
            crush_mix: 100,
            delay_on: false,
            delay_time: 5,
            delay_ms: 350,
            delay_feedback: 40,
            delay_damp: 30,
            delay_mix: 30,
            delay_pingpong: false,
            reverb_on: false,
            reverb_size: 60,
            reverb_damp: 40,
            reverb_predelay: 10,
            reverb_mix: 25,
        }
    }
}

/// The four modules in signal order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxModule {
    Filter,
    Crusher,
    Delay,
    Reverb,
}

impl FxModule {
    pub const ALL: [FxModule; 4] = [
        FxModule::Filter,
        FxModule::Crusher,
        FxModule::Delay,
        FxModule::Reverb,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FxModule::Filter => "FILTER",
            FxModule::Crusher => "CRUSHER",
            FxModule::Delay => "DELAY",
            FxModule::Reverb => "REVERB",
        }
    }

    /// Parameters of this module, in display order.
    pub fn params(self) -> &'static [FxParam] {
        match self {
            FxModule::Filter => &[
                FxParam::FilterMode,
                FxParam::FilterCutoff,
                FxParam::FilterReso,
            ],
            FxModule::Crusher => &[FxParam::CrushBits, FxParam::CrushDown, FxParam::CrushMix],
            FxModule::Delay => &[
                FxParam::DelayTime,
                FxParam::DelayMs,
                FxParam::DelayFeedback,
                FxParam::DelayDamp,
                FxParam::DelayMix,
                FxParam::DelayPingPong,
            ],
            FxModule::Reverb => &[
                FxParam::ReverbSize,
                FxParam::ReverbDamp,
                FxParam::ReverbPreDelay,
                FxParam::ReverbMix,
            ],
        }
    }
}

/// One adjustable rack parameter (used by the UI steppers and level bars).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxParam {
    FilterMode,
    FilterCutoff,
    FilterReso,
    CrushBits,
    CrushDown,
    CrushMix,
    DelayTime,
    DelayMs,
    DelayFeedback,
    DelayDamp,
    DelayMix,
    DelayPingPong,
    ReverbSize,
    ReverbDamp,
    ReverbPreDelay,
    ReverbMix,
}

impl FxParam {
    /// Every parameter in rack order (keyboard navigation order).
    pub const ALL: [FxParam; 16] = [
        FxParam::FilterMode,
        FxParam::FilterCutoff,
        FxParam::FilterReso,
        FxParam::CrushBits,
        FxParam::CrushDown,
        FxParam::CrushMix,
        FxParam::DelayTime,
        FxParam::DelayMs,
        FxParam::DelayFeedback,
        FxParam::DelayDamp,
        FxParam::DelayMix,
        FxParam::DelayPingPong,
        FxParam::ReverbSize,
        FxParam::ReverbDamp,
        FxParam::ReverbPreDelay,
        FxParam::ReverbMix,
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|&p| p == self).unwrap_or(0)
    }

    pub fn module(self) -> FxModule {
        match self {
            FxParam::FilterMode | FxParam::FilterCutoff | FxParam::FilterReso => FxModule::Filter,
            FxParam::CrushBits | FxParam::CrushDown | FxParam::CrushMix => FxModule::Crusher,
            FxParam::DelayTime
            | FxParam::DelayMs
            | FxParam::DelayFeedback
            | FxParam::DelayDamp
            | FxParam::DelayMix
            | FxParam::DelayPingPong => FxModule::Delay,
            FxParam::ReverbSize
            | FxParam::ReverbDamp
            | FxParam::ReverbPreDelay
            | FxParam::ReverbMix => FxModule::Reverb,
        }
    }

    /// Short row label (at most 6 characters).
    pub fn label(self) -> &'static str {
        match self {
            FxParam::FilterMode => "MODE",
            FxParam::FilterCutoff => "CUTOFF",
            FxParam::FilterReso => "RESO",
            FxParam::CrushBits => "BITS",
            FxParam::CrushDown => "RATE",
            FxParam::CrushMix => "MIX",
            FxParam::DelayTime => "TIME",
            FxParam::DelayMs => "FREE",
            FxParam::DelayFeedback => "FDBK",
            FxParam::DelayDamp => "DAMP",
            FxParam::DelayMix => "MIX",
            FxParam::DelayPingPong => "PING",
            FxParam::ReverbSize => "SIZE",
            FxParam::ReverbDamp => "DAMP",
            FxParam::ReverbPreDelay => "PRE",
            FxParam::ReverbMix => "MIX",
        }
    }

    /// Inclusive value range.
    pub fn range(self) -> (i32, i32) {
        match self {
            FxParam::FilterMode => (0, FILTER_MODES.len() as i32 - 1),
            FxParam::CrushBits => (1, 16),
            FxParam::CrushDown => (1, 32),
            FxParam::DelayTime => (0, DELAY_TIME_FREE as i32),
            FxParam::DelayMs => (DELAY_MS_MIN as i32, DELAY_MS_MAX as i32),
            FxParam::DelayFeedback => (0, DELAY_FEEDBACK_MAX as i32),
            FxParam::DelayPingPong => (0, 1),
            FxParam::ReverbPreDelay => (0, REVERB_PREDELAY_MAX_MS as i32),
            _ => (0, 100),
        }
    }

    /// Value change for one `-`/`+` click or Left/Right key press.
    pub fn step(self) -> i32 {
        match self {
            FxParam::DelayMs => 10,
            FxParam::FilterMode
            | FxParam::CrushBits
            | FxParam::CrushDown
            | FxParam::DelayTime
            | FxParam::DelayPingPong => 1,
            _ => 5,
        }
    }

    /// Discrete choice parameters are drawn as one segment per value.
    pub fn is_discrete(self) -> bool {
        matches!(
            self,
            FxParam::FilterMode | FxParam::DelayTime | FxParam::DelayPingPong
        )
    }

    pub fn get(self, s: &MasterFxSettings) -> i32 {
        match self {
            FxParam::FilterMode => s.filter_mode as i32,
            FxParam::FilterCutoff => s.filter_cutoff as i32,
            FxParam::FilterReso => s.filter_reso as i32,
            FxParam::CrushBits => s.crush_bits as i32,
            FxParam::CrushDown => s.crush_down as i32,
            FxParam::CrushMix => s.crush_mix as i32,
            FxParam::DelayTime => s.delay_time as i32,
            FxParam::DelayMs => s.delay_ms as i32,
            FxParam::DelayFeedback => s.delay_feedback as i32,
            FxParam::DelayDamp => s.delay_damp as i32,
            FxParam::DelayMix => s.delay_mix as i32,
            FxParam::DelayPingPong => s.delay_pingpong as i32,
            FxParam::ReverbSize => s.reverb_size as i32,
            FxParam::ReverbDamp => s.reverb_damp as i32,
            FxParam::ReverbPreDelay => s.reverb_predelay as i32,
            FxParam::ReverbMix => s.reverb_mix as i32,
        }
    }

    /// Set a value, clamped to [`FxParam::range`].
    pub fn set(self, s: &mut MasterFxSettings, value: i32) {
        let (lo, hi) = self.range();
        let v = value.clamp(lo, hi);
        match self {
            FxParam::FilterMode => s.filter_mode = v as u8,
            FxParam::FilterCutoff => s.filter_cutoff = v as u8,
            FxParam::FilterReso => s.filter_reso = v as u8,
            FxParam::CrushBits => s.crush_bits = v as u8,
            FxParam::CrushDown => s.crush_down = v as u8,
            FxParam::CrushMix => s.crush_mix = v as u8,
            FxParam::DelayTime => s.delay_time = v as u8,
            FxParam::DelayMs => s.delay_ms = v as u16,
            FxParam::DelayFeedback => s.delay_feedback = v as u8,
            FxParam::DelayDamp => s.delay_damp = v as u8,
            FxParam::DelayMix => s.delay_mix = v as u8,
            FxParam::DelayPingPong => s.delay_pingpong = v != 0,
            FxParam::ReverbSize => s.reverb_size = v as u8,
            FxParam::ReverbDamp => s.reverb_damp = v as u8,
            FxParam::ReverbPreDelay => s.reverb_predelay = v as u8,
            FxParam::ReverbMix => s.reverb_mix = v as u8,
        }
    }

    /// Position of the current value inside its range (0.0..=1.0).
    pub fn fraction(self, s: &MasterFxSettings) -> f32 {
        let (lo, hi) = self.range();
        if hi <= lo {
            return 0.0;
        }
        (self.get(s) - lo) as f32 / (hi - lo) as f32
    }

    /// Value for a click on segment `seg` of a `segments`-wide level bar
    /// (the last segment always selects the maximum).
    pub fn value_for_segment(self, seg: usize, segments: usize) -> i32 {
        let (lo, hi) = self.range();
        let segments = segments.max(1);
        let frac = (seg.min(segments - 1) + 1) as f32 / segments as f32;
        let raw = lo as f32 + frac * (hi - lo) as f32;
        let step = self.step().max(1) as f32;
        let snapped = if self.is_discrete() {
            raw.round()
        } else {
            (raw / step).round() * step
        };
        (snapped as i32).clamp(lo, hi)
    }

    /// Human readable value. `bpm` resolves tempo-synced delay times.
    pub fn display(self, s: &MasterFxSettings, bpm: u32) -> String {
        match self {
            FxParam::FilterMode => FILTER_MODES[(s.filter_mode as usize).min(2)].to_string(),
            FxParam::FilterCutoff => format_hz(cutoff_hz(s.filter_cutoff)),
            FxParam::FilterReso | FxParam::CrushMix | FxParam::DelayDamp => {
                format!("{}%", self.get(s))
            }
            FxParam::CrushBits => format!("{} bit", s.crush_bits),
            FxParam::CrushDown => {
                if s.crush_down <= 1 {
                    "FULL".to_string()
                } else {
                    format!("1/{}", s.crush_down)
                }
            }
            FxParam::DelayTime => {
                let label = DELAY_TIMES[(s.delay_time as usize).min(DELAY_TIMES.len() - 1)].0;
                let ms = (delay_seconds(s, bpm) * 1000.0).round() as u32;
                format!("{label} {ms}ms")
            }
            FxParam::DelayMs => format!("{}ms", s.delay_ms),
            FxParam::DelayFeedback => format!("{}%", s.delay_feedback),
            FxParam::DelayMix | FxParam::ReverbMix => format!("{}%", self.get(s)),
            FxParam::DelayPingPong => {
                if s.delay_pingpong {
                    "ON".to_string()
                } else {
                    "OFF".to_string()
                }
            }
            FxParam::ReverbSize | FxParam::ReverbDamp => format!("{}%", self.get(s)),
            FxParam::ReverbPreDelay => format!("{}ms", s.reverb_predelay),
        }
    }

    /// Whether the parameter currently has an audible effect (the free delay
    /// time only matters in FREE mode).
    pub fn relevant(self, s: &MasterFxSettings) -> bool {
        match self {
            FxParam::DelayMs => s.delay_time >= DELAY_TIME_FREE,
            _ => true,
        }
    }
}

/// Named starting points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FxPreset {
    Init,
    LoFi,
    DubDelay,
    BigHall,
    Telephone,
    EightBit,
}

impl FxPreset {
    pub const ALL: [FxPreset; 6] = [
        FxPreset::Init,
        FxPreset::LoFi,
        FxPreset::DubDelay,
        FxPreset::BigHall,
        FxPreset::Telephone,
        FxPreset::EightBit,
    ];

    pub fn label(self) -> &'static str {
        match self {
            FxPreset::Init => "INIT",
            FxPreset::LoFi => "LO-FI",
            FxPreset::DubDelay => "DUB DELAY",
            FxPreset::BigHall => "BIG HALL",
            FxPreset::Telephone => "TELEPHONE",
            FxPreset::EightBit => "8-BIT",
        }
    }

    pub fn settings(self) -> MasterFxSettings {
        let base = MasterFxSettings::default();
        match self {
            FxPreset::Init => base,
            FxPreset::LoFi => MasterFxSettings {
                filter_on: true,
                filter_mode: 0,
                filter_cutoff: 62,
                filter_reso: 25,
                crush_on: true,
                crush_bits: 10,
                crush_down: 3,
                crush_mix: 70,
                reverb_on: true,
                reverb_size: 35,
                reverb_damp: 70,
                reverb_predelay: 5,
                reverb_mix: 18,
                ..base
            },
            FxPreset::DubDelay => MasterFxSettings {
                filter_on: true,
                filter_mode: 1,
                filter_cutoff: 18,
                filter_reso: 10,
                delay_on: true,
                delay_time: 5,
                delay_feedback: 65,
                delay_damp: 55,
                delay_mix: 40,
                delay_pingpong: true,
                reverb_on: true,
                reverb_size: 55,
                reverb_damp: 50,
                reverb_predelay: 20,
                reverb_mix: 20,
                ..base
            },
            FxPreset::BigHall => MasterFxSettings {
                reverb_on: true,
                reverb_size: 90,
                reverb_damp: 35,
                reverb_predelay: 30,
                reverb_mix: 40,
                ..base
            },
            FxPreset::Telephone => MasterFxSettings {
                filter_on: true,
                filter_mode: 2,
                filter_cutoff: 50,
                filter_reso: 45,
                crush_on: true,
                crush_bits: 8,
                crush_down: 3,
                crush_mix: 60,
                ..base
            },
            FxPreset::EightBit => MasterFxSettings {
                crush_on: true,
                crush_bits: 5,
                crush_down: 6,
                crush_mix: 100,
                delay_on: true,
                delay_time: 4,
                delay_feedback: 30,
                delay_damp: 20,
                delay_mix: 25,
                ..base
            },
        }
    }
}

impl MasterFxSettings {
    pub fn module_on(&self, m: FxModule) -> bool {
        match m {
            FxModule::Filter => self.filter_on,
            FxModule::Crusher => self.crush_on,
            FxModule::Delay => self.delay_on,
            FxModule::Reverb => self.reverb_on,
        }
    }

    pub fn set_module_on(&mut self, m: FxModule, on: bool) {
        match m {
            FxModule::Filter => self.filter_on = on,
            FxModule::Crusher => self.crush_on = on,
            FxModule::Delay => self.delay_on = on,
            FxModule::Reverb => self.reverb_on = on,
        }
    }

    /// Any module switched on (regardless of the rack master switch).
    pub fn any_module_on(&self) -> bool {
        FxModule::ALL.iter().any(|&m| self.module_on(m))
    }

    /// The rack is enabled and at least one module is on: output is coloured.
    pub fn is_active(&self) -> bool {
        self.enabled && self.any_module_on()
    }

    /// Short label for the indicator, e.g. `FLT+DLY`.
    pub fn active_summary(&self) -> String {
        if !self.enabled {
            return "BYPASS".to_string();
        }
        let names = [
            (self.filter_on, "FLT"),
            (self.crush_on, "CRU"),
            (self.delay_on, "DLY"),
            (self.reverb_on, "REV"),
        ];
        let on: Vec<&str> = names.iter().filter(|(o, _)| *o).map(|(_, n)| *n).collect();
        if on.is_empty() {
            "ALL OFF".to_string()
        } else {
            on.join("+")
        }
    }

    pub fn matching_preset(&self) -> Option<FxPreset> {
        FxPreset::ALL.into_iter().find(|p| p.settings() == *self)
    }

    /// Clamp every field into its valid range.
    pub fn sanitized(mut self) -> Self {
        for p in FxParam::ALL {
            let v = p.get(&self);
            p.set(&mut self, v);
        }
        self
    }

    /// Compact binary form stored in `.loomtrak` projects.
    pub fn to_bytes(&self) -> Vec<u8> {
        let b = |v: bool| v as u8;
        let mut out = Vec::with_capacity(SETTINGS_LEN);
        out.push(SETTINGS_VERSION);
        out.push(b(self.enabled));
        out.push(b(self.filter_on));
        out.push(self.filter_mode);
        out.push(self.filter_cutoff);
        out.push(self.filter_reso);
        out.push(b(self.crush_on));
        out.push(self.crush_bits);
        out.push(self.crush_down);
        out.push(self.crush_mix);
        out.push(b(self.delay_on));
        out.push(self.delay_time);
        out.extend_from_slice(&self.delay_ms.to_le_bytes());
        out.push(self.delay_feedback);
        out.push(self.delay_damp);
        out.push(self.delay_mix);
        out.push(b(self.delay_pingpong));
        out.push(b(self.reverb_on));
        out.push(self.reverb_size);
        out.push(self.reverb_damp);
        out.push(self.reverb_predelay);
        out.push(self.reverb_mix);
        debug_assert_eq!(out.len(), SETTINGS_LEN);
        out
    }

    /// Parse [`MasterFxSettings::to_bytes`] output. Unknown versions or short
    /// data return `None`; values are clamped into range.
    pub fn from_bytes(data: &[u8]) -> Option<Self> {
        if data.len() < SETTINGS_LEN || data[0] != SETTINGS_VERSION {
            return None;
        }
        let d = &data[1..];
        let s = MasterFxSettings {
            enabled: d[0] != 0,
            filter_on: d[1] != 0,
            filter_mode: d[2],
            filter_cutoff: d[3],
            filter_reso: d[4],
            crush_on: d[5] != 0,
            crush_bits: d[6],
            crush_down: d[7],
            crush_mix: d[8],
            delay_on: d[9] != 0,
            delay_time: d[10],
            delay_ms: u16::from_le_bytes([d[11], d[12]]),
            delay_feedback: d[13],
            delay_damp: d[14],
            delay_mix: d[15],
            delay_pingpong: d[16] != 0,
            reverb_on: d[17] != 0,
            reverb_size: d[18],
            reverb_damp: d[19],
            reverb_predelay: d[20],
            reverb_mix: d[21],
        };
        Some(s.sanitized())
    }
}

/// Cutoff frequency for a 0..=100 step: 20 Hz * 1000^(v/100).
pub fn cutoff_hz(step: u8) -> f32 {
    20.0 * 1000f32.powf(step.min(100) as f32 / 100.0)
}

fn format_hz(hz: f32) -> String {
    if hz >= 10_000.0 {
        format!("{:.0}k", hz / 1000.0)
    } else if hz >= 1000.0 {
        format!("{:.1}k", hz / 1000.0)
    } else {
        format!("{:.0}Hz", hz)
    }
}

/// Delay length in seconds for the current settings and song tempo
/// (one beat = one quarter note = 60 / BPM seconds).
pub fn delay_seconds(s: &MasterFxSettings, bpm: u32) -> f32 {
    let idx = (s.delay_time as usize).min(DELAY_TIMES.len() - 1);
    let secs = if idx == DELAY_TIME_FREE as usize {
        s.delay_ms.clamp(DELAY_MS_MIN, DELAY_MS_MAX) as f32 / 1000.0
    } else {
        DELAY_TIMES[idx].1 * 60.0 / bpm.max(1) as f32
    };
    secs.min(DELAY_MAX_SECONDS - 0.01)
}

/// Rough reverb decay time (RT60, seconds) for the size setting, from the
/// average comb delay and feedback (damping shortens the highs further).
pub fn reverb_decay_seconds(s: &MasterFxSettings) -> f32 {
    let size = s.reverb_size.min(100) as f32 / 100.0;
    let feedback = 0.7 + 0.28 * size;
    let avg_comb = COMB_TUNING.iter().sum::<usize>() as f32 / COMB_TUNING.len() as f32 / 44_100.0;
    -3.0 * avg_comb / feedback.log10()
}

/// Equal-level dry/wet balance: 0 = dry only, 50 = both full, 100 = wet only.
#[inline]
fn balance(mix: f32) -> (f32, f32) {
    ((2.0 * (1.0 - mix)).min(1.0), (2.0 * mix).min(1.0))
}

#[inline]
fn flush(v: f32) -> f32 {
    if v.abs() < 1e-20 {
        0.0
    } else {
        v
    }
}

#[inline]
fn step_ramp(ramp: &mut f32, on: bool, step: f32) {
    if on {
        if *ramp < 1.0 {
            *ramp = (*ramp + step).min(1.0);
        }
    } else if *ramp > 0.0 {
        *ramp = (*ramp - step).max(0.0);
    }
}

/// Signed `bits`-bit quantiser: exactly 2^bits output levels
/// (two's-complement steps `-2^(b-1) .. 2^(b-1)-1`, scaled to -1..1).
#[inline]
pub fn quantize(x: f32, bits: u8) -> f32 {
    let half = (1u32 << (bits.clamp(1, 16) - 1)) as f32;
    (x * half).round().clamp(-half, half - 1.0) / half
}

// ---------------------------------------------------------------------------
// Filter
// ---------------------------------------------------------------------------

struct FilterStage {
    on: bool,
    ramp: f32,
    cut_target: f32,
    cut: f32,
    k_target: f32,
    k: f32,
    mode_target: [f32; 3],
    mode_w: [f32; 3],
    last_cut: f32,
    last_k: f32,
    a1: f32,
    a2: f32,
    a3: f32,
    ic1: [f32; 2],
    ic2: [f32; 2],
}

impl FilterStage {
    fn new() -> Self {
        Self {
            on: false,
            ramp: 0.0,
            cut_target: 10.0,
            cut: 10.0,
            k_target: 1.0,
            k: 1.0,
            mode_target: [1.0, 0.0, 0.0],
            mode_w: [1.0, 0.0, 0.0],
            last_cut: f32::NAN,
            last_k: f32::NAN,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            ic1: [0.0; 2],
            ic2: [0.0; 2],
        }
    }

    fn reset(&mut self) {
        self.ic1 = [0.0; 2];
        self.ic2 = [0.0; 2];
    }

    fn settle(&mut self) {
        self.cut = self.cut_target;
        self.k = self.k_target;
        self.mode_w = self.mode_target;
        self.ramp = if self.on { 1.0 } else { 0.0 };
    }

    fn coefficients(&mut self, rate: f32) {
        if self.cut == self.last_cut && self.k == self.last_k {
            return;
        }
        self.last_cut = self.cut;
        self.last_k = self.k;
        let hz = self.cut.exp2().clamp(10.0, rate * 0.45);
        let g = (PI * hz / rate).tan();
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32, rate: f32, smooth: f32, ramp_step: f32) -> (f32, f32) {
        step_ramp(&mut self.ramp, self.on, ramp_step);
        self.cut += (self.cut_target - self.cut) * smooth;
        if (self.cut_target - self.cut).abs() < 1e-5 {
            self.cut = self.cut_target;
        }
        self.k += (self.k_target - self.k) * smooth;
        if (self.k_target - self.k).abs() < 1e-6 {
            self.k = self.k_target;
        }
        for (w, &t) in self.mode_w.iter_mut().zip(self.mode_target.iter()) {
            *w += (t - *w) * smooth;
            if (t - *w).abs() < 1e-6 {
                *w = t;
            }
        }
        self.coefficients(rate);
        let mut out = [l, r];
        for (c, v) in out.iter_mut().enumerate() {
            let v0 = *v;
            let v3 = v0 - self.ic2[c];
            let v1 = self.a1 * self.ic1[c] + self.a2 * v3;
            let v2 = self.ic2[c] + self.a2 * self.ic1[c] + self.a3 * v3;
            self.ic1[c] = flush(2.0 * v1 - self.ic1[c]);
            self.ic2[c] = flush(2.0 * v2 - self.ic2[c]);
            let lp = v2;
            let bp = v1 * self.k;
            let hp = v0 - self.k * v1 - v2;
            let y = self.mode_w[0] * lp + self.mode_w[1] * hp + self.mode_w[2] * bp;
            *v = v0 + (y - v0) * self.ramp;
        }
        (out[0], out[1])
    }
}

// ---------------------------------------------------------------------------
// Bitcrusher
// ---------------------------------------------------------------------------

struct CrushStage {
    on: bool,
    ramp: f32,
    bits: u8,
    down: u32,
    mix_target: f32,
    mix: f32,
    counter: u32,
    held: [f32; 2],
}

impl CrushStage {
    fn new() -> Self {
        Self {
            on: false,
            ramp: 0.0,
            bits: 16,
            down: 1,
            mix_target: 1.0,
            mix: 1.0,
            counter: 0,
            held: [0.0; 2],
        }
    }

    fn reset(&mut self) {
        self.counter = 0;
        self.held = [0.0; 2];
    }

    fn settle(&mut self) {
        self.mix = self.mix_target;
        self.ramp = if self.on { 1.0 } else { 0.0 };
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32, smooth: f32, ramp_step: f32) -> (f32, f32) {
        step_ramp(&mut self.ramp, self.on, ramp_step);
        self.mix += (self.mix_target - self.mix) * smooth;
        if self.counter == 0 {
            self.held = [quantize(l, self.bits), quantize(r, self.bits)];
        }
        self.counter += 1;
        if self.counter >= self.down {
            self.counter = 0;
        }
        let amt = self.mix * self.ramp;
        if amt >= 1.0 {
            return (self.held[0], self.held[1]);
        }
        (l + (self.held[0] - l) * amt, r + (self.held[1] - r) * amt)
    }
}

// ---------------------------------------------------------------------------
// Delay
// ---------------------------------------------------------------------------

struct DelayStage {
    on: bool,
    ramp: f32,
    buf_l: Vec<f32>,
    buf_r: Vec<f32>,
    write: usize,
    delay_target: f32,
    delay: f32,
    snap: bool,
    fb_target: f32,
    fb: f32,
    damp_coef: f32,
    lp: [f32; 2],
    mix_target: f32,
    mix: f32,
    pingpong: bool,
    glide: f32,
}

impl DelayStage {
    fn new() -> Self {
        Self {
            on: false,
            ramp: 0.0,
            buf_l: Vec::new(),
            buf_r: Vec::new(),
            write: 0,
            delay_target: 1.0,
            delay: 1.0,
            snap: true,
            fb_target: 0.0,
            fb: 0.0,
            damp_coef: 1.0,
            lp: [0.0; 2],
            mix_target: 0.0,
            mix: 0.0,
            pingpong: false,
            glide: 0.001,
        }
    }

    fn configure(&mut self, rate: f32) {
        let len = (DELAY_MAX_SECONDS * rate) as usize + 4;
        self.buf_l = vec![0.0; len];
        self.buf_r = vec![0.0; len];
        // ~60 ms glide when the delay time changes (tempo or setting).
        self.glide = 1.0 - (-1.0 / (0.06 * rate)).exp();
        self.reset();
    }

    fn reset(&mut self) {
        self.buf_l.fill(0.0);
        self.buf_r.fill(0.0);
        self.write = 0;
        self.lp = [0.0; 2];
        self.snap = true;
    }

    fn settle(&mut self) {
        self.delay = self.delay_target;
        self.fb = self.fb_target;
        self.mix = self.mix_target;
        self.ramp = if self.on { 1.0 } else { 0.0 };
    }

    #[inline]
    fn read(buf: &[f32], pos: f32) -> f32 {
        let len = buf.len();
        let i0 = pos as usize % len;
        let frac = pos - pos.floor();
        let i1 = (i0 + 1) % len;
        buf[i0] + (buf[i1] - buf[i0]) * frac
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32, smooth: f32, ramp_step: f32) -> (f32, f32) {
        let len = self.buf_l.len();
        if len < 4 {
            return (l, r);
        }
        step_ramp(&mut self.ramp, self.on, ramp_step);
        if self.snap {
            self.delay = self.delay_target;
            self.snap = false;
        } else {
            self.delay += (self.delay_target - self.delay) * self.glide;
        }
        self.fb += (self.fb_target - self.fb) * smooth;
        self.mix += (self.mix_target - self.mix) * smooth;
        let d = self.delay.clamp(1.0, (len - 2) as f32);
        let mut rp = self.write as f32 - d;
        if rp < 0.0 {
            rp += len as f32;
        }
        let dl = Self::read(&self.buf_l, rp);
        let dr = Self::read(&self.buf_r, rp);
        self.lp[0] = flush(self.lp[0] + (dl - self.lp[0]) * self.damp_coef);
        self.lp[1] = flush(self.lp[1] + (dr - self.lp[1]) * self.damp_coef);
        let fl = self.lp[0] * self.fb;
        let fr = self.lp[1] * self.fb;
        let (wl, wr) = if self.pingpong {
            ((l + r) * 0.5 + fr, fl)
        } else {
            (l + fl, r + fr)
        };
        self.buf_l[self.write] = flush(wl.clamp(-4.0, 4.0));
        self.buf_r[self.write] = flush(wr.clamp(-4.0, 4.0));
        self.write += 1;
        if self.write >= len {
            self.write = 0;
        }
        let (dry_g, wet_g) = balance(self.mix);
        let yl = l * dry_g + dl * wet_g;
        let yr = r * dry_g + dr * wet_g;
        (l + (yl - l) * self.ramp, r + (yr - r) * self.ramp)
    }
}

// ---------------------------------------------------------------------------
// Reverb (Freeverb topology)
// ---------------------------------------------------------------------------

const COMB_TUNING: [usize; 8] = [1116, 1188, 1277, 1356, 1422, 1491, 1557, 1617];
const ALLPASS_TUNING: [usize; 4] = [556, 441, 341, 225];
const STEREO_SPREAD: usize = 23;
const REVERB_INPUT_GAIN: f32 = 0.015;

struct Comb {
    buf: Vec<f32>,
    idx: usize,
    store: f32,
}

impl Comb {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
            store: 0.0,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
        self.store = 0.0;
    }

    #[inline]
    fn process(&mut self, input: f32, feedback: f32, damp1: f32, damp2: f32) -> f32 {
        let out = self.buf[self.idx];
        self.store = flush(out * damp2 + self.store * damp1);
        self.buf[self.idx] = flush(input + self.store * feedback);
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }
}

struct Allpass {
    buf: Vec<f32>,
    idx: usize,
}

impl Allpass {
    fn new(len: usize) -> Self {
        Self {
            buf: vec![0.0; len.max(1)],
            idx: 0,
        }
    }

    fn reset(&mut self) {
        self.buf.fill(0.0);
        self.idx = 0;
    }

    #[inline]
    fn process(&mut self, input: f32) -> f32 {
        let buffered = self.buf[self.idx];
        let out = buffered - input;
        self.buf[self.idx] = flush(input + buffered * 0.5);
        self.idx += 1;
        if self.idx >= self.buf.len() {
            self.idx = 0;
        }
        out
    }
}

struct ReverbStage {
    on: bool,
    ramp: f32,
    combs_l: Vec<Comb>,
    combs_r: Vec<Comb>,
    ap_l: Vec<Allpass>,
    ap_r: Vec<Allpass>,
    pre: Vec<f32>,
    pre_write: usize,
    pre_len: usize,
    fb_target: f32,
    fb: f32,
    damp_target: f32,
    damp: f32,
    mix_target: f32,
    mix: f32,
    /// Output gain that keeps the wet level roughly constant across sizes.
    wet_scale_target: f32,
    wet_scale: f32,
}

impl ReverbStage {
    fn new() -> Self {
        Self {
            on: false,
            ramp: 0.0,
            combs_l: Vec::new(),
            combs_r: Vec::new(),
            ap_l: Vec::new(),
            ap_r: Vec::new(),
            pre: Vec::new(),
            pre_write: 0,
            pre_len: 0,
            fb_target: 0.84,
            fb: 0.84,
            damp_target: 0.2,
            damp: 0.2,
            mix_target: 0.0,
            mix: 0.0,
            wet_scale_target: 1.0,
            wet_scale: 1.0,
        }
    }

    fn configure(&mut self, rate: f32) {
        let scale = rate / 44_100.0;
        let sz = |n: usize| ((n as f32 * scale).round() as usize).max(1);
        self.combs_l = COMB_TUNING.iter().map(|&n| Comb::new(sz(n))).collect();
        self.combs_r = COMB_TUNING
            .iter()
            .map(|&n| Comb::new(sz(n + STEREO_SPREAD)))
            .collect();
        self.ap_l = ALLPASS_TUNING
            .iter()
            .map(|&n| Allpass::new(sz(n)))
            .collect();
        self.ap_r = ALLPASS_TUNING
            .iter()
            .map(|&n| Allpass::new(sz(n + STEREO_SPREAD)))
            .collect();
        let pre_len = (REVERB_PREDELAY_MAX_MS as f32 / 1000.0 * rate) as usize + 2;
        self.pre = vec![0.0; pre_len];
        self.reset();
    }

    fn reset(&mut self) {
        for c in self.combs_l.iter_mut().chain(self.combs_r.iter_mut()) {
            c.reset();
        }
        for a in self.ap_l.iter_mut().chain(self.ap_r.iter_mut()) {
            a.reset();
        }
        self.pre.fill(0.0);
        self.pre_write = 0;
    }

    fn settle(&mut self) {
        self.fb = self.fb_target;
        self.damp = self.damp_target;
        self.mix = self.mix_target;
        self.wet_scale = self.wet_scale_target;
        self.ramp = if self.on { 1.0 } else { 0.0 };
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32, smooth: f32, ramp_step: f32) -> (f32, f32) {
        if self.pre.len() < 2 || self.combs_l.is_empty() {
            return (l, r);
        }
        step_ramp(&mut self.ramp, self.on, ramp_step);
        self.fb += (self.fb_target - self.fb) * smooth;
        self.damp += (self.damp_target - self.damp) * smooth;
        self.mix += (self.mix_target - self.mix) * smooth;
        self.wet_scale += (self.wet_scale_target - self.wet_scale) * smooth;
        let input = (l + r) * REVERB_INPUT_GAIN;
        let plen = self.pre.len();
        self.pre[self.pre_write] = input;
        let delayed = if self.pre_len == 0 {
            input
        } else {
            self.pre[(self.pre_write + plen - self.pre_len.min(plen - 1)) % plen]
        };
        self.pre_write += 1;
        if self.pre_write >= plen {
            self.pre_write = 0;
        }
        let damp1 = self.damp;
        let damp2 = 1.0 - damp1;
        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        for c in self.combs_l.iter_mut() {
            out_l += c.process(delayed, self.fb, damp1, damp2);
        }
        for c in self.combs_r.iter_mut() {
            out_r += c.process(delayed, self.fb, damp1, damp2);
        }
        for a in self.ap_l.iter_mut() {
            out_l = a.process(out_l);
        }
        for a in self.ap_r.iter_mut() {
            out_r = a.process(out_r);
        }
        let (dry_g, wet_g) = balance(self.mix);
        let wet_g = wet_g * self.wet_scale;
        let yl = l * dry_g + out_l * wet_g;
        let yr = r * dry_g + out_r * wet_g;
        (l + (yl - l) * self.ramp, r + (yr - r) * self.ramp)
    }
}

// ---------------------------------------------------------------------------
// Rack
// ---------------------------------------------------------------------------

/// Realtime master FX processor. Create once per engine; call
/// [`MasterFx::set_settings`] / [`MasterFx::set_bpm`] when values change and
/// [`MasterFx::process`] per stereo frame.
pub struct MasterFx {
    settings: MasterFxSettings,
    rate: f32,
    bpm: u32,
    smooth: f32,
    ramp_step: f32,
    rack_ramp: f32,
    filter: FilterStage,
    crush: CrushStage,
    delay: DelayStage,
    reverb: ReverbStage,
    /// Delay/reverb processed audio since the last reset (a tail may ring).
    ringing: bool,
    /// Consecutive near-silent output frames while only a tail is rendered.
    silent_frames: u64,
}

impl MasterFx {
    pub fn new(sample_rate: u32) -> Self {
        let mut fx = Self {
            settings: MasterFxSettings::default(),
            rate: 44_100.0,
            bpm: 125,
            smooth: 0.0,
            ramp_step: 1.0,
            rack_ramp: 1.0,
            filter: FilterStage::new(),
            crush: CrushStage::new(),
            delay: DelayStage::new(),
            reverb: ReverbStage::new(),
            ringing: false,
            silent_frames: 0,
        };
        fx.configure(sample_rate);
        fx
    }

    /// (Re)allocate buffers for a new mix rate. Not realtime-safe: call it
    /// outside the audio callback (e.g. when the output device changes).
    pub fn configure(&mut self, sample_rate: u32) {
        let rate = sample_rate.max(8000) as f32;
        self.rate = rate;
        // ~20 ms parameter smoothing and ~12 ms on/off crossfades.
        self.smooth = 1.0 - (-1.0 / (0.02 * rate)).exp();
        self.ramp_step = 1.0 / (0.012 * rate);
        self.delay.configure(rate);
        self.reverb.configure(rate);
        self.filter.reset();
        self.crush.reset();
        self.ringing = false;
        self.update_targets();
        self.settle();
    }

    pub fn settings(&self) -> MasterFxSettings {
        self.settings
    }

    pub fn set_settings(&mut self, settings: MasterFxSettings) {
        let settings = settings.sanitized();
        if settings != self.settings {
            self.settings = settings;
            self.update_targets();
        }
    }

    /// Follow the song tempo for synced delay times.
    pub fn set_bpm(&mut self, bpm: u32) {
        let bpm = bpm.max(1);
        if bpm != self.bpm {
            self.bpm = bpm;
            self.update_targets();
        }
    }

    /// True when the rack is enabled and at least one module is on.
    pub fn is_active(&self) -> bool {
        self.settings.is_active()
    }

    /// True while a delay/reverb tail may still be sounding.
    pub fn ringing(&self) -> bool {
        self.ringing
    }

    /// Longest time (frames) between an input and its first delayed
    /// response: a tail can only be declared finished after this much
    /// silence, or a pending echo or pre-delayed reverb would be cut off.
    pub fn tail_latency_frames(&self) -> u64 {
        let mut frames = 0.0f32;
        if self.delay.on || self.delay.ramp > 0.0 {
            frames = frames.max(self.delay.delay_target.max(self.delay.delay));
        }
        if self.reverb.on || self.reverb.ramp > 0.0 {
            let comb = self
                .reverb
                .combs_r
                .iter()
                .map(|c| c.buf.len())
                .max()
                .unwrap_or(0);
            let ap: usize = self.reverb.ap_r.iter().map(|a| a.buf.len()).sum();
            frames = frames.max((self.reverb.pre_len + comb + ap) as f32);
        }
        (frames + 0.1 * self.rate) as u64
    }

    /// Feed the output peak of a block rendered while only an FX tail is
    /// sounding. Once the output stayed below `threshold` for longer than
    /// [`MasterFx::tail_latency_frames`], the tail is finished and cleared.
    pub fn note_tail_block(&mut self, peak: f32, frames: usize, threshold: f32) {
        if peak >= threshold {
            self.silent_frames = 0;
            return;
        }
        self.silent_frames += frames as u64;
        if self.silent_frames > self.tail_latency_frames() {
            self.reset();
        }
    }

    /// Clear all FX memory (delay lines, reverb tails, filter state) and jump
    /// smoothed values straight to their targets. Used on stop / new song.
    pub fn reset(&mut self) {
        self.filter.reset();
        self.crush.reset();
        if self.ringing {
            self.delay.reset();
            self.reverb.reset();
        }
        self.delay.snap = true;
        self.ringing = false;
        self.silent_frames = 0;
        self.settle();
    }

    /// Jump every smoothed parameter and on/off crossfade to its target.
    pub fn settle(&mut self) {
        self.filter.settle();
        self.crush.settle();
        self.delay.settle();
        self.reverb.settle();
        self.rack_ramp = if self.settings.enabled { 1.0 } else { 0.0 };
    }

    fn update_targets(&mut self) {
        let s = self.settings;
        // Filter.
        self.filter.on = s.filter_on;
        self.filter.cut_target = cutoff_hz(s.filter_cutoff).log2();
        let reso = s.filter_reso.min(100) as f32 / 100.0;
        let q = 0.5 + reso * reso * 15.5;
        self.filter.k_target = 1.0 / q;
        let mut mode = [0.0; 3];
        mode[(s.filter_mode as usize).min(2)] = 1.0;
        self.filter.mode_target = mode;
        // Crusher.
        self.crush.on = s.crush_on;
        self.crush.bits = s.crush_bits.clamp(1, 16);
        self.crush.down = s.crush_down.clamp(1, 32) as u32;
        if self.crush.counter >= self.crush.down {
            self.crush.counter = 0;
        }
        self.crush.mix_target = s.crush_mix.min(100) as f32 / 100.0;
        // Delay.
        self.delay.on = s.delay_on;
        self.delay.delay_target = (delay_seconds(&s, self.bpm) * self.rate).max(1.0);
        self.delay.fb_target = s.delay_feedback.min(DELAY_FEEDBACK_MAX) as f32 / 100.0;
        self.delay.damp_coef = if s.delay_damp == 0 {
            1.0
        } else {
            let t = s.delay_damp.min(100) as f32 / 100.0;
            let hz = (16_000.0 * (800.0f32 / 16_000.0).powf(t)).min(self.rate * 0.45);
            1.0 - (-2.0 * PI * hz / self.rate).exp()
        };
        self.delay.mix_target = s.delay_mix.min(100) as f32 / 100.0;
        self.delay.pingpong = s.delay_pingpong;
        // Reverb.
        self.reverb.on = s.reverb_on;
        let size = s.reverb_size.min(100) as f32 / 100.0;
        self.reverb.fb_target = 0.7 + 0.28 * size;
        // Bigger rooms build up more energy; trim so a sustained signal's
        // wet level stays close to the dry level at every size.
        self.reverb.wet_scale_target = 1.5 / (1.0 + 0.9 * size);
        self.reverb.damp_target = 0.4 * (s.reverb_damp.min(100) as f32 / 100.0);
        self.reverb.pre_len = (s.reverb_predelay.min(REVERB_PREDELAY_MAX_MS) as f32 / 1000.0
            * self.rate)
            .round() as usize;
        self.reverb.mix_target = s.reverb_mix.min(100) as f32 / 100.0;
    }

    /// Process one stereo frame. Returns the input untouched (bit-exact) when
    /// the rack is bypassed or every module is off and fully faded out.
    #[inline]
    pub fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        let enabled = self.settings.enabled;
        if !enabled && self.rack_ramp <= 0.0 {
            return (l, r);
        }
        let f_live = self.filter.on || self.filter.ramp > 0.0;
        let c_live = self.crush.on || self.crush.ramp > 0.0;
        let d_live = self.delay.on || self.delay.ramp > 0.0;
        let r_live = self.reverb.on || self.reverb.ramp > 0.0;
        if !(f_live || c_live || d_live || r_live) {
            self.rack_ramp = if enabled { 1.0 } else { 0.0 };
            return (l, r);
        }
        step_ramp(&mut self.rack_ramp, enabled, self.ramp_step);
        let (smooth, ramp_step, rate) = (self.smooth, self.ramp_step, self.rate);
        let (mut x, mut y) = (l, r);
        if f_live {
            (x, y) = self.filter.process(x, y, rate, smooth, ramp_step);
            if !self.filter.on && self.filter.ramp <= 0.0 {
                self.filter.reset();
            }
        }
        if c_live {
            (x, y) = self.crush.process(x, y, smooth, ramp_step);
            if !self.crush.on && self.crush.ramp <= 0.0 {
                self.crush.reset();
            }
        }
        if x != 0.0 || y != 0.0 {
            self.silent_frames = 0;
        }
        if d_live {
            (x, y) = self.delay.process(x, y, smooth, ramp_step);
            self.ringing = true;
            if !self.delay.on && self.delay.ramp <= 0.0 {
                self.delay.reset();
            }
        }
        if r_live {
            (x, y) = self.reverb.process(x, y, smooth, ramp_step);
            self.ringing = true;
            if !self.reverb.on && self.reverb.ramp <= 0.0 {
                self.reverb.reset();
            }
        }
        if !x.is_finite() || !y.is_finite() {
            // Defensive: never let a numerical accident latch the bus.
            self.reset_buffers();
            return (l, r);
        }
        if self.rack_ramp >= 1.0 {
            (x, y)
        } else {
            let out = (l + (x - l) * self.rack_ramp, r + (y - r) * self.rack_ramp);
            if !enabled && self.rack_ramp <= 0.0 {
                self.reset_buffers();
            }
            out
        }
    }

    fn reset_buffers(&mut self) {
        self.filter.reset();
        self.crush.reset();
        self.delay.reset();
        self.reverb.reset();
        self.ringing = false;
        self.silent_frames = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: u32 = 48_000;

    fn settled(s: MasterFxSettings) -> MasterFx {
        let mut fx = MasterFx::new(RATE);
        fx.set_settings(s);
        fx.settle();
        fx
    }

    fn noise(n: usize) -> Vec<f32> {
        let mut seed = 0x1234_5678u32;
        (0..n)
            .map(|_| {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                (seed as f32 / u32::MAX as f32) * 2.0 - 1.0
            })
            .collect()
    }

    fn sine_rms(fx: &mut MasterFx, hz: f32) -> f32 {
        let n = RATE as usize / 2;
        let mut acc = 0.0f64;
        let mut cnt = 0;
        for i in 0..n {
            let v = (2.0 * PI * hz * i as f32 / RATE as f32).sin() * 0.5;
            let (l, _) = fx.process(v, v);
            if i > n / 2 {
                acc += (l * l) as f64;
                cnt += 1;
            }
        }
        (acc / cnt as f64).sqrt() as f32
    }

    #[test]
    fn bypassed_rack_is_bit_exact_passthrough() {
        let input = noise(4096);
        // Default: rack on, every module off.
        let mut fx = MasterFx::new(RATE);
        for (i, &v) in input.iter().enumerate() {
            let w = input[(i * 7) % input.len()];
            assert_eq!(fx.process(v, w), (v, w));
        }
        // Rack bypassed with modules on.
        let s = MasterFxSettings {
            enabled: false,
            ..FxPreset::DubDelay.settings()
        };
        let mut fx = settled(s);
        for &v in &input {
            let (l, r) = fx.process(v, -v);
            assert_eq!(l.to_bits(), v.to_bits());
            assert_eq!(r.to_bits(), (-v).to_bits());
        }
        assert!(!fx.ringing());
    }

    #[test]
    fn filter_attenuates_out_of_band_sines() {
        let lp = MasterFxSettings {
            filter_on: true,
            filter_mode: 0,
            filter_cutoff: 37, // ~260 Hz
            filter_reso: 10,
            ..MasterFxSettings::default()
        };
        let pass = sine_rms(&mut settled(lp), 60.0);
        let stop = sine_rms(&mut settled(lp), 8000.0);
        assert!(pass > 0.3, "LP should pass 60 Hz: {pass}");
        assert!(stop < pass * 0.02, "LP should cut 8 kHz: {stop} vs {pass}");

        let hp = MasterFxSettings {
            filter_mode: 1,
            filter_cutoff: 70, // ~3.5 kHz
            ..lp
        };
        let pass = sine_rms(&mut settled(hp), 12000.0);
        let stop = sine_rms(&mut settled(hp), 100.0);
        assert!(pass > 0.3, "HP should pass 12 kHz: {pass}");
        assert!(stop < pass * 0.01, "HP should cut 100 Hz: {stop} vs {pass}");

        let bp = MasterFxSettings {
            filter_mode: 2,
            filter_cutoff: 53, // ~1 kHz
            filter_reso: 40,
            ..lp
        };
        let centre = sine_rms(&mut settled(bp), cutoff_hz(53));
        let low = sine_rms(&mut settled(bp), 50.0);
        let high = sine_rms(&mut settled(bp), 15000.0);
        assert!(centre > 0.3, "BP should pass its centre: {centre}");
        assert!(low < centre * 0.1 && high < centre * 0.1);
    }

    #[test]
    fn filter_sweep_is_smooth() {
        let mut s = MasterFxSettings {
            filter_on: true,
            filter_cutoff: 90,
            ..MasterFxSettings::default()
        };
        let mut fx = settled(s);
        let mut prev = 0.0f32;
        let mut max_jump = 0.0f32;
        for i in 0..RATE as usize {
            if i == RATE as usize / 4 {
                s.filter_cutoff = 10;
                s.filter_mode = 1;
                fx.set_settings(s);
            }
            let v = (2.0 * PI * 220.0 * i as f32 / RATE as f32).sin() * 0.5;
            let (l, _) = fx.process(v, v);
            if i > 0 {
                max_jump = max_jump.max((l - prev).abs());
            }
            prev = l;
        }
        // A 220 Hz sine at 0.5 moves at most ~0.0145 per sample.
        assert!(max_jump < 0.05, "cutoff/mode change clicked: {max_jump}");
    }

    #[test]
    fn crusher_quantizes_to_expected_levels() {
        for bits in [1u8, 2, 3, 4, 6, 8] {
            let s = MasterFxSettings {
                crush_on: true,
                crush_bits: bits,
                crush_down: 1,
                crush_mix: 100,
                ..MasterFxSettings::default()
            };
            let mut fx = settled(s);
            let mut levels: Vec<i64> = Vec::new();
            let n = 20_000;
            for i in 0..=n {
                let v = -1.0 + 2.0 * i as f32 / n as f32;
                let (l, _) = fx.process(v, v);
                let key = (l as f64 * 1e6).round() as i64;
                if !levels.contains(&key) {
                    levels.push(key);
                }
            }
            assert_eq!(levels.len(), 1usize << bits, "{bits}-bit level count");
        }
        assert_eq!(quantize(0.0, 8), 0.0);
        assert_eq!(quantize(1.0, 4), 7.0 / 8.0);
        assert_eq!(quantize(-1.0, 4), -1.0);
    }

    #[test]
    fn crusher_downsample_holds_samples() {
        let s = MasterFxSettings {
            crush_on: true,
            crush_bits: 16,
            crush_down: 4,
            crush_mix: 100,
            ..MasterFxSettings::default()
        };
        let mut fx = settled(s);
        let out: Vec<f32> = noise(64).iter().map(|&v| fx.process(v, v).0).collect();
        for chunk in out.chunks(4) {
            assert!(chunk.iter().all(|&v| v == chunk[0]), "held: {chunk:?}");
        }
        assert_ne!(out[0], out[4]);
    }

    fn impulse_response(s: MasterFxSettings, bpm: u32, n: usize) -> Vec<(f32, f32)> {
        let mut fx = MasterFx::new(RATE);
        fx.set_bpm(bpm);
        fx.set_settings(s);
        fx.settle();
        (0..n)
            .map(|i| {
                let v = if i == 0 { 1.0 } else { 0.0 };
                fx.process(v, v)
            })
            .collect()
    }

    #[test]
    fn delay_echo_lands_on_the_tempo_grid() {
        let base = MasterFxSettings {
            delay_on: true,
            delay_feedback: 50,
            delay_damp: 0,
            delay_mix: 100,
            ..MasterFxSettings::default()
        };
        // 120 BPM: a quarter note is 0.5 s = 24000 frames at 48 kHz.
        for (idx, expect) in [(7u8, 24_000usize), (5, 18_000), (4, 12_000), (1, 6_000)] {
            let s = MasterFxSettings {
                delay_time: idx,
                ..base
            };
            let ir = impulse_response(s, 120, expect * 2 + 10);
            assert!(ir[0].0.abs() < 1e-6, "mix 100 removes the dry signal");
            let first = ir.iter().position(|v| v.0.abs() > 0.1).unwrap();
            assert_eq!(
                first, expect,
                "first echo for {}",
                DELAY_TIMES[idx as usize].0
            );
            assert!((ir[expect].0 - 1.0).abs() < 1e-4);
            // Second repeat at twice the offset, scaled by the feedback.
            assert!(
                (ir[2 * expect].0 - 0.5).abs() < 1e-3,
                "{}",
                ir[2 * expect].0
            );
        }
        // Tempo changes move the echo: 150 BPM quarter = 0.4 s.
        let ir = impulse_response(
            MasterFxSettings {
                delay_time: 7,
                ..base
            },
            150,
            20_000,
        );
        assert_eq!(ir.iter().position(|v| v.0.abs() > 0.1), Some(19_200));
        // Free time in milliseconds.
        let ir = impulse_response(
            MasterFxSettings {
                delay_time: DELAY_TIME_FREE,
                delay_ms: 100,
                ..base
            },
            120,
            6_000,
        );
        assert_eq!(ir.iter().position(|v| v.0.abs() > 0.1), Some(4_800));
    }

    #[test]
    fn ping_pong_alternates_sides() {
        let s = MasterFxSettings {
            delay_on: true,
            delay_time: 4, // 1/8 at 120 BPM = 12000 frames
            delay_feedback: 60,
            delay_damp: 0,
            delay_mix: 100,
            delay_pingpong: true,
            ..MasterFxSettings::default()
        };
        let ir = impulse_response(s, 120, 24_010);
        assert!(ir[12_000].0 > 0.5 && ir[12_000].1.abs() < 1e-6);
        assert!(ir[24_000].1 > 0.3 && ir[24_000].0.abs() < 1e-6);
    }

    #[test]
    fn delay_feedback_stays_bounded() {
        let s = MasterFxSettings {
            delay_on: true,
            delay_time: 0,
            delay_feedback: 90,
            delay_damp: 0,
            delay_mix: 100,
            ..MasterFxSettings::default()
        };
        let mut fx = settled(s);
        let input = noise(RATE as usize * 4);
        let mut peak = 0.0f32;
        for &v in &input {
            let (l, r) = fx.process(v, v);
            assert!(l.is_finite() && r.is_finite());
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak <= 4.0, "feedback ran away: {peak}");
    }

    #[test]
    fn reverb_tail_is_finite_and_decays() {
        let s = MasterFxSettings {
            reverb_on: true,
            reverb_size: 100,
            reverb_damp: 20,
            reverb_predelay: 20,
            reverb_mix: 100,
            ..MasterFxSettings::default()
        };
        let ir = impulse_response(s, 125, RATE as usize * 8);
        assert!(ir.iter().all(|v| v.0.is_finite() && v.1.is_finite()));
        let energy = |a: f32, b: f32| -> f64 {
            ir[(a * RATE as f32) as usize..(b * RATE as f32) as usize]
                .iter()
                .map(|v| (v.0 * v.0 + v.1 * v.1) as f64)
                .sum()
        };
        // Pre-delay: nothing before 20 ms.
        assert!(ir[..(0.019 * RATE as f32) as usize]
            .iter()
            .all(|v| v.0 == 0.0 && v.1 == 0.0));
        let early = energy(0.05, 0.5);
        let mid = energy(2.0, 2.5);
        let late = energy(7.0, 7.5);
        assert!(early > 0.0);
        assert!(mid < early * 0.5, "tail should decay: {early} -> {mid}");
        assert!(
            late < mid * 0.5,
            "tail should keep decaying: {mid} -> {late}"
        );
        // Stereo decorrelation: the two sides differ.
        assert!(ir.iter().any(|v| (v.0 - v.1).abs() > 1e-4));

        // Loud noise through the largest room stays bounded.
        let mut fx = settled(s);
        let mut peak = 0.0f32;
        for &v in &noise(RATE as usize * 3) {
            let (l, r) = fx.process(v, v);
            peak = peak.max(l.abs()).max(r.abs());
        }
        assert!(peak.is_finite() && peak < 4.0, "reverb peak {peak}");
    }

    #[test]
    fn module_toggle_crossfades_without_clicks() {
        let mut s = MasterFxSettings::default();
        let mut fx = settled(s);
        let mut prev = 0.0f32;
        let mut max_jump = 0.0f32;
        for i in 0..RATE as usize {
            if i == 1000 {
                s.crush_on = true;
                s.crush_bits = 2;
                s.crush_down = 1;
                fx.set_settings(s);
            }
            let v = (2.0 * PI * 110.0 * i as f32 / RATE as f32).sin() * 0.25;
            let (l, _) = fx.process(v, v);
            if i > 990 && i < 1010 {
                max_jump = max_jump.max((l - prev).abs());
            }
            prev = l;
        }
        assert!(max_jump < 0.05, "module switch clicked: {max_jump}");
    }

    #[test]
    fn reset_clears_tails() {
        let s = FxPreset::BigHall.settings();
        let mut fx = settled(s);
        for _ in 0..2000 {
            fx.process(0.8, -0.8);
        }
        assert!(fx.ringing());
        fx.reset();
        assert!(!fx.ringing());
        let (l, r) = fx.process(0.0, 0.0);
        assert_eq!((l, r), (0.0, 0.0));
    }

    #[test]
    fn reverb_decay_estimate_grows_with_size() {
        let at = |size| {
            reverb_decay_seconds(&MasterFxSettings {
                reverb_size: size,
                ..MasterFxSettings::default()
            })
        };
        assert!(at(0) > 0.1 && at(0) < at(50) && at(50) < at(100));
        assert!(at(100) > 4.0 && at(100) < 20.0);
    }

    #[test]
    fn settings_bytes_roundtrip_and_presets() {
        for p in FxPreset::ALL {
            let s = p.settings();
            assert_eq!(MasterFxSettings::from_bytes(&s.to_bytes()), Some(s));
            assert_eq!(s.matching_preset(), Some(p));
        }
        assert_eq!(FxPreset::Init.settings(), MasterFxSettings::default());
        assert!(!MasterFxSettings::default().is_active());
        assert!(FxPreset::LoFi.settings().is_active());
        assert!(MasterFxSettings::from_bytes(&[9, 9, 9]).is_none());
        let mut bytes = FxPreset::DubDelay.settings().to_bytes();
        bytes[13] = 255; // delay feedback out of range
        let s = MasterFxSettings::from_bytes(&bytes).unwrap();
        assert!(s.delay_feedback <= DELAY_FEEDBACK_MAX);
        // Every parameter clamps and steps inside its range.
        let mut s = MasterFxSettings::default();
        for p in FxParam::ALL {
            let (lo, hi) = p.range();
            p.set(&mut s, hi + 1000);
            assert_eq!(p.get(&s), hi);
            p.set(&mut s, lo - 1000);
            assert_eq!(p.get(&s), lo);
            assert_eq!(p.value_for_segment(99, 16), hi);
            assert!(p.label().len() <= 6);
            assert!(!p.display(&s, 125).is_empty());
            assert!(p.module().params().contains(&p));
        }
    }
}
