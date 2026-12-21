//! CRT monitor post-processing for the 960x540 VGA canvas.
//!
//! The UI is still drawn into the logical [`Frame`](super::fb::Frame); when a
//! CRT look is enabled the finished frame is re-rendered into a larger output
//! buffer (normally 2x, 1920x1080) with:
//!
//! - **scanlines**: a smooth per-source-row beam profile,
//! - **barrel curvature** with rounded tube corners and a dark bezel,
//! - an **aperture-grille mask** (RGB phosphor stripes),
//! - **bloom/glow** from a blurred half-resolution copy of bright pixels, with
//!   optional **phosphor persistence** (moving scope traces leave short trails),
//! - a soft **vignette**.
//!
//! Everything that depends only on geometry and settings (source taps,
//! scanline/vignette/edge shading, glow sample positions) is baked into lookup
//! tables when the output size or settings change, so the per-frame work is a
//! two-tap horizontal filter, a few integer multiplies and a small blur.
//! Mouse input is mapped back through the same curvature with
//! [`curve_point`], so clicks land on what the user sees.

use super::fb::{SCREEN_H, SCREEN_W};

/// Highest value of each CRT setting (settings are 0..=MAX steps).
pub const LEVEL_MAX: u8 = 10;

/// Barrel distortion added per curvature step.
const CURVE_PER_STEP: f32 = 0.012;

/// Glow is gathered and blurred at quarter resolution, then upsampled to a
/// half-resolution image that the compose pass samples.
const GLOW_QW: usize = SCREEN_W / 4;
const GLOW_QH: usize = SCREEN_H / 4;
const GLOW_W: usize = SCREEN_W / 2;
const GLOW_H: usize = SCREEN_H / 2;

const BEZEL: u32 = 0x07070A;
const NO_TAP: u32 = u32::MAX;

/// User-adjustable CRT look. Each strength is a 0..=10 step value so it is easy
/// to show, step with buttons and persist.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CrtSettings {
    pub enabled: bool,
    pub curvature: u8,
    pub scanlines: u8,
    pub glow: u8,
    pub mask: u8,
    pub vignette: u8,
    pub persistence: u8,
}

/// Named starting points, cycled with `Ctrl+G`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CrtPreset {
    Off,
    Clean,
    Arcade,
}

/// Adjustable parameters, in the order shown on the Visualizer CRT panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CrtParam {
    Curvature,
    Scanlines,
    Glow,
    Mask,
    Vignette,
    Persistence,
}

impl CrtParam {
    pub const ALL: [CrtParam; 6] = [
        CrtParam::Curvature,
        CrtParam::Scanlines,
        CrtParam::Glow,
        CrtParam::Mask,
        CrtParam::Vignette,
        CrtParam::Persistence,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CrtParam::Curvature => "CURVE",
            CrtParam::Scanlines => "SCAN",
            CrtParam::Glow => "GLOW",
            CrtParam::Mask => "MASK",
            CrtParam::Vignette => "VIGN",
            CrtParam::Persistence => "TRAIL",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            CrtParam::Curvature => "curvature",
            CrtParam::Scanlines => "scanlines",
            CrtParam::Glow => "glow",
            CrtParam::Mask => "mask",
            CrtParam::Vignette => "vignette",
            CrtParam::Persistence => "persistence",
        }
    }
}

impl Default for CrtSettings {
    fn default() -> Self {
        CrtSettings::preset(CrtPreset::Off)
    }
}

impl CrtSettings {
    pub fn preset(p: CrtPreset) -> Self {
        match p {
            CrtPreset::Off => CrtSettings {
                enabled: false,
                ..CrtSettings::preset(CrtPreset::Arcade)
            },
            CrtPreset::Clean => CrtSettings {
                enabled: true,
                curvature: 0,
                scanlines: 5,
                glow: 3,
                mask: 0,
                vignette: 0,
                persistence: 2,
            },
            CrtPreset::Arcade => CrtSettings {
                enabled: true,
                curvature: 5,
                scanlines: 6,
                glow: 5,
                mask: 4,
                vignette: 5,
                persistence: 4,
            },
        }
    }

