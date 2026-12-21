//! ProTracker / FastTracker MOD loader.
//!
//! Supports 31-sample ProTracker-style MOD files with 4, 6, 8 or extended
//! channel counts (M.K., M!K!, 4CHN, 6CHN, 8CHN, FLT4, OCTA, NCHN/NNCH variants).

use std::fs;
use std::path::Path;

use crate::error::{format_err, Result};
use crate::model::*;

/// Standard ProTracker period table for 36 notes (C-1 .. B-3 in ProTracker
/// naming, which corresponds to FT2's C-2 .. B-4).
const MOD_PERIODS: [u16; 36] = [
    1712, 1616, 1524, 1440, 1356, 1280, 1208, 1140, 1076, 1016, 960, 907, 856, 808, 762, 720, 678,
    640, 604, 570, 538, 508, 480, 453, 428, 404, 381, 360, 339, 320, 302, 285, 269, 254, 240, 226,
];

fn be_u16(b: &[u8], off: usize) -> u16 {
    if off + 2 <= b.len() {
        u16::from_be_bytes([b[off], b[off + 1]])
    } else {
        0
    }
}

fn decode_mod_name(bytes: &[u8]) -> String {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    let mut s = String::new();
    for &b in &bytes[..end] {
        if (0x20..=0x7E).contains(&b) {
            s.push(b as char);
        } else if b != 0 {
            s.push('?');
        }
    }
    s.trim_end().to_string()
}

/// Determine channel count from the 4-byte MOD signature.
pub fn channels_from_signature(sig: &[u8]) -> Option<usize> {
    if sig.len() < 4 {
        return None;
    }
    let s = std::str::from_utf8(sig).ok()?;
    match s {
        "M.K." | "M!K!" | "FLT4" | "4CHN" => Some(4),
        "6CHN" => Some(6),
        "8CHN" | "OCTA" => Some(8),
        _ => {
            let b = sig;
            // "NCHN" (5CHN .. 9CHN)
            if b[1] == b'C' && b[2] == b'H' && b[3] == b'N' && b[0].is_ascii_digit() {
                let ch = (b[0] - b'0') as usize;
                if (1..=9).contains(&ch) {
                    return Some(ch);
                }
            }
            // "NNCH" / "NNCN" (10CH .. 32CH)
            if b[2] == b'C'
                && (b[3] == b'H' || b[3] == b'N')
                && b[0].is_ascii_digit()
                && b[1].is_ascii_digit()
            {
                let ch = ((b[0] - b'0') * 10 + (b[1] - b'0')) as usize;
                if (10..=32).contains(&ch) {
                    return Some(ch);
                }
            }
            None
        }
    }
}

fn period_to_xm_note(period: u16) -> u8 {
    if period == 0 {
        return 0;
    }
    let mut best = 0usize;
    let mut best_diff = i32::MAX;
    for (i, &p) in MOD_PERIODS.iter().enumerate() {
        let diff = (p as i32 - period as i32).abs();
        if diff < best_diff {
            best_diff = diff;
            best = i;
        }
    }
    // ProTracker's C-1 (period 1712) is FT2's C-2 (XM note byte 25 = C-2).
    (25 + best).min(96) as u8
}

fn map_mod_effect(effect: u8, param: u8) -> (u8, u8) {
    match effect {
        0x0 => (FX_ARPEGGIO, param),
        0x1 => (FX_PORTA_UP, param),
        0x2 => (FX_PORTA_DOWN, param),
        0x3 => (FX_TONE_PORTA, param),
        0x4 => (FX_VIBRATO, param),
        0x5 => (FX_TONE_PORTA_VOL_SLIDE, param),
        0x6 => (FX_VIBRATO_VOL_SLIDE, param),
        0x7 => (FX_TREMOLO, param),
        0x8 => (FX_SET_PANNING, param),
        0x9 => (FX_SAMPLE_OFFSET, param),
        0xA => (FX_VOLUME_SLIDE, param),
        0xB => (FX_POSITION_JUMP, param),
        0xC => (FX_SET_VOLUME, param.min(64)),
        // XM and MOD both store Dxx as a BCD row number. The replayer performs
        // the BCD-to-row conversion at tick time, so the raw parameter is kept.
        0xD => (FX_PATTERN_BREAK, param),
        0xE => {
            // E8x (set panning) maps cleanly to effect 8xx in XM.
            if param >> 4 == 0x8 {
                (FX_SET_PANNING, (param & 0x0F) * 17)
            } else {
                (FX_EXTENDED, param)
            }
        }
        0xF => (FX_SET_SPEED, param),
        _ => (0, 0),
    }
}

struct ModSampleHeader {
    name: String,
    length_words: usize,
    finetune: i8,
    volume: u8,
    loop_start_words: usize,
    loop_len_words: usize,
}

fn parse_sample_headers(data: &[u8]) -> [ModSampleHeader; 31] {
    std::array::from_fn(|i| {
        let h = 20 + i * 30;
        let name = decode_mod_name(&data[h..h + 22]);
        let length_words = be_u16(data, h + 22) as usize;
        let fine_nibble = data[h + 24] & 0x0F;
        let finetune = if fine_nibble >= 8 {
            fine_nibble as i8 - 16
        } else {
            fine_nibble as i8
        };
        let volume = data[h + 25].min(64);
        let loop_start_words = be_u16(data, h + 26) as usize;
        let loop_len_words = be_u16(data, h + 28) as usize;
        ModSampleHeader {
            name,
            length_words,
            finetune,
            volume,
            loop_start_words,
            loop_len_words,
        }
    })
}

