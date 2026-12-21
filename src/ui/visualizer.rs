//! VIS screen: triggered per-channel oscilloscopes, an LED spectrum analyzer
//! with peak hold, a stereo vectorscope with correlation meter, and the CRT
//! display controls. The spectrum state also feeds the deck's mini analyzer.

use crate::engine::{Engine, VisTap, VIS_LEN};
use crate::model::{note_to_string, MAX_CHANNELS, NOTE_OFF};

use super::app::{Action, App, Hotspot};
use super::crt::{CrtParam, CrtPreset, CrtSettings, LEVEL_MAX};
use super::fb::*;
use super::layout::{CONTENT_Y, MAIN_W, STATUS_Y};
use super::skin::{Skin, SWATCH_SOURCES};

/// Number of spectrum analyzer bars.
pub const SPECTRUM_BARS: usize = 40;
const FFT_N: usize = VIS_LEN;
const SPEC_LO_HZ: f32 = 30.0;
const SPEC_HI_HZ: f32 = 18_000.0;
const SPEC_FLOOR_DB: f32 = -66.0;
/// Frames a peak cap holds before it starts to fall.
const PEAK_HOLD_FRAMES: u16 = 28;

/// Per-channel trace colours (cycled), tuned to glow nicely under the CRT.
const CHANNEL_COLORS: [u32; 8] = [
    0x55FF7A, 0x55E6FF, 0xFFE15A, 0xFF6EE6, 0xFF9F45, 0x8C9CFF, 0xFF6464, 0xC8FF5A,
];

pub fn channel_color(ch: usize) -> u32 {
    CHANNEL_COLORS[ch % CHANNEL_COLORS.len()]
}

// ---- Layout (logical pixels) ----------------------------------------------
pub const VIS_SCOPES_X: i32 = 0;
pub const VIS_SCOPES_Y: i32 = CONTENT_Y;
pub const VIS_SCOPES_W: i32 = MAIN_W;
pub const VIS_SCOPES_H: i32 = 190;
pub const VIS_BOTTOM_Y: i32 = VIS_SCOPES_Y + VIS_SCOPES_H + 2;
pub const VIS_BOTTOM_H: i32 = STATUS_Y - VIS_BOTTOM_Y;
pub const VIS_SPEC_X: i32 = 0;
pub const VIS_SPEC_W: i32 = 332;
pub const VIS_VEC_X: i32 = VIS_SPEC_X + VIS_SPEC_W + 2;
pub const VIS_VEC_W: i32 = 146;
pub const VIS_CRT_X: i32 = VIS_VEC_X + VIS_VEC_W + 2;
pub const VIS_CRT_W: i32 = MAIN_W - VIS_CRT_X;

/// Analyzer state that persists between frames (FFT tables, smoothed bars,
/// peak caps). Updated once per UI frame by [`VisState::update`].
pub struct VisState {
    window: Vec<f32>,
    window_gain: f32,
    twiddle: Vec<(f32, f32)>,
    re: Vec<f32>,
    im: Vec<f32>,
    pub bars: [f32; SPECTRUM_BARS],
    pub peaks: [f32; SPECTRUM_BARS],
    peak_age: [u16; SPECTRUM_BARS],
    /// Stereo correlation (-1 = out of phase, +1 = mono), smoothed.
    pub correlation: f32,
    last_pos: usize,
}

impl Default for VisState {
    fn default() -> Self {
        Self::new()
    }
}

impl VisState {
    pub fn new() -> Self {
        let window: Vec<f32> = (0..FFT_N)
            .map(|i| {
                let x = i as f32 / (FFT_N - 1) as f32;
                0.5 - 0.5 * (std::f32::consts::TAU * x).cos()
            })
            .collect();
        let window_gain = window.iter().sum::<f32>() * 0.5;
        let twiddle = (0..FFT_N / 2)
            .map(|k| {
                let a = -std::f32::consts::TAU * k as f32 / FFT_N as f32;
                (a.cos(), a.sin())
            })
            .collect();
        VisState {
            window,
            window_gain,
            twiddle,
            re: vec![0.0; FFT_N],
            im: vec![0.0; FFT_N],
            bars: [0.0; SPECTRUM_BARS],
            peaks: [0.0; SPECTRUM_BARS],
            peak_age: [0; SPECTRUM_BARS],
            correlation: 1.0,
            last_pos: usize::MAX,
        }
    }

