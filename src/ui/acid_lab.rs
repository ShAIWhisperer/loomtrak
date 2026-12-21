//! ACID tab: the Acid Lab, a 16/32-step acid line editor and the ACID-1
//! live synth panel.
//!
//! The grid is a view of an ordinary pattern channel (see
//! [`crate::livesynth::acid_seq`] for the mapping): every edit is written into
//! the current pattern at once, so it plays on the next pass, joins undo and
//! saves with the song. The knobs edit the ACID-1 instrument patch that the
//! engine reads live.

use std::sync::Arc;

use minifb::Key;

use crate::engine::{Engine, VisTap};
use crate::livesynth::acid_seq::{write_cutoff_sweep, AcidScale, AcidSeq, AcidStep, MAX_STEPS};
use crate::livesynth::{AcidParam, AcidParams, AcidPreset, SynthPatch};
use crate::model::*;

use super::app::{Action, App, Hotspot};
use super::fb::*;
use super::input::piano_key_semitone;
use super::layout::{CONTENT_Y, MAIN_W, STATUS_Y};

// ---- Layout (logical pixels) ----------------------------------------------
pub const ACID_HEAD_Y: i32 = CONTENT_Y + 2;
pub const ACID_GRID_LABEL_X: i32 = 4;
pub const ACID_GRID_X: i32 = 44;
pub const ACID_STEP_W: i32 = 39;
pub const ACID_STEPS_VISIBLE: usize = 16;
pub const ACID_NUM_Y: i32 = CONTENT_Y + 22;
pub const ACID_ROLL_Y: i32 = ACID_NUM_Y + 12;
pub const ACID_ROLL_ROW_H: i32 = 8;
pub const ACID_NAME_Y: i32 = ACID_ROLL_Y + 12 * ACID_ROLL_ROW_H + 2;
pub const ACID_TOGGLE_Y: i32 = ACID_NAME_Y + 12;
pub const ACID_TOGGLE_H: i32 = 11;
pub const ACID_TOGGLE_ROW: i32 = 12;
pub const ACID_BUTTONS_Y: i32 = ACID_TOGGLE_Y + 5 * ACID_TOGGLE_ROW + 4;
pub const ACID_KNOBS_Y: i32 = ACID_BUTTONS_Y + 20;
pub const ACID_KNOB_W: i32 = MAIN_W / 9;
pub const ACID_KNOB_R: i32 = 17;
pub const ACID_KNOB_CY: i32 = ACID_KNOBS_Y + 36;
pub const ACID_BAR_Y: i32 = ACID_KNOB_CY + 34;
pub const ACID_FOOT_Y: i32 = ACID_BAR_Y + 18;

const ACID_YELLOW: u32 = 0xFFD23F;
/// Accent colour used for ACID-1 labels on other screens.
pub const ACID_TEXT: u32 = ACID_YELLOW;
const ACID_ORANGE: u32 = 0xFF8A1E;
const ACID_GREEN: u32 = 0x9CFF3C;
const ACID_CYAN: u32 = 0x3CE8FF;
const ACID_PANEL: u32 = 0x07091A;
const KNOB_SEGMENTS: i32 = 16;

/// Per-step toggles below the piano roll.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StepField {
    Up,
    Down,
    Accent,
    Slide,
    Gate,
}

impl StepField {
    pub const ALL: [StepField; 5] = [
        StepField::Up,
        StepField::Down,
        StepField::Accent,
        StepField::Slide,
        StepField::Gate,
    ];

    pub fn label(self) -> &'static str {
        match self {
            StepField::Up => "UP",
            StepField::Down => "DOWN",
            StepField::Accent => "ACC",
            StepField::Slide => "SLIDE",
            StepField::Gate => "GATE",
        }
    }
}

/// Clickable Acid Lab controls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum AcidAction {
    SelectStep(usize),
    /// Set a step's semitone (0..=11) from the piano roll; gates the step.
    StepNote(usize, u8),
    StepToggle(usize, StepField),
    /// Press on a knob: select it (dragging up/down then changes it).
    Knob(AcidParam),
    KnobSet(AcidParam, u8),
    KnobStep(AcidParam, i32),
    Preset(AcidPreset),
    Demo,
    Randomize,
    Clear,
    Length(i32),
    Transpose(i32),
    Channel(i32),
    Instrument(i32),
    NewInstrument,
    Scale,
    Page(usize),
    Record,
    Play,
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct KnobDrag {
    param: AcidParam,
    start_y: i32,
    start_value: u8,
}

/// Acid Lab screen state.
#[derive(Clone, Debug)]
pub struct AcidLabState {
    /// Pattern channel holding the acid line.
    pub channel: usize,
    /// ACID-1 instrument number (0 = none yet; created on first edit).
    pub instrument: u8,
    /// Loop length in steps (1..=32).
    pub length: usize,
    /// Root note used to read the grid (kept across edits).
    pub root: u8,
    pub step: usize,
    pub param: AcidParam,
    pub scale: AcidScale,
    pub seed: u64,
    /// Record knob moves into the pattern as `Oxx`/`Qxx`/`Nxx`/`Sxy`.
    pub record: bool,
    /// Visible 16-step page (0 or 1).
    pub page: usize,
    pub entered: bool,
    drag: Option<KnobDrag>,
    rec_gesture: bool,
}

impl Default for AcidLabState {
    fn default() -> Self {
        AcidLabState {
            channel: 0,
            instrument: 0,
            length: 16,
            root: crate::livesynth::acid_seq::DEFAULT_ROOT,
            step: 0,
            param: AcidParam::Cutoff,
            scale: AcidScale::MinorPentatonic,
            seed: 0x5EED,
            record: false,
            page: 0,
            entered: false,
            drag: None,
            rec_gesture: false,
        }
    }
}

fn is_acid(module: &Module, instrument: u8) -> bool {
    instrument > 0
        && module
            .instruments
            .get(instrument as usize - 1)
            .map(|i| matches!(i.synth, Some(SynthPatch::Acid(_))))
            .unwrap_or(false)
}

fn acid_params(module: &Module, instrument: u8) -> Option<AcidParams> {
    let ins = module
        .instruments
        .get((instrument as usize).wrapping_sub(1))?;
    ins.synth.and_then(|s| s.acid().copied())
}

fn note_name(note: u8) -> String {
    const NAMES: [&str; 12] = [
        "C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-",
    ];
    if note == 0 || note > 96 {
        return "---".into();
    }
    let n = note - 1;
    format!("{}{}", NAMES[(n % 12) as usize], n / 12)
}

fn short_name(note: u8) -> String {
    const NAMES: [&str; 12] = [
        "C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B",
    ];
    NAMES[((note.max(1) - 1) % 12) as usize].to_string()
}

