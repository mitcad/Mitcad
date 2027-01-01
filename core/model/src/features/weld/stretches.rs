// SPDX-License-Identifier: MIT
//! The stretches of a curved joint edge a fillet weld runs along
//! (mitcad#7373; reference/solid-features.md "Fillet welds leaving a flat
//! out"): where the parts' faces turn so far that they lie nearly flat
//! to each other (a branch pipe set so far to the side that it touches the
//! main pipe's side), no corner is left for the bead. The bead stops there
//! and goes on where its section fits again; what it leaves out is a gap,
//! never bridged.
//!
//! The corner is read at the edge's own points (at most
//! [`super::CURVE_STEP`] apart on all but the longest edges) and, between
//! two of them where it could dip below the limit, at its lowest there, so
//! that a flat place narrower than the points are apart is found too. Where
//! a stretch begins and ends is halved in to [`BOUNDARY`], on the side where
//! the fillet fits. Beside a flat place the faces of round parts bend away
//! from the corner faster than long legs rise out of it: a place where the
//! section's outline does not clear the faces ([`clears`]) is left out the
//! same way.
//!
//! The bead of a weld with a gap has its legs bent with the faces
//! ([`bent_profile`]): in straight steps from point to point they would cut
//! up to a few micrometres under the round faces between them, which an
//! interference check finds as an overlap. A weld without a gap is lofted in
//! straight steps reaching into the parts, which are then cut from it
//! (mitcad#7449).

use mitcad_vec3::{distance, dot, scale};

use super::{
    Joint, LEG_PIECES, Laid, LegFaces, Miss, Part, Path, SAME_POINT, SECTION_DRIFT, Section,
    Sections, V3, Values, WeldType, across, drift, fillet_outline, laid_at, laid_sections, polygon,
    section_of, section_places,
};
use crate::kernel::Kernel;
use crate::profile::{ProfileRegion, SegmentGeometry};
use crate::topo::FaceName;

/// The cosine of the widest corner a fillet is laid in (about 168.5
/// degrees): beyond it the faces lie nearly flat to each other.
pub(super) const FLAT: f64 = -0.98;
/// How near (mm along the edge) a stretch's end lies to where the fillet
/// stops fitting.
const BOUNDARY: f64 = 1e-3;
/// A stretch between gaps shorter than this (mm) is left out with them.
const SHORTEST: f64 = 1.0;
/// The most places looked at for a corner's lowest between two points.
const DIP_ROUNDS: usize = 32;

/// A stretch of a joint edge the weld runs along, mm along it.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Stretch {
    pub(super) from: f64,
    pub(super) to: f64,
    /// A fillet along a curved edge whose faces turn against each other
    /// (mitcad#5720): its sections laid on the faces at places along the
    /// stretch, which the weld follows instead of carrying the joint's
    /// section along; none where carrying it keeps it on both faces.
    pub(super) along: Option<Sections>,
}

/// The corner between the parts' faces at a place along a joint edge.
pub(super) struct Corner {
    /// The place and the unit tangent there.
    pub(super) p: V3,
    pub(super) t: V3,
    /// The first part's contact and side faces' normals there.
    pub(super) nf: V3,
    pub(super) ng: V3,
}

impl Corner {
    /// The corner `s` mm along `joint`, `side` its side face; None where a
    /// face has no normal.
    pub(super) fn at<K: Kernel>(
        k: &K,
        part: &Part<K::Shape>,
        joint: &Joint,
        side: &FaceName,
        s: f64,
    ) -> Option<Self> {
        let p = joint.path.point(s);
        Some(Corner {
            p,
            t: joint.path.tangent(s),
            nf: part.normal(k, &joint.contact, p)?,
            ng: part.normal(k, side, p)?,
        })
    }

    /// `d1` and `d2` square to the edge; None where the faces' normals lie
    /// in one line: they touch there, or close on each other.
    fn directions(&self) -> Option<(V3, V3)> {
        let (nf, ng, t) = (self.nf, self.ng, self.t);
        let d1 = across(ng, nf).and_then(|d| across(d, t))?;
        let d2 = across(scale(nf, -1.0), ng).and_then(|d| across(d, t))?;
        Some((d1, d2))
    }

    /// The cosine of the angle between the parts' faces, also where they
    /// touch and have no directions away from the edge.
    fn turn(&self) -> f64 {
        self.directions()
            .map_or_else(|| dot(self.nf, self.ng), |(d1, d2)| dot(d1, d2))
    }

