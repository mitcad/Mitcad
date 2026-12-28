// SPDX-License-Identifier: MIT
//! Move Face (`moMoveFace_c`), by what its own record says (mitcad#6526).
//!
//! The record holds, after its header, in this order:
//!
//! - its distance (f64, metres) and its angle (f64, radians; 2° where it
//!   turns nothing), the one its first dimension drives equal to that
//!   dimension's value;
//! - what it does (u32): 0 each face offset along its own normal, 1 the
//!   faces moved along a direction, 2 the faces turned about an axis;
//! - its direction: a u16 0 where it names none, else an object of its own
//!   (`moDirectionSpec_c`, with the edge or face it runs along);
//! - whether it goes the other way (u32 0 or 1), a u32 1, the count of its
//!   faces (u16) and the faces (`moCompFace_c`), each with its face's record
//!   ([`super::faces`]).
//!
//! Its first dimension keeps where it is measured: a distance from a point
//! of the first face to where that point goes, an angle from such a point to
//! where it goes and the point of the axis between them. That is the motion
//! itself: which way along the direction, and which way round the axis *(29
//! moves of thirteen parts of the private corpus and NIST's CTC 3: 24
//! offsets, four moved along a direction, one turned by 1°; every offset
//! that says 1 for the other way goes into its body, all three that say 0
//! out of it)*.
//!
//! A face is named to the replay where it lay before the move: a stored face
//! moved back by this move and by the later ones that name it too, else the
//! imported body's face, or the face an extrusion before it made
//! ([`super::made_faces`]), moved on by the earlier ones.
//!
//! Lengths are in metres.

use serde_json::{Value, json};

use super::archive;
use super::design::StoredFaces;
use super::faces::{self, FaceKey, StoredFace, V, dot, unit};
use super::made_faces::{Extruded, made_face};

/// How near two values of the record have to agree: the import's geometric
/// tolerance (0.01 mm, mitcad#224), and the angle that is at 100 mm.
const TOLERANCE: f64 = 1e-5;
const ANGLE_TOLERANCE: f64 = 1e-4;

/// The most faces a move is read with.
const MAX_FACES: u16 = 1000;

/// What a move does to its faces.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Motion {
    /// Each along its own outward normal.
    Offset(f64),
    Shift(V),
    /// About the axis through `point`, by `angle` counter-clockwise.
    Turn {
        point: V,
        axis: V,
        angle: f64,
    },
}

/// A move as its record tells it.
#[derive(Debug, Clone, PartialEq)]
pub struct Moved {
    pub motion: Motion,
    pub faces: Vec<FaceKey>,
    /// How the point its distance is measured from moves (an offset's: the
    /// first face's normal has to agree with it).
    measured: V,
    /// Suppressed in the configuration: the stored bodies do not have it.
    pub suppressed: bool,
}

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}

/// `v` turned about the unit `axis` by `angle`.
fn turned(v: V, axis: V, angle: f64) -> V {
    let (s, c) = angle.sin_cos();
    let (n, d) = (cross(axis, v), dot(axis, v) * (1.0 - c));
    [0, 1, 2].map(|i| v[i] * c + n[i] * s + axis[i] * d)
}

impl Motion {
    /// Where the point `p` of a face with the outward normal `n` there goes
    /// (`forward`) or came from, and the normal there.
    fn apply(&self, (p, n): (V, V), forward: bool) -> (V, V) {
        let sign = if forward { 1.0 } else { -1.0 };
        match *self {
            Motion::Offset(d) => (add(p, n.map(|x| sign * d * x)), n),
            Motion::Shift(t) => (add(p, t.map(|x| sign * x)), n),
            Motion::Turn { point, axis, angle } => (
                add(point, turned(sub(p, point), axis, sign * angle)),
                turned(n, axis, sign * angle),
            ),
        }
    }

