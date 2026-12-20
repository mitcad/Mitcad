// SPDX-License-Identifier: MIT
//! Annotative objects read from a DXF file (mitcad#4901): the file's
//! `SCALE` objects make the drawing's scale list, and an object marked
//! annotative (`AcadAnnotative` extended data) takes its scales from the
//! context data its extension dictionary holds (`AcDbContextDataManager`,
//! `ACDB_ANNOTATIONSCALES`, an `…CONTEXTDATA_CLASS` object a scale: DXF
//! 290 the default one, 340 its `SCALE`, then the representation's own
//! groups). The dictionaries, the context data and the `SCALE` objects
//! stay among the raw objects as the file has them; each representation
//! names its context data object (`ScaleRep::context`) for the writer.
//!
//! A kind the reader keeps raw (an `Unknown` entity) keeps its extended
//! data too: it is read here once its reader is there.

use std::collections::HashMap;

use mitcad_geom2d::geometry::P2;

use super::{
    ANNOTATIVE_APP, AnnoScale, Annotate, Annotative, ScaleEntry, ScaleRep, anchored_by_second,
    annotative_flag, minus,
};
use crate::dxf::DxfRead;
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::raw::RawObject;
use crate::store::Store;
use crate::tables::Tables;
use crate::transform::Similarity;

/// A representation this near its default one (a part of the larger
/// coordinate) is at the same place.
const SAME_PLACE: f64 = 1e-9;

/// Reads the annotative objects of a drawing just read: its scale list
/// and each annotative entity's scales (the model space's and the
/// blocks').
pub(crate) fn read_annotative(read: &mut DxfRead) {
    let d = &mut read.drafting;
    let mut scales: HashMap<Handle, AnnoScale> = HashMap::new();
    let mut list = Vec::new();
    for o in d.objects.iter() {
        if o.kind.eq_ignore_ascii_case("SCALE")
            && let Some(s) = scale_of(o)
        {
            scales.insert(o.handle, s.clone());
            list.push(ScaleEntry {
                scale: s,
                handle: o.handle,
            });
        }
    }
    if !list.is_empty() {
        d.tables_mut().scales = list;
    }
    // A paper space's entities were scaled to paper millimetres as they
    // were read; their context data objects stay in the file's unit, the
    // scale their map (mitcad#5015).
    let mm = d.header.units.mm_per_unit().unwrap_or(1.0);
    let paper =
        (mm != 1.0 && mm.is_finite() && mm > 0.0).then(|| Similarity::scaling([0.0, 0.0], mm));
    let mut model: Vec<Entity> = Vec::new();
    for e in d.model.iter() {
        if let Some(changed) = annotated(e, &d.objects, &scales, &d.tables, None) {
            model.push(changed);
        }
    }
    for e in model {
        d.model.replace(e);
    }
    let mut papers: Vec<(String, Entity)> = Vec::new();
    for (key, store) in &d.papers {
        for e in store.iter() {
            if let Some(changed) = annotated(e, &d.objects, &scales, &d.tables, paper) {
                papers.push((key.clone(), changed));
            }
        }
    }
    for (key, e) in papers {
        if let Some(store) = d.papers.get_mut(&key) {
            store.replace(e);
        }
    }
    let mut blocks: Vec<(Handle, Entity)> = Vec::new();
    for b in d.tables.blocks.iter() {
        for e in b.entities.iter() {
            if let Some(changed) = annotated(e, &d.objects, &scales, &d.tables, None) {
                blocks.push((b.handle, changed));
            }
        }
    }
    if !blocks.is_empty() {
        let tables = d.tables_mut();
        for (block, e) in blocks {
            if let Some(def) = tables.blocks.get_mut(block) {
                def.entities.replace(e);
            }
        }
    }
}

/// A `SCALE` object's scale: DXF 300 its name, 140 paper units, 141
/// drawing units.
fn scale_of(o: &RawObject) -> Option<AnnoScale> {
    let name = o.value(300)?.trim().to_string();
    let paper: f64 = o.value(140)?.trim().parse().ok()?;
    let drawing: f64 = o.value(141)?.trim().parse().ok()?;
    let positive = |v: f64| v.is_finite() && v > 0.0;
    (positive(paper) && positive(drawing) && !name.is_empty())
        .then(|| AnnoScale::new(name, paper, drawing))
}

/// The entity made annotative with its scales, its `AcadAnnotative`
/// extended data taken (the writer writes it from them), each
/// representation's context data mapped by `moved` (what the entity was
/// scaled by as it was read); None when it is not annotative.
fn annotated(
    e: &Entity,
    objects: &Store<RawObject>,
    scales: &HashMap<Handle, AnnoScale>,
    tables: &Tables,
    moved: Option<Similarity>,
) -> Option<Entity> {
    if !e.kind.can_be_annotative() {
        return None;
    }
    let flag = annotative_flag(&e.common.attached);
    if flag == Some(false) {
        return None;
    }
    let reps = if e.common.attached.xdictionary.is_none() {
        Vec::new()
    } else {
        representations(e, objects, scales, tables, moved)
    };
    if flag.is_none() && reps.is_empty() {
        return None;
    }
    let mut out = e.clone();
    out.common
        .attached
        .xdata
        .retain(|x| !x.app.eq_ignore_ascii_case(ANNOTATIVE_APP));
    out.common.annotative = Some(Box::new(Annotative { scales: reps }));
    Some(out)
}

