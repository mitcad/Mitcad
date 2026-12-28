// SPDX-License-Identifier: MIT
//! Shells and drafts (mitcad#2930): the faces they work on named by the
//! tree's face records ([`super::faces`]) and found on the stored bodies by
//! their ids, their sizes from their dimensions.
//!
//! - A **shell** (`moShell_c`): its thickness is its first dimension; the
//!   records between its name and its first dimension name the faces it
//!   removes. A removed face's rest (the rim the walls leave) keeps the
//!   face's id on the stored bodies, so a point inside it lies on the face
//!   the shell removed. The walls the shell made carry its own id before
//!   the outer face's: an inner wall planar and parallel to its outer face
//!   at the thickness inside it tells a shell inwards, outside it one
//!   outwards *(the private corpus' one shell and NIST's CTC 2: inwards)*.
//! - A **draft** (`moDraft_c`): its angle is its first dimension; its
//!   neutral plane is a block after two `c7 cf ff ff` words, a u32 0 and a
//!   u32: after the doubles `-1, 1, 1, -1` the plane's point (m) and normal
//!   *(the corpus' four drafts and NIST's eleven: the point on the neutral
//!   face or plane, the normal along it)*; the records after the block name
//!   the drafted faces. A drafted face keeps its id, so the stored face
//!   shows it drafted: its outward normal makes the draft angle with the
//!   plane, leaning towards the pull direction, which is the plane's
//!   normal or its opposite (no flag in the stream was found to tell; two
//!   drafts of one corpus part with the same plane normal pull opposite
//!   ways), so the stored faces tell. The face before the draft turned
//!   about the line where the drafted face meets the neutral plane, parallel
//!   to the pull direction: a point inside the drafted face, put on that
//!   plane, lies on the face drafted. A drafted free-form face (an ellipse's
//!   side) leans by the angle everywhere: at each height over the neutral
//!   plane it is the undrafted face's outline moved in by the height times
//!   the angle's tangent, so its point goes back by that along its normal
//!   *(NIST's CTC 2: its two elliptical walls, mitcad#6526)*.

use serde_json::{Value, json};

use super::archive;
use super::faces::{self, FaceKey, StoredFace, V, dot, unit};

const CM: f64 = 100.0;

fn cm(v: V) -> Value {
    json!(v.map(|x| x * CM))
}

/// A face reference of the dump (`SCHEMA.md` §3) by a point on it and its
/// surface's type (`Plane`, `Cylinder`).
pub(super) fn face_ref(point: V, surface: &str) -> Value {
    json!({"kind": "face", "objectType": "BRepFace", "geometry": {"type": surface},
           "point_on_face": cm(point)})
}

/// The stored faces a key names.
fn named<'a>(key: &FaceKey, stored: &'a [StoredFace]) -> Result<Vec<&'a StoredFace>, String> {
    let found = faces::named(key, stored);
    if found.is_empty() {
        return Err(
            "a face it works on is not on the stored bodies (a later feature changed it)".into(),
        );
    }
    Ok(found)
}

/// The stored faces a key names, all planar.
fn planar<'a>(key: &FaceKey, stored: &'a [StoredFace]) -> Result<Vec<&'a StoredFace>, String> {
    let found = named(key, stored)?;
    if found.iter().any(|f| f.plane.is_none()) {
        return Err("a face it works on is not planar: not translated yet".into());
    }
    Ok(found)
}

/// The keys of the records in `from..to` that name faces of features
/// before the one reading them: a record can also name what became of a
/// face later (NIST's CTC 2: a draft's face list holds the copy a later
/// mirror made of it). `later` are the ids of the features after it.
fn inputs(stream: &[u8], from: usize, to: usize, later: &[u32]) -> Vec<FaceKey> {
    faces::faces_named(stream, from, to)
        .into_iter()
        .filter(|k| !later.contains(&k.feature))
        .collect()
}

