// SPDX-License-Identifier: MIT
//! The offsets of a feature stream's sketch's own curves (kind 47) that
//! keep no chains of segment ids, named by the points their loop data
//! stores (mitcad#5509).
//!
//! An offset's data keeps, before its profile data (`sgPGMProfileData_c`,
//! `sgPGMLoopOffsetData_c`, an `sgPGMLoopOffsetEdgeData_c` per source
//! curve): a u32 count of the offset's source curves and as many ids
//! counting up by one (the offset's own numbering, not the sketch's segment
//! ids), 8 bytes, the signed distance (a double, metres), a point on one of
//! the results and that point's foot on its source (three doubles each, in
//! the sketch's coordinates, z 0), and `02 00` ([`loop_data_at`]). The
//! sources are the chain of curves joined end to end through the stored
//! source point, the results the chain through the stored result point
//! ([`chain`]), each of the stored count, paired one to one at the
//! distance as the replay pairs them (`dims::offset_pairs`).
//!
//! *(The private corpus and NIST's models: every one of the 587 copies of
//! such data found keeps the count, the ids counting up, the distance and
//! the two points so; on the sketches read, the result point lies on a
//! curve of the offset's results and the source point on the curve it is
//! an offset of, as the chains of the offsets mitcad#5462 reads show (NIST's
//! CTC 2: its 8 mm offset's results and sources). The compressed block that
//! follows the data in a compound file (an XT body whose edges carry an
//! `EDGE_ID_` attribute) holds the outline of the face the sketch lies on,
//! not the offset's loop, and is followed by references to the body's edges
//! of that face; in the record container the data is followed by the
//! sketch's closed loops, each a list of handles by line and circle place,
//! then the chains of the contours a feature chose.)*

use super::archive::{f64_at, find, u32_at};
use super::sketch::{Curve, Point, Sketch};

/// How near a stored point lies to a curve, and two curves' ends to each
/// other, to count as on it or joined (metres): the dimensions' 0.01 µm.
const ON: f64 = 1e-8;

/// The most source curves an offset's data is read with.
const MOST: usize = 1000;

/// An offset's loop data ([`loop_data_at`]).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct LoopData {
    /// The signed distance (metres).
    pub distance: f64,
    /// A point on one of the offset's results.
    pub result: Point,
    /// That point's foot on the result's source.
    pub source: Point,
    /// The counts the data can be read with: the id lists that end 8 bytes
    /// before the distance (a u32 count, the ids counting up by one). One
    /// in all the data seen; more where an id equals a shorter count.
    pub counts: Vec<usize>,
}

/// An offset's loop data whose distance is at `q` (see the module docs);
/// None where `d` is not laid out so there.
pub(super) fn loop_data_at(d: &[u8], q: usize) -> Option<LoopData> {
    let distance = f64_at(d, q)?;
    if !distance.is_finite() || d.get(q + 56..q + 58)? != [2, 0] {
        return None;
    }
    let point = |at: usize| -> Option<Point> {
        let (x, y, z) = (f64_at(d, at)?, f64_at(d, at + 8)?, f64_at(d, at + 16)?);
        (x.is_finite() && y.is_finite() && z == 0.0).then_some(Point { x, y })
    };
    let result = point(q + 8)?;
    let source = point(q + 32)?;
    let end = q.checked_sub(8)?;
    let counts: Vec<usize> = (1..=MOST)
        .filter(|&n| {
            let Some(at) = end.checked_sub(4 * n + 4) else {
                return false;
            };
            u32_at(d, at).and_then(|c| usize::try_from(c).ok()) == Some(n)
                && u32_at(d, at + 4).is_some_and(|first| {
                    (1..n).all(|i| {
                        u32_at(d, at + 4 + 4 * i)
                            .is_some_and(|id| u64::from(id) == u64::from(first) + i as u64)
                    })
                })
        })
        .collect();
    (!counts.is_empty()).then_some(LoopData {
        distance,
        result,
        source,
        counts,
    })
}

