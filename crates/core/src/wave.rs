//! The shapes that dance to the music, apart from the five bars, which the compositor moves by itself. `Ear` turns sound
//! into numbers, `paint` turns the numbers into coverage; the colour is none of its business.
use crate::config::Waveform;
use std::f32::consts::{PI, TAU};

/// How finely the ribbon follows the sound. The other shapes look at pairs of these.
pub const FINE: usize = 24;
/// Bass, middle and treble, each with its place between left and right.
pub const ZONES: usize = 3;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Zone {
    /// 0–1.
    pub level: f32,
    /// 0: the same on both sides. 1: nothing in common.
    pub width: f32,
    /// -1: only left. 1: only right.
    pub balance: f32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Detail {
    /// Loudness from the lowest to the highest tones, 0–1.
    pub fine: [f32; FINE],
    pub zones: [Zone; ZONES],
    /// Seconds of sound so far. What drifts about by itself goes by this, so it rests when the sound does.
    pub time: f32,
}

/// How much of its height a shape uses, and how fast it goes up and down (per second). Kept low on purpose: calm, not nervous.
const GAIN: f32 = 0.68;
const UP: f32 = 10.0;
const DOWN: f32 = 4.0;

/// Samples looked at in one go: enough to tell low tones apart.
const N: usize = 2048;
const LOW: f32 = 50.0;
const HIGH: f32 = 12000.0;
/// The bands of `fine` that make up a zone: up to some 200 Hz, up to some 2.5 kHz, and the rest.
const PARTS: [(usize, usize); ZONES] = [(0, 6), (6, 17), (17, FINE)];
/// In dB: how far below its loudest moments a band lies flat, and below what everything counts as quiet.
const SPAN: f32 = 22.0;
const FAINT: f32 = -38.0;

/// Listens to both channels and says how the shapes should look.
pub struct Ear {
    left: Vec<f32>,
    right: Vec<f32>,
    at: usize,
    /// The loudest each band has been lately, in dB.
    top: [f32; FINE],
    now: Detail,
    resting: bool,
}
impl Default for Ear {
    fn default() -> Ear {
        Ear { left: vec![0.0; N], right: vec![0.0; N], at: 0, top: [FAINT; FINE], now: Detail::default(), resting: true }
    }
}
impl Ear {
    pub fn push(&mut self, left: f32, right: f32) {
        (self.left[self.at], self.right[self.at]) = (left, right);
        self.at = (self.at + 1) % N;
    }
    /// `rate` is `None` when nothing plays. `None` comes back when everything is flat already.
    pub fn hear(&mut self, rate: Option<f32>, dt: f32) -> Option<Detail> {
        let dt = dt.clamp(0.0, 0.1);
        let (mut want, mut places) = ([0.0; FINE], [None; ZONES]);
        if let Some(rate) = rate {
            let (l, r) = (spectrum(&self.left, self.at), spectrum(&self.right, self.at));
            let bin = |hz: f32| ((hz * N as f32 / rate) as usize).clamp(1, N / 2 - 1);
            let range = |b: usize| {
                let edge = |i: usize| bin(LOW * (HIGH / LOW).powf(i as f32 / FINE as f32));
                edge(b)..edge(b + 1).max(edge(b) + 1)
            };
            let db: [f32; FINE] = std::array::from_fn(|b| {
                let peak = range(b).map(|k| ((l[k].0 + r[k].0) / 2.0).hypot((l[k].1 + r[k].1) / 2.0).max(l[k].0.hypot(l[k].1) / 2.0).max(r[k].0.hypot(r[k].1) / 2.0)).fold(0.0, f32::max);
                // Music gets quieter towards the treble; lift it so that everything dances.
                20.0 * (peak / (N as f32 / 4.0) * (1.0 + 3.6 * b as f32 / (FINE - 1) as f32)).max(1e-6).log10()
            });
            for (t, db) in self.top.iter_mut().zip(db) {
                *t = (*t - 3.0 * dt).max(db).max(FAINT);
            }
            let loudest = self.top.iter().copied().fold(FAINT, f32::max);
            want = std::array::from_fn(|b| ((db[b] - self.top[b] * 0.8 - loudest * 0.2) / SPAN + 1.0).clamp(0.0, 1.0) * GAIN);
            places = PARTS.map(|(a, b)| place(&l, &r, range(a).start..range(b - 1).end));
        }
        let near = |now: f32, to: f32, speed: f32| now + (to - now) * (1.0 - (-dt * speed).exp());
        let d = &mut self.now;
        for (v, w) in d.fine.iter_mut().zip(want) {
            *v = near(*v, w, if w > *v { UP } else { DOWN });
        }
        if want == [0.0; FINE] && d.fine.iter().all(|v| *v < 0.01) {
            d.fine = [0.0; FINE];
        }
        let flat = d.fine == [0.0; FINE];
        for ((z, place), (a, b)) in d.zones.iter_mut().zip(places).zip(PARTS) {
            z.level = d.fine[a..b].iter().sum::<f32>() / (b - a) as f32 / GAIN;
            if let Some((width, balance)) = place {
                (z.width, z.balance) = (near(z.width, width, DOWN), near(z.balance, balance, DOWN));
            }
        }
        if flat {
            d.zones = Default::default();
        } else {
            d.time += dt;
        }
        let rested = std::mem::replace(&mut self.resting, flat);
        (!(rested && flat)).then_some(self.now)
    }
}

/// How wide these tones are, and to which side they lean. `None` when there is nothing to tell.
fn place(l: &[(f32, f32)], r: &[(f32, f32)], bins: std::ops::Range<usize>) -> Option<(f32, f32)> {
    let (mut mid, mut side, mut left, mut right) = (0.0, 0.0, 0.0, 0.0);
    for ((lr, li), (rr, ri)) in l[bins.clone()].iter().zip(&r[bins]) {
        mid += (lr + rr).powi(2) + (li + ri).powi(2);
        side += (lr - rr).powi(2) + (li - ri).powi(2);
        left += lr * lr + li * li;
        right += rr * rr + ri * ri;
    }
    let [mid, side, left, right] = [mid, side, left, right].map(f32::sqrt);
    // Two sides with nothing in common have as much of the one as of the other.
    (left + right > 1e-3).then(|| ((2.0 * side / (mid + side)).min(1.0), (right - left) / (left + right)))
}

fn spectrum(ring: &[f32], at: usize) -> Vec<(f32, f32)> {
    let mut re: Vec<f32> = (0..N).map(|i| ring[(at + i) % N] * (0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())).collect();
    let mut im = vec![0.0; N];
    fft(&mut re, &mut im);
    re.into_iter().zip(im).take(N / 2).collect()
}
/// In place. The length has to be a power of two.
pub fn fft(re: &mut [f32], im: &mut [f32]) {
    let n = re.len();
    let mut j = 0;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j |= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let (ws, wc) = (-std::f32::consts::TAU / len as f32).sin_cos();
        for s in (0..n).step_by(len) {
            let (mut cr, mut ci) = (1.0f32, 0.0f32);
            for k in s..s + len / 2 {
                let m = k + len / 2;
                let (tr, ti) = (re[m] * cr - im[m] * ci, re[m] * ci + im[m] * cr);
                (re[m], im[m]) = (re[k] - tr, im[k] - ti);
                re[k] += tr;
                im[k] += ti;
                (cr, ci) = (cr * wc - ci * ws, cr * ws + ci * wc);
            }
        }
        len <<= 1;
    }
}

