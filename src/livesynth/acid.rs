//! ACID-1: an original monophonic acid bass voice (saw/square, resonant ladder filter, accent and slide).
//!
//! Signal path: band-limited saw/square oscillator (PolyBLEP) into a
//! zero-delay-feedback 4-pole ladder low-pass with a saturating input stage
//! (stable up to self-oscillation), a soft-clipping DIST stage, a DC blocker
//! and the VCA. A filter envelope (MEG) with DECAY sweeps the cutoff; ACCENT
//! raises the level, forces the short decay and feeds the envelope through an
//! "accent cap" smoother so consecutive accents build up. SLIDE glides the
//! pitch to the next note in constant time without retriggering anything.
//!
//! Everything here is allocation-free and `Copy`, so a voice can live in the
//! engine's fixed per-channel arrays and run inside the realtime mixer.

use std::f32::consts::PI;

/// Constant slide time constant (seconds). About four time constants
/// (~60 ms) cover 98% of the interval, like the RC glide of the original.
const GLIDE_TAU: f32 = 0.016;
/// VCA attack / release time constants (seconds); short but click-free.
const ATTACK_TAU: f32 = 0.0012;
const RELEASE_TAU: f32 = 0.004;
/// Slow VCA sag while a gate is held (long notes and slides).
const SUSTAIN_TAU: f32 = 3.0;
/// Fixed filter-envelope decay of accented notes (seconds).
const ACCENT_DECAY: f32 = 0.2;
/// Accent cap: fast charge, slower discharge, so accents stack.
const ACC_CHARGE_TAU: f32 = 0.030;
const ACC_DISCHARGE_TAU: f32 = 0.150;
/// Control smoothing (cutoff / resonance / depth changes) to avoid zipper noise.
const CONTROL_TAU: f32 = 0.004;
/// Output scaling so a normal note peaks around -6 dBFS before the mixer.
const OUT_GAIN: f32 = 0.5;
/// Highest filter cutoff relative to the sample rate (keeps the ladder sane).
const MAX_CUTOFF_RATIO: f32 = 0.42;
/// Feedback at RESONANCE 100%: right at the edge of self-oscillation.
const MAX_FEEDBACK: f32 = 3.95;

/// Oscillator waveform.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcidWave {
    Saw,
    Square,
}

impl AcidWave {
    pub fn label(self) -> &'static str {
        match self {
            AcidWave::Saw => "SAW",
            AcidWave::Square => "SQUARE",
        }
    }
}

/// One editable ACID-1 control.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum AcidParam {
    Wave,
    Tune,
    Cutoff,
    Resonance,
    EnvMod,
    Decay,
    Accent,
    Drive,
    Gate,
}

impl AcidParam {
    /// Knob order on the Acid Lab panel.
    pub const ALL: [AcidParam; 9] = [
        AcidParam::Cutoff,
        AcidParam::Resonance,
        AcidParam::EnvMod,
        AcidParam::Decay,
        AcidParam::Accent,
        AcidParam::Drive,
        AcidParam::Tune,
        AcidParam::Gate,
        AcidParam::Wave,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AcidParam::Wave => "WAVE",
            AcidParam::Tune => "TUNE",
            AcidParam::Cutoff => "CUTOFF",
            AcidParam::Resonance => "RESO",
            AcidParam::EnvMod => "ENV MOD",
            AcidParam::Decay => "DECAY",
            AcidParam::Accent => "ACCENT",
            AcidParam::Drive => "DIST",
            AcidParam::Gate => "GATE",
        }
    }

    /// Pattern automation: the `Sxy` selector nibble for this control, if
    /// any (`Oxx`, `Qxx` and `Nxx` cover cutoff, resonance and env mod).
    pub fn sxy_selector(self) -> Option<u8> {
        Some(match self {
            AcidParam::Decay => 1,
            AcidParam::Accent => 2,
            AcidParam::Drive => 3,
            AcidParam::Gate => 4,
            AcidParam::Wave => 5,
            AcidParam::Tune => 6,
            _ => return None,
        })
    }

    pub fn from_sxy_selector(sel: u8) -> Option<AcidParam> {
        AcidParam::ALL
            .into_iter()
            .find(|p| p.sxy_selector() == Some(sel))
    }
}

