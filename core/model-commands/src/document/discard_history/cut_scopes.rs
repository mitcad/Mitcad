// SPDX-License-Identifier: MIT
//! Discard History and the cuts that stay (mitcad#7767): what the scope of
//! a cut across components (`cut_scope`: an Extrude's, a Revolve's, a
//! Hole's or a Combine's) names afterwards.
//!
//! None of these cuts changed a body that becomes a new one: that is
//! refused before (`outside.rs`). So none may change the new body either.
//!
//! - A component that Flatten takes in is no target any more: what the scope
//!   said of it, it says of the new bodies made of it, one by one, as they
//!   belong to the flattened component. An explicit scope that included it
//!   includes that component now, without its other bodies.
//! - An automatic scope finds its targets by itself, and leaves out what is
//!   linked, placed more than once or moves through joints. A new body made
//!   of one it left alone is an exclusion of it.
//! - A component inside that stays placed (outside the flattened one too, or
//!   a linked one) may lose what the automatic scope passed it over for: its
//!   other placements, or the joints it moved through. It is an exclusion
//!   then, where it was passed over. So it is where the cut did not reach it
//!   and it was moved after the cut: it is at its later place from the start
//!   (mitcad#7795). One that the cut changed and that was moved after it is
//!   refused before (`Outside::cut_elsewhere`).
//! - The new base feature stands where the first removed feature was. A cut
//!   after it finds the bodies as they were at the timeline marker, and
//!   where they were there: one made, changed or moved after the cut is left
//!   out, as the cut did not have it so.
//!
//! Refused where a scope cannot say it: of the bodies that become one it
//! named some and not others, or nothing it named is left.
//!
//! Refused too where an explicit cut machines one placement of a component
//! (`crate::assembly_cut`) that Flatten leaves placed only once
//! (mitcad#7774): the cut would change the component itself then, where the
//! part is at that point of the timeline, and the pieces that a joint or a
//! sketch names would be gone. One that the cut names there but does not
//! reach is no target any more.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::outside::{NEW, Outside, bodies_at};
use super::places::End;
use super::{NewBody, Source};
use crate::assembly::{Assembly, inverse};
use crate::document::Document;
use crate::features::extrude_scope::{
    BodyTarget, ComponentTarget, CutBody, CutScope, MachinedFrame, TargetScope,
};
use crate::features::{FeatureEntry, OccurrencePath};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// The cuts that stay, and the bodies that become new ones.
pub(super) struct CutScopes<'a, K: Kernel> {
    pub doc: &'a Document<K>,
    pub component: ComponentUid,
    pub flatten: bool,
    /// The components placed in the component, at any depth.
    pub inside: &'a BTreeSet<ComponentUid>,
    pub removed: &'a BTreeSet<FeatureUid>,
    /// Where features that stay found the parts that stay.
    pub outside: &'a Outside<'a, K>,
    /// Where on the timeline the new base feature goes: the features from
    /// there on come after it.
    pub base_at: usize,
    pub bodies: &'a [NewBody<K::Shape>],
}

/// Why the cuts that stay do not allow it.
pub(super) enum Refusal {
    /// A scope cannot name afterwards what it named.
    Names,
    /// A cut machines a placement that would be its component's only one.
    PlacedOnce,
}

/// The scope of a cut that stays, as it is afterwards but for
/// [`Planned::settled`]: a new body is [`NEW`] with its number, and a
/// component that stays is still at its old path.
pub(super) struct Planned {
    pub cut: FeatureUid,
    scope: CutScope,
    /// The places that stay of the components inside that an automatic scope
    /// passed over.
    passed: Vec<ComponentTarget>,
}

/// A feature with a cut scope.
struct Cut<'a> {
    uid: FeatureUid,
    /// Its place on the timeline.
    at: usize,
    scope: &'a CutScope,
    /// It cuts by its scope, and could.
    cuts: bool,
}

