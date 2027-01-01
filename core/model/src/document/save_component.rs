// SPDX-License-Identifier: MIT
//! Save Component as Design (mitcad#1057): a component written as a design
//! file of its own, its definition the new design's root: its features
//! and timeline, sketches, construction geometry, the parameters its
//! expressions use, the components placed in it (linked and library
//! components inside it stay linked), its materials, appearances, property
//! sets and design policy. The copy is the one Insert Component's unlinked
//! insert makes the other way round (`copy.rs`).
//!
//! What it refers to outside itself cannot go with it. Each such
//! reference is frozen at its current geometry first, on a copy of this
//! design's state, so that the copy is self-contained:
//!
//! - a sketch on another component's face or plane lies on that plane as
//!   a fixed frame; a projection of another component's geometry keeps its
//!   curves where they are now, unlinked (as Clean Up Stale Projections
//!   unlinks one);
//! - construction geometry on other components' geometry becomes fixed
//!   geometry where it is now;
//! - a 3D sketch's plane and kept projections as a planar sketch's; its
//!   points attached outside are fixed where they are and its reference
//!   curves of outside geometry become kept curves in the component
//!   (mitcad#6459, `spatial_links.rs`);
//! - a reference of other components' faces or edges keeps its shape, as
//!   Detach from Source does (mitcad#6459);
//! - bodies of other components that a feature reads (a combine's tools,
//!   an extrusion's or revolution's objects, a sweep's path and guides, a
//!   split's tools, a derive's bodies, a seat's shaft, a weld's parts, the
//!   faces a 3D sketch's points lie on, the bodies moved in by a body
//!   transfer) become hidden copies of those bodies as they are
//!   now, in a base feature of the component before the feature; the
//!   references to their faces, edges and vertices follow the copies;
//! - bodies another component's feature made in it (a new-component
//!   operation, Create Components from Bodies) become a base feature of
//!   its own, as those bodies are now;
//! - a move's points and axes and a point pattern's points picked on
//!   other components (mitcad#1069) become fixed points and axes where
//!   the feature last found them, in its component's coordinates; a
//!   Move/Copy frame's (mitcad#3432) only where they are outside, its
//!   references inside staying parametric (mitcad#3450), the frame fixed
//!   whole when nothing of it is inside;
//! - the appearances and filament materials of the frozen faces, and what
//!   else the component's bodies keep by the names of such faces, go by
//!   the copies' names of them (mitcad#7676, `frozen_faces.rs`);
//! - a hub's Shaft Spline that mates another component's (mitcad#6486)
//!   takes the mate's standard, sizes and angle as its own values
//!   (`spline_mate.rs`), and so does its keyway (mitcad#6886);
//! - an assembly cut of other components drops those targets, and joints
//!   of other components to it stay in this design.
//!
//! The command lists them ([`CutReference`]); this design does not change.
//! With `replace`, the component in this design then becomes a linked
//! component of the saved file in one undo step: its features and the
//! components only it holds go, a base feature holds the bodies it shows,
//! and what refers to its bodies from outside (joints, links) follows the
//! base feature's faces, keeping its occurrences, their placements,
//! joints and grounding. Its mount frames become joint origins on fixed
//! planes, as those of an inserted link (mitcad#7193). The faces that show
//! an appearance other than their body's keep it, with the filament
//! materials some have, and the base feature records both as given by the
//! file, so that they follow the file when the link is read again
//! (mitcad#7681, mitcad#7687, `linked_looks.rs`).
//!
//! Purchased items (mitcad#2950): the component's own (those of the
//! design it was inserted from without options, or those its options
//! give) become the new design's items, written with their values; the
//! components placed in it keep theirs. Replaced by the link, the
//! component lists the new design's every item, as a design linked as one
//! base feature does.

use std::cell::OnceCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::Arc;

use serde_json::Value;

use super::components::{file_label, recorded_link_path, resolve_path};
use super::copy::{CopySource, copy_geometry, remap_reference};
use super::design_digest::design_digest;
use super::frozen_faces::{TakenRenames, copied_faces};
use super::given_facts::GivenFacts;
use super::linked_looks::{linked_face, linked_faces, source_print_down};
use super::made_names::MadeNames;
use super::mounts::SourceMount;
use super::taken_in::TakenBody;
use super::{
    Annotation, BodyAttributes, ComponentCopy, DocState, Document, ModelError, PrintDown, invalid,
};
use crate::assembly::{Assembly, EnvelopeFrame, ExternalLink, LinkNaming, inverse};
use crate::datum::Datum;
use crate::def_json::{self, PARAM, Place};
use crate::exchange::ImportBody;
use crate::features::construction::{AxisDefinition, PlaneDefinition, PointDefinition};
use crate::features::cut_walls::{FaceFinder, OwnNames};
use crate::features::feature_links::{LinkKey, LinkPlaceMut};
use crate::features::geom_ref::GeomRef;
use crate::features::kept_faces::parsed;
use crate::features::moves::{MotionBasis, MoveFrame, MoveSpec};
use crate::features::split_for_bed::face_down;
use crate::features::{
    BaseDef, FeatureDef, FeatureEntry, FrameDef, OccurrencePath, PatternObjects, RemoveBodyDef,
    SketchPlane,
};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::links::{OccurrenceLink, OccurrenceLinkExt};
use crate::parameters::ParamId;
use crate::topo::{EdgeName, FaceName, REPLACED_ROLE, RoleKey, TopoName, VertexName};
use crate::transform::Transform;

/// What a reference to geometry outside the saved component is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CutKind {
    /// A sketch lies on another component's face or plane.
    SketchPlane,
    /// A sketch projects another component's geometry.
    Projection,
    /// Construction geometry on another component's geometry.
    Construction,
    /// A feature reads a body of another component.
    Body,
    /// A feature of another component made bodies in it.
    MadeBodies,
    /// An assembly cut of another component.
    CutTarget,
    /// A joint (or rigid group, motion link, assembly constraint) of
    /// another component that joins it.
    Joint,
    /// A move's or a point pattern's point picked on another component
    /// (mitcad#1069).
    Point,
    /// A move's axis picked on another component (mitcad#1069).
    Axis,
    /// A feature takes the profiles of a sketch of another component
    /// (mitcad#3553, mitcad#3585).
    Profile,
    /// A Pipe, a Sweep or a Loft runs along a curve of another component
    /// (mitcad#5438).
    Path,
    /// A hub's Shaft Spline mates with the spline of a shaft in another
    /// component (mitcad#6486), or its keyway with the shaft's
    /// (mitcad#6886).
    Mate,
}

impl CutKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::SketchPlane => "sketch_plane",
            Self::Projection => "projection",
            Self::Construction => "construction",
            Self::Body => "body",
            Self::MadeBodies => "made_bodies",
            Self::CutTarget => "cut_target",
            Self::Joint => "joint",
            Self::Point => "point",
            Self::Axis => "axis",
            Self::Profile => "profile",
            Self::Path => "path",
            Self::Mate => "mate",
        }
    }
}

/// A reference of the saved component to something outside it, which a
/// design of its own cannot carry (mitcad#1057).
#[derive(Debug, Clone, PartialEq)]
pub struct CutReference {
    /// The feature that refers to it: one of the component's, or, for made
    /// bodies and joints, one outside it.
    pub feature: FeatureUid,
    pub feature_name: String,
    pub kind: CutKind,
    /// What it refers to: an occurrence path's name (`Plate:1`), or the
    /// component a feature outside it is in.
    pub target: String,
    /// Frozen at its current geometry in the new design; false: left out.
    pub frozen: bool,
    /// Why it is left out, in words, where that is known (mitcad#5456: a
    /// path whose curves have no result).
    pub reason: Option<String>,
}

impl CutReference {
    /// One line for the user: what refers to what, and what the new
    /// design does with it.
    pub fn message(&self) -> String {
        let name = &self.feature_name;
        let target = &self.target;
        let done = if self.frozen {
            "frozen at its current geometry"
        } else {
            "left out"
        };
        let line = match self.kind {
            CutKind::SketchPlane => format!("{name}: its plane on {target}, {done}"),
            CutKind::Projection => format!("{name}: its projection of {target}, {done}"),
            CutKind::Construction => format!("{name}: its geometry on {target}, {done}"),
            CutKind::Body => format!("{name}: a body of {target}, {done}"),
            CutKind::MadeBodies => format!("{name} in {target}: the bodies it made, {done}"),
            CutKind::CutTarget => format!("{name}: its cut of {target}, {done}"),
            CutKind::Joint => format!("{name}: its joint to {target}, {done}"),
            CutKind::Point => format!("{name}: its point on {target}, {done}"),
            CutKind::Axis => format!("{name}: its axis on {target}, {done}"),
            CutKind::Profile => format!("{name}: its profiles of {target}, {done}"),
            CutKind::Path => format!("{name}: its path along {target}, {done}"),
            CutKind::Mate => format!("{name}: its mate in {target}, {done}"),
        };
        // Why it is left out (mitcad#5456).
        match &self.reason {
            Some(reason) if !self.frozen => format!("{line}: {reason}"),
            _ => line,
        }
    }
}

/// Options of [`Document::save_component_as_design`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SaveComponentOptions {
    /// The component in this design becomes a linked component of the
    /// saved file, in one undo step.
    pub replace: bool,
    /// The folder of this design's file: relative link paths are relative
    /// to it. The folder it was read from or saved to when None.
    pub base: Option<PathBuf>,
}

/// What [`Document::save_component_as_design`] did.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedComponent {
    /// The design file written.
    pub path: PathBuf,
    /// The references to things outside the component, frozen or left out.
    pub references: Vec<CutReference>,
    /// With `replace`: the link's path as this design records it.
    pub link: Option<String>,
}

/// The new design's state and what it could not carry.
struct ComponentDesign {
    state: DocState,
    references: Vec<CutReference>,
}

/// A body of the saved component as its linked component shows it: in
/// the component's coordinates, with the names of its faces.
struct LinkedBody<S> {
    body: BodyUid,
    /// The occurrences below the component that place it.
    below: Vec<OccurrenceUid>,
    /// The material and the appearance that the new file gives it: its own
    /// (`Document::own_looks`, mitcad#7688), else those of a component
    /// inside the saved one (`Document::default_looks`, mitcad#7694).
    given: (Option<String>, Option<String>),
    name: String,
    shape: S,
    faces: Vec<Vec<String>>,
    attributes: BodyAttributes,
    /// The appearances its faces show other than its own, by the face's
    /// place among its faces (mitcad#7681).
    looks: BTreeMap<u32, String>,
    /// The filament materials that some of those faces have (mitcad#7687).
    materials: BTreeMap<u32, String>,
    /// Its print appearance (mitcad#6169), without the names of its faces.
    print: Option<super::PlacedPrintAppearance>,
}

/// A body to freeze into a base feature ([`Document::freeze_bodies`]).
struct FrozenShape<S> {
    body: BodyUid,
    /// As it is after the timeline's first `after` features, moved by `by`.
    shape: S,
    after: usize,
    by: Transform,
    name: String,
}

impl<K: Kernel> Document<K> {
    /// The references of a component to geometry outside it that Save
    /// Component as Design freezes or leaves out (mitcad#1057), for the
    /// dialog to list before saving. Nothing changes. Refused for the root,
    /// a linked component and a library component, and for a component
    /// whose features name occurrences outside it in a way that cannot be
    /// frozen (its own joints, bound lengths or patterns of occurrences
    /// outside it).
    pub fn component_design_references(
        &self,
        component: ComponentUid,
    ) -> Result<Vec<CutReference>, ModelError> {
        Ok(self.component_design(component, None, None)?.references)
    }

    /// Save Component as Design (mitcad#1057): writes the component as a
    /// design file of its own at `path` (single file, version 2), its
    /// definition the new design's root, with what it refers to outside
    /// itself frozen at its current geometry ([`CutReference`]). This
    /// design does not change, unless `options.replace`: then the component
    /// becomes a linked component of the new file, keeping its occurrences,
    /// their placements, joints and grounding, in one undo step.
    pub fn save_component_as_design(
        &mut self,
        component: ComponentUid,
        path: &Path,
        options: &SaveComponentOptions,
    ) -> Result<SavedComponent, ModelError> {
        let absolute = std::path::absolute(path)
            .map_err(|e| invalid(format!("cannot resolve {}: {e}", path.display())))?;
        // Relative link paths are relative to the folder the command gives,
        // else to the one this design was read from: the same folder for
        // the links inside the component as for the replace link.
        let base = options.base.clone().or_else(|| self.source_directory());
        let design = self.component_design(component, absolute.parent(), base.as_deref())?;
        let linked = if options.replace {
            Some(self.link_plan(component)?)
        } else {
            None
        };
        let text = crate::file::single_file(&design.state);
        // Replaced by the link, it lists the new design's every purchased
        // item, as reading the file again would give them (mitcad#2950).
        // So with its flow data (mitcad#7193).
        let given = if linked.is_some() {
            design.state.whole_facts()
        } else {
            GivenFacts::default()
        };
        // And its mount frames, which its flow data name (mitcad#7193).
        let mounts = if linked.is_some() {
            self.mounts_for_link(component)
        } else {
            Vec::new()
        };
        crate::file::write_atomically(&absolute, text.as_bytes())
            .map_err(|e| invalid(format!("cannot write {}: {e}", absolute.display())))?;
        let mut saved = SavedComponent {
            path: absolute.clone(),
            references: design.references,
            link: None,
        };
        if let Some(bodies) = linked {
            let shown = absolute.to_string_lossy().into_owned();
            let recorded = recorded_link_path(&shown, &absolute, base.as_deref());
            let link = ExternalLink {
                path: recorded.clone(),
                digest: design_digest(&text),
                feature: FeatureUid(0),
                envelope: None,
                frames: Vec::new(),
                // The bodies keep their materials: they are the file's.
                looks: true,
                grain: true,
                given: Vec::new(),
                parts: None,
                unlinked: Vec::new(),
                tree: None,
                board: None,
                references: None,
                // The new design has the component's policy (mitcad#6600).
                policy: true,
                overlaps: design.state.overlaps_for_links(),
                // And its mass overrides (mitcad#8185).
                masses: self.masses_to_link(&design.state, &recorded, true)?,
                // The component's features that fail stay behind in the new
                // design (mitcad#7658).
                failures: self.failures_in(component),
                // It keeps the name it has in this design (mitcad#7917).
                naming: Some(LinkNaming::Own),
            };
            self.replace_with_link(component, link, bodies, given, &mounts)?;
            saved.link = Some(recorded);
        }
        Ok(saved)
    }

    /// The features of the component and of those in it that fail now and
    /// leave something out of what it shows, as reading its own design again
    /// would name them.
    fn failures_in(&self, component: ComponentUid) -> Vec<crate::source_failures::SourceFailure> {
        let inside = subtree(&self.state.assembly, component);
        crate::source_failures::failed_features(&self.state, &self.result)
            .into_iter()
            .filter(|failed| inside.contains(&failed.component))
            .map(|failed| failed.failure)
            .collect()
    }

    fn check_savable(&self, component: ComponentUid) -> Result<(), ModelError> {
        if component.is_root() {
            return Err(invalid(
                "the root component is the design itself: save the design with Save As",
            ));
        }
        let def = self
            .state
            .assembly
            .component(component)
            .ok_or_else(|| invalid(format!("no component {component}")))?;
        if let Some(link) = &def.link {
            return Err(invalid(format!(
                "{} is linked from {}, a design of its own already",
                def.name, link.path
            )));
        }
        if def.library.is_some() {
            return Err(invalid(format!("{} is a library component", def.name)));
        }
        Ok(())
    }

