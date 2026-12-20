// SPDX-License-Identifier: MIT
//! Selection in a drafting space (mitcad#4739): what a click, a window or a
//! crossing takes, and what it does with the selection there was.
//!
//! - **Window and crossing.** A drag from left to right is a window (the
//!   entities wholly inside), one from right to left a crossing (those it
//!   touches too) ([`WindowKind::of_drag`]); both ask the space's spatial
//!   index ([`Store::window`], [`Store::crossing`]), so a selection never
//!   walks every entity of a space ([`in_window`]).
//! - **What can be selected**: an entity that is drawn (visible, its layer
//!   on and thawed) on a layer that is not locked ([`selectable`]); a
//!   locked layer's entities are snapped to but never edited (mitcad#4743).
//! - **A click** takes the selectable entity nearest to it within the
//!   aperture; overlapping ones are cycled through nearest first
//!   ([`under`]). A dimension is found on its lines, arrowheads and text,
//!   not in the box round its points (mitcad#5351, [`near`]); a step
//!   that asks for entities of some types takes the nearest of those
//!   ([`under_of`]).
//! - **Two rules** of what a click or a window does with the selection
//!   ([`ClickRule`]): MitCad's own (a click replaces it, Ctrl or Shift adds
//!   or removes, `docs/ui-conventions.md`), the default; and the classic
//!   drafting rule a preference switches to (a click adds, Shift + click
//!   removes, Esc clears).
//! - **Previous**: what the last command took ([`Selection::taken`]) is
//!   selected again with [`Selection::select_previous`].

use std::collections::HashSet;

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use crate::entity::{Entity, EntityKind};
use crate::handle::Handle;
use crate::layers::resolve;
use crate::query::Pick;
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::store::Store;
use crate::tables::Tables;

/// Which entities a dragged rectangle takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowKind {
    /// Those wholly inside it.
    Window,
    /// Those it touches too.
    Crossing,
}

impl WindowKind {
    /// By the drag's direction: from left to right a window, from right to
    /// left a crossing (both rules, `docs/ui-conventions.md`).
    pub fn of_drag(from: P2, to: P2) -> WindowKind {
        if to[0] < from[0] {
            WindowKind::Crossing
        } else {
            WindowKind::Window
        }
    }

    /// As a log and an answer name it.
    pub fn name(self) -> &'static str {
        match self {
            WindowKind::Window => "window",
            WindowKind::Crossing => "crossing",
        }
    }
}

/// What a click or a window does with the selection there was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClickRule {
    /// MitCad's own, the default: a click replaces the selection, Ctrl or
    /// Shift + click adds an entity or takes a selected one out, a click
    /// on empty space clears it (with Ctrl or Shift it stays); a window
    /// replaces it, with Ctrl or Shift adds to it.
    #[default]
    Mitcad,
    /// The classic drafting rule (Preferences' Classic drafting
    /// selection): a click adds, Shift + click takes out, a click on empty
    /// space leaves the selection as it is; a window adds, with Shift takes
    /// out.
    Classic,
}

/// The keys held with a click or a window.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Modifiers {
    /// Ctrl (Cmd on macOS).
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
}

/// Whether an entity can be selected: drawn (visible, its layer on and
/// thawed), on a layer that is not locked, and not of the drawing locked
/// round an external reference edited in place (mitcad#5215).
pub fn selectable(entity: &Entity, tables: &Tables) -> bool {
    if tables
        .block_edit
        .as_ref()
        .is_some_and(|edit| edit.locks(entity.handle))
    {
        return false;
    }
    let resolved = resolve(&entity.common, tables, None);
    resolved.shown() && !resolved.locked
}

/// The selectable entities a window (`a`, `b` its corners) takes in a
/// space, in draw order: through the space's spatial index.
pub fn in_window(
    drafting: &Drafting,
    space: &SpaceId,
    a: P2,
    b: P2,
    kind: WindowKind,
) -> Vec<Handle> {
    let Some(store) = drafting.space(space) else {
        return Vec::new();
    };
    let r = Rect::new(a, b);
    let found = match kind {
        WindowKind::Window => store.window(&r),
        WindowKind::Crossing => store.crossing(&r),
    };
    found
        .into_iter()
        .filter(|h| {
            store
                .get(*h)
                .is_some_and(|e| selectable(e, &drafting.tables))
        })
        .collect()
}

/// The selectable entities within `tolerance` of `p`, the nearest first
/// (of equally near ones the topmost first): a click takes the first, and
/// cycling goes through the others.
pub fn under(drafting: &Drafting, space: &SpaceId, p: P2, tolerance: f64) -> Vec<Handle> {
    under_of(drafting, space, p, tolerance, &[])
}

