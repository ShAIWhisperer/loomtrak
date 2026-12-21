//! FastTracker II-style replayer and software mixer.
//!
//! The engine processes rows at tick resolution using FT2's 2.5/BPM timing,
//! XM effect semantics and instrument envelopes, and mixes all channels with
//! cubic interpolation into stereo float audio.

use std::f32::consts::{FRAC_1_SQRT_2, FRAC_PI_2};
use std::sync::OnceLock;
use std::time::Duration;

use crate::livesynth::{
    self, rate_to_hz, SynthPatch, SynthVoice, ACCENT_VOLUME_COLUMN, SYNTH_NOTE_VOLUME,
};
use crate::model::*;

pub mod master_fx;

use master_fx::{MasterFx, MasterFxSettings};

pub const SCOPE_LEN: usize = 512;
/// Length of the per-channel and stereo visualizer ring buffers (power of two
/// so the spectrum analyzer can run a radix-2 FFT over the full window).
pub const VIS_LEN: usize = 2048;
const INTERNAL_CHANNELS: usize = MAX_CHANNELS;
/// Default master output gain (percent). 100 = unity gain.
pub const DEFAULT_MASTER_VOLUME: u8 = 100;
/// Highest master output gain (percent).
pub const MAX_MASTER_VOLUME: u8 = 200;
/// Default per-channel mixer fader gain (percent). 100 = unity gain.
pub const DEFAULT_CHANNEL_VOLUME: u8 = 100;
/// Highest per-channel mixer fader gain (percent).
pub const MAX_CHANNEL_VOLUME: u8 = 200;
/// Default output ceiling of the lookahead limiter, leaving a tiny margin for
/// integer device conversion without waveshaping below the ceiling.
const LIMITER_CEILING: f32 = 0.98;
/// Preset limiter ceilings (linear gain) matching the UI labels
/// `-0.2 dB`, `-1 dB`, `-3 dB`, `-6 dB`. The first value keeps the historic
/// default ceiling of 0.98.
pub const LIMITER_CEILING_PRESETS: [f32; 4] =
    [LIMITER_CEILING, 0.891_250_9, 0.707_945_8, 0.501_187_2];
/// Peak level (about -100 dBFS) below which a ringing master FX tail counts
/// as finished once nothing else is sounding.
const FX_TAIL_SILENCE: f32 = 1e-5;
/// Lookahead window of the output limiter in seconds. Two milliseconds is
/// short enough to feel instantaneous while giving gain reduction time to
/// ramp smoothly for every over-ceiling peak.
const LIMITER_LOOKAHEAD_SECS: f32 = 0.002;
/// Time constant for the limiter to recover after a transient (seconds).
const LIMITER_RELEASE_SECS: f32 = 0.08;

/// Transparent stereo-linked lookahead peak limiter.
///
/// The old waveshaping soft limiter started compressing every sample above
/// 0.8, which coloured ordinary multi-channel tracker sums. This limiter
/// leaves anything below its ceiling bit-exact and only lowers gain
/// smoothly (over the lookahead window) when a peak would exceed the ceiling,
/// then recovers with a short exponential release. Audio is delayed by the
/// lookahead window (about 2 ms), which is inaudible for tracker playback.
struct LookaheadLimiter {
    delay_l: Vec<f32>,
    delay_r: Vec<f32>,
    /// Desired per-sample gains over the upcoming lookahead window.
    window: Vec<f32>,
    delay_pos: usize,
    window_pos: usize,
    gain: f32,
    attack_step: f32,
    release_coeff: f32,
    lookahead: usize,
    enabled: bool,
    ceiling: f32,
}

impl LookaheadLimiter {
    fn new(sample_rate: u32) -> Self {
        let mut limiter = Self {
            delay_l: Vec::new(),
            delay_r: Vec::new(),
            window: Vec::new(),
            delay_pos: 0,
            window_pos: 0,
            gain: 1.0,
            attack_step: 1.0,
            release_coeff: 0.0,
            lookahead: 1,
            enabled: true,
            ceiling: LIMITER_CEILING,
        };
        limiter.configure(sample_rate);
        limiter
    }

    fn configure(&mut self, sample_rate: u32) {
        let rate = sample_rate.max(8000);
        let lookahead = ((rate as f32 * LIMITER_LOOKAHEAD_SECS).round() as usize).max(8);
        self.lookahead = lookahead;
        self.delay_l = vec![0.0; lookahead];
        self.delay_r = vec![0.0; lookahead];
        self.window = vec![1.0; lookahead + 1];
        self.attack_step = 1.0 / lookahead as f32;
        self.release_coeff = 1.0 - (-1.0 / (LIMITER_RELEASE_SECS * rate as f32)).exp();
        self.reset();
    }

    fn reset(&mut self) {
        self.delay_l.fill(0.0);
        self.delay_r.fill(0.0);
        self.window.fill(1.0);
        self.delay_pos = 0;
        self.window_pos = 0;
        self.gain = 1.0;
    }

    #[inline]
    fn process(&mut self, l: f32, r: f32) -> (f32, f32) {
        if !self.enabled {
            self.gain = 1.0;
            return (l.clamp(-1.0, 1.0), r.clamp(-1.0, 1.0));
        }
        let peak = l.abs().max(r.abs());
        let desired = if peak > self.ceiling {
            self.ceiling / peak
        } else {
            1.0
        };
        self.window[self.window_pos] = desired;
        self.window_pos = (self.window_pos + 1) % self.window.len();
        let mut min_gain = 1.0f32;
        for &g in &self.window {
            if g < min_gain {
                min_gain = g;
            }
        }
        if min_gain < self.gain {
            self.gain = (self.gain - self.attack_step).max(min_gain);
        } else if min_gain > self.gain {
            self.gain += (min_gain - self.gain) * self.release_coeff;
            if self.gain > min_gain {
                self.gain = min_gain;
            }
        }
        let out_l = self.delay_l[self.delay_pos] * self.gain;
        let out_r = self.delay_r[self.delay_pos] * self.gain;
        self.delay_l[self.delay_pos] = l;
        self.delay_r[self.delay_pos] = r;
        self.delay_pos = (self.delay_pos + 1) % self.delay_l.len();
        (
            out_l.clamp(-self.ceiling, self.ceiling),
            out_r.clamp(-self.ceiling, self.ceiling),
        )
    }
}

/// Snapshot of the user mixer state, used to make background WAV exports
/// match the live mix (fader levels, master volume, mute and solo, and the
/// master FX rack).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MixSnapshot {
    pub master_volume: u8,
    pub channel_volume: [u8; MAX_CHANNELS],
    pub mute: [bool; MAX_CHANNELS],
    pub solo: [bool; MAX_CHANNELS],
    pub master_fx: MasterFxSettings,
}

impl Default for MixSnapshot {
    fn default() -> Self {
        Self {
            master_volume: DEFAULT_MASTER_VOLUME,
            channel_volume: [DEFAULT_CHANNEL_VOLUME; MAX_CHANNELS],
            mute: [false; MAX_CHANNELS],
            solo: [false; MAX_CHANNELS],
            master_fx: MasterFxSettings::default(),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayMode {
    Song,
    Pattern,
    /// Live clip launcher: loops the current order and switches to a queued
    /// order at the next pattern boundary.
    Jam,
}

/// Precomputed period tables (96 notes x 16 finetune values, 16 per note).
fn linear_period_lut() -> &'static [i32; 1936] {
    static LUT: OnceLock<[i32; 1936]> = OnceLock::new();
    LUT.get_or_init(|| {
        let mut t = [0i32; 1936];
        for (i, v) in t.iter_mut().enumerate() {
            *v = (1936 - i as i32) * 4;
        }
        t
    })
}

fn amiga_period_lut() -> &'static [i32; 1936] {
    static LUT: OnceLock<[i32; 1936]> = OnceLock::new();
    LUT.get_or_init(|| {
        // Nominal mid-C=8363Hz tuning: period = round(1712*64 / 2^((368+i)/192)).
        let mut t = [0i32; 1936];
        for (i, v) in t.iter_mut().enumerate() {
            let p = 109568.0 / 2f64.powf((368 + i) as f64 / 192.0);
            *v = (p.round() as i32).max(1);
        }
        t
    })
}

fn vibrato_table() -> &'static [u8; 32] {
    static T: OnceLock<[u8; 32]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0u8; 32];
        for (i, v) in t.iter_mut().enumerate() {
            *v = (255.0 * (i as f64 * std::f64::consts::PI / 32.0).sin()).floor() as u8;
        }
        t
    })
}

fn auto_vib_sine() -> &'static [i8; 256] {
    static T: OnceLock<[i8; 256]> = OnceLock::new();
    T.get_or_init(|| {
        let mut t = [0i8; 256];
        for (i, v) in t.iter_mut().enumerate() {
            let x = -(i as f64) * std::f64::consts::TAU / 256.0;
            *v = (64.0 * x.sin()).round() as i8;
        }
        t
    })
}

/// Period value for an actual (relative-note-adjusted) XM note 1..=121.
fn note_period(linear: bool, note: i32, finetune: i8) -> i32 {
    let fine = ((finetune >> 3) as i32 + 16).clamp(0, 31);
    let idx = (((note - 1) * 16 + fine).clamp(0, 1935)) as usize;
    if linear {
        linear_period_lut()[idx]
    } else {
        amiga_period_lut()[idx]
    }
}

fn period_to_step(period: i32, linear: bool, mix_rate: u32) -> f64 {
    let p = period.max(1) as f64;
    let hz = if linear {
        8363.0 * 2f64.powf((4608.0 - p) / 768.0)
    } else {
        8363.0 * 1712.0 / p
    };
    hz / mix_rate as f64
}

fn transpose_period(period: i32, semitones: i32, linear: bool) -> i32 {
    if semitones == 0 {
        return period.max(1);
    }
    let p = if linear {
        period as f64 - semitones as f64 * 64.0
    } else {
        period as f64 / 2f64.powf(semitones as f64 / 12.0)
    };
    (p.round() as i32).clamp(1, 31999)
}

#[derive(Clone, Copy)]
struct EnvEval {
    tick: i32,
    pos: usize,
}

fn eval_envelope(env: &Envelope, st: &mut EnvEval, key_off: bool) -> i32 {
    let pts = &env.points;
    if !env.enabled() || pts.is_empty() {
        return 64;
    }
    let last = pts.len() - 1;
    st.tick = st.tick.saturating_add(1).max(0);

    let sustain_idx = (env.sustain as usize).min(last);
    let sustain_on = env.sustain_enabled();
    let loop_start = (env.loop_start as usize).min(last);
    let loop_end = (env.loop_end as usize).min(last);

    let mut held = false;
    if sustain_on && !key_off {
        let sx = pts[sustain_idx].0 as i32;
        if st.tick >= sx {
            st.tick = sx;
            held = true;
        }
    }
    if env.loop_enabled() && loop_end > loop_start {
        let x0 = pts[loop_start].0 as i32;
        let x1 = pts[loop_end].0 as i32;
        if x1 > x0 && !(held && sustain_idx == loop_end) && st.tick >= x1 {
            let span = x1 - x0;
            st.tick = x0 + (st.tick - x1) % span;
        }
    }

    let t = st.tick;
    let value;
    if t <= pts[0].0 as i32 {
        value = pts[0].1 as i32;
        st.pos = 0;
    } else if t >= pts[last].0 as i32 {
        value = pts[last].1 as i32;
        st.pos = last;
    } else {
        let mut seg = last.saturating_sub(1);
        for i in 0..last {
            if t >= pts[i].0 as i32 && t < pts[i + 1].0 as i32 {
                seg = i;
                break;
            }
        }
        st.pos = seg;
        let (x0, y0) = pts[seg];
        let (x1, y1) = pts[seg + 1];
        if x1 <= x0 {
            value = y1 as i32;
        } else {
            let dy = y1 as i32 - y0 as i32;
            value = y0 as i32 + (dy * (t - x0 as i32)) / (x1 as i32 - x0 as i32);
        }
    }
    value.clamp(0, 64)
}

#[derive(Clone, Copy)]
struct Channel {
    active: bool,
    instrument: u8,
    sample_idx: usize,
    note: u8,  // raw XM note 1..=96 (C-0..B-7)
    pos: f64,  // sample position in frames
    step: f64, // frames per output frame
    real_period: i32,
    out_period: i32,
    final_period: i32,
    porta_target_period: i32,
    porta_direction: i8, // 0 none, 1 slide down / reached, 2 slide up
    porta_speed: i32,
    semitone_porta: bool,
    finetune: i8,
    relative_note: i8,
    old_vol: i32,
    old_pan: i32,
    real_vol: i32,
    out_vol: i32,
    out_pan: i32,
    final_pan: i32,
    final_vol: f32,
    key_off: bool,
    vol_env_tick: i32,
    vol_env_pos: usize,
    pan_env_tick: i32,
    pan_env_pos: usize,
    fadeout_vol: i32,
    fadeout_speed: i32,
    vib_pos: u8,
    vib_speed: u8,
    vib_depth: u8,
    trem_pos: u8,
    trem_speed: u8,
    trem_depth: u8,
    /// Low nibble = vibrato control/waveform, high nibble = tremolo control.
    vib_ctrl: u8,
    auto_vib_pos: u8,
    auto_vib_amp: u16,
    auto_vib_sweep: u16,
    effect: u8,
    param: u8,
    vol_col: u8,
    pitch_slide_up_speed: u8,
    pitch_slide_down_speed: u8,
    fine_up_speed: u8,
    fine_down_speed: u8,
    extra_fine_up_speed: u8,
    extra_fine_down_speed: u8,
    vol_slide_speed: u8,
    global_vol_slide_speed: u8,
    panning_slide_speed: u8,
    retrig_speed: u8,
    retrig_vol: u8,
    retrig_counter: u8,
    tremor_pos: u8,
    tremor_param: u8,
    pattern_loop_start: u8,
    pattern_loop_count: u8,
    sample_offset_mem: u8,
    row_note: u8,
    row_instrument: u8,
    row_vol_col: u8,
    /// Live synth: a note-on is waiting for `update_channel` to start the voice.
    synth_trigger: bool,
    /// Live synth: a key-off is waiting for `update_channel`.
    synth_release: bool,
    /// Live synth: the current note is accented (volume column `40`).
    synth_accent: bool,
    /// Live synth: the current note slides in (tone portamento) legato.
    synth_slide: bool,
    /// Live synth: the next row slides in, so hold this note's gate.
    synth_hold: bool,
    /// Live synth: the row's effect is synth automation to apply.
    synth_fx: bool,
}

impl Channel {
    fn silent() -> Self {
        Channel {
            active: false,
            instrument: 0,
            sample_idx: 0,
            note: 0,
            pos: 0.0,
            step: 0.0,
            real_period: 0,
            out_period: 0,
            final_period: 0,
            porta_target_period: 0,
            porta_direction: 0,
            porta_speed: 0,
            semitone_porta: false,
            finetune: 0,
            relative_note: 0,
            old_vol: 0,
            old_pan: 128,
            real_vol: 0,
            out_vol: 0,
            out_pan: 128,
            final_pan: 128,
            final_vol: 0.0,
            key_off: false,
            vol_env_tick: -1,
            vol_env_pos: 0,
            pan_env_tick: -1,
            pan_env_pos: 0,
            fadeout_vol: 32768,
            fadeout_speed: 0,
            vib_pos: 0,
            vib_speed: 0,
            vib_depth: 0,
            trem_pos: 0,
            trem_speed: 0,
            trem_depth: 0,
            vib_ctrl: 0,
            auto_vib_pos: 0,
            auto_vib_amp: 0,
            auto_vib_sweep: 0,
            effect: 0,
            param: 0,
            vol_col: 0,
            pitch_slide_up_speed: 0,
            pitch_slide_down_speed: 0,
            fine_up_speed: 0,
            fine_down_speed: 0,
            extra_fine_up_speed: 0,
            extra_fine_down_speed: 0,
            vol_slide_speed: 0,
            global_vol_slide_speed: 0,
            panning_slide_speed: 0,
            retrig_speed: 0,
            retrig_vol: 0,
            retrig_counter: 0,
            tremor_pos: 0,
            tremor_param: 0,
            pattern_loop_start: 0,
            pattern_loop_count: 0,
            sample_offset_mem: 0,
            row_note: 0,
            row_instrument: 0,
            row_vol_col: 0,
            synth_trigger: false,
            synth_release: false,
            synth_accent: false,
            synth_slide: false,
            synth_hold: false,
            synth_fx: false,
        }
    }
}

/// Keyjazz / Acid Lab audition of a live synth instrument.
#[derive(Clone, Copy)]
struct SynthPreview {
    instrument: u8,
    voice: SynthVoice,
    volume: f32,
}

#[derive(Clone, Copy)]
struct PreviewState {
    instrument: u8,
    sample_idx: usize,
    pos: f64,
    step: f64,
    base_period: i32,
    tick_frames: f64,
    env_acc: f64,
    env_vol: f32,
    env_pan: f32,
    vol_env_tick: i32,
    vol_env_pos: usize,
    pan_env_tick: i32,
    pan_env_pos: usize,
    auto_vib_pos: u8,
    auto_vib_amp: u16,
    auto_vib_sweep: u16,
    volume: f32,
    pan: f32,
}

#[derive(Clone)]
struct RawPreview {
    sample: Sample,
    pos: f64,
    step: f64,
    volume: f32,
    pan: f32,
}

/// Ring buffers feeding the oscilloscopes, spectrum analyzer and vectorscope.
///
/// All buffers share one write cursor (`pos`): channel taps are written by
/// `mix_frame` and the cursor advances after the stereo output is stored, so a
/// given index holds the same instant across every buffer.
pub struct VisTap {
    channels: Box<[[f32; VIS_LEN]; MAX_CHANNELS]>,
    pub left: Box<[f32; VIS_LEN]>,
    pub right: Box<[f32; VIS_LEN]>,
    /// Next write index (the oldest sample in every ring).
    pub pos: usize,
}

impl VisTap {
    pub fn new() -> Self {
        VisTap {
            channels: Box::new([[0.0; VIS_LEN]; MAX_CHANNELS]),
            left: Box::new([0.0; VIS_LEN]),
            right: Box::new([0.0; VIS_LEN]),
            pos: 0,
        }
    }

    pub fn clear(&mut self) {
        for ch in self.channels.iter_mut() {
            ch.fill(0.0);
        }
        self.left.fill(0.0);
        self.right.fill(0.0);
        self.pos = 0;
    }

    /// Ring buffer of one channel's post-volume mono signal.
    pub fn channel(&self, ch: usize) -> &[f32; VIS_LEN] {
        &self.channels[ch.min(MAX_CHANNELS - 1)]
    }

    #[inline]
    fn set_channel(&mut self, ch: usize, v: f32) {
        self.channels[ch][self.pos] = v;
    }