    /// The new design of a component: a copy of its definition as the
    /// root of an empty design, after what it refers to outside itself
    /// was frozen on a copy of this design's state. `folder` is where the
    /// new file goes (the links of linked components inside it are
    /// recorded relative to it); `base` is this design's folder, which the
    /// links it records are relative to (the folder it was read from when
    /// None).
    fn component_design(
        &self,
        component: ComponentUid,
        folder: Option<&Path>,
        base: Option<&Path>,
    ) -> Result<ComponentDesign, ModelError> {
        self.check_savable(component)?;
        let a = &self.state.assembly;
        let name = a.name(component);
        let path = crate::links::first_path(a, component, None).map_err(invalid)?;
        let inside = subtree(a, component);
        let mut frozen = self.state.clone();
        // A component of a linked design leaves the link that gives it and
        // what is in it their masses (mitcad#8185).
        frozen.own_link_masses(|from| !inside.contains(&from), &|body| {
            Some(self.overlap_base(body))
        });
        let mut references = Vec::new();
        self.freeze_outside(&mut frozen, component, &path, &inside, &mut references)?;
        let left = unfreezable(&frozen, &path, &inside, &references);
        if !left.is_empty() {
            return Err(invalid(format!(
                "{name} cannot be saved as a design: {}; edit them to refer to geometry inside \
                 it first",
                left.join("; ")
            )));
        }
        self.joint_references(component, &inside, &mut references);
        let mut design = DocState::default();
        design
            .parameters
            .set_context(self.state.parameters.context())
            .map_err(|e| invalid(e.to_string()))?;
        // The library parts BUILD placed (mitcad#375) that a library or
        // derived component inside it may read.
        design.library_sources = self.state.library_sources.clone();
        let directory = base
            .map(Path::to_path_buf)
            .or_else(|| self.source_directory());
        let (_, copy) = design
            .copy_component_mapped(
                &frozen,
                &path,
                ComponentUid::ROOT,
                None,
                CopySource::Document(directory.as_deref()),
            )
            .map_err(|e| invalid(format!("cannot save {name} as a design: {e}")))?;
        keep_names(&mut design, &frozen, &copy);
        // The bodies keep their names, and with them their attributes in
        // the file, which keeps a body's material, appearance and
        // visibility only with its name (mitcad#1150: a hidden copy came
        // back shown); the frozen copies' as `freeze_bodies` named them.
        let mut names = super::display_names(&self.state, &self.result);
        names.extend(frozen.body_names.iter().map(|(b, n)| (*b, n.clone())));
        keep_body_names(&mut design, &names, &copy);
        keep_links(&mut design, &frozen, &copy, directory.as_deref(), folder)?;
        name_linked_views(&mut design, &copy);
        design.record_linked_views(0, folder);
        design
            .assembly
            .set_policy(ComponentUid::ROOT, a.policy(component));
        // Its purchased items, as the new design's own, written with their
        // values (mitcad#2950).
        design.purchased_items =
            super::purchased_items::rows_as_items(&self.state.purchased_rows_of(component));
        // Its flow data as written came with the copy; those its options
        // gave it come with their values (mitcad#7193).
        if design.flow.root.is_none() {
            design.flow.root = self.state.given_flow_of(component);
        }
        // Its driver data likewise (mitcad#7998).
        if design.drivers.root.is_none() {
            design.drivers.root = self.state.given_driver_of(component);
        }
        Ok(ComponentDesign {
            state: design,
            references,
        })
    }

    /// Freezes, in `state` (a copy of this design's), what the features of
    /// the component and the components inside it (`inside`, seen at
    /// `path`) refer to outside them, and lists it in `references`.
    fn freeze_outside(
        &self,
        state: &mut DocState,
        component: ComponentUid,
        path: &[OccurrenceUid],
        inside: &BTreeSet<ComponentUid>,
        references: &mut Vec<CutReference>,
    ) -> Result<(), ModelError> {
        let is_outside = |p: &[OccurrenceUid]| !p.starts_with(path);
        self.freeze_scoped(state, Some(component), &is_outside, inside, references)
    }

    /// [`Document::freeze_outside`] with what is outside given by
    /// `is_outside` (an occurrence path from the root): Save Component as
    /// Design's subtree, or the assembly around a design edited in place
    /// (mitcad#2321, `edit_in_place.rs`). `made_in`: the component whose
    /// bodies made by features of other components are frozen too.
    pub(super) fn freeze_scoped(
        &self,
        state: &mut DocState,
        made_in: Option<ComponentUid>,
        is_outside: &dyn Fn(&[OccurrenceUid]) -> bool,
        inside: &BTreeSet<ComponentUid>,
        references: &mut Vec<CutReference>,
    ) -> Result<(), ModelError> {
        self.freeze_features(state, made_in, is_outside, inside, None, references)
    }

    /// [`Document::freeze_scoped`] of one feature only (`only`), or of
    /// every feature of the components `inside`: Freeze in Place of a
    /// construction plane, axis or point (mitcad#3657,
    /// `assembly_policy.rs`).
    #[doc(hidden)]
    pub fn freeze_features(
        &self,
        state: &mut DocState,
        made_in: Option<ComponentUid>,
        is_outside: &dyn Fn(&[OccurrenceUid]) -> bool,
        inside: &BTreeSet<ComponentUid>,
        only: Option<FeatureUid>,
        references: &mut Vec<CutReference>,
    ) -> Result<(), ModelError> {
        let a = &self.state.assembly;
        let outside = |link: &OccurrenceLink| is_outside(&link.source.0);
        let uids: Vec<FeatureUid> = self.state.features[..self.state.marker]
            .iter()
            .filter(|f| inside.contains(&f.component))
            .filter(|f| only.is_none_or(|uid| uid == f.uid))
            .map(|f| f.uid)
            .collect();
        // What the attributes of the component's bodies follow (mitcad#7676).
        let mut taken = TakenRenames::default();
        // Bodies a feature of another component made in it, or in a component
        // inside it (mitcad#7796), come first.
        if let Some(component) = made_in {
            let below = inside.iter().copied().filter(|c| *c != component);
            let mut frozen = Vec::new();
            for made in std::iter::once(component).chain(below) {
                frozen.extend(self.freeze_made_bodies(state, made, inside, &uids, references)?);
            }
            for (_, made) in &frozen {
                taken.show(made);
                taken.take(None, made);
            }
            // What stands before such a feature names the bodies where they
            // were. (All renames together: two bodies may have a face of one
            // name.)
            for uid in &uids {
                let at = self.state.position(*uid);
                let mut renames = Renames::default();
                for (maker, made) in &frozen {
                    if at > Some(*maker) {
                        renames.merge(made);
                    }
                }
                if !renames.is_empty() {
                    renames.apply(state, &[*uid])?;
                }
            }
        }
        // The hidden copies made so far: a body read again as it was (the
        // same link, the same feature's result) takes the same copy, so
        // that two features reading one body leave one copy (mitcad#1150).
        let mut copies: Vec<(FrozenKey, Renames)> = Vec::new();
        // And the copies of sketches whose profiles they take (mitcad#3585).
        let mut copied = super::profile_links::SketchCopies::new();
        for (i, uid) in uids.iter().enumerate() {
            let Some(position) = state.position(*uid) else {
                continue;
            };
            let entry = (*state.features[position]).clone();
            let mut def = entry.def.clone();
            // A body transfer from outside: its bodies frozen, the transfer
            // gone; a fixed conversion of its own instead of the links'.
            let (bodies, transfer) = take_outside_bodies(&mut def, &outside);
            // The second of two copies of one component welded together
            // (mitcad#7511), the last of `bodies`: its body has the first
            // one's name, so that it is named by itself, not by a rename.
            let twin = match &entry.def {
                FeatureDef::Weld(weld)
                    if weld.other == weld.body
                        && !weld.one_part()
                        && weld.other_link.as_ref().is_some_and(outside) =>
                {
                    bodies.len().checked_sub(1)
                }
                _ => None,
            };
            match &mut def {
                FeatureDef::Sketch(sketch) => {
                    let output = self.sketch_output(*uid);
                    if let Some(link) = sketch.plane_link.clone().filter(|l| outside(l)) {
                        let frozen = match output {
                            Some(output) => {
                                // The plane's frame with the sketch's own,
                                // before its placement on the plane.
                                let frame = &output.base;
                                sketch.plane = SketchPlane::Xy;
                                sketch.plane_link = None;
                                // The frame lies at the origin chosen on
                                // the plane already (mitcad#6661).
                                sketch.origin = None;
                                sketch.frame = Some(Box::new(FrameDef {
                                    origin: frame.origin,
                                    x_axis: frame.x_axis,
                                    y_axis: frame.y_axis,
                                }));
                                true
                            }
                            None => false,
                        };
                        note(
                            references,
                            &entry,
                            CutKind::SketchPlane,
                            a.path_name(&link.source.0),
                            frozen,
                        );
                    }
                    let cut: Vec<usize> = sketch
                        .projections
                        .iter()
                        .enumerate()
                        .filter(|(_, p)| p.link.as_ref().is_some_and(outside))
                        .map(|(k, _)| k)
                        .collect();
                    if !cut.is_empty() {
                        // Where their sources are now, then unlinked: the
                        // curves stay as fixed references.
                        let moved = output
                            .and_then(|o| crate::sketch::project::with_moved(&*sketch, &o.moved));
                        if let Some(moved) = moved {
                            *sketch = moved;
                        }
                        let mut targets = Vec::with_capacity(cut.len());
                        for k in cut.into_iter().rev() {
                            let projection = sketch.projections.remove(k);
                            targets.push(
                                projection
                                    .link
                                    .as_ref()
                                    .map_or_else(String::new, |l| a.path_name(&l.source.0)),
                            );
                        }
                        for target in targets.into_iter().rev() {
                            note(references, &entry, CutKind::Projection, target, true);
                        }
                    }
                }
                FeatureDef::ConstructionPlane(plane) => {
                    let link = plane
                        .links
                        .values()
                        .chain(plane.datum_links.values())
                        .chain(plane.origin_links.values())
                        .find(|l| outside(l))
                        .cloned();
                    if let Some(link) = link {
                        let frozen = match self.datum(*uid) {
                            Some(Datum::Plane(p)) => {
                                plane.definition = PlaneDefinition::Fixed {
                                    origin: p.origin,
                                    x_axis: p.x_axis,
                                    y_axis: p.y_axis,
                                };
                                plane.flip = false;
                                plane.links.clear();
                                plane.datum_links.clear();
                                plane.origin_links.clear();
                                true
                            }
                            _ => false,
                        };
                        note(
                            references,
                            &entry,
                            CutKind::Construction,
                            a.path_name(&link.source.0),
                            frozen,
                        );
                    }
                }
                FeatureDef::ConstructionAxis(axis) => {
                    let link = axis
                        .links
                        .values()
                        .chain(axis.datum_links.values())
                        .find(|l| outside(l))
                        .cloned();
                    if let Some(link) = link {
                        let frozen = match self.datum(*uid) {
                            Some(Datum::Axis(x)) => {
                                axis.definition = AxisDefinition::Fixed {
                                    origin: x.origin,
                                    direction: x.direction,
                                };
                                axis.flip = false;
                                axis.links.clear();
                                axis.datum_links.clear();
                                true
                            }
                            _ => false,
                        };
                        note(
                            references,
                            &entry,
                            CutKind::Construction,
                            a.path_name(&link.source.0),
                            frozen,
                        );
                    }
                }
                FeatureDef::ConstructionPoint(point) => {
                    let link = point
                        .links
                        .values()
                        .chain(point.datum_links.values())
                        .find(|l| outside(l))
                        .cloned();
                    if let Some(link) = link {
                        let frozen = match self.datum(*uid) {
                            Some(Datum::Point(p)) => {
                                point.definition = PointDefinition::Fixed { point: p.point };
                                point.links.clear();
                                point.datum_links.clear();
                                true
                            }
                            _ => false,
                        };
                        note(
                            references,
                            &entry,
                            CutKind::Construction,
                            a.path_name(&link.source.0),
                            frozen,
                        );
                    }
                }
                // A Flex item's nodes on geometry outside (mitcad#1713):
                // free nodes where they are.
                FeatureDef::Flex(flex) => {
                    let link = flex
                        .links
                        .values()
                        .chain(flex.datum_links.values())
                        .find(|l| outside(l))
                        .cloned();
                    if let Some(link) = link {
                        let gone: BTreeSet<FeatureUid> = flex
                            .links
                            .iter()
                            .filter(|(_, l)| outside(l))
                            .map(|(body, _)| body.feature)
                            .chain(
                                flex.datum_links
                                    .iter()
                                    .filter(|(_, l)| outside(l))
                                    .map(|(datum, _)| *datum),
                            )
                            .collect();
                        for node in &mut flex.nodes {
                            for reference in [&mut node.on, &mut node.port] {
                                let outside_one = reference.as_ref().is_some_and(|r| {
                                    let mut used = crate::features::References::default();
                                    r.add_to(&mut used);
                                    used.features.iter().any(|f| gone.contains(f))
                                });
                                if outside_one {
                                    *reference = None;
                                }
                            }
                        }
                        flex.links.retain(|_, l| !outside(l));
                        flex.datum_links.retain(|_, l| !outside(l));
                        note(
                            references,
                            &entry,
                            CutKind::Construction,
                            a.path_name(&link.source.0),
                            true,
                        );
                    }
                }
                // An Isoparametric Curve on a face outside (mitcad#2554): its
                // body becomes a frozen copy in the curve's coordinates, and
                // the picked point, in the linked body's coordinates, moves
                // there with it.
                FeatureDef::IsoparametricCurve(iso) => {
                    if let (Some(point), GeomRef::Face { body, .. }) = (&mut iso.point, &iso.face)
                        && let Some((_, link)) = bodies.iter().find(|(b, _)| b == body)
                    {
                        *point = self
                            .frozen_transform(entry.component, link)?
                            .apply_point(*point);
                    }
                }
                // A Curve on Face on a face outside (mitcad#3532): its fit
                // points move with the frozen copy, as an Isoparametric
                // Curve's point.
                FeatureDef::CurveOnFace(curve) => {
                    if let GeomRef::Face { body, .. } = &curve.face
                        && let Some((_, link)) = bodies.iter().find(|(b, _)| b == body)
                    {
                        let moved = self.frozen_transform(entry.component, link)?;
                        for point in &mut curve.points {
                            *point = moved.apply_point(*point);
                        }
                    }
                    // An end at a sketch, a construction point or a curve
                    // feature outside (mitcad#4183): a linked component
                    // keeps none, so the end is let go, free at its fit
                    // point, as a Flex item's node on one.
                    let gone: Vec<(FeatureUid, OccurrenceLink)> = curve
                        .datum_links
                        .iter()
                        .filter(|(_, l)| outside(l))
                        .map(|(datum, l)| (*datum, l.clone()))
                        .collect();
                    for (datum, link) in gone {
                        curve.datum_links.remove(&datum);
                        for end in [&mut curve.start, &mut curve.end] {
                            if end.meets_datum(datum) {
                                *end = Default::default();
                            }
                        }
                        note(
                            references,
                            &entry,
                            CutKind::Construction,
                            a.path_name(&link.source.0),
                            false,
                        );
                    }
                }
                // A 3D sketch's plane, projections, attachments and
                // reference curves outside (mitcad#6459).
                FeatureDef::SpatialSketch(sketch) => {
                    self.freeze_spatial_sketch(state, &entry, sketch, &outside, references)?;
                }
                // A reference of faces or edges outside keeps its shape
                // (mitcad#6459), as Detach does.
                reference @ (FeatureDef::ReferenceFaces(_) | FeatureDef::ReferenceEdges(_)) => {
                    self.freeze_reference(&entry, reference, &outside, references);
                }
                _ => {}
            }
            // The cut targets outside of an Extrude's, a Revolve's or a
            // Hole's cut scope (mitcad#2131, mitcad#2160) are left out.
            if let Some(Some(scope)) = def.cut_scope_mut() {
                // Exclusions outside go without a line: the cut loses
                // nothing with them.
                for target in scope.drop_places_at(is_outside) {
                    note(
                        references,
                        &entry,
                        CutKind::CutTarget,
                        a.path_name(&target.0),
                        false,
                    );
                }
            }
            self.freeze_points(&entry, &mut def, is_outside, references);
            // Profiles of sketches outside (mitcad#3585): of a sketch copy.
            self.freeze_profiles(state, &entry, &mut def, &outside, &mut copied, references)?;
            // Paths along curves outside (mitcad#5438): fixed curves, or
            // along a sketch copy where it takes more of the sketch than a
            // path (mitcad#7081); the walls named after that sketch's
            // curves are then named after the copy's.
            let along =
                self.freeze_paths(state, &entry, &mut def, &outside, &mut copied, references)?;
            rename_walls(state, *uid, &along, &uids[i + 1..])?;
            // A mate outside (mitcad#6486): its sizes and angle.
            self.freeze_mate(state, &entry, &mut def, &outside, references)?;
            // The renames of this feature, and of the copies made for it by
            // body (for the features after it).
            let mut renames = Renames::default();
            let mut fresh: Vec<(BodyUid, Renames)> = Vec::new();
            let mut twin_copy: Option<BodyUid> = None;
            let named = |copy: &Renames, body: BodyUid| {
                copy.bodies
                    .get(&body.to_string())
                    .and_then(|name| name.parse::<BodyUid>().ok())
            };
            if !bodies.is_empty() {
                let mut shapes = Vec::with_capacity(bodies.len());
                let mut keys = Vec::with_capacity(bodies.len());
                for (i, (body, link)) in bodies.iter().enumerate() {
                    note(
                        references,
                        &entry,
                        CutKind::Body,
                        a.path_name(&link.source.0),
                        true,
                    );
                    let key = FrozenKey {
                        body: *body,
                        link: link.clone(),
                        component: entry.component,
                        maker: self.shape_maker(*uid, *body),
                    };
                    if transfer.is_none()
                        && let Some((_, copy)) = copies.iter().find(|(k, _)| *k == key)
                    {
                        if twin == Some(i) {
                            twin_copy = named(copy, *body);
                        } else {
                            renames.merge(copy);
                        }
                        continue;
                    }
                    shapes.push(self.frozen_shape(
                        *uid,
                        entry.component,
                        *body,
                        link,
                        transfer.flatten(),
                    )?);
                    keys.push((key, twin == Some(i)));
                }
                if !shapes.is_empty() {
                    // The copies of bodies a feature reads are hidden; those
                    // a transfer moved in are the component's own bodies now.
                    let source = format!("bodies {} reads, frozen", entry.name);
                    let made = self.freeze_bodies(
                        state,
                        Some(*uid),
                        entry.component,
                        &shapes,
                        transfer.is_none(),
                        &source,
                        inside_features(&self.state, inside),
                    )?;
                    if transfer.is_some() && !self.ran(*uid) {
                        suppress_copy(state, &made)?;
                    }
                    for ((key, is_twin), copy) in keys.into_iter().zip(made) {
                        if transfer.is_some() {
                            taken.show(&copy);
                        }
                        if is_twin {
                            twin_copy = named(&copy, key.body);
                        } else {
                            renames.merge(&copy);
                            fresh.push((key.body, copy.clone()));
                        }
                        if transfer.is_none() {
                            copies.push((key, copy));
                        }
                    }
                }
            }
            let position = state
                .position(*uid)
                .ok_or_else(|| invalid(format!("{} is gone", entry.name)))?;
            if transfer.is_some() {
                state.features.remove(position);
                if position < state.marker {
                    state.marker -= 1;
                }
            } else if def != entry.def {
                state.features[position] = Arc::new(FeatureEntry { def, ..entry });
            }
            renames.apply(state, &[*uid])?;
            taken.take(Some(i), &renames);
            if let Some(body) = twin_copy
                && let Some(position) = state.position(*uid)
            {
                let mut entry = (*state.features[position]).clone();
                if let FeatureDef::Weld(weld) = &mut entry.def {
                    weld.other = body;
                }
                state.features[position] = Arc::new(entry);
            }
            // The features after it name the new copies' faces where this
            // feature's result carries them (a combine's cut faces); one
            // that reads such a body from outside itself is left to its own
            // turn, which takes the copy of the body as it reads it.
            if !fresh.is_empty() {
                for later in &uids[i + 1..] {
                    let Some(position) = state.position(*later) else {
                        continue;
                    };
                    let read = outside_bodies(&state.features[position].def, &outside);
                    let mut renames = Renames::default();
                    for (body, copy) in &fresh {
                        if !read.contains(body) {
                            renames.merge(copy);
                        }
                    }
                    if !renames.is_empty() {
                        renames.apply(state, &[*later])?;
                    }
                }
            }
        }
        let own = inside_features(&self.state, inside);
        self.follow_frozen_faces(state, &taken, &uids, &own);
        Ok(())
    }

