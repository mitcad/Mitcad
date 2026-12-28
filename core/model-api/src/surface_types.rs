// SPDX-License-Identifier: MIT
//! The `surface_type_analysis` query (mitcad#5960): the faces of bodies, or
//! faces picked, by the type of their surface (planar, cylindrical,
//! conical, spherical, toroidal, spline, other), with each class' face
//! count, area and share per body and in total, and the triangles of each
//! class for the view. The kernel tells each face's type
//! (`Kernel::face_surface_types`), a spline face on an analytic surface
//! within 1e-7 mm in that surface's class; the classes are
//! `mitcad_model::SurfaceClass`. See `reference/construction-measure.md`,
//! "Surface type analysis".
//!
//! As Minimum Radius' query (`print.rs`): the bodies are where Print
//! Analysis places them, a body or face that is gone answers
//! `{"error": ...}`, the results are kept by the body's shape, placement,
//! the mesh tolerance and the faces named, and a cancelled model job stops
//! it between bodies.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::print::{PrintBody, PrintLocal, named, print_tolerance, result_key};
use mitcad_model::exchange::MeshTolerance;
use mitcad_model::features::geom_ref::GeomRef;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::print_analysis;
use mitcad_model::topo::FaceName;
use mitcad_model::{Document, SurfaceClass, SurfaceTypeAnalysis};

/// How many classes there are.
const CLASSES: usize = SurfaceClass::ALL.len();

fn yes() -> bool {
    true
}

/// `surface_type_analysis`: the fields of a surface type analysis'
/// definition, and the mesh's deviation and whether the triangles are
/// wanted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SurfaceTypeQuery {
    /// With no `faces` either: every body at the marker.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// Face references of bodies not in `bodies`, analysed on their own.
    #[serde(default)]
    faces: Vec<GeomRef>,
    #[serde(default)]
    deviation: Option<f64>,
    /// Each class' triangles per body; false answers the numbers only.
    #[serde(default = "yes")]
    triangles: bool,
}

/// The document's method of Surface Type Analysis, as an extension trait
/// (mitcad#777).
pub(super) trait SurfaceTypeOps<K: Kernel> {
    /// `surface_type_analysis`: per body and in total each class' faces,
    /// spline faces on its surface, area and share, and per body each
    /// class' triangles in design coordinates.
    fn surface_type_analysis_json(&self, query: &SurfaceTypeQuery) -> Result<Value, ApiError>;
}

/// Each class' face count, spline faces counted in it (on its analytic
/// surface) and area (mm²).
#[derive(Default)]
struct Sums {
    faces: [u64; CLASSES],
    spline: [u64; CLASSES],
    area: [f64; CLASSES],
}

impl Sums {
    /// Adds a body's answer's classes.
    fn add(&mut self, value: &Value) {
        let Some(classes) = value["classes"].as_array() else {
            return;
        };
        for (c, class) in classes.iter().enumerate().take(CLASSES) {
            self.faces[c] += class["faces"].as_u64().unwrap_or_default();
            self.spline[c] += class["spline_faces"].as_u64().unwrap_or_default();
            self.area[c] += class["area"].as_f64().unwrap_or_default();
        }
    }

    /// `faces`, `area` and `classes` (each class' `class`, `faces`,
    /// `spline_faces`, `area`, `share`) on `value`.
    fn write(&self, value: &mut Value) {
        let area: f64 = self.area.iter().sum();
        value["faces"] = json!(self.faces.iter().sum::<u64>());
        value["area"] = json!(area);
        let classes: Vec<Value> = SurfaceClass::ALL
            .iter()
            .enumerate()
            .map(|(c, class)| {
                json!({
                    "class": class.name(),
                    "faces": self.faces[c],
                    "spline_faces": self.spline[c],
                    "area": self.area[c],
                    "share": if area > 0.0 { self.area[c] / area } else { 0.0 },
                })
            })
            .collect();
        value["classes"] = json!(classes);
    }
}

