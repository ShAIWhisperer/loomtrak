//! Built-in Starter Kit: a procedurally synthesized instrument bank covering
//! drums, bass, leads, pads/keys and FX. Everything is generated in code so the
//! binary ships with no third-party samples and every sound is license-clean.

use std::f32::consts::TAU;

use crate::model::*;

const SR: f32 = 8363.0; // FT2 C-4 playback rate; samples are authored at this rate.

pub const STARTER_KIT_COUNT: usize = 28;

fn rng(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as i32 as f32) / (i32::MAX as f32)
}

fn normalize(data: &mut [f32], target_peak: f32) {
    let mut peak = 0.0f32;
    for &v in data.iter() {
        if v.is_finite() {
            peak = peak.max(v.abs());
        } else {
            peak = 1.0;
        }
    }
    if peak > 1e-6 {
        let scale = target_peak / peak;
        for v in data.iter_mut() {
            if v.is_finite() {
                *v = (*v * scale).clamp(-1.0, 1.0);
            } else {
                *v = 0.0;
            }
        }
    }
}

fn fade_tail(data: &mut [f32], frames: usize) {
    let n = data.len();
    let frames = frames.min(n);
    for i in 0..frames {
        let idx = n - frames + i;
        let g = i as f32 / frames.max(1) as f32;
        data[idx] *= g;
    }
}

fn one_shot(name: &str, mut data: Vec<f32>, volume: u8, panning: u8) -> Instrument {
    fade_tail(&mut data, (SR * 0.004) as usize);
    normalize(&mut data, 0.93);
    let sample = Sample {
        name: name.to_string(),
        data,
        volume,
        finetune: 0,
        panning,
        rel_note: 0,
        loop_start: 0,
        loop_length: 0,
        loop_type: LoopType::None,
        bits: 16,
    };
    instrument(name, sample)
}

fn looped(
    name: &str,
    frames: usize,
    cycles: f32,
    volume: u8,
    panning: u8,
    f: impl Fn(f32) -> f32,
) -> Instrument {
    let frames = frames.max(2);
    let mut data = Vec::with_capacity(frames);
    for i in 0..frames {
        let phase = TAU * cycles * i as f32 / frames as f32;
        data.push(f(phase));
    }
    normalize(&mut data, 0.92);
    let sample = Sample {
        name: name.to_string(),
        data,
        volume,
        finetune: 0,
        panning,
        rel_note: 0,
        loop_start: 0,
        loop_length: frames as u32,
        loop_type: LoopType::Forward,
        bits: 16,
    };
    instrument(name, sample)
}

fn instrument(name: &str, sample: Sample) -> Instrument {
    let mut ins = Instrument::default();
    ins.name = name.to_string();
    ins.samples.push(sample);
    ins.sample_map = [0; 96];
    ins
}

fn with_volume_env(
    mut ins: Instrument,
    points: &[(u16, u16)],
    sustain: u8,
    fadeout: u16,
) -> Instrument {
    ins.vol_env = Envelope {
        points: points.to_vec(),
        sustain,
        loop_start: 0,
        loop_end: 0,
        flags: 0x01 | 0x02, // On | Sustain
    };
    ins.fadeout = fadeout;
    ins
}

fn with_pluck_env(mut ins: Instrument) -> Instrument {
    ins.vol_env = Envelope {
        points: vec![(0, 64), (6, 34), (18, 10), (30, 0)],
        sustain: 0,
        loop_start: 0,
        loop_end: 0,
        flags: 0x01, // On (one-shot decay)
    };
    ins
}

// ---- Oscillator helpers (all periodic over the sample loop) ----------------

fn saw(phase: f32, harmonics: usize) -> f32 {
    let mut s = 0.0f32;
    for k in 1..=harmonics {
        s += (phase * k as f32).sin() / k as f32;
    }
    s * 0.55
}

fn square(phase: f32, harmonics: usize) -> f32 {
    let mut s = 0.0f32;
    let mut k = 1usize;
    while k <= harmonics {
        s += (phase * k as f32).sin() / k as f32;
        k += 2;
    }
    s * 0.8
}

fn triangle(phase: f32) -> f32 {
    let mut s = 0.0f32;
    for j in 0..5 {
        let k = (2 * j + 1) as f32;
        let sign = if j % 2 == 0 { 1.0 } else { -1.0 };
        s += sign * (phase * k).sin() / (k * k);
    }
    s * 0.9
}

// ---- Drum synthesis --------------------------------------------------------

