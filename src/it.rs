//! Impulse Tracker (.it) loader.
//!
//! IT modules are converted into LoomTrak's XM-shaped [`Module`] on load (see
//! `s3m.rs` for the shared effect conversion and the list of approximations
//! common to S3M and IT). Saving afterwards writes XM or a `.loomtrak`
//! project; the original file is never rewritten.
//!
//! Layout reference: the "ITTECH.TXT" description of the IT format shipped
//! with Impulse Tracker 2.14/2.15, and the publicly documented IT 2.14/2.15
//! sample compression scheme. No third-party source code is used.
//!
//! # IT-specific approximations
//!
//! * **Instruments.** The 120-key note→sample table becomes XM's 96-key
//!   sample map (IT notes C-1..B-8 = XM C-0..B-7). Keys that transpose to a
//!   different note get their own copy of the sample with an adjusted
//!   relative note, as long as an instrument needs at most 16 sample slots;
//!   otherwise the transposition is dropped. Keys mapped to no sample point
//!   at an empty sample slot (silence).
//! * **Envelopes.** Volume and panning envelopes keep their nodes, loop and
//!   sustain point. More than 12 nodes are reduced to the 12 most significant
//!   ones (loop/sustain nodes are always kept). A sustain *loop* becomes a
//!   sustain point at its start. Pitch/filter envelopes, NNA, duplicate
//!   check, random volume/pan and pitch-pan separation are ignored.
//! * **Fadeout** is scaled to XM units (×32, capped at XM's 0xFFF). An
//!   instrument with fadeout but no volume envelope gets a flat sustained
//!   envelope so that key-off fades out like IT instead of cutting.
//! * **Volumes.** Sample global volume and instrument global volume are folded
//!   into the sample data; channel volume, mix volume and pan separation are
//!   ignored. The song's initial global volume becomes a `Gxx` on row 0.
//! * **Samples.** 8/16-bit, signed/unsigned, big-endian, delta and IT2.14 /
//!   IT2.15 compressed samples are read; stereo samples are mixed down to
//!   mono. Sustain loops are used as the normal loop when there is no normal
//!   loop (they then loop after key-off as well).
//! * **Channels.** Only channels that carry pattern data are kept, compacted
//!   in order; more than 32 used channels keeps the first 32. Disabled
//!   (muted) channels are dropped. Channel panning is applied as described in
//!   `s3m.rs`; surround becomes centre.
//! * **Volume column.** Volume, fine/normal volume slides, panning and
//!   vibrato depth map to XM volume-column commands; pitch slides and tone
//!   portamento move to the effect column when it is free (tone portamento
//!   otherwise falls back to the volume-column `Fx` approximation).
//! * **Note fade** (IT notes 120..253) becomes a key off. The song message is
//!   not imported (the model has no comment field).

use crate::error::{format_err, Ft2Error, Result};
use crate::model::*;
use crate::s3m::{
    apply_channel_panning, apply_initial_global_volume, build_pattern, decode_name, mixdown,
    rate_to_relnote, rd_slice, rd_u16, rd_u32, rd_u8, read_orders, xm_channel_count, Flavor,
    ImportNotes, SrcCell, SRC_NOTE_CUT,
};

const IT_HEADER_SIZE: usize = 0xC0;
const IT_MAX_CHANNELS: usize = 64;

/// Is `data` an Impulse Tracker module ("IMPM" at offset 0)?
pub fn is_it_data(data: &[u8]) -> bool {
    data.len() >= 4 && &data[0..4] == b"IMPM"
}

/// Parse an IT module from bytes.
pub fn parse_it(data: &[u8]) -> Result<Module> {
    parse_it_with_notes(data).map(|(m, _)| m)
}

// ---------------------------------------------------------------------------
// IT 2.14 / 2.15 sample decompression
// ---------------------------------------------------------------------------

/// LSB-first bit reader over one compressed block.
struct BitReader<'a> {
    data: &'a [u8],
    bit: usize,
}

impl<'a> BitReader<'a> {
    fn read(&mut self, n: u32) -> Result<u32> {
        let mut v = 0u32;
        for i in 0..n {
            let byte = *self
                .data
                .get(self.bit >> 3)
                .ok_or_else(|| Ft2Error::Format("compressed sample block ended early".into()))?;
            v |= (((byte >> (self.bit & 7)) & 1) as u32) << i;
            self.bit += 1;
        }
        Ok(v)
    }
}

/// Decode one compressed block of `count` samples, appending to `out`.
///
/// Each block restarts with the widest bit width (9 for 8-bit, 17 for
/// 16-bit samples) and cleared delta accumulators. Values are read LSB-first:
///
/// * width 1..=6: the value `1 << (width-1)` is an escape followed by a 3-bit
///   (8-bit samples) / 4-bit (16-bit samples) field `n`; the new width is
///   `n+1`, or `n+2` when `n+1 >= width`.
/// * width 7..=8 (8-bit) / 7..=16 (16-bit): values in
///   `border+1 ..= border+8` (`+16` for 16-bit), with
///   `border = (0xFF >> (9-width)) - 4` (`(0xFFFF >> (17-width)) - 8`),
///   change the width to `value-border` (plus one when that is `>= width`).
/// * width 9 / 17: a value with the top bit set changes the width to
///   `(value+1) & 0xFF`.
///
/// Every other value is a sign-extended delta. IT2.14 adds it to the running
/// sample value; IT2.15 ("double delta") integrates twice.
fn decode_block(
    block: &[u8],
    count: usize,
    sixteen: bool,
    it215: bool,
    out: &mut Vec<i16>,
) -> Result<()> {
    let mut br = BitReader {
        data: block,
        bit: 0,
    };
    let (max_width, escape_bits, top, span, sample_bits) = if sixteen {
        (17u32, 4u32, 0xFFFFu32, 16u32, 16u32)
    } else {
        (9, 3, 0xFF, 8, 8)
    };
    let mut width = max_width;
    let mut d1: i32 = 0;
    let mut d2: i32 = 0;
    let mut n = 0;
    while n < count {
        if width == 0 || width > max_width {
            return format_err("corrupt compressed sample (invalid bit width)");
        }
        let value = br.read(width)?;
        if width < 7 {
            if value == 1 << (width - 1) {
                let v = br.read(escape_bits)? + 1;
                width = if v < width { v } else { v + 1 };
                continue;
            }
        } else if width < max_width {
            let border = (top >> (max_width - width)) - (span / 2);
            if value > border && value <= border + span {
                let v = value - border;
                width = if v < width { v } else { v + 1 };
                continue;
            }
        } else if value & (1 << (max_width - 1)) != 0 {
            width = (value + 1) & 0xFF;
            continue;
        }
        // Sign-extend the delta.
        let delta: i32 = if width < sample_bits {
            let shift = 32 - width;
            ((value << shift) as i32) >> shift
        } else if sixteen {
            value as u16 as i16 as i32
        } else {
            value as u8 as i8 as i32
        };
        if sixteen {
            d1 = (d1 as i16).wrapping_add(delta as i16) as i32;
            d2 = (d2 as i16).wrapping_add(d1 as i16) as i32;
        } else {
            d1 = (d1 as i8).wrapping_add(delta as i8) as i32;
            d2 = (d2 as i8).wrapping_add(d1 as i8) as i32;
        }
        out.push(if it215 { d2 } else { d1 } as i16);
        n += 1;
    }
    Ok(())
}

/// Decompress an IT2.14/2.15 compressed sample channel starting at `src[0]`.
///
/// `frames` is the total sample length; only the first `keep` frames are
/// decoded (later blocks are skipped). Returns the sample values (8-bit
/// samples in the i8 range) and the number of bytes consumed. Corrupt or
/// truncated data is an error.
pub fn decompress_it_sample(
    src: &[u8],
    frames: usize,
    keep: usize,
    sixteen: bool,
    it215: bool,
) -> Result<(Vec<i16>, usize)> {
    let block_frames = if sixteen { 0x4000 } else { 0x8000 };
    let mut out = Vec::with_capacity(keep.min(frames));
    let mut pos = 0usize;
    let mut done = 0usize;
    while done < frames {
        let len = rd_u16(src, pos, "compressed sample block")? as usize;
        pos += 2;
        let block = rd_slice(src, pos, len, "compressed sample block")?;
        pos += len;
        let count = (frames - done).min(block_frames);
        if done < keep {
            decode_block(block, count, sixteen, it215, &mut out)?;
        }
        done += count;
    }
    out.truncate(keep);
    Ok((out, pos))
}

// ---------------------------------------------------------------------------
// Samples
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct ItSample {
    name: String,
    global_vol: u8,
    flags: u8,
    volume: u8,
    pan: Option<u8>,
    c5speed: u32,
    loop_begin: u32,
    loop_end: u32,
    sus_begin: u32,
    sus_end: u32,
    vib: (u8, u8, u8, u8),
    data: Vec<f32>,
}

