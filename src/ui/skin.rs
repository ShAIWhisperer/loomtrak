//! Skins: colour themes for the whole UI as a post-render colour remap.
//!
//! The UI draws with a small set of exact colours (the VGA palette, panel
//! shades and per-widget literals). Rather than threading a theme through
//! every draw call, a skin remaps the finished 960x540 frame pixel by pixel
//! *after* [`render`](super::render::render) and *before* the CRT pass, so
//! every screen and dialog (including ones added later) is themed without
//! knowing about skins.
//!
//! ## How a colour is mapped
//!
//! Each source colour is converted to OKLab/OKLCH (a perceptual space) and
//! classified by two continuous measures:
//!
//! - **saturation** (sRGB HSV saturation, which does not change when a colour
//!   is dimmed, so the darkened copies under a modal dialog map consistently);
//!   greys, whites and blacks are *neutrals*, everything else is *chromatic*;
//! - **hue**, located between seven anchors of the default look: red, orange,
//!   yellow, green, cyan, blue (the panel/chrome colour) and magenta.
//!
//! A skin gives a target colour for each anchor. A chromatic source takes the
//! hue of the targets around it, its chroma scaled by the target/source
//! chroma ratio, and (partly, `follow_l`) the target's lightness ratio.
//! Neutrals keep their lightness and pick up the skin's neutral tint. Finally
//! the lightness is lifted between the skin's `floor` (background darkness)
//! and `ceil` (brightest text) and the result is clipped into the sRGB gamut
//! by reducing chroma. Because lightness is (mostly) preserved, text keeps its
//! contrast against its background, and dimmed/blended variants keep their
//! relationships. Monochrome skins simply put every anchor near one hue with
//! different brightness, which keeps green→yellow→red meters readable as a
//! dim→bright→hot ramp.
//!
//! Frames use a few hundred distinct colours, so [`SkinRemap`] caches the
//! mapping in a fixed-size open-addressing table (allocated once) and skips
//! the lookup for runs of equal pixels (checked 8 pixels at a time). The
//! [`Skin::Default`] skin is the identity and skips the pass entirely.

use super::fb::{BLUE, LCYAN, LGREEN, LMAGENTA, LRED, PANEL_BG, WHITE, YELLOW};

/// A named colour theme.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Hash)]
pub enum Skin {
    /// The original FastTracker-blue look (identity, no remap pass).
    #[default]
    Default,
    RetroAmber,
    GreenPhosphor,
    Funky70s,
    Disco,
    HipHop,
    Rock,
    Modern,
    Futuristic,
    Vaporwave,
}

impl Skin {
    pub const ALL: [Skin; 10] = [
        Skin::Default,
        Skin::RetroAmber,
        Skin::GreenPhosphor,
        Skin::Funky70s,
        Skin::Disco,
        Skin::HipHop,
        Skin::Rock,
        Skin::Modern,
        Skin::Futuristic,
        Skin::Vaporwave,
    ];

