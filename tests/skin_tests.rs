//! Colour skins: the post-render remap over real UI frames, the Ctrl+Shift+G
//! shortcut, the VIS screen picker (also through CRT curvature) and `--skin`.

use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use loomtrak::demo::build_demo_song;
use loomtrak::engine::Engine;
use loomtrak::model::Module;
use loomtrak::ui::app::*;
use loomtrak::ui::crt::{CrtPreset, CrtSettings};
use loomtrak::ui::fb::{SCREEN_H, SCREEN_W};
use loomtrak::ui::render;
use loomtrak::ui::skin::{map_color, Skin, SkinRemap};
use loomtrak::ui::window_mouse_to_logical_curved;
use minifb::Key;

fn make_app(module: Module) -> App {
    let engine = Arc::new(Mutex::new(Engine::new(module, 44100)));
    App::new(engine, false, "test".into(), None)
}

fn frame_px(app: &App) -> Vec<u32> {
    let eng = app.lock();
    render::render(app, &eng).0.px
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

/// Render every screen and the main dialogs of the demo app (with the
/// visualizer primed so scopes and the spectrum have signal) and return each
/// frame with a label.
fn all_frames() -> Vec<(String, Vec<u32>)> {
    let mut app = make_app(build_demo_song());
    {
        let mut eng = app.lock();
        eng.play_song(0, 0);
        let mut buf = vec![0.0f32; 1024];
        for _ in 0..40 {
            eng.render(&mut buf);
        }
    }
    for _ in 0..3 {
        app.update_visuals();
    }
    let mut out = Vec::new();
    for scr in [
        Screen::Pattern,
        Screen::Instrument,
        Screen::Sample,
        Screen::Orders,
        Screen::Arranger,
        Screen::Jam,
        Screen::Help,
        Screen::Tutorial,
        Screen::Visualizer,
        Screen::Beat,
        Screen::Acid,
    ] {
        app.screen = scr;
        out.push((format!("{scr:?}"), frame_px(&app)));
    }
    app.screen = Screen::Pattern;
    type Opener = fn(&mut App);
    let dialogs: [(&str, Opener); 10] = [
        ("fx assist", |a| a.open_fx_assist()),
        ("pattern tools", |a| a.open_pattern_tools()),
        ("sound lab", |a| a.open_sound_lab()),
        ("sound lab chip", |a| a.open_sound_lab_chip()),
        ("song info", |a| a.open_song_info()),
        ("audio monitor", |a| a.open_audio_monitor()),
        ("master fx", |a| a.open_master_fx()),
        ("file open", |a| a.open_file_browser(FileMode::OpenModule)),
        ("rename", |a| a.open_rename_module()),
        ("lane picker", |a| {
            a.screen = Screen::Arranger;
            a.open_lane_picker();
        }),
    ];
    for (name, open) in dialogs {
        open(&mut app);
        out.push((name.to_string(), frame_px(&app)));
        app.dialog = None;
        app.screen = Screen::Pattern;
    }
    app.dialog = Some(Dialog::Message {
        title: "Error".into(),
        lines: vec!["Something failed".into()],
        error: true,
    });
    out.push(("error message".into(), frame_px(&app)));
    app.dialog = Some(Dialog::Confirm {
        title: "Confirm".into(),
        message: "Are you sure?".into(),
        action: ConfirmAction::NewModule,
    });
    out.push(("confirm".into(), frame_px(&app)));
    app.dialog = None;
    app.open_context_help();
    out.push(("context help".into(), frame_px(&app)));
    out
}

#[test]
fn every_skin_maps_every_rendered_colour() {
    let frames = all_frames();
    let mut colors = HashSet::new();
    for (_, px) in &frames {
        colors.extend(px.iter().copied());
    }
    assert!(colors.len() > 100, "expected a rich set of UI colours");
    let mut remap = SkinRemap::new();
    for skin in Skin::ALL {
        // Every distinct colour any screen or dialog drew maps to a valid
        // colour, and the cached path agrees with the direct mapping.
        let expected: HashMap<u32, u32> = colors
            .iter()
            .map(|&c| {
                let m = map_color(skin, c);
                assert_eq!(m & 0xFF00_0000, 0, "{skin:?} produced alpha bits");
                assert_eq!(remap.map(skin, c), m, "{skin:?} cache mismatch on {c:06X}");
                (c, m)
            })
            .collect();
        for (name, px) in &frames {
            let mut skinned = px.clone();
            remap.apply(skin, &mut skinned);
            assert_eq!(skinned.len(), SCREEN_W * SCREEN_H);
            if skin == Skin::Default {
                assert_eq!(&skinned, px, "Default must be bit-identical on {name}");
                continue;
            }
            assert_ne!(&skinned, px, "{skin:?} left {name} unchanged");
            // Whole-frame check, skipping repeats of the previous pixel.
            let mut prev = None;
            for (s, d) in px.iter().zip(&skinned) {
                if prev == Some((*s, *d)) {
                    continue;
                }
                assert_eq!(*d, expected[s], "{skin:?} frame mismatch on {name}");
                prev = Some((*s, *d));
            }
        }
        // The frames' distinct colours stay a small set the cache can hold.
        assert!(remap.cached() <= colors.len());
    }
}

#[test]
fn skin_remap_is_fast_on_a_real_frame() {
    // Debug builds are slow, so this only guards against pathological cost;
    // see `skin_remap_benchmark` (release, --ignored) for the real number.
    let mut app = make_app(build_demo_song());
    app.screen = Screen::Pattern;
    let px = frame_px(&app);
    let mut remap = SkinRemap::new();
    let mut work = px.clone();
    remap.apply(Skin::Futuristic, &mut work);
    let start = std::time::Instant::now();
    for _ in 0..5 {
        let mut work = px.clone();
        remap.apply(Skin::Futuristic, &mut work);
    }
    assert!(start.elapsed().as_secs_f64() / 5.0 < 0.25);
}

#[test]
#[ignore = "benchmark: cargo test --release --test skin_tests -- --ignored --nocapture"]
fn skin_remap_benchmark() {
    let frames = all_frames();
    let mut remap = SkinRemap::new();
    for skin in [Skin::Disco, Skin::Modern, Skin::RetroAmber] {
        for (name, px) in frames
            .iter()
            .filter(|(n, _)| n == "Pattern" || n == "Visualizer")
        {
            let mut work = px.clone();
            remap.apply(skin, &mut work); // warm the cache
            let n = 200;
            let start = std::time::Instant::now();
            for _ in 0..n {
                work.copy_from_slice(px);
                remap.apply(skin, &mut work);
            }
            let per = start.elapsed().as_secs_f64() / n as f64;
            // Subtract the copy cost.
            let start = std::time::Instant::now();
            for _ in 0..n {
                work.copy_from_slice(px);
            }
            let copy = start.elapsed().as_secs_f64() / n as f64;
            // A trivial in-place pass for scale: the memory-bound floor.
            let start = std::time::Instant::now();
            for _ in 0..n {
                work.copy_from_slice(px);
                for p in work.iter_mut() {
                    *p ^= 0x0001_0101;
                }
                std::hint::black_box(&work);
            }
            let floor = start.elapsed().as_secs_f64() / n as f64;
            println!(
                "{skin:?} {name}: {:.3} ms per 960x540 frame (trivial pass {:.3} ms)",
                (per - copy) * 1000.0,
                (floor - copy) * 1000.0
            );
        }
    }
}

#[test]
fn ctrl_shift_g_cycles_skins_everywhere() {
    let mut app = make_app(build_demo_song());
    assert_eq!(app.skin, Skin::Default);
    assert!(!app.persist_prefs, "tests never write display.conf");
    app.handle_keys(&[Key::G], true, true);
    assert_eq!(app.skin, Skin::ALL[1]);
    assert_eq!(
        app.status_message()
            .map(|s| s.starts_with(&format!("Skin: {}", Skin::ALL[1].name()))),
        Some(true)
    );
    // Plain Ctrl+G still cycles the CRT and leaves the skin alone.
    app.handle_keys(&[Key::G], false, true);
    assert_eq!(app.skin, Skin::ALL[1]);
    assert_eq!(app.crt, CrtSettings::preset(CrtPreset::Clean));
    // Works over a dialog and over the F1 help overlay too.
    app.open_song_info();
    app.handle_keys(&[Key::G], true, true);
    assert_eq!(app.skin, Skin::ALL[2]);
    assert!(app.dialog.is_some(), "the dialog stays open");
    app.dialog = None;
    app.open_context_help();
    app.handle_keys(&[Key::G], true, true);
    assert_eq!(app.skin, Skin::ALL[3]);
    assert!(app.context_help.is_some());
    app.context_help = None;
    // A full lap returns to Default.
    for _ in 3..Skin::ALL.len() {
        app.handle_keys(&[Key::G], true, true);
    }
    assert_eq!(app.skin, Skin::Default);
    // Shift+G without Ctrl is not the shortcut.
    app.handle_keys(&[Key::G], true, false);
    assert_eq!(app.skin, Skin::Default);
}

#[test]
fn vis_screen_skin_picker_buttons() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::Tab(Screen::Visualizer));
    assert!(click_spot(&mut app, Action::SkinNext));
    assert_eq!(app.skin, Skin::ALL[1]);
    assert!(click_spot(&mut app, Action::SkinPrev));
    assert_eq!(app.skin, Skin::Default);
    assert!(click_spot(&mut app, Action::SkinPrev));
    assert_eq!(app.skin, *Skin::ALL.last().unwrap());
    // The Inspector names the active skin.
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    assert_eq!(
        spots
            .iter()
            .filter(|h| h.action == Action::SkinNext)
            .count(),
        2,
        "> button and the name box both advance"
    );
}

