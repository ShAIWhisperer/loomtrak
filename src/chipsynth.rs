//! Chip-style sound generators for Sound Lab's CHIP model.
//!
//! Three classic sound chips are modelled at the waveform level and rendered
//! offline into ordinary tracker samples:
//!
//! - **NES 2A03:** 8-step pulse sequences (12.5/25/50/75% duty), the 32-step
//!   4-bit triangle and the 15-bit LFSR noise channel (long 32767-step and
//!   short 93-step "metallic" modes) clocked at the NTSC period-table rates,
//!   with a 4-bit volume and hardware-style decay envelope.
//! - **C64 SID:** 24-bit phase accumulator with 12-bit pulse (with PWM), saw,
//!   triangle, 23-bit LFSR noise and AND-combined waveforms, SID-table ADSR
//!   and a resonant 12 dB state-variable filter (LP/BP/HP) with cutoff sweep.
//! - **Wavetable (Game Boy / Namco style):** 32-entry 4-bit tables with
//!   optional morphing between two tables.
//!
//! Arpeggio, pitch sweep and vibrato are baked into the sample. Samples are
//! rendered at 33452 Hz (4 x 8363) with relative note +24, so a base-note
//! cycle is exactly 128 frames and every hardware sequence step lands on
//! whole frames; finetune corrects the remaining <2 cent offset so C-4 plays
//! C-4. Sustaining sounds get loop points chosen so the waveform phase and all
//! modulators line up at the seam.

use std::f64::consts::PI;

use crate::model::MAX_SAMPLE_FRAMES;

/// Render rate of chip samples (4 x the XM C-4 rate of 8363 Hz).
pub const CHIP_SR: f64 = 33452.0;
/// Relative note that makes C-4 play a `CHIP_SR` sample at its native rate.
pub const CHIP_REL_NOTE: i8 = 24;
/// Frames per waveform cycle at the base note (C-4, Pitch 0).
pub const BASE_PERIOD: usize = 128;
/// Equal-tempered C-4 (middle C) in Hz.
pub const C4_HZ: f64 = 261.625_565_300_6;

pub const CHIP_NES: u8 = 0;
pub const CHIP_SID: u8 = 1;
pub const CHIP_WAVE: u8 = 2;
pub const CHIP_COUNT: u8 = 3;

pub const NES_PULSE_12: u8 = 0;
pub const NES_PULSE_25: u8 = 1;
pub const NES_PULSE_50: u8 = 2;
pub const NES_PULSE_75: u8 = 3;
pub const NES_TRIANGLE: u8 = 4;
pub const NES_NOISE_LONG: u8 = 5;
pub const NES_NOISE_SHORT: u8 = 6;

pub const SID_PULSE: u8 = 0;
pub const SID_SAW: u8 = 1;
pub const SID_TRIANGLE: u8 = 2;
pub const SID_NOISE: u8 = 3;
pub const SID_SAW_TRI: u8 = 4;
pub const SID_PULSE_TRI: u8 = 5;
pub const SID_PULSE_SAW: u8 = 6;

pub const TABLE_SINE: u8 = 0;
pub const TABLE_TRIANGLE: u8 = 1;
pub const TABLE_SAW: u8 = 2;
pub const TABLE_SQUARE: u8 = 3;
pub const TABLE_PULSE: u8 = 4;
pub const TABLE_BELL: u8 = 5;
pub const TABLE_ORGAN: u8 = 6;
pub const TABLE_BASS: u8 = 7;
pub const TABLE_COUNT: u8 = 8;

pub const FILTER_OFF: u8 = 0;
pub const FILTER_LP: u8 = 1;
pub const FILTER_BP: u8 = 2;
pub const FILTER_HP: u8 = 3;

/// NTSC 2A03 CPU clock.
pub const NES_CPU_HZ: f64 = 1_789_773.0;
/// NTSC noise timer periods (CPU cycles per LFSR clock) for register $400E.
pub const NES_NOISE_PERIODS: [u16; 16] = [
    4, 8, 16, 32, 64, 96, 128, 160, 202, 254, 380, 508, 762, 1016, 2034, 4068,
];

/// NES pulse duty sequences (8 steps, as read by the hardware sequencer).
const NES_DUTY: [[u8; 8]; 4] = [
    [0, 1, 0, 0, 0, 0, 0, 0],
    [0, 1, 1, 0, 0, 0, 0, 0],
    [0, 1, 1, 1, 1, 0, 0, 0],
    [1, 0, 0, 1, 1, 1, 1, 1],
];

/// NES triangle: 32-step 4-bit sequence 15..0, 0..15.
const NES_TRI: [u8; 32] = [
    15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12,
    13, 14, 15,
];

/// SID attack times (ms) for ADSR register values 0..15.
pub const SID_ATTACK_MS: [u32; 16] = [
    2, 8, 16, 24, 38, 56, 68, 80, 100, 250, 500, 800, 1000, 3000, 5000, 8000,
];
/// SID decay/release times (ms) for ADSR register values 0..15.
pub const SID_DECAY_MS: [u32; 16] = [
    6, 24, 48, 72, 114, 168, 204, 240, 300, 750, 1500, 2400, 3000, 9000, 15000, 24000,
];

/// Baked arpeggio patterns: display name and semitone offsets.
pub static ARP_PATTERNS: &[(&str, &[i8])] = &[
    ("OFF", &[0]),
    ("0-4-7 MAJ", &[0, 4, 7]),
    ("0-3-7 MIN", &[0, 3, 7]),
    ("0-4-7-12", &[0, 4, 7, 12]),
    ("0-3-7-12", &[0, 3, 7, 12]),
    ("0-12 OCT", &[0, 12]),
    ("0-7 5TH", &[0, 7]),
    ("0-5-7 SUS", &[0, 5, 7]),
    ("0-3-6 DIM", &[0, 3, 6]),
    ("0-4-7-11", &[0, 4, 7, 11]),
];

pub fn chip_name(chip: u8) -> &'static str {
    match chip {
        CHIP_NES => "NES 2A03",
        CHIP_SID => "C64 SID",
        _ => "WAVETABLE",
    }
}

pub fn wave_count(chip: u8) -> u8 {
    match chip {
        CHIP_NES => 7,
        CHIP_SID => 7,
        _ => TABLE_COUNT,
    }
}

pub fn wave_name(chip: u8, wave: u8) -> &'static str {
    match chip {
        CHIP_NES => match wave {
            NES_PULSE_12 => "PULSE 12.5%",
            NES_PULSE_25 => "PULSE 25%",
            NES_PULSE_50 => "PULSE 50%",
            NES_PULSE_75 => "PULSE 75%",
            NES_TRIANGLE => "TRIANGLE",
            NES_NOISE_LONG => "NOISE LONG",
            _ => "NOISE SHORT",
        },
        CHIP_SID => match wave {
            SID_PULSE => "PULSE",
            SID_SAW => "SAW",
            SID_TRIANGLE => "TRIANGLE",
            SID_NOISE => "NOISE",
            SID_SAW_TRI => "SAW+TRI",
            SID_PULSE_TRI => "PULSE+TRI",
            _ => "PULSE+SAW",
        },
        _ => table_name(wave),
    }
}