/// Stored ACID-1 patch. Every control is a byte (0..=255) so patches
/// serialize trivially and map onto pattern effect parameters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcidParams {
    pub wave: AcidWave,
    /// 128 = in tune; 0..=255 spans -12..+12 semitones.
    pub tune: u8,
    pub cutoff: u8,
    pub resonance: u8,
    pub env_mod: u8,
    pub decay: u8,
    pub accent: u8,
    pub drive: u8,
    /// Gate length as a fraction of one pattern row; 255 = HOLD (until the
    /// next note or a note-off).
    pub gate: u8,
}

impl Default for AcidParams {
    fn default() -> Self {
        AcidPreset::Classic.params()
    }
}

/// Serialized size of [`AcidParams`].
pub const ACID_PARAMS_LEN: usize = 9;

impl AcidParams {
    pub fn get(&self, p: AcidParam) -> u8 {
        match p {
            AcidParam::Wave => match self.wave {
                AcidWave::Saw => 0,
                AcidWave::Square => 255,
            },
            AcidParam::Tune => self.tune,
            AcidParam::Cutoff => self.cutoff,
            AcidParam::Resonance => self.resonance,
            AcidParam::EnvMod => self.env_mod,
            AcidParam::Decay => self.decay,
            AcidParam::Accent => self.accent,
            AcidParam::Drive => self.drive,
            AcidParam::Gate => self.gate,
        }
    }

    pub fn set(&mut self, p: AcidParam, v: u8) {
        match p {
            AcidParam::Wave => {
                self.wave = if v >= 128 {
                    AcidWave::Square
                } else {
                    AcidWave::Saw
                }
            }
            AcidParam::Tune => self.tune = v,
            AcidParam::Cutoff => self.cutoff = v,
            AcidParam::Resonance => self.resonance = v,
            AcidParam::EnvMod => self.env_mod = v,
            AcidParam::Decay => self.decay = v,
            AcidParam::Accent => self.accent = v,
            AcidParam::Drive => self.drive = v,
            AcidParam::Gate => self.gate = v,
        }
    }

    /// Human-readable value for the knob readouts.
    pub fn display(&self, p: AcidParam) -> String {
        let v = self.get(p);
        let pct = |v: u8| format!("{:3}%", (v as u32 * 100 + 127) / 255);
        match p {
            AcidParam::Wave => self.wave.label().to_string(),
            AcidParam::Tune => format!("{:+.1}", tune_semitones(v)),
            AcidParam::Cutoff => {
                let hz = 2f32.powf(base_cutoff_log2(v));
                if hz >= 1000.0 {
                    format!("{:.1}k", hz / 1000.0)
                } else {
                    format!("{:.0}Hz", hz)
                }
            }
            AcidParam::Decay => format!("{:.0}ms", decay_seconds(v) * 1000.0),
            AcidParam::Gate => {
                if v == 255 {
                    "HOLD".to_string()
                } else {
                    pct(v)
                }
            }
            _ => pct(v),
        }
    }

    pub fn to_bytes(&self) -> [u8; ACID_PARAMS_LEN] {
        [
            match self.wave {
                AcidWave::Saw => 0,
                AcidWave::Square => 1,
            },
            self.tune,
            self.cutoff,
            self.resonance,
            self.env_mod,
            self.decay,
            self.accent,
            self.drive,
            self.gate,
        ]
    }

    pub fn from_bytes(d: &[u8]) -> Option<Self> {
        if d.len() < ACID_PARAMS_LEN {
            return None;
        }
        Some(AcidParams {
            wave: if d[0] == 0 {
                AcidWave::Saw
            } else {
                AcidWave::Square
            },
            tune: d[1],
            cutoff: d[2],
            resonance: d[3],
            env_mod: d[4],
            decay: d[5],
            accent: d[6],
            drive: d[7],
            gate: d[8],
        })
    }

    /// Gate length in rows, or `None` for HOLD.
    pub fn gate_rows(&self) -> Option<f32> {
        if self.gate == 255 {
            None
        } else {
            Some(0.08 + self.gate as f32 / 254.0 * 0.92)
        }
    }
}

/// Built-in sound presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcidPreset {
    Classic,
    Rubber,
    Scream,
    Dub,
}

