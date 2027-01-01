// SPDX-License-Identifier: MIT
//! What the application's browser and timeline need beyond the timeline
//! commands (U3): the visibility of sketches and construction geometry
//! (the light bulbs), the features that depend on one (the delete
//! dialog), and whether a feature can move to a timeline index (dragging).
//!
//! A sketch is hidden while a feature uses it and shown while none does;
//! construction geometry is shown. A sketch or a 3D sketch that projects
//! or intersects another sketch's curves and points does not use that
//! sketch (mitcad#2045): the source stays as its light bulb or the default
//! says, so that more of its curves can be picked in the same Project. A light bulb set by hand wins until the
//! sketch gets its first consumer (or another one, below) or loses its
//! last one: the command that
//! does it forgets the setting, in the same undo step, so the sketch hides
//! or shows again (mitcad#7). With the user's preference *Hide a sketch
//! when a feature uses it* set to None ([`Document::set_used_sketch_hiding`],
//! mitcad#2393) a shown planar sketch that gets its first consumer keeps
//! its light bulb on: the command sets it, in the same undo step. Set to
//! Non-construction features (mitcad#3414) it is kept on only while
//! construction features (the Browser's Construction folder,
//! [`FeatureDef::construction_feature`]) are all that use it; the first other
//! consumer forgets it, so the sketch hides. A sketch shown by its light
//! bulb while features use it hides again when a command gives it another
//! consumer that hides it (mitcad#3605, GitHub mitcad/Mitcad#1215): a new
//! feature that uses it, or an edit that makes a feature use it; with All
//! features any such consumer, with Non-construction features a
//! non-construction one, with None none.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::sync::Arc;

use super::{DocState, Document, ModelError, invalid};
use crate::features::construction::DisplaySize;
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;

/// Whether a feature has a light bulb of its own: sketches and
/// construction planes, axes, points and joint origins, intersection
/// curves (mitcad#1405), helix curves (mitcad#1777) and 3D sketches
/// (mitcad#1524).
pub(super) fn has_visibility(def: &FeatureDef) -> bool {
    crate::joints::placed_geometry(def)
        || def.makes_curve()
        || matches!(def, FeatureDef::SpatialSketch(_))
}

/// The user's preference *Hide a sketch when a feature uses it*
/// (mitcad#2393, mitcad#3414): which features hide a shown planar sketch
/// when they start to use it. Runtime context of a document
/// ([`Document::set_used_sketch_hiding`]): never saved or undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum UsedSketchHiding {
    /// None: a shown sketch stays shown when a feature starts to use it
    /// (its light bulb is set on).
    None,
    /// All features: a sketch hides when its first consumer comes, as
    /// since mitcad#7 (the default).
    #[default]
    All,
    /// Non-construction features: a shown sketch stays shown while only
    /// construction features use it
    /// ([`FeatureDef::construction_feature`]) and hides
    /// when the first other feature uses it.
    NonConstruction,
}

impl UsedSketchHiding {
    /// Every value, in the order the preference lists them.
    pub const ALL: [UsedSketchHiding; 3] = [Self::None, Self::All, Self::NonConstruction];

    /// Its id: `none`, `all` or `non_construction`.
    pub fn id(self) -> &'static str {
        match self {
            Self::None => "none",
            Self::All => "all",
            Self::NonConstruction => "non_construction",
        }
    }

    /// The value of an id ([`UsedSketchHiding::id`]); None for others.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|mode| mode.id() == id)
    }

    /// Whether a feature that starts to use a sketch hides it.
    fn hides_for(self, def: &FeatureDef) -> bool {
        match self {
            Self::None => false,
            Self::All => true,
            Self::NonConstruction => !def.construction_feature(),
        }
    }
}

/// Whether a feature keeps a display size (mitcad#1748): construction
/// planes and axes, whose square and line the view draws at that size.
pub(crate) fn has_display_size(def: &FeatureDef) -> bool {
    matches!(
        def,
        FeatureDef::ConstructionPlane(_) | FeatureDef::ConstructionAxis(_)
    )
}

