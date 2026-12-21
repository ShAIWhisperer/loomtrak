//! Analog-style drum synthesis for the BEAT drum machine.
//!
//! Every voice is a small, classic drum-machine circuit model rendered
//! offline into a one-shot sample: a pitch-swept sine kick with click and
//! drive, a two-tone snare with filtered "snappy" noise, a multi-burst clap,
//! hats and a cymbal built from a cluster of six detuned square oscillators
//! through band-pass filters, tuned toms, a rimshot and a two-square cowbell.
//!
//! Samples render at 33452 Hz with relative note +24 (the same convention as
//! the chip voices), so a C-4 in the pattern plays the drum at its designed
//! pitch. Rendering is deterministic: noise comes from a fixed per-voice seed.

use std::f32::consts::TAU;

use crate::model::{LoopType, Sample};

/// Sample rate of rendered drum voices (C-4 with `DRUM_REL_NOTE` plays 1:1).
pub const DRUM_RATE: f32 = 33452.0;
/// Relative note that makes C-4 play a 33452 Hz sample at its native pitch.
pub const DRUM_REL_NOTE: i8 = 24;
/// Pattern note used for every drum hit (C-4).
pub const DRUM_NOTE: u8 = 49;
/// Highest knob value (knobs run 0..=KNOB_MAX; one hex digit each).
pub const KNOB_MAX: u8 = 15;
/// Knob slots per voice.
pub const MAX_KNOBS: usize = 6;
/// Default sample volume of a normal (non-accented) hit.
pub const NORMAL_VOLUME: u8 = 44;
/// Volume-column level written for accented hits (0..=64).
pub const ACCENT_VOLUME: u8 = 64;
/// Longest rendered voice in seconds.
const MAX_SECONDS: f32 = 2.0;

/// The drum voices, in grid row order.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DrumVoice {
    Kick,
    Snare,
    Clap,
    ClosedHat,
    OpenHat,
    LowTom,
    HighTom,
    Rim,
    Cowbell,
    Cymbal,
}

/// Number of drum voices (grid rows).
pub const VOICE_COUNT: usize = 10;
/// Number of pattern channels ("lanes") used by the drum voices.
pub const LANE_COUNT: usize = 8;

impl DrumVoice {
    pub const ALL: [DrumVoice; VOICE_COUNT] = [
        DrumVoice::Kick,
        DrumVoice::Snare,
        DrumVoice::Clap,
        DrumVoice::ClosedHat,
        DrumVoice::OpenHat,
        DrumVoice::LowTom,
        DrumVoice::HighTom,
        DrumVoice::Rim,
        DrumVoice::Cowbell,
        DrumVoice::Cymbal,
    ];

    pub fn index(self) -> usize {
        self as usize
    }

    /// Row label on the grid.
    pub fn label(self) -> &'static str {
        match self {
            DrumVoice::Kick => "KICK",
            DrumVoice::Snare => "SNARE",
            DrumVoice::Clap => "CLAP",
            DrumVoice::ClosedHat => "CL HAT",
            DrumVoice::OpenHat => "OP HAT",
            DrumVoice::LowTom => "LO TOM",
            DrumVoice::HighTom => "HI TOM",
            DrumVoice::Rim => "RIM",
            DrumVoice::Cowbell => "COWBEL",
            DrumVoice::Cymbal => "CYMBAL",
        }
    }

    /// Instrument name used in the song (how the grid finds its voices).
    pub fn instrument_name(self) -> &'static str {
        match self {
            DrumVoice::Kick => "BT Kick",
            DrumVoice::Snare => "BT Snare",
            DrumVoice::Clap => "BT Clap",
            DrumVoice::ClosedHat => "BT Closed Hat",
            DrumVoice::OpenHat => "BT Open Hat",
            DrumVoice::LowTom => "BT Low Tom",
            DrumVoice::HighTom => "BT High Tom",
            DrumVoice::Rim => "BT Rim",
            DrumVoice::Cowbell => "BT Cowbell",
            DrumVoice::Cymbal => "BT Cymbal",
        }
    }

    /// Lane (channel offset from the drum base channel). The hats share a
    /// lane so a closed hat chokes a ringing open hat, as on the hardware;
    /// the two toms share one too.
    pub fn lane(self) -> usize {
        match self {
            DrumVoice::Kick => 0,
            DrumVoice::Snare => 1,
            DrumVoice::Clap => 2,
            DrumVoice::ClosedHat | DrumVoice::OpenHat => 3,
            DrumVoice::LowTom | DrumVoice::HighTom => 4,
            DrumVoice::Rim => 5,
            DrumVoice::Cowbell => 6,
            DrumVoice::Cymbal => 7,
        }
    }

    /// Knobs offered by this voice, in panel order.
    pub fn knobs(self) -> &'static [Knob] {
        use Knob::*;
        match self {
            DrumVoice::Kick => &[Tune, Drop, Decay, Click, Drive, Level],
            DrumVoice::Snare => &[Tune, Tone, Snappy, Decay, Level],
            DrumVoice::Clap => &[Tone, Spread, Decay, Level],
            DrumVoice::ClosedHat | DrumVoice::OpenHat | DrumVoice::Cymbal => &[Tone, Decay, Level],
            DrumVoice::LowTom | DrumVoice::HighTom => &[Tune, Drop, Decay, Level],
            DrumVoice::Rim | DrumVoice::Cowbell => &[Tune, Decay, Level],
        }
    }

    fn seed(self) -> u32 {
        0x9E37_79B9u32.wrapping_mul(self.index() as u32 + 1) ^ 0x005E_EDD2_u32
    }
}

