// SPDX-License-Identifier: MIT
//! Copies of a component that keep sharing the components placed below it
//! (mitcad#4905). Make Unique copies a component with every component
//! placed in it, so that each copied feature is evaluated again although
//! its inputs are the same: a component placed below the copied one that
//! nothing makes differ between the two can stay what both place. The
//! `.f3d` import makes such copies where a design arranges what is inside
//! the occurrences of another document differently (mitcad#196): before,
//! each copy evaluated all of that document's features again.
//!
//! A component placed below is shared, with everything placed in it, when
//!
//! - none of the components the caller names (`copy_also`: those whose
//!   occurrences or bodies it treats one placement at a time; the `.f3d`
//!   import names those whose occurrences its captured positions place
//!   differently in different copies, not those every copy places alike,
//!   as a `capture_position` feature reads nothing around its component,
//!   mitcad#5174) is it or is placed in it,
//! - none of them is linked, made by a feature or given bodies by one,
//!   and none has a feature after the timeline marker (a copy takes the
//!   features before it only), and
//! - every feature in them read, in its last evaluation, only what is in
//!   them: their own features' outputs and bodies and the placements of
//!   the occurrences placed in them, and nothing of the assembly around
//!   them (an assembly read, a Position, a flexible occurrence's
//!   placements, a cut scope), so that its result is the same wherever
//!   they are placed. A feature without a result counts as reading the
//!   assembly. The placements of the occurrences that a feature's link
//!   to another component's geometry passes through on the part of its two
//!   paths from the root both share are not read of the assembly around
//!   (mitcad#5053): they cancel out of the link's transform
//!   (`links.rs`), so a sketch of a component that projects a sibling's
//!   edges is the same wherever their parent is placed.
//!
//! The others are copied as Make Unique copies them. What their features
//! read that is copied with them or shared is what the copied ones read, so
//! the copies take those results under their own names instead of being
//! evaluated (mitcad#5920, `recompute/copied.rs`); a feature that reads
//! something else is evaluated.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use super::copy::{CopySource, DrawnOn};
use super::{ComponentCopy, DocState, Document, ModelError, invalid};
use crate::assembly::Assembly;
use crate::features::FeatureDef;
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLinkExt;
use crate::recompute::{FeatureStatus, Read};

/// What the features of a component read outside the component.
#[derive(Default)]
struct Reach {
    /// The components whose features, bodies or occurrences they read,
    /// each with the first feature that reads it.
    components: BTreeMap<ComponentUid, FeatureUid>,
    /// They read the assembly around them, or nobody knows what they read:
    /// the first feature that does.
    around: Option<FeatureUid>,
}

impl Reach {
    /// A read by `feature` of what is in `component`; of nothing known,
    /// None.
    fn note(&mut self, feature: FeatureUid, component: Option<ComponentUid>) {
        match component {
            Some(c) => {
                self.components.entry(c).or_insert(feature);
            }
            None => self.read_around(feature),
        }
    }

    /// `feature` reads the assembly around the component.
    fn read_around(&mut self, feature: FeatureUid) {
        self.around.get_or_insert(feature);
    }
}

/// Why a copy that shares the components below it copies a component
/// ([`Document::sharing_blocker`], mitcad#4979): the rule of the module
/// documentation that the component, or the one placed in it named here,
/// breaks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SharingBlocker {
    /// The caller names it (`copy_also`).
    Named(ComponentUid),
    /// It is not in the design.
    Missing(ComponentUid),
    /// It is linked.
    Linked(ComponentUid),
    /// A feature makes it.
    MadeByFeature(ComponentUid),
    /// A feature gives it bodies of other components.
    GivenBodies(ComponentUid),
    /// The feature of it reads the assembly around it, has no result or
    /// comes after the timeline marker.
    ReadsAround(ComponentUid, FeatureUid),
    /// The feature of it reads what is in the last component, which it
    /// does not place.
    Reads(ComponentUid, FeatureUid, ComponentUid),
}