/// Whether a feature keeps where its drawing was moved to (mitcad#8084):
/// construction planes, whose rectangle moves within the plane.
pub(crate) fn has_display_offset(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::ConstructionPlane(_))
}

/// The largest display size kept, mm (a kilometre): larger values are
/// refused, so that a drag far out of the view stores no absurd size. The
/// same for each way a plane's drawing is moved.
const MAX_DATUM_DISPLAY_SIZE: f64 = 1.0e6;

/// Whether `size` is a display size kept for the construction plane
/// (`plane`) or axis `name`: finite, greater than 0 and at most
/// [`MAX_DATUM_DISPLAY_SIZE`], each side of a plane's rectangle; an axis
/// has one length. None (none set) always is.
fn check_display_size_value(
    name: &str,
    plane: bool,
    size: Option<DisplaySize>,
) -> Result<(), ModelError> {
    let Some(size) = size else {
        return Ok(());
    };
    if !plane && matches!(size, DisplaySize::Rectangle(_)) {
        return Err(invalid(format!(
            "{name} is drawn at one length: only a construction plane has a width and a height"
        )));
    }
    for size in size.sides() {
        if !(size.is_finite() && size > 0.0 && size <= MAX_DATUM_DISPLAY_SIZE) {
            return Err(invalid(format!(
                "the display size of {name} must be greater than 0 and at most {MAX_DATUM_DISPLAY_SIZE} mm, got {size}"
            )));
        }
    }
    Ok(())
}

/// Whether a construction plane's drawing can be moved by `offset`: each
/// way finite and at most [`MAX_DATUM_DISPLAY_SIZE`].
fn check_display_offset_value(name: &str, offset: Option<[f64; 2]>) -> Result<(), ModelError> {
    for by in offset.into_iter().flatten() {
        if !(by.is_finite() && by.abs() <= MAX_DATUM_DISPLAY_SIZE) {
            return Err(invalid(format!(
                "the drawing of {name} moves by at most {MAX_DATUM_DISPLAY_SIZE} mm each way, got {by}"
            )));
        }
    }
    Ok(())
}

impl DocState {
    /// The sketches some feature uses (a profile, curves or points).
    /// Suppressed features and those after the timeline marker count too,
    /// so suppressing or rolling back neither shows nor hides a sketch.
    /// Sketches and 3D sketches do not count (mitcad#2045): projecting or
    /// intersecting another sketch's curves and points does not use it.
    pub fn used_sketches(&self) -> BTreeSet<FeatureUid> {
        self.sketch_uses(UsedSketchHiding::None).0
    }

