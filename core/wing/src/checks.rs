// SPDX-License-Identifier: MIT
//! What does not fit (`docs/wings.md`, "Checks"): geometry only, nothing
//! about strength.

use std::f64::consts::TAU;

use mitcad_vec3::vec2;
use mitcad_vec3::{Vec3, add, add_scaled, cross, distance, dot, norm, scale, sub, unit};

use crate::cut::root;
use crate::envelope::{RibOutline, depth_under};
use crate::layout::{Plane, Seat};
use crate::openings::{Opening, is_inside};
use crate::planar::{Ellipse, Outline, common};
use crate::spars::{Against, Allowances, Flat, Member, Run, RunSection};
use crate::spec::{CutoutKind, RibKey, Side};
use crate::wing::Wing;

/// Members this near each other or the envelope only touch, mm: a cap lies
/// against a curved surface.
const CONTACT: f64 = 0.01;

/// Outlines nearer to each other than this cross, mm.
const CROSSES: f64 = 1e-6;

/// A part of a rib's outline shorter than this, in edges, is none.
const NO_PART: f64 = 1e-6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum FindingKind {
    Envelope,
    SurfaceExit,
    LittleMaterial,
    OverlappingOpenings,
    SparInterference,
    Disconnected,
    PastEnd,
    PanelTransition,
    /// Made by the caller, who knows the overrides.
    UnresolvedOverride,
    /// Edge stock and a spar, a tip or another member in one place.
    EdgeConflict,
    /// A skin and what lies under it do not touch, or lie in each other.
    SkinFit,
    /// An opening that would make a rib lighter does not fit.
    OpeningSkipped,
    /// A joiner that does not go in, or not deep enough.
    JoinerFit,
    /// A control surface that touches something on its way.
    ControlTravel,
}

impl FindingKind {
    /// As the queries name it: `surface_exit`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Envelope => "envelope",
            Self::SurfaceExit => "surface_exit",
            Self::LittleMaterial => "little_material",
            Self::OverlappingOpenings => "overlapping_openings",
            Self::SparInterference => "spar_interference",
            Self::Disconnected => "disconnected",
            Self::PastEnd => "past_end",
            Self::PanelTransition => "panel_transition",
            Self::UnresolvedOverride => "unresolved_override",
            Self::EdgeConflict => "edge_conflict",
            Self::SkinFit => "skin_fit",
            Self::OpeningSkipped => "opening_skipped",
            Self::JoinerFit => "joiner_fit",
            Self::ControlTravel => "control_travel",
        }
    }
}

/// Something that does not fit.
#[derive(Debug, Clone, PartialEq)]
pub struct Finding {
    pub kind: FindingKind,
    pub rib: Option<RibKey>,
    /// The numbers of the spars it is about.
    pub spars: Vec<u32>,
    /// The parts beside the ribs and the spars, as [`crate::Refusal`] has them.
    pub parts: Vec<(char, u32)>,
    /// A whole sentence without ids.
    pub message: String,
    /// Places to highlight, in the wing's coordinates.
    pub points: Vec<[f64; 3]>,
    /// The measure it is about, mm: how far a member leaves the envelope,
    /// the material left. None where there is none.
    pub amount: Option<f64>,
}

/// A rib's openings by the parts of its outline they take: which of them
/// hang together, and how many pieces of the outline each such group
/// leaves.
struct Cuts {
    /// The places where the groups that part the rib leave its outline.
    parting: Vec<[f64; 2]>,
    spars: Vec<u32>,
}

