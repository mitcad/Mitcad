// SPDX-License-Identifier: MIT
//! Where a section's plane cuts a torus face through its axis, or a sphere
//! face, in circles (mitcad#4324: a fillet round a turned part, dimensioned
//! in a section through the part's axis).
//!
//! - A plane through a torus face's axis cuts it in two circles of its
//!   tube's radius, one either side of the axis, centred on the tube's
//!   centre circle; a plane through a sphere face cuts it in a circle,
//!   of the sphere's radius through its centre and smaller off it. A torus
//!   cut off its axis leaves curves that are no circles and is left out.
//! - The view draws the cut faces' outlines; where they run along such a
//!   circle (their points on it, within the planar faces' tolerance) they
//!   are the face's cut, in pieces where a gap breaks it, as a planar
//!   face's cut line is (mitcad#1361). Each piece is a pick of its own,
//!   `{"body", "face", "on_cut": [a, b]}`, picked whole (an arc, or a whole
//!   circle) and by its ends (`point` `start`, `end`). `on_cut` is the
//!   piece's middle in the face's own coordinates: on a torus the angle
//!   round its axis (radians, from the first of `face_axes(axis)` towards
//!   the second) and the tube's angle there (0 out from the axis, a
//!   quarter along it); on a sphere its longitude and latitude about the
//!   body's z axis (longitude from the first of `face_axes(z)`). It is
//!   found again on every draw as the piece that point lies on, so a
//!   dimension on it follows the model.
//! - The view looks at the section's plane square on, so each piece is
//!   seen end on at its true radius: a Radius is the fillet's radius, a
//!   Diameter twice it, and the Dimension tool's Auto a radius on an arc
//!   (a diameter on a whole circle).

use std::f64::consts::{PI, TAU};

use mitcad_model::datum::{SurfaceGeometry, Vec3};
use mitcad_model::topo::FaceName;
use mitcad_model::transform::Transform;
use mitcad_model_drawing::annotate::{self, BodyGeometry, PickPoint, Seen, ViewPick};
use mitcad_model_drawing::{CutFace, CutPlane, P2, ViewSpec};

use super::{
    ANOTHER_LEG, CUT_JOIN, CutAt, Found, OnLeg, PLANE_TOLERANCE, ViewAt, body_point, side, sub3,
};

/// How far a torus face's axis may turn out of the section's plane for
/// the plane to run through it, as the sine of the angle.
const AXIS_IN_PLANE: f64 = 1e-6;
/// The widest turn one segment of a cut face's outline may make round a
/// circle's centre to be a piece of that circle (radians): the outline's
/// points along a round edge lie much closer together.
const MAX_STEP: f64 = PI / 2.0;
/// How near a whole turn a piece's sweep comes to be a whole circle,
/// radians.
const WHOLE: f64 = 1e-6;

/// The body's z axis: a sphere face's longitude and latitude are about it.
const SPHERE_POLE: Vec3 = [0.0, 0.0, 1.0];

/// A face a section's plane may cut in circles, in its body's
/// coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum CutRound {
    /// Its centre, unit axis, the tube's centre circle's radius and the
    /// tube's.
    Torus {
        center: Vec3,
        axis: Vec3,
        major: f64,
        minor: f64,
    },
    Sphere {
        center: Vec3,
        radius: f64,
    },
}

impl CutRound {
    /// The face a surface is, when it is a torus or a sphere.
    pub(super) fn of(surface: &SurfaceGeometry) -> Option<Self> {
        match *surface {
            SurfaceGeometry::Torus {
                center,
                axis,
                major_radius,
                minor_radius,
            } => Some(Self::Torus {
                center,
                axis: mitcad_vec3::unit(axis)?,
                major: major_radius,
                minor: minor_radius,
            }),
            SurfaceGeometry::Sphere { center, radius } => Some(Self::Sphere { center, radius }),
            _ => None,
        }
    }

