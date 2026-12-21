//! Step-sequencer view of an acid line stored in an ordinary pattern channel.
//!
//! Pattern mapping (one row per step, the loop of `length` steps is tiled
//! over every row of the pattern):
//!
//! * note + instrument = a gated step (the pitch is `root + semitone + 12 * octave`)
//! * volume column `40` (volume 64) = ACCENT; empty = normal note
//! * a note whose predecessor has SLIDE carries tone portamento `3xx` (or a
//!   volume-column `Fx` when the effect column holds automation): the synth
//!   glides into it legato instead of retriggering
//! * a rest after a gated step is a note-off (`===`); further rests are empty
//! * `Oxx` / `Qxx` / `Nxx` / `Sxy` effects (filter automation) are kept when
//!   the grid is rewritten

use crate::model::*;

use super::ACCENT_VOLUME_COLUMN;

/// Longest supported loop.
pub const MAX_STEPS: usize = 32;
/// Tone-portamento speed written for slides (synth voices ignore it and use
/// their constant glide time; plain XM players get a quick glide).
pub const SLIDE_PARAM: u8 = 0x40;
/// Default root: C-2.
pub const DEFAULT_ROOT: u8 = 25;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AcidStep {
    /// false = rest.
    pub gate: bool,
    /// 0..=11 above the root.
    pub semitone: u8,
    /// -1, 0 or +1 octave.
    pub octave: i8,
    pub accent: bool,
    /// Glide from this step into the next one.
    pub slide: bool,
}

impl AcidStep {
    pub const fn note(semitone: u8, octave: i8, accent: bool, slide: bool) -> Self {
        AcidStep {
            gate: true,
            semitone,
            octave,
            accent,
            slide,
        }
    }

    pub const fn rest() -> Self {
        AcidStep {
            gate: false,
            semitone: 0,
            octave: 0,
            accent: false,
            slide: false,
        }
    }
}

/// Scales offered by RANDOMIZE.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AcidScale {
    MinorPentatonic,
    Minor,
    Phrygian,
    Dorian,
    Blues,
}

impl AcidScale {
    pub const ALL: [AcidScale; 5] = [
        AcidScale::MinorPentatonic,
        AcidScale::Minor,
        AcidScale::Phrygian,
        AcidScale::Dorian,
        AcidScale::Blues,
    ];

    pub fn label(self) -> &'static str {
        match self {
            AcidScale::MinorPentatonic => "MIN PENT",
            AcidScale::Minor => "MINOR",
            AcidScale::Phrygian => "PHRYGIAN",
            AcidScale::Dorian => "DORIAN",
            AcidScale::Blues => "BLUES",
        }
    }

    pub fn intervals(self) -> &'static [u8] {
        match self {
            AcidScale::MinorPentatonic => &[0, 3, 5, 7, 10],
            AcidScale::Minor => &[0, 2, 3, 5, 7, 8, 10],
            AcidScale::Phrygian => &[0, 1, 3, 5, 7, 8, 10],
            AcidScale::Dorian => &[0, 2, 3, 5, 7, 9, 10],
            AcidScale::Blues => &[0, 3, 5, 6, 7, 10],
        }
    }

    pub fn next(self) -> Self {
        let i = AcidScale::ALL.iter().position(|s| *s == self).unwrap_or(0);
        AcidScale::ALL[(i + 1) % AcidScale::ALL.len()]
    }
}

/// An editable acid loop.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AcidSeq {
    pub steps: [AcidStep; MAX_STEPS],
    /// Loop length in steps (1..=32).
    pub length: usize,
    /// XM note of semitone 0 / octave 0.
    pub root: u8,
}

impl Default for AcidSeq {
    fn default() -> Self {
        AcidSeq {
            steps: [AcidStep::default(); MAX_STEPS],
            length: 16,
            root: DEFAULT_ROOT,
        }
    }
}

/// Small deterministic RNG (xorshift64*), good enough for musical dice.
#[derive(Clone, Copy, Debug)]
pub struct Dice(u64);

impl Dice {
    pub fn new(seed: u64) -> Self {
        Dice(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        (x.wrapping_mul(0x2545_F491_4F6C_DD1D) >> 32) as u32
    }

    /// Uniform in [0, 1).
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn chance(&mut self, p: f32) -> bool {
        self.unit() < p
    }

    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u32() as usize) % n.max(1)
    }
}