    /// `d1` and `d2`, or why no fillet stands in the corner.
    pub(super) fn legs(&self) -> Result<(V3, V3), Miss> {
        if self.turn() < FLAT {
            return Err(Miss::Flat);
        }
        self.directions().ok_or(Miss::NoOutline)
    }
}

/// A fillet's leg in its section's plane: the joint edge and the points its
/// steps end at, the last the toe.
type Leg = [[f64; 2]; LEG_PIECES + 1];

/// The leg from the joint edge, the plane's origin, through `points`.
fn leg_of(points: &[[f64; 2]]) -> Option<Leg> {
    let mut leg = [[0.0; 2]; LEG_PIECES + 1];
    if points.len() != LEG_PIECES {
        return None;
    }
    leg[1..].copy_from_slice(points);
    Some(leg)
}

/// The leg's steps as cubics (their four control points) through its
/// points, tangent to each other: their tangents at the points are those of
/// the curve of degree four through all of them, a step being one of its
/// parameter.
fn bent_leg(leg: &Leg) -> [[[f64; 2]; 4]; LEG_PIECES] {
    // Twelve times the derivative at each point, by the points.
    const TANGENTS: [[f64; LEG_PIECES + 1]; LEG_PIECES + 1] = [
        [-25.0, 48.0, -36.0, 16.0, -3.0],
        [-3.0, -10.0, 18.0, -6.0, 1.0],
        [1.0, -8.0, 0.0, 8.0, -1.0],
        [-1.0, 6.0, -18.0, 10.0, 3.0],
        [3.0, -16.0, 36.0, -48.0, 25.0],
    ];
    // A third of the derivative: how far a control point lies from its end.
    let arm = |i: usize| {
        TANGENTS[i].iter().zip(leg).fold([0.0; 2], |sum, (w, p)| {
            [sum[0] + w * p[0] / 36.0, sum[1] + w * p[1] / 36.0]
        })
    };
    std::array::from_fn(|i| {
        let (a, b) = (leg[i], leg[i + 1]);
        let (from, to) = (arm(i), arm(i + 1));
        [
            a,
            [a[0] + from[0], a[1] + from[1]],
            [b[0] - to[0], b[1] - to[1]],
            b,
        ]
    })
}

/// The profile of a section laid on the faces ([`super::laid_at`]) with its
/// legs bent with them: [`polygon`]'s curves `c<first>` …, the straight ones
/// from leg to leg as they are, the legs' steps the cubics of [`bent_leg`]
/// (with a penetration those of the leg under the first part in the second
/// leg's place).
pub(super) fn bent_profile(first: u32, outline: &[[f64; 2]]) -> ProfileRegion {
    // (A laid outline runs counter-clockwise, so the polygon's lines are in
    // its order.)
    let mut region = polygon(first, outline);
    let n = outline.len();
    if n <= 2 * LEG_PIECES {
        return region;
    }
    let cubic = |poles: [[f64; 2]; 4]| SegmentGeometry::BSpline {
        degree: 3,
        poles: poles.to_vec(),
        weights: Vec::new(),
        knots: vec![0.0, 1.0],
        multiplicities: vec![4, 4],
        periodic: false,
    };
    let lines = &mut region.loops[0].segments;
    let out: Leg = std::array::from_fn(|j| outline[j]);
    for (j, step) in bent_leg(&out).into_iter().enumerate() {
        lines[j].geometry = cubic(step);
    }
    // The other leg's steps run back to the joint edge, its first the last.
    let back: Leg = std::array::from_fn(|j| outline[(n - j) % n]);
    for (j, [a, b, c, d]) in bent_leg(&back).into_iter().enumerate() {
        lines[n - 1 - j].geometry = cubic([d, c, b, a]);
    }
    region
}

/// Whether a fillet's face, straight from toe to toe, clears the faces its
/// legs lie on: the joint edge and the legs, bent with the faces, all on the
/// same side of it but for their toes (their control points, which the
/// curves lie between). `first` and `second` are the legs' points in the
/// section's plane, the joint edge at its origin.
pub(super) fn clears(first: &[[f64; 2]], second: &[[f64; 2]]) -> bool {
    let (Some(first), Some(second)) = (leg_of(first), leg_of(second)) else {
        return false;
    };
    let (a, b) = (first[LEG_PIECES], second[LEG_PIECES]);
    let over = |q: [f64; 2]| (b[0] - a[0]) * (q[1] - a[1]) - (b[1] - a[1]) * (q[0] - a[0]);
    [first, second]
        .iter()
        .flat_map(bent_leg)
        .flat_map(|[start, from, to, _]| [start, from, to])
        .all(|q| over(q) > 0.0)
}

