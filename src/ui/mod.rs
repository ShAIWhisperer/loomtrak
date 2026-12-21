//! GUI entry point, argument parsing and the main event loop.

pub mod acid_lab;
pub mod app;
pub mod beat;
pub mod context_help;
pub mod crt;
pub mod fb;
pub mod fx_assist;
pub mod icon;
pub mod input;
pub mod layout;
pub mod pattern_tools;
pub mod prefs;
pub mod render;
pub mod skin;
pub mod sound_lab;
pub mod tutorial;
pub mod visualizer;

use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Instant;

use minifb::{Key, KeyRepeat, MouseButton, MouseMode, Scale, ScaleMode, Window, WindowOptions};

use crate::audio;
use crate::engine::Engine;
use crate::midi;
use crate::model::Module;

use app::{App, ConfirmAction, Dialog, FileMode, Screen};
use fb::{Frame, SCREEN_H, SCREEN_W};

pub fn run_gui(args: Vec<String>) -> Result<(), String> {
    let mut screenshot: Option<PathBuf> = None;
    let mut screen_override: Option<Screen> = None;
    let mut mute_audio = false;
    let mut mute_midi = false;
    let mut module_path: Option<PathBuf> = None;
    let mut dialog_override: Option<String> = None;
    let mut crt_override: Option<crt::CrtSettings> = None;
    let mut skin_override: Option<skin::Skin> = None;
    // ARM64 Linux (e.g. Raspberry Pi OS) defaults to the 960x540 window to
    // reduce software-scaling load; pass --scale 2 on a FullHD display.
    let mut initial_scale = if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        Scale::X1
    } else {
        Scale::X2
    };
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--screenshot" => {
                i += 1;
                if i >= args.len() {
                    return Err("--screenshot needs a path argument".into());
                }
                screenshot = Some(PathBuf::from(&args[i]));
            }
            "--screen" => {
                i += 1;
                if i >= args.len() {
                    return Err(
                        "--screen needs a value (pattern|instrument|sample|orders|arranger|jam|help|tutorial|vis|beat)".into(),
                    );
                }
                screen_override = Some(parse_screen(&args[i])?);
            }
            "--crt" => {
                i += 1;
                if i >= args.len() {
                    return Err("--crt needs a value (off|clean|arcade)".into());
                }
                crt_override = Some(parse_crt_preset(&args[i])?);
            }
            "--skin" => {
                i += 1;
                if i >= args.len() {
                    return Err(format!(
                        "--skin needs a value ({})",
                        skin::Skin::keys_list()
                    ));
                }
                skin_override = Some(parse_skin(&args[i])?);
            }
            "--mute-audio" => mute_audio = true,
            "--no-midi" => mute_midi = true,
            "--scale" => {
                i += 1;
                if i >= args.len() {
                    return Err("--scale needs a value (1 or 2)".into());
                }
                initial_scale = match args[i].as_str() {
                    "1" | "x1" | "X1" => Scale::X1,
                    "2" | "x2" | "X2" => Scale::X2,
                    other => {
                        return Err(format!(
                            "unknown --scale value '{other}' (use 1 or 2; the window is freely resizable)"
                        ))
                    }
                };
            }
            "--dialog" => {
                i += 1;
                if i >= args.len() {
                    return Err(
                        "--dialog needs a value (open|save|project|export|import|message|confirm|prompt|fxassist|tools|soundlab|soundlab-chip|lanepicker|info|audio|masterfx|help)"
                            .into(),
                    );
                }
                dialog_override = Some(args[i].clone());
            }
            "--help" | "-h" => {
                println!("usage: loomtrak [--screenshot FILE.ppm] [--screen NAME] [--dialog NAME] [--crt off|clean|arcade] [--skin NAME] [--mute-audio] [--no-midi] [--scale 1|2] [FILE.xm|FILE.mod|FILE.s3m|FILE.it|FILE.loomtrak]");
                return Ok(());
            }
            other if other.starts_with('-') => {
                return Err(format!("unknown option {other} (try: loomtrak --help)"));
            }
            other => {
                if module_path.is_some() {
                    return Err("multiple module files given".into());
                }
                module_path = Some(PathBuf::from(other));
            }
        }
        i += 1;
    }

    let mut startup_message: Option<String> = None;
    let module: Module = if let Some(path) = &module_path {
        match crate::load_module(path) {
            Ok(m) => m,
            Err(e) => {
                let msg = format!(
                    "Could not load {}: {e}. Loaded built-in demo instead.",
                    path.display()
                );
                eprintln!("loomtrak: {msg}");
                startup_message = Some(msg);
                app::startup_module()
            }
        }
    } else {
        app::startup_module()
    };

    let engine = Arc::new(Mutex::new(Engine::new(module, 44100)));

    let headless = screenshot.is_some();
    let (audio_label, audio_ok, _audio_out): (String, bool, Option<audio::AudioOutput>) =
        if !mute_audio && !headless {
            match audio::start_audio(Arc::clone(&engine)) {
                Ok(out) => {
                    let label = format!("{} @ {} Hz", out.device_name, out.sample_rate);
                    (label, true, Some(out))
                }
                Err(e) => {
                    eprintln!(
                        "loomtrak: audio output unavailable ({e}); running in silent clock mode"
                    );
                    (format!("silent ({e})"), false, None)
                }
            }
        } else {
            ("muted".into(), false, None)
        };

    let mut app = App::new(
        Arc::clone(&engine),
        audio_ok,
        audio_label.clone(),
        module_path.as_deref(),
    );
    if let Some(scr) = screen_override {
        app.screen = scr;
        if scr == Screen::Acid {
            app.acid_enter();
        }
    }
    if let Some(msg) = startup_message {
        app.set_status(msg);
    } else if let Some(path) = &module_path {
        let name = app.lock().module.name.clone();
        app.set_status(format!(
            "Loaded {}",
            if name.is_empty() {
                path.display().to_string()
            } else {
                name
            }
        ));
    } else {
        app.set_status("Welcome to LoomTrak - press F1 for help, F5 to play");
    }
    app.screenshot_path = screenshot.clone();
    // Screenshots stay deterministic: only an explicit --crt/--skin applies
    // there. Interactive sessions load (and save) both from display.conf.
    if headless {
        app.crt = crt_override.unwrap_or_default();
        app.skin = skin_override.unwrap_or_default();
    } else {
        let saved = prefs::load_display();
        app.crt = crt_override.unwrap_or(saved.crt);
        app.skin = skin_override.unwrap_or(saved.skin);
        app.persist_prefs = true;
    }

    if let Some(dlg) = dialog_override {
        match dlg.as_str() {
            "open" => app.open_file_browser(FileMode::OpenModule),
            "save" => app.open_file_browser(FileMode::SaveModule),
            "project" => app.open_file_browser(FileMode::SaveProject),
            "export" => app.open_file_browser(FileMode::ExportWav),
            "import" => {
                app.screen = Screen::Instrument;
                app.open_file_browser(FileMode::ImportSample);
            }
            "message" => {
                app.dialog = Some(Dialog::Message {
                    title: "Example message".into(),
                    lines: vec![
                        "This is a modal message dialog.".into(),
                        "Press Enter, Space or click OK to close it.".into(),
                    ],
                    error: false,
                });
            }
            "confirm" => {
                app.dialog = Some(Dialog::Confirm {
                    title: "Confirm action".into(),
                    message: "Discard unsaved changes and continue?".into(),
                    action: ConfirmAction::NewModule,
                });
            }
            "prompt" => app.open_rename_module(),
            "info" | "songinfo" => app.open_song_info(),
            "audio" | "audiomonitor" | "monitor" => app.open_audio_monitor(),
            "masterfx" | "master-fx" | "rack" | "mfx" => {
                if headless {
                    // Show a preset so screenshots demonstrate live modules.
                    app.lock()
                        .set_master_fx(crate::engine::master_fx::FxPreset::DubDelay.settings());
                }
                app.open_master_fx();
            }
            "tools" | "patterntools" => {
                app.screen = Screen::Pattern;
                app.open_pattern_tools();
            }
            "soundlab" | "sound-lab" | "sound" => {
                app.screen = Screen::Instrument;
                app.open_sound_lab();
            }
            "soundlab-chip" | "chip" => {
                app.screen = Screen::Instrument;
                app.open_sound_lab_chip();
            }
            "fxassist" | "fx" => {
                app.screen = Screen::Pattern;
                app.open_fx_assist();
                if let Some(Dialog::FxAssist(st)) = app.dialog.as_mut() {
                    if let Some(idx) = fx_assist::def_index("0") {
                        st.select_def(idx);
                    }
                }
            }
            "lanepicker" | "lane" => {
                app.screen = Screen::Arranger;
                app.open_lane_picker();
            }
            "help" | "contexthelp" | "context-help" => app.open_context_help(),
            other => return Err(format!("unknown --dialog value '{other}'")),
        }
    }

    if let Some(path) = screenshot {
        if app.screen == Screen::Beat {
            // Show a programmed beat with the playhead running.
            app.beat_action(beat::BeatAction::Kit(1));
            app.beat_action(beat::BeatAction::Preset(1));
            app.beat_action(beat::BeatAction::Voice(0));
            prime_visuals(&mut app);
        }
        if app.screen == Screen::Acid && !app.acid_has_instrument() {
            // Show the built-in demo line so the screenshot has a pattern,
            // knobs and a live scope to look at.
            app.acid_load_demo(false);
        }
        if matches!(app.screen, Screen::Visualizer | Screen::Acid) || app.deck_spectrum {
            // Give the analyzer something to show: render a short burst of
            // the song so scopes, spectrum and vectorscope have signal.
            prime_visuals(&mut app);
        }
        if app.crt.enabled {
            app.crt_factor = 2;
        }
        let (mut frame, _spots) = {
            let eng = app.lock();
            render::render(&app, &eng)
        };
        skin::SkinRemap::new().apply(app.skin, &mut frame.px);
        let (w, h) = if app.crt.enabled {
            let mut renderer = crt::CrtRenderer::new();
            // Two passes so phosphor persistence settles like a live frame.
            renderer.process(&frame.px, &app.crt, 2);
            let out = renderer.process(&frame.px, &app.crt, 2).to_vec();
            let (w, h) = renderer.size();
            write_ppm_buf(&path, &out, w, h)?;
            (w, h)
        } else {
            write_ppm(&path, &frame)?;
            (SCREEN_W, SCREEN_H)
        };
        println!("Wrote screenshot {} ({}x{})", path.display(), w, h);
        return Ok(());
    }

    // minifb uses the initial window name as the Wayland app_id; use the
    // desktop-file basename there and set the full title immediately after.
    let mut window = Window::new(
        "loomtrak",
        SCREEN_W,
        SCREEN_H,
        WindowOptions {
            resize: true,
            scale: initial_scale,
            scale_mode: ScaleMode::AspectRatioStretch,
            ..WindowOptions::default()
        },
    )
    .map_err(|e| format!("failed to open window: {e}"))?;
    window.set_title("LoomTrak - dual-engine retro tracker");
    apply_window_icon(&mut window);
    window.set_target_fps(60);

    // MIDI keyboard input: connect all available input ports automatically.
    let startup_status = app.status_message().map(str::to_string);
    let (midi_tx, midi_rx) = std::sync::mpsc::channel();
    let mut midi_handle = if mute_midi {
        None
    } else {
        match midi::start_midi_input(midi_tx.clone()) {
            Ok(handle) => {
                if !handle.ports.is_empty() {
                    let names = handle.ports.join(", ");
                    eprintln!("loomtrak: MIDI input: {names}");
                    let mut msg = match startup_status {
                        Some(base) => format!("{base} | MIDI: {names}"),
                        None => format!("MIDI input: {names}"),
                    };
                    if !handle.launchkey_ports.is_empty() {
                        app.launchkey_connected = true;
                        msg.push_str(" | Launchkey ready");
                        eprintln!("loomtrak: Launchkey controls mapped");
                    }
                    app.set_status(msg);
                }
                Some(handle)
            }
            Err(e) => {
                eprintln!("loomtrak: MIDI input unavailable ({e})");
                None
            }
        }
    };

    let mut last_clock = Instant::now();
    let mut clock_carry = 0.0f64;
    let mut crt_renderer = crt::CrtRenderer::new();
    let mut skin_remap = skin::SkinRemap::new();

    while window.is_open() && !app.quit {
        let keys = window.get_keys_pressed(KeyRepeat::No);
        let held = window.get_keys();
        let shift = window.is_key_down(Key::LeftShift) || window.is_key_down(Key::RightShift);
        let ctrl = window.is_key_down(Key::LeftCtrl) || window.is_key_down(Key::RightCtrl);
        let (ww, wh) = window.get_size();
        let (raw_x, raw_y) = window
            .get_unscaled_mouse_pos(MouseMode::Pass)
            .unwrap_or((-1.0, -1.0));
        // With CRT curvature on, map clicks through the same tube geometry.
        let (mx, my) = window_mouse_to_logical_curved(ww, wh, raw_x, raw_y, app.crt.curve_k());
        let down = window.get_mouse_down(MouseButton::Left);
        let right_down = window.get_mouse_down(MouseButton::Right);
        let scroll = window.get_scroll_wheel();

        app.handle_keys(&keys, shift, ctrl);
        app.poll_midi(&midi_rx);
        app.update_preview_hold(&held);
        app.handle_mouse(mx, my, down, shift, scroll);
        app.handle_mouse_right(mx, my, right_down);
        app.update_playback_follow();
        app.poll_wav_export();
        if app.midi_rescan_requested {
            app.midi_rescan_requested = false;
            if mute_midi {
                app.set_status("MIDI is disabled (--no-midi)");
            } else {
                // Close old ports first (this also sends Launchkey DAW-off),
                // then connect all currently available MIDI inputs.
                midi_handle = None;
                while midi_rx.try_recv().is_ok() {}
                app.reset_midi_after_rescan();
                match midi::start_midi_input(midi_tx.clone()) {
                    Ok(handle) => {
                        if handle.ports.is_empty() {
                            eprintln!("loomtrak: MIDI rescan: no input devices found");
                            app.set_status("MIDI rescan: no input devices found");
                        } else {
                            let names = handle.ports.join(", ");
                            eprintln!("loomtrak: MIDI input: {names}");
                            let mut msg = format!("MIDI rescan: {names}");
                            if !handle.launchkey_ports.is_empty() {
                                app.launchkey_connected = true;
                                msg.push_str(" | Launchkey ready");
                                eprintln!("loomtrak: Launchkey controls mapped");
                            }
                            app.set_status(msg);
                        }
                        midi_handle = Some(handle);
                    }
                    Err(e) => {
                        eprintln!("loomtrak: MIDI rescan failed ({e})");
                        app.set_status(format!("MIDI rescan failed: {e}"));
                    }
                }
            }
        }
        if let Some(handle) = midi_handle.as_mut() {
            if handle.has_launchkey_output() {
                for message in app.launchkey_led_updates() {
                    handle.send_launchkey(&message);
                }
            }
        }

        // If no audio device is available, advance the engine with a wall-clock
        // driven silent render so playback, VU meters and scopes still work.
        if !app.audio_ok {
            let now = Instant::now();
            let dt = (now - last_clock).as_secs_f64().min(0.1);
            last_clock = now;
            let (rate, playing) = {
                let eng = app.lock();
                (eng.mix_rate, eng.playing)
            };
            if playing {
                clock_carry += dt * rate as f64;
                let frames = clock_carry.floor() as usize;
                clock_carry -= frames as f64;
                if frames > 0 {
                    let mut buf = vec![0.0f32; frames * 2];
                    let mut eng = app.lock();
                    let started = Instant::now();
                    eng.render(&mut buf);
                    eng.note_render_time(started.elapsed(), frames);
                }
            } else {
                clock_carry = 0.0;
                // Keep the peak meter decaying when no audio callback is running.
                app.lock().idle_meter_tick();
            }
        }

        app.update_visuals();
        if app.crt.enabled {
            app.crt_factor = crt::factor_for_window(ww, wh);
        }
        let (mut frame, spots) = {
            let eng = app.lock();
            render::render(&app, &eng)
        };
        app.hotspots = spots;
        // Colour skin first, so the CRT glows in the skin's colours.
        skin_remap.apply(app.skin, &mut frame.px);

        if app.crt.enabled {
            crt_renderer.process(&frame.px, &app.crt, app.crt_factor);
            let (bw, bh) = crt_renderer.size();
            let out = crt_renderer.output();
            window
                .update_with_buffer(out, bw, bh)
                .map_err(|e| format!("failed to present frame: {e}"))?;
        } else {
            window
                .update_with_buffer(&frame.px, SCREEN_W, SCREEN_H)
                .map_err(|e| format!("failed to present frame: {e}"))?;
        }
    }
    Ok(())
}

