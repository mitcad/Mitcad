// SPDX-License-Identifier: MIT
//! Sketches on cylindrical and conical faces (mitcad#1768): the face's
//! development found at every evaluation ([`development`]), the sketch's
//! curves as curves on the face ([`curve3`]), its profiles raised or sunk
//! along the face's normals ([`wrapped_regions`], Extrude and Emboss) and
//! its curves laid onto the face as Split Face's tool ([`curves_tool`]).
//!
//! The map itself is `mitcad_model::developed` (below the model, for the
//! sketch's output): a sketch point goes onto the face as an emboss's wrap
//! lays a sketch onto it, so that what the kernel wraps lands where the
//! sketch's curves are drawn.

use std::f64::consts::TAU;

use mitcad_model_base::segments::NamedSegment;
use mitcad_vec3::{add, dot, scale, unit};

use super::EvalContext;
use super::UNSUPPORTED;
use super::emboss::counted;
use super::sketch::{SketchOutput, SketchPlane, face_body};
use crate::developed::{DevelopedSurface, Development, Lines, fitted};
use crate::ids::{BodyUid, EntityUid, FeatureUid};
use crate::kernel::{
    Axis, Curve3, EmbossWrapSpec, FaceEmbossSpec, FaceRegion, FaceRulingKind, FaceRulings, Kernel,
    KernelError, RuledBand, WrappedCurvesSpec,
};
use crate::notice::{NoticePlace, about_place};
use crate::profile::{ProfileRegion, SegmentGeometry};
use crate::sketch::geometry::{Curve2, angle_after};
use crate::sweeps::PathCurve;
use crate::topo::{FaceName, TopoName};

// The tops of tapered profiles on a general cone or cylinder (mitcad#4312).
mod taper;

/// The development of a sketch's curved face, from the bodies before the
/// sketch: the face's cylinder or cone, the sketch's origin at the face's
/// low end along its axis (counted towards +Z, else +Y, else +X, as an
/// emboss's Along Axis counts; a cone's at its other end when the low end
/// is its apex) at the plane's angle about the axis from the reference
/// direction across it (the model X axis, else Y), the sketch's y axis
/// along the counted axis and its x axis to the right as the face is seen
/// from outside the material.
pub(crate) fn development<K: Kernel>(
    plane: &SketchPlane,
    ctx: &mut EvalContext<'_, K>,
) -> Result<Development, String> {
    let SketchPlane::Developed { face, body, angle } = plane else {
        return Err("the sketch is not on a curved face".to_owned());
    };
    let shapes = match body {
        Some(body) => vec![(*body, ctx.body(*body)?)],
        None => ctx.bodies(),
    };
    let (found_body, shape, found) = face_body(ctx.kernel, ctx.cut_walls(), face, shapes)?;
    let found = found.map(|found| super::renamed::taken(ctx, "face", &**face, found));
    let name = found.as_ref().unwrap_or(&**face);
    let place = || NoticePlace::face(face.to_string());
    if let Ok(cylinder) = ctx.kernel.face_cylinder(&shape, name) {
        let along = unit(cylinder.axis.direction)
            .ok_or_else(|| about_place(place(), "the sketch's cylindrical face has no axis"))?;
        let up = counted(along);
        // Its low end along the counted axis.
        let start = if dot(up, along) > 0.0 {
            cylinder.axis.origin
        } else {
            add(cylinder.axis.origin, scale(along, cylinder.length))
        };
        return Development::new(
            DevelopedSurface::Cylinder {
                radius: cylinder.radius,
            },
            start,
            up,
            cylinder.internal,
            0.0,
            crate::datum::default_x_axis(up),
            *angle,
            up,
        )
        .ok_or_else(|| about_place(place(), "the sketch's cylindrical face has no size"));
    }
    if let Ok(cone) = ctx.kernel.face_cone(&shape, name) {
        let up = counted(cone.axis);
        // The face's extent along the cone's axis, from its edges.
        let curves = ctx
            .kernel
            .curves_of(&shape, &TopoName::Face(name.clone()))
            .map_err(|e| about_place(place(), &format!("the sketch's conical face: {e}")))?;
        let heights: Vec<f64> = curves
            .iter()
            .flat_map(super::path::samples)
            .map(|p| dot(mitcad_vec3::sub(p, cone.apex), cone.axis))
            .collect();
        let low = heights.iter().copied().fold(f64::INFINITY, f64::min);
        let high = heights.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if !(low.is_finite() && high.is_finite() && high > 0.0) {
            return Err(about_place(
                place(),
                "the sketch's conical face has no edges to measure it by",
            ));
        }
        let size = high.abs().max(1.0);
        // The end lowest along the counted axis, unless it is the apex.
        let (first, other) = if dot(up, cone.axis) > 0.0 {
            (low, high)
        } else {
            (high, low)
        };
        let start = if first > 1e-6 * size { first } else { other };
        return Development::new(
            DevelopedSurface::Cone {
                half_angle: cone.half_angle,
            },
            cone.apex,
            cone.axis,
            cone.internal,
            start,
            crate::datum::default_x_axis(up),
            *angle,
            up,
        )
        .ok_or_else(|| about_place(place(), "the sketch's conical face lies only at its apex"));
    }
    // A general cone or cylinder (mitcad#4290): straight lines through one
    // point, or all parallel.
    let body = found_body;
    match ctx.kernel.face_rulings(&shape, name) {
        Ok(rulings) => ruled_development(&rulings, body, name, place),
        Err(KernelError::Unsupported(_)) => Err(about_place(
            place(),
            "the sketch's face is neither cylindrical nor conical",
        )),
        Err(e) => Err(about_place(place(), &format!("the sketch's face: {e}"))),
    }
}