/// A sound-shaping control on a drum voice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knob {
    Tune,
    Drop,
    Decay,
    Click,
    Drive,
    Tone,
    Snappy,
    Spread,
    Level,
}

impl Knob {
    pub fn label(self) -> &'static str {
        match self {
            Knob::Tune => "TUNE",
            Knob::Drop => "DROP",
            Knob::Decay => "DECAY",
            Knob::Click => "CLICK",
            Knob::Drive => "DRIVE",
            Knob::Tone => "TONE",
            Knob::Snappy => "SNAPPY",
            Knob::Spread => "SPREAD",
            Knob::Level => "LEVEL",
        }
    }

    /// One-line explanation shown on the panel.
    pub fn hint(self) -> &'static str {
        match self {
            Knob::Tune => "base pitch",
            Knob::Drop => "pitch sweep depth",
            Knob::Decay => "length of the tail",
            Knob::Click => "attack transient",
            Knob::Drive => "saturation",
            Knob::Tone => "brightness",
            Knob::Snappy => "noise wires",
            Knob::Spread => "gap between claps",
            Knob::Level => "voice loudness",
        }
    }
}

/// Knob values for one voice, in `DrumVoice::knobs` order (unused slots 0).
pub type VoiceKnobs = [u8; MAX_KNOBS];

/// Read a knob of a voice as 0.0..=1.0 (0.5 if the voice lacks that knob).
pub fn knob_value(voice: DrumVoice, knobs: &VoiceKnobs, knob: Knob) -> f32 {
    voice
        .knobs()
        .iter()
        .position(|&k| k == knob)
        .map(|i| knobs[i].min(KNOB_MAX) as f32 / KNOB_MAX as f32)
        .unwrap_or(0.5)
}

/// A drum kit: knob settings for every voice plus a kit-wide "grit"
/// (sample-rate and bit-depth reduction for crunchy kits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct KitDef {
    pub name: &'static str,
    pub blurb: &'static str,
    pub grit: u8,
    pub voices: [VoiceKnobs; VOICE_COUNT],
}

