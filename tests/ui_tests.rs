//! Integration tests for the tracker UI logic, editing operations and dialogs.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use loomtrak::demo::build_demo_song;
use loomtrak::engine::{Engine, LIMITER_CEILING_PRESETS, MAX_CHANNEL_VOLUME, MAX_MASTER_VOLUME};
use loomtrak::midi::{MidiEvent, MidiInputEvent, MidiPortKind};
use loomtrak::model::*;
use loomtrak::ui::app::*;
use loomtrak::ui::context_help::{ContextHelpState, HelpTarget};
use loomtrak::ui::fb::{SCREEN_H, SCREEN_W};
use loomtrak::ui::fx_assist;
use loomtrak::ui::layout::{
    ARR_CELL_W, ARR_GUTTER, ARR_ROWS_Y, ARR_ROW_H, DECK_ORDER_SCROLL_H, DECK_ORDER_SCROLL_X,
    DECK_ORDER_SCROLL_Y, DECK_ORDER_VISIBLE, FILE_SCROLL_H, FILE_SCROLL_X, FILE_SCROLL_Y,
    LANE_PICKER_SCROLL_H, LANE_PICKER_SCROLL_X, LANE_PICKER_SCROLL_Y, LANE_PICKER_VISIBLE,
    ORDERS_SCROLL_H, ORDERS_SCROLL_X, ORDERS_SCROLL_Y, ORDERS_VISIBLE, PATTERN_ROWS_SCROLL_H,
    PATTERN_ROWS_SCROLL_X, PAT_CH_ARROW_L_X, PAT_CH_ARROW_R_X, PAT_CH_TRACK_W, PAT_CH_TRACK_X,
    PAT_GUTTER, PAT_ROWS_Y, PAT_SCROLL_Y, PAT_VISIBLE_ROWS, SIDEBAR_INSTRUMENTS_SCROLL_H,
    SIDEBAR_INSTRUMENTS_SCROLL_X, SIDEBAR_INSTRUMENTS_SCROLL_Y, SIDEBAR_INSTRUMENTS_VISIBLE,
    SIDEBAR_MASTER_BAR_W, SIDEBAR_MASTER_BAR_X, SIDEBAR_MASTER_Y, SIDEBAR_MIX_ROW_H,
    SIDEBAR_MIX_VOL_BAR_W, SIDEBAR_MIX_VOL_BAR_X, SIDEBAR_MIX_Y,
};
use loomtrak::ui::render;
use loomtrak::ui::tutorial;
use minifb::Key;

fn make_app(module: Module) -> App {
    let engine = Arc::new(Mutex::new(Engine::new(module, 44100)));
    App::new(engine, false, "test".into(), None)
}

fn temp_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("loomtrak_test_{}_{}", std::process::id(), tag));
    let _ = std::fs::remove_dir_all(&p);
    std::fs::create_dir_all(&p).unwrap();
    p
}

fn click_spot(app: &mut App, action: Action) -> bool {
    // Render once to obtain fresh hotspots, then click the matching hotspot.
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

#[test]
fn pattern_note_entry_hex_editing_and_undo() {
    let mut app = make_app(Module::new(4));
    assert_eq!(app.octave, 4);
    assert!(!app.edit_mode, "JAZZ/audition is the safe default");
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.edit_mode);
    // Z = C at the current octave -> C-4 (XM note byte 49).
    app.handle_keys(&[Key::Z], false, false);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, 0, 4);
        assert_eq!(cell.note, 49);
        assert_eq!(cell.instrument, 1);
        assert!(eng.module.modified);
    }
    assert_eq!(app.cursor_row, 1);
    // Q = upper-octave C -> C-5 (raw 61).
    app.handle_keys(&[Key::Q], false, false);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(1, 0, 4).note, 61);
    }
    assert_eq!(app.cursor_row, 2);
    // Undo twice, then redo once.
    app.handle_keys(&[Key::Z], false, true);
    app.handle_keys(&[Key::Z], false, true);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 0, 4).note, 0);
        assert_eq!(eng.module.patterns[0].get(1, 0, 4).note, 0);
    }
    app.handle_keys(&[Key::Y], false, true);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 0, 4).note, 49);
        assert_eq!(eng.module.patterns[0].get(1, 0, 4).note, 0);
    }

    // Move to row 0 and edit instrument / volume / effect columns.
    app.execute_action(Action::OrderSelect(0));
    app.cursor_row = 0;
    app.cursor_channel = 0;
    app.cursor_pos = 0;
    // Right -> instrument tens, type 0, then 5 -> instrument 5.
    app.handle_keys(&[Key::Right, Key::Key0, Key::Key5], false, false);
    // Right -> volume first char (cursor at low digit after typing? ensure exact).
    app.cursor_pos = 3;
    // Type '3' -> volume 0x30, then '7' -> 0x37 (55 decimal).
    app.handle_keys(&[Key::Key3, Key::Key7], false, false);
    app.cursor_pos = 5;
    // F 0 6 -> set speed 6.
    app.handle_keys(&[Key::F, Key::Key0, Key::Key6], false, false);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, 0, 4);
        assert_eq!(cell.instrument, 5);
        assert_eq!(cell.volume, 0x47);
        assert_eq!(cell.volume_label(), ['3', '7']);
        assert_eq!(cell.effect, FX_SET_SPEED);
        assert_eq!(cell.param, 0x06);
        assert_eq!(cell.effect_label(), ['F', '0', '6']);
    }
    // Volume command: move to first volume char and press D, then 2 => 0x62.
    app.cursor_pos = 3;
    app.handle_keys(&[Key::D, Key::NumPad2], false, false);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, 0, 4);
        assert_eq!(cell.volume, 0x62);
        assert_eq!(cell.volume_label(), ['D', '2']);
    }
    // Delete clears the cell.
    app.cursor_pos = 0;
    app.handle_keys(&[Key::Delete], false, false);
    {
        let eng = app.lock();
        assert!(eng.module.patterns[0].get(0, 0, 4).is_empty());
    }
}

#[test]
fn note_off_and_octave_and_edit_mode() {
    let mut app = make_app(Module::new(4));
    app.edit_mode = true;
    // Octave down to 3 then Z = C-3 (raw 37).
    app.handle_keys(&[Key::LeftBracket, Key::Z], false, false);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 0, 4).note, 37);
    }
    // Note off writes NOTE_OFF and clears instrument.
    app.handle_keys(&[Key::Key1], false, false);
    {
        let eng = app.lock();
        let c = eng.module.patterns[0].get(1, 0, 4);
        assert_eq!(c.note, NOTE_OFF);
        assert_eq!(c.instrument, 0);
    }
    // Toggle edit mode off with Space; note keys must not write.
    app.handle_keys(&[Key::Space], false, false);
    assert!(!app.edit_mode);
    let before = app.lock().module.patterns[0].get(2, 0, 4);
    app.handle_keys(&[Key::Z], false, false);
    let after = app.lock().module.patterns[0].get(2, 0, 4);
    assert_eq!(before, after);
    assert_eq!(app.cursor_row, 2);
}

#[test]
fn transport_hotspots_and_tabs() {
    let mut app = make_app(build_demo_song());
    // Click the instrument tab via rendered hotspots.
    assert!(click_spot(&mut app, Action::Tab(Screen::Instrument)));
    assert_eq!(app.screen, Screen::Instrument);
    // Click top bar PLAY.
    assert!(click_spot(&mut app, Action::PlaySong));
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak::engine::PlayMode::Song);
    }
    // Click top bar STOP.
    assert!(click_spot(&mut app, Action::Stop));
    {
        let eng = app.lock();
        assert!(!eng.playing);
    }
    // Channel mute via clicking the channels deck row.
    assert!(click_spot(&mut app, Action::ChannelMute(2)));
    assert!(app.lock().mute[2]);
    assert!(click_spot(&mut app, Action::ChannelMute(2)));
    assert!(!app.lock().mute[2]);
    // Play pattern mode.
    assert!(click_spot(&mut app, Action::PlayPattern));
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak::engine::PlayMode::Pattern);
    }
    app.execute_action(Action::Stop);
}

#[test]
fn instrument_selector_and_keyboard_helpers() {
    let mut app = make_app(build_demo_song());
    // Ctrl+Down selects the next instrument (Kick -> Snare).
    app.handle_keys(&[Key::Down], false, true);
    assert_eq!(app.selected_instrument, 2);
    app.handle_keys(&[Key::Up], false, true);
    assert_eq!(app.selected_instrument, 1);
    // Top-deck instrument next hotspot.
    assert!(click_spot(&mut app, Action::InstrNext));
    assert_eq!(app.selected_instrument, 2);
    // F3 switches to instrument screen, F2 back to pattern.
    app.handle_keys(&[Key::F3], false, false);
    assert_eq!(app.screen, Screen::Instrument);
    app.handle_keys(&[Key::F4], false, false);
    assert_eq!(app.screen, Screen::Sample);
    // F12 orders; F1 opens contextual help without leaving the screen.
    app.handle_keys(&[Key::F12], false, false);
    assert_eq!(app.screen, Screen::Orders);
    app.handle_keys(&[Key::F1], false, false);
    assert_eq!(app.screen, Screen::Orders);
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::Orders)
    );
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.context_help.is_none());
    assert_eq!(app.screen, Screen::Orders);
    app.handle_keys(&[Key::F2], false, false);
    assert_eq!(app.screen, Screen::Pattern);
}

#[test]
fn orders_and_song_settings_actions() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Orders;
    let start_orders = app.lock().module.orders.len();
    app.execute_action(Action::OrderAdd);
    assert_eq!(app.lock().module.orders.len(), start_orders + 1);
    assert_eq!(app.selected_order, 1);
    let old_pat = app.lock().module.orders[1];
    app.execute_action(Action::OrderPatternInc);
    assert_ne!(app.lock().module.orders[1], old_pat);
    app.execute_action(Action::OrderPatternDec);
    assert_eq!(app.lock().module.orders[1], old_pat);
    app.execute_action(Action::OrderRemove);
    assert_eq!(app.lock().module.orders.len(), start_orders);
    // Move the selected order (index 1) up, then back down.
    let orders_before = app.lock().module.orders.clone();
    assert_eq!(app.selected_order, 1);
    app.execute_action(Action::OrderMoveUp);
    assert_eq!(app.selected_order, 0);
    assert_eq!(app.lock().module.orders[0], orders_before[1]);
    assert_eq!(app.lock().module.orders[1], orders_before[0]);
    app.execute_action(Action::OrderMoveDown);
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.lock().module.orders, orders_before);

    let bpm = app.lock().module.bpm;
    app.execute_action(Action::BpmInc);
    assert_eq!(app.lock().module.bpm, bpm + 1);
    app.execute_action(Action::BpmDec);
    assert_eq!(app.lock().module.bpm, bpm);
    let speed = app.lock().module.speed;
    app.execute_action(Action::SpeedDec);
    assert_eq!(app.lock().module.speed, speed - 1);
    app.execute_action(Action::SpeedInc);

    // Add a new pattern; should append an order pointing to it.
    let pats = app.lock().module.patterns.len();
    let orders = app.lock().module.orders.len();
    app.execute_action(Action::NewPattern);
    assert_eq!(app.lock().module.patterns.len(), pats + 1);
    assert_eq!(app.lock().module.orders.len(), orders + 1);
    assert_eq!(app.lock().module.orders[app.selected_order] as usize, pats);

    // Rows stepper changes selected pattern's row count by 4.
    let before_rows = app.lock().module.patterns[pats].rows;
    app.execute_action(Action::RowsInc);
    assert_eq!(app.lock().module.patterns[pats].rows, before_rows + 4);
    app.execute_action(Action::RowsDec);
    assert_eq!(app.lock().module.patterns[pats].rows, before_rows);

    // Toggle frequency table.
    let lin = app.lock().module.linear();
    app.execute_action(Action::ToggleLinear);
    assert_eq!(app.lock().module.linear(), !lin);
    app.execute_action(Action::ToggleLinear);

    // Changing channels resizes all patterns.
    let channels_before = app.lock().module.channels;
    app.execute_action(Action::ChanInc);
    let eng = app.lock();
    assert_eq!(eng.module.channels, channels_before + 1);
    assert_eq!(
        eng.module.patterns[0].cells.len(),
        eng.module.patterns[0].rows * (channels_before + 1)
    );
}

#[test]
fn save_open_overwrite_and_export_wav() {
    let dir = temp_dir("files");
    let mut app = make_app(Module::new(4));
    app.edit_mode = true;
    app.lock().module.name = "Tiny Test".into();
    app.last_dir = dir.clone();

    // F10 opens Save As with "Tiny_Test.xm" prefilled and filename focused.
    app.handle_keys(&[Key::F10], false, false);
    assert!(matches!(app.dialog, Some(Dialog::File(_))));
    app.handle_keys(&[Key::Enter], false, false);
    let xm_path = dir.join("Tiny_Test.xm");
    assert!(xm_path.exists(), "expected {} to exist", xm_path.display());
    assert!(!app.lock().module.modified);
    assert_eq!(app.lock().module.path.as_deref(), Some(xm_path.as_path()));

    // Modify and overwrite via F10 + Enter + ConfirmYes.
    app.handle_keys(&[Key::F2], false, false);
    app.cursor_row = 0;
    app.cursor_pos = 0;
    app.handle_keys(&[Key::Z], false, false);
    app.handle_keys(&[Key::F10], false, false);
    app.handle_keys(&[Key::Enter], false, false);
    assert!(matches!(app.dialog, Some(Dialog::Confirm { .. })));
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    assert!(!app.lock().module.modified);
    let loaded = loomtrak::load_module(&xm_path).unwrap();
    assert_eq!(loaded.name, "Tiny Test");
    assert_eq!(loaded.patterns[0].get(0, 0, 4).note, 49);

    // Open through the browser after changing the in-memory module.
    app.lock().set_module(Module::new(4));
    app.handle_keys(&[Key::F9], false, false);
    let file_idx = match &app.dialog {
        Some(Dialog::File(st)) => st
            .entries
            .iter()
            .position(|e| e.name == "Tiny_Test.xm")
            .expect("file listed"),
        _ => panic!("expected file dialog"),
    };
    app.file_click_entry(file_idx);
    assert!(app.dialog.is_none());
    assert_eq!(app.lock().module.name, "Tiny Test");

    // Export a very short song to WAV via F11 + Enter.
    app.execute_action(Action::Tab(Screen::Orders));
    app.execute_action(Action::BpmInc);
    app.last_dir = dir.clone();
    // Make song short: 1 order, 2 rows, 1 tick/row, max BPM 255.
    {
        let mut eng = app.lock();
        eng.module.orders = vec![0];
        let ch = eng.module.channels;
        eng.module.patterns[0].resize_rows(2, ch);
        eng.module.speed = 1;
        eng.module.bpm = 255;
        eng.module.name = "Short".into();
    }
    app.handle_keys(&[Key::F11], false, false);
    assert!(matches!(app.dialog, Some(Dialog::File(_))));
    app.handle_keys(&[Key::Enter], false, false);
    // Export now runs on a background thread with a progress dialog.
    assert!(matches!(app.dialog, Some(Dialog::WavExport)));
    assert!(app.wav_export.is_some());
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    assert!(spots.iter().any(|h| h.action == Action::WavExportCancel));
    let wav_path = dir.join("Short.wav");
    let start = Instant::now();
    while app.wav_export.is_some() {
        app.poll_wav_export();
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "WAV export did not finish"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    app.poll_wav_export();
    assert!(app.dialog.is_none());
    assert!(wav_path.exists(), "expected {}", wav_path.display());
    let wav = loomtrak::wav::load_wav_file(&wav_path).unwrap();
    assert!(wav.samples.len() > 100);
    assert_eq!(wav.channels, 2);
}

#[test]
fn wav_export_progress_dialog_cancel_keeps_existing_file() {
    let dir = temp_dir("wavcancel");
    let target = dir.join("long.wav");
    std::fs::write(&target, b"old wav bytes").unwrap();

    // Long, empty 16-channel song that keeps the background renderer busy.
    let mut m = Module::new(16);
    m.orders = vec![0; 128];
    m.patterns = vec![Pattern::new(64, 16)];
    let mut app = make_app(m);
    app.perform_save(target.clone(), FileMode::ExportWav);
    assert!(matches!(app.dialog, Some(Dialog::WavExport)));
    assert!(app.wav_export.is_some());

    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    app.hotspots = spots;
    assert!(app
        .hotspots
        .iter()
        .any(|h| h.action == Action::WavExportCancel));
    let snap = app.wav_export.as_ref().unwrap().snapshot();
    assert!(snap.progress >= 0.0 && snap.progress <= 1.0);
    assert!(snap.est_seconds > 0.0);

    // Click Cancel; the dialog stays until the worker confirms cleanup.
    assert!(click_spot(&mut app, Action::WavExportCancel));
    assert!(matches!(app.dialog, Some(Dialog::WavExport)));
    let start = Instant::now();
    while app.wav_export.is_some() {
        app.poll_wav_export();
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "cancelled export did not stop"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    app.poll_wav_export();
    assert!(app.dialog.is_none());
    assert_eq!(std::fs::read(&target).unwrap(), b"old wav bytes");
    let part_left = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .any(|e| e.file_name().to_string_lossy().contains(".part"));
    assert!(!part_left, "partial export file was left behind");
    assert!(app.status_message().unwrap_or("").contains("cancelled"));
}

#[test]
fn import_wav_and_sample_operations() {
    let dir = temp_dir("wav");
    let wav_path = dir.join("tone.wav");
    let samples: Vec<f32> = (0..2000)
        .flat_map(|i| {
            let v = ((i as f32) * 0.1).sin() * 0.25;
            [v, v]
        })
        .collect();
    loomtrak::wav::write_wav(&wav_path, 44100, &samples).unwrap();

    let mut app = make_app(Module::new(4));
    app.last_dir = dir.clone();
    app.select_instrument(2);
    app.execute_action(Action::SampleImport);
    assert_eq!(app.screen, Screen::Instrument);
    let idx = match &app.dialog {
        Some(Dialog::File(st)) => st
            .entries
            .iter()
            .position(|e| e.name == "tone.wav")
            .expect("wav listed"),
        _ => panic!("expected file dialog"),
    };
    app.file_click_entry(idx);
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[1];
        assert_eq!(ins.samples.len(), 1);
        assert_eq!(ins.samples[0].data.len(), 2000);
        assert_eq!(ins.samples[0].name, "tone");
        assert_eq!(ins.name, "tone");
        assert_eq!(app.selected_sample, 0);
    }

    // Selection operations: normalize, crop, reverse, loop set/off.
    app.wave_sel = Some((0, 1000));
    app.execute_action(Action::SampleNormalize);
    {
        let eng = app.lock();
        let peak = eng.module.instruments[1].samples[0]
            .data
            .iter()
            .fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(
            (peak - 0.95).abs() < 1e-3,
            "peak after normalize was {peak}"
        );
    }
    app.execute_action(Action::SampleCrop);
    assert_eq!(app.lock().module.instruments[1].samples[0].data.len(), 1000);
    assert!(app.wave_sel.is_none());
    app.execute_action(Action::SampleReverse);
    app.wave_sel = Some((100, 500));
    app.execute_action(Action::SampleLoopSel);
    {
        let s = &app.lock().module.instruments[1].samples[0];
        assert_eq!(s.loop_type, LoopType::Forward);
        assert_eq!(s.loop_start, 100);
        assert_eq!(s.loop_length, 400);
    }
    app.execute_action(Action::SampleLoopOff);
    {
        let s = &app.lock().module.instruments[1].samples[0];
        assert_eq!(s.loop_type, LoopType::None);
        assert_eq!(s.loop_length, 0);
    }
    // Loop type cycling: None -> Forward -> PingPong -> None.
    app.execute_action(Action::SampleLoopCycle);
    assert_eq!(
        app.lock().module.instruments[1].samples[0].loop_type,
        LoopType::Forward
    );
    app.execute_action(Action::SampleLoopCycle);
    assert_eq!(
        app.lock().module.instruments[1].samples[0].loop_type,
        LoopType::PingPong
    );
    app.execute_action(Action::SampleLoopCycle);
    assert_eq!(
        app.lock().module.instruments[1].samples[0].loop_type,
        LoopType::None
    );
}

#[test]
fn instrument_editor_envelope_mouse_and_sample_map() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    app.select_instrument(1); // Kick: no envelope initially
    app.execute_action(Action::EnvToggle(EnvKind::Vol, EnvelopeFlag::On as u8));
    {
        let eng = app.lock();
        let env = &eng.module.instruments[0].vol_env;
        assert_eq!(env.flags & 1, 1);
        assert_eq!(env.points.len(), 2);
    }
    // Render so instrument layout state is consistent, then click inside the graph.
    let _ = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let gx = loomtrak::ui::layout::INS_GRAPH_X + 160;
    let gy = loomtrak::ui::layout::INS_GRAPH_Y + 45;
    app.handle_mouse(gx, gy, true, false, None);
    // Drag a little and release.
    app.handle_mouse(gx + 8, gy - 4, true, false, None);
    app.handle_mouse(gx + 8, gy - 4, false, false, None);
    {
        let eng = app.lock();
        let env = &eng.module.instruments[0].vol_env;
        assert_eq!(
            env.points.len(),
            3,
            "clicking empty graph area adds a point"
        );
        assert!(env.points.windows(2).all(|w| w[0].0 <= w[1].0));
    }
    // Toggle sustain/loop flags.
    app.execute_action(Action::EnvToggle(EnvKind::Vol, EnvelopeFlag::Sustain as u8));
    app.execute_action(Action::EnvToggle(EnvKind::Vol, EnvelopeFlag::Loop as u8));
    assert_eq!(
        app.lock().module.instruments[0].vol_env.flags & 0b110,
        0b110
    );

    // Add a second sample, then click sample-map cells to cycle mappings.
    app.execute_action(Action::SampleNew);
    assert_eq!(app.lock().module.instruments[0].samples.len(), 2);
    assert_eq!(app.selected_sample, 1);
    let mcell_x = loomtrak::ui::layout::INS_MAP_X + loomtrak::ui::layout::INS_MAP_CW + 4; // col 1
    let mcell_y = loomtrak::ui::layout::INS_MAP_Y + 4; // row 0
    app.handle_mouse(mcell_x, mcell_y, true, false, None);
    app.handle_mouse(mcell_x, mcell_y, false, false, None);
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[0].sample_map[1], 1);
    }
    app.handle_mouse(mcell_x, mcell_y, true, false, None);
    app.handle_mouse(mcell_x, mcell_y, false, false, None);
    assert_eq!(app.lock().module.instruments[0].sample_map[1], 0);
}

#[test]
fn numeric_field_typing_and_prompt_rename() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Sample;
    // Click the volume field hotspot via render lookup.
    assert!(click_spot(
        &mut app,
        Action::NumFieldSelect(NumField::SmpVolume)
    ));
    assert_eq!(app.selected_field, Some(NumField::SmpVolume));
    // Typing "48" sets volume 48.
    app.handle_keys(&[Key::Key4, Key::Key8], false, false);
    assert_eq!(app.lock().module.instruments[0].samples[0].volume, 48);
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.selected_field.is_none());
    // Rename via prompt.
    app.execute_action(Action::RenameSample);
    assert!(matches!(app.dialog, Some(Dialog::Prompt { .. })));
    app.handle_keys(
        &[
            Key::Backspace,
            Key::Backspace,
            Key::Backspace,
            Key::Backspace,
        ],
        false,
        false,
    );
    app.handle_keys(&[Key::B, Key::Key1, Key::Key2], false, false);
    app.handle_keys(&[Key::Enter], false, false);
    assert_eq!(app.lock().module.instruments[0].samples[0].name, "b12");
    // Prompt cancel leaves name unchanged.
    app.execute_action(Action::RenameInstrument);
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    assert_eq!(app.lock().module.instruments[0].name, "Kick");
}

#[test]
fn pattern_view_follows_playing_order_and_row() {
    let mut m = Module::new(2);
    m.channels = 2;
    m.speed = 1;
    m.bpm = 250;
    m.patterns[0].resize_rows(64, 2);
    m.patterns.push(Pattern::new(64, 2));
    m.orders = vec![0, 1];
    // 50000 Hz at 250 BPM and speed 1 => exactly 500 frames per tick.
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.selected_order = 1;
    app.cursor_row = 10;
    app.scroll_row = 5;

    app.execute_action(Action::PlaySong);
    app.update_playback_follow();
    assert_eq!(
        app.selected_order, 0,
        "view should jump to the playing order"
    );
    assert_eq!(app.scroll_row, 0);
    assert_eq!(
        app.pattern_view_top, -17,
        "centered follow places row 0 at the center slot"
    );

    // Advance 25 ticks (row 25 of pattern 0) and follow.
    {
        let mut buf = vec![0.0f32; 2 * (25 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    app.update_playback_follow();
    assert_eq!(app.selected_order, 0);
    assert_eq!(app.scroll_row, 8); // 25 - center row 17
    assert_eq!(app.pattern_view_top, 8);
    let play_row = app.lock().row;
    assert!(play_row >= app.scroll_row && play_row < app.scroll_row + PAT_VISIBLE_ROWS);

    // Advance 9 more ticks: 39 to finish pattern 0 and 2 rows into order 1.
    {
        let mut buf = vec![0.0f32; 2 * (41 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    app.update_playback_follow();
    assert_eq!(app.lock().song_pos, 1);
    assert_eq!(
        app.selected_order, 1,
        "view should follow into the next order"
    );
    assert_eq!(app.lock().row, 2);
    assert_eq!(app.scroll_row, 0);
    assert_eq!(
        app.pattern_view_top, -15,
        "row 2 centered keeps the previous order rows above row 0"
    );

    // Ctrl+F toggles follow off; manual order selection then stays put.
    app.handle_keys(&[Key::F], false, true);
    assert!(!app.follow_playback);
    app.execute_action(Action::OrderSelect(0));
    assert_eq!(app.selected_order, 0);
    {
        let mut buf = vec![0.0f32; 2 * (3 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    app.update_playback_follow();
    assert_eq!(
        app.selected_order, 0,
        "follow is off, so the view stays on order 0"
    );
    app.handle_keys(&[Key::F], false, true);
    assert!(app.follow_playback);
    app.update_playback_follow();
    assert_eq!(
        app.selected_order, 1,
        "re-enabling follow snaps the view back to playback"
    );
}

#[test]
fn pattern_selection_clipboard_transpose_and_interpolate() {
    let mut app = make_app(Module::new(4));
    app.edit_mode = true;
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        pat.set(
            0,
            0,
            4,
            Cell {
                note: 49,
                instrument: 1,
                volume: 0,
                effect: FX_SET_SPEED,
                param: 6,
            },
        );
        pat.set(
            1,
            0,
            4,
            Cell {
                note: 55,
                instrument: 1,
                volume: 0,
                effect: 0,
                param: 0,
            },
        );
    }
    // Shift+Down twice, Shift+Right: rows 0..=2, channels 0..=1.
    app.cursor_row = 0;
    app.cursor_channel = 0;
    app.cursor_pos = 0;
    app.handle_keys(&[Key::Down], true, false);
    app.handle_keys(&[Key::Down], true, false);
    app.handle_keys(&[Key::Right], true, false);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, 2, 0, 1));

    // Copy, paste at row 4 channel 2.
    app.handle_keys(&[Key::C], false, true);
    assert!(app.pattern_clip.is_some());
    app.cursor_row = 4;
    app.cursor_channel = 2;
    app.cursor_pos = 0;
    app.pattern_sel = None;
    app.handle_keys(&[Key::V], false, true);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(4, 2, 4).note, 49);
        assert_eq!(pat.get(4, 2, 4).effect, FX_SET_SPEED);
        assert_eq!(pat.get(4, 2, 4).param, 6);
        assert_eq!(pat.get(5, 2, 4).note, 55);
        assert!(pat.get(4, 3, 4).is_empty());
        assert_eq!(app.pattern_sel.unwrap().bounds(), (4, 6, 2, 3));
    }
    // Undo paste.
    app.handle_keys(&[Key::Z], false, true);
    assert!(app.lock().module.patterns[0].get(4, 2, 4).is_empty());

    // Cut rows 0..=1 channel 0, then paste at row 8 channel 1.
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 1,
        ch: 0,
    });
    app.handle_keys(&[Key::X], false, true);
    assert!(app.lock().module.patterns[0].get(0, 0, 4).is_empty());
    app.cursor_row = 8;
    app.cursor_channel = 1;
    app.pattern_sel = None;
    app.handle_keys(&[Key::V], false, true);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(8, 1, 4).note, 49);
        assert_eq!(eng.module.patterns[0].get(9, 1, 4).note, 55);
    }

    // Transpose the pasted block +1 then -1 semitone using Ctrl+Shift+Up/Down.
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 8,
        anchor_ch: 1,
        row: 9,
        ch: 1,
    });
    app.handle_keys(&[Key::Up], true, true);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(8, 1, 4).note, 50);
        assert_eq!(eng.module.patterns[0].get(9, 1, 4).note, 56);
    }
    app.handle_keys(&[Key::Down], true, true);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(8, 1, 4).note, 49);
        assert_eq!(eng.module.patterns[0].get(9, 1, 4).note, 55);
    }

    // Interpolate set-volume and effect parameter over selected rows 0..=4.
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        for r in 0..5 {
            for c in 0..4 {
                pat.set(r, c, 4, Cell::default());
            }
        }
        pat.set(
            0,
            0,
            4,
            Cell {
                note: 0,
                instrument: 0,
                volume: 0x50,
                effect: FX_VOLUME_SLIDE,
                param: 8,
            },
        );
        pat.set(
            4,
            0,
            4,
            Cell {
                note: 0,
                instrument: 0,
                volume: 0x10,
                effect: FX_VOLUME_SLIDE,
                param: 0,
            },
        );
    }
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 4,
        ch: 0,
    });
    app.handle_keys(&[Key::E], false, true);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(1, 0, 4).volume, 0x40);
        assert_eq!(pat.get(2, 0, 4).volume, 0x30);
        assert_eq!(pat.get(3, 0, 4).volume, 0x20);
        assert_eq!(pat.get(1, 0, 4).effect, FX_VOLUME_SLIDE);
        assert_eq!(pat.get(1, 0, 4).param, 6);
        assert_eq!(pat.get(2, 0, 4).param, 4);
        assert_eq!(pat.get(3, 0, 4).param, 2);
    }

    // Selection highlighting is visible in the rendered pattern area.
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 2,
        ch: 1,
    });
    {
        let (frame, _) = {
            let eng = app.lock();
            render::render(&app, &eng)
        };
        // 0x0D2B55 is the block-selection background colour.
        assert!(frame.px.iter().any(|&p| p == 0x0D2B55));
    }
    // Select all and clear with Delete; undo restores.
    app.handle_keys(&[Key::A], false, true);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, 63, 0, 3));
    app.handle_keys(&[Key::Delete], false, false);
    assert!(app.lock().module.patterns[0].get(8, 1, 4).is_empty());
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.patterns[0].get(8, 1, 4).note, 49);
}

