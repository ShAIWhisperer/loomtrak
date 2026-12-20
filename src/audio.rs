//! Real-time audio output using CPAL (ALSA on Linux).

use std::sync::{Arc, Mutex};
use std::time::Instant;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{
    BufferSize, SampleFormat, Stream, StreamConfig, SupportedBufferSize, SupportedStreamConfig,
};

use crate::engine::Engine;

pub struct AudioOutput {
    _stream: Stream,
    pub sample_rate: u32,
    pub device_name: String,
}

/// Build stream configs to try in order: a balanced fixed buffer first
/// (1024 frames ≈ 23 ms, then 512 frames ≈ 11 ms, clamped to the device's
/// advertised range), falling back to the platform default buffer.
///
/// CPAL's ALSA backend splits a fixed buffer into four periods, so 1024 gives
/// a 256-frame period (≈ 5.8 ms at 44.1 kHz) instead of a tiny period that
/// makes the callback easy to starve under CPU load.
fn preferred_configs(supported: &SupportedStreamConfig) -> Vec<StreamConfig> {
    let base: StreamConfig = supported.config();
    let mut configs = Vec::new();
    if let SupportedBufferSize::Range { min, max } = *supported.buffer_size() {
        for preferred in [1024u32, 512u32] {
            let frames = preferred.clamp(min, max);
            if frames == 0 {
                continue;
            }
            let mut config = base.clone();
            config.buffer_size = BufferSize::Fixed(frames);
            if !configs
                .iter()
                .any(|c: &StreamConfig| c.buffer_size == config.buffer_size)
            {
                configs.push(config);
            }
        }
    }
    let mut fallback = base;
    fallback.buffer_size = BufferSize::Default;
    configs.push(fallback);
    configs
}

fn audio_err(err: cpal::StreamError) {
    eprintln!("audio stream error: {err}");
}

/// Open the default output device and stream the engine in real time.
///
/// The engine's mix rate is updated to the device sample rate before the
/// stream starts. A balanced fixed buffer (~23 ms) is requested first so the
/// callback has enough slack to survive UI work and CPU contention while
/// keeping keyboard auditioning responsive; if the backend rejects it, a
/// 512-frame buffer and then the default buffer are tried automatically.
pub fn start_audio(engine: Arc<Mutex<Engine>>) -> Result<AudioOutput, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no default audio output device".to_string())?;
    let device_name = device.name().unwrap_or_else(|_| "output".to_string());
    let supported = device
        .default_output_config()
        .map_err(|e| format!("no default output config: {e}"))?;
    let sample_format = supported.sample_format();
    let configs = preferred_configs(&supported);
    let sample_rate = supported.sample_rate().0;
    let channels = supported.channels() as usize;

    {
        let mut eng = engine
            .lock()
            .map_err(|_| "engine mutex poisoned".to_string())?;
        eng.set_mix_rate(sample_rate);
    }

    let stream = match sample_format {
        SampleFormat::F32 => {
            let mut built = None;
            let mut last_err = String::new();
            for config in &configs {
                let eng = Arc::clone(&engine);
                let mut temp: Vec<f32> = Vec::with_capacity(8192);
                match device.build_output_stream(
                    config,
                    move |data: &mut [f32], _| {
                        fill_f32(data, channels, &eng, &mut temp);
                    },
                    audio_err,
                    None,
                ) {
                    Ok(stream) => {
                        built = Some(stream);
                        break;
                    }
                    Err(e) => last_err = e.to_string(),
                }
            }
            built.ok_or_else(|| format!("failed to build f32 output stream: {last_err}"))?
        }
        SampleFormat::I16 => {
            let mut built = None;
            let mut last_err = String::new();
            for config in &configs {
                let eng = Arc::clone(&engine);
                let mut temp: Vec<f32> = Vec::with_capacity(8192);
                match device.build_output_stream(
                    config,
                    move |data: &mut [i16], _| {
                        fill_converted(data, channels, &eng, &mut temp, |s| {
                            (s.clamp(-1.0, 1.0) * 32767.0).round() as i16
                        });
                    },
                    audio_err,
                    None,
                ) {
                    Ok(stream) => {
                        built = Some(stream);
                        break;
                    }
                    Err(e) => last_err = e.to_string(),
                }
            }
            built.ok_or_else(|| format!("failed to build i16 output stream: {last_err}"))?
        }
        SampleFormat::U16 => {
            let mut built = None;
            let mut last_err = String::new();
            for config in &configs {
                let eng = Arc::clone(&engine);
                let mut temp: Vec<f32> = Vec::with_capacity(8192);
                match device.build_output_stream(
                    config,
                    move |data: &mut [u16], _| {
                        fill_converted(data, channels, &eng, &mut temp, |s| {
                            ((s.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0).round() as u16
                        });
                    },
                    audio_err,
                    None,
                ) {
                    Ok(stream) => {
                        built = Some(stream);
                        break;
                    }
                    Err(e) => last_err = e.to_string(),
                }
            }
            built.ok_or_else(|| format!("failed to build u16 output stream: {last_err}"))?
        }
        other => {
            return Err(format!(
                "unsupported output sample format {other:?} (f32/i16/u16 supported)"
            ));
        }
    };
    stream
        .play()
        .map_err(|e| format!("failed to start audio stream: {e}"))?;
    Ok(AudioOutput {
        _stream: stream,
        sample_rate,
        device_name,
    })
}

