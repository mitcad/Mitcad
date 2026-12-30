// SPDX-License-Identifier: MIT
//! What the browser shows that the document keeps (P9): the root's Origin
//! folder shown or not, the bodies and components the view is isolated to,
//! View › Show, the eyes of each component's Bodies, Sketches and
//! Construction folders (mitcad#1771) and of the root's Annotations folder
//! (mitcad#2041), the sketches whose dimensions are
//! drawn outside sketch mode (mitcad#1772), the joints drawn in the view by
//! their eyes and their Joints folders' (mitcad#4351), and the favourite
//! parameters. View › Show's kinds are finer since mitcad#5530 (planes,
//! axes, points and curves apart, planar and 3D sketches apart, surface and
//! mesh bodies, joints, annotations), and each can be hidden in one
//! occurrence and everything below it as well as in the whole design.
//! Each change is an undo step that recomputes nothing, as the light bulbs
//! are (`browser.rs`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{DocState, Document, InstanceView, ModelError, invalid};
use crate::exchange::BodyKind;
use crate::features::{FeatureDef, OccurrencePath, is_false};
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
    /// (`O1/O4`), by sketch. None in designs saved before. It follows the
    /// commands that change the path (mitcad#6523).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sketch_places: BTreeMap<FeatureUid, String>,
    /// What View › Show hides in one occurrence and everything below it
    /// (mitcad#5530: a component row's Show in Subassembly), by the
    /// occurrence's path from the root (`O1/O4`); added to [`Self::hidden`].
    /// None in designs saved before.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub scoped: BTreeMap<String, HiddenKinds>,
    /// The occurrences whose Origin folder's eye draws their component's
    /// origin where they place it, whatever component is active
    /// (mitcad#6001, `occurrence_origins.rs`), by their paths from the root
    /// (`O1/O4`). None in designs saved before.
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub occurrence_origins: BTreeSet<String>,
}

impl Isolated {
    /// Its occurrence as a path from the root; an empty one for a body of
    /// the root. None when it cannot be read.
    pub(super) fn path(&self) -> Option<Vec<OccurrenceUid>> {
        if self.occurrence.is_empty() {
            return Some(Vec::new());
        }
        path_uids(&self.occurrence).ok()
    }
}

impl DisplayState {
    /// What is kept of the body `old` is that of `new`, which took its place
    /// in its component (Convert to Features, mitcad#6325): its place in the
    /// isolation and its row's Selectable, in each occurrence.
    #[doc(hidden)]
    pub fn replace_body(&mut self, old: BodyUid, new: BodyUid) {
        let mut replaced = false;
        for item in &mut self.isolated {
            if item.body == Some(old) {
                item.body = Some(new);
                replaced = true;
            }
        }
        if replaced {
            // In the order Isolate keeps them.
            self.isolated.sort();
        }
        if self.unselectable.iter().any(|item| item.body == Some(old)) {
            self.unselectable = std::mem::take(&mut self.unselectable)
                .into_iter()
                .map(|mut item| {
                    if item.body == Some(old) {
                        item.body = Some(new);
                    }
                    item
                })
                .collect();
        }
    }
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
    /// Component and Joint use of them works hidden too. A component from a
    /// library has them hidden until the user shows them (mitcad#7679,
    /// `library_origins.rs`).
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
    /// The component's origin and joint origins (mitcad#3997): hidden or
    /// shown by the user's choice. None: hidden for a component from a
    /// library, shown for another (mitcad#7679, `library_origins.rs`). A
    /// shown one is `false` in the file, which a MitCad before that reads as
    /// it always did.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origins: Option<bool>,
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

    /// Hides or shows the folder; the origins by the user's choice
    /// ([`DocState::show_origins`] keeps one only where it says something).
    fn set(&mut self, folder: Folder, hidden: bool) {
        match folder {
            Folder::Bodies => self.bodies = hidden,
            Folder::Sketches => self.sketches = hidden,
            Folder::Construction => self.construction = hidden,
            Folder::Annotations => self.annotations = hidden,
            Folder::Origins => self.origins = Some(hidden),
            Folder::Joints => self.joints_shown = !hidden,
        }
    }
}