/// The development of a general cone or cylinder (mitcad#4290), or the
/// face's refusal in words: the sketch's origin at the face's middle, its y
/// axis along the face's straight line there (away from a cone's apex, up a
/// cylinder's counted direction as a cylinder of revolution's axis), its x
/// axis to the right as the face is seen from outside.
fn ruled_development(
    rulings: &FaceRulings,
    body: BodyUid,
    face: &FaceName,
    place: impl Fn() -> NoticePlace,
) -> Result<Development, String> {
    let lines = match &rulings.kind {
        FaceRulingKind::Cone { apex } => Lines::Cone { apex: *apex },
        FaceRulingKind::Cylinder { direction } => Lines::Cylinder {
            direction: *direction,
        },
        FaceRulingKind::Plane => {
            return Err(about_place(
                place(),
                "the sketch's face is flat, neither cylindrical nor conical: sketch on it as on a \
                 plane",
            ));
        }
        FaceRulingKind::Bent => {
            return Err(about_place(
                place(),
                "the sketch's face bends in two directions, so it cannot be unrolled flat: \
                 sketch on a plane, or on a face that is straight in one direction, such as a \
                 cylinder's, a cone's or a loft's to a point",
            ));
        }
        FaceRulingKind::Twisted => {
            return Err(about_place(
                place(),
                "the sketch's face is made of straight lines but twists along them, so it cannot \
                 be unrolled flat",
            ));
        }
        FaceRulingKind::Tangent => {
            return Err(about_place(
                place(),
                &format!(
                    "{UNSUPPORTED}the sketch's face unrolls flat, but its straight lines neither \
                     meet in one point nor run side by side"
                ),
            ));
        }
    };
    let up = match lines {
        Lines::Cylinder { direction } => counted(direction),
        Lines::Cone { .. } => [0.0, 0.0, 1.0],
    };
    Development::ruled(
        lines,
        rulings.across.clone(),
        [rulings.point, rulings.normal, up],
        Some((body, face.clone())),
    )
    .ok_or_else(|| {
        about_place(
            place(),
            "the sketch's face is too small or runs into its apex where its middle is",
        )
    })
}

/// A sketch curve on the face: a line along a cylinder's axis or a cone's
/// generator, a circle about the axis (a cylinder's line around it, a
/// cone's arc about its apex), a helix (a cylinder's slanted line); other
/// curves through their points (`Development::curve`).
pub(crate) fn curve3(development: &Development, curve: &Curve2) -> Curve3 {
    let exact = match curve {
        Curve2::Line { a, b } => return development.line(*a, *b),
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => development.arc_about_apex(*center, *radius, *start, angle_after(*start, *end)),
        Curve2::Circle {
            center,
            radius,
            start,
        } => development.arc_about_apex(*center, *radius, *start, start + TAU),
        _ => None,
    };
    exact.unwrap_or_else(|| {
        let (t0, t1) = curve.domain();
        development.curve(&|t| curve.point(t), t0, t1)
    })
}

