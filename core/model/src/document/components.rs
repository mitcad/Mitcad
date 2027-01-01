// SPDX-License-Identifier: MIT
//! Commands and views of components and occurrences (F6; the structure is
//! in `assembly.rs`): new components, Component from Bodies, activation,
//! grounding, visibility, names, placements, copies of occurrences (a new
//! occurrence of the same component, or Paste New: a new component), and
//! external components linked from or copied out of other design files.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::str::FromStr;

use super::bodies::faces_named;
use super::component_options::file_stem;
use super::copy::{CopySource, DrawnOn};
use super::delete_plan::Protection;
use super::design_digest::design_digest;
use super::link_updates::LinksUpdated;
use super::linked_component_names::DesignName;
use super::linked_looks::SourceLook;
use super::mount_size::SizeChoice;
use super::timeline_entries::TimelineEntryKind;
use super::{Added, BodyAttributes, ComponentCopy, DocState, Document, ModelError, invalid};
use crate::assembly::{ExternalLink, Occurrence, is_rigid, rigid_placement};
use crate::exchange::ImportBody;
use crate::features::cut_walls::{FaceFinder, OwnNames};
use crate::features::{
    BaseBody, BaseDef, CapturePositionDef, ComponentFromBodiesDef, FeatureDef, Position, ValueInput,
};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::properties::PropertyOwner;
use crate::recompute::CopySources;
use crate::topo::{FaceName, RoleKey};
use crate::transform::Transform;

/// Attributes paired with a snapshot body. Face indices are in the
/// snapshot's B-rep order, across all bodies of its future base feature.
struct SnapshotAttributes {
    /// The body it stands for.
    source: BodyUid,
    body: BodyAttributes,
    faces: BTreeMap<u32, String>,
    /// The print bed face's index (mitcad#731).
    bed: Option<u32>,
    /// The faces' filament materials by face index (mitcad#5758).
    materials: BTreeMap<u32, String>,
    /// The expressions faces' appearances follow, by face index
    /// (mitcad#6473).
    exprs: BTreeMap<u32, String>,
    /// The print appearance, and the number of the body's first face
    /// (mitcad#6169).
    print: Option<(u32, super::PlacedPrintAppearance)>,
}

pub(super) struct ComponentSnapshot {
    bodies: Vec<BaseBody>,
    attributes: Vec<SnapshotAttributes>,
}

/// A body as placed in the design (see
/// [`crate::assembly::Assembly::instances`]).
#[derive(Debug, Clone, PartialEq)]
pub struct InstanceView {
    /// The occurrences from the root down to the body's component; empty
    /// for the root's own bodies.
    pub path: Vec<OccurrenceUid>,
    /// Occurrence names joined by `/`; empty for the root's bodies.
    pub path_name: String,
    pub component: ComponentUid,
    pub body: BodyUid,
    pub name: String,
    /// From the component's coordinates to the design's.
    pub transform: Transform,
    /// The body and every occurrence on the path are shown.
    pub visible: bool,
    /// The body or an occurrence on the path is transparent (mitcad#1093).
    pub transparent: bool,
}

/// Options of [`Document::insert_component`].
#[derive(Debug, Clone, PartialEq)]
pub struct InsertOptions {
    /// Linked: the component shows the file's bodies, read only, and is
    /// read again when the file has changed ([`Document::update_links`]).
    /// Not linked: a copy of the file's design with its history, which the
    /// document owns.
    pub link: bool,
    /// Its placement in the active component.
    pub transform: Transform,
    /// The component's name; the file's name when None.
    pub name: Option<String>,
    /// The directory a relative path is relative to (the project's).
    pub base: Option<PathBuf>,
    /// Placed by one of its mount frames on a face, a hole or a grid, with
    /// the joint the frame asks for (mitcad#525); `transform` is then not
    /// used. None: dropped in at `transform`.
    pub mount: Option<super::mounts::MountInput>,
    /// Linked with options (mitcad#801): values of the design's or the
    /// library component's user parameters, expressions of this design's
    /// parameters; the component is then made by a derived part that
    /// follows them. None: its bodies as they are (or as its row makes
    /// them).
    pub parameters: Option<BTreeMap<String, crate::features::ValueInput>>,
    /// Linked in a configuration row of the design (mitcad#2695), with
    /// `parameters` or alone (as with `parameters: {}`); None: the
    /// design's default row.
    pub config: Option<String>,
    /// Linked parts of the design only (mitcad#2130): the occurrences and
    /// root bodies chosen. None: the whole design. With `config` or
    /// `parameters` (mitcad#3958) the design is configured first and the
    /// chosen parts taken from it.
    pub parts: Option<super::link_parts::LinkPartsInput>,
    /// The new component's origin and joint origins shown (mitcad#3997,
    /// the display's `origins` folder of the component). None: hidden for
    /// a library component, shown for a design file's, as before.
    pub show_origins: Option<bool>,
    /// The `parameters` are a component's own values, which were checked
    /// when they were given (an occurrence moved to other options): they
    /// are taken as they are. False: values that no row of the design's
    /// table has together are refused (mitcad#6281).
    pub own_values: bool,
    /// A library component's threads built modeled (mitcad#6716, Modeled
    /// Threads): linked, its own choice, which can be changed; a copy's
    /// thread features set so. False: thread data only.
    pub modeled_threads: bool,
}

impl Default for InsertOptions {
    fn default() -> Self {
        Self {
            link: true,
            transform: Transform::IDENTITY,
            name: None,
            base: None,
            mount: None,
            parameters: None,
            config: None,
            parts: None,
            show_origins: None,
            own_values: false,
            modeled_threads: false,
        }
    }
}

impl DocState {
    /// Refuses changes to a component that does not exist or is linked
    /// from another file.
    pub fn editable(&self, component: ComponentUid) -> Result<(), ModelError> {
        let a = &self.assembly;
        if !a.exists(component) {
            return Err(invalid(format!("component {component} does not exist")));
        }
        // The rule itself is `protection`'s, which the plan of a Delete
        // asks too (mitcad#7409).
        let name = a.name(component);
        match self.protection(component) {
            None => Ok(()),
            Some(Protection::InPlace) => Err(invalid(format!(
                "{name} is the assembly around the design edited in place; it is shown for picks \
                 and measures only and changes only in its own design"
            ))),
            Some(Protection::Linked { link }) => Err(invalid(format!(
                "{name} is linked from {link}; it changes only with that file"
            ))),
            Some(Protection::PartOf { owner, link }) => Err(invalid(format!(
                "{name} is part of {}, which is linked from {link}; it changes only with that file",
                a.name(owner)
            ))),
        }
    }

    fn require_component(&self, uid: ComponentUid) -> Result<(), ModelError> {
        if self.assembly.exists(uid) {
            Ok(())
        } else {
            Err(invalid(format!("component {uid} does not exist")))
        }
    }

    #[doc(hidden)]
    pub fn require_occurrence(&self, uid: OccurrenceUid) -> Result<Occurrence, ModelError> {
        self.assembly
            .occurrence(uid)
            .cloned()
            .ok_or_else(|| invalid(format!("occurrence {uid} does not exist")))
    }

    /// The other members of the rigid groups before the marker that hold
    /// an occurrence where they were made (mitcad#2946): not suppressed,
    /// with their members' placements recorded; through groups that share
    /// members too. Each once.
    pub(crate) fn held_group_mates(&self, uid: OccurrenceUid) -> Vec<OccurrenceUid> {
        // Groups of occurrences placed in their component; not those of the
        // parts of a Flexible placement (mitcad#4009).
        let groups: Vec<Vec<OccurrenceUid>> = self.features[..self.marker]
            .iter()
            .filter(|f| !f.suppressed)
            .filter_map(|f| match &f.def {
                FeatureDef::RigidGroup(g) if g.relative.is_some() => g.joined_in_component(),
                _ => None,
            })
            .collect();
        let mut held = vec![uid];
        let mut grown = true;
        while grown {
            grown = false;
            for members in &groups {
                if members.iter().any(|o| held.contains(o)) {
                    for o in members {
                        if !held.contains(o) {
                            held.push(*o);
                            grown = true;
                        }
                    }
                }
            }
        }
        held.split_off(1)
    }

    /// The timeline features before the marker that place an occurrence.
    #[doc(hidden)]
    pub fn positioning_features(&self, uid: OccurrenceUid) -> Vec<String> {
        self.positioned_by(uid, None)
    }

    /// [`DocState::positioning_features`] but the feature `except`
    /// (mitcad#6688: the Move being kept as a placement).
    pub(super) fn positioned_by(
        &self,
        uid: OccurrenceUid,
        except: Option<FeatureUid>,
    ) -> Vec<String> {
        self.features[..self.marker]
            .iter()
            .filter(|f| !f.suppressed && Some(f.uid) != except)
            .filter(|f| match &f.def {
                FeatureDef::MoveOccurrence(m) => m.occurrences.contains(&uid),
                FeatureDef::CapturePosition(c) => c.positions.iter().any(|p| p.occurrence == uid),
                // Patterns and mirrors of components too (mitcad#3111).
                def if matches!(def, FeatureDef::PatternAtPoints(_))
                    || crate::features::component_pattern::places_components(def) =>
                {
                    self.assembly
                        .occurrence(uid)
                        .and_then(|o| o.pattern.as_ref())
                        .is_some_and(|p| p.feature == f.uid)
                }
                _ => false,
            })
            .map(|f| f.name.clone())
            .collect()
    }

    /// What placing the occurrence `uid` at `transform` in its parent
    /// writes ([`Document::set_occurrence_transform`] without a capture):
    /// its placement and those of the other members of the rigid groups
    /// that hold it where they were made (mitcad#2946), moved by the same
    /// motion; with its name. Refused for an occurrence that is grounded,
    /// is part of a linked design, is placed by a timeline feature before
    /// the marker or is held with a grounded one.
    pub(crate) fn occurrence_move(
        &self,
        uid: OccurrenceUid,
        transform: Transform,
    ) -> Result<(String, Vec<(OccurrenceUid, Transform)>), ModelError> {
        check_transform(&transform)?;
        let occurrence = self.require_occurrence(uid)?;
        // Not a part of a linked design (mitcad#2209).
        self.editable(occurrence.parent)?;
        let name = self.assembly.occurrence_name(uid);
        if occurrence.grounded {
            return Err(invalid(format!("{name} is grounded")));
        }
        let by = self.positioning_features(uid);
        if !by.is_empty() {
            return Err(invalid(format!(
                "{name} is placed by {} in the timeline; capture the position instead, or edit \
                 that feature",
                by.join(", ")
            )));
        }
        let motion = transform.after(&crate::assembly::inverse(&occurrence.transform));
        let mut placements = vec![(uid, transform)];
        for mate in self.held_group_mates(uid) {
            // A patterned one is where its pattern puts it.
            let Some(o) = self
                .assembly
                .occurrence(mate)
                .filter(|o| o.pattern.is_none())
            else {
                continue;
            };
            if o.grounded {
                return Err(invalid(format!(
                    "{name} is in a rigid group with {}, which is grounded",
                    self.assembly.occurrence_name(mate)
                )));
            }
            placements.push((mate, motion.after(&o.transform)));
        }
        Ok((name, placements))
    }

    /// `placements` as a step of their own would store them (mitcad#1664,
    /// `Assembly::straighten_placements`): one a little off made a rotation
    /// and a translation; refused when one is far off.
    fn straight_placements(
        &self,
        placements: Vec<(OccurrenceUid, Transform)>,
    ) -> Result<Vec<(OccurrenceUid, Transform)>, ModelError> {
        placements
            .into_iter()
            .map(|(uid, transform)| {
                rigid_placement(&transform)
                    .map(|straight| (uid, straight))
                    .ok_or_else(|| {
                        invalid(format!(
                            "{} would be placed by a transform that is not a rotation and a \
                             translation",
                            self.assembly.occurrence_name(uid)
                        ))
                    })
            })
            .collect()
    }

    /// Writes occurrences' placements in their parents ([`DocState::occurrence_move`]).
    fn set_placements(&mut self, placements: &[(OccurrenceUid, Transform)]) {
        for (uid, transform) in placements {
            if let Some(o) = self.assembly.occurrence_mut(*uid) {
                o.transform = *transform;
            }
        }
    }

    /// A component name not in use: `name`, else `name (1)`, `name (2)`, ...
    pub fn free_component_name(&self, name: &str) -> String {
        let taken = |n: &str| {
            n == self.assembly.root_name || self.assembly.components.iter().any(|c| c.name == n)
        };
        std::iter::once(name.to_owned())
            .chain((1..).map(|k| format!("{name} ({k})")))
            .find(|n| !taken(n))
            .expect("a free name exists")
    }

    /// The free name a feature gives the component its new-component
    /// operation makes (mitcad#577), or None for `Component<n>`.
    pub(crate) fn made_component_name(&self, def: &crate::features::FeatureDef) -> Option<String> {
        def.info()
            .component_name(&|id| self.parameters.value(id).unwrap_or(f64::NAN))
            .map(|name| self.free_component_name(&name))
    }

    pub fn check_component_name(&self, name: &str, uid: ComponentUid) -> Result<(), ModelError> {
        if name.trim().is_empty() {
            return Err(invalid("the component name is empty"));
        }
        let a = &self.assembly;
        let taken = (!uid.is_root() && a.root_name == name)
            || a.components.iter().any(|c| c.name == name && c.uid != uid);
        if taken {
            return Err(invalid(format!("a component is already named {name}")));
        }
        Ok(())
    }