    #[inline]
    fn push_output(&mut self, l: f32, r: f32) {
        self.left[self.pos] = l;
        self.right[self.pos] = r;
        self.pos = (self.pos + 1) & (VIS_LEN - 1);
    }

    /// Copy the most recent `out.len()` samples of a ring (oldest first).
    pub fn latest(ring: &[f32; VIS_LEN], pos: usize, out: &mut [f32]) {
        let n = out.len().min(VIS_LEN);
        let start = (pos + VIS_LEN - n) & (VIS_LEN - 1);
        for (k, o) in out.iter_mut().take(n).enumerate() {
            *o = ring[(start + k) & (VIS_LEN - 1)];
        }
    }
}

impl Default for VisTap {
    fn default() -> Self {
        Self::new()
    }
}

pub struct Engine {
    pub module: Module,
    pub mix_rate: u32,
    pub playing: bool,
    /// Transport is active but frozen in place (see `toggle_pause`).
    pub paused: bool,
    pub mode: PlayMode,
    /// Order queued in Jam mode to start at the next pattern boundary.
    pub queued_jam_order: Option<usize>,
    /// When true, song playback stops when it would leave the last order.
    pub stop_at_end: bool,
    pub finished: bool,
    pub song_pos: usize,
    pub pattern_index: usize,
    pub row: usize,
    /// Current tick index within the row (0 = first tick of the row).
    pub tick: u32,
    pub speed: u32,
    pub bpm: u32,
    pub global_volume: u8,
    /// Row-pair swing percentage (20..80; 50 = straight). Even rows are
    /// stretched to 2*s and odd rows shortened to 2*(1-s) of the base tick.
    pub swing: u8,
    /// User master output gain in percent (0..=200; 100 = unity).
    pub master_volume: u8,
    /// User per-channel mixer fader gains in percent (0..=200; 100 = unity).
    pub channel_volume: [u8; MAX_CHANNELS],
    channels: [Channel; INTERNAL_CHANNELS],
    /// Live synth voices, one per channel (monophonic), used when the
    /// channel's instrument is a synth instrument.
    voices: [SynthVoice; INTERNAL_CHANNELS],
    /// Instrument whose patch each voice last loaded (0 = none).
    voice_instrument: [u8; INTERNAL_CHANNELS],
    /// Preview voice for synth instruments (keyjazz, Acid Lab steps).
    synth_preview: Option<SynthPreview>,
    pub mute: [bool; MAX_CHANNELS],
    pub solo: [bool; MAX_CHANNELS],
    pos_jump_flag: bool,
    jump_order: Option<usize>,
    break_row: Option<usize>,
    pattern_loop_jump: Option<usize>,
    pattern_delay_pending: u32,
    pattern_delay_repeat: u32,
    frames_left: f64,
    pub elapsed_seconds: f64,
    pub total_ticks: u64,
    preview: Option<PreviewState>,
    /// Direct preview of an in-memory sample (Sound Lab before committing).
    raw_preview: Option<RawPreview>,
    // Metering / UI data
    pub vu_l: [f32; MAX_CHANNELS],
    pub vu_r: [f32; MAX_CHANNELS],
    peak_l: [f32; MAX_CHANNELS],
    peak_r: [f32; MAX_CHANNELS],
    pub scope: [f32; SCOPE_LEN],
    pub scope_pos: usize,
    /// Visualizer taps: per-channel post-volume mono signal plus the final
    /// stereo output, written once per mixed frame while playing.
    pub vis: VisTap,
    limiter: LookaheadLimiter,
    /// Master FX rack (filter, crusher, delay, reverb) between the master
    /// gain and the limiter. All modules are off by default.
    fx: MasterFx,
    // Audio diagnostics / protection metrics
    /// Smoothed engine render load (render time / audio buffer duration).
    pub dsp_load: f32,
    /// Slow-release hold envelope of the stereo peak measured before the
    /// limiter/hard clamp (linear).
    meter_peak: f32,
    /// Throttled dBFS snapshot of `meter_peak` for calm UI readouts.
    peak_display_db: f32,
    /// Cumulative stereo frames that exceeded the limiter ceiling while the
    /// limiter was enabled.
    pub limiter_hits: u64,
    /// Cumulative stereo frames above 0 dBFS that were hard-clamped because
    /// the limiter was bypassed.
    pub hard_clip_frames: u64,
    /// Throttled counter snapshots for UI readouts (avoid spinning digits).
    limiter_hits_display: u64,
    hard_clip_frames_display: u64,
    /// Frames accumulated toward the next 8 Hz display refresh.
    audio_display_frames: u64,
}

impl Engine {
    pub fn new(module: Module, mix_rate: u32) -> Self {
        let speed = module.speed.max(1) as u32;
        let bpm = module.bpm.clamp(MIN_BPM, MAX_BPM) as u32;
        let mix_rate = mix_rate.max(8000);
        Engine {
            module,
            mix_rate,
            playing: false,
            paused: false,
            mode: PlayMode::Song,
            queued_jam_order: None,
            stop_at_end: false,
            finished: false,
            song_pos: 0,
            pattern_index: 0,
            row: 0,
            tick: 0,
            speed,
            bpm,
            global_volume: 64,
            swing: 50,
            master_volume: DEFAULT_MASTER_VOLUME,
            channel_volume: [DEFAULT_CHANNEL_VOLUME; MAX_CHANNELS],
            channels: [Channel::silent(); INTERNAL_CHANNELS],
            voices: [SynthVoice::Off; INTERNAL_CHANNELS],
            voice_instrument: [0; INTERNAL_CHANNELS],
            synth_preview: None,
            mute: [false; MAX_CHANNELS],
            solo: [false; MAX_CHANNELS],
            pos_jump_flag: false,
            jump_order: None,
            break_row: None,
            pattern_loop_jump: None,
            pattern_delay_pending: 0,
            pattern_delay_repeat: 0,
            frames_left: 0.0,
            elapsed_seconds: 0.0,
            total_ticks: 0,
            preview: None,
            raw_preview: None,
            vu_l: [0.0; MAX_CHANNELS],
            vu_r: [0.0; MAX_CHANNELS],
            peak_l: [0.0; MAX_CHANNELS],
            peak_r: [0.0; MAX_CHANNELS],
            scope: [0.0; SCOPE_LEN],
            scope_pos: 0,
            vis: VisTap::new(),
            limiter: LookaheadLimiter::new(mix_rate),
            fx: MasterFx::new(mix_rate),
            dsp_load: 0.0,
            meter_peak: 0.0,
            peak_display_db: -120.0,
            limiter_hits: 0,
            hard_clip_frames: 0,
            limiter_hits_display: 0,
            hard_clip_frames_display: 0,
            audio_display_frames: 0,
        }
    }

    pub fn set_mix_rate(&mut self, rate: u32) {
        self.mix_rate = rate.max(8000);
        self.limiter.configure(self.mix_rate);
        self.fx.configure(self.mix_rate);
        let rate = self.mix_rate;
        for v in self.voices.iter_mut() {
            v.set_rate(rate);
        }
        if let Some(sp) = self.synth_preview.as_mut() {
            sp.voice.set_rate(rate);
        }
        for i in 0..self.module.channels {
            self.update_channel(i);
        }
    }

    /// Record how long the last engine render took relative to its audio
    /// buffer duration. Called by the audio callback and silent-clock loop.
    pub fn note_render_time(&mut self, elapsed: Duration, frames: usize) {
        if frames == 0 || self.mix_rate == 0 {
            return;
        }
        let budget = frames as f64 / self.mix_rate as f64;
        let ratio = (elapsed.as_secs_f64() / budget.max(1e-9)) as f32;
        if !ratio.is_finite() {
            return;
        }
        let sample = ratio.clamp(0.0, 9.99);
        // Exponential smoothing keeps the gauge readable across uneven
        // callback sizes without hiding sustained load.
        self.dsp_load = self.dsp_load * 0.9 + sample * 0.1;
    }

    /// Whether the lookahead limiter is currently active.
    pub fn limiter_enabled(&self) -> bool {
        self.limiter.enabled
    }

    /// Configured limiter ceiling (linear gain, 0..=1).
    pub fn limiter_ceiling(&self) -> f32 {
        self.limiter.ceiling
    }

    /// Configured limiter ceiling in dBFS (always <= 0).
    pub fn limiter_ceiling_db(&self) -> f32 {
        20.0 * self.limiter.ceiling.max(1e-6).log10()
    }

    /// Nearest matching ceiling preset index for UI highlighting.
    pub fn limiter_ceiling_preset(&self) -> usize {
        LIMITER_CEILING_PRESETS
            .iter()
            .enumerate()
            .min_by(|(_, a), (_, b)| {
                (self.limiter.ceiling - **a)
                    .abs()
                    .total_cmp(&(self.limiter.ceiling - **b).abs())
            })
            .map(|(i, _)| i)
            .unwrap_or(0)
    }

    /// Live limiter gain reduction in positive dB (0.0 = no reduction).
    pub fn limiter_reduction_db(&self) -> f32 {
        if !self.limiter.enabled {
            return 0.0;
        }
        (-20.0 * self.limiter.gain.clamp(1e-6, 1.0).log10()).max(0.0)
    }

    /// Slow-release stereo peak measured before the limiter (linear).
    pub fn meter_peak(&self) -> f32 {
        self.meter_peak
    }

    /// Throttled/slow-release pre-limiter peak in dBFS for UI display
    /// (-120.0 means silence / "-inf"). Refreshed at 8 Hz.
    pub fn meter_peak_db(&self) -> f32 {
        self.peak_display_db
    }

    /// Throttled limiter-hit counter for calm UI readouts.
    pub fn limiter_hits_display(&self) -> u64 {
        self.limiter_hits_display
    }

    /// Throttled hard-clip counter for calm UI readouts.
    pub fn hard_clip_frames_display(&self) -> u64 {
        self.hard_clip_frames_display
    }

    /// Enable or bypass the lookahead limiter. Bypassed output is hard-clamped
    /// at 0 dBFS and any over-range frames are counted in `hard_clip_frames`.
    pub fn set_limiter_enabled(&mut self, enabled: bool) {
        if self.limiter.enabled != enabled {
            self.limiter.enabled = enabled;
            self.limiter.reset();
        }
    }

    /// Set the limiter ceiling (linear gain, clamped to 0.05..=1.0).
    pub fn set_limiter_ceiling(&mut self, ceiling: f32) {
        let ceiling = ceiling.clamp(0.05, 1.0);
        if (self.limiter.ceiling - ceiling).abs() > 1e-6 {
            self.limiter.ceiling = ceiling;
            self.limiter.reset();
        }
    }

    /// Clear cumulative limiter-hit and hard-clip counters.
    pub fn reset_audio_counters(&mut self) {
        self.limiter_hits = 0;
        self.hard_clip_frames = 0;
        self.limiter_hits_display = 0;
        self.hard_clip_frames_display = 0;
    }

    /// Process one stereo frame through the limiter/clamp while updating
    /// peak and counter diagnostics.
    #[inline]
    fn process_output(&mut self, l: f32, r: f32, block_peak: &mut f32) -> (f32, f32) {
        // Master FX rack sits between the master gain and the limiter, so
        // the peak meter and limiter see (and protect against) FX output.
        let (l, r) = self.fx.process(l, r);
        let peak = l.abs().max(r.abs());
        if peak > *block_peak {
            *block_peak = peak;
        }
        if self.limiter.enabled {
            if peak > self.limiter.ceiling {
                self.limiter_hits = self.limiter_hits.saturating_add(1);
            }
        } else if peak > 1.0 {
            self.hard_clip_frames = self.hard_clip_frames.saturating_add(1);
        }
        self.limiter.process(l, r)
    }

    /// Advance throttled display snapshots. The peak readout and counters are
    /// refreshed at 8 Hz so digits stay calm instead of flickering at the
    /// audio callback rate while still feeling responsive.
    fn advance_audio_display(&mut self, frames: usize) {
        if frames == 0 || self.mix_rate == 0 {
            return;
        }
        self.audio_display_frames = self.audio_display_frames.saturating_add(frames as u64);
        let interval = (self.mix_rate as u64 / 8).max(1);
        if self.audio_display_frames >= interval {
            self.audio_display_frames %= interval;
            self.peak_display_db = if self.meter_peak > 1e-5 {
                20.0 * self.meter_peak.log10()
            } else {
                -120.0
            };
            self.limiter_hits_display = self.limiter_hits;
            self.hard_clip_frames_display = self.hard_clip_frames;
        }
    }

    fn finish_audio_block(&mut self, block_peak: f32, frames: usize) {
        // Peak-hold with a moderate slow release while music is sounding;
        // fall quickly once the output is truly silent.
        let decay = if block_peak <= 1e-6 { 0.88 } else { 0.99 };
        self.meter_peak = block_peak.max(self.meter_peak * decay);
        self.advance_audio_display(frames);
    }

    /// Replace the module and stop playback. User mixer state (mute/solo,
    /// master and channel volumes) is preserved.
    pub fn set_module(&mut self, module: Module) {
        self.stop();
        self.module = module;
        self.speed = self.module.speed.max(1) as u32;
        self.bpm = self.module.bpm.clamp(MIN_BPM, MAX_BPM) as u32;
        self.global_volume = 64;
        self.swing = 50;
        self.song_pos = 0;
        self.pattern_index = self.module.pattern_for_order(0);
        self.row = 0;
        self.elapsed_seconds = 0.0;
        self.total_ticks = 0;
        self.clear_channels();
        self.vu_l = [0.0; MAX_CHANNELS];
        self.vu_r = [0.0; MAX_CHANNELS];
        self.scope = [0.0; SCOPE_LEN];
        self.vis.clear();
    }

    pub fn clear_channels(&mut self) {
        for ch in self.channels.iter_mut() {
            *ch = Channel::silent();
        }
        self.kill_voices();
    }

    fn kill_voices(&mut self) {
        for v in self.voices.iter_mut() {
            v.kill();
        }
        self.voice_instrument = [0; INTERNAL_CHANNELS];
    }

    /// Any keyjazz / sample / synth preview sounding?
    fn any_preview(&self) -> bool {
        self.preview.is_some() || self.raw_preview.is_some() || self.synth_preview.is_some()
    }

    /// Live synth patch of an instrument number (1-based), if it is one.
    fn synth_patch_of(&self, instrument: u8) -> Option<SynthPatch> {
        self.module
            .instruments
            .get((instrument as usize).wrapping_sub(1))
            .and_then(|ins| ins.synth)
    }

    /// Is a live synth voice sounding on this channel (for tests and meters)?
    pub fn synth_voice_active(&self, ch: usize) -> bool {
        self.voices.get(ch).map(|v| v.is_active()).unwrap_or(false)
    }

    /// The live synth voice of a channel (inspection for UI and tests).
    pub fn synth_voice(&self, ch: usize) -> Option<&SynthVoice> {
        self.voices.get(ch)
    }

    /// Is a live synth preview sounding?
    pub fn synth_preview_active(&self) -> bool {
        self.synth_preview
            .map(|p| p.voice.is_active())
            .unwrap_or(false)
    }

    fn reset_song_state(&mut self) {
        self.clear_channels();
        self.pos_jump_flag = false;
        self.jump_order = None;
        self.break_row = None;
        self.pattern_loop_jump = None;
        self.pattern_delay_pending = 0;
        self.pattern_delay_repeat = 0;
        self.speed = self.module.speed.clamp(1, MAX_SPEED) as u32;
        self.bpm = self.module.bpm.clamp(MIN_BPM, MAX_BPM) as u32;
        self.global_volume = 64;
        self.tick = 0;
        self.elapsed_seconds = 0.0;
        self.total_ticks = 0;
        self.finished = false;
        self.paused = false;
        self.queued_jam_order = None;
        self.vu_l = [0.0; MAX_CHANNELS];
        self.vu_r = [0.0; MAX_CHANNELS];
        self.scope = [0.0; SCOPE_LEN];
        self.scope_pos = 0;
        self.vis.clear();
        self.limiter.reset();
        self.fx.reset();
        self.meter_peak = 0.0;
        self.peak_display_db = -120.0;
        self.audio_display_frames = 0;
    }

    fn current_rows(&self) -> usize {
        self.module
            .pattern_at(self.pattern_index)
            .map(|p| p.rows)
            .unwrap_or(64)
    }

    /// Start playing the song from an order index and row.
    pub fn play_song(&mut self, order: usize, row: usize) {
        self.reset_song_state();
        self.mode = PlayMode::Song;
        let len = self.module.orders.len().max(1);
        self.song_pos = order.min(len - 1);
        self.pattern_index = self.module.pattern_for_order(self.song_pos);
        let rows = self.current_rows();
        self.row = row.min(rows.saturating_sub(1));
        self.playing = true;
        self.tick = 0;
        self.preview = None;
        self.raw_preview = None;
        self.synth_preview = None;
        self.run_tick_zero(true);
        self.frames_left = self.tick_duration_frames();
    }

    /// Play a single pattern in a loop, starting at a row.
    pub fn play_pattern(&mut self, pattern: usize, row: usize) {
        self.reset_song_state();
        self.mode = PlayMode::Pattern;
        self.pattern_index = pattern.min(self.module.patterns.len().saturating_sub(1));
        let rows = self.current_rows();
        self.row = row.min(rows.saturating_sub(1));
        self.playing = true;
        self.tick = 0;
        self.preview = None;
        self.raw_preview = None;
        self.synth_preview = None;
        self.run_tick_zero(true);
        self.frames_left = self.tick_duration_frames();
    }

    /// Start the Live Jam clip launcher on an order. The order loops on itself
    /// until another order is queued with [`Engine::queue_jam_order`].
    pub fn play_jam(&mut self, order: usize) {
        self.reset_song_state();
        self.mode = PlayMode::Jam;
        let len = self.module.orders.len().max(1);
        self.song_pos = order.min(len - 1);
        self.pattern_index = self.module.pattern_for_order(self.song_pos);
        self.row = 0;
        self.playing = true;
        self.tick = 0;
        self.preview = None;
        self.synth_preview = None;
        self.queued_jam_order = None;
        self.run_tick_zero(true);
        self.frames_left = self.tick_duration_frames();
    }

    /// Queue an order to switch to at the next pattern boundary in Jam mode.
    pub fn queue_jam_order(&mut self, order: usize) {
        if self.mode == PlayMode::Jam && self.playing {
            let len = self.module.orders.len().max(1);
            self.queued_jam_order = Some(order.min(len - 1));
        }
    }

    /// Toggle pause for active playback. Returns `None` when nothing is
    /// playing, otherwise `Some(paused)` with the new state. Pausing freezes
    /// the replayer (row/tick/frame timing, envelopes, sample positions and
    /// effect memories) and outputs silence until resumed.
    pub fn toggle_pause(&mut self) -> Option<bool> {
        if !self.playing {
            return None;
        }
        self.paused = !self.paused;
        self.limiter.reset();
        Some(self.paused)
    }