impl App {
    /// The acid line as currently stored in the pattern.
    pub fn acid_seq(&self, eng: &Engine) -> AcidSeq {
        let module = &eng.module;
        let pat_idx = self.current_pattern_index(module);
        let channels = module.channels.max(1);
        match module.patterns.get(pat_idx) {
            Some(p) => AcidSeq::read(
                p,
                self.acid.channel.min(channels - 1),
                channels,
                self.acid.length,
                self.acid.root,
            ),
            None => AcidSeq::default(),
        }
    }

    /// True when the Acid Lab is bound to an ACID-1 instrument.
    pub fn acid_has_instrument(&self) -> bool {
        is_acid(&self.lock().module, self.acid.instrument)
    }

    /// Called when the ACID tab opens: pick the channel and ACID-1
    /// instrument to edit.
    pub fn acid_enter(&mut self) {
        let engine = Arc::clone(&self.engine);
        let eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        let module = &eng.module;
        let channels = module.channels.max(1);
        let pat_idx = self.current_pattern_index(module);
        let pat = module.patterns.get(pat_idx);
        let channel_synth = |c: usize| -> Option<u8> {
            let p = pat?;
            (0..p.rows)
                .map(|r| p.get(r, c, channels).instrument)
                .find(|&i| is_acid(module, i))
        };
        if !self.acid.entered {
            // First visit: a channel that already holds an acid line, else
            // the first empty channel, else the cursor channel.
            let with_acid = (0..channels).find(|&c| channel_synth(c).is_some());
            let empty = pat.and_then(|p| {
                (0..channels).find(|&c| (0..p.rows).all(|r| p.get(r, c, channels).is_empty()))
            });
            self.acid.channel = with_acid
                .or(empty)
                .unwrap_or(self.cursor_channel)
                .min(channels - 1);
            self.acid.entered = true;
        }
        self.acid.channel = self.acid.channel.min(channels - 1);
        let chosen = if is_acid(module, self.selected_instrument) {
            Some(self.selected_instrument)
        } else {
            channel_synth(self.acid.channel)
                .or_else(|| {
                    if is_acid(module, self.acid.instrument) {
                        Some(self.acid.instrument)
                    } else {
                        None
                    }
                })
                .or_else(|| {
                    (1..=module.instruments.len().min(MAX_INSTRUMENTS) as u8)
                        .find(|&i| is_acid(module, i))
                })
        };
        self.acid.instrument = chosen.unwrap_or(0);
        let seq = match pat {
            Some(p) => AcidSeq::read(
                p,
                self.acid.channel,
                channels,
                self.acid.length,
                self.acid.root,
            ),
            None => AcidSeq::default(),
        };
        self.acid.root = seq.root;
        drop(eng);
        if self.acid.instrument == 0 {
            self.set_status(
                "ACID: click DEMO for an instant acid line, or NEW for an ACID-1 instrument",
            );
        } else {
            self.set_status(format!(
                "ACID: CH{:02} with ACID-1 instrument {:02X}  (Space plays the pattern)",
                self.acid.channel + 1,
                self.acid.instrument
            ));
        }
    }

    /// Make sure an ACID-1 instrument exists (creating one in the first
    /// empty slot) and return its number.
    fn acid_ensure_instrument(&mut self, preset: AcidPreset) -> Option<u8> {
        {
            let eng = self.lock();
            if is_acid(&eng.module, self.acid.instrument) {
                return Some(self.acid.instrument);
            }
        }
        self.push_module_undo("new ACID-1");
        let engine = Arc::clone(&self.engine);
        let mut eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        // Never write the line over an existing part: when the target
        // channel is busy and nothing acid lives there, add a channel.
        let channels = eng.module.channels.max(1);
        let pat_idx = self.current_pattern_index(&eng.module);
        let busy = eng.module.patterns.get(pat_idx).is_some_and(|p| {
            let ch = self.acid.channel.min(channels - 1);
            (0..p.rows).any(|r| !p.get(r, ch, channels).is_empty())
        });
        if busy && channels < crate::model::MAX_CHANNELS {
            let new_ch = channels + 1;
            for pat in &mut eng.module.patterns {
                pat.resize_channels(new_ch, channels);
            }
            eng.module.channels = new_ch;
            eng.module.arranger_sync();
            self.acid.channel = channels;
        }
        let slot = eng
            .module
            .instruments
            .iter()
            .take(MAX_INSTRUMENTS)
            .position(|i| i.is_empty() && i.name.trim().is_empty())
            .or_else(|| {
                eng.module
                    .instruments
                    .iter()
                    .take(MAX_INSTRUMENTS)
                    .position(|i| i.is_empty())
            });
        let Some(slot) = slot else {
            drop(eng);
            self.set_status("ACID: no free instrument slot for ACID-1");
            return None;
        };
        let ins = &mut eng.module.instruments[slot];
        *ins = Instrument {
            name: "ACID-1".into(),
            synth: Some(SynthPatch::Acid(preset.params())),
            ..Instrument::default()
        };
        eng.module.modified = true;
        drop(eng);
        let n = slot as u8 + 1;
        self.acid.instrument = n;
        self.select_instrument(n);
        Some(n)
    }