#[test]
fn jam_screen_clip_launcher_queue_launch_and_scale_lock() {
    let mut app = make_app(build_demo_song());
    // Ctrl+J opens the Jam screen.
    app.handle_keys(&[Key::J], false, true);
    assert_eq!(app.screen, Screen::Jam);
    // Click clip 1 while stopped: launches Jam immediately on order 1.
    assert!(click_spot(&mut app, Action::JamClip(1)));
    {
        let eng = app.lock();
        assert!(eng.playing);
        assert_eq!(eng.mode, loomtrak::engine::PlayMode::Jam);
        assert_eq!(eng.song_pos, 1);
        assert_eq!(eng.queued_jam_order, None);
    }
    // Clicking clip 2 while Jam is playing queues it for the next boundary.
    assert!(click_spot(&mut app, Action::JamClip(2)));
    assert_eq!(app.lock().queued_jam_order, Some(2));
    assert_eq!(
        app.lock().song_pos,
        1,
        "queued clip must not interrupt the playing clip immediately"
    );
    // Shift+click launches immediately.
    app.hotspots = {
        let (_, spots) = {
            let eng = app.lock();
            render::render(&app, &eng)
        };
        spots
    };
    if let Some(h) = app
        .hotspots
        .iter()
        .find(|h| h.action == Action::JamClip(0))
        .cloned()
    {
        let (x, y) = (h.x + h.w / 2, h.y + h.h / 2);
        app.handle_mouse(x, y, true, true, None);
        app.handle_mouse(x, y, false, true, None);
        assert_eq!(app.lock().song_pos, 0);
        assert_eq!(app.lock().queued_jam_order, None);
    } else {
        panic!("clip 0 hotspot missing on Jam page");
    }
    // Scale snapping helpers.
    use loomtrak::ui::app::{snap_note_to_scale, JAM_SCALES};
    let minor = JAM_SCALES.iter().position(|s| s.0 == "MINOR").unwrap();
    assert_eq!(
        snap_note_to_scale(50, 0, minor),
        49,
        "C# snaps down to C in C minor"
    );
    assert_eq!(snap_note_to_scale(49, 0, minor), 49);
    // F# (55) is one semitone from both F and G; ties prefer the lower note, F.
    assert_eq!(snap_note_to_scale(55, 0, minor), 54);
    // Jam preview with scale lock: upper-octave C# key snaps to C-5.
    app.jam_scale_lock = true;
    app.jam_root = 0;
    app.jam_scale = minor;
    app.octave = 4;
    app.handle_keys(&[Key::Key2], false, false);
    assert_eq!(app.jam_last_note, Some(61));
    assert!(app.preview_active);
    // Scale lock off previews the raw key.
    app.jam_scale_lock = false;
    app.handle_keys(&[Key::Key2], false, false);
    assert_eq!(app.jam_last_note, Some(62));
    app.execute_action(Action::Stop);
}

#[test]
fn jam_pages_navigation_with_many_orders() {
    let mut m = build_demo_song();
    m.orders = (0..70).map(|i| (i % m.patterns.len()) as u16).collect();
    let mut app = make_app(m);
    app.execute_action(Action::Tab(Screen::Jam));
    assert_eq!(app.jam_page, 0);
    assert_eq!(app.jam_page_count(70), 2);
    app.execute_action(Action::JamPageNext);
    assert_eq!(app.jam_page, 1);
    // The second page exposes clips 40..69.
    assert!(click_spot(&mut app, Action::JamClip(65)));
    assert_eq!(app.lock().song_pos, 65);
    app.execute_action(Action::JamPagePrev);
    assert_eq!(app.jam_page, 0);
    app.execute_action(Action::Stop);
}

#[test]
fn pattern_channel_scrollbar_arrows_track_drag_and_shift_tab() {
    let mut m = Module::new(16);
    m.patterns[0].resize_rows(64, 16);
    let mut app = make_app(m);
    app.screen = Screen::Pattern;
    app.cursor_channel = 0;
    app.scroll_channel = 0;
    let y = PAT_SCROLL_Y + 5;

    // Right arrow steps one channel; left arrow steps back.
    app.handle_mouse(PAT_CH_ARROW_R_X + 5, y, true, false, None);
    app.handle_mouse(PAT_CH_ARROW_R_X + 5, y, false, false, None);
    assert_eq!(app.scroll_channel, 1);
    assert_eq!(app.cursor_channel, 1);
    app.handle_mouse(PAT_CH_ARROW_L_X + 5, y, true, false, None);
    app.handle_mouse(PAT_CH_ARROW_L_X + 5, y, false, false, None);
    assert_eq!(app.scroll_channel, 0);
    assert_eq!(app.cursor_channel, 1);

    // Clicking the right end of the track jumps to the last 8-channel window.
    let right_x = PAT_CH_TRACK_X + PAT_CH_TRACK_W - 4;
    app.handle_mouse(right_x, y, true, false, None);
    app.handle_mouse(right_x, y, false, false, None);
    assert_eq!(app.scroll_channel, 8);
    assert_eq!(app.cursor_channel, 8);

    // Drag the thumb back to the left edge.
    let (tx, _tw) = loomtrak::ui::layout::pat_channel_thumb(8, 16);
    app.handle_mouse(tx + 10, y, true, false, None);
    assert!(app.pat_ch_drag.is_some());
    app.handle_mouse(PAT_CH_TRACK_X + 10, y, true, false, None);
    assert_eq!(app.scroll_channel, 0);
    assert_eq!(app.cursor_channel, 7); // clamped to the rightmost visible channel
    app.handle_mouse(PAT_CH_TRACK_X + 10, y, false, false, None);
    assert!(app.pat_ch_drag.is_none());

    // Shift+Tab moves to the previous channel (wrapping to 16) and scrolls.
    app.cursor_channel = 0;
    app.scroll_channel = 0;
    app.handle_keys(&[Key::Tab], true, false);
    assert_eq!(app.cursor_channel, 15);
    assert_eq!(app.scroll_channel, 8);
    app.handle_keys(&[Key::Tab], false, false);
    assert_eq!(app.cursor_channel, 0);
    assert_eq!(app.scroll_channel, 0);

    // Horizontal wheel/trackpad over the pattern grid scrolls channels.
    app.cursor_channel = 0;
    app.scroll_channel = 0;
    app.handle_mouse(
        PAT_GUTTER + 100,
        PAT_ROWS_Y + 5,
        false,
        false,
        Some((1.0, 0.0)),
    );
    assert_eq!(app.scroll_channel, 1);
    assert_eq!(app.cursor_channel, 1);
    // No pattern cell was edited by scrollbar interaction.
    let eng = app.lock();
    assert!(eng.module.patterns[0].get(0, 0, 16).is_empty());
    assert!(eng.module.patterns[0].get(0, 15, 16).is_empty());
}

#[test]
fn pause_button_and_keys_freeze_and_resume_transport() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::PlaySong);
    assert!(app.lock().playing && !app.lock().paused);

    // Top-bar PAUSE button pauses and turns into RESUME.
    assert!(click_spot(&mut app, Action::PauseResume));
    assert!(app.lock().paused);
    assert!(app.status_message().unwrap_or("").contains("Paused"));
    assert!(click_spot(&mut app, Action::PauseResume));
    assert!(!app.lock().paused);

    // P and Pause keys toggle pause while preserving the playing transport.
    app.handle_keys(&[Key::P], false, false);
    assert!(app.lock().paused && app.lock().playing);
    app.handle_keys(&[Key::P], false, false);
    assert!(!app.lock().paused);
    app.handle_keys(&[Key::Pause], false, false);
    assert!(app.lock().paused);

    // Restarting playback clears pause; stopping also clears it.
    app.execute_action(Action::PlaySong);
    assert!(!app.lock().paused && app.lock().playing);
    app.handle_keys(&[Key::P], false, false);
    assert!(app.lock().paused);
    app.execute_action(Action::Stop);
    assert!(!app.lock().paused && !app.lock().playing);

    // Pausing while stopped is a no-op with a helpful status message.
    app.handle_keys(&[Key::P], false, false);
    assert!(!app.lock().paused);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Nothing is playing"));
}

#[test]
fn song_info_dialog_shows_metadata_and_edits_author_tracker() {
    let mut m = Module::new(4);
    m.name = "Info Song".into();
    m.tracker = "Author One".into();
    let mut app = make_app(m);

    // I opens Song Info; the top-bar song name hotspot does too.
    app.handle_keys(&[Key::I], false, false);
    assert!(matches!(app.dialog, Some(Dialog::SongInfo)));
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    assert!(frame.px.iter().any(|&p| p != 0));
    assert!(spots.iter().any(|h| h.action == Action::SongInfoName));
    assert!(spots.iter().any(|h| h.action == Action::SongInfoTracker));
    assert!(spots.iter().any(|h| h.action == Action::SongInfoClose));

    // Edit Author/Tracker through the prompt.
    assert!(click_spot(&mut app, Action::SongInfoTracker));
    match &app.dialog {
        Some(Dialog::Prompt { value, max_len, .. }) => {
            assert_eq!(value, "Author One");
            assert_eq!(*max_len, 20);
        }
        other => panic!("expected prompt, got {other:?}"),
    }
    for _ in 0..10 {
        app.handle_keys(&[Key::Backspace], false, false);
    }
    app.handle_keys(&[Key::L, Key::O, Key::O, Key::P], false, false);
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    assert_eq!(app.lock().module.tracker, "loop");
    assert!(app.lock().module.modified);
    assert!(app.status_message().unwrap_or("").contains("Renamed"));

    // Rename Name opens the existing name prompt and Esc cancels cleanly.
    app.handle_keys(&[Key::I], false, false);
    assert!(matches!(app.dialog, Some(Dialog::SongInfo)));
    assert!(click_spot(&mut app, Action::SongInfoName));
    assert!(matches!(
        &app.dialog,
        Some(Dialog::Prompt { value, .. }) if value == "Info Song"
    ));
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    assert_eq!(app.lock().module.name, "Info Song");

    // Top-bar title click and Esc/Close dismiss the dialog.
    assert!(click_spot(&mut app, Action::SongInfo));
    assert!(matches!(app.dialog, Some(Dialog::SongInfo)));
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    assert!(click_spot(&mut app, Action::SongInfo));
    assert!(click_spot(&mut app, Action::SongInfoClose));
    assert!(app.dialog.is_none());
}

#[test]
fn tutorial_tour_navigation_targets_and_step_memory() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Pattern;

    // Ctrl+T opens the guided tour.
    app.handle_keys(&[Key::T], false, true);
    assert_eq!(app.screen, Screen::Tutorial);
    assert_eq!(app.tutorial_step, 0);
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    assert!(frame.px.iter().any(|&p| p != 0));
    assert!(spots.iter().any(|h| h.action == Action::TutorialPrev));
    assert!(spots.iter().any(|h| h.action == Action::TutorialNext));
    assert!(spots.iter().any(|h| h.action == Action::TutorialOpenTarget));
    assert!(spots.iter().any(|h| h.action == Action::TutorialExit));

    // Every lesson renders and exposes its target button only when linked.
    for i in 0..tutorial::step_count() {
        app.tutorial_step = i;
        let (f, spots) = {
            let eng = app.lock();
            render::render(&app, &eng)
        };
        assert!(f.px.iter().any(|&p| p != 0), "lesson {i} rendered black");
        assert!(spots.iter().any(|h| h.action == Action::TutorialExit));
        assert_eq!(
            spots.iter().any(|h| h.action == Action::TutorialOpenTarget),
            tutorial::STEPS[i].target.is_some(),
            "target button mismatch on lesson {i}"
        );
    }

    // Keyboard and button navigation.
    app.tutorial_step = 0;
    app.handle_keys(&[Key::Left], false, false);
    assert_eq!(app.tutorial_step, 0);
    app.handle_keys(&[Key::Right], false, false);
    assert_eq!(app.tutorial_step, 1);
    assert!(click_spot(&mut app, Action::TutorialNext));
    assert_eq!(app.tutorial_step, 2);

    // Opening the linked editor keeps the lesson index for Ctrl+T.
    let target = tutorial::STEPS[2].target.unwrap();
    assert!(click_spot(&mut app, Action::TutorialOpenTarget));
    assert_eq!(app.screen, target);
    assert_eq!(app.tutorial_step, 2);
    app.handle_keys(&[Key::T], false, true);
    assert_eq!(app.screen, Screen::Tutorial);
    assert_eq!(app.tutorial_step, 2);

    // End jumps to the final lesson; Enter/Finish completes back to Pattern.
    let last = tutorial::step_count() - 1;
    app.handle_keys(&[Key::End], false, false);
    assert_eq!(app.tutorial_step, last);
    app.handle_keys(&[Key::Enter], false, false);
    assert_eq!(app.screen, Screen::Pattern);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Tutorial complete"));

    // Reopen remembers the last lesson; Home goes to start; Esc exits.
    app.handle_keys(&[Key::T], false, true);
    assert_eq!(app.tutorial_step, last);
    app.handle_keys(&[Key::Home], false, false);
    assert_eq!(app.tutorial_step, 0);
    app.handle_keys(&[Key::Escape], false, false);
    assert_eq!(app.screen, Screen::Pattern);
    // Exit button works too.
    app.handle_keys(&[Key::T], false, true);
    assert!(click_spot(&mut app, Action::TutorialExit));
    assert_eq!(app.screen, Screen::Pattern);
}

fn drag_scrollbar_down_up(app: &mut App, x: i32, y_start: i32, y_end: i32) {
    app.handle_mouse(x, y_start, true, false, None);
    app.handle_mouse(x, y_end, true, false, None);
    app.handle_mouse(x, y_end, false, false, None);
}

#[test]
fn scrollbars_click_drag_for_files_orders_pattern_and_lane_picker() {
    // ---- File dialog list scrollbar ------------------------------------
    let mut app = make_app(Module::new(4));
    let entries: Vec<FileEntry> = (0..60)
        .map(|i| FileEntry {
            name: format!("file_{i:02}.xm"),
            path: PathBuf::from(format!("/tmp/file_{i:02}.xm")),
            is_dir: false,
        })
        .collect();
    app.dialog = Some(Dialog::File(FileState {
        mode: FileMode::OpenModule,
        dir: PathBuf::from("/tmp"),
        entries,
        selected: 0,
        scroll: 0,
        filename: String::new(),
        filename_focus: false,
        error: None,
    }));
    let _ = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let fx = FILE_SCROLL_X + 3;
    let f_bottom = FILE_SCROLL_Y + FILE_SCROLL_H - 8;
    app.handle_mouse(fx, f_bottom, true, false, None);
    app.handle_mouse(fx, f_bottom, false, false, None);
    {
        let Some(Dialog::File(st)) = app.dialog.as_ref() else {
            panic!("file dialog closed");
        };
        assert!(
            st.scroll > 10,
            "clicking file track should scroll: {}",
            st.scroll
        );
        assert!(st.selected >= st.scroll);
        assert!(st.selected < st.scroll + 20);
    }
    // Drag the thumb to the top of the track.
    let (thumb_top, _) = loomtrak::ui::layout::vscroll_thumb(
        FILE_SCROLL_Y,
        FILE_SCROLL_H,
        60,
        20,
        match &app.dialog {
            Some(Dialog::File(st)) => st.scroll,
            _ => 0,
        },
    );
    drag_scrollbar_down_up(&mut app, fx, thumb_top + 3, FILE_SCROLL_Y + 2);
    if let Some(Dialog::File(st)) = app.dialog.as_ref() {
        assert_eq!(st.scroll, 0, "drag to top should return to first page");
        assert!(st.selected < 20);
    }
    app.dialog = None;

    // ---- Sidebar instrument list + order lists (deck, Orders screen) ---
    let mut m = Module::new(4);
    m.orders = vec![0; 70];
    let mut app = make_app(m);
    app.screen = Screen::Pattern;
    let _ = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    // Sidebar instrument scrollbar track jump near bottom.
    let sx = SIDEBAR_INSTRUMENTS_SCROLL_X + 3;
    app.handle_mouse(
        sx,
        SIDEBAR_INSTRUMENTS_SCROLL_Y + SIDEBAR_INSTRUMENTS_SCROLL_H - 8,
        true,
        false,
        None,
    );
    app.handle_mouse(
        sx,
        SIDEBAR_INSTRUMENTS_SCROLL_Y + SIDEBAR_INSTRUMENTS_SCROLL_H - 8,
        false,
        false,
        None,
    );
    assert!(app.side_instr_scroll > 0);
    let sel_idx = app.selected_instrument as usize - 1;
    assert!(sel_idx >= app.side_instr_scroll);
    assert!(sel_idx < app.side_instr_scroll + SIDEBAR_INSTRUMENTS_VISIBLE);

    // Deck order scrollbar.
    let dx = DECK_ORDER_SCROLL_X + 3;
    app.handle_mouse(
        dx,
        DECK_ORDER_SCROLL_Y + DECK_ORDER_SCROLL_H - 6,
        true,
        false,
        None,
    );
    app.handle_mouse(
        dx,
        DECK_ORDER_SCROLL_Y + DECK_ORDER_SCROLL_H - 6,
        false,
        false,
        None,
    );
    assert!(app.deck_order_scroll > 0);
    assert!(app.selected_order < app.deck_order_scroll + DECK_ORDER_VISIBLE);

    // Wheel over the deck order list steps selection on any screen.
    app.selected_order = 0;
    app.select_order(0);
    app.screen = Screen::Instrument;
    app.handle_mouse(470, 60, false, false, Some((0.0, -1.0)));
    assert_eq!(app.selected_order, 1);

    // Orders screen vertical scrollbar, track jump + thumb drag back up.
    app.screen = Screen::Orders;
    let ox = ORDERS_SCROLL_X + 3;
    app.handle_mouse(
        ox,
        ORDERS_SCROLL_Y + ORDERS_SCROLL_H - 10,
        true,
        false,
        None,
    );
    app.handle_mouse(
        ox,
        ORDERS_SCROLL_Y + ORDERS_SCROLL_H - 10,
        false,
        false,
        None,
    );
    assert!(app.order_scroll > 0);
    assert!(app.selected_order >= app.order_scroll);
    assert!(app.selected_order < app.order_scroll + ORDERS_VISIBLE);
    let (thumb_top, _) = loomtrak::ui::layout::vscroll_thumb(
        ORDERS_SCROLL_Y,
        ORDERS_SCROLL_H,
        70,
        ORDERS_VISIBLE,
        app.order_scroll,
    );
    drag_scrollbar_down_up(&mut app, ox, thumb_top + 3, ORDERS_SCROLL_Y + 2);
    assert_eq!(app.order_scroll, 0);
    assert!(app.selected_order < ORDERS_VISIBLE);

    // ---- Pattern rows vertical scrollbar --------------------------------
    let mut m = Module::new(4);
    m.patterns[0].resize_rows(64, 4);
    let mut app = make_app(m);
    app.screen = Screen::Pattern;
    app.cursor_row = 5;
    app.scroll_row = 0;
    let px = PATTERN_ROWS_SCROLL_X + 3;
    let p_bottom = PAT_ROWS_Y + PATTERN_ROWS_SCROLL_H - 8;
    app.handle_mouse(px, p_bottom, true, false, None);
    app.handle_mouse(px, p_bottom, false, false, None);
    assert!(app.scroll_row > 0);
    assert!(app.cursor_row >= app.scroll_row);
    assert!(app.cursor_row < app.scroll_row + PAT_VISIBLE_ROWS);
    let (thumb_top, _) = loomtrak::ui::layout::vscroll_thumb(
        PAT_ROWS_Y,
        PATTERN_ROWS_SCROLL_H,
        64,
        PAT_VISIBLE_ROWS,
        app.scroll_row,
    );
    drag_scrollbar_down_up(&mut app, px, thumb_top + 3, PAT_ROWS_Y + 2);
    assert_eq!(app.scroll_row, 0);
    assert!(app.cursor_row < PAT_VISIBLE_ROWS);

    // ---- Lane picker modal scrollbar ------------------------------------
    let mut m = Module::new(4);
    for _ in 0..30 {
        m.patterns.push(Pattern::new(16, 4));
    }
    let mut app = make_app(m);
    app.screen = Screen::Arranger;
    app.execute_action(Action::ArrangerPickLane);
    assert!(matches!(app.dialog, Some(Dialog::LanePicker(_))));
    let _ = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let lx = LANE_PICKER_SCROLL_X + 3;
    let l_bottom = LANE_PICKER_SCROLL_Y + LANE_PICKER_SCROLL_H - 10;
    app.handle_mouse(lx, l_bottom, true, false, None);
    app.handle_mouse(lx, l_bottom, false, false, None);
    match &app.dialog {
        Some(Dialog::LanePicker(st)) => {
            assert!(st.scroll > 0);
            assert!(st.selected >= st.scroll);
            assert!(st.selected < st.scroll + LANE_PICKER_VISIBLE);
        }
        other => panic!("expected lane picker, got {other:?}"),
    }
    let total = 2 + 30;
    let (thumb_top, _) = loomtrak::ui::layout::vscroll_thumb(
        LANE_PICKER_SCROLL_Y,
        LANE_PICKER_SCROLL_H,
        total,
        LANE_PICKER_VISIBLE,
        match &app.dialog {
            Some(Dialog::LanePicker(st)) => st.scroll,
            _ => 0,
        },
    );
    drag_scrollbar_down_up(&mut app, lx, thumb_top + 3, LANE_PICKER_SCROLL_Y + 2);
    match &app.dialog {
        Some(Dialog::LanePicker(st)) => assert_eq!(st.scroll, 0),
        other => panic!("expected lane picker, got {other:?}"),
    }
}

#[test]
fn sidebar_instruments_mixer_and_inspector_are_interactive() {
    let mut m = build_demo_song();
    m.channels = 26;
    let mut app = make_app(m);
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    app.hotspots = spots;
    // Orders live in the deck order list + F12 screen; the sidebar is now the
    // instrument list (no duplicate order box in the sidebar).
    assert!(app
        .hotspots
        .iter()
        .any(|h| h.action == Action::OrderSelect(2) && h.x >= 432 && h.x < 536));
    assert!(!app
        .hotspots
        .iter()
        .any(|h| matches!(h.action, Action::OrderSelect(_)) && h.x >= 640));
    // The sidebar instrument list is clickable for every visible instrument.
    let ins_spot = app
        .hotspots
        .iter()
        .find(|h| h.action == Action::InstrumentSelect(2) && h.x >= 640)
        .cloned()
        .expect("sidebar instrument hotspot");
    app.handle_mouse(
        ins_spot.x + ins_spot.w / 2,
        ins_spot.y + ins_spot.h / 2,
        true,
        false,
        None,
    );
    app.handle_mouse(
        ins_spot.x + ins_spot.w / 2,
        ins_spot.y + ins_spot.h / 2,
        false,
        false,
        None,
    );
    assert_eq!(app.selected_instrument, 3);
    assert_eq!(app.selected_sample, 0);

    // Wheel over the sidebar instrument list steps selection.
    app.handle_mouse(700, 60, false, false, Some((0.0, -1.0)));
    assert_eq!(app.selected_instrument, 4);
    app.handle_mouse(700, 60, false, false, Some((0.0, 1.0)));
    assert_eq!(app.selected_instrument, 3);

    // Selecting a far instrument auto-scrolls the sidebar list to expose it.
    app.select_instrument(60);
    assert_eq!(app.selected_instrument, 60);
    assert!(app.side_instr_scroll > 0);
    let sel_idx = 59usize;
    assert!(sel_idx >= app.side_instr_scroll);
    assert!(sel_idx < app.side_instr_scroll + SIDEBAR_INSTRUMENTS_VISIBLE);
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.hotspots = spots;
    assert!(app
        .hotspots
        .iter()
        .any(|h| matches!(h.action, Action::InstrumentSelect(idx) if idx == 59) && h.x >= 640));

    // Mixer sidebar pages channels with the wheel and shares ch_page with deck.
    assert_eq!(app.ch_page, 0);
    app.handle_mouse(700, 220, false, false, Some((0.0, -1.0)));
    assert_eq!(app.ch_page, 1);
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.hotspots = spots;
    let mix_mute = app
        .hotspots
        .iter()
        .find(|h| h.action == Action::MixerMute(10) && h.x >= 640)
        .cloned()
        .expect("sidebar channel mute hotspot");
    assert!(mix_mute.x >= 640);
    let mix_solo = app
        .hotspots
        .iter()
        .find(|h| h.action == Action::MixerSolo(10) && h.x >= 640)
        .cloned()
        .expect("sidebar channel solo hotspot");
    assert!(mix_solo.x >= 640);
    // Dedicated M button mutes even if Shift is held (no silent solo remap).
    let mx = mix_mute.x + mix_mute.w / 2;
    let my = mix_mute.y + mix_mute.h / 2;
    app.handle_mouse(mx, my, true, true, None);
    app.handle_mouse(mx, my, false, true, None);
    assert!(app.lock().mute[10]);
    assert!(!app.lock().solo[10]);
    // Dedicated S button toggles solo for the same channel.
    let sx = mix_solo.x + mix_solo.w / 2;
    let sy = mix_solo.y + mix_solo.h / 2;
    app.handle_mouse(sx, sy, true, false, None);
    app.handle_mouse(sx, sy, false, false, None);
    assert!(app.lock().solo[10]);
    assert!(!app
        .hotspots
        .iter()
        .any(|h| h.action == Action::ChannelMute(0)));
}

