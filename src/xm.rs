//! FastTracker II Extended Module (.xm) reader and writer.
//!
//! Layout reference: the official XM format specification (version 0x0104) and
//! the field sizes used by FastTracker II. No third-party source code is used.

use std::fs;
use std::path::Path;

use crate::error::{format_err, Ft2Error, Result};
use crate::model::*;

const XM_SIGNATURE: &[u8; 17] = b"Extended Module: ";
const XM_EOF: u8 = 0x1A;
const XM_VERSION_104: u16 = 0x0104;
const XM_HEADER_SIZE: u32 = 276;
const XM_INSTRUMENT_HEADER_SIZE: u32 = 263;
const XM_SAMPLE_HEADER_SIZE: u32 = 40;
const XM_MAX_SAMPLE_BYTES: usize = 64 * 1024 * 1024;

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(data: &'a [u8]) -> Self {
        Reader { data, pos: 0 }
    }

    fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn seek(&mut self, pos: usize) {
        self.pos = pos.min(self.data.len());
    }

    fn skip(&mut self, n: usize) {
        self.pos = self.pos.saturating_add(n).min(self.data.len());
    }

    fn take(&mut self, n: usize) -> Result<&'a [u8]> {
        if self.remaining() < n {
            return format_err(format!(
                "unexpected end of file at offset {} (need {} bytes, have {})",
                self.pos,
                n,
                self.remaining()
            ));
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn take_available(&mut self, n: usize) -> &'a [u8] {
        let n = n.min(self.remaining());
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        s
    }

    fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }

    fn u16(&mut self) -> Result<u16> {
        let b = self.take(2)?;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    fn u32(&mut self) -> Result<u32> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

fn read_u16(b: &[u8], off: usize) -> u16 {
    if off + 2 <= b.len() {
        u16::from_le_bytes([b[off], b[off + 1]])
    } else {
        0
    }
}

fn read_u32(b: &[u8], off: usize) -> u32 {
    if off + 4 <= b.len() {
        u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
    } else {
        0
    }
}

/// Decode an XM fixed-length text field: stop at NUL, trim trailing spaces,
/// replace control/non-ASCII bytes with '?'.
fn decode_name(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let mut s = String::with_capacity(end);
    for &b in &bytes[..end] {
        if (0x20..=0x7E).contains(&b) {
            s.push(b as char);
        } else if b == b'\t' {
            s.push(' ');
        } else {
            s.push('?');
        }
    }
    s.trim_end().to_string()
}

fn encode_name(s: &str, len: usize, pad: u8) -> Vec<u8> {
    let mut out = vec![pad; len];
    for (i, ch) in s.chars().take(len).enumerate() {
        let b = ch as u32;
        out[i] = if b < 128 && b >= 0x20 {
            b as u8
        } else if b < 128 {
            b'?'
        } else {
            b'?'
        };
    }
    out
}

fn decode_sample_data(bytes: &[u8], sixteen_bit: bool) -> Vec<f32> {
    if sixteen_bit {
        let mut out = Vec::with_capacity(bytes.len() / 2);
        let mut acc: i16 = 0;
        for chunk in bytes.chunks_exact(2) {
            let delta = i16::from_le_bytes([chunk[0], chunk[1]]);
            acc = acc.wrapping_add(delta);
            out.push(acc as f32 / 32768.0);
        }
        out
    } else {
        let mut out = Vec::with_capacity(bytes.len());
        let mut acc: i8 = 0;
        for &b in bytes {
            acc = acc.wrapping_add(b as i8);
            out.push(acc as f32 / 128.0);
        }
        out
    }
}

/// Parse an XM file from bytes.
pub fn parse_xm(data: &[u8]) -> Result<Module> {
    if data.len() < 80 {
        return format_err("file is too small to be an XM module");
    }
    if &data[0..17] != XM_SIGNATURE {
        return format_err("missing 'Extended Module: ' signature");
    }
    let name = decode_name(&data[17..37]);
    if data[37] != XM_EOF {
        // A handful of broken files omit the DOS EOF marker; do not reject them.
    }
    let tracker = decode_name(&data[38..58]);
    let version = read_u16(data, 58);
    let header_size = read_u32(data, 60);

    let mut r = Reader::new(data);
    r.seek(64);
    let song_length = r.u16()? as usize;
    let restart_pos = r.u16()?;
    let num_channels_raw = r.u16()?;
    let num_patterns_raw = r.u16()?;
    let num_instruments_raw = r.u16()?;
    let flags = r.u16()?;
    let speed = r.u16()?;
    let bpm = r.u16()?;

    if num_channels_raw == 0 || num_channels_raw > MAX_CHANNELS as u16 {
        return format_err(format!(
            "unsupported channel count {num_channels_raw} (1..32 supported)"
        ));
    }
    let channels = num_channels_raw as usize;
    let num_patterns = (num_patterns_raw as usize).min(MAX_PATTERNS);
    let num_instruments = (num_instruments_raw as usize).min(MAX_INSTRUMENTS);

    // Order table lives at fixed offset 80 and is 256 bytes long.
    let mut orders: Vec<u16> = Vec::with_capacity(256);
    if data.len() >= 336 {
        for i in 0..256 {
            orders.push(data[80 + i] as u16);
        }
    } else {
        r.seek(80);
        for _ in 0..256 {
            orders.push(r.u8().unwrap_or(0) as u16);
        }
    }
    let song_length = song_length.clamp(1, MAX_ORDERS);
    orders.truncate(song_length);

    if header_size < 20 {
        return format_err(format!("invalid XM header size {header_size}"));
    }
    let pattern_start = 60usize.saturating_add(header_size as usize);
    if pattern_start > data.len() {
        return format_err("XM header size points past end of file");
    }
    r.seek(pattern_start);

    // ---- Patterns -------------------------------------------------------
    let mut patterns: Vec<Pattern> = Vec::with_capacity(num_patterns.max(1));
    for p_idx in 0..num_patterns {
        if r.remaining() < 8 {
            patterns.push(Pattern::new(DEFAULT_ROWS, channels));
            continue;
        }
        let pat_header_len = r.u32()? as usize;
        if pat_header_len < 8 {
            return format_err(format!(
                "pattern {p_idx} has invalid header length {pat_header_len}"
            ));
        }
        let _pack_type = r.u8()?;
        let (rows, packed_size) = if version < 0x0103 {
            let rows = r.u8()? as usize + 1;
            let packed = r.u16()? as usize;
            (rows, packed)
        } else {
            let rows = r.u16()? as usize;
            let packed = r.u16()? as usize;
            (rows, packed)
        };
        // Skip any extra pattern header bytes.
        let consumed = if version < 0x0103 { 8 } else { 9 };
        if pat_header_len > consumed {
            r.skip(pat_header_len - consumed);
        }
        let rows = if rows == 0 {
            DEFAULT_ROWS
        } else {
            rows.clamp(1, MAX_ROWS)
        };
        let packed = r.take_available(packed_size);
        let mut pattern = Pattern::new(rows, channels);
        unpack_pattern(packed, &mut pattern, channels);
        patterns.push(pattern);
    }
    if patterns.is_empty() {
        patterns.push(Pattern::new(DEFAULT_ROWS, channels));
    }

    // ---- Instruments ----------------------------------------------------
    let mut instruments: Vec<Instrument> = Vec::with_capacity(MAX_INSTRUMENTS);
    for ins_idx in 0..num_instruments {
        if r.remaining() < 4 {
            break;
        }
        let start = r.pos;
        let raw_size = r.u32()?;
        let header_size = if raw_size == 0 {
            XM_INSTRUMENT_HEADER_SIZE
        } else {
            raw_size
        } as usize;
        if header_size < 4 {
            return format_err(format!(
                "instrument {} has invalid header size {header_size}",
                ins_idx + 1
            ));
        }
        let total_avail = r.remaining() + 4;
        let avail = header_size.min(total_avail);
        let hdr = &data[start..start + avail];
        r.seek(start + avail);

        if header_size < 29 || hdr.len() < 29 {
            instruments.push(Instrument::default());
            continue;
        }

        let mut ins = Instrument::default();
        ins.name = decode_name(&hdr[4..26.min(hdr.len())]);
        let num_samples = read_u16(hdr, 27) as usize;
        let sample_header_size = if hdr.len() >= 33 {
            let v = read_u32(hdr, 29) as usize;
            if v < 40 {
                40
            } else {
                v
            }
        } else {
            40
        };

        // Sample map (96 bytes at offset 33).
        if hdr.len() >= 129 {
            ins.sample_map.copy_from_slice(&hdr[33..129]);
        }

        // Envelopes, vibrato, fadeout (offsets follow the 263-byte FT2 header).
        if hdr.len() >= 241 {
            ins.vol_env = parse_envelope(
                &hdr[129..177],
                hdr[225],
                hdr[227],
                hdr[228],
                hdr[229],
                hdr[233],
            );
            ins.pan_env = parse_envelope(
                &hdr[177..225],
                hdr[226],
                hdr[230],
                hdr[231],
                hdr[232],
                hdr[234],
            );
            ins.vibrato = Vibrato {
                kind: hdr[235] & 3,
                sweep: hdr[236],
                depth: hdr[237],
                rate: hdr[238],
            };
            ins.fadeout = read_u16(hdr, 239).min(0x0FFF);
        }

        // Sample headers are read relative to the true end of the declared header.
        let mut sample_metas: Vec<SampleMeta> = Vec::new();
        if header_size >= 33 && hdr.len() >= 33 {
            // Note: if a malformed file declared fewer header bytes than we consumed above,
            // we still keep the cursor at start+header_size per spec.
            r.seek(start.saturating_add(header_size).min(data.len()));
            let count = num_samples.min(64);
            for _ in 0..count {
                if r.remaining() < 40 {
                    break;
                }
                let sh = r.take(40)?;
                let raw_len = read_u32(sh, 0) as usize;
                let raw_loop_start = read_u32(sh, 4) as usize;
                let raw_loop_len = read_u32(sh, 8) as usize;
                let vol = sh[12].min(64);
                let finetune = sh[13] as i8;
                let sflags = sh[14];
                let pan = sh[15];
                let rel_note = sh[16] as i8;
                let reserved = sh[17];
                let sname = decode_name(&sh[18..40]);
                let sixteen = sflags & 0x10 != 0;
                let stereo = sflags & 0x20 != 0;
                let compressed = reserved == 0xAD;
                let frame_div = if sixteen { 2 } else { 1 };
                let stored_bytes = raw_len.min(XM_MAX_SAMPLE_BYTES);
                let sample_header_size = sample_header_size.max(40);
                if sample_header_size > 40 {
                    r.skip(sample_header_size - 40);
                }
                sample_metas.push(SampleMeta {
                    name: sname,
                    stored_bytes,
                    loop_start: raw_loop_start / frame_div,
                    loop_len: raw_loop_len / frame_div,
                    volume: vol,
                    finetune,
                    flags: sflags,
                    panning: pan,
                    rel_note,
                    sixteen,
                    stereo,
                    compressed,
                });
                let _ = raw_loop_len;
            }

            // Sample data blocks follow all sample headers of this instrument.
            let mut retained: Vec<Sample> = Vec::new();
            for (j, meta) in sample_metas.iter().enumerate() {
                let bytes = if meta.compressed {
                    // ADPCM XMs are not part of the base FT2 format; skip conservatively.
                    &[][..]
                } else {
                    r.take_available(meta.stored_bytes)
                };
                if j >= MAX_SAMPLES_PER_INSTRUMENT {
                    continue;
                }
                let mut sample = Sample {
                    name: meta.name.clone(),
                    data: Vec::new(),
                    volume: meta.volume,
                    finetune: meta.finetune,
                    panning: meta.panning,
                    rel_note: meta.rel_note,
                    loop_start: 0,
                    loop_length: 0,
                    loop_type: LoopType::None,
                    bits: if meta.sixteen { 16 } else { 8 },
                };
                if !meta.stereo && !meta.compressed {
                    let data = decode_sample_data(bytes, meta.sixteen);
                    let frames = data.len();
                    sample.data = data;
                    let has_loop = meta.flags & 0x03 != 0;
                    if has_loop && frames > 0 {
                        let ping = meta.flags & 0x02 != 0;
                        let ls = meta.loop_start.min(frames);
                        let mut ll = meta.loop_len.min(frames.saturating_sub(ls));
                        if ll >= 2 {
                            sample.loop_start = ls as u32;
                            sample.loop_length = ll as u32;
                            sample.loop_type = if ping {
                                LoopType::PingPong
                            } else {
                                LoopType::Forward
                            };
                        } else {
                            ll = 0;
                            let _ = ll;
                        }
                    }
                }
                retained.push(sample);
            }
            ins.samples = retained;
        } else {
            ins.samples.clear();
        }

        // Validate map entries: FT2 clears entries pointing at missing samples.
        for m in ins.sample_map.iter_mut() {
            if *m as usize >= ins.samples.len() {
                *m = 0;
            }
        }
        instruments.push(ins);
    }

    let mut module = Module {
        name,
        tracker,
        version,
        orders,
        restart_pos,
        channels,
        patterns,
        instruments,
        flags,
        speed,
        bpm,
        arranger: None,
        path: None,
        modified: false,
    };
    // Fill missing instrument slots and repair any odd values.
    module.sanitize();
    // Note: sanitize clamps speed/bpm; XM spec allows speed 1..31, BPM 32..255.
    Ok(module)
}

struct SampleMeta {
    name: String,
    stored_bytes: usize,
    loop_start: usize,
    loop_len: usize,
    volume: u8,
    finetune: i8,
    flags: u8,
    panning: u8,
    rel_note: i8,
    sixteen: bool,
    stereo: bool,
    compressed: bool,
}

fn parse_envelope(
    raw: &[u8],
    num_points: u8,
    sustain: u8,
    loop_start: u8,
    loop_end: u8,
    flags: u8,
) -> Envelope {
    let count = (num_points as usize).min(MAX_ENVELOPE_POINTS);
    let mut points = Vec::with_capacity(count);
    for i in 0..count {
        let off = i * 4;
        if off + 4 > raw.len() {
            break;
        }
        let x = read_u16(raw, off);
        let y = read_u16(raw, off + 2).min(64);
        points.push((x, y));
    }
    Envelope {
        points,
        sustain,
        loop_start,
        loop_end,
        flags,
    }
}

fn unpack_pattern(packed: &[u8], pattern: &mut Pattern, channels: usize) {
    let rows = pattern.rows;
    let mut p = 0usize;
    let len = packed.len();
    'outer: for row in 0..rows {
        for ch in 0..channels {
            if p >= len {
                break 'outer;
            }
            let b = packed[p];
            p += 1;
            let mut cell = Cell::default();
            if b & 0x80 != 0 {
                if b & 0x01 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.note = packed[p];
                    p += 1;
                }
                if b & 0x02 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.instrument = packed[p];
                    p += 1;
                }
                if b & 0x04 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.volume = packed[p];
                    p += 1;
                }
                if b & 0x08 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.effect = packed[p];
                    p += 1;
                }
                if b & 0x10 != 0 {
                    if p >= len {
                        break 'outer;
                    }
                    cell.param = packed[p];
                    p += 1;
                }
            } else {
                if p + 4 > len {
                    break 'outer;
                }
                cell.note = b;
                cell.instrument = packed[p];
                cell.volume = packed[p + 1];
                cell.effect = packed[p + 2];
                cell.param = packed[p + 3];
                p += 4;
            }
            // Normalize stray note values.
            if cell.note > NOTE_OFF {
                cell.note = 0;
            }
            if cell.instrument > MAX_INSTRUMENTS as u8 {
                cell.instrument = 0;
            }
            pattern.set(row, ch, channels, cell);
        }
    }
}

