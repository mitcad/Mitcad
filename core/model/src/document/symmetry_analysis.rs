// SPDX-License-Identifier: MIT
//! Symmetry Check kept in the document (mitcad#3867): each face of solid
//! bodies by how its mirror image in a plane lies on the same body's faces
//! (symmetric, asymmetric, unique; [`Kernel::symmetry_faces`]), listed in the
//! browser's Analysis folder and saved in the design file as the other
//! analyses (`analyses.rs`). It changes no body and no feature.
//!
//! The plane of symmetry is infinite, from one of three inputs, resolved in
//! the design's coordinates through each reference's occurrence:
//! - `reference`: an origin plane, a construction plane, or a planar face's
//!   own plane;
//! - `faces`: two planar faces parallel within the model's angular
//!   precision ([`ANGULAR`], whatever the tolerance), their unit normals
//!   turned the same way and added, the plane through the middle of their
//!   area centroids; the order of the two and the faces' sides change
//!   nothing;
//! - `points`: two points (vertices, construction or sketch points), the
//!   plane through their middle square to the line joining them; points
//!   closer than [`LINEAR`] give none.
//!
//! The plane's normal is turned so that its largest coordinate is positive:
//! the same plane whatever the order of the inputs. Each body is checked
//! where Print Analysis analyses it ([`Document::print_placements`]),
//! against its own faces only. The classes are kept by the body's shape
//! version, its placement, the plane and the tolerance in the print cache
//! (`symmetry_classes`), so that a failed computation is said by the
//! `analyses` query too.

use std::sync::Arc;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::Document;
use crate::datum::{ANGULAR, LINEAR, Vec3};
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::fingerprint::Fingerprint;
use crate::ids::BodyUid;
use crate::kernel::{FaceSymmetry, Kernel, KernelError, SymmetryClass};
use crate::transform::Transform;

/// The tolerance when none is given, mm.
pub const DEFAULT_SYMMETRY_TOLERANCE: f64 = 0.01;

/// The finest tolerance the check takes, mm: the geometry kernel finds
/// coincident faces to a fuzzy value well under it.
pub const MIN_SYMMETRY_TOLERANCE: f64 = 1e-4;

fn default_tolerance() -> f64 {
    DEFAULT_SYMMETRY_TOLERANCE
}

/// What gives the plane of symmetry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SymmetryPlaneMode {
    /// One reference: an origin or construction plane, or a planar face.
    #[default]
    Reference,
    /// The plane between two parallel planar faces.
    Faces,
    /// The plane square to the line between two points, through its middle.
    Points,
}

impl SymmetryPlaneMode {
    /// How many references the mode takes.
    pub fn references(self) -> usize {
        match self {
            Self::Reference => 1,
            Self::Faces | Self::Points => 2,
        }
    }
}

/// A Symmetry Check: `bodies` (explicit; bodies made or shown later are
/// not added), the plane of symmetry from `mode` and its `references`
/// (each with its occurrence from the design root, `occurrences`, when it
/// needs one), and the `tolerance` in mm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SymmetryAnalysis {
    pub bodies: Vec<BodyUid>,
    #[serde(default)]
    pub mode: SymmetryPlaneMode,
    pub references: Vec<GeomRef>,
    /// The references' occurrences in their order; left out of files when
    /// none has one.
    #[serde(default, skip_serializing_if = "no_occurrence")]
    pub occurrences: Vec<Option<OccurrencePath>>,
    #[serde(default = "default_tolerance")]
    pub tolerance: f64,
}

fn no_occurrence(occurrences: &[Option<OccurrencePath>]) -> bool {
    occurrences.iter().all(Option::is_none)
}

/// Why a tolerance (mm) is not one the check takes.
pub fn check_symmetry_tolerance(tolerance: f64) -> Result<(), String> {
    if !(tolerance > 0.0 && tolerance.is_finite()) {
        return Err(format!(
            "the tolerance must be a length greater than zero, got {tolerance}"
        ));
    }
    if tolerance < MIN_SYMMETRY_TOLERANCE {
        return Err(format!(
            "the tolerance must be at least {MIN_SYMMETRY_TOLERANCE} mm: finer distances cannot be told apart, got {tolerance}"
        ));
    }
    Ok(())
}