#[test]
fn sidebar_mixer_master_and_channel_volume_controls() {
    let mut m = build_demo_song();
    m.channels = 4;
    let mut app = make_app(m);
    assert_eq!(app.lock().master_volume, 100);
    assert_eq!(app.lock().channel_volume[0], 100);

    // Master -/+ buttons and value reset hotspot.
    assert!(click_spot(&mut app, Action::MixerMasterStep(5)));
    assert_eq!(app.lock().master_volume, 105);
    assert!(click_spot(&mut app, Action::MixerMasterStep(-5)));
    assert_eq!(app.lock().master_volume, 100);
    assert!(click_spot(&mut app, Action::MixerMasterReset));

    // Drag the master fader: 75% of 200% = 150%, then drag beyond the right edge.
    let my = SIDEBAR_MASTER_Y + 6;
    let x75 = SIDEBAR_MASTER_BAR_X + ((SIDEBAR_MASTER_BAR_W - 1) as f32 * 0.75).round() as i32;
    app.handle_mouse(x75, my, true, false, None);
    assert!(app.mixer_drag.is_some());
    assert!(
        (145..=155).contains(&app.lock().master_volume),
        "master drag should land near 150%, got {}",
        app.lock().master_volume
    );
    app.handle_mouse(
        SIDEBAR_MASTER_BAR_X + SIDEBAR_MASTER_BAR_W + 20,
        my,
        true,
        false,
        None,
    );
    assert_eq!(app.lock().master_volume, MAX_MASTER_VOLUME);
    app.handle_mouse(
        SIDEBAR_MASTER_BAR_X + SIDEBAR_MASTER_BAR_W,
        my,
        false,
        false,
        None,
    );
    assert!(app.mixer_drag.is_none());
    assert!(click_spot(&mut app, Action::MixerMasterReset));
    assert_eq!(app.lock().master_volume, 100);

    // Drag channel 1's fader to max, to zero, and release.
    let cy = SIDEBAR_MIX_Y + SIDEBAR_MIX_ROW_H / 2;
    let c_mid = SIDEBAR_MIX_VOL_BAR_X + SIDEBAR_MIX_VOL_BAR_W / 2;
    app.handle_mouse(c_mid, cy, true, false, None);
    assert!(app.mixer_drag.is_some());
    assert!(
        (95..=105).contains(&app.lock().channel_volume[0]),
        "middle of channel fader should land near 100%, got {}",
        app.lock().channel_volume[0]
    );
    app.handle_mouse(
        SIDEBAR_MIX_VOL_BAR_X + SIDEBAR_MIX_VOL_BAR_W - 1,
        cy,
        true,
        false,
        None,
    );
    assert_eq!(app.lock().channel_volume[0], MAX_CHANNEL_VOLUME);
    app.handle_mouse(SIDEBAR_MIX_VOL_BAR_X - 10, cy, true, false, None);
    assert_eq!(app.lock().channel_volume[0], 0);
    app.handle_mouse(SIDEBAR_MIX_VOL_BAR_X, cy, false, false, None);
    assert!(app.mixer_drag.is_none());
    // Other channels were not touched.
    assert_eq!(app.lock().channel_volume[1], 100);

    // Clicking the numeric volume readout resets that channel to 100%.
    assert!(click_spot(&mut app, Action::MixerVolumeReset(0)));
    assert_eq!(app.lock().channel_volume[0], 100);
}

#[test]
fn fx_assist_picker_sliders_keyboard_and_apply_next() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Pattern;
    app.cursor_row = 5;
    app.cursor_channel = 1;
    app.cursor_pos = 7;

    // Enter opens FX Assist on an empty cell with the default Set Volume entry.
    app.handle_keys(&[Key::Enter], false, false);
    match &app.dialog {
        Some(Dialog::FxAssist(st)) => {
            assert_eq!(st.def().code, "C");
            assert_eq!((st.target_row, st.target_ch), (5, 1));
            assert_eq!(st.param, 0x20);
        }
        other => panic!("expected FxAssist dialog, got {other:?}"),
    }
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    app.hotspots = spots;
    assert!(app
        .hotspots
        .iter()
        .any(|h| matches!(h.action, Action::FxAssistApply)));
    assert!(app
        .hotspots
        .iter()
        .any(|h| matches!(h.action, Action::FxAssistSelect(_))));

    // Catalog navigation: select Vibrato by clicking its card hotspot.
    let vidx = fx_assist::def_index("4").unwrap();
    assert!(click_spot(&mut app, Action::FxAssistSelect(vidx)));
    match &app.dialog {
        Some(Dialog::FxAssist(st)) => {
            assert_eq!(st.def().code, "4");
            assert_eq!(st.param, 0x44);
        }
        other => panic!("expected FxAssist dialog, got {other:?}"),
    }
    // Up/Down wraps around the catalog.
    app.handle_keys(&[Key::Down], false, false);
    assert_eq!(
        match &app.dialog {
            Some(Dialog::FxAssist(st)) => st.def().code,
            _ => "",
        },
        "5"
    );
    app.handle_keys(&[Key::Up], false, false);
    assert_eq!(
        match &app.dialog {
            Some(Dialog::FxAssist(st)) => st.def().code,
            _ => "",
        },
        "4"
    );
    // Tab switches to Depth; Right adjusts the active control by its step.
    app.handle_keys(&[Key::Tab], false, false);
    app.handle_keys(&[Key::Right], false, false);
    assert!(matches!(
        &app.dialog,
        Some(Dialog::FxAssist(st)) if st.param == 0x45 && st.active_control == 1
    ));
    // Clicking the Speed slider at 75% sets high nibble to round(0.75*15)=11.
    let (sx, sy, sw, _) = fx_assist::slider_rect(0);
    let click_x = sx + sw * 3 / 4;
    let click_y = sy + 4;
    app.handle_mouse(click_x, click_y, true, false, None);
    app.handle_mouse(click_x, click_y, false, false, None);
    assert!(matches!(
        &app.dialog,
        Some(Dialog::FxAssist(st)) if st.param == 0xB5
    ));
    // Drag the slider toward 25% and release.
    let drag_x = sx + sw / 4;
    app.handle_mouse(sx + sw / 2, click_y, true, false, None);
    app.handle_mouse(drag_x, click_y + 40, true, false, None);
    assert!(matches!(
        &app.dialog,
        Some(Dialog::FxAssist(st)) if (st.param >> 4) <= 4 && (st.param & 0x0F) == 5
    ));
    app.handle_mouse(drag_x, click_y + 40, false, false, None);
    // Mouse wheel over a slider adjusts its active control.
    let before = match &app.dialog {
        Some(Dialog::FxAssist(st)) => st.param,
        _ => 0,
    };
    app.handle_mouse(click_x, click_y, false, false, Some((0.0, 1.0)));
    let after = match &app.dialog {
        Some(Dialog::FxAssist(st)) => st.param,
        _ => 0,
    };
    assert_ne!(before, after);
    // Quick fraction key 3 sets the active (Speed) control to 50% of 15 = 8.
    app.handle_keys(&[Key::Key3], false, false);
    assert!(matches!(
        &app.dialog,
        Some(Dialog::FxAssist(st)) if st.param >> 4 == 8
    ));
    // Enter applies and closes; the cell holds the chosen FX and undo restores it.
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(5, 1, 4);
        assert_eq!(cell.effect, FX_VIBRATO);
        assert_eq!(cell.param, 0x85);
        assert!(eng.module.modified);
    }
    app.do_undo();
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(5, 1, 4);
        assert_eq!(cell.effect, 0);
        assert_eq!(cell.param, 0);
    }

    // Empty cells remember the last effect used in this session (Vibrato).
    app.cursor_row = 5;
    app.cursor_channel = 1;
    app.handle_keys(&[Key::Enter], false, false);
    assert!(matches!(
        &app.dialog,
        Some(Dialog::FxAssist(st)) if st.def().code == "4"
    ));
    // Pick Set Volume, set 75% (48 = 0x30) and use Apply+Next.
    assert!(click_spot(
        &mut app,
        Action::FxAssistSelect(fx_assist::def_index("C").unwrap())
    ));
    app.handle_keys(&[Key::Key4], false, false); // 75% of 64 = 48 (0x30)
    assert!(matches!(
        &app.dialog,
        Some(Dialog::FxAssist(st)) if st.param == 0x30
    ));
    app.handle_keys(&[Key::Enter], true, false); // Shift+Enter: apply + next row
    match &app.dialog {
        Some(Dialog::FxAssist(st)) => {
            assert_eq!((st.target_row, st.target_ch), (6, 1));
            assert_eq!(st.def().code, "C");
            assert_eq!(st.param, 0x30);
        }
        other => panic!("apply+next should keep dialog open, got {other:?}"),
    }
    assert_eq!(app.cursor_row, 6);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(5, 1, 4);
        assert_eq!(cell.effect, FX_SET_VOLUME);
        assert_eq!(cell.param, 0x30);
    }
    // Escape cancels and leaves row 6 untouched.
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(6, 1, 4);
        assert_eq!(cell.effect, 0);
        assert_eq!(cell.param, 0);
    }

    // Pattern Break uses decimal rows but stores BCD (row 32 -> 0x32).
    app.cursor_row = 6;
    app.cursor_channel = 1;
    app.handle_keys(&[Key::Enter], false, false);
    assert!(click_spot(
        &mut app,
        Action::FxAssistSelect(fx_assist::def_index("D").unwrap())
    ));
    app.execute_action(Action::FxAssistSetControl(0, 32));
    app.handle_keys(&[Key::Enter], false, false);
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(6, 1, 4);
        assert_eq!(cell.effect, FX_PATTERN_BREAK);
        assert_eq!(cell.param, 0x32);
        assert_eq!(cell.effect_label(), ['D', '3', '2']);
    }

    // Existing FX loads into its matching picker entry, and Clear removes it.
    app.handle_keys(&[Key::Enter], false, false);
    assert!(matches!(
        &app.dialog,
        Some(Dialog::FxAssist(st)) if st.def().code == "D" && st.param == 0x32
    ));
    assert!(click_spot(&mut app, Action::FxAssistClear));
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(6, 1, 4);
        assert_eq!(cell.effect, 0);
        assert_eq!(cell.param, 0);
    }

    // FX presets apply raw parameter bytes (Set Volume Full = 0x40).
    app.handle_keys(&[Key::Enter], false, false);
    assert!(click_spot(
        &mut app,
        Action::FxAssistSelect(fx_assist::def_index("C").unwrap())
    ));
    assert!(click_spot(&mut app, Action::FxAssistSetParam(0x40)));
    assert!(matches!(
        &app.dialog,
        Some(Dialog::FxAssist(st)) if st.param == 0x40
    ));
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(6, 1, 4);
        assert_eq!(cell.effect, 0);
    }
}

#[test]
fn arranger_lane_picker_playback_materialize_and_project_roundtrip() {
    let mut m = Module::new(4);
    m.patterns[0].resize_rows(4, 4);
    m.patterns.push(Pattern::new(4, 4));
    m.orders = vec![0, 0];
    m.patterns[0].set(
        0,
        0,
        4,
        Cell {
            note: 49,
            instrument: 1,
            ..Cell::default()
        },
    );
    m.patterns[0].set(
        0,
        2,
        4,
        Cell {
            note: 40,
            instrument: 1,
            ..Cell::default()
        },
    );
    m.patterns[1].set(
        0,
        2,
        4,
        Cell {
            note: 55,
            instrument: 1,
            ..Cell::default()
        },
    );
    m.patterns[1].set(
        0,
        3,
        4,
        Cell {
            note: 60,
            instrument: 1,
            ..Cell::default()
        },
    );
    let mut app = make_app(m);
    app.screen = Screen::Arranger;
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    assert!(frame.px.iter().any(|&p| p != 0));
    assert!(spots
        .iter()
        .any(|h| h.action == Action::Tab(Screen::Arranger)));
    assert!(spots.iter().any(|h| h.action == Action::ArrangerPickLane));
    assert!(spots
        .iter()
        .any(|h| h.action == Action::ArrangerMaterializeSlot));
    assert!(spots.iter().any(|h| h.action == Action::SaveProject));

    // Enter opens the lane picker; clicking pattern P01 assigns it to ch 3.
    app.select_arranger_cell(0, 2);
    app.handle_keys(&[Key::Enter], false, false);
    assert!(matches!(
        &app.dialog,
        Some(Dialog::LanePicker(st)) if st.slot == 0 && st.ch == 2 && st.selected == 0
    ));
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert!(spots.iter().any(|h| h.action == Action::LanePickChoose(3)));
    assert!(click_spot(&mut app, Action::LanePickChoose(3)));
    assert!(app.dialog.is_none());
    assert_eq!(app.lock().module.lane_ref(0, 2), LaneRef::Pattern(1));

    // O toggles OFF; Delete restores Primary; O again leaves ch 4 silent.
    app.select_arranger_cell(0, 3);
    app.handle_keys(&[Key::O], false, false);
    assert_eq!(app.lock().module.lane_ref(0, 3), LaneRef::Off);
    app.handle_keys(&[Key::Delete], false, false);
    assert_eq!(app.lock().module.lane_ref(0, 3), LaneRef::Primary);
    app.handle_keys(&[Key::O], false, false);
    assert_eq!(app.lock().module.lane_ref(0, 3), LaneRef::Off);
    assert_eq!(app.lock().module.arranger_override_count(), 2);

    // Resolved playback uses the mixed lanes and mutes the OFF lane.
    app.execute_action(Action::PlaySong);
    {
        let eng = app.lock();
        assert_eq!(eng.channel_note(0), 49);
        assert_eq!(eng.channel_note(2), 55);
        assert_eq!(eng.channel_note(3), 0);
    }
    app.execute_action(Action::Stop);

    // Ctrl+Shift+S opens the project save dialog with a .loomtrak default.
    let dir = temp_dir("arranger");
    app.handle_keys(&[Key::S], true, true);
    match &app.dialog {
        Some(Dialog::File(st)) => {
            assert_eq!(st.mode, FileMode::SaveProject);
            assert!(st.filename.ends_with(".loomtrak"));
        }
        other => panic!("expected project save dialog, got {other:?}"),
    }
    app.dialog = None;
    // Ctrl+Shift+M jumps to the Arranger from another screen.
    app.screen = Screen::Pattern;
    app.handle_keys(&[Key::M], true, true);
    assert_eq!(app.screen, Screen::Arranger);

    // Native project save preserves the matrix non-destructively.
    let project_path = dir.join("mix.loomtrak");
    app.perform_save(project_path.clone(), FileMode::SaveProject);
    assert!(project_path.exists());
    // Quick save on a project path writes the native project again.
    app.set_arranger_lane(0, 1, LaneRef::Off);
    app.handle_keys(&[Key::S], false, true);
    let quick = loomtrak::load_module(&project_path).unwrap();
    assert_eq!(quick.lane_ref(0, 1), LaneRef::Off);
    app.set_arranger_lane(0, 1, LaneRef::Primary);
    app.perform_save(project_path.clone(), FileMode::SaveProject);
    let loaded = loomtrak::load_module(&project_path).unwrap();
    assert_eq!(loaded.lane_ref(0, 2), LaneRef::Pattern(1));
    assert_eq!(loaded.lane_ref(0, 3), LaneRef::Off);
    assert_eq!(loaded.lane_ref(0, 0), LaneRef::Primary);
    assert_eq!(loaded.orders, vec![0, 0]);

    // Save Project dialog appends .loomtrak and saves through file_confirm.
    app.last_dir = dir.clone();
    app.open_file_browser(FileMode::SaveProject);
    match &app.dialog {
        Some(Dialog::File(st)) => {
            assert_eq!(st.mode, FileMode::SaveProject);
            assert!(st.filename.ends_with(".loomtrak"));
        }
        other => panic!("expected project save dialog, got {other:?}"),
    }
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    let ui_project = dir.join("untitled.loomtrak");
    assert!(ui_project.exists(), "missing {}", ui_project.display());
    assert_eq!(
        loomtrak::load_module(&ui_project).unwrap().lane_ref(0, 2),
        LaneRef::Pattern(1)
    );

    // Open dialog lists the project file.
    app.last_dir = dir.clone();
    app.open_file_browser(FileMode::OpenModule);
    match &app.dialog {
        Some(Dialog::File(st)) => assert!(st
            .entries
            .iter()
            .any(|e| e.name == "mix.loomtrak" && !e.is_dir)),
        other => panic!("expected file dialog, got {other:?}"),
    }
    app.dialog = None;

    // Materialize slot 0 into a new pattern: combines lanes into P02 and
    // clears that slot's overrides.
    app.select_arranger_cell(0, 0);
    app.execute_action(Action::ArrangerMaterializeSlot);
    {
        let eng = app.lock();
        assert_eq!(eng.module.orders[0], 2);
        assert_eq!(eng.module.patterns.len(), 3);
        assert_eq!(eng.module.lane_ref(0, 2), LaneRef::Primary);
        assert_eq!(eng.module.lane_ref(0, 3), LaneRef::Primary);
        assert!(!eng.module.has_arranger_overrides());
        let pat = &eng.module.patterns[2];
        assert_eq!(pat.get(0, 0, 4).note, 49);
        assert_eq!(pat.get(0, 2, 4).note, 55);
        assert_eq!(pat.get(0, 3, 4).note, 0);
    }

    // Saving XM flattens any active arranger overrides and reports it.
    app.set_arranger_lane(1, 3, LaneRef::Pattern(1));
    let xm_path = dir.join("flat.xm");
    app.perform_save(xm_path.clone(), FileMode::SaveModule);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("arranger flattened"));
    let flat = loomtrak::load_module(&xm_path).unwrap();
    assert!(flat.arranger.is_none());
    assert!(!flat.has_arranger_overrides());
    let slot1_pat = flat.pattern_for_order(1);
    let p = flat.pattern_at(slot1_pat).unwrap();
    assert_eq!(p.get(0, 0, 4).note, 49);
    assert_eq!(p.get(0, 3, 4).note, 60);

    // Slot add copies overrides after the current slot.
    app.set_arranger_lane(0, 1, LaneRef::Off);
    app.select_arranger_slot(0);
    app.execute_action(Action::OrderAdd);
    assert_eq!(app.lock().module.orders.len(), 3);
    assert_eq!(app.lock().module.lane_ref(1, 1), LaneRef::Off);
    assert_eq!(app.selected_order, 1);

    // Clicking an arranger cell selects it and opens the picker; Esc cancels.
    app.execute_action(Action::Tab(Screen::Arranger));
    app.scroll_channel = 0;
    app.selected_order = 0;
    app.cursor_channel = 0;
    let cx = ARR_GUTTER + ARR_CELL_W + 10;
    let cy = ARR_ROWS_Y + ARR_ROW_H + 5;
    app.handle_mouse(cx, cy, true, false, None);
    app.handle_mouse(cx, cy, false, false, None);
    assert!(matches!(
        &app.dialog,
        Some(Dialog::LanePicker(st)) if st.slot == 1 && st.ch == 1
    ));
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
}

#[test]
fn gui_mod_export_dialog_and_roundtrip() {
    let dir = temp_dir("modexport");
    // A simple 4-channel module converts without warnings.
    let mut m = Module::new(4);
    m.name = "Simple Mod".into();
    m.orders = vec![0, 0];
    let mut ins = Instrument::default();
    ins.name = "Wave".into();
    ins.samples.push(Sample {
        name: "Wave".into(),
        data: (0..200).map(|i| ((i as f32) * 0.1).sin() * 0.5).collect(),
        volume: 60,
        finetune: 0,
        panning: 128,
        rel_note: 0,
        loop_start: 0,
        loop_length: 0,
        loop_type: LoopType::None,
        bits: 16,
    });
    ins.sample_map = [0; 96];
    m.instruments[0] = ins;
    m.patterns[0].set(
        0,
        0,
        4,
        Cell {
            note: 49,
            instrument: 1,
            volume: 0x30,
            effect: 0,
            param: 0,
        },
    );
    m.patterns[0].set(
        4,
        1,
        4,
        Cell {
            note: 55,
            instrument: 1,
            volume: 0,
            effect: FX_VOLUME_SLIDE,
            param: 0x02,
        },
    );
    let mut app = make_app(m);
    app.last_dir = dir.clone();
    app.execute_action(Action::ExportMod);
    match &app.dialog {
        Some(Dialog::File(st)) => {
            assert_eq!(st.mode, FileMode::ExportMod);
            assert_eq!(st.filename, "Simple_Mod.mod");
        }
        _ => panic!("expected export dialog"),
    }
    app.handle_keys(&[Key::Enter], false, false);
    assert!(
        app.dialog.is_none(),
        "clean export should not show warnings: {:?}",
        app.dialog
    );
    let path = dir.join("Simple_Mod.mod");
    assert!(path.exists());
    let loaded = ft4_load_mod(&path);
    assert_eq!(loaded.name, "Simple Mod");
    assert_eq!(loaded.orders, vec![0, 0]);
    assert_eq!(loaded.channels, 4);
    let c0 = loaded.patterns[0].get(0, 0, 4);
    assert_eq!(c0.note, 49);
    assert_eq!(c0.instrument, 1);
    assert_eq!(c0.effect, FX_SET_VOLUME);
    assert_eq!(c0.param, 0x20);
    let c1 = loaded.patterns[0].get(4, 1, 4);
    assert_eq!(c1.note, 55);
    assert_eq!(c1.effect, FX_VOLUME_SLIDE);
    let smp = &loaded.instruments[0].samples[0];
    assert_eq!(smp.data.len(), 200);
    assert_eq!(smp.volume, 60);
    assert_eq!(smp.bits, 8);

    // Exporting the 8-channel demo produces warnings in a message dialog.
    let mut app = make_app(build_demo_song());
    app.last_dir = dir.clone();
    app.execute_action(Action::ExportMod);
    app.handle_keys(&[Key::Enter], false, false);
    assert!(
        matches!(app.dialog, Some(Dialog::Message { .. })),
        "expected warning dialog"
    );
    let demo_mod = dir.join("Neon_Circuit.mod");
    assert!(demo_mod.exists());
    let loaded_demo = ft4_load_mod(&demo_mod);
    assert_eq!(loaded_demo.channels, 4);
    assert_eq!(loaded_demo.orders.len(), 6);
    // Enter closes the warning dialog.
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
}

fn ft4_load_mod(path: &std::path::Path) -> Module {
    loomtrak::modfile::load_mod(path).unwrap()
}

#[test]
fn channel_pager_and_engine_badge_hotspots() {
    let mut m = build_demo_song();
    m.channels = 26;
    for pat in &mut m.patterns {
        pat.resize_channels(26, 7);
    }
    let mut app = make_app(m);
    // Top-bar engine badge toggles XM linear <-> ProTracker Amiga.
    assert!(app.lock().module.linear());
    assert!(click_spot(&mut app, Action::ToggleLinear));
    assert!(!app.lock().module.linear());
    assert!(click_spot(&mut app, Action::ToggleLinear));
    assert!(app.lock().module.linear());

    // Page 0 exposes channels 0..9; wheel over the channel panel pages to 1.
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert!(spots.iter().any(|h| h.action == Action::ChannelMute(9)));
    assert!(!spots.iter().any(|h| h.action == Action::ChannelMute(10)));
    app.hotspots = spots;
    app.handle_mouse(560, 60, false, false, Some((0.0, -1.0)));
    assert_eq!(app.ch_page, 1);
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.hotspots = spots;
    assert!(app
        .hotspots
        .iter()
        .any(|h| h.action == Action::ChannelMute(10)));
    assert!(!app
        .hotspots
        .iter()
        .any(|h| h.action == Action::ChannelMute(0)));
    assert!(click_spot(&mut app, Action::ChannelMute(11)));
    assert!(app.lock().mute[11]);
}

#[test]
fn all_screens_and_dialogs_render_without_panicking() {
    let mut app = make_app(build_demo_song());
    for scr in [
        Screen::Pattern,
        Screen::Instrument,
        Screen::Sample,
        Screen::Orders,
        Screen::Arranger,
        Screen::Jam,
        Screen::Help,
    ] {
        app.screen = scr;
        let (frame, spots) = {
            let eng = app.lock();
            render::render(&app, &eng)
        };
        assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
        assert!(
            frame.px.iter().any(|&p| p != 0),
            "screen {scr:?} rendered completely black"
        );
        assert!(
            !spots.is_empty(),
            "screen {scr:?} should expose clickable hotspots"
        );
    }
    // Dialogs.
    app.dialog = Some(Dialog::Message {
        title: "Test".into(),
        lines: vec!["Hello world".into()],
        error: false,
    });
    let _ = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.dialog = Some(Dialog::Confirm {
        title: "Confirm".into(),
        message: "Are you sure?".into(),
        action: ConfirmAction::NewModule,
    });
    let _ = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.dialog = Some(Dialog::Prompt {
        title: "Name".into(),
        value: "abc".into(),
        action: PromptAction::RenameModule,
        max_len: 20,
        help: "help".into(),
    });
    let _ = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.dialog = None;
    app.open_file_browser(FileMode::OpenModule);
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert!(spots.iter().any(|h| h.action == Action::FileCancel));
    assert!(spots.iter().any(|h| h.action == Action::FileConfirm));
}

#[test]
fn instrument_and_sample_screens_keyboard_preview() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    let before_flags = app.lock().module.instruments[0].vol_env.flags;
    // Plain piano keys must audition the instrument, not edit patterns or toggle flags.
    app.handle_keys(&[Key::S], false, false);
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(50)); // D# in octave 4
    assert_eq!(
        app.lock().module.instruments[0].vol_env.flags,
        before_flags,
        "plain S is a piano key in F3, not a sustain toggle"
    );
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 0);
    let mut buf = vec![0.0f32; 256];
    app.lock().render(&mut buf);
    assert!(
        buf.iter().any(|v| v.abs() > 0.0),
        "instrument preview should produce audio"
    );
    app.update_preview_hold(&[]);
    assert!(!app.preview_active);

    // Shift+letter still toggles envelope flags.
    app.handle_keys(&[Key::S], true, false);
    assert_ne!(app.lock().module.instruments[0].vol_env.flags, before_flags);
    assert!(!app.preview_active);

    // F4 previews the selected sample directly with the same piano keys.
    app.screen = Screen::Sample;
    app.handle_keys(&[Key::Z], false, false);
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(49)); // C in octave 4
    let mut buf = vec![0.0f32; 256];
    app.lock().render(&mut buf);
    assert!(
        buf.iter().any(|v| v.abs() > 0.0),
        "sample preview should produce audio"
    );
    app.update_preview_hold(&[]);
    assert!(!app.preview_active);
}

