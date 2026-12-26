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
//!   plane, lies on the face drafted.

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
/// distance (metres; 0 copies the faces). Only planar faces are taken: a
/// face of another surface, or one a later feature changed, leaves it
/// untranslated.
pub fn surface_offset(
    stream: &[u8],
    records: (usize, usize),
    distance: f64,
    stored: &[StoredFace],
    later: &[u32],
) -> Result<Value, String> {
    let keys = inputs(stream, records.0, records.1, later);
    if keys.is_empty() {
        return Err("the faces it offsets were not read".into());
    }
    let mut faces = Vec::new();
    for key in &keys {
        for face in planar(key, stored)? {
            let point = faces::inner_point(face).ok_or("a face it offsets has no inside point")?;
            faces.push(face_ref(point, "Plane"));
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
/// angle (radians).
pub fn draft(
    stream: &[u8],
    from: usize,
    to: usize,
    angle: Option<f64>,
    stored: &[StoredFace],
    later: &[u32],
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
            } else {
                return Err("a drafted face is neither flat nor round: not translated yet".into());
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

/// A Move Face's detail (`MoveFaceFeature`, mitcad#2930) where it moves
/// planar faces of the imported body the history starts from by its
/// distance (`distance`, m, its first dimension) along their normal: the
/// records in `records` name the faces; each one's stored face (on the
/// history's result, which keeps the face's id) lies on its imported
/// face's plane moved by the distance along the imported face's normal,
/// one way or the other, which the stored face tells, and every face moved
/// the same *(the owner's assemblies of 7.12.2026: two imported parts with
/// one face moved 1 mm and 30 mm along its normal)*. The faces are named
/// by points inside the imported faces, the motion is a translation (cm).
/// A turning move or one along another direction is not read: an error.
pub fn move_faces(
    stream: &[u8],
    records: (usize, usize),
    distance: Option<f64>,
    imported: &[StoredFace],
    stored: &[StoredFace],
    later: &[u32],
) -> Result<Value, String> {
    let distance = distance
        .filter(|d| *d > 0.0)
        .ok_or("its distance was not read")?;
    let keys = inputs(stream, records.0, records.1, later);
    if keys.is_empty() {
        return Err("its faces were not read".into());
    }
    // How far apart (m) the stored face's plane and the moved imported
    // one may lie: the import's geometric tolerance (mitcad#224).
    const TOLERANCE: f64 = 1e-5;
    let mut moved = Vec::new();
    let mut shift: Option<V> = None;
    for key in &keys {
        let (before, after) = (faces::named(key, imported), faces::named(key, stored));
        let ([before], [after]) = (&before[..], &after[..]) else {
            return Err(
                "a face it moves is not one face of the imported body and one stored face".into(),
            );
        };
        let (Some((p0, n0)), Some((p1, n1))) = (before.plane, after.plane) else {
            return Err("a face it moves is not planar: not translated yet".into());
        };
        if dot(n0, n1) < 1.0 - 1e-9 {
            return Err("a face it moves turned: its motion is not read".into());
        }
        let along = dot([p1[0] - p0[0], p1[1] - p0[1], p1[2] - p0[2]], n0);
        if (along.abs() - distance).abs() > TOLERANCE {
            return Err("a face it moves did not move by its distance along its normal: its motion is not read".into());
        }
        let t = n0.map(|x| x * along);
        match shift {
            Some(s) if (0..3).any(|i| (s[i] - t[i]).abs() > TOLERANCE) => {
                return Err("its faces moved differently: its motion is not read".into());
            }
            Some(_) => {}
            None => shift = Some(t),
        }
        let point = faces::inner_point(before).ok_or("a moved face has no inside point")?;
        moved.push(face_ref(point, "Plane"));
    }
    let t = shift.unwrap_or_default().map(|x| x * CM);
    Ok(json!({"faces": moved, "transform": [
        [1.0, 0.0, 0.0, t[0]],
        [0.0, 1.0, 0.0, t[1]],
        [0.0, 0.0, 1.0, t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]}))
}

/// A Move Face's detail where it moves flat walls features of the history
/// made from their sketches (mitcad#2930): a wall stands on the plane of a
/// line of a sketch before the move (`lines`), extruded along the sketch's
/// normal, and its stored face lies `distance` from there along its normal.
/// Every face its records name moved the same way; the first record may
/// name the edge the move's direction runs along instead, whose face still
/// lies on its own sketch line. The faces are named by points inside the
/// stored ones moved back. *(NIST's CTC 3: two walls of a cut moved
/// 5.08 mm.)* A turning move, one along another direction and one of other
/// faces are not read: an error.
pub fn move_walls(
    stream: &[u8],
    records: (usize, usize),
    distance: Option<f64>,
    stored: &[StoredFace],
    lines: &[super::edges::SketchLine],
    later: &[u32],
) -> Result<Value, String> {
    const TOLERANCE: f64 = 1e-6;
    let distance = distance
        .filter(|d| *d > 0.0)
        .ok_or("its distance was not read")?;
    let keys = inputs(stream, records.0, records.1, later);
    // Whether a sketch line made a wall on the plane `n·p = d`.
    let made = |n: V, d: f64| {
        lines.iter().any(|l| {
            dot(l.normal, n).abs() < 1e-9
                && (dot(l.start, n) - d).abs() < TOLERANCE
                && (dot(l.end, n) - d).abs() < TOLERANCE
        })
    };
    let mut moved = Vec::new();
    let mut shift: Option<V> = None;
    for (i, key) in keys.iter().enumerate() {
        let pieces = planar(key, stored)?;
        let (p, n) = pieces
            .first()
            .and_then(|f| f.plane)
            .ok_or("a face it moves is not planar: not translated yet")?;
        let at = dot(p, n);
        let along = match (made(n, at - distance), made(n, at + distance)) {
            (true, false) => distance,
            (false, true) => -distance,
            (false, false) if i == 0 && keys.len() > 1 && made(n, at) => continue,
            _ => {
                return Err(
                    "where a face it moves stood before is not told by a sketch: its motion is not read"
                        .into(),
                );
            }
        };
        let t = n.map(|x| x * along);
        match shift {
            Some(s) if (0..3).any(|i| (s[i] - t[i]).abs() > TOLERANCE) => {
                return Err("its faces moved differently: its motion is not read".into());
            }
            Some(_) => {}
            None => shift = Some(t),
        }
        for piece in pieces {
            let q = faces::inner_point(piece).ok_or("a moved face has no inside point")?;
            moved.push(face_ref([0, 1, 2].map(|i| q[i] - t[i]), "Plane"));
        }
    }
    let t = shift.ok_or("its faces were not read")?.map(|x| x * CM);
    Ok(json!({"faces": moved, "transform": [
        [1.0, 0.0, 0.0, t[0]],
        [0.0, 1.0, 0.0, t[1]],
        [0.0, 0.0, 1.0, t[2]],
        [0.0, 0.0, 0.0, 1.0],
    ]}))
}

#[cfg(test)]
mod move_faces_tests {
    use super::super::edges::SketchLine;
    use super::super::faces::{MARKER, StoredFace};
    use super::{move_faces, move_walls};

    /// A record naming the wall of place `place` (a side of an extrusion:
    /// the place, -1, 0) of feature 135.
    fn wall_record(place: u32) -> Vec<u8> {
        let mut d: Vec<u8> = vec![0; 8];
        d.extend_from_slice(&MARKER);
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&[0x80, 0x80, 0x00, 0x00, 0x82, 0x80, 0x85, 0x00]);
        for v in [135, 0x512d_84c4, place, u32::MAX, 0] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&[0; 32]);
        d
    }

    /// Two walls of a cut on z = 11 mm, from lines of its sketch on
    /// z = 6 mm: moved 5 mm along z. The first record's wall, on its own
    /// line, tells the direction only; alone it is no moved face. A wall
    /// whose sketch line lies elsewhere is not read.
    #[test]
    fn a_cut_s_walls_moved_from_their_sketch_lines() {
        let wall = |place: i64, x: f64, z: f64| StoredFace {
            ids: vec![vec![83, 135, 0x512d_84c4, 0, place, -1, 0]],
            plane: Some(([0.0, 0.0, z], [0.0, 0.0, 1.0])),
            loops: vec![vec![
                [x, 0.0, z],
                [x + 0.01, 0.0, z],
                [x + 0.01, 0.01, z],
                [x, 0.01, z],
            ]],
            ..StoredFace::default()
        };
        let stored = [
            wall(3, 0.0, 0.02),
            wall(10, 0.02, 0.011),
            wall(14, 0.04, 0.011),
        ];
        let line = |x: f64, z: f64| SketchLine {
            start: [x, 0.0, z],
            end: [x + 0.01, 0.0, z],
            normal: [0.0, 1.0, 0.0],
        };
        let lines = [line(0.0, 0.02), line(0.02, 0.006), line(0.04, 0.006)];
        let d = [wall_record(3), wall_record(10), wall_record(14)].concat();
        let read = |d: &[u8], lines: &[SketchLine]| {
            move_walls(d, (0, d.len()), Some(0.005), &stored, lines, &[])
        };
        let detail = read(&d, &lines).expect("the move");
        let faces = detail["faces"].as_array().unwrap();
        assert_eq!(faces.len(), 2, "{detail}");
        for f in faces {
            let z = f["point_on_face"][2].as_f64().unwrap();
            assert!((z - 0.6).abs() < 1e-9, "{detail}");
        }
        let t = &detail["transform"];
        assert!((t[2][3].as_f64().unwrap() - 0.5).abs() < 1e-9, "{t}");
        assert!(read(&wall_record(3), &lines).is_err());
        assert!(read(&d, &lines[..2]).is_ok(), "one line made both");
        assert!(read(&d, &lines[..1]).is_err());
    }

    fn square(z: f64, id: i64) -> StoredFace {
        let s = 0.01;
        StoredFace {
            ids: vec![vec![52, 22, 0x668c_e529, 0, id]],
            plane: Some(([0.0, 0.0, z], [0.0, 0.0, 1.0])),
            loops: vec![vec![[0.0, 0.0, z], [s, 0.0, z], [s, s, z], [0.0, s, z]]],
            ..StoredFace::default()
        }
    }

    /// A record naming face 3 of the imported feature 22, whose stored
    /// face lies 1 mm below the imported one: the face named inside the
    /// imported face, moved by −1 mm along z (−0.1 cm); a stored face
    /// 2 mm away or no distance: not read.
    #[test]
    fn a_face_moved_along_its_normal() {
        let mut d: Vec<u8> = vec![0; 8];
        d.extend_from_slice(&MARKER);
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&[0x82, 0x80, 0x00, 0x00, 0x84, 0x80, 0x6c, 0x0b]);
        d.extend_from_slice(&22u32.to_le_bytes());
        d.extend_from_slice(&0x668c_e529u32.to_le_bytes());
        d.extend_from_slice(&3u32.to_le_bytes());
        d.extend_from_slice(&[0; 32]);
        let imported = [square(0.02, 3), square(0.0, 4)];
        let stored = [square(0.019, 3), square(0.0, 4)];
        let detail = move_faces(&d, (0, d.len()), Some(0.001), &imported, &stored, &[]).unwrap();
        let faces = detail["faces"].as_array().unwrap();
        assert_eq!(faces.len(), 1);
        let p = faces[0]["point_on_face"].as_array().unwrap();
        assert!((p[2].as_f64().unwrap() - 2.0).abs() < 1e-9, "{p:?}");
        let t = &detail["transform"];
        assert!((t[2][3].as_f64().unwrap() + 0.1).abs() < 1e-9, "{t}");
        assert_eq!(t[0][3], 0.0);
        assert_eq!(t[1][3], 0.0);
        let far = [square(0.018, 3)];
        assert!(move_faces(&d, (0, d.len()), Some(0.001), &imported, &far, &[]).is_err());
        assert!(move_faces(&d, (0, d.len()), None, &imported, &stored, &[]).is_err());
    }
}

#[cfg(test)]
mod surface_offset_tests {
    use super::super::faces::{MARKER, StoredFace};
    use super::surface_offset;

    /// A record naming face 3 of feature 22 and a planar stored face of
    /// that name: one face reference, inside the face, and the distance
    /// (0 m copies it); no record: not read.
    #[test]
    fn a_surface_offset_of_a_planar_face() {
        let mut d: Vec<u8> = vec![0; 8];
        d.extend_from_slice(&MARKER);
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&[0x82, 0x80, 0x00, 0x00, 0x84, 0x80, 0x6c, 0x0b]);
        d.extend_from_slice(&22u32.to_le_bytes());
        d.extend_from_slice(&0x668c_e529u32.to_le_bytes());
        d.extend_from_slice(&3u32.to_le_bytes());
        d.extend_from_slice(&[0; 32]);
        let s = 0.01;
        let face = StoredFace {
            ids: vec![vec![52, 22, 0x668c_e529, 0, 3]],
            plane: Some(([0.0, 0.0, 0.0], [0.0, 0.0, 1.0])),
            loops: vec![vec![
                [0.0, 0.0, 0.0],
                [s, 0.0, 0.0],
                [s, s, 0.0],
                [0.0, s, 0.0],
            ]],
            ..StoredFace::default()
        };
        let stored = [face];
        // 3 mm in the file's metres, in centimetres.
        let detail = surface_offset(&d, (0, d.len()), 0.003, &stored, &[]).unwrap();
        let faces = detail["faces"].as_array().unwrap();
        assert_eq!(faces.len(), 1);
        assert_eq!(faces[0]["geometry"]["type"], "Plane");
        let p: Vec<f64> = faces[0]["point_on_face"]
            .as_array()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert!(p[2].abs() < 1e-7, "{p:?}");
        assert!(p[..2].iter().all(|x| *x > 0.0 && *x < 1.0), "{p:?}");
        let distance = detail["distance"]["value"].as_f64().unwrap();
        assert!((distance - 0.3).abs() < 1e-7, "{distance}");
        let copy = surface_offset(&d, (0, d.len()), 0.0, &stored, &[]).unwrap();
        assert_eq!(copy["distance"]["value"], 0.0);
        assert!(surface_offset(&[0; 64], (0, 64), 0.0, &[], &[]).is_err());
    }
}
