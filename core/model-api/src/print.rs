// SPDX-License-Identifier: MIT
//! Print Analysis queries (mitcad#620): `print_overhangs`,
//! `print_thickness`, `print_estimate` and `print_min_gap` (mitcad#1519)
//! on bodies at the timeline marker, worked out in Rust (`mitcad_model::print_analysis`) on the meshes and
//! measures the kernel already gives (`Kernel::triangle_mesh_faces`,
//! `Kernel::physical_properties`), the walls that decide something on the
//! exact faces (`Kernel::wall_measure`, mitcad#8036). See `reference/printing.md`, "Print analysis".
//!
//! A body that is gone, a bed face that cannot be found or a mesh the
//! kernel cannot make answers `{"error": ...}` (the application shows the
//! analysis red with the reason); settings out of range are refused as
//! other queries' inputs are. Run inside a model job, the overhangs and the
//! walls stop when the job is cancelled ("the computation was canceled").
//! The meshes and results are kept by the body's shape version, its
//! placement, the mesh tolerance and the settings, so asking again
//! computes nothing.

use std::borrow::Cow;
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use mitcad_model::analysis::{self, Selection};
use mitcad_model::datum::Vec3;
use mitcad_model::exchange::{FacedTriangleMesh, MeshTolerance, Refinement, TriangleMesh};
use mitcad_model::features::geom_ref::GeomRef;
use mitcad_model::ids::BodyUid;
use mitcad_model::internal::document::{
    check_draft_angle, check_draft_refinement, check_minimum_wall, check_overhang_angle,
    print_material,
};
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::print_analysis::{
    self, Bed, EstimateSettings, ExactFaces, WallError, settled_at_maximum,
};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, DraftAnalysis, ModelError};
// Minimum Radius (mitcad#2518).
use mitcad_model::internal::document::check_min_radius_limit;
use mitcad_model::{FaceName, MinRadiusAnalysis};
// Thickness Analysis (mitcad#2639).
use mitcad_model::{ThicknessAnalysis, ThicknessScale, check_thickness_limits};
// Symmetry Check (mitcad#3867).
use mitcad_model::kernel::{FaceSymmetry, SymmetryClass};
use mitcad_model::{
    DEFAULT_SYMMETRY_TOLERANCE, SymmetryAnalysis, SymmetryPlaneMode, check_symmetry_tolerance,
};

fn default_angle() -> f64 {
    print_analysis::DEFAULT_ANGLE
}

fn default_minimum() -> f64 {
    print_analysis::DEFAULT_MINIMUM
}

fn default_line_width() -> f64 {
    print_analysis::DEFAULT_LINE_WIDTH
}

fn default_walls() -> u32 {
    print_analysis::DEFAULT_WALLS
}

fn default_layer_height() -> f64 {
    print_analysis::DEFAULT_LAYER_HEIGHT
}

fn default_top_bottom_layers() -> u32 {
    print_analysis::DEFAULT_TOP_BOTTOM_LAYERS
}

fn default_infill() -> f64 {
    print_analysis::DEFAULT_INFILL
}

fn default_filament_diameter() -> f64 {
    print_analysis::DEFAULT_FILAMENT_DIAMETER
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct OverhangsQuery {
    /// Empty for all bodies at the marker.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// Towards the bed (any length); when neither this nor `bed_face` is
    /// given, the one body's print orientation if it is a direction
    /// (mitcad#2910), else the design's −Z.
    #[serde(default)]
    down: Option<Vec3>,
    /// A planar face lying on the bed: its outward normal is down.
    #[serde(default)]
    bed_face: Option<GeomRef>,
    /// Degrees from the vertical.
    #[serde(default = "default_angle")]
    angle: f64,
    /// The mesh's deviation, mm; the 3MF export's default when left out.
    #[serde(default)]
    deviation: Option<f64>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ThicknessQuery {
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// The thinnest wall a printer makes, mm.
    #[serde(default = "default_minimum")]
    minimum: f64,
    #[serde(default)]
    deviation: Option<f64>,
    /// The thin triangles' corners per body; false answers the summary
    /// only (mitcad#689: their count stays in `thin_triangles`).
    #[serde(default = "default_triangles")]
    triangles: bool,
    /// At most this many triangles per body; the rest are left out and
    /// the body says `truncated`.
    #[serde(default)]
    max_triangles: Option<usize>,
}

fn default_triangles() -> bool {
    true
}

/// The fields of a print analysis' `estimate` with the bodies; `enabled`
/// is taken and ignored, so that a definition's settings can be passed as
/// they are.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EstimateQuery {
    #[serde(default)]
    bodies: Vec<BodyUid>,
    #[serde(default)]
    #[allow(dead_code)]
    enabled: Option<bool>,
    /// A material id or name; each body's own material when left out or
    /// null, PLA for a body without one.
    #[serde(default)]
    material: Option<String>,
    #[serde(default = "default_line_width")]
    line_width: f64,
    #[serde(default = "default_walls")]
    walls: u32,
    #[serde(default = "default_layer_height")]
    layer_height: f64,
    #[serde(default = "default_top_bottom_layers")]
    top_bottom_layers: u32,
    #[serde(default = "default_infill")]
    infill: f64,
    #[serde(default = "default_filament_diameter")]
    filament_diameter: f64,
    #[serde(default)]
    price_per_kg: Option<f64>,
}

impl EstimateQuery {
    fn settings(&self) -> EstimateSettings {
        EstimateSettings {
            line_width: self.line_width,
            walls: self.walls,
            layer_height: self.layer_height,
            top_bottom_layers: self.top_bottom_layers,
            infill: self.infill,
            filament_diameter: self.filament_diameter,
            price_per_kg: self.price_per_kg,
        }
    }
}

/// `print_min_gap` (mitcad#1519): the bodies printed in place whose gaps
/// are measured, and the gap under which they fuse.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MinGapQuery {
    /// Empty (and no plate): the printed bodies at the marker, solids and
    /// mesh bodies.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// A print plate by its id or name: the printed bodies that print on
    /// it (not with `bodies`).
    #[serde(default)]
    plate: Option<String>,
    /// mm; left out, the design's `print_in_place_gap`, else 0.3 mm.
    #[serde(default)]
    gap: Option<f64>,
}

/// A body to analyse: its shape, the identity of the shape and where it
/// is printed from. The surface quality analyses (mitcad#2517,
/// `surface_quality.rs`) take their bodies so too.
pub(super) struct PrintBody<'a, S> {
    pub(super) uid: BodyUid,
    pub(super) name: String,
    pub(super) shape: &'a S,
    pub(super) version: u128,
    pub(super) placement: Transform,
}

/// The mesh tolerance: the 3MF export's default (the mesh a slicer gets),
/// with the deviation given.
pub(super) fn print_tolerance(deviation: Option<f64>) -> Result<MeshTolerance, ApiError> {
    let preset = Refinement::default().tolerance();
    match deviation {
        None => Ok(preset),
        Some(d) if d > 0.0 && d.is_finite() => Ok(MeshTolerance {
            deviation: d,
            ..preset
        }),
        Some(d) => Err(ApiError(format!(
            "the deviation must be greater than zero, got {d}"
        ))),
    }
}

/// The cache key of a body's result: what it is of, the body's shape and
/// placement, the mesh tolerance and the settings (shared with
/// `model_render`'s overlay, mitcad#1488).
pub(super) fn result_key<S>(
    tag: &str,
    body: &PrintBody<'_, S>,
    tolerance: &MeshTolerance,
    settings: &Value,
) -> u128 {
    print_analysis::result_key(
        tag,
        body.uid,
        body.version,
        &body.placement,
        tolerance,
        settings,
    )
}

/// Sets the body's uid and name (the name may change without the shape).
pub(super) fn named<S>(value: &Value, body: &PrintBody<'_, S>) -> Value {
    let mut value = value.clone();
    value["body"] = json!(body.uid);
    value["name"] = json!(body.name);
    value
}