/// What of the openings parts the rib. The rib has no holes of its own and
/// the openings are convex, so a group of openings that hang together parts
/// it when the outline is left in two or more pieces. (A ring of three that
/// overlap, with an island in it, is told by their overlaps.)
fn parting(rib: &Outline, openings: &[(&Opening, Outline)]) -> Option<Cuts> {
    let count = openings.len();
    // Each opening's group: the least index of those it hangs together with.
    let mut group: Vec<usize> = (0..count).collect();
    for i in 0..count {
        for j in 0..i {
            if group[i] == group[j] || !overlap(rib, &openings[i].1, &openings[j].1) {
                continue;
            }
            let (from, to) = (group[i].max(group[j]), group[i].min(group[j]));
            for g in &mut group {
                if *g == from {
                    *g = to;
                }
            }
        }
    }
    let whole = rib.points.len() as f64;
    let mut cuts = Cuts {
        parting: Vec::new(),
        spars: Vec::new(),
    };
    for g in 0..count {
        let of_group: Vec<usize> = (0..count).filter(|i| group[*i] == g).collect();
        let mut taken: Vec<[f64; 2]> = of_group
            .iter()
            .flat_map(|i| rib.inside_convex(&openings[*i].1))
            .collect();
        taken.sort_by(|a, b| a[0].total_cmp(&b[0]));
        // What is left between the parts taken, round the outline.
        let mut left: Vec<[f64; 2]> = Vec::new();
        let mut at = 0.0;
        for [from, to] in &taken {
            if *from - at > NO_PART {
                left.push([at, *from]);
            }
            at = to.max(at);
        }
        if whole - at > NO_PART {
            left.push([at, whole]);
        }
        // The first and the last piece are one over the first point.
        let over =
            left.len() > 1 && left[0][0] <= NO_PART && left[left.len() - 1][1] >= whole - NO_PART;
        let pieces = if over { left.len() - 1 } else { left.len() };
        if pieces > 1 || (left.is_empty() && !taken.is_empty()) {
            let ends = left
                .iter()
                .flatten()
                .filter(|at| **at > NO_PART && **at < whole - NO_PART);
            cuts.parting.extend(ends.map(|at| rib.point(*at)));
            cuts.spars
                .extend(of_group.iter().map(|i| openings[*i].0.spar));
        }
    }
    (!cuts.spars.is_empty()).then_some(cuts)
}

/// Whether two openings have a part of the rib in common: slots may meet
/// outside it.
fn overlap(rib: &Outline, a: &Outline, b: &Outline) -> bool {
    if !a.near(b, 0.0) {
        return false;
    }
    let points = common(a, b);
    let double_area: f64 = (0..points.len())
        .map(|i| vec2::cross(points[i], points[(i + 1) % points.len()]))
        .sum();
    if double_area <= 2.0 * CONTACT * CONTACT {
        return false;
    }
    let part = Outline::polygon(points);
    part.points.iter().any(|p| rib.contains(*p)) || !rib.inside_convex(&part).is_empty()
}

