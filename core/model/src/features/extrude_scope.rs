// SPDX-License-Identifier: MIT
//! Explicit assembly target scope for Extrude Cut (mitcad#200). Targets
//! retain their component-local shapes and ownership; instances are never
//! silently converted to independent geometry or shared-definition edits.
//! The extrusion's own component is the exception (mitcad#769): it is cut
//! in its own definition, as its other features are, and every occurrence
//! shows the result. Another component that is linked or placed more than
//! once is machined occurrence by occurrence when the scope includes it
//! (mitcad#2131, `crate::assembly_cut`): its definition stays as it is.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{
    BodyChange, CheckContext, Env, EvalContext, FeatureDef, FeatureEntry, FeatureOutput,
    OccurrencePath,
};
use crate::assembly::{Assembly, inverse};
use crate::fingerprint::Fingerprint;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::{BooleanOp, BooleanOutput, BooleanPiece, Kernel, KernelError};
use crate::recompute::Read;
use crate::transform::Transform;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ComponentTarget {
    pub component: ComponentUid,
    pub occurrence: OccurrencePath,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BodyTarget {
    pub component: ComponentUid,
    pub occurrence: OccurrencePath,
    pub body: BodyUid,
}

impl BodyTarget {
    fn target(&self) -> ComponentTarget {
        ComponentTarget {
            component: self.component,
            occurrence: self.occurrence.clone(),
        }
    }
}

/// One thing a scope leaves alone: an excluded component at its path, or
/// an excluded body (mitcad#1236).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Exclusion {
    Component(ComponentTarget),
    Body(BodyTarget),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TargetScope {
    Automatic {
        #[serde(default)]
        excluded: Vec<ComponentTarget>,
        #[serde(default)]
        excluded_bodies: Vec<BodyTarget>,
    },
    Explicit {
        included: Vec<ComponentTarget>,
        #[serde(default)]
        excluded_bodies: Vec<BodyTarget>,
        /// The bodies it cuts, each where it was picked (mitcad#3230: a
        /// Combine Cut's Target Bodies): of the included components only
        /// these. Each one's occurrence is one of `included`. Left out
        /// (empty): every body of the included components but the excluded
        /// ones.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        bodies: Vec<BodyTarget>,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutScope {
    pub context: ComponentTarget,
    pub targets: TargetScope,
    /// A modern boss has not chosen Cut targets yet; the editor samples
    /// visibility on conversion instead of freezing it at boss creation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub initialize_on_cut: bool,
    /// Where the cut lies against each occurrence it machines
    /// (mitcad#2131), kept from when it was made or edited: the removed
    /// material stays where it is on the part whatever moves the part
    /// afterwards (joints and Drive Joint, drags, motion studies). Left out
    /// when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frames: Vec<MachinedFrame>,
    /// The cut goes with its own references instead of keeping where it
    /// lies on the part (mitcad#6892: a mount's holes, which stay under the
    /// mounted component): it is made again where the occurrences are at
    /// its place in the timeline, and keeps no frames. An explicit scope's
    /// only.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub follows: bool,
}

/// Where an assembly cut lies against an occurrence it machines
/// (mitcad#2131).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MachinedFrame {
    pub component: ComponentUid,
    pub occurrence: OccurrencePath,
    /// From the cut's coordinates (its component's, at its context
    /// occurrence) into the machined component's.
    pub transform: Transform,
}

/// What a stored place of a [`CutScope`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PlaceKind {
    Context,
    /// An excluded or included component.
    Component,
    /// An excluded body.
    Body(BodyUid),
}

/// One stored place of a [`CutScope`], to be rewritten in place.
pub(crate) struct PlaceMut<'a> {
    pub kind: PlaceKind,
    pub component: &'a mut ComponentUid,
    pub occurrence: &'a mut OccurrencePath,
}

/// Features of one component moved into another (Move to Component,
/// Move History into Component; mitcad#859).
#[doc(hidden)]
pub struct ComponentMove<'a> {
    pub from: ComponentUid,
    pub to: ComponentUid,
    /// Where a path from the root that places `from` places `to` now.
    pub path: &'a dyn Fn(&OccurrencePath) -> OccurrencePath,
    /// The bodies that went into `to`.
    pub bodies: &'a [BodyUid],
    /// `from` still has bodies after the move.
    pub keeps: bool,
}