impl AcidPreset {
    pub const ALL: [AcidPreset; 4] = [
        AcidPreset::Classic,
        AcidPreset::Rubber,
        AcidPreset::Scream,
        AcidPreset::Dub,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AcidPreset::Classic => "SQUELCH",
            AcidPreset::Rubber => "RUBBER",
            AcidPreset::Scream => "SCREAM",
            AcidPreset::Dub => "DUBBY",
        }
    }

    pub fn description(self) -> &'static str {
        match self {
            AcidPreset::Classic => "classic squelch",
            AcidPreset::Rubber => "deep rubber bass",
            AcidPreset::Scream => "screaming lead",
            AcidPreset::Dub => "dubby square",
        }
    }

    pub fn params(self) -> AcidParams {
        let p = |wave, cutoff, resonance, env_mod, decay, accent, drive, gate| AcidParams {
            wave,
            tune: 128,
            cutoff,
            resonance,
            env_mod,
            decay,
            accent,
            drive,
            gate,
        };
        match self {
            AcidPreset::Classic => p(AcidWave::Saw, 0x48, 0xD8, 0xA8, 0x58, 0xC0, 0x50, 0x88),
            AcidPreset::Rubber => p(AcidWave::Saw, 0x2C, 0x78, 0x68, 0xA0, 0x90, 0x30, 0xB8),
            AcidPreset::Scream => p(AcidWave::Saw, 0x78, 0xF2, 0xD0, 0x48, 0xF0, 0xC8, 0x80),
            AcidPreset::Dub => p(AcidWave::Square, 0x34, 0xA8, 0x58, 0xD0, 0x70, 0x38, 0xD8),
        }
    }
}

/// Semitone offset of a TUNE byte (-12..+12).
pub fn tune_semitones(v: u8) -> f32 {
    (v as f32 - 128.0) / 128.0 * 12.0
}

/// Base cutoff (log2 Hz) of a CUTOFF byte: about 50 Hz .. 9.6 kHz.
pub fn base_cutoff_log2(v: u8) -> f32 {
    5.65 + v as f32 / 255.0 * 7.6
}

/// Filter-envelope decay time (seconds) of a DECAY byte: 200 ms .. 2.5 s.
pub fn decay_seconds(v: u8) -> f32 {
    0.2 * 12.5f32.powf(v as f32 / 255.0)
}

#[inline]
fn coef(tau: f32, rate: f32) -> f32 {
    1.0 - (-1.0 / (tau * rate).max(1e-6)).exp()
}

/// Cheap, smooth tanh approximation (exact limit of +-1, monotonic).
#[inline]
fn soft_clip(x: f32) -> f32 {
    let x = x.clamp(-3.0, 3.0);
    let x2 = x * x;
    x * (27.0 + x2) / (27.0 + 9.0 * x2)
}

#[inline]
fn poly_blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let x = t / dt;
        x + x - x * x - 1.0
    } else if t > 1.0 - dt {
        let x = (t - 1.0) / dt;
        x * x + x + x + 1.0
    } else {
        0.0
    }
}

/// Runtime state of one ACID-1 voice.
#[derive(Clone, Copy, Debug)]
pub struct AcidVoice {
    /// Controls currently in effect (instrument patch plus pattern automation).
    params: AcidParams,
    /// Instrument patch last synced, to detect knob moves field by field.
    seen: AcidParams,
    rate: f32,
    inv_rate: f32,
    active: bool,
    gate: bool,
    gate_left: u32,
    attacking: bool,
    phase: f32,
    inc: f32,
    /// Current and target pitch (log2 Hz, before TUNE).
    pitch: f32,
    target: f32,
    gliding: bool,
    amp: f32,
    meg: f32,
    meg_coef: f32,
    accent_note: bool,
    acc_cap: f32,
    acc_level: f32,
    ladder: [f32; 4],
    dc_x: f32,
    dc_y: f32,
    // Smoothed control values.
    cut_sm: f32,
    k_sm: f32,
    env_sm: f32,
    // Precomputed coefficients.
    glide_c: f32,
    attack_c: f32,
    release_c: f32,
    sustain_c: f32,
    acc_charge_c: f32,
    acc_discharge_c: f32,
    control_c: f32,
    dc_r: f32,
}

/// Peak of the accent cap during the last render call (test probe).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct AcidProbe {
    pub meg: f32,
    pub acc_cap: f32,
    pub cutoff_hz: f32,
    pub amp: f32,
}

impl AcidVoice {
    pub fn new(params: AcidParams, rate: u32) -> Self {
        let mut v = AcidVoice {
            params,
            seen: params,
            rate: 44100.0,
            inv_rate: 1.0 / 44100.0,
            active: false,
            gate: false,
            gate_left: 0,
            attacking: false,
            phase: 0.0,
            inc: 0.0,
            pitch: 7.0,
            target: 7.0,
            gliding: false,
            amp: 0.0,
            meg: 0.0,
            meg_coef: 0.0,
            accent_note: false,
            acc_cap: 0.0,
            acc_level: 0.0,
            ladder: [0.0; 4],
            dc_x: 0.0,
            dc_y: 0.0,
            cut_sm: 0.0,
            k_sm: 0.0,
            env_sm: 0.0,
            glide_c: 0.0,
            attack_c: 0.0,
            release_c: 0.0,
            sustain_c: 0.0,
            acc_charge_c: 0.0,
            acc_discharge_c: 0.0,
            control_c: 0.0,
            dc_r: 0.0,
        };
        v.set_rate(rate);
        v.snap_controls();
        v
    }

