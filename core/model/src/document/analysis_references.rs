// SPDX-License-Identifier: MIT
//! What the analyses name (mitcad#6512): bodies and faces read at one
//! placement of their body, picks and geometry with the occurrence they
//! were picked at. [`follow_analysis`] takes every one of them through an
//! [`AnalysisChange`], in one match without a wildcard arm, so that a new
//! analysis says what it names before it compiles. Make Unique
//! (`document/copy/beside.rs`), the renames
//! (`DocState::follow_renamed`: Save Component as Design with Replace,
//! Discard History, Replace Component, faces renamed) and Move Features into
//! a Component ([`MovedAnalysis`], mitcad#6520) are such changes.

use std::collections::BTreeSet;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::copy::Standing;
use super::follow_paths::{renamed, renamed_at};
use super::follow_placed::rename_reference;
use super::{AnalysisDef, CheckedMotion, InterferenceBody, MeasurePick};
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::ids::{BodyUid, FeatureUid};
use crate::placed_references::{About, PlacedReference};
use crate::topo::FaceName;

/// How a change takes what an analysis names.
pub(super) trait AnalysisChange {
    /// Geometry with the occurrence it was picked at.
    fn reference(&self, reference: &mut PlacedReference<'_>);
    /// What is named of `body` at the placement it is analysed at
    /// ([`Standing::analysed_at`]).
    fn analysed<T: Serialize + DeserializeOwned>(&self, body: BodyUid, item: &mut T);
    fn pick(&self, pick: &mut MeasurePick);
    /// Picks that stand for every placement of a body when they give none.
    fn obstacles(&self, obstacles: &mut Vec<MeasurePick>);
    /// The bodies of an interference check, as [`Self::obstacles`].
    fn checked(&self, bodies: &mut Vec<InterferenceBody>);
    /// The joint of an interference check's motion, with its flexible
    /// occurrence (mitcad#7238); as it is where joints keep their names.
    fn motion(&self, _motion: &mut CheckedMotion) {}
}

/// A picked plane, line or direction with its occurrence, when there is one.
fn picked<'a>(
    geometry: &'a mut Option<GeomRef>,
    occurrence: &'a mut Option<OccurrencePath>,
) -> Vec<PlacedReference<'a>> {
    match geometry {
        Some(geometry) => vec![PlacedReference::chosen(geometry, occurrence)],
        None => Vec::new(),
    }
}

impl AnalysisDef {
    /// The geometry it was given with the occurrence it was picked at.
    pub(super) fn placed_geometry_mut(&mut self) -> Vec<PlacedReference<'_>> {
        match self {
            Self::Section(d) => {
                let mut out = vec![PlacedReference::chosen(&mut d.plane, &mut d.occurrence)];
                out.extend(picked(&mut d.axis, &mut d.axis_occurrence));
                out
            }
            Self::Draft(d) => picked(&mut d.pull, &mut d.occurrence),
            Self::Manufacturing(d) => picked(&mut d.pull, &mut d.occurrence),
            Self::Zebra(d) => picked(&mut d.direction, &mut d.occurrence),
            Self::ToleranceStack(d) => picked(&mut d.direction, &mut d.occurrence),
            // (Its method takes one of the two.)
            Self::Accessibility(d) => {
                let geometry = if d.direction.is_some() {
                    &mut d.direction
                } else {
                    &mut d.plane
                };
                picked(geometry, &mut d.occurrence)
            }
            Self::CurvatureComb(d) => d
                .curves
                .iter_mut()
                .map(|c| PlacedReference::chosen(&mut c.reference, &mut c.occurrence))
                .collect(),
            Self::Symmetry(d) => {
                let mut occurrences = d.occurrences.iter_mut();
                d.references
                    .iter_mut()
                    .map(|reference| match occurrences.next() {
                        Some(occurrence) => PlacedReference::chosen(reference, occurrence),
                        None => PlacedReference::only(reference),
                    })
                    .collect()
            }
            Self::Print(_)
            | Self::PointCloudDeviation(_)
            | Self::MinRadius(_)
            | Self::MinimumDistance(_)
            | Self::Curvature(_)
            | Self::Isocurve(_)
            | Self::Environment(_)
            | Self::Interference(_)
            | Self::Thickness(_)
            | Self::SurfaceType(_) => Vec::new(),
        }
    }

    /// The lists of picks that may be a component: an occurrence alone,
    /// with every body it places.
    pub(super) fn component_picks_mut(&mut self) -> Vec<&mut Vec<MeasurePick>> {
        match self {
            Self::MinimumDistance(d) => vec![&mut d.first, &mut d.second],
            Self::Accessibility(d) => d.obstacles.iter_mut().collect(),
            _ => Vec::new(),
        }
    }
}

