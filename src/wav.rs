//! Minimal RIFF/WAVE reader and writer used for sample import and song export.

use std::fs::File;
use std::io::{BufWriter, Seek, SeekFrom, Write};
use std::path::Path;

use crate::error::{format_err, Result};
use crate::model::{Sample, MAX_SAMPLE_FRAMES};

#[derive(Clone, Debug)]
pub struct WavData {
    pub sample_rate: u32,
    pub channels: u16,
    pub bits_per_sample: u16,
    /// Mono, normalized to [-1.0, 1.0].
    pub samples: Vec<f32>,
}

fn le_u16(b: &[u8], off: usize) -> u16 {
    if off + 2 <= b.len() {
        u16::from_le_bytes([b[off], b[off + 1]])
    } else {
        0
    }
}

fn le_u32(b: &[u8], off: usize) -> u32 {
    if off + 4 <= b.len() {
        u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
    } else {
        0
    }
}

/// Parse mono/stereo PCM (8/16/24/32-bit) or IEEE-float WAV data.
pub fn parse_wav(data: &[u8]) -> Result<WavData> {
    if data.len() < 12 || &data[0..4] != b"RIFF" || &data[8..12] != b"WAVE" {
        return format_err("not a RIFF/WAVE file");
    }
    let mut pos = 12usize;
    let mut fmt_tag = 0u16;
    let mut channels = 0u16;
    let mut sample_rate = 0u32;
    let mut bits = 0u16;
    let mut block_align = 0u16;
    let mut data_start = None;
    let mut data_len = 0usize;
    while pos + 8 <= data.len() {
        let id = &data[pos..pos + 4];
        let size = le_u32(data, pos + 4) as usize;
        let body = pos + 8;
        if id == b"fmt " {
            if body + 16 > data.len() {
                return format_err("truncated WAV fmt chunk");
            }
            fmt_tag = le_u16(data, body);
            channels = le_u16(data, body + 2);
            sample_rate = le_u32(data, body + 4);
            block_align = le_u16(data, body + 12);
            bits = le_u16(data, body + 14);
            // WAVE_FORMAT_EXTENSIBLE: the real format tag lives in the subformat GUID.
            if fmt_tag == 0xFFFE && size >= 40 && body + 26 <= data.len() {
                let sub = le_u16(data, body + 24);
                fmt_tag = sub;
            }
        } else if id == b"data" {
            data_start = Some(body);
            data_len = size.min(data.len().saturating_sub(body));
            // Data is normally the last chunk, but keep scanning for safety.
        }
        // Chunks are word-aligned.
        let advance = size + (size & 1);
        pos = body.saturating_add(advance);
        if pos > data.len() {
            break;
        }
    }
    let data_start =
        data_start.ok_or_else(|| crate::error::Ft2Error::Format("WAV has no data chunk".into()))?;
    if channels == 0 || channels > 2 {
        return format_err(format!(
            "unsupported WAV channel count {channels} (mono/stereo only)"
        ));
    }
    if sample_rate == 0 {
        return format_err("WAV has zero sample rate");
    }
    if bits == 0 || bits > 32 {
        return format_err(format!("unsupported WAV bit depth {bits}"));
    }
    let bytes_per_sample = (bits / 8) as usize;
    if bytes_per_sample == 0 {
        return format_err("invalid WAV bit depth");
    }
    let frame_bytes = bytes_per_sample * channels as usize;
    let _ = block_align;
    let body = &data[data_start..data_start + data_len];
    let frames = body.len() / frame_bytes;
    let mut mono = Vec::with_capacity(frames);
    for f in 0..frames {
        let mut sum = 0.0f32;
        for c in 0..channels as usize {
            let off = f * frame_bytes + c * bytes_per_sample;
            let s = match (fmt_tag, bits) {
                (1, 8) => (body[off] as f32 - 128.0) / 128.0,
                (1, 16) => i16::from_le_bytes([body[off], body[off + 1]]) as f32 / 32768.0,
                (1, 24) => {
                    let v = (body[off] as i32)
                        | ((body[off + 1] as i32) << 8)
                        | ((body[off + 2] as i32) << 16);
                    // Sign-extend 24-bit.
                    let v = (v << 8) >> 8;
                    v as f32 / 8388608.0
                }
                (1, 32) => {
                    i32::from_le_bytes([body[off], body[off + 1], body[off + 2], body[off + 3]])
                        as f32
                        / 2147483648.0
                }
                (3, 32) => {
                    f32::from_le_bytes([body[off], body[off + 1], body[off + 2], body[off + 3]])
                }
                (3, 64) => {
                    return format_err("64-bit float WAV is not supported");
                }
                _ => {
                    return format_err(format!(
                        "unsupported WAV encoding (format tag {fmt_tag}, {bits} bit); PCM 8/16/24/32 and float32 are supported"
                    ));
                }
            };
            sum += s;
        }
        mono.push((sum / channels as f32).clamp(-1.0, 1.0));
    }
    Ok(WavData {
        sample_rate,
        channels,
        bits_per_sample: bits,
        samples: mono,
    })
}

