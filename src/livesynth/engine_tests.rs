//! Engine-level tests for live synth instruments (ACID-1 through the mixer).

use super::acid_seq::{write_cutoff_sweep, AcidSeq};
use super::*;
use crate::engine::master_fx::FxPreset;
use crate::engine::{render_module, Engine};

const RATE: u32 = 44100;

fn acid_instrument(params: AcidParams) -> Instrument {
    Instrument {
        name: "ACID-1".into(),
        synth: Some(SynthPatch::Acid(params)),
        ..Instrument::default()
    }
}

fn open_params() -> AcidParams {
    AcidParams {
        cutoff: 255,
        resonance: 0,
        env_mod: 0,
        drive: 0,
        gate: 255,
        ..AcidPreset::Classic.params()
    }
}

/// Two channels: channel 0 holds the acid line, channel 1 is empty.
fn acid_module(params: AcidParams, cells: &[(usize, Cell)]) -> Module {
    let mut m = Module::new(2);
    m.channels = 2;
    m.speed = 6;
    m.bpm = 125;
    m.orders = vec![0];
    m.patterns[0] = Pattern::new(16, 2);
    m.instruments[0] = acid_instrument(params);
    for &(row, cell) in cells {
        m.patterns[0].set(row, 0, 2, cell);
    }
    m
}

fn note(n: u8) -> Cell {
    Cell {
        note: n,
        instrument: 1,
        ..Cell::default()
    }
}

fn render(e: &mut Engine, frames: usize) -> Vec<f32> {
    let mut buf = vec![0.0f32; frames * 2];
    for chunk in buf.chunks_mut(1024) {
        e.render(chunk);
    }
    buf
}

fn rms(x: &[f32]) -> f32 {
    (x.iter().map(|v| v * v).sum::<f32>() / x.len().max(1) as f32).sqrt()
}

fn mono(x: &[f32]) -> Vec<f32> {
    x.chunks(2).map(|f| f[0] + f[1]).collect()
}

fn acid(e: &Engine, ch: usize) -> AcidVoice {
    *e.synth_voice(ch)
        .and_then(|v| v.acid())
        .expect("acid voice")
}

#[test]
fn synth_instrument_plays_through_the_mixer_and_scopes() {
    let m = acid_module(
        AcidPreset::Classic.params(),
        &[(0, note(37)), (4, note(44))],
    );
    let mut e = Engine::new(m, RATE);
    e.play_song(0, 0);
    let out = render(&mut e, RATE as usize / 2);
    assert!(rms(&out) > 0.02, "acid line audible: {}", rms(&out));
    assert!(e.synth_voice_active(0) || rms(&out[out.len() / 2..]) > 0.0);
    let tap = e.vis.channel(0);
    assert!(
        tap.iter().any(|v| v.abs() > 0.01),
        "visualizer tap sees the synth"
    );
    assert!(e.vis.channel(1).iter().all(|v| *v == 0.0));
    assert_eq!(e.channel_instrument(0), 1);
    // Stop clears voices and output.
    e.stop();
    assert!(!e.synth_voice_active(0));
    let silent = render(&mut e, 2048);
    assert!(silent.iter().all(|v| *v == 0.0));
}

#[test]
fn engine_pitch_matches_the_note_within_cents() {
    // C-3 = 130.81 Hz, A-3 (note 46) = 220 Hz.
    for (n, hz) in [(37u8, 130.8128f32), (46, 220.0), (25, 65.4064)] {
        let m = acid_module(open_params(), &[(0, note(n))]);
        let mut e = Engine::new(m, RATE);
        e.play_pattern(0, 0);
        let out = mono(&render(&mut e, RATE as usize));
        let measured = super::acid::tests_support::measure_hz(&out[2000..], RATE as f32);
        let cents = 1200.0 * (measured / hz).log2();
        assert!(cents.abs() < 4.0, "note {n}: {measured} Hz ({cents} cents)");
    }
}

#[test]
fn mute_and_solo_silence_synth_channels_but_keep_time() {
    let m = acid_module(open_params(), &[(0, note(37))]);
    let mut e = Engine::new(m, RATE);
    e.play_song(0, 0);
    render(&mut e, 4096);
    e.mute[0] = true;
    // Skip the limiter's 2 ms lookahead, which still holds unmuted audio.
    let muted = render(&mut e, 8192);
    assert!(rms(&muted[400..]) < 1e-4, "muted synth is silent");
    assert!(e.synth_voice_active(0), "voice keeps running while muted");
    e.mute[0] = false;
    e.solo[1] = true;
    assert!(
        rms(&render(&mut e, 8192)[400..]) < 1e-4,
        "solo on another channel"
    );
    e.solo[1] = false;
    e.solo[0] = true;
    assert!(
        rms(&render(&mut e, 8192)) > 0.02,
        "solo on the synth channel"
    );
}

