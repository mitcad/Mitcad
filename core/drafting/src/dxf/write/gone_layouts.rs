// SPDX-License-Identifier: MIT
//! A file's layouts whose sheets are gone (mitcad#5105). Written with the
//! drawing's sheets ([`super::WriteOptions::complete`]), a layout of the
//! file that no sheet shows is left out: its `LAYOUT` object (and so its
//! entry in the `ACAD_LAYOUT` dictionary), its block record, its block
//! (`BLOCK` and `ENDBLK`), and the objects they own, as `orphans.rs`
//! leaves out an erased entity's. A layout of the file is a paper space
//! block record (`*Paper_Space…`) that a `LAYOUT` object names, or whose
//! paper space the drawing has; an empty paper space block no `LAYOUT`
//! names is no layout and stays. A paper space the drawing has but no
//! sheet shows is not written, and what its entities own is left out with
//! it. Read again, the file has the sheets' layouts only.
//!
//! When the gone layout was the file's `*Paper_Space`, the first sheet's
//! layout takes that block name ([`super::W::plan_layouts`]).

use std::collections::{HashMap, HashSet};

use super::orphans::owner_of;
use super::{W, first};
use crate::handle::Handle;
use crate::raw::RawObject;

/// The block record a `LAYOUT` object names: its last DXF 330 after its
/// `AcDbLayout` marker. None for another object.
pub(super) fn layout_record(o: &RawObject) -> Option<Handle> {
    if o.kind != "LAYOUT" {
        return None;
    }
    let at = o
        .groups
        .iter()
        .position(|g| g.0 == 100 && g.1.trim() == "AcDbLayout")?;
    o.groups[at + 1..]
        .iter()
        .rev()
        .find(|g| g.0 == 330)
        .and_then(|g| Handle::parse_hex(&g.1))
        .filter(|h| !h.is_none())
}

impl W<'_> {
    /// The `LAYOUT` object of the file that names a block record, when
    /// one does and is written.
    pub(super) fn layout_naming(&self, record: Handle) -> Option<Handle> {
        self.objects
            .iter()
            .find(|o| !self.dropped.contains(&o.handle) && layout_record(o) == Some(record))
            .map(|o| o.handle)
    }

    /// Leaves out the file's layouts that no sheet shows (see the module);
    /// nothing when the drawing is not written with its sheets.
    pub(super) fn plan_gone_layouts(&mut self) {
        let d = self.d;
        if !self.options.complete {
            return;
        }
        let shown: HashSet<String> = self
            .options
            .layouts
            .iter()
            .map(|l| l.key.trim().to_ascii_lowercase())
            .collect();
        let has_paper = |name: &str| d.papers.keys().any(|k| k.eq_ignore_ascii_case(name));
        // The block records `LAYOUT` objects name.
        let named: HashSet<Handle> = self
            .objects
            .iter()
            .copied()
            .filter(|o| !self.dropped.contains(&o.handle))
            .filter_map(layout_record)
            .collect();
        // The paper space block records of layouts no sheet shows.
        let mut gone_records: HashSet<Handle> = HashSet::new();
        let mut gone_names: HashSet<String> = HashSet::new();
        if let Some(records) = self.records.get_mut("BLOCK_RECORD") {
            records.retain(|r| {
                let name = first(&r.groups, 2).unwrap_or_default().trim();
                let lower = name.to_ascii_lowercase();
                let gone = lower.starts_with("*paper_space")
                    && !shown.contains(&lower)
                    && (named.contains(&r.handle) || has_paper(name));
                if gone {
                    gone_records.insert(r.handle);
                    gone_names.insert(lower);
                }
                !gone
            });
        }
        // What the objects left out own goes with them: their `LAYOUT`
        // objects, blocks, and the entities of paper spaces not written.
        let mut owners: HashSet<Handle> = gone_records.clone();
        let mut gone_objects: Vec<Handle> = self
            .objects
            .iter()
            .filter(|o| layout_record(o).is_some_and(|r| gone_records.contains(&r)))
            .map(|o| o.handle)
            .collect();
        owners.extend(gone_objects.iter().copied());
        let blocks: Vec<&RawObject> = std::mem::take(&mut self.layout_blocks);
        let mut i = 0;
        while i < blocks.len() {
            let o = blocks[i];
            i += 1;
            let name = first(&o.groups, 2)
                .unwrap_or_default()
                .trim()
                .to_ascii_lowercase();
            if o.kind == "BLOCK" && gone_names.contains(&name) {
                owners.insert(o.handle);
                if let Some(end) = blocks.get(i).filter(|e| e.kind == "ENDBLK") {
                    owners.insert(end.handle);
                    i += 1;
                }
                continue;
            }
            self.layout_blocks.push(o);
        }
        for (key, store) in &d.papers {
            if !shown.contains(&key.trim().to_ascii_lowercase()) {
                owners.extend(store.iter().map(|e| e.handle));
            }
        }
        // Each object owned by one left out, and so on down.
        let mut owned: HashMap<Handle, Vec<Handle>> = HashMap::new();
        for o in &self.objects {
            if let Some(owner) = owner_of(&o.groups) {
                owned.entry(owner).or_default().push(o.handle);
            }
        }
        for owner in &owners {
            if let Some(below) = owned.get(owner) {
                gone_objects.extend(below.iter().copied());
            }
        }
        while let Some(h) = gone_objects.pop() {
            if !self.dropped.insert(h) {
                continue;
            }
            if let Some(below) = owned.get(&h) {
                gone_objects.extend(below.iter().copied());
            }
        }
    }
}