    /// Display name ("Retro Amber").
    pub fn name(self) -> &'static str {
        match self {
            Skin::Default => "Default",
            Skin::RetroAmber => "Retro Amber",
            Skin::GreenPhosphor => "Green Phosphor",
            Skin::Funky70s => "Funky 70s",
            Skin::Disco => "Disco",
            Skin::HipHop => "Hip Hop",
            Skin::Rock => "Rock",
            Skin::Modern => "Modern",
            Skin::Futuristic => "Futuristic",
            Skin::Vaporwave => "Vaporwave",
        }
    }

    /// Stable lower-case key used in `display.conf` and by `--skin`.
    pub fn key(self) -> &'static str {
        match self {
            Skin::Default => "default",
            Skin::RetroAmber => "amber",
            Skin::GreenPhosphor => "phosphor",
            Skin::Funky70s => "funky",
            Skin::Disco => "disco",
            Skin::HipHop => "hiphop",
            Skin::Rock => "rock",
            Skin::Modern => "modern",
            Skin::Futuristic => "futuristic",
            Skin::Vaporwave => "vaporwave",
        }
    }

    /// Parse a skin name leniently: case, spaces, `-` and `_` are ignored,
    /// and both the key ("amber") and the full name ("Retro Amber") work.
    pub fn from_name(s: &str) -> Option<Skin> {
        let norm: String = s
            .chars()
            .filter(|c| c.is_ascii_alphanumeric())
            .map(|c| c.to_ascii_lowercase())
            .collect();
        let alias = match norm.as_str() {
            "none" | "off" | "classic" | "ft2" | "blue" => Some(Skin::Default),
            "green" | "greenphosphor" | "terminal" => Some(Skin::GreenPhosphor),
            "retroamber" => Some(Skin::RetroAmber),
            "funky70s" | "70s" | "seventies" => Some(Skin::Funky70s),
            "neon" | "future" | "scifi" => Some(Skin::Futuristic),
            "vapor" | "vapour" | "vapourwave" => Some(Skin::Vaporwave),
            _ => None,
        };
        alias.or_else(|| {
            Skin::ALL.into_iter().find(|k| {
                k.key() == norm
                    || k.name()
                        .chars()
                        .filter(|c| c.is_ascii_alphanumeric())
                        .map(|c| c.to_ascii_lowercase())
                        .eq(norm.chars())
            })
        })
    }

    /// `|`-separated skin keys for help and error messages.
    pub fn keys_list() -> String {
        Skin::ALL
            .iter()
            .map(|s| s.key())
            .collect::<Vec<_>>()
            .join("|")
    }

    fn index(self) -> usize {
        Skin::ALL.iter().position(|&s| s == self).unwrap_or(0)
    }

    /// Next skin in [`Skin::ALL`] order (wraps).
    pub fn next(self) -> Skin {
        Skin::ALL[(self.index() + 1) % Skin::ALL.len()]
    }

    /// Previous skin in [`Skin::ALL`] order (wraps).
    pub fn prev(self) -> Skin {
        Skin::ALL[(self.index() + Skin::ALL.len() - 1) % Skin::ALL.len()]
    }

    pub fn is_identity(self) -> bool {
        self == Skin::Default
    }

    fn def(self) -> Option<&'static SkinDef> {
        let i = self.index();
        if i == 0 {
            None
        } else {
            Some(&SKIN_DEFS[i - 1])
        }
    }
}

/// Source colours drawn for a skin swatch strip. They are drawn *before* the
/// remap, so on screen they show the active skin's own palette.
pub const SWATCH_SOURCES: [u32; 8] = [PANEL_BG, BLUE, LCYAN, YELLOW, LGREEN, LMAGENTA, LRED, WHITE];

// ---- Skin definitions -------------------------------------------------------

/// Anchor order for [`SkinDef::anchors`]: the default look's hue families.
const ANCHOR_SOURCES: [u32; 7] = [
    0xFF5555, // red: play row, warnings, meter peaks
    0xFF9F45, // orange
    0xFFFF55, // yellow: values, titles, meter mids
    0x55FF55, // green: meters, OK states
    0x55FFFF, // cyan: names, headings, accents
    0x5555FF, // blue: panel chrome, headers, cursor bars
    0xFF55FF, // magenta: effect columns, highlights
];

struct SkinDef {
    /// Output lightness (OKLab L) of pure black: lifts backgrounds.
    floor: f32,
    /// Output lightness of pure white.
    ceil: f32,
    /// Hue reference for greys/whites/blacks.
    neutral: u32,
    /// Neutral chroma at the dark and the bright end.
    neutral_c: (f32, f32),
    /// Target colours for the seven hue anchors (see `ANCHOR_SOURCES`).
    anchors: [u32; 7],
    /// How much of each anchor's lightness change to apply (0 keeps the
    /// source lightness, 1 follows the target exactly).
    follow_l: f32,
    /// Chroma multiplier for chromatic colours.
    sat: f32,
}

