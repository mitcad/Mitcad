// SPDX-License-Identifier: MIT
//! A sheet part between its flat pattern and its finished shape
//! (mitcad#6759, Folding in Inspect; docs/sheet-metal.md, "Folding").
//!
//! An inspection: nothing here changes the design. A [`FoldingPlan`] is made
//! once from the body's sheet state and its evaluated Flat Pattern; a
//! [`Stage`] of it is then only arithmetic on the plan's points, so that a
//! slider can ask for one at every move.
//!
//! **The map of a bend.** The Flat Pattern gives a bend a strip as long as
//! its neutral surface, `BA = |θ| Rn`, whatever its method (a K-factor, a
//! bend table, an equation or a board's crease all end in the bend's own
//! `Rn`). Turned by the share `s` of its angle, the whole strip lies on the
//! neutral radius `Rn / s`: its developed length is the same at every
//! stage, at `s = 0` it is the flat strip and at `s = 1` the bend's
//! cylinder, exactly. A chart point keeps its `u` along the strip, its `v`
//! along the bend line and its depth, and what lies beyond the bend moves
//! rigidly with the strip's other tangent line. The formula is written with
//! `sin(x) / x`, so there is no large radius to lose digits by near 0.
//!
//! **Other faces.** A cylindrical face rolls the same way. A Contour Roll
//! keeps its chart with each arc on `1 / s` of its neutral radius
//! ([`RolledEmbedding::partly`]). A cone, an eccentric cone and a lofted
//! transition are a row of narrow strips between their generators or
//! rulings, which turn about them by the share `s` of the angle between
//! them; what a strip is not flat by grows in with `s`, so both ends are
//! exact.
//!
//! **The order.** One fold after the other in the sheet's Bend Order, an
//! equal part of the way each, or all of them together. Folds on one line
//! that hold the same two walls (a flange with a cut-out through its bend)
//! turn together: neither can turn alone. Rolled and formed faces, which
//! have no number, come last.

use std::collections::{BTreeMap, VecDeque};

use mitcad_vec3::{Vec3 as V3, add, cross, distance, norm, scale, sub, unit};

use super::flat::FlatFailure;
use super::folded::develop::{
    Station, bend_side, chart_point, domain_label, fused_seams, region_area, station,
};
use super::folded::{curved, lofted};
use super::*;

mod collision;
mod forms;
mod mesh;
#[cfg(test)]
mod tests;

pub use collision::{Collision, CollisionPlace};
pub use mesh::{Drawn, StageMesh};

/// How far a drawn curve may run from the exact one, mm.
const CHORD: f64 = 0.01;
/// The largest turn of a drawn arc between two of its points (radians).
const ARC_STEP: f64 = std::f64::consts::PI / 18.0;
/// The strips a conical face is drawn in.
const CONE_STRIPS: usize = 96;
/// Two bend lines this near (mm) are one, as the bend order ranks them.
const SAME_LINE: f64 = 0.01;
/// How far a ring of walls may open while a fold turns, mm.
const CLOSES: f64 = 1e-3;

/// Something of the sheet that turns: a bend, or the rolled and formed
/// faces together.
#[derive(Debug, Clone, PartialEq)]
pub struct Fold {
    /// None for the rolled and formed faces.
    pub bend: Option<BendId>,
    /// Its number in the Bend Order; none for one without a bend line.
    pub number: Option<usize>,
    /// Its signed angle in the finished part (radians); 0 for formed faces.
    pub angle: f64,
    /// Flat in the finished part: an Unfold opened it and nothing folded it
    /// back.
    pub open: bool,
}

/// One step of the folding: the folds that turn together (indices into
/// [`FoldingPlan::folds`]), the first one's angle told.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    pub folds: Vec<usize>,
}

/// Where a folding is: a share of the whole way, folds one after the other
/// or together.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Progress {
    /// 0 (the flat pattern) to 1 (the finished part).
    pub share: f64,
    pub together: bool,
}

/// A line that separates two strips of a chart: a straight one through
/// `at` with the unit normal `normal` towards the strips after it, or the
/// ray from the chart's origin at an angle (a cone's generator; `window`
/// is the angle the chart's material starts after).
#[derive(Debug, Clone, Copy)]
enum Cut {
    Line { at: [f64; 2], normal: [f64; 2] },
    Ray { angle: f64, window: f64 },
}

/// The angle of a chart point about the origin, from `window` on.
fn polar(p: [f64; 2], window: f64) -> f64 {
    let angle = p[1].atan2(p[0]);
    if angle < window {
        angle + std::f64::consts::TAU
    } else {
        angle
    }
}

impl Cut {
    /// Positive beyond the line, 0 on it.
    fn side(&self, p: [f64; 2]) -> f64 {
        match *self {
            Cut::Line { at, normal } => {
                let d = (p[0] - at[0]) * normal[0] + (p[1] - at[1]) * normal[1];
                if d.abs() <= 1e-9 { 0.0 } else { d }
            }
            Cut::Ray { angle, window } => {
                let radius = p[0].hypot(p[1]);
                let d = (polar(p, window) - angle) * radius;
                if d.abs() <= 1e-9 { 0.0 } else { d }
            }
        }
    }

    /// Where the segment between points on either side crosses the line.
    fn between(&self, a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
        let (d, e) = match *self {
            Cut::Line { .. } => (self.side(a), self.side(b)),
            Cut::Ray { angle, .. } => {
                let (s, c) = angle.sin_cos();
                (c * a[1] - s * a[0], c * b[1] - s * b[0])
            }
        };
        let t = if d == e {
            0.5
        } else {
            (d / (d - e)).clamp(0.0, 1.0)
        };
        [a[0] + t * (b[0] - a[0]), a[1] + t * (b[1] - a[1])]
    }
}

/// The strip a chart point lies in, among the strips `cuts` separate in
/// order.
fn strip_of(cuts: &[Cut], p: [f64; 2]) -> usize {
    cuts.iter()
        .position(|cut| cut.side(p) <= 0.0)
        .unwrap_or(cuts.len())
}

/// A bend's strip, or a cylindrical face.
#[derive(Debug, Clone)]
struct BendMap {
    fold: usize,
    /// The chart's `u` that stays with what it is reached from.
    entry: f64,
    neutral_radius: f64,
    /// The neutral surface behind the front, mm.
    neutral_depth: f64,
    /// The bend's axis lies towards the back (1) or the front (-1).
    axis_side: f64,
}