/// As [`under`], only the entities of `types` (DXF type names, compared
/// without case; empty: any), mitcad#5351: a step that asks for a line,
/// an arc or a polyline's segment takes the nearest of those under the
/// pointer, not a dimension over it.
pub fn under_of(
    drafting: &Drafting,
    space: &SpaceId,
    p: P2,
    tolerance: f64,
    types: &[&str],
) -> Vec<Handle> {
    let Some(store) = drafting.space(space) else {
        return Vec::new();
    };
    near(drafting, space, p, tolerance, types)
        .into_iter()
        .filter(|pick| {
            store
                .get(pick.handle)
                .is_some_and(|e| selectable(e, &drafting.tables))
        })
        .map(|pick| pick.handle)
        .collect()
}

/// Whether an entity is of one of `types` (DXF type names, compared
/// without case); any entity when `types` is empty.
pub fn of_types(entity: &Entity, types: &[&str]) -> bool {
    types.is_empty()
        || types
            .iter()
            .any(|t| entity.kind.dxf_name().eq_ignore_ascii_case(t))
}

/// Every entity within `tolerance` of `p`, selectable or not, the nearest
/// first (of equally near ones the topmost first), only those of `types`
/// when it names some ([`of_types`]).
///
/// A dimension is found by what it is drawn with (mitcad#5351: its
/// lines, arrowheads and text, [`Drawn::distance`]), not by the box round
/// its points, which covers the geometry it measures: a click between
/// its lines takes the side under it. Where `types` asks for dimensions
/// (Continue's base) the box is a dimension's place. Without the dimension layout (the
/// crate alone) and for an annotative one, whose other scales' drawings
/// are found too, the box stays its place.
///
/// [`Drawn::distance`]: crate::dimension::layout::Drawn::distance
pub fn near(
    drafting: &Drafting,
    space: &SpaceId,
    p: P2,
    tolerance: f64,
    types: &[&str],
) -> Vec<Pick> {
    let Some(store) = drafting.space(space) else {
        return Vec::new();
    };
    // A step that asks for a dimension takes one anywhere in its box.
    let asks_dimension = types
        .iter()
        .any(|t| t.eq_ignore_ascii_case("DIMENSION") || t.eq_ignore_ascii_case("ARC_DIMENSION"));
    let mut found: Vec<Pick> = store
        .pick_all(p, tolerance)
        .into_iter()
        .filter_map(|mut pick| {
            let entity = store.get(pick.handle)?;
            if !of_types(entity, types) {
                return None;
            }
            if let Some(drawn) = (!asks_dimension)
                .then(|| drawn_distance(drafting, space, entity, p))
                .flatten()
            {
                pick.distance = drawn;
            }
            (pick.distance <= tolerance).then_some(pick)
        })
        .collect();
    found.sort_by(|a, b| a.distance.total_cmp(&b.distance).then(b.at.cmp(&a.at)));
    found
}

/// How far `p` is from what a dimension is drawn with; None for any other
/// entity, an annotative dimension or without the dimension layout.
fn drawn_distance(drafting: &Drafting, space: &SpaceId, entity: &Entity, p: P2) -> Option<f64> {
    if !matches!(
        entity.kind,
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_)
    ) || entity.common.annotative.is_some()
    {
        return None;
    }
    crate::dimension::layout::drawn(drafting, space, entity, None).map(|d| d.distance(p))
}

/// The entity a click at `p` takes: the `cycle`th of those under it (from
/// 0, around again past the last); None where there is none.
pub fn picked(
    drafting: &Drafting,
    space: &SpaceId,
    p: P2,
    tolerance: f64,
    cycle: usize,
) -> Option<Handle> {
    let found = under(drafting, space, p, tolerance);
    if found.is_empty() {
        None
    } else {
        Some(found[cycle % found.len()])
    }
}

/// Every selectable entity of a space, in draw order (Select All).
pub fn all(drafting: &Drafting, space: &SpaceId) -> Vec<Handle> {
    let Some(store) = drafting.space(space) else {
        return Vec::new();
    };
    store
        .iter()
        .filter(|e| selectable(e, &drafting.tables))
        .map(|e| e.handle)
        .collect()
}

/// The selected entities of a space, in the order they were selected, and
/// what the last command took.
#[derive(Clone, Debug, Default)]
pub struct Selection {
    current: Vec<Handle>,
    members: HashSet<Handle>,
    previous: Vec<Handle>,
}

impl Selection {
    /// The selected entities, in the order they were selected.
    pub fn handles(&self) -> &[Handle] {
        &self.current
    }