const SKIN_DEFS: [SkinDef; 9] = [
    // Retro Amber: a monochrome amber terminal. Accents are richer amber,
    // text a paler amber, the chrome a deep amber-brown; reds go red-orange
    // so the meter ramp reads dim amber -> bright amber -> hot orange.
    SkinDef {
        floor: 0.0,
        ceil: 0.95,
        neutral: 0xFFB000,
        neutral_c: (0.06, 0.15),
        anchors: [
            0xFF5A1E, 0xFF8A10, 0xFFD050, 0xD9902A, 0xFFA030, 0xA05A08, 0xFF7E3A,
        ],
        follow_l: 0.6,
        sat: 1.0,
    },
    // Green Phosphor: a P1 green terminal; meters run green -> lime ->
    // hot yellow-white.
    SkinDef {
        floor: 0.0,
        ceil: 0.94,
        neutral: 0x33FF66,
        neutral_c: (0.06, 0.17),
        anchors: [
            0xF0FF80, 0xC8FF50, 0x8CFF5A, 0x33FF66, 0x66FFAA, 0x1F8A3A, 0x7DFFC8,
        ],
        follow_l: 0.6,
        sat: 1.0,
    },
    // Funky 70s: brown wood, burnt orange chrome, mustard, avocado, salmon.
    SkinDef {
        floor: 0.11,
        ceil: 0.96,
        neutral: 0xA0683A,
        neutral_c: (0.04, 0.045),
        anchors: [
            0xE0402A, 0xFF8A1E, 0xF2C230, 0xA8BE3A, 0xFF9A2E, 0x8A4418, 0xF07890,
        ],
        follow_l: 0.7,
        sat: 1.0,
    },
    // Disco: violet chrome, hot magenta, gold, aqua glitter, lavender.
    SkinDef {
        floor: 0.03,
        ceil: 0.98,
        neutral: 0x9A5CFF,
        neutral_c: (0.06, 0.035),
        anchors: [
            0xFF3366, 0xFF9A3C, 0xFFD23F, 0x4FF0D8, 0xFF4FD8, 0x7B2CBF, 0xC49BFF,
        ],
        follow_l: 0.6,
        sat: 1.1,
    },
    // Hip Hop: gold on black with bold red; meters run gold -> orange ->
    // red.
    SkinDef {
        floor: 0.0,
        ceil: 0.98,
        neutral: 0xD4AF37,
        neutral_c: (0.01, 0.03),
        anchors: [
            0xFF2A1A, 0xFF7A1A, 0xFF8A1A, 0xE8B923, 0xFFE45C, 0x92700F, 0xFF3355,
        ],
        follow_l: 0.6,
        sat: 1.0,
    },
    // Rock: black, blood-red chrome, steel and silver text, flame accents.
    // Meters read steel -> silver -> flame orange.
    SkinDef {
        floor: 0.0,
        ceil: 0.97,
        neutral: 0x8090A8,
        neutral_c: (0.012, 0.014),
        anchors: [
            0xFF5A1A, 0xFF9A3A, 0xC0CAD6, 0x7A889A, 0xFF4545, 0xB01818, 0xFFB020,
        ],
        follow_l: 0.5,
        sat: 1.0,
    },
    // Modern: flat graphite greys, one azure accent, editor-style muted
    // syntax colours.
    SkinDef {
        floor: 0.17,
        ceil: 0.96,
        neutral: 0x8890A0,
        neutral_c: (0.006, 0.006),
        anchors: [
            0xF14C4C, 0xCE9178, 0xDCDCAA, 0x6BC07A, 0x4FC1FF, 0x383C44, 0xC586C0,
        ],
        follow_l: 0.6,
        sat: 1.0,
    },
    // Futuristic: deep violet chrome, neon cyan, neon pink and mint.
    SkinDef {
        floor: 0.02,
        ceil: 0.98,
        neutral: 0x00E5FF,
        neutral_c: (0.03, 0.03),
        anchors: [
            0xFF3864, 0xFFA14A, 0xD0B8FF, 0x39FF9F, 0x00F0FF, 0x9030FF, 0xFF2BD6,
        ],
        follow_l: 0.5,
        sat: 1.15,
    },
    // Vaporwave: orchid-pink chrome on purple, sky blue, mint and pastel
    // yellow.
    SkinDef {
        floor: 0.08,
        ceil: 0.98,
        neutral: 0xB967FF,
        neutral_c: (0.05, 0.03),
        anchors: [
            0xFF6B8B, 0xFFB86B, 0xFFFB96, 0x05FFA1, 0x01CDFE, 0xC04FA0, 0xB967FF,
        ],
        follow_l: 0.6,
        sat: 1.0,
    },
];

