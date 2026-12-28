// SPDX-License-Identifier: MIT
//! Body moves and copies (`moMoveCopyBody_c`, mitcad#2930): the transform
//! the record keeps and the body it names, as the dump's `MoveFeature`.
//!
//! The record keeps the transform as nine doubles of a rotation (row by
//! row), an eight-byte word and three doubles of a translation (metres)
//! *(the private corpus: six parts, translations of 2025 mm, 25 mm, 6 mm,
//! 1199.9 mm and a turn of 30° about z)*, and names the body by a face
//! record (`faces::faces_named`). Whether it copies stands in a word of the
//! record 196 bytes after the rotation's start ([`copies`], mitcad#6526);
//! in a record without it the stored bodies tell. A copy leaves its source where it was,
//! the copy where the transform puts it; a move leaves the body moved
//! only. The body before the move is found in the replay by points on its
//! edges there (`_f3d.edge_points`): the source's own for a copy, the
//! moved body's taken back for a move. Those of a move can be edges later
//! features made (NIST's FTC 10: a block moved right after its extrusion,
//! none of whose own corners is left), so a move also names the item that
//! made the body (`_f3d.producer`): the feature of the face its record
//! names it by. A body that none, or more than one, of the stored bodies is
//! (one a later deletion took away, one a later feature joined, a copy
//! joined to its source) is known by the features that made its named face
//! alone (`_bodies_by_makers`, `remove_bodies`, mitcad#6526).

use serde_json::{Value, json};

use super::design::{Cylinder, Plane, StoredBody, StoredFaces};
use super::edges::BlendEdge;
use super::faces;

/// A rotation (rows) and a translation (metres).
pub(crate) type Placement = ([[f64; 3]; 3], [f64; 3]);