/// A shell's detail (`ShellFeature`): `id` is the shell's own feature id
/// (the u32 after its code), `records` the span its removed faces' records
/// lie in.
pub fn shell(
    stream: &[u8],
    records: (usize, usize),
    id: Option<u32>,
    thickness: Option<f64>,
    stored: &[StoredFace],
    later: &[u32],
) -> Result<(Value, Vec<String>), String> {
    let thickness = thickness
        .filter(|t| *t > 0.0)
        .ok_or("its thickness was not read")?;
    let keys = inputs(stream, records.0, records.1, later);
    let mut removed = Vec::new();
    for key in &keys {
        for face in planar(key, stored)? {
            let point = faces::inner_point(face).ok_or("a removed face has no inside point")?;
            removed.push(face_ref(point, "Plane"));
        }
    }
    let inputs = if removed.is_empty() {
        // A shell that removes no face hollows the body.
        vec![json!({"kind": "body", "objectType": "BRepBody"})]
    } else {
        removed
    };
    let mut notes = Vec::new();
    let side = id.and_then(|id| shell_side(id, thickness, stored));
    let key = match side {
        Some(true) | None => "insideThickness",
        Some(false) => "outsideThickness",
    };
    if side.is_none() {
        notes.push("its side was not seen on the stored bodies: inwards is taken".to_owned());
    }
    let mut detail = json!({"inputEntities": inputs, "isTangentChain": false,
        "shellType": "SharpOffsetShellType"});
    detail[key] = json!({"kind": "parameter", "value": thickness * CM, "unit": "cm"});
    Ok((detail, notes))
}

/// A surface offset's detail (`SurfaceOffsetFeature`, `moOffsetRefSurface_c`,
/// mitcad#2930): the faces its records in `records` name (of features
/// before it), each by a point inside it on the stored bodies, and its
/// distance (metres; 0 copies the faces). A face is named by `reference`
/// whatever its surface (mitcad#6526); one a later feature changed leaves
/// the offset untranslated.
pub fn surface_offset(
    stream: &[u8],
    records: (usize, usize),
    distance: f64,
    stored: &[StoredFace],
    later: &[u32],
    reference: &dyn Fn(&StoredFace) -> Option<Value>,
) -> Result<Value, String> {
    let keys = inputs(stream, records.0, records.1, later);
    if keys.is_empty() {
        return Err("the faces it offsets were not read".into());
    }
    let mut faces = Vec::new();
    for key in &keys {
        for face in named(key, stored)? {
            faces.push(reference(face).ok_or("a face it offsets has no inside point")?);
        }
    }
    Ok(json!({"faces": faces,
        "distance": {"kind": "parameter", "value": distance * CM, "unit": "cm"}}))
}

/// Whether the shell `id` of `thickness` went inwards (true) or outwards,
/// by a wall it made and the outer face it made it from.
fn shell_side(id: u32, thickness: f64, stored: &[StoredFace]) -> Option<bool> {
    for (wall, name) in stored
        .iter()
        .flat_map(|w| w.ids.iter().map(move |name| (w, name)))
    {
        if name.len() < 9 || name[1] != i64::from(id) || name[3] != 0 {
            continue;
        }
        let Some((p, n)) = wall.plane else { continue };
        let from = &name[4..];
        for outer in stored
            .iter()
            .filter(|f| f.ids.iter().any(|other| other.as_slice() == from))
        {
            let Some((q, m)) = outer.plane else { continue };
            if dot(n, m).abs() < 1.0 - 1e-9 {
                continue;
            }
            let d = dot([p[0] - q[0], p[1] - q[1], p[2] - q[2]], m);
            if (d + thickness).abs() < 1e-7 {
                return Some(true);
            }
            if (d - thickness).abs() < 1e-7 {
                return Some(false);
            }
        }
    }
    None
}

/// The words before a draft's neutral plane.
const PLANE_BLOCK: [u8; 8] = [0xc7, 0xcf, 0xff, 0xff, 0xc7, 0xcf, 0xff, 0xff];