/// Pick a root that keeps every note within the -1..+1 octave range of the
/// grid: the fallback (current) root if it fits, else the C that fits best.
fn infer_root(notes: &[u8], fallback: u8) -> u8 {
    let fits = |root: i32| {
        notes
            .iter()
            .all(|&n| (-12..=23).contains(&(n as i32 - root)))
    };
    if notes.is_empty() || fits(fallback as i32) {
        return fallback;
    }
    let mut sorted = notes.to_vec();
    sorted.sort_unstable();
    let mid = sorted[sorted.len() / 2] as i32;
    let mut best: Option<(i32, i32)> = None;
    for c in (1..=85).step_by(12) {
        if fits(c) {
            let dist = (mid - (c + 6)).abs();
            if best.map(|(_, d)| dist < d).unwrap_or(true) {
                best = Some((c, dist));
            }
        }
    }
    match best {
        Some((c, _)) => c as u8,
        None => (mid - (mid - 1) % 12).clamp(1, 85) as u8,
    }
}

fn is_slide_cell(cell: &Cell) -> bool {
    cell.effect == FX_TONE_PORTA
        || cell.effect == FX_TONE_PORTA_VOL_SLIDE
        || (cell.volume & 0xF0) == 0xF0
}

impl AcidSeq {
    /// Pitch of a step as an XM note (1..=96).
    pub fn step_note(&self, step: &AcidStep) -> u8 {
        (self.root as i32 + step.semitone as i32 + 12 * step.octave as i32).clamp(1, 96) as u8
    }

    /// Read the loop from rows `0..length` of a pattern channel. The root is
    /// the C at or below the middle note of the line (or `fallback_root`).
    pub fn read(
        pattern: &Pattern,
        channel: usize,
        channels: usize,
        length: usize,
        fallback_root: u8,
    ) -> AcidSeq {
        let length = length.clamp(1, MAX_STEPS);
        let rows = pattern.rows.max(1);
        let cell_at = |r: usize| pattern.get(r % rows, channel, channels);
        let notes: Vec<u8> = (0..length)
            .map(|r| cell_at(r).note)
            .filter(|n| (1..=96).contains(n))
            .collect();
        let root = infer_root(&notes, fallback_root);
        let mut seq = AcidSeq {
            steps: [AcidStep::default(); MAX_STEPS],
            length,
            root,
        };
        for k in 0..length {
            let cell = cell_at(k);
            if !(1..=96).contains(&cell.note) {
                continue;
            }
            let rel = cell.note as i32 - root as i32;
            let octave = rel.div_euclid(12).clamp(-1, 1);
            let semitone = (rel - 12 * octave).clamp(0, 11);
            let next = cell_at(k + 1);
            seq.steps[k] = AcidStep {
                gate: true,
                semitone: semitone as u8,
                octave: octave as i8,
                accent: cell.volume == ACCENT_VOLUME_COLUMN,
                // A slide marker on the next row: a gliding note, or (on
                // a rest) a tie that holds the gate through that row.
                slide: next.note != NOTE_OFF && is_slide_cell(&next),
            };
        }
        seq
    }

    /// Write the loop into every row of a pattern channel (tiled).
    pub fn write(&self, pattern: &mut Pattern, channel: usize, channels: usize, instrument: u8) {
        let len = self.length.clamp(1, MAX_STEPS);
        let rows = pattern.rows;
        for r in 0..rows {
            let step = self.steps[r % len];
            let prev = self.steps[(r + len - 1) % len];
            let prev2 = self.steps[(r + 2 * len - 2) % len];
            let old = pattern.get(r, channel, channels);
            // Keep synth automation and any other effect that is not a
            // slide marker.
            let keep_fx = !(old.effect == FX_TONE_PORTA || old.effect == FX_TONE_PORTA_VOL_SLIDE)
                && (old.effect != 0 || old.param != 0);
            let mut cell = Cell::default();
            if keep_fx {
                cell.effect = old.effect;
                cell.param = old.param;
            }
            if step.gate {
                cell.note = self.step_note(&step);
                cell.instrument = instrument;
                if step.accent {
                    cell.volume = ACCENT_VOLUME_COLUMN;
                }
                if prev.gate && prev.slide {
                    if keep_fx && !step.accent {
                        // Effect column busy: slide via volume-column Fx.
                        cell.volume = 0xF0;
                    } else {
                        // Accent + slide + automation cannot share one
                        // cell; the slide wins over the automation.
                        cell.effect = FX_TONE_PORTA;
                        cell.param = SLIDE_PARAM;
                    }
                }
            } else if prev.gate && prev.slide {
                // Slide into a rest = tie: no note, the gate stays open
                // through this row (slide marker, no pitch change).
                if keep_fx {
                    cell.volume = 0xF0;
                } else {
                    cell.effect = FX_TONE_PORTA;
                    cell.param = SLIDE_PARAM;
                }
            } else if prev.gate || (prev2.gate && prev2.slide && len > 1) {
                cell.note = NOTE_OFF;
            }
            pattern.set(r, channel, channels, cell);
        }
    }

