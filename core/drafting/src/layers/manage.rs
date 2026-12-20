// SPDX-License-Identifier: MIT
//! Layer Delete and Layer Merge, and the layer tools of every layer and of
//! picked entities' layers (mitcad#5224), as established drafting has
//! them:
//!
//! - **Delete**: an unused layer goes at once; a used one only with its
//!   entities moved to another layer or erased with it. Layer `0`,
//!   `Defpoints`, the current layer and the layers an external reference
//!   brings are refused.
//! - **Merge**: the chosen layers' entities (of every space and block)
//!   move to a target layer and the chosen layers are deleted; a merged
//!   current layer makes the target current.
//! - **Thaw All**, **Turn All On**, **Unlock All**; **Layer Off**,
//!   **Layer Freeze** (the current layer is left thawed), **Layer Lock**
//!   and **Layer Unlock** of the layers given: each one change Layer
//!   Previous gives back.
//! - **Change to Current Layer**: entities moved to the current layer.
//!
//! A deleted layer is forgotten by the viewports that froze it, by
//! Unisolate and Layer Previous and by the saved layer states
//! ([`super::states`]). The constraints on erased entities are the
//! caller's ([`crate::constraint::keep`]), as for every edit.

use std::collections::BTreeSet;
use std::iter;

use serde::{Deserialize, Serialize};

use super::{LAYER_HISTORY, LayerEdit};
use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::store::Store;
use crate::tables::Tables;
use crate::xref;

/// What becomes of a deleted layer's entities.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayerEntities {
    /// Moved to this layer.
    MoveTo(Handle),
    /// Erased with the layer.
    Erase,
}

/// What a delete or a merge did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayersRemoved {
    /// The names of the layers deleted, in the order given.
    pub layers: Vec<String>,
    /// How many entities were moved or erased.
    pub entities: usize,
    /// The target became the current layer (a merge of the current one).
    pub current_moved: bool,
}

/// `1 entity`, `3 entities`.
pub fn count_of(n: usize, one: &str, many: &str) -> String {
    match n {
        1 => format!("1 {one}"),
        n => format!("{n} {many}"),
    }
}

/// The layers' names in words: `“A”`, `“A” and “B”`, `3 layers`.
fn named(names: &[String]) -> String {
    match names {
        [one] => format!("layer “{one}”"),
        [a, b] => format!("layers “{a}” and “{b}”"),
        more => format!("{} layers", more.len()),
    }
}

impl LayersRemoved {
    /// What a delete did, in words.
    pub fn deleted_note(&self, entities: Option<LayerEntities>, tables: &Tables) -> String {
        let what = named(&self.layers);
        match (entities, self.entities) {
            (_, 0) | (None, _) => format!("Deleted {what}."),
            (Some(LayerEntities::Erase), n) => format!(
                "Deleted {what} and erased {}.",
                count_of(n, "entity", "entities")
            ),
            (Some(LayerEntities::MoveTo(to)), n) => format!(
                "Deleted {what} and moved {} to layer “{}”.",
                count_of(n, "entity", "entities"),
                layer_name(tables, to)
            ),
        }
    }

    /// What a merge did, in words.
    pub fn merged_note(&self, into: Handle, tables: &Tables) -> String {
        let mut note = format!(
            "Merged {} into layer “{}”: {} moved.",
            named(&self.layers),
            layer_name(tables, into),
            count_of(self.entities, "entity", "entities")
        );
        if self.current_moved {
            note.push_str(" It is the current layer now.");
        }
        note
    }
}

fn layer_name(tables: &Tables, h: Handle) -> String {
    tables
        .layers
        .get(h)
        .map_or_else(String::new, |l| l.name.clone())
}

/// Whether a layer is one an external reference of the drawing brings
/// (`reference|name`).
pub fn is_dependent_layer(tables: &Tables, name: &str) -> bool {
    tables
        .blocks
        .iter()
        .any(|b| xref::is_xref(b) && xref::depends_on(name, &b.name))
}

/// Why a layer cannot be deleted or merged away, if it cannot: layer `0`,
/// `Defpoints`, a layer an external reference brings, and for a delete
/// the current layer.
pub fn check_removable(tables: &Tables, layer: Handle, current_too: bool) -> Result<(), String> {
    let Some(l) = tables.layers.get(layer) else {
        return Err("The drawing has no such layer.".to_string());
    };
    if l.name == "0" {
        return Err("Layer 0 cannot be deleted.".to_string());
    }
    if l.name.eq_ignore_ascii_case("Defpoints") {
        return Err("Layer Defpoints cannot be deleted.".to_string());
    }
    if is_dependent_layer(tables, &l.name) {
        return Err(format!(
            "Layer “{}” comes from an external reference: detach or bind the reference instead.",
            l.name
        ));
    }
    if !current_too && tables.current_layer == layer {
        return Err(format!(
            "Layer “{}” is the current layer: make another layer current first.",
            l.name
        ));
    }
    Ok(())
}

