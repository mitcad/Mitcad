// SPDX-License-Identifier: MIT
//! Insert bends (mitcad#5444): a body other features made becomes sheet
//! metal. Its tree items are a Flatten-Bends (`moFlattenBends_c`), the bends
//! it makes (`moOneBend_c`: `RoundBend<n>` for a curved face the body
//! already has, `SharpBend<n>` for a sharp edge it rounds), the sketches of
//! its sharp and flat states (`Sharp-Sketch<n>`, `Flat-Sketch<n>`) and a
//! Process-Bends (`moProcessBends_c`) that folds the flat state back.
//!
//! Where the body is one curved wall (a revolution's cone or cylinder of
//! the sheet's thickness, each bend a round one), the folded state is the
//! body as it was: the stored body is the wall. It goes to the replay's
//! sheet family as a `convert` sheet item (`SCHEMA.md`, *Sheet metal*):
//! MitCad's Convert to Sheet Metal of the wall's outer face, the material
//! behind it, the face developed exactly (a cylinder unrolled, a cone laid
//! out as a fan). The wall is read from the stored bodies (`wall`): the
//! curved faces share one axis, and two of their surfaces are of one slope
//! a sheet's thickness apart, the outer one holding the material inside it
//! (the others are its ends: cones square to the wall where its ends are
//! square to it), the thickness their distance square to the surfaces;
//! where two parallel flat faces face each other across the
//! axis, each the same distance from it, the wall is ripped along its
//! length and their distance is the rip's gap. A sharp edge it bends
//! changes the body and is not read.
//!
//! Lengths are in metres.

use serde_json::{Value, json};

use super::faces::{Cone, StoredFace, V, dot};

/// Centimetres per metre (the dump's lengths).
const CM: f64 = 100.0;

/// The distance below which two lengths are the same (m): the import's
/// 0.01 mm.
const TOLERANCE: f64 = 1e-5;

/// The thickest sheet read (m), as a base flange's.
const MAX_THICKNESS: f64 = 0.02;

/// A curved wall read from the stored bodies.
#[derive(Debug, Clone, PartialEq)]
pub struct Wall {
    /// A point inside a face on the outer surface (m).
    pub point: V,
    /// The outer surface's kind in the dump's words (`Cone`, `Cylinder`).
    pub surface: &'static str,
    /// The distance between the two surfaces square to them (m).
    pub thickness: f64,
    /// The gap of a rip along the wall (m), where the body has one.
    pub gap: Option<f64>,
}

/// The two surfaces of one axis a cone's or cylinder's face lies on: the
/// same where both faces' radii agree at two places along the axis.
fn same_surface(a: &Cone, b: &Cone) -> bool {
    let along: V = std::array::from_fn(|i| a.origin[i] + a.axis[i] * 0.01);
    coaxial(a, b)
        && (a.radius_at(a.origin) - b.radius_at(a.origin)).abs() <= TOLERANCE
        && (a.radius_at(along) - b.radius_at(along)).abs() <= TOLERANCE
}

/// Whether two cones share an axis (its direction either way).
fn coaxial(a: &Cone, b: &Cone) -> bool {
    dot(a.axis, b.axis).abs() > 1.0 - 1e-9 && off_axis(a, b.origin) <= TOLERANCE
}

/// The distance of a point from a cone's axis.
fn off_axis(c: &Cone, p: V) -> f64 {
    let w: V = std::array::from_fn(|i| p[i] - c.origin[i]);
    let along = dot(w, c.axis);
    (dot(w, w) - along * along).max(0.0).sqrt()
}

