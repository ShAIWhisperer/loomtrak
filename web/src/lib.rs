//! Browser front end for LoomTrak.
//!
//! The tracker's own App/render/engine code runs unchanged; this crate only
//! replaces the native shell (minifb window + cpal audio + MIDI) with entry
//! points that `www/main.js` drives from a canvas, DOM input events and a
//! Web Audio callback.

use std::sync::{Arc, Mutex};

use loomtrak::engine::Engine;
use loomtrak::ui::app::{self, App};
use loomtrak::ui::crt::{CrtPreset, CrtRenderer, CrtSettings};
use loomtrak::ui::fb::{SCREEN_H, SCREEN_W};
use loomtrak::ui::skin::{Skin, SkinRemap};
use loomtrak::ui::{render, window_mouse_to_logical_curved};
use minifb::Key;
use wasm_bindgen::prelude::*;

#[wasm_bindgen]
extern "C" {
    #[wasm_bindgen(js_namespace = console, js_name = error)]
    fn console_error(s: &str);
}

/// One queued mouse button transition (button 0 = left, 2 = right).
struct ButtonEvent {
    button: u8,
    down: bool,
}

#[wasm_bindgen]
pub struct WebTracker {
    app: App,
    crt: CrtRenderer,
    skin: SkinRemap,
    pressed: Vec<Key>,
    held: Vec<Key>,
    shift: bool,
    ctrl: bool,
    /// Modifiers that were held when a key in `pressed` went down. A quick
    /// Ctrl+key tap can be released before the next frame reads `ctrl`.
    shift_latched: bool,
    ctrl_latched: bool,
    /// Pointer position in canvas CSS pixels plus the canvas CSS size.
    pointer: (f32, f32, f32, f32),
    left_down: bool,
    right_down: bool,
    buttons: Vec<ButtonEvent>,
    scroll: Option<(f32, f32)>,
    rgba: Vec<u8>,
    out_w: usize,
    out_h: usize,
    mix: Vec<f32>,
}

#[wasm_bindgen]
impl WebTracker {
    /// Create the tracker with the built-in demo song at the Web Audio rate.
    #[wasm_bindgen(constructor)]
    pub fn new(sample_rate: u32) -> WebTracker {
        std::panic::set_hook(Box::new(|info| {
            console_error(&format!("LoomTrak panic: {info}"))
        }));
        let engine = Arc::new(Mutex::new(Engine::new(app::startup_module(), sample_rate)));
        let mut app = App::new(engine, true, format!("Web Audio @ {sample_rate} Hz"), None);
        app.crt = CrtSettings::preset(CrtPreset::Arcade);
        app.set_status("Browser build: F5 play, F8 stop, F1 help");
        WebTracker {
            app,
            crt: CrtRenderer::new(),
            skin: SkinRemap::new(),
            pressed: Vec::new(),
            held: Vec::new(),
            shift: false,
            ctrl: false,
            shift_latched: false,
            ctrl_latched: false,
            pointer: (-1.0, -1.0, 1.0, 1.0),
            left_down: false,
            right_down: false,
            buttons: Vec::new(),
            scroll: None,
            rgba: Vec::new(),
            out_w: SCREEN_W,
            out_h: SCREEN_H,
            mix: Vec::new(),
        }
    }

    /// A key went down (`KeyboardEvent.code`). Returns true when LoomTrak uses
    /// the key, so the page can suppress the browser's default action.
    pub fn key_down(&mut self, code: &str, repeat: bool) -> bool {
        let Some(key) = map_key(code) else {
            return false;
        };
        match key {
            Key::LeftShift | Key::RightShift => self.shift = true,
            Key::LeftCtrl | Key::RightCtrl | Key::LeftSuper | Key::RightSuper => self.ctrl = true,
            _ => {}
        }
        if !self.held.contains(&key) {
            self.held.push(key);
        }
        // Native LoomTrak reads keys without auto-repeat; match that, but
        // let navigation keys repeat as browsers users expect.
        let repeats = matches!(
            key,
            Key::Up | Key::Down | Key::Left | Key::Right | Key::PageUp | Key::PageDown
        );
        if !repeat || repeats {
            if !is_modifier(key) {
                self.ctrl_latched |= self.ctrl;
                self.shift_latched |= self.shift;
            }
            self.pressed.push(key);
        }
        true
    }

