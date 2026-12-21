//! BEAT screen: a 16-step drum machine grid over ordinary pattern data.
//!
//! The grid is only a friendly view: every step is a C-4 note of a "BT ..."
//! drum instrument on the drum lanes of the current pattern (see
//! [`crate::beat`]). Sounds come from [`crate::drumsynth`]; turning a knob
//! re-renders that voice's sample in the song, so edits are heard live and
//! save, render and export like any other tracker data.

use std::sync::Arc;

use minifb::Key;

use crate::beat::{self, Bar, Genre, GridSpec, StepState, MAX_STEP_LEN, PRESETS, STEPS_PER_BAR};
use crate::drumsynth::{
    self, DrumVoice, VoiceKnobs, DRUM_NOTE, KITS, KNOB_MAX, LANE_COUNT, VOICE_COUNT,
};
use crate::engine::{Engine, PlayMode};
use crate::model::{Module, MAX_CHANNELS};

use super::app::{Action, App, Hotspot};
use super::fb::*;
use super::layout::{CONTENT_Y, MAIN_W, STATUS_Y};

/// Undo label shared by consecutive knob/kit tweaks (coalesced).
const SOUND_UNDO: &str = "BEAT sound";

/// Persistent BEAT screen state (view settings and current sounds).
#[derive(Clone, Debug)]
pub struct BeatState {
    /// Last kit applied (index into `drumsynth::KITS`).
    pub kit: usize,
    /// Current knob settings of every voice.
    pub knobs: [VoiceKnobs; VOICE_COUNT],
    /// Kit-wide sample-rate/bit reduction (0 = clean).
    pub grit: u8,
    /// Selected voice row (keyboard cursor and knob panel).
    pub voice: usize,
    /// Keyboard cursor step on the page.
    pub step: usize,
    /// Focused knob row in the voice panel (last row = kit GRIT).
    pub knob: usize,
    /// Bar page shown while not following playback.
    pub page: usize,
    /// Rows per step (1 = 16th notes at the usual 4 rows per beat).
    pub step_len: usize,
    /// Note delay in ticks on off-beat steps.
    pub swing: u8,
    /// Edits apply to the same step of every bar in the pattern.
    pub link_bars: bool,
    /// Genre used by R / the last RANDOM click.
    pub genre: Genre,
    /// Randomizer state.
    pub seed: u32,
    /// Preferred lane base channel before any drum note exists.
    pub base: Option<usize>,
}

impl Default for BeatState {
    fn default() -> Self {
        let mut knobs = [[0u8; drumsynth::MAX_KNOBS]; VOICE_COUNT];
        for v in DrumVoice::ALL {
            knobs[v.index()] = drumsynth::kit_knobs(0, v);
        }
        BeatState {
            kit: 0,
            knobs,
            grit: KITS[0].grit,
            voice: 0,
            step: 0,
            knob: 0,
            page: 0,
            step_len: 1,
            swing: 0,
            link_bars: true,
            genre: Genre::House,
            seed: 0x2545_F491,
            base: None,
        }
    }
}

impl BeatState {
    pub fn selected_voice(&self) -> DrumVoice {
        DrumVoice::ALL[self.voice % VOICE_COUNT]
    }

    /// Kit whose settings match the current sounds exactly.
    pub fn matching_kit(&self) -> Option<usize> {
        (0..KITS.len()).find(|&k| {
            KITS[k].grit == self.grit
                && DrumVoice::ALL
                    .iter()
                    .all(|v| KITS[k].voices[v.index()] == self.knobs[v.index()])
        })
    }

    pub fn kit_label(&self) -> &'static str {
        match self.matching_kit() {
            Some(k) => KITS[k].name,
            None => "CUSTOM",
        }
    }

    /// Knob rows of the selected voice plus the kit GRIT row.
    pub fn knob_rows(&self) -> usize {
        self.selected_voice().knobs().len() + 1
    }
}

/// Mouse/keyboard commands of the BEAT screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BeatAction {
    /// Click a step: off -> on -> accent -> off.
    Step(usize, usize),
    /// Shift-click a step: toggle the accent.
    Accent(usize, usize),
    /// Select a voice row and audition it.
    Voice(usize),
    /// Audition the selected voice.
    Audition,
    Kit(usize),
    /// Step a knob row of the selected voice (row index, delta).
    Knob(usize, i32),
    /// Set a knob row of the selected voice to a value.
    KnobSet(usize, u8),
    Swing(i32),
    StepLen(i32),
    Page(i32),
    ToggleLink,
    /// Move the drum lanes (and their notes) left/right.
    Lanes(i32),
    Clear,
    ClearVoice,
    Randomize(Genre),
    Preset(usize),
}

/// What the grid currently shows.
#[derive(Clone, Copy, Debug)]
pub struct BeatView {
    pub pat_idx: usize,
    pub rows: usize,
    pub page: usize,
    pub pages: usize,
    /// Step being played on this page, if any.
    pub play_step: Option<usize>,
    pub spec: GridSpec,
    /// Lanes exist and every voice has its instrument.
    pub ready: bool,
    pub following: bool,
    pub speed: u16,
}