#[test]
fn midi_keyboard_preview_recording_and_sustain() {
    let mut app = make_app(build_demo_song());
    // F3 preview without touching the pattern.
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(49)); // middle C = C-4
    let mut buf = vec![0.0f32; 256];
    app.lock().render(&mut buf);
    assert!(buf.iter().any(|v| v.abs() > 0.0));
    app.update_preview_hold(&[]); // MIDI note still held: must not stop preview
    assert!(app.preview_active);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    assert!(!app.preview_active);

    // Out-of-range MIDI notes are ignored.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 5,
        velocity: 90,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 120,
        velocity: 90,
    });
    assert!(!app.preview_active);

    // Sustain pedal holds released notes until pedal up.
    app.handle_midi_event(MidiEvent::ControlChange {
        channel: 0,
        controller: 64,
        value: 127,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    assert!(app.preview_active, "sustain pedal keeps the note sounding");
    app.handle_midi_event(MidiEvent::ControlChange {
        channel: 0,
        controller: 64,
        value: 0,
    });
    assert!(!app.preview_active);

    // Pattern EDIT + note column records incoming MIDI notes and advances.
    app.screen = Screen::Pattern;
    app.edit_mode = true;
    app.cursor_row = 0;
    app.cursor_channel = 0;
    app.cursor_pos = 0;
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 62,
        velocity: 100,
    });
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 51); // D-4
    assert_eq!(app.cursor_row, 1);
    assert!(app.preview_active);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 62,
    });
    assert!(!app.preview_active);

    // Dialogs swallow MIDI events.
    app.dialog = Some(Dialog::Message {
        title: "test".into(),
        lines: vec!["busy".into()],
        error: false,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    assert!(!app.preview_active);
}

#[test]
fn edit_step_shortcuts_and_note_entry_spacing() {
    let mut app = make_app(Module::new(4));
    app.edit_mode = true;
    app.screen = Screen::Pattern;
    app.cursor_row = 0;
    app.cursor_channel = 0;
    app.cursor_pos = 0;

    // Ctrl+4 sets an edit step of four rows.
    app.handle_keys(&[Key::Key4], false, true);
    assert_eq!(app.edit_step, 4);
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 49);
    assert_eq!(app.cursor_row, 4);
    app.handle_keys(&[Key::X], false, false);
    assert_eq!(app.lock().module.patterns[0].get(4, 0, 4).note, 51);
    assert_eq!(app.cursor_row, 8);

    // Note-off uses the same edit step.
    app.handle_keys(&[Key::Key1], false, false);
    assert_eq!(app.lock().module.patterns[0].get(8, 0, 4).note, NOTE_OFF);
    assert_eq!(app.cursor_row, 12);

    // Ctrl+0 stays on the current row for repeated overdubs.
    app.handle_keys(&[Key::Key0], false, true);
    assert_eq!(app.edit_step, 0);
    app.cursor_row = 0;
    app.handle_keys(&[Key::Z], false, false);
    app.handle_keys(&[Key::X], false, false);
    assert_eq!(app.cursor_row, 0);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 51);

    // Ctrl+= / Ctrl+- step the edit step up and down, clamped to 0..=MAX.
    app.handle_keys(&[Key::Equal], false, true);
    assert_eq!(app.edit_step, 1);
    app.handle_keys(&[Key::Minus], false, true);
    app.handle_keys(&[Key::Minus], false, true);
    assert_eq!(app.edit_step, 0);
    app.handle_keys(&[Key::Equal], false, true);
    app.handle_keys(&[Key::Equal], false, true);
    assert_eq!(app.edit_step, 2);
    for _ in 0..200 {
        app.handle_keys(&[Key::Equal], false, true);
    }
    assert_eq!(app.edit_step, MAX_EDIT_STEP);

    // MIDI step entry advances by the same edit step from the cursor row.
    app.set_edit_step(4);
    app.cursor_row = 0;
    app.cursor_channel = 1;
    app.cursor_pos = 0;
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 100,
    });
    assert_eq!(app.lock().module.patterns[0].get(0, 1, 4).note, 53); // E-4
    assert_eq!(app.cursor_row, 4);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 64,
    });
}

#[test]
fn insert_and_delete_pattern_row_shortcuts() {
    let mut app = make_app(Module::new(4));
    app.edit_mode = true;
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        for r in 0..4u8 {
            pat.set(
                r as usize,
                0,
                4,
                Cell {
                    note: 49 + r,
                    instrument: 1,
                    ..Cell::default()
                },
            );
        }
        pat.set(
            2,
            1,
            4,
            Cell {
                note: 60,
                instrument: 2,
                ..Cell::default()
            },
        );
    }
    app.cursor_row = 1;
    app.cursor_channel = 0;
    app.cursor_pos = 0;

    // Insert pushes rows down in the cursor channel only.
    app.handle_keys(&[Key::Insert], false, false);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 49);
        assert_eq!(pat.get(1, 0, 4).note, 0);
        assert_eq!(pat.get(2, 0, 4).note, 50);
        assert_eq!(pat.get(3, 0, 4).note, 51);
        assert_eq!(pat.get(4, 0, 4).note, 52);
        assert_eq!(pat.get(2, 1, 4).note, 60);
    }
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.patterns[0].get(1, 0, 4).note, 50);

    // Shift+Delete removes the row and pulls rows below up.
    app.cursor_row = 1;
    app.cursor_channel = 0;
    app.handle_keys(&[Key::Delete], true, false);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 49);
        assert_eq!(pat.get(1, 0, 4).note, 51);
        assert_eq!(pat.get(2, 0, 4).note, 52);
        assert_eq!(pat.get(3, 0, 4).note, 0);
        assert_eq!(pat.get(2, 1, 4).note, 60);
    }

    // Both line operations require EDIT mode.
    app.edit_mode = false;
    let before = app.lock().module.patterns[0].clone();
    app.handle_keys(&[Key::Insert], false, false);
    app.handle_keys(&[Key::Delete], true, false);
    assert_eq!(app.lock().module.patterns[0], before);
}

#[test]
fn live_record_button_midi_and_keyboard_while_playing() {
    // 50000 Hz, 250 BPM, speed 1 => exactly 500 frames per row.
    let mut m = Module::new(2);
    m.channels = 2;
    m.speed = 1;
    m.bpm = 250;
    m.patterns[0].resize_rows(64, 2);
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.cursor_channel = 1;
    app.cursor_row = 10;
    app.cursor_pos = 3; // live record works outside the note column

    // The top-bar REC button arms live recording.
    assert!(click_spot(&mut app, Action::ToggleRecord));
    assert!(app.live_record);

    app.execute_action(Action::PlayPattern);
    assert_eq!(app.lock().row, 0);
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    {
        let eng = app.lock();
        let cell = eng.module.patterns[0].get(0, 1, 2);
        assert_eq!(cell.note, 49); // C-4
        assert_eq!(cell.instrument, 1);
    }
    assert_eq!(
        app.cursor_row, 10,
        "live record must not move the edit cursor"
    );
    assert!(app.preview_active);

    // Advance two rows and release: note-off lands at the release row.
    {
        let mut buf = vec![0.0f32; 2 * (2 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    assert_eq!(app.lock().row, 2);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 1, 2).note, 49);
        assert_eq!(eng.module.patterns[0].get(2, 1, 2).note, NOTE_OFF);
        assert_eq!(eng.module.patterns[0].get(2, 1, 2).instrument, 0);
    }
    assert!(!app.preview_active);

    // Computer-keyboard piano keys live-record too (even with cursor in FX).
    app.cursor_channel = 0;
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.lock().module.patterns[0].get(2, 0, 2).note, 49);
    assert!(app.preview_active);
    assert_eq!(app.cursor_row, 10);
    {
        let mut buf = vec![0.0f32; 2 * (2 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    assert_eq!(app.lock().row, 4);
    app.update_preview_hold(&[]);
    assert_eq!(app.lock().module.patterns[0].get(4, 0, 2).note, NOTE_OFF);
    assert!(!app.preview_active);

    // Disarming REC turns live recording off again.
    app.execute_action(Action::ToggleRecord);
    assert!(!app.live_record);
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 100,
    });
    assert_eq!(app.lock().module.patterns[0].get(4, 0, 2).note, NOTE_OFF);
    assert_eq!(app.lock().module.patterns[0].get(5, 0, 2).note, 0);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 64,
    });
    app.execute_action(Action::Stop);
}

#[test]
fn live_record_targets_playing_pattern_and_waits_for_sustain_release() {
    let mut m = Module::new(1);
    m.channels = 1;
    m.speed = 1;
    m.bpm = 250;
    m.patterns[0].resize_rows(64, 1);
    m.patterns.push(Pattern::new(64, 1));
    m.orders = vec![0, 1];
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.selected_order = 0; // view deliberately left on pattern 0
    app.cursor_channel = 0;
    app.cursor_row = 12;
    app.cursor_pos = 0;

    app.execute_action(Action::ToggleRecord);
    app.execute_action(Action::PlaySong);
    {
        let mut buf = vec![0.0f32; 2 * (65 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    let (song_pos, row) = {
        let eng = app.lock();
        (eng.song_pos, eng.row)
    };
    assert_eq!(song_pos, 1);
    assert_eq!(row, 1);

    app.handle_midi_event(MidiEvent::ControlChange {
        channel: 0,
        controller: 64,
        value: 127,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 67,
        velocity: 100,
    });
    // Written into the *playing* pattern (pattern 1), not the viewed one.
    assert_eq!(app.lock().module.patterns[1].get(1, 0, 1).note, 56); // G-4
    assert_eq!(app.lock().module.patterns[0].get(1, 0, 1).note, 0);

    // Releasing under sustain waits; pedal-up writes OFF at the release row.
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 67,
    });
    assert_eq!(app.lock().module.patterns[1].get(2, 0, 1).note, 0);
    {
        let mut buf = vec![0.0f32; 2 * (2 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    assert_eq!(app.lock().row, 3);
    app.handle_midi_event(MidiEvent::ControlChange {
        channel: 0,
        controller: 64,
        value: 0,
    });
    assert_eq!(app.lock().module.patterns[1].get(1, 0, 1).note, 56);
    assert_eq!(app.lock().module.patterns[1].get(3, 0, 1).note, NOTE_OFF);

    // Stopping clears held live-record state and releases the preview.
    app.execute_action(Action::Stop);
    assert!(app.live_recorded.is_empty());
    assert!(app.live_record, "REC stays armed until toggled off");
    app.execute_action(Action::ToggleRecord);
    assert!(!app.live_record);
}

#[test]
fn track_copy_paste_and_copy_scopes() {
    let mut app = make_app(Module::new(4));
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        pat.set(
            0,
            0,
            4,
            Cell {
                note: 49,
                instrument: 1,
                volume: 0x30,
                effect: FX_SET_SPEED,
                param: 6,
            },
        );
        pat.set(
            2,
            0,
            4,
            Cell {
                note: 55,
                instrument: 2,
                volume: 0x20,
                effect: FX_VIBRATO,
                param: 0x34,
            },
        );
        pat.set(
            63,
            0,
            4,
            Cell {
                note: 60,
                instrument: 3,
                ..Cell::default()
            },
        );
    }

    // Ctrl+Shift+C copies the whole current track, regardless of cursor row.
    app.cursor_channel = 0;
    app.cursor_row = 30;
    app.cursor_pos = 0;
    app.handle_keys(&[Key::C], true, true);
    {
        let clip = app.pattern_clip.as_ref().expect("track copied");
        assert_eq!(clip.rows, 64);
        assert_eq!(clip.cols, 1);
        assert_eq!(clip.scope, CopyScope::All);
    }

    // Whole-track paste anchors at row 0 of the destination channel.
    {
        let mut eng = app.lock();
        eng.module.patterns[0].set(
            10,
            1,
            4,
            Cell {
                note: 40,
                instrument: 4,
                volume: 0x40,
                effect: FX_TREMOLO,
                param: 0x12,
            },
        );
    }
    app.cursor_channel = 1;
    app.cursor_row = 20;
    app.handle_keys(&[Key::V], true, true);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        let c0 = pat.get(0, 1, 4);
        assert_eq!(c0.note, 49);
        assert_eq!(c0.instrument, 1);
        assert_eq!(c0.volume, 0x30);
        assert_eq!(c0.effect, FX_SET_SPEED);
        assert_eq!(c0.param, 6);
        assert_eq!(pat.get(2, 1, 4).note, 55);
        assert_eq!(pat.get(2, 1, 4).effect, FX_VIBRATO);
        assert_eq!(pat.get(63, 1, 4).note, 60);
        assert!(pat.get(10, 1, 4).is_empty());
    }
    assert_eq!(app.cursor_row, 0);
    assert_eq!(app.cursor_channel, 1);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, 63, 1, 1));

    // Undo restores the destination track, including overwritten blank rows.
    app.handle_keys(&[Key::Z], false, true);
    {
        let eng = app.lock();
        assert_eq!(eng.module.patterns[0].get(0, 1, 4).note, 0);
        assert_eq!(eng.module.patterns[0].get(10, 1, 4).note, 40);
    }

    // Copy scope cycle: ALL -> NOTE+INS -> NOTE -> ALL.
    app.handle_keys(&[Key::F], true, true);
    assert_eq!(app.copy_scope, CopyScope::NoteIns);
    app.cursor_channel = 0;
    app.handle_keys(&[Key::C], true, true);
    assert_eq!(app.pattern_clip.as_ref().unwrap().scope, CopyScope::NoteIns);
    // The scope captured with the copy is used by a later paste even if the
    // current scope setting is cycled in between.
    app.handle_keys(&[Key::F], true, true);
    assert_eq!(app.copy_scope, CopyScope::NoteOnly);
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        pat.set(
            0,
            2,
            4,
            Cell {
                note: 30,
                instrument: 9,
                volume: 0x25,
                effect: FX_VIBRATO,
                param: 0x33,
            },
        );
        pat.set(
            2,
            2,
            4,
            Cell {
                note: 31,
                instrument: 8,
                volume: 0x41,
                effect: 0,
                param: 0,
            },
        );
    }
    app.cursor_channel = 2;
    app.cursor_row = 0;
    app.handle_keys(&[Key::V], true, true);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        let c0 = pat.get(0, 2, 4);
        assert_eq!(c0.note, 49);
        assert_eq!(c0.instrument, 1);
        assert_eq!(c0.volume, 0x25, "target volume preserved");
        assert_eq!(c0.effect, FX_VIBRATO, "target effect preserved");
        assert_eq!(c0.param, 0x33);
        let c2 = pat.get(2, 2, 4);
        assert_eq!(c2.note, 55);
        assert_eq!(c2.instrument, 2);
        assert_eq!(c2.volume, 0x41);
    }

    // Block copy in NOTE-only scope leaves target instrument/volume/fx alone.
    {
        let mut eng = app.lock();
        eng.module.patterns[0].set(
            0,
            3,
            4,
            Cell {
                note: 10,
                instrument: 7,
                volume: 0x22,
                effect: FX_TONE_PORTA,
                param: 0x15,
            },
        );
    }
    app.cursor_channel = 0;
    app.cursor_row = 0;
    app.cursor_pos = 0;
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 0,
        ch: 0,
    });
    app.handle_keys(&[Key::C], false, true);
    assert_eq!(
        app.pattern_clip.as_ref().unwrap().scope,
        CopyScope::NoteOnly
    );
    app.cursor_channel = 3;
    app.cursor_row = 0;
    app.pattern_sel = None;
    app.handle_keys(&[Key::V], false, true);
    {
        let eng = app.lock();
        let c = eng.module.patterns[0].get(0, 3, 4);
        assert_eq!(c.note, 49);
        assert_eq!(c.instrument, 7, "NOTE scope keeps target instrument");
        assert_eq!(c.volume, 0x22);
        assert_eq!(c.effect, FX_TONE_PORTA);
        assert_eq!(c.param, 0x15);
    }

    // Cut in NOTE-only scope clears only the note field.
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 3,
        row: 0,
        ch: 3,
    });
    app.handle_keys(&[Key::X], false, true);
    {
        let eng = app.lock();
        let c = eng.module.patterns[0].get(0, 3, 4);
        assert_eq!(c.note, 0);
        assert_eq!(c.instrument, 7);
        assert_eq!(c.volume, 0x22);
        assert_eq!(c.effect, FX_TONE_PORTA);
    }
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.patterns[0].get(0, 3, 4).note, 49);

    // Cycle back to ALL and verify whole-track cut clears the entire channel.
    app.handle_keys(&[Key::F], true, true);
    assert_eq!(app.copy_scope, CopyScope::All);
    app.cursor_channel = 3;
    app.handle_keys(&[Key::X], true, true);
    assert_eq!(app.pattern_clip.as_ref().unwrap().scope, CopyScope::All);
    assert!(app.lock().module.patterns[0].get(0, 3, 4).is_empty());
    app.handle_keys(&[Key::Z], false, true);
    {
        let eng = app.lock();
        let c = eng.module.patterns[0].get(0, 3, 4);
        assert_eq!(c.note, 49);
        assert_eq!(c.instrument, 7);
        assert_eq!(c.volume, 0x22);
        assert_eq!(c.effect, FX_TONE_PORTA);
    }
}

#[test]
fn pattern_tools_fill_reverse_fade_echo_and_log_interp() {
    let mut m = Module::new(4);
    m.channels = 4;
    m.patterns[0].resize_rows(16, 4);
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        pat.set(
            0,
            0,
            4,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
    }

    // Fill Down tiles rows 0..=1 (note then rest) down to the pattern end.
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 1,
        ch: 0,
    });
    app.open_pattern_tools();
    assert!(matches!(app.dialog, Some(Dialog::PatternTools(_))));
    app.pattern_tools_apply();
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 49);
        assert_eq!(pat.get(1, 0, 4).note, 0);
        assert_eq!(pat.get(2, 0, 4).note, 49);
        assert_eq!(pat.get(4, 0, 4).note, 49);
        assert_eq!(pat.get(14, 0, 4).note, 49);
        assert_eq!(pat.get(15, 0, 4).note, 0);
    }
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.patterns[0].get(2, 0, 4).note, 0);

    // Reverse selected rows in channel 0.
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        for r in 0..4u8 {
            pat.set(
                r as usize,
                0,
                4,
                Cell {
                    note: 49 + r,
                    instrument: 1,
                    ..Cell::default()
                },
            );
        }
    }
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 3,
        ch: 0,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(1); // REVERSE
    app.pattern_tools_apply();
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 52);
        assert_eq!(pat.get(1, 0, 4).note, 51);
        assert_eq!(pat.get(2, 0, 4).note, 50);
        assert_eq!(pat.get(3, 0, 4).note, 49);
    }

    // Fade out channel 1, fade in channel 2 over rows 0..=3.
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 1,
        row: 3,
        ch: 1,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(2); // FADE OUT
    app.pattern_tools_apply();
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 2,
        row: 3,
        ch: 2,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(3); // FADE IN
    app.pattern_tools_apply();
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        let vols_out: Vec<u8> = (0..4).map(|r| pat.get(r, 1, 4).volume).collect();
        assert_eq!(vols_out, vec![0x50, 0x10 + 43, 0x10 + 21, 0x10]);
        let vols_in: Vec<u8> = (0..4).map(|r| pat.get(r, 2, 4).volume).collect();
        assert_eq!(vols_in, vec![0x10, 0x10 + 21, 0x10 + 43, 0x50]);
    }

    // Echo a one-row cell into channel 3: default offset 1, 3 copies, 50%.
    {
        let mut eng = app.lock();
        eng.module.patterns[0].set(
            0,
            3,
            4,
            Cell {
                note: 49,
                instrument: 1,
                volume: 0x50,
                effect: 0,
                param: 0,
            },
        );
    }
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 3,
        row: 0,
        ch: 3,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(4); // ECHO
    app.pattern_tools_apply();
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        for (r, expected_vol) in [(1usize, 32u8), (2, 16), (3, 8)] {
            let c = pat.get(r, 3, 4);
            assert_eq!(c.note, 49);
            assert_eq!(c.volume, 0x10 + expected_vol);
        }
    }

    // Logarithmic interpolation: ch2 rows 0..=4 from 64 down to 16.
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        for r in 0..5 {
            let mut cell = pat.get(r, 2, 4);
            cell.volume = 0;
            pat.set(r, 2, 4, cell);
        }
        let mut top = pat.get(0, 2, 4);
        top.volume = 0x50;
        pat.set(0, 2, 4, top);
        let mut bot = pat.get(4, 2, 4);
        bot.volume = 0x20; // volume 16
        pat.set(4, 2, 4, bot);
    }
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 2,
        row: 4,
        ch: 2,
    });
    app.open_pattern_tools();
    app.pattern_tools_select(5); // LOG INTERP
    app.pattern_tools_apply();
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(2, 2, 4).volume, 0x10 + 32);
        assert_eq!(pat.get(1, 2, 4).volume, 0x10 + 45);
        assert_eq!(pat.get(3, 2, 4).volume, 0x10 + 23);
    }

    // Apply without a selection reports an inline error and keeps the dialog.
    app.pattern_sel = None;
    app.open_pattern_tools();
    app.pattern_tools_apply();
    match &app.dialog {
        Some(Dialog::PatternTools(st)) => assert!(!st.message.is_empty()),
        _ => panic!("Pattern Tools should stay open on validation error"),
    }
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
}

#[test]
fn pattern_wrap_step_entry_crosses_into_next_order() {
    let mut m = Module::new(2);
    m.channels = 2;
    m.patterns[0].resize_rows(4, 2);
    m.patterns.push(Pattern::new(4, 2));
    m.orders = vec![0, 1];
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.edit_mode = true;
    app.screen = Screen::Pattern;
    app.cursor_row = 3;
    app.cursor_channel = 0;
    app.cursor_pos = 0;

    // Default: wraps within the current pattern.
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.lock().module.patterns[0].get(3, 0, 2).note, 49);
    assert_eq!(app.selected_order, 0);
    assert_eq!(app.cursor_row, 0);

    // Ctrl+W enables next-order wrap.
    app.handle_keys(&[Key::W], false, true);
    assert!(app.pattern_wrap_next);
    app.selected_order = 0;
    app.cursor_row = 3;
    app.cursor_pos = 0;
    app.handle_keys(&[Key::X], false, false); // D-4 at row 3, then next order row 0
    assert_eq!(app.lock().module.patterns[0].get(3, 0, 2).note, 51);
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.cursor_row, 0);

    // Overshooting with edit step 2 lands one row into the next pattern.
    app.set_edit_step(2);
    app.selected_order = 0;
    app.cursor_row = 3;
    app.cursor_pos = 0;
    app.handle_keys(&[Key::E], false, false); // E-4
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.cursor_row, 1);

    // At the last order there is nowhere next, so it wraps in place.
    app.set_edit_step(1);
    app.selected_order = 1;
    app.cursor_row = 3;
    app.cursor_pos = 0;
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.selected_order, 1);
    assert_eq!(app.cursor_row, 0);
}

#[test]
fn pattern_toolbar_buttons_toggle_editor_modes() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Pattern;

    assert!(click_spot(&mut app, Action::OpenPatternTools));
    assert!(matches!(app.dialog, Some(Dialog::PatternTools(_))));
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());

    assert!(click_spot(&mut app, Action::EditStepInc));
    assert_eq!(app.edit_step, 2);
    assert!(click_spot(&mut app, Action::EditStepDec));
    assert_eq!(app.edit_step, 1);

    assert!(click_spot(&mut app, Action::TogglePatternWrap));
    assert!(app.pattern_wrap_next);
    assert!(click_spot(&mut app, Action::CycleCopyScope));
    assert_eq!(app.copy_scope, CopyScope::NoteIns);
    assert!(click_spot(&mut app, Action::ToggleChordMode));
    assert!(app.chord_mode);
    let before = app.chord_type;
    assert!(click_spot(&mut app, Action::CycleChordType));
    assert_ne!(app.chord_type, before);

    // Switching tools via the modal list works by clicking the rendered row.
    app.open_pattern_tools();
    assert!(click_spot(&mut app, Action::PatternToolSelect(4)));
    match &app.dialog {
        Some(Dialog::PatternTools(st)) => assert_eq!(st.tool_index, 4),
        _ => panic!("Pattern Tools dialog expected"),
    }
    app.execute_action(Action::PatternToolCancel);
    assert!(app.dialog.is_none());
}

#[test]
fn chord_mode_spreads_notes_and_live_recording() {
    let mut app = make_app(Module::new(4));
    app.edit_mode = true;
    app.screen = Screen::Pattern;
    app.octave = 4;
    app.cursor_row = 0;
    app.cursor_channel = 0;
    app.cursor_pos = 0;

    // Ctrl+H enables chord mode (default MAJOR: root, +4, +7).
    app.handle_keys(&[Key::H], false, true);
    assert!(app.chord_mode);
    assert_eq!(app.chord_name(), "MAJOR");
    app.handle_keys(&[Key::Z], false, false); // C-4 -> C-4 E-4 G-4
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 0, 4).note, 49);
        assert_eq!(pat.get(0, 1, 4).note, 53);
        assert_eq!(pat.get(0, 2, 4).note, 56);
        assert_eq!(pat.get(0, 3, 4).note, 0);
        assert_eq!(pat.get(0, 1, 4).instrument, 1);
    }
    // Note-off spreads across the same chord channels.
    app.handle_keys(&[Key::Key1], false, false);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(1, 0, 4).note, NOTE_OFF);
        assert_eq!(pat.get(1, 1, 4).note, NOTE_OFF);
        assert_eq!(pat.get(1, 2, 4).note, NOTE_OFF);
        assert_eq!(pat.get(1, 3, 4).note, 0);
    }

    // Ctrl+Shift+H cycles chord type; starting on channel 1 uses 1..=3.
    app.handle_keys(&[Key::H], true, true);
    assert_eq!(app.chord_name(), "MINOR");
    app.cursor_row = 2;
    app.cursor_channel = 1;
    app.cursor_pos = 0;
    app.handle_keys(&[Key::Z], false, false);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(2, 1, 4).note, 49);
        assert_eq!(pat.get(2, 2, 4).note, 52);
        assert_eq!(pat.get(2, 3, 4).note, 56);
    }

    // Live-recorded chord: written across channels and OFF'd on release.
    let mut m = Module::new(4);
    m.channels = 4;
    m.speed = 1;
    m.bpm = 250;
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut live = App::new(engine, false, "test".into(), None);
    live.screen = Screen::Pattern;
    live.cursor_channel = 1;
    live.cursor_pos = 0;
    live.chord_mode = true; // MAJOR
    live.execute_action(Action::ToggleRecord);
    live.execute_action(Action::PlayPattern);
    live.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    {
        let eng = live.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(0, 1, 4).note, 49);
        assert_eq!(pat.get(0, 2, 4).note, 53);
        assert_eq!(pat.get(0, 3, 4).note, 56);
    }
    {
        let mut buf = vec![0.0f32; 2 * (2 * 500 + 1)];
        live.lock().render(&mut buf);
    }
    live.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    {
        let eng = live.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(2, 1, 4).note, NOTE_OFF);
        assert_eq!(pat.get(2, 2, 4).note, NOTE_OFF);
        assert_eq!(pat.get(2, 3, 4).note, NOTE_OFF);
    }
    live.execute_action(Action::Stop);
}

fn launchkey_cc(controller: u8, value: u8) -> MidiInputEvent {
    MidiInputEvent {
        event: MidiEvent::ControlChange {
            channel: 15,
            controller,
            value,
        },
        port: MidiPortKind::LaunchkeyDaw,
    }
}

fn launchkey_note(channel: u8, note: u8, velocity: u8) -> MidiInputEvent {
    MidiInputEvent {
        event: MidiEvent::NoteOn {
            channel,
            note,
            velocity,
        },
        port: MidiPortKind::LaunchkeyDaw,
    }
}