    pub fn set_rate(&mut self, rate: u32) {
        let r = rate.max(8000) as f32;
        self.rate = r;
        self.inv_rate = 1.0 / r;
        self.glide_c = coef(GLIDE_TAU, r);
        self.attack_c = coef(ATTACK_TAU, r);
        self.release_c = 1.0 - coef(RELEASE_TAU, r);
        self.sustain_c = 1.0 - coef(SUSTAIN_TAU, r);
        self.acc_charge_c = coef(ACC_CHARGE_TAU, r);
        self.acc_discharge_c = coef(ACC_DISCHARGE_TAU, r);
        self.control_c = coef(CONTROL_TAU, r);
        self.dc_r = 1.0 - 2.0 * PI * 8.0 / r;
        self.update_meg_coef();
        self.refresh_inc();
    }

    pub fn params(&self) -> &AcidParams {
        &self.params
    }

    pub fn is_active(&self) -> bool {
        self.active
    }

    pub fn gate_open(&self) -> bool {
        self.gate
    }

    /// Current (gliding) frequency in Hz, including TUNE.
    pub fn frequency(&self) -> f32 {
        (self.pitch + tune_semitones(self.params.tune) / 12.0).exp2()
    }

    pub fn probe(&self) -> AcidProbe {
        AcidProbe {
            meg: self.meg,
            acc_cap: self.acc_cap,
            cutoff_hz: self.cutoff_log2().exp2(),
            amp: self.amp,
        }
    }

    /// Replace every control (new instrument on this channel).
    pub fn load_patch(&mut self, patch: AcidParams) {
        self.params = patch;
        self.seen = patch;
        self.update_meg_coef();
        self.refresh_inc();
    }

    /// Follow knob moves on the instrument: only the fields that changed
    /// since the last sync are copied, so pattern automation of other
    /// controls survives.
    pub fn sync_patch(&mut self, patch: &AcidParams) {
        if *patch == self.seen {
            return;
        }
        for p in AcidParam::ALL {
            let v = patch.get(p);
            if v != self.seen.get(p) {
                self.params.set(p, v);
            }
        }
        self.seen = *patch;
        self.update_meg_coef();
        self.refresh_inc();
    }

    /// Set one control directly (pattern automation).
    pub fn set_param(&mut self, p: AcidParam, v: u8) {
        self.params.set(p, v);
        self.update_meg_coef();
        self.refresh_inc();
    }

    fn update_meg_coef(&mut self) {
        let secs = if self.accent_note {
            ACCENT_DECAY
        } else {
            decay_seconds(self.params.decay)
        };
        // "Decay time" = time to fall to ~5% (three time constants).
        self.meg_coef = 1.0 - coef(secs / 3.0, self.rate);
    }

    fn refresh_inc(&mut self) {
        let hz = (self.pitch + tune_semitones(self.params.tune) / 12.0).exp2();
        self.inc = (hz * self.inv_rate).min(0.45);
    }

    fn base_cut_target(&self) -> f32 {
        // ENV MOD also lowers the resting cutoff a little, like the original.
        base_cutoff_log2(self.params.cutoff) - self.params.env_mod as f32 / 255.0 * 0.9
    }

    fn k_target(&self) -> f32 {
        let r = self.params.resonance as f32 / 255.0;
        // Ease in so the upper half of the knob carries the squelch.
        MAX_FEEDBACK * (r * (0.35 + 0.65 * r))
    }

    fn env_target(&self) -> f32 {
        self.params.env_mod as f32 / 255.0 * 4.6
    }

    fn snap_controls(&mut self) {
        self.cut_sm = self.base_cut_target();
        self.k_sm = self.k_target();
        self.env_sm = self.env_target();
    }

    fn cutoff_log2(&self) -> f32 {
        let res = self.params.resonance as f32 / 255.0;
        let acc = self.params.accent as f32 / 255.0;
        self.cut_sm + self.env_sm * self.meg + acc * (1.8 + 1.8 * res) * self.acc_cap
    }