/// Compute the grid view for the current app/engine state.
pub fn view(st: &BeatState, selected_order: usize, follow: bool, eng: &Engine) -> BeatView {
    let m = &eng.module;
    let following = follow && eng.playing && !matches!(eng.mode, PlayMode::Jam);
    let pat_idx = if following {
        eng.pattern_index.min(m.patterns.len().saturating_sub(1))
    } else {
        m.pattern_for_order(selected_order.min(m.orders.len().saturating_sub(1)))
    };
    let rows = m.pattern_at(pat_idx).map(|p| p.rows).unwrap_or(64);
    let instruments = beat::find_instruments(m);
    let base = beat::detect_base(m, pat_idx, &instruments)
        .or(st.base)
        .or_else(|| beat::free_base(m))
        .unwrap_or(0)
        .min(MAX_CHANNELS - LANE_COUNT);
    let spec = GridSpec {
        base,
        step_len: st.step_len.clamp(1, MAX_STEP_LEN),
        swing: st.swing,
        instruments,
    };
    let pages = spec.pages(rows);
    let bar_rows = STEPS_PER_BAR * spec.step_len;
    let page = if following {
        (eng.row / bar_rows).min(pages - 1)
    } else {
        st.page.min(pages - 1)
    };
    let play_step = (eng.playing && eng.pattern_index == pat_idx && eng.row / bar_rows == page)
        .then(|| (eng.row % bar_rows) / spec.step_len);
    let ready = base + LANE_COUNT <= m.channels && !instruments.contains(&0);
    BeatView {
        pat_idx,
        rows,
        page,
        pages,
        play_step,
        spec,
        ready,
        following,
        speed: m.speed,
    }
}

fn cycle(state: StepState) -> StepState {
    match state {
        StepState::Off => StepState::On,
        StepState::On => StepState::Accent,
        StepState::Accent => StepState::Off,
    }
}

fn step_len_label(n: usize) -> String {
    match n {
        1 => "1/16".into(),
        2 => "1/8".into(),
        4 => "1/4".into(),
        8 => "1/2".into(),
        n => format!("{n}ROW"),
    }
}

impl App {
    fn beat_view_now(&self) -> BeatView {
        let eng = self.lock();
        view(&self.beat, self.selected_order, self.follow_playback, &eng)
    }

    /// Re-read sounds and swing from the song (on entering the screen).
    pub fn beat_sync(&mut self) {
        let v = self.beat_view_now();
        let eng = self.lock();
        let mut grit = None;
        let mut knobs = self.beat.knobs;
        for voice in DrumVoice::ALL {
            let ins = v.spec.instruments[voice.index()];
            if let Some((k, g)) = beat::stored_settings(&eng.module, ins) {
                knobs[voice.index()] = k;
                grit.get_or_insert(g);
            }
        }
        let has_drums = beat::detect_base(&eng.module, v.pat_idx, &v.spec.instruments).is_some();
        let swing = beat::detect_swing(&eng.module, v.pat_idx, &v.spec);
        drop(eng);
        self.beat.knobs = knobs;
        if let Some(g) = grit {
            self.beat.grit = g;
        }
        if has_drums {
            self.beat.swing = swing.unwrap_or(0);
        }
        if let Some(k) = self.beat.matching_kit() {
            self.beat.kit = k;
        }
    }

    /// Run a grid edit with lane/instrument setup and one undo step.
    fn beat_edit(
        &mut self,
        label: &'static str,
        edit: impl FnOnce(&mut Module, &GridSpec, &BeatView),
    ) -> bool {
        let engine = Arc::clone(&self.engine);
        let mut eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        let mut v = view(&self.beat, self.selected_order, self.follow_playback, &eng);
        let needs_setup = !v.ready;
        let before_module = needs_setup.then(|| eng.module.clone());
        let before_pat = eng.module.patterns.get(v.pat_idx).cloned();
        if needs_setup {
            let mut m = eng.module.clone();
            let setup = beat::ensure_channels(&mut m, v.spec.base).and_then(|_| {
                for voice in DrumVoice::ALL {
                    if v.spec.instruments[voice.index()] == 0 {
                        beat::ensure_instrument(
                            &mut m,
                            voice,
                            &self.beat.knobs[voice.index()],
                            self.beat.grit,
                        )?;
                    }
                }
                Ok(())
            });
            if let Err(e) = setup {
                drop(eng);
                self.set_status(e);
                return false;
            }
            eng.module = m;
            v.spec.instruments = beat::find_instruments(&eng.module);
            v.ready = true;
            self.beat.base = Some(v.spec.base);
        }
        edit(&mut eng.module, &v.spec, &v);
        drop(eng);
        if let Some(m) = before_module {
            self.record_module_undo_labeled(m, label);
        } else if let Some(p) = before_pat {
            self.push_undo_labeled(v.pat_idx, &p, label);
        }
        true
    }

    fn beat_set_step(&mut self, voice: usize, step: usize, accent_click: bool) {
        let voice = voice.min(VOICE_COUNT - 1);
        let step = step.min(STEPS_PER_BAR - 1);
        self.beat.voice = voice;
        self.beat.step = step;
        let v = self.beat_view_now();
        let row = v.spec.row(v.page, step);
        if row >= v.rows {
            self.set_status("That step is past the end of the pattern");
            return;
        }
        let dv = DrumVoice::ALL[voice];
        let current = {
            let eng = self.lock();
            beat::read_step(&eng.module, v.pat_idx, &v.spec, dv, row)
        };
        let next = if accent_click {
            match current {
                StepState::Accent => StepState::On,
                _ => StepState::Accent,
            }
        } else {
            cycle(current)
        };
        let link = self.beat.link_bars;
        self.beat_edit("BEAT step", |m, spec, view| {
            let pages: Vec<usize> = if link {
                (0..view.pages).collect()
            } else {
                vec![view.page]
            };
            for pg in pages {
                let r = spec.row(pg, step);
                if r < view.rows {
                    beat::write_step(m, view.pat_idx, spec, dv, r, next);
                }
            }
        });
        let what = match next {
            StepState::Off => "off",
            StepState::On => "on",
            StepState::Accent => "ACCENT",
        };
        self.set_status(format!(
            "{} step {} {}{}",
            dv.label(),
            step + 1,
            what,
            if link && v.pages > 1 {
                " (all bars)"
            } else {
                ""
            }
        ));
    }

    /// Audition a voice with its current knobs (no song change needed).
    fn beat_audition(&mut self, voice: DrumVoice) {
        let sample = drumsynth::make_sample(voice, &self.beat.knobs[voice.index()], self.beat.grit);
        self.lock().preview_raw_sample(sample, DRUM_NOTE);
    }

