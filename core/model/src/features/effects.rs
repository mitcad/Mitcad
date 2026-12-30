// SPDX-License-Identifier: MIT
//! What a feature does to the design around it, by its definition alone
//! (mitcad#6462): the bodies it changes ([`ChangedBodies`]) and how it
//! takes part in a recompute on several threads ([`RecomputeRole`]). Every
//! feature type answers for itself in its [`FeatureInfo`](super::FeatureInfo):
//! which bodies it changes and whether the result store takes its results
//! have no default, so a new type does not compile without the answers.
//!
//! Read by the sheets a failed feature blocks (`sheet::footprint`), the
//! bodies handed to the display before the recompute ends
//! (`recompute/final_bodies.rs`), a body's own timeline
//! (`document/body_clone.rs`), the store (`store.rs`) and the recompute's
//! workers (`recompute/ahead.rs`).

use super::{Operation, PatternObjects};
use crate::ids::BodyUid;

/// How far a feature's changes reach.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Reach {
    /// The bodies it names and no other.
    #[default]
    Named,
    /// Any body of its component: an operation without participants.
    Component,
    /// The bodies its cut scope finds in any component
    /// ([`FeatureDef::active_cut_scope`](super::FeatureDef::active_cut_scope)).
    Scope,
    /// Any body of the design, by rules of its own.
    Design,
}

/// Which bodies before it a feature changes. Those it makes are new and
/// not counted.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChangedBodies {
    pub reach: Reach,
    /// The bodies it changes or removes.
    pub bodies: Vec<BodyUid>,
    /// Bodies it copies: they stay, and their copies are new.
    pub copied: Vec<BodyUid>,
    /// Bodies it works on otherwise without changing them: made into a new
    /// body of another kind, marked, or used up in another body.
    pub used: Vec<BodyUid>,
    /// Bodies its evaluation leaves out of those its reach finds (the bodies
    /// a Thicken thickens, the tools of a Combine's cut across components):
    /// it does not change them as its targets (mitcad#6843).
    pub left_out: Vec<BodyUid>,
    /// What a pattern or mirror repeats, which may change bodies again.
    pub repeats: Option<Repeats>,
    /// The bodies it makes beside those it changes are of their own (a
    /// weld's bead, a flat pack's plates), not pieces or copies of them, so
    /// that a sheet it changes gives them no state.
    pub makes_own_bodies: bool,
}

/// What a pattern or mirror repeats, and whether its copies join bodies.
#[derive(Debug, Clone, PartialEq)]
pub struct Repeats {
    pub objects: PatternObjects,
    pub combine: bool,
}

impl ChangedBodies {
    /// It changes no body: it makes new ones, or none.
    pub fn none() -> Self {
        Self::default()
    }

    /// The bodies it names.
    pub fn these(bodies: impl IntoIterator<Item = BodyUid>) -> Self {
        Self {
            bodies: bodies.into_iter().collect(),
            ..Self::default()
        }
    }

    /// Bodies it only copies.
    pub fn copies(bodies: impl IntoIterator<Item = BodyUid>) -> Self {
        Self {
            copied: bodies.into_iter().collect(),
            ..Self::default()
        }
    }

    /// Bodies it works on without changing them.
    pub fn uses(bodies: impl IntoIterator<Item = BodyUid>) -> Self {
        Self::none().using(bodies)
    }

    /// An operation on bodies: a new body changes none, the others their
    /// participants, or every body of the component without any.
    pub fn by_operation(operation: Operation, participants: &[BodyUid]) -> Self {
        if operation.makes_bodies() {
            Self::none()
        } else if participants.is_empty() {
            Self {
                reach: Reach::Component,
                ..Self::default()
            }
        } else {
            Self::these(participants.iter().copied())
        }
    }

    /// The bodies its active cut scope finds.
    pub fn by_scope() -> Self {
        Self {
            reach: Reach::Scope,
            ..Self::default()
        }
    }

    /// Bodies anywhere in the design.
    pub fn anywhere() -> Self {
        Self {
            reach: Reach::Design,
            ..Self::default()
        }
    }

    /// What a pattern or mirror of `objects` changes; with `combine` its
    /// copies of bodies join the bodies.
    pub fn repeating(objects: &PatternObjects, combine: bool) -> Self {
        let joined = match objects {
            PatternObjects::Bodies { bodies } if combine => bodies.clone(),
            _ => Vec::new(),
        };
        Self {
            bodies: joined,
            repeats: Some(Repeats {
                objects: objects.clone(),
                combine,
            }),
            ..Self::default()
        }
    }

    /// Also changes these.
    pub fn with(mut self, bodies: impl IntoIterator<Item = BodyUid>) -> Self {
        self.bodies.extend(bodies);
        self
    }

    /// Also works on these without changing them.
    pub fn using(mut self, bodies: impl IntoIterator<Item = BodyUid>) -> Self {
        self.used.extend(bodies);
        self
    }

    /// Works on these too, and leaves them out of the bodies its reach finds
    /// ([`Self::left_out`]).
    pub fn leaving_out(mut self, bodies: impl IntoIterator<Item = BodyUid>) -> Self {
        for body in bodies {
            self.left_out.push(body);
            self.used.push(body);
        }
        self
    }

    /// The bodies it makes are of their own ([`Self::makes_own_bodies`]).
    pub fn making_own_bodies(mut self) -> Self {
        self.makes_own_bodies = true;
        self
    }
}

/// How a feature takes part in a recompute's window, whose components are
/// evaluated beside each other (`recompute/ahead.rs`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum RecomputeRole {
    /// Evaluated ahead on its component's worker.
    #[default]
    Ahead,
    /// Reads other components: evaluated in order by the recompute, and
    /// the later features of its component in the window too.
    Waits,
    /// Changes what other components read (placements, the assembly,
    /// parameters): ends the window, evaluated by the recompute once all
    /// before it is taken.
    Barrier,
}

/// Whether an operation names every body it reads or changes.
pub(crate) fn names_participants(operation: Operation, participants: &[BodyUid]) -> bool {
    matches!(operation, Operation::NewBody | Operation::NewBodies) || !participants.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::FeatureUid;

    #[test]
    fn an_operation_changes_its_participants_or_its_component() {
        let body = BodyUid::new(FeatureUid(2), 0);
        assert_eq!(
            ChangedBodies::by_operation(Operation::NewBody, &[]),
            ChangedBodies::none()
        );
        assert_eq!(
            ChangedBodies::by_operation(Operation::Cut, &[]).reach,
            Reach::Component
        );
        assert_eq!(
            ChangedBodies::by_operation(Operation::Join, &[body]),
            ChangedBodies::these([body])
        );
    }

    #[test]
    fn a_body_left_out_is_used_and_not_changed() {
        let body = BodyUid::new(FeatureUid(2), 0);
        let changed = ChangedBodies::by_operation(Operation::Join, &[]).leaving_out([body]);
        assert_eq!(changed.reach, Reach::Component);
        assert_eq!(changed.left_out, [body]);
        assert_eq!(changed.used, [body]);
        assert!(changed.bodies.is_empty());
    }
}
