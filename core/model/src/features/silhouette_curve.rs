// SPDX-License-Identifier: MIT
//! Silhouette Curve (mitcad#7003): the curves on faces or bodies where they
//! turn away from a direction, in space on the faces (the natural parting
//! line of a moulded part along its pull direction), or, with `angle`, where
//! their draft along the direction is that angle (an isocline). The
//! geometry comes from the kernel face by face ([`Kernel::isoclines`]);
//! here the pieces are joined where they meet at the faces' shared edges.
//!
//! The direction is given as a Draft's pull direction is (`draft.rs`,
//! `pull`): an axis, a straight edge or a sketch line, a face or an edge of
//! revolution (its axis), or a plane's normal, a planar face's into its
//! material; `flip` reverses it. A silhouette is the same both ways along
//! the direction; with an angle the sign counts: a positive one is where
//! the faces narrow along the direction, as a positive Draft leans them.
//!
//! The curves are the feature's [`Extras::curve`], as an Isoparametric
//! Curve's are, their pieces `F5:curve1`, `F5:curve2`, ... run after run. A
//! run is what joins end to end; the runs come in the order of the faces
//! (as picked, then the bodies', each body's faces in its order), a run at
//! its first piece, so an edit of the body keeps their order while its
//! faces stay. Where three pieces or more meet the runs end. A curve along
//! an edge that both its faces give is kept once. One run is a path for the
//! features after it; Split Face, Trim, Project and Intersect take every
//! run.
//!
//! A sharp edge where a face that leans one way meets one that leans the
//! other is no curve on a face: only the faces' own silhouettes count.

use std::collections::VecDeque;

use serde::{Deserialize, Serialize};

use super::geom_ref::{GeomRef, Resolver, Want, resolve_axis, resolve_plane, resolve_surface};
use super::intersection_curve::CurveChain;
use super::mapping::map_params;
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::datum::{SurfaceGeometry, Vec3};
use crate::ids::BodyUid;
use crate::kernel::{Curve3, Kernel};
use crate::parameters::ParamId;
use crate::sweeps::PathCurve;
use crate::topo::FaceName;
use mitcad_model_base::curves::{JOIN_SHARE_LIMIT, curve_ends, reversed};
use mitcad_vec3::{add, distance, scale, unit};

/// Ends of curves of neighbouring faces nearer than this (mm) meet, and
/// curves nearer to each other all along are one: the project's geometric
/// tolerance (mitcad#224). Each face's curve ends where that face reaches
/// the shared edge, so the two ends are as far apart as the faces meet
/// inexactly there.
const MEET: f64 = JOIN_SHARE_LIMIT;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct SilhouetteCurveDef<P = ParamId> {
    /// Faces of bodies or surface bodies whose curves these are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<GeomRef>,
    /// Whole bodies: every face of each.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<BodyUid>,
    /// The direction the faces turn away from (see the module).
    pub direction: GeomRef,
    /// The direction reversed.
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    /// The draft along the direction the faces have on the curves
    /// (radians); left out: 0, the silhouette.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
}

impl<P> SilhouetteCurveDef<P> {
    pub const TYPE: &'static str = "silhouette_curve";
    pub const BASE_NAME: &'static str = "SilhouetteCurve";

    map_params! {
        SilhouetteCurveDef {
            faces: clone,
            bodies: clone,
            direction: clone,
            flip: copy,
            angle: option,
        }
    }
}

fn check_angle(angle: f64) -> Result<(), String> {
    if angle.abs() < std::f64::consts::FRAC_PI_2 {
        Ok(())
    } else {
        Err(format!(
            "the silhouette's draft angle must be between -90 and 90 degrees, got {angle} rad"
        ))
    }
}

/// The unit direction a reference gives a silhouette, before its `flip`: an
/// axis' or a line's, the axis of a face of revolution, a plane's normal, a
/// planar face's into its material. What starts a silhouette from another
/// direction reads it here too, so that the two never disagree on the side
/// (mitcad#8108, `Document::draft_silhouette`).
pub(crate) fn direction_of(r: &mut impl Resolver, direction: &GeomRef) -> Result<Vec3, String> {
    let along = if matches!(direction, GeomRef::Face { .. }) {
        match resolve_surface(r, direction)
            .map_err(|e| format!("the silhouette's direction: {e}"))?
        {
            // Into the material.
            SurfaceGeometry::Plane { normal, .. } => normal.map(|v| -v),
            SurfaceGeometry::Cylinder { axis, .. }
            | SurfaceGeometry::Cone { axis, .. }
            | SurfaceGeometry::Torus { axis, .. } => axis,
            _ => {
                return Err(
                    "the silhouette's direction: the face is neither planar nor round about \
                     an axis"
                        .to_owned(),
                );
            }
        }
    } else {
        match resolve_axis(r, direction) {
            Ok(axis) => axis.direction,
            Err(not_axis) => match resolve_plane(r, direction) {
                Ok(plane) => plane.normal(),
                Err(_) => return Err(format!("the silhouette's direction: {not_axis}")),
            },
        }
    };
    unit(along).ok_or_else(|| "the silhouette's direction has no length".to_owned())
}

