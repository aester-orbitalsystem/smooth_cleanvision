//! What the home panel tells about the sound: tones, loudness, sides, and the last seconds. `Meters` turns sound into
//! `Readings`; drawing them is up to the shell.
use crate::wave::{fft, Ear, Zone, ZONES};
use std::collections::VecDeque;
use std::f32::consts::TAU;

/// Points of the spectrum, evenly spread over what the ear takes for even: from `LOW` to `HIGH` Hz.
pub const POINTS: usize = 128;
pub const LOW: f32 = 32.0;
pub const HIGH: f32 = 14000.0;
/// The past is written from left to right and then over again, so nothing ever slides by. This many columns are
/// `SECONDS` long.
pub const COLUMNS: usize = 200;
pub const SECONDS: f32 = 5.0;
/// Tones of a column in the picture of the past, from low to high.
pub const ROWS: usize = 64;
/// As good as silent, in dB.
pub const FLOOR: f32 = -100.0;

#[derive(Clone, Debug, PartialEq)]
pub struct Readings {
    /// 0–1, from low to high.
    pub spectrum: [f32; POINTS],
    /// The strongest tone, in Hz.
    pub tone: Option<f32>,
    pub zones: [Zone; ZONES],
    /// The peak of the left and right side now and a moment ago, in dB below the loudest there can be.
    pub peak: [f32; 2],
    pub held: [f32; 2],
    /// How loud it seems over the last 0.4 seconds, in LUFS. It changes a few times a second, so that it can be read.
    pub loudness: f32,
    /// The same for a needle, which takes its time.
    pub needle: f32,
    /// Bass, middle and treble of each column, 0–1.
    pub wave: Vec<[f32; ZONES]>,
    pub past: Vec<[u8; ROWS]>,
    /// The column that is written now.
    pub at: usize,
}
impl Default for Readings {
    fn default() -> Readings {
        Readings {
            spectrum: [0.0; POINTS],
            tone: None,
            zones: Default::default(),
            peak: [FLOOR; 2],
            held: [FLOOR; 2],
            loudness: FLOOR,
            needle: FLOOR,
            wave: vec![[0.0; ZONES]; COLUMNS],
            past: vec![[0; ROWS]; COLUMNS],
            at: 0,
        }
    }
}

/// Where a tone is on the spectrum, 0–1.
pub fn place(hz: f32) -> f32 {
    (hz / LOW).ln() / (HIGH / LOW).ln()
}
/// The key of a piano that is closest: `A4`.
pub fn note(hz: f32) -> String {
    let n = (69.0 + 12.0 * (hz / 440.0).log2()).round() as i32;
    let name = ["C", "C#", "D", "D#", "E", "F", "F#", "G", "G#", "A", "A#", "B"][n.rem_euclid(12) as usize];
    format!("{name}{}", n.div_euclid(12) - 1)
}

/// Samples looked at in one go: enough to tell the notes of a bass apart.
const N: usize = 4096;
/// The spectrum shows this many dB, up to `TOP`. Music gets quieter towards the treble by some 3 dB an octave, which is
/// added back.
const SPAN: f32 = 58.0;
const TOP: f32 = -4.0;
/// After this long without a sound everything comes to rest and the past stands still.
const QUIET: f32 = 1.0;
/// How often the numbers change, in seconds.
const READ: f32 = 0.3;
/// Loudness is summed up in pieces of 10 ms, 40 at a time.
const PIECES: usize = 40;