    /// Whether a feature was evaluated without an error: one that is
    /// suppressed, failed or after the marker brought no body in
    /// (mitcad#7791).
    fn ran(&self, uid: FeatureUid) -> bool {
        self.status(uid).is_some_and(|s| s.is_ok())
    }

    /// The feature whose result a feature reads a body from: the last one
    /// before it that set or removed the body, from the last recompute.
    fn shape_maker(&self, consumer: FeatureUid, body: BodyUid) -> Option<FeatureUid> {
        let position = self.state.position(consumer)?;
        self.result
            .results
            .iter()
            .take(position)
            .rev()
            .find_map(|result| {
                let output = result.output.as_deref()?;
                output
                    .changes
                    .iter()
                    .any(|change| match change {
                        crate::recompute::Change::Set(changed, _)
                        | crate::recompute::Change::Remove(changed) => *changed == body,
                    })
                    .then_some(result.uid)
            })
    }

    /// A move's points and axes and a point pattern's points picked in
    /// occurrences outside the component (seen at `path`) become fixed
    /// points and axes where the feature last found them, in its
    /// component's coordinates (mitcad#1069): a move's from the motion it
    /// recorded, a pattern's from its anchor and elements; otherwise (the
    /// axis of a move along it, a feature without a result) where the
    /// geometry and its occurrence are at the timeline marker. One that
    /// cannot be found stays as it is, listed as left out.
    fn freeze_points(
        &self,
        entry: &FeatureEntry,
        def: &mut FeatureDef,
        is_outside: &dyn Fn(&[OccurrenceUid]) -> bool,
        references: &mut Vec<CutReference>,
    ) {
        let a = &self.state.assembly;
        let outside = |p: &OccurrencePath| is_outside(&p.0);
        let output = self.output_of(entry.uid).filter(|o| o.result.is_ok());
        // The picked geometry as this design names it (the frozen copy's
        // definition may name frozen bodies already).
        let original = self.state.entry(entry.uid).map(|e| &e.def);
        // The occurrence of its component a move takes its points through
        // (mitcad#6481).
        let seen = original.and_then(FeatureDef::move_context);
        // Coordinate System to Coordinate System's frames (mitcad#3432): a
        // frame with geometry picked outside becomes a fixed frame, whole,
        // where it is at the timeline marker, when nothing of it stays
        // inside (a coordinate system picked whole, or a point and axes
        // all outside); its offset and angle stay. A frame of a point and
        // axes partly inside keeps those parametric, and only what is
        // outside is fixed (mitcad#3450): the point where it is, an axis
        // as the direction it gives the frame now.
        if let Some(MoveSpec::FrameToFrame { from, to }) = def.move_spec_mut() {
            let picked = match original.and_then(FeatureDef::move_spec) {
                Some(MoveSpec::FrameToFrame { from, to }) => vec![from, to],
                _ => Vec::new(),
            };
            for (k, frame) in [from, to].into_iter().enumerate() {
                let any_outside = frame
                    .placed_references()
                    .into_iter()
                    .any(|(_, path)| path.is_some_and(outside));
                if !any_outside {
                    continue;
                }
                let any_inside = frame
                    .placed_references()
                    .into_iter()
                    .any(|(_, path)| !path.is_some_and(outside));
                let picked = picked.get(k).copied();
                if frame.coordinate_system.is_none() && any_inside {
                    let parts = picked
                        .and_then(|picked| self.frame_parts_now(picked, entry.component, seen));
                    let origin = parts.map(|(origin, _, _)| origin);
                    let axis = |direction: Option<[f64; 3]>| {
                        Some(GeomRef::FixedAxis {
                            origin: origin?,
                            direction: direction?,
                        })
                    };
                    let slots = [
                        (
                            &mut frame.origin,
                            &mut frame.origin_occurrence,
                            CutKind::Point,
                            origin.map(GeomRef::FixedPoint),
                        ),
                        (
                            &mut frame.z_axis,
                            &mut frame.z_axis_occurrence,
                            CutKind::Axis,
                            axis(parts.and_then(|(_, z, _)| z)),
                        ),
                        (
                            &mut frame.x_axis,
                            &mut frame.x_axis_occurrence,
                            CutKind::Axis,
                            axis(parts.and_then(|(_, _, x)| x)),
                        ),
                    ];
                    for (reference, occurrence, kind, fixed) in slots {
                        if reference.is_none() {
                            continue;
                        }
                        let Some(at) = occurrence.clone().filter(|p| outside(p)) else {
                            continue;
                        };
                        let frozen = fixed.is_some();
                        if let Some(fixed) = fixed {
                            *reference = Some(fixed);
                            *occurrence = None;
                        }
                        note(references, entry, kind, a.path_name(&at.0), frozen);
                    }
                    continue;
                }
                let paths: Vec<(CutKind, OccurrencePath)> = [
                    (
                        &frame.coordinate_system,
                        &frame.coordinate_system_occurrence,
                        CutKind::Point,
                    ),
                    (&frame.origin, &frame.origin_occurrence, CutKind::Point),
                    (&frame.z_axis, &frame.z_axis_occurrence, CutKind::Axis),
                    (&frame.x_axis, &frame.x_axis_occurrence, CutKind::Axis),
                ]
                .into_iter()
                .filter(|(reference, _, _)| reference.is_some())
                .filter_map(|(_, path, kind)| {
                    path.as_ref()
                        .filter(|p| outside(p))
                        .map(|p| (kind, p.clone()))
                })
                .collect();
                let fixed = picked.and_then(|picked| self.frame_now(picked, entry.component, seen));
                let frozen = fixed.is_some();
                if let Some(fixed) = fixed {
                    *frame = MoveFrame {
                        coordinate_system: Some(fixed),
                        offset: frame.offset.take(),
                        angle: frame.angle.take(),
                        ..MoveFrame::default()
                    };
                }
                for (kind, at) in &paths {
                    note(references, entry, *kind, a.path_name(&at.0), frozen);
                }
            }
            return;
        }
        if let Some(spec) = def.move_spec_mut() {
            let axes = matches!(
                spec,
                MoveSpec::TranslateAlong { .. } | MoveSpec::Rotate { .. }
            );
            let recorded: Vec<GeomRef> = match (&*spec, output.and_then(|o| o.move_basis)) {
                (MoveSpec::Rotate { .. }, Some(MotionBasis::Rotate { origin, direction })) => {
                    vec![GeomRef::FixedAxis { origin, direction }]
                }
                // Origin Middle has no origin point to fix (mitcad#5474).
                (
                    MoveSpec::PointToPoint { from: picked, .. },
                    Some(MotionBasis::PointToPoint { from, to }),
                ) => match picked {
                    Some(_) => vec![GeomRef::FixedPoint(from), GeomRef::FixedPoint(to)],
                    None => vec![GeomRef::FixedPoint(to)],
                },
                (
                    MoveSpec::PointToPosition { .. },
                    Some(MotionBasis::PointToPosition { point }),
                ) => vec![GeomRef::FixedPoint(point)],
                // A free move's picked pivot point (mitcad#4926).
                (MoveSpec::FreeValues { .. }, Some(MotionBasis::FreePivot { pivot })) => {
                    vec![GeomRef::FixedPoint(pivot)]
                }
                _ => Vec::new(),
            };
            let picked: Vec<GeomRef> = original
                .and_then(FeatureDef::move_spec)
                .map(|s| {
                    s.placed_references()
                        .into_iter()
                        .map(|(r, _)| r.clone())
                        .collect()
                })
                .unwrap_or_default();
            let kind = if axes { CutKind::Axis } else { CutKind::Point };
            for (k, (reference, occurrence)) in spec.placed_references_mut().into_iter().enumerate()
            {
                let Some(at) = occurrence.clone().filter(|p| outside(p)) else {
                    continue;
                };
                let fixed = recorded
                    .get(k)
                    .cloned()
                    .or_else(|| self.placed_now(picked.get(k)?, &at, entry.component, seen, axes));
                let frozen = fixed.is_some();
                if let Some(fixed) = fixed {
                    *reference = fixed;
                    *occurrence = None;
                }
                note(references, entry, kind, a.path_name(&at.0), frozen);
            }
        }
        if let FeatureDef::PatternAtPoints(pattern) = def {
            // A target is the anchor moved by its element's translation.
            let anchor = output
                .and_then(|o| o.pattern_anchor.as_ref())
                .map(|p| p.point);
            let elements = output.map_or(&[][..], |o| o.elements.as_slice());
            let picked: Vec<GeomRef> = match original {
                Some(FeatureDef::PatternAtPoints(p)) => p
                    .targets
                    .iter()
                    .chain(p.anchor.iter())
                    .map(|t| t.point.clone())
                    .collect(),
                _ => Vec::new(),
            };
            let targets = pattern.targets.len();
            for (k, point) in pattern
                .targets
                .iter_mut()
                .chain(pattern.anchor.iter_mut())
                .enumerate()
            {
                let Some(at) = point.occurrence.clone().filter(|p| outside(p)) else {
                    continue;
                };
                let recorded = if k < targets {
                    anchor.zip(elements.get(k + 1)).map(|(anchor, element)| {
                        std::array::from_fn(|i| anchor[i] + element.translation[i])
                    })
                } else {
                    anchor
                };
                let fixed = recorded
                    .map(GeomRef::FixedPoint)
                    .or_else(|| self.placed_now(picked.get(k)?, &at, entry.component, None, false));
                let frozen = fixed.is_some();
                if let Some(fixed) = fixed {
                    point.point = fixed;
                    point.occurrence = None;
                }
                note(
                    references,
                    entry,
                    CutKind::Point,
                    a.path_name(&at.0),
                    frozen,
                );
            }
        }
    }

    /// The last recompute's result of a feature, if it has one.
    fn output_of(&self, uid: FeatureUid) -> Option<&crate::recompute::Output<K::Shape>> {
        let position = self.state.position(uid)?;
        self.result
            .results
            .get(position)
            .filter(|r| r.uid == uid)
            .and_then(|r| r.output.as_deref())
    }

    /// A point or an axis of the component the occurrence path `at` (from
    /// the root) ends in, as the geometry is at the timeline marker and
    /// where the occurrence places it now, in `component`'s coordinates
    /// (where `seen`, the occurrence of it a move is seen at, places it, or
    /// without one that places it its first occurrence).
    fn placed_now(
        &self,
        reference: &GeomRef,
        at: &OccurrencePath,
        component: ComponentUid,
        seen: Option<&OccurrencePath>,
        axis: bool,
    ) -> Option<GeomRef> {
        let a = &self.state.assembly;
        crate::joints::path_component(a, ComponentUid::ROOT, &at.0).ok()?;
        let placed = |path: &[OccurrenceUid]| {
            path.iter().try_fold(Transform::IDENTITY, |t, o| {
                Some(t.after(&self.placement(*o)?))
            })
        };
        let own = crate::links::first_path(a, component, seen.map(|p| p.0.as_slice())).ok()?;
        let transform = inverse(&placed(own.as_slice())?).after(&placed(at.0.as_slice())?);
        if axis {
            let x = self.resolve_axis(reference).ok()?;
            Some(GeomRef::FixedAxis {
                origin: transform.apply_point(x.origin),
                direction: transform.apply_vector(x.direction),
            })
        } else {
            let p = self.resolve_point(reference).ok()?;
            Some(GeomRef::FixedPoint(transform.apply_point(p)))
        }
    }

