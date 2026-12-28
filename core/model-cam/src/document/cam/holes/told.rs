// SPDX-License-Identifier: MIT
//! What the kernel told of the bores whose threads took their walls
//! (mitcad#7234), kept for the readers of `holes.rs`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::BoreNow;

/// The bores of a body along one direction as they are now, by what they
/// were worked out from: the body's version, the direction and the bores as
/// they were measured before their threads (mitcad#7234). Each reader of a
/// wall's name (an operation's points, its fingerprint) comes here again,
/// and beside the spline faces of a modelled thread the kernel takes long
/// over each point. The body's version stays as long as its shape does, so
/// the same question has the same answer at any revision. A side cache of
/// the document: never saved or undone.
#[derive(Default)]
pub(super) struct CamBoresTold(Mutex<HashMap<String, Arc<Vec<BoreNow>>>>);

/// The most answers kept; then they are asked anew.
const KEPT: usize = 64;

impl CamBoresTold {
    /// The answer kept, or the one `tell` gives now; none, and nothing kept,
    /// when that cannot tell.
    pub(super) fn told(
        &self,
        asked: Option<String>,
        tell: impl FnOnce() -> Option<Vec<BoreNow>>,
    ) -> Option<Arc<Vec<BoreNow>>> {
        if let Some(asked) = &asked
            && let Ok(kept) = self.0.lock()
            && let Some(answer) = kept.get(asked)
        {
            return Some(Arc::clone(answer));
        }
        let answer = Arc::new(tell()?);
        if let Some(asked) = asked
            && let Ok(mut kept) = self.0.lock()
        {
            if kept.len() >= KEPT {
                kept.clear();
            }
            kept.insert(asked, Arc::clone(&answer));
        }
        Some(answer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::{Axis, Cylinder};

    /// An answer is kept for what was asked, one without a bore too; none
    /// when the kernel could not tell (mitcad#7234).
    #[test]
    fn what_was_told_of_bores_is_kept() {
        let bore = BoreNow {
            names: Vec::new(),
            cylinder: Cylinder {
                axis: Axis {
                    origin: [20.0, 20.0, 2.0],
                    direction: [0.0, 0.0, 1.0],
                },
                radius: 2.5,
                length: 8.0,
                internal: true,
            },
            whole: true,
        };
        let kept = CamBoresTold::default();
        let ask = |asked: &str| Some(asked.to_owned());
        assert!(kept.told(ask("1"), || None).is_none());
        let first = kept.told(ask("1"), || Some(vec![bore.clone()])).unwrap();
        assert_eq!(*first, [bore]);
        let again = kept.told(ask("1"), || panic!("asked again"));
        assert_eq!(again, Some(first));
        for other in [ask("2"), None] {
            assert!(kept.told(other, || Some(Vec::new())).unwrap().is_empty());
        }
        let none = kept.told(ask("2"), || panic!("asked again"));
        assert!(none.unwrap().is_empty());
    }
}