/// Built-in kits (original designs in the spirit of classic analog boxes).
pub static KITS: [KitDef; 5] = [
    KitDef {
        name: "BOOM",
        blurb: "long sub kick, soft snare, silky hats",
        grit: 0,
        voices: [
            // Kick: TUNE DROP DECAY CLICK DRIVE LEVEL
            [4, 6, 12, 2, 2, 12],
            // Snare: TUNE TONE SNAPPY DECAY LEVEL
            [5, 6, 7, 6, 11, 0],
            // Clap: TONE SPREAD DECAY LEVEL
            [6, 7, 8, 11, 0, 0],
            // Closed hat: TONE DECAY LEVEL
            [7, 5, 10, 0, 0, 0],
            // Open hat
            [7, 8, 9, 0, 0, 0],
            // Low tom: TUNE DROP DECAY LEVEL
            [5, 6, 9, 9, 0, 0],
            // High tom
            [6, 6, 8, 8, 0, 0],
            // Rim: TUNE DECAY LEVEL
            [7, 5, 9, 0, 0, 0],
            // Cowbell
            [7, 7, 8, 0, 0, 0],
            // Cymbal: TONE DECAY LEVEL
            [6, 10, 9, 0, 0, 0],
        ],
    },
    KitDef {
        name: "PUNCH",
        blurb: "tight clicky kick, bright snare",
        grit: 0,
        voices: [
            [7, 9, 6, 10, 6, 12],
            [8, 10, 11, 7, 12, 0],
            [9, 5, 7, 11, 0, 0],
            [11, 4, 10, 0, 0, 0],
            [11, 7, 9, 0, 0, 0],
            [6, 9, 7, 9, 0, 0],
            [8, 9, 6, 8, 0, 0],
            [9, 4, 9, 0, 0, 0],
            [8, 5, 7, 0, 0, 0],
            [10, 11, 9, 0, 0, 0],
        ],
    },
    KitDef {
        name: "LO-FI",
        blurb: "dusty, crunchy, sampled-off-tape feel",
        grit: 8,
        voices: [
            [5, 5, 8, 4, 9, 12],
            [4, 4, 8, 7, 12, 0],
            [5, 9, 9, 11, 0, 0],
            [4, 6, 10, 0, 0, 0],
            [4, 8, 9, 0, 0, 0],
            [4, 5, 8, 9, 0, 0],
            [5, 5, 7, 8, 0, 0],
            [6, 6, 9, 0, 0, 0],
            [6, 6, 7, 0, 0, 0],
            [4, 9, 8, 0, 0, 0],
        ],
    },
    KitDef {
        name: "ELECTRO",
        blurb: "zappy kick, snappy snare, laser toms",
        grit: 0,
        voices: [
            [6, 13, 9, 6, 4, 12],
            [10, 9, 9, 5, 12, 0],
            [8, 4, 6, 11, 0, 0],
            [13, 3, 10, 0, 0, 0],
            [13, 6, 9, 0, 0, 0],
            [7, 15, 9, 9, 0, 0],
            [9, 15, 8, 8, 0, 0],
            [11, 3, 9, 0, 0, 0],
            [9, 4, 8, 0, 0, 0],
            [12, 8, 8, 0, 0, 0],
        ],
    },
    KitDef {
        name: "CRUNCH",
        blurb: "overdriven, distorted, aggressive",
        grit: 4,
        voices: [
            [6, 10, 7, 9, 15, 12],
            [7, 8, 13, 8, 13, 0],
            [8, 6, 9, 12, 0, 0],
            [10, 4, 11, 0, 0, 0],
            [10, 8, 10, 0, 0, 0],
            [5, 8, 9, 10, 0, 0],
            [7, 8, 8, 9, 0, 0],
            [9, 5, 10, 0, 0, 0],
            [8, 6, 8, 0, 0, 0],
            [9, 12, 9, 0, 0, 0],
        ],
    },
];

/// Knobs of a built-in kit voice.
pub fn kit_knobs(kit: usize, voice: DrumVoice) -> VoiceKnobs {
    KITS[kit % KITS.len()].voices[voice.index()]
}

// ---------------------------------------------------------------------------
// DSP building blocks
// ---------------------------------------------------------------------------

/// Deterministic xorshift noise in -1..1.
struct Noise(u32);

impl Noise {
    fn new(seed: u32) -> Self {
        Noise(seed.max(1))
    }

    fn next(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32 / u32::MAX as f32) * 2.0 - 1.0
    }
}

/// RBJ cookbook biquad (transposed direct form II).
#[derive(Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

enum FilterKind {
    Low,
    High,
    Band,
}

