// SPDX-License-Identifier: MIT
//! Objects whose owner is gone (mitcad#5065): an erased entity's
//! extension dictionary with everything under it (its context data
//! manager, its list of annotation scales, the context data objects), and
//! the copies of context data objects that a copy or a paste got
//! (`Drafting::copy_context_data`) when that copy is erased. An erase
//! takes nothing out: the objects stay among the drawing's raw objects,
//! so that an undone erase writes them again. The writer leaves them out,
//! once per write, by handle lookups:
//!
//! - an object whose owner (its DXF 330 outside the `{…}` groups, before
//!   its first subclass marker) is no handle of the drawing
//!   (`Drafting::handles`: the entities and what they own, the table
//!   entries, the blocks, the raw objects), with what it owns, and so on
//!   down;
//! - a context data object that no representation names and that its
//!   owner does not list (an erased copy's: its owner is its original's
//!   list, or a list of the drawing it was copied from).
//!
//! What an entity of the drawing names (its extension dictionary, its
//! representations' context data objects) is never left out: the objects
//! of a copy whose original is erased are written under the copy's own
//! list ([`super::annotative`]). Objects owned by anything still in the
//! drawing (a layout, the named object dictionary, a table's record) are
//! written as before.

use std::collections::{HashMap, HashSet};

use super::{W, dict_entries};
use crate::entity::Entity;
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};

/// An object's owner: its first DXF 330 outside the `{…}` groups (its
/// reactors, its extension dictionary) before its first subclass marker
/// (DXF 100). None for none, or 0 (the root dictionary's).
pub(super) fn owner_of(groups: &[RawGroup]) -> Option<Handle> {
    let mut inside = false;
    for g in groups {
        match g.0 {
            102 => inside = g.1.trim_start().starts_with('{'),
            100 => return None,
            330 if !inside => return Handle::parse_hex(&g.1).filter(|h| !h.is_none()),
            _ => {}
        }
    }
    None
}

/// Whether an object's DXF type is a context data class's.
fn is_context_data(kind: &str) -> bool {
    kind.to_ascii_uppercase().ends_with("CONTEXTDATA_CLASS")
}

/// What an entity names among the objects: its extension dictionary and
/// its representations' context data objects.
fn named_by(e: &Entity, out: &mut HashSet<Handle>) {
    let x = e.common.attached.xdictionary;
    if !x.is_none() {
        out.insert(x);
    }
    if let Some(a) = e.common.annotative.as_deref() {
        out.extend(a.scales.iter().map(|r| r.context).filter(|h| !h.is_none()));
    }
}

impl W<'_> {
    /// Leaves out the objects whose owner is gone (see the module).
    pub(super) fn plan_orphans(&mut self) {
        let d = self.d;
        let in_use: HashSet<Handle> = d.handles().into_iter().collect();
        let mut named: HashSet<Handle> = HashSet::new();
        let spaces = std::iter::once(&d.model)
            .chain(d.papers.values())
            .chain(d.tables.blocks.iter().map(|b| &b.entities));
        for store in spaces {
            for e in store.iter() {
                named_by(e, &mut named);
            }
        }
        let objects: Vec<&RawObject> = self.objects.clone();
        if objects.iter().any(|o| is_draw_order(&o.kind)) {
            self.drawn = in_use.clone();
        }
        // What each object owns, and the objects whose owner is gone.
        let mut owned: HashMap<Handle, Vec<Handle>> = HashMap::new();
        let mut gone: Vec<Handle> = Vec::new();
        for o in &objects {
            let Some(owner) = owner_of(&o.groups) else {
                continue;
            };
            owned.entry(owner).or_default().push(o.handle);
            if !in_use.contains(&owner) && !named.contains(&o.handle) {
                gone.push(o.handle);
            }
        }
        while let Some(h) = gone.pop() {
            if !self.dropped.insert(h) {
                continue;
            }
            if let Some(below) = owned.get(&h) {
                gone.extend(below.iter().copied().filter(|b| !named.contains(b)));
            }
        }
        // An erased copy's context data: under a list that does not name
        // it.
        for o in &objects {
            if self.dropped.contains(&o.handle)
                || named.contains(&o.handle)
                || !is_context_data(&o.kind)
            {
                continue;
            }
            let Some(owner) = owner_of(&o.groups) else {
                continue;
            };
            let listed = d.objects.get(owner).is_some_and(|list| {
                dict_entries(&list.groups)
                    .iter()
                    .any(|(_, h)| *h == o.handle)
            });
            if !listed {
                self.dropped.insert(o.handle);
            }
        }
    }

    /// A block's draw order without the entities the file does not have
    /// (erased ones, those the version has no place for): each entity (331)
    /// goes with its sort handle (5) after it (mitcad#6406).
    pub(super) fn draw_order(&self, o: &RawObject) -> RawObject {
        let has = |h: &Handle| self.drawn.contains(h) && !self.dropped.contains(h);
        RawObject {
            kind: o.kind.clone(),
            handle: o.handle,
            groups: with_entities(&o.groups, has),
        }
    }
}

/// Whether an object's DXF type is a block's draw order.
pub(super) fn is_draw_order(kind: &str) -> bool {
    kind.eq_ignore_ascii_case("SORTENTSTABLE")
}

/// A draw order's groups with the entities `has` says are there: another's
/// 331 and the 5 after it are left out.
fn with_entities(groups: &[RawGroup], has: impl Fn(&Handle) -> bool) -> Vec<RawGroup> {
    let mut left_out = false;
    let mut out = Vec::with_capacity(groups.len());
    for x in groups {
        match x.0 {
            331 => {
                left_out = !Handle::parse_hex(&x.1).is_some_and(|h| has(&h));
                if left_out {
                    continue;
                }
            }
            5 if left_out => {
                left_out = false;
                continue;
            }
            _ => left_out = false,
        }
        out.push(x.clone());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draw_order_keeps_the_entities_that_are_there() {
        let groups = [
            g(330, "30"),
            g(100, "AcDbSortentsTable"),
            g(330, "18"),
            g(331, "A1"),
            g(5, "A2"),
            g(331, "A2"),
            g(5, "A1"),
            g(331, "A3"),
            g(5, "A3"),
        ];
        let kept = with_entities(&groups, |h| *h != Handle(0xA2));
        let mut want = groups.to_vec();
        want.drain(5..7);
        assert_eq!(kept, want);
        assert_eq!(with_entities(&groups, |_| true), groups);
    }

    fn g(code: i32, value: &str) -> RawGroup {
        RawGroup(code, value.to_string())
    }

    #[test]
    fn an_object_s_owner_is_its_330_outside_the_braces() {
        let groups = [
            g(102, "{ACAD_REACTORS"),
            g(330, "2A"),
            g(102, "}"),
            g(102, "{ACAD_XDICTIONARY"),
            g(360, "2B"),
            g(102, "}"),
            g(330, "2C"),
            g(100, "AcDbDictionary"),
            g(330, "2D"),
        ];
        assert_eq!(owner_of(&groups), Some(Handle(0x2C)));
        // The root's owner, 0, is none; a 330 after the subclass marker
        // is no owner.
        assert_eq!(owner_of(&[g(330, "0"), g(100, "AcDbDictionary")]), None);
        assert_eq!(owner_of(&[g(100, "AcDbLayout"), g(330, "1F")]), None);
        // A file's object without a subclass marker.
        assert_eq!(
            owner_of(&[g(330, "23"), g(3, "*A1"), g(360, "24")]),
            Some(Handle(0x23))
        );
    }
}