impl<K: Kernel> Document<K> {
    /// Make Unique ([`Document::make_unique`]) that copies only the
    /// components below the occurrence's component that must differ
    /// between the copy and the original (mitcad#4905, the module
    /// documentation): the others are placed by the copy as they are.
    /// `copy_also` names components the caller needs copied wherever they
    /// are below it. Returns the new component and what was copied, as
    /// Make Unique does (the shared occurrences and features are not in
    /// it: they are their own copies).
    pub fn make_unique_sharing(
        &mut self,
        uid: OccurrenceUid,
        copy_also: &BTreeSet<ComponentUid>,
    ) -> Result<(ComponentUid, ComponentCopy), ModelError> {
        let component = self.state.require_occurrence(uid)?.component;
        let shared = self.shareable_below(component, copy_also);
        let results = self.last_results();
        self.make_unique_with(uid, &shared, results)
    }

    /// Fills the empty component `into` (already placed) with a copy of
    /// `from`, a component of this design, that shares the components
    /// below `from` as [`Document::make_unique_sharing`] does, and names
    /// it `name` (made unique): the `.f3d` import's second arrangement of
    /// another document, filled from the component the first one was
    /// filled with (mitcad#4905), where it copied that document a second
    /// time before ([`Document::fill_component_copy`]). Returns what was
    /// copied, each occurrence and feature of `from` with its copy.
    pub fn fill_component_sharing(
        &mut self,
        from: ComponentUid,
        into: ComponentUid,
        name: Option<&str>,
        copy_also: &BTreeSet<ComponentUid>,
    ) -> Result<ComponentCopy, ModelError> {
        self.state.editable(into)?;
        if into.is_root() || from.is_root() {
            return Err(invalid("the root component cannot be filled or copied so"));
        }
        let a = &self.state.assembly;
        if !a.exists(from) {
            return Err(invalid("the component to copy does not exist"));
        }
        if self.state.features.iter().any(|f| f.component == into)
            || a.children(into).next().is_some()
        {
            return Err(invalid(format!("{} is not empty", a.name(into))));
        }
        if from == into || a.contains(from, into) {
            return Err(invalid(format!(
                "{} cannot be filled with {}, which places it",
                a.name(into),
                a.name(from)
            )));
        }
        if a.component(from).is_some_and(|c| c.link.is_some()) {
            return Err(invalid(format!(
                "{} has bodies from outside its own features",
                a.name(from)
            )));
        }
        let shared = self.shareable_below(from, copy_also);
        let own = self.unlinked().owned();
        let source_state: &DocState = &own.state;
        let source_path =
            crate::links::first_path(&source_state.assembly, from, None).map_err(invalid)?;
        let results = self.last_results();
        self.apply_taking(results, |state, maps| {
            if let Some(name) = name.filter(|n| !n.trim().is_empty()) {
                let name = state.free_component_name(name);
                if let Some(c) = state.assembly.component_mut(into) {
                    c.name = name;
                }
            }
            let (_, copy) = state.copy_component_sharing(
                source_state,
                &source_path,
                into,
                None,
                CopySource::SameDocument,
                &HashMap::new(),
                &shared,
                &[],
                DrawnOn::Copied,
            )?;
            state.note_copied_within(source_state, &source_path, into, &shared, &copy, maps);
            let label = format!("Copy into {}", state.assembly.name(into));
            Ok((label, ((), copy)))
        })
        .map(|((), copy)| copy)
    }