/// Each body once: two may have become one.
fn follow_bodies(bodies: &mut Vec<BodyUid>, change: &impl AnalysisChange) {
    for body in bodies.iter_mut() {
        change.analysed(*body, body);
    }
    let mut listed = BTreeSet::new();
    bodies.retain(|body| listed.insert(*body));
}

fn follow_faces<'f>(
    faces: impl IntoIterator<Item = &'f mut GeomRef>,
    change: &impl AnalysisChange,
) {
    for face in faces {
        if let Some(About::Body(body)) = About::geometry(face) {
            change.analysed(body, face);
        }
    }
}

/// The body a deviation is measured from and its faces, one value: a face is
/// read beside its body, as in every reference (mitcad#7689).
#[derive(Serialize, Deserialize)]
struct Measured {
    body: BodyUid,
    faces: Vec<FaceName>,
}

/// Everything an analysis names, as `change` takes it.
pub(super) fn follow_analysis(def: &mut AnalysisDef, change: &impl AnalysisChange) {
    match def {
        AnalysisDef::Section(_) | AnalysisDef::CurvatureComb(_) => {}
        AnalysisDef::Print(d) => {
            follow_bodies(&mut d.bodies, change);
            follow_faces(&mut d.bed_face, change);
        }
        AnalysisDef::Draft(d) => follow_bodies(&mut d.bodies, change),
        AnalysisDef::Manufacturing(d) => follow_bodies(&mut d.bodies, change),
        AnalysisDef::PointCloudDeviation(d) => {
            let mut measured = Measured {
                body: d.body,
                faces: std::mem::take(&mut d.faces),
            };
            change.analysed(d.body, &mut measured);
            d.body = measured.body;
            d.faces = measured.faces;
        }
        AnalysisDef::MinRadius(d) => {
            follow_bodies(&mut d.bodies, change);
            follow_faces(&mut d.faces, change);
        }
        AnalysisDef::MinimumDistance(d) => {
            for pick in d.first.iter_mut().chain(&mut d.second) {
                change.pick(pick);
            }
        }
        AnalysisDef::Zebra(d) => {
            follow_bodies(&mut d.bodies, change);
            follow_faces(&mut d.faces, change);
        }
        AnalysisDef::Curvature(d) => {
            follow_bodies(&mut d.bodies, change);
            follow_faces(&mut d.faces, change);
        }
        AnalysisDef::Isocurve(d) => {
            follow_bodies(&mut d.bodies, change);
            follow_faces(&mut d.faces, change);
        }
        AnalysisDef::Environment(d) => {
            follow_bodies(&mut d.bodies, change);
            follow_faces(&mut d.faces, change);
        }
        AnalysisDef::Accessibility(d) => {
            follow_bodies(&mut d.bodies, change);
            if let Some(obstacles) = &mut d.obstacles {
                change.obstacles(obstacles);
            }
        }
        AnalysisDef::Interference(d) => {
            change.checked(&mut d.bodies);
            if let Some(motion) = &mut d.motion {
                change.motion(motion);
            }
        }
        AnalysisDef::Thickness(d) => follow_bodies(&mut d.bodies, change),
        AnalysisDef::Symmetry(d) => follow_bodies(&mut d.bodies, change),
        AnalysisDef::SurfaceType(d) => {
            follow_bodies(&mut d.bodies, change);
            follow_faces(&mut d.faces, change);
        }
        AnalysisDef::ToleranceStack(d) => {
            for pick in d.picks_mut() {
                change.pick(pick);
            }
        }
    }
    for mut reference in def.placed_geometry_mut() {
        change.reference(&mut reference);
    }
}

impl About {
    /// The body, sketch or construction geometry a pick names; None for an
    /// occurrence alone and an origin datum.
    pub(super) fn pick(pick: &MeasurePick) -> Option<Self> {
        // A mount frame is a datum named after its feature (`F7:mount(…)`).
        let datum = || {
            let name = pick.datum.as_deref()?;
            name.split(':').next()?.parse::<FeatureUid>().ok()
        };
        pick.body
            .map(Self::Body)
            .or_else(|| pick.sketch.or_else(datum).map(Self::Feature))
    }
}

