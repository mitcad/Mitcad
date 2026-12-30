// SPDX-License-Identifier: MIT
//! The features of a placed part's or linked design's source that failed
//! while other geometry of it remains (mitcad#7658, GitHub
//! mitcad/Mitcad#2064).
//!
//! What such a source still builds is placed, and what failed is said as
//! warnings of the feature that holds it, one per failed feature of the
//! source with its reason, so that a part with a piece missing is marked in
//! the timeline and the Browser:
//!
//! - A derived part (a part with options or values, a BUILD part) evaluates
//!   its source as part of its own evaluation, which warns
//!   (`features/derived_part.rs`); [`Extras::source_failures`] keeps them.
//! - A plain link holds the bodies of its last reading. What failed in that
//!   reading is kept with the link ([`ExternalLink::failures`], saved with
//!   the design), and every recompute warns of it on the link's feature
//!   ([`warn`]) without reading the source.
//!
//! Which failures are said ([`failed_features`]): those of features in a
//! component the source shows, but for a feature all of whose bodies the
//! source hides; for a link of chosen parts or a part of a library design of
//! several, those that concern them. A suppressed feature did not fail; one
//! that fails because another is suppressed did.
//!
//! [`Extras::source_failures`]: crate::features::Extras::source_failures
//! [`ExternalLink::failures`]: crate::assembly::ExternalLink::failures

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::assembly::{ComponentDef, LinkPart};
use crate::document::DocState;
use crate::features::Reach;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::notice::FeatureError;
use crate::recompute::{FeatureStatus, Recomputed};
use crate::transform::Transform;

/// A feature of a source design that failed when the design was read.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SourceFailure {
    /// Its name in the source.
    pub feature: String,
    /// Why, in the words a person reads.
    pub message: String,
    /// The same with the names and ids of the source, for agents; empty
    /// when it is the message.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub detail: String,
}

impl SourceFailure {
    fn of(feature: &str, reason: &FeatureError) -> Self {
        Self {
            feature: feature.to_owned(),
            message: reason.message.clone(),
            detail: reason.detail.clone(),
        }
    }

    /// The feature and why it failed, as the reason of a part none of whose
    /// bodies its design built.
    pub(crate) fn reason(&self) -> String {
        let why = FeatureError::new(self.message.clone());
        let why = if self.detail.is_empty() {
            why
        } else {
            why.with_detail(self.detail.clone())
        };
        format!("{}: {why}", self.feature)
    }

    /// The warning of the feature that holds what the design `source` built.
    pub(crate) fn warning(&self, source: &str) -> String {
        let feature = &self.feature;
        let message = &self.message;
        let words = format!("{feature} in {source} could not be built: {message}");
        if self.detail.is_empty() {
            return FeatureError::new(words).text();
        }
        let detail = &self.detail;
        FeatureError::new(words)
            .with_detail(format!(
                "{feature} in {source} could not be built: {detail}"
            ))
            .text()
    }

    /// The same as a line of a command's answer, of the placed component
    /// named `component`.
    pub(crate) fn line(&self, component: &str, source: &str) -> String {
        let feature = &self.feature;
        let message = &self.message;
        let words = format!("{component}: {feature} in {source} could not be built: {message}");
        if self.detail.is_empty() {
            return FeatureError::new(words).text();
        }
        let detail = &self.detail;
        FeatureError::new(words)
            .with_detail(format!(
                "{component}: {feature} in {source} could not be built: {detail}"
            ))
            .text()
    }
}

/// What failed in the source of a placed component, and the source's name as
/// its warnings give it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceFailures {
    pub source: String,
    pub failures: Vec<SourceFailure>,
}

/// Which bodies of the source a failed feature would have changed.
#[derive(Debug, Clone)]
enum Changes {
    /// None.
    Nothing,
    /// Those it names, with their names.
    These(Vec<(BodyUid, String)>),
    /// Any: it finds them itself.
    Any,
}

/// A failed feature of a source design with what tells whom it concerns.
#[derive(Debug, Clone)]
pub(crate) struct FailedFeature {
    pub failure: SourceFailure,
    /// Its component in the source.
    pub component: ComponentUid,
    /// The occurrences each shown placement of its component lies in, from
    /// the source's root (none for the root itself).
    at: Vec<Vec<OccurrenceUid>>,
    /// The bodies the source shows that it would have made, with their
    /// names.
    lost: Vec<(BodyUid, String)>,
    changes: Changes,
    /// It makes bodies, though the source knows none of it.
    makes_unknown: bool,
}

impl FailedFeature {
    /// Whether the source shows a body that is missing for it.
    pub fn loses_bodies(&self) -> bool {
        !self.lost.is_empty()
    }

    /// Whether the source's body named `name` is missing for it.
    pub fn loses_named(&self, name: &str) -> bool {
        self.makes_unknown || self.lost.iter().any(|(_, lost)| lost == name)
    }

    /// Whether it concerns one of the source's bodies named `names`; any
    /// failure when there are none.
    pub fn concerns_named(&self, names: &[String]) -> bool {
        let named = |(_, name): &(BodyUid, String)| names.contains(name);
        names.is_empty()
            || self.makes_unknown
            || self.lost.iter().any(named)
            || match &self.changes {
                Changes::Nothing => false,
                Changes::These(bodies) => bodies.iter().any(named),
                Changes::Any => true,
            }
    }

