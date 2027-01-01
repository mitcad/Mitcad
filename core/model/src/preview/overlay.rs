// SPDX-License-Identifier: MIT
//! `model_render`'s overlay (mitcad#1488): what an analysis finds, worked
//! out with Print Analysis' functions (`crate::print_analysis`) on the
//! mesh Print Analysis meshes a body with (the 3MF export's default
//! tolerance, shared with its queries through the print cache), and drawn
//! as those very triangles over the bodies, so that the picture and the
//! numbers agree.
//!
//! - **overhang**: `print_analysis::overhangs`, printed with `up` upward
//!   when given, else on the body's print bed face, else with +Z up; the
//!   summary per body is `print_overhangs`' for the same direction (the
//!   placement Print Analysis prints the body from).
//! - **thickness**: `print_analysis::thickness`, its thin pieces; the
//!   summary is `print_thickness`' (and the result is the one that query
//!   keeps, so asking both computes once).
//! - **draft**: the triangles whose normals are within the minimum draft
//!   angle of square to the pull direction, either way
//!   ([`print_analysis::drafts`]'s under class, mitcad#2166).
//! - **thickness_analysis** (mitcad#2639): every face on Thickness
//!   Analysis' colour scale, from `print_analysis::thickness_map` (the walls
//!   `thickness_analysis` keeps), the walls over the maximum and the thin
//!   pieces in their own colours.
//! - **failed**: every triangle of the bodies the failed features read
//!   (else the bodies of the features they name), as the failures left
//!   them: a failed feature changes nothing, so they show what it did not
//!   do.
//!
//! Each body placed more than once is analysed where each placement puts
//! it (the walls once, moved to each placement). Nothing here changes the
//! document.

use std::borrow::Cow;
use std::collections::BTreeSet;
use std::sync::Arc;

use mitcad_preview::overlay::{Overlay, OverlayKind, OverlayMesh, color_text};
// Thickness Analysis' colours (mitcad#2639).
use mitcad_preview::overlay::{THICK_COLOR, THICKNESS_BANDS, THICKNESS_SCALE, thickness_color};
use mitcad_vec3::{Vec3, cross, norm, scale, sub, unit};
use serde_json::{Value, json};

use super::{display_deviation, invalid};
use crate::FeatureStatus;
use crate::document::{
    Document, InstanceView, ModelError, check_minimum_wall, check_overhang_angle,
};
// Thickness Analysis (mitcad#2639).
use crate::document::{ThicknessAnalysis, ThicknessScale, check_thickness_limits};
use crate::exchange::{FacedTriangleMesh, MeshTolerance, Refinement, TriangleMesh};
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::print_analysis::{
    self, Bed, ExactFaces, ThicknessMap, WallError, drafts, settled_at_maximum,
};
use crate::recompute::Read;
use crate::transform::Transform;

/// How far (mm) the triangles lie off the surface, as the 3D view lifts
/// Print Analysis' (the thin walls' over the overhangs'), besides the
/// picture's own mesh deviation of the body.
const OVERHANG_LIFT: f64 = 0.05;
const THIN_LIFT: f64 = 0.08;
const DRAFT_LIFT: f64 = 0.05;
const FAILED_LIFT: f64 = 0.05;

/// Printed with +Z up.
const DOWN: Vec3 = [0.0, 0.0, -1.0];

/// A body an overlay is worked out for.
struct Analysed {
    name: String,
    version: u128,
    /// Where Print Analysis prints it from.
    placement: Transform,
    /// Its mesh in its own coordinates, with each triangle's face.
    mesh: Arc<FacedTriangleMesh>,
    /// The picture's mesh deviation of it (mm).
    deviation: f64,
}

/// What an overlay draws and its summary.
type Drawn = (Vec<OverlayMesh>, Value);

/// The mesh tolerance of Print Analysis: the 3MF export's default.
fn print_tolerance() -> MeshTolerance {
    Refinement::default().tolerance()
}

fn corners(mesh: &TriangleMesh, triangle: usize) -> [Vec3; 3] {
    mesh.triangles[triangle].map(|i| mesh.vertices[i as usize])
}

fn area_of(p: &[Vec3; 3]) -> f64 {
    norm(cross(sub(p[1], p[0]), sub(p[2], p[0]))) / 2.0
}

fn share(part: f64, whole: f64) -> f64 {
    if whole > 0.0 { part / whole } else { 0.0 }
}

