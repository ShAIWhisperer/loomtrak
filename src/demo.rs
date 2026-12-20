//! Built-in demo song ("Neon Circuit") used for the startup module and tests.
//! All samples are synthesized procedurally so the binary ships with zero
//! third-party audio or module assets.

use crate::model::*;

const SR: f32 = 8363.0; // FT2's middle-C playback rate; samples are authored at this rate.

fn rng(state: &mut u32) -> f32 {
    // xorshift32, deterministic noise in [-1, 1).
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x as i32 as f32) / (i32::MAX as f32)
}

fn env_ad(i: usize, n: usize, attack: f32, decay: f32) -> f32 {
    let t = i as f32 / SR;
    let a = if attack <= 0.0 {
        1.0
    } else {
        (t / attack).min(1.0)
    };
    let d = (-t * decay).exp();
    // Small fade at the tail to avoid clicks.
    let tail = ((n - i) as f32 / (SR * 0.004).max(1.0)).min(1.0);
    a * d * tail
}

fn make_kick() -> Sample {
    let n = (SR * 0.34) as usize;
    let mut data = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut r = 0x1234_5678u32;
    for i in 0..n {
        let t = i as f32 / SR;
        let freq = 44.0 + 150.0 * (-t * 32.0).exp();
        phase += std::f32::consts::TAU * freq / SR;
        let body = phase.sin() * (-t * 11.0).exp();
        let click = rng(&mut r) * (-t * 220.0).exp() * 0.35;
        let x = (body * 0.95 + click) * env_ad(i, n, 0.001, 0.0);
        data.push((x * 0.95).clamp(-1.0, 1.0));
    }
    Sample {
        name: "Kick".into(),
        data,
        volume: 64,
        panning: 128,
        bits: 16,
        ..Sample::default()
    }
}

fn make_snare() -> Sample {
    let n = (SR * 0.22) as usize;
    let mut data = Vec::with_capacity(n);
    let mut phase = 0.0f32;
    let mut r = 0x9E37_79B9u32;
    let mut prev_noise = 0.0f32;
    for i in 0..n {
        let t = i as f32 / SR;
        let noise = rng(&mut r);
        let hp = noise - prev_noise * 0.7;
        prev_noise = noise;
        phase += std::f32::consts::TAU * (170.0 + 70.0 * (-t * 35.0).exp()) / SR;
        let body = phase.sin() * (-t * 24.0).exp();
        let snares = hp * (-t * 19.0).exp();
        let x = (body * 0.5 + snares * 0.65) * env_ad(i, n, 0.0008, 0.0);
        data.push((x * 0.95).clamp(-1.0, 1.0));
    }
    Sample {
        name: "Snare".into(),
        data,
        volume: 60,
        panning: 128,
        bits: 16,
        ..Sample::default()
    }
}

fn make_hat(open: bool) -> Sample {
    let dur = if open { 0.20 } else { 0.055 };
    let n = (SR * dur) as usize;
    let mut data = Vec::with_capacity(n);
    let mut r = if open { 0xCAFE_BABEu32 } else { 0x0BAD_F00Du32 };
    let mut p1 = 0.0f32;
    let mut p2 = 0.0f32;
    for i in 0..n {
        let t = i as f32 / SR;
        let noise = rng(&mut r);
        p1 = noise - p1 * 0.85;
        p2 = p1 - p2 * 0.6;
        let decay = if open { 24.0 } else { 75.0 };
        let x = p2 * (-t * decay).exp() * 0.55;
        data.push(x.clamp(-1.0, 1.0));
    }
    Sample {
        name: if open {
            "Open Hat".into()
        } else {
            "Closed Hat".into()
        },
        data,
        volume: if open { 52 } else { 48 },
        panning: 152,
        bits: 16,
        ..Sample::default()
    }
}

fn bandlimited_saw(phase: f32, harmonics: usize) -> f32 {
    let mut s = 0.0f32;
    for k in 1..=harmonics {
        s += (phase * k as f32).sin() / k as f32;
    }
    s * 0.55
}

