// SPDX-License-Identifier: MIT
//! The answers of the joint solver, kept from recompute to recompute
//! (mitcad#7018). Joints are applied by every recompute, as they read the
//! placements and bodies of the whole assembly; what takes the time in it
//! is the solver, and it is asked the same again wherever nothing around a
//! joint changed. An answer is found by the fingerprint of everything the
//! solve reads ([`Asked::key`]), bit for bit, so a kept answer is the one
//! the solver would give. All else a joint leaves behind (its state, its
//! warnings, the placements) is made from the answer as from a new one.
//!
//! Only an answer is kept: a solve that fails is asked again, as its
//! message names what the design has now.

use std::collections::{BTreeMap, HashMap};
#[cfg(any(test, feature = "testing"))]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use super::{ActiveJoint, FlexedChange, JointsState, Unit, step_placement, unit_fixed, unit_of};
use crate::assembly::Assembly;
use crate::features::PlacementChange;
use crate::fingerprint::Fingerprint;
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::motion_links::ActiveLink;
use crate::recompute::placement_bits;
use crate::transform::Transform;

/// How many placements the answers that the last recomputes did not use
/// may hold: enough for undo and redo over many steps, a few megabytes.
const KEPT_PLACEMENTS: usize = 40_000;

/// Where a solve puts the occurrences, and those inside flexible ones.
pub(super) type Answer = (Vec<PlacementChange>, Vec<FlexedChange>);

/// The kept answers, shared by a document's recomputes and its forks
/// (`recompute::Cache::joint_work`), and what the solves did.
#[derive(Default)]
pub(crate) struct JointWork {
    answers: Mutex<Answers>,
    #[cfg(any(test, feature = "testing"))]
    lookups: AtomicU64,
    #[cfg(any(test, feature = "testing"))]
    visits: AtomicU64,
    #[cfg(any(test, feature = "testing"))]
    solves: AtomicU64,
}

#[derive(Default)]
struct Answers {
    by_key: HashMap<u128, Kept>,
    /// The recompute going on, counted ([`JointWork::next_round`]), and
    /// every use of an answer.
    round: u64,
    turn: u64,
    /// Recomputes inside the one going on count with it.
    held: bool,
}

struct Kept {
    answer: Arc<Answer>,
    round: u64,
    turn: u64,
}

impl Kept {
    fn placements(&self) -> usize {
        1 + self.answer.0.len() + self.answer.1.len()
    }
}

impl JointWork {
    fn lock(&self) -> MutexGuard<'_, Answers> {
        self.answers.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub(super) fn known(&self, key: u128) -> Option<Arc<Answer>> {
        let mut kept = self.lock();
        kept.turn += 1;
        let (round, turn) = (kept.round, kept.turn);
        let found = kept.by_key.get_mut(&key)?;
        (found.round, found.turn) = (round, turn);
        Some(Arc::clone(&found.answer))
    }

    pub(super) fn keep(&self, key: u128, answer: Answer) {
        let mut kept = self.lock();
        kept.turn += 1;
        let (round, turn) = (kept.round, kept.turn);
        kept.by_key.insert(
            key,
            Kept {
                answer: Arc::new(answer),
                round,
                turn,
            },
        );
    }

    /// A recompute begins: of the answers neither of the last two used,
    /// those used longest ago go beyond [`KEPT_PLACEMENTS`]. What a
    /// recompute uses is never dropped for size, however much it is.
    pub(crate) fn next_round(&self) {
        let mut kept = self.lock();
        if kept.held {
            return;
        }
        kept.round += 1;
        let recent = kept.round.saturating_sub(2);
        let mut older: Vec<(u64, u128, usize)> = kept
            .by_key
            .iter()
            .filter(|(_, k)| k.round < recent)
            .map(|(key, k)| (k.turn, *key, k.placements()))
            .collect();
        let mut over = older
            .iter()
            .map(|(_, _, n)| n)
            .sum::<usize>()
            .saturating_sub(KEPT_PLACEMENTS);
        if over == 0 {
            return;
        }
        older.sort_unstable();
        for (_, key, placements) in older {
            if over == 0 {
                break;
            }
            kept.by_key.remove(&key);
            over = over.saturating_sub(placements);
        }
    }