    /// Refresh the analyzer from the engine's stereo tap.
    pub fn update(&mut self, eng: &Engine) {
        let tap = &eng.vis;
        let fresh = tap.pos != self.last_pos;
        self.last_pos = tap.pos;
        let mut target = [0.0f32; SPECTRUM_BARS];
        if fresh {
            let mut left = vec![0.0f32; FFT_N];
            let mut right = vec![0.0f32; FFT_N];
            VisTap::latest(&tap.left, tap.pos, &mut left);
            VisTap::latest(&tap.right, tap.pos, &mut right);
            for i in 0..FFT_N {
                self.re[i] = (left[i] + right[i]) * 0.5 * self.window[i];
                self.im[i] = 0.0;
            }
            fft_in_place(&mut self.re, &mut self.im, &self.twiddle);
            spectrum_bars(
                &self.re,
                &self.im,
                self.window_gain,
                eng.mix_rate as f32,
                &mut target,
            );
            // Correlation over the most recent ~1024 samples.
            let n = FFT_N / 2;
            let (mut lr, mut ll, mut rr) = (0.0f32, 0.0f32, 0.0f32);
            for i in FFT_N - n..FFT_N {
                lr += left[i] * right[i];
                ll += left[i] * left[i];
                rr += right[i] * right[i];
            }
            let c = if ll > 1e-7 && rr > 1e-7 {
                (lr / (ll * rr).sqrt()).clamp(-1.0, 1.0)
            } else {
                1.0
            };
            self.correlation += (c - self.correlation) * 0.25;
        }
        for b in 0..SPECTRUM_BARS {
            // Instant attack, smooth fall.
            let t = target[b];
            self.bars[b] = if t > self.bars[b] {
                t
            } else {
                (self.bars[b] - 0.022).max(t)
            };
            if self.bars[b] >= self.peaks[b] {
                self.peaks[b] = self.bars[b];
                self.peak_age[b] = 0;
            } else if self.peak_age[b] < PEAK_HOLD_FRAMES {
                self.peak_age[b] += 1;
            } else {
                self.peaks[b] = (self.peaks[b] - 0.012).max(self.bars[b]);
            }
        }
    }
}

