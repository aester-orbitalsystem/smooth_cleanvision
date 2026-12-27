//! Colours: the accent taken from the wallpaper and the palettes built from it.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

pub const fn rgb(hex: u32) -> Color {
    Color { r: ((hex >> 16) & 255) as f32 / 255.0, g: ((hex >> 8) & 255) as f32 / 255.0, b: (hex & 255) as f32 / 255.0, a: 1.0 }
}

impl Color {
    pub const WHITE: Color = rgb(0xffffff);
    pub const BLACK: Color = rgb(0);
    pub const fn alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }
    pub fn mix(self, o: Color, t: f32) -> Color {
        let m = |a: f32, b: f32| a + (b - a) * t;
        Color { r: m(self.r, o.r), g: m(self.g, o.g), b: m(self.b, o.b), a: m(self.a, o.a) }
    }
    pub fn luminance(self) -> f32 {
        let f = |c: f32| if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) };
        0.2126 * f(self.r) + 0.7152 * f(self.g) + 0.0722 * f(self.b)
    }
    pub fn contrast(self, o: Color) -> f32 {
        let (a, b) = (self.luminance(), o.luminance());
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }
    pub fn hsl(self) -> (f32, f32, f32) {
        let (mx, mn) = (self.r.max(self.g).max(self.b), self.r.min(self.g).min(self.b));
        let (l, d) = ((mx + mn) / 2.0, mx - mn);
        if d < 1e-5 {
            return (0.0, 0.0, l);
        }
        let s = d / (1.0 - (2.0 * l - 1.0).abs()).max(1e-5);
        let h = if mx == self.r {
            ((self.g - self.b) / d).rem_euclid(6.0)
        } else if mx == self.g {
            (self.b - self.r) / d + 2.0
        } else {
            (self.r - self.g) / d + 4.0
        };
        (h * 60.0, s.min(1.0), l)
    }
    pub fn from_hsl(h: f32, s: f32, l: f32) -> Color {
        let c = (1.0 - (2.0 * l - 1.0).abs()) * s;
        let hp = h.rem_euclid(360.0) / 60.0;
        let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
        let (r, g, b) = match hp as u32 {
            0 => (c, x, 0.0),
            1 => (x, c, 0.0),
            2 => (0.0, c, x),
            3 => (0.0, x, c),
            4 => (x, 0.0, c),
            _ => (c, 0.0, x),
        };
        let m = l - c / 2.0;
        Color { r: r + m, g: g + m, b: b + m, a: 1.0 }
    }
    pub fn hex(self) -> String {
        let q = |v: f32| (v.clamp(0.0, 1.0) * 255.0).round() as u8;
        format!("#{:02x}{:02x}{:02x}", q(self.r), q(self.g), q(self.b))
    }
    pub fn parse(s: &str) -> Option<Color> {
        let h = s.trim().trim_start_matches('#');
        (h.len() == 6).then(|| u32::from_str_radix(h, 16).ok()).flatten().map(rgb)
    }
}

/// The hue covering the most of an image, weighted towards colours that read as colours.
/// `None` for a grey image.
pub fn accent(rgba: &[u8]) -> Option<Color> {
    let mut w = [0f32; 36];
    let mut sum = [(0f32, 0f32, 0f32); 36];
    let mut n = 0f32;
    for p in rgba.as_chunks::<4>().0.iter().filter(|p| p[3] > 128) {
        let c = Color { r: p[0] as f32 / 255.0, g: p[1] as f32 / 255.0, b: p[2] as f32 / 255.0, a: 1.0 };
        let (h, s, l) = c.hsl();
        n += 1.0;
        let k = s * (1.0 - (2.0 * l - 1.0).abs()).powf(0.7);
        if k < 0.06 {
            continue;
        }
        let i = (h / 10.0) as usize % 36;
        w[i] += k;
        sum[i].0 += c.r * k;
        sum[i].1 += c.g * k;
        sum[i].2 += c.b * k;
    }
    let smooth = |i: usize| w[i] + 0.6 * (w[(i + 1) % 36] + w[(i + 35) % 36]);
    let i = (0..36).max_by(|&a, &b| smooth(a).total_cmp(&smooth(b)))?;
    if w[i] < n * 0.004 || w[i] == 0.0 {
        return None;
    }
    let c = Color { r: sum[i].0 / w[i], g: sum[i].1 / w[i], b: sum[i].2 / w[i], a: 1.0 };
    Some(vivid(c))
}