/// A draft's neutral plane in `from..to`: its point (m), its unit normal
/// and where the block ends.
pub fn neutral_plane(d: &[u8], from: usize, to: usize) -> Option<(V, V, usize)> {
    let to = to.min(d.len());
    let at = archive::find(&d[..to], &PLANE_BLOCK, from)?;
    let quad: Vec<u8> = [-1.0f64, 1.0, 1.0, -1.0]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .collect();
    let q = archive::find(&d[..to.min(at + 8 + 80)], &quad, at)?;
    let read = |k: usize| archive::f64_at(d, q + 32 + 8 * k);
    let point = [read(0)?, read(1)?, read(2)?];
    let normal = [read(3)?, read(4)?, read(5)?];
    let n = unit(normal).filter(|_| (dot(normal, normal).sqrt() - 1.0).abs() < 1e-6)?;
    Some((point, n, q + 80))
}

/// A draft's detail (`DraftFeature`) from its span `from..to` and its
/// angle (radians). `free_form` gives a stored face on a B-spline surface
/// ([`faces::free_form`]).
#[allow(clippy::too_many_arguments)]
pub fn draft(
    stream: &[u8],
    from: usize,
    to: usize,
    angle: Option<f64>,
    stored: &[StoredFace],
    later: &[u32],
    free_form: &dyn Fn(&StoredFace) -> Option<faces::FreeForm>,
) -> Result<Value, String> {
    let angle = angle
        .filter(|a| *a > 0.0 && *a < std::f64::consts::FRAC_PI_2)
        .ok_or("its angle was not read")?;
    let (origin, normal, after) =
        neutral_plane(stream, from, to).ok_or("its neutral plane was not read")?;
    let keys = inputs(stream, after, to, later);
    if keys.is_empty() {
        return Err("its faces were not read".into());
    }
    let sin = angle.sin();
    let no_angle =
        "a drafted face does not show its angle on the stored bodies (a later feature changed it)";
    // Each drafted face and how its outward normal leans along the plane's
    // normal (+sin or -sin of the angle).
    let mut drafted: Vec<(Drafted, f64)> = Vec::new();
    for key in &keys {
        for face in named(key, stored)? {
            if let Some((p, n)) = face.plane {
                if (dot(n, normal).abs() - sin).abs() > 1e-6 {
                    return Err(no_angle.into());
                }
                let inside =
                    faces::inner_point(face).ok_or("a drafted face has no inside point")?;
                drafted.push((Drafted::Plane { p, n, inside }, dot(n, normal)));
            } else if let Some(cone) = face.cone {
                // A cylinder drafted: a cone about an axis along the plane's
                // normal, its half angle the draft's.
                if dot(cone.axis, normal).abs() < 1.0 - 1e-9
                    || (cone.half_angle.sin().abs() - sin).abs() > 1e-6
                {
                    return Err(no_angle.into());
                }
                // The outward normal's part along the axis: towards where
                // the radius shrinks on a boss, grows in a hole.
                let side = if cone.material_inside { 1.0 } else { -1.0 };
                let lean = -side * cone.half_angle.sin() * dot(cone.axis, normal);
                drafted.push((Drafted::Cone { cone, face }, lean));
            } else if let Some(f) = free_form(face) {
                // It leans the same everywhere (a B-spline of the file
                // follows the drafted face to its own tolerance).
                let lean = dot(f.normal, normal);
                let same = |n: &V| (dot(*n, normal) - lean).abs() < 1e-4;
                if (lean.abs() - sin).abs() > 1e-4 || !f.others.iter().all(same) {
                    return Err(no_angle.into());
                }
                drafted.push((
                    Drafted::Free {
                        inside: f.inside,
                        n: f.normal,
                    },
                    lean,
                ));
            } else {
                return Err(
                    "a drafted face is neither flat, round nor free-form: not translated yet"
                        .into(),
                );
            }
        }
    }
    // The pull direction: every face leans towards it.
    let sign = drafted[0].1.signum();
    if drafted.iter().any(|(_, lean)| lean.signum() != sign) {
        return Err(
            "its faces lean both ways from the neutral plane: one pull direction does not draft them"
                .into(),
        );
    }
    let pull = normal.map(|x| x * sign);
    let mut inputs = Vec::new();
    for (face, _) in drafted {
        inputs.push(match face {
            Drafted::Plane { p, n, inside } => {
                // The face before the draft: through the line where the
                // drafted face meets the neutral plane, along the pull.
                let along = dot(n, pull);
                let n0 = unit([0, 1, 2].map(|i| n[i] - along * pull[i]))
                    .ok_or("a drafted face lies in the neutral plane")?;
                let line = meet((p, n), (origin, pull))
                    .ok_or("a drafted face is parallel to the neutral plane")?;
                let off = dot([0, 1, 2].map(|i| inside[i] - line[i]), n0);
                face_ref([0, 1, 2].map(|i| inside[i] - off * n0[i]), "Plane")
            }
            Drafted::Free { inside, n } => {
                let along = dot(n, pull);
                let n0 = unit([0, 1, 2].map(|i| n[i] - along * pull[i]))
                    .ok_or("a drafted face lies in the neutral plane")?;
                let height = dot([0, 1, 2].map(|i| inside[i] - origin[i]), pull);
                let back = height * angle.tan();
                face_ref(
                    [0, 1, 2].map(|i| inside[i] + back * n0[i]),
                    "BSplineSurface",
                )
            }
            Drafted::Cone { cone, face } => face_ref(
                cylinder_point(&cone, face, origin).ok_or("a drafted face has no inside point")?,
                "Cylinder",
            ),
        });
    }
    Ok(json!({"inputFaces": inputs,
        "plane": {"kind": "construction_plane", "origin": null, "timeline_index": null,
                  "geometry": {"type": "Plane", "origin": cm(origin), "normal": pull}},
        "isTangentChain": false,
        "draftDefinition": {"_type": "AngleExtentDefinition",
                            "angle": {"kind": "parameter", "value": angle, "unit": "rad"}}}))
}