    /// Start (or slide into) a note. `gate_frames` is the number of output
    /// frames the gate stays open; `u32::MAX` holds it until `note_off`.
    pub fn note_on(&mut self, hz: f32, accent: bool, slide: bool, gate_frames: u32) {
        let log_hz = hz.max(1.0).log2();
        if slide && self.active && self.gate {
            // Legato: glide the pitch, keep both envelopes running.
            self.target = log_hz;
            self.gliding = true;
            self.accent_note = accent;
            self.gate_left = gate_frames;
            self.update_meg_coef();
            return;
        }
        if slide && self.active {
            // Sliding out of a released note: glide, but re-open the gate.
            self.target = log_hz;
            self.gliding = true;
        } else {
            if !self.active {
                self.snap_controls();
                self.phase = 0.0;
            }
            self.pitch = log_hz;
            self.target = log_hz;
            self.gliding = false;
        }
        self.active = true;
        self.gate = true;
        self.gate_left = gate_frames;
        self.attacking = true;
        self.meg = 1.0;
        self.accent_note = accent;
        self.update_meg_coef();
        self.refresh_inc();
    }

    /// Close the gate (note-off / key-off); the VCA releases quickly.
    pub fn note_off(&mut self) {
        self.gate = false;
    }

    /// The note has fully released: clear the audio path but let the
    /// envelopes keep their charge (see [`AcidVoice::idle`]).
    fn finish(&mut self) {
        self.active = false;
        self.gate = false;
        self.amp = 0.0;
        self.acc_level = 0.0;
        self.ladder = [0.0; 4];
        self.dc_x = 0.0;
        self.dc_y = 0.0;
        self.gliding = false;
    }

    /// Advance a silent voice by `frames` (the engine calls this per tick
    /// instead of rendering inactive channels): envelopes discharge.
    pub fn idle(&mut self, frames: u32) {
        if self.active || frames == 0 {
            return;
        }
        let n = frames as f32;
        self.meg *= self.meg_coef.powf(n);
        self.acc_cap *= (1.0 - self.acc_discharge_c).powf(n);
        if self.meg < 1e-9 {
            self.meg = 0.0;
        }
        if self.acc_cap < 1e-9 {
            self.acc_cap = 0.0;
        }
    }

    /// Hard stop: silence immediately and clear all state.
    pub fn kill(&mut self) {
        self.active = false;
        self.gate = false;
        self.amp = 0.0;
        self.meg = 0.0;
        self.acc_cap = 0.0;
        self.acc_level = 0.0;
        self.ladder = [0.0; 4];
        self.dc_x = 0.0;
        self.dc_y = 0.0;
        self.gliding = false;
    }

    /// Follow the channel's pitch (tracker effects like vibrato, arpeggio
    /// and portamento keep working on synth channels).
    pub fn set_frequency(&mut self, hz: f32) {
        let log_hz = hz.max(1.0).log2();
        if (log_hz - self.target).abs() < 1e-6 {
            return;
        }
        self.target = log_hz;
        if !self.gliding {
            self.pitch = log_hz;
            self.refresh_inc();
        }
    }