fn distance(a: Point, b: Point) -> f64 {
    (a.x - b.x).hypot(a.y - b.y)
}

/// A circle's or arc's centre and radius.
fn round(s: &Sketch, k: usize) -> Option<(Point, f64)> {
    let (rim, center) = match s.curves.get(k)? {
        Curve::Arc { start, center, .. } => (*start, *center),
        Curve::Circle { center, seam } => (*seam, *center),
        _ => return None,
    };
    let c = *s.points.get(center)?;
    Some((c, distance(*s.points.get(rim)?, c)))
}

/// Whether the point `p` lies on the curve `k` of `s` (within [`ON`]): on
/// a line between its ends, on a circle, on an arc within its sweep
/// (counter-clockwise from its start to its end). Splines hold none.
fn holds(s: &Sketch, k: usize, p: Point) -> bool {
    match s.curves.get(k) {
        Some(Curve::Line { start, end }) => {
            let (Some(&a), Some(&b)) = (s.points.get(*start), s.points.get(*end)) else {
                return false;
            };
            let len = distance(a, b);
            if len <= ON {
                return false;
            }
            let (ux, uy) = ((b.x - a.x) / len, (b.y - a.y) / len);
            let along = (p.x - a.x) * ux + (p.y - a.y) * uy;
            let off = ((p.x - a.x) * uy - (p.y - a.y) * ux).abs();
            off <= ON && (-ON..=len + ON).contains(&along)
        }
        Some(Curve::Circle { .. }) => {
            round(s, k).is_some_and(|(c, r)| (distance(p, c) - r).abs() <= ON)
        }
        Some(Curve::Arc { start, end, .. }) => {
            let Some((c, r)) = round(s, k) else {
                return false;
            };
            let (Some(&a), Some(&b)) = (s.points.get(*start), s.points.get(*end)) else {
                return false;
            };
            if r <= ON || (distance(p, c) - r).abs() > ON {
                return false;
            }
            let turn = std::f64::consts::TAU;
            let angle = |q: Point| (q.y - c.y).atan2(q.x - c.x);
            let sweep = (angle(b) - angle(a)).rem_euclid(turn);
            let at = (angle(p) - angle(a)).rem_euclid(turn);
            let slack = ON / r;
            at <= sweep + slack || at >= turn - slack
        }
        _ => false,
    }
}

/// A line's or arc's end points; none for circles and splines.
fn ends(s: &Sketch, k: usize) -> Option<[usize; 2]> {
    match s.curves.get(k)? {
        Curve::Line { start, end } | Curve::Arc { start, end, .. } => Some([*start, *end]),
        _ => None,
    }
}

/// Whether the curve `k` is construction geometry.
fn construction(s: &Sketch, k: usize) -> bool {
    s.construction.get(k).copied().unwrap_or(false)
}

