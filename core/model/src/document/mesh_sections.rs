// SPDX-License-Identifier: MIT
//! Sections of a mesh body into sketches (mitcad#1871; reference/import-export.md,
//! "Mesh tools for reverse engineering"): where a sketch's plane cuts the
//! mesh's triangles, fitted to lines, arcs and circles within a tolerance
//! (`crate::mesh_tools::section`), put into the sketch as its own curves
//! (not linked to the mesh: they stay when the mesh changes, as an
//! inserted drawing's do). A series adds sketches on planes parallel to
//! the first, `spacing` apart along its normal, each with its section; one
//! undo step for all.
//!
//! The first sketch is one given, or one made on a plane (an origin or
//! construction plane, a planar face). The further sketches lie on the
//! XY plane of the first's component, in a frame of their own moved from
//! the first's along its normal (fixed: they do not follow its plane).
//!
//! Whole Mesh (mitcad#5968, [`SectionTarget::WholeMesh`]): the picked plane
//! gives only the direction. The mesh's extent along its normal is split
//! into `count` equal steps and a section goes through the middle of each,
//! every one a new sketch in a frame of its own moved along the normal; the
//! plane need not cut the mesh, and no sketch is made on it.

use super::{Document, ModelError, invalid};
use crate::exchange::MeshTolerance;
use crate::features::{FeatureDef, FrameDef, GeomRef, SketchDef, SketchPlane, ValueInput};
use crate::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::mesh_tools::TriangleMesh;
use crate::mesh_tools::section::{SectionCurve, SectionCurves, fit_curves, plane_section};
use crate::profile::SketchFrame;
use crate::sketch::edit::SketchEdit;
use crate::sketch::{Entity, EntityKind};

/// The most sketches a series makes.
pub const MAX_SECTIONS: usize = 200;

/// Where the first section goes.
#[derive(Debug, Clone)]
pub enum SectionTarget {
    /// Into this sketch.
    Sketch(FeatureUid),
    /// Into a new sketch on this plane, in the active component.
    Plane(SketchPlane),
    /// Whole Mesh (mitcad#5968): `count` new sketches in the active
    /// component spread over the mesh's extent along this plane's normal,
    /// each in the middle of an equal step (the ends half a step inside the
    /// mesh's lowest and highest points); `spacing` is not used.
    WholeMesh(SketchPlane),
}

/// What [`Document::mesh_sections`] does.
#[derive(Debug, Clone)]
pub struct MeshSectionRequest {
    pub target: SectionTarget,
    pub body: BodyUid,
    /// How far a fitted curve may lie from the section's points (mm).
    pub tolerance: f64,
    /// Sections in all, the first included.
    pub count: usize,
    /// Between neighbouring sections, along the first sketch's normal (mm).
    pub spacing: f64,
}

/// What [`Document::mesh_sections`] made.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MeshSections {
    /// The sketches the sections went into, the first first.
    pub sketches: Vec<FeatureUid>,
    pub lines: usize,
    pub arcs: usize,
    pub circles: usize,
    /// Planes of the series that do not cut the mesh (no sketch made).
    pub missed: usize,
}

const AS_STORED: MeshTolerance = MeshTolerance {
    deviation: 0.01,
    angle: 0.1,
    face_triangles: 0,
    max_edge: 0.0,
};