fn make_bass() -> Sample {
    // 64 frames = two full cycles at C-4 (8363 Hz / 32 frames = 261.3 Hz).
    let n = 64usize;
    let mut data = Vec::with_capacity(n);
    for i in 0..n {
        let p = std::f32::consts::TAU * 2.0 * i as f32 / n as f32;
        let saw = bandlimited_saw(p, 6);
        let sub = (p * 0.5).sin() * 0.35;
        let sq = if p.sin() >= 0.0 { 0.22 } else { -0.22 };
        let x = (saw * 0.62 + sub + sq) * 0.8;
        data.push(x.clamp(-1.0, 1.0));
    }
    Sample {
        name: "Bass Wave".into(),
        data,
        volume: 60,
        panning: 128,
        loop_start: 0,
        loop_length: n as u32,
        loop_type: LoopType::Forward,
        bits: 16,
        ..Sample::default()
    }
}

fn make_lead() -> Sample {
    // 25% pulse wave, two cycles in 64 frames.
    let n = 64usize;
    let mut data = Vec::with_capacity(n);
    for i in 0..n {
        let cyc = i % 32;
        let v = if cyc < 8 { 0.62 } else { -0.24 };
        // A touch of triangle-like slope softens the harshest aliasing.
        let p = std::f32::consts::TAU * 2.0 * i as f32 / n as f32;
        let tri = 0.5 * (p.sin() + 0.5 * (2.0 * p).sin()) * 0.18;
        data.push((v + tri).clamp(-1.0, 1.0));
    }
    Sample {
        name: "Lead Pulse".into(),
        data,
        volume: 56,
        panning: 150,
        finetune: 0,
        loop_start: 0,
        loop_length: n as u32,
        loop_type: LoopType::Forward,
        bits: 16,
        ..Sample::default()
    }
}

fn make_arp_wave() -> Sample {
    // Soft harmonic-rich pad wave: 4 cycles in 128 frames.
    let n = 128usize;
    let mut data = Vec::with_capacity(n);
    for i in 0..n {
        let p = std::f32::consts::TAU * 4.0 * i as f32 / n as f32;
        let x = (p.sin() * 0.55
            + (2.0 * p).sin() * 0.20
            + (3.0 * p).sin() * 0.12
            + (4.0 * p).sin() * 0.06)
            * 0.85;
        data.push(x.clamp(-1.0, 1.0));
    }
    Sample {
        name: "Pad Wave".into(),
        data,
        volume: 52,
        panning: 106,
        loop_start: 0,
        loop_length: n as u32,
        loop_type: LoopType::Forward,
        bits: 16,
        ..Sample::default()
    }
}

fn make_riser() -> Sample {
    let n = (SR * 0.8) as usize;
    let mut data = Vec::with_capacity(n);
    let mut r = 0xDEAD_BEEFu32;
    let mut lp = 0.0f32;
    let mut phase = 0.0f32;
    for i in 0..n {
        let t = i as f32 / n as f32;
        let noise = rng(&mut r);
        lp += (noise - lp) * (0.02 + 0.18 * t);
        phase += std::f32::consts::TAU * (180.0 + 900.0 * t * t) / SR;
        let x = (lp * 0.6 + phase.sin() * 0.25) * t * (1.0 - t * 0.15);
        data.push((x * 0.8).clamp(-1.0, 1.0));
    }
    Sample {
        name: "Riser".into(),
        data,
        volume: 44,
        panning: 128,
        bits: 16,
        ..Sample::default()
    }
}

fn make_chime() -> Sample {
    // Soft bell-like pluck with a few inharmonic partials, authored at C-4.
    let dur = 0.28f32;
    let n = (SR * dur) as usize;
    let mut data = Vec::with_capacity(n);
    let f = 261.63f32;
    for i in 0..n {
        let t = i as f32 / SR;
        let env = (-t * 11.0).exp() * (1.0 - t / dur).max(0.0);
        let p = std::f32::consts::TAU * f * t;
        let x = (p.sin() * 0.62
            + (p * 2.76).sin() * 0.24
            + (p * 5.40).sin() * 0.12
            + (p * 8.93).sin() * 0.05)
            * env;
        data.push((x * 0.8).clamp(-1.0, 1.0));
    }
    Sample {
        name: "Chime".into(),
        data,
        volume: 44,
        panning: 146,
        bits: 16,
        ..Sample::default()
    }
}

