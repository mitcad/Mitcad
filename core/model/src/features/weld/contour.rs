// SPDX-License-Identifier: MIT
//! What a weld's section has besides its straight sides (mitcad#8210;
//! reference/solid-features.md "Gap, bevel height and contour of a weld"):
//!
//! - **The contour**: the bead's face is an arc through both toes
//!   ([`Face`]), `rise` mm out of the straight line between them (convex) or
//!   into the bead (concave). An arc that would run into a part beside its
//!   toes, or that is more than half a circle, is refused.
//! - **A fillet's bevel height and gap** ([`fillet_section`]): the bevel in
//!   the first part runs from the penetration's end up to the bevel height on
//!   the side face; above it the bead lies on the side face. The gap is a slot
//!   along the other part's face from the bevel to its depth.
//! - **A groove's gap depth and cap** ([`deepened`], [`capped`]): the slot
//!   under the groove's root, and the cap over its mouth, whose toes lie on
//!   the parts' surface the overlap beyond the mouth.
//!
//! Where the bead is not what is taken out of the parts (a gap left empty, a
//! cap, a bead that lies on a side face) the section says so in
//! [`Section::cut`]. Beside round surfaces (a tube rolled of sheet) no
//! straight line lies on them: the cap then reaches into the parts
//! ([`Section::raw`]), and the parts are cut from the bead ([`super::fitted`]).

use mitcad_vec3::{add, scale};

use super::seam::Pair;
use super::{
    Joint, Kernel, LEG_PIECES, Legs, Miss, ON_PART, OnFace, ProfileRegion, SAME_POINT, STEP,
    Section, SegmentGeometry, SketchFrame, V3, Values, facing, fillet_outline, polygon,
    polygon_area, polygon_centroid,
};

type P2 = [f64; 2];

/// A lower contour than this (mm) is a flat one.
pub(super) const LEAST_RISE: f64 = 1e-6;
/// The arc's steps where it is drawn as a polyline.
const ARC_STEPS: usize = 12;
/// How near (mm) the parts' surface lies to a flat one beside a groove.
const FLAT_SURFACE: f64 = 1e-6;

/// The bead's face as an arc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Face {
    /// The outline's side that is the face: from this corner to the next.
    pub(super) from: usize,
    /// How far the arc's middle lies out of the straight side, mm: more than
    /// 0 out of the bead, less into it.
    pub(super) rise: f64,
}

/// The circle a face lies on.
struct Arc {
    center: P2,
    radius: f64,
    /// Half its angle, radians.
    half: f64,
    /// The unit vectors from the center to the arc's middle, and along the
    /// side.
    middle: P2,
    along: P2,
}