/// The findings about one rib and its openings. `minimum` is the least
/// material wanted between an opening and the outline or another opening.
pub fn rib_findings(
    key: RibKey,
    seat: &Seat,
    outline: &RibOutline,
    openings: &[Opening],
    minimum: f64,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    let place = |points: &[[f64; 2]]| -> Vec<Vec3> {
        points.iter().map(|p| outline.plane.point(*p)).collect()
    };
    let mut add = |kind, spars: Vec<u32>, message: &str, points, amount| {
        findings.push(Finding {
            kind,
            rib: Some(key),
            spars,
            parts: Vec::new(),
            message: message.to_owned(),
            points,
            amount,
        });
    };
    if outline.past_end {
        add(
            FindingKind::PastEnd,
            Vec::new(),
            "A rib that leans goes past the end of the wing's panels.",
            vec![seat.at],
            None,
        );
    }
    if openings.is_empty() {
        return findings;
    }
    let rib = Outline::of(&outline.segments);
    let shapes: Vec<(&Opening, Outline)> = openings
        .iter()
        .map(|o| (o, Outline::of(&o.outline)))
        .collect();
    let least = if minimum.is_finite() {
        minimum.max(0.0)
    } else {
        0.0
    };
    for (i, (opening, shape)) in shapes.iter().enumerate() {
        let spar = opening.spar;
        let closed = opening.kind == CutoutKind::Hole;
        if closed && !is_inside(&rib, shape) {
            let through: Vec<[f64; 2]> = rib
                .inside_convex(shape)
                .iter()
                .flatten()
                .map(|at| rib.point(*at))
                .collect();
            add(
                FindingKind::SurfaceExit,
                vec![spar],
                "The opening for a spar breaks through the rib's outline, although it is a hole.",
                place(&through),
                None,
            );
        } else {
            // All round, but where a slot or a recess is open.
            let kept = |segment: usize| {
                let name = &outline.segments[segment].name;
                match opening.kind {
                    CutoutKind::SlotAbove | CutoutKind::RecessUpper => !name.starts_with("upper"),
                    CutoutKind::SlotBelow | CutoutKind::RecessLower => !name.starts_with("lower"),
                    CutoutKind::Hole | CutoutKind::None => true,
                }
            };
            match rib.distance(shape, least.max(CROSSES), &kept) {
                Some((left, _)) if left < CROSSES => {
                    let through: Vec<[f64; 2]> = rib
                        .inside_convex(shape)
                        .iter()
                        .filter(|part| kept(rib.of[part[0] as usize]))
                        .flatten()
                        .map(|at| rib.point(*at))
                        .collect();
                    add(
                        FindingKind::SurfaceExit,
                        vec![spar],
                        "The opening for a spar breaks through the rib's outline on a side where \
                         a slot or a recess is closed.",
                        place(&through),
                        None,
                    );
                }
                Some((left, ends)) => add(
                    FindingKind::LittleMaterial,
                    vec![spar],
                    "Less than the least material wanted is left between the opening for a spar \
                     and the rib's outline.",
                    place(&ends),
                    Some(left),
                ),
                None => {}
            }
        }
        for (other, second) in &shapes[..i] {
            let spars = vec![other.spar, spar];
            if overlap(&rib, second, shape) {
                add(
                    FindingKind::OverlappingOpenings,
                    spars,
                    "The openings for two spars run into each other in a rib.",
                    place(&common(second, shape)),
                    None,
                );
            } else if let Some((left, ends)) = second.distance(shape, least, &|_| true) {
                add(
                    FindingKind::LittleMaterial,
                    spars,
                    "Less than the least material wanted is left between the openings for two \
                     spars in a rib.",
                    place(&ends),
                    Some(left),
                );
            }
        }
    }
    if let Some(cuts) = parting(&rib, &shapes) {
        add(
            FindingKind::Disconnected,
            cuts.spars,
            "The openings for the spars part a rib into pieces.",
            place(&cuts.parting),
            None,
        );
    }
    findings
}

/// The nose of the wing's section at `z`, and from it to the trailing edge.
fn chord_line(wing: &Wing, z: f64) -> (Vec3, Vec3) {
    let nose = wing.chord_point(z, 0.0);
    (nose, sub(wing.chord_point(z, 1.0), nose))
}

/// A place along the span with what the checks need of it.
struct Place<'a> {
    wing: &'a Wing,
    skin: Allowances,
    z: f64,
    nose: Vec3,
    /// From the nose to the trailing edge.
    chord: Vec3,
}

impl<'a> Place<'a> {
    fn new(wing: &'a Wing, skin: Allowances, z: f64) -> Self {
        let (nose, chord) = chord_line(wing, z);
        Self {
            wing,
            skin,
            z,
            nose,
            chord,
        }
    }

    /// The nose and the chord at a point: the place's own, but for a member
    /// that runs along the wing's section.
    fn chord_at(&self, z: f64) -> (Vec3, Vec3) {
        if (z - self.z).abs() < 1e-9 {
            (self.nose, self.chord)
        } else {
            chord_line(self.wing, z)
        }
    }

    /// How far `p` is out of the envelope of one of the wing's surfaces,
    /// negative inside, and the surface's normal at its foot.
    fn outside(&self, side: Side, p: Vec3) -> Option<(f64, Vec3)> {
        let (nose, chord) = self.chord_at(p[2]);
        let ratio = dot(sub(p, nose), chord) / dot(chord, chord);
        let u = ratio.clamp(0.0, 1.0).sqrt();
        let (depth, normal) = depth_under(self.wing, side, u, p[2], p)?;
        Some((self.skin.of(side) - depth, normal))
    }

    /// How far `p` is in front of the nose or behind the trailing edge,
    /// negative between them; or past the wing's ends.
    fn beyond(&self, p: Vec3) -> f64 {
        let (nose, chord) = self.chord_at(p[2]);
        let length = norm(chord);
        let along = dot(sub(p, nose), chord) / length;
        (-along)
            .max(along - length)
            .max(-p[2])
            .max(p[2] - self.wing.half_span())
    }
}