pub fn table_name(table: u8) -> &'static str {
    match table {
        TABLE_SINE => "SINE",
        TABLE_TRIANGLE => "TRIANGLE",
        TABLE_SAW => "SAW",
        TABLE_SQUARE => "SQUARE",
        TABLE_PULSE => "PULSE 25%",
        TABLE_BELL => "BELL",
        TABLE_ORGAN => "ORGAN",
        _ => "BASS",
    }
}

pub fn filter_name(mode: u8) -> &'static str {
    match mode {
        FILTER_LP => "LOW-PASS",
        FILTER_BP => "BAND-PASS",
        FILTER_HP => "HIGH-PASS",
        _ => "OFF",
    }
}

pub fn arp_name(arp: u8) -> &'static str {
    ARP_PATTERNS[(arp as usize).min(ARP_PATTERNS.len() - 1)].0
}

fn arp_pattern(arp: u8) -> &'static [i8] {
    ARP_PATTERNS[(arp as usize).min(ARP_PATTERNS.len() - 1)].1
}

/// True for the noise waveforms (NES long/short, SID noise).
pub fn is_noise(chip: u8, wave: u8) -> bool {
    match chip {
        CHIP_NES => wave >= NES_NOISE_LONG,
        CHIP_SID => wave == SID_NOISE,
        _ => false,
    }
}

/// True when the waveform has a variable pulse width (SID pulse and the
/// pulse-combined waveforms).
pub fn has_pulse_width(chip: u8, wave: u8) -> bool {
    chip == CHIP_SID && matches!(wave, SID_PULSE | SID_PULSE_TRI | SID_PULSE_SAW)
}

/// True when the 4-bit Volume/Decay/Sustain envelope applies (NES pulse and
/// noise, wavetable). The NES triangle has no volume control on hardware; the
/// SID uses its ADSR instead.
pub fn has_volume_env(chip: u8, wave: u8) -> bool {
    match chip {
        CHIP_NES => wave != NES_TRIANGLE,
        CHIP_SID => false,
        _ => true,
    }
}

/// LFSR clock rate in Hz for a noise-rate index (NES $400E period index).
pub fn noise_rate_hz(index: u8) -> f64 {
    NES_CPU_HZ / NES_NOISE_PERIODS[(index as usize).min(15)] as f64
}

/// 4-bit wavetable (32 entries, values 0..=15).
pub fn wavetable(table: u8) -> [u8; 32] {
    let mut out = [0u8; 32];
    match table {
        TABLE_TRIANGLE => {
            for (i, v) in out.iter_mut().enumerate() {
                *v = if i < 16 { i as u8 } else { 31 - i as u8 };
            }
        }
        TABLE_SAW => {
            for (i, v) in out.iter_mut().enumerate() {
                *v = (i / 2) as u8;
            }
        }
        TABLE_SQUARE => {
            for (i, v) in out.iter_mut().enumerate() {
                *v = if i < 16 { 15 } else { 0 };
            }
        }
        TABLE_PULSE => {
            for (i, v) in out.iter_mut().enumerate() {
                *v = if i < 8 { 15 } else { 0 };
            }
        }
        _ => {
            let f: fn(f64) -> f64 = match table {
                TABLE_BELL => |x| {
                    x.sin()
                        + 0.55 * (2.0 * x + 0.9).sin()
                        + 0.6 * (5.0 * x).sin()
                        + 0.4 * (7.0 * x + 0.3).sin()
                },
                TABLE_ORGAN => |x| {
                    x.sin()
                        + 0.55 * (2.0 * x).sin()
                        + 0.35 * (3.0 * x).sin()
                        + 0.25 * (4.0 * x).sin()
                        + 0.15 * (6.0 * x).sin()
                },
                TABLE_BASS => |x| (2.4 * x.sin()).tanh() + 0.35 * (2.0 * x).sin(),
                _ => |x| x.sin(),
            };
            let vals: Vec<f64> = (0..32).map(|i| f(2.0 * PI * i as f64 / 32.0)).collect();
            let lo = vals.iter().cloned().fold(f64::INFINITY, f64::min);
            let hi = vals.iter().cloned().fold(f64::NEG_INFINITY, f64::max);
            for (v, &x) in out.iter_mut().zip(&vals) {
                *v = ((x - lo) / (hi - lo).max(1e-9) * 15.0)
                    .round()
                    .clamp(0.0, 15.0) as u8;
            }
        }
    }
    out
}

/// NES 2A03 noise channel shift register (15 bits).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NesLfsr {
    pub reg: u16,
    pub short_mode: bool,
}

impl NesLfsr {
    pub fn new(short_mode: bool) -> Self {
        Self { reg: 1, short_mode }
    }

    pub fn clock(&mut self) {
        let tap = if self.short_mode { 6 } else { 1 };
        let fb = (self.reg ^ (self.reg >> tap)) & 1;
        self.reg = (self.reg >> 1) | (fb << 14);
    }

    /// The channel outputs its volume while bit 0 is clear.
    pub fn high(&self) -> bool {
        self.reg & 1 == 0
    }

    /// Steps until the register returns to its current state.
    pub fn period(short_mode: bool) -> usize {
        if short_mode {
            93
        } else {
            32767
        }
    }
}

/// C64 SID noise shift register (23 bits, taps 22 and 17).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SidLfsr {
    pub reg: u32,
}

impl Default for SidLfsr {
    fn default() -> Self {
        Self { reg: 0x7F_FFF8 }
    }
}

impl SidLfsr {
    pub fn clock(&mut self) {
        let bit = ((self.reg >> 22) ^ (self.reg >> 17)) & 1;
        self.reg = ((self.reg << 1) | bit) & 0x7F_FFFF;
    }

    /// 8-bit noise output taken from register bits 20,18,14,11,9,5,2,0.
    pub fn output(&self) -> u8 {
        const TAPS: [u32; 8] = [20, 18, 14, 11, 9, 5, 2, 0];
        TAPS.iter()
            .fold(0u8, |acc, &bit| (acc << 1) | ((self.reg >> bit) & 1) as u8)
    }
}

/// Noise source integrated over each output frame (box filter), so LFSR rates
/// above the render rate average out instead of aliasing.
#[derive(Clone, Debug)]
struct NoiseSource {
    nes: Option<NesLfsr>,
    sid: SidLfsr,
    frac: f64,
    /// Mean of the NES sequence (the short 93-step pattern is not balanced),
    /// removed like the console's AC-coupled output does.
    dc: f64,
}

impl NoiseSource {
    fn new(chip: u8, wave: u8) -> Self {
        let nes = (chip == CHIP_NES).then(|| NesLfsr::new(wave == NES_NOISE_SHORT));
        let dc = nes.map_or(0.0, |start| {
            let period = NesLfsr::period(start.short_mode);
            let mut l = start;
            let mut sum = 0.0;
            for _ in 0..period {
                sum += if l.high() { 1.0 } else { -1.0 };
                l.clock();
            }
            sum / period as f64
        });
        Self {
            nes,
            sid: SidLfsr::default(),
            frac: 0.0,
            dc,
        }
    }