/// Iterative radix-2 Cooley-Tukey FFT (`re.len()` must be a power of two and
/// `twiddle` hold `len/2` entries of `e^{-2πik/len}`).
pub fn fft_in_place(re: &mut [f32], im: &mut [f32], twiddle: &[(f32, f32)]) {
    let n = re.len();
    debug_assert!(n.is_power_of_two() && im.len() == n && twiddle.len() == n / 2);
    let bits = n.trailing_zeros();
    for i in 0..n {
        let j = i.reverse_bits() >> (usize::BITS - bits);
        if j > i {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let half = len / 2;
        let step = n / len;
        for start in (0..n).step_by(len) {
            for k in 0..half {
                let (wr, wi) = twiddle[k * step];
                let a = start + k;
                let b = a + half;
                let tr = re[b] * wr - im[b] * wi;
                let ti = re[b] * wi + im[b] * wr;
                re[b] = re[a] - tr;
                im[b] = im[a] - ti;
                re[a] += tr;
                im[a] += ti;
            }
        }
        len <<= 1;
    }
}

/// Fold FFT magnitudes into log-spaced bars normalized to 0..=1.
fn spectrum_bars(re: &[f32], im: &[f32], gain: f32, rate: f32, out: &mut [f32; SPECTRUM_BARS]) {
    let n = re.len();
    let nyq = rate * 0.5;
    let hi = SPEC_HI_HZ.min(nyq * 0.98);
    let bin_hz = rate / n as f32;
    let ratio = (hi / SPEC_LO_HZ).ln();
    for (b, o) in out.iter_mut().enumerate() {
        let f0 = SPEC_LO_HZ * (ratio * b as f32 / SPECTRUM_BARS as f32).exp();
        let f1 = SPEC_LO_HZ * (ratio * (b + 1) as f32 / SPECTRUM_BARS as f32).exp();
        let k0 = ((f0 / bin_hz).floor() as usize).clamp(1, n / 2 - 1);
        let k1 = ((f1 / bin_hz).ceil() as usize).clamp(k0 + 1, n / 2);
        let mut mag = 0.0f32;
        for k in k0..k1 {
            mag = mag.max((re[k] * re[k] + im[k] * im[k]).sqrt());
        }
        let amp = mag / gain.max(1e-9);
        let fc = (f0 * f1).sqrt();
        // +3 dB/octave tilt around 1 kHz so typical music reads level.
        let tilt = 3.0 * (fc / 1000.0).log2();
        let db = 20.0 * amp.max(1e-9).log10() + tilt;
        *o = ((db - SPEC_FLOOR_DB) / -SPEC_FLOOR_DB).clamp(0.0, 1.0);
    }
}

fn spot(spots: &mut Vec<Hotspot>, x: i32, y: i32, w: i32, h: i32, action: Action) {
    spots.push(Hotspot { x, y, w, h, action });
}

/// Draw a full VIS screen.
pub fn draw(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    draw_channel_scopes(f, app, eng, spots);
    let sy = VIS_BOTTOM_Y;
    let sh = VIS_BOTTOM_H;
    f.panel(VIS_SPEC_X, sy, VIS_SPEC_W, sh, "SPECTRUM", YELLOW);
    draw_spectrum(
        f,
        &app.vis,
        VIS_SPEC_X + 4,
        sy + 12,
        VIS_SPEC_W - 8,
        sh - 24,
        true,
    );
    f.panel(VIS_VEC_X, sy, VIS_VEC_W, sh, "STEREO", YELLOW);
    draw_vectorscope(f, app, eng, VIS_VEC_X + 3, sy + 11, VIS_VEC_W - 6, sh - 14);
    draw_crt_panel(
        f,
        &app.crt,
        app.crt_factor,
        VIS_CRT_X,
        sy,
        VIS_CRT_W,
        sh,
        spots,
    );
    draw_skin_picker(f, app.skin, VIS_CRT_X, SKIN_PICKER_Y, VIS_CRT_W, spots);
}

/// Top of the SKIN picker, under the CRT steppers in the CRT DISPLAY panel.
pub const SKIN_PICKER_Y: i32 = VIS_BOTTOM_Y + 132;

/// Colour skin picker: `<` name `>` plus a swatch strip. The swatches are
/// drawn in the default palette's role colours, so after the skin remap
/// they show the active skin's own palette.
pub fn draw_skin_picker(
    f: &mut Frame,
    skin: Skin,
    x: i32,
    y: i32,
    w: i32,
    spots: &mut Vec<Hotspot>,
) {
    f.hline(x + 2, y, w - 4, PANEL_LINE_DIM);
    let ry = y + 4;
    f.text(x + 5, ry + 2, "SKIN", LGRAY);
    let prev_x = x + 44;
    let next_x = x + w - 4 - 12;
    f.button(prev_x, ry, 12, 12, "<", LGRAY, 0x000028, false);
    spot(spots, prev_x, ry, 12, 12, Action::SkinPrev);
    f.button(next_x, ry, 12, 12, ">", LGRAY, 0x000028, false);
    spot(spots, next_x, ry, 12, 12, Action::SkinNext);
    let name_x = prev_x + 14;
    let name_w = next_x - 2 - name_x;
    f.fill(name_x, ry, name_w, 12, 0x050A18);
    let name = skin.name().to_ascii_uppercase();
    let max = (name_w / 8).max(0) as usize;
    let label = take_chars(&name, max);
    f.text_center(name_x + name_w / 2, ry + 2, &label, YELLOW);
    spot(spots, name_x, ry, name_w, 12, Action::SkinNext);
    // Swatch strip.
    let sy = ry + 16;
    let n = SWATCH_SOURCES.len() as i32;
    let sw = (w - 10) / n;
    let sx0 = x + 5 + (w - 10 - sw * n) / 2;
    for (i, &c) in SWATCH_SOURCES.iter().enumerate() {
        let sx = sx0 + i as i32 * sw;
        f.fill(sx + 1, sy, sw - 2, 10, c);
        f.rect(sx + 1, sy, sw - 2, 10, PANEL_LINE_DIM);
    }
    f.text(x + 5, sy + 15, "Ctrl+Shift+G cycles", DGRAY);
}

/// Grid shape for `n` channel scopes.
pub fn scope_grid(n: usize) -> (usize, usize) {
    let cols = match n {
        0..=4 => n.max(1),
        5..=8 => 4,
        _ => 8,
    };
    (cols, n.max(1).div_ceil(cols))
}

fn draw_channel_scopes(f: &mut Frame, app: &App, eng: &Engine, spots: &mut Vec<Hotspot>) {
    let n = eng.module.channels.clamp(1, MAX_CHANNELS);
    let title = format!("CHANNEL SCOPES  {n} CH");
    f.panel(
        VIS_SCOPES_X,
        VIS_SCOPES_Y,
        VIS_SCOPES_W,
        VIS_SCOPES_H,
        &title,
        YELLOW,
    );
    f.text(
        VIS_SCOPES_X + VIS_SCOPES_W - 4 - 21 * 8,
        VIS_SCOPES_Y,
        "click = mute/unmute",
        DGRAY,
    );
    let (cols, rows) = scope_grid(n);
    let gx = VIS_SCOPES_X + 3;
    let gy = VIS_SCOPES_Y + 10;
    let gw = VIS_SCOPES_W - 6;
    let gh = VIS_SCOPES_H - 13;
    let cw = gw / cols as i32;
    let ch = gh / rows as i32;
    let mut buf = vec![0.0f32; VIS_LEN];
    for i in 0..n {
        let x = gx + (i % cols) as i32 * cw;
        let y = gy + (i / cols) as i32 * ch;
        let (w, h) = (cw - 2, ch - 2);
        let muted = eng.is_muted_by_user(i);
        let active = eng.playing && eng.channel_is_active(i) && !muted;
        let color = channel_color(i);
        let focused = i == app.cursor_channel;
        f.fill(x, y, w, h, SCOPE_BG);
        f.rect(x, y, w, h, if focused { 0x3A5A9A } else { 0x14203A });
        f.hline(x + 1, y + h / 2, w - 2, 0x0F1A2E);
        for k in 1..4 {
            f.vline(x + k * w / 4, y + 1, h - 2, 0x0B1424);
        }
        if eng.playing && !muted {
            VisTap::latest(eng.vis.channel(i), eng.vis.pos, &mut buf);
            draw_trace(f, &buf, x + 1, y + 1, w - 2, h - 2, color);
        } else {
            f.hline(
                x + 2,
                y + h / 2,
                w - 4,
                if muted {
                    0x5A1A1A
                } else {
                    mix(color, BLACK, 0.7)
                },
            );
        }
        // Header: number, note and state.
        let num_col = if muted {
            LRED
        } else if eng.solo.get(i).copied().unwrap_or(false) {
            YELLOW
        } else {
            color
        };
        f.text_bg(
            x + 2,
            y + 1,
            &format!("{:02}", i + 1),
            num_col,
            Some(SCOPE_BG),
        );
        if muted {
            f.text_bg(x + 22, y + 1, "MUTE", LRED, Some(SCOPE_BG));
        } else if active {
            let note = eng.channel_note(i);
            if note > 0 && note < NOTE_OFF && w > 60 {
                f.text_bg(x + 22, y + 1, &note_to_string(note), LGRAY, Some(SCOPE_BG));
            }
        }
        spot(spots, x, y, w, h, Action::ChannelMute(i));
    }
}

/// Draw a zero-crossing-triggered waveform from a ring snapshot (oldest first).
fn draw_trace(f: &mut Frame, buf: &[f32], x: i32, y: i32, w: i32, h: i32, color: u32) {
    if w < 4 || h < 4 {
        return;
    }
    // Show ~2 samples per pixel (about 7 ms over a 170 px scope at 44.1 kHz).
    let span = ((w as usize) * 2).min(buf.len() / 2);
    let search = (buf.len() - span).min(1024);
    let end_limit = buf.len() - span;
    // Latest rising zero crossing that still leaves a full window after it.
    let mut start = end_limit;
    for t in (end_limit.saturating_sub(search).max(1)..=end_limit).rev() {
        if buf[t - 1] <= 0.0 && buf[t] > 0.0 {
            start = t;
            break;
        }
    }
    let view = &buf[start..start + span];
    let peak = view.iter().fold(0.0f32, |m, v| m.max(v.abs()));
    if peak < 1e-4 {
        f.hline(x + 1, y + h / 2, w - 2, mix(color, BLACK, 0.55));
        return;
    }
    // Gentle auto-gain so quiet channels stay readable.
    let gain = (0.9 / peak).clamp(1.0, 4.0);
    let half = (h as f32 / 2.0) - 1.5;
    let cy = y + h / 2;
    let halo = mix(color, BLACK, 0.72);
    let mut prev: Option<(i32, i32)> = None;
    for px in 0..w {
        let idx = (px as usize * span) / w as usize;
        let v = (view[idx.min(span - 1)] * gain).clamp(-1.0, 1.0);
        let py = cy - (v * half).round() as i32;
        let p = (x + px, py);
        if let Some((ox, oy)) = prev {
            f.line(ox, oy + 1, p.0, p.1 + 1, halo);
            f.line(ox, oy - 1, p.0, p.1 - 1, halo);
        }
        prev = Some(p);
    }
    let mut prev: Option<(i32, i32)> = None;
    for px in 0..w {
        let idx = (px as usize * span) / w as usize;
        let v = (view[idx.min(span - 1)] * gain).clamp(-1.0, 1.0);
        let py = cy - (v * half).round() as i32;
        if let Some((ox, oy)) = prev {
            f.line(ox, oy, x + px, py, color);
        }
        prev = Some((x + px, py));
    }
}

/// LED-segment spectrum analyzer with peak caps. `labels` adds a Hz axis.
pub fn draw_spectrum(f: &mut Frame, vis: &VisState, x: i32, y: i32, w: i32, h: i32, labels: bool) {
    let axis_h = if labels { 10 } else { 0 };
    let bh = h - axis_h;
    f.fill(x, y, w, h, SCOPE_BG);
    if bh < 6 {
        return;
    }
    let n = SPECTRUM_BARS as i32;
    let slot = (w / n).max(2);
    let bar_w = (slot - if slot >= 4 { 2 } else { 1 }).max(1);
    let x0 = x + (w - slot * n) / 2;
    let seg = if bh >= 60 { 3 } else { 2 };
    let pitch = seg + 1;
    let segs = (bh / pitch).max(1);
    for b in 0..SPECTRUM_BARS {
        let bx = x0 + b as i32 * slot;
        let lit = (vis.bars[b] * segs as f32).round() as i32;
        for s in 0..segs {
            let frac = s as f32 / segs as f32;
            let on = s < lit;
            let c = led_color(frac, on);
            let sy = y + bh - (s + 1) * pitch;
            f.fill(bx, sy, bar_w, seg, c);
        }
        if vis.peaks[b] > 0.02 {
            let ps = ((vis.peaks[b] * segs as f32).round() as i32).clamp(1, segs);
            let py = y + bh - ps * pitch;
            f.fill(bx, py, bar_w, seg.min(2), WHITE);
        }
    }
    if labels {
        let ly = y + bh + 2;
        let ratio = (SPEC_HI_HZ / SPEC_LO_HZ).ln();
        for (hz, txt) in [
            (50.0f32, "50"),
            (100.0, "100"),
            (250.0, "250"),
            (500.0, "500"),
            (1000.0, "1K"),
            (2500.0, "2K5"),
            (5000.0, "5K"),
            (10000.0, "10K"),
        ] {
            let pos = (hz / SPEC_LO_HZ).ln() / ratio;
            let cx = x0 + (pos * (slot * n) as f32) as i32;
            f.vline(cx, ly - 1, 2, DGRAY);
            let tw = txt.len() as i32 * 8;
            let tx = (cx - tw / 2).clamp(x, x + w - tw);
            f.text(tx, ly + 1, txt, DGRAY);
        }
    }
}

fn led_color(frac: f32, on: bool) -> u32 {
    let base = if frac > 0.86 {
        0xFF4040
    } else if frac > 0.66 {
        0xFFD040
    } else {
        0x40F070
    };
    if on {
        base
    } else {
        mix(base, BLACK, 0.88)
    }
}

fn draw_vectorscope(f: &mut Frame, app: &App, eng: &Engine, x: i32, y: i32, w: i32, h: i32) {
    let meter_h = 18;
    let sh = h - meter_h;
    f.fill(x, y, w, h, SCOPE_BG);
    let size = w.min(sh);
    let cx = x + w / 2;
    let cy = y + sh / 2;
    let r = size / 2 - 3;
    // Guides: L / R diagonals and mid axis.
    for t in -r..=r {
        f.pixel(cx + t, cy - t, 0x14203A);
        f.pixel(cx + t, cy + t, 0x14203A);
    }
    f.vline(cx, cy - r, 2 * r + 1, 0x101A30);
    f.text(cx - r, cy - r, "L", DGRAY);
    f.text(cx + r - 7, cy - r, "R", DGRAY);
    f.text(cx - 3, y + 1, "M", DGRAY);
    if eng.playing || eng.vis.pos != 0 {
        let n = 1024;
        let mut left = vec![0.0f32; n];
        let mut right = vec![0.0f32; n];
        VisTap::latest(&eng.vis.left, eng.vis.pos, &mut left);
        VisTap::latest(&eng.vis.right, eng.vis.pos, &mut right);
        let rf = r as f32;
        for i in 0..n {
            // Mid/side rotation: mono content draws a vertical line.
            let side = (right[i] - left[i]) * std::f32::consts::FRAC_1_SQRT_2;
            let mid = (left[i] + right[i]) * std::f32::consts::FRAC_1_SQRT_2;
            let px = cx + (side.clamp(-1.0, 1.0) * rf) as i32;
            let py = cy - (mid.clamp(-1.0, 1.0) * rf) as i32;
            let age = i as f32 / n as f32;
            f.blend_pixel(px, py, 0x7CFFB0, 0.25 + 0.6 * age);
        }
    }
    // Correlation meter: -1 (left, red) .. +1 (right, green).
    let my = y + sh + 2;
    let mx = x + 4;
    let mw = w - 8;
    f.text(mx, my, "-1", DGRAY);
    f.text(mx + mw - 16, my, "+1", DGRAY);
    f.text(mx + mw / 2 - 12, my, "COR", DGRAY);
    let by = my + 10;
    f.fill(mx, by, mw, 4, 0x0A1020);
    f.vline(mx + mw / 2, by - 1, 6, DGRAY);
    let c = app.vis.correlation.clamp(-1.0, 1.0);
    let pos = mx + ((c + 1.0) * 0.5 * (mw - 1) as f32) as i32;
    let col = if c < 0.0 {
        LRED
    } else if c < 0.3 {
        YELLOW
    } else {
        LGREEN
    };
    f.fill(pos - 1, by - 1, 3, 6, col);
}

/// CRT display controls: presets and per-parameter steppers.
#[allow(clippy::too_many_arguments)]
pub fn draw_crt_panel(
    f: &mut Frame,
    crt: &CrtSettings,
    factor: usize,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    spots: &mut Vec<Hotspot>,
) {
    f.panel(x, y, w, h, "CRT DISPLAY", YELLOW);
    f.text(x + w - 4 - 6 * 8, y, "Ctrl+G", DGRAY);
    let presets = [
        (CrtPreset::Off, "OFF"),
        (CrtPreset::Clean, "CLEAN"),
        (CrtPreset::Arcade, "ARCADE"),
    ];
    let current = crt.matching_preset();
    let bw = (w - 8 - 4) / 3;
    let by = y + 12;
    for (k, (p, label)) in presets.into_iter().enumerate() {
        let bx = x + 4 + k as i32 * (bw + 2);
        f.button(bx, by, bw, 13, label, LGRAY, 0x000028, current == Some(p));
        spot(spots, bx, by, bw, 13, Action::CrtPreset(p));
    }
    let mut ry = by + 18;
    let row_h = 15;
    let bar_x = x + 4 + 6 * 8 + 14;
    let bar_w = w - (bar_x - x) - 4 - 14 - 22;
    for p in CrtParam::ALL {
        let v = crt.get(p);
        let fg = if crt.enabled { LGRAY } else { DGRAY };
        f.text(x + 5, ry + 2, p.label(), fg);
        let minus_x = bar_x - 14;
        f.button(minus_x, ry, 12, 12, "-", LGRAY, 0x000028, false);
        spot(spots, minus_x, ry, 12, 12, Action::CrtAdjust(p, -1));
        // Segmented level bar; clicking sets the level directly.
        f.fill(bar_x, ry + 1, bar_w, 10, 0x050A18);
        let segs = LEVEL_MAX as i32;
        let sw = bar_w / segs;
        for s in 0..segs {
            let on = s < v as i32;
            let c = if on {
                if crt.enabled {
                    mix(0x40D0FF, 0xFF60E0, s as f32 / segs as f32)
                } else {
                    0x3A4458
                }
            } else {
                0x101830
            };
            f.fill(bar_x + s * sw + 1, ry + 3, sw - 2, 6, c);
            spot(
                spots,
                bar_x + s * sw,
                ry,
                sw,
                12,
                Action::CrtSet(p, (s + 1) as u8),
            );
        }
        let plus_x = bar_x + bar_w + 2;
        f.button(plus_x, ry, 12, 12, "+", LGRAY, 0x000028, false);
        spot(spots, plus_x, ry, 12, 12, Action::CrtAdjust(p, 1));
        f.text(
            plus_x + 15,
            ry + 2,
            &format!("{v:2}"),
            if crt.enabled { YELLOW } else { DGRAY },
        );
        ry += row_h;
    }
    let state = if crt.enabled {
        format!(
            "{} {}",
            crt.label(),
            if factor >= 2 { "1920x1080" } else { "960x540" }
        )
    } else {
        "flat VGA output".to_string()
    };
    f.text(
        x + 5,
        ry + 2,
        &take_chars(&state, ((w - 10) / 8) as usize),
        LCYAN,
    );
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fft_finds_a_pure_tone() {
        let mut vis = VisState::new();
        let rate = 44100.0f32;
        let hz = 1000.0f32;
        for i in 0..FFT_N {
            let s = (std::f32::consts::TAU * hz * i as f32 / rate).sin();
            vis.re[i] = s * vis.window[i];
            vis.im[i] = 0.0;
        }
        let mut re = vis.re.clone();
        let mut im = vis.im.clone();
        fft_in_place(&mut re, &mut im, &vis.twiddle);
        let bin = (hz / (rate / FFT_N as f32)).round() as usize;
        let mag = |k: usize| (re[k] * re[k] + im[k] * im[k]).sqrt();
        let peak_bin = (1..FFT_N / 2)
            .max_by(|&a, &b| mag(a).total_cmp(&mag(b)))
            .unwrap();
        assert!(
            peak_bin.abs_diff(bin) <= 1,
            "peak at {peak_bin}, expected {bin}"
        );
        // Full-scale sine normalizes to ~0 dB.
        let amp = mag(peak_bin) / vis.window_gain;
        assert!((0.8..1.1).contains(&amp), "amplitude {amp}");
        let mut bars = [0.0; SPECTRUM_BARS];
        spectrum_bars(&re, &im, vis.window_gain, rate, &mut bars);
        let loudest = (0..SPECTRUM_BARS)
            .max_by(|&a, &b| bars[a].total_cmp(&bars[b]))
            .unwrap();
        let ratio = (SPEC_HI_HZ / SPEC_LO_HZ).ln();
        let expect = ((hz / SPEC_LO_HZ).ln() / ratio * SPECTRUM_BARS as f32) as usize;
        assert!(loudest.abs_diff(expect) <= 1, "bar {loudest} vs {expect}");
        assert!(bars[0] < 0.3, "low bars stay quiet");
    }

    #[test]
    fn scope_grid_shapes() {
        assert_eq!(scope_grid(1), (1, 1));
        assert_eq!(scope_grid(4), (4, 1));
        assert_eq!(scope_grid(8), (4, 2));
        assert_eq!(scope_grid(12), (8, 2));
        assert_eq!(scope_grid(32), (8, 4));
    }
}