    /// A point of the face (its body's coordinates) in its own
    /// coordinates (`on_cut`).
    fn own(&self, p: Vec3) -> [f64; 2] {
        match *self {
            Self::Torus {
                center,
                axis,
                major,
                ..
            } => {
                let d = sub3(p, center);
                let h = mitcad_vec3::dot(d, axis);
                let radial = mitcad_vec3::add_scaled(d, axis, -h);
                let (x, y) = annotate::face_axes(axis);
                [
                    mitcad_vec3::dot(radial, y).atan2(mitcad_vec3::dot(radial, x)),
                    h.atan2(mitcad_vec3::norm(radial) - major),
                ]
            }
            Self::Sphere { center, .. } => {
                let d = sub3(p, center);
                let (x, y) = annotate::face_axes(SPHERE_POLE);
                let (u, v) = (mitcad_vec3::dot(d, x), mitcad_vec3::dot(d, y));
                [
                    v.atan2(u),
                    mitcad_vec3::dot(d, SPHERE_POLE).atan2(u.hypot(v)),
                ]
            }
        }
    }

    /// The point of the face (its body's coordinates) at its own
    /// coordinates ([`CutRound::own`]).
    fn point(&self, on: [f64; 2]) -> Vec3 {
        match *self {
            Self::Torus {
                center,
                axis,
                major,
                minor,
            } => {
                let (x, y) = annotate::face_axes(axis);
                let (s, c) = on[0].sin_cos();
                let out = mitcad_vec3::add(mitcad_vec3::scale(x, c), mitcad_vec3::scale(y, s));
                let (sv, cv) = on[1].sin_cos();
                mitcad_vec3::add_scaled(
                    mitcad_vec3::add_scaled(center, out, major + minor * cv),
                    axis,
                    minor * sv,
                )
            }
            Self::Sphere { center, radius } => {
                let (x, y) = annotate::face_axes(SPHERE_POLE);
                let (s, c) = on[0].sin_cos();
                let (sl, cl) = on[1].sin_cos();
                let out = mitcad_vec3::add(
                    mitcad_vec3::scale(
                        mitcad_vec3::add(mitcad_vec3::scale(x, c), mitcad_vec3::scale(y, s)),
                        cl,
                    ),
                    mitcad_vec3::scale(SPHERE_POLE, sl),
                );
                mitcad_vec3::add_scaled(center, out, radius)
            }
        }
    }

    /// The circles where the section's plane cuts it, in the drawing's
    /// coordinates (the face placed by `transform`): each centre, on the
    /// plane, and radius. None for a torus whose axis the plane does not
    /// run through, and where the plane misses the face.
    fn circles(&self, cut: &CutPlane, transform: &Transform) -> Vec<(Vec3, f64)> {
        match *self {
            Self::Torus {
                center,
                axis,
                major,
                minor,
            } => {
                let Some(axis) = mitcad_vec3::unit(transform.apply_vector(axis)) else {
                    return Vec::new();
                };
                if mitcad_vec3::dot(axis, cut.normal).abs() > AXIS_IN_PLANE {
                    return Vec::new();
                }
                let c = transform.apply_point(center);
                let off = side(cut, c);
                if off.abs() > PLANE_TOLERANCE {
                    return Vec::new();
                }
                let foot = mitcad_vec3::add_scaled(c, cut.normal, -off);
                if major <= PLANE_TOLERANCE {
                    return vec![(foot, minor)];
                }
                let Some(across) = mitcad_vec3::unit(mitcad_vec3::cross(axis, cut.normal)) else {
                    return Vec::new();
                };
                vec![
                    (mitcad_vec3::add_scaled(foot, across, major), minor),
                    (mitcad_vec3::add_scaled(foot, across, -major), minor),
                ]
            }
            Self::Sphere { center, radius } => {
                let c = transform.apply_point(center);
                let off = side(cut, c);
                if off.abs() >= radius - PLANE_TOLERANCE {
                    return Vec::new();
                }
                vec![(
                    mitcad_vec3::add_scaled(c, cut.normal, -off),
                    (radius * radius - off * off).sqrt(),
                )]
            }
        }
    }
}

