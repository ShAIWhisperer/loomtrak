//! UI-level tests for the Acid Lab screen and the ACID-1 live synth:
//! shortcut, step grid, knobs, randomize, persistence and XM bounce.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use loomtrak::demo::build_demo_song;
use loomtrak::engine::Engine;
use loomtrak::livesynth::acid_seq::AcidSeq;
use loomtrak::livesynth::{AcidParam, SynthPatch, ACCENT_VOLUME_COLUMN};
use loomtrak::model::*;
use loomtrak::ui::acid_lab::{knob_cx, AcidAction, StepField, ACID_KNOB_CY};
use loomtrak::ui::app::*;
use loomtrak::ui::context_help::HelpTarget;
use loomtrak::ui::render;
use minifb::Key;

// Same helpers as tests/ui_tests.rs.
fn make_app(module: Module) -> App {
    let engine = Arc::new(Mutex::new(Engine::new(module, 44100)));
    App::new(engine, false, "test".into(), None)
}

fn temp_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("loomtrak_acid_{}_{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn click_spot(app: &mut App, action: Action) -> bool {
    let (_, spots) = {
        let eng = app.lock();
        render::render(app, &eng)
    };
    app.hotspots = spots;
    if let Some(h) = app.hotspots.iter().find(|h| h.action == action) {
        let (x, y) = (h.x + h.w / 2, h.y + h.h / 2);
        app.handle_mouse(x, y, true, false, None);
        app.handle_mouse(x, y, false, false, None);
        return true;
    }
    false
}

fn acid(a: AcidAction) -> Action {
    Action::Acid(a)
}

fn seq(app: &App) -> AcidSeq {
    let eng = app.lock();
    app.acid_seq(&eng)
}

fn status(app: &App) -> String {
    app.status.as_ref().map(|s| s.0.clone()).unwrap_or_default()
}

fn acid_params(app: &App) -> loomtrak::livesynth::AcidParams {
    let eng = app.lock();
    let ins = &eng.module.instruments[app.acid.instrument as usize - 1];
    *ins.synth
        .as_ref()
        .and_then(|p| p.acid())
        .expect("ACID-1 instrument")
}

fn render_frames(app: &App, frames: usize) -> f32 {
    let mut eng = app.lock();
    let mut buf = vec![0.0f32; frames * 2];
    eng.render(&mut buf);
    buf.iter().map(|s| s.abs()).fold(0.0, f32::max)
}

#[test]
fn ctrl_shift_a_opens_acid_lab_and_tab_is_listed() {
    let mut app = make_app(build_demo_song());
    app.handle_keys(&[Key::A], true, true);
    assert_eq!(app.screen, Screen::Acid);
    assert!(app.acid.entered);
    // The ACID tab exists and switches back to it.
    app.execute_action(Action::Tab(Screen::Pattern));
    assert!(click_spot(&mut app, Action::Tab(Screen::Acid)));
    assert_eq!(app.screen, Screen::Acid);
    // F1 explains this screen.
    app.handle_keys(&[Key::F1], false, false);
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::Acid)
    );
}

#[test]
fn demo_writes_an_acid_line_on_a_new_channel_and_plays_it() {
    let mut app = make_app(build_demo_song());
    let channels_before = app.lock().module.channels;
    app.handle_keys(&[Key::A], true, true);
    assert!(click_spot(&mut app, acid(AcidAction::Demo)));
    let (channels, ins) = {
        let eng = app.lock();
        (eng.module.channels, app.acid.instrument)
    };
    // The demo song uses every channel: the lab adds one instead of
    // writing over an existing part.
    assert_eq!(channels, channels_before + 1);
    assert_eq!(app.acid.channel, channels_before);
    assert!(ins > 0);
    {
        let eng = app.lock();
        assert!(eng.module.instruments[ins as usize - 1].is_synth());
        let p = &eng.module.patterns[app.current_pattern_index(&eng.module)];
        let notes = (0..p.rows)
            .filter(|&r| p.get(r, app.acid.channel, channels).instrument == ins)
            .count();
        assert!(notes >= 16, "demo line tiled over the pattern: {notes}");
        assert!((0..p.rows).any(|r| p.get(r, app.acid.channel, channels).effect == 0x18));
    }
    let s = seq(&app);
    assert!(s.steps[..16].iter().any(|st| st.gate && st.accent));
    assert!(s.steps[..16].iter().any(|st| st.gate && st.slide));
    // Demo started pattern playback: the synth voice runs through the mixer.
    assert!(app.lock().playing);
    let peak = render_frames(&app, 44100 / 2);
    assert!(peak > 0.05, "synth audible: {peak}");
    // Rendering the screen (with live scope) works.
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert!(!frame.px.is_empty());
    assert!(spots
        .iter()
        .any(|h| h.action == acid(AcidAction::Randomize)));
}