/// The length of a sketch curve on the face.
#[cfg(test)]
pub(crate) fn length_on_face(development: &Development, curve: &Curve2) -> f64 {
    let (t0, t1) = curve.domain();
    development.length_on_face(&|t| curve.point(t), t0, t1)
}

/// The tool of a developed sketch's profiles raised out of the material by
/// `depth` along the face's normals or sunk into it, the walls tilted by
/// `taper` (radians, as an emboss's): the kernel's wrap of the regions
/// onto the face (`Kernel::wrapped_emboss`, faces named as an emboss's);
/// on a general cone or cylinder the kernel's regions raised on the face
/// (`Kernel::face_emboss`), a taper's tops moved on the face's development
/// moved by the depth (mitcad#4312, `taper.rs`).
pub(crate) fn wrapped_regions<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    development: &Development,
    regions: &[ProfileRegion],
    depth: f64,
    raise: bool,
    taper: f64,
) -> Result<K::Shape, String> {
    // A general cone or cylinder (mitcad#4290): the regions' curves laid on
    // the face, raised on the face's own surface by the kernel.
    if let DevelopedSurface::Ruled(ruled) = &development.surface {
        let (shape, face) = ruled_face(ctx, ruled)?;
        let offset = if raise { depth } else { -depth };
        // A taper (mitcad#4312) moves the loops by `depth tan(taper)` on
        // the top.
        let tapered = (taper != 0.0).then(|| (&**ruled, offset, depth * taper.tan()));
        let on_face: Vec<FaceRegion> = regions
            .iter()
            .map(|region| face_region(development, region, tapered))
            .collect::<Result<_, _>>()?;
        let spec = FaceEmbossSpec {
            feature: ctx.uid,
            body: &shape,
            face: &face,
            regions: &on_face,
            offset,
        };
        return ctx.kernel.face_emboss(&spec).map_err(|e| e.to_string());
    }
    let outwards = if development.internal { -1.0 } else { 1.0 };
    let offset = if raise { outwards } else { -outwards } * depth;
    let radius = development.radius();
    let half_angle = development.half_angle();
    if radius + offset * half_angle.cos() <= radius * 1e-6 {
        return Err(format!(
            "the depth {depth} mm reaches the axis of the sketch's face"
        ));
    }
    let spec = EmbossWrapSpec {
        feature: ctx.uid,
        frame: development.frame,
        regions,
        axis: Axis {
            origin: development.origin,
            direction: development.axis,
        },
        radius,
        to_radius: radius + offset,
        half_angle,
        taper,
    };
    ctx.kernel.wrapped_emboss(&spec).map_err(|e| e.to_string())
}