/// The curves joined end to end with the curve `k` (lines and arcs whose
/// ends meet, by number or within [`ON`]), where each joint joins exactly
/// two of them, counting only curves that are construction geometry as `k`
/// is or not as it is: `k` alone for a circle, the closed loop or the open
/// chain it lies in otherwise. None where the walk meets a curve twice
/// without closing (a figure eight) or runs past [`MOST`] curves.
fn chain(s: &Sketch, k: usize) -> Option<Vec<usize>> {
    if matches!(s.curves.get(k)?, Curve::Circle { .. }) {
        return Some(vec![k]);
    }
    let first = ends(s, k)?;
    let kind = construction(s, k);
    // The other curves that end at the point `at`, with the end they meet
    // there.
    let meeting = |cur: usize, at: usize| -> Option<Vec<(usize, usize)>> {
        let p = *s.points.get(at)?;
        let mut out = Vec::new();
        for j in 0..s.curves.len() {
            if j == cur || construction(s, j) != kind {
                continue;
            }
            let Some(e) = ends(s, j) else {
                continue;
            };
            for (side, &q) in e.iter().enumerate() {
                if q == at || s.points.get(q).is_some_and(|&x| distance(x, p) <= ON) {
                    out.push((j, side));
                }
            }
        }
        Some(out)
    };
    // The curves from `k` on past its end `side`, and whether they come
    // back to `k` (a closed loop).
    let walk = |side: usize| -> Option<(Vec<usize>, bool)> {
        let mut list: Vec<usize> = Vec::new();
        let mut cur = k;
        let mut at = first[side];
        loop {
            let m = meeting(cur, at)?;
            let [(j, end)] = m[..] else {
                return Some((list, false));
            };
            if j == k {
                return Some((list, true));
            }
            if list.contains(&j) || list.len() >= MOST {
                return None;
            }
            list.push(j);
            cur = j;
            at = ends(s, j)?[1 - end];
        }
    };
    let (forward, closed) = walk(1)?;
    if closed {
        let mut out = vec![k];
        out.extend(forward);
        return Some(out);
    }
    let (backward, _) = walk(0)?;
    let mut out: Vec<usize> = backward.into_iter().rev().collect();
    out.push(k);
    out.extend(forward);
    // An open chain whose two walks met the same curve is no chain.
    let mut sorted = out.clone();
    sorted.sort_unstable();
    sorted.dedup();
    (sorted.len() == out.len()).then_some(out)
}

/// The one curve of `s` that holds the point `p`; None where none or more
/// than one do (a pick at a joint, or on curves drawn over each other).
fn holder(s: &Sketch, p: Point) -> Option<usize> {
    let mut found = (0..s.curves.len()).filter(|&k| holds(s, k, p));
    let k = found.next()?;
    found.next().is_none().then_some(k)
}