/// The torus and sphere faces of a body that a section may cut in
/// circles, each by its name.
pub(super) fn cut_rounds(geometry: &BodyGeometry) -> Vec<(FaceName, CutRound)> {
    let tori = geometry.tori.iter().map(|t| {
        (
            t.face.clone(),
            CutRound::Torus {
                center: t.center,
                axis: t.axis,
                major: t.major,
                minor: t.minor,
            },
        )
    });
    let spheres = geometry.curved.iter().filter_map(|c| match c.surface {
        SurfaceGeometry::Sphere { center, radius } => {
            Some((c.face.clone(), CutRound::Sphere { center, radius }))
        }
        _ => None,
    });
    tori.chain(spheres).collect()
}

/// An angle as the same direction within half a turn of `near`.
fn wrapped(angle: f64, near: f64) -> f64 {
    near + (angle - near + PI).rem_euclid(TAU) - PI
}

/// A circle where a section's plane cuts a face, as the view draws it: its
/// centre and radius (view mm) and its pieces, each the angles (view
/// radians, counter-clockwise) from its start to its end; a whole circle
/// a whole turn.
pub(super) struct CutCircle {
    center: P2,
    radius: f64,
    /// The section's plane along the view's eye.
    depth: f64,
    pieces: Vec<(f64, f64)>,
}

impl CutCircle {
    /// The view point at an angle round it.
    fn at(&self, angle: f64) -> P2 {
        let (s, c) = angle.sin_cos();
        [
            self.center[0] + self.radius * c,
            self.center[1] + self.radius * s,
        ]
    }

    /// The angle of a view point round its centre.
    fn angle(&self, p: P2) -> f64 {
        (p[1] - self.center[1]).atan2(p[0] - self.center[0])
    }

    /// How far a view point lies from it.
    fn off(&self, p: P2) -> f64 {
        ((p[0] - self.center[0]).hypot(p[1] - self.center[1]) - self.radius).abs()
    }

    /// A view point of the cut, in the model: on the section's plane, which
    /// the view looks at square on.
    fn lift(&self, spec: &ViewSpec, p: P2) -> Vec3 {
        mitcad_vec3::add(
            mitcad_vec3::add(
                mitcad_vec3::scale(spec.x_axis, p[0]),
                mitcad_vec3::scale(spec.y_axis(), p[1]),
            ),
            mitcad_vec3::scale(spec.toward_eye, self.depth),
        )
    }

    /// The piece from `low` to `high` as the view sees it: an arc, or the
    /// whole circle, seen end on; standing for it its centre.
    fn found(&self, spec: &ViewSpec, low: f64, high: f64) -> Found {
        let arc = (high - low < TAU - WHOLE).then_some((low, high));
        Found {
            seen: Seen::Circle {
                center: self.center,
                radius: self.radius,
                end_on: true,
                across: [1.0, 0.0],
                arc,
            },
            at: self.lift(spec, self.center),
        }
    }

    /// The point at an angle round it as the view sees it.
    fn point(&self, spec: &ViewSpec, angle: f64) -> Found {
        let p = self.at(angle);
        Found {
            seen: Seen::Point(p),
            at: self.lift(spec, p),
        }
    }

    /// The piece an angle round it lies on (within `CUT_JOIN` along it).
    fn piece_at(&self, angle: f64) -> Option<(f64, f64)> {
        let join = CUT_JOIN / self.radius.max(1e-9);
        self.pieces.iter().copied().find(|&(low, high)| {
            let a = low - join + (angle - low + join).rem_euclid(TAU);
            high - low >= TAU - WHOLE || a <= high + join
        })
    }
}