    pub fn stop(&mut self) {
        self.playing = false;
        self.finished = false;
        self.paused = false;
        self.limiter.reset();
        self.fx.reset();
        self.queued_jam_order = None;
        self.preview = None;
        self.raw_preview = None;
        self.synth_preview = None;
        for ch in self.channels.iter_mut() {
            ch.active = false;
            ch.final_vol = 0.0;
            ch.final_period = 0;
        }
        self.kill_voices();
        self.vu_l = [0.0; MAX_CHANNELS];
        self.vu_r = [0.0; MAX_CHANNELS];
    }

    /// Stop or pause? This clone stops cleanly; kept as a separate name for UI.
    pub fn stop_preview(&mut self) {
        self.preview = None;
        self.raw_preview = None;
        // Synth previews release their gate and ring out naturally.
        if let Some(sp) = self.synth_preview.as_mut() {
            sp.voice.note_off();
        }
        if !self.playing && self.synth_preview.is_none() {
            self.limiter.reset();
        }
    }

    /// Effective frame position of a playing sample preview, for drawing a
    /// live playhead in the sample preview/editor. Returns `None` when that
    /// instrument/sample is not currently previewing or a one-shot ended.
    pub fn preview_sample_pos(&self, instrument: u8, sample_idx: usize) -> Option<f64> {
        let pv = self.preview.as_ref()?;
        if pv.instrument != instrument || pv.sample_idx != sample_idx {
            return None;
        }
        let smp = self
            .module
            .instrument(instrument)?
            .samples
            .get(sample_idx)?;
        let len = smp.data.len() as f64;
        if len <= 0.0 || pv.pos < 0.0 {
            return None;
        }
        let mut pos = pv.pos;
        if smp.has_valid_loop() {
            let ls = smp.loop_start as f64;
            let ll = smp.loop_length as f64;
            match smp.loop_type {
                LoopType::Forward => {
                    if pos >= ls + ll {
                        pos = ls + (pos - ls).rem_euclid(ll);
                    }
                }
                LoopType::PingPong => {
                    let period = 2.0 * ll;
                    if pos >= ls + period {
                        pos = ls + (pos - ls).rem_euclid(period);
                    }
                    if pos >= ls {
                        let u = pos - ls;
                        if u >= ll {
                            pos = ls + period - 1.0 - u;
                        }
                    }
                }
                LoopType::None => {}
            }
        } else if pos >= len {
            return None;
        }
        Some(pos.clamp(0.0, (len - 1.0).max(0.0)))
    }

    /// Preview an in-memory sample directly (Sound Lab preview) without
    /// modifying the module instrument/sample list.
    pub fn preview_raw_sample(&mut self, sample: Sample, note: u8) {
        self.preview = None;
        self.synth_preview = None;
        if sample.data.is_empty() || note == 0 || note >= NOTE_OFF {
            self.raw_preview = None;
            return;
        }
        let actual = note as i32 + sample.rel_note as i32;
        if !(1..=121).contains(&actual) {
            self.raw_preview = None;
            return;
        }
        let period = note_period(self.module.linear(), actual, sample.finetune);
        let step = period_to_step(period, self.module.linear(), self.mix_rate);
        let volume = 0.62 * (sample.volume as f32 / 64.0).clamp(0.25, 1.0);
        let pan = sample.panning as f32;
        self.raw_preview = Some(RawPreview {
            sample,
            pos: 0.0,
            step,
            volume,
            pan,
        });
    }

    pub fn stop_raw_preview(&mut self) {
        self.raw_preview = None;
        if !self.playing {
            self.limiter.reset();
        }
    }

    pub fn is_muted_by_user(&self, ch: usize) -> bool {
        let any_solo = self.solo.iter().take(self.module.channels).any(|&s| s);
        self.mute.get(ch).copied().unwrap_or(false)
            || (any_solo && !self.solo.get(ch).copied().unwrap_or(false))
    }

    pub fn channel_final_volume(&self, ch: usize) -> f32 {
        self.channels.get(ch).map(|c| c.final_vol).unwrap_or(0.0) * self.channel_gain(ch)
    }

    /// Master output gain as a linear multiplier (100% = 1.0).
    pub fn master_gain(&self) -> f32 {
        self.master_volume as f32 / 100.0
    }

    /// Per-channel mixer fader gain as a linear multiplier (100% = 1.0).
    pub fn channel_gain(&self, ch: usize) -> f32 {
        self.channel_volume
            .get(ch)
            .copied()
            .unwrap_or(DEFAULT_CHANNEL_VOLUME) as f32
            / 100.0
    }

    /// Capture the current user mixer state for offline mixdown.
    pub fn mix_snapshot(&self) -> MixSnapshot {
        MixSnapshot {
            master_volume: self.master_volume,
            channel_volume: self.channel_volume,
            mute: self.mute,
            solo: self.solo,
            master_fx: self.fx.settings(),
        }
    }

    /// Apply a mixer snapshot (used by background WAV export).
    pub fn apply_mix_snapshot(&mut self, mix: &MixSnapshot) {
        self.master_volume = mix.master_volume.min(MAX_MASTER_VOLUME);
        for (dst, &src) in self
            .channel_volume
            .iter_mut()
            .zip(mix.channel_volume.iter())
        {
            *dst = src.min(MAX_CHANNEL_VOLUME);
        }
        self.mute = mix.mute;
        self.solo = mix.solo;
        self.set_master_fx(mix.master_fx);
    }

    /// Current master FX rack settings.
    pub fn master_fx(&self) -> MasterFxSettings {
        self.fx.settings()
    }

    /// Change the master FX rack. Cheap and realtime-safe: buffers are
    /// pre-allocated, and parameter/on-off changes are smoothed per sample.
    /// While nothing is sounding the new values apply immediately.
    pub fn set_master_fx(&mut self, settings: MasterFxSettings) {
        self.fx.set_settings(settings);
        if !self.playing
            && self.preview.is_none()
            && self.raw_preview.is_none()
            && !self.fx.ringing()
        {
            self.fx.settle();
        }
    }

    /// True when the rack is enabled and at least one module is on.
    pub fn master_fx_active(&self) -> bool {
        self.fx.is_active()
    }

    /// True while a delay or reverb tail may still be sounding (the engine
    /// keeps rendering it after playback or previews end).
    pub fn master_fx_ringing(&self) -> bool {
        self.fx.ringing()
    }

    pub fn channel_is_active(&self, ch: usize) -> bool {
        self.channels.get(ch).map(|c| c.active).unwrap_or(false)
    }

    pub fn channel_note(&self, ch: usize) -> u8 {
        self.channels.get(ch).map(|c| c.note).unwrap_or(0)
    }

    pub fn channel_instrument(&self, ch: usize) -> u8 {
        self.channels.get(ch).map(|c| c.instrument).unwrap_or(0)
    }

    /// Fraction of the current pattern row elapsed (0.0 at the row start,
    /// approaching 1.0 at the next row). Used by the UI for smooth scrolling
    /// of the pattern view; the musical/event timing stays row-quantized.
    pub fn row_progress(&self) -> f32 {
        if !self.playing {
            return 0.0;
        }
        let speed = self.speed.max(1);
        let tick_dur = self.tick_duration_frames().max(1.0);
        let tick_frac = (1.0 - self.frames_left / tick_dur).clamp(0.0, 1.0);
        let tick = self.tick.min(speed - 1) as f64;
        ((tick + tick_frac) / speed as f64).clamp(0.0, 1.0) as f32
    }

    fn tick_duration_frames(&self) -> f64 {
        let base = self.mix_rate as f64 * 2.5 / self.bpm.max(1) as f64;
        let s = self.swing.clamp(20, 80) as f64 / 100.0;
        let factor = if (s - 0.5).abs() < 0.005 {
            1.0
        } else if self.row % 2 == 0 {
            2.0 * s
        } else {
            2.0 * (1.0 - s)
        };
        base * factor
    }

    /// Update the live tempo and keep the song header in sync.
    pub fn set_bpm(&mut self, bpm: u32) {
        let bpm = bpm.clamp(MIN_BPM as u32, MAX_BPM as u32);
        self.bpm = bpm;
        self.module.bpm = bpm as u16;
    }

    /// Update the live ticks/row speed and keep the song header in sync.
    pub fn set_speed(&mut self, speed: u32) {
        let speed = speed.clamp(1, MAX_SPEED as u32);
        self.speed = speed;
        self.module.speed = speed as u16;
    }

    pub fn set_swing(&mut self, swing: u8) {
        self.swing = swing.clamp(20, 80);
    }

    /// Set the user master output gain in percent (0..=200).
    pub fn set_master_volume(&mut self, volume: u8) {
        self.master_volume = volume.min(MAX_MASTER_VOLUME);
    }

    /// Adjust the master output gain by a signed percentage delta.
    pub fn adjust_master_volume(&mut self, delta: i32) {
        let next = (self.master_volume as i32 + delta).clamp(0, MAX_MASTER_VOLUME as i32) as u8;
        self.set_master_volume(next);
    }

    /// Set one channel's mixer fader gain in percent (0..=200).
    pub fn set_channel_volume(&mut self, ch: usize, volume: u8) {
        if let Some(slot) = self.channel_volume.get_mut(ch) {
            *slot = volume.min(MAX_CHANNEL_VOLUME);
        }
    }

    /// Adjust one channel's mixer fader gain by a signed percentage delta.
    pub fn adjust_channel_volume(&mut self, ch: usize, delta: i32) {
        if let Some(slot) = self.channel_volume.get_mut(ch) {
            *slot = (*slot as i32 + delta).clamp(0, MAX_CHANNEL_VOLUME as i32) as u8;
        }
    }

    /// Update the live global volume and refresh active channel gains.
    pub fn set_global_volume(&mut self, volume: u8) {
        self.global_volume = volume.min(64);
        let n = self.module.channels.min(INTERNAL_CHANNELS);
        for ch in 0..n {
            self.update_channel(ch);
        }
    }

    /// Immediately silence one mixer channel (Launchkey Stop pad).
    pub fn stop_channel(&mut self, ch: usize) {
        if let Some(c) = self.channels.get_mut(ch) {
            c.active = false;
            c.final_vol = 0.0;
            c.final_period = 0;
        }
        if let Some(v) = self.voices.get_mut(ch) {
            v.kill();
        }
    }

    // ---- Instrument helpers ------------------------------------------------

    fn reset_volumes(ch: &mut Channel) {
        ch.real_vol = ch.old_vol;
        ch.out_vol = ch.old_vol;
        ch.out_pan = ch.old_pan;
    }

    fn trigger_instrument(&mut self, ch: &mut Channel) {
        if ch.vib_ctrl & 0x04 == 0 {
            ch.vib_pos = 0;
        }
        if ch.vib_ctrl & 0x40 == 0 {
            ch.trem_pos = 0;
        }
        ch.retrig_counter = 0;
        ch.tremor_pos = 0;
        ch.key_off = false;
        let idx = ch.instrument.saturating_sub(1) as usize;
        let Some(ins) = self.module.instruments.get(idx) else {
            return;
        };
        if ins.vol_env.enabled() {
            ch.vol_env_tick = -1;
            ch.vol_env_pos = 0;
        }
        if ins.pan_env.enabled() {
            ch.pan_env_tick = -1;
            ch.pan_env_pos = 0;
        }
        ch.fadeout_speed = ins.fadeout as i32;
        ch.fadeout_vol = 32768;
        let depth = ins.vibrato.depth as u16;
        if depth > 0 {
            ch.auto_vib_pos = 0;
            if ins.vibrato.sweep > 0 {
                ch.auto_vib_amp = 0;
                ch.auto_vib_sweep = (depth << 8) / ins.vibrato.sweep as u16;
            } else {
                ch.auto_vib_amp = depth << 8;
                ch.auto_vib_sweep = 0;
            }
        } else {
            ch.auto_vib_pos = 0;
            ch.auto_vib_amp = 0;
            ch.auto_vib_sweep = 0;
        }
    }

    fn key_off(&mut self, ch: &mut Channel) {
        ch.key_off = true;
        let idx = ch.instrument.saturating_sub(1) as usize;
        if self.synth_patch_of(ch.instrument).is_some() {
            // Live synth: close the gate, the voice releases by itself.
            ch.synth_release = true;
            ch.synth_trigger = false;
            return;
        }
        let Some(ins) = self.module.instruments.get(idx) else {
            ch.real_vol = 0;
            ch.out_vol = 0;
            return;
        };
        if !ins.vol_env.enabled() {
            ch.real_vol = 0;
            ch.out_vol = 0;
        }
    }

    fn trigger_note(&mut self, ch: &mut Channel, mut note: u8, effect: u8, param: u8) {
        if note == NOTE_OFF {
            self.key_off(ch);
            return;
        }
        if note == 0 {
            note = ch.note;
            if note == 0 {
                return;
            }
        }
        ch.note = note;
        if self.synth_patch_of(ch.instrument).is_some() {
            self.trigger_synth_note(ch, note, effect, param);
            return;
        }
        let idx = ch.instrument.saturating_sub(1) as usize;
        let Some(ins) = self.module.instruments.get(idx) else {
            ch.active = false;
            return;
        };
        let map_idx = (note.min(96) as usize).saturating_sub(1);
        let smp_idx = ins.sample_map[map_idx] as usize;
        let Some(sample) = ins.samples.get(smp_idx) else {
            ch.active = false;
            return;
        };
        ch.sample_idx = smp_idx;
        ch.relative_note = sample.rel_note;
        ch.old_vol = sample.volume.min(64) as i32;
        ch.old_pan = sample.panning as i32;
        ch.finetune = if effect == FX_EXTENDED && (param & 0xF0) == 0x50 {
            (((param & 0x0F) as i32 * 16) - 128) as i8
        } else {
            sample.finetune
        };
        let actual = note as i32 + sample.rel_note as i32;
        if actual < 1 || actual > 121 || sample.data.is_empty() {
            ch.active = false;
            return;
        }
        let period = note_period(self.module.linear(), actual, ch.finetune);
        ch.real_period = period;
        ch.out_period = period;
        ch.final_period = period;
        let mut start = 0.0f64;
        if effect == FX_SAMPLE_OFFSET {
            if param > 0 {
                ch.sample_offset_mem = param;
            }
            start = ch.sample_offset_mem as f64 * 256.0;
        }
        ch.pos = start;
        ch.active = true;
    }

    /// Note-on for a live synth instrument: set up the channel's pitch and
    /// default volume like a sample note; `update_channel` starts the voice.
    fn trigger_synth_note(&mut self, ch: &mut Channel, note: u8, effect: u8, param: u8) {
        ch.relative_note = 0;
        ch.old_vol = SYNTH_NOTE_VOLUME as i32;
        ch.old_pan = 128;
        ch.finetune = if effect == FX_EXTENDED && (param & 0xF0) == 0x50 {
            (((param & 0x0F) as i32 * 16) - 128) as i8
        } else {
            0
        };
        let period = note_period(self.module.linear(), note as i32, ch.finetune);
        ch.real_period = period;
        ch.out_period = period;
        ch.final_period = period;
        ch.porta_target_period = period;
        ch.porta_direction = 0;
        ch.pos = 0.0;
        ch.active = true;
        ch.synth_trigger = true;
        ch.synth_release = false;
    }

    /// Peek at a channel's cell on the row that plays after the current one
    /// (ignoring pattern breaks/jumps), used to hold a gate into a slide.
    fn peek_next_cell(&self, c: usize) -> Cell {
        let ch_count = self.module.channels.min(INTERNAL_CHANNELS);
        let rows = self.current_rows();
        let use_arranger =
            matches!(self.mode, PlayMode::Song | PlayMode::Jam) && self.module.arranger.is_some();
        let next_row = self.row + 1;
        let (slot, pattern, row) = if next_row < rows {
            (self.song_pos, self.pattern_index, next_row)
        } else {
            match self.mode {
                PlayMode::Pattern => (self.song_pos, self.pattern_index, 0),
                PlayMode::Jam => {
                    let slot = self.queued_jam_order.unwrap_or(self.song_pos);
                    (slot, self.module.pattern_for_order(slot), 0)
                }
                PlayMode::Song => {
                    let mut slot = self.song_pos + 1;
                    if slot >= self.module.orders.len() {
                        slot = self.module.restart_pos as usize;
                    }
                    (slot, self.module.pattern_for_order(slot), 0)
                }
            }
        };
        if use_arranger {
            self.module.arranger_cell(slot, c, row)
        } else {
            self.module
                .patterns
                .get(pattern)
                .map(|p| p.get(row, c, ch_count))
                .unwrap_or_default()
        }
    }

    /// Per-tick live synth bookkeeping for one channel: load/sync the patch,
    /// apply automation, start/release notes and follow the channel pitch.
    fn update_synth_voice(&mut self, ch_idx: usize, ch: &mut Channel, patch: SynthPatch) {
        let rate = self.mix_rate;
        let voice = &mut self.voices[ch_idx];
        if voice.ensure_engine(&patch, rate) || self.voice_instrument[ch_idx] != ch.instrument {
            voice.load_patch(&patch);
            self.voice_instrument[ch_idx] = ch.instrument;
        } else {
            voice.sync_patch(&patch);
        }
        if ch.synth_fx {
            ch.synth_fx = false;
            voice.apply_effect(ch.effect, ch.param);
        }
        let hz = rate_to_hz(ch.step * rate as f64);
        if ch.synth_trigger {
            ch.synth_trigger = false;
            let gate = match patch.gate_rows() {
                Some(rows) if !ch.synth_hold => {
                    let row_frames = self.tick_duration_frames() * self.speed.max(1) as f64;
                    (rows as f64 * row_frames)
                        .round()
                        .clamp(1.0, u32::MAX as f64 - 1.0) as u32
                }
                _ => u32::MAX,
            };
            let voice = &mut self.voices[ch_idx];
            voice.note_on(hz, ch.synth_accent, ch.synth_slide, gate);
            ch.synth_slide = false;
        }
        let voice = &mut self.voices[ch_idx];
        if ch.synth_release {
            ch.synth_release = false;
            voice.note_off();
        }
        voice.set_frequency(hz);
        if voice.is_active() {
            ch.active = true;
        } else {
            ch.active = false;
            let frames = self.tick_duration_frames().round() as u32;
            let voice = &mut self.voices[ch_idx];
            voice.idle(frames);
        }
    }

    // ---- Envelopes / per-tick channel update -------------------------------