impl Biquad {
    fn new(kind: FilterKind, hz: f32, q: f32) -> Self {
        let f = hz.clamp(10.0, DRUM_RATE * 0.45);
        let w = TAU * f / DRUM_RATE;
        let (sn, cs) = w.sin_cos();
        let alpha = sn / (2.0 * q.max(0.05));
        let (b0, b1, b2) = match kind {
            FilterKind::Low => ((1.0 - cs) / 2.0, 1.0 - cs, (1.0 - cs) / 2.0),
            FilterKind::High => ((1.0 + cs) / 2.0, -(1.0 + cs), (1.0 + cs) / 2.0),
            FilterKind::Band => (alpha, 0.0, -alpha),
        };
        let a0 = 1.0 + alpha;
        Biquad {
            b0: b0 / a0,
            b1: b1 / a0,
            b2: b2 / a0,
            a1: -2.0 * cs / a0,
            a2: (1.0 - alpha) / a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn run(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

/// Six detuned square oscillators: the classic metallic cluster used for
/// hats and cymbals. Ratios follow the usual inharmonic spacing.
struct Metal {
    phase: [f32; 6],
    inc: [f32; 6],
}

const METAL_HZ: [f32; 6] = [205.3, 304.4, 369.6, 522.7, 540.0, 800.0];

impl Metal {
    fn new(scale: f32) -> Self {
        let mut inc = [0.0; 6];
        for (i, hz) in METAL_HZ.iter().enumerate() {
            inc[i] = hz * scale / DRUM_RATE;
        }
        // Spread start phases so the first cycle is not one big edge.
        Metal {
            phase: [0.0, 0.31, 0.57, 0.13, 0.79, 0.44],
            inc,
        }
    }

    fn next(&mut self) -> f32 {
        let mut s = 0.0;
        for i in 0..6 {
            self.phase[i] = (self.phase[i] + self.inc[i]).fract();
            s += if self.phase[i] < 0.5 { 1.0 } else { -1.0 };
        }
        s / 6.0
    }
}

fn frames_for(seconds: f32) -> usize {
    ((seconds.clamp(0.01, MAX_SECONDS)) * DRUM_RATE) as usize
}

/// Exponential decay time constant (seconds) such that the envelope falls
/// by 60 dB after `len` seconds.
fn tau_for(len: f32) -> f32 {
    len / 6.9
}

fn soft_clip(x: f32, drive: f32) -> f32 {
    if drive <= 1.0 {
        return x;
    }
    (x * drive).tanh() / drive.tanh()
}

// ---------------------------------------------------------------------------
// Voices
// ---------------------------------------------------------------------------

fn render_kick(k: &VoiceKnobs, seed: u32) -> Vec<f32> {
    let v = |knob| knob_value(DrumVoice::Kick, k, knob);
    let tune = v(Knob::Tune);
    let drop = v(Knob::Drop);
    let decay = v(Knob::Decay);
    let click = v(Knob::Click);
    let drive = v(Knob::Drive);
    let f_end = 36.0 * 2f32.powf(tune * 1.1);
    let f_start = f_end * (1.0 + drop * 7.0);
    let tau_p = 0.008 + 0.03 * (1.0 - drop * 0.5);
    let len = 0.12 + decay * decay * 1.6;
    let tau_a = tau_for(len);
    let n = frames_for(len);
    let mut noise = Noise::new(seed);
    let mut click_lp = Biquad::new(FilterKind::Low, 5000.0, 0.7);
    let gain = 1.0 + drive * 5.0;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / DRUM_RATE;
        let f = f_end + (f_start - f_end) * (-t / tau_p).exp();
        phase = (phase + f / DRUM_RATE).fract();
        let body = (TAU * phase).sin();
        // Short attack ramp keeps the first sample clean.
        let att = (t / 0.0008).min(1.0);
        let amp = (-t / tau_a).exp() * att;
        let c = click_lp.run(noise.next()) * (-t / 0.0018).exp() * click * 1.6
            + (TAU * 1800.0 * t).sin() * (-t / 0.001).exp() * click * 0.6;
        out.push(soft_clip(body * amp + c, gain));
    }
    out
}

fn render_snare(k: &VoiceKnobs, seed: u32) -> Vec<f32> {
    let v = |knob| knob_value(DrumVoice::Snare, k, knob);
    let tune = v(Knob::Tune);
    let tone = v(Knob::Tone);
    let snappy = v(Knob::Snappy);
    let decay = v(Knob::Decay);
    let f1 = 150.0 * 2f32.powf(tune);
    let f2 = f1 * 1.62;
    let tau_body = 0.025 + 0.06 * decay;
    let tau_noise = 0.03 + 0.17 * decay;
    let len = (tau_noise.max(tau_body) * 6.9).min(MAX_SECONDS);
    let n = frames_for(len);
    let mut noise = Noise::new(seed);
    let mut hp = Biquad::new(FilterKind::High, 500.0 + 2000.0 * tone, 0.7);
    let mut lp = Biquad::new(FilterKind::Low, 5000.0 + 9000.0 * tone, 0.7);
    let noise_amt = 0.2 + snappy * 0.8;
    let (mut p1, mut p2) = (0.0f32, 0.0f32);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / DRUM_RATE;
        let bend = 1.0 + 0.35 * (-t / 0.012).exp();
        p1 = (p1 + f1 * bend / DRUM_RATE).fract();
        p2 = (p2 + f2 * bend / DRUM_RATE).fract();
        let body = ((TAU * p1).sin() * 0.65 + (TAU * p2).sin() * 0.35) * (-t / tau_body).exp();
        let nz = lp.run(hp.run(noise.next())) * (-t / tau_noise).exp() * noise_amt;
        let att = (t / 0.0005).min(1.0);
        out.push((body + nz) * att);
    }
    out
}

fn render_clap(k: &VoiceKnobs, seed: u32) -> Vec<f32> {
    let v = |knob| knob_value(DrumVoice::Clap, k, knob);
    let tone = v(Knob::Tone);
    let spread = v(Knob::Spread);
    let decay = v(Knob::Decay);
    let gap = 0.005 + 0.012 * spread;
    let tau_tail = 0.03 + 0.15 * decay;
    let tail_start = gap * 3.0;
    let len = (tail_start + tau_tail * 6.9).min(MAX_SECONDS);
    let n = frames_for(len);
    let mut noise = Noise::new(seed);
    let mut bp = Biquad::new(FilterKind::Band, 800.0 + 1500.0 * tone, 1.4);
    let mut hp = Biquad::new(FilterKind::High, 400.0, 0.7);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / DRUM_RATE;
        let mut env = 0.0f32;
        for b in 0..3 {
            let tb = t - gap * b as f32;
            if tb >= 0.0 && tb < gap {
                env = env.max((-tb / 0.0035).exp());
            }
        }
        let tt = t - tail_start;
        if tt >= 0.0 {
            env = env.max((-tt / tau_tail).exp());
        }
        out.push(hp.run(bp.run(noise.next())) * env * 2.5);
    }
    out
}

fn render_hat(k: &VoiceKnobs, seed: u32, open: bool) -> Vec<f32> {
    let voice = if open {
        DrumVoice::OpenHat
    } else {
        DrumVoice::ClosedHat
    };
    let v = |knob| knob_value(voice, k, knob);
    let tone = v(Knob::Tone);
    let decay = v(Knob::Decay);
    let tau = if open {
        0.04 + 0.25 * decay
    } else {
        0.008 + 0.04 * decay
    };
    let len = (tau * 6.9).min(MAX_SECONDS);
    let n = frames_for(len);
    let mut metal = Metal::new(1.0 + tone * 1.2);
    let mut noise = Noise::new(seed);
    let mut bp = Biquad::new(FilterKind::Band, 7000.0 + 4000.0 * tone, 0.9);
    let mut hp = Biquad::new(FilterKind::High, 6000.0 + 1500.0 * tone, 0.7);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / DRUM_RATE;
        let src = metal.next() + noise.next() * 0.25;
        let att = (t / 0.0004).min(1.0);
        out.push(hp.run(bp.run(src)) * (-t / tau).exp() * att * 3.0);
    }
    out
}