// ---- Colour maths -------------------------------------------------------------

fn srgb_to_linear(c: u8) -> f32 {
    let v = c as f32 / 255.0;
    if v <= 0.04045 {
        v / 12.92
    } else {
        ((v + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(v: f32) -> u8 {
    let v = v.clamp(0.0, 1.0);
    let s = if v <= 0.003_130_8 {
        v * 12.92
    } else {
        1.055 * v.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0 + 0.5).clamp(0.0, 255.0) as u8
}

fn rgb_to_oklab(c: u32) -> [f32; 3] {
    let r = srgb_to_linear((c >> 16) as u8);
    let g = srgb_to_linear((c >> 8) as u8);
    let b = srgb_to_linear(c as u8);
    let l = 0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b;
    let m = 0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b;
    let s = 0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b;
    let (l, m, s) = (l.cbrt(), m.cbrt(), s.cbrt());
    [
        0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
        1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
        0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
    ]
}

fn oklab_to_linear(lab: [f32; 3]) -> [f32; 3] {
    let [ll, a, b] = lab;
    let l = ll + 0.396_337_78 * a + 0.215_803_76 * b;
    let m = ll - 0.105_561_346 * a - 0.063_854_17 * b;
    let s = ll - 0.089_484_18 * a - 1.291_485_5 * b;
    let (l, m, s) = (l * l * l, m * m * m, s * s * s);
    [
        4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_94 * s,
        -1.268_438 * l + 2.609_757_4 * m - 0.341_319_38 * s,
        -0.004_196_086_3 * l - 0.703_418_6 * m + 1.707_614_7 * s,
    ]
}

fn in_gamut(rgb: [f32; 3]) -> bool {
    rgb.iter().all(|&v| (-0.0005..=1.0005).contains(&v))
}

/// OKLCH colour to sRGB, reducing chroma until it fits the gamut.
fn oklch_to_rgb(l: f32, c: f32, h: f32) -> u32 {
    let l = l.clamp(0.0, 1.0);
    let (sin, cos) = h.sin_cos();
    let lab = |c: f32| [l, c * cos, c * sin];
    let mut rgb = oklab_to_linear(lab(c));
    if !in_gamut(rgb) {
        let (mut lo, mut hi) = (0.0f32, c);
        for _ in 0..14 {
            let mid = 0.5 * (lo + hi);
            if in_gamut(oklab_to_linear(lab(mid))) {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        rgb = oklab_to_linear(lab(lo));
    }
    ((linear_to_srgb(rgb[0]) as u32) << 16)
        | ((linear_to_srgb(rgb[1]) as u32) << 8)
        | linear_to_srgb(rgb[2]) as u32
}

fn lch(c: u32) -> (f32, f32, f32) {
    let [l, a, b] = rgb_to_oklab(c);
    (l, (a * a + b * b).sqrt(), b.atan2(a))
}

/// HSV saturation in sRGB; unchanged when a colour is scaled darker.
fn hsv_saturation(c: u32) -> f32 {
    let r = (c >> 16) & 0xFF;
    let g = (c >> 8) & 0xFF;
    let b = c & 0xFF;
    let max = r.max(g).max(b);
    let min = r.min(g).min(b);
    if max == 0 {
        0.0
    } else {
        (max - min) as f32 / max as f32
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

use std::f32::consts::TAU;

/// Precomputed OKLCH form of one skin definition.
#[derive(Clone, Copy)]
struct SkinParams {
    floor: f32,
    ceil: f32,
    neutral_h: f32,
    neutral_c: (f32, f32),
    /// Source anchor hues, ascending in `0..TAU`, with their target data.
    src_h: [f32; 7],
    dst_h: [f32; 7],
    c_ratio: [f32; 7],
    l_ratio: [f32; 7],
    follow_l: f32,
    sat: f32,
}

impl SkinParams {
    fn new(def: &SkinDef) -> SkinParams {
        let mut items = [(0.0f32, 0.0f32, 0.0f32, 0.0f32); 7];
        for (i, (&src, &dst)) in ANCHOR_SOURCES.iter().zip(def.anchors.iter()).enumerate() {
            let (sl, sc, sh) = lch(src);
            let (dl, dc, dh) = lch(dst);
            items[i] = (sh.rem_euclid(TAU), dh, dc / sc.max(1e-4), dl / sl.max(1e-4));
        }
        items.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (_, _, nh) = lch(def.neutral);
        SkinParams {
            floor: def.floor,
            ceil: def.ceil,
            neutral_h: nh,
            neutral_c: def.neutral_c,
            src_h: items.map(|x| x.0),
            dst_h: items.map(|x| x.1),
            c_ratio: items.map(|x| x.2),
            l_ratio: items.map(|x| x.3),
            follow_l: def.follow_l,
            sat: def.sat,
        }
    }

    /// Interpolate the anchor data around source hue `h`.
    fn anchor_at(&self, h: f32) -> (f32, f32, f32) {
        let h = h.rem_euclid(TAU);
        let n = self.src_h.len();
        // Find the segment [i, i+1) (circular) containing h.
        let mut i = n - 1;
        for k in 0..n {
            if self.src_h[k] > h {
                i = (k + n - 1) % n;
                break;
            }
        }
        let j = (i + 1) % n;
        let span = (self.src_h[j] - self.src_h[i]).rem_euclid(TAU).max(1e-4);
        let t = ((h - self.src_h[i]).rem_euclid(TAU) / span).clamp(0.0, 1.0);
        // Hold each anchor's look around its own hue and blend in the middle
        // between anchors, so colours near a family classify firmly as it.
        let t = smoothstep(0.25, 0.75, t);
        // Blend the target hue directions as vectors weighted by their
        // chroma ratios, so a near-grey target (e.g. steel) does not drag
        // its neighbour through unrelated hues; magnitudes lerp linearly.
        let (si, ci) = self.dst_h[i].sin_cos();
        let (sj, cj) = self.dst_h[j].sin_cos();
        let (ri, rj) = (self.c_ratio[i], self.c_ratio[j]);
        let vx = ci * ri * (1.0 - t) + cj * rj * t;
        let vy = si * ri * (1.0 - t) + sj * rj * t;
        let hue = vy.atan2(vx);
        let cr = ri + (rj - ri) * t;
        let lr = self.l_ratio[i] + (self.l_ratio[j] - self.l_ratio[i]) * t;
        (hue, cr, lr)
    }

    fn map(&self, c: u32) -> u32 {
        let c = c & 0x00FF_FFFF;
        let (l, ch, h) = lch(c);
        let w = smoothstep(0.10, 0.40, hsv_saturation(c)) * smoothstep(0.0, 0.02, ch);
        // Chromatic branch.
        let (hue, cr, lr) = self.anchor_at(h);
        let lr = 1.0 + (lr - 1.0) * self.follow_l;
        let l_chroma = (l * lr).min(1.0);
        let c_chroma = ch * cr * self.sat;
        // Neutral branch: keep lightness, add the skin's tint.
        let nc = self.neutral_c.0 + (self.neutral_c.1 - self.neutral_c.0) * l;
        let (ns, nco) = self.neutral_h.sin_cos();
        let (hs, hco) = hue.sin_cos();
        let a = (1.0 - w) * nc * nco + w * c_chroma * hco;
        let b = (1.0 - w) * nc * ns + w * c_chroma * hs;
        let l_mix = l + (l_chroma - l) * w;
        // On black-floored skins, tints fade out near black so the darkest
        // background stays clean; lifted floors keep their tinted backdrop.
        let fade = if self.floor > 0.0 {
            1.0
        } else {
            smoothstep(0.0, 0.08, l_mix)
        };
        let l_out = self.floor + (self.ceil - self.floor) * l_mix;
        let c_out = (a * a + b * b).sqrt() * fade;
        oklch_to_rgb(l_out, c_out, b.atan2(a))
    }
}

/// Map one colour through a skin without caching (identity for Default).
pub fn map_color(skin: Skin, c: u32) -> u32 {
    match skin.def() {
        None => c,
        Some(def) => SkinParams::new(def).map(c),
    }
}

/// Colour remapper with a per-skin cache; reuse one per output surface.
///
/// The cache is a fixed open-addressing table allocated once in
/// [`SkinRemap::new`]; remapping never allocates afterwards.
pub struct SkinRemap {
    skin: Skin,
    params: Option<SkinParams>,
    /// `source << 32 | mapped` per slot, `EMPTY` when free.
    table: Box<[u64; TABLE_SIZE]>,
    used: usize,
}

/// Table slots (power of two). Frames use a few hundred colours; blended
/// scope pixels add more. The table is cleared if it gets 3/4 full.
const TABLE_SIZE: usize = 4096;
const EMPTY: u64 = u64::MAX;

impl Default for SkinRemap {
    fn default() -> Self {
        SkinRemap::new()
    }
}

#[inline]
fn slot(c: u32) -> usize {
    (c.wrapping_mul(0x9E37_79B1) >> 20) as usize & (TABLE_SIZE - 1)
}

impl SkinRemap {
    pub fn new() -> SkinRemap {
        SkinRemap {
            skin: Skin::Default,
            params: None,
            table: Box::new([EMPTY; TABLE_SIZE]),
            used: 0,
        }
    }

    fn select(&mut self, skin: Skin) {
        if skin != self.skin {
            self.skin = skin;
            self.params = skin.def().map(SkinParams::new);
            self.clear();
        }
    }

    fn clear(&mut self) {
        self.table.fill(EMPTY);
        self.used = 0;
    }

    /// Number of cached colours (for tests and diagnostics).
    pub fn cached(&self) -> usize {
        self.used
    }

    #[inline]
    fn lookup(&mut self, params: &SkinParams, c: u32) -> u32 {
        let mut i = slot(c);
        loop {
            let e = self.table[i];
            if (e >> 32) as u32 == c && e != EMPTY {
                return e as u32;
            }
            if e == EMPTY {
                break;
            }
            i = (i + 1) & (TABLE_SIZE - 1);
        }
        self.insert_new(params, c, i)
    }

    #[cold]
    fn insert_new(&mut self, params: &SkinParams, c: u32, mut i: usize) -> u32 {
        let v = params.map(c);
        if self.used >= TABLE_SIZE * 3 / 4 {
            self.clear();
            i = slot(c);
        }
        self.table[i] = ((c as u64) << 32) | v as u64;
        self.used += 1;
        v
    }

    /// Map one colour through `skin` (cached).
    pub fn map(&mut self, skin: Skin, c: u32) -> u32 {
        self.select(skin);
        match self.params {
            None => c,
            Some(p) => self.lookup(&p, c),
        }
    }

    /// Remap a whole frame in place. The Default skin returns immediately,
    /// leaving the frame bit-identical.
    pub fn apply(&mut self, skin: Skin, px: &mut [u32]) {
        self.select(skin);
        let Some(params) = self.params else {
            return;
        };
        // Most of a frame is long runs of one colour: compare whole chunks
        // of 8 against the previous colour (vectorizes) and fall back to a
        // per-pixel cached lookup where the colour changes.
        let mut last_src = px.first().map_or(0, |&c| c);
        let mut last_dst = self.lookup(&params, last_src);
        let mut chunks = px.chunks_exact_mut(8);
        for chunk in &mut chunks {
            if chunk.iter().all(|&c| c == last_src) {
                chunk.fill(last_dst);
                continue;
            }
            for p in chunk.iter_mut() {
                let c = *p;
                if c != last_src {
                    last_src = c;
                    last_dst = self.lookup(&params, c);
                }
                *p = last_dst;
            }
        }
        for p in chunks.into_remainder() {
            let c = *p;
            if c != last_src {
                last_src = c;
                last_dst = self.lookup(&params, c);
            }
            *p = last_dst;
        }
    }
}

/// WCAG relative luminance of an sRGB colour.
pub fn relative_luminance(c: u32) -> f32 {
    0.2126 * srgb_to_linear((c >> 16) as u8)
        + 0.7152 * srgb_to_linear((c >> 8) as u8)
        + 0.0722 * srgb_to_linear(c as u8)
}

/// WCAG contrast ratio between two colours (1..=21).
pub fn contrast_ratio(a: u32, b: u32) -> f32 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la > lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Perceptual (OKLab) distance between two colours.
pub fn color_distance(a: u32, b: u32) -> f32 {
    let (x, y) = (rgb_to_oklab(a), rgb_to_oklab(b));
    ((x[0] - y[0]).powi(2) + (x[1] - y[1]).powi(2) + (x[2] - y[2]).powi(2)).sqrt()
}

/// Representative text/background pairs drawn by the UI, used to check that
/// every skin keeps text readable.
pub const CONTRAST_PAIRS: [(u32, u32); 23] = {
    use super::fb::{
        CURSOR_BG, DGRAY, DIM_BG, LBLUE, LGRAY, PANEL_BG2, PANEL_HEAD, PLAY_BG, PLAY_ROW_BG,
    };
    [
        (LGRAY, PANEL_BG),
        (WHITE, PANEL_BG),
        (YELLOW, PANEL_BG),
        (LCYAN, PANEL_BG),
        (LGREEN, PANEL_BG),
        (LMAGENTA, PANEL_BG),
        (LRED, PANEL_BG),
        (LBLUE, PANEL_BG),
        (WHITE, PANEL_HEAD),
        (YELLOW, PANEL_HEAD),
        (LGRAY, PANEL_HEAD),
        (WHITE, CURSOR_BG),
        (YELLOW, CURSOR_BG),
        (WHITE, PLAY_BG),
        (WHITE, PLAY_ROW_BG),
        (YELLOW, PLAY_ROW_BG),
        (LGRAY, DIM_BG),
        (LGRAY, 0x000028),
        (WHITE, 0x000000),
        (DGRAY, 0x000000),
        (LCYAN, 0x00002A),
        (YELLOW, 0x00002A),
        (LGRAY, PANEL_BG2),
    ]
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::fb::{CURSOR_BG, PLAY_BG};

    fn sample_colors() -> Vec<u32> {
        // The VGA palette, panel shades and a deterministic spread of others.
        let mut v: Vec<u32> = crate::ui::fb::PALETTE.to_vec();
        v.extend(SWATCH_SOURCES);
        v.extend(ANCHOR_SOURCES);
        let mut x: u32 = 0x1234_5678;
        for _ in 0..3000 {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            v.push(x & 0xFF_FFFF);
        }
        v
    }

    #[test]
    fn default_skin_is_bit_identical() {
        let mut px = sample_colors();
        let orig = px.clone();
        let mut remap = SkinRemap::new();
        remap.apply(Skin::Default, &mut px);
        assert_eq!(px, orig);
        assert_eq!(
            remap.cached(),
            0,
            "identity pass must not even look colours up"
        );
        for &c in &orig {
            assert_eq!(map_color(Skin::Default, c), c);
        }
    }

    #[test]
    fn every_skin_maps_to_valid_deterministic_colours() {
        let colors = sample_colors();
        let mut remap = SkinRemap::new();
        for skin in Skin::ALL {
            for &c in &colors {
                let m = map_color(skin, c);
                assert_eq!(
                    m & 0xFF00_0000,
                    0,
                    "{skin:?} produced alpha bits for {c:06X}"
                );
                assert_eq!(
                    remap.map(skin, c),
                    m,
                    "cache disagrees for {skin:?} {c:06X}"
                );
            }
            // Black stays the darkest colour and white the brightest.
            let black = relative_luminance(map_color(skin, 0));
            let white = relative_luminance(map_color(skin, 0xFFFFFF));
            assert!(black < 0.03, "{skin:?} background too bright");
            assert!(white > 0.7, "{skin:?} white text too dim");
        }
    }

    #[test]
    fn text_keeps_its_contrast_in_every_skin() {
        for skin in Skin::ALL {
            for (fg, bg) in CONTRAST_PAIRS {
                let base = contrast_ratio(fg, bg);
                let got = contrast_ratio(map_color(skin, fg), map_color(skin, bg));
                let need = if base >= 4.5 {
                    4.5
                } else {
                    base.min(3.0) * 0.85
                };
                assert!(
                    got >= need,
                    "{}: {fg:06X} on {bg:06X} contrast {got:.2} < {need:.2} (default {base:.2})",
                    skin.name()
                );
            }
        }
    }

    #[test]
    fn meters_and_pattern_columns_stay_distinguishable() {
        let groups: [&[u32]; 3] = [
            // Spectrum / VU LED ramp: green, yellow, red.
            &[0x40F070, 0xFFD040, 0xFF4040],
            // Pattern columns: note, instrument, volume, effect.
            &[WHITE, YELLOW, LCYAN, LMAGENTA],
            // Cursor bar vs play row.
            &[CURSOR_BG, PLAY_BG],
        ];
        for skin in Skin::ALL {
            for g in groups {
                for (i, &a) in g.iter().enumerate() {
                    for &b in &g[i + 1..] {
                        let d = color_distance(map_color(skin, a), map_color(skin, b));
                        assert!(
                            d > 0.04,
                            "{}: {a:06X} and {b:06X} too similar ({d:.3})",
                            skin.name()
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn remap_cache_is_bounded_and_correct_under_pressure() {
        let mut remap = SkinRemap::new();
        // More distinct colours than the table holds: it clears and refills.
        let mut px: Vec<u32> = (0..10_000u32).map(|i| i * 1663 % 0x100_0000).collect();
        let orig = px.clone();
        remap.apply(Skin::Disco, &mut px);
        assert!(remap.cached() <= TABLE_SIZE * 3 / 4);
        for (o, p) in orig.iter().zip(&px) {
            assert_eq!(map_color(Skin::Disco, *o), *p);
        }
        // Steady state: a repeated frame adds nothing to the cache.
        let frame: Vec<u32> = (0..50_000u32)
            .map(|i| [0, 0x000018, 0xFFFF55][(i % 3) as usize])
            .collect();
        let mut a = frame.clone();
        remap.apply(Skin::Rock, &mut a);
        let n = remap.cached();
        let mut b = frame.clone();
        remap.apply(Skin::Rock, &mut b);
        assert_eq!(remap.cached(), n);
        assert_eq!(a, b);
        assert_eq!(n, 3);
    }

    #[test]
    fn names_parse_and_cycle() {
        for skin in Skin::ALL {
            assert_eq!(Skin::from_name(skin.key()), Some(skin));
            assert_eq!(Skin::from_name(skin.name()), Some(skin));
            assert_eq!(Skin::from_name(&skin.name().to_uppercase()), Some(skin));
            assert_eq!(skin.next().prev(), skin);
        }
        assert_eq!(Skin::from_name("green-phosphor"), Some(Skin::GreenPhosphor));
        assert_eq!(Skin::from_name("hip_hop"), Some(Skin::HipHop));
        assert_eq!(Skin::from_name("funky 70s"), Some(Skin::Funky70s));
        assert_eq!(Skin::from_name("plaid"), None);
        let mut s = Skin::Default;
        let mut seen = Vec::new();
        for _ in 0..Skin::ALL.len() {
            seen.push(s);
            s = s.next();
        }
        assert_eq!(s, Skin::Default);
        assert_eq!(seen, Skin::ALL.to_vec());
    }
}