    /// [`DocState::used_sketches`], and the uses that hide a sketch
    /// (`hiding`, mitcad#3414, mitcad#3605): the `(sketch, consumer)` pairs
    /// of a planar sketch and a feature that uses it and hides it
    /// ([`UsedSketchHiding::hides_for`]): every use for
    /// [`UsedSketchHiding::All`], none for [`UsedSketchHiding::None`],
    /// those of non-construction features for
    /// [`UsedSketchHiding::NonConstruction`].
    #[doc(hidden)]
    pub fn sketch_uses(
        &self,
        hiding: UsedSketchHiding,
    ) -> (BTreeSet<FeatureUid>, BTreeSet<(FeatureUid, FeatureUid)>) {
        let sketches: BTreeSet<FeatureUid> = self
            .features
            .iter()
            .filter(|f| matches!(f.def, FeatureDef::Sketch(_)))
            .map(|f| f.uid)
            .collect();
        let mut used = BTreeSet::new();
        let mut hiding_uses = BTreeSet::new();
        if sketches.is_empty() {
            return (used, hiding_uses);
        }
        for entry in &self.features {
            if matches!(
                entry.def,
                FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)
            ) {
                continue;
            }
            let references = entry.def.info().references().features;
            let uses = references.intersection(&sketches).copied();
            if hiding.hides_for(&entry.def) {
                for uid in uses {
                    used.insert(uid);
                    hiding_uses.insert((uid, entry.uid));
                }
            } else {
                used.extend(uses);
            }
        }
        (used, hiding_uses)
    }

    /// The sketches each feature refers to, planar ones and 3D sketches
    /// too (the route of a Pipe or a Sweep, mitcad#1527), in timeline
    /// order; unlike [`DocState::used_sketches`], a sketch's projection
    /// sources count here;
    /// features that use none are left out. The browser lists a feature
    /// under each of its sketches (mitcad#177), and editing the feature
    /// shows them for its time. A 3D sketch is not hidden when a feature
    /// uses it ([`DocState::used_sketches`] counts planar ones only): its
    /// route stays in view under the pipe it makes.
    pub fn sketches_used_by(&self) -> BTreeMap<FeatureUid, Vec<FeatureUid>> {
        let order: HashMap<FeatureUid, usize> = self
            .features
            .iter()
            .enumerate()
            .filter(|(_, f)| matches!(f.def, FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)))
            .map(|(index, f)| (f.uid, index))
            .collect();
        let mut used = BTreeMap::new();
        if order.is_empty() {
            return used;
        }
        for entry in &self.features {
            let mut sketches: Vec<(usize, FeatureUid)> = entry
                .def
                .info()
                .references()
                .features
                .iter()
                .filter(|uid| **uid != entry.uid)
                .filter_map(|uid| order.get(uid).map(|index| (*index, *uid)))
                .collect();
            if !sketches.is_empty() {
                sketches.sort_unstable();
                used.insert(
                    entry.uid,
                    sketches.into_iter().map(|(_, uid)| uid).collect(),
                );
            }
        }
        used
    }

    /// Whether a feature is shown by default: a sketch while no feature
    /// uses it (`used`: [`DocState::used_sketches`]), construction geometry
    /// always.
    pub(crate) fn shown_by_default(entry: &FeatureEntry, used: &BTreeSet<FeatureUid>) -> bool {
        !(matches!(entry.def, FeatureDef::Sketch(_)) && used.contains(&entry.uid))
    }

    /// Whether a sketch or construction feature is shown: its light bulb
    /// when set, else the default; None for features without one.
    pub fn feature_shown(&self, entry: &FeatureEntry, used: &BTreeSet<FeatureUid>) -> Option<bool> {
        has_visibility(&entry.def).then(|| {
            self.feature_visibility
                .get(&entry.uid)
                .copied()
                .unwrap_or_else(|| Self::shown_by_default(entry, used))
        })
    }

    /// After a command, the state that follows `before`: forgets the light
    /// bulbs of the sketches that got their first consumer or lost their
    /// last one, so the default hides or shows them in the command's own
    /// undo step. The user's preference (`hiding`, mitcad#2393,
    /// mitcad#3414) keeps some shown: a planar sketch that was shown before
    /// and got its first consumer keeps its light bulb on (it is set, as
    /// the default now hides it) when no feature that hides it uses it
    /// ([`UsedSketchHiding::hides_for`]): any with None, only construction
    /// features with Non-construction features. With the latter, a sketch
    /// that a feature which hides it starts to use (an Extrude of a sketch
    /// a Helix Curve uses) has its light bulb forgotten too, so it hides.
    /// So has a used sketch that its light bulb shows when it gets another
    /// consumer that hides it (mitcad#3605): a feature that did not use it
    /// before the command and does after it (a second Extrude of a sketch
    /// shown again by hand, an edit that makes a feature use it). Which
    /// features use which sketches is compared, so an edit that keeps them
    /// (another distance, another region of the same sketch) leaves the
    /// light bulb as it was.
    /// A sketch the command made keeps the light bulb the command gave it,
    /// if any (a copy its source's, mitcad#2449: the copy of a used sketch
    /// its source shows was hidden again here), else follows the default.
    pub(crate) fn follow_sketch_use(&mut self, before: &DocState, hiding: UsedSketchHiding) {
        let same = self.features.len() == before.features.len()
            && self
                .features
                .iter()
                .zip(&before.features)
                .all(|(a, b)| Arc::ptr_eq(a, b));
        if same || (hiding == UsedSketchHiding::All && self.feature_visibility.is_empty()) {
            return;
        }
        let (was, was_hiding) = before.sketch_uses(hiding);
        let (now, now_hiding) = self.sketch_uses(hiding);
        // The sketches that a feature which hides them starts to use: their
        // first such consumer (mitcad#3414) or another one (mitcad#3605).
        let newly_hidden: BTreeSet<FeatureUid> = now_hiding
            .difference(&was_hiding)
            .map(|(sketch, _)| *sketch)
            .collect();
        // The sketches that stay shown: planar, there before, shown then,
        // and used by no feature that hides them.
        let kept: Vec<FeatureUid> = now
            .difference(&was)
            .copied()
            .filter(|uid| !newly_hidden.contains(uid))
            .filter(|uid| {
                before.entry(*uid).is_some_and(|entry| {
                    matches!(entry.def, FeatureDef::Sketch(_))
                        && before.feature_shown(entry, &was) == Some(true)
                })
            })
            .collect();
        // First consumer, last consumer lost, or a new consumer that hides
        // (with All any new consumer, with None never).
        for uid in was.symmetric_difference(&now).chain(&newly_hidden) {
            // (Only the sketches that were there before the command.)
            if before.entry(*uid).is_some() {
                self.feature_visibility.remove(uid);
            }
        }
        for uid in kept {
            if self.entry(uid).is_some() {
                self.feature_visibility.insert(uid, true);
            }
        }
    }

    /// The state with a feature moved to a timeline index, or why it
    /// cannot move there: every feature must still come after the features
    /// it refers to.
    pub(crate) fn moved(&self, uid: FeatureUid, index: usize) -> Result<DocState, ModelError> {
        self.moved_among_entries(uid, index, None)
    }

    /// [`DocState::moved`]; of the timeline's entries at its new place
    /// (mitcad#6671), after the first `entries`, else after them all.
    pub(crate) fn moved_among_entries(
        &self,
        uid: FeatureUid,
        index: usize,
        entries: Option<usize>,
    ) -> Result<DocState, ModelError> {
        let mut state = self.clone();
        state.settle_timeline_entries();
        let position = state.require(uid)?;
        if index >= state.features.len() {
            return Err(invalid(format!(
                "timeline index {index} is out of range (0 to {})",
                state.features.len() - 1
            )));
        }
        let entry = state.features.remove(position);
        let name = entry.name.clone();
        state.features.insert(index, entry);
        state.move_among_timeline_entries(position, index, entries);
        // Out of its timeline group, or into the one it lands in (P9).
        state.leave_group_for_move(uid);
        state.normalize_groups();
        for (i, entry) in state.features.iter().enumerate() {
            state
                .check_feature(i, entry)
                .map_err(|e| invalid(format!("{name} cannot move there: {}: {e}", entry.name)))?;
        }
        // Driven dimensions' references stay after their sketches
        // (mitcad#231).
        state
            .check_reference_order()
            .map_err(|e| invalid(format!("{name} cannot move there: {e}")))?;
        Ok(state)
    }
}

