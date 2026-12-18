//! Real-time audio output using CPAL (ALSA on Linux).

use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, Stream, StreamConfig};

use crate::engine::Engine;

pub struct AudioOutput {
    _stream: Stream,
    pub sample_rate: u32,
    pub device_name: String,
}

/// Open the default output device and stream the engine in real time.
///
/// The engine's mix rate is updated to the device sample rate before the
/// stream starts.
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
    let config: StreamConfig = supported.into();
    let sample_rate = config.sample_rate.0;
    let channels = config.channels as usize;

    {
        let mut eng = engine
            .lock()
            .map_err(|_| "engine mutex poisoned".to_string())?;
        eng.set_mix_rate(sample_rate);
    }

    let err_fn = |err| {
        eprintln!("audio stream error: {err}");
    };

    let stream = match sample_format {
        SampleFormat::F32 => {
            let eng = Arc::clone(&engine);
            let mut temp: Vec<f32> = Vec::with_capacity(8192);
            device
                .build_output_stream(
                    &config,
                    move |data: &mut [f32], _| {
                        fill_f32(data, channels, &eng, &mut temp);
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| format!("failed to build f32 output stream: {e}"))?
        }
        SampleFormat::I16 => {
            let eng = Arc::clone(&engine);
            let mut temp: Vec<f32> = Vec::with_capacity(8192);
            device
                .build_output_stream(
                    &config,
                    move |data: &mut [i16], _| {
                        fill_converted(data, channels, &eng, &mut temp, |s| {
                            (s.clamp(-1.0, 1.0) * 32767.0).round() as i16
                        });
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| format!("failed to build i16 output stream: {e}"))?
        }
        SampleFormat::U16 => {
            let eng = Arc::clone(&engine);
            let mut temp: Vec<f32> = Vec::with_capacity(8192);
            device
                .build_output_stream(
                    &config,
                    move |data: &mut [u16], _| {
                        fill_converted(data, channels, &eng, &mut temp, |s| {
                            ((s.clamp(-1.0, 1.0) * 0.5 + 0.5) * 65535.0).round() as u16
                        });
                    },
                    err_fn,
                    None,
                )
                .map_err(|e| format!("failed to build u16 output stream: {e}"))?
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
        Ok(mut eng) => eng.render(buf),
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
