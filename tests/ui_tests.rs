//! Integration tests for the tracker UI logic, editing operations and dialogs.

use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use loomtrak::demo::build_demo_song;
use loomtrak::engine::Engine;
use loomtrak::midi::MidiEvent;
use loomtrak::model::*;
use loomtrak::ui::app::*;
use loomtrak::ui::fb::{SCREEN_H, SCREEN_W};
use loomtrak::ui::fx_assist;
use loomtrak::ui::layout::{
    ARR_CELL_W, ARR_GUTTER, ARR_ROWS_Y, ARR_ROW_H, DECK_ORDER_SCROLL_H, DECK_ORDER_SCROLL_X,
    DECK_ORDER_SCROLL_Y, DECK_ORDER_VISIBLE, FILE_SCROLL_H, FILE_SCROLL_X, FILE_SCROLL_Y,
    LANE_PICKER_SCROLL_H, LANE_PICKER_SCROLL_X, LANE_PICKER_SCROLL_Y, LANE_PICKER_VISIBLE,
    ORDERS_SCROLL_H, ORDERS_SCROLL_X, ORDERS_SCROLL_Y, ORDERS_VISIBLE, PATTERN_ROWS_SCROLL_H,
    PATTERN_ROWS_SCROLL_X, PAT_CH_ARROW_L_X, PAT_CH_ARROW_R_X, PAT_CH_TRACK_W, PAT_CH_TRACK_X,
    PAT_GUTTER, PAT_ROWS_Y, PAT_SCROLL_Y, PAT_VISIBLE_ROWS, SIDEBAR_ORDERS_SCROLL_H,
    SIDEBAR_ORDERS_SCROLL_X, SIDEBAR_ORDERS_SCROLL_Y, SIDEBAR_ORDERS_VISIBLE,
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
    // F12 orders, F1 help, F2 pattern.
    app.handle_keys(&[Key::F12], false, false);
    assert_eq!(app.screen, Screen::Orders);
    app.handle_keys(&[Key::F1], false, false);
    assert_eq!(app.screen, Screen::Help);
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
    app.execute_action(Action::ChanInc);
    let eng = app.lock();
    assert_eq!(eng.module.channels, 8);
    assert_eq!(
        eng.module.patterns[0].cells.len(),
        eng.module.patterns[0].rows * 8
    );
}