    /// Deletes components with their features, the features that made
    /// them (a component made from bodies gives them back to its parent)
    /// and what depends on those, and the components only they contained.
    /// Returns the deleted features in timeline order.
    pub fn delete_components(&mut self, components: BTreeSet<ComponentUid>) -> Vec<FeatureUid> {
        let masses = self.masses_given();
        let mut gone = components;
        let mut makers = BTreeSet::new();
        // The features outside that name the bodies of an area taken out of
        // the feature that makes a component of each (mitcad#7513).
        let mut users = BTreeSet::new();
        loop {
            for c in &gone {
                // One of several: the others stay, with their feature.
                if let Some((maker, area)) = self.assembly.made_with_others(*c)
                    && self.take_area_out(maker, area)
                {
                    users.extend(self.users_of_area(maker, area));
                }
                if let Some(f) = self.assembly.component(*c).and_then(|d| d.created_by) {
                    makers.insert(f);
                }
                self.assembly.remove(*c);
            }
            // Components no longer placed anywhere go too.
            let orphans: BTreeSet<ComponentUid> = self
                .assembly
                .components
                .iter()
                .filter(|c| self.assembly.occurrences_of(c.uid).next().is_none())
                .map(|c| c.uid)
                .collect();
            if orphans.is_empty() {
                break;
            }
            gone = orphans;
        }
        // Their drawings go with them (mitcad#707).
        self.drop_orphan_drawings();
        let mut removed: BTreeSet<FeatureUid> = self
            .features
            .iter()
            .filter(|f| !self.assembly.exists(f.component))
            .map(|f| f.uid)
            .collect();
        removed.extend(makers);
        removed.extend(users);
        removed.extend(self.dependents(&removed));
        let order = self.remove_features(&removed);
        self.keep_masses_given(masses);
        // Cut scopes no longer leave them alone (mitcad#1236).
        self.drop_gone_exclusions();
        order
    }

    /// Puts the occurrences that are still there and not grounded where
    /// `held` keeps them ([`Document::held_placements`], mitcad#1811): the
    /// joints that placed them went. Returns those it put.
    pub fn hold_placements(
        &mut self,
        occurrences: impl IntoIterator<Item = OccurrenceUid>,
        held: &BTreeMap<OccurrenceUid, Transform>,
    ) -> Vec<OccurrenceUid> {
        let mut put = Vec::new();
        for uid in occurrences {
            let Some(at) = held.get(&uid) else {
                continue;
            };
            if let Some(o) = self.assembly.occurrence_mut(uid)
                && !o.grounded
                && !put.contains(&uid)
            {
                o.transform = *at;
                put.push(uid);
            }
        }
        put
    }

    /// The bodies of `snapshot` as a base feature of `made`, with what they
    /// had: their properties, materials, appearances and print settings.
    /// `of`: the component copied, for the feature's source label. Returns
    /// each body with its copy; nothing is added for no bodies.
    pub(super) fn add_snapshot(
        &mut self,
        snapshot: ComponentSnapshot,
        of: &str,
        made: ComponentUid,
    ) -> Result<Vec<(BodyUid, BodyUid)>, ModelError> {
        let mut copies = Vec::new();
        if snapshot.bodies.is_empty() {
            return Ok(copies);
        }
        let base = BaseDef {
            source: Some(format!("copy of {of}")),
            ..BaseDef::new(snapshot.bodies)
        };
        let added = self.add_feature_in(&FeatureDef::Base(base), None, made)?;
        let named = |index: u32| FaceName::new(added.uid, "import", Some(RoleKey::Index(index)));
        for (i, attributes) in snapshot.attributes.into_iter().enumerate() {
            let index = u32::try_from(i).map_err(|_| invalid("too many snapshot bodies"))?;
            let copy = BodyUid::new(added.uid, index);
            self.repeat_properties(
                PropertyOwner::Body(attributes.source),
                PropertyOwner::Body(copy),
            );
            copies.push((attributes.source, copy));
            let mut body = attributes.body;
            body.face_appearances = attributes
                .faces
                .into_iter()
                .map(|(index, appearance)| (named(index).to_string(), appearance))
                .collect();
            // The faces' filament materials (mitcad#5758).
            body.face_materials = attributes
                .materials
                .into_iter()
                .map(|(index, material)| (named(index).to_string(), material))
                .collect();
            // The expressions the faces follow (mitcad#6473).
            body.face_appearance_exprs = attributes
                .exprs
                .into_iter()
                .map(|(index, expression)| (named(index).to_string(), expression))
                .collect();
            // The print bed face by its new name (mitcad#731).
            body.print_bed_face = attributes.bed.map(|index| named(index).to_string());
            // The print appearance (mitcad#6169).
            body.print_appearance = attributes.print.map(|(first, print)| {
                print.named(|face| {
                    Some(super::linked_looks::linked_face(
                        added.uid,
                        first.checked_add(face)?,
                    ))
                })
            });
            if !body.is_default() {
                self.body_attributes.insert(copy, body);
            }
        }
        Ok(copies)
    }
}

/// A joint's paths from its own component, side a's first: it moves the
/// first occurrence of each (mitcad#1811) or a free part of a flexible
/// occurrence that they reach (mitcad#2017). None for other features.
pub(crate) fn joint_paths(def: &FeatureDef) -> Vec<&[OccurrenceUid]> {
    match def {
        FeatureDef::Joint(j) => vec![j.a.occurrence.0.as_slice(), j.b.occurrence.0.as_slice()],
        FeatureDef::PocketInsert(pocket) => pocket
            .joint_paths()
            .map_or_else(|_| Vec::new(), |(part, target)| vec![part, target]),
        FeatureDef::AsBuiltJoint(j) => vec![j.a.0.as_slice(), j.b.0.as_slice()],
        _ => Vec::new(),
    }
}

impl<K: Kernel> Document<K> {
    pub fn assembly(&self) -> &crate::assembly::Assembly {
        &self.state.assembly
    }

    /// Where new features, components and occurrences go.
    pub fn active_component(&self) -> ComponentUid {
        self.state.assembly.active
    }

    /// An occurrence's placement in its parent as the design shows it: at
    /// the timeline marker, or, while a sketch edit holds the placements
    /// from before it rolled the timeline back, there (mitcad#6125,
    /// [`Document::set_marker_holding_placements`]). None for an occurrence
    /// the timeline has not made at the marker.
    pub fn placement(&self, uid: OccurrenceUid) -> Option<Transform> {
        let evaluated = self.evaluated_placement(uid)?;
        Some(self.held_placement(uid).unwrap_or(evaluated))
    }

    /// An occurrence's placement in its parent at the timeline marker, as
    /// the features there read it, whatever a sketch edit holds
    /// ([`Document::placement`]).
    pub(crate) fn evaluated_placement(&self, uid: OccurrenceUid) -> Option<Transform> {
        self.result.placements.get(&uid).copied().or_else(|| {
            self.state
                .assembly
                .occurrence(uid)
                .filter(|o| o.pattern.is_none())
                .map(|o| o.transform)
        })
    }

    /// The transform of a path's last component into the design's
    /// coordinates; an occurrence inside a flexible one where it is for
    /// that one (mitcad#1793).
    pub fn path_transform(&self, path: &[OccurrenceUid]) -> Transform {
        let mut t = Transform::IDENTITY;
        for (k, o) in path.iter().enumerate() {
            t = t.after(&self.occurrence_step(&path[..k], *o));
        }
        t
    }

    /// The transform of the last component of `path` into the coordinates
    /// of the component that the occurrences `above` place, seen through
    /// them: inside a flexible occurrence among `above` where its joints
    /// have it for that one (mitcad#7891).
    pub fn path_transform_in(&self, above: &[OccurrenceUid], path: &[OccurrenceUid]) -> Transform {
        let whole: Vec<OccurrenceUid> = above.iter().chain(path).copied().collect();
        let mut t = Transform::IDENTITY;
        for (k, o) in path.iter().enumerate() {
            t = t.after(&self.occurrence_step(&whole[..above.len() + k], *o));
        }
        t
    }

    /// The placement of occurrence `o` in its parent component where the
    /// occurrences `above` place that parent: as a flexed joint moves it
    /// there, else its own (each step of [`Document::path_transform`];
    /// the STEP export's instances, mitcad#1915).
    pub(crate) fn occurrence_step(&self, above: &[OccurrenceUid], o: OccurrenceUid) -> Transform {
        crate::joints::flexed_step(self.shown_flexed(), above, o)
            .or_else(|| self.placement(o))
            .unwrap_or(Transform::IDENTITY)
    }

    /// The bodies at the marker of a component, by the result's index of
    /// the bodies by component (mitcad#3721).
    pub fn component_bodies(&self, component: ComponentUid) -> Vec<BodyUid> {
        self.result.bodies_of(component)
    }

    /// Every body as placed in the design: the root's bodies, then those
    /// of each occurrence, depth first.
    pub fn instances(&self) -> Vec<InstanceView> {
        self.instances_with(
            &self.state.assembly,
            &self.state.body_attributes,
            &self.state.display,
        )
    }

    /// [`Document::instances`] with the occurrences' and the bodies' light
    /// bulbs and the display given, not the document's: those a Display
    /// State puts (mitcad#5538, [`Document::display_state_instances`]),
    /// the document unchanged.
    pub(crate) fn instances_with(
        &self,
        assembly: &crate::assembly::Assembly,
        body_attributes: &BTreeMap<BodyUid, BodyAttributes>,
        display: &super::DisplayState,
    ) -> Vec<InstanceView> {
        let a = assembly
            .at_placements(&self.result.placements)
            // Not those a Remove Component step ended (mitcad#8216),
            // whatever is shown or hidden.
            .without(self.state.ended_placements());
        let placement = |o: OccurrenceUid| self.placement(o).unwrap_or(Transform::IDENTITY);
        // A machined occurrence shows its pieces in place of the bodies
        // they stand for (mitcad#2131).
        let machined = &self.result.machined;
        let bodies = |path: &[OccurrenceUid], c: ComponentUid| {
            machined.shown(path, self.component_bodies(c))
        };
        // The bodies' names at once: a name per instance would be
        // quadratic in the bodies (mitcad#413: an imported building).
        let names = super::display_names(&self.state, &self.result);
        // View › Show's Surface Bodies and Mesh Bodies (mitcad#5530): the
        // kernel tells a body's kind only while one of them is hidden.
        let by_kind = display.hides_body_kinds();
        a.instances_at(&placement, self.shown_flexed(), &bodies)
            .into_iter()
            .map(|i| {
                // A piece goes by the body it stands for: its name, look
                // and visibility (mitcad#2131).
                let source = machined.replaced_by(i.body).unwrap_or(i.body);
                let attributes = body_attributes.get(&source);
                let kind_shown = !by_kind || {
                    let hidden = display.hidden_at(&i.path);
                    !hidden.hides_bodies()
                        || !hidden.hides_body(
                            self.body_shape(i.body)
                                .or_else(|| self.body_shape(source))
                                .and_then(|shape| self.kernel.body_kind(shape).ok()),
                        )
                };
                InstanceView {
                    path_name: a.path_name(&i.path),
                    name: names
                        .get(&source)
                        .or_else(|| names.get(&i.body))
                        .cloned()
                        .unwrap_or_else(|| i.body.to_string()),
                    // A component's Bodies folder hidden by its eye hides
                    // them all, their own light bulbs as they are
                    // (mitcad#1771).
                    visible: i.visible
                        && attributes.is_none_or(|b| b.visible)
                        && display.bodies_shown(i.component)
                        && kind_shown,
                    // A component's transparency applies to its contents,
                    // its sub-components included (mitcad#1093).
                    transparent: attributes.is_some_and(|b| b.transparent)
                        || i.path
                            .iter()
                            .any(|o| a.occurrence(*o).is_some_and(|o| o.transparent)),
                    path: i.path,
                    component: i.component,
                    body: i.body,
                    transform: i.transform,
                }
            })
            .collect()
    }

    /// Makes an empty component placed in the active component, and
    /// activates it when asked (New Component). While policy checks are on,
    /// an active component whose policy takes no components has it placed
    /// in the nearest owner above that does (mitcad#292,
    /// `Document::component_parent_beside`).
    pub fn create_component(
        &mut self,
        name: Option<&str>,
        transform: Transform,
        activate: bool,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        self.create_component_with(name, transform, activate, crate::policy::Policy::GENERAL)
    }

    /// [`Document::create_component`] with the new component's policy
    /// (mitcad#220).
    pub fn create_component_with(
        &mut self,
        name: Option<&str>,
        transform: Transform,
        activate: bool,
        policy: crate::policy::Policy,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        check_transform(&transform)?;
        let active = self.state.assembly.active;
        self.state.editable(active)?;
        // An active component that takes no components: beside it, where
        // it shows (mitcad#292).
        let (parent, transform) = match self.component_parent_beside(active) {
            Some((parent, placement)) => (parent, placement.after(&transform)),
            None => (active, transform),
        };
        // An empty component changes nothing evaluation reads, unless a
        // feature read the assembly's structure (an Envelope of a
        // component, an extrusion's cut scope): then it is evaluated again
        // (mitcad#3631, as `Document::add_occurrence`). The cached results
        // stay the design's otherwise, and undo and redo keep them too.
        let recompute = self.reads_assembly();
        self.apply_with(|state| {
            let name = match name {
                Some(name) => {
                    state.check_component_name(name, ComponentUid(u32::MAX))?;
                    Some(name)
                }
                None => None,
            };
            let made = state.assembly.create(name, None);
            state.assembly.set_policy(made, policy);
            let occurrence = state.assembly.place(made, parent, transform);
            // No feature says when it was made (mitcad#6671).
            state.record_timeline_entry(state.marker, TimelineEntryKind::NewComponent, occurrence);
            if activate {
                state.assembly.active = made;
            }
            let label = format!("New Component {}", state.assembly.name(made));
            Ok((label, (made, occurrence), recompute))
        })
    }

    /// Makes a component placed in `parent` (an importer's structure): the
    /// name is made unique (`name (1)`), the active component stays.
    pub fn add_component(
        &mut self,
        name: Option<&str>,
        parent: ComponentUid,
        transform: Transform,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        check_transform(&transform)?;
        self.state.editable(parent)?;
        self.apply_with(|state| {
            let name = name
                .filter(|n| !n.trim().is_empty())
                .map(|n| state.free_component_name(n));
            let made = state.assembly.create(name.as_deref(), None);
            let occurrence = state.assembly.place(made, parent, transform);
            let label = format!("New Component {}", state.assembly.name(made));
            Ok((label, (made, occurrence), false))
        })
    }

    /// Marks a component as the empty one an importer made for a
    /// referenced file it did not find (mitcad#2658), by the file's path as
    /// the importing file saved it, or clears the mark (None): Locate
    /// Missing File fills such a component later. An undo step of its own
    /// (an importer merges it into its import's step); the root is never
    /// one.
    pub fn set_component_missing_file(
        &mut self,
        uid: ComponentUid,
        saved: Option<&str>,
    ) -> Result<(), ModelError> {
        self.state.require_component(uid)?;
        if uid.is_root() {
            return Err(invalid("the root component stands for no missing file"));
        }
        self.state.editable(uid)?;
        let saved = saved.map(str::to_owned);
        if self
            .state
            .assembly
            .component(uid)
            .is_some_and(|c| c.missing_file == saved)
        {
            return Ok(());
        }
        self.apply_with(|state| {
            let name = state.assembly.name(uid).to_owned();
            if let Some(c) = state.assembly.component_mut(uid) {
                c.missing_file = saved;
            }
            Ok((format!("Missing File of {name}"), (), false))
        })
    }

