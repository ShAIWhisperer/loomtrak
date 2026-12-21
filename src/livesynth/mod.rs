//! Live synth instruments: instruments that run a synthesizer voice inside
//! the realtime mixer instead of playing a sample.
//!
//! An [`Instrument`] with `synth: Some(SynthPatch)` is played by a
//! per-channel [`SynthVoice`] (monophonic). The engine feeds the voice the
//! channel's pitch every tick, so tracker pitch effects keep working, and
//! mixes its output through the normal channel volume, panning, mixer
//! faders, mute/solo, visualizer taps, master FX rack and limiter.
//!
//! New engines plug in by adding a [`SynthPatch`] variant (stored settings)
//! and a matching [`SynthVoice`] variant implementing [`LiveVoice`]. Dispatch
//! is a plain `match` over `Copy` enums, so the audio path never allocates.
//!
//! The only engine today is [`acid`] (ACID-1).

pub mod acid;
pub mod acid_seq;
pub mod demo;

pub use acid::{AcidParam, AcidParams, AcidPreset, AcidVoice, AcidWave};

use crate::model::*;

/// Frequency of XM note C-4 for synth voices (middle C, MIDI 60).
pub const C4_HZ: f64 = 261.625_565_300_598_6;
/// Playback rate of an untransposed XM sample at C-4.
pub const XM_C4_RATE: f64 = 8363.0;
/// Channel volume of a synth note with an empty volume column.
pub const SYNTH_NOTE_VOLUME: u8 = 48;
/// Volume-column byte that marks an accented synth note (`40` = volume 64).
pub const ACCENT_VOLUME_COLUMN: u8 = 0x50;

/// Pattern effects that automate synth controls (ignored by samples, as in
/// FastTracker II where these letters are unused).
pub const SYNTH_EFFECTS: [u8; 4] = [
    FX_SYNTH_CUTOFF,
    FX_SYNTH_RESONANCE,
    FX_SYNTH_ENV_MOD,
    FX_SYNTH_PARAM,
];

/// Interface every live synth voice implements.
pub trait LiveVoice {
    /// Start a note, or glide into it when `slide` is set and a note holds.
    fn note_on(&mut self, hz: f32, accent: bool, slide: bool, gate_frames: u32);
    /// Release the gate.
    fn note_off(&mut self);
    /// Silence at once.
    fn kill(&mut self);
    /// Follow the channel pitch (vibrato, arpeggio, portamento).
    fn set_frequency(&mut self, hz: f32);
    fn set_rate(&mut self, rate: u32);
    fn is_active(&self) -> bool;
    fn gate_open(&self) -> bool;
    /// Advance a silent voice by `frames` without rendering.
    fn idle(&mut self, frames: u32);
    /// One mono output sample.
    fn render(&mut self) -> f32;
}

impl LiveVoice for AcidVoice {
    fn note_on(&mut self, hz: f32, accent: bool, slide: bool, gate_frames: u32) {
        AcidVoice::note_on(self, hz, accent, slide, gate_frames)
    }
    fn note_off(&mut self) {
        AcidVoice::note_off(self)
    }
    fn kill(&mut self) {
        AcidVoice::kill(self)
    }
    fn set_frequency(&mut self, hz: f32) {
        AcidVoice::set_frequency(self, hz)
    }
    fn set_rate(&mut self, rate: u32) {
        AcidVoice::set_rate(self, rate)
    }
    fn is_active(&self) -> bool {
        AcidVoice::is_active(self)
    }
    fn gate_open(&self) -> bool {
        AcidVoice::gate_open(self)
    }
    fn idle(&mut self, frames: u32) {
        AcidVoice::idle(self, frames)
    }
    #[inline]
    fn render(&mut self) -> f32 {
        AcidVoice::render(self)
    }
}

/// Stored settings of a synth instrument.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SynthPatch {
    Acid(AcidParams),
}

const ENGINE_ACID: u8 = 1;
const PATCH_VERSION: u8 = 1;