#[test]
fn save_open_overwrite_and_export_wav() {
    let dir = temp_dir("files");
    let mut app = make_app(Module::new(4));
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

    // Advance 25 ticks (row 25 of pattern 0) and follow.
    {
        let mut buf = vec![0.0f32; 2 * (25 * 500 + 1)];
        app.lock().render(&mut buf);
    }
    app.update_playback_follow();
    assert_eq!(app.selected_order, 0);
    assert_eq!(app.scroll_row, 19); // 25 - 6 lead rows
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

    // Clicking the right end of the track jumps to the last 7-channel window.
    let right_x = PAT_CH_TRACK_X + PAT_CH_TRACK_W - 4;
    app.handle_mouse(right_x, y, true, false, None);
    app.handle_mouse(right_x, y, false, false, None);
    assert_eq!(app.scroll_channel, 9);
    assert_eq!(app.cursor_channel, 9);

    // Drag the thumb back to the left edge.
    let (tx, _tw) = loomtrak::ui::layout::pat_channel_thumb(9, 16);
    app.handle_mouse(tx + 10, y, true, false, None);
    assert!(app.pat_ch_drag.is_some());
    app.handle_mouse(PAT_CH_TRACK_X + 10, y, true, false, None);
    assert_eq!(app.scroll_channel, 0);
    assert_eq!(app.cursor_channel, 6); // clamped to the rightmost visible channel
    app.handle_mouse(PAT_CH_TRACK_X + 10, y, false, false, None);
    assert!(app.pat_ch_drag.is_none());

    // Shift+Tab moves to the previous channel (wrapping to 16) and scrolls.
    app.cursor_channel = 0;
    app.scroll_channel = 0;
    app.handle_keys(&[Key::Tab], true, false);
    assert_eq!(app.cursor_channel, 15);
    assert_eq!(app.scroll_channel, 9);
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

    // ---- Orders lists (sidebar, deck, Orders screen) -------------------
    let mut m = Module::new(4);
    m.orders = vec![0; 70];
    let mut app = make_app(m);
    app.screen = Screen::Pattern;
    let _ = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    // Sidebar orders scrollbar track jump near bottom.
    let sx = SIDEBAR_ORDERS_SCROLL_X + 3;
    app.handle_mouse(
        sx,
        SIDEBAR_ORDERS_SCROLL_Y + SIDEBAR_ORDERS_SCROLL_H - 8,
        true,
        false,
        None,
    );
    app.handle_mouse(
        sx,
        SIDEBAR_ORDERS_SCROLL_Y + SIDEBAR_ORDERS_SCROLL_H - 8,
        false,
        false,
        None,
    );
    assert!(app.side_order_scroll > 0);
    assert!(app.selected_order >= app.side_order_scroll);
    assert!(app.selected_order < app.side_order_scroll + SIDEBAR_ORDERS_VISIBLE);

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
fn sidebar_orders_mixer_and_inspector_are_interactive() {
    let mut m = build_demo_song();
    m.channels = 26;
    let mut app = make_app(m);
    let (frame, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(frame.px.len(), SCREEN_W * SCREEN_H);
    app.hotspots = spots;
    // The sidebar orders list is clickable for every visible order.
    let order_spot = app
        .hotspots
        .iter()
        .find(|h| h.action == Action::OrderSelect(2) && h.x >= 640)
        .cloned()
        .expect("sidebar order hotspot");
    app.handle_mouse(
        order_spot.x + order_spot.w / 2,
        order_spot.y + order_spot.h / 2,
        true,
        false,
        None,
    );
    app.handle_mouse(
        order_spot.x + order_spot.w / 2,
        order_spot.y + order_spot.h / 2,
        false,
        false,
        None,
    );
    assert_eq!(app.selected_order, 2);

    // Wheel over the sidebar orders steps selection.
    app.handle_mouse(700, 60, false, false, Some((0.0, -1.0)));
    assert_eq!(app.selected_order, 3);
    app.handle_mouse(700, 60, false, false, Some((0.0, 1.0)));
    assert_eq!(app.selected_order, 2);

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

    // Exporting the 7-channel demo produces warnings in a message dialog.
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
    app.handle_midi_event(MidiEvent::NoteOff { note: 60 });
    assert!(!app.preview_active);

    // Out-of-range MIDI notes are ignored.
    app.handle_midi_event(MidiEvent::NoteOn {
        note: 5,
        velocity: 90,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        note: 120,
        velocity: 90,
    });
    assert!(!app.preview_active);

    // Sustain pedal holds released notes until pedal up.
    app.handle_midi_event(MidiEvent::ControlChange {
        controller: 64,
        value: 127,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        note: 60,
        velocity: 100,
    });
    app.handle_midi_event(MidiEvent::NoteOff { note: 60 });
    assert!(app.preview_active, "sustain pedal keeps the note sounding");
    app.handle_midi_event(MidiEvent::ControlChange {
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
        note: 62,
        velocity: 100,
    });
    assert_eq!(app.lock().module.patterns[0].get(0, 0, 4).note, 51); // D-4
    assert_eq!(app.cursor_row, 1);
    assert!(app.preview_active);
    app.handle_midi_event(MidiEvent::NoteOff { note: 62 });
    assert!(!app.preview_active);

    // Dialogs swallow MIDI events.
    app.dialog = Some(Dialog::Message {
        title: "test".into(),
        lines: vec!["busy".into()],
        error: false,
    });
    app.handle_midi_event(MidiEvent::NoteOn {
        note: 60,
        velocity: 100,
    });
    assert!(!app.preview_active);
}
