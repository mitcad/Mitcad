// SPDX-License-Identifier: MIT
//! What the browser shows that the document keeps (P9): the root's Origin
//! folder shown or not, the bodies and components the view is isolated to,
//! View › Show, the eyes of each component's Bodies, Sketches and
//! Construction folders (mitcad#1771) and of the root's Annotations folder
//! (mitcad#2041), the sketches whose dimensions are
//! drawn outside sketch mode (mitcad#1772), the joints drawn in the view by
//! their eyes and their Joints folders' (mitcad#4351), and the favourite
//! parameters.
//! Each change is an undo step that recomputes nothing, as the light bulbs
//! are (`browser.rs`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{Document, InstanceView, ModelError, invalid};
use crate::features::{FeatureDef, is_false};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;

/// A body or a component occurrence the view is isolated to, as the
/// browser names it: a body (in the occurrence that places it, empty for
/// the root's), or an occurrence by its path from the root (`O1/O4`).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Isolated {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub occurrence: String,
}

/// The document's display state.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DisplayState {
    /// The root's origin planes, axes and point are shown.
    #[serde(default, skip_serializing_if = "is_false")]
    pub origin: bool,
    /// Only these are shown (Isolate); none: everything.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub isolated: Vec<Isolated>,
    /// The Center of Mass marker (mitcad#1094): there or not, and shown
    /// or hidden by its light bulb.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub center_of_mass: Option<CenterOfMassMarker>,
    /// What View › Show hides in the whole design (mitcad#1287).
    #[serde(default, skip_serializing_if = "HiddenKinds::is_default")]
    pub hidden: HiddenKinds,
    /// The Browser folders each component's own eyes hide (mitcad#1771),
    /// by component; a component with none hidden has no entry.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub folders: BTreeMap<ComponentUid, HiddenFolders>,
    /// The sketches whose dimensions the view draws while they are shown
    /// and not edited (mitcad#1772: the sketch row's Show Dimensions).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub sketch_dimensions: BTreeSet<FeatureUid>,
    /// The bodies and sketches the view does not pick, each in one
    /// occurrence (mitcad#3244, `selectable.rs`).
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub unselectable: BTreeSet<super::selectable::Unselectable>,
    /// The joints and as-built joints whose own eyes draw their frames in
    /// the view (mitcad#4351); none until the user turns one on.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub shown_joints: BTreeSet<FeatureUid>,
    /// Where each sketch of a component without links was made
    /// (mitcad#4478, `sketch_places.rs`): an occurrence path from the root
    /// (`O1/O4`), by sketch. None in designs saved before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sketch_places: BTreeMap<FeatureUid, String>,
}

/// A component's Browser folder with an eye of its own (mitcad#1771): its
/// Bodies, its Sketches and its Construction; and the root's Annotations
/// (mitcad#2041), the design's annotations, which only the root has.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Folder {
    Bodies,
    Sketches,
    Construction,
    Annotations,
    /// The component's origin and its joint origins (mitcad#3997: a
    /// library component's mount frames), hidden for it alone; what Place
    /// Component and Joint use of them works hidden too.
    Origins,
    /// The component's joints and as-built joints drawn in the view by
    /// their frames (mitcad#4351). Unlike the other folders it is off until
    /// its eye turns it on: then every joint of the component is drawn,
    /// whatever its own eye says.
    Joints,
}