fn pack_pattern(pattern: &Pattern, channels: usize) -> Result<Vec<u8>> {
    let mut out: Vec<u8> = Vec::new();
    for row in 0..pattern.rows {
        for ch in 0..channels {
            let cell = pattern.get(row, ch, channels);
            let mut mask = 0u8;
            if cell.note != 0 {
                mask |= 0x01;
            }
            if cell.instrument != 0 {
                mask |= 0x02;
            }
            if cell.volume != 0 {
                mask |= 0x04;
            }
            let has_fx = cell.effect != 0 || cell.param != 0;
            if has_fx {
                mask |= 0x08 | 0x10;
            }
            out.push(0x80 | mask);
            if mask & 0x01 != 0 {
                out.push(cell.note);
            }
            if mask & 0x02 != 0 {
                out.push(cell.instrument);
            }
            if mask & 0x04 != 0 {
                out.push(cell.volume);
            }
            if mask & 0x08 != 0 {
                out.push(cell.effect);
            }
            if mask & 0x10 != 0 {
                out.push(cell.param);
            }
        }
    }
    if out.len() > u16::MAX as usize {
        return format_err(format!(
            "pattern with {} rows x {} channels is too large for the XM packed pattern limit",
            pattern.rows, channels
        ));
    }
    Ok(out)
}