/// A second-order filter.
#[derive(Clone, Copy, Default)]
struct Filter {
    b: [f64; 3],
    a: [f64; 2],
    z: [f64; 2],
}
impl Filter {
    fn run(&mut self, x: f64) -> f64 {
        let y = self.b[0] * x + self.z[0];
        self.z = [self.b[1] * x - self.a[0] * y + self.z[1], self.b[2] * x - self.a[1] * y];
        y
    }
    /// What the head does to a sound, and that the ear hardly minds the lowest tones: the two filters of ITU-R BS.1770,
    /// for any sample rate.
    fn ear(rate: f64) -> [Filter; 2] {
        let k = (std::f64::consts::PI * 1681.974450955533 / rate).tan();
        let (q, v) = (0.7071752369554196, 10f64.powf(3.999843853973347 / 20.0));
        let (w, a0) = (v.powf(0.4996667741545416), 1.0 + k / q + k * k);
        let head = Filter { b: [(v + w * k / q + k * k) / a0, 2.0 * (k * k - v) / a0, (v - w * k / q + k * k) / a0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], z: [0.0; 2] };
        let k = (std::f64::consts::PI * 38.13547087602444 / rate).tan();
        let q = 0.5003270373238773;
        let a0 = 1.0 + k / q + k * k;
        [head, Filter { b: [1.0, -2.0, 1.0], a: [2.0 * (k * k - 1.0) / a0, (1.0 - k / q + k * k) / a0], z: [0.0; 2] }]
    }
}