    /// The motion as the replay's matrix (rows; its translation in cm).
    fn matrix(&self) -> Option<Value> {
        let (columns, t) = match *self {
            Motion::Offset(_) => return None,
            Motion::Shift(t) => ([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], t),
            Motion::Turn { point, axis, angle } => {
                let turn = |v: V| turned(v, axis, angle);
                (
                    [
                        turn([1.0, 0.0, 0.0]),
                        turn([0.0, 1.0, 0.0]),
                        turn([0.0, 0.0, 1.0]),
                    ],
                    sub(point, turn(point)),
                )
            }
        };
        let mut rows: Vec<Value> = (0..3)
            .map(|r| json!([columns[0][r], columns[1][r], columns[2][r], t[r] * 100.0]))
            .collect();
        rows.push(json!([0.0, 0.0, 0.0, 1.0]));
        Some(Value::Array(rows))
    }
}

/// The place after the list's count where the faces of a move start, found
/// from `from` on: the way it goes, a u32 1, the count and a face object.
/// Returns whether it goes the other way, the count and that place.
fn face_list(d: &[u8], from: usize, to: usize) -> Option<(bool, u16, usize)> {
    (from..to.saturating_sub(12)).find_map(|q| {
        let flip = archive::u32_at(d, q).filter(|&f| f <= 1)?;
        let count = archive::u16_at(d, q + 8).filter(|n| (1..=MAX_FACES).contains(n))?;
        if archive::u32_at(d, q + 4)? != 1 {
            return None;
        }
        // The face object: its class (declared here, or a tag), the class of
        // what it holds and a u32 2.
        let tag = archive::u16_at(d, q + 10)?;
        let inner = if tag == 0xffff {
            let name = usize::from(archive::u16_at(d, q + 14)?);
            (d.get(q + 16..q + 16 + name)? == b"moCompFace_c").then_some(q + 16 + name)?
        } else {
            (tag >= 0x8000).then_some(q + 12)?
        };
        let held = archive::u16_at(d, inner)?;
        (held >= 0x8000 && archive::u32_at(d, inner + 2)? == 2).then_some((
            flip == 1,
            count,
            q + 10,
        ))
    })
}

/// The `N` points at `d[at..to]`.
pub fn points<const N: usize>(d: &[u8], at: usize, to: usize) -> Option<[V; N]> {
    let mut points = [[0.0; 3]; N];
    for (k, x) in points.iter_mut().flatten().enumerate() {
        let q = at + 8 * k;
        *x = archive::f64_at(d, q).filter(|x| q + 8 <= to && x.is_finite() && x.abs() < 1e3)?;
    }
    Some(points)
}

/// The move whose record is `d[from..to]`: `dimension` is where its first
/// dimension's points lie ([`archive::measured_offset`]) and its value.
pub fn read(
    d: &[u8],
    from: usize,
    to: usize,
    dimension: Option<(usize, f64)>,
) -> Result<Moved, String> {
    let to = to.min(d.len());
    let (at, value) = dimension
        .filter(|(at, v)| *at > from && *at < to && *v != 0.0)
        .ok_or("its distance was not read")?;
    // What it does: after its two values, one of them the dimension's.
    let same = |x: Option<f64>| x.is_some_and(|x| (x - value).abs() < 1e-12);
    let (kind, after) = (from..at.saturating_sub(24))
        .find_map(|q| {
            let kind = archive::u32_at(d, q + 16).filter(|&k| k <= 2)?;
            let angle = archive::f64_at(d, q + 8).filter(|a| *a > 1e-9 && *a < 7.0)?;
            archive::f64_at(d, q).filter(|x| x.is_finite() && x.abs() < 1e3)?;
            let own = if kind == 2 {
                same(Some(angle))
            } else {
                same(archive::f64_at(d, q))
            };
            own.then_some((kind, q + 20))
        })
        .ok_or("what it does to its faces was not read")?;
    let (other_way, count, start) = face_list(d, after, at).ok_or("its faces were not read")?;
    let faces: Vec<FaceKey> = faces::faces_named(d, start, at)
        .into_iter()
        .take(usize::from(count))
        .collect();
    if faces.is_empty() {
        return Err("its faces were not read".into());
    }
    let not_measured = "where its dimension is measured was not read";
    let (motion, measured) = if kind == 2 {
        // A point of the first face, where it goes, and the axis' point.
        let [before, after, point] = points::<3>(d, at, to).ok_or(not_measured)?;
        let (a, b) = (sub(before, point), sub(after, point));
        let normal = cross(a, b);
        let turned = length(normal).atan2(dot(a, b));
        let axis = unit(normal)
            .filter(|_| {
                length(a) > TOLERANCE
                    && length(b) > TOLERANCE
                    && (turned - value.abs()).abs() < ANGLE_TOLERANCE
            })
            .ok_or(not_measured)?;
        let angle = value.abs();
        (Motion::Turn { point, axis, angle }, [0.0; 3])
    } else {
        let t = points::<2>(d, at, to)
            .map(|[before, after]| sub(after, before))
            .filter(|t| (length(*t) - value.abs()).abs() < TOLERANCE / 10.0)
            .ok_or(not_measured)?;
        if kind == 1 {
            (Motion::Shift(t), t)
        } else {
            let out = if other_way { -value } else { value };
            (Motion::Offset(out), t)
        }
    };
    Ok(Moved {
        motion,
        faces,
        measured,
        suppressed: false,
    })
}