    /// Places a component again, in `parent`, which must not be in it.
    pub fn add_occurrence(
        &mut self,
        component: ComponentUid,
        parent: ComponentUid,
        transform: Transform,
    ) -> Result<OccurrenceUid, ModelError> {
        check_transform(&transform)?;
        self.state.editable(parent)?;
        let a = &self.state.assembly;
        if component.is_root() || !a.exists(component) {
            return Err(invalid(format!("{component} cannot be placed")));
        }
        if a.contains(component, parent) {
            return Err(invalid(format!(
                "{} cannot be placed in {}, which is in it",
                a.name(component),
                a.name(parent)
            )));
        }
        // A feature that reads the assembly's structure (an Envelope of a
        // component's occurrences, mitcad#1321) follows the new placement
        // at once; otherwise nothing evaluation reads changed.
        let recompute = self.reads_assembly();
        self.apply_with(|state| {
            let occurrence = state.assembly.place(component, parent, transform);
            let label = format!("Place {}", state.assembly.occurrence_name(occurrence));
            Ok((label, occurrence, recompute))
        })
    }

    /// Whether a feature's last evaluation read the assembly's structure
    /// (`Read::Structure`: an Envelope, a body transfer; `Read::Assembly`: an
    /// extrusion's cut scope), which a placed occurrence changes.
    pub(crate) fn reads_assembly(&self) -> bool {
        self.result.results.iter().any(|r| {
            r.output.as_ref().is_some_and(|o| {
                o.reads.iter().any(|read| {
                    use crate::recompute::Read;
                    matches!(read, Read::Assembly(_) | Read::Structure(_))
                })
            })
        })
    }

    /// Gives an occurrence a component of its own: a new empty component
    /// (named `name`, made unique) that the occurrence places from now on,
    /// so that it can be arranged differently from the other occurrences
    /// of the component it placed (an importer's: the occurrences of one
    /// other document whose insides are not the same, mitcad#196). The
    /// occurrence keeps its uid and placement and becomes the new
    /// component's first (`Name:1`). Nothing is copied into the new
    /// component ([`Document::fill_component_copy`] does that). An
    /// occurrence that a pattern owns shares its source's component.
    pub fn give_occurrence_own_component(
        &mut self,
        occurrence: OccurrenceUid,
        name: Option<&str>,
    ) -> Result<ComponentUid, ModelError> {
        let placed = self.state.require_occurrence(occurrence)?;
        self.state.editable(placed.parent)?;
        if placed.pattern.is_some() {
            return Err(invalid(format!(
                "{} is owned by a pattern",
                self.state.assembly.occurrence_name(occurrence)
            )));
        }
        self.apply(|state| {
            let name = name
                .filter(|n| !n.trim().is_empty())
                .map(|n| state.free_component_name(n));
            let made = state.assembly.create(name.as_deref(), None);
            let label = format!(
                "Own component {} for {}",
                state.assembly.name(made),
                state.assembly.occurrence_name(occurrence)
            );
            let o = state
                .assembly
                .occurrence_mut(occurrence)
                .expect("the occurrence exists");
            o.component = made;
            o.number = 1;
            Ok((label, made))
        })
    }

    /// Makes an occurrence place another component than it placed (an
    /// importer's: the occurrences of one other document that share the
    /// arrangement inside, mitcad#196, join the component made for it by
    /// [`Document::give_occurrence_own_component`]). The occurrence keeps
    /// its uid and placement and takes the next number of the component.
    pub fn place_other_component(
        &mut self,
        occurrence: OccurrenceUid,
        component: ComponentUid,
    ) -> Result<(), ModelError> {
        let placed = self.state.require_occurrence(occurrence)?;
        self.state.editable(placed.parent)?;
        let a = &self.state.assembly;
        if component.is_root() || !a.exists(component) {
            return Err(invalid(format!("{component} cannot be placed")));
        }
        if a.contains(component, placed.parent) {
            return Err(invalid(format!(
                "{} cannot be placed in {}, which is in it",
                a.name(component),
                a.name(placed.parent)
            )));
        }
        if placed.pattern.is_some() {
            return Err(invalid(format!(
                "{} is owned by a pattern",
                a.occurrence_name(occurrence)
            )));
        }
        self.apply(|state| {
            let number = state
                .assembly
                .occurrences_of(component)
                .map(|o| o.number)
                .max()
                .unwrap_or(0)
                + 1;
            let label = format!(
                "Place {} instead of {}",
                state.assembly.name(component),
                state.assembly.occurrence_name(occurrence)
            );
            let o = state
                .assembly
                .occurrence_mut(occurrence)
                .expect("the occurrence exists");
            o.component = component;
            o.number = number;
            Ok((label, ()))
        })
    }

    /// Make Unique: gives an occurrence a copy of its component, with the
    /// features and the components placed in it (those are copied too),
    /// which the occurrence places from now on, so that it can be changed
    /// without changing the other occurrences of the component (an
    /// importer's: occurrences of a component inside a copy of another
    /// document that the design arranges differently, mitcad#196). The
    /// occurrence keeps its uid and placement. Joints, links to geometry,
    /// patterns and mirrors of outer components that lead through it name
    /// the copy's occurrences and geometry after it from then on
    /// (mitcad#2705, mitcad#6485), and so do the looks of faces that came
    /// from it. What the original component's own features see through it
    /// they see through another of its placements (mitcad#6502).
    /// Returns the new component and what was copied, each occurrence and
    /// feature of the original with its copy.
    pub fn make_unique(
        &mut self,
        uid: OccurrenceUid,
    ) -> Result<(ComponentUid, ComponentCopy), ModelError> {
        self.make_unique_with(uid, &BTreeSet::new(), CopySources::new())
    }

    /// [`Document::make_unique`] that leaves the components of `shared`
    /// (placed below the occurrence's component) uncopied: the copy places
    /// them as they are (mitcad#4905, [`Document::make_unique_sharing`]).
    /// The copy takes the results of `results` that stand for its own
    /// (mitcad#5920, `recompute/copied.rs`); without any it evaluates its
    /// features.
    pub(super) fn make_unique_with(
        &mut self,
        uid: OccurrenceUid,
        shared: &BTreeSet<ComponentUid>,
        results: CopySources<K::Shape>,
    ) -> Result<(ComponentUid, ComponentCopy), ModelError> {
        let source = self.state.require_occurrence(uid)?;
        self.state.editable(source.parent)?;
        if source.pattern.is_some() {
            return Err(invalid(format!(
                "{} is owned by a pattern",
                self.state.assembly.occurrence_name(uid)
            )));
        }
        let def = self
            .state
            .assembly
            .component(source.component)
            .cloned()
            .ok_or_else(|| invalid("the component does not exist"))?;
        let made_from_bodies = def
            .created_by
            .and_then(|f| self.state.entry(f))
            .is_some_and(|f| matches!(f.def, FeatureDef::ComponentFromBodies(_)));
        if def.link.is_some() || made_from_bodies || self.state.transfers_into(source.component) {
            return Err(invalid(format!(
                "{} has bodies from outside its own features",
                def.name
            )));
        }
        // (The copies of linked parts in it have no link: their masses.)
        let own = self.unlinked().owned();
        let source_state: &DocState = &own.state;
        let mut source_path = crate::links::first_path(&source_state.assembly, source.parent, None)
            .map_err(invalid)?;
        source_path.push(uid);
        let taking = !results.is_empty();
        let standing = self.standing();
        let (made, mut copy) = self.apply_taking(results, |state, maps| {
            let name = state.free_component_name(&def.name);
            let made = state.assembly.create(Some(&name), None);
            let o = state
                .assembly
                .occurrence_mut(uid)
                .expect("the occurrence exists");
            o.component = made;
            o.number = 1;
            // The features of outer components that reach into the
            // occurrence name the copy's from now on (mitcad#2705,
            // mitcad#6485), and a feature names earlier ones only: what is
            // copied from before such a feature goes before it, the rest
            // at the marker.
            let reach = source_state.reach_into(uid);
            let (_, copy) = state.copy_component_sharing(
                source_state,
                &source_path,
                made,
                None,
                CopySource::SameDocument,
                &std::collections::HashMap::new(),
                shared,
                &reach.places,
                // They follow the occurrence (mitcad#6505).
                DrawnOn::Followed,
            )?;
            if taking {
                state.note_copied_within(source_state, &source_path, made, shared, &copy, maps);
            }
            // What reaches into the occurrence from outside names what is
            // inside the copy now; the component's other placements keep
            // its patterns and links (mitcad#6459, mitcad#6502). What is kept
            // beside the timeline follows the copy too (mitcad#6505).
            state.follow_unique_copy(source_state, &reach, &copy, &standing)?;
            let label = format!("Make {name} unique");
            Ok((label, (made, copy)))
        })?;
        let left_out = own.left_out_of(source.component, &copy, &self.state.assembly);
        copy.kept.left_out = copy.kept.left_out.and(left_out);
        Ok((made, copy))
    }

    /// Create Components from Bodies: a component for each body,
    /// named after it, by a `component_from_bodies` feature in the body's
    /// component. Returns the features and the components.
    pub fn components_from_bodies(
        &mut self,
        bodies: &[BodyUid],
    ) -> Result<Vec<(Added, ComponentUid)>, ModelError> {
        if bodies.is_empty() {
            return Err(invalid("no bodies selected"));
        }
        let mut owners = Vec::with_capacity(bodies.len());
        for (i, body) in bodies.iter().enumerate() {
            if bodies[..i].contains(body) {
                return Err(invalid(format!("body {body} is listed more than once")));
            }
            let owner = self.body_component(*body).ok_or_else(|| {
                invalid(format!("body {body} does not exist at the timeline marker"))
            })?;
            self.state.editable(owner)?;
            owners.push((owner, self.body_name(*body)));
        }
        self.apply(|state| {
            let mut made = Vec::new();
            for (body, (owner, name)) in bodies.iter().zip(&owners) {
                let def = FeatureDef::<ValueInput>::ComponentFromBodies(
                    ComponentFromBodiesDef::new(vec![*body]),
                );
                let added = state.add_feature_in(&def, None, *owner)?;
                let component = state.assembly.created_by(added.uid).expect("made");
                let free = state.free_component_name(name);
                if let Some(c) = state.assembly.component_mut(component) {
                    c.name = free;
                }
                made.push((added, component));
            }
            Ok(("Create Components from Bodies".to_owned(), made))
        })
    }

    /// The component a new-component feature made becomes `component`
    /// instead: an existing component with nothing in it yet (no features,
    /// no occurrences placed in it, not linked, made by no feature), which
    /// keeps its name and occurrences. The component the feature made goes,
    /// with its occurrence; the feature's bodies go into `component` from
    /// then on. For an import that places a file's components before the
    /// timeline item that made one (a component from bodies, mitcad#156).
    pub fn move_made_component(
        &mut self,
        feature: FeatureUid,
        component: ComponentUid,
    ) -> Result<(), ModelError> {
        let a = &self.state.assembly;
        let made = a
            .created_by(feature)
            .ok_or_else(|| invalid(format!("{feature} made no component")))?;
        if made == component {
            return Ok(());
        }
        let empty = |c: ComponentUid| {
            !self.state.features.iter().any(|f| f.component == c) && a.children(c).next().is_none()
        };
        let free = a
            .component(component)
            .is_some_and(|c| c.created_by.is_none() && c.link.is_none() && c.library.is_none());
        if !free || !empty(component) {
            return Err(invalid(format!(
                "{} is not an empty component of this design",
                a.name(component)
            )));
        }
        if !empty(made) {
            return Err(invalid(format!(
                "{} has features or occurrences of its own",
                a.name(made)
            )));
        }
        self.apply(|state| {
            let label = format!(
                "Move {} into {}",
                state.assembly.name(made),
                state.assembly.name(component)
            );
            state.move_drawings(made, component);
            let area = state.assembly.component(made).and_then(|c| c.created_for);
            state.assembly.remove(made);
            if let Some(c) = state.assembly.component_mut(component) {
                c.created_by = Some(feature);
                c.created_for = area;
            }
            Ok((label, ()))
        })
    }

    /// Makes a component active: new features, components and occurrences
    /// go into it.
    pub fn activate_component(&mut self, uid: ComponentUid) -> Result<(), ModelError> {
        self.state.editable(uid)?;
        if self.state.assembly.active == uid {
            return Ok(());
        }
        if self.state.is_removed(uid) {
            return Err(invalid(format!(
                "{} is removed at this point of the timeline; move the marker to before the \
                 Remove Component step to work in it",
                self.state.assembly.name(uid)
            )));
        }
        self.apply_with(|state| {
            state.assembly.active = uid;
            let label = format!("Activate {}", state.assembly.name(uid));
            Ok((label, (), false))
        })
    }

    /// Makes a component active as the document opens: the application
    /// activates again the component a design read from a file stores as
    /// active (mitcad#1678), which checks that it still can be, and the
    /// root of an import (mitcad#426). No undo step and no new revision,
    /// so a design opened unmodified stays unmodified and the undo and redo
    /// steps stay as they were; nothing evaluation reads changes, so
    /// nothing is recomputed. Saving stores the component active then.
    pub fn activate_component_on_open(&mut self, uid: ComponentUid) -> Result<(), ModelError> {
        self.state.editable(uid)?;
        self.state.assembly.active = uid;
        // An active construction set of another component is not any more
        // (mitcad#2514).
        self.state.prune_construction_sets();
        Ok(())
    }