/// The kinds of items View › Show hides in the whole design, every
/// component's (mitcad#1287), or in one occurrence and below it
/// (mitcad#5530): the view leaves them out whatever their own light bulbs
/// say, which stay as they are. Since mitcad#5530 the construction kinds
/// and the sketches are apart; a file keeps `construction` while all four
/// construction kinds are hidden and `sketches` while both sketch kinds
/// are, as designs saved before have them.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "HiddenKindsFile", into = "HiddenKindsFile")]
pub struct HiddenKinds {
    /// The design's origin and the joint origins.
    pub origins: bool,
    /// Construction planes.
    pub planes: bool,
    /// Construction axes and coordinate systems.
    pub axes: bool,
    /// Construction points.
    pub points: bool,
    /// Intersection Curves and the other curve features drawn with the
    /// construction geometry (helices, blend curves, curves through
    /// points, ...).
    pub curves: bool,
    /// Planar sketches.
    pub planar_sketches: bool,
    /// 3D sketches.
    pub sketches_3d: bool,
    /// Surface bodies (of open faces).
    pub surface_bodies: bool,
    /// Mesh bodies.
    pub mesh_bodies: bool,
    /// The frames of joints and as-built joints drawn by their eyes.
    pub joints: bool,
    /// The design's annotations.
    pub annotations: bool,
}

/// [`HiddenKinds`] as a design file has it: the groups `construction` and
/// `sketches` for their whole groups, the kinds of a group apart only
/// while the group is not hidden whole.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct HiddenKindsFile {
    #[serde(default, skip_serializing_if = "is_false")]
    origins: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    construction: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    sketches: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    planes: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    axes: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    points: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    curves: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    planar_sketches: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    sketches_3d: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    surface_bodies: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    mesh_bodies: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    joints: bool,
    #[serde(default, skip_serializing_if = "is_false")]
    annotations: bool,
}

impl From<HiddenKindsFile> for HiddenKinds {
    fn from(file: HiddenKindsFile) -> Self {
        Self {
            origins: file.origins,
            planes: file.planes || file.construction,
            axes: file.axes || file.construction,
            points: file.points || file.construction,
            curves: file.curves || file.construction,
            planar_sketches: file.planar_sketches || file.sketches,
            sketches_3d: file.sketches_3d || file.sketches,
            surface_bodies: file.surface_bodies,
            mesh_bodies: file.mesh_bodies,
            joints: file.joints,
            annotations: file.annotations,
        }
    }
}

impl From<HiddenKinds> for HiddenKindsFile {
    fn from(kinds: HiddenKinds) -> Self {
        let construction = kinds.hides(ShowKind::Construction);
        let sketches = kinds.hides(ShowKind::Sketches);
        Self {
            origins: kinds.origins,
            construction,
            sketches,
            planes: kinds.planes && !construction,
            axes: kinds.axes && !construction,
            points: kinds.points && !construction,
            curves: kinds.curves && !construction,
            planar_sketches: kinds.planar_sketches && !sketches,
            sketches_3d: kinds.sketches_3d && !sketches,
            surface_bodies: kinds.surface_bodies,
            mesh_bodies: kinds.mesh_bodies,
            joints: kinds.joints,
            annotations: kinds.annotations,
        }
    }
}

/// A kind View › Show turns on and off (mitcad#5530), or a group of them:
/// Construction is Planes, Axes, Points and Curves; Sketches is Planar
/// Sketches and 3D Sketches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ShowKind {
    Origins,
    Construction,
    Planes,
    Axes,
    Points,
    Curves,
    Sketches,
    PlanarSketches,
    Sketches3d,
    SurfaceBodies,
    MeshBodies,
    Joints,
    Annotations,
}

impl ShowKind {
    /// Every kind and group, in View › Show's order.
    pub const ALL: [ShowKind; 13] = [
        Self::Origins,
        Self::Construction,
        Self::Planes,
        Self::Axes,
        Self::Points,
        Self::Curves,
        Self::Sketches,
        Self::PlanarSketches,
        Self::Sketches3d,
        Self::SurfaceBodies,
        Self::MeshBodies,
        Self::Joints,
        Self::Annotations,
    ];