    /// The components placed below `component` that a copy of it can
    /// share (the module documentation): the topmost ones, each standing
    /// for itself and everything placed in it.
    pub(crate) fn shareable_below(
        &self,
        component: ComponentUid,
        copy_also: &BTreeSet<ComponentUid>,
    ) -> BTreeSet<ComponentUid> {
        let a = &self.state.assembly;
        let reach = self.reach();
        let mut shared = BTreeSet::new();
        let mut seen = BTreeSet::from([component]);
        let mut todo = vec![component];
        while let Some(c) = todo.pop() {
            for o in a.children(c) {
                let below = o.component;
                if !seen.insert(below) {
                    continue;
                }
                if self.shareable(below, copy_also, &reach) {
                    shared.insert(below);
                } else {
                    todo.push(below);
                }
            }
        }
        shared
    }

    /// Why a copy of a component that places `component` copies it rather
    /// than sharing it ([`Document::make_unique_sharing`] with
    /// `copy_also`): the first rule of the module documentation that it or
    /// a component placed in it breaks; None when it can be shared. For
    /// the `.f3d` import's trace of the copies it makes (mitcad#4979).
    pub fn sharing_blocker(
        &self,
        component: ComponentUid,
        copy_also: &BTreeSet<ComponentUid>,
    ) -> Option<SharingBlocker> {
        self.blocker(component, copy_also, &self.reach())
    }

    /// Whether `component` with everything placed in it can be shared by
    /// a copy of a component it is placed in.
    fn shareable(
        &self,
        component: ComponentUid,
        copy_also: &BTreeSet<ComponentUid>,
        reach: &HashMap<ComponentUid, Reach>,
    ) -> bool {
        self.blocker(component, copy_also, reach).is_none()
    }

    /// What keeps `component` with everything placed in it from being
    /// shared ([`Document::sharing_blocker`]).
    fn blocker(
        &self,
        component: ComponentUid,
        copy_also: &BTreeSet<ComponentUid>,
        reach: &HashMap<ComponentUid, Reach>,
    ) -> Option<SharingBlocker> {
        let a = &self.state.assembly;
        let mut subtree = BTreeSet::new();
        let mut todo = vec![component];
        while let Some(c) = todo.pop() {
            if subtree.insert(c) {
                todo.extend(a.children(c).map(|o| o.component));
            }
        }
        subtree.iter().find_map(|&c| {
            if copy_also.contains(&c) {
                return Some(SharingBlocker::Named(c));
            }
            let Some(d) = a.component(c) else {
                return Some(SharingBlocker::Missing(c));
            };
            if d.link.is_some() {
                return Some(SharingBlocker::Linked(c));
            }
            if d.created_by.is_some() {
                return Some(SharingBlocker::MadeByFeature(c));
            }
            if self.state.transfers_into(c) {
                return Some(SharingBlocker::GivenBodies(c));
            }
            let r = reach.get(&c)?;
            if let Some(feature) = r.around {
                return Some(SharingBlocker::ReadsAround(c, feature));
            }
            r.components
                .iter()
                .find(|(x, _)| !subtree.contains(x))
                .map(|(x, feature)| SharingBlocker::Reads(c, *feature, *x))
        })
    }