#[test]
fn keyjazz_preview_plays_and_releases_with_a_tail() {
    let m = acid_module(AcidPreset::Classic.params(), &[]);
    let mut e = Engine::new(m, RATE);
    e.preview_note_on(1, 37);
    let held = render(&mut e, 8192);
    assert!(rms(&held) > 0.02);
    assert!(e.synth_preview_active());
    e.stop_preview();
    let tail = render(&mut e, RATE as usize / 10);
    assert!(tail[..2000].iter().any(|v| v.abs() > 1e-3), "release tail");
    assert!(!e.synth_preview_active(), "preview ends after release");
    assert!(render(&mut e, 1024).iter().all(|v| *v == 0.0));
    // Acid Lab audition: a gated, accented step preview ends by itself.
    e.preview_synth_note(1, 40, true, Some(0.5));
    let step = render(&mut e, RATE as usize / 4);
    assert!(rms(&step) > 0.02);
    assert!(!e.synth_preview_active());
}

#[test]
fn master_fx_rack_and_limiter_process_synth_output() {
    let m = acid_module(AcidPreset::Classic.params(), &[(0, note(37))]);
    let mut dry = Engine::new(m.clone(), RATE);
    let mut wet = Engine::new(m, RATE);
    wet.set_master_fx(FxPreset::Telephone.settings());
    dry.play_song(0, 0);
    wet.play_song(0, 0);
    let a = render(&mut dry, 16384);
    let b = render(&mut wet, 16384);
    let diff: f32 = a.iter().zip(&b).map(|(x, y)| (x - y).abs()).sum();
    assert!(diff > 1.0, "FX rack changes the synth: {diff}");
    assert!(b.iter().all(|v| v.abs() <= 1.0));
}

#[test]
fn slide_glides_legato_and_holds_the_gate_into_it() {
    let mut slide = note(49);
    slide.effect = FX_TONE_PORTA;
    slide.param = 0x40;
    let params = AcidParams {
        gate: 0x40, // short gate: only the slide look-ahead keeps it open
        ..AcidPreset::Classic.params()
    };
    // Row 2 ties (slides to the same note), which holds row 1's gate too.
    let m = acid_module(params, &[(0, note(37)), (1, slide), (2, slide)]);
    let mut e = Engine::new(m, RATE);
    e.play_song(0, 0);
    // Speed 6 at 125 BPM: 20 ms ticks, 120 ms rows.
    let row = (RATE as f32 * 0.12) as usize;
    render(&mut e, row - 200);
    let v = acid(&e, 0);
    assert!(v.gate_open(), "gate held into the slide");
    let meg_before = v.probe().meg;
    render(&mut e, 200 + 300);
    let v = acid(&e, 0);
    assert!(v.probe().meg < meg_before, "no envelope retrigger on slide");
    let f = v.frequency();
    assert!(f > 135.0 && f < 255.0, "mid-glide frequency {f}");
    render(&mut e, (RATE as f32 * 0.08) as usize);
    let f = acid(&e, 0).frequency();
    assert!(
        (1200.0 * (f / 261.63f32).log2()).abs() < 10.0,
        "lands on C-4: {f}"
    );
    // Without a following slide the short gate closes inside the row.
    let m = acid_module(params, &[(0, note(37)), (2, note(37))]);
    let mut e = Engine::new(m, RATE);
    e.play_song(0, 0);
    render(&mut e, row - 200);
    assert!(!acid(&e, 0).gate_open(), "normal notes are gated");
}

#[test]
fn slide_into_a_rest_ties_the_gate_until_the_note_off() {
    let tie = Cell {
        effect: FX_TONE_PORTA,
        param: 0x40,
        ..Cell::default()
    };
    let off = Cell {
        note: NOTE_OFF,
        ..Cell::default()
    };
    let params = AcidParams {
        gate: 0x40,
        ..AcidPreset::Classic.params()
    };
    let m = acid_module(params, &[(0, note(37)), (1, tie), (2, off)]);
    let mut e = Engine::new(m, RATE);
    e.play_song(0, 0);
    let row = (RATE as f32 * 0.12) as usize;
    render(&mut e, row * 2 - 200);
    let v = acid(&e, 0);
    assert!(v.gate_open(), "gate held through the tie row");
    let f = v.frequency();
    assert!(
        (1200.0 * (f / 130.81f32).log2()).abs() < 5.0,
        "tie keeps the pitch: {f}"
    );
    render(&mut e, 400);
    assert!(!acid(&e, 0).gate_open(), "note-off after the tie releases");
}

#[test]
fn accent_volume_column_is_louder_and_brighter() {
    let mut acc = note(37);
    acc.volume = ACCENT_VOLUME_COLUMN;
    let p = AcidPreset::Classic.params();
    let mut plain = Engine::new(acid_module(p, &[(0, note(37))]), RATE);
    let mut accent = Engine::new(acid_module(p, &[(0, acc)]), RATE);
    plain.play_song(0, 0);
    accent.play_song(0, 0);
    let n = (RATE as f32 * 0.06) as usize;
    let a = render(&mut plain, n);
    let b = render(&mut accent, n);
    assert!(rms(&b) > rms(&a) * 1.5, "accent {} vs {}", rms(&b), rms(&a));
    assert!(acid(&accent, 0).probe().acc_cap > 0.1);
    assert_eq!(acid(&plain, 0).probe().acc_cap, 0.0);
}