#[test]
fn launchkey_transport_navigation_and_knobs() {
    let mut m = Module::new(4);
    m.channels = 4;
    m.orders = vec![0, 0];
    m.patterns[0].resize_rows(64, 4);
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.cursor_row = 0;
    app.cursor_channel = 0;

    // Play toggles transport (Play from cursor; second press stops).
    app.handle_midi_input_event(launchkey_cc(115, 127));
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak::engine::PlayMode::Song);
    app.handle_midi_input_event(launchkey_cc(115, 127));
    assert!(!app.lock().playing);

    // Shift+Play loops the current pattern.
    app.handle_midi_input_event(launchkey_cc(108, 127));
    assert!(app.launchkey_shift);
    app.handle_midi_input_event(launchkey_cc(115, 127));
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak::engine::PlayMode::Pattern);
    app.execute_action(Action::Stop);
    app.handle_midi_input_event(launchkey_cc(108, 0));
    assert!(!app.launchkey_shift);

    // Record arms live recording and starts a pattern loop when stopped.
    app.handle_midi_input_event(launchkey_cc(117, 127));
    assert!(app.live_record);
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak::engine::PlayMode::Pattern);
    app.handle_midi_input_event(launchkey_cc(117, 127));
    assert!(!app.live_record);
    assert!(app.lock().playing, "record disarm leaves playback running");
    app.execute_action(Action::Stop);

    // Scene Launch (>) starts pattern playback.
    app.handle_midi_input_event(launchkey_cc(104, 127));
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak::engine::PlayMode::Pattern);
    app.execute_action(Action::Stop);

    // Shift + Arp/Fixed Chord (CC103/102) steps channels; plain press ignores.
    app.cursor_channel = 0;
    app.handle_midi_input_event(launchkey_cc(103, 127));
    assert_eq!(app.cursor_channel, 0);
    app.handle_midi_input_event(launchkey_cc(108, 127));
    app.handle_midi_input_event(launchkey_cc(103, 127));
    assert_eq!(app.cursor_channel, 3);
    app.handle_midi_input_event(launchkey_cc(102, 127));
    assert_eq!(app.cursor_channel, 0);
    app.handle_midi_input_event(launchkey_cc(108, 0));

    // Knob 1: Tempo 40..240.
    app.handle_midi_input_event(launchkey_cc(21, 127));
    assert_eq!(app.lock().module.bpm, 240);
    assert_eq!(app.lock().bpm, 240);
    app.handle_midi_input_event(launchkey_cc(21, 0));
    assert_eq!(app.lock().module.bpm, 40);

    // Knob 2: Swing 20..80 (50 = straight).
    app.handle_midi_input_event(launchkey_cc(22, 127));
    assert_eq!(app.lock().swing, 80);
    app.handle_midi_input_event(launchkey_cc(22, 64));
    assert_eq!(app.lock().swing, 50);
    app.handle_midi_input_event(launchkey_cc(22, 0));
    assert_eq!(app.lock().swing, 20);

    // Knob 3: Speed 1..31.
    app.handle_midi_input_event(launchkey_cc(23, 127));
    assert_eq!(app.lock().module.speed, 31);
    assert_eq!(app.lock().speed, 31);
    app.handle_midi_input_event(launchkey_cc(23, 0));
    assert_eq!(app.lock().module.speed, 1);

    // Knob 4: Global volume 0..64.
    app.handle_midi_input_event(launchkey_cc(24, 0));
    assert_eq!(app.lock().global_volume, 0);
    app.handle_midi_input_event(launchkey_cc(24, 127));
    assert_eq!(app.lock().global_volume, 64);

    // Knob 5: Edit step 0..64.
    app.handle_midi_input_event(launchkey_cc(25, 127));
    assert_eq!(app.edit_step, MAX_EDIT_STEP);
    app.handle_midi_input_event(launchkey_cc(25, 0));
    assert_eq!(app.edit_step, 0);

    // Knob 6: Instrument 1..128.
    app.handle_midi_input_event(launchkey_cc(26, 127));
    assert_eq!(app.selected_instrument, MAX_INSTRUMENTS as u8);
    app.handle_midi_input_event(launchkey_cc(26, 0));
    assert_eq!(app.selected_instrument, 1);

    // Knob 7: selected channel.
    app.handle_midi_input_event(launchkey_cc(27, 127));
    assert_eq!(app.cursor_channel, 3);
    app.handle_midi_input_event(launchkey_cc(27, 0));
    assert_eq!(app.cursor_channel, 0);

    // Shift + knob 4 controls master volume; Shift + knob 7 controls the
    // selected channel's mixer fader without moving the cursor channel.
    app.handle_midi_input_event(launchkey_cc(108, 127));
    app.handle_midi_input_event(launchkey_cc(24, 64));
    assert_eq!(app.lock().master_volume, 101);
    assert_eq!(app.lock().global_volume, 64);
    app.cursor_channel = 2;
    app.handle_midi_input_event(launchkey_cc(27, 127));
    assert_eq!(app.lock().channel_volume[2], MAX_CHANNEL_VOLUME);
    assert_eq!(app.cursor_channel, 2);
    app.handle_midi_input_event(launchkey_cc(108, 0));
    assert!(!app.launchkey_shift);
    // Plain knob 4 still changes only XM global volume.
    app.handle_midi_input_event(launchkey_cc(24, 0));
    assert_eq!(app.lock().global_volume, 0);
    assert_eq!(app.lock().master_volume, 101);

    // Knob 8: selected order.
    app.handle_midi_input_event(launchkey_cc(28, 127));
    assert_eq!(app.selected_order, 1);
    app.handle_midi_input_event(launchkey_cc(28, 0));
    assert_eq!(app.selected_order, 0);

    // MIDI real-time Start/Stop from standalone Play button firmware.
    app.handle_midi_event(MidiEvent::RealTime { status: 0xFA });
    assert!(app.lock().playing);
    app.handle_midi_event(MidiEvent::RealTime { status: 0xFC });
    assert!(!app.lock().playing);
}

#[test]
fn launchkey_session_pads_ssm_modes_and_drum_pads() {
    let mut m = Module::new(4);
    m.channels = 4;
    m.orders = vec![0, 0];
    m.patterns[0].resize_rows(64, 4);
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;

    // Default Session layout: top row pads mute channels 1..8 and are not notes.
    assert_eq!(app.launchkey_pad_mode, 2);
    app.handle_midi_input_event(launchkey_note(0, 96, 100));
    assert!(app.lock().mute[0]);
    assert!(!app.preview_active);
    app.handle_midi_input_event(launchkey_note(0, 97, 100));
    assert!(app.lock().mute[1]);
    app.handle_midi_input_event(launchkey_note(0, 96, 0));
    assert!(app.lock().mute[0], "pad release must not toggle again");

    // Stop/Solo/Mute cycles pad modes: CLIPS -> STOP -> SOLO -> MUTE -> CLIPS.
    // Clips mode launches Jam clips from bottom row.
    app.execute_action(Action::Stop);
    app.handle_midi_input_event(launchkey_note(0, 112, 100));
    assert!(app.lock().playing);
    assert_eq!(app.lock().mode, loomtrak::engine::PlayMode::Jam);
    app.execute_action(Action::Stop);

    // STOP mode: bottom pad silences the channel.
    app.handle_midi_input_event(launchkey_cc(105, 127));
    assert_eq!(app.launchkey_ssm_mode, 1);
    app.handle_midi_input_event(launchkey_note(0, 112, 100));
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Stopped channel 1"));

    // SOLO mode: bottom pad toggles solo on the channel.
    app.handle_midi_input_event(launchkey_cc(105, 127));
    assert_eq!(app.launchkey_ssm_mode, 2);
    app.handle_midi_input_event(launchkey_note(0, 112, 100));
    assert!(app.lock().solo[0]);

    // MUTE mode: bottom pad toggles mute on the channel.
    app.handle_midi_input_event(launchkey_cc(105, 127));
    assert_eq!(app.launchkey_ssm_mode, 3);
    app.lock().mute[0] = false;
    app.handle_midi_input_event(launchkey_note(0, 112, 100));
    assert!(app.lock().mute[0]);

    // Cycle back to Clips.
    app.handle_midi_input_event(launchkey_cc(105, 127));
    assert_eq!(app.launchkey_ssm_mode, 0);

    // Switching the Launchkey to Drum layout makes pads playable/recordable notes.
    app.handle_midi_input_event(launchkey_cc(3, 1));
    assert_eq!(app.launchkey_pad_mode, 1);
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOn {
            channel: 9,
            note: 36,
            velocity: 110,
        },
        port: MidiPortKind::LaunchkeyDaw,
    });
    assert!(app.preview_active);
    assert_eq!(app.preview_note, Some(25)); // MIDI 36 -> XM C-2
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOff {
            channel: 9,
            note: 36,
        },
        port: MidiPortKind::LaunchkeyDaw,
    });
    assert!(!app.preview_active);

    // Session layout report comes back from CC3.
    app.handle_midi_input_event(launchkey_cc(3, 2));
    assert_eq!(app.launchkey_pad_mode, 2);
}

#[test]
fn edit_vs_record_modes_are_distinct_and_playback_gates_step_entry() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Pattern;
    app.cursor_row = 0;
    app.cursor_channel = 0;
    app.cursor_pos = 0;

    // Default: EDIT off / REC off -> MIDI and piano keys audition only.
    assert!(!app.edit_mode);
    assert!(!app.live_record);
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    assert!(app.preview_active);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 0);
    assert_eq!(app.cursor_row, 0);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    app.handle_keys(&[Key::Z], false, false);
    assert!(app.preview_active);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 0);
    app.update_preview_hold(&[]);

    // EDIT ON while stopped: step entry at the cursor works.
    assert!(click_spot(&mut app, Action::ToggleEditMode));
    assert!(app.edit_mode);
    app.handle_keys(&[Key::Z], false, false);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 49);
    assert_eq!(app.cursor_row, 1);
    app.update_preview_hold(&[]);

    // Render shows the amber EDIT border when EDIT is on and REC is off.
    {
        let (frame, _) = {
            let eng = app.lock();
            render::render(&app, &eng)
        };
        assert!(
            frame.px.iter().any(|&p| p == 0xCC8800),
            "amber edit-mode border expected"
        );
    }

    // During playback with REC off, EDIT must not step-write at the cursor.
    app.cursor_row = 2;
    app.cursor_pos = 0;
    app.execute_action(Action::PlayPattern);
    assert!(app.lock().playing);
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 100,
    });
    assert!(
        app.preview_active,
        "MIDI keys still audition during playback"
    );
    assert_eq!(app.lock().module.patterns[0].get(2, 0, 4).note, 0);
    assert_eq!(
        app.cursor_row, 2,
        "step cursor must not advance while playing"
    );
    assert!(app.status_message().unwrap_or("").contains("press REC"));
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 64,
    });
    app.handle_keys(&[Key::X], false, false);
    assert_eq!(app.lock().module.patterns[0].get(2, 0, 4).note, 0);
    app.update_preview_hold(&[]);

    // Arm REC while still playing: notes now live-record at the playing row.
    app.execute_action(Action::ToggleRecord);
    assert!(app.live_record);
    let playing_row = app.lock().row;
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 100,
    });
    assert_eq!(
        app.lock().module.patterns[0].get(playing_row, 0, 4).note,
        53
    );
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 64,
    });
    app.execute_action(Action::Stop);
    app.execute_action(Action::ToggleRecord);
    assert!(!app.live_record);
}

#[test]
fn launchkey_pad_leds_reflect_mixer_clips_and_drum_state() {
    let mut m = Module::new(4);
    m.channels = 4;
    m.orders = vec![0, 0];
    m.patterns[0].resize_rows(64, 4);
    let engine = Arc::new(Mutex::new(Engine::new(m, 44100)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.launchkey_pad_mode = 2; // Session layout

    // First sync sends all 16 pads.
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs.len(), 16);
    // Top row: channels 1-4 blue (unmuted), 5-8 off.
    assert!(msgs.contains(&[0x90, 96, 45]));
    assert!(msgs.contains(&[0x90, 99, 45]));
    assert!(msgs.contains(&[0x90, 100, 0]));
    // Bottom row: selected order orange, existing order cyan, absent off.
    assert!(msgs.contains(&[0x90, 112, 9]));
    assert!(msgs.contains(&[0x90, 113, 37]));
    assert!(msgs.contains(&[0x90, 114, 0]));
    // No repeats when nothing changed.
    assert!(app.launchkey_led_updates().is_empty());

    // Muting channel 1 turns its pad yellow.
    app.execute_action(Action::ChannelMute(0));
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs, vec![[0x90, 96, 13]]);

    // STOP pad mode lights existing channels red.
    app.launchkey_ssm_mode = 1;
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs.len(), 4);
    for (i, msg) in msgs.iter().enumerate() {
        assert_eq!(*msg, [0x90, 112 + i as u8, 5]);
    }

    // SOLO mode: only soloed channels are blue.
    app.launchkey_ssm_mode = 2;
    let msgs = app.launchkey_led_updates();
    assert!(msgs.iter().all(|m| m[2] == 0));
    app.execute_action(Action::ChannelSolo(1));
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs, vec![[0x90, 113, 45]]);

    // Switching to Drum layout resets and colors all 16 drum pads blue.
    app.launchkey_pad_mode = 1;
    let msgs = app.launchkey_led_updates();
    assert_eq!(msgs.len(), 16);
    assert!(msgs.iter().all(|m| m[0] == 0x99 && m[2] == 45));
    assert!(msgs.contains(&[0x99, 40, 45])); // top-left drum pad
    assert!(msgs.contains(&[0x99, 36, 45])); // bottom-left drum pad

    // Holding a drum pad lights it green; release returns to blue.
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOn {
            channel: 9,
            note: 36,
            velocity: 100,
        },
        port: MidiPortKind::LaunchkeyDaw,
    });
    assert_eq!(app.launchkey_led_updates(), vec![[0x99, 36, 19]]);
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOff {
            channel: 9,
            note: 36,
        },
        port: MidiPortKind::LaunchkeyDaw,
    });
    assert_eq!(app.launchkey_led_updates(), vec![[0x99, 36, 45]]);

    // Custom layout leaves device LEDs alone.
    app.launchkey_pad_mode = 5;
    assert!(app.launchkey_led_updates().is_empty());
}

#[test]
fn starter_kit_loads_from_ui_and_confirms_when_instruments_exist() {
    // Fresh blank module: clicking the button loads immediately.
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Instrument;
    assert!(click_spot(&mut app, Action::LoadStarterKit));
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[0].name, "Kick Tight");
        assert!(eng.module.instruments[0].has_samples());
        assert_eq!(eng.module.instruments[27].name, "Impact");
        assert!(eng.module.instruments[27].has_samples());
        assert!(eng.module.instruments[28].is_empty());
        assert!(eng.module.modified);
        assert!(eng.module.patterns[0].cells.iter().all(|c| c.is_empty()));
    }
    assert_eq!(app.selected_instrument, 1);
    assert_eq!(app.selected_sample, 0);
    assert!(app.status_message().unwrap_or("").contains("Starter Kit"));

    // Non-empty module: requires confirmation and keeps pattern data.
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    let before_pattern = app.lock().module.patterns[0].clone();
    assert!(click_spot(&mut app, Action::LoadStarterKit));
    match &app.dialog {
        Some(Dialog::Confirm { action, .. }) => {
            assert!(matches!(action, ConfirmAction::LoadStarterKit));
        }
        other => panic!("expected Starter Kit confirmation, got {other:?}"),
    }
    app.confirm_yes();
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[0].name, "Kick Tight");
        assert_eq!(eng.module.instruments[27].name, "Impact");
        assert_eq!(eng.module.patterns[0], before_pattern);
        assert_eq!(eng.module.name, "Neon Circuit");
    }

    // The Sample editor also exposes the button on a fresh module.
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Sample;
    assert!(click_spot(&mut app, Action::LoadStarterKit));
    assert_eq!(app.lock().module.instruments[0].name, "Kick Tight");

    // Cancelling the confirmation leaves instruments untouched.
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::LoadStarterKit);
    assert!(matches!(app.dialog, Some(Dialog::Confirm { .. })));
    app.handle_keys(&[Key::Escape], false, false);
    assert!(!app.lock().module.instruments[0].name.is_empty());
    assert_ne!(app.lock().module.instruments[0].name, "Kick Tight");
}

#[test]
fn starter_kit_cli_samplepack_exports_wavs_and_module() {
    let dir = temp_dir("samplepack");
    let status = std::process::Command::new(env!("CARGO_BIN_EXE_loomtrak"))
        .arg("samplepack")
        .arg(&dir)
        .status()
        .expect("run loomtrak samplepack");
    assert!(status.success());
    let mut wavs: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .collect();
    wavs.sort();
    let wav_count = wavs
        .iter()
        .filter(|p| p.extension().and_then(|e| e.to_str()) == Some("wav"))
        .count();
    assert_eq!(wav_count, 28);
    let wav = loomtrak::wav::load_wav_file(&wavs[0]).unwrap();
    assert_eq!(wav.sample_rate, 8363);
    assert_eq!(wav.channels, 1);
    assert_eq!(wav.bits_per_sample, 16);
    assert!(!wav.samples.is_empty());
    let xm_path = dir.join("starter.xm");
    assert!(xm_path.exists());
    let module = loomtrak::load_module(&xm_path).unwrap();
    assert_eq!(module.name, "Starter Kit");
    assert_eq!(module.instruments[0].name, "Kick Tight");
    assert!(module.instruments[0].has_samples());
    assert_eq!(module.instruments.len(), 128);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn sound_lab_presets_controls_preview_and_apply() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Instrument;

    // Header button opens Sound Lab; default preset is Sub Sine (looped, 5 controls).
    assert!(click_spot(&mut app, Action::OpenSoundLab));
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.preset_index, 0);
            assert_eq!(st.preset_name(), "Sub Sine");
            assert_eq!(st.controls().len(), 5);
        }
        other => panic!("expected Sound Lab, got {other:?}"),
    }

    // Down selects the next preset; Tab moves to Loop and Left disables it,
    // expanding the control list to one-shot parameters.
    app.handle_keys(&[Key::Down], false, false);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.preset_index, 1);
            assert_eq!(st.preset_name(), "Saw Bass");
        }
        _ => panic!("Sound Lab closed unexpectedly"),
    }
    app.handle_keys(&[Key::Tab], false, false);
    app.handle_keys(&[Key::Left], false, false);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert!(!st.params.looped);
            assert_eq!(st.controls().len(), 11);
        }
        _ => panic!("Sound Lab closed unexpectedly"),
    }
    // Back to looped so the added sample is a valid looped waveform.
    app.handle_keys(&[Key::Right], false, false);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => assert!(st.params.looped),
        _ => panic!("Sound Lab closed unexpectedly"),
    }

    // Space previews the generated sound through the engine (raw preview).
    app.handle_keys(&[Key::Space], false, false);
    {
        let mut buf = vec![0.0f32; 2 * 1024];
        app.lock().render(&mut buf);
        assert!(
            buf.iter().any(|v| v.abs() > 1e-4),
            "Sound Lab preview should produce audio"
        );
    }

    // Enter adds the generated sample to the selected instrument.
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.name, "Saw Bass");
        assert_eq!(ins.samples.len(), 1);
        assert_eq!(ins.samples[0].name, "Saw Bass");
        assert!(ins.samples[0].has_valid_loop());
        assert!(eng.module.modified);
    }
    assert_eq!(app.selected_sample, 0);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("mapped to all notes"));

    // Reopen, pick Kick, reseed and replace the selected sample via Shift+Enter.
    app.execute_action(Action::OpenSoundLab);
    app.execute_action(Action::SoundLabSelectPreset(6));
    let seed_before = match &app.dialog {
        Some(Dialog::SoundLab(st)) => st.params.seed,
        _ => panic!("Sound Lab expected"),
    };
    app.handle_keys(&[Key::R], false, false);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.preset_name(), "Kick");
            assert_ne!(st.params.seed, seed_before);
        }
        _ => panic!("Sound Lab expected"),
    }
    app.handle_keys(&[Key::Enter], true, false); // Shift+Enter replaces
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.samples.len(), 1, "replace must not append");
        assert_eq!(ins.samples[0].name, "Kick");
        assert_eq!(ins.samples[0].loop_type, LoopType::None);
    }

    // Replace on an empty instrument reports an inline error and stays open.
    app.select_instrument(2);
    app.execute_action(Action::OpenSoundLab);
    app.execute_action(Action::SoundLabSelectPreset(11)); // Riser (FX)
    app.handle_keys(&[Key::Enter], true, false);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => assert!(st.message.contains("no sample")),
        other => panic!("expected inline Sound Lab error, got {other:?}"),
    }
    // Add works on the empty instrument; Escape closes and stops preview.
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[1];
        assert_eq!(ins.samples.len(), 1);
        assert_eq!(ins.samples[0].name, "Riser");
    }
    // Escape closes the dialog and stops a looped raw preview.
    app.execute_action(Action::OpenSoundLab);
    app.execute_action(Action::SoundLabSelectPreset(1)); // Saw Bass (looped)
    app.handle_keys(&[Key::Space], false, false);
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());
    let mut buf = vec![0.0f32; 2 * 256];
    app.lock().render(&mut buf);
    assert!(
        buf.iter().all(|v| v.abs() < 1e-5),
        "closing Sound Lab must stop raw preview"
    );

    // Sample editor also has the Sound Lab button.
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Sample;
    assert!(click_spot(&mut app, Action::OpenSoundLab));
    assert!(matches!(app.dialog, Some(Dialog::SoundLab(_))));
}

#[test]
fn sound_lab_chip_category_pages_and_add_in_tune() {
    use loomtrak::chipsynth;
    use loomtrak::synth::{self, SoundModel, SoundParam};

    let mut app = make_app(Module::new(4));
    app.screen = Screen::Instrument;
    assert!(click_spot(&mut app, Action::OpenSoundLab));

    // The CHIP category tab jumps to the first chip preset.
    assert!(click_spot(&mut app, Action::SoundLabCategory(3)));
    let chip_start = synth::first_preset_of(SoundModel::Chip);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.model(), SoundModel::Chip);
            assert_eq!(st.preset_index, chip_start);
            assert_eq!(st.preset_name(), "NES Pulse Lead 25%");
        }
        other => panic!("expected Sound Lab, got {other:?}"),
    }
    // Only the category's presets are listed (and clickable).
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert!(spots
        .iter()
        .any(|h| h.action == Action::SoundLabSelectPreset(chip_start + 2)));
    assert!(!spots
        .iter()
        .any(|h| h.action == Action::SoundLabSelectPreset(0)));
    // NES pulse shows TONE/ENV/MOD page tabs but no SID FILTER page.
    assert!(spots.iter().any(|h| h.action == Action::SoundLabPage(1)));
    assert!(!spots.iter().any(|h| h.action == Action::SoundLabPage(2)));

    // PgDn/PgUp step through categories (wrapping CHIP -> SYNTH).
    app.handle_keys(&[Key::PageDown], false, false);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => assert_eq!(st.model(), SoundModel::Synth),
        _ => panic!("Sound Lab closed unexpectedly"),
    }
    app.handle_keys(&[Key::PageUp], false, false);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => assert_eq!(st.model(), SoundModel::Chip),
        _ => panic!("Sound Lab closed unexpectedly"),
    }

    // Pick "NES Triangle Bass" from the list.
    assert!(click_spot(
        &mut app,
        Action::SoundLabSelectPreset(chip_start + 2)
    ));
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.preset_name(), "NES Triangle Bass");
            // The NES triangle has no volume envelope: TONE and MOD only.
            assert_eq!(st.pages(), vec![0, 3]);
        }
        _ => panic!("Sound Lab closed unexpectedly"),
    }

    // Tab walks the fields and flips to the MOD page after the TONE fields.
    let tone_fields = match &app.dialog {
        Some(Dialog::SoundLab(st)) => st
            .controls()
            .iter()
            .filter(|c| synth::chip_page(c.param) == 0)
            .count(),
        _ => unreachable!(),
    };
    for _ in 0..tone_fields {
        app.handle_keys(&[Key::Tab], false, false);
    }
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.active_page(), 3);
            assert_eq!(st.controls()[st.active_control].param, SoundParam::Arp);
        }
        _ => panic!("Sound Lab closed unexpectedly"),
    }
    // Back to TONE with the page tab; the + button on Arpeggio still works
    // after switching to MOD by mouse.
    assert!(click_spot(&mut app, Action::SoundLabPage(0)));
    assert!(click_spot(&mut app, Action::SoundLabPage(3)));
    assert!(click_spot(
        &mut app,
        Action::SoundLabStep(SoundParam::Arp.index(), 1)
    ));
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => {
            assert_eq!(st.params.chip.arp, 1);
            assert!(st
                .controls()
                .iter()
                .any(|c| c.param == SoundParam::ArpSpeed));
        }
        _ => panic!("Sound Lab closed unexpectedly"),
    }
    assert!(click_spot(
        &mut app,
        Action::SoundLabStep(SoundParam::Arp.index(), -1)
    ));

    // Space previews at C-4 (octave 4): the engine plays the base note in tune.
    app.handle_keys(&[Key::Space], false, false);
    {
        let frames = 16_384;
        let mut buf = vec![0.0f32; 2 * frames];
        app.lock().render(&mut buf);
        let left: Vec<f32> = buf.iter().step_by(2).copied().collect();
        let tail = &left[2048..];
        let mut crossings = Vec::new();
        for i in 1..tail.len() {
            if tail[i - 1] < 0.0 && tail[i] >= 0.0 {
                let frac = -tail[i - 1] / (tail[i] - tail[i - 1]);
                crossings.push(i as f64 - 1.0 + frac as f64);
            }
        }
        assert!(crossings.len() > 40, "preview should be a steady tone");
        let period = (crossings[crossings.len() - 1] - crossings[0]) / (crossings.len() - 1) as f64;
        let hz = 44_100.0 / period;
        let cents = 1200.0 * (hz / chipsynth::C4_HZ).log2();
        assert!(
            cents.abs() < 5.0,
            "C-4 preview is {hz:.2} Hz ({cents:.1} cents)"
        );
    }

    // Enter adds the chip sample (relative note +24, sustain loop) to I01.
    app.handle_keys(&[Key::Enter], false, false);
    assert!(app.dialog.is_none());
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.name, "NES Triangle Bass");
        assert_eq!(ins.samples.len(), 1);
        let s = &ins.samples[0];
        assert_eq!(s.name, "NES Triangle Bass");
        assert_eq!(s.rel_note, chipsynth::CHIP_REL_NOTE);
        assert_eq!(s.loop_type, LoopType::Forward);
        assert!(s.has_valid_loop());
        assert_eq!(s.loop_length as usize % chipsynth::BASE_PERIOD, 0);
        assert!(eng.module.modified);
    }

    // Reopening remembers the chip preset; a one-shot chip drum adds without
    // a loop as a second sample.
    app.execute_action(Action::OpenSoundLab);
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => assert_eq!(st.model(), SoundModel::Chip),
        _ => panic!("Sound Lab expected"),
    }
    let kick = (chip_start..synth::preset_count())
        .find(|&i| synth::preset_info(i).name == "8-bit Kick")
        .expect("8-bit Kick preset");
    app.execute_action(Action::SoundLabSelectPreset(kick));
    assert!(click_spot(&mut app, Action::SoundLabAdd));
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.samples.len(), 2);
        assert_eq!(ins.samples[1].name, "8-bit Kick");
        assert_eq!(ins.samples[1].loop_type, LoopType::None);
    }

    // The --dialog soundlab-chip entry point opens straight into CHIP.
    let mut app = make_app(Module::new(4));
    app.open_sound_lab_chip();
    match &app.dialog {
        Some(Dialog::SoundLab(st)) => assert_eq!(st.model(), SoundModel::Chip),
        _ => panic!("Sound Lab expected"),
    }
}

#[test]
fn sound_lab_previews_from_midi_keyboard_and_launchkey() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Instrument;
    app.execute_action(Action::OpenSoundLab);
    assert!(matches!(app.dialog, Some(Dialog::SoundLab(_))));

    // Generic MIDI keyboard note-on previews the generated sample; note-off stops it.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    {
        let mut buf = vec![0.0f32; 2 * 1024];
        app.lock().render(&mut buf);
        assert!(
            buf.iter().any(|v| v.abs() > 1e-4),
            "MIDI note-on should preview the Sound Lab sound"
        );
    }
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    {
        let mut buf = vec![0.0f32; 2 * 512];
        app.lock().render(&mut buf);
        assert!(
            buf.iter().all(|v| v.abs() < 1e-5),
            "MIDI note-off should stop the Sound Lab preview"
        );
    }

    // Held-note fallback: releasing the newer key returns to the still-held one.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 64,
        velocity: 100,
    });
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 64,
    });
    {
        let mut buf = vec![0.0f32; 2 * 512];
        app.lock().render(&mut buf);
        assert!(
            buf.iter().any(|v| v.abs() > 1e-4),
            "earlier held MIDI note should keep sounding"
        );
    }
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });

    // Launchkey performing port notes preview the Sound Lab sound too.
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOn {
            channel: 0,
            note: 62,
            velocity: 110,
        },
        port: MidiPortKind::LaunchkeyMain,
    });
    {
        let mut buf = vec![0.0f32; 2 * 512];
        app.lock().render(&mut buf);
        assert!(buf.iter().any(|v| v.abs() > 1e-4));
    }
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOff {
            channel: 0,
            note: 62,
        },
        port: MidiPortKind::LaunchkeyMain,
    });
    {
        let mut buf = vec![0.0f32; 2 * 512];
        app.lock().render(&mut buf);
        assert!(buf.iter().all(|v| v.abs() < 1e-5));
    }

    // MIDI works even while a dry pattern cell is empty and the dialog stays open.
    assert!(matches!(app.dialog, Some(Dialog::SoundLab(_))));
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 0);
}

