// SPDX-License-Identifier: MIT
//! Clip boundaries written (mitcad#5215): each clipped block reference's
//! spatial filter in its format's own form, under its extension
//! dictionary's filter dictionary (`ACAD_FILTER`, entry `SPATIAL`); a
//! file's spatial filter of a reference left out and written again from
//! the reference's clip, or left out with it when the clip was deleted.
//! The boundary is in the block's coordinates, the reference's inverse
//! with it as the file's unit has it, the boundary's own transform the
//! identity; an inverted clip's record in the filter's extension
//! dictionary ([`crate::xref::clip::INVERTED_RECORD`]).

use std::collections::HashSet;

use super::annotative::dictionary;
use super::{Made, W, g, gh, gi, gr};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::raw::RawGroup;
use crate::transform::Placement;
use crate::xref::clip::dxf::{entry, filter_children};
use crate::xref::clip::{FILTER_DICTIONARY, INVERTED_RECORD, SPATIAL, XClip};

/// A 3D affine map's twelve numbers, row by row (`a b 0 e`, `b d 0 f`,
/// `0 0 1 0`), from a plane's map.
fn matrix(m: &Placement) -> [f64; 12] {
    [m.a, m.c, 0.0, m.e, m.b, m.d, 0.0, m.f, 0.0, 0.0, 1.0, 0.0]
}

/// A spatial filter's own groups: the boundary, on, the clip planes, the
/// reference's inverse and the identity.
fn filter_groups(clip: &XClip, inverse: &Placement) -> Vec<RawGroup> {
    let mut out = vec![
        g(100, "AcDbFilter"),
        g(100, "AcDbSpatialFilter"),
        gi(70, clip.boundary.len() as i64),
    ];
    for p in &clip.boundary {
        out.push(gr(10, p[0]));
        out.push(gr(20, p[1]));
    }
    out.extend([
        gr(210, 0.0),
        gr(220, 0.0),
        gr(230, 1.0),
        gr(11, 0.0),
        gr(21, 0.0),
        gr(31, 0.0),
        gi(71, i64::from(clip.on)),
        gi(72, i64::from(clip.front.is_some())),
    ]);
    if let Some(front) = clip.front {
        out.push(gr(40, front));
    }
    out.push(gi(73, i64::from(clip.back.is_some())));
    if let Some(back) = clip.back {
        out.push(gr(41, back));
    }
    for v in matrix(inverse) {
        out.push(gr(40, v));
    }
    for v in matrix(&Placement::IDENTITY) {
        out.push(gr(40, v));
    }
    out
}

impl W<'_> {
    /// Plans the spatial filters of the clipped block references, the
    /// file's left out.
    pub(super) fn plan_clips(&mut self) {
        let d = self.d;
        // A paper space's entities are in paper millimetres, written in
        // the file's unit.
        let s = self.paper_scale;
        let paper = Placement::of_array([s, 0.0, 0.0, s, 0.0, 0.0]);
        let mut entities: Vec<(&Entity, Placement)> = d
            .model
            .iter()
            .map(|e| (&**e, Placement::IDENTITY))
            .collect();
        for store in d.papers.values() {
            entities.extend(store.iter().map(|e| (&**e, paper)));
        }
        // A reference's block and the blocks its drawing brought are
        // written without their entities.
        for b in d
            .tables
            .blocks
            .iter()
            .filter(|b| b.xref_path.is_empty() && !b.name.contains('|'))
        {
            entities.extend(b.entities.iter().map(|e| (&**e, Placement::IDENTITY)));
        }
        let mut used: HashSet<Handle> = HashSet::new();
        for (e, to_file) in entities {
            if self.dropped.contains(&e.handle) {
                continue;
            }
            self.plan_clip(e, &to_file, &mut used);
        }
    }

    /// One reference's spatial filter.
    fn plan_clip(&mut self, e: &Entity, to_file: &Placement, used: &mut HashSet<Handle>) {
        let EntityKind::Insert(insert) = &e.kind else {
            return;
        };
        let d = self.d;
        let objects = &d.objects;
        let xdict = Some(e.common.attached.xdictionary)
            .filter(|h| !h.is_none())
            .and_then(|h| objects.get(h));
        // A dictionary another reference has (a copy's) is that one's.
        let shared = xdict.is_some_and(|x| !used.insert(x.handle));
        let mut filters: Option<Handle> = None;
        if let Some(x) = xdict.filter(|_| !shared)
            && let Some(fd) = entry(&x.groups, FILTER_DICTIONARY).and_then(|h| objects.get(h))
        {
            filters = Some(fd.handle);
            if let Some(old) = entry(&fd.groups, SPATIAL).and_then(|h| objects.get(h)) {
                self.dropped.insert(old.handle);
                for c in filter_children(objects, old) {
                    self.dropped.insert(c);
                }
            }
        }
        let Some(clip) = e.common.xclip.as_deref() else {
            return;
        };
        if clip.boundary.len() < 2 {
            return;
        }
        let Some(def) = d.tables.blocks.get(insert.block) else {
            return;
        };
        let placed = Placement::of_insert(insert, def.base, 0, 0).then(to_file);
        let Some(inverse) = placed.inverse() else {
            return;
        };
        let filters = match filters {
            Some(fd) => fd,
            None => {
                let x = match (self.new_xdicts.get(&e.handle).copied(), xdict) {
                    (Some(x), _) => x,
                    (None, Some(x)) if !shared => x.handle,
                    _ => {
                        let x = self.handle();
                        self.new_xdicts.insert(e.handle, x);
                        self.made.push(Made {
                            kind: "DICTIONARY".to_string(),
                            handle: x,
                            groups: dictionary(e.handle),
                        });
                        x
                    }
                };
                let fd = self.handle();
                self.made.push(Made {
                    kind: "DICTIONARY".to_string(),
                    handle: fd,
                    groups: dictionary(x),
                });
                self.dict_adds
                    .entry(x)
                    .or_default()
                    .push((FILTER_DICTIONARY.to_string(), fd));
                fd
            }
        };
        let h = self.handle();
        let mut groups = vec![g(102, "{ACAD_REACTORS"), gh(330, filters), g(102, "}")];
        if clip.inverted {
            let fx = self.handle();
            let record = self.handle();
            groups.extend([g(102, "{ACAD_XDICTIONARY"), gh(360, fx), g(102, "}")]);
            self.made.push(Made {
                kind: "DICTIONARY".to_string(),
                handle: fx,
                groups: dictionary(h),
            });
            self.dict_adds
                .entry(fx)
                .or_default()
                .push((INVERTED_RECORD.to_string(), record));
            self.made.push(Made {
                kind: "XRECORD".to_string(),
                handle: record,
                groups: vec![
                    g(102, "{ACAD_REACTORS"),
                    gh(330, fx),
                    g(102, "}"),
                    gh(330, fx),
                    g(100, "AcDbXrecord"),
                    gi(280, 1),
                    gi(290, 1),
                ],
            });
        }
        groups.push(gh(330, filters));
        groups.extend(filter_groups(clip, &inverse));
        self.made.push(Made {
            kind: "SPATIAL_FILTER".to_string(),
            handle: h,
            groups,
        });
        self.kinds.insert("SPATIAL_FILTER".to_string());
        self.dict_adds
            .entry(filters)
            .or_default()
            .push((SPATIAL.to_string(), h));
    }
}