/// How a colour looks: lightness, and its place between green and red, blue and yellow (Oklab).
fn looks([r, g, b]: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = [r, g, b].map(|v| if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) });
    let l = (0.412_221_46 * r + 0.536_332_55 * g + 0.051_445_995 * b).cbrt();
    let m = (0.211_903_5 * r + 0.680_699_5 * g + 0.107_396_96 * b).cbrt();
    let s = (0.088_302_46 * r + 0.281_718_85 * g + 0.629_978_7 * b).cbrt();
    [0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s, 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s, 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s]
}
/// Three colours of an image: its dark, its middle and its light ones, each light enough to be seen on dark glass. An
/// image of nearly one colour gives its shades. `None` for a grey one.
pub fn hues(rgba: &[u8]) -> Option<[Color; 3]> {
    struct Dot {
        col: [f32; 3],
        looks: [f32; 3],
        weight: f32,
    }
    let all = rgba.as_chunks::<4>().0;
    // A few thousand are plenty.
    let dots: Vec<Dot> = all
        .iter()
        .step_by((all.len() / 4096).max(1))
        .filter(|p| p[3] > 128)
        .filter_map(|p| {
            let col = [0, 1, 2].map(|i| p[i] as f32 / 255.0);
            let [l, a, b] = looks(col);
            // What is colourful counts more, and light and dark tell two colours apart less than their hue.
            (a.hypot(b) > 0.03).then(|| Dot { col, looks: [l * 0.6, a * 1.6, b * 1.6], weight: a.hypot(b) })
        })
        .collect();
    if dots.len() < 1 + all.len().min(4096) / 200 {
        return None;
    }
    let far = |a: &[f32; 3], b: &[f32; 3]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
    let pick = |f: &dyn Fn(&Dot) -> f32| dots.iter().max_by(|a, b| f(a).total_cmp(&f(b))).map(|d| d.looks);
    // Begin with the most colourful dot and those least like it, then let three groups settle.
    let mut mids = vec![pick(&|d| d.weight)?];
    while mids.len() < 3 {
        mids.push(pick(&|d| d.weight * mids.iter().map(|m| far(&d.looks, m)).fold(f32::MAX, f32::min))?);
    }
    let mut groups = [([0f32; 3], [0f32; 3], 0f32); 3];
    for _ in 0..12 {
        groups = Default::default();
        for d in &dots {
            let i = (0..3).min_by(|a, b| far(&d.looks, &mids[*a]).total_cmp(&far(&d.looks, &mids[*b]))).unwrap_or(0);
            let g = &mut groups[i];
            for k in 0..3 {
                g.0[k] += d.looks[k] * d.weight;
                g.1[k] += d.col[k] * d.weight;
            }
            g.2 += d.weight;
        }
        for (m, g) in mids.iter_mut().zip(&mut groups) {
            if g.2 > 0.0 {
                (g.0, g.1) = (g.0.map(|v| v / g.2), g.1.map(|v| v / g.2));
                *m = g.0;
            } else {
                // A flat picture has fewer than three colours.
                g.0 = *m;
                g.1 = dots.iter().min_by(|a, b| far(&a.looks, m).total_cmp(&far(&b.looks, m)))?.col;
            }
        }
    }
    groups.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    let hsl = |[r, g, b]: [f32; 3]| Color { r, g, b, a: 1.0 }.hsl();
    let mut out = groups.map(|g| hsl(g.1));
    let mid = out[1].0;
    let turn = |h: f32| (h - mid + 540.0).rem_euclid(360.0) - 180.0;
    let off = out.map(|c| turn(c.0));
    if off.iter().copied().fold(f32::MIN, f32::max) - off.iter().copied().fold(f32::MAX, f32::min) < 40.0 {
        // Nearly one colour: its rarest shades on both sides make the difference, a little further apart than they are.
        let mut turns: Vec<(f32, f32)> = dots.iter().map(|d| (turn(hsl(d.col).0), d.weight)).filter(|t| t.0.abs() < 60.0).collect();
        turns.sort_by(|a, b| a.0.total_cmp(&b.0));
        let whole: f32 = turns.iter().map(|t| t.1).sum();
        let at = |q: f32| {
            let mut sum = 0.0;
            turns.iter().find(|t| {
                sum += t.1;
                sum >= q * whole
            })
        };
        let (mut a, mut b) = (at(0.03).map_or(0.0, |t| t.0), at(0.97).map_or(0.0, |t| t.0));
        if off[0] > off[2] {
            std::mem::swap(&mut a, &mut b);
        }
        let wide = (50.0 / ((a - b).abs() + 1.0)).clamp(1.0, 1.6);
        (out[0].0, out[2].0) = (mid + a * wide, mid + b * wide);
    }
    Some([0, 1, 2].map(|i| Color::from_hsl(out[i].0.rem_euclid(360.0), out[i].1.clamp(0.68, 0.95), [0.57, 0.7, 0.82][i])))
}
/// A place on the way from the first of three colours over the second to the third, without a step or a muddy middle.
pub fn between(c: &[Color; 3], t: f32) -> Color {
    let t = t.clamp(0.0, 1.0) * 2.0;
    let (a, b, f) = if t < 1.0 { (c[0], c[1], t) } else { (c[1], c[2], t - 1.0) };
    let mix = |a: f32, b: f32| (a * a * (1.0 - f) + b * b * f).sqrt();
    Color { r: mix(a.r, b.r), g: mix(a.g, b.g), b: mix(a.b, b.b), a: a.a + (b.a - a.a) * f }
}