#[allow(clippy::too_many_arguments)]
fn make_kick(
    name: &str,
    dur: f32,
    f_start: f32,
    f_end: f32,
    pitch_decay: f32,
    amp_decay: f32,
    click: f32,
    volume: u8,
) -> Instrument {
    let n = (SR * dur) as usize;
    let mut data = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut r = 0x1234_5678u32;
    for i in 0..n {
        let t = i as f32 / SR;
        let freq = f_end + (f_start - f_end) * (-t * pitch_decay).exp();
        phase += TAU * freq / SR;
        let attack = (t / 0.0008).min(1.0);
        let body = phase.sin() * (-t * amp_decay).exp();
        let tick = rng(&mut r) * (-t * 240.0).exp() * click;
        data.push((body + tick) * attack);
    }
    one_shot(name, data, volume, 128)
}

fn make_snare() -> Instrument {
    let n = (SR * 0.24) as usize;
    let mut data = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut r = 0x9E37_79B9u32;
    let mut hp_prev = 0.0f32;
    for i in 0..n {
        let t = i as f32 / SR;
        let noise = rng(&mut r);
        let hp = noise - hp_prev * 0.72;
        hp_prev = noise;
        phase += TAU * (170.0 + 85.0 * (-t * 34.0).exp()) / SR;
        let attack = (t / 0.0007).min(1.0);
        let body = phase.sin() * (-t * 22.0).exp() * 0.48;
        let snares = hp * (-t * 18.0).exp() * 0.62;
        data.push((body + snares) * attack);
    }
    one_shot("Snare", data, 60, 128)
}

fn make_clap() -> Instrument {
    let n = (SR * 0.30) as usize;
    let mut data = Vec::with_capacity(n);
    let mut r = 0xCAFE_1234u32;
    let mut hp_prev = 0.0f32;
    let mut lp = 0.0f32;
    for i in 0..n {
        let t = i as f32 / SR;
        let noise = rng(&mut r);
        let hp = noise - hp_prev * 0.86;
        hp_prev = noise;
        lp += (hp - lp) * 0.55;
        let mut env = 0.0f32;
        for start in [0.0f32, 0.011, 0.023, 0.041] {
            if t >= start {
                env += (-(t - start) * 95.0).exp();
            }
        }
        let tail = if t >= 0.041 {
            (-(t - 0.041) * 20.0).exp() * 0.35
        } else {
            0.0
        };
        data.push(lp * (env + tail));
    }
    one_shot("Clap", data, 58, 134)
}

fn make_rimshot() -> Instrument {
    let n = (SR * 0.075) as usize;
    let mut data = Vec::with_capacity(n);
    let mut r = 0xA5A5_5A5Au32;
    for i in 0..n {
        let t = i as f32 / SR;
        let noise = rng(&mut r);
        let body =
            ((TAU * 1720.0 * t).sin() * 0.55 + (TAU * 830.0 * t).sin() * 0.35) * (-t * 95.0).exp();
        let click = noise * (-t * 260.0).exp() * 0.55;
        data.push((body + click) * (t / 0.0005).min(1.0));
    }
    one_shot("Rimshot", data, 56, 142)
}

fn make_hat(open: bool) -> Instrument {
    let (name, dur, decay, volume) = if open {
        ("Open Hat", 0.26, 21.0, 50)
    } else {
        ("Closed Hat", 0.055, 78.0, 46)
    };
    let n = (SR * dur) as usize;
    let mut data = Vec::with_capacity(n);
    let mut r = if open { 0xCAFE_BABEu32 } else { 0x0BAD_F00Du32 };
    let mut p1 = 0.0f32;
    let mut p2 = 0.0f32;
    for i in 0..n {
        let t = i as f32 / SR;
        let noise = rng(&mut r);
        p1 = noise - p1 * 0.86;
        p2 = p1 - p2 * 0.62;
        let attack = (t / 0.0005).min(1.0);
        data.push(p2 * (-t * decay).exp() * attack);
    }
    one_shot(name, data, volume, 154)
}