/// Which way a face looks at the point `p` on it: a flat face's normal, a
/// round one's away from its axis or towards it.
fn outward(face: &StoredFace, p: V) -> Option<V> {
    if let Some((_, n)) = face.plane {
        return Some(n);
    }
    let cone = face.cone?;
    let w = sub(p, cone.origin);
    let h = dot(w, cone.axis);
    let radial = unit(sub(w, cone.axis.map(|x| h * x)))?;
    let (s, c) = cone.half_angle.sin_cos();
    let n = [0, 1, 2].map(|i| radial[i] * c - cone.axis[i] * s);
    Some(if cone.material_inside {
        n
    } else {
        n.map(|x| -x)
    })
}

/// The faces a move takes as the replay finds them before it: a point inside
/// each, its outward normal there and its surface.
fn before(
    key: &FaceKey,
    this: &Moved,
    earlier: &[Moved],
    later: &[Moved],
    stored: &StoredFaces,
    extruded: &[Extruded],
) -> Result<Vec<(V, V, &'static str)>, String> {
    // The motions of the moves that take the face too: the stored face by
    // its name, one no longer stored by the same feature's same place.
    let taking = |moves: &[Moved], face: Option<&StoredFace>| -> Vec<Motion> {
        let same = |k: &FaceKey| match face {
            Some(f) => f.ids.iter().any(|id| k.names(id)),
            None => {
                (k.feature, k.stamp, &k.from, k.tail.first())
                    == (key.feature, key.stamp, &key.from, key.tail.first())
            }
        };
        moves
            .iter()
            .filter(|m| !m.suppressed && m.faces.iter().any(same))
            .map(|m| m.motion)
            .collect()
    };
    let now = faces::named(key, &stored.faces);
    let there = !now.is_empty();
    let found = if there {
        now
    } else {
        faces::named(key, &stored.imported_faces)
    };
    if found.is_empty() {
        let made = made_face(key, extruded, &stored.faces)
            .ok_or("a face it moves is not on the stored bodies (a later feature changed it)")?;
        let mut at = (made.point, made.normal);
        for m in taking(earlier, None) {
            at = m.apply(at, true);
        }
        return Ok(vec![(at.0, at.1, "Plane")]);
    }
    found
        .into_iter()
        .map(|face| {
            let (surface, point) = stored
                .face_point(face)
                .ok_or("a moved face has no inside point")?;
            // Back from where it is stored, or on from the imported body.
            let mut undone = Vec::new();
            let mut done = Vec::new();
            if there {
                if !this.suppressed {
                    undone.push(this.motion);
                }
                undone.extend(taking(later, Some(face)));
            } else {
                done = taking(earlier, Some(face));
            }
            // A shift needs no normal.
            let normal = outward(face, point);
            let offsets = undone
                .iter()
                .chain(&done)
                .any(|m| matches!(m, Motion::Offset(_)));
            if normal.is_none() && offsets {
                return Err(
                    "a face it offsets is neither flat nor round: not translated yet".to_owned(),
                );
            }
            let mut at = (point, normal.unwrap_or_default());
            for m in undone.iter().rev() {
                at = m.apply(at, false);
            }
            for m in &done {
                at = m.apply(at, true);
            }
            Ok((at.0, at.1, surface))
        })
        .collect()
}