    fn level(&self) -> f64 {
        match &self.nes {
            Some(n) => {
                if n.high() {
                    1.0 - self.dc
                } else {
                    -1.0 - self.dc
                }
            }
            None => self.sid.output() as f64 / 127.5 - 1.0,
        }
    }

    fn clock(&mut self) {
        match &mut self.nes {
            Some(n) => n.clock(),
            None => self.sid.clock(),
        }
    }

    /// Average output over the next `steps` LFSR clocks (may be fractional).
    fn next(&mut self, steps: f64) -> f64 {
        let steps = steps.clamp(1e-6, 64.0);
        let mut remaining = steps;
        let mut acc = 0.0;
        while remaining > 1e-12 {
            let take = remaining.min(1.0 - self.frac);
            acc += self.level() * take;
            self.frac += take;
            remaining -= take;
            if self.frac >= 1.0 - 1e-12 {
                self.frac = 0.0;
                self.clock();
            }
        }
        acc / steps
    }
}

/// Every CHIP-model parameter. Units are those shown in Sound Lab.
#[derive(Clone, Debug, PartialEq)]
pub struct ChipSpec {
    pub chip: u8,
    pub wave: u8,
    pub looped: bool,
    /// One-shot gate length (ms).
    pub length_ms: u16,
    /// Transpose in semitones relative to the base note.
    pub pitch: i8,
    /// Noise rate index (NES $400E period index, 0 = fastest).
    pub noise_rate: u8,
    /// SID pulse width (duty %, 5..95).
    pub pulse_width: u8,
    /// SID PWM depth (± duty %).
    pub pwm_depth: u8,
    /// SID PWM rate (0.1 Hz units).
    pub pwm_rate: u8,
    /// Wavetable morph target (0 = off, 1.. = table index + 1).
    pub wave_b: u8,
    /// Wavetable morph time A->B (ms); loops ping-pong A->B->A.
    pub morph_ms: u16,
    /// NES/wavetable 4-bit start volume (1..15).
    pub volume: u8,
    /// NES-style decay: 0 = constant volume, n = one volume step every n/240 s.
    pub nes_decay: u8,
    /// Sustain level 0..15 (NES decay floor or SID sustain).
    pub sustain: u8,
    /// Quantize the volume envelope to 4-bit steps.
    pub quant4: bool,
    pub sid_attack: u8,
    pub sid_decay: u8,
    pub sid_release: u8,
    pub filter: u8,
    pub cutoff: u16,
    pub cutoff_end: u16,
    /// SID filter resonance 0..15.
    pub resonance: u8,
    pub filter_ms: u16,
    pub arp: u8,
    /// Arpeggio step length in 1/60 s frames.
    pub arp_speed: u8,
    /// Pitch sweep start offset (semitones), gliding to the note.
    pub sweep: i8,
    pub sweep_ms: u16,
    /// Vibrato depth in cents.
    pub vib_depth: u8,
    /// Vibrato rate (0.1 Hz units).
    pub vib_rate: u8,
}

impl Default for ChipSpec {
    fn default() -> Self {
        Self {
            chip: CHIP_NES,
            wave: NES_PULSE_25,
            looped: true,
            length_ms: 400,
            pitch: 0,
            noise_rate: 4,
            pulse_width: 50,
            pwm_depth: 0,
            pwm_rate: 20,
            wave_b: 0,
            morph_ms: 500,
            volume: 15,
            nes_decay: 0,
            sustain: 10,
            quant4: true,
            sid_attack: 0,
            sid_decay: 6,
            sid_release: 6,
            filter: FILTER_OFF,
            cutoff: 2000,
            cutoff_end: 2000,
            resonance: 8,
            filter_ms: 300,
            arp: 0,
            arp_speed: 2,
            sweep: 0,
            sweep_ms: 100,
            vib_depth: 0,
            vib_rate: 60,
        }
    }
}

/// A rendered chip sample.
#[derive(Clone, Debug)]
pub struct ChipRender {
    pub data: Vec<f32>,
    pub loop_start: usize,
    /// Loop length in frames; 0 for one-shots.
    pub loop_len: usize,
    /// XM finetune that puts the base note exactly on C-4.
    pub finetune: i8,
}

/// Modulator periods and timing derived from the parameters.
#[derive(Clone, Debug)]
struct Plan {
    total: usize,
    loop_len: usize,
    /// Frequency multiplier for tonal waves (loop phase alignment).
    scale: f64,
    /// LFSR rate multiplier (aligns the noise period to the loop).
    noise_scale: f64,
    /// Transient-time multiplier (long envelopes squeezed to fit a loop).
    time_scale: f64,
    arp_step: f64,
    vib_period: f64,
    pwm_period: f64,
    /// Loop: ping-pong period; one-shot: one-way morph length.
    morph_period: f64,
    /// One-shot gate length (frames); infinite for loops.
    gate: f64,
}

fn ms_to_frames(ms: f64) -> f64 {
    ms * CHIP_SR / 1000.0
}

/// Triangle LFO in [-1, 1] starting at 0 and rising.
fn lfo_tri(x: f64) -> f64 {
    1.0 - 4.0 * ((x + 0.25).rem_euclid(1.0) - 0.5).abs()
}

/// Ping-pong 0 -> 1 -> 0 over one period.
fn ping_pong(x: f64) -> f64 {
    1.0 - (2.0 * x.rem_euclid(1.0) - 1.0).abs()
}

/// Shared pitch/modulation evaluation used by both the planner and renderer.
struct Mods<'a> {
    spec: &'a ChipSpec,
    arp: &'a [i8],
    arp_step: f64,
    vib_period: f64,
    sweep_len: f64,
}

impl Mods<'_> {
    /// Total pitch offset in semitones at frame `x` (including Pitch).
    fn semis(&self, x: f64) -> f64 {
        let mut s = self.spec.pitch as f64;
        if self.spec.sweep != 0 && x < self.sweep_len {
            s += self.spec.sweep as f64 * (1.0 - x / self.sweep_len);
        }
        if self.arp.len() > 1 {
            let idx = (x / self.arp_step).floor() as usize % self.arp.len();
            s += self.arp[idx] as f64;
        }
        if self.spec.vib_depth > 0 {
            s += self.spec.vib_depth as f64 / 100.0 * (2.0 * PI * x / self.vib_period).sin();
        }
        s
    }
}

fn env_settle_frames(spec: &ChipSpec) -> f64 {
    if spec.chip == CHIP_SID {
        ms_to_frames(SID_ATTACK_MS[spec.sid_attack.min(15) as usize] as f64)
            + ms_to_frames(SID_DECAY_MS[spec.sid_decay.min(15) as usize] as f64)
    } else if has_volume_env(spec.chip, spec.wave) && spec.nes_decay > 0 {
        let vol = spec.volume.clamp(1, 15);
        let sus = spec.sustain.min(vol);
        (vol - sus) as f64 * spec.nes_decay as f64 * CHIP_SR / 240.0
    } else {
        0.0
    }
}