/// Where between `bad`, where the fillet does not fit, and `good`, where it
/// does, it begins to: on the fitting side, within [`BOUNDARY`].
fn boundary(bad: f64, good: f64, fits: &mut dyn FnMut(f64) -> bool) -> f64 {
    let (mut bad, mut good) = (bad, good);
    while (good - bad).abs() > BOUNDARY {
        let middle = (good + bad) / 2.0;
        if fits(middle) {
            good = middle;
        } else {
            bad = middle;
        }
    }
    good
}

/// The stretches where the fillet fits, from what `places` say (mm along
/// the edge in order, whether it fits there), their ends between two places
/// found with `fits`. The whole way stays whole however short; of others
/// those of at least [`SHORTEST`].
fn fitting(places: &[(f64, bool)], fits: &mut dyn FnMut(f64) -> bool) -> Vec<(f64, f64)> {
    let (Some(first), Some(last)) = (places.first(), places.last()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut start = None;
    for (i, &(s, ok)) in places.iter().enumerate() {
        match (start, ok) {
            (None, true) => {
                start = Some(if i == 0 {
                    s
                } else {
                    boundary(places[i - 1].0, s, fits)
                });
            }
            (Some(from), false) => {
                out.push((from, boundary(s, places[i - 1].0, fits)));
                start = None;
            }
            _ => {}
        }
    }
    if let Some(from) = start {
        out.push((from, last.0));
    }
    if out != [(first.0, last.0)] {
        out.retain(|(from, to)| to - from >= SHORTEST);
    }
    out
}

/// How low a corner's cosine may lie between the neighbouring places `a`
/// and `b` ((mm along, cosine)) where it falls and rises again: the lines
/// through the places before and after them go below it as long as it bends
/// one way.
fn lowest_possible(
    before: Option<(f64, f64)>,
    a: (f64, f64),
    b: (f64, f64),
    after: Option<(f64, f64)>,
) -> f64 {
    let ends = a.1.min(b.1);
    let step = b.0 - a.0;
    let slope = |p: (f64, f64), q: (f64, f64)| {
        if q.0 > p.0 {
            (q.1 - p.1) / (q.0 - p.0)
        } else {
            0.0
        }
    };
    // How far each line lies below the other place's cosine.
    let from_a = before.map(|p| (b.1 - (a.1 + slope(p, a) * step)).max(0.0));
    let from_b = after.map(|q| (a.1 - (b.1 - slope(b, q) * step)).max(0.0));
    match (from_a, from_b) {
        (Some(below_b), Some(below_a)) if below_a + below_b > 0.0 => {
            // Where the two lines cross.
            let u = below_a / (below_a + below_b);
            ends.min(a.1 + (b.1 - below_b - a.1) * u)
        }
        (Some(below_b), None) => ends.min(b.1 - below_b),
        (None, Some(below_a)) => ends.min(a.1 - below_a),
        _ => ends,
    }
}

/// The place between `a` and `b` where `turn` is lowest (by golden
/// sections), or the first found where it is below [`FLAT`].
fn dip(turn: &mut dyn FnMut(f64) -> f64, a: f64, b: f64) -> (f64, f64) {
    const GOLDEN: f64 = 0.618_033_988_749_894_9;
    let (mut a, mut b) = (a, b);
    let mut read = |s: f64| (s, turn(s));
    let mut low = read(b - GOLDEN * (b - a));
    let mut high = read(a + GOLDEN * (b - a));
    for _ in 0..DIP_ROUNDS {
        if low.1 < FLAT || high.1 < FLAT || b - a < BOUNDARY {
            break;
        }
        if low.1 < high.1 {
            b = high.0;
            high = low;
            low = read(b - GOLDEN * (b - a));
        } else {
            a = low.0;
            low = high;
            high = read(a + GOLDEN * (b - a));
        }
    }
    if low.1 < high.1 { low } else { high }
}

/// The stretches along `places` (mm along the edge, in order) where the
/// faces leave a corner, `turn` its cosine at a place.
fn cornered(places: &[f64], turn: &mut dyn FnMut(f64) -> f64) -> Vec<(f64, f64)> {
    let mut read: Vec<(f64, f64)> = places.iter().map(|s| (*s, turn(*s))).collect();
    let mut dips = Vec::new();
    for (i, pair) in read.windows(2).enumerate() {
        let (a, b) = (pair[0], pair[1]);
        if a.1 < FLAT || b.1 < FLAT {
            continue;
        }
        let before = i.checked_sub(1).map(|j| read[j]);
        if lowest_possible(before, a, b, read.get(i + 2).copied()) < FLAT {
            let found = dip(turn, a.0, b.0);
            if found.1 < FLAT {
                dips.push(found);
            }
        }
    }
    read.extend(dips);
    read.sort_by(|a, b| a.0.total_cmp(&b.0));
    let places: Vec<(f64, bool)> = read.iter().map(|(s, c)| (*s, *c >= FLAT)).collect();
    fitting(&places, &mut |s| turn(s) >= FLAT)
}

/// What the stretches (in order) leave out of an edge `length` long.
fn left_out(stretches: &[Stretch], length: f64) -> Vec<(f64, f64)> {
    let starts = stretches.iter().map(|s| s.from).chain([length]);
    let ends = [0.0].into_iter().chain(stretches.iter().map(|s| s.to));
    ends.zip(starts)
        .filter(|(from, to)| to - from > SAME_POINT)
        .collect()
}

/// The stretches of the curved joint `joint` where the parts' faces leave a
/// corner.
fn cornered_stretches<K: Kernel>(
    k: &K,
    part: &Part<K::Shape>,
    joint: &Joint,
    side: &FaceName,
) -> Vec<(f64, f64)> {
    let length = joint.path.length();
    let places = joint.path.stations(0.0, length);
    // A place without a normal is no flat one: the sections say what is
    // wrong there.
    cornered(&places, &mut |s| {
        Corner::at(k, part, joint, side, s).map_or(1.0, |c| c.turn())
    })
}

/// The stretches within `from` to `to` where the fillet's section can be
/// laid: where its outline clears the faces. Or why it does not fit there
/// for another reason.
fn outlined_stretches<K: Kernel>(
    k: &K,
    values: &Values,
    joint: &Joint,
    parts: (&Part<K::Shape>, &Part<K::Shape>),
    faces: &mut LegFaces,
    (from, to): (f64, f64),
) -> Result<Result<Vec<(f64, f64)>, Miss>, String> {
    let mut wrong: Option<Result<Miss, String>> = None;
    let mut fits = |s: f64| match laid_at(k, values.legs(), joint, parts, faces, s) {
        Ok(Ok(_)) => true,
        Ok(Err(miss)) => {
            if !miss.leaves_gap() {
                wrong.get_or_insert(Ok(miss));
            }
            false
        }
        Err(e) => {
            wrong.get_or_insert(Err(e));
            false
        }
    };
    let places: Vec<(f64, bool)> = section_places(from, to)
        .into_iter()
        .map(|s| (s, fits(s)))
        .collect();
    let found = fitting(&places, &mut fits);
    match wrong {
        None => Ok(Ok(found)),
        Some(Ok(miss)) => Ok(Err(miss)),
        Some(Err(e)) => Err(e),
    }
}

/// `joint` with what of the weld goes along it: its section, checked
/// against the parts, and the stretches it runs along. The whole edge but
/// for a fillet along a curve, which leaves out the places without a corner
/// (mitcad#7373) and follows the faces where they turn against each other
/// (mitcad#5720). Or why the weld does not fit: a fillet that fits nowhere
/// along the edge, or that a face does not bear somewhere outside the gaps.
pub(super) fn laid_of<K: Kernel>(
    k: &K,
    values: &Values,
    mut joint: Joint,
    (part, other): (&Part<K::Shape>, &Part<K::Shape>),
    found: bool,
) -> Result<Result<Laid, Miss>, String> {
    let length = joint.path.length();
    let curved = joint.follows_faces(values.kind);
    let side = joint.side();
    let mut stretches = None;
    if curved
        && Corner::at(k, part, &joint, &side, joint.read_at)
            .is_some_and(|c| c.legs() == Err(Miss::Flat))
    {
        // Flat where the joint was read: read in the middle of its longest
        // stretch with a corner, where the section is checked.
        let cornered = cornered_stretches(k, part, &joint, &side);
        let longest = cornered
            .iter()
            .copied()
            .max_by(|a, b| (a.1 - a.0).total_cmp(&(b.1 - b.0)));
        let Some((from, to)) = longest else {
            return Ok(Err(Miss::Flat));
        };
        let middle = (from + to) / 2.0;
        let Some(corner) = Corner::at(k, part, &joint, &side, middle) else {
            return Ok(Err(Miss::NoContact));
        };
        joint.read_from(middle, corner.nf, corner.ng);
        stretches = Some(cornered);
    }
    let section = match section_of(k, values, &joint, part, other, found)? {
        Ok(section) => section,
        Err(miss) => return Ok(Err(miss)),
    };
    let whole = Stretch {
        from: 0.0,
        to: length,
        along: None,
    };
    let (true, Some(carried)) = (curved, &section) else {
        return Ok(Ok(Laid {
            joint,
            section,
            stretches: vec![whole],
            gaps: Vec::new(),
        }));
    };
    let mut faces = LegFaces { side, other: None };
    let cornered = stretches.unwrap_or_else(|| cornered_stretches(k, part, &joint, &faces.side));
    let legs = values.legs();
    let mut miss = Miss::Flat;
    let mut laid = Vec::with_capacity(cornered.len());
    for (from, to) in cornered {
        let parts = (part, other);
        let within = match laid_sections(k, legs, &joint, parts, &mut faces, (from, to))? {
            Ok(sections) => {
                laid.push(Stretch {
                    from,
                    to,
                    along: Some(sections),
                });
                continue;
            }
            Err(Miss::NoOutline) => {
                miss = Miss::NoOutline;
                match outlined_stretches(k, values, &joint, parts, &mut faces, (from, to))? {
                    Ok(within) => within,
                    Err(miss) => return Ok(Err(miss)),
                }
            }
            Err(miss) => return Ok(Err(miss)),
        };
        for (from, to) in within {
            match laid_sections(k, legs, &joint, parts, &mut faces, (from, to))? {
                Ok(sections) => laid.push(Stretch {
                    from,
                    to,
                    along: Some(sections),
                }),
                Err(miss) => return Ok(Err(miss)),
            }
        }
    }
    if laid.is_empty() {
        return Ok(Err(miss));
    }
    let gaps = left_out(&laid, length);
    // The whole edge with the faces at one angle all along (an upright face
    // on a flat plate): the section carried along lies on them everywhere.
    // (Its legs alone are compared, mitcad#8210.)
    let Some((_, outline)) = fillet_outline(legs, joint.d1(), joint.d2()) else {
        return Ok(Err(Miss::NoOutline));
    };
    let carried = Section::new(carried.frame, outline);
    let drifts = |s: &Stretch| {
        s.along
            .iter()
            .flat_map(|along| along.laid.iter().zip(&along.bare))
            .any(|((at, _), here)| drift(&carried, &joint.path.motion(*at), here) > SECTION_DRIFT)
    };
    if gaps.is_empty() && !laid.iter().any(drifts) {
        laid = vec![whole];
    }
    Ok(Ok(Laid {
        joint,
        section,
        stretches: laid,
        gaps,
    }))
}

/// Whether a continuous fillet laid on the faces goes on past the point `p`,
/// where its stretch `own` (its joint's index and its own there) ends:
/// another stretch ends there too (the joint's loop split in edges).
pub(super) fn goes_on(laid: &[Laid], own: (usize, usize), p: V3) -> bool {
    laid.iter().enumerate().any(|(i, l)| {
        l.stretches.iter().enumerate().any(|(j, stretch)| {
            (i, j) != own
                && stretch.along.is_some()
                && [stretch.from, stretch.to]
                    .iter()
                    .any(|s| distance(l.joint.path.point(*s), p) < SAME_POINT)
        })
    })
}

/// The joints of `flat` (curved edges a fillet fits nowhere along) that go
/// on where one of `welded` ends, one after another: the rest of the welded
/// joint, left out of it. A flat edge elsewhere on the part is none of it.
pub(super) fn beside_welded(mut flat: Vec<Joint>, welded: &[Joint]) -> Vec<Joint> {
    let meets = |a: &Path, b: &Path| {
        let ((a0, a1), (b0, b1)) = (a.ends(), b.ends());
        [(a0, b0), (a0, b1), (a1, b0), (a1, b1)]
            .iter()
            .any(|(p, q)| distance(*p, *q) < SAME_POINT)
    };
    let mut out: Vec<Joint> = Vec::new();
    while let Some(next) = flat.iter().position(|f| {
        welded
            .iter()
            .chain(&out)
            .any(|joint| meets(&joint.path, &f.path))
    }) {
        out.push(flat.remove(next));
    }
    out
}

impl Joint {
    /// Whether a weld of `kind` along the joint follows the parts' faces
    /// (mitcad#5720): a fillet along an edge neither straight nor circular.
    pub(super) fn follows_faces(&self, kind: WeldType) -> bool {
        kind == WeldType::Fillet && matches!(self.path, Path::Curve(_))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Places a millimetre apart along an edge 100 long.
    fn places() -> Vec<f64> {
        (0..=100).map(f64::from).collect()
    }

    #[test]
    fn a_flat_place_is_left_out_wherever_it_lies() {
        let near = |found: &[(f64, f64)], expected: &[(f64, f64)]| {
            assert_eq!(found.len(), expected.len(), "{found:?}");
            for (f, e) in found.iter().zip(expected) {
                assert!((f.0 - e.0).abs() <= BOUNDARY, "{found:?}");
                assert!((f.1 - e.1).abs() <= BOUNDARY, "{found:?}");
            }
        };
        // The faces touch at the edge's start and part from there: flat to
        // 8.4 mm along it. On the edge running the other way: at its end.
        let touch = |s: f64| -1.0 + 0.02 * (s / 8.4).powi(2);
        near(&cornered(&places(), &mut |s| touch(s)), &[(8.4, 100.0)]);
        near(
            &cornered(&places(), &mut |s| touch(100.0 - s)),
            &[(0.0, 91.6)],
        );
        // Inside the edge: the bead stops before it and goes on after it.
        near(
            &cornered(&places(), &mut |s| touch(s - 40.3)),
            &[(0.0, 31.9), (48.7, 100.0)],
        );
        // A flat place 0.4 mm long between two of the places read, and one
        // in the first gap between them.
        let narrow = |s: f64| -0.985 + 0.005 * (s / 0.2).powi(2);
        near(
            &cornered(&places(), &mut |s| narrow(s - 50.5)),
            &[(0.0, 50.3), (50.7, 100.0)],
        );
        near(
            &cornered(&places(), &mut |s| narrow(s - 0.5)),
            &[(0.7, 100.0)],
        );
        // Never flat, however near the limit: the whole edge, each place
        // read once; and flat all along: nothing.
        let mut reads = 0;
        let whole = cornered(&places(), &mut |_| {
            reads += 1;
            -0.979
        });
        assert_eq!((whole, reads), (vec![(0.0, 100.0)], 101));
        assert!(cornered(&places(), &mut |_| -0.999).is_empty());
    }

    #[test]
    fn a_bead_ends_at_a_gap_and_goes_on_at_the_next_edge() {
        // Two edges meeting at (10, 0, 0), the first welded to 6 mm and
        // from 8 mm on: its bead ends on both sides of the gap (a cosmetic
        // one is drawn closed there) and goes on into the second's.
        let stretch = |from: f64, to: f64| Stretch {
            from,
            to,
            along: Some(Sections::default()),
        };
        let edge = |start: V3, end: V3, stretches: Vec<Stretch>| Laid {
            gaps: left_out(&stretches, distance(start, end)),
            stretches,
            section: None,
            joint: Joint {
                edge: "E{F1:bottom|F1:side0}".parse().unwrap(),
                path: Path::Line { start, end },
                contact: "F1:bottom".parse().unwrap(),
                nf: [0.0, 0.0, -1.0],
                ng: [0.0, -1.0, 0.0],
                read_at: 0.0,
                seam: None,
                gap: 0.0,
            },
        };
        let (a, b, c) = ([0.0; 3], [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]);
        let laid = [
            edge(a, b, vec![stretch(0.0, 6.0), stretch(8.0, 10.0)]),
            edge(b, c, vec![stretch(0.0, 10.0)]),
        ];
        assert_eq!(laid[0].gaps, [(6.0, 8.0)]);
        assert!(laid[1].gaps.is_empty());
        assert!(!goes_on(&laid, (0, 0), [6.0, 0.0, 0.0]));
        assert!(!goes_on(&laid, (0, 1), [8.0, 0.0, 0.0]));
        assert!(goes_on(&laid, (0, 1), b) && goes_on(&laid, (1, 0), b));
        assert!(!goes_on(&laid, (1, 0), c));
    }

    #[test]
    fn long_legs_on_round_faces_stop_before_the_corner_is_flat() {
        // Two legs at 165 degrees to each other on faces that bend away as
        // round pipes do (radius 45 and 29): 3 mm legs rise out of the
        // corner, the face between 8 mm ones' toes would cut the pipes.
        let half = 82.5_f64.to_radians();
        let leg = |length: f64, radius: f64, side: f64| -> Vec<[f64; 2]> {
            (1..=4)
                .map(|j| {
                    let w = length * f64::from(j) / 4.0;
                    let sag = w * w / (2.0 * radius);
                    [
                        side * (w * half.sin() + sag * half.cos()),
                        w * half.cos() - sag * half.sin(),
                    ]
                })
                .collect()
        };
        for (length, fits) in [(3.0, true), (8.0, false)] {
            let (first, second) = (leg(length, 45.0, 1.0), leg(length, 29.0, -1.0));
            assert_eq!(clears(&first, &second), fits, "{length} mm legs");
        }
    }

    #[test]
    fn a_bead_beside_a_gap_does_not_cut_the_round_faces_it_lies_on() {
        // A section on two round pipes (radius 45 under the first leg, 29
        // under the second), each leg four steps of 0.75 mm round its pipe
        // from the joint edge: straight, a step cuts up to 1.6 and 2.4
        // micrometres into the pipe; bent it stays on it.
        let radii = [45.0, 29.0];
        // `w` mm round the pipe from the joint edge, the first leg along x,
        // the second along y, each bending away from the bead.
        let on = |k: usize, w: f64| {
            let r = radii[k];
            let (along, away) = (r * (w / r).sin(), r * (1.0 - (w / r).cos()));
            if k == 0 {
                [along, -away]
            } else {
                [-away, along]
            }
        };
        let depth = |k: usize, p: [f64; 2]| {
            let centre = if k == 0 {
                [0.0, -radii[0]]
            } else {
                [-radii[1], 0.0]
            };
            radii[k] - (p[0] - centre[0]).hypot(p[1] - centre[1])
        };
        let mut outline = vec![[0.0, 0.0]];
        outline.extend((1..=4).map(|j| on(0, 0.75 * f64::from(j))));
        outline.extend((1..=4).rev().map(|j| on(1, 0.75 * f64::from(j))));
        let region = bent_profile(11, &outline);
        let straight = polygon(11, &outline);
        assert_eq!(region.key, straight.key);
        let segments = &region.loops[0].segments;
        assert_eq!(segments.len(), 9);
        for (i, segment) in segments.iter().enumerate() {
            let (start, end) = (outline[i], outline[(i + 1) % 9]);
            assert_eq!(segment.key, straight.loops[0].segments[i].key);
            let SegmentGeometry::BSpline { poles, .. } = &segment.geometry else {
                // The bead's own face, from toe to toe.
                assert_eq!(i, 4);
                assert_eq!(segment.geometry, SegmentGeometry::Line { start, end });
                continue;
            };
            assert_eq!((poles[0], poles[3]), (start, end), "step {i}");
            let k = usize::from(i > 4);
            let middle = [0, 1].map(|c| (start[c] + end[c]) / 2.0);
            assert!(depth(k, middle) > 1.5e-3, "step {i}");
            for u in (1..10).map(|j| f64::from(j) / 10.0) {
                let v = 1.0 - u;
                let p = [0, 1].map(|c| {
                    v * v * v * poles[0][c]
                        + 3.0 * u * v * v * poles[1][c]
                        + 3.0 * u * u * v * poles[2][c]
                        + u * u * u * poles[3][c]
                });
                assert!(depth(k, p).abs() < 1e-6, "step {i} at {u}");
            }
        }
        // Flat faces: the steps stay straight.
        let flat = bent_leg(&[0.0, 1.0, 2.0, 3.0, 4.0].map(|x| [x, 0.0]));
        for (i, step) in flat.iter().enumerate() {
            for (j, p) in step.iter().enumerate() {
                let x = i as f64 + j as f64 / 3.0;
                assert!((p[0] - x).abs() < 1e-12 && p[1] == 0.0, "{step:?}");
            }
        }
    }
}