impl<K: Kernel> Document<K> {
    /// Sections of a mesh body into sketches (see the module docs).
    pub fn mesh_sections(
        &mut self,
        request: &MeshSectionRequest,
    ) -> Result<MeshSections, ModelError> {
        let MeshSectionRequest {
            target,
            body,
            tolerance,
            count,
            spacing,
        } = request.clone();
        if !(tolerance.is_finite() && tolerance > 0.0 && tolerance <= 10.0) {
            return Err(invalid(format!(
                "the tolerance must be more than 0 and at most 10 mm, got {tolerance} mm"
            )));
        }
        if !(1..=MAX_SECTIONS).contains(&count) {
            return Err(invalid(format!(
                "the number of sections must be from 1 to {MAX_SECTIONS}, got {count}"
            )));
        }
        let whole_mesh = matches!(target, SectionTarget::WholeMesh(_));
        if !whole_mesh && count > 1 && !(spacing.is_finite() && spacing != 0.0) {
            return Err(invalid(
                "sections in a series need a spacing other than 0".to_owned(),
            ));
        }
        let depth = self.undo_depth();
        let result = match target {
            SectionTarget::WholeMesh(plane) => self.sections_across(&plane, body, tolerance, count),
            target => self.sections_into(target, body, tolerance, count, spacing),
        };
        match result {
            Ok(made) => {
                let label = if made.sketches.len() > 1 {
                    "Mesh Sections"
                } else {
                    "Mesh Section"
                };
                self.merge_undo(depth, label);
                Ok(made)
            }
            Err(e) => {
                while self.undo_depth() > depth {
                    if self.undo().is_none() {
                        break;
                    }
                }
                Err(e)
            }
        }
    }

    fn sections_into(
        &mut self,
        target: SectionTarget,
        body: BodyUid,
        tolerance: f64,
        count: usize,
        spacing: f64,
    ) -> Result<MeshSections, ModelError> {
        let sketch = match target {
            SectionTarget::Sketch(sketch) => sketch,
            SectionTarget::Plane(plane) => {
                let def = FeatureDef::Sketch(SketchDef::<ValueInput>::new(plane));
                self.add_feature(&def, None)?.uid
            }
            SectionTarget::WholeMesh(plane) => {
                return self.sections_across(&plane, body, tolerance, count);
            }
        };
        let fail = |e: String| invalid(format!("mesh section: {e}"));
        let found = self.projection_target(sketch, None, None, &fail)?;
        let component = self.state.features[found.position].component;
        let frame = found.frame;
        let shape = self
            .bodies_before(found.position)
            .remove(&body)
            .ok_or_else(|| {
                invalid(crate::notice::said(
                    "the mesh body is not there before the sketch",
                    format!("mesh section: body {body} is not before sketch {sketch}"),
                ))
            })?;
        if self.body_component(body).is_some_and(|c| c != component) {
            return Err(invalid(crate::notice::said(
                "the mesh body is in another component than the sketch",
                format!("mesh section: body {body} is not in the sketch's component"),
            )));
        }
        let mesh = self.section_mesh(body, &shape)?;
        let mut made = MeshSections::default();
        for k in 0..count {
            let offset = spacing * k as f64;
            let curves = fit_curves(&plane_section(&mesh, &frame, offset), tolerance);
            if curves.count() == 0 {
                if k == 0 {
                    return Err(invalid(
                        "the sketch's plane does not cut the mesh".to_owned(),
                    ));
                }
                made.missed += 1;
                continue;
            }
            let into = if k == 0 {
                sketch
            } else {
                self.moved_sketch(&frame, offset, component)?
            };
            self.put_section(into, &curves, &mut made)?;
        }
        Ok(made)
    }