fn minus(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn far(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The radius of an arc `rise` high over a side `length` long and half its
/// angle.
pub(super) fn arc_over(length: f64, rise: f64) -> (f64, f64) {
    let h = rise.abs();
    (
        (length * length / 4.0 + h * h) / (2.0 * h),
        2.0 * (2.0 * h / length).atan(),
    )
}

impl Face {
    fn ends(self, outline: &[P2]) -> (P2, P2) {
        (outline[self.from], outline[(self.from + 1) % outline.len()])
    }

    fn arc(self, outline: &[P2]) -> Arc {
        let (a, b) = self.ends(outline);
        let length = far(a, b);
        let along = [(b[0] - a[0]) / length, (b[1] - a[1]) / length];
        // Out of the bead: to the right of its way round counter-clockwise.
        let turn = if polygon_area(outline) < 0.0 {
            -self.rise.signum()
        } else {
            self.rise.signum()
        };
        let middle = [turn * along[1], -turn * along[0]];
        let (radius, half) = arc_over(length, self.rise);
        let off = self.rise.abs() - radius;
        Arc {
            center: [
                (a[0] + b[0]) / 2.0 + middle[0] * off,
                (a[1] + b[1]) / 2.0 + middle[1] * off,
            ],
            radius,
            half,
            middle,
            along,
        }
    }

    /// The arc's middle.
    pub(super) fn crown(self, outline: &[P2]) -> P2 {
        self.arc(outline).at(0.0)
    }

    /// The area between the arc and the straight side (less than 0 for a
    /// hollow face) and its centroid.
    fn segment(self, outline: &[P2]) -> (f64, P2) {
        let (a, b) = self.ends(outline);
        let arc = self.arc(outline);
        let (length, h) = (far(a, b), self.rise.abs());
        let (area, off) = if arc.half < 1e-2 {
            // Nearly flat: the exact terms would cancel each other out.
            (2.0 / 3.0 * length * h + h * h * h / (2.0 * length), 0.4 * h)
        } else {
            let (s, c) = arc.half.sin_cos();
            let part = arc.half - s * c;
            (
                arc.radius * arc.radius * part,
                arc.radius * (2.0 / 3.0 * s * s * s / part - c),
            )
        };
        (
            self.rise.signum() * area,
            [
                (a[0] + b[0]) / 2.0 + arc.middle[0] * off,
                (a[1] + b[1]) / 2.0 + arc.middle[1] * off,
            ],
        )
    }
}

impl Arc {
    /// The point `angle` from the arc's middle towards the side's end.
    fn at(&self, angle: f64) -> P2 {
        let (s, c) = angle.sin_cos();
        std::array::from_fn(|i| {
            self.center[i] + self.radius * (c * self.middle[i] + s * self.along[i])
        })
    }
}

/// Whether the arc `face` of the bead `outline` keeps out of the parts: at
/// most half a circle, and at each toe between the side of the bead there
/// (which runs on to `beside`) and the straight on of it.
fn keeps_out(outline: &[P2], face: Face, beside: [P2; 2]) -> bool {
    let (a, b) = face.ends(outline);
    let length = far(a, b);
    if length <= SAME_POINT {
        return false;
    }
    let half = arc_over(length, face.rise).1;
    let corner = |at: P2, on: P2, to: P2| {
        let (u, v) = (minus(on, at), minus(to, at));
        (u[0] * v[1] - u[1] * v[0])
            .abs()
            .atan2(u[0] * v[0] + u[1] * v[1])
    };
    let corners = [corner(a, beside[0], b), corner(b, beside[1], a)];
    if face.rise > 0.0 {
        half <= std::f64::consts::FRAC_PI_2 + 1e-9
            && corners
                .iter()
                .all(|c| half + c < std::f64::consts::PI - 1e-6)
    } else {
        let arc = face.arc(outline);
        corners.iter().all(|c| half < c - 1e-6)
            && outline
                .iter()
                .filter(|p| far(**p, a) > SAME_POINT && far(**p, b) > SAME_POINT)
                .all(|p| far(*p, arc.center) > arc.radius)
    }
}

/// The face `rise` high from the corner `from` of `outline`, none for a flat
/// one; or that it does not fit between the parts (`beside`: [`keeps_out`]).
pub(super) fn face_of(
    outline: &[P2],
    from: usize,
    rise: f64,
    beside: [P2; 2],
) -> Result<Option<Face>, Miss> {
    if rise.abs() <= LEAST_RISE {
        return Ok(None);
    }
    let face = Face { from, rise };
    if keeps_out(outline, face, beside) {
        Ok(Some(face))
    } else {
        Err(Miss::ContourTooHigh)
    }
}

/// Whether a hollow `face` of a bead `outline` clears `points`, places on the
/// parts' faces the bead lies on.
pub(super) fn clears_hollow(outline: &[P2], face: Face, points: &[P2]) -> bool {
    if face.rise >= 0.0 {
        return true;
    }
    let arc = face.arc(outline);
    points.iter().all(|p| far(*p, arc.center) > arc.radius)
}

impl Section {
    /// A section of straight sides, which is also what it takes out of the
    /// parts.
    pub(super) fn new(frame: SketchFrame, outline: Vec<P2>) -> Self {
        Section {
            frame,
            outline,
            face: None,
            cut: None,
            raw: None,
            covered: Vec::new(),
        }
    }

    /// What is taken out of the parts for it.
    pub(super) fn prepared(&self) -> &[P2] {
        self.cut.as_deref().unwrap_or(&self.outline)
    }

    /// Its area and centroid in its frame, the arc's with it.
    pub(super) fn moments(&self) -> (f64, P2) {
        let area = polygon_area(&self.outline).abs();
        let at = polygon_centroid(&self.outline);
        let Some(face) = self.face else {
            return (area, at);
        };
        let (more, off) = face.segment(&self.outline);
        let whole = area + more;
        if whole.abs() < 1e-12 {
            return (whole, at);
        }
        (
            whole,
            std::array::from_fn(|i| (area * at[i] + more * off[i]) / whole),
        )
    }

    /// Its outline as a closed polyline in the weld's coordinates.
    pub(super) fn ring(&self) -> Vec<V3> {
        let mut out = Vec::with_capacity(self.outline.len() + ARC_STEPS + 1);
        for (i, corner) in self.outline.iter().enumerate() {
            out.push(self.frame.point(*corner));
            if let Some(face) = self.face.filter(|face| face.from == i) {
                let arc = face.arc(&self.outline);
                out.extend((1..ARC_STEPS).map(|j| {
                    let f = 2.0 * j as f64 / ARC_STEPS as f64 - 1.0;
                    self.frame.point(arc.at(f * arc.half))
                }));
            }
        }
        out.push(out[0]);
        out
    }

    /// The points of it that draw a line along the bead, in its frame: its
    /// corners but those the bead itself covers, and the highest place of a
    /// convex face.
    pub(super) fn drawn(&self) -> Vec<P2> {
        self.outline
            .iter()
            .enumerate()
            .filter(|(i, _)| !self.covered.contains(i))
            .map(|(_, corner)| *corner)
            .chain(self.crown())
            .collect()
    }

    /// The highest place of a convex face, in its frame; none for another.
    pub(super) fn crown(&self) -> Option<P2> {
        self.face
            .filter(|face| face.rise > 0.0)
            .map(|face| face.crown(&self.outline))
    }

    /// Its bead as the profile of the curves `c<first>` …
    pub(super) fn region(&self, first: u32) -> ProfileRegion {
        profile(first, &self.outline, self.face)
    }

    /// The section turned, when need be, so that its frame's normal runs along
    /// `along` ([`facing`]).
    pub(super) fn facing(&self, along: V3) -> Section {
        let (frame, outline) = facing(self.frame, &self.outline, along);
        let turn = |outline: &[P2]| facing(self.frame, outline, along).1;
        Section {
            frame,
            outline,
            face: self.face,
            cut: self.cut.as_deref().map(turn),
            raw: self
                .raw
                .as_ref()
                .map(|(outline, face)| (turn(outline), *face)),
            covered: self.covered.clone(),
        }
    }
}

/// The closed profile of `outline`, the curves `c<first>` …, its side `face`
/// an arc.
pub(super) fn profile(first: u32, outline: &[P2], face: Option<Face>) -> ProfileRegion {
    bowed(polygon(first, outline), outline, face)
}

/// `region`, a profile of `outline`'s sides in the order of [`polygon`], with
/// the side `face` an arc.
pub(super) fn bowed(
    mut region: ProfileRegion,
    outline: &[P2],
    face: Option<Face>,
) -> ProfileRegion {
    let Some(face) = face else {
        return region;
    };
    let n = outline.len();
    let turned = polygon_area(outline) < 0.0;
    // (A polygon that runs clockwise is turned round.)
    let side = if turned {
        (2 * n - 2 - face.from) % n
    } else {
        face.from
    };
    let arc = face.arc(outline);
    // From the end the arc leaves counter-clockwise.
    let start = if turned == (face.rise > 0.0) {
        arc.at(arc.half)
    } else {
        arc.at(-arc.half)
    };
    let start = (start[1] - arc.center[1]).atan2(start[0] - arc.center[0]);
    region.loops[0].segments[side].geometry = SegmentGeometry::Arc {
        center: arc.center,
        radius: arc.radius,
        start_angle: start,
        end_angle: start + 2.0 * arc.half,
    };
    region
}

/// A fillet's section where the parts touch, in the frame of
/// [`fillet_outline`] (its y axis with it): the end of what it reaches under
/// the first part, the toe on the other part, the toe on the side face, and
/// where the bevel ends below that toe, or the bead fills a gap, the corners
/// from there back. Or why there is none.
pub(super) fn fillet_section(legs: Legs, origin: V3, d1: V3, d2: V3) -> Result<Section, Miss> {
    let (y, bare) = fillet_outline(legs, d1, d2).ok_or(Miss::NoOutline)?;
    let frame = SketchFrame {
        origin,
        x_axis: d1,
        y_axis: y,
    };
    let (under, toe, top) = (bare[0], bare[1], bare[2]);
    let mut section = Section::new(frame, bare);
    if legs.apart() {
        let up = legs.bevel / legs.up;
        let bevel = [top[0] * up, top[1] * up];
        let mut back = Vec::new();
        if legs.bevelled() {
            back.push(bevel);
            section.covered = vec![3];
        }
        let mut cut = vec![under, [0.0, 0.0], bevel];
        let mut filled = vec![under, toe, top];
        filled.extend(&back);
        if legs.slotted() {
            let part = legs.slot / bevel[1];
            if part > 1.0 + 1e-9 {
                return Err(Miss::GapTooHigh);
            }
            let mut slot = Vec::new();
            if part < 1.0 - 1e-9 {
                slot.push([
                    under[0] + (bevel[0] - under[0]) * part,
                    under[1] + (bevel[1] - under[1]) * part,
                ]);
            }
            slot.push([-legs.deep, legs.slot]);
            cut[0] = [-legs.deep, 0.0];
            cut.extend(&slot);
            if legs.fill {
                filled[0] = [-legs.deep, 0.0];
                filled.extend(&slot);
            }
        }
        section.outline = filled;
        section.cut = Some(cut);
    }
    section.face = face_of(&section.outline, 1, legs.rise, [[0.0; 2]; 2])?;
    Ok(section)
}

/// A groove's outline (the mouth on the first and on the second part, then
/// the root from the second to the first) deepened to `deep` by a slot from
/// its root, which is there as wide as `bottom` says.
pub(super) fn deepened(mut outline: Vec<P2>, bottom: P2, deep: f64) -> Vec<P2> {
    outline.splice(3..3, [[bottom[1], deep], [bottom[0], deep]]);
    outline
}

/// The groove's section in `frame` that takes `prepared` out of the parts,
/// its slot (the corners 3 and 4 when `slotted`) filled or left empty, with
/// its cap (mitcad#8210). The cap's toes are looked for on the parts' surface
/// all along the joint. Or why the cap does not fit there.
pub(super) fn capped<K: Kernel>(
    k: &K,
    values: &Values,
    joint: &Joint,
    (part, other): Pair<'_, K::Shape>,
    frame: SketchFrame,
    (prepared, slotted): (Vec<P2>, bool),
) -> Result<Result<Section, Miss>, String> {
    let mut bead = prepared.clone();
    if slotted && !values.fill {
        bead.drain(3..5);
    }
    let mut section = Section::new(frame, bead);
    if values.rise <= LEAST_RISE {
        if slotted && !values.fill {
            section.cut = Some(prepared);
        }
        return Ok(Ok(section));
    }
    let length = joint.path.length();
    let inset = STEP.min(length / 10.0);
    let level = prepared[0][1];
    let reach = values.size;
    // The surface's depth beside each edge of the mouth, all along.
    let mut toes = [[0.0; 2]; 2];
    let mut flat = true;
    for (i, solid, way) in [(0, part, -1.0), (1, other, 1.0)] {
        let x = prepared[i][0] + way * values.cap;
        // (Right on the edge of a square groove there is no surface.)
        let look = if values.cap > SAME_POINT {
            x
        } else {
            prepared[i][0] + way * SAME_POINT
        };
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for f in [0.0, 0.25, 0.5, 0.75, 1.0] {
            let motion = joint.path.motion((f * length).clamp(inset, length - inset));
            let at = |y: f64| motion.apply_point(frame.point([look, y]));
            let depth = solid
                .crossings(k, at(level - reach), at(level + reach))?
                .into_iter()
                .filter(|(_, enters)| *enters)
                .map(|(t, _)| level + (2.0 * t - 1.0) * reach)
                .min_by(|a, b| (a - level).abs().total_cmp(&(b - level).abs()));
            let Some(depth) = depth else {
                return Ok(Err(Miss::CapOff));
            };
            low = low.min(depth);
            high = high.max(depth);
        }
        if high - low > ON_PART {
            return Ok(Err(Miss::CapOff));
        }
        flat = flat && (low - level).abs().max((high - level).abs()) <= FLAT_SURFACE;
        toes[i] = [x, (low + high) / 2.0];
    }
    if flat {
        toes[0][1] = level;
        toes[1][1] = level;
    }
    // Over the surface at the joint, which a round one falls away from (or,
    // in a bore, rises beside).
    let rise = values.rise + (toes[0][1] + toes[1][1]) / 2.0 - if flat { level } else { 0.0 };
    if rise <= LEAST_RISE {
        return Ok(Err(Miss::ContourTooLow));
    }
    let overlaps = values.cap > SAME_POINT || !flat;
    if overlaps {
        let mut outline = toes.to_vec();
        outline.extend(&section.outline[1..]);
        outline.push(section.outline[0]);
        section.covered = vec![2, outline.len() - 1];
        section.outline = outline;
    }
    let face = Face { from: 0, rise };
    let (a, b) = face.ends(&section.outline);
    let half = arc_over(far(a, b), rise).1;
    if far(a, b) <= SAME_POINT || half > std::f64::consts::FRAC_PI_2 + 1e-9 {
        return Ok(Err(Miss::ContourTooHigh));
    }
    section.face = Some(face);
    if !flat {
        // Reaching into the parts beside the mouth, which are cut from it.
        let arc = face.arc(&section.outline);
        let on = (4.0 * STEP / arc.radius / half.sin()).min(half);
        let ends = [arc.at(-half - on), arc.at(half + on)];
        let n = section.outline.len();
        let walls = [
            (section.outline[n - 1], section.outline[n - 2]),
            (section.outline[2], section.outline[3]),
        ];
        let middle = walls.map(|(a, b)| [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]);
        let motion = joint.path.motion(joint.path.length() / 2.0);
        for (solid, end, inside) in [(part, ends[0], middle[0]), (other, ends[1], middle[1])] {
            let at = |p: P2| motion.apply_point(frame.point(p));
            let through = solid
                .crossings(k, at(end), at(inside))?
                .into_iter()
                .any(|(t, _)| t < 0.99);
            if through || !solid.inside(k, &[at(end)])?[0] {
                return Ok(Err(Miss::CapOff));
            }
        }
        let mut raw = vec![ends[0], ends[1], middle[1]];
        raw.extend(&section.outline[3..n - 1]);
        raw.push(middle[0]);
        // The same circle over the longer side.
        let off = {
            let center = [
                (ends[0][0] + ends[1][0]) / 2.0 - arc.center[0],
                (ends[0][1] + ends[1][1]) / 2.0 - arc.center[1],
            ];
            center[0] * arc.middle[0] + center[1] * arc.middle[1]
        };
        section.raw = Some((
            raw,
            Some(Face {
                from: 0,
                rise: arc.radius - off,
            }),
        ));
    }
    section.cut = Some(prepared);
    Ok(Ok(section))
}

/// Places in the first part a little over a fillet's gap, whose steps along
/// the contact face `deep` are: at its end, where the part must go on, and
/// before it. `up` is away from the other part.
pub(super) fn over_gap(legs: Legs, deep: &[OnFace], d1: V3, up: V3) -> [V3; 2] {
    [LEG_PIECES - 1, LEG_PIECES - 2].map(|i| {
        let off = add(scale(d1, STEP), scale(up, legs.slot + STEP));
        add(deep[i].0, off)
    })
}
