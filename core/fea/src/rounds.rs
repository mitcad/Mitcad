// SPDX-License-Identifier: MIT
//! Where each contact round of a load step is paired (mitcad#7034).
//!
//! A round solves the step with the pairing standing still ([`crate::sliding`]):
//! the places the sides press each other at, the directions they press in and
//! the multipliers are those of the bodies where the round was paired. What the
//! round moves changes them, and the next round answers that change. Where the
//! bodies yield easily the answer may be larger than the change and point the
//! other way, as between two thin arms that press each other. Paired each time
//! where the last round ended, such rounds swing to both sides of the balance,
//! further each time, however small the load step is.
//!
//! So once the rounds swing without calming down, the next one is paired only a
//! share of the way from where the last one was paired to where it ended, its
//! multipliers with it. The share is the one that would have ended the last two
//! rounds' swing at once (Aitken's relaxation: Irons and Tuck, Int. J. Numer.
//! Methods Engrg. 1 (1969); Küttler and Wall, Comput. Mech. 43 (2008)). It
//! changes the way to the balance, not the balance: a step still ends only when
//! a fresh pairing of the bodies as they are, with the multipliers as they are,
//! leaves it in balance.

use mitcad_vec3::{self as v3, Vec3};

use crate::sliding::{self, Known};

/// Rounds that swing calm down by themselves when each moves the bodies by at
/// most this share of what the one before it did, the other way.
const CALM: f64 = 0.5;

/// The least share of the way a round is paired at.
const LEAST: f64 = 0.1;

/// Where a round is paired: the nodes' displacements and the multipliers.
#[derive(Clone, Debug, Default)]
pub(crate) struct Place {
    pub(crate) u: Vec<Vec3>,
    pub(crate) known: Known,
}

/// The rounds of one load step.
pub(crate) struct Rounds {
    /// The share of the way the next round is paired at; 1: where the last
    /// one ended.
    share: f64,
    /// Where the last round was paired.
    paired: Option<Place>,
    /// What the last round moved the nodes by from there; none after the
    /// step's first round, which moves with the load.
    moved: Option<Vec<Vec3>>,
}

impl Rounds {
    pub(crate) fn new() -> Self {
        Self {
            share: 1.0,
            paired: None,
            moved: None,
        }
    }

    pub(crate) fn share(&self) -> f64 {
        self.share
    }

    /// Where the next round is paired when the last one ended at `end`, if not
    /// there.
    pub(crate) fn part_way(&self, end: &Place) -> Option<Place> {
        let from = self.paired.as_ref().filter(|_| self.share < 1.0)?;
        Some(Place {
            u: from
                .u
                .iter()
                .zip(&end.u)
                .map(|(a, b)| v3::add_scaled(*a, v3::sub(*b, *a), self.share))
                .collect(),
            known: sliding::part_way(&from.known, &end.known, self.share),
        })
    }

    /// A round paired at `paired` ended at the displacements `end`.
    pub(crate) fn ended(&mut self, paired: Place, end: &[Vec3]) {
        if self.paired.is_some() {
            let moved: Vec<Vec3> = end
                .iter()
                .zip(&paired.u)
                .map(|(there, here)| v3::sub(*there, *here))
                .collect();
            if let Some(before) = &self.moved {
                self.share = share_after(self.share, before, &moved);
            }
            self.moved = Some(moved);
        }
        self.paired = Some(paired);
    }
}