    /// Read-modify-write the acid line in the current pattern.
    fn acid_edit(&mut self, label: &'static str, edit: impl FnOnce(&mut AcidSeq)) {
        let had_instrument = {
            let eng = self.lock();
            is_acid(&eng.module, self.acid.instrument)
        };
        let Some(ins) = self.acid_ensure_instrument(AcidPreset::Classic) else {
            return;
        };
        let engine = Arc::clone(&self.engine);
        let mut eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        let channels = eng.module.channels.max(1);
        let ch = self.acid.channel.min(channels - 1);
        let Some(before) = eng.module.patterns.get(pat_idx).cloned() else {
            return;
        };
        let mut seq = AcidSeq::read(&before, ch, channels, self.acid.length, self.acid.root);
        edit(&mut seq);
        self.acid.length = seq.length;
        self.acid.root = seq.root;
        if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
            seq.write(p, ch, channels, ins);
        }
        eng.module.modified = true;
        drop(eng);
        if had_instrument {
            self.push_undo_labeled(pat_idx, &before, label);
        }
    }

    /// Audition one step when the transport is stopped.
    fn acid_audition(&mut self, step: usize) {
        let engine = Arc::clone(&self.engine);
        let mut eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        if eng.playing || !is_acid(&eng.module, self.acid.instrument) {
            return;
        }
        let seq = self.acid_seq(&eng);
        let s = seq.steps[step.min(MAX_STEPS - 1)];
        if s.gate {
            let gate = acid_params(&eng.module, self.acid.instrument)
                .and_then(|p| p.gate_rows())
                .unwrap_or(1.0);
            eng.preview_synth_note(
                self.acid.instrument,
                seq.step_note(&s),
                s.accent,
                Some(gate),
            );
        }
    }

    fn acid_select_step(&mut self, step: usize) {
        self.acid.step = step.min(self.acid.length.max(1) - 1);
        self.acid.page = self.acid.step / ACID_STEPS_VISIBLE;
    }

    /// Set a step's pitch (semitone above the root, octave kept) and gate it.
    pub fn acid_set_step_note(&mut self, step: usize, semitone: u8) {
        let step = step.min(MAX_STEPS - 1);
        self.acid_edit("acid note", |seq| {
            let s = &mut seq.steps[step];
            s.semitone = semitone.min(11);
            s.gate = true;
        });
        self.acid_select_step(step);
        self.acid_audition(step);
    }

    pub fn acid_toggle(&mut self, step: usize, field: StepField) {
        let step = step.min(MAX_STEPS - 1);
        self.acid_edit("acid step", |seq| {
            let s = &mut seq.steps[step];
            match field {
                StepField::Up => {
                    s.octave = if s.octave == 1 { 0 } else { 1 };
                    s.gate = true;
                }
                StepField::Down => {
                    s.octave = if s.octave == -1 { 0 } else { -1 };
                    s.gate = true;
                }
                StepField::Accent => {
                    s.accent = !s.accent;
                    s.gate = true;
                }
                StepField::Slide => {
                    s.slide = !s.slide;
                    s.gate = true;
                }
                StepField::Gate => s.gate = !s.gate,
            }
        });
        self.acid_select_step(step);
        if field != StepField::Slide {
            self.acid_audition(step);
        }
    }

    /// Current value of an ACID-1 control (instrument patch).
    pub fn acid_param_value(&self, p: AcidParam) -> u8 {
        let eng = self.lock();
        acid_params(&eng.module, self.acid.instrument)
            .unwrap_or_default()
            .get(p)
    }

    /// Change an ACID-1 control; the playing voice follows on the next tick.
    /// With REC armed during playback the move is written into the pattern.
    pub fn acid_set_param(&mut self, p: AcidParam, value: u8) {
        if self.acid_ensure_instrument(AcidPreset::Classic).is_none() {
            return;
        }
        self.acid.param = p;
        let ins = self.acid.instrument;
        let display = {
            let mut eng = self.lock();
            let Some(patch) = eng
                .module
                .instruments
                .get_mut(ins as usize - 1)
                .and_then(|i| i.synth.as_mut())
                .and_then(|s| s.acid_mut())
            else {
                return;
            };
            patch.set(p, value);
            let shown = patch.display(p);
            eng.module.modified = true;
            shown
        };
        let recorded = self.acid_record_knob(p, value);
        self.set_status(format!(
            "ACID-1 {} {}{}",
            p.label(),
            display.trim(),
            if recorded { "  (recorded)" } else { "" }
        ));
    }

    /// Write a knob move into the playing row as automation. Returns true
    /// when something was written.
    fn acid_record_knob(&mut self, p: AcidParam, value: u8) -> bool {
        if !self.acid.record {
            return false;
        }
        let (effect, param) = match p {
            AcidParam::Cutoff => (FX_SYNTH_CUTOFF, value),
            AcidParam::Resonance => (FX_SYNTH_RESONANCE, value),
            AcidParam::EnvMod => (FX_SYNTH_ENV_MOD, value),
            other => match other.sxy_selector() {
                Some(sel) => {
                    let y = match other {
                        AcidParam::Wave => (value >= 128) as u8,
                        AcidParam::Tune => ((value as i32 - 128) / 16 + 8).clamp(0, 15) as u8,
                        _ => value / 17,
                    };
                    (FX_SYNTH_PARAM, (sel << 4) | y)
                }
                None => return false,
            },
        };
        let engine = Arc::clone(&self.engine);
        let mut eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        let pat_idx = self.current_pattern_index(&eng.module);
        if !eng.playing || eng.pattern_index != pat_idx {
            return false;
        }
        let row = eng.row;
        let channels = eng.module.channels.max(1);
        let ch = self.acid.channel.min(channels - 1);
        let Some(before) = eng.module.patterns.get(pat_idx).cloned() else {
            return false;
        };
        let cell = before.get(row, ch, channels);
        let free =
            (cell.effect == 0 && cell.param == 0) || crate::livesynth::is_synth_effect(cell.effect);
        if !free {
            return false;
        }
        if let Some(c) = eng
            .module
            .patterns
            .get_mut(pat_idx)
            .and_then(|p| p.get_mut(row, ch, channels))
        {
            c.effect = effect;
            c.param = param;
        }
        eng.module.modified = true;
        drop(eng);
        if !self.acid.rec_gesture {
            self.acid.rec_gesture = true;
            self.push_undo_labeled(pat_idx, &before, "acid knob record");
        }
        true
    }

    pub fn acid_step_param(&mut self, p: AcidParam, delta: i32) {
        let v = self.acid_param_value(p) as i32;
        let next = match p {
            AcidParam::Wave => {
                if delta == 0 {
                    v
                } else if v >= 128 {
                    0
                } else {
                    255
                }
            }
            _ => (v + delta * 8).clamp(0, 255),
        };
        self.acid.rec_gesture = false;
        self.acid_set_param(p, next as u8);
    }

    pub fn acid_action(&mut self, action: AcidAction) {
        match action {
            AcidAction::SelectStep(s) => {
                self.acid_select_step(s);
                self.acid_audition(s);
            }
            AcidAction::StepNote(s, semi) => self.acid_set_step_note(s, semi),
            AcidAction::StepToggle(s, f) => self.acid_toggle(s, f),
            AcidAction::Knob(p) => {
                self.acid.param = p;
                if p == AcidParam::Wave {
                    self.acid_step_param(p, 1);
                }
            }
            AcidAction::KnobSet(p, v) => {
                self.acid.rec_gesture = false;
                self.acid_set_param(p, v);
            }
            AcidAction::KnobStep(p, d) => self.acid_step_param(p, d),
            AcidAction::Preset(preset) => {
                if self.acid_ensure_instrument(preset).is_none() {
                    return;
                }
                let ins = self.acid.instrument;
                {
                    let mut eng = self.lock();
                    if let Some(i) = eng.module.instruments.get_mut(ins as usize - 1) {
                        i.synth = Some(SynthPatch::Acid(preset.params()));
                    }
                    eng.module.modified = true;
                }
                self.set_status(format!(
                    "ACID-1 preset {} ({})",
                    preset.label(),
                    preset.description()
                ));
            }
            AcidAction::Demo => self.acid_load_demo(true),
            AcidAction::Randomize => {
                self.acid.seed = self
                    .acid
                    .seed
                    .wrapping_mul(6_364_136_223_846_793_005)
                    .wrapping_add(1_442_695_040_888_963_407);
                let (scale, seed) = (self.acid.scale, self.acid.seed);
                self.acid_edit("acid randomize", |seq| seq.randomize(scale, seed));
                self.set_status(format!(
                    "ACID: new {} line ({} steps) - press again for another",
                    scale.label(),
                    self.acid.length
                ));
            }
            AcidAction::Clear => {
                self.acid_edit("acid clear", |seq| seq.clear());
                self.set_status("ACID: line cleared (Ctrl+Z undoes)");
            }
            AcidAction::Length(d) => {
                let len = (self.acid.length as i32 + d).clamp(1, MAX_STEPS as i32) as usize;
                // Read with the old length, write tiled with the new one.
                self.acid_edit("acid length", |seq| {
                    let old = seq.length;
                    for k in old..len {
                        seq.steps[k] = seq.steps[k % old.max(1)];
                    }
                    seq.length = len;
                });
                self.acid.length = len;
                self.acid_select_step(self.acid.step);
                self.set_status(format!("ACID: loop length {len} steps"));
            }
            AcidAction::Transpose(d) => {
                self.acid_edit("acid transpose", |seq| seq.transpose(d));
                self.set_status(format!("ACID: root {}", note_name(self.acid.root)));
            }
            AcidAction::Channel(d) => {
                let channels = self.lock().module.channels.max(1) as i32;
                self.acid.channel = (self.acid.channel as i32 + d).rem_euclid(channels) as usize;
                self.acid.entered = true;
                self.acid_enter();
            }
            AcidAction::Instrument(d) => {
                let list: Vec<u8> = {
                    let eng = self.lock();
                    (1..=eng.module.instruments.len().min(MAX_INSTRUMENTS) as u8)
                        .filter(|&i| is_acid(&eng.module, i))
                        .collect()
                };
                if list.is_empty() {
                    self.set_status("ACID: no ACID-1 instrument yet - click NEW");
                    return;
                }
                let pos = list.iter().position(|&i| i == self.acid.instrument);
                let next = match pos {
                    Some(p) => list[(p as i32 + d).rem_euclid(list.len() as i32) as usize],
                    None => list[0],
                };
                self.acid.instrument = next;
                self.select_instrument(next);
                self.acid_edit("acid instrument", |_| {});
                self.set_status(format!("ACID: instrument {next:02X} plays the line"));
            }
            AcidAction::NewInstrument => {
                self.acid.instrument = 0;
                if let Some(n) = self.acid_ensure_instrument(AcidPreset::Classic) {
                    self.acid_edit("acid instrument", |_| {});
                    self.set_status(format!("ACID: new ACID-1 instrument {n:02X}"));
                }
            }
            AcidAction::Scale => {
                self.acid.scale = self.acid.scale.next();
                self.set_status(format!("ACID: RANDOMIZE scale {}", self.acid.scale.label()));
            }
            AcidAction::Page(p) => {
                self.acid.page = p.min(1);
            }
            AcidAction::Record => {
                self.acid.record = !self.acid.record;
                self.set_status(if self.acid.record {
                    "ACID: knob REC armed - moves during playback write Oxx/Qxx/Nxx/Sxy"
                } else {
                    "ACID: knob REC off"
                });
            }
            AcidAction::Play => {
                if self.lock().playing {
                    self.execute_action(Action::Stop);
                } else {
                    self.execute_action(Action::PlayPattern);
                }
            }
        }
    }

    /// Write the built-in demo: classic squelch sound, the demo line and a
    /// rising cutoff sweep on the Acid Lab channel; optionally start playing.
    pub fn acid_load_demo(&mut self, play: bool) {
        if self.acid_ensure_instrument(AcidPreset::Classic).is_none() {
            return;
        }
        let ins = self.acid.instrument;
        {
            let mut eng = self.lock();
            if let Some(i) = eng.module.instruments.get_mut(ins as usize - 1) {
                i.synth = Some(SynthPatch::Acid(AcidPreset::Classic.params()));
            }
        }
        self.acid.length = 16;
        self.acid.root = crate::livesynth::acid_seq::DEFAULT_ROOT;
        self.acid_edit("acid demo", |seq| *seq = AcidSeq::demo());
        {
            let engine = Arc::clone(&self.engine);
            let mut eng = engine.lock().unwrap_or_else(|p| p.into_inner());
            let pat_idx = self.current_pattern_index(&eng.module);
            let channels = eng.module.channels.max(1);
            let ch = self.acid.channel.min(channels - 1);
            if let Some(p) = eng.module.patterns.get_mut(pat_idx) {
                write_cutoff_sweep(p, ch, channels, 0x18, 0xB0, 2);
            }
        }
        self.set_status(format!(
            "ACID: demo line on CH{:02} with a rising Oxx cutoff sweep",
            self.acid.channel + 1
        ));
        if play && !self.lock().playing {
            self.execute_action(Action::PlayPattern);
        }
    }

    // ---- Keyboard ---------------------------------------------------------

    pub fn handle_acid_key(&mut self, key: Key, shift: bool, ctrl: bool) {
        if ctrl {
            return;
        }
        let len = self.acid.length.max(1);
        if let Some(semi) = piano_key_semitone(key) {
            // Piano keys set the selected step (Q row = octave up) and
            // advance, like step entry on a hardware sequencer.
            let step = self.acid.step.min(len - 1);
            let semitone = (semi % 12) as u8;
            let octave: i8 = if semi >= 12 { 1 } else { 0 };
            self.acid_edit("acid note", |seq| {
                let s = &mut seq.steps[step];
                s.semitone = semitone;
                s.octave = octave;
                s.gate = true;
            });
            self.acid_audition(step);
            self.acid_select_step((step + 1) % len);
            return;
        }
        let step = self.acid.step.min(len - 1);
        match key {
            Key::Left => self.acid_select_step((step + len - 1) % len),
            Key::Right => self.acid_select_step((step + 1) % len),
            Key::Home => self.acid_select_step(0),
            Key::End => self.acid_select_step(len - 1),
            Key::Up | Key::Down => {
                let up = key == Key::Up;
                if shift {
                    self.acid_toggle(step, if up { StepField::Up } else { StepField::Down });
                } else {
                    self.acid_edit("acid note", |seq| {
                        let s = &mut seq.steps[step];
                        let total =
                            s.octave as i32 * 12 + s.semitone as i32 + if up { 1 } else { -1 };
                        let total = total.clamp(-12, 23);
                        s.octave = total.div_euclid(12) as i8;
                        s.semitone = total.rem_euclid(12) as u8;
                        s.gate = true;
                    });
                    self.acid_audition(step);
                }
            }
            Key::A => self.acid_toggle(step, StepField::Accent),
            Key::L => self.acid_toggle(step, StepField::Slide),
            Key::Delete | Key::Backspace | Key::Period => {
                self.acid_toggle(step, StepField::Gate);
            }
            Key::PageUp => self.acid_action(AcidAction::Transpose(1)),
            Key::PageDown => self.acid_action(AcidAction::Transpose(-1)),
            Key::Tab => {
                let all = AcidParam::ALL;
                let i = all.iter().position(|p| *p == self.acid.param).unwrap_or(0) as i32;
                let d = if shift { -1 } else { 1 };
                self.acid.param = all[(i + d).rem_euclid(all.len() as i32) as usize];
                self.set_status(format!(
                    "ACID: knob {} selected (-/+ adjust)",
                    self.acid.param.label()
                ));
            }
            Key::Minus | Key::NumPadMinus => {
                self.acid_step_param(self.acid.param, if shift { -4 } else { -1 });
            }
            Key::Equal | Key::NumPadPlus => {
                self.acid_step_param(self.acid.param, if shift { 4 } else { 1 });
            }
            Key::F => self.acid_action(AcidAction::Randomize),
            Key::LeftBracket => self.acid_action(AcidAction::Length(-1)),
            Key::RightBracket => self.acid_action(AcidAction::Length(1)),
            Key::Space => self.acid_action(AcidAction::Play),
            Key::K => self.acid_action(AcidAction::Record),
            _ => {}
        }
    }

    // ---- Mouse ------------------------------------------------------------

    /// Knob drags: press on a knob and move up/down. Returns true while a
    /// drag owns the mouse.
    pub fn handle_acid_mouse(&mut self, x: i32, y: i32, down: bool, clicked: bool) -> bool {
        if let Some(drag) = self.acid.drag {
            if down && !clicked {
                let v = (drag.start_value as i32 + (drag.start_y - y) * 2).clamp(0, 255) as u8;
                if drag.param != AcidParam::Wave && v != self.acid_param_value(drag.param) {
                    self.acid_set_param(drag.param, v);
                }
                return true;
            }
            self.acid.drag = None;
            self.acid.rec_gesture = false;
            if !down {
                return true;
            }
        }
        if clicked {
            if let Some(p) = knob_at(x, y) {
                // Selects the knob (WAVE flips saw/square on click).
                self.acid_action(AcidAction::Knob(p));
                if p != AcidParam::Wave {
                    self.acid.rec_gesture = false;
                    self.acid.drag = Some(KnobDrag {
                        param: p,
                        start_y: y,
                        start_value: self.acid_param_value(p),
                    });
                }
                return true;
            }
        }
        false
    }

    /// Mouse wheel over a knob adjusts it. Returns true when consumed.
    pub fn handle_acid_scroll(&mut self, x: i32, y: i32, sy: f32) -> bool {
        if sy == 0.0 {
            return false;
        }
        let Some(p) = knob_at(x, y) else {
            return false;
        };
        self.acid_step_param(p, if sy > 0.0 { 1 } else { -1 });
        true
    }
}