pub fn load_wav_file(path: &Path) -> Result<WavData> {
    let data = std::fs::read(path)?;
    parse_wav(&data)
}

/// Convert WAV data into a tracker sample (no loop, 16-bit storage preferred).
pub fn wav_to_sample(wav: &WavData, name: &str) -> Sample {
    let mut data = wav.samples.clone();
    let truncated = data.len() > MAX_SAMPLE_FRAMES;
    if truncated {
        data.truncate(MAX_SAMPLE_FRAMES);
    }
    Sample {
        name: name.chars().take(22).collect(),
        data,
        volume: 64,
        finetune: 0,
        panning: 128,
        rel_note: 0,
        loop_start: 0,
        loop_length: 0,
        loop_type: crate::model::LoopType::None,
        bits: 16,
    }
}

fn wav_header(sample_rate: u32, data_len: u32) -> Vec<u8> {
    wav_header_channels(sample_rate, 2, data_len)
}

fn wav_header_channels(sample_rate: u32, channels: u16, data_len: u32) -> Vec<u8> {
    let bits: u16 = 16;
    let mut out = Vec::with_capacity(44);
    out.extend_from_slice(b"RIFF");
    out.extend_from_slice(&(36u32.saturating_add(data_len)).to_le_bytes());
    out.extend_from_slice(b"WAVE");
    out.extend_from_slice(b"fmt ");
    out.extend_from_slice(&16u32.to_le_bytes());
    out.extend_from_slice(&1u16.to_le_bytes()); // PCM
    out.extend_from_slice(&channels.to_le_bytes());
    out.extend_from_slice(&sample_rate.to_le_bytes());
    out.extend_from_slice(&(sample_rate * channels as u32 * (bits / 8) as u32).to_le_bytes());
    out.extend_from_slice(&(channels * (bits / 8)).to_le_bytes());
    out.extend_from_slice(&bits.to_le_bytes());
    out.extend_from_slice(b"data");
    out.extend_from_slice(&data_len.to_le_bytes());
    out
}