/// The curved wall of the stored body (its faces `faces`, each with its
/// surface's kind and a point inside it in `points`, in the same order).
pub fn wall(faces: &[StoredFace], points: &[(&'static str, Option<V>)]) -> Result<Wall, String> {
    let curved: Vec<(usize, Cone)> = faces
        .iter()
        .enumerate()
        .filter_map(|(k, f)| f.cone.map(|c| (k, c)))
        .collect();
    if curved.is_empty() {
        return Err(
            "its body has no cylindrical or conical face: only a curved wall's insert bends are read"
                .to_owned(),
        );
    }
    if faces.iter().any(|f| f.plane.is_none() && f.cone.is_none()) {
        return Err(
            "its body has faces that are neither flat, cylindrical nor conical: only a curved wall's insert bends are read"
                .to_owned(),
        );
    }
    // The surfaces the curved faces lie on, each with its faces.
    let mut surfaces: Vec<(Cone, Vec<usize>)> = Vec::new();
    for (k, c) in &curved {
        match surfaces.iter_mut().find(|(s, _)| same_surface(s, c)) {
            Some((_, list)) => list.push(*k),
            None => surfaces.push((*c, vec![*k])),
        }
    }
    // Every curved face about one axis: the wall's two surfaces and its
    // ends (cones square to the wall where its ends are square to it).
    if surfaces.iter().any(|(s, _)| !coaxial(&surfaces[0].0, s)) {
        return Err("its body's curved faces do not share one axis".to_owned());
    }
    let holds = |list: &[usize], inside: bool| {
        list.iter()
            .all(|&k| faces[k].cone.is_some_and(|c| c.material_inside == inside))
    };
    // The wall: two of the surfaces of one slope (the radii differ by the
    // same amount all along the axis) a sheet's thickness apart square to
    // them, the outer one holding the material inside it, the inner one
    // outside it. Each pair so: the outer surface, its faces and the
    // thickness.
    let mut walls: Vec<(&Cone, &Vec<usize>, f64)> = Vec::new();
    for (i, (a, a_faces)) in surfaces.iter().enumerate() {
        for (b, b_faces) in &surfaces[i + 1..] {
            let along: V = std::array::from_fn(|r| a.origin[r] + a.axis[r] * 0.01);
            let d0 = a.radius_at(a.origin) - b.radius_at(a.origin);
            let d1 = a.radius_at(along) - b.radius_at(along);
            if (d0 - d1).abs() > TOLERANCE {
                continue;
            }
            let ((outer, outer_faces), inner_faces) = if d0 > 0.0 {
                ((a, a_faces), b_faces)
            } else {
                ((b, b_faces), a_faces)
            };
            let slope = (a.radius_at(along) - a.radius_at(a.origin)) / 0.01;
            let thickness = d0.abs() / slope.hypot(1.0);
            if thickness > TOLERANCE
                && thickness <= MAX_THICKNESS
                && holds(outer_faces, true)
                && holds(inner_faces, false)
            {
                walls.push((outer, outer_faces, thickness));
            }
        }
    }
    let [(outer, outer_faces, thickness)] = walls[..] else {
        return Err(if walls.is_empty() {
            "its body's curved faces show no wall of a sheet's thickness".to_owned()
        } else {
            format!(
                "its body's curved faces show {} walls: only one wall is read",
                walls.len()
            )
        });
    };
    let point = outer_faces
        .iter()
        .find_map(|&k| points.get(k).and_then(|(_, p)| *p))
        .ok_or("no point inside its outer face was read")?;
    let surface = if outer.half_angle == 0.0 {
        "Cylinder"
    } else {
        "Cone"
    };
    Ok(Wall {
        point,
        surface,
        thickness,
        gap: rip_gap(faces, outer),
    })
}

/// The gap of a rip along a wall about `axis`'s cone: two flat faces along
/// the axis facing each other, each the same distance from the axis (the
/// gap's half); none where there is no such pair, or more than one.
fn rip_gap(faces: &[StoredFace], axis: &Cone) -> Option<f64> {
    // Each flat face along the axis: its normal and the axis' distance in
    // front of it.
    let along: Vec<(V, f64)> = faces
        .iter()
        .filter_map(|f| f.plane)
        .filter(|(_, n)| dot(*n, axis.axis).abs() < 1e-9)
        .map(|(p, n)| {
            let w: V = std::array::from_fn(|i| axis.origin[i] - p[i]);
            (n, dot(w, n))
        })
        .filter(|(_, d)| *d > TOLERANCE)
        .collect();
    let mut gaps: Vec<f64> = Vec::new();
    for (i, (n1, d1)) in along.iter().enumerate() {
        for (n2, d2) in &along[i + 1..] {
            if dot(*n1, *n2) < -1.0 + 1e-9 && (d1 - d2).abs() <= TOLERANCE {
                let g = d1 + d2;
                if !gaps.iter().any(|x| (x - g).abs() <= TOLERANCE) {
                    gaps.push(g);
                }
            }
        }
    }
    match gaps[..] {
        [g] => Some(g),
        _ => None,
    }
}

/// The `convert` sheet item of a wall (`SCHEMA.md`, *Sheet metal*): its
/// outer face by a point inside it and its surface's kind, the rip's gap
/// where there is one, and the rules (thickness, bend radius, K-factor,
/// reliefs; `inferred` what was not read). `k_factor` is the sheet metal
/// node's where read.
pub fn convert_detail(wall: &Wall, k_factor: Option<f64>) -> Value {
    let cm = |v: f64| json!({"kind": "parameter", "value": v * CM, "unit": "cm"});
    let t = wall.thickness;
    let relief = json!({"type": "round", "width": cm(t), "depth": cm(t)});
    let mut inferred = vec![
        json!("the bend radius (the wall has no sharp edge to bend: the thickness)"),
        json!("the reliefs (round, of the thickness)"),
    ];
    if k_factor.is_none() {
        inferred.push(json!("the K-factor (0.5)"));
    }
    let mut sheet = json!({"kind": "convert",
        "face": {"kind": "face", "objectType": "BRepFace",
            "point_on_face": wall.point.map(|x| x * CM),
            "geometry": {"type": wall.surface}},
        "rules": {"name": "Sheet-Metal", "thickness": cm(t), "bend_radius": cm(t),
            "k_factor": {"value": k_factor.unwrap_or(0.5)},
            "bend_relief": relief, "corner_relief": relief, "inferred": inferred}});
    if let Some(g) = wall.gap {
        sheet["corner_gap"] = cm(g);
    }
    json!({"sheet": sheet})
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cone(radius: f64, half_angle: f64, material_inside: bool) -> StoredFace {
        StoredFace {
            ids: vec![vec![52, 7, 1, 0, 1]],
            cone: Some(Cone {
                origin: [0.0, 0.0, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius,
                half_angle,
                material_inside,
            }),
            ..StoredFace::default()
        }
    }

    fn flat(point: V, normal: V) -> StoredFace {
        StoredFace {
            plane: Some((point, normal)),
            ..StoredFace::default()
        }
    }

    /// A cone 2 mm thick square to its surfaces: its outer face 40 mm in
    /// radius at its base, the inner one closer to the axis by 2 mm over
    /// the cosine of its 30-degree slope; its two ends flat.
    fn cone_wall() -> (Vec<StoredFace>, Vec<(&'static str, Option<V>)>) {
        let a = 30f64.to_radians();
        let inner = 0.04 - 0.002 / a.cos();
        let faces = vec![
            cone(0.04, a, true),
            cone(inner, a, false),
            flat([0.0, 0.0, 0.0], [0.0, 0.0, -1.0]),
            flat([0.0, 0.0, 0.03], [0.0, 0.0, 1.0]),
        ];
        let points = vec![
            ("cone", Some([0.04, 0.0, 0.0])),
            ("cone", Some([inner, 0.0, 0.0])),
            ("plane", Some([0.039, 0.0, 0.0])),
            ("plane", Some([0.05, 0.0, 0.03])),
        ];
        (faces, points)
    }

    /// The wall of a cone: its outer face picked, 2 mm thick, no rip.
    #[test]
    fn a_cone_s_wall() {
        let (faces, points) = cone_wall();
        let w = wall(&faces, &points).unwrap();
        assert_eq!(w.surface, "Cone");
        assert_eq!(w.point, [0.04, 0.0, 0.0]);
        assert!((w.thickness - 0.002).abs() < 1e-9, "{}", w.thickness);
        assert_eq!(w.gap, None);
        let item = convert_detail(&w, None);
        let sheet = &item["sheet"];
        assert_eq!(sheet["kind"], "convert");
        assert_eq!(sheet["face"]["geometry"]["type"], "Cone");
        assert_eq!(sheet["face"]["point_on_face"], json!([4.0, 0.0, 0.0]));
        assert!((sheet["rules"]["thickness"]["value"].as_f64().unwrap() - 0.2).abs() < 1e-9);
        assert_eq!(sheet["rules"]["k_factor"]["value"], 0.5);
        assert_eq!(sheet["rules"]["inferred"].as_array().unwrap().len(), 3);
        assert!(sheet.get("corner_gap").is_none());
        let read = convert_detail(&w, Some(0.4));
        assert_eq!(read["sheet"]["rules"]["k_factor"]["value"], 0.4);
        assert_eq!(
            read["sheet"]["rules"]["inferred"].as_array().unwrap().len(),
            2
        );
    }

    /// A cylinder ripped along its length by a 0.5 mm gap: two flat faces
    /// facing each other 0.25 mm from the axis each.
    #[test]
    fn a_ripped_cylinder_s_wall() {
        let mut faces = vec![cone(0.03, 0.0, true), cone(0.0285, 0.0, false)];
        faces.push(flat([0.00025, 0.029, 0.0], [-1.0, 0.0, 0.0]));
        faces.push(flat([-0.00025, 0.029, 0.0], [1.0, 0.0, 0.0]));
        let points = vec![
            ("cylinder", Some([0.0, -0.03, 0.01])),
            ("cylinder", Some([0.0, -0.0285, 0.01])),
            ("plane", None),
            ("plane", None),
        ];
        let w = wall(&faces, &points).unwrap();
        assert_eq!(w.surface, "Cylinder");
        assert!((w.thickness - 0.0015).abs() < 1e-9);
        assert!((w.gap.unwrap() - 0.0005).abs() < 1e-12);
        let item = convert_detail(&w, None);
        assert!((item["sheet"]["corner_gap"]["value"].as_f64().unwrap() - 0.05).abs() < 1e-9);
    }

    /// A cone whose ends are square to its wall: its ends are cones too
    /// (60 degrees the other way about the axis), the wall still the one
    /// pair of surfaces of one slope 2 mm apart.
    #[test]
    fn a_cone_with_ends_square_to_it() {
        let (mut faces, mut points) = cone_wall();
        let a = 30f64.to_radians();
        let b = -60f64.to_radians();
        let top = 0.04 + 0.03 * a.tan() - 0.03 * b.tan();
        faces.truncate(2);
        points.truncate(2);
        faces.push(cone(0.04, b, false));
        faces.push(cone(top, b, true));
        points.push(("cone", None));
        points.push(("cone", None));
        let w = wall(&faces, &points).unwrap();
        assert_eq!(w.surface, "Cone");
        assert_eq!(w.point, [0.04, 0.0, 0.0]);
        assert!((w.thickness - 0.002).abs() < 1e-9, "{}", w.thickness);
    }

    /// No wall: one curved surface, three, the material outside the outer
    /// face, a face of another kind, a solid cone (no inner face).
    #[test]
    fn what_is_no_wall() {
        let (faces, points) = cone_wall();
        assert!(wall(&faces[..1], &points[..1]).is_err());
        let mut three = faces.clone();
        three.push(cone(0.02, 30f64.to_radians(), false));
        assert!(wall(&three, &points).is_err());
        let mut outside = faces.clone();
        if let Some(c) = outside[0].cone.as_mut() {
            c.material_inside = false;
        }
        assert!(wall(&outside, &points).is_err());
        let mut other = faces.clone();
        other.push(StoredFace::default());
        assert!(wall(&other, &points).is_err());
        let flats: Vec<StoredFace> = faces[2..].to_vec();
        assert!(wall(&flats, &points[2..]).is_err());
        // Two cones of other slopes: no wall of one thickness.
        let mut slopes = faces;
        slopes[1] = cone(0.035, 20f64.to_radians(), false);
        assert!(wall(&slopes, &points).is_err());
    }
}