/// A piece as the print cache keeps it: 9 numbers.
fn piece_of(value: &Value) -> Option<[Vec3; 3]> {
    let n: Vec<f64> = value.as_array()?.iter().filter_map(Value::as_f64).collect();
    match n.as_slice() {
        [a0, a1, a2, b0, b1, b2, c0, c1, c2] => {
            Some([[*a0, *a1, *a2], [*b0, *b1, *b2], [*c0, *c1, *c2]])
        }
        _ => None,
    }
}

/// The inverse of an affine map; None when it has none.
fn inverse(t: &Transform) -> Option<Transform> {
    let m = t.linear;
    let det = t.determinant();
    if !det.is_finite() || det == 0.0 {
        return None;
    }
    // The inverse's columns are the cofactor rows over the determinant.
    let cofactors = [cross(m[1], m[2]), cross(m[2], m[0]), cross(m[0], m[1])];
    let linear: [[f64; 3]; 3] =
        std::array::from_fn(|r| std::array::from_fn(|c| cofactors[c][r] / det));
    let mut map = Transform {
        linear,
        translation: [0.0; 3],
    };
    map.translation = scale(map.apply_vector(t.translation), -1.0);
    Some(map)
}

/// The placements of a body among those drawn.
fn placements(drawn: &[&InstanceView], uid: BodyUid) -> Vec<Transform> {
    drawn
        .iter()
        .filter(|i| i.body == uid)
        .map(|i| i.transform)
        .collect()
}

impl<K: Kernel> Document<K> {
    /// The overlay over the bodies drawn (`bodies`, each once, at the
    /// placements `drawn`): its triangles, one mesh per body, and its
    /// summary for the result's `overlay`.
    pub(super) fn preview_overlay(
        &self,
        overlay: &Overlay,
        bodies: &[BodyUid],
        drawn: &[&InstanceView],
        warnings: &mut Vec<String>,
    ) -> Result<Drawn, ModelError> {
        let (meshes, mut summary) = match &overlay.kind {
            OverlayKind::Overhang { angle, up } => {
                self.overhang_overlay(overlay, *angle, *up, bodies, drawn, warnings)?
            }
            OverlayKind::Thickness { minimum } => {
                self.thickness_overlay(overlay, *minimum, bodies, drawn, warnings)?
            }
            OverlayKind::Draft { pull, angle } => {
                self.draft_overlay(overlay, *pull, *angle, bodies, drawn, warnings)?
            }
            OverlayKind::Failed => self.failed_overlay(overlay, bodies, drawn, warnings)?,
            // mitcad#2639
            OverlayKind::ThicknessAnalysis { minimum, maximum } => self
                .thickness_analysis_overlay(overlay, *minimum, *maximum, bodies, drawn, warnings)?,
        };
        summary["type"] = json!(overlay.name());
        summary["color"] = json!(color_text(overlay.color));
        Ok((meshes, summary))
    }

    /// Stops in a cancelled model job.
    fn overlay_stop(&self) -> Result<(), ModelError> {
        if self.monitor().is_some_and(|m| m.is_cancelled()) {
            Err(ModelError::Cancelled)
        } else {
            Ok(())
        }
    }

    /// A body's mesh as Print Analysis meshes it (kept in the print cache
    /// by the key its queries use), or why there is none.
    fn analysed(&self, uid: BodyUid, tolerance: &MeshTolerance) -> Result<Analysed, String> {
        let name = self.body_name(uid);
        let shape = self
            .body_shape(uid)
            .ok_or_else(|| format!("body {uid} does not exist at the timeline marker"))?;
        let version = self.body_version(uid).unwrap_or_default();
        let key = print_analysis::mesh_key(uid, version, tolerance);
        let mesh = match self.print_cache().mesh(key) {
            Some(mesh) => mesh,
            None => {
                let mesh = self
                    .kernel()
                    .triangle_mesh_faces(shape, tolerance)
                    .map_err(|e| format!("{name}: {e}"))?;
                let mesh = Arc::new(mesh);
                self.print_cache().keep_mesh(key, Arc::clone(&mesh));
                mesh
            }
        };
        let diagonal = match self.kernel().bounding_box(shape) {
            Ok(Some(b)) => norm(sub(b.max, b.min)),
            _ => 0.0,
        };
        let placement = self
            .print_placements(&[uid])
            .into_iter()
            .next()
            .unwrap_or(Transform::IDENTITY);
        Ok(Analysed {
            name,
            version,
            placement,
            mesh,
            deviation: display_deviation(diagonal),
        })
    }