/// Features and bodies that went into another component, with the names they
/// had (mitcad#6520): what names one of them at a path of the source has the
/// path `to` gives for it. What names one without a path stays as it is: its
/// only placement, or each of them.
pub(super) struct MovedAnalysis<'a> {
    pub(super) features: &'a BTreeSet<FeatureUid>,
    pub(super) bodies: &'a [BodyUid],
    pub(super) to: &'a dyn Fn(&OccurrencePath) -> Option<OccurrencePath>,
}

impl MovedAnalysis<'_> {
    pub(super) fn moves(&self, about: Option<About>) -> bool {
        about.is_some_and(|about| about.is_among(self.features, self.bodies))
    }

    fn follow(&self, about: Option<About>, path: Option<&mut OccurrencePath>) {
        if self.moves(about)
            && let Some(path) = path
            && let Some(new) = (self.to)(path)
        {
            *path = new;
        }
    }
}

impl AnalysisChange for MovedAnalysis<'_> {
    fn reference(&self, reference: &mut PlacedReference<'_>) {
        self.follow(reference.about(), reference.occurrence_mut());
    }

    // (The body has its name still, and its placements in the design.)
    fn analysed<T: Serialize + DeserializeOwned>(&self, _: BodyUid, _: &mut T) {}

    fn pick(&self, pick: &mut MeasurePick) {
        self.follow(About::pick(pick), pick.occurrence.as_mut());
    }

    fn obstacles(&self, obstacles: &mut Vec<MeasurePick>) {
        for pick in obstacles {
            self.pick(pick);
        }
    }

    fn checked(&self, bodies: &mut Vec<InterferenceBody>) {
        for checked in bodies {
            let about = Some(About::Body(checked.body));
            self.follow(about, checked.occurrence.as_mut());
        }
    }
}

/// Bodies, faces and paths renamed ([`super::Follow::Renamed`]).
pub(super) struct RenamedAnalysis<'a> {
    pub(super) rename: &'a dyn Fn(&mut Value) -> bool,
    pub(super) standing: &'a Standing,
    /// Whether the first body is still placed somewhere now that the second
    /// has taken its place elsewhere.
    pub(super) stays: &'a dyn Fn(BodyUid, BodyUid) -> bool,
}

impl RenamedAnalysis<'_> {
    /// Items that stand for every placement of the body `every` gives: one
    /// whose body stays placed elsewhere too stays beside its new name. An
    /// item is listed once.
    fn each<T: Clone + PartialEq + Serialize + DeserializeOwned>(
        &self,
        items: &mut Vec<T>,
        every: fn(&T) -> Option<BodyUid>,
    ) {
        let mut followed = Vec::with_capacity(items.len());
        for item in std::mem::take(items) {
            let mut new = item.clone();
            renamed(&mut new, self.rename);
            if let (Some(old), Some(taken)) = (every(&item), every(&new))
                && old != taken
                && (self.stays)(old, taken)
                && !followed.contains(&item)
            {
                followed.push(item);
            }
            if !followed.contains(&new) {
                followed.push(new);
            }
        }
        *items = followed;
    }
}

impl AnalysisChange for RenamedAnalysis<'_> {
    fn reference(&self, reference: &mut PlacedReference<'_>) {
        rename_reference(reference, self.rename);
    }

    fn analysed<T: Serialize + DeserializeOwned>(&self, body: BodyUid, item: &mut T) {
        match self.standing.analysed_at(body) {
            Some(path) => {
                let mut path = OccurrencePath(path.to_vec());
                renamed_at(item, &mut path, self.rename);
            }
            None => {
                renamed(item, self.rename);
            }
        }
    }

    fn pick(&self, pick: &mut MeasurePick) {
        renamed(pick, self.rename);
    }

    fn obstacles(&self, obstacles: &mut Vec<MeasurePick>) {
        self.each(obstacles, |pick| {
            pick.body.filter(|_| pick.occurrence.is_none())
        });
    }

    fn checked(&self, bodies: &mut Vec<InterferenceBody>) {
        self.each(bodies, |checked| {
            checked.occurrence.is_none().then_some(checked.body)
        });
    }

    fn motion(&self, motion: &mut CheckedMotion) {
        // (A study's name is no name of the design's items.)
        if let CheckedMotion::Joint(joint) = motion {
            renamed(joint, self.rename);
        }
    }
}