#[test]
fn grid_clicks_edit_notes_accents_slides_and_rests() {
    let mut app = make_app(Module::new(4));
    app.handle_keys(&[Key::A], true, true);
    // Clicking a piano-roll cell creates ACID-1 and writes the note.
    assert!(click_spot(&mut app, acid(AcidAction::StepNote(0, 7))));
    assert!(app.acid.instrument > 0);
    let s = seq(&app);
    assert!(s.steps[0].gate);
    assert_eq!(s.steps[0].semitone, 7);
    let ch = app.acid.channel;
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, ch, 4);
        assert_eq!(cell.note, s.root + 7);
        assert_eq!(cell.instrument, app.acid.instrument);
    }
    // Accent -> volume column 40.
    assert!(click_spot(
        &mut app,
        acid(AcidAction::StepToggle(0, StepField::Accent))
    ));
    assert_eq!(
        app.lock().module.patterns[0].get(0, ch, 4).volume,
        ACCENT_VOLUME_COLUMN
    );
    // Slide on step 0 -> tone portamento on the note it glides into.
    assert!(click_spot(&mut app, acid(AcidAction::StepNote(1, 3))));
    assert!(click_spot(
        &mut app,
        acid(AcidAction::StepToggle(0, StepField::Slide))
    ));
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(1, ch, 4);
        assert!(cell.effect == 0x03 || cell.volume >> 4 == 0xF, "{cell:?}");
    }
    assert!(seq(&app).steps[0].slide);
    // Slide into a rest is a tie: a note-less slide marker, then note-off.
    assert!(click_spot(
        &mut app,
        acid(AcidAction::StepToggle(1, StepField::Slide))
    ));
    {
        let eng = app.lock();
        let tie = eng.module.patterns[0].get(2, ch, 4);
        assert_eq!(tie.note, 0);
        assert_eq!(tie.effect, 0x03);
        assert_eq!(eng.module.patterns[0].get(3, ch, 4).note, NOTE_OFF);
    }
    assert!(seq(&app).steps[1].slide);
    // Octave up.
    assert!(click_spot(
        &mut app,
        acid(AcidAction::StepToggle(1, StepField::Up))
    ));
    assert_eq!(seq(&app).steps[1].octave, 1);
    // Gate off -> rest (note-off after a gated step).
    assert!(click_spot(
        &mut app,
        acid(AcidAction::StepToggle(1, StepField::Gate))
    ));
    assert!(!seq(&app).steps[1].gate);
    {
        // Step 0 still slides, so step 1 becomes a tie and step 2 the release.
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(1, ch, 4).note, 0);
        assert_eq!(eng.module.patterns[0].get(2, ch, 4).note, NOTE_OFF);
    }
    // Undo restores the gated step.
    app.handle_keys(&[Key::Z], false, true);
    assert!(seq(&app).steps[1].gate);
}