/// Split Face's tool of a developed sketch's curves (`curves`, or every
/// curve but construction curves when empty): each laid onto the face and
/// ruled a little along its normals both ways (`Kernel::wrapped_curves`),
/// a surface body that crosses the face along the curves.
pub(crate) fn curves_tool<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    sketch: FeatureUid,
    development: &Development,
    output: &SketchOutput,
    curves: &[EntityUid],
) -> Result<K::Shape, String> {
    let name = ctx.feature_name(sketch);
    for id in curves {
        if !output.solved.curves.contains_key(id) {
            return Err(format!("{name} has no curve {}", id.curve_name()));
        }
    }
    let construction = super::path::construction_curves(ctx, sketch);
    let named: Vec<NamedSegment> = output
        .solved
        .curves
        .iter()
        .filter(|(id, _)| {
            if curves.is_empty() {
                !construction.contains(*id)
            } else {
                curves.contains(*id)
            }
        })
        .map(|(id, curve)| NamedSegment {
            name: id.curve_name(),
            geometry: curve.whole(),
        })
        .collect();
    if named.is_empty() {
        return Err(format!("{name} has none of the curves"));
    }
    // A general cone or cylinder (mitcad#4290): each curve on the face
    // moved a little along its normals both ways, ruled between.
    if development.surface.ruled().is_some() {
        let width = (0.1 * development.radius()).min(0.5);
        let mut bands = Vec::with_capacity(named.len());
        for (id, curve) in &output.solved.curves {
            if !named.iter().any(|n| n.name == id.curve_name()) {
                continue;
            }
            let (t0, t1) = curve.domain();
            let f = |t: f64| curve.point(t);
            let moved = |by: f64| {
                let on = |t: f64| {
                    let p = f(t);
                    let (at, normal) = (development.point(p), development.normal(p));
                    std::array::from_fn(|i| at[i] + by * normal[i])
                };
                fitted(&on, t0, t1, 1e-7 * development.radius().max(1.0))
            };
            bands.push(RuledBand {
                name: id.curve_name(),
                from: moved(-width),
                to: moved(width),
            });
        }
        return ctx
            .kernel
            .ruled_bands(ctx.uid, &bands)
            .map_err(|e| e.to_string());
    }
    let radius = development.radius();
    let width = (0.1 * radius).min(0.5);
    let spec = WrappedCurvesSpec {
        feature: ctx.uid,
        frame: development.frame,
        curves: &named,
        axis: Axis {
            origin: development.origin,
            direction: development.axis,
        },
        radius,
        half_angle: development.half_angle(),
        inner: -width,
        outer: width,
    };
    ctx.kernel.wrapped_curves(&spec).map_err(|e| e.to_string())
}

/// The body and face a general cone's or cylinder's sketch lies on
/// (mitcad#4290), as the body is now: its shape and the face's name there.
fn ruled_face<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    ruled: &crate::developed::Ruled,
) -> Result<(K::Shape, FaceName), String> {
    let Some((body, face)) = &ruled.face else {
        return Err("the sketch's face is not known".to_owned());
    };
    let shapes = vec![(*body, ctx.body(*body)?)];
    let (_, shape, renamed) = face_body(ctx.kernel, ctx.cut_walls(), face, shapes)?;
    Ok((
        shape,
        renamed.map_or_else(|| face.clone(), |found| found.name),
    ))
}

/// A segment's points by its parameter and the parameter's range; None for
/// a B-spline whose knots do not fit.
#[allow(clippy::type_complexity)]
fn segment_points(
    geometry: &SegmentGeometry,
) -> Option<(Box<dyn Fn(f64) -> [f64; 2] + '_>, f64, f64)> {
    let on_ellipse = |center: [f64; 2], a: f64, b: f64, rotation: f64| {
        move |t: f64| {
            let (x, y) = (a * t.cos(), b * t.sin());
            [
                center[0] + x * rotation.cos() - y * rotation.sin(),
                center[1] + x * rotation.sin() + y * rotation.cos(),
            ]
        }
    };
    let after = |start: f64, end: f64| if end <= start { end + TAU } else { end };
    Some(match geometry {
        SegmentGeometry::Line { start, end } => (
            Box::new(move |t: f64| std::array::from_fn(|i| start[i] + (end[i] - start[i]) * t)),
            0.0,
            1.0,
        ),
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => (
            Box::new(on_ellipse(*center, *radius, *radius, 0.0)),
            *start_angle,
            after(*start_angle, *end_angle),
        ),
        SegmentGeometry::Circle {
            center,
            radius,
            start,
        } => (
            Box::new(on_ellipse(*center, *radius, *radius, 0.0)),
            *start,
            start + TAU,
        ),
        SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } => (
            Box::new(on_ellipse(*center, *major_radius, *minor_radius, *rotation)),
            0.0,
            TAU,
        ),
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => (
            Box::new(on_ellipse(*center, *major_radius, *minor_radius, *rotation)),
            *start_angle,
            after(*start_angle, *end_angle),
        ),
        SegmentGeometry::BSpline { knots, .. } => {
            let (first, last) = (*knots.first()?, *knots.last()?);
            mitcad_model_base::segments::bspline_point(geometry, first)?;
            (
                Box::new(move |t: f64| {
                    mitcad_model_base::segments::bspline_point(geometry, t).unwrap_or([0.0, 0.0])
                }),
                first,
                last,
            )
        }
    })
}

