// SPDX-License-Identifier: MIT
//! The degrees of freedom of the components' occurrences, kept with what
//! they were worked out from (mitcad#6427). The application asks for them
//! at every refresh, and the rank analysis of a large assembly's joint
//! equations takes seconds, so a change that moves nothing (a component
//! shown or hidden, renamed or coloured) waited for the same answer again.
//!
//! A report is given again while every input of `joints::dof_report` is
//! the same ([`DofInputs`], compared by value): the joints and constraint
//! rows in effect, the motion links and rigid groups, the grounding, the
//! flexible occurrences, and where the joints' sides are. No command has
//! to say that it changed something, so an undo, a marker move or a new
//! command needs nothing here. What `dof_report` starts to read must be
//! added to [`DofInputs`].

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Mutex, MutexGuard, PoisonError};

use super::Document;
use crate::assembly::Assembly;
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::{ActiveJoint, DofReport, FlexGroup, JointsState, dof_report};
use crate::kernel::Kernel;
use crate::motion_links::ActiveLink;
use crate::transform::Transform;

/// What an occurrence gives the analysis besides where it is.
#[derive(Debug, Clone, PartialEq)]
struct OccurrenceInput {
    uid: OccurrenceUid,
    component: ComponentUid,
    parent: ComponentUid,
    grounded: bool,
    /// A pattern's copy, and whether the pattern has placed it.
    pattern: Option<bool>,
    /// Flexible, and whether with free parts.
    flexible: Option<bool>,
}

/// Everything the report of one component is worked out from.
#[derive(Debug, Clone, PartialEq)]
struct DofInputs {
    /// The occurrences placed in the component and in the components its
    /// flexible occurrences place (nested ones too), and those the joints'
    /// paths and the rigid groups name, in the assembly's order.
    occurrences: Vec<OccurrenceInput>,
    /// The component's joints and constraint rows in effect, those brought
    /// in through flexible occurrences too, in timeline order.
    active: Vec<ActiveJoint>,
    /// Where the two sides of each of `active` are: all the analysis takes
    /// of the placements. A part inside a flexible occurrence is placed
    /// for that occurrence alone, which moves the sides of the parent's
    /// joints and not those of the part's own component.
    frames: Vec<(Transform, Transform)>,
    /// The sides of the own joints of the components placed flexible in
    /// it: which of their occurrences move there (`joints::flex_unit`).
    inner: Vec<(ComponentUid, Option<OccurrenceUid>, Option<OccurrenceUid>)>,
    links: Vec<ActiveLink>,
    groups: Vec<(FeatureUid, ComponentUid, Vec<OccurrenceUid>)>,
    flex_groups: Vec<FlexGroup>,
}

impl DofInputs {
    fn of(
        assembly: &Assembly,
        joints: &JointsState,
        placements: &BTreeMap<OccurrenceUid, Transform>,
        component: ComponentUid,
    ) -> Self {
        // The component and those its flexible occurrences place.
        let mut reached = vec![component];
        let mut next = 0;
        while let Some(parent) = reached.get(next).copied() {
            next += 1;
            for o in &assembly.occurrences {
                if o.parent == parent && o.flexible.is_some() && !reached.contains(&o.component) {
                    reached.push(o.component);
                }
            }
        }
        let active: Vec<ActiveJoint> = joints
            .active
            .iter()
            .filter(|j| j.component == component)
            .cloned()
            .collect();
        let inner = joints
            .active
            .iter()
            .filter(|j| {
                j.component != component && j.under.is_empty() && reached.contains(&j.component)
            })
            .map(|j| (j.component, j.a.first().copied(), j.b.first().copied()))
            .collect();
        let links = joints
            .links
            .iter()
            .filter(|l| l.component == component)
            .cloned()
            .collect();
        let groups: Vec<_> = joints
            .groups
            .iter()
            .filter(|(_, c, _)| reached.contains(c))
            .cloned()
            .collect();
        let flex_groups = joints.flex_groups.clone();
        let frames = active
            .iter()
            .map(|j| j.frames(placements, &joints.flexed))
            .collect();
        let mut named: BTreeSet<OccurrenceUid> = active
            .iter()
            .flat_map(|j| j.a.iter().chain(&j.b))
            .copied()
            .collect();
        named.extend(groups.iter().flat_map(|(_, _, members)| members));
        named.extend(flex_groups.iter().flat_map(|(_, _, _, members)| members));
        let occurrences = assembly
            .occurrences
            .iter()
            .filter(|o| reached.contains(&o.parent) || named.contains(&o.uid))
            .map(|o| OccurrenceInput {
                uid: o.uid,
                component: o.component,
                parent: o.parent,
                grounded: o.grounded,
                pattern: o.pattern.as_ref().map(|_| placements.contains_key(&o.uid)),
                flexible: o.flexible.as_ref().map(|f| f.free_parts),
            })
            .collect();
        Self {
            occurrences,
            active,
            frames,
            inner,
            links,
            groups,
            flex_groups,
        }
    }
}