    /// A Coordinate System to Coordinate System frame (mitcad#3432) as it
    /// is at the timeline marker, its references where their occurrences
    /// place them, in `component`'s coordinates (as [`Self::placed_now`]):
    /// a fixed plane with its X, after the flips, before the offset and
    /// the angle.
    fn frame_now(
        &self,
        frame: &MoveFrame,
        component: ComponentUid,
        seen: Option<&OccurrencePath>,
    ) -> Option<GeomRef> {
        let from = self.transforms_into(component, seen)?;
        let (origin, x, z) = match (&frame.coordinate_system, &frame.origin) {
            (Some(whole), _) => {
                let t = from(frame.coordinate_system_occurrence.as_ref())?;
                let plane = self.resolve_plane(whole).ok()?;
                let z = t.apply_vector(plane.normal());
                let x = t.apply_vector(plane.x_axis);
                (
                    t.apply_point(plane.origin),
                    if frame.flip_x {
                        mitcad_vec3::scale(x, -1.0)
                    } else {
                        x
                    },
                    if frame.flip_z {
                        mitcad_vec3::scale(z, -1.0)
                    } else {
                        z
                    },
                )
            }
            (None, Some(_)) => {
                let (origin, z, x) = self.frame_parts_now(frame, component, seen)?;
                crate::features::coordinate_system::frame_of(
                    origin,
                    z,
                    x,
                    frame.flip_z,
                    frame.flip_x,
                )
                .ok()?
            }
            (None, None) => return None,
        };
        Some(GeomRef::FixedPlane {
            origin,
            normal: z,
            x_axis: Some(x),
        })
    }

    /// A Coordinate System to Coordinate System frame defined from a point
    /// and axes (mitcad#3432) as it is at the timeline marker, in
    /// `component`'s coordinates (as [`Self::frame_now`]): its point and
    /// the unit directions its Z and X axes give (a straight edge pointing
    /// away from the point), before the flips; `None` for an axis left out.
    /// Save as Component fixes the parts of it picked outside the saved
    /// component from these (mitcad#3450).
    fn frame_parts_now(
        &self,
        frame: &MoveFrame,
        component: ComponentUid,
        seen: Option<&OccurrencePath>,
    ) -> Option<FrameParts> {
        let from = self.transforms_into(component, seen)?;
        let t = from(frame.origin_occurrence.as_ref())?;
        let origin = t.apply_point(self.resolve_point(frame.origin.as_ref()?).ok()?);
        let direction = |axis: &Option<GeomRef>, at: &Option<OccurrencePath>| {
            let Some(axis) = axis else {
                return Some(None);
            };
            let t = from(at.as_ref())?;
            let near = inverse(&t).apply_point(origin);
            let d = crate::features::coordinate_system::direction(&mut self.resolver(), axis, near)
                .ok()?;
            Some(Some(t.apply_vector(d)))
        };
        let z = direction(&frame.z_axis, &frame.z_axis_occurrence)?;
        let x = direction(&frame.x_axis, &frame.x_axis_occurrence)?;
        Some((origin, z, x))
    }