fn write_envelope(buf: &mut [u8], off: usize, env: &Envelope) {
    for i in 0..MAX_ENVELOPE_POINTS {
        let (x, y) = env.points.get(i).copied().unwrap_or((0, 0));
        let x = x.min(u16::MAX);
        let y = y.min(64);
        buf[off + i * 4..off + i * 4 + 2].copy_from_slice(&x.to_le_bytes());
        buf[off + i * 4 + 2..off + i * 4 + 4].copy_from_slice(&y.to_le_bytes());
    }
}

fn write_instrument(out: &mut Vec<u8>, ins: &Instrument) -> Result<()> {
    let samples: Vec<&Sample> = ins
        .samples
        .iter()
        .take(MAX_SAMPLES_PER_INSTRUMENT)
        .collect();
    if samples.is_empty() {
        // 29-byte empty FT2 instrument header.
        out.extend_from_slice(&29u32.to_le_bytes());
        out.extend_from_slice(&encode_name(&ins.name, 22, 0));
        out.push(0);
        out.extend_from_slice(&0u16.to_le_bytes());
        return Ok(());
    }

    let mut hdr = vec![0u8; XM_INSTRUMENT_HEADER_SIZE as usize];
    hdr[0..4].copy_from_slice(&XM_INSTRUMENT_HEADER_SIZE.to_le_bytes());
    hdr[4..26].copy_from_slice(&encode_name(&ins.name, 22, 0));
    hdr[26] = 0;
    hdr[27..29].copy_from_slice(&(samples.len() as u16).to_le_bytes());
    hdr[29..33].copy_from_slice(&XM_SAMPLE_HEADER_SIZE.to_le_bytes());

    let n = samples.len() as u8;
    for (i, &m) in ins.sample_map.iter().enumerate().take(96) {
        hdr[33 + i] = if m < n { m } else { 0 };
    }

    let vol_env = &ins.vol_env;
    let pan_env = &ins.pan_env;
    write_envelope(&mut hdr, 129, vol_env);
    write_envelope(&mut hdr, 177, pan_env);
    let vcount = vol_env.point_count().min(12) as u8;
    let pcount = pan_env.point_count().min(12) as u8;
    hdr[225] = vcount;
    hdr[226] = pcount;
    if vcount > 0 {
        let last = vcount - 1;
        hdr[227] = vol_env.sustain.min(last);
        hdr[228] = vol_env.loop_start.min(last);
        hdr[229] = vol_env.loop_end.min(last);
    }
    if pcount > 0 {
        let last = pcount - 1;
        hdr[230] = pan_env.sustain.min(last);
        hdr[231] = pan_env.loop_start.min(last);
        hdr[232] = pan_env.loop_end.min(last);
    }
    hdr[233] = vol_env.flags;
    hdr[234] = pan_env.flags;
    hdr[235] = ins.vibrato.kind & 3;
    hdr[236] = ins.vibrato.sweep;
    hdr[237] = ins.vibrato.depth;
    hdr[238] = ins.vibrato.rate;
    hdr[239..241].copy_from_slice(&ins.fadeout.min(0x0FFF).to_le_bytes());
    out.extend_from_slice(&hdr);

    // Sample headers (all sizes in bytes; 16-bit counts are doubled).
    for s in &samples {
        let frames = s.data.len().min(MAX_SAMPLE_FRAMES);
        let sixteen = s.bits != 8;
        let mul = if sixteen { 2usize } else { 1usize };
        let len_bytes = (frames * mul).min(u32::MAX as usize) as u32;
        let (loop_start, loop_len, loop_flags) = match s.loop_type {
            LoopType::None => (0u32, 0u32, 0u8),
            LoopType::Forward => (
                s.loop_start.min(frames as u32) * mul as u32,
                s.loop_length.min(frames as u32) * mul as u32,
                0x01u8,
            ),
            LoopType::PingPong => (
                s.loop_start.min(frames as u32) * mul as u32,
                s.loop_length.min(frames as u32) * mul as u32,
                0x03u8,
            ),
        };
        let flags = loop_flags | if sixteen { 0x10 } else { 0x00 };
        let mut sh = [0u8; 40];
        sh[0..4].copy_from_slice(&len_bytes.to_le_bytes());
        sh[4..8].copy_from_slice(&loop_start.to_le_bytes());
        sh[8..12].copy_from_slice(&loop_len.to_le_bytes());
        sh[12] = s.volume.min(64);
        sh[13] = s.finetune as u8;
        sh[14] = flags;
        sh[15] = s.panning;
        sh[16] = s.rel_note as u8;
        sh[17] = 0;
        sh[18..40].copy_from_slice(&encode_name(&s.name, 22, 0));
        out.extend_from_slice(&sh);
    }

    // Delta-encoded sample data.
    for s in &samples {
        let frames = s.data.len().min(MAX_SAMPLE_FRAMES);
        if s.bits == 8 {
            let mut prev: i8 = 0;
            for &f in &s.data[..frames] {
                let cur = (f * 128.0).round().clamp(-128.0, 127.0) as i8;
                let delta = cur.wrapping_sub(prev) as u8;
                out.push(delta);
                prev = cur;
            }
        } else {
            let mut prev: i16 = 0;
            for &f in &s.data[..frames] {
                let cur = (f * 32768.0).round().clamp(-32768.0, 32767.0) as i16;
                let delta = cur.wrapping_sub(prev);
                out.extend_from_slice(&delta.to_le_bytes());
                prev = cur;
            }
        }
    }
    Ok(())
}