/// A component's last report and what it was worked out from.
#[derive(Debug)]
struct Kept {
    inputs: DofInputs,
    report: DofReport,
}

/// The last report of each component asked about, a side cache of the
/// document ([`Document::side_cache`]): never saved or undone.
#[derive(Debug, Default)]
pub(crate) struct DofReports {
    kept: Mutex<BTreeMap<ComponentUid, Kept>>,
    /// The analyses done (the tests' counter, [`Document::dof_analyses`]).
    #[cfg(any(test, feature = "testing"))]
    analyses: std::sync::atomic::AtomicU64,
}

impl DofReports {
    fn lock(&self) -> MutexGuard<'_, BTreeMap<ComponentUid, Kept>> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn report(
        &self,
        assembly: &Assembly,
        joints: &JointsState,
        placements: &BTreeMap<OccurrenceUid, Transform>,
        component: ComponentUid,
    ) -> DofReport {
        let inputs = DofInputs::of(assembly, joints, placements, component);
        if let Some(kept) = self.lock().get(&component)
            && kept.inputs == inputs
        {
            return kept.report.clone();
        }
        #[cfg(any(test, feature = "testing"))]
        self.analyses
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let report = dof_report(assembly, joints, placements, component);
        let mut kept = self.lock();
        // Reports of components that are gone go with them.
        kept.retain(|c, _| c.is_root() || assembly.component(*c).is_some());
        kept.insert(
            component,
            Kept {
                inputs,
                report: report.clone(),
            },
        );
        report
    }
}

impl<K: Kernel> Document<K> {
    /// The remaining degrees of freedom of a component's top-level
    /// occurrences at the marker (the rank of the joint equations; see
    /// [`DofReport`]). Worked out again only when something it depends on
    /// has changed since the component was last asked about (mitcad#6427).
    pub fn joint_dof(&self, component: ComponentUid) -> DofReport {
        self.side_cache::<DofReports>().report(
            &self.state.assembly,
            &self.result.joints,
            &self.result.placements,
            component,
        )
    }

    /// What the joints of the recomputes so far took (mitcad#7018, tests
    /// only): how many times a joint's side was looked up, how many joints
    /// in effect the solves read, and how many times the solver ran.
    #[cfg(any(test, feature = "testing"))]
    pub fn joint_work(&self) -> [u64; 3] {
        self.cache.joint_work.counts()
    }

    /// How many times [`Document::joint_dof`] worked out a report instead
    /// of giving a kept one (tests only).
    #[cfg(any(test, feature = "testing"))]
    pub fn dof_analyses(&self) -> u64 {
        self.side_cache::<DofReports>()
            .analyses
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// [`Document::joint_dof`] worked out now, neither taken from the kept
    /// reports nor kept or counted (tests only).
    #[cfg(any(test, feature = "testing"))]
    pub fn joint_dof_afresh(&self, component: ComponentUid) -> DofReport {
        dof_report(
            &self.state.assembly,
            &self.result.joints,
            &self.result.placements,
            component,
        )
    }
}