/// A drafted face as the stored bodies show it.
enum Drafted<'a> {
    /// Its plane (a point and the outward normal) and a point inside it.
    Plane { p: V, n: V, inside: V },
    /// A free-form face: a point inside it and its outward normal there.
    Free { inside: V, n: V },
    /// A drafted cylinder.
    Cone {
        cone: faces::Cone,
        face: &'a StoredFace,
    },
}

/// A point on the cylinder a drafted cone was before the draft: its radius
/// the cone's where it meets the neutral plane (through `neutral`), half
/// way along the face's height, towards the middle of the face's points
/// round the axis (one of them for a whole round).
fn cylinder_point(cone: &faces::Cone, face: &StoredFace, neutral: V) -> Option<V> {
    let radius = cone.radius_at(neutral);
    let points: Vec<V> = face.loops.iter().flatten().copied().collect();
    let height = |p: &V| dot([0, 1, 2].map(|i| p[i] - cone.origin[i]), cone.axis);
    let radial = |p: &V| {
        let h = height(p);
        unit([0, 1, 2].map(|i| p[i] - cone.origin[i] - h * cone.axis[i]))
    };
    let (lo, hi) = points
        .iter()
        .map(height)
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), h| {
            (a.min(h), b.max(h))
        });
    if !(lo.is_finite() && hi.is_finite()) {
        return None;
    }
    let sum = points
        .iter()
        .filter_map(radial)
        .fold([0.0; 3], |s, r| [0, 1, 2].map(|i| s[i] + r[i]));
    let towards = unit(sum).or_else(|| points.first().and_then(radial))?;
    let mid = (lo + hi) / 2.0;
    Some([0, 1, 2].map(|i| cone.origin[i] + mid * cone.axis[i] + radius * towards[i]))
}

/// A point on the line where two planes (point, unit normal) meet.
fn meet(a: (V, V), b: (V, V)) -> Option<V> {
    let (n1, n2) = (a.1, b.1);
    let (h1, h2) = (dot(n1, a.0), dot(n2, b.0));
    let c = dot(n1, n2);
    let det = 1.0 - c * c;
    if det.abs() < 1e-12 {
        return None;
    }
    let (k1, k2) = ((h1 - h2 * c) / det, (h2 - h1 * c) / det);
    Some([0, 1, 2].map(|i| k1 * n1[i] + k2 * n2[i]))
}