/// The greater of two excursions.
fn farther(best: &mut Option<(f64, Vec3)>, far: f64, at: Vec3) {
    if best.is_none_or(|b| far > b.0) {
        *best = Some((far, at));
    }
}

/// Where a round section gets farthest out of the envelope: of eight places
/// the farthest, and from there each next one where the ellipse reaches
/// farthest along the surface's normal, until it stays.
fn round_out(place: &Place<'_>, plane: &Plane, ellipse: &Ellipse, best: &mut Option<(f64, Vec3)>) {
    const PLACES: usize = 8;
    const STEPS: usize = 12;
    let point = |t: f64| plane.point(ellipse.point(t));
    let reach = |way: Vec3| {
        let way = plane.along(way);
        point(ellipse.farthest(way[1].atan2(way[0])))
    };
    for p in [reach(place.chord), reach(scale(place.chord, -1.0))] {
        farther(best, place.beyond(p), p);
    }
    for side in [Side::Upper, Side::Lower] {
        let mut most: Option<(f64, Vec3, Vec3)> = None;
        for i in 0..PLACES {
            let p = point(TAU * i as f64 / PLACES as f64);
            if let Some((far, normal)) = place.outside(side, p)
                && most.is_none_or(|m| far > m.0)
            {
                most = Some((far, p, normal));
            }
        }
        let Some((mut far, at, mut normal)) = most else {
            continue;
        };
        farther(best, far, at);
        for _ in 0..STEPS {
            let p = reach(normal);
            let Some((now, turned)) = place.outside(side, p) else {
                break;
            };
            farther(best, now, p);
            let still = (now - far).abs() < 1e-7;
            (far, normal) = (now, turned);
            if still {
                break;
            }
        }
    }
}

/// Where a section with corners gets farthest out of the envelope: at a
/// corner, or on a side where the surface comes nearest to it and goes away
/// again, its normal square to the side.
fn corners_out(place: &Place<'_>, corners: [Vec3; 4], best: &mut Option<(f64, Vec3)>) {
    const PARTS: usize = 4;
    for (i, a) in corners.iter().enumerate() {
        let way = sub(corners[(i + 1) % 4], *a);
        let at = |share: f64| add_scaled(*a, way, share);
        farther(best, place.beyond(*a), *a);
        for side in [Side::Upper, Side::Lower] {
            // How much farther out a step along the side gets.
            let slope = |share: f64| Some(dot(place.outside(side, at(share))?.1, way));
            let mut before: Option<(f64, f64)> = None;
            for k in 0..=PARTS {
                let share = k as f64 / PARTS as f64;
                let Some((far, normal)) = place.outside(side, at(share)) else {
                    continue;
                };
                farther(best, far, at(share));
                let now = dot(normal, way);
                if let Some((last, was)) = before
                    && was > 0.0
                    && now < 0.0
                    && let Some(top) = root(&slope, last, share)
                    && let Some((far, _)) = place.outside(side, at(top))
                {
                    farther(best, far, at(top));
                }
                before = Some((share, now));
            }
        }
    }
}

/// The greatest excursion of a member out of the envelope, and where: in
/// the sections at the run's ends, at the wing's stations and between.
pub(crate) fn excursion(wing: &Wing, skin: Allowances, member: &Member) -> Option<(f64, Vec3)> {
    // One that follows the wing has its bends near together.
    let parts = if member.runs.len() > 16 { 1 } else { 8 };
    let mut best: Option<(f64, Vec3)> = None;
    for (i, run) in member.runs.iter().enumerate() {
        let (from, to) = (run.from[2], run.to[2]);
        // The run before ends in the section this one starts in.
        let mut places: Vec<f64> = (i32::from(parts == 1 && i > 0)..=parts)
            .map(|i| from + (to - from) * f64::from(i) / f64::from(parts))
            .collect();
        let inside = |z: &f64| *z > from.min(to) && *z < from.max(to);
        places.extend(wing.stations().iter().map(|s| s.z).filter(inside));
        for z in places {
            let place = Place::new(wing, skin, z);
            let level = Plane {
                origin: [0.0, 0.0, z],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
            };
            let levels = [level];
            let planes: &[Plane] = if run.cut(&level).is_some() {
                &levels
            } else {
                // A path of its own may run along the wing's section: there
                // its ends are looked at.
                &run.ends
            };
            for plane in planes {
                match run.cut(plane) {
                    Some(Flat::Round(ellipse)) => round_out(&place, plane, &ellipse, &mut best),
                    Some(Flat::Corners(corners)) => {
                        corners_out(&place, corners.map(|p| plane.point(p)), &mut best);
                    }
                    None => {}
                }
            }
        }
    }
    best.filter(|b| b.0 > CONTACT)
}

