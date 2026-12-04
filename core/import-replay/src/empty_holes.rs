// SPDX-License-Identifier: MIT
//! A hole where its body has no material (mitcad#2966).
//!
//! Most holes of a board in a reported package lie where the board's
//! imported body has no material already (in its openings): each changes
//! nothing, in the file (its history state agrees with the one before it
//! within 6.5e-5 mm) as in the replay (the hole "does not cut into any
//! participant body"). Each still took about 3 s on a board of 2 626 faces:
//! the hole evaluated against the board (1.2 s), the file's state built,
//! the material it removes searched for, the states compared; 47 s for the
//! 12 holes of one board. Before its definitions, a simple hole is checked
//! against the bodies its boolean cuts (its start face's component's):
//! points along its axis, both ways from where it starts as deep as it
//! goes, each outside the body with no face of it nearer than the radius
//! that covers the hole's slice around the point ([`axis_samples`]). The
//! balls about the points then hold the whole hole but a skin of
//! [`ALLOWANCE`] at its wall (the board's openings are the holes' own size,
//! their walls within a tenth of a micrometre of the holes' and not
//! cylinders), so it meets none of the body's material beyond that, as the
//! boolean found ("does not cut"). Where the file's history also shows no
//! change by it beyond the geometric tolerance, it is skipped at once, as
//! after its definitions failed, without evaluating them. The distances
//! come from the kernel's index of the body's faces, made once per body:
//! the board stays as it is from one such hole to the next.

use mitcad_dump::{Reference, TimelineItem, Vec3};
use mitcad_model::BodyUid;
use serde_json::{Map, Value};

use crate::Importer;
use crate::geom::{self, mm, mm3};
use crate::{trace_clock, tracing};

/// How far (mm) a hole may reach into its body's material at its wall
/// and still count as meeting none: a micrometre, far within the import's
/// geometric tolerance (the walls of a stored body's openings lie within
/// a tenth of a micrometre of the holes made in them again).
pub const ALLOWANCE: f64 = 1e-3;

/// A simple hole as the file decodes it (mm): its points, its radius and
/// how far it reaches along its axis (its depth and its tip).
#[derive(Debug, Clone, PartialEq)]
pub struct DecodedHole {
    pub points: Vec<Vec3>,
    pub radius: f64,
    pub reach: f64,
}

/// The points along a hole's axis through `start` along `direction`,
/// `reach` both ways, and the distance from the body's faces each must
/// have (outside the body) for the balls about them to hold the hole of
/// `radius` but a skin of `allowance` at its wall: each ball covers the
/// slice of radius `radius - allowance` half a step either way
/// (`√((r - a)² + (step/2)²)`), the steps short enough that this is at
/// most `radius - allowance / 2` (`step = 2 √(a (r - 3a/4))`). None for a
/// hole no wider than the allowance.
pub fn axis_samples(
    start: Vec3,
    direction: Vec3,
    reach: f64,
    radius: f64,
    allowance: f64,
) -> Option<(Vec<Vec3>, f64)> {
    if radius <= allowance || allowance <= 0.0 || reach <= 0.0 {
        return None;
    }
    let longest = 2.0 * (allowance * (radius - 0.75 * allowance)).sqrt();
    let steps = ((2.0 * reach) / longest).ceil().max(1.0) as usize;
    let step = 2.0 * reach / steps as f64;
    let points = (0..=steps)
        .map(|k| geom::add(start, geom::scale(direction, -reach + k as f64 * step)))
        .collect();
    let inner = radius - allowance;
    let needed = (inner * inner + step * step / 4.0).sqrt();
    Some((points, needed))
}

/// Whether the balls about the points hold no material: each point is
/// outside the body and no face is nearer than `needed` (a distance that
/// could not be measured holds nothing).
pub fn clear_of(distances: &[f64], inside: &[bool], needed: f64) -> bool {
    distances.len() == inside.len()
        && distances.iter().all(|d| d.is_finite() && *d >= needed)
        && inside.iter().all(|i| !i)
}

