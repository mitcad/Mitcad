// SPDX-License-Identifier: MIT
//! A sketch's texts (`moDimText_c`, mitcad#2930): the string, the font
//! and height its character format gives, where each character's pen
//! stands, and the outlines the file keeps for the characters.
//!
//! A text's record holds, after its class and string (and a character
//! format `utCharFormat_c` with the font's name and the capitals' height
//! in metres, where it has one), four doubles `[width, height, 0, 1.0]`
//! and then its outlines:
//!
//! - a u32 count of contours, a u32 count of pieces per contour, a u32
//!   kind per piece (1 a line, 2 a curve) and a u32 count of points per
//!   piece (2 for a line, an odd number for a curve), then every point as
//!   `x, y, 0` doubles (metres, offsets from the character's pen in the
//!   sketch's own axes, whichever way the text runs);
//! - a u32 (0 or 1), a flag (0 or 1), the count of characters, each
//!   character's pen `x, y, 0` (metres, in the sketch), and each
//!   character's count of contours (they add up to the contours').
//!
//! A curve's points lie on the font's quadratic segments, each sampled at
//! evenly spaced parameters (every point within a micrometre of the
//! quadratic through the first, middle and last of each five, *the private
//! corpus: the 21 parts with texts*), so every two intervals are one
//! quadratic Bezier: through the outer two, its control point twice the
//! middle one less their mean.

use super::archive::{f64_at, find, u32_at};

/// A sketch text as read (metres, sketch coordinates).
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    pub text: String,
    /// The character format's font, where the text has one.
    pub font: Option<String>,
    /// The capitals' height of the character format, where it has one.
    pub height: Option<f64>,
    /// Each character's pen on the baseline.
    pub pens: Vec<[f64; 2]>,
    /// Per character, its contours; per contour, its pieces, each the
    /// control points of a line or a quadratic Bezier, offsets from the pen
    /// in the sketch's axes.
    pub glyphs: Vec<Vec<Contour>>,
    /// The direction the text reads in (model coordinates; the record's
    /// first per-character direction), where it is not zero.
    pub reading: Option<[f64; 3]>,
    /// Whether it reads against its pens: a mirrored text, its outlines
    /// reflected along the pens' direction (set from the sketch's frame,
    /// [`super::sketch::read`]).
    pub mirrored: bool,
    /// Per character, per contour: how many of its pieces each of the
    /// file's curves of it was cut into (a curve's every two sample
    /// intervals one piece; a line one), one side face of a solid made
    /// from it.
    pub edges: Vec<Vec<Vec<usize>>>,
}

/// A glyph's contour: its pieces, each the control points of a line or a
/// quadratic Bezier.
pub type Contour = Vec<Vec<[f64; 2]>>;

impl Text {
    /// The unit direction the characters follow on (from the first pen to
    /// the last; along x for a single character).
    pub fn direction(&self) -> [f64; 2] {
        let (Some(a), Some(b)) = (self.pens.first(), self.pens.last()) else {
            return [1.0, 0.0];
        };
        let d = [b[0] - a[0], b[1] - a[1]];
        let n = d[0].hypot(d[1]);
        if n > 1e-12 {
            [d[0] / n, d[1] / n]
        } else {
            [1.0, 0.0]
        }
    }

    /// How many of its contours are letters' outlines, not counters: those
    /// inside an even number of the character's other contours (by a point
    /// of each, its first).
    pub fn letters(&self) -> usize {
        self.glyphs
            .iter()
            .map(|contours| {
                let polygons: Vec<Vec<[f64; 2]>> = contours
                    .iter()
                    .map(|c| c.iter().flatten().copied().collect())
                    .collect();
                (0..polygons.len())
                    .filter(|&i| {
                        let Some(&p) = polygons[i].first() else {
                            return false;
                        };
                        let around = (0..polygons.len())
                            .filter(|&j| j != i && inside(&polygons[j], p))
                            .count();
                        around % 2 == 0
                    })
                    .count()
            })
            .sum()
    }