    /// Whether the recomputes that begin from here on are part of the one
    /// going on: the saved Positions' (`recompute/positions.rs`).
    pub(crate) fn hold_round(&self, held: bool) {
        self.lock().held = held;
    }

    /// Without the answers (Recompute All asks everything again); the
    /// tests' counters go on.
    pub(crate) fn emptied(&self) -> Self {
        Self {
            #[cfg(any(test, feature = "testing"))]
            lookups: AtomicU64::new(self.lookups.load(Ordering::Relaxed)),
            #[cfg(any(test, feature = "testing"))]
            visits: AtomicU64::new(self.visits.load(Ordering::Relaxed)),
            #[cfg(any(test, feature = "testing"))]
            solves: AtomicU64::new(self.solves.load(Ordering::Relaxed)),
            ..Self::default()
        }
    }

    // The tests' counters: nothing outside the tests.

    /// A unit was looked up ([`unit_of`]).
    pub(super) fn looked_up(&self) {
        #[cfg(any(test, feature = "testing"))]
        self.lookups.fetch_add(1, Ordering::Relaxed);
    }

    /// `n` joints in effect were read.
    #[cfg_attr(not(any(test, feature = "testing")), allow(unused_variables))]
    pub(super) fn visited(&self, n: usize) {
        #[cfg(any(test, feature = "testing"))]
        self.visits.fetch_add(n as u64, Ordering::Relaxed);
    }

    /// The solver ran for a joint, a constraint set, a group or a link.
    pub(super) fn solved(&self) {
        #[cfg(any(test, feature = "testing"))]
        self.solves.fetch_add(1, Ordering::Relaxed);
    }

    /// The unit lookups, the joints read and the solver's runs so far.
    #[cfg(any(test, feature = "testing"))]
    pub(crate) fn counts(&self) -> [u64; 3] {
        [&self.lookups, &self.visits, &self.solves].map(|n| n.load(Ordering::Relaxed))
    }
}

/// All a solve reads ([`super::solve_in`]): what it is asked for, and
/// where the occurrences its joints are on stand.
pub(super) struct Asked<'a> {
    pub assembly: &'a Assembly,
    pub joints: &'a JointsState,
    pub placements: &'a BTreeMap<OccurrenceUid, Transform>,
    /// The component the solve is in, and the feature's.
    pub component: ComponentUid,
    pub feature_in: ComponentUid,
    /// The joints and rows it takes, the new ones from `first_new` on, and
    /// the links, the last `new_links` of them new.
    pub cluster: &'a [&'a ActiveJoint],
    pub first_new: usize,
    pub links: &'a [&'a ActiveLink],
    pub new_links: usize,
    /// Whether the units on the new rows' own sides are tried alone, and
    /// which these are.
    pub own_first: bool,
    pub own: &'a [Unit],
    pub hold: &'a [OccurrenceUid],
    /// Whether a unit is held as if grounded.
    pub held: &'a dyn Fn(&Unit) -> bool,
}

fn path(f: &mut Fingerprint, path: &[OccurrenceUid]) {
    f.u64(path.len() as u64);
    for o in path {
        f.u32(o.0);
    }
}

fn placed(f: &mut Fingerprint, at: &Transform) {
    for bits in placement_bits(at) {
        f.u64(bits);
    }
}