/// The folders of one component hidden by their eyes (mitcad#1771): the
/// view leaves out everything in a hidden folder whatever the items' own
/// light bulbs say, which stay as they are and decide again when the
/// folder is shown.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiddenFolders {
    /// The component's bodies.
    #[serde(default, skip_serializing_if = "is_false")]
    pub bodies: bool,
    /// The component's sketches.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sketches: bool,
    /// The component's construction planes, axes, points and Intersection
    /// Curves.
    #[serde(default, skip_serializing_if = "is_false")]
    pub construction: bool,
    /// The design's annotations (mitcad#2041): the root's only.
    #[serde(default, skip_serializing_if = "is_false")]
    pub annotations: bool,
    /// The component's origin and joint origins (mitcad#3997).
    #[serde(default, skip_serializing_if = "is_false")]
    pub origins: bool,
    /// The component's Joints folder shown by its eye (mitcad#4351): the
    /// one folder that is hidden until the user shows it, so a design saved
    /// before it draws no joint.
    #[serde(default, skip_serializing_if = "is_false")]
    pub joints_shown: bool,
}

impl HiddenFolders {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether the folder is hidden.
    pub fn hides(&self, folder: Folder) -> bool {
        match folder {
            Folder::Bodies => self.bodies,
            Folder::Sketches => self.sketches,
            Folder::Construction => self.construction,
            Folder::Annotations => self.annotations,
            Folder::Origins => self.origins,
            Folder::Joints => !self.joints_shown,
        }
    }

    fn set(&mut self, folder: Folder, hidden: bool) {
        match folder {
            Folder::Bodies => self.bodies = hidden,
            Folder::Sketches => self.sketches = hidden,
            Folder::Construction => self.construction = hidden,
            Folder::Annotations => self.annotations = hidden,
            Folder::Origins => self.origins = hidden,
            Folder::Joints => self.joints_shown = !hidden,
        }
    }
}

/// The kinds of items View › Show hides in the whole design, every
/// component's (mitcad#1287): the view leaves them out whatever their own
/// light bulbs say, which stay as they are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HiddenKinds {
    /// The design's origin and the joint origins.
    #[serde(default, skip_serializing_if = "is_false")]
    pub origins: bool,
    /// Construction planes, axes and points.
    #[serde(default, skip_serializing_if = "is_false")]
    pub construction: bool,
    /// Sketches.
    #[serde(default, skip_serializing_if = "is_false")]
    pub sketches: bool,
}

impl HiddenKinds {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The Center of Mass marker of the browser's row under Origin
/// (mitcad#1094): the view draws it at the center of mass of the design's
/// bodies as placed (the `center_of_mass` query) while it is shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CenterOfMassMarker {
    pub visible: bool,
}

impl DisplayState {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// Whether a component's folder is shown by its eye (mitcad#1771):
    /// every folder is until the user hides it, but the Joints folder,
    /// which is hidden until the user shows it (mitcad#4351).
    pub fn folder_shown(&self, component: ComponentUid, folder: Folder) -> bool {
        !self
            .folders
            .get(&component)
            .copied()
            .unwrap_or_default()
            .hides(folder)
    }
}

/// The occurrence uids of a path (`O1/O4`).
pub(super) fn path_uids(path: &str) -> Result<Vec<OccurrenceUid>, String> {
    path.split('/')
        .map(|part| {
            part.parse::<OccurrenceUid>()
                .map_err(|_| format!("{path} is not an occurrence path such as O1/O4"))
        })
        .collect()
}

/// Whether an isolation ([`Document::isolation`]) shows a body placed at
/// an occurrence path (empty for the root's), as the view decides it
/// (mitcad#1702): the body isolated at that path, or the path in an
/// isolated occurrence. Everything while nothing is isolated.
pub(crate) fn isolation_shows(
    isolation: &[Isolated],
    body: BodyUid,
    path: &[OccurrenceUid],
) -> bool {
    isolation.is_empty()
        || isolation.iter().any(|item| match item.body {
            Some(isolated) => {
                isolated == body
                    && if item.occurrence.is_empty() {
                        path.is_empty()
                    } else {
                        path_uids(&item.occurrence).is_ok_and(|uids| uids == path)
                    }
            }
            None => path_uids(&item.occurrence)
                .is_ok_and(|uids| !uids.is_empty() && path.starts_with(&uids)),
        })
}