    /// Renames a component. A component (not the root) whose only body
    /// still has a default name (`Body<n>`), or the component's name
    /// (mitcad#5791), gives the body its new name too, unless another body
    /// has that name (mitcad#291): one undo step.
    /// Returns the body renamed with it.
    pub fn rename_component(
        &mut self,
        uid: ComponentUid,
        name: &str,
    ) -> Result<Option<BodyUid>, ModelError> {
        self.state.require_component(uid)?;
        // The same name typed over a formula's keeps it literal from then on
        // (mitcad#3861), and over a linked design's keeps it whatever that
        // is called (mitcad#7917).
        if self.state.assembly.name(uid) == name
            && !self.state.name_formulas.components.contains_key(&uid)
            && !self.state.follows_source_name(uid)
        {
            return Ok(None);
        }
        let body = self.body_renamed_with(uid, name);
        self.apply_with(|state| {
            state.check_component_name(name, uid)?;
            let label = format!("Rename {} to {name}", state.assembly.name(uid));
            if uid.is_root() {
                state.assembly.root_name = name.to_owned();
            } else if let Some(c) = state.assembly.component_mut(uid) {
                c.name = name.to_owned();
            }
            // A literal name takes a formula's place (mitcad#3861).
            state.name_formulas.components.remove(&uid);
            state.keep_own_name(uid);
            if let Some(body) = body {
                state.body_names.insert(body, name.to_owned());
                state.name_formulas.bodies.remove(&body);
            }
            Ok((label, body, false))
        })
    }

    /// Sets the color chosen for a component (mitcad#3134, the Browser's
    /// Color ▸): a slot of the application's component palette, 0 to
    /// [`crate::assembly::COMPONENT_COLORS`] - 1, or None for the automatic
    /// one again. One undo step; nothing when it is already so. The root
    /// has the root's color, never a chosen one.
    pub fn set_component_color(
        &mut self,
        uid: ComponentUid,
        color: Option<u8>,
    ) -> Result<(), ModelError> {
        self.state.require_component(uid)?;
        if uid.is_root() {
            return Err(invalid("the root component keeps its own color"));
        }
        if color.is_some_and(|c| c >= crate::assembly::COMPONENT_COLORS) {
            return Err(invalid(format!(
                "a component's color is one of the palette's {}, 0 to {}",
                crate::assembly::COMPONENT_COLORS,
                crate::assembly::COMPONENT_COLORS - 1
            )));
        }
        if self
            .state
            .assembly
            .component(uid)
            .is_some_and(|c| c.color == color)
        {
            return Ok(());
        }
        self.apply_with(|state| {
            let name = state.assembly.name(uid).to_owned();
            if let Some(c) = state.assembly.component_mut(uid) {
                c.color = color;
            }
            let label = match color {
                Some(_) => format!("Color of {name}"),
                None => format!("Reset Color of {name}"),
            };
            Ok((label, (), false))
        })
    }

    /// The body that a component's rename to `name` renames too: its only
    /// body, while that has a default name or the component's current name
    /// (mitcad#5791: not one a formula names, nor in a linked component)
    /// and no other body is `name`.
    fn body_renamed_with(&self, uid: ComponentUid, name: &str) -> Option<BodyUid> {
        if uid.is_root() || name.trim().is_empty() {
            return None;
        }
        let bodies = self.component_bodies(uid);
        let [body] = bodies[..] else {
            return None;
        };
        let names = super::display_names(&self.state, &self.result);
        let follows = names.get(&body).is_some_and(|n| {
            is_default_body_name(n) || self.body_follows_component_name(uid, body, n)
        });
        let taken = names.iter().any(|(other, n)| *other != body && n == name);
        (follows && !taken).then_some(body)
    }

    /// Grounds an occurrence (fixes it in place) or frees it.
    pub fn set_occurrence_grounded(
        &mut self,
        uid: OccurrenceUid,
        grounded: bool,
    ) -> Result<(), ModelError> {
        let occurrence = self.state.require_occurrence(uid)?;
        if occurrence.grounded == grounded {
            return Ok(());
        }
        // A part of a linked design is grounded as the design grounds it
        // (mitcad#2209).
        self.state.editable(occurrence.parent)?;
        self.apply(|state| {
            let name = state.assembly.occurrence_name(uid);
            state.assembly.occurrence_mut(uid).expect("exists").grounded = grounded;
            let verb = if grounded { "Ground" } else { "Unground" };
            Ok((format!("{verb} {name}"), ()))
        })
    }

    /// Shows or hides an occurrence (and what it contains). A condition its
    /// visibility followed (mitcad#800) is removed in the same undo step.
    pub fn set_occurrence_visible(
        &mut self,
        uid: OccurrenceUid,
        visible: bool,
    ) -> Result<(), ModelError> {
        let occurrence = self.state.require_occurrence(uid)?;
        if occurrence.visible == visible
            && !self
                .state
                .bindings
                .occurrence_visible_when
                .contains_key(&uid)
        {
            return Ok(());
        }
        self.apply_with(|state| {
            state.bindings.occurrence_visible_when.remove(&uid);
            let name = state.assembly.occurrence_name(uid);
            state.assembly.occurrence_mut(uid).expect("exists").visible = visible;
            let verb = if visible { "Show" } else { "Hide" };
            Ok((format!("{verb} {name}"), (), false))
        })
    }

    /// Makes an occurrence, with what it contains, transparent or opaque
    /// again (mitcad#1093): one undo step (`Make Bracket:1 Transparent`)
    /// that recomputes nothing, none when nothing changes.
    pub fn set_occurrence_transparent(
        &mut self,
        uid: OccurrenceUid,
        transparent: bool,
    ) -> Result<(), ModelError> {
        let occurrence = self.state.require_occurrence(uid)?;
        if occurrence.transparent == transparent {
            return Ok(());
        }
        self.apply_with(|state| {
            let name = state.assembly.occurrence_name(uid);
            state
                .assembly
                .occurrence_mut(uid)
                .expect("exists")
                .transparent = transparent;
            Ok((
                super::bodies::transparency_label(&name, transparent),
                (),
                false,
            ))
        })
    }

    /// Places an occurrence in its parent's coordinates. Without `capture`
    /// it is the occurrence's own placement, which only works while no
    /// timeline feature before the marker places it; with `capture` a
    /// `capture_position` feature at the marker records it (Capture
    /// Position), returned. A grounded occurrence does not move.
    pub fn set_occurrence_transform(
        &mut self,
        uid: OccurrenceUid,
        transform: Transform,
        capture: bool,
    ) -> Result<Option<Added>, ModelError> {
        if capture {
            check_transform(&transform)?;
            let occurrence = self.state.require_occurrence(uid)?;
            // Not a part of a linked design (mitcad#2209).
            self.state.editable(occurrence.parent)?;
            if occurrence.grounded {
                let name = self.state.assembly.occurrence_name(uid);
                return Err(invalid(format!("{name} is grounded")));
            }
            return self.capture_positions(&[(uid, transform)]).map(Some);
        }
        // A kept free move of a component placed before (mitcad#5279).
        self.check_free_move(uid)?;
        let (name, placements) = self.state.occurrence_move(uid, transform)?;
        self.apply(|state| {
            state.set_placements(&placements);
            Ok((format!("Move {name}"), ()))
        })?;
        Ok(None)
    }

    /// Places occurrences in their parents' coordinates, each as
    /// [`Document::set_occurrence_transform`] without `capture` places it
    /// and in the order given (a later one sees the earlier ones placed),
    /// all in one step with one recompute (mitcad#4857: the `.f3d` import
    /// placed some 300 occurrences inside the copies of other documents one
    /// at a time, each move a step of its own that checked and recomputed
    /// the whole design). Each move's placements are made rotations and
    /// translations as its own step would store them (mitcad#5920): a rigid
    /// group's members carry each other along, and what the file's
    /// placements are off by doubled with every member, until a group of
    /// some thirty refused the step. Returns those that are not placed, each
    /// with why; the others are placed. When the step as a whole is refused
    /// (or none of them is placed), each is placed on its own, as one at a
    /// time would.
    pub fn set_occurrence_transforms(
        &mut self,
        moves: &[(OccurrenceUid, Transform)],
    ) -> Vec<(OccurrenceUid, ModelError)> {
        let one_at_a_time = |document: &mut Self| {
            moves
                .iter()
                .filter_map(|(uid, transform)| {
                    document
                        .set_occurrence_transform(*uid, *transform, false)
                        .err()
                        .map(|e| (*uid, e))
                })
                .collect()
        };
        // A move the movement level or a policy refuses (mitcad#5279): each
        // on its own, which says why.
        if moves.len() < 2
            || moves
                .iter()
                .any(|(uid, _)| self.check_free_move(*uid).is_err())
        {
            return one_at_a_time(self);
        }
        let placed = self.apply(|state| {
            let mut refused = Vec::new();
            for (uid, transform) in moves {
                let placements = state
                    .occurrence_move(*uid, *transform)
                    .and_then(|(_, placements)| state.straight_placements(placements));
                match placements {
                    Ok(placements) => state.set_placements(&placements),
                    Err(e) => refused.push((*uid, e)),
                }
            }
            // (None placed: no step; one at a time says why for each.)
            if refused.len() == moves.len() {
                return Err(refused.swap_remove(0).1);
            }
            let count = moves.len() - refused.len();
            Ok((format!("Move {count} occurrences"), refused))
        });
        match placed {
            Ok(refused) => refused,
            Err(_) => one_at_a_time(self),
        }
    }

    /// Adds a `capture_position` feature at the marker that puts the
    /// occurrences at these placements; they must share a parent component.
    pub fn capture_positions(
        &mut self,
        positions: &[(OccurrenceUid, Transform)],
    ) -> Result<Added, ModelError> {
        let Some((first, _)) = positions.first() else {
            return Err(invalid("no occurrences to capture"));
        };
        let parent = self.state.require_occurrence(*first)?.parent;
        for (uid, transform) in positions {
            check_transform(transform)?;
            let o = self.state.require_occurrence(*uid)?;
            if o.parent != parent {
                return Err(invalid(
                    "the occurrences of one captured position are placed in one component",
                ));
            }
        }
        let def = FeatureDef::<ValueInput>::CapturePosition(CapturePositionDef::new(
            positions
                .iter()
                .map(|(occurrence, transform)| Position {
                    occurrence: *occurrence,
                    transform: *transform,
                })
                .collect(),
        ));
        self.add_feature_to(&def, None, Some(parent))
    }

    /// Where a copy of an occurrence goes: the active component, which
    /// must not be in the copied component.
    fn paste_target(&self, source: &Occurrence) -> Result<ComponentUid, ModelError> {
        let parent = self.state.assembly.active;
        self.state.editable(parent)?;
        let a = &self.state.assembly;
        if a.contains(source.component, parent) {
            return Err(invalid(format!(
                "{} cannot be placed in {}, which is in it",
                a.name(source.component),
                a.name(parent)
            )));
        }
        Ok(parent)
    }

    /// A new occurrence of the same component in the active component
    /// (copy and paste of an occurrence), at `transform` or where
    /// the copied one is in its parent.
    pub fn copy_occurrence(
        &mut self,
        uid: OccurrenceUid,
        transform: Option<Transform>,
    ) -> Result<OccurrenceUid, ModelError> {
        let source = self.state.require_occurrence(uid)?;
        let transform =
            transform.unwrap_or_else(|| self.placement(uid).unwrap_or(source.transform));
        check_transform(&transform)?;
        let parent = self.paste_target(&source)?;
        self.apply(|state| {
            let copy = state.assembly.place(source.component, parent, transform);
            // A flexible one's copy is flexible with its own joint values
            // (mitcad#1805): the same component, the same joints.
            state
                .assembly
                .occurrence_mut(copy)
                .expect("placed")
                .flexible = source.flexible.clone();
            state.record_timeline_entry(state.marker, TimelineEntryKind::Paste, copy);
            let label = format!("Paste {}", state.assembly.occurrence_name(copy));
            Ok((label, copy))
        })
    }

    /// Paste New: a new component copied from an occurrence's
    /// component, with its features and the components placed in it,
    /// placed in the active component. A component whose bodies come from
    /// outside its own features (Component from Bodies, a linked file) is
    /// copied as its bodies, with its stored properties and theirs.
    /// Returns the component and its occurrence.
    pub fn paste_new(
        &mut self,
        uid: OccurrenceUid,
        transform: Option<Transform>,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        self.paste_new_as(uid, transform, true)
    }

    /// [`Document::paste_new`] as a step of a command the timeline shows
    /// already (a BUILD mount of a copy): without an entry of its own there
    /// (mitcad#6671).
    pub fn paste_new_within(
        &mut self,
        uid: OccurrenceUid,
        transform: Option<Transform>,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        self.paste_new_as(uid, transform, false)
    }