/// How two neighbouring strips of a formed face lie to each other: turned
/// about the line between them, in the flat layout.
#[derive(Debug, Clone)]
struct Hinge {
    fold: usize,
    at: V3,
    axis: V3,
    angle: f64,
    shift: V3,
}

impl Hinge {
    /// The rigid motion `t` as a turn about a line through `at` and a move.
    fn of(t: &Transform, at: V3, fold: usize) -> Self {
        let m = &t.linear;
        let v = [m[2][1] - m[1][2], m[0][2] - m[2][0], m[1][0] - m[0][1]];
        let (sin, cos) = (norm(v) / 2.0, (m[0][0] + m[1][1] + m[2][2] - 1.0) / 2.0);
        let axis = unit(v).unwrap_or([0.0, 0.0, 1.0]);
        Self {
            fold,
            at,
            axis,
            angle: sin.atan2(cos),
            shift: sub(t.apply_point(at), at),
        }
    }

    fn turned(&self, share: f64) -> Transform {
        let mut t = Transform::rotation(self.at, self.axis, self.angle * share)
            .unwrap_or(Transform::IDENTITY);
        t.translation = add(t.translation, scale(self.shift, share));
        t
    }
}

/// A formed face as strips: each one's rigid motion from the flat layout to
/// the finished part is the one before it and the hinge between them.
#[derive(Debug, Clone)]
struct StripMap {
    /// Between strip k and k + 1.
    hinges: Vec<Hinge>,
    /// The strip the flat layout touches the finished face in, and its
    /// (tiny) motion from one to the other.
    anchor: usize,
    anchored: Hinge,
    /// Every strip's whole motion.
    whole: Vec<Transform>,
}

/// A Contour Roll: its arcs' folds by their slots, and the chart point the
/// flat layout touches it at.
#[derive(Debug, Clone)]
struct RollMap {
    folds: Vec<Option<usize>>,
    at: [f64; 2],
}

#[derive(Debug, Clone)]
enum Map {
    Flat,
    Bend(BendMap),
    Strips(StripMap),
    Roll(RollMap),
}

/// A panel or bend of the sheet as the folding moves it.
#[derive(Debug, Clone)]
struct Domain {
    id: SheetDomainRef,
    regions: Vec<MaterialRegion>,
    /// Where it lies in the flat pattern, and in the finished part.
    flat: SheetEmbedding,
    finished: SheetEmbedding,
    map: Map,
    /// The domain it is reached from (an earlier one) and the chart point
    /// of that one's seam.
    parent: Option<(usize, [f64; 2])>,
    area: f64,
    /// The families of lines its drawing is cut along.
    cuts: Vec<Vec<Cut>>,
    /// Where its material goes on in another domain.
    seams: Vec<mesh::Seam>,
}

/// A seam no domain is reached by, which must stay closed: a chart point of
/// two domains that are one place.
#[derive(Debug, Clone)]
struct Closure {
    a: (usize, [f64; 2]),
    b: (usize, [f64; 2]),
}

/// A point of the sheet's material: where it is in its domain's chart, how
/// far behind the front, and (in a strip of a formed face) how far off its
/// strip the finished face has it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Material {
    domain: usize,
    strip: usize,
    at: [f64; 2],
    depth: f64,
    off: V3,
}

/// Everything the stages of one sheet body are made from.
#[derive(Debug, Clone)]
pub struct FoldingPlan {
    pub body: BodyUid,
    pub thickness: f64,
    pub folds: Vec<Fold>,
    /// The folds in their order; the numbered ones first.
    pub steps: Vec<Step>,
    /// What the stages do not show, or show another way, in words, each
    /// once.
    pub notes: Vec<String>,
    domains: Vec<Domain>,
    closures: Vec<Closure>,
    /// The volume beads and punched forms add to the faces' own.
    formed_volume: f64,
    mesh: StageMesh,
}

/// A domain's motion at one stage.
#[derive(Debug, Clone)]
enum Placed {
    Flat {
        moved: Transform,
        at: Station,
    },
    Bend {
        at: Station,
        entry: f64,
        /// 1 / (the neutral radius at this stage), 0 when flat.
        bent: f64,
        neutral_depth: f64,
        /// Towards the axis at the entry.
        inward: V3,
        axis_side: f64,
    },
    Strips {
        rigid: Vec<Transform>,
        share: f64,
    },
    Roll {
        roll: Box<RolledEmbedding>,
        moved: Transform,
    },
}

/// `sin(x) / x`.
fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-4 {
        1.0 - x * x / 6.0
    } else {
        x.sin() / x
    }
}

impl Placed {
    /// The front's point at a chart point and the unit directions of the
    /// chart's x and y and of the material there; for a formed face, of the
    /// strip.
    fn frame(&self, plan: &Domain, thickness: f64, at: [f64; 2], strip: usize) -> [V3; 4] {
        match self {
            Placed::Flat { at: s, .. } => [
                add(s.origin, add(scale(s.x, at[0]), scale(s.y, at[1]))),
                s.x,
                s.y,
                s.f,
            ],
            Placed::Bend {
                at: s,
                entry,
                bent,
                neutral_depth,
                inward,
                axis_side,
            } => {
                let run = at[0] - entry;
                let turned = run * bent;
                let (sin, cos) = turned.sin_cos();
                let x = add(scale(s.x, cos), scale(*inward, sin));
                let in_now = sub(scale(*inward, cos), scale(s.x, sin));
                let f = scale(in_now, *axis_side);
                let neutral = add(
                    add(s.origin, scale(s.f, *neutral_depth)),
                    add(
                        scale(s.x, run * sinc(turned)),
                        scale(*inward, run * (turned / 2.0).sin() * sinc(turned / 2.0)),
                    ),
                );
                let front = sub(neutral, scale(f, *neutral_depth));
                [add(front, scale(s.y, at[1])), x, s.y, f]
            }
            Placed::Strips { rigid, .. } => {
                let s = station(&plan.flat, 0.0, thickness);
                let front = add(s.origin, add(scale(s.x, at[0]), scale(s.y, at[1])));
                let t = &rigid[strip.min(rigid.len() - 1)];
                [
                    t.apply_point(front),
                    t.apply_vector(s.x),
                    t.apply_vector(s.y),
                    t.apply_vector(s.f),
                ]
            }
            Placed::Roll { roll, moved } => {
                let [o, x, y, f] = roll.tangent(at).unwrap_or([[f64::NAN; 3]; 4]);
                [
                    moved.apply_point(o),
                    moved.apply_vector(x),
                    moved.apply_vector(y),
                    moved.apply_vector(f),
                ]
            }
        }
    }