/// How an extrusion relates to a [`ComponentMove`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MovedFeature {
    /// It went into `to` with the features.
    Moved,
    /// It stays in `from`: its own targets stay its own.
    StaysInSource,
    /// It is a feature of another component.
    Elsewhere,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutBody {
    pub body: BodyUid,
    pub name: String,
    pub checked: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutTargetRow {
    pub component: ComponentUid,
    pub occurrence: OccurrencePath,
    pub name: String,
    pub path_name: String,
    pub intersects: bool,
    pub eligible: bool,
    pub checked: bool,
    pub partial: bool,
    pub reason: Option<String>,
    /// What an eligible row changes beyond the occurrence shown: the
    /// extrusion's own component with several occurrences (mitcad#769).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// An automatic scope leaves the row out only because it moves against
    /// the context through joints (mitcad#1667): the Affected components
    /// list lets it be checked, which turns the scope explicit with it
    /// (mitcad#1789). Left out when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub joint_motion: bool,
    /// An occurrence of a linked component or of one placed more than once
    /// that an automatic scope leaves out (mitcad#2131): checking it turns
    /// the scope explicit with it, and the cut machines that occurrence in
    /// this assembly only. Left out when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub assembly_cut: bool,
    /// Why a cut whose walls are to be square to the sheet (a Combine's,
    /// mitcad#3176) leaves the tool's own walls in this row's bodies: one
    /// that is no sheet metal or has lost its sheet regions, or whose cut
    /// cannot be rebuilt square. Left out otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub walls: Option<String>,
    pub bodies: Vec<CutBody>,
    /// An automatic scope leaves a body of this row as it is because the
    /// cut would take it away whole (mitcad#4329): the Affected components
    /// list lets the row be checked, which turns the scope explicit with
    /// it, as a row that moves through joints (mitcad#1789). Left out when
    /// false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub kept_whole: bool,
    /// The cut's boolean failed on a body of this row (mitcad#5895): its
    /// `reason` says why, in the kernel's words with their places, and
    /// `intersects` is unknown rather than false. Left out when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub failed: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CutTargets {
    pub mode: String,
    pub rows: Vec<CutTargetRow>,
    pub selected_components: usize,
    pub selected_bodies: usize,
    pub can_commit: bool,
    /// The cut reaches no body, but would with its direction flipped
    /// (mitcad#1676): the panel suggests Flip. Left out when false.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flip_would_cut: bool,
}

impl CutScope {
    /// The first component other than its own an explicit scope includes:
    /// a mirror or a pattern repeats the cut only in its own component, so
    /// such a scope refuses it ([`ReplayRefusal::AlsoCuts`]).
    pub(crate) fn foreign_included(&self) -> Option<&ComponentTarget> {
        self.included()
            .iter()
            .find(|target| target.component != self.context.component)
    }

    /// The bodies of its own component a mirror or a pattern repeats the
    /// cut `cut` on (mitcad#569, mitcad#2126), resolved at the replay
    /// point; the copies cut only those. Refused, in words
    /// ([`ReplayRefusal`]), when the cut changes more: an explicit scope
    /// that includes another component, or a cut whose result changed a
    /// body of another component or occurrence (`report`, the cut's
    /// Affected components as it was evaluated: its output's). Components
    /// the cut does not reach refuse nothing; the copies are checked
    /// against them ([`CutScope::copy_reach`]). The assembly and body reads
    /// of the discovery invalidate a cached replay when a target changes; a
    /// saved explicit scope's are of what it names only (mitcad#4588), and
    /// the copies reach no other component than it includes.
    pub(crate) fn local_replay_bodies<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        cut: FeatureUid,
        report: Option<&CutTargets>,
    ) -> Result<Vec<BodyUid>, String> {
        if let Some(target) = self.foreign_included() {
            return Err(ReplayRefusal::AlsoCuts(target.clone()).text(ctx, cut));
        }
        let discovery = self.discover(ctx)?;
        if let Some(row) = report.and_then(|report| {
            report
                .rows
                .iter()
                .find(|row| row.checked && row.component != self.context.component)
        }) {
            let target = ComponentTarget {
                component: row.component,
                occurrence: row.occurrence.clone(),
            };
            return Err(ReplayRefusal::AlsoCuts(target).text(ctx, cut));
        }
        let mut bodies = Vec::new();
        for candidate in &discovery.candidates {
            if candidate.target != self.context || !self.checked(&candidate.target) {
                continue;
            }
            if let Some(reason) = &candidate.row.reason {
                return Err(ReplayRefusal::Own(reason.clone()).text(ctx, cut));
            }
            for (body, shape) in &candidate.shapes {
                if !ctx.is_mesh(shape) && self.takes(candidate, *body) {
                    bodies.push(*body);
                }
            }
        }
        // The shared tool application treats an empty list as all bodies.
        // A deliberate empty selection must therefore fail before it.
        if bodies.is_empty() {
            return Err(ReplayRefusal::NoOwnBodies.text(ctx, cut));
        }
        Ok(bodies)
    }

    /// The first other component, at its occurrence, that one of `copies`
    /// (a mirror's or a pattern's copies of this cut, in the coordinates
    /// of the cut's component) would cut (mitcad#2126): a body of a
    /// checked, eligible component other than the cut's own that is
    /// neither excluded nor a mesh, as [`CutScope::would_cut`] tells. The
    /// copies cut only the own component's bodies, so such a copy refuses
    /// the mirror or the pattern instead of leaving that body uncut
    /// silently (mitcad#569).
    pub(crate) fn copy_reach<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        copies: &[K::Shape],
    ) -> Result<Option<ComponentTarget>, String> {
        let discovery = self.discover(ctx)?;
        for candidate in &discovery.candidates {
            if candidate.target.component == self.context.component
                || !(self.checked(&candidate.target) && candidate.row.eligible)
            {
                continue;
            }
            for copy in copies {
                if self.cuts_candidate(ctx, candidate, copy)? {
                    return Ok(Some(candidate.target.clone()));
                }
            }
        }
        Ok(None)
    }

    /// The kept frame of an occurrence the cut machines (mitcad#2131).
    #[doc(hidden)]
    pub fn frame_of(&self, target: &ComponentTarget) -> Option<Transform> {
        self.frames
            .iter()
            .filter(|_| !self.follows)
            .find(|f| f.component == target.component && f.occurrence == target.occurrence)
            .map(|f| f.transform)
    }

    /// Whether the cut machines `target` when it includes it: another
    /// component's occurrence that is linked, inside a linked component, or
    /// of a component placed more than once (mitcad#2131).
    #[doc(hidden)]
    pub fn machines(&self, assembly: &Assembly, target: &ComponentTarget) -> bool {
        target.component != self.context.component
            && (self.machines_placed_once(assembly, target)
                || assembly.paths_to(target.component).len() > 1)
    }

    /// Whether the cut would machine `target` as the only placement of its
    /// component too (mitcad#7774): another component's occurrence that is
    /// linked or inside a linked component.
    #[doc(hidden)]
    pub fn machines_placed_once(&self, assembly: &Assembly, target: &ComponentTarget) -> bool {
        target.component != self.context.component
            && read_only(assembly, target.component, &target.occurrence.0)
    }

    /// Which of `targets` an automatic scope leaves alone wherever the cut
    /// reaches, as [`CutScope::discover`] does: an occurrence of another
    /// component that is linked or placed more than once (mitcad#2131), one
    /// that moves against the cut's own through joints (mitcad#1667) and the
    /// assembly around a design edited in place (mitcad#6250).
    #[doc(hidden)]
    pub fn passes_over(
        &self,
        features: &[Arc<FeatureEntry>],
        assembly: &Assembly,
        targets: &[ComponentTarget],
    ) -> Vec<bool> {
        let motion = JointMotion::of(features, assembly);
        targets
            .iter()
            .map(|target| {
                target.component != self.context.component
                    && (self.machines(assembly, target)
                        || assembly
                            .component(target.component)
                            .is_some_and(|c| c.in_place)
                        || motion.between(&target.occurrence.0, &self.context.occurrence.0))
            })
            .collect()
    }

    /// Whether what the cut does depends on where the occurrence `uid` is
    /// placed (mitcad#6688): how the parts it may reach lie against its
    /// context. Its own component is cut where the context is, and a
    /// machined occurrence in its kept frame, so neither counts; nor does
    /// what places both the context and the part. `bounded`: the cut ends
    /// at any component's body it reaches (To Next, a hole). `reads` is what
    /// its last evaluation read, which says the components that had bodies
    /// there; without it every component may have.
    pub(crate) fn uses_place(
        &self,
        assembly: &Assembly,
        bounded: bool,
        reads: Option<&[Read]>,
        uid: OccurrenceUid,
    ) -> bool {
        let context = self.context.occurrence.0.as_slice();
        let automatic = matches!(self.targets, TargetScope::Automatic { .. });
        if !automatic && !bounded {
            return self.included().iter().any(|target| {
                target.component != self.context.component
                    && !(self.frame_of(target).is_some() && self.machines(assembly, target))
                    && crate::links::apart(context, &target.occurrence.0, uid)
            });
        }
        let has_bodies = |component: ComponentUid| {
            reads.is_none_or(|reads| {
                reads.iter().any(|read| {
                    matches!(read, Read::BodiesIn(of, bodies)
                        if *of == component && !bodies.is_empty())
                })
            })
        };
        let components =
            std::iter::once(ComponentUid::ROOT).chain(assembly.components.iter().map(|c| c.uid));
        for component in components {
            if component == self.context.component || !has_bodies(component) {
                continue;
            }
            for path in assembly.paths_to(component) {
                if !crate::links::apart(context, &path, uid) {
                    continue;
                }
                let target = ComponentTarget {
                    component,
                    occurrence: OccurrencePath(path),
                };
                // What an automatic scope leaves alone, wherever it is.
                let left_alone = !bounded
                    && (self.stored_targets().contains(&target)
                        || self.machines(assembly, &target));
                if !left_alone {
                    return true;
                }
            }
        }
        false
    }

    /// Keeps where the cut lies against each included occurrence it
    /// machines and has no frame for yet, from `placement` (the
    /// occurrences' placements where the cut is in the timeline), and drops
    /// the frames of occurrences no longer included (mitcad#2131). True
    /// when anything changed.
    pub(crate) fn keep_frames(
        &mut self,
        assembly: &Assembly,
        placement: &dyn Fn(OccurrenceUid) -> Transform,
    ) -> bool {
        // A cut that goes with its references keeps none (mitcad#6892).
        if self.follows {
            let kept = !self.frames.is_empty();
            self.frames.clear();
            return kept;
        }
        let world = |path: &OccurrencePath| {
            path.0
                .iter()
                .fold(Transform::IDENTITY, |t, uid| t.after(&placement(*uid)))
        };
        let included: Vec<ComponentTarget> = self.included().to_vec();
        let before = self.frames.len();
        self.frames.retain(|f| {
            included
                .iter()
                .any(|t| t.component == f.component && t.occurrence == f.occurrence)
        });
        let mut changed = self.frames.len() != before;
        let source = world(&self.context.occurrence);
        for target in included {
            if self.frame_of(&target).is_some() || !self.machines(assembly, &target) {
                continue;
            }
            self.frames.push(MachinedFrame {
                component: target.component,
                occurrence: target.occurrence.clone(),
                transform: inverse(&world(&target.occurrence)).after(&source),
            });
            changed = true;
        }
        changed
    }

    pub fn stored_targets(&self) -> &[ComponentTarget] {
        match &self.targets {
            TargetScope::Automatic { excluded, .. } => excluded,
            TargetScope::Explicit { included, .. } => included,
        }
    }

    pub fn excluded_bodies(&self) -> &[BodyTarget] {
        match &self.targets {
            TargetScope::Automatic {
                excluded_bodies, ..
            }
            | TargetScope::Explicit {
                excluded_bodies, ..
            } => excluded_bodies,
        }
    }

    /// The bodies an explicit scope cuts by name (mitcad#3230); none: all
    /// bodies of its components but the excluded ones.
    pub fn picked_bodies(&self) -> &[BodyTarget] {
        match &self.targets {
            TargetScope::Automatic { .. } => &[],
            TargetScope::Explicit { bodies, .. } => bodies,
        }
    }

    pub(crate) fn paths(&self) -> Vec<&OccurrencePath> {
        std::iter::once(&self.context.occurrence)
            .chain(self.stored_targets().iter().map(|t| &t.occurrence))
            .chain(self.excluded_bodies().iter().map(|t| &t.occurrence))
            .chain(self.picked_bodies().iter().map(|t| &t.occurrence))
            .collect()
    }

    /// Why an explicit scope that names nothing to cut fails (no component
    /// included, no body picked): said before anything else of the cut is
    /// worked out (mitcad#4588: a saved one reads no other body, so a side
    /// through all would otherwise find none to go through first).
    pub(crate) fn selects_nothing(&self) -> Option<&'static str> {
        (matches!(&self.targets, TargetScope::Explicit { included, .. } if included.is_empty())
            && self.picked_bodies().is_empty())
        .then_some(NO_COMPONENTS_SELECTED)
    }

    /// The components an explicit scope cuts by name; an automatic scope
    /// names none, it cuts what it finds.
    pub(crate) fn included(&self) -> &[ComponentTarget] {
        match &self.targets {
            TargetScope::Automatic { .. } => &[],
            TargetScope::Explicit { included, .. } => included,
        }
    }

    /// The paths the extrusion needs: its context and an explicit scope's
    /// included components. Exclusions name what the cut leaves alone and
    /// need nothing (mitcad#1236).
    pub(crate) fn reference_paths(&self) -> Vec<&OccurrencePath> {
        std::iter::once(&self.context.occurrence)
            .chain(self.included().iter().map(|t| &t.occurrence))
            .collect()
    }

    /// Its exclusions: an automatic scope's excluded components, then the
    /// excluded bodies.
    pub(crate) fn exclusions(&self) -> Vec<Exclusion> {
        let components: &[ComponentTarget] = match &self.targets {
            TargetScope::Automatic { excluded, .. } => excluded,
            TargetScope::Explicit { .. } => &[],
        };
        components
            .iter()
            .cloned()
            .map(Exclusion::Component)
            .chain(self.excluded_bodies().iter().cloned().map(Exclusion::Body))
            .collect()
    }

    /// Drops the exclusions of what is no longer in the design
    /// (mitcad#1236): a component excluded at a path that no longer places
    /// it, a body whose maker is gone (`made` false) or whose path no longer
    /// places its component. Returns the dropped ones.
    pub(crate) fn drop_gone_exclusions(
        &mut self,
        assembly: &Assembly,
        made: &dyn Fn(BodyUid) -> bool,
    ) -> Vec<Exclusion> {
        let placed = |component: ComponentUid, path: &OccurrencePath| {
            crate::joints::path_component(assembly, ComponentUid::ROOT, &path.0)
                .is_ok_and(|c| c == component)
        };
        let mut dropped = Vec::new();
        let (components, bodies) = match &mut self.targets {
            TargetScope::Automatic {
                excluded,
                excluded_bodies,
            } => (Some(excluded), excluded_bodies),
            TargetScope::Explicit {
                excluded_bodies, ..
            } => (None, excluded_bodies),
        };
        if let Some(components) = components {
            components.retain(|t| {
                let kept = placed(t.component, &t.occurrence);
                if !kept {
                    dropped.push(Exclusion::Component(t.clone()));
                }
                kept
            });
        }
        bodies.retain(|b| {
            let kept = made(b.body) && placed(b.component, &b.occurrence);
            if !kept {
                dropped.push(Exclusion::Body(b.clone()));
            }
            kept
        });
        dropped
    }

    /// Drops its exclusions, of components and of bodies, at the
    /// occurrence paths `at` picks (mitcad#6250).
    pub(crate) fn drop_exclusions_at(&mut self, at: &dyn Fn(&[OccurrenceUid]) -> bool) {
        if let TargetScope::Automatic { excluded, .. } = &mut self.targets {
            excluded.retain(|t| !at(&t.occurrence.0));
        }
        let (TargetScope::Automatic {
            excluded_bodies, ..
        }
        | TargetScope::Explicit {
            excluded_bodies, ..
        }) = &mut self.targets;
        excluded_bodies.retain(|b| !at(&b.occurrence.0));
    }

    /// Drops everything but its context at the occurrence paths `at` picks:
    /// its exclusions there ([`CutScope::drop_exclusions_at`]), the
    /// components an explicit scope includes there with the bodies it cuts
    /// by name (mitcad#3230), and where the cut lay against them. Returns
    /// the included paths dropped, which the cut loses; an exclusion lost
    /// changes nothing it cuts elsewhere.
    pub(crate) fn drop_places_at(
        &mut self,
        at: &dyn Fn(&[OccurrenceUid]) -> bool,
    ) -> Vec<OccurrencePath> {
        self.drop_exclusions_at(at);
        let mut dropped = Vec::new();
        if let TargetScope::Explicit {
            included, bodies, ..
        } = &mut self.targets
        {
            bodies.retain(|b| !at(&b.occurrence.0));
            included.retain(|t| {
                let gone = at(&t.occurrence.0);
                if gone {
                    dropped.push(t.occurrence.clone());
                }
                !gone
            });
        }
        self.frames.retain(|f| !at(&f.occurrence.0));
        dropped
    }

    /// Every stored place, the context first, for the edits that move
    /// them: Move to Component and moving an occurrence to another parent.
    pub(crate) fn places_mut(&mut self) -> Vec<PlaceMut<'_>> {
        let mut places = vec![PlaceMut {
            kind: PlaceKind::Context,
            component: &mut self.context.component,
            occurrence: &mut self.context.occurrence,
        }];
        let (targets, bodies, picked) = match &mut self.targets {
            TargetScope::Automatic {
                excluded,
                excluded_bodies,
            } => (excluded, excluded_bodies, None),
            TargetScope::Explicit {
                included,
                excluded_bodies,
                bodies,
            } => (included, excluded_bodies, Some(bodies)),
        };
        places.extend(targets.iter_mut().map(|t| PlaceMut {
            kind: PlaceKind::Component,
            component: &mut t.component,
            occurrence: &mut t.occurrence,
        }));
        // The excluded bodies, then the picked ones (mitcad#3230): each
        // where its body is.
        places.extend(
            bodies
                .iter_mut()
                .chain(picked.into_iter().flatten())
                .map(|t| PlaceMut {
                    kind: PlaceKind::Body(t.body),
                    component: &mut t.component,
                    occurrence: &mut t.occurrence,
                }),
        );
        places
    }

    /// Follows features moved out of `m.from` into `m.to` (mitcad#859).
    /// A moved extrusion's context and its targets of `m.from` go with it;
    /// so do body targets of the bodies that moved, whoever stores them.
    /// What `m.from` keeps stays named by its old place: an automatic
    /// scope's exclusion of it, and another component's cut into it,
    /// cover both places then. True when anything changed.
    pub(crate) fn follow_move(&mut self, m: &ComponentMove<'_>, feature: MovedFeature) -> bool {
        let automatic = matches!(self.targets, TargetScope::Automatic { .. });
        let mut kept = Vec::new();
        let mut changed = false;
        for place in self.places_mut() {
            if *place.component != m.from {
                continue;
            }
            let follows = match (place.kind, feature) {
                (PlaceKind::Context, MovedFeature::Moved) => true,
                (PlaceKind::Context, _) => false,
                (PlaceKind::Body(body), _) => m.bodies.contains(&body),
                (PlaceKind::Component, MovedFeature::StaysInSource) => false,
                (PlaceKind::Component, MovedFeature::Moved | MovedFeature::Elsewhere) => {
                    let both = matches!(feature, MovedFeature::Elsewhere) || automatic;
                    if m.keeps && both {
                        kept.push(ComponentTarget {
                            component: *place.component,
                            occurrence: place.occurrence.clone(),
                        });
                    }
                    true
                }
            };
            if follows {
                *place.occurrence = (m.path)(place.occurrence);
                *place.component = m.to;
                changed = true;
            }
        }
        let targets = match &mut self.targets {
            TargetScope::Automatic { excluded, .. } => excluded,
            TargetScope::Explicit { included, .. } => included,
        };
        for target in kept {
            if !targets.contains(&target) {
                targets.push(target);
            }
        }
        changed
    }

    /// Checks the scope's own consistency. An excluded body need not be
    /// made before the extrusion (mitcad#1236): the scope refers to nothing
    /// it leaves alone.
    pub(crate) fn check(&self) -> Result<(), String> {
        if self.initialize_on_cut {
            return Err("cut_scope.initialize_on_cut must be resolved before Cut".to_owned());
        }
        if self.follows && matches!(self.targets, TargetScope::Automatic { .. }) {
            return Err("cut_scope.follows is for an explicit scope".to_owned());
        }
        let targets = self.stored_targets();
        for (i, target) in targets.iter().enumerate() {
            if targets[..i].contains(target) {
                return Err("a cut-scope component is listed more than once".to_owned());
            }
        }
        for (i, target) in self.excluded_bodies().iter().enumerate() {
            if self.excluded_bodies()[..i].contains(target) {
                return Err("a cut-scope body is listed more than once".to_owned());
            }
        }
        // The bodies it cuts by name (mitcad#3230): each once, where the
        // scope includes its occurrence, and not left out as well.
        let picked = self.picked_bodies();
        for (i, target) in picked.iter().enumerate() {
            if picked[..i].contains(target) {
                return Err(PICKED_TWICE.to_owned());
            }
            if !self.included().contains(&target.target()) {
                return Err(PICKED_NOT_INCLUDED.to_owned());
            }
            if self.excluded_bodies().contains(target) {
                return Err(PICKED_EXCLUDED.to_owned());
            }
        }
        Ok(())
    }

    pub(crate) fn check_components(
        &self,
        assembly: &Assembly,
        ctx: &CheckContext<'_>,
        component: ComponentUid,
    ) -> Result<(), String> {
        if self.context.component != component {
            return Err("cut_scope.context must name the extrusion's owning component".to_owned());
        }
        // Stored component identities also depend on their timeline creators.
        // Missing paths are left to recompute, so a failed cut can be repaired
        // after save/reopen instead of silently acquiring a different target.
        // Exclusions are no such identities (mitcad#1236).
        for component in std::iter::once(self.context.component)
            .chain(self.included().iter().map(|t| t.component))
        {
            if let Some(creator) = assembly.component(component).and_then(|c| c.created_by) {
                ctx.feature(creator)?;
            }
        }
        Ok(())
    }

    /// An explicit selection depends on its components' earlier geometry
    /// and makers, the context on its maker. Automatic discovery is a
    /// timeline-state read, and an exclusion names what the cut leaves
    /// alone (mitcad#1236): neither depends on anything.
    #[doc(hidden)]
    pub fn depends_on(&self, assembly: &Assembly, earlier: &FeatureEntry) -> bool {
        self.included()
            .iter()
            .any(|t| t.component == earlier.component)
            || std::iter::once(self.context.component)
                .chain(self.included().iter().map(|t| t.component))
                .any(|component| {
                    assembly
                        .component(component)
                        .is_some_and(|c| c.created_by == Some(earlier.uid))
                })
    }

    fn checked(&self, target: &ComponentTarget) -> bool {
        match &self.targets {
            TargetScope::Automatic { excluded, .. } => !excluded.contains(target),
            TargetScope::Explicit { included, .. } => included.contains(target),
        }
    }

    fn mode(&self) -> &'static str {
        match self.targets {
            TargetScope::Automatic { .. } => "automatic",
            TargetScope::Explicit { .. } => "explicit",
        }
    }

    fn report(&self) -> CutTargets {
        CutTargets {
            mode: self.mode().to_owned(),
            rows: Vec::new(),
            selected_components: 0,
            selected_bodies: 0,
            can_commit: false,
            flip_would_cut: false,
        }
    }
}