impl<K: Kernel> CutScopes<'_, K> {
    /// The scopes afterwards.
    pub fn planned(&self) -> Result<Vec<Planned>, Refusal> {
        let mut planned = Vec::new();
        for (at, entry) in self.doc.state.features.iter().enumerate() {
            if self.removed.contains(&entry.uid) {
                continue;
            }
            let Some(scope) = entry.def.stored_cut_scope() else {
                continue;
            };
            let cut = Cut {
                uid: entry.uid,
                at,
                scope,
                cuts: entry.def.active_cut_scope().is_some()
                    && self.doc.status(entry.uid).is_some_and(|s| s.is_ok()),
            };
            let mut scope = self.follow(&cut).map_err(|()| Refusal::Names)?;
            self.leave_placed_once(&cut, &mut scope)?;
            planned.push(Planned {
                cut: entry.uid,
                scope,
                passed: self.passed_over(&cut),
            });
        }
        Ok(planned)
    }

    /// Takes out of an explicit scope the placements it machines that are
    /// their component's only one afterwards, where the cut comes: it would
    /// change the component there. Err: it did machine one, or nothing it
    /// names is left.
    fn leave_placed_once(&self, cut: &Cut<'_>, scope: &mut CutScope) -> Result<(), Refusal> {
        let TargetScope::Explicit {
            included,
            excluded_bodies,
            bodies,
        } = &mut scope.targets
        else {
            return Ok(());
        };
        if !self.flatten || !cut.cuts {
            return Ok(());
        }
        let assembly = self.doc.assembly();
        let once = |target: &ComponentTarget| {
            if target.component == cut.scope.context.component
                || cut.scope.machines_placed_once(assembly, target)
            {
                return false;
            }
            let mut there = assembly.paths_to(target.component);
            there.retain(|path| self.placed_at(cut, path));
            let staying = there.iter().filter(|path| !self.goes(path)).count();
            there.len() > 1 && staying <= 1
        };
        let lost: Vec<ComponentTarget> = included.iter().filter(|t| once(t)).cloned().collect();
        if lost.is_empty() {
            return Ok(());
        }
        let result = self.doc.feature_result(cut.uid);
        let output = result.and_then(|result| result.output.as_ref());
        let machined = |target: &ComponentTarget| {
            output.is_some_and(|output| {
                let mut changes = output.machined.iter();
                changes.any(|change| change.occurrence == target.occurrence)
            })
        };
        if lost.iter().any(machined) {
            return Err(Refusal::PlacedOnce);
        }
        let by_name = !bodies.is_empty();
        let keeps = |component: ComponentUid, occurrence: &OccurrencePath| {
            !lost
                .iter()
                .any(|t| t.component == component && t.occurrence == *occurrence)
        };
        included.retain(|t| keeps(t.component, &t.occurrence));
        excluded_bodies.retain(|b| keeps(b.component, &b.occurrence));
        bodies.retain(|b| keeps(b.component, &b.occurrence));
        scope.frames.retain(|f| keeps(f.component, &f.occurrence));
        // (Without a body by name it would cut every one.)
        if included.is_empty() || (by_name && bodies.is_empty()) {
            return Err(Refusal::PlacedOnce);
        }
        Ok(())
    }

    /// Whether the occurrences of `path` are placed where the cut comes: a
    /// pattern's are from the pattern on.
    fn placed_at(&self, cut: &Cut<'_>, path: &[OccurrenceUid]) -> bool {
        let assembly = self.doc.assembly();
        path.iter().all(|o| {
            let placed = assembly.occurrence(*o);
            let pattern = placed.and_then(|placed| placed.pattern.as_ref());
            self.doc.result.placements.contains_key(o)
                && pattern.is_none_or(|pattern| {
                    let made = self.doc.state.position(pattern.feature);
                    made.is_some_and(|made| made < cut.at)
                })
        })
    }

    /// The places that stay and that an automatic scope is to leave alone:
    /// those of the components inside that it passed over, as what it did so
    /// for may go with the others, and those that it did not cut and that were
    /// moved against it since. (Where the cut itself is in a part that was
    /// moved, that is every other place in the design.)
    fn passed_over(&self, cut: &Cut<'_>) -> Vec<ComponentTarget> {
        if !self.flatten || !matches!(cut.scope.targets, TargetScope::Automatic { .. }) {
            return Vec::new();
        }
        let assembly = self.doc.assembly();
        let mut places = Vec::new();
        let context = &cut.scope.context;
        let carried = self.outside.moved_since(cut.uid, &context.occurrence.0);
        let components: Vec<ComponentUid> = if carried.is_some_and(|by| by.is_identity()) {
            let inside = self.inside.iter().copied();
            inside.filter(|c| *c != self.component).collect()
        } else {
            std::iter::once(ComponentUid::ROOT)
                .chain(assembly.components.iter().map(|c| c.uid))
                .filter(|c| self.inside.contains(c) || !self.doc.component_bodies(*c).is_empty())
                .collect()
        };
        // (Its own component it cuts in that one's coordinates.)
        for component in components.into_iter().filter(|c| *c != context.component) {
            for path in assembly.paths_to(component) {
                if !self.goes(&path) {
                    places.push(ComponentTarget {
                        component,
                        occurrence: OccurrencePath(path),
                    });
                }
            }
        }
        let features = &self.doc.state.features;
        let passed = cut.scope.passes_over(features, assembly, &places);
        places
            .into_iter()
            .zip(passed)
            // (Placed again or joined only after the cut, it may be cut.)
            .filter(|(place, passed)| {
                (*passed || !self.outside.cut_lies_the_same(cut.uid, cut.scope, place))
                    && !self.cut_there(cut, place)
            })
            .map(|(place, _)| place)
            .collect()
    }

    /// Whether the cut changed a body of the component at `place`.
    fn cut_there(&self, cut: &Cut<'_>, place: &ComponentTarget) -> bool {
        self.reached(cut, place).any(|body| body.checked)
    }

    /// The bodies that the cut reached at `place`, as it reported them.
    fn reached<'s>(
        &'s self,
        cut: &Cut<'_>,
        place: &'s ComponentTarget,
    ) -> impl Iterator<Item = &'s CutBody> {
        let result = self.doc.feature_result(cut.uid);
        result
            .and_then(|result| result.output.as_ref())
            .and_then(|output| output.cut_targets.as_ref())
            .into_iter()
            .flat_map(|report| &report.rows)
            .filter(move |row| {
                row.component == place.component && row.occurrence == place.occurrence
            })
            .flat_map(|row| &row.bodies)
    }

    fn follow(&self, cut: &Cut<'_>) -> Result<CutScope, ()> {
        let assembly = self.doc.assembly();
        let mut new = cut.scope.clone();
        let CutScope {
            context,
            targets,
            frames,
            follows,
            ..
        } = &mut new;
        let stays = |t: &ComponentTarget| !self.goes(&t.occurrence.0);
        let body_stays =
            |b: &BodyTarget| !self.goes(&b.occurrence.0) && !self.replaced(b.component, b.body);
        frames.retain(|f| !self.goes(&f.occurrence.0));
        // The component's own cut cuts it in its own coordinates, whatever
        // places it.
        let own = context.component == self.component;
        let places = if own {
            vec![context.occurrence.0.clone()]
        } else {
            assembly.paths_to(self.component)
        };
        match targets {
            TargetScope::Automatic {
                excluded,
                excluded_bodies,
            } => {
                excluded.retain(stays);
                excluded_bodies.retain(body_stays);
                for above in &places {
                    if excluded.contains(&self.target(above, &[])) {
                        continue;
                    }
                    let left = self.left_alone(cut, above);
                    excluded_bodies.extend(left.into_iter().map(|i| self.new_body(above, i)));
                }
            }
            TargetScope::Explicit {
                included,
                excluded_bodies,
                bodies,
            } => {
                let by_name = !bodies.is_empty();
                let some = by_name || !included.is_empty();
                included.retain(stays);
                excluded_bodies.retain(body_stays);
                bodies.retain(body_stays);
                for above in &places {
                    let here = self.target(above, &[]);
                    let whole = included.contains(&here);
                    // Where a cut that machines the component's occurrence
                    // lies on it: as it lay on the part inside.
                    let machines = !*follows && cut.scope.machines(assembly, &here);
                    let mut frame = cut.scope.frame_of(&here);
                    let framed = frame.is_some();
                    let (mut named, mut left) = (Vec::new(), Vec::new());
                    for (i, body) in self.bodies.iter().enumerate() {
                        let takes = self.names(cut, above, body)?
                            && (cut.at < self.base_at
                                || self.lies_the_same(
                                    cut,
                                    above,
                                    body,
                                    machines.then_some(&mut frame),
                                ));
                        let list = if takes { &mut named } else { &mut left };
                        list.push(self.new_body(above, i));
                    }
                    let add = !whole && !named.is_empty();
                    if by_name {
                        bodies.append(&mut named);
                    } else if whole {
                        excluded_bodies.append(&mut left);
                    } else if add {
                        excluded_bodies.append(&mut left);
                        // The component's other bodies are not the cut's.
                        for body in self.others(cut) {
                            let other = BodyTarget {
                                component: self.component,
                                occurrence: here.occurrence.clone(),
                                body,
                            };
                            if !excluded_bodies.contains(&other) {
                                excluded_bodies.push(other);
                            }
                        }
                    }
                    if add {
                        if machines
                            && !framed
                            && let Some(transform) = frame
                        {
                            frames.push(MachinedFrame {
                                component: here.component,
                                occurrence: here.occurrence.clone(),
                                transform,
                            });
                        }
                        included.push(here);
                    }
                }
                let none = if by_name {
                    bodies.is_empty()
                } else {
                    included.is_empty()
                };
                if some && none {
                    if cut.cuts {
                        return Err(());
                    }
                    // (Without a body by name it would cut every one.)
                    included.clear();
                }
            }
        }
        Ok(new)
    }

    /// Whether Flatten takes the place at `path` into the component.
    fn goes(&self, path: &[OccurrenceUid]) -> bool {
        self.outside.end_of(path) == End::Taken
    }

    /// Whether a body of `component` goes with its feature or becomes a new
    /// one.
    fn replaced(&self, component: ComponentUid, body: BodyUid) -> bool {
        component == self.component
            && (self.removed.contains(&body.feature)
                || self
                    .bodies
                    .iter()
                    .filter(|b| b.key.is_empty())
                    .any(|b| b.sources.iter().any(|s| s.body == body)))
    }

    /// The component's other bodies where the cut is on the timeline.
    fn others(&self, cut: &Cut<'_>) -> Vec<BodyUid> {
        let (holders, _) = bodies_at(self.doc, cut.at);
        holders
            .into_iter()
            .filter(|(body, holder)| {
                *holder == self.component && !self.replaced(self.component, *body)
            })
            .map(|(body, _)| body)
            .collect()
    }

    /// The component that `below` places in the flattened one at `above`;
    /// that one itself for none.
    fn target(&self, above: &[OccurrenceUid], below: &[OccurrenceUid]) -> ComponentTarget {
        let component = below
            .last()
            .and_then(|o| self.doc.assembly().occurrence(*o))
            .map_or(self.component, |o| o.component);
        ComponentTarget {
            component,
            occurrence: OccurrencePath([above, below].concat()),
        }
    }

    fn new_body(&self, above: &[OccurrenceUid], number: usize) -> BodyTarget {
        BodyTarget {
            component: self.component,
            occurrence: OccurrencePath(above.to_vec()),
            body: BodyUid::new(NEW, u32::try_from(number).unwrap_or(u32::MAX)),
        }
    }

    /// Whether `targets` has the source where `target` shows it: a piece
    /// that a cut machined goes by the body it stands for too.
    fn listed(&self, targets: &[BodyTarget], target: &ComponentTarget, source: &Source) -> bool {
        let stands_for = self.doc.machined_occurrences().replaced_by(source.body);
        targets.iter().any(|b| {
            b.component == target.component
                && b.occurrence == target.occurrence
                && (b.body == source.body || Some(b.body) == stands_for)
        })
    }

    /// The new bodies, by number, that an automatic scope is to leave out in
    /// the component at `above`.
    fn left_alone(&self, cut: &Cut<'_>, above: &[OccurrenceUid]) -> Vec<usize> {
        let TargetScope::Automatic {
            excluded,
            excluded_bodies,
        } = &cut.scope.targets
        else {
            return Vec::new();
        };
        let targets: Vec<ComponentTarget> = self
            .bodies
            .iter()
            .map(|body| self.target(above, &body.key))
            .collect();
        let after = cut.at >= self.base_at;
        let features = &self.doc.state.features;
        let passed = if after {
            cut.scope
                .passes_over(features, self.doc.assembly(), &targets)
        } else {
            vec![false; targets.len()]
        };
        (0..self.bodies.len())
            .filter(|&i| {
                let (body, target) = (&self.bodies[i], &targets[i]);
                let said = excluded.contains(target)
                    || body
                        .sources
                        .iter()
                        .any(|s| self.listed(excluded_bodies, target, s));
                // (What it leaves alone of the component itself it does
                // afterwards too.)
                let inside = !body.key.is_empty();
                said || (after
                    && ((inside && (passed[i] || self.spared(cut, target, body)))
                        || !self.lies_the_same(cut, above, body, None)))
            })
            .collect()
    }

    /// Whether the cut reached one of the body's sources and left it as it
    /// was.
    fn spared(&self, cut: &Cut<'_>, target: &ComponentTarget, body: &NewBody<K::Shape>) -> bool {
        self.reached(cut, target)
            .any(|there| !there.checked && body.sources.iter().any(|s| s.body == there.body))
    }

    /// Whether an explicit scope takes the body where the component is at
    /// `above`. Err: some of the bodies that become this one, not all.
    fn names(
        &self,
        cut: &Cut<'_>,
        above: &[OccurrenceUid],
        body: &NewBody<K::Shape>,
    ) -> Result<bool, ()> {
        let TargetScope::Explicit {
            included,
            excluded_bodies,
            bodies,
        } = &cut.scope.targets
        else {
            return Ok(false);
        };
        let target = self.target(above, &body.key);
        if !included.contains(&target) {
            return Ok(false);
        }
        let taken = body
            .sources
            .iter()
            .filter(|s| {
                !self.listed(excluded_bodies, &target, s)
                    && (bodies.is_empty() || self.listed(bodies, &target, s))
            })
            .count();
        if taken != 0 && taken != body.sources.len() && cut.cuts {
            return Err(());
        }
        Ok(taken == body.sources.len())
    }

    /// Whether the cut, which comes after the new body, lies on it as it lay
    /// on what the body is made of, which had the same shape there. `frame`
    /// for a cut that machines the component's occurrence: where it lies on
    /// it, set by the first body.
    fn lies_the_same(
        &self,
        cut: &Cut<'_>,
        above: &[OccurrenceUid],
        body: &NewBody<K::Shape>,
        frame: Option<&mut Option<Transform>>,
    ) -> bool {
        let changed = |s: &Source| s.set_at.is_some_and(|at| at > cut.at);
        if body.sources.iter().any(changed) {
            return false;
        }
        if body.key.is_empty() {
            return true;
        }
        let inside = self.target(above, &body.key);
        let kept = cut
            .scope
            .frame_of(&inside)
            .filter(|_| cut.scope.machines(self.doc.assembly(), &inside));
        if kept.is_none() && !self.place_known(cut, &body.key) {
            return false;
        }
        let context = &cut.scope.context;
        let source = self.world(cut, &context.occurrence.0);
        let lay = body.to.after(
            &kept.unwrap_or_else(|| inverse(&self.world(cut, &inside.occurrence.0)).after(&source)),
        );
        let lies = match frame {
            Some(Some(frame)) => *frame,
            Some(none) => {
                *none = Some(lay);
                return true;
            }
            None if context.component == self.component => Transform::IDENTITY,
            None => {
                // (The cut goes along with a part that stays and was moved.)
                let path = &context.occurrence.0;
                let Some(carried) = self.outside.moved_since(cut.uid, path) else {
                    return false;
                };
                let source = if carried.is_identity() {
                    source
                } else {
                    let up = self.world(cut, self.outside.above(path));
                    up.after(&carried).after(&inverse(&up)).after(&source)
                };
                inverse(&self.world(cut, above)).after(&source)
            }
        };
        inverse(&lies).after(&lay).is_identity()
    }

    /// Whether [`Self::world`] has the occurrences where the cut found them:
    /// it read them, or no later feature moved them.
    fn place_known(&self, cut: &Cut<'_>, path: &[OccurrenceUid]) -> bool {
        let read = |o: OccurrenceUid| {
            self.doc
                .feature_result(cut.uid)
                .and_then(|result| result.output.as_ref())
                .is_some_and(|output| output.placement_read(o).is_some())
        };
        let moved = |o: OccurrenceUid| {
            let later = self.doc.result.results.iter().skip(cut.at + 1);
            later
                .filter_map(|result| result.output.as_ref())
                .any(|output| output.moves(o))
        };
        path.iter().all(|o| read(*o) || !moved(*o))
    }

    /// Where the cut found the component at `path` in the design.
    fn world(&self, cut: &Cut<'_>, path: &[OccurrenceUid]) -> Transform {
        let output = self
            .doc
            .feature_result(cut.uid)
            .and_then(|result| result.output.as_ref());
        path.iter().fold(Transform::IDENTITY, |above, o| {
            let read = output.and_then(|output| output.placement_read(*o));
            let placed = read.or_else(|| self.doc.placement(*o));
            above.after(&placed.unwrap_or(Transform::IDENTITY))
        })
    }
}