fn f64_at(d: &[u8], at: usize) -> Option<f64> {
    Some(f64::from_le_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

/// Whether the move whose rotation starts at `at` copies its bodies: the
/// word 196 bytes after it, followed by a 1 *(after the translation: a
/// scale of 1, the point it turns about, its angles and its distances, then
/// this word; the private corpus: 1 in six parts whose stored bodies hold
/// the copy, 0 in five whose bodies moved and in NIST's FTC 7 and FTC 10)*.
/// None where the words are not so.
fn copies(d: &[u8], at: usize, to: usize) -> Option<bool> {
    let word = |k: usize| (at + k + 4 <= to).then(|| super::archive::u32_at(d, at + k))?;
    match (word(196)?, word(200)?) {
        (flag @ (0 | 1), 1) => Some(flag == 1),
        _ => None,
    }
}

/// The first rotation in `d[from..to]` (nine doubles forming an
/// orthonormal matrix) followed by an eight-byte word and a translation
/// of finite doubles under 100 m, with where the rotation starts.
fn placement_at(d: &[u8], from: usize, to: usize) -> Option<(usize, Placement)> {
    let to = to.min(d.len());
    (from..to.saturating_sub(104)).find_map(|k| {
        let m: Vec<f64> = (0..9)
            .map(|i| f64_at(d, k + 8 * i))
            .collect::<Option<_>>()?;
        if !m.iter().all(|v| v.is_finite()) {
            return None;
        }
        let rows = [[m[0], m[1], m[2]], [m[3], m[4], m[5]], [m[6], m[7], m[8]]];
        let orthonormal = (0..3).all(|i| {
            (0..3).all(|j| {
                let d: f64 = (0..3).map(|c| rows[i][c] * rows[j][c]).sum();
                (d - if i == j { 1.0 } else { 0.0 }).abs() < 1e-9
            })
        });
        if !orthonormal {
            return None;
        }
        let t: Vec<f64> = (0..3)
            .map(|i| f64_at(d, k + 80 + 8 * i))
            .collect::<Option<_>>()?;
        t.iter()
            .all(|v| v.is_finite() && v.abs() < 100.0)
            .then(|| (k, (rows, [t[0], t[1], t[2]])))
    })
}

fn apply((m, t): &Placement, p: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| (0..3).map(|j| m[i][j] * p[j]).sum::<f64>() + t[i])
}

fn transposed((m, t): &Placement) -> Placement {
    (
        std::array::from_fn(|i| std::array::from_fn(|j| m[j][i])),
        *t,
    )
}

/// The inverse of a placement.
fn inverse(p: &Placement) -> Placement {
    let (mt, _) = transposed(p);
    let t = std::array::from_fn(|i| -(0..3).map(|j| mt[i][j] * p.1[j]).sum::<f64>());
    (mt, t)
}

/// The placement of a move whose record lies in `d[from..to]` where it moved
/// the part's one stored body as a whole (mitcad#6526): its rows and columns
/// read the same (a translation, a half turn), and no stored face carries the
/// move's own id (`own`), which a copy's faces do.
pub(crate) fn whole_move(
    d: &[u8],
    from: usize,
    to: usize,
    bodies: &[StoredBody],
    own: u32,
) -> Option<Placement> {
    let [body] = bodies else {
        return None;
    };
    if body.placed.is_some() || body.ids.iter().any(|id| id.get(1) == Some(&i64::from(own))) {
        return None;
    }
    placement_at(d, from, to)
        .filter(|(at, _)| copies(d, *at, to) != Some(true))
        .map(|(_, p)| p)
        .filter(|p| close(p, &transposed(p)))
}

/// The stored faces and edges as they lay before `moved` moved the body they
/// are on: for the features before it, whose sketches and planes the file
/// keeps where they were *(NIST's FTC 7: four holes placed before the part
/// is moved 120.65 mm, no point of whose sketches lies on a hole of the
/// moved body)*. The imported bodies' faces stay (the history starts from
/// them); the bodies' own surfaces are left out, so a face known by those
/// alone (a B-spline's point) is not found.
pub(crate) fn taken_back(stored: &StoredFaces, moved: &Placement) -> StoredFaces {
    let back = inverse(moved);
    let at = |p: [f64; 3]| apply(&back, p);
    let turned = |v: [f64; 3]| apply(&(back.0, [0.0; 3]), v);
    let edge = |e: &BlendEdge| e.placed(&at, &turned);
    StoredFaces {
        cylinders: stored
            .cylinders
            .iter()
            .map(|c| Cylinder {
                origin: at(c.origin),
                axis: turned(c.axis),
                ..*c
            })
            .collect(),
        planes: stored
            .planes
            .iter()
            .map(|p| Plane {
                origin: at(p.origin),
                normal: turned(p.normal),
            })
            .collect(),
        fillets: stored.fillets.iter().map(edge).collect(),
        chamfers: stored.chamfers.iter().map(edge).collect(),
        faces: stored
            .faces
            .iter()
            .map(|f| faces::StoredFace {
                ids: f.ids.clone(),
                plane: f.plane.map(|(p, n)| (at(p), turned(n))),
                cone: f.cone.map(|c| faces::Cone {
                    origin: at(c.origin),
                    axis: turned(c.axis),
                    ..c
                }),
                loops: f
                    .loops
                    .iter()
                    .map(|l| l.iter().map(|&p| at(p)).collect())
                    .collect(),
            })
            .collect(),
        surface_points: stored
            .surface_points
            .iter()
            .map(|&(kind, p)| (kind, p.map(at)))
            .collect(),
        lost: Vec::new(),
        swallowed: Vec::new(),
        rolled_over: Vec::new(),
        bodies: stored
            .bodies
            .iter()
            .map(|b| StoredBody {
                ids: b.ids.clone(),
                points: b.points.iter().map(|&p| at(p)).collect(),
                placed: b.placed,
            })
            .collect(),
        final_at: Vec::new(),
        final_bodies: Vec::new(),
        ..stored.clone()
    }
}

/// The stored faces and edges as they lay before a scale by `factor`, the same
/// along every axis, about `centre` (metres) scaled the part's one body: for
/// the features before it, as [`taken_back`] (mitcad#6547).
pub(crate) fn scaled_back(stored: &StoredFaces, centre: [f64; 3], factor: f64) -> StoredFaces {
    let back = 1.0 / factor;
    let at = |p: [f64; 3]| -> [f64; 3] {
        std::array::from_fn(|i| centre[i] + back * (p[i] - centre[i]))
    };
    let edge = |e: &BlendEdge| e.scaled(centre, back);
    StoredFaces {
        cylinders: stored
            .cylinders
            .iter()
            .map(|c| Cylinder {
                origin: at(c.origin),
                radius: c.radius * back,
                ..*c
            })
            .collect(),
        planes: stored
            .planes
            .iter()
            .map(|p| Plane {
                origin: at(p.origin),
                ..*p
            })
            .collect(),
        fillets: stored.fillets.iter().map(edge).collect(),
        chamfers: stored.chamfers.iter().map(edge).collect(),
        faces: stored
            .faces
            .iter()
            .map(|f| faces::StoredFace {
                ids: f.ids.clone(),
                plane: f.plane.map(|(p, n)| (at(p), n)),
                cone: f.cone.map(|c| faces::Cone {
                    origin: at(c.origin),
                    radius: c.radius * back,
                    ..c
                }),
                loops: f
                    .loops
                    .iter()
                    .map(|l| l.iter().map(|&p| at(p)).collect())
                    .collect(),
            })
            .collect(),
        surface_points: stored
            .surface_points
            .iter()
            .map(|&(kind, p)| (kind, p.map(at)))
            .collect(),
        lost: Vec::new(),
        swallowed: Vec::new(),
        rolled_over: Vec::new(),
        bodies: stored
            .bodies
            .iter()
            .map(|b| StoredBody {
                ids: b.ids.clone(),
                points: b.points.iter().map(|&p| at(p)).collect(),
                placed: b.placed,
            })
            .collect(),
        final_at: Vec::new(),
        final_bodies: Vec::new(),
        ..stored.clone()
    }
}

/// Where `point` lay before `moved` moved it.
pub(crate) fn point_back(moved: &Placement, point: [f64; 3]) -> [f64; 3] {
    apply(&inverse(moved), point)
}

/// How near two points of the stored bodies may lie and be one (metres).
const NEAR: f64 = 1e-6;

/// Whether every one of `points` lies on one of `body`'s.
fn holds(body: &StoredBody, points: &[[f64; 3]]) -> bool {
    !points.is_empty()
        && points.iter().all(|p| {
            body.points
                .iter()
                .any(|q| (0..3).map(|i| (p[i] - q[i]).powi(2)).sum::<f64>().sqrt() < NEAR)
        })
}

/// The dump's detail of a body move or copy whose record lies in
/// `d[from..to]`, against the stored bodies. `maker` gives the timeline item
/// of a feature read before it, by the feature's id.
pub(crate) fn move_detail(
    d: &[u8],
    from: usize,
    to: usize,
    bodies: &[StoredBody],
    own: Option<u32>,
    maker: &dyn Fn(u32) -> Option<i64>,
) -> Result<Value, String> {
    let (at, placement) = placement_at(d, from, to).ok_or_else(|| {
        "its record keeps no transform: the body is placed by the geometry it is aligned to"
            .to_owned()
    })?;
    let copies = copies(d, at, to);
    let keys = faces::faces_named(d, from, to);
    let named: Vec<usize> = (0..bodies.len())
        .filter(|&b| {
            bodies[b]
                .ids
                .iter()
                .any(|id| keys.iter().any(|k| k.names(id)))
        })
        .collect();
    if named.is_empty() {
        // The source changed by later features (its named face gone): the
        // copy, the one body whose faces the move's own id names, taken
        // back.
        let made: Vec<usize> = (0..bodies.len())
            .filter(|&b| {
                own.is_some_and(|own| {
                    bodies[b]
                        .ids
                        .iter()
                        .any(|id| id.get(1) == Some(&i64::from(own)))
                })
            })
            .collect();
        let [c] = made[..] else {
            return by_makers(&keys, &placement, copies, maker).unwrap_or_else(|| {
                Err("the body it moves was not found among the stored bodies".to_owned())
            });
        };
        let back = inverse(&placement);
        let before: Vec<[f64; 3]> = bodies[c].points.iter().map(|&q| apply(&back, q)).collect();
        return Ok(detail(&before, &placement, true));
    }
    // A copy: a named body that the transform (as the record keeps it, or
    // its rows as columns) puts onto another stored body.
    for &s in named.iter().filter(|_| copies != Some(false)) {
        for p in [placement, transposed(&placement)] {
            let moved: Vec<[f64; 3]> = bodies[s].points.iter().map(|&q| apply(&p, q)).collect();
            let onto = (0..bodies.len()).any(|c| c != s && holds(&bodies[c], &moved));
            if onto {
                return Ok(detail(&bodies[s].points, &p, true));
            }
        }
    }
    // A move: the one named body, taken back to where it was. The body's
    // own placement, where the file keeps it, settles which way the rows
    // read; else as the record keeps them.
    let [b] = named[..] else {
        return by_makers(&keys, &placement, copies, maker).unwrap_or_else(|| {
            Err("several stored bodies carry the moved body's faces".to_owned())
        });
    };
    // A copy that later features changed: its source stays where it is.
    if copies == Some(true) {
        return Ok(detail(&bodies[b].points, &placement, true));
    }
    let p = match bodies[b].placed {
        Some(own) if close(&transposed(&placement), &own) && !close(&placement, &own) => {
            transposed(&placement)
        }
        _ => placement,
    };
    let back = inverse(&p);
    let before: Vec<[f64; 3]> = bodies[b].points.iter().map(|&q| apply(&back, q)).collect();
    let mut moved = detail(&before, &p, false);
    let producer = keys
        .iter()
        .filter(|k| bodies[b].ids.iter().any(|id| k.names(id)))
        .find_map(|k| maker(k.feature));
    if let Some(item) = producer {
        moved["inputEntities"][0]["_f3d"]["producer"] = json!(item);
    }
    Ok(moved)
}

/// The detail of a move whose bodies the stored ones do not settle: each
/// body by the timeline items that made the face the record names it by
/// (`super::remove_bodies`). None where the record does not say whether it
/// copies, or names no body; an error where its rotation reads otherwise by
/// rows than by columns, which only the stored bodies tell.
fn by_makers(
    keys: &[faces::FaceKey],
    placement: &Placement,
    copies: Option<bool>,
    maker: &dyn Fn(u32) -> Option<i64>,
) -> Option<Result<Value, String>> {
    let copy = copies?;
    if keys.is_empty() {
        return None;
    }
    if !close(placement, &transposed(placement)) {
        return Some(Err(
            "which way it turns its body is not told by the stored bodies".to_owned(),
        ));
    }
    let bodies: Option<Vec<Vec<i64>>> = keys
        .iter()
        .map(|key| super::remove_bodies::makers_of(key, maker))
        .collect();
    Some(match bodies {
        Some(bodies) => {
            let mut moved = detail(&[], placement, copy);
            moved["inputEntities"] = json!([]);
            moved["_bodies_by_makers"] = json!(bodies);
            Ok(moved)
        }
        None => Err("a body it moves was made by a feature that is not translated".to_owned()),
    })
}

/// How many points on its edges name the body to the replay.
const POINTS: usize = 8;

fn close(a: &Placement, b: &Placement) -> bool {
    (0..3).all(|i| (0..3).all(|j| (a.0[i][j] - b.0[i][j]).abs() < 1e-9))
        && (0..3).all(|i| (a.1[i] - b.1[i]).abs() < NEAR)
}

/// The `MoveFeature` detail: the body by points on its edges before the
/// move (cm), the transform as a 4×4 matrix with its translation in cm.
fn detail(points: &[[f64; 3]], (m, t): &Placement, copy: bool) -> Value {
    let cm = |v: f64| v * 100.0;
    let edge_points: Vec<[f64; 3]> = points.iter().take(POINTS).map(|p| p.map(cm)).collect();
    let rows: Vec<[f64; 4]> = (0..3)
        .map(|i| [m[i][0], m[i][1], m[i][2], cm(t[i])])
        .chain(std::iter::once([0.0, 0.0, 0.0, 1.0]))
        .collect();
    json!({
        "inputEntities": [{"kind": "body", "objectType": "BRepBody",
                           "_f3d": {"edge_points": edge_points}}],
        "transform": rows,
        "definition": {"_type": "MoveFeatureFreeMoveDefinition"},
        "_copy": copy,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::edges::{Along, ROUND};

    /// A record as the file lays it out: a face record naming the body,
    /// the rotation (identity), an eight-byte word and the translation
    /// (-2.025, 0, 0) m.
    fn record() -> Vec<u8> {
        let mut d = vec![0u8; 16];
        d.extend_from_slice(&faces::MARKER);
        d.extend_from_slice(&[
            0x00, 0x00, 0x9a, 0xc5, 0x00, 0x00, 0x34, 0x8b, 0x75, 0x2a, 0x37, 0x00, 0x00, 0x00,
            0xa8, 0x7f, 0x24, 0x65, 0x79, 0x01, 0x00, 0x00, 0x97, 0xc5, 0x00, 0x00, 0x34, 0x8b,
            0x75, 0x2a, 0x37, 0x00, 0x00, 0x00, 0xa8, 0x7f, 0x24, 0x65, 0x00, 0x00, 0x00, 0x00,
        ]);
        d.extend_from_slice(&[0u8; 24]);
        for v in [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0f64] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&[0x01, 0x00, 0x00, 0x00, 0x72, 0x00, 0x70, 0x00]);
        for v in [-2.025, 0.0, 0.0f64] {
            d.extend_from_slice(&v.to_le_bytes());
        }
        d.extend_from_slice(&1.0f64.to_le_bytes());
        d.extend_from_slice(&[0u8; 64]);
        d
    }

    /// The stored face id the record's face key names.
    fn named_id(d: &[u8]) -> Vec<i64> {
        let key = faces::faces_named(d, 0, d.len())
            .into_iter()
            .next()
            .expect("the record names a face");
        let mut id = vec![72, i64::from(key.feature), i64::from(key.stamp), 0];
        id.extend(&key.tail);
        assert!(key.names(&id), "{key:?}");
        id
    }

    /// A copy: the named body stays where it was, another stored body is
    /// it moved; the source is named by its own edges' points. A move: the
    /// named body is alone, moved; it is named by its points taken back.
    #[test]
    fn a_body_copy_and_a_body_move_by_the_stored_bodies() {
        let d = record();
        let id = named_id(&d);
        // The feature of the face the record names is item 3.
        let feature = u32::try_from(id[1]).expect("an id");
        let maker = |f: u32| (f == feature).then_some(3);
        let points = vec![[1.0, 0.0, 0.0], [1.1, 0.2, 0.0], [1.0, 0.2, 0.019]];
        let moved: Vec<[f64; 3]> = points.iter().map(|p| [p[0] - 2.025, p[1], p[2]]).collect();
        let source = StoredBody {
            ids: vec![id.clone()],
            points: points.clone(),
            placed: None,
        };
        let copy = StoredBody {
            ids: vec![vec![72, 900, 1, 0, 1]],
            points: moved.clone(),
            placed: None,
        };
        let v = move_detail(&d, 0, d.len(), &[source, copy.clone()], None, &maker).unwrap();
        assert_eq!(v["_copy"], true, "{v}");
        assert!(v["inputEntities"][0]["_f3d"].get("producer").is_none());
        let at = v["inputEntities"][0]["_f3d"]["edge_points"][0].clone();
        assert_eq!(at, json!([100.0, 0.0, 0.0]));
        assert_eq!(v["transform"][0][3], json!(-202.5));
        // The body moved, no other body where it was moved to.
        let alone = StoredBody {
            ids: vec![id],
            points: moved,
            placed: None,
        };
        let v = move_detail(&d, 0, d.len(), std::slice::from_ref(&alone), None, &|_| {
            None
        })
        .unwrap();
        assert!(v["inputEntities"][0]["_f3d"].get("producer").is_none());
        let v = move_detail(&d, 0, d.len(), &[alone], None, &maker).unwrap();
        assert_eq!(v["_copy"], false, "{v}");
        assert_eq!(v["inputEntities"][0]["_f3d"]["producer"], 3, "{v}");
        let at: Vec<f64> =
            serde_json::from_value(v["inputEntities"][0]["_f3d"]["edge_points"][0].clone())
                .unwrap();
        assert!((at[0] - 100.0).abs() < 1e-9 && at[1].abs() < 1e-9, "{at:?}");
        // No stored body carries the named face (later features changed
        // the source): the copy, whose faces the move's own id (900)
        // names, taken back; without the id nothing is found.
        let other = StoredBody {
            ids: vec![vec![72, 55, 1, 0, 1]],
            points,
            placed: None,
        };
        let bodies = [other.clone(), copy.clone()];
        let v = move_detail(&d, 0, d.len(), &bodies, Some(900), &maker).unwrap();
        assert_eq!(v["_copy"], true, "{v}");
        let at: Vec<f64> =
            serde_json::from_value(v["inputEntities"][0]["_f3d"]["edge_points"][0].clone())
                .unwrap();
        assert!((at[0] - 100.0).abs() < 1e-9 && at[1].abs() < 1e-9, "{at:?}");
        assert!(move_detail(&d, 0, d.len(), &[other, copy], None, &maker).is_err());
    }

    /// A record that says whether it copies: a move of a body no stored one
    /// is, by the item that made its face; a copy whose source alone is
    /// found leaves it where it is.
    #[test]
    fn a_move_says_whether_it_copies() {
        let with = |flag: u32| {
            let mut d = record();
            let (at, _) = placement_at(&d, 0, d.len()).expect("a transform");
            d.resize(at + 220, 0);
            d[at + 196..at + 200].copy_from_slice(&flag.to_le_bytes());
            d[at + 200..at + 204].copy_from_slice(&1u32.to_le_bytes());
            d
        };
        let maker = |_: u32| Some(3);
        let d = with(0);
        let v = move_detail(&d, 0, d.len(), &[], None, &maker).expect("a move");
        assert_eq!(v["_copy"], false, "{v}");
        assert_eq!(v["_bodies_by_makers"], json!([[3]]), "{v}");
        assert_eq!(v["transform"][0][3], json!(-202.5));
        assert!(move_detail(&d, 0, d.len(), &[], None, &|_| None).is_err());
        let d = with(1);
        let source = StoredBody {
            ids: vec![named_id(&d)],
            points: vec![[1.0, 0.0, 0.0]],
            placed: None,
        };
        let v = move_detail(&d, 0, d.len(), std::slice::from_ref(&source), None, &maker)
            .expect("a copy");
        assert_eq!(v["_copy"], true, "{v}");
        let at = v["inputEntities"][0]["_f3d"]["edge_points"][0].clone();
        assert_eq!(at, json!([100.0, 0.0, 0.0]));
        assert!(whole_move(&d, 0, d.len(), &[source], 900).is_none());
    }

    /// The one stored body moved as a whole: the faces before the move lie
    /// where they were. A copy, whose faces carry its own id, and a part of
    /// two bodies are no such move.
    #[test]
    fn the_stored_faces_before_a_whole_move() {
        let d = record();
        let body = StoredBody {
            ids: vec![vec![72, 55, 1, 0, 1]],
            points: vec![[-1.0, 0.2, 0.0]],
            placed: None,
        };
        let moved = whole_move(&d, 0, d.len(), std::slice::from_ref(&body), 900).expect("a move");
        assert_eq!(moved.1, [-2.025, 0.0, 0.0]);
        assert!(whole_move(&d, 0, d.len(), std::slice::from_ref(&body), 55).is_none());
        assert!(whole_move(&d, 0, d.len(), &[body.clone(), body.clone()], 900).is_none());
        let stored = StoredFaces {
            cylinders: vec![Cylinder {
                origin: [-1.0, 0.1, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius: 0.004,
                features: [None; 4],
            }],
            faces: vec![faces::StoredFace {
                plane: Some(([-2.0, 0.0, 0.0], [1.0, 0.0, 0.0])),
                loops: vec![vec![[-2.0, 0.5, 0.0]]],
                ..faces::StoredFace::default()
            }],
            bodies: vec![body],
            ..StoredFaces::default()
        };
        let before = taken_back(&stored, &moved);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        assert!(near(before.cylinders[0].origin[0], 1.025));
        assert_eq!(before.cylinders[0].axis, [0.0, 0.0, 1.0]);
        let (p, n) = before.faces[0].plane.expect("a plane");
        assert!(near(p[0], 0.025) && n == [1.0, 0.0, 0.0]);
        assert!(near(before.faces[0].loops[0][0][0], 0.025));
        assert!(near(before.bodies[0].points[0][0], 1.025));
        assert!(near(point_back(&moved, [-2.0, 0.0, 0.0])[0], 0.025));
    }

    /// The one stored body scaled to twice its size about (1, 0, 0): the
    /// faces and the edges before the scale, their radii halved too.
    #[test]
    fn the_stored_faces_before_a_scale() {
        let stored = StoredFaces {
            cylinders: vec![Cylinder {
                origin: [3.0, 0.2, 0.0],
                axis: [0.0, 0.0, 1.0],
                radius: 0.004,
                features: [None; 4],
            }],
            fillets: vec![BlendEdge {
                size: 0.006,
                size2: 0.006,
                start: [1.0, 0.0, 0.0],
                end: [1.0, 0.4, 0.0],
                axis: None,
                arc: None,
                features: [None; 4],
                step: None,
                size_on_left: false,
                foot: None,
                along: Some(Along {
                    mid: [1.0, 0.2, 0.0],
                    length: 0.4,
                    round: Some([[3.0, 0.4, 0.0]; ROUND]),
                }),
            }],
            faces: vec![faces::StoredFace {
                plane: Some(([5.0, 0.0, 0.0], [1.0, 0.0, 0.0])),
                loops: vec![vec![[5.0, 0.5, 0.0]]],
                ..faces::StoredFace::default()
            }],
            ..StoredFaces::default()
        };
        let before = scaled_back(&stored, [1.0, 0.0, 0.0], 2.0);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-12;
        let bore = &before.cylinders[0];
        assert!(near(bore.origin[0], 2.0) && near(bore.origin[1], 0.1));
        assert!(near(bore.radius, 0.002));
        let edge = &before.fillets[0];
        assert!(near(edge.size, 0.003) && near(edge.size2, 0.003));
        assert!(near(edge.start[0], 1.0) && near(edge.end[1], 0.2));
        // A closed edge's points and its length with it.
        let along = edge.along.expect("its middle");
        assert!(near(along.mid[1], 0.1) && near(along.length, 0.2));
        let round = along.round.expect("its points");
        assert!(round.iter().all(|p| near(p[0], 2.0) && near(p[1], 0.2)));
        let (p, n) = before.faces[0].plane.expect("a plane");
        assert!(near(p[0], 3.0) && n == [1.0, 0.0, 0.0]);
        assert!(near(before.faces[0].loops[0][0][1], 0.25));
    }
}
