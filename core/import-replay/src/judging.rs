// SPDX-License-Identifier: MIT
//! Whether a definition that was built is taken for the history state its
//! item should give (mitcad#6465). Every way a definition is taken asks the
//! same questions here, so that none of them forgets one:
//!
//! 1. its bodies match the state ([`Importer::match_state`]): as the state
//!    is, without the bodies its join merged, which the history keeps, or
//!    but for a difference the bodies before it carried;
//! 2. the change it makes is the file's ([`Importer::change_check`]), and a
//!    pattern's or mirror's copies lie where the file's do
//!    ([`Importer::copies_check`]);
//! 3. the bodies it made or changed are valid, where the import asks for it
//!    ([`crate::Options::validate`], [`Importer::invalid_result`]), and those
//!    beyond the bodies' tolerance lie on the state's
//!    ([`Importer::admit`]).
//!
//! An item's first match goes through them one by one, as it looks for a
//! closer definition between them (`Importer::try_state_in`); a definition
//! taken again, or with another item's other profiles, is judged at once
//! ([`Importer::judge_built`]). An item without a state of its own finds its
//! state otherwise and asks for the validity alone.

use std::collections::BTreeMap;

use mitcad_model::BodyUid;

use crate::history::{self, Sig};
use crate::{
    Candidate, ImportKernel, Importer, NOT_IN_HISTORY, deviations, geometric, joins,
    loose_distance, own_of, summary, trace_clock, tracing,
};

/// The bodies an item starts from.
pub(crate) struct Start<'b, S> {
    /// The replay's, with their measures and their shapes.
    pub(crate) bodies: &'b BTreeMap<BodyUid, Sig>,
    pub(crate) shapes: &'b [(BodyUid, S)],
    /// The state before the item, when it was rebuilt.
    pub(crate) reference: Option<&'b [Sig]>,
}

/// How a definition's result matches its state ([`Importer::match_state`]).
#[derive(Debug, Default)]
pub(crate) struct Matched {
    /// How far the bodies are from the state's (relative,
    /// [`history::bodies_distance`]).
    pub(crate) distance: f64,
    /// The bodies the definition's join merged into another, which the
    /// history keeps as they were (their stored ids), and the state without
    /// them, the one matched.
    consumed: Vec<u64>,
    kept: Option<Vec<Sig>>,
    /// The bodies off the state's by more than the bodies' tolerance, by a
    /// difference the bodies before the item carried, each with the
    /// signature of the state's body it pairs with (mitcad#2879).
    beyond: Option<Vec<(BodyUid, Sig)>>,
}

impl Matched {
    /// The bodies matched: those of the item's state `state` but the ones
    /// the join merged.
    pub(crate) fn target<'t>(&'t self, state: &'t [Sig]) -> &'t [Sig] {
        self.kept.as_deref().unwrap_or(state)
    }

    /// The file's change for the item against the bodies matched (`own`:
    /// against its whole state).
    pub(crate) fn own(
        &self,
        own: Option<history::Change>,
        reference: Option<&[Sig]>,
        before: &BTreeMap<BodyUid, Sig>,
    ) -> Option<history::Change> {
        let Some(kept) = &self.kept else {
            return own;
        };
        let start: Vec<Sig> = before.values().copied().collect();
        history::Change::new(reference?, &start, kept)
    }
}

/// A definition's result taken for its state ([`Importer::judge_built`]).
#[derive(Debug)]
pub(crate) struct Judged {
    pub(crate) distance: f64,
    pub(crate) taken: geometric::Taken,
}