fn filter_active(spec: &ChipSpec) -> bool {
    spec.chip == CHIP_SID && spec.filter != FILTER_OFF
}

/// Quantize `p` so a whole number of its periods fits in `l0` frames.
fn fit_period(l0: f64, p: f64) -> f64 {
    l0 / (l0 / p).round().max(1.0)
}

fn plan(spec: &ChipSpec) -> Plan {
    let sr = CHIP_SR;
    let budget = MAX_SAMPLE_FRAMES as f64;
    let arp = arp_pattern(spec.arp);
    let arp_on = arp.len() > 1;
    let vib_on = spec.vib_depth > 0;
    let pwm_on = has_pulse_width(spec.chip, spec.wave) && spec.pwm_depth > 0;
    let morph_on = spec.chip == CHIP_WAVE && spec.wave_b > 0 && spec.morph_ms > 0;
    let mut arp_step = spec.arp_speed.max(1) as f64 * sr / 60.0;
    let mut vib_period = sr / (spec.vib_rate.max(1) as f64 / 10.0);
    let mut pwm_period = sr / (spec.pwm_rate.max(1) as f64 / 10.0);
    let morph_len = ms_to_frames(spec.morph_ms.max(1) as f64);

    if !spec.looped {
        let gate = ms_to_frames(spec.length_ms.max(10) as f64);
        let release = if spec.chip == CHIP_SID {
            ms_to_frames((SID_DECAY_MS[spec.sid_release.min(15) as usize] as f64).min(2000.0))
        } else {
            0.0
        };
        let total = ((gate + release).ceil() as usize).clamp(32, MAX_SAMPLE_FRAMES);
        return Plan {
            total,
            loop_len: 0,
            scale: 1.0,
            noise_scale: 1.0,
            time_scale: 1.0,
            arp_step,
            vib_period,
            pwm_period,
            morph_period: morph_len,
            gate,
        };
    }

    // ---- Sustain loop ----------------------------------------------------
    let max_loop = 2.0 * sr;
    let cycle = BASE_PERIOD as f64 / 2f64.powf(spec.pitch as f64 / 12.0);
    let pitch_mod = arp_on || vib_on;
    let mut periods: Vec<f64> = Vec::new();
    if arp_on {
        periods.push(arp_step * arp.len() as f64);
    }
    if vib_on {
        periods.push(vib_period);
    }
    if pwm_on {
        periods.push(pwm_period);
    }
    let mut morph_period = 2.0 * morph_len;
    if morph_on {
        periods.push(morph_period);
    }
    let pmax = periods.iter().cloned().fold(0.0, f64::max).min(max_loop);

    let mut scale = 1.0;
    let mut noise_scale = 1.0;
    let mut l0: f64; // modulation period (frames)
    let mut k = 1usize; // loop = k * l0
    let noise = is_noise(spec.chip, spec.wave);
    if noise {
        let rate = noise_rate_hz(spec.noise_rate) * 2f64.powf(spec.pitch as f64 / 12.0);
        l0 = (0.5 * sr).round();
        if pitch_mod {
            l0 = pmax.round().max(1.0);
        } else if spec.chip == CHIP_NES {
            // Loop a whole number of LFSR periods so the noise repeats exactly.
            let per =
                NesLfsr::period(spec.wave == NES_NOISE_SHORT) as f64 * sr / rate.min(64.0 * sr);
            if per <= max_loop {
                let m_min = (2048.0 / per).ceil().max(1.0) as usize;
                let mut best = (f64::INFINITY, m_min);
                let mut m = m_min;
                while m as f64 * per <= max_loop {
                    let target = m as f64 * per;
                    let err = (target.round() - target).abs() / target;
                    if err < best.0 {
                        best = (err, m);
                    }
                    if err < 1e-4 {
                        break;
                    }
                    m += 1;
                }
                let target = best.1 as f64 * per;
                l0 = target.round().max(1.0);
                noise_scale = target / l0;
            }
        }
    } else if periods.is_empty() {
        // Static tone: loop k whole cycles.
        let mut best = (f64::INFINITY, 1usize);
        for kk in 1..=64usize {
            let target = kk as f64 * cycle;
            let err = (target.round() - target).abs() / target;
            if err < best.0 {
                best = (err, kk);
            }
            if err < 1e-4 {
                break;
            }
        }
        let target = best.1 as f64 * cycle;
        l0 = target.round().max(1.0);
        scale = target / l0;
    } else if !pitch_mod {
        // PWM / morph only: stretch the modulation period to whole cycles.
        let n = (pmax / cycle).round().max(1.0);
        l0 = (n * cycle).round().max(1.0);
        scale = n * cycle / l0;
    } else {
        // Arpeggio / vibrato: pick a loop of k modulation periods that holds
        // (almost) a whole number of cycles, then nudge the pitch to make it
        // exact.
        l0 = pmax.round().max(1.0);
        let fitted_arp = fit_period(l0, arp_step * arp.len() as f64) / arp.len() as f64;
        let fitted_vib = fit_period(l0, vib_period);
        let probe = Mods {
            spec,
            arp,
            arp_step: fitted_arp,
            vib_period: fitted_vib,
            sweep_len: 0.0,
        };
        let t1: f64 = (0..l0 as usize)
            .map(|j| 2f64.powf(probe.semis(j as f64) / 12.0) / BASE_PERIOD as f64)
            .sum();
        let kmax = ((max_loop / l0).floor() as usize).max(1);
        let mut best = (f64::INFINITY, 1usize);
        for kk in 1..=kmax.min(16) {
            let t = kk as f64 * t1;
            let err = (t.round() - t).abs() / t;
            if err < best.0 {
                best = (err, kk);
            }
            if err < 2e-4 {
                break;
            }
        }
        k = best.1;
        let t = k as f64 * t1;
        scale = t.round().max(1.0) / t;
    }
    if !periods.is_empty() {
        if arp_on {
            arp_step = fit_period(l0, arp_step * arp.len() as f64) / arp.len() as f64;
        }
        vib_period = fit_period(l0, vib_period);
        pwm_period = fit_period(l0, pwm_period);
        morph_period = fit_period(l0, morph_period);
    }
    let loop_len = ((l0 as usize) * k).max(1);

    // Transient before the loop: pitch sweep, filter sweep, envelope.
    let sweep_len = if spec.sweep != 0 {
        ms_to_frames(spec.sweep_ms as f64)
    } else {
        0.0
    };
    let filter_len = if filter_active(spec) {
        ms_to_frames(spec.filter_ms as f64 + 30.0)
    } else {
        0.0
    };
    let transient = sweep_len.max(filter_len).max(env_settle_frames(spec));
    let avail = (budget - loop_len as f64).max(0.0);
    let time_scale = if transient > avail && transient > 0.0 {
        avail / transient
    } else {
        1.0
    };
    let mut loop_start = (transient * time_scale).ceil() as usize;
    if arp_on {
        // Start the loop on the arpeggio's root step when it fits.
        let aligned = loop_start.div_ceil(l0 as usize) * l0 as usize;
        if aligned + loop_len <= MAX_SAMPLE_FRAMES {
            loop_start = aligned;
        }
    }
    let total = (loop_start + loop_len).min(MAX_SAMPLE_FRAMES);
    Plan {
        total,
        loop_len: loop_len.min(total),
        scale,
        noise_scale,
        time_scale,
        arp_step,
        vib_period,
        pwm_period,
        morph_period,
        gate: f64::INFINITY,
    }
}