fn read_it_sample(data: &[u8], off: usize, notes: &mut ImportNotes) -> Result<ItSample> {
    let h = rd_slice(data, off, 0x50, "sample header")?;
    if &h[0..4] != b"IMPS" {
        return format_err(format!("bad IT sample header signature at offset {off}"));
    }
    let u32_at = |o: usize| u32::from_le_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]);
    let flags = h[0x12];
    let cvt = h[0x2E];
    let dfp = h[0x2F];
    let length = u32_at(0x30) as usize;
    let ptr = u32_at(0x48) as usize;
    let mut s = ItSample {
        name: decode_name(&h[0x14..0x2E]),
        global_vol: h[0x11].min(64),
        flags,
        volume: h[0x13].min(64),
        pan: if dfp & 0x80 != 0 {
            Some(((dfp & 0x7F) as u16 * 4).min(255) as u8)
        } else {
            None
        },
        c5speed: u32_at(0x3C),
        loop_begin: u32_at(0x34),
        loop_end: u32_at(0x38),
        sus_begin: u32_at(0x40),
        sus_end: u32_at(0x44),
        vib: (h[0x4C], h[0x4D], h[0x4E], h[0x4F]),
        data: Vec::new(),
    };
    if flags & 1 == 0 || length == 0 {
        return Ok(s);
    }
    let sixteen = flags & 2 != 0;
    let stereo = flags & 4 != 0;
    let compressed = flags & 8 != 0;
    let signed = cvt & 1 != 0;
    let big_endian = cvt & 2 != 0;
    let delta = cvt & 4 != 0;
    let keep = length.min(MAX_SAMPLE_FRAMES);
    if length > MAX_SAMPLE_FRAMES {
        notes.add("samples longer than 131070 frames were truncated");
    }
    let scale = if sixteen { 32768.0 } else { 128.0 };
    let planes = if stereo { 2 } else { 1 };
    let mut chans: Vec<Vec<f32>> = Vec::with_capacity(planes);
    if compressed {
        // Players keep a song whose compressed sample is damaged or cut
        // off; do the same and leave that sample silent.
        let mut pos = ptr;
        for _ in 0..planes {
            let decoded = data
                .get(pos..)
                .ok_or_else(|| Ft2Error::Format("sample data beyond end of file".into()))
                .and_then(|src| decompress_it_sample(src, length, keep, sixteen, delta));
            match decoded {
                Ok((vals, used)) => {
                    pos += used;
                    chans.push(vals.into_iter().map(|v| v as f32 / scale).collect());
                }
                Err(_) => {
                    notes.add("damaged compressed samples were left empty");
                    chans.clear();
                    break;
                }
            }
        }
    } else {
        let bps = if sixteen { 2 } else { 1 };
        let plane_bytes = length
            .checked_mul(bps)
            .ok_or_else(|| Ft2Error::Format("sample length overflow".into()))?;
        // A sample cut off by the end of the file is shortened to the data
        // that is there (as other players do) instead of failing the song.
        let avail = data.len().saturating_sub(ptr);
        let mut planes_read = planes;
        let mut frames = length;
        if avail / planes < plane_bytes {
            notes.add("samples cut short by the end of the file were shortened");
            planes_read = 1;
            if avail < plane_bytes {
                frames = avail / bps;
            }
        }
        let keep = keep.min(frames);
        if frames == 0 {
            planes_read = 0;
        }
        for p in 0..planes_read {
            let at = ptr
                .checked_add(p * plane_bytes)
                .ok_or_else(|| Ft2Error::Format("sample data beyond end of file".into()))?;
            let bytes = rd_slice(data, at, frames * bps, "sample data")?;
            let mut acc: i32 = 0;
            let mut vals = Vec::with_capacity(keep);
            for i in 0..keep {
                let raw: i32 = if sixteen {
                    let pair = [bytes[i * 2], bytes[i * 2 + 1]];
                    let mut v = if big_endian {
                        u16::from_be_bytes(pair)
                    } else {
                        u16::from_le_bytes(pair)
                    };
                    if !signed {
                        v ^= 0x8000;
                    }
                    v as i16 as i32
                } else {
                    let v = if signed { bytes[i] } else { bytes[i] ^ 0x80 };
                    v as i8 as i32
                };
                let v = if delta {
                    acc = if sixteen {
                        (acc as i16).wrapping_add(raw as i16) as i32
                    } else {
                        (acc as i8).wrapping_add(raw as i8) as i32
                    };
                    acc
                } else {
                    raw
                };
                vals.push(v as f32 / scale);
            }
            chans.push(vals);
        }
    }
    let mut it = chans.into_iter();
    let left = it.next().unwrap_or_default();
    s.data = match it.next() {
        Some(right) => {
            notes.add("stereo samples were mixed down to mono");
            mixdown(left, &right)
        }
        None => left,
    };
    Ok(s)
}

/// Convert an IT sample into an XM sample. `gain` folds sample/instrument
/// global volume into the PCM data.
fn xm_sample(s: &ItSample, gain: f32, fallback_pan: Option<u8>) -> Sample {
    let (rel_note, finetune) = rate_to_relnote(s.c5speed);
    let mut out = Sample {
        name: s.name.clone(),
        data: if (gain - 1.0).abs() < 1e-6 {
            s.data.clone()
        } else {
            s.data.iter().map(|v| v * gain).collect()
        },
        volume: s.volume,
        finetune,
        panning: s.pan.or(fallback_pan).unwrap_or(128),
        rel_note,
        bits: if s.flags & 2 != 0 { 16 } else { 8 },
        ..Sample::default()
    };
    let len = out.data.len() as u32;
    let (has_loop, b, e, ping) = if s.flags & 0x10 != 0 {
        (true, s.loop_begin, s.loop_end, s.flags & 0x40 != 0)
    } else if s.flags & 0x20 != 0 {
        (true, s.sus_begin, s.sus_end, s.flags & 0x80 != 0)
    } else {
        (false, 0, 0, false)
    };
    if has_loop && e > b && b < len {
        out.loop_start = b;
        out.loop_length = e.min(len) - b;
        out.loop_type = if ping {
            LoopType::PingPong
        } else {
            LoopType::Forward
        };
    }
    out
}

fn xm_vibrato(s: &ItSample) -> Vibrato {
    let (speed, depth, rate, kind) = s.vib;
    if depth == 0 {
        return Vibrato::default();
    }
    Vibrato {
        // IT: 0 sine, 1 ramp down, 2 square, 3 random. XM: 0 sine, 1 square, 2 ramp down.
        kind: match kind {
            1 => 2,
            2 => 1,
            _ => 0,
        },
        sweep: if rate == 0 {
            0
        } else {
            (depth as u32 * 256 / rate as u32).min(255) as u8
        },
        depth: (depth / 4).clamp(1, 15),
        rate: speed.min(63),
    }
}

// ---------------------------------------------------------------------------
// Instruments
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
struct ItEnvelope {
    enabled: bool,
    looped: bool,
    sustain: bool,
    nodes: Vec<(u16, i16)>,
    loop_start: usize,
    loop_end: usize,
    sus_start: usize,
}

#[derive(Clone, Debug)]
struct ItInstrument {
    name: String,
    fadeout: u32,
    global_vol: u8,
    pan: Option<u8>,
    nna: u8,
    keyboard: [(u8, u8); 120],
    vol_env: ItEnvelope,
    pan_env: ItEnvelope,
    pitch_env: bool,
}

fn read_new_envelope(e: &[u8]) -> ItEnvelope {
    let flags = e[0];
    let num = (e[1] as usize).min(25);
    let mut nodes = Vec::with_capacity(num);
    for i in 0..num {
        let o = 6 + i * 3;
        nodes.push((u16::from_le_bytes([e[o + 1], e[o + 2]]), e[o] as i8 as i16));
    }
    ItEnvelope {
        enabled: flags & 1 != 0 && num > 0,
        looped: flags & 2 != 0,
        sustain: flags & 4 != 0,
        nodes,
        loop_start: e[2] as usize,
        loop_end: e[3] as usize,
        sus_start: e[4] as usize,
    }
}

fn read_it_instrument(data: &[u8], off: usize, old_format: bool) -> Result<ItInstrument> {
    let h = rd_slice(data, off, 554, "instrument header")?;
    if &h[0..4] != b"IMPI" {
        return format_err(format!("bad IT instrument signature at offset {off}"));
    }
    let mut keyboard = [(0u8, 0u8); 120];
    for (i, k) in keyboard.iter_mut().enumerate() {
        *k = (h[0x40 + i * 2], h[0x41 + i * 2]);
    }
    if old_format {
        // IT 1.x instrument: envelope flags at 0x11, nodes as (tick, value)
        // byte pairs at 0x1F8 terminated by 0xFF.
        let flags = h[0x11];
        let mut nodes = Vec::new();
        for i in 0..25 {
            let t = h[0x1F8 + i * 2];
            if t == 0xFF {
                break;
            }
            nodes.push((t as u16, h[0x1F9 + i * 2] as i16));
        }
        let vol_env = ItEnvelope {
            enabled: flags & 1 != 0 && !nodes.is_empty(),
            looped: flags & 2 != 0,
            sustain: flags & 4 != 0,
            loop_start: h[0x12] as usize,
            loop_end: h[0x13] as usize,
            sus_start: h[0x14] as usize,
            nodes,
        };
        return Ok(ItInstrument {
            name: decode_name(&h[0x20..0x3A]),
            fadeout: u16::from_le_bytes([h[0x18], h[0x19]]) as u32 * 2,
            global_vol: 128,
            pan: None,
            nna: h[0x1A],
            keyboard,
            vol_env,
            pan_env: ItEnvelope::default(),
            pitch_env: false,
        });
    }
    let dfp = h[0x19];
    Ok(ItInstrument {
        name: decode_name(&h[0x20..0x3A]),
        fadeout: u16::from_le_bytes([h[0x14], h[0x15]]) as u32,
        global_vol: h[0x18].min(128),
        pan: if dfp & 0x80 == 0 {
            Some(((dfp & 0x7F) as u16 * 4).min(255) as u8)
        } else {
            None
        },
        nna: h[0x11],
        keyboard,
        vol_env: read_new_envelope(&h[0x130..0x182]),
        pan_env: read_new_envelope(&h[0x182..0x1D4]),
        pitch_env: h[0x1D4] & 1 != 0,
    })
}