impl<K: Kernel> Document<K> {
    /// The light bulb set for a sketch or construction feature, by
    /// [`Document::set_feature_visible`] or a design file; None when it
    /// follows the default (see [`Document::feature_shown`]). Only a
    /// setting that differs from the default is kept, and a sketch's is
    /// forgotten when it gets its first consumer or loses its last one,
    /// and when it gets another consumer that hides it (mitcad#3605).
    pub fn feature_visible(&self, uid: FeatureUid) -> Option<bool> {
        self.state.feature_visibility.get(&uid).copied()
    }

    /// Which features hide a shown planar sketch when they start to use it
    /// (mitcad#2393, mitcad#3414): all of them by default, as since
    /// mitcad#7.
    pub fn used_sketch_hiding(&self) -> UsedSketchHiding {
        self.used_sketch_hiding
    }

    /// The user's preference *Hide a sketch when a feature uses it*
    /// (mitcad#2393, mitcad#3414; the application sets it before each
    /// command). None: a command that gives a shown planar sketch its first
    /// consumer sets its light bulb on, in its own undo step, so the sketch
    /// stays shown until it is hidden by hand. Non-construction features:
    /// the same while construction features are its only consumers; the
    /// command that gives it its first other consumer forgets the light
    /// bulb, so it hides. With All features and Non-construction features
    /// a sketch shown again by hand while used also hides when a command
    /// gives it another consumer that hides it (mitcad#3605). It changes
    /// what commands do from then on only: no
    /// light bulb changes now, nothing is recomputed, and it is neither
    /// saved nor undone.
    pub fn set_used_sketch_hiding(&mut self, hiding: UsedSketchHiding) {
        self.used_sketch_hiding = hiding;
    }