    /// Each character's advance to the next pen along the direction; the
    /// last one's to the right of its outline.
    pub fn advances(&self) -> Vec<f64> {
        let dir = self.direction();
        let mut out: Vec<f64> = self
            .pens
            .windows(2)
            .map(|w| (w[1][0] - w[0][0]) * dir[0] + (w[1][1] - w[0][1]) * dir[1])
            .collect();
        if let Some(last) = self.glyphs.last() {
            let right = last
                .iter()
                .flatten()
                .flatten()
                .map(|p| p[0] * dir[0] + p[1] * dir[1])
                .fold(0.0_f64, f64::max);
            out.push(right);
        }
        out
    }
}

/// Whether `p` is inside the polygon of `points` (even-odd).
fn inside(points: &[[f64; 2]], p: [f64; 2]) -> bool {
    let mut odd = false;
    for k in 0..points.len() {
        let (a, b) = (points[k], points[(k + 1) % points.len()]);
        if (a[1] > p[1]) != (b[1] > p[1]) {
            let x = a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            if x > p[0] {
                odd = !odd;
            }
        }
    }
    odd
}

/// The font the part's character formats name most (its configuration
/// stream `Contents/Config-<id>`: each format a font's name, length-prefixed
/// UTF-16, followed by its height, a double between 0 and 1 m): the
/// document's font, which a text without a format of its own is in.
pub fn document_font(config: &[u8]) -> Option<String> {
    let mut counts: Vec<(String, usize)> = Vec::new();
    for (s, end) in strings(config, 0, config.len()) {
        if !f64_at(config, end).is_some_and(|h| h > 1e-5 && h < 1.0) {
            continue;
        }
        match counts.iter_mut().find(|(f, _)| *f == s) {
            Some((_, n)) => *n += 1,
            None => counts.push((s, 1)),
        }
    }
    // The most named; the first of those.
    let most = counts.iter().map(|(_, n)| *n).max()?;
    counts.into_iter().find(|(_, n)| *n == most).map(|(f, _)| f)
}

/// The texts whose outlines lie in `d[start..end]`, in order.
pub fn texts(d: &[u8], start: usize, end: usize) -> Vec<Text> {
    let end = end.min(d.len());
    let one = 1.0_f64.to_le_bytes();
    let mut out = Vec::new();
    // Where the strings of the next text start.
    let mut from = start;
    let mut at = start;
    while let Some(p) = find(&d[..end], &one, at) {
        at = p + 1;
        let k = p + 8;
        let Some(block) = outlines(d, k, end) else {
            continue;
        };
        let after = block.end;
        if let Some(mut text) = named(d, from, p, block.glyphs, block.pens) {
            text.reading = block.reading;
            text.edges = block.edges;
            out.push(text);
        }
        from = after;
        at = after;
    }
    out
}

/// An outlines block.
struct Block {
    /// Per character its contours.
    glyphs: Vec<Vec<Contour>>,
    /// Per character, per contour, the pieces of each of its curves
    /// ([`Text::edges`]).
    edges: Vec<Vec<Vec<usize>>>,
    pens: Vec<[f64; 2]>,
    reading: Option<[f64; 3]>,
    /// Where the block ends.
    end: usize,
}

