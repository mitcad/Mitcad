// SPDX-License-Identifier: MIT
//! Wraps (`moEmboss_c`, mitcad#2930) as the dump's embosses: a sketch's
//! profiles raised from a face or sunk into it by the wrap's depth.
//!
//! The face and which way the profiles go come from the stored faces: the
//! wrap's own faces (those its feature id names) include its top (raised)
//! or its floor (sunk), the face it wraps onto offset by its depth: a
//! plane parallel to it, or a cylinder about its axis with the radius
//! larger or smaller by the depth. Raised is out of the material (a
//! larger radius on a shaft, a smaller one in a bore).

use serde_json::{Value, json};

use super::faces::{self, StoredFace};

type V = [f64; 3];

const TOL: f64 = 1e-5;
const CM: f64 = 100.0;

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn norm(a: V) -> f64 {
    dot(a, a).sqrt()
}

/// The face a wrap goes onto and whether it raises its profiles there.
#[derive(Debug, Clone, PartialEq)]
pub struct Target {
    /// A point on the face (metres) and its surface (`Plane`, `Cylinder`).
    pub point: V,
    pub surface: &'static str,
    pub raised: bool,
}

/// The face the wrap `feature` of `depth` (metres) went onto, its sketch's
/// normal `normal`.
pub fn target(
    feature: u32,
    depth: f64,
    normal: V,
    stored: &[StoredFace],
) -> Result<Target, String> {
    let own = |f: &StoredFace| f.ids.iter().any(|n| n.get(1) == Some(&i64::from(feature)));
    let mine: Vec<&StoredFace> = stored.iter().filter(|f| own(f)).collect();
    if mine.is_empty() {
        return Err("its faces are not on the stored bodies".into());
    }
    let others: Vec<&StoredFace> = stored.iter().filter(|f| !own(f)).collect();
    // A plane parallel to the sketch: one of its own at the depth from it.
    for f in &others {
        let Some((o, n)) = f.plane else {
            continue;
        };
        if norm(cross(n, normal)) > 1e-6 {
            continue;
        }
        let side = mine.iter().find_map(|m| {
            let (mo, mn) = m.plane?;
            if norm(cross(mn, n)) > 1e-6 {
                return None;
            }
            let off = dot(sub(mo, o), n);
            ((off.abs() - depth).abs() < TOL).then_some(off > 0.0)
        });
        if let Some(raised) = side
            && let Some(point) = faces::inner_point(f)
        {
            return Ok(Target {
                point,
                surface: "Plane",
                raised,
            });
        }
    }
    // A cylinder: one of its own about the same axis, the radius off by
    // the depth.
    for f in &others {
        let Some(c) = f.cone.filter(|c| c.half_angle == 0.0) else {
            continue;
        };
        let coaxial = |o: V, a: V| {
            let w = sub(o, c.origin);
            let along = dot(w, c.axis);
            dot(a, c.axis).abs() > 1.0 - 1e-9 && (dot(w, w) - along * along).max(0.0).sqrt() < TOL
        };
        let side = mine.iter().find_map(|m| {
            let mc = m.cone.filter(|m| m.half_angle == 0.0)?;
            if !coaxial(mc.origin, mc.axis) || ((mc.radius - c.radius).abs() - depth).abs() > TOL {
                return None;
            }
            let outward = mc.radius > c.radius;
            Some(outward == c.material_inside)
        });
        if let Some(raised) = side
            && let Some(point) = on_cylinder(f, &c)
        {
            return Ok(Target {
                point,
                surface: "Cylinder",
                raised,
            });
        }
    }
    Err("the face it wraps onto was not found on the stored bodies".into())
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// A point on a cylindrical face: on its radius, half way along its
/// points' extent along the axis, towards its first point.
fn on_cylinder(face: &StoredFace, c: &faces::Cone) -> Option<V> {
    let points: Vec<V> = face.loops.iter().flatten().copied().collect();
    let height = |p: &V| dot(sub(*p, c.origin), c.axis);
    let (lo, hi) = points
        .iter()
        .map(height)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), h| {
            (a.min(h), b.max(h))
        });
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    let first = points.first()?;
    let h = height(first);
    let r = sub(sub(*first, c.origin), c.axis.map(|x| x * h));
    let n = norm(r);
    if n < 1e-12 {
        return None;
    }
    let mid = (lo + hi) / 2.0;
    Some([0, 1, 2].map(|i| c.origin[i] + mid * c.axis[i] + r[i] / n * c.radius))
}