    /// Re-render the instruments of `voices` that already exist in the song.
    fn beat_rerender(&mut self, voices: &[DrumVoice], label: &'static str, create: bool) {
        let engine = Arc::clone(&self.engine);
        let mut eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        let existing = beat::find_instruments(&eng.module);
        let touch: Vec<DrumVoice> = voices
            .iter()
            .copied()
            .filter(|v| create || existing[v.index()] != 0)
            .collect();
        if touch.is_empty() {
            return;
        }
        let coalesce = label == SOUND_UNDO
            && self.redo.is_empty()
            && self.undo.last().map(|e| e.label) == Some(SOUND_UNDO);
        let before = (!coalesce).then(|| eng.module.clone());
        let mut err = None;
        for voice in touch {
            if let Err(e) = beat::ensure_instrument(
                &mut eng.module,
                voice,
                &self.beat.knobs[voice.index()],
                self.beat.grit,
            ) {
                err = Some(e);
                break;
            }
        }
        drop(eng);
        if let Some(m) = before {
            self.record_module_undo_labeled(m, label);
        }
        if let Some(e) = err {
            self.set_status(e);
        }
    }

    fn beat_knob(&mut self, row: usize, value: Option<u8>, delta: i32) {
        let voice = self.beat.selected_voice();
        let knobs = voice.knobs();
        self.beat.knob = row.min(knobs.len());
        let (name, new) = if row < knobs.len() {
            let cur = self.beat.knobs[voice.index()][row] as i32;
            let new = value.map(|v| v as i32).unwrap_or(cur + delta);
            let new = new.clamp(0, KNOB_MAX as i32) as u8;
            if new as i32 == cur {
                return;
            }
            self.beat.knobs[voice.index()][row] = new;
            self.beat_rerender(&[voice], SOUND_UNDO, false);
            (knobs[row].label(), new)
        } else {
            let cur = self.beat.grit as i32;
            let new = value.map(|v| v as i32).unwrap_or(cur + delta);
            let new = new.clamp(0, KNOB_MAX as i32) as u8;
            if new as i32 == cur {
                return;
            }
            self.beat.grit = new;
            self.beat_rerender(&DrumVoice::ALL, SOUND_UNDO, false);
            ("GRIT", new)
        };
        self.beat_audition(voice);
        self.set_status(format!("{} {} = {}", voice.label(), name, new));
    }

    fn beat_apply_kit(&mut self, kit: usize) {
        let kit = kit % KITS.len();
        self.beat.kit = kit;
        self.beat.grit = KITS[kit].grit;
        for v in DrumVoice::ALL {
            self.beat.knobs[v.index()] = drumsynth::kit_knobs(kit, v);
        }
        self.beat_rerender(&DrumVoice::ALL, "BEAT kit", true);
        let voice = self.beat.selected_voice();
        self.beat_audition(voice);
        self.set_status(format!("Kit {}: {}", KITS[kit].name, KITS[kit].blurb));
    }

    fn beat_write_bar(&mut self, bar: Bar, label: &'static str) {
        let link = self.beat.link_bars;
        self.beat_edit(label, |m, spec, view| {
            beat::write_bar(m, view.pat_idx, spec, &bar, (!link).then_some(view.page));
        });
    }

    fn beat_set_swing(&mut self, swing: u8) {
        let speed = self.lock().module.speed;
        self.beat.swing = swing.min(beat::max_swing(speed));
        let has_drums = {
            let v = self.beat_view_now();
            let eng = self.lock();
            beat::detect_base(&eng.module, v.pat_idx, &v.spec.instruments).is_some()
        };
        if has_drums {
            self.beat_edit("BEAT swing", |m, spec, view| {
                beat::apply_swing(m, view.pat_idx, spec);
            });
        }
        self.set_status(format!(
            "Swing {} tick{} ({}%) - off-beat steps get ED{:X}",
            self.beat.swing,
            if self.beat.swing == 1 { "" } else { "s" },
            beat::swing_percent(self.beat.swing, speed),
            self.beat.swing
        ));
    }

    /// Move the drum lanes (and the drum notes in every pattern) sideways.
    fn beat_move_lanes(&mut self, delta: i32) {
        let v = self.beat_view_now();
        let old = v.spec.base;
        let new = old as i32 + delta;
        if new < 0 || new as usize + LANE_COUNT > MAX_CHANNELS {
            self.set_status("Drum lanes cannot move further");
            return;
        }
        let new = new as usize;
        let engine = Arc::clone(&self.engine);
        let mut eng = engine.lock().unwrap_or_else(|p| p.into_inner());
        let has_drums = beat::detect_base(&eng.module, v.pat_idx, &v.spec.instruments).is_some();
        if !has_drums {
            drop(eng);
            self.beat.base = Some(new);
            self.set_status(format!(
                "Drum lanes will use CH {:02}-{:02}",
                new + 1,
                new + LANE_COUNT
            ));
            return;
        }
        let mut m = eng.module.clone();
        if let Err(e) = beat::ensure_channels(&mut m, new) {
            drop(eng);
            self.set_status(e);
            return;
        }
        let channels = m.channels;
        let mut ok = true;
        for p in &mut m.patterns {
            let mut moved = Vec::new();
            for row in 0..p.rows {
                for lane in 0..LANE_COUNT {
                    let ch = old + lane;
                    if ch >= channels {
                        continue;
                    }
                    let c = p.get(row, ch, channels);
                    if v.spec.voice_for_instrument(c.instrument).is_some() {
                        moved.push((row, lane, c));
                        p.set(row, ch, channels, crate::model::Cell::default());
                    }
                }
            }
            for (row, lane, c) in moved {
                let ch = new + lane;
                if !p.get(row, ch, channels).is_empty() {
                    ok = false;
                }
                p.set(row, ch, channels, c);
            }
        }
        if !ok {
            drop(eng);
            self.set_status(format!(
                "CH {:02}-{:02} hold other notes - lanes not moved",
                new + 1,
                new + LANE_COUNT
            ));
            return;
        }
        m.modified = true;
        let before = std::mem::replace(&mut eng.module, m);
        drop(eng);
        self.record_module_undo_labeled(before, "BEAT lanes");
        self.beat.base = Some(new);
        self.set_status(format!(
            "Drum lanes moved to CH {:02}-{:02}",
            new + 1,
            new + LANE_COUNT
        ));
    }

