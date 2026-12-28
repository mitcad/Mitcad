// SPDX-License-Identifier: MIT
//! The planes of images, what the direction of gravity was taken from, the
//! CAM setups' work zeros and axes (mitcad#6669), the directions and axes
//! of their toolpath patterns (mitcad#7227) and the single points of
//! their operations (mitcad#6681: holes, entry, predrill and tab positions,
//! a round finishing's center, where a typed text is), when they are on a
//! sketch or construction geometry of a part that a component takes in.
//! The feature goes with the part, or stays in the design for the part's
//! other placements; either way nothing is at the placement it was picked
//! at any more, so the pick becomes fixed geometry where it was, in the
//! coordinates of the component's occurrence it was in.
//!
//! On a nest's sheet a point goes with the copies of the bodies of its
//! component. A fixed point does not tell that component, and the
//! component above holds the bodies of its other parts too, so the point
//! keeps the bodies its part gave (`copies_of`).
//!
//! What is picked on bodies is renamed with them, and origins are fixed in
//! [`DocState::take_in`]. The outlines of the CAM's operations are not
//! here: an outline is no fixed geometry.

use std::collections::BTreeSet;

use super::{TakenBody, TakenIn};
use crate::assembly::inverse;
use crate::cam::WcsOrigin;
use crate::document::{DocState, Document};
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::placed_references::{About, PlacedReference};
use crate::transform::Transform;

/// A pick on a feature, and where it is.
pub(super) struct Pick {
    feature: FeatureUid,
    geometry: GeomRef,
    /// It as fixed geometry in the coordinates of its component, the kind
    /// its reader takes it as.
    fixed: GeomRef,
    /// The occurrence it is read in from now on, and the place of its
    /// component there.
    above: Vec<OccurrenceUid>,
    place: Transform,
    /// Where it was below the component; empty in the component itself.
    below: Vec<OccurrenceUid>,
    /// Whether the placement it was picked at goes. (Else only its feature
    /// may.)
    goes: bool,
}

impl<K: Kernel> Document<K> {
    /// The picks as they are now, in the order of [`DocState::picks_mut`];
    /// None for one that is not on a feature or is not found.
    pub(super) fn picks_beside(&self, taken: &TakenIn) -> Vec<Option<Pick>> {
        let state = &self.state;
        let pick = |geometry: &GeomRef,
                    path: Option<Vec<OccurrenceUid>>,
                    fixed: &dyn Fn(&GeomRef) -> Option<GeomRef>| {
            let Some(About::Feature(feature)) = About::geometry(geometry) else {
                return None;
            };
            let (path, fixed) = (path?, fixed(geometry)?);
            let led = taken
                .split(&path)
                .map(|(above, below, _)| (above.to_vec(), below.to_vec()));
            let goes = led.is_some();
            let (above, below, place) = match led {
                Some((above, below)) => {
                    let into = inverse(&self.path_transform(&above));
                    let place = into.after(&self.path_transform(&path));
                    (above, below, place)
                }
                None => (path, Vec::new(), Transform::IDENTITY),
            };
            Some(Pick {
                feature,
                geometry: geometry.clone(),
                fixed,
                above,
                place,
                below,
                goes,
            })
        };
        let plane = |geometry: &GeomRef| self.fixed_geometry(geometry);
        let axis = |geometry: &GeomRef| {
            let axis = self.resolve_axis(geometry).ok()?;
            Some(GeomRef::FixedAxis {
                origin: axis.origin,
                direction: axis.direction,
            })
        };
        let point = |geometry: &GeomRef| self.resolve_point(geometry).ok().map(GeomRef::FixedPoint);
        let mut picks = Vec::new();
        for image in &state.image_references {
            let path = self.analysis_plane_occurrence(&image.plane, image.occurrence.as_ref());
            picks.push(pick(&image.plane, path.ok().map(|path| path.0), &plane));
        }
        if let Some(source) = state.gravity.as_ref().and_then(|g| g.source.as_ref()) {
            let read = self.gravity_direction_of(source).is_ok();
            let path = read.then(|| source.occurrence.0.clone());
            picks.push(pick(&source.geometry, path, &plane));
        }
        for setup in &state.cam.setups {
            let wcs = &setup.wcs;
            if let WcsOrigin::Point { at, occurrence } = &wcs.origin {
                // (A line's or an axis's own point, a plane's origin.)
                picks.push(pick(
                    at,
                    self.cam_pick_path(at, occurrence),
                    &|g: &GeomRef| point(g).or_else(|| plane(g)),
                ));
            }
            for (across, occurrence) in [(&wcs.x, &wcs.x_occurrence), (&wcs.y, &wcs.y_occurrence)] {
                if let Some(at) = across {
                    picks.push(pick(at, self.cam_pick_path(at, occurrence), &axis));
                }
            }
            let on_lathe = self.cam_on_lathe(setup);
            if let Some(at) = &wcs.z {
                // A lathe's spindle turns about an axis first, a mill's Z
                // is a plane's normal first.
                picks.push(pick(
                    at,
                    self.cam_pick_path(at, &wcs.z_occurrence),
                    &|g: &GeomRef| {
                        let first = if on_lathe { axis(g) } else { None };
                        first.or_else(|| plane(g))
                    },
                ));
            }
            for pattern in &setup.patterns {
                for p in pattern.kind.picks() {
                    // An axis, else the point it goes through; a direction
                    // along an axis, else a plane's normal.
                    let read =
                        |g: &GeomRef| axis(g).or_else(|| if p.axis { point(g) } else { plane(g) });
                    picks.push(pick(p.at, self.cam_pick_path(p.at, p.occurrence), &read));
                }
            }
            // A point, or an axis's own, as they are read. A lathe's live
            // tool drills along the axis it is given.
            let hole = |g: &GeomRef| {
                let along = if on_lathe { axis(g) } else { None };
                along.or_else(|| point(g)).or_else(|| {
                    let axis = self.resolve_axis(g).ok()?;
                    Some(GeomRef::FixedPoint(axis.origin))
                })
            };
            let mut operations = setup.operations.clone();
            for operation in &mut operations {
                for reference in operation.points_mut() {
                    picks.push(match (reference.picked(), reference.occurrence()) {
                        (Some(at), Some(occurrence)) => {
                            pick(at, self.cam_pick_path(at, occurrence), &hole)
                        }
                        _ => None,
                    });
                }
            }
        }
        picks
    }
}