/// The move in the dump's form: the item's type and its detail
/// (`OffsetFacesFeature`, `MoveFaceFeature`). `earlier` and `later` are the
/// other moves of faces of the tree, in its order.
pub fn detail(
    moved: &Moved,
    earlier: &[Moved],
    later: &[Moved],
    stored: &StoredFaces,
    extruded: &[Extruded],
) -> Result<(&'static str, Value), String> {
    let mut references = Vec::new();
    for (k, key) in moved.faces.iter().enumerate() {
        for (point, normal, surface) in before(key, moved, earlier, later, stored, extruded)? {
            // The first face goes the way its distance is measured.
            if let Motion::Offset(d) = moved.motion
                && k == 0
                && surface == "Plane"
                && dot(normal, moved.measured) * d < 0.0
            {
                return Err("its distance does not go the way its first face does".to_owned());
            }
            references.push(super::dressup::face_ref(point, surface));
        }
    }
    Ok(match (moved.motion, moved.motion.matrix()) {
        (_, Some(matrix)) => (
            "MoveFaceFeature",
            json!({"faces": references, "transform": matrix}),
        ),
        (Motion::Offset(d), _) => (
            "OffsetFacesFeature",
            json!({"faces": references,
                   "distance": {"kind": "parameter", "value": d * 100.0, "unit": "cm"}}),
        ),
        _ => return Err("its motion was not read".to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::super::faces::{Cone, MARKER};
    use super::*;

    /// A record of a move: its values, what it does, whether it goes the
    /// other way, its faces' places (of feature 7) and, after the start of
    /// its dimension, the points it is measured between. Returns the bytes
    /// and where the points lie.
    fn record(
        (distance, angle): (f64, f64),
        kind: u32,
        other_way: u32,
        places: &[u32],
        points: &[V],
    ) -> (Vec<u8>, usize) {
        let mut d = vec![0u8; 40];
        d.extend_from_slice(&distance.to_le_bytes());
        d.extend_from_slice(&angle.to_le_bytes());
        d.extend_from_slice(&kind.to_le_bytes());
        if kind == 1 {
            // The edge it runs along, in an object of its own.
            d.extend_from_slice(b"\xff\xff\x01\x00\x11\x00moDirectionSpec_c");
            d.extend_from_slice(&[1, 0, 0, 0, 1, 0]);
            entry(&mut d, 99);
            d.extend_from_slice(&3u32.to_le_bytes());
        } else {
            d.extend_from_slice(&[0, 0]);
        }
        d.extend_from_slice(&other_way.to_le_bytes());
        d.extend_from_slice(&1u32.to_le_bytes());
        d.extend_from_slice(&(places.len() as u16).to_le_bytes());
        for (k, &place) in places.iter().enumerate() {
            if k == 0 {
                d.extend_from_slice(b"\xff\xff\x01\x00\x0c\x00moCompFace_c");
            } else {
                d.extend_from_slice(&[0x8a, 0x83]);
            }
            d.extend_from_slice(&[0x2b, 0x80, 2, 0, 0, 0, 0, 0, 0, 0x40]);
            entry(&mut d, place);
        }
        d.extend_from_slice(&[0; 29]);
        let at = d.len();
        for v in points.iter().flatten() {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&[0; 64]);
        (d, at)
    }

    fn entry(d: &mut Vec<u8>, place: u32) {
        d.extend_from_slice(&MARKER);
        d.extend_from_slice(&[0, 0]);
        d.extend_from_slice(&[0x80, 0x80, 0x00, 0x00, 0x82, 0x80, 0x85, 0x00]);
        for v in [7, 0x512d_84c4, place] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&[0; 32]);
    }

    fn id(place: i64) -> Vec<Vec<i64>> {
        vec![vec![83, 7, 0x512d_84c4, 0, place]]
    }

    /// A flat square face 10 mm wide at the height `z`, looking up.
    fn square(place: i64, z: f64) -> StoredFace {
        let s = 0.01;
        StoredFace {
            ids: id(place),
            plane: Some(([0.0, 0.0, z], [0.0, 0.0, 1.0])),
            loops: vec![vec![[0.0, 0.0, z], [s, 0.0, z], [s, s, z], [0.0, s, z]]],
            ..StoredFace::default()
        }
    }

    fn with(faces: Vec<StoredFace>) -> StoredFaces {
        StoredFaces {
            surface_points: faces.iter().map(|_| ("plane", None)).collect(),
            faces,
            ..StoredFaces::default()
        }
    }

    fn point(detail: &Value, k: usize) -> V {
        [0, 1, 2].map(|i| {
            detail["faces"][k]["point_on_face"][i]
                .as_f64()
                .unwrap_or(f64::NAN)
        })
    }

    fn near(a: V, b: V) -> bool {
        length(sub(a, b)) < 1e-9
    }

    const DEFAULT_ANGLE: f64 = 0.034_906_585;

    /// A face offset 2 mm into its body, from z = 20 to 18 mm, and offset
    /// again by a later move, 1 mm out: each is named where it lay before.
    #[test]
    fn an_offset_face_is_named_where_it_lay_before() {
        let (d, at) = record(
            (0.002, DEFAULT_ANGLE),
            0,
            1,
            &[3],
            &[[0.0, 0.0, 0.02], [0.0, 0.0, 0.018]],
        );
        let first = read(&d, 0, d.len(), Some((at, 0.002))).expect("the move");
        assert_eq!(first.motion, Motion::Offset(-0.002));
        assert_eq!(first.faces.len(), 1);
        let (d, at) = record(
            (0.001, DEFAULT_ANGLE),
            0,
            0,
            &[3],
            &[[0.0, 0.0, 0.018], [0.0, 0.0, 0.019]],
        );
        let second = read(&d, 0, d.len(), Some((at, 0.001))).expect("the move");
        let stored = with(vec![square(3, 0.019), square(4, 0.0)]);
        let (kind, a) =
            detail(&first, &[], std::slice::from_ref(&second), &stored, &[]).expect("the detail");
        assert_eq!(kind, "OffsetFacesFeature");
        assert!((point(&a, 0)[2] - 2.0).abs() < 1e-9, "{a}");
        assert!((a["distance"]["value"].as_f64().unwrap() + 0.2).abs() < 1e-12);
        let (_, b) =
            detail(&second, std::slice::from_ref(&first), &[], &stored, &[]).expect("the detail");
        assert!((point(&b, 0)[2] - 1.8).abs() < 1e-9, "{b}");
        // Gone from the stored bodies, there on the imported one.
        let stored = StoredFaces {
            imported_faces: vec![square(3, 0.02)],
            imported_points: vec![("plane", None)],
            ..with(vec![square(4, 0.0)])
        };
        let (_, b) =
            detail(&second, std::slice::from_ref(&first), &[], &stored, &[]).expect("the detail");
        assert!((point(&b, 0)[2] - 1.8).abs() < 1e-9, "{b}");
        assert!(detail(&second, &[], &[], &with(vec![square(4, 0.0)]), &[]).is_err());
        // A distance measured against the way the face goes.
        let (d, at) = record(
            (0.002, DEFAULT_ANGLE),
            0,
            1,
            &[3],
            &[[0.0, 0.0, 0.018], [0.0, 0.0, 0.02]],
        );
        let wrong = read(&d, 0, d.len(), Some((at, 0.002))).expect("the move");
        assert!(detail(&wrong, &[], &[], &with(vec![square(3, 0.018)]), &[]).is_err());
    }

    /// A dimension keeps its points a fixed way after its value, in each
    /// layout of its node; a scan would take the zeros before them for the
    /// first coordinate.
    #[test]
    fn a_dimension_s_points_lie_after_its_value() {
        for (between, pad) in [
            (&[0u8, 0, 0, 0, 0xff, 0xfe, 0xff, 0, 0, 0][..], 16),
            (&[0; 6][..], 14),
            (&[0; 2][..], 14),
        ] {
            let mut d = vec![0x05, 0x80, 0xff, 0xfe, 0xff, 2, b'D', 0, b'1', 0];
            let end = d.len();
            d.extend_from_slice(&[0, 0, 0, 0, 0, 0, 0, 0x40, 0xff, 0xff, 0xff, 0xff]);
            d.extend_from_slice(between);
            d.extend_from_slice(&0.001f64.to_le_bytes());
            d.extend_from_slice(&[0, 0, 0, 0x4e, 1, 0, 0]);
            d.extend_from_slice(&vec![0; pad]);
            let at = d.len();
            for v in [0.0f64, 0.0, 0.0, 0.001, 0.0, 0.0] {
                d.extend_from_slice(&v.to_le_bytes());
            }
            let node = archive::Node {
                name: "D1".to_owned(),
                class: None,
                reference: None,
                start: 0,
                end,
                code: 0x4000_0000,
                id: u32::MAX,
            };
            assert_eq!(archive::dimension_value(&d, &node), Some(0.001));
            assert_eq!(archive::measured_offset(&d, &node), Some(at));
            let to = d.len();
            assert_eq!(points(&d, at, to), Some([[0.0; 3], [0.001, 0.0, 0.0]]));
            assert_eq!(points::<3>(&d, at, to), None);
        }
    }

    /// A face turned by 90° about the line x = 10 mm, z = 0 along y.
    #[test]
    fn a_face_turned_about_an_edge() {
        let quarter = std::f64::consts::FRAC_PI_2;
        let (d, at) = record(
            (0.00254, quarter),
            2,
            1,
            &[3],
            &[[0.01, 0.0, 0.004], [0.014, 0.0, 0.0], [0.01, 0.0, 0.0]],
        );
        let moved = read(&d, 0, d.len(), Some((at, quarter))).expect("the move");
        // The point above the axis goes to +x: about +y.
        let Motion::Turn { axis, angle, .. } = moved.motion else {
            panic!("{moved:?}");
        };
        assert!(near(axis, [0.0, 1.0, 0.0]) && (angle - quarter).abs() < 1e-9);
        let m = moved.motion.matrix().expect("a matrix");
        let to = |p: V| {
            [0, 1, 2].map(|r| {
                (0..3)
                    .map(|c| m[r][c].as_f64().unwrap() * p[c])
                    .sum::<f64>()
                    + m[r][3].as_f64().unwrap()
            })
        };
        assert!(near(to([1.0, 0.7, 0.4]), [1.4, 0.7, 0.0]), "{m}");
        // The stored face looks along +x at x = 14 mm; before, up at z = 4.
        let wall = StoredFace {
            ids: id(3),
            plane: Some(([0.014, 0.0, 0.0], [1.0, 0.0, 0.0])),
            loops: vec![vec![
                [0.014, 0.0, 0.0],
                [0.014, 0.01, 0.0],
                [0.014, 0.01, -0.01],
                [0.014, 0.0, -0.01],
            ]],
            ..StoredFace::default()
        };
        let (_, v) = detail(&moved, &[], &[], &with(vec![wall]), &[]).expect("the detail");
        assert!(near(point(&v, 0), [1.5, 0.5, 0.4]), "{v}");
    }

    /// A hole's wall (radius 6 mm) offset 1 mm into its body: it was 5 mm.
    #[test]
    fn a_round_face_offset_along_its_radius() {
        let (d, at) = record(
            (0.001, DEFAULT_ANGLE),
            0,
            1,
            &[3],
            &[[0.005, 0.0, 0.0], [0.006, 0.0, 0.0]],
        );
        let moved = read(&d, 0, d.len(), Some((at, 0.001))).expect("the move");
        let wall = StoredFace {
            ids: id(3),
            cone: Some(Cone {
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radius: 0.006,
                half_angle: 0.0,
                material_inside: false,
            }),
            ..StoredFace::default()
        };
        let stored = StoredFaces {
            faces: vec![wall],
            surface_points: vec![("cylinder", Some([0.0, 0.006, 0.01]))],
            ..StoredFaces::default()
        };
        let (_, v) = detail(&moved, &[], &[], &stored, &[]).expect("the detail");
        assert_eq!(v["faces"][0]["geometry"]["type"], "Cylinder");
        assert!(near(point(&v, 0), [0.0, 0.5, 1.0]), "{v}");
        assert!((v["distance"]["value"].as_f64().unwrap() + 0.1).abs() < 1e-12);
    }
}
