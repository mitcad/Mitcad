// SPDX-License-Identifier: MIT
//! Annotative objects written (mitcad#4901, mitcad#4748): each
//! representation's context data object, the file's kept (its anchor and
//! default flag set to the representation's) and a new one made for a
//! representation added in MitCad (written from the entity as that
//! representation shows it, at its own scale: mitcad#5085), under its
//! entity's extension dictionary (`AcDbContextDataManager`,
//! `ACDB_ANNOTATIONSCALES`, made where the entity has none); the `SCALE`
//! objects of the scale list and of the representations; a removed
//! representation's context data left out. The entity's `AcadAnnotative`
//! flag is written with its extended data ([`super::entities`]).

use std::borrow::Cow;
use std::collections::HashSet;

use mitcad_geom2d::geometry::P2;

use super::{Made, W, dict_entries, g, ga, gh, gi, gr};
use crate::annotation::{AnnoScale, Annotate, at_representation, map_context, same_factor};
use crate::entity::{Entity, EntityKind, Text};
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};
use crate::transform::{Similarity, moved_then};

/// What is set in a kept context data object: its default flag (DXF 290
/// before its 340) and its anchor (a point's code and place, after it);
/// its points and sizes mapped by what its entity was moved by
/// (mitcad#5015); its owner when its entity's list does not hold it (a
/// copy's object).
#[derive(Clone, Debug)]
pub(super) struct ContextPatch {
    pub default: bool,
    pub anchor: Option<(i32, P2)>,
    pub moved: Option<Similarity>,
    pub owner: Option<Handle>,
}

/// Whether a single-line text is placed by its second alignment point
/// (as `crate::annotation` decides it).
fn by_second(t: &Text) -> bool {
    !matches!(t.halign, 0 | 3 | 5) || t.valign != 0
}

/// The code of a kind's anchor among its context data's groups.
fn anchor_code(kind: &EntityKind) -> Option<i32> {
    match kind {
        EntityKind::Text(t) => Some(if by_second(t) { 11 } else { 10 }),
        EntityKind::AttDef(a) => Some(if by_second(&a.text) { 11 } else { 10 }),
        EntityKind::MText(_) => Some(11),
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_) | EntityKind::Insert(_) => Some(10),
        _ => None,
    }
}

/// The context data class of a kind.
fn context_class(kind: &EntityKind) -> Option<&'static str> {
    Some(match kind {
        EntityKind::Text(_) | EntityKind::AttDef(_) => "ACDB_TEXTOBJECTCONTEXTDATA_CLASS",
        EntityKind::MText(_) => "ACDB_MTEXTOBJECTCONTEXTDATA_CLASS",
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_) => {
            "ACDB_ALDIMOBJECTCONTEXTDATA_CLASS"
        }
        EntityKind::Hatch(_) => "ACDB_HATCHSCALECONTEXTDATA_CLASS",
        EntityKind::Insert(_) => "ACDB_BLKREFOBJECTCONTEXTDATA_CLASS",
        EntityKind::Leader(_) => "ACDB_LEADEROBJECTCONTEXTDATA_CLASS",
        EntityKind::MLeader(_) => "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS",
        _ => return None,
    })
}

/// A dictionary's entry of a name (either case).
fn entry(dict: &RawObject, name: &str) -> Option<Handle> {
    dict_entries(&dict.groups)
        .into_iter()
        .find(|(n, _)| n.trim().eq_ignore_ascii_case(name))
        .map(|(_, h)| h)
}

/// A dictionary the writer makes, owned by `owner`; its entries are
/// added as it is written.
pub(super) fn dictionary(owner: Handle) -> Vec<RawGroup> {
    vec![
        g(102, "{ACAD_REACTORS"),
        gh(330, owner),
        g(102, "}"),
        gh(330, owner),
        g(100, "AcDbDictionary"),
        gi(280, 1),
        gi(281, 1),
    ]
}