    /// Render one mono sample.
    #[inline]
    pub fn render(&mut self) -> f32 {
        if !self.active {
            // Silent, but the filter envelope and accent cap keep
            // discharging so the accent sweep reflects real time.
            self.idle(1);
            return 0.0;
        }
        // ---- Gate -------------------------------------------------------
        if self.gate && self.gate_left != u32::MAX {
            if self.gate_left == 0 {
                self.gate = false;
            } else {
                self.gate_left -= 1;
            }
        }
        // ---- VCA envelope ---------------------------------------------------
        if self.gate {
            if self.attacking {
                self.amp += (1.0 - self.amp) * self.attack_c;
                if self.amp > 0.995 {
                    self.attacking = false;
                }
            } else {
                self.amp *= self.sustain_c;
            }
        } else {
            self.amp *= self.release_c;
            if self.amp < 1e-4 {
                self.finish();
                return 0.0;
            }
        }
        // ---- Pitch / oscillator --------------------------------------------
        if self.gliding {
            self.pitch += (self.target - self.pitch) * self.glide_c;
            if (self.target - self.pitch).abs() < 1e-5 {
                self.pitch = self.target;
                self.gliding = false;
            }
            self.refresh_inc();
        }
        let dt = self.inc;
        self.phase += dt;
        if self.phase >= 1.0 {
            self.phase -= 1.0;
        }
        let osc = match self.params.wave {
            AcidWave::Saw => 1.0 - 2.0 * self.phase + poly_blep(self.phase, dt),
            AcidWave::Square => {
                let mut p2 = self.phase + 0.5;
                if p2 >= 1.0 {
                    p2 -= 1.0;
                }
                let sq = if self.phase < 0.5 { 1.0 } else { -1.0 };
                (sq + poly_blep(self.phase, dt) - poly_blep(p2, dt)) * 0.8
            }
        };
        // ---- Envelopes ----------------------------------------------------
        self.meg *= self.meg_coef;
        if self.meg < 1e-9 {
            self.meg = 0.0;
        }
        let acc_in = if self.accent_note { self.meg } else { 0.0 };
        let c = if acc_in > self.acc_cap {
            self.acc_charge_c
        } else {
            self.acc_discharge_c
        };
        self.acc_cap += (acc_in - self.acc_cap) * c;
        if self.acc_cap < 1e-9 {
            self.acc_cap = 0.0;
        }
        let acc_target = if self.accent_note { 1.0 } else { 0.0 };
        self.acc_level += (acc_target - self.acc_level) * self.attack_c;
        // ---- Control smoothing ------------------------------------------------
        let cc = self.control_c;
        self.cut_sm += (self.base_cut_target() - self.cut_sm) * cc;
        self.k_sm += (self.k_target() - self.k_sm) * cc;
        self.env_sm += (self.env_target() - self.env_sm) * cc;
        // ---- Ladder filter (ZDF, saturating input) ----------------------------
        let fc = self
            .cutoff_log2()
            .exp2()
            .clamp(20.0, self.rate * MAX_CUTOFF_RATIO);
        let g = (PI * fc * self.inv_rate).tan();
        let big_g = g / (1.0 + g);
        let b = 1.0 - big_g;
        let s = &mut self.ladder;
        let g2 = big_g * big_g;
        let sum = b * (g2 * big_g * s[0] + g2 * s[1] + big_g * s[2] + s[3]);
        let k = self.k_sm;
        let u = soft_clip((osc * 0.9 - k * sum) / (1.0 + k * g2 * g2));
        let mut x = u;
        for st in s.iter_mut() {
            let v = (x - *st) * big_g;
            let y = v + *st;
            *st = y + v;
            x = y;
        }
        // Passband compensation: keep most of the bass at high resonance but
        // let it thin out a little, as the original does.
        let filtered = x * (1.0 + 0.55 * k);
        // ---- DIST + DC blocker + VCA ----------------------------------------
        let drive = self.params.drive as f32 / 255.0;
        let pre = 1.0 + drive * 6.0;
        let shaped = soft_clip(filtered * pre) / pre.sqrt();
        let dc = shaped - self.dc_x + self.dc_r * self.dc_y;
        self.dc_x = shaped;
        self.dc_y = dc;
        let accent_gain = 1.0 + self.params.accent as f32 / 255.0 * 0.9 * self.acc_level;
        dc * self.amp * accent_gain * OUT_GAIN
    }
}

#[cfg(test)]
pub(crate) mod tests_support {
    /// Frequency from interpolated positive-going zero crossings.
    pub fn measure_hz(x: &[f32], rate: f32) -> f32 {
        let mut crossings = Vec::new();
        for i in 1..x.len() {
            if x[i - 1] < 0.0 && x[i] >= 0.0 {
                let t = (i - 1) as f32 + x[i - 1] / (x[i - 1] - x[i]);
                crossings.push(t);
            }
        }
        let n = crossings.len();
        assert!(n > 2, "no oscillation");
        (n - 1) as f32 / (crossings[n - 1] - crossings[0]) * rate
    }
}

#[cfg(test)]
mod tests {
    use super::tests_support::measure_hz;
    use super::*;

    const RATE: u32 = 44100;

    fn render(v: &mut AcidVoice, n: usize) -> Vec<f32> {
        (0..n).map(|_| v.render()).collect()
    }