fn render_cymbal(k: &VoiceKnobs, seed: u32) -> Vec<f32> {
    let v = |knob| knob_value(DrumVoice::Cymbal, k, knob);
    let tone = v(Knob::Tone);
    let decay = v(Knob::Decay);
    let tau_hi = 0.25 + 0.9 * decay;
    let tau_lo = tau_hi * 0.35;
    let len = (tau_hi * 6.9).min(MAX_SECONDS);
    let n = frames_for(len);
    let mut metal = Metal::new(1.3 + tone * 1.0);
    let mut noise = Noise::new(seed);
    let mut bp_lo = Biquad::new(FilterKind::Band, 3200.0 + 1500.0 * tone, 1.2);
    let mut bp_hi = Biquad::new(FilterKind::Band, 8000.0 + 3000.0 * tone, 0.8);
    let mut hp = Biquad::new(FilterKind::High, 2500.0, 0.7);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / DRUM_RATE;
        let src = metal.next() + noise.next() * 0.4;
        let lo = bp_lo.run(src) * (-t / tau_lo).exp();
        let hi = bp_hi.run(src) * (-t / tau_hi).exp();
        let att = (t / 0.001).min(1.0);
        out.push(hp.run(lo * 0.7 + hi) * att * 2.5);
    }
    out
}

fn render_tom(k: &VoiceKnobs, seed: u32, high: bool) -> Vec<f32> {
    let voice = if high {
        DrumVoice::HighTom
    } else {
        DrumVoice::LowTom
    };
    let v = |knob| knob_value(voice, k, knob);
    let tune = v(Knob::Tune);
    let drop = v(Knob::Drop);
    let decay = v(Knob::Decay);
    let base = if high { 150.0 } else { 85.0 };
    let f_end = base * 2f32.powf(tune);
    let f_start = f_end * (1.0 + drop * 1.6);
    let tau_p = 0.03 + 0.05 * drop;
    let tau_a = 0.05 + 0.25 * decay;
    let len = (tau_a * 6.9).min(MAX_SECONDS);
    let n = frames_for(len);
    let mut noise = Noise::new(seed);
    let mut lp = Biquad::new(FilterKind::Low, 3000.0, 0.7);
    let mut phase = 0.0f32;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / DRUM_RATE;
        let f = f_end + (f_start - f_end) * (-t / tau_p).exp();
        phase = (phase + f / DRUM_RATE).fract();
        let body = (TAU * phase).sin() + 0.15 * (TAU * phase * 2.0).sin();
        let att = (t / 0.0008).min(1.0);
        let thump = lp.run(noise.next()) * (-t / 0.004).exp() * 0.4;
        out.push((body * (-t / tau_a).exp() + thump) * att);
    }
    out
}

fn render_rim(k: &VoiceKnobs, seed: u32) -> Vec<f32> {
    let v = |knob| knob_value(DrumVoice::Rim, k, knob);
    let tune = v(Knob::Tune);
    let decay = v(Knob::Decay);
    let pitch = 2f32.powf(tune - 0.5);
    let f1 = 1700.0 * pitch;
    let f2 = 480.0 * pitch;
    let tau = 0.006 + 0.025 * decay;
    let len = (tau * 6.9 + 0.005).min(MAX_SECONDS);
    let n = frames_for(len);
    let mut noise = Noise::new(seed);
    let mut hp = Biquad::new(FilterKind::High, 350.0, 0.7);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / DRUM_RATE;
        let s = (TAU * f1 * t).sin() * 0.8 + (TAU * f2 * t).sin() * 0.6;
        let tick = noise.next() * (-t / 0.0006).exp() * 0.7;
        out.push(hp.run(s * (-t / tau).exp() + tick));
    }
    out
}