/// Listens to both channels.
pub struct Meters {
    rate: f32,
    ring: Vec<(f32, f32)>,
    at: usize,
    ear: Ear,
    filters: [[Filter; 2]; 2],
    /// Energy of the last pieces, of the one that is being filled, and how many samples it has.
    energy: VecDeque<f64>,
    piece: (f64, usize),
    /// Loudest samples since the last look.
    peak: [f32; 2],
    /// Low tones, and low and middle ones together.
    split: [f32; 2],
    column: ([f32; ZONES], usize),
    /// The column of the picture that is still to be written.
    from: usize,
    /// Samples since the last sound, and seconds until the numbers change.
    silent: usize,
    read: f32,
    out: Readings,
    resting: bool,
}
impl Meters {
    pub fn new(rate: f32) -> Meters {
        Meters {
            rate,
            ring: vec![(0.0, 0.0); N],
            at: 0,
            ear: Ear::default(),
            filters: [Filter::ear(rate as f64); 2],
            energy: VecDeque::from([0.0; PIECES]),
            piece: (0.0, 0),
            peak: [0.0; 2],
            split: [0.0; 2],
            column: Default::default(),
            from: 0,
            silent: usize::MAX / 2,
            read: 0.0,
            out: Readings::default(),
            resting: true,
        }
    }
    fn quiet(&self) -> bool {
        self.silent as f32 > QUIET * self.rate
    }
    pub fn push(&mut self, left: f32, right: f32) {
        // A program may play nonsense, and the filters would never forget it.
        let [left, right] = [left, right].map(|v| if v.is_finite() { v } else { 0.0 });
        self.silent = if left == 0.0 && right == 0.0 { self.silent.saturating_add(1) } else { 0 };
        self.ring[self.at] = (left, right);
        self.at = (self.at + 1) % N;
        self.ear.push(left, right);
        for (v, (f, peak)) in [left, right].into_iter().zip(self.filters.iter_mut().zip(&mut self.peak)) {
            let [head, low] = f;
            self.piece.0 += low.run(head.run(v as f64)).powi(2);
            *peak = peak.max(v.abs());
        }
        self.piece.1 += 1;
        if self.piece.1 as f32 >= self.rate / 100.0 {
            self.energy.pop_front();
            self.energy.push_back(self.piece.0 / self.piece.1 as f64);
            self.piece = (0.0, 0);
        }
        if self.quiet() {
            return;
        }
        let mid = (left + right) / 2.0;
        for (s, hz) in self.split.iter_mut().zip([180.0, 2300.0]) {
            *s += (mid - *s) * (1.0 - (-TAU * hz / self.rate).exp());
        }
        let [low, both] = self.split;
        for (top, v) in self.column.0.iter_mut().zip([low, both - low, mid - both]) {
            *top = top.max(v.abs());
        }
        self.column.1 += 1;
        self.out.wave[self.out.at] = self.column.0;
        if self.column.1 as f32 >= self.rate * SECONDS / COLUMNS as f32 {
            self.column = Default::default();
            self.out.at = (self.out.at + 1) % COLUMNS;
        }
    }
    /// `playing`: whether any sound has come lately. `None` comes back when everything is at rest already.
    pub fn look(&mut self, playing: bool, dt: f32) -> Option<&Readings> {
        let dt = dt.clamp(0.0, 0.1);
        if !playing {
            // Nothing arrives while nothing plays, but time goes on.
            (0..(dt * self.rate) as usize).for_each(|_| self.push(0.0, 0.0));
        }
        let quiet = self.quiet();
        if quiet && self.resting {
            return None;
        }
        let near = |now: f32, to: f32, up: f32, down: f32| now + (to - now) * (1.0 - (-dt * if to > now { up } else { down }).exp());
        let (want, tone) = if quiet { ([0.0; POINTS], None) } else { self.tones() };
        let o = &mut self.out;
        for (v, w) in o.spectrum.iter_mut().zip(want) {
            *v = near(*v, w, 16.0, 5.0);
        }
        if let Some(d) = self.ear.hear((!quiet).then_some(self.rate), dt) {
            o.zones = d.zones;
        }
        for (now, (top, held)) in std::mem::take(&mut self.peak).into_iter().zip(o.peak.iter_mut().zip(&mut o.held)) {
            *top = near(*top, db(now), 60.0, 5.0);
            *held = top.max(*held - 9.0 * dt);
        }
        let energy = self.energy.iter().sum::<f64>() / PIECES as f64;
        let loudness = (-0.691 + 10.0 * (energy + 1e-12).log10() as f32).max(FLOOR);
        o.needle = near(o.needle, loudness, 7.0, 7.0);
        self.read -= dt;
        if self.read <= 0.0 {
            self.read = READ;
            (o.loudness, o.tone) = (loudness, tone);
        }
        while self.from != o.at {
            o.past[self.from] = std::array::from_fn(|i| (o.spectrum[i * POINTS / ROWS] * 255.0) as u8);
            self.from = (self.from + 1) % COLUMNS;
        }
        self.resting = quiet && o.spectrum.iter().all(|v| *v < 0.004) && o.held.iter().all(|v| *v < -60.0) && o.zones.iter().all(|z| z.level == 0.0);
        if self.resting {
            (o.spectrum, o.zones, o.tone) = ([0.0; POINTS], Default::default(), None);
            (o.peak, o.held, o.loudness, o.needle) = ([FLOOR; 2], [FLOOR; 2], FLOOR, FLOOR);
        }
        Some(o)
    }
    /// The spectrum as it is right now, and its strongest tone.
    fn tones(&self) -> ([f32; POINTS], Option<f32>) {
        // Both sides at once: one is the real part, the other the imaginary one, and they are told apart afterwards.
        let hann = |i: usize| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos();
        let (mut re, mut im): (Vec<f32>, Vec<f32>) = (0..N).map(|i| (self.ring[(self.at + i) % N], hann(i))).map(|((l, r), w)| (l * w, r * w)).unzip();
        fft(&mut re, &mut im);
        let power: Vec<f32> = (0..N / 2)
            .map(|k| {
                let j = (N - k) % N;
                let l = ((re[k] + re[j]) / 2.0, (im[k] - im[j]) / 2.0);
                let r = ((im[k] + im[j]) / 2.0, (re[j] - re[k]) / 2.0);
                let mid = ((l.0 + r.0) / 2.0).hypot((l.1 + r.1) / 2.0);
                (mid.max(l.0.hypot(l.1)).max(r.0.hypot(r.1)) / (N as f32 / 4.0)).powi(2)
            })
            .collect();
        let bin = self.rate / N as f32;
        let mut shown: [f32; POINTS] = std::array::from_fn(|i| {
            let hz = LOW * (HIGH / LOW).powf(i as f32 / (POINTS - 1) as f32);
            // A seventh of an octave to each side is taken together, or the treble would be all needles.
            let (mid, reach) = (hz / bin, (hz / bin * 0.05).max(1.0));
            let (mut sum, mut all) = (0.0, 0.0);
            for k in ((mid - reach).ceil().max(1.0) as usize..=(mid + reach) as usize).filter(|k| *k < N / 2) {
                let w = 1.0 - (k as f32 - mid).abs() / reach;
                sum += w * power[k];
                all += w;
            }
            let level = 10.0 * (sum / all.max(1e-6) + 1e-12).log10() + 3.0 * (hz / 200.0).log2();
            ((level - TOP) / SPAN + 1.0).clamp(0.0, 1.0)
        });
        // Each point leans on its neighbours, so the line has hills and no teeth.
        for _ in 0..2 {
            let sharp = shown;
            shown = std::array::from_fn(|i| (sharp[i.saturating_sub(1)] + 2.0 * sharp[i] + sharp[(i + 1).min(POINTS - 1)]) / 4.0);
        }
        let within = (30.0 / bin).ceil() as usize..((5000.0 / bin) as usize).min(N / 2 - 1);
        let tilted = |k: usize| power[k] * k as f32;
        let tone = within.max_by(|a, b| tilted(*a).total_cmp(&tilted(*b))).filter(|k| db(power[*k].sqrt()) > -60.0).map(|k| {
            // The top lies between the bins, where a curve through the three highest says.
            let [a, b, c] = [k - 1, k, k + 1].map(|k| (power[k] + 1e-12).ln());
            let off = a - 2.0 * b + c;
            (k as f32 + if off < 0.0 { 0.5 * (a - c) / off } else { 0.0 }) * bin
        });
        (shown, tone)
    }
}
fn db(v: f32) -> f32 {
    (20.0 * v.max(1e-6).log10()).max(FLOOR)
}