/// A dictionary's entries: DXF 3 a name, then 350 or 360 its object.
fn entries(dict: &RawObject) -> Vec<(String, Handle)> {
    let mut out = Vec::new();
    let mut name: Option<&str> = None;
    for g in &dict.groups {
        match g.0 {
            3 => name = Some(g.1.trim()),
            350 | 360 => {
                if let (Some(n), Some(h)) = (name.take(), Handle::parse_hex(&g.1)) {
                    out.push((n.to_string(), h));
                }
            }
            _ => {}
        }
    }
    out
}

/// A dictionary's entry of a name (either case).
fn entry(dict: &RawObject, name: &str) -> Option<Handle> {
    entries(dict)
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, h)| h)
}

/// What a context data object says of its representation.
struct Context {
    /// DXF 290: the representation the object's own groups are.
    default: bool,
    /// DXF 340: its `SCALE`.
    scale: Handle,
    /// Its anchor, read as the kind's.
    anchor: Option<P2>,
    /// DXF 2: a dimension's block at this scale.
    block: Option<String>,
}

/// Reads a context data object for an entity of this kind.
fn context(ctx: &RawObject, kind: &EntityKind) -> Option<Context> {
    let g = &ctx.groups;
    let at = g.iter().position(|x| x.0 == 340)?;
    let scale = Handle::parse_hex(&g[at].1)?;
    let default = g[..at].iter().any(|x| x.0 == 290 && x.1.trim() == "1");
    let rest = &g[at + 1..];
    let point = |code: i32| -> Option<P2> {
        let i = rest.iter().position(|x| x.0 == code)?;
        let x: f64 = rest[i].1.trim().parse().ok()?;
        let y = rest.get(i + 1).filter(|n| n.0 == code + 10)?;
        let y: f64 = y.1.trim().parse().ok()?;
        Some([x, y])
    };
    // Where the kind's anchor is among the representation's groups: a
    // text's insertion (10) or alignment point (11), a multiline text's
    // insertion (11), a dimension's text (10), a block reference's
    // insertion (10); a multileader's, a hatch's and a leader's stay.
    let anchor = match kind {
        EntityKind::Text(t) => point(if anchored_by_second(t) { 11 } else { 10 }),
        EntityKind::AttDef(a) => point(if anchored_by_second(&a.text) { 11 } else { 10 }),
        EntityKind::MText(_) => point(11),
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_) | EntityKind::Insert(_) => point(10),
        _ => None,
    };
    let block = match kind {
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_) => rest
            .iter()
            .find(|x| x.0 == 2)
            .map(|x| x.1.trim().to_string())
            .filter(|n| !n.is_empty()),
        _ => None,
    };
    Some(Context {
        default,
        scale,
        anchor,
        block,
    })
}

/// An entity's representations from its extension dictionary's context
/// data, the default one first; empty when it has none. `moved` maps the
/// objects' places to the entity's (mitcad#5015).
fn representations(
    e: &Entity,
    objects: &Store<RawObject>,
    scales: &HashMap<Handle, AnnoScale>,
    tables: &Tables,
    moved: Option<Similarity>,
) -> Vec<ScaleRep> {
    let mut out: Vec<ScaleRep> = Vec::new();
    let Some(dict) = objects.get(e.common.attached.xdictionary) else {
        return out;
    };
    let Some(manager) = entry(dict, "AcDbContextDataManager").and_then(|h| objects.get(h)) else {
        return out;
    };
    let Some(list) = entry(manager, "ACDB_ANNOTATIONSCALES").and_then(|h| objects.get(h)) else {
        return out;
    };
    let anchor = e.kind.anchor();
    let mut default_at: Option<usize> = None;
    for (_, h) in entries(list) {
        let Some(ctx) = objects.get(h) else {
            continue;
        };
        if !ctx.kind.to_ascii_uppercase().ends_with("CONTEXTDATA_CLASS") {
            continue;
        }
        let Some(c) = context(ctx, &e.kind) else {
            continue;
        };
        let Some(scale) = scales.get(&c.scale) else {
            continue;
        };
        if out.iter().any(|r| r.scale.is_factor(scale.factor())) {
            continue;
        }
        let placed = c.anchor.map(|b| moved.map_or(b, |m| m.apply(b)));
        let offset = match (anchor, placed) {
            (Some(a), Some(b)) => Some(minus(b, a)),
            _ => None,
        };
        let block = c
            .block
            .as_deref()
            .and_then(|n| tables.blocks.by_name(n))
            .map(|b| b.handle);
        if c.default && default_at.is_none() {
            default_at = Some(out.len());
        }
        out.push(ScaleRep {
            scale: scale.clone(),
            offset,
            block,
            context: ctx.handle,
            moved,
        });
    }
    if let Some(i) = default_at
        && i > 0
    {
        let d = out.remove(i);
        out.insert(0, d);
    }
    // The offsets from the default representation's place: the object's
    // own, which its context data repeats.
    let base = out.first().and_then(|r| r.offset).unwrap_or([0.0, 0.0]);
    let size = anchor.map_or(1.0, |a| a[0].abs().max(a[1].abs()).max(1.0));
    for (i, r) in out.iter_mut().enumerate() {
        r.offset = match r.offset {
            Some(o) if i > 0 => {
                let o = minus(o, base);
                (o[0].abs().max(o[1].abs()) > SAME_PLACE * size).then_some(o)
            }
            _ => None,
        };
    }
    out
}