/// The outlines block from `k` (its contour count).
fn outlines(d: &[u8], k: usize, end: usize) -> Option<Block> {
    let u = |o: usize| (o + 4 <= end).then(|| u32_at(d, o)).flatten();
    let f = |o: usize| (o + 8 <= end).then(|| f64_at(d, o)).flatten();
    let n = u(k)? as usize;
    if !(1..=5000).contains(&n) {
        return None;
    }
    let counts: Vec<usize> = (0..n)
        .map(|i| u(k + 4 * (1 + i)).map(|c| c as usize))
        .collect::<Option<_>>()?;
    if !counts.iter().all(|c| (1..=500).contains(c)) {
        return None;
    }
    let total: usize = counts.iter().sum();
    let mut o = k + 4 * (1 + n);
    let kinds: Vec<u32> = (0..total).map(|i| u(o + 4 * i)).collect::<Option<_>>()?;
    o += 4 * total;
    let sizes: Vec<usize> = (0..total)
        .map(|i| u(o + 4 * i).map(|s| s as usize))
        .collect::<Option<_>>()?;
    o += 4 * total;
    let fits = kinds.iter().zip(&sizes).all(|(&kind, &size)| match kind {
        1 => size == 2,
        2 => size >= 3 && size % 2 == 1,
        _ => false,
    });
    if !fits {
        return None;
    }
    // The contours' pieces as control points, and how many pieces each
    // curve gives.
    let mut contours: Vec<Contour> = Vec::with_capacity(n);
    let mut edges: Vec<Vec<usize>> = Vec::with_capacity(n);
    let mut piece = 0;
    for &count in &counts {
        let mut pieces = Vec::new();
        let mut cut = Vec::with_capacity(count);
        for _ in 0..count {
            let before = pieces.len();
            let mut pts = Vec::with_capacity(sizes[piece]);
            for _ in 0..sizes[piece] {
                if f(o + 16)? != 0.0 {
                    return None;
                }
                pts.push([f(o)?, f(o + 8)?]);
                o += 24;
            }
            if kinds[piece] == 1 {
                pieces.push(pts);
            } else if let Some(line) = straight(&pts) {
                pieces.push(line);
            } else {
                pieces.extend(quadratics(&pts));
            }
            cut.push(pieces.len() - before);
            piece += 1;
        }
        contours.push(pieces);
        edges.push(cut);
    }
    // A u32 0 or 1, a flag, the characters' count and pens.
    if !matches!(u(o)?, 0 | 1) || !matches!(u(o + 4)?, 0 | 1) {
        return None;
    }
    let chars = u(o + 8)? as usize;
    if !(1..=2000).contains(&chars) {
        return None;
    }
    o += 12;
    let pens: Vec<[f64; 2]> = (0..chars)
        .map(|i| Some([f(o + 24 * i)?, f(o + 24 * i + 8)?]))
        .collect::<Option<_>>()?;
    o += 24 * chars;
    let per: Vec<usize> = (0..chars)
        .map(|i| u(o + 4 * i).map(|c| c as usize))
        .collect::<Option<_>>()?;
    if per.iter().sum::<usize>() != n {
        return None;
    }
    o += 4 * chars;
    // 8 bytes, then each character's direction `x, y, z` (model
    // coordinates): the first one's, where it is a direction.
    let reading = (|| {
        let r = [f(o + 8)?, f(o + 16)?, f(o + 24)?];
        let n = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
        ((n - 1.0).abs() < 1e-6).then_some(r)
    })();
    let mut glyphs = Vec::with_capacity(chars);
    let mut cuts = Vec::with_capacity(chars);
    let mut rest = contours.into_iter();
    let mut rest_edges = edges.into_iter();
    for c in per {
        glyphs.push(rest.by_ref().take(c).collect());
        cuts.push(rest_edges.by_ref().take(c).collect());
    }
    Some(Block {
        glyphs,
        edges: cuts,
        pens,
        reading,
        end: o,
    })
}