fn render_cowbell(k: &VoiceKnobs, _seed: u32) -> Vec<f32> {
    let v = |knob| knob_value(DrumVoice::Cowbell, k, knob);
    let tune = v(Knob::Tune);
    let decay = v(Knob::Decay);
    let pitch = 2f32.powf(tune - 0.5);
    let (fa, fb) = (545.0 * pitch, 815.0 * pitch);
    let tau = 0.04 + 0.3 * decay;
    let len = (tau * 6.9).min(MAX_SECONDS);
    let n = frames_for(len);
    let mut bp = Biquad::new(FilterKind::Band, 2600.0 * pitch, 1.1);
    let mut lp = Biquad::new(FilterKind::Low, 6000.0, 0.7);
    let (mut pa, mut pb) = (0.0f32, 0.25f32);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let t = i as f32 / DRUM_RATE;
        pa = (pa + fa / DRUM_RATE).fract();
        pb = (pb + fb / DRUM_RATE).fract();
        let sq = |p: f32| if p < 0.5 { 1.0 } else { -1.0 };
        let src = (sq(pa) + sq(pb)) * 0.5;
        // Fast initial drop to a sustained ring, like the two-stage
        // envelope of the hardware bell.
        let env = 0.65 * (-t / 0.012).exp() + 0.35 * (-t / tau).exp();
        let att = (t / 0.0005).min(1.0);
        out.push(lp.run(bp.run(src) * 2.0 + src * 0.25) * env * att);
    }
    out
}

/// Sample-rate and bit-depth reduction (0 = clean, 15 = very crunchy).
fn apply_grit(data: &mut [f32], grit: u8) {
    if grit == 0 {
        return;
    }
    let g = grit.min(KNOB_MAX) as f32;
    let hold = 1 + (g / 3.0) as usize;
    let bits = (15.0 - g * 0.55).max(5.0);
    let steps = 2f32.powf(bits - 1.0);
    let mut held = 0.0f32;
    for (i, s) in data.iter_mut().enumerate() {
        if i % hold == 0 {
            held = (*s * steps).round() / steps;
        }
        *s = held;
    }
}

/// Render a voice to raw sample data (normalized, scaled by LEVEL, with a
/// trimmed tail and a short fade-out). Deterministic for the same input.
pub fn render_voice(voice: DrumVoice, knobs: &VoiceKnobs, grit: u8) -> Vec<f32> {
    let seed = voice.seed();
    let mut data = match voice {
        DrumVoice::Kick => render_kick(knobs, seed),
        DrumVoice::Snare => render_snare(knobs, seed),
        DrumVoice::Clap => render_clap(knobs, seed),
        DrumVoice::ClosedHat => render_hat(knobs, seed, false),
        DrumVoice::OpenHat => render_hat(knobs, seed, true),
        DrumVoice::LowTom => render_tom(knobs, seed, false),
        DrumVoice::HighTom => render_tom(knobs, seed, true),
        DrumVoice::Rim => render_rim(knobs, seed),
        DrumVoice::Cowbell => render_cowbell(knobs, seed),
        DrumVoice::Cymbal => render_cymbal(knobs, seed),
    };
    let peak = data.iter().fold(0.0f32, |m, &s| m.max(s.abs()));
    let level = knob_value(voice, knobs, Knob::Level);
    // Level: -24 dB at 0 up to 0 dB at the top, roughly perceptual.
    let gain = if peak > 1e-9 {
        0.97 / peak * 10f32.powf((level - 1.0) * 24.0 / 20.0)
    } else {
        0.0
    };
    for s in data.iter_mut() {
        *s *= gain;
    }
    apply_grit(&mut data, grit);
    // Trim the inaudible tail (below -66 dBFS) and fade the last 2 ms.
    let floor = 0.0005;
    let end = data
        .iter()
        .rposition(|s| s.abs() > floor)
        .map(|p| p + 1)
        .unwrap_or(0)
        .max(64.min(data.len()));
    data.truncate(end);
    let fade = ((DRUM_RATE * 0.002) as usize).min(data.len());
    let len = data.len();
    for i in 0..fade {
        data[len - fade + i] *= 1.0 - (i + 1) as f32 / fade as f32;
    }
    for s in data.iter_mut() {
        if !s.is_finite() {
            *s = 0.0;
        }
        *s = s.clamp(-1.0, 1.0);
    }
    data
}