    /// Whether a sketch or construction feature is shown: its light bulb
    /// ([`Document::feature_visible`]) when set, else the default: a sketch
    /// is hidden while a feature uses it (suppressed and rolled back
    /// features too), construction geometry is shown. None for other
    /// features and unknown uids.
    pub fn feature_shown(&self, uid: FeatureUid) -> Option<bool> {
        let entry = self.state.entry(uid)?;
        self.state.feature_shown(entry, &self.state.used_sketches())
    }

    /// Shows or hides a sketch or a construction feature. An undo step
    /// (`Show Sketch1`, `Hide Plane1`) unless nothing changes; nothing is
    /// recomputed. The light bulb is kept only when it differs from the
    /// default ([`Document::feature_shown`]): showing a sketch no feature
    /// uses, or hiding a used one that was shown by hand, forgets it.
    pub fn set_feature_visible(
        &mut self,
        uid: FeatureUid,
        visible: bool,
    ) -> Result<(), ModelError> {
        let position = self.state.require(uid)?;
        let entry = &self.state.features[position];
        if !has_visibility(&entry.def) {
            return Err(invalid(format!(
                "{} has no visibility of its own; show or hide its bodies",
                entry.name
            )));
        }
        let used = self.state.used_sketches();
        if self.state.feature_shown(entry, &used) == Some(visible) {
            return Ok(());
        }
        let default = DocState::shown_by_default(entry, &used);
        let verb = if visible { "Show" } else { "Hide" };
        let label = format!("{verb} {}", entry.name);
        self.apply_with(|state| {
            if visible == default {
                state.feature_visibility.remove(&uid);
            } else {
                state.feature_visibility.insert(uid, visible);
            }
            Ok((label, (), false))
        })
    }

    /// How large a construction plane (a square's side, or its width and
    /// height, mitcad#8084) or axis is drawn, mm, where its resize handles
    /// or its panel set it ([`Document::set_datum_display_size`]); None: the
    /// application's default size (mitcad#1748).
    pub fn datum_display_size(&self, uid: FeatureUid) -> Option<DisplaySize> {
        self.state.datum_display_sizes.get(&uid).copied()
    }

    /// How far a construction plane's drawing is moved from where it is
    /// fitted, mm along the plane's x and y axes
    /// ([`Document::set_datum_display_offset`], mitcad#8084); None: not.
    pub fn datum_display_offset(&self, uid: FeatureUid) -> Option<[f64; 2]> {
        self.state.datum_display_offsets.get(&uid).copied()
    }