impl DocState {
    /// The planes of the images, gravity's source, and each setup's work
    /// zero and axes with its patterns' and operations' picks, in the order of
    /// [`Document::picks_beside`].
    fn picks_mut(&mut self) -> Vec<PlacedReference<'_>> {
        let mut picks: Vec<PlacedReference<'_>> = self
            .image_references
            .iter_mut()
            .map(|image| PlacedReference::chosen(&mut image.plane, &mut image.occurrence))
            .collect();
        if let Some(source) = self.gravity.as_mut().and_then(|g| g.source.as_mut()) {
            picks.push(PlacedReference::geometry(
                &mut source.geometry,
                &mut source.occurrence,
            ));
        }
        for setup in &mut self.cam.setups {
            picks.extend(setup.wcs.placed_references_mut());
            for pattern in &mut setup.patterns {
                picks.extend(pattern.kind.placed_references_mut());
            }
            for operation in &mut setup.operations {
                picks.extend(operation.points_mut());
            }
        }
        picks
    }

    /// Fixes the picks whose placement or feature is gone where they were.
    pub(super) fn take_in_picks(&mut self, taken: &TakenIn, bodies: &[TakenBody]) {
        let present: BTreeSet<FeatureUid> = self.features.iter().map(|f| f.uid).collect();
        for (mut reference, pick) in self.picks_mut().into_iter().zip(&taken.picks) {
            let Some(pick) = pick else {
                continue;
            };
            if (!pick.goes && present.contains(&pick.feature))
                || reference.picked() != Some(&pick.geometry)
            {
                continue;
            }
            if !reference.freeze(&pick.fixed, &pick.place) {
                continue;
            }
            if !(pick.above.is_empty() && reference.occurrence().is_none()) {
                reference.set_occurrence(OccurrencePath(pick.above.clone()));
            }
            if let Some(copies_of) = reference.copies_of_mut() {
                *copies_of = taken.gave(&pick.below, bodies, &present);
            }
        }
    }
}

impl TakenIn {
    /// The bodies the component that was at `below` has now.
    fn gave(
        &self,
        below: &[OccurrenceUid],
        bodies: &[TakenBody],
        present: &BTreeSet<FeatureUid>,
    ) -> Vec<BodyUid> {
        let made = bodies.iter().filter(|taken| taken.below == below);
        let mut gave: Vec<BodyUid> = made.map(|taken| taken.body).collect();
        if below.is_empty() {
            // Its own that stay as they are.
            let stay = self.own.iter().filter(|b| present.contains(&b.feature));
            gave.extend(stay);
        }
        gave
    }

    /// What the bodies `was` of the component that was at `below` are now
    /// (mitcad#6681): a point fixed there before goes with them.
    pub(super) fn copies_now(
        &self,
        below: &[OccurrenceUid],
        was: &[BodyUid],
        bodies: &[TakenBody],
    ) -> Vec<BodyUid> {
        let mut now = Vec::with_capacity(was.len());
        for body in was {
            let made = bodies
                .iter()
                .filter(|taken| taken.below == below && taken.sources.contains(body));
            for taken in made {
                if !now.contains(&taken.body) {
                    now.push(taken.body);
                }
            }
        }
        now
    }
}