#[test]
fn cutoff_automation_effects_drive_the_voice() {
    let mut c0 = note(37);
    c0.effect = FX_SYNTH_CUTOFF;
    c0.param = 0x10;
    let c4 = Cell {
        effect: FX_SYNTH_CUTOFF,
        param: 0xF0,
        ..Cell::default()
    };
    let c8 = Cell {
        effect: FX_SYNTH_PARAM,
        param: 0x5F, // WAVE = square
        ..Cell::default()
    };
    let m = acid_module(AcidPreset::Classic.params(), &[(0, c0), (4, c4), (8, c8)]);
    let mut e = Engine::new(m, RATE);
    e.play_song(0, 0);
    render(&mut e, 1000);
    assert_eq!(acid(&e, 0).params().cutoff, 0x10);
    let row = (RATE as f32 * 0.12) as usize;
    render(&mut e, row * 4);
    assert_eq!(acid(&e, 0).params().cutoff, 0xF0);
    render(&mut e, row * 4);
    assert_eq!(acid(&e, 0).params().wave, AcidWave::Square);
    // Knob moves on the instrument reach the playing voice.
    if let Some(SynthPatch::Acid(p)) = e.module.instruments[0].synth.as_mut() {
        p.resonance = 3;
    }
    render(&mut e, 2048);
    assert_eq!(acid(&e, 0).params().resonance, 3);
    assert_eq!(acid(&e, 0).params().cutoff, 0xF0, "automation kept");
}

#[test]
fn synth_effect_letters_leave_sample_instruments_unchanged() {
    let mut m = Module::new(1);
    m.channels = 1;
    m.orders = vec![0];
    m.patterns[0] = Pattern::new(8, 1);
    m.instruments[0] = Instrument {
        samples: vec![Sample {
            data: (0..2000).map(|i| ((i as f32) * 0.07).sin() * 0.5).collect(),
            volume: 64,
            loop_start: 0,
            loop_length: 2000,
            loop_type: LoopType::Forward,
            bits: 16,
            ..Sample::default()
        }],
        ..Instrument::default()
    };
    m.patterns[0].set(0, 0, 1, note(49));
    let reference = render_module(&m, RATE, 0.5);
    for (row, fx) in [
        (1usize, FX_SYNTH_CUTOFF),
        (2, FX_SYNTH_RESONANCE),
        (3, FX_SYNTH_ENV_MOD),
        (4, FX_SYNTH_PARAM),
    ] {
        m.patterns[0].set(
            row,
            0,
            1,
            Cell {
                effect: fx,
                param: 0x33,
                ..Cell::default()
            },
        );
    }
    assert_eq!(render_module(&m, RATE, 0.5), reference);
}

#[test]
fn render_module_and_demo_line_include_the_synth() {
    let mut m = acid_module(AcidPreset::Classic.params(), &[]);
    m.patterns[0] = Pattern::new(32, 2);
    AcidSeq::demo().write(&mut m.patterns[0], 0, 2, 1);
    write_cutoff_sweep(&mut m.patterns[0], 0, 2, 0x10, 0xE0, 2);
    let out = render_module(&m, RATE, 10.0);
    let secs = out.len() as f32 / 2.0 / RATE as f32;
    assert!(
        secs > 3.0 && secs < 4.5,
        "32 rows at 125 BPM / speed 6: {secs}"
    );
    assert!(rms(&out) > 0.03);
    assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
}

#[test]
fn sample_note_after_synth_kills_the_voice_and_note_off_releases() {
    let mut m = acid_module(open_params(), &[(0, note(37))]);
    m.instruments[1] = Instrument {
        samples: vec![Sample {
            data: vec![0.1; 4000],
            volume: 64,
            bits: 16,
            ..Sample::default()
        }],
        ..Instrument::default()
    };
    m.patterns[0].set(
        2,
        0,
        2,
        Cell {
            note: NOTE_OFF,
            ..Cell::default()
        },
    );
    m.patterns[0].set(
        4,
        0,
        2,
        Cell {
            note: 49,
            instrument: 2,
            ..Cell::default()
        },
    );
    let mut e = Engine::new(m, RATE);
    e.play_song(0, 0);
    let row = (RATE as f32 * 0.12) as usize;
    render(&mut e, row + 100);
    assert!(acid(&e, 0).gate_open(), "HOLD gate stays open");
    render(&mut e, row + 2000);
    assert!(!acid(&e, 0).gate_open(), "note-off closes the gate");
    render(&mut e, row * 2);
    assert!(!e.synth_voice_active(0));
}