fn pcm16_bytes(samples: &[f32], out: &mut Vec<u8>) {
    out.clear();
    out.reserve(samples.len() * 2);
    for &s in samples {
        let v = (s.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// Encode interleaved stereo f32 samples as 16-bit PCM WAV bytes.
pub fn encode_wav(sample_rate: u32, interleaved_stereo: &[f32]) -> Vec<u8> {
    let data_len = (interleaved_stereo.len() * 2) as u32;
    let mut out = wav_header(sample_rate, data_len);
    out.reserve(data_len as usize);
    let mut scratch = Vec::new();
    pcm16_bytes(interleaved_stereo, &mut scratch);
    out.extend_from_slice(&scratch);
    out
}

/// Incremental 16-bit stereo WAV writer used by the background song exporter.
/// Writes a placeholder header, appends PCM chunks, then rewrites the header on
/// [`finish`](Self::finish).
pub struct WavStreamWriter {
    writer: BufWriter<File>,
    sample_rate: u32,
    data_bytes: u64,
    scratch: Vec<u8>,
}

impl WavStreamWriter {
    pub fn create(path: &Path, sample_rate: u32) -> Result<Self> {
        let file = File::create(path)?;
        let mut writer = BufWriter::new(file);
        writer.write_all(&wav_header(sample_rate, 0))?;
        Ok(Self {
            writer,
            sample_rate,
            data_bytes: 0,
            scratch: Vec::new(),
        })
    }

    pub fn write_interleaved(&mut self, samples: &[f32]) -> Result<()> {
        pcm16_bytes(samples, &mut self.scratch);
        self.writer.write_all(&self.scratch)?;
        self.data_bytes += self.scratch.len() as u64;
        Ok(())
    }

    /// Rewrite the RIFF/data sizes at the start of the file and flush.
    pub fn finish(mut self) -> Result<u64> {
        if self.data_bytes > (u32::MAX as u64) - 36 {
            return format_err("WAV export exceeds the 4 GB RIFF size limit");
        }
        let frames = self.data_bytes / 4;
        self.writer.flush()?;
        let header = wav_header(self.sample_rate, self.data_bytes as u32);
        {
            let file = self.writer.get_mut();
            file.seek(SeekFrom::Start(0))?;
            file.write_all(&header)?;
            file.flush()?;
        }
        Ok(frames)
    }
}

pub fn write_wav(path: &Path, sample_rate: u32, interleaved_stereo: &[f32]) -> Result<()> {
    let bytes = encode_wav(sample_rate, interleaved_stereo);
    let file = File::create(path)?;
    let mut w = BufWriter::new(file);
    w.write_all(&bytes)?;
    w.flush()?;
    Ok(())
}

/// Write a mono 16-bit PCM WAV. Used for exporting Starter Kit samples, which
/// are mono XM sample data.
pub fn write_wav_mono(path: &Path, sample_rate: u32, samples: &[f32]) -> Result<()> {
    let data_len = (samples.len() * 2) as u32;
    let mut bytes = wav_header_channels(sample_rate, 1, data_len);
    let mut pcm = Vec::new();
    pcm16_bytes(samples, &mut pcm);
    bytes.extend_from_slice(&pcm);
    let file = File::create(path)?;
    let mut w = BufWriter::new(file);
    w.write_all(&bytes)?;
    w.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stream_writer_matches_encode_wav() {
        let dir = std::env::temp_dir().join(format!(
            "loomtrak_stream_{}_{}",
            std::process::id(),
            "wavwriter"
        ));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("stream.wav");
        let samples: Vec<f32> = (0..1000).map(|i| ((i as f32) * 0.03).sin() * 0.5).collect();
        let mut w = WavStreamWriter::create(&path, 44100).unwrap();
        w.write_interleaved(&samples[..500]).unwrap();
        w.write_interleaved(&samples[500..]).unwrap();
        assert_eq!(w.finish().unwrap(), 500);
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(bytes, encode_wav(44100, &samples));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_dir(&dir);
    }

    #[test]
    fn wav_roundtrip() {
        let samples: Vec<f32> = vec![0.0, 0.5, -0.5, 1.0, -1.0, 0.25, -0.25, 0.0];
        let bytes = encode_wav(44100, &samples);
        let wav = parse_wav(&bytes).unwrap();
        assert_eq!(wav.sample_rate, 44100);
        assert_eq!(wav.channels, 2);
        // Stereo -> mono downmix: pairs (L,R) average.
        assert_eq!(wav.samples.len(), 4);
        assert!((wav.samples[0] - 0.25).abs() < 0.001);
        assert!((wav.samples[1] - 0.25).abs() < 0.001);
    }

    #[test]
    fn parse_8bit_mono() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(36u32 + 4).to_le_bytes());
        bytes.extend_from_slice(b"WAVEfmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&8000u32.to_le_bytes());
        bytes.extend_from_slice(&8000u32.to_le_bytes());
        bytes.extend_from_slice(&1u16.to_le_bytes());
        bytes.extend_from_slice(&8u16.to_le_bytes());
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&4u32.to_le_bytes());
        bytes.extend_from_slice(&[128, 192, 64, 0]);
        let wav = parse_wav(&bytes).unwrap();
        assert_eq!(wav.samples.len(), 4);
        assert!((wav.samples[1] - 0.5).abs() < 1e-6);
        assert!((wav.samples[2] + 0.5).abs() < 1e-6);
        assert!((wav.samples[3] + 1.0).abs() < 1e-6);
    }
}