/// What an automatic scope leaves out of a linked component's occurrence
/// (mitcad#2131), as its row's reason.
pub(crate) const MACHINE_LINKED: &str = "Linked component, so it is left out; check it to machine this occurrence in this assembly only. Its design stays as it is.";

/// What an automatic scope leaves out of an occurrence of a component
/// placed more than once (mitcad#2131), as its row's reason.
pub(crate) const MACHINE_SHARED: &str = "Placed more than once, so it is left out; check it to machine this occurrence only. The other occurrences stay as they are.";

/// The warning of a cut that no longer reaches an occurrence it machines
/// (mitcad#2131: after Update Link brought other geometry, or a move).
pub(crate) const MACHINED_MISSED: &str = "The cut no longer reaches a component it machines in this assembly; that component is left as it is.";

/// The warning of an automatic scope's cut that would take away a whole
/// body of another component, which is left as it is (mitcad#4329: a part
/// that came to lie in the tool when its joint was deleted).
pub const KEPT_WHOLE: &str =
    "The cut would take away a whole body of another component, so that body is left as it is.";

/// The failure of an automatic scope's cut whose only bodies to cut are
/// whole bodies of other components (mitcad#4329).
pub const KEPT_WHOLE_ONLY: &str = "The cut would only take away whole bodies of other components, so they are left as they are and nothing is cut.";

/// The reason on the row of a component with a body an automatic scope's
/// cut would take away whole (mitcad#4329).
pub const KEPT_WHOLE_ROW: &str = "Lies wholly inside the cut, so it is left as it is.";

/// What an automatic scope leaves out of the assembly shown around a design
/// edited in place (mitcad#6250), as its row's reason: that assembly is
/// there for picks and measures only, and the saved design does not have
/// it.
pub const AROUND_THE_DESIGN: &str =
    "Part of the assembly around the design, so it is left out; the cut changes only the design.";

/// What an automatic scope leaves alone that moves against the cut's own
/// occurrence through joints (mitcad#1667), as its row's reason.
pub(crate) const MOVES_THROUGH_JOINTS: &str =
    "Moves against this component through joints, so it is left out; check it to cut it as well.";

/// The reason on the row of a target the scope names at an occurrence that
/// no longer places its component (moved elsewhere or deleted;
/// mitcad#5911). The feature's failure ([`SCOPE_PLACE_GONE_FAILURE`])
/// names both in its detail for agents.
pub const SCOPE_PLACE_GONE: &str =
    "This occurrence is no longer where the cut was set up: check it again.";

/// The reason on the row of a target the scope names at an occurrence not
/// placed at the cut's point of the timeline (mitcad#5911).
pub const SCOPE_NOT_PLACED_HERE: &str = "This occurrence is not placed at this point of the timeline: move the cut after it or leave it out.";

/// The reason on the row of the cut's own component included at another
/// occurrence than the one the cut is made in (mitcad#769, mitcad#5911).
pub const SCOPE_OWN_ELSEWHERE: &str =
    "Cut in its own definition: include it at the occurrence the cut is made in.";

/// The reason on the row of an occurrence whose excluded body is now in
/// another component (mitcad#5911).
pub const SCOPE_BODY_GONE: &str = "An excluded body is no longer in this component.";

// The feature's failures of a stale scope (mitcad#5967): what a person
// reads in the timeline, the Browser and the panel, in words; the
// failure's detail keeps the occurrence, component and body ids for agents.

/// The failure of a cut whose scope or context names an occurrence that no
/// longer places the component it was set up for (moved elsewhere or
/// deleted).
pub const SCOPE_PLACE_GONE_FAILURE: &str = "An occurrence the cut is set up for is no longer where it was: edit the cut and check its Affected components again.";

/// The failure of a cut whose scope or context names an occurrence not
/// placed at the cut's point of the timeline.
pub const SCOPE_NOT_PLACED_FAILURE: &str = "An occurrence the cut is set up for is not placed at this point of the timeline: move the cut after it or leave it out of the Affected components.";

/// The failure of a cut whose explicit scope includes its own component at
/// another occurrence than the one the cut is made in.
pub const SCOPE_OWN_ELSEWHERE_FAILURE: &str = "The cut's own component is cut in its own definition: include it in the Affected components at the occurrence the cut is made in.";

/// The failure of a cut whose excluded body is now in another component.
pub const SCOPE_BODY_GONE_FAILURE: &str = "An excluded body is no longer in the component it was left out of: edit the cut and check its Affected components again.";

/// Which occurrences the design's joints let move against each other
/// (mitcad#1667). A unit is what the joint solver moves as one: an
/// occurrence placed in a joint's component with those that rigid joints
/// and rigid groups join to it. A unit moves when a joint with free motions
/// (any kind but rigid) connects it and nothing holds it: no member is
/// grounded or joined rigidly to its component's own geometry. Occurrences
/// no joint names are units of their own that do not move. Every joint,
/// as-built joint and rigid group of the design that is not suppressed
/// counts, wherever it is in the timeline: they say how the design moves,
/// not what it looks like at one point. Assembly constraint sets are left
/// out (how much they hold is the solver's to say).
#[derive(PartialEq, Eq)]
pub(crate) struct JointMotion {
    /// Each named occurrence's unit (an occurrence standing for it).
    unit: BTreeMap<OccurrenceUid, OccurrenceUid>,
    /// The units that move.
    moving: BTreeSet<OccurrenceUid>,
}