impl<K: ImportKernel> Importer<'_, K> {
    /// How the bodies `bodies` that definition `c` of the item `name` gave
    /// match its state (`states.after`, whose bodies are `target`), the
    /// bodies before it `carried` from theirs; None where they do not.
    ///
    /// The history keeps the bodies a join merged into another as they
    /// were: where nothing matches the whole state, the state without them
    /// is the one to match ([`Importer::merged_by_join`]).
    ///
    /// The bodies before the item may carry an earlier item's difference
    /// from the file's state, within the tolerance there, which a smaller
    /// result can carry beyond it relative to itself (a cut into a body
    /// whose swept part lies a few micrometres off the file's, some mm³ in
    /// all): such a result stands for its state where the bodies that are
    /// off pair with the state's and lie on them within the geometric
    /// tolerance, its own change and faces checked as any other's
    /// (mitcad#2879). It comes as close as the bodies before it did; the
    /// bodies are measured once its result is in the document, and carry
    /// their difference on ([`Importer::admit`]).
    pub(crate) fn match_state(
        &mut self,
        name: &str,
        c: &Candidate,
        states: geometric::States,
        target: &[Sig],
        bodies: &[(BodyUid, Sig)],
        carried: f64,
    ) -> Option<Matched> {
        let current: Vec<Sig> = bodies.iter().map(|(_, s)| *s).collect();
        let within = |target: &[Sig]| {
            history::bodies_distance_within(target, &current, c.tolerance()).map(|(d, _)| d)
        };
        if let Some(distance) = within(target) {
            return Some(Matched {
                distance,
                ..Matched::default()
            });
        }
        if joins(c)
            && let Some((kept, consumed)) = self.merged_by_join(states, &current)
            && let Some(distance) = within(&kept)
        {
            return Some(Matched {
                distance,
                consumed,
                kept: Some(kept),
                beyond: None,
            });
        }
        if carried > history::EXACT
            && let Some(pairs) = deviations::beyond_tolerance(bodies, target)
        {
            trace!(
                "{name}: {} -> its state {} but for {} bodies beyond the tolerance, to be \
                 measured by their faces",
                summary(c),
                states.after,
                pairs.len()
            );
            return Some(Matched {
                distance: carried,
                beyond: Some(pairs),
                ..Matched::default()
            });
        }
        None
    }

    /// The last questions about a definition whose result, in the document
    /// now (its bodies `bodies`, those before it `before`), matched state
    /// `state` as `matched` says and changed the bodies as the file did: its
    /// bodies are valid ([`Importer::invalid_result`]), and those beyond the
    /// tolerance lie on the state's
    /// ([`Importer::carry_within_tolerance`]). Then the bodies its join
    /// merged are no bodies of the design from that state on. Err (in words,
    /// for the item's note): why it is not taken, nothing noted.
    pub(crate) fn admit(
        &mut self,
        name: &str,
        matched: &Matched,
        state: usize,
        before: &BTreeMap<BodyUid, Sig>,
        bodies: &[(BodyUid, Sig)],
    ) -> Result<(), String> {
        if let Some(why) = self.invalid_result(before, bodies) {
            return Err(why);
        }
        if let Some(beyond) = &matched.beyond {
            self.carry_within_tolerance(name, beyond, state)?;
        }
        if !matched.consumed.is_empty() {
            trace!("{name}: the bodies it merged stay in the history; left out from state {state}");
            self.oracle.retire(state, &matched.consumed);
        }
        Ok(())
    }

    /// Whether definition `c` of the item `name`, its result in the document
    /// now, is taken for the item's state (`states.after`, whose bodies are
    /// `target`; `own`: the file's change for the item against them): all
    /// the questions at once. `start`: the bodies before it, `carried` from
    /// the state before (None: not asked, as for the copies of an extrusion
    /// with other profiles, whose faces are not asked for coming only
    /// loosely close either, mitcad#4830). Err: why it is not.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn judge_built(
        &mut self,
        name: &str,
        c: &Candidate,
        states: geometric::States,
        target: &[Sig],
        own: Option<history::Change>,
        start: &Start<'_, K::Shape>,
        carried: Option<f64>,
    ) -> Result<Judged, String> {
        let bodies = self.current_bodies();
        let matched = self
            .match_state(name, c, states, target, &bodies, carried.unwrap_or(0.0))
            .ok_or_else(|| NOT_IN_HISTORY.to_owned())?;
        let distance = matched.distance;
        let loose = carried.and_then(|from| loose_distance(Some(distance), from, c.tolerance()));
        let own = matched.own(own, start.reference, start.bodies);
        let current: Vec<Sig> = bodies.iter().map(|(_, s)| *s).collect();
        let taken = self.change_check(
            name,
            own_of(own, c),
            matched.target(target),
            &current,
            start.shapes,
            Some(states),
            loose,
        )?;
        // (A pattern's or mirror's copies lie where the file's do,
        // mitcad#6249.)
        self.copies_check(name, c, start.shapes, states)?;
        self.admit(name, &matched, states.after, start.bodies, &bodies)?;
        Ok(Judged { distance, taken })
    }

    /// Why a result that is the file's is not taken for a body it made or
    /// changed (`bodies`, against those `before` it) that the geometry
    /// kernel's checker finds invalid; None where every one is valid, and
    /// without [`crate::Options::validate`].
    pub(crate) fn invalid_result(
        &self,
        before: &BTreeMap<BodyUid, Sig>,
        bodies: &[(BodyUid, Sig)],
    ) -> Option<String> {
        self.invalid_change(before, bodies).map(|body| {
            format!(
                "its result is the file's, but the geometry kernel's checker finds {body} invalid"
            )
        })
    }

    /// With [`crate::Options::validate`], a body of `bodies` that is new or
    /// changed since `before` and that the geometry kernel's checker finds
    /// invalid (a kernel that cannot check finds none).
    fn invalid_change(
        &self,
        before: &BTreeMap<BodyUid, Sig>,
        bodies: &[(BodyUid, Sig)],
    ) -> Option<BodyUid> {
        if !self.options.validate {
            return None;
        }
        bodies
            .iter()
            .filter(|(uid, sig)| !before.get(uid).is_some_and(|s| s.same(sig)))
            .find(|(uid, _)| {
                crate::body_scope::shape(self.doc, *uid)
                    .is_some_and(|s| matches!(self.doc.kernel().is_valid(s), Ok(false)))
            })
            .map(|(uid, _)| *uid)
    }
}