fn single_sample_instrument(name: &str, sample: Sample) -> Instrument {
    let mut ins = Instrument::default();
    ins.name = name.into();
    ins.samples.push(sample);
    ins
}

fn n(octave: u8, semi: u8) -> u8 {
    1 + octave * 12 + semi
}

fn v(volume: u8) -> u8 {
    0x10 + volume.min(64)
}

#[allow(clippy::too_many_arguments)]
fn put(
    pat: &mut Pattern,
    channels: usize,
    row: usize,
    ch: usize,
    note: u8,
    inst: u8,
    vol: u8,
    fx: u8,
    param: u8,
) {
    pat.set(
        row,
        ch,
        channels,
        Cell {
            note,
            instrument: inst,
            volume: vol,
            effect: fx,
            param,
        },
    );
}

/// Build the built-in eight-channel demo tune.
pub fn build_demo_song() -> Module {
    let channels = 8usize;
    let mut m = Module::new(channels);
    m.name = "Neon Circuit".into();
    m.tracker = format!("LoomTrak {}", env!("CARGO_PKG_VERSION"));
    m.bpm = 128;
    m.speed = 6;
    m.set_linear(true);
    m.orders = vec![0, 1, 2, 1, 3, 1];
    m.restart_pos = 0;

    // ---- Instruments (1..9) --------------------------------------------
    m.instruments[0] = single_sample_instrument("Kick", make_kick());
    m.instruments[1] = single_sample_instrument("Snare", make_snare());
    m.instruments[2] = single_sample_instrument("Closed Hat", make_hat(false));
    m.instruments[3] = single_sample_instrument("Open Hat", make_hat(true));
    m.instruments[4] = single_sample_instrument("Bass", make_bass());
    m.instruments[5] = single_sample_instrument("Lead", make_lead());
    let mut arp = single_sample_instrument("Pad Arp", make_arp_wave());
    arp.vol_env = Envelope {
        points: vec![(0, 64), (3, 56), (10, 46), (63, 46)],
        sustain: 2,
        loop_start: 0,
        loop_end: 3,
        flags: 0x01 | 0x02,
    };
    arp.fadeout = 640;
    m.instruments[6] = arp;
    m.instruments[7] = single_sample_instrument("Riser", make_riser());
    m.instruments[8] = single_sample_instrument("Chime", make_chime());
    for ins in m.instruments.iter_mut().take(9) {
        // All 96 notes default to the instrument's first sample.
        ins.sample_map = [0; 96];
    }

    // ---- Patterns -------------------------------------------------------
    // 0 = intro, 1 = main A, 2 = breakdown, 3 = finale.
    let mut patterns: Vec<Pattern> = Vec::new();
    for _ in 0..4 {
        patterns.push(Pattern::new(64, channels));
    }

    // Helper chord progression per 16-row block: (bass root, arp root, arp fx).
    // A minor, F major, C major, G major (in octaves 1/2 for bass, 3/4 for arp).
    let blocks: [(u8, u8, u8); 4] = [
        (n(1, 9), n(3, 9), 0x37), // Am: A-1, A-3, minor arp +3/+7
        (n(1, 5), n(3, 5), 0x47), // F:  F-1, F-3, major arp
        (n(2, 0), n(4, 0), 0x47), // C:  C-2, C-4
        (n(1, 7), n(3, 7), 0x47), // G:  G-1, G-3
    ];

    // Chord arpeggio channel (ch 4) for every pattern: 8th-note retriggers.
    for (pi, pat) in patterns.iter_mut().enumerate() {
        for bar in 0..4 {
            let (_, arp_root, arp_fx) = blocks[bar];
            let base = bar * 16;
            let step = if pi == 2 { 4 } else { 2 };
            let mut r = 0usize;
            while r < 16 {
                let vol = if pi == 0 { v(30) } else { v(24) };
                put(
                    pat,
                    channels,
                    base + r,
                    4,
                    arp_root,
                    7,
                    vol,
                    FX_ARPEGGIO,
                    arp_fx,
                );
                r += step;
            }
        }
    }

    // Chime (ch 7): soft bell counter-pluck that keeps the eighth lane active
    // in every pattern, including the intro.
    for (pi, pat) in patterns.iter_mut().enumerate() {
        for bar in 0..4 {
            let (_, arp_root, arp_fx) = blocks[bar];
            let base = bar * 16;
            let third = if arp_fx == 0x37 { 3 } else { 4 };
            let root = arp_root + 12;
            match pi {
                0 => {
                    put(pat, channels, base, 7, root + 12, 9, v(20), 0, 0);
                    put(pat, channels, base + 8, 7, root + 7, 9, v(18), 0, 0);
                }
                2 => {
                    put(pat, channels, base + 4, 7, root + 12, 9, v(18), 0, 0);
                    put(
                        pat,
                        channels,
                        base + 12,
                        7,
                        root + 12 + third,
                        9,
                        v(20),
                        0,
                        0,
                    );
                }
                _ => {
                    put(pat, channels, base, 7, root + 12, 9, v(22), 0, 0);
                    put(pat, channels, base + 4, 7, root + 7, 9, v(20), 0, 0);
                    put(
                        pat,
                        channels,
                        base + 8,
                        7,
                        root + 12 + third,
                        9,
                        v(22),
                        0,
                        0,
                    );
                    put(pat, channels, base + 12, 7, root + 7, 9, v(20), 0, 0);
                }
            }
        }
    }

    // Hats (ch 2): 8th notes, open hat on the off-beat every other bar.
    for (pi, pat) in patterns.iter_mut().enumerate() {
        for row in 0..64 {
            let pos = row % 16;
            if pi == 2 {
                if row % 4 == 2 {
                    put(pat, channels, row, 2, n(4, 11), 3, v(18), 0, 0); // open hat
                } else if row % 8 == 0 {
                    put(pat, channels, row, 2, n(4, 11), 3, v(12), 0, 0);
                }
            } else if row % 2 == 0 {
                let open = pi == 3 && (pos == 6 || pos == 14);
                let inst = if open { 4 } else { 3 };
                let vol = if open {
                    18
                } else if pos % 4 == 0 {
                    14
                } else {
                    9
                };
                let fx = if row == 0 { FX_SET_SPEED } else { 0 };
                let param = match pi {
                    0 | 1 => 128,
                    2 => 140,
                    _ => 150,
                };
                put(
                    pat,
                    channels,
                    row,
                    2,
                    n(4, 11),
                    inst,
                    v(vol),
                    fx,
                    if row == 0 { param } else { 0 },
                );
            }
        }
    }

    // Kick (ch 0) and snare (ch 1).
    for (pi, pat) in patterns.iter_mut().enumerate() {
        for row in 0..64 {
            let pos = row % 16;
            match pi {
                0 => {
                    // Intro: drums enter in the second quarter so all eight
                    // lanes have visible events on the startup pattern.
                    if row >= 16 {
                        if pos % 4 == 0 {
                            put(pat, channels, row, 0, n(4, 0), 1, v(46), 0, 0);
                        }
                        if pos == 4 || pos == 12 {
                            put(pat, channels, row, 1, n(4, 0), 2, v(38), 0, 0);
                        }
                    }
                }
                1 | 3 => {
                    if pos % 4 == 0 {
                        put(pat, channels, row, 0, n(4, 0), 1, v(46), 0, 0);
                    }
                    if pi == 3 && (pos == 10) {
                        put(pat, channels, row, 0, n(4, 0), 1, v(34), 0, 0);
                    }
                    if pos == 4 || pos == 12 {
                        put(pat, channels, row, 1, n(4, 0), 2, v(40), 0, 0);
                    }
                    // Snare fill at the end of the finale.
                    if pi == 3 && row >= 60 {
                        put(
                            pat,
                            channels,
                            row,
                            1,
                            n(4, 0),
                            2,
                            v(26 + (row as u8 - 60) * 4),
                            0,
                            0,
                        );
                    }
                }
                _ => {
                    // Breakdown: sparse kick, rolling snare at the end.
                    if row == 0 || row == 16 || row == 24 || (row >= 32 && pos % 8 == 0) {
                        put(pat, channels, row, 0, n(4, 0), 1, v(42), 0, 0);
                    }
                    if row == 8 || row == 24 || row == 40 || row == 56 {
                        put(pat, channels, row, 1, n(4, 0), 2, v(38), 0, 0);
                    }
                    if row >= 60 {
                        put(
                            pat,
                            channels,
                            row,
                            1,
                            n(4, 0),
                            2,
                            v(22 + (row as u8 - 60) * 6),
                            0,
                            0,
                        );
                    }
                }
            }
        }
    }

    // Bass (ch 3).
    for (pi, pat) in patterns.iter_mut().enumerate() {
        for bar in 0..4 {
            let (root, _, _) = blocks[bar];
            let base = bar * 16;
            match pi {
                0 => {
                    // Long pulsing notes with a volume swell.
                    put(pat, channels, base, 3, root, 5, v(40), 0, 0);
                    put(
                        pat,
                        channels,
                        base + 6,
                        3,
                        root,
                        5,
                        v(34),
                        FX_VOLUME_SLIDE,
                        0x01,
                    );
                    put(
                        pat,
                        channels,
                        base + 12,
                        3,
                        root + 12,
                        5,
                        v(36),
                        FX_VOLUME_SLIDE,
                        0x02,
                    );
                }
                1 | 3 => {
                    let rhythm: [(usize, u8, u8, u8); 8] = [
                        (0, 0, 40, 0),
                        (2, 0, 34, 0),
                        (3, 12, 38, 0),
                        (4, 0, 36, FX_VOLUME_SLIDE),
                        (6, 0, 38, 0),
                        (8, 0, 36, 0),
                        (10, 7, 40, 0),
                        (12, 0, 40, 0),
                    ];
                    for &(off, semi, vol, fx) in &rhythm {
                        let note = if semi == 7 {
                            root + 7
                        } else if semi == 12 {
                            root + 12
                        } else {
                            root
                        };
                        let param = if fx == FX_VOLUME_SLIDE { 0x01 } else { 0 };
                        put(pat, channels, base + off, 3, note, 5, v(vol), fx, param);
                    }
                    put(pat, channels, base + 14, 3, root + 12, 5, v(34), 0, 0);
                }
                _ => {
                    put(pat, channels, base, 3, root, 5, v(42), 0, 0);
                    put(pat, channels, base + 8, 3, root + 7, 5, v(34), 0, 0);
                    put(pat, channels, base + 12, 3, root + 12, 5, v(34), 0, 0);
                }
            }
        }
    }

    // Lead (ch 5). Each phrase is (row offset, note, volume, fx, param).
    let lead_a: [(usize, u8, u8, u8, u8); 12] = [
        (0, n(5, 4), 32, FX_VIBRATO, 0x46), // E-5
        (4, n(5, 2), 28, 0, 0),             // D-5
        (6, n(5, 0), 28, 0, 0),             // C-5
        (8, n(4, 9), 30, 0, 0),             // A-4
        (10, n(5, 0), 28, 0, 0),            // C-5
        (12, n(5, 4), 30, FX_VOLUME_SLIDE, 0x01),
        (14, n(5, 2), 28, 0, 0),             // D-5
        (16, n(5, 0), 30, FX_VIBRATO, 0x47), // C-5
        (20, n(4, 9), 28, 0, 0),             // A-4
        (22, n(5, 0), 28, 0, 0),
        (24, n(5, 5), 32, FX_VIBRATO, 0x46), // F-5
        (28, n(5, 4), 28, 0, 0),             // E-5
    ];
    let lead_b: [(usize, u8, u8, u8, u8); 12] = [
        (32, n(5, 7), 32, FX_VIBRATO, 0x46), // G-5
        (36, n(5, 4), 28, 0, 0),             // E-5
        (38, n(5, 7), 30, 0, 0),             // G-5
        (40, n(6, 0), 32, FX_VIBRATO, 0x47), // C-6
        (44, n(5, 11), 28, 0, 0),            // B-5
        (46, n(5, 7), 28, 0, 0),             // G-5
        (48, n(5, 2), 30, 0, 0),             // D-5
        (52, n(5, 7), 32, FX_VIBRATO, 0x46), // G-5
        (54, n(5, 11), 30, 0, 0),            // B-5
        (56, n(5, 9), 30, 0, 0),             // A-5
        (58, n(5, 7), 28, 0, 0),             // G-5
        (60, n(5, 2), 28, FX_VOLUME_SLIDE, 0x01),
    ];
    for (pi, pat) in patterns.iter_mut().enumerate() {
        match pi {
            0 => {
                // Sparse intro melody with tone portamento swells.
                put(pat, channels, 0, 5, n(5, 4), 6, v(28), FX_VIBRATO, 0x46);
                put(pat, channels, 8, 5, n(5, 2), 6, v(26), FX_TONE_PORTA, 0x18);
                put(pat, channels, 12, 5, n(5, 4), 6, v(28), 0, 0);
                put(pat, channels, 16, 5, n(5, 0), 6, v(28), FX_VIBRATO, 0x46);
                put(pat, channels, 24, 5, n(4, 9), 6, v(26), FX_TONE_PORTA, 0x10);
                put(pat, channels, 32, 5, n(5, 4), 6, v(28), FX_VIBRATO, 0x46);
                put(pat, channels, 40, 5, n(5, 7), 6, v(28), FX_TONE_PORTA, 0x20);
                put(pat, channels, 48, 5, n(5, 2), 6, v(28), FX_VIBRATO, 0x46);
                put(pat, channels, 56, 5, n(5, 7), 6, v(28), FX_TONE_PORTA, 0x20);
            }
            1 | 3 => {
                for &(off, note, vol, fx, param) in &lead_a {
                    put(pat, channels, off, 5, note, 6, v(vol), fx, param);
                }
                for &(off, note, vol, fx, param) in &lead_b {
                    let vv = if pi == 3 { (vol + 4).min(46) } else { vol };
                    put(pat, channels, off, 5, note, 6, v(vv), fx, param);
                }
            }
            _ => {
                // Breakdown: gentle answer phrase plus a riser.
                put(pat, channels, 0, 5, n(5, 4), 6, v(26), FX_VIBRATO, 0x46);
                put(pat, channels, 8, 5, n(5, 7), 6, v(26), 0, 0);
                put(pat, channels, 16, 5, n(5, 4), 6, v(26), 0, 0);
                put(pat, channels, 24, 5, n(5, 0), 6, v(26), 0, 0);
                put(pat, channels, 32, 5, n(5, 2), 6, v(28), FX_VIBRATO, 0x46);
                put(pat, channels, 40, 5, n(5, 7), 6, v(28), 0, 0);
                put(pat, channels, 48, 5, n(4, 9), 6, v(26), 0, 0);
                put(pat, channels, 52, 5, n(5, 0), 6, v(28), 0, 0);
                put(pat, channels, 56, 5, n(5, 4), 6, v(28), FX_VIBRATO, 0x46);
            }
        }
        // Riser: lay it down in the intro (inside the startup viewport), break
        // and finale so the seventh lane is clearly part of the demo too.
        if pi == 0 {
            put(pat, channels, 32, 6, n(4, 0), 8, v(30), 0, 0);
        } else if pi == 2 || pi == 3 {
            put(pat, channels, 48, 6, n(4, 0), 8, v(34), 0, 0);
        }
    }

    m.patterns = patterns;
    m.sanitize();
    m.modified = false;
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_is_valid() {
        let m = build_demo_song();
        assert_eq!(m.channels, 8);
        assert_eq!(m.patterns.len(), 4);
        assert!(m.instruments[0].has_samples());
        assert!(m.instruments[4].samples[0].has_valid_loop());
        assert!(m.instruments[8].has_samples(), "eighth lane needs Chime");
        // All eight lanes should visibly carry notes in the startup viewport.
        let startup_rows = 35.min(m.patterns[0].rows);
        for ch in 0..8 {
            assert!(
                (0..startup_rows).any(|row| m.patterns[0].get(row, ch, 8).note != 0),
                "channel {} has no notes in startup pattern view",
                ch + 1
            );
        }
        let mut notes = 0;
        for p in &m.patterns {
            for c in &p.cells {
                if c.note != 0 {
                    notes += 1;
                }
            }
        }
        assert!(
            notes > 100,
            "demo should contain plenty of events, got {notes}"
        );
    }
}