    fn point(&self, plan: &Domain, thickness: f64, m: &Material) -> V3 {
        match self {
            Placed::Strips { rigid, share } => {
                let flat = add(
                    chart_point(&plan.flat, m.at, m.depth, thickness),
                    scale(m.off, *share),
                );
                rigid[m.strip].apply_point(flat)
            }
            _ => {
                let [o, _, _, f] = self.frame(plan, thickness, m.at, m.strip);
                add(o, scale(f, m.depth))
            }
        }
    }

    /// The motion of the material near a chart point's front, from the flat
    /// layout.
    fn motion(&self, plan: &Domain, thickness: f64, at: [f64; 2]) -> Transform {
        if let Placed::Flat { moved, .. } = self {
            return *moved;
        }
        let strip = mesh::strip_at(plan, at);
        let s = station(&plan.flat, 0.0, thickness);
        let from = SketchFrame {
            origin: add(s.origin, add(scale(s.x, at[0]), scale(s.y, at[1]))),
            x_axis: s.x,
            y_axis: s.y,
        };
        let [origin, x_axis, y_axis, _] = self.frame(plan, thickness, at, strip);
        Transform::between_frames(
            &from,
            &SketchFrame {
                origin,
                x_axis,
                y_axis,
            },
        )
    }
}

/// The sheet at one stage of its folding.
#[derive(Debug, Clone)]
pub struct Stage<'a> {
    plan: &'a FoldingPlan,
    /// Each fold's share of its angle.
    pub shares: Vec<f64>,
    placed: Vec<Placed>,
}

fn told(message: String) -> FlatFailure {
    FlatFailure::told("invalid", message.clone(), message)
}

/// Why a sheet laid flat by triangulation has no stages.
const APPROXIMATE: &str = "this sheet is laid flat approximately, by triangles, so there is no \
     exact shape between its flat pattern and the finished part: Folding shows sheets whose faces \
     develop exactly";
/// Why a sheet with a crease along a curve (mitcad#6787) or a Swept Flange
/// (mitcad#6670) has no stages: neither turns about a straight bend line.
const ALONG_A_CURVE: &str = "Folding does not show a sheet that is folded along a curved line or \
     has a Swept Flange";
const NO_FOLDS: &str = "this sheet has no folds: its flat pattern is the finished part";
const RING: &str = "the walls of this sheet close a ring that does not stay closed while its folds \
     turn, so it cannot be shown part folded";

/// The chart point in the middle of a seam's side.
fn seam_middle(patch: &SheetPatch, side: &ShapePortSide) -> Result<[f64; 2], String> {
    let middle = (side.span.first + side.span.last) / 2.0;
    patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
        .find(|e| {
            let (lo, hi) = (
                e.curve.range.first.min(e.curve.range.last),
                e.curve.range.first.max(e.curve.range.last),
            );
            e.piece == side.boundary.piece && middle >= lo - 1e-9 && middle <= hi + 1e-9
        })
        .ok_or_else(|| {
            format!(
                "a registered seam of {} has no material boundary",
                domain_label(patch.domain)
            )
        })?
        .curve
        .point(middle)
}

/// Lines across the chart's `u` that cut it into `n` equal parts between
/// `from` and `to`.
fn across(from: f64, to: f64, n: usize) -> Vec<Cut> {
    (1..n)
        .map(|k| Cut::Line {
            at: [from + (to - from) * k as f64 / n as f64, 0.0],
            normal: [1.0, 0.0],
        })
        .collect()
}

/// The parts an arc of this radius and turn is drawn in.
fn arc_parts(radius: f64, turn: f64) -> usize {
    let by_chord = if radius > CHORD {
        2.0 * (1.0 - CHORD / radius).acos()
    } else {
        ARC_STEP
    };
    ((turn.abs() / by_chord.clamp(1e-3, ARC_STEP)).ceil() as usize).clamp(1, 180)
}

/// The folds of the sheet as the plan collects them.
#[derive(Default)]
struct Folds {
    all: Vec<Fold>,
    by_bend: BTreeMap<BendId, usize>,
    formed: Option<usize>,
}

impl Folds {
    fn bend(&mut self, id: BendId, angle: f64, open: bool) -> usize {
        *self.by_bend.entry(id).or_insert_with(|| {
            self.all.push(Fold {
                bend: Some(id),
                number: None,
                angle,
                open,
            });
            self.all.len() - 1
        })
    }

    fn formed(&mut self) -> usize {
        *self.formed.get_or_insert_with(|| {
            self.all.push(Fold {
                bend: None,
                number: None,
                angle: 0.0,
                open: false,
            });
            self.all.len() - 1
        })
    }
}

/// The map and the drawing cuts of a conical face: strips between rays from
/// the chart's origin.
fn cone_strips(
    patch: &SheetPatch,
    flat: &SheetEmbedding,
    thickness: f64,
    fold: usize,
) -> Result<(StripMap, Vec<Cut>), String> {
    let mut angles: Vec<f64> = Vec::new();
    let (mut near, mut far) = (f64::INFINITY, 0.0_f64);
    for edge in patch
        .regions
        .iter()
        .flat_map(|r| &r.loops)
        .flat_map(|l| &l.edges)
    {
        for p in mesh::curve_points(&edge.curve)? {
            let radius = p[0].hypot(p[1]);
            if radius > 1e-6 {
                angles.push(p[1].atan2(p[0]));
                near = near.min(radius);
                far = far.max(radius);
            }
        }
    }
    angles.sort_by(f64::total_cmp);
    let (Some(first), Some(last)) = (angles.first().copied(), angles.last().copied()) else {
        return Err("the conical face has no material".into());
    };
    // The chart leaves its widest gap free: the material starts after it.
    let mut gap = (first + std::f64::consts::TAU - last, last);
    for pair in angles.windows(2) {
        if pair[1] - pair[0] > gap.0 {
            gap = (pair[1] - pair[0], pair[0]);
        }
    }
    let mut window = gap.1 + gap.0 / 2.0;
    if window > std::f64::consts::PI {
        window -= std::f64::consts::TAU;
    }
    let start = window + gap.0 / 2.0;
    let extent = std::f64::consts::TAU - gap.0;
    let radius = (near + far) / 2.0;
    let chart = |angle: f64| [radius * angle.cos(), radius * angle.sin()];
    let flat_station = station(flat, 0.0, thickness);
    let flat_at = |p: [f64; 2]| {
        add(
            flat_station.origin,
            add(scale(flat_station.x, p[0]), scale(flat_station.y, p[1])),
        )
    };
    let step = extent / CONE_STRIPS as f64;
    let mut whole = Vec::with_capacity(CONE_STRIPS);
    for k in 0..CONE_STRIPS {
        let p = chart(start + (k as f64 + 0.5) * step);
        let [origin, x_axis, y_axis, _] = curved::tangent_frame(&patch.embedding, p, thickness)
            .ok_or("the conical face has no surface there")?;
        whole.push(Transform::between_frames(
            &SketchFrame {
                origin: flat_at(p),
                x_axis: flat_station.x,
                y_axis: flat_station.y,
            },
            &SketchFrame {
                origin,
                x_axis,
                y_axis,
            },
        ));
    }
    let mut cuts = Vec::with_capacity(CONE_STRIPS - 1);
    let mut places = Vec::with_capacity(CONE_STRIPS - 1);
    for k in 1..CONE_STRIPS {
        let angle = start + k as f64 * step;
        cuts.push(Cut::Ray { angle, window });
        places.push((flat_at(chart(angle)), fold));
    }
    Ok((strips(whole, &places, fold), cuts))
}