/// Whether the view shows a placement (mitcad#4280): it is visible (its
/// light bulbs, its component's Bodies folder and every occurrence on its
/// path, the `instances` query's `visible`) and the isolation shows it
/// ([`isolation_shows`]).
pub(crate) fn instance_shown(isolation: &[Isolated], instance: &InstanceView) -> bool {
    instance.visible && isolation_shows(isolation, instance.body, &instance.path)
}

impl<K: Kernel> Document<K> {
    pub fn display(&self) -> &DisplayState {
        &self.state.display
    }

    /// The placements the view shows (mitcad#4280): the visible ones, and
    /// while something is isolated only those the isolation shows. What
    /// File › Export's Visible bodies writes and its web page and glTF
    /// types hold (the `instances` query's `shown`).
    pub fn shown_instances(&self) -> Vec<InstanceView> {
        let isolation = self.isolation();
        self.instances()
            .into_iter()
            .filter(|i| instance_shown(&isolation, i))
            .collect()
    }

    /// The isolated items that are there at the marker: bodies that exist
    /// and occurrences whose path does. When none of them is, nothing is
    /// isolated (a deleted body leaves the view whole).
    pub fn isolation(&self) -> Vec<Isolated> {
        if self.state.display.isolated.is_empty() {
            return Vec::new(); // the usual case, asked on every refresh
        }
        let bodies: BTreeSet<BodyUid> = self.bodies().iter().map(|b| b.uid).collect();
        let assembly = self.assembly();
        let placed = |path: &str| {
            path.is_empty()
                || path_uids(path)
                    .is_ok_and(|uids| uids.iter().all(|uid| assembly.occurrence(*uid).is_some()))
        };
        self.state
            .display
            .isolated
            .iter()
            .filter(|item| {
                placed(&item.occurrence) && item.body.is_none_or(|b| bodies.contains(&b))
            })
            .cloned()
            .collect()
    }

    /// Shows or hides the root's Origin folder: an undo step (`Show
    /// Origin`) unless nothing changes.
    pub fn set_origin_visible(&mut self, visible: bool) -> Result<(), ModelError> {
        if self.state.display.origin == visible {
            return Ok(());
        }
        let label = if visible {
            "Show Origin"
        } else {
            "Hide Origin"
        };
        self.apply_with(|state| {
            state.display.origin = visible;
            Ok((label.to_owned(), (), false))
        })
    }

    /// Shows or hides the root's Origin folder as the design opens
    /// (mitcad#1683: the application shows a new design's origin): no undo
    /// step and no new revision, so the document stays as modified as it
    /// was, as [`Document::activate_component_on_open`] activates.
    pub fn set_origin_visible_on_open(&mut self, visible: bool) {
        self.state.display.origin = visible;
    }

    /// Isolates the view to bodies and occurrences (none: Unisolate): an
    /// undo step unless nothing changes.
    pub fn set_isolation(&mut self, items: Vec<Isolated>) -> Result<(), ModelError> {
        for item in &items {
            if item.body.is_none() && item.occurrence.is_empty() {
                return Err(invalid("isolate a body or an occurrence"));
            }
            if !item.occurrence.is_empty() {
                for uid in path_uids(&item.occurrence).map_err(invalid)? {
                    if self.assembly().occurrence(uid).is_none() {
                        return Err(invalid(format!("occurrence {uid} does not exist")));
                    }
                }
            }
        }
        let mut items = items;
        items.sort();
        items.dedup();
        if self.state.display.isolated == items {
            return Ok(());
        }
        // One whole label for one and for several: no "(s)" (mitcad#1759).
        let label = match items.len() {
            0 => "Unisolate".to_owned(),
            1 => "Isolate an item".to_owned(),
            n => format!("Isolate {n} items"),
        };
        self.apply_with(|state| {
            state.display.isolated = items;
            Ok((label, (), false))
        })
    }