    /// Sets how large a construction plane (its square's side, or its width
    /// and height) or axis (its line's length) is drawn, mm; None goes back
    /// to the default size. `offset` sets with it where a plane is drawn
    /// ([`Self::set_datum_display_offset`]; a corner dragged moves the
    /// middle too, mitcad#8084), None leaves that as it is. An undo step
    /// (`Resize Plane1`, `Reset Size and Position Plane1` when both are
    /// cleared) unless nothing changes; nothing is recomputed and the
    /// datum's geometry stays as it is: only the view's drawing follows
    /// (mitcad#1748). Kept and saved with the feature (`"display_size"`),
    /// forgotten when the feature is deleted.
    pub fn set_datum_display_size(
        &mut self,
        uid: FeatureUid,
        size: Option<DisplaySize>,
        offset: Option<Option<[f64; 2]>>,
    ) -> Result<(), ModelError> {
        self.check_datum_display_size(uid, size)?;
        if let Some(offset) = offset {
            self.check_datum_display_offset(uid, offset)?;
        }
        let action = if size.is_none() && offset == Some(None) {
            "Reset Size and Position"
        } else {
            "Resize"
        };
        let offset = offset.unwrap_or_else(|| self.datum_display_offset(uid));
        self.set_datum_drawing(uid, action, size, offset)
    }

    /// Moves a construction plane's drawing within its plane, mm along the
    /// plane's x and y axes from where it is fitted to what it is made from
    /// (mitcad#8084), so that it keeps its distance when the model changes;
    /// None (or no shift) puts it back there. An undo step (`Move Plane1`)
    /// unless nothing changes; only the view's drawing follows. Kept and
    /// saved with the feature (`"display_offset"`), forgotten when the
    /// feature is deleted.
    pub fn set_datum_display_offset(
        &mut self,
        uid: FeatureUid,
        offset: Option<[f64; 2]>,
    ) -> Result<(), ModelError> {
        self.check_datum_display_offset(uid, offset)?;
        self.set_datum_drawing(uid, "Move", self.datum_display_size(uid), offset)
    }

    /// Keeps a checked size and shift, one undo step named `action` and the
    /// feature's name unless both are kept so already.
    fn set_datum_drawing(
        &mut self,
        uid: FeatureUid,
        action: &str,
        size: Option<DisplaySize>,
        offset: Option<[f64; 2]>,
    ) -> Result<(), ModelError> {
        let size = size.map(DisplaySize::simplified);
        let offset = offset.filter(|by| by.iter().any(|v| *v != 0.0));
        if self.datum_display_size(uid) == size && self.datum_display_offset(uid) == offset {
            return Ok(());
        }
        let position = self.state.require(uid)?;
        let label = format!("{action} {}", self.state.features[position].name);
        self.apply_with(|state| {
            match size {
                Some(size) => state.datum_display_sizes.insert(uid, size),
                None => state.datum_display_sizes.remove(&uid),
            };
            match offset {
                Some(offset) => state.datum_display_offsets.insert(uid, offset),
                None => state.datum_display_offsets.remove(&uid),
            };
            Ok((label, (), false))
        })
    }

    /// Whether a feature takes `size` as its display size
    /// ([`Self::set_datum_display_size`]): a construction plane or axis,
    /// and a size that is finite, greater than 0 and at most a kilometre
    /// (None always), a width and a height only for a plane. The refusal
    /// says which.
    pub fn check_datum_display_size(
        &self,
        uid: FeatureUid,
        size: Option<DisplaySize>,
    ) -> Result<(), ModelError> {
        let position = self.state.require(uid)?;
        let entry = &self.state.features[position];
        if !has_display_size(&entry.def) {
            return Err(invalid(format!(
                "{} has no display size: only construction planes and axes are resized",
                entry.name
            )));
        }
        check_display_size_value(&entry.name, has_display_offset(&entry.def), size)
    }