    fn update_channel(&mut self, ch_idx: usize) {
        if ch_idx >= self.module.channels || ch_idx >= INTERNAL_CHANNELS {
            return;
        }
        let mut ch = self.channels[ch_idx];
        let linear = self.module.linear();
        let ins_idx = ch.instrument.saturating_sub(1) as usize;
        let ins = self.module.instruments.get(ins_idx);

        let mut vol_env_factor = 1.0f32;
        let mut pan_env_value: Option<i32> = None;
        let mut final_period = ch.out_period;

        if let Some(ins) = ins {
            if ch.key_off {
                if ch.fadeout_speed > ch.fadeout_vol {
                    ch.fadeout_vol = 0;
                    ch.fadeout_speed = 0;
                } else {
                    ch.fadeout_vol -= ch.fadeout_speed;
                }
            }

            if ins.vol_env.enabled() {
                let mut st = EnvEval {
                    tick: ch.vol_env_tick,
                    pos: ch.vol_env_pos,
                };
                let v = eval_envelope(&ins.vol_env, &mut st, ch.key_off);
                ch.vol_env_tick = st.tick;
                ch.vol_env_pos = st.pos;
                vol_env_factor = v as f32 / 64.0;
            }
            if ins.pan_env.enabled() {
                let mut st = EnvEval {
                    tick: ch.pan_env_tick,
                    pos: ch.pan_env_pos,
                };
                let v = eval_envelope(&ins.pan_env, &mut st, ch.key_off);
                ch.pan_env_tick = st.tick;
                ch.pan_env_pos = st.pos;
                pan_env_value = Some(v);
            }

            let depth = ins.vibrato.depth as u16;
            if depth > 0 {
                if ch.auto_vib_sweep > 0 {
                    if !ch.key_off {
                        let next = ch.auto_vib_amp.saturating_add(ch.auto_vib_sweep);
                        if next > (depth << 8) {
                            ch.auto_vib_amp = depth << 8;
                            ch.auto_vib_sweep = 0;
                        } else {
                            ch.auto_vib_amp = next;
                        }
                    }
                }
                ch.auto_vib_pos = ch.auto_vib_pos.wrapping_add(ins.vibrato.rate);
                let pos = ch.auto_vib_pos as usize;
                let val: i32 = match ins.vibrato.kind & 3 {
                    1 => {
                        if ch.auto_vib_pos > 127 {
                            64
                        } else {
                            -64
                        }
                    }
                    2 => ((((ch.auto_vib_pos >> 1) as i32) + 64) & 127) - 64,
                    3 => ((-((ch.auto_vib_pos >> 1) as i32) + 64) & 127) - 64,
                    _ => auto_vib_sine()[pos] as i32,
                };
                let delta = (val * ch.auto_vib_amp as i32) >> 14;
                final_period = (ch.out_period + delta).clamp(1, 31999);
            }
        }
        ch.final_period = final_period;

        // Final pan with panning envelope.
        if let Some(ev) = pan_env_value {
            let delta = ev - 32;
            let pan_mul = (ch.out_pan - 128).abs() + 128;
            let pan_add = (delta * pan_mul) / 32;
            ch.final_pan = (ch.out_pan + pan_add).clamp(0, 255);
        } else {
            ch.final_pan = ch.out_pan.clamp(0, 255);
        }

        let base = (self.global_volume as f32 / 64.0)
            * (ch.out_vol.clamp(0, 64) as f32 / 64.0)
            * (ch.fadeout_vol.clamp(0, 32768) as f32 / 32768.0)
            * vol_env_factor;
        ch.step = period_to_step(ch.final_period, linear, self.mix_rate);
        match self.synth_patch_of(ch.instrument) {
            Some(patch) => self.update_synth_voice(ch_idx, &mut ch, patch),
            None => {
                if self.voices[ch_idx].is_active() {
                    // A sample instrument took over this channel.
                    self.voices[ch_idx].kill();
                }
            }
        }
        ch.final_vol = if ch.active { base.max(0.0) } else { 0.0 };
        self.channels[ch_idx] = ch;
    }

    // ---- Effect implementations --------------------------------------------

    fn do_vibrato(&self, ch: &mut Channel) {
        let mut tmp = ((ch.vib_pos >> 2) & 0x1F) as usize;
        match ch.vib_ctrl & 3 {
            0 => tmp = vibrato_table()[tmp] as usize,
            1 => {
                let mut v = ((tmp as u8) << 3) as u8;
                if (ch.vib_pos as i8) < 0 {
                    v = !v;
                }
                tmp = v as usize;
            }
            _ => tmp = 255,
        }
        let delta = ((tmp as i32) * (ch.vib_depth as i32)) >> 5;
        ch.out_period = if (ch.vib_pos as i8) < 0 {
            (ch.real_period - delta).clamp(1, 31999)
        } else {
            (ch.real_period + delta).clamp(1, 31999)
        };
        ch.vib_pos = ch.vib_pos.wrapping_add(ch.vib_speed);
    }

    fn arpeggio(&self, ch: &mut Channel, param: u8, tick: u32) {
        let t = tick % 3;
        if t == 0 {
            ch.out_period = ch.real_period;
        } else {
            let semi = if t == 1 { param >> 4 } else { param & 0x0F };
            ch.out_period = if semi == 0 {
                ch.real_period
            } else {
                transpose_period(ch.real_period, semi as i32, self.module.linear())
            };
        }
    }

    fn pitch_slide_up(&self, ch: &mut Channel, param: u8) {
        let p = if param == 0 {
            ch.pitch_slide_up_speed
        } else {
            param
        };
        ch.pitch_slide_up_speed = p;
        ch.real_period = (ch.real_period - p as i32 * 4).clamp(1, 31999);
        ch.out_period = ch.real_period;
    }

    fn pitch_slide_down(&self, ch: &mut Channel, param: u8) {
        let p = if param == 0 {
            ch.pitch_slide_down_speed
        } else {
            param
        };
        ch.pitch_slide_down_speed = p;
        ch.real_period = (ch.real_period + p as i32 * 4).clamp(1, 31999);
        ch.out_period = ch.real_period;
    }

    fn fine_pitch_slide_up(&self, ch: &mut Channel, param: u8) {
        let p = if param == 0 { ch.fine_up_speed } else { param };
        ch.fine_up_speed = p;
        ch.real_period = (ch.real_period - p as i32 * 4).clamp(1, 31999);
        ch.out_period = ch.real_period;
    }

    fn fine_pitch_slide_down(&self, ch: &mut Channel, param: u8) {
        let p = if param == 0 {
            ch.fine_down_speed
        } else {
            param
        };
        ch.fine_down_speed = p;
        ch.real_period = (ch.real_period + p as i32 * 4).clamp(1, 31999);
        ch.out_period = ch.real_period;
    }

    fn extra_fine_porta(&self, ch: &mut Channel, param: u8) {
        let kind = param >> 4;
        let mut p = param & 0x0F;
        match kind {
            1 => {
                if p == 0 {
                    p = ch.extra_fine_up_speed;
                }
                ch.extra_fine_up_speed = p;
                ch.real_period = (ch.real_period - p as i32).clamp(1, 31999);
                ch.out_period = ch.real_period;
            }
            2 => {
                if p == 0 {
                    p = ch.extra_fine_down_speed;
                }
                ch.extra_fine_down_speed = p;
                ch.real_period = (ch.real_period + p as i32).clamp(1, 31999);
                ch.out_period = ch.real_period;
            }
            _ => {}
        }
    }

    fn portamento(&self, ch: &mut Channel) {
        if ch.porta_direction == 0 {
            return;
        }
        if ch.porta_direction > 1 {
            ch.real_period -= ch.porta_speed;
            if ch.real_period <= ch.porta_target_period {
                ch.porta_direction = 1;
                ch.real_period = ch.porta_target_period;
            }
        } else {
            ch.real_period += ch.porta_speed;
            if ch.real_period >= ch.porta_target_period {
                ch.real_period = ch.porta_target_period;
            }
        }
        ch.real_period = ch.real_period.clamp(1, 31999);
        if ch.semitone_porta {
            // Quantize the slide output to semitone steps.
            let linear = self.module.linear();
            let base = if linear {
                4608i32
            } else {
                note_period(false, 49, 0)
            };
            if linear {
                let rel = base - ch.real_period;
                let steps = (rel as f64 / 64.0).round() as i32;
                ch.out_period = (base - steps * 64).clamp(1, 31999);
            } else {
                let semis = 12.0 * (ch.real_period as f64 / base as f64).log2();
                ch.out_period = (base as f64 * 2f64.powf(semis.round() / 12.0)).round() as i32;
                ch.out_period = ch.out_period.clamp(1, 31999);
            }
        } else {
            ch.out_period = ch.real_period;
        }
    }

    fn prepare_portamento(&mut self, ch: &mut Channel, cell: Cell, inst: u8) {
        if cell.note > 0 {
            if cell.note == NOTE_OFF {
                self.key_off(ch);
            } else {
                let actual = cell.note as i32 + ch.relative_note as i32;
                if (1..=121).contains(&actual) {
                    let target = note_period(self.module.linear(), actual, ch.finetune);
                    ch.porta_target_period = target;
                    ch.porta_direction = if target == ch.real_period {
                        0
                    } else if target > ch.real_period {
                        1
                    } else {
                        2
                    };
                }
            }
        }
        if inst > 0 {
            Self::reset_volumes(ch);
            if cell.note != NOTE_OFF {
                self.trigger_instrument(ch);
            }
        }
    }

    fn vol_slide(&self, ch: &mut Channel, param: u8) {
        let p = if param == 0 {
            ch.vol_slide_speed
        } else {
            param
        };
        ch.vol_slide_speed = p;
        let mut nv = ch.real_vol;
        if p & 0xF0 == 0 {
            nv -= p as i32;
            if nv < 0 {
                nv = 0;
            }
        } else {
            nv += (p >> 4) as i32;
            if nv > 64 {
                nv = 64;
            }
        }
        ch.real_vol = nv;
        ch.out_vol = nv;
    }

    fn global_vol_slide(&mut self, ch: &mut Channel, param: u8) {
        let p = if param == 0 {
            ch.global_vol_slide_speed
        } else {
            param
        };
        ch.global_vol_slide_speed = p;
        let mut nv = self.global_volume as i32;
        if p & 0xF0 == 0 {
            nv -= p as i32;
            if nv < 0 {
                nv = 0;
            }
        } else {
            nv += (p >> 4) as i32;
            if nv > 64 {
                nv = 64;
            }
        }
        self.global_volume = nv as u8;
    }

    fn fine_vol_slide_up(&self, ch: &mut Channel, param: u8) {
        let p = if param == 0 { ch.fine_up_speed } else { param };
        // FT2 keeps a separate memory for fine volume slides via E Ax/Ex? The
        // reference reuses the channel's fine volume slide memories.
        ch.fine_up_speed = p;
        ch.real_vol = (ch.real_vol + p as i32).min(64);
        ch.out_vol = ch.real_vol;
    }

    fn fine_vol_slide_down(&self, ch: &mut Channel, param: u8) {
        let p = if param == 0 {
            ch.fine_down_speed
        } else {
            param
        };
        ch.fine_down_speed = p;
        ch.real_vol = (ch.real_vol - p as i32).max(0);
        ch.out_vol = ch.real_vol;
    }

    fn panning_slide(&self, ch: &mut Channel, param: u8) {
        let p = if param == 0 {
            ch.panning_slide_speed
        } else {
            param
        };
        ch.panning_slide_speed = p;
        let mut np = ch.out_pan;
        if p & 0xF0 == 0 {
            np -= p as i32;
            if np < 0 {
                np = 0;
            }
        } else {
            np += (p >> 4) as i32;
            if np > 255 {
                np = 255;
            }
        }
        ch.out_pan = np.clamp(0, 255);
    }

    fn key_off_cmd(&mut self, ch: &mut Channel, param: u8, tick: u32) {
        if (param & 31) as u32 == tick {
            self.key_off(ch);
        }
    }

    fn set_envelope_position(&self, ch: &mut Channel, param: u8) {
        let idx = ch.instrument.saturating_sub(1) as usize;
        let Some(ins) = self.module.instruments.get(idx) else {
            return;
        };
        if ins.vol_env.enabled() {
            ch.vol_env_tick = param as i32 - 1;
            ch.vol_env_pos = 0;
        }
        if ins.pan_env.enabled() {
            ch.pan_env_tick = param as i32 - 1;
            ch.pan_env_pos = 0;
        }
    }

    fn multi_note_retrig(
        &mut self,
        ch: &mut Channel,
        param: u8,
        vol_column_data: u8,
        initial: bool,
    ) {
        let mut speed = param & 0x0F;
        if speed == 0 {
            speed = ch.retrig_speed;
        }
        ch.retrig_speed = speed;
        let mut vol = param >> 4;
        if vol == 0 {
            vol = ch.retrig_vol;
        }
        ch.retrig_vol = vol;
        if initial && vol_column_data == 0 {
            self.do_multi_note_retrig(ch);
        }
    }

    fn do_multi_note_retrig(&mut self, ch: &mut Channel) {
        let speed = ch.retrig_speed.max(1);
        let cnt = ch.retrig_counter + 1;
        if cnt < speed {
            ch.retrig_counter = cnt;
            return;
        }
        ch.retrig_counter = 0;
        let mut vol = ch.real_vol;
        match ch.retrig_vol {
            0x1 => vol -= 1,
            0x2 => vol -= 2,
            0x3 => vol -= 4,
            0x4 => vol -= 8,
            0x5 => vol -= 16,
            0x6 => vol = (vol >> 1) + (vol >> 3) + (vol >> 4),
            0x7 => vol >>= 1,
            0x8 => {}
            0x9 => vol += 1,
            0xA => vol += 2,
            0xB => vol += 4,
            0xC => vol += 8,
            0xD => vol += 16,
            0xE => vol = (vol >> 1) + vol,
            0xF => vol += vol,
            _ => {}
        }
        vol = vol.clamp(0, 64);
        ch.real_vol = vol;
        ch.out_vol = vol;
        if (0x10..=0x50).contains(&ch.vol_col) {
            let v = (ch.vol_col - 0x10).min(64) as i32;
            ch.real_vol = v;
            ch.out_vol = v;
        } else if (0xC0..=0xCF).contains(&ch.vol_col) {
            ch.out_pan = ((ch.vol_col & 0x0F) as i32) << 4;
        }
        self.trigger_note(ch, 0, 0, 0);
    }

    fn tremor(&self, ch: &mut Channel, param: u8) {
        let p = if param == 0 { ch.tremor_param } else { param };
        ch.tremor_param = p;
        let tremor_sign = ch.tremor_pos & 0x80;
        let mut data = (ch.tremor_pos & 0x7F).wrapping_sub(1);
        let mut sign = tremor_sign;
        if (data as i8) < 0 {
            if sign == 0x80 {
                sign = 0;
                data = p & 0x0F;
            } else {
                sign = 0x80;
                data = p >> 4;
            }
        }
        ch.tremor_pos = sign | data;
        ch.out_vol = if sign == 0x80 { ch.real_vol } else { 0 };
    }

    fn retrig_note(&mut self, ch: &mut Channel, param: u8, tick: u32) {
        if param == 0 {
            return;
        }
        if tick % param as u32 == 0 {
            self.trigger_note(ch, 0, 0, 0);
            self.trigger_instrument(ch);
        }
    }

    fn note_cut(&self, ch: &mut Channel, param: u8, tick: u32) {
        if tick == param as u32 {
            ch.real_vol = 0;
            ch.out_vol = 0;
        }
    }

    fn note_delay(&mut self, ch: &mut Channel, param: u8, tick: u32) {
        if param == 0 || tick != param as u32 {
            return;
        }
        let note = ch.row_note;
        self.trigger_note(ch, note, 0, 0);
        if ch.row_instrument > 0 {
            Self::reset_volumes(ch);
            self.trigger_instrument(ch);
        }
        let vc = ch.row_vol_col;
        if (0x10..=0x50).contains(&vc) {
            let v = (vc - 0x10).min(64) as i32;
            ch.out_vol = v;
            ch.real_vol = v;
        } else if (0xC0..=0xCF).contains(&vc) {
            ch.out_pan = ((vc & 0x0F) as i32) << 4;
        }
    }

    fn extended_tick_zero(&mut self, ch: &mut Channel, param: u8) {
        let kind = param >> 4;
        let low = param & 0x0F;
        match kind {
            0x1 => self.fine_pitch_slide_up(ch, low),
            0x2 => self.fine_pitch_slide_down(ch, low),
            0x3 => ch.semitone_porta = low != 0,
            0x4 => {
                // Set vibrato waveform/control (low nibble).
                ch.vib_ctrl = (ch.vib_ctrl & 0xF0) | (low & 0x0F);
            }
            0x5 => { /* E5x set finetune is applied in trigger_note */ }
            0x6 => {
                if low == 0 {
                    ch.pattern_loop_start = self.row as u8;
                } else if ch.pattern_loop_count == 0 {
                    ch.pattern_loop_count = low;
                    self.pattern_loop_jump = Some(ch.pattern_loop_start as usize);
                } else {
                    ch.pattern_loop_count -= 1;
                    if ch.pattern_loop_count > 0 {
                        self.pattern_loop_jump = Some(ch.pattern_loop_start as usize);
                    }
                }
            }
            0x7 => {
                // Set tremolo waveform/control (high nibble).
                ch.vib_ctrl = ((low & 0x0F) << 4) | (ch.vib_ctrl & 0x0F);
            }
            0x8 => {
                // Not used by FT2's E-command table, but several XM editors
                // write E8x as set-panning. Honour it as pan = x*17.
                ch.out_pan = (low as i32 * 17).min(255);
            }
            0x9 => { /* E9x retrigger runs on non-zero ticks */ }
            0xA => self.fine_vol_slide_up(ch, low),
            0xB => self.fine_vol_slide_down(ch, low),
            0xC => {
                if low == 0 {
                    ch.real_vol = 0;
                    ch.out_vol = 0;
                }
            }
            0xD => { /* delayed note is triggered on its tick */ }
            0xE => {
                if self.pattern_delay_repeat == 0 && self.pattern_delay_pending == 0 {
                    self.pattern_delay_pending = low as u32;
                }
            }
            _ => {}
        }
    }

    fn extended_tick_nonzero(&mut self, ch: &mut Channel, param: u8, tick: u32) {
        let kind = param >> 4;
        let low = param & 0x0F;
        match kind {
            0x9 => self.retrig_note(ch, low, tick),
            0xC => self.note_cut(ch, low, tick),
            0xD => self.note_delay(ch, low, tick),
            _ => {}
        }
    }

