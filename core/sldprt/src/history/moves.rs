// SPDX-License-Identifier: MIT
//! Body moves and copies (`moMoveCopyBody_c`, mitcad#2930): the transform
//! the record keeps and the body it names, as the dump's `MoveFeature`.
//!
//! The record keeps the transform as nine doubles of a rotation (row by
//! row), an eight-byte word and three doubles of a translation (metres)
//! *(the private corpus: six parts, translations of 2025 mm, 25 mm, 6 mm,
//! 1199.9 mm and a turn of 30° about z)*, and names the body by a face
//! record (`faces::faces_named`). Whether it copies is not read from the
//! record: the stored bodies tell. A copy leaves its source where it was,
//! the copy where the transform puts it; a move leaves the body moved
//! only. The body before the move is found in the replay by points on its
//! edges there (`_f3d.edge_points`): the source's own for a copy, the
//! moved body's taken back for a move. Those of a move can be edges later
//! features made (NIST's FTC 10: a block moved right after its extrusion,
//! none of whose own corners is left), so a move also names the item that
//! made the body (`_f3d.producer`): the feature of the face its record
//! names it by.

use serde_json::{Value, json};

use super::design::StoredBody;
use super::faces;

/// A rotation (rows) and a translation (metres).
pub(crate) type Placement = ([[f64; 3]; 3], [f64; 3]);

fn f64_at(d: &[u8], at: usize) -> Option<f64> {
    Some(f64::from_le_bytes(d.get(at..at + 8)?.try_into().ok()?))
}

/// The first rotation in `d[from..to]` (nine doubles forming an
/// orthonormal matrix) followed by an eight-byte word and a translation
/// of finite doubles under 100 m.
pub(crate) fn placement(d: &[u8], from: usize, to: usize) -> Option<Placement> {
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
            .then(|| (rows, [t[0], t[1], t[2]]))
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
    let placement = placement(d, from, to).ok_or("its transform was not read")?;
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
            return Err("the body it moves was not found among the stored bodies".to_owned());
        };
        let back = inverse(&placement);
        let before: Vec<[f64; 3]> = bodies[c].points.iter().map(|&q| apply(&back, q)).collect();
        return Ok(detail(&before, &placement, true));
    }
    // A copy: a named body that the transform (as the record keeps it, or
    // its rows as columns) puts onto another stored body.
    for &s in &named {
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
        return Err("several stored bodies carry the moved body's faces".to_owned());
    };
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

    #[test]
    fn a_body_move_s_transform_is_read() {
        let d = record();
        let (m, t) = placement(&d, 0, d.len()).unwrap();
        assert_eq!(m, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]]);
        assert_eq!(t, [-2.025, 0.0, 0.0]);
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
}
