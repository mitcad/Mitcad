// SPDX-License-Identifier: MIT
//! The 3D entities as they are stored, beside the 2D content
//! ([`crate::bodies`], mitcad#6601): each one's bytes, its body in the data
//! storage, its place in its block's order and the objects it needs, and
//! its record among the groups.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::bodies::{Bodies, Body, RECORD, UNREADABLE};
use crate::classes::Class;
use crate::objects::SURFACE_CLASSES;
use crate::{Version, container};

use super::frame::{self, Lt};
use super::{Cx, G, Item, Kids, Layout, Role};

/// The code of a soft pointer: it does not keep what it names.
const SOFT_POINTER: u8 = 4;

/// Whether an object's type is one of the 3D entities'.
fn is_3d(code: u16, name: &str) -> bool {
    matches!(code, 0x1C..=0x1E | 0x25..=0x27) || name == "MESH" || SURFACE_CLASSES.contains(&name)
}

/// Counts an object that did not read when it is a 3D entity, or may be
/// one: nothing of it goes back into the file.
pub(super) fn unread(
    bodies: &mut Bodies,
    objects: &[u8],
    offset: usize,
    v: Version,
    classes: &[Class],
) {
    let kind = match frame::read(objects, offset, v, classes) {
        Ok(o) if is_3d(o.type_code, &o.type_name) => o.type_name,
        Ok(_) => return,
        Err(_) => UNREADABLE.to_string(),
    };
    *bodies.unreadable.entry(kind).or_default() += 1;
}

/// Takes the 3D entities of the items, each now a record of the `OBJECTS`
/// section, with a mesh's vertices and end.
pub(super) fn gather(
    items: &mut BTreeMap<u64, Item>,
    bodies: &mut Bodies,
    sections: &container::Sections,
    map: &BTreeMap<u64, u64>,
    classes: &[Class],
    v: Version,
    cx: &mut Cx,
) {
    bodies.version = Some(v);
    let layout = Layout::of(items);
    let entity = |i: &Item| i.role == Role::Skip && i.common.is_some();
    let meshes: HashSet<u64> = items
        .values()
        .filter(|i| entity(i) && i.kind == "POLYLINE")
        .map(|i| i.handle)
        .collect();
    // A 3D vertex without its mesh belongs to nothing.
    let part = |i: &Item| i.kind == "VERTEX" || i.role == Role::Seqend;
    let taken: Vec<u64> = items
        .values()
        .filter(|i| entity(i) || i.role == Role::Seqend)
        .filter(|i| !part(i) || meshes.contains(&i.owner))
        .map(|i| i.handle)
        .collect();
    if taken.is_empty() {
        return;
    }
    let before = before(items, &layout, &taken);
    for handle in taken {
        let Some(offset) = map.get(&handle) else {
            continue;
        };
        let Ok(mut o) = frame::read(&sections.objects, *offset as usize, v, classes) else {
            continue;
        };
        let Ok(common) = frame::entity_common(&mut o) else {
            continue;
        };
        let storage = if common.stored_body {
            cx.stored.remove(&handle)
        } else {
            None
        };
        let mut needs = vec![common.layer, common.plot_style.1];
        needs.extend(common.material);
        if let Lt::Handle(h) = common.linetype {
            needs.push(h);
        }
        let own = o.rest_handles().into_iter();
        needs.extend(own.filter(|(code, _)| *code != SOFT_POINTER).map(|x| x.1));
        needs.retain(|h| *h != 0 && items.contains_key(h));
        needs.sort_unstable();
        needs.dedup();
        let Some(item) = items.get_mut(&handle) else {
            continue;
        };
        let is_part = part(item);
        let owner = layout.owner(item);
        let body = Body {
            kind: o.type_name.clone(),
            type_code: o.type_code,
            bytes: o.raw.to_vec(),
            handle_bits: o.handle_bits,
            whole: storage.is_some() || !common.stored_body,
            storage,
            part_of: is_part.then_some(owner),
            after: before.get(&handle).copied().unwrap_or(0),
            needs,
        };
        let mut g = G::default();
        g.s(100, "MitCadStoredEntity");
        g.s(1, body.kind.clone());
        item.kind = RECORD.to_string();
        item.role = Role::Object;
        item.owner = owner;
        item.body = g;
        item.xdata = G::default();
        bodies.entities.insert(handle, body);
    }
}

/// The entity before each of `taken` in its owner's order (none for the
/// first).
fn before(items: &BTreeMap<u64, Item>, layout: &Layout, taken: &[u64]) -> HashMap<u64, u64> {
    let of_a_block =
        |i: &Item| i.common.is_some() && matches!(i.role, Role::Entity | Role::Skip | Role::Seqend);
    let kids = Kids::those(items, layout, of_a_block);
    let owners: HashSet<u64> = taken
        .iter()
        .filter_map(|h| items.get(h))
        .map(|i| layout.owner(i))
        .collect();
    let mut out = HashMap::new();
    for owner in owners {
        let mut last = 0;
        for h in kids.ordered(items, owner) {
            if last != 0 {
                out.insert(h, last);
            }
            last = h;
        }
    }
    out
}