/// Reduce an envelope to at most 12 points, keeping the `keep` indices, the
/// first and the last node, then greedily adding the nodes that deviate most
/// from the linear interpolation of the points chosen so far. Returns the
/// chosen original indices in ascending order.
fn reduce_envelope(nodes: &[(u16, i16)], keep: &[usize]) -> Vec<usize> {
    let n = nodes.len();
    if n <= MAX_ENVELOPE_POINTS {
        return (0..n).collect();
    }
    let mut chosen: Vec<usize> = vec![0, n - 1];
    chosen.extend(keep.iter().copied().filter(|&i| i < n));
    chosen.sort_unstable();
    chosen.dedup();
    while chosen.len() < MAX_ENVELOPE_POINTS {
        let mut best: Option<(usize, i32)> = None;
        for w in chosen.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (ta, va) = (nodes[a].0 as i32, nodes[a].1 as i32);
            let (tb, vb) = (nodes[b].0 as i32, nodes[b].1 as i32);
            for (i, &(t, v)) in nodes.iter().enumerate().take(b).skip(a + 1) {
                let interp = if tb > ta {
                    va + (vb - va) * (t as i32 - ta) / (tb - ta)
                } else {
                    va
                };
                let err = (v as i32 - interp).abs();
                if best.map(|(_, e)| err > e).unwrap_or(true) {
                    best = Some((i, err));
                }
            }
        }
        match best {
            Some((i, _)) => {
                chosen.push(i);
                chosen.sort_unstable();
            }
            None => break,
        }
    }
    chosen
}

/// Convert an IT envelope to XM. `offset` maps IT values to XM 0..=64.
fn xm_envelope(env: &ItEnvelope, offset: i16, notes: &mut ImportNotes) -> Envelope {
    if !env.enabled || env.nodes.is_empty() {
        return Envelope::default();
    }
    let n = env.nodes.len();
    let ls = env.loop_start.min(n - 1);
    let le = env.loop_end.min(n - 1).max(ls);
    let ss = env.sus_start.min(n - 1);
    let mut keep = Vec::new();
    if env.looped {
        keep.extend([ls, le]);
    }
    if env.sustain {
        keep.push(ss);
    }
    let chosen = reduce_envelope(&env.nodes, &keep);
    if chosen.len() < n {
        notes.add("envelopes with more than 12 nodes were reduced to 12 points");
    }
    let index_of = |orig: usize| chosen.iter().position(|&c| c == orig).unwrap_or(0) as u8;
    let mut last_tick = 0u16;
    let points = chosen
        .iter()
        .map(|&i| {
            let (t, v) = env.nodes[i];
            let t = t.max(last_tick);
            last_tick = t;
            (t, (v + offset).clamp(0, 64) as u16)
        })
        .collect();
    let mut flags = EnvelopeFlag::On as u8;
    if env.sustain {
        flags |= EnvelopeFlag::Sustain as u8;
    }
    if env.looped {
        flags |= EnvelopeFlag::Loop as u8;
    }
    Envelope {
        points,
        sustain: index_of(ss),
        loop_start: index_of(ls),
        loop_end: index_of(le),
        flags,
    }
}

/// Build an XM instrument from an IT instrument and the module's samples.
/// Returns the instrument and whether it carries its own default panning.
fn convert_instrument(
    ins: &ItInstrument,
    samples: &[ItSample],
    notes: &mut ImportNotes,
) -> (Instrument, bool) {
    let mut out = Instrument {
        name: ins.name.clone(),
        ..Instrument::default()
    };
    // (IT sample number, transpose) for each XM key; sample 0 = silence.
    let valid = |s: u8| s != 0 && (s as usize) <= samples.len();
    let keys: Vec<(u8, i32)> = (0..96)
        .map(|k| {
            let (target, smp) = ins.keyboard[k + 12];
            if !valid(smp) || target > 119 {
                (0, 0)
            } else {
                (smp, target as i32 - (k as i32 + 12))
            }
        })
        .collect();
    let mut slots: Vec<(u8, i32)> = Vec::new();
    for &k in &keys {
        if !slots.contains(&k) {
            slots.push(k);
        }
    }
    if slots.len() > MAX_SAMPLES_PER_INSTRUMENT {
        notes.add("per-key transposition in IT instruments was dropped (too many sample slots)");
        slots.clear();
        for &(s, _) in &keys {
            if !slots.contains(&(s, 0)) {
                slots.push((s, 0));
            }
        }
        if slots.len() > MAX_SAMPLES_PER_INSTRUMENT {
            notes.add("IT instruments using more than 16 samples were limited to 16");
            slots.truncate(MAX_SAMPLES_PER_INSTRUMENT);
        }
    }
    if slots.iter().all(|&(s, _)| s == 0) {
        slots.clear();
    }
    let use_transpose = slots.iter().any(|&(_, t)| t != 0);
    let gain_ins = ins.global_vol as f32 / 128.0;
    let mut all_own_pan = true;
    for &(smp, transpose) in &slots {
        if smp == 0 {
            out.samples.push(Sample::default());
            continue;
        }
        let src = &samples[smp as usize - 1];
        all_own_pan &= src.pan.is_some();
        let gain = gain_ins * src.global_vol as f32 / 64.0;
        let mut s = xm_sample(src, gain, ins.pan);
        s.rel_note = (s.rel_note as i32 + transpose).clamp(-96, 95) as i8;
        out.samples.push(s);
    }
    for (k, &key) in keys.iter().enumerate() {
        let lookup = if use_transpose { key } else { (key.0, 0) };
        out.sample_map[k] = slots.iter().position(|&s| s == lookup).unwrap_or(0) as u8;
    }
    if let Some(first) = slots.iter().find(|s| s.0 != 0) {
        out.vibrato = xm_vibrato(&samples[first.0 as usize - 1]);
    }
    out.fadeout = (ins.fadeout * 32).min(0x0FFF) as u16;
    out.vol_env = xm_envelope(&ins.vol_env, 0, notes);
    out.pan_env = xm_envelope(&ins.pan_env, 32, notes);
    if !out.vol_env.enabled() && out.fadeout > 0 {
        // Make key-off start the fadeout instead of cutting the note (XM cuts
        // notes without a volume envelope on key-off; IT fades them).
        out.vol_env = Envelope {
            points: vec![(0, 64), (1, 64)],
            sustain: 0,
            loop_start: 0,
            loop_end: 0,
            flags: EnvelopeFlag::On as u8 | EnvelopeFlag::Sustain as u8,
        };
    }
    if ins.nna != 0 {
        notes.add("new note actions (NNA) and duplicate checks are not supported");
    }
    if ins.pitch_env {
        notes.add("pitch / filter envelopes are not supported and were ignored");
    }
    let own_pan = ins.pan.is_some() || (all_own_pan && !out.samples.is_empty());
    (out, own_pan)
}

// ---------------------------------------------------------------------------
// Patterns
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default)]
struct ItCell {
    note: Option<u8>,
    instrument: Option<u8>,
    volume: Option<u8>,
    command: Option<(u8, u8)>,
}

/// Decode a packed IT pattern, calling `f(row, channel, cell)` for every
/// stored event. Returns the row count.
fn decode_it_pattern(
    data: &[u8],
    off: usize,
    mut f: impl FnMut(usize, usize, ItCell),
) -> Result<usize> {
    let len = rd_u16(data, off, "pattern header")? as usize;
    let rows = rd_u16(data, off + 2, "pattern header")? as usize;
    if rows == 0 || rows > MAX_ROWS {
        return format_err(format!("invalid IT pattern row count {rows}"));
    }
    let packed = rd_slice(data, off + 8, len, "pattern data")?;
    let mut pos = 0usize;
    let mut last_mask = [0u8; IT_MAX_CHANNELS];
    let mut last = [ItCell::default(); IT_MAX_CHANNELS];
    let mut row = 0usize;
    while row < rows {
        let chvar = rd_u8(packed, pos, "pattern data")?;
        pos += 1;
        if chvar == 0 {
            row += 1;
            continue;
        }
        let ch = ((chvar - 1) & 63) as usize;
        let mask = if chvar & 0x80 != 0 {
            let m = rd_u8(packed, pos, "pattern data")?;
            pos += 1;
            last_mask[ch] = m;
            m
        } else {
            last_mask[ch]
        };
        let mut cell = ItCell::default();
        if mask & 1 != 0 {
            let n = rd_u8(packed, pos, "pattern data")?;
            pos += 1;
            cell.note = Some(n);
            last[ch].note = Some(n);
        }
        if mask & 2 != 0 {
            let i = rd_u8(packed, pos, "pattern data")?;
            pos += 1;
            cell.instrument = Some(i);
            last[ch].instrument = Some(i);
        }
        if mask & 4 != 0 {
            let v = rd_u8(packed, pos, "pattern data")?;
            pos += 1;
            cell.volume = Some(v);
            last[ch].volume = Some(v);
        }
        if mask & 8 != 0 {
            let c = rd_u8(packed, pos, "pattern data")?;
            let p = rd_u8(packed, pos + 1, "pattern data")?;
            pos += 2;
            cell.command = Some((c, p));
            last[ch].command = Some((c, p));
        }
        if mask & 0x10 != 0 {
            cell.note = last[ch].note;
        }
        if mask & 0x20 != 0 {
            cell.instrument = last[ch].instrument;
        }
        if mask & 0x40 != 0 {
            cell.volume = last[ch].volume;
        }
        if mask & 0x80 != 0 {
            cell.command = last[ch].command;
        }
        f(row, ch, cell);
    }
    Ok(rows)
}