/// The strips' map from every strip's whole motion and the places of the
/// lines between them with their folds.
fn strips(whole: Vec<Transform>, places: &[(V3, usize)], fold: usize) -> StripMap {
    // The strip that stays: the flat layout lies in its plane.
    let off = |t: &Transform| {
        [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]]
            .iter()
            .map(|e| distance(t.apply_vector(*e), *e))
            .sum::<f64>()
    };
    let anchor = (0..whole.len())
        .min_by(|&a, &b| off(&whole[a]).total_cmp(&off(&whole[b])))
        .unwrap_or(0);
    let hinges: Vec<Hinge> = whole
        .windows(2)
        .zip(places)
        .map(|(pair, (at, fold))| Hinge::of(&inverted(&pair[0]).after(&pair[1]), *at, *fold))
        .collect();
    let beside = places
        .get(anchor)
        .or_else(|| places.last())
        .map_or([0.0; 3], |(at, _)| *at);
    let anchored = Hinge::of(&whole[anchor], beside, fold);
    StripMap {
        hinges,
        anchor,
        anchored,
        whole,
    }
}

/// The inverse of a rigid motion.
fn inverted(t: &Transform) -> Transform {
    let linear: [[f64; 3]; 3] = std::array::from_fn(|r| std::array::from_fn(|c| t.linear[c][r]));
    let turned = Transform {
        linear,
        translation: [0.0; 3],
    };
    Transform {
        linear,
        translation: scale(turned.apply_vector(t.translation), -1.0),
    }
}

/// A lofted transition: a strip between every two rulings. A ruling belongs
/// to the fold whose line it is (or whose tangent lines it lies between),
/// any other one to the formed regions.
fn lofted_strips(
    l: &LoftedEmbedding,
    panel: PanelId,
    flat: &SheetEmbedding,
    thickness: f64,
    folds: &mut Folds,
) -> Result<(StripMap, Vec<Cut>), String> {
    let mut lines: Vec<(usize, &LoftedLine)> = Vec::new();
    for (slot, line) in l.lines.iter().filter(|line| line.fold).enumerate() {
        let id = BendId {
            feature: panel.feature,
            slot: slot as u32,
        };
        lines.push((folds.bend(id, line.angle, false), line));
    }
    let flat_station = station(flat, 0.0, thickness);
    let flat_at = |p: [f64; 2]| {
        add(
            flat_station.origin,
            add(scale(flat_station.x, p[0]), scale(flat_station.y, p[1])),
        )
    };
    let from = SketchFrame {
        origin: flat_station.origin,
        x_axis: flat_station.x,
        y_axis: flat_station.y,
    };
    let mut whole: Vec<Transform> = Vec::new();
    // The strip a pair of rulings with no area between them is part of is
    // the one before it.
    for k in 0..l.rulings.len().saturating_sub(1) {
        let motion =
            lofted::strip_frame(l, k).map(|frame| Transform::between_frames(&from, &frame));
        match (motion, whole.last().copied()) {
            (Some(t), _) => whole.push(t),
            (None, Some(before)) => whole.push(before),
            (None, None) => whole.push(Transform::IDENTITY),
        }
    }
    if whole.is_empty() {
        return Err("the lofted flange's chart has no rulings".into());
    }
    let middle = |r: &LoftedRuling| {
        [
            (r.chart[0][0] + r.chart[1][0]) / 2.0,
            (r.chart[0][1] + r.chart[1][1]) / 2.0,
        ]
    };
    let across_line = |a: [f64; 2], b: [f64; 2], p: [f64; 2]| {
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]).max(1e-300);
        (d[0] * (p[1] - a[1]) - d[1] * (p[0] - a[0])) / length
    };
    let mut cuts = Vec::new();
    let mut places = Vec::new();
    for j in 1..l.rulings.len() - 1 {
        let ruling = &l.rulings[j];
        let at = middle(ruling);
        let own = lines.iter().find(|(_, line)| match line.tangents[..] {
            [t0, t1] => {
                let (a, b) = (across_line(t0[0], t0[1], at), across_line(t1[0], t1[1], at));
                let (a1, b1) = (
                    across_line(t0[0], t0[1], line.start),
                    across_line(t1[0], t1[1], line.start),
                );
                a * a1.signum() >= -1e-6 && b * b1.signum() >= -1e-6
            }
            _ => {
                across_line(line.start, line.end, ruling.chart[0]).abs() <= 1e-6
                    && across_line(line.start, line.end, ruling.chart[1]).abs() <= 1e-6
            }
        });
        // A ruling inside a flat facet turns nothing: any fold holds it.
        let level = (0..3).all(|k| distance(whole[j - 1].linear[k], whole[j].linear[k]) <= 1e-7);
        let fold = match (own, lines.first()) {
            (Some((fold, _)), _) => *fold,
            (None, Some((fold, _))) if level => *fold,
            _ => folds.formed(),
        };
        let [a, b] = ruling.chart;
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]).max(1e-300);
        let mut normal = [-d[1] / length, d[0] / length];
        let before = middle(&l.rulings[j - 1]);
        if (before[0] - at[0]) * normal[0] + (before[1] - at[1]) * normal[1] > 0.0 {
            normal = [-normal[0], -normal[1]];
        }
        cuts.push(Cut::Line { at, normal });
        places.push((flat_at(at), fold));
    }
    let anchor_fold = places.first().map_or_else(|| folds.formed(), |(_, f)| *f);
    Ok((strips(whole, &places, anchor_fold), cuts))
}