#[test]
fn skin_picker_clicks_land_through_crt_curvature() {
    let mut app = make_app(build_demo_song());
    app.execute_action(Action::Tab(Screen::Visualizer));
    app.set_crt(CrtSettings::preset(CrtPreset::Arcade));
    let k = app.crt.curve_k();
    assert!(k > 0.0);
    let (_, spots) = {
        let eng = app.lock();
        render::render(&app, &eng)
    };
    app.hotspots = spots;
    let target = app
        .hotspots
        .iter()
        .find(|h| h.action == Action::SkinPrev)
        .cloned()
        .unwrap();
    let (cx, cy) = (target.x + target.w / 2, target.y + target.h / 2);
    // Find the window pixel (1920x1080 window) whose curved mapping lands on
    // the button centre: what the user clicks on the bent picture.
    let (ww, wh) = (1920usize, 1080usize);
    let mut hit = None;
    let (fx, fy) = (cx as usize * 2, cy as usize * 2);
    'search: for wy in fy.saturating_sub(120)..(fy + 120).min(wh) {
        for wx in fx.saturating_sub(120)..(fx + 120).min(ww) {
            if window_mouse_to_logical_curved(ww, wh, wx as f32, wy as f32, k) == (cx, cy) {
                hit = Some((wx, wy));
                break 'search;
            }
        }
    }
    let (wx, wy) = hit.expect("button centre is visible on the curved screen");
    // On a curved tube the button is not drawn where the flat mapping puts it.
    assert_ne!((wx / 2) as i32, cx);
    let (mx, my) = window_mouse_to_logical_curved(ww, wh, wx as f32, wy as f32, k);
    app.handle_mouse(mx, my, true, false, None);
    app.handle_mouse(mx, my, false, false, None);
    assert_eq!(app.skin, *Skin::ALL.last().unwrap());
}

