//! Background WAV song export with progress and cancellation.
//!
//! The UI spawns an offline renderer thread with a clone of the module. The
//! thread streams 16-bit PCM into a temporary WAV next to the destination and
//! atomically renames it into place when finished, so cancelling or a failure
//! never destroys an existing destination file.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};

use crate::engine::master_fx::FX_TAIL_MAX_SECONDS;
use crate::engine::{Engine, MixSnapshot};
use crate::model::Module;
use crate::wav::WavStreamWriter;

pub const EXPORT_SAMPLE_RATE: u32 = 44100;
pub const EXPORT_MAX_SECONDS: f64 = 600.0;
const CHUNK_FRAMES: usize = 1024;

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct WavExportProgress {
    pub path: PathBuf,
    pub est_seconds: f32,
    pub done_seconds: f32,
    /// Estimated completion fraction in `0.0..=1.0`.
    pub progress: f32,
    /// True when rendering has passed the static duration estimate (for
    /// example a song that loops via jumps until the safety cap).
    pub extended: bool,
    pub cancelling: bool,
    pub finished: bool,
}

#[derive(Clone, Debug)]
pub struct WavExportDone {
    pub path: PathBuf,
    pub seconds: f64,
    pub frames: u64,
}

#[derive(Clone, Debug)]
pub enum WavExportOutcome {
    Completed(WavExportDone),
    Cancelled,
    Failed(String),
}

pub struct WavExportHandle {
    path: PathBuf,
    progress: Arc<Mutex<WavExportProgress>>,
    cancel: Arc<AtomicBool>,
    result: Arc<Mutex<Option<WavExportOutcome>>>,
    join: Option<JoinHandle<()>>,
}

impl WavExportHandle {
    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn snapshot(&self) -> WavExportProgress {
        self.progress
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .clone()
    }

    /// Ask the worker to stop. The thread notices within one render chunk,
    /// removes the temporary file and records a `Cancelled` outcome.
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
        if let Ok(mut p) = self.progress.lock() {
            p.cancelling = true;
        }
    }

    /// Take the final outcome once the worker has finished and join its thread.
    pub fn take_outcome(&mut self) -> Option<WavExportOutcome> {
        let outcome = self.result.lock().unwrap_or_else(|p| p.into_inner()).take();
        if outcome.is_some() {
            if let Some(join) = self.join.take() {
                let _ = join.join();
            }
        }
        outcome
    }
}

pub fn spawn_wav_export(
    module: Module,
    path: PathBuf,
    sample_rate: u32,
    max_seconds: f64,
) -> WavExportHandle {
    spawn_wav_export_mix(
        module,
        path,
        sample_rate,
        max_seconds,
        MixSnapshot::default(),
    )
}

/// Like [`spawn_wav_export`], but renders with the supplied mixer snapshot
/// (master volume, per-channel fader levels, mute/solo).
pub fn spawn_wav_export_mix(
    module: Module,
    path: PathBuf,
    sample_rate: u32,
    max_seconds: f64,
    mix: MixSnapshot,
) -> WavExportHandle {
    spawn_wav_export_configured(module, path, sample_rate, max_seconds, mix)
}

/// Export a single pattern once as WAV, ignoring the rest of the order list
/// and any arranger lane overrides on other slots.
pub fn spawn_wav_export_pattern_mix(
    mut module: Module,
    path: PathBuf,
    sample_rate: u32,
    max_seconds: f64,
    mix: MixSnapshot,
    pattern_idx: usize,
) -> WavExportHandle {
    let pattern_idx = pattern_idx.min(module.patterns.len().saturating_sub(1));
    module.orders = vec![pattern_idx as u16];
    module.restart_pos = 0;
    module.arranger = None;
    spawn_wav_export_configured(module, path, sample_rate, max_seconds, mix)
}

