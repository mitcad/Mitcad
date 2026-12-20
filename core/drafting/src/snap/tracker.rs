// SPDX-License-Identifier: MIT
//! Acquiring points for object snap tracking (mitcad#4738): the pointer
//! resting on an object snap point for [`DWELL`] seconds acquires it (its
//! tracking paths then show from it); resting on an acquired point again
//! releases it. At most [`MAX_ACQUIRED`] are kept, the oldest dropped
//! first. The time comes from the caller, so that the view and the tests
//! acquire alike.

use mitcad_geom2d::geometry::{P2, dist, norm};

use super::{Acquired, SnapKind, Snapped};

/// How long the pointer rests on a snap point to acquire or release it,
/// seconds.
pub const DWELL: f64 = 0.4;
/// The most points acquired at once.
pub const MAX_ACQUIRED: usize = 7;

/// The acquired tracking points of one space's pointer.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tracker {
    acquired: Vec<Acquired>,
    /// The snap point the pointer rests on and since when.
    resting: Option<(P2, f64)>,
    /// The rest there has acquired or released already.
    acted: bool,
}

fn same(a: P2, b: P2) -> bool {
    dist(a, b) <= 1e-9 * (1.0 + norm(a))
}

impl Tracker {
    /// The points acquired, oldest first.
    pub fn acquired(&self) -> &[Acquired] {
        &self.acquired
    }

    /// Drops every acquired point (a point given, the command ended).
    pub fn clear(&mut self) {
        self.acquired.clear();
        self.resting = None;
        self.acted = false;
    }

    /// Takes where the pointer snaps at `time` (seconds, any clock that
    /// does not go back): after resting [`DWELL`] on the same object snap
    /// point it acquires it, or releases it when it was acquired. Nearest
    /// points are not acquired. Returns whether the acquired points
    /// changed.
    pub fn rest(&mut self, snapped: &Snapped, time: f64) -> bool {
        let kind = match snapped.snap {
            Some(SnapKind::Nearest) | None => {
                self.resting = None;
                return false;
            }
            Some(kind) => kind,
        };
        let p = snapped.point;
        match self.resting {
            Some((q, since)) if same(p, q) && time >= since => {
                if self.acted || time - since < DWELL {
                    return false;
                }
                self.acted = true;
                if let Some(i) = self.acquired.iter().position(|a| same(a.at, p)) {
                    self.acquired.remove(i);
                } else {
                    self.acquired.push(Acquired {
                        at: p,
                        snap: Some(kind),
                        on: snapped.on,
                    });
                    if self.acquired.len() > MAX_ACQUIRED {
                        self.acquired.remove(0);
                    }
                }
                true
            }
            _ => {
                self.resting = Some((p, time));
                self.acted = false;
                false
            }
        }
    }
}