    fn paste_new_as(
        &mut self,
        uid: OccurrenceUid,
        transform: Option<Transform>,
        recorded: bool,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        let source = self.state.require_occurrence(uid)?;
        let transform =
            transform.unwrap_or_else(|| self.placement(uid).unwrap_or(source.transform));
        check_transform(&transform)?;
        let parent = self.paste_target(&source)?;
        let component = source.component;
        let def = self
            .state
            .assembly
            .component(component)
            .cloned()
            .expect("exists");
        let made_by = def
            .created_by
            .and_then(|f| self.state.entry(f))
            .map(|f| (f.uid, matches!(f.def, FeatureDef::ComponentFromBodies(_))));
        // Bodies from outside the component's features: copied as bodies.
        let as_bodies = def.link.is_some()
            || made_by.is_some_and(|(_, from_bodies)| from_bodies)
            || self.state.transfers_into(component);
        let snapshot = if as_bodies {
            Some(self.component_snapshot(component)?)
        } else {
            None
        };
        // (The copy has no link that gives it the masses.)
        let own = self.unlinked().owned();
        let source_state: &DocState = &own.state;
        let mut source_path = crate::links::first_path(&source_state.assembly, source.parent, None)
            .map_err(invalid)?;
        source_path.push(uid);
        let (made, left_out) = self.apply(|state| {
            // Where its features go: its entry is right before them.
            let position = state.marker;
            let name = state.free_component_name(&def.name);
            let (made, occurrence, left_out) = match (snapshot, made_by) {
                (Some(snapshot), _) => {
                    let made = state.assembly.create(Some(&name), None);
                    // The copy keeps the policy (mitcad#220).
                    state.assembly.set_policy(made, def.policy);
                    // And the stored properties, its bodies' on the bodies
                    // that stand for them (mitcad#6739).
                    state.repeat_properties(
                        PropertyOwner::Component(component),
                        PropertyOwner::Component(made),
                    );
                    let copies = state.add_snapshot(snapshot, &def.name, made)?;
                    // The copy of a part converted to features keeps its
                    // cut list row and stock (mitcad#6743).
                    if let Some(copy) = state.assembly.component_mut(made) {
                        copy.listed = def.listed.clone();
                    }
                    // The components placed in it are shared.
                    let mut inside = BTreeMap::new();
                    let children: Vec<Occurrence> =
                        source_state.assembly.children(component).cloned().collect();
                    for child in children {
                        let copy = state.assembly.place(child.component, made, child.transform);
                        inside.insert(child.uid, copy);
                        let o = state.assembly.occurrence_mut(copy).expect("placed");
                        o.grounded = child.grounded;
                        o.visible = child.visible;
                        o.transparent = child.transparent;
                        // Of the same component: its own joint values as
                        // they are (mitcad#1805).
                        o.flexible = child.flexible.clone();
                        // And its own property values (mitcad#6739).
                        state.repeat_properties(
                            PropertyOwner::Occurrence(child.uid),
                            PropertyOwner::Occurrence(copy),
                        );
                    }
                    let occurrence = state.assembly.place(made, parent, transform);
                    state.keep_component_choices(component, made);
                    // Its bodies' names and the masses set (mitcad#6935).
                    let path =
                        crate::links::first_path(&state.assembly, made, None).map_err(invalid)?;
                    state.keep_body_choices(
                        source_state,
                        &copies,
                        (component, made),
                        &source_path,
                        &path,
                        &inside,
                    );
                    (made, occurrence, own.left_out(|c| c == component))
                }
                (None, maker) => {
                    // The feature that made it is copied too, in its own
                    // component, and makes the copy.
                    let made = state.assembly.create(Some(&name), None);
                    let occurrence = state.assembly.place(made, parent, transform);
                    let (_, copied) = state.copy_component_mapped(
                        source_state,
                        &source_path,
                        made,
                        maker.map(|(feature, _)| feature),
                        CopySource::SameDocument,
                    )?;
                    // A flexible one stays flexible, its own joint values
                    // those of the copied joints (mitcad#1805).
                    if let Some(flex) = &source.flexible {
                        state
                            .assembly
                            .occurrence_mut(occurrence)
                            .expect("placed")
                            .flexible = Some(
                            flex.remapped(&|uid| copied.features.get(&uid).copied(), &|o| {
                                copied.occurrences.get(&o).copied()
                            }),
                        );
                    }
                    let left_out = own.left_out_of(component, &copied, &state.assembly);
                    (made, occurrence, left_out)
                }
            };
            if recorded {
                state.record_timeline_entry(position, TimelineEntryKind::PasteNew, occurrence);
            }
            let label = format!("Paste New {}", state.assembly.name(made));
            Ok((label, ((made, occurrence), left_out)))
        })?;
        self.link_messages.extend(left_out.lines());
        Ok(made)
    }

    /// A component's bodies at the marker with their attributes. The base
    /// feature gives faces new import names, so resolve current overrides
    /// to the B-rep's face order before their old names are lost.
    pub(super) fn component_snapshot(
        &self,
        component: ComponentUid,
    ) -> Result<ComponentSnapshot, ModelError> {
        let source = self.component_bodies(component);
        let map_faces = source.iter().any(|uid| {
            let attributes = self.body_attributes(*uid);
            !attributes.face_appearances.is_empty()
                || !attributes.face_appearance_exprs.is_empty()
                || attributes.print_bed_face.is_some()
                || self.print_appearance(*uid).is_some()
        });
        let mut bodies = Vec::with_capacity(source.len());
        let mut attributes = Vec::with_capacity(source.len());
        let mut first_face = 0u32;
        let walls = OwnNames::of(self.cut_walls());
        for uid in source {
            let Some(shape) = self.body_shape(uid) else {
                continue;
            };
            // A copy's material and look from its source stay (mitcad#3103).
            let mut body = self.body_attributes_made_own(uid);
            let mut mapped = BTreeMap::new();
            let mut materials = BTreeMap::new();
            let mut exprs = BTreeMap::new();
            let mut bed = None;
            let print = self
                .placed_print_appearance(uid)
                .map(|print| (first_face, print));
            if map_faces {
                let faces = self.kernel().faces(shape).map_err(|e| {
                    invalid(format!(
                        "cannot copy appearances of {}: {e}",
                        self.body_name(uid)
                    ))
                })?;
                let names: Vec<Vec<FaceName>> = faces
                    .iter()
                    .map(|face| {
                        face.names
                            .iter()
                            .filter_map(|name| FaceName::from_str(name).ok())
                            .collect()
                    })
                    .collect();
                let here = walls.on(uid);
                let finder = FaceFinder::new(&names, &here);
                // The faces' appearances, their filament materials
                // (mitcad#5758) and the expressions they follow
                // (mitcad#6473), by face index.
                for (assigned, into) in [
                    (&body.face_appearances, &mut mapped),
                    (&body.face_materials, &mut materials),
                    (&body.face_appearance_exprs, &mut exprs),
                ] {
                    for (reference, value) in assigned {
                        let reference =
                            FaceName::from_str(reference).map_err(|e| invalid(e.to_string()))?;
                        let resolved: BTreeSet<String> =
                            faces_named(&finder, &reference).into_iter().collect();
                        for (i, names) in names.iter().enumerate() {
                            if names
                                .iter()
                                .any(|name| resolved.contains(&name.to_string()))
                            {
                                let index = u32::try_from(i)
                                    .ok()
                                    .and_then(|i| first_face.checked_add(i))
                                    .ok_or_else(|| invalid("too many snapshot faces"))?;
                                into.insert(index, value.clone());
                            }
                        }
                    }
                }
                // The print bed face (mitcad#731): the first face it finds.
                if let Some(reference) = body
                    .print_bed_face
                    .as_deref()
                    .and_then(|face| FaceName::from_str(face).ok())
                {
                    let resolved: BTreeSet<String> =
                        faces_named(&finder, &reference).into_iter().collect();
                    bed = names
                        .iter()
                        .position(|names| {
                            names
                                .iter()
                                .any(|name| resolved.contains(&name.to_string()))
                        })
                        .and_then(|i| u32::try_from(i).ok())
                        .and_then(|i| first_face.checked_add(i));
                }
                first_face = u32::try_from(faces.len())
                    .ok()
                    .and_then(|count| first_face.checked_add(count))
                    .ok_or_else(|| invalid("too many snapshot faces"))?;
            }
            body.face_appearances.clear();
            body.face_materials.clear();
            body.face_appearance_exprs.clear();
            body.print_bed_face = None;
            body.print_appearance = None;
            attributes.push(SnapshotAttributes {
                source: uid,
                body,
                faces: mapped,
                bed,
                materials,
                exprs,
                print,
            });
            bodies.push(ImportBody {
                name: Some(self.body_name(uid)),
                color: None,
                shape: shape.clone(),
                face_colors: Vec::new(),
            });
        }
        let mut bodies = self.base_bodies(&bodies)?;
        self.keep_references(&mut bodies, attributes.iter().map(|a| a.source));
        super::wing_structures::leave_lone_wings(&mut bodies);
        Ok(ComponentSnapshot { bodies, attributes })
    }

    /// Deletes an occurrence. The last occurrence of a component takes the
    /// component with it: its features, the feature that made it, what
    /// depends on them and the components only it contained. What the
    /// joints that go with it placed stays where it is (mitcad#1811; a free
    /// part of a flexible occurrence as that occurrence's own placement of
    /// it, mitcad#2017), with what other joints and rigid groups join to it
    /// (mitcad#7950). The copy of a Mirror of components that is an
    /// occurrence of its mirrored component (mitcad#5521) deletes that
    /// component instead, for good (mitcad#5590): the copy stays, an
    /// occurrence of the source again. Returns the deleted features.
    pub fn delete_occurrence(&mut self, uid: OccurrenceUid) -> Result<Vec<FeatureUid>, ModelError> {
        // What a joint placed on it stays where it is when the joint goes
        // with it (mitcad#1811). The edit itself: `delete_set.rs`.
        let held = self.held_sides();
        self.apply_deletion(|state| {
            let (name, deleted) = state.delete_occurrence_in(uid, &held)?;
            Ok((format!("Delete {name}"), deleted))
        })
    }

    /// Where occurrences stay when the joints that place them go
    /// (mitcad#1811): for each, the transform of its own that keeps it
    /// where it is now (at the timeline marker) once no joint places it.
    /// The timeline's moves of it (a Move of occurrences, a move of one a
    /// rigid group joins it to) still apply after that transform, so they
    /// are taken back from where it is. Left out: a patterned occurrence,
    /// and one a captured position puts at a place of its own (its
    /// transform decides nothing then).
    pub fn held_placements(
        &self,
        occurrences: impl IntoIterator<Item = OccurrenceUid>,
    ) -> BTreeMap<OccurrenceUid, Transform> {
        let mut moves: BTreeMap<OccurrenceUid, Option<Transform>> = occurrences
            .into_iter()
            .filter(|o| {
                self.state
                    .assembly
                    .occurrence(*o)
                    .is_some_and(|o| o.pattern.is_none())
            })
            .map(|o| (o, Some(Transform::IDENTITY)))
            .collect();
        if moves.is_empty() {
            return BTreeMap::new();
        }
        let groups = &self.result.joints.groups;
        let mut seen = BTreeSet::new();
        for result in &self.result.results {
            seen.insert(result.uid);
            let Some(output) = &result.output else {
                continue;
            };
            let Some(entry) = self.state.entry(result.uid) else {
                continue;
            };
            // A joint's placements are what goes; a failed feature placed
            // nothing.
            if !result.status.is_ok()
                || output.placements.is_empty()
                || crate::joints::applies(&entry.def)
            {
                continue;
            }
            let before: Vec<_> = groups
                .iter()
                .filter(|(f, _, _)| seen.contains(f))
                .cloned()
                .collect();
            // Groups across levels move their members placed in the
            // component too (mitcad#4036).
            let levels: Vec<_> = self
                .result
                .joints
                .level_groups
                .iter()
                .filter(|(f, _, _)| seen.contains(f))
                .cloned()
                .collect();
            let changes = if before.is_empty() && levels.is_empty() {
                output.placements.clone()
            } else {
                crate::joints::with_groups(&before, &levels, entry.component, &output.placements)
            };
            for change in &changes {
                match change {
                    crate::features::PlacementChange::Move(o, by) => {
                        if let Some(Some(moved)) = moves.get_mut(o) {
                            *moved = by.after(moved);
                        }
                    }
                    crate::features::PlacementChange::Set(o, _) => {
                        if let Some(moved) = moves.get_mut(o) {
                            *moved = None;
                        }
                    }
                }
            }
        }
        moves
            .into_iter()
            .filter_map(|(o, moved)| {
                let now = self.placement(o)?;
                Some((o, crate::assembly::inverse(&moved?).after(&now)))
            })
            .collect()
    }

    /// Inserts another design file as a component placed in the active
    /// component (Insert Component): linked (read only,
    /// its bodies as a base feature, read again when the file changes) or
    /// a copy of its design with its history.
    pub fn insert_component(
        &mut self,
        path: &str,
        options: &InsertOptions,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        self.insert_file(path, options)
            .map(|inserted| (inserted.component, inserted.occurrence))
    }

    /// [`Document::insert_component`], with the mount frames the new
    /// component has and the joint a mount placement made (mitcad#525); in
    /// the size its hole's diameter chooses when the placement asks for it
    /// (mitcad#6398).
    pub fn insert_file(
        &mut self,
        path: &str,
        options: &InsertOptions,
    ) -> Result<super::mounts::Inserted, ModelError> {
        // A ring or a key on its groove follows its size (mitcad#6397).
        let source = super::mounts::MountSource::File {
            path,
            base: options.base.as_deref(),
        };
        let bound = self.bound_to_groove(source, options)?;
        let options = bound.as_ref().unwrap_or(options);
        let (SizeChoice { size, problem }, taken) = match &options.mount {
            Some(mount) => {
                let none = BTreeMap::new();
                let given = super::mounts::MountOptions {
                    parameters: options.parameters.as_ref().unwrap_or(&none),
                    config: options.config.as_deref(),
                };
                // Its frame that fits, when asked for (mitcad#7310).
                let taken = self.choose_frame(source, Some(given), mount)?;
                (
                    self.size_of_taken(source, Some(given), &taken)?,
                    Some(taken),
                )
            }
            None => (SizeChoice::default(), None),
        };
        let (mount, chosen) = taken.map_or((None, None), |t| (Some(t.mount), t.chosen));
        let options = &InsertOptions {
            mount,
            ..options.clone()
        };
        let mut inserted = match size {
            Some(size) => {
                // Without a row or options asked for, the design is linked
                // as it is when that is the size.
                let plain = size.config.is_none()
                    && options.parameters.is_none()
                    && size.parameters.as_ref().is_none_or(BTreeMap::is_empty);
                let sized = InsertOptions {
                    parameters: if plain { None } else { size.parameters.clone() },
                    config: size.config.clone(),
                    ..options.clone()
                };
                let mut inserted = self.insert_file_reusing(path, &sized, true)?;
                if let Some(plan) = &mut inserted.plan {
                    plan.size = Some(size);
                }
                inserted
            }
            None => self.insert_file_reusing(path, options, true)?,
        };
        if let Some(plan) = &mut inserted.plan {
            plan.size_problem = problem;
            plan.chosen = chosen;
        }
        // Its origins hidden when asked (mitcad#3997), in the insert's step.
        if options.show_origins == Some(false) {
            self.set_inserted_origins(&inserted.made(), false);
        }
        Ok(inserted)
    }

    /// [`Document::insert_file`]; with options, `reuse` places another
    /// occurrence of a component of the same file in the same option
    /// values when the design has one (mitcad#2691, `component_reuse.rs`)
    /// instead of making a new one. Replace Component makes its own. An
    /// insert that fails after its first step (a copy of chosen parts) is
    /// taken back as a whole (mitcad#6778).
    pub(super) fn insert_file_reusing(
        &mut self,
        path: &str,
        options: &InsertOptions,
        reuse: bool,
    ) -> Result<super::mounts::Inserted, ModelError> {
        self.taken_back_if_failed(|doc| doc.insert_file_steps(path, options, reuse))
    }