/// A Contour Roll's map and drawing cuts: along the section's pieces and
/// along its runs.
fn roll_map(
    r: &RolledEmbedding,
    panel: PanelId,
    at: [f64; 2],
    folds: &mut Folds,
    angles: &BTreeMap<BendId, f64>,
) -> (RollMap, Vec<Vec<Cut>>) {
    let slots: Vec<Option<usize>> = r
        .arcs()
        .into_iter()
        .enumerate()
        .map(|(slot, arc)| {
            let id = BendId {
                feature: panel.feature,
                slot: slot as u32,
            };
            let open = r.opened.contains(&(slot as u32));
            let angle = match arc {
                RolledArc::Turn => return (!open).then(|| folds.formed()),
                RolledArc::Section(i) => angles.get(&id).copied().unwrap_or(r.pieces[i].sweep),
                RolledArc::Path(i) => angles.get(&id).copied().unwrap_or(r.path[i].turn),
            };
            let fold = folds.bend(id, angle, open);
            (!open).then_some(fold)
        })
        .collect();
    let line = |along: usize, value: f64| {
        let mut at = [0.0; 2];
        let mut normal = [0.0; 2];
        at[along] = value;
        normal[along] = 1.0;
        Cut::Line { at, normal }
    };
    let parts = |out: &mut Vec<Cut>, along: usize, from: f64, to: f64, n: usize| {
        if from > 1e-9 {
            out.push(line(along, from));
        }
        out.extend((1..n).map(|k| line(along, from + (to - from) * k as f64 / n as f64)));
    };
    let mut across = Vec::new();
    for p in &r.pieces {
        let n = p.radius().map_or(1, |rho| arc_parts(rho, p.sweep));
        parts(&mut across, 1, p.from, p.to, n);
    }
    let mut along = Vec::new();
    if r.path.is_empty() {
        let reach = r
            .pieces
            .iter()
            .flat_map(|p| [p.start[0], p.end[0]])
            .fold(r.neutral_radius, f64::max);
        parts(
            &mut along,
            0,
            0.0,
            r.length(),
            arc_parts(reach, r.angle_extent),
        );
    } else {
        for run in &r.path {
            let n = if run.turn == 0.0 {
                1
            } else {
                arc_parts(run.outside, run.turn)
            };
            parts(&mut along, 0, run.from, run.to, n);
        }
    }
    (RollMap { folds: slots, at }, vec![across, along])
}

/// How a domain is reached: over the seam of an earlier one at a chart
/// point of it, with the seam's side on the new one (none for faces fused
/// along a curve).
type Reached<'a> = Option<(usize, [f64; 2], Option<&'a ShapePortSide>)>;

/// What the plan is made from: the body's sheet, the same laid flat as its
/// Flat Pattern lays it with a fixed panel, the bends' angles there, their
/// order, and the point of the face picked as the Fixed Face.
pub(crate) struct Source<'a> {
    pub state: &'a SheetState,
    pub thickness: f64,
    pub developed: &'a SheetState,
    pub stationary: PanelId,
    pub angles: BTreeMap<BendId, f64>,
    pub order: &'a [BendId],
    pub picked: Option<V3>,
}

impl FoldingPlan {
    pub(crate) fn new(source: &Source<'_>) -> Result<Self, FlatFailure> {
        if source.state.approximation.is_some() {
            return Err(told(APPROXIMATE.to_owned()));
        }
        if source.state.charts.iter().any(|p| {
            matches!(
                p.embedding,
                SheetEmbedding::Creased(_) | SheetEmbedding::Swept(_)
            )
        }) {
            return Err(told(ALONG_A_CURVE.to_owned()));
        }
        let mut plan = Self::graph(source).map_err(|e| {
            let shown = "the sheet's folds could not be followed from its flat pattern";
            FlatFailure::told("invalid", shown.to_owned(), format!("{shown}: {e}"))
        })?;
        if plan.steps.is_empty() {
            return Err(told(NO_FOLDS.to_owned()));
        }
        // The rings of walls stay closed while each step turns.
        if !plan.closures.is_empty() {
            for step in 0..plan.steps.len() {
                let share = (step as f64 + 0.5) / plan.steps.len() as f64;
                if !plan.closed(Progress {
                    share,
                    together: false,
                }) {
                    return Err(told(RING.to_owned()));
                }
            }
        }
        plan.mesh = StageMesh::of(&plan).map_err(|e| {
            let shown = "the sheet's faces could not be drawn between flat and folded";
            FlatFailure::told("invalid", shown.to_owned(), format!("{shown}: {e}"))
        })?;
        Ok(plan)
    }