/// The spaces of a drawing.
fn spaces(d: &Drafting) -> impl Iterator<Item = &Store<Entity>> + '_ {
    iter::once(&d.model).chain(d.papers.values())
}

/// How many entities of every space and block are on these layers.
pub fn entities_on(d: &Drafting, layers: &BTreeSet<Handle>) -> usize {
    let on = |store: &Store<Entity>| {
        store
            .iter()
            .filter(|e| layers.contains(&e.common.layer))
            .count()
    };
    spaces(d).map(on).sum::<usize>()
        + d.tables
            .blocks
            .iter()
            .map(|b| on(&b.entities))
            .sum::<usize>()
}

/// Moves a store's entities on these layers to `to`, or erases them
/// (None); how many.
fn move_in(store: &mut Store<Entity>, layers: &BTreeSet<Handle>, to: Option<Handle>) -> usize {
    let on: Vec<Handle> = store
        .iter()
        .filter(|e| layers.contains(&e.common.layer))
        .map(|e| e.handle)
        .collect();
    if on.is_empty() {
        return 0;
    }
    match to {
        Some(target) => {
            store.modify_many(&on, |e| e.common.layer = target);
        }
        None => {
            store.remove_many(&on);
        }
    }
    on.len()
}

/// Moves the entities of every space and block on these layers to `to`,
/// or erases them (None); the references follow their blocks. How many.
fn move_everywhere(d: &mut Drafting, layers: &BTreeSet<Handle>, to: Option<Handle>) -> usize {
    let mut n = move_in(&mut d.model, layers, to);
    let keys: Vec<String> = d.papers.keys().cloned().collect();
    for key in keys {
        if let Some(store) = d.papers.get_mut(&key) {
            n += move_in(store, layers, to);
        }
    }
    let blocks: Vec<Handle> = d
        .tables
        .blocks
        .iter()
        .filter(|b| b.entities.iter().any(|e| layers.contains(&e.common.layer)))
        .map(|b| b.handle)
        .collect();
    for b in &blocks {
        if let Some(def) = d.tables_mut().blocks.get_mut(*b) {
            n += move_in(&mut def.entities, layers, to);
        }
    }
    for b in blocks {
        d.block_changed(b);
    }
    n
}

/// The layers gone, forgotten by the viewports that froze them, by
/// Unisolate and Layer Previous and by the saved layer states.
fn forget_layers(d: &mut Drafting, gone: &BTreeSet<Handle>) {
    let froze = |store: &Store<Entity>| -> Vec<Handle> {
        store
            .iter()
            .filter(|e| match &e.kind {
                EntityKind::Viewport(v) => v.frozen_layers.iter().any(|h| gone.contains(h)),
                _ => false,
            })
            .map(|e| e.handle)
            .collect()
    };
    let unfreeze = |e: &mut Entity| {
        if let EntityKind::Viewport(v) = &mut e.kind {
            v.frozen_layers.retain(|h| !gone.contains(h));
        }
    };
    let viewports = froze(&d.model);
    d.model.modify_many(&viewports, unfreeze);
    let keys: Vec<String> = d.papers.keys().cloned().collect();
    for key in keys {
        if let Some(store) = d.papers.get_mut(&key) {
            let viewports = froze(store);
            store.modify_many(&viewports, unfreeze);
        }
    }
    let t = d.tables_mut();
    for h in gone {
        t.layers.remove(*h);
    }
    if let Some(isolation) = &mut t.isolation {
        isolation.layers.retain(|s| !gone.contains(&s.handle));
    }
    for snapshot in &mut t.layer_history {
        snapshot.layers.retain(|s| !gone.contains(&s.handle));
    }
    super::states::forget_layers(d, gone);
}

/// The layers given, each once, checked: refused with nothing changed.
fn checked(
    tables: &Tables,
    layers: &[Handle],
    current_too: bool,
) -> Result<BTreeSet<Handle>, String> {
    if layers.is_empty() {
        return Err("Choose a layer at least.".to_string());
    }
    for h in layers {
        check_removable(tables, *h, current_too)?;
    }
    Ok(layers.iter().copied().collect())
}