/// Envelope gain (0..1) at frame `x`.
fn envelope(spec: &ChipSpec, plan: &Plan, x: f64) -> f64 {
    let ts = plan.time_scale;
    if spec.chip == CHIP_SID {
        let a = ms_to_frames(SID_ATTACK_MS[spec.sid_attack.min(15) as usize] as f64) * ts;
        let d = ms_to_frames(SID_DECAY_MS[spec.sid_decay.min(15) as usize] as f64) * ts;
        let r = ms_to_frames(SID_DECAY_MS[spec.sid_release.min(15) as usize] as f64);
        let s = spec.sustain.min(15) as f64 / 15.0;
        let held = |t: f64| -> f64 {
            if t < a {
                t / a.max(1.0)
            } else if t < a + d {
                let u = 1.0 - (t - a) / d.max(1.0);
                s + (1.0 - s) * u * u * u
            } else {
                s
            }
        };
        let g = if x < plan.gate {
            held(x)
        } else {
            let u = (1.0 - (x - plan.gate) / r.max(1.0)).max(0.0);
            held(plan.gate) * u * u * u
        };
        // The SID envelope counter is 8-bit.
        return (g * 255.0).round() / 255.0;
    }
    if !has_volume_env(spec.chip, spec.wave) {
        return 1.0;
    }
    let vol = spec.volume.clamp(1, 15) as f64;
    let level = if spec.nes_decay == 0 {
        vol
    } else {
        let sus = (spec.sustain as f64).min(vol);
        let step = spec.nes_decay as f64 * CHIP_SR / 240.0 * ts;
        let steps = x / step;
        if spec.quant4 {
            (vol - steps.floor()).max(sus)
        } else {
            (vol - steps).max(sus)
        }
    };
    level / 15.0
}

/// TPT (zero-delay) state-variable filter, 12 dB/oct like the SID's.
struct Svf {
    ic1: f64,
    ic2: f64,
    k: f64,
    a1: f64,
    a2: f64,
    a3: f64,
    cutoff: f64,
}

impl Svf {
    fn new(resonance: u8) -> Self {
        Self {
            ic1: 0.0,
            ic2: 0.0,
            k: 2.0 - 1.7 * resonance.min(15) as f64 / 15.0,
            a1: 0.0,
            a2: 0.0,
            a3: 0.0,
            cutoff: -1.0,
        }
    }

    fn set_cutoff(&mut self, hz: f64) {
        if (hz - self.cutoff).abs() < 1e-9 {
            return;
        }
        self.cutoff = hz;
        let g = (PI * hz.clamp(20.0, 0.45 * CHIP_SR) / CHIP_SR).tan();
        self.a1 = 1.0 / (1.0 + g * (g + self.k));
        self.a2 = g * self.a1;
        self.a3 = g * self.a2;
    }

    fn process(&mut self, x: f64, mode: u8) -> f64 {
        let v3 = x - self.ic2;
        let v1 = self.a1 * self.ic1 + self.a2 * v3;
        let v2 = self.ic2 + self.a2 * self.ic1 + self.a3 * v3;
        self.ic1 = 2.0 * v1 - self.ic1;
        self.ic2 = 2.0 * v2 - self.ic2;
        match mode {
            FILTER_BP => v1,
            FILTER_HP => x - self.k * v1 - v2,
            _ => v2,
        }
    }
}

/// 12-bit SID pulse-width register value for a duty (high fraction).
fn sid_pw(duty: f64) -> u32 {
    ((1.0 - duty) * 4096.0).round().clamp(0.0, 4095.0) as u32
}

/// SID 12-bit waveform output for a 24-bit accumulator value.
fn sid_wave(wave: u8, acc: u32, pw: u32) -> u32 {
    let saw = acc >> 12;
    let tri = ((if acc & 0x80_0000 != 0 { !acc } else { acc }) >> 11) & 0xFFF;
    let pulse = if (acc >> 12) >= pw { 0xFFF } else { 0 };
    match wave {
        SID_SAW => saw,
        SID_TRIANGLE => tri,
        SID_SAW_TRI => saw & tri,
        SID_PULSE_TRI => pulse & tri,
        SID_PULSE_SAW => pulse & saw,
        _ => pulse,
    }
}

/// Per-cycle mean of each SID waveform (the DC the C64's AC-coupled output
/// removes). Pulse-combined waves are `wave` where the pulse is high and 0
/// elsewhere, so suffix sums over the 8192-step cycle give exact means for
/// every pulse width.
struct SidDc {
    saw_tri: f64,
    suffix_saw: Vec<f64>,
    suffix_tri: Vec<f64>,
}

impl SidDc {
    const N: usize = 8192;

    fn new() -> Self {
        let mut suffix_saw = vec![0.0; Self::N + 1];
        let mut suffix_tri = vec![0.0; Self::N + 1];
        let mut saw_tri = 0.0;
        for j in (0..Self::N).rev() {
            let acc = (j as u32) << 11;
            suffix_saw[j] = suffix_saw[j + 1] + sid_wave(SID_SAW, acc, 0) as f64;
            suffix_tri[j] = suffix_tri[j + 1] + sid_wave(SID_TRIANGLE, acc, 0) as f64;
            saw_tri += sid_wave(SID_SAW_TRI, acc, 0) as f64;
        }
        Self {
            saw_tri: saw_tri / Self::N as f64 / 2047.5 - 1.0,
            suffix_saw,
            suffix_tri,
        }
    }

    /// Mean output in the renderer's -1..1 units.
    fn mean(&self, wave: u8, pw: u32) -> f64 {
        let from = (2 * pw as usize).min(Self::N);
        let high = (Self::N - from) as f64 / Self::N as f64;
        let n = Self::N as f64;
        match wave {
            SID_PULSE => 2.0 * high - 1.0,
            SID_SAW_TRI => self.saw_tri,
            SID_PULSE_SAW => self.suffix_saw[from] / n / 2047.5 - 1.0,
            SID_PULSE_TRI => self.suffix_tri[from] / n / 2047.5 - 1.0,
            // Saw, triangle and noise are centred already.
            _ => 0.0,
        }
    }
}