    fn beat_toggle_lane(&mut self, solo: bool) {
        let v = self.beat_view_now();
        let ch = v.spec.channel(self.beat.selected_voice());
        if ch >= self.lock().module.channels {
            self.set_status("Add a step first - the drum lanes do not exist yet");
            return;
        }
        self.execute_action(if solo {
            Action::MixerSolo(ch)
        } else {
            Action::MixerMute(ch)
        });
    }

    pub fn beat_action(&mut self, action: BeatAction) {
        match action {
            BeatAction::Step(v, s) => self.beat_set_step(v, s, false),
            BeatAction::Accent(v, s) => self.beat_set_step(v, s, true),
            BeatAction::Voice(v) => {
                self.beat.voice = v.min(VOICE_COUNT - 1);
                self.beat.knob = self.beat.knob.min(self.beat.knob_rows() - 1);
                let voice = self.beat.selected_voice();
                // Point the instrument editors (F3/F4) at the voice too.
                let ins = beat::find_instruments(&self.lock().module)[voice.index()];
                if ins != 0 {
                    self.selected_instrument = ins;
                    self.selected_sample = 0;
                }
                self.beat_audition(voice);
                self.set_status(format!(
                    "{} selected - {}",
                    voice.label(),
                    voice.instrument_name()
                ));
            }
            BeatAction::Audition => {
                let voice = self.beat.selected_voice();
                self.beat_audition(voice);
            }
            BeatAction::Kit(k) => self.beat_apply_kit(k),
            BeatAction::Knob(row, d) => self.beat_knob(row, None, d),
            BeatAction::KnobSet(row, val) => {
                // Clicking the lit top segment steps down by one.
                let voice = self.beat.selected_voice();
                let cur = if row < voice.knobs().len() {
                    self.beat.knobs[voice.index()][row]
                } else {
                    self.beat.grit
                };
                let val = if cur == val {
                    val.saturating_sub(1)
                } else {
                    val
                };
                self.beat_knob(row, Some(val), 0);
            }
            BeatAction::Swing(d) => {
                let s = (self.beat.swing as i32 + d).clamp(0, beat::MAX_SWING as i32) as u8;
                self.beat_set_swing(s);
            }
            BeatAction::StepLen(d) => {
                self.beat.step_len =
                    (self.beat.step_len as i32 + d).clamp(1, MAX_STEP_LEN as i32) as usize;
                self.beat.page = 0;
                self.set_status(format!(
                    "Step length {} row{} ({})",
                    self.beat.step_len,
                    if self.beat.step_len == 1 { "" } else { "s" },
                    step_len_label(self.beat.step_len)
                ));
            }
            BeatAction::Page(d) => {
                let v = self.beat_view_now();
                if v.following {
                    self.follow_playback = false;
                }
                self.beat.page = (v.page as i32 + d).rem_euclid(v.pages as i32) as usize;
                self.set_status(format!("Bar {}/{}", self.beat.page + 1, v.pages));
            }
            BeatAction::ToggleLink => {
                self.beat.link_bars = !self.beat.link_bars;
                self.set_status(if self.beat.link_bars {
                    "ALL BARS: edits repeat in every bar of the pattern"
                } else {
                    "ALL BARS off: edits change only the bar shown"
                });
            }
            BeatAction::Lanes(d) => self.beat_move_lanes(d),
            BeatAction::Clear => {
                let link = self.beat.link_bars;
                self.beat_edit("BEAT clear", |m, spec, view| {
                    beat::clear(m, view.pat_idx, spec, None, (!link).then_some(view.page));
                });
                self.set_status(if link {
                    "Cleared all drum steps in this pattern"
                } else {
                    "Cleared the drum steps of this bar"
                });
            }
            BeatAction::ClearVoice => {
                let link = self.beat.link_bars;
                let voice = self.beat.selected_voice();
                self.beat_edit("BEAT clear row", |m, spec, view| {
                    beat::clear(
                        m,
                        view.pat_idx,
                        spec,
                        Some(voice),
                        (!link).then_some(view.page),
                    );
                });
                self.set_status(format!("Cleared {}", voice.label()));
            }
            BeatAction::Randomize(g) => {
                self.beat.genre = g;
                let bar = beat::randomize(g, &mut self.beat.seed);
                self.beat_write_bar(bar, "BEAT randomize");
                let speed = self.lock().module.speed;
                self.beat_set_swing(g.swing().min(beat::max_swing(speed)));
                self.set_status(format!(
                    "Random {} beat - press R again for another take",
                    g.label()
                ));
            }
            BeatAction::Preset(i) => {
                let i = i % PRESETS.len();
                self.beat_write_bar(beat::preset_bar(i), "BEAT preset");
                self.beat_set_swing(PRESETS[i].swing);
                self.set_status(format!("Preset {} loaded", PRESETS[i].name));
            }
        }
    }