    /// Marks a parameter a favourite or not (Change Parameters' star): its
    /// own `published` flag since mitcad#2691
    /// ([`Document::set_parameter_form`]); an undo step unless nothing
    /// changes.
    pub fn set_parameter_favorite(&mut self, name: &str, favorite: bool) -> Result<(), ModelError> {
        let edit = super::FieldEdit {
            published: Some(Some(favorite)),
            ..super::FieldEdit::default()
        };
        self.set_parameter_form(name, &edit).map(|_| ())
    }

    /// Whether a parameter is a favourite: published (mitcad#2691).
    pub fn is_favorite_parameter(&self, name: &str) -> bool {
        self.is_published_parameter(name)
    }

    // The Center of Mass marker (mitcad#1094): display state as the Origin
    // folder is, each change an undo step that recomputes nothing.

    /// Adds the Center of Mass marker, shown (`Add Center of Mass`); a
    /// hidden one is shown (`Show Center of Mass`), a shown one stays as
    /// it is.
    pub fn add_center_of_mass(&mut self) -> Result<(), ModelError> {
        let label = match self.state.display.center_of_mass {
            Some(CenterOfMassMarker { visible: true }) => return Ok(()),
            Some(_) => "Show Center of Mass",
            None => "Add Center of Mass",
        };
        self.apply_with(|state| {
            state.display.center_of_mass = Some(CenterOfMassMarker { visible: true });
            Ok((label.to_owned(), (), false))
        })
    }

    /// Shows or hides the Center of Mass marker (`Show Center of Mass`,
    /// `Hide Center of Mass`) unless nothing changes; refused while there
    /// is none.
    pub fn set_center_of_mass_visible(&mut self, visible: bool) -> Result<(), ModelError> {
        let Some(marker) = self.state.display.center_of_mass else {
            return Err(invalid("the design has no Center of Mass marker"));
        };
        if marker.visible == visible {
            return Ok(());
        }
        let label = if visible {
            "Show Center of Mass"
        } else {
            "Hide Center of Mass"
        };
        self.apply_with(|state| {
            state.display.center_of_mass = Some(CenterOfMassMarker { visible });
            Ok((label.to_owned(), (), false))
        })
    }

    /// Deletes the Center of Mass marker (`Delete Center of Mass`);
    /// refused while there is none.
    pub fn delete_center_of_mass(&mut self) -> Result<(), ModelError> {
        if self.state.display.center_of_mass.is_none() {
            return Err(invalid("the design has no Center of Mass marker"));
        }
        self.apply_with(|state| {
            state.display.center_of_mass = None;
            Ok(("Delete Center of Mass".to_owned(), (), false))
        })
    }

    // View › Show (mitcad#1287): display state as the Origin folder is,
    // each change an undo step that recomputes nothing.

    /// Shows or hides the origins, the construction geometry or the
    /// sketches of the whole design (`Some(true)` shows, `None` leaves the
    /// kind as it is): one undo step (`Hide All Construction`) unless
    /// nothing changes. No feature's own light bulb changes.
    pub fn set_view_show(
        &mut self,
        origins: Option<bool>,
        construction: Option<bool>,
        sketches: Option<bool>,
    ) -> Result<(), ModelError> {
        if origins.is_none() && construction.is_none() && sketches.is_none() {
            return Err(invalid(
                "set_view_show needs origins, construction or sketches",
            ));
        }
        let before = self.state.display.hidden;
        let mut after = before;
        let mut parts = Vec::new();
        for (shown, hidden, name) in [
            (origins, &mut after.origins, "Origins"),
            (construction, &mut after.construction, "Construction"),
            (sketches, &mut after.sketches, "Sketches"),
        ] {
            if let Some(shown) = shown
                && *hidden == shown
            {
                *hidden = !shown;
                parts.push(format!(
                    "{} All {name}",
                    if shown { "Show" } else { "Hide" }
                ));
            }
        }
        if after == before {
            return Ok(());
        }
        let label = parts.join(", ");
        self.apply_with(|state| {
            state.display.hidden = after;
            Ok((label, (), false))
        })
    }