    fn handle_more_effects_tick_zero(&mut self, ch: &mut Channel, effect: u8, param: u8) {
        match effect {
            FX_POSITION_JUMP => {
                self.pos_jump_flag = true;
                // Combine with a Dxx on another channel; only default the break
                // row to 0 when no pattern break has been seen yet.
                if self.break_row.is_none() {
                    self.break_row = Some(0);
                }
                if self.mode == PlayMode::Song {
                    self.jump_order = Some(param as usize);
                }
            }
            FX_PATTERN_BREAK => {
                let row = ((param >> 4) as usize) * 10 + (param & 0x0F) as usize;
                self.break_row = Some(if row <= 63 { row } else { 0 });
                self.pos_jump_flag = true;
            }
            FX_EXTENDED => self.extended_tick_zero(ch, param),
            FX_SET_SPEED => {
                if param >= 32 {
                    self.bpm = param as u32;
                } else if param > 0 {
                    self.speed = param as u32;
                }
            }
            FX_SET_GLOBAL_VOLUME => {
                self.global_volume = param.min(64);
            }
            FX_SET_ENVELOPE_POS => self.set_envelope_position(ch, param),
            _ => {}
        }
    }

    fn handle_effects_tick_zero(&mut self, ch: &mut Channel, vol_col: u8, effect: u8, param: u8) {
        // ---- Volume column tick-zero effects ----
        let mut new_vol_col = vol_col;
        match vol_col & 0xF0 {
            0x10..=0x50 => {
                let mut v = vol_col.wrapping_sub(16);
                if v > 64 {
                    v = 64;
                }
                new_vol_col = v;
                ch.real_vol = v as i32;
                ch.out_vol = v as i32;
            }
            0x80 => {
                let v = (ch.real_vol - (vol_col & 0x0F) as i32).max(0) as u8;
                new_vol_col = v;
                ch.real_vol = v as i32;
                ch.out_vol = v as i32;
            }
            0x90 => {
                let v = (ch.real_vol + (vol_col & 0x0F) as i32).min(64) as u8;
                new_vol_col = v;
                ch.real_vol = v as i32;
                ch.out_vol = v as i32;
            }
            0xA0 => {
                let s = (vol_col & 0x0F) * 4;
                new_vol_col = s;
                if s != 0 {
                    ch.vib_speed = s;
                }
            }
            0xC0 => {
                let p = (vol_col & 0x0F) << 4;
                new_vol_col = p;
                ch.out_pan = p as i32;
            }
            _ => {}
        }

        // ---- Effect tick-zero handlers ----
        if effect == 0 && param == 0 {
            return;
        }
        match effect {
            FX_SET_PANNING => ch.out_pan = param as i32,
            FX_SET_VOLUME => {
                let v = param.min(64) as i32;
                ch.real_vol = v;
                ch.out_vol = v;
            }
            FX_MULTI_RETRIG => self.multi_note_retrig(ch, param, new_vol_col, true),
            FX_EXTRA_FINE_PORTA => self.extra_fine_porta(ch, param),
            _ => {}
        }
        self.handle_more_effects_tick_zero(ch, effect, param);
    }

    fn handle_effects_tick_nonzero_ch(&mut self, ch: &mut Channel, tick: u32) {
        // Volume column effects on non-zero ticks.
        match ch.vol_col & 0xF0 {
            0x60 => {
                let v = (ch.real_vol - (ch.vol_col & 0x0F) as i32).max(0);
                ch.real_vol = v;
                ch.out_vol = v;
            }
            0x70 => {
                let v = (ch.real_vol + (ch.vol_col & 0x0F) as i32).min(64);
                ch.real_vol = v;
                ch.out_vol = v;
            }
            0xB0 => {
                let d = ch.vol_col & 0x0F;
                if d > 0 {
                    ch.vib_depth = d;
                }
                self.do_vibrato(ch);
            }
            0xD0 => {
                let n = (ch.vol_col & 0x0F) as i32;
                if n > 0 {
                    ch.out_pan = (ch.out_pan - n).max(0);
                }
            }
            0xE0 => {
                let n = (ch.vol_col & 0x0F) as i32;
                ch.out_pan = (ch.out_pan + n).min(255);
            }
            0xF0 => self.portamento(ch),
            _ => {}
        }

        let effect = ch.effect;
        let param = ch.param;
        if effect == 0 && param == 0 {
            return;
        }
        if effect > 0x21 {
            return;
        }
        match effect {
            FX_ARPEGGIO => self.arpeggio(ch, param, tick),
            FX_PORTA_UP => self.pitch_slide_up(ch, param),
            FX_PORTA_DOWN => self.pitch_slide_down(ch, param),
            FX_TONE_PORTA => self.portamento(ch),
            FX_VIBRATO => {
                if param > 0 {
                    let depth = param & 0x0F;
                    if depth > 0 {
                        ch.vib_depth = depth;
                    }
                    let speed = (param & 0xF0) >> 2;
                    if speed > 0 {
                        ch.vib_speed = speed;
                    }
                }
                self.do_vibrato(ch);
            }
            FX_TONE_PORTA_VOL_SLIDE => {
                self.portamento(ch);
                self.vol_slide(ch, param);
            }
            FX_VIBRATO_VOL_SLIDE => {
                self.do_vibrato(ch);
                self.vol_slide(ch, param);
            }
            FX_TREMOLO => {
                if param > 0 {
                    let depth = param & 0x0F;
                    if depth > 0 {
                        ch.trem_depth = depth;
                    }
                    let speed = (param & 0xF0) >> 2;
                    if speed > 0 {
                        ch.trem_speed = speed;
                    }
                }
                let mut tmp = ((ch.trem_pos >> 2) & 0x1F) as usize;
                match (ch.vib_ctrl >> 4) & 3 {
                    0 => tmp = vibrato_table()[tmp] as usize,
                    1 => {
                        let mut v = ((tmp as u8) << 3) as u8;
                        // FT2 quirk: checks the vibrato position sign here.
                        if (ch.vib_pos as i8) < 0 {
                            v = !v;
                        }
                        tmp = v as usize;
                    }
                    _ => tmp = 255,
                }
                let delta = ((tmp as i32) * (ch.trem_depth as i32)) >> 6;
                let tv = if (ch.trem_pos as i8) < 0 {
                    (ch.real_vol - delta).max(0)
                } else {
                    (ch.real_vol + delta).min(64)
                };
                ch.out_vol = tv;
                ch.trem_pos = ch.trem_pos.wrapping_add(ch.trem_speed);
            }
            FX_VOLUME_SLIDE => self.vol_slide(ch, param),
            FX_EXTENDED => self.extended_tick_nonzero(ch, param, tick),
            FX_GLOBAL_VOLUME_SLIDE => self.global_vol_slide(ch, param),
            FX_KEY_OFF => self.key_off_cmd(ch, param, tick),
            FX_PANNING_SLIDE => self.panning_slide(ch, param),
            FX_MULTI_RETRIG => self.do_multi_note_retrig(ch),
            FX_TREMOR => self.tremor(ch, param),
            _ => {}
        }
    }

    // ---- Row/channel processing --------------------------------------------

    fn is_slide_cell(cell: &Cell) -> bool {
        cell.effect == FX_TONE_PORTA
            || cell.effect == FX_TONE_PORTA_VOL_SLIDE
            || (cell.volume & 0xF0) == 0xF0
    }

    fn process_row_channel(&mut self, ch_idx: usize, cell: Cell) {
        let mut ch = self.channels[ch_idx];

        // Restore period effects from the previous row when they end.
        if ch.effect == 0 {
            if ch.param > 0 {
                ch.out_period = ch.real_period;
            }
        } else if (ch.effect == FX_VIBRATO || ch.effect == FX_VIBRATO_VOL_SLIDE)
            && cell.effect != FX_VIBRATO
            && cell.effect != FX_VIBRATO_VOL_SLIDE
        {
            ch.out_period = ch.real_period;
        }

        ch.vol_col = cell.volume;
        ch.row_note = cell.note;
        ch.row_instrument = cell.instrument;
        ch.row_vol_col = cell.volume;
        ch.effect = cell.effect;
        ch.param = cell.param;

        let mut inst = cell.instrument;
        if inst > 0 {
            if inst as usize <= MAX_INSTRUMENTS {
                ch.instrument = inst;
            } else {
                inst = 0;
            }
        }

        let synth = self.synth_patch_of(ch.instrument).is_some();
        if synth {
            let has_note = (1..=96).contains(&cell.note);
            if has_note {
                ch.synth_accent = cell.volume == ACCENT_VOLUME_COLUMN;
                let next = self.peek_next_cell(ch_idx);
                // Hold the gate when the next row slides in (a gliding
                // note, or a note-less tie marker).
                ch.synth_hold = next.note != NOTE_OFF && Self::is_slide_cell(&next);
            }
            ch.synth_fx = livesynth::is_synth_effect(cell.effect);
            if has_note && Self::is_slide_cell(&cell) {
                // Legato slide: the note sounds at once and the voice glides
                // (constant time) instead of the tracker portamento.
                ch.synth_slide = true;
                self.trigger_note(&mut ch, cell.note, 0, 0);
                if inst > 0 {
                    Self::reset_volumes(&mut ch);
                    self.trigger_instrument(&mut ch);
                }
                self.handle_effects_tick_zero(&mut ch, cell.volume, cell.effect, cell.param);
                ch.porta_direction = 0;
                ch.porta_target_period = ch.real_period;
                self.channels[ch_idx] = ch;
                return;
            }
            ch.synth_slide = false;
        }

        // Note delay (ED1..EDF): nothing else happens on tick 0.
        if cell.effect == FX_EXTENDED && (cell.param >> 4) == 0x0D && (cell.param & 0x0F) > 0 {
            self.channels[ch_idx] = ch;
            return;
        }

        // Volume-column tone portamento (Txx group).
        if (cell.volume & 0xF0) == 0xF0 {
            let p = cell.volume & 0x0F;
            if p > 0 {
                ch.porta_speed = (p as i32 * 16) * 4;
            }
            self.prepare_portamento(&mut ch, cell, inst);
            self.handle_effects_tick_zero(&mut ch, cell.volume, cell.effect, cell.param);
            self.channels[ch_idx] = ch;
            return;
        }

        if cell.effect == FX_TONE_PORTA || cell.effect == FX_TONE_PORTA_VOL_SLIDE {
            if cell.effect != FX_TONE_PORTA_VOL_SLIDE && cell.param != 0 {
                ch.porta_speed = cell.param as i32 * 4;
            }
            self.prepare_portamento(&mut ch, cell, inst);
            self.handle_effects_tick_zero(&mut ch, cell.volume, cell.effect, cell.param);
            self.channels[ch_idx] = ch;
            return;
        }

        if cell.effect == FX_KEY_OFF && cell.param == 0 {
            self.key_off(&mut ch);
            if inst > 0 {
                Self::reset_volumes(&mut ch);
            }
            self.handle_effects_tick_zero(&mut ch, cell.volume, cell.effect, cell.param);
            self.channels[ch_idx] = ch;
            return;
        }

        if cell.note == 0 {
            if inst > 0 {
                Self::reset_volumes(&mut ch);
                self.trigger_instrument(&mut ch);
            }
            self.handle_effects_tick_zero(&mut ch, cell.volume, cell.effect, cell.param);
            self.channels[ch_idx] = ch;
            return;
        }

        if cell.note == NOTE_OFF {
            self.key_off(&mut ch);
        } else {
            self.trigger_note(&mut ch, cell.note, cell.effect, cell.param);
        }
        if inst > 0 {
            Self::reset_volumes(&mut ch);
            if cell.note != NOTE_OFF {
                self.trigger_instrument(&mut ch);
            }
        }
        self.handle_effects_tick_zero(&mut ch, cell.volume, cell.effect, cell.param);
        self.channels[ch_idx] = ch;
    }

    /// Process tick zero of the current row. When `read_new_notes` is false
    /// (pattern delay repeat), only non-zero-style effects run.
    fn run_tick_zero(&mut self, read_new_notes: bool) {
        let ch_count = self.module.channels.min(INTERNAL_CHANNELS);
        if read_new_notes {
            let pattern_idx = self.pattern_index;
            let row = self.row;
            let mut cells = [Cell::default(); INTERNAL_CHANNELS];
            let use_arranger = matches!(self.mode, PlayMode::Song | PlayMode::Jam)
                && self.module.arranger.is_some();
            if use_arranger {
                let slot = self.song_pos;
                for (c, cell) in cells.iter_mut().enumerate().take(ch_count) {
                    *cell = self.module.arranger_cell(slot, c, row);
                }
            } else if let Some(pat) = self.module.patterns.get(pattern_idx) {
                for (c, slot) in cells.iter_mut().enumerate().take(ch_count) {
                    *slot = pat.get(row, c, ch_count);
                }
            }
            for c in 0..ch_count {
                self.process_row_channel(c, cells[c]);
            }
        } else {
            for c in 0..ch_count {
                let mut ch = self.channels[c];
                self.handle_effects_tick_nonzero_ch(&mut ch, 0);
                self.channels[c] = ch;
            }
        }
        for c in 0..ch_count {
            self.update_channel(c);
        }
        self.total_ticks = self.total_ticks.wrapping_add(1);
    }

    /// Determine the next row/order at the end of a row. Returns true when new
    /// notes should be read for tick zero, false when staying on the same row
    /// because of a pattern delay.
    fn advance_row(&mut self) -> bool {
        if self.pattern_delay_pending > 0 {
            self.pattern_delay_repeat = self.pattern_delay_pending;
            self.pattern_delay_pending = 0;
        }
        let mut row = self.row + 1;
        let mut staying = false;
        if self.pattern_delay_repeat > 0 {
            self.pattern_delay_repeat -= 1;
            row = self.row;
            staying = true;
        }
        if let Some(lr) = self.pattern_loop_jump.take() {
            row = lr;
            staying = false;
        }
        let rows = self.current_rows().max(1);
        if row >= rows || self.pos_jump_flag {
            if self.mode == PlayMode::Jam {
                let len = self.module.orders.len().max(1);
                let target = self
                    .queued_jam_order
                    .take()
                    .unwrap_or(self.song_pos)
                    .min(len - 1);
                self.song_pos = target;
                self.pattern_index = self.module.pattern_for_order(target);
                self.row = 0;
                self.pos_jump_flag = false;
                self.break_row = None;
                self.jump_order = None;
                self.pattern_loop_jump = None;
                self.pattern_delay_pending = 0;
                self.pattern_delay_repeat = 0;
                for ch in self.channels.iter_mut() {
                    ch.pattern_loop_count = 0;
                }
                return true;
            }
            let target_row = self.break_row.take().unwrap_or(0);
            self.pos_jump_flag = false;
            let jump_order = self.jump_order.take();
            if self.mode == PlayMode::Song {
                let len = self.module.orders.len().max(1);
                let next_order = match jump_order {
                    // ProTracker/FT2 wrap an out-of-range Bxx target to order 0.
                    Some(o) => {
                        if o >= len {
                            0
                        } else {
                            o
                        }
                    }
                    None => self.song_pos + 1,
                };
                if jump_order.is_none() && next_order >= len {
                    if self.stop_at_end {
                        self.playing = false;
                        self.finished = true;
                        self.row = target_row.min(rows - 1);
                        return false;
                    }
                    let restart = (self.module.restart_pos as usize).min(len - 1);
                    self.song_pos = restart;
                } else {
                    self.song_pos = next_order.min(len - 1);
                }
                self.pattern_index = self.module.pattern_for_order(self.song_pos);
            }
            let new_rows = self.current_rows().max(1);
            self.row = if target_row >= new_rows {
                0
            } else {
                target_row
            };
            true
        } else {
            if row >= rows {
                row = 0;
            }
            self.row = row;
            !staying
        }
    }

    fn advance_tick(&mut self) {
        if !self.playing {
            return;
        }
        self.tick += 1;
        if self.tick >= self.speed.max(1) {
            self.tick = 0;
            let read_new_notes = self.advance_row();
            if !self.playing {
                return;
            }
            self.run_tick_zero(read_new_notes);
        } else {
            let ch_count = self.module.channels.min(INTERNAL_CHANNELS);
            let tick = self.tick;
            for c in 0..ch_count {
                let mut ch = self.channels[c];
                self.handle_effects_tick_nonzero_ch(&mut ch, tick);
                self.channels[c] = ch;
                self.update_channel(c);
            }
        }
    }

    // ---- Preview (keyjazz) -------------------------------------------------

    pub fn preview_note_on(&mut self, instrument: u8, note: u8) {
        self.raw_preview = None;
        self.synth_preview = None;
        if note == 0 || note >= NOTE_OFF {
            self.preview = None;
            return;
        }
        if self.synth_patch_of(instrument).is_some() {
            self.preview_synth_note(instrument, note, false, None);
            return;
        }
        let Some(ins) = self.module.instrument(instrument) else {
            self.preview = None;
            return;
        };
        let Some(smp_idx) = ins.sample_for_note(note) else {
            self.preview = None;
            return;
        };
        self.arm_preview(instrument, smp_idx, note);
    }

    /// Audition a live synth instrument. `gate_rows` closes the gate after
    /// that many rows at the current tempo (`None` holds it until
    /// [`Engine::stop_preview`]). Accented previews play at accent level.
    pub fn preview_synth_note(
        &mut self,
        instrument: u8,
        note: u8,
        accent: bool,
        gate_rows: Option<f32>,
    ) {
        self.preview = None;
        self.raw_preview = None;
        let Some(patch) = self.synth_patch_of(instrument) else {
            self.synth_preview = None;
            return;
        };
        if note == 0 || note > 96 {
            return;
        }
        let rate = self.mix_rate;
        // Keep the running voice so accent sweeps and filter state carry
        // over between quick auditions.
        let mut voice = match self.synth_preview {
            Some(sp) if sp.instrument == instrument => sp.voice,
            _ => SynthVoice::for_patch(&patch, rate),
        };
        voice.ensure_engine(&patch, rate);
        voice.sync_patch(&patch);
        let gate = match gate_rows {
            Some(rows) => {
                let row_frames =
                    self.mix_rate as f64 * 2.5 / self.bpm.max(1) as f64 * self.speed.max(1) as f64;
                (rows as f64 * row_frames).round().max(1.0) as u32
            }
            None => u32::MAX,
        };
        let hz = livesynth::note_hz(note) as f32;
        voice.note_on(hz, accent, false, gate);
        let level = if accent {
            64.0
        } else {
            SYNTH_NOTE_VOLUME as f32
        };
        self.synth_preview = Some(SynthPreview {
            instrument,
            voice,
            volume: level / 64.0,
        });
    }

    /// Preview one specific sample of an instrument (used by the sample editor).
    pub fn preview_sample_on(&mut self, instrument: u8, sample_idx: usize, note: u8) {
        self.raw_preview = None;
        self.synth_preview = None;
        if note == 0 || note >= NOTE_OFF {
            self.preview = None;
            return;
        }
        self.arm_preview(instrument, sample_idx, note);
    }