#[test]
fn keyboard_step_entry_length_transpose_and_randomize() {
    let mut app = make_app(Module::new(4));
    app.handle_keys(&[Key::A], true, true);
    // Piano keys set the selected step and advance.
    app.handle_keys(&[Key::Z], false, false); // C
    app.handle_keys(&[Key::E], false, false); // upper-row E -> octave up
    assert_eq!(app.acid.step, 2);
    let s = seq(&app);
    assert_eq!((s.steps[0].semitone, s.steps[0].octave), (0, 0));
    assert_eq!((s.steps[1].semitone, s.steps[1].octave), (4, 1));
    // Accent / slide on the selected step.
    app.handle_keys(&[Key::Left], false, false);
    app.handle_keys(&[Key::A], false, false);
    app.handle_keys(&[Key::L], false, false);
    let s = seq(&app);
    assert!(s.steps[1].accent && s.steps[1].slide);
    // Up/Down move the note by a semitone.
    app.handle_keys(&[Key::Down], false, false);
    assert_eq!(seq(&app).steps[1].semitone, 3);
    // Length and transpose.
    app.handle_keys(&[Key::RightBracket], false, false);
    assert_eq!(app.acid.length, 17);
    app.handle_keys(&[Key::LeftBracket], false, false);
    assert_eq!(app.acid.length, 16);
    let root = seq(&app).root;
    app.handle_keys(&[Key::PageUp], false, false);
    assert_eq!(seq(&app).root, root + 1);
    // F = scale-aware randomize: new content, all notes in the scale.
    app.handle_keys(&[Key::F], false, false);
    let s = seq(&app);
    let gated: Vec<_> = s.steps[..16].iter().filter(|st| st.gate).collect();
    assert!(gated.len() >= 6, "random line is not empty");
    let scale = app.acid.scale.intervals();
    for st in gated {
        assert!(scale.contains(&st.semitone), "{} not in scale", st.semitone);
    }
    // Clear button empties the line.
    assert!(click_spot(&mut app, acid(AcidAction::Clear)));
    assert!(seq(&app).steps[..16].iter().all(|st| !st.gate));
}

#[test]
fn knobs_bars_drag_and_wheel_change_the_patch() {
    let mut app = make_app(Module::new(4));
    app.handle_keys(&[Key::A], true, true);
    assert!(click_spot(&mut app, acid(AcidAction::Demo)));
    // Bar segments set an absolute value.
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let set = spots
        .iter()
        .filter_map(|h| match h.action {
            Action::Acid(AcidAction::KnobSet(AcidParam::Resonance, v)) => Some(v),
            _ => None,
        })
        .max()
        .expect("resonance bar");
    assert!(click_spot(
        &mut app,
        acid(AcidAction::KnobSet(AcidParam::Resonance, set))
    ));
    assert_eq!(acid_params(&app).resonance, set);
    // -/+ buttons step by 8.
    let before = acid_params(&app).env_mod;
    assert!(click_spot(
        &mut app,
        acid(AcidAction::KnobStep(AcidParam::EnvMod, -1))
    ));
    assert_eq!(acid_params(&app).env_mod, before.saturating_sub(8));
    // Drag the cutoff knob upwards.
    let i = AcidParam::ALL
        .iter()
        .position(|p| *p == AcidParam::Cutoff)
        .unwrap();
    let (x, y) = (knob_cx(i), ACID_KNOB_CY);
    let before = acid_params(&app).cutoff;
    app.handle_mouse(x, y, true, false, None);
    app.handle_mouse(x, y - 20, true, false, None);
    app.handle_mouse(x, y - 20, false, false, None);
    assert_eq!(app.acid.param, AcidParam::Cutoff);
    assert_eq!(
        acid_params(&app).cutoff as i32,
        (before as i32 + 40).min(255)
    );
    // Wheel over the decay knob.
    let i = AcidParam::ALL
        .iter()
        .position(|p| *p == AcidParam::Decay)
        .unwrap();
    let before = acid_params(&app).decay;
    app.handle_mouse(knob_cx(i), ACID_KNOB_CY, false, false, Some((0.0, 1.0)));
    assert_eq!(acid_params(&app).decay as i32, (before as i32 + 8).min(255));
    // Click on WAVE flips to square.
    let i = AcidParam::ALL
        .iter()
        .position(|p| *p == AcidParam::Wave)
        .unwrap();
    app.handle_mouse(knob_cx(i), ACID_KNOB_CY, true, false, None);
    app.handle_mouse(knob_cx(i), ACID_KNOB_CY, false, false, None);
    assert_eq!(
        acid_params(&app).wave,
        loomtrak::livesynth::AcidWave::Square
    );
    // Tab + '=' turns the selected knob.
    app.handle_keys(&[Key::Tab], false, false);
    let p = app.acid.param;
    let v = app.acid_param_value(p);
    app.handle_keys(&[Key::Equal], false, false);
    assert!(app.acid_param_value(p) > v || v == 255);
    // Presets replace the patch.
    assert!(click_spot(
        &mut app,
        acid(AcidAction::Preset(loomtrak::livesynth::AcidPreset::Dub))
    ));
    assert_eq!(
        acid_params(&app),
        loomtrak::livesynth::AcidPreset::Dub.params()
    );
}