    /// Whole Mesh (mitcad#5968, [`SectionTarget::WholeMesh`]): `count`
    /// sections spread over the mesh's extent along the plane's normal,
    /// each into a new sketch of the active component.
    fn sections_across(
        &mut self,
        plane: &SketchPlane,
        body: BodyUid,
        tolerance: f64,
        count: usize,
    ) -> Result<MeshSections, ModelError> {
        let component = self.active_component();
        let frame = self.section_plane_frame(plane, component)?;
        let shape = self.body_shape(body).cloned().ok_or_else(|| {
            invalid(crate::notice::said(
                "the mesh body is not there at the timeline marker",
                format!("mesh section: body {body} is not at the marker"),
            ))
        })?;
        if self.body_component(body).is_some_and(|c| c != component) {
            return Err(invalid(crate::notice::said(
                "the mesh body is in another component than the one being edited",
                format!("mesh section: body {body} is not in the active component"),
            )));
        }
        let mesh = self.section_mesh(body, &shape)?;
        let Some((low, high)) = extent_along(&mesh, &frame) else {
            return Err(invalid("the mesh body has no triangles to cut".to_owned()));
        };
        if high - low <= 1e-9 {
            return Err(invalid(
                "the mesh is flat across the plane's normal, so there is no height to spread \
                 the sections over; pick a plane across the mesh"
                    .to_owned(),
            ));
        }
        let mut made = MeshSections::default();
        for offset in whole_mesh_offsets(low, high, count) {
            let curves = fit_curves(&plane_section(&mesh, &frame, offset), tolerance);
            if curves.count() == 0 {
                made.missed += 1;
                continue;
            }
            let into = self.moved_sketch(&frame, offset, component)?;
            self.put_section(into, &curves, &mut made)?;
        }
        if made.sketches.is_empty() {
            return Err(invalid("none of the sections cuts the mesh".to_owned()));
        }
        Ok(made)
    }

    /// The frame a new sketch on `plane` gets, read without making the
    /// sketch: an origin plane's, a construction plane's or a planar face's
    /// (found among the component's bodies when the plane names none).
    fn section_plane_frame(
        &self,
        plane: &SketchPlane,
        component: ComponentUid,
    ) -> Result<SketchFrame, ModelError> {
        if let Some(frame) = plane.origin_frame() {
            return Ok(frame);
        }
        let fail = |e: String| {
            invalid(crate::notice::said(
                "the plane is not found at the timeline marker",
                format!("mesh section: the plane: {e}"),
            ))
        };
        match plane {
            SketchPlane::Construction(uid) => Ok(self
                .resolve_plane(&GeomRef::Datum(*uid))
                .map_err(fail)?
                .frame()),
            SketchPlane::Face { face, body, placed } => {
                let shapes: Vec<(BodyUid, K::Shape)> = self
                    .result
                    .bodies
                    .iter()
                    .filter(|(uid, _)| match body {
                        Some(body) => *uid == body,
                        None => self.body_component(**uid).is_none_or(|c| c == component),
                    })
                    .map(|(uid, shape)| (*uid, shape.value.clone()))
                    .collect();
                let found = crate::features::sketch::sketch_face(&self.kernel, face, shapes)
                    .map_err(fail)?;
                let datum = self
                    .resolve_plane(&GeomRef::Face {
                        body: found.body,
                        face: found.found.unwrap_or_else(|| (**face).clone()),
                    })
                    .map_err(fail)?;
                Ok(match placed {
                    Some(placed) => datum.carry(placed),
                    None => datum.frame(),
                })
            }
            _ => Err(invalid(
                "Mesh Section needs a plane or a planar face".to_owned(),
            )),
        }
    }

    /// A mesh body's triangles with their corners joined; refused for a
    /// body of another kind.
    fn section_mesh(&self, body: BodyUid, shape: &K::Shape) -> Result<TriangleMesh, ModelError> {
        if !crate::features::surface_bodies::is_mesh(&self.kernel, shape) {
            return Err(invalid(crate::notice::said(
                "Mesh Section cuts mesh bodies (triangles from an STL, OBJ or 3MF file); the body \
                 picked is not one (a sketch's Intersect cuts solids and surfaces)",
                format!("mesh section: body {body} is not a mesh body"),
            )));
        }
        let mesh = self
            .kernel
            .triangle_mesh(shape, &AS_STORED)
            .map_err(|e| invalid(format!("mesh section: the mesh's triangles: {e}")))?;
        Ok(crate::mesh_tools::joined(&mesh))
    }

