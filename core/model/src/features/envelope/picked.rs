// SPDX-License-Identifier: MIT
//! The picked geometry a box Envelope holds (mitcad#7911): faces, edges
//! and vertices of bodies, curves and points of sketches, and construction
//! points, all of the component its source is in. Each pick's tight box in
//! the box's frame: a face's over its trimmed part
//! ([`Kernel::face_bounding_boxes`]), an edge's or a sketch curve's over
//! its exact curve ([`Kernel::edge_bounding_boxes`]), a point itself.

use std::collections::BTreeMap;
use std::collections::btree_map::Entry;
use std::str::FromStr;

use crate::features::geom_ref::{GeomRef, Want, resolve_point};
use crate::features::path::SketchCurves;
use crate::features::point_pattern::PointResolver;
use crate::features::renamed::{edge_for, face_for, vertex_for};
use crate::features::spatial_sketch::sketch_entity_geometry;
use crate::features::{CheckContext, EvalContext, FeatureDef};
use crate::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid};
use crate::kernel::{BoundingBox, Curve3, Kernel};
use crate::notice::FeatureError;
use crate::sketch::project::transform_curve;
use crate::sketch::{Ref, SketchEntityRef};
use crate::topo::{FaceName, TopoName};
use crate::transform::Transform;

/// The feature a pick is of: its body's, its sketch or its construction
/// feature; None for the origin and fixed geometry.
pub(super) fn owner(reference: &GeomRef) -> Option<FeatureUid> {
    match reference {
        GeomRef::Face { body, .. }
        | GeomRef::Edge { body, .. }
        | GeomRef::Vertex { body, .. }
        | GeomRef::Body(body) => Some(body.feature),
        GeomRef::Datum(uid)
        | GeomRef::FeatureCurve(uid)
        | GeomRef::SketchCurves { sketch: uid, .. }
        | GeomRef::SketchPoint { sketch: uid, .. }
        | GeomRef::Mount { feature: uid, .. } => Some(*uid),
        GeomRef::Origin(_)
        | GeomRef::FixedPlane { .. }
        | GeomRef::FixedAxis { .. }
        | GeomRef::FixedPoint(_) => None,
    }
}

/// The body a pick is on, if any.
pub(super) fn body(reference: &GeomRef) -> Option<BodyUid> {
    match reference {
        GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } | GeomRef::Vertex { body, .. } => {
            Some(*body)
        }
        _ => None,
    }
}

/// Checks the picks: each once, and something with an extent or a place of
/// its own before the feature.
pub(super) fn check(geometry: &[GeomRef], ctx: &CheckContext<'_>) -> Result<(), String> {
    for (i, reference) in geometry.iter().enumerate() {
        // Two lost picks are the same marker (mitcad#7089).
        if !reference.is_marked() && geometry[..i].contains(reference) {
            return Err(reference.error(|what| format!("{what} is picked more than once")));
        }
        match reference {
            GeomRef::Face { .. } => reference.check(ctx, Want::Face)?,
            GeomRef::Edge { .. } => reference.check(ctx, Want::EdgeOrFace)?,
            GeomRef::Vertex { .. }
            | GeomRef::SketchPoint { .. }
            | GeomRef::Datum(_)
            | GeomRef::Origin(_)
            | GeomRef::FixedPoint(_) => reference.check(ctx, Want::Point)?,
            GeomRef::SketchCurves { sketch, curves } => check_curves(ctx, *sketch, curves)?,
            GeomRef::Body(_)
            | GeomRef::FixedPlane { .. }
            | GeomRef::FixedAxis { .. }
            | GeomRef::Mount { .. }
            | GeomRef::FeatureCurve(_) => {
                return Err(reference.error(|what| {
                    format!("{what} is not a face, an edge, a vertex, a sketch curve or a point")
                }));
            }
        }
    }
    Ok(())
}

/// Curves of a planar or a 3D sketch, construction curves too: they are
/// only measured.
fn check_curves(
    ctx: &CheckContext<'_>,
    sketch: FeatureUid,
    curves: &[EntityUid],
) -> Result<(), String> {
    if !curves.is_empty()
        && let Ok(entry) = ctx.feature(sketch)
        && let FeatureDef::SpatialSketch(def) = &entry.def
    {
        return match curves.iter().find(|c| def.curve(**c).is_none()) {
            Some(lost) => Err(format!("{} has no curve {}", entry.name, lost.curve_name())),
            None => Ok(()),
        };
    }
    SketchCurves {
        sketch,
        curves: curves.to_vec(),
        chain: false,
        reversed: false,
    }
    .check(ctx)
}