/// Knob under the pointer (the knob disc area).
pub fn knob_at(x: i32, y: i32) -> Option<AcidParam> {
    if !(ACID_KNOB_CY - ACID_KNOB_R - 4..=ACID_KNOB_CY + ACID_KNOB_R + 4).contains(&y) {
        return None;
    }
    for (i, p) in AcidParam::ALL.into_iter().enumerate() {
        let cx = knob_cx(i);
        if (x - cx).abs() <= ACID_KNOB_R + 4 {
            return Some(p);
        }
    }
    None
}

pub fn knob_cx(i: usize) -> i32 {
    i as i32 * ACID_KNOB_W + ACID_KNOB_W / 2
}

/// Screen position of a step column (for the visible page).
pub fn step_x(col: usize) -> i32 {
    ACID_GRID_X + col as i32 * ACID_STEP_W
}

// ---- Drawing ----------------------------------------------------------------

fn spot(spots: &mut Vec<Hotspot>, x: i32, y: i32, w: i32, h: i32, a: AcidAction) {
    spots.push(Hotspot {
        x,
        y,
        w,
        h,
        action: Action::Acid(a),
    });
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |s: u32| {
        let ca = ((a >> s) & 0xFF) as f32;
        let cb = ((b >> s) & 0xFF) as f32;
        (ca + (cb - ca) * t).round() as u32
    };
    (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn small_button(f: &mut Frame, x: i32, y: i32, w: i32, label: &str, on: bool) {
    f.button(x, y, w, 12, label, LGRAY, 0x000028, on);
}

/// Draw the whole ACID screen.
pub fn draw(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let module = &eng.module;
    let st = &app.acid;
    let seq = app.acid_seq(eng);
    let len = seq.length.max(1);
    let pat_idx = app.current_pattern_index(module);
    let channels = module.channels.max(1);
    let ch = st.channel.min(channels - 1);
    let have_ins = is_acid(module, st.instrument);
    let params = acid_params(module, st.instrument).unwrap_or_default();
    f.fill(0, CONTENT_Y, MAIN_W, STATUS_Y - CONTENT_Y, ACID_PANEL);

    // ---- Header ---------------------------------------------------------------
    let hy = ACID_HEAD_Y;
    let mut x = 4;
    f.text(x, hy + 2, "ACID-1", ACID_YELLOW);
    x += 54;
    f.text(x, hy + 2, "CH", LBLUE);
    x += 18;
    small_button(f, x, hy, 12, "-", false);
    spot(spots, x, hy, 12, 12, AcidAction::Channel(-1));
    f.text(x + 15, hy + 2, &format!("{:02}", ch + 1), WHITE);
    small_button(f, x + 34, hy, 12, "+", false);
    spot(spots, x + 34, hy, 12, 12, AcidAction::Channel(1));
    x += 54;
    f.text(x, hy + 2, "INS", LBLUE);
    x += 26;
    small_button(f, x, hy, 12, "-", false);
    spot(spots, x, hy, 12, 12, AcidAction::Instrument(-1));
    let ins_label = if have_ins {
        format!("{:02X}", st.instrument)
    } else {
        "--".to_string()
    };
    f.text(
        x + 15,
        hy + 2,
        &ins_label,
        if have_ins { WHITE } else { DGRAY },
    );
    small_button(f, x + 34, hy, 12, "+", false);
    spot(spots, x + 34, hy, 12, 12, AcidAction::Instrument(1));
    small_button(f, x + 50, hy, 32, "NEW", false);
    spot(spots, x + 50, hy, 32, 12, AcidAction::NewInstrument);
    x += 90;
    f.text(x, hy + 2, "LEN", LBLUE);
    x += 26;
    small_button(f, x, hy, 12, "-", false);
    spot(spots, x, hy, 12, 12, AcidAction::Length(-1));
    f.text(x + 15, hy + 2, &format!("{len:02}"), WHITE);
    small_button(f, x + 34, hy, 12, "+", false);
    spot(spots, x + 34, hy, 12, 12, AcidAction::Length(1));
    x += 54;
    f.text(x, hy + 2, "KEY", LBLUE);
    x += 26;
    small_button(f, x, hy, 12, "-", false);
    spot(spots, x, hy, 12, 12, AcidAction::Transpose(-1));
    f.text(x + 15, hy + 2, &note_name(seq.root), WHITE);
    small_button(f, x + 42, hy, 12, "+", false);
    spot(spots, x + 42, hy, 12, 12, AcidAction::Transpose(1));
    x += 62;
    let scale_label = st.scale.label();
    let sw = scale_label.len() as i32 * 8 + 8;
    small_button(f, x, hy, sw, scale_label, false);
    spot(spots, x, hy, sw, 12, AcidAction::Scale);
    x += sw + 6;
    if len > ACID_STEPS_VISIBLE {
        for (p, label) in [(0usize, "1-16"), (1, "17-32")] {
            let w = label.len() as i32 * 8 + 6;
            small_button(f, x, hy, w, label, st.page == p);
            spot(spots, x, hy, w, 12, AcidAction::Page(p));
            x += w + 2;
        }
    }
    let info = format!("P{pat_idx:02X}");
    f.text(MAIN_W - 4 - info.len() as i32 * 8, hy + 2, &info, DGRAY);

    // ---- Step grid ------------------------------------------------------------------
    let page = if len > ACID_STEPS_VISIBLE {
        st.page.min(1)
    } else {
        0
    };
    let first = page * ACID_STEPS_VISIBLE;
    let play_step = if eng.playing && eng.pattern_index == pat_idx {
        Some(eng.row % len)
    } else {
        None
    };
    let grid_w = ACID_STEP_W * ACID_STEPS_VISIBLE as i32;
    let grid_h = ACID_TOGGLE_Y + 5 * ACID_TOGGLE_ROW - ACID_NUM_Y;
    f.fill(
        ACID_GRID_X - 1,
        ACID_NUM_Y - 1,
        grid_w + 2,
        grid_h + 2,
        0x03040C,
    );
    // Roll row labels: note names relative to the root, octave lines.
    for semi in 0..12u8 {
        let ry = ACID_ROLL_Y + (11 - semi as i32) * ACID_ROLL_ROW_H;
        let black = matches!(
            (seq.root as i32 - 1 + semi as i32).rem_euclid(12),
            1 | 3 | 6 | 8 | 10
        );
        f.fill(
            ACID_GRID_LABEL_X,
            ry,
            ACID_GRID_X - ACID_GRID_LABEL_X - 3,
            ACID_ROLL_ROW_H - 1,
            if black { 0x10121E } else { 0x1E2236 },
        );
        f.text(
            ACID_GRID_LABEL_X + 2,
            ry,
            &short_name(seq.root + semi),
            if semi == 0 { ACID_YELLOW } else { 0x8890B0 },
        );
    }
    f.text(ACID_GRID_LABEL_X + 2, ACID_NUM_Y + 1, "STEP", DGRAY);
    f.text(ACID_GRID_LABEL_X + 2, ACID_NAME_Y + 1, "NOTE", DGRAY);
    for (k, field) in StepField::ALL.into_iter().enumerate() {
        f.text(
            ACID_GRID_LABEL_X + 2,
            ACID_TOGGLE_Y + k as i32 * ACID_TOGGLE_ROW + 2,
            &take_chars(field.label(), 5),
            0x8890B0,
        );
    }
    for col in 0..ACID_STEPS_VISIBLE {
        let k = first + col;
        let x = step_x(col);
        let w = ACID_STEP_W - 2;
        let in_loop = k < len;
        let s = if in_loop {
            seq.steps[k]
        } else {
            AcidStep::default()
        };
        let selected = in_loop && st.step == k;
        let playing = play_step == Some(k);
        // Step number + play LED.
        let num_bg = if playing {
            ACID_ORANGE
        } else if selected {
            CURSOR_BG
        } else if k % 4 == 0 {
            0x1A1E34
        } else {
            0x10131F
        };
        f.fill(
            x,
            ACID_NUM_Y,
            w,
            10,
            if in_loop { num_bg } else { 0x07080E },
        );
        f.text_center(
            x + w / 2,
            ACID_NUM_Y + 1,
            &format!("{}", k + 1),
            if !in_loop {
                0x303040
            } else if playing {
                BLACK
            } else {
                LGRAY
            },
        );
        if in_loop {
            spot(spots, x, ACID_NUM_Y, w, 10, AcidAction::SelectStep(k));
        }
        // Piano roll column.
        for semi in 0..12u8 {
            let ry = ACID_ROLL_Y + (11 - semi as i32) * ACID_ROLL_ROW_H;
            let lit = in_loop && s.gate && s.semitone == semi;
            let bg = if !in_loop {
                0x06070C
            } else if playing {
                0x2A1A0A
            } else if selected {
                0x0E1A3A
            } else if matches!(
                (seq.root as i32 - 1 + semi as i32).rem_euclid(12),
                1 | 3 | 6 | 8 | 10
            ) {
                0x0A0C16
            } else {
                0x11142A
            };
            f.fill(x, ry, w, ACID_ROLL_ROW_H - 1, bg);
            if lit {
                let c = if s.accent { ACID_ORANGE } else { ACID_GREEN };
                f.fill(x + 1, ry, w - 2, ACID_ROLL_ROW_H - 1, c);
                if s.octave != 0 {
                    let mark = if s.octave > 0 { "^" } else { "v" };
                    f.text(x + w - 9, ry, mark, BLACK);
                }
                if s.slide {
                    // Glide tail into the next column.
                    f.fill(x + w - 2, ry + 2, 4, ACID_ROLL_ROW_H - 5, ACID_CYAN);
                }
            }
            if in_loop {
                spot(
                    spots,
                    x,
                    ry,
                    w,
                    ACID_ROLL_ROW_H,
                    AcidAction::StepNote(k, semi),
                );
            }
        }
        // Note name.
        let name = if in_loop && s.gate {
            note_name(seq.step_note(&s))
        } else if in_loop {
            "...".to_string()
        } else {
            String::new()
        };
        f.text_center(
            x + w / 2,
            ACID_NAME_Y + 1,
            &name,
            if s.accent { ACID_ORANGE } else { LCYAN },
        );
        // Toggles.
        for (row, field) in StepField::ALL.into_iter().enumerate() {
            let ty = ACID_TOGGLE_Y + row as i32 * ACID_TOGGLE_ROW;
            if !in_loop {
                f.fill(x, ty, w, ACID_TOGGLE_H, 0x06070C);
                continue;
            }
            let on = match field {
                StepField::Up => s.gate && s.octave > 0,
                StepField::Down => s.gate && s.octave < 0,
                StepField::Accent => s.gate && s.accent,
                StepField::Slide => s.gate && s.slide,
                StepField::Gate => s.gate,
            };
            let col_on = match field {
                StepField::Up | StepField::Down => ACID_YELLOW,
                StepField::Accent => ACID_ORANGE,
                StepField::Slide => ACID_CYAN,
                StepField::Gate => ACID_GREEN,
            };
            f.fill(x, ty, w, ACID_TOGGLE_H, 0x0C0F20);
            f.rect(
                x,
                ty,
                w,
                ACID_TOGGLE_H,
                if selected { LBLUE } else { 0x1C2038 },
            );
            // LED.
            f.fill(
                x + w / 2 - 6,
                ty + 3,
                12,
                ACID_TOGGLE_H - 6,
                if on { col_on } else { 0x1A1C2C },
            );
            spot(
                spots,
                x,
                ty,
                w,
                ACID_TOGGLE_H,
                AcidAction::StepToggle(k, field),
            );
        }
    }

    // ---- Buttons ----------------------------------------------------------------
    let by = ACID_BUTTONS_Y;
    let mut bx = 4;
    let current = AcidPreset::ALL
        .into_iter()
        .find(|p| have_ins && p.params() == params);
    for p in AcidPreset::ALL {
        let w = 64;
        f.button(
            bx,
            by,
            w,
            14,
            p.label(),
            WHITE,
            0x101030,
            current == Some(p),
        );
        spot(spots, bx, by, w, 14, AcidAction::Preset(p));
        bx += w + 2;
    }
    bx += 6;
    let buttons: [(&str, AcidAction, i32, bool); 5] = [
        ("DEMO", AcidAction::Demo, 48, false),
        ("RANDOM", AcidAction::Randomize, 60, false),
        ("CLEAR", AcidAction::Clear, 52, false),
        ("REC", AcidAction::Record, 40, st.record),
        (
            if eng.playing { "STOP" } else { "PLAY" },
            AcidAction::Play,
            52,
            eng.playing,
        ),
    ];
    for (label, action, w, on) in buttons {
        let fg = if label == "REC" && on { LRED } else { WHITE };
        f.button(bx, by, w, 14, label, fg, 0x101030, on);
        spot(spots, bx, by, w, 14, action);
        bx += w + 2;
    }

    // ---- Knob panel ------------------------------------------------------------------
    let ky = ACID_KNOBS_Y;
    f.fill(0, ky, MAIN_W, ACID_FOOT_Y - ky - 2, 0x0B0D1E);
    f.hline(0, ky, MAIN_W, PANEL_LINE_DIM);
    for (i, p) in AcidParam::ALL.into_iter().enumerate() {
        let cx = knob_cx(i);
        let v = params.get(p);
        let frac = v as f32 / 255.0;
        let selected = st.param == p;
        let label_col = if selected { ACID_YELLOW } else { LGRAY };
        f.text_center(cx, ky + 5, p.label(), label_col);
        draw_knob(
            f,
            cx,
            ACID_KNOB_CY,
            ACID_KNOB_R,
            frac,
            have_ins,
            selected,
            p,
        );
        spot(
            spots,
            cx - ACID_KNOB_R - 4,
            ACID_KNOB_CY - ACID_KNOB_R - 4,
            2 * ACID_KNOB_R + 8,
            2 * ACID_KNOB_R + 8,
            AcidAction::Knob(p),
        );
        let shown = if have_ins {
            params.display(p).trim().to_string()
        } else {
            "--".into()
        };
        f.text_center(
            cx,
            ACID_KNOB_CY + ACID_KNOB_R + 5,
            &shown,
            if have_ins { LCYAN } else { DGRAY },
        );
        // Segmented bar (click sets) with -/+ steppers.
        let bar_w = ACID_KNOB_W - 30;
        let bar_x = cx - bar_w / 2;
        let minus_x = bar_x - 13;
        let plus_x = bar_x + bar_w + 1;
        small_button(f, minus_x, ACID_BAR_Y, 12, "-", false);
        spot(
            spots,
            minus_x,
            ACID_BAR_Y,
            12,
            12,
            AcidAction::KnobStep(p, -1),
        );
        small_button(f, plus_x, ACID_BAR_Y, 12, "+", false);
        spot(
            spots,
            plus_x,
            ACID_BAR_Y,
            12,
            12,
            AcidAction::KnobStep(p, 1),
        );
        f.fill(bar_x, ACID_BAR_Y + 1, bar_w, 10, 0x050A18);
        let seg_w = bar_w as f32 / KNOB_SEGMENTS as f32;
        for sgm in 0..KNOB_SEGMENTS {
            let sx = bar_x + (sgm as f32 * seg_w) as i32;
            let ex = bar_x + ((sgm + 1) as f32 * seg_w) as i32;
            let on = have_ins && (sgm as f32 + 0.5) / KNOB_SEGMENTS as f32 <= frac + 1e-3;
            let c = if on {
                mix(ACID_GREEN, ACID_ORANGE, sgm as f32 / KNOB_SEGMENTS as f32)
            } else {
                0x141A30
            };
            f.fill(sx + 1, ACID_BAR_Y + 3, (ex - sx - 1).max(1), 6, c);
            let value = (((sgm + 1) * 255) / KNOB_SEGMENTS) as u8;
            spot(
                spots,
                sx,
                ACID_BAR_Y,
                (ex - sx).max(1),
                12,
                AcidAction::KnobSet(p, value),
            );
        }
    }

    // ---- Footer: live channel scope + mapping legend -------------------------------
    let fy = ACID_FOOT_Y;
    let fh = STATUS_Y - fy - 2;
    let scope_w = 200;
    f.fill(4, fy, scope_w, fh, SCOPE_BG);
    f.rect(4, fy, scope_w, fh, PANEL_LINE_DIM);
    f.hline(5, fy + fh / 2, scope_w - 2, 0x14243C);
    let mut buf = [0.0f32; 196];
    VisTap::latest(eng.vis.channel(ch), eng.vis.pos, &mut buf);
    let peak = buf.iter().fold(0.0f32, |m, v| m.max(v.abs())).max(0.05);
    let mut prev: Option<(i32, i32)> = None;
    for (i, v) in buf.iter().enumerate() {
        let px = 5 + i as i32;
        let py = fy + fh / 2 - (v / peak * (fh as f32 / 2.0 - 3.0)) as i32;
        if let Some((ox, oy)) = prev {
            f.line(ox, oy, px, py, ACID_GREEN);
        }
        prev = Some((px, py));
    }
    f.text(8, fy + 2, &format!("CH{:02}", ch + 1), DGRAY);
    let lx = scope_w + 14;
    let legend = [
        ("ACCENT", "volume column 40", ACID_ORANGE),
        ("SLIDE", "3xx / vol Fx on the next note", ACID_CYAN),
        ("REST", "=== note-off, empty row", ACID_GREEN),
        ("AUTO", "Oxx cut Qxx reso Nxx env Sxy", ACID_YELLOW),
    ];
    for (k, (name, text, c)) in legend.into_iter().enumerate() {
        let ly = fy + 2 + k as i32 * 10;
        f.text(lx, ly, name, c);
        f.text_lim(
            lx + 56,
            ly,
            text,
            0x8890B0,
            ((MAIN_W - lx - 60) / 8) as usize,
        );
    }
    let gate = match params.gate_rows() {
        Some(r) => format!("GATE {:.0}% ROW", r * 100.0),
        None => "GATE HOLD".to_string(),
    };
    let hint = if have_ins {
        format!(
            "INS {:02X} {}  {}  ROOT {}",
            st.instrument,
            module.instruments[st.instrument as usize - 1].name.trim(),
            gate,
            note_name(seq.root)
        )
    } else {
        "No ACID-1 yet: DEMO, NEW or any edit creates one".to_string()
    };
    f.text_lim(
        lx,
        fy + 44,
        &hint,
        if have_ins { LGRAY } else { ACID_YELLOW },
        ((MAIN_W - lx - 4) / 8) as usize,
    );
}

#[allow(clippy::too_many_arguments)]
fn draw_knob(
    f: &mut Frame,
    cx: i32,
    cy: i32,
    r: i32,
    frac: f32,
    live: bool,
    selected: bool,
    p: AcidParam,
) {
    // LED ring: 270 degrees from bottom-left to bottom-right.
    let dots = 21;
    for d in 0..dots {
        let t = d as f32 / (dots - 1) as f32;
        let ang = (135.0 + t * 270.0f32).to_radians();
        let rx = cx + ((r + 4) as f32 * ang.cos()).round() as i32;
        let ry = cy + ((r + 4) as f32 * ang.sin()).round() as i32;
        let on = live && t <= frac + 1e-3;
        let c = if on {
            mix(ACID_GREEN, ACID_ORANGE, t)
        } else {
            0x1C2034
        };
        f.fill(rx - 1, ry - 1, 2, 2, c);
    }
    // Body.
    let body = if selected { 0x2A2E48 } else { 0x1A1D30 };
    let rim = if selected { ACID_YELLOW } else { 0x3A3F5C };
    for dy in -r..=r {
        let half = ((r * r - dy * dy) as f32).sqrt() as i32;
        let shade = if dy < 0 {
            mix(body, 0x50557A, (-dy) as f32 / r as f32 * 0.4)
        } else {
            body
        };
        f.hline(cx - half, cy + dy, 2 * half + 1, shade);
    }
    // Rim.
    let steps = 64;
    for s in 0..steps {
        let a = s as f32 / steps as f32 * std::f32::consts::TAU;
        f.pixel(
            cx + (r as f32 * a.cos()).round() as i32,
            cy + (r as f32 * a.sin()).round() as i32,
            rim,
        );
    }
    // Pointer.
    let ang = (135.0 + frac * 270.0f32).to_radians();
    let px = cx + ((r - 3) as f32 * ang.cos()).round() as i32;
    let py = cy + ((r - 3) as f32 * ang.sin()).round() as i32;
    let pc = if live { WHITE } else { DGRAY };
    f.line(cx, cy, px, py, pc);
    f.line(cx + 1, cy, px + 1, py, pc);
    if p == AcidParam::Wave {
        // Tiny waveform glyph in the knob cap (the value text says SAW/SQR).
        let c = if live { ACID_YELLOW } else { DGRAY };
        let (y0, y1) = (cy + r - 11, cy + r - 5);
        let x0 = cx - 8;
        if frac >= 0.5 {
            f.line(x0, y1, x0, y0, c);
            f.line(x0, y0, x0 + 8, y0, c);
            f.line(x0 + 8, y0, x0 + 8, y1, c);
            f.line(x0 + 8, y1, x0 + 16, y1, c);
        } else {
            f.line(x0, y1, x0 + 8, y0, c);
            f.line(x0 + 8, y0, x0 + 8, y1, c);
            f.line(x0 + 8, y1, x0 + 16, y0, c);
        }
    }
}

// ---- Status bar / tab / inspector text --------------------------------------

/// Default status-bar hint on the ACID screen.
pub const STATUS_HINT: &str = "Piano keys=note  A acc  L slide  Del rest  F random  Space play";

/// Tab-bar readout.
pub fn tab_info(app: &App, eng: &Engine) -> String {
    let seq = app.acid_seq(eng);
    format!("CH{:02} {}", app.acid.channel + 1, note_name(seq.root))
}

/// Right side of the status bar.
pub fn status_right(app: &App, eng: &Engine) -> String {
    let params = acid_params(&eng.module, app.acid.instrument).unwrap_or_default();
    format!(
        "STEP {:02}/{:02} {} {}{}",
        app.acid.step + 1,
        app.acid.length,
        app.acid.param.label(),
        params.display(app.acid.param).trim(),
        if app.acid.record { " REC" } else { "" }
    )
}

/// Sidebar inspector lines and tips.
pub fn inspector(app: &App, eng: &Engine, info: &mut Vec<String>) -> &'static [&'static str] {
    let seq = app.acid_seq(eng);
    let gated = seq.steps[..seq.length].iter().filter(|s| s.gate).count();
    let accents = seq.steps[..seq.length]
        .iter()
        .filter(|s| s.gate && s.accent)
        .count();
    let slides = seq.steps[..seq.length]
        .iter()
        .filter(|s| s.gate && s.slide)
        .count();
    info.push(format!(
        "CH{:02} INS {} LEN {}",
        app.acid.channel + 1,
        if is_acid(&eng.module, app.acid.instrument) {
            format!("{:02X}", app.acid.instrument)
        } else {
            "--".into()
        },
        seq.length
    ));
    info.push(format!("NOTES {gated} ACC {accents} SLIDE {slides}"));
    info.push(format!("SCALE {}", app.acid.scale.label()));
    &[
        "Accent = volume column 40",
        "Slide = 3xx on the next note",
        "Drag knobs up/down or wheel",
        "Ctrl+Shift+A opens ACID",
        "F1 opens contextual help",
    ]
}
