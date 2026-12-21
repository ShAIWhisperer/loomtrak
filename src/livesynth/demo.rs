//! Built-in ACID-1 demo groove (`loomtrak acid-demo`).

use super::acid_seq::{write_cutoff_sweep, AcidScale, AcidSeq};
use super::{AcidPreset, SynthPatch};
use crate::demo::build_demo_song;
use crate::model::*;

/// Write `seq` into channel `ch` of `pattern` plus a cutoff sweep.
fn line(pattern: &mut Pattern, ch: usize, channels: usize, seq: &AcidSeq, sweep: (u8, u8)) {
    // Automation first: the line keeps it where the slide marker allows.
    write_cutoff_sweep(pattern, ch, channels, sweep.0, sweep.1, 2);
    seq.write(pattern, ch, channels, 1);
}

/// The ACID-1 demo groove.
///
/// `bare`: a single channel and pattern holding only the demo line with a
/// rising `Oxx` cutoff sweep (handy for listening to or analysing the
/// synth on its own). Otherwise a four-pattern groove with four-on-the-floor
/// kick, hats and claps from the built-in drum samples.
pub fn build_acid_demo(bare: bool) -> Module {
    let mut m = Module::new(if bare { 2 } else { 4 });
    let channels = m.channels;
    m.name = if bare { "ACID-1 Line" } else { "ACID-1 Groove" }.into();
    m.tracker = format!("LoomTrak {}", env!("CARGO_PKG_VERSION"));
    m.bpm = 128;
    m.speed = 6;
    m.set_linear(true);
    m.instruments[0] = Instrument {
        name: "ACID-1".into(),
        synth: Some(SynthPatch::Acid(AcidPreset::Classic.params())),
        ..Instrument::default()
    };
    let demo = AcidSeq::demo();
    if bare {
        m.orders = vec![0];
        m.patterns = vec![Pattern::new(64, channels)];
        line(&mut m.patterns[0], 0, channels, &demo, (0x18, 0xB0));
        return m;
    }

    // Borrow kick, snare and hats from the main demo song.
    let song = build_demo_song();
    for (slot, src) in [(1usize, 0usize), (2, 1), (3, 2), (4, 3)] {
        m.instruments[slot] = song.instruments[src].clone();
    }
    let (kick, snare, hat, open_hat) = (2u8, 3u8, 4u8, 5u8);

    let mut wild = AcidSeq {
        length: 16,
        root: demo.root,
        ..AcidSeq::default()
    };
    wild.randomize(AcidScale::MinorPentatonic, 0xAC1D);
    let mut up = demo;
    up.transpose(5);

    // (line, cutoff sweep, resonance automation)
    let parts: [(&AcidSeq, (u8, u8), Option<u8>); 4] = [
        (&demo, (0x10, 0x70), None),
        (&demo, (0x70, 0xD0), Some(0xE0)),
        (&up, (0x40, 0xA0), None),
        (&wild, (0xD0, 0x30), Some(0xF0)),
    ];
    m.patterns.clear();
    for (pi, (seq, sweep, reso)) in parts.iter().enumerate() {
        let mut p = Pattern::new(64, channels);
        line(&mut p, 0, channels, seq, *sweep);
        if let Some(q) = reso {
            if let Some(c) = p.get_mut(1, 0, channels) {
                if c.effect == 0 {
                    c.effect = FX_SYNTH_RESONANCE;
                    c.param = *q;
                }
            }
        }
        for r in 0..64 {
            let put = |p: &mut Pattern, ch: usize, ins: u8, note: u8, vol: u8| {
                p.set(
                    r,
                    ch,
                    channels,
                    Cell {
                        note,
                        instrument: ins,
                        volume: vol,
                        effect: 0,
                        param: 0,
                    },
                );
            };
            if r % 4 == 0 && !(pi == 2 && r >= 56) {
                put(&mut p, 1, kick, 49, 0x50);
            }
            if r % 8 == 4 && pi > 0 {
                put(&mut p, 2, snare, 49, 0x40);
            }
            match r % 4 {
                2 => put(
                    &mut p,
                    3,
                    if r % 16 == 14 { open_hat } else { hat },
                    49,
                    0x38,
                ),
                1 | 3 if pi == 1 || pi == 3 => put(&mut p, 3, hat, 49, 0x20),
                _ => {}
            }
        }
        m.patterns.push(p);
    }
    m.orders = vec![0, 1, 2, 1, 3, 1];
    m.restart_pos = 1;
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn acid_demo_builds_and_renders() {
        for bare in [true, false] {
            let m = build_acid_demo(bare);
            assert!(m.instruments[0].is_synth());
            let p = &m.patterns[0];
            assert!((0..p.rows).any(|r| p.get(r, 0, m.channels).note == 25));
            let out = crate::engine::render_module(&m, 22050, 2.0);
            let peak = out.iter().fold(0.0f32, |a, v| a.max(v.abs()));
            assert!(peak > 0.05 && peak <= 1.0, "peak {peak}");
        }
    }
}