    fn graph(source: &Source<'_>) -> Result<Self, String> {
        let (state, t, angles) = (source.state, source.thickness, &source.angles);
        let mut folds = Folds::default();
        let mut notes: Vec<String> = Vec::new();
        let mut note = |text: &str| {
            if !notes.iter().any(|n| n == text) {
                notes.push(text.to_owned());
            }
        };
        let index: BTreeMap<SheetDomainRef, usize> = state
            .charts
            .iter()
            .enumerate()
            .map(|(i, p)| (p.domain, i))
            .collect();
        let flat_of: BTreeMap<SheetDomainRef, &SheetEmbedding> = source
            .developed
            .charts
            .iter()
            .map(|p| (p.domain, &p.embedding))
            .collect();
        let fused = fused_seams(state, t)?;
        // The domains in the order they are reached from the fixed panel.
        let root = SheetDomainRef::Panel(source.stationary);
        let mut domains: Vec<Domain> = Vec::new();
        let mut placed: BTreeMap<SheetDomainRef, usize> = BTreeMap::new();
        let mut closures: Vec<Closure> = Vec::new();
        let mut queue: VecDeque<(SheetDomainRef, Reached<'_>)> = VecDeque::from([(root, None)]);
        while let Some((id, from)) = queue.pop_front() {
            let patch = &state.charts[*index.get(&id).ok_or_else(|| {
                format!(
                    "{} is not a material domain of this sheet",
                    domain_label(id)
                )
            })?];
            if let Some(&there) = placed.get(&id) {
                // Reached a second way: a seam that must stay closed.
                if let Some((other, at, Some(side))) = from
                    && domains[there].parent.map(|p| p.0) != Some(other)
                    && domains[other].parent.map(|p| p.0) != Some(there)
                {
                    closures.push(Closure {
                        a: (other, at),
                        b: (there, seam_middle(patch, side)?),
                    });
                }
                continue;
            }
            let flat = (*flat_of
                .get(&id)
                .ok_or_else(|| format!("{} is not in the flat pattern", domain_label(id)))?)
            .clone();
            let mut cuts: Vec<Vec<Cut>> = Vec::new();
            let map = match (&patch.embedding, id) {
                (SheetEmbedding::Plane { .. }, SheetDomainRef::Panel(_)) => Map::Flat,
                (SheetEmbedding::Plane { .. }, SheetDomainRef::Bend(bend)) => {
                    folds.bend(bend, angles.get(&bend).copied().unwrap_or(0.0), true);
                    note("A bend that an Unfold leaves open stays flat.");
                    Map::Flat
                }
                (SheetEmbedding::Cylinder(c), SheetDomainRef::Bend(bend)) => {
                    let record = state
                        .bends
                        .iter()
                        .find(|b| b.id == bend)
                        .ok_or_else(|| format!("{} has no record", domain_label(id)))?;
                    let entry = match from {
                        Some((_, _, Some(side))) => bend_side(patch, side, record.allowance)?,
                        _ => 0.0,
                    };
                    if record.lattice.is_some() {
                        note("The slits of a kerf bend are not drawn.");
                    }
                    let n = arc_parts(c.inside_radius + t, c.angle_extent);
                    cuts.push(across(0.0, record.allowance, n));
                    Map::Bend(bend_map(
                        c,
                        folds.bend(bend, record.signed_angle, false),
                        entry,
                        t,
                    ))
                }
                (SheetEmbedding::Cylinder(c), SheetDomainRef::Panel(_)) => {
                    let at = curved::touching(patch, source.picked)?;
                    let n = arc_parts(c.inside_radius + t, c.angle_extent);
                    cuts.push(across(0.0, c.neutral_radius * c.angle_extent, n));
                    Map::Bend(bend_map(c, folds.formed(), at[0], t))
                }
                (SheetEmbedding::Cone(_) | SheetEmbedding::ObliqueCone(_), _) => {
                    let (map, rays) = cone_strips(patch, &flat, t, folds.formed())?;
                    cuts.push(rays);
                    Map::Strips(map)
                }
                (SheetEmbedding::Lofted(l), _) => {
                    let (map, rulings) = lofted_strips(l, source.stationary, &flat, t, &mut folds)?;
                    cuts.push(rulings);
                    if folds.formed.is_some() {
                        note(
                            "The formed regions of a lofted flange are drawn between their flat \
                             and their finished shape, not as the press forms them.",
                        );
                    }
                    Map::Strips(map)
                }
                (SheetEmbedding::Rolled(r), SheetDomainRef::Panel(panel)) => {
                    // Joined to a sheet's edge it starts there.
                    let at = if from.is_some() {
                        [0.0, 0.0]
                    } else {
                        curved::touching(patch, source.picked)?
                    };
                    let (map, families) = roll_map(r, panel, at, &mut folds, angles);
                    cuts = families;
                    note(
                        "A rolled profile is drawn between its blank and its finished shape, not \
                         as the rolls form it.",
                    );
                    Map::Roll(map)
                }
                (SheetEmbedding::Rolled(_), SheetDomainRef::Bend(_)) => {
                    return Err(format!("{} is rolled", domain_label(id)));
                }
                // (`new` refuses them in words.)
                (SheetEmbedding::Creased(_) | SheetEmbedding::Swept(_), _) => {
                    return Err(ALONG_A_CURVE.to_owned());
                }
            };
            let mut area = 0.0;
            for region in &patch.regions {
                area += region_area(region)?;
            }
            let own = domains.len();
            placed.insert(id, own);
            domains.push(Domain {
                id,
                regions: patch.regions.clone(),
                flat,
                finished: patch.embedding.clone(),
                map,
                parent: from.map(|(i, at, _)| (i, at)),
                area,
                cuts,
                seams: mesh::seams(state, patch, &flat_of, &fused)?,
            });
            for (a, b, _) in &fused {
                let next = match id {
                    d if d == *a => *b,
                    d if d == *b => *a,
                    _ => continue,
                };
                queue.push_back((next, Some((own, [0.0, 0.0], None))));
            }
            for port in &state.joins {
                for (here, there) in [(&port.first, &port.second), (&port.second, &port.first)] {
                    if here.boundary.domain == id {
                        let at = seam_middle(patch, here)?;
                        queue.push_back((there.boundary.domain, Some((own, at, Some(there)))));
                    }
                }
            }
        }
        if let Some(missing) = state
            .charts
            .iter()
            .find(|p| !placed.contains_key(&p.domain))
        {
            return Err(format!(
                "{} is not connected to the fixed panel",
                domain_label(missing.domain)
            ));
        }
        for overlay in &state.overlays {
            match overlay.kind {
                SheetOverlayKind::Bead(_) | SheetOverlayKind::Punch(_) => {
                    note("Beads and punched forms are drawn as finished at every stage.");
                }
                SheetOverlayKind::Straight { .. } | SheetOverlayKind::Change { .. } => {}
            }
        }
        let mut folds = folds.all;
        for (i, id) in source.order.iter().enumerate() {
            if let Some(fold) = folds.iter_mut().find(|f| f.bend == Some(*id)) {
                fold.number = Some(i + 1);
            }
        }
        let steps = ordered_steps(&folds, &domains, &closures, t);
        if steps.iter().any(|s| s.folds.len() > 1) {
            note("Folds on one line that hold the same walls turn together.");
        }
        Ok(Self {
            body: state.body,
            thickness: t,
            folds,
            steps,
            notes,
            domains,
            closures,
            formed_volume: -state.overlays.iter().map(|o| o.removed).sum::<f64>(),
            mesh: StageMesh::default(),
        })
    }

    /// Each fold's share of its angle at a progress.
    pub fn shares(&self, progress: Progress) -> Vec<f64> {
        let share = progress.share.clamp(0.0, 1.0);
        let mut out = vec![0.0; self.folds.len()];
        let done = share * self.steps.len() as f64;
        for (i, step) in self.steps.iter().enumerate() {
            let own = if progress.together {
                share
            } else {
                snapped((done - i as f64).clamp(0.0, 1.0))
            };
            for fold in &step.folds {
                out[*fold] = own;
            }
        }
        out
    }

    /// The step under way at a progress (the one just done, where a step
    /// ends) and its share; the first at 0. Together: none.
    pub fn step_at(&self, progress: Progress) -> Option<(usize, f64)> {
        if progress.together || self.steps.is_empty() {
            return None;
        }
        let n = self.steps.len();
        let done = progress.share.clamp(0.0, 1.0) * n as f64;
        let step = ((done - SNAP).ceil() as usize).clamp(1, n) - 1;
        Some((step, snapped((done - step as f64).clamp(0.0, 1.0))))
    }

    /// The progress at which a step has made a share of its turn, the steps
    /// before it done.
    pub fn progress_in(&self, step: usize, share: f64) -> Progress {
        Progress {
            share: (step as f64 + share) / self.steps.len().max(1) as f64,
            together: false,
        }
    }

    /// The step of the fold with a number.
    pub fn step_of(&self, number: usize) -> Option<usize> {
        self.steps.iter().position(|s| {
            s.folds
                .iter()
                .any(|f| self.folds[*f].number == Some(number))
        })
    }

    /// The sheet with each fold turned by its share of its angle.
    pub fn stage(&self, progress: Progress) -> Stage<'_> {
        self.stage_of(self.shares(progress))
    }