    // The eyes of each component's Bodies, Sketches and Construction
    // folders (mitcad#1771) and of the root's Annotations folder
    // (mitcad#2041): display state as View › Show's, each change an undo
    // step that recomputes nothing.

    /// Shows or hides a component's folder by its eye (`Hide Sketches`,
    /// `Show Bodies`, `Hide Annotations`) unless nothing changes. No item's
    /// own light bulb changes: a hidden folder leaves its items out of the
    /// view, a shown one lets each follow its own light bulb (and a body its
    /// Show When). The Annotations folder is the root's only: another
    /// component's is refused.
    pub fn set_folder_visible(
        &mut self,
        component: ComponentUid,
        folder: Folder,
        visible: bool,
    ) -> Result<(), ModelError> {
        if !self.assembly().exists(component) {
            return Err(invalid(format!("{component} does not exist")));
        }
        if folder == Folder::Annotations && component != ComponentUid::ROOT {
            return Err(invalid("only the root has an Annotations folder"));
        }
        if self.state.display.folder_shown(component, folder) == visible {
            return Ok(());
        }
        let label = match (folder, visible) {
            (Folder::Bodies, true) => "Show Bodies",
            (Folder::Bodies, false) => "Hide Bodies",
            (Folder::Sketches, true) => "Show Sketches",
            (Folder::Sketches, false) => "Hide Sketches",
            (Folder::Construction, true) => "Show Construction",
            (Folder::Construction, false) => "Hide Construction",
            (Folder::Annotations, true) => "Show Annotations",
            (Folder::Annotations, false) => "Hide Annotations",
            (Folder::Origins, true) => "Show Origins",
            (Folder::Origins, false) => "Hide Origins",
            (Folder::Joints, true) => "Show Joints",
            (Folder::Joints, false) => "Hide Joints",
        };
        self.apply_with(|state| {
            let mut hidden = state
                .display
                .folders
                .get(&component)
                .copied()
                .unwrap_or_default();
            hidden.set(folder, !visible);
            if hidden.is_default() {
                state.display.folders.remove(&component);
            } else {
                state.display.folders.insert(component, hidden);
            }
            Ok((label.to_owned(), (), false))
        })
    }

    /// Whether a component's folder is shown by its eye (mitcad#1771).
    pub fn folder_shown(&self, component: ComponentUid, folder: Folder) -> bool {
        self.state.display.folder_shown(component, folder)
    }

    /// The origins of components an insert just made hidden or shown
    /// (mitcad#3997), as part of the insert's own undo step: the state is
    /// changed in place, no step of its own. A library component's are
    /// hidden unless asked for; see [`super::InsertOptions::show_origins`].
    pub(crate) fn set_inserted_origins(&mut self, components: &[ComponentUid], shown: bool) {
        for component in components {
            let mut hidden = self
                .state
                .display
                .folders
                .get(component)
                .copied()
                .unwrap_or_default();
            hidden.set(Folder::Origins, !shown);
            if hidden.is_default() {
                self.state.display.folders.remove(component);
            } else {
                self.state.display.folders.insert(*component, hidden);
            }
        }
    }

    // Show Dimensions of a sketch's row (mitcad#1772): display state as View
    // › Show's, each change an undo step that recomputes nothing.