    /// Its key in `set_view_show` and the `document` query's `show`.
    pub fn key(self) -> &'static str {
        match self {
            Self::Origins => "origins",
            Self::Construction => "construction",
            Self::Planes => "planes",
            Self::Axes => "axes",
            Self::Points => "points",
            Self::Curves => "curves",
            Self::Sketches => "sketches",
            Self::PlanarSketches => "planar_sketches",
            Self::Sketches3d => "sketches_3d",
            Self::SurfaceBodies => "surface_bodies",
            Self::MeshBodies => "mesh_bodies",
            Self::Joints => "joints",
            Self::Annotations => "annotations",
        }
    }

    /// The kind by its key.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|kind| kind.key() == key)
    }

    /// Its name in undo labels, as View › Show names it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Origins => "Origins",
            Self::Construction => "Construction",
            Self::Planes => "Planes",
            Self::Axes => "Axes",
            Self::Points => "Points",
            Self::Curves => "Curves",
            Self::Sketches => "Sketches",
            Self::PlanarSketches => "Planar Sketches",
            Self::Sketches3d => "3D Sketches",
            Self::SurfaceBodies => "Surface Bodies",
            Self::MeshBodies => "Mesh Bodies",
            Self::Joints => "Joints",
            Self::Annotations => "Annotations",
        }
    }

    /// The kinds it stands for: a group's, or itself.
    pub fn kinds(self) -> &'static [ShowKind] {
        match self {
            Self::Origins => &[Self::Origins],
            Self::Construction => &[Self::Planes, Self::Axes, Self::Points, Self::Curves],
            Self::Planes => &[Self::Planes],
            Self::Axes => &[Self::Axes],
            Self::Points => &[Self::Points],
            Self::Curves => &[Self::Curves],
            Self::Sketches => &[Self::PlanarSketches, Self::Sketches3d],
            Self::PlanarSketches => &[Self::PlanarSketches],
            Self::Sketches3d => &[Self::Sketches3d],
            Self::SurfaceBodies => &[Self::SurfaceBodies],
            Self::MeshBodies => &[Self::MeshBodies],
            Self::Joints => &[Self::Joints],
            Self::Annotations => &[Self::Annotations],
        }
    }
}

/// Changes what is kept of one component's folders; an entry that says
/// nothing any more goes.
pub(super) fn change_folders(
    folders: &mut BTreeMap<ComponentUid, HiddenFolders>,
    component: ComponentUid,
    change: impl FnOnce(&mut HiddenFolders),
) {
    let mut kept = folders.get(&component).copied().unwrap_or_default();
    change(&mut kept);
    if kept.is_default() {
        folders.remove(&component);
    } else {
        folders.insert(component, kept);
    }
}

impl HiddenKinds {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The flag of one kind (not a group).
    fn flag(&mut self, kind: ShowKind) -> Option<&mut bool> {
        Some(match kind {
            ShowKind::Origins => &mut self.origins,
            ShowKind::Planes => &mut self.planes,
            ShowKind::Axes => &mut self.axes,
            ShowKind::Points => &mut self.points,
            ShowKind::Curves => &mut self.curves,
            ShowKind::PlanarSketches => &mut self.planar_sketches,
            ShowKind::Sketches3d => &mut self.sketches_3d,
            ShowKind::SurfaceBodies => &mut self.surface_bodies,
            ShowKind::MeshBodies => &mut self.mesh_bodies,
            ShowKind::Joints => &mut self.joints,
            ShowKind::Annotations => &mut self.annotations,
            ShowKind::Construction | ShowKind::Sketches => return None,
        })
    }

    /// Whether the kind is hidden: a group while every kind of it is.
    pub fn hides(&self, kind: ShowKind) -> bool {
        let mut copy = *self;
        kind.kinds()
            .iter()
            .all(|k| copy.flag(*k).is_some_and(|hidden| *hidden))
    }

    /// Hides or shows the kind, a group's kinds all.
    pub fn set(&mut self, kind: ShowKind, hidden: bool) {
        for k in kind.kinds() {
            if let Some(flag) = self.flag(*k) {
                *flag = hidden;
            }
        }
    }

    /// What either hides.
    pub fn with(self, other: HiddenKinds) -> HiddenKinds {
        let mut out = self;
        for kind in ShowKind::ALL {
            if other.hides(kind) {
                out.set(kind, true);
            }
        }
        out
    }