/// A curve whose points all lie on the straight line from its first to
/// its last, in order along it (each within a micrometre of it, as the
/// samples lie on the font's segments; m): that
/// line. The file's body has a plane there (a wheel's engraved letters:
/// their straight sides read as curves, each one quadratic per two
/// intervals, which made a face of a curve's extrusion where the stored
/// letters have a plane, mitcad#2930).
fn straight(pts: &[[f64; 2]]) -> Option<Vec<[f64; 2]>> {
    let (first, last) = (*pts.first()?, *pts.last()?);
    let d = [last[0] - first[0], last[1] - first[1]];
    let length = d[0].hypot(d[1]);
    if pts.len() < 2 || length <= 1e-9 {
        return None;
    }
    let mut along = 0.0;
    for p in pts {
        let v = [p[0] - first[0], p[1] - first[1]];
        let off = (v[0] * d[1] - v[1] * d[0]).abs() / length;
        let at = (v[0] * d[0] + v[1] * d[1]) / length;
        if off > 1e-6 || at < along - 1e-6 || at > length + 1e-6 {
            return None;
        }
        along = at;
    }
    Some(vec![first, last])
}

/// How far a join of two of a curve's quadratics may move to meet the
/// next one tangentially (m): the import's geometric tolerance.
const SMOOTH_JOIN: f64 = 1e-5;

/// A curve's points (an odd count, on the curve at evenly spaced
/// parameters of quadratic segments) as quadratic Beziers, one per two
/// intervals. The file's curve is one smooth curve (one side face of a
/// solid made from it): where moving the joint of two of the quadratics
/// by at most [`SMOOTH_JOIN`] makes them meet tangentially (the samples
/// lie within a micrometre of the font's quadratics, so their joins turn
/// by up to 0.03 rad, *a part of the private corpus' with texts: 225
/// joins, moved by 4 µm at most*), the joint is put on the line of the
/// control points beside it, dividing it as those points' distances from
/// it do.
fn quadratics(pts: &[[f64; 2]]) -> Vec<Vec<[f64; 2]>> {
    let mut out: Vec<Vec<[f64; 2]>> = pts
        .windows(3)
        .step_by(2)
        .map(|w| {
            let c = [
                2.0 * w[1][0] - (w[0][0] + w[2][0]) / 2.0,
                2.0 * w[1][1] - (w[0][1] + w[2][1]) / 2.0,
            ];
            vec![w[0], c, w[2]]
        })
        .collect();
    let dist = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    for i in 1..out.len() {
        let (before, joint, after) = (out[i - 1][1], out[i][0], out[i][1]);
        let (lb, la) = (dist(joint, before), dist(after, joint));
        if lb <= 0.0 || la <= 0.0 {
            continue;
        }
        let s = lb / (lb + la);
        let on = [
            before[0] + s * (after[0] - before[0]),
            before[1] + s * (after[1] - before[1]),
        ];
        let forward = (joint[0] - before[0]) * (after[0] - joint[0])
            + (joint[1] - before[1]) * (after[1] - joint[1])
            > 0.0;
        if forward && dist(on, joint) <= SMOOTH_JOIN {
            out[i - 1][2] = on;
            out[i][0] = on;
        }
    }
    out
}

/// The length-prefixed UTF-16 strings (`ff fe ff`, a u8 count, the
/// characters) in `d[from..to]`, with where each ends.
fn strings(d: &[u8], from: usize, to: usize) -> Vec<(String, usize)> {
    let mut out = Vec::new();
    let mut at = from;
    while let Some(p) = find(&d[..to], &[0xff, 0xfe, 0xff], at) {
        at = p + 1;
        let Some(&count) = d.get(p + 3) else {
            break;
        };
        let s0 = p + 4;
        let s1 = s0 + 2 * usize::from(count);
        if count == 0 || s1 > to {
            continue;
        }
        let units: Vec<u16> = d[s0..s1]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .collect();
        if let Ok(s) = String::from_utf16(&units)
            && !s.chars().any(char::is_control)
        {
            out.push((s, s1));
            at = s1;
        }
    }
    out
}