    fn stage_of(&self, shares: Vec<f64>) -> Stage<'_> {
        let t = self.thickness;
        let mut placed: Vec<Placed> = Vec::with_capacity(self.domains.len());
        for d in &self.domains {
            let base = match d.parent {
                Some((i, at)) => placed[i].motion(&self.domains[i], t, at),
                None => Transform::IDENTITY,
            };
            placed.push(place(d, &base, &shares, t));
        }
        Stage {
            plan: self,
            shares,
            placed,
        }
    }

    fn closed(&self, progress: Progress) -> bool {
        let stage = self.stage(progress);
        self.closures.iter().all(|c| {
            let at = |(domain, at): (usize, [f64; 2])| {
                stage.placed[domain].frame(&self.domains[domain], self.thickness, at, 0)[0]
            };
            distance(at(c.a), at(c.b)) <= CLOSES
        })
    }

    /// A point of the material, with what its strip is off by.
    fn material(&self, domain: usize, strip: usize, at: [f64; 2], depth: f64) -> Material {
        let d = &self.domains[domain];
        let off = match &d.map {
            Map::Strips(map) => {
                let finished = chart_point(&d.finished, at, depth, self.thickness);
                let strip = strip.min(map.whole.len() - 1);
                sub(
                    inverted(&map.whole[strip]).apply_point(finished),
                    chart_point(&d.flat, at, depth, self.thickness),
                )
            }
            _ => [0.0; 3],
        };
        Material {
            domain,
            strip,
            at,
            depth,
            off,
        }
    }

    /// The domains from one to another through the sheet, both with it.
    fn path(&self, a: usize, b: usize) -> Vec<usize> {
        tree_path(&self.domains, a, b)
    }

    /// The panels and bends of the sheet, as [`StageMesh::owners`] numbers
    /// them.
    pub fn walls(&self) -> Vec<SheetDomainRef> {
        self.domains.iter().map(|d| d.id).collect()
    }

    /// The bends and faces (as [`Self::walls`] numbers them) a step turns.
    pub fn turning(&self, step: usize) -> Vec<usize> {
        let folds = self.steps.get(step).map_or(&[][..], |s| &s.folds);
        (0..self.domains.len())
            .filter(|i| {
                turning(&self.domains[*i].map)
                    .iter()
                    .any(|f| folds.contains(f))
            })
            .collect()
    }

    pub fn mesh(&self) -> &StageMesh {
        &self.mesh
    }
}

/// Shares this near 0 and 1 are them: a percentage of a step is a sum of
/// rounded parts.
const SNAP: f64 = 1e-9;

fn snapped(share: f64) -> f64 {
    if share <= SNAP {
        0.0
    } else if share >= 1.0 - SNAP {
        1.0
    } else {
        share
    }
}

fn bend_map(c: &CylinderEmbedding, fold: usize, entry: f64, thickness: f64) -> BendMap {
    let inner = c.neutral_radius - c.inside_radius;
    BendMap {
        fold,
        entry,
        neutral_radius: c.neutral_radius,
        neutral_depth: if c.inner_is_front {
            inner
        } else {
            thickness - inner
        },
        axis_side: if c.inner_is_front { -1.0 } else { 1.0 },
    }
}

fn tree_path(domains: &[Domain], a: usize, b: usize) -> Vec<usize> {
    let up = |mut i: usize| {
        let mut out = vec![i];
        while let Some((parent, _)) = domains[i].parent {
            out.push(parent);
            i = parent;
        }
        out
    };
    let (mut from, mut to) = (up(a), up(b));
    // Without the part above where they meet.
    while from.len() > 1 && to.len() > 1 && from[from.len() - 2] == to[to.len() - 2] {
        from.pop();
        to.pop();
    }
    to.pop();
    to.reverse();
    from.extend(to);
    from
}

/// The folds a domain turns by itself.
fn turning(map: &Map) -> Vec<usize> {
    match map {
        Map::Flat => Vec::new(),
        Map::Bend(b) => vec![b.fold],
        Map::Strips(s) => {
            let mut out: Vec<usize> = s.hinges.iter().map(|h| h.fold).collect();
            out.sort_unstable();
            out.dedup();
            out
        }
        Map::Roll(r) => r.folds.iter().flatten().copied().collect(),
    }
}