fn read_ppm(path: &PathBuf) -> (usize, usize, Vec<u8>) {
    let data = std::fs::read(path).unwrap();
    let text = String::from_utf8_lossy(&data[..20]).to_string();
    let mut parts = text.split_whitespace();
    assert_eq!(parts.next(), Some("P6"));
    let w: usize = parts.next().unwrap().parse().unwrap();
    let h: usize = parts.next().unwrap().parse().unwrap();
    let header = format!("P6\n{w} {h}\n255\n").len();
    (w, h, data[header..].to_vec())
}

#[test]
fn cli_skin_option_applies_to_screenshots() {
    let dir = std::env::temp_dir().join(format!("loomtrak_skin_cli_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let shot = |args: &[&str], name: &str| -> (usize, usize, Vec<u8>) {
        let path = dir.join(name);
        let mut v: Vec<String> = args.iter().map(|s| s.to_string()).collect();
        v.push("--screenshot".into());
        v.push(path.to_string_lossy().into_owned());
        loomtrak::ui::run_gui(v).unwrap();
        read_ppm(&path)
    };
    let plain = shot(&[], "plain.ppm");
    let explicit_default = shot(&["--skin", "default"], "default.ppm");
    assert_eq!(plain, explicit_default, "Default skin is bit-identical");
    let disco = shot(&["--skin", "Disco"], "disco.ppm");
    assert_eq!((disco.0, disco.1), (SCREEN_W, SCREEN_H));
    assert_ne!(disco.2, plain.2);
    let amber = shot(&["--skin", "retro-amber"], "amber.ppm");
    assert_ne!(amber.2, disco.2);
    let crt = shot(&["--skin", "rock", "--crt", "arcade"], "rock_crt.ppm");
    assert_eq!((crt.0, crt.1), (SCREEN_W * 2, SCREEN_H * 2));
    let err = loomtrak::ui::run_gui(vec!["--skin".into(), "plaid".into()]).unwrap_err();
    assert!(err.contains("unknown --skin value"), "{err}");
    assert!(err.contains("disco"), "error lists the skins: {err}");
    let err = loomtrak::ui::run_gui(vec!["--skin".into()]).unwrap_err();
    assert!(err.contains("--skin needs a value"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}