fn it_note(n: u8, notes: &mut ImportNotes) -> u8 {
    match n {
        0..=119 => {
            let mut x = n as i32 - 11;
            if !(1..=96).contains(&x) {
                notes.add("notes outside XM's C-0..B-7 range were transposed by octaves");
                while x < 1 {
                    x += 12;
                }
                while x > 96 {
                    x -= 12;
                }
            }
            x as u8
        }
        255 => NOTE_OFF,
        254 => SRC_NOTE_CUT,
        _ => {
            notes.add("note fades were converted to key off");
            NOTE_OFF
        }
    }
}

/// Convert an IT volume-column byte. Returns (XM volume column, effect wanted
/// in the effect column, volume-column fallback for that effect).
fn it_volume(v: u8) -> (u8, Option<(u8, u8)>, u8) {
    const PORTA: [u8; 10] = [0, 1, 4, 8, 16, 32, 64, 96, 128, 255];
    match v {
        0..=64 => (0x10 + v, None, 0),
        65..=74 => (0x90 | (v - 65), None, 0),
        75..=84 => (0x80 | (v - 75), None, 0),
        85..=94 => (0x70 | (v - 85), None, 0),
        95..=104 => (0x60 | (v - 95), None, 0),
        105..=114 => (0, Some((FX_PORTA_DOWN, (v - 105) * 4)), 0),
        115..=124 => (0, Some((FX_PORTA_UP, (v - 115) * 4)), 0),
        128..=192 => (0xC0 | (((v - 128) as u16 * 4) >> 4).min(15) as u8, None, 0),
        193..=202 => {
            let speed = PORTA[(v - 193) as usize];
            let nib = ((speed as u16 + 8) / 16).min(15) as u8;
            let fallback = if speed == 0 { 0xF0 } else { 0xF0 | nib.max(1) };
            (0, Some((FX_TONE_PORTA, speed)), fallback)
        }
        203..=212 => (0xB0 | (v - 203), None, 0),
        _ => (0, None, 0),
    }
}

// ---------------------------------------------------------------------------
// Module
// ---------------------------------------------------------------------------