    /// What the features of each component read outside it, by their last
    /// evaluation; features after the marker count as reading the assembly
    /// (a copy leaves them out).
    fn reach(&self) -> HashMap<ComponentUid, Reach> {
        let results: HashMap<FeatureUid, _> =
            self.result.results.iter().map(|r| (r.uid, r)).collect();
        let component_of = |uid: FeatureUid| self.state.entry(uid).map(|f| f.component);
        let body_component = |body: crate::ids::BodyUid| {
            self.result
                .owners
                .get(&body)
                .copied()
                .or_else(|| component_of(body.feature))
        };
        let a = &self.state.assembly;
        let mut out: HashMap<ComponentUid, Reach> = HashMap::new();
        for (i, f) in self.state.features.iter().enumerate() {
            let reach = out.entry(f.component).or_default();
            if i >= self.state.marker {
                reach.read_around(f.uid);
                continue;
            }
            // (A pattern of occurrences reads where they are.)
            if matches!(f.def, FeatureDef::PatternAtPoints(_)) {
                reach.read_around(f.uid);
            }
            let Some(result) = results.get(&f.uid) else {
                reach.read_around(f.uid);
                continue;
            };
            let Some(output) = result.output.as_ref() else {
                if !matches!(
                    result.status,
                    FeatureStatus::Suppressed | FeatureStatus::RolledBack
                ) {
                    reach.read_around(f.uid);
                }
                continue;
            };
            let cancelling = cancelling_placements(a, &f.def, f.component);
            for read in &output.reads {
                match read {
                    Read::SheetRules(uid, _)
                    | Read::Sketch(uid, _)
                    | Read::Output(uid, _)
                    | Read::Datum(uid, _)
                    | Read::Pieces(uid, _)
                    | Read::WallFlange(uid, _)
                    | Read::Placing(uid, _)
                    | Read::CornerReliefs(uid, _)
                    | Read::Condition(uid, _)
                    | Read::PartNumbers(uid, _, _) => reach.note(f.uid, component_of(*uid)),
                    Read::Profiles(read) => reach.note(f.uid, component_of(read.sketch)),
                    Read::Sheet(body, _) | Read::Body(body, _) | Read::PrintBed(body, _) => {
                        reach.note(f.uid, body_component(*body));
                    }
                    Read::AllBodies(bodies) => {
                        for (body, _) in bodies {
                            reach.note(f.uid, body_component(*body));
                        }
                    }
                    Read::BodyIn(c, _, _) | Read::BodiesIn(c, _) => reach.note(f.uid, Some(*c)),
                    // (Not those that cancel out of its links' transforms.)
                    Read::Placement(o, _) | Read::Available(o, _) if cancelling.contains(o) => {}
                    Read::Placement(o, _) | Read::Available(o, _) => {
                        reach.note(f.uid, a.occurrence(*o).map(|o| o.parent));
                    }
                    Read::Flexed(..)
                    | Read::Assembly(_)
                    | Read::Structure(_)
                    | Read::RigidGroups(..)
                    | Read::InPosition(..)
                    | Read::PositionProblem(..)
                    | Read::CutScope(..) => reach.read_around(f.uid),
                    Read::Param(..)
                    | Read::Formula(..)
                    | Read::JoinTolerance(..)
                    | Read::Source(..)
                    | Read::PrintLayer(_)
                    | Read::Gravity(_)
                    | Read::Density(..)
                    | Read::PrintVolume(_)
                    | Read::Table(..)
                    // (Beside the whole assembly's read, mitcad#5464.)
                    | Read::ListsTargets
                    | Read::PiecesUnlisted => {}
                }
            }
        }
        out
    }
}

/// The occurrences whose placements cancel out of the transforms of the
/// links of feature `def` of `component` to other components' geometry
/// (mitcad#5053): those on the part of a link's source path and target
/// path (the stored one and the one it resolves to) that both share from
/// the root, `T = placement(target)⁻¹ · placement(source)` (`links.rs`).
/// The evaluation reads that they are there (`Read::Available`, so that
/// the recompute cache sees an occurrence of the paths go), not where. An
/// occurrence that a link passes through after the shared part is not
/// among them.
pub(super) fn cancelling_placements(
    a: &Assembly,
    def: &FeatureDef,
    component: ComponentUid,
) -> BTreeSet<OccurrenceUid> {
    let mut cancelling = BTreeSet::new();
    let mut needed = BTreeSet::new();
    for link in crate::policy::feature_links(def) {
        let source = &link.source.0;
        let resolved = link.target_path(a, component).ok();
        for target in std::iter::once(link.target.0.as_slice()).chain(resolved.as_deref()) {
            let shared = source
                .iter()
                .zip(target)
                .take_while(|(s, t)| s == t)
                .count();
            cancelling.extend(source[..shared].iter().copied());
            needed.extend(source[shared..].iter().copied());
            needed.extend(target[shared..].iter().copied());
        }
    }
    cancelling.retain(|o| !needed.contains(o));
    cancelling
}
