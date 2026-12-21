//! Offline sample synthesis used by the Sound Lab editor.
//!
//! Sound Lab generates plain mono XM-ready samples from a compact parameter
//! set (Synth oscillator, Drum percussion, FX sweep, or a Chip voice rendered
//! by `crate::chipsynth`). Everything is deterministic for a given seed so
//! presets and random variations are reproducible.

use std::f32::consts::TAU;

use crate::chipsynth::{self, ChipSpec};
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
    Chip,
}

impl SoundModel {
    /// Preset categories in list order.
    pub const ALL: [SoundModel; 4] = [
        SoundModel::Synth,
        SoundModel::Drum,
        SoundModel::Fx,
        SoundModel::Chip,
    ];

    pub fn label(self) -> &'static str {
        match self {
            SoundModel::Synth => "SYNTH",
            SoundModel::Drum => "DRUM",
            SoundModel::Fx => "FX",
            SoundModel::Chip => "CHIP",
        }
    }

    pub fn index(self) -> usize {
        self as usize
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
    // Chip
    Chip,
    ChipWave,
    ChipLength,
    ChipPitch,
    NoiseRate,
    ChipPulseWidth,
    PwmDepth,
    PwmRate,
    MorphTo,
    MorphTime,
    Volume,
    NesDecay,
    Sustain,
    Quant4,
    SidAttack,
    SidDecay,
    SidRelease,
    Filter,
    Cutoff,
    CutoffEnd,
    Resonance,
    FilterTime,
    Arp,
    ArpSpeed,
    Sweep,
    SweepTime,
    VibDepth,
    VibRate,
}

/// All Sound Lab parameters in `SoundParam::index` order.
const ALL_PARAMS: [SoundParam; 54] = [
    SoundParam::Waveform,
    SoundParam::Loop,
    SoundParam::Brightness,
    SoundParam::PulseWidth,
    SoundParam::SubMix,
    SoundParam::PitchStart,
    SoundParam::PitchEnd,
    SoundParam::PitchTime,
    SoundParam::Attack,
    SoundParam::Decay,
    SoundParam::SynthLength,
    SoundParam::DrumPitchStart,
    SoundParam::DrumPitchEnd,
    SoundParam::DrumPitchDecay,
    SoundParam::DrumLength,
    SoundParam::BodyDecay,
    SoundParam::NoiseMix,
    SoundParam::NoiseDecay,
    SoundParam::NoiseTone,
    SoundParam::Click,
    SoundParam::FxDuration,
    SoundParam::FxStart,
    SoundParam::FxEnd,
    SoundParam::FxToneMix,
    SoundParam::FxFilter,
    SoundParam::Seed,
    SoundParam::Chip,
    SoundParam::ChipWave,
    SoundParam::ChipLength,
    SoundParam::ChipPitch,
    SoundParam::NoiseRate,
    SoundParam::ChipPulseWidth,
    SoundParam::PwmDepth,
    SoundParam::PwmRate,
    SoundParam::MorphTo,
    SoundParam::MorphTime,
    SoundParam::Volume,
    SoundParam::NesDecay,
    SoundParam::Sustain,
    SoundParam::Quant4,
    SoundParam::SidAttack,
    SoundParam::SidDecay,
    SoundParam::SidRelease,
    SoundParam::Filter,
    SoundParam::Cutoff,
    SoundParam::CutoffEnd,
    SoundParam::Resonance,
    SoundParam::FilterTime,
    SoundParam::Arp,
    SoundParam::ArpSpeed,
    SoundParam::Sweep,
    SoundParam::SweepTime,
    SoundParam::VibDepth,
    SoundParam::VibRate,
];

impl SoundParam {
    pub fn index(self) -> usize {
        self as usize
    }