    /// What the last command took.
    pub fn previous(&self) -> &[Handle] {
        &self.previous
    }

    pub fn len(&self) -> usize {
        self.current.len()
    }

    pub fn is_empty(&self) -> bool {
        self.current.is_empty()
    }

    pub fn contains(&self, h: Handle) -> bool {
        self.members.contains(&h)
    }

    /// Nothing selected; the previous selection stays.
    pub fn clear(&mut self) {
        self.current.clear();
        self.members.clear();
    }

    /// These selected instead.
    pub fn set(&mut self, handles: impl IntoIterator<Item = Handle>) {
        self.clear();
        self.add(handles);
    }

    /// These added (each once); how many were not selected yet.
    pub fn add(&mut self, handles: impl IntoIterator<Item = Handle>) -> usize {
        let mut added = 0;
        for h in handles {
            if self.members.insert(h) {
                self.current.push(h);
                added += 1;
            }
        }
        added
    }

    /// These taken out; how many were selected.
    pub fn remove(&mut self, handles: &[Handle]) -> usize {
        let gone: HashSet<Handle> = handles
            .iter()
            .copied()
            .filter(|h| self.members.remove(h))
            .collect();
        if !gone.is_empty() {
            self.current.retain(|h| !gone.contains(h));
        }
        gone.len()
    }

    /// One added, or taken out when it is selected.
    pub fn toggle(&mut self, h: Handle) {
        if self.contains(h) {
            self.remove(&[h]);
        } else {
            self.add([h]);
        }
    }

    /// A click that took `picked` (None: on empty space), by `rule` with
    /// the keys held.
    pub fn click(&mut self, rule: ClickRule, picked: Option<Handle>, keys: Modifiers) {
        let adding = keys.ctrl || keys.shift;
        match (rule, picked) {
            (ClickRule::Mitcad, Some(h)) if adding => self.toggle(h),
            (ClickRule::Mitcad, Some(h)) => self.set([h]),
            (ClickRule::Mitcad, None) if adding => {}
            (ClickRule::Mitcad, None) => self.clear(),
            (ClickRule::Classic, Some(h)) if keys.shift => {
                self.remove(&[h]);
            }
            (ClickRule::Classic, Some(h)) => {
                self.add([h]);
            }
            (ClickRule::Classic, None) => {}
        }
    }

    /// A window or a crossing that found `found`, by `rule` with the keys
    /// held.
    pub fn window(&mut self, rule: ClickRule, found: Vec<Handle>, keys: Modifiers) {
        match rule {
            ClickRule::Mitcad if keys.ctrl || keys.shift => {
                self.add(found);
            }
            ClickRule::Mitcad => self.set(found),
            ClickRule::Classic if keys.shift => {
                self.remove(&found);
            }
            ClickRule::Classic => {
                self.add(found);
            }
        }
    }

    /// What the last command took, selected again: in place of the
    /// selection by MitCad's rule, added to it by the classic one.
    pub fn select_previous(&mut self, rule: ClickRule) {
        let previous = self.previous.clone();
        match rule {
            ClickRule::Mitcad => self.set(previous),
            ClickRule::Classic => {
                self.add(previous);
            }
        }
    }

    /// A command took `handles`: they are the previous selection, and
    /// nothing is selected.
    pub fn taken(&mut self, handles: Vec<Handle>) {
        self.previous = handles;
        self.clear();
    }

    /// What Quick Select or Select Similar found (mitcad#5216) selected:
    /// in place of the selection, or added to it when `append`; the
    /// selection is the previous one too, so that Previous gives it back.
    pub fn found(&mut self, handles: Vec<Handle>, append: bool) {
        if append {
            self.add(handles);
        } else {
            self.set(handles);
        }
        self.previous = self.current.clone();
    }

    /// Leaves out what the space no longer has or what cannot be selected
    /// any more (erased, undone, its layer locked or turned off): walks
    /// the selection, not the space.
    pub fn retain_in(&mut self, drafting: &Drafting, space: &SpaceId) {
        let Some(store) = drafting.space(space) else {
            self.clear();
            self.previous.clear();
            return;
        };
        let keep = |h: &Handle, store: &Store<Entity>| {
            store
                .get(*h)
                .is_some_and(|e| selectable(e, &drafting.tables))
        };
        let before = self.current.len();
        self.current.retain(|h| keep(h, store));
        if self.current.len() != before {
            self.members = self.current.iter().copied().collect();
        }
        self.previous.retain(|h| keep(h, store));
    }
}

#[cfg(test)]
mod tests;