    /// The preset these settings match exactly, if any.
    pub fn matching_preset(&self) -> Option<CrtPreset> {
        if !self.enabled {
            return Some(CrtPreset::Off);
        }
        [CrtPreset::Clean, CrtPreset::Arcade]
            .into_iter()
            .find(|&p| CrtSettings::preset(p) == *self)
    }

    /// Short name for the top bar / panel ("OFF", "CLEAN", "ARCADE", "CUSTOM").
    pub fn label(&self) -> &'static str {
        match self.matching_preset() {
            Some(CrtPreset::Off) => "OFF",
            Some(CrtPreset::Clean) => "CLEAN",
            Some(CrtPreset::Arcade) => "ARCADE",
            None => "CUSTOM",
        }
    }

    /// Next look in the `Ctrl+G` cycle: OFF -> CLEAN -> ARCADE -> OFF.
    /// Custom settings switch off first.
    pub fn cycled(&self) -> Self {
        match self.matching_preset() {
            Some(CrtPreset::Off) => CrtSettings::preset(CrtPreset::Clean),
            Some(CrtPreset::Clean) => CrtSettings::preset(CrtPreset::Arcade),
            _ => CrtSettings {
                enabled: false,
                ..*self
            },
        }
    }

    pub fn get(&self, p: CrtParam) -> u8 {
        match p {
            CrtParam::Curvature => self.curvature,
            CrtParam::Scanlines => self.scanlines,
            CrtParam::Glow => self.glow,
            CrtParam::Mask => self.mask,
            CrtParam::Vignette => self.vignette,
            CrtParam::Persistence => self.persistence,
        }
    }

    pub fn set(&mut self, p: CrtParam, v: u8) {
        let v = v.min(LEVEL_MAX);
        match p {
            CrtParam::Curvature => self.curvature = v,
            CrtParam::Scanlines => self.scanlines = v,
            CrtParam::Glow => self.glow = v,
            CrtParam::Mask => self.mask = v,
            CrtParam::Vignette => self.vignette = v,
            CrtParam::Persistence => self.persistence = v,
        }
    }

    /// Barrel distortion strength used by [`curve_point`]; zero when disabled.
    pub fn curve_k(&self) -> f32 {
        if self.enabled {
            self.curvature.min(LEVEL_MAX) as f32 * CURVE_PER_STEP
        } else {
            0.0
        }
    }

    /// Serialize as `key=value` lines for the preferences file.
    pub fn to_lines(&self) -> Vec<String> {
        let mut out = vec![format!("crt={}", if self.enabled { 1 } else { 0 })];
        for p in CrtParam::ALL {
            out.push(format!("crt_{}={}", p.key(), self.get(p)));
        }
        out
    }

    /// Apply one `key=value` preference entry; unknown keys are ignored.
    pub fn apply_pref(&mut self, key: &str, value: &str) {
        let Ok(v) = value.trim().parse::<u8>() else {
            return;
        };
        if key == "crt" {
            self.enabled = v != 0;
            return;
        }
        if let Some(name) = key.strip_prefix("crt_") {
            if let Some(p) = CrtParam::ALL.into_iter().find(|p| p.key() == name) {
                self.set(p, v);
            }
        }
    }
}

/// Map a point on the visible tube face to the flat source image.
///
/// Both coordinates are normalized to `-1..=1` across the 16:9 picture. The
/// classic barrel formula pushes the image edges outward towards the middle of
/// each side, so the source rectangle lands inside the output with convex
/// edges and nothing is cropped; the dark corners become bezel.
#[inline]
pub fn curve_point(k: f32, u: f32, v: f32) -> (f32, f32) {
    if k <= 0.0 {
        return (u, v);
    }
    (u * (1.0 + k * v * v), v * (1.0 + k * u * u))
}