#[test]
fn context_help_follows_screen_and_preserves_dialog() {
    let mut app = make_app(build_demo_song());
    // Every main screen maps F1 to its own contextual topic and stays put.
    let screens = [
        (Screen::Pattern, HelpTarget::Pattern),
        (Screen::Instrument, HelpTarget::Instrument),
        (Screen::Sample, HelpTarget::Sample),
        (Screen::Orders, HelpTarget::Orders),
        (Screen::Arranger, HelpTarget::Arranger),
        (Screen::Jam, HelpTarget::Jam),
        (Screen::Help, HelpTarget::HelpScreen),
        (Screen::Tutorial, HelpTarget::Tutorial),
    ];
    for (scr, target) in screens {
        app.screen = scr;
        app.dialog = None;
        app.context_help = None;
        app.handle_keys(&[Key::F1], false, false);
        assert_eq!(app.screen, scr);
        assert_eq!(app.context_help.as_ref().map(|h| h.target), Some(target));
        let (_, spots) = {
            let eng = app.lock();
            render::render(&app, &eng)
        };
        app.hotspots = spots;
        assert!(app
            .hotspots
            .iter()
            .any(|h| h.action == Action::ContextHelpClose));
        assert!(app
            .hotspots
            .iter()
            .any(|h| h.action == Action::ContextHelpNext));
        assert!(
            !app.hotspots
                .iter()
                .any(|h| h.action == Action::Tab(Screen::Pattern)),
            "underlying screen hotspots must be replaced by help controls"
        );
        app.handle_keys(&[Key::Escape], false, false);
        assert!(app.context_help.is_none());
    }

    // The top-bar ? HELP button opens contextual help too.
    app.screen = Screen::Pattern;
    app.dialog = None;
    app.context_help = None;
    assert!(click_spot(&mut app, Action::OpenContextHelp));
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::Pattern)
    );
    app.handle_keys(&[Key::Escape], false, false);

    // Arrow keys and the mouse wheel cycle help topics; F1 closes help.
    app.screen = Screen::Pattern;
    app.handle_keys(&[Key::F1], false, false);
    app.handle_keys(&[Key::Right], false, false);
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::Instrument)
    );
    app.handle_keys(&[Key::Left], false, false);
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::Pattern)
    );
    app.handle_mouse(0, 0, false, false, Some((0.0, -1.0)));
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::Instrument)
    );
    app.handle_mouse(0, 0, false, false, Some((0.0, 1.0)));
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::Pattern)
    );

    // Manual / Tour buttons work from screen help.
    app.execute_action(Action::ContextHelpFull);
    assert!(app.context_help.is_none());
    assert_eq!(app.screen, Screen::Help);
    app.handle_keys(&[Key::F1], false, false);
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::HelpScreen)
    );
    app.execute_action(Action::ContextHelpTour);
    assert!(app.context_help.is_none());
    assert_eq!(app.screen, Screen::Tutorial);

    // MIDI and Launchkey input are ignored while help is open.
    app.screen = Screen::Pattern;
    app.context_help = None;
    app.handle_keys(&[Key::F1], false, false);
    let before = app.lock().module.patterns[0].get(0, 0, 4);
    app.handle_midi_input_event(MidiInputEvent {
        event: MidiEvent::NoteOn {
            channel: 0,
            note: 60,
            velocity: 100,
        },
        port: MidiPortKind::LaunchkeyMain,
    });
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4), before);
    app.handle_keys(&[Key::Escape], false, false);

    // Help opened over a dialog preserves the dialog; its `?` button also
    // opens the dialog-specific topic.
    app.screen = Screen::Instrument;
    app.open_sound_lab();
    assert!(matches!(app.dialog, Some(Dialog::SoundLab(_))));
    assert!(click_spot(&mut app, Action::OpenContextHelp));
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::SoundLab)
    );
    assert!(matches!(app.dialog, Some(Dialog::SoundLab(_))));
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.hotspots = spots;
    assert!(app
        .hotspots
        .iter()
        .any(|h| h.action == Action::ContextHelpClose));
    assert!(
        !app.hotspots
            .iter()
            .any(|h| h.action == Action::ContextHelpFull),
        "manual/tour are hidden while a dialog is underneath"
    );
    assert!(
        !app.hotspots.iter().any(|h| h.action == Action::SoundLabAdd),
        "underlying dialog controls must not stay clickable"
    );
    app.handle_keys(&[Key::F1], false, false);
    assert!(app.context_help.is_none());
    assert!(matches!(app.dialog, Some(Dialog::SoundLab(_))));
}

#[test]
fn every_context_help_topic_renders_and_dialogs_expose_help_button() {
    let mut app = make_app(build_demo_song());
    for &target in HelpTarget::ALL {
        app.context_help = Some(ContextHelpState::new(target));
        let (frame, spots) = {
            let eng = app.lock();
            render::render(&app, &eng)
        };
        assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
        assert!(frame.px.iter().any(|&p| p != 0));
        assert!(
            spots.iter().any(|h| h.action == Action::ContextHelpClose),
            "help overlay controls missing for {target:?}"
        );
        assert!(spots.iter().any(|h| h.action == Action::ContextHelpNext));
    }
    app.context_help = None;

    // Each dialog type has a working `?` button mapped to its own topic.
    let check = |app: &mut App, target: HelpTarget| {
        let (_, spots) = {
            let eng = app.lock();
            render::render(app, &eng)
        };
        assert!(
            spots.iter().any(|h| h.action == Action::OpenContextHelp),
            "missing ? button for {target:?}"
        );
        assert!(click_spot(app, Action::OpenContextHelp));
        assert_eq!(
            app.context_help.as_ref().map(|h| h.target),
            Some(target),
            "wrong help topic for {target:?}"
        );
        app.context_help = None;
        app.dialog = None;
    };

    app.dialog = Some(Dialog::Message {
        title: "Info".into(),
        lines: vec!["Hello".into()],
        error: false,
    });
    check(&mut app, HelpTarget::Message);

    app.dialog = Some(Dialog::Confirm {
        title: "Confirm".into(),
        message: "Are you sure?".into(),
        action: ConfirmAction::NewModule,
    });
    check(&mut app, HelpTarget::Confirm);

    app.screen = Screen::Instrument;
    app.open_rename_module();
    check(&mut app, HelpTarget::Prompt);

    app.screen = Screen::Pattern;
    app.open_fx_assist();
    check(&mut app, HelpTarget::FxAssist);

    app.screen = Screen::Pattern;
    app.open_pattern_tools();
    check(&mut app, HelpTarget::PatternTools);

    app.screen = Screen::Instrument;
    app.open_sound_lab();
    check(&mut app, HelpTarget::SoundLab);

    app.screen = Screen::Arranger;
    app.open_lane_picker();
    check(&mut app, HelpTarget::LanePicker);

    app.open_song_info();
    check(&mut app, HelpTarget::SongInfo);

    app.open_audio_monitor();
    check(&mut app, HelpTarget::AudioMonitor);

    for (mode, target) in [
        (FileMode::OpenModule, HelpTarget::FileOpen),
        (FileMode::SaveModule, HelpTarget::FileSave),
        (FileMode::SaveProject, HelpTarget::FileSaveProject),
        (FileMode::ExportWav, HelpTarget::FileExportWav),
        (FileMode::ExportMod, HelpTarget::FileExportMod),
        (FileMode::ImportSample, HelpTarget::FileImport),
    ] {
        app.open_file_browser(mode);
        check(&mut app, target);
    }

    app.dialog = Some(Dialog::WavExport);
    check(&mut app, HelpTarget::WavExport);
}

#[test]
fn audio_strip_monitor_dialog_and_limiter_controls() {
    let mut app = make_app(build_demo_song());
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.hotspots = spots;
    let strip = app
        .hotspots
        .iter()
        .find(|h| h.action == Action::OpenAudioMonitor)
        .expect("sidebar AUDIO strip hotspot");
    assert!(
        strip.x >= 680 && strip.w > 200 && strip.y >= 160 && strip.y < 190,
        "unexpected strip geometry: {:?}",
        (strip.x, strip.y, strip.w, strip.h)
    );
    let (sx, sy) = (strip.x + strip.w / 2, strip.y + strip.h / 2);
    app.handle_mouse(sx, sy, true, false, None);
    app.handle_mouse(sx, sy, false, false, None);
    assert!(matches!(app.dialog, Some(Dialog::AudioMonitor)));

    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.hotspots = spots;
    for action in [
        Action::AudioToggleLimiter,
        Action::AudioSetCeiling(0),
        Action::AudioSetCeiling(1),
        Action::AudioSetCeiling(2),
        Action::AudioSetCeiling(3),
        Action::AudioLowerMaster,
        Action::AudioResetCounters,
        Action::AudioClose,
        Action::OpenContextHelp,
    ] {
        assert!(
            app.hotspots.iter().any(|h| h.action == action),
            "missing audio monitor control: {action:?}"
        );
    }

    // Toggle limiter by click and by L.
    assert!(click_spot(&mut app, Action::AudioToggleLimiter));
    assert!(!app.lock().limiter_enabled());
    app.handle_keys(&[Key::L], false, false);
    assert!(app.lock().limiter_enabled());
    app.handle_keys(&[Key::L], false, false);
    assert!(!app.lock().limiter_enabled());
    app.handle_keys(&[Key::L], false, false);

    // Ceiling preset click plus Left/Right keyboard cycling.
    assert!(click_spot(&mut app, Action::AudioSetCeiling(2)));
    {
        let eng = app.lock();
        assert!((eng.limiter_ceiling() - LIMITER_CEILING_PRESETS[2]).abs() < 1e-6);
        assert_eq!(eng.limiter_ceiling_preset(), 2);
    }
    app.handle_keys(&[Key::Right], false, false);
    assert_eq!(app.lock().limiter_ceiling_preset(), 3);
    app.handle_keys(&[Key::Left], false, false);
    assert_eq!(app.lock().limiter_ceiling_preset(), 2);

    // Counter reset.
    {
        let mut eng = app.lock();
        eng.limiter_hits = 123;
        eng.hard_clip_frames = 45;
    }
    assert!(click_spot(&mut app, Action::AudioResetCounters));
    {
        let eng = app.lock();
        assert_eq!(eng.limiter_hits, 0);
        assert_eq!(eng.hard_clip_frames, 0);
    }

    // Manual master reduction by button and M key.
    let m0 = app.lock().master_volume;
    assert!(click_spot(&mut app, Action::AudioLowerMaster));
    let m1 = app.lock().master_volume;
    assert_eq!(m1, m0.saturating_sub(5));
    app.handle_keys(&[Key::M], false, false);
    assert_eq!(app.lock().master_volume, m1.saturating_sub(5));

    // Exercising the DSP meter and dialog render with a live value.
    app.lock().note_render_time(Duration::from_millis(5), 44100);
    let _ = {
        let eng = app.lock();
        render::render(&app, &eng)
    };

    assert!(click_spot(&mut app, Action::AudioClose));
    assert!(app.dialog.is_none());
}

#[test]
fn instrument_sample_preview_toggle_playhead_and_space() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    // The F3 preview panel exposes the PLAY/STOP button + clickable waveform.
    assert!(click_spot(&mut app, Action::ToggleSamplePreview));
    assert!(app.sample_preview_active);
    let p0 = app
        .lock()
        .preview_sample_pos(1, 0)
        .expect("sample preview active");
    let mut buf = vec![0.0f32; 2 * 1000];
    app.lock().render(&mut buf);
    let p1 = app
        .lock()
        .preview_sample_pos(1, 0)
        .expect("sample preview still active");
    assert!(p1 > p0, "playhead should advance: {p0} -> {p1}");

    // Space stops and restarts the selected sample preview.
    app.handle_keys(&[Key::Space], false, false);
    assert!(!app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_none());
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_some());

    // Switching screens stops the looping sample audition.
    app.execute_action(Action::Tab(Screen::Sample));
    assert!(!app.sample_preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_none());

    // Space works on the Sample screen too.
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.sample_preview_active);
    app.handle_keys(&[Key::Space], false, false);
    assert!(!app.sample_preview_active);
}

#[test]
fn global_undo_redo_buttons_and_mixed_pattern_module_history() {
    let mut m = build_demo_song();
    let mut alt = m.instruments[0].samples[0].clone();
    alt.name = "Alt".into();
    m.instruments[0].samples.push(alt);
    let mut app = make_app(m);
    app.undo.clear();
    app.redo.clear();

    // Pattern edit -> pattern-level snapshot.
    app.screen = Screen::Pattern;
    app.edit_mode = true;
    app.cursor_row = 0;
    app.cursor_channel = 0;
    app.cursor_pos = 0;
    app.octave = 4;
    app.handle_keys(&[Key::Z], false, false);
    let channels = app.lock().module.channels;
    assert_eq!(app.lock().module.patterns[0].get(0, 0, channels).note, 49);
    assert_eq!(app.undo.len(), 1);

    // Sample-map click -> module-level snapshot.
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    assert_eq!(app.lock().module.instruments[0].sample_map[0], 0);
    let mx = loomtrak::ui::layout::INS_MAP_X + 4;
    let my = loomtrak::ui::layout::INS_MAP_Y + 4;
    app.handle_mouse(mx, my, true, false, None);
    app.handle_mouse(mx, my, false, false, None);
    assert_eq!(app.lock().module.instruments[0].sample_map[0], 1);
    assert_eq!(app.undo.len(), 2);

    // Sidebar Undo/Redo buttons are always visible on every screen.
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let undo_spot = spots
        .iter()
        .find(|h| h.action == Action::Undo && h.x >= 640)
        .cloned()
        .expect("sidebar Undo button");
    assert!(spots.iter().any(|h| h.action == Action::Redo && h.x >= 640));
    app.hotspots = spots;
    let (ux, uy) = (undo_spot.x + undo_spot.w / 2, undo_spot.y + undo_spot.h / 2);
    app.handle_mouse(ux, uy, true, false, None);
    app.handle_mouse(ux, uy, false, false, None);
    assert_eq!(app.lock().module.instruments[0].sample_map[0], 0);
    assert_eq!(app.undo.len(), 1);

    // Ctrl+Z reaches the older pattern snapshot; Ctrl+Shift+Z redoes both.
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, channels).note, 0);
    app.handle_keys(&[Key::Z], true, true);
    assert_eq!(app.lock().module.patterns[0].get(0, 0, channels).note, 49);
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let redo_spot = spots
        .iter()
        .find(|h| h.action == Action::Redo && h.x >= 640)
        .cloned()
        .expect("sidebar Redo button after undo");
    app.hotspots = spots;
    let (rx, ry) = (redo_spot.x + redo_spot.w / 2, redo_spot.y + redo_spot.h / 2);
    app.handle_mouse(rx, ry, true, false, None);
    app.handle_mouse(rx, ry, false, false, None);
    assert_eq!(app.lock().module.instruments[0].sample_map[0], 1);

    // Pattern toolbar also exposes Undo/Redo buttons on the Pattern screen.
    app.screen = Screen::Pattern;
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert!(spots.iter().any(|h| h.action == Action::Undo && h.x < 640));
    assert!(spots.iter().any(|h| h.action == Action::Redo && h.x < 640));

    // Destructive sample operation is undoable and redoable.
    app.screen = Screen::Sample;
    let before_data = app.lock().module.instruments[0].samples[0].data.clone();
    app.execute_action(Action::SampleReverse);
    assert_eq!(
        app.lock().module.instruments[0].samples[0].data[0],
        *before_data.last().unwrap()
    );
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(
        app.lock().module.instruments[0].samples[0].data,
        before_data
    );
    // Envelope flag toggle undo.
    app.undo.clear();
    app.redo.clear();
    app.screen = Screen::Instrument;
    let flags_before = app.lock().module.instruments[0].vol_env.flags;
    app.execute_action(Action::EnvToggle(EnvKind::Vol, EnvelopeFlag::On as u8));
    assert_ne!(app.lock().module.instruments[0].vol_env.flags, flags_before);
    app.do_undo();
    assert_eq!(app.lock().module.instruments[0].vol_env.flags, flags_before);
}

#[test]
fn global_undo_covers_orders_arranger_song_params_and_renames() {
    let mut app = make_app(build_demo_song());
    app.undo.clear();
    app.redo.clear();

    // Order list structural edits.
    let orders_before = app.lock().module.orders.clone();
    app.execute_action(Action::OrderAdd);
    assert_eq!(app.lock().module.orders.len(), orders_before.len() + 1);
    app.do_undo();
    assert_eq!(app.lock().module.orders, orders_before);
    app.do_redo();
    assert_eq!(app.lock().module.orders.len(), orders_before.len() + 1);

    // Arranger lane override.
    app.execute_action(Action::Tab(Screen::Arranger));
    app.set_arranger_lane(0, 1, LaneRef::Off);
    assert_eq!(app.lock().module.lane_ref(0, 1), LaneRef::Off);
    app.do_undo();
    assert_eq!(app.lock().module.lane_ref(0, 1), LaneRef::Primary);

    // Song tempo / pattern rows.
    let bpm_before = app.lock().module.bpm;
    app.adjust_song_param("bpm", 5);
    assert_eq!(app.lock().module.bpm, bpm_before + 5);
    app.do_undo();
    assert_eq!(app.lock().module.bpm, bpm_before);
    let pat_idx = {
        let eng = app.lock();
        app.current_pattern_index(&eng.module)
    };
    let rows_before = app.lock().module.patterns[pat_idx].rows;
    app.adjust_song_param("rows", 4);
    assert_eq!(app.lock().module.patterns[pat_idx].rows, rows_before + 4);
    app.do_undo();
    assert_eq!(app.lock().module.patterns[pat_idx].rows, rows_before);

    // Prompt rename is undoable.
    let old_name = app.lock().module.name.clone();
    app.dialog = Some(Dialog::Prompt {
        title: "Module name".into(),
        value: "Undo Test".into(),
        action: PromptAction::RenameModule,
        max_len: 20,
        help: String::new(),
    });
    app.commit_prompt();
    assert_eq!(app.lock().module.name, "Undo Test");
    app.do_undo();
    assert_eq!(app.lock().module.name, old_name);

    // Starter Kit load restores the previous instrument bank on undo.
    app.undo.clear();
    app.redo.clear();
    let ins28_before = app.lock().module.instruments[27].name.clone();
    app.load_starter_kit();
    assert_eq!(app.lock().module.instruments[27].name, "Impact");
    app.do_undo();
    assert_eq!(app.lock().module.instruments[27].name, ins28_before);
}

#[test]
fn numeric_field_edit_is_one_undo_step() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Sample;
    let orig = app.lock().module.instruments[0].samples[0].volume;
    app.undo.clear();
    app.redo.clear();
    assert!(click_spot(
        &mut app,
        Action::NumFieldSelect(NumField::SmpVolume)
    ));
    app.handle_keys(&[Key::Key4, Key::Key8], false, false);
    assert_eq!(app.lock().module.instruments[0].samples[0].volume, 48);
    assert_eq!(app.undo.len(), 1, "one field session = one undo step");
    app.handle_keys(&[Key::Enter], false, false);
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.instruments[0].samples[0].volume, orig);
    app.handle_keys(&[Key::Y], false, true);
    assert_eq!(app.lock().module.instruments[0].samples[0].volume, 48);
}

#[test]
fn envelope_click_and_drag_use_shared_graph_ticks() {
    use loomtrak::ui::layout::{
        env_graph_ticks, env_point_px, INS_GRAPH_H, INS_GRAPH_W, INS_GRAPH_X, INS_GRAPH_Y,
    };
    let mut m = Module::new(1);
    // Active volume envelope ends at tick 63, while the pan envelope extends
    // to tick 70 and therefore widens the shared graph range. Clicks must use
    // that same 0..70 range as rendering.
    m.instruments[0].vol_env = Envelope {
        points: vec![(0, 64), (32, 40), (63, 16)],
        sustain: 1,
        flags: 1,
        ..Envelope::default()
    };
    m.instruments[0].pan_env = Envelope {
        points: vec![(0, 32), (70, 32)],
        flags: 1,
        ..Envelope::default()
    };
    let mut app = make_app(m);
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    app.env_edit = EnvKind::Vol;
    let ticks = env_graph_ticks(&app.lock().module.instruments[0]);
    assert_eq!(ticks, 70);
    let (px, py) = env_point_px(
        ticks,
        INS_GRAPH_X,
        INS_GRAPH_Y,
        INS_GRAPH_W,
        INS_GRAPH_H,
        63,
        16,
    );
    app.handle_mouse(px, py, true, false, None);
    assert_eq!(
        app.env_point_sel,
        Some(2),
        "clicking a rendered point should select it"
    );
    assert_eq!(
        app.lock().module.instruments[0].vol_env.points.len(),
        3,
        "selecting must not add a stray point"
    );
    app.handle_mouse(px, py, false, false, None);

    // Drag that point to tick 40 / value 48 using the same shared mapping.
    let (tx, ty) = env_point_px(
        ticks,
        INS_GRAPH_X,
        INS_GRAPH_Y,
        INS_GRAPH_W,
        INS_GRAPH_H,
        40,
        48,
    );
    app.handle_mouse(px, py, true, false, None);
    app.handle_mouse(tx, ty, true, false, None);
    app.handle_mouse(tx, ty, false, false, None);
    let eng = app.lock();
    assert_eq!(eng.module.instruments[0].vol_env.points[2], (40, 48));
    assert_eq!(eng.module.instruments[0].vol_env.points.len(), 3);
}

#[test]
fn envelope_right_click_deletes_point_under_cursor() {
    use loomtrak::ui::layout::{
        env_graph_ticks, env_point_px, INS_GRAPH_H, INS_GRAPH_W, INS_GRAPH_X, INS_GRAPH_Y,
    };
    let mut m = Module::new(1);
    m.instruments[0].vol_env = Envelope {
        points: vec![(0, 64), (20, 40), (40, 50), (63, 20)],
        sustain: 1,
        flags: 1,
        ..Envelope::default()
    };
    m.instruments[0].pan_env = Envelope {
        points: vec![(0, 32), (30, 48), (70, 32)],
        flags: 1,
        ..Envelope::default()
    };
    let mut app = make_app(m);
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    app.env_edit = EnvKind::Vol;
    app.undo.clear();
    app.redo.clear();
    let ticks = env_graph_ticks(&app.lock().module.instruments[0]);
    let point = |tx: i32, val: i32| {
        env_point_px(
            ticks,
            INS_GRAPH_X,
            INS_GRAPH_Y,
            INS_GRAPH_W,
            INS_GRAPH_H,
            tx,
            val,
        )
    };

    // Right-click deletes the hovered point directly (no prior selection).
    let (px, py) = point(20, 40);
    app.handle_mouse_right(px, py, true);
    app.handle_mouse_right(px, py, false);
    {
        let eng = app.lock();
        let pts = &eng.module.instruments[0].vol_env.points;
        assert_eq!(pts.len(), 3);
        assert_eq!(pts[0], (0, 64));
        assert_eq!(pts[1], (40, 50));
    }
    assert_eq!(app.undo.len(), 1, "right-click delete is undoable");

    // Right-click an inactive envelope point: switches envelope and deletes it.
    let (px, py) = point(30, 48);
    app.handle_mouse_right(px, py, true);
    app.handle_mouse_right(px, py, false);
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[0].pan_env.points.len(), 2);
        assert_eq!(eng.module.instruments[0].vol_env.points.len(), 3);
    }
    assert_eq!(app.env_edit, EnvKind::Pan);

    // Right-click on empty graph space does nothing.
    let (ex, ey) = point(55, 64);
    app.handle_mouse_right(ex, ey, true);
    app.handle_mouse_right(ex, ey, false);
    assert_eq!(app.lock().module.instruments[0].vol_env.points.len(), 3);

    // Minimum of two points is enforced with a helpful status.
    let (px, py) = point(0, 32);
    app.handle_mouse_right(px, py, true);
    app.handle_mouse_right(px, py, false);
    assert_eq!(app.lock().module.instruments[0].pan_env.points.len(), 2);
    assert!(app
        .status_message()
        .map(|s| s.contains("at least 2 points"))
        .unwrap_or(false));
}

#[test]
fn envelope_drag_groups_into_one_undo_step() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    app.execute_action(Action::EnvToggle(EnvKind::Vol, EnvelopeFlag::On as u8));
    app.undo.clear();
    app.redo.clear();
    let gx = loomtrak::ui::layout::INS_GRAPH_X + 160;
    let gy = loomtrak::ui::layout::INS_GRAPH_Y + 45;
    app.handle_mouse(gx, gy, true, false, None);
    app.handle_mouse(gx + 8, gy - 4, true, false, None);
    app.handle_mouse(gx + 8, gy - 4, false, false, None);
    assert_eq!(app.lock().module.instruments[0].vol_env.points.len(), 3);
    assert_eq!(
        app.undo.len(),
        1,
        "add + drag in one gesture = one undo step"
    );
    app.do_undo();
    assert_eq!(app.lock().module.instruments[0].vol_env.points.len(), 2);
    app.do_redo();
    assert_eq!(app.lock().module.instruments[0].vol_env.points.len(), 3);
}

#[test]
fn pattern_mouse_drag_selects_block_for_copy() {
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Pattern;
    app.scroll_row = 0;
    app.scroll_channel = 0;
    {
        let mut eng = app.lock();
        let pat = &mut eng.module.patterns[0];
        pat.set(
            0,
            0,
            4,
            Cell {
                note: 49,
                instrument: 1,
                volume: 0x30,
                effect: FX_SET_SPEED,
                param: 6,
            },
        );
        pat.set(
            1,
            0,
            4,
            Cell {
                note: 50,
                instrument: 1,
                volume: 0,
                effect: 0,
                param: 0,
            },
        );
        pat.set(
            2,
            1,
            4,
            Cell {
                note: 51,
                instrument: 1,
                volume: 0,
                effect: 0,
                param: 0,
            },
        );
    }
    let x_at = |ch: usize| PAT_GUTTER + ch as i32 * loomtrak::ui::layout::PAT_CELL_W + 10;
    let y_at = |row: usize| PAT_ROWS_Y + row as i32 * loomtrak::ui::layout::PAT_ROW_H + 4;

    // Drag from row 0 ch 0 to row 2 ch 1.
    app.handle_mouse(x_at(0), y_at(0), true, false, None);
    app.handle_mouse(x_at(0), y_at(1), true, false, None);
    app.handle_mouse(x_at(1), y_at(2), true, false, None);
    app.handle_mouse(x_at(1), y_at(2), false, false, None);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, 2, 0, 1));
    assert_eq!((app.cursor_row, app.cursor_channel), (2, 1));
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Selected 3x2 block"));

    // Ctrl+C copies the mouse-selected block; click destination to move cursor.
    app.handle_keys(&[Key::C], false, true);
    {
        let clip = app.pattern_clip.as_ref().expect("copied block");
        assert_eq!((clip.rows, clip.cols), (3, 2));
    }
    app.handle_mouse(x_at(2), y_at(6), true, false, None);
    app.handle_mouse(x_at(2), y_at(6), false, false, None);
    assert!(
        app.pattern_sel.is_none(),
        "single click leaves no selection"
    );
    assert_eq!((app.cursor_row, app.cursor_channel), (6, 2));
    app.handle_keys(&[Key::V], false, true);
    {
        let eng = app.lock();
        let pat = &eng.module.patterns[0];
        assert_eq!(pat.get(6, 2, 4).note, 49);
        assert_eq!(pat.get(7, 2, 4).note, 50);
        assert_eq!(pat.get(8, 3, 4).note, 51);
    }

    // Dragging upward/left also produces the normalized bounds.
    app.pattern_sel = None;
    app.handle_mouse(x_at(1), y_at(2), true, false, None);
    app.handle_mouse(x_at(0), y_at(0), true, false, None);
    app.handle_mouse(x_at(0), y_at(0), false, false, None);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, 2, 0, 1));

    // Shift+click extends from the existing anchor.
    app.pattern_sel = Some(PatternSelection {
        anchor_row: 0,
        anchor_ch: 0,
        row: 0,
        ch: 0,
    });
    app.handle_mouse(x_at(1), y_at(1), true, true, None);
    app.handle_mouse(x_at(1), y_at(1), false, true, None);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, 1, 0, 1));

    // Releasing outside the grid still finishes the drag and keeps the block.
    app.pattern_sel = None;
    app.handle_mouse(x_at(0), y_at(0), true, false, None);
    app.handle_mouse(x_at(1), y_at(2), true, false, None);
    app.handle_mouse(100, 500, false, false, None);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, 2, 0, 1));
}