/// Render the chip sound, rendering `tail` extra frames past the loop end
/// (used by tests to check the loop seam continues seamlessly).
fn render_frames(spec: &ChipSpec, tail: usize) -> (ChipRender, Vec<f32>) {
    let plan = plan(spec);
    let sr = CHIP_SR;
    let total = plan.total + tail;
    let arp = arp_pattern(spec.arp);
    let mods = Mods {
        spec,
        arp,
        arp_step: plan.arp_step,
        vib_period: plan.vib_period,
        sweep_len: if spec.sweep != 0 {
            ms_to_frames(spec.sweep_ms as f64) * plan.time_scale
        } else {
            0.0
        },
    };
    let noise = is_noise(spec.chip, spec.wave);
    let mut noise_src = NoiseSource::new(spec.chip, spec.wave);
    let noise_rate = noise_rate_hz(spec.noise_rate) * plan.noise_scale;
    let table_a = wavetable(spec.wave.min(TABLE_COUNT - 1));
    let table_b = if spec.wave_b > 0 {
        wavetable((spec.wave_b - 1).min(TABLE_COUNT - 1))
    } else {
        table_a
    };
    let morph_on = spec.chip == CHIP_WAVE && spec.wave_b > 0 && spec.morph_ms > 0;
    let pwm_on = has_pulse_width(spec.chip, spec.wave) && spec.pwm_depth > 0;
    let filter_on = filter_active(spec);
    let filter_len = ms_to_frames(spec.filter_ms as f64) * plan.time_scale;
    let c0 = spec.cutoff.max(20) as f64;
    let c1 = spec.cutoff_end.max(20) as f64;
    let mut svf = Svf::new(spec.resonance);
    let sid_dc = (spec.chip == CHIP_SID && !noise).then(SidDc::new);

    let mut data: Vec<f64> = Vec::with_capacity(total);
    let mut phase = 0.0f64;
    for i in 0..total {
        let x = i as f64;
        let semis = mods.semis(x);
        let ratio = 2f64.powf(semis / 12.0);
        let osc = if noise {
            noise_src.next(noise_rate * ratio / sr)
        } else {
            match spec.chip {
                CHIP_NES => {
                    if spec.wave == NES_TRIANGLE {
                        NES_TRI[(phase * 32.0) as usize & 31] as f64 / 7.5 - 1.0
                    } else {
                        // AC-coupled like the NES output: remove the duty's
                        // DC offset, scaled so the taller side hits full scale.
                        let duty = &NES_DUTY[spec.wave.min(3) as usize];
                        let d = duty.iter().map(|&b| b as f64).sum::<f64>() / 8.0;
                        let dc = 2.0 * d - 1.0;
                        let level = if duty[(phase * 8.0) as usize & 7] != 0 {
                            1.0
                        } else {
                            -1.0
                        };
                        (level - dc) / (2.0 - 2.0 * d).max(2.0 * d)
                    }
                }
                CHIP_SID => {
                    let mut duty = spec.pulse_width.clamp(5, 95) as f64 / 100.0;
                    if pwm_on {
                        duty += spec.pwm_depth as f64 / 100.0 * lfo_tri(x / plan.pwm_period);
                    }
                    let acc = (phase * 16_777_216.0) as u32 & 0xFF_FFFF;
                    let pw = sid_pw(duty.clamp(0.02, 0.98));
                    let dc = sid_dc
                        .as_ref()
                        .map(|t| t.mean(spec.wave, pw))
                        .unwrap_or(0.0);
                    sid_wave(spec.wave, acc, pw) as f64 / 2047.5 - 1.0 - dc
                }
                _ => {
                    let idx = (phase * 32.0) as usize & 31;
                    let v = if morph_on {
                        let m = if spec.looped {
                            ping_pong(x / plan.morph_period)
                        } else {
                            (x / plan.morph_period).min(1.0)
                        };
                        let a = table_a[idx] as f64;
                        (a + (table_b[idx] as f64 - a) * m).round()
                    } else {
                        table_a[idx] as f64
                    };
                    v / 7.5 - 1.0
                }
            }
        };
        phase = (phase + ratio * plan.scale / BASE_PERIOD as f64).fract();
        let mut v = osc * envelope(spec, &plan, x);
        if filter_on {
            let cut = if filter_len > 0.0 && x < filter_len {
                c0 * (c1 / c0).powf(x / filter_len)
            } else {
                c1
            };
            svf.set_cutoff(cut);
            v = svf.process(v, spec.filter);
        }
        data.push(v);
    }

    // Level: unfiltered sounds keep their exact 4-bit steps at 0.9 full
    // scale; filtered (resonant) sounds are peak-normalized.
    let gain = if filter_on {
        let peak =
            data[..plan.total].iter().fold(
                0.0f64,
                |m, v| if v.is_finite() { m.max(v.abs()) } else { m },
            );
        if peak > 1e-9 {
            0.92 / peak
        } else {
            1.0
        }
    } else {
        // Exact 4-bit steps at 0.9 full scale; DC-free SID pulse shapes can
        // swing further and are scaled down to fit.
        let peak =
            data[..plan.total].iter().fold(
                0.0f64,
                |m, v| if v.is_finite() { m.max(v.abs()) } else { m },
            );
        if peak * 0.9 > 0.95 {
            0.92 / peak
        } else {
            0.9
        }
    };
    let mut out: Vec<f32> = data
        .iter()
        .map(|v| {
            if v.is_finite() {
                (v * gain).clamp(-1.0, 1.0) as f32
            } else {
                0.0
            }
        })
        .collect();
    let full = out.clone();
    out.truncate(plan.total);
    let mut loop_len = plan.loop_len;
    if loop_len == 0 {
        // One-shot: short fade against clicks, then trim trailing silence.
        let fade = ((sr * 0.004) as usize).min(out.len());
        let n = out.len();
        for j in 0..fade {
            out[n - fade + j] *= j as f32 / fade.max(1) as f32;
        }
        let end = out
            .iter()
            .rposition(|v| v.abs() > 1e-6)
            .map(|p| p + 1)
            .unwrap_or(0)
            .max(32)
            .min(out.len());
        out.truncate(end);
    } else {
        loop_len = loop_len.min(out.len());
    }
    let finetune = if noise {
        0
    } else {
        // Base-note frequency actually rendered vs the ideal C-4 (+Pitch).
        let rendered = sr / BASE_PERIOD as f64 * plan.scale;
        let cents = 1200.0 * (C4_HZ / rendered).log2();
        (cents * 128.0 / 100.0).round().clamp(-128.0, 127.0) as i8
    };
    (
        ChipRender {
            loop_start: if loop_len > 0 {
                out.len() - loop_len
            } else {
                0
            },
            data: out,
            loop_len,
            finetune,
        },
        full,
    )
}