impl SynthPatch {
    /// Engine name shown in the UI.
    pub fn engine_label(&self) -> &'static str {
        match self {
            SynthPatch::Acid(_) => "ACID-1",
        }
    }

    pub fn acid(&self) -> Option<&AcidParams> {
        match self {
            SynthPatch::Acid(p) => Some(p),
        }
    }

    pub fn acid_mut(&mut self) -> Option<&mut AcidParams> {
        match self {
            SynthPatch::Acid(p) => Some(p),
        }
    }

    /// Gate length in rows (`None` = hold until the next note / note-off).
    pub fn gate_rows(&self) -> Option<f32> {
        match self {
            SynthPatch::Acid(p) => p.gate_rows(),
        }
    }

    /// `[engine id, version, len, payload...]`.
    pub fn to_bytes(&self) -> Vec<u8> {
        match self {
            SynthPatch::Acid(p) => {
                let payload = p.to_bytes();
                let mut out = vec![ENGINE_ACID, PATCH_VERSION, payload.len() as u8];
                out.extend_from_slice(&payload);
                out
            }
        }
    }

    /// Parse [`SynthPatch::to_bytes`]; returns the patch and bytes consumed.
    /// Unknown engines are skipped by the caller using the length byte.
    pub fn from_bytes(data: &[u8]) -> Option<(Option<SynthPatch>, usize)> {
        if data.len() < 3 {
            return None;
        }
        let len = data[2] as usize;
        let end = 3 + len;
        if data.len() < end {
            return None;
        }
        let payload = &data[3..end];
        let patch = match (data[0], data[1]) {
            (ENGINE_ACID, PATCH_VERSION) => AcidParams::from_bytes(payload).map(SynthPatch::Acid),
            _ => None,
        };
        Some((patch, end))
    }

    /// Render one note to a sample so the instrument still plays in plain
    /// XM / MOD players. The note is C-3 held for half a second at
    /// 33452 Hz (4 x 8363) with a relative note that keeps it in tune.
    pub fn bounce(&self) -> Sample {
        const RATE: u32 = 33_452;
        const NOTE: u8 = 37; // C-3
        let mut voice = SynthVoice::for_patch(self, RATE);
        let hz = note_hz(NOTE) as f32;
        let hold = (RATE as f32 * 0.45) as u32;
        voice.note_on(hz, false, false, hold);
        let max = (RATE as f32 * 1.2) as usize;
        let mut data = Vec::with_capacity(max);
        for _ in 0..max {
            if !voice.is_active() {
                break;
            }
            data.push(voice.render());
        }
        let peak = data.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        if peak > 0.0 {
            let g = 0.95 / peak;
            for v in &mut data {
                *v *= g;
            }
        }
        Sample {
            name: format!("{} bounce C-3", self.engine_label()),
            data,
            volume: SYNTH_NOTE_VOLUME,
            finetune: 0,
            panning: 128,
            // 8363 * 2^((37 + r - 49) / 12) == 33452  =>  r = 36.
            rel_note: 36,
            loop_start: 0,
            loop_length: 0,
            loop_type: LoopType::None,
            bits: 16,
        }
    }
}

/// Frequency of an XM note (1 = C-0) for synth voices.
pub fn note_hz(note: u8) -> f64 {
    C4_HZ * 2f64.powf((note as f64 - 49.0) / 12.0)
}

/// Convert a sample playback rate from the period tables (8363 Hz at C-4)
/// into a synth frequency.
#[inline]
pub fn rate_to_hz(rate: f64) -> f32 {
    (rate * (C4_HZ / XM_C4_RATE)) as f32
}

/// Runtime voice for one channel (or the preview).
#[derive(Clone, Copy, Debug)]
pub enum SynthVoice {
    Off,
    Acid(AcidVoice),
}

impl SynthVoice {
    pub fn for_patch(patch: &SynthPatch, rate: u32) -> Self {
        match patch {
            SynthPatch::Acid(p) => SynthVoice::Acid(AcidVoice::new(*p, rate)),
        }
    }

    /// Make sure this slot runs the engine of `patch`; returns true when a
    /// fresh voice was created (the previous one, if any, was replaced).
    pub fn ensure_engine(&mut self, patch: &SynthPatch, rate: u32) -> bool {
        let same = matches!((&*self, patch), (SynthVoice::Acid(_), SynthPatch::Acid(_)));
        if !same {
            *self = SynthVoice::for_patch(patch, rate);
        }
        !same
    }

    /// Load all controls from the instrument (note-on on a new instrument).
    pub fn load_patch(&mut self, patch: &SynthPatch) {
        match (self, patch) {
            (SynthVoice::Acid(v), SynthPatch::Acid(p)) => v.load_patch(*p),
            (SynthVoice::Off, _) => {}
        }
    }

    /// Follow knob moves on the instrument (see [`AcidVoice::sync_patch`]).
    pub fn sync_patch(&mut self, patch: &SynthPatch) {
        match (self, patch) {
            (SynthVoice::Acid(v), SynthPatch::Acid(p)) => v.sync_patch(p),
            (SynthVoice::Off, _) => {}
        }
    }