    pub fn from_index(idx: usize) -> Self {
        ALL_PARAMS.get(idx).copied().unwrap_or(SoundParam::Seed)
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
const CTL_CHIP: ControlDef = ctl(SoundParam::Chip, "Chip", 0, 2, 1);
const CTL_CHIP_WAVE: ControlDef = ctl(SoundParam::ChipWave, "Wave", 0, 7, 1);
const CTL_CHIP_LEN: ControlDef = ctl(SoundParam::ChipLength, "Length", 20, 2000, 10);
const CTL_CHIP_PITCH: ControlDef = ctl(SoundParam::ChipPitch, "Pitch", -36, 36, 1);
const CTL_NOISE_RATE: ControlDef = ctl(SoundParam::NoiseRate, "Noise Rate", 0, 15, 1);
const CTL_CHIP_PW: ControlDef = ctl(SoundParam::ChipPulseWidth, "Pulse Width", 5, 95, 5);
const CTL_PWM_DEPTH: ControlDef = ctl(SoundParam::PwmDepth, "PWM Depth", 0, 45, 5);
const CTL_PWM_RATE: ControlDef = ctl(SoundParam::PwmRate, "PWM Rate", 5, 80, 5);
const CTL_MORPH_TO: ControlDef = ctl(SoundParam::MorphTo, "Morph To", 0, 8, 1);
const CTL_MORPH_TIME: ControlDef = ctl(SoundParam::MorphTime, "Morph Time", 50, 2000, 50);
const CTL_VOLUME: ControlDef = ctl(SoundParam::Volume, "Volume", 1, 15, 1);
const CTL_NES_DECAY: ControlDef = ctl(SoundParam::NesDecay, "Decay", 0, 16, 1);
const CTL_SUSTAIN: ControlDef = ctl(SoundParam::Sustain, "Sustain", 0, 15, 1);
const CTL_QUANT4: ControlDef = ctl(SoundParam::Quant4, "4-bit Volume", 0, 1, 1);
const CTL_SID_ATTACK: ControlDef = ctl(SoundParam::SidAttack, "Attack", 0, 15, 1);
const CTL_SID_DECAY: ControlDef = ctl(SoundParam::SidDecay, "Decay", 0, 15, 1);
const CTL_SID_RELEASE: ControlDef = ctl(SoundParam::SidRelease, "Release", 0, 15, 1);
const CTL_FILTER: ControlDef = ctl(SoundParam::Filter, "Filter", 0, 3, 1);
const CTL_CUTOFF: ControlDef = ctl(SoundParam::Cutoff, "Cutoff", 50, 12000, 50);
const CTL_CUTOFF_END: ControlDef = ctl(SoundParam::CutoffEnd, "Cutoff End", 50, 12000, 50);
const CTL_RESONANCE: ControlDef = ctl(SoundParam::Resonance, "Resonance", 0, 15, 1);
const CTL_FILTER_TIME: ControlDef = ctl(SoundParam::FilterTime, "Sweep Time", 10, 2000, 10);
const CTL_ARP: ControlDef = ctl(SoundParam::Arp, "Arpeggio", 0, 9, 1);
const CTL_ARP_SPEED: ControlDef = ctl(SoundParam::ArpSpeed, "Arp Speed", 1, 12, 1);
const CTL_SWEEP: ControlDef = ctl(SoundParam::Sweep, "Pitch Sweep", -48, 48, 1);
const CTL_SWEEP_TIME: ControlDef = ctl(SoundParam::SweepTime, "Sweep Time", 10, 1000, 10);
const CTL_VIB_DEPTH: ControlDef = ctl(SoundParam::VibDepth, "Vibrato", 0, 100, 5);
const CTL_VIB_RATE: ControlDef = ctl(SoundParam::VibRate, "Vib Rate", 5, 120, 5);

/// Page names of the CHIP model's parameter tabs.
pub const CHIP_PAGES: [&str; 4] = ["TONE", "ENV", "FILTER", "MOD"];

/// Which CHIP page a parameter lives on (0 = TONE .. 3 = MOD).
pub fn chip_page(param: SoundParam) -> usize {
    match param {
        SoundParam::Volume
        | SoundParam::NesDecay
        | SoundParam::Sustain
        | SoundParam::Quant4
        | SoundParam::SidAttack
        | SoundParam::SidDecay
        | SoundParam::SidRelease => 1,
        SoundParam::Filter
        | SoundParam::Cutoff
        | SoundParam::CutoffEnd
        | SoundParam::Resonance
        | SoundParam::FilterTime => 2,
        SoundParam::Arp
        | SoundParam::ArpSpeed
        | SoundParam::Sweep
        | SoundParam::SweepTime
        | SoundParam::VibDepth
        | SoundParam::VibRate => 3,
        _ => 0,
    }
}

/// CHIP controls relevant to the current chip/waveform, in page order.
/// Dependent controls (Arp Speed, Sweep Time, ...) only appear once their
/// parent is switched on, and always after it.
fn chip_controls(c: &ChipSpec) -> Vec<ControlDef> {
    let mut v = vec![CTL_CHIP, CTL_CHIP_WAVE];
    if chipsynth::is_noise(c.chip, c.wave) {
        v.push(CTL_NOISE_RATE);
    }
    if chipsynth::has_pulse_width(c.chip, c.wave) {
        v.push(CTL_CHIP_PW);
        v.push(CTL_PWM_DEPTH);
        if c.pwm_depth > 0 {
            v.push(CTL_PWM_RATE);
        }
    }
    if c.chip == chipsynth::CHIP_WAVE {
        v.push(CTL_MORPH_TO);
        if c.wave_b > 0 {
            v.push(CTL_MORPH_TIME);
        }
    }
    v.push(CTL_CHIP_PITCH);
    v.push(CTL_LOOP);
    if !c.looped {
        v.push(CTL_CHIP_LEN);
    }
    if c.chip == chipsynth::CHIP_SID {
        v.extend([CTL_SID_ATTACK, CTL_SID_DECAY, CTL_SUSTAIN]);
        if !c.looped {
            v.push(CTL_SID_RELEASE);
        }
        v.push(CTL_FILTER);
        if c.filter != chipsynth::FILTER_OFF {
            v.extend([CTL_CUTOFF, CTL_CUTOFF_END, CTL_RESONANCE]);
            if c.cutoff != c.cutoff_end {
                v.push(CTL_FILTER_TIME);
            }
        }
    } else if chipsynth::has_volume_env(c.chip, c.wave) {
        v.extend([CTL_VOLUME, CTL_NES_DECAY]);
        if c.nes_decay > 0 {
            v.push(CTL_SUSTAIN);
        }
        v.push(CTL_QUANT4);
    }
    v.push(CTL_ARP);
    if c.arp > 0 {
        v.push(CTL_ARP_SPEED);
    }
    v.push(CTL_SWEEP);
    if c.sweep != 0 {
        v.push(CTL_SWEEP_TIME);
    }
    v.push(CTL_VIB_DEPTH);
    if c.vib_depth > 0 {
        v.push(CTL_VIB_RATE);
    }
    v
}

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
        SoundParam::Chip => CTL_CHIP,
        SoundParam::ChipWave => CTL_CHIP_WAVE,
        SoundParam::ChipLength => CTL_CHIP_LEN,
        SoundParam::ChipPitch => CTL_CHIP_PITCH,
        SoundParam::NoiseRate => CTL_NOISE_RATE,
        SoundParam::ChipPulseWidth => CTL_CHIP_PW,
        SoundParam::PwmDepth => CTL_PWM_DEPTH,
        SoundParam::PwmRate => CTL_PWM_RATE,
        SoundParam::MorphTo => CTL_MORPH_TO,
        SoundParam::MorphTime => CTL_MORPH_TIME,
        SoundParam::Volume => CTL_VOLUME,
        SoundParam::NesDecay => CTL_NES_DECAY,
        SoundParam::Sustain => CTL_SUSTAIN,
        SoundParam::Quant4 => CTL_QUANT4,
        SoundParam::SidAttack => CTL_SID_ATTACK,
        SoundParam::SidDecay => CTL_SID_DECAY,
        SoundParam::SidRelease => CTL_SID_RELEASE,
        SoundParam::Filter => CTL_FILTER,
        SoundParam::Cutoff => CTL_CUTOFF,
        SoundParam::CutoffEnd => CTL_CUTOFF_END,
        SoundParam::Resonance => CTL_RESONANCE,
        SoundParam::FilterTime => CTL_FILTER_TIME,
        SoundParam::Arp => CTL_ARP,
        SoundParam::ArpSpeed => CTL_ARP_SPEED,
        SoundParam::Sweep => CTL_SWEEP,
        SoundParam::SweepTime => CTL_SWEEP_TIME,
        SoundParam::VibDepth => CTL_VIB_DEPTH,
        SoundParam::VibRate => CTL_VIB_RATE,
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
    // Chip (NES / SID / wavetable voice)
    pub chip: ChipSpec,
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
            chip: ChipSpec::default(),
        }
    }

    /// Controls shown for the current model (and, for CHIP, the current
    /// chip/waveform and enabled modulators).
    pub fn controls(&self) -> Vec<ControlDef> {
        match self.model {
            SoundModel::Synth if self.looped => SYNTH_LOOP_CONTROLS.to_vec(),
            SoundModel::Synth => SYNTH_ONESHOT_CONTROLS.to_vec(),
            SoundModel::Drum => DRUM_CONTROLS.to_vec(),
            SoundModel::Fx => FX_CONTROLS.to_vec(),
            SoundModel::Chip => chip_controls(&self.chip),
        }
    }

    /// True when the generated sample has a sustain loop.
    pub fn is_looped(&self) -> bool {
        match self.model {
            SoundModel::Synth => self.looped,
            SoundModel::Chip => self.chip.looped,
            _ => false,
        }
    }

    /// Value text for a control, including chip-dependent names.
    pub fn format_param(&self, param: SoundParam) -> String {
        let value = self.get_param(param);
        match param {
            SoundParam::ChipWave => chipsynth::wave_name(self.chip.chip, value as u8).to_string(),
            _ => format_param(param, value),
        }
    }

    pub fn get_param(&self, param: SoundParam) -> i32 {
        match param {
            SoundParam::Waveform => self.waveform as i32,
            SoundParam::Loop if self.model == SoundModel::Chip => self.chip.looped as i32,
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
            SoundParam::Chip => self.chip.chip as i32,
            SoundParam::ChipWave => self.chip.wave as i32,
            SoundParam::ChipLength => self.chip.length_ms as i32,
            SoundParam::ChipPitch => self.chip.pitch as i32,
            SoundParam::NoiseRate => self.chip.noise_rate as i32,
            SoundParam::ChipPulseWidth => self.chip.pulse_width as i32,
            SoundParam::PwmDepth => self.chip.pwm_depth as i32,
            SoundParam::PwmRate => self.chip.pwm_rate as i32,
            SoundParam::MorphTo => self.chip.wave_b as i32,
            SoundParam::MorphTime => self.chip.morph_ms as i32,
            SoundParam::Volume => self.chip.volume as i32,
            SoundParam::NesDecay => self.chip.nes_decay as i32,
            SoundParam::Sustain => self.chip.sustain as i32,
            SoundParam::Quant4 => self.chip.quant4 as i32,
            SoundParam::SidAttack => self.chip.sid_attack as i32,
            SoundParam::SidDecay => self.chip.sid_decay as i32,
            SoundParam::SidRelease => self.chip.sid_release as i32,
            SoundParam::Filter => self.chip.filter as i32,
            SoundParam::Cutoff => self.chip.cutoff as i32,
            SoundParam::CutoffEnd => self.chip.cutoff_end as i32,
            SoundParam::Resonance => self.chip.resonance as i32,
            SoundParam::FilterTime => self.chip.filter_ms as i32,
            SoundParam::Arp => self.chip.arp as i32,
            SoundParam::ArpSpeed => self.chip.arp_speed as i32,
            SoundParam::Sweep => self.chip.sweep as i32,
            SoundParam::SweepTime => self.chip.sweep_ms as i32,
            SoundParam::VibDepth => self.chip.vib_depth as i32,
            SoundParam::VibRate => self.chip.vib_rate as i32,
        }
    }

    pub fn set_param(&mut self, param: SoundParam, value: i32) {
        let def = param_def(param);
        let v = value.clamp(def.min, def.max);
        match param {
            SoundParam::Waveform => self.waveform = v as u8,
            SoundParam::Loop if self.model == SoundModel::Chip => self.chip.looped = v != 0,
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
            SoundParam::Chip => {
                self.chip.chip = v as u8;
                let max = chipsynth::wave_count(self.chip.chip) - 1;
                self.chip.wave = self.chip.wave.min(max);
            }
            SoundParam::ChipWave => {
                self.chip.wave = (v as u8).min(chipsynth::wave_count(self.chip.chip) - 1)
            }
            SoundParam::ChipLength => self.chip.length_ms = v as u16,
            SoundParam::ChipPitch => self.chip.pitch = v as i8,
            SoundParam::NoiseRate => self.chip.noise_rate = v as u8,
            SoundParam::ChipPulseWidth => self.chip.pulse_width = v as u8,
            SoundParam::PwmDepth => self.chip.pwm_depth = v as u8,
            SoundParam::PwmRate => self.chip.pwm_rate = v as u8,
            SoundParam::MorphTo => self.chip.wave_b = v as u8,
            SoundParam::MorphTime => self.chip.morph_ms = v as u16,
            SoundParam::Volume => self.chip.volume = v as u8,
            SoundParam::NesDecay => self.chip.nes_decay = v as u8,
            SoundParam::Sustain => self.chip.sustain = v as u8,
            SoundParam::Quant4 => self.chip.quant4 = v != 0,
            SoundParam::SidAttack => self.chip.sid_attack = v as u8,
            SoundParam::SidDecay => self.chip.sid_decay = v as u8,
            SoundParam::SidRelease => self.chip.sid_release = v as u8,
            SoundParam::Filter => self.chip.filter = v as u8,
            SoundParam::Cutoff => self.chip.cutoff = v as u16,
            SoundParam::CutoffEnd => self.chip.cutoff_end = v as u16,
            SoundParam::Resonance => self.chip.resonance = v as u8,
            SoundParam::FilterTime => self.chip.filter_ms = v as u16,
            SoundParam::Arp => self.chip.arp = v as u8,
            SoundParam::ArpSpeed => self.chip.arp_speed = v as u8,
            SoundParam::Sweep => self.chip.sweep = v as i8,
            SoundParam::SweepTime => self.chip.sweep_ms = v as u16,
            SoundParam::VibDepth => self.chip.vib_depth = v as u8,
            SoundParam::VibRate => self.chip.vib_rate = v as u8,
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

fn sid_time(ms: u32) -> String {
    if ms >= 10_000 {
        format!("{}s", ms / 1000)
    } else if ms >= 1000 {
        format!("{:.1}s", ms as f32 / 1000.0)
    } else {
        format!("{ms}ms")
    }
}

pub fn format_param(param: SoundParam, value: i32) -> String {
    match param {
        SoundParam::Waveform => waveform_name(value).to_string(),
        SoundParam::Chip => chipsynth::chip_name(value.clamp(0, 2) as u8).to_string(),
        SoundParam::ChipWave => format!("WAVE {value}"),
        SoundParam::NoiseRate => {
            let hz = chipsynth::noise_rate_hz(value.clamp(0, 15) as u8);
            if hz >= 10_000.0 {
                format!("${:X} {:.0} kHz", value, hz / 1000.0)
            } else if hz >= 1000.0 {
                format!("${:X} {:.1} kHz", value, hz / 1000.0)
            } else {
                format!("${:X} {:.0} Hz", value, hz)
            }
        }
        SoundParam::MorphTo => {
            if value <= 0 {
                "OFF".to_string()
            } else {
                chipsynth::table_name((value - 1) as u8).to_string()
            }
        }
        SoundParam::Volume => format!("{value}/15"),
        SoundParam::Sustain => format!("{value}/15"),
        SoundParam::NesDecay => {
            if value <= 0 {
                "OFF".to_string()
            } else {
                format!("{} ({}ms)", value, value * 15 * 1000 / 240)
            }
        }
        SoundParam::SidAttack => format!(
            "{} ({})",
            value,
            sid_time(chipsynth::SID_ATTACK_MS[value.clamp(0, 15) as usize])
        ),
        SoundParam::SidDecay | SoundParam::SidRelease => format!(
            "{} ({})",
            value,
            sid_time(chipsynth::SID_DECAY_MS[value.clamp(0, 15) as usize])
        ),
        SoundParam::Filter => chipsynth::filter_name(value.clamp(0, 3) as u8).to_string(),
        SoundParam::Arp => chipsynth::arp_name(value.clamp(0, 255) as u8).to_string(),
        SoundParam::ArpSpeed => format!("{} ({}ms)", value, (value * 1000 + 30) / 60),
        SoundParam::PwmRate | SoundParam::VibRate => {
            format!("{:.1} Hz", value as f32 / 10.0)
        }
        SoundParam::VibDepth => {
            if value <= 0 {
                "OFF".to_string()
            } else {
                format!("{value} ct")
            }
        }
        SoundParam::ChipPitch | SoundParam::Sweep => format!("{:+} st", value),
        SoundParam::ChipPulseWidth | SoundParam::PwmDepth => format!("{}%", value),
        SoundParam::ChipLength
        | SoundParam::MorphTime
        | SoundParam::FilterTime
        | SoundParam::SweepTime => format!("{} ms", value),
        SoundParam::Cutoff | SoundParam::CutoffEnd => format!("{} Hz", value),
        SoundParam::Loop | SoundParam::Quant4 => {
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
    PresetInfo {
        name: "NES Pulse Lead 25%",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "NES Thin Pulse 12.5%",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "NES Triangle Bass",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "NES Noise Hat",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "NES Noise Snare",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "NES Metal Snare",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "8-bit Kick",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "Laser Zap",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "Chip Arp Major",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "Chip Arp Minor",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "SID PWM Lead",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "SID Filter Bass",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "SID Saw Brass",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "SID Saw+Tri Lead",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "SID Noise Snare",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "GB Wave Bass",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "Wavetable Bell",
        model: SoundModel::Chip,
    },
    PresetInfo {
        name: "Wave Morph Organ",
        model: SoundModel::Chip,
    },
];

/// Index of the first CHIP preset.
pub const CHIP_PRESET_START: usize = 15;

pub fn preset_count() -> usize {
    PRESET_META.len()
}

pub fn preset_info(index: usize) -> PresetInfo {
    PRESET_META[index % PRESET_META.len()]
}

/// First preset index of a category (presets are grouped by model).
pub fn first_preset_of(model: SoundModel) -> usize {
    PRESET_META
        .iter()
        .position(|p| p.model == model)
        .unwrap_or(0)
}

fn chip_preset(i: usize) -> ChipSpec {
    use chipsynth::*;
    let mut c = ChipSpec::default();
    match i {
        0 => {
            // NES Pulse Lead 25%: hardware decay to a held level + vibrato.
            c.wave = NES_PULSE_25;
            c.nes_decay = 3;
            c.sustain = 10;
            c.vib_depth = 15;
            c.vib_rate = 55;
        }
        1 => {
            // NES Thin Pulse 12.5%: constant-volume reedy lead.
            c.wave = NES_PULSE_12;
            c.volume = 13;
        }
        2 => {
            // NES Triangle Bass: the 4-bit stepped triangle (no volume on HW).
            c.wave = NES_TRIANGLE;
        }
        3 => {
            // NES Noise Hat: fast long-mode noise, quick hardware decay.
            c.wave = NES_NOISE_LONG;
            c.noise_rate = 1;
            c.looped = false;
            c.length_ms = 120;
            c.nes_decay = 1;
            c.sustain = 0;
        }
        4 => {
            // NES Noise Snare: long-mode noise falling in rate.
            c.wave = NES_NOISE_LONG;
            c.noise_rate = 5;
            c.looped = false;
            c.length_ms = 260;
            c.nes_decay = 3;
            c.sustain = 0;
            c.sweep = 12;
            c.sweep_ms = 70;
        }
        5 => {
            // NES Metal Snare: short-mode (93-step) metallic noise.
            c.wave = NES_NOISE_SHORT;
            c.noise_rate = 4;
            c.looped = false;
            c.length_ms = 300;
            c.nes_decay = 4;
            c.sustain = 0;
            c.sweep = 7;
            c.sweep_ms = 50;
        }
        6 => {
            // 8-bit Kick: triangle with a fast downward pitch sweep.
            c.wave = NES_TRIANGLE;
            c.looped = false;
            c.length_ms = 160;
            c.pitch = -24;
            c.sweep = 30;
            c.sweep_ms = 90;
        }
        7 => {
            // Laser Zap: thin pulse diving two octaves.
            c.wave = NES_PULSE_12;
            c.looped = false;
            c.length_ms = 300;
            c.pitch = 12;
            c.sweep = 24;
            c.sweep_ms = 240;
            c.nes_decay = 4;
            c.sustain = 0;
        }
        8 => {
            // Chip Arp Major: classic 0-4-7 frame arpeggio.
            c.wave = NES_PULSE_50;
            c.arp = 1;
            c.arp_speed = 2;
            c.volume = 14;
            c.nes_decay = 2;
            c.sustain = 9;
        }
        9 => {
            // Chip Arp Minor: 0-3-7 frame arpeggio.
            c.wave = NES_PULSE_25;
            c.arp = 2;
            c.arp_speed = 2;
            c.volume = 14;
            c.nes_decay = 2;
            c.sustain = 9;
        }
        10 => {
            // SID PWM Lead: pulse-width sweep plus vibrato.
            c.chip = CHIP_SID;
            c.wave = SID_PULSE;
            c.pulse_width = 50;
            c.pwm_depth = 35;
            c.pwm_rate = 15;
            c.sid_attack = 1;
            c.sid_decay = 6;
            c.sustain = 12;
            c.vib_depth = 15;
            c.vib_rate = 55;
        }
        11 => {
            // SID Filter Bass: resonant low-pass closing on a saw.
            c.chip = CHIP_SID;
            c.wave = SID_SAW;
            c.filter = FILTER_LP;
            c.cutoff = 2500;
            c.cutoff_end = 350;
            c.resonance = 10;
            c.filter_ms = 250;
            c.sid_attack = 0;
            c.sid_decay = 5;
            c.sustain = 10;
        }
        12 => {
            // SID Saw Brass: slow attack, opening filter, vibrato.
            c.chip = CHIP_SID;
            c.wave = SID_SAW;
            c.filter = FILTER_LP;
            c.cutoff = 500;
            c.cutoff_end = 3000;
            c.resonance = 4;
            c.filter_ms = 150;
            c.sid_attack = 3;
            c.sid_decay = 6;
            c.sustain = 11;
            c.vib_depth = 15;
            c.vib_rate = 50;
        }
        13 => {
            // SID Saw+Tri Lead: AND-combined waveform.
            c.chip = CHIP_SID;
            c.wave = SID_SAW_TRI;
            c.sid_attack = 1;
            c.sid_decay = 4;
            c.sustain = 12;
        }
        14 => {
            // SID Noise Snare: high-passed 23-bit LFSR noise.
            c.chip = CHIP_SID;
            c.wave = SID_NOISE;
            c.noise_rate = 3;
            c.looped = false;
            c.length_ms = 180;
            c.sid_attack = 0;
            c.sid_decay = 5;
            c.sustain = 0;
            c.sid_release = 3;
            c.filter = FILTER_HP;
            c.cutoff = 900;
            c.cutoff_end = 900;
            c.resonance = 4;
            c.sweep = 12;
            c.sweep_ms = 80;
        }
        15 => {
            // GB Wave Bass: saturated-sine 4-bit wavetable.
            c.chip = CHIP_WAVE;
            c.wave = TABLE_BASS;
        }
        16 => {
            // Wavetable Bell: bell table fading into a sine.
            c.chip = CHIP_WAVE;
            c.wave = TABLE_BELL;
            c.wave_b = TABLE_SINE + 1;
            c.morph_ms = 600;
            c.looped = false;
            c.length_ms = 1200;
            c.nes_decay = 8;
            c.sustain = 0;
        }
        _ => {
            // Wave Morph Organ: organ <-> square ping-pong morph.
            c.chip = CHIP_WAVE;
            c.wave = TABLE_ORGAN;
            c.wave_b = TABLE_SQUARE + 1;
            c.morph_ms = 800;
            c.volume = 13;
        }
    }
    c
}

pub fn preset_params(index: usize) -> SoundParams {
    let i = index % PRESET_META.len();
    let mut p = SoundParams::defaults(PRESET_META[i].model);
    if i >= CHIP_PRESET_START {
        p.chip = chip_preset(i - CHIP_PRESET_START);
        return p;
    }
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
    if params.model == SoundModel::Chip {
        // Chip voices render at 33452 Hz with relative note +24 so a C-4
        // cycle is exactly 128 frames; finetune trims the last cents.
        let r = chipsynth::render(&params.chip);
        let looped = r.loop_len > 0;
        return Sample {
            name: name.chars().take(22).collect(),
            data: r.data,
            volume: 56,
            finetune: r.finetune,
            panning: 128,
            rel_note: chipsynth::CHIP_REL_NOTE,
            loop_start: r.loop_start as u32,
            loop_length: r.loop_len as u32,
            loop_type: if looped {
                LoopType::Forward
            } else {
                LoopType::None
            },
            bits: 16,
        };
    }
    let looped = params.model == SoundModel::Synth && params.looped;
    let data = match params.model {
        SoundModel::Synth if params.looped => synth_looped(params),
        SoundModel::Synth => synth_oneshot(params),
        SoundModel::Drum => drum_oneshot(params),
        // Chip is rendered by `chipsynth` above.
        SoundModel::Fx | SoundModel::Chip => fx_oneshot(params),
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
            if p.is_looped() {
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

    #[test]
    fn chip_presets_cover_every_chip_and_play_in_tune() {
        let start = first_preset_of(SoundModel::Chip);
        assert_eq!(start, CHIP_PRESET_START);
        let chips: Vec<u8> = (start..preset_count())
            .map(|i| preset_params(i).chip.chip)
            .collect();
        assert!(chips.len() >= 12);
        for c in 0..chipsynth::CHIP_COUNT {
            assert!(chips.contains(&c), "no preset for chip {c}");
        }
        for i in start..preset_count() {
            let info = preset_info(i);
            assert!(info.name.len() <= 20, "{} too long for the list", info.name);
            let p = preset_params(i);
            let s = generate_sound(&p, info.name);
            assert_eq!(s.rel_note, chipsynth::CHIP_REL_NOTE);
            assert!(s.data.len() <= MAX_SAMPLE_FRAMES);
            // Base note within a few cents of C-4 once finetune is applied.
            if !chipsynth::is_noise(p.chip.chip, p.chip.wave) {
                assert!(
                    s.finetune.abs() <= 4,
                    "{}: finetune {}",
                    info.name,
                    s.finetune
                );
            }
            // Every shown control is in range and pages are ordered.
            let ctrls = p.controls();
            let mut last_page = 0;
            for c in &ctrls {
                let page = chip_page(c.param);
                assert!(page >= last_page, "{}: page order", info.name);
                last_page = page;
                let v = p.get_param(c.param);
                assert!(v >= c.min && v <= c.max, "{} {:?}", info.name, c.param);
                assert!(!p.format_param(c.param).is_empty());
                assert!(p.format_param(c.param).len() <= 11, "{:?} text", c.param);
            }
        }
        // Param indices round-trip through from_index.
        for (i, &param) in ALL_PARAMS.iter().enumerate() {
            assert_eq!(param.index(), i);
            assert_eq!(SoundParam::from_index(i), param);
        }
        // Switching chips clamps the waveform; Loop edits the chip loop flag.
        let mut p = preset_params(start + 5); // NES Metal Snare (wave 6)
        p.set_param(SoundParam::Chip, chipsynth::CHIP_WAVE as i32);
        assert_eq!(p.chip.wave, 6);
        p.set_param(SoundParam::ChipWave, 99);
        assert_eq!(p.chip.wave, chipsynth::TABLE_COUNT - 1);
        p.set_param(SoundParam::Loop, 1);
        assert!(p.chip.looped && p.is_looped());
        assert!(generate_sound(&p, "x").has_valid_loop());
    }
}