/// The exact faces behind a body's mesh (`faced`, within `tolerance`) where
/// Print Analysis has the body, for its walls (mitcad#8036).
fn exact_faces<'a, K: Kernel>(
    kernel: &K,
    body: &PrintBody<'_, K::Shape>,
    faced: &'a FacedTriangleMesh,
    tolerance: &MeshTolerance,
) -> Result<ExactFaces<'a>, WallError> {
    Ok(ExactFaces::of(
        kernel,
        body.shape,
        faced,
        tolerance.deviation,
        &body.placement,
        false,
    )?)
}

/// The answer of a query whose walls were not measured: why, or the job's
/// cancel.
fn unmeasured(body: &str, error: WallError) -> Result<Value, ApiError> {
    match error {
        WallError::Cancelled => Err(ApiError::from(ModelError::Cancelled)),
        WallError::Unmeasured(error) => Ok(json!({"error": format!("{body}: {error}")})),
    }
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait PrintOps<K: Kernel> {
    /// `print_overhangs`: per body the area, the overhang area, its share
    /// and the overhanging triangles in design coordinates.
    fn print_overhangs_json(&self, query: &OverhangsQuery) -> Result<Value, ApiError>;

    /// `print_thickness`: per body the thinnest wall and where it is, the
    /// triangles of walls under the minimum (whole, or the thin pieces of a
    /// triangle thin in part, mitcad#767) in design coordinates and how
    /// many regions they make.
    fn print_thickness_json(&self, query: &ThicknessQuery) -> Result<Value, ApiError>;

    /// `print_estimate`: per body and in total the volume, area, shell,
    /// infill and filament, the filament's mass and length and its cost.
    fn print_estimate_json(&self, query: &EstimateQuery) -> Result<Value, ApiError>;

    /// `print_min_gap` (mitcad#1519): the pairs of the bodies, as they are
    /// placed, apart but closer than the gap, with their distance and
    /// closest points in design coordinates, the closest first.
    fn print_min_gap_json(&self, query: &MinGapQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> PrintOps<K> for Document<K> {
    fn print_overhangs_json(&self, query: &OverhangsQuery) -> Result<Value, ApiError> {
        check_overhang_angle(query.angle).map_err(ApiError)?;
        let tolerance = print_tolerance(query.deviation)?;
        if query.down.is_some() && query.bed_face.is_some() {
            return Err(ApiError(
                "give the print direction either as down or as a bed face".to_owned(),
            ));
        }
        let given = match query.down {
            Some(down) => Some(mitcad_vec3::unit(down).ok_or_else(|| {
                ApiError("the down direction must be a nonzero vector".to_owned())
            })?),
            None => None,
        };
        let bodies = match self.print_bodies(&query.bodies) {
            Ok(bodies) => bodies,
            Err(error) => return Ok(json!({"error": error})),
        };
        let (down, bed) = match &query.bed_face {
            Some(face) => match self.print_bed(face) {
                Ok((down, point)) => (down, Bed::Through(point)),
                Err(error) => return Ok(json!({"error": error})),
            },
            // Neither given: the one body's print orientation when it is a
            // direction (mitcad#2910), else the design's −Z.
            None => (
                given
                    .or_else(|| {
                        let uids: Vec<BodyUid> = bodies.iter().map(|b| b.uid).collect();
                        self.print_analysis_down(&uids)
                    })
                    .unwrap_or([0.0, 0.0, -1.0]),
                Bed::Lowest,
            ),
        };
        let bed_point = match bed {
            Bed::Lowest => Value::Null,
            Bed::Through(point) => json!(point),
        };
        let settings = json!({"down": down, "bed": bed_point, "angle": query.angle});
        // Faces within the mesh's deviation of the bed lie on it.
        let on_bed = tolerance.deviation.max(1e-6);
        let mut results = Vec::with_capacity(bodies.len());
        let (mut area, mut overhang_area) = (0.0, 0.0);
        for body in &bodies {
            self.print_stop()?;
            let key = result_key("print-overhangs-v1", body, &tolerance, &settings);
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    let mesh = match self.print_mesh(body, &tolerance) {
                        Ok(mesh) => mesh,
                        Err(error) => return Ok(json!({"error": error})),
                    };
                    self.print_stop()?;
                    let mesh = print_analysis::placed(&mesh.mesh, &body.placement);
                    let found = print_analysis::overhangs(&mesh, down, query.angle, bed, on_bed);
                    let triangles: Vec<[f64; 9]> = found
                        .triangles
                        .iter()
                        .map(|t| print_analysis::flat(&mesh, *t))
                        .collect();
                    let value = Arc::new(json!({
                        "area": found.area,
                        "overhang_area": found.overhang_area,
                        "share": found.share(),
                        "triangles": triangles,
                    }));
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            area += value["area"].as_f64().unwrap_or_default();
            overhang_area += value["overhang_area"].as_f64().unwrap_or_default();
            results.push(named(&value, body));
        }
        let share = if area > 0.0 {
            overhang_area / area
        } else {
            0.0
        };
        Ok(json!({
            "down": down,
            "angle": query.angle,
            "bodies": results,
            "overhang_area": overhang_area,
            "area": area,
            "share": share,
        }))
    }

    fn print_thickness_json(&self, query: &ThicknessQuery) -> Result<Value, ApiError> {
        check_minimum_wall(query.minimum).map_err(ApiError)?;
        let tolerance = print_tolerance(query.deviation)?;
        let bodies = match self.print_bodies(&query.bodies) {
            Ok(bodies) => bodies,
            Err(error) => return Ok(json!({"error": error})),
        };
        let settings = json!({"minimum": query.minimum});
        let monitor = self.monitor().cloned();
        let cancelled = move || monitor.as_ref().is_some_and(|m| m.is_cancelled());
        let mut results = Vec::with_capacity(bodies.len());
        let mut thinnest: Option<(f64, Value)> = None;
        let mut regions = 0;
        let mut thin_triangles = 0;
        let mut truncated = false;
        for body in &bodies {
            self.print_stop()?;
            let key = result_key(print_analysis::THICKNESS_TAG, body, &tolerance, &settings);
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    let faced = match self.print_mesh(body, &tolerance) {
                        Ok(faced) => faced,
                        Err(error) => return Ok(json!({"error": error})),
                    };
                    self.print_stop()?;
                    let mesh = print_analysis::placed(&faced.mesh, &body.placement);
                    let found =
                        exact_faces(self.kernel(), body, &faced, &tolerance).and_then(|exact| {
                            print_analysis::thickness_on(
                                &mesh,
                                query.minimum,
                                Some(&exact),
                                &cancelled,
                            )
                        });
                    let found = match found {
                        Ok(found) => found,
                        Err(error) => return unmeasured(&body.name, error),
                    };
                    // Where the walls are thin: whole triangles, or the thin
                    // pieces of those thin in part (mitcad#767).
                    let value = Arc::new(print_analysis::thickness_value(&found));
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            if let Some(wall) = value["thinnest"].as_f64()
                && thinnest.as_ref().is_none_or(|(best, _)| wall < *best)
            {
                thinnest = Some((wall, value["at"].clone()));
            }
            regions += value["regions"].as_u64().unwrap_or_default();
            // The summary, or the triangles up to the cap (mitcad#689).
            let mut result = named(&value, body);
            let count = value["triangles"].as_array().map_or(0, Vec::len);
            thin_triangles += count;
            result["thin_triangles"] = json!(count);
            if !query.triangles {
                if let Some(fields) = result.as_object_mut() {
                    fields.remove("triangles");
                }
            } else if let Some(cap) = query.max_triangles
                && count > cap
                && let Some(list) = result["triangles"].as_array_mut()
            {
                list.truncate(cap);
                result["truncated"] = json!(true);
                truncated = true;
            }
            results.push(result);
        }
        let (wall, at) = match thinnest {
            Some((wall, at)) => (json!(wall), at),
            None => (Value::Null, Value::Null),
        };
        let mut answer = json!({
            "minimum": query.minimum,
            "bodies": results,
            "thinnest": wall,
            "at": at,
            "regions": regions,
            "thin_triangles": thin_triangles,
        });
        if truncated {
            answer["truncated"] = json!(true);
        }
        Ok(answer)
    }

    fn print_estimate_json(&self, query: &EstimateQuery) -> Result<Value, ApiError> {
        let settings = query.settings();
        settings.check().map_err(ApiError)?;
        let chosen = match &query.material {
            Some(material) => Some(print_material(material).map_err(ApiError)?),
            None => None,
        };
        let bodies = match self.print_bodies(&query.bodies) {
            Ok(bodies) => bodies,
            Err(error) => return Ok(json!({"error": error})),
        };
        let mut results = Vec::with_capacity(bodies.len());
        let mut total = print_analysis::Estimate::default();
        let mut materials: Vec<Made> = Vec::new();
        for body in &bodies {
            self.print_stop()?;
            // The body's own material or its component's default
            // (mitcad#640), else PLA.
            let material = match chosen {
                Some(m) => Made::of_library(m),
                None => match self.body_material(body.uid, None) {
                    (_, mitcad_model::MaterialSource::Default) => Made::of_library(
                        analysis::material(print_analysis::DEFAULT_MATERIAL)
                            .expect("PLA is a material of the library"),
                    ),
                    (m, _) => Made {
                        id: m.id.clone(),
                        name: m.name.clone(),
                        density: m.density,
                    },
                },
            };
            let (volume, area) = match self.print_measures(body) {
                Ok(measures) => measures,
                Err(error) => return Ok(json!({"error": error})),
            };
            // The body's Infill Zones over the infill given (mitcad#6068).
            let zones = self.effective_infill_zones(body.uid);
            let mut own = settings;
            if let Some(zones) = &zones {
                own.infill = zones.mean(100.0 * settings.infill) / 100.0;
            }
            let estimate = print_analysis::estimate(volume, area, material.density, &own);
            total.volume += estimate.volume;
            total.area += estimate.area;
            total.shell_volume += estimate.shell_volume;
            total.infill_volume += estimate.infill_volume;
            total.filament_volume += estimate.filament_volume;
            total.mass += estimate.mass;
            total.length += estimate.length;
            total.cost = match (total.cost, estimate.cost) {
                (Some(a), Some(b)) => Some(a + b),
                (None, b) => b,
                (a, None) => a,
            };
            let mut value = estimate_json(&estimate, &material);
            value["body"] = json!(body.uid);
            value["name"] = json!(body.name);
            if let Some(zones) = &zones {
                value["infill_zones"] = zones.to_json();
                value["infill_zones"]["mean"] = json!(100.0 * own.infill);
            }
            results.push(value);
            if !materials.iter().any(|m| m.id == material.id) {
                materials.push(material);
            }
        }
        if results.is_empty() {
            total.cost = settings.price_per_kg.map(|_| 0.0);
        }
        // One material, or the names of several with the density of the
        // filament they make together.
        let (name, id, density) = match materials.as_slice() {
            [one] => (one.name.clone(), json!(one.id), one.density),
            [] => {
                let pla = analysis::material(print_analysis::DEFAULT_MATERIAL)
                    .expect("PLA is a material of the library");
                (pla.name.to_owned(), json!(pla.id), pla.density)
            }
            several => {
                let names: Vec<&str> = several.iter().map(|m| m.name.as_str()).collect();
                let density = if total.filament_volume > 0.0 {
                    total.mass / total.filament_volume * 1000.0
                } else {
                    0.0
                };
                (names.join(", "), Value::Null, density)
            }
        };
        let mut value = json!({
            "volume": total.volume,
            "area": total.area,
            "shell_volume": total.shell_volume,
            "infill_volume": total.infill_volume,
            "filament_volume": total.filament_volume,
            "mass": total.mass,
            "length": total.length,
            "cost": total.cost,
            "material": name,
            "material_id": id,
            "density": density,
        });
        value["bodies"] = json!(results);
        Ok(value)
    }

    fn print_min_gap_json(&self, query: &MinGapQuery) -> Result<Value, ApiError> {
        let (gap, from) = match query.gap {
            Some(gap) => {
                print_analysis::check_min_gap(gap).map_err(ApiError)?;
                (gap, "query")
            }
            None => self.print_min_gap_default(),
        };
        if query.plate.is_some() && !query.bodies.is_empty() {
            return Err(ApiError(
                "give the bodies either as bodies or as a plate".to_owned(),
            ));
        }
        let uids = match &query.plate {
            Some(plate) => {
                let index = self.plate_index(plate)?;
                self.printed_bodies(Some(index))
            }
            None if query.bodies.is_empty() => self.printed_bodies(None),
            None => query.bodies.clone(),
        };
        let bodies = match self.print_bodies(&uids) {
            Ok(bodies) => bodies,
            Err(error) => return Ok(json!({"error": error})),
        };
        let kernel = self.kernel();
        // Only bodies whose boxes lie within the gap can be closer; a box
        // the kernel cannot give rules nothing out.
        let boxes: Vec<Option<BoundingBox>> = bodies
            .iter()
            .map(|body| match kernel.enclosing_box(body.shape) {
                Ok(Some(found)) => Some(placed_box(&found, &body.placement)),
                Ok(None) => None,
                Err(_) => Some(BoundingBox {
                    min: [f64::NEG_INFINITY; 3],
                    max: [f64::INFINITY; 3],
                }),
            })
            .collect();
        let candidates = print_analysis::gap_candidates(&boxes, gap);
        // The bodies of the candidates moved where they are printed from,
        // each once.
        let mut moved: Vec<Option<K::Shape>> = (0..bodies.len()).map(|_| None).collect();
        let mut pairs = Vec::new();
        let mut touching = 0;
        let mut unmeasured = 0;
        for (i, j) in candidates {
            self.print_stop()?;
            let (a, b) = (&bodies[i], &bodies[j]);
            let key = print_analysis::gap_key(
                (a.uid, a.version, &a.placement),
                (b.uid, b.version, &b.placement),
            );
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    if let Err(error) = placed(kernel, &bodies, &mut moved, [i, j]) {
                        return Ok(json!({"error": error}));
                    }
                    let shape_a = moved[i].as_ref().unwrap_or(a.shape);
                    let shape_b = moved[j].as_ref().unwrap_or(b.shape);
                    let separation = match kernel.measure_between(
                        &Selection {
                            shape: shape_a,
                            name: None,
                        },
                        &Selection {
                            shape: shape_b,
                            name: None,
                        },
                    ) {
                        Ok(separation) => separation,
                        Err(e) => {
                            return Ok(json!({
                                "error": format!("{} and {}: {e}", a.name, b.name)
                            }));
                        }
                    };
                    let value = Arc::new(json!({
                        "distance": separation.distance,
                        "on_a": separation.on_a,
                        "on_b": separation.on_b,
                        "inside": separation.inside,
                    }));
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            let distance = value["distance"].as_f64().unwrap_or_default();
            let inside = value["inside"].as_bool().unwrap_or_default();
            match print_analysis::gap_kind(distance, inside, gap) {
                print_analysis::GapKind::Touching => {
                    touching += 1;
                    // A body inside the other's material: interference's.
                    if inside {
                        continue;
                    }
                    // Bodies that touch somewhere (a wheel lying on the body
                    // its peg goes through, mitcad#1672): the gaps between
                    // their faces that do not touch.
                    let face_key = print_analysis::face_gap_key(key, gap);
                    let found = match self.print_cache().result(face_key) {
                        Some(found) => found,
                        None => {
                            if let Err(error) = placed(kernel, &bodies, &mut moved, [i, j]) {
                                return Ok(json!({"error": error}));
                            }
                            let shape_a = moved[i].as_ref().unwrap_or(a.shape);
                            let shape_b = moved[j].as_ref().unwrap_or(b.shape);
                            let found =
                                Arc::new(match kernel.face_separations(shape_a, shape_b, gap) {
                                    Ok(separations) => {
                                        match print_analysis::face_gap(&separations, gap) {
                                            Some(narrowest) => json!({
                                                "measured": true,
                                                "distance": narrowest.distance,
                                                "on_a": narrowest.on_a,
                                                "on_b": narrowest.on_b,
                                            }),
                                            None => json!({"measured": true}),
                                        }
                                    }
                                    // Counted as not measured: the answer
                                    // must not say there is no gap.
                                    Err(_) => json!({"measured": false}),
                                });
                            self.print_cache().keep_result(face_key, Arc::clone(&found));
                            found
                        }
                    };
                    if found["measured"].as_bool() != Some(true) {
                        unmeasured += 1;
                    } else if let Some(narrowest) = found["distance"].as_f64() {
                        pairs.push(json!({
                            "a": a.uid, "b": b.uid, "names": [a.name, b.name],
                            "distance": narrowest, "on_a": found["on_a"], "on_b": found["on_b"],
                            "touches": true,
                        }));
                    }
                }
                print_analysis::GapKind::Narrow => pairs.push(json!({
                    "a": a.uid, "b": b.uid, "names": [a.name, b.name],
                    "distance": distance, "on_a": value["on_a"], "on_b": value["on_b"],
                    "touches": false,
                })),
                print_analysis::GapKind::Clear => {}
            }
        }
        pairs.sort_by(|x, y| {
            let d = |v: &Value| v["distance"].as_f64().unwrap_or_default();
            d(x).total_cmp(&d(y))
        });
        let closest = pairs.first().map_or(Value::Null, |p| p["distance"].clone());
        Ok(json!({
            "gap": gap,
            "gap_from": from,
            "bodies": bodies.len(),
            "pairs": pairs,
            "closest": closest,
            "touching": touching,
            "unmeasured": unmeasured,
        }))
    }
}

/// Moves the bodies `which` where they are printed from, each once (into
/// `moved`; a body printed where it is needs no copy), or why one cannot
/// be moved.
fn placed<K: Kernel>(
    kernel: &K,
    bodies: &[PrintBody<'_, K::Shape>],
    moved: &mut [Option<K::Shape>],
    which: [usize; 2],
) -> Result<(), String> {
    for k in which {
        if moved[k].is_none() && !bodies[k].placement.is_identity() {
            let shape = kernel
                .transform_shape(bodies[k].shape, &bodies[k].placement, None)
                .map_err(|e| format!("{}: {e}", bodies[k].name))?;
            moved[k] = Some(shape);
        }
    }
    Ok(())
}

/// A box placed: the box of its corners moved by the placement.
fn placed_box(found: &BoundingBox, placement: &Transform) -> BoundingBox {
    let mut corners = found.corners().map(|c| placement.apply_point(c));
    let first = corners.next().unwrap_or(found.min);
    corners.fold(
        BoundingBox {
            min: first,
            max: first,
        },
        |acc, p| BoundingBox {
            min: std::array::from_fn(|i| acc.min[i].min(p[i])),
            max: std::array::from_fn(|i| acc.max[i].max(p[i])),
        },
    )
}

/// The document's methods used only in this module and by the surface
/// quality analyses (mitcad#2517), as an extension trait (mitcad#777): the
/// api can then live in a crate above the model.
pub(super) trait PrintLocal<K: Kernel> {
    /// The bodies (all at the marker when none are named), or why one is
    /// not there.
    fn print_bodies(&self, uids: &[BodyUid]) -> Result<Vec<PrintBody<'_, K::Shape>>, String>;

    /// Stops a query that runs in a cancelled model job.
    fn print_stop(&self) -> Result<(), ApiError>;

    /// The printed bodies at the marker (solids and mesh bodies; a body
    /// whose kind the kernel cannot tell too), in order; with a plate's
    /// index, those that print on it by their first shown placement
    /// (mitcad#1519). A wing that is only a reference is among a plate's
    /// where an item of its own puts it there, and else in none
    /// (mitcad#7196).
    fn printed_bodies(&self, plate: Option<usize>) -> Vec<BodyUid>;

    /// The body's triangle mesh in its own coordinates with each triangle's
    /// face, kept by its shape.
    fn print_mesh(
        &self,
        body: &PrintBody<'_, K::Shape>,
        tolerance: &MeshTolerance,
    ) -> Result<Arc<FacedTriangleMesh>, String>;

    /// The body's volume and area (`properties`), kept by its shape.
    fn print_measures(&self, body: &PrintBody<'_, K::Shape>) -> Result<(f64, f64), String>;
}

impl<K: Kernel> PrintLocal<K> for Document<K> {
    fn print_bodies(&self, uids: &[BodyUid]) -> Result<Vec<PrintBody<'_, K::Shape>>, String> {
        let uids: Vec<BodyUid> = if uids.is_empty() {
            self.physical_bodies().iter().map(|b| b.uid).collect()
        } else {
            uids.to_vec()
        };
        let placements = self.print_placements(&uids);
        uids.iter()
            .zip(placements)
            .map(|(uid, placement)| {
                let shape = self
                    .body_shape(*uid)
                    .ok_or_else(|| format!("body {uid} does not exist at the timeline marker"))?;
                Ok(PrintBody {
                    uid: *uid,
                    name: self.body_name(*uid),
                    shape,
                    version: self.body_version(*uid).unwrap_or_default(),
                    placement,
                })
            })
            .collect()
    }

    fn print_stop(&self) -> Result<(), ApiError> {
        if self.monitor().is_some_and(|m| m.is_cancelled()) {
            Err(ModelError::Cancelled.into())
        } else {
            Ok(())
        }
    }

    fn printed_bodies(&self, plate: Option<usize>) -> Vec<BodyUid> {
        let instances = self.instances();
        self.live_bodies()
            .into_iter()
            // A reference where a plate's item puts it (mitcad#7196).
            .filter(|body| match plate {
                Some(_) => !self.left_off_plates(body.uid),
                None => !self.is_reference_body(body.uid),
            })
            .filter(|body| {
                !self.kernel().body_kind(body.shape).is_ok_and(|kind| {
                    !matches!(
                        kind,
                        mitcad_model::exchange::BodyKind::Solid
                            | mitcad_model::exchange::BodyKind::Mesh
                    )
                })
            })
            .filter(|body| {
                let Some(index) = plate else {
                    return true;
                };
                let first = instances.iter().find(|i| i.body == body.uid);
                let path = instances
                    .iter()
                    .find(|i| i.body == body.uid && i.visible)
                    .or(first)
                    .map_or(&[][..], |i| i.path.as_slice());
                self.plate_of_body(body.uid, Some(path)) == Some(index)
            })
            .map(|body| body.uid)
            .collect()
    }

    fn print_mesh(
        &self,
        body: &PrintBody<'_, K::Shape>,
        tolerance: &MeshTolerance,
    ) -> Result<Arc<FacedTriangleMesh>, String> {
        let key = print_analysis::mesh_key(body.uid, body.version, tolerance);
        if let Some(mesh) = self.print_cache().mesh(key) {
            return Ok(mesh);
        }
        let mesh = self
            .kernel()
            .triangle_mesh_faces(body.shape, tolerance)
            .map_err(|e| format!("{}: {e}", body.name))?;
        let mesh = Arc::new(mesh);
        self.print_cache().keep_mesh(key, Arc::clone(&mesh));
        Ok(mesh)
    }

    fn print_measures(&self, body: &PrintBody<'_, K::Shape>) -> Result<(f64, f64), String> {
        let mut fp = Fingerprint::new("print-measures-v1");
        fp.str(&body.uid.to_string()).u128(body.version);
        let key = fp.finish();
        if let Some(value) = self.print_cache().result(key)
            && let (Some(volume), Some(area)) = (value["volume"].as_f64(), value["area"].as_f64())
        {
            return Ok((volume, area));
        }
        // Volume and area do not depend on the density.
        let properties = self
            .kernel()
            .physical_properties(body.shape, 1.0)
            .map_err(|e| format!("{}: {e}", body.name))?;
        let value = json!({"volume": properties.volume, "area": properties.area});
        self.print_cache().keep_result(key, Arc::new(value));
        Ok((properties.volume, properties.area))
    }
}

/// The material an estimate is for: a built-in's or the document's.
struct Made {
    id: String,
    name: String,
    /// g/cm³.
    density: f64,
}

impl Made {
    fn of_library(material: &analysis::Material) -> Self {
        Self {
            id: material.id.to_owned(),
            name: material.name.to_owned(),
            density: material.density,
        }
    }
}

fn estimate_json(estimate: &print_analysis::Estimate, material: &Made) -> Value {
    json!({
        "volume": estimate.volume,
        "area": estimate.area,
        "shell_volume": estimate.shell_volume,
        "infill_volume": estimate.infill_volume,
        "filament_volume": estimate.filament_volume,
        "mass": estimate.mass,
        "length": estimate.length,
        "cost": estimate.cost,
        "material": material.name,
        "material_id": material.id,
        "density": material.density,
    })
}

// ---------------------------------------------------------------------------
// Draft Analysis (mitcad#2166): `draft_analysis`, a draft analysis' fields
// asked of the bodies' meshes as Print Analysis meshes them.

fn default_draft_angle() -> f64 {
    mitcad_model::internal::document::DEFAULT_DRAFT_ANGLE
}

/// `draft_analysis`: the fields of a draft analysis' definition, and the
/// mesh's deviation and whether the triangles are wanted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct DraftQuery {
    /// Empty for all bodies at the marker.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// A plane (its normal) or a line (its direction); the design's +Z
    /// when left out or null.
    #[serde(default)]
    pull: Option<GeomRef>,
    #[serde(default)]
    occurrence: Option<mitcad_model::features::OccurrencePath>,
    #[serde(default)]
    flip: bool,
    /// The least draft a face needs, degrees.
    #[serde(default = "default_draft_angle")]
    angle: f64,
    /// How finely the bodies are meshed (mitcad#6673): the definition's.
    #[serde(default)]
    refinement: Refinement,
    /// A surface deviation (mm) in place of the refinement's.
    #[serde(default)]
    deviation: Option<f64>,
    /// Each class' triangles per body; false answers the areas only.
    #[serde(default = "default_triangles")]
    triangles: bool,
}

/// The draft classes in the answers' words.
const DRAFT_CLASSES: [&str; 3] = ["positive", "under", "negative"];

/// The areas and shares of the classes, `<class>_area` and
/// `<class>_share`, with `area`.
fn draft_areas(value: &mut Value, area: f64, areas: [f64; 3]) {
    value["area"] = json!(area);
    for (class, part) in DRAFT_CLASSES.iter().zip(areas) {
        value[format!("{class}_area")] = json!(part);
        value[format!("{class}_share")] = json!(if area > 0.0 { part / area } else { 0.0 });
    }
}

/// The document's method of Draft Analysis, as an extension trait
/// (mitcad#777).
pub(super) trait DraftOps<K: Kernel> {
    /// `draft_analysis`: the pull direction (unit, design coordinates),
    /// per body and in total the area and each class' area and share, and
    /// per body each class' triangles in design coordinates.
    fn draft_analysis_json(&self, query: &DraftQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> DraftOps<K> for Document<K> {
    fn draft_analysis_json(&self, query: &DraftQuery) -> Result<Value, ApiError> {
        check_draft_angle(query.angle).map_err(ApiError)?;
        check_draft_refinement(&query.refinement).map_err(ApiError)?;
        let refined = query.refinement.tolerance();
        let tolerance = MeshTolerance {
            deviation: match query.deviation {
                Some(_) => print_tolerance(query.deviation)?.deviation,
                None => refined.deviation,
            },
            ..refined
        };
        let bodies = match self.print_bodies(&query.bodies) {
            Ok(bodies) => bodies,
            Err(error) => return Ok(json!({"error": error})),
        };
        let def = DraftAnalysis {
            bodies: bodies.iter().map(|b| b.uid).collect(),
            pull: query.pull.clone(),
            occurrence: query.occurrence.clone(),
            flip: query.flip,
            angle: query.angle,
            refinement: query.refinement,
        };
        let pull = match self.draft_pull(&def) {
            Ok(pull) => pull,
            Err(error) => return Ok(json!({"error": error})),
        };
        let settings = json!({"pull": pull, "angle": query.angle});
        let mut results = Vec::with_capacity(bodies.len());
        let (mut area, mut areas) = (0.0, [0.0; 3]);
        for body in &bodies {
            self.print_stop()?;
            let key = result_key("draft-analysis-v2", body, &tolerance, &settings);
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    // The mesh Print Analysis has, with each triangle's face:
                    // the view shades a face's triangles as one surface
                    // (mitcad#6673).
                    let faced = match self.kernel().triangle_mesh_faces(body.shape, &tolerance) {
                        Ok(faced) => faced,
                        Err(error) => {
                            return Ok(json!({"error": format!("{}: {error}", body.name)}));
                        }
                    };
                    self.print_stop()?;
                    let mesh = print_analysis::placed(&faced.mesh, &body.placement);
                    let found = print_analysis::drafts(&mesh, pull, query.angle);
                    let faces = |triangles: &[usize]| -> Vec<u32> {
                        triangles
                            .iter()
                            .map(|t| faced.faces.get(*t).copied().unwrap_or_default())
                            .collect()
                    };
                    let flat = |triangles: &[usize]| -> Vec<[f64; 9]> {
                        triangles
                            .iter()
                            .map(|t| print_analysis::flat(&mesh, *t))
                            .collect()
                    };
                    let mut value = json!({
                        "triangles": {
                            "positive": flat(&found.positive),
                            "under": flat(&found.under),
                            "negative": flat(&found.negative),
                        },
                        "triangle_faces": {
                            "positive": faces(&found.positive),
                            "under": faces(&found.under),
                            "negative": faces(&found.negative),
                        },
                    });
                    // One face with sharp edges of its own in it.
                    if matches!(
                        self.kernel().body_kind(body.shape),
                        Ok(mitcad_model::exchange::BodyKind::Mesh)
                    ) {
                        value["mesh"] = json!(true);
                    }
                    draft_areas(
                        &mut value,
                        found.area,
                        [found.positive_area, found.under_area, found.negative_area],
                    );
                    let value = Arc::new(value);
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            area += value["area"].as_f64().unwrap_or_default();
            for (class, sum) in DRAFT_CLASSES.iter().zip(areas.iter_mut()) {
                *sum += value[format!("{class}_area")].as_f64().unwrap_or_default();
            }
            let mut value = named(&value, body);
            if !query.triangles
                && let Some(fields) = value.as_object_mut()
            {
                fields.remove("triangles");
                fields.remove("triangle_faces");
            }
            results.push(value);
        }
        let mut answer = json!({
            "pull": pull,
            "angle": query.angle,
            "bodies": results,
        });
        draft_areas(&mut answer, area, areas);
        Ok(answer)
    }
}

// ---------------------------------------------------------------------------
// Minimum Radius (mitcad#2518): `min_radius_analysis`, the smallest radius
// of curvature of the faces of bodies and of faces picked, where it is,
// and the faces under a limit, on the exact faces
// (`Kernel::face_curvatures`); the faces under the limit drawn with the
// triangles Print Analysis meshes them into.

/// `min_radius_analysis`: the fields of a minimum radius analysis'
/// definition, and the mesh's deviation and whether the triangles are
/// wanted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct MinRadiusQuery {
    /// With no `faces` either: every body at the marker.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    /// Face references of any body, analysed besides `bodies`' faces.
    #[serde(default)]
    faces: Vec<GeomRef>,
    /// Faces whose smallest radius is under this (mm) are marked.
    #[serde(default)]
    limit: Option<f64>,
    #[serde(default)]
    deviation: Option<f64>,
    /// The marked faces' triangles per body; false answers the numbers
    /// only.
    #[serde(default = "default_triangles")]
    triangles: bool,
}

/// One body's faces measured: the count, the smallest radius with its
/// place (design coordinates) and face, and the faces under the limit with
/// their area (the exact faces') and their triangles (design coordinates).
fn min_radius_of<K: Kernel>(
    doc: &Document<K>,
    body: &PrintBody<'_, K::Shape>,
    faces: &[FaceName],
    limit: Option<f64>,
    tolerance: &MeshTolerance,
) -> Result<Value, String> {
    let kernel = doc.kernel();
    let found = kernel
        .face_curvatures(body.shape, faces)
        .map_err(|e| format!("{}: {e}", body.name))?;
    // Names and exact areas, by the faces' order; none known without them.
    let infos = kernel.faces(body.shape).unwrap_or_default();
    let name_of = |i: usize| infos.get(i).and_then(|f| f.names.first()).cloned();
    let area_of = |i: usize| infos.get(i).map_or(0.0, |f| f.area);
    let largest = found
        .iter()
        .filter(|f| f.curvature > 0.0)
        .max_by(|a, b| a.curvature.total_cmp(&b.curvature));
    let under: Vec<usize> = match limit {
        Some(limit) => found
            .iter()
            .filter(|f| f.curvature > 0.0 && 1.0 / f.curvature < limit)
            .map(|f| f.face)
            .collect(),
        None => Vec::new(),
    };
    let mut triangles = Vec::new();
    if !under.is_empty() {
        let mesh = kernel
            .triangle_mesh_faces(body.shape, tolerance)
            .map_err(|e| format!("{}: {e}", body.name))?;
        let placed = print_analysis::placed(&mesh.mesh, &body.placement);
        for (t, face) in mesh.faces.iter().enumerate() {
            if usize::try_from(*face).is_ok_and(|face| under.contains(&face)) {
                triangles.push(print_analysis::flat(&placed, t));
            }
        }
    }
    let under_faces: Vec<String> = under
        .iter()
        .map(|&i| name_of(i).unwrap_or_default())
        .collect();
    Ok(json!({
        "faces": found.len(),
        "smallest": largest.map(|f| 1.0 / f.curvature),
        "at": largest.map(|f| body.placement.apply_point(f.at)),
        "face": largest.and_then(|f| name_of(f.face)),
        "under_count": under.len(),
        "under_faces": under_faces,
        "under_area": under.iter().map(|&i| area_of(i)).sum::<f64>(),
        "triangles": triangles,
    }))
}

/// The document's method of Minimum Radius, as an extension trait
/// (mitcad#777).
pub(super) trait MinRadiusOps<K: Kernel> {
    /// `min_radius_analysis`: per body and in all the smallest radius of
    /// curvature and where it is, and with a limit the faces under it, their
    /// area and (per body) their triangles in design coordinates.
    fn min_radius_analysis_json(&self, query: &MinRadiusQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> MinRadiusOps<K> for Document<K> {
    fn min_radius_analysis_json(&self, query: &MinRadiusQuery) -> Result<Value, ApiError> {
        if let Some(limit) = query.limit {
            check_min_radius_limit(limit).map_err(ApiError)?;
        }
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
        let def = MinRadiusAnalysis {
            bodies,
            faces: query.faces.clone(),
            limit: query.limit,
        };
        if let Err(error) = self.min_radius_check(&def) {
            return Ok(json!({"error": error}));
        }
        let targets = def.targets();
        let uids: Vec<BodyUid> = targets.iter().map(|(body, _)| *body).collect();
        let printed = if uids.is_empty() {
            Vec::new()
        } else {
            match self.print_bodies(&uids) {
                Ok(bodies) => bodies,
                Err(error) => return Ok(json!({"error": error})),
            }
        };
        let mut results = Vec::with_capacity(printed.len());
        // The smallest of all: its radius, then its body and place.
        let mut smallest: Option<(f64, Value)> = None;
        let (mut under_count, mut under_area) = (0, 0.0);
        for (body, (_, faces)) in printed.iter().zip(&targets) {
            self.print_stop()?;
            let names: Vec<String> = faces.iter().map(ToString::to_string).collect();
            let settings = json!({"faces": names, "limit": query.limit});
            let key = result_key("min-radius-v1", body, &tolerance, &settings);
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    let value = match min_radius_of(self, body, faces, query.limit, &tolerance) {
                        Ok(value) => Arc::new(value),
                        Err(error) => return Ok(json!({"error": error})),
                    };
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            if let Some(radius) = value["smallest"].as_f64()
                && smallest.as_ref().is_none_or(|(least, _)| radius < *least)
            {
                let place = json!({
                    "at": value["at"],
                    "body": body.uid,
                    "body_name": body.name,
                    "face": value["face"],
                });
                smallest = Some((radius, place));
            }
            under_count += value["under_count"].as_u64().unwrap_or_default();
            under_area += value["under_area"].as_f64().unwrap_or_default();
            let mut value = named(&value, body);
            if !query.triangles
                && let Some(fields) = value.as_object_mut()
            {
                fields.remove("triangles");
            }
            results.push(value);
        }
        let mut answer = json!({
            "limit": query.limit,
            "smallest": Value::Null,
            "at": Value::Null,
            "body": Value::Null,
            "body_name": Value::Null,
            "face": Value::Null,
            "under_count": under_count,
            "under_area": under_area,
            "bodies": results,
        });
        if let Some((radius, place)) = smallest {
            answer["smallest"] = json!(radius);
            for field in ["at", "body", "body_name", "face"] {
                answer[field] = place[field].clone();
            }
        }
        Ok(answer)
    }
}

// ---------------------------------------------------------------------------
// Thickness Analysis (mitcad#2639): `thickness_analysis`, the walls of every
// face of bodies on a colour scale from the rays Print Analysis casts
// (`print_analysis::thickness_map`), the thinnest and the thickest spot and
// the walls under a minimum and over a maximum.

fn yes() -> bool {
    true
}

/// `thickness_analysis`: the fields of a thickness analysis' definition,
/// and the mesh's deviation and whether the pieces are wanted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ThicknessAnalysisQuery {
    /// Empty for all bodies at the marker.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    #[serde(default)]
    minimum: Option<f64>,
    #[serde(default)]
    maximum: Option<f64>,
    /// Limits left out are the Plastic Rules'.
    #[serde(default = "yes")]
    rules: bool,
    #[serde(default)]
    scale: ThicknessScale,
    #[serde(default)]
    deviation: Option<f64>,
    /// Each body's pieces with their walls and its thin pieces; false
    /// answers the numbers only.
    #[serde(default = "default_triangles")]
    triangles: bool,
}

/// A spot of the walls: the wall, where it is and its other side (design
/// coordinates), and the body.
struct WallSpot {
    wall: f64,
    at: Vec3,
    to: Vec3,
    body: BodyUid,
    name: String,
}

impl WallSpot {
    fn write(spot: Option<&WallSpot>, prefix: &str, answer: &mut Value) {
        let (wall, at, to, body, name) = match spot {
            Some(s) => (
                json!(s.wall),
                json!(s.at),
                json!(s.to),
                json!(s.body),
                json!(s.name),
            ),
            None => (
                Value::Null,
                Value::Null,
                Value::Null,
                Value::Null,
                Value::Null,
            ),
        };
        answer[prefix] = wall;
        answer[format!("{prefix}_at")] = at;
        answer[format!("{prefix}_to")] = to;
        answer[format!("{prefix}_body")] = body;
        answer[format!("{prefix}_body_name")] = name;
    }
}

/// One body's walls in the answer's words: its numbers and, as asked, its
/// pieces (9 numbers each, `mesh.positions`) with their walls
/// (`mesh.values`, null where no ray met the other side) and its thin
/// pieces (`thin`).
fn thickness_body_json(
    mesh: &TriangleMesh,
    map: &print_analysis::ThicknessMap,
    maximum: Option<f64>,
) -> Value {
    let found = &map.thickness;
    let thick = maximum.map(|maximum| print_analysis::thick_walls(mesh, map, maximum));
    let mut positions = Vec::with_capacity(map.pieces.len() * 9);
    let mut values = Vec::with_capacity(map.pieces.len());
    for piece in &map.pieces {
        positions.extend(print_analysis::flat_corners(&piece.corners));
        values.push(piece.ray.map(|ray| ray.distance));
    }
    let thin: Vec<[f64; 9]> = found
        .pieces
        .iter()
        .map(print_analysis::flat_corners)
        .collect();
    json!({
        "area": map.area(),
        "thinnest": found.thinnest,
        "thinnest_at": found.at,
        "thinnest_to": found.to,
        "thickest": map.thickest.map(|r| r.distance),
        "thickest_at": map.thickest.map(|r| r.from),
        "thickest_to": map.thickest.map(|r| r.to),
        "thin_area": found.thin_area(),
        "thin_regions": found.regions,
        "thin_pieces": found.pieces.len(),
        "thick_area": thick.map_or(0.0, |t| t.area),
        "thick_regions": thick.map_or(0, |t| t.regions),
        "thick_pieces": thick.map_or(0, |t| t.pieces),
        "pieces": map.pieces.len(),
        "mesh": {"positions": positions, "values": values},
        "thin": thin,
    })
}

/// The document's method of Thickness Analysis, as an extension trait
/// (mitcad#777).
pub(super) trait ThicknessOps<K: Kernel> {
    /// `thickness_analysis`: the limits as used and where they come from,
    /// the colour scale's ends, per body and in all the thinnest and the
    /// thickest wall with where they are and the area and regions under the
    /// minimum and over the maximum, and per body its pieces with their
    /// walls and its thin pieces in design coordinates.
    fn thickness_analysis_json(&self, query: &ThicknessAnalysisQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> ThicknessOps<K> for Document<K> {
    fn thickness_analysis_json(&self, query: &ThicknessAnalysisQuery) -> Result<Value, ApiError> {
        check_thickness_limits(query.minimum, query.maximum).map_err(ApiError)?;
        let tolerance = print_tolerance(query.deviation)?;
        let bodies = match self.print_bodies(&query.bodies) {
            Ok(bodies) => bodies,
            Err(error) => return Ok(json!({"error": error})),
        };
        let def = ThicknessAnalysis {
            bodies: bodies.iter().map(|b| b.uid).collect(),
            minimum: query.minimum,
            maximum: query.maximum,
            rules: query.rules,
            scale: query.scale,
        };
        let limits = self.thickness_limits(&def);
        let minimum = limits.minimum;
        check_minimum_wall(minimum).map_err(ApiError)?;
        let monitor = self.monitor().cloned();
        let cancelled = move || monitor.as_ref().is_some_and(|m| m.is_cancelled());
        let map_settings = json!({"minimum": minimum});
        let settings = json!({"minimum": minimum, "maximum": limits.maximum});
        let mut results = Vec::with_capacity(bodies.len());
        let (mut thinnest, mut thickest): (Option<WallSpot>, Option<WallSpot>) = (None, None);
        let (mut area, mut thin_area, mut thick_area) = (0.0, 0.0, 0.0);
        let (mut thin_regions, mut thick_regions) = (0, 0);
        for body in &bodies {
            self.print_stop()?;
            let key = result_key("thickness-analysis-v1", body, &tolerance, &settings);
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    let faced = match self.print_mesh(body, &tolerance) {
                        Ok(faced) => faced,
                        Err(error) => return Ok(json!({"error": error})),
                    };
                    self.print_stop()?;
                    let mesh = print_analysis::placed(&faced.mesh, &body.placement);
                    // The rays once per minimum: the maximum and the scale
                    // change none (`PrintCache::map`).
                    let map_key = result_key(
                        print_analysis::THICKNESS_MAP_TAG,
                        body,
                        &tolerance,
                        &map_settings,
                    );
                    let walls = || -> Result<Value, WallError> {
                        let exact = exact_faces(self.kernel(), body, &faced, &tolerance)?;
                        let map = match self.print_cache().map(map_key) {
                            Some(map) => map,
                            None => {
                                let map = Arc::new(print_analysis::thickness_map_on(
                                    &mesh,
                                    minimum,
                                    Some(&exact),
                                    false,
                                    &cancelled,
                                )?);
                                self.print_cache().keep_map(map_key, Arc::clone(&map));
                                map
                            }
                        };
                        let map = match limits.maximum {
                            Some(maximum) => settled_at_maximum(&map, maximum, &exact, &cancelled)?,
                            None => Cow::Borrowed(&*map),
                        };
                        Ok(thickness_body_json(&mesh, &map, limits.maximum))
                    };
                    let value = match walls() {
                        Ok(value) => Arc::new(value),
                        Err(error) => return unmeasured(&body.name, error),
                    };
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            let spot = |prefix: &str| -> Option<WallSpot> {
                let wall = value[prefix].as_f64()?;
                let point = |field: String| -> Option<Vec3> {
                    let n: Vec<f64> = value[field]
                        .as_array()?
                        .iter()
                        .filter_map(Value::as_f64)
                        .collect();
                    match n.as_slice() {
                        [x, y, z] => Some([*x, *y, *z]),
                        _ => None,
                    }
                };
                Some(WallSpot {
                    wall,
                    at: point(format!("{prefix}_at"))?,
                    to: point(format!("{prefix}_to"))?,
                    body: body.uid,
                    name: body.name.clone(),
                })
            };
            if let Some(found) = spot("thinnest")
                && thinnest.as_ref().is_none_or(|t| found.wall < t.wall)
            {
                thinnest = Some(found);
            }
            if let Some(found) = spot("thickest")
                && thickest.as_ref().is_none_or(|t| found.wall > t.wall)
            {
                thickest = Some(found);
            }
            area += value["area"].as_f64().unwrap_or_default();
            thin_area += value["thin_area"].as_f64().unwrap_or_default();
            thick_area += value["thick_area"].as_f64().unwrap_or_default();
            thin_regions += value["thin_regions"].as_u64().unwrap_or_default();
            thick_regions += value["thick_regions"].as_u64().unwrap_or_default();
            let mut value = named(&value, body);
            if !query.triangles
                && let Some(fields) = value.as_object_mut()
            {
                fields.remove("mesh");
                fields.remove("thin");
            }
            results.push(value);
        }
        // The scale's ends: the walls found, or the limits (the thickest
        // found above a minimum without a maximum).
        let found_low = thinnest.as_ref().map(|t| t.wall);
        let found_high = thickest.as_ref().map(|t| t.wall);
        let (low, high) = match query.scale {
            ThicknessScale::Found => (found_low, found_high),
            ThicknessScale::Limits => (
                Some(minimum),
                limits.maximum.or(found_high).map(|high| high.max(minimum)),
            ),
        };
        let mut answer = json!({
            "minimum": minimum,
            "minimum_from": limits.minimum_from.name(),
            "maximum": limits.maximum,
            "maximum_from": limits.maximum_from.name(),
            "scale": query.scale.name(),
            "low": low,
            "high": high,
            "area": area,
            "thin_area": thin_area,
            "thin_regions": thin_regions,
            "thick_area": thick_area,
            "thick_regions": thick_regions,
            "bodies": results,
        });
        WallSpot::write(thinnest.as_ref(), "thinnest", &mut answer);
        WallSpot::write(thickest.as_ref(), "thickest", &mut answer);
        Ok(answer)
    }
}

// ---------------------------------------------------------------------------
// Symmetry Check (mitcad#3867): `symmetry_check`, each face of solid bodies
// by how its mirror image in a plane lies on the same body's faces, decided
// on the exact faces (`Kernel::symmetry_faces`); the areas are the faces'
// triangles as Print Analysis meshes them, the classes drawn with them.

fn default_symmetry_tolerance() -> f64 {
    DEFAULT_SYMMETRY_TOLERANCE
}

/// `symmetry_check`: the fields of a symmetry check's definition, and the
/// mesh's deviation and whether the triangles are wanted.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SymmetryQuery {
    /// Empty for every solid body at the marker.
    #[serde(default)]
    bodies: Vec<BodyUid>,
    #[serde(default)]
    mode: SymmetryPlaneMode,
    references: Vec<GeomRef>,
    #[serde(default)]
    occurrences: Vec<Option<mitcad_model::features::OccurrencePath>>,
    /// mm.
    #[serde(default = "default_symmetry_tolerance")]
    tolerance: f64,
    #[serde(default)]
    deviation: Option<f64>,
    /// Each class' triangles per body; false answers the faces and areas
    /// only.
    #[serde(default = "default_triangles")]
    triangles: bool,
}

/// The symmetry classes in the answers' words, in their order.
const SYMMETRY_CLASSES: [SymmetryClass; 3] = [
    SymmetryClass::Symmetric,
    SymmetryClass::Asymmetric,
    SymmetryClass::Unique,
];

/// The areas and shares of the classes, `<class>_area` and
/// `<class>_share`, with `area`: the class areas add up to it.
fn symmetry_areas(value: &mut Value, area: f64, areas: [f64; 3]) {
    value["area"] = json!(area);
    for (class, part) in SYMMETRY_CLASSES.iter().zip(areas) {
        value[format!("{}_area", class.name())] = json!(part);
        value[format!("{}_share", class.name())] =
            json!(if area > 0.0 { part / area } else { 0.0 });
    }
}

/// The area of a triangle of 9 numbers.
fn triangle_area(t: &[f64; 9]) -> f64 {
    let u = [t[3] - t[0], t[4] - t[1], t[5] - t[2]];
    let v = [t[6] - t[0], t[7] - t[1], t[8] - t[2]];
    0.5 * mitcad_vec3::norm(mitcad_vec3::cross(u, v))
}

/// One body's faces classed, their triangles (design coordinates) and the
/// class areas.
fn symmetry_of<K: Kernel>(
    doc: &Document<K>,
    body: &PrintBody<'_, K::Shape>,
    classes: &[FaceSymmetry],
    tolerance: &MeshTolerance,
) -> Result<Value, String> {
    let kernel = doc.kernel();
    let mesh = kernel
        .triangle_mesh_faces(body.shape, tolerance)
        .map_err(|e| format!("{}: {e}", body.name))?;
    let placed = print_analysis::placed(&mesh.mesh, &body.placement);
    // Names by the faces' order; none known without them.
    let infos = kernel.faces(body.shape).unwrap_or_default();
    let class_of = |face: usize| classes.iter().find(|f| f.face == face).map(|f| f.class);
    let slot = |class: SymmetryClass| {
        SYMMETRY_CLASSES
            .iter()
            .position(|c| *c == class)
            .unwrap_or(2)
    };
    let mut face_areas = vec![0.0; classes.iter().map(|f| f.face + 1).max().unwrap_or(0)];
    let mut triangles: [Vec<[f64; 9]>; 3] = Default::default();
    let mut areas = [0.0; 3];
    for (t, face) in mesh.faces.iter().enumerate() {
        let Ok(face) = usize::try_from(*face) else {
            continue;
        };
        let Some(class) = class_of(face) else {
            continue;
        };
        let flat = print_analysis::flat(&placed, t);
        let area = triangle_area(&flat);
        if let Some(sum) = face_areas.get_mut(face) {
            *sum += area;
        }
        areas[slot(class)] += area;
        triangles[slot(class)].push(flat);
    }
    let faces: Vec<Value> = classes
        .iter()
        .map(|f| {
            json!({
                "face": infos.get(f.face).and_then(|info| info.names.first()),
                "class": f.class.name(),
                "area": face_areas.get(f.face).copied().unwrap_or(0.0),
            })
        })
        .collect();
    let symmetric =
        !classes.is_empty() && classes.iter().all(|f| f.class == SymmetryClass::Symmetric);
    let [symmetric_t, asymmetric_t, unique_t] = triangles;
    let mut value = json!({
        "faces": faces,
        "symmetric": symmetric,
        "triangles": {
            "symmetric": symmetric_t,
            "asymmetric": asymmetric_t,
            "unique": unique_t,
        },
    });
    symmetry_areas(&mut value, areas.iter().sum(), areas);
    Ok(value)
}

/// The document's method of Symmetry Check, as an extension trait
/// (mitcad#777).
pub(super) trait SymmetryOps<K: Kernel> {
    /// `symmetry_check`: the plane (design coordinates) and the tolerance,
    /// per body its faces' classes and areas, each class' area and share,
    /// whether it is symmetric within the tolerance and each class'
    /// triangles, and the same areas, shares and status over all the
    /// bodies; or why it cannot be answered (`error`, in words).
    fn symmetry_check_json(&self, query: &SymmetryQuery) -> Result<Value, ApiError>;
}

impl<K: Kernel> SymmetryOps<K> for Document<K> {
    fn symmetry_check_json(&self, query: &SymmetryQuery) -> Result<Value, ApiError> {
        check_symmetry_tolerance(query.tolerance).map_err(ApiError)?;
        let tolerance = print_tolerance(query.deviation)?;
        let uids: Vec<BodyUid> = if query.bodies.is_empty() {
            self.physical_bodies()
                .iter()
                .filter(|body| {
                    !self
                        .kernel()
                        .body_kind(body.shape)
                        .is_ok_and(|kind| kind != mitcad_model::exchange::BodyKind::Solid)
                })
                .map(|body| body.uid)
                .collect()
        } else {
            query.bodies.clone()
        };
        if uids.is_empty() {
            return Ok(json!({"error": "there is no solid body to check"}));
        }
        let bodies = match self.print_bodies(&uids) {
            Ok(bodies) => bodies,
            Err(error) => return Ok(json!({"error": error})),
        };
        let def = SymmetryAnalysis {
            bodies: uids,
            mode: query.mode,
            references: query.references.clone(),
            occurrences: query.occurrences.clone(),
            tolerance: query.tolerance,
        };
        let plane = match self.symmetry_plane(&def) {
            Ok(plane) => plane,
            Err(error) => return Ok(json!({"error": error})),
        };
        let settings = json!({"plane": plane.json(), "tolerance": query.tolerance});
        let mut results = Vec::with_capacity(bodies.len());
        let (mut area, mut areas) = (0.0, [0.0; 3]);
        let mut symmetric = true;
        for body in &bodies {
            self.print_stop()?;
            let classes =
                match self.symmetry_classes(body.uid, &body.placement, &plane, query.tolerance) {
                    Ok(classes) => classes,
                    Err(error) => {
                        self.print_stop()?;
                        return Ok(json!({"error": format!("{}: {error}", body.name)}));
                    }
                };
            self.print_stop()?;
            let key = result_key("symmetry-check-v1", body, &tolerance, &settings);
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    let value = match symmetry_of(self, body, &classes, &tolerance) {
                        Ok(value) => value,
                        Err(error) => return Ok(json!({"error": error})),
                    };
                    let value = Arc::new(value);
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            area += value["area"].as_f64().unwrap_or_default();
            for (class, sum) in SYMMETRY_CLASSES.iter().zip(areas.iter_mut()) {
                *sum += value[format!("{}_area", class.name())]
                    .as_f64()
                    .unwrap_or_default();
            }
            symmetric &= value["symmetric"].as_bool().unwrap_or(false);
            let mut value = named(&value, body);
            if !query.triangles
                && let Some(fields) = value.as_object_mut()
            {
                fields.remove("triangles");
            }
            results.push(value);
        }
        let mut answer = json!({
            "plane": plane.json(),
            "tolerance": query.tolerance,
            "bodies": results,
            "symmetric": symmetric,
        });
        symmetry_areas(&mut answer, area, areas);
        Ok(answer)
    }
}