fn spawn_wav_export_configured(
    module: Module,
    path: PathBuf,
    sample_rate: u32,
    max_seconds: f64,
    mix: MixSnapshot,
) -> WavExportHandle {
    let est_seconds = module.rough_duration_secs().max(0.05);
    let progress = Arc::new(Mutex::new(WavExportProgress {
        path: path.clone(),
        est_seconds,
        done_seconds: 0.0,
        progress: 0.0,
        extended: false,
        cancelling: false,
        finished: false,
    }));
    let cancel = Arc::new(AtomicBool::new(false));
    let result = Arc::new(Mutex::new(None));

    let thread_progress = Arc::clone(&progress);
    let thread_cancel = Arc::clone(&cancel);
    let thread_result = Arc::clone(&result);
    let thread_path = path.clone();

    let join = thread::spawn(move || {
        let temp = temp_path_for(&thread_path);
        let outcome = match render_stream(
            module,
            &temp,
            &thread_path,
            sample_rate,
            max_seconds,
            mix,
            &thread_progress,
            &thread_cancel,
        ) {
            Ok(RenderEnd::Completed(done)) => {
                mark_finished(&thread_progress, 1.0, false);
                WavExportOutcome::Completed(done)
            }
            Ok(RenderEnd::Cancelled) => {
                let _ = fs::remove_file(&temp);
                mark_finished(&thread_progress, 0.0, true);
                WavExportOutcome::Cancelled
            }
            Err(err) => {
                let _ = fs::remove_file(&temp);
                mark_finished(&thread_progress, 0.0, false);
                WavExportOutcome::Failed(err)
            }
        };
        *thread_result.lock().unwrap_or_else(|p| p.into_inner()) = Some(outcome);
    });

    WavExportHandle {
        path,
        progress,
        cancel,
        result,
        join: Some(join),
    }
}

fn mark_finished(progress: &Arc<Mutex<WavExportProgress>>, value: f32, cancelled: bool) {
    let mut p = progress.lock().unwrap_or_else(|p| p.into_inner());
    p.progress = value;
    p.finished = true;
    if cancelled {
        p.cancelling = true;
        p.done_seconds = 0.0;
    }
}

fn temp_path_for(path: &Path) -> PathBuf {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "export.wav".to_string());
    let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    path.with_file_name(format!(".{name}.{}.{}.part", std::process::id(), n))
}

enum RenderEnd {
    Completed(WavExportDone),
    Cancelled,
}