/// Encode a voice's settings into a sample name so songs remember them
/// (`BT <6 hex knobs> G<grit>`, e.g. `BT 46C22E G0`).
pub fn encode_settings(knobs: &VoiceKnobs, grit: u8) -> String {
    let mut s = String::from("BT ");
    for &k in knobs {
        s.push(crate::model::hex_digit(k.min(KNOB_MAX)));
    }
    s.push_str(" G");
    s.push(crate::model::hex_digit(grit.min(KNOB_MAX)));
    s
}

/// Parse settings written by [`encode_settings`].
pub fn decode_settings(name: &str) -> Option<(VoiceKnobs, u8)> {
    let rest = name.strip_prefix("BT ")?;
    let chars: Vec<char> = rest.chars().collect();
    if chars.len() < MAX_KNOBS + 3 || chars[MAX_KNOBS] != ' ' || chars[MAX_KNOBS + 1] != 'G' {
        return None;
    }
    let mut knobs = [0u8; MAX_KNOBS];
    for (i, k) in knobs.iter_mut().enumerate() {
        *k = crate::model::parse_hex_digit(chars[i])?;
    }
    let grit = crate::model::parse_hex_digit(chars[MAX_KNOBS + 2])?;
    Some((knobs, grit))
}

/// Render a voice as a ready-to-use one-shot sample (C-4 = designed pitch).
pub fn make_sample(voice: DrumVoice, knobs: &VoiceKnobs, grit: u8) -> Sample {
    Sample {
        name: encode_settings(knobs, grit),
        data: render_voice(voice, knobs, grit),
        volume: NORMAL_VOLUME,
        finetune: 0,
        panning: voice_pan(voice),
        rel_note: DRUM_REL_NOTE,
        loop_start: 0,
        loop_length: 0,
        loop_type: LoopType::None,
        bits: 16,
    }
}