/// Which part of the box is drawn on, in the units the shapes are described in.
const W: f32 = 26.0;
const H: f32 = 20.0;

/// Width and height of a shape in the pill.
pub fn size(w: Waveform) -> (f32, f32) {
    // These two show three things at once, which nobody can tell apart any smaller.
    if matches!(w, Waveform::Fan | Waveform::Cloud) {
        (36.0, 28.0)
    } else {
        (W, H)
    }
}

/// How much of each pixel is covered, 0–255, row by row. Empty for the bars, which are not painted.
pub fn paint(shape: Waveform, d: &Detail, w: usize, h: usize) -> Vec<u8> {
    let k = (w as f32 / W).min(h as f32 / H);
    if shape == Waveform::Bars || w == 0 || h == 0 {
        return vec![];
    }
    let half: [f32; FINE / 2] = std::array::from_fn(|i| (d.fine[2 * i] + d.fine[2 * i + 1]) / 2.0);
    let (dx, dy) = ((w as f32 / k - W) / 2.0, (h as f32 / k - H) / 2.0);
    let c = Canvas { w, h, k, dx, dy };
    match shape {
        Waveform::Bars => vec![],
        Waveform::Line => {
            let y = c.curve(|t| sway(&half, t, 4.0));
            c.each(|x, py, i| c.stroke(&y, i, x, py, 1.25))
        }
        Waveform::Double => {
            let (low, high) = half.split_at(FINE / 4);
            let (front, back) = (c.curve(|t| sway(low, t, 3.0)), c.curve(|t| H - sway(high, t, 4.0)));
            c.each(|x, y, i| over(&[c.stroke(&front, i, x, y, 1.25), 0.45 * c.stroke(&back, i, x, y, 1.0)]))
        }
        Waveform::Ribbon => {
            let top = c.curve(|t| (t * 14.0).min((1.0 - t) * 14.0).clamp(0.0, 1.0) * (0.6 + 9.0 * at(&d.fine, t)));
            c.each(|x, y, i| if (1.0..=25.0).contains(&x) { c.ink(((y - H / 2.0).abs() - top[i % w]) / steep(slope(&top, i % w) * k)) } else { 0.0 })
        }
        Waveform::Thin => {
            let bars: [f32; 9] = std::array::from_fn(|i| 1.4 + 17.6 * at(&half, i as f32 / 8.0));
            c.each(|x, y, _| {
                let i = ((x - 0.6) / 2.95).floor().clamp(0.0, 8.0);
                let past = ((y - H / 2.0).abs() - (bars[i as usize] / 2.0 - 0.7)).max(0.0);
                c.ink((x - (1.3 + i * 2.95)).hypot(past) - 0.7)
            })
        }
        Waveform::Fan => fan(&c, d),
        Waveform::Cloud => cloud(&c, d),
    }
}