    /// From where an occurrence path (absolute, from the root) places
    /// geometry into `component`'s coordinates (where `seen` or its first
    /// occurrence places it, as [`Self::placed_now`]); geometry of the component
    /// itself (no path) as it is. `None` when the component or a path is
    /// not placed.
    fn transforms_into(
        &self,
        component: ComponentUid,
        seen: Option<&OccurrencePath>,
    ) -> Option<impl Fn(Option<&OccurrencePath>) -> Option<Transform> + '_> {
        let a = &self.state.assembly;
        let placed = move |path: &[OccurrenceUid]| {
            path.iter().try_fold(Transform::IDENTITY, |t, o| {
                Some(t.after(&self.placement(*o)?))
            })
        };
        let own = crate::links::first_path(a, component, seen.map(|p| p.0.as_slice())).ok()?;
        let into = inverse(&placed(own.as_slice())?);
        Some(move |path: Option<&OccurrencePath>| match path {
            None => Some(Transform::IDENTITY),
            Some(at) => {
                crate::joints::path_component(a, ComponentUid::ROOT, &at.0).ok()?;
                Some(into.after(&placed(at.0.as_slice())?))
            }
        })
    }

    /// The bodies a feature of another component made in the component
    /// (a new-component operation, Create Components from Bodies), as they
    /// are after that feature, as a base feature of the component before
    /// the first of `uids` (the features of all the components `inside`)
    /// after it; the component is then made by no feature. The feature's
    /// place in the timeline and the renames for those after it.
    fn freeze_made_bodies(
        &self,
        state: &mut DocState,
        component: ComponentUid,
        inside: &BTreeSet<ComponentUid>,
        uids: &[FeatureUid],
        references: &mut Vec<CutReference>,
    ) -> Result<Option<(usize, Renames)>, ModelError> {
        let a = &self.state.assembly;
        let Some(maker) = a.component(component).and_then(|c| c.created_by) else {
            return Ok(None);
        };
        let (Some(entry), Some(position)) = (self.state.entry(maker), self.state.position(maker))
        else {
            return Ok(None);
        };
        if position >= self.state.marker || inside.contains(&entry.component) {
            return Ok(None);
        }
        let made: Vec<BodyUid> = match &entry.def {
            FeatureDef::ComponentFromBodies(from) => from.bodies.clone(),
            _ => self
                .result
                .results
                .get(position)
                .filter(|r| r.uid == maker)
                .and_then(|r| r.output.as_deref())
                .map(|output| {
                    output
                        .changes
                        .iter()
                        .filter_map(|change| match change {
                            crate::recompute::Change::Set(body, _) => Some(*body),
                            crate::recompute::Change::Remove(_) => None,
                        })
                        .collect()
                })
                .unwrap_or_default(),
        };
        let mut shapes = Vec::with_capacity(made.len());
        for body in made {
            // One of New Components' holds its own area's (mitcad#7513).
            if a.created_for_body(maker, body) != Some(component)
                && a.made_with_others(component).is_some()
            {
                continue;
            }
            if let Some(shape) = self.body_after(maker, body) {
                shapes.push(FrozenShape {
                    body,
                    shape: shape.clone(),
                    after: position + 1,
                    by: Transform::IDENTITY,
                    name: self.body_name(body),
                });
            }
        }
        if shapes.is_empty() {
            return Ok(None);
        }
        let source = format!("bodies {} made, frozen", entry.name);
        let next = uids
            .iter()
            .copied()
            .find(|uid| self.state.position(*uid) > Some(position));
        // Faces named by the component's own features (a fillet's) are the
        // component's; the others are the maker's and those before it.
        let own: BTreeSet<FeatureUid> = uids.iter().copied().collect();
        let mut renames = Renames::default();
        let copies = self.freeze_bodies(state, next, component, &shapes, false, &source, own)?;
        if !self.ran(maker) {
            suppress_copy(state, &copies)?;
        }
        for made in copies {
            renames.merge(&made);
        }
        note(
            references,
            entry,
            CutKind::MadeBodies,
            a.name(entry.component),
            true,
        );
        if let Some(c) = state.assembly.component_mut(component) {
            c.created_by = None;
            c.created_for = None;
        }
        Ok(Some((position, renames)))
    }

    /// A body of another component as a feature of `component` reads it
    /// before `consumer`, moved into `component`'s coordinates by the
    /// link's placements now (or by `fixed`, a body transfer's own
    /// conversion), with its name.
    fn frozen_shape(
        &self,
        consumer: FeatureUid,
        component: ComponentUid,
        body: BodyUid,
        link: &OccurrenceLink,
        fixed: Option<Transform>,
    ) -> Result<FrozenShape<K::Shape>, ModelError> {
        let name = self.body_name(body);
        let before = self.state.position(consumer);
        let (Some(after), Some(shape)) = (before, self.body_before(consumer, body)) else {
            return Err(invalid(format!(
                "{name} is not built before {consumer}, so it cannot be frozen"
            )));
        };
        let transform = match fixed {
            Some(transform) => transform,
            None => self.frozen_transform(component, link)?,
        };
        let shape = if transform.is_identity() {
            shape.clone()
        } else {
            self.kernel()
                .transform_shape(shape, &transform, None)
                .map_err(|e| invalid(format!("cannot freeze {name}: {e}")))?
        };
        Ok(FrozenShape {
            body,
            shape,
            after,
            by: transform,
            name,
        })
    }

    /// The link's move from the linked component's coordinates into
    /// `component`'s by the placements now, as a frozen copy of the linked
    /// body is moved ([`Self::frozen_shape`]).
    pub(super) fn frozen_transform(
        &self,
        component: ComponentUid,
        link: &OccurrenceLink,
    ) -> Result<Transform, ModelError> {
        let assembly = &self.state.assembly;
        let mut placement = |o| self.placement(o).unwrap_or(Transform::IDENTITY);
        let plain = link
            .transform(assembly, component, &mut placement)
            .map_err(invalid)?;
        // Inside flexible occurrences where they have it, as the
        // consumer's recompute sees it (mitcad#1805).
        let flexed = &self.result.joints.flexed;
        Ok(link
            .target_path(assembly, component)
            .ok()
            .and_then(|target| {
                crate::links::flexed_transform(
                    &link.source.0,
                    &target,
                    &mut placement,
                    &mut |prefix, o| crate::joints::flexed_step(flexed, prefix, o),
                )
            })
            .unwrap_or(plain))
    }

    /// Adds a base feature of `component` holding `shapes` to `state`,
    /// before `before` (at the marker when None), hidden or not; the
    /// bodies keep their attributes. Returns, for each body, the renames of
    /// it and of its faces (those not named by a feature of `own`) to the
    /// base feature's.
    #[allow(clippy::too_many_arguments)]
    fn freeze_bodies(
        &self,
        state: &mut DocState,
        before: Option<FeatureUid>,
        component: ComponentUid,
        shapes: &[FrozenShape<K::Shape>],
        hidden: bool,
        source: &str,
        own: BTreeSet<FeatureUid>,
    ) -> Result<Vec<Renames>, ModelError> {
        let uid = state.new_uid();
        let imports: Vec<ImportBody<K::Shape>> = shapes
            .iter()
            .map(|frozen| ImportBody {
                name: Some(frozen.name.clone()),
                color: None,
                shape: frozen.shape.clone(),
                face_colors: Vec::new(),
            })
            .collect();
        let mut bodies = self.base_bodies(&imports)?;
        self.keep_references(&mut bodies, shapes.iter().map(|frozen| frozen.body));
        let mut all = Vec::with_capacity(shapes.len());
        let mut first = 0u32;
        // Names of their own (the file keeps a body's attributes, a hidden
        // copy's visibility among them, only with its name).
        let mut taken: BTreeSet<String> = super::display_names(&self.state, &self.result)
            .into_values()
            .chain(state.body_names.values().cloned())
            .collect();
        // The walls of cuts as the sheets at the marker tell them, as the
        // design finds its faces, and as all sheets there were do, for a
        // shape of a sheet that a later feature used up.
        let told_now = OwnNames::of(self.cut_walls());
        let told_ever = OnceCell::new();
        for (index, shape) in (0u32..).zip(shapes) {
            let FrozenShape {
                body,
                shape,
                after,
                by,
                name,
            } = shape;
            let frozen = BodyUid::new(uid, index);
            state
                .body_names
                .insert(frozen, crate::exchange::unique_name(name, &mut taken));
            let mut renames = Renames::default();
            renames.bodies.insert(body.to_string(), frozen.to_string());
            let faces = self
                .kernel()
                .faces(shape)
                .map_err(|e| invalid(format!("cannot freeze {name}: {e}")))?;
            let names: Vec<Vec<String>> = faces.iter().map(|f| f.names.clone()).collect();
            renames.add_own_faces(*body, uid, first, &names, &|f| !own.contains(&f))?;
            // A copy's material and look from its source stay (mitcad#3103).
            let mut attributes =
                self.with_looks_from_outside(*body, self.body_attributes_made_own(*body), &own);
            // Its print bed face by the name it has here, else as a
            // direction down (mitcad#7680, below).
            let bed_face = attributes.print_bed_face.take();
            if bed_face.is_some() {
                attributes.print_down = self.print_bed_face_down(*body, &Transform::IDENTITY);
            }
            // Its directions as they are on this shape: what moves the body
            // later moves the copy too (mitcad#7678).
            self.directions_frozen_after(*body, *after, by, &mut attributes);
            let start = first;
            first = renames.add_faces(uid, first, &names, &|f| !own.contains(&f))?;
            if let Some(face) = &bed_face {
                if let Some(named) = renames.same_face(face) {
                    attributes.print_bed_face = Some(named);
                    attributes.print_down = None;
                } else if attributes.print_down.is_none() {
                    // Not on the body at the marker, but on this shape.
                    attributes.print_down =
                        face_down(self.kernel(), shape, self.cut_walls_on(*body), face)
                            .and_then(PrintDown::of);
                }
            }
            // Its painted faces by the copy's names of them (mitcad#7676). A
            // look that a face the copy has not keeps from the body it came
            // from (mitcad#5759) comes with the feature that keeps it.
            let there: Vec<Vec<FaceName>> = names.iter().map(|n| parsed(n)).collect();
            // (A cut's wall in a sheet by its other name too, mitcad#7884.)
            let told = if self.result.sheets.contains_key(body) {
                &told_now
            } else {
                told_ever.get_or_init(|| OwnNames::of_history(&self.result))
            };
            let walls = told.on(*body);
            let finder = FaceFinder::new(&there, &walls);
            let number = |n: u32| Some(linked_face(uid, start.checked_add(n)?));
            let kept: BTreeSet<String> = self
                .kept_face_looks(*body)
                .into_iter()
                .map(|look| look.face)
                .collect();
            attributes.name_painted_faces(&|face| {
                let mut found = copied_faces(&finder, &renames, hidden, face, &number);
                if kept.contains(face) {
                    found.retain(|name| name != face);
                }
                found
            });
            // So with the faces of its print appearance (mitcad#6169): the
            // copy is the body as the feature outside left it, whose faces
            // have other places than those at the marker (mitcad#7681).
            attributes.print_appearance = self.copied_print_appearance(
                *body,
                &faces,
                &walls,
                &|face| copied_faces(&finder, &renames, hidden, face, &number),
                &number,
            );
            all.push(renames);
            if hidden {
                attributes.visible = false;
                attributes.visible_when = None;
            }
            if !attributes.is_default() {
                state.body_attributes.insert(frozen, attributes);
            }
        }
        let def = FeatureDef::Base(BaseDef {
            source: Some(source.to_owned()),
            ..BaseDef::new(bodies)
        });
        let position = match before {
            Some(before) => state
                .position(before)
                .ok_or_else(|| invalid(format!("{before} is gone")))?,
            None => state.marker,
        };
        let entry = FeatureEntry {
            uid,
            name: state.default_name(BaseDef::<ParamId>::BASE_NAME),
            suppressed: false,
            component,
            def,
        };
        state.features.insert(position, Arc::new(entry));
        if position <= state.marker {
            state.marker += 1;
        }
        Ok(all)
    }

    /// A body as it is right after the feature `uid`, from the last
    /// recompute; none when it was not there. (The threads query reads
    /// where a tapped hole started on a sheet that a later Unfold rebuilt,
    /// mitcad#5764.)
    pub fn body_after(&self, uid: FeatureUid, body: BodyUid) -> Option<&K::Shape> {
        let position = self.state.position(uid)?;
        self.result
            .results
            .iter()
            .take(position + 1)
            .rev()
            .filter_map(|result| result.output.as_deref())
            .find_map(|output| {
                output.changes.iter().rev().find_map(|change| match change {
                    crate::recompute::Change::Set(changed, shape) if *changed == body => {
                        Some(Some(&shape.value))
                    }
                    crate::recompute::Change::Remove(changed) if *changed == body => Some(None),
                    _ => None,
                })
            })
            .flatten()
    }

    /// Joints, rigid groups, motion links and assembly constraints of
    /// other components that join an occurrence inside the component:
    /// they stay in this design, left out of the new one.
    fn joint_references(
        &self,
        component: ComponentUid,
        inside: &BTreeSet<ComponentUid>,
        references: &mut Vec<CutReference>,
    ) {
        let a = &self.state.assembly;
        for entry in &self.state.features[..self.state.marker] {
            if inside.contains(&entry.component) {
                continue;
            }
            let joint = matches!(
                entry.def,
                FeatureDef::Joint(_)
                    | FeatureDef::AsBuiltJoint(_)
                    | FeatureDef::RigidGroup(_)
                    | FeatureDef::ConstraintSet(_)
                    | FeatureDef::MotionLink(_)
            );
            if !joint {
                continue;
            }
            let joined = crate::joints::occurrences_used(&entry.def)
                .into_iter()
                .find(|o| {
                    a.occurrence(*o)
                        .is_some_and(|o| o.component == component || inside.contains(&o.parent))
                });
            if let Some(joined) = joined {
                note(
                    references,
                    entry,
                    CutKind::Joint,
                    a.occurrence_name(joined),
                    false,
                );
            }
        }
    }

    /// The bodies the component shows, in its own coordinates (as the
    /// linked component of its new file will), with the names of their
    /// faces and their attributes: the visible bodies of it and of the
    /// components inside it where its first occurrence places them.
    fn link_plan(&self, component: ComponentUid) -> Result<Vec<LinkedBody<K::Shape>>, ModelError> {
        let a = &self.state.assembly;
        let name = a.name(component);
        let inside = subtree(a, component);
        if let Some(late) = self.state.features[self.state.marker..]
            .iter()
            .find(|f| inside.contains(&f.component))
        {
            return Err(invalid(format!(
                "{name} cannot be replaced by a link while {} is after the timeline marker: move \
                 the marker to the end first",
                late.name
            )));
        }
        let only = only_held(a, component, &inside);
        for made in std::iter::once(component).chain(only.iter().copied()) {
            let maker = a
                .component(made)
                .and_then(|c| c.created_by)
                .and_then(|f| self.state.entry(f));
            if let Some(maker) = maker
                && matches!(maker.def, FeatureDef::Combine(_))
                && maker.component != component
                && !only.contains(&maker.component)
            {
                return Err(invalid(format!(
                    "{} was made by {}, which combines bodies outside it: it cannot be replaced \
                     by a link",
                    a.name(made),
                    maker.name
                )));
            }
        }
        // Construction geometry outside on its sketches and datums, or on
        // those of the components placed in it, would lose them: a link
        // keeps no sketches or datums (mitcad#1144).
        let seen_in = |link: &OccurrenceLink| {
            link.source
                .0
                .iter()
                .any(|o| a.occurrence(*o).is_some_and(|o| o.component == component))
        };
        for entry in &self.state.features {
            if entry.component == component || only.contains(&entry.component) {
                continue;
            }
            // What a link names by its feature (mitcad#6459: of every
            // feature alike).
            let on = entry
                .def
                .links()
                .into_iter()
                .filter(|l| l.is_read() && seen_in(l.link))
                .find_map(|l| match l.key {
                    LinkKey::Feature(uid) => Some(uid),
                    LinkKey::Body(_) | LinkKey::Geometry(_) | LinkKey::Origin => None,
                });
            let Some(on) = on else {
                continue;
            };
            let on = self
                .state
                .entry(on)
                .map_or_else(|| on.to_string(), |e| e.name.clone());
            // A hub's spline mating a shaft's in it (mitcad#6500): the
            // shaft's sizes and teeth are its spline's, which goes.
            if matches!(entry.def, FeatureDef::ShaftSpline(_)) {
                return Err(invalid(format!(
                    "{name} cannot be replaced by a link while {} mates with {on} in it: a \
                     linked component keeps no splines to mate with; give {} its own sizes first",
                    entry.name, entry.name
                )));
            }
            // And a hub's keyway mating a shaft's (mitcad#6886).
            if matches!(entry.def, FeatureDef::ShaftGroove(_)) {
                return Err(invalid(format!(
                    "{name} cannot be replaced by a link while {} mates with {on} in it: a \
                     linked component keeps no keyways to mate with; give {} its own size and \
                     angle first",
                    entry.name, entry.name
                )));
            }
            return Err(invalid(format!(
                "{name} cannot be replaced by a link while {} is on {on} in it: a linked \
                 component keeps no sketches or construction geometry; edit {} first",
                entry.name, entry.name
            )));
        }
        let path = crate::links::first_path(a, component, None).map_err(invalid)?;
        let world = path.iter().fold(Transform::IDENTITY, |t, o| {
            t.after(&self.placement(*o).unwrap_or(Transform::IDENTITY))
        });
        let into = inverse(&world);
        let mut bodies = Vec::new();
        let mut shown = BTreeSet::new();
        for instance in self.instances() {
            if !instance.visible || !instance.path.starts_with(&path) {
                continue;
            }
            // One body in two places: the outer references to it (joints,
            // links, annotations) name the body, not the placement, so they
            // could not follow the right one of its base bodies.
            if !shown.insert(instance.body) {
                let twice = self
                    .body_component(instance.body)
                    .map_or_else(|| instance.name.clone(), |c| a.name(c));
                return Err(invalid(format!(
                    "{name} cannot be replaced by a link while {twice} is placed in it more than \
                     once"
                )));
            }
            let Some(own_shape) = self.body_shape(instance.body) else {
                continue;
            };
            let placed = into.after(&instance.transform);
            let shape = if placed.is_identity() {
                own_shape.clone()
            } else {
                self.kernel()
                    .transform_shape(own_shape, &placed, None)
                    .map_err(|e| invalid(format!("{}: {e}", instance.name)))?
            };
            let faces = self
                .kernel()
                .faces(&shape)
                .map_err(|e| invalid(format!("{}: {e}", instance.name)))?
                .into_iter()
                .map(|f| f.names)
                .collect();
            // A copy's material and look from its source stay (mitcad#3103).
            let mut attributes = self.body_attributes_made_own(instance.body);
            // The side it is printed on turned with it (mitcad#7671), a
            // print bed face as its outward normal (mitcad#7672), as the
            // linked design gives it: reading the link again keeps it.
            let walls = self.cut_walls_on(instance.body);
            attributes.print_down =
                source_print_down(self.kernel(), &attributes, &placed, own_shape, walls);
            attributes.print_bed_face = None;
            attributes.face_appearances.clear();
            attributes.face_appearance_exprs.clear();
            attributes.face_materials.clear();
            attributes.print_appearance = None;
            // Its grain direction turned with it (mitcad#7659), as the
            // linked design gives it.
            attributes.grain = attributes
                .grain
                .and_then(|grain| PrintDown::of(placed.apply_vector(grain.0)));
            // The default material of a component inside, which goes, and
            // the appearance chosen with it become its own (mitcad#7694).
            // The saved component's own default stays with it.
            let below = instance.path[path.len()..].to_vec();
            let mut given = self.own_looks(instance.body);
            let (material, appearance) = self.default_looks(instance.body, &below);
            if material.is_some() {
                attributes.material.clone_from(&material);
                given.0 = material;
            }
            if appearance.is_some() {
                attributes.appearance.clone_from(&appearance);
                given.1 = appearance;
            }
            // The faces' appearances by their places, which a move keeps
            // (mitcad#7681), and their filament materials (mitcad#7687); a
            // face with a look the design does not know shows the body's.
            let mut looks = BTreeMap::new();
            let mut materials = BTreeMap::new();
            for (face, shown) in self.face_looks().shown_faces(instance.body) {
                if self.state.look(&shown.appearance).is_none() {
                    continue;
                }
                let face = u32::try_from(face).map_err(|_| invalid("too many faces"))?;
                looks.insert(face, shown.appearance);
                if let Some(id) = shown.material.filter(|id| self.material(id).is_some()) {
                    materials.insert(face, id);
                }
            }
            bodies.push(LinkedBody {
                looks,
                materials,
                print: self.placed_print_appearance(instance.body),
                body: instance.body,
                below,
                given,
                name: instance.name,
                shape,
                faces,
                attributes,
            });
        }
        // A component that holds nothing (no feature, nothing placed in
        // it) becomes an empty linked design, which loses nothing: New
        // Component in Its Own File (mitcad#6002). One whose bodies are
        // only hidden is refused as before.
        let holds_any = self
            .state
            .features
            .iter()
            .any(|f| inside.contains(&f.component))
            || a.occurrences.iter().any(|o| inside.contains(&o.parent));
        if bodies.is_empty() && holds_any {
            return Err(invalid(format!(
                "{name} has no bodies to show: it cannot be replaced by a link"
            )));
        }
        Ok(bodies)
    }

    /// Replace with a Link (mitcad#1057): the component becomes a linked
    /// component (`link`, its feature filled in here) whose base feature
    /// holds `bodies`. Its features, the components only it holds, the
    /// features of other components that made it or them and the occurrences
    /// placed in it go; what refers to its bodies from outside follows the
    /// base feature's bodies and faces, and occurrence paths through it end
    /// at its occurrence, also beside the timeline ([`super::taken_in`]).
    /// Its mount frames, `mounts`, become those of a linked component
    /// (mitcad#7193). One undo step.
    fn replace_with_link(
        &mut self,
        component: ComponentUid,
        link: ExternalLink,
        bodies: Vec<LinkedBody<K::Shape>>,
        given: GivenFacts,
        mounts: &[SourceMount],
    ) -> Result<(), ModelError> {
        let imports: Vec<ImportBody<K::Shape>> = bodies
            .iter()
            .map(|b| ImportBody {
                name: Some(b.name.clone()),
                color: None,
                shape: b.shape.clone(),
                face_colors: Vec::new(),
            })
            .collect();
        let mut base_bodies = self.base_bodies(&imports)?;
        // What the file gives them, recorded as an inserted link records it,
        // so that they follow the file when it is read again (mitcad#7688).
        for (base, body) in base_bodies.iter_mut().zip(&bodies) {
            (base.material, base.appearance) = body.given.clone();
        }
        self.keep_references(&mut base_bodies, bodies.iter().map(|b| b.body));
        // The grain directions are the linked design's (mitcad#7659).
        for (base, body) in base_bodies.iter_mut().zip(&bodies) {
            base.grain = body.attributes.grain.map(|grain| grain.0);
        }
        // Its faces' appearances and filament materials are the file's,
        // recorded as an inserted link records them, by the base feature's
        // face numbers (mitcad#7681, mitcad#7687).
        let mut next_face = 0u32;
        for (base, body) in base_bodies.iter_mut().zip(&bodies) {
            let numbered = |ids: &BTreeMap<u32, String>| {
                ids.iter()
                    .map(|(face, id)| (next_face.saturating_add(*face), id.clone()))
                    .collect()
            };
            base.face_appearances = numbered(&body.looks);
            base.face_materials = numbered(&body.materials);
            let count = u32::try_from(body.faces.len()).unwrap_or(u32::MAX);
            next_face = next_face.saturating_add(count);
        }
        let painted: Vec<[BTreeMap<u32, String>; 2]> = base_bodies
            .iter()
            .map(|base| [base.face_appearances.clone(), base.face_materials.clone()])
            .collect();
        let a = self.state.assembly.clone();
        let inside = subtree(&a, component);
        let name = a.name(component);
        let label = format!("Replace {name} with a Link to {}", file_label(&link.path));
        // Images on its bodies keep where they lie, and what is about an
        // occurrence in it is about it from now on (mitcad#6508).
        let shown: Vec<BodyUid> = bodies.iter().map(|b| b.body).collect();
        let images = self.images_on(&BTreeSet::new(), &shown);
        let taken_in = self.taken_in(component, &BTreeSet::new(), &|body, _| {
            shown.contains(&body)
        })?;
        let turning = self.turning_taken(&taken_in);
        let overlap_bases = self.overlap_bases();
        let standing = self.standing();
        // What did not run (suppressed, failed, after the marker) brought no
        // body in (mitcad#7791).
        let ran: BTreeSet<FeatureUid> = self
            .result
            .results
            .iter()
            .map(|r| r.uid)
            .filter(|uid| self.ran(*uid))
            .collect();
        let holders: BTreeMap<BodyUid, ComponentUid> = shown
            .iter()
            .filter_map(|b| Some((*b, self.body_component(*b)?)))
            .collect();
        // (Made more than once where the names of other bodies' faces follow
        // from what it makes, `made_names.rs`.)
        let edit = |state: &mut DocState, made: &MadeNames| -> Result<(String, ()), ModelError> {
            // The components only it holds go with it.
            let only = only_held(&a, component, &inside);
            let mut removed: BTreeSet<FeatureUid> = state
                .features
                .iter()
                .filter(|f| f.component == component || only.contains(&f.component))
                .map(|f| f.uid)
                .collect();
            let mut came_in = CameIn::default();
            // The features outside that made it and the components that go
            // with it (mitcad#7796), and stay in this form or another.
            let mut made_by: BTreeSet<FeatureUid> = BTreeSet::new();
            for made in std::iter::once(component).chain(only.iter().copied()) {
                let Some(maker) = a.component(made).and_then(|c| c.created_by) else {
                    continue;
                };
                let Some(position) = state.position(maker).filter(|_| !removed.contains(&maker))
                else {
                    continue;
                };
                // New Components goes on without its area (mitcad#7513), as
                // long as it has another.
                if let Some((maker, area)) = a.made_with_others(made)
                    && state.take_area_out(maker, area)
                {
                    made_by.insert(maker);
                    continue;
                }
                // A new-component operation goes (its bodies are the link's
                // now); Create Components from Bodies takes its bodies out of
                // the design instead, or goes too when it took none in.
                let entry = (*state.features[position]).clone();
                let from_bodies = match &entry.def {
                    FeatureDef::ComponentFromBodies(from) if ran.contains(&maker) => {
                        Some(from.bodies.clone())
                    }
                    _ => None,
                };
                match from_bodies {
                    Some(moved) => {
                        made_by.insert(maker);
                        came_in.add(maker, moved.clone());
                        let def = FeatureDef::RemoveBody(RemoveBodyDef::new(moved));
                        state.features[position] = Arc::new(FeatureEntry { def, ..entry });
                    }
                    None => {
                        removed.insert(maker);
                    }
                }
            }
            // Bodies moved in from outside by the body transfers that go leave
            // the design where they came from. One that did not run moved none.
            let mut taken: Vec<(FeatureUid, ComponentUid, Vec<BodyUid>)> = Vec::new();
            for f in &state.features {
                if let FeatureDef::BodyTransfer(moved) = &f.def
                    && removed.contains(&f.uid)
                    && ran.contains(&f.uid)
                {
                    let from =
                        crate::joints::path_component(&a, ComponentUid::ROOT, &moved.link.source.0)
                            .map_err(invalid)?;
                    if from != component && !only.contains(&from) {
                        taken.push((f.uid, from, moved.bodies.clone()));
                    }
                }
            }
            for (before, from, moved) in taken {
                let position = state.require(before)?;
                let uid = state.new_uid();
                came_in.add(uid, moved.clone());
                let def = FeatureDef::RemoveBody(RemoveBodyDef::new(moved));
                let entry = FeatureEntry {
                    uid,
                    name: state.default_name(RemoveBodyDef::<ParamId>::BASE_NAME),
                    suppressed: false,
                    component: from,
                    def,
                };
                state.features.insert(position, Arc::new(entry));
                state.marker += 1;
            }
            // The base feature where its first feature was, or one that made
            // it or a component in it: what stands on its bodies comes after it.
            let uid = state.new_uid();
            let position = state
                .features
                .iter()
                .position(|f| removed.contains(&f.uid) || made_by.contains(&f.uid))
                .unwrap_or(state.marker)
                .min(state.marker);
            // An empty component's link holds no bodies yet, as a linked
            // design's component without bodies of its own (mitcad#6002).
            let empty = base_bodies.is_empty();
            let def = FeatureDef::Base(BaseDef {
                source: Some(file_label(&link.path)),
                linked_tree: empty,
                ..BaseDef::new(base_bodies.clone())
            });
            let entry = FeatureEntry {
                uid,
                name: state.default_name(BaseDef::<ParamId>::BASE_NAME),
                suppressed: false,
                component,
                def,
            };
            state.features.insert(position, Arc::new(entry));
            state.marker += 1;
            // Not made by a feature any more, so removing its features
            // keeps it.
            if let Some(c) = state.assembly.component_mut(component) {
                c.created_by = None;
                c.created_for = None;
            }
            // The link's bodies take the bindings of its bodies (mitcad#6713).
            state.keep_carried_binding_params(&removed, bodies.iter().map(|b| &b.attributes));
            state.remove_features(&removed);
            for c in &only {
                state.assembly.remove(*c);
            }
            state.assembly.occurrences.retain(|o| o.parent != component);
            if let Some(c) = state.assembly.component_mut(component) {
                c.link = Some(ExternalLink {
                    feature: uid,
                    ..link.clone()
                });
                c.take_given(given.clone());
            }
            // Its bodies keep their names, as an inserted link's have the
            // names of its design (mitcad#7723).
            state.give_new_link_names(uid);
            super::mounts::add_linked_mounts(state, component, mounts)?;
            // Its bodies' attributes on the base feature's bodies, and what
            // refers to them from outside renamed to them.
            // What is seen in it is its body with every face, also those a
            // feature that stays made: of a part placed outside it too.
            let mut renames = Renames::default();
            let mut inside_names = Renames::default();
            let mut first = 0u32;
            for ((index, body), [looks, materials]) in (0u32..).zip(&bodies).zip(&painted) {
                let linked = BodyUid::new(uid, index);
                renames
                    .bodies
                    .entry(body.body.to_string())
                    .or_insert_with(|| linked.to_string());
                let mut attributes = body.attributes.clone();
                attributes.face_appearances = linked_faces(uid, looks);
                attributes.face_materials = linked_faces(uid, materials);
                // As its linked design gives it (mitcad#6169).
                super::print_appearance::take_print_appearance(
                    &mut attributes,
                    body.print.as_ref().map(|print| {
                        print.named(|f| Some(linked_face(uid, first.checked_add(f)?)))
                    }),
                );
                let goes = |f: FeatureUid| removed.contains(&f);
                // A body of a component that goes is seen nowhere else, so
                // each face named beside it is the link's, also one it had
                // before it came in (mitcad#7791).
                let nowhere_else = holders
                    .get(&body.body)
                    .is_some_and(|c| *c == component || only.contains(c));
                let its = |f: FeatureUid| nowhere_else || goes(f);
                inside_names.add_own_faces(body.body, uid, first, &body.faces, &|_| true)?;
                renames.add_own_faces(body.body, uid, first, &body.faces, &its)?;
                inside_names.add_faces(uid, first, &body.faces, &|_| true)?;
                first = renames.add_faces(uid, first, &body.faces, &goes)?;
                if !attributes.is_default() {
                    state.body_attributes.insert(linked, attributes);
                }
            }
            inside_names.bodies.clone_from(&renames.bodies);
            let outer: Vec<FeatureUid> = state
                .features
                .iter()
                .filter(|f| f.uid != uid)
                .map(|f| f.uid)
                .collect();
            let assembly = state.assembly.clone();
            // An occurrence path through the component ends at its
            // occurrence: the occurrences placed in it are gone.
            let cut = |path: &[OccurrenceUid]| -> Option<Vec<OccurrenceUid>> {
                let at = path
                    .iter()
                    .position(|o| a.occurrence(*o).is_some_and(|o| o.component == component))?;
                if at + 1 == path.len() || assembly.occurrence(path[at]).is_none() {
                    return None;
                }
                Some(path[..=at].to_vec())
            };
            let through = |text: &str| -> Option<String> {
                cut(occurrence_path(text)?.as_slice()).map(|path| OccurrencePath(path).to_string())
            };
            // The body link maps are keyed by body and their links' sources
            // are no plain texts (mitcad#1144): a link seen in the component
            // (at or through its occurrence) follows the base feature's body.
            let seen_in = |link: &OccurrenceLink| {
                link.source
                    .0
                    .iter()
                    .any(|o| a.occurrence(*o).is_some_and(|o| o.component == component))
            };
            let body = |b: BodyUid, link: &OccurrenceLink| {
                if !seen_in(link) {
                    return None;
                }
                renames
                    .bodies
                    .get(&b.to_string())
                    .and_then(|text| text.parse::<BodyUid>().ok())
            };
            // What stands before a body came into the component goes on naming
            // it where it was (mitcad#7787).
            let early: Vec<(usize, Renames)> = came_in
                .spans(state)
                .into_iter()
                .map(|(last, bodies)| (last, renames.without(&bodies)))
                .collect();
            for f in outer {
                let Some(position) = state.position(f) else {
                    continue;
                };
                let before = early.iter().find(|(last, _)| position <= *last);
                let renames = before.map_or(&renames, |(_, early)| early);
                let renamed = {
                    let entry = &state.features[position];
                    // A sketch may name a face without its body.
                    let sees_it =
                        before.is_none() && entry.def.links().iter().any(|l| seen_in(l.link));
                    let rename = |text: &str, body: Option<&str>| {
                        through(text).or_else(|| {
                            // A body made from one of its bodies (mitcad#7702).
                            let itself = body.is_some_and(|b| !renames.bodies.contains_key(b));
                            itself
                                .then(|| made.text(text, body, Some(f), &inside_names))
                                .flatten()
                                .unwrap_or_else(|| renames.text_beside(text, body))
                        })
                    };
                    let mapped = edit_def(&entry.def, &mut |value| {
                        let changed = rename_beside(value, &rename);
                        (sees_it && inside_names.follow_bodiless(value)) || changed
                    })?;
                    let changed = mapped.is_some();
                    let mut def = mapped.unwrap_or_else(|| entry.def.clone());
                    if !relink(&mut def, &body, &cut) && !changed {
                        continue;
                    }
                    FeatureEntry {
                        def,
                        ..(**entry).clone()
                    }
                };
                state.features[position] = Arc::new(renamed);
            }
            // The annotations on its bodies follow them too; one on a part
            // placed outside it stays there (mitcad#6512).
            let seen = SeenThrough {
                a: &a,
                component,
                only: &only,
                through: &through,
                renames: &renames,
                inside: &inside_names,
                made,
            };
            let rename = |value: &mut Value| seen.value(value, Seen::Unsaid);
            for annotation in &mut state.annotations {
                change_picks(annotation, &rename)?;
            }
            // What a body made from one of its bodies keeps by its faces'
            // names (mitcad#7708).
            state.follow_made_settings(made, &inside_names, Some(uid), &|face, body| {
                renames.name(face, Some(&body.to_string()))
            });
            // And what is kept beside the timeline (mitcad#1318,
            // mitcad#6508).
            let taken: Vec<TakenBody> = (0u32..)
                .zip(&bodies)
                .map(|(index, body)| TakenBody {
                    below: body.below.clone(),
                    sources: vec![body.body],
                    body: BodyUid::new(uid, index),
                })
                .collect();
            let sources = taken
                .iter()
                .flat_map(|t| t.sources.iter().copied())
                .collect();
            state.settle_overlap_places(&overlap_bases, &sources);
            state.take_in(&taken_in, &taken);
            // (Another component's drawing shows none of its bodies.)
            let shows = |drawn: ComponentUid| subtree(&a, drawn).contains(&component);
            state.follow_renamed(&rename, &shows, &standing);
            Ok((label.clone(), ()))
        };
        let made = self.made_names(&mut |state, made| edit(state, made).map(|_| ()))?;
        self.apply(|state| edit(state, &made))?;
        self.hold_images(&images);
        self.hold_turns(&turning);
        Ok(())
    }
}