    /// Whether a link of the chosen `parts` of the source (None: the whole
    /// design) takes something of it: it makes or changes a chosen body of
    /// the root, or it is in a chosen occurrence.
    pub fn concerns_parts(&self, parts: Option<&[LinkPart]>) -> bool {
        let of_root = |body: BodyUid| {
            let is = |(uid, _): &(BodyUid, String)| *uid == body;
            self.at.iter().any(Vec::is_empty)
                && (self.lost.iter().any(is)
                    || match &self.changes {
                        Changes::Nothing => false,
                        Changes::These(bodies) => bodies.iter().any(is),
                        Changes::Any => true,
                    })
        };
        parts.is_none_or(|parts| {
            parts.iter().any(|part| match part.body {
                Some(body) => of_root(body),
                None => {
                    !part.occurrence.is_empty()
                        && self.at.iter().any(|at| at.starts_with(&part.occurrence))
                }
            })
        })
    }
}

/// The failed features of `source` in its evaluation `result` that leave
/// something out of what it shows (the module comment), in timeline order.
pub(crate) fn failed_features<S>(source: &DocState, result: &Recomputed<S>) -> Vec<FailedFeature> {
    let shown = |body: &BodyUid| source.body_attributes.get(body).is_none_or(|b| b.visible);
    let named = |body: BodyUid| {
        let name = source.body_names.get(&body).cloned().unwrap_or_default();
        (body, name)
    };
    let mut failed: Vec<FailedFeature> = Vec::new();
    for made in &result.results {
        let FeatureStatus::Failed(reason) = &made.status else {
            continue;
        };
        let Some(entry) = source.entry(made.uid) else {
            continue;
        };
        // A design knows the bodies a failed feature would make by the names
        // it saved for them.
        let missing: Vec<BodyUid> = source
            .body_names
            .keys()
            .filter(|body| body.feature == made.uid && !result.bodies.contains_key(*body))
            .copied()
            .collect();
        let lost: Vec<_> = missing
            .iter()
            .filter(|b| shown(b))
            .map(|b| named(*b))
            .collect();
        let info = entry.def.info();
        let changed = info.changed_bodies();
        let changes = if changed.reach != Reach::Named || changed.repeats.is_some() {
            Changes::Any
        } else if changed.bodies.is_empty() {
            Changes::Nothing
        } else {
            let bodies = changed.bodies.iter().filter(|b| shown(b));
            Changes::These(bodies.map(|b| named(*b)).collect())
        };
        // Only bodies the design hides miss it.
        let hidden = match &changes {
            Changes::Nothing => !missing.is_empty() && lost.is_empty(),
            Changes::These(bodies) => bodies.is_empty() && lost.is_empty(),
            Changes::Any => false,
        };
        if hidden {
            continue;
        }
        let makes_unknown =
            missing.is_empty() && matches!(changes, Changes::Nothing) && info.creates_bodies();
        failed.push(FailedFeature {
            failure: SourceFailure::of(&entry.name, reason),
            component: entry.component,
            at: Vec::new(),
            lost,
            changes,
            makes_unknown,
        });
    }
    if failed.is_empty() {
        return Vec::new();
    }
    // Those in a component the design hides or places nowhere are not
    // shown. Each component is asked for with a body no feature makes.
    let owners: BTreeSet<ComponentUid> = failed.iter().map(|f| f.component).collect();
    let marked = |component: ComponentUid| -> Vec<BodyUid> {
        let mark = BodyUid::new(FeatureUid(0), u32::MAX);
        owners
            .contains(&component)
            .then_some(mark)
            .into_iter()
            .collect()
    };
    let mut places: BTreeMap<ComponentUid, Vec<Vec<OccurrenceUid>>> = BTreeMap::new();
    for instance in source
        .assembly
        .instances(&|_| Transform::IDENTITY, &marked)
        .into_iter()
        .filter(|instance| instance.visible)
    {
        let at = places.entry(instance.component).or_default();
        at.push(instance.path);
    }
    failed
        .into_iter()
        .filter_map(|mut feature| {
            feature.at.clone_from(places.get(&feature.component)?);
            Some(feature)
        })
        .collect()
}

/// The name the messages give the source of a linked component: a library
/// part's designation, else the file's name without its folder and ending.
pub(crate) fn source_name(component: &ComponentDef) -> String {
    let designation = component.library.as_ref().map(|l| l.designation.trim());
    if let Some(designation) = designation.filter(|d| !d.is_empty()) {
        return designation.to_owned();
    }
    component
        .link
        .as_ref()
        .and_then(|link| crate::document::file_stem_of(&link.path))
        .unwrap_or_else(|| component.name.clone())
}

/// At the end of a recompute: the features that hold the bodies of linked
/// designs warn of what failed there when the designs were last read.
pub(crate) fn warn<S>(state: &DocState, done: &mut Recomputed<S>) {
    let mut warnings: BTreeMap<FeatureUid, Vec<String>> = state
        .assembly
        .components
        .iter()
        .filter_map(|component| {
            let link = component.link.as_ref()?;
            if link.failures.is_empty() {
                return None;
            }
            let source = source_name(component);
            let said = link.failures.iter().map(|f| f.warning(&source)).collect();
            Some((link.feature, said))
        })
        .collect();
    if warnings.is_empty() {
        return;
    }
    for result in &mut done.results {
        if !result.status.is_ok() {
            continue;
        }
        let Some(added) = warnings.remove(&result.uid) else {
            continue;
        };
        let mut all = result.warnings().to_vec();
        for warning in added {
            if !all.contains(&warning) {
                all.push(warning);
            }
        }
        result.applied_warnings = Some(all);
    }
}