    /// Apply a synth automation effect (`Oxx`, `Qxx`, `Nxx`, `Sxy`).
    pub fn apply_effect(&mut self, effect: u8, param: u8) {
        let SynthVoice::Acid(v) = self else {
            return;
        };
        match effect {
            FX_SYNTH_CUTOFF => v.set_param(AcidParam::Cutoff, param),
            FX_SYNTH_RESONANCE => v.set_param(AcidParam::Resonance, param),
            FX_SYNTH_ENV_MOD => v.set_param(AcidParam::EnvMod, param),
            FX_SYNTH_PARAM => {
                let sel = param >> 4;
                let val = param & 0x0F;
                if let Some(p) = AcidParam::from_sxy_selector(sel) {
                    let byte = match p {
                        AcidParam::Wave => {
                            if val == 0 {
                                0
                            } else {
                                255
                            }
                        }
                        // y = 8 is in tune; each step is 1.5 semitones.
                        AcidParam::Tune => (128 + (val as i32 - 8) * 16).clamp(0, 255) as u8,
                        _ => val * 17,
                    };
                    v.set_param(p, byte);
                }
            }
            _ => {}
        }
    }

    pub fn acid(&self) -> Option<&AcidVoice> {
        match self {
            SynthVoice::Acid(v) => Some(v),
            SynthVoice::Off => None,
        }
    }

    pub fn note_on(&mut self, hz: f32, accent: bool, slide: bool, gate_frames: u32) {
        if let SynthVoice::Acid(v) = self {
            v.note_on(hz, accent, slide, gate_frames);
        }
    }

    pub fn note_off(&mut self) {
        if let SynthVoice::Acid(v) = self {
            v.note_off();
        }
    }

    pub fn kill(&mut self) {
        if let SynthVoice::Acid(v) = self {
            v.kill();
        }
    }

    pub fn set_frequency(&mut self, hz: f32) {
        if let SynthVoice::Acid(v) = self {
            v.set_frequency(hz);
        }
    }

    pub fn set_rate(&mut self, rate: u32) {
        if let SynthVoice::Acid(v) = self {
            v.set_rate(rate);
        }
    }

    pub fn is_active(&self) -> bool {
        match self {
            SynthVoice::Acid(v) => v.is_active(),
            SynthVoice::Off => false,
        }
    }

    pub fn gate_open(&self) -> bool {
        match self {
            SynthVoice::Acid(v) => v.gate_open(),
            SynthVoice::Off => false,
        }
    }

    pub fn idle(&mut self, frames: u32) {
        if let SynthVoice::Acid(v) = self {
            v.idle(frames);
        }
    }

    #[inline]
    pub fn render(&mut self) -> f32 {
        match self {
            SynthVoice::Acid(v) => v.render(),
            SynthVoice::Off => 0.0,
        }
    }
}

/// Is this effect a synth automation command?
pub fn is_synth_effect(effect: u8) -> bool {
    SYNTH_EFFECTS.contains(&effect)
}

/// Copy of `module` where every synth instrument is replaced by a bounced
/// sample (for XM / MOD export and the XM image inside projects). With
/// `strip_effects`, synth automation effects are removed from the patterns
/// too (plain XM / MOD players would not understand them). Returns the copy
/// and the converted instruments as `"NN NAME"` labels.
pub fn bounce_synth_instruments(module: &Module, strip_effects: bool) -> (Module, Vec<String>) {
    let mut out = module.clone();
    let mut converted = Vec::new();
    for (i, ins) in out.instruments.iter_mut().enumerate() {
        let Some(patch) = ins.synth.take() else {
            continue;
        };
        ins.samples = vec![patch.bounce()];
        ins.sample_map = [0; 96];
        let name = if ins.name.trim().is_empty() {
            patch.engine_label().to_string()
        } else {
            ins.name.trim().to_string()
        };
        converted.push(format!("{:02X} {}", i + 1, name));
    }
    if strip_effects && !converted.is_empty() {
        for pat in &mut out.patterns {
            for cell in &mut pat.cells {
                if is_synth_effect(cell.effect) {
                    cell.effect = 0;
                    cell.param = 0;
                }
            }
        }
    }
    (out, converted)
}