    /// A new sketch in `component`, in `frame` moved `offset` along its
    /// normal (fixed: it does not follow the plane `frame` came from).
    fn moved_sketch(
        &mut self,
        frame: &SketchFrame,
        offset: f64,
        component: ComponentUid,
    ) -> Result<FeatureUid, ModelError> {
        let normal = frame.normal();
        let mut def = SketchDef::<ValueInput>::new(SketchPlane::Xy);
        def.frame = Some(Box::new(FrameDef {
            origin: std::array::from_fn(|i| frame.origin[i] + offset * normal[i]),
            x_axis: frame.x_axis,
            y_axis: frame.y_axis,
        }));
        Ok(self
            .add_feature_to(&FeatureDef::Sketch(def), None, Some(component))?
            .uid)
    }

    /// A section's curves put into sketch `into`, counted in `made`.
    fn put_section(
        &mut self,
        into: FeatureUid,
        curves: &SectionCurves,
        made: &mut MeshSections,
    ) -> Result<(), ModelError> {
        let (counted, _) = self.edit_sketch(into, "Mesh Section into {sketch}", |edit| {
            Ok(insert_curves(edit, curves))
        })?;
        made.lines += counted[0];
        made.arcs += counted[1];
        made.circles += counted[2];
        made.sketches.push(into);
        Ok(())
    }
}

/// The lowest and highest distance of the mesh's triangles' corners from
/// the frame's plane along its normal; None for a mesh without triangles.
fn extent_along(mesh: &TriangleMesh, frame: &SketchFrame) -> Option<(f64, f64)> {
    let normal = frame.normal();
    let mut extent: Option<(f64, f64)> = None;
    for corner in mesh.triangles.iter().flatten() {
        let Some(p) = mesh.vertices.get(*corner as usize) else {
            continue;
        };
        let d: f64 = (0..3).map(|i| (p[i] - frame.origin[i]) * normal[i]).sum();
        extent = Some(match extent {
            Some((low, high)) => (low.min(d), high.max(d)),
            None => (d, d),
        });
    }
    extent
}

/// Whole Mesh's offsets along the normal (mitcad#5968): the extent from
/// `low` to `high` in `count` equal steps, a section in the middle of
/// each, so the ends lie half a step inside the lowest and highest points
/// (a plane through an extreme would only touch a corner or a flat face).
fn whole_mesh_offsets(low: f64, high: f64, count: usize) -> impl Iterator<Item = f64> {
    let step = (high - low) / count as f64;
    (0..count).map(move |k| low + (k as f64 + 0.5) * step)
}

/// The section's curves put into the sketch, neighbouring curves sharing
/// their end points; the lines, arcs and circles added.
fn insert_curves(edit: &mut SketchEdit<'_>, curves: &SectionCurves) -> [usize; 3] {
    let mut counted = [0; 3];
    for chain in &curves.chains {
        // The chain's points by their place (ends are copies of the same
        // section point, so they are equal).
        let mut points: Vec<([f64; 2], EntityUid)> = Vec::new();
        let mut point = |edit: &mut SketchEdit<'_>, p: [f64; 2]| -> EntityUid {
            if let Some((_, id)) = points
                .iter()
                .find(|(q, _)| (q[0] - p[0]).hypot(q[1] - p[1]) <= 1e-9)
            {
                return *id;
            }
            let id = edit.add_point(p);
            points.push((p, id));
            id
        };
        for curve in chain {
            let kind = match *curve {
                SectionCurve::Line { start, end } => {
                    counted[0] += 1;
                    EntityKind::Line {
                        start: point(edit, start),
                        end: point(edit, end),
                        centerline: false,
                    }
                }
                SectionCurve::Arc { center, start, end } => {
                    counted[1] += 1;
                    let center = edit.add_point(center);
                    EntityKind::Arc {
                        center,
                        start: point(edit, start),
                        end: point(edit, end),
                    }
                }
                SectionCurve::Circle { center, radius } => {
                    counted[2] += 1;
                    EntityKind::Circle {
                        center: edit.add_point(center),
                        radius,
                        start: 0.0,
                    }
                }
            };
            let id = edit.id();
            edit.push(Entity::new(id, kind));
        }
    }
    counted
}