#[test]
fn sample_map_paint_map_all_and_auto_mapping() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    app.execute_action(Action::SampleNew);
    assert_eq!(app.lock().module.instruments[0].samples.len(), 2);
    assert_eq!(app.selected_sample, 1);
    app.undo.clear();
    app.redo.clear();

    let map_x =
        |col: i32| loomtrak::ui::layout::INS_MAP_X + col * loomtrak::ui::layout::INS_MAP_CW + 4;
    let map_y =
        |row: i32| loomtrak::ui::layout::INS_MAP_Y + row * loomtrak::ui::layout::INS_MAP_CH + 4;

    // Press on note 0, drag to row 2 col 1 (note 25): both get selected sample 1.
    app.handle_mouse(map_x(0), map_y(0), true, false, None);
    app.handle_mouse(map_x(1), map_y(2), true, false, None);
    app.handle_mouse(map_x(1), map_y(2), false, false, None);
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.sample_map[0], 1);
        assert_eq!(ins.sample_map[25], 1);
        assert_eq!(ins.sample_map[1], 0, "unvisited cells stay unchanged");
    }
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Painted sample 01"));
    app.do_undo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Undo: paint sample map"));
    assert_eq!(app.lock().module.instruments[0].sample_map[0], 0);
    assert_eq!(app.lock().module.instruments[0].sample_map[25], 0);
    app.do_redo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Redo: paint sample map"));
    assert_eq!(app.lock().module.instruments[0].sample_map[25], 1);

    // MAP ALL assigns every note to the selected sample in one undo step.
    app.execute_action(Action::SampleMapAll);
    assert!(app.lock().module.instruments[0]
        .sample_map
        .iter()
        .all(|&v| v == 1));
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Mapped all 96 notes to sample 01"));
    app.do_undo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Undo: map all notes"));
    // Undo restores the painted state from before MAP ALL; an unpainted cell is 0.
    {
        let eng = app.lock();
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.sample_map[0], 1);
        assert_eq!(ins.sample_map[25], 1);
        assert_eq!(ins.sample_map[2], 0);
    }

    // A simple click still cycles a single cell and is labeled (note 2 is 0 -> 1).
    app.handle_mouse(map_x(2), map_y(0), true, false, None);
    app.handle_mouse(map_x(2), map_y(0), false, false, None);
    assert_eq!(app.lock().module.instruments[0].sample_map[2], 1);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Mapped note to sample 01"));
    app.do_undo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Undo: sample map"));
    assert_eq!(app.lock().module.instruments[0].sample_map[2], 0);

    // Adding a first sample auto-maps all notes; adding a second sample keeps
    // the map intact and tells the user how to assign notes.
    let mut fresh = make_app(Module::new(4));
    fresh.screen = Screen::Instrument;
    fresh.execute_action(Action::NewInstrument);
    fresh.execute_action(Action::SampleNew);
    {
        let eng = fresh.lock();
        let ins = &eng.module.instruments[0];
        assert_eq!(ins.samples.len(), 1);
        assert!(ins.sample_map.iter().all(|&v| v == 0));
    }
    assert!(fresh
        .status_message()
        .unwrap_or("")
        .contains("mapped to all notes"));
    fresh.execute_action(Action::SampleNew);
    assert!(fresh
        .status_message()
        .unwrap_or("")
        .contains("SAMPLE MAP or MAP ALL"));
    assert!(fresh.lock().module.instruments[0]
        .sample_map
        .iter()
        .all(|&v| v == 0));
}

#[test]
fn instrument_and_sample_workflow_actions_with_undo_labels() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    app.select_instrument(1);
    app.undo.clear();
    app.redo.clear();

    let first_free = |app: &App, skip: Option<usize>| -> usize {
        let eng = app.lock();
        (0..MAX_INSTRUMENTS)
            .find(|&i| {
                Some(i) != skip
                    && eng.module.instruments[i].samples.is_empty()
                    && eng.module.instruments[i].name.is_empty()
            })
            .expect("free instrument slot")
    };

    // New Instrument selects the first unused slot.
    let free = first_free(&app, Some(0));
    app.execute_action(Action::NewInstrument);
    assert_eq!(app.selected_instrument as usize - 1, free);
    assert!(app.status_message().unwrap_or("").contains("ready"));

    // Duplicate Instrument copies samples, map and envelopes with " Copy" name.
    app.select_instrument(1);
    let target = first_free(&app, Some(0));
    app.execute_action(Action::DuplicateInstrument);
    assert_eq!(app.selected_instrument as usize - 1, target);
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[target].name, "Kick Copy");
        assert_eq!(
            eng.module.instruments[target].samples.len(),
            eng.module.instruments[0].samples.len()
        );
        assert_eq!(
            eng.module.instruments[target].sample_map,
            eng.module.instruments[0].sample_map
        );
    }
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Duplicated instrument"));
    app.do_undo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Undo: duplicate instrument"));
    assert!(app.lock().module.instruments[target].samples.is_empty());
    app.do_redo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Redo: duplicate instrument"));
    assert_eq!(app.lock().module.instruments[target].name, "Kick Copy");

    // Duplicate Sample appends a copy and keeps it selected.
    app.select_instrument(1);
    app.execute_action(Action::SampleNew);
    assert_eq!(app.lock().module.instruments[0].samples.len(), 2);
    app.undo.clear();
    app.redo.clear();
    app.execute_action(Action::SampleDuplicate);
    assert_eq!(app.lock().module.instruments[0].samples.len(), 3);
    assert_eq!(app.selected_sample, 2);
    assert_eq!(
        app.lock().module.instruments[0].samples[2].name,
        "New Sample Copy"
    );
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Duplicated sample"));
    app.do_undo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Undo: duplicate sample"));
    assert_eq!(app.lock().module.instruments[0].samples.len(), 2);

    // Move the second sample to a new instrument, mapped to all notes.
    app.selected_sample = 1;
    let move_target = first_free(&app, Some(0));
    app.execute_action(Action::MoveSampleNewInstrument);
    assert_eq!(app.selected_instrument as usize - 1, move_target);
    assert_eq!(app.selected_sample, 0);
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[0].samples.len(), 1);
        assert_eq!(eng.module.instruments[move_target].samples.len(), 1);
        assert_eq!(eng.module.instruments[move_target].name, "New Sample");
        assert!(eng.module.instruments[move_target]
            .sample_map
            .iter()
            .all(|&v| v == 0));
    }
    assert!(app.status_message().unwrap_or("").contains("Moved sample"));
    app.do_undo();
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Undo: move sample to instrument"));
    {
        let eng = app.lock();
        assert_eq!(eng.module.instruments[0].samples.len(), 2);
        assert!(eng.module.instruments[move_target].samples.is_empty());
    }
}

#[test]
fn pattern_channel_header_selects_track_and_drag_autoscrolls() {
    let mut m = Module::new(16);
    m.patterns[0].resize_rows(96, 16);
    let mut app = make_app(m);
    app.screen = Screen::Pattern;

    // Clicking CH02 header selects all rows of channel 2.
    let hx = PAT_GUTTER + 2 * loomtrak::ui::layout::PAT_CELL_W + 20;
    let hy = loomtrak::ui::layout::PAT_HEADER_Y + 5;
    app.handle_mouse(hx, hy, true, false, None);
    app.handle_mouse(hx, hy, false, false, None);
    assert_eq!(app.cursor_channel, 2);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, 95, 2, 2));
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Selected track CH03"));

    // CH08 is directly visible in the default 8-channel pattern viewport.
    let hx8 = PAT_GUTTER + 7 * loomtrak::ui::layout::PAT_CELL_W + 20;
    app.handle_mouse(hx8, hy, true, false, None);
    app.handle_mouse(hx8, hy, false, false, None);
    assert_eq!(app.cursor_channel, 7);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, 95, 7, 7));
    app.pattern_sel = None;
    app.cursor_channel = 0;

    // Shift+click header still toggles mute instead of selecting the track.
    app.pattern_sel = None;
    app.handle_mouse(hx, hy, true, true, None);
    app.handle_mouse(hx, hy, false, true, None);
    assert!(app.lock().mute[2]);
    assert!(app.pattern_sel.is_none());

    // Dragging just below the grid auto-scrolls down and extends the block.
    app.scroll_row = 0;
    app.cursor_row = 0;
    app.cursor_channel = 0;
    app.pattern_sel = None;
    let x = PAT_GUTTER + 10;
    let y0 = PAT_ROWS_Y + 4;
    let below = PAT_ROWS_Y + loomtrak::ui::layout::PAT_ROW_H * PAT_VISIBLE_ROWS as i32 + 12;
    app.handle_mouse(x, y0, true, false, None);
    for _ in 0..4 {
        app.handle_mouse(x, below, true, false, None);
    }
    assert_eq!(app.scroll_row, 4);
    let expected_last = 4 + PAT_VISIBLE_ROWS - 1;
    assert_eq!(app.cursor_row, expected_last);
    assert_eq!(app.pattern_sel.unwrap().bounds(), (0, expected_last, 0, 0));

    // Dragging above the grid scrolls back up.
    let above = PAT_ROWS_Y - 4;
    app.handle_mouse(x, above, true, false, None);
    app.handle_mouse(x, above, true, false, None);
    assert_eq!(app.scroll_row, 2);
    app.handle_mouse(x, above, false, false, None);
    assert!(app.pattern_sel.is_some());
}

#[test]
fn rescan_midi_and_pattern_wav_export_actions() {
    let mut app = make_app(build_demo_song());

    // Top bar exposes both global actions.
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert!(spots
        .iter()
        .any(|h| h.action == Action::RescanMidi && h.y < 16));
    assert!(spots
        .iter()
        .any(|h| h.action == Action::ExportPatternWav && h.y < 16));

    // Action + shortcut set the rescan request and status.
    app.execute_action(Action::RescanMidi);
    assert!(app.midi_rescan_requested);
    assert!(app
        .status_message()
        .unwrap_or("")
        .contains("Rescanning MIDI"));
    app.launchkey_connected = true;
    app.launchkey_led_cache = [1; 16];
    app.midi_keys_down.push(60);
    app.reset_midi_after_rescan();
    assert!(!app.launchkey_connected);
    assert_eq!(app.launchkey_led_cache, [0xFF; 16]);
    assert!(app.midi_keys_down.is_empty());
    app.midi_rescan_requested = false;
    app.handle_keys(&[Key::R], true, true);
    assert!(app.midi_rescan_requested);

    // Current-pattern export opens the WAV file dialog with a _Pxx.wav name.
    let pat = {
        let eng = app.lock();
        app.current_pattern_index(&eng.module)
    };
    app.execute_action(Action::ExportPatternWav);
    match &app.dialog {
        Some(Dialog::File(st)) => {
            assert_eq!(st.mode, FileMode::ExportPatternWav);
            assert!(
                st.filename.ends_with(&format!("_P{pat:02X}.wav")),
                "unexpected name {}",
                st.filename
            );
        }
        other => panic!("expected pattern export file dialog, got {other:?}"),
    }
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());

    // Ctrl+Shift+W opens the same dialog from any screen.
    app.handle_keys(&[Key::W], true, true);
    assert!(matches!(
        &app.dialog,
        Some(Dialog::File(st)) if st.mode == FileMode::ExportPatternWav
    ));
    app.handle_keys(&[Key::Escape], false, false);
}

#[test]
fn pattern_play_row_has_soft_full_width_tint() {
    use loomtrak::ui::fb::PLAY_ROW_BG;
    use loomtrak::ui::layout::{PAT_CELL_W, PAT_CENTER_ROW, PAT_ROW_H};
    let mut app = make_app(Module::new(1));
    app.screen = Screen::Pattern;
    app.cursor_row = 4;
    app.execute_action(Action::PlaySong);
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let _ = app.lock().row;
    let row_y = PAT_ROWS_Y + PAT_CENTER_ROW * PAT_ROW_H;
    // Sample the gaps between cells across the grid (slots 0..5 stay clear of
    // the right-edge row scrollbar).
    let xs: Vec<i32> = (0..6)
        .map(|slot| PAT_GUTTER + slot * PAT_CELL_W + 80)
        .collect();
    for &x in &xs {
        let px = frame.px[((row_y + 5) as usize) * SCREEN_W + x as usize];
        assert_eq!(px, PLAY_ROW_BG, "play-row tint missing at x={x}");
    }
    // The tint stays under the cursor when the cursor sits on the playing row.
    let playing_row = app.lock().row;
    app.cursor_row = playing_row;
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    for &x in &xs {
        let px = frame.px[((row_y + 5) as usize) * SCREEN_W + x as usize];
        assert_eq!(
            px, PLAY_ROW_BG,
            "play-row tint hidden by cursor row at x={x}"
        );
    }
}

#[test]
fn pattern_channel_lanes_have_alternating_backgrounds() {
    use loomtrak::ui::fb::BLACK;
    use loomtrak::ui::layout::{PAT_CELL_W, PAT_GUTTER, PAT_ROWS_Y, PAT_ROW_H};
    fn lane_background(frame: &loomtrak::ui::fb::Frame, slot: usize) -> u32 {
        let x0 = PAT_GUTTER + slot as i32 * PAT_CELL_W;
        let y0 = PAT_ROWS_Y + 2 * PAT_ROW_H;
        let mut counts = std::collections::HashMap::new();
        for y in y0..y0 + PAT_ROW_H {
            for x in x0..x0 + PAT_CELL_W - 2 {
                let px = frame.px[y as usize * SCREEN_W + x as usize];
                *counts.entry(px).or_insert(0usize) += 1;
            }
        }
        counts
            .into_iter()
            .max_by_key(|&(_, n)| n)
            .map(|(c, _)| c)
            .unwrap()
    }
    let luma = |c: u32| (((c >> 16) & 0xff) + ((c >> 8) & 0xff) + (c & 0xff)) as i32;

    let mut app = make_app(Module::new(8));
    app.screen = Screen::Pattern;
    app.cursor_row = 10; // test row 2 is a normal, non-cursor row
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let dark = lane_background(&frame, 0); // CH01 (odd channel number) = darker
    let light = lane_background(&frame, 1); // CH02 = subtle tint
    assert_eq!(dark, BLACK);
    assert_eq!(lane_background(&frame, 2), dark);
    assert_eq!(lane_background(&frame, 3), light);
    assert_ne!(dark, light);
    assert!(
        luma(light) > luma(dark) && luma(light) - luma(dark) <= 90,
        "lane shading should be subtle: dark={dark:06X} light={light:06X}"
    );

    // Shading follows the real channel number when scrolled: slot 0 is CH02
    // (lighter) and slot 1 is CH03 (darker).
    app.scroll_channel = 1;
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(lane_background(&frame, 0), light);
    assert_eq!(lane_background(&frame, 1), dark);
}

#[test]
fn pattern_beat_and_bar_rows_have_subtle_background_bands() {
    use loomtrak::ui::fb::BLACK;
    use loomtrak::ui::layout::{PAT_CELL_W, PAT_GUTTER, PAT_ROWS_Y, PAT_ROW_H};
    let mut app = make_app(Module::new(4));
    app.screen = Screen::Pattern;
    app.cursor_row = 7; // keep sampled rows free of the stronger cursor row
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let bg = |row: usize| -> u32 {
        // The 2px gap between CH01 and CH02 is never covered by glyphs or
        // lane stripes, so it shows the pure row background.
        let x = PAT_GUTTER + PAT_CELL_W - 2;
        let y = PAT_ROWS_Y + row as i32 * PAT_ROW_H + PAT_ROW_H / 2;
        frame.px[y as usize * SCREEN_W + x as usize]
    };
    let luma = |c: u32| (((c >> 16) & 0xff) + ((c >> 8) & 0xff) + (c & 0xff)) as i32;
    assert_eq!(bg(1), BLACK);
    assert_eq!(bg(2), BLACK);
    assert_eq!(bg(5), BLACK);
    let beat = bg(4);
    let bar = bg(16);
    assert_eq!(beat, bg(8), "all ordinary beat rows share one tint");
    assert_eq!(bar, bg(0), "bar rows share the stronger tint");
    assert_ne!(beat, BLACK);
    assert!(
        luma(BLACK) < luma(beat) && luma(beat) < luma(bar) && luma(bar) <= 130,
        "row bands should stay readable but below selection: beat={beat:06X} bar={bar:06X}"
    );
    // Cursor-row highlight remains distinct and overrides the beat band.
    app.cursor_row = 4;
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let x = PAT_GUTTER + PAT_CELL_W - 2;
    let y = PAT_ROWS_Y + 4 * PAT_ROW_H + PAT_ROW_H / 2;
    assert_eq!(
        frame.px[y as usize * SCREEN_W + x as usize],
        0x001A40,
        "cursor row should stay distinct from the beat background"
    );
}

#[test]
fn smooth_playback_follow_scrolls_grid_between_rows() {
    use loomtrak::ui::fb::PLAY_ROW_BG;
    use loomtrak::ui::layout::{MAIN_W, PAT_CELL_W, PAT_CENTER_ROW, PAT_ROW_H};
    let mut m = Module::new(2);
    m.channels = 2;
    m.speed = 1;
    m.bpm = 250;
    m.patterns[0].resize_rows(64, 2);
    m.patterns[0].set(
        7,
        0,
        2,
        Cell {
            note: 49,
            instrument: 1,
            ..Cell::default()
        },
    );
    // An unplayed row to verify inactive note text is dimmed 20%.
    m.patterns[0].set(
        10,
        0,
        2,
        Cell {
            note: 49,
            instrument: 1,
            ..Cell::default()
        },
    );
    m.orders = vec![0];
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.execute_action(Action::PlaySong);
    // Advance one frame at a time to row 7, then half a row (~250 frames).
    while app.lock().row < 7 {
        let mut b = [0.0f32; 2];
        app.lock().render(&mut b);
    }
    let mut b = vec![0.0f32; 2 * 250];
    app.lock().render(&mut b);
    app.update_playback_follow();
    assert_eq!(app.lock().row, 7);
    let progress = app.lock().row_progress();
    assert!((0.4..0.7).contains(&progress), "progress={progress}");
    assert_eq!(app.scroll_row, 0);
    assert_eq!(app.pattern_view_top, -10);
    assert_eq!(app.pattern_scroll_offset_px, 5);
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    // The playhead tint stays at the centered slot across the whole row while
    // the grid is shifted by 5 px, so a cell gap shows the tint mid-band.
    let band_mid = PAT_ROWS_Y + PAT_CENTER_ROW * PAT_ROW_H + 5;
    let x = PAT_GUTTER + PAT_CELL_W + 80;
    assert_eq!(
        frame.px[band_mid as usize * SCREEN_W + x as usize],
        PLAY_ROW_BG
    );
    // Smooth illumination: at half overlap the row number blends from dark
    // gray toward yellow, the white note and yellow instrument digits light
    // up, while an unplayed row's note/instrument text is dimmed 20%.
    // Row-number highlight is 35% softer during active playback.
    assert!(frame.px.iter().any(|&p| p == 0xA3A355));
    assert!(frame.px.iter().any(|&p| p == 0xF8EFCB));
    assert!(frame.px.iter().any(|&p| p == 0xF8EF92));
    assert!(frame.px.iter().any(|&p| p == 0xCCCCCC));
    assert!(frame.px.iter().any(|&p| p == 0xCCCC44));
    assert!(0 < MAIN_W);
    // Advancing another 100 frames increases the smooth pixel offset smoothly.
    let mut b = vec![0.0f32; 2 * 100];
    app.lock().render(&mut b);
    app.update_playback_follow();
    assert!(app.pattern_scroll_offset_px > 5);
}

#[test]
fn pause_and_stop_snap_follow_to_row_line_and_highlight_selected_row_number() {
    use loomtrak::ui::fb::{PLAY_ROW_BG, YELLOW};
    use loomtrak::ui::layout::{PAT_CELL_W, PAT_ROW_H};
    let mut m = Module::new(2);
    m.channels = 2;
    m.speed = 1;
    m.bpm = 250;
    m.patterns[0].resize_rows(64, 2);
    m.orders = vec![0];
    let engine = Arc::new(Mutex::new(Engine::new(m, 50000)));
    let mut app = App::new(engine, false, "test".into(), None);
    app.screen = Screen::Pattern;
    app.execute_action(Action::PlaySong);
    while app.lock().row < 7 {
        let mut b = [0.0f32; 2];
        app.lock().render(&mut b);
    }
    let mut b = vec![0.0f32; 2 * 250];
    app.lock().render(&mut b);
    app.update_playback_follow();
    assert!(app.pattern_scroll_offset_px > 0);

    // Pause: snap to row 7's grid line, keep the playhead band on that row,
    // and highlight its row number in the first column.
    app.execute_action(Action::PauseResume);
    app.update_playback_follow();
    assert!(app.lock().paused);
    assert_eq!(app.pattern_scroll_offset_px, 0);
    assert_eq!(app.scroll_row, 0);
    assert_eq!(app.pattern_view_top, -10);
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let row7_y = PAT_ROWS_Y + (7 - app.pattern_view_top) * PAT_ROW_H;
    let gap_x = PAT_GUTTER + PAT_CELL_W + 80;
    assert_eq!(
        frame.px[((row7_y + 5) as usize) * SCREEN_W + gap_x as usize],
        PLAY_ROW_BG
    );
    // Row 6 just above should not be tinted while paused.
    let row6_y = row7_y - PAT_ROW_H;
    assert_ne!(
        frame.px[((row6_y + 5) as usize) * SCREEN_W + gap_x as usize],
        PLAY_ROW_BG
    );
    assert!((0..24).any(|x| {
        (row7_y..row7_y + PAT_ROW_H).any(|y| frame.px[y as usize * SCREEN_W + x as usize] == YELLOW)
    }));

    // Stop: grid stays aligned on rows; the cursor's row number is highlighted
    // in the first column so the selected editing line stays clear.
    app.execute_action(Action::Stop);
    app.update_playback_follow();
    app.cursor_row = 5;
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(app.pattern_scroll_offset_px, 0);
    let row5_y = PAT_ROWS_Y + (5 - app.scroll_row as i32) * PAT_ROW_H;
    assert!((0..24).any(|x| {
        (row5_y..row5_y + PAT_ROW_H).any(|y| frame.px[y as usize * SCREEN_W + x as usize] == YELLOW)
    }));
}

#[test]
fn midi_release_clears_preview_playhead_and_stale_key_state() {
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Instrument;
    app.select_instrument(1);

    // Normal MIDI note-on starts a long (low-pitched) one-shot preview; release
    // must stop both the sound and sample preview playhead.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 12,
        velocity: 100,
    });
    let mut buf = vec![0.0f32; 2 * 1000];
    app.lock().render(&mut buf);
    assert!(app.lock().preview_sample_pos(1, 0).is_some());
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 12,
    });
    assert!(
        app.lock().preview_sample_pos(1, 0).is_none(),
        "MIDI release must clear the preview playhead"
    );
    assert!(!app.preview_active);
    assert!(!app.midi_preview_owned);

    // Even if the UI preview flag got out of sync, releasing the last MIDI key
    // still clears the engine preview voice via the MIDI-owned marker.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 12,
        velocity: 100,
    });
    app.preview_active = false;
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 12,
    });
    assert!(app.lock().preview_sample_pos(1, 0).is_none());

    // A release whose note no longer matches the active note still stops the
    // preview once no keys remain held (stale active-note desync).
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 12,
        velocity: 100,
    });
    app.midi_active_note = Some(64);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 12,
    });
    assert!(app.lock().preview_sample_pos(1, 0).is_none());

    // Keys released while contextual help is open are not left as ghosts.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    assert!(app.preview_active);
    app.open_context_help();
    assert!(!app.preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_none());
    app.close_context_help();
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 60,
    });
    assert!(app.midi_keys_down.is_empty());
    // A subsequent note preview plays and releases normally.
    app.handle_midi_event(MidiEvent::NoteOn {
        channel: 0,
        note: 62,
        velocity: 100,
    });
    assert!(app.preview_active);
    app.handle_midi_event(MidiEvent::NoteOff {
        channel: 0,
        note: 62,
    });
    assert!(!app.preview_active);
    assert!(app.lock().preview_sample_pos(1, 0).is_none());
}

#[test]
fn crt_cycle_and_visualizer_controls() {
    use loomtrak::ui::crt::{CrtParam, CrtPreset, CrtSettings};
    let mut app = make_app(build_demo_song());
    // persist_prefs stays false in tests, so no display.conf is written.
    assert!(!app.persist_prefs);
    assert!(!app.crt.enabled);

    // Ctrl+G cycles OFF -> CLEAN -> ARCADE -> OFF.
    app.handle_keys(&[Key::G], false, true);
    assert_eq!(app.crt, CrtSettings::preset(CrtPreset::Clean));
    app.handle_keys(&[Key::G], false, true);
    assert_eq!(app.crt, CrtSettings::preset(CrtPreset::Arcade));
    app.handle_keys(&[Key::G], false, true);
    assert!(!app.crt.enabled);

    // Ctrl+K opens the VIS screen with clickable CRT controls.
    app.handle_keys(&[Key::K], false, true);
    assert_eq!(app.screen, Screen::Visualizer);
    assert!(click_spot(&mut app, Action::CrtPreset(CrtPreset::Arcade)));
    assert_eq!(app.crt.label(), "ARCADE");
    let glow = app.crt.glow;
    assert!(click_spot(&mut app, Action::CrtAdjust(CrtParam::Glow, 1)));
    assert_eq!(app.crt.glow, glow + 1);
    assert_eq!(app.crt.label(), "CUSTOM");
    assert!(click_spot(&mut app, Action::CrtSet(CrtParam::Mask, 9)));
    assert_eq!(app.crt.mask, 9);
    // OFF keeps the tuned values for next time.
    assert!(click_spot(&mut app, Action::CrtPreset(CrtPreset::Off)));
    assert!(!app.crt.enabled);
    assert_eq!(app.crt.mask, 9);
    // Adjusting while off turns the effect back on.
    assert!(click_spot(
        &mut app,
        Action::CrtAdjust(CrtParam::Scanlines, -1)
    ));
    assert!(app.crt.enabled);
}

#[test]
fn visualizer_scopes_mute_and_spectrum_reacts_to_playback() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::Tab(Screen::Visualizer));
    app.execute_action(Action::PlaySong);
    {
        let mut eng = app.lock();
        let mut buf = vec![0.0f32; 1024];
        for _ in 0..40 {
            eng.render(&mut buf);
        }
    }
    for _ in 0..3 {
        app.update_visuals();
    }
    assert!(
        app.vis.bars.iter().any(|&b| b > 0.2),
        "spectrum shows energy while playing"
    );
    // Every channel has a scope hotspot that toggles mute.
    let channels = app.lock().module.channels;
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    for ch in 0..channels {
        assert!(spots.iter().any(|h| h.action == Action::ChannelMute(ch)));
    }
    assert!(click_spot(&mut app, Action::ChannelMute(2)));
    assert!(app.lock().mute[2]);
    assert!(click_spot(&mut app, Action::ChannelMute(2)));
    assert!(!app.lock().mute[2]);

    // The deck SCOPE box flips to a mini spectrum and back.
    assert!(click_spot(&mut app, Action::DeckScopeToggle));
    assert!(app.deck_spectrum);
    assert!(click_spot(&mut app, Action::DeckScopeToggle));
    assert!(!app.deck_spectrum);
}

// ---- Master FX rack ---------------------------------------------------------