impl SymmetryAnalysis {
    /// Why the settings cannot be kept, if they cannot (not the geometry).
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.bodies.is_empty() {
            return Err("the symmetry check needs a solid body".to_owned());
        }
        if self
            .bodies
            .iter()
            .enumerate()
            .any(|(i, body)| self.bodies[..i].contains(body))
        {
            return Err("the symmetry check lists a body more than once".to_owned());
        }
        let wanted = self.mode.references();
        if self.references.len() != wanted {
            return Err(match self.mode {
                SymmetryPlaneMode::Reference => {
                    "the plane of symmetry needs one plane or planar face"
                }
                SymmetryPlaneMode::Faces => "the plane of symmetry needs two planar faces",
                SymmetryPlaneMode::Points => "the plane of symmetry needs two points",
            }
            .to_owned());
        }
        if self.occurrences.len() > wanted {
            return Err("the symmetry check has more occurrences than references".to_owned());
        }
        match self.mode {
            SymmetryPlaneMode::Reference => {}
            SymmetryPlaneMode::Faces => {
                if let Some(other) = self
                    .references
                    .iter()
                    .find(|r| !matches!(r, GeomRef::Face { .. }))
                {
                    return Err(other.error(|what| format!("{what} is not a planar face")));
                }
            }
            SymmetryPlaneMode::Points => {
                if let Some(other) = self.references.iter().find(|r| {
                    !matches!(
                        r,
                        GeomRef::Vertex { .. }
                            | GeomRef::SketchPoint { .. }
                            | GeomRef::Datum(_)
                            | GeomRef::Origin(_)
                            | GeomRef::FixedPoint(_)
                    )
                }) {
                    return Err(other.error(|what| {
                        format!("{what} is not a vertex, a construction point or a sketch point")
                    }));
                }
            }
        }
        check_symmetry_tolerance(self.tolerance)
    }

    fn occurrence(&self, i: usize) -> Option<&OccurrencePath> {
        self.occurrences.get(i).and_then(Option::as_ref)
    }
}

/// A plane of symmetry in the design's coordinates: a point on it and its
/// unit normal, the largest coordinate of which is positive.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SymmetryPlane {
    pub origin: Vec3,
    pub normal: Vec3,
}

impl SymmetryPlane {
    /// The plane through `origin` with `normal` (any length), the normal
    /// turned to its canonical side; None for a zero normal.
    fn new(origin: Vec3, normal: Vec3) -> Option<Self> {
        let unit = mitcad_vec3::unit(normal)?;
        let largest = unit
            .iter()
            .copied()
            .max_by(|a, b| a.abs().total_cmp(&b.abs()))
            .unwrap_or(0.0);
        let sign = if largest < 0.0 { -1.0 } else { 1.0 };
        // No -0 in the normal.
        let normal = unit.map(|c| if c == 0.0 { 0.0 } else { c * sign });
        Some(Self { origin, normal })
    }

    /// The plane in a body's own coordinates when the body is placed by
    /// `placement`.
    fn in_body(&self, placement: &Transform) -> Option<Self> {
        let back = crate::assembly::inverse(placement);
        Some(Self {
            origin: back.apply_point(self.origin),
            normal: mitcad_vec3::unit(back.apply_vector(self.normal))?,
        })
    }

    pub fn json(&self) -> Value {
        json!({"origin": self.origin, "normal": self.normal})
    }
}

/// The print cache's tag of a body's classes.
const SYMMETRY_TAG: &str = "symmetry-classes-v1";