/// One body's faces classed: the faces named (every face when none is),
/// each class' numbers with the faces' exact areas, and each class'
/// triangles (design coordinates) of the body's mesh with its faces.
fn classes_of<K: Kernel>(
    doc: &Document<K>,
    body: &PrintBody<'_, K::Shape>,
    faces: &[FaceName],
    tolerance: &MeshTolerance,
) -> Result<Value, String> {
    let kernel = doc.kernel();
    let failed = |e: mitcad_model::KernelError| format!("{}: {e}", body.name);
    let types = kernel.face_surface_types(body.shape).map_err(failed)?;
    let infos = kernel.faces(body.shape).map_err(failed)?;
    let mut sums = Sums::default();
    // Each face's class by its index; None for a face not analysed.
    let mut class_of: Vec<Option<usize>> = Vec::with_capacity(types.len());
    for (i, face) in types.iter().enumerate() {
        let info = infos.get(i);
        let analysed = faces.is_empty()
            || info.is_some_and(|info| {
                info.names
                    .iter()
                    .filter_map(|name| name.parse::<FaceName>().ok())
                    .any(|name| faces.iter().any(|named| name.matches(named)))
            });
        if !analysed {
            class_of.push(None);
            continue;
        }
        let (class, on_analytic) = SurfaceClass::of(face);
        let c = class as usize;
        sums.faces[c] += 1;
        sums.spline[c] += u64::from(on_analytic);
        sums.area[c] += info.map_or(0.0, |info| info.area);
        class_of.push(Some(c));
    }
    let mut triangles: [Vec<[f64; 9]>; CLASSES] = Default::default();
    if class_of.iter().any(Option::is_some) {
        let mesh = kernel
            .triangle_mesh_faces(body.shape, tolerance)
            .map_err(failed)?;
        let placed = print_analysis::placed(&mesh.mesh, &body.placement);
        for (t, face) in mesh.faces.iter().enumerate() {
            let class = usize::try_from(*face)
                .ok()
                .and_then(|f| class_of.get(f).copied().flatten());
            if let Some(c) = class {
                triangles[c].push(print_analysis::flat(&placed, t));
            }
        }
    }
    let mut by_class = serde_json::Map::new();
    for (class, found) in SurfaceClass::ALL.iter().zip(triangles) {
        by_class.insert(class.name().to_owned(), json!(found));
    }
    let mut value = json!({"triangles": by_class});
    sums.write(&mut value);
    Ok(value)
}

impl<K: Kernel> SurfaceTypeOps<K> for Document<K> {
    fn surface_type_analysis_json(&self, query: &SurfaceTypeQuery) -> Result<Value, ApiError> {
        if let Some(face) = query
            .faces
            .iter()
            .find(|face| !matches!(face, GeomRef::Face { .. }))
        {
            return Err(ApiError(
                face.error(|what| format!("{what} is not a face of a body")),
            ));
        }
        let tolerance = print_tolerance(query.deviation)?;
        let bodies = if query.bodies.is_empty() && query.faces.is_empty() {
            self.physical_bodies().iter().map(|b| b.uid).collect()
        } else {
            query.bodies.clone()
        };
        let def = SurfaceTypeAnalysis {
            bodies,
            faces: query.faces.clone(),
        };
        let targets = match self.surface_type_targets(&def) {
            Ok(targets) => targets,
            Err(error) => return Ok(json!({"error": error})),
        };
        let uids: Vec<BodyUid> = targets.iter().map(|t| t.body).collect();
        let printed = if uids.is_empty() {
            Vec::new()
        } else {
            match self.print_bodies(&uids) {
                Ok(bodies) => bodies,
                Err(error) => return Ok(json!({"error": error})),
            }
        };
        let mut results = Vec::with_capacity(printed.len());
        let mut total = Sums::default();
        for (body, target) in printed.iter().zip(&targets) {
            self.print_stop()?;
            let names: Vec<String> = target.faces.iter().map(ToString::to_string).collect();
            let settings = json!({"faces": names});
            let key = result_key("surface-type-analysis-v1", body, &tolerance, &settings);
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    let value = match classes_of(self, body, &target.faces, &tolerance) {
                        Ok(value) => Arc::new(value),
                        Err(error) => return Ok(json!({"error": error})),
                    };
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            total.add(&value);
            let mut value = named(&value, body);
            if !query.triangles
                && let Some(fields) = value.as_object_mut()
            {
                fields.remove("triangles");
            }
            results.push(value);
        }
        let mut answer = json!({"bodies": results});
        total.write(&mut answer);
        Ok(answer)
    }
}