fn render_stereo(engine: &Arc<Mutex<Engine>>, frames: usize, temp: &mut Vec<f32>) {
    let need = frames * 2;
    if temp.len() < need {
        temp.resize(need, 0.0);
    }
    let buf = &mut temp[..need];
    match engine.lock() {
        Ok(mut eng) => {
            let started = Instant::now();
            eng.render(buf);
            eng.note_render_time(started.elapsed(), frames);
        }
        Err(_) => buf.fill(0.0),
    }
}

fn fill_f32(data: &mut [f32], channels: usize, engine: &Arc<Mutex<Engine>>, temp: &mut Vec<f32>) {
    if channels == 0 {
        return;
    }
    let frames = data.len() / channels;
    render_stereo(engine, frames, temp);
    for f in 0..frames {
        let l = temp[f * 2];
        let r = temp[f * 2 + 1];
        match channels {
            1 => data[f] = (l + r) * 0.5,
            2 => {
                data[f * 2] = l;
                data[f * 2 + 1] = r;
            }
            n => {
                data[f * n] = l;
                data[f * n + 1] = r;
                for c in 2..n {
                    data[f * n + c] = 0.0;
                }
            }
        }
    }
}

fn fill_converted<T: Copy + Default>(
    data: &mut [T],
    channels: usize,
    engine: &Arc<Mutex<Engine>>,
    temp: &mut Vec<f32>,
    convert: impl Fn(f32) -> T,
) {
    if channels == 0 {
        return;
    }
    let frames = data.len() / channels;
    render_stereo(engine, frames, temp);
    for f in 0..frames {
        let l = temp[f * 2];
        let r = temp[f * 2 + 1];
        match channels {
            1 => data[f] = convert((l + r) * 0.5),
            2 => {
                data[f * 2] = convert(l);
                data[f * 2 + 1] = convert(r);
            }
            n => {
                data[f * n] = convert(l);
                data[f * n + 1] = convert(r);
                for c in 2..n {
                    data[f * n + c] = T::default();
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use cpal::{SampleRate, SupportedStreamConfig};

    fn fake_supported(buffer: SupportedBufferSize) -> SupportedStreamConfig {
        SupportedStreamConfig::new(2, SampleRate(48000), buffer, SampleFormat::F32)
    }

    #[test]
    fn preferred_configs_try_low_latency_then_default() {
        let configs = preferred_configs(&fake_supported(SupportedBufferSize::Range {
            min: 32,
            max: 4096,
        }));
        assert_eq!(configs.len(), 3);
        assert_eq!(configs[0].buffer_size, BufferSize::Fixed(1024));
        assert_eq!(configs[1].buffer_size, BufferSize::Fixed(512));
        assert_eq!(configs[2].buffer_size, BufferSize::Default);

        // Clamp to the device range and avoid duplicate attempts.
        let configs = preferred_configs(&fake_supported(SupportedBufferSize::Range {
            min: 300,
            max: 400,
        }));
        assert_eq!(configs.len(), 2);
        assert_eq!(configs[0].buffer_size, BufferSize::Fixed(400));
        assert_eq!(configs[1].buffer_size, BufferSize::Default);

        // Unknown range falls straight back to the backend default.
        let configs = preferred_configs(&fake_supported(SupportedBufferSize::Unknown));
        assert_eq!(configs.len(), 1);
        assert_eq!(configs[0].buffer_size, BufferSize::Default);
    }
}
