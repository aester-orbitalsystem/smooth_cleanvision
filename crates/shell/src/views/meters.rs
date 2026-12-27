//! What the home panel tells about the sound. The tiles, with everything that stands still, are part of the panel;
//! `live` paints what moves, on a layer of its own.
use super::bar::sound_colors;
use crate::state::*;
use crate::ui::*;
use smooth_compose::{Align, Bitmap, Painter};
use smooth_core::color::{between, Color};
use smooth_core::config::Meter;
use smooth_core::i18n::tr;
use smooth_core::meters::{note, place, COLUMNS, FLOOR, ROWS};
use smooth_core::wave;
use smooth_core::{rect, Rect};

const LARGE: f32 = 100.0;
const SMALL: f32 = 70.0;
const GAP: f32 = 6.0;
const RADIUS: f32 = 12.0;
/// How the level bars and the needle read: from this many dB to the top.
const LEVELS: f32 = 42.0;
const NEEDLE: (f32, f32) = (-30.0, -3.0);

pub fn name(m: Meter) -> &'static str {
    match m {
        Meter::Spectrum => tr("Spectrum"),
        Meter::Wave => tr("Sound wave"),
        Meter::Stereo => tr("Stereo"),
        Meter::Loudness => tr("Loudness"),
        Meter::Spectrogram => tr("Spectrogram"),
        Meter::Needle => tr("VU meter"),
    }
}
pub fn about(m: Meter) -> &'static str {
    match m {
        Meter::Spectrum => tr("From bass to treble, with the strongest note"),
        Meter::Wave => tr("How loud the last 5 seconds were"),
        Meter::Stereo => tr("Where sounds are between left and right"),
        Meter::Loudness => tr("How loud it seems, in LUFS, and both sides"),
        Meter::Spectrogram => tr("The tones of the last 5 seconds"),
        Meter::Needle => tr("The average level on a needle"),
    }
}
/// What a tile is called while it is dragged.
fn key(m: Meter) -> String {
    format!("{m:?}")
}
pub fn dragged(key: &str) -> Option<Meter> {
    Meter::ALL.iter().copied().find(|m| self::key(*m) == key)
}

fn shown(st: &State) -> &[Meter] {
    if st.cfg.home.meters {
        &st.cfg.home.meter_order
    } else {
        &[]
    }
}
/// The first has a row to itself; the others share the rest, three or two to a row.
fn rows(m: &[Meter]) -> Vec<&[Meter]> {
    let [_, rest @ ..] = m else { return vec![] };
    std::iter::once(&m[..1]).chain(rest.chunks(if rest.len() == 4 { 2 } else { 3 })).collect()
}
pub fn height(st: &State) -> f32 {
    match rows(shown(st)).len() {
        0 => 0.0,
        n => LARGE + (n - 1) as f32 * (SMALL + GAP) + 10.0,
    }
}
/// How much of a row a meter gets.
fn share(m: Meter) -> f32 {
    match m {
        Meter::Spectrum => 1.4,
        Meter::Wave => 1.8,
        Meter::Stereo => 1.2,
        Meter::Loudness => 1.15,
        Meter::Spectrogram => 1.6,
        Meter::Needle => 1.25,
    }
}
fn places(st: &State, mut a: Rect) -> Vec<(Meter, Rect, bool)> {
    let mut out = vec![];
    for (i, row) in rows(shown(st)).into_iter().enumerate() {
        let mut r = a.cut_top(if i == 0 { LARGE } else { SMALL });
        a.cut_top(GAP);
        let whole = r.w - GAP * (row.len() - 1) as f32;
        let all: f32 = row.iter().map(|m| share(*m)).sum();
        for m in row {
            out.push((*m, r.cut_left((whole * share(*m) / all).min(r.w)), i == 0));
            r.cut_left(GAP);
        }
    }
    out
}

pub fn draw(ui: &mut Ui, a: Rect) {
    let c = ui.c;
    for (m, r, large) in places(ui.st, a) {
        ui.p.fill(r, RADIUS, c.card);
        if large {
            ui.text(name(m), rect(r.x + 10.0, r.y + 5.0, 150.0, 16.0), 11.0, 400, c.faint);
        }
        if m == Meter::Spectrum && large {
            let g = graph(r, large);
            for (hz, s) in [(100.0, "100"), (1000.0, "1k"), (10000.0, "10k")] {
                let x = g.x + place(hz) * g.w;
                ui.p.fill(rect(x, g.y, 1.0, g.h), 0.0, c.line);
                ui.center(s, rect(x - 15.0, g.bottom() + 2.0, 30.0, 14.0), 10.0, 400, c.faint);
            }
        }
        let s = ui.spot(r, name(m), RADIUS, Act::None);
        s.tip = (!large).then(|| name(m).into());
        s.drag = Some(key(m));
        if let Some((_, Some(to))) = ui.st.meter_drag {
            if to == m {
                ui.out.ring = Some((r, RADIUS));
            }
        }
        ui.out.meters.push((m, r, large));
    }
}
/// Where the curve goes in a tile.
fn graph(r: Rect, large: bool) -> Rect {
    // The large one has a line of text above and one below.
    let (top, below) = if large { (24.0, 18.0) } else { (9.0, 8.0) };
    rect(r.x + 10.0, r.y + top, r.w - 20.0, r.h - top - below)
}