impl<K: Kernel> Document<K> {
    /// A symmetry check's plane at the marker, or why its bodies or its
    /// references are not there or give no plane (mitcad#3867).
    pub fn symmetry_plane(&self, def: &SymmetryAnalysis) -> Result<SymmetryPlane, String> {
        def.check()?;
        for body in &def.bodies {
            let Some(shape) = self.body_shape(*body) else {
                return Err(format!("body {body} does not exist at the timeline marker"));
            };
            // A kernel that cannot tell leaves the body to the check.
            if self
                .kernel()
                .body_kind(shape)
                .is_ok_and(|kind| kind != crate::exchange::BodyKind::Solid)
            {
                return Err(format!(
                    "body {body} is not a solid: the symmetry check checks solid bodies"
                ));
            }
        }
        match def.mode {
            SymmetryPlaneMode::Reference => {
                let plane = self
                    .analysis_plane(&def.references[0], def.occurrence(0))
                    .map_err(|e| format!("the plane of symmetry: {e}"))?;
                SymmetryPlane::new(plane.origin, plane.normal())
                    .ok_or_else(|| "the plane of symmetry has no normal".to_owned())
            }
            SymmetryPlaneMode::Faces => {
                let (first, n1) = self
                    .symmetry_face(&def.references[0], def.occurrence(0))
                    .map_err(|e| format!("the first face: {e}"))?;
                let (second, n2) = self
                    .symmetry_face(&def.references[1], def.occurrence(1))
                    .map_err(|e| format!("the second face: {e}"))?;
                if mitcad_vec3::norm(mitcad_vec3::cross(n1, n2)) > ANGULAR {
                    return Err(
                        "the two faces are not parallel: they give no plane of symmetry".to_owned(),
                    );
                }
                let n2 = if mitcad_vec3::dot(n1, n2) < 0.0 {
                    mitcad_vec3::scale(n2, -1.0)
                } else {
                    n2
                };
                let middle = mitcad_vec3::scale(mitcad_vec3::add(first, second), 0.5);
                SymmetryPlane::new(middle, mitcad_vec3::add(n1, n2))
                    .ok_or_else(|| "the two faces give no plane of symmetry".to_owned())
            }
            SymmetryPlaneMode::Points => {
                let first = self
                    .symmetry_point(&def.references[0], def.occurrence(0))
                    .map_err(|e| format!("the first point: {e}"))?;
                let second = self
                    .symmetry_point(&def.references[1], def.occurrence(1))
                    .map_err(|e| format!("the second point: {e}"))?;
                let along = mitcad_vec3::sub(second, first);
                let apart = mitcad_vec3::norm(along);
                if apart.is_nan() || apart <= LINEAR {
                    return Err(
                        "the two points are at the same place: they give no plane of symmetry"
                            .to_owned(),
                    );
                }
                let middle = mitcad_vec3::scale(mitcad_vec3::add(first, second), 0.5);
                SymmetryPlane::new(middle, along)
                    .ok_or_else(|| "the two points give no plane of symmetry".to_owned())
            }
        }
    }

    /// A planar face's area centroid and unit normal in the design's
    /// coordinates, through its occurrence as [`Self::analysis_plane`].
    fn symmetry_face(
        &self,
        reference: &GeomRef,
        occurrence: Option<&OccurrencePath>,
    ) -> Result<(Vec3, Vec3), String> {
        if !matches!(reference, GeomRef::Face { .. }) {
            return Err(reference.error(|what| format!("{what} is not a planar face")));
        }
        let plane = self.resolve_plane(reference)?;
        let centroid =
            crate::features::geom_ref::resolve_face_centroid(&mut self.resolver(), reference)?;
        let path = self.analysis_occurrence(reference, occurrence, "face")?;
        let transform = self.path_transform(&path.0);
        let normal = mitcad_vec3::unit(transform.apply_vector(plane.normal()))
            .ok_or_else(|| "the face has no normal".to_owned())?;
        Ok((transform.apply_point(centroid), normal))
    }

    /// A point reference in the design's coordinates, through its
    /// occurrence.
    fn symmetry_point(
        &self,
        reference: &GeomRef,
        occurrence: Option<&OccurrencePath>,
    ) -> Result<Vec3, String> {
        let point = self.resolve_point(reference)?;
        let path = self.analysis_occurrence(reference, occurrence, "point")?;
        Ok(self.path_transform(&path.0).apply_point(point))
    }