impl JointMotion {
    pub(crate) fn of(features: &[Arc<FeatureEntry>], assembly: &Assembly) -> Self {
        use crate::features::FeatureDef;
        use crate::joints::JointKind;
        // Union-find over the occurrences the joints name.
        let mut parent: BTreeMap<OccurrenceUid, OccurrenceUid> = BTreeMap::new();
        fn root(
            parent: &mut BTreeMap<OccurrenceUid, OccurrenceUid>,
            o: OccurrenceUid,
        ) -> OccurrenceUid {
            let mut r = *parent.entry(o).or_insert(o);
            while parent[&r] != r {
                r = parent[&r];
            }
            parent.insert(o, r);
            r
        }
        fn join(
            parent: &mut BTreeMap<OccurrenceUid, OccurrenceUid>,
            a: OccurrenceUid,
            b: OccurrenceUid,
        ) {
            let (ra, rb) = (root(parent, a), root(parent, b));
            if ra != rb {
                parent.insert(ra.max(rb), ra.min(rb));
            }
        }
        // The occurrences connected by joints with free motions, and those
        // held by their component's own geometry.
        let mut connected = Vec::new();
        let mut held = Vec::new();
        for f in features.iter().filter(|f| !f.suppressed) {
            // The solver's body of a side: the path's first occurrence (in
            // the joint's component); none is the component's own geometry.
            let (kind, a, b) = match &f.def {
                FeatureDef::Joint(j) => (
                    j.kind,
                    j.a.occurrence.0.first().copied(),
                    j.b.occurrence.0.first().copied(),
                ),
                FeatureDef::AsBuiltJoint(j) => {
                    (j.kind, j.a.0.first().copied(), j.b.0.first().copied())
                }
                // A group of the parts of a Flexible placement (mitcad#4009)
                // joins no occurrences of its component.
                FeatureDef::RigidGroup(g) => {
                    let members = g.joined_in_component().unwrap_or_default();
                    for pair in members.windows(2) {
                        join(&mut parent, pair[0], pair[1]);
                    }
                    if let Some(first) = members.first() {
                        root(&mut parent, *first);
                    }
                    continue;
                }
                _ => continue,
            };
            match (kind, a, b) {
                (JointKind::Rigid, Some(a), Some(b)) => join(&mut parent, a, b),
                (JointKind::Rigid, Some(o), None) | (JointKind::Rigid, None, Some(o)) => {
                    root(&mut parent, o);
                    held.push(o);
                }
                (JointKind::Rigid, None, None) => {}
                (_, a, b) => {
                    for o in [a, b].into_iter().flatten() {
                        root(&mut parent, o);
                        connected.push(o);
                    }
                }
            }
        }
        let named: Vec<_> = parent.keys().copied().collect();
        for o in &named {
            if assembly.occurrence(*o).is_some_and(|o| o.grounded) {
                held.push(*o);
            }
        }
        let held: BTreeSet<_> = held.into_iter().map(|o| root(&mut parent, o)).collect();
        let moving = connected
            .into_iter()
            .map(|o| root(&mut parent, o))
            .filter(|r| !held.contains(r))
            .collect();
        let unit = named
            .into_iter()
            .map(|o| (o, root(&mut parent, o)))
            .collect();
        Self { unit, moving }
    }

    fn unit(&self, o: OccurrenceUid) -> OccurrenceUid {
        self.unit.get(&o).copied().unwrap_or(o)
    }

    fn moves(&self, o: OccurrenceUid) -> bool {
        self.moving.contains(&self.unit(o))
    }

    /// Whether the bodies at absolute path `a` move against those at `b`
    /// as the joints turn and slide: below the occurrences the paths share,
    /// the first occurrences of each are different units of which one
    /// moves, or an occurrence deeper in either path moves inside it.
    pub(crate) fn between(&self, a: &[OccurrenceUid], b: &[OccurrenceUid]) -> bool {
        let shared = a.iter().zip(b).take_while(|(x, y)| x == y).count();
        let (a, b) = (&a[shared..], &b[shared..]);
        let top = match (a.first(), b.first()) {
            (Some(x), Some(y)) => {
                self.unit(*x) != self.unit(*y) && (self.moves(*x) || self.moves(*y))
            }
            (Some(x), None) | (None, Some(x)) => self.moves(*x),
            (None, None) => false,
        };
        // (The first occurrence of each tail is weighed above.)
        top || a
            .iter()
            .skip(1)
            .chain(b.iter().skip(1))
            .any(|o| self.moves(*o))
    }

    /// Writes what decides [`Self::between`] to a cache key.
    fn fingerprint(&self, key: &mut Fingerprint) {
        key.u64(self.unit.len() as u64);
        for (o, unit) in &self.unit {
            key.u32(o.0).u32(unit.0).bool(self.moving.contains(unit));
        }
    }
}

/// Cache input for structural changes which shape and placement reads alone
/// cannot detect (for example a hidden second occurrence or a new linked flag).
pub(crate) fn assembly_key<S>(env: &Env<'_, S>) -> u128 {
    let a = env.assembly;
    let mut key = Fingerprint::new("extrude-cut-assembly-v2");
    key.str(&a.root_name).u64(a.components.len() as u64);
    for c in &a.components {
        key.u32(c.uid.0)
            .str(&c.name)
            .bool(c.link.is_some())
            .option(c.created_by, |k, uid| {
                k.u64(uid.0);
            });
        // One of New Components' (mitcad#7513): its area.
        if let Some(area) = c.created_for {
            key.str("created_for").u32(area);
        }
        // The assembly around a design edited in place is left out
        // (mitcad#6250); every other design's key is as it was.
        if c.in_place {
            key.str("in_place");
        }
    }
    key.u64(a.occurrences.len() as u64);
    for o in &a.occurrences {
        key.u32(o.uid.0)
            .u32(o.parent.0)
            .u32(o.component.0)
            .u32(o.number)
            .bool(env.placements.contains_key(&o.uid));
    }
    // What moves against what through joints (mitcad#1667).
    JointMotion::of(env.features, a).fingerprint(&mut key);
    // Which occurrences earlier assembly cuts machined (mitcad#2131).
    env.machined.fingerprint(&mut key);
    // Which placements Remove Component steps ended (mitcad#8216).
    env.ended().fingerprint(&mut key);
    key.finish()
}

/// [`assembly_key`] for a feature that asks neither for a component's name
/// nor what moves against what through joints (mitcad#7018): only the
/// automatic cut scope does. A joint or a rename so leaves an Envelope, a
/// body transfer, a Flex item, a mortise and tenon, a component Move and
/// the sheets of parts as they are. (What such a feature says when it
/// fails or warns may name components, and so may its information:
/// `recompute::evaluate` then reads the whole key too.)
pub(crate) fn structure_key<S>(env: &Env<'_, S>) -> u128 {
    let a = env.assembly;
    let mut key = Fingerprint::new("assembly-structure-v1");
    key.u64(a.components.len() as u64);
    for c in &a.components {
        component_structure(&mut key, c);
    }
    key.u64(a.occurrences.len() as u64);
    for o in &a.occurrences {
        key.u32(o.uid.0)
            .u32(o.parent.0)
            .u32(o.component.0)
            .bool(env.placements.contains_key(&o.uid));
    }
    env.machined.fingerprint(&mut key);
    env.ended().fingerprint(&mut key);
    key.finish()
}

/// What [`structure_key`] takes of a component.
fn component_structure(key: &mut Fingerprint, c: &crate::assembly::ComponentDef) {
    key.u32(c.uid.0)
        .bool(c.link.is_some())
        .option(c.created_by, |k, uid| {
            k.u64(uid.0);
        })
        .bool(c.in_place);
}

/// Whether two assemblies have the same structure as [`structure_key`]
/// tells it, but for what the timeline has placed and machined.
pub(crate) fn same_structure(from: &Assembly, to: &Assembly) -> bool {
    let key = |a: &Assembly| {
        let mut key = Fingerprint::new("structure");
        for c in &a.components {
            component_structure(&mut key, c);
        }
        key.finish()
    };
    from.components.len() == to.components.len()
        && from.occurrences.len() == to.occurrences.len()
        && key(from) == key(to)
        && from.occurrences.iter().zip(&to.occurrences).all(|(a, b)| {
            (a.uid, a.parent, a.component) == (b.uid, b.parent, b.component)
                && a.pattern == b.pattern
        })
}

/// Whether an occurrence of `path` is no longer in the design: an exclusion
/// there leaves nothing alone (mitcad#1236, mitcad#6250). A path whose
/// occurrences all exist but that places another component is no such one:
/// it is a choice gone stale.
pub(crate) fn place_gone(assembly: &Assembly, path: &[OccurrenceUid]) -> bool {
    path.iter().any(|uid| assembly.occurrence(*uid).is_none())
}

/// Where `target` lies in the design at this point, its placements read
/// one by one when `record` (an automatic scope, or one listing every
/// candidate); a saved explicit scope reads them through its
/// [`ScopePlaces`] (mitcad#4588).
fn resolve<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    target: &ComponentTarget,
    record: bool,
) -> Result<Transform, String> {
    // In words for a person, the ids in the detail (mitcad#5967).
    let actual =
        crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &target.occurrence.0)
            .map_err(|detail| crate::notice::said(SCOPE_PLACE_GONE_FAILURE, detail))?;
    if actual != target.component {
        return Err(crate::notice::said(
            SCOPE_PLACE_GONE_FAILURE,
            format!(
                "occurrence {} no longer places component {}",
                target.occurrence, target.component
            ),
        ));
    }
    if record {
        // Missing path reads participate in failure-cache invalidation too.
        for uid in &target.occurrence.0 {
            ctx.placement(*uid);
        }
    }
    world_of(&ctx.env, target)
}

/// Where `target` lies in the design at this point, without reading it:
/// its occurrences' placements, each available here. Its path is not
/// checked against its component ([`resolve`] does). Its failure says it
/// in words, the occurrence's id in the detail (mitcad#5967).
fn world_of<S>(env: &Env<'_, S>, target: &ComponentTarget) -> Result<Transform, String> {
    let mut transform = Transform::IDENTITY;
    for uid in &target.occurrence.0 {
        let Some(placed) = env.placements.get(uid) else {
            return Err(crate::notice::said(
                SCOPE_NOT_PLACED_FAILURE,
                format!("occurrence {uid} is unavailable at this timeline position"),
            ));
        };
        transform = transform.after(placed);
    }
    Ok(transform)
}

/// The paths from the root that place `component` at this point: every
/// occurrence on them is available here.
fn placed_paths<S>(env: &Env<'_, S>, component: ComponentUid) -> Vec<Vec<OccurrenceUid>> {
    env.assembly
        .paths_to(component)
        .into_iter()
        .filter(|path| path.iter().all(|uid| env.placements.contains_key(uid)))
        .collect()
}

/// Whether another component's occurrence at `path` is linked or inside a
/// linked component, so that a cut may not change its definition.
fn read_only(assembly: &Assembly, component: ComponentUid, path: &[OccurrenceUid]) -> bool {
    let linked = |component: ComponentUid| {
        assembly
            .component(component)
            .is_some_and(|c| c.link.is_some())
    };
    linked(component)
        || path
            .iter()
            .filter_map(|uid| assembly.occurrence(*uid))
            .any(|o| linked(o.component))
}