impl FeatureInfo for SilhouetteCurveDef {
    fn references(&self) -> References {
        let mut references = References::default();
        for face in &self.faces {
            face.add_to(&mut references);
        }
        for body in &self.bodies {
            references.body(*body);
        }
        self.direction.add_to(&mut references);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        if self.faces.is_empty() && self.bodies.is_empty() {
            return Err("a silhouette curve needs faces or bodies".to_owned());
        }
        for (i, face) in self.faces.iter().enumerate() {
            face.check(ctx, Want::Face)?;
            if self.faces[..i].contains(face) {
                return Err("a face of the silhouette curve is picked more than once".to_owned());
            }
        }
        for (i, body) in self.bodies.iter().enumerate() {
            ctx.body(*body)?;
            if self.bodies[..i].contains(body) {
                return Err("a body of the silhouette curve is picked more than once".to_owned());
            }
        }
        self.direction
            .check(ctx, Want::Axis)
            .or_else(|_| self.direction.check(ctx, Want::Plane))
            .map_err(|e| format!("the silhouette's direction: {e}"))
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        self.angle.map_or(Ok(()), |a| check_angle(value(a)))
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its curve is made again.
        false
    }
}

impl SilhouetteCurveDef {
    /// The unit direction, as a Draft's `pull` gives it, reversed with
    /// `flip`.
    fn along<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Vec3, String> {
        let along = direction_of(ctx, &self.direction)?;
        let sign = if self.flip { -1.0 } else { 1.0 };
        Ok(along.map(|v| sign * v + 0.0))
    }

    /// The bodies with the faces picked on each, none for a whole body, in
    /// the order of the picks; a body picked whole takes its faces' place.
    fn picked(&self) -> Result<Vec<(BodyUid, Vec<FaceName>)>, String> {
        let mut picked: Vec<(BodyUid, Vec<FaceName>)> = Vec::new();
        for item in &self.faces {
            let GeomRef::Face { body, face } = item else {
                return Err("a silhouette curve needs faces or bodies".to_owned());
            };
            match picked.iter_mut().find(|(b, _)| b == body) {
                Some((_, faces)) => faces.push(face.clone()),
                None => picked.push((*body, vec![face.clone()])),
            }
        }
        for body in &self.bodies {
            match picked.iter_mut().find(|(b, _)| b == body) {
                Some((_, faces)) => faces.clear(),
                None => picked.push((*body, Vec::new())),
            }
        }
        Ok(picked)
    }
}

impl<K: Kernel> Evaluate<K> for SilhouetteCurveDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let angle = match self.angle {
            Some(id) => {
                let angle = ctx.param(id)?;
                check_angle(angle).map_err(|e| format!("{}: {e}", ctx.param_name(id)))?;
                angle
            }
            None => 0.0,
        };
        let along = self.along(ctx)?;
        let mut curves = Vec::new();
        for (body, faces) in self.picked()? {
            let shape = ctx.surface_body(body)?;
            let faces = ctx.faces_on(body, &shape, &faces)?;
            curves.extend(
                ctx.kernel
                    .isoclines(&shape, &faces, along, angle)
                    .map_err(|e| format!("silhouette curve: {e}"))?,
            );
        }
        let runs = joined(curves);
        if runs.is_empty() {
            return Err(if angle == 0.0 {
                "the faces nowhere turn away from the direction: they have no silhouette along \
                 it; pick another direction or other faces"
                    .to_owned()
            } else {
                "nowhere on the faces does their draft along the direction change through that \
                 angle: pick another angle, direction or other faces"
                    .to_owned()
            });
        }
        let uid = ctx.uid;
        let curve = runs
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, curve)| PathCurve {
                name: format!("{uid}:curve{}", i + 1),
                curve,
            })
            .collect();
        Ok(FeatureOutput {
            extras: Extras::of_curve(curve),
            ..FeatureOutput::default()
        })
    }
}

/// A curve with its length measured.
struct Piece {
    curve: Curve3,
    chain: CurveChain,
}