#[allow(clippy::too_many_arguments)]
fn render_stream(
    module: Module,
    temp: &Path,
    final_path: &Path,
    sample_rate: u32,
    max_seconds: f64,
    mix: MixSnapshot,
    progress: &Arc<Mutex<WavExportProgress>>,
    cancel: &Arc<AtomicBool>,
) -> std::result::Result<RenderEnd, String> {
    let est_seconds = {
        let p = progress.lock().unwrap_or_else(|p| p.into_inner());
        p.est_seconds.max(0.05) as f64
    };
    let mut wav = WavStreamWriter::create(temp, sample_rate).map_err(|e| e.to_string())?;
    let mut eng = Engine::new(module, sample_rate);
    eng.apply_mix_snapshot(&mix);
    eng.stop_at_end = true;
    eng.play_song(0, 0);

    let max_frames = (max_seconds.max(0.1) * sample_rate as f64) as u64;
    let fade_frames = (sample_rate as usize / 200).max(1);
    let mut pending: Vec<f32> = Vec::with_capacity((CHUNK_FRAMES + fade_frames) * 2);
    let mut buf = vec![0.0f32; CHUNK_FRAMES * 2];
    let mut rendered_frames: u64 = 0;
    // After the song ends, keep rendering while a master FX delay/reverb tail
    // is still ringing (bounded), so exports end like live playback does.
    let tail_max_frames = (FX_TAIL_MAX_SECONDS * sample_rate as f64) as u64;
    let mut tail_frames: u64 = 0;

    loop {
        let rendering_song = eng.playing;
        let rendering_tail =
            !rendering_song && eng.master_fx_ringing() && tail_frames < tail_max_frames;
        if !(rendering_song || rendering_tail) || rendered_frames >= max_frames {
            break;
        }
        if cancel.load(Ordering::Relaxed) {
            return Ok(RenderEnd::Cancelled);
        }
        let remaining = (max_frames - rendered_frames) as usize;
        let want = remaining.min(CHUNK_FRAMES);
        let slice = &mut buf[..want * 2];
        eng.render(slice);

        pending.extend_from_slice(slice);
        let pend_frames = pending.len() / 2;
        if pend_frames > fade_frames {
            let flush_frames = pend_frames - fade_frames;
            let split = flush_frames * 2;
            wav.write_interleaved(&pending[..split])
                .map_err(|e| e.to_string())?;
            pending.drain(..split);
        }
        rendered_frames += want as u64;
        if rendering_tail {
            tail_frames += want as u64;
        }
        let done_seconds = rendered_frames as f64 / sample_rate as f64;
        let extended = done_seconds > est_seconds * 1.05;
        let fraction = if extended {
            (done_seconds / max_seconds.max(1.0)).clamp(0.0, 0.99)
        } else {
            ((done_seconds / est_seconds) * 0.99).clamp(0.0, 0.99)
        };
        let mut p = progress.lock().unwrap_or_else(|p| p.into_inner());
        p.done_seconds = done_seconds as f32;
        p.progress = fraction as f32;
        p.extended = extended;
        if cancel.load(Ordering::Relaxed) {
            p.cancelling = true;
        }
    }

    // Apply the same short end fade as render_module, holding back the tail
    // until the song (or the duration cap) is reached.
    let pend_frames = pending.len() / 2;
    let fade = fade_frames.min(pend_frames);
    for i in 0..fade {
        let idx = pend_frames - 1 - i;
        let g = i as f32 / fade as f32;
        pending[idx * 2] *= g;
        pending[idx * 2 + 1] *= g;
    }
    if !pending.is_empty() {
        wav.write_interleaved(&pending).map_err(|e| e.to_string())?;
    }
    wav.finish().map_err(|e| e.to_string())?;
    if cancel.load(Ordering::Relaxed) {
        return Ok(RenderEnd::Cancelled);
    }
    match fs::rename(temp, final_path) {
        Ok(()) => {}
        Err(first) => {
            // Windows does not replace an existing destination on rename.
            if final_path.exists() {
                fs::remove_file(final_path).map_err(|e| {
                    format!(
                        "cannot replace {}: {e} (rename first failed: {first})",
                        final_path.display()
                    )
                })?;
            }
            fs::rename(temp, final_path).map_err(|e| {
                format!(
                    "cannot finalize {}: {e} (rename first failed: {first})",
                    final_path.display()
                )
            })?;
        }
    }
    let seconds = rendered_frames as f64 / sample_rate as f64;
    Ok(RenderEnd::Completed(WavExportDone {
        path: final_path.to_path_buf(),
        seconds,
        frames: rendered_frames,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Cell, Instrument, LoopType, Module, Pattern, Sample};
    use std::time::{Duration, Instant};

    fn wait(job: &mut WavExportHandle) -> WavExportOutcome {
        let start = Instant::now();
        loop {
            if let Some(out) = job.take_outcome() {
                return out;
            }
            assert!(
                start.elapsed() < Duration::from_secs(30),
                "export timed out"
            );
            thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn background_export_writes_wav_with_progress() {
        let mut m = Module::new(4);
        m.speed = 1;
        m.bpm = 255;
        m.patterns[0].resize_rows(2, 4);
        let dir = std::env::temp_dir().join(format!("loomtrak_export_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("bg.wav");
        let mut job = spawn_wav_export(m, path.clone(), 44100, 60.0);
        let outcome = wait(&mut job);
        match outcome {
            WavExportOutcome::Completed(done) => {
                assert_eq!(done.path, path);
                assert!(done.frames > 1000);
                assert!(done.seconds > 0.0);
            }
            other => panic!("export failed: {other:?}"),
        }
        let snap = job.snapshot();
        assert!(snap.finished);
        assert!((snap.progress - 1.0).abs() < f32::EPSILON);
        let wav = crate::wav::load_wav_file(&path).unwrap();
        assert_eq!(wav.sample_rate, 44100);
        assert_eq!(wav.channels, 2);
        assert!(wav.samples.len() > 1000);
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn mix_snapshot_applies_master_and_channel_volume_to_export() {
        let mut m = Module::new(1);
        m.channels = 1;
        m.speed = 1;
        m.bpm = 255;
        m.orders = vec![0];
        m.patterns[0] = Pattern::new(1, 1);
        m.instruments[0] = Instrument {
            sample_map: [0; 96],
            samples: vec![Sample {
                data: vec![0.2; 200],
                volume: 64,
                loop_start: 0,
                loop_length: 200,
                loop_type: LoopType::Forward,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        m.patterns[0].set(
            0,
            0,
            1,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        let dir = std::env::temp_dir().join(format!("loomtrak_export_mix_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let render = |name: &str, mix: MixSnapshot| -> Vec<f32> {
            let path = dir.join(name);
            let mut job = spawn_wav_export_mix(m.clone(), path.clone(), 44100, 2.0, mix);
            match wait(&mut job) {
                WavExportOutcome::Completed(_) => {}
                other => panic!("export failed: {other:?}"),
            }
            let wav = crate::wav::load_wav_file(&path).unwrap();
            let _ = fs::remove_file(&path);
            wav.samples
        };
        let unity = render("unity.wav", MixSnapshot::default());
        let peak = unity.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(peak > 0.01, "unity export should contain audio: {peak}");

        let mut half_mix = MixSnapshot::default();
        half_mix.channel_volume[0] = 50;
        let half = render("half.wav", half_mix);
        let half_peak = half.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(
            (half_peak - peak * 0.5).abs() < 0.01,
            "50% channel fader should halve export: unity={peak} half={half_peak}"
        );

        let silent_mix = MixSnapshot {
            master_volume: 0,
            ..MixSnapshot::default()
        };
        let silent = render("silent.wav", silent_mix);
        assert!(
            silent.iter().all(|v| v.abs() < 1e-4),
            "0% master should render silence"
        );
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn master_fx_travel_into_export_and_tail_rings_out() {
        use crate::engine::master_fx::{FxPreset, MasterFxSettings};
        let mut m = Module::new(1);
        m.channels = 1;
        m.speed = 1;
        m.bpm = 255;
        m.orders = vec![0];
        m.patterns[0] = Pattern::new(4, 1);
        m.instruments[0] = Instrument {
            sample_map: [0; 96],
            samples: vec![Sample {
                data: (0..400).map(|i| ((i as f32) * 0.2).sin() * 0.5).collect(),
                volume: 64,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        m.patterns[0].set(
            0,
            0,
            1,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        let dir = std::env::temp_dir().join(format!("loomtrak_export_fx_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let render = |name: &str, fx: MasterFxSettings| -> Vec<f32> {
            let path = dir.join(name);
            let mix = MixSnapshot {
                master_fx: fx,
                ..MixSnapshot::default()
            };
            let mut job = spawn_wav_export_mix(m.clone(), path.clone(), 44100, 30.0, mix);
            match wait(&mut job) {
                WavExportOutcome::Completed(_) => {}
                other => panic!("export failed: {other:?}"),
            }
            let wav = crate::wav::load_wav_file(&path).unwrap();
            let _ = fs::remove_file(&path);
            wav.samples
        };
        let dry = render("dry.wav", MasterFxSettings::default());
        let bypassed = render(
            "bypassed.wav",
            MasterFxSettings {
                enabled: false,
                ..FxPreset::BigHall.settings()
            },
        );
        assert_eq!(dry, bypassed, "a bypassed rack must not change the export");
        let crushed = render(
            "crushed.wav",
            MasterFxSettings {
                crush_on: true,
                crush_bits: 3,
                crush_down: 1,
                crush_mix: 100,
                ..MasterFxSettings::default()
            },
        );
        assert_eq!(crushed.len(), dry.len(), "no tail without delay/reverb");
        assert_ne!(crushed, dry, "crusher must colour the export");
        let hall = render("hall.wav", FxPreset::BigHall.settings());
        assert!(
            hall.len() > dry.len() + 44100,
            "reverb tail should extend the export: {} vs {}",
            hall.len(),
            dry.len()
        );
        let tail_energy: f32 = hall[dry.len()..].iter().map(|v| v * v).sum();
        assert!(tail_energy > 1e-3, "tail should contain reverb");
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn pattern_export_renders_only_the_selected_pattern() {
        let mut m = Module::new(1);
        m.channels = 1;
        m.speed = 1;
        m.bpm = 255;
        m.orders = vec![0, 1];
        m.patterns = vec![Pattern::new(1, 1), Pattern::new(1, 1)];
        m.instruments[0] = Instrument {
            sample_map: [0; 96],
            samples: vec![Sample {
                data: vec![0.25; 400],
                volume: 64,
                loop_start: 0,
                loop_length: 400,
                loop_type: LoopType::Forward,
                bits: 16,
                ..Sample::default()
            }],
            ..Instrument::default()
        };
        m.patterns[0].set(
            0,
            0,
            1,
            Cell {
                note: 49,
                instrument: 1,
                ..Cell::default()
            },
        );
        let dir =
            std::env::temp_dir().join(format!("loomtrak_export_pattern_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let export = |name: &str, pat: usize| -> Vec<f32> {
            let path = dir.join(name);
            let mut job = spawn_wav_export_pattern_mix(
                m.clone(),
                path.clone(),
                44100,
                5.0,
                MixSnapshot::default(),
                pat,
            );
            match wait(&mut job) {
                WavExportOutcome::Completed(_) => {}
                other => panic!("pattern export failed: {other:?}"),
            }
            let wav = crate::wav::load_wav_file(&path).unwrap();
            let _ = fs::remove_file(&path);
            wav.samples
        };
        let p0 = export("p0.wav", 0);
        let peak0 = p0.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(peak0 > 0.01, "pattern 0 should contain audio: {peak0}");
        let p1 = export("p1.wav", 1);
        let peak1 = p1.iter().fold(0.0f32, |a, b| a.max(b.abs()));
        assert!(
            peak1 < 1e-4,
            "empty pattern 1 should export silence: {peak1}"
        );
        let _ = fs::remove_dir(&dir);
    }

    #[test]
    fn cancel_removes_partial_file_and_existing_destination_survives() {
        let mut m = Module::new(16);
        // A long, looping-ish multi-order song so the worker is still rendering
        // when we request cancellation.
        m.orders = vec![0; 128];
        m.patterns = vec![Pattern::new(64, 16)];
        let dir = std::env::temp_dir().join(format!("loomtrak_export_c_{}", std::process::id()));
        let _ = fs::create_dir_all(&dir);
        let path = dir.join("keep.wav");
        fs::write(&path, b"original").unwrap();
        let mut job = spawn_wav_export(m, path.clone(), 44100, 600.0);
        job.cancel();
        match wait(&mut job) {
            WavExportOutcome::Cancelled => {}
            other => panic!("expected cancel, got {other:?}"),
        }
        assert_eq!(fs::read(&path).unwrap(), b"original");
        // No temporary part files remain in the directory.
        let leftovers: Vec<_> = fs::read_dir(&dir)
            .unwrap()
            .filter_map(|e| e.ok())
            .filter(|e| e.file_name().to_string_lossy().contains(".part"))
            .collect();
        assert!(leftovers.is_empty(), "temp files remained: {leftovers:?}");
        let _ = fs::remove_file(&path);
        let _ = fs::remove_dir(&dir);
    }
}