    fn arm_preview(&mut self, instrument: u8, sample_idx: usize, note: u8) {
        let Some(ins) = self.module.instrument(instrument) else {
            self.preview = None;
            return;
        };
        let Some(smp) = ins.samples.get(sample_idx) else {
            self.preview = None;
            return;
        };
        if smp.data.is_empty() {
            self.preview = None;
            return;
        }
        let actual = note as i32 + smp.rel_note as i32;
        if !(1..=121).contains(&actual) {
            self.preview = None;
            return;
        }
        let period = note_period(self.module.linear(), actual, smp.finetune);
        let step = period_to_step(period, self.module.linear(), self.mix_rate);
        let tick_frames = self.mix_rate as f64 * 2.5 / self.bpm.max(1) as f64;
        let depth = ins.vibrato.depth as u16;
        let (auto_vib_amp, auto_vib_sweep) = if depth > 0 {
            if ins.vibrato.sweep > 0 {
                (0, (depth << 8) / ins.vibrato.sweep as u16)
            } else {
                (depth << 8, 0)
            }
        } else {
            (0, 0)
        };
        self.preview = Some(PreviewState {
            instrument,
            sample_idx,
            pos: 0.0,
            step,
            base_period: period,
            tick_frames,
            env_acc: tick_frames,
            env_vol: 1.0,
            env_pan: 128.0,
            vol_env_tick: -1,
            vol_env_pos: 0,
            pan_env_tick: -1,
            pan_env_pos: 0,
            auto_vib_pos: 0,
            auto_vib_amp,
            auto_vib_sweep,
            volume: 0.62,
            pan: 128.0,
        });
    }

    // ---- Mixing ------------------------------------------------------------

    /// Mix the active channels and previews into un-limited stereo samples
    /// (already multiplied by the user master gain).
    fn mix_frame(&mut self) -> (f32, f32) {
        let ch_count = self.module.channels.min(INTERNAL_CHANNELS);
        let mut out_l = 0.0f32;
        let mut out_r = 0.0f32;
        let any_solo = self.solo.iter().take(ch_count).any(|&s| s);

        for i in 0..ch_count {
            self.vis.set_channel(i, 0.0);
            let audible = !self.mute[i] && (!any_solo || self.solo[i]);
            let mut ch = self.channels[i];
            let ins_idx = ch.instrument.saturating_sub(1) as usize;
            let is_synth = self
                .module
                .instruments
                .get(ins_idx)
                .map(|ins| ins.synth.is_some())
                .unwrap_or(false);
            if is_synth {
                if !ch.active {
                    continue;
                }
                // Live synth voice: keep it running even when muted or at
                // zero volume so gates and envelopes keep real time.
                let v = self.voices[i].render();
                if !self.voices[i].is_active() {
                    ch.active = false;
                    self.channels[i] = ch;
                }
                if !audible || ch.final_vol <= 0.0 {
                    continue;
                }
                let (l, r) = self.channel_out(i, &ch, v);
                out_l += l;
                out_r += r;
                continue;
            }
            if !audible {
                continue;
            }
            if !ch.active || ch.final_vol <= 0.0 {
                continue;
            }
            let Some(ins) = self.module.instruments.get(ins_idx) else {
                ch.active = false;
                self.channels[i] = ch;
                continue;
            };
            let Some(smp) = ins.samples.get(ch.sample_idx) else {
                ch.active = false;
                self.channels[i] = ch;
                continue;
            };
            if smp.data.is_empty() {
                ch.active = false;
                self.channels[i] = ch;
                continue;
            }
            let len = smp.data.len() as f64;
            let has_loop = smp.has_valid_loop();
            if !has_loop {
                if ch.pos >= len {
                    ch.active = false;
                    self.channels[i] = ch;
                    continue;
                }
            } else {
                let ls = smp.loop_start as f64;
                let ll = smp.loop_length as f64;
                match smp.loop_type {
                    LoopType::Forward => {
                        if ch.pos >= ls + ll {
                            ch.pos = ls + (ch.pos - ls).rem_euclid(ll);
                        }
                    }
                    LoopType::PingPong => {
                        if ch.pos >= ls + 2.0 * ll {
                            ch.pos = ls + (ch.pos - ls).rem_euclid(2.0 * ll);
                        }
                    }
                    LoopType::None => {}
                }
            }
            let v = read_sample_cubic(smp, ch.pos).clamp(-4.0, 4.0);
            let (l, r) = self.channel_out(i, &ch, v);
            out_l += l;
            out_r += r;
            ch.pos += ch.step;
            self.channels[i] = ch;
        }
        self.mix_preview(&mut out_l, &mut out_r);
        self.mix_raw_preview(&mut out_l, &mut out_r);
        let master = self.master_gain();
        (out_l * master, out_r * master)
    }

    /// Pan, fader gain, visualizer tap and peak meter for one channel's
    /// mono signal; returns its stereo contribution.
    #[inline]
    fn channel_out(&mut self, i: usize, ch: &Channel, v: f32) -> (f32, f32) {
        let pan = ch.final_pan.clamp(0, 255) as f32 / 255.0;
        let ang = pan * FRAC_PI_2;
        let gain = ch.final_vol * self.channel_volume[i].min(MAX_CHANNEL_VOLUME) as f32 / 100.0;
        let l = v * gain * ang.cos();
        let r = v * gain * ang.sin();
        self.vis.set_channel(i, v * gain);
        let peak = (v * gain).abs() * FRAC_1_SQRT_2;
        if peak > self.peak_l[i] {
            self.peak_l[i] = peak;
        }
        if peak > self.peak_r[i] {
            self.peak_r[i] = peak;
        }
        (l, r)
    }

    /// Mix the live synth preview voice (centre panned).
    fn mix_synth_preview(&mut self, out_l: &mut f32, out_r: &mut f32) {
        let Some(sp) = self.synth_preview.as_mut() else {
            return;
        };
        let v = sp.voice.render() * sp.volume * FRAC_1_SQRT_2;
        *out_l += v;
        *out_r += v;
        if !sp.voice.is_active() {
            self.synth_preview = None;
        }
    }

    /// Follow knob moves on the previewed synth instrument (once per block).
    fn sync_synth_preview(&mut self) {
        let Some(sp) = self.synth_preview else {
            return;
        };
        match self.synth_patch_of(sp.instrument) {
            Some(patch) => {
                if let Some(p) = self.synth_preview.as_mut() {
                    p.voice.sync_patch(&patch);
                }
            }
            None => self.synth_preview = None,
        }
    }

    fn mix_raw_preview(&mut self, out_l: &mut f32, out_r: &mut f32) {
        let Some(mut rp) = self.raw_preview.take() else {
            return;
        };
        let len = rp.sample.data.len() as f64;
        if len <= 0.0 {
            return;
        }
        if rp.pos >= len && rp.sample.loop_type == LoopType::None {
            return;
        }
        let v = read_sample_cubic(&rp.sample, rp.pos).clamp(-4.0, 4.0);
        let pan = (rp.pan / 255.0).clamp(0.0, 1.0);
        let ang = pan * FRAC_PI_2;
        *out_l += v * rp.volume * ang.cos();
        *out_r += v * rp.volume * ang.sin();
        rp.pos += rp.step;
        if rp.sample.has_valid_loop() {
            let ls = rp.sample.loop_start as f64;
            let ll = rp.sample.loop_length as f64;
            if rp.sample.loop_type == LoopType::Forward && rp.pos >= ls + ll {
                rp.pos = ls + (rp.pos - ls).rem_euclid(ll);
            } else if rp.sample.loop_type == LoopType::PingPong && rp.pos >= ls + 2.0 * ll {
                rp.pos = ls + (rp.pos - ls).rem_euclid(2.0 * ll);
            }
            self.raw_preview = Some(rp);
        } else if rp.pos < len {
            self.raw_preview = Some(rp);
        }
    }

    fn mix_preview(&mut self, out_l: &mut f32, out_r: &mut f32) {
        self.mix_synth_preview(out_l, out_r);
        let Some(mut pv) = self.preview else { return };
        let linear = self.module.linear();
        let mix_rate = self.mix_rate;
        let Some(ins) = self
            .module
            .instruments
            .get(pv.instrument.saturating_sub(1) as usize)
        else {
            self.preview = None;
            return;
        };
        let Some(smp) = ins.samples.get(pv.sample_idx) else {
            self.preview = None;
            return;
        };
        if smp.data.is_empty() {
            self.preview = None;
            return;
        }
        let len = smp.data.len() as f64;
        if pv.pos >= len && smp.loop_type == LoopType::None {
            self.preview = None;
            return;
        }
        // Advance instrument envelopes and auto-vibrato at tracker tick rate.
        pv.env_acc += 1.0;
        if pv.tick_frames > 0.0 && pv.env_acc >= pv.tick_frames {
            pv.env_acc -= pv.tick_frames;
            if ins.vol_env.enabled() {
                let mut st = EnvEval {
                    tick: pv.vol_env_tick,
                    pos: pv.vol_env_pos,
                };
                let val = eval_envelope(&ins.vol_env, &mut st, false);
                pv.vol_env_tick = st.tick;
                pv.vol_env_pos = st.pos;
                pv.env_vol = val as f32 / 64.0;
                // A non-sustaining/non-looping volume envelope that has run
                // to zero means the preview is silent; end it so the sample
                // playhead stops together with the sound.
                let last = ins.vol_env.points.last().copied();
                let done = !ins.vol_env.sustain_enabled()
                    && !ins.vol_env.loop_enabled()
                    && last.map(|(tick, value)| value == 0 && pv.vol_env_tick >= tick as i32)
                        == Some(true);
                if done {
                    self.preview = None;
                    return;
                }
            } else {
                pv.env_vol = 1.0;
            }
            if ins.pan_env.enabled() {
                let mut st = EnvEval {
                    tick: pv.pan_env_tick,
                    pos: pv.pan_env_pos,
                };
                let val = eval_envelope(&ins.pan_env, &mut st, false);
                pv.pan_env_tick = st.tick;
                pv.pan_env_pos = st.pos;
                let pan_mul = (pv.pan - 128.0).abs() + 128.0;
                pv.env_pan = (pv.pan + (val as f32 - 32.0) * pan_mul / 32.0).clamp(0.0, 255.0);
            } else {
                pv.env_pan = pv.pan;
            }
            let depth = ins.vibrato.depth as u16;
            if depth > 0 {
                if pv.auto_vib_sweep > 0 {
                    let next = pv.auto_vib_amp.saturating_add(pv.auto_vib_sweep);
                    if next > (depth << 8) {
                        pv.auto_vib_amp = depth << 8;
                        pv.auto_vib_sweep = 0;
                    } else {
                        pv.auto_vib_amp = next;
                    }
                }
                pv.auto_vib_pos = pv.auto_vib_pos.wrapping_add(ins.vibrato.rate);
                let pos = pv.auto_vib_pos as usize;
                let val: i32 = match ins.vibrato.kind & 3 {
                    1 => {
                        if pv.auto_vib_pos > 127 {
                            64
                        } else {
                            -64
                        }
                    }
                    2 => ((((pv.auto_vib_pos >> 1) as i32) + 64) & 127) - 64,
                    3 => ((-((pv.auto_vib_pos >> 1) as i32) + 64) & 127) - 64,
                    _ => auto_vib_sine()[pos] as i32,
                };
                let delta = (val * pv.auto_vib_amp as i32) >> 14;
                let period = (pv.base_period + delta).clamp(1, 31999);
                pv.step = period_to_step(period, linear, mix_rate);
            } else {
                pv.step = period_to_step(pv.base_period, linear, mix_rate);
            }
        }
        let v = read_sample_cubic(smp, pv.pos).clamp(-4.0, 4.0);
        let pan = (pv.env_pan / 255.0).clamp(0.0, 1.0);
        let ang = pan * FRAC_PI_2;
        let gain = pv.volume * pv.env_vol.clamp(0.0, 1.0);
        *out_l += v * gain * ang.cos();
        *out_r += v * gain * ang.sin();
        pv.pos += pv.step;
        self.preview = Some(pv);
    }

    /// Render interleaved stereo float samples. Advances the replayer in real
    /// time according to the current BPM and mix rate.
    pub fn render(&mut self, out: &mut [f32]) {
        let frames = out.len() / 2;
        if frames == 0 {
            return;
        }
        self.fx.set_bpm(self.bpm);
        self.sync_synth_preview();
        if !self.playing && !self.any_preview() && self.fx.ringing() {
            // Nothing is sounding, but a delay/reverb tail is: let it ring
            // out (after a preview note or the natural end of the song), then
            // drop back to the cheap silent path once it is inaudible.
            let mut block_peak = 0.0f32;
            let mut out_peak = 0.0f32;
            for f in 0..frames {
                let (l, r) = self.process_output(0.0, 0.0, &mut block_peak);
                out[f * 2] = l;
                out[f * 2 + 1] = r;
                out_peak = out_peak.max(l.abs()).max(r.abs());
                self.vis.push_output(l, r);
            }
            self.fx
                .note_tail_block(block_peak.max(out_peak), frames, FX_TAIL_SILENCE);
            self.decay_vu();
            self.finish_audio_block(block_peak, frames);
            return;
        }
        if !self.playing && !self.any_preview() {
            self.limiter.reset();
            for s in out.iter_mut().take(frames * 2) {
                *s = 0.0;
            }
            self.decay_meters(frames);
            return;
        }
        if self.playing && self.paused {
            // Frozen transport: output silence (preview notes may still sound),
            // preserve every timing/sample/envelope state, and let meters decay.
            if !self.any_preview() {
                self.limiter.reset();
                for f in 0..frames {
                    out[f * 2] = 0.0;
                    out[f * 2 + 1] = 0.0;
                }
                self.decay_meters(frames);
                return;
            }
            let mut block_peak = 0.0f32;
            for f in 0..frames {
                let mut l = 0.0f32;
                let mut r = 0.0f32;
                self.mix_preview(&mut l, &mut r);
                self.mix_raw_preview(&mut l, &mut r);
                let master = self.master_gain();
                let (l, r) = self.process_output(l * master, r * master, &mut block_peak);
                out[f * 2] = l;
                out[f * 2 + 1] = r;
                self.vis.push_output(l, r);
            }
            self.decay_vu();
            self.finish_audio_block(block_peak, frames);
            return;
        }
        self.peak_l = [0.0; MAX_CHANNELS];
        self.peak_r = [0.0; MAX_CHANNELS];
        let mut block_peak = 0.0f32;
        for f in 0..frames {
            if self.playing {
                if self.frames_left <= 0.0 {
                    self.advance_tick();
                    self.frames_left += self.tick_duration_frames();
                }
                if self.playing {
                    let (l, r) = self.mix_frame();
                    let (l, r) = self.process_output(l, r, &mut block_peak);
                    out[f * 2] = l;
                    out[f * 2 + 1] = r;
                    self.scope[self.scope_pos] = (l + r) * 0.5;
                    self.scope_pos = (self.scope_pos + 1) % SCOPE_LEN;
                    self.vis.push_output(l, r);
                    self.frames_left -= 1.0;
                    self.elapsed_seconds += 1.0 / self.mix_rate as f64;
                    continue;
                }
            }
            // Not playing: preview voices may still sound.
            let mut l = 0.0f32;
            let mut r = 0.0f32;
            self.mix_preview(&mut l, &mut r);
            self.mix_raw_preview(&mut l, &mut r);
            let master = self.master_gain();
            let (l, r) = self.process_output(l * master, r * master, &mut block_peak);
            out[f * 2] = l;
            out[f * 2 + 1] = r;
            self.vis.push_output(l, r);
        }
        for i in 0..MAX_CHANNELS {
            self.vu_l[i] = self.vu_l[i] * 0.78 + self.peak_l[i] * 0.22;
            self.vu_r[i] = self.vu_r[i] * 0.78 + self.peak_r[i] * 0.22;
        }
        self.finish_audio_block(block_peak, frames);
    }

    fn decay_vu(&mut self) {
        for i in 0..MAX_CHANNELS {
            self.vu_l[i] *= 0.8;
            self.vu_r[i] *= 0.8;
        }
    }

    fn decay_meters(&mut self, frames: usize) {
        self.decay_vu();
        self.meter_peak *= 0.8;
        self.advance_audio_display(frames);
    }

    /// Slow display decay for the UI silent-clock loop when no audio callback
    /// is running (60 Hz loop, roughly matching one-block decay per ~8 frames).
    pub fn idle_meter_tick(&mut self) {
        self.decay_vu();
        self.meter_peak *= 0.94;
        self.dsp_load *= 0.98;
        let tick_frames = (self.mix_rate / 60).max(1) as usize;
        self.advance_audio_display(tick_frames);
    }
}

fn cubic(y0: f32, y1: f32, y2: f32, y3: f32, t: f32) -> f32 {
    let a0 = -0.5 * y0 + 1.5 * y1 - 1.5 * y2 + 0.5 * y3;
    let a1 = y0 - 2.5 * y1 + 2.0 * y2 - 0.5 * y3;
    let a2 = -0.5 * y0 + 0.5 * y2;
    let a3 = y1;
    ((a0 * t + a1) * t + a2) * t + a3
}

/// Cubic sample read with forward / ping-pong loop support.
fn read_sample_cubic(sample: &Sample, pos: f64) -> f32 {
    let len = sample.data.len();
    if len == 0 || pos < 0.0 {
        return 0.0;
    }
    let loop_valid = sample.has_valid_loop();
    match sample.loop_type {
        LoopType::PingPong if loop_valid => {
            let ls = sample.loop_start as i64;
            let l = sample.loop_length as i64;
            let period = 2 * l;
            let map = |q: i64| -> f32 {
                if q < 0 {
                    return 0.0;
                }
                let idx = if q < ls {
                    q
                } else {
                    let u = (q - ls).rem_euclid(period);
                    let off = if u < l { u } else { period - 1 - u };
                    ls + off
                };
                if idx >= 0 && (idx as usize) < len {
                    sample.data[idx as usize]
                } else {
                    0.0
                }
            };
            let base = pos.floor();
            let frac = (pos - base) as f32;
            let b = base as i64;
            cubic(map(b - 1), map(b), map(b + 1), map(b + 2), frac)
        }
        LoopType::Forward if loop_valid => {
            let ls = sample.loop_start as i64;
            let le = ls + sample.loop_length as i64;
            let ll = sample.loop_length as i64;
            let get = |i: i64| -> f32 {
                if i < 0 {
                    return 0.0;
                }
                let idx = if i >= le {
                    ls + (i - ls).rem_euclid(ll)
                } else {
                    i
                };
                if idx >= 0 && (idx as usize) < len {
                    sample.data[idx as usize]
                } else {
                    0.0
                }
            };
            let base = pos.floor();
            let frac = (pos - base) as f32;
            let b = base as i64;
            cubic(get(b - 1), get(b), get(b + 1), get(b + 2), frac)
        }
        _ => {
            let get = |i: i64| -> f32 {
                if i >= 0 && (i as usize) < len {
                    sample.data[i as usize]
                } else {
                    0.0
                }
            };
            let base = pos.floor();
            let frac = (pos - base) as f32;
            let b = base as i64;
            cubic(get(b - 1), get(b), get(b + 1), get(b + 2), frac)
        }
    }
}