    /// The print cache's key of a body's classes.
    fn symmetry_key(
        &self,
        body: BodyUid,
        placement: &Transform,
        plane: &SymmetryPlane,
        tolerance: f64,
    ) -> u128 {
        let mut fp = Fingerprint::new(SYMMETRY_TAG);
        fp.str(&body.to_string())
            .u128(self.body_version(body).unwrap_or_default());
        for value in placement
            .linear
            .iter()
            .flatten()
            .chain(&placement.translation)
        {
            fp.f64(*value);
        }
        for value in plane.origin.iter().chain(&plane.normal) {
            fp.f64(*value);
        }
        fp.f64(tolerance);
        fp.finish()
    }

    /// A body's faces by their classes about the plane (design
    /// coordinates), the body placed by `placement`, kept in the print
    /// cache: the faces' indices and classes, or why the kernel could not
    /// class them, in words.
    pub fn symmetry_classes(
        &self,
        body: BodyUid,
        placement: &Transform,
        plane: &SymmetryPlane,
        tolerance: f64,
    ) -> Result<Vec<FaceSymmetry>, String> {
        let key = self.symmetry_key(body, placement, plane, tolerance);
        let kept = match self.print_cache().result(key) {
            Some(kept) => kept,
            None => {
                let shape = self
                    .body_shape(body)
                    .ok_or_else(|| format!("body {body} does not exist at the timeline marker"))?;
                let value = match plane.in_body(placement) {
                    None => {
                        json!({"error": "the body's placement turns the plane of symmetry into none"})
                    }
                    Some(local) => match self.kernel().symmetry_faces(
                        shape,
                        local.origin,
                        local.normal,
                        tolerance,
                    ) {
                        Ok(faces) => json!({
                            "faces": faces
                                .iter()
                                .map(|f| json!([f.face, f.class.name()]))
                                .collect::<Vec<_>>(),
                        }),
                        // A cancelled run is not kept, nor one out of memory.
                        Err(error)
                            if self.monitor().is_some_and(|m| m.is_cancelled())
                                || KernelError::is_out_of_memory(&error.to_string()) =>
                        {
                            return Err(error.to_string());
                        }
                        Err(error) => json!({"error": error.to_string()}),
                    },
                };
                let value = Arc::new(value);
                self.print_cache().keep_result(key, Arc::clone(&value));
                value
            }
        };
        symmetry_faces_of(&kept)
    }

    /// Why a symmetry check is red at the marker, beyond its inputs: a
    /// computation of one of its bodies that failed, as kept in the print
    /// cache (none when it has not been computed yet).
    pub fn symmetry_failure(
        &self,
        def: &SymmetryAnalysis,
        plane: &SymmetryPlane,
    ) -> Option<String> {
        let placements = self.print_placements(&def.bodies);
        def.bodies
            .iter()
            .zip(&placements)
            .find_map(|(body, placement)| {
                let key = self.symmetry_key(*body, placement, plane, def.tolerance);
                let kept = self.print_cache().result(key)?;
                kept["error"]
                    .as_str()
                    .map(|error| format!("{}: {error}", self.body_name(*body)))
            })
    }
}

/// The classes kept in the print cache, or the error kept.
fn symmetry_faces_of(kept: &Value) -> Result<Vec<FaceSymmetry>, String> {
    if let Some(error) = kept["error"].as_str() {
        return Err(error.to_owned());
    }
    kept["faces"]
        .as_array()
        .map(|faces| {
            faces
                .iter()
                .filter_map(|f| {
                    let face = usize::try_from(f[0].as_u64()?).ok()?;
                    let class = match f[1].as_str()? {
                        "symmetric" => SymmetryClass::Symmetric,
                        "asymmetric" => SymmetryClass::Asymmetric,
                        _ => SymmetryClass::Unique,
                    };
                    Some(FaceSymmetry { face, class })
                })
                .collect()
        })
        .ok_or_else(|| "the symmetry check found no faces".to_owned())
}
