//! Offline sample synthesis used by the Sound Lab editor.
//!
//! Sound Lab generates plain mono XM-ready samples from a compact parameter
//! set (Synth oscillator, Drum percussion, or FX sweep). Everything is
//! deterministic for a given seed so presets and random variations are
//! reproducible.

use std::f32::consts::TAU;

use crate::model::{LoopType, Sample, MAX_SAMPLE_FRAMES};

const SR: f32 = 8363.0;

pub const WAVE_SINE: u8 = 0;
pub const WAVE_TRIANGLE: u8 = 1;
pub const WAVE_SAW: u8 = 2;
pub const WAVE_SQUARE: u8 = 3;
pub const WAVE_PULSE: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundModel {
    Synth,
    Drum,
    Fx,
}

impl SoundModel {
    pub fn label(self) -> &'static str {
        match self {
            SoundModel::Synth => "SYNTH",
            SoundModel::Drum => "DRUM",
            SoundModel::Fx => "FX",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundParam {
    Waveform,
    Loop,
    Brightness,
    PulseWidth,
    SubMix,
    PitchStart,
    PitchEnd,
    PitchTime,
    Attack,
    Decay,
    SynthLength,
    DrumPitchStart,
    DrumPitchEnd,
    DrumPitchDecay,
    DrumLength,
    BodyDecay,
    NoiseMix,
    NoiseDecay,
    NoiseTone,
    Click,
    FxDuration,
    FxStart,
    FxEnd,
    FxToneMix,
    FxFilter,
    Seed,
}

impl SoundParam {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(idx: usize) -> Self {
        match idx {
            0 => SoundParam::Waveform,
            1 => SoundParam::Loop,
            2 => SoundParam::Brightness,
            3 => SoundParam::PulseWidth,
            4 => SoundParam::SubMix,
            5 => SoundParam::PitchStart,
            6 => SoundParam::PitchEnd,
            7 => SoundParam::PitchTime,
            8 => SoundParam::Attack,
            9 => SoundParam::Decay,
            10 => SoundParam::SynthLength,
            11 => SoundParam::DrumPitchStart,
            12 => SoundParam::DrumPitchEnd,
            13 => SoundParam::DrumPitchDecay,
            14 => SoundParam::DrumLength,
            15 => SoundParam::BodyDecay,
            16 => SoundParam::NoiseMix,
            17 => SoundParam::NoiseDecay,
            18 => SoundParam::NoiseTone,
            19 => SoundParam::Click,
            20 => SoundParam::FxDuration,
            21 => SoundParam::FxStart,
            22 => SoundParam::FxEnd,
            23 => SoundParam::FxToneMix,
            24 => SoundParam::FxFilter,
            _ => SoundParam::Seed,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ControlDef {
    pub param: SoundParam,
    pub label: &'static str,
    pub min: i32,
    pub max: i32,
    pub step: i32,
}

const fn ctl(param: SoundParam, label: &'static str, min: i32, max: i32, step: i32) -> ControlDef {
    ControlDef {
        param,
        label,
        min,
        max,
        step,
    }
}

const CTL_WAVEFORM: ControlDef = ctl(SoundParam::Waveform, "Waveform", 0, 4, 1);
const CTL_LOOP: ControlDef = ctl(SoundParam::Loop, "Loop", 0, 1, 1);
const CTL_BRIGHTNESS: ControlDef = ctl(SoundParam::Brightness, "Harmonics", 1, 16, 1);
const CTL_PULSE_WIDTH: ControlDef = ctl(SoundParam::PulseWidth, "Pulse Width", 5, 95, 5);
const CTL_SUB_MIX: ControlDef = ctl(SoundParam::SubMix, "Sub Mix", 0, 64, 4);
const CTL_PITCH_START: ControlDef = ctl(SoundParam::PitchStart, "Pitch Start", -24, 24, 1);
const CTL_PITCH_END: ControlDef = ctl(SoundParam::PitchEnd, "Pitch End", -24, 24, 1);
const CTL_PITCH_TIME: ControlDef = ctl(SoundParam::PitchTime, "Pitch Time", 5, 500, 5);
const CTL_ATTACK: ControlDef = ctl(SoundParam::Attack, "Attack", 0, 300, 5);
const CTL_DECAY: ControlDef = ctl(SoundParam::Decay, "Decay", 0, 100, 5);
const CTL_SYNTH_LEN: ControlDef = ctl(SoundParam::SynthLength, "Length", 40, 2000, 10);
const CTL_DRUM_PS: ControlDef = ctl(SoundParam::DrumPitchStart, "Pitch Start", 30, 2000, 10);
const CTL_DRUM_PE: ControlDef = ctl(SoundParam::DrumPitchEnd, "Pitch End", 30, 2000, 5);
const CTL_DRUM_PD: ControlDef = ctl(SoundParam::DrumPitchDecay, "Pitch Decay", 5, 500, 5);
const CTL_DRUM_LEN: ControlDef = ctl(SoundParam::DrumLength, "Length", 30, 1500, 10);
const CTL_BODY_DECAY: ControlDef = ctl(SoundParam::BodyDecay, "Body Decay", 10, 1000, 10);
const CTL_NOISE_MIX: ControlDef = ctl(SoundParam::NoiseMix, "Noise Mix", 0, 64, 4);
const CTL_NOISE_DECAY: ControlDef = ctl(SoundParam::NoiseDecay, "Noise Decay", 5, 500, 5);
const CTL_NOISE_TONE: ControlDef = ctl(SoundParam::NoiseTone, "Noise Tone", 0, 100, 5);
const CTL_CLICK: ControlDef = ctl(SoundParam::Click, "Click", 0, 64, 4);
const CTL_FX_DURATION: ControlDef = ctl(SoundParam::FxDuration, "Duration", 100, 2000, 50);
const CTL_FX_START: ControlDef = ctl(SoundParam::FxStart, "Start Hz", 40, 4000, 10);
const CTL_FX_END: ControlDef = ctl(SoundParam::FxEnd, "End Hz", 40, 4000, 10);
const CTL_FX_TONE: ControlDef = ctl(SoundParam::FxToneMix, "Tone Mix", 0, 64, 4);
const CTL_FX_FILTER: ControlDef = ctl(SoundParam::FxFilter, "Noise Filter", 5, 100, 5);
const CTL_SEED: ControlDef = ctl(SoundParam::Seed, "Seed", 0, 255, 1);

static SYNTH_LOOP_CONTROLS: [ControlDef; 5] = [
    CTL_WAVEFORM,
    CTL_LOOP,
    CTL_BRIGHTNESS,
    CTL_PULSE_WIDTH,
    CTL_SUB_MIX,
];

static SYNTH_ONESHOT_CONTROLS: [ControlDef; 11] = [
    CTL_WAVEFORM,
    CTL_LOOP,
    CTL_BRIGHTNESS,
    CTL_PULSE_WIDTH,
    CTL_SUB_MIX,
    CTL_PITCH_START,
    CTL_PITCH_END,
    CTL_PITCH_TIME,
    CTL_ATTACK,
    CTL_DECAY,
    CTL_SYNTH_LEN,
];

static DRUM_CONTROLS: [ControlDef; 10] = [
    CTL_DRUM_PS,
    CTL_DRUM_PE,
    CTL_DRUM_PD,
    CTL_DRUM_LEN,
    CTL_BODY_DECAY,
    CTL_NOISE_MIX,
    CTL_NOISE_DECAY,
    CTL_NOISE_TONE,
    CTL_CLICK,
    CTL_SEED,
];

static FX_CONTROLS: [ControlDef; 6] = [
    CTL_FX_DURATION,
    CTL_FX_START,
    CTL_FX_END,
    CTL_FX_TONE,
    CTL_FX_FILTER,
    CTL_SEED,
];

pub fn param_def(param: SoundParam) -> ControlDef {
    match param {
        SoundParam::Waveform => CTL_WAVEFORM,
        SoundParam::Loop => CTL_LOOP,
        SoundParam::Brightness => CTL_BRIGHTNESS,
        SoundParam::PulseWidth => CTL_PULSE_WIDTH,
        SoundParam::SubMix => CTL_SUB_MIX,
        SoundParam::PitchStart => CTL_PITCH_START,
        SoundParam::PitchEnd => CTL_PITCH_END,
        SoundParam::PitchTime => CTL_PITCH_TIME,
        SoundParam::Attack => CTL_ATTACK,
        SoundParam::Decay => CTL_DECAY,
        SoundParam::SynthLength => CTL_SYNTH_LEN,
        SoundParam::DrumPitchStart => CTL_DRUM_PS,
        SoundParam::DrumPitchEnd => CTL_DRUM_PE,
        SoundParam::DrumPitchDecay => CTL_DRUM_PD,
        SoundParam::DrumLength => CTL_DRUM_LEN,
        SoundParam::BodyDecay => CTL_BODY_DECAY,
        SoundParam::NoiseMix => CTL_NOISE_MIX,
        SoundParam::NoiseDecay => CTL_NOISE_DECAY,
        SoundParam::NoiseTone => CTL_NOISE_TONE,
        SoundParam::Click => CTL_CLICK,
        SoundParam::FxDuration => CTL_FX_DURATION,
        SoundParam::FxStart => CTL_FX_START,
        SoundParam::FxEnd => CTL_FX_END,
        SoundParam::FxToneMix => CTL_FX_TONE,
        SoundParam::FxFilter => CTL_FX_FILTER,
        SoundParam::Seed => CTL_SEED,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SoundParams {
    pub model: SoundModel,
    // Synth
    pub waveform: u8,
    pub looped: bool,
    pub brightness: u8,
    pub pulse_width: u8,
    pub sub_mix: u8,
    pub pitch_start: i8,
    pub pitch_end: i8,
    pub pitch_time_ms: u16,
    pub attack_ms: u16,
    pub decay_pct: u8,
    pub synth_length_ms: u16,
    // Drum
    pub drum_pitch_start: u16,
    pub drum_pitch_end: u16,
    pub drum_pitch_decay: u16,
    pub drum_length_ms: u16,
    pub drum_body_decay: u16,
    pub noise_mix: u8,
    pub noise_decay: u16,
    pub noise_tone: u8,
    pub click: u8,
    // FX
    pub fx_duration_ms: u16,
    pub fx_start_hz: u16,
    pub fx_end_hz: u16,
    pub fx_tone_mix: u8,
    pub fx_filter: u8,
    // Shared random seed
    pub seed: u16,
}

impl SoundParams {
    pub fn defaults(model: SoundModel) -> Self {
        Self {
            model,
            waveform: WAVE_SAW,
            looped: true,
            brightness: 8,
            pulse_width: 50,
            sub_mix: 0,
            pitch_start: 0,
            pitch_end: 0,
            pitch_time_ms: 100,
            attack_ms: 0,
            decay_pct: 90,
            synth_length_ms: 400,
            drum_pitch_start: 180,
            drum_pitch_end: 55,
            drum_pitch_decay: 120,
            drum_length_ms: 300,
            drum_body_decay: 180,
            noise_mix: 20,
            noise_decay: 80,
            noise_tone: 70,
            click: 10,
            fx_duration_ms: 700,
            fx_start_hz: 160,
            fx_end_hz: 1200,
            fx_tone_mix: 32,
            fx_filter: 70,
            seed: 1,
        }
    }

    pub fn controls(&self) -> &'static [ControlDef] {
        match self.model {
            SoundModel::Synth if self.looped => &SYNTH_LOOP_CONTROLS,
            SoundModel::Synth => &SYNTH_ONESHOT_CONTROLS,
            SoundModel::Drum => &DRUM_CONTROLS,
            SoundModel::Fx => &FX_CONTROLS,
        }
    }

    pub fn get_param(&self, param: SoundParam) -> i32 {
        match param {
            SoundParam::Waveform => self.waveform as i32,
            SoundParam::Loop => self.looped as i32,
            SoundParam::Brightness => self.brightness as i32,
            SoundParam::PulseWidth => self.pulse_width as i32,
            SoundParam::SubMix => self.sub_mix as i32,
            SoundParam::PitchStart => self.pitch_start as i32,
            SoundParam::PitchEnd => self.pitch_end as i32,
            SoundParam::PitchTime => self.pitch_time_ms as i32,
            SoundParam::Attack => self.attack_ms as i32,
            SoundParam::Decay => self.decay_pct as i32,
            SoundParam::SynthLength => self.synth_length_ms as i32,
            SoundParam::DrumPitchStart => self.drum_pitch_start as i32,
            SoundParam::DrumPitchEnd => self.drum_pitch_end as i32,
            SoundParam::DrumPitchDecay => self.drum_pitch_decay as i32,
            SoundParam::DrumLength => self.drum_length_ms as i32,
            SoundParam::BodyDecay => self.drum_body_decay as i32,
            SoundParam::NoiseMix => self.noise_mix as i32,
            SoundParam::NoiseDecay => self.noise_decay as i32,
            SoundParam::NoiseTone => self.noise_tone as i32,
            SoundParam::Click => self.click as i32,
            SoundParam::FxDuration => self.fx_duration_ms as i32,
            SoundParam::FxStart => self.fx_start_hz as i32,
            SoundParam::FxEnd => self.fx_end_hz as i32,
            SoundParam::FxToneMix => self.fx_tone_mix as i32,
            SoundParam::FxFilter => self.fx_filter as i32,
            SoundParam::Seed => self.seed as i32,
        }
    }

    pub fn set_param(&mut self, param: SoundParam, value: i32) {
        let def = param_def(param);
        let v = value.clamp(def.min, def.max);
        match param {
            SoundParam::Waveform => self.waveform = v as u8,
            SoundParam::Loop => self.looped = v != 0,
            SoundParam::Brightness => self.brightness = v as u8,
            SoundParam::PulseWidth => self.pulse_width = v as u8,
            SoundParam::SubMix => self.sub_mix = v as u8,
            SoundParam::PitchStart => self.pitch_start = v as i8,
            SoundParam::PitchEnd => self.pitch_end = v as i8,
            SoundParam::PitchTime => self.pitch_time_ms = v as u16,
            SoundParam::Attack => self.attack_ms = v as u16,
            SoundParam::Decay => self.decay_pct = v as u8,
            SoundParam::SynthLength => self.synth_length_ms = v as u16,
            SoundParam::DrumPitchStart => self.drum_pitch_start = v as u16,
            SoundParam::DrumPitchEnd => self.drum_pitch_end = v as u16,
            SoundParam::DrumPitchDecay => self.drum_pitch_decay = v as u16,
            SoundParam::DrumLength => self.drum_length_ms = v as u16,
            SoundParam::BodyDecay => self.drum_body_decay = v as u16,
            SoundParam::NoiseMix => self.noise_mix = v as u8,
            SoundParam::NoiseDecay => self.noise_decay = v as u16,
            SoundParam::NoiseTone => self.noise_tone = v as u8,
            SoundParam::Click => self.click = v as u8,
            SoundParam::FxDuration => self.fx_duration_ms = v as u16,
            SoundParam::FxStart => self.fx_start_hz = v as u16,
            SoundParam::FxEnd => self.fx_end_hz = v as u16,
            SoundParam::FxToneMix => self.fx_tone_mix = v as u8,
            SoundParam::FxFilter => self.fx_filter = v as u8,
            SoundParam::Seed => self.seed = v as u16,
        }
    }
}

pub fn waveform_name(value: i32) -> &'static str {
    match value.clamp(0, 4) {
        0 => "SINE",
        1 => "TRIANGLE",
        2 => "SAW",
        3 => "SQUARE",
        _ => "PULSE",
    }
}

pub fn format_param(param: SoundParam, value: i32) -> String {
    match param {
        SoundParam::Waveform => waveform_name(value).to_string(),
        SoundParam::Loop => {
            if value != 0 {
                "ON".to_string()
            } else {
                "OFF".to_string()
            }
        }
        SoundParam::PulseWidth
        | SoundParam::Decay
        | SoundParam::NoiseTone
        | SoundParam::FxFilter => format!("{}%", value),
        SoundParam::PitchStart | SoundParam::PitchEnd => format!("{:+} st", value),
        SoundParam::PitchTime
        | SoundParam::Attack
        | SoundParam::SynthLength
        | SoundParam::DrumPitchDecay
        | SoundParam::DrumLength
        | SoundParam::BodyDecay
        | SoundParam::NoiseDecay
        | SoundParam::FxDuration => format!("{} ms", value),
        SoundParam::DrumPitchStart
        | SoundParam::DrumPitchEnd
        | SoundParam::FxStart
        | SoundParam::FxEnd => {
            format!("{} Hz", value)
        }
        _ => format!("{}", value),
    }
}

#[derive(Clone, Copy)]
pub struct PresetInfo {
    pub name: &'static str,
    pub model: SoundModel,
}

pub static PRESET_META: &[PresetInfo] = &[
    PresetInfo {
        name: "Sub Sine",
        model: SoundModel::Synth,
    },
    PresetInfo {
        name: "Saw Bass",
        model: SoundModel::Synth,
    },
    PresetInfo {
        name: "Pulse Lead",
        model: SoundModel::Synth,
    },
    PresetInfo {
        name: "Chip Square",
        model: SoundModel::Synth,
    },
    PresetInfo {
        name: "Synth Pluck",
        model: SoundModel::Synth,
    },
    PresetInfo {
        name: "Soft Bell",
        model: SoundModel::Synth,
    },
    PresetInfo {
        name: "Kick",
        model: SoundModel::Drum,
    },
    PresetInfo {
        name: "Snare",
        model: SoundModel::Drum,
    },
    PresetInfo {
        name: "Clap",
        model: SoundModel::Drum,
    },
    PresetInfo {
        name: "Hat",
        model: SoundModel::Drum,
    },
    PresetInfo {
        name: "Tom",
        model: SoundModel::Drum,
    },
    PresetInfo {
        name: "Riser",
        model: SoundModel::Fx,
    },
    PresetInfo {
        name: "Downlifter",
        model: SoundModel::Fx,
    },
    PresetInfo {
        name: "Noise Sweep",
        model: SoundModel::Fx,
    },
    PresetInfo {
        name: "Laser",
        model: SoundModel::Fx,
    },
];

pub fn preset_count() -> usize {
    PRESET_META.len()
}

pub fn preset_info(index: usize) -> PresetInfo {
    PRESET_META[index % PRESET_META.len()]
}

pub fn preset_params(index: usize) -> SoundParams {
    let i = index % PRESET_META.len();
    let mut p = SoundParams::defaults(PRESET_META[i].model);
    match i {
        0 => {
            // Sub Sine
            p.waveform = WAVE_SINE;
            p.brightness = 1;
            p.sub_mix = 0;
        }
        1 => {
            // Saw Bass
            p.waveform = WAVE_SAW;
            p.brightness = 8;
            p.sub_mix = 24;
        }
        2 => {
            // Pulse Lead
            p.waveform = WAVE_PULSE;
            p.brightness = 10;
            p.pulse_width = 25;
            p.sub_mix = 0;
        }
        3 => {
            // Chip Square
            p.waveform = WAVE_SQUARE;
            p.brightness = 12;
            p.sub_mix = 8;
        }
        4 => {
            // Synth Pluck
            p.waveform = WAVE_SAW;
            p.brightness = 6;
            p.looped = false;
            p.pitch_start = 0;
            p.pitch_end = 0;
            p.pitch_time_ms = 100;
            p.attack_ms = 0;
            p.decay_pct = 95;
            p.synth_length_ms = 350;
        }
        5 => {
            // Soft Bell
            p.waveform = WAVE_TRIANGLE;
            p.brightness = 5;
            p.looped = false;
            p.pitch_start = 0;
            p.pitch_end = 0;
            p.attack_ms = 5;
            p.decay_pct = 85;
            p.synth_length_ms = 900;
        }
        6 => {
            // Kick
            p.drum_pitch_start = 180;
            p.drum_pitch_end = 55;
            p.drum_pitch_decay = 120;
            p.drum_length_ms = 300;
            p.drum_body_decay = 180;
            p.noise_mix = 6;
            p.noise_decay = 20;
            p.noise_tone = 60;
            p.click = 22;
            p.seed = 7;
        }
        7 => {
            // Snare
            p.drum_pitch_start = 240;
            p.drum_pitch_end = 150;
            p.drum_pitch_decay = 80;
            p.drum_length_ms = 260;
            p.drum_body_decay = 120;
            p.noise_mix = 50;
            p.noise_decay = 150;
            p.noise_tone = 85;
            p.click = 12;
            p.seed = 11;
        }
        8 => {
            // Clap
            p.drum_pitch_start = 320;
            p.drum_pitch_end = 200;
            p.drum_pitch_decay = 30;
            p.drum_length_ms = 300;
            p.drum_body_decay = 30;
            p.noise_mix = 64;
            p.noise_decay = 160;
            p.noise_tone = 75;
            p.click = 30;
            p.seed = 23;
        }
        9 => {
            // Hat
            p.drum_pitch_start = 1500;
            p.drum_pitch_end = 1200;
            p.drum_pitch_decay = 60;
            p.drum_length_ms = 90;
            p.drum_body_decay = 35;
            p.noise_mix = 64;
            p.noise_decay = 25;
            p.noise_tone = 95;
            p.click = 35;
            p.seed = 31;
        }
        10 => {
            // Tom
            p.drum_pitch_start = 160;
            p.drum_pitch_end = 90;
            p.drum_pitch_decay = 180;
            p.drum_length_ms = 350;
            p.drum_body_decay = 220;
            p.noise_mix = 10;
            p.noise_decay = 40;
            p.noise_tone = 50;
            p.click = 8;
            p.seed = 5;
        }
        11 => {
            // Riser
            p.fx_duration_ms = 900;
            p.fx_start_hz = 160;
            p.fx_end_hz = 1200;
            p.fx_tone_mix = 26;
            p.fx_filter = 80;
            p.seed = 3;
        }
        12 => {
            // Downlifter
            p.fx_duration_ms = 800;
            p.fx_start_hz = 1000;
            p.fx_end_hz = 110;
            p.fx_tone_mix = 22;
            p.fx_filter = 60;
            p.seed = 9;
        }
        13 => {
            // Noise Sweep
            p.fx_duration_ms = 700;
            p.fx_start_hz = 60;
            p.fx_end_hz = 2000;
            p.fx_tone_mix = 0;
            p.fx_filter = 90;
            p.seed = 17;
        }
        _ => {
            // Laser
            p.fx_duration_ms = 320;
            p.fx_start_hz = 1800;
            p.fx_end_hz = 180;
            p.fx_tone_mix = 64;
            p.fx_filter = 20;
            p.seed = 1;
        }
    }
    p
}

fn rng(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as i32 as f32) / (i32::MAX as f32)
}

fn normalize(data: &mut [f32], target_peak: f32) {
    let mut peak = 0.0f32;
    for &v in data.iter() {
        if v.is_finite() {
            peak = peak.max(v.abs());
        } else {
            peak = 1.0;
        }
    }
    if peak > 1e-6 {
        let scale = target_peak / peak;
        for v in data.iter_mut() {
            if v.is_finite() {
                *v = (*v * scale).clamp(-1.0, 1.0);
            } else {
                *v = 0.0;
            }
        }
    }
}

fn fade_tail(data: &mut [f32], frames: usize) {
    let n = data.len();
    let frames = frames.min(n);
    for i in 0..frames {
        let idx = n - frames + i;
        data[idx] *= i as f32 / frames.max(1) as f32;
    }
}

fn saw(phase: f32, harmonics: usize) -> f32 {
    let h = harmonics.clamp(1, 32);
    let mut s = 0.0f32;
    for k in 1..=h {
        s += (phase * k as f32).sin() / k as f32;
    }
    s * 0.55
}

fn square(phase: f32, harmonics: usize) -> f32 {
    let h = harmonics.clamp(1, 32);
    let mut s = 0.0f32;
    let mut k = 1usize;
    while k <= h {
        s += (phase * k as f32).sin() / k as f32;
        k += 2;
    }
    s * 0.8
}

fn triangle(phase: f32, harmonics: usize) -> f32 {
    let h = harmonics.clamp(1, 32);
    let mut s = 0.0f32;
    let mut k = 1usize;
    let mut sign = 1.0f32;
    while k <= h {
        let kf = k as f32;
        s += sign * (phase * kf).sin() / (kf * kf);
        sign = -sign;
        k += 2;
    }
    s * 0.9
}

fn wave_value(waveform: u8, phase: f32, brightness: u8, pulse_width: u8) -> f32 {
    match waveform {
        WAVE_SINE => phase.sin(),
        WAVE_TRIANGLE => triangle(phase, brightness as usize),
        WAVE_SAW => saw(phase, brightness as usize),
        WAVE_SQUARE => square(phase, brightness as usize),
        _ => {
            let duty = pulse_width.clamp(5, 95) as f32 / 100.0;
            let cyc = (phase / TAU).rem_euclid(1.0);
            if cyc < duty {
                0.7
            } else {
                -0.7
            }
        }
    }
}

fn synth_looped(p: &SoundParams) -> Vec<f32> {
    let frames = 64usize;
    let mut data = Vec::with_capacity(frames);
    for i in 0..frames {
        let phase = TAU * 2.0 * i as f32 / frames as f32;
        let w = wave_value(p.waveform, phase, p.brightness, p.pulse_width);
        let sub = (phase * 0.5).sin() * (p.sub_mix as f32 / 64.0) * 0.8;
        data.push(w + sub);
    }
    normalize(&mut data, 0.92);
    data
}

fn synth_oneshot(p: &SoundParams) -> Vec<f32> {
    let ms = p.synth_length_ms.clamp(40, 2000) as f32;
    let frames = ((ms * SR / 1000.0) as usize).clamp(32, MAX_SAMPLE_FRAMES);
    let mut data = Vec::with_capacity(frames);
    let mut phase = 0.0f32;
    let pitch_start = p.pitch_start as f32;
    let pitch_end = p.pitch_end as f32;
    let pitch_time = p.pitch_time_ms.max(1) as f32;
    let attack = p.attack_ms as f32;
    let decay = p.decay_pct as f32 / 100.0;
    for i in 0..frames {
        let t = i as f32 / frames as f32;
        let t_ms = t * ms;
        let offset = if (pitch_start - pitch_end).abs() > 0.01 {
            let k = (-t_ms / pitch_time).exp();
            pitch_end + (pitch_start - pitch_end) * k
        } else {
            pitch_end
        };
        let freq = 261.63 * 2f32.powf(offset / 12.0);
        phase += TAU * freq / SR;
        let w = wave_value(p.waveform, phase, p.brightness, p.pulse_width);
        let sub = (phase * 0.5).sin() * (p.sub_mix as f32 / 64.0) * 0.8;
        let attack_gain = if attack <= 0.0 {
            1.0
        } else {
            (t_ms / attack).min(1.0)
        };
        let decay_gain = (1.0 - decay * t).max(0.0);
        data.push((w + sub) * attack_gain * decay_gain);
    }
    fade_tail(&mut data, (SR * 0.004) as usize);
    normalize(&mut data, 0.93);
    data
}

fn drum_oneshot(p: &SoundParams) -> Vec<f32> {
    let ms = p.drum_length_ms.clamp(30, 1500) as f32;
    let frames = ((ms * SR / 1000.0) as usize).clamp(32, MAX_SAMPLE_FRAMES);
    let mut data = Vec::with_capacity(frames);
    let mut phase = 0.0f32;
    let mut r = (p.seed as u32).wrapping_mul(0x9E37_79B1) ^ 0xA341_316C | 1;
    let mut hp_prev = 0.0f32;
    let pitch_start = p.drum_pitch_start.max(1) as f32;
    let pitch_end = p.drum_pitch_end.max(1) as f32;
    let pitch_decay = p.drum_pitch_decay.max(1) as f32;
    let body_decay = p.drum_body_decay.max(1) as f32;
    let noise_mix = p.noise_mix as f32 / 64.0;
    let noise_decay = p.noise_decay.max(1) as f32;
    let hp_coef = (p.noise_tone as f32 / 100.0) * 0.92;
    let click = p.click as f32 / 64.0;
    for i in 0..frames {
        let t_ms = i as f32 * 1000.0 / SR;
        let freq = pitch_end + (pitch_start - pitch_end) * (-t_ms / pitch_decay).exp();
        phase += TAU * freq / SR;
        let body = phase.sin() * (-t_ms / body_decay).exp();
        let noise = rng(&mut r);
        let hp = noise - hp_prev * hp_coef;
        hp_prev = noise;
        let noise_sig = hp * (-t_ms / noise_decay).exp() * noise_mix * 1.2;
        let click_sig = rng(&mut r) * (-t_ms / 0.8).exp() * click * 0.8;
        let attack = (t_ms / 0.6).min(1.0);
        data.push((body + noise_sig + click_sig) * attack);
    }
    fade_tail(&mut data, (SR * 0.004) as usize);
    normalize(&mut data, 0.93);
    data
}

fn fx_oneshot(p: &SoundParams) -> Vec<f32> {
    let ms = p.fx_duration_ms.clamp(100, 2000) as f32;
    let frames = ((ms * SR / 1000.0) as usize).clamp(32, MAX_SAMPLE_FRAMES);
    let mut data = Vec::with_capacity(frames);
    let start = p.fx_start_hz.max(1) as f32;
    let end = p.fx_end_hz.max(1) as f32;
    let rising = end >= start;
    let tone_mix = p.fx_tone_mix as f32 / 64.0;
    let filter_open = p.fx_filter as f32 / 100.0;
    let mut phase = 0.0f32;
    let mut lp = 0.0f32;
    let mut r = (p.seed as u32).wrapping_mul(0x85EB_CA6B) ^ 0xC2B2_AE35 | 1;
    for i in 0..frames {
        let t = i as f32 / frames as f32;
        let freq = start * (end / start).powf(t);
        phase += TAU * freq / SR;
        let noise = rng(&mut r);
        let motion = if rising { t } else { 1.0 - t };
        let coeff = 0.02 + filter_open * 0.4 * motion;
        lp += (noise - lp) * coeff;
        let mixed = phase.sin() * tone_mix + lp * (1.0 - tone_mix) * 1.4;
        let env = if rising {
            t.powf(1.2)
        } else {
            (1.0 - t).powf(1.4)
        };
        let attack = (t / 0.02).min(1.0);
        data.push(mixed * env * attack);
    }
    fade_tail(&mut data, (SR * 0.004) as usize);
    normalize(&mut data, 0.93);
    data
}

/// Generate a playable XM sample from the Sound Lab parameters.
pub fn generate_sound(params: &SoundParams, name: &str) -> Sample {
    let looped = params.model == SoundModel::Synth && params.looped;
    let data = match params.model {
        SoundModel::Synth if params.looped => synth_looped(params),
        SoundModel::Synth => synth_oneshot(params),
        SoundModel::Drum => drum_oneshot(params),
        SoundModel::Fx => fx_oneshot(params),
    };
    let len = data.len() as u32;
    Sample {
        name: name.chars().take(22).collect(),
        data,
        volume: 56,
        finetune: 0,
        panning: 128,
        rel_note: 0,
        loop_start: 0,
        loop_length: if looped { len } else { 0 },
        loop_type: if looped {
            LoopType::Forward
        } else {
            LoopType::None
        },
        bits: 16,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_are_valid_and_generate_clean_samples() {
        assert!(preset_count() >= 12);
        let mut names = Vec::new();
        for i in 0..preset_count() {
            let info = preset_info(i);
            assert!(
                !names.contains(&info.name),
                "duplicate preset {}",
                info.name
            );
            names.push(info.name);
            let p = preset_params(i);
            assert_eq!(p.model, info.model);
            // Every control value stays within its bounds after setting.
            for c in p.controls() {
                let v = p.get_param(c.param);
                assert!(v >= c.min && v <= c.max, "{} out of range", info.name);
            }
            let s = generate_sound(&p, info.name);
            assert!(!s.data.is_empty());
            assert_eq!(s.name, info.name.chars().take(22).collect::<String>());
            let mut peak = 0.0f32;
            for &v in &s.data {
                assert!(v.is_finite(), "{} non-finite", info.name);
                assert!(v.abs() <= 1.0 + 1e-5, "{} clipping", info.name);
                peak = peak.max(v.abs());
            }
            assert!(peak > 0.5, "{} too quiet", info.name);
            if p.model == SoundModel::Synth && p.looped {
                assert!(s.has_valid_loop(), "{} loop invalid", info.name);
            } else {
                assert_eq!(s.loop_type, LoopType::None);
            }
        }
    }

    #[test]
    fn waveform_controls_and_seed_are_deterministic() {
        let mut p = SoundParams::defaults(SoundModel::Synth);
        p.looped = false;
        p.waveform = WAVE_SQUARE;
        p.brightness = 12;
        p.synth_length_ms = 120;
        let a = generate_sound(&p, "Sq");
        let b = generate_sound(&p, "Sq");
        assert_eq!(a.data, b.data);
        // Every waveform produces a non-silent sample.
        for w in 0..=4u8 {
            p.waveform = w;
            let s = generate_sound(&p, "W");
            assert!(s.data.iter().any(|v| v.abs() > 0.05), "wave {w} silent");
        }
        // Drum/FX noise is seed-deterministic and varies with seed.
        let mut d1 = SoundParams::defaults(SoundModel::Drum);
        d1.seed = 5;
        let first = generate_sound(&d1, "D").data;
        let again = generate_sound(&d1, "D").data;
        assert_eq!(first, again);
        d1.seed = 6;
        let other = generate_sound(&d1, "D").data;
        assert_ne!(first, other);
        // Looped synth toggling hides envelope-only controls.
        let mut lp = SoundParams::defaults(SoundModel::Synth);
        lp.looped = true;
        assert_eq!(lp.controls().len(), 5);
        lp.set_param(SoundParam::Loop, 0);
        assert_eq!(lp.controls().len(), 11);
    }
}