    fn rms(x: &[f32]) -> f32 {
        (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
    }

    fn open_params() -> AcidParams {
        AcidParams {
            cutoff: 255,
            resonance: 0,
            env_mod: 0,
            drive: 0,
            ..AcidPreset::Classic.params()
        }
    }

    #[test]
    fn pitch_is_accurate_within_a_few_cents() {
        for (hz, wave) in [
            (55.0f32, AcidWave::Saw),
            (110.0, AcidWave::Square),
            (261.6256, AcidWave::Saw),
            (880.0, AcidWave::Saw),
        ] {
            let mut v = AcidVoice::new(
                AcidParams {
                    wave,
                    ..open_params()
                },
                RATE,
            );
            v.note_on(hz, false, false, u32::MAX);
            let out = render(&mut v, RATE as usize * 2);
            let measured = measure_hz(&out[4410..], RATE as f32);
            let cents = 1200.0 * (measured / hz).log2();
            assert!(
                cents.abs() < 3.0,
                "{hz} Hz measured {measured} ({cents} cents)"
            );
        }
        // TUNE shifts by semitones.
        let mut v = AcidVoice::new(
            AcidParams {
                tune: 128 + 64, // +6 semitones
                ..open_params()
            },
            RATE,
        );
        v.note_on(110.0, false, false, u32::MAX);
        let out = render(&mut v, RATE as usize);
        let measured = measure_hz(&out[4410..], RATE as f32);
        let expect = 110.0 * 2f32.powf(0.5);
        assert!((1200.0 * (measured / expect).log2()).abs() < 3.0);
    }

    #[test]
    fn filter_is_stable_at_max_resonance_without_nan_or_denormals() {
        for wave in [AcidWave::Saw, AcidWave::Square] {
            for cutoff in [0u8, 40, 128, 200, 255] {
                let p = AcidParams {
                    wave,
                    cutoff,
                    resonance: 255,
                    env_mod: 255,
                    accent: 255,
                    drive: 255,
                    decay: 255,
                    ..AcidParams::default()
                };
                let mut v = AcidVoice::new(p, RATE);
                for k in 0..40 {
                    let hz = 30.0 + k as f32 * 37.0;
                    v.note_on(hz, k % 2 == 0, k % 3 == 0, 3000);
                    let out = render(&mut v, 5000);
                    for &s in &out {
                        assert!(s.is_finite(), "NaN/inf at cutoff {cutoff}");
                        assert!(s.abs() < 4.0, "blow-up {s} at cutoff {cutoff}");
                        assert!(s == 0.0 || s.is_normal(), "denormal output");
                    }
                    for st in v.ladder {
                        assert!(st == 0.0 || st.is_normal(), "denormal state");
                    }
                }
                // After release the voice ends and returns clean silence.
                v.note_off();
                let tail = render(&mut v, RATE as usize / 4);
                assert!(!v.is_active());
                assert_eq!(*tail.last().unwrap(), 0.0);
                assert!(v.ladder.iter().all(|s| *s == 0.0));
            }
        }
        // Self-oscillation-edge feedback still produces a bounded signal at
        // a very low cutoff with an extreme sample rate change.
        let mut v = AcidVoice::new(
            AcidParams {
                resonance: 255,
                ..AcidParams::default()
            },
            8000,
        );
        v.note_on(40.0, true, false, u32::MAX);
        assert!(render(&mut v, 80_000)
            .iter()
            .all(|s| s.is_finite() && s.abs() < 4.0));
    }

    #[test]
    fn slide_glides_in_constant_time_without_retriggering_envelopes() {
        let mut v = AcidVoice::new(AcidParams::default(), RATE);
        v.note_on(110.0, false, false, u32::MAX);
        render(&mut v, 4410);
        let meg_before = v.probe().meg;
        let amp_before = v.probe().amp;
        v.note_on(220.0, false, true, u32::MAX);
        // Not retriggered: envelopes continue from where they were.
        let _ = v.render();
        assert!(v.probe().meg <= meg_before, "filter env must not retrigger");
        assert!(
            v.probe().amp <= amp_before + 1e-3,
            "amp env must not retrigger"
        );
        // Glide: halfway-ish after ~14 ms, settled by ~60-80 ms.
        render(&mut v, (0.014 * RATE as f32) as usize);
        let mid = v.frequency();
        assert!(mid > 120.0 && mid < 210.0, "mid-glide {mid}");
        render(&mut v, (0.07 * RATE as f32) as usize);
        let end = v.frequency();
        let cents = 1200.0 * (end / 220.0).log2();
        assert!(cents.abs() < 10.0, "after glide {end} ({cents} cents)");
        // Same glide time for a bigger interval (constant time, not rate).
        let mut w = AcidVoice::new(AcidParams::default(), RATE);
        w.note_on(55.0, false, false, u32::MAX);
        render(&mut w, 100);
        w.note_on(440.0, false, true, u32::MAX);
        render(&mut w, (0.1 * RATE as f32) as usize);
        let cents = 1200.0 * (w.frequency() / 440.0).log2();
        assert!(cents.abs() < 15.0, "three-octave glide {cents} cents off");
        // A normal (non-slide) note retriggers the filter envelope.
        v.note_on(110.0, false, false, u32::MAX);
        let _ = v.render();
        assert!(v.probe().meg > 0.99);
    }

    #[test]
    fn accent_raises_level_and_filter_and_consecutive_accents_build_up() {
        let p = AcidPreset::Classic.params();
        let step = (0.12 * RATE as f32) as usize;
        let gate = step as u32 / 2;
        let run = |accent: bool, notes: usize| {
            let mut v = AcidVoice::new(p, RATE);
            let mut peaks_cap = Vec::new();
            let mut peaks_cut = Vec::new();
            let mut out = Vec::new();
            for _ in 0..notes {
                v.note_on(65.4, accent, false, gate);
                let mut cap: f32 = 0.0;
                let mut cut: f32 = 0.0;
                for i in 0..step {
                    out.push(v.render());
                    cap = cap.max(v.probe().acc_cap);
                    // Cutoff 40 ms into the note, where the accent bump sits.
                    if i == (0.04 * RATE as f32) as usize {
                        cut = v.probe().cutoff_hz;
                    }
                }
                peaks_cap.push(cap);
                peaks_cut.push(cut);
            }
            (out, peaks_cap, peaks_cut)
        };
        let (plain, plain_cap, plain_cut) = run(false, 4);
        let (acc, acc_cap, acc_cut) = run(true, 4);
        assert!(plain_cap.iter().all(|c| *c == 0.0));
        assert!(
            rms(&acc[..step]) > rms(&plain[..step]) * 1.3,
            "accent level {} vs {}",
            rms(&acc[..step]),
            rms(&plain[..step])
        );
        assert!(
            acc_cut[0] > plain_cut[0] * 1.3,
            "accent opens the filter: {acc_cut:?} vs {plain_cut:?}"
        );
        // Accent sweep: each consecutive accent climbs higher.
        assert!(acc_cap[1] > acc_cap[0] * 1.15, "{acc_cap:?}");
        assert!(acc_cap[3] > acc_cap[1], "{acc_cap:?}");
        assert!(acc_cut[3] > acc_cut[0], "{acc_cut:?}");
    }

    #[test]
    fn gate_closes_after_its_frames_and_the_voice_ends() {
        let mut v = AcidVoice::new(AcidParams::default(), RATE);
        v.note_on(110.0, false, false, 1000);
        render(&mut v, 999);
        assert!(v.gate_open());
        render(&mut v, 4);
        assert!(!v.gate_open());
        render(&mut v, RATE as usize / 10);
        assert!(!v.is_active(), "release finishes within 100 ms");
        // HOLD keeps the gate open until note_off.
        v.note_on(110.0, false, false, u32::MAX);
        render(&mut v, RATE as usize);
        assert!(v.gate_open() && v.is_active());
        v.note_off();
        render(&mut v, RATE as usize / 10);
        assert!(!v.is_active());
    }

    #[test]
    fn knob_sync_keeps_automation_on_untouched_controls() {
        let patch = AcidParams::default();
        let mut v = AcidVoice::new(patch, RATE);
        v.set_param(AcidParam::Cutoff, 10);
        let mut moved = patch;
        moved.resonance = 3;
        v.sync_patch(&moved);
        assert_eq!(
            v.params().cutoff,
            10,
            "automation survives other knob moves"
        );
        assert_eq!(v.params().resonance, 3);
        moved.cutoff = 200;
        v.sync_patch(&moved);
        assert_eq!(v.params().cutoff, 200, "moving the knob itself wins");
    }

    #[test]
    fn params_roundtrip_bytes_and_display() {
        for p in AcidPreset::ALL {
            let params = p.params();
            assert_eq!(AcidParams::from_bytes(&params.to_bytes()), Some(params));
        }
        assert!(AcidParams::from_bytes(&[1, 2]).is_none());
        let p = AcidParams {
            gate: 255,
            tune: 128,
            ..AcidParams::default()
        };
        assert_eq!(p.display(AcidParam::Gate), "HOLD");
        assert_eq!(p.display(AcidParam::Tune), "+0.0");
        assert_eq!(p.gate_rows(), None);
        assert_eq!(AcidParam::from_sxy_selector(3), Some(AcidParam::Drive));
        assert!(decay_seconds(0) > 0.19 && decay_seconds(255) < 2.6);
    }
}
