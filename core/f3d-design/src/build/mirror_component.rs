// SPDX-License-Identifier: MIT
//! Component mirrors (mitcad#3002).
//!
//! A component mirror item (`MirrorComponent`, [`MIRROR_COMPONENT`])
//! mirrors occurrences into a new component: the new component holds the
//! bodies of the mirrored occurrences' component reflected, and the
//! derived-instance item after it places that component once for each
//! mirrored occurrence, as the occurrence tree has it. Its record names the
//! mirror plane first, as a frame input ([`FRAME_INPUT`]: a rigid matrix
//! whose third column is the plane's normal and whose fourth its origin,
//! cm), then the mirrored occurrences ([`OCCURRENCE`], each with a
//! placement), and the component creation ([`CREATE_COMPONENT`]) that
//! names the new component through one object between them. A reported
//! component mirror: four occurrences of one component (a row of parts)
//! across a plane 5.9 mm below them, normal -z.
//!
//! The detail (`Detail::Other`): `mirrorPlane` (`origin`, `normal`,
//! `xDirection`; cm, the item's component's space), `mirroredOccurrences`
//! (the occurrences' object ids, in the record's order) and
//! `createdComponent` (the new component's object id).

use serde_json::{Map, Value, json};

use super::super::classes::*;
use super::super::ir::Detail;
use super::super::stream::Segment;
use super::rigid_matrix;

/// The detail of the component mirror item `id` (see the module).
pub(super) fn mirror_component(seg: &Segment, id: u64) -> Detail {
    let mut map = Map::new();
    let refs = seg.ref_ids(seg.data_of(id));
    if let Some(m) = refs
        .iter()
        .find(|&&r| seg.guid_of(r) == Some(FRAME_INPUT))
        .and_then(|&f| rigid_matrix(seg.data_of(f)))
    {
        let column = |c: usize| [m[0][c], m[1][c], m[2][c]];
        map.insert(
            "mirrorPlane".to_owned(),
            json!({"origin": column(3), "normal": column(2), "xDirection": column(0)}),
        );
    }
    let mut occurrences: Vec<u64> = Vec::new();
    for &r in &refs {
        if seg.guid_of(r) == Some(OCCURRENCE) && !occurrences.contains(&r) {
            occurrences.push(r);
        }
    }
    map.insert("mirroredOccurrences".to_owned(), json!(occurrences));
    if let Some(component) = refs
        .iter()
        .find(|&&r| seg.guid_of(r) == Some(CREATE_COMPONENT))
        .and_then(|&c| created_component(seg, c))
    {
        map.insert("createdComponent".to_owned(), Value::from(component));
    }
    Detail::Other(map)
}

/// The component a component creation names: among its references or
/// theirs (one object lies between them in the files seen).
fn created_component(seg: &Segment, creation: u64) -> Option<u64> {
    let first = seg.ref_ids(seg.data_of(creation));
    if let Some(&c) = first.iter().find(|&&r| seg.guid_of(r) == Some(COMPONENT)) {
        return Some(c);
    }
    first.iter().find_map(|&r| {
        if seg.guid_of(r) == Some(MIRROR_COMPONENT) {
            return None;
        }
        seg.ref_ids(seg.data_of(r))
            .into_iter()
            .find(|&c| seg.guid_of(c) == Some(COMPONENT))
    })
}
