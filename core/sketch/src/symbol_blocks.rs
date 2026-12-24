// SPDX-License-Identifier: MIT
//! Sketch blocks of the Symbol Library (mitcad#6225): a block made of a
//! copied selection or of a drawing's lines without touching the sketch
//! they come from, and a block brought up to a library's present form with
//! the ids of what did not change, so that the constraints and dimensions
//! on its instances stay.

use std::collections::BTreeMap;

use mitcad_dxf::Drawing;

use super::block::SketchBlock;
use super::cleanup::remap_dimension;
use super::clipboard::{Fragment, SketchReference, mapped};
use super::dxf::{DxfRole, insert_drawing_as};
use super::edit::SketchEdit;
use super::geometry::{P2, dist};
use super::modify::{Item, remap};
use super::{Entity, EntityKind};
use crate::def::SketchDef;
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;

/// Points closer than this (mm) are the same point of a block.
const SAME: f64 = 1e-6;

/// Block `id` named `name` of a copied selection, its base point at `base`
/// (the source sketch's coordinates): its curves, points, constraints and
/// dimensions with their values as numbers. Its texts are left out; a
/// curve end on the sketch's origin becomes a point of the block.
pub fn block_of_fragment(
    fragment: &Fragment,
    name: &str,
    base: P2,
    id: u32,
) -> Result<SketchBlock, String> {
    let mut plain = fragment.clone();
    plain.texts.clear();
    plain.text_values.clear();
    // The origin where a curve ends on it, as a point of its own.
    let used: Vec<EntityUid> = plain
        .entities
        .iter()
        .flat_map(|e| e.kind.points())
        .collect();
    let origins: Vec<EntityUid> = plain
        .references
        .iter()
        .filter(|r| r.is == SketchReference::Origin && used.contains(&r.id.uid()))
        .map(|r| r.id.uid())
        .collect();
    plain.references.retain(|r| !origins.contains(&r.id.uid()));
    for id in origins {
        plain
            .entities
            .insert(0, Entity::new(id, EntityKind::Point { at: [0.0, 0.0] }));
    }
    if plain.entities.is_empty() {
        return Err("nothing to make a block of: select sketch points and curves".to_owned());
    }
    // In a sketch and with parameters of its own: nothing of the design
    // changes, and an expression becomes its value.
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Symbol");
    let pasted = edit.paste(&plain, [0.0, 0.0])?;
    let items = pasted
        .made
        .iter()
        .map(|i| i.parse::<Item>())
        .collect::<Result<Vec<_>, _>>()?;
    let (block, _) = edit.make_block(id, name, &items, base, 0.0, false)?;
    Ok(block)
}

/// Block `id` named `name` of a drawing's lines, arcs, circles, ellipses,
/// splines and points in millimeters, its base point at the origin, and
/// how many of the drawing's entities could not be made into sketch
/// geometry. `roles` as [`insert_drawing_as`] takes them.
pub fn block_of_drawing(
    drawing: &Drawing,
    roles: &[DxfRole],
    name: &str,
    id: u32,
) -> Result<(SketchBlock, usize), String> {
    let mut params = Parameters::default();
    let mut edit = SketchEdit::new(SketchDef::default(), &mut params, FeatureUid(1), "Symbol");
    let inserted = insert_drawing_as(&mut edit, drawing, [0.0, 0.0], roles)?;
    let items: Vec<Item> = edit
        .def
        .entities
        .iter()
        .filter(|e| e.axis.is_none())
        .map(|e| Item::Entity(e.as_ref()))
        .collect();
    if items.is_empty() {
        return Err("the symbol has nothing a sketch can hold".to_owned());
    }
    let (block, _) = edit.make_block(id, name, &items, [0.0, 0.0], 0.0, false)?;
    Ok((block, inserted.skipped.len()))
}

/// `new` with the ids of `old` for the points in the same place and the
/// curves of the same kind through the same points, and ids neither has
/// for the rest: the instances of `old` made again from it keep what is
/// placed by its unchanged geometry.
pub fn aligned_to(mut new: SketchBlock, old: &SketchBlock) -> SketchBlock {
    let mut next = old
        .content
        .entities
        .iter()
        .chain(&new.content.entities)
        .map(|e| e.id.0)
        .max()
        .unwrap_or(0);
    let mut fresh = || {
        next += 1;
        EntityUid(next)
    };
    let mut map: BTreeMap<EntityUid, EntityUid> = BTreeMap::new();
    let mut taken: Vec<EntityUid> = Vec::new();
    // Points first: a curve is matched through its points.
    for e in &new.content.entities {
        let EntityKind::Point { at } = e.kind else {
            continue;
        };
        let same = old.content.entities.iter().find(|o| {
            matches!(o.kind, EntityKind::Point { at: q } if dist(at, q) < SAME)
                && !taken.contains(&o.id)
        });
        let id = same.map_or_else(&mut fresh, |o| o.id);
        taken.push(id);
        map.insert(e.id, id);
    }
    for e in &new.content.entities {
        if e.is_point() {
            continue;
        }
        let kind = mapped(&e.kind, &map);
        let same = old.content.entities.iter().find(|o| {
            !o.is_point()
                && std::mem::discriminant(&o.kind) == std::mem::discriminant(&kind)
                && o.kind.points() == kind.points()
                && !taken.contains(&o.id)
        });
        let id = same.map_or_else(&mut fresh, |o| o.id);
        taken.push(id);
        map.insert(e.id, id);
    }
    for e in &mut new.content.entities {
        e.kind = mapped(&e.kind, &map);
        e.id = map[&e.id];
    }
    for c in &mut new.content.constraints {
        remap(&mut c.kind, &map);
    }
    for d in &mut new.content.dimensions {
        remap_dimension(&mut d.kind, &map);
    }
    let at = |id: EntityUid| map.get(&id).copied().unwrap_or(id);
    for i in &mut new.instances {
        i.base = at(i.base);
        i.direction = at(i.direction);
        for r in i.entities.values_mut() {
            *r = r.with_uid(at(r.uid()));
        }
    }
    new
}