    /// The steps of [`Document::insert_file_reusing`], which takes back
    /// what a failure leaves.
    fn insert_file_steps(
        &mut self,
        path: &str,
        options: &InsertOptions,
        reuse: bool,
    ) -> Result<super::mounts::Inserted, ModelError> {
        if options.parameters.is_some() || options.config.is_some() {
            if !options.link {
                return Err(invalid(
                    "a copy has the design's own parameters: insert it linked to give it options, \
                     or change the copy's parameters",
                ));
            }
            let parameters = options.parameters.clone().unwrap_or_default();
            // A design with components keeps them, read in its options
            // (mitcad#2695); one without is made by a derived part. Chosen
            // parts in a preset or options (mitcad#3958) are read as a
            // design with components is, whether it has any or not: the
            // design is configured first, then its chosen parts taken.
            let (source, text, resolved) = self.read_file_to_insert(path, options)?;
            if options.parts.is_some() || super::link_tree::has_components(&source) {
                return self
                    .insert_tree_with_options(path, options, &source, &text, &resolved, reuse);
            }
            return self.insert_file_with_options(path, options, &parameters, reuse);
        }
        check_transform(&options.transform)?;
        let parent = self.state.assembly.active;
        self.state.editable(parent)?;
        let resolved = std::path::absolute(resolve_path(path, options.base.as_deref()))
            .map_err(|e| invalid(format!("cannot resolve {path}: {e}")))?;
        let text = std::fs::read_to_string(&resolved)
            .map_err(|e| invalid(format!("cannot read {path}: {e}")))?;
        let (source, _) = crate::file::load_state_at(&text, &resolved)
            .map_err(|e| invalid(format!("{path}: {e}")))?;
        // Linked, named after the design (mitcad#7917); a copy after its
        // file.
        let named = DesignName::of(&source, path);
        let wanted = options.name.clone().unwrap_or_else(|| {
            if options.link {
                named.base.clone()
            } else {
                file_stem(path)
            }
        });
        // A copy of chosen parts only (mitcad#4094, `copy_parts.rs`): what
        // to take out of the whole copy, worked out before anything
        // changes.
        let parts_copy = match (&options.parts, options.link) {
            (Some(input), false) => Some(super::copy_parts::plan(&source, input)?),
            _ => None,
        };
        let depth = self.undo_depth();
        let start = parts_copy.is_some().then(|| self.command_start());
        let mut copied_map: Option<ComponentCopy> = None;
        // A design whose root holds nothing of its own and one component
        // (a new design's shape) comes in as that component, copied or
        // linked whole (mitcad#2429, GitHub mitcad/Mitcad#618).
        let single = options
            .parts
            .is_none()
            .then(|| super::link_tree::single_component(&source))
            .flatten();
        // Chosen parts of the design only (mitcad#2130).
        let mut chosen = None;
        // The whole design with its components, read only (mitcad#2209).
        let mut tree = None;
        // A design without bodies linked whole: its sketches and
        // construction geometry (mitcad#3537, `link_references.rs`).
        // A design with bodies that shows sketches or construction
        // geometry, flat, likewise with its bodies (mitcad#3800).
        let mut mixed = None;
        let mut references = if options.link && options.parts.is_none() {
            match self.bodyless_read(&source, path, single.as_ref())? {
                Some(read) => Some(read),
                // A Drawing Only design (mitcad#5815): linked as one
                // without bodies with nothing to show, for its drawings and
                // purchased items; an ordinary empty design is refused as
                // before.
                None if super::drawing_only::drawing_only_source(&source) => {
                    Some(Default::default())
                }
                None => {
                    let origin = CopySource::Document(resolved.parent());
                    self.mixed_read(&source, path, single.as_ref(), &origin)?
                        .map(|read| {
                            mixed = Some((read.bodies, read.looks));
                            read.read
                        })
                }
            }
        } else {
            None
        };
        // Its mount frames (mitcad#525): a linked part's are joint origins
        // of its own where the design has them; a copy has the design's.
        let (bodies, mounts) = if let Some(read) = &mut references {
            (
                Some(mixed.take().unwrap_or_default()),
                std::mem::take(&mut read.mounts),
            )
        } else if let (true, Some(input)) = (options.link, &options.parts) {
            let parts = super::link_parts::resolve_parts(&source, input)?;
            let origin = CopySource::Document(resolved.parent());
            let read = self.chosen_parts(&source, path, &origin, &parts, None)?;
            super::link_parts::check_found(&read.parts, path)?;
            chosen = Some(read.parts);
            (Some((read.bodies, read.looks)), read.mounts)
        } else if options.link && (single.is_some() || super::link_tree::has_components(&source)) {
            // Its root's own bodies in the linked component, its
            // components beside them (mitcad#2209); or its one component's
            // bodies and the components placed in it (mitcad#2429).
            let origin = CopySource::Document(resolved.parent());
            let mut read = self.design_tree(&source, path, &origin, None, None, single.as_ref())?;
            let bodies = std::mem::take(&mut read.root);
            let looks = std::mem::take(&mut read.root_looks);
            // Kept in the read too: the frames of its parts ride on the
            // components built for them (mitcad#4955).
            let mounts = read.mounts.clone();
            tree = Some(read);
            (Some((bodies, looks)), mounts)
        } else if options.link {
            // With the materials and appearances the design gives its
            // bodies (mitcad#1921).
            let origin = CopySource::Document(resolved.parent());
            let (bodies, mounts, looks) = self.design_parts_looked(&source, path, &origin)?;
            (Some((bodies, looks)), mounts)
        } else if options.mount.is_some() {
            let mounts = self.design_mounts(&source, path)?;
            // In the coordinates of the one component copied (mitcad#2429).
            let mounts = match &single {
                Some(top) => super::link_tree::mounts_in_top(top, mounts),
                None => mounts,
            };
            (None, mounts)
        } else {
            (None, Vec::new())
        };
        // What failed in it (mitcad#7200, mitcad#7658).
        let failures = if options.link {
            self.take_link_failures(chosen.as_deref())
        } else {
            None
        };
        let listed = super::mounts::listed_mounts(&source);
        let plan = match &options.mount {
            Some(mount) => Some(self.plan_mount(&mounts, mount, &wanted)?),
            None => None,
        };
        // The one component where the design's root places it, moved by
        // the insert's placement (mitcad#2429).
        let dropped = match &single {
            Some(top) => options.transform.after(&top.placement),
            None => options.transform,
        };
        let transform = plan.as_ref().map_or(dropped, |p| p.placement);
        // The design's purchased items with its own parameters
        // (mitcad#2941): linked whole as one base feature, all of them,
        // each times its component's placements in the design; copied, its
        // root's (and its one component's, mitcad#2429), its components
        // keeping theirs (`copy_component_mapped`). Linked with its
        // components, `build_link_tree` gives them; chosen parts list none.
        // The design's flow data go the same way (mitcad#7193).
        let given = if !options.link {
            Some(source.inserted_facts(single.map_or(ComponentUid::ROOT, |t| t.component)))
        } else if tree.is_none() && chosen.is_none() {
            Some(source.whole_facts())
        } else {
            None
        };
        // Linked, the stored properties of its root, or of its one
        // component (mitcad#4504); chosen parts take none.
        let linked_properties = (options.link && options.parts.is_none()).then(|| {
            super::linked_properties::design_properties(
                &source,
                single.as_ref().map_or(ComponentUid::ROOT, |t| t.component),
            )
        });
        // Linked as a skeleton, its user parameters (mitcad#6566).
        let mut linked_parameters = references
            .is_some()
            .then(|| super::linked_parameters::design_parameters(&source, &text));
        let mut parameter_lines = Vec::new();
        // The overlaps it accepts (mitcad#7242).
        let overlaps = if options.link {
            source.overlaps_for_links()
        } else {
            Vec::new()
        };
        // And its mass overrides (mitcad#8185).
        let masses = if options.link {
            self.masses_to_link(&source, path, tree.is_none())?
        } else {
            Vec::new()
        };
        // A copy has them as its own: what it links is copied without the
        // link.
        let own = if options.link {
            None
        } else {
            Some(self.unlinked_source(&source, path)?)
        };
        let label = format!("Insert {}", file_label(path));
        // Read again from where it was read while the design has no folder
        // (mitcad#2691).
        if options.link {
            let recorded = recorded_link_path(path, &resolved, options.base.as_deref());
            self.remember_link_folder(&recorded, options.base.as_deref());
        }
        let step = label.clone();
        let drawings_before = self.state.drawings.len();
        let folder = options.base.clone().or_else(|| self.source_directory());
        let inserted = self.apply(|state| {
            let position = state.marker;
            let name = match &options.name {
                Some(name) => {
                    state.check_component_name(name, ComponentUid(u32::MAX))?;
                    name.clone()
                }
                None => state.free_component_name(&wanted),
            };
            let made = state.assembly.create(Some(&name), None);
            // The design's root policy comes with it (mitcad#220); the
            // one component's when it comes in as that (mitcad#2429).
            let policy = match &single {
                Some(top) => source.assembly.policy(top.component),
                None => source.assembly.root_policy,
            };
            state.assembly.set_policy(made, policy);
            let occurrence = state.assembly.place(made, parent, transform);
            let frames = match bodies {
                Some((bodies, looks)) => {
                    let base = BaseDef {
                        source: Some(file_label(path)),
                        // With its components: the root may have no
                        // bodies of its own (mitcad#2209); a design
                        // without bodies has none (mitcad#3537).
                        linked_tree: tree.is_some() || references.is_some(),
                        ..BaseDef::new(bodies)
                    };
                    let added = state.add_feature_in(&FeatureDef::Base(base), None, made)?;
                    state.give_new_link_looks(added.uid, &looks)?;
                    // Linked, its bodies' names in the design (mitcad#3623).
                    if options.link {
                        state.give_new_link_names(added.uid);
                    }
                    let references = match references {
                        Some(read) => Some(state.add_link_references(made, read)?),
                        None => None,
                    };
                    let mut frames = super::mounts::add_linked_mounts(state, made, &mounts)?;
                    let tree = match &tree {
                        Some(read) => Some(state.build_link_tree(made, read, &file_label(path))?),
                        None => None,
                    };
                    // Frames of the design's parts ride on them (mitcad#4955).
                    super::mounts::frame_paths(state, made, &mut frames);
                    state.assembly.component_mut(made).expect("made").link = Some(ExternalLink {
                        path: recorded_link_path(path, &resolved, options.base.as_deref()),
                        digest: design_digest(&text),
                        feature: added.uid,
                        envelope: None,
                        frames: Vec::new(),
                        // Its bodies took what the design gives them
                        // (mitcad#1921).
                        looks: true,
                        grain: true,
                        given: Vec::new(),
                        parts: chosen,
                        unlinked: Vec::new(),
                        tree,
                        board: None,
                        references,
                        policy: true,
                        overlaps,
                        masses,
                        failures: failures.unwrap_or_default(),
                        naming: Some(named.naming(options.name.is_some(), &wanted)),
                    });
                    if let Some(given) = linked_parameters.take() {
                        parameter_lines = state.take_linked_parameters(vec![(made, given)])?;
                    }
                    frames
                }
                None => {
                    // The design's root, or its one component (mitcad#2429).
                    let from: Vec<OccurrenceUid> = single.iter().map(|t| t.occurrence).collect();
                    let (_, copy) = state.copy_component_mapped(
                        own.as_ref().map_or(&source, |own| &*own.state),
                        &from,
                        made,
                        None,
                        CopySource::Document(resolved.parent()),
                    )?;
                    state.record_linked_views(drawings_before, folder.as_deref());
                    let frames = super::mounts::copied_mounts(state, made, &listed, &copy);
                    // Chosen parts of the copy are kept from it next
                    // (mitcad#4094), and what it leaves out is said.
                    copied_map = Some(copy);
                    frames
                }
            };
            if let Some(given) = &given {
                let component = state.assembly.component_mut(made).expect("made");
                if options.link {
                    component.take_given(given.clone());
                } else {
                    component.take_given_copy(given.clone());
                }
            }
            if let Some(groups) = &linked_properties {
                state.follow_source_properties(made, groups, crate::properties::Source::Linked);
            }
            // Linked with a mechanism that can move: Flexible (mitcad#3608).
            if options.link {
                state.flexible_by_default(occurrence);
            }
            let joint = match &plan {
                Some(plan) => Some(super::mounts::attach_mount(
                    state, parent, occurrence, &frames, plan,
                )?),
                None => None,
            };
            // A mount shows as its joint (mitcad#6671).
            if joint.is_none() {
                state.record_inserted_copy(
                    position,
                    TimelineEntryKind::InsertComponent,
                    occurrence,
                );
            }
            let inserted = super::mounts::Inserted {
                component: made,
                occurrence,
                joint,
                frames,
                plan,
                moves: Vec::new(),
                broken: None,
                reused: false,
                others: Vec::new(),
            };
            Ok((step, inserted))
        })?;
        // The files of the copied linked views too are read from where they
        // were recorded while the design has no folder (mitcad#6487).
        let sources: Vec<String> = self.state.drawings[drawings_before..]
            .iter()
            .flat_map(|d| d.sheets.iter())
            .flat_map(|s| s.linked.iter())
            .map(|l| l.source.clone())
            .collect();
        for source in &sources {
            self.remember_link_folder(source, options.base.as_deref());
        }
        // Only the chosen parts of a copy stay (mitcad#4094), in the
        // insert's undo step.
        if let Some(copy) = &copied_map {
            let mut left_out = copy.kept.left_out;
            if let (Some(plan), Some(start)) = (&parts_copy, start) {
                let more = self.keep_copied_parts(plan, &inserted, copy, depth, &label, start)?;
                left_out = left_out.and(more);
            }
            if let Some(own) = &own {
                let from = single.map_or(ComponentUid::ROOT, |top| top.component);
                left_out = left_out.and(own.left_out_of(from, copy, &self.state.assembly));
            }
            self.link_messages.extend(left_out.lines());
        }
        // The parameters named otherwise here (mitcad#6566).
        self.link_messages.extend(parameter_lines);
        self.say_failures(inserted.component);
        Ok(inserted)
    }

    /// Copies another document's design (its root component with its
    /// features, parameters and components) into a new component placed in
    /// `parent` (an importer's structure: the `.iam` import copies each
    /// part, imported into a document of its own, once). The name is made
    /// unique; the active component stays.
    pub fn add_component_copy(
        &mut self,
        source: &Document<K>,
        name: Option<&str>,
        parent: ComponentUid,
        transform: Transform,
    ) -> Result<(ComponentUid, OccurrenceUid), ModelError> {
        self.add_component_copy_mapped(source, name, parent, transform)
            .map(|(made, occurrence, _)| (made, occurrence))
    }