    pub fn key_up(&mut self, code: &str) {
        let Some(key) = map_key(code) else {
            return;
        };
        self.held.retain(|&k| k != key);
        match key {
            Key::LeftShift | Key::RightShift => {
                self.shift = self
                    .held
                    .iter()
                    .any(|k| matches!(k, Key::LeftShift | Key::RightShift))
            }
            Key::LeftCtrl | Key::RightCtrl | Key::LeftSuper | Key::RightSuper => {
                self.ctrl = self.held.iter().any(|k| {
                    matches!(
                        k,
                        Key::LeftCtrl | Key::RightCtrl | Key::LeftSuper | Key::RightSuper
                    )
                })
            }
            _ => {}
        }
    }

    /// Forget held keys (window lost focus).
    pub fn release_all(&mut self) {
        self.held.clear();
        self.shift = false;
        self.ctrl = false;
        if self.left_down {
            self.buttons.push(ButtonEvent {
                button: 0,
                down: false,
            });
        }
        if self.right_down {
            self.buttons.push(ButtonEvent {
                button: 2,
                down: false,
            });
        }
    }

    /// Pointer position inside the canvas in CSS pixels, with the canvas's
    /// CSS size (the CRT curvature mapping needs both).
    pub fn pointer_move(&mut self, x: f32, y: f32, css_w: f32, css_h: f32) {
        self.pointer = (x, y, css_w.max(1.0), css_h.max(1.0));
    }

    pub fn pointer_button(&mut self, button: u8, down: bool) {
        if button == 0 || button == 2 {
            self.buttons.push(ButtonEvent { button, down });
        }
    }

    /// Mouse wheel: positive `dy` scrolls down (browser convention).
    pub fn wheel(&mut self, dx: f32, dy: f32) {
        let s = |v: f32| {
            if v > 0.0 {
                -1.0
            } else if v < 0.0 {
                1.0
            } else {
                0.0
            }
        };
        self.scroll = Some((s(dx), s(dy)));
    }

    /// Load an XM, MOD or .loomtrak file the user picked or dropped.
    pub fn load_module(&mut self, name: &str, data: &[u8]) {
        self.app.load_module_data(name, data);
    }

    /// Cycle the CRT look (same as Ctrl+G).
    pub fn cycle_crt(&mut self) {
        let next = self.app.crt.cycled();
        self.app.set_crt(next);
    }

    pub fn crt_label(&self) -> String {
        self.app.crt.label().to_string()
    }

    pub fn crt_enabled(&self) -> bool {
        self.app.crt.enabled
    }

    /// Cycle the colour skin (same as Ctrl+Shift+G).
    pub fn cycle_skin(&mut self) {
        let next = self.app.skin.next();
        self.app.set_skin(next);
    }

    /// Display name of the active skin ("Retro Amber").
    pub fn skin_label(&self) -> String {
        self.app.skin.name().to_string()
    }

    /// Stable key of the active skin ("amber"), for the page to remember.
    pub fn skin_key(&self) -> String {
        self.app.skin.key().to_string()
    }

    /// Select a skin by key or name; returns false if the name is unknown.
    pub fn set_skin(&mut self, name: &str) -> bool {
        match Skin::from_name(name) {
            Some(skin) => {
                self.app.skin = skin;
                true
            }
            None => false,
        }
    }

    pub fn is_playing(&self) -> bool {
        self.app.lock().playing
    }