/// The share for the next round after one, itself paired at `share` of its way,
/// that moved the nodes by `now` from where it was paired; the one before it
/// moved them by `before`.
fn share_after(share: f64, before: &[Vec3], now: &[Vec3]) -> f64 {
    let along =
        |a: &[Vec3], b: &[Vec3]| -> f64 { a.iter().zip(b).map(|(a, b)| v3::dot(*a, *b)).sum() };
    let (first, second, both) = (along(before, before), along(now, now), along(before, now));
    let swings = both < 0.0 && second > CALM * CALM * first;
    if share >= 1.0 && !swings {
        return 1.0;
    }
    let change = first - 2.0 * both + second;
    if change <= 0.0 {
        return share;
    }
    (share * (first - both) / change).clamp(LEAST, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    use crate::contact_analysis::PointState;

    /// The rounds until one leaves its place unchanged, each moving a node from
    /// where it was paired to `answer` of that place, and the least share taken.
    fn rounds_to_settle(answer: impl Fn(Vec3) -> Vec3) -> (Option<usize>, f64) {
        let mut rounds = Rounds::new();
        let mut least = 1.0f64;
        let mut here = Place {
            u: vec![[1.0, 0.5, 0.0]],
            known: Known::new(),
        };
        for round in 0..40 {
            if round > 0 && v3::distance(answer(here.u[0]), here.u[0]) < 1e-4 {
                return (Some(round), least);
            }
            let paired = rounds.part_way(&here).unwrap_or(here);
            let end = vec![answer(paired.u[0])];
            rounds.ended(paired, &end);
            least = least.min(rounds.share());
            here = Place {
                u: end,
                known: Known::new(),
            };
        }
        (None, least)
    }

    /// The bend's rounds started 1.13 times as far out of balance as the ones
    /// before, by turns more and less; two swings that calm down too slowly.
    #[test]
    fn rounds_that_swing_apart_settle() {
        let settled = |answer: &dyn Fn(Vec3) -> Vec3| {
            let (rounds, least) = rounds_to_settle(answer);
            assert!(least < 0.6, "{least}");
            assert!(rounds.is_some_and(|rounds| rounds <= 12), "{rounds:?}");
        };
        settled(&|[x, y, z]| [-1.13 * x, 0.3 * y, z]);
        settled(&|[x, y, z]| [if x > 0.0 { -0.8 * x } else { -1.6 * x }, 0.3 * y, z]);
        settled(&|[x, y, z]| [-0.95 * x, 0.3 * y, z]);
        settled(&|[x, y, z]| [0.4 * y - 1.13 * x, 0.2 * x - 0.5 * y, z]);
    }

    /// Rounds that calm down are each paired where the last one ended.
    #[test]
    fn rounds_that_calm_down_are_left_alone() {
        for factor in [0.5, 0.0, -0.4] {
            let (rounds, least) = rounds_to_settle(|[x, y, z]| [factor * x, 0.3 * y, z]);
            assert!(rounds.is_some(), "{factor}");
            assert_eq!(least, 1.0, "{factor}");
        }
    }

    /// The multipliers go the same share of the way, one that came or went too.
    #[test]
    fn the_multipliers_go_with_the_place() {
        let pressed = |pressures: &[(usize, f64)]| -> Known {
            pressures
                .iter()
                .map(|(corner, pressure)| {
                    let state = PointState {
                        lambda_n: *pressure,
                        lambda_t: [*pressure, 0.0, 0.0],
                        ..PointState::default()
                    };
                    ((0, *corner, 0), state)
                })
                .collect()
        };
        let rounds = Rounds {
            share: 0.25,
            paired: Some(Place {
                u: vec![[0.0; 3]],
                known: pressed(&[(1, 4.0), (2, 8.0)]),
            }),
            moved: None,
        };
        let end = Place {
            u: vec![[4.0, 0.0, 0.0]],
            known: pressed(&[(2, 4.0), (3, 4.0)]),
        };
        let there = rounds.part_way(&end).expect("a share of the way");
        assert_eq!(there.u, [[1.0, 0.0, 0.0]]);
        assert_eq!(there.known, pressed(&[(1, 3.0), (2, 7.0), (3, 1.0)]));
        // Without a swing: where the last round ended.
        assert!(
            Rounds {
                share: 1.0,
                ..rounds
            }
            .part_way(&end)
            .is_none()
        );
    }
}