/// Same hue, in the range where it works as an accent on dark and light glass.
pub fn vivid(c: Color) -> Color {
    let (h, s, l) = c.hsl();
    readable(Color::from_hsl(h, s.clamp(0.55, 0.85), l.clamp(0.58, 0.68)))
}
/// Same colour, only lighter where it would be lost on dark glass. A grey one stays grey.
pub fn readable(mut out: Color) -> Color {
    // Blues and violets look darker than their lightness says.
    for _ in 0..8 {
        if out.contrast(rgb(0x131318)) >= 5.0 {
            break;
        }
        out = out.mix(Color::WHITE, 0.08);
    }
    out
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub dark: bool,
    pub text: Color,
    pub dim: Color,
    pub faint: Color,
    pub card: Color,
    /// Buttons and the empty part of sliders, rings and switches.
    pub track: Color,
    /// What fields and pickers sit in, and what lies on top there: the chosen item.
    pub well: Color,
    pub raised: Color,
    /// Under the pointer.
    pub glow: Color,
    pub line: Color,
    pub accent: Color,
    pub on_accent: Color,
    /// Glass tint, top and bottom.
    pub tint: (Color, Color),
    /// The opaque fallback when Windows' transparency effects are off.
    pub solid: Color,
    pub rim: Color,
    pub good: Color,
    pub warn: Color,
    pub bad: Color,
}