struct Canvas {
    w: usize,
    h: usize,
    /// Pixels per unit.
    k: f32,
    dx: f32,
    dy: f32,
}
impl Canvas {
    /// `f` gets the middle of each pixel in units, and its number.
    fn each(&self, f: impl Fn(f32, f32, usize) -> f32) -> Vec<u8> {
        let at = |i: usize, d: f32| (i as f32 + 0.5) / self.k - d;
        (0..self.w * self.h).map(|i| (f(at(i % self.w, self.dx), at(i / self.w, self.dy), i).clamp(0.0, 1.0) * 255.0).round() as u8).collect()
    }
    /// Coverage at a distance from an edge, in units; less than zero is inside.
    fn ink(&self, distance: f32) -> f32 {
        (0.5 - distance * self.k).clamp(0.0, 1.0)
    }
    /// Add a soft dot around a place counted from the middle. One smaller than a pixel is spread over it, or it would
    /// flicker on its way from one to the next.
    fn blot(&self, field: &mut [f32], x: f32, y: f32, radius: f32) {
        let (px, py) = ((W / 2.0 + x + self.dx) * self.k, (H / 2.0 + y + self.dy) * self.k);
        let r = (radius * self.k).max(1.1);
        let much = (radius * self.k / r).powi(2);
        let span = |p: f32, end: usize| (p - r).max(0.0) as usize..((p + r).max(0.0) as usize + 1).min(end);
        for row in span(py, self.h) {
            for col in span(px, self.w) {
                let near = 1.0 - ((col as f32 + 0.5 - px).powi(2) + (row as f32 + 0.5 - py).powi(2)) / (r * r);
                field[row * self.w + col] += much * near.max(0.0).powi(2);
            }
        }
    }
    /// A height for each column.
    fn curve(&self, f: impl Fn(f32) -> f32) -> Vec<f32> {
        (0..self.w).map(|i| f((((i as f32 + 0.5) / self.k - self.dx - 1.0) / 24.0).clamp(0.0, 1.0))).collect()
    }
    /// A line of this thickness with round ends. It goes from the middle of one column to the middle of the next.
    fn stroke(&self, y: &[f32], i: usize, x: f32, py: f32, thick: f32) -> f32 {
        let i = i % self.w;
        let reach = (thick / 2.0 * self.k + 1.5) as usize;
        let at = |j: usize| ((j as f32 + 0.5) / self.k - self.dx, y[j]);
        let away = (i.saturating_sub(reach + 1)..(i + reach + 1).min(y.len() - 1))
            .filter_map(|j| {
                let (a, b) = (at(j), at(j + 1));
                let (vx, vy) = (b.0 - a.0, b.1 - a.1);
                let on = a.0 >= 1.0 && b.0 <= W - 1.0;
                let t = (((x - a.0) * vx + (py - a.1) * vy) / (vx * vx + vy * vy)).clamp(0.0, 1.0);
                on.then(|| (x - a.0 - t * vx).hypot(py - a.1 - t * vy))
            })
            .fold(f32::MAX, f32::min);
        self.ink(away - thick / 2.0)
    }
}
/// Rise per column.
fn slope(y: &[f32], i: usize) -> f32 {
    let (a, b) = (i.saturating_sub(1), (i + 1).min(y.len() - 1));
    (y[b] - y[a]) / (b - a).max(1) as f32
}
fn steep(slope: f32) -> f32 {
    (1.0 + slope * slope).sqrt()
}
/// Several translucent things on top of each other.
fn over(a: &[f32]) -> f32 {
    1.0 - a.iter().map(|a| 1.0 - a).product::<f32>()
}
/// The value at 0–1 along a row, on a smooth curve through all of them.
fn at(v: &[f32], t: f32) -> f32 {
    let last = v.len() as isize - 1;
    let p = t.clamp(0.0, 1.0) * last as f32;
    let i = (p as isize).min(last - 1);
    let f = p - i as f32;
    let [a, b, c, d] = [i - 1, i, i + 1, i + 2].map(|k| v[k.clamp(0, last) as usize]);
    (0.5 * (2.0 * b + (c - a) * f + (2.0 * a - 5.0 * b + 4.0 * c - d) * f * f + (3.0 * b - a - 3.0 * c + d) * f * f * f)).clamp(0.0, 1.0)
}
/// Where a wave that stands still is: only how far it swings follows the sound.
fn sway(v: &[f32], t: f32, turns: f32) -> f32 {
    H / 2.0 - (0.4 + 8.8 * at(v, t)) * (PI * t).sin().max(0.0).sqrt() * (t * TAU * turns).sin()
}

