// SPDX-License-Identifier: MIT
//! What a base view's recorded bodies stand for (mitcad#3649, GitHub
//! mitcad/Mitcad#1244), so that a view placed with the whole component can
//! say when it no longer shows all of it.
//!
//! A view placed with the whole component records the bodies the 3D view
//! shows then (mitcad#1293) and keeps them until it is edited or updated
//! (Update from Model): components added to the design later are not in
//! it. Its [`SubjectScope::Component`] remembers what else the component
//! held then (`hidden`: the placements the 3D view did not show) and what
//! was taken out of the view on purpose (`excluded`, `excluded_occurrences`:
//! cleared in its Shows), so that a placement added since can be told from
//! one left out or hidden: [`new_placements`]. Such a view is out of date
//! while new placements the 3D view shows are not in it, or while bodies or
//! occurrences it records are gone. A view of chosen bodies
//! ([`SubjectScope::Chosen`]: a selection, an explicit list) keeps them
//! without being compared; a view of a design file written before this has
//! no scope, and its Shows edited or Update from Model gives it one
//! ([`reviewed`], [`recorded`]): nothing is guessed when the file opens.
//!
//! A placement is a body and the occurrences from the drawing's component
//! down to it (empty for the component's own bodies), so repeated
//! placements of one body are told apart by their paths.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::def::SubjectBody;
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, OccurrenceUid};

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

/// What a base view's recorded bodies (its `Bodies` subject) stand for
/// (mitcad#3649).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SubjectScope {
    /// Bodies chosen one by one (a selection, an explicit list): not
    /// compared with the component.
    Chosen,
    /// The whole component as the 3D view showed it when the view was
    /// placed or last updated, less what was taken out of it on purpose.
    Component {
        /// The placements the component held then that the 3D view did not
        /// show: known, so not new when they are shown later.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        hidden: Vec<SubjectBody>,
        /// Placements taken out of the view on purpose (cleared in its
        /// Shows): never new, never brought back by Update from Model.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        excluded: Vec<SubjectBody>,
        /// Occurrences taken out of the view on purpose with all they
        /// place, bodies added to them later included.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        excluded_occurrences: Vec<OccurrencePath>,
        /// Warn When View Is Out of Date: the view says so on the sheet,
        /// its panel and its sheet's tab; cleared, the drawing query still
        /// reports it.
        #[serde(default = "yes", skip_serializing_if = "is_true")]
        warn: bool,
    },
}

impl SubjectScope {
    /// Whether it is a whole component's.
    pub fn is_component(&self) -> bool {
        matches!(self, Self::Component { .. })
    }

    /// Whether the view says on the sheet that it is out of date: a whole
    /// component's with its warning on.
    pub fn warns(&self) -> bool {
        matches!(self, Self::Component { warn: true, .. })
    }

    /// Its key in the drawing query: `component` or `chosen`.
    pub fn key(&self) -> &'static str {
        match self {
            Self::Chosen => "chosen",
            Self::Component { .. } => "component",
        }
    }

    /// Whether a placement was taken out of the view on purpose: itself,
    /// or an occurrence above it.
    pub fn excludes(&self, body: BodyUid, path: &[OccurrenceUid]) -> bool {
        match self {
            Self::Chosen => false,
            Self::Component {
                excluded,
                excluded_occurrences,
                ..
            } => {
                excluded.iter().any(|b| covers(b, body, path))
                    || excluded_occurrences
                        .iter()
                        .any(|o| !o.is_empty() && path.starts_with(&o.0))
            }
        }
    }

    /// Whether a placement was in the component, hidden, when the view was
    /// recorded.
    pub fn knows(&self, body: BodyUid, path: &[OccurrenceUid]) -> bool {
        match self {
            Self::Chosen => false,
            Self::Component { hidden, .. } => hidden.iter().any(|b| covers(b, body, path)),
        }
    }

    /// Every occurrence path it keeps, to change in place (a drawing's
    /// paths followed through a restructured assembly).
    pub fn occurrence_paths_mut(&mut self) -> Vec<&mut OccurrencePath> {
        match self {
            Self::Chosen => Vec::new(),
            Self::Component {
                hidden,
                excluded,
                excluded_occurrences,
                ..
            } => hidden
                .iter_mut()
                .chain(excluded.iter_mut())
                .filter_map(|b| b.occurrence.as_mut())
                .chain(excluded_occurrences.iter_mut())
                .collect(),
        }
    }

    /// Every body it names, to change in place (a copied component's
    /// bodies).
    pub fn bodies_mut(&mut self) -> Vec<&mut SubjectBody> {
        match self {
            Self::Chosen => Vec::new(),
            Self::Component {
                hidden, excluded, ..
            } => hidden.iter_mut().chain(excluded.iter_mut()).collect(),
        }
    }
}