    /// Advance the UI one frame and render it. `factor` is the CRT output
    /// scale the page can afford (1 = 960x540, 2 = 1920x1080).
    pub fn frame(&mut self, factor: u32) {
        let (px, py, cw, ch) = self.pointer;
        let (mx, my) = window_mouse_to_logical_curved(
            cw.round() as usize,
            ch.round() as usize,
            px,
            py,
            self.app.crt.curve_k(),
        );
        let pressed = std::mem::take(&mut self.pressed);
        let shift = self.shift || std::mem::take(&mut self.shift_latched);
        let ctrl = self.ctrl || std::mem::take(&mut self.ctrl_latched);
        self.app.handle_keys(&pressed, shift, ctrl);
        self.app.update_preview_hold(&self.held);

        // Replay button transitions in order so a quick click that went down
        // and up between two frames still registers.
        let scroll = self.scroll.take();
        let events = std::mem::take(&mut self.buttons);
        let mut scroll_once = scroll;
        if events.is_empty() {
            self.app
                .handle_mouse(mx, my, self.left_down, self.shift, scroll_once.take());
            self.app.handle_mouse_right(mx, my, self.right_down);
        }
        for ev in events {
            if ev.button == 0 {
                self.left_down = ev.down;
            } else {
                self.right_down = ev.down;
            }
            self.app
                .handle_mouse(mx, my, self.left_down, self.shift, scroll_once.take());
            self.app.handle_mouse_right(mx, my, self.right_down);
        }

        self.app.update_playback_follow();
        self.app.update_visuals();
        let factor = factor.clamp(1, 2) as usize;
        if self.app.crt.enabled {
            self.app.crt_factor = factor;
        }
        let (mut frame, spots) = {
            let eng = self.app.lock();
            render::render(&self.app, &eng)
        };
        self.app.hotspots = spots;
        // Colour skin before the CRT, as in the desktop build.
        self.skin.apply(self.app.skin, &mut frame.px);

        let (w, h, px_src): (usize, usize, &[u32]) = if self.app.crt.enabled {
            self.crt.process(&frame.px, &self.app.crt, factor);
            let (w, h) = self.crt.size();
            (w, h, self.crt.output())
        } else {
            (SCREEN_W, SCREEN_H, &frame.px)
        };
        self.out_w = w;
        self.out_h = h;
        self.rgba.resize(w * h * 4, 255);
        for (dst, &p) in self.rgba.chunks_exact_mut(4).zip(px_src.iter()) {
            dst[0] = (p >> 16) as u8;
            dst[1] = (p >> 8) as u8;
            dst[2] = p as u8;
            dst[3] = 255;
        }
        if self.app.quit {
            // There is no window to close in a browser: just stop playback.
            self.app.quit = false;
            self.app.lock().stop();
        }
    }

    pub fn width(&self) -> u32 {
        self.out_w as u32
    }

    pub fn height(&self) -> u32 {
        self.out_h as u32
    }

    /// Pointer to the RGBA pixels of the last frame (width*height*4 bytes).
    pub fn pixels_ptr(&self) -> *const u8 {
        self.rgba.as_ptr()
    }

    /// Fill one Web Audio block (separate left/right channel buffers).
    pub fn audio(&mut self, left: &mut [f32], right: &mut [f32]) {
        let n = left.len().min(right.len());
        self.mix.resize(n * 2, 0.0);
        {
            let mut eng = self.app.lock();
            eng.render(&mut self.mix);
        }
        for i in 0..n {
            left[i] = self.mix[i * 2];
            right[i] = self.mix[i * 2 + 1];
        }
    }
}

fn is_modifier(key: Key) -> bool {
    matches!(
        key,
        Key::LeftShift
            | Key::RightShift
            | Key::LeftCtrl
            | Key::RightCtrl
            | Key::LeftSuper
            | Key::RightSuper
            | Key::LeftAlt
            | Key::RightAlt
    )
}