/// Render a chip sound from its parameters.
pub fn render(spec: &ChipSpec) -> ChipRender {
    render_frames(spec, 0).0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn looped(chip: u8, wave: u8) -> ChipSpec {
        ChipSpec {
            chip,
            wave,
            looped: true,
            nes_decay: 0,
            ..ChipSpec::default()
        }
    }

    fn loop_region(r: &ChipRender) -> &[f32] {
        &r.data[r.loop_start..r.loop_start + r.loop_len]
    }

    /// Playback frequency (Hz) of a sample's base note when played at C-4.
    fn c4_rate(finetune: i8) -> f64 {
        8363.0 * 2f64.powf((CHIP_REL_NOTE as f64 + finetune as f64 / 128.0) / 12.0)
    }

    /// Fundamental period (frames) by normalized autocorrelation with
    /// parabolic peak refinement over the tiled loop region.
    fn estimate_period(region: &[f32], lo: usize, hi: usize) -> f64 {
        let n = 4096usize;
        let sig: Vec<f64> = (0..n + hi + 2)
            .map(|i| region[i % region.len()] as f64)
            .collect();
        let mean = sig.iter().sum::<f64>() / sig.len() as f64;
        let ac = |lag: usize| -> f64 {
            let mut num = 0.0;
            let mut d0 = 0.0;
            let mut d1 = 0.0;
            for i in 0..n {
                let a = sig[i] - mean;
                let b = sig[i + lag] - mean;
                num += a * b;
                d0 += a * a;
                d1 += b * b;
            }
            num / (d0 * d1).sqrt().max(1e-12)
        };
        let mut best = (lo, f64::NEG_INFINITY);
        for lag in lo..=hi {
            let v = ac(lag);
            if v > best.1 {
                best = (lag, v);
            }
        }
        let (l, y1) = best;
        let y0 = ac(l - 1);
        let y2 = ac(l + 1);
        let denom = y0 - 2.0 * y1 + y2;
        let off = if denom.abs() > 1e-12 {
            0.5 * (y0 - y2) / denom
        } else {
            0.0
        };
        l as f64 + off.clamp(-0.5, 0.5)
    }

    #[test]
    fn nes_pulse_duty_ratios_match_hardware_sequences() {
        for (wave, expect) in [
            (NES_PULSE_12, 16usize),
            (NES_PULSE_25, 32),
            (NES_PULSE_50, 64),
            (NES_PULSE_75, 96),
        ] {
            let r = render(&looped(CHIP_NES, wave));
            let region = loop_region(&r);
            assert_eq!(region.len() % BASE_PERIOD, 0, "loop holds whole cycles");
            for cycle in region.chunks(BASE_PERIOD) {
                let high = cycle.iter().filter(|v| **v > 0.0).count();
                assert!(
                    (high as i64 - expect as i64).abs() <= 1,
                    "duty {wave}: {high} high frames, expected {expect}"
                );
            }
        }
    }

    #[test]
    fn pulse_waves_are_dc_free_like_the_ac_coupled_outputs() {
        let mean = |r: &ChipRender| {
            let reg = loop_region(r);
            reg.iter().map(|v| *v as f64).sum::<f64>() / reg.len() as f64
        };
        for spec in [
            looped(CHIP_NES, NES_PULSE_12),
            looped(CHIP_NES, NES_PULSE_75),
            looped(CHIP_SID, SID_PULSE_SAW),
            looped(CHIP_SID, SID_PULSE_TRI),
            looped(CHIP_SID, SID_SAW_TRI),
            ChipSpec {
                pulse_width: 20,
                ..looped(CHIP_SID, SID_PULSE)
            },
        ] {
            let r = render(&spec);
            assert!(mean(&r).abs() < 0.01, "{spec:?}: DC {}", mean(&r));
            let peak = r.data.iter().fold(0.0f32, |m, v| m.max(v.abs()));
            assert!(peak > 0.5 && peak <= 0.95, "{spec:?}: peak {peak}");
        }
    }

    #[test]
    fn nes_triangle_has_exactly_sixteen_levels() {
        let r = render(&looped(CHIP_NES, NES_TRIANGLE));
        let mut levels: Vec<i32> = loop_region(&r)
            .iter()
            .map(|v| (*v * 100_000.0).round() as i32)
            .collect();
        levels.sort();
        levels.dedup();
        assert_eq!(levels.len(), 16, "4-bit triangle levels");
        // Evenly spaced steps (a 4-bit DAC ladder).
        let step = levels[1] - levels[0];
        for w in levels.windows(2) {
            assert!((w[1] - w[0] - step).abs() <= 2);
        }
    }

    #[test]
    fn nes_lfsr_periods_long_and_short() {
        for short in [false, true] {
            let mut l = NesLfsr::new(short);
            let start = l;
            let mut n = 0usize;
            loop {
                l.clock();
                n += 1;
                if l == start || n > 40_000 {
                    break;
                }
            }
            assert_eq!(n, NesLfsr::period(short));
        }
        assert_eq!(NesLfsr::period(false), 32767);
        assert_eq!(NesLfsr::period(true), 93);
        // Long mode is maximal-length: it never repeats a state early.
        let mut seen = std::collections::HashSet::new();
        let mut l = NesLfsr::new(false);
        for _ in 0..32767 {
            assert!(seen.insert(l.reg));
            l.clock();
        }
        // SID noise register produces varied 8-bit output.
        let mut s = SidLfsr::default();
        let mut outs = std::collections::HashSet::new();
        for _ in 0..2000 {
            s.clock();
            outs.insert(s.output());
        }
        assert!(outs.len() > 200);
        // Rates follow the NTSC period table.
        assert!((noise_rate_hz(0) - 447_443.25).abs() < 0.01);
        assert!((noise_rate_hz(15) - 1_789_773.0 / 4068.0).abs() < 1e-9);
    }

    #[test]
    fn short_noise_loop_repeats_the_93_step_pattern_exactly() {
        let spec = ChipSpec {
            noise_rate: 8,
            ..looped(CHIP_NES, NES_NOISE_SHORT)
        };
        let (r, full) = render_frames(&spec, 256);
        assert!(r.loop_len >= 2048);
        // The unbalanced 93-step pattern is DC-free after AC coupling.
        let dc = loop_region(&r).iter().map(|v| *v as f64).sum::<f64>() / r.loop_len as f64;
        assert!(dc.abs() < 0.01, "short noise DC {dc}");
        let end = r.loop_start + r.loop_len;
        for j in 0..256 {
            assert!(
                (full[end + j] - full[r.loop_start + j]).abs() < 1e-3,
                "noise seam differs at {j}"
            );
        }
    }

    #[test]
    fn wavetables_are_four_bit_and_morph_stays_quantized() {
        for t in 0..TABLE_COUNT {
            let tab = wavetable(t);
            assert!(tab.iter().all(|v| *v <= 15));
            assert!(tab.contains(&15) && tab.contains(&0));
            let r = render(&looped(CHIP_WAVE, t));
            let mut levels: Vec<i32> = loop_region(&r)
                .iter()
                .map(|v| (*v * 100_000.0).round() as i32)
                .collect();
            levels.sort();
            levels.dedup();
            assert!(levels.len() <= 16, "table {t}: {} levels", levels.len());
            // Every value sits on the 4-bit grid.
            for v in loop_region(&r) {
                let q = (*v as f64 / 0.9 + 1.0) * 7.5;
                assert!((q - q.round()).abs() < 1e-3, "table {t} off-grid {v}");
            }
        }
        let spec = ChipSpec {
            wave: TABLE_ORGAN,
            wave_b: TABLE_SQUARE + 1,
            morph_ms: 300,
            ..looped(CHIP_WAVE, TABLE_ORGAN)
        };
        let r = render(&spec);
        for v in &r.data {
            let q = (*v as f64 / 0.9 + 1.0) * 7.5;
            assert!((q - q.round()).abs() < 1e-3, "morph off-grid {v}");
        }
    }

    #[test]
    fn loops_are_seamless_for_tonal_waves_and_modulators() {
        let mut cases = vec![
            looped(CHIP_NES, NES_PULSE_25),
            looped(CHIP_NES, NES_TRIANGLE),
            looped(CHIP_SID, SID_SAW),
            looped(CHIP_SID, SID_SAW_TRI),
            looped(CHIP_WAVE, TABLE_BELL),
        ];
        cases.push(ChipSpec {
            arp: 1,
            arp_speed: 2,
            ..looped(CHIP_NES, NES_PULSE_50)
        });
        cases.push(ChipSpec {
            vib_depth: 30,
            vib_rate: 55,
            sweep: 12,
            sweep_ms: 120,
            ..looped(CHIP_NES, NES_PULSE_12)
        });
        cases.push(ChipSpec {
            pwm_depth: 35,
            pwm_rate: 25,
            ..looped(CHIP_SID, SID_PULSE)
        });
        cases.push(ChipSpec {
            filter: FILTER_LP,
            cutoff: 3000,
            cutoff_end: 400,
            resonance: 12,
            filter_ms: 200,
            sid_decay: 5,
            sustain: 9,
            ..looped(CHIP_SID, SID_SAW)
        });
        cases.push(ChipSpec {
            wave_b: TABLE_SINE + 1,
            morph_ms: 400,
            arp: 2,
            ..looped(CHIP_WAVE, TABLE_SAW)
        });
        cases.push(ChipSpec {
            pitch: 7,
            ..looped(CHIP_NES, NES_TRIANGLE)
        });
        for spec in cases {
            let (r, full) = render_frames(&spec, 512);
            assert!(r.loop_len > 0);
            assert_eq!(r.loop_start + r.loop_len, r.data.len());
            let end = r.loop_start + r.loop_len;
            for j in 0..512 {
                let a = full[end + j];
                let b = full[r.loop_start + (j % r.loop_len)];
                assert!(
                    (a - b).abs() < 2e-3,
                    "{spec:?}: seam mismatch at +{j}: {a} vs {b}"
                );
            }
            // The wrap itself is no bigger than the largest in-loop step.
            let region = &r.data[r.loop_start..];
            let max_step = region
                .windows(2)
                .map(|w| (w[1] - w[0]).abs())
                .fold(0.0f32, f32::max);
            let wrap = (region[0] - region[region.len() - 1]).abs();
            assert!(wrap <= max_step + 1e-3);
        }
    }

    #[test]
    fn base_note_plays_in_tune_at_c4() {
        for spec in [
            looped(CHIP_NES, NES_PULSE_50),
            looped(CHIP_NES, NES_TRIANGLE),
            looped(CHIP_SID, SID_SAW),
            looped(CHIP_WAVE, TABLE_ORGAN),
            ChipSpec {
                pitch: -12,
                ..looped(CHIP_WAVE, TABLE_BASS)
            },
            ChipSpec {
                pitch: 5,
                ..looped(CHIP_SID, SID_TRIANGLE)
            },
        ] {
            let r = render(&spec);
            let expect = BASE_PERIOD as f64 / 2f64.powf(spec.pitch as f64 / 12.0);
            let lo = (expect * 0.9) as usize;
            let hi = (expect * 1.1) as usize + 1;
            let period = estimate_period(loop_region(&r), lo, hi);
            let hz = c4_rate(r.finetune) / period;
            let target = C4_HZ * 2f64.powf(spec.pitch as f64 / 12.0);
            let cents = 1200.0 * (hz / target).log2();
            assert!(cents.abs() < 3.0, "{spec:?}: {cents:.2} cents off");
        }
    }

    #[test]
    fn arpeggio_and_sweep_shape_the_pitch() {
        // Arp steps hold the chord intervals for `arp_speed` frames each.
        let spec = ChipSpec {
            arp: 1,
            arp_speed: 4,
            looped: false,
            length_ms: 400,
            ..looped(CHIP_NES, NES_PULSE_50)
        };
        let r = render(&spec);
        let step = (4.0 * CHIP_SR / 60.0) as usize;
        let seg = |k: usize| &r.data[k * step + 200..k * step + 200 + 1024];
        let p0 = estimate_period(seg(0), 110, 140);
        let p1 = estimate_period(seg(1), 90, 115);
        let p2 = estimate_period(seg(2), 75, 95);
        let semis = |p: f64| 12.0 * (p0 / p).log2();
        assert!((semis(p1) - 4.0).abs() < 0.15, "major third {}", semis(p1));
        assert!((semis(p2) - 7.0).abs() < 0.15, "fifth {}", semis(p2));
        // A downward sweep starts high and lands on the note.
        let spec = ChipSpec {
            sweep: 24,
            sweep_ms: 200,
            looped: false,
            length_ms: 400,
            ..looped(CHIP_NES, NES_TRIANGLE)
        };
        let r = render(&spec);
        let crossings = |s: &[f32]| s.windows(2).filter(|w| w[0] < 0.0 && w[1] >= 0.0).count();
        let early = crossings(&r.data[0..2000]);
        let late = crossings(&r.data[8000..10000]);
        assert!(early > late * 2, "sweep early {early} vs late {late}");
    }

    #[test]
    fn envelopes_decay_and_output_stays_in_range() {
        let spec = ChipSpec {
            looped: false,
            nes_decay: 2,
            sustain: 0,
            length_ms: 600,
            ..looped(CHIP_NES, NES_PULSE_50)
        };
        let r = render(&spec);
        // 15 steps of 2/240 s each: silent (and trimmed) after ~125 ms.
        assert!(r.data.len() < (0.14 * CHIP_SR) as usize, "{}", r.data.len());
        let head = r.data[..200].iter().fold(0.0f32, |m, v| m.max(v.abs()));
        let tail = r.data[r.data.len() - 300..]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(head > 0.8 && tail < 0.15);
        // Extreme settings never produce NaN or exceed full scale.
        for chip in 0..CHIP_COUNT {
            for wave in 0..wave_count(chip) {
                for looped_mode in [true, false] {
                    let spec = ChipSpec {
                        chip,
                        wave,
                        looped: looped_mode,
                        pitch: 36,
                        sweep: 48,
                        sweep_ms: 1000,
                        noise_rate: 0,
                        resonance: 15,
                        filter: FILTER_BP,
                        cutoff: 12000,
                        cutoff_end: 50,
                        sid_attack: 15,
                        sid_decay: 15,
                        sid_release: 15,
                        arp: 9,
                        arp_speed: 12,
                        vib_depth: 100,
                        vib_rate: 5,
                        pwm_depth: 45,
                        pwm_rate: 5,
                        wave_b: 8,
                        morph_ms: 2000,
                        length_ms: 2000,
                        ..ChipSpec::default()
                    };
                    let r = render(&spec);
                    assert!(!r.data.is_empty() && r.data.len() <= MAX_SAMPLE_FRAMES);
                    assert!(r.loop_start + r.loop_len <= r.data.len());
                    for v in &r.data {
                        assert!(v.is_finite() && v.abs() <= 1.0, "{chip}/{wave}: {v}");
                    }
                }
            }
        }
    }
}