#[test]
fn record_mode_writes_knob_moves_as_effects() {
    let mut app = make_app(Module::new(4));
    app.handle_keys(&[Key::A], true, true);
    assert!(click_spot(&mut app, acid(AcidAction::Demo)));
    assert!(click_spot(&mut app, acid(AcidAction::Record)));
    assert!(app.acid.record);
    let ch = app.acid.channel;
    // Clear old automation so the recorded value is unambiguous.
    {
        let mut eng = app.lock();
        let p = &mut eng.module.patterns[0];
        for r in 0..p.rows {
            let mut c = p.get(r, ch, 4);
            if c.effect == 0x18 {
                c.effect = 0;
                c.param = 0;
                p.set(r, ch, 4, c);
            }
        }
    }
    assert!(click_spot(
        &mut app,
        acid(AcidAction::KnobStep(AcidParam::Cutoff, 1))
    ));
    let eng = app.lock();
    let p = &eng.module.patterns[0];
    assert!(
        (0..p.rows).any(|r| p.get(r, ch, 4).effect == 0x18),
        "REC wrote an Oxx cutoff command"
    );
}

#[test]
fn project_keeps_synth_live_and_xm_save_bounces_it() {
    let dir = temp_dir("persist");
    let mut app = make_app(Module::new(4));
    app.handle_keys(&[Key::A], true, true);
    assert!(click_spot(&mut app, acid(AcidAction::Demo)));
    app.execute_action(Action::Stop);
    app.execute_action(acid(AcidAction::KnobSet(AcidParam::Resonance, 200)));
    let ins = app.acid.instrument as usize;
    let module = app.lock().module.clone();

    // .loomtrak project: the synth patch survives.
    let proj = dir.join("acid.loomtrak");
    loomtrak::project::write_project(&proj, &module).unwrap();
    let loaded = loomtrak::load_module(&proj).unwrap();
    let patch = loaded.instruments[ins - 1].synth.expect("synth restored");
    assert_eq!(patch, module.instruments[ins - 1].synth.unwrap());
    assert!(matches!(patch, SynthPatch::Acid(p) if p.resonance == 200));
    assert!(loaded.instruments[ins - 1].samples.is_empty());

    // Plain XM via F10: bounced to a sample, status says so.
    app.last_dir = dir.clone();
    app.lock().module.name = "Acid Test".into();
    app.handle_keys(&[Key::F10], false, false);
    app.handle_keys(&[Key::Enter], false, false);
    let xm = dir.join("Acid_Test.xm");
    assert!(xm.exists());
    assert!(status(&app).contains("bounced"), "status: {}", status(&app));
    let loaded = loomtrak::load_module(&xm).unwrap();
    let bounced = &loaded.instruments[ins - 1];
    assert!(bounced.synth.is_none());
    assert_eq!(bounced.samples.len(), 1);
    assert!(bounced.samples[0].data.len() > 1000);
    // Synth-only effects are stripped from the XM.
    for p in &loaded.patterns {
        for c in &p.cells {
            assert!(!matches!(c.effect, 0x17 | 0x18 | 0x1A | 0x1C), "{c:?}");
        }
    }
    // The live module keeps its synth.
    assert!(app.lock().module.instruments[ins - 1].is_synth());
}