/// A run as a convex body: what bounds it.
struct Body<'a> {
    run: &'a Run,
    /// The axis for a round one, the edges along it for a cornered one, and
    /// that one's edges round its ends.
    lines: Vec<[Vec3; 2]>,
    low: Vec3,
    high: Vec3,
}

impl<'a> Body<'a> {
    fn new(run: &'a Run) -> Self {
        let mut lines = lengthways(run);
        if let RunSection::Corners { outer, .. } = &run.section {
            for corners in outer {
                lines.extend((0..4).map(|i| [corners[i], corners[(i + 1) % 4]]));
            }
        }
        let mut body = Self {
            run,
            lines,
            low: [0.0; 3],
            high: [0.0; 3],
        };
        for k in 0..3 {
            let mut along = [0.0; 3];
            along[k] = 1.0;
            [body.low[k], body.high[k]] = body.reach(along);
        }
        body
    }

    fn near(&self, other: &Self) -> bool {
        (0..3).all(|k| self.low[k] <= other.high[k] && other.low[k] <= self.high[k])
    }

    /// From where to where it reaches along a unit vector: it is the hull of
    /// its sections in the planes of its ends.
    fn reach(&self, along: Vec3) -> [f64; 2] {
        let ([a, b], [c, d]) = (self.run.extent(0, along), self.run.extent(1, along));
        [a.min(c), b.max(d)]
    }

    /// The point that reaches farthest along a unit vector.
    fn farthest(&self, along: Vec3) -> Vec3 {
        let [a, b] = [0, 1].map(|end| self.run.farthest(end, along));
        if dot(a, along) >= dot(b, along) { a } else { b }
    }

    /// The directions square to its faces; of a round one's side two of them.
    fn faces(&self) -> Vec<Vec3> {
        let mut faces: Vec<Vec3> = self.run.ends.iter().map(Plane::normal).collect();
        match &self.run.section {
            RunSection::Round { .. } => {
                let square = Plane::across(self.run.axis(), self.run.from);
                faces.extend(square.iter().flat_map(|p| [p.x_axis, p.y_axis]));
            }
            RunSection::Corners { outer, .. } => faces.extend((0..4).filter_map(|i| {
                let j = (i + 1) % 4;
                unit(cross(
                    sub(outer[0][j], outer[0][i]),
                    sub(outer[1][i], outer[0][i]),
                ))
            })),
        }
        faces
    }
}

/// The lines along a run that bound it: its axis when it is round, its four
/// edges when it has corners.
fn lengthways(run: &Run) -> Vec<[Vec3; 2]> {
    match &run.section {
        RunSection::Round { .. } => vec![[run.from, run.to]],
        RunSection::Corners { outer, .. } => (0..4).map(|i| [outer[0][i], outer[1][i]]).collect(),
    }
}