impl Palette {
    pub fn new(dark: bool, accent: Color, strength: f32) -> Self {
        let (h, _, _) = accent.hsl();
        let strength = strength.clamp(0.3, 0.95);
        let on_accent = if accent.contrast(rgb(0x101014)) >= accent.contrast(Color::WHITE) { rgb(0x101014) } else { Color::WHITE };
        if dark {
            let base = Color::from_hsl(h, 0.16, 0.075);
            let deep = Color::from_hsl(h, 0.20, 0.055);
            Self {
                dark,
                text: rgb(0xf6f6f8),
                dim: Color::WHITE.alpha(0.66),
                faint: Color::WHITE.alpha(0.42),
                card: Color::WHITE.alpha(0.065),
                track: Color::WHITE.alpha(0.12),
                well: Color::WHITE.alpha(0.065),
                raised: Color::WHITE.alpha(0.17),
                glow: Color::WHITE.alpha(0.065),
                line: Color::WHITE.alpha(0.09),
                accent,
                on_accent,
                tint: (base.alpha(strength), deep.alpha((strength + 0.08).min(0.97))),
                solid: Color::from_hsl(h, 0.10, 0.09),
                rim: Color::WHITE.alpha(0.16),
                good: rgb(0x4ade80),
                warn: rgb(0xfbbf24),
                bad: rgb(0xf87171),
            }
        } else {
            // White glass needs more body than black, or a dark wallpaper makes it look dirty.
            let strength = 1.0 - (1.0 - strength) * 0.62;
            let base = Color::from_hsl(h, 0.30, 0.97);
            let mut accent = accent;
            while accent.contrast(Color::WHITE) < 4.5 {
                accent = accent.mix(Color::BLACK, 0.06);
            }
            Self {
                dark,
                text: rgb(0x16161a),
                dim: Color::BLACK.alpha(0.62),
                faint: Color::BLACK.alpha(0.44),
                card: Color::WHITE.alpha(0.46),
                track: Color::BLACK.alpha(0.08),
                well: Color::BLACK.alpha(0.055),
                raised: Color::WHITE.alpha(0.88),
                glow: Color::BLACK.alpha(0.045),
                line: Color::BLACK.alpha(0.08),
                accent,
                on_accent: Color::WHITE,
                tint: (base.alpha(strength), base.mix(Color::from_hsl(h, 0.35, 0.9), 0.6).alpha((strength + 0.06).min(0.97))),
                solid: Color::from_hsl(h, 0.16, 0.95),
                rim: Color::WHITE.alpha(0.7),
                good: rgb(0x16a34a),
                warn: rgb(0xb45309),
                bad: rgb(0xdc2626),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hsl_round_trip() {
        for c in [0x336699, 0xffcc00, 0x10ff80, 0x7f7f7f, 0xd76689] {
            let (h, s, l) = rgb(c).hsl();
            assert_eq!(Color::from_hsl(h, s, l).hex(), rgb(c).hex());
        }
    }
    #[test]
    fn a_dull_colour_becomes_readable_and_keeps_its_hue() {
        let c = readable(rgb(0x7b797d));
        assert!(c.contrast(rgb(0x131318)) >= 5.0);
        assert!(c.hsl().1 < 0.1, "grey stays grey");
        assert_eq!(readable(Color::WHITE), Color::WHITE);
    }
    #[test]
    fn accent_follows_the_image() {
        let img = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let mut px = img(0x808080, 600);
        px.extend(img(0xd05070, 300));
        px.extend(img(0x3060c0, 100));
        let (h, ..) = accent(&px).unwrap().hsl();
        assert!(!(20.0..=330.0).contains(&h), "{h}");
        assert_eq!(accent(&img(0x404040, 100)), None);
        assert_eq!(accent(&[]), None);
    }
    #[test]
    fn hues_go_from_the_dark_to_the_light_colours_of_the_image() {
        let img = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let near = |c: Color, hue: f32| ((c.hsl().0 - hue + 540.0).rem_euclid(360.0) - 180.0).abs() < 12.0;
        // Light first, so that the order comes from the colours; the grey has no say.
        let px = [img(0xffe08a, 200), img(0x808080, 900), img(0xc2336b, 300), img(0x2b1658, 400)].concat();
        let c = hues(&px).unwrap();
        assert!(near(c[0], 259.0) && near(c[1], 336.0) && near(c[2], 44.0), "{:?}", c.map(|c| c.hsl()));
        assert!(c[0].hsl().2 < c[1].hsl().2 && c[1].hsl().2 < c[2].hsl().2);
        assert_eq!(hues(&img(0x404040, 500)), None);
        assert_eq!(hues(&[]), None);
    }
    #[test]
    fn an_image_of_one_colour_still_gives_three_shades() {
        let img = |hex: u32, n: usize| [(hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 255].repeat(n);
        let c = hues(&img(0x3060c0, 500)).unwrap();
        assert!(c.iter().all(|c| (c.hsl().0 - 220.0).abs() < 2.0), "{:?}", c.map(|c| c.hsl()));
        assert!(c[0] != c[1] && c[1] != c[2]);
        // Dark indigo and pale ice blue: the shades stay in that order.
        let c = hues(&[img(0x14123a, 500), img(0x7fa0f0, 300), img(0xbfe6f2, 200)].concat()).unwrap();
        assert!(c[0].hsl().0 > c[1].hsl().0 && c[1].hsl().0 > c[2].hsl().0, "{:?}", c.map(|c| c.hsl()));
    }
    #[test]
    fn colours_blend_without_a_step() {
        let c = [rgb(0x4c47dc), rgb(0x7e9ae7), rgb(0xb2d8f0)];
        assert_eq!([0.0, 0.5, 1.0].map(|t| between(&c, t).hex()), c.map(|c| c.hex()));
        for i in 0..100 {
            let (a, b) = (between(&c, i as f32 / 100.0), between(&c, (i + 1) as f32 / 100.0));
            assert!((a.r - b.r).abs().max((a.g - b.g).abs()).max((a.b - b.b).abs()) < 0.02);
        }
    }
    #[test]
    fn text_is_readable_on_every_accent() {
        for h in (0..360).step_by(15) {
            for dark in [true, false] {
                let p = Palette::new(dark, vivid(Color::from_hsl(h as f32, 0.9, 0.4)), 0.7);
                assert!(p.text.contrast(p.solid) > 7.0);
                assert!(p.on_accent.contrast(p.accent) > 3.0, "hue {h} dark {dark}: {}", p.on_accent.contrast(p.accent));
            }
        }
    }
}