/// How opaque bass, middle and treble are.
const OPAQUE: [f32; ZONES] = [1.0, 0.62, 0.4];
/// A shape never goes away completely: this is what is left of it in silence.
const REST: f32 = 0.25;

fn reach(z: &Zone) -> f32 {
    (REST + 1.3 * z.level.max(0.0).powf(0.8)).min(1.0)
}
/// Degrees from one value of a petal to the next.
const STEP: f32 = 3.0;
/// The shapes of the fan from back to front, each with how opaque it is: how far it reaches (0–1) every `STEP` degrees,
/// from left to right.
pub fn petals(zones: &[Zone; ZONES]) -> [(Vec<f32>, f32); ZONES] {
    let petals: [_; ZONES] = std::array::from_fn(|n| {
        let z = zones[n];
        // A pair of petals that part as the sound gets wider; a narrow one is a single petal.
        let (apart, soft) = (z.width * 62.0, [9.0, 14.0, 19.0][n] + 5.0 * z.width);
        // Between the two the shape only sinks once they are well apart.
        let floor = 1.0 - 0.5 * (apart / soft - 1.0).clamp(0.0, 1.0);
        move |deg: f32| {
            let off = (deg - z.balance * 45.0).abs();
            let bump = (-((off - apart) / soft).powi(2)).exp();
            reach(&z) * if off < apart { bump.max(floor) } else { bump }
        }
    });
    let melt = |n: usize| -> Vec<f32> {
        (0..=60)
            .map(|i| {
                let (mut sum, mut all) = (0.0, 0.0);
                for j in -4..=4 {
                    let deg = (i + j) as f32 * STEP - 90.0;
                    let g = (-(j as f32 * STEP / 7.0).powi(2)).exp();
                    all += g;
                    sum += g * petals[..n].iter().map(|p| p(deg).powi(4)).sum::<f32>().powf(0.25);
                }
                (sum / all).min(1.0)
            })
            .collect()
    };
    let bass: Vec<f32> = (0..=60).map(|i| petals[0](i as f32 * STEP - 90.0)).collect();
    [(melt(ZONES), 0.34), (melt(2), 0.42), (bass, 1.0)]
}
/// A half circle around where the listener sits: the angle is the place of a sound, the distance how loud it is. The zones
/// melt into one shape, with the bass on its own in front.
fn fan(c: &Canvas, d: &Detail) -> Vec<u8> {
    const X: f32 = W / 2.0;
    const Y: f32 = 17.2;
    const R: f32 = 12.4;
    let shapes = petals(&d.zones);
    c.each(|x, y, _| {
        let (px, py) = (x - X, Y - y);
        let q = px.hypot(py);
        let ring = if py > 0.0 { (q - R).abs() } else { (px.abs() - R).hypot(py) };
        let floor = py.abs().max(px.abs() - R);
        let frame = 0.3 * c.ink(ring.min(floor) - 0.225);
        if py <= 0.0 {
            return frame;
        }
        let deg = px.atan2(py).to_degrees();
        let i = (deg + 90.0) / STEP;
        let a = shapes.each_ref().map(|(v, opaque)| {
            let j = (i as usize).min(59);
            let edge = (R - 0.5) * (v[j] + (v[j + 1] - v[j]) * (i - j as f32));
            let turn = (R - 0.5) * (v[j + 1] - v[j]) / STEP.to_radians() / q.max(0.3);
            opaque * c.ink((q - edge) / steep(turn))
        });
        over(&[frame, a[0], a[1], a[2]])
    })
}