/// What the evaluation of a saved explicit scope reads of the assembly
/// (mitcad#4588), as [`Read::CutScope`]: the places the scope names, with
/// the frames it keeps. Its key ([`scope_key`]) holds what decides the cut
/// there: whether each place still places its component and is available
/// at this point, whether another component's occurrence is machined in
/// this assembly only (linked or placed more than once, mitcad#2131) and
/// the pieces earlier cuts left there, and where each included occurrence
/// of another component lies against the context, unless the cut machines
/// it in a kept frame. Nothing else of the assembly: moving the context
/// with its own bodies, or any occurrence the scope does not name, leaves
/// the key as it is, as it leaves a Local Bodies cut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScopePlaces {
    pub context: ComponentTarget,
    /// The other places it names: included components, and the occurrences
    /// of the bodies it leaves out or picks.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<ComponentTarget>,
    /// The included occurrences with a kept frame (mitcad#2131).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub framed: Vec<ComponentTarget>,
}

/// The key of a saved explicit scope's [`ScopePlaces`] at this point
/// (mitcad#4588).
pub(crate) fn scope_key<S>(env: &Env<'_, S>, places: &ScopePlaces) -> u128 {
    fn place<S>(key: &mut Fingerprint, env: &Env<'_, S>, target: &ComponentTarget) {
        let path = &target.occurrence.0;
        match crate::joints::path_component(env.assembly, ComponentUid::ROOT, path) {
            Ok(component) => key.bool(true).u32(component.0),
            Err(_) => key.bool(false),
        };
        key.u32(target.component.0).u64(path.len() as u64);
        for uid in path {
            key.u32(uid.0).bool(env.placements.contains_key(uid));
        }
        key.option(
            env.assembly
                .component(target.component)
                .and_then(|c| c.created_by),
            |k, uid| {
                k.u64(uid.0);
            },
        );
    }
    let mut key = Fingerprint::new("cut-scope-places-v1");
    let ended = env.ended();
    place(&mut key, env, &places.context);
    let source = world_of(env, &places.context);
    key.bool(source.is_ok());
    key.u64(places.places.len() as u64);
    for target in &places.places {
        place(&mut key, env, target);
        // The own component is cut in its definition, wherever it is
        // (mitcad#769).
        if target.component == places.context.component {
            continue;
        }
        let path = &target.occurrence.0;
        // Removed before the cut (mitcad#8216): nothing to cut there.
        if ended.ends(path) {
            key.str("ended");
        }
        let machined = read_only(env.assembly, target.component, path)
            || placed_paths(env, target.component).len() != 1;
        key.bool(machined);
        // The pieces earlier cuts left at the occurrence (mitcad#2131).
        match env.machined.at(path) {
            Some(o) => {
                key.bool(true)
                    .u32(o.component.0)
                    .u64(o.replaced.len() as u64);
                for (replaced, pieces) in &o.replaced {
                    key.u64(replaced.feature.0)
                        .u32(replaced.index)
                        .u64(pieces.len() as u64);
                    for piece in pieces {
                        key.u64(piece.feature.0).u32(piece.index);
                    }
                }
            }
            None => {
                key.bool(false);
            }
        }
        if machined && places.framed.contains(target) {
            continue;
        }
        // Where it lies against the context, as the discovery works it
        // out (bit for bit: the same key, the same cut).
        match (&source, world_of(env, target)) {
            (Ok(source), Ok(world)) => {
                key.bool(true);
                for bits in crate::recompute::placement_bits(&inverse(&world).after(source)) {
                    key.u64(bits);
                }
            }
            _ => {
                key.bool(false);
            }
        }
    }
    key.finish()
}

/// The target's path places its component in the design, but not at this
/// timeline position: an occurrence on it is not placed yet, or a Remove
/// Component step before ended the placement (mitcad#8216).
fn unplaced<K: Kernel>(ctx: &EvalContext<'_, K>, target: &ComponentTarget) -> bool {
    crate::joints::path_component(ctx.env.assembly, ComponentUid::ROOT, &target.occurrence.0)
        .is_ok_and(|actual| actual == target.component)
        && (target
            .occurrence
            .0
            .iter()
            .any(|uid| !ctx.env.placements.contains_key(uid))
            || ctx.env.ended().ends(&target.occurrence.0))
}

struct Candidate<S> {
    target: ComponentTarget,
    /// From the cut's coordinates into the candidate's: by the placements
    /// at this point, or a machined occurrence's kept frame (mitcad#2131).
    to_local: Transform,
    /// The bodies the occurrence shows: a machined one's pieces in place
    /// of the definition bodies they stand for (mitcad#2131).
    shapes: Vec<(BodyUid, S)>,
    row: CutTargetRow,
    /// An occurrence of a linked component or of one placed more than
    /// once: cut, it is machined in this assembly only (mitcad#2131).
    machined: bool,
    /// The bodies of `shapes` the scope cuts by name (mitcad#3230); none
    /// when it names no bodies.
    picked: Option<Vec<BodyUid>>,
    /// Its bodies bound a side through all ([`Discovery::in_source_frame`]):
    /// every candidate of an automatic scope, and of a discovery for a side
    /// To Next or a hole ([`CutScope::discover_every`]); only the checked
    /// ones of an explicit scope otherwise (mitcad#4588), so that the cut
    /// is the same whether its evaluation reads the other components or
    /// not.
    bounds: bool,
}

pub(crate) struct Discovery<S> {
    candidates: Vec<Candidate<S>>,
}

impl<S> Discovery<S> {
    /// Leaves `bodies` out of every candidate: a Combine's tool bodies
    /// (mitcad#3176), which its cut does not cut.
    pub(crate) fn leave_out(&mut self, bodies: &[BodyUid]) {
        for candidate in &mut self.candidates {
            candidate.shapes.retain(|(uid, _)| !bodies.contains(uid));
        }
    }

    /// The shapes of every candidate's bodies, as they are before the cut:
    /// the faces a Combine cut's Keep Appearances leaves the targets'
    /// (mitcad#5759).
    pub(crate) fn target_shapes(&self) -> Vec<S>
    where
        S: Clone,
    {
        self.candidates
            .iter()
            .flat_map(|candidate| candidate.shapes.iter().map(|(_, shape)| shape.clone()))
            .collect()
    }
}

impl<S: Clone> Discovery<S> {
    /// The bodies of [`Self::in_source_frame`] where their components have
    /// them, not placed in the cut's coordinates: for a hole that needs to
    /// know which bodies there are, not where they lie (mitcad#7526).
    /// Placing one copies it whole.
    pub(crate) fn unplaced(&self) -> Vec<(BodyUid, S)> {
        let any = self.candidates.iter().any(|c| c.bounds);
        self.candidates
            .iter()
            .filter(|c| c.bounds || !any)
            .flat_map(|c| c.shapes.iter().cloned())
            .collect()
    }

    /// The bodies that bound a side through all or To Next, in the cut's
    /// coordinates. An automatic scope's are all available candidates,
    /// unchecked and disabled rows included: Through All does not shrink
    /// when the user excludes the farthest component. An explicit scope's
    /// are those of the components it includes (mitcad#4588): a side
    /// through all still goes through every body it cuts, and the other
    /// components do not decide the cut, so that a cut of its own
    /// component only does not depend on where other parts are. A side To
    /// Next and a hole see every candidate ([`CutScope::discover_every`]).
    /// One that includes nothing (Select none) goes through every candidate
    /// it found, so that the open command still lists them under the
    /// scope's own failure; a saved one found none, and fails with it
    /// ([`CutScope::selects_nothing`]).
    pub(crate) fn in_source_frame<K: Kernel<Shape = S>>(
        &self,
        ctx: &EvalContext<'_, K>,
    ) -> Result<Vec<(BodyUid, S)>, String> {
        let mut bodies = Vec::new();
        let any = self.candidates.iter().any(|c| c.bounds);
        for c in self.candidates.iter().filter(|c| c.bounds || !any) {
            let transform = inverse(&c.to_local);
            for (uid, shape) in &c.shapes {
                bodies.push((
                    *uid,
                    ctx.kernel
                        .transform_shape(shape, &transform, None)
                        .map_err(|e| e.to_string())?,
                ));
            }
        }
        Ok(bodies)
    }
}

/// The bodies of an occurrence's `shapes` that stand for the body `picked`
/// there (mitcad#3230): the body itself when the occurrence shows it, else
/// what shows the same definition body in its place, a machined
/// occurrence's pieces of it (mitcad#2131). None when it is gone.
fn picked_in<S>(
    machined: &crate::assembly_cut::Machined,
    shapes: &[(BodyUid, S)],
    picked: BodyUid,
) -> Vec<BodyUid> {
    if shapes.iter().any(|(uid, _)| *uid == picked) {
        return vec![picked];
    }
    let stands_for = |body: BodyUid| machined.replaced_by(body).unwrap_or(body);
    let wanted = stands_for(picked);
    shapes
        .iter()
        .map(|(uid, _)| *uid)
        .filter(|uid| stands_for(*uid) == wanted)
        .collect()
}

fn row(assembly: &Assembly, target: &ComponentTarget, reason: Option<String>) -> CutTargetRow {
    CutTargetRow {
        component: target.component,
        occurrence: target.occurrence.clone(),
        name: assembly.name(target.component),
        path_name: if target.occurrence.is_empty() {
            assembly.root_name.clone()
        } else {
            format!(
                "{} / {}",
                assembly.root_name,
                assembly.path_name(&target.occurrence.0)
            )
        },
        intersects: false,
        eligible: reason.is_none(),
        checked: false,
        partial: false,
        reason,
        note: None,
        joint_motion: false,
        assembly_cut: false,
        walls: None,
        bodies: Vec::new(),
        kept_whole: false,
        failed: false,
    }
}

impl CutScope {
    /// The places a saved explicit scope's evaluation reads (mitcad#4588,
    /// [`ScopePlaces`]).
    fn scope_places(&self) -> ScopePlaces {
        let mut places: Vec<ComponentTarget> = Vec::new();
        for target in self
            .included()
            .iter()
            .cloned()
            .chain(self.excluded_bodies().iter().map(BodyTarget::target))
            .chain(self.picked_bodies().iter().map(BodyTarget::target))
        {
            if target != self.context && !places.contains(&target) {
                places.push(target);
            }
        }
        let framed = self
            .frames
            .iter()
            .map(|f| ComponentTarget {
                component: f.component,
                occurrence: f.occurrence.clone(),
            })
            .filter(|t| self.included().contains(t))
            .collect();
        ScopePlaces {
            context: self.context.clone(),
            places,
            framed,
        }
    }