    /// [`Document::add_component_copy`], also returning the copied
    /// occurrences and features, each of the source's with its copy (the
    /// `.iam` import compares the copies' light bulbs with the part's,
    /// mitcad#2709).
    pub fn add_component_copy_mapped(
        &mut self,
        source: &Document<K>,
        name: Option<&str>,
        parent: ComponentUid,
        transform: Transform,
    ) -> Result<(ComponentUid, OccurrenceUid, ComponentCopy), ModelError> {
        check_transform(&transform)?;
        self.state.editable(parent)?;
        let directory = source.source_directory();
        let own = source.unlinked();
        let source: &DocState = &own.state;
        let drawings_before = self.state.drawings.len();
        let folder = self.source_directory();
        self.apply(|state| {
            let name = name
                .filter(|n| !n.trim().is_empty())
                .map(|n| state.free_component_name(n));
            let made = state.assembly.create(name.as_deref(), None);
            let occurrence = state.assembly.place(made, parent, transform);
            let (_, copy) = state.copy_component_mapped(
                source,
                &[],
                made,
                None,
                CopySource::Document(directory.as_deref()),
            )?;
            state.record_linked_views(drawings_before, folder.as_deref());
            let label = format!("Copy into {}", state.assembly.name(made));
            Ok((label, (made, occurrence, copy)))
        })
    }

    /// Copies another document's design (its root component with its
    /// features, parameters and components) into `into`, an empty
    /// component of this document that is already placed (an importer's:
    /// the `.f3d` import fills the components standing for components of
    /// other documents from those documents' files, mitcad#196), and names
    /// it `name` (made unique). Returns the copied occurrences and
    /// features, each of the source's with its copy (a body of the source
    /// `F5.b0` is the copy's `F<copy of 5>.b0`). The active component stays.
    ///
    /// A feature whose inputs are the source's takes the source's result
    /// under its own names instead of being evaluated again (mitcad#6081,
    /// `recompute/copied.rs`), while the source has it (a design kept for
    /// its copies does, [`Document::keep_for_copies`]).
    pub fn fill_component_copy(
        &mut self,
        source: &Document<K>,
        into: ComponentUid,
        name: Option<&str>,
    ) -> Result<ComponentCopy, ModelError> {
        self.state.editable(into)?;
        if into.is_root() {
            return Err(invalid("the root component cannot be filled with a copy"));
        }
        if self.state.features.iter().any(|f| f.component == into)
            || self.state.assembly.children(into).next().is_some()
        {
            return Err(invalid(format!(
                "{} is not empty",
                self.state.assembly.name(into)
            )));
        }
        let directory = source.source_directory();
        let results = source.results_for_copies();
        let own = source.unlinked();
        let source: &DocState = &own.state;
        let drawings_before = self.state.drawings.len();
        let folder = self.source_directory();
        self.apply_taking(results, |state, maps| {
            if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
                let name = state.free_component_name(name);
                if let Some(c) = state.assembly.component_mut(into) {
                    c.name = name;
                }
            }
            let (_, copy) = state.copy_component_mapped(
                source,
                &[],
                into,
                None,
                CopySource::Document(directory.as_deref()),
            )?;
            state.record_linked_views(drawings_before, folder.as_deref());
            state.note_copied(source, into, &copy, maps);
            let label = format!("Copy into {}", state.assembly.name(into));
            Ok((label, ((), copy)))
        })
        .map(|((), copy)| copy)
    }

    /// The visible bodies of another design, placed in its coordinates,
    /// as base-feature bodies, with the design's mount frames
    /// (mitcad#525), from one evaluation.
    pub(super) fn design_parts(
        &self,
        source: &DocState,
        path: &str,
    ) -> Result<
        (
            Vec<crate::features::BaseBody>,
            Vec<super::mounts::SourceMount>,
        ),
        ModelError,
    > {
        let shapes = self.design_shapes_chosen(source, path, None, None)?;
        if shapes.bodies.is_empty() {
            return Err(invalid(format!("{path} has no bodies to show")));
        }
        let mut bodies = self.base_bodies(&shapes.bodies)?;
        super::wing_structures::mark_wings(&mut bodies, shapes.wings);
        Ok((bodies, shapes.mounts))
    }

    /// [`Document::design_parts`] with what the design gives each body
    /// (mitcad#1921: its material and appearance there, one per body, the
    /// images of its own appearances read through `origin`).
    pub(super) fn design_parts_looked(
        &self,
        source: &DocState,
        path: &str,
        origin: &CopySource<'_>,
    ) -> Result<LookedParts, ModelError> {
        let parts = self.design_parts_if_any(source, path, origin)?;
        if parts.0.is_empty() {
            return Err(invalid(format!("{path} has no bodies to show")));
        }
        Ok(parts)
    }

    /// [`Document::design_parts_looked`] of a design that may show no body
    /// (mitcad#6191: a link that holds none yet, read again); no bodies is
    /// not an error here.
    pub(super) fn design_parts_if_any(
        &self,
        source: &DocState,
        path: &str,
        origin: &CopySource<'_>,
    ) -> Result<LookedParts, ModelError> {
        let shapes = self.design_shapes_chosen(source, path, Some(origin), None)?;
        let mut bodies = self.base_bodies(&shapes.bodies)?;
        // Each records where its faces come from (mitcad#3643).
        super::linked_faces::give_sources(&mut bodies, shapes.sources);
        super::wing_structures::mark_wings(&mut bodies, shapes.wings);
        Ok((bodies, shapes.mounts, shapes.looks))
    }

    /// The visible bodies of another design as shapes placed in its
    /// coordinates, and its mount frames (mitcad#525).
    #[doc(hidden)]
    pub fn design_shapes(
        &self,
        source: &DocState,
        path: &str,
    ) -> Result<DesignShapes<K::Shape>, ModelError> {
        self.design_shapes_looked(source, path, None)
            .map(|(shapes, _)| shapes)
    }

    /// [`Document::design_shapes`], with what the design gives each body
    /// when `origin` is given (mitcad#1921), else none.
    pub(super) fn design_shapes_looked(
        &self,
        source: &DocState,
        path: &str,
        origin: Option<&CopySource<'_>>,
    ) -> Result<(DesignShapes<K::Shape>, Vec<SourceLook>), ModelError> {
        let shapes = self.design_shapes_chosen(source, path, origin, None)?;
        if shapes.bodies.is_empty() {
            return Err(invalid(format!("{path} has no bodies to show")));
        }
        Ok(((shapes.bodies, shapes.mounts), shapes.looks))
    }

    /// [`Document::design_shapes_looked`] of the chosen parts of the
    /// design only when `chosen` is given (mitcad#2130,
    /// `link_parts.rs`): each body with the part it comes from, and which
    /// parts the design still has. No bodies is not an error here.
    pub(super) fn design_shapes_chosen(
        &self,
        source: &DocState,
        path: &str,
        origin: Option<&CopySource<'_>>,
        chosen: Option<&[crate::assembly::LinkPart]>,
    ) -> Result<super::link_parts::ChosenShapes<K::Shape>, ModelError> {
        let kernel = &self.kernel;
        // A cancel (P7) stops this too.
        let result = self.recompute_linked(source, path)?;
        let mut mounts = super::mounts::evaluated_mounts(source, &result);
        super::mounts::measure_feet(kernel, source, &result, &mut mounts);
        let names = super::display_names(source, &result);
        // With the materials its Wing Structures give (mitcad#7196).
        let with_materials = super::wing_structures::with_materials(source, &result);
        let source: &DocState = &with_materials;
        // What its copies were made from, for their looks (mitcad#3623).
        let made = if origin.is_some() {
            super::made_from::made_from_map(&result)
        } else {
            std::collections::BTreeMap::new()
        };
        let a = source.placed_assembly(&result.placements);
        let placement = |o: OccurrenceUid| {
            result
                .placements
                .get(&o)
                .copied()
                .unwrap_or(Transform::IDENTITY)
        };
        let owned = |c: ComponentUid| result.bodies_of(c);
        let mut bodies = Vec::new();
        let mut looks = Vec::new();
        let mut part_of = Vec::new();
        // Where each body comes from, its faces by their names there
        // (mitcad#3643), for a link read with what the design gives it.
        let mut sources = Vec::new();
        // And its cosmetic threads (mitcad#6575).
        let threads = if origin.is_some() {
            self.design_threads(source, &result)
        } else {
            super::BodyThreads::default()
        };
        // And how the bodies with an accepted overlap lie (mitcad#7242).
        let accepted = source.overlap_bodies();
        let root_bodies = owned(ComponentUid::ROOT);
        // The root's bodies whose features failed (mitcad#7200): the design
        // has them still. One it hides brings nothing, as any hidden body.
        let unbuilt = if chosen.is_some() {
            super::unbuilt_bodies::unbuilt_root_bodies(source, &result)
        } else {
            BTreeMap::new()
        };
        let unbuilt_of = |p: &crate::assembly::LinkPart| {
            p.body
                .filter(|_| p.occurrence.is_empty())
                .and_then(|body| unbuilt.get(&body))
        };
        let found: Vec<bool> = chosen.map_or_else(Vec::new, |parts| {
            parts
                .iter()
                .map(|p| {
                    super::link_parts::part_in(&source.assembly, &root_bodies, p)
                        || unbuilt_of(p).is_some_and(|root| !root.shown)
                })
                .collect()
        });
        let failed: Vec<bool> = chosen.map_or_else(Vec::new, |parts| {
            parts
                .iter()
                .map(|p| unbuilt_of(p).is_some_and(|root| root.shown))
                .collect()
        });
        let part_names: Vec<String> = chosen.map_or_else(Vec::new, |parts| {
            parts
                .iter()
                .zip(&found)
                .map(|(p, found)| match (found, p.body, p.occurrence.last()) {
                    (false, _, _) => {
                        unbuilt_of(p).map_or_else(|| p.name.clone(), |root| root.name.clone())
                    }
                    (true, Some(body), _) => names
                        .get(&body)
                        .or_else(|| unbuilt_of(p).map(|root| &root.name))
                        .cloned()
                        .unwrap_or_default(),
                    (true, None, Some(o)) => source.assembly.occurrence_name(*o),
                    (true, None, None) => p.name.clone(),
                })
                .collect()
        });
        let mut whole_index = Vec::new();
        let mut wings = Vec::new();
        let mut at = Vec::new();
        let mut next_index = 0u32;
        for instance in a.instances(&placement, &owned) {
            let shown = source
                .body_attributes
                .get(&instance.body)
                .is_none_or(|b| b.visible);
            if !(instance.visible && shown) {
                continue;
            }
            let Some(shape) = result.bodies.get(&instance.body) else {
                continue;
            };
            // Its place among the bodies the whole design gives.
            let index = next_index;
            next_index += 1;
            // Only the chosen parts (mitcad#2130): the most particular one
            // it lies in.
            let part = match chosen {
                None => 0,
                Some(parts) => match super::link_parts::part_of(parts, &found, &instance) {
                    Some(part) => part,
                    None => continue,
                },
            };
            if let Some(origin) = origin {
                let made_at =
                    source.overlap_made_at(&result, &accepted, instance.body, &instance.transform);
                let mut look = super::linked_looks::whole_look(
                    kernel,
                    source,
                    &result,
                    &made,
                    &instance,
                    &shape.value,
                    origin,
                );
                look.made_at = made_at;
                looks.push(look);
                // Its faces' names there (mitcad#3643), the placement it
                // comes through telling two of one body apart.
                let mut linked = super::linked_faces::linked_source(
                    kernel,
                    instance.source_key(),
                    &shape.value,
                    // Its threads where it is placed (mitcad#6575).
                    &|names| threads.recorded(instance.body, &instance.transform, names),
                );
                if let Some(linked) = &mut linked {
                    linked.made_at = made_at;
                }
                sources.push(linked);
            }
            let shape = if instance.transform.is_identity() {
                shape.value.clone()
            } else {
                kernel
                    .transform_shape(&shape.value, &instance.transform, None)
                    .map_err(|e| invalid(format!("{path}: {e}")))?
            };
            bodies.push(ImportBody {
                name: names.get(&instance.body).cloned(),
                color: None,
                shape,
                face_colors: Vec::new(),
            });
            part_of.push(part);
            whole_index.push(index);
            wings.push(super::wing_structures::wing_mark(
                source,
                &result,
                instance.body,
                &instance.path,
            ));
            at.push((instance.path.clone(), instance.body));
        }
        // The root's bodies with their names (mitcad#4336: which chosen
        // parts a row still has, read once for any ticks).
        let root_bodies = root_bodies
            .iter()
            .map(|b| (*b, names.get(b).cloned().unwrap_or_default()))
            .collect();
        Ok(super::link_parts::ChosenShapes {
            bodies,
            mounts,
            looks,
            part_of,
            whole_index,
            found,
            failed,
            names: part_names,
            sources,
            wings,
            at,
            root_bodies,
        })
    }

    /// The design of a file to insert, its text and the file (mitcad#2695).
    fn read_file_to_insert(
        &self,
        path: &str,
        options: &InsertOptions,
    ) -> Result<(DocState, String, PathBuf), ModelError> {
        let resolved = std::path::absolute(resolve_path(path, options.base.as_deref()))
            .map_err(|e| invalid(format!("cannot resolve {path}: {e}")))?;
        let text = std::fs::read_to_string(&resolved)
            .map_err(|e| invalid(format!("cannot read {path}: {e}")))?;
        let (source, _) = crate::file::load_state_at(&text, &resolved)
            .map_err(|e| invalid(format!("{path}: {e}")))?;
        Ok((source, text, resolved))
    }

    /// The design of a file to insert and the name its component takes
    /// (mitcad#525: a mount placement's preview).
    pub(super) fn file_design(
        &self,
        path: &str,
        base: Option<&Path>,
    ) -> Result<(DocState, String), ModelError> {
        let resolved = std::path::absolute(resolve_path(path, base))
            .map_err(|e| invalid(format!("cannot resolve {path}: {e}")))?;
        let text = std::fs::read_to_string(&resolved)
            .map_err(|e| invalid(format!("cannot read {path}: {e}")))?;
        let (source, _) = crate::file::load_state_at(&text, &resolved)
            .map_err(|e| invalid(format!("{path}: {e}")))?;
        // As an insert links it (mitcad#7917).
        let name = DesignName::of(&source, path).base;
        Ok((source, name))
    }

    /// Reads linked components' files again and takes their bodies when a
    /// file has changed; `base` is the directory of the design file.
    /// Returns what happened, one line per link that changed or could not
    /// be read (a component whose file is missing keeps the bodies saved
    /// with the project). The linked designs are read as `update_link`
    /// reads them while the design is open (mitcad#1416, `link_updates.rs`).
    pub fn update_links(&mut self, base: Option<&Path>) -> Result<Vec<String>, ModelError> {
        Ok(self.update_links_done(base)?.messages)
    }

    /// [`Document::update_links`] with all it did (the `update_links`
    /// command's answer): the components that took their files again, the
    /// lines, the linked boards taken without a copper or silkscreen
    /// layer that could not be built (mitcad#3161), and what evaluating the
    /// linked designs took (mitcad#6131, `linked_results.rs`).
    pub fn update_links_done(&mut self, base: Option<&Path>) -> Result<LinksUpdated, ModelError> {
        // (What earlier reads did is not this one's.)
        self.take_linked_work();
        // The names a file without a record of them has (mitcad#7823).
        let unrecorded = self.state.unrecorded_names();
        let mut messages = Vec::new();
        // The linked files not read (mitcad#7827).
        let mut unread_files = Vec::new();
        let mut layers_left_out = Vec::new();
        // Those kept with their components (mitcad#2209), library parts
        // too (mitcad#2911).
        let mut trees = Vec::new();
        // Links saved before their components kept the purchased items of
        // their designs take them from their unchanged files (mitcad#2950).
        let mut facts = Vec::new();
        // The design policies linked components take (mitcad#6600).
        let mut policies = super::linked_policy::LinkedPolicies::new();
        // The names of relationships linked before they recorded them
        // (mitcad#7367).
        let mut names = self.options_library_feature_names(&mut messages);
        let mut updates = self.library_link_updates(
            &mut messages,
            &mut trees,
            &mut facts,
            &mut policies,
            &mut names,
        )?;
        // What the linked designs link in turn comes with them (mitcad#8206).
        let walk = super::link_rebuilds::LinkWalk::default();
        let mut sources = self.options_file_updates(
            base,
            &|_| true,
            Some(&walk),
            &mut messages,
            &mut unread_files,
            &mut policies,
        )?;
        // Library parts with options linked before their materials came
        // with them take them once (mitcad#1923), and those linked before
        // they took their designs' policies theirs (mitcad#6600).
        sources.extend(self.options_library_look_updates(&mut messages)?);
        policies.extend(self.options_library_policies(&mut messages)?);
        // The properties of linked designs that changed (mitcad#4504).
        let mut linked = Vec::new();
        // The user parameters skeleton designs give (mitcad#6566).
        let mut linked_parameters = Vec::new();
        updates.extend(self.file_link_updates(
            base,
            &|_| true,
            Some(&walk),
            &mut messages,
            &mut unread_files,
            &mut trees,
            &mut facts,
            &mut layers_left_out,
            &mut linked,
            &mut policies,
            &mut linked_parameters,
            &mut names,
        )?);
        let mut updated: Vec<ComponentUid> = Vec::new();
        let taken = sources
            .iter()
            .map(|s| s.component)
            .chain(updates.iter().map(|u| u.0))
            .chain(trees.iter().map(|t| t.component));
        for c in taken {
            if !updated.contains(&c) {
                updated.push(c);
            }
        }
        // Those whose sketches were read. A link that takes only its
        // design's user parameters, from an unchanged file (mitcad#6566),
        // is updated too, but its sketches' dimensions are still to be read
        // below.
        let sketches_read = updated.clone();
        for (c, _) in &linked_parameters {
            if !updated.contains(c) {
                updated.push(*c);
            }
        }
        // Those whose relationships are called otherwise now (mitcad#7367).
        let renamed = self.state.feature_names_changing(&names);
        for c in &renamed {
            if !updated.contains(c) {
                updated.push(*c);
            }
        }
        // Names that are as the designs have them are only recorded, which
        // leaves the design as saved.
        if renamed.is_empty() {
            self.state
                .take_linked_feature_names(std::mem::take(&mut names));
        }
        // Purchased items and flow data alone change no geometry: nothing
        // is computed for them.
        if !facts.is_empty() {
            self.state.take_facts(facts);
            self.state_changed();
        }
        // Part of opening the file: no undo step, but a new revision. The
        // new state is computed before it is taken.
        // Other names are computed too: what evaluation says has them.
        if !updates.is_empty()
            || !sources.is_empty()
            || !trees.is_empty()
            || !linked.is_empty()
            || !renamed.is_empty()
        {
            let mut state = self.state_to_edit();
            state.take_linked_feature_names(names);
            let known = super::linked_looks::part_sources(&self.result);
            super::component_options::apply_file_updates(&mut state, sources, &known)?;
            super::link_updates::apply_link_updates(&mut state, updates)?;
            messages.extend(super::link_tree::apply_tree_updates(&mut state, trees)?);
            walk.record(&mut state);
            state.take_linked_properties(linked);
            state.take_linked_policies(policies);
            // A file read again leaves its old source unused (mitcad#801).
            state.prune_library_sources(&self.state);
            // The references to the linked bodies' faces stay on their
            // faces (mitcad#3087), and what the joints on those that are gone
            // placed stays where it is (mitcad#7945).
            messages.extend(self.follow_linked_faces_holding(&mut state)?.messages);
            let mut result = self.compute(&state)?;
            // A design linked with options that was replaced by another
            // (mitcad#6305), as in an edit.
            if self.renumber_replaced_parts(&mut state, &result) {
                result = self.compute(&state)?;
            }
            // And what uses its faces stays on them (mitcad#7934).
            let followed = self.follow_opened_part_faces(&mut state, &result)?;
            if followed.renamed {
                result = self.compute(&state)?;
            }
            messages.extend(followed.messages);
            // Those linked with options by the names there now (mitcad#6286).
            state.follow_part_names(&mut result);
            self.state = state;
            self.state_changed();
            self.set_result(result);
            self.name_new_bodies();
        } else if !policies.is_empty() {
            // Policies alone change nothing evaluation reads (mitcad#6600).
            // Links that only record that they have their design's leave the
            // design as saved.
            let changes = !self.state.policies_changing(&policies).is_empty();
            self.state.take_linked_policies(policies);
            if changes {
                self.state_changed();
            }
        }
        // The skeletons' user parameters, and what uses them here
        // (mitcad#6566), after their geometry.
        messages.extend(self.take_linked_parameters_quietly(linked_parameters)?);
        // The parameters' names of the linked sketches' dimensions from the
        // files not read again (mitcad#5756): display data, no new revision.
        self.read_link_source_dimensions(base, &sketches_read);
        let mut done = LinksUpdated {
            updated,
            messages,
            layers_left_out,
            unread_files,
            work: self.take_linked_work(),
            names_replaced: self.state.names_replaced(&unrecorded),
            ..LinksUpdated::default()
        };
        walk.tell(&mut done);
        self.warnings.extend(done.messages.iter().cloned());
        Ok(done)
    }
}

