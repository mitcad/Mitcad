// SPDX-License-Identifier: MIT
//! Direct edits (mitcad#6194) as the dump IR's face moves
//! (`MoveFaceFeature`, `core/import-replay/src/ops.rs`).
//!
//! The browser shows a direct edit as a group (`f6596d1f…`: after the
//! header an i32 and a list) whose label children are its edits, feature
//! records (`914d8790…`) of their own that the history state table names
//! with the states before and after them. The import takes each edit as a
//! timeline item of its own, in the group's order.
//!
//! A move (its label's class `dea6a68f…`): slots 0 the moved faces (a list
//! `f1b2bc24…` of face items `ccb59f50…`, as a face draft's), 1 the edit's
//! kind (`fb7982ef…`: the prefix, u16 kind, u16 value; 2 in every move
//! seen), 8 its body (`83aadad5…`), 9 a list `71f23ed8…` of one record
//! `b1377779…` (two points, where the drag started and ended), 11 a boolean
//! (set, not decoded) and 12 the motion (a transform `184d8790…`, model
//! coordinates, cm) *(seen: 17 moves in six reported parts, of 1 to 32
//! faces; verified on three of them, two parts, each a translation along
//! an axis: the planes and cylinders the file's history changes in the
//! move's state lie where the motion puts them)*.

use mitcad_dump::Reference;
use mitcad_vec3::{cross, distance, dot};
use serde_json::{Value, json};

use crate::dc::{Definitions, Label, type_id};
use crate::features::{Context, FACES, Translated};
use crate::naming::Resolver;

/// A direct edit's group of edits.
pub const DIRECT_EDIT: [u8; 16] = type_id("f6596d1f4e43f2f237cc95993b320927");
/// The class of a move's label.
pub const MOVE_CLASS: &str = "dea6a68f4c4b529188ca31b5630198c8";
/// The kind of a direct edit's edit.
pub const EDIT_KIND: [u8; 16] = type_id("fb7982ef3347f24f718133968efffa3f");
/// The kind of every move seen.
const MOVE_KIND: u16 = 2;

/// The timeline's records with each direct edit replaced by its edits.
pub fn with_edits(
    dc: &Definitions,
    labels: &std::collections::HashMap<usize, Label>,
    records: Vec<usize>,
) -> Vec<usize> {
    let mut out = Vec::with_capacity(records.len());
    for record in records {
        match labels.get(&record) {
            Some(l) if dc.is(record, &DIRECT_EDIT) => out.extend(&l.children),
            _ => out.push(record),
        }
    }
    out
}

/// Whether a matrix moves without scaling, shearing or mirroring.
fn is_rigid(m: &[[f64; 4]; 4]) -> bool {
    let column = |c: usize| [m[0][c], m[1][c], m[2][c]];
    let (x, y, z) = (column(0), column(1), column(2));
    (dot(x, x) - 1.0).abs() < 1e-9
        && (dot(y, y) - 1.0).abs() < 1e-9
        && dot(x, y).abs() < 1e-9
        && distance(cross(x, y), z) < 1e-9
}

/// A direct edit's move of faces: every face its items name in the history
/// state before it, and the motion.
pub fn move_faces(cx: &Context, record: usize, names: &Resolver) -> Result<Translated, String> {
    let slots = cx.slots(record)?;
    let slot = |i: usize| slots.get(i).copied().flatten();
    match cx.enumeration(slot(1), &EDIT_KIND) {
        Some(MOVE_KIND) => {}
        Some(_) => return Err("a direct edit of a kind that is not decoded".to_owned()),
        None => return Err("its kind was not read".to_owned()),
    }
    let motion = slot(12)
        .filter(|&r| cx.dc.is(r, &crate::sketch::TRANSFORM))
        .and_then(|r| crate::sketch::matrix(cx.dc, r).ok())
        .filter(is_rigid)
        .ok_or("the faces' motion was not read")?;
    let items = cx
        .list(slot(0).filter(|&r| cx.dc.is(r, &FACES)))
        .filter(|l| !l.is_empty())
        .ok_or("its faces were not read")?;
    let faces = names
        .face_inputs(&items, record)?
        .into_iter()
        .map(|fp| serde_json::to_value(Reference::Face(Box::new(fp))).map_err(|e| e.to_string()))
        .collect::<Result<Vec<Value>, String>>()?;
    Ok(Translated {
        detail: json!({"faces": faces, "transform": motion}),
        ..Translated::default()
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::params::DisplayUnit;
    use crate::testdesign::direct_edit_design;

    /// A direct edit's move is a timeline item with its own state and name,
    /// after the feature before it; without the file's bodies its faces are
    /// not found, which the notes say.
    #[test]
    fn a_direct_edits_move_is_an_item_of_its_own() {
        for major in [22, 24, 25, 28] {
            let dc = Definitions::from_records(major, &direct_edit_design(major));
            let d = crate::design::design(&dc, DisplayUnit::Mm, "edit.ipt", None);
            let items: Vec<(&str, &str, Option<i64>)> = d
                .items
                .iter()
                .map(|i| (i.name.as_str(), i.object_type.as_str(), i.state))
                .collect();
            assert_eq!(
                items[items.len() - 2..],
                [
                    ("Extrusion1", "ExtrudeFeature", Some(1)),
                    ("Move1", "MoveFaceFeature", Some(675)),
                ],
                "major {major}"
            );
            assert!(
                d.notes.iter().any(|n| n.starts_with("Move1: ")),
                "{:?}",
                d.notes
            );
        }
    }

    #[test]
    fn only_a_rigid_motion_is_taken() {
        let mut m = [
            [1.0, 0.0, 0.0, -10.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0, 1.0],
        ];
        assert!(is_rigid(&m));
        // A quarter turn about z.
        m[0][..2].copy_from_slice(&[0.0, -1.0]);
        m[1][..2].copy_from_slice(&[1.0, 0.0]);
        assert!(is_rigid(&m));
        m[2][2] = -1.0;
        assert!(!is_rigid(&m), "a mirror");
        m[2][2] = 2.0;
        assert!(!is_rigid(&m), "a stretch");
    }
}