    /// Keyboard handling on the BEAT screen.
    pub fn handle_beat_key(&mut self, key: Key, shift: bool, ctrl: bool) {
        if ctrl {
            return;
        }
        let n = VOICE_COUNT;
        match key {
            Key::Up => self.beat.voice = (self.beat.voice + n - 1) % n,
            Key::Down => self.beat.voice = (self.beat.voice + 1) % n,
            Key::Left => self.beat.step = (self.beat.step + STEPS_PER_BAR - 1) % STEPS_PER_BAR,
            Key::Right => self.beat.step = (self.beat.step + 1) % STEPS_PER_BAR,
            Key::Space => self.beat_action(BeatAction::Step(self.beat.voice, self.beat.step)),
            Key::A => self.beat_action(BeatAction::Accent(self.beat.voice, self.beat.step)),
            Key::Enter | Key::NumPadEnter => self.beat_action(BeatAction::Audition),
            Key::PageUp => self.beat_action(BeatAction::Page(-1)),
            Key::PageDown => self.beat_action(BeatAction::Page(1)),
            Key::M => self.beat_toggle_lane(false),
            Key::S => self.beat_toggle_lane(true),
            Key::Tab => {
                let rows = self.beat.knob_rows();
                self.beat.knob = if shift {
                    (self.beat.knob + rows - 1) % rows
                } else {
                    (self.beat.knob + 1) % rows
                };
            }
            Key::Minus | Key::NumPadMinus => self.beat_action(BeatAction::Knob(self.beat.knob, -1)),
            Key::Equal | Key::NumPadPlus => self.beat_action(BeatAction::Knob(self.beat.knob, 1)),
            Key::K => {
                let k = (self.beat.kit as i32 + if shift { -1 } else { 1 })
                    .rem_euclid(KITS.len() as i32) as usize;
                self.beat_action(BeatAction::Kit(k));
            }
            Key::LeftBracket => self.beat_action(BeatAction::Swing(-1)),
            Key::RightBracket => self.beat_action(BeatAction::Swing(1)),
            Key::Comma => self.beat_action(BeatAction::StepLen(-1)),
            Key::Period => self.beat_action(BeatAction::StepLen(1)),
            Key::L => self.beat_action(BeatAction::ToggleLink),
            Key::R => self.beat_action(BeatAction::Randomize(self.beat.genre)),
            Key::G => {
                let i = Genre::ALL
                    .iter()
                    .position(|&g| g == self.beat.genre)
                    .unwrap_or(0);
                let g = Genre::ALL
                    [(i + if shift { Genre::ALL.len() - 1 } else { 1 }) % Genre::ALL.len()];
                self.beat.genre = g;
                self.set_status(format!("Randomize style: {} (press R)", g.label()));
            }
            Key::Delete | Key::Backspace => self.beat_action(if shift {
                BeatAction::Clear
            } else {
                BeatAction::ClearVoice
            }),
            _ => {
                let digit = match key {
                    Key::Key1 | Key::NumPad1 => Some(0),
                    Key::Key2 | Key::NumPad2 => Some(1),
                    Key::Key3 | Key::NumPad3 => Some(2),
                    Key::Key4 | Key::NumPad4 => Some(3),
                    Key::Key5 | Key::NumPad5 => Some(4),
                    Key::Key6 | Key::NumPad6 => Some(5),
                    _ => None,
                };
                if let Some(d) = digit {
                    self.beat_action(BeatAction::Preset(d));
                }
            }
        }
        self.beat.knob = self.beat.knob.min(self.beat.knob_rows() - 1);
    }
}

// ---------------------------------------------------------------------------
// Drawing
// ---------------------------------------------------------------------------

/// Row colours per voice.
const VOICE_COLORS: [u32; VOICE_COUNT] = [
    0xFF5A5A, 0xFF9F45, 0xFFE15A, 0x55E6FF, 0x55A8FF, 0xB98CFF, 0xE08CFF, 0x7CFF8A, 0xFF6EC8,
    0xDDE4FF,
];

pub const BEAT_BAR1_Y: i32 = CONTENT_Y + 2;
pub const BEAT_BAR2_Y: i32 = CONTENT_Y + 17;
pub const BEAT_GRID_Y: i32 = CONTENT_Y + 32;
pub const BEAT_ROW_Y0: i32 = BEAT_GRID_Y + 20;
pub const BEAT_ROW_H: i32 = 16;
pub const BEAT_STEP_X0: i32 = 98;
pub const BEAT_STEP_PITCH: i32 = 36;
pub const BEAT_STEP_W: i32 = 33;
pub const BEAT_GRID_H: i32 = 20 + VOICE_COUNT as i32 * BEAT_ROW_H + 4;
pub const BEAT_BOTTOM_Y: i32 = BEAT_GRID_Y + BEAT_GRID_H + 2;
pub const BEAT_VOICE_W: i32 = 372;