/// Serialize a module as an XM 1.04 file.
pub fn write_xm(module: &Module) -> Result<Vec<u8>> {
    let channels = module.channels.clamp(1, MAX_CHANNELS);
    let num_patterns = module.patterns.len().clamp(1, MAX_PATTERNS);
    let num_instruments = MAX_INSTRUMENTS;

    let mut out: Vec<u8> = Vec::with_capacity(4096);

    // ---- Header ---------------------------------------------------------
    out.extend_from_slice(XM_SIGNATURE);
    out.extend_from_slice(&encode_name(&module.name, 20, b' '));
    out.push(XM_EOF);
    let tracker = if module.tracker.is_empty() {
        format!("LoomTrak {}", env!("CARGO_PKG_VERSION"))
    } else {
        module.tracker.clone()
    };
    out.extend_from_slice(&encode_name(&tracker, 20, b' '));
    out.extend_from_slice(&XM_VERSION_104.to_le_bytes());
    out.extend_from_slice(&XM_HEADER_SIZE.to_le_bytes());
    let order_count = module.orders.len().clamp(1, MAX_ORDERS) as u16;
    out.extend_from_slice(&order_count.to_le_bytes());
    out.extend_from_slice(
        &module
            .restart_pos
            .min(order_count.saturating_sub(1))
            .to_le_bytes(),
    );
    out.extend_from_slice(&(channels as u16).to_le_bytes());
    out.extend_from_slice(&(num_patterns as u16).to_le_bytes());
    out.extend_from_slice(&(num_instruments as u16).to_le_bytes());
    out.extend_from_slice(&module.flags.to_le_bytes());
    out.extend_from_slice(&module.speed.clamp(1, MAX_SPEED).to_le_bytes());
    out.extend_from_slice(&module.bpm.clamp(MIN_BPM, MAX_BPM).to_le_bytes());
    let mut order_table = [0u8; 256];
    for (i, &o) in module.orders.iter().take(256).enumerate() {
        order_table[i] = o.min((num_patterns.saturating_sub(1)) as u16) as u8;
    }
    out.extend_from_slice(&order_table);

    // ---- Patterns -------------------------------------------------------
    for p_idx in 0..num_patterns {
        let empty = Pattern::new(DEFAULT_ROWS, channels);
        let pattern = module.patterns.get(p_idx).unwrap_or(&empty);
        let packed = pack_pattern(pattern, channels)?;
        out.extend_from_slice(&9u32.to_le_bytes());
        out.push(0); // packing type
        out.extend_from_slice(&(pattern.rows.clamp(1, MAX_ROWS) as u16).to_le_bytes());
        out.extend_from_slice(&(packed.len() as u16).to_le_bytes());
        out.extend_from_slice(&packed);
    }

    // ---- Instruments ----------------------------------------------------
    for i in 0..MAX_INSTRUMENTS {
        let empty = Instrument::default();
        let ins = module.instruments.get(i).unwrap_or(&empty);
        write_instrument(&mut out, ins)?;
    }

    Ok(out)
}