/// The decoded simple hole of a hole item, with a depth: None for another
/// kind (a counterbore, a countersink, a tapped hole, through all, up to
/// a face) or where something is not decoded.
pub fn decoded_hole(d: &Map<String, Value>) -> Option<DecodedHole> {
    let value = |v: Option<&Value>| {
        let v = v?.as_object()?.clone();
        Reference::from_map(v).parameter()?.value
    };
    if !d.get("holeType")?.as_str()?.starts_with("Simple") {
        return None;
    }
    let tapped = |key: &str| {
        d.get(key)
            .is_some_and(|v| !v.is_null() && v != &Value::Bool(false))
    };
    if tapped("tappedHoleInfo") || tapped("thread") || tapped("isTapped") || tapped("threadInfo") {
        return None;
    }
    let radius = mm(value(d.get("holeDiameter"))?) / 2.0;
    let extent = d.get("extentDefinition")?.as_object()?;
    if extent.get("_type")?.as_str()? != "DistanceExtentDefinition" {
        return None;
    }
    let depth = mm(value(extent.get("distance"))?);
    // The drill point's length past the depth (none for a flat bottom).
    let tip = match value(d.get("tipAngle")) {
        Some(a) if (a - std::f64::consts::PI).abs() < 1e-9 => 0.0,
        Some(a) if a > 0.0 && a < std::f64::consts::PI => radius / (a / 2.0).tan(),
        _ => radius / (118f64.to_radians() / 2.0).tan(),
    };
    let points: Vec<Vec3> = d
        .get("_f3d_positions")
        .and_then(|p| serde_json::from_value::<Vec<Vec3>>(p.clone()).ok())
        .filter(|p| !p.is_empty())
        .or_else(|| {
            let p: Vec3 = serde_json::from_value(d.get("position")?.clone()).ok()?;
            Some(vec![p])
        })?
        .into_iter()
        .map(mm3)
        .collect();
    (radius > 0.0 && depth > 0.0 && depth.is_finite()).then_some(DecodedHole {
        points,
        radius,
        reach: depth + tip,
    })
}

/// Whether two boxes meet.
fn boxes_meet(a: (Vec3, Vec3), b: (Vec3, Vec3)) -> bool {
    (0..3).all(|i| a.0[i] <= b.1[i] && b.0[i] <= a.1[i])
}