/// Deletes layers: an unused one at once; a used one with `entities`
/// only (moved to another layer or erased with it), refused without,
/// saying how many entities it has. Refused with nothing changed for
/// layer `0`, `Defpoints`, the current layer and a reference's layers.
pub fn delete_layers(
    d: &mut Drafting,
    layers: &[Handle],
    entities: Option<LayerEntities>,
) -> Result<LayersRemoved, String> {
    let gone = checked(&d.tables, layers, false)?;
    let used = entities_on(d, &gone);
    let names: Vec<String> = layers
        .iter()
        .filter_map(|h| d.tables.layers.get(*h))
        .map(|l| l.name.clone())
        .fold(Vec::new(), |mut out, name| {
            if !out.contains(&name) {
                out.push(name);
            }
            out
        });
    let to = match (entities, used) {
        (_, 0) => None,
        (None, n) => {
            return Err(format!(
                "The {} {} {}: move them to another layer or erase them with it.",
                if gone.len() == 1 { "layer" } else { "layers" },
                if gone.len() == 1 { "has" } else { "have" },
                count_of(n, "entity", "entities")
            ));
        }
        (Some(LayerEntities::MoveTo(target)), _) => {
            if gone.contains(&target) {
                return Err("The entities cannot move to a layer being deleted.".to_string());
            }
            if !d.tables.layers.contains(target) {
                return Err("The drawing has no such layer to move the entities to.".to_string());
            }
            Some(target)
        }
        (Some(LayerEntities::Erase), _) => None,
    };
    let moved = if used > 0 {
        move_everywhere(d, &gone, to)
    } else {
        0
    };
    forget_layers(d, &gone);
    Ok(LayersRemoved {
        layers: names,
        entities: moved,
        current_moved: false,
    })
}

/// Merges layers into `into`: their entities of every space and block
/// moved to it, then the layers deleted; a merged current layer makes
/// `into` current. Refused with nothing changed for layer `0`,
/// `Defpoints`, a reference's layers and a target among them.
pub fn merge_layers(
    d: &mut Drafting,
    layers: &[Handle],
    into: Handle,
) -> Result<LayersRemoved, String> {
    let gone = checked(&d.tables, layers, true)?;
    if gone.contains(&into) {
        return Err("A layer is not merged into itself: choose another target.".to_string());
    }
    let Some(target) = d.tables.layers.get(into) else {
        return Err("The drawing has no such layer to merge into.".to_string());
    };
    let current_moved = gone.contains(&d.tables.current_layer);
    if current_moved && target.frozen {
        return Err(
            "The current layer cannot merge into a frozen layer: thaw the target first."
                .to_string(),
        );
    }
    let names: Vec<String> = gone
        .iter()
        .filter_map(|h| d.tables.layers.get(*h))
        .map(|l| l.name.clone())
        .collect();
    let moved = move_everywhere(d, &gone, Some(into));
    if current_moved {
        d.tables_mut().current_layer = into;
    }
    forget_layers(d, &gone);
    Ok(LayersRemoved {
        layers: names,
        entities: moved,
        current_moved,
    })
}

// --- The layer tools -------------------------------------------------------------

/// A tool of every layer.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllLayers {
    /// Thaw All Layers.
    Thaw,
    /// Turn All Layers On.
    On,
    /// Unlock All Layers.
    Unlock,
}

/// A tool of the layers given (picked entities' layers).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PickedLayers {
    /// Layer Off.
    Off,
    /// The Layer command's On.
    On,
    /// Layer Freeze: the current layer stays thawed.
    Freeze,
    /// The Layer command's Thaw.
    Thaw,
    /// Layer Lock.
    Lock,
    /// Layer Unlock.
    Unlock,
}

/// What a layer tool changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayersChanged {
    /// The layers it changed.
    pub changed: Vec<Handle>,
    /// The current layer was given and left thawed.
    pub current_kept: bool,
}

impl LayersChanged {
    /// What it did, in words: `done` is the tool's past (`turned off`).
    pub fn note(&self, done: &str, tables: &Tables) -> String {
        let names: Vec<String> = self
            .changed
            .iter()
            .map(|h| layer_name(tables, *h))
            .collect();
        let mut note = if names.is_empty() {
            "No layer changed.".to_string()
        } else {
            let mut what = named(&names);
            if let Some(first) = what.get(..1) {
                let upper = first.to_uppercase();
                what.replace_range(..1, &upper);
            }
            format!("{what} {done}.")
        };
        if self.current_kept {
            note.push_str(" The current layer is not frozen.");
        }
        note
    }
}

/// The highest transparency a layer takes, in percent, as established
/// drafting limits it.
pub const MAX_TRANSPARENCY: u8 = 90;

/// A transparency in percent as an alpha (255 opaque): None for 0.
pub fn alpha_of_percent(percent: u8) -> Option<u8> {
    let percent = percent.min(100);
    (percent > 0).then(|| ((u32::from(100 - percent) * 255) / 100) as u8)
}