impl Piece {
    /// None for a point and for a curve too short to tell its ends apart.
    fn new(curve: Curve3) -> Option<Self> {
        let chain = CurveChain::new(&[PathCurve {
            name: String::new(),
            curve: curve.clone(),
        }])
        .ok()?;
        (chain.length() > MEET).then_some(Self { curve, chain })
    }

    /// Whether the two run along each other from end to end, either way
    /// round: as long, and places along this one on the other.
    fn same(&self, other: &Self) -> bool {
        let length = self.chain.length();
        if (length - other.chain.length()).abs() > 2.0 * MEET + 1e-4 * length {
            return false;
        }
        [0.0, 0.25, 0.5, 0.75, 1.0].iter().all(|share| {
            // A closed chain starts again at its whole length.
            let at = self.chain.at(share * length).0;
            distance(other.chain.at(other.chain.nearest(at)).0, at) <= MEET
        })
    }
}

/// The curves in runs that join end to end, each piece running along its
/// run: see the module for their order. Ends that meet are put together, so
/// that a run is one path for the features after it.
fn joined(curves: Vec<Curve3>) -> Vec<Vec<Curve3>> {
    let mut pieces: Vec<Piece> = Vec::new();
    for piece in curves.into_iter().filter_map(Piece::new) {
        if !pieces.iter().any(|known| piece.same(known)) {
            pieces.push(piece);
        }
    }
    // The places the ends meet at, with the pieces that end there.
    let mut places: Vec<(Vec3, Vec<usize>)> = Vec::new();
    let mut place_of = |p: Vec3, piece: usize| -> usize {
        let at = match places.iter().position(|(q, _)| distance(*q, p) <= MEET) {
            Some(at) => at,
            None => {
                places.push((p, Vec::new()));
                places.len() - 1
            }
        };
        places[at].1.push(piece);
        at
    };
    // None for a piece that ends where it starts.
    let links: Vec<Option<(usize, usize)>> = pieces
        .iter()
        .enumerate()
        .map(|(i, piece)| {
            let (a, b) = curve_ends(&piece.curve)?;
            (distance(a, b) > MEET).then(|| (place_of(a, i), place_of(b, i)))
        })
        .collect();
    // The piece that goes on from `piece` at a place where only the two of
    // them end.
    let next = |piece: usize, place: usize| -> Option<usize> {
        match places[place].1[..] {
            [a, b] if a == piece && b != piece => Some(b),
            [a, b] if b == piece && a != piece => Some(a),
            _ => None,
        }
    };
    let mut used = vec![false; pieces.len()];
    let mut runs: Vec<Vec<Curve3>> = Vec::new();
    for (first, link) in links.iter().enumerate() {
        if used[first] {
            continue;
        }
        used[first] = true;
        // Pieces in order, each with whether it runs backwards.
        let mut run = VecDeque::from([(first, false)]);
        if let Some((start, end)) = *link {
            let (mut last, mut place) = (first, end);
            while let Some(piece) = next(last, place).filter(|p| !used[*p]) {
                let Some((a, b)) = links[piece] else { break };
                used[piece] = true;
                run.push_back((piece, a != place));
                place = if a == place { b } else { a };
                last = piece;
            }
            let (mut last, mut place) = (first, start);
            while let Some(piece) = next(last, place).filter(|p| !used[*p]) {
                let Some((a, b)) = links[piece] else { break };
                used[piece] = true;
                run.push_front((piece, b != place));
                place = if b == place { a } else { b };
                last = piece;
            }
        }
        let mut run: Vec<Curve3> = run
            .into_iter()
            .map(|(i, backwards)| {
                let curve = pieces[i].curve.clone();
                if backwards { reversed(curve) } else { curve }
            })
            .collect();
        close_gaps(&mut run);
        runs.push(run);
    }
    runs
}

/// Puts each piece's end and the next one's start together where they meet
/// within [`MEET`], and the run's end and its start.
fn close_gaps(run: &mut [Curve3]) {
    let count = run.len();
    for i in 0..count {
        let next = (i + 1) % count;
        let (Some((_, end)), Some((start, _))) = (curve_ends(&run[i]), curve_ends(&run[next]))
        else {
            continue;
        };
        let gap = distance(end, start);
        if gap == 0.0 || gap > 2.0 * MEET {
            continue;
        }
        // An arc's end stays where it is: the other comes to it.
        let at = match (movable(&run[i]), movable(&run[next])) {
            (true, true) => scale(add(end, start), 0.5),
            (false, _) => end,
            (true, false) => start,
        };
        set_end(&mut run[i], at, true);
        set_end(&mut run[next], at, false);
    }
}