fn make_cymbal(name: &str, dur: f32, decay: f32, metallic: f32, volume: u8, pan: u8) -> Instrument {
    let n = (SR * dur) as usize;
    let mut data = Vec::with_capacity(n);
    let mut r = 0xDEAD_BEEFu32;
    let mut hp_prev = 0.0f32;
    let partials = [1.0f32, 1.47, 2.09, 2.56, 3.31, 4.12, 5.27];
    for i in 0..n {
        let t = i as f32 / SR;
        let noise = rng(&mut r);
        let hp = noise - hp_prev * 0.9;
        hp_prev = noise;
        let attack = (t / 0.0008).min(1.0);
        let mut metal = 0.0f32;
        for (k, &ratio) in partials.iter().enumerate() {
            let f = 2630.0 * ratio;
            metal += (TAU * f * t + k as f32 * 0.7).sin() / (k as f32 + 1.0);
        }
        data.push((hp * 0.65 + metal * metallic * 0.18) * (-t * decay).exp() * attack);
    }
    one_shot(name, data, volume, pan)
}

fn make_tom(name: &str, f_start: f32, f_end: f32, volume: u8, pan: u8) -> Instrument {
    let n = (SR * 0.28) as usize;
    let mut data = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut r = 0x5151_ABABu32;
    for i in 0..n {
        let t = i as f32 / SR;
        let freq = f_end + (f_start - f_end) * (-t * 18.0).exp();
        phase += TAU * freq / SR;
        let attack = (t / 0.0008).min(1.0);
        let body = phase.sin() * (-t * 11.0).exp();
        let skin = rng(&mut r) * (-t * 140.0).exp() * 0.18;
        data.push((body + skin) * attack);
    }
    one_shot(name, data, volume, pan)
}

// ---- Bass / lead / pad / key synthesis ------------------------------------

fn make_sub_bass() -> Instrument {
    looped("Sub Bass", 64, 2.0, 60, 128, |p| {
        p.sin() * 0.72 + (2.0 * p).sin() * 0.20 + (3.0 * p).sin() * 0.08
    })
}

fn make_saw_bass() -> Instrument {
    looped("Saw Bass", 64, 2.0, 58, 128, |p| {
        saw(p, 8) * 0.72 + p.sin() * 0.32
    })
}

fn make_square_bass() -> Instrument {
    looped("Square Bass", 64, 2.0, 56, 128, |p| {
        square(p, 11) * 0.70 + p.sin() * 0.30
    })
}

fn make_acid_bass() -> Instrument {
    looped("Acid Bass", 64, 2.0, 56, 128, |p| {
        saw(p, 14) * 0.62 + (2.0 * p).sin() * 0.18 + (3.0 * p).sin() * 0.10
    })
}

fn make_pulse_lead() -> Instrument {
    let mut ins = looped("Pulse Lead", 64, 2.0, 50, 142, |p| {
        // 25% pulse: construct from the periodic phase directly.
        let cyc = (p / TAU).rem_euclid(1.0);
        let base = if cyc < 0.25 { 0.62 } else { -0.24 };
        base + (p.sin() + 0.5 * (2.0 * p).sin()) * 0.09
    });
    ins.samples[0].name = "Pulse Wave".into();
    ins
}

fn make_saw_lead() -> Instrument {
    let mut ins = looped("Saw Lead", 64, 2.0, 48, 116, |p| {
        saw(p, 10) * 0.72 + saw(2.0 * p, 6) * 0.18
    });
    ins.samples[0].name = "Saw Wave".into();
    ins
}

fn make_square_lead() -> Instrument {
    let mut ins = looped("Square Lead", 64, 2.0, 46, 138, |p| {
        square(p, 13) * 0.68 + (3.0 * p).sin() * 0.08
    });
    ins.samples[0].name = "Square Wave".into();
    ins
}

fn make_chip_lead() -> Instrument {
    let mut ins = looped("Chip Lead", 64, 2.0, 48, 122, |p| {
        triangle(p) * 0.58 + square(2.0 * p, 7) * 0.24
    });
    ins.samples[0].name = "Chip Wave".into();
    ins
}

fn make_warm_pad() -> Instrument {
    let ins = looped("Warm Pad", 128, 4.0, 48, 112, |p| {
        p.sin() * 0.48
            + (2.0 * p + 0.3).sin() * 0.24
            + (3.0 * p + 0.7).sin() * 0.15
            + (4.0 * p + 0.2).sin() * 0.09
            + (5.0 * p + 1.1).sin() * 0.05
            + (6.0 * p).sin() * 0.03
    });
    with_volume_env(
        ins,
        &[(0, 0), (5, 50), (16, 56), (48, 52), (63, 48)],
        2,
        620,
    )
}