/// Gentle default stereo placement (kick/snare/clap centred).
pub fn voice_pan(voice: DrumVoice) -> u8 {
    match voice {
        DrumVoice::ClosedHat | DrumVoice::OpenHat => 150,
        DrumVoice::LowTom => 104,
        DrumVoice::HighTom => 152,
        DrumVoice::Rim => 112,
        DrumVoice::Cowbell => 160,
        DrumVoice::Cymbal => 140,
        _ => 128,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knobs_of(kit: usize, v: DrumVoice) -> VoiceKnobs {
        kit_knobs(kit, v)
    }

    /// Spectral centroid (Hz) of the first `n` frames via a naive DFT.
    fn centroid(data: &[f32], n: usize) -> f32 {
        let n = n.min(data.len());
        let bins = 256;
        let (mut num, mut den) = (0.0f64, 0.0f64);
        for b in 1..bins {
            let hz = b as f64 * (DRUM_RATE as f64 / 2.0) / bins as f64;
            let w = std::f64::consts::TAU * hz / DRUM_RATE as f64;
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, &s) in data[..n].iter().enumerate() {
                let win = 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos();
                re += s as f64 * win * (w * i as f64).cos();
                im -= s as f64 * win * (w * i as f64).sin();
            }
            let mag = (re * re + im * im).sqrt();
            num += hz * mag;
            den += mag;
        }
        (num / den.max(1e-12)) as f32
    }

    /// Average frequency from zero crossings in `data[a..b]`.
    fn zc_freq(data: &[f32], a: usize, b: usize) -> f32 {
        let s = &data[a..b.min(data.len())];
        let crossings = s.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count();
        crossings as f32 * DRUM_RATE / s.len() as f32
    }

    fn rms(data: &[f32]) -> f32 {
        (data.iter().map(|s| s * s).sum::<f32>() / data.len().max(1) as f32).sqrt()
    }

    #[test]
    fn every_kit_voice_renders_clean_and_deterministic() {
        assert!(KITS.len() >= 4);
        for (kit, def) in KITS.iter().enumerate() {
            for v in DrumVoice::ALL {
                let k = knobs_of(kit, v);
                let a = render_voice(v, &k, def.grit);
                let b = render_voice(v, &k, def.grit);
                assert_eq!(a, b, "{} {:?} not deterministic", def.name, v);
                assert!(a.len() > 100, "{:?} too short", v);
                assert!(a.len() <= crate::model::MAX_SAMPLE_FRAMES);
                assert!(a.iter().all(|s| s.is_finite()), "{:?} has NaN", v);
                let peak = a.iter().fold(0.0f32, |m, s| m.max(s.abs()));
                assert!(peak <= 0.98, "{:?} clips: {peak}", v);
                assert!(peak > 0.05, "{:?} silent: {peak}", v);
                // Tail ends in silence (decays finish).
                let tail = &a[a.len() - 8..];
                assert!(tail.iter().all(|s| s.abs() < 0.01), "{:?} tail {tail:?}", v);
            }
        }
    }

    #[test]
    fn extreme_knobs_stay_in_range() {
        for v in DrumVoice::ALL {
            for val in [0u8, KNOB_MAX] {
                let k = [val; MAX_KNOBS];
                for grit in [0u8, KNOB_MAX] {
                    let d = render_voice(v, &k, grit);
                    assert!(!d.is_empty());
                    assert!(d.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
                }
            }
        }
    }

    #[test]
    fn kick_pitch_drops_and_tune_raises_it() {
        let k = knobs_of(0, DrumVoice::Kick);
        let d = render_voice(DrumVoice::Kick, &k, 0);
        let early = zc_freq(&d, 0, (DRUM_RATE * 0.03) as usize);
        let late = zc_freq(&d, (DRUM_RATE * 0.12) as usize, (DRUM_RATE * 0.3) as usize);
        assert!(early > late * 1.5, "early {early} Hz vs late {late} Hz");
        assert!((30.0..90.0).contains(&late), "kick fundamental {late} Hz");
        let mut hi = k;
        hi[0] = KNOB_MAX;
        let mut lo = k;
        lo[0] = 0;
        let fh = zc_freq(&render_voice(DrumVoice::Kick, &hi, 0), 4000, 8000);
        let fl = zc_freq(&render_voice(DrumVoice::Kick, &lo, 0), 4000, 8000);
        assert!(fh > fl * 1.5, "tune: {fh} vs {fl}");
        // DECAY lengthens the kick.
        let mut short = k;
        short[2] = 0;
        let mut long = k;
        long[2] = KNOB_MAX;
        assert!(
            render_voice(DrumVoice::Kick, &long, 0).len()
                > 3 * render_voice(DrumVoice::Kick, &short, 0).len()
        );
    }

    #[test]
    fn hats_are_bright_and_kick_is_low() {
        let n = 2048;
        let kick = render_voice(DrumVoice::Kick, &knobs_of(1, DrumVoice::Kick), 0);
        let hat = render_voice(DrumVoice::ClosedHat, &knobs_of(1, DrumVoice::ClosedHat), 0);
        let snare = render_voice(DrumVoice::Snare, &knobs_of(1, DrumVoice::Snare), 0);
        let ck = centroid(&kick[400..], n);
        let ch = centroid(&hat, n.min(hat.len()));
        let cs = centroid(&snare, n);
        assert!(ck < 600.0, "kick centroid {ck}");
        assert!(ch > 5000.0, "hat centroid {ch}");
        assert!(
            cs > ck && cs < ch,
            "snare centroid {cs} between {ck} and {ch}"
        );
        // Open hats ring longer than closed hats.
        let oh = render_voice(DrumVoice::OpenHat, &knobs_of(1, DrumVoice::OpenHat), 0);
        assert!(oh.len() > hat.len() * 3);
    }

    #[test]
    fn level_and_snappy_knobs_do_what_they_say() {
        let mut k = knobs_of(0, DrumVoice::Snare);
        let full = rms(&render_voice(DrumVoice::Snare, &k, 0));
        k[4] = 4;
        let quiet = rms(&render_voice(DrumVoice::Snare, &k, 0));
        assert!(quiet < full * 0.5, "level {quiet} vs {full}");
        // More snappy = more high-frequency noise.
        let mut a = knobs_of(0, DrumVoice::Snare);
        a[2] = 0;
        let mut b = a;
        b[2] = KNOB_MAX;
        let ca = centroid(&render_voice(DrumVoice::Snare, &a, 0), 2048);
        let cb = centroid(&render_voice(DrumVoice::Snare, &b, 0), 2048);
        assert!(cb > ca * 1.5, "snappy centroid {cb} vs {ca}");
    }

    #[test]
    fn clap_has_multiple_bursts() {
        let k = knobs_of(1, DrumVoice::Clap);
        let d = render_voice(DrumVoice::Clap, &k, 0);
        // Envelope in 1 ms windows: count rises (re-triggers).
        let w = (DRUM_RATE * 0.001) as usize;
        let env: Vec<f32> = d.chunks(w).take(60).map(rms).collect();
        let rises = env.windows(2).filter(|p| p[1] > p[0] * 1.8).count();
        assert!(rises >= 2, "clap bursts {rises}: {env:?}");
    }

    #[test]
    fn settings_round_trip_through_the_sample_name() {
        let k = knobs_of(2, DrumVoice::Kick);
        let s = make_sample(DrumVoice::Kick, &k, 8);
        assert!(s.name.chars().count() <= 22);
        assert_eq!(decode_settings(&s.name), Some((k, 8)));
        assert_eq!(decode_settings("Kick"), None);
        assert_eq!(s.rel_note, DRUM_REL_NOTE);
        assert_eq!(s.loop_type, LoopType::None);
    }
}