    /// The body, or its entry in the summary and a warning when it cannot
    /// be analysed.
    fn analysed_or_noted(
        &self,
        uid: BodyUid,
        tolerance: &MeshTolerance,
        results: &mut Vec<Value>,
        warnings: &mut Vec<String>,
    ) -> Option<Analysed> {
        match self.analysed(uid, tolerance) {
            Ok(body) => Some(body),
            Err(error) => {
                self.note_left_out(uid, &error, results, warnings);
                None
            }
        }
    }

    /// Why the overlay has no such body: its entry in the summary and a
    /// warning.
    fn note_left_out(
        &self,
        uid: BodyUid,
        error: &str,
        results: &mut Vec<Value>,
        warnings: &mut Vec<String>,
    ) {
        let name = self.body_name(uid);
        warnings.push(format!("the overlay leaves out {name} ({uid}): {error}"));
        results.push(json!({"body": uid, "name": name, "error": error}));
    }

    /// The exact faces behind a body's mesh, for its walls (mitcad#8036).
    fn exact_faces<'a>(
        &self,
        uid: BodyUid,
        body: &'a Analysed,
        tolerance: &MeshTolerance,
    ) -> Result<ExactFaces<'a>, WallError> {
        let shape = self.body_shape(uid).ok_or_else(|| {
            WallError::Unmeasured(format!("body {uid} does not exist at the timeline marker"))
        })?;
        Ok(ExactFaces::of(
            self.kernel(),
            shape,
            &body.mesh,
            tolerance.deviation,
            &body.placement,
            false,
        )?)
    }

    fn overhang_overlay(
        &self,
        overlay: &Overlay,
        angle: Option<f64>,
        up: Option<Vec3>,
        bodies: &[BodyUid],
        drawn: &[&InstanceView],
        warnings: &mut Vec<String>,
    ) -> Result<Drawn, ModelError> {
        let angle = angle.unwrap_or(print_analysis::DEFAULT_ANGLE);
        check_overhang_angle(angle).map_err(ModelError::Invalid)?;
        let given = match up {
            Some(up) => Some(
                unit(scale(up, -1.0))
                    .ok_or_else(|| invalid("overlay.up must be a nonzero direction"))?,
            ),
            None => None,
        };
        let tolerance = print_tolerance();
        // Faces within the mesh's deviation of the bed lie on it, as
        // print_overhangs has it.
        let on_bed = tolerance.deviation.max(1e-6);
        let mut meshes = Vec::new();
        let mut results = Vec::new();
        let (mut area, mut overhang_area) = (0.0, 0.0);
        for &uid in bodies {
            self.overlay_stop()?;
            let Some(body) = self.analysed_or_noted(uid, &tolerance, &mut results, warnings) else {
                continue;
            };
            // Up given, else the body's print orientation (its print bed
            // face, or its direction, mitcad#2910), else +Z up.
            let bed_face = match given {
                Some(_) => None,
                None => match self.print_bed_down(uid) {
                    Some(Ok(bed)) => Some(bed),
                    Some(Err(reason)) => {
                        warnings.push(format!(
                            "{} ({uid}) is printed with +Z up: its print bed face is not used ({reason})",
                            body.name
                        ));
                        None
                    }
                    None => None,
                },
            };
            let orient = |t: &Transform| -> (Vec3, Bed) {
                match (given, &bed_face) {
                    (Some(down), _) => (down, Bed::Lowest),
                    (None, Some(bed)) => (
                        unit(t.apply_vector(bed.down)).unwrap_or(DOWN),
                        // A direction lies on its lowest point.
                        bed.through
                            .map_or(Bed::Lowest, |point| Bed::Through(t.apply_point(point))),
                    ),
                    (None, None) => (DOWN, Bed::Lowest),
                }
            };
            // Where Print Analysis prints it from: its numbers.
            let printed = print_analysis::placed(&body.mesh.mesh, &body.placement);
            let (down, bed) = orient(&body.placement);
            let found = print_analysis::overhangs(&printed, down, angle, bed, on_bed);
            area += found.area;
            overhang_area += found.overhang_area;
            results.push(json!({
                "body": uid,
                "name": body.name,
                "down": down,
                "bed_face": bed_face.is_some(),
                "area": found.area,
                "overhang_area": found.overhang_area,
                "share": found.share(),
                "triangles": found.triangles.len(),
            }));
            // Where each placement drawn puts it.
            let mut triangles = Vec::new();
            for t in placements(drawn, uid) {
                if t == body.placement {
                    triangles.extend(found.triangles.iter().map(|&i| corners(&printed, i)));
                } else {
                    let placed = print_analysis::placed(&body.mesh.mesh, &t);
                    let (down, bed) = orient(&t);
                    let here = print_analysis::overhangs(&placed, down, angle, bed, on_bed);
                    triangles.extend(here.triangles.iter().map(|&i| corners(&placed, i)));
                }
            }
            meshes.push(OverlayMesh {
                triangles,
                color: overlay.color,
                lift: OVERHANG_LIFT + body.deviation,
            });
        }
        let summary = json!({
            "angle": angle,
            "up": up,
            "bodies": results,
            "area": area,
            "overhang_area": overhang_area,
            "share": share(overhang_area, area),
        });
        Ok((meshes, summary))
    }

    fn thickness_overlay(
        &self,
        overlay: &Overlay,
        minimum: Option<f64>,
        bodies: &[BodyUid],
        drawn: &[&InstanceView],
        warnings: &mut Vec<String>,
    ) -> Result<Drawn, ModelError> {
        let minimum = minimum.unwrap_or(print_analysis::DEFAULT_MINIMUM);
        check_minimum_wall(minimum).map_err(ModelError::Invalid)?;
        let tolerance = print_tolerance();
        let settings = json!({"minimum": minimum});
        let monitor = self.monitor().cloned();
        let cancelled = move || monitor.as_ref().is_some_and(|m| m.is_cancelled());
        let mut meshes = Vec::new();
        let mut results = Vec::new();
        let mut thinnest: Option<(f64, Value)> = None;
        let (mut regions, mut thin_triangles, mut thin_area) = (0u64, 0usize, 0.0);
        for &uid in bodies {
            self.overlay_stop()?;
            let Some(body) = self.analysed_or_noted(uid, &tolerance, &mut results, warnings) else {
                continue;
            };
            // print_thickness' result for the body, computed once for both.
            let key = print_analysis::result_key(
                print_analysis::THICKNESS_TAG,
                uid,
                body.version,
                &body.placement,
                &tolerance,
                &settings,
            );
            let value = match self.print_cache().result(key) {
                Some(value) => value,
                None => {
                    let printed = print_analysis::placed(&body.mesh.mesh, &body.placement);
                    let found = self.exact_faces(uid, &body, &tolerance).and_then(|exact| {
                        print_analysis::thickness_on(&printed, minimum, Some(&exact), &cancelled)
                    });
                    let found = match found {
                        Ok(found) => found,
                        Err(WallError::Cancelled) => return Err(ModelError::Cancelled),
                        Err(WallError::Unmeasured(error)) => {
                            self.note_left_out(uid, &error, &mut results, warnings);
                            continue;
                        }
                    };
                    let value = Arc::new(print_analysis::thickness_value(&found));
                    self.print_cache().keep_result(key, Arc::clone(&value));
                    value
                }
            };
            let pieces: Vec<[Vec3; 3]> = value["triangles"]
                .as_array()
                .map(|list| list.iter().filter_map(piece_of).collect())
                .unwrap_or_default();
            let area: f64 = pieces.iter().map(area_of).sum();
            if let Some(wall) = value["thinnest"].as_f64()
                && thinnest.as_ref().is_none_or(|(best, _)| wall < *best)
            {
                thinnest = Some((wall, value["at"].clone()));
            }
            regions += value["regions"].as_u64().unwrap_or_default();
            thin_triangles += pieces.len();
            thin_area += area;
            results.push(json!({
                "body": uid,
                "name": body.name,
                "thinnest": value["thinnest"],
                "at": value["at"],
                "to": value["to"],
                "regions": value["regions"],
                "thin_triangles": pieces.len(),
                "thin_area": area,
            }));
            // The pieces where each placement drawn puts them.
            let mut triangles = Vec::new();
            for t in placements(drawn, uid) {
                if t == body.placement {
                    triangles.extend_from_slice(&pieces);
                } else if let Some(back) = inverse(&body.placement) {
                    let map = t.after(&back);
                    triangles.extend(pieces.iter().map(|p| p.map(|c| map.apply_point(c))));
                }
            }
            meshes.push(OverlayMesh {
                triangles,
                color: overlay.color,
                lift: THIN_LIFT + body.deviation,
            });
        }
        let (wall, at) = match thinnest {
            Some((wall, at)) => (json!(wall), at),
            None => (Value::Null, Value::Null),
        };
        let summary = json!({
            "minimum": minimum,
            "bodies": results,
            "thinnest": wall,
            "at": at,
            "regions": regions,
            "thin_triangles": thin_triangles,
            "thin_area": thin_area,
        });
        Ok((meshes, summary))
    }

    fn draft_overlay(
        &self,
        overlay: &Overlay,
        pull: Vec3,
        angle: f64,
        bodies: &[BodyUid],
        drawn: &[&InstanceView],
        warnings: &mut Vec<String>,
    ) -> Result<Drawn, ModelError> {
        let pull = unit(pull).ok_or_else(|| invalid("overlay.pull must be a nonzero direction"))?;
        let tolerance = print_tolerance();
        let mut meshes = Vec::new();
        let mut results = Vec::new();
        let (mut area, mut under_area) = (0.0, 0.0);
        let (mut positive_area, mut negative_area) = (0.0, 0.0);
        for &uid in bodies {
            self.overlay_stop()?;
            let Some(body) = self.analysed_or_noted(uid, &tolerance, &mut results, warnings) else {
                continue;
            };
            let printed = print_analysis::placed(&body.mesh.mesh, &body.placement);
            let found = drafts(&printed, pull, angle);
            area += found.area;
            under_area += found.under_area;
            positive_area += found.positive_area;
            negative_area += found.negative_area;
            // The other two classes of Draft Analysis (mitcad#2166) in
            // numbers; the overlay draws the faces that need more draft.
            results.push(json!({
                "body": uid,
                "name": body.name,
                "area": found.area,
                "under_area": found.under_area,
                "share": share(found.under_area, found.area),
                "triangles": found.under.len(),
                "positive_area": found.positive_area,
                "negative_area": found.negative_area,
            }));
            let mut triangles = Vec::new();
            for t in placements(drawn, uid) {
                if t == body.placement {
                    triangles.extend(found.under.iter().map(|&i| corners(&printed, i)));
                } else {
                    let placed = print_analysis::placed(&body.mesh.mesh, &t);
                    let here = drafts(&placed, pull, angle);
                    triangles.extend(here.under.iter().map(|&i| corners(&placed, i)));
                }
            }
            meshes.push(OverlayMesh {
                triangles,
                color: overlay.color,
                lift: DRAFT_LIFT + body.deviation,
            });
        }
        let summary = json!({
            "pull": pull,
            "angle": angle,
            "bodies": results,
            "area": area,
            "under_area": under_area,
            "share": share(under_area, area),
            "positive_area": positive_area,
            "negative_area": negative_area,
        });
        Ok((meshes, summary))
    }

    /// The failed features before the marker with the bodies they read
    /// that are there (else those of the features they name, and their
    /// own), in timeline order.
    fn failed_feature_reads(&self) -> Vec<(Value, BTreeSet<BodyUid>)> {
        let existing: BTreeSet<BodyUid> = self.bodies().iter().map(|b| b.uid).collect();
        let mut failed = Vec::new();
        for entry in self.features() {
            let Some(FeatureStatus::Failed(message)) = self.status(entry.uid) else {
                continue;
            };
            let mut read: BTreeSet<BodyUid> = BTreeSet::new();
            if let Some(output) = self
                .feature_result(entry.uid)
                .and_then(|r| r.output.as_ref())
            {
                for item in &output.reads {
                    if let Read::Body(uid, _) | Read::BodyIn(_, uid, _) = item {
                        read.insert(*uid);
                    }
                }
            }
            if read.is_empty() {
                let named = entry.def.info().references().features;
                read.extend(existing.iter().filter(|b| named.contains(&b.feature)));
            }
            read.extend(existing.iter().filter(|b| b.feature == entry.uid));
            read.retain(|b| existing.contains(b));
            let listed: Vec<BodyUid> = read.iter().copied().collect();
            failed.push((
                json!({"feature": entry.uid, "name": entry.name, "error": message.agent_text(),
                       "bodies": listed}),
                read,
            ));
        }
        failed
    }

    fn failed_overlay(
        &self,
        overlay: &Overlay,
        bodies: &[BodyUid],
        drawn: &[&InstanceView],
        warnings: &mut Vec<String>,
    ) -> Result<Drawn, ModelError> {
        let failed = self.failed_feature_reads();
        let marked: BTreeSet<BodyUid> = failed.iter().flat_map(|(_, read)| read).copied().collect();
        let tolerance = print_tolerance();
        let mut meshes = Vec::new();
        let mut results = Vec::new();
        let mut shown = Vec::new();
        for &uid in bodies.iter().filter(|b| marked.contains(*b)) {
            self.overlay_stop()?;
            let Some(body) = self.analysed_or_noted(uid, &tolerance, &mut results, warnings) else {
                continue;
            };
            let mut triangles = Vec::new();
            for t in placements(drawn, uid) {
                let placed = print_analysis::placed(&body.mesh.mesh, &t);
                triangles.extend((0..placed.triangles.len()).map(|i| corners(&placed, i)));
            }
            meshes.push(OverlayMesh {
                triangles,
                color: overlay.color,
                lift: FAILED_LIFT + body.deviation,
            });
            shown.push(uid);
        }
        let hidden: Vec<BodyUid> = marked
            .iter()
            .filter(|b| !shown.contains(*b))
            .copied()
            .collect();
        let features: Vec<Value> = failed.into_iter().map(|(value, _)| value).collect();
        let summary = json!({
            "features": features,
            "bodies": shown,
            "not_drawn": hidden,
            "errors": results,
        });
        Ok((meshes, summary))
    }

    /// Thickness Analysis' colours (mitcad#2639): every face on the scale
    /// from the thinnest wall found to the thickest, in
    /// [`THICKNESS_BANDS`] bands, the walls over the maximum in
    /// [`THICK_COLOR`] and the thin pieces in the overlay's colour over
    /// them; the limits left out are the Plastic Rules', as
    /// `thickness_analysis` has them, and the walls are the ones that query
    /// keeps (`PrintCache::map`).
    fn thickness_analysis_overlay(
        &self,
        overlay: &Overlay,
        minimum: Option<f64>,
        maximum: Option<f64>,
        bodies: &[BodyUid],
        drawn: &[&InstanceView],
        warnings: &mut Vec<String>,
    ) -> Result<Drawn, ModelError> {
        check_thickness_limits(minimum, maximum).map_err(ModelError::Invalid)?;
        let def = ThicknessAnalysis {
            bodies: bodies.to_vec(),
            minimum,
            maximum,
            rules: true,
            scale: ThicknessScale::Found,
        };
        let limits = self.thickness_limits(&def);
        check_minimum_wall(limits.minimum).map_err(ModelError::Invalid)?;
        let tolerance = print_tolerance();
        let settings = json!({"minimum": limits.minimum});
        let monitor = self.monitor().cloned();
        let cancelled = move || monitor.as_ref().is_some_and(|m| m.is_cancelled());
        let mut results = Vec::new();
        // Each body with its walls, where Print Analysis analyses it.
        let mut maps: Vec<(BodyUid, Analysed, Arc<ThicknessMap>, TriangleMesh)> = Vec::new();
        for &uid in bodies {
            self.overlay_stop()?;
            let Some(body) = self.analysed_or_noted(uid, &tolerance, &mut results, warnings) else {
                continue;
            };
            let printed = print_analysis::placed(&body.mesh.mesh, &body.placement);
            let key = print_analysis::result_key(
                print_analysis::THICKNESS_MAP_TAG,
                uid,
                body.version,
                &body.placement,
                &tolerance,
                &settings,
            );
            let walls = || -> Result<Arc<ThicknessMap>, WallError> {
                let exact = self.exact_faces(uid, &body, &tolerance)?;
                let map = match self.print_cache().map(key) {
                    Some(map) => map,
                    None => {
                        let map = Arc::new(print_analysis::thickness_map_on(
                            &printed,
                            limits.minimum,
                            Some(&exact),
                            false,
                            &cancelled,
                        )?);
                        self.print_cache().keep_map(key, Arc::clone(&map));
                        map
                    }
                };
                let Some(maximum) = limits.maximum else {
                    return Ok(map);
                };
                let settled = match settled_at_maximum(&map, maximum, &exact, &cancelled)? {
                    Cow::Borrowed(_) => None,
                    Cow::Owned(settled) => Some(Arc::new(settled)),
                };
                Ok(settled.unwrap_or(map))
            };
            let map = match walls() {
                Ok(map) => map,
                Err(WallError::Cancelled) => return Err(ModelError::Cancelled),
                Err(WallError::Unmeasured(error)) => {
                    self.note_left_out(uid, &error, &mut results, warnings);
                    continue;
                }
            };
            maps.push((uid, body, map, printed));
        }
        // The scale's ends: the thinnest and the thickest wall of them all.
        let walls = || {
            maps.iter()
                .flat_map(|(_, _, map, _)| map.pieces.iter().filter_map(|p| p.ray))
                .map(|ray| ray.distance)
        };
        let low = walls().fold(f64::INFINITY, f64::min);
        let high = walls().fold(f64::NEG_INFINITY, f64::max);
        let band_of = |wall: f64| -> usize {
            let share = if high > low {
                (wall - low) / (high - low)
            } else {
                0.0
            };
            ((share * THICKNESS_BANDS as f64) as usize).min(THICKNESS_BANDS - 1)
        };
        let over = |wall: f64| limits.maximum.is_some_and(|m| wall > m + 1e-6);
        let mut meshes = Vec::new();
        let (mut thin_area, mut thick_area) = (0.0, 0.0);
        let (mut thin_regions, mut thick_regions) = (0, 0);
        for (uid, body, map, printed) in &maps {
            let found = &map.thickness;
            let thick = limits
                .maximum
                .map(|m| print_analysis::thick_walls(printed, map, m));
            thin_area += found.thin_area();
            thin_regions += found.regions;
            thick_area += thick.map_or(0.0, |t| t.area);
            thick_regions += thick.map_or(0, |t| t.regions);
            results.push(json!({
                "body": uid,
                "name": body.name,
                "thinnest": found.thinnest,
                "thinnest_at": found.at,
                "thickest": map.thickest.map(|r| r.distance),
                "thickest_at": map.thickest.map(|r| r.from),
                "thin_area": found.thin_area(),
                "thin_regions": found.regions,
                "thick_area": thick.map_or(0.0, |t| t.area),
                "thick_regions": thick.map_or(0, |t| t.regions),
                "pieces": map.pieces.len(),
            }));
            // Each colour's pieces where each placement drawn puts them.
            let mut bands: Vec<Vec<[Vec3; 3]>> = vec![Vec::new(); THICKNESS_BANDS + 1];
            let mut thin = Vec::new();
            let back = inverse(&body.placement);
            for t in placements(drawn, *uid) {
                let moved = |p: &[Vec3; 3]| -> Option<[Vec3; 3]> {
                    if t == body.placement {
                        Some(*p)
                    } else {
                        let to = t.after(back.as_ref()?);
                        Some(p.map(|c| to.apply_point(c)))
                    }
                };
                for piece in &map.pieces {
                    let Some(ray) = piece.ray else { continue };
                    let band = if over(ray.distance) {
                        THICKNESS_BANDS
                    } else {
                        band_of(ray.distance)
                    };
                    bands[band].extend(moved(&piece.corners));
                }
                for piece in &found.pieces {
                    thin.extend(moved(piece));
                }
            }
            for (band, triangles) in bands.into_iter().enumerate() {
                if triangles.is_empty() {
                    continue;
                }
                let color = if band == THICKNESS_BANDS {
                    THICK_COLOR
                } else {
                    thickness_color((band as f64 + 0.5) / THICKNESS_BANDS as f64)
                };
                meshes.push(OverlayMesh {
                    triangles,
                    color,
                    lift: DRAFT_LIFT + body.deviation,
                });
            }
            meshes.push(OverlayMesh {
                triangles: thin,
                color: overlay.color,
                lift: THIN_LIFT + body.deviation,
            });
        }
        let ends = |v: f64| if v.is_finite() { json!(v) } else { Value::Null };
        let scale: Vec<String> = THICKNESS_SCALE.iter().map(|c| color_text(*c)).collect();
        let summary = json!({
            "minimum": limits.minimum,
            "minimum_from": limits.minimum_from.name(),
            "maximum": limits.maximum,
            "maximum_from": limits.maximum_from.name(),
            "low": ends(low),
            "high": ends(high),
            "scale": scale,
            "thick_color": color_text(THICK_COLOR),
            "bodies": results,
            "thin_area": thin_area,
            "thin_regions": thin_regions,
            "thick_area": thick_area,
            "thick_regions": thick_regions,
        });
        Ok((meshes, summary))
    }
}
