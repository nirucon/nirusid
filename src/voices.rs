//! What the chip view shows, decoded from the SID registers.
//!
//! libsidplayfp gives the last value written to each of the 32 registers of
//! a chip (`getSidStatus`), not the analogue output of each voice. NIRUSID
//! decodes the voices from those registers: note and frequency, waveform,
//! pulse width, ADSR, gate, ring/sync/test and the filter routing. The
//! envelope level is not readable either (ENV3 is a read register), so a
//! small ADSR model follows the gate bit with the documented SID rates, and
//! the per-voice oscilloscopes draw the selected waveform at that level.

pub const PAL_CLOCK: f64 = 985_248.0;
pub const NTSC_CLOCK: f64 = 1_022_727.0;

/// Attack times in ms for rates 0..15 (MOS 6581 data sheet); decay and
/// release take three times as long.
pub const ATTACK_MS: [f32; 16] = [
    2.0, 8.0, 16.0, 24.0, 38.0, 56.0, 68.0, 80.0, 100.0, 250.0, 500.0, 800.0, 1000.0, 3000.0,
    5000.0, 8000.0,
];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Voice {
    pub freq: u16,
    pub pulse: u16,
    pub control: u8,
    pub attack: u8,
    pub decay: u8,
    pub sustain: u8,
    pub release: u8,
    pub filtered: bool,
}

impl Voice {
    pub fn from_regs(r: &[u8; 32], v: usize) -> Voice {
        let b = v * 7;
        Voice {
            freq: r[b] as u16 | (r[b + 1] as u16) << 8,
            pulse: r[b + 2] as u16 | ((r[b + 3] & 0x0f) as u16) << 8,
            control: r[b + 4],
            attack: r[b + 5] >> 4,
            decay: r[b + 5] & 0x0f,
            sustain: r[b + 6] >> 4,
            release: r[b + 6] & 0x0f,
            filtered: r[0x17] & (1 << v) != 0,
        }
    }
    pub fn gate(&self) -> bool {
        self.control & 1 != 0
    }
    pub fn sync(&self) -> bool {
        self.control & 2 != 0
    }
    pub fn ring(&self) -> bool {
        self.control & 4 != 0
    }
    pub fn test(&self) -> bool {
        self.control & 8 != 0
    }
    pub fn triangle(&self) -> bool {
        self.control & 0x10 != 0
    }
    pub fn saw(&self) -> bool {
        self.control & 0x20 != 0
    }
    pub fn pulse_on(&self) -> bool {
        self.control & 0x40 != 0
    }
    pub fn noise(&self) -> bool {
        self.control & 0x80 != 0
    }
    /// "TRI", "SAW+PUL", "NOI" or "---".
    pub fn wave_name(&self) -> String {
        let mut parts = Vec::new();
        if self.triangle() {
            parts.push("TRI");
        }
        if self.saw() {
            parts.push("SAW");
        }
        if self.pulse_on() {
            parts.push("PUL");
        }
        if self.noise() {
            parts.push("NOI");
        }
        if parts.is_empty() {
            "---".into()
        } else {
            parts.join("+")
        }
    }
    pub fn hz(&self, clock: f64) -> f64 {
        self.freq as f64 * clock / 16_777_216.0
    }
    /// Pulse width in percent of the period.
    pub fn pulse_percent(&self) -> f32 {
        self.pulse as f32 / 40.95
    }
    /// The nearest MIDI note, or None for silence and inaudible pitches.
    pub fn midi(&self, clock: f64) -> Option<i32> {
        midi_of(self.hz(clock))
    }
}

pub fn midi_of(hz: f64) -> Option<i32> {
    if !(16.0..=20_000.0).contains(&hz) {
        return None;
    }
    Some((69.0 + 12.0 * (hz / 440.0).log2()).round() as i32)
}