/// The text the outlines before `to` are of: its string, the last one in
/// `d[from..to]` with as many characters as pens (before the font's
/// name), and its character format: the font's name, the string right
/// before the height (a double between 0 and 1 m).
fn named(
    d: &[u8],
    from: usize,
    to: usize,
    glyphs: Vec<Vec<Contour>>,
    pens: Vec<[f64; 2]>,
) -> Option<Text> {
    let found = strings(d, from, to);
    let (font, height, before) = match found.last() {
        Some((s, end))
            if f64_at(d, *end).is_some_and(|h| h > 1e-6 && h < 1.0)
                && s.chars().count() != pens.len() =>
        {
            (Some(s.clone()), f64_at(d, *end), found.len() - 1)
        }
        _ => (None, None, found.len()),
    };
    let text = found[..before]
        .iter()
        .rev()
        .find(|(s, _)| s.chars().count() == pens.len())?
        .0
        .clone();
    Some(Text {
        text,
        font,
        height,
        pens,
        glyphs,
        reading: None,
        mirrored: false,
        edges: Vec::new(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A text record's bytes: the string, a character format with its
    /// font and height, the sizes, and the outlines of `contours` (per
    /// character: its contours, each a list of pieces `(kind, points)`)
    /// with the pens.
    #[allow(clippy::type_complexity)]
    fn record(
        text: &str,
        font: Option<(&str, f64)>,
        contours: &[Vec<Vec<(u32, Vec<[f64; 2]>)>>],
        pens: &[[f64; 2]],
    ) -> Vec<u8> {
        let mut d = vec![0u8; 16];
        let string = |d: &mut Vec<u8>, s: &str| {
            d.extend_from_slice(&[0xff, 0xfe, 0xff, s.encode_utf16().count() as u8]);
            for u in s.encode_utf16() {
                d.extend_from_slice(&u.to_le_bytes());
            }
        };
        string(&mut d, text);
        d.extend_from_slice(&[0; 34]);
        if let Some((name, height)) = font {
            string(&mut d, name);
            d.extend_from_slice(&height.to_le_bytes());
            d.extend_from_slice(&[0; 40]);
        }
        for v in [0.05, 0.01, 0.0, 1.0] {
            d.extend_from_slice(&f64::to_le_bytes(v));
        }
        let all: Vec<&Vec<(u32, Vec<[f64; 2]>)>> = contours.iter().flatten().collect();
        let u = |d: &mut Vec<u8>, v: u32| d.extend_from_slice(&v.to_le_bytes());
        u(&mut d, all.len() as u32);
        for c in &all {
            u(&mut d, c.len() as u32);
        }
        for c in &all {
            for (kind, _) in c.iter() {
                u(&mut d, *kind);
            }
        }
        for c in &all {
            for (_, pts) in c.iter() {
                u(&mut d, pts.len() as u32);
            }
        }
        for c in &all {
            for (_, pts) in c.iter() {
                for p in pts {
                    for v in [p[0], p[1], 0.0] {
                        d.extend_from_slice(&v.to_le_bytes());
                    }
                }
            }
        }
        u(&mut d, 0);
        u(&mut d, 1);
        u(&mut d, pens.len() as u32);
        for p in pens {
            for v in [p[0], p[1], 0.0] {
                d.extend_from_slice(&v.to_le_bytes());
            }
        }
        for c in contours {
            u(&mut d, c.len() as u32);
        }
        // 8 bytes, then each character's direction (here along -x).
        d.extend_from_slice(&[0; 8]);
        for _ in pens {
            for v in [-1.0_f64, 0.0, 0.0] {
                d.extend_from_slice(&v.to_le_bytes());
            }
        }
        d
    }

    /// Two characters: an "L" of two lines and a contour of a line and a
    /// curve sampled on a quadratic at t = 0, 1/4, 1/2, 3/4, 1; a font
    /// and a height of 10 mm. The string is the text's, not the font's;
    /// the curve comes back as two quadratics on the same curve, the
    /// advance is the pens' distance.
    #[test]
    fn a_text_s_string_font_pens_and_outlines() {
        let q = |t: f64| {
            let (p0, c, p2) = ([0.0, 0.0], [0.002, 0.004], [0.004, 0.0]);
            let s = 1.0 - t;
            [
                s * s * p0[0] + 2.0 * s * t * c[0] + t * t * p2[0],
                s * s * p0[1] + 2.0 * s * t * c[1] + t * t * p2[1],
            ]
        };
        let l = vec![vec![
            (1, vec![[0.0, 0.007], [0.0, 0.0]]),
            (1, vec![[0.0, 0.0], [0.004, 0.0]]),
        ]];
        let arch = vec![vec![
            (1, vec![[0.004, 0.0], [0.0, 0.0]]),
            (2, vec![q(0.0), q(0.25), q(0.5), q(0.75), q(1.0)]),
        ]];
        let d = record(
            "LA",
            Some(("Arial", 0.01)),
            &[l, arch],
            &[[0.01, 0.02], [0.016, 0.02]],
        );
        let found = texts(&d, 0, d.len());
        let [t] = &found[..] else {
            panic!("{found:?}");
        };
        assert_eq!(t.text, "LA");
        assert_eq!(t.font.as_deref(), Some("Arial"));
        assert_eq!(t.height, Some(0.01));
        assert_eq!(t.pens, vec![[0.01, 0.02], [0.016, 0.02]]);
        assert_eq!(t.glyphs.len(), 2);
        assert_eq!(t.glyphs[0][0].len(), 2);
        // The curve: two quadratics whose control points give the curve.
        let pieces = &t.glyphs[1][0];
        assert_eq!(pieces.len(), 3);
        let near =
            |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12;
        // The first half of the quadratic: from q(0) by its control point
        // (half way to the original control point) to q(1/2).
        assert!(
            near(pieces[1][0], q(0.0)) && near(pieces[1][2], q(0.5)),
            "{pieces:?}"
        );
        assert!(near(pieces[1][1], [0.001, 0.002]), "{pieces:?}");
        assert!(near(pieces[2][1], [0.003, 0.002]), "{pieces:?}");
        assert!((t.advances()[0] - 0.006).abs() < 1e-12);
        assert_eq!(t.direction(), [1.0, 0.0]);
        assert_eq!(t.letters(), 2);
        assert_eq!(t.reading, Some([-1.0, 0.0, 0.0]));
        // Each of the file's curves one edge: the L's two lines one piece
        // each; the arch's line one, its curve two.
        assert_eq!(t.edges, vec![vec![vec![1, 1]], vec![vec![1, 2]]]);
    }

    /// A curve's quadratics whose joint lies a micrometre off the line of
    /// the control points beside it (the samples' rounding) meet
    /// tangentially once it is moved onto it; a joint where the curve
    /// turns (a millimetre off) stays.
    #[test]
    fn a_curve_s_quadratics_meet_tangentially() {
        // The arch of [0, 0], [2, 4], [4, 0] mm sampled at quarters, its
        // middle sample a micrometre up.
        let q = |t: f64| {
            let s = 1.0 - t;
            [0.004 * t, 2.0 * s * t * 0.004]
        };
        let lifted = |dy: f64| {
            let m = q(0.5);
            vec![q(0.0), q(0.25), [m[0], m[1] + dy], q(0.75), q(1.0)]
        };
        let tangent = |p: &[Vec<[f64; 2]>]| {
            let (a, j, b) = (p[0][1], p[0][2], p[1][1]);
            assert_eq!(p[0][2], p[1][0]);
            ((j[0] - a[0]) * (b[1] - j[1]) - (j[1] - a[1]) * (b[0] - j[0])).abs() < 1e-15
        };
        let smooth = quadratics(&lifted(1e-6));
        assert!(tangent(&smooth), "{smooth:?}");
        assert!((smooth[0][2][1] - q(0.5)[1]).abs() < 2e-6, "{smooth:?}");
        let turned = quadratics(&lifted(1e-3));
        assert!(!tangent(&turned), "{turned:?}");
        assert_eq!(turned[0][2], lifted(1e-3)[2]);
    }

    /// Without a character format the text has no font or height; a
    /// string of the pens' count before it (a sketch's name) is passed
    /// over for the last one.
    #[test]
    fn a_text_without_a_character_format() {
        let dot = vec![vec![
            (1, vec![[0.0, 0.0], [0.001, 0.0]]),
            (1, vec![[0.001, 0.0], [0.0, 0.0]]),
        ]];
        let mut d = Vec::new();
        d.extend_from_slice(&[0xff, 0xfe, 0xff, 1, b'S', 0]);
        d.extend(record("x", None, &[dot], &[[0.0, 0.0]]));
        let found = texts(&d, 0, d.len());
        let [t] = &found[..] else {
            panic!("{found:?}");
        };
        assert_eq!(t.text, "x");
        assert_eq!(t.font, None);
        assert_eq!(t.height, None);
    }

    /// The document's font: the one its formats name most, each name
    /// followed by a height.
    #[test]
    fn the_document_s_font_is_the_one_its_formats_name_most() {
        let mut d = Vec::new();
        let format = |d: &mut Vec<u8>, name: &str, height: f64| {
            d.extend_from_slice(&[0xff, 0xfe, 0xff, name.encode_utf16().count() as u8]);
            for u in name.encode_utf16() {
                d.extend_from_slice(&u.to_le_bytes());
            }
            d.extend_from_slice(&height.to_le_bytes());
            d.extend_from_slice(&[0; 8]);
        };
        format(&mut d, "Arial", 0.005);
        format(&mut d, "Century Gothic", 0.0035);
        format(&mut d, "Century Gothic", 0.0035);
        // A name without a height after it is no format.
        d.extend_from_slice(&[0xff, 0xfe, 0xff, 1, b'x', 0, 0, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(document_font(&d).as_deref(), Some("Century Gothic"));
        assert_eq!(document_font(&[]), None);
    }

    /// An "o": its outline and its counter inside it, one letter.
    #[test]
    fn a_counter_is_not_a_letter() {
        let square = |a: f64, b: f64| {
            vec![
                vec![[a, a], [b, a]],
                vec![[b, a], [b, b]],
                vec![[b, b], [a, b]],
                vec![[a, b], [a, a]],
            ]
        };
        let t = Text {
            text: "o".into(),
            font: None,
            height: None,
            pens: vec![[0.0, 0.0]],
            glyphs: vec![vec![square(0.0, 0.004), square(0.001, 0.003)]],
            reading: None,
            mirrored: false,
            edges: Vec::new(),
        };
        assert_eq!(t.letters(), 1);
    }

    /// A curve's samples on a straight line (a letter's straight side read
    /// as a curve), each within a micrometre of it, give one line, from its
    /// first point to its last; a bent one (10 µm off), or one going back
    /// along the line, quadratics.
    #[test]
    fn a_straight_curve_is_one_line() {
        let pts: Vec<[f64; 2]> = (0..5)
            .map(|k| [0.001 * f64::from(k), 0.002 * f64::from(k)])
            .collect();
        assert_eq!(straight(&pts), Some(vec![[0.0, 0.0], [0.004, 0.008]]));
        let mut bent = pts.clone();
        bent[2][0] += 1e-5;
        assert_eq!(straight(&bent), None);
        assert_eq!(quadratics(&bent).len(), 2);
        // Within a micrometre of it (the samples' precision): the line.
        let mut near = pts.clone();
        near[2][0] += 4e-7;
        assert_eq!(straight(&near), Some(vec![[0.0, 0.0], [0.004, 0.008]]));
        let mut back = pts.clone();
        back.swap(1, 2);
        assert_eq!(straight(&back), None);
        assert_eq!(straight(&[[0.0, 0.0], [0.0, 0.0], [0.0, 0.0]]), None);
    }
}