/// A body placed in a drawing's component: where (the occurrences from the
/// component down to it), and whether the 3D view shows it (the body and
/// every occurrence on its path visible).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Placed {
    pub body: BodyUid,
    pub path: Vec<OccurrenceUid>,
    pub shown: bool,
}

impl Placed {
    /// It as a recorded body: no occurrence for the component's own.
    pub fn subject_body(&self) -> SubjectBody {
        SubjectBody {
            body: self.body,
            occurrence: (!self.path.is_empty()).then(|| OccurrencePath(self.path.clone())),
        }
    }
}

/// Whether a recorded body stands for a placement: the same body, where
/// its occurrence places it (anywhere, when it names none).
pub fn covers(recorded: &SubjectBody, body: BodyUid, path: &[OccurrenceUid]) -> bool {
    recorded.body == body && recorded.occurrence.as_ref().is_none_or(|o| o.0 == path)
}

/// What a view of the whole component records when it is placed or
/// updated (Update from Model): the placements the 3D view shows as its
/// bodies, the others as known, both without what an earlier scope took out
/// on purpose, which it keeps with its warning setting.
pub fn recorded(
    live: &[Placed],
    before: Option<&SubjectScope>,
) -> (Vec<SubjectBody>, SubjectScope) {
    let (excluded, excluded_occurrences, warn) = match before {
        Some(SubjectScope::Component {
            excluded,
            excluded_occurrences,
            warn,
            ..
        }) => (excluded.clone(), excluded_occurrences.clone(), *warn),
        _ => (Vec::new(), Vec::new(), true),
    };
    let scope = SubjectScope::Component {
        hidden: Vec::new(),
        excluded,
        excluded_occurrences,
        warn,
    };
    let kept: Vec<&Placed> = live
        .iter()
        .filter(|p| !scope.excludes(p.body, &p.path))
        .collect();
    let bodies = kept
        .iter()
        .filter(|p| p.shown)
        .map(|p| p.subject_body())
        .collect();
    let hidden: Vec<SubjectBody> = kept
        .iter()
        .filter(|p| !p.shown)
        .map(|p| p.subject_body())
        .collect();
    let scope = match scope {
        SubjectScope::Component {
            excluded,
            excluded_occurrences,
            warn,
            ..
        } => SubjectScope::Component {
            hidden,
            excluded,
            excluded_occurrences,
            warn,
        },
        chosen => chosen,
    };
    (bodies, scope)
}

/// The placements the 3D view shows that a view of the whole component
/// does not, that its component did not hold when it was recorded and that
/// were not taken out of it on purpose: what Update from Model would add.
/// None for a view of chosen bodies.
pub fn new_placements(
    bodies: &[SubjectBody],
    scope: &SubjectScope,
    live: &[Placed],
) -> Vec<Placed> {
    if !scope.is_component() {
        return Vec::new();
    }
    live.iter()
        .filter(|p| p.shown)
        .filter(|p| !bodies.iter().any(|b| covers(b, p.body, &p.path)))
        .filter(|p| !scope.knows(p.body, &p.path))
        .filter(|p| !scope.excludes(p.body, &p.path))
        .cloned()
        .collect()
}