/// An alpha (None opaque) as a transparency in percent.
pub fn percent_of_alpha(alpha: Option<u8>) -> u8 {
    match alpha {
        None => 0,
        Some(a) => ((u32::from(255 - a) * 100 + 127) / 255) as u8,
    }
}

impl Tables {
    /// Edits several layers alike ([`Tables::edit_layer`] each): one
    /// change Layer Previous gives back. Refused at the first layer that
    /// cannot take it (the caller keeps the tables as they were).
    pub fn edit_layers(&mut self, layers: &[Handle], edit: &LayerEdit) -> Result<(), String> {
        if layers.is_empty() {
            return Err("Choose a layer at least.".to_string());
        }
        let history = self.layer_history.clone();
        let snapshot = self.layer_snapshot();
        for h in layers {
            self.edit_layer(*h, edit)?;
        }
        self.layer_history = history;
        if edit.changes_state() {
            self.layer_history.push(snapshot);
            if self.layer_history.len() > LAYER_HISTORY {
                self.layer_history.remove(0);
            }
        }
        Ok(())
    }

    /// Thaws, turns on or unlocks every layer: one change Layer Previous
    /// gives back (none when every layer is so already).
    pub fn all_layers(&mut self, tool: AllLayers) -> LayersChanged {
        let changing: Vec<Handle> = self
            .layers
            .iter()
            .filter(|l| match tool {
                AllLayers::Thaw => l.frozen,
                AllLayers::On => l.off,
                AllLayers::Unlock => l.locked,
            })
            .map(|l| l.handle)
            .collect();
        if changing.is_empty() {
            return LayersChanged::default();
        }
        self.remember_layers();
        for h in &changing {
            if let Some(l) = self.layers.get_mut(*h) {
                match tool {
                    AllLayers::Thaw => l.frozen = false,
                    AllLayers::On => l.off = false,
                    AllLayers::Unlock => l.locked = false,
                }
            }
        }
        LayersChanged {
            changed: changing,
            current_kept: false,
        }
    }

    /// Turns off, freezes, locks or unlocks the layers given: one change
    /// Layer Previous gives back. Freeze leaves the current layer thawed
    /// and is refused when it is the only one given.
    pub fn picked_layers(
        &mut self,
        layers: &[Handle],
        tool: PickedLayers,
    ) -> Result<LayersChanged, String> {
        if layers.is_empty() {
            return Err("Select an entity on a layer at least.".to_string());
        }
        if layers.iter().any(|h| !self.layers.contains(*h)) {
            return Err("The drawing has no such layer.".to_string());
        }
        let current = self.current_layer;
        let current_kept = tool == PickedLayers::Freeze && layers.contains(&current);
        if current_kept && layers.iter().all(|h| *h == current) {
            return Err(
                "The current layer cannot be frozen: make another layer current first.".to_string(),
            );
        }
        let mut changing: Vec<Handle> = Vec::new();
        for h in layers {
            let Some(l) = self.layers.get(*h) else {
                continue;
            };
            let changes = match tool {
                PickedLayers::Off => !l.off,
                PickedLayers::On => l.off,
                PickedLayers::Freeze => !l.frozen && *h != current,
                PickedLayers::Thaw => l.frozen,
                PickedLayers::Lock => !l.locked,
                PickedLayers::Unlock => l.locked,
            };
            if changes && !changing.contains(h) {
                changing.push(*h);
            }
        }
        if !changing.is_empty() {
            self.remember_layers();
        }
        for h in &changing {
            if let Some(l) = self.layers.get_mut(*h) {
                match tool {
                    PickedLayers::Off => l.off = true,
                    PickedLayers::On => l.off = false,
                    PickedLayers::Freeze => l.frozen = true,
                    PickedLayers::Thaw => l.frozen = false,
                    PickedLayers::Lock => l.locked = true,
                    PickedLayers::Unlock => l.locked = false,
                }
            }
        }
        Ok(LayersChanged {
            changed: changing,
            current_kept,
        })
    }
}

/// Change to Current Layer: moves entities of a space to the current
/// layer; how many changed layer.
pub fn change_to_current(d: &mut Drafting, space: &SpaceId, handles: &[Handle]) -> usize {
    let current = d.tables.current_layer;
    let Some(store) = d.space_mut(space) else {
        return 0;
    };
    let moving: Vec<Handle> = handles
        .iter()
        .copied()
        .filter(|h| store.get(*h).is_some_and(|e| e.common.layer != current))
        .collect();
    store.modify_many(&moving, |e| e.common.layer = current);
    moving.len()
}
