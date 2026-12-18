//! The menu's sounds: a small synth in software. Pure logic, no game calls.
use std::f32::consts::{PI, TAU};

/// Sample rate, Hz.
pub const RATE: u32 = 48_000;
/// Off, Soft (default), Full.
#[allow(dead_code)]
pub const LEVELS: [f32; 3] = [0.0, 0.55, 1.0];
/// Attack time, seconds.
pub const ATTACK: f32 = 0.003;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wave {
    Sine,
    Triangle,
    Square,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Note {
    pub wave: Wave,
    pub f0: f32,
    pub f1: f32,
    pub ms: u16,
    pub vol: f32,
    pub at: u16,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cue {
    Hover,
    Click,
    On,
    Off,
    Drawer,
    Shut,
    Pick,
    Snap,
    Drop,
    Tick,
    Type,
    Undo,
    Open,
    Close,
    Deny,
}

// The table from design/clickgui.js, in its units: an oscillator gliding f0 -> f1 (Hz) over ms, volume, delay at (ms).
const fn note(wave: Wave, f0: f32, f1: f32, ms: u16, vol: f32, at: u16) -> Note {
    Note { wave, f0, f1, ms, vol, at }
}
const HOVER: &[Note] = &[note(Wave::Triangle, 1500., 1200., 18, 0.022, 0)];
const CLICK: &[Note] = &[note(Wave::Triangle, 500., 420., 35, 0.05, 0)];
const ON: &[Note] = &[
    note(Wave::Sine, 440., 440., 85, 0.075, 0),
    note(Wave::Triangle, 880., 880., 45, 0.014, 0),
    note(Wave::Sine, 660., 660., 95, 0.06, 48),
    note(Wave::Triangle, 1320., 1320., 40, 0.01, 48),
];
const OFF: &[Note] = &[
    note(Wave::Sine, 440., 295., 90, 0.05, 0),
    note(Wave::Triangle, 443., 297., 90, 0.014, 0),
];
const DRAWER: &[Note] = &[note(Wave::Triangle, 300., 420., 55, 0.035, 0)];
const SHUT: &[Note] = &[note(Wave::Triangle, 420., 300., 55, 0.03, 0)];
const PICK: &[Note] = &[note(Wave::Sine, 190., 150., 40, 0.09, 0)];
const SNAP: &[Note] = &[note(Wave::Triangle, 950., 880., 14, 0.028, 0)];
const DROP: &[Note] = &[
    note(Wave::Sine, 230., 130., 75, 0.1, 0),
    note(Wave::Triangle, 900., 700., 12, 0.02, 0),
];
const TICK: &[Note] = &[note(Wave::Triangle, 1000., 1000., 12, 0.016, 0)];
const TYPE: &[Note] = &[note(Wave::Triangle, 700., 640., 10, 0.012, 0)];
const UNDO: &[Note] = &[
    note(Wave::Sine, 330., 220., 110, 0.05, 0),
    note(Wave::Triangle, 332., 221., 110, 0.012, 0),
];
const OPEN: &[Note] = &[
    note(Wave::Sine, 300., 520., 90, 0.03, 0),
    note(Wave::Sine, 520., 380., 80, 0.022, 55),
];
const CLOSE: &[Note] = &[note(Wave::Sine, 480., 300., 90, 0.028, 0)];
const DENY: &[Note] = &[note(Wave::Square, 200., 160., 50, 0.018, 0)];

impl Cue {
    pub fn notes(self) -> &'static [Note] {
        match self {
            Cue::Hover => HOVER,
            Cue::Click => CLICK,
            Cue::On => ON,
            Cue::Off => OFF,
            Cue::Drawer => DRAWER,
            Cue::Shut => SHUT,
            Cue::Pick => PICK,
            Cue::Snap => SNAP,
            Cue::Drop => DROP,
            Cue::Tick => TICK,
            Cue::Type => TYPE,
            Cue::Undo => UNDO,
            Cue::Open => OPEN,
            Cue::Close => CLOSE,
            Cue::Deny => DENY,
        }
    }
}

/// Rows on one panel are neighbours on A minor pentatonic (A C D E G), an octave up every five rows.
pub fn row_pitch(row: usize) -> f32 {
    const PENTA: [u32; 5] = [0, 3, 5, 7, 10];
    2f32.powf((PENTA[row % 5] as f32 + 12. * (row / 5) as f32) / 12.)
}

fn wave(wave: Wave, phase: f32) -> f32 {
    let s = phase.sin();
    match wave {
        Wave::Sine => s,
        Wave::Triangle => 2. / PI * s.asin(),
        Wave::Square => if s >= 0. { 1. } else { -1. },
    }
}

// Linear attack, then an exponential fall to 0.0001 across the rest of the note.
fn envelope(t: f32, len: f32) -> f32 {
    if t < ATTACK {
        t / ATTACK
    } else {
        let u = if len > ATTACK { (t - ATTACK) / (len - ATTACK) } else { 1. };
        10f32.powf(-4. * u.clamp(0., 1.))
    }
}

fn pcm(x: f32) -> i16 {
    if x.is_nan() { 0 } else { (x.clamp(-1., 1.) * 32767.).round() as i16 }
}

struct Voice {
    wave: Wave,
    f0: f32,
    f1: f32,
    pitch: f32,
    vol: f32,
    len: f32,
    t: f32,
    phase: f32,
    delay: u32,
    left: u32,
}

impl Voice {
    fn new(n: Note, pitch: f32, level: f32) -> Self {
        let delay = (u64::from(RATE) * u64::from(n.at) / 1000) as u32;
        let dur = (u64::from(RATE) * u64::from(n.ms) / 1000).max(1) as u32;
        Self {
            wave: n.wave,
            f0: n.f0,
            f1: n.f1,
            pitch,
            vol: n.vol * level,
            len: n.ms as f32 / 1000.,
            t: 0.,
            phase: 0.,
            delay,
            left: dur,
        }
    }

    fn done(&self) -> bool {
        self.delay == 0 && self.left == 0
    }

    fn next(&mut self) -> f32 {
        if self.delay > 0 {
            self.delay -= 1;
            return 0.;
        }
        if self.left == 0 {
            return 0.;
        }
        let t = self.t;
        let f = if self.f0 != self.f1 && self.len > 0. {
            self.f0 * (self.f1 / self.f0).powf(t / self.len)
        } else {
            self.f0
        } * self.pitch;
        let s = wave(self.wave, self.phase);
        self.phase += TAU * f / RATE as f32;
        self.t += 1. / RATE as f32;
        self.left -= 1;
        s * envelope(t, self.len) * self.vol
    }
}

#[derive(Default)]
pub struct Mixer {
    voices: Vec<Voice>,
}

impl Mixer {
    pub fn new() -> Self {
        Self::default()
    }

    /// Start a cue. `pitch` multiplies every note frequency; `level` is an already-chosen volume factor.
    pub fn play(&mut self, cue: Cue, pitch: f32, level: f32) {
        if level <= 0. {
            return;
        }
        for &n in cue.notes() {
            self.voices.push(Voice::new(n, pitch, level));
        }
    }

    /// True when nothing is sounding and nothing is waiting.
    #[allow(dead_code)]
    pub fn idle(&self) -> bool {
        self.voices.iter().all(Voice::done)
    }

    /// Overwrite `out` (len = frames * 2) with interleaved stereo 16-bit frames, advancing the mixer.
    pub fn render(&mut self, frames: usize, out: &mut [i16]) {
        let n = frames.min(out.len() / 2);
        for f in 0..n {
            let mut sum = 0.;
            for v in &mut self.voices {
                sum += v.next();
            }
            let s = pcm(sum);
            out[f * 2] = s;
            out[f * 2 + 1] = s;
        }
        self.voices.retain(|v| !v.done());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Cue; 15] = [
        Cue::Hover, Cue::Click, Cue::On, Cue::Off, Cue::Drawer, Cue::Shut, Cue::Pick, Cue::Snap, Cue::Drop, Cue::Tick,
        Cue::Type, Cue::Undo, Cue::Open, Cue::Close, Cue::Deny,
    ];

    fn render_cue(cue: Cue, pitch: f32, level: f32, ms: usize) -> Vec<i16> {
        let mut m = Mixer::new();
        m.play(cue, pitch, level);
        let frames = RATE as usize * ms / 1000;
        let mut out = vec![0i16; frames * 2];
        m.render(frames, &mut out);
        out
    }

    fn peak(out: &[i16]) -> i32 {
        out.iter().map(|&s| i32::from(s).abs()).max().unwrap_or(0)
    }

    #[test]
    fn every_cue_makes_sound() {
        for cue in ALL {
            let out = render_cue(cue, 1., 1., 500);
            let p = peak(&out);
            assert!(p > 300 && p < 12000, "{cue:?} peaks at {p}");
            assert!(out.iter().all(|&s| (-32767..=32767).contains(&s)));
        }
    }

    #[test]
    fn soft_is_quieter_than_full() {
        let soft = peak(&render_cue(Cue::Click, 1., LEVELS[1], 100)) as f32;
        let full = peak(&render_cue(Cue::Click, 1., LEVELS[2], 100)) as f32;
        let ratio = soft / full;
        assert!((ratio - 0.55).abs() < 0.02, "ratio {ratio}");
    }

    #[test]
    fn off_is_silence() {
        let mut m = Mixer::new();
        for cue in ALL {
            m.play(cue, 1., LEVELS[0]);
        }
        assert!(m.idle());
        let mut out = vec![1i16; 480 * 2];
        for _ in 0..10 {
            m.render(480, &mut out);
            assert!(out.iter().all(|&s| s == 0));
        }
        assert!(m.idle());
    }

    #[test]
    fn a_cue_ends_and_the_mixer_goes_idle() {
        let mut m = Mixer::new();
        m.play(Cue::On, 1., LEVELS[2]);
        assert!(!m.idle());
        let mut chunk = vec![0i16; 480 * 2];
        for _ in 0..40 {
            m.render(480, &mut chunk);
        }
        assert!(m.idle());
        assert!(chunk.iter().all(|&s| s == 0));
    }

    #[test]
    fn renders_in_small_chunks_identically() {
        let setup = |m: &mut Mixer| {
            m.play(Cue::Click, 1., 1.);
            m.play(Cue::On, row_pitch(1), 1.);
            m.play(Cue::Off, 1., 1.);
        };
        let frames = RATE as usize * 3 / 10;
        let mut a = Mixer::new();
        setup(&mut a);
        let mut one = vec![0i16; frames * 2];
        a.render(frames, &mut one);

        let mut b = Mixer::new();
        setup(&mut b);
        let mut chunks = vec![0i16; frames * 2];
        for start in (0..frames).step_by(480) {
            let n = (frames - start).min(480);
            b.render(n, &mut chunks[start * 2..(start + n) * 2]);
        }
        assert_eq!(one, chunks);
    }

    #[test]
    fn the_delay_note_starts_later() {
        let out = render_cue(Cue::On, 1., 1., 10);
        let first = out.iter().position(|&s| s != 0).expect("On is silent");
        assert!(first / 2 < RATE as usize * 3 / 1000, "first sample at {}", first / 2);

        let n = ON[2];
        assert_eq!(n.at, 48);
        let mut v = Voice::new(n, 1., 1.);
        let delay = RATE as usize * 48 / 1000;
        for i in 0..delay {
            assert_eq!(v.next(), 0., "sample {i} during delay");
        }
        assert_eq!(v.next(), 0.);
        assert_ne!(v.next(), 0.);
    }

    #[test]
    fn row_pitch_follows_a_pentatonic_scale() {
        assert_eq!(row_pitch(0), 1.0);
        assert!((row_pitch(1) - 2f32.powf(3. / 12.)).abs() < 1e-4);
        assert!((row_pitch(5) - 2.0).abs() < 1e-4);
        assert!((row_pitch(6) - 2. * row_pitch(1)).abs() < 1e-4);
    }

    #[test]
    fn odd_slices_and_tiny_renders_do_not_panic() {
        let mut fresh = Mixer::new();
        assert!(fresh.idle());
        for len in [0usize, 1, 2, 3, 7] {
            let mut buf = vec![0i16; len];
            fresh.render(len / 2, &mut buf);
            assert!(buf.iter().all(|&s| s == 0));
            assert!(fresh.idle());
        }
        let mut m = Mixer::new();
        m.play(Cue::Click, 1., 1.);
        for len in [0usize, 1, 2, 3, 7] {
            let mut buf = vec![0i16; len];
            m.render((len + 1) / 2, &mut buf);
        }
        assert!(!m.idle());
        let mut tiny = [0i16; 3];
        m.render(100, &mut tiny);
    }

    #[test]
    fn mixer_is_send() {
        fn assert_send<T: Send>() {}
        assert_send::<Mixer>();
    }
}