fn make_string_pad() -> Instrument {
    let ins = looped("String Pad", 128, 4.0, 46, 146, |p| {
        let mut s = 0.0f32;
        for k in 1..=9 {
            let kf = k as f32;
            let off = if k % 2 == 0 { 0.35 } else { 0.0 };
            s += (kf * p + off).sin() / kf;
        }
        s * 0.66 + (2.0 * p).sin() * 0.10
    });
    with_volume_env(ins, &[(0, 0), (7, 44), (22, 54), (63, 48)], 2, 560)
}

fn make_organ() -> Instrument {
    let mut ins = looped("Organ", 128, 4.0, 50, 128, |p| {
        (p).sin() * 0.45
            + (2.0 * p).sin() * 0.30
            + (3.0 * p).sin() * 0.22
            + (4.0 * p).sin() * 0.14
            + (6.0 * p).sin() * 0.09
            + (8.0 * p).sin() * 0.05
    });
    ins.samples[0].name = "Organ Wave".into();
    ins
}

fn make_bell() -> Instrument {
    let n = (SR * 1.0) as usize;
    let mut data = Vec::with_capacity(n);
    let base = 261.63f32;
    let partials = [
        (1.0f32, 0.55f32, 2.8f32),
        (2.01, 0.24, 3.8),
        (2.76, 0.18, 4.9),
        (4.07, 0.12, 6.0),
        (5.42, 0.08, 7.5),
        (6.80, 0.05, 9.0),
    ];
    for i in 0..n {
        let t = i as f32 / SR;
        let attack = (t / 0.0015).min(1.0);
        let mut x = 0.0f32;
        for &(ratio, amp, decay) in &partials {
            x += (TAU * base * ratio * t).sin() * amp * (-t * decay).exp();
        }
        data.push(x * attack);
    }
    one_shot("Bell", data, 52, 120)
}

fn make_pluck() -> Instrument {
    let ins = looped("Pluck", 64, 2.0, 54, 136, |p| {
        saw(p, 8) * 0.45 + triangle(p) * 0.42 + p.sin() * 0.14
    });
    with_pluck_env(ins)
}

fn make_riser() -> Instrument {
    let n = (SR * 0.85) as usize;
    let mut data = Vec::with_capacity(n);
    let mut r = 0xDEAD_BEEFu32;
    let mut lp = 0.0f32;
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let noise = rng(&mut r);
        lp += (noise - lp) * (0.02 + 0.18 * t);
        phase += TAU * (160.0 + 920.0 * t * t) / SR;
        data.push((lp * 0.65 + phase.sin() * 0.25) * t * (1.0 - t * 0.12));
    }
    one_shot("Riser", data, 44, 128)
}

fn make_downlifter() -> Instrument {
    let n = (SR * 0.8) as usize;
    let mut data = Vec::with_capacity(n);
    let mut r = 0xBEEF_CAFEu32;
    let mut lp = 0.0f32;
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let noise = rng(&mut r);
        lp += (noise - lp) * (0.28 * (1.0 - t) + 0.02);
        phase += TAU * (900.0 * (1.0 - t).powi(2) + 110.0) / SR;
        let env = (1.0 - t).powf(1.4) * (t / 0.02).min(1.0);
        data.push((lp * 0.55 + phase.sin() * 0.30) * env);
    }
    one_shot("Downlifter", data, 44, 128)
}

fn make_impact() -> Instrument {
    let n = (SR * 0.65) as usize;
    let mut data = Vec::with_capacity(n);
    let mut r = 0x0F1E_2D3Cu32;
    let mut phase = 0.0f32;
    let mut hp_prev = 0.0f32;
    for i in 0..n {
        let t = i as f32 / SR;
        let freq = 38.0 + 85.0 * (-t * 9.0).exp();
        phase += TAU * freq / SR;
        let boom = phase.sin() * (-t * 5.5).exp();
        let noise = rng(&mut r);
        let hp = noise - hp_prev * 0.7;
        hp_prev = noise;
        let burst = hp * (-t * 28.0).exp() * 0.35;
        data.push((boom + burst) * (t / 0.001).min(1.0));
    }
    one_shot("Impact", data, 52, 128)
}