/// The tight box of the picks in the frame `to_frame` maps the feature's
/// coordinates into; None without picks. `component` holds them and
/// `placement` leads from its coordinates into the feature's.
pub(super) fn bounds<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    geometry: &[GeomRef],
    (component, placement): (ComponentUid, Transform),
    to_frame: &Transform,
) -> Result<Option<BoundingBox>, String> {
    let kernel = ctx.kernel;
    let map = to_frame.after(&placement);
    let mut framed: BTreeMap<BodyUid, Framed<K::Shape>> = BTreeMap::new();
    let mut boxes: Vec<BoundingBox> = Vec::with_capacity(geometry.len());
    for reference in geometry {
        match reference {
            GeomRef::Face { body, face } => {
                let shape = body_of(ctx, component, *body, reference)?;
                let mut resolver = PointResolver {
                    ctx: &mut *ctx,
                    component,
                };
                let face = face_for(&mut resolver, (*body, &shape), face)?;
                let in_frame = match framed.entry(*body) {
                    Entry::Occupied(held) => held.into_mut(),
                    Entry::Vacant(free) => free.insert(Framed::of(kernel, &shape, &map)?),
                };
                let found = in_frame.face_boxes(kernel, &face)?;
                if found.is_empty() {
                    return Err(gone(reference, "no face of the body has its name"));
                }
                boxes.extend(found);
            }
            GeomRef::Edge { body, edge } => {
                let shape = body_of(ctx, component, *body, reference)?;
                let mut resolver = PointResolver {
                    ctx: &mut *ctx,
                    component,
                };
                let edge = edge_for(&mut resolver, (*body, &shape), edge)?;
                let curves = kernel
                    .curves_of(&shape, &TopoName::Edge(edge))
                    .map_err(|e| {
                        reference.error(|what| format!("{what} has no curve to hold ({e})"))
                    })?;
                if curves.is_empty() {
                    return Err(gone(reference, "no edge of the body has its name"));
                }
                for curve in &curves {
                    boxes.push(curve_box(kernel, &transform_curve(&map, curve))?);
                }
            }
            GeomRef::Vertex { body, vertex } => {
                let shape = body_of(ctx, component, *body, reference)?;
                let mut resolver = PointResolver {
                    ctx: &mut *ctx,
                    component,
                };
                let vertex = vertex_for(&mut resolver, (*body, &shape), vertex)?;
                let point = kernel
                    .vertex_point(&shape, &vertex)
                    .map_err(|e| gone(reference, &e.to_string()))?;
                boxes.push(point_box(map.apply_point(point)));
            }
            GeomRef::SketchCurves { sketch, curves } => {
                for curve in curves {
                    let entity = Ref::Curve(*curve);
                    let found = sketched(ctx, component, reference, *sketch, entity)?;
                    boxes.push(curve_box(kernel, &transform_curve(&map, &found))?);
                }
            }
            GeomRef::SketchPoint { sketch, point } => {
                let entity = Ref::Point(*point);
                let found = sketched(ctx, component, reference, *sketch, entity)?;
                boxes.push(curve_box(kernel, &transform_curve(&map, &found))?);
            }
            _ => {
                if let Some(uid) = owner(reference) {
                    in_component(ctx, component, reference, uid)?;
                }
                let mut resolver = PointResolver {
                    ctx: &mut *ctx,
                    component,
                };
                let point = resolve_point(&mut resolver, reference)?;
                boxes.push(point_box(map.apply_point(point)));
            }
        }
    }
    Ok(boxes.into_iter().reduce(|a, b| a.union(&b)))
}

/// A body with picked faces, in the box's frame: the body itself where its
/// placement into the frame does not turn it (its boxes moved by `shift`),
/// else a turned copy (the box of a turned box would hold more than the
/// face).
struct Framed<S> {
    shape: S,
    /// Each face's names, in the order of [`Kernel::faces`].
    names: Vec<Vec<FaceName>>,
    shift: [f64; 3],
}