/// A view's scope after its bodies were edited (its Shows) from `before`
/// to `after`: a view of chosen bodies stays one; a whole component's takes
/// what was cleared as taken out on purpose (an occurrence whose placements
/// are all out, as the occurrence) and what was checked as back in. A view
/// without a scope (a design file written before scopes) takes one now:
/// its bodies were reviewed, so what is not in it is out on purpose (known,
/// when the 3D view does not show it).
pub fn reviewed(
    before: &[SubjectBody],
    after: &[SubjectBody],
    scope: Option<&SubjectScope>,
    live: &[Placed],
) -> SubjectScope {
    let in_after = |p: &Placed| after.iter().any(|b| covers(b, p.body, &p.path));
    let (mut hidden, mut excluded, mut branches, warn) = match scope {
        Some(SubjectScope::Chosen) => return SubjectScope::Chosen,
        Some(SubjectScope::Component {
            hidden,
            excluded,
            excluded_occurrences,
            warn,
        }) => {
            let mut hidden = hidden.clone();
            let mut excluded = excluded.clone();
            let mut branches = excluded_occurrences.clone();
            // Checked back in: out of what is known and taken out; an
            // occurrence taken out whole keeps the rest of it out.
            for p in live.iter().filter(|p| in_after(p)) {
                hidden.retain(|b| !covers(b, p.body, &p.path));
                excluded.retain(|b| !covers(b, p.body, &p.path));
                let opened: Vec<OccurrencePath> = branches
                    .iter()
                    .filter(|o| !o.is_empty() && p.path.starts_with(&o.0))
                    .cloned()
                    .collect();
                if opened.is_empty() {
                    continue;
                }
                branches.retain(|o| !opened.contains(o));
                for q in live.iter().filter(|q| {
                    opened.iter().any(|o| q.path.starts_with(&o.0))
                        && !in_after(q)
                        && !hidden.iter().any(|b| covers(b, q.body, &q.path))
                }) {
                    excluded.push(q.subject_body());
                }
            }
            // Cleared: taken out on purpose.
            for b in before {
                let gone_from_view = !after.iter().any(|a| a == b);
                let placed: Vec<&Placed> = live
                    .iter()
                    .filter(|p| covers(b, p.body, &p.path) && !in_after(p))
                    .collect();
                if !gone_from_view || placed.is_empty() {
                    continue;
                }
                for p in placed {
                    if !excluded.iter().any(|e| covers(e, p.body, &p.path)) {
                        excluded.push(p.subject_body());
                    }
                    hidden.retain(|h| !covers(h, p.body, &p.path));
                }
            }
            (hidden, excluded, branches, *warn)
        }
        None => {
            let out: Vec<&Placed> = live.iter().filter(|p| !in_after(p)).collect();
            (
                out.iter()
                    .filter(|p| !p.shown)
                    .map(|p| p.subject_body())
                    .collect(),
                out.iter()
                    .filter(|p| p.shown)
                    .map(|p| p.subject_body())
                    .collect(),
                Vec::new(),
                true,
            )
        }
    };
    consolidate(&mut hidden, &mut excluded, &mut branches, live, &in_after);
    SubjectScope::Component {
        hidden,
        excluded,
        excluded_occurrences: branches,
        warn,
    }
}

