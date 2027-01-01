// SPDX-License-Identifier: MIT
//! The `accessibility_analysis` query (mitcad#2638): the faces of bodies by
//! whether a tool reaches them from a direction or a plane, the rest of the
//! design in the way, worked out in Rust (`mitcad_model::accessibility`) on
//! the bodies' triangle meshes (`Kernel::triangle_mesh_faces` for the
//! analysed bodies, Print Analysis' kept meshes for the obstacles). See
//! `reference/construction-measure.md`, "Accessibility analysis".
//!
//! As Draft Analysis' query (`print.rs`): the bodies are where Print
//! Analysis places them, a body, reference or obstacle that is gone answers
//! `{"error": ...}`, settings out of range and unknown fields are refused,
//! the results are kept by the body's shape, placement, the mesh tolerance,
//! the approach, the tool radius and the obstacles (each one's shape and
//! placement), and a cancelled model job stops it.

use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::print::{PrintBody, PrintLocal, named, print_tolerance, result_key};
use mitcad_model::accessibility::{self, AccessClass, FaceReach, Obstacles};
use mitcad_model::exchange::TriangleMesh;
use mitcad_model::features::OccurrencePath;
use mitcad_model::features::geom_ref::GeomRef;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::{FaceInfo, Kernel};
use mitcad_model::print_analysis;
use mitcad_model::{
    AccessMethod, AccessibilityAnalysis, Document, MeasurePick, ModelError, approach_json,
    check_tool_radius,
};

fn yes() -> bool {
    true
}

/// The cache's tag of a body's result.
const TAG: &str = "accessibility-analysis-v1";

/// The classes in the answers' words, in the order the areas are given.
const CLASSES: [AccessClass; 3] = [
    AccessClass::Accessible,
    AccessClass::Partial,
    AccessClass::Inaccessible,
];

/// `accessibility_analysis`: the fields of an accessibility analysis'
/// definition, and the mesh's deviation and whether the triangles are
/// wanted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AccessibilityQuery {
    /// Empty for all bodies at the marker.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    #[serde(default)]
    method: AccessMethod,
    /// The direction method's direction (a plane's normal or a line's
    /// direction); the design's +Z when left out or null.
    #[serde(default)]
    direction: Option<GeomRef>,
    /// The plane method's plane.
    #[serde(default)]
    plane: Option<GeomRef>,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    #[serde(default)]
    flip: bool,
    /// mm, 0 or more.
    #[serde(default)]
    tool_radius: f64,
    /// Left out or null: every shown body.
    #[serde(default)]
    obstacles: Option<Vec<MeasurePick>>,
    #[serde(default)]
    deviation: Option<f64>,
    /// Each class' triangles per body; false answers the numbers only.
    #[serde(default = "yes")]
    triangles: bool,
}

/// The document's method of Accessibility Analysis, as an extension trait
/// (mitcad#777).
pub(super) trait AccessibilityOps<K: Kernel> {
    /// `accessibility_analysis`: where the tool comes from, per body and in
    /// total the area of each class and its share, per body each face's
    /// class and each class' triangles in design coordinates.
    fn accessibility_analysis_json(&self, query: &AccessibilityQuery) -> Result<Value, ApiError>;
}

/// The areas of the classes and their shares, `<class>_area` and
/// `<class>_share`, with `area`, `reached_area` and `reached_share`.
fn areas(value: &mut Value, area: f64, classes: [f64; 3], reached: f64) {
    let share = |part: f64| if area > 0.0 { part / area } else { 0.0 };
    value["area"] = json!(area);
    for (class, part) in CLASSES.iter().zip(classes) {
        value[format!("{}_area", class.word())] = json!(part);
        value[format!("{}_share", class.word())] = json!(share(part));
    }
    value["reached_area"] = json!(reached);
    value["reached_share"] = json!(share(reached));
}

/// One body's answer: its faces (each by its name, with its class, area,
/// share reached and box), the classes' areas and the triangles of each
/// class (each face's triangles in its face's class).
fn body_value(mesh: &TriangleMesh, faces: &[FaceReach], infos: &[FaceInfo]) -> Value {
    let mut sums = [0.0; 3];
    let mut reached = 0.0;
    let mut area = 0.0;
    let mut triangles: [Vec<[f64; 9]>; 3] = Default::default();
    let mut listed = Vec::with_capacity(faces.len());
    for face in faces {
        let class = face.class();
        let slot = CLASSES.iter().position(|c| *c == class).unwrap_or(0);
        sums[slot] += face.area;
        area += face.area;
        reached += face.reached_area;
        triangles[slot].extend(
            face.triangles
                .iter()
                .map(|t| print_analysis::flat(mesh, *t)),
        );
        listed.push(json!({
            "face": infos.get(face.face).and_then(|f| f.names.first()),
            "index": face.face,
            "class": class.word(),
            "area": face.area,
            "reached_share": face.reached_share(),
            "min": face.min,
            "max": face.max,
        }));
    }
    let [accessible, partial, inaccessible] = triangles;
    let mut value = json!({
        "faces": listed,
        "triangles": {
            "accessible": accessible,
            "partial": partial,
            "inaccessible": inaccessible,
        },
    });
    areas(&mut value, area, sums, reached);
    value
}