/// Renames what is kept beside the timeline when a component is replaced
/// by a link (mitcad#6508), each reference by the occurrence path beside
/// it: a body of a component that was inside the replaced one and stays in
/// the design, placed elsewhere too, is still itself there.
struct SeenThrough<'a> {
    /// The assembly before the change.
    a: &'a Assembly,
    component: ComponentUid,
    /// The components that go with it.
    only: &'a BTreeSet<ComponentUid>,
    /// A path's text into it, ending at its occurrence.
    through: &'a dyn Fn(&str) -> Option<String>,
    /// Its bodies, and the faces whose features go with it.
    renames: &'a Renames,
    /// Its bodies with every face of them.
    inside: &'a Renames,
    /// The faces of bodies made from its bodies.
    made: &'a MadeNames,
}

/// Where the path beside a reference has it seen.
#[derive(Clone, Copy)]
#[doc(hidden)]
pub enum Seen {
    /// In the component: what is there is the link's now.
    Inside,
    /// Outside it: a body is still itself, and a face it took from the
    /// component has the link's name.
    Outside,
    /// No path.
    Unsaid,
}

impl SeenThrough<'_> {
    fn seen(&self, path: &[OccurrenceUid]) -> Seen {
        if self.leads_in(path) {
            Seen::Inside
        } else {
            Seen::Outside
        }
    }

    /// The new text of a reference on `body`, the one beside it.
    #[doc(hidden)]
    pub fn text(&self, text: &str, body: Option<&str>, seen: Seen) -> Option<String> {
        (self.through)(text).or_else(|| {
            // A body made from one of its bodies (mitcad#7702).
            let itself = matches!(seen, Seen::Outside)
                || body.is_some_and(|b| !self.renames.bodies.contains_key(b));
            itself
                .then(|| self.made.text(text, body, None, self.inside))
                .flatten()
                .unwrap_or_else(|| match seen {
                    Seen::Inside => self.inside.text_beside(text, body),
                    Seen::Outside => self.renames.name(text, body),
                    Seen::Unsaid => self.renames.text_beside(text, body),
                })
        })
    }

    /// Whether a path leads to or into the component: through its
    /// occurrence, or from it (its own drawings').
    fn leads_in(&self, path: &[OccurrenceUid]) -> bool {
        let through = path.iter().any(|o| {
            self.a
                .occurrence(*o)
                .is_none_or(|o| o.component == self.component)
        });
        through || self.leads_from(path)
    }

    /// Whether it starts in the component or in one that goes with it.
    fn leads_from(&self, path: &[OccurrenceUid]) -> bool {
        path.first()
            .and_then(|o| self.a.occurrence(*o))
            .is_some_and(|o| o.parent == self.component || self.only.contains(&o.parent))
    }

    /// Renames the references in a JSON value, `seen` there unless a path
    /// beside them says otherwise; whether any changed.
    fn value(&self, value: &mut Value, seen: Seen) -> bool {
        self.walk(value, seen, None, Place::default())
    }

    /// [`Self::value`] of what stands at `at` in it, on `body` unless a body
    /// beside it says otherwise.
    fn walk(&self, value: &mut Value, seen: Seen, body: Option<&str>, at: Place) -> bool {
        match value {
            Value::String(text) if !text.starts_with(PARAM) => match self.text(text, body, seen) {
                Some(new) if new != *text => {
                    *text = new;
                    true
                }
                _ => false,
            },
            Value::Array(items) => {
                let path = items
                    .iter()
                    .find_map(|item| item.as_str().and_then(occurrence_path));
                let seen = path.map_or(seen, |path| self.seen(&path));
                let mut changed = false;
                for item in items {
                    changed |= self.walk(item, seen, body, at);
                }
                changed
            }
            Value::Object(fields) => {
                let at = at.within(fields);
                let named = def_json::body_beside(fields);
                let body = named.as_deref().or(body);
                let path = fields
                    .get("occurrence")
                    .and_then(Value::as_str)
                    .and_then(occurrence_path);
                let mut changed = false;
                // A body its own drawing shows inside it is its own now, and
                // so is the geometry its explode view takes a direction from.
                if path.as_ref().is_some_and(|path| self.leads_from(path))
                    && (fields.get("body").is_some_and(Value::is_string)
                        || fields.contains_key("geometry"))
                {
                    fields.insert("occurrence".to_owned(), Value::String(String::new()));
                    changed = true;
                }
                let seen = path.map_or(seen, |path| self.seen(&path));
                for (key, item) in fields.iter_mut() {
                    if let Some(at) = at.field(key, item) {
                        changed |= self.walk(item, seen, body, at);
                    }
                }
                changed
            }
            _ => false,
        }
    }
}

/// An annotation's picks (its two and its plane's) with the references
/// `rename` renames: their bodies, faces, edges, vertices and occurrences.
pub(super) fn rename_picks(
    annotation: &mut Annotation,
    rename: &dyn Fn(&str) -> Option<String>,
) -> Result<(), ModelError> {
    change_picks(annotation, &|value| rename_value(value, rename))
}

/// An annotation's picks with the references `change` renames in the JSON
/// form of each, its occurrence beside the names; it tells whether any
/// changed.
pub(super) fn change_picks(
    annotation: &mut Annotation,
    change: &dyn Fn(&mut Value) -> bool,
) -> Result<(), ModelError> {
    let name = annotation.name.clone();
    let picks = [
        Some(&mut annotation.a),
        annotation.b.as_mut(),
        annotation.plane.as_mut().and_then(|p| p.pick.as_mut()),
    ];
    for pick in picks.into_iter().flatten() {
        let mut value = serde_json::to_value(&*pick).map_err(|e| invalid(e.to_string()))?;
        if change(&mut value) {
            *pick = serde_json::from_value(value)
                .map_err(|e| invalid(format!("rename {name}: {e}")))?;
        }
    }
    Ok(())
}

/// The component and every component placed in it, through any depth.
#[doc(hidden)]
pub fn subtree(a: &Assembly, component: ComponentUid) -> BTreeSet<ComponentUid> {
    let mut inside = BTreeSet::from([component]);
    let mut todo = vec![component];
    while let Some(c) = todo.pop() {
        for o in a.children(c) {
            if inside.insert(o.component) {
                todo.push(o.component);
            }
        }
    }
    inside
}

/// The components inside `component` (`inside`, its subtree) that only it
/// holds, through any depth: they go with it when it is replaced by a link.
pub(super) fn only_held(
    a: &Assembly,
    component: ComponentUid,
    inside: &BTreeSet<ComponentUid>,
) -> BTreeSet<ComponentUid> {
    let mut only: BTreeSet<ComponentUid> =
        inside.iter().copied().filter(|c| *c != component).collect();
    loop {
        let kept: BTreeSet<ComponentUid> = only
            .iter()
            .copied()
            .filter(|c| {
                a.occurrences_of(*c)
                    .all(|o| o.parent == component || only.contains(&o.parent))
            })
            .collect();
        if kept.len() == only.len() {
            return only;
        }
        only = kept;
    }
}

/// The links of an outer feature's definition after Replace with a Link
/// (mitcad#1144), which the text renames cannot reach: the body link maps
/// are keyed by body, so a key is re-keyed by `body` (given the key and
/// its link, None: it stays), and every link's source and target take
/// the path `cut` gives (through the replaced component: ending at its
/// occurrence). True when anything changed. Discard History re-points
/// its outer links so too (mitcad#3720, `discard_history.rs`).
#[doc(hidden)]
pub fn relink(
    def: &mut FeatureDef,
    body: &dyn Fn(BodyUid, &OccurrenceLink) -> Option<BodyUid>,
    cut: &dyn Fn(&[OccurrenceUid]) -> Option<Vec<OccurrenceUid>>,
) -> bool {
    let shorten = |link: &mut OccurrenceLink| {
        let mut changed = false;
        for path in [&mut link.source, &mut link.target] {
            if let Some(shorter) = cut(path.0.as_slice()) {
                path.0 = shorter;
                changed = true;
            }
        }
        changed
    };
    let mut changed = false;
    // Every link of every feature alike (mitcad#6459).
    for place in def.link_places_mut() {
        match place {
            LinkPlaceMut::Bodies(links) => {
                for (key, mut link) in std::mem::take(links) {
                    let renamed = body(key, &link).unwrap_or(key);
                    changed |= renamed != key;
                    changed |= shorten(&mut link);
                    links.insert(renamed, link);
                }
            }
            LinkPlaceMut::Features(links) => {
                for link in links.values_mut() {
                    changed |= shorten(link);
                }
            }
            LinkPlaceMut::Origins(links) => {
                for link in links.values_mut() {
                    changed |= shorten(link);
                }
            }
            LinkPlaceMut::One(_, link) => changed |= shorten(link),
        }
    }
    changed
}

/// The features of the components `inside`.
fn inside_features(state: &DocState, inside: &BTreeSet<ComponentUid>) -> BTreeSet<FeatureUid> {
    state
        .features
        .iter()
        .filter(|f| inside.contains(&f.component))
        .map(|f| f.uid)
        .collect()
}