/// Install the LoomTrak icon on the native window where the backend allows it.
///
/// minifb supports runtime icons on X11 only (`_NET_WM_ICON`). On Linux it
/// prefers its Wayland backend whenever a Wayland session is reachable, and
/// `set_icon` panics with `unimplemented!()` there; Wayland compositors take
/// the icon from the installed `loomtrak.desktop` + icon theme instead. The
/// window is created with app_id `loomtrak` for that lookup.
fn apply_window_icon(window: &mut Window) {
    #[cfg(target_os = "linux")]
    {
        if wayland_backend_reachable() {
            return;
        }
        match icon::x11_icon_buffer() {
            Ok(buffer) => match minifb::Icon::try_from(buffer.as_slice()) {
                Ok(icon) => window.set_icon(icon),
                Err(e) => eprintln!("loomtrak: warning: cannot build window icon: {e}"),
            },
            Err(e) => eprintln!("loomtrak: warning: cannot build window icon: {e}"),
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = window;
    }
}

#[cfg(target_os = "linux")]
fn wayland_backend_reachable() -> bool {
    if let Some(display) = std::env::var_os("WAYLAND_DISPLAY") {
        if !display.is_empty() {
            return true;
        }
    }
    // wayland-client's connect_to_env() defaults to `wayland-0` in
    // XDG_RUNTIME_DIR when WAYLAND_DISPLAY is unset.
    std::env::var_os("XDG_RUNTIME_DIR")
        .map(|dir| PathBuf::from(dir).join("wayland-0").exists())
        .unwrap_or(false)
}

fn parse_screen(s: &str) -> Result<Screen, String> {
    match s.to_ascii_lowercase().as_str() {
        "pattern" | "pat" | "p" => Ok(Screen::Pattern),
        "instrument" | "inst" | "ins" | "i" => Ok(Screen::Instrument),
        "sample" | "smp" | "s" => Ok(Screen::Sample),
        "orders" | "order" | "ord" | "o" => Ok(Screen::Orders),
        "arranger" | "arrange" | "matrix" | "arr" | "m" => Ok(Screen::Arranger),
        "jam" | "j" => Ok(Screen::Jam),
        "help" | "h" => Ok(Screen::Help),
        "tutorial" | "guide" | "tour" | "t" => Ok(Screen::Tutorial),
        "vis" | "visualizer" | "visualiser" | "scopes" | "v" => Ok(Screen::Visualizer),
        "beat" | "beatlab" | "beat-lab" | "drums" | "b" => Ok(Screen::Beat),
        "acid" | "acidlab" | "acid-lab" | "synth" | "a" => Ok(Screen::Acid),
        other => Err(format!(
            "unknown screen '{other}' (pattern|instrument|sample|orders|arranger|jam|help|tutorial|vis|beat|acid)"
        )),
    }
}

fn parse_crt_preset(s: &str) -> Result<crt::CrtSettings, String> {
    use crt::{CrtPreset, CrtSettings};
    match s.to_ascii_lowercase().as_str() {
        "off" | "0" | "none" => Ok(CrtSettings::preset(CrtPreset::Off)),
        "clean" | "scanlines" | "1" => Ok(CrtSettings::preset(CrtPreset::Clean)),
        "arcade" | "crt" | "on" | "2" => Ok(CrtSettings::preset(CrtPreset::Arcade)),
        other => Err(format!("unknown --crt value '{other}' (off|clean|arcade)")),
    }
}

fn parse_skin(s: &str) -> Result<skin::Skin, String> {
    skin::Skin::from_name(s)
        .ok_or_else(|| format!("unknown --skin value '{s}' ({})", skin::Skin::keys_list()))
}

/// Play the first ~0.4 s of the song offline so screenshot captures of the
/// visualizer show live-looking scopes and a settled spectrum.
fn prime_visuals(app: &mut App) {
    {
        let mut eng = app.lock();
        eng.play_song(0, 0);
        let mut buf = vec![0.0f32; 512 * 2];
        let blocks = (eng.mix_rate as usize * 2 / 5) / 512;
        for _ in 0..blocks {
            eng.render(&mut buf);
        }
    }
    // Let bars rise and peak caps settle as they would on screen.
    for _ in 0..3 {
        app.update_visuals();
    }
}

fn write_ppm(path: &PathBuf, frame: &Frame) -> Result<(), String> {
    write_ppm_buf(path, &frame.px, SCREEN_W, SCREEN_H)
}

fn write_ppm_buf(path: &PathBuf, px: &[u32], w: usize, h: usize) -> Result<(), String> {
    let mut file = std::fs::File::create(path)
        .map_err(|e| format!("cannot create {}: {e}", path.display()))?;
    write!(file, "P6\n{} {}\n255\n", w, h).map_err(|e| e.to_string())?;
    let mut buf = Vec::with_capacity(w * h * 3);
    for &p in px {
        buf.push(((p >> 16) & 0xFF) as u8);
        buf.push(((p >> 8) & 0xFF) as u8);
        buf.push((p & 0xFF) as u8);
    }
    file.write_all(&buf).map_err(|e| e.to_string())?;
    Ok(())
}

/// Map raw window pixel coordinates into the logical 960x540 canvas, matching
/// minifb's `ScaleMode::AspectRatioStretch` letterbox geometry.
pub fn window_mouse_to_logical(
    win_w: usize,
    win_h: usize,
    mouse_x: f32,
    mouse_y: f32,
) -> (i32, i32) {
    window_mouse_to_logical_curved(win_w, win_h, mouse_x, mouse_y, 0.0)
}

/// Like [`window_mouse_to_logical`], but also undoes the CRT barrel
/// curvature `k` so the pointer hits the control drawn under it.
pub fn window_mouse_to_logical_curved(
    win_w: usize,
    win_h: usize,
    mouse_x: f32,
    mouse_y: f32,
    k: f32,
) -> (i32, i32) {
    if win_w == 0 || win_h == 0 || !mouse_x.is_finite() || !mouse_y.is_finite() {
        return (-1, -1);
    }
    let scale = (win_w as f32 / SCREEN_W as f32).min(win_h as f32 / SCREEN_H as f32);
    if !scale.is_finite() || scale <= 0.0 {
        return (-1, -1);
    }
    let content_w = SCREEN_W as f32 * scale;
    let content_h = SCREEN_H as f32 * scale;
    let off_x = (win_w as f32 - content_w) / 2.0;
    let off_y = (win_h as f32 - content_h) / 2.0;
    let mut lx = (mouse_x - off_x) / scale;
    let mut ly = (mouse_y - off_y) / scale;
    if k > 0.0 {
        let u = lx / SCREEN_W as f32 * 2.0 - 1.0;
        let v = ly / SCREEN_H as f32 * 2.0 - 1.0;
        let (cu, cv) = crt::curve_point(k, u, v);
        lx = (cu + 1.0) * 0.5 * SCREEN_W as f32;
        ly = (cv + 1.0) * 0.5 * SCREEN_H as f32;
    }
    if lx >= 0.0 && ly >= 0.0 && lx < SCREEN_W as f32 && ly < SCREEN_H as f32 {
        (lx.floor() as i32, ly.floor() as i32)
    } else {
        (-1, -1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mouse_mapping_handles_default_and_letterboxed_windows() {
        // Default 2x window (1920x1080): logical coords are half of raw pixels.
        assert_eq!(window_mouse_to_logical(1920, 1080, 100.0, 60.0), (50, 30));
        assert_eq!(window_mouse_to_logical(1920, 1080, 0.0, 0.0), (0, 0));
        assert_eq!(
            window_mouse_to_logical(1920, 1080, 1919.0, 1079.0),
            (959, 539)
        );
        // Wider than 16:9 -> pillarboxed at left/right.
        assert_eq!(window_mouse_to_logical(2400, 1080, 240.0, 0.0), (0, 0));
        assert_eq!(window_mouse_to_logical(2400, 1080, 100.0, 100.0), (-1, -1));
        assert_eq!(
            window_mouse_to_logical(2400, 1080, 2159.0, 540.0),
            (959, 270)
        );
        assert_eq!(window_mouse_to_logical(2400, 1080, 2200.0, 540.0), (-1, -1));
        // Taller than 16:9 -> letterboxed at top/bottom.
        assert_eq!(window_mouse_to_logical(1920, 1200, 100.0, 59.0), (-1, -1));
        assert_eq!(window_mouse_to_logical(1920, 1200, 100.0, 60.0), (50, 0));
        assert_eq!(window_mouse_to_logical(1920, 1200, 100.0, 120.0), (50, 30));
        // 1x window.
        assert_eq!(window_mouse_to_logical(960, 540, 639.0, 539.0), (639, 539));
        // Degenerate size.
        assert_eq!(window_mouse_to_logical(0, 0, 1.0, 1.0), (-1, -1));
    }

    #[test]
    fn curved_mouse_mapping_follows_crt_geometry() {
        let k = crt::CrtSettings::preset(crt::CrtPreset::Arcade).curve_k();
        assert!(k > 0.0);
        // Screen centre and the middle of the left edge are unchanged.
        assert_eq!(
            window_mouse_to_logical_curved(1920, 1080, 960.0, 540.0, k),
            (480, 270)
        );
        assert_eq!(
            window_mouse_to_logical_curved(1920, 1080, 0.0, 540.0, k),
            (0, 270)
        );
        // The extreme window corner is bezel, not the top-left UI pixel.
        assert_eq!(
            window_mouse_to_logical_curved(1920, 1080, 1.0, 1.0, k),
            (-1, -1)
        );
        // Off-centre points are pushed outward like the picture is.
        let (x, y) = window_mouse_to_logical_curved(1920, 1080, 200.0, 150.0, k);
        let (fx, fy) = window_mouse_to_logical(1920, 1080, 200.0, 150.0);
        assert!(x < fx && y < fy, "curved ({x},{y}) vs flat ({fx},{fy})");
    }
}