impl<K: Kernel> AccessibilityOps<K> for Document<K> {
    fn accessibility_analysis_json(&self, query: &AccessibilityQuery) -> Result<Value, ApiError> {
        check_tool_radius(query.tool_radius).map_err(ApiError)?;
        let tolerance = print_tolerance(query.deviation)?;
        let bodies = match self.print_bodies(&query.bodies) {
            Ok(bodies) => bodies,
            Err(error) => return Ok(json!({"error": error})),
        };
        let def = AccessibilityAnalysis {
            bodies: bodies.iter().map(|b| b.uid).collect(),
            method: query.method,
            direction: query.direction.clone(),
            plane: query.plane.clone(),
            occurrence: query.occurrence.clone(),
            flip: query.flip,
            tool_radius: query.tool_radius,
            obstacles: query.obstacles.clone(),
        };
        def.check().map_err(ApiError)?;
        let approach = match self.accessibility_approach(&def) {
            Ok(approach) => approach,
            Err(error) => return Ok(json!({"error": error})),
        };
        let placed = match self.accessibility_obstacles(&def) {
            Ok(placed) => placed,
            Err(error) => return Ok(json!({"error": error})),
        };
        // The obstacles' meshes where they are placed, and what they are
        // for the cache: each body's shape version and placement.
        let mut meshes = Vec::with_capacity(placed.len());
        let mut kept = Vec::with_capacity(placed.len());
        for (uid, placement) in &placed {
            self.print_stop()?;
            let Some(shape) = self.body_shape(*uid) else {
                continue; // left out by accessibility_obstacles
            };
            let body = PrintBody {
                uid: *uid,
                name: self.body_name(*uid),
                shape,
                version: self.body_version(*uid).unwrap_or_default(),
                placement: *placement,
            };
            let mesh = match self.print_mesh(&body, &tolerance) {
                Ok(mesh) => mesh,
                Err(error) => return Ok(json!({"error": error})),
            };
            meshes.push(print_analysis::placed(&mesh.mesh, placement));
            kept.push(json!([uid, body.version.to_string(), placement]));
        }
        let obstacles = Obstacles::new(&meshes);
        // What a ball may cut into a triangle: the meshes' accuracy (the
        // faces and the obstacles each up to the deviation off).
        let cut = 3.0 * tolerance.deviation + 1e-6;
        let settings = json!({
            "approach": approach_json(approach),
            "tool_radius": query.tool_radius,
            "obstacles": kept,
        });
        let monitor = self.monitor().cloned();
        let cancelled = move || monitor.as_ref().is_some_and(|m| m.is_cancelled());
        let mut results = Vec::with_capacity(bodies.len());
        let (mut area, mut sums, mut reached) = (0.0, [0.0; 3], 0.0);
        for body in &bodies {
            self.print_stop()?;
            let key = result_key(TAG, body, &tolerance, &settings);
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    let faced = match self.kernel().triangle_mesh_faces(body.shape, &tolerance) {
                        Ok(faced) => faced,
                        Err(error) => {
                            return Ok(json!({"error": format!("{}: {error}", body.name)}));
                        }
                    };
                    self.print_stop()?;
                    let mesh = print_analysis::placed(&faced.mesh, &body.placement);
                    let found = accessibility::reach(
                        &mesh,
                        &obstacles,
                        approach,
                        query.tool_radius,
                        cut,
                        &cancelled,
                    )
                    .map_err(|_| ApiError::from(ModelError::Cancelled))?;
                    let faces = accessibility::faces(&mesh, &faced.faces, &found);
                    // The faces' names, by the kernel's order; none known
                    // without them (a mesh body's).
                    let infos = self.kernel().faces(body.shape).unwrap_or_default();
                    let value = Arc::new(body_value(&mesh, &faces, &infos));
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            area += value["area"].as_f64().unwrap_or_default();
            reached += value["reached_area"].as_f64().unwrap_or_default();
            for (class, sum) in CLASSES.iter().zip(sums.iter_mut()) {
                *sum += value[format!("{}_area", class.word())]
                    .as_f64()
                    .unwrap_or_default();
            }
            let mut value = named(&value, body);
            if !query.triangles
                && let Some(fields) = value.as_object_mut()
            {
                fields.remove("triangles");
            }
            results.push(value);
        }
        let mut answer = approach_json(approach);
        answer["method"] = json!(def.method);
        answer["tool_radius"] = json!(query.tool_radius);
        answer["obstacles"] = json!(placed.len());
        answer["bodies"] = json!(results);
        areas(&mut answer, area, sums, reached);
        Ok(answer)
    }
}