/// Where a section's plane cuts a face along a circle (`center` on the
/// plane, the drawing's coordinates, and `radius`), as the view draws it:
/// the segments of the cut faces' outlines whose ends lie on the circle,
/// joined end to end into pieces. None where no outline runs along it.
fn cut_circle(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    at: &CutAt,
    center: Vec3,
    radius: f64,
) -> Option<CutCircle> {
    let spec = &view.placed.spec;
    let mut circle = CutCircle {
        center: spec.project(center),
        radius,
        depth: mitcad_vec3::dot(center, spec.toward_eye),
        pieces: Vec::new(),
    };
    if radius <= PLANE_TOLERANCE {
        return None;
    }
    let mut ranges: Vec<(f64, f64)> = Vec::new();
    for lp in cuts.iter().flatten() {
        for i in 0..lp.len() {
            let (a, b) = (lp[i], lp[(i + 1) % lp.len()]);
            if (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-9
                || !at.holds(a, b)
                || circle.off(a) > PLANE_TOLERANCE
                || circle.off(b) > PLANE_TOLERANCE
            {
                continue;
            }
            let start = circle.angle(a);
            let sweep = wrapped(circle.angle(b), start) - start;
            if sweep.abs() > MAX_STEP {
                continue;
            }
            let low = start.min(start + sweep).rem_euclid(TAU);
            ranges.push((low, low + sweep.abs()));
        }
    }
    if ranges.is_empty() {
        return None;
    }
    let join = CUT_JOIN / radius;
    ranges.sort_by(|x, y| x.0.total_cmp(&y.0));
    let mut pieces: Vec<(f64, f64)> = Vec::new();
    for (low, high) in ranges {
        match pieces.last_mut() {
            Some(last) if low <= last.1 + join => last.1 = last.1.max(high),
            _ => pieces.push((low, high)),
        }
    }
    // The last piece running on round past the first's start.
    if pieces.len() > 1 {
        let first = pieces[0];
        let last = pieces[pieces.len() - 1];
        if last.1 + join >= first.0 + TAU {
            pieces.remove(0);
            let n = pieces.len();
            pieces[n - 1] = (last.0, last.1.max(first.1 + TAU));
        }
    }
    circle.pieces = pieces
        .into_iter()
        .map(|(low, high)| {
            if high - low >= TAU - join {
                (low, low + TAU)
            } else {
                // Its start within half a turn of 0, as the view's arcs
                // are.
                let start = wrapped(low, 0.0);
                (start, start + (high - low))
            }
        })
        .collect();
    Some(circle)
}

/// The circles where a section's plane cuts a torus or a sphere face
/// (`round`, where the view draws its body) as the view draws them, from the cut
/// faces of its own body (`cuts`). Empty off a section and on a view that
/// does not look at its plane square on.
fn cut_circles(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    round: &CutRound,
    placing: &OnLeg<'_>,
) -> Vec<CutCircle> {
    let eye = view.placed.spec.toward_eye;
    placing
        .cuts(view)
        .iter()
        .filter(|at| mitcad_vec3::dot(at.plane.normal, eye).abs() >= 1.0 - 1e-9)
        .flat_map(|at| {
            round
                .circles(&at.plane, &placing.transform)
                .into_iter()
                .filter_map(|(center, radius)| cut_circle(view, cuts, at, center, radius))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// A piece of a face's cut circle as picked, with how the view sees it,
/// and its ends likewise.
pub(super) type ArcPiece = (ViewPick, Found, Vec<(ViewPick, Found)>);

/// Each piece of the circles where a section's plane cuts a torus or a
/// sphere face (`face`, `round`), picked at its middle as `on_cut` keeps
/// it, with how the view sees it; and the ends of an arc (`start`, `end`),
/// which a click takes where no edge's end is seen. `base`: the pick of
/// its body.
pub(super) fn round_arc_candidates(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    face: &FaceName,
    round: &CutRound,
    placing: &OnLeg<'_>,
    base: &ViewPick,
) -> Vec<ArcPiece> {
    let spec = &view.placed.spec;
    let transform = &placing.transform;
    let mut out = Vec::new();
    for circle in cut_circles(view, cuts, round, placing) {
        for &(low, high) in &circle.pieces {
            let found = circle.found(spec, low, high);
            let middle = circle.lift(spec, circle.at((low + high) / 2.0));
            let piece = ViewPick {
                face: Some(face.clone()),
                on_cut: Some(round.own(body_point(transform, middle))),
                ..base.clone()
            };
            let ends = if high - low >= TAU - WHOLE {
                Vec::new()
            } else {
                [(PickPoint::Start, low), (PickPoint::End, high)]
                    .into_iter()
                    .map(|(point, angle)| {
                        (
                            ViewPick {
                                point: Some(point),
                                ..piece.clone()
                            },
                            circle.point(spec, angle),
                        )
                    })
                    .collect()
            };
            out.push((piece, found, ends));
        }
    }
    out
}

/// The piece of a torus or a sphere face's cut circle a pick names
/// (`on_cut`, its `point` an end or the centre), as the view sees it now
/// where it draws the face at `placing` (`lying`: where the face's body
/// lies).
pub(super) fn round_arc_found(
    view: &ViewAt<'_>,
    cuts: &[CutFace],
    round: &CutRound,
    placing: &OnLeg<'_>,
    lying: &Transform,
    pick: &ViewPick,
) -> Result<Found, String> {
    let on = pick
        .on_cut
        .ok_or_else(|| "a piece of a cut is picked by a point on it".to_owned())?;
    let spec = &view.placed.spec;
    let point = round.point(on);
    // On an angled section the leg that shows the point (mitcad#6999).
    if spec.leg_showing(lying.apply_point(point)) != placing.number() {
        return Err(ANOTHER_LEG.to_owned());
    }
    let p = spec.project(placing.transform.apply_point(point));
    let circles = cut_circles(view, cuts, round, placing);
    let circle = circles
        .iter()
        .min_by(|a, b| a.off(p).total_cmp(&b.off(p)))
        .ok_or_else(|| {
            "the section's plane no longer cuts the rounded face in a circle".to_owned()
        })?;
    let (low, high) = circle.piece_at(circle.angle(p)).ok_or_else(|| {
        "the point picked on the cut of the rounded face lies on no piece of it".to_owned()
    })?;
    Ok(match pick.point {
        Some(PickPoint::Start) => circle.point(spec, low),
        Some(PickPoint::End) => circle.point(spec, high),
        Some(PickPoint::Center) => Found {
            seen: Seen::Point(circle.center),
            at: circle.lift(spec, circle.center),
        },
        Some(PickPoint::DetailStart | PickPoint::DetailEnd) => {
            return Err(
                "where a detail's circle cuts an edge is picked by the edge alone".to_owned(),
            );
        }
        None => circle.found(spec, low, high),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_torus_point_keeps_its_place_in_its_own_coordinates() {
        let torus = CutRound::Torus {
            center: [20.0, 15.0, 11.5],
            axis: [0.0, 0.0, 1.0],
            major: 11.5,
            minor: 1.5,
        };
        let p = [30.44, 15.0, 10.44];
        let on = torus.own(p);
        let back = torus.point(on);
        // The point lies on the tube only roughly: its direction is kept.
        let d = sub3(back, [31.5, 15.0, 11.5]);
        assert!((mitcad_vec3::norm(d) - 1.5).abs() < 1e-9, "{back:?}");
        let q = torus.point(torus.own(back));
        assert!(mitcad_vec3::distance(q, back) < 1e-9, "{q:?} {back:?}");
    }

    #[test]
    fn a_sphere_point_keeps_its_place_in_its_own_coordinates() {
        let sphere = CutRound::Sphere {
            center: [1.0, 2.0, 3.0],
            radius: 4.0,
        };
        let p = [1.0 + 4.0 * 0.6, 2.0, 3.0 + 4.0 * 0.8];
        let q = sphere.point(sphere.own(p));
        assert!(mitcad_vec3::distance(p, q) < 1e-9, "{q:?}");
    }

    #[test]
    fn angles_wrap_within_half_a_turn() {
        assert!((wrapped(3.0 * PI / 2.0, 0.0) + PI / 2.0).abs() < 1e-12);
        assert!((wrapped(-PI / 2.0, PI) - 3.0 * PI / 2.0).abs() < 1e-12);
    }
}