/// "C-4", "F#5" the way C64 trackers write notes.
pub fn note_name(midi: i32) -> String {
    const N: [&str; 12] = [
        "C-", "C#", "D-", "D#", "E-", "F-", "F#", "G-", "G#", "A-", "A#", "B-",
    ];
    format!(
        "{}{}",
        N[midi.rem_euclid(12) as usize],
        midi.div_euclid(12) - 1
    )
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Filter {
    /// 11-bit cutoff.
    pub cutoff: u16,
    pub resonance: u8,
    /// Voices 1..3 and the external input routed through the filter.
    pub route: [bool; 4],
    pub low: bool,
    pub band: bool,
    pub high: bool,
    /// Voice 3 disconnected from the output.
    pub voice3_off: bool,
    pub volume: u8,
}

impl Filter {
    pub fn from_regs(r: &[u8; 32]) -> Filter {
        Filter {
            cutoff: (r[0x15] & 7) as u16 | (r[0x16] as u16) << 3,
            resonance: r[0x17] >> 4,
            route: [
                r[0x17] & 1 != 0,
                r[0x17] & 2 != 0,
                r[0x17] & 4 != 0,
                r[0x17] & 8 != 0,
            ],
            low: r[0x18] & 0x10 != 0,
            band: r[0x18] & 0x20 != 0,
            high: r[0x18] & 0x40 != 0,
            voice3_off: r[0x18] & 0x80 != 0,
            volume: r[0x18] & 0x0f,
        }
    }
    /// "LP+HP" or "off".
    pub fn mode(&self) -> String {
        let mut m = Vec::new();
        if self.low {
            m.push("LP");
        }
        if self.band {
            m.push("BP");
        }
        if self.high {
            m.push("HP");
        }
        if m.is_empty() {
            "off".into()
        } else {
            m.join("+")
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Stage {
    #[default]
    Idle,
    Attack,
    Decay,
    Release,
}

/// A small model of one voice's envelope, stepped with the register state.
#[derive(Clone, Copy, Debug, Default)]
pub struct Envelope {
    pub level: f32,
    pub stage: Stage,
    gate: bool,
}

impl Envelope {
    /// Advance by `dt_ms` with the voice's current registers.
    pub fn step(&mut self, v: &Voice, dt_ms: f32) {
        let gate = v.gate();
        if gate && !self.gate {
            self.stage = Stage::Attack;
        } else if !gate && self.gate {
            self.stage = Stage::Release;
        }
        self.gate = gate;
        let sustain = v.sustain as f32 / 15.0;
        match self.stage {
            Stage::Idle => self.level = 0.0,
            Stage::Attack => {
                self.level += dt_ms / ATTACK_MS[v.attack as usize];
                if self.level >= 1.0 {
                    self.level = 1.0;
                    self.stage = Stage::Decay;
                }
            }
            Stage::Decay => {
                let d = dt_ms / (3.0 * ATTACK_MS[v.decay as usize]);
                self.level = (self.level - d).max(sustain);
            }
            Stage::Release => {
                let d = dt_ms / (3.0 * ATTACK_MS[v.release as usize]);
                self.level = (self.level - d).max(0.0);
                if self.level == 0.0 {
                    self.stage = Stage::Idle;
                }
            }
        }
        if v.test() {
            // The test bit holds the oscillator; the voice is silent.
            self.level = self.level.min(0.05);
        }
    }
}

/// One sample of the voice's waveform at `phase` (0..1), -1..1, for the
/// oscilloscopes. Combined waveforms are approximated by AND-ing the
/// shapes; `noise` is a pseudo-random value supplied by the caller.
pub fn wave_sample(v: &Voice, phase: f32, noise: f32) -> f32 {
    let p = phase.fract();
    let tri = if p < 0.5 {
        4.0 * p - 1.0
    } else {
        3.0 - 4.0 * p
    };
    let saw = 2.0 * p - 1.0;
    let pw = (v.pulse as f32 / 4095.0).clamp(0.02, 0.98);
    let pul = if p < pw { 1.0 } else { -1.0 };
    let shapes: Vec<f32> = [
        (v.triangle(), tri),
        (v.saw(), saw),
        (v.pulse_on(), pul),
        (v.noise(), noise),
    ]
    .iter()
    .filter(|(on, _)| *on)
    .map(|(_, s)| *s)
    .collect();
    match shapes.len() {
        0 => 0.0,
        1 => shapes[0],
        // Combined waveforms come out quieter and choppier than either.
        _ => shapes.iter().copied().fold(1.0f32, f32::min) * 0.6,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn regs() -> [u8; 32] {
        let mut r = [0u8; 32];
        // Voice 1: A-4 on PAL is $1D45 (440 Hz), pulse 50 %, gate.
        r[0] = 0x45;
        r[1] = 0x1d;
        r[2] = 0x00;
        r[3] = 0x08;
        r[4] = 0x41;
        r[5] = 0x09;
        r[6] = 0xf0;
        // Voice 2: triangle + saw, no gate.
        r[11] = 0x30;
        // Filter: cutoff $7FF, resonance F, voice 1 and 3 filtered, LP+BP,
        // voice 3 off, volume 15.
        r[0x15] = 0x07;
        r[0x16] = 0xff;
        r[0x17] = 0xf5;
        r[0x18] = 0xbf;
        r
    }

    #[test]
    fn decodes_voices_notes_and_the_filter() {
        let r = regs();
        let v = Voice::from_regs(&r, 0);
        assert_eq!(v.freq, 0x1d45);
        assert!(v.gate() && v.pulse_on() && !v.triangle());
        assert_eq!(v.wave_name(), "PUL");
        assert!((v.pulse_percent() - 50.0).abs() < 0.1);
        assert_eq!((v.attack, v.decay, v.sustain, v.release), (0, 9, 15, 0));
        assert!((v.hz(PAL_CLOCK) - 440.0).abs() < 0.5);
        assert_eq!(note_name(v.midi(PAL_CLOCK).unwrap()), "A-4");
        assert!(v.filtered);
        let v2 = Voice::from_regs(&r, 1);
        assert_eq!(v2.wave_name(), "TRI+SAW");
        assert!(!v2.gate() && !v2.filtered);
        assert_eq!(v2.midi(PAL_CLOCK), None);
        assert_eq!(Voice::from_regs(&[0; 32], 2).wave_name(), "---");
        let f = Filter::from_regs(&r);
        assert_eq!(f.cutoff, 0x7ff);
        assert_eq!(f.resonance, 15);
        assert_eq!(f.route, [true, false, true, false]);
        assert_eq!(f.mode(), "LP+BP");
        assert!(f.voice3_off);
        assert_eq!(f.volume, 15);
        assert_eq!(note_name(60), "C-4");
        assert_eq!(note_name(61), "C#4");
        assert_eq!(note_name(23), "B-0");
    }

    #[test]
    fn the_envelope_follows_the_gate() {
        let mut r = regs();
        let v = Voice::from_regs(&r, 0);
        let mut e = Envelope::default();
        e.step(&v, 10.0);
        // Attack 0 is 2 ms: full after one step, then decay toward
        // sustain 15 (stays at the top).
        assert_eq!(e.level, 1.0);
        e.step(&v, 10.0);
        assert_eq!(e.stage, Stage::Decay);
        assert_eq!(e.level, 1.0);
        // Gate off with release 0 (6 ms): silent within a step.
        r[4] = 0x40;
        let off = Voice::from_regs(&r, 0);
        e.step(&off, 10.0);
        assert_eq!(e.level, 0.0);
        assert_eq!(e.stage, Stage::Idle);
        // A slow attack (rate 8, 100 ms) climbs gradually.
        r[4] = 0x41;
        r[5] = 0x80;
        let slow = Voice::from_regs(&r, 0);
        e.step(&slow, 10.0);
        assert!((e.level - 0.1).abs() < 0.01, "{}", e.level);
    }

    #[test]
    fn waveforms_for_the_scopes() {
        let r = regs();
        let pulse = Voice::from_regs(&r, 0);
        assert_eq!(wave_sample(&pulse, 0.25, 0.0), 1.0);
        assert_eq!(wave_sample(&pulse, 0.75, 0.0), -1.0);
        let mut t = Voice {
            control: 0x10,
            ..Default::default()
        };
        assert_eq!(wave_sample(&t, 0.25, 0.0), 0.0);
        assert_eq!(wave_sample(&t, 0.5, 0.0), 1.0);
        t.control = 0x80;
        assert_eq!(wave_sample(&t, 0.3, 0.42), 0.42);
        assert_eq!(wave_sample(&Voice::default(), 0.3, 0.5), 0.0);
    }
}