impl<S: Clone> Framed<S> {
    fn of<K: Kernel<Shape = S>>(kernel: &K, shape: &S, map: &Transform) -> Result<Self, String> {
        let turn = Transform {
            linear: map.linear,
            translation: [0.0; 3],
        };
        let (shape, shift) = if turn.is_identity() {
            (shape.clone(), map.translation)
        } else {
            let turned = kernel
                .transform_shape(shape, map, None)
                .map_err(|e| format!("the bodies turned into the box's frame: {e}"))?;
            (turned, [0.0; 3])
        };
        let names = kernel
            .face_name_lists(&shape)
            .or_else(|_| {
                kernel
                    .faces(&shape)
                    .map(|faces| faces.into_iter().map(|face| face.names).collect())
            })
            .map_err(|e| e.to_string())?
            .into_iter()
            .map(|names: Vec<String>| {
                names
                    .iter()
                    .filter_map(|name| FaceName::from_str(name).ok())
                    .collect()
            })
            .collect();
        Ok(Self {
            shape,
            names,
            shift,
        })
    }

    /// The box of the face and of each piece of it after splits; empty
    /// when no face has the name.
    fn face_boxes<K: Kernel<Shape = S>>(
        &self,
        kernel: &K,
        face: &FaceName,
    ) -> Result<Vec<BoundingBox>, String> {
        let pieces: Vec<usize> = self
            .names
            .iter()
            .enumerate()
            .filter(|(_, names)| names.iter().any(|name| name.matches(face)))
            .map(|(i, _)| i)
            .collect();
        if pieces.is_empty() {
            return Ok(Vec::new());
        }
        let boxes = kernel
            .face_bounding_boxes(&self.shape, &pieces)
            .map_err(|e| format!("the size of a picked face: {e}"))?;
        Ok(boxes
            .into_iter()
            .flatten()
            .map(|b| BoundingBox {
                min: std::array::from_fn(|i| b.min[i] + self.shift[i]),
                max: std::array::from_fn(|i| b.max[i] + self.shift[i]),
            })
            .collect())
    }
}

/// The body a pick is on, in its component's coordinates.
fn body_of<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    component: ComponentUid,
    body: BodyUid,
    reference: &GeomRef,
) -> Result<K::Shape, String> {
    ctx.body_in(component, body)
        .map_err(|e| gone(reference, &e))
}

/// A curve or point of a sketch in its component's coordinates.
fn sketched<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    component: ComponentUid,
    reference: &GeomRef,
    sketch: FeatureUid,
    entity: Ref,
) -> Result<Curve3, String> {
    in_component(ctx, component, reference, sketch)?;
    sketch_entity_geometry(ctx, SketchEntityRef { sketch, entity })?
        .ok_or_else(|| gone(reference, "its sketch does not have it"))
}

/// That a sketch or construction feature is in the component of the
/// source: its geometry is in that component's coordinates.
fn in_component<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    component: ComponentUid,
    reference: &GeomRef,
    uid: FeatureUid,
) -> Result<(), String> {
    match ctx.env.feature(uid) {
        Some(feature) if feature.component != component => Err(reference
            .error(|what| format!("{what} is not in the component of the source: pick it again"))),
        _ => Ok(()),
    }
}

/// The tight box of a curve (or a point) already in the box's frame.
fn curve_box<K: Kernel>(kernel: &K, curve: &Curve3) -> Result<BoundingBox, String> {
    let failed = |e: crate::kernel::KernelError| format!("the size of a picked curve: {e}");
    match curve {
        Curve3::Point(point) => Ok(point_box(*point)),
        Curve3::Line { start, end } => Ok(point_box(*start).union(&point_box(*end))),
        _ => {
            let shape = kernel
                .free_curves(std::slice::from_ref(curve))
                .map_err(failed)?;
            kernel
                .edge_bounding_boxes(&shape, &[0])
                .map_err(failed)?
                .into_iter()
                .flatten()
                .next()
                .ok_or_else(|| "a picked curve has no size".to_owned())
        }
    }
}

fn point_box(point: [f64; 3]) -> BoundingBox {
    BoundingBox {
        min: point,
        max: point,
    }
}

/// That a pick is gone: the person reads its words, agents its name and
/// why, its place painted.
fn gone(reference: &GeomRef, why: &str) -> String {
    let why = FeatureError::from_text(why);
    let error = FeatureError::new(format!(
        "{} picked as the source is gone: pick it again",
        reference.words()
    ))
    .with_detail(format!(
        "{reference} picked as the source is gone: {}",
        why.agent_text()
    ));
    match reference.place() {
        Some(place) => error.at(place),
        None => error,
    }
    .text()
}