/// A curve of a profile loop in the sketch, along the loop's way round
/// (mitcad#4290): its segment's points over `t0` to `t1`, turned round
/// where the segment runs against the loop.
pub(super) struct LoopCurve<'a> {
    pub name: String,
    points: Box<dyn Fn(f64) -> [f64; 2] + 'a>,
    pub t0: f64,
    pub t1: f64,
    back: bool,
    /// A sketch line (one of the face's straight lines where it runs along
    /// one).
    line: bool,
}

impl LoopCurve<'_> {
    /// The sketch point at `t` along the loop's way.
    pub fn at(&self, t: f64) -> [f64; 2] {
        (self.points)(if self.back { self.t0 + self.t1 - t } else { t })
    }
}

/// A region's loops as [`LoopCurve`]s, the outer one first.
fn loop_curves(region: &ProfileRegion) -> Result<Vec<Vec<LoopCurve<'_>>>, String> {
    let mut loops = Vec::with_capacity(region.loops.len());
    for profile_loop in &region.loops {
        let reversed = profile_loop.reversed();
        let mut curves = Vec::with_capacity(profile_loop.segments.len());
        for (segment, back) in profile_loop.segments.iter().zip(reversed) {
            let (points, t0, t1) = segment_points(&segment.geometry).ok_or_else(|| {
                format!(
                    "a curve of the region {} has no points to lay on the face",
                    region.key
                )
            })?;
            curves.push(LoopCurve {
                name: segment.key.to_string(),
                points,
                t0,
                t1,
                back,
                line: matches!(segment.geometry, SegmentGeometry::Line { .. }),
            });
        }
        loops.push(curves);
    }
    Ok(loops)
}

/// A profile region of a general cone's or cylinder's sketch on the face
/// (mitcad#4290): each loop's segments as curves on the face, end to end
/// round the loop, named after their segments. Tapered (mitcad#4312,
/// `(height along the normals, shift on the top)`), with the tops the
/// taper moves the loops to.
fn face_region(
    development: &Development,
    region: &ProfileRegion,
    taper: Option<(&crate::developed::Ruled, f64, f64)>,
) -> Result<FaceRegion, String> {
    let curves = loop_curves(region)?;
    let loops = curves
        .iter()
        .map(|curves| {
            curves
                .iter()
                .map(|c| PathCurve {
                    name: c.name.clone(),
                    curve: if c.line {
                        development.line(c.at(c.t0), c.at(c.t1))
                    } else {
                        development.curve(&|t| c.at(t), c.t0, c.t1)
                    },
                })
                .collect()
        })
        .collect();
    let tops = match taper {
        Some((ruled, h, shift)) => taper::tops(development, ruled, &curves, h, shift)?,
        None => Vec::new(),
    };
    Ok(FaceRegion {
        key: region.key.to_string(),
        loops,
        tops,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rod() -> Development {
        Development::new(
            DevelopedSurface::Cylinder { radius: 10.0 },
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 1.0],
            false,
            0.0,
            [1.0, 0.0, 0.0],
            0.0,
            [0.0, 0.0, 1.0],
        )
        .unwrap()
    }

    #[test]
    fn sketch_lines_and_arcs_go_onto_the_face() {
        let d = rod();
        let around = Curve2::Line {
            a: [0.0, 5.0],
            b: [10.0 * std::f64::consts::PI, 5.0],
        };
        // Half a turn around the rod: a half circle.
        assert!(matches!(curve3(&d, &around), Curve3::Conic { .. }));
        assert!((length_on_face(&d, &around) - 10.0 * std::f64::consts::PI).abs() < 1e-6);
        // A circle in the sketch keeps its length on a cylinder.
        let circle = Curve2::Circle {
            center: [0.0, 5.0],
            radius: 3.0,
            start: 0.0,
        };
        assert!(matches!(curve3(&d, &circle), Curve3::BSpline { .. }));
        assert!((length_on_face(&d, &circle) - 6.0 * std::f64::consts::PI).abs() < 1e-6);
    }
}
