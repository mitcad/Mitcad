// SPDX-License-Identifier: MIT
//! A sketch's curve or point measured by the `measure` query
//! (mitcad#6968): the pick `{"sketch", "curve" | "point"}` as a shape of
//! its own that holds that curve or point alone, the exact one of the
//! sketch as it last solved, in the sketch's component's coordinates. A
//! curve is a named edge there, so that it is measured by a name as any
//! edge of a body (its length, its line or circle, and what lies between
//! it and another pick); a point is a vertex, as a construction point.
//! Construction geometry too, of a planar or a 3D sketch.

use super::ApiError;
use super::measure_axes::{self, Element};
use mitcad_model::datum::{Datum, DatumPoint};
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::sketch::Ref;
use mitcad_model::topo::{EdgeName, FaceName, TopoName};
use mitcad_model::{Curve3, Document};

/// A sketch pick to measure, in its sketch's component's coordinates.
pub(super) struct SketchPick<S> {
    pub(super) shape: S,
    /// The curve's name in `shape`; none for a point, the whole shape.
    pub(super) name: Option<TopoName>,
    pub(super) element: Option<Element>,
}

/// The curve or point `entity` of `sketch`. Why not: there is no such
/// sketch, it is not solved at the timeline marker, or it has no such
/// curve or point.
pub(super) fn sketch_pick<K: Kernel>(
    doc: &Document<K>,
    sketch: FeatureUid,
    entity: Ref,
) -> Result<SketchPick<K::Shape>, ApiError> {
    let entry = doc
        .feature(sketch)
        .ok_or_else(|| ApiError(format!("feature {sketch} does not exist")))?;
    let curve = match &entry.def {
        FeatureDef::SpatialSketch(_) => doc
            .spatial_sketch(sketch)
            .and_then(|output| output.entity_curve(entity)),
        _ => doc.sketch_entity_curve(sketch, entity),
    }
    .ok_or_else(|| ApiError(format!("{} has no solved {entity}", entry.name)))?;
    let kernel = doc.kernel();
    let failed = |e: mitcad_model::KernelError| ApiError(format!("{}: {e}", entry.name));
    if let Curve3::Point(point) = curve {
        let shape = kernel
            .datum_shape(&Datum::Point(DatumPoint { point }), 1.0)
            .map_err(failed)?;
        return Ok(SketchPick {
            shape,
            name: None,
            element: Some(Element::Point(point)),
        });
    }
    let own = FaceName::new(sketch, "sketch_curve", None);
    let free = kernel
        .free_curves(std::slice::from_ref(&curve))
        .map_err(failed)?;
    let shape = kernel
        .with_free_curve_names(&free, &[Some(own.clone())])
        .map_err(failed)?;
    let name = TopoName::Edge(EdgeName::new(own.clone(), own));
    let element = measure_axes::element_of(kernel, &shape, &name);
    Ok(SketchPick {
        shape,
        name: Some(name),
        element,
    })
}