pub fn load_xm(path: &Path) -> Result<Module> {
    let data = fs::read(path)?;
    let mut module = parse_xm(&data).map_err(|e| match e {
        Ft2Error::Format(s) => Ft2Error::Format(format!("{}: {}", path.display(), s)),
        other => other,
    })?;
    module.path = Some(path.to_path_buf());
    module.modified = false;
    Ok(module)
}

pub fn save_xm(path: &Path, module: &Module) -> Result<()> {
    let data = write_xm(module)?;
    fs::write(path, data)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_module() -> Module {
        let mut m = Module::new(4);
        m.name = "Unit Test Song".into();
        m.orders = vec![0, 1, 0];
        m.patterns.push(Pattern::new(32, 4));
        m.bpm = 140;
        m.speed = 5;
        let mut ins = Instrument {
            name: "Test Instrument".into(),
            sample_map: [0; 96],
            samples: vec![Sample {
                name: "Wave".into(),
                data: (0..1000).map(|i| ((i as f32) * 0.05).sin() * 0.5).collect(),
                volume: 55,
                finetune: -16,
                panning: 200,
                rel_note: 2,
                loop_start: 100,
                loop_length: 500,
                loop_type: LoopType::Forward,
                bits: 16,
            }],
            vol_env: Envelope {
                points: vec![(0, 64), (10, 32), (30, 48)],
                sustain: 1,
                loop_start: 0,
                loop_end: 2,
                flags: 0x01 | 0x02 | 0x04,
            },
            pan_env: Envelope::default(),
            vibrato: Vibrato {
                kind: 1,
                sweep: 20,
                depth: 15,
                rate: 8,
            },
            fadeout: 512,
            synth: None,
        };
        for i in 0..96 {
            ins.sample_map[i] = 0;
        }
        m.instruments[0] = ins;
        let cell = Cell {
            note: 49,
            instrument: 1,
            volume: 0x30,
            effect: FX_VOLUME_SLIDE,
            param: 0x02,
        };
        m.patterns[0].set(0, 0, 4, cell);
        m.patterns[0].set(
            0,
            1,
            4,
            Cell {
                note: NOTE_OFF,
                ..Cell::default()
            },
        );
        m.patterns[0].set(
            4,
            2,
            4,
            Cell {
                note: 60,
                instrument: 1,
                volume: 0,
                effect: FX_ARPEGGIO,
                param: 0x37,
            },
        );
        m
    }

    #[test]
    fn roundtrip_xm() {
        let m = test_module();
        let bytes = write_xm(&m).unwrap();
        assert_eq!(&bytes[0..17], XM_SIGNATURE);
        let r = parse_xm(&bytes).unwrap();
        assert_eq!(r.name, m.name);
        assert_eq!(r.orders, m.orders);
        assert_eq!(r.channels, 4);
        assert_eq!(r.bpm, 140);
        assert_eq!(r.speed, 5);
        assert_eq!(r.patterns.len(), 2);
        assert_eq!(r.patterns[0].get(0, 0, 4), m.patterns[0].get(0, 0, 4));
        assert_eq!(r.patterns[0].get(0, 1, 4), m.patterns[0].get(0, 1, 4));
        assert_eq!(r.patterns[0].get(4, 2, 4), m.patterns[0].get(4, 2, 4));
        assert_eq!(r.patterns[1].rows, 32);
        let ins = &r.instruments[0];
        assert_eq!(ins.name, "Test Instrument");
        assert_eq!(ins.samples[0].name, "Wave");
        assert_eq!(ins.samples[0].volume, 55);
        assert_eq!(ins.samples[0].finetune, -16);
        assert_eq!(ins.samples[0].panning, 200);
        assert_eq!(ins.samples[0].rel_note, 2);
        assert_eq!(ins.samples[0].loop_type, LoopType::Forward);
        assert_eq!(ins.samples[0].loop_start, 100);
        assert_eq!(ins.samples[0].loop_length, 500);
        assert_eq!(ins.samples[0].data.len(), 1000);
        for (a, b) in ins.samples[0]
            .data
            .iter()
            .zip(m.instruments[0].samples[0].data.iter())
        {
            assert!((a - b).abs() < 1.0 / 16000.0);
        }
        assert_eq!(ins.vol_env.points, m.instruments[0].vol_env.points);
        assert_eq!(ins.vol_env.flags, 0x07);
        assert_eq!(ins.vibrato, m.instruments[0].vibrato);
        assert_eq!(ins.fadeout, 512);
    }

    #[test]
    fn roundtrip_8bit_pingpong_and_sample_map() {
        let mut m = Module::new(2);
        m.name = "Ping".into();
        let mut ins = Instrument::default();
        ins.name = "Multi".into();
        let mut s8 = Sample {
            name: "eight".into(),
            data: (0..777).map(|i| ((i as f32) * 0.11).sin() * 0.6).collect(),
            volume: 40,
            finetune: 48,
            panning: 64,
            rel_note: -12,
            loop_start: 50,
            loop_length: 300,
            loop_type: LoopType::PingPong,
            bits: 8,
        };
        ins.samples.push(s8.clone());
        s8.name = "second".into();
        s8.data = vec![0.25; 64];
        s8.loop_type = LoopType::None;
        s8.loop_start = 0;
        s8.loop_length = 0;
        ins.samples.push(s8);
        for (i, slot) in ins.sample_map.iter_mut().enumerate() {
            *slot = if i >= 48 { 1 } else { 0 };
        }
        m.instruments[0] = ins;
        let bytes = write_xm(&m).unwrap();
        let r = parse_xm(&bytes).unwrap();
        let ri = &r.instruments[0];
        assert_eq!(ri.samples.len(), 2);
        assert_eq!(ri.samples[0].bits, 8);
        assert_eq!(ri.samples[0].loop_type, LoopType::PingPong);
        assert_eq!(ri.samples[0].loop_start, 50);
        assert_eq!(ri.samples[0].loop_length, 300);
        assert_eq!(ri.samples[0].finetune, 48);
        assert_eq!(ri.samples[0].rel_note, -12);
        assert_eq!(ri.samples[0].data.len(), 777);
        for (a, b) in ri.samples[0]
            .data
            .iter()
            .zip(m.instruments[0].samples[0].data.iter())
        {
            assert!((a - b).abs() < 1.0 / 120.0, "{a} vs {b}");
        }
        assert_eq!(ri.samples[1].data.len(), 64);
        assert_eq!(ri.samples[1].loop_type, LoopType::None);
        assert_eq!(ri.sample_map[0], 0);
        assert_eq!(ri.sample_map[47], 0);
        assert_eq!(ri.sample_map[48], 1);
        assert_eq!(ri.sample_map[95], 1);
    }
}
