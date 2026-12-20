// SPDX-License-Identifier: MIT
//! Clip boundaries read from a DXF file (mitcad#5215): a block
//! reference's extension dictionary names its filter dictionary
//! (`ACAD_FILTER`), whose `SPATIAL` entry is the spatial filter object
//! (`SPATIAL_FILTER`): DXF 70 the boundary's point count (two for a
//! rectangle's corners), 10 and 20 its points, 71 clipping on, 72 and 40
//! the front clip plane, 73 and 41 the back one, then two matrices of 12
//! reals (40): the reference's inverse at the time it was clipped, and the
//! boundary's own transform. The boundary's points are in the block's
//! coordinates, mapped by that transform when it is not the identity. An
//! inverted clip is marked by a record in the filter's own extension
//! dictionary ([`super::INVERTED_RECORD`]).
//!
//! The objects stay among the raw objects as the file has them; the
//! writer leaves them out and writes each clip again from the reference's
//! [`XClip`] ([`crate::dxf`]'s writer).

use mitcad_geom2d::geometry::P2;

use super::{FILTER_DICTIONARY, INVERTED_RECORD, SPATIAL, XClip};
use crate::dxf::DxfRead;
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};
use crate::store::Store;

/// A dictionary's entries: DXF 3 a name, then 350 or 360 its object.
pub(crate) fn entries(groups: &[RawGroup]) -> Vec<(String, Handle)> {
    let mut out = Vec::new();
    let mut name: Option<&str> = None;
    for g in groups {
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
pub(crate) fn entry(groups: &[RawGroup], name: &str) -> Option<Handle> {
    entries(groups)
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, h)| h)
}

/// An object's extension dictionary: the 360 inside its
/// `{ACAD_XDICTIONARY` group.
pub(crate) fn xdictionary_of(groups: &[RawGroup]) -> Option<Handle> {
    let at = groups
        .iter()
        .position(|g| g.0 == 102 && g.1.trim().eq_ignore_ascii_case("{ACAD_XDICTIONARY"))?;
    groups[at + 1..]
        .iter()
        .take_while(|g| !(g.0 == 102 && g.1.trim() == "}"))
        .find(|g| g.0 == 360)
        .and_then(|g| Handle::parse_hex(&g.1))
}

/// The spatial filter object of a reference's extension dictionary.
pub(crate) fn spatial_filter(
    objects: &Store<RawObject>,
    xdictionary: Handle,
) -> Option<&RawObject> {
    if xdictionary.is_none() {
        return None;
    }
    let xdict = objects.get(xdictionary)?;
    let filters = objects.get(entry(&xdict.groups, FILTER_DICTIONARY)?)?;
    let filter = objects.get(entry(&filters.groups, SPATIAL)?)?;
    filter
        .kind
        .eq_ignore_ascii_case("SPATIAL_FILTER")
        .then_some(&**filter)
}

/// The objects a spatial filter owns: its extension dictionary and that
/// dictionary's entries.
pub(crate) fn filter_children(objects: &Store<RawObject>, filter: &RawObject) -> Vec<Handle> {
    let Some(x) = xdictionary_of(&filter.groups) else {
        return Vec::new();
    };
    let mut out = vec![x];
    if let Some(dict) = objects.get(x) {
        out.extend(entries(&dict.groups).into_iter().map(|(_, h)| h));
    }
    out
}

fn real(g: &RawGroup) -> Option<f64> {
    g.1.trim().parse::<f64>().ok().filter(|v| v.is_finite())
}

fn int(g: &RawGroup) -> Option<i64> {
    g.1.trim().parse::<i64>().ok()
}

