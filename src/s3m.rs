//! Scream Tracker 3 (.s3m) loader.
//!
//! S3M modules are converted into LoomTrak's XM-shaped [`Module`] on load, the
//! same way ProTracker MODs are (see `modfile.rs`). Saving afterwards writes
//! XM (or a `.loomtrak` project); the original file is never rewritten.
//!
//! Layout reference: the "FS3MTECH" description of the S3M format shipped with
//! Scream Tracker 3.2 (header at 0x00, "SCRM" at 0x2C, 16-byte parapointers,
//! packed 64-row patterns). No third-party source code is used.
//!
//! This file also holds the S3M/IT conversion helpers shared with `it.rs`
//! (effect translation, effect memory, channel panning, import notes).
//!
//! # What is approximated
//!
//! The replayer implements FastTracker II semantics, so some S3M/IT behaviour
//! can only be approximated:
//!
//! * **Effect memory.** ST3 keeps one shared "last parameter" per channel and
//!   IT keeps per-command memories (D/K/L share one, E/F share one, H/U share
//!   one), while XM's memories are per effect. Zero parameters (`D00`, `E00`,
//!   `J00`, `K00` ...) are therefore resolved *at load time*, walking each
//!   pattern channel top to bottom. Memory is reset at the start of every
//!   pattern because pattern play order is only known at run time; a zero
//!   parameter whose value comes from a previous pattern falls back to XM's
//!   own effect memory.
//! * **Fine slides inside combined effects.** `Kxy`/`Lxy` with a fine volume
//!   slide (`KxF`, `LFx`) become `400`/`300` plus a fine volume slide in the
//!   volume column (when the volume column is free).
//! * **Channel default panning.** XM has no per-channel pan; instead a sample's
//!   panning is applied whenever an instrument is triggered. The S3M/IT channel
//!   pan is reproduced by writing a volume-column `Px` (or an `8xx` effect when
//!   the volume column is busy) on every row that triggers an instrument
//!   without its own default pan. `Px` has 16 steps, and pan changes made by
//!   effects are tracked only within the same pattern.
//! * **Initial global volume** is written as a `Gxx` effect on row 0 of the
//!   first pattern in the order list (when an effect slot is free).
//! * **C2Spd / C5Speed** become an XM relative note + finetune (1/128 semitone).
//! * **Vibrato depth**: ST3's `Hxy` equals XM's `4xy`; fine vibrato `Uxy` is a
//!   quarter as deep and is rounded to the nearest `4xy` depth (minimum 1).
//! * **Fast volume slides** (ST3 3.00 / flag 0x40) are converted as ordinary
//!   slides that skip tick 0.
//! * Not representable and dropped (recorded in the import notes): Adlib/OPL
//!   instruments (kept as named, empty placeholders), S3M `SAx` stereo control,
//!   `S0x` filter, `SFx` funk repeat, `T` < 0x20, and packed (ADPCM) samples.

use crate::error::{format_err, Ft2Error, Result};
use crate::model::*;

// ---------------------------------------------------------------------------
// Shared byte helpers
// ---------------------------------------------------------------------------

fn eof(what: &str, off: usize) -> Ft2Error {
    Ft2Error::Format(format!(
        "unexpected end of file reading {what} at offset {off}"
    ))
}

pub(crate) fn rd_u8(d: &[u8], off: usize, what: &str) -> Result<u8> {
    d.get(off).copied().ok_or_else(|| eof(what, off))
}

pub(crate) fn rd_u16(d: &[u8], off: usize, what: &str) -> Result<u16> {
    let s = rd_slice(d, off, 2, what)?;
    Ok(u16::from_le_bytes([s[0], s[1]]))
}

pub(crate) fn rd_u32(d: &[u8], off: usize, what: &str) -> Result<u32> {
    let s = rd_slice(d, off, 4, what)?;
    Ok(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

pub(crate) fn rd_slice<'a>(d: &'a [u8], off: usize, len: usize, what: &str) -> Result<&'a [u8]> {
    let end = off.checked_add(len).ok_or_else(|| eof(what, off))?;
    d.get(off..end).ok_or_else(|| eof(what, off))
}

/// Decode a fixed-size, NUL-padded DOS name into printable ASCII.
pub(crate) fn decode_name(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let mut s = String::new();
    for &b in &bytes[..end] {
        if (0x20..=0x7E).contains(&b) {
            s.push(b as char);
        } else {
            s.push(' ');
        }
    }
    s.trim_end().to_string()
}

// ---------------------------------------------------------------------------
// Import notes (lossy-conversion report)
// ---------------------------------------------------------------------------

/// Collects de-duplicated notes about conversions that were lossy or ignored.
#[derive(Default, Debug)]
pub(crate) struct ImportNotes {
    items: Vec<(String, usize)>,
}

impl ImportNotes {
    pub(crate) fn add(&mut self, msg: impl Into<String>) {
        let msg = msg.into();
        if let Some(item) = self.items.iter_mut().find(|(m, _)| *m == msg) {
            item.1 += 1;
        } else {
            self.items.push((msg, 1));
        }
    }

    pub(crate) fn into_vec(self) -> Vec<String> {
        self.items
            .into_iter()
            .map(|(m, n)| if n > 1 { format!("{m} ({n}x)") } else { m })
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Shared sample helpers
// ---------------------------------------------------------------------------

/// Convert a sample's playback rate for the middle C (S3M C2Spd / IT C5Speed)
/// into an XM relative note and finetune (128 finetune units per semitone).
/// XM's C-4 with relative note 0 and finetune 0 plays at 8363 Hz.
pub(crate) fn rate_to_relnote(hz: u32) -> (i8, i8) {
    let hz = if hz == 0 { 8363 } else { hz };
    let semis = 12.0 * (hz as f64 / 8363.0).log2();
    let rel = semis.round();
    let fine = ((semis - rel) * 128.0).round().clamp(-128.0, 127.0);
    (rel.clamp(-96.0, 95.0) as i8, fine as i8)
}

/// Average left/right planes of a non-interleaved stereo sample into mono.
pub(crate) fn mixdown(left: Vec<f32>, right: &[f32]) -> Vec<f32> {
    left.iter()
        .zip(right.iter())
        .map(|(l, r)| (l + r) * 0.5)
        .collect()
}

// ---------------------------------------------------------------------------
// Effect conversion (shared by S3M and IT)
// ---------------------------------------------------------------------------

/// Which source format an effect comes from; the commands mostly share their
/// letters but differ in a few parameter scales.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Flavor {
    S3m,
    /// `old_effects` is IT's "Old Effects" song flag (ST3-compatible vibrato).
    It {
        old_effects: bool,
    },
}

/// Per-channel effect memory used to resolve zero parameters at load time.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct FxMemory {
    vol_slide: u8,
    porta: u8,
    arpeggio: u8,
    tremor: u8,
    vib_speed: u8,
    /// Vibrato depth in 1/8ths of an XM `4xy` depth step.
    vib_depth: u16,
    pan_slide: u8,
    gvol_slide: u8,
}

fn remember(param: u8, slot: &mut u8) -> u8 {
    if param != 0 {
        *slot = param;
    }
    *slot
}

/// Result of converting one S3M/IT effect.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FxOut {
    pub effect: u8,
    pub param: u8,
    /// Optional XM volume-column byte to add when the volume column is free.
    pub vol: u8,
}

impl FxOut {
    fn fx(effect: u8, param: u8) -> Self {
        FxOut {
            effect,
            param,
            vol: 0,
        }
    }