/// Fine dust, up and down for what both sides share and sideways for what they do not. Where it lies close it runs
/// together: the grains add up, and every few of them carry a faint glow that fills the gaps.
fn cloud(c: &Canvas, d: &Detail) -> Vec<u8> {
    const GRAINS: [usize; ZONES] = [180, 240, 300];
    const GRAIN: f32 = 0.36;
    const GLOW: f32 = 1.3;
    let mut fields = [(); ZONES].map(|_| vec![0f32; c.w * c.h]);
    for (n, (z, field)) in d.zones.iter().zip(&mut fields).enumerate() {
        let lev = reach(z);
        for i in 0..GRAINS[n] {
            let own = |j: usize| chance((n * 300 + i) as f32 * 1.37 + j as f32 * 61.3);
            let drift = |j: usize, a: f32, b: f32| 0.6 * (d.time * a * (0.6 + own(j)) + own(j + 1) * TAU).sin() + 0.45 * (d.time * b * (0.6 + own(j + 2)) + own(j + 3) * TAU).sin();
            let y = drift(0, 1.1, 0.7) * 8.0 * lev;
            let x = (drift(4, 0.9, 1.3) * (0.06 + 0.74 * z.width) * 1.25 + z.balance * 0.6).clamp(-0.95, 0.95) * (9.4 - y.abs() * 0.95) * (0.55 + 0.45 * lev);
            c.blot(field, x, y, GRAIN);
            if i % 9 == 0 {
                c.blot(field, x, y, GLOW);
            }
        }
    }
    let frame = |x: f32, y: f32| 0.3 * c.ink((((x - W / 2.0).abs() + (y - H / 2.0).abs() - 9.6) / 2f32.sqrt()).abs() - 0.225);
    let dense = |v: f32| 1.0 - (-v * 1.15).exp();
    c.each(|x, y, i| over(&[frame(x, y), OPAQUE[0] * dense(fields[0][i]), OPAQUE[1] * dense(fields[1][i]), OPAQUE[2] * dense(fields[2][i])]))
}
/// A number between 0 and 1 that looks like chance and is always the same.
fn chance(i: f32) -> f32 {
    ((i as f64 * 127.1 + 3.7).sin() * 43758.5453).rem_euclid(1.0) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A second of sound, 60 looks a second.
    fn hear(ear: &mut Ear, sound: impl Fn(f32) -> (f32, f32)) -> Detail {
        let mut last = Detail::default();
        for i in 0..48000 {
            let (l, r) = sound(i as f32 / 48000.0);
            ear.push(l, r);
            if i % 800 == 799 {
                last = ear.hear(Some(48000.0), 1.0 / 60.0).unwrap_or_default();
            }
        }
        last
    }
    fn tone(hz: f32, t: f32) -> f32 {
        (TAU * hz * t).sin() * 0.5
    }
    fn loud() -> Detail {
        Detail { fine: [GAIN; FINE], zones: [Zone { level: 1.0, width: 0.6, balance: 0.0 }; ZONES], time: 3.0 }
    }

    #[test]
    fn a_tone_moves_its_own_zone() {
        for (hz, zone) in [(80.0, 0), (800.0, 1), (6000.0, 2)] {
            let d = hear(&mut Ear::default(), |t| (tone(hz, t), tone(hz, t)));
            let top = (0..ZONES).max_by(|a, b| d.zones[*a].level.total_cmp(&d.zones[*b].level)).unwrap();
            assert_eq!(top, zone, "{hz} Hz: {:?}", d.zones);
        }
    }
    #[test]
    fn the_place_of_a_sound_is_told() {
        let zone = |f: &dyn Fn(f32) -> (f32, f32)| hear(&mut Ear::default(), f).zones[1];
        let same = zone(&|t| (tone(800.0, t), tone(800.0, t)));
        assert!(same.width < 0.01 && same.balance.abs() < 0.01, "{same:?}");
        let left = zone(&|t| (tone(800.0, t), 0.0));
        assert!(left.balance < -0.9, "{left:?}");
        let right = zone(&|t| (0.0, tone(800.0, t)));
        assert!(right.balance > 0.9, "{right:?}");
        let wide = zone(&|t| (tone(800.0, t), tone(1100.0, t)));
        assert!(wide.width > 0.9 && wide.balance.abs() < 0.05, "{wide:?}");
        // The two sides against each other must not look like silence.
        let against = zone(&|t| (tone(800.0, t), -tone(800.0, t)));
        assert!(against.width > 0.9 && against.level > 0.02, "{against:?}");
    }
    #[test]
    fn it_moves_calmly() {
        let mut ear = Ear::default();
        (0..N).for_each(|i| ear.push(tone(800.0, i as f32 / 48000.0), tone(800.0, i as f32 / 48000.0)));
        let first = ear.hear(Some(48000.0), 1.0 / 60.0).unwrap();
        let most = |d: &Detail| d.fine.iter().copied().fold(0.0, f32::max);
        assert!(most(&first) < 0.15, "{first:?}");
        assert!(most(&hear(&mut ear, |t| (tone(800.0, t), tone(800.0, t)))) <= GAIN);
    }
    #[test]
    fn silence_settles_to_nothing_and_goes_idle() {
        let mut ear = Ear::default();
        assert_eq!(ear.hear(None, 1.0 / 60.0), None);
        hear(&mut ear, |t| (tone(200.0, t), tone(3000.0, t)));
        let sent: Vec<_> = (0..180).filter_map(|_| ear.hear(None, 1.0 / 60.0)).collect();
        assert!(sent.len() < 120, "{}", sent.len());
        let last = sent.last().unwrap();
        assert_eq!((last.fine, last.zones), ([0.0; FINE], Default::default()));
        assert_eq!(ear.hear(None, 1.0 / 60.0), None);
    }
    #[test]
    fn every_shape_is_there_in_silence_and_moves_with_the_sound() {
        for s in Waveform::ALL.iter().copied().filter(|s| *s != Waveform::Bars) {
            let (w, h) = size(s);
            for k in [1.0, 1.5, 2.0] {
                let (w, h) = ((w * k) as usize, (h * k) as usize);
                let (rest, full) = (paint(s, &Detail::default(), w, h), paint(s, &loud(), w, h));
                assert_eq!((rest.len(), full.len()), (w * h, w * h));
                assert!(rest.iter().any(|a| *a > 100), "{s:?} is gone in silence");
                assert!(rest.iter().zip(&full).filter(|(a, b)| a.abs_diff(**b) > 60).count() > w, "{s:?} does not move");
            }
        }
        assert!(paint(Waveform::Bars, &loud(), 26, 20).is_empty());
        assert!(paint(Waveform::Fan, &loud(), 0, 0).is_empty());
    }
    #[test]
    fn only_the_cloud_drifts() {
        for s in Waveform::ALL.iter().copied() {
            let still = paint(s, &loud(), 52, 40) == paint(s, &Detail { time: 4.0, ..loud() }, 52, 40);
            assert_eq!(still, s != Waveform::Cloud, "{s:?}");
        }
    }
    #[test]
    fn a_wide_fan_leans_to_neither_side_and_a_narrow_one_stays_in_the_middle() {
        let ink = |width: f32| {
            let z = Zone { level: 1.0, width, balance: 0.0 };
            let a = paint(Waveform::Fan, &Detail { zones: [z; ZONES], ..Default::default() }, 72, 56);
            let empty = paint(Waveform::Fan, &Detail::default(), 72, 56);
            let col = |from: usize, to: usize| (0..56 * 72).filter(|i| (from..to).contains(&(i % 72))).map(|i| a[i].saturating_sub(empty[i]) as u32).sum::<u32>();
            (col(0, 24), col(24, 48), col(48, 72))
        };
        let (narrow, wide) = (ink(0.0), ink(1.0));
        assert!(narrow.0 + narrow.2 < narrow.1 / 10, "{narrow:?}");
        assert!(wide.0 > narrow.0 * 4 && wide.0.abs_diff(wide.2) < wide.0 / 20, "{wide:?}");
    }
}