/// The box that holds a hole along `direction` from `point`, `reach` both
/// ways, of `radius`.
fn hole_box(point: Vec3, direction: Vec3, radius: f64, reach: f64) -> (Vec3, Vec3) {
    let a = geom::add(point, geom::scale(direction, reach));
    let b = geom::sub(point, geom::scale(direction, reach));
    (
        std::array::from_fn(|i| a[i].min(b[i]) - radius),
        std::array::from_fn(|i| a[i].max(b[i]) + radius),
    )
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// Whether a simple hole lies where the bodies it cuts have no material
    /// (see the module): it cuts nothing. False where that does not hold or
    /// is not known.
    pub(crate) fn hole_without_material(&mut self, item: &TimelineItem) -> bool {
        self.no_material_for(item).is_some()
    }

    fn no_material_for(&mut self, item: &TimelineItem) -> Option<()> {
        if item.object_type() != Some("HoleFeature") {
            return None;
        }
        let d = item
            .detail
            .as_ref()
            .and_then(|d| serde_json::to_value(d).ok())?
            .as_object()?
            .clone();
        let name = item.name().unwrap_or("?").to_owned();
        let Some(hole) = decoded_hole(&d) else {
            trace!("{name}: not checked for material: not a simple hole of a decoded depth");
            return None;
        };
        // The face it starts from, whose normal it is drilled along.
        let position = d.get("holePositionDefinition").and_then(Value::as_object);
        let planar: Vec<&Value> = match position.and_then(|m| m.get("planarEntity")) {
            Some(entity) => vec![entity],
            None => position.into_iter().flat_map(|m| m.values()).collect(),
        };
        let Some((on, face)) = planar
            .into_iter()
            .filter_map(|v| Some(Reference::from_map(v.as_object()?.clone())))
            .find_map(|r| match r {
                Reference::Face(fp) => self.face_input(&fp),
                _ => None,
            })
        else {
            trace!("{name}: not checked for material: the face it starts from was not found");
            return None;
        };
        let kernel = self.doc.kernel();
        let Some(direction) = crate::body_scope::shape(self.doc, on)
            .and_then(|s| kernel.face_plane(s, &face).ok())
            .and_then(|p| geom::unit(p.normal))
        else {
            trace!("{name}: not checked for material: the face it starts from is not planar");
            return None;
        };
        // The bodies its boolean cuts: those of the start face's body's
        // component.
        let component = self.doc.body_component(on);
        let bodies: Vec<(BodyUid, K::Shape)> = crate::body_scope::bodies(self.doc)
            .iter()
            .filter(|b| self.doc.body_component(b.uid) == component)
            .map(|b| (b.uid, b.shape.clone()))
            .collect();
        let clock = std::time::Instant::now();
        for point in &hole.points {
            let tool = hole_box(*point, direction, hole.radius, hole.reach);
            let Some((samples, needed)) =
                axis_samples(*point, direction, hole.reach, hole.radius, ALLOWANCE)
            else {
                trace!("{name}: not checked for material: narrower than the allowance");
                return None;
            };
            for (uid, shape) in &bodies {
                let Some(b) = kernel.bounding_box(shape).ok().flatten() else {
                    trace!("{name}: not checked for material: {uid} has no box");
                    return None;
                };
                if !boxes_meet((b.min, b.max), tool) {
                    continue;
                }
                let distances = kernel.boundary_distances(shape, &samples).ok();
                let inside = kernel.points_inside(shape, &samples).ok();
                let (Some(distances), Some(inside)) = (distances, inside) else {
                    trace!("{name}: not checked for material: {uid} was not measured");
                    return None;
                };
                if !clear_of(&distances, &inside, needed) {
                    let nearest = distances.iter().copied().fold(f64::INFINITY, f64::min);
                    trace!(
                        "{name}: material of {uid} within {nearest:.4} mm of its axis (it needs \
                         {needed:.4}), {} of {} points inside: tried",
                        inside.iter().filter(|i| **i).count(),
                        inside.len()
                    );
                    return None;
                }
            }
        }
        trace!(
            "{name}: no material where it goes, checked in {:.2} s",
            clock.elapsed().as_secs_f64()
        );
        Some(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_balls_about_the_axis_points_hold_the_hole() {
        let (points, needed) =
            axis_samples([1.0, 2.0, 1.6], [0.0, 0.0, 1.0], 1.6, 0.325, ALLOWANCE).unwrap();
        // Both ways from its start.
        assert!((points[0][2] - 0.0).abs() < 1e-12);
        assert!((points.last().unwrap()[2] - 3.2).abs() < 1e-12);
        assert!(points.iter().all(|p| p[0] == 1.0 && p[1] == 2.0));
        let step = points[1][2] - points[0][2];
        // Each ball reaches the hole's wall less the allowance half a step
        // either way, and a wall the hole's own size within a tenth of a
        // micrometre (the reported board's openings) is far enough.
        let inner = 0.325 - ALLOWANCE;
        let corner = (inner * inner + (step / 2.0) * (step / 2.0)).sqrt();
        assert!((needed - corner).abs() < 1e-12);
        assert!(needed <= 0.325 - ALLOWANCE / 2.0 + 1e-12);
        assert!(needed < 0.3249);
        // A hole no wider than the allowance is not checked.
        assert!(axis_samples([0.0; 3], [0.0, 0.0, 1.0], 1.0, ALLOWANCE, ALLOWANCE).is_none());
    }

    #[test]
    fn a_hole_is_clear_only_with_every_ball_empty_and_outside() {
        let needed = 0.6;
        assert!(clear_of(&[0.7, 0.9, 2.0], &[false, false, false], needed));
        // A face within the radius, a point in the material, a distance
        // that could not be measured.
        assert!(!clear_of(&[0.7, 0.5, 2.0], &[false, false, false], needed));
        assert!(!clear_of(&[0.7, 0.9, 2.0], &[false, true, false], needed));
        assert!(!clear_of(&[0.7, f64::INFINITY], &[false, false], needed));
        assert!(!clear_of(&[0.7], &[false, false], needed));
    }

    #[test]
    fn only_a_simple_hole_with_a_depth_is_decoded() {
        let p = |v: f64| json!({"kind": "parameter", "name": "d1", "value": v, "unit": "cm"});
        let simple = json!({
            "holeType": "SimpleHoleType",
            "holeDiameter": p(0.1),
            "tipAngle": p(std::f64::consts::PI),
            "extentDefinition": {"_type": "DistanceExtentDefinition", "distance": p(0.16)},
            "_f3d_positions": [[1.0, 0.5, 0.16], [2.0, 0.5, 0.16]],
        });
        let hole = decoded_hole(simple.as_object().unwrap()).unwrap();
        assert!((hole.radius - 0.5).abs() < 1e-12);
        // A flat bottom: no tip past the depth.
        assert!((hole.reach - 1.6).abs() < 1e-12);
        assert_eq!(hole.points.len(), 2);
        assert!((hole.points[1][0] - 20.0).abs() < 1e-12);
        // A drill point of 90 degrees reaches a radius past the depth.
        let mut pointed = simple.clone();
        pointed["tipAngle"] = p(std::f64::consts::FRAC_PI_2);
        let hole = decoded_hole(pointed.as_object().unwrap()).unwrap();
        assert!((hole.reach - 2.1).abs() < 1e-9);
        let mut other = simple.clone();
        other["holeType"] = json!("CounterboreHoleType");
        assert!(decoded_hole(other.as_object().unwrap()).is_none());
        let mut through = simple.clone();
        through["extentDefinition"] = json!({"_type": "ThroughAllExtentDefinition"});
        assert!(decoded_hole(through.as_object().unwrap()).is_none());
        let mut tapped = simple;
        tapped["tappedHoleInfo"] = json!({"minorDiameter": 0.08});
        assert!(decoded_hole(tapped.as_object().unwrap()).is_none());
    }
}