/// What the features inside still name outside after freezing: joints of
/// occurrences outside, a pattern's occurrences outside. One text each.
/// (A move's and a pattern's points picked outside are frozen, or left as
/// they are when they never resolved: mitcad#1069.) And the profiles and
/// paths left out of `references`, each with its reason (mitcad#7081):
/// their features still name the sketch or the curve outside, which the new
/// design does not have, or has another feature under the id of.
fn unfreezable(
    state: &DocState,
    path: &[OccurrenceUid],
    inside: &BTreeSet<ComponentUid>,
    references: &[CutReference],
) -> Vec<String> {
    let a = &state.assembly;
    let within = |o: OccurrenceUid| {
        path.contains(&o)
            || a.occurrence(o)
                .is_some_and(|o| inside.contains(&o.component) || inside.contains(&o.parent))
    };
    let mut left = Vec::new();
    for entry in &state.features[..state.marker] {
        if !inside.contains(&entry.component) {
            continue;
        }
        let used = match &entry.def {
            // Its context the copy places anew.
            FeatureDef::PatternAtPoints(p) => match &p.objects {
                PatternObjects::Components { occurrences } => occurrences
                    .iter()
                    .flat_map(|path| path.0.iter().copied())
                    .collect(),
                _ => Vec::new(),
            },
            // A mate that could not be frozen (mitcad#6486).
            FeatureDef::ShaftSpline(s) => s
                .mate_link
                .iter()
                .flat_map(|link| link.source.0.iter().copied())
                .collect(),
            FeatureDef::ShaftGroove(g) => g
                .mate_link
                .iter()
                .flat_map(|link| link.source.0.iter().copied())
                .collect(),
            def => crate::joints::occurrences_used(def),
        };
        if let Some(o) = used.into_iter().find(|o| !within(*o)) {
            left.push(format!("{} refers to {}", entry.name, a.occurrence_name(o)));
        }
    }
    left.extend(
        references
            .iter()
            .filter(|r| !r.frozen && matches!(r.kind, CutKind::Profile | CutKind::Path))
            .map(CutReference::message),
    );
    left
}

/// Suppresses the base feature that holds the copies (`copies`: the renames
/// to them) of bodies that never came in, as the feature that would have
/// brought them did not run (mitcad#7791): the component does not show them.
fn suppress_copy(state: &mut DocState, copies: &[Renames]) -> Result<(), ModelError> {
    let copy = copies
        .iter()
        .flat_map(|copy| copy.bodies.values())
        .find_map(|body| body.parse::<BodyUid>().ok());
    if let Some(copy) = copy {
        let position = state.require(copy.feature)?;
        let entry = (*state.features[position]).clone();
        state.features[position] = Arc::new(FeatureEntry {
            suppressed: true,
            ..entry
        });
    }
    Ok(())
}

/// The bodies of other components a definition reads (those whose links
/// are `outside`), taken out of it: a seat's shaft, an extrusion's or a
/// revolution's objects, a sweep's bodies, a split's and a combine's tools,
/// a derive's bodies, a weld's parts, the faces a 3D sketch's points lie on
/// and its relations take as planes, and the bodies a body transfer moves
/// in, with that transfer's own conversion (`Some`). Construction geometry,
/// Flex items and references are frozen as they are instead.
fn take_outside_bodies(
    def: &mut FeatureDef,
    outside: &dyn Fn(&OccurrenceLink) -> bool,
) -> (Vec<(BodyUid, OccurrenceLink)>, Option<Option<Transform>>) {
    let mut bodies: Vec<(BodyUid, OccurrenceLink)> = Vec::new();
    let mut transfer: Option<Option<Transform>> = None;
    if let Some((body, link)) = def.seat_link().map(|(b, l)| (b, l.clone()))
        && outside(&link)
    {
        bodies.push((body, link));
        clear_seat_link(def);
    }
    match def {
        FeatureDef::ConstructionPlane(_)
        | FeatureDef::ConstructionAxis(_)
        | FeatureDef::ConstructionPoint(_)
        | FeatureDef::Flex(_)
        | FeatureDef::ReferenceFaces(_)
        | FeatureDef::ReferenceEdges(_) => return (bodies, transfer),
        FeatureDef::Combine(combine) => {
            for tool in &mut combine.tools {
                if let Some(link) = tool.link.clone().filter(|l| outside(l)) {
                    bodies.push((tool.body, link));
                    tool.link = None;
                }
            }
        }
        FeatureDef::BodyTransfer(moved) if outside(&moved.link) => {
            for body in &moved.bodies {
                bodies.push((*body, moved.link.clone()));
            }
            transfer = Some(moved.transform);
        }
        FeatureDef::SpatialSketch(sketch) => {
            super::spatial_links::take_outside_faces(sketch, outside, &mut bodies);
        }
        _ => {}
    }
    // Every map of links by body, of every feature alike (mitcad#6459).
    for place in def.link_places_mut() {
        if let LinkPlaceMut::Bodies(links) = place {
            take_links(links, outside, &mut bodies);
        }
    }
    // A weld's second part by a link of its own (mitcad#7511), after the
    // first one.
    if let FeatureDef::Weld(weld) = def
        && weld.other_link.as_ref().is_some_and(outside)
        && let Some(link) = weld.other_link.take()
    {
        bodies.push((weld.other, link));
    }
    (bodies, transfer)
}

/// The bodies of other components a definition reads.
fn outside_bodies(
    def: &FeatureDef,
    outside: &dyn Fn(&OccurrenceLink) -> bool,
) -> BTreeSet<BodyUid> {
    let mut copy = def.clone();
    take_outside_bodies(&mut copy, outside)
        .0
        .into_iter()
        .map(|(body, _)| body)
        .collect()
}

/// A body of another component as a feature of the saved component reads
/// it: read the same way again, it takes the same frozen copy.
#[derive(Debug, PartialEq)]
struct FrozenKey {
    body: BodyUid,
    link: OccurrenceLink,
    /// The reader's component, whose coordinates the copy is in.
    component: ComponentUid,
    /// The feature whose result the reader sees.
    maker: Option<FeatureUid>,
}

/// Body links of a definition whose geometry is outside, taken out of it.
fn take_links(
    links: &mut BTreeMap<BodyUid, OccurrenceLink>,
    outside: &dyn Fn(&OccurrenceLink) -> bool,
    out: &mut Vec<(BodyUid, OccurrenceLink)>,
) {
    let cut: Vec<BodyUid> = links
        .iter()
        .filter(|(_, link)| outside(link))
        .map(|(body, _)| *body)
        .collect();
    for body in cut {
        if let Some(link) = links.remove(&body) {
            out.push((body, link));
        }
    }
}

/// A pulley's, gear's or bearing's seat on its own component's body now.
fn clear_seat_link(def: &mut FeatureDef) {
    let seat = match def {
        FeatureDef::Pulley(p) => p.seat.as_mut(),
        FeatureDef::Gear(g) => g.seat.as_mut(),
        FeatureDef::PrintableBearing(b) => b.seat.as_mut(),
        _ => None,
    };
    if let Some(seat) = seat {
        seat.link = None;
    }
}

/// A Move/Copy frame's point and the unit directions of its Z and X axes
/// (`None` for one left out), from [`Document::frame_parts_now`].
type FrameParts = ([f64; 3], Option<[f64; 3]>, Option<[f64; 3]>);

pub(super) fn note(
    references: &mut Vec<CutReference>,
    entry: &FeatureEntry,
    kind: CutKind,
    target: String,
    frozen: bool,
) {
    references.push(CutReference {
        feature: entry.uid,
        feature_name: entry.name.clone(),
        kind,
        target,
        frozen,
        reason: None,
    });
}

/// [`note`] of a reference frozen, or left out for `reason` (in words)
/// when given (mitcad#5456).
pub(super) fn note_left_out(
    references: &mut Vec<CutReference>,
    entry: &FeatureEntry,
    kind: CutKind,
    target: String,
    reason: Option<&str>,
) {
    note(references, entry, kind, target, reason.is_none());
    if let Some(last) = references.last_mut() {
        last.reason = reason.map(str::to_owned);
    }
}

/// The copied features keep their names in the new design (the copier
/// keeps them too since mitcad#3831; this stays so that the new design's
/// names do not depend on it).
fn keep_names(design: &mut DocState, source: &DocState, copy: &ComponentCopy) {
    for (from, to) in &copy.features {
        let (Some(name), Some(position)) = (
            source.entry(*from).map(|e| e.name.clone()),
            design.position(*to),
        ) else {
            continue;
        };
        let entry = &design.features[position];
        if entry.name != name {
            let renamed = FeatureEntry {
                name,
                ..(**entry).clone()
            };
            design.features[position] = Arc::new(renamed);
        }
    }
}

/// The copied bodies keep the names `names` gives them (a copy into a
/// document is named after its next recompute; the new design is written
/// from its state).
fn keep_body_names(design: &mut DocState, names: &BTreeMap<BodyUid, String>, copy: &ComponentCopy) {
    for (body, name) in names {
        if let Some(feature) = copy.features.get(&body.feature) {
            design
                .body_names
                .insert(BodyUid::new(*feature, body.index), name.clone());
        }
    }
}

/// Linked and library components inside the saved one stay linked: their
/// copies keep the link (its path recorded from the new file's folder;
/// one shown by its envelope with its detail size and its joints' kept
/// frames), the library record and BUILD's record.
fn keep_links(
    design: &mut DocState,
    source: &DocState,
    copy: &ComponentCopy,
    from: Option<&Path>,
    to: Option<&Path>,
) -> Result<(), ModelError> {
    for (original, copied) in &copy.occurrences {
        let (Some(o), Some(c)) = (
            source.assembly.occurrence(*original),
            design.assembly.occurrence(*copied),
        ) else {
            continue;
        };
        let target = c.component;
        let Some(def) = source.assembly.component(o.component).cloned() else {
            continue;
        };
        let link = def.link.as_ref().map(|l| {
            let resolved = resolve_path(&l.path, from);
            let resolved = std::path::absolute(&resolved).unwrap_or(resolved);
            ExternalLink {
                path: recorded_link_path(&resolved.to_string_lossy(), &resolved, to),
                digest: l.digest.clone(),
                feature: copy.features.get(&l.feature).copied().unwrap_or(l.feature),
                envelope: l.envelope,
                // The joints' kept frames on the design's geometry
                // (mitcad#1276), named as the copied joints name it; the
                // frames are in the component's own coordinates
                // (mitcad#1319).
                frames: l
                    .frames
                    .iter()
                    .map(|f| EnvelopeFrame {
                        geometry: copy_geometry(&f.geometry, &copy.features),
                        frame: f.frame,
                        middle: f.middle,
                    })
                    .collect(),
                looks: l.looks,
                grain: l.grain,
                given: l.given.clone(),
                // The parts it links (mitcad#2130) are named in the design it links.
                parts: l.parts.clone(),
                unlinked: l
                    .unlinked
                    .iter()
                    .map(|f| EnvelopeFrame {
                        geometry: copy_geometry(&f.geometry, &copy.features),
                        frame: f.frame,
                        middle: f.middle,
                    })
                    .collect(),
                // Its components, occurrences and joints (mitcad#2209), as
                // copied.
                tree: l
                    .tree
                    .as_ref()
                    .map(|t| super::link_tree::copied_tree(t, source, design, copy)),
                // A board's options go with it (mitcad#2648).
                board: l.board,
                // The features standing for the sketches and construction
                // geometry of a design without bodies (mitcad#3537), as
                // copied.
                references: l
                    .references
                    .as_ref()
                    .map(|r| super::link_references::copied(r, &copy.features)),
                // Its component is copied with its policy (mitcad#6600).
                policy: l.policy,
                // In the names of the design it links (mitcad#7242).
                overlaps: l.overlaps.clone(),
                masses: l.masses.clone(),
                // What failed there when it was last read (mitcad#7658).
                failures: l.failures.clone(),
                // It is copied with its name (mitcad#7917).
                naming: l.naming.clone(),
            }
        });
        if let Some(c) = design.assembly.component_mut(target) {
            if c.link.is_none() {
                c.link = link;
            }
            if c.library.is_none() {
                c.library = def.library.clone();
                // What its row set, by its parameters there (mitcad#8163).
                c.row_dimensions =
                    source.copied_row_dimensions(&def.row_dimensions, &copy.parameters);
            }
            if c.build.is_none() {
                c.build = def.build.clone();
            }
        }
        // The user parameters a skeleton gives (mitcad#6566) follow it in
        // the new design too.
        design.copy_linked_parameters(source, o.component, target, copy)?;
    }
    Ok(())
}

/// The copied views of linked designs' drawings name the copies of their
/// linked components again (mitcad#6487), which stay linked here
/// ([`keep_links`]).
fn name_linked_views(design: &mut DocState, copy: &ComponentCopy) {
    for (drawing, view, component) in &copy.linked_views {
        let linked = design
            .assembly
            .component(*component)
            .is_some_and(|c| c.link.is_some());
        if !linked {
            continue;
        }
        let Some(drawing) = design.drawings.iter_mut().find(|d| d.uid == *drawing) else {
            continue;
        };
        let kept = drawing
            .sheets
            .iter_mut()
            .flat_map(|s| s.linked.iter_mut())
            .find(|l| l.id == *view);
        if let Some(kept) = kept {
            kept.component = Some(*component);
        }
    }
}

/// `O1/O4`: an occurrence path's text; None for any other text.
#[doc(hidden)]
pub fn occurrence_path(text: &str) -> Option<Vec<OccurrenceUid>> {
    if text.is_empty() {
        return None;
    }
    text.split('/')
        .map(|part| part.parse::<OccurrenceUid>().ok())
        .collect()
}

/// New names of bodies and faces: bodies by their uid's text, faces by
/// their canonical name.
#[derive(Debug, Default, Clone)]
#[doc(hidden)]
pub struct Renames {
    pub bodies: HashMap<String, String>,
    /// For a face named without its body: its name on the first body that
    /// has it.
    faces: HashMap<String, FaceName>,
    /// The faces of each body, by the body's uid as text: two may have one
    /// of the same name, as both halves of a split have the cut face
    /// (mitcad#7689).
    own_faces: HashMap<String, HashMap<String, FaceName>>,
}

/// Bodies that came into a component from outside, by the feature that made
/// it (Create Components from Bodies) or by a body transfer, each with the
/// Remove Body that takes it out there once the component's history goes.
/// A body has the same id before and after it came in: up to its Remove Body
/// the timeline names the old one (mitcad#7787).
#[derive(Debug, Default)]
#[doc(hidden)]
pub struct CameIn(Vec<(FeatureUid, Vec<BodyUid>)>);

impl CameIn {
    /// `remover` takes `bodies` out.
    #[doc(hidden)]
    pub fn add(&mut self, remover: FeatureUid, bodies: Vec<BodyUid>) {
        self.0.push((remover, bodies));
    }

    /// The parts of the timeline before the last body came in, in order:
    /// where each ends (its Remove Body's place) and the bodies that had not
    /// come in there. After the last one all had.
    #[doc(hidden)]
    pub fn spans(&self, state: &DocState) -> Vec<(usize, BTreeSet<BodyUid>)> {
        let mut places: Vec<(usize, &[BodyUid])> = self
            .0
            .iter()
            .filter_map(|(remover, bodies)| Some((state.position(*remover)?, bodies.as_slice())))
            .collect();
        places.sort_by_key(|(at, _)| *at);
        (0..places.len())
            .map(|i| {
                let later = places[i..].iter().flat_map(|(_, bodies)| *bodies);
                (places[i].0, later.copied().collect())
            })
            .collect()
    }
}

impl Renames {
    pub(super) fn is_empty(&self) -> bool {
        self.bodies.is_empty() && self.faces.is_empty()
    }

    /// These renames where `bodies` are still themselves ([`CameIn`]).
    #[doc(hidden)]
    pub fn without(&self, bodies: &BTreeSet<BodyUid>) -> Self {
        let mut names = self.clone();
        for body in bodies {
            let body = body.to_string();
            names.bodies.remove(&body);
            names.own_faces.remove(&body);
        }
        names
    }