/// Pick an output supersampling factor for a window size: 2x (1920x1080
/// buffer) on FullHD-class windows so each VGA row gets a lit and a dark line,
/// 1x on small windows (e.g. Raspberry Pi defaults) to save CPU.
pub fn factor_for_window(win_w: usize, win_h: usize) -> usize {
    if win_w >= SCREEN_W * 3 / 2 && win_h >= SCREEN_H * 3 / 2 {
        2
    } else {
        1
    }
}

/// Reusable CRT renderer holding lookup tables, glow buffers and the output.
pub struct CrtRenderer {
    factor: usize,
    built_for: Option<(CrtSettings, usize)>,
    /// Per output pixel: source index of the left horizontal tap, or NO_TAP.
    /// The right tap (`tap + 1`) is always a valid index.
    tap: Vec<u32>,
    /// Per output pixel: weight of the right tap (0..=255, /256).
    tap_fx: Vec<u8>,
    /// Per output pixel: brightness in 8.8 fixed point (scanline * vignette *
    /// edge fade * brightness compensation).
    shade: Vec<u16>,
    /// Per output pixel: index into the half-resolution glow image.
    glow_tap: Vec<u32>,
    /// Aperture-grille channel multipliers for column % 3 (8.8 fixed point).
    mask: [[u32; 3]; 3],
    /// Quarter-resolution glow planes (persistent for phosphor trails).
    glow: [Vec<f32>; 3],
    glow_tmp: Vec<f32>,
    /// Packed 0x00RRGGBB glow contribution at half resolution.
    glow_add: Vec<u32>,
    out: Vec<u32>,
}

impl Default for CrtRenderer {
    fn default() -> Self {
        Self::new()
    }
}

/// Worker threads for the per-pixel passes (the UI thread is one of them).
fn workers() -> usize {
    if cfg!(target_arch = "wasm32") {
        // Browser WebAssembly has no threads.
        return 1;
    }
    std::thread::available_parallelism()
        .map(|n| n.get())
        .unwrap_or(1)
        .clamp(1, 4)
}

type Job<'a> = Box<dyn FnOnce() + Send + 'a>;

/// Run row jobs in parallel on scoped threads, or inline when there is only
/// one (always the case in the browser build).
fn run_jobs(jobs: Vec<Job<'_>>) {
    if jobs.len() <= 1 {
        for job in jobs {
            job();
        }
        return;
    }
    std::thread::scope(|sc| {
        for job in jobs {
            sc.spawn(job);
        }
    });
}

impl CrtRenderer {
    pub fn new() -> Self {
        CrtRenderer {
            factor: 1,
            built_for: None,
            tap: Vec::new(),
            tap_fx: Vec::new(),
            shade: Vec::new(),
            glow_tap: Vec::new(),
            mask: [[256; 3]; 3],
            glow: [
                vec![0.0; GLOW_QW * GLOW_QH],
                vec![0.0; GLOW_QW * GLOW_QH],
                vec![0.0; GLOW_QW * GLOW_QH],
            ],
            glow_tmp: vec![0.0; GLOW_QW * GLOW_QH],
            glow_add: vec![0; GLOW_W * GLOW_H],
            out: Vec::new(),
        }
    }

    /// Output pixels of the most recent [`process`](Self::process) call.
    pub fn output(&self) -> &[u32] {
        &self.out
    }

    /// Output size for the most recent [`process`](Self::process) call.
    pub fn size(&self) -> (usize, usize) {
        (SCREEN_W * self.factor, SCREEN_H * self.factor)
    }

    /// Render `src` (a 960x540 frame) through the CRT and return the output
    /// buffer of [`size`](Self::size).
    pub fn process(&mut self, src: &[u32], settings: &CrtSettings, factor: usize) -> &[u32] {
        assert_eq!(src.len(), SCREEN_W * SCREEN_H, "CRT source must be 960x540");
        let factor = factor.clamp(1, 2);
        if self.built_for != Some((*settings, factor)) {
            self.build(settings, factor);
        }
        let glow = settings.glow > 0;
        if glow {
            self.update_glow(src, settings);
        }
        self.compose(src, glow);
        &self.out
    }