    /// The included places of an explicit scope that are candidates at this
    /// point, in the order a discovery of every candidate has them (the
    /// cut then names its pieces alike), each with how many occurrences
    /// place its component here. The own component is a candidate at the
    /// context only (mitcad#769); an included place that no longer places
    /// its component, or is not available here, is said by the discovery.
    fn included_places<S>(
        &self,
        env: &Env<'_, S>,
    ) -> Vec<(ComponentUid, Vec<OccurrenceUid>, usize)> {
        let mut places = Vec::new();
        let ended = env.ended();
        let components = std::iter::once(ComponentUid::ROOT)
            .chain(env.assembly.components.iter().map(|c| c.uid));
        for component in components {
            if !self.included().iter().any(|t| t.component == component) {
                continue;
            }
            // However many are removed (mitcad#8216), the definition stays
            // shared by them: the count is of all.
            let all = placed_paths(env, component);
            let count = all.len();
            if component == self.context.component {
                if self.included().contains(&self.context) {
                    places.push((component, self.context.occurrence.0.clone(), count));
                }
                continue;
            }
            for path in all.into_iter().filter(|path| !ended.ends(path)) {
                if self
                    .included()
                    .iter()
                    .any(|t| t.component == component && t.occurrence.0 == path)
                {
                    places.push((component, path, count));
                }
            }
        }
        places
    }

    /// The scope's candidates at this point, for its cut ([`Self::apply`]).
    /// An automatic scope finds every component the cut may reach, and
    /// reads the whole assembly. A saved explicit scope reads only what it
    /// names (mitcad#4588): the bodies of the components it includes, and
    /// of the assembly its [`ScopePlaces`]; moving other parts, or the
    /// context with its own bodies, leaves its cached result as it is. The
    /// open command's preview of the feature ([`Env::lists_targets`]) finds
    /// every component all the same, for the Affected components list; it
    /// cuts the same.
    pub(crate) fn discover<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<Discovery<K::Shape>, String> {
        self.discover_in(ctx, false)
    }

    /// As [`Self::discover`], with every candidate's bodies bounding the
    /// cut ([`Discovery::in_source_frame`]), in an explicit scope too: a
    /// side To Next ends at the first body of any component it reaches,
    /// and a hole is sized and shaped by all of them, so they read every
    /// candidate.
    pub(crate) fn discover_every<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<Discovery<K::Shape>, String> {
        self.discover_in(ctx, true)
    }

    /// Whether the evaluation reads only what the scope names (mitcad#4588):
    /// a saved explicit scope's, not the open command's preview of it.
    pub(crate) fn reads_named_only<K: Kernel>(&self, ctx: &EvalContext<'_, K>) -> bool {
        matches!(self.targets, TargetScope::Explicit { .. }) && !ctx.env.lists_targets
    }