/// Parse an IT module and also return notes about lossy conversions.
pub fn parse_it_with_notes(data: &[u8]) -> Result<(Module, Vec<String>)> {
    if !is_it_data(data) {
        return format_err("not an Impulse Tracker module (missing IMPM signature)");
    }
    let header = rd_slice(data, 0, IT_HEADER_SIZE, "header")?;
    let mut notes = ImportNotes::default();
    let name = decode_name(&header[4..30]);
    let ord_num = rd_u16(header, 0x20, "header")? as usize;
    let ins_num = rd_u16(header, 0x22, "header")? as usize;
    let smp_num = rd_u16(header, 0x24, "header")? as usize;
    let pat_num = rd_u16(header, 0x26, "header")? as usize;
    let cmwt = rd_u16(header, 0x2A, "header")?;
    let flags = rd_u16(header, 0x2C, "header")?;
    let special = rd_u16(header, 0x2E, "header")?;
    let global_vol = header[0x30];
    let init_speed = header[0x32];
    let init_tempo = header[0x33];
    let msg_len = rd_u16(header, 0x36, "header")?;
    let chan_pan: [u8; 64] = header[0x40..0x80].try_into().expect("64 bytes");
    if ord_num > 1024 || ins_num > 1024 || smp_num > 4000 || pat_num > 1024 {
        return format_err("IT header counts out of range");
    }
    let stereo = flags & 1 != 0;
    let use_instruments = flags & 4 != 0;
    let linear = flags & 8 != 0;
    let old_effects = flags & 0x10 != 0;
    if special & 1 != 0 && msg_len > 0 {
        notes.add("the song message was not imported");
    }

    let mut pos = IT_HEADER_SIZE;
    let raw_orders = rd_slice(data, pos, ord_num, "order list")?;
    pos += ord_num;
    let mut read_ptrs = |count: usize, what: &str| -> Result<Vec<usize>> {
        let mut v = Vec::with_capacity(count);
        for i in 0..count {
            v.push(rd_u32(data, pos + i * 4, what)? as usize);
        }
        pos += count * 4;
        Ok(v)
    };
    let ins_ptrs = read_ptrs(ins_num, "instrument pointers")?;
    let smp_ptrs = read_ptrs(smp_num, "sample pointers")?;
    let pat_ptrs = read_ptrs(pat_num, "pattern pointers")?;

    // ---- Samples ----------------------------------------------------------
    let mut samples = Vec::with_capacity(smp_num);
    for &p in &smp_ptrs {
        samples.push(if p == 0 {
            ItSample::default()
        } else {
            read_it_sample(data, p, &mut notes)?
        });
    }

    // ---- Instruments --------------------------------------------------------
    let mut instruments: Vec<(Instrument, bool)> = Vec::new();
    if use_instruments {
        for &p in &ins_ptrs {
            if p == 0 {
                instruments.push((Instrument::default(), false));
                continue;
            }
            let it_ins = read_it_instrument(data, p, cmwt < 0x200)?;
            instruments.push(convert_instrument(&it_ins, &samples, &mut notes));
        }
    } else {
        for s in &samples {
            let mut ins = Instrument {
                name: s.name.clone(),
                ..Instrument::default()
            };
            if !s.data.is_empty() {
                ins.samples
                    .push(xm_sample(s, s.global_vol as f32 / 64.0, None));
                ins.vibrato = xm_vibrato(s);
            }
            instruments.push((ins, s.pan.is_some()));
        }
    }
    if instruments.len() > MAX_INSTRUMENTS {
        notes.add("instruments beyond 128 were dropped");
        instruments.truncate(MAX_INSTRUMENTS);
    }

    // ---- Orders -------------------------------------------------------------
    let orders = read_orders(raw_orders);
    let max_order_pat = orders.iter().map(|&o| o as usize + 1).max().unwrap_or(0);
    let pattern_count = pat_num.max(max_order_pat).clamp(1, MAX_PATTERNS);
    if pat_num > MAX_PATTERNS {
        notes.add("patterns beyond 256 were dropped");
    }

    // ---- Channel usage (first pass) ----------------------------------------
    let mut used = [false; IT_MAX_CHANNELS];
    for &p in pat_ptrs.iter().take(pattern_count) {
        if p != 0 {
            decode_it_pattern(data, p, |_, ch, _| used[ch] = true)?;
        }
    }
    let mut src_channels: Vec<usize> = Vec::new();
    for (ch, &u) in used.iter().enumerate() {
        if !u {
            continue;
        }
        if chan_pan[ch] & 0x80 != 0 {
            notes.add("pattern data on disabled (muted) channels was dropped");
            continue;
        }
        if src_channels.len() == MAX_CHANNELS {
            notes.add("more than 32 used channels: only the first 32 were kept");
            break;
        }
        src_channels.push(ch);
    }
    let channels = xm_channel_count(src_channels.len());
    let mut chan_index = [usize::MAX; IT_MAX_CHANNELS];
    let mut default_pan = vec![128u8; channels];
    for (xm_ch, &ch) in src_channels.iter().enumerate() {
        chan_index[ch] = xm_ch;
        let p = chan_pan[ch] & 0x7F;
        default_pan[xm_ch] = if !stereo {
            128
        } else if p == 100 {
            notes.add("surround channels were centred");
            128
        } else {
            (p.min(64) as u16 * 4).min(255) as u8
        };
    }

    // ---- Patterns (second pass) --------------------------------------------
    let flavor = Flavor::It { old_effects };
    let mut patterns = Vec::with_capacity(pattern_count);
    for p in 0..pattern_count {
        let ptr = pat_ptrs.get(p).copied().unwrap_or(0);
        if ptr == 0 {
            patterns.push(Pattern::new(64, channels));
            continue;
        }
        let mut events: Vec<(usize, usize, ItCell)> = Vec::new();
        let rows = decode_it_pattern(data, ptr, |r, ch, c| {
            if chan_index[ch] != usize::MAX {
                events.push((r, chan_index[ch], c));
            }
        })?;
        let mut cells = vec![SrcCell::default(); rows * channels];
        for (r, ch, c) in events {
            let (volume, vol_effect, vol_effect_fallback) =
                c.volume.map(it_volume).unwrap_or((0, None, 0));
            let instrument = match c.instrument {
                Some(i) if (i as usize) <= MAX_INSTRUMENTS => i,
                Some(_) => {
                    notes.add("instrument numbers above 128 were dropped");
                    0
                }
                None => 0,
            };
            let (cmd, param) = c.command.unwrap_or((0, 0));
            cells[r * channels + ch] = SrcCell {
                note: c.note.map(|n| it_note(n, &mut notes)).unwrap_or(0),
                instrument,
                volume,
                vol_effect,
                vol_effect_fallback,
                cmd,
                param,
            };
        }
        patterns.push(build_pattern(flavor, rows, channels, &cells, &mut notes));
    }

    // ---- Assemble -------------------------------------------------------------
    let mut module = Module::new(channels);
    module.name = name;
    module.tracker = "IT import".into();
    module.orders = orders;
    module.restart_pos = 0;
    module.patterns = patterns;
    module.set_linear(linear);
    module.speed = if init_speed == 0 {
        6
    } else {
        init_speed as u16
    };
    module.bpm = if init_tempo < 32 {
        125
    } else {
        init_tempo as u16
    };
    if module.speed > MAX_SPEED {
        notes.add("initial speed above 31 was clamped");
    }
    let mut own_pan = vec![false; MAX_INSTRUMENTS];
    for (i, (ins, own)) in instruments.into_iter().enumerate() {
        module.instruments[i] = ins;
        own_pan[i] = own;
    }
    module.sanitize();
    apply_channel_panning(&mut module, &default_pan, &own_pan);
    apply_initial_global_volume(&mut module, global_vol.min(128) / 2, &mut notes);
    module.modified = false;
    Ok((module, notes.into_vec()))
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // ---- A reference IT2.14/2.15 compressor (test-only) ---------------------

    struct BitWriter {
        bytes: Vec<u8>,
        bit: usize,
        /// Width changes emitted per method: [narrow escape, border range, top bit].
        changes: [usize; 3],
    }

    impl BitWriter {
        fn write(&mut self, value: u32, n: u32) {
            for i in 0..n {
                if self.bit % 8 == 0 {
                    self.bytes.push(0);
                }
                if value >> i & 1 != 0 {
                    *self.bytes.last_mut().unwrap() |= 1 << (self.bit % 8);
                }
                self.bit += 1;
            }
        }
    }

    /// Can `d` be stored as a plain delta at `width` (not colliding with the
    /// width-change codes)?
    fn representable(d: i32, width: u32, sixteen: bool) -> bool {
        let (max_width, top, span) = if sixteen {
            (17u32, 0xFFFFu32, 16u32)
        } else {
            (9, 0xFF, 8)
        };
        if width == max_width {
            return true;
        }
        let lo = -(1i32 << (width - 1));
        let hi = (1i32 << (width - 1)) - 1;
        if d < lo || d > hi {
            return false;
        }
        let raw = (d as u32) & ((1u32 << width) - 1);
        if width < 7 {
            raw != 1 << (width - 1)
        } else {
            let border = (top >> (max_width - width)) - span / 2;
            !(raw > border && raw <= border + span)
        }
    }

    fn change_width(w: &mut BitWriter, cur: u32, new: u32, sixteen: bool) {
        let (max_width, escape_bits, top, span) = if sixteen {
            (17u32, 4u32, 0xFFFFu32, 16u32)
        } else {
            (9, 3, 0xFF, 8)
        };
        let v = if new < cur { new } else { new - 1 };
        if cur < 7 {
            w.write(1 << (cur - 1), cur);
            w.write(v - 1, escape_bits);
            w.changes[0] += 1;
        } else if cur < max_width {
            let border = (top >> (max_width - cur)) - span / 2;
            w.write(border + v, cur);
            w.changes[1] += 1;
        } else {
            w.write((1 << (max_width - 1)) | (new - 1), cur);
            w.changes[2] += 1;
        }
    }

    /// Compress `samples` (i8 range for 8-bit) with IT2.14 or IT2.15 deltas.
    fn compress(samples: &[i16], sixteen: bool, it215: bool) -> Vec<u8> {
        compress_with_stats(samples, sixteen, it215).0
    }

    fn compress_with_stats(samples: &[i16], sixteen: bool, it215: bool) -> (Vec<u8>, [usize; 3]) {
        let block_frames = if sixteen { 0x4000 } else { 0x8000 };
        let max_width = if sixteen { 17 } else { 9 };
        let mut out = Vec::new();
        let mut stats = [0usize; 3];
        for chunk in samples.chunks(block_frames) {
            let mut w = BitWriter {
                bytes: Vec::new(),
                bit: 0,
                changes: [0; 3],
            };
            let mut width = max_width;
            let (mut prev, mut prev_d1) = (0i32, 0i32);
            for &s in chunk {
                let s = s as i32;
                // Wrapped first difference, then (for 2.15) the second one.
                let wrap = |v: i32| {
                    if sixteen {
                        v as i16 as i32
                    } else {
                        v as i8 as i32
                    }
                };
                let d1 = wrap(s - prev);
                prev = s;
                let d = if it215 {
                    let d = wrap(d1 - prev_d1);
                    prev_d1 = d1;
                    d
                } else {
                    d1
                };
                let need = (1..=max_width)
                    .find(|&wd| representable(d, wd, sixteen))
                    .unwrap();
                // Switch up when needed, down when it saves at least 2 bits.
                if need > width || need + 2 <= width {
                    change_width(&mut w, width, need, sixteen);
                    width = need;
                }
                if !representable(d, width, sixteen) {
                    let next = (width + 1..=max_width)
                        .find(|&wd| representable(d, wd, sixteen))
                        .unwrap();
                    change_width(&mut w, width, next, sixteen);
                    width = next;
                }
                // At the widest width the top bit must stay clear (it marks a
                // width change), so only the sample's own bits are stored.
                let bits = width.min(max_width - 1);
                w.write((d as u32) & ((1u32 << bits) - 1), width);
            }
            assert!(w.bytes.len() <= 0xFFFF);
            out.extend_from_slice(&(w.bytes.len() as u16).to_le_bytes());
            out.extend_from_slice(&w.bytes);
            for (s, c) in stats.iter_mut().zip(w.changes) {
                *s += c;
            }
        }
        (out, stats)
    }

    fn noise(seed: &mut u32) -> u32 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 17;
        *seed ^= *seed << 5;
        *seed
    }

    fn round_trip(samples: &[i16], sixteen: bool, it215: bool) -> [usize; 3] {
        let (packed, stats) = compress_with_stats(samples, sixteen, it215);
        let (out, used) =
            decompress_it_sample(&packed, samples.len(), samples.len(), sixteen, it215).unwrap();
        assert_eq!(used, packed.len());
        assert_eq!(out, samples, "sixteen={sixteen} it215={it215}");
        // Decoding only a prefix skips later blocks but consumes them all.
        let keep = samples.len() / 3;
        let (part, used2) =
            decompress_it_sample(&packed, samples.len(), keep, sixteen, it215).unwrap();
        assert_eq!(used2, packed.len());
        assert_eq!(part, &samples[..keep]);
        stats
    }

    #[test]
    fn it214_hand_vector_8bit() {
        // One block, 4 samples, built bit by bit (LSB first):
        //   9 bits 0x001          -> delta +1            (out 1)
        //   9 bits 0x102          -> bit 8 set: width = (0x102+1)&0xFF = 3
        //   3 bits 0b010          -> delta +2            (out 3)
        //   3 bits 0b111          -> sign-extended -1    (out 2)
        //   3 bits 0b100          -> escape (1 << (3-1)); then 3 bits 0b000:
        //                            n+1 = 1 < 3 -> width 1
        //   1 bit  0              -> delta 0             (out 2)
        // Bit stream: 1 00000000 | 0 1000000 1 | 010 | 111 | 001 000 | 0 (+pad)
        // Bytes: 0x01, 0x04, 0xEA, 0x04; block header = length 4.
        let block = [0x04, 0x00, 0x01, 0x04, 0xEA, 0x04];
        let (out, used) = decompress_it_sample(&block, 4, 4, false, false).unwrap();
        assert_eq!(out, vec![1, 3, 2, 2]);
        assert_eq!(used, 6);
        // IT2.15 integrates the same deltas twice: 1, 1+3, 4+2, 6+2.
        let (out, _) = decompress_it_sample(&block, 4, 4, false, true).unwrap();
        assert_eq!(out, vec![1, 4, 6, 8]);
    }

    #[test]
    fn it214_hand_vector_16bit() {
        // One 16-bit block, 3 samples:
        //   17 bits 0x01000       -> delta +4096                    (out 4096)
        //   17 bits 0x10003       -> bit 16 set: width = 4
        //   4 bits  0b1111        -> sign-extended -1               (out 4095)
        //   4 bits  0b1000        -> escape; 4 bits 0b1110: n+1 = 15 >= 4
        //                            -> width 16
        //   16 bits 0xF000        -> not in 32760..=32775 -> delta -4096 (out -1)
        // Set bits: 12, 17, 18, 33, 34..37, 41, 43..45, 58..61 (62 bits)
        // Bytes: 00 10 06 00 3E 3A 00 3C
        let block = [0x08, 0x00, 0x00, 0x10, 0x06, 0x00, 0x3E, 0x3A, 0x00, 0x3C];
        let (out, used) = decompress_it_sample(&block, 3, 3, true, false).unwrap();
        assert_eq!(out, vec![4096, 4095, -1]);
        assert_eq!(used, 10);
        let (out, _) = decompress_it_sample(&block, 3, 3, true, true).unwrap();
        assert_eq!(out, vec![4096, 8191, 8190]);
    }

    #[test]
    fn it214_round_trip_8bit() {
        let mut seed = 0xDEAD_BEEFu32;
        // Random noise, a smooth sine (small deltas) and extremes.
        let rnd: Vec<i16> = (0..5000)
            .map(|_| noise(&mut seed) as u8 as i8 as i16)
            .collect();
        let sine: Vec<i16> = (0..3000)
            .map(|i| ((i as f32 * 0.05).sin() * 100.0) as i16)
            .collect();
        let edges: Vec<i16> = [0, 127, -128, 127, -128, 0, 1, -1, 64, -64, 63, -63]
            .iter()
            .cycle()
            .take(500)
            .copied()
            .collect();
        for it215 in [false, true] {
            let stats = round_trip(&rnd, false, it215);
            // All three width-change methods were exercised.
            assert!(stats.iter().all(|&n| n > 0), "{stats:?}");
            round_trip(&sine, false, it215);
            round_trip(&edges, false, it215);
        }
        // More than one block (0x8000 samples each).
        let long: Vec<i16> = (0..0x8000 + 1234)
            .map(|i| ((i as f32 * 0.01).sin() * 90.0) as i16)
            .collect();
        round_trip(&long, false, false);
        round_trip(&long, false, true);
    }

    #[test]
    fn it214_round_trip_16bit() {
        let mut seed = 0x0BAD_F00Du32;
        let rnd: Vec<i16> = (0..4000).map(|_| noise(&mut seed) as u16 as i16).collect();
        let sine: Vec<i16> = (0..3000)
            .map(|i| ((i as f32 * 0.03).sin() * 20000.0) as i16)
            .collect();
        let edges: Vec<i16> = [0, 32767, -32768, 1, -1, 32760, -32760, 300, -300]
            .iter()
            .cycle()
            .take(600)
            .copied()
            .collect();
        for it215 in [false, true] {
            let stats = round_trip(&rnd, true, it215);
            assert!(stats.iter().all(|&n| n > 0), "{stats:?}");
            round_trip(&sine, true, it215);
            round_trip(&edges, true, it215);
        }
        let long: Vec<i16> = (0..0x4000 * 2 + 77)
            .map(|i| ((i as f32 * 0.002).sin() * 30000.0) as i16)
            .collect();
        round_trip(&long, true, false);
        round_trip(&long, true, true);
    }

    #[test]
    fn it214_corrupt_and_truncated_streams_error() {
        let block = [0x04, 0x00, 0x01, 0x04, 0xEA, 0x04];
        for len in 0..block.len() {
            assert!(decompress_it_sample(&block[..len], 4, 4, false, false).is_err());
        }
        // Asking for more samples than the block holds runs out of bits.
        assert!(decompress_it_sample(&block, 40, 40, false, false).is_err());
        // Width change to 0 (9 bits 0x1FF -> (0x1FF+1)&0xFF = 0) is invalid.
        let bad = [0x02, 0x00, 0xFF, 0x01];
        assert!(decompress_it_sample(&bad, 2, 2, false, false).is_err());
        // Random garbage never panics.
        let mut seed = 77u32;
        for _ in 0..300 {
            let len = noise(&mut seed) as usize % 64;
            let mut d: Vec<u8> = (0..len).map(|_| noise(&mut seed) as u8).collect();
            if d.len() >= 2 {
                let l = (d.len() - 2) as u16;
                d[..2].copy_from_slice(&l.to_le_bytes());
            }
            let _ = decompress_it_sample(&d, 100, 100, seed & 1 == 0, seed & 2 == 0);
        }
    }

    // ---- Synthetic IT file builder ----------------------------------------

    struct ItBuilder {
        orders: Vec<u8>,
        flags: u16,
        chan_pan: [u8; 64],
        instruments: Vec<Vec<u8>>,
        samples: Vec<(Vec<u8>, Vec<u8>)>, // header (80 bytes), data
        patterns: Vec<(u16, Vec<u8>)>,    // rows, packed data
        global_vol: u8,
    }

    impl ItBuilder {
        fn new() -> Self {
            let mut pan = [32u8; 64];
            pan[0] = 0;
            pan[1] = 64;
            ItBuilder {
                orders: Vec::new(),
                flags: 1 | 8,
                chan_pan: pan,
                instruments: Vec::new(),
                samples: Vec::new(),
                patterns: Vec::new(),
                global_vol: 128,
            }
        }

        #[allow(clippy::too_many_arguments)]
        fn sample(
            &mut self,
            name: &str,
            flags: u8,
            cvt: u8,
            frames: u32,
            loops: (u32, u32, u32, u32),
            c5: u32,
            gvl: u8,
            vol: u8,
            dfp: u8,
            data: Vec<u8>,
        ) {
            let mut h = vec![0u8; 0x50];
            h[0..4].copy_from_slice(b"IMPS");
            h[0x11] = gvl;
            h[0x12] = flags;
            h[0x13] = vol;
            h[0x14..0x14 + name.len()].copy_from_slice(name.as_bytes());
            h[0x2E] = cvt;
            h[0x2F] = dfp;
            h[0x30..0x34].copy_from_slice(&frames.to_le_bytes());
            h[0x34..0x38].copy_from_slice(&loops.0.to_le_bytes());
            h[0x38..0x3C].copy_from_slice(&loops.1.to_le_bytes());
            h[0x3C..0x40].copy_from_slice(&c5.to_le_bytes());
            h[0x40..0x44].copy_from_slice(&loops.2.to_le_bytes());
            h[0x44..0x48].copy_from_slice(&loops.3.to_le_bytes());
            h[0x4C] = 8; // vibrato speed
            h[0x4D] = 16; // depth
            h[0x4E] = 0; // rate
            h[0x4F] = 1; // ramp down
            self.samples.push((h, data));
        }

        fn build(&self) -> Vec<u8> {
            let mut out = vec![0u8; IT_HEADER_SIZE];
            out[0..4].copy_from_slice(b"IMPM");
            out[4..12].copy_from_slice(b"IT Test!");
            let put16 = |o: &mut Vec<u8>, at: usize, v: u16| {
                o[at..at + 2].copy_from_slice(&v.to_le_bytes())
            };
            put16(&mut out, 0x20, self.orders.len() as u16);
            put16(&mut out, 0x22, self.instruments.len() as u16);
            put16(&mut out, 0x24, self.samples.len() as u16);
            put16(&mut out, 0x26, self.patterns.len() as u16);
            put16(&mut out, 0x28, 0x0214);
            put16(&mut out, 0x2A, 0x0214);
            put16(&mut out, 0x2C, self.flags);
            out[0x30] = self.global_vol;
            out[0x31] = 48;
            out[0x32] = 4;
            out[0x33] = 150;
            out[0x34] = 128;
            out[0x40..0x80].copy_from_slice(&self.chan_pan);
            out[0x80..0xC0].fill(64);
            out.extend_from_slice(&self.orders);
            let ptr_base = out.len();
            let nptr = self.instruments.len() + self.samples.len() + self.patterns.len();
            out.resize(out.len() + nptr * 4, 0);
            let mut ptr_i = 0;
            let mut set_ptr = |o: &mut Vec<u8>, v: usize| {
                let at = ptr_base + ptr_i * 4;
                o[at..at + 4].copy_from_slice(&(v as u32).to_le_bytes());
                ptr_i += 1;
            };
            for ins in &self.instruments {
                let p = out.len();
                set_ptr(&mut out, p);
                out.extend_from_slice(ins);
            }
            let mut smp_hdr = Vec::new();
            for (h, _) in &self.samples {
                let p = out.len();
                set_ptr(&mut out, p);
                smp_hdr.push(p);
                out.extend_from_slice(h);
            }
            for (rows, packed) in &self.patterns {
                let p = out.len();
                set_ptr(&mut out, p);
                out.extend_from_slice(&(packed.len() as u16).to_le_bytes());
                out.extend_from_slice(&rows.to_le_bytes());
                out.extend_from_slice(&[0; 4]);
                out.extend_from_slice(packed);
            }
            for (i, (_, d)) in self.samples.iter().enumerate() {
                let p = out.len();
                let at = smp_hdr[i] + 0x48;
                out[at..at + 4].copy_from_slice(&(p as u32).to_le_bytes());
                out.extend_from_slice(d);
            }
            out
        }
    }

    fn envelope_bytes(flags: u8, nodes: &[(i8, u16)], lp: (u8, u8), sus: (u8, u8)) -> Vec<u8> {
        let mut e = vec![0u8; 82];
        e[0] = flags;
        e[1] = nodes.len() as u8;
        e[2] = lp.0;
        e[3] = lp.1;
        e[4] = sus.0;
        e[5] = sus.1;
        for (i, &(v, t)) in nodes.iter().enumerate() {
            e[6 + i * 3] = v as u8;
            e[7 + i * 3..9 + i * 3].copy_from_slice(&t.to_le_bytes());
        }
        e
    }

    fn instrument_bytes(
        name: &str,
        keyboard: &[(u8, u8); 120],
        vol_env: Vec<u8>,
        pan_env: Vec<u8>,
    ) -> Vec<u8> {
        let mut h = vec![0u8; 554];
        h[0..4].copy_from_slice(b"IMPI");
        h[0x14..0x16].copy_from_slice(&64u16.to_le_bytes()); // fadeout
        h[0x18] = 64; // global volume 64/128
        h[0x19] = 0x80; // no default pan
        h[0x20..0x20 + name.len()].copy_from_slice(name.as_bytes());
        for (i, &(n, s)) in keyboard.iter().enumerate() {
            h[0x40 + i * 2] = n;
            h[0x41 + i * 2] = s;
        }
        h[0x130..0x182].copy_from_slice(&vol_env);
        h[0x182..0x1D4].copy_from_slice(&pan_env);
        h
    }

    /// One packed IT event; `None` fields are not stored. `reuse` bits
    /// (0x10..0x80) ask the decoder to repeat the channel's last values.
    #[derive(Clone, Copy, Default)]
    struct Ev {
        ch: u8,
        note: Option<u8>,
        ins: Option<u8>,
        vol: Option<u8>,
        fx: Option<(u8, u8)>,
        reuse: u8,
    }

    fn pack_it(rows: usize, events: &[(usize, Ev)]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut last_mask = [0xFFu8; 64];
        for row in 0..rows {
            for &(r, e) in events {
                if r != row {
                    continue;
                }
                let mut mask = e.reuse;
                if e.note.is_some() {
                    mask |= 1;
                }
                if e.ins.is_some() {
                    mask |= 2;
                }
                if e.vol.is_some() {
                    mask |= 4;
                }
                if e.fx.is_some() {
                    mask |= 8;
                }
                let ch = e.ch as usize;
                if mask == last_mask[ch] {
                    out.push(e.ch + 1);
                } else {
                    out.push((e.ch + 1) | 0x80);
                    out.push(mask);
                    last_mask[ch] = mask;
                }
                if let Some(n) = e.note {
                    out.push(n);
                }
                if let Some(i) = e.ins {
                    out.push(i);
                }
                if let Some(v) = e.vol {
                    out.push(v);
                }
                if let Some((c, p)) = e.fx {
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

    fn sample_it(use_instruments: bool) -> Vec<u8> {
        let mut b = ItBuilder::new();
        if use_instruments {
            b.flags |= 4;
        }
        b.orders = vec![0, 254, 1, 255, 0];
        b.global_vol = 96;
        // Sample 1: 8-bit signed, looped ping-pong, IT2.14 compressed.
        let tri: Vec<i16> = (0..200).map(|i| ((i % 50) as i16 - 25) * 4).collect();
        b.sample(
            "Tri8",
            1 | 8 | 0x10 | 0x40,
            1,
            200,
            (20, 180, 0, 0),
            8363,
            64,
            48,
            0,
            compress(&tri, false, false),
        );
        // Sample 2: 16-bit unsigned, uncompressed, sustain loop only, C5 = 2x.
        let mut d16 = Vec::new();
        for i in 0..300u32 {
            let v: u16 = if (i / 25) % 2 == 0 { 0xA000 } else { 0x6000 };
            d16.extend_from_slice(&v.to_le_bytes());
        }
        b.sample(
            "Sq16",
            1 | 2 | 0x20,
            0,
            300,
            (0, 0, 50, 250),
            16726,
            32,
            64,
            0x80 | 16,
            d16,
        );
        // Sample 3: 16-bit IT2.15 compressed sine.
        let sine: Vec<i16> = (0..400)
            .map(|i| ((i as f32 * 0.2).sin() * 12000.0) as i16)
            .collect();
        b.sample(
            "Sine215",
            1 | 2 | 8 | 0x10,
            1 | 4,
            400,
            (0, 400, 0, 0),
            8363,
            64,
            64,
            0,
            compress(&sine, true, true),
        );
        if use_instruments {
            let mut kb = [(0u8, 0u8); 120];
            for (i, k) in kb.iter_mut().enumerate() {
                *k = (i as u8, if i < 60 { 1 } else { 2 });
            }
            // Drum-style key: B-6 plays sample 3 at C-5.
            kb[95] = (60, 3);
            let mut nodes = Vec::new();
            for i in 0..16u16 {
                nodes.push(((64 - (i as i32 * 4)) as i8, i * 10));
            }
            let vol = envelope_bytes(1 | 2 | 4, &nodes, (3, 9), (5, 5));
            let pan = envelope_bytes(1, &[(-32, 0), (32, 20)], (0, 0), (0, 0));
            b.instruments.push(instrument_bytes("Lead", &kb, vol, pan));
            b.instruments.push(instrument_bytes(
                "NoEnv",
                &[(60, 2); 120],
                envelope_bytes(0, &[], (0, 0), (0, 0)),
                envelope_bytes(0, &[], (0, 0), (0, 0)),
            ));
        }
        // Pattern 0: 32 rows; channel 0, 1 and 5 used (2..4 empty).
        let ev = |ch: u8| Ev {
            ch,
            ..Ev::default()
        };
        b.patterns.push((
            32,
            pack_it(
                32,
                &[
                    (
                        0,
                        Ev {
                            note: Some(60),
                            ins: Some(1),
                            vol: Some(32),
                            fx: fx('A', 3),
                            ..ev(0)
                        },
                    ),
                    (
                        0,
                        Ev {
                            note: Some(72),
                            ins: Some(2),
                            vol: Some(130),
                            fx: fx('D', 0x0F),
                            ..ev(1)
                        },
                    ),
                    (
                        0,
                        Ev {
                            note: Some(48),
                            ins: Some(1),
                            ..ev(5)
                        },
                    ),
                    // Reuse last note/instrument/volume via mask bits 0x10..0x40.
                    (
                        1,
                        Ev {
                            reuse: 0x10 | 0x20 | 0x40,
                            fx: fx('E', 0xF3),
                            ..ev(0)
                        },
                    ),
                    (
                        1,
                        Ev {
                            vol: Some(70),
                            ..ev(1)
                        },
                    ), // fine vol up 5
                    (
                        2,
                        Ev {
                            reuse: 0x80,
                            ..ev(0)
                        },
                    ), // repeat E F3
                    (
                        2,
                        Ev {
                            vol: Some(110),
                            ..ev(1)
                        },
                    ), // pitch down 5 -> 2 14
                    (
                        3,
                        Ev {
                            note: Some(255),
                            ..ev(0)
                        },
                    ),
                    (
                        3,
                        Ev {
                            note: Some(254),
                            fx: fx('C', 20),
                            ..ev(1)
                        },
                    ),
                    (
                        4,
                        Ev {
                            note: Some(130),
                            ..ev(0)
                        },
                    ), // note fade
                    (
                        4,
                        Ev {
                            vol: Some(195),
                            fx: fx('H', 0x48),
                            ..ev(1)
                        },
                    ), // tone porta g2 + vibrato
                    (
                        5,
                        Ev {
                            fx: fx('W', 0x40),
                            ..ev(0)
                        },
                    ),
                    (
                        5,
                        Ev {
                            fx: fx('P', 0x02),
                            ..ev(1)
                        },
                    ),
                    (
                        6,
                        Ev {
                            fx: fx('V', 0x40),
                            ..ev(0)
                        },
                    ),
                    (
                        6,
                        Ev {
                            fx: fx('X', 0x20),
                            ..ev(1)
                        },
                    ),
                    (
                        7,
                        Ev {
                            fx: fx('M', 0x20),
                            ..ev(0)
                        },
                    ),
                    (
                        7,
                        Ev {
                            fx: fx('T', 0x05),
                            ..ev(1)
                        },
                    ),
                    (
                        8,
                        Ev {
                            vol: Some(205),
                            ..ev(0)
                        },
                    ), // vibrato depth 2
                    (
                        8,
                        Ev {
                            fx: fx('S', 0x91),
                            ..ev(1)
                        },
                    ),
                ],
            ),
        ));
        // Pattern 1: 64 rows, drum key on channel 0.
        b.patterns.push((
            64,
            pack_it(
                64,
                &[
                    (
                        0,
                        Ev {
                            note: Some(95),
                            ins: Some(1),
                            ..ev(0)
                        },
                    ),
                    (
                        0,
                        Ev {
                            note: Some(60),
                            ins: Some(if use_instruments { 2 } else { 3 }),
                            ..ev(1)
                        },
                    ),
                    (
                        2,
                        Ev {
                            fx: fx('B', 0),
                            ..ev(0)
                        },
                    ),
                ],
            ),
        ));
        b.build()
    }

    #[test]
    fn it_header_orders_channels() {
        let (m, notes) = parse_it_with_notes(&sample_it(true)).unwrap();
        assert_eq!(m.name, "IT Test!");
        assert_eq!(m.tracker, "IT import");
        assert_eq!(m.orders, vec![0, 1]);
        assert_eq!(m.patterns.len(), 2);
        assert_eq!(m.patterns[0].rows, 32);
        assert_eq!(m.patterns[1].rows, 64);
        assert_eq!(m.channels, 4); // IT channels 0, 1, 5 -> 3 -> 4
        assert_eq!((m.speed, m.bpm), (4, 150));
        assert!(m.linear());
        assert!(
            notes.iter().any(|n| n.contains("channel volume")),
            "{notes:?}"
        );
        assert!(
            notes.iter().any(|n| n.contains("tempo slides")),
            "{notes:?}"
        );
    }

    #[test]
    fn it_pattern_conversion() {
        let m = parse_it(&sample_it(true)).unwrap();
        let ch = m.channels;
        let p = &m.patterns[0];
        let c = |r: usize, c: usize| p.get(r, c, ch);
        assert_eq!(
            (c(0, 0).note, c(0, 0).instrument, c(0, 0).volume),
            (49, 1, 0x10 + 32)
        );
        assert_eq!((c(0, 0).effect, c(0, 0).param), (FX_SET_SPEED, 3));
        // Volume column panning 2/64 -> P0 (0xC0 | (8 >> 4)).
        assert_eq!((c(0, 1).note, c(0, 1).volume), (61, 0xC0));
        assert_eq!((c(0, 1).effect, c(0, 1).param), (FX_VOLUME_SLIDE, 0x0F));
        assert_eq!(c(0, 2).note, 37); // IT channel 5 -> XM channel 2
                                      // Mask reuse: row 1 repeats note/instrument/volume of row 0.
        assert_eq!(
            (c(1, 0).note, c(1, 0).instrument, c(1, 0).volume),
            (49, 1, 0x10 + 32)
        );
        assert_eq!((c(1, 0).effect, c(1, 0).param), (FX_EXTENDED, 0x23));
        assert_eq!(c(1, 1).volume, 0x95);
        assert_eq!((c(2, 0).effect, c(2, 0).param), (FX_EXTENDED, 0x23));
        // Volume column pitch slide moved to the effect column.
        assert_eq!(
            (c(2, 1).volume, c(2, 1).effect, c(2, 1).param),
            (0, FX_PORTA_DOWN, 20)
        );
        assert_eq!(c(3, 0).note, NOTE_OFF);
        // Note cut next to a pattern break -> volume 0.
        assert_eq!((c(3, 1).note, c(3, 1).volume), (0, 0x10));
        assert_eq!((c(3, 1).effect, c(3, 1).param), (FX_PATTERN_BREAK, 0x20));
        assert_eq!(c(4, 0).note, NOTE_OFF); // note fade
                                            // Tone porta in the volume column falls back to Fx next to vibrato,
                                            // vibrato depth halved (IT new effects): H48 -> 444.
        assert_eq!(
            (c(4, 1).volume, c(4, 1).effect, c(4, 1).param),
            (0xF1, FX_VIBRATO, 0x44)
        );
        assert_eq!(
            (c(5, 0).effect, c(5, 0).param),
            (FX_GLOBAL_VOLUME_SLIDE, 0x20)
        );
        assert_eq!((c(5, 1).effect, c(5, 1).param), (FX_PANNING_SLIDE, 0x80));
        assert_eq!(
            (c(6, 0).effect, c(6, 0).param),
            (FX_SET_GLOBAL_VOLUME, 0x20)
        );
        assert_eq!((c(6, 1).effect, c(6, 1).param), (FX_SET_PANNING, 0x20));
        assert!(!c(7, 0).has_effect());
        assert!(!c(7, 1).has_effect());
        assert_eq!(c(8, 0).volume, 0xB2);
        assert!(!c(8, 1).has_effect());
    }

    #[test]
    fn it_samples_instrument_mode() {
        let m = parse_it(&sample_it(true)).unwrap();
        let lead = &m.instruments[0];
        assert_eq!(lead.name, "Lead");
        // Slots: (smp1, 0), (smp2, 0), (smp3, transposed) -> 3 samples.
        assert_eq!(lead.samples.len(), 3);
        // XM key 0 (C-0) = IT C-1 -> sample 1; key 48 (C-4 = IT C-5) -> sample 2.
        assert_eq!(lead.sample_map[0], 0);
        assert_eq!(lead.sample_map[47], 0);
        assert_eq!(lead.sample_map[48], 1);
        assert_eq!(lead.sample_map[83], 2); // IT key 95 -> XM key 83
        let s1 = &lead.samples[0];
        assert_eq!(s1.data.len(), 200);
        assert_eq!(s1.loop_type, LoopType::PingPong);
        assert_eq!((s1.loop_start, s1.loop_length), (20, 160));
        assert_eq!(s1.volume, 48);
        // Instrument global volume 64/128 folded into the data.
        assert!((s1.data[0] - (-100.0 / 128.0) * 0.5).abs() < 1e-6);
        let s2 = &lead.samples[1];
        assert_eq!(s2.bits, 16);
        assert_eq!(s2.loop_type, LoopType::Forward); // sustain loop used
        assert_eq!((s2.loop_start, s2.loop_length), (50, 200));
        assert_eq!(s2.rel_note, 12);
        assert_eq!(s2.panning, 64); // DfP 16 * 4
                                    // Unsigned 0xA000 -> 0x2000 -> 0.25, times 0.5 (ins) * 0.5 (sample GvL 32).
        assert!((s2.data[0] - 0.25 * 0.25).abs() < 1e-5);
        let s3 = &lead.samples[2];
        // IT key 95 maps to C-5 (60): transpose -35 semitones.
        assert_eq!(s3.rel_note, -35);
        assert_eq!(s3.data.len(), 400);
        // Vibrato: ramp down -> XM 2, depth 16/4.
        assert_eq!(
            (lead.vibrato.kind, lead.vibrato.depth, lead.vibrato.rate),
            (2, 4, 8)
        );
        // Fadeout 64 * 32.
        assert_eq!(lead.fadeout, 2048);
        // 16-node envelope reduced to 12 with loop (3..9) and sustain (5) kept.
        let env = &lead.vol_env;
        assert_eq!(env.points.len(), 12);
        assert!(env.sustain_enabled() && env.loop_enabled());
        assert_eq!(env.points[env.loop_start as usize], (30, 52));
        assert_eq!(env.points[env.loop_end as usize], (90, 28));
        assert_eq!(env.points[env.sustain as usize], (50, 44));
        assert_eq!(env.points[0], (0, 64));
        assert_eq!(*env.points.last().unwrap(), (150, 4));
        assert_eq!(lead.pan_env.points, vec![(0, 0), (20, 64)]);
        // Instrument without a volume envelope but with fadeout gets a
        // sustained flat envelope.
        let ne = &m.instruments[1];
        assert!(ne.vol_env.sustain_enabled());
        assert_eq!(ne.samples.len(), 1);
    }

    #[test]
    fn it_sample_mode_and_panning() {
        let m = parse_it(&sample_it(false)).unwrap();
        assert_eq!(m.instruments[0].name, "Tri8");
        assert_eq!(m.instruments[1].samples[0].panning, 64);
        assert_eq!(m.instruments[2].samples[0].data.len(), 400);
        let ch = m.channels;
        // Channel 0 is hard left (pan 0): instrument rows get P0 in the volume
        // column when it is free. Row 0 has a volume, so 8xx can't be added
        // either (A03 is there) - pattern 1 row 0 shows the injection.
        assert_eq!(m.patterns[1].get(0, 0, ch).volume, 0xC0);
        // Channel 1 (pan 64 -> 255) with sample 3 (no own pan).
        assert_eq!(m.patterns[1].get(0, 1, ch).volume, 0xCF);
        // Initial global volume 96/128 -> G30 on the first free row-0 slot.
        let row0: Vec<Cell> = (0..ch).map(|c| m.patterns[0].get(0, c, ch)).collect();
        assert!(row0
            .iter()
            .any(|c| c.effect == FX_SET_GLOBAL_VOLUME && c.param == 48));
    }

    #[test]
    fn it_truncated_files_never_panic_and_only_load_with_a_note() {
        let data = sample_it(true);
        let mut shortened = 0;
        for len in 0..data.len() {
            let r = std::panic::catch_unwind(|| parse_it_with_notes(&data[..len]))
                .unwrap_or_else(|_| panic!("panic at length {len}"));
            // Cut inside sample data, the song loads with the sample
            // shortened or emptied, and says so; anywhere else it fails.
            if let Ok((_, notes)) = r {
                shortened += 1;
                assert!(
                    notes
                        .iter()
                        .any(|n| n.contains("shortened") || n.contains("left empty")),
                    "truncated IT at {len} bytes loaded without a note"
                );
            }
        }
        assert!(shortened > 0, "no truncated length kept its song");
        assert!(parse_it(&data).is_ok());
    }

    #[test]
    fn it_corrupt_bytes_never_panic() {
        let data = sample_it(true);
        let mut seed = 0xC0FFEEu32;
        for _ in 0..400 {
            let mut d = data.clone();
            for _ in 0..8 {
                let at = noise(&mut seed) as usize % d.len();
                d[at] = noise(&mut seed) as u8;
            }
            let _ = parse_it(&d);
        }
    }

    #[test]
    fn it_renders_audio_and_saves_as_xm() {
        for mode in [true, false] {
            let m = parse_it(&sample_it(mode)).unwrap();
            let audio = crate::engine::render_module(&m, 22050, 2.0);
            assert!(audio.iter().all(|v| v.is_finite()));
            let peak = audio.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.01, "render is silent (peak {peak})");
            let xm = crate::xm::write_xm(&m).unwrap();
            let back = crate::xm::parse_xm(&xm).unwrap();
            assert_eq!(back.channels, m.channels);
            assert_eq!(back.orders, m.orders);
            assert_eq!(back.patterns[0].rows, 32);
            assert_eq!(back.patterns[0].cells, m.patterns[0].cells);
            assert_eq!(
                back.instruments[0].samples.len(),
                m.instruments[0].samples.len()
            );
            assert_eq!(back.instruments[0].vol_env, m.instruments[0].vol_env);
        }
    }
}