/// The dump's emboss detail of a wrap: the sketch's profiles, the face,
/// and the depth (negative: sunk).
pub fn emboss_detail(target: &Target, depth: f64, sketch: (i64, &str)) -> Value {
    let signed = if target.raised { depth } else { -depth };
    json!({
        "profile": [{"kind": "profile", "sketch": sketch.1, "sketch_timeline_index": sketch.0}],
        "inputFaces": [{"kind": "face", "objectType": "BRepFace",
            "geometry": {"type": target.surface},
            "point_on_face": target.point.map(|x| x * CM)}],
        "depth": {"kind": "parameter", "value": signed * CM, "unit": "cm"},
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::faces::Cone;

    fn plane(feature: i64, origin: V, normal: V, square: f64) -> StoredFace {
        let (x, y) = (origin[0], origin[1]);
        StoredFace {
            ids: vec![vec![1, feature, 9, 0]],
            plane: Some((origin, normal)),
            cone: None,
            loops: vec![vec![
                [x - square, y - square, origin[2]],
                [x + square, y - square, origin[2]],
                [x + square, y + square, origin[2]],
                [x - square, y + square, origin[2]],
            ]],
        }
    }

    /// A text raised 1 mm from a block's top (z = 10 mm, facing up): the
    /// wrap's own top at z = 11 mm. The face is the block's top, raised;
    /// a floor at z = 9 mm instead is sunk.
    #[test]
    fn a_wrap_onto_a_plane_raised_or_sunk() {
        let top = plane(5, [0.0, 0.0, 0.01], [0.0, 0.0, 1.0], 0.02);
        let raised = plane(12, [0.0, 0.0, 0.011], [0.0, 0.0, 1.0], 0.002);
        let t = target(12, 0.001, [0.0, 0.0, 1.0], &[top.clone(), raised]).unwrap();
        assert_eq!(t.surface, "Plane");
        assert!(t.raised);
        assert!((t.point[2] - 0.01).abs() < 1e-12, "{t:?}");
        let floor = plane(12, [0.0, 0.0, 0.009], [0.0, 0.0, 1.0], 0.002);
        let t = target(12, 0.001, [0.0, 0.0, 1.0], &[top, floor]).unwrap();
        assert!(!t.raised);
        let d = emboss_detail(&t, 0.001, (3, "Sketch2"));
        assert_eq!(d["depth"]["value"], -0.1);
        assert_eq!(d["profile"][0]["sketch"], "Sketch2");
    }

    /// A text wrapped onto a wheel's rim (a cylinder of radius 50 mm about
    /// z, its material inside) and raised 2 mm: the wrap's own cylinder
    /// of radius 52 mm. The face is the rim, raised, its point on it.
    #[test]
    fn a_wrap_onto_a_cylinder() {
        let cyl = |feature: i64, radius: f64| StoredFace {
            ids: vec![vec![1, feature, 9, 0]],
            plane: None,
            cone: Some(Cone {
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radius,
                half_angle: 0.0,
                material_inside: true,
            }),
            loops: vec![vec![[radius, 0.0, 0.0], [radius, 0.0, 0.02]]],
        };
        let t = target(12, 0.002, [1.0, 0.0, 0.0], &[cyl(3, 0.05), cyl(12, 0.052)]).unwrap();
        assert_eq!(t.surface, "Cylinder");
        assert!(t.raised);
        assert!(
            (t.point[0] - 0.05).abs() < 1e-12 && (t.point[2] - 0.01).abs() < 1e-12,
            "{t:?}"
        );
        assert!(target(12, 0.003, [1.0, 0.0, 0.0], &[cyl(3, 0.05), cyl(12, 0.052)]).is_err());
    }
}