    /// Draws a planar sketch's dimensions outside sketch mode or stops
    /// drawing them (`Show Dimensions of Sketch1`, `Hide Dimensions of
    /// Sketch1`) unless nothing changes. Its definition and light bulb stay
    /// as they are; a sketch that is not there, or a 3D sketch, is refused.
    pub fn set_sketch_dimensions_shown(
        &mut self,
        sketch: FeatureUid,
        shown: bool,
    ) -> Result<(), ModelError> {
        let Some(entry) = self.state.entry(sketch) else {
            return Err(invalid(format!("{sketch} does not exist")));
        };
        if !matches!(entry.def, FeatureDef::Sketch(_)) {
            return Err(invalid(format!(
                "{} is not a sketch whose dimensions can be shown",
                entry.name
            )));
        }
        if self.state.display.sketch_dimensions.contains(&sketch) == shown {
            return Ok(());
        }
        // Whole labels, each a message of its own (mitcad#1284).
        let label = if shown {
            format!("Show Dimensions of {}", entry.name)
        } else {
            format!("Hide Dimensions of {}", entry.name)
        };
        self.apply_with(|state| {
            if shown {
                state.display.sketch_dimensions.insert(sketch);
            } else {
                state.display.sketch_dimensions.remove(&sketch);
            }
            Ok((label, (), false))
        })
    }

    /// The sketches whose dimensions are drawn outside sketch mode
    /// (mitcad#1772) that are in the design, in uid order.
    pub fn sketches_with_dimensions_shown(&self) -> Vec<FeatureUid> {
        self.state
            .display
            .sketch_dimensions
            .iter()
            .copied()
            .filter(|uid| {
                self.state
                    .entry(*uid)
                    .is_some_and(|entry| matches!(entry.def, FeatureDef::Sketch(_)))
            })
            .collect()
    }

    // The eye of a joint's row (mitcad#4351): display state as the folders'
    // eyes, each change an undo step that recomputes nothing.

    /// Draws a joint's or an as-built joint's frames in the view or stops
    /// drawing them by its own eye (`Show Joint1`, `Hide Joint1`) unless
    /// nothing changes. Its definition stays as it is; another feature is
    /// refused. Its component's Joints folder, shown, draws it whatever
    /// its own eye says ([`Document::joint_drawn`]).
    pub fn set_joint_shown(&mut self, joint: FeatureUid, shown: bool) -> Result<(), ModelError> {
        let Some(entry) = self.state.entry(joint) else {
            return Err(invalid(format!("{joint} does not exist")));
        };
        if !has_joint_eye(&entry.def) {
            return Err(invalid(format!(
                "{} is not a joint whose frames can be shown",
                entry.name
            )));
        }
        if self.state.display.shown_joints.contains(&joint) == shown {
            return Ok(());
        }
        // Whole labels, each a message of its own (mitcad#1284).
        let label = if shown {
            format!("Show {}", entry.name)
        } else {
            format!("Hide {}", entry.name)
        };
        self.apply_with(|state| {
            if shown {
                state.display.shown_joints.insert(joint);
            } else {
                state.display.shown_joints.remove(&joint);
            }
            Ok((label, (), false))
        })
    }

    /// The joints and as-built joints whose own eyes are on (mitcad#4351)
    /// that are in the design, in uid order.
    pub fn joints_shown(&self) -> Vec<FeatureUid> {
        self.state
            .display
            .shown_joints
            .iter()
            .copied()
            .filter(|uid| {
                self.state
                    .entry(*uid)
                    .is_some_and(|entry| has_joint_eye(&entry.def))
            })
            .collect()
    }

    /// Whether the view draws a joint's frames (mitcad#4351): its own eye
    /// on, or its component's Joints folder shown. False for a feature
    /// that is no joint or not there.
    pub fn joint_drawn(&self, joint: FeatureUid) -> bool {
        self.state.entry(joint).is_some_and(|entry| {
            has_joint_eye(&entry.def)
                && (self.state.display.shown_joints.contains(&joint)
                    || self
                        .state
                        .display
                        .folder_shown(entry.component, Folder::Joints))
        })
    }
}

/// Whether a feature's row has the eye that draws its frames in the view
/// (mitcad#4351): a joint or an as-built joint. A constraint set, a rigid
/// group and a motion link have no frame of their own to draw; a joint
/// origin has its light bulb.
pub(crate) fn has_joint_eye(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::Joint(_) | FeatureDef::AsBuiltJoint(_))
}