    /// Whether a feature's drawing can be moved by `offset`
    /// ([`Self::set_datum_display_offset`]): a construction plane's, by at
    /// most a kilometre each way; None (not moved) also for an axis.
    pub fn check_datum_display_offset(
        &self,
        uid: FeatureUid,
        offset: Option<[f64; 2]>,
    ) -> Result<(), ModelError> {
        let position = self.state.require(uid)?;
        let entry = &self.state.features[position];
        let allowed = if offset.is_some() {
            has_display_offset(&entry.def)
        } else {
            has_display_size(&entry.def)
        };
        if !allowed {
            return Err(invalid(format!(
                "{} has no display position: only construction planes are moved",
                entry.name
            )));
        }
        check_display_offset_value(&entry.name, offset)
    }

    /// Whether `size` and `offset` are a display size and a shift that a
    /// construction plane (`plane`) or axis keeps, before it is added
    /// (mitcad#4634: `add_feature`'s `display_size`; mitcad#8084:
    /// `display_offset`): as [`Self::check_datum_display_size`] and
    /// [`Self::check_datum_display_offset`] say. `what` names it in the
    /// refusal ("the plane").
    pub fn check_display_values(
        &self,
        what: &str,
        plane: bool,
        size: Option<DisplaySize>,
        offset: Option<[f64; 2]>,
    ) -> Result<(), ModelError> {
        check_display_size_value(what, plane, size)?;
        if offset.is_some() && !plane {
            return Err(invalid(format!(
                "{what} has no display position: only construction planes are moved"
            )));
        }
        check_display_offset_value(what, offset)
    }

    /// Whether a construction plane or axis is drawn at a size on the
    /// screen (Keep Screen Size, mitcad#4634): false when not set.
    pub fn datum_screen_size(&self, uid: FeatureUid) -> bool {
        self.state.datum_screen_sizes.contains(&uid)
    }

    /// Sets whether the application draws a construction plane or axis at a
    /// size on the screen, whatever the zoom (Keep Screen Size,
    /// mitcad#4634), instead of in millimetres. An undo step (`Keep Screen
    /// Size Plane1`, `Model Size Plane1` when it goes off) unless nothing
    /// changes; nothing is recomputed and the datum's geometry stays as it
    /// is: only the view's drawing follows. Its display size
    /// ([`Self::datum_display_size`]) is kept as it is, so that the drawing
    /// in millimetres comes back when the switch goes off. Kept and saved
    /// with the feature (`"screen_size": true`), forgotten when the feature
    /// is deleted.
    pub fn set_datum_screen_size(&mut self, uid: FeatureUid, on: bool) -> Result<(), ModelError> {
        let position = self.state.require(uid)?;
        let entry = &self.state.features[position];
        if !has_display_size(&entry.def) {
            return Err(invalid(format!(
                "{} has no screen size: only construction planes and axes keep one",
                entry.name
            )));
        }
        if self.state.datum_screen_sizes.contains(&uid) == on {
            return Ok(());
        }
        let label = if on {
            format!("Keep Screen Size {}", entry.name)
        } else {
            format!("Model Size {}", entry.name)
        };
        self.apply_with(|state| {
            if on {
                state.datum_screen_sizes.insert(uid);
            } else {
                state.datum_screen_sizes.remove(&uid);
            }
            Ok((label, (), false))
        })
    }

    /// The features that refer to a feature, directly or through others,
    /// in timeline order: what deleting it with its dependents deletes too.
    pub fn feature_dependents(&self, uid: FeatureUid) -> Result<Vec<FeatureUid>, ModelError> {
        self.state.require(uid)?;
        Ok(self.state.dependents(&BTreeSet::from([uid])))
    }

    /// Whether a feature can move to a timeline index; the reason when not.
    pub fn check_reorder(&self, uid: FeatureUid, index: usize) -> Result<(), ModelError> {
        self.state.moved(uid, index).map(|_| ())
    }
}