/// A spatial filter's clip, inverted when `inverted`; None when its
/// groups are not a boundary.
pub(crate) fn clip_of(filter: &RawObject, inverted: bool) -> Option<XClip> {
    let g = &filter.groups;
    let start = g
        .iter()
        .position(|x| x.0 == 100 && x.1.trim() == "AcDbSpatialFilter")
        .map_or(0, |i| i + 1);
    let g = &g[start..];
    let count = g.iter().find(|x| x.0 == 70).and_then(int)?;
    let mut points: Vec<P2> = Vec::new();
    let mut x: Option<f64> = None;
    for gr in g {
        match gr.0 {
            10 => x = real(gr),
            20 => {
                if let (Some(px), Some(py)) = (x.take(), real(gr)) {
                    points.push([px, py]);
                }
            }
            _ => {}
        }
    }
    if points.len() < 2 || usize::try_from(count).ok() != Some(points.len()) {
        return None;
    }
    let on = g.iter().find(|x| x.0 == 71).and_then(int).unwrap_or(1) != 0;
    let at72 = g.iter().position(|x| x.0 == 72);
    let at73 = g.iter().position(|x| x.0 == 73);
    let front = match (at72, at73) {
        (Some(a), Some(b)) if a < b && g.get(a).and_then(int) == Some(1) => {
            g[a + 1..b].iter().find(|x| x.0 == 40).and_then(real)
        }
        _ => None,
    };
    let back = match at73 {
        Some(b) if g.get(b).and_then(int) == Some(1) => {
            g[b + 1..].iter().find(|x| x.0 == 41).and_then(real)
        }
        _ => None,
    };
    // The two matrices: the twenty-four 40s after the back plane's flag.
    let reals: Vec<f64> = at73
        .map(|b| {
            g[b + 1..]
                .iter()
                .filter(|x| x.0 == 40)
                .filter_map(real)
                .collect()
        })
        .unwrap_or_default();
    if reals.len() >= 24 {
        let m = &reals[12..24];
        let identity = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0];
        let same = m.iter().zip(identity).all(|(a, b)| (a - b).abs() <= 1e-12);
        if !same {
            for p in &mut points {
                *p = [
                    m[0] * p[0] + m[1] * p[1] + m[3],
                    m[4] * p[0] + m[5] * p[1] + m[7],
                ];
            }
        }
    }
    Some(XClip {
        boundary: points,
        inverted,
        on,
        front,
        back,
    })
}

/// Whether a spatial filter's extension dictionary marks it inverted: its
/// record there, with a value not 0 (or none).
pub(crate) fn inverted(objects: &Store<RawObject>, filter: &RawObject) -> bool {
    let Some(dict) = xdictionary_of(&filter.groups).and_then(|x| objects.get(x)) else {
        return false;
    };
    let Some(record) = entry(&dict.groups, INVERTED_RECORD).and_then(|h| objects.get(h)) else {
        return false;
    };
    let value = record
        .groups
        .iter()
        .skip_while(|x| x.0 != 100 || x.1.trim() != "AcDbXrecord")
        .skip(1)
        .find(|x| matches!(x.0, 70 | 90 | 290 | 291))
        .and_then(int);
    value.is_none_or(|v| v != 0)
}

/// A reference with its clip as its file has it; None for any other
/// entity and a reference without one.
fn clipped(e: &Entity, objects: &Store<RawObject>) -> Option<Entity> {
    if !matches!(e.kind, EntityKind::Insert(_)) || e.common.attached.xdictionary.is_none() {
        return None;
    }
    let filter = spatial_filter(objects, e.common.attached.xdictionary)?;
    let clip = clip_of(filter, inverted(objects, filter))?;
    let mut out = e.clone();
    out.common.xclip = Some(Box::new(clip));
    Some(out)
}

/// Reads the clip boundaries of a drawing just read: each block
/// reference's of the model space, the paper spaces and the blocks, its
/// extent then worked out within it.
pub(crate) fn read_clips(read: &mut DxfRead) {
    let d = &mut read.drafting;
    if !d
        .objects
        .iter()
        .any(|o| o.kind.eq_ignore_ascii_case("SPATIAL_FILTER"))
    {
        return;
    }
    let mut model: Vec<Entity> = d
        .model
        .iter()
        .filter_map(|e| clipped(e, &d.objects))
        .collect();
    for e in &mut model {
        d.place(e);
    }
    for e in model {
        d.model.replace(e);
    }
    let mut papers: Vec<(String, Entity)> = Vec::new();
    for (key, store) in &d.papers {
        for e in store.iter() {
            if let Some(changed) = clipped(e, &d.objects) {
                papers.push((key.clone(), changed));
            }
        }
    }
    for (_, e) in &mut papers {
        d.place(e);
    }
    for (key, e) in papers {
        if let Some(store) = d.papers.get_mut(&key) {
            store.replace(e);
        }
    }
    let mut blocks: Vec<(Handle, Entity)> = Vec::new();
    for b in d.tables.blocks.iter() {
        for e in b.entities.iter() {
            if let Some(changed) = clipped(e, &d.objects) {
                blocks.push((b.handle, changed));
            }
        }
    }
    for (_, e) in &mut blocks {
        d.place(e);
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