/// The steps: the numbered folds in their order, those on one line in a
/// ring of walls together, then the bends without a line and the formed
/// faces. Folds that stay open are in none.
fn ordered_steps(folds: &[Fold], domains: &[Domain], closures: &[Closure], t: f64) -> Vec<Step> {
    // The bend line of a fold in the flat layout: its middle and direction.
    let line = |d: &Domain| {
        let Map::Bend(b) = &d.map else { return None };
        let c = match &d.finished {
            SheetEmbedding::Cylinder(c) => c,
            _ => return None,
        };
        let s = station(&d.flat, 0.0, t);
        let middle = c.neutral_radius * c.angle_extent / 2.0;
        Some((b.fold, add(s.origin, scale(s.x, middle)), s.y))
    };
    let mut leader: Vec<usize> = (0..folds.len()).collect();
    for closure in closures {
        let lines: Vec<(usize, V3, V3)> = tree_path(domains, closure.a.0, closure.b.0)
            .into_iter()
            .filter_map(|i| line(&domains[i]))
            .collect();
        for (i, a) in lines.iter().enumerate() {
            for b in &lines[i + 1..] {
                let apart = norm(cross(sub(b.1, a.1), a.2));
                if apart <= SAME_LINE && norm(cross(a.2, b.2)) <= 1e-6 {
                    let (x, y) = (leader[a.0], leader[b.0]);
                    for l in &mut leader {
                        if *l == y {
                            *l = x;
                        }
                    }
                }
            }
        }
    }
    let mut order: Vec<usize> = (0..folds.len()).filter(|i| !folds[*i].open).collect();
    order.sort_by_key(|i| {
        let f = &folds[*i];
        (f.number.unwrap_or(usize::MAX), f.bend.is_none(), *i)
    });
    let mut steps: Vec<(usize, Step)> = Vec::new();
    for i in order {
        match steps.iter_mut().find(|(l, _)| *l == leader[i]) {
            Some((_, step)) => step.folds.push(i),
            None => steps.push((leader[i], Step { folds: vec![i] })),
        }
    }
    steps.into_iter().map(|(_, step)| step).collect()
}

/// A domain reached by the rigid motion `base` with its folds at `shares`.
fn place(d: &Domain, base: &Transform, shares: &[f64], thickness: f64) -> Placed {
    let moved_station = |u: f64| {
        let s = station(&d.flat, u, thickness);
        Station {
            origin: base.apply_point(s.origin),
            x: base.apply_vector(s.x),
            y: base.apply_vector(s.y),
            f: base.apply_vector(s.f),
        }
    };
    match &d.map {
        Map::Flat => Placed::Flat {
            moved: *base,
            at: moved_station(0.0),
        },
        Map::Bend(b) => {
            let at = moved_station(b.entry);
            Placed::Bend {
                at,
                entry: b.entry,
                bent: shares[b.fold] / b.neutral_radius,
                neutral_depth: b.neutral_depth,
                inward: scale(at.f, b.axis_side),
                axis_side: b.axis_side,
            }
        }
        Map::Strips(map) => {
            let own = turning(&d.map);
            let share = if own.is_empty() {
                shares[map.anchored.fold]
            } else {
                own.iter().map(|f| shares[*f]).sum::<f64>() / own.len() as f64
            };
            let n = map.whole.len();
            let mut rigid = vec![Transform::IDENTITY; n];
            rigid[map.anchor] = base.after(&map.anchored.turned(share));
            for k in map.anchor + 1..n {
                let h = &map.hinges[k - 1];
                rigid[k] = rigid[k - 1].after(&h.turned(shares[h.fold]));
            }
            for k in (0..map.anchor).rev() {
                let h = &map.hinges[k];
                rigid[k] = rigid[k + 1].after(&inverted(&h.turned(shares[h.fold])));
            }
            Placed::Strips { rigid, share }
        }
        Map::Roll(map) => {
            let SheetEmbedding::Rolled(finished) = &d.finished else {
                unreachable!("a roll's map is made from its rolled chart")
            };
            let own: Vec<f64> = map
                .folds
                .iter()
                .map(|f| f.map_or(0.0, |f| shares[f]))
                .collect();
            let roll = finished.partly(&own);
            // The flat layout touches it at one place, which stays.
            let s = station(&d.flat, 0.0, thickness);
            let to = SketchFrame {
                origin: add(s.origin, add(scale(s.x, map.at[0]), scale(s.y, map.at[1]))),
                x_axis: s.x,
                y_axis: s.y,
            };
            let [origin, x_axis, y_axis, _] = roll.tangent(map.at).unwrap_or([[f64::NAN; 3]; 4]);
            let settled = Transform::between_frames(
                &SketchFrame {
                    origin,
                    x_axis,
                    y_axis,
                },
                &to,
            );
            Placed::Roll {
                roll: Box::new(roll),
                moved: base.after(&settled),
            }
        }
    }
}

impl Stage<'_> {
    fn point(&self, m: &Material) -> V3 {
        self.placed[m.domain].point(&self.plan.domains[m.domain], self.plan.thickness, m)
    }

    /// A direction given along the chart's x and y and the material there.
    fn direction(&self, m: &Material, v: V3) -> V3 {
        let [_, x, y, f] = self.placed[m.domain].frame(
            &self.plan.domains[m.domain],
            self.plan.thickness,
            m.at,
            m.strip,
        );
        add(add(scale(x, v[0]), scale(y, v[1])), scale(f, v[2]))
    }

    /// The model point of a chart point of a panel or bend, `depth` behind
    /// its front; None for a domain the sheet does not have.
    pub fn chart_point(&self, domain: SheetDomainRef, at: [f64; 2], depth: f64) -> Option<V3> {
        let i = self.plan.domains.iter().position(|d| d.id == domain)?;
        let strip = mesh::strip_at(&self.plan.domains[i], at);
        Some(self.point(&self.plan.material(i, strip, at, depth)))
    }

    /// The volume of the material at this stage, mm³. The flat faces and
    /// bends exactly: a bend's strip has its developed area times the
    /// thickness, plus what its curvature adds on the side of the neutral
    /// surface with more of it, which is all a stage's volume differs from
    /// the part's by. Rolled and formed faces as they are drawn.
    pub fn volume(&self) -> f64 {
        let t = self.plan.thickness;
        let mut total = self.plan.formed_volume;
        for (i, (d, placed)) in self.plan.domains.iter().zip(&self.placed).enumerate() {
            total += match placed {
                Placed::Flat { .. } => d.area * t,
                Placed::Bend {
                    bent,
                    neutral_depth,
                    axis_side,
                    ..
                } => {
                    // The middle of the sheet beyond the neutral surface,
                    // away from the axis.
                    let beyond = -axis_side * (t / 2.0 - neutral_depth);
                    d.area * t * (1.0 + bent * beyond)
                }
                _ => self.plan.mesh.volume_of(self, i),
            };
        }
        total
    }
}