/// What moves, on the whole of a tile.
pub fn live(p: &Painter, st: &State, m: Meter, large: bool) {
    let (c, r, hues) = (&st.pal, &st.readings, sound_colors(st));
    let a = p.area();
    let text = |s: &str, r: Rect, size: f32, weight: u16, col: Color, align: Align| p.text(s, r, Ui::style(size, weight, col, align));
    match m {
        Meter::Spectrum => {
            let stops: Vec<_> = (0..=8).map(|i| i as f32 / 8.0).map(|t| (t, between(&hues, t))).collect();
            p.graph(graph(a, large), &r.spectrum, 1.6, &stops, 0.42);
            if let Some(hz) = r.tone.filter(|_| large) {
                text(&format!("{} · {hz:.0} Hz", note(hz)), rect(a.right() - 130.0, 5.0, 120.0, 16.0), 11.0, 400, c.dim, Align::Right);
            }
        }
        Meter::Wave => {
            let g = a.inset(10.0, if large { 12.0 } else { 9.0 });
            let n = (g.w / 3.0) as usize;
            for (z, (gain, opaque)) in [(1.15, 1.0), (1.5, 0.85), (2.3, 0.8)].into_iter().enumerate().rev() {
                for i in 0..n {
                    let (from, to) = (i * COLUMNS / n, ((i + 1) * COLUMNS / n).max(i * COLUMNS / n + 1));
                    let top = r.wave[from..to].iter().map(|v| v[z]).fold(0.0, f32::max);
                    // The bass is a line in silence; the others are not there.
                    if z > 0 && top < 0.002 {
                        continue;
                    }
                    let h = ((top * gain).min(1.0).powf(0.8) * g.h).max(2.0);
                    p.fill(rect(g.x + i as f32 * g.w / n as f32, g.cy() - h / 2.0, 2.0, h), 1.0, hues[z].alpha(opaque * fresh(from, r.at)));
                }
            }
            now(p, g, r.at, c.dim);
        }
        Meter::Spectrogram => {
            let g = a.inset(10.0, 9.0);
            let shades: Vec<Color> = (0..ROWS).map(|i| between(&hues, i as f32 / (ROWS - 1) as f32)).collect();
            let mut px = Vec::with_capacity(COLUMNS * ROWS * 4);
            for row in (0..ROWS).rev() {
                for (x, column) in r.past.iter().enumerate() {
                    let v = column[row] as f32 / 255.0;
                    let a = v.powf(1.6).min(1.0) * fresh(x, r.at);
                    let k = shades[row];
                    px.extend([k.b * a, k.g * a, k.r * a, a].map(|v| (v * 255.0).round() as u8));
                }
            }
            p.image_stretched(&Bitmap::new(COLUMNS as u32, ROWS as u32, px), g);
            now(p, g, r.at, c.dim);
        }
        Meter::Stereo => {
            let radius = ((a.w - 20.0) / 2.0).min(a.h - 18.0);
            let (x, y) = (a.cx(), a.bottom() - 8.0);
            p.arc(x, y, radius, 1.0, 0.75, 1.25, c.line);
            p.line((x - radius, y), (x + radius, y), 1.0, c.line);
            for ((reach, opaque), z) in wave::petals(&r.zones).into_iter().zip([2, 1, 0]) {
                let last = (reach.len() - 1) as f32;
                let points: Vec<_> = reach
                    .iter()
                    .enumerate()
                    .map(|(i, v)| {
                        let (sin, cos) = (i as f32 / last * std::f32::consts::PI - std::f32::consts::FRAC_PI_2).sin_cos();
                        (x + sin * v * (radius - 1.0), y - cos * v * (radius - 1.0))
                    })
                    .collect();
                p.polygon(&points, hues[z].alpha(opaque.max(0.6)));
            }
        }
        Meter::Loudness => {
            let loud = r.loudness;
            let s = if loud <= -70.0 { "–".into() } else { format!("−{:.1}", -loud).replace("−-", "+") };
            let s = if smooth_core::i18n::decimal_comma() { s.replace('.', ",") } else { s };
            let size = if large { 28.0 } else { 19.0 };
            let line = rect(10.0, if large { 24.0 } else { 9.0 }, a.w - 20.0, if large { 34.0 } else { 26.0 });
            let w = p.measure(&s, size, 600).ceil() + 1.0;
            text(&s, line, size, 600, c.text, Align::Left);
            if line.w - w > 32.0 {
                text("LUFS", rect(line.x + w + 4.0, line.y + size * 0.19, line.w - w - 4.0, line.h), 10.0, 400, c.faint, Align::Left);
            }
            for (i, (now, held)) in r.peak.into_iter().zip(r.held).enumerate() {
                let bar = rect(10.0, a.bottom() - 20.0 + i as f32 * 7.0, a.w - 20.0, 4.0);
                let at = |db: f32| (db / LEVELS + 1.0).clamp(0.0, 1.0) * bar.w;
                p.fill(bar, 2.0, c.track);
                p.fill(rect(bar.x, bar.y, at(now), bar.h), 2.0, if now > -1.0 { c.bad } else { hues[1] });
                if at(held) > 2.0 {
                    p.fill(rect(bar.x + at(held) - 1.5, bar.y, 1.5, bar.h), 0.0, c.text);
                }
            }
        }
        Meter::Needle => {
            let (x, radius) = (a.cx(), a.h * 1.02);
            let y = a.h * 1.32;
            // As parts of a turn from twelve o'clock.
            let at = |db: f32| ((db - NEEDLE.0) / (NEEDLE.1 - NEEDLE.0) * 2.0 - 1.0).clamp(-1.0, 1.0) * 0.115;
            let spot = |db: f32, far: f32| {
                let (sin, cos) = (at(db) * std::f32::consts::TAU).sin_cos();
                (x + sin * far, y - cos * far)
            };
            // `arc` only goes forward from a place on the circle.
            let arc = |from: f32, to: f32, col: Color| p.arc(x, y, radius, 2.0, 1.0 + at(from), 1.0 + at(to), col);
            arc(NEEDLE.0, -9.5, c.faint);
            arc(-8.7, NEEDLE.1, c.bad);
            for db in [-30.0, -20.0, -14.0, -9.0, -3.0] {
                let (tx, ty) = spot(db, radius + 10.0);
                text(&format!("−{:.0}", -db), rect(tx - 14.0, ty - 7.0, 28.0, 14.0), 10.0, 400, c.faint, Align::Center);
            }
            p.line(spot(r.needle.max(FLOOR), radius * 0.4), spot(r.needle.max(FLOOR), radius - 5.0), 2.0, hues[1]);
        }
    }
}
/// The oldest columns fade before they are written over.
fn fresh(column: usize, now: usize) -> f32 {
    let left = (column + COLUMNS - now) % COLUMNS;
    ((left as f32 + 0.5) / 14.0).min(1.0)
}
fn now(p: &Painter, g: Rect, at: usize, col: Color) {
    p.fill(rect(g.x + at as f32 / COLUMNS as f32 * g.w - 0.5, g.y, 1.0, g.h), 0.0, col);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_is_large_and_the_others_fill_their_rows() {
        let count = |n: usize| rows(&Meter::ALL[..n]).iter().map(|r| r.len()).collect::<Vec<_>>();
        assert_eq!([0, 1, 2, 3, 4, 5, 6].map(count), [vec![], vec![1], vec![1, 1], vec![1, 2], vec![1, 3], vec![1, 2, 2], vec![1, 3, 2]]);
    }
    #[test]
    fn tiles_stay_inside_and_apart() {
        let look = smooth_platform::util::SystemLook { dark: true, transparency: true, animations: true, h24: true, language: "en", accent: None };
        let mut st = State::new(Default::default(), look);
        st.cfg.home.meter_order = Meter::ALL.to_vec();
        let a = rect(18.0, 100.0, 420.0, height(&st));
        let all = places(&st, a);
        assert_eq!(all.len(), 6);
        for (i, (_, r, _)) in all.iter().enumerate() {
            assert!(r.x >= a.x && r.right() <= a.right() + 0.01 && r.bottom() <= a.bottom(), "{r:?}");
            assert!(all[i + 1..].iter().all(|(_, o, _)| o.x >= r.right() || o.y >= r.bottom()));
        }
        st.cfg.home.meters = false;
        assert_eq!((height(&st), places(&st, a).len()), (0.0, 0));
    }
    #[test]
    fn a_dragged_tile_is_known_by_its_name() {
        assert!(Meter::ALL.iter().all(|m| dragged(&key(*m)) == Some(*m)));
        assert_eq!(dragged("notes.exe"), None);
    }
}