#[cfg(test)]
mod tests {
    use super::*;
    const RATE: f32 = 48000.0;

    /// So many seconds of sound, 60 looks a second.
    fn hear(m: &mut Meters, secs: f32, sound: impl Fn(f32) -> (f32, f32)) -> Readings {
        for i in 0..(secs * RATE) as usize {
            let (l, r) = sound(i as f32 / m.rate);
            m.push(l, r);
            if i % 800 == 799 {
                m.look(true, 1.0 / 60.0);
            }
        }
        m.out.clone()
    }
    fn tone(hz: f32, t: f32) -> f32 {
        (TAU * hz * t).sin()
    }

    #[test]
    fn loudness_is_what_the_standard_says() {
        // EBU Tech 3341: 1 kHz at -23 dB on both sides is -23 LUFS. On one side it is 3 less.
        for rate in [44100.0, 48000.0, 96000.0] {
            let v = 10f32.powf(-23.0 / 20.0);
            let both = hear(&mut Meters::new(rate), 1.5, |t| (v * tone(1000.0, t), v * tone(1000.0, t)));
            assert!((both.loudness + 23.0).abs() < 0.1, "{} at {rate}", both.loudness);
            let one = hear(&mut Meters::new(rate), 1.5, |t| (v * tone(1000.0, t), 0.0));
            assert!((one.loudness + 26.0).abs() < 0.1, "{}", one.loudness);
        }
        // The lowest tones hardly count.
        let low = hear(&mut Meters::new(RATE), 1.5, |t| (0.1 * tone(25.0, t), 0.1 * tone(25.0, t)));
        assert!(low.loudness < -26.0, "{}", low.loudness);
    }
    #[test]
    fn each_side_has_its_peak() {
        let r = hear(&mut Meters::new(RATE), 1.0, |t| (0.5 * tone(500.0, t), 0.05 * tone(500.0, t)));
        assert!((r.peak[0] + 6.0).abs() < 0.2 && (r.peak[1] + 26.0).abs() < 0.2, "{:?}", r.peak);
        assert!(r.held[0] >= r.peak[0]);
    }
    #[test]
    fn a_tone_is_where_it_belongs_and_has_its_name() {
        for (hz, name) in [(55.0, "A1"), (440.0, "A4"), (1046.5, "C6"), (4186.0, "C8")] {
            let r = hear(&mut Meters::new(RATE), 1.0, |t| (0.3 * tone(hz, t), 0.3 * tone(hz, t)));
            let heard = r.tone.unwrap();
            assert!((heard / hz - 1.0).abs() < 0.01, "{heard} instead of {hz}");
            assert_eq!(note(heard), name);
            let top = (0..POINTS).max_by(|a, b| r.spectrum[*a].total_cmp(&r.spectrum[*b])).unwrap();
            assert!((top as f32 / (POINTS - 1) as f32 - place(hz)).abs() < 0.03, "{hz} Hz is at {top}");
        }
    }
    #[test]
    fn a_side_alone_shows_in_the_spectrum() {
        for sound in [|t| (0.3 * tone(700.0, t), 0.0), |t| (0.0, 0.3 * tone(700.0, t)), |t| (0.3 * tone(700.0, t), -0.3 * tone(700.0, t))] {
            let r = hear(&mut Meters::new(RATE), 1.0, sound);
            assert!(r.spectrum.iter().copied().fold(0.0, f32::max) > 0.6);
        }
    }
    #[test]
    fn the_past_is_written_over_and_over() {
        let mut m = Meters::new(RATE);
        let r = hear(&mut m, 2.5, |t| (0.4 * tone(80.0, t), 0.4 * tone(80.0, t)));
        assert!(r.at.abs_diff(COLUMNS / 2) <= 1, "{}", r.at);
        // Bass in the bass, and nothing where time has not come to yet.
        assert!(r.wave[50][0] > 0.3 && r.wave[50][2] < 0.05, "{:?}", r.wave[50]);
        assert_eq!((r.wave[150], r.past[150]), ([0.0; ZONES], [0; ROWS]));
        assert!(r.past[50].iter().any(|v| *v > 100));
        let r = hear(&mut m, 3.0, |t| (0.4 * tone(5000.0, t), 0.4 * tone(5000.0, t)));
        assert!(r.at.abs_diff(COLUMNS / 10) <= 1, "{}", r.at);
        assert!(r.wave[10][2] > 0.2 && r.wave[10][0] < 0.05, "{:?}", r.wave[10]);
        assert!(r.wave[50][0] > 0.3);
    }
    #[test]
    fn silence_settles_to_nothing_and_goes_idle() {
        let mut m = Meters::new(RATE);
        assert!(m.look(false, 1.0 / 60.0).is_none());
        let at = hear(&mut m, 1.0, |t| (tone(200.0, t), tone(3000.0, t))).at;
        let sent: Vec<Readings> = (0..900).filter_map(|_| m.look(false, 1.0 / 60.0).cloned()).collect();
        assert!(sent.len() < 600, "{}", sent.len());
        let last = sent.last().unwrap();
        assert_eq!((last.spectrum, last.zones, last.held, last.loudness), ([0.0; POINTS], Default::default(), [FLOOR; 2], FLOOR));
        // The past stands still, but the pause itself is in it.
        assert!((last.at - at).abs_diff(COLUMNS / 5) <= 1, "{} after {at}", last.at);
        // Some programs go on playing nothing.
        hear(&mut m, 1.0, |_| (0.0, 0.0));
        assert!(m.look(true, 1.0 / 60.0).is_none());
    }
    #[test]
    fn nonsense_does_no_harm() {
        let mut m = Meters::new(RATE);
        hear(&mut m, 0.2, |_| (f32::NAN, f32::INFINITY));
        let r = hear(&mut m, 1.0, |t| (0.1 * tone(1000.0, t), 0.1 * tone(1000.0, t)));
        assert!(r.loudness.is_finite() && (r.loudness + 20.0).abs() < 0.1, "{}", r.loudness);
    }
}