impl W<'_> {
    /// Plans the scale list's `SCALE` objects and every annotative
    /// entity's context data.
    pub(super) fn plan_annotative(&mut self) {
        let d = self.d;
        for entry in &d.tables.scales {
            if entry.handle.is_none() || !d.objects.contains(entry.handle) {
                self.scale_object(&entry.scale);
            } else {
                self.scale_objects
                    .push((entry.scale.factor(), entry.handle));
            }
        }
        // A paper space's entities are in paper millimetres, written in
        // the file's unit: their context data and anchors so too
        // (mitcad#5015).
        let paper = (self.paper_scale != 1.0)
            .then(|| Similarity::scaling([0.0, 0.0], 1.0 / self.paper_scale));
        let mut entities: Vec<(&Entity, Option<Similarity>)> =
            d.model.iter().map(|e| (&**e, None)).collect();
        for store in d.papers.values() {
            entities.extend(store.iter().map(|e| (&**e, paper)));
        }
        for b in d.tables.blocks.iter() {
            entities.extend(b.entities.iter().map(|e| (&**e, None)));
        }
        for (e, to_file) in entities {
            // An entity left out (a dropped constraint group's dimension).
            if self.dropped.contains(&e.handle) {
                continue;
            }
            self.plan_entity(e, to_file.as_ref());
        }
    }

    /// The `SCALE` object of a scale: the file's or one made.
    fn scale_object(&mut self, scale: &AnnoScale) -> Handle {
        let factor = scale.factor();
        if let Some((_, h)) = self
            .scale_objects
            .iter()
            .find(|(f, _)| same_factor(*f, factor))
        {
            return *h;
        }
        let list = self.named_dict("ACAD_SCALELIST");
        let h = self.handle();
        let n = self.scale_objects.len();
        self.made.push(Made {
            kind: "SCALE".to_string(),
            handle: h,
            groups: vec![
                g(102, "{ACAD_REACTORS"),
                gh(330, list),
                g(102, "}"),
                gh(330, list),
                g(100, "AcDbScale"),
                gi(70, 0),
                g(300, scale.name.clone()),
                gr(140, scale.paper),
                gr(141, scale.drawing),
                gi(290, i64::from(n == 0 && factor == 1.0)),
            ],
        });
        self.kinds.insert("SCALE".to_string());
        self.dict_adds
            .entry(list)
            .or_default()
            .push((format!("A{n}"), h));
        self.scale_objects.push((factor, h));
        h
    }

    /// One entity's context data: the file's kept or left out, new ones
    /// made; a kept one's map and anchor then mapped by `to_file`.
    fn plan_entity(&mut self, e: &Entity, to_file: Option<&Similarity>) {
        let Some(a) = e.common.annotative.as_deref() else {
            return;
        };
        if a.scales.is_empty() {
            return;
        }
        let d = self.d;
        let objects = &d.objects;
        let xdict = Some(e.common.attached.xdictionary)
            .filter(|h| !h.is_none())
            .and_then(|h| objects.get(h));
        let manager = xdict
            .and_then(|x| entry(x, "AcDbContextDataManager"))
            .and_then(|h| objects.get(h));
        let list = manager
            .and_then(|m| entry(m, "ACDB_ANNOTATIONSCALES"))
            .and_then(|h| objects.get(h));
        let live: HashSet<Handle> = a
            .scales
            .iter()
            .map(|r| r.context)
            .filter(|h| !h.is_none())
            .collect();
        if let Some(list) = list {
            for (_, h) in dict_entries(&list.groups) {
                if let Some(o) = objects.get(h)
                    && o.kind.to_ascii_uppercase().ends_with("CONTEXTDATA_CLASS")
                    && !live.contains(&h)
                {
                    self.dropped.insert(h);
                }
            }
        }
        let anchor = e.kind.anchor();
        let code = anchor_code(&e.kind);
        let mut list_handle = list.map(|l| l.handle);
        let (xdict_handle, manager_handle) = (xdict.map(|x| x.handle), manager.map(|m| m.handle));
        for (i, rep) in a.scales.iter().enumerate() {
            let place = anchor.map(|p| match rep.offset {
                Some(o) if i > 0 => [p[0] + o[0], p[1] + o[1]],
                _ => p,
            });
            if !rep.context.is_none() && objects.contains(rep.context) {
                // A copy's object (mitcad#5015): under a list of its own
                // entity's.
                let listed = list.is_some_and(|l| {
                    dict_entries(&l.groups)
                        .iter()
                        .any(|(_, h)| *h == rep.context)
                });
                let owner = if listed {
                    None
                } else {
                    let list_h = match list_handle {
                        Some(h) => h,
                        None => {
                            let h = self.context_list(e.handle, xdict_handle, manager_handle);
                            list_handle = Some(h);
                            h
                        }
                    };
                    let n = self.dict_adds.get(&list_h).map_or(0, Vec::len);
                    self.dict_adds
                        .entry(list_h)
                        .or_default()
                        .push((format!("*A{}", n + 1), rep.context));
                    Some(list_h)
                };
                let (moved, place) = match to_file {
                    Some(f) => (moved_then(rep.moved, f), place.map(|p| f.apply(p))),
                    None => (rep.moved, place),
                };
                self.context_patches.insert(
                    rep.context,
                    ContextPatch {
                        default: i == 0,
                        anchor: code.zip(place),
                        moved,
                        owner,
                    },
                );
                continue;
            }
            let Some(class) = context_class(&e.kind) else {
                continue;
            };
            let list_h = match list_handle {
                Some(h) => h,
                None => {
                    let h = self.context_list(e.handle, xdict_handle, manager_handle);
                    list_handle = Some(h);
                    h
                }
            };
            let scale = self.scale_object(&rep.scale);
            let h = self.handle();
            let mut groups = vec![
                g(102, "{ACAD_REACTORS"),
                gh(330, list_h),
                g(102, "}"),
                gh(330, list_h),
                g(100, "AcDbObjectContextData"),
                gi(70, 4),
                gi(290, i64::from(i == 0)),
                g(100, "AcDbAnnotScaleObjectContextData"),
                gh(340, scale),
            ];
            let dim_block = rep
                .block
                .map(|b| self.block_name(b))
                .or_else(|| self.made_dim_block(e.handle, Some(i)))
                .or_else(|| self.made_dim_block(e.handle, None));
            // Its sizes at its own scale (mitcad#5085): a hatch's pattern
            // lines, a multiline text's sizes, a block reference's scale
            // factors, as MitCad draws the representation.
            let shown = match at_representation(e, i) {
                Some(r) if i > 0 => Cow::Owned(r),
                _ => Cow::Borrowed(e),
            };
            groups.extend(self.context_groups(&shown, dim_block, place));
            self.kinds.insert(class.to_string());
            self.made.push(Made {
                kind: class.to_string(),
                handle: h,
                groups,
            });
            let n = self.dict_adds.get(&list_h).map_or(0, Vec::len);
            self.dict_adds
                .entry(list_h)
                .or_default()
                .push((format!("*A{}", n + 1), h));
        }
    }

    /// The list of an entity's context data, made with the dictionaries
    /// above it that it lacks.
    fn context_list(
        &mut self,
        entity: Handle,
        xdict: Option<Handle>,
        manager: Option<Handle>,
    ) -> Handle {
        let manager = match manager {
            Some(m) => m,
            None => {
                let xdict = match xdict {
                    Some(x) => x,
                    None => {
                        let x = self.handle();
                        self.new_xdicts.insert(entity, x);
                        self.made.push(Made {
                            kind: "DICTIONARY".to_string(),
                            handle: x,
                            groups: dictionary(entity),
                        });
                        x
                    }
                };
                let m = self.handle();
                self.made.push(Made {
                    kind: "DICTIONARY".to_string(),
                    handle: m,
                    groups: dictionary(xdict),
                });
                self.dict_adds
                    .entry(xdict)
                    .or_default()
                    .push(("AcDbContextDataManager".to_string(), m));
                m
            }
        };
        let list = self.handle();
        self.made.push(Made {
            kind: "DICTIONARY".to_string(),
            handle: list,
            groups: dictionary(manager),
        });
        self.dict_adds
            .entry(manager)
            .or_default()
            .push(("ACDB_ANNOTATIONSCALES".to_string(), list));
        list
    }

    /// A new context data object's own groups from `e`, the entity as its
    /// representation shows it: the representation's place (its anchor
    /// `place`), its sizes and, of a dimension, its block's name
    /// (`dim_block`; else the dimension's own block's).
    fn context_groups(
        &self,
        e: &Entity,
        dim_block: Option<String>,
        place: Option<P2>,
    ) -> Vec<RawGroup> {
        let mut out = Vec::new();
        let shift = |p: P2| -> P2 {
            match (e.kind.anchor(), place) {
                (Some(a), Some(to)) => [p[0] + to[0] - a[0], p[1] + to[1] - a[1]],
                _ => p,
            }
        };
        let point = |out: &mut Vec<RawGroup>, code: i32, p: P2| {
            out.push(gr(code, p[0]));
            out.push(gr(code + 10, p[1]));
        };
        let point3 = |out: &mut Vec<RawGroup>, code: i32, p: P2| {
            point(out, code, p);
            out.push(gr(code + 20, 0.0));
        };
        match &e.kind {
            EntityKind::Text(_) | EntityKind::AttDef(_) => {
                let t = match &e.kind {
                    EntityKind::AttDef(a) => &a.text,
                    EntityKind::Text(t) => t,
                    _ => return out,
                };
                // No height or width factor (140, 141): a strict reader
                // refuses them ("Missing DXF group code: 1", mitcad#5033).
                out.push(gi(70, i64::from(t.halign)));
                out.push(gr(50, t.rotation));
                point(&mut out, 10, shift(t.at));
                point(&mut out, 11, shift(t.align_at.unwrap_or(t.at)));
            }
            EntityKind::MText(m) => {
                // In three dimensions, its place twice (11, 12), its
                // extents (42, 43) and no columns (71): a strict reader
                // refuses less ("Missing DXF group code: 32", mitcad#5033).
                let at = shift(m.at);
                out.push(gi(70, i64::from(m.attachment)));
                point3(&mut out, 10, [m.rotation.cos(), m.rotation.sin()]);
                point3(&mut out, 11, at);
                point3(&mut out, 12, at);
                out.push(gr(40, m.width));
                out.push(gr(41, m.height));
                out.push(gr(42, m.width));
                out.push(gr(43, m.height));
                out.push(gi(71, 0));
            }
            EntityKind::Dimension(dim) => {
                let name = dim_block
                    .or_else(|| dim.block.map(|b| self.block_name(b)))
                    .unwrap_or_default();
                out.push(g(2, name));
                point(&mut out, 10, shift(dim.text_at));
            }
            EntityKind::ArcDimension(a) => {
                let name = dim_block
                    .or_else(|| a.dimension.block.map(|b| self.block_name(b)))
                    .unwrap_or_default();
                out.push(g(2, name));
                point(&mut out, 10, shift(a.dimension.text_at));
            }
            EntityKind::Insert(i) => {
                out.push(gr(50, i.rotation));
                point(&mut out, 10, shift(i.at));
                out.push(gr(41, i.scale[0]));
                out.push(gr(42, i.scale[1]));
            }
            EntityKind::Hatch(h) => {
                // Its subclass and pattern lines, as a strict reader takes
                // them ("expected group code 78", mitcad#5033).
                out.push(g(100, "AcDbHatchObjectContextData"));
                let lines = if h.solid {
                    &[][..]
                } else {
                    &h.pattern_lines[..]
                };
                out.push(gi(78, lines.len() as i64));
                for p in lines {
                    out.push(ga(53, p.angle));
                    out.push(gr(43, p.base[0]));
                    out.push(gr(44, p.base[1]));
                    out.push(gr(45, p.offset[0]));
                    out.push(gr(46, p.offset[1]));
                    out.push(gi(79, p.dashes.len() as i64));
                    out.extend(p.dashes.iter().map(|d| gr(49, *d)));
                }
            }
            EntityKind::MLeader(m) => {
                // Its context data at the representation's scale and place,
                // as the multileader's own has it (mitcad#4877): a reader
                // of either format takes the object only whole.
                out.extend(self.mleader_context(m));
            }
            _ => {}
        }
        out
    }

    /// A kept context data object with its representation's default flag
    /// and anchor.
    pub(super) fn patched_context(&self, o: &RawObject) -> Option<Vec<RawGroup>> {
        let patch = self.context_patches.get(&o.handle)?;
        let mut groups = o.groups.clone();
        if let Some(m) = &patch.moved {
            map_context(&o.kind, &mut groups, m);
        }
        if let Some(owner) = patch.owner {
            // Its reactor and owner before its first subclass.
            let end = groups
                .iter()
                .position(|x| x.0 == 100)
                .unwrap_or(groups.len());
            for x in &mut groups[..end] {
                if x.0 == 330 {
                    x.1 = owner.hex();
                }
            }
        }
        let at = groups.iter().position(|x| x.0 == 340)?;
        if let Some(flag) = groups[..at].iter_mut().find(|x| x.0 == 290) {
            let want = if patch.default { "1" } else { "0" };
            if flag.1.trim() != want {
                flag.1 = want.to_string();
            }
        }
        if let Some((code, p)) = patch.anchor
            && let Some(i) = groups[at + 1..]
                .iter()
                .position(|x| x.0 == code)
                .map(|i| i + at + 1)
            && groups.get(i + 1).is_some_and(|y| y.0 == code + 10)
        {
            set_real(&mut groups[i], p[0]);
            set_real(&mut groups[i + 1], p[1]);
        }
        Some(groups)
    }
}

/// Sets a group to a number, when it does not read as that already.
pub(super) fn set_real(group: &mut RawGroup, value: f64) {
    if group.1.trim().parse::<f64>().ok() != Some(value) {
        group.1 = super::real(value);
    }
}