/// Status-line summary of [`bounce_synth_instruments`] output.
pub fn bounce_summary(converted: &[String]) -> Option<String> {
    if converted.is_empty() {
        return None;
    }
    Some(format!(
        "synth instrument{} {} bounced to sample{}",
        if converted.len() == 1 { "" } else { "s" },
        converted.join(", "),
        if converted.len() == 1 { "" } else { "s" },
    ))
}

#[cfg(test)]
mod engine_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patch_bytes_roundtrip_and_unknown_engines_skip() {
        let patch = SynthPatch::Acid(AcidPreset::Scream.params());
        let bytes = patch.to_bytes();
        assert_eq!(
            SynthPatch::from_bytes(&bytes),
            Some((Some(patch), bytes.len()))
        );
        let unknown = [42u8, 1, 2, 9, 9, 7];
        assert_eq!(SynthPatch::from_bytes(&unknown), Some((None, 5)));
        assert_eq!(SynthPatch::from_bytes(&bytes[..4]), None);
    }

    #[test]
    fn bounce_is_in_tune_and_audible() {
        let patch = SynthPatch::Acid(AcidParams {
            cutoff: 255,
            resonance: 0,
            ..AcidParams::default()
        });
        let s = patch.bounce();
        assert!(s.data.len() > 10_000 && s.data.len() <= MAX_SAMPLE_FRAMES);
        let peak = s.data.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        assert!(peak > 0.9 && peak <= 0.951);
        // XM C-3 with rel_note 36 plays the 33452 Hz render at its own rate.
        let rate = XM_C4_RATE * 2f64.powf((37.0 + s.rel_note as f64 - 49.0) / 12.0);
        assert!((rate - 33_452.0).abs() < 0.01);
    }

    fn acid_module() -> Module {
        let mut m = Module::new(4);
        m.instruments[0] = Instrument {
            name: "ACID-1".into(),
            synth: Some(SynthPatch::Acid(AcidPreset::Classic.params())),
            ..Instrument::default()
        };
        let p = &mut m.patterns[0];
        p.set(
            0,
            0,
            4,
            Cell {
                note: 37,
                instrument: 1,
                volume: ACCENT_VOLUME_COLUMN,
                effect: FX_SYNTH_CUTOFF,
                param: 0x40,
            },
        );
        p.set(
            1,
            0,
            4,
            Cell {
                note: 49,
                instrument: 1,
                volume: 0,
                effect: 0x03,
                param: 0x40,
            },
        );
        p.set(
            2,
            0,
            4,
            Cell {
                note: 0,
                instrument: 0,
                volume: 0,
                effect: 0x0F,
                param: 0x05,
            },
        );
        m
    }

    #[test]
    fn xm_save_and_mod_export_bounce_synths_and_strip_their_effects() {
        let dir = std::env::temp_dir().join(format!("loomtrak_bounce_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let m = acid_module();
        let xm = dir.join("bounce.xm");
        let report = crate::save_module_with_report(&xm, &m).unwrap();
        assert_eq!(report, vec!["01 ACID-1".to_string()]);
        assert!(bounce_summary(&report).unwrap().contains("bounced"));
        let back = crate::load_module(&xm).unwrap();
        assert!(back.instruments[0].synth.is_none());
        assert_eq!(back.instruments[0].samples.len(), 1);
        let p = &back.patterns[0];
        assert_eq!(p.get(0, 0, 4).effect, 0, "Oxx stripped");
        assert_eq!(p.get(0, 0, 4).note, 37, "notes kept");
        assert_eq!(p.get(2, 0, 4).effect, 0x0F, "ordinary effects kept");
        // The in-memory module is untouched.
        assert!(m.instruments[0].is_synth());

        let (_, mod_report) = crate::modfile::write_mod(&m).unwrap();
        assert!(
            mod_report.warnings.iter().any(|w| w.contains("bounced")),
            "{:?}",
            mod_report.warnings
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn sxy_automation_maps_to_controls() {
        let mut v = SynthVoice::for_patch(&SynthPatch::Acid(AcidParams::default()), 44100);
        v.apply_effect(FX_SYNTH_CUTOFF, 0x12);
        v.apply_effect(FX_SYNTH_PARAM, 0x5F);
        v.apply_effect(FX_SYNTH_PARAM, 0x2A);
        v.apply_effect(FX_SYNTH_PARAM, 0x68);
        let p = v.acid().unwrap().params();
        assert_eq!(p.cutoff, 0x12);
        assert_eq!(p.wave, AcidWave::Square);
        assert_eq!(p.accent, 0xAA);
        assert_eq!(p.tune, 128);
    }
}