/// Map a DOM `KeyboardEvent.code` to the minifb key LoomTrak's input code uses.
fn map_key(code: &str) -> Option<Key> {
    let letters = [
        Key::A,
        Key::B,
        Key::C,
        Key::D,
        Key::E,
        Key::F,
        Key::G,
        Key::H,
        Key::I,
        Key::J,
        Key::K,
        Key::L,
        Key::M,
        Key::N,
        Key::O,
        Key::P,
        Key::Q,
        Key::R,
        Key::S,
        Key::T,
        Key::U,
        Key::V,
        Key::W,
        Key::X,
        Key::Y,
        Key::Z,
    ];
    let digits = [
        Key::Key0,
        Key::Key1,
        Key::Key2,
        Key::Key3,
        Key::Key4,
        Key::Key5,
        Key::Key6,
        Key::Key7,
        Key::Key8,
        Key::Key9,
    ];
    let numpad = [
        Key::NumPad0,
        Key::NumPad1,
        Key::NumPad2,
        Key::NumPad3,
        Key::NumPad4,
        Key::NumPad5,
        Key::NumPad6,
        Key::NumPad7,
        Key::NumPad8,
        Key::NumPad9,
    ];
    let fkeys = [
        Key::F1,
        Key::F2,
        Key::F3,
        Key::F4,
        Key::F5,
        Key::F6,
        Key::F7,
        Key::F8,
        Key::F9,
        Key::F10,
        Key::F11,
        Key::F12,
    ];
    if let Some(c) = code.strip_prefix("Key") {
        let b = c.as_bytes();
        if b.len() == 1 && b[0].is_ascii_uppercase() {
            return Some(letters[(b[0] - b'A') as usize]);
        }
    }
    if let Some(d) = code.strip_prefix("Digit") {
        return d.parse::<usize>().ok().and_then(|i| digits.get(i).copied());
    }
    if let Some(d) = code.strip_prefix("Numpad") {
        if let Ok(i) = d.parse::<usize>() {
            return numpad.get(i).copied();
        }
    }
    if let Some(n) = code.strip_prefix('F') {
        if let Ok(i) = n.parse::<usize>() {
            return fkeys.get(i.wrapping_sub(1)).copied();
        }
    }
    Some(match code {
        "Space" => Key::Space,
        "Enter" => Key::Enter,
        "NumpadEnter" => Key::NumPadEnter,
        "Escape" => Key::Escape,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "Insert" => Key::Insert,
        "Home" => Key::Home,
        "End" => Key::End,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "ArrowUp" => Key::Up,
        "ArrowDown" => Key::Down,
        "ArrowLeft" => Key::Left,
        "ArrowRight" => Key::Right,
        "Minus" => Key::Minus,
        "Equal" => Key::Equal,
        "BracketLeft" => Key::LeftBracket,
        "BracketRight" => Key::RightBracket,
        "Semicolon" => Key::Semicolon,
        "Quote" => Key::Apostrophe,
        "Comma" => Key::Comma,
        "Period" => Key::Period,
        "Slash" => Key::Slash,
        "Backslash" => Key::Backslash,
        "Backquote" => Key::Backquote,
        "ShiftLeft" => Key::LeftShift,
        "ShiftRight" => Key::RightShift,
        "ControlLeft" => Key::LeftCtrl,
        "ControlRight" => Key::RightCtrl,
        "MetaLeft" => Key::LeftSuper,
        "MetaRight" => Key::RightSuper,
        "AltLeft" => Key::LeftAlt,
        "AltRight" => Key::RightAlt,
        "CapsLock" => Key::CapsLock,
        "Pause" => Key::Pause,
        "NumpadAdd" => Key::NumPadPlus,
        "NumpadSubtract" => Key::NumPadMinus,
        "NumpadMultiply" => Key::NumPadAsterisk,
        "NumpadDivide" => Key::NumPadSlash,
        "NumpadDecimal" => Key::NumPadDot,
        _ => return None,
    })
}
