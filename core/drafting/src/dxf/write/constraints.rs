// SPDX-License-Identifier: MIT
//! MitCad's constraints written in a form of MitCad's own (mitcad#5117):
//! a dictionary of the named object dictionary ([`DICTIONARY`]) with an
//! `XRECORD` per constraint, the constraint's own handle, its groups from
//! [`record_groups`] (the form: `dxf/constraints.rs`). The format's own
//! constraint objects of a file are raw objects, written back as they were
//! read, except a group that no longer holds what it stores
//! ([`crate::dxf::native_constraints::stale`]): its network is left out
//! with everything it owns (the entities' reactors naming them too,
//! `entities.rs`), and so are its dynamic constraints' dimensions
//! (`W::entity` skips them).

use std::collections::HashMap;

use super::orphans::owner_of;
use super::{Made, W, g, gh, gi};
use crate::dxf::constraints::{DICTIONARY, record_groups};
use crate::dxf::native_constraints::stale;
use crate::handle::Handle;
use crate::raw::RawGroup;

impl W<'_> {
    /// Leaves out the networks of the file's constraint groups that no
    /// longer hold, with everything they own, and their dynamic
    /// constraints' dimensions (on the format's layer of dynamic
    /// constraints: never plain dimensions of the drawing) with the objects
    /// they own. Walks the objects once.
    pub(super) fn plan_stale_groups(&mut self) {
        let stale = stale(self.d);
        if stale.networks.is_empty() {
            return;
        }
        let mut owned: HashMap<Handle, Vec<Handle>> = HashMap::new();
        for o in &self.objects {
            if let Some(owner) = owner_of(&o.groups) {
                owned.entry(owner).or_default().push(o.handle);
            }
        }
        let mut todo = stale.networks;
        todo.extend(stale.dimensions);
        while let Some(h) = todo.pop() {
            if !self.dropped.insert(h) {
                continue;
            }
            if let Some(below) = owned.get(&h) {
                todo.extend(below.iter().copied());
            }
        }
    }

    /// The drawing's constraints as records of MitCad's dictionary, made
    /// with the other objects; nothing for a drawing without constraints.
    /// Walks the constraints only.
    pub(super) fn plan_constraints(&mut self) {
        let d = self.d;
        if d.constraints.is_empty() {
            return;
        }
        let records: Vec<(Handle, Vec<RawGroup>)> = d
            .constraints
            .iter()
            .filter_map(|c| record_groups(d, c).map(|groups| (c.handle, groups)))
            .collect();
        if records.is_empty() {
            return;
        }
        let dict = self.named_dict(DICTIONARY);
        for (handle, data) in records {
            let mut groups = vec![
                g(102, "{ACAD_REACTORS"),
                gh(330, dict),
                g(102, "}"),
                gh(330, dict),
                g(100, "AcDbXrecord"),
                gi(280, 1),
            ];
            groups.extend(data);
            self.made.push(Made {
                kind: "XRECORD".to_string(),
                handle,
                groups,
            });
            self.dict_adds
                .entry(dict)
                .or_default()
                .push((handle.hex(), handle));
        }
    }
}