/// Whether an end of the curve can be moved by itself: a line's, and a
/// B-spline's whose end is its last pole.
fn movable(curve: &Curve3) -> bool {
    match curve {
        Curve3::Line { .. } => true,
        Curve3::BSpline {
            degree,
            poles,
            knots,
            ..
        } => {
            let p = *degree as usize;
            p > 0
                && poles.len() > p
                && knots.len() == poles.len() + p + 1
                && knots[0] == knots[p]
                && knots[poles.len()] == knots[knots.len() - 1]
        }
        _ => false,
    }
}

/// Moves the curve's end (`last`; else its start) to `at`, if it can be.
fn set_end(curve: &mut Curve3, at: Vec3, last: bool) {
    if !movable(curve) {
        return;
    }
    match curve {
        Curve3::Line { start, end } => *(if last { end } else { start }) = at,
        Curve3::BSpline { poles, .. } => {
            let pole = if last {
                poles.last_mut()
            } else {
                poles.first_mut()
            };
            if let Some(pole) = pole {
                *pole = at;
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: Vec3, end: Vec3) -> Curve3 {
        Curve3::Line { start, end }
    }

    fn circle(z: f64) -> Curve3 {
        Curve3::Conic {
            center: [0.0, 0.0, z],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 10.0,
            minor: 10.0,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        }
    }

    /// The ends of each piece of each run.
    fn ends(runs: &[Vec<Curve3>]) -> Vec<Vec<(Vec3, Vec3)>> {
        runs.iter()
            .map(|run| run.iter().map(|c| curve_ends(c).unwrap()).collect())
            .collect()
    }

    #[test]
    fn pieces_join_across_faces_in_the_order_of_the_first() {
        // Face by face: a line, one apart from it, then the piece before
        // the first and the one after it, both given the other way.
        let runs = joined(vec![
            line([10.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
            line([0.0, 50.0, 0.0], [5.0, 50.0, 0.0]),
            line([10.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            line([30.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
        ]);
        assert_eq!(
            ends(&runs),
            vec![
                vec![
                    ([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
                    ([10.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
                    ([20.0, 0.0, 0.0], [30.0, 0.0, 0.0]),
                ],
                vec![([0.0, 50.0, 0.0], [5.0, 50.0, 0.0])],
            ]
        );
    }

    #[test]
    fn ends_that_nearly_meet_are_put_together() {
        let runs = joined(vec![
            line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line([10.0, 0.004, 0.0], [20.0, 0.0, 0.0]),
            line([20.0, 0.5, 0.0], [30.0, 0.0, 0.0]),
        ]);
        assert_eq!(
            ends(&runs),
            vec![
                vec![
                    ([0.0, 0.0, 0.0], [10.0, 0.002, 0.0]),
                    ([10.0, 0.002, 0.0], [20.0, 0.0, 0.0]),
                ],
                vec![([20.0, 0.5, 0.0], [30.0, 0.0, 0.0])],
            ]
        );
    }

    #[test]
    fn a_closed_ring_of_pieces_is_one_run_and_closed_curves_stay_apart() {
        let square = [
            [0.0, 0.0, 0.0],
            [10.0, 0.0, 0.0],
            [10.0, 10.0, 0.0],
            [0.0, 10.0, 0.0],
        ];
        let mut curves: Vec<Curve3> = (0..4)
            .map(|i| line(square[i], square[(i + 1) % 4]))
            .collect();
        curves.push(circle(30.0));
        curves.push(circle(40.0));
        let runs = joined(curves);
        assert_eq!(runs.iter().map(Vec::len).collect::<Vec<_>>(), [4, 1, 1]);
    }

    #[test]
    fn a_curve_along_an_edge_of_two_faces_is_kept_once() {
        let runs = joined(vec![
            line([0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line([10.0, 0.0, 0.0], [0.0, 0.0, 0.0]),
            circle(5.0),
            circle(5.0),
        ]);
        assert_eq!(runs.len(), 2);
    }

    #[test]
    fn runs_end_where_three_pieces_meet() {
        let hub = [0.0; 3];
        let runs = joined(vec![
            line(hub, [10.0, 0.0, 0.0]),
            line(hub, [0.0, 10.0, 0.0]),
            line(hub, [0.0, 0.0, 10.0]),
            line([10.0, 0.0, 0.0], [20.0, 0.0, 0.0]),
        ]);
        assert_eq!(runs.iter().map(Vec::len).collect::<Vec<_>>(), [2, 1, 1]);
    }
}