    /// Shift the whole line by semitones (the root moves; steps keep shape).
    pub fn transpose(&mut self, delta: i32) {
        self.root = (self.root as i32 + delta).clamp(13, 72) as u8;
    }

    pub fn clear(&mut self) {
        self.steps = [AcidStep::default(); MAX_STEPS];
    }

    /// A fresh scale-aware line: mostly root/fifth/octave anchors, about a
    /// quarter accented, slides only between gated notes, the downbeat
    /// always played.
    pub fn randomize(&mut self, scale: AcidScale, seed: u64) {
        let mut dice = Dice::new(seed);
        let iv = scale.intervals();
        let len = self.length.clamp(1, MAX_STEPS);
        let density = 0.62 + dice.unit() * 0.25;
        for k in 0..MAX_STEPS {
            if k >= len {
                self.steps[k] = AcidStep::default();
                continue;
            }
            let downbeat = k % 4 == 0;
            let gate = k == 0 || dice.chance(if downbeat { 0.92 } else { density });
            if !gate {
                self.steps[k] = AcidStep::rest();
                continue;
            }
            let roll = dice.unit();
            let semitone = if roll < 0.38 {
                0
            } else if roll < 0.5 && iv.contains(&7) {
                7
            } else {
                iv[dice.below(iv.len())]
            };
            let o = dice.unit();
            let octave = if o < 0.2 {
                1
            } else if o < 0.28 {
                -1
            } else {
                0
            };
            self.steps[k] = AcidStep {
                gate: true,
                semitone,
                octave,
                accent: dice.chance(if downbeat { 0.4 } else { 0.2 }),
                slide: false,
            };
        }
        for k in 0..len {
            let next = self.steps[(k + 1) % len];
            if self.steps[k].gate && next.gate && dice.chance(0.24) {
                self.steps[k].slide = true;
            }
        }
    }

    /// The built-in demo line (classic squelch preset, C-2 root).
    pub fn demo() -> AcidSeq {
        let n = AcidStep::note;
        let r = AcidStep::rest();
        let line = [
            n(0, 0, true, false),
            n(0, 0, false, false),
            n(0, 1, false, true),
            n(0, 0, false, false),
            r,
            n(3, 0, true, false),
            n(0, 0, false, true),
            n(7, 0, false, false),
            n(0, 0, true, false),
            r,
            n(10, -1, false, true),
            n(0, 1, true, false),
            n(0, 0, false, false),
            n(7, 0, false, true),
            n(5, 0, false, false),
            n(3, 0, true, false),
        ];
        let mut seq = AcidSeq::default();
        seq.steps[..16].copy_from_slice(&line);
        seq.length = 16;
        seq.root = DEFAULT_ROOT;
        seq
    }
}