impl Planned {
    /// The scope with the new bodies as those of the base feature `made`, its
    /// places at the paths `path` gives. `features` and `assembly` are those
    /// afterwards: an automatic scope leaves out by name what it passed over
    /// and would find now.
    pub fn settled(
        &self,
        made: Option<FeatureUid>,
        path: &dyn Fn(&[OccurrenceUid]) -> Vec<OccurrenceUid>,
        features: &[Arc<FeatureEntry>],
        assembly: &Assembly,
    ) -> CutScope {
        let mut scope = self.scope.clone();
        let settle = |occurrence: &mut OccurrencePath| occurrence.0 = path(&occurrence.0);
        settle(&mut scope.context.occurrence);
        for frame in &mut scope.frames {
            settle(&mut frame.occurrence);
        }
        let (components, bodies, picked) = match &mut scope.targets {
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
        for target in components {
            settle(&mut target.occurrence);
        }
        for target in bodies.iter_mut().chain(picked.into_iter().flatten()) {
            settle(&mut target.occurrence);
            if target.body.feature == NEW
                && let Some(made) = made
            {
                target.body.feature = made;
            }
        }
        if self.passed.is_empty() {
            return scope;
        }
        let mut places = self.passed.clone();
        for place in &mut places {
            settle(&mut place.occurrence);
        }
        let passed = scope.passes_over(features, assembly, &places);
        if let TargetScope::Automatic { excluded, .. } = &mut scope.targets {
            for (place, passed) in places.into_iter().zip(passed) {
                if !passed && !excluded.contains(&place) {
                    excluded.push(place);
                }
            }
        }
        scope
    }
}