/// Parse a MOD file from bytes.
pub fn parse_mod(data: &[u8]) -> Result<Module> {
    if data.len() < 1084 {
        return format_err("file is too small to be a 31-sample MOD");
    }
    let sig = &data[1080..1084];
    let channels = channels_from_signature(sig).ok_or_else(|| {
        crate::error::Ft2Error::Unsupported(format!(
            "unrecognised MOD signature {:?} (31-sample ProTracker-style signatures are supported)",
            String::from_utf8_lossy(sig)
        ))
    })?;
    if channels == 0 || channels > MAX_CHANNELS {
        return format_err("MOD channel count out of range");
    }

    let title = decode_mod_name(&data[0..20]);
    let song_len = data[950] as usize;
    let restart = data[951] as usize;
    if song_len == 0 || song_len > 128 {
        return format_err(format!("invalid MOD song length {song_len}"));
    }

    // Sample headers live before the order list; parse them first so their total
    // byte length can be used to locate the sample data.
    let sample_headers = parse_sample_headers(data);
    let total_sample_bytes: usize = sample_headers
        .iter()
        .map(|s| s.length_words.saturating_mul(2))
        .fold(0usize, |a, b| a.saturating_add(b));

    // The MOD format has no pattern count field. The sample data normally
    // follows the patterns, and some files store extra unreferenced patterns
    // after the last order entry (e.g. "Crystals"). Derive the sample-data
    // start from the end of the file and the sample headers, then the number of
    // patterns from the remaining space. Fall back to the highest order + 1 for
    // truncated or unconventional files.
    const HEADER_END: usize = 1084;
    let pattern_bytes = 64 * channels * 4;
    let avail = data.len() - HEADER_END;
    let max_file_patterns = avail / pattern_bytes;
    if max_file_patterns == 0 {
        return format_err("MOD file has no complete patterns");
    }

    let mut orders: Vec<u16> = (0..song_len).map(|i| data[952 + i] as u16).collect();
    let highest_order = orders.iter().copied().max().unwrap_or(0) as usize;
    let needed_patterns = (highest_order + 1).clamp(1, MAX_PATTERNS);

    let mut num_patterns;
    let sample_pos;
    if total_sample_bytes > 0 && data.len() >= HEADER_END.saturating_add(total_sample_bytes) {
        let by_end = data.len() - total_sample_bytes;
        let span = by_end.saturating_sub(HEADER_END);
        let patterns_from_end = span / pattern_bytes;
        if patterns_from_end >= needed_patterns {
            num_patterns = patterns_from_end.min(MAX_PATTERNS);
            // Start sample data where the sample headers say it ends, even when
            // there is an unusual partial gap after the last whole pattern.
            sample_pos = by_end;
        } else {
            // Truncated or malformed: read as many patterns as the order list
            // needs and place sample data right after them.
            num_patterns = needed_patterns.min(max_file_patterns).max(1);
            sample_pos = HEADER_END + num_patterns * pattern_bytes;
        }
    } else if total_sample_bytes == 0 {
        // No sample data: any extra space after the patterns is ignored. Keep
        // all complete patterns present in the file (up to the limit).
        num_patterns = max_file_patterns
            .min(MAX_PATTERNS)
            .max(needed_patterns.min(max_file_patterns))
            .max(1);
        sample_pos = HEADER_END + num_patterns * pattern_bytes;
    } else {
        num_patterns = needed_patterns.min(max_file_patterns).max(1);
        sample_pos = HEADER_END + num_patterns * pattern_bytes;
    }
    if num_patterns == 0 {
        num_patterns = 1;
    }
    for o in &mut orders {
        if *o as usize >= num_patterns {
            *o = 0;
        }
    }

    // ---- Patterns -------------------------------------------------------
    let mut patterns = Vec::with_capacity(num_patterns);
    for p in 0..num_patterns {
        let mut pat = Pattern::new(DEFAULT_ROWS, channels);
        let base = HEADER_END + p * pattern_bytes;
        if base + pattern_bytes <= data.len() {
            for row in 0..64 {
                for ch in 0..channels {
                    let off = base + (row * channels + ch) * 4;
                    let b0 = data[off];
                    let b1 = data[off + 1];
                    let b2 = data[off + 2];
                    let b3 = data[off + 3];
                    let period = (((b0 & 0x0F) as u16) << 8) | b1 as u16;
                    let sample = (b0 & 0xF0) | (b2 >> 4);
                    let effect = b2 & 0x0F;
                    let param = b3;
                    let (xm_effect, xm_param) = map_mod_effect(effect, param);
                    let cell = Cell {
                        note: period_to_xm_note(period),
                        instrument: if sample > 0 && sample <= 31 {
                            sample
                        } else {
                            0
                        },
                        volume: 0,
                        effect: xm_effect,
                        param: if xm_effect == 0 && xm_param == 0 {
                            0
                        } else {
                            xm_param
                        },
                    };
                    pat.set(row, ch, channels, cell);
                }
            }
        }
        patterns.push(pat);
    }

    // ---- Instruments / samples -----------------------------------------
    let mut module = Module::new(channels);
    module.name = title;
    module.tracker = "MOD import".into();
    module.orders = orders;
    module.restart_pos = if restart < module.orders.len() {
        restart as u16
    } else {
        0
    };
    module.patterns = patterns;
    module.flags = 0; // MODs use Amiga periods
    module.speed = 6;
    module.bpm = 125;
    module.set_linear(false);

    let mut pos = sample_pos.min(data.len());
    for (i, header) in sample_headers.iter().enumerate() {
        let byte_len = header.length_words * 2;
        let end = pos.saturating_add(byte_len).min(data.len());
        let bytes = if pos < end { &data[pos..end] } else { &[][..] };
        pos = pos.saturating_add(byte_len);

        let mut sample = Sample {
            name: header.name.clone(),
            data: bytes.iter().map(|&b| b as i8 as f32 / 128.0).collect(),
            volume: header.volume,
            finetune: header.finetune * 16,
            panning: 128,
            rel_note: 0,
            loop_start: 0,
            loop_length: 0,
            loop_type: LoopType::None,
            bits: 8,
        };
        let frames = sample.data.len();
        let ls = header.loop_start_words * 2;
        let ll = header.loop_len_words * 2;
        if header.loop_len_words > 1 && frames > 0 && ls < frames {
            let available = frames - ls;
            if ll >= 2 && available >= 2 {
                sample.loop_start = ls as u32;
                sample.loop_length = ll.min(available) as u32;
                sample.loop_type = LoopType::Forward;
            }
        }
        let mut ins = Instrument::default();
        ins.name = if sample.name.is_empty() {
            format!("Sample {:02}", i + 1)
        } else {
            sample.name.clone()
        };
        ins.sample_map = [0; 96];
        ins.samples.push(sample);
        module.instruments[i] = ins;
    }

    module.sanitize();
    Ok(module)
}