/// Occurrences none of whose placements is in the view, at least one taken
/// out on purpose and the rest known: taken out whole (the outermost
/// such), so that bodies added to them later stay out too.
fn consolidate(
    hidden: &mut Vec<SubjectBody>,
    excluded: &mut Vec<SubjectBody>,
    branches: &mut Vec<OccurrencePath>,
    live: &[Placed],
    in_view: &dyn Fn(&Placed) -> bool,
) {
    let mut prefixes: BTreeSet<Vec<OccurrenceUid>> = BTreeSet::new();
    for p in live {
        for k in 1..=p.path.len() {
            prefixes.insert(p.path[..k].to_vec());
        }
    }
    let mut prefixes: Vec<Vec<OccurrenceUid>> = prefixes.into_iter().collect();
    // The outermost first.
    prefixes.sort_by_key(Vec::len);
    for prefix in prefixes {
        if branches
            .iter()
            .any(|o| !o.is_empty() && prefix.starts_with(&o.0))
        {
            continue;
        }
        let under: Vec<&Placed> = live
            .iter()
            .filter(|p| p.path.starts_with(&prefix))
            .collect();
        if under.is_empty() || under.iter().any(|p| in_view(p)) {
            continue;
        }
        let is_excluded = |p: &Placed| excluded.iter().any(|e| covers(e, p.body, &p.path));
        let is_hidden = |p: &Placed| hidden.iter().any(|h| covers(h, p.body, &p.path));
        if !under.iter().any(|p| is_excluded(p))
            || !under.iter().all(|p| is_excluded(p) || is_hidden(p))
        {
            continue;
        }
        let inside = |b: &SubjectBody| {
            b.occurrence
                .as_ref()
                .is_some_and(|o| o.0.starts_with(&prefix))
        };
        excluded.retain(|b| !inside(b));
        hidden.retain(|b| !inside(b));
        branches.push(OccurrencePath(prefix));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::FeatureUid;

    fn body(feature: u64) -> BodyUid {
        BodyUid::new(FeatureUid(feature), 0)
    }

    fn placed(feature: u64, path: &[u32], shown: bool) -> Placed {
        Placed {
            body: body(feature),
            path: path.iter().map(|o| OccurrenceUid(*o)).collect(),
            shown,
        }
    }

    fn subject(list: &[&Placed]) -> Vec<SubjectBody> {
        list.iter().map(|p| p.subject_body()).collect()
    }

    #[test]
    fn a_recorded_view_knows_its_hidden_placements_and_flags_only_new_ones() {
        let frame = placed(2, &[1], true);
        let mattress = placed(3, &[2], false);
        let mut live = vec![frame.clone(), mattress.clone()];
        let (bodies, scope) = recorded(&live, None);
        assert_eq!(bodies, subject(&[&frame]));
        assert!(scope.knows(mattress.body, &mattress.path));
        assert!(new_placements(&bodies, &scope, &live).is_empty());
        // The mattress shown later is known; a hinge placed twice is new,
        // each placement on its own.
        live[1].shown = true;
        let hinge_a = placed(4, &[3, 5], true);
        let hinge_b = placed(4, &[3, 6], true);
        let hidden_spacer = placed(5, &[4], false);
        live.extend([hinge_a.clone(), hinge_b.clone(), hidden_spacer]);
        assert_eq!(
            new_placements(&bodies, &scope, &live),
            vec![hinge_a.clone(), hinge_b.clone()]
        );
        // Updated: all three in, the hidden spacer known.
        let (bodies, scope) = recorded(&live, Some(&scope));
        assert_eq!(bodies.len(), 4);
        assert!(new_placements(&bodies, &scope, &live).is_empty());
    }

    #[test]
    fn an_occurrence_cleared_in_shows_stays_out_of_the_view_and_its_updates() {
        let frame = placed(2, &[1], true);
        let mattress = placed(3, &[2], true);
        let mut live = vec![frame.clone(), mattress.clone()];
        let (before, scope) = recorded(&live, None);
        let after = subject(&[&frame]);
        let scope = reviewed(&before, &after, Some(&scope), &live);
        assert_eq!(
            scope,
            SubjectScope::Component {
                hidden: Vec::new(),
                excluded: Vec::new(),
                excluded_occurrences: vec![OccurrencePath(vec![OccurrenceUid(2)])],
                warn: true,
            }
        );
        // A body added to the mattress later is not new, nor brought back.
        live.push(placed(6, &[2], true));
        assert!(new_placements(&after, &scope, &live).is_empty());
        let (updated, _) = recorded(&live, Some(&scope));
        assert_eq!(updated, after);
        // Checked again: back in, the rest of it still out.
        let again = subject(&[&frame, &mattress]);
        let scope = reviewed(&after, &again, Some(&scope), &live);
        assert!(!scope.excludes(mattress.body, &mattress.path));
        assert!(scope.excludes(body(6), &[OccurrenceUid(2)]));
    }

    #[test]
    fn one_of_two_placements_cleared_keeps_the_other() {
        let a = placed(4, &[3, 5], true);
        let b = placed(4, &[3, 6], true);
        let live = vec![a.clone(), b.clone()];
        let (before, scope) = recorded(&live, None);
        let after = subject(&[&b]);
        let scope = reviewed(&before, &after, Some(&scope), &live);
        assert!(scope.excludes(a.body, &a.path));
        assert!(!scope.excludes(b.body, &b.path));
        assert!(new_placements(&after, &scope, &live).is_empty());
    }

    #[test]
    fn a_view_of_chosen_bodies_is_never_compared() {
        let a = placed(2, &[], true);
        let live = vec![a.clone(), placed(3, &[1], true)];
        let chosen = subject(&[&a]);
        assert!(new_placements(&chosen, &SubjectScope::Chosen, &live).is_empty());
        assert_eq!(
            reviewed(&chosen, &chosen, Some(&SubjectScope::Chosen), &live),
            SubjectScope::Chosen
        );
    }

    #[test]
    fn an_older_view_reviewed_takes_what_it_leaves_out_as_intended() {
        let a = placed(2, &[1], true);
        let b = placed(3, &[2], true);
        let c = placed(4, &[3], false);
        let live = vec![a.clone(), b.clone(), c.clone()];
        let after = subject(&[&a]);
        let scope = reviewed(&after, &after, None, &live);
        assert!(scope.excludes(b.body, &b.path));
        assert!(scope.knows(c.body, &c.path));
        assert!(new_placements(&after, &scope, &live).is_empty());
    }

    #[test]
    fn the_scope_reads_back_from_its_file_form() {
        let scope = SubjectScope::Component {
            hidden: vec![placed(3, &[2], false).subject_body()],
            excluded: Vec::new(),
            excluded_occurrences: vec![OccurrencePath(vec![OccurrenceUid(7)])],
            warn: false,
        };
        let text = serde_json::to_string(&scope).unwrap();
        assert_eq!(
            text,
            r#"{"type":"component","hidden":[{"body":"F3.b0","occurrence":"O2"}],"excluded_occurrences":["O7"],"warn":false}"#
        );
        assert_eq!(serde_json::from_str::<SubjectScope>(&text).unwrap(), scope);
        assert_eq!(
            serde_json::from_str::<SubjectScope>(r#"{"type":"chosen"}"#).unwrap(),
            SubjectScope::Chosen
        );
    }
}