fn short_tone_module() -> Module {
    let mut m = Module::new(1);
    m.channels = 1;
    m.speed = 1;
    m.bpm = 255;
    m.orders = vec![0];
    m.patterns[0] = Pattern::new(4, 1);
    m.instruments[0] = Instrument {
        sample_map: [0; 96],
        samples: vec![Sample {
            data: (0..600).map(|i| ((i as f32) * 0.15).sin() * 0.5).collect(),
            volume: 64,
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

fn wait_for_export(app: &mut App) {
    let start = Instant::now();
    while app.wav_export.is_some() {
        app.poll_wav_export();
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "WAV export did not finish"
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    app.poll_wav_export();
}

#[test]
fn master_fx_dialog_opens_and_edits_the_live_rack() {
    use loomtrak::engine::master_fx::{FxModule, FxParam, FxPreset, MasterFxSettings};
    let mut app = make_app(build_demo_song());
    assert_eq!(app.lock().master_fx(), MasterFxSettings::default());
    assert!(!app.lock().master_fx_active());

    // The FX button sits on the mixer MSTR row.
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let button = spots
        .iter()
        .find(|h| h.action == Action::OpenMasterFx)
        .expect("mixer FX button");
    assert_eq!(button.y, SIDEBAR_MASTER_Y);
    assert!(button.x >= SIDEBAR_MASTER_BAR_X + SIDEBAR_MASTER_BAR_W);
    assert!(click_spot(&mut app, Action::OpenMasterFx));
    assert!(matches!(app.dialog, Some(Dialog::MasterFx)));
    assert_eq!(
        HelpTarget::for_dialog(app.dialog.as_ref().unwrap()),
        HelpTarget::MasterFx
    );
    app.handle_keys(&[Key::Escape], false, false);
    assert!(app.dialog.is_none());

    // Ctrl+B opens it from the pattern screen; Ctrl+B again closes it.
    app.screen = Screen::Pattern;
    app.handle_keys(&[Key::B], false, true);
    assert!(matches!(app.dialog, Some(Dialog::MasterFx)));

    // Clicking module switches, presets, steppers and level bars.
    assert!(click_spot(
        &mut app,
        Action::MasterFxToggleModule(FxModule::Filter)
    ));
    assert!(app.lock().master_fx().filter_on);
    assert!(app.lock().master_fx_active());
    assert!(click_spot(
        &mut app,
        Action::MasterFxSet(FxParam::FilterMode, 2)
    ));
    assert_eq!(app.lock().master_fx().filter_mode, 2);
    assert!(click_spot(
        &mut app,
        Action::MasterFxToggleModule(FxModule::Filter)
    ));
    assert!(!app.lock().master_fx().filter_on);

    assert!(click_spot(
        &mut app,
        Action::MasterFxPreset(FxPreset::BigHall)
    ));
    assert_eq!(app.lock().master_fx(), FxPreset::BigHall.settings());
    let size = app.lock().master_fx().reverb_size;
    assert!(click_spot(
        &mut app,
        Action::MasterFxAdjust(FxParam::ReverbSize, 1)
    ));
    assert_eq!(app.lock().master_fx().reverb_size, size + 5);
    assert_eq!(app.master_fx_sel, FxParam::ReverbSize);
    // A level-bar segment sets an absolute value (last segment = maximum).
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    let seg_max = spots
        .iter()
        .filter_map(|h| match h.action {
            Action::MasterFxSet(FxParam::ReverbMix, v) => Some(v),
            _ => None,
        })
        .max()
        .expect("reverb mix level bar");
    assert_eq!(seg_max, 100);
    assert!(click_spot(
        &mut app,
        Action::MasterFxSet(FxParam::ReverbMix, 100)
    ));
    assert_eq!(app.lock().master_fx().reverb_mix, 100);

    // Keyboard: Down moves the focus, Right adjusts, Space toggles the module,
    // B bypasses the rack, number keys load presets.
    app.execute_action(Action::MasterFxSelect(FxParam::DelayTime));
    app.handle_keys(&[Key::Down], false, false);
    assert_eq!(app.master_fx_sel, FxParam::DelayMs);
    app.handle_keys(&[Key::Up], false, false);
    let t = app.lock().master_fx().delay_time;
    app.handle_keys(&[Key::Right], false, false);
    assert_eq!(app.lock().master_fx().delay_time, t + 1);
    assert!(!app.lock().master_fx().delay_on);
    app.handle_keys(&[Key::Space], false, false);
    assert!(app.lock().master_fx().delay_on);
    app.handle_keys(&[Key::B], false, false);
    assert!(!app.lock().master_fx().enabled);
    assert!(!app.lock().master_fx_active());
    app.handle_keys(&[Key::B], false, false);
    assert!(app.lock().master_fx_active());
    app.handle_keys(&[Key::Key2], false, false);
    assert_eq!(app.lock().master_fx(), FxPreset::LoFi.settings());
    app.handle_keys(&[Key::R], false, false);
    assert!(!app.lock().master_fx().reverb_on);

    // Contextual help covers the dialog, and the rack renders while playing.
    app.open_context_help();
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::MasterFx)
    );
    app.close_context_help();
    app.execute_action(Action::PlaySong);
    {
        let mut eng = app.lock();
        let mut buf = vec![0.0f32; 2048];
        eng.render(&mut buf);
        assert!(buf.iter().all(|v| v.is_finite()));
    }
    let (frame, _) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    app.execute_action(Action::Stop);

    // Close via the CLOSE button; Ctrl+B also closes when open.
    assert!(click_spot(&mut app, Action::MasterFxClose));
    assert!(app.dialog.is_none());
    app.handle_keys(&[Key::B], false, true);
    assert!(matches!(app.dialog, Some(Dialog::MasterFx)));
    app.handle_keys(&[Key::B], false, true);
    assert!(app.dialog.is_none());
    // The rack stays as configured after closing (session mixer setting).
    assert_eq!(
        app.lock().master_fx().crush_on,
        FxPreset::LoFi.settings().crush_on
    );
}

#[test]
fn wav_exports_honour_the_master_fx_rack() {
    use loomtrak::engine::master_fx::{FxPreset, MasterFxSettings};
    let dir = temp_dir("masterfx_export");
    let mut app = make_app(short_tone_module());
    let mut export = |app: &mut App, name: &str, fx: MasterFxSettings, pattern: bool| {
        app.lock().set_master_fx(fx);
        let path = dir.join(name);
        let mode = if pattern {
            FileMode::ExportPatternWav
        } else {
            FileMode::ExportWav
        };
        app.perform_save(path.clone(), mode);
        assert!(matches!(app.dialog, Some(Dialog::WavExport)));
        wait_for_export(app);
        loomtrak::wav::load_wav_file(&path).unwrap().samples
    };
    let dry = export(&mut app, "dry.wav", MasterFxSettings::default(), false);
    let crushed_fx = MasterFxSettings {
        crush_on: true,
        crush_bits: 3,
        crush_down: 2,
        crush_mix: 100,
        ..MasterFxSettings::default()
    };
    let crushed = export(&mut app, "crushed.wav", crushed_fx, false);
    assert!(dry.iter().any(|v| v.abs() > 0.01));
    assert_eq!(dry.len(), crushed.len());
    assert_ne!(dry, crushed, "F11 export must include the rack");
    let hall = export(&mut app, "hall.wav", FxPreset::BigHall.settings(), false);
    assert!(
        hall.len() > dry.len(),
        "reverb tail should ring out in the export"
    );
    let bypass = export(
        &mut app,
        "bypass.wav",
        MasterFxSettings {
            enabled: false,
            ..FxPreset::BigHall.settings()
        },
        false,
    );
    assert_eq!(bypass, dry, "bypassed rack must leave the export untouched");

    // Pattern WAV export copies the rack the same way.
    let pat_dry = export(&mut app, "p_dry.wav", MasterFxSettings::default(), true);
    let pat_fx = export(&mut app, "p_fx.wav", crushed_fx, true);
    assert_ne!(pat_dry, pat_fx, "pattern export must include the rack");
}

#[test]
fn projects_remember_the_master_fx_rack() {
    use loomtrak::engine::master_fx::{FxPreset, MasterFxSettings};
    let dir = temp_dir("masterfx_project");
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::MasterFxPreset(FxPreset::DubDelay));
    let path = dir.join("song.loomtrak");
    app.perform_save(path.clone(), FileMode::SaveProject);
    assert!(path.exists());

    // Loading the project restores its rack ...
    app.lock().set_master_fx(MasterFxSettings::default());
    app.load_module_from(&path);
    assert_eq!(app.lock().master_fx(), FxPreset::DubDelay.settings());

    // ... while XM files keep the current session rack.
    let xm = dir.join("song.xm");
    app.perform_save(xm.clone(), FileMode::SaveModule);
    app.execute_action(Action::MasterFxPreset(FxPreset::Telephone));
    app.load_module_from(&xm);
    assert_eq!(app.lock().master_fx(), FxPreset::Telephone.settings());
}

/// A minimal hand-assembled S3M: one 32-frame unsigned sample, one pattern
/// with a C-4 on channel 1 (left) and orders [0, end].
fn tiny_s3m() -> Vec<u8> {
    let mut d = vec![0u8; 0x110];
    d[..4].copy_from_slice(b"Tiny");
    d[0x1C] = 0x1A;
    d[0x1D] = 16;
    d[0x20] = 2; // orders
    d[0x22] = 1; // instruments
    d[0x24] = 1; // patterns
    d[0x2A] = 2; // unsigned samples
    d[0x2C..0x30].copy_from_slice(b"SCRM");
    d[0x30] = 64;
    d[0x31] = 6;
    d[0x32] = 125;
    d[0x33] = 0xB0;
    d[0x40..0x60].fill(255);
    d[0x40] = 0;
    d[0x41] = 8;
    d[0x60] = 0;
    d[0x61] = 255;
    d[0x62] = 0x07; // instrument at 0x70
    d[0x64] = 0x0C; // pattern at 0xC0
    let h = 0x70;
    d[h] = 1;
    d[h + 0x0E] = 0x11; // sample data at 0x110
    d[h + 0x10] = 32;
    d[h + 0x1C] = 64;
    d[h + 0x20..h + 0x22].copy_from_slice(&8363u16.to_le_bytes());
    d[h + 0x30..h + 0x34].copy_from_slice(b"Saw!");
    d[h + 0x4C..h + 0x50].copy_from_slice(b"SCRS");
    let mut pat = vec![0x20, 0x40, 0x01, 0x00];
    pat.extend(std::iter::repeat_n(0u8, 63));
    d[0xC0..0xC2].copy_from_slice(&((pat.len() + 2) as u16).to_le_bytes());
    d[0xC2..0xC2 + pat.len()].copy_from_slice(&pat);
    d.extend((0..32u8).map(|i| i * 8));
    d
}

#[test]
fn open_dialog_lists_and_loads_s3m_and_it() {
    let dir = temp_dir("s3m_it_open");
    std::fs::write(dir.join("tiny.s3m"), tiny_s3m()).unwrap();
    std::fs::write(dir.join("other.IT"), b"IMPM").unwrap();
    std::fs::write(dir.join("notes.txt"), b"x").unwrap();
    let mut app = make_app(build_demo_song());
    app.last_dir = dir.clone();
    app.open_file_browser(FileMode::OpenModule);
    let names: Vec<String> = match &app.dialog {
        Some(Dialog::File(st)) => st.entries.iter().map(|e| e.name.clone()).collect(),
        _ => panic!("expected open dialog"),
    };
    assert!(names.contains(&"tiny.s3m".to_string()), "{names:?}");
    assert!(names.contains(&"other.IT".to_string()), "{names:?}");
    assert!(!names.contains(&"notes.txt".to_string()), "{names:?}");
    app.dialog = None;

    let path = dir.join("tiny.s3m");
    app.load_module_from(&path);
    assert!(app.dialog.is_none(), "load failed: {:?}", app.dialog);
    {
        let eng = app.engine.lock().unwrap();
        assert_eq!(eng.module.name, "Tiny");
        assert_eq!(eng.module.tracker, "S3M import");
        assert_eq!(eng.module.channels, 2);
        assert_eq!(eng.module.patterns[0].get(0, 0, 2).note, 49);
        assert_eq!(eng.module.instruments[0].samples[0].data.len(), 32);
        assert_eq!(eng.module.path.as_deref(), Some(path.as_path()));
    }
    // Song Info shows the source format.
    assert!(render::source_format_label(&app.engine.lock().unwrap().module).contains("S3M"));

    // A corrupt IT shows an error dialog instead of loading.
    app.load_module_from(&dir.join("other.IT"));
    assert!(matches!(
        app.dialog,
        Some(Dialog::Message { error: true, .. })
    ));
    app.dialog = None;

    // Quick save must not overwrite the .s3m with XM data: it opens Save XM
    // with <stem>.xm in the source folder instead.
    let before = std::fs::read(&path).unwrap();
    app.quick_save();
    match &app.dialog {
        Some(Dialog::File(st)) => {
            assert_eq!(st.mode, FileMode::SaveModule);
            assert_eq!(st.filename, "tiny.xm");
            assert_eq!(st.dir, dir);
        }
        other => panic!("expected save dialog, got {other:?}"),
    }
    assert_eq!(std::fs::read(&path).unwrap(), before);
    app.handle_keys(&[Key::Enter], false, false);
    let xm_path = dir.join("tiny.xm");
    assert!(xm_path.exists());
    let back = loomtrak::xm::load_xm(&xm_path).unwrap();
    assert_eq!(back.name, "Tiny");
    assert_eq!(back.patterns[0].get(0, 0, 2).note, 49);
    // Now the song lives in an XM file, so quick save writes in place.
    assert_eq!(
        app.engine.lock().unwrap().module.path.as_deref(),
        Some(xm_path.as_path())
    );
    app.quick_save();
    assert!(app.dialog.is_none());
}

#[test]
fn ctrl_b_opens_the_master_fx_rack_from_every_screen() {
    for screen in [
        Screen::Pattern,
        Screen::Instrument,
        Screen::Sample,
        Screen::Orders,
        Screen::Arranger,
        Screen::Jam,
        Screen::Visualizer,
    ] {
        let mut app = make_app(build_demo_song());
        app.screen = screen;
        app.handle_keys(&[Key::B], false, true);
        assert!(
            matches!(app.dialog, Some(Dialog::MasterFx)),
            "Ctrl+B did not open the FX rack on {screen:?}"
        );
    }
}

#[test]
fn ctrl_b_opens_the_master_fx_rack_after_ctrl_k() {
    let mut app = make_app(build_demo_song());
    // Windowing layers also report the Ctrl key itself as pressed.
    app.handle_keys(&[Key::LeftCtrl, Key::K], false, true);
    assert_eq!(app.screen, Screen::Visualizer);
    app.handle_keys(&[Key::LeftCtrl, Key::B], false, true);
    assert!(
        matches!(app.dialog, Some(Dialog::MasterFx)),
        "dialog after Ctrl+K, Ctrl+B: {:?}",
        app.dialog.as_ref().map(|d| std::mem::discriminant(d))
    );
}

// ---------------------------------------------------------------------------
// BEAT drum machine
// ---------------------------------------------------------------------------

use loomtrak::beat::{self as beatgrid, Genre, StepState};
use loomtrak::drumsynth::{DrumVoice, DRUM_NOTE, LANE_COUNT};
use loomtrak::ui::beat::{self as beatui, BeatAction};

fn beat_spec(app: &App) -> beatui::BeatView {
    let eng = app.lock();
    beatui::view(&app.beat, app.selected_order, app.follow_playback, &eng)
}

fn beat_step(app: &App, voice: DrumVoice, row: usize) -> StepState {
    let v = beat_spec(app);
    let eng = app.lock();
    beatgrid::read_step(&eng.module, v.pat_idx, &v.spec, voice, row)
}

#[test]
fn beat_shortcut_tab_and_help_topic() {
    let mut app = make_app(build_demo_song());
    // Ctrl+Shift+B opens BEAT; plain Ctrl+B still opens the FX rack.
    app.handle_keys(&[Key::LeftCtrl, Key::B], true, true);
    assert_eq!(app.screen, Screen::Beat);
    assert!(app.dialog.is_none());
    app.handle_keys(&[Key::B], false, true);
    assert!(matches!(app.dialog, Some(Dialog::MasterFx)));
    app.dialog = None;
    app.screen = Screen::Pattern;
    assert!(click_spot(&mut app, Action::Tab(Screen::Beat)));
    assert_eq!(app.screen, Screen::Beat);
    app.handle_keys(&[Key::F1], false, false);
    assert_eq!(
        app.context_help.as_ref().map(|h| h.target),
        Some(HelpTarget::Beat)
    );
    app.context_help = None;
    // Every tab still fits next to the info text.
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    let beat_tab = spots
        .iter()
        .find(|h| h.action == Action::Tab(Screen::Beat))
        .expect("BEAT tab");
    assert!(beat_tab.x + beat_tab.w < loomtrak::ui::layout::MAIN_W - 8 * 10);
}

#[test]
fn beat_grid_toggles_steps_in_the_pattern_with_accent_and_undo() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::Tab(Screen::Beat));
    let channels_before = app.lock().module.channels;
    assert!(
        !beat_spec(&app).ready,
        "no drum lanes before the first step"
    );
    // First click creates the BT instruments and the drum lanes.
    assert!(click_spot(&mut app, Action::Beat(BeatAction::Step(0, 0))));
    let v = beat_spec(&app);
    assert!(v.ready);
    assert_eq!(
        v.spec.base, channels_before,
        "lanes go after the used channels"
    );
    let kick_ins = v.spec.instruments[DrumVoice::Kick.index()];
    {
        let eng = app.lock();
        assert_eq!(eng.module.channels, channels_before + LANE_COUNT);
        assert_eq!(
            eng.module.instruments[kick_ins as usize - 1].name,
            "BT Kick"
        );
        // ALL BARS: the step repeats in every 16-row bar of the pattern.
        for row in [0, 16, 32, 48] {
            let c = eng.module.patterns[v.pat_idx].get(row, v.spec.base, eng.module.channels);
            assert_eq!((c.note, c.instrument, c.volume), (DRUM_NOTE, kick_ins, 0));
        }
    }
    assert_eq!(beat_step(&app, DrumVoice::Kick, 0), StepState::On);
    // Second click = accent (volume column 40), third = off.
    assert!(click_spot(&mut app, Action::Beat(BeatAction::Step(0, 0))));
    assert_eq!(beat_step(&app, DrumVoice::Kick, 0), StepState::Accent);
    {
        let eng = app.lock();
        let c = eng.module.patterns[v.pat_idx].get(16, v.spec.base, eng.module.channels);
        assert_eq!(c.volume, 0x50);
    }
    assert!(click_spot(&mut app, Action::Beat(BeatAction::Step(0, 0))));
    assert_eq!(beat_step(&app, DrumVoice::Kick, 32), StepState::Off);
    // Shift+click goes straight to an accent.
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.hotspots = spots;
    let h = app
        .hotspots
        .iter()
        .find(|h| h.action == Action::Beat(BeatAction::Step(1, 4)))
        .cloned()
        .unwrap();
    app.handle_mouse(h.x + 2, h.y + 2, true, true, None);
    app.handle_mouse(h.x + 2, h.y + 2, false, true, None);
    assert_eq!(beat_step(&app, DrumVoice::Snare, 4), StepState::Accent);
    // Keyboard: cursor + Space toggles, A accents; undo walks back.
    app.handle_keys(
        &[Key::Down, Key::Down, Key::Right, Key::Right],
        false,
        false,
    );
    assert_eq!((app.beat.voice, app.beat.step), (3, 6));
    app.handle_keys(&[Key::Space], false, false);
    assert_eq!(beat_step(&app, DrumVoice::ClosedHat, 6), StepState::On);
    app.handle_keys(&[Key::A], false, false);
    assert_eq!(beat_step(&app, DrumVoice::ClosedHat, 6), StepState::Accent);
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(beat_step(&app, DrumVoice::ClosedHat, 6), StepState::On);
    // ALL BARS off: only the shown bar changes.
    app.execute_action(Action::Beat(BeatAction::ToggleLink));
    app.execute_action(Action::Beat(BeatAction::Page(1)));
    assert_eq!(beat_spec(&app).page, 1);
    app.execute_action(Action::Beat(BeatAction::Step(7, 2)));
    assert_eq!(beat_step(&app, DrumVoice::Rim, 18), StepState::On);
    assert_eq!(beat_step(&app, DrumVoice::Rim, 2), StepState::Off);
}

#[test]
fn beat_mute_solo_swing_and_step_length() {
    let mut app = make_app(Module::new(4));
    app.execute_action(Action::Tab(Screen::Beat));
    app.execute_action(Action::Beat(BeatAction::Step(3, 0)));
    app.execute_action(Action::Beat(BeatAction::Step(3, 1)));
    let v = beat_spec(&app);
    assert_eq!(v.spec.base, 0, "an empty song puts the lanes first");
    let hat_ch = v.spec.channel(DrumVoice::ClosedHat);
    // Row mute/solo drive the lane's mixer channel.
    assert!(click_spot(&mut app, Action::MixerMute(hat_ch)));
    assert!(app.lock().mute[hat_ch]);
    app.handle_keys(&[Key::M], false, false);
    assert!(!app.lock().mute[hat_ch]);
    app.handle_keys(&[Key::S], false, false);
    assert!(app.lock().solo[hat_ch]);
    // Swing: off-beat steps get EDx, on-beat steps do not.
    assert!(click_spot(&mut app, Action::Beat(BeatAction::Swing(1))));
    app.execute_action(Action::Beat(BeatAction::Swing(1)));
    {
        let eng = app.lock();
        let ch = eng.module.channels;
        let off = eng.module.patterns[0].get(1, hat_ch, ch);
        let on = eng.module.patterns[0].get(0, hat_ch, ch);
        assert_eq!((off.effect, off.param), (FX_EXTENDED, 0xD2));
        assert!(!on.has_effect());
    }
    // New off-beat steps pick up the swing too; swing is capped at speed-1.
    app.execute_action(Action::Beat(BeatAction::Step(0, 3)));
    for _ in 0..20 {
        app.execute_action(Action::Beat(BeatAction::Swing(1)));
    }
    {
        let eng = app.lock();
        let c = eng.module.patterns[0].get(3, 0, eng.module.channels);
        assert_eq!((c.effect, c.param), (FX_EXTENDED, 0xD5));
    }
    app.handle_keys(&[Key::LeftBracket; 20], false, false);
    {
        let eng = app.lock();
        assert!(eng.module.patterns[0].cells.iter().all(|c| !c.has_effect()));
    }
    // Step length 2 rows: step 1 is row 2.
    app.execute_action(Action::Beat(BeatAction::StepLen(1)));
    app.execute_action(Action::Beat(BeatAction::Step(1, 1)));
    assert_eq!(beat_step(&app, DrumVoice::Snare, 2), StepState::On);
    assert_eq!(beat_spec(&app).pages, 2);
}

#[test]
fn beat_kit_change_and_knobs_rerender_instruments() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::Tab(Screen::Beat));
    assert!(click_spot(&mut app, Action::Beat(BeatAction::Kit(0))));
    let ins = beatgrid::find_instruments(&app.lock().module);
    assert!(ins.iter().all(|&i| i != 0), "kit creates every BT voice");
    let kick = ins[DrumVoice::Kick.index()] as usize - 1;
    let boom = app.lock().module.instruments[kick].samples[0].data.clone();
    assert!(click_spot(&mut app, Action::Beat(BeatAction::Kit(1))));
    {
        let eng = app.lock();
        let s = &eng.module.instruments[kick].samples[0];
        assert_ne!(s.data, boom, "PUNCH kick differs from BOOM");
        assert_eq!(s.rel_note, loomtrak::drumsynth::DRUM_REL_NOTE);
    }
    assert_eq!(app.beat.kit_label(), "PUNCH");
    // A knob tweak re-renders only that voice; tweaks share one undo step.
    app.execute_action(Action::Beat(BeatAction::Voice(1)));
    assert_eq!(app.selected_instrument, ins[DrumVoice::Snare.index()]);
    let snare = ins[DrumVoice::Snare.index()] as usize - 1;
    let before = app.lock().module.instruments[snare].samples[0].data.clone();
    let undo_len = app.undo.len();
    assert!(click_spot(&mut app, Action::Beat(BeatAction::Knob(3, 1))));
    app.handle_keys(&[Key::Tab, Key::Tab, Key::Tab, Key::Equal], false, false);
    assert_eq!(app.undo.len(), undo_len + 1);
    let after = app.lock().module.instruments[snare].samples[0].data.clone();
    assert!(after.len() > before.len(), "longer decay = longer sample");
    assert_eq!(app.beat.kit_label(), "CUSTOM");
    // Re-entering the screen reads the knobs back from the sample names.
    let knobs = app.beat.knobs;
    app.beat = Default::default();
    app.execute_action(Action::Tab(Screen::Pattern));
    app.execute_action(Action::Tab(Screen::Beat));
    assert_eq!(app.beat.knobs, knobs);
    app.handle_keys(&[Key::Z], false, true);
    assert_eq!(app.lock().module.instruments[snare].samples[0].data, before);
}

#[test]
fn beat_randomize_and_presets_stay_in_range_and_export() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::Tab(Screen::Beat));
    for g in Genre::ALL {
        for _ in 0..3 {
            assert!(click_spot(&mut app, Action::Beat(BeatAction::Randomize(g))));
            let v = beat_spec(&app);
            let eng = app.lock();
            let m = &eng.module;
            let speed = m.speed as u8;
            let mut hits = 0;
            for row in 0..m.patterns[v.pat_idx].rows {
                for lane in 0..LANE_COUNT {
                    let c = m.patterns[v.pat_idx].get(row, v.spec.base + lane, m.channels);
                    if c.is_empty() {
                        continue;
                    }
                    hits += 1;
                    assert_eq!(c.note, DRUM_NOTE);
                    let voice = v.spec.voice_for_instrument(c.instrument).expect("BT voice");
                    assert_eq!(voice.lane(), lane);
                    assert!(c.volume == 0 || c.volume == 0x50);
                    assert!(
                        !c.has_effect()
                            || (c.effect == FX_EXTENDED
                                && c.param >> 4 == 0xD
                                && (c.param & 0xF) < speed)
                    );
                }
            }
            assert!(hits >= 16, "{g:?} made a sparse beat: {hits}");
            // Downbeat kick is always there.
            assert_eq!(
                beatgrid::read_step(m, v.pat_idx, &v.spec, DrumVoice::Kick, 0),
                StepState::Accent
            );
        }
    }
    for p in 0..beatgrid::PRESETS.len() {
        app.handle_keys(
            &[[
                Key::Key1,
                Key::Key2,
                Key::Key3,
                Key::Key4,
                Key::Key5,
                Key::Key6,
            ][p]],
            false,
            false,
        );
        assert_eq!(app.beat.swing, beatgrid::PRESETS[p].swing);
    }
    // Plain tracker data: XM round trip, MOD export and a WAV render.
    let dir = temp_dir("beat");
    let path = dir.join("beat.xm");
    loomtrak::save_module(&path, &app.lock().module).unwrap();
    let back = loomtrak::load_module(&path).unwrap();
    let v = beat_spec(&app);
    assert_eq!(beatgrid::find_instruments(&back), v.spec.instruments);
    assert_eq!(
        beatgrid::detect_base(&back, v.pat_idx, &v.spec.instruments),
        Some(v.spec.base)
    );
    let s = beatgrid::stored_settings(&back, v.spec.instruments[0]).unwrap();
    assert_eq!(s.0, app.beat.knobs[0]);
    assert!(loomtrak::modfile::write_mod(&back).is_ok());
    let wav = loomtrak::engine::render_module(&back, 22050, 2.0);
    assert!(wav.iter().any(|s| s.abs() > 0.05));
}

#[test]
fn beat_playhead_follows_playback_and_screen_renders() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::Tab(Screen::Beat));
    app.execute_action(Action::Beat(BeatAction::Preset(0)));
    assert!(click_spot(&mut app, Action::PlayPattern));
    {
        let mut eng = app.lock();
        let mut buf = vec![0.0f32; 1024];
        for _ in 0..60 {
            eng.render(&mut buf);
        }
    }
    let v = beat_spec(&app);
    let row = app.lock().row;
    assert!(row > 0);
    assert_eq!(v.play_step, Some(row % 16));
    // Editing while playing writes straight into the playing pattern.
    app.execute_action(Action::Beat(BeatAction::Step(9, 15)));
    assert_eq!(beat_step(&app, DrumVoice::Cymbal, 15), StepState::On);
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert!(spots
        .iter()
        .any(|h| h.action == Action::Beat(BeatAction::Step(9, 15))));
    assert!(frame.px.contains(&0xFFFFFF));
    app.handle_keys(&[Key::F8], false, false);
    assert!(beat_spec(&app).play_step.is_none());
}