/// Render a module offline to interleaved stereo float samples.
///
/// Stops when playback would leave the last order (or after `max_seconds` for
/// songs that loop via position jumps). A short fade-out avoids end clicks.
pub fn render_module(module: &Module, sample_rate: u32, max_seconds: f64) -> Vec<f32> {
    let mut e = Engine::new(module.clone(), sample_rate);
    e.stop_at_end = true;
    e.play_song(0, 0);
    let max_frames = ((max_seconds.max(0.1)) * sample_rate as f64) as usize;
    let mut out: Vec<f32> = Vec::new();
    let mut buf = [0.0f32; 2 * 1024];
    while e.playing && out.len() / 2 < max_frames {
        e.render(&mut buf);
        let remaining = max_frames - out.len() / 2;
        let take = remaining.min(1024) * 2;
        out.extend_from_slice(&buf[..take]);
    }
    // Retain only stereo pairs.
    let mut frames = out.len() / 2;
    if frames == 0 {
        return vec![0.0; 2];
    }
    let fade_frames = (sample_rate as usize / 200).min(frames);
    for i in 0..fade_frames {
        let idx = frames - 1 - i;
        let g = i as f32 / fade_frames as f32;
        out[idx * 2] *= g;
        out[idx * 2 + 1] *= g;
    }
    let _ = &mut frames;
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::demo::build_demo_song;

    #[test]
    fn row_progress_advances_through_ticks_and_freezes_while_paused() {
        let mut m = dc_module();
        m.speed = 2;
        m.bpm = 250;
        m.patterns[0].resize_rows(4, 1);
        // 50000 Hz at 250 BPM => 500 frames per tick, 1000 per row.
        let mut e = Engine::new(m, 50000);
        e.play_song(0, 0);
        assert!(e.row_progress().abs() < 1e-4);
        let mut buf = vec![0.0f32; 2 * 250];
        e.render(&mut buf); // half of tick 0
        let p = e.row_progress();
        assert!((p - 0.25).abs() < 0.02, "half tick should be 1/4 row: {p}");
        assert_eq!(e.toggle_pause(), Some(true));
        let frozen = e.row_progress();
        e.render(&mut vec![0.0f32; 2 * 300]);
        assert!((e.row_progress() - frozen).abs() < 1e-6);
        assert_eq!(e.toggle_pause(), Some(false));
        e.render(&mut vec![0.0f32; 2 * 500]);
        let p2 = e.row_progress();
        assert!(p2 > 0.6, "progress should continue after resume: {p2}");
    }

    #[test]
    fn period_tables() {
        // C-4 finetune 0: linear 4608, Amiga 1712, both -> 8363 Hz at C-4.
        assert_eq!(note_period(true, 49, 0), 4608);
        assert_eq!(note_period(false, 49, 0), 1712);
        let step = period_to_step(4608, true, 8363);
        assert!((step - 1.0).abs() < 1e-9);
        // One octave up halves the period in linear mode.
        assert_eq!(note_period(true, 61, 0), 4608 - 12 * 64);
    }

    #[test]
    fn envelope_sustain_and_loop() {
        let env = Envelope {
            points: vec![(0, 64), (5, 32), (10, 64)],
            sustain: 1,
            loop_start: 0,
            loop_end: 2,
            flags: 0x01 | 0x02 | 0x04,
        };
        let mut st = EnvEval { tick: -1, pos: 0 };
        let vals: Vec<i32> = (0..8)
            .map(|_| eval_envelope(&env, &mut st, false))
            .collect();
        assert_eq!(vals[0], 64);
        assert_eq!(vals[5], 32);
        // Held at sustain after tick 5.
        assert_eq!(vals[6], 32);
        assert_eq!(vals[7], 32);
        let rel: Vec<i32> = (0..7).map(|_| eval_envelope(&env, &mut st, true)).collect();
        // After key-off it moves through the loop.
        assert!(rel.iter().any(|&v| v > 32));
    }

    #[test]
    fn preview_applies_volume_and_pan_envelopes() {
        let mut m = Module::new(2);
        m.instruments[0] = Instrument {
            name: "S".into(),
            sample_map: [0; 96],
            samples: vec![Sample {
                name: "dc".into(),
                data: vec![0.5; 64],
                volume: 64,
                loop_start: 0,
                loop_length: 64,
                loop_type: LoopType::Forward,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        let rms = |buf: &[f32]| -> f32 {
            (buf.iter().map(|x| x * x).sum::<f32>() / buf.len() as f32).sqrt()
        };
        let mut e = Engine::new(m.clone(), 44100);
        e.preview_note_on(1, 49);
        let mut flat = vec![0.0f32; 2 * 10000];
        e.render(&mut flat);
        let flat_rms = rms(&flat);
        assert!(flat_rms > 0.01);

        // A volume envelope that drops to zero after one tick must reduce preview output.
        m.instruments[0].vol_env = Envelope {
            points: vec![(0, 64), (1, 0)],
            flags: 0x01,
            ..Envelope::default()
        };
        let mut e = Engine::new(m.clone(), 44100);
        e.preview_note_on(1, 49);
        let mut shaped = vec![0.0f32; 2 * 10000];
        e.render(&mut shaped);
        assert!(
            rms(&shaped) < flat_rms * 0.45,
            "volume envelope should shape preview: flat={flat_rms} shaped={}",
            rms(&shaped)
        );

        // A hard-right panning envelope must push preview output to the right channel.
        m.instruments[0].vol_env = Envelope::default();
        m.instruments[0].pan_env = Envelope {
            points: vec![(0, 64), (63, 64)],
            flags: 0x01,
            ..Envelope::default()
        };
        let mut e = Engine::new(m, 44100);
        e.preview_note_on(1, 49);
        let mut panned = vec![0.0f32; 2 * 2000];
        e.render(&mut panned);
        let left: f32 = panned.iter().step_by(2).map(|v| v.abs()).sum();
        let right: f32 = panned.iter().skip(1).step_by(2).map(|v| v.abs()).sum();
        assert!(
            right > left * 4.0,
            "panning envelope should shift preview right: L={left} R={right}"
        );
    }

    fn render_frames(e: &mut Engine, frames: usize) -> Vec<f32> {
        let mut out = vec![0.0f32; frames * 2];
        for chunk in out.chunks_mut(512) {
            e.render(chunk);
        }
        out
    }

    #[test]
    fn master_fx_rack_is_transparent_when_off_and_audible_when_on() {
        use master_fx::{FxPreset, MasterFxSettings};
        let song = build_demo_song();
        let play = |fx: MasterFxSettings| -> Vec<f32> {
            let mut e = Engine::new(song.clone(), 44100);
            e.set_master_fx(fx);
            e.play_song(0, 0);
            render_frames(&mut e, 44100)
        };
        let plain = {
            let mut e = Engine::new(song.clone(), 44100);
            e.play_song(0, 0);
            render_frames(&mut e, 44100)
        };
        assert_eq!(play(MasterFxSettings::default()), plain);
        let bypassed = MasterFxSettings {
            enabled: false,
            ..FxPreset::DubDelay.settings()
        };
        assert_eq!(play(bypassed), plain, "rack bypass must be bit-exact");
        for preset in [
            FxPreset::LoFi,
            FxPreset::DubDelay,
            FxPreset::BigHall,
            FxPreset::Telephone,
            FxPreset::EightBit,
        ] {
            let out = play(preset.settings());
            assert_ne!(out, plain, "{preset:?} should change the output");
            assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
        }
        // The snapshot carries the rack to an export engine.
        let mut e = Engine::new(song.clone(), 44100);
        e.set_master_fx(FxPreset::BigHall.settings());
        let snap = e.mix_snapshot();
        let mut other = Engine::new(song, 44100);
        other.apply_mix_snapshot(&snap);
        assert_eq!(other.master_fx(), FxPreset::BigHall.settings());
        assert!(other.master_fx_active());
    }

    #[test]
    fn master_fx_tail_rings_after_song_end_and_stop_clears_it() {
        let mut m = dc_module();
        m.patterns[0] = Pattern::new(2, 1);
        m.patterns[0].set(
            0,
            0,
            1,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        let mut e = Engine::new(m, 44100);
        e.set_master_fx(master_fx::FxPreset::BigHall.settings());
        e.stop_at_end = true;
        e.play_song(0, 0);
        render_frames(&mut e, 4096);
        assert!(!e.playing, "short song should have ended");
        assert!(e.master_fx_ringing());
        let tail = render_frames(&mut e, 4096);
        assert!(
            tail.iter().any(|v| v.abs() > 1e-4),
            "reverb tail should keep sounding after the song ends"
        );
        // Pausing keeps the tail frozen (no reset) ...
        e.stop_at_end = false;
        e.play_song(0, 0);
        render_frames(&mut e, 2048);
        assert_eq!(e.toggle_pause(), Some(true));
        assert!(render_frames(&mut e, 512).iter().all(|&v| v == 0.0));
        assert!(e.master_fx_ringing(), "pause must not clear the FX state");
        assert_eq!(e.toggle_pause(), Some(false));
        // ... while Stop clears it so nothing bleeds into the next play.
        e.stop();
        assert!(!e.master_fx_ringing());
        assert!(render_frames(&mut e, 2048).iter().all(|&v| v == 0.0));
    }

    fn dc_module() -> Module {
        let mut m = Module::new(1);
        m.channels = 1;
        m.speed = 1;
        m.bpm = 255;
        m.orders = vec![0];
        m.patterns[0] = Pattern::new(1, 1);
        m.instruments[0] = Instrument {
            sample_map: [0; 96],
            samples: vec![Sample {
                data: vec![0.2; 64],
                volume: 64,
                loop_start: 0,
                loop_length: 64,
                loop_type: LoopType::Forward,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        m.patterns[0].set(
            0,
            0,
            1,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        m
    }

    #[test]
    fn master_and_channel_volume_scale_output() {
        let m = dc_module();
        let sample = |master: u8, ch: u8| -> f32 {
            let mut e = Engine::new(m.clone(), 44100);
            e.set_master_volume(master);
            e.set_channel_volume(0, ch);
            e.play_song(0, 0);
            let mut buf = vec![0.0f32; 2 * 128];
            e.render(&mut buf);
            buf[buf.len() - 2].abs()
        };
        let base = sample(100, 100);
        assert!(base > 0.05, "base level too low: {base}");
        // Values stay below the limiter ceiling, so scaling is linear.
        assert!((sample(200, 100) - base * 2.0).abs() < 1e-4);
        assert!((sample(50, 100) - base * 0.5).abs() < 1e-4);
        assert!(sample(0, 100) < 1e-6);
        assert!(sample(100, 0) < 1e-6);
        assert!((sample(100, 50) - base * 0.5).abs() < 1e-4);
        assert!((sample(100, 200) - base * 2.0).abs() < 1e-4);
        assert!((sample(50, 50) - base * 0.25).abs() < 1e-4);
    }

    #[test]
    fn mixer_volume_setters_snapshot_and_preservation() {
        let mut e = Engine::new(Module::new(2), 44100);
        assert_eq!(e.master_volume, DEFAULT_MASTER_VOLUME);
        assert!(e
            .channel_volume
            .iter()
            .all(|&v| v == DEFAULT_CHANNEL_VOLUME));
        e.set_master_volume(250);
        assert_eq!(e.master_volume, MAX_MASTER_VOLUME);
        e.adjust_master_volume(-50);
        assert_eq!(e.master_volume, 150);
        e.adjust_master_volume(-999);
        assert_eq!(e.master_volume, 0);
        e.set_master_volume(125);
        e.set_channel_volume(1, 255);
        assert_eq!(e.channel_volume[1], MAX_CHANNEL_VOLUME);
        e.adjust_channel_volume(1, -75);
        assert_eq!(e.channel_volume[1], 125);
        e.set_channel_volume(3, 80);
        e.mute[0] = true;
        e.solo[2] = true;

        let snap = e.mix_snapshot();
        let mut loaded = Engine::new(Module::new(4), 44100);
        loaded.apply_mix_snapshot(&snap);
        assert_eq!(loaded.master_volume, 125);
        assert_eq!(loaded.channel_volume[1], 125);
        assert_eq!(loaded.channel_volume[3], 80);
        assert!(loaded.mute[0]);
        assert!(loaded.solo[2]);

        // Loading another module preserves the user's mixer settings.
        e.set_module(build_demo_song());
        assert_eq!(e.master_volume, 125);
        assert_eq!(e.channel_volume[1], 125);
        assert_eq!(e.channel_volume[3], 80);
        assert!(e.mute[0]);
        assert!(e.solo[2]);
    }

    #[test]
    fn engine_renders_demo_audio() {
        let m = build_demo_song();
        let out = render_module(&m, 44100, 20.0);
        assert!(out.len() > 44100 * 2, "should render at least a second");
        let peak = out.iter().cloned().fold(0.0f32, |a, b| a.max(b.abs()));
        let rms = (out.iter().map(|x| x * x).sum::<f32>() / out.len() as f32).sqrt();
        assert!(peak > 0.05, "peak too low: {peak}");
        assert!(rms > 0.005, "rms too low: {rms}");
        assert!(
            peak <= LIMITER_CEILING + 1e-4,
            "output must stay under the limiter ceiling: {peak}"
        );
        assert!(out.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn lookahead_limiter_keeps_peaks_below_ceiling_without_waveshaping() {
        let mut m = Module::new(1);
        m.channels = 1;
        m.speed = 1;
        m.bpm = 255;
        m.orders = vec![0];
        m.patterns[0] = Pattern::new(1, 1);
        let data: Vec<f32> = (0..64)
            .map(|i| (i as f32 * std::f32::consts::TAU / 64.0).sin())
            .collect();
        m.instruments[0] = Instrument {
            sample_map: [0; 96],
            samples: vec![Sample {
                data,
                volume: 64,
                loop_start: 0,
                loop_length: 64,
                loop_type: LoopType::Forward,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        m.patterns[0].set(
            0,
            0,
            1,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        let render = |master: u8| -> Vec<f32> {
            let mut e = Engine::new(m.clone(), 44100);
            e.set_master_volume(master);
            e.play_song(0, 0);
            let mut buf = vec![0.0f32; 2 * 4096];
            e.render(&mut buf);
            buf
        };
        let low = render(50);
        let high = render(200);
        assert!(low.iter().all(|x| x.abs() < LIMITER_CEILING));
        assert!(high.iter().all(|x| x.abs() <= LIMITER_CEILING + 1e-5));
        assert!(high.iter().any(|x| x.abs() > LIMITER_CEILING * 0.9));

        // The overdriven signal keeps the clean waveform shape: the limiter
        // applies a smooth gain envelope instead of clipping peaks.
        let mut min_ratio = f32::INFINITY;
        let mut max_ratio = 0.0f32;
        for i in 500..4000 {
            let l = low[i * 2].abs();
            if l > 0.05 {
                let ratio = high[i * 2].abs() / l;
                min_ratio = min_ratio.min(ratio);
                max_ratio = max_ratio.max(ratio);
            }
        }
        assert!(min_ratio > 0.0);
        assert!(
            max_ratio / min_ratio < 1.02,
            "limiter should not waveshape the waveform: ratio {min_ratio}..{max_ratio}"
        );
    }

    #[test]
    fn audio_monitor_tracks_peak_counters_and_limiter_settings() {
        let mut m = Module::new(1);
        m.channels = 1;
        m.speed = 1;
        m.bpm = 255;
        m.orders = vec![0];
        m.patterns[0] = Pattern::new(1, 1);
        let data: Vec<f32> = (0..64)
            .map(|i| (i as f32 * std::f32::consts::TAU / 64.0).sin())
            .collect();
        m.instruments[0] = Instrument {
            sample_map: [0; 96],
            samples: vec![Sample {
                data,
                volume: 64,
                loop_start: 0,
                loop_length: 64,
                loop_type: LoopType::Forward,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        m.patterns[0].set(
            0,
            0,
            1,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        let rendered = |enabled: bool, ceiling: Option<f32>| -> (Engine, Vec<f32>) {
            let mut e = Engine::new(m.clone(), 44100);
            e.set_master_volume(200);
            e.set_limiter_enabled(enabled);
            if let Some(c) = ceiling {
                e.set_limiter_ceiling(c);
            }
            e.reset_audio_counters();
            e.play_song(0, 0);
            let mut buf = vec![0.0f32; 2 * 4096];
            e.render(&mut buf);
            (e, buf)
        };

        // Default limiter: pre-limiter peak is visible, hits are counted, no
        // hard clips reach the output, and the ceiling is respected.
        let (eng, buf) = rendered(true, None);
        assert!(eng.limiter_enabled());
        assert!(
            eng.limiter_hits > 0,
            "limiter should report hits on overdrive"
        );
        assert_eq!(eng.hard_clip_frames, 0);
        assert!(
            eng.meter_peak() > 1.0,
            "pre-limiter peak should expose overdrive: {}",
            eng.meter_peak()
        );
        let out_peak = buf.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(out_peak <= LIMITER_CEILING + 1e-5, "peak {out_peak}");
        assert_eq!(eng.limiter_ceiling_preset(), 0);
        assert!((eng.limiter_ceiling_db() - (-0.2)).abs() < 0.05);

        // Bypassed limiter: output is hard-clamped and over-range frames are
        // counted as hard clips instead of limiter hits.
        let (mut bypassed, buf) = rendered(false, None);
        assert!(!bypassed.limiter_enabled());
        assert_eq!(bypassed.limiter_hits, 0);
        assert!(bypassed.hard_clip_frames > 0);
        let bypass_peak = buf.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(bypass_peak <= 1.0 + 1e-6 && bypass_peak > 0.99);

        // Ceiling presets change the limiter threshold and UI selection.
        let (mut quiet, buf) = rendered(true, Some(LIMITER_CEILING_PRESETS[3]));
        assert_eq!(quiet.limiter_ceiling_preset(), 3);
        assert!((quiet.limiter_ceiling_db() - (-6.0)).abs() < 0.05);
        let quiet_peak = buf.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(quiet_peak <= LIMITER_CEILING_PRESETS[3] + 1e-5);
        assert!(quiet.limiter_hits > 0);
        assert_eq!(quiet.hard_clip_frames, 0);

        quiet.reset_audio_counters();
        assert_eq!(quiet.limiter_hits, 0);
        assert_eq!(quiet.hard_clip_frames, 0);

        // Limiter settings survive rate reconfiguration and song restart.
        quiet.set_mix_rate(48000);
        quiet.play_song(0, 0);
        assert!(quiet.limiter_enabled());
        assert!((quiet.limiter_ceiling() - LIMITER_CEILING_PRESETS[3]).abs() < 1e-6);
        bypassed.set_mix_rate(48000);
        bypassed.play_song(0, 0);
        assert!(!bypassed.limiter_enabled());
    }

    #[test]
    fn dsp_load_tracks_render_time_against_buffer_budget() {
        let mut e = Engine::new(Module::new(1), 44100);
        assert_eq!(e.dsp_load, 0.0);
        // 10 ms of work for a 1 s buffer (44100 frames) = 1% sample; first
        // EMA step is 20% of that.
        e.note_render_time(Duration::from_millis(10), 44100);
        assert!(e.dsp_load > 0.0 && e.dsp_load < 0.01);
        for _ in 0..40 {
            e.note_render_time(Duration::from_millis(10), 44100);
        }
        let steady = e.dsp_load;
        assert!((steady - 0.01).abs() < 0.002, "steady load {steady}");
        e.note_render_time(Duration::from_secs(1), 44100);
        assert!(e.dsp_load > steady, "heavy render should raise load");
        assert!(e.dsp_load <= 9.99 + 1e-4);
        // Zero-frame reports are ignored.
        let before = e.dsp_load;
        e.note_render_time(Duration::from_secs(1), 0);
        assert_eq!(e.dsp_load, before);
    }

    #[test]
    fn audio_monitor_peak_display_is_held_and_throttled() {
        let mut e = Engine::new(dc_module(), 44100);
        assert!(e.meter_peak_db() <= -99.0);
        e.play_song(0, 0);
        let mut buf = vec![0.0f32; 2 * 4096];
        e.render(&mut buf);
        assert!(
            e.meter_peak_db() <= -99.0,
            "display should wait for the 8 Hz refresh interval"
        );
        e.render(&mut buf);
        let db = e.meter_peak_db();
        assert!(db < -10.0 && db > -20.0, "held peak dB={db}");
        // A short block between refresh ticks must leave the readout untouched.
        let mut tiny = vec![0.0f32; 2 * 128];
        e.render(&mut tiny);
        assert_eq!(e.meter_peak_db(), db);
        // After stopping, the readout refreshes and falls quickly.
        e.stop();
        let mut silence = vec![0.0f32; 2 * 5000];
        e.render(&mut silence);
        e.render(&mut silence);
        assert!(
            e.meter_peak_db() < db,
            "stopped peak should decay on the next refresh: {db} -> {}",
            e.meter_peak_db()
        );
    }

    #[test]
    fn preview_stops_playhead_when_volume_envelope_reaches_silence() {
        let mut m = Module::new(1);
        m.instruments[0] = Instrument {
            sample_map: [0; 96],
            samples: vec![Sample {
                data: vec![0.5; 4],
                volume: 64,
                loop_start: 0,
                loop_length: 4,
                loop_type: LoopType::Forward,
                bits: 16,
                ..Sample::default()
            }],
            vol_env: Envelope {
                points: vec![(0, 64), (1, 0)],
                flags: 0x01, // On, no sustain/loop
                ..Envelope::default()
            },
            ..Instrument::default()
        };
        let mut e = Engine::new(m, 8000);
        e.preview_note_on(1, 49);
        assert!(e.preview_sample_pos(1, 0).is_some());
        let mut buf = vec![0.0f32; 2 * 500];
        e.render(&mut buf);
        assert!(
            e.preview_sample_pos(1, 0).is_none(),
            "silent looped preview must stop once its envelope ends"
        );
    }

    #[test]
    fn preview_sample_pos_tracks_and_wraps_loops() {
        let mut m = Module::new(1);
        m.instruments[0] = Instrument {
            sample_map: [0; 96],
            samples: vec![Sample {
                data: vec![0.25, -0.25, 0.25, -0.25],
                volume: 64,
                loop_start: 0,
                loop_length: 4,
                loop_type: LoopType::None,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        // One-shot: position advances and disappears after the sample ends.
        let mut e = Engine::new(m.clone(), 8363);
        e.preview_sample_on(1, 0, 49);
        assert_eq!(e.preview_sample_pos(1, 0), Some(0.0));
        let mut buf = [0.0f32; 4];
        e.render(&mut buf); // 2 frames -> pos 2
        let p = e.preview_sample_pos(1, 0).expect("one-shot preview active");
        assert!((p - 2.0).abs() < 0.01, "one-shot pos was {p}");
        let mut buf = [0.0f32; 2 * 8];
        e.render(&mut buf);
        assert_eq!(e.preview_sample_pos(1, 0), None);

        // Forward loop wraps the playhead inside the loop region.
        m.instruments[0].samples[0].loop_type = LoopType::Forward;
        let mut e = Engine::new(m.clone(), 8363);
        e.preview_sample_on(1, 0, 49);
        let mut buf = vec![0.0f32; 2 * 6];
        e.render(&mut buf); // raw pos 6 -> 6 mod 4 = 2
        let p = e.preview_sample_pos(1, 0).expect("forward loop active");
        assert!((p - 2.0).abs() < 0.01, "forward loop pos was {p}");

        // Ping-pong loop bounces back inside the loop region.
        m.instruments[0].samples[0].loop_type = LoopType::PingPong;
        let mut e = Engine::new(m, 8363);
        e.preview_sample_on(1, 0, 49);
        let mut buf = vec![0.0f32; 2 * 6];
        e.render(&mut buf); // raw pos 6 -> bounce 1
        let p = e
            .preview_sample_pos(1, 0)
            .expect("ping-pong preview active");
        assert!((p - 1.0).abs() < 0.01, "ping-pong pos was {p}");
        assert_eq!(e.preview_sample_pos(2, 0), None);
    }

    #[test]
    fn volume_and_panning_effects() {
        let mut m = Module::new(2);
        m.instruments[0] = Instrument {
            name: "S".into(),
            sample_map: [0; 96],
            samples: vec![Sample {
                name: "dc".into(),
                data: vec![0.5; 10000],
                volume: 64,
                loop_start: 0,
                loop_length: 10000,
                loop_type: LoopType::Forward,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        // Row 0: note C-4, instrument 1, volume 64, set panning hard left (80 = 0x50? no 0x00 left)
        m.patterns[0].set(
            0,
            0,
            2,
            Cell {
                note: 49,
                instrument: 1,
                volume: 0x50,
                effect: FX_SET_PANNING,
                param: 0x00,
            },
        );
        // Row 1: volume slide down 0x10 (down 0? 0x10 = up 1). Use 0x02 down.
        m.patterns[0].set(
            1,
            0,
            2,
            Cell {
                instrument: 0,
                volume: 0,
                effect: FX_VOLUME_SLIDE,
                param: 0x02,
                ..Cell::default()
            },
        );
        m.speed = 3;
        m.bpm = 125;
        let mut e = Engine::new(m, 44100);
        e.play_pattern(0, 0);
        let mut buf = vec![0.0f32; 2 * 5000];
        e.render(&mut buf);
        let left: f32 = buf.iter().step_by(2).map(|x| x.abs()).fold(0.0, f32::max);
        let right: f32 = buf
            .iter()
            .skip(1)
            .step_by(2)
            .map(|x| x.abs())
            .fold(0.0, f32::max);
        assert!(left > 0.05, "left channel should have signal, got {left}");
        assert!(
            left > right * 4.0,
            "hard-left panning should suppress right: L={left} R={right}"
        );
    }

    #[test]
    fn position_jump_out_of_range_wraps_to_order_zero() {
        let mut m = Module::new(2);
        m.speed = 1;
        m.bpm = 255;
        m.patterns.push(Pattern::new(4, 2));
        m.patterns[1].resize_rows(4, 2);
        m.orders = vec![0, 1];
        // Start at order 1; B40 is beyond the order list and must wrap to 0.
        m.patterns[0].resize_rows(4, 2);
        m.patterns[1].set(
            0,
            0,
            2,
            Cell {
                effect: FX_POSITION_JUMP,
                param: 0x40,
                ..Cell::default()
            },
        );
        let mut e = Engine::new(m, 44100);
        e.stop_at_end = true;
        e.play_song(1, 0);
        e.advance_tick();
        assert!(e.playing, "out-of-range Bxx should wrap, not end the song");
        assert_eq!((e.song_pos, e.row), (0, 0));
    }

    #[test]
    fn position_jump_and_break_combine_regardless_of_channel_order() {
        let mut m = Module::new(2);
        m.speed = 1;
        m.bpm = 255;
        m.patterns[0].resize_rows(4, 2);
        m.patterns.push(Pattern::new(4, 2));
        m.orders = vec![0, 1];
        // Pattern break on the lower-numbered channel, position jump on the next.
        m.patterns[0].set(
            0,
            0,
            2,
            Cell {
                effect: FX_PATTERN_BREAK,
                param: 0x02,
                ..Cell::default()
            },
        );
        m.patterns[0].set(
            0,
            1,
            2,
            Cell {
                effect: FX_POSITION_JUMP,
                param: 0x01,
                ..Cell::default()
            },
        );
        let mut e = Engine::new(m, 44100);
        e.play_song(0, 0);
        e.advance_tick();
        assert_eq!((e.song_pos, e.row), (1, 2));
    }

    #[test]
    fn jam_mode_loops_clip_and_switches_on_queue() {
        let mut m = Module::new(2);
        m.speed = 1;
        m.bpm = 250;
        m.patterns[0].resize_rows(4, 2);
        m.patterns.push(Pattern::new(4, 2));
        m.orders = vec![0, 1];
        let mut e = Engine::new(m, 50000);
        e.play_jam(0);
        assert_eq!(e.mode, PlayMode::Jam);
        assert_eq!((e.song_pos, e.row), (0, 0));
        // Play through all 4 rows: the clip must loop on itself.
        for _ in 0..4 {
            e.advance_tick();
        }
        assert_eq!((e.song_pos, e.row), (0, 0));
        assert!(e.playing);
        // Queue clip 1 and let the current clip reach its boundary.
        e.queue_jam_order(1);
        assert_eq!(e.queued_jam_order, Some(1));
        e.advance_tick(); // row 1
        e.advance_tick(); // row 2
        e.advance_tick(); // row 3
        e.advance_tick(); // boundary -> queued clip 1
        assert_eq!((e.song_pos, e.row), (1, 0));
        assert_eq!(e.queued_jam_order, None);
        // Clip 1 loops until another clip is queued or launched.
        for _ in 0..4 {
            e.advance_tick();
        }
        assert_eq!((e.song_pos, e.row), (1, 0));
        e.play_jam(0);
        assert_eq!((e.song_pos, e.row), (0, 0));
    }

    #[test]
    fn pause_freezes_transport_and_resume_continues() {
        let m = build_demo_song();
        let mut e = Engine::new(m, 50000);
        e.play_song(0, 0);
        let mut buf = vec![0.0f32; 2 * 4096];
        e.render(&mut buf);
        assert!(buf.iter().any(|&v| v.abs() > 1e-5));
        let elapsed = e.elapsed_seconds;
        let row = e.row;
        let tick = e.tick;
        let frames_left = e.frames_left;
        let pos0: Vec<f64> = e.channels.iter().map(|c| c.pos).collect();
        let note0 = e.channel_note(0);
        assert_eq!(e.toggle_pause(), Some(true));
        assert!(e.paused);
        // Paused render is silent (no preview active) and changes no state.
        buf.fill(1.0);
        e.render(&mut buf);
        assert!(buf.iter().all(|&v| v == 0.0));
        assert_eq!(e.elapsed_seconds, elapsed);
        assert_eq!((e.row, e.tick), (row, tick));
        assert_eq!(e.frames_left, frames_left);
        for (c, p) in e.channels.iter().zip(pos0.iter()) {
            assert_eq!(c.pos, *p);
        }
        assert_eq!(e.channel_note(0), note0);
        // Resuming continues from the exact same point and produces audio again.
        assert_eq!(e.toggle_pause(), Some(false));
        assert!(!e.paused);
        buf.fill(0.0);
        e.render(&mut buf);
        assert!(buf.iter().any(|&v| v.abs() > 1e-5));
        assert!(e.elapsed_seconds > elapsed);
        assert!(e.channels.iter().zip(pos0.iter()).any(|(c, p)| c.pos != *p));
        // Stopping clears pause; toggling while stopped does nothing.
        e.toggle_pause();
        assert!(e.paused);
        e.stop();
        assert!(!e.paused);
        assert_eq!(e.toggle_pause(), None);
    }

    #[test]
    fn arranger_lanes_resolve_per_channel_in_song_and_jam() {
        let mut m = Module::new(2);
        m.speed = 1;
        m.bpm = 250;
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
        // Slate channel 1 primary empty; source pattern 1 carries a note there.
        m.patterns[1].set(
            0,
            1,
            2,
            Cell {
                note: 53,
                instrument: 1,
                ..Cell::default()
            },
        );
        m.set_lane_ref(0, 1, LaneRef::Pattern(1));
        let mut e = Engine::new(m, 50000);
        e.play_song(0, 0);
        assert_eq!(e.channel_note(0), 49);
        assert_eq!(e.channel_note(1), 53);
        // Same resolution applies to Live Jam clips.
        e.play_jam(0);
        assert_eq!(e.channel_note(0), 49);
        assert_eq!(e.channel_note(1), 53);
        // Muting a lane drops only that channel's row trigger.
        {
            let m = &mut e.module;
            m.set_lane_ref(0, 0, LaneRef::Off);
        }
        e.play_song(0, 0);
        assert_eq!(e.channel_note(0), 0);
        assert_eq!(e.channel_note(1), 53);
    }

    #[test]
    fn pattern_delay_repeats_row_without_retriggering_notes() {
        let mut m = Module::new(2);
        m.speed = 1;
        m.bpm = 255;
        m.patterns[0].resize_rows(4, 2);
        m.patterns[0].set(
            0,
            0,
            2,
            Cell {
                effect: FX_EXTENDED,
                param: 0xE2,
                ..Cell::default()
            },
        );
        let mut e = Engine::new(m, 44100);
        e.play_song(0, 0);
        let mut rows = vec![e.row];
        for _ in 0..5 {
            e.advance_tick();
            rows.push(e.row);
        }
        // Row 0 is played once plus two extra repeats (EE2), then row 1.
        assert_eq!(rows, vec![0, 0, 0, 1, 2, 3], "rows: {rows:?}");
    }

    #[test]
    fn position_jump_and_pattern_break_order() {
        let mut m = Module::new(2);
        m.speed = 1;
        m.bpm = 255;
        for _ in 0..4 {
            m.patterns.push(Pattern::new(4, 2));
        }
        m.patterns[0].resize_rows(4, 2);
        m.patterns[1].resize_rows(4, 2);
        m.patterns[2].resize_rows(4, 2);
        m.patterns[3].resize_rows(4, 2);
        m.orders = vec![0, 1, 2, 3];
        // Order 0 row 0 jumps to order 2; order 2 row 0 breaks to row 2 and
        // therefore continues at order 3 row 2.
        m.patterns[0].set(
            0,
            0,
            2,
            Cell {
                effect: FX_POSITION_JUMP,
                param: 2,
                ..Cell::default()
            },
        );
        m.patterns[2].set(
            0,
            0,
            2,
            Cell {
                effect: FX_PATTERN_BREAK,
                param: 0x02,
                ..Cell::default()
            },
        );
        let mut e = Engine::new(m, 44100);
        e.play_song(0, 0);
        e.advance_tick();
        assert_eq!(
            (e.song_pos, e.row),
            (2, 0),
            "Bxx should jump to order 2 row 0"
        );
        e.advance_tick();
        assert_eq!(
            (e.song_pos, e.row),
            (3, 2),
            "Dxx should break to row 2 of the next order"
        );
    }

    #[test]
    fn pingpong_loop_keeps_playing() {
        let mut m = Module::new(2);
        m.instruments[0] = Instrument {
            name: "loop".into(),
            sample_map: [0; 96],
            samples: vec![Sample {
                name: "sine".into(),
                data: (0..100).map(|i| ((i as f32) * 0.2).sin() * 0.5).collect(),
                volume: 64,
                loop_start: 0,
                loop_length: 100,
                loop_type: LoopType::PingPong,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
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
        let mut e = Engine::new(m, 44100);
        e.play_song(0, 0);
        let mut buf = vec![0.0f32; 2 * 44100];
        e.render(&mut buf);
        let tail_energy: f32 = buf[buf.len() - 4410..].iter().map(|x| x * x).sum();
        let peak = buf.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(
            peak > 0.05,
            "ping-pong loop should produce audio, peak={peak}"
        );
        assert!(
            tail_energy > 0.01,
            "ping-pong loop should still be sounding after one second"
        );
        assert!(buf.iter().all(|x| x.is_finite()));
    }

    #[test]
    fn pattern_loop_and_break() {
        let mut m = Module::new(2);
        m.speed = 1;
        m.bpm = 255;
        // E60 at row 0 sets loop start, E61 at row 1 loops once, D03 at row 2 breaks to row 3 next order.
        m.patterns[0].set(
            0,
            0,
            2,
            Cell {
                effect: FX_EXTENDED,
                param: 0x60,
                ..Cell::default()
            },
        );
        m.patterns[0].set(
            1,
            0,
            2,
            Cell {
                effect: FX_EXTENDED,
                param: 0x61,
                ..Cell::default()
            },
        );
        m.patterns[0].set(
            2,
            0,
            2,
            Cell {
                effect: FX_PATTERN_BREAK,
                param: 0x03,
                ..Cell::default()
            },
        );
        m.patterns.push(Pattern::new(64, 2));
        m.orders = vec![0, 1];
        let mut e = Engine::new(m, 44100);
        e.stop_at_end = true;
        e.play_song(0, 0);
        let mut visited = vec![(e.song_pos, e.row)];
        for _ in 0..8 {
            e.advance_tick();
            visited.push((e.song_pos, e.row));
        }
        // Row 0, 1 (loop back), 0, 1, 2 (break to next order row 3), 3, 4, 5.
        assert_eq!(
            &visited[..7],
            &[(0, 0), (0, 1), (0, 0), (0, 1), (0, 2), (1, 3), (1, 4)],
            "visited: {visited:?}"
        );
    }
    #[test]
    fn swing_stretches_even_rows_and_shortens_odd_rows() {
        let mut m = Module::new(2);
        m.speed = 1;
        m.bpm = 125;
        let mut e = Engine::new(m, 44100);
        e.play_pattern(0, 0);
        let straight = e.tick_duration_frames();
        e.set_swing(66);
        e.row = 0;
        let even = e.tick_duration_frames();
        e.row = 1;
        let odd = e.tick_duration_frames();
        assert!(even > straight);
        assert!(odd < straight);
        assert!(((even + odd) * 0.5 - straight).abs() < 0.001);
        e.set_swing(20);
        e.row = 0;
        assert!(e.tick_duration_frames() < straight);
        e.row = 1;
        assert!(e.tick_duration_frames() > straight);
        e.set_swing(10);
        assert_eq!(e.swing, 20);
        e.set_swing(200);
        assert_eq!(e.swing, 80);
        e.set_swing(50);
        assert!((e.tick_duration_frames() - straight).abs() < 0.001);
    }
}
