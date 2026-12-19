//! Software framebuffer, VGA-style palette and 8x8 bitmap text rendering.

use font8x8::{UnicodeFonts, BASIC_FONTS, BLOCK_FONTS, BOX_FONTS};

pub const SCREEN_W: usize = 960;
pub const SCREEN_H: usize = 540;

/// Classic VGA 16-colour palette used by FastTracker II's interface.
pub const PALETTE: [u32; 16] = [
    0x000000, // 0 black
    0x0000AA, // 1 blue
    0x00AA00, // 2 green
    0x00AAAA, // 3 cyan
    0xAA0000, // 4 red
    0xAA00AA, // 5 magenta
    0xAA5500, // 6 brown
    0xAAAAAA, // 7 light gray
    0x555555, // 8 dark gray
    0x5555FF, // 9 light blue
    0x55FF55, // 10 light green
    0x55FFFF, // 11 light cyan
    0xFF5555, // 12 light red
    0xFF55FF, // 13 light magenta
    0xFFFF55, // 14 yellow
    0xFFFFFF, // 15 white
];

pub const BLACK: u32 = PALETTE[0];
pub const BLUE: u32 = PALETTE[1];
pub const GREEN: u32 = PALETTE[2];
pub const CYAN: u32 = PALETTE[3];
pub const RED: u32 = PALETTE[4];
pub const MAGENTA: u32 = PALETTE[5];
pub const BROWN: u32 = PALETTE[6];
pub const LGRAY: u32 = PALETTE[7];
pub const DGRAY: u32 = PALETTE[8];
pub const LBLUE: u32 = PALETTE[9];
pub const LGREEN: u32 = PALETTE[10];
pub const LCYAN: u32 = PALETTE[11];
pub const LRED: u32 = PALETTE[12];
pub const LMAGENTA: u32 = PALETTE[13];
pub const YELLOW: u32 = PALETTE[14];
pub const WHITE: u32 = PALETTE[15];

// Extended shades for selection, scope grids and panels.
pub const PANEL_BG: u32 = 0x000018;
pub const PANEL_BG2: u32 = 0x000828;
pub const PANEL_HEAD: u32 = 0x0000AA;
pub const PANEL_LINE: u32 = 0x0000AA;
pub const PANEL_LINE_DIM: u32 = 0x202060;
pub const CURSOR_BG: u32 = 0x0044AA;
pub const CURSOR_BG2: u32 = 0x003388;
pub const PLAY_BG: u32 = 0x770000;
pub const PLAY_BG2: u32 = 0x550000;
/// Soft translucent-looking tint for the whole pattern play row.
pub const PLAY_ROW_BG: u32 = 0x351414;
pub const SELECT_BG: u32 = 0x0000AA;
pub const DIM_BG: u32 = 0x111122;
pub const GRID: u32 = 0x333344;
pub const ROW_BEAT: u32 = 0x888888;
pub const ROW_NORMAL: u32 = 0x666666;
pub const SCOPE_BG: u32 = 0x000010;

pub struct Frame {
    pub px: Vec<u32>,
    /// Active clip rectangle as `(x0, y0, x1, y1)` with exclusive maxima.
    clip: (i32, i32, i32, i32),
}

impl Frame {
    pub fn new() -> Self {
        Frame {
            px: vec![BLACK; SCREEN_W * SCREEN_H],
            clip: (0, 0, SCREEN_W as i32, SCREEN_H as i32),
        }
    }

    pub fn clear(&mut self, c: u32) {
        self.px.fill(c);
    }

    /// Restrict subsequent drawing to a rectangle (intersected with the screen).
    pub fn set_clip(&mut self, x: i32, y: i32, w: i32, h: i32) {
        let x0 = x.max(0).min(SCREEN_W as i32);
        let y0 = y.max(0).min(SCREEN_H as i32);
        let x1 = (x + w).max(0).min(SCREEN_W as i32);
        let y1 = (y + h).max(0).min(SCREEN_H as i32);
        self.clip = (x0, y0, x1, y1);
    }