    fn none() -> Self {
        FxOut::default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Slide {
    None,
    Up(u8),
    Down(u8),
    FineUp(u8),
    FineDown(u8),
}

/// Classify an ST3/IT `Dxy`-style slide parameter.
/// `DxF` (x != 0) is a fine slide up, `DFy` (y != 0) a fine slide down,
/// `Dx0` slides up, `D0y` slides down; both nibbles set (neither F) is treated
/// like ST3 does, as a slide down by `y`.
fn classify_slide(p: u8) -> Slide {
    let hi = p >> 4;
    let lo = p & 0x0F;
    if p == 0 {
        Slide::None
    } else if lo == 0x0F && hi != 0 {
        Slide::FineUp(hi)
    } else if hi == 0x0F && lo != 0 {
        Slide::FineDown(lo)
    } else if lo == 0 {
        Slide::Up(hi)
    } else {
        Slide::Down(lo)
    }
}

/// XM effect + optional volume column for a volume slide (`D`, or the slide
/// half of `K`/`L`). `combined` is the XM effect for K (6) / L (5); its fine
/// variants use `continuation` (vibrato 400 / tone porta 300).
fn vol_slide_out(p: u8, combined: Option<(u8, u8)>) -> FxOut {
    let s = classify_slide(p);
    match combined {
        None => match s {
            Slide::None => FxOut::fx(FX_VOLUME_SLIDE, 0),
            Slide::Up(x) => FxOut::fx(FX_VOLUME_SLIDE, x << 4),
            Slide::Down(x) => FxOut::fx(FX_VOLUME_SLIDE, x),
            Slide::FineUp(x) => FxOut::fx(FX_EXTENDED, 0xA0 | x),
            Slide::FineDown(x) => FxOut::fx(FX_EXTENDED, 0xB0 | x),
        },
        Some((xm, cont)) => match s {
            Slide::None => FxOut::fx(xm, 0),
            Slide::Up(x) => FxOut::fx(xm, x << 4),
            Slide::Down(x) => FxOut::fx(xm, x),
            Slide::FineUp(x) => FxOut {
                effect: cont,
                param: 0,
                vol: 0x90 | x,
            },
            Slide::FineDown(x) => FxOut {
                effect: cont,
                param: 0,
                vol: 0x80 | x,
            },
        },
    }
}

fn porta_out(p: u8, up: bool) -> FxOut {
    let (coarse, fine_sub, xfine_sub) = if up {
        (FX_PORTA_UP, 0x10, 0x10)
    } else {
        (FX_PORTA_DOWN, 0x20, 0x20)
    };
    if p >= 0xF0 {
        FxOut::fx(FX_EXTENDED, fine_sub | (p & 0x0F))
    } else if p >= 0xE0 {
        FxOut::fx(FX_EXTRA_FINE_PORTA, xfine_sub | (p & 0x0F))
    } else {
        FxOut::fx(coarse, p)
    }
}

/// Encode a row number as the BCD byte XM's `Dxx` pattern break uses.
fn row_to_bcd(row: u32) -> u8 {
    if row > 99 {
        0
    } else {
        (((row / 10) << 4) | (row % 10)) as u8
    }
}

/// Convert one S3M/IT effect command (`cmd` 1 = 'A' ... 26 = 'Z') into an XM
/// effect. Zero parameters are resolved against `mem` where XM's own effect
/// memory would behave differently.
pub(crate) fn convert_effect(
    flavor: Flavor,
    cmd: u8,
    param: u8,
    mem: &mut FxMemory,
    notes: &mut ImportNotes,
) -> FxOut {
    let it = matches!(flavor, Flavor::It { .. });
    let letter = if (1..=26).contains(&cmd) {
        (b'A' + cmd - 1) as char
    } else {
        '?'
    };
    match letter {
        // Axx: set speed.
        'A' => {
            if param == 0 {
                FxOut::none()
            } else {
                FxOut::fx(FX_SET_SPEED, param.min(31))
            }
        }
        // Bxx: position jump.
        'B' => FxOut::fx(FX_POSITION_JUMP, param),
        // Cxx: pattern break. S3M stores the row as BCD, IT as a plain number.
        'C' => {
            let row = if it {
                param as u32
            } else {
                (param >> 4) as u32 * 10 + (param & 0x0F) as u32
            };
            if row > 63 {
                notes.add("pattern break to a row beyond 63 became a break to row 0");
            }
            FxOut::fx(FX_PATTERN_BREAK, row_to_bcd(row))
        }
        'D' => {
            let p = remember(param, &mut mem.vol_slide);
            vol_slide_out(p, None)
        }
        'E' | 'F' => {
            let p = remember(param, &mut mem.porta);
            porta_out(p, letter == 'F')
        }
        'G' => FxOut::fx(FX_TONE_PORTA, param),
        'H' | 'U' => {
            let fine = letter == 'U';
            // Depth in 1/8 of an XM/ST3 4xy depth step.
            let unit: u16 = match (flavor, fine) {
                (Flavor::S3m, false) | (Flavor::It { old_effects: true }, false) => 8,
                (Flavor::S3m, true) | (Flavor::It { old_effects: true }, true) => 2,
                // IT's default ("new effects") vibrato is half as deep.
                (Flavor::It { old_effects: false }, false) => 4,
                (Flavor::It { old_effects: false }, true) => 1,
            };
            let speed = param >> 4;
            let depth = param & 0x0F;
            if speed != 0 {
                mem.vib_speed = speed;
            }
            if depth != 0 {
                mem.vib_depth = depth as u16 * unit;
            }
            let d = if mem.vib_depth == 0 {
                0
            } else {
                ((mem.vib_depth + 4) / 8).clamp(1, 15) as u8
            };
            FxOut::fx(FX_VIBRATO, (mem.vib_speed << 4) | d)
        }
        // Ixy: tremor, on x ticks / off y ticks. XM Txy is on x+1 / off y+1.
        'I' => {
            let p = remember(param, &mut mem.tremor);
            if p == 0 {
                FxOut::fx(FX_TREMOR, 0)
            } else {
                let on = (p >> 4).max(1) - 1;
                let off = (p & 0x0F).max(1) - 1;
                FxOut::fx(FX_TREMOR, (on << 4) | off)
            }
        }
        // Jxy: arpeggio (J00 repeats the previous arpeggio).
        'J' => {
            let p = remember(param, &mut mem.arpeggio);
            if p == 0 {
                FxOut::none()
            } else {
                FxOut::fx(FX_ARPEGGIO, p)
            }
        }
        'K' => {
            let p = remember(param, &mut mem.vol_slide);
            vol_slide_out(p, Some((FX_VIBRATO_VOL_SLIDE, FX_VIBRATO)))
        }
        'L' => {
            let p = remember(param, &mut mem.vol_slide);
            vol_slide_out(p, Some((FX_TONE_PORTA_VOL_SLIDE, FX_TONE_PORTA)))
        }
        'M' | 'N' if it => {
            notes.add("channel volume commands (Mxx/Nxy) are not supported and were dropped");
            FxOut::none()
        }
        'O' => FxOut::fx(FX_SAMPLE_OFFSET, param),
        // Pxy: IT panning slide (x = left, y = right). XM Pxy is x = right, y = left.
        'P' if it => {
            let p = remember(param, &mut mem.pan_slide);
            match classify_slide(p) {
                Slide::None => FxOut::fx(FX_PANNING_SLIDE, 0),
                Slide::Up(x) => FxOut::fx(FX_PANNING_SLIDE, (x * 4).min(15)),
                Slide::Down(y) => FxOut::fx(FX_PANNING_SLIDE, (y * 4).min(15) << 4),
                Slide::FineUp(_) | Slide::FineDown(_) => {
                    notes.add("fine panning slides (PFx/PxF) were dropped");
                    FxOut::none()
                }
            }
        }
        // Qxy: retrigger with volume change; same layout as XM Rxy.
        'Q' => FxOut::fx(FX_MULTI_RETRIG, param),
        'R' => FxOut::fx(FX_TREMOLO, param),
        'S' => convert_s_command(flavor, param, notes),
        'T' => {
            if param >= 0x20 {
                FxOut::fx(FX_SET_SPEED, param)
            } else {
                if it && param != 0 {
                    notes.add("tempo slides (T0x/T1x) were dropped");
                }
                FxOut::none()
            }
        }
        'V' => {
            let v = if it {
                param.min(128) / 2
            } else {
                param.min(64)
            };
            FxOut::fx(FX_SET_GLOBAL_VOLUME, v)
        }
        // Wxy: IT global volume slide (0..128 scale) -> XM Hxy (0..64).
        'W' if it => {
            let p = remember(param, &mut mem.gvol_slide);
            match classify_slide(p) {
                Slide::None => FxOut::fx(FX_GLOBAL_VOLUME_SLIDE, 0),
                Slide::Up(x) => FxOut::fx(FX_GLOBAL_VOLUME_SLIDE, (x / 2).max(1) << 4),
                Slide::Down(y) => FxOut::fx(FX_GLOBAL_VOLUME_SLIDE, (y / 2).max(1)),
                Slide::FineUp(_) | Slide::FineDown(_) => {
                    notes.add("fine global volume slides (WxF/WFx) were dropped");
                    FxOut::none()
                }
            }
        }
        // Xxx: set panning. IT uses 00..FF; S3M (DMP) uses 00..80, A4 = surround.
        'X' => {
            if it {
                FxOut::fx(FX_SET_PANNING, param)
            } else if param > 0x80 {
                FxOut::fx(FX_SET_PANNING, 0x80)
            } else {
                FxOut::fx(FX_SET_PANNING, (param as u16 * 2).min(255) as u8)
            }
        }
        'Y' if it => {
            notes.add("panbrello (Yxy) is not supported and was dropped");
            FxOut::none()
        }
        'Z' if it => {
            notes.add("MIDI macros / filters (Zxx) are not supported and were dropped");
            FxOut::none()
        }
        _ => {
            if cmd != 0 {
                notes.add(format!("unsupported effect '{letter}' was dropped"));
            }
            FxOut::none()
        }
    }
}

fn convert_s_command(flavor: Flavor, param: u8, notes: &mut ImportNotes) -> FxOut {
    let it = matches!(flavor, Flavor::It { .. });
    let x = param & 0x0F;
    match param >> 4 {
        0x0 => FxOut::none(), // S0x: Amiga filter / S00 memory
        0x1 => FxOut::fx(FX_EXTENDED, 0x30 | x),
        0x2 => FxOut::fx(FX_EXTENDED, 0x50 | x),
        0x3 => FxOut::fx(FX_EXTENDED, 0x40 | (x & 0x07)),
        0x4 => FxOut::fx(FX_EXTENDED, 0x70 | (x & 0x07)),
        0x8 => FxOut::fx(FX_SET_PANNING, x * 17),
        0xB => FxOut::fx(FX_EXTENDED, 0x60 | x),
        0xC => FxOut::fx(FX_EXTENDED, 0xC0 | x),
        0xD => FxOut::fx(FX_EXTENDED, 0xD0 | x),
        0xE => FxOut::fx(FX_EXTENDED, 0xE0 | x),
        0xA if !it => FxOut::none(), // S3M SAx: old stereo control
        0x5 if it => {
            notes.add("panbrello waveform (S5x) was dropped");
            FxOut::none()
        }
        0x6 if it => {
            notes.add("fine pattern delay (S6x) was dropped");
            FxOut::none()
        }
        0x7 if it => {
            notes.add("NNA / envelope control commands (S7x) were dropped");
            FxOut::none()
        }
        0x9 if it => {
            notes.add("sound control (S9x, e.g. surround) was dropped");
            FxOut::none()
        }
        0xA => {
            notes.add("high sample offset (SAx) was dropped");
            FxOut::none()
        }
        _ => {
            notes.add(format!("unsupported effect S{:X}x was dropped", param >> 4));
            FxOut::none()
        }
    }
}

// ---------------------------------------------------------------------------
// Pattern assembly (shared)
// ---------------------------------------------------------------------------

/// Marker used in [`SrcCell::note`] for a note cut (S3M/IT `^^^`).
pub(crate) const SRC_NOTE_CUT: u8 = 0xFE;

/// One decoded pattern cell before effect conversion.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct SrcCell {
    /// 0 = none, 1..=96 XM note, 97 = key off, [`SRC_NOTE_CUT`] = note cut.
    pub note: u8,
    pub instrument: u8,
    /// XM volume-column byte (0 = empty).
    pub volume: u8,
    /// An IT volume-column command that needs the effect column
    /// (pitch slide / tone portamento): effect, param.
    pub vol_effect: Option<(u8, u8)>,
    /// Volume-column fallback when `vol_effect` cannot use the effect column.
    pub vol_effect_fallback: u8,
    /// Source effect command (1 = 'A') and parameter.
    pub cmd: u8,
    pub param: u8,
}

/// Convert a decoded pattern (row-major, `channels` wide) into an XM pattern.
pub(crate) fn build_pattern(
    flavor: Flavor,
    rows: usize,
    channels: usize,
    cells: &[SrcCell],
    notes: &mut ImportNotes,
) -> Pattern {
    let mut pat = Pattern::new(rows, channels);
    let mut mem = vec![FxMemory::default(); channels];
    for row in 0..rows {
        for (ch, mem) in mem.iter_mut().enumerate() {
            let Some(src) = cells.get(row * channels + ch) else {
                continue;
            };
            let fx = convert_effect(flavor, src.cmd, src.param, mem, notes);
            let mut cell = Cell {
                note: src.note,
                instrument: src.instrument,
                volume: src.volume,
                effect: fx.effect,
                param: fx.param,
            };
            if let Some((e, p)) = src.vol_effect {
                if !cell.has_effect() {
                    cell.effect = e;
                    cell.param = p;
                } else if src.vol_effect_fallback != 0 {
                    cell.volume = src.vol_effect_fallback;
                } else {
                    notes.add("volume-column pitch slides next to another effect were dropped");
                }
            }
            if fx.vol != 0 {
                if cell.volume == 0 {
                    cell.volume = fx.vol;
                } else {
                    notes.add("fine volume slides in K/L effects next to a volume were dropped");
                }
            }
            if cell.note == SRC_NOTE_CUT {
                // XM has no note-cut note: use EC0, else volume 0, else key off.
                if !cell.has_effect() {
                    cell.note = 0;
                    cell.effect = FX_EXTENDED;
                    cell.param = 0xC0;
                } else if cell.volume == 0 {
                    cell.note = 0;
                    cell.volume = 0x10;
                } else {
                    cell.note = NOTE_OFF;
                }
            }
            pat.set(row, ch, channels, cell);
        }
    }
    pat
}

/// Reproduce S3M/IT per-channel default panning (see the module docs).
/// `default_pan` is per XM channel (0..=255); `own_pan[i]` is true when XM
/// instrument `i + 1` carries its own default panning.
pub(crate) fn apply_channel_panning(module: &mut Module, default_pan: &[u8], own_pan: &[bool]) {
    let channels = module.channels;
    if default_pan.iter().all(|&p| p >> 4 == 8) {
        return;
    }
    for pat in &mut module.patterns {
        for (ch, &start_pan) in default_pan.iter().enumerate().take(channels) {
            let mut cur = start_pan;
            for row in 0..pat.rows {
                let Some(cell) = pat.get_mut(row, ch, channels) else {
                    continue;
                };
                let explicit_vol_pan = cell.volume & 0xF0 == 0xC0;
                let explicit_fx_pan = cell.effect == FX_SET_PANNING;
                let needs = cell.instrument != 0
                    && !own_pan
                        .get(cell.instrument as usize - 1)
                        .copied()
                        .unwrap_or(false)
                    && cell.note != NOTE_OFF
                    && cur >> 4 != 8
                    && !explicit_vol_pan
                    && !explicit_fx_pan;
                if needs {
                    if cell.volume == 0 {
                        cell.volume = 0xC0 | (cur >> 4);
                    } else if !cell.has_effect() {
                        cell.effect = FX_SET_PANNING;
                        cell.param = cur;
                    }
                }
                if cell.volume & 0xF0 == 0xC0 {
                    cur = (cell.volume & 0x0F) << 4;
                }
                if cell.effect == FX_SET_PANNING {
                    cur = cell.param;
                }
            }
        }
    }
}

/// Place the song's initial global volume (0..=64) as `Gxx` on row 0 of the
/// first pattern in the order list.
pub(crate) fn apply_initial_global_volume(module: &mut Module, gv: u8, notes: &mut ImportNotes) {
    if gv >= 64 {
        return;
    }
    let channels = module.channels;
    let first = module.orders.first().copied().unwrap_or(0) as usize;
    let Some(pat) = module.patterns.get_mut(first) else {
        return;
    };
    for ch in 0..channels {
        if let Some(cell) = pat.get_mut(0, ch, channels) {
            if !cell.has_effect() {
                cell.effect = FX_SET_GLOBAL_VOLUME;
                cell.param = gv;
                notes.add(format!(
                    "initial global volume {gv}/64 was written as G{gv:02X} on row 0 of the first pattern"
                ));
                return;
            }
        }
    }
    notes.add(format!(
        "initial global volume {gv}/64 could not be placed (no free effect slot on the first row)"
    ));
}

/// Order list: skip 254 ("+++") markers and stop at 255 ("---").
pub(crate) fn read_orders(raw: &[u8]) -> Vec<u16> {
    raw.iter()
        .take_while(|&&o| o != 255)
        .filter(|&&o| o != 254)
        .map(|&o| o as u16)
        .collect()
}

/// XM-friendly channel count: at least 2 and even (FT2 only edits even counts).
pub(crate) fn xm_channel_count(used: usize) -> usize {
    let c = used.clamp(2, MAX_CHANNELS);
    (c + (c & 1)).min(MAX_CHANNELS)
}

// ---------------------------------------------------------------------------
// S3M loader
// ---------------------------------------------------------------------------

const S3M_HEADER_SIZE: usize = 0x60;

struct S3mRaw {
    rows: [[SrcRaw; 32]; 64],
}

#[derive(Clone, Copy, Default)]
struct SrcRaw {
    note: u8,
    instrument: u8,
    volume: Option<u8>,
    cmd: u8,
    param: u8,
    present: bool,
}

/// Is `data` an S3M module ("SCRM" at offset 0x2C)?
pub fn is_s3m_data(data: &[u8]) -> bool {
    data.len() >= 0x30 && &data[0x2C..0x30] == b"SCRM"
}

/// Parse an S3M module from bytes.
pub fn parse_s3m(data: &[u8]) -> Result<Module> {
    parse_s3m_with_notes(data).map(|(m, _)| m)
}

fn decode_s3m_pattern(data: &[u8], off: usize) -> Result<Box<S3mRaw>> {
    let mut raw = Box::new(S3mRaw {
        rows: [[SrcRaw::default(); 32]; 64],
    });
    // The first word is the packed length; parse strictly against the file
    // end rather than trusting it (some trackers wrote it inaccurately).
    let _packed_len = rd_u16(data, off, "pattern length")?;
    let mut pos = off + 2;
    for row in raw.rows.iter_mut() {
        loop {
            let what = rd_u8(data, pos, "pattern data")?;
            pos += 1;
            if what == 0 {
                break;
            }
            let cell = &mut row[(what & 31) as usize];
            cell.present = true;
            if what & 0x20 != 0 {
                cell.note = rd_u8(data, pos, "pattern data")?;
                cell.instrument = rd_u8(data, pos + 1, "pattern data")?;
                pos += 2;
            } else {
                cell.note = 255;
            }
            if what & 0x40 != 0 {
                cell.volume = Some(rd_u8(data, pos, "pattern data")?);
                pos += 1;
            }
            if what & 0x80 != 0 {
                cell.cmd = rd_u8(data, pos, "pattern data")?;
                cell.param = rd_u8(data, pos + 1, "pattern data")?;
                pos += 2;
            }
        }
    }
    Ok(raw)
}

fn s3m_note(n: u8, notes: &mut ImportNotes) -> u8 {
    match n {
        255 => 0,
        254 => SRC_NOTE_CUT,
        _ => {
            let oct = (n >> 4) as u32;
            let semi = (n & 0x0F) as u32;
            if semi > 11 {
                notes.add("invalid notes were dropped");
                return 0;
            }
            let xm = oct * 12 + semi + 1;
            if (1..=96).contains(&xm) {
                xm as u8
            } else {
                notes.add("notes outside C-0..B-7 were dropped");
                0
            }
        }
    }
}

fn parse_s3m_instrument(
    data: &[u8],
    off: usize,
    signed: bool,
    notes: &mut ImportNotes,
) -> Result<Instrument> {
    let h = rd_slice(data, off, 0x50, "instrument header")?;
    let kind = h[0];
    let name = decode_name(&h[0x30..0x4C]);
    let mut ins = Instrument {
        name: name.clone(),
        ..Instrument::default()
    };
    if kind >= 2 {
        notes
            .add("Adlib (OPL FM) instruments cannot be played; empty named placeholders were kept");
        return Ok(ins);
    }
    if kind != 1 {
        return Ok(ins);
    }
    let ptr = ((h[0x0D] as usize) << 16 | u16::from_le_bytes([h[0x0E], h[0x0F]]) as usize) * 16;
    let mut length = u32::from_le_bytes([h[0x10], h[0x11], h[0x12], h[0x13]]) as usize;
    let loop_begin = u32::from_le_bytes([h[0x14], h[0x15], h[0x16], h[0x17]]) as usize;
    let loop_end = u32::from_le_bytes([h[0x18], h[0x19], h[0x1A], h[0x1B]]) as usize;
    let volume = h[0x1C].min(64);
    let pack = h[0x1E];
    let flags = h[0x1F];
    let c2spd = u32::from_le_bytes([h[0x20], h[0x21], h[0x22], h[0x23]]);
    let sixteen = flags & 4 != 0;
    let stereo = flags & 2 != 0;
    let (rel_note, finetune) = rate_to_relnote(c2spd);

    let mut sample = Sample {
        name,
        volume,
        finetune,
        rel_note,
        bits: if sixteen { 16 } else { 8 },
        ..Sample::default()
    };
    if pack != 0 {
        notes.add("packed (ADPCM) S3M samples are not supported and were left empty");
    } else if length > 0 && ptr > 0 {
        let bps = if sixteen { 2 } else { 1 };
        let mut plane = length
            .checked_mul(bps)
            .ok_or_else(|| Ft2Error::Format("sample length overflow".into()))?;
        let mut stereo = stereo;
        let mut total = plane
            .checked_mul(if stereo { 2 } else { 1 })
            .ok_or_else(|| Ft2Error::Format("sample length overflow".into()))?;
        // A sample cut off by the end of the file is shortened to the data
        // that is there (as other players do) instead of failing the song.
        let avail = data.len().saturating_sub(ptr);
        if avail < total {
            notes.add("samples cut short by the end of the file were shortened");
            stereo = false;
            length = length.min(avail / bps);
            plane = length * bps;
            total = plane;
        }
        let bytes = rd_slice(data, ptr, total, "sample data")?;
        let decode = |b: &[u8]| -> Vec<f32> {
            if sixteen {
                b.chunks_exact(2)
                    .map(|c| {
                        let mut v = u16::from_le_bytes([c[0], c[1]]);
                        if !signed {
                            v ^= 0x8000;
                        }
                        v as i16 as f32 / 32768.0
                    })
                    .collect()
            } else {
                b.iter()
                    .map(|&v| {
                        let v = if signed { v } else { v ^ 0x80 };
                        v as i8 as f32 / 128.0
                    })
                    .collect()
            }
        };
        let left = decode(&bytes[..plane]);
        sample.data = if stereo {
            notes.add("stereo samples were mixed down to mono");
            mixdown(left, &decode(&bytes[plane..]))
        } else {
            left
        };
        if sample.data.len() > MAX_SAMPLE_FRAMES {
            notes.add("samples longer than 131070 frames were truncated");
        }
        if flags & 1 != 0 && loop_end > loop_begin && loop_begin < length {
            sample.loop_start = loop_begin as u32;
            sample.loop_length = (loop_end.min(length) - loop_begin) as u32;
            sample.loop_type = LoopType::Forward;
        }
    }
    ins.samples.push(sample);
    Ok(ins)
}

/// Parse an S3M module and also return notes about lossy conversions.
pub fn parse_s3m_with_notes(data: &[u8]) -> Result<(Module, Vec<String>)> {
    if !is_s3m_data(data) || data.len() < S3M_HEADER_SIZE {
        return format_err("not a Scream Tracker 3 module (missing SCRM signature)");
    }
    let mut notes = ImportNotes::default();
    let name = decode_name(&data[0..28]);
    let ord_num = rd_u16(data, 0x20, "header")? as usize;
    let ins_num = rd_u16(data, 0x22, "header")? as usize;
    let pat_num = rd_u16(data, 0x24, "header")? as usize;
    let flags = rd_u16(data, 0x26, "header")?;
    let cwt = rd_u16(data, 0x28, "header")?;
    let ffi = rd_u16(data, 0x2A, "header")?;
    let global_vol = data[0x30];
    let init_speed = data[0x31];
    let init_tempo = data[0x32];
    let master_vol = data[0x33];
    let pan_flag = data[0x35];
    let chan_settings: [u8; 32] = data[0x40..0x60].try_into().expect("32 bytes");
    if ins_num > 255 || pat_num > 256 || ord_num > 256 {
        return format_err("S3M header counts out of range");
    }
    let signed = ffi == 1;
    let stereo = master_vol & 0x80 != 0;
    if flags & 0x40 != 0 || cwt == 0x1300 {
        notes.add("fast volume slides (ST3 3.00) were converted as normal slides");
    }

    let mut pos = S3M_HEADER_SIZE;
    let raw_orders = rd_slice(data, pos, ord_num, "order list")?;
    pos += ord_num;
    let mut ins_ptrs = Vec::with_capacity(ins_num);
    for i in 0..ins_num {
        ins_ptrs.push(rd_u16(data, pos + i * 2, "instrument pointers")? as usize * 16);
    }
    pos += ins_num * 2;
    let mut pat_ptrs = Vec::with_capacity(pat_num);
    for i in 0..pat_num {
        pat_ptrs.push(rd_u16(data, pos + i * 2, "pattern pointers")? as usize * 16);
    }
    pos += pat_num * 2;
    let pan_table = if pan_flag == 252 {
        Some(rd_slice(data, pos, 32, "channel pan table")?)
    } else {
        None
    };

    // ---- Orders ---------------------------------------------------------
    let orders = read_orders(raw_orders);
    let max_order_pat = orders.iter().copied().max().map(|m| m as usize + 1);
    let pattern_count = pat_num
        .max(max_order_pat.unwrap_or(0))
        .clamp(1, MAX_PATTERNS);
    if orders.iter().any(|&o| o as usize >= pat_num) {
        notes.add("orders referencing missing patterns play empty patterns");
    }

    // ---- Patterns (raw) -------------------------------------------------
    let mut raw_patterns: Vec<Option<Box<S3mRaw>>> = Vec::with_capacity(pattern_count);
    for p in 0..pattern_count {
        let ptr = pat_ptrs.get(p).copied().unwrap_or(0);
        raw_patterns.push(if ptr == 0 {
            None
        } else {
            Some(decode_s3m_pattern(data, ptr)?)
        });
    }

    // ---- Channel map: enabled channels that carry data ------------------
    let mut used = [false; 32];
    for raw in raw_patterns.iter().flatten() {
        for row in raw.rows.iter() {
            for (ch, c) in row.iter().enumerate() {
                if c.present {
                    used[ch] = true;
                }
            }
        }
    }
    let mut src_channels = Vec::new();
    let mut dropped_disabled = false;
    for ch in 0..32 {
        let enabled = chan_settings[ch] < 128;
        if enabled && used[ch] {
            src_channels.push(ch);
        } else if !enabled && used[ch] {
            dropped_disabled = true;
        }
    }
    if dropped_disabled {
        notes.add("pattern data on disabled channels was dropped");
    }
    if src_channels.is_empty() {
        src_channels.extend((0..32).filter(|&ch| chan_settings[ch] < 128).take(4));
    }
    let channels = xm_channel_count(src_channels.len());
    let mut default_pan = vec![128u8; channels];
    for (xm_ch, &ch) in src_channels.iter().enumerate() {
        let setting = chan_settings[ch];
        let mut pan = match setting {
            0..=7 => 0x3 * 17,
            8..=15 => 0xC * 17,
            _ => 128,
        };
        if let Some(t) = pan_table {
            if t[ch] & 0x20 != 0 {
                pan = (t[ch] & 0x0F) * 17;
            }
        }
        default_pan[xm_ch] = if stereo { pan } else { 128 };
    }

    // ---- Pattern conversion ---------------------------------------------
    let mut patterns = Vec::with_capacity(pattern_count);
    for raw in &raw_patterns {
        let mut cells = vec![SrcCell::default(); 64 * channels];
        if let Some(raw) = raw {
            for (row, src_row) in raw.rows.iter().enumerate() {
                for (xm_ch, &ch) in src_channels.iter().enumerate() {
                    let r = src_row[ch];
                    if !r.present {
                        continue;
                    }
                    cells[row * channels + xm_ch] = SrcCell {
                        note: s3m_note(r.note, &mut notes),
                        instrument: if r.instrument as usize <= MAX_INSTRUMENTS {
                            r.instrument
                        } else {
                            0
                        },
                        volume: r.volume.map(|v| 0x10 + v.min(64)).unwrap_or(0),
                        vol_effect: None,
                        vol_effect_fallback: 0,
                        cmd: r.cmd,
                        param: r.param,
                    };
                }
            }
        }
        patterns.push(build_pattern(Flavor::S3m, 64, channels, &cells, &mut notes));
    }

    // ---- Instruments ----------------------------------------------------
    let mut module = Module::new(channels);
    if ins_num > MAX_INSTRUMENTS {
        notes.add("instruments beyond 128 were dropped");
    }
    for (i, &ptr) in ins_ptrs.iter().enumerate().take(MAX_INSTRUMENTS) {
        if ptr == 0 {
            continue;
        }
        module.instruments[i] = parse_s3m_instrument(data, ptr, signed, &mut notes)?;
    }

    module.name = name;
    module.tracker = "S3M import".into();
    module.orders = orders
        .into_iter()
        .filter(|&o| (o as usize) < pattern_count)
        .collect();
    module.restart_pos = 0;
    module.patterns = patterns;
    module.set_linear(false);
    module.speed = if init_speed == 0 || init_speed == 255 {
        6
    } else {
        init_speed as u16
    };
    module.bpm = if init_tempo < 33 {
        125
    } else {
        init_tempo as u16
    };
    if module.speed > MAX_SPEED {
        notes.add("initial speed above 31 was clamped");
    }
    module.sanitize();

    apply_channel_panning(&mut module, &default_pan, &[false; MAX_INSTRUMENTS]);
    let gv = if global_vol == 0 {
        notes.add("initial global volume 0 was treated as 64");
        64
    } else {
        global_vol.min(64)
    };
    apply_initial_global_volume(&mut module, gv, &mut notes);
    module.modified = false;
    Ok((module, notes.into_vec()))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// Builder for small synthetic S3M files.
    pub(crate) struct S3mBuilder {
        pub orders: Vec<u8>,
        pub chan_settings: [u8; 32],
        pub pan_table: Option<[u8; 32]>,
        pub instruments: Vec<Vec<u8>>, // 80-byte headers (pointer patched later)
        pub sample_data: Vec<Vec<u8>>,
        pub patterns: Vec<Vec<u8>>, // packed data without the length word
        pub signed: bool,
        pub global_vol: u8,
        pub speed: u8,
        pub tempo: u8,
        pub stereo: bool,
    }

    impl S3mBuilder {
        pub(crate) fn new() -> Self {
            let mut chan = [255u8; 32];
            for (i, c) in chan.iter_mut().enumerate().take(16) {
                *c = if i % 2 == 0 {
                    i as u8 / 2
                } else {
                    8 + i as u8 / 2
                };
            }
            S3mBuilder {
                orders: Vec::new(),
                chan_settings: chan,
                pan_table: None,
                instruments: Vec::new(),
                sample_data: Vec::new(),
                patterns: Vec::new(),
                signed: false,
                global_vol: 64,
                speed: 6,
                tempo: 125,
                stereo: true,
            }
        }

        /// Add a PCM instrument. `pcm` is the raw sample bytes as stored.
        #[allow(clippy::too_many_arguments)]
        pub(crate) fn pcm(
            &mut self,
            name: &str,
            frames: u32,
            pcm: Vec<u8>,
            flags: u8,
            loop_range: (u32, u32),
            volume: u8,
            c2spd: u32,
        ) {
            let mut h = vec![0u8; 0x50];
            h[0] = 1;
            h[0x10..0x14].copy_from_slice(&frames.to_le_bytes());
            h[0x14..0x18].copy_from_slice(&loop_range.0.to_le_bytes());
            h[0x18..0x1C].copy_from_slice(&loop_range.1.to_le_bytes());
            h[0x1C] = volume;
            h[0x1F] = flags;
            h[0x20..0x24].copy_from_slice(&c2spd.to_le_bytes());
            h[0x30..0x30 + name.len()].copy_from_slice(name.as_bytes());
            h[0x4C..0x50].copy_from_slice(b"SCRS");
            self.instruments.push(h);
            self.sample_data.push(pcm);
        }

        pub(crate) fn adlib(&mut self, name: &str) {
            let mut h = vec![0u8; 0x50];
            h[0] = 2;
            h[0x30..0x30 + name.len()].copy_from_slice(name.as_bytes());
            h[0x4C..0x50].copy_from_slice(b"SCRI");
            self.instruments.push(h);
            self.sample_data.push(Vec::new());
        }

        pub(crate) fn build(&self) -> Vec<u8> {
            let mut out = vec![0u8; 0x60];
            out[..9].copy_from_slice(b"Test S3M!");
            out[0x1C] = 0x1A;
            out[0x1D] = 16;
            let ins_num = self.instruments.len();
            let pat_num = self.patterns.len();
            out[0x20..0x22].copy_from_slice(&(self.orders.len() as u16).to_le_bytes());
            out[0x22..0x24].copy_from_slice(&(ins_num as u16).to_le_bytes());
            out[0x24..0x26].copy_from_slice(&(pat_num as u16).to_le_bytes());
            out[0x28..0x2A].copy_from_slice(&0x1320u16.to_le_bytes());
            out[0x2A..0x2C].copy_from_slice(&(if self.signed { 1u16 } else { 2 }).to_le_bytes());
            out[0x2C..0x30].copy_from_slice(b"SCRM");
            out[0x30] = self.global_vol;
            out[0x31] = self.speed;
            out[0x32] = self.tempo;
            out[0x33] = if self.stereo { 0xB0 } else { 0x30 };
            out[0x35] = if self.pan_table.is_some() { 252 } else { 0 };
            out[0x40..0x60].copy_from_slice(&self.chan_settings);
            out.extend_from_slice(&self.orders);
            let ins_ptr_pos = out.len();
            out.resize(out.len() + ins_num * 2 + pat_num * 2, 0);
            if let Some(t) = self.pan_table {
                out.extend_from_slice(&t);
            }
            let align = |v: &mut Vec<u8>| {
                while v.len() % 16 != 0 {
                    v.push(0);
                }
            };
            // Instrument headers.
            let mut hdr_pos = Vec::new();
            for h in &self.instruments {
                align(&mut out);
                hdr_pos.push(out.len());
                let para = (out.len() / 16) as u16;
                out[ins_ptr_pos + hdr_pos.len() * 2 - 2..ins_ptr_pos + hdr_pos.len() * 2]
                    .copy_from_slice(&para.to_le_bytes());
                out.extend_from_slice(h);
            }
            // Patterns.
            for (i, p) in self.patterns.iter().enumerate() {
                align(&mut out);
                let para = (out.len() / 16) as u16;
                let at = ins_ptr_pos + ins_num * 2 + i * 2;
                out[at..at + 2].copy_from_slice(&para.to_le_bytes());
                out.extend_from_slice(&((p.len() + 2) as u16).to_le_bytes());
                out.extend_from_slice(p);
            }
            // Sample data.
            for (i, d) in self.sample_data.iter().enumerate() {
                if d.is_empty() {
                    continue;
                }
                align(&mut out);
                let para = out.len() / 16;
                let h = hdr_pos[i];
                out[h + 0x0D] = (para >> 16) as u8;
                out[h + 0x0E..h + 0x10].copy_from_slice(&(para as u16).to_le_bytes());
                out.extend_from_slice(d);
            }
            out
        }
    }

    /// One packed S3M event: (row, channel, (note, instrument), volume,
    /// (command, info)); `None` parts are not stored.
    pub(crate) type S3mEvent = (usize, u8, Option<(u8, u8)>, Option<u8>, Option<(u8, u8)>);

    pub(crate) fn pack_s3m_pattern(events: &[S3mEvent]) -> Vec<u8> {
        let mut out = Vec::new();
        for row in 0..64 {
            for &(r, ch, ni, vol, fx) in events {
                if r != row {
                    continue;
                }
                let mut what = ch & 31;
                if ni.is_some() {
                    what |= 0x20;
                }
                if vol.is_some() {
                    what |= 0x40;
                }
                if fx.is_some() {
                    what |= 0x80;
                }
                out.push(what);
                if let Some((n, i)) = ni {
                    out.push(n);
                    out.push(i);
                }
                if let Some(v) = vol {
                    out.push(v);
                }
                if let Some((c, p)) = fx {
                    out.push(c);
                    out.push(p);
                }
            }
            out.push(0);
        }
        out
    }

    fn fx(letter: char, p: u8) -> Option<(u8, u8)> {
        Some((letter as u8 - b'A' + 1, p))
    }

    /// A small but representative S3M: 3 channels used of 16 enabled, an 8-bit
    /// unsigned looped sample, a 16-bit sample, an Adlib placeholder and two
    /// patterns exercising notes, volumes and many effects.
    pub(crate) fn sample_s3m() -> Vec<u8> {
        let mut b = S3mBuilder::new();
        b.orders = vec![0, 254, 1, 0, 255, 1];
        b.global_vol = 48;
        b.speed = 5;
        b.tempo = 140;
        // 8-bit unsigned saw, looped 16..48.
        let saw: Vec<u8> = (0..64u32).map(|i| (i * 4) as u8).collect();
        b.pcm("Saw 8", 64, saw, 1, (16, 48), 50, 8363);
        // 16-bit unsigned square, one octave up (16726 Hz).
        let mut sq = Vec::new();
        for i in 0..100u32 {
            let v: u16 = if (i / 10) % 2 == 0 { 0xC000 } else { 0x4000 };
            sq.extend_from_slice(&v.to_le_bytes());
        }
        b.pcm("Square 16", 100, sq, 4, (0, 0), 64, 16726);
        b.adlib("FM Bass");
        // Pattern 0 uses S3M channels 0, 1 and 4 (channel 2/3 unused).
        b.patterns.push(pack_s3m_pattern(&[
            (0, 0, Some((0x40, 1)), Some(40), fx('A', 4)), // C-4 ins1 v40 speed 4
            (0, 1, Some((0x52, 2)), None, fx('D', 0x0F)),  // D-5 ins2, D0F slide down F
            (0, 4, Some((0x31, 1)), None, fx('X', 0x80)),  // C#3, full right
            (1, 0, None, None, fx('D', 0x3F)),             // fine vol up 3
            (1, 1, None, None, fx('D', 0x00)),             // memory -> down F
            (2, 0, None, None, fx('E', 0xF2)),             // fine porta down 2
            (2, 1, None, None, fx('F', 0xE3)),             // extra fine up 3
            (3, 0, None, None, fx('F', 0x00)),             // shared E/F memory: F2 -> E12
            (3, 1, None, None, fx('J', 0x37)),             // arpeggio
            (4, 1, None, None, fx('J', 0x00)),             // arpeggio memory
            (4, 0, None, None, fx('S', 0x8C)),             // pan
            (5, 0, Some((0xFE, 0)), None, None),           // note cut
            (5, 1, None, None, fx('Q', 0x42)),             // retrig
            (6, 0, None, None, fx('C', 0x12)),             // break to row 12 (BCD)
            (6, 1, None, None, fx('V', 0x20)),             // global volume
            (7, 0, None, None, fx('K', 0x2F)),             // vib + fine vol up 2
            (7, 1, None, None, fx('U', 0x48)),             // fine vibrato depth 8 -> 2
            (8, 1, None, None, fx('H', 0x00)),             // vibrato memory -> 4x2
            (9, 1, None, None, fx('I', 0x21)),             // tremor
            (10, 1, None, None, fx('T', 0x96)),            // tempo
            (11, 1, None, None, fx('S', 0xB2)),            // pattern loop
            (12, 1, None, None, fx('S', 0xD3)),            // note delay
            (13, 1, None, None, fx('R', 0x34)),            // tremolo
            (14, 1, None, None, fx('O', 0x10)),            // offset
            (15, 1, None, None, fx('L', 0x05)),            // porta + vol slide
            (16, 1, None, None, fx('G', 0x20)),            // tone porta
        ]));
        // Pattern 1: instrument 3 (Adlib) note and a 16-bit note.
        b.patterns.push(pack_s3m_pattern(&[
            (0, 0, Some((0x40, 3)), Some(64), None),
            (1, 1, Some((0x40, 2)), None, fx('B', 0x00)),
        ]));
        b.build()
    }

    #[test]
    fn s3m_header_orders_and_channels() {
        let data = sample_s3m();
        let (m, notes) = parse_s3m_with_notes(&data).unwrap();
        assert_eq!(m.name, "Test S3M!");
        assert_eq!(m.tracker, "S3M import");
        // 254 skipped, stop at 255.
        assert_eq!(m.orders, vec![0, 1, 0]);
        assert_eq!(m.patterns.len(), 2);
        // S3M channels 0, 1, 4 are used -> 3 -> rounded to 4 XM channels.
        assert_eq!(m.channels, 4);
        assert_eq!(m.speed, 5);
        assert_eq!(m.bpm, 140);
        assert!(!m.linear());
        assert!(notes.iter().any(|n| n.contains("Adlib")), "{notes:?}");
    }

    #[test]
    fn s3m_samples_and_instruments() {
        let m = parse_s3m(&sample_s3m()).unwrap();
        let i1 = &m.instruments[0];
        assert_eq!(i1.name, "Saw 8");
        let s = &i1.samples[0];
        assert_eq!(s.data.len(), 64);
        assert_eq!(s.bits, 8);
        // Unsigned 0 -> -1.0, unsigned 128 -> 0.0.
        assert!((s.data[0] + 1.0).abs() < 1e-6);
        assert!(s.data[32].abs() < 1e-6);
        assert_eq!(s.loop_type, LoopType::Forward);
        assert_eq!((s.loop_start, s.loop_length), (16, 32));
        assert_eq!(s.volume, 50);
        assert_eq!((s.rel_note, s.finetune), (0, 0));

        let s2 = &m.instruments[1].samples[0];
        assert_eq!(s2.bits, 16);
        assert_eq!(s2.data.len(), 100);
        assert!((s2.data[0] - 0.5).abs() < 1e-4);
        assert!((s2.data[10] + 0.5).abs() < 1e-4);
        assert_eq!(s2.loop_type, LoopType::None);
        assert_eq!((s2.rel_note, s2.finetune), (12, 0));

        let adlib = &m.instruments[2];
        assert_eq!(adlib.name, "FM Bass");
        assert!(adlib.samples.is_empty());
    }

    #[test]
    fn s3m_pattern_notes_and_effects() {
        let m = parse_s3m(&sample_s3m()).unwrap();
        let ch = m.channels;
        let p = &m.patterns[0];
        let c = |r: usize, c: usize| p.get(r, c, ch);
        // Row 0: global volume inserted on the first free slot? ch0 has A04.
        assert_eq!(c(0, 0).note, 49); // C-4
        assert_eq!(c(0, 0).instrument, 1);
        assert_eq!(c(0, 0).volume, 0x10 + 40);
        assert_eq!((c(0, 0).effect, c(0, 0).param), (FX_SET_SPEED, 4));
        assert_eq!(c(0, 1).note, 5 * 12 + 2 + 1); // D-5
        assert_eq!((c(0, 1).effect, c(0, 1).param), (FX_VOLUME_SLIDE, 0x0F));
        assert_eq!(c(0, 2).note, 3 * 12 + 1 + 1); // C#3 on XM channel 2 (S3M ch 4)
        assert_eq!((c(0, 2).effect, c(0, 2).param), (FX_SET_PANNING, 0xFF));
        // Channel 3 is padding: G30 global volume lands there (48 -> 0x30).
        assert_eq!((c(0, 3).effect, c(0, 3).param), (FX_SET_GLOBAL_VOLUME, 48));
        // Row 1.
        assert_eq!((c(1, 0).effect, c(1, 0).param), (FX_EXTENDED, 0xA3));
        assert_eq!((c(1, 1).effect, c(1, 1).param), (FX_VOLUME_SLIDE, 0x0F));
        // Row 2/3: portamento with shared memory.
        assert_eq!((c(2, 0).effect, c(2, 0).param), (FX_EXTENDED, 0x22));
        assert_eq!((c(2, 1).effect, c(2, 1).param), (FX_EXTRA_FINE_PORTA, 0x13));
        assert_eq!((c(3, 0).effect, c(3, 0).param), (FX_EXTENDED, 0x12));
        assert_eq!((c(3, 1).effect, c(3, 1).param), (FX_ARPEGGIO, 0x37));
        assert_eq!((c(4, 1).effect, c(4, 1).param), (FX_ARPEGGIO, 0x37));
        assert_eq!((c(4, 0).effect, c(4, 0).param), (FX_SET_PANNING, 0xCC));
        // Note cut -> EC0.
        assert_eq!(c(5, 0).note, 0);
        assert_eq!((c(5, 0).effect, c(5, 0).param), (FX_EXTENDED, 0xC0));
        assert_eq!((c(5, 1).effect, c(5, 1).param), (FX_MULTI_RETRIG, 0x42));
        assert_eq!((c(6, 0).effect, c(6, 0).param), (FX_PATTERN_BREAK, 0x12));
        assert_eq!(
            (c(6, 1).effect, c(6, 1).param),
            (FX_SET_GLOBAL_VOLUME, 0x20)
        );
        // K with fine slide: vibrato continue + fine vol up in volume column.
        assert_eq!(
            (c(7, 0).effect, c(7, 0).param, c(7, 0).volume),
            (FX_VIBRATO, 0, 0x92)
        );
        assert_eq!((c(7, 1).effect, c(7, 1).param), (FX_VIBRATO, 0x42));
        assert_eq!((c(8, 1).effect, c(8, 1).param), (FX_VIBRATO, 0x42));
        assert_eq!((c(9, 1).effect, c(9, 1).param), (FX_TREMOR, 0x10));
        assert_eq!((c(10, 1).effect, c(10, 1).param), (FX_SET_SPEED, 0x96));
        assert_eq!((c(11, 1).effect, c(11, 1).param), (FX_EXTENDED, 0x62));
        assert_eq!((c(12, 1).effect, c(12, 1).param), (FX_EXTENDED, 0xD3));
        assert_eq!((c(13, 1).effect, c(13, 1).param), (FX_TREMOLO, 0x34));
        assert_eq!((c(14, 1).effect, c(14, 1).param), (FX_SAMPLE_OFFSET, 0x10));
        assert_eq!(
            (c(15, 1).effect, c(15, 1).param),
            (FX_TONE_PORTA_VOL_SLIDE, 0x05)
        );
        assert_eq!((c(16, 1).effect, c(16, 1).param), (FX_TONE_PORTA, 0x20));
    }

    #[test]
    fn s3m_channel_panning_is_injected() {
        let m = parse_s3m(&sample_s3m()).unwrap();
        let ch = m.channels;
        // S3M channel 0 is "L1" (pan 3), channel 1 "R1" (pan C).
        // Row 0 ch0 has a volume -> pan goes into the effect column? No: ch0
        // already has A04, so nothing can be injected there.
        let c00 = m.patterns[0].get(0, 0, ch);
        assert_eq!(c00.volume, 0x10 + 40);
        // Row 0 ch1 has an instrument and a free volume column -> P with 0xC.
        let c01 = m.patterns[0].get(0, 1, ch);
        assert_eq!(c01.volume, 0xCC);
        // ch2 (S3M ch 4, "L3") sets X80 itself: no injection.
        assert_eq!(m.patterns[0].get(0, 2, ch).volume, 0);
        // Pattern 1 row 1 ch1 (R) -> PC.
        assert_eq!(m.patterns[1].get(1, 1, ch).volume, 0xCC);
    }

    #[test]
    fn s3m_mono_and_pan_table() {
        let mut b = S3mBuilder::new();
        b.orders = vec![0];
        b.pcm("x", 4, vec![128; 4], 0, (0, 0), 64, 8363);
        b.patterns
            .push(pack_s3m_pattern(&[(0, 0, Some((0x40, 1)), None, None)]));
        let mut table = [0u8; 32];
        table[0] = 0x20 | 0x5;
        b.pan_table = Some(table);
        let m = parse_s3m(&b.build()).unwrap();
        assert_eq!(m.patterns[0].get(0, 0, m.channels).volume, 0xC5);
        b.stereo = false;
        let m = parse_s3m(&b.build()).unwrap();
        assert_eq!(m.patterns[0].get(0, 0, m.channels).volume, 0);
    }

    #[test]
    fn s3m_signed_samples() {
        let mut b = S3mBuilder::new();
        b.signed = true;
        b.orders = vec![0];
        b.pcm("s8", 2, vec![0x7F, 0x80], 0, (0, 0), 64, 8363);
        let mut d16 = Vec::new();
        d16.extend_from_slice(&0x4000i16.to_le_bytes());
        d16.extend_from_slice(&(-0x4000i16).to_le_bytes());
        b.pcm("s16", 2, d16, 4, (0, 0), 64, 8363);
        // Stereo 8-bit: left plane then right plane.
        b.pcm("st", 2, vec![0x40, 0x40, 0x00, 0xC0], 2, (0, 0), 64, 8363);
        b.patterns.push(pack_s3m_pattern(&[]));
        let m = parse_s3m(&b.build()).unwrap();
        let d = &m.instruments[0].samples[0].data;
        assert!((d[0] - 127.0 / 128.0).abs() < 1e-6 && (d[1] + 1.0).abs() < 1e-6);
        let d = &m.instruments[1].samples[0].data;
        assert!((d[0] - 0.5).abs() < 1e-6 && (d[1] + 0.5).abs() < 1e-6);
        let d = &m.instruments[2].samples[0].data;
        assert!((d[0] - 0.25).abs() < 1e-6 && d[1].abs() < 1e-6);
    }

    #[test]
    fn s3m_rate_conversion() {
        assert_eq!(rate_to_relnote(8363), (0, 0));
        assert_eq!(rate_to_relnote(16726), (12, 0));
        assert_eq!(rate_to_relnote(0), (0, 0));
        let (r, f) = rate_to_relnote(22050);
        // 22050 Hz is ~16.78 semitones above 8363 Hz.
        let total = r as f64 + f as f64 / 128.0;
        assert!((total - 12.0 * (22050.0f64 / 8363.0).log2()).abs() < 0.01);
    }

    #[test]
    fn s3m_truncated_files_never_panic_and_only_load_with_a_note() {
        let data = sample_s3m();
        let mut shortened = 0;
        for len in 0..data.len() {
            let r = std::panic::catch_unwind(|| parse_s3m_with_notes(&data[..len]));
            let r = r.unwrap_or_else(|_| panic!("panic at length {len}"));
            // Cut inside sample data, the song loads with the sample
            // shortened, and says so; anywhere else it fails.
            if let Ok((_, notes)) = r {
                shortened += 1;
                assert!(
                    notes.iter().any(|n| n.contains("shortened")),
                    "truncated S3M at {len} bytes loaded without a note"
                );
            }
        }
        assert!(shortened > 0, "no truncated length kept its song");
        assert!(parse_s3m(&data).is_ok());
    }

    #[test]
    fn s3m_corrupt_bytes_never_panic() {
        let data = sample_s3m();
        let mut seed = 0x1234_5678u32;
        for _ in 0..400 {
            let mut d = data.clone();
            for _ in 0..8 {
                seed ^= seed << 13;
                seed ^= seed >> 17;
                seed ^= seed << 5;
                let at = seed as usize % d.len();
                d[at] = (seed >> 8) as u8;
            }
            let _ = parse_s3m(&d);
        }
    }

    #[test]
    fn s3m_renders_audio_and_saves_as_xm() {
        let m = parse_s3m(&sample_s3m()).unwrap();
        let audio = crate::engine::render_module(&m, 22050, 2.0);
        assert!(audio.iter().all(|v| v.is_finite()));
        let peak = audio.iter().fold(0.0f32, |a, v| a.max(v.abs()));
        assert!(peak > 0.01, "render is silent (peak {peak})");
        let xm = crate::xm::write_xm(&m).unwrap();
        let back = crate::xm::parse_xm(&xm).unwrap();
        assert_eq!(back.channels, m.channels);
        assert_eq!(back.orders, m.orders);
        assert_eq!(back.patterns[0].cells, m.patterns[0].cells);
        assert_eq!(back.instruments[0].samples[0].data.len(), 64);
    }
}