/// The sources and results of an offset of the sketch's own curves whose
/// distance is `value` (metres), named by its loop data in `d[from..to]`
/// (see the module docs): the first loop data of that distance whose stored
/// points each lie on one curve of the sketch, whose chains through those
/// curves have the stored count of curves each, and whose results pair with
/// its sources at the distance (`pairs`, the replay's pairing), that an
/// offset already given (`given`, sorted sources) does not take: (sources,
/// results). None where no data is so.
pub(super) fn named(
    d: &[u8],
    from: usize,
    to: usize,
    s: &Sketch,
    value: f64,
    given: &[Vec<usize>],
    pairs: fn(&Sketch, &[usize], &[usize], f64) -> bool,
) -> Option<(Vec<usize>, Vec<usize>)> {
    let to = to.min(d.len());
    for sign in [1.0, -1.0] {
        let key = (sign * value).to_le_bytes();
        let mut at = from;
        while let Some(q) = find(&d[..to], &key, at) {
            at = q + 1;
            let Some(data) = loop_data_at(d, q).filter(|x| x.distance.abs() == value) else {
                continue;
            };
            let (Some(r), Some(p)) = (holder(s, data.result), holder(s, data.source)) else {
                continue;
            };
            let (Some(sources), Some(results)) = (chain(s, p), chain(s, r)) else {
                continue;
            };
            if sources.len() != results.len() || !data.counts.contains(&sources.len()) {
                continue;
            }
            let mut key_of = sources.clone();
            key_of.sort_unstable();
            if !given.contains(&key_of) && pairs(s, &sources, &results, value) {
                return Some((sources, results));
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::super::archive::Node;
    use super::super::dims::{HandleTags, feature_sketch};
    use super::*;
    use serde_json::json;

    /// Bytes from their hex digits.
    fn hex(s: &str) -> Vec<u8> {
        (0..s.len() / 2)
            .map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).expect("hex digits"))
            .collect()
    }

    /// A sketch of the points `points` and the curves `lines` (pairs of
    /// point numbers), `construction` marking which are construction lines.
    fn sketch(points: &[(f64, f64)], lines: &[(usize, usize)], construction: &[bool]) -> Sketch {
        Sketch {
            points: points.iter().map(|&(x, y)| Point { x, y }).collect(),
            curves: lines
                .iter()
                .map(|&(start, end)| Curve::Line { start, end })
                .collect(),
            construction: construction.to_vec(),
            ..Sketch::default()
        }
    }

    /// A part of the private corpus saved in a compound file: the node of
    /// its sketch offset `D8` (kind 47, 8 mm), from 8 bytes before its
    /// class tag.
    const COMPOUND_NODE: &str = "7444696d0000000023815b80fffeff02440038000000000000000040ffffffff000000000000fca9f1d24d62803f0000005900000000000000000000000000000000002f000000020000000000000000000000010003000000000000000000ffffffff0000000000000000000000";

    /// The same part's loop data of that offset: the count 5 and the ids 5
    /// to 9, the distance (-8 mm), the result point (-80.249, 21.782) mm
    /// and its foot (-72.249, 21.782) mm, the profile data with its five
    /// edges' data, and the distance again with `45 02`. No chain follows.
    const COMPOUND_LOOP: &str = "0500000005000000060000000700000008000000090000000000000000000000fca9f1d24d6280bf7c5a6d662e8bb4bf74b2bedc254e963f00000000000000003c250face47eb2bf74b2bedc254e963f00000000000000000200ffff01001200736750474d50726f66696c65446174615f630100ffff01001500736750474d4c6f6f704f6666736574446174615f6305000000090000000500ffff01001900736750474d4c6f6f704f666673657445646765446174615f63c40600006485c40600006485c40600006485c40600006485e00600004502fca9f1d24d6280bf";

    /// The same part's sketch: its 19 points (metres, as stored) and its
    /// ten lines (segment ids 8, 10, 11, 12 and 14, an open chain of five,
    /// and 15 to 19, the same chain 8 mm outwards); the lines it projects
    /// from the body's edges are not read.
    fn compound_sketch() -> Sketch {
        let points = [
            (-0.07224873734152922, 0.0),
            (-0.07224873734152922, 0.04025126265847088),
            (-0.1, 0.0),
            (0.0, 0.0),
            (-0.043000000000000003, 0.065),
            (-0.0475, 0.065),
            (-0.03850000000000001, 0.065),
            (-0.013751262658471148, 0.040251262658470885),
            (0.0, 0.0),
            (8.251512482762589e-34, 0.08800000000000001),
            (-0.010000000000000009, 0.07300000000000001),
            (-0.010000000000000009, 0.06775000000000002),
            (-0.08024873734152921, 0.0),
            (1.887123842462092e-34, 0.04025126265847089),
            (-0.08024873734152921, 0.04356497115745564),
            (-0.05081370849898484, 0.07300000000000001),
            (-0.03518629150101524, 0.07300000000000001),
            (-0.010437554159486368, 0.04825126265847088),
            (0.0, 0.04825126265847088),
        ];
        let lines = [
            (0, 1),
            (1, 5),
            (5, 6),
            (6, 7),
            (7, 13),
            (12, 14),
            (14, 15),
            (15, 16),
            (16, 17),
            (17, 18),
        ];
        let mut s = sketch(&points, &lines, &[false; 10]);
        s.segment_ids = [8, 10, 11, 12, 14, 15, 16, 17, 18, 19]
            .iter()
            .map(|&id| vec![id])
            .collect();
        s
    }

    /// The loop data's layout (mitcad#5509) on the compound part's bytes:
    /// its count, distance and two points.
    #[test]
    fn an_offset_s_loop_data() {
        let d = hex(COMPOUND_LOOP);
        let data = loop_data_at(&d, 32).expect("loop data");
        assert_eq!(data.counts, [5]);
        assert!((data.distance + 0.008).abs() < 1e-15);
        assert!((data.result.x + 0.08024873734152921).abs() < 1e-15);
        assert!((data.source.x + 0.07224873734152922).abs() < 1e-15);
        assert!((data.result.y - data.source.y).abs() < 1e-15);
        // Not at the distance after the profile data (no points there), nor
        // one byte off.
        assert!(loop_data_at(&d, d.len() - 8).is_none());
        assert!(loop_data_at(&d, 33).is_none());
    }

    /// An offset of five lines by 8 mm whose loop data keeps no chain
    /// (mitcad#5509), on a corpus part saved in a compound file: its node
    /// and loop data with the sketch's ten lines. The stored result point
    /// lies on the first result line, its foot on the first source line;
    /// the open chains through them have five lines each, the stored
    /// count, each result 8 mm from one source: it comes in as an offset
    /// held by its dimension. With a result line missing, or the chains of
    /// four lines where five are stored, it is left out.
    #[test]
    fn an_offset_named_by_its_stored_points() {
        let mut d = hex(COMPOUND_NODE);
        d.extend_from_slice(&hex(COMPOUND_LOOP));
        let node = Node {
            name: "D8".to_owned(),
            class: None,
            reference: None,
            start: 8,
            end: 20,
            code: 0,
            id: u32::MAX,
        };
        let s = compound_sketch();
        let (dims, constraints) = feature_sketch(
            &d,
            &HandleTags::default(),
            std::slice::from_ref(&node),
            0,
            d.len(),
            &s,
            "Sketch5",
        );
        assert_eq!(dims.len(), 1, "{dims:?}");
        assert_eq!(dims[0]["type"], "SketchOffsetCurvesDimension");
        assert_eq!(dims[0]["isDriving"], true);
        assert!((dims[0]["value"].as_f64().expect("a value") - 0.8).abs() < 1e-12);
        assert_eq!(dims[0]["parameter"]["name"], "D8@Sketch5");
        assert_eq!(constraints.len(), 1, "{constraints:?}");
        let c = &constraints[0];
        assert_eq!(c["type"], "OffsetConstraint");
        assert_eq!(
            c["props"]["parentCurves"],
            json!(["c0", "c1", "c2", "c3", "c4"])
        );
        assert_eq!(
            c["props"]["childCurves"],
            json!(["c5", "c6", "c7", "c8", "c9"])
        );
        assert_eq!(c["props"]["dimension"], "d0");
        // A result line missing: the results' chain has four lines.
        let mut fewer = compound_sketch();
        fewer.curves.truncate(9);
        fewer.construction.truncate(9);
        let (dims, constraints) = feature_sketch(
            &d,
            &HandleTags::default(),
            std::slice::from_ref(&node),
            0,
            d.len(),
            &fewer,
            "S",
        );
        assert!(dims.is_empty() && constraints.is_empty());
        // Both chains cut after four lines (the fifth of each moved off its
        // neighbour's end): four where the data stores five.
        let mut cut = compound_sketch();
        cut.points.push(Point { x: 0.0, y: 0.03 });
        cut.points.push(Point { x: 0.0, y: 0.04 });
        cut.curves[4] = Curve::Line { start: 19, end: 13 };
        cut.curves[9] = Curve::Line { start: 20, end: 18 };
        assert_eq!(chain(&cut, 0).map(|c| c.len()), Some(4));
        let (dims, _) = feature_sketch(&d, &HandleTags::default(), &[node], 0, d.len(), &cut, "S");
        assert!(dims.is_empty());
    }

    /// A part of the private corpus saved in the record container: the
    /// loop data of its offset of 2 mm (count 4, ids 5 to 8; the result
    /// point (7, -142.5) mm and its foot (5, -142.5) mm).
    const RECORD_LOOP: &str = "04000000050000000600000007000000080000000000000000000000fca9f1d24d6260bf5ee9263108ac7c3f3e0ad7a3703dc2bf00000000000000006014ae47e17a743f3e0ad7a3703dc2bf000000000000000002006a8101006c81050000000800000004006e81c40600006e81c40600006e81440b00006e81440b00004502fca9f1d24d6260bf";

    /// An offset of a rectangle of construction lines by 2 mm inwards
    /// (mitcad#5509), on a corpus part saved in the record container: the
    /// four construction lines through the stored source point make a
    /// closed loop, the four drawn lines through the result point another,
    /// each 2 mm from one source; the sketch's two circles (single loops)
    /// stay out. The construction lines count only with each other: the
    /// drawn lines' loop is not theirs.
    #[test]
    fn an_offset_of_construction_lines_by_its_stored_points() {
        let points = [
            (0.004999999999999977, -0.18500000000000003),
            (0.2, -0.1),
            (0.004999999999999977, -0.1),
            (0.2, -0.18500000000000003),
            (0.2, -0.08500000000000002),
            (0.19999999999999998, -0.18500000000000003),
            (0.004999999999999977, -0.18500000000000003),
            (0.004999999999999977, -0.1),
            (0.09999999999999999, -0.10000000000000002),
            (0.16499999999999998, -0.15000000000000002),
            (0.15599999999999997, -0.15000000000000002),
            (0.06499999999999997, -0.15000000000000002),
            (0.07399999999999998, -0.15000000000000002),
            (0.1736067428036673, -0.14736865465749538),
            (0.0736067428036673, -0.14736865465749538),
            (0.006999999999999977, -0.18300000000000002),
            (0.006999999999999977, -0.10200000000000001),
            (0.198, -0.10200000000000001),
            (0.198, -0.18300000000000002),
        ];
        let lines = [
            (0, 3),
            (0, 2),
            (2, 1),
            (3, 1),
            (15, 16),
            (16, 17),
            (18, 17),
            (15, 18),
        ];
        let construction = [true, true, true, true, false, false, false, false];
        let mut s = sketch(&points, &lines, &construction);
        s.curves.push(Curve::Circle {
            center: 9,
            seam: 13,
        });
        s.curves.push(Curve::Circle {
            center: 11,
            seam: 14,
        });
        s.construction.extend([false, false]);
        let d = hex(RECORD_LOOP);
        let pairs: fn(&Sketch, &[usize], &[usize], f64) -> bool = super::super::dims::offset_pairs;
        let (sources, results) = named(&d, 0, d.len(), &s, 0.002, &[], pairs).expect("an offset");
        let mut sorted = sources.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [0, 1, 2, 3]);
        let mut sorted = results.clone();
        sorted.sort_unstable();
        assert_eq!(sorted, [4, 5, 6, 7]);
        // Given already (by its sources): not again.
        assert!(named(&d, 0, d.len(), &s, 0.002, &[vec![0, 1, 2, 3]], pairs).is_none());
        // Another distance: none.
        assert!(named(&d, 0, d.len(), &s, 0.003, &[], pairs).is_none());
        // The sources drawn, not construction: their loop and the results'
        // share no joint, and the offset still comes in.
        let mut drawn = s.clone();
        for c in drawn.construction.iter_mut().take(4) {
            *c = false;
        }
        assert!(named(&d, 0, d.len(), &drawn, 0.002, &[], pairs).is_some());
    }

    /// The pick at a joint or on two curves names no curve; a pick on an
    /// arc counts within its sweep only.
    #[test]
    fn a_stored_point_names_one_curve() {
        let mut s = sketch(
            &[(0.0, 0.0), (0.01, 0.0), (0.01, 0.01), (0.0, 0.01)],
            &[(0, 1), (1, 2)],
            &[false, false],
        );
        assert_eq!(holder(&s, Point { x: 0.005, y: 0.0 }), Some(0));
        assert_eq!(holder(&s, Point { x: 0.01, y: 0.0 }), None);
        assert_eq!(holder(&s, Point { x: 0.005, y: 1e-6 }), None);
        // A quarter arc about (0, 0) from (0.01, 0) to (0, 0.01).
        s.curves = vec![Curve::Arc {
            start: 1,
            end: 3,
            center: 0,
        }];
        s.construction = vec![false];
        let h = std::f64::consts::FRAC_1_SQRT_2 * 0.01;
        assert_eq!(holder(&s, Point { x: h, y: h }), Some(0));
        assert_eq!(holder(&s, Point { x: -h, y: -h }), None);
    }
}