/// Summary of a MOD export, including any lossy conversions that were applied.
#[derive(Clone, Debug, Default)]
pub struct ModExportReport {
    pub warnings: Vec<String>,
    pub channels_used: usize,
    pub patterns_written: usize,
    pub sample_slots: usize,
    pub orders_written: usize,
}

fn mod_encode_name(s: &str, len: usize) -> Vec<u8> {
    let mut out = vec![0u8; len];
    for (i, ch) in s.chars().take(len).enumerate() {
        let b = ch as u32;
        out[i] = if (0x20..=0x7E).contains(&b) {
            b as u8
        } else {
            b'?'
        };
    }
    out
}

fn mod_period_for_note(note: i32, rel_note: i8, transposed: &mut bool) -> u16 {
    let mut actual = note + rel_note as i32;
    while actual < 25 {
        actual += 12;
        *transposed = true;
    }
    while actual > 60 {
        actual -= 12;
        *transposed = true;
    }
    MOD_PERIODS[(actual - 25).clamp(0, 35) as usize]
}

/// Convert a module into a 4-channel, 31-sample ProTracker MOD (M.K.).
///
/// The conversion is intentionally pragmatic: channels beyond 4 are omitted,
/// patterns are remapped densely in order of first use, notes are folded into
/// MOD's C-1..B-3 range, samples are converted to signed 8-bit mono, and
/// effects that MOD cannot express are dropped. All such changes are returned
/// in `ModExportReport::warnings`.
pub fn write_mod(module: &Module) -> Result<(Vec<u8>, ModExportReport)> {
    let mut report = ModExportReport::default();
    // Live synth instruments cannot play in a MOD: bounce them to samples.
    let (bounced, converted) = crate::livesynth::bounce_synth_instruments(module, true);
    let module = &bounced;
    if let Some(summary) = crate::livesynth::bounce_summary(&converted) {
        let mut chars = summary.chars();
        let first = chars.next().map(|c| c.to_ascii_uppercase());
        report.warnings.push(format!(
            "{}{} (a single C-3 note; slides, accents and filter automation are not kept).",
            first.unwrap_or(' '),
            chars.as_str()
        ));
    }
    let mut seen_warn: std::collections::HashSet<String> = std::collections::HashSet::new();
    let mut warn = |report: &mut ModExportReport, msg: &str| {
        if seen_warn.insert(msg.to_string()) {
            report.warnings.push(msg.to_string());
        }
    };

    let channels_used = module.channels.clamp(1, 4);
    report.channels_used = channels_used;
    if module.channels > 4 {
        warn(
            &mut report,
            "MOD supports 4 channels; channels 5 and above were not exported.",
        );
    }

    // ---- Orders and compact pattern mapping -----------------------------
    let mut raw_orders: Vec<usize> = if module.orders.is_empty() {
        vec![0]
    } else {
        module
            .orders
            .iter()
            .take(128)
            .map(|&p| p as usize)
            .collect()
    };
    if module.orders.len() > 128 {
        warn(
            &mut report,
            "MOD supports at most 128 orders; the order list was truncated.",
        );
    }
    let pat_count = module.patterns.len().max(1);
    for o in &mut raw_orders {
        if *o >= pat_count {
            *o = 0;
        }
    }
    let mut used_patterns: Vec<usize> = Vec::new();
    let mut mod_orders: Vec<u8> = Vec::new();
    for &op in &raw_orders {
        let ni = match used_patterns.iter().position(|&p| p == op) {
            Some(i) => i,
            None => {
                used_patterns.push(op);
                used_patterns.len() - 1
            }
        };
        mod_orders.push(ni as u8);
    }
    if used_patterns.is_empty() {
        used_patterns.push(0);
        mod_orders.push(0);
    }
    let order_len = mod_orders.len().clamp(1, 128);
    mod_orders.truncate(order_len);
    used_patterns.truncate(order_len.max(1));
    report.orders_written = order_len;
    report.patterns_written = used_patterns.len();

    for &old_p in &used_patterns {
        if let Some(p) = module.patterns.get(old_p) {
            if p.rows > 64 {
                warn(
                    &mut report,
                    "Patterns longer than 64 rows were truncated to 64 rows for MOD export.",
                );
            } else if p.rows < 64 {
                warn(
                    &mut report,
                    "Patterns shorter than 64 rows were padded with empty rows for MOD export.",
                );
            }
        }
    }

    // ---- Discover sample slots (instrument, sample) pairs ----------------
    let mut slots: Vec<(usize, usize)> = Vec::new();
    let slot_for =
        |ins_idx: usize, smp_idx: usize, slots: &mut Vec<(usize, usize)>| -> Option<u8> {
            if let Some(pos) = slots
                .iter()
                .position(|&(a, b)| a == ins_idx && b == smp_idx)
            {
                return Some((pos + 1) as u8);
            }
            if slots.len() >= 31 {
                return None;
            }
            slots.push((ins_idx, smp_idx));
            Some(slots.len() as u8)
        };
    let mut too_many_samples = false;
    for &old_p in &used_patterns {
        let Some(pat) = module.patterns.get(old_p) else {
            continue;
        };
        let rows = pat.rows.min(64);
        for row in 0..rows {
            for ch in 0..channels_used {
                let cell = pat.get(row, ch, module.channels);
                if cell.instrument == 0 {
                    continue;
                }
                let ins_idx = (cell.instrument - 1) as usize;
                let Some(ins) = module.instruments.get(ins_idx) else {
                    continue;
                };
                if ins.samples.is_empty() {
                    continue;
                }
                let smp_idx = if cell.note > 0 && cell.note < NOTE_OFF {
                    match ins.sample_for_note(cell.note) {
                        Some(idx) => idx,
                        None => 0,
                    }
                } else {
                    0
                };
                if smp_idx >= ins.samples.len() {
                    continue;
                }
                if slot_for(ins_idx, smp_idx, &mut slots).is_none() {
                    too_many_samples = true;
                    break;
                }
            }
            if too_many_samples {
                break;
            }
        }
        if too_many_samples {
            break;
        }
    }
    if too_many_samples {
        return crate::error::format_err(
            "MOD export supports at most 31 distinct instrument/sample slots; this module uses more. Save as XM or reduce the sample count.",
        );
    }
    report.sample_slots = slots.len();

    // Warn about per-sample features that MOD cannot carry.
    for &(ins_idx, smp_idx) in &slots {
        if let Some(s) = module
            .instruments
            .get(ins_idx)
            .and_then(|i| i.samples.get(smp_idx))
        {
            if s.panning != 128 {
                warn(
                    &mut report,
                    "Sample panning is not stored in MOD files and was reset to center.",
                );
            }
            if s.loop_type == LoopType::PingPong {
                warn(
                    &mut report,
                    "Ping-pong loops were converted to forward loops for MOD export.",
                );
            }
            if s.finetune % 16 != 0 {
                warn(
                    &mut report,
                    "Sample finetune was rounded to MOD's 1/8-semitone steps.",
                );
            }
        }
    }
    for ins in &module.instruments {
        if ins.vol_env.enabled() || ins.pan_env.enabled() {
            warn(
                &mut report,
                "Instrument envelopes and fadeout are not supported by MOD and were not exported.",
            );
            break;
        }
    }

    // ---- Encode patterns -------------------------------------------------
    let mut pattern_bytes_out: Vec<u8> =
        Vec::with_capacity(used_patterns.len() * 64 * channels_used * 4);
    for &old_p in &used_patterns {
        let mut last_ins: [Option<u8>; 4] = [None; 4];
        let pat_opt = module.patterns.get(old_p);
        for row in 0..64usize {
            for ch in 0..channels_used {
                let cell = pat_opt
                    .map(|p| {
                        if row < p.rows {
                            p.get(row, ch, module.channels)
                        } else {
                            Cell::default()
                        }
                    })
                    .unwrap_or_default();

                let mut period: u16 = 0;
                let mut out_smp: u8 = 0;
                let mut note_val = cell.note;
                let mut effective_ins: Option<u8> = None;

                if cell.instrument > 0 {
                    let ins_idx = (cell.instrument - 1) as usize;
                    last_ins[ch] = if ins_idx < MAX_INSTRUMENTS {
                        Some(cell.instrument)
                    } else {
                        None
                    };
                    if let Some(ins) = module.instruments.get(ins_idx) {
                        if ins.samples.is_empty() {
                            if note_val != 0 {
                                warn(
                                    &mut report,
                                    "Notes referencing instruments without samples were dropped.",
                                );
                            }
                            note_val = 0;
                        } else {
                            effective_ins = Some(cell.instrument);
                            let smp_idx = if note_val > 0 && note_val < NOTE_OFF {
                                ins.sample_for_note(note_val).unwrap_or(0)
                            } else {
                                0
                            };
                            if let Some(slot) = slots
                                .iter()
                                .position(|&(a, b)| a == ins_idx && b == smp_idx)
                                .map(|i| (i + 1) as u8)
                            {
                                out_smp = slot;
                            }
                        }
                    } else {
                        note_val = 0;
                    }
                }
                if note_val > 0 && note_val < NOTE_OFF {
                    let (rel_note, ins_for_note) = if let Some(ins_num) = effective_ins {
                        let ins = &module.instruments[(ins_num - 1) as usize];
                        let smp_idx = ins.sample_for_note(note_val).unwrap_or(0);
                        let rel = ins.samples.get(smp_idx).map(|s| s.rel_note).unwrap_or(0);
                        (rel, Some(ins_num))
                    } else if let Some(ins_num) = last_ins[ch] {
                        if let Some(ins) = module.instrument(ins_num) {
                            let smp_idx = ins.sample_for_note(note_val).unwrap_or(0);
                            let rel = ins.samples.get(smp_idx).map(|s| s.rel_note).unwrap_or(0);
                            (rel, Some(ins_num))
                        } else {
                            (0, None)
                        }
                    } else {
                        (0, None)
                    };
                    let _ = ins_for_note;
                    let mut transposed = false;
                    period = mod_period_for_note(note_val as i32, rel_note, &mut transposed);
                    if transposed {
                        warn(
                            &mut report,
                            "Notes outside MOD's 3-octave range were folded by octaves.",
                        );
                    }
                } else if note_val == NOTE_OFF {
                    warn(
                        &mut report,
                        "Key-off events (note off) are not supported in MOD and were omitted.",
                    );
                }

                // Volume column -> MOD effect if the effect column is free.
                let mut out_eff: u8 = 0;
                let mut out_param: u8 = 0;
                let has_fx = cell.effect != 0 || cell.param != 0;
                let mut vol_used = false;
                if cell.volume != 0 {
                    match cell.volume & 0xF0 {
                        0x10..=0x50 => {
                            if !has_fx {
                                out_eff = 0x0C;
                                out_param = (cell.volume - 0x10).min(64);
                                vol_used = true;
                            } else {
                                warn(&mut report, "Volume-column set-volume was dropped where an effect column was already in use.");
                            }
                        }
                        0x60..=0x6F => {
                            if !has_fx {
                                out_eff = 0x0A;
                                out_param = cell.volume & 0x0F;
                                vol_used = true;
                            } else {
                                warn(&mut report, "Some volume-column slides were dropped where an effect column was already in use.");
                            }
                        }
                        0x70..=0x7F => {
                            if !has_fx {
                                out_eff = 0x0A;
                                out_param = (cell.volume & 0x0F) << 4;
                                vol_used = true;
                            } else {
                                warn(&mut report, "Some volume-column slides were dropped where an effect column was already in use.");
                            }
                        }
                        0xC0..=0xCF => {
                            if !has_fx {
                                out_eff = 0x08;
                                out_param = (cell.volume & 0x0F) << 4;
                                vol_used = true;
                            } else {
                                warn(&mut report, "Volume-column panning was dropped where an effect column was already in use.");
                            }
                        }
                        0xF0..=0xFF => {
                            if !has_fx {
                                out_eff = 0x03;
                                out_param = (cell.volume & 0x0F) << 4;
                                vol_used = true;
                            } else {
                                warn(&mut report, "Volume-column tone portamento was dropped where an effect column was already in use.");
                            }
                        }
                        _ => {
                            warn(&mut report, "Volume-column vibrato/fine-slide commands are not exported to MOD.");
                        }
                    }
                }

                if has_fx && !vol_used {
                    let p = cell.param;
                    let e = cell.effect;
                    match e {
                        0x00..=0x0C => {
                            out_eff = e;
                            out_param = if e == 0x0C { p.min(64) } else { p };
                        }
                        0x0D => {
                            out_eff = 0x0D;
                            out_param = p;
                        }
                        0x0E => {
                            let kind = p >> 4;
                            let low = p & 0x0F;
                            if kind == 0x8 {
                                out_eff = 0x08;
                                out_param = low * 17;
                            } else if kind <= 0xE {
                                out_eff = 0x0E;
                                out_param = p;
                            } else {
                                warn(&mut report, "Extended effect EFx (invert loop) is not supported in MOD and was dropped.");
                            }
                        }
                        0x0F => {
                            if p >= 32 {
                                warn(&mut report, "BPM changes (Fxx >= 20) cannot be represented in MOD and were dropped; exported songs play at 125 BPM.");
                            } else if p > 0 {
                                out_eff = 0x0F;
                                out_param = p;
                            }
                        }
                        0x14 => warn(&mut report, "Key-off (Kxx) effects are not supported in MOD and were dropped."),
                        0x15 => warn(&mut report, "Set-envelope-position (Lxx) effects are not supported in MOD and were dropped."),
                        0x19 => warn(&mut report, "Panning slide (Pxy) effects are not supported in MOD and were dropped."),
                        0x1B => warn(&mut report, "Multi-retrigger (Rxy) effects are not supported in MOD and were dropped."),
                        0x1D => warn(&mut report, "Tremor (Txy) effects are not supported in MOD and were dropped."),
                        0x21 => warn(&mut report, "Extra-fine portamento (Xxy) effects are not supported in MOD and were dropped."),
                        _ => {
                            warn(&mut report, "Some XM-only effects were not exported to MOD.");
                        }
                    }
                }

                let b0 = (out_smp & 0xF0) | (((period >> 8) & 0x0F) as u8);
                let b1 = (period & 0xFF) as u8;
                let b2 = ((out_smp & 0x0F) << 4) | (out_eff & 0x0F);
                let b3 = out_param;
                pattern_bytes_out.extend_from_slice(&[b0, b1, b2, b3]);
            }
        }
    }

    // ---- Build sample headers and 8-bit PCM data -------------------------
    let mut sample_headers_out: Vec<u8> = Vec::with_capacity(31 * 30);
    let mut sample_data_out: Vec<u8> = Vec::new();
    for i in 0..31usize {
        let meta = slots.get(i).and_then(|&(ins_idx, smp_idx)| {
            module
                .instruments
                .get(ins_idx)
                .and_then(|ins| ins.samples.get(smp_idx))
        });
        let Some(src) = meta else {
            // Empty sample slot: name zeros, length 0, volume 0, no loop.
            sample_headers_out.extend_from_slice(&[0u8; 30]);
            continue;
        };
        let max_frames = 131070usize; // 65535 words
        let mut frames = src.data.len().min(max_frames);
        if src.data.len() > max_frames {
            warn(
                &mut report,
                "Samples longer than 131070 frames were truncated for MOD export.",
            );
            frames = max_frames;
        }
        let padded = frames % 2 == 1;
        let byte_len = if padded {
            (frames + 1).min(max_frames)
        } else {
            frames
        };
        let words = (byte_len / 2).min(65535) as u16;

        let name = mod_encode_name(&src.name, 22);
        let finetune = ((src.finetune as f32) / 16.0).round().clamp(-8.0, 7.0) as i8;
        let volume = src.volume.min(64);

        let mut loop_start_words: u16 = 0;
        let mut loop_len_words: u16 = 0;
        let loop_type = match src.loop_type {
            LoopType::PingPong => LoopType::Forward,
            other => other,
        };
        if loop_type == LoopType::Forward && src.loop_length >= 2 {
            let ls = (src.loop_start as usize).min(byte_len);
            let le = (src.loop_start as usize)
                .saturating_add(src.loop_length as usize)
                .min(byte_len);
            let start_w = ls / 2;
            let len_w = (le / 2).saturating_sub(start_w);
            if len_w > 1 {
                loop_start_words = start_w.min(65535) as u16;
                loop_len_words = len_w.min(65535) as u16;
            } else {
                warn(
                    &mut report,
                    "A short loop (2 bytes or less) was dropped in MOD export.",
                );
            }
        }

        let mut hdr = [0u8; 30];
        hdr[0..22].copy_from_slice(&name);
        hdr[22..24].copy_from_slice(&words.to_be_bytes());
        hdr[24] = (finetune & 0x0F) as u8;
        hdr[25] = volume;
        hdr[26..28].copy_from_slice(&loop_start_words.to_be_bytes());
        hdr[28..30].copy_from_slice(&loop_len_words.to_be_bytes());
        sample_headers_out.extend_from_slice(&hdr);

        for &v in &src.data[..frames] {
            let b = (v * 128.0).round().clamp(-128.0, 127.0) as i8;
            sample_data_out.push(b as u8);
        }
        if padded {
            sample_data_out.push(0);
        }
    }

    // ---- Assemble the file ------------------------------------------------
    let mut out: Vec<u8> =
        Vec::with_capacity(1084 + pattern_bytes_out.len() + sample_data_out.len());
    out.extend_from_slice(&mod_encode_name(&module.name, 20));
    out.extend_from_slice(&sample_headers_out);
    out.push(order_len as u8);
    let restart = (module.restart_pos as usize)
        .min(order_len.saturating_sub(1))
        .min(127) as u8;
    out.push(restart);
    let mut order_table = [0u8; 128];
    for (i, &o) in mod_orders.iter().enumerate().take(128) {
        order_table[i] = o;
    }
    out.extend_from_slice(&order_table);
    out.extend_from_slice(b"M.K.");
    debug_assert_eq!(out.len(), 1084);
    out.extend_from_slice(&pattern_bytes_out);
    out.extend_from_slice(&sample_data_out);
    Ok((out, report))
}