    pub fn reset_clip(&mut self) {
        self.clip = (0, 0, SCREEN_W as i32, SCREEN_H as i32);
    }

    #[inline]
    pub fn pixel(&mut self, x: i32, y: i32, c: u32) {
        if x >= self.clip.0 && y >= self.clip.1 && x < self.clip.2 && y < self.clip.3 {
            self.px[y as usize * SCREEN_W + x as usize] = c;
        }
    }

    pub fn blend_pixel(&mut self, x: i32, y: i32, c: u32, alpha: f32) {
        if x < self.clip.0 || y < self.clip.1 || x >= self.clip.2 || y >= self.clip.3 {
            return;
        }
        let idx = y as usize * SCREEN_W + x as usize;
        let bg = self.px[idx];
        let a = alpha.clamp(0.0, 1.0);
        let r = (((c >> 16) & 0xFF) as f32 * a + ((bg >> 16) & 0xFF) as f32 * (1.0 - a)) as u32;
        let g = (((c >> 8) & 0xFF) as f32 * a + ((bg >> 8) & 0xFF) as f32 * (1.0 - a)) as u32;
        let b = ((c & 0xFF) as f32 * a + (bg & 0xFF) as f32 * (1.0 - a)) as u32;
        self.px[idx] = (r << 16) | (g << 8) | b;
    }

    pub fn fill(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        let x0 = x.max(self.clip.0).min(self.clip.2);
        let y0 = y.max(self.clip.1).min(self.clip.3);
        let x1 = (x + w).max(self.clip.0).min(self.clip.2);
        let y1 = (y + h).max(self.clip.1).min(self.clip.3);
        if x1 <= x0 || y1 <= y0 {
            return;
        }
        for yy in y0..y1 {
            let start = yy as usize * SCREEN_W + x0 as usize;
            let end = yy as usize * SCREEN_W + x1 as usize;
            self.px[start..end].fill(c);
        }
    }