impl Asked<'_> {
    /// Its fingerprint. A new field of a joint or a link is a compile error
    /// here until it is written too.
    pub fn key(&self) -> u128 {
        self.joints.index.work.visited(self.cluster.len());
        let mut f = Fingerprint::new("joint-solve");
        f.u32(self.component.0).u32(self.feature_in.0);
        path(&mut f, self.hold);
        f.u64(self.cluster.len() as u64)
            .u64(self.first_new as u64)
            .bool(self.own_first);
        // Each unit once, by its number.
        let mut units: BTreeMap<Unit, u64> = BTreeMap::new();
        for joint in self.cluster {
            self.joint(&mut f, joint);
            for side in [&joint.a, &joint.b] {
                self.steps(&mut f, side);
                let Some(unit) = unit_of(self.assembly, self.joints, self.component, side) else {
                    f.u8(0);
                    continue;
                };
                let next = units.len() as u64;
                match units.get(&unit) {
                    Some(k) => {
                        f.u8(1).u64(*k);
                    }
                    None => {
                        f.u8(2);
                        self.unit(&mut f, &unit);
                        units.insert(unit, next);
                    }
                }
            }
        }
        f.u64(self.links.len() as u64).u64(self.new_links as u64);
        for link in self.links {
            self.link(&mut f, link);
        }
        f.finish()
    }

    /// Where each occurrence on the way along `side` is.
    fn steps(&self, f: &mut Fingerprint, side: &[OccurrenceUid]) {
        for (k, o) in side.iter().enumerate() {
            placed(
                f,
                &step_placement(self.placements, &self.joints.flexed, &side[..k], *o),
            );
        }
    }

    /// A unit: its occurrences, where they are, whether it moves, and what
    /// lets a solve leave it out or place it.
    fn unit(&self, f: &mut Fingerprint, unit: &Unit) {
        path(f, &unit.under);
        self.steps(f, &unit.under);
        f.bool(unit_fixed(self.assembly, unit, self.hold))
            .bool((self.held)(unit))
            .bool(self.own.contains(unit))
            .u64(unit.members.len() as u64);
        for member in &unit.members {
            f.u32(member.0);
            f.option(self.assembly.occurrence(*member), |f, o| {
                f.bool(o.grounded)
                    .bool(o.pattern.is_some())
                    .bool(o.flexible.is_some())
                    .u32(o.parent.0);
            });
            f.bool(self.placements.contains_key(member));
            placed(
                f,
                &step_placement(self.placements, &self.joints.flexed, &unit.under, *member),
            );
        }
    }

    fn joint(&self, f: &mut Fingerprint, joint: &ActiveJoint) {
        let ActiveJoint {
            uid,
            component: _,
            kind,
            slide,
            a,
            b,
            local_a,
            local_b,
            alignment,
            motions,
            row,
            parts,
            under,
            parallel,
            agreed,
        } = joint;
        // (An enumeration's `Debug` text names its variant and writes its
        // numbers so that they read back the same.)
        f.u64(uid.0).str(&format!("{kind:?} {slide:?} {parts:?}"));
        for p in [a, b, under] {
            path(f, p);
        }
        for at in [local_a, local_b, alignment] {
            placed(f, at);
        }
        f.u64(motions.len() as u64);
        for m in motions {
            f.str(&format!("{:?}", m.motion));
            for value in [m.min, m.max, m.target, m.start, m.release] {
                f.option(value, |f, v| {
                    f.f64(v);
                });
            }
        }
        f.option(*row, |f, row| {
            f.u64(row as u64);
        });
        f.option(*parallel, |f, directions| {
            for v in directions.into_iter().flatten() {
                f.f64(v);
            }
        });
        f.f64(*agreed);
    }

    fn link(&self, f: &mut Fingerprint, link: &ActiveLink) {
        let ActiveLink {
            uid,
            component: _,
            a,
            b,
            relation,
            under,
            a_in,
            b_in,
        } = link;
        f.u64(uid.0).str(&format!("{relation:?}"));
        for (joint, motion) in [a, b] {
            f.u64(joint.0).str(&format!("{motion:?}"));
        }
        for p in [under, a_in, b_in] {
            path(f, p);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(n: usize) -> Answer {
        let changes = (0..n)
            .map(|i| PlacementChange::Set(OccurrenceUid(i as u32), Transform::IDENTITY))
            .collect();
        (changes, Vec::new())
    }

    /// What a recompute uses stays however much it is, and of the rest the
    /// answers used last.
    #[test]
    fn answers_in_use_stay_and_old_ones_go_by_size() {
        let work = JointWork::default();
        let size = KEPT_PLACEMENTS / 2;
        work.next_round();
        for key in 0..4 {
            work.keep(key, answer(size));
        }
        for _ in 0..5 {
            work.next_round();
            assert!((0..4).all(|key| work.known(key).is_some()));
        }
        for _ in 0..3 {
            work.next_round();
            assert!(work.known(3).is_some());
        }
        let left: Vec<u128> = (0..4).filter(|key| work.known(*key).is_some()).collect();
        assert_eq!(left, [2, 3]);
        assert!(work.emptied().known(3).is_none());
    }
}