pub fn save_mod(path: &Path, module: &Module) -> Result<ModExportReport> {
    let flat = module
        .flatten_arrangement()
        .map_err(crate::error::Ft2Error::Unsupported)?;
    let (bytes, report) = write_mod(&flat)?;
    fs::write(path, bytes)?;
    Ok(report)
}

pub fn load_mod(path: &Path) -> Result<Module> {
    let data = fs::read(path)?;
    let mut module = parse_mod(&data)?;
    module.path = Some(path.to_path_buf());
    module.modified = false;
    Ok(module)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn build_minimal_mod() -> Vec<u8> {
        // One 4-channel pattern (1024 bytes) followed by 64 bytes of sample data.
        let mut data = vec![0u8; 1084 + 64 * 4 * 4 + 64];
        data[0..5].copy_from_slice(b"Test!");
        // Sample 1: 32 words = 64 bytes, volume 64, no loop.
        let h = 20;
        data[h..h + 4].copy_from_slice(b"Kick");
        let len_words: u16 = 32;
        data[h + 22..h + 24].copy_from_slice(&len_words.to_be_bytes());
        data[h + 24] = 0;
        data[h + 25] = 64;
        // Song: one order, signature M.K.
        data[950] = 1;
        data[951] = 0;
        data[952] = 0;
        data[1080..1084].copy_from_slice(b"M.K.");
        // Pattern row 0 channel 0: sample 1, period 428 (C-3 ProTracker = C-4 FT2), effect A02.
        let p = 1084;
        data[p] = 0x01; // sample high nibble 0, period high 0
        data[p + 1] = 0xAC; // low 8 bits of 428 = 0x1AC
        data[p + 2] = 0x1A; // sample low nibble 1, effect A
        data[p + 3] = 0x02;
        // Sample data: ramp, immediately after the single pattern.
        let s = 1084 + 64 * 4 * 4;
        for i in 0..64 {
            data[s + i] = (i as i8).wrapping_mul(2) as u8;
        }
        data.truncate(s + 64);
        data
    }

    #[test]
    fn parse_basic_mod() {
        let data = build_minimal_mod();
        let m = parse_mod(&data).unwrap();
        assert_eq!(m.name, "Test!");
        assert_eq!(m.channels, 4);
        assert_eq!(m.orders, vec![0]);
        assert!(!m.linear());
        let cell = m.patterns[0].get(0, 0, 4);
        assert_eq!(cell.note, 49); // C-4
        assert_eq!(cell.instrument, 1);
        assert_eq!(cell.effect, FX_VOLUME_SLIDE);
        assert_eq!(cell.param, 0x02);
        let ins = &m.instruments[0];
        assert_eq!(ins.name, "Kick");
        assert_eq!(ins.samples.len(), 1);
        assert_eq!(ins.samples[0].data.len(), 64);
        assert_eq!(ins.samples[0].volume, 64);
        assert_eq!(ins.samples[0].bits, 8);
        assert!((ins.samples[0].data[1] - 2.0 / 128.0).abs() < 1e-6);
    }

    #[test]
    fn pattern_count_uses_order_list_not_file_size() {
        // One pattern referenced by the order list, followed by 1024 bytes of
        // sample data (which is exactly the size of another pattern). The loader
        // must not mistake the sample data for a second pattern.
        let mut data = vec![0u8; 1084 + 64 * 4 * 4 + 1024];
        data[0..4].copy_from_slice(b"Test");
        let h = 20;
        data[h..h + 3].copy_from_slice(b"Big");
        data[h + 22..h + 24].copy_from_slice(&512u16.to_be_bytes()); // 512 words = 1024 bytes
        data[h + 25] = 64;
        data[950] = 1;
        data[952] = 0;
        data[1080..1084].copy_from_slice(b"M.K.");
        let p = 1084;
        data[p] = 0x01;
        data[p + 1] = 0xAC;
        data[p + 2] = 0x10; // sample 1
        let s = 1084 + 1024;
        for (i, b) in data[s..s + 1024].iter_mut().enumerate() {
            *b = (i as i8).wrapping_mul(3) as u8;
        }
        let m = parse_mod(&data).unwrap();
        assert_eq!(m.patterns.len(), 1);
        assert_eq!(m.orders, vec![0]);
        assert_eq!(m.instruments[0].samples.len(), 1);
        assert_eq!(m.instruments[0].samples[0].data.len(), 1024);
        let cell = m.patterns[0].get(0, 0, 4);
        assert_eq!(cell.note, 49);
        assert_eq!(cell.instrument, 1);
    }

    #[test]
    fn pattern_break_param_is_kept_as_bcd() {
        let mut data = build_minimal_mod();
        // Change row 0 channel 0 effect to D63 (break to row 63, BCD 0x63).
        let p = 1084;
        data[p + 2] = 0x1D;
        data[p + 3] = 0x63;
        let m = parse_mod(&data).unwrap();
        let cell = m.patterns[0].get(0, 0, 4);
        assert_eq!(cell.effect, FX_PATTERN_BREAK);
        assert_eq!(cell.param, 0x63);
    }

    #[test]
    fn extra_unreferenced_patterns_before_sample_data() {
        // Three pattern slots in the file, but the order list only uses pattern 0.
        // Sample data follows all three patterns and must be decoded from there.
        let mut data = vec![0u8; 1084 + 3 * 1024 + 500];
        data[0..6].copy_from_slice(b"Extra!");
        let h = 20;
        data[h..h + 5].copy_from_slice(b"Bell!");
        data[h + 22..h + 24].copy_from_slice(&250u16.to_be_bytes()); // 250 words = 500 bytes
        data[h + 24] = 3; // finetune +3
        data[h + 25] = 48;
        data[h + 26..h + 28].copy_from_slice(&0u16.to_be_bytes());
        data[h + 28..h + 30].copy_from_slice(&0u16.to_be_bytes());
        data[950] = 1;
        data[952] = 0;
        data[1080..1084].copy_from_slice(b"M.K.");
        // Pattern 0 row 0: sample 1, period 428.
        data[1084] = 0x01;
        data[1084 + 1] = 0xAC;
        data[1084 + 2] = 0x10;
        let sample_start = 1084 + 3 * 1024;
        for (i, b) in data[sample_start..sample_start + 500]
            .iter_mut()
            .enumerate()
        {
            *b = ((i as f32 * 0.05).sin() * 100.0) as i8 as u8;
        }
        let m = parse_mod(&data).unwrap();
        assert_eq!(m.orders, vec![0]);
        assert_eq!(m.patterns.len(), 3);
        assert_eq!(m.instruments[0].samples[0].data.len(), 500);
        assert_eq!(m.instruments[0].samples[0].finetune, 48);
        assert_eq!(m.instruments[0].samples[0].volume, 48);
        // First decoded sample value matches the byte at the computed sample start.
        let expected = (data[sample_start] as i8) as f32 / 128.0;
        assert!((m.instruments[0].samples[0].data[0] - expected).abs() < 1e-7);
        let cell = m.patterns[0].get(0, 0, 4);
        assert_eq!(cell.note, 49);
        assert_eq!(cell.instrument, 1);
    }

    #[test]
    fn write_mod_roundtrip_and_conversions() {
        let mut m = Module::new(4);
        m.name = "Mod Export".into();
        m.orders = vec![0, 1, 0];
        m.patterns.push(Pattern::new(64, 4));
        let data: Vec<f32> = (0..400).map(|i| ((i as f32) * 0.09).sin() * 0.6).collect();
        let mut ins = Instrument::default();
        ins.name = "Wave".into();
        ins.samples.push(Sample {
            name: "Wave".into(),
            data,
            volume: 50,
            finetune: 32,
            panning: 128,
            rel_note: 0,
            loop_start: 20,
            loop_length: 280,
            loop_type: LoopType::Forward,
            bits: 16,
        });
        ins.sample_map = [0; 96];
        m.instruments[0] = ins;
        // Row 0: note with effect + volume column (volume col must be dropped here).
        m.patterns[0].set(
            0,
            0,
            4,
            Cell {
                note: 49,
                instrument: 1,
                volume: 0x30,
                effect: FX_VOLUME_SLIDE,
                param: 0x02,
            },
        );
        // Row 1: set-volume via volume column -> Cxx effect.
        m.patterns[0].set(
            1,
            0,
            4,
            Cell {
                note: 55,
                instrument: 1,
                volume: 0x30,
                effect: 0,
                param: 0,
            },
        );
        // Row 2: instrument-only cell.
        m.patterns[0].set(
            2,
            1,
            4,
            Cell {
                instrument: 1,
                ..Cell::default()
            },
        );
        // Row 3: high note gets octave-folded into MOD's 3-octave range.
        m.patterns[0].set(
            3,
            2,
            4,
            Cell {
                note: 70,
                instrument: 1,
                ..Cell::default()
            },
        );
        // Pattern 1: a second pattern referenced by order 1.
        m.patterns[1].set(
            0,
            3,
            4,
            Cell {
                note: 25,
                instrument: 1,
                volume: 0,
                effect: FX_SET_SPEED,
                param: 4,
            },
        );

        let (bytes, report) = write_mod(&m).unwrap();
        assert_eq!(&bytes[1080..1084], b"M.K.");
        assert_eq!(report.orders_written, 3);
        assert_eq!(report.patterns_written, 2);
        assert_eq!(report.sample_slots, 1);
        assert!(report.warnings.iter().any(|w| w.contains("volume")));
        assert!(report.warnings.iter().any(|w| w.contains("3-octave")));

        let r = parse_mod(&bytes).unwrap();
        assert_eq!(r.name, "Mod Export");
        assert_eq!(r.channels, 4);
        assert_eq!(r.orders, vec![0, 1, 0]);
        assert_eq!(r.patterns.len(), 2);
        let c0 = r.patterns[0].get(0, 0, 4);
        assert_eq!(c0.note, 49);
        assert_eq!(c0.instrument, 1);
        assert_eq!(c0.effect, FX_VOLUME_SLIDE);
        assert_eq!(c0.param, 0x02);
        let c1 = r.patterns[0].get(1, 0, 4);
        assert_eq!(c1.note, 55);
        assert_eq!(c1.effect, FX_SET_VOLUME);
        assert_eq!(c1.param, 0x20); // volume column 0x30 -> physical 0x20 (32)
        let c2 = r.patterns[0].get(2, 1, 4);
        assert_eq!(c2.note, 0);
        assert_eq!(c2.instrument, 1);
        // Raw 70 = A#4? folded down one octave to raw 58.
        let c3 = r.patterns[0].get(3, 2, 4);
        assert_eq!(c3.note, 58);
        let c4 = r.patterns[1].get(0, 3, 4);
        assert_eq!(c4.note, 25);
        assert_eq!(c4.effect, FX_SET_SPEED);
        assert_eq!(c4.param, 4);
        let ri = &r.instruments[0];
        assert_eq!(ri.samples.len(), 1);
        let s = &ri.samples[0];
        assert_eq!(s.data.len(), 400);
        assert_eq!(s.volume, 50);
        assert_eq!(s.finetune, 32);
        assert_eq!(s.loop_type, LoopType::Forward);
        assert_eq!(s.loop_start, 20);
        assert_eq!(s.loop_length, 280);
        assert_eq!(s.bits, 8);
        let mut max_err = 0.0f32;
        for (a, b) in s.data.iter().zip(m.instruments[0].samples[0].data.iter()) {
            max_err = max_err.max((a - b).abs());
        }
        assert!(
            max_err < 1.0 / 100.0,
            "8-bit quantization error too large: {max_err}"
        );
    }

    #[test]
    fn signatures() {
        assert_eq!(channels_from_signature(b"M.K."), Some(4));
        assert_eq!(channels_from_signature(b"6CHN"), Some(6));
        assert_eq!(channels_from_signature(b"8CHN"), Some(8));
        assert_eq!(channels_from_signature(b"16CN"), Some(16));
        assert_eq!(channels_from_signature(b"FLT4"), Some(4));
        assert_eq!(channels_from_signature(b"XXXX"), None);
    }
}