    pub fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, c: u32) {
        if w <= 0 || h <= 0 {
            return;
        }
        self.fill(x, y, w, 1, c);
        self.fill(x, y + h - 1, w, 1, c);
        self.fill(x, y, 1, h, c);
        self.fill(x + w - 1, y, 1, h, c);
    }

    pub fn hline(&mut self, x: i32, y: i32, w: i32, c: u32) {
        self.fill(x, y, w, 1, c);
    }

    pub fn vline(&mut self, x: i32, y: i32, h: i32, c: u32) {
        self.fill(x, y, 1, h, c);
    }

    pub fn line(&mut self, x0: i32, y0: i32, x1: i32, y1: i32, c: u32) {
        let mut x0 = x0;
        let mut y0 = y0;
        let dx = (x1 - x0).abs();
        let sx = if x0 < x1 { 1 } else { -1 };
        let dy = -(y1 - y0).abs();
        let sy = if y0 < y1 { 1 } else { -1 };
        let mut err = dx + dy;
        loop {
            self.pixel(x0, y0, c);
            if x0 == x1 && y0 == y1 {
                break;
            }
            let e2 = 2 * err;
            if e2 >= dy {
                err += dy;
                x0 += sx;
            }
            if e2 <= dx {
                err += dx;
                y0 += sy;
            }
        }
    }

    fn lookup_glyph(ch: char) -> [u8; 8] {
        if let Some(g) = BASIC_FONTS.get(ch) {
            return g;
        }
        if let Some(g) = BOX_FONTS.get(ch) {
            return g;
        }
        if let Some(g) = BLOCK_FONTS.get(ch) {
            return g;
        }
        if let Some(g) = BASIC_FONTS.get('?') {
            return g;
        }
        [0; 8]
    }

    /// Draw one 8x8 glyph with optional 1x/2x vertical scaling.
    pub fn glyph(&mut self, x: i32, y: i32, ch: char, fg: u32, bg: Option<u32>, scale_y: i32) {
        let g = Self::lookup_glyph(ch);
        let sy = scale_y.max(1);
        if let Some(bg) = bg {
            self.fill(x, y, 8, 8 * sy, bg);
        }
        for (row, bits) in g.iter().enumerate() {
            if *bits == 0 {
                continue;
            }
            for col in 0..8 {
                if (bits >> col) & 1 != 0 {
                    for k in 0..sy {
                        self.pixel(x + col as i32, y + (row as i32) * sy + k, fg);
                    }
                }
            }
        }
    }

    /// Draw text with 8px advance. Returns the x coordinate after the string.
    pub fn text(&mut self, x: i32, y: i32, s: &str, fg: u32) -> i32 {
        self.text_bg(x, y, s, fg, None)
    }

    pub fn text_bg(&mut self, x: i32, y: i32, s: &str, fg: u32, bg: Option<u32>) -> i32 {
        let mut cx = x;
        for ch in s.chars() {
            if cx >= SCREEN_W as i32 {
                break;
            }
            if cx + 8 > 0 {
                self.glyph(cx, y, ch, fg, bg, 1);
            }
            cx += 8;
        }
        cx
    }

    /// Text clipped to at most `max_chars` characters (no ellipsis).
    pub fn text_lim(&mut self, x: i32, y: i32, s: &str, fg: u32, max_chars: usize) -> i32 {
        self.text(x, y, &take_chars(s, max_chars), fg)
    }

    pub fn text_lim_bg(
        &mut self,
        x: i32,
        y: i32,
        s: &str,
        fg: u32,
        bg: u32,
        max_chars: usize,
    ) -> i32 {
        self.text_bg(x, y, &take_chars(s, max_chars), fg, Some(bg))
    }

    /// Draw text scaled vertically (1 or 2) with 8px advance.
    pub fn text_scaled(&mut self, x: i32, y: i32, s: &str, fg: u32, scale_y: i32) -> i32 {
        let mut cx = x;
        for ch in s.chars() {
            self.glyph(cx, y, ch, fg, None, scale_y);
            cx += 8;
        }
        cx
    }

    pub fn text_center(&mut self, cx: i32, y: i32, s: &str, fg: u32) {
        let w = s.chars().count() as i32 * 8;
        self.text(cx - w / 2, y, s, fg);
    }

    pub fn text_center_bg(&mut self, cx: i32, y: i32, s: &str, fg: u32, bg: u32) {
        let w = s.chars().count() as i32 * 8;
        self.text_bg(cx - w / 2, y, s, fg, Some(bg));
    }

    /// Draw a classic FT2-ish beveled button. `active` draws a pressed/highlight look.
    pub fn button(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        label: &str,
        fg: u32,
        bg: u32,
        active: bool,
    ) {
        let fill = if active { CURSOR_BG } else { bg };
        self.fill(x, y, w, h, fill);
        let hi = if active { WHITE } else { LBLUE };
        let lo = if active { LBLUE } else { BLUE };
        self.hline(x, y, w, hi);
        self.vline(x, y, h, hi);
        self.hline(x, y + h - 1, w, lo);
        self.vline(x + w - 1, y, h, lo);
        let tw = label.chars().count() as i32 * 8;
        let ty = y + (h - 8) / 2;
        if tw <= w - 4 {
            self.text(
                x + (w - tw) / 2,
                ty,
                label,
                if active { YELLOW } else { fg },
            );
        } else {
            let n = ((w - 4) / 8).max(0) as usize;
            self.text_lim(x + 2, ty, label, if active { YELLOW } else { fg }, n);
        }
    }

    /// Draw a panel frame with an optional title tab on the top border.
    pub fn panel(&mut self, x: i32, y: i32, w: i32, h: i32, title: &str, head_fg: u32) {
        self.fill(x, y, w, h, PANEL_BG);
        self.rect(x, y, w, h, PANEL_LINE);
        if !title.is_empty() {
            let tw = title.chars().count() as i32 * 8 + 8;
            self.fill(x + 1, y, tw.min(w - 2), 8, PANEL_HEAD);
            self.text(x + 4, y, title, head_fg);
        }
    }

    /// Draw a horizontal scrollbar track with a thumb.
    pub fn scrollbar_h(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        total: usize,
        visible: usize,
        offset: usize,
    ) {
        self.fill(x, y, w, h, DIM_BG);
        self.rect(x, y, w, h, PANEL_LINE_DIM);
        if total <= visible || total == 0 {
            return;
        }
        let track = (w - 2).max(1) as f32;
        let thumb_w = ((visible as f32 / total as f32) * track).max(8.0) as i32;
        let max_off = total.saturating_sub(visible) as f32;
        let pos =
            (offset.min(total.saturating_sub(visible)) as f32 / max_off) * (track - thumb_w as f32);
        self.fill(x + 1 + pos as i32, y + 1, thumb_w, h - 2, LBLUE);
    }

    /// Draw a vertical scrollbar.
    pub fn scrollbar_v(
        &mut self,
        x: i32,
        y: i32,
        w: i32,
        h: i32,
        total: usize,
        visible: usize,
        offset: usize,
    ) {
        self.fill(x, y, w, h, DIM_BG);
        self.rect(x, y, w, h, PANEL_LINE_DIM);
        if total <= visible || total == 0 {
            return;
        }
        let track = (h - 2).max(1) as f32;
        let thumb_h = ((visible as f32 / total as f32) * track).max(8.0) as i32;
        let max_off = total.saturating_sub(visible) as f32;
        let pos =
            (offset.min(total.saturating_sub(visible)) as f32 / max_off) * (track - thumb_h as f32);
        self.fill(x + 1, y + 1 + pos as i32, w - 2, thumb_h, LBLUE);
    }

    /// Checkerboard-free vertical VU bar with 1px segments.
    pub fn vu_bar(&mut self, x: i32, y: i32, x1: i32, level: f32, horizontal: bool) {
        if horizontal {
            let w = (x1 - x).max(0);
            let filled = ((level.clamp(0.0, 1.0)) * w as f32).round() as i32;
            self.fill(x, y, w, 5, BLACK);
            for i in 0..filled {
                let c = if i * 4 >= w * 3 {
                    LRED
                } else if i * 2 >= w {
                    YELLOW
                } else {
                    LGREEN
                };
                self.fill(x + i, y, 1, 5, c);
            }
        } else {
            let h = (y - x1).max(0);
            let filled = ((level.clamp(0.0, 1.0)) * h as f32).round() as i32;
            for i in 0..h {
                let c = if i < filled {
                    let frac = i as f32 / h.max(1) as f32;
                    if frac > 0.8 {
                        LRED
                    } else if frac > 0.55 {
                        YELLOW
                    } else {
                        LGREEN
                    }
                } else {
                    DIM_BG
                };
                self.pixel(x, y - 1 - i, c);
            }
        }
    }
}

pub fn take_chars(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Truncate a string with a trailing ellipsis ("..") for tight UI labels.
pub fn ellipsize(s: &str, n: usize) -> String {
    if n == 0 {
        return String::new();
    }
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= n {
        s.to_string()
    } else if n <= 2 {
        chars[..n].iter().collect()
    } else {
        let mut out: String = chars[..n - 2].iter().collect();
        out.push_str("..");
        out
    }
}

/// Convenience: draw a small triangle glyph for playback indicators.
pub fn draw_play_icon(f: &mut Frame, x: i32, y: i32, c: u32) {
    for i in 0..6 {
        f.fill(x + i, y + i, 1, 8 - 2 * i, c);
    }
}

pub fn draw_stop_icon(f: &mut Frame, x: i32, y: i32, c: u32) {
    f.fill(x, y, 6, 6, c);
}