    /// Reads the assembly as a saved explicit scope does (mitcad#4588,
    /// [`ScopePlaces`]): its places and their key.
    pub(crate) fn read_places<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) {
        let places = self.scope_places();
        let key = scope_key(&ctx.env, &places);
        ctx.reads.push(Read::CutScope(Box::new(places), key));
    }

    /// Reads the whole assembly where a saved explicit scope's recompute
    /// would read only its places: the open command's preview listing every
    /// target says so ([`Read::ListsTargets`], mitcad#5464), so that its
    /// result, whose reads change with every placement, stays that
    /// preview's and the command's OK, a drag's release or an undo
    /// evaluate the scope's own reads.
    pub(crate) fn read_listing<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) {
        if matches!(self.targets, TargetScope::Explicit { .. }) && ctx.env.lists_targets {
            ctx.reads.push(Read::ListsTargets);
        }
    }

    fn discover_in<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        every: bool,
    ) -> Result<Discovery<K::Shape>, String> {
        let automatic = matches!(self.targets, TargetScope::Automatic { .. });
        // A saved explicit scope reads only what it names (mitcad#4588).
        let narrow = !every && self.reads_named_only(ctx);
        if narrow {
            self.read_places(ctx);
        } else {
            // (Every candidate a side To Next or a hole reads is read alike
            // by the preview and a recompute: no listing of its own.)
            if !every {
                self.read_listing(ctx);
            }
            ctx.reads.push(Read::Assembly(assembly_key(&ctx.env)));
            // Missing path reads participate in failure-cache invalidation too.
            for path in self.paths() {
                for uid in &path.0 {
                    ctx.placement(*uid);
                }
            }
        }
        if self.context.component != ctx.component() {
            return Err("cut_scope.context must name the extrusion's owning component".to_owned());
        }
        let source_world = resolve(ctx, &self.context, !narrow)?;
        // Each candidate's place: its component, its path and how many
        // occurrences place the component at this point.
        let mut places = Vec::new();
        let mut component_shapes = BTreeMap::new();
        if narrow {
            places = self.included_places(&ctx.env);
            for (component, _, _) in &places {
                if !component_shapes.contains_key(component) {
                    let shapes = ctx.bodies_in(*component);
                    component_shapes.insert(*component, shapes);
                }
            }
        } else {
            let ended = ctx.env.ended();
            let components: Vec<_> = std::iter::once(ComponentUid::ROOT)
                .chain(ctx.env.assembly.components.iter().map(|c| c.uid))
                .collect();
            for component in components {
                let shapes = ctx.bodies_in(component);
                component_shapes.insert(component, shapes);
                let all_paths = placed_paths(&ctx.env, component);
                let occurrences = all_paths.len();
                // The extrusion's own component is cut in its own
                // definition (mitcad#769), as any of its features is: its
                // bodies are one candidate, in the context's frame, however
                // many occurrences place it, and the result shows in all of
                // them. Only another component's shared definition stays
                // refused below.
                if component == self.context.component {
                    places.push((component, self.context.occurrence.0.clone(), occurrences));
                } else {
                    // Not what a Remove Component step before the cut
                    // ended (mitcad#8216).
                    places.extend(
                        all_paths
                            .into_iter()
                            .filter(|p| !ended.ends(p))
                            .map(|p| (component, p, occurrences)),
                    );
                }
            }
        }
        // An automatic scope leaves alone what moves against the context
        // through joints (mitcad#1667): its bodies would change with the
        // mechanism's pose. An explicit scope cuts what the user chose.
        let motion = automatic.then(|| JointMotion::of(ctx.env.features, ctx.env.assembly));
        let mut candidates = Vec::new();
        for (component, path, occurrences) in places {
            let own = component == self.context.component;
            let target = ComponentTarget {
                component,
                occurrence: OccurrencePath(path.clone()),
            };
            let readonly = read_only(ctx.env.assembly, component, &path);
            // Another component's occurrence whose definition the cut may
            // not change, being linked or shared, is machined instead
            // (mitcad#2131): in this assembly only, when the scope includes
            // it by name. An automatic scope leaves it out until it is
            // checked, so that a cut through linked hardware stays as it
            // was.
            let machined = !own && (readonly || occurrences != 1);
            // The assembly around a design edited in place (mitcad#6250) is
            // not the design's: an automatic scope never reaches it, so the
            // cut is the same in the mode, saved and opened on its own.
            let around = !own
                && ctx
                    .env
                    .assembly
                    .component(component)
                    .is_some_and(|c| c.in_place);
            let reason = if automatic && around {
                Some(AROUND_THE_DESIGN.to_owned())
            } else if machined {
                automatic.then(|| {
                    if readonly {
                        MACHINE_LINKED.to_owned()
                    } else {
                        MACHINE_SHARED.to_owned()
                    }
                })
            } else if !own
                && motion
                    .as_ref()
                    .is_some_and(|m| m.between(&path, &self.context.occurrence.0))
            {
                Some(MOVES_THROUGH_JOINTS.to_owned())
            } else {
                None
            };
            let world = resolve(ctx, &target, !narrow)?;
            // The own component's bodies are where the context is: cut as
            // they are, wherever the context lies (mitcad#4588). A machined
            // occurrence keeps the frame the cut was made in (mitcad#2131):
            // what moves the part later does not move the removed material
            // on it.
            let to_local = match self.frame_of(&target) {
                _ if own => Transform::IDENTITY,
                Some(frame) if machined => frame,
                _ => inverse(&world).after(&source_world),
            };
            let joint_motion = reason.as_deref() == Some(MOVES_THROUGH_JOINTS);
            let mut target_row = row(ctx.env.assembly, &target, reason);
            target_row.joint_motion = joint_motion;
            target_row.assembly_cut = machined && automatic;
            if machined && !automatic {
                target_row.note = Some(crate::assembly_cut::MACHINED_NOTE.to_owned());
            }
            if own && occurrences > 1 {
                target_row.note = Some(format!(
                    "Component being edited; the cut changes all {occurrences} occurrences."
                ));
            }
            // A machined occurrence is what its pieces are.
            let shapes = if machined {
                ctx.bodies_at(component, &path)
            } else {
                component_shapes
                    .get(&component)
                    .cloned()
                    .unwrap_or_default()
            };
            let bounds = automatic || every || self.checked(&target);
            candidates.push(Candidate {
                row: target_row,
                target,
                to_local,
                shapes,
                machined,
                picked: None,
                bounds,
            });
        }
        let mut report = self.report();
        let mut error = None;
        // Each stored place, and whether it is an exclusion.
        let stored: Vec<_> = self
            .stored_targets()
            .iter()
            .map(|t| (t.clone(), automatic))
            .chain(self.excluded_bodies().iter().map(|b| (b.target(), true)))
            .collect();
        for (target, exclusion) in stored {
            // An exclusion of an occurrence not placed at this timeline
            // position (its maker comes later or is suppressed) leaves
            // nothing alone here (mitcad#1236); nor does one of an
            // occurrence the design does not have (mitcad#6250: designs
            // saved from Edit in Place named the assembly around them).
            if exclusion
                && (unplaced(ctx, &target) || place_gone(ctx.env.assembly, &target.occurrence.0))
            {
                continue;
            }
            // Removed by a step before the cut (mitcad#8216): not placed here,
            // though its placement evaluates. The cut's own component is cut
            // in its definition, whatever is removed.
            let placed = if target != self.context && ctx.env.ended().ends(&target.occurrence.0) {
                Err(crate::notice::said(
                    SCOPE_NOT_PLACED_FAILURE,
                    format!(
                        "a Remove Component step before the cut ended occurrence {}",
                        target.occurrence
                    ),
                ))
            } else {
                resolve(ctx, &target, !narrow)
            };
            if let Err(message) = placed {
                // The feature's error says it in words, its detail naming
                // the occurrence and component for agents (mitcad#5967);
                // the row, under the component's name, says it in words
                // too (mitcad#5911).
                error.get_or_insert(message);
                if !report
                    .rows
                    .iter()
                    .any(|r| r.component == target.component && r.occurrence == target.occurrence)
                {
                    let reason = if unplaced(ctx, &target) {
                        SCOPE_NOT_PLACED_HERE
                    } else {
                        SCOPE_PLACE_GONE
                    };
                    report
                        .rows
                        .push(row(ctx.env.assembly, &target, Some(reason.to_owned())));
                }
            }
        }
        // The own component is one target, at the context occurrence
        // (mitcad#769); including it at another occurrence is no
        // occurrence-specific cut either.
        if let TargetScope::Explicit { included, .. } = &self.targets
            && let Some(target) = included
                .iter()
                .find(|t| t.component == self.context.component && **t != self.context)
        {
            let message = crate::notice::said(
                SCOPE_OWN_ELSEWHERE_FAILURE,
                format!(
                    "component {} is cut in its own definition; include it at the context occurrence {}",
                    target.component, self.context.occurrence
                ),
            );
            error.get_or_insert(message);
            report.rows.push(row(
                ctx.env.assembly,
                target,
                Some(SCOPE_OWN_ELSEWHERE.to_owned()),
            ));
        }
        for body in self.excluded_bodies() {
            // A body not made yet at this position, or consumed before it,
            // leaves nothing alone (mitcad#1236), nor does one at an
            // occurrence the design does not have (mitcad#6250); one in
            // another component is a stale choice.
            if place_gone(ctx.env.assembly, &body.occurrence.0) {
                continue;
            }
            if ctx
                .env
                .owners
                .get(&body.body)
                .is_some_and(|owner| *owner != body.component)
            {
                let message = crate::notice::said(
                    SCOPE_BODY_GONE_FAILURE,
                    format!(
                        "excluded body {} is no longer in component {}",
                        body.body, body.component
                    ),
                );
                error.get_or_insert(message);
                report.rows.push(row(
                    ctx.env.assembly,
                    &body.target(),
                    Some(SCOPE_BODY_GONE.to_owned()),
                ));
            }
        }
        // The bodies it cuts by name (mitcad#3230), found where they were
        // picked: one that is gone or a mesh body fails the cut before
        // anything is cut, its occurrence's row saying why. The failure
        // names that occurrence first, as a failing Boolean of a target
        // does (`apply`), so that a panel without the rows (Combine's
        // Target Bodies) still says which target it is (mitcad#3486).
        if !self.picked_bodies().is_empty() {
            for candidate in &mut candidates {
                candidate.picked = Some(Vec::new());
            }
            for picked in self.picked_bodies() {
                let target = picked.target();
                // An occurrence that is not placed is said above.
                let Some(candidate) = candidates.iter_mut().find(|c| c.target == target) else {
                    continue;
                };
                let found = picked_in(ctx.env.machined, &candidate.shapes, picked.body);
                let refusal = if found.is_empty() {
                    Some(PICKED_GONE.to_owned())
                } else {
                    found
                        .iter()
                        .find(|body| {
                            candidate
                                .shapes
                                .iter()
                                .any(|(uid, shape)| uid == *body && ctx.is_mesh(shape))
                        })
                        .map(|body| ctx.mesh_refusal(*body))
                };
                if let Some(message) = refusal {
                    error.get_or_insert_with(|| format!("{}: {message}", candidate.row.path_name));
                    let mut failed = candidate.row.clone();
                    failed.eligible = false;
                    failed.reason = Some(message);
                    report.rows.push(failed);
                    continue;
                }
                if let Some(bodies) = &mut candidate.picked {
                    bodies.extend(found);
                }
            }
        }
        if let Some(message) = error {
            ctx.cut_targets = Some(report);
            return Err(message);
        }
        Ok(Discovery { candidates })
    }

    /// Whether the cut takes `body` of `candidate` when it takes the
    /// candidate: not excluded, and picked where the scope names its bodies
    /// (mitcad#3230).
    fn takes<S>(&self, candidate: &Candidate<S>, body: BodyUid) -> bool {
        !self
            .excluded_bodies()
            .iter()
            .any(|b| b.body == body && b.target() == candidate.target)
            && candidate
                .picked
                .as_ref()
                .is_none_or(|picked| picked.contains(&body))
    }

    pub(crate) fn apply<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        discovery: Discovery<K::Shape>,
        tool: K::Shape,
    ) -> Result<FeatureOutput<K::Shape>, String> {
        let mut report = self.report();
        let mut output = FeatureOutput {
            tool: Some(tool.clone()),
            ..FeatureOutput::default()
        };
        let mut failed = None;
        // The machined pieces' ids given so far (mitcad#2131).
        let mut taken: Vec<BodyUid> = Vec::new();
        // Included occurrences to machine that the cut does not reach.
        let mut missed = 0usize;
        // An included occurrence the cut changes in its definition.
        let mut plain_included = false;
        // Bodies picked by name that the cut does not reach (mitcad#3230).
        let mut unreached = 0usize;
        // Other components' bodies an automatic scope leaves as they are
        // because the cut would take them away whole (mitcad#4329).
        let mut kept_whole = 0usize;
        let automatic = matches!(&self.targets, TargetScope::Automatic { .. });
        for mut candidate in discovery.candidates {
            if matches!(&self.targets, TargetScope::Explicit { included, .. } if included.contains(&candidate.target))
                && let Some(reason) = &candidate.row.reason
            {
                failed.get_or_insert_with(|| format!("{}: {reason}", candidate.row.path_name));
            }
            let local_tool = ctx
                .kernel
                .transform_shape(&tool, &candidate.to_local, None)
                .map_err(|e| e.to_string())?;
            let tool_bounds = ctx
                .kernel
                .bounding_box(&local_tool)
                .map_err(|e| e.to_string())?;
            let requested = self.checked(&candidate.target) && candidate.row.eligible;
            let mut touched: Vec<(BodyUid, BooleanOutput<K::Shape>)> = Vec::new();
            let mut boolean_failed = false;
            let mut reached: Vec<(BodyUid, &K::Shape)> = Vec::new();
            for (uid, shape) in &candidate.shapes {
                // Mesh bodies are not cut (mitcad#399); where the scope
                // names its bodies (mitcad#3230), the others are not tried.
                if ctx.is_mesh(shape)
                    || candidate
                        .picked
                        .as_ref()
                        .is_some_and(|picked| !picked.contains(uid))
                {
                    continue;
                }
                let bounds = ctx.kernel.bounding_box(shape).map_err(|e| e.to_string())?;
                if let (Some(a), Some(b)) = (&tool_bounds, &bounds)
                    && !a.overlaps(b, 1e-7)
                {
                    continue;
                }
                reached.push((*uid, shape));
            }
            // All at once where that works (mitcad#8151); else one by one,
            // which tells the body that fails.
            let mut at_once = cut_at_once(ctx.kernel, &reached, &local_tool)?.into_iter();
            for (uid, shape) in &reached {
                let cut = match at_once.next() {
                    Some(cut) => Ok(cut),
                    None => ctx.kernel.boolean(BooleanOp::Cut, &[*shape], &local_tool),
                };
                match cut {
                    Ok(result) if result.touched.first() == Some(&true) => {
                        touched.push((*uid, result))
                    }
                    Ok(_) => {}
                    Err(error) => {
                        boolean_failed = true;
                        let detail = error.to_string();
                        if KernelError::is_out_of_memory(&detail)
                            || detail.contains("canceled")
                            || detail.contains("canceled")
                        {
                            return Err(detail);
                        }
                        let message = format!("{}: {error}", candidate.row.path_name);
                        if requested && self.takes(&candidate, *uid) {
                            failed.get_or_insert(message);
                            candidate.row.eligible = false;
                        }
                        // The row says why under its own name (mitcad#5895):
                        // the kernel's text without the name again, its
                        // places in its tail for the list's hover.
                        candidate.row.failed = true;
                        candidate.row.reason.get_or_insert(error.to_string());
                        // An excluded body's failed intersection check does
                        // not disable the other requested bodies in its row.
                        candidate.row.bodies.push(CutBody {
                            body: *uid,
                            name: uid.to_string(),
                            checked: false,
                        });
                    }
                }
            }
            candidate.row.intersects = !touched.is_empty();
            let selected = self.checked(&candidate.target) && candidate.row.eligible;
            match &candidate.picked {
                // Bodies picked by name that the cut does not reach stay as
                // they are (mitcad#3230), said below.
                Some(picked) if selected => {
                    unreached += picked
                        .iter()
                        .filter(|body| !touched.iter().any(|(uid, _)| uid == *body))
                        .count();
                }
                Some(_) => {}
                None => {
                    if candidate.machined && selected && touched.is_empty() && !boolean_failed {
                        missed += 1;
                    }
                }
            }
            if !candidate.machined && self.included().contains(&candidate.target) {
                plain_included = true;
            }
            // A machined occurrence's new pieces by the definition body they
            // stand for, and its earlier pieces cut again (mitcad#2131).
            let mut machined_now: BTreeMap<BodyUid, Vec<BodyUid>> = BTreeMap::new();
            let mut machined_cut: Vec<BodyUid> = Vec::new();
            for (body, result) in touched {
                let mut checked = selected && self.takes(&candidate, body);
                let pieces: Vec<K::Shape> = result
                    .pieces
                    .into_iter()
                    .filter(|p| p.sources.contains(&0))
                    .map(|p| p.shape)
                    .collect();
                // An automatic scope finds its targets again at every
                // recompute, so a part that comes to lie in the tool (its
                // joint deleted, mitcad#4329) would be taken away whole
                // without anyone choosing it: another component's body the
                // cut leaves nothing of stays as it is, said below.
                if checked
                    && automatic
                    && pieces.is_empty()
                    && !candidate.machined
                    && candidate.target.component != self.context.component
                {
                    checked = false;
                    kept_whole += 1;
                    candidate.row.kept_whole = true;
                    candidate
                        .row
                        .reason
                        .get_or_insert_with(|| KEPT_WHOLE_ROW.to_owned());
                }
                candidate.row.bodies.push(CutBody {
                    body,
                    name: body.to_string(),
                    checked,
                });
                if !checked {
                    continue;
                }
                report.selected_bodies += 1;
                if candidate.machined {
                    // An assembly cut (mitcad#2131): the occurrence shows
                    // pieces of its own; the definition stays.
                    let machined = ctx.env.machined;
                    let replaces = machined.replaced_by(body).unwrap_or(body);
                    if machined.component_of(body).is_some() {
                        // A piece of an earlier cut, cut again.
                        output.changes.push(BodyChange::Remove(body));
                        machined_cut.push(body);
                    }
                    let ids = machined_now.entry(replaces).or_default();
                    for piece in pieces {
                        let uid = crate::assembly_cut::piece_uid(
                            ctx.uid,
                            &candidate.target.occurrence.0,
                            replaces,
                            ids.len(),
                            &taken,
                        );
                        taken.push(uid);
                        ids.push(uid);
                        output.changes.push(BodyChange::Set(uid, piece));
                        output
                            .owners
                            .insert(uid, crate::assembly_cut::MACHINED_HOLDER);
                    }
                    continue;
                }
                // The pieces' ids (mitcad#408); none left for the body
                // removes it.
                let named = ctx.piece_ids(body, pieces);
                if !named.iter().any(|(id, _)| *id == body) {
                    output.changes.push(BodyChange::Remove(body));
                }
                for (uid, piece) in named {
                    output.changes.push(BodyChange::Set(uid, piece));
                    output.owners.insert(uid, candidate.target.component);
                }
            }
            // What the occurrence shows of each body it machined: the
            // earlier pieces this cut did not reach, then its own.
            for (replaces, new) in machined_now {
                let earlier = ctx
                    .env
                    .machined
                    .at(&candidate.target.occurrence.0)
                    .and_then(|m| m.replaced.get(&replaces))
                    .cloned()
                    .unwrap_or_default();
                let pieces = earlier
                    .into_iter()
                    .filter(|piece| !machined_cut.contains(piece))
                    .chain(new)
                    .collect();
                output.machined.push(crate::assembly_cut::MachinedChange {
                    occurrence: candidate.target.occurrence.clone(),
                    component: candidate.target.component,
                    replaces,
                    pieces,
                });
            }
            let checked_count = candidate.row.bodies.iter().filter(|b| b.checked).count();
            candidate.row.bodies.sort_by_key(|b| b.body);
            candidate.row.checked = checked_count > 0;
            candidate.row.partial =
                checked_count > 0 && checked_count != candidate.row.bodies.len();
            if candidate.row.checked {
                report.selected_components += 1;
            }
            if candidate.row.intersects
                || self.stored_targets().contains(&candidate.target)
                || self
                    .excluded_bodies()
                    .iter()
                    .any(|b| b.target() == candidate.target)
                || boolean_failed
            {
                report.rows.push(candidate.row);
            }
        }
        // An occurrence it machines that the cut no longer reaches (after
        // Update Link brought the part's new geometry, mitcad#2131) is left
        // as it is, with a warning; so is the whole cut when it machines
        // nothing else and reaches nothing.
        if missed > 0 {
            ctx.warn(MACHINED_MISSED);
        }
        if report.selected_bodies == 0 && missed > 0 && !plain_included && failed.is_none() {
            report.can_commit = true;
            ctx.cut_targets = Some(report);
            return Ok(output);
        }
        // A whole body of another component left as it is (mitcad#4329):
        // said on the cut; a cut that takes nothing else fails with it.
        if kept_whole > 0 && failed.is_none() {
            if report.selected_bodies == 0 && self.picked_bodies().is_empty() {
                failed = Some(KEPT_WHOLE_ONLY.to_owned());
            } else {
                ctx.warn(KEPT_WHOLE);
            }
        }
        // Picked bodies the tool misses are left as they are, as a one-body
        // Combine leaves its target (mitcad#2810): said, the cut kept.
        if unreached > 0 && failed.is_none() {
            let message = if report.selected_bodies == 0 {
                PICKED_ALL_UNREACHED
            } else if unreached == 1 {
                PICKED_ONE_UNREACHED
            } else {
                PICKED_SOME_UNREACHED
            };
            ctx.remark(message, Vec::new());
        }
        if report.selected_bodies == 0 && self.picked_bodies().is_empty() {
            failed.get_or_insert_with(|| if matches!(&self.targets, TargetScope::Explicit { included, .. } if included.is_empty()) {
                NO_COMPONENTS_SELECTED.to_owned()
            } else { NO_INTERSECTION.to_owned() });
        }
        report.can_commit = failed.is_none();
        ctx.cut_targets = Some(report);
        match failed {
            Some(message) => Err(message),
            None => Ok(output),
        }
    }

    /// Whether `tool` would cut a body this cut may take (mitcad#1676): a
    /// body of a checked, eligible component that is neither excluded nor
    /// a mesh. Nothing is reported or changed; a body whose intersection
    /// fails counts as not cut.
    pub(crate) fn would_cut<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        discovery: &Discovery<K::Shape>,
        tool: &K::Shape,
    ) -> Result<bool, String> {
        for candidate in &discovery.candidates {
            if !(self.checked(&candidate.target) && candidate.row.eligible) {
                continue;
            }
            if self.cuts_candidate(ctx, candidate, tool)? {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Whether `tool` (in the cut's own frame) would cut a body of
    /// `candidate` that is neither excluded nor a mesh. A body whose
    /// intersection fails counts as not cut.
    fn cuts_candidate<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        candidate: &Candidate<K::Shape>,
        tool: &K::Shape,
    ) -> Result<bool, String> {
        let local_tool = ctx
            .kernel
            .transform_shape(tool, &candidate.to_local, None)
            .map_err(|e| e.to_string())?;
        let tool_bounds = ctx
            .kernel
            .bounding_box(&local_tool)
            .map_err(|e| e.to_string())?;
        for (uid, shape) in &candidate.shapes {
            if ctx.is_mesh(shape) || !self.takes(candidate, *uid) {
                continue;
            }
            let bounds = ctx.kernel.bounding_box(shape).map_err(|e| e.to_string())?;
            if let (Some(a), Some(b)) = (&tool_bounds, &bounds)
                && !a.overlaps(b, 1e-7)
            {
                continue;
            }
            match ctx.kernel.boolean(BooleanOp::Cut, &[shape], &local_tool) {
                Ok(result) if result.touched.first() == Some(&true) => return Ok(true),
                Ok(_) => {}
                Err(error) => {
                    let detail = error.to_string();
                    if KernelError::is_out_of_memory(&detail)
                        || detail.contains("canceled")
                        || detail.contains("canceled")
                    {
                        return Err(detail);
                    }
                }
            }
        }
        Ok(false)
    }
}

/// What `tool` leaves of each of `bodies`, cut by the kernel in one call that
/// may work on them beside each other (mitcad#8151,
/// [`Kernel::cut_at_once`]): each as [`Kernel::boolean`] gives it for that body
/// alone. Empty for fewer than two bodies, where the kernel has no such call
/// and where one of the bodies fails: they are then cut one by one. An error
/// only when the kernel ran out of memory or was cancelled.
fn cut_at_once<K: Kernel>(
    kernel: &K,
    bodies: &[(BodyUid, &K::Shape)],
    tool: &K::Shape,
) -> Result<Vec<BooleanOutput<K::Shape>>, String> {
    if bodies.len() < 2 {
        return Ok(Vec::new());
    }
    let targets: Vec<&K::Shape> = bodies.iter().map(|(_, shape)| *shape).collect();
    let cut = match kernel.cut_at_once(&targets, tool) {
        Ok(cut) => cut,
        Err(error) => {
            let detail = error.to_string();
            return if KernelError::is_out_of_memory(&detail) || detail.contains("canceled") {
                Err(detail)
            } else {
                Ok(Vec::new())
            };
        }
    };
    let mut each: Vec<BooleanOutput<K::Shape>> = cut
        .touched
        .iter()
        .map(|touched| BooleanOutput {
            pieces: Vec::new(),
            touched: vec![*touched],
        })
        .collect();
    for piece in cut.pieces {
        if let Some(own) = piece.sources.first().and_then(|i| each.get_mut(*i)) {
            own.pieces.push(BooleanPiece {
                shape: piece.shape,
                sources: vec![0],
            });
        }
    }
    Ok(each)
}

/// Why a mirror or a pattern does not repeat a scoped cut in its own
/// component (mitcad#2126): its copies would change only the own
/// component's bodies, where the cut changes more or nothing.
pub(crate) enum ReplayRefusal {
    /// The cut also cuts another component at an occurrence: its result
    /// changed a body there, or its explicit scope includes it.
    AlsoCuts(ComponentTarget),
    /// A copy would cut a body of another component at an occurrence.
    CopyCuts(ComponentTarget),
    /// The own component's row is not eligible, for this reason.
    Own(String),
    /// No body of the own component is left to cut.
    NoOwnBodies,
}

impl ReplayRefusal {
    /// The failure of the mirror or the pattern being evaluated that
    /// repeats `cut`: in words with the cut's and the component's names,
    /// the other component's occurrence as its place
    /// ([`crate::notice::FeatureError`]).
    pub(crate) fn text<K: Kernel>(self, ctx: &EvalContext<'_, K>, cut: FeatureUid) -> String {
        let name = ctx.feature_name(cut);
        let mirror = ctx
            .feature_entry(ctx.uid)
            .is_ok_and(|entry| matches!(entry.def, FeatureDef::Mirror(_)));
        let place = match &self {
            Self::AlsoCuts(target) | Self::CopyCuts(target) => Some(target.clone()),
            Self::Own(_) | Self::NoOwnBodies => None,
        };
        let other = place
            .as_ref()
            .map(|target| ctx.env.assembly.name(target.component))
            .unwrap_or_default();
        let message = match (self, mirror) {
            (Self::AlsoCuts(_), true) => format!(
                "Could not mirror {name}: it also cuts {other}, and a mirrored or patterned cut \
                 changes only the bodies of its own component. Leave that component out in the \
                 cut's Affected components."
            ),
            (Self::AlsoCuts(_), false) => format!(
                "Could not repeat {name} in the pattern: it also cuts {other}, and a mirrored or \
                 patterned cut changes only the bodies of its own component. Leave that \
                 component out in the cut's Affected components."
            ),
            (Self::CopyCuts(_), true) => format!(
                "Could not mirror {name}: its mirrored copy would also cut {other}, and a \
                 mirrored or patterned cut changes only the bodies of its own component."
            ),
            (Self::CopyCuts(_), false) => format!(
                "Could not repeat {name} in the pattern: a copy of it would also cut {other}, \
                 and a mirrored or patterned cut changes only the bodies of its own component."
            ),
            (Self::Own(reason), true) => format!("Could not mirror {name}: {reason}"),
            (Self::Own(reason), false) => {
                format!("Could not repeat {name} in the pattern: {reason}")
            }
            (Self::NoOwnBodies, true) => format!(
                "Could not mirror {name}: it cuts no body of its own component, and a mirrored \
                 or patterned cut changes only the bodies of its own component."
            ),
            (Self::NoOwnBodies, false) => format!(
                "Could not repeat {name} in the pattern: it cuts no body of its own component, \
                 and a mirrored or patterned cut changes only the bodies of its own component."
            ),
        };
        let mut error = crate::notice::FeatureError::new(message);
        if let Some(target) = place
            && !target.occurrence.is_empty()
        {
            error = error.at(crate::notice::NoticePlace::occurrence(
                target.occurrence.to_string(),
            ));
        }
        error.text()
    }
}

/// The failure of a cut that reaches no body it may take.
pub(crate) const NO_INTERSECTION: &str = "No eligible components intersect the cut";

/// The failure of an explicit scope that includes nothing.
pub(crate) const NO_COMPONENTS_SELECTED: &str = "No components selected";

// A scope that names the bodies it cuts (mitcad#3230: a Combine Cut's
// Target Bodies).

/// A body named twice.
pub const PICKED_TWICE: &str = "a target body is listed more than once";
/// A body whose occurrence the scope does not include.
pub const PICKED_NOT_INCLUDED: &str = "a target body lies in a component the cut does not include";
/// A body both cut and left out.
pub const PICKED_EXCLUDED: &str = "a target body is also left out of the cut";
/// A body no longer where it was picked, on its row and as the failure.
pub const PICKED_GONE: &str = "A target body is no longer there: an earlier change removed it or moved it to another component. Pick the target bodies again.";
/// One picked body the tools do not reach (a remark).
pub const PICKED_ONE_UNREACHED: &str =
    "The tools remove no material from one of the target bodies, so it is unchanged.";
/// Several (a remark).
pub const PICKED_SOME_UNREACHED: &str =
    "The tools remove no material from some of the target bodies, so they are unchanged.";
/// None of them (a remark).
pub const PICKED_ALL_UNREACHED: &str =
    "The tools remove no material from the target bodies, so they are unchanged.";

/// [`NO_INTERSECTION`] when the cut flipped would reach one (mitcad#1676):
/// a cut drawn away from the body is the usual beginner's miss.
pub(crate) const NO_INTERSECTION_TRY_FLIP: &str =
    "No eligible components intersect the cut. Try Flip: the other direction cuts a component";