    /// Whether a body of this kind is left out (mitcad#5530): a surface
    /// body while Surface Bodies is hidden, a mesh body while Mesh Bodies
    /// is. A body whose kind is not known is not.
    pub fn hides_body(&self, kind: Option<BodyKind>) -> bool {
        match kind {
            Some(BodyKind::Sheet) => self.surface_bodies,
            Some(BodyKind::Mesh) => self.mesh_bodies,
            _ => false,
        }
    }

    /// Whether it hides surface or mesh bodies, which the kernel then
    /// tells apart.
    pub fn hides_bodies(&self) -> bool {
        self.surface_bodies || self.mesh_bodies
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

    /// Whether a component's Bodies folder is shown by its eye
    /// (mitcad#1771); every folder: [`DocState::folder_shown`].
    pub fn bodies_shown(&self, component: ComponentUid) -> bool {
        self.folders.get(&component).is_none_or(|f| !f.bodies)
    }

    /// The display as a project's design file has it (mitcad#7679):
    /// everything but Isolate, which stays with the user.
    pub(crate) fn without_isolation(&self) -> Self {
        Self {
            isolated: Vec::new(),
            ..self.clone()
        }
    }

    /// What View › Show hides at an occurrence path (empty for the root's
    /// items; mitcad#5530): the whole design's kinds and those of every
    /// occurrence on the path, the occurrence itself included.
    pub fn hidden_at(&self, path: &[OccurrenceUid]) -> HiddenKinds {
        let mut hidden = self.hidden;
        if path.is_empty() {
            return hidden;
        }
        for (scope, kinds) in &self.scoped {
            if path_uids(scope).is_ok_and(|uids| !uids.is_empty() && path.starts_with(&uids)) {
                hidden = hidden.with(*kinds);
            }
        }
        hidden
    }

    /// Whether View › Show hides surface or mesh bodies anywhere
    /// (mitcad#5530): only then are the bodies' kinds asked for.
    pub fn hides_body_kinds(&self) -> bool {
        self.hidden.hides_bodies() || self.scoped.values().any(HiddenKinds::hides_bodies)
    }
}

impl DocState {
    /// Whether a component's folder is shown by its eye (mitcad#1771):
    /// every folder is until the user hides it, but the Joints folder,
    /// which is hidden until the user shows it (mitcad#4351), and the
    /// origins of a component from a library, which are too (mitcad#7679).
    pub fn folder_shown(&self, component: ComponentUid, folder: Folder) -> bool {
        let kept = self
            .display
            .folders
            .get(&component)
            .copied()
            .unwrap_or_default();
        !match folder {
            Folder::Bodies => kept.bodies,
            Folder::Sketches => kept.sketches,
            Folder::Construction => kept.construction,
            Folder::Annotations => kept.annotations,
            Folder::Origins => self.origins_hidden(&self.display.folders, component),
            Folder::Joints => !kept.joints_shown,
        }
    }

    /// The items the view is isolated to, the display's and the Display
    /// States', as `change` changes them; it tells whether it did
    /// (mitcad#6508: the moves of features and bodies).
    #[doc(hidden)]
    pub fn follow_isolated(&mut self, change: &dyn Fn(&mut Isolated) -> bool) {
        change_isolated(&mut self.display.isolated, change);
        self.follow_saved_isolated(change);
    }

    /// The same of the Display States alone (Reparent Occurrence rewrites
    /// the display's own in its plan).
    pub(super) fn follow_saved_isolated(&mut self, change: &dyn Fn(&mut Isolated) -> bool) {
        for saved in &mut self.display_states {
            change_isolated(&mut saved.isolated, change);
        }
    }