    /// Adds the renames of `other` that this one has no rename for.
    pub(super) fn merge(&mut self, other: &Renames) {
        for (old, new) in &other.bodies {
            self.bodies
                .entry(old.clone())
                .or_insert_with(|| new.clone());
        }
        for (old, new) in &other.faces {
            self.faces.entry(old.clone()).or_insert_with(|| new.clone());
        }
        for (body, faces) in &other.own_faces {
            self.own_faces
                .entry(body.clone())
                .or_insert_with(|| faces.clone());
        }
    }

    /// The faces of a body of the base feature `uid`, named from
    /// `first`, by the names they had; names of features `keep` refuses
    /// stay. Returns the next body's first face.
    #[doc(hidden)]
    pub fn add_faces(
        &mut self,
        uid: FeatureUid,
        first: u32,
        faces: &[Vec<String>],
        keep: &dyn Fn(FeatureUid) -> bool,
    ) -> Result<u32, ModelError> {
        let mut next = first;
        for names in faces {
            let name = FaceName::new(uid, "import", Some(RoleKey::Index(next)));
            for old in names {
                let (key, feature) = match FaceName::from_str(old) {
                    Ok(face) => (face.to_string(), Some(face.feature)),
                    Err(_) => (old.clone(), None),
                };
                if feature.is_none_or(keep) {
                    self.faces.entry(key).or_insert_with(|| name.clone());
                }
            }
            next = next
                .checked_add(1)
                .ok_or_else(|| invalid("too many faces"))?;
        }
        Ok(next)
    }

    /// The faces of `body`, as [`Self::add_faces`] takes them, for what
    /// names one beside the body ([`Self::text_beside`]).
    #[doc(hidden)]
    pub fn add_own_faces(
        &mut self,
        body: BodyUid,
        uid: FeatureUid,
        first: u32,
        faces: &[Vec<String>],
        keep: &dyn Fn(FeatureUid) -> bool,
    ) -> Result<u32, ModelError> {
        let mut its = Self::default();
        let next = its.add_faces(uid, first, faces, keep)?;
        self.own_faces.entry(body.to_string()).or_insert(its.faces);
        Ok(next)
    }

    /// The new name of a face named without its body, on the first body that
    /// has it: its own ([`Self::whole`]), else the name with the faces in
    /// its key renamed, as a fillet's face is named after the edge it rounds
    /// (mitcad#7676).
    pub(super) fn face(&self, face: &FaceName) -> Option<FaceName> {
        self.face_beside(face, None)
    }

    /// A face's new name on `body`, when that is known and has it, else as
    /// [`Self::face`] tells it, the faces in its key on `body` too.
    pub(super) fn face_beside(&self, face: &FaceName, body: Option<&str>) -> Option<FaceName> {
        let own = body.and_then(|body| self.own_faces.get(body));
        own.and_then(|own| new_face(own, face))
            .or_else(|| self.whole(face))
            .or_else(|| in_key(face, &|inner| self.face_beside(inner, body)))
    }

    /// The faces of each body, by the names they had, by the body's uid as
    /// text.
    pub(super) fn bodies_faces(&self) -> &HashMap<String, HashMap<String, FaceName>> {
        &self.own_faces
    }

    /// The new name of a face that is renamed itself, or of a piece of one.
    pub(super) fn whole(&self, face: &FaceName) -> Option<FaceName> {
        new_face(&self.faces, face)
    }

    /// Whether a name is of a face here, or of one named after one of them
    /// (`F7:inst1(F4:split)`).
    pub(super) fn mentions(&self, name: &TopoName) -> bool {
        match name {
            TopoName::Face(face) => self.mentions_one(std::slice::from_ref(face)),
            TopoName::Edge(edge) => self.mentions_one(edge.faces()),
            TopoName::Vertex(vertex) => self.mentions_one(vertex.faces()),
        }
    }

    fn mentions_one(&self, faces: &[FaceName]) -> bool {
        faces.iter().any(|face| {
            new_face(&self.faces, face).is_some()
                || match &face.key {
                    Some(RoleKey::Face(inner)) => self.mentions_one(std::slice::from_ref(&**inner)),
                    Some(RoleKey::Edge(edge)) => self.mentions_one(edge.faces()),
                    Some(RoleKey::Vertex(vertex)) => self.mentions_one(vertex.faces()),
                    _ => false,
                }
        })
    }

    /// The new name of a face by the very name that a face of the shape had;
    /// None for another one, such as the whole of a face that is in pieces
    /// there, a piece of one that is not, or one renamed since
    /// (mitcad#7680).
    #[doc(hidden)]
    pub fn same_face(&self, face: &str) -> Option<String> {
        let face = FaceName::from_str(face).ok()?;
        self.faces.get(&face.to_string()).map(ToString::to_string)
    }

    /// The new text of a reference: a body's uid, a face's, an edge's or a
    /// vertex's name; None when it stays.
    #[doc(hidden)]
    pub fn text(&self, text: &str) -> Option<String> {
        self.text_beside(text, None)
    }

    /// [`Self::text`] of a reference that stands beside `body` (its uid
    /// before the change, as text): a face, an edge or a vertex of that very
    /// body.
    #[doc(hidden)]
    pub fn text_beside(&self, text: &str, body: Option<&str>) -> Option<String> {
        if let Some(body) = self.bodies.get(text) {
            return Some(body.clone());
        }
        self.name(text, body)
    }

    /// Renames the faces, edges and vertices that a JSON value names without
    /// their body (a sketch's plane and projections may, and mean any body
    /// of the component they are seen in); whether any changed.
    #[doc(hidden)]
    pub fn follow_bodiless(&self, value: &mut Value) -> bool {
        rename_beside(value, &|text, body| match body {
            None => self.name(text, None),
            Some(_) => None,
        })
    }

    /// The new text of a face's, an edge's or a vertex's name on `body`;
    /// None when it stays, and for a body.
    fn name(&self, text: &str, body: Option<&str>) -> Option<String> {
        let name = text.parse::<TopoName>().ok()?;
        renamed_topo(&name, &|face| self.face_beside(face, body)).map(|n| n.to_string())
    }

    /// The features `uids` of `state`, their references renamed.
    fn apply(&self, state: &mut DocState, uids: &[FeatureUid]) -> Result<(), ModelError> {
        for uid in uids {
            let Some(position) = state.position(*uid) else {
                continue;
            };
            let renamed = {
                let entry = &state.features[position];
                let rename = |text: &str, body: Option<&str>| self.text_beside(text, body);
                match edit_def(&entry.def, &mut |value| rename_beside(value, &rename))? {
                    Some(def) => FeatureEntry {
                        def,
                        ..(**entry).clone()
                    },
                    None => continue,
                }
            };
            state.features[position] = Arc::new(renamed);
        }
        Ok(())
    }
}

/// The new name of a face, an edge or a vertex by those that `new` gives
/// its faces; None when all of them stay.
pub(super) fn renamed_topo(
    name: &TopoName,
    new: &dyn Fn(&FaceName) -> Option<FaceName>,
) -> Option<TopoName> {
    match name {
        TopoName::Face(face) => new(face).map(TopoName::Face),
        TopoName::Edge(edge) => {
            let [a, b] = edge.faces();
            let (new_a, new_b) = (new(a), new(b));
            if new_a.is_none() && new_b.is_none() {
                return None;
            }
            let mut renamed = EdgeName::new(
                new_a.unwrap_or_else(|| a.clone()),
                new_b.unwrap_or_else(|| b.clone()),
            );
            if let Some(k) = edge.index {
                renamed = renamed.with_index(k);
            }
            Some(TopoName::Edge(renamed))
        }
        TopoName::Vertex(vertex) => {
            let faces: Vec<Option<FaceName>> = vertex.faces().iter().map(new).collect();
            if faces.iter().all(Option::is_none) {
                return None;
            }
            let mut renamed = VertexName::new(
                faces
                    .into_iter()
                    .zip(vertex.faces())
                    .map(|(new, old)| new.unwrap_or_else(|| old.clone())),
            )?;
            if let Some(k) = vertex.index {
                renamed = renamed.with_index(k);
            }
            Some(TopoName::Vertex(renamed))
        }
    }
}

/// The name of a face with the faces in its key renamed by `new`; None when
/// all of them stay.
fn in_key(face: &FaceName, new: &dyn Fn(&FaceName) -> Option<FaceName>) -> Option<FaceName> {
    let key = match face.key.as_ref()? {
        // Named in the ids of elsewhere (`FaceName::features`).
        RoleKey::Face(_) if face.role == "part" || face.role == REPLACED_ROLE => return None,
        RoleKey::Face(inner) => RoleKey::Face(Box::new(new(inner)?)),
        RoleKey::Edge(edge) => match renamed_topo(&TopoName::Edge((**edge).clone()), new)? {
            TopoName::Edge(edge) => RoleKey::Edge(Box::new(edge)),
            _ => return None,
        },
        RoleKey::Vertex(vertex) => {
            match renamed_topo(&TopoName::Vertex((**vertex).clone()), new)? {
                TopoName::Vertex(vertex) => RoleKey::Vertex(Box::new(vertex)),
                _ => return None,
            }
        }
        _ => return None,
    };
    Some(FaceName {
        key: Some(key),
        ..face.clone()
    })
}

/// The new name of a face in `faces`, by its canonical name.
pub(super) fn new_face(faces: &HashMap<String, FaceName>, face: &FaceName) -> Option<FaceName> {
    if let Some(found) = faces.get(&face.to_string()) {
        return Some(found.clone());
    }
    // A piece of a face split later keeps the piece numbers it got then.
    (0..face.split.len()).rev().find_map(|had| {
        let mut whole = face.clone();
        whole.split.truncate(had);
        let mut found = faces.get(&whole.to_string())?.clone();
        found.split.extend(&face.split[had..]);
        Some(found)
    })
}

/// The faces of `maker` named after another sketch's curves
/// (`F5:side(s4.c1)`, a profile of curves of several sketches) named after
/// those of its copy (`sketches`) in the features `later` (mitcad#7081).
fn rename_walls(
    state: &mut DocState,
    maker: FeatureUid,
    sketches: &HashMap<FeatureUid, FeatureUid>,
    later: &[FeatureUid],
) -> Result<(), ModelError> {
    if sketches.is_empty() {
        return Ok(());
    }
    let ids: HashMap<String, String> = sketches
        .iter()
        .map(|(sketch, copy)| (sketch.to_string(), copy.to_string()))
        .collect();
    let made = format!("{maker}:");
    for uid in later {
        let Some(position) = state.position(*uid) else {
            continue;
        };
        let entry = &state.features[position];
        let renamed = rename_def(&entry.def, &|text| {
            text.contains(&made).then(|| remap_reference(text, &ids))
        })?;
        if let Some(def) = renamed {
            let entry = FeatureEntry {
                def,
                ..(**entry).clone()
            };
            state.features[position] = Arc::new(entry);
        }
    }
    Ok(())
}

/// A definition with the references `rename` renames, in its JSON form
/// (as `copy.rs` maps a copy's); None when none changed.
fn rename_def(
    def: &FeatureDef,
    rename: &dyn Fn(&str) -> Option<String>,
) -> Result<Option<FeatureDef>, ModelError> {
    edit_def(def, &mut |value| rename_value(value, rename))
}

/// [`def_json::edit_def`] for a rename. Replace Component re-points other
/// features' picks so (mitcad#2677).
#[doc(hidden)]
pub fn edit_def(
    def: &FeatureDef,
    edit: &mut dyn FnMut(&mut Value) -> bool,
) -> Result<Option<FeatureDef>, ModelError> {
    def_json::edit_def(def, edit).map_err(|e| invalid(format!("rename: {e}")))
}

/// Renames the references in a JSON value (a definition's, a pick's) in
/// place ([`def_json::walk_references`]); whether any changed.
pub(super) fn rename_value(value: &mut Value, rename: &dyn Fn(&str) -> Option<String>) -> bool {
    rename_beside(value, &|text, _| rename(text))
}

/// [`rename_value`] with the body that stands beside each reference
/// ([`def_json::walk_beside`]).
fn rename_beside(value: &mut Value, rename: &dyn Fn(&str, Option<&str>) -> Option<String>) -> bool {
    def_json::walk_beside(value, &mut |text, body| match rename(text, body) {
        Some(new) if new != *text => {
            *text = new;
            true
        }
        _ => false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_edges_and_vertices_follow_the_frozen_copy() {
        let mut renames = Renames::default();
        renames
            .bodies
            .insert("F3.b0".to_owned(), "F9.b0".to_owned());
        let next = renames
            .add_faces(
                FeatureUid(9),
                0,
                &[
                    vec!["F3:top".to_owned()],
                    vec!["F3:bottom".to_owned()],
                    vec!["F5:fillet".to_owned()],
                    vec!["F3:side#1".to_owned()],
                ],
                &|f| f != FeatureUid(5),
            )
            .unwrap();
        assert_eq!(next, 4);
        assert_eq!(renames.text("F3.b0").as_deref(), Some("F9.b0"));
        assert_eq!(renames.text("F3:top").as_deref(), Some("F9:import(0)"));
        // A piece of a face split later.
        assert_eq!(renames.text("F3:top#1").as_deref(), Some("F9:import(0)#1"));
        // A piece of that piece, and of a face that was a piece already.
        assert_eq!(
            renames.text("F3:top#1#2").as_deref(),
            Some("F9:import(0)#1#2")
        );
        assert_eq!(
            renames.text("F3:side#1#2").as_deref(),
            Some("F9:import(3)#2")
        );
        // A face of the component's own feature stays.
        assert_eq!(renames.text("F5:fillet"), None);
        // One named after a frozen edge is named after the copy's.
        assert_eq!(
            renames.text("F6:fillet(E{F3:bottom|F3:top})#1").as_deref(),
            Some("F6:fillet(E{F9:import(0)|F9:import(1)})#1")
        );
        // A derived part's face is named in the ids of its source.
        assert_eq!(renames.text("F6:part(F3:top)"), None);
        let edge = renames.text("E{F3:bottom|F3:top}").unwrap();
        assert_eq!(edge, "E{F9:import(0)|F9:import(1)}");
        // A vertex, the fillet's face in it kept.
        let vertex = VertexName::new(
            ["F9:import(1)", "F9:import(0)", "F5:fillet"].map(|f| f.parse().unwrap()),
        )
        .unwrap();
        assert_eq!(
            renames.text("V{F3:bottom|F3:top|F5:fillet}"),
            Some(vertex.to_string())
        );
        assert_eq!(renames.text("F4.b0"), None);
        assert_eq!(renames.text("Sketch1"), None);

        // Both halves of a split have the cut face: an edge and a vertex of
        // the second beside it follow its own faces, and without a body, or
        // beside one that is not renamed, the first's (mitcad#7689).
        let mut renames = Renames::default();
        let half = [vec!["F3:top".to_owned()], vec!["F4:split".to_owned()]];
        let mut first = 0;
        for body in [
            BodyUid::new(FeatureUid(3), 0),
            BodyUid::new(FeatureUid(4), 0),
        ] {
            renames
                .add_own_faces(body, FeatureUid(9), first, &half, &|_| true)
                .unwrap();
            first = renames
                .add_faces(FeatureUid(9), first, &half, &|_| true)
                .unwrap();
        }
        for (name, on_first, on_second) in [
            ("F4:split", "F9:import(1)", "F9:import(3)"),
            (
                "E{F3:top|F4:split}",
                "E{F9:import(0)|F9:import(1)}",
                "E{F9:import(2)|F9:import(3)}",
            ),
            (
                "V{F3:top|F4:split|F5:fillet}",
                "V{F5:fillet|F9:import(0)|F9:import(1)}",
                "V{F5:fillet|F9:import(2)|F9:import(3)}",
            ),
        ] {
            for body in [None, Some("F3.b0"), Some("F7.b0")] {
                let new = renames.text_beside(name, body);
                assert_eq!(new.as_deref(), Some(on_first), "{name} beside {body:?}");
            }
            let new = renames.text_beside(name, Some("F4.b0"));
            assert_eq!(new.as_deref(), Some(on_second), "{name}");
        }
    }
}