    fn build(&mut self, s: &CrtSettings, factor: usize) {
        self.factor = factor;
        self.built_for = Some((*s, factor));
        let ow = SCREEN_W * factor;
        let oh = SCREEN_H * factor;
        let n = ow * oh;
        self.tap.resize(n, NO_TAP);
        self.tap_fx.resize(n, 0);
        self.shade.resize(n, 256);
        self.glow_tap.resize(n, 0);
        self.out.resize(n, 0);

        let lvl = |v: u8| v.min(LEVEL_MAX) as f32 / LEVEL_MAX as f32;
        // One output row per source row has no room for a dark gap, so
        // scanlines and the fine phosphor mask need the 2x buffer.
        let scan = if factor >= 2 {
            lvl(s.scanlines) * 0.78
        } else {
            0.0
        };
        let mask = lvl(s.mask) * if factor >= 2 { 0.32 } else { 0.12 };
        let m_lo = ((1.0 - mask) * 256.0).round() as u32;
        self.mask = [[256, m_lo, m_lo], [m_lo, 256, m_lo], [m_lo, m_lo, 256]];
        let geo = Geometry {
            k: s.curve_k(),
            scan,
            vig: lvl(s.vignette),
            // Corner rounding radius in source pixels (only with curvature).
            corner_r: if s.curvature > 0 {
                8.0 + s.curvature as f32 * 2.0
            } else {
                0.0
            },
            // Keep average brightness close to the flat image.
            comp: 1.0 + scan * 0.55 + mask * 0.6,
            ow,
            oh,
        };

        let rows_per = oh.div_ceil(workers());
        let chunk = rows_per * ow;
        {
            let mut jobs: Vec<Job<'_>> = Vec::new();
            let parts = self
                .tap
                .chunks_mut(chunk)
                .zip(self.tap_fx.chunks_mut(chunk))
                .zip(self.shade.chunks_mut(chunk))
                .zip(self.glow_tap.chunks_mut(chunk));
            for (k, (((tap, fx), shade), gtap)) in parts.enumerate() {
                let geo = &geo;
                jobs.push(Box::new(move || {
                    geo.fill_rows(k * rows_per, tap, fx, shade, gtap)
                }));
            }
            run_jobs(jobs);
        }
    }

    fn update_glow(&mut self, src: &[u32], s: &CrtSettings) {
        let keep = s.persistence.min(LEVEL_MAX) as f32 / LEVEL_MAX as f32 * 0.86;
        let n_work = workers();
        // 4x4 downsample with a soft bright-pass (squares favour lit pixels),
        // blended with the decayed previous glow (phosphor persistence).
        let rows_per = GLOW_QH.div_ceil(n_work);
        let chunk = rows_per * GLOW_QW;
        {
            let [gr, gg, gb] = &mut self.glow;
            {
                let mut jobs: Vec<Job<'_>> = Vec::new();
                let parts = gr
                    .chunks_mut(chunk)
                    .zip(gg.chunks_mut(chunk))
                    .zip(gb.chunks_mut(chunk));
                for (k, ((r, g), b)) in parts.enumerate() {
                    jobs.push(Box::new(move || {
                        downsample_rows(src, k * rows_per, keep, r, g, b)
                    }));
                }
                run_jobs(jobs);
            }
        }
        // Blur a copy so the persistent planes keep their sharp history.
        let mut blurred = self.glow.clone();
        for plane in blurred.iter_mut() {
            // Two box passes per axis approximate a gaussian bloom.
            for _ in 0..2 {
                box_blur_h(plane, &mut self.glow_tmp, GLOW_QW, GLOW_QH, 2);
                box_blur_v(&self.glow_tmp, plane, GLOW_QW, GLOW_QH, 2);
            }
        }
        // Bilinear upsample to half resolution, packed for the compose pass.
        let amt = s.glow.min(LEVEL_MAX) as f32 / LEVEL_MAX as f32 * 0.85;
        let rows_per = GLOW_H.div_ceil(n_work);
        let blurred = &blurred;
        {
            let mut jobs: Vec<Job<'_>> = Vec::new();
            for (k, out) in self.glow_add.chunks_mut(rows_per * GLOW_W).enumerate() {
                jobs.push(Box::new(move || {
                    upsample_rows(blurred, amt, k * rows_per, out)
                }));
            }
            run_jobs(jobs);
        }
    }