    /// The occurrences View › Show hides kinds in, the display's and the
    /// Display States', with their paths as `lead` changes them; `lead`
    /// tells whether it did (mitcad#6507: Make Unique, Reparent Occurrence).
    pub(super) fn lead_shown_scopes(&mut self, lead: &dyn Fn(&mut OccurrencePath) -> bool) {
        lead_scopes(&mut self.display.scoped, lead);
        for saved in &mut self.display_states {
            lead_scopes(&mut saved.scoped, lead);
        }
    }
}

fn change_isolated(items: &mut Vec<Isolated>, change: &dyn Fn(&mut Isolated) -> bool) {
    let mut changed = false;
    for item in items.iter_mut() {
        changed |= change(item);
    }
    if changed {
        // In the order Isolate keeps them.
        items.sort();
        items.dedup();
    }
}

fn lead_scopes(
    scoped: &mut BTreeMap<String, HiddenKinds>,
    lead: &dyn Fn(&mut OccurrencePath) -> bool,
) {
    let mut changed = false;
    let followed: Vec<(String, HiddenKinds)> = scoped
        .iter()
        .map(|(scope, kinds)| {
            if let Ok(uids) = path_uids(scope) {
                let mut path = OccurrencePath(uids);
                if lead(&mut path) {
                    changed = true;
                    return (path.to_string(), *kinds);
                }
            }
            (scope.clone(), *kinds)
        })
        .collect();
    if !changed {
        return;
    }
    scoped.clear();
    for (scope, kinds) in followed {
        let kept = scoped.entry(scope).or_default();
        *kept = kept.with(kinds);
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
/// light bulbs, its component's Bodies folder, every occurrence on its
/// path and View › Show's body kinds, the `instances` query's `visible`)
/// and the isolation shows it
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
        self.isolation_of(&self.state.display.isolated)
    }

    /// [`Document::isolation`] of the items `isolated`, the document's or
    /// a Display State's (mitcad#5538).
    pub(crate) fn isolation_of(&self, isolated: &[Isolated]) -> Vec<Isolated> {
        if isolated.is_empty() {
            return Vec::new(); // the usual case, asked on every refresh
        }
        let bodies: BTreeSet<BodyUid> = self.bodies().iter().map(|b| b.uid).collect();
        let assembly = self.assembly();
        let placed = |path: &str| {
            path.is_empty()
                || path_uids(path)
                    .is_ok_and(|uids| uids.iter().all(|uid| assembly.occurrence(*uid).is_some()))
        };
        isolated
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

    /// Shows or hides kinds of items (`true` shows; mitcad#5530: a group
    /// such as Construction all its kinds) in the whole design, or with an
    /// occurrence path (`O1/O4`, [`Document::view_show_path`]) in that
    /// occurrence and everything below it, linked components' too: one undo
    /// step (`Hide All Construction`, `Hide Planes in Arm:1`) unless
    /// nothing changes. No light bulb changes. What an occurrence's kinds
    /// hide adds to what the whole design's hide: showing a kind in an
    /// occurrence shows nothing the whole design hides.
    pub fn set_view_show(
        &mut self,
        changes: &[(ShowKind, bool)],
        occurrence: Option<&[OccurrenceUid]>,
    ) -> Result<(), ModelError> {
        if changes.is_empty() {
            return Err(invalid(
                "set_view_show needs origins, construction or sketches",
            ));
        }
        let scope = occurrence.filter(|path| !path.is_empty());
        if let Some(path) = scope {
            for uid in path {
                if self.assembly().occurrence(*uid).is_none() {
                    return Err(invalid(format!("occurrence {uid} does not exist")));
                }
            }
            if changes
                .iter()
                .any(|(kind, _)| *kind == ShowKind::Annotations)
            {
                return Err(invalid(
                    "annotations belong to the whole design: show or hide them without an occurrence",
                ));
            }
        }
        let key = scope.map(|path| {
            path.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("/")
        });
        let before = match &key {
            Some(key) => self
                .state
                .display
                .scoped
                .get(key)
                .copied()
                .unwrap_or_default(),
            None => self.state.display.hidden,
        };
        let mut after = before;
        let mut parts = Vec::new();
        let place = scope.map(|path| self.assembly().path_name(path));
        for (kind, shown) in changes {
            let mut changed = after;
            changed.set(*kind, !shown);
            if changed == after {
                continue;
            }
            after = changed;
            let name = kind.name();
            // Whole labels, each a message of its own (mitcad#1284).
            parts.push(match (&place, shown) {
                (None, true) => format!("Show All {name}"),
                (None, false) => format!("Hide All {name}"),
                (Some(place), true) => format!("Show {name} in {place}"),
                (Some(place), false) => format!("Hide {name} in {place}"),
            });
        }
        if after == before {
            return Ok(());
        }
        let label = parts.join(", ");
        self.apply_with(|state| {
            match key {
                Some(key) if after.is_default() => {
                    state.display.scoped.remove(&key);
                }
                Some(key) => {
                    state.display.scoped.insert(key, after);
                }
                None => state.display.hidden = after,
            }
            Ok((label, (), false))
        })
    }

    /// The occurrence path `set_view_show` scopes to (mitcad#5530), from a
    /// path by uids or names from the root (`O1/O4`, `Arm:1/Pin:2`), or
    /// one occurrence by its uid or name while it is placed in one place
    /// only. Empty for the root.
    pub fn view_show_path(&self, text: &str) -> Result<Vec<OccurrenceUid>, ModelError> {
        let assembly = self.assembly();
        if let Some(path) = assembly.find_path(text) {
            return Ok(path);
        }
        let text = text.trim();
        let Some(found) = assembly
            .occurrences
            .iter()
            .find(|o| o.uid.to_string() == text || assembly.occurrence_name(o.uid) == text)
        else {
            return Err(invalid("there is no such occurrence"));
        };
        // Every path that leads to it: through each occurrence of the
        // component it is placed in.
        let mut paths = vec![vec![found.uid]];
        let mut done = Vec::new();
        while let Some(path) = paths.pop() {
            let parent = assembly
                .occurrence(path[0])
                .map(|o| o.parent)
                .unwrap_or(ComponentUid::ROOT);
            if parent == ComponentUid::ROOT {
                done.push(path);
                continue;
            }
            for above in assembly.occurrences_of(parent) {
                if path.contains(&above.uid) {
                    continue; // a cycle would be a damaged assembly
                }
                let mut longer = vec![above.uid];
                longer.extend_from_slice(&path);
                paths.push(longer);
            }
            if done.len() > 1 {
                break;
            }
        }
        match done.len() {
            1 => Ok(done.remove(0)),
            0 => Err(invalid("the occurrence is not placed in the design")),
            _ => Err(invalid(
                "the occurrence is placed in more than one place: give its path from the root",
            )),
        }
    }

    // The eyes of each component's Bodies, Sketches and Construction
    // folders (mitcad#1771) and of the root's Annotations folder
    // (mitcad#2041): display state as View › Show's, each change an undo
    // step that recomputes nothing.

    /// Shows or hides a component's folder by its eye (`Hide Sketches`,
    /// `Show Bodies`, `Hide Annotations`, `Hide Origins of Elbow`) unless
    /// nothing changes. No item's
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
        if self.state.folder_shown(component, folder) == visible {
            return Ok(());
        }
        // Whole labels, each a message of its own (mitcad#1284).
        let label = match (folder, visible) {
            // Which component's (mitcad#7679): the version's description
            // has the label.
            (Folder::Origins, _) if !component.is_root() => {
                let name = self.assembly().name(component);
                if visible {
                    format!("Show Origins of {name}")
                } else {
                    format!("Hide Origins of {name}")
                }
            }
            _ => folder_label(folder, visible).to_owned(),
        };
        self.apply_with(|state| {
            if folder == Folder::Origins {
                state.show_origins(component, visible);
            } else {
                change_folders(&mut state.display.folders, component, |kept| {
                    kept.set(folder, !visible);
                });
            }
            Ok((label, (), false))
        })
    }

    /// Whether a component's folder is shown by its eye (mitcad#1771). The
    /// origins of a library's component are hidden until the user shows
    /// them, also in a design whose display state is not there.
    pub fn folder_shown(&self, component: ComponentUid, folder: Folder) -> bool {
        self.state.folder_shown(component, folder)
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
    /// on, or its component's Joints folder shown; never while View › Show
    /// hides Joints in the whole design (mitcad#5530). False for a feature
    /// that is no joint or not there.
    pub fn joint_drawn(&self, joint: FeatureUid) -> bool {
        self.state.entry(joint).is_some_and(|entry| {
            has_joint_eye(&entry.def)
                && !self.state.display.hidden.joints
                && (self.state.display.shown_joints.contains(&joint)
                    || self.state.folder_shown(entry.component, Folder::Joints))
        })
    }
}

/// The undo label of a folder shown or hidden by its eye.
fn folder_label(folder: Folder, visible: bool) -> &'static str {
    match (folder, visible) {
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
    }
}

/// Whether a feature's row has the eye that draws its frames in the view
/// (mitcad#4351): a joint or an as-built joint. A constraint set, a rigid
/// group and a motion link have no frame of their own to draw; a joint
/// origin has its light bulb.
pub(crate) fn has_joint_eye(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::Joint(_) | FeatureDef::AsBuiltJoint(_))
}