/// Build the full Starter Kit instrument list (28 instruments, slots 1..=28).
pub fn build_starter_instruments() -> Vec<Instrument> {
    let mut kit = Vec::with_capacity(STARTER_KIT_COUNT);
    // Drums (1-12)
    kit.push(make_kick(
        "Kick Tight",
        0.24,
        54.0,
        168.0,
        42.0,
        14.0,
        0.28,
        58,
    ));
    kit.push(make_kick(
        "Kick Deep",
        0.46,
        36.0,
        92.0,
        22.0,
        7.0,
        0.10,
        60,
    ));
    kit.push(make_snare());
    kit.push(make_clap());
    kit.push(make_rimshot());
    kit.push(make_hat(false));
    kit.push(make_hat(true));
    kit.push(make_cymbal("Ride", 0.62, 7.5, 1.0, 48, 146));
    kit.push(make_cymbal("Crash", 0.85, 4.6, 0.8, 48, 110));
    kit.push(make_tom("Tom Low", 120.0, 82.0, 54, 118));
    kit.push(make_tom("Tom Mid", 160.0, 110.0, 54, 128));
    kit.push(make_tom("Tom High", 205.0, 145.0, 54, 138));
    // Bass (13-16)
    kit.push(make_sub_bass());
    kit.push(make_saw_bass());
    kit.push(make_square_bass());
    kit.push(make_acid_bass());
    // Leads (17-20)
    kit.push(make_pulse_lead());
    kit.push(make_saw_lead());
    kit.push(make_square_lead());
    kit.push(make_chip_lead());
    // Pads / keys (21-25)
    kit.push(make_warm_pad());
    kit.push(make_string_pad());
    kit.push(make_organ());
    kit.push(make_bell());
    kit.push(make_pluck());
    // FX (26-28)
    kit.push(make_riser());
    kit.push(make_downlifter());
    kit.push(make_impact());
    kit
}

/// Build a loadable module pre-filled with the Starter Kit and an empty pattern.
pub fn build_starter_module() -> Module {
    let mut m = Module::new(4);
    m.name = "Starter Kit".into();
    m.tracker = format!("LoomTrak {}", env!("CARGO_PKG_VERSION"));
    for (i, ins) in build_starter_instruments().into_iter().enumerate() {
        if i < m.instruments.len() {
            m.instruments[i] = ins;
        }
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn starter_kit_is_complete_valid_and_deterministic() {
        let kit = build_starter_instruments();
        assert_eq!(kit.len(), 28);
        let mut names = Vec::new();
        for ins in &kit {
            assert!(!ins.name.is_empty());
            assert!(!names.contains(&ins.name), "duplicate name {}", ins.name);
            names.push(ins.name.clone());
            assert!(ins.has_samples(), "{} has no samples", ins.name);
            assert_eq!(ins.samples.len(), 1);
            assert_eq!(ins.sample_map, [0; 96]);
            let s = &ins.samples[0];
            assert!(!s.name.is_empty());
            assert!(!s.data.is_empty());
            assert!(s.data.len() <= MAX_SAMPLE_FRAMES);
            let mut peak = 0.0f32;
            let mut non_zero = 0usize;
            for &v in &s.data {
                assert!(v.is_finite(), "{} has non-finite sample data", ins.name);
                assert!(v.abs() <= 1.0 + 1e-5, "{} exceeds full scale", ins.name);
                peak = peak.max(v.abs());
                if v.abs() > 0.001 {
                    non_zero += 1;
                }
            }
            assert!(peak > 0.5, "{} is too quiet", ins.name);
            assert!(
                non_zero > s.data.len() / 10,
                "{} is mostly silent",
                ins.name
            );
            if s.loop_type != LoopType::None {
                assert!(s.has_valid_loop(), "{} has invalid loop", ins.name);
            }
            if ins.vol_env.enabled() {
                assert!(ins.vol_env.points.len() <= MAX_ENVELOPE_POINTS);
                assert!(ins.vol_env.sustain < ins.vol_env.points.len() as u8);
            }
        }
        // Spot-check categories exist.
        for expected in [
            "Kick Tight",
            "Snare",
            "Closed Hat",
            "Sub Bass",
            "Pulse Lead",
            "Warm Pad",
            "Riser",
        ] {
            assert!(names.iter().any(|n| n == expected), "missing {expected}");
        }
        // Deterministic generation.
        let again = build_starter_instruments();
        assert_eq!(kit[0].samples[0].data, again[0].samples[0].data);
        assert_eq!(kit[22].samples[0].data, again[22].samples[0].data);
    }

    #[test]
    fn starter_module_contains_kit_and_empty_pattern() {
        let m = build_starter_module();
        assert_eq!(m.name, "Starter Kit");
        assert_eq!(m.channels, 4);
        assert!(m.patterns[0].cells.iter().all(|c| c.is_empty()));
        for i in 0..build_starter_instruments().len() {
            assert!(m.instruments[i].has_samples());
        }
        assert!(m.instruments[28].is_empty());
    }
}