    fn compose(&mut self, src: &[u32], glow: bool) {
        let ow = SCREEN_W * self.factor;
        let oh = SCREEN_H * self.factor;
        let rows_per = oh.div_ceil(workers());
        let chunk = rows_per * ow;
        let mask = self.mask;
        let glow_add: Option<&[u32]> = if glow { Some(&self.glow_add) } else { None };
        {
            let mut jobs: Vec<Job<'_>> = Vec::new();
            let parts = self
                .out
                .chunks_mut(chunk)
                .zip(self.tap.chunks(chunk))
                .zip(self.tap_fx.chunks(chunk))
                .zip(self.shade.chunks(chunk))
                .zip(self.glow_tap.chunks(chunk));
            for ((((out, tap), fx), shade), gtap) in parts {
                jobs.push(Box::new(move || {
                    compose_rows(src, glow_add, &mask, ow, out, tap, fx, shade, gtap)
                }));
            }
            run_jobs(jobs);
        }
    }
}

/// Geometry and shading parameters shared by the lookup-table workers.
struct Geometry {
    k: f32,
    scan: f32,
    vig: f32,
    corner_r: f32,
    comp: f32,
    ow: usize,
    oh: usize,
}

impl Geometry {
    fn fill_rows(
        &self,
        first_row: usize,
        tap: &mut [u32],
        fx: &mut [u8],
        shade: &mut [u16],
        gtap: &mut [u32],
    ) {
        let sw = SCREEN_W as f32;
        let sh = SCREEN_H as f32;
        let (ow, oh) = (self.ow, self.oh);
        for (r, row_taps) in tap.chunks_mut(ow).enumerate() {
            let oy = first_row + r;
            let v = ((oy as f32 + 0.5) / oh as f32) * 2.0 - 1.0;
            for (ox, t) in row_taps.iter_mut().enumerate() {
                let i = r * ow + ox;
                let u = ((ox as f32 + 0.5) / ow as f32) * 2.0 - 1.0;
                let (cu, cv) = curve_point(self.k, u, v);
                if cu.abs() >= 1.0 || cv.abs() >= 1.0 {
                    *t = NO_TAP;
                    continue;
                }
                // Source pixel coordinates.
                let px = (cu + 1.0) * 0.5 * sw;
                let py = (cv + 1.0) * 0.5 * sh;

                // Soft tube edge and rounded corners.
                let mut edge = 1.0f32;
                if self.k > 0.0 {
                    let ex = px.min(sw - px);
                    let ey = py.min(sh - py);
                    edge = (ex.min(ey) / 1.5).min(1.0);
                    let cr = self.corner_r;
                    if cr > 0.0 && ex < cr && ey < cr {
                        let (dx, dy) = (cr - ex, cr - ey);
                        let fade = (cr - (dx * dx + dy * dy).sqrt()) / 1.5;
                        if fade <= 0.0 {
                            *t = NO_TAP;
                            continue;
                        }
                        edge = edge.min(fade.min(1.0));
                    }
                }

                // Two-tap horizontal filter (soft beam), nearest row. Clamp so
                // the right tap always exists inside the same row.
                let hx = (px - 0.5).clamp(0.0, sw - 1.0);
                let x0 = (hx.floor() as usize).min(SCREEN_W - 2);
                let wx = (hx - x0 as f32).clamp(0.0, 1.0);
                let row = (py.floor() as usize).min(SCREEN_H - 1);
                *t = (row * SCREEN_W + x0) as u32;
                fx[i] = (wx * 255.0).round() as u8;

                // Scanline beam: brightest a quarter into each source row,
                // darkest three quarters in (a lit and a dark line at 2x).
                let frac = py - py.floor();
                let beam = 0.5 + 0.5 * (std::f32::consts::TAU * (frac - 0.25)).cos();
                let scan_w = 1.0 - self.scan * (1.0 - beam);

                // Vignette from the classic 16xy(1-x)(1-y) falloff.
                let vig_w = if self.vig > 0.0 {
                    let (nx, ny) = (px / sw, py / sh);
                    let f = (16.0 * nx * ny * (1.0 - nx) * (1.0 - ny))
                        .max(0.0)
                        .powf(0.28);
                    1.0 - self.vig * (1.0 - f) * 0.9
                } else {
                    1.0
                };

                let b = (scan_w * vig_w * edge * self.comp).clamp(0.0, 3.9);
                shade[i] = (b * 256.0).round() as u16;
                let gx = ((px * 0.5) as usize).min(GLOW_W - 1);
                let gy = ((py * 0.5) as usize).min(GLOW_H - 1);
                gtap[i] = (gy * GLOW_W + gx) as u32;
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn compose_rows(
    src: &[u32],
    glow: Option<&[u32]>,
    mask: &[[u32; 3]; 3],
    ow: usize,
    out: &mut [u32],
    tap: &[u32],
    fx: &[u8],
    shade: &[u16],
    gtap: &[u32],
) {
    for (r, out_row) in out.chunks_mut(ow).enumerate() {
        let base = r * ow;
        let mut phase = 0usize;
        for (ox, o) in out_row.iter_mut().enumerate() {
            let i = base + ox;
            let m = &mask[phase];
            phase = if phase == 2 { 0 } else { phase + 1 };
            let t = tap[i];
            if t == NO_TAP {
                *o = BEZEL;
                continue;
            }
            let t = t as usize;
            let a = src[t];
            let b = src[t + 1];
            let w1 = fx[i] as u32;
            let w0 = 256 - w1;
            // Packed red/blue and green lerps (weights sum to 256).
            let rb = (((a & 0xFF00FF) * w0 + (b & 0xFF00FF) * w1) >> 8) & 0xFF00FF;
            let g = (((a & 0x00FF00) * w0 + (b & 0x00FF00) * w1) >> 8) & 0x00FF00;
            let s = shade[i] as u32;
            let mut rr = ((rb >> 16) * s * m[0]) >> 16;
            let mut gg = ((g >> 8) * s * m[1]) >> 16;
            let mut bb = ((rb & 0xFF) * s * m[2]) >> 16;
            if let Some(gl) = glow {
                let ga = gl[gtap[i] as usize];
                rr += (ga >> 16) & 0xFF;
                gg += (ga >> 8) & 0xFF;
                bb += ga & 0xFF;
            }
            *o = (rr.min(255) << 16) | (gg.min(255) << 8) | bb.min(255);
        }
    }
}

fn downsample_rows(
    src: &[u32],
    first_row: usize,
    keep: f32,
    gr: &mut [f32],
    gg: &mut [f32],
    gb: &mut [f32],
) {
    const SCALE: f32 = 1.0 / (16.0 * 255.0);
    for (r, row) in gr.chunks_mut(GLOW_QW).enumerate() {
        let qy = first_row + r;
        for (qx, out_r) in row.iter_mut().enumerate() {
            let mut acc = [0u32; 3];
            for yy in 0..4 {
                let at = (qy * 4 + yy) * SCREEN_W + qx * 4;
                for &p in &src[at..at + 4] {
                    let (cr, cg, cb) = ((p >> 16) & 0xFF, (p >> 8) & 0xFF, p & 0xFF);
                    acc[0] += cr * cr;
                    acc[1] += cg * cg;
                    acc[2] += cb * cb;
                }
            }
            let i = r * GLOW_QW + qx;
            *out_r = (acc[0] as f32 * SCALE).max(*out_r * keep);
            gg[i] = (acc[1] as f32 * SCALE).max(gg[i] * keep);
            gb[i] = (acc[2] as f32 * SCALE).max(gb[i] * keep);
        }
    }
}

fn upsample_rows(planes: &[Vec<f32>; 3], amt: f32, first_row: usize, out: &mut [u32]) {
    let [pr, pg, pb] = planes;
    for (r, row) in out.chunks_mut(GLOW_W).enumerate() {
        let hy = first_row + r;
        let fy = ((hy as f32 + 0.5) * 0.5 - 0.5).max(0.0);
        let y0 = (fy as usize).min(GLOW_QH - 1);
        let y1 = (y0 + 1).min(GLOW_QH - 1);
        let wy = fy - y0 as f32;
        for (hx, o) in row.iter_mut().enumerate() {
            let fx = ((hx as f32 + 0.5) * 0.5 - 0.5).max(0.0);
            let x0 = (fx as usize).min(GLOW_QW - 1);
            let x1 = (x0 + 1).min(GLOW_QW - 1);
            let wx = fx - x0 as f32;
            let (a, b) = (y0 * GLOW_QW + x0, y0 * GLOW_QW + x1);
            let (c, d) = (y1 * GLOW_QW + x0, y1 * GLOW_QW + x1);
            let bil = |p: &[f32]| {
                let top = p[a] + (p[b] - p[a]) * wx;
                let bot = p[c] + (p[d] - p[c]) * wx;
                ((top + (bot - top) * wy) * amt).min(255.0) as u32
            };
            *o = (bil(pr) << 16) | (bil(pg) << 8) | bil(pb);
        }
    }
}

fn box_blur_h(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let norm = 1.0 / (2 * r + 1) as f32;
    for y in 0..h {
        let row = &src[y * w..(y + 1) * w];
        let out = &mut dst[y * w..(y + 1) * w];
        let at = |x: isize| row[x.clamp(0, w as isize - 1) as usize];
        let mut acc: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for (x, o) in out.iter_mut().enumerate() {
            *o = acc * norm;
            acc += at(x as isize + r as isize + 1) - at(x as isize - r as isize);
        }
    }
}

fn box_blur_v(src: &[f32], dst: &mut [f32], w: usize, h: usize, r: usize) {
    let norm = 1.0 / (2 * r + 1) as f32;
    for x in 0..w {
        let at = |y: isize| src[y.clamp(0, h as isize - 1) as usize * w + x];
        let mut acc: f32 = (-(r as isize)..=r as isize).map(at).sum();
        for y in 0..h {
            dst[y * w + x] = acc * norm;
            acc += at(y as isize + r as isize + 1) - at(y as isize - r as isize);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curvature_keeps_center_and_edge_midpoints() {
        let k = 0.1;
        assert_eq!(curve_point(k, 0.0, 0.0), (0.0, 0.0));
        // Middle of each edge maps to the source edge: nothing is cropped.
        let (u, v) = curve_point(k, 1.0, 0.0);
        assert!((u - 1.0).abs() < 1e-6 && v.abs() < 1e-6);
        // Output corners fall outside the source (bezel).
        let (u, v) = curve_point(k, 0.99, 0.99);
        assert!(u > 1.0 && v > 1.0);
        // Flat when curvature is off.
        assert_eq!(curve_point(0.0, 0.7, -0.3), (0.7, -0.3));
    }

    #[test]
    fn presets_cycle_and_label() {
        let mut s = CrtSettings::default();
        assert_eq!(s.label(), "OFF");
        s = s.cycled();
        assert_eq!(s.label(), "CLEAN");
        s = s.cycled();
        assert_eq!(s.label(), "ARCADE");
        s.set(CrtParam::Glow, 9);
        assert_eq!(s.label(), "CUSTOM");
        let off = s.cycled();
        assert!(!off.enabled);
        assert_eq!(off.glow, 9, "switching off keeps custom values");
    }

    #[test]
    fn prefs_round_trip() {
        let mut s = CrtSettings::preset(CrtPreset::Arcade);
        s.set(CrtParam::Mask, 7);
        let mut back = CrtSettings::default();
        for line in s.to_lines() {
            let (k, v) = line.split_once('=').unwrap();
            back.apply_pref(k, v);
        }
        assert_eq!(back, s);
        back.apply_pref("crt_glow", "99");
        assert_eq!(back.glow, LEVEL_MAX);
        back.apply_pref("crt_unknown", "3");
        back.apply_pref("crt_glow", "x");
        assert_eq!(back.glow, LEVEL_MAX);
    }

    #[test]
    fn flat_scanline_render_keeps_picture_and_darkens_gaps() {
        let mut src = vec![0u32; SCREEN_W * SCREEN_H];
        src.fill(0x808080);
        let s = CrtSettings {
            enabled: true,
            curvature: 0,
            scanlines: 10,
            glow: 0,
            mask: 0,
            vignette: 0,
            persistence: 0,
        };
        let mut crt = CrtRenderer::new();
        let out = crt.process(&src, &s, 2).to_vec();
        assert_eq!(crt.size(), (SCREEN_W * 2, SCREEN_H * 2));
        let w = SCREEN_W * 2;
        let lit = out[100 * w + 200] & 0xFF;
        let dark = out[101 * w + 200] & 0xFF;
        assert!(lit > 0x80, "lit line is brightened ({lit:#x})");
        assert!(dark < 0x60, "gap line is dark ({dark:#x})");
        // No bezel without curvature.
        assert_ne!(out[0], BEZEL);
        assert_ne!(out[out.len() - 1], BEZEL);
    }

    #[test]
    fn curved_render_has_bezel_corners_and_lit_center() {
        let src = vec![0xFFFFFFu32; SCREEN_W * SCREEN_H];
        let s = CrtSettings::preset(CrtPreset::Arcade);
        let mut crt = CrtRenderer::new();
        let out = crt.process(&src, &s, 1).to_vec();
        assert_eq!(out[0], BEZEL);
        assert_eq!(out[SCREEN_W - 1], BEZEL);
        let c = out[(SCREEN_H / 2) * SCREEN_W + SCREEN_W / 2];
        assert!((c & 0xFF) > 0xC0);
    }

    #[test]
    fn window_factor_choice() {
        assert_eq!(factor_for_window(960, 540), 1);
        assert_eq!(factor_for_window(1920, 1080), 2);
        assert_eq!(factor_for_window(3840, 2160), 2);
    }
}

#[cfg(test)]
mod bench {
    use super::*;

    /// `cargo test --release crt_frame_time -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn crt_frame_time() {
        let src: Vec<u32> = (0..SCREEN_W * SCREEN_H)
            .map(|i| (i as u32).wrapping_mul(2654435761) & 0xFFFFFF)
            .collect();
        let noglow = CrtSettings {
            glow: 0,
            ..CrtSettings::preset(CrtPreset::Arcade)
        };
        for (name, s) in [
            ("clean", CrtSettings::preset(CrtPreset::Clean)),
            ("arcade", CrtSettings::preset(CrtPreset::Arcade)),
            ("arcade-noglow", noglow),
        ] {
            for factor in [1, 2] {
                let mut crt = CrtRenderer::new();
                let t0 = std::time::Instant::now();
                crt.process(&src, &s, factor);
                let build = t0.elapsed();
                let n = 60;
                let t1 = std::time::Instant::now();
                for _ in 0..n {
                    std::hint::black_box(crt.process(&src, &s, factor));
                }
                let per = t1.elapsed() / n;
                println!("{name} {factor}x: table build {build:?}, frame {per:?}");
            }
        }
    }
}