/// Write an `Oxx` cutoff sweep (every `every` rows, from `from` to `to`) into
/// a channel, on rows whose effect column is free.
pub fn write_cutoff_sweep(
    pattern: &mut Pattern,
    channel: usize,
    channels: usize,
    from: u8,
    to: u8,
    every: usize,
) {
    let rows = pattern.rows.max(1);
    let every = every.max(1);
    for r in (0..rows).step_by(every) {
        let t = r as f32 / (rows.saturating_sub(1)).max(1) as f32;
        let v = (from as f32 + (to as f32 - from as f32) * t).round() as u8;
        if let Some(cell) = pattern.get_mut(r, channel, channels) {
            if cell.effect == 0 && cell.param == 0 {
                cell.effect = FX_SYNTH_CUTOFF;
                cell.param = v;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_then_read_roundtrips_and_tiles_the_loop() {
        let mut seq = AcidSeq::demo();
        seq.length = 16;
        let mut pat = Pattern::new(64, 4);
        seq.write(&mut pat, 2, 4, 5);
        // Tiled: row 16 equals row 0.
        assert_eq!(pat.get(0, 2, 4), pat.get(16, 2, 4));
        assert_eq!(pat.get(0, 2, 4).instrument, 5);
        assert_eq!(pat.get(0, 2, 4).volume, ACCENT_VOLUME_COLUMN);
        // Step 2 slides into step 3: row 3 carries tone portamento.
        assert_eq!(pat.get(3, 2, 4).effect, FX_TONE_PORTA);
        // Step 4 is a rest after a gated step: note-off.
        assert_eq!(pat.get(4, 2, 4).note, NOTE_OFF);
        // Other channels untouched.
        assert!(pat.get(0, 1, 4).is_empty());
        let back = AcidSeq::read(&pat, 2, 4, 16, 1);
        assert_eq!(back.length, 16);
        for k in 0..16 {
            assert_eq!(back.step_note(&back.steps[k]), seq.step_note(&seq.steps[k]));
            assert_eq!(back.steps[k].gate, seq.steps[k].gate, "step {k}");
            assert_eq!(back.steps[k].accent, seq.steps[k].accent, "step {k}");
            assert_eq!(back.steps[k].slide, seq.steps[k].slide, "step {k}");
        }
    }

    #[test]
    fn rewriting_keeps_cutoff_automation_and_uses_volume_slide_when_needed() {
        let seq = AcidSeq::demo();
        let mut pat = Pattern::new(32, 1);
        write_cutoff_sweep(&mut pat, 0, 1, 0x20, 0xE0, 1);
        seq.write(&mut pat, 0, 1, 1);
        // Row 3 is accented? No: it takes 3xx unless automation is present;
        // with automation and no accent the slide moves to the volume column.
        assert_eq!(pat.get(3, 0, 1).volume, 0xF0);
        // Row 7 (G, slide-in from step 6, not accented) keeps its sweep value
        // and moves the slide to the volume column; row 3 keeps 3xx.
        let mut seq2 = seq;
        seq2.steps[1].semitone = 2;
        seq2.write(&mut pat, 0, 1, 1);
        let c7 = pat.get(7, 0, 1);
        assert_eq!(c7.effect, FX_SYNTH_CUTOFF);
        assert_eq!(c7.volume, 0xF0);
        assert_eq!(pat.get(1, 0, 1).note, seq2.step_note(&seq2.steps[1]));
        let back = AcidSeq::read(&pat, 0, 1, 16, 1);
        assert!(back.steps[6].slide);
        assert_eq!(
            pat.get(9, 0, 1).effect,
            FX_SYNTH_CUTOFF,
            "rest rows keep automation"
        );
    }

    #[test]
    fn randomize_is_musical_and_deterministic() {
        for scale in AcidScale::ALL {
            let mut a = AcidSeq::default();
            a.randomize(scale, 7);
            let mut b = AcidSeq::default();
            b.randomize(scale, 7);
            assert_eq!(a, b);
            let gated: Vec<_> = a.steps[..16].iter().filter(|s| s.gate).collect();
            assert!(a.steps[0].gate);
            assert!(gated.len() >= 6 && gated.len() <= 16);
            for s in &gated {
                assert!(scale.intervals().contains(&s.semitone));
            }
            assert!(a.steps[16..].iter().all(|s| !s.gate));
        }
        // Over many seeds accents and slides are present but not dominant.
        let (mut acc, mut sl, mut total) = (0, 0, 0);
        for seed in 0..200 {
            let mut s = AcidSeq::default();
            s.randomize(AcidScale::Minor, seed);
            for k in 0..16 {
                if s.steps[k].gate {
                    total += 1;
                    acc += s.steps[k].accent as usize;
                    sl += s.steps[k].slide as usize;
                    if s.steps[k].slide {
                        assert!(s.steps[(k + 1) % 16].gate, "slides land on notes");
                    }
                }
            }
        }
        let (acc, sl) = (acc as f32 / total as f32, sl as f32 / total as f32);
        assert!((0.15..0.4).contains(&acc), "accent density {acc}");
        assert!((0.1..0.35).contains(&sl), "slide density {sl}");
    }

    #[test]
    fn slide_into_a_rest_is_a_tie_then_a_release() {
        let mut seq = AcidSeq {
            length: 4,
            ..AcidSeq::default()
        };
        seq.steps[0] = AcidStep::note(0, 0, false, true);
        seq.steps[1] = AcidStep::rest();
        seq.steps[2] = AcidStep::rest();
        seq.steps[3] = AcidStep::note(7, 0, false, false);
        let mut pat = Pattern::new(8, 2);
        seq.write(&mut pat, 1, 2, 3);
        let tie = pat.get(1, 1, 2);
        assert_eq!(tie.note, 0);
        assert_eq!(tie.effect, FX_TONE_PORTA);
        assert_eq!(pat.get(2, 1, 2).note, NOTE_OFF);
        let back = AcidSeq::read(&pat, 1, 2, 4, seq.root);
        assert_eq!(back.steps[..4], seq.steps[..4]);
    }

    #[test]
    fn transpose_moves_the_root() {
        let mut s = AcidSeq::demo();
        let n0 = s.step_note(&s.steps[0]);
        s.transpose(3);
        assert_eq!(s.step_note(&s.steps[0]), n0 + 3);
    }
}