/// Whether a run lies in the bore of another, as a joiner in its tube: as
/// far as it is between that one's ends.
fn in_bore(run: &Run, tube: &Run) -> bool {
    let axis = tube.axis();
    let length = dot(sub(tube.to, tube.from), axis);
    let radius = match &run.section {
        RunSection::Round { radius, .. } => *radius,
        RunSection::Corners { .. } => 0.0,
    };
    // How far from the bore's wall a point is, inwards.
    let depth = |p: Vec3| -> f64 {
        match &tube.section {
            RunSection::Round { bore, .. } => {
                let off = sub(p, tube.from);
                bore.unwrap_or(0.0) - norm(add_scaled(off, axis, -dot(off, axis)))
            }
            RunSection::Corners { bore: None, .. } => f64::NEG_INFINITY,
            RunSection::Corners { bore: Some(b), .. } => (0..4)
                .filter_map(|i| {
                    let j = (i + 1) % 4;
                    // The corners go round clockwise seen from outside the
                    // wing: this is the wall's normal inwards.
                    let inwards = unit(cross(sub(b[0][j], b[0][i]), sub(b[1][i], b[0][i])))?;
                    Some(dot(sub(p, b[0][i]), inwards))
                })
                .fold(f64::INFINITY, f64::min),
        }
    };
    lengthways(run).into_iter().all(|[a, b]| {
        let (from, to) = (dot(sub(a, tube.from), axis), dot(sub(b, tube.from), axis));
        // The part of the line between the tube's ends.
        let at = |along: f64| -> Vec3 {
            let share = if (to - from).abs() > 1e-9 {
                ((along - from) / (to - from)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            add_scaled(a, sub(b, a), share)
        };
        [at(0.0), at(length)]
            .into_iter()
            .all(|p| depth(p) >= radius - CONTACT)
    })
}

/// The nearest points of two segments.
fn nearest([a, b]: [Vec3; 2], [c, d]: [Vec3; 2]) -> [Vec3; 2] {
    let (r, s, w) = (sub(b, a), sub(d, c), sub(a, c));
    let (rr, ss, rs) = (dot(r, r), dot(s, s), dot(r, s));
    let (rw, sw) = (dot(r, w), dot(s, w));
    let det = rr * ss - rs * rs;
    let mut t = if det > 1e-12 * rr * ss {
        ((rs * sw - ss * rw) / det).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let mut u = if ss > 0.0 {
        ((rs * t + sw) / ss).clamp(0.0, 1.0)
    } else {
        0.0
    };
    if rr > 0.0 {
        t = ((rs * u - rw) / rr).clamp(0.0, 1.0);
    }
    if ss > 0.0 {
        u = ((rs * t + sw) / ss).clamp(0.0, 1.0);
    }
    [add_scaled(a, r, t), add_scaled(c, s, u)]
}

/// How deep two bodies stand in each other: the least of their overlaps in
/// the directions square to a face of one, to an edge of each, and between
/// the nearest points of two lines. None when they are apart, by one of
/// these or, at a round one's edge, by any other direction.
fn overlap_of(a: &Body<'_>, b: &Body<'_>) -> Option<f64> {
    let mut least = f64::INFINITY;
    let mut part = |along: Vec3| -> bool {
        let ([a0, a1], [b0, b1]) = (a.reach(along), b.reach(along));
        least = least.min((a1 - b0).min(b1 - a0));
        least <= 0.0
    };
    if a.faces().into_iter().chain(b.faces()).any(&mut part) {
        return None;
    }
    for p in &a.lines {
        for q in &b.lines {
            let across = unit(cross(sub(p[1], p[0]), sub(q[1], q[0])));
            let [near, far] = nearest(*p, *q);
            let between = unit(sub(far, near));
            if across.into_iter().chain(between).any(&mut part) {
                return None;
            }
        }
    }
    (!apart(a, b)).then_some(least)
}

/// The point nearest to the origin of the hull of up to four points, and
/// those of them it lies between.
fn nearest_to_origin(points: &[Vec3]) -> (Vec3, Vec<Vec3>) {
    let mut best: Option<(f64, Vec3, Vec<Vec3>)> = None;
    for chosen in 1u32..(1 << points.len()) {
        let some: Vec<Vec3> = (0..points.len())
            .filter(|i| (chosen >> i) & 1 == 1)
            .map(|i| points[i])
            .collect();
        let Some(at) = square_to_origin(&some) else {
            continue;
        };
        let far = dot(at, at);
        if best.as_ref().is_none_or(|b| far < b.0) {
            best = Some((far, at, some));
        }
    }
    best.map_or(([0.0; 3], Vec::new()), |(_, at, some)| (at, some))
}

/// The point nearest to the origin of the line, the plane or the space
/// through these points, when it lies between them.
fn square_to_origin(points: &[Vec3]) -> Option<Vec3> {
    let (first, others) = points.split_first()?;
    let edges: Vec<Vec3> = others.iter().map(|p| sub(*p, *first)).collect();
    // Square to every edge: a small linear system, by elimination.
    let count = edges.len();
    let mut rows = [[0.0; 4]; 3];
    for (row, e) in rows.iter_mut().zip(&edges) {
        for (value, f) in row.iter_mut().zip(&edges) {
            *value = dot(*e, *f);
        }
        row[3] = -dot(*e, *first);
    }
    for i in 0..count {
        let pivot = (i..count).max_by(|a, b| rows[*a][i].abs().total_cmp(&rows[*b][i].abs()))?;
        rows.swap(i, pivot);
        let top = rows[i];
        if top[i].abs() <= 1e-14 * dot(edges[i], edges[i]) {
            return None;
        }
        for (k, row) in rows.iter_mut().enumerate().take(count) {
            if k != i {
                let part = row[i] / top[i];
                for (value, t) in row.iter_mut().zip(top) {
                    *value -= part * t;
                }
            }
        }
    }
    let (mut at, mut sum) = (*first, 0.0);
    for (i, edge) in edges.iter().enumerate() {
        let share = rows[i][3] / rows[i][i];
        if share < 0.0 {
            return None;
        }
        sum += share;
        at = add_scaled(at, *edge, share);
    }
    (sum <= 1.0).then_some(at)
}

/// Whether any plane parts two bodies (Gilbert, Johnson and Keerthi): their
/// difference is a convex body too, and a simplex in it moves towards the
/// origin until it holds it or a direction shows that it is outside.
fn apart(a: &Body<'_>, b: &Body<'_>) -> bool {
    let mut simplex: Vec<Vec3> = Vec::with_capacity(4);
    let mut at = sub(a.run.from, b.run.from);
    for _ in 0..64 {
        let Some(towards) = unit(scale(at, -1.0)).filter(|_| norm(at) > 1e-9) else {
            return false;
        };
        let next = sub(a.farthest(towards), b.farthest(scale(towards, -1.0)));
        if dot(next, towards) < 0.0 {
            return true;
        }
        if simplex.iter().any(|p| distance(*p, next) <= 1e-12) {
            return false;
        }
        simplex.push(next);
        (at, simplex) = nearest_to_origin(&simplex);
        if simplex.len() == 4 {
            return false;
        }
    }
    false
}

/// Two pieces of a spar whose sections are farther apart in the station's
/// plane than this share of their thinner side are told.
const TURNED: f64 = 0.1;

/// What does not go on from a piece of a spar, one of those with a body for
/// each panel, to its next one: a gap, or a section turned about the axis.
/// (A bend alone is none: both are cut off in the station's plane, and the
/// opening there clears both.)
fn transition(a: &Member, b: &Member) -> Option<Finding> {
    let (before, after) = (a.runs.last()?, b.runs.first()?);
    let finding = |message: &str, points, amount| Finding {
        kind: FindingKind::PanelTransition,
        rib: None,
        spars: vec![a.spar],
        parts: Vec::new(),
        message: message.to_owned(),
        points,
        amount: Some(amount),
    };
    if after.from[2] - before.to[2] > CROSSES {
        return Some(finding(
            "A spar has a gap where it passes a wing panel that the structure leaves out: choose \
             that panel too, or give the spar another path.",
            vec![before.to, after.from],
            distance(before.to, after.from),
        ));
    }
    let (RunSection::Corners { outer: a, .. }, RunSection::Corners { outer: b, .. }) =
        (&before.section, &after.section)
    else {
        return None;
    };
    let [end, start] = [&a[1], &b[0]];
    let upper = |c: &[Vec3; 4]| unit(sub(c[1], c[0]));
    // Twice the sine of half the angle between the two: how far the end of
    // a unit vector goes.
    let turn = distance(upper(end)?, upper(start)?);
    let corner =
        |c: &[Vec3; 4], middle: Vec3| c.iter().map(|p| distance(*p, middle)).fold(0.0, f64::max);
    let step = turn * corner(end, before.to).min(corner(start, after.from));
    let thin = distance(end[0], end[1]).min(distance(end[1], end[2]));
    (step > TURNED * thin).then(|| {
        finding(
            "Two pieces of a spar are turned against each other where two wing panels meet: let \
             the spar follow the wing in one piece, or make it narrower.",
            vec![before.to],
            step,
        )
    })
}

/// How deep two members stand in each other, and where; None where they do
/// not, or where one lies in the other's bore.
pub(crate) fn clash(a: &Member, b: &Member) -> Option<(f64, Vec3)> {
    let mut deepest: Option<(f64, Vec3)> = None;
    let others: Vec<Body<'_>> = b.runs.iter().map(Body::new).collect();
    for p in a.runs.iter().map(Body::new) {
        for q in others.iter().filter(|q| p.near(q)) {
            let Some(deep) = overlap_of(&p, q) else {
                continue;
            };
            let fits = in_bore(p.run, q.run) || in_bore(q.run, p.run);
            if deep > CONTACT && !fits && deepest.is_none_or(|d| deep > d.0) {
                let [m, n] = nearest([p.run.from, p.run.to], [q.run.from, q.run.to]);
                deepest = Some((deep, scale(add(m, n), 0.5)));
            }
        }
    }
    deepest
}

/// The findings about the members of all spars on one half: out of the
/// envelope, from one panel to the next, and through each other.
pub fn member_findings(
    wing: &Wing,
    skin: Allowances,
    members: &[Member],
) -> Result<Vec<Finding>, String> {
    member_findings_under(wing, &|_| skin, members)
}

/// [`member_findings`] where what the skin takes is not the same for all
/// members.
pub fn member_findings_under(
    wing: &Wing,
    skin: &dyn Fn(&Member) -> Allowances,
    members: &[Member],
) -> Result<Vec<Finding>, String> {
    let mut findings = Vec::new();
    for member in members {
        if let Some((far, at)) = excursion(wing, skin(member), member) {
            findings.push(Finding {
                kind: FindingKind::Envelope,
                rib: None,
                spars: vec![member.spar],
                parts: Vec::new(),
                message: "A spar stands out of the room the skin leaves inside the wing."
                    .to_owned(),
                points: vec![at],
                amount: Some(far),
            });
        }
    }
    // A spar's members come one after the other, from the root.
    let next = members.windows(2).filter(|w| w[0].spar == w[1].spar);
    findings.extend(next.filter_map(|w| transition(&w[0], &w[1])));
    let bodies: Vec<Vec<Body<'_>>> = members
        .iter()
        .map(|m| m.runs.iter().map(Body::new).collect())
        .collect();
    for (i, (a, a_bodies)) in members.iter().zip(&bodies).enumerate() {
        for (b, b_bodies) in members.iter().zip(&bodies).take(i) {
            // A spar's own members meet end to end.
            if a.spar == b.spar {
                continue;
            }
            // A web that ends under a flat cap stands into its hollow.
            let contact = match (a.against, b.against) {
                (Against::Cap { hollow }, Against::Web)
                | (Against::Web, Against::Cap { hollow }) => CONTACT + hollow,
                _ => CONTACT,
            };
            let mut deepest: Option<(f64, Vec3)> = None;
            for p in a_bodies {
                for q in b_bodies.iter().filter(|q| p.near(q)) {
                    let Some(deep) = overlap_of(p, q) else {
                        continue;
                    };
                    let fits = in_bore(p.run, q.run) || in_bore(q.run, p.run);
                    if deep > contact && !fits && deepest.is_none_or(|d| deep > d.0) {
                        let [m, n] = nearest([p.run.from, p.run.to], [q.run.from, q.run.to]);
                        deepest = Some((deep, scale(add(m, n), 0.5)));
                    }
                }
            }
            if let Some((deep, at)) = deepest {
                findings.push(Finding {
                    kind: FindingKind::SparInterference,
                    rib: None,
                    spars: vec![b.spar, a.spar],
                    parts: Vec::new(),
                    message: "Two spars run through each other.".to_owned(),
                    points: vec![at],
                    amount: Some(deep),
                });
            }
        }
    }
    Ok(findings)
}