/// Occurrences are placed by rotations and translations only.
pub(crate) fn check_transform(transform: &Transform) -> Result<(), ModelError> {
    if transform.is_finite() && is_rigid(transform) {
        Ok(())
    } else {
        Err(invalid(
            "an occurrence transform must be a rotation and a translation",
        ))
    }
}

#[doc(hidden)]
pub fn resolve_path(path: &str, base: Option<&Path>) -> PathBuf {
    let p = Path::new(path);
    match base {
        Some(base) if p.is_relative() => base.join(p),
        _ => p.to_path_buf(),
    }
}

/// What a linked component's file must be in (mitcad#929): the project of
/// the design in `base`, its folder when it is in no project.
#[doc(hidden)]
pub fn link_root(base: &Path) -> Option<PathBuf> {
    let base = normalized(&std::path::absolute(base).ok()?);
    // `find` looks from a file's folder upwards: a name in `base`.
    Some(match crate::Project::find(&base.join("design")) {
        Some(project) => normalized(project.root()),
        None => base,
    })
}

/// The file a saved link is followed to when a design opens (mitcad#929):
/// its path against the design's folder `base`, when it stays in the
/// design's project (or, for a design in no project, its folder). A link
/// elsewhere, an absolute path or a `..` that leaves the project, is not
/// followed, and nothing is read from it: the design file does not choose
/// which files outside its project the application opens. Without a
/// folder (a design not saved) no link is followed.
#[doc(hidden)]
pub fn followed_link(path: &str, base: Option<&Path>) -> Result<PathBuf, NotFollowed> {
    let base = base.ok_or(NotFollowed::NoFolder)?;
    let root = link_root(base).ok_or(NotFollowed::Outside)?;
    followed_within(path, base, &root)
}

/// [`followed_link`] with the [`link_root`] of `base` found already, for
/// many links of one design.
pub(super) fn followed_within(
    path: &str,
    base: &Path,
    root: &Path,
) -> Result<PathBuf, NotFollowed> {
    let joined = std::path::absolute(base.join(path)).map_err(|_| NotFollowed::Outside)?;
    let target = normalized(&joined);
    if target != root && target.starts_with(root) {
        Ok(target)
    } else {
        Err(NotFollowed::Outside)
    }
}

/// The absolute path of the file a link names, followed or not (mitcad#7827:
/// shown to the user, never read); None for a relative path without the
/// design's folder.
pub(super) fn named_file(path: &str, base: Option<&Path>) -> Option<PathBuf> {
    if base.is_none() && Path::new(path).is_relative() {
        return None;
    }
    let file = std::path::absolute(resolve_path(path, base)).ok()?;
    Some(normalized(&file))
}

/// Why a link is not followed (mitcad#929), said in words with the way out
/// (mitcad#1719): no path, no id, only the component's name
/// (`docs/ui-conventions.md`, "What a message says").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[doc(hidden)]
pub enum NotFollowed {
    /// The file is outside the design's project (or, for a design in no
    /// project, outside its folder).
    Outside,
    /// The design has no folder yet: it was never saved.
    NoFolder,
}

impl NotFollowed {
    /// The `links` query's `problem`.
    #[doc(hidden)]
    pub fn problem(self) -> String {
        match self {
            Self::Outside => "the file is outside the project, so the link is not followed; to \
                              follow it, move the file into the project, or make the folder \
                              that holds both a project (File › New Project…), then \
                              Update Link"
                .to_owned(),
            Self::NoFolder => "the design is not saved yet, so the link is not followed; save \
                               the design, then Update Link"
                .to_owned(),
        }
    }

    /// The line of `update_links` and `update_link` for the component
    /// `name`, which keeps the bodies saved with the project.
    pub(super) fn kept_bodies(self, name: &str) -> String {
        match self {
            Self::Outside => format!(
                "{name}: the file is outside the project, so the link is not followed and it \
                 keeps the bodies saved with the project; to follow it, move the file into the \
                 project, or make the folder that holds both a project (File › New \
                 Project…), then Update Link"
            ),
            Self::NoFolder => format!(
                "{name}: the design is not saved yet, so the link is not followed and it keeps \
                 the bodies saved with the design; save the design, then Update Link"
            ),
        }
    }

    /// The line for a component linked with options (mitcad#801), which
    /// keeps the design saved with the project.
    pub(super) fn kept_design(self, name: &str) -> String {
        match self {
            Self::Outside => format!(
                "{name}: the file is outside the project, so the link is not followed and it \
                 keeps the design saved with the project; to follow it, move the file into the \
                 project, or make the folder that holds both a project (File › New \
                 Project…), then Update Link"
            ),
            Self::NoFolder => format!(
                "{name}: the design is not saved yet, so the link is not followed and it keeps \
                 the design saved with it; save the design, then Update Link"
            ),
        }
    }
}

/// The path a new link records (mitcad#929): relative to the design's
/// folder when the file is in the design's project, so that the link is
/// followed when the design opens again (also on another computer, or
/// with the project moved); otherwise the path as given.
#[doc(hidden)]
pub fn recorded_link_path(path: &str, resolved: &Path, base: Option<&Path>) -> String {
    let Some(base) = base else {
        return path.to_owned();
    };
    let (Some(root), Ok(folder)) = (link_root(base), std::path::absolute(base)) else {
        return path.to_owned();
    };
    let target = normalized(resolved);
    if !target.starts_with(&root) {
        return path.to_owned();
    }
    relative_path(&target, &normalized(&folder)).unwrap_or_else(|| path.to_owned())
}

/// `target` relative to the folder `from`, with `/` between the names;
/// None when they share no root.
#[doc(hidden)]
pub fn relative_path(target: &Path, from: &Path) -> Option<String> {
    use std::path::Component;
    let target: Vec<Component> = target.components().collect();
    let from: Vec<Component> = from.components().collect();
    let common = target.iter().zip(&from).take_while(|(a, b)| a == b).count();
    if common == 0 || common == target.len() {
        return None;
    }
    let mut names = vec!["..".to_owned(); from.len() - common];
    for c in &target[common..] {
        match c {
            Component::Normal(name) => names.push(name.to_str()?.to_owned()),
            _ => return None,
        }
    }
    Some(names.join("/"))
}

/// A path without `.` and `..` (taken away lexically, without reading the
/// file system; `..` at the root stays at the root).
#[doc(hidden)]
pub fn normalized(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in path.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => match out.components().next_back() {
                Some(Component::Normal(_)) => {
                    out.pop();
                }
                Some(Component::ParentDir) | None => out.push(".."),
                Some(_) => {}
            },
            other => out.push(other.as_os_str()),
        }
    }
    out
}

/// The file name of a path, for labels.
pub(super) fn file_label(path: &str) -> String {
    Path::new(path)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(path)
        .to_owned()
}

/// FNV-1a of the text, to tell whether a linked file changed; a design
/// file's: [`design_digest`].
pub(super) fn digest(text: &str) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for byte in text.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{hash:016x}")
}

/// Whether a body name is a generated one, `Body<n>` (mitcad#291).
#[doc(hidden)]
pub fn is_default_body_name(name: &str) -> bool {
    name.strip_prefix("Body")
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The visible bodies of another design as shapes in its coordinates, and its
/// mount frames (`design_shapes`, mitcad#525).
#[doc(hidden)]
pub type DesignShapes<S> = (Vec<ImportBody<S>>, Vec<super::mounts::SourceMount>);

/// A linked design's bodies as base-feature bodies, its mount frames and
/// what it gives each body (`design_parts_looked`, mitcad#1921).
pub(super) type LookedParts = (
    Vec<crate::features::BaseBody>,
    Vec<super::mounts::SourceMount>,
    Vec<SourceLook>,
);