/// Left x of a step cell.
pub fn step_x(step: usize) -> i32 {
    BEAT_STEP_X0 + step as i32 * BEAT_STEP_PITCH + (step / 4) as i32 * 3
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

fn spot(spots: &mut Vec<Hotspot>, x: i32, y: i32, w: i32, h: i32, a: BeatAction) {
    spots.push(Hotspot {
        x,
        y,
        w,
        h,
        action: Action::Beat(a),
    });
}

/// Draw the BEAT screen.
pub fn draw(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let st = &app.beat;
    let v = view(st, app.selected_order, app.follow_playback, eng);
    f.fill(0, CONTENT_Y, MAIN_W, STATUS_Y - CONTENT_Y, PANEL_BG);
    draw_toolbar(f, app, eng, &v, spots);
    draw_grid(f, app, eng, &v, spots);
    draw_voice_panel(f, app, eng, &v, spots);
    draw_pattern_panel(f, app, &v, spots);
}

#[allow(clippy::too_many_arguments)]
fn label_button(
    f: &mut Frame,
    spots: &mut Vec<Hotspot>,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    active: bool,
    a: BeatAction,
) {
    f.button(x, y, w, 13, label, LGRAY, 0x000028, active);
    spot(spots, x, y, w, 13, a);
}

fn draw_toolbar(f: &mut Frame, app: &App, eng: &Engine, v: &BeatView, spots: &mut Vec<Hotspot>) {
    let st = &app.beat;
    let y = BEAT_BAR1_Y;
    f.text(4, y + 3, "KIT", YELLOW);
    let kit = st.matching_kit();
    for (i, k) in KITS.iter().enumerate() {
        let x = 32 + i as i32 * 62;
        label_button(
            f,
            spots,
            x,
            y,
            60,
            k.name,
            kit == Some(i),
            BeatAction::Kit(i),
        );
    }
    // Swing.
    let sx = 346;
    f.text(sx, y + 3, "SWING", YELLOW);
    label_button(f, spots, sx + 42, y, 13, "-", false, BeatAction::Swing(-1));
    let sw = format!(
        "{}T{:>3}%",
        st.swing.min(beat::max_swing(v.speed)),
        beat::swing_percent(st.swing.min(beat::max_swing(v.speed)), v.speed)
    );
    f.fill(sx + 57, y, 58, 13, 0x050A18);
    f.text(
        sx + 59,
        y + 3,
        &sw,
        if st.swing > 0 { LCYAN } else { LGRAY },
    );
    label_button(f, spots, sx + 117, y, 13, "+", false, BeatAction::Swing(1));
    // Step length.
    let lx = sx + 136;
    f.text(lx, y + 3, "STEP", YELLOW);
    label_button(
        f,
        spots,
        lx + 34,
        y,
        13,
        "-",
        false,
        BeatAction::StepLen(-1),
    );
    f.fill(lx + 49, y, 42, 13, 0x050A18);
    f.text(lx + 51, y + 3, &step_len_label(v.spec.step_len), LCYAN);
    label_button(f, spots, lx + 93, y, 13, "+", false, BeatAction::StepLen(1));
    // Transport.
    let px = MAIN_W - 4 - 40;
    let playing = eng.playing;
    f.button(
        px,
        y,
        40,
        13,
        if playing { "STOP" } else { "PLAY" },
        LGRAY,
        0x000028,
        playing,
    );
    spots.push(Hotspot {
        x: px,
        y,
        w: 40,
        h: 13,
        action: if playing {
            Action::Stop
        } else {
            Action::PlayPattern
        },
    });

    // Second row: bar paging, link, lanes, clear.
    let y = BEAT_BAR2_Y;
    f.text(4, y + 3, "BAR", YELLOW);
    label_button(f, spots, 32, y, 13, "<", false, BeatAction::Page(-1));
    f.fill(47, y, 42, 13, 0x050A18);
    f.text(
        49,
        y + 3,
        &format!("{}/{}", v.page + 1, v.pages),
        if v.following { LGREEN } else { LCYAN },
    );
    label_button(f, spots, 91, y, 13, ">", false, BeatAction::Page(1));
    label_button(
        f,
        spots,
        110,
        y,
        72,
        "ALL BARS",
        st.link_bars,
        BeatAction::ToggleLink,
    );
    f.text(190, y + 3, "LANES", YELLOW);
    label_button(f, spots, 232, y, 13, "<", false, BeatAction::Lanes(-1));
    f.fill(247, y, 58, 13, 0x050A18);
    f.text(
        249,
        y + 3,
        &format!("{:02}-{:02}", v.spec.base + 1, v.spec.base + LANE_COUNT),
        if v.ready { LCYAN } else { DGRAY },
    );
    label_button(f, spots, 307, y, 13, ">", false, BeatAction::Lanes(1));
    let info = format!(
        "PAT {:02X}  {} ROWS  {}",
        v.pat_idx,
        v.rows,
        if v.following {
            "FOLLOW"
        } else if v.ready {
            "EDIT"
        } else {
            "NEW LANES"
        }
    );
    f.text(330, y + 3, &info, if v.ready { LGRAY } else { DGRAY });
    let cx = MAIN_W - 4 - 64 - 2 - 64;
    label_button(
        f,
        spots,
        cx,
        y,
        64,
        "CLR ROW",
        false,
        BeatAction::ClearVoice,
    );
    label_button(f, spots, cx + 66, y, 64, "CLEAR", false, BeatAction::Clear);
}

fn draw_grid(f: &mut Frame, app: &App, eng: &Engine, v: &BeatView, spots: &mut Vec<Hotspot>) {
    let st = &app.beat;
    let gy = BEAT_GRID_Y;
    let title = format!("BEAT LAB  {}  KIT {}", "16 STEPS", st.kit_label());
    f.panel(0, gy, MAIN_W, BEAT_GRID_H, &title, YELLOW);
    f.text(
        MAIN_W - 4 - 37 * 8,
        gy,
        "click=on/accent/off  shift=accent",
        DGRAY,
    );
    // Step numbers and beat markers.
    let hy = gy + 10;
    f.text(6, hy, "VOICE", DGRAY);
    f.text(66, hy, "M", DGRAY);
    f.text(82, hy, "S", DGRAY);
    for s in 0..STEPS_PER_BAR {
        let x = step_x(s);
        let row = v.spec.row(v.page, s);
        let col = if v.play_step == Some(s) {
            WHITE
        } else if row >= v.rows {
            0x202838
        } else if s % 4 == 0 {
            YELLOW
        } else {
            LGRAY
        };
        let label = format!("{}", s + 1);
        f.text(
            x + (BEAT_STEP_W - label.len() as i32 * 8) / 2,
            hy,
            &label,
            col,
        );
    }
    let channels = eng.module.channels;
    let any_solo = eng.solo.iter().take(channels).any(|&s| s);
    for voice in DrumVoice::ALL {
        let vi = voice.index();
        let y = BEAT_ROW_Y0 + vi as i32 * BEAT_ROW_H;
        let color = VOICE_COLORS[vi];
        let selected = vi == st.voice;
        let ch = v.spec.channel(voice);
        let lane_ok = ch < channels;
        let muted = lane_ok && eng.mute[ch];
        let solo = lane_ok && eng.solo[ch];
        let silent = lane_ok && (muted || (any_solo && !solo));
        if selected {
            f.fill(2, y - 1, MAIN_W - 4, BEAT_ROW_H, 0x0A1430);
        }
        // Voice label (click = select + audition).
        let active = lane_ok
            && eng.playing
            && eng.channel_is_active(ch)
            && eng.channel_instrument(ch) == v.spec.instruments[vi]
            && v.spec.instruments[vi] != 0;
        let lc = if silent {
            mix(color, BLACK, 0.6)
        } else if active {
            WHITE
        } else {
            color
        };
        f.fill(4, y + 1, 4, 11, if active { WHITE } else { lc });
        f.text(12, y + 3, voice.label(), lc);
        spot(spots, 2, y, 58, 14, BeatAction::Voice(vi));
        // Mute / solo (the lane's mixer channel).
        f.button(62, y, 15, 14, "M", LGRAY, 0x000028, muted);
        f.button(78, y, 15, 14, "S", LGRAY, 0x000028, solo);
        if lane_ok {
            spots.push(Hotspot {
                x: 62,
                y,
                w: 15,
                h: 14,
                action: Action::MixerMute(ch),
            });
            spots.push(Hotspot {
                x: 78,
                y,
                w: 15,
                h: 14,
                action: Action::MixerSolo(ch),
            });
        }
        for s in 0..STEPS_PER_BAR {
            let x = step_x(s);
            let row = v.spec.row(v.page, s);
            let cy = y + 1;
            if row >= v.rows {
                f.fill(x, cy, BEAT_STEP_W, 12, 0x05070E);
                continue;
            }
            let state = beat::read_step(&eng.module, v.pat_idx, &v.spec, voice, row);
            let playing_here = v.play_step == Some(s);
            let base_bg = if s % 4 == 0 { 0x1A2246 } else { 0x111833 };
            let bg = if playing_here {
                mix(base_bg, WHITE, 0.25)
            } else {
                base_bg
            };
            let fill = match state {
                StepState::Off => bg,
                StepState::On => {
                    let c = mix(color, BLACK, 0.25);
                    if silent {
                        mix(c, BLACK, 0.6)
                    } else {
                        c
                    }
                }
                StepState::Accent => {
                    if silent {
                        mix(color, BLACK, 0.5)
                    } else {
                        mix(color, WHITE, 0.25)
                    }
                }
            };
            f.fill(x, cy, BEAT_STEP_W, 12, fill);
            if state == StepState::Accent {
                f.fill(x + 2, cy + 2, BEAT_STEP_W - 4, 2, WHITE);
                f.fill(x + 2, cy + 8, BEAT_STEP_W - 4, 2, mix(color, BLACK, 0.4));
            } else if state == StepState::On {
                f.hline(x, cy, BEAT_STEP_W, mix(color, WHITE, 0.3));
            } else {
                f.hline(x, cy + 11, BEAT_STEP_W, 0x0A0F22);
            }
            if playing_here && state.is_on() && !silent {
                f.rect(x - 1, cy - 1, BEAT_STEP_W + 2, 14, WHITE);
            }
            if selected && s == st.step {
                f.rect(x, cy, BEAT_STEP_W, 12, YELLOW);
            }
            spot(spots, x, cy, BEAT_STEP_W, 12, BeatAction::Step(vi, s));
        }
    }
    // Playhead marker under the grid.
    if let Some(s) = v.play_step {
        let x = step_x(s);
        let py = BEAT_ROW_Y0 + VOICE_COUNT as i32 * BEAT_ROW_H;
        f.fill(x, py, BEAT_STEP_W, 2, LRED);
    }
}

#[allow(clippy::too_many_arguments)]
fn knob_row(
    f: &mut Frame,
    spots: &mut Vec<Hotspot>,
    x: i32,
    y: i32,
    w: i32,
    label: &str,
    value: u8,
    row: usize,
    focused: bool,
) {
    let fg = if focused { YELLOW } else { LGRAY };
    if focused {
        f.fill(x + 2, y - 1, w - 4, 14, 0x0A1430);
    }
    f.text(x + 5, y + 2, label, fg);
    let bar_x = x + 5 + 6 * 8 + 18;
    let bar_w = w - (bar_x - x) - 4 - 16 - 24;
    label_button(
        f,
        spots,
        bar_x - 16,
        y,
        13,
        "-",
        false,
        BeatAction::Knob(row, -1),
    );
    f.fill(bar_x, y + 1, bar_w, 11, 0x050A18);
    let segs = KNOB_MAX as i32;
    let sw = bar_w / segs;
    for s in 0..segs {
        let on = s < value as i32;
        let c = if on {
            mix(0x40D0FF, 0xFF60E0, s as f32 / segs as f32)
        } else {
            0x101830
        };
        f.fill(bar_x + s * sw + 1, y + 3, sw - 2, 7, c);
        spot(
            spots,
            bar_x + s * sw,
            y,
            sw,
            13,
            BeatAction::KnobSet(row, (s + 1) as u8),
        );
    }
    let plus_x = bar_x + bar_w + 3;
    label_button(
        f,
        spots,
        plus_x,
        y,
        13,
        "+",
        false,
        BeatAction::Knob(row, 1),
    );
    f.text(
        plus_x + 17,
        y + 2,
        &format!("{value:2}"),
        if focused { YELLOW } else { LCYAN },
    );
}

fn draw_voice_panel(
    f: &mut Frame,
    app: &App,
    eng: &Engine,
    v: &BeatView,
    spots: &mut Vec<Hotspot>,
) {
    let st = &app.beat;
    let voice = st.selected_voice();
    let (x, y) = (0, BEAT_BOTTOM_Y);
    let (w, h) = (BEAT_VOICE_W, STATUS_Y - 2 - BEAT_BOTTOM_Y);
    let title = format!("VOICE {}", voice.label());
    f.panel(x, y, w, h, &title, YELLOW);
    let ins = v.spec.instruments[voice.index()];
    let ch = v.spec.channel(voice);
    let where_ = if ins != 0 {
        format!("INS {:02X}  CH {:02}", ins, ch + 1)
    } else {
        "not in song yet".to_string()
    };
    f.text(x + w - 4 - where_.len() as i32 * 8, y, &where_, DGRAY);
    let knobs = voice.knobs();
    let mut ry = y + 13;
    for (i, k) in knobs.iter().enumerate() {
        knob_row(
            f,
            spots,
            x,
            ry,
            w,
            k.label(),
            st.knobs[voice.index()][i],
            i,
            st.knob == i,
        );
        ry += 15;
    }
    // Kit-wide grit.
    knob_row(
        f,
        spots,
        x,
        ry,
        w,
        "GRIT",
        st.grit,
        knobs.len(),
        st.knob == knobs.len(),
    );
    ry += 15;
    let hint = if st.knob < knobs.len() {
        format!("{}: {}", knobs[st.knob].label(), knobs[st.knob].hint())
    } else {
        "GRIT: lo-fi crunch for the whole kit".to_string()
    };
    let by = y + h - 17;
    f.text_lim(
        x + 6,
        ry.max(by - 12) + 1,
        &hint,
        0x6688AA,
        ((w - 12) / 8) as usize,
    );
    label_button(f, spots, x + 4, by, 72, "PLAY", false, BeatAction::Audition);
    let len = eng
        .module
        .instrument(ins)
        .and_then(|i| i.samples.first())
        .map(|s| s.data.len())
        .unwrap_or(0);
    let info = if len > 0 {
        format!(
            "{} ms  {}",
            (len as f32 * 1000.0 / drumsynth::DRUM_RATE) as u32,
            voice.instrument_name()
        )
    } else {
        "Tab knob  -/+ adjust".to_string()
    };
    f.text_lim(x + 82, by + 3, &info, LGRAY, ((w - 86) / 8) as usize);
}

fn draw_pattern_panel(f: &mut Frame, app: &App, v: &BeatView, spots: &mut Vec<Hotspot>) {
    let st = &app.beat;
    let x = BEAT_VOICE_W + 2;
    let y = BEAT_BOTTOM_Y;
    let w = MAIN_W - x;
    let h = STATUS_Y - 2 - y;
    f.panel(x, y, w, h, "PATTERNS", YELLOW);
    f.text(x + 6, y + 13, "PRESETS  1-6", LCYAN);
    let bw = (w - 12 - 4) / 3;
    for (i, p) in PRESETS.iter().enumerate() {
        let bx = x + 6 + (i % 3) as i32 * (bw + 2);
        let by = y + 24 + (i / 3) as i32 * 15;
        label_button(f, spots, bx, by, bw, p.name, false, BeatAction::Preset(i));
    }
    f.text(x + 6, y + 58, "RANDOMIZE  R", LCYAN);
    let gw = (w - 12 - 2) / 2;
    for (i, g) in Genre::ALL.iter().enumerate() {
        let bx = x + 6 + (i % 2) as i32 * (gw + 2);
        let by = y + 69 + (i / 2) as i32 * 15;
        label_button(
            f,
            spots,
            bx,
            by,
            gw,
            g.label(),
            st.genre == *g,
            BeatAction::Randomize(*g),
        );
    }
    let lines = [
        format!(
            "Each hit: C-4 on CH {:02}-{:02}",
            v.spec.base + 1,
            v.spec.base + LANE_COUNT
        ),
        "Accent = vol 40  Swing = EDx".to_string(),
    ];
    for (i, l) in lines.iter().enumerate() {
        f.text_lim(
            x + 6,
            y + 104 + i as i32 * 10,
            l,
            0x6688AA,
            ((w - 12) / 8) as usize,
        );
    }
}

/// Short info for the tab bar.
pub fn tab_info(app: &App, eng: &Engine) -> String {
    let v = view(&app.beat, app.selected_order, app.follow_playback, eng);
    format!("P{:02X} BAR {}/{}", v.pat_idx, v.page + 1, v.pages)
}

/// Right side of the status bar.
pub fn status_right(app: &App, eng: &Engine) -> String {
    let v = view(&app.beat, app.selected_order, app.follow_playback, eng);
    let sw = app.beat.swing.min(beat::max_swing(v.speed));
    format!(
        "KIT {} SW {}% STEP {}",
        app.beat.kit_label(),
        beat::swing_percent(sw, v.speed),
        step_len_label(v.spec.step_len)
    )
}

/// Inspector lines for the sidebar.
pub fn inspector_lines(app: &App, eng: &Engine) -> Vec<String> {
    let v = view(&app.beat, app.selected_order, app.follow_playback, eng);
    vec![
        format!("KIT {}  GRIT {}", app.beat.kit_label(), app.beat.grit),
        format!(
            "LANES CH {:02}-{:02}  BAR {}/{}",
            v.spec.base + 1,
            v.spec.base + LANE_COUNT,
            v.page + 1,
            v.pages
        ),
        format!(
            "STEP {} ROW  SWING ED{:X}",
            v.spec.step_len,
            app.beat.swing.min(beat::max_swing(v.speed))
        ),
    ]
}

/// Inspector tips.
pub const INSPECTOR_TIPS: &[&str] = &[
    "Click step: on, accent, off",
    "Shift+click toggles accent",
    "Space toggle  A accent",
    "1-6 presets  R randomize",
    "Ctrl+Shift+B opens BEAT",
];

/// Default status bar hint.
pub const STATUS_HINT: &str = "Space step  A accent  R random  1-6 presets  K kit  F6 play";
