// SPDX-License-Identifier: MIT
//! Occurrences whose bodies become bodies of the component they are placed
//! in (mitcad#6508): Save Component as Design with Replace, where the
//! component becomes a link that holds every body it showed, and Discard
//! History with Flatten. The occurrences go, so what is kept beside the
//! timeline about a body at a path into one is about the component's new
//! body from then on, and the component's coordinates are its own.
//!
//! Renaming the references ([`super::Follow::Renamed`]) shortens such a path
//! to the component's. That alone would change what these items mean, so
//! [`DocState::take_in`] rewrites them first:
//!
//! - an origin datum or fixed geometry at the path (an image's plane,
//!   gravity's, a work axis) becomes the fixed geometry where it was;
//! - an image's plane, gravity's, a CAM setup's work zero and axes and the
//!   single points of its operations (mitcad#6681) on a sketch or
//!   construction geometry become fixed geometry too, when the feature goes
//!   or the placement they were picked at does (mitcad#6669,
//!   `taken_in/picks.rs`);
//! - a measured mass keeps its center and inertia where they were. One of
//!   an occurrence is that of the one body it gave the component; the
//!   component has nothing that stands for several bodies of it, nor for
//!   one of several that became one body, so such an override goes with
//!   its occurrence. One of a component's definition is that of the one
//!   body each of its occurrences gave;
//! - a hatch choice of an occurrence becomes one of each body it gave, and
//!   one of each occurrence placed in it that stays (mitcad#6651);
//! - surface and mesh bodies View › Show hides in an occurrence stay
//!   hidden at the component when all of its bodies of that kind were,
//!   and never take the component's others along; what it hides in an
//!   occurrence placed there that stays, it hides in that one (mitcad#6654);
//! - a part's copies on a nest's sheets keep where they came from;
//! - an occurrence that is isolated, or picked whole for an analysis, is
//!   the bodies it gave from now on, and those placed in it that stay
//!   (mitcad#6512);
//! - a step of an explode view of the component that moved the occurrence
//!   moves its bodies. In a view of an assembly above, a step that moved
//!   everything in the component moves its occurrence, and one that moved
//!   only some of it the bodies those parts gave, at that occurrence
//!   (mitcad#6653). A turn about the middle of what a step moves stays
//!   about the same line ([`Document::hold_turns`]);
//! - in a Display State each new body is lit when what it is made of was
//!   shown there: its own light bulb, those of the occurrences above it
//!   and the Bodies folder it was in;
//! - the display shows each new body when what it is made of was shown
//!   (mitcad#6520): one of a part whose own Bodies folder is closed gets its
//!   light bulb turned off, and the component's closed folder opens for the
//!   bodies shown before, its own turned off one by one;
//! - an occurrence that is unselectable is the bodies it gave, and those
//!   placed in it that stay; the eye of its Origin folder goes with it
//!   (mitcad#6520);
//! - what an analysis, an explode view or a study takes a plane, an axis or a
//!   direction from, when it is a sketch line or construction geometry that
//!   goes with the component's features, is fixed where it was, and so is a
//!   study's coordinate system. So is one read at a placement that goes when
//!   its part is placed elsewhere too and keeps the feature (mitcad#6659);
//! - a study's load on an area of a sketch that goes keeps the outline the
//!   sketch's profiles had, where it was (mitcad#6653).

use std::collections::{BTreeMap, BTreeSet};

use super::display::{Isolated, path_uids};
use super::follow_studies::{load_geometry_mut, support_geometry_mut};
use super::kept_placements::StandIns;
use super::{
    Analysis, AnalysisDef, DocState, Document, HiddenKinds, MassTarget, MeasurePick, ModelError,
    SavedDisplay, Unselectable, invalid,
};
use crate::assembly::{Assembly, inverse};
use crate::datum::Vec3;
use crate::drawing::hatch_def::{HatchChoice, body_hatch, occurrence_hatch};
use crate::drawing::shared::Shared;
use crate::exchange::BodyKind;
use crate::explode::{ExplodeAxis, ExplodeStep, ExplodeView, ExplodedBody};
use crate::features::OccurrencePath;
use crate::features::geom_ref::GeomRef;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::placed_references::{About, PlacedReference};
use crate::simulation::conditions::{AreaOutline, StudyArea};
use crate::simulation::{SimulationStudy, StudyFrame, load_in_design, support_in_design};
use crate::topo::RegionKey;
use crate::transform::Transform;

/// Images, gravity and the CAM's work zeros, axes and points on sketches and
/// construction geometry (mitcad#6669, mitcad#6681).
mod picks;

/// A new body of the component.
#[doc(hidden)]
pub struct TakenBody {
    /// The occurrences below the component that placed what it is made of;
    /// empty for the component's own body.
    pub below: Vec<OccurrenceUid>,
    /// The bodies it is made of.
    pub sources: Vec<BodyUid>,
    pub body: BodyUid,
}

/// The occurrences a component takes in, worked out before the change
/// ([`Document::taken_in`]).
#[doc(hidden)]
pub struct TakenIn {
    /// The assembly before the change.
    assembly: Assembly,
    component: ComponentUid,
    /// Its own bodies. Those of a base feature stay as they are (Discard
    /// History) and are no [`TakenBody`].
    own: Vec<BodyUid>,
    /// The occurrences that go, by their paths from the component, each
    /// with its place in the component's coordinates.
    places: BTreeMap<Vec<OccurrenceUid>, Transform>,
    /// Where those that stay placed were (Flatten's linked components), by
    /// their paths from the component.
    stay: Vec<Vec<OccurrenceUid>>,
    /// The occurrences that stand for those in the component afterwards
    /// (mitcad#6654), set once they are placed.
    pub stand_ins: StandIns,
    /// The kinds of the bodies the component shows after the change, by
    /// where they were below it; empty while View › Show hides nothing in
    /// an occurrence.
    kinds: Vec<(Vec<OccurrenceUid>, BodyKind)>,
    /// Where the component was placed first, in the design.
    stands: Transform,
    /// The sketch lines and construction geometry of the features that may
    /// go, or a placement of them, which something beside the timeline takes
    /// a direction from.
    fixed: Vec<Fixed>,
    /// The studies' coordinate systems in the component.
    frames: Vec<Framed>,
    /// The images' planes, gravity's source, the work zeros and axes and
    /// the operations' points.
    picks: Vec<Option<picks::Pick>>,
    /// The sketches' profiles the studies' loads act on.
    areas: Vec<Outlined>,
}

/// Profiles of a sketch, and their outline in its component's coordinates.
struct Outlined {
    sketch: FeatureUid,
    regions: Vec<RegionKey>,
    outline: AreaOutline,
    /// The only placement of that component; None when it has several, one
    /// of which the load has to name.
    stood: Option<Vec<OccurrenceUid>>,
}

/// A step of an explode view that turns what it moves about their middle,
/// and that line in the coordinates of the view's component.
#[doc(hidden)]
pub struct Turning {
    view: String,
    step: usize,
    origin: Vec3,
    direction: Vec3,
}

/// Geometry of a feature, and where it is.
struct Fixed {
    geometry: GeomRef,
    /// It as fixed geometry in the coordinates of its component.
    fixed: GeomRef,
    /// The first placement of that component.
    stood: Vec<OccurrenceUid>,
}

/// A study's coordinate system, and where it is.
struct Framed {
    frame: StudyFrame,
    /// The component's occurrence it was in, and it in the component's
    /// coordinates.
    above: Vec<OccurrenceUid>,
    place: Transform,
    /// Whether the placement it was read at goes. (Its feature may stay, in
    /// a part placed elsewhere too.)
    goes: bool,
}

/// What an occurrence that goes gave the component.
struct Given {
    /// The component's occurrence it was in.
    above: Vec<OccurrenceUid>,
    bodies: Vec<BodyUid>,
    /// The occurrences below it that stay, placed in the component now.
    stay: Vec<OccurrencePath>,
}

/// The geometry the analyses, the explode views and the studies' supports and
/// loads take planes, axes and directions from, each with the component its
/// path starts in, and whether it is read at the first placement of its
/// component when it has an empty one.
fn directions_beside(
    analyses: &mut [Analysis],
    views: &mut [ExplodeView],
    studies: &mut [SimulationStudy],
    change: &mut dyn FnMut(ComponentUid, bool, &mut PlacedReference<'_>),
) {
    // A study reads only these there (`Document::direction_placement`), and
    // a liquid's surface without a path at its component's only placement,
    // as the analyses do.
    let at_first = |reference: &PlacedReference<'_>| {
        reference.occurrence().is_some()
            && matches!(
                reference.picked(),
                Some(GeomRef::Datum(_) | GeomRef::SketchCurves { .. })
            )
    };
    for analysis in analyses {
        // (A curve whose curvature is shown is no direction.)
        if matches!(analysis.def, AnalysisDef::CurvatureComb(_)) {
            continue;
        }
        for mut reference in analysis.def.placed_geometry_mut() {
            change(ComponentUid::ROOT, false, &mut reference);
        }
    }
    for view in views {
        for step in &mut view.steps {
            for axis in [&mut step.direction, &mut step.axis].into_iter().flatten() {
                if let Some(geometry) = &mut axis.geometry {
                    let mut reference = PlacedReference::geometry(geometry, &mut axis.occurrence);
                    change(view.component, false, &mut reference);
                }
            }
        }
    }
    for study in studies {
        for support in &mut study.supports {
            if let Some(mut reference) = support_geometry_mut(support) {
                let first = at_first(&reference);
                change(ComponentUid::ROOT, first, &mut reference);
            }
        }
        for load in &mut study.loads {
            for mut reference in load_geometry_mut(load) {
                let first = at_first(&reference);
                change(ComponentUid::ROOT, first, &mut reference);
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// A feature's geometry as fixed geometry in its component's
    /// coordinates; None when it has none now.
    fn fixed_geometry(&self, geometry: &GeomRef) -> Option<GeomRef> {
        let plane = || {
            self.resolve_plane(geometry)
                .ok()
                .map(|plane| GeomRef::FixedPlane {
                    origin: plane.origin,
                    normal: plane.normal(),
                    x_axis: Some(plane.x_axis),
                })
        };
        let axis = || {
            self.resolve_axis(geometry)
                .ok()
                .map(|axis| GeomRef::FixedAxis {
                    origin: axis.origin,
                    direction: axis.direction,
                })
        };
        let point = || self.resolve_point(geometry).ok().map(GeomRef::FixedPoint);
        match geometry {
            GeomRef::Datum(_) => plane().or_else(axis).or_else(point),
            GeomRef::Mount { .. } => plane(),
            GeomRef::SketchCurves { .. } | GeomRef::FeatureCurve(_) => axis(),
            GeomRef::SketchPoint { .. } => point(),
            _ => None,
        }
    }

    /// Where the directions and coordinate systems of `inside`, the
    /// components whose features may go, are now.
    fn fix_beside(&self, taken: &mut TakenIn, inside: &BTreeSet<ComponentUid>) {
        let state = &self.state;
        let stood = |feature: FeatureUid| {
            let owner = state.entry(feature)?.component;
            inside
                .contains(&owner)
                .then(|| state.assembly.paths_to(owner).into_iter().next())?
        };
        let mut studies = state.simulation.studies.clone();
        let mut named: Vec<(GeomRef, Vec<OccurrenceUid>)> = Vec::new();
        directions_beside(
            &mut state.analyses.clone(),
            &mut state.explode_views.clone(),
            &mut studies,
            &mut |_, _, reference| {
                if let (Some(About::Feature(feature)), Some(geometry)) =
                    (reference.about(), reference.picked())
                    && !named.iter().any(|(known, _)| known == geometry)
                    && let Some(stood) = stood(feature)
                {
                    named.push((geometry.clone(), stood));
                }
            },
        );
        taken.fixed = named
            .into_iter()
            .filter_map(|(geometry, stood)| {
                Some(Fixed {
                    fixed: self.fixed_geometry(&geometry)?,
                    geometry,
                    stood,
                })
            })
            .collect();
        let areas = studies.iter().flat_map(|study| &study.loads);
        for area in areas.filter_map(|load| load.area.as_ref()) {
            let Some(sketch) = area.sketch.filter(|sketch| stood(*sketch).is_some()) else {
                continue;
            };
            let known = |o: &Outlined| o.sketch == sketch && o.regions == area.regions;
            if taken.areas.iter().any(known) {
                continue;
            }
            let outline = self.area_outline(sketch, &area.regions);
            if let Some(outline) = outline.ok().filter(|outline| outline.check().is_ok()) {
                let owner = state.entry(sketch).map(|entry| entry.component);
                let mut paths = owner.map_or_else(Vec::new, |o| state.assembly.paths_to(o));
                taken.areas.push(Outlined {
                    sketch,
                    regions: area.regions.clone(),
                    outline,
                    stood: paths.pop().filter(|_| paths.is_empty()),
                });
            }
        }
        let framed = studies.iter().flat_map(|study| {
            let supports = study.supports.iter().map(|s| &s.frame);
            supports.chain(study.loads.iter().map(|l| &l.frame))
        });
        for frame in framed.flatten() {
            if taken.frames.iter().any(|known| known.frame == *frame) {
                continue;
            }
            let path = match frame.coordinate_system {
                Some(system) => stood(system),
                None => Some(frame.occurrence.0.clone()),
            };
            let Some(path) = path else {
                continue;
            };
            let led = taken.split(&path).map(|(above, _, _)| above.to_vec());
            let goes = led.is_some();
            let above = match led {
                Some(above) => above,
                None if frame.coordinate_system.is_some() => path,
                None => continue,
            };
            if let Ok(place) = self.simulation_frame(frame) {
                taken.frames.push(Framed {
                    frame: frame.clone(),
                    place: inverse(&self.path_transform(&above)).after(&place),
                    above,
                    goes,
                });
            }
        }
    }

    /// What `component` takes in: every occurrence placed in it, through
    /// any depth, but those of `kept` with what is in them. `shows` tells
    /// whether a body at a path from the component is one of its bodies
    /// afterwards. The places are those of its first placement, whose
    /// bodies it gets.
    #[doc(hidden)]
    pub fn taken_in(
        &self,
        component: ComponentUid,
        kept: &BTreeSet<OccurrenceUid>,
        shows: &dyn Fn(BodyUid, &[OccurrenceUid]) -> bool,
    ) -> Result<TakenIn, ModelError> {
        let state = &self.state;
        let mut taken = TakenIn {
            assembly: state.assembly.clone(),
            component,
            own: self.component_bodies(component),
            places: BTreeMap::new(),
            stay: Vec::new(),
            stand_ins: StandIns::new(),
            kinds: Vec::new(),
            stands: Transform::IDENTITY,
            fixed: Vec::new(),
            frames: Vec::new(),
            picks: Vec::new(),
            areas: Vec::new(),
        };
        if !state.names_occurrences_beside() {
            return Ok(taken);
        }
        let a = &state.assembly;
        let path = crate::links::first_path(a, component, None).map_err(invalid)?;
        taken.stands = self.path_transform(&path);
        let into = inverse(&taken.stands);
        let mut inside = BTreeSet::from([component]);
        let children = a.children_by_parent();
        let mut open = vec![(component, Vec::new())];
        while let Some((parent, above)) = open.pop() {
            if above.len() >= 64 {
                continue;
            }
            for o in children.get(&parent).into_iter().flatten() {
                let mut below = above.clone();
                below.push(o.uid);
                if kept.contains(&o.uid) {
                    taken.stay.push(below);
                    continue;
                }
                let mut full = path.clone();
                full.extend_from_slice(&below);
                taken
                    .places
                    .insert(below.clone(), into.after(&self.path_transform(&full)));
                inside.insert(o.component);
                open.push((o.component, below));
            }
        }
        self.fix_beside(&mut taken, &inside);
        taken.picks = self.picks_beside(&taken);
        let scoped = !state.display.scoped.is_empty()
            || state.display_states.iter().any(|s| !s.scoped.is_empty());
        if scoped {
            taken.kinds = self
                .instances()
                .into_iter()
                .filter_map(|i| {
                    let below = i.path.strip_prefix(path.as_slice())?;
                    let shape = self.body_shape(i.body).filter(|_| shows(i.body, below))?;
                    let kind = self.kernel().body_kind(shape).ok()?;
                    Some((below.to_vec(), kind))
                })
                .collect();
        }
        Ok(taken)
    }

    /// The steps of the explode views that turn parts the component takes in
    /// about the middle of what they move (an axis given as a vector alone),
    /// with that line: other bodies have another middle.
    #[doc(hidden)]
    pub fn turning_taken(&self, taken: &TakenIn) -> Vec<Turning> {
        self.turning(&|step| {
            step.moved_paths()
                .any(|path| taken.split(&path.0).is_some())
        })
    }

    /// The steps `of` takes that turn what they move about its middle, with
    /// that line.
    pub(super) fn turning(&self, of: &dyn Fn(&ExplodeStep) -> bool) -> Vec<Turning> {
        let mut turning = Vec::new();
        for view in &self.state.explode_views {
            let turned = |step: &ExplodeStep| {
                step.axis.as_ref().is_some_and(|axis| axis.vector.is_some()) && of(step)
            };
            if !view.steps.iter().any(turned) {
                continue;
            }
            let shown = self.explode_worked_out(view, None);
            for (step, (kept, now)) in view.steps.iter().zip(&shown.steps).enumerate() {
                if let Some((origin, direction)) = now.axis.filter(|_| turned(kept)) {
                    turning.push(Turning {
                        view: view.name.clone(),
                        step,
                        origin,
                        direction,
                    });
                }
            }
        }
        turning
    }

    /// Keeps `turning` about the lines they turned about
    /// ([`Document::turning`]): one whose middle is elsewhere now gets
    /// the line as its axis. Part of the change's undo step.
    #[doc(hidden)]
    pub fn hold_turns(&mut self, turning: &[Turning]) {
        for was in turning {
            let views = &self.state.explode_views;
            let Some(at) = views.iter().position(|view| view.name == was.view) else {
                continue;
            };
            let shown = self.explode_worked_out(&views[at], None);
            let Some(now) = shown.steps.get(was.step).filter(|s| !s.parts.is_empty()) else {
                continue;
            };
            let stays = |(origin, _): (Vec3, Vec3)| {
                (0..3).all(|i| (origin[i] - was.origin[i]).abs() <= 1e-9)
            };
            if now.axis.is_some_and(stays) {
                continue;
            }
            self.state.explode_views[at].steps[was.step].axis = Some(ExplodeAxis {
                vector: None,
                occurrence: OccurrencePath::default(),
                geometry: Some(GeomRef::FixedAxis {
                    origin: was.origin,
                    direction: was.direction,
                }),
                flip: false,
            });
        }
    }
}

impl TakenIn {
    /// The occurrence that stands for the one that stays, at `stay` below
    /// the component.
    fn stand_in(&self, stay: &[OccurrenceUid]) -> Option<OccurrenceUid> {
        self.stand_ins.get(stay).or(stay.last()).copied()
    }

    /// Where an occurrence that stays, at `stay` below the component, is
    /// placed now: in the component itself.
    fn kept_at(&self, above: &[OccurrenceUid], stay: &[OccurrenceUid]) -> Option<OccurrencePath> {
        let mut path = above.to_vec();
        path.push(self.stand_in(stay)?);
        Some(OccurrencePath(path))
    }

    /// Where the occurrence a path leads to is placed now, when it is one
    /// that stays.
    fn stays_at(&self, path: &[OccurrenceUid]) -> Option<OccurrencePath> {
        let (above, below) = self.parts(path)?;
        let stay = self.stay.iter().find(|stay| *stay == below)?;
        self.kept_at(above, stay)
    }

    /// A path through the component: its part down to it (none for a path
    /// from the component itself) and the rest.
    fn parts<'p>(
        &self,
        path: &'p [OccurrenceUid],
    ) -> Option<(&'p [OccurrenceUid], &'p [OccurrenceUid])> {
        let placed = |o: &OccurrenceUid| self.assembly.occurrence(*o);
        let at = path
            .iter()
            .position(|o| placed(o).is_some_and(|o| o.component == self.component));
        let at = match at {
            Some(at) => at + 1,
            None if placed(path.first()?)?.parent == self.component => 0,
            None => return None,
        };
        Some(path.split_at(at))
    }

    /// A path into an occurrence that goes: its [`TakenIn::parts`], and
    /// where that places what it leads to in the component.
    fn split<'p>(
        &self,
        path: &'p [OccurrenceUid],
    ) -> Option<(&'p [OccurrenceUid], &'p [OccurrenceUid], &Transform)> {
        let (above, below) = self.parts(path)?;
        Some((above, below, self.places.get(below)?))
    }

    /// What the occurrence a path leads to gave, when it goes.
    fn given(&self, path: &[OccurrenceUid], bodies: &[TakenBody]) -> Option<Given> {
        let (above, below, _) = self.split(path)?;
        let stay = self.stay.iter().filter(|stay| stay.starts_with(below));
        Some(Given {
            above: above.to_vec(),
            bodies: bodies
                .iter()
                .filter(|taken| taken.below.starts_with(below))
                .map(|taken| taken.body)
                .collect(),
            stay: stay.filter_map(|stay| self.kept_at(above, stay)).collect(),
        })
    }

    /// Geometry with its path from `from`: an origin or fixed geometry of an
    /// occurrence that goes, or geometry of a feature that is gone (not
    /// `present`) or was read at an occurrence that goes, fixed where it was.
    /// `first` as in [`directions_beside`].
    fn direction(
        &self,
        from: ComponentUid,
        first: bool,
        reference: &mut PlacedReference<'_>,
        present: &BTreeSet<FeatureUid>,
    ) {
        let (known, stays) = match reference.about() {
            None => (None, false),
            // (Bodies are renamed with their paths.)
            Some(About::Body(_)) => return,
            Some(About::Feature(feature)) => {
                let known = reference
                    .picked()
                    .and_then(|geometry| self.fixed.iter().find(|f| f.geometry == *geometry));
                if known.is_none() {
                    return;
                }
                (known, present.contains(&feature))
            }
        };
        let path = match (reference.occurrence(), known) {
            (Some(path), _) if !path.is_empty() => path.0.clone(),
            // Without a path, what stays is read as before, unless the first
            // placement it was read at goes.
            (_, Some(known)) if stays => {
                if !first {
                    return;
                }
                known.stood.clone()
            }
            // (A view's own component is where its paths start.)
            (_, Some(known)) if from.is_root() => known.stood.clone(),
            _ => Vec::new(),
        };
        let led = self
            .split(&path)
            .map(|(above, _, place)| (above.to_vec(), *place));
        let (above, place) = match (led, known) {
            (Some(led), _) => led,
            (None, Some(_)) if !stays => (path, Transform::IDENTITY),
            (None, _) => return,
        };
        let place = if reference.keeps_place() {
            place
        } else {
            self.stands.after(&place)
        };
        let fixed = match known {
            Some(known) => reference.freeze(&known.fixed, &place),
            None => reference.fix(&place),
        };
        if fixed && !(above.is_empty() && reference.occurrence().is_none()) {
            reference.set_occurrence(OccurrencePath(above));
        }
    }

    /// Where a study's coordinate system was that goes, or was read at a
    /// placement that goes.
    fn framed(
        &self,
        frame: Option<&StudyFrame>,
        present: &BTreeSet<FeatureUid>,
    ) -> Option<&Framed> {
        let frame = frame?;
        let known = self.frames.iter().find(|known| known.frame == *frame)?;
        let stays = frame
            .coordinate_system
            .is_some_and(|f| present.contains(&f));
        (known.goes || !stays).then_some(known)
    }

    /// A load's area of a sketch that goes, or that its path leads to in an
    /// occurrence that goes, as the outline the sketch had.
    fn area(&self, area: &mut StudyArea, present: &BTreeSet<FeatureUid>) {
        let led = self.split(&area.occurrence.0);
        if let Some(outline) = &mut area.outline {
            if let Some((above, _, place)) = led {
                *outline = outline.placed(place);
                area.occurrence = OccurrencePath(above.to_vec());
            }
            return;
        }
        let Some(sketch) = area.sketch else {
            return;
        };
        if led.is_none() && present.contains(&sketch) {
            return;
        }
        let known = |o: &&Outlined| o.sketch == sketch && o.regions == area.regions;
        let Some(known) = self.areas.iter().find(known) else {
            return;
        };
        let path = if area.occurrence.is_empty() {
            let Some(stood) = &known.stood else {
                return;
            };
            stood.clone()
        } else {
            area.occurrence.0.clone()
        };
        let (above, place) = match self.split(&path) {
            Some((above, _, place)) => (above.to_vec(), *place),
            None => (path, Transform::IDENTITY),
        };
        *area = StudyArea {
            sketch: None,
            regions: Vec::new(),
            outline: Some(known.outline.placed(&place)),
            occurrence: OccurrencePath(above),
            applied: None,
        };
    }

    /// What the view is isolated to.
    fn isolated(&self, items: &mut Vec<Isolated>, bodies: &[TakenBody]) {
        let given = |item: &Isolated| {
            if item.body.is_some() {
                return None;
            }
            self.given(&path_uids(&item.occurrence).ok()?, bodies)
        };
        if !items.iter().any(|item| given(item).is_some()) {
            return;
        }
        let mut now = Vec::with_capacity(items.len());
        for item in std::mem::take(items) {
            let Some(given) = given(&item) else {
                now.push(item);
                continue;
            };
            let occurrence = OccurrencePath(given.above).to_string();
            now.extend(given.bodies.iter().map(|body| Isolated {
                body: Some(*body),
                occurrence: occurrence.clone(),
            }));
            now.extend(given.stay.iter().map(|path| Isolated {
                body: None,
                occurrence: path.to_string(),
            }));
        }
        // In the order Isolate keeps them.
        now.sort();
        now.dedup();
        *items = now;
    }

    /// What the view does not pick (mitcad#6520). (An entry of a body in an
    /// occurrence is renamed with its path.)
    fn unselectable(&self, items: &mut BTreeSet<Unselectable>, bodies: &[TakenBody]) {
        let given = |item: &Unselectable| {
            let path = item.path().filter(|_| item.is_occurrence())?;
            self.given(&path.0, bodies)
        };
        *items = std::mem::take(items)
            .into_iter()
            .flat_map(|item| {
                let Some(given) = given(&item) else {
                    return vec![item];
                };
                let occurrence = OccurrencePath(given.above).to_string();
                let bodies = given.bodies.iter().map(|body| Unselectable {
                    body: Some(*body),
                    sketch: None,
                    occurrence: occurrence.clone(),
                });
                let stay = given.stay.iter().map(|path| Unselectable {
                    body: None,
                    sketch: None,
                    occurrence: path.to_string(),
                });
                bodies.chain(stay).collect()
            })
            .collect();
    }

    /// The light bulbs of the display (mitcad#6520), whose bodies have the
    /// ones they had already: what a closed Bodies folder of a part hid is
    /// hidden by them now, and the component's closed folder does not hide
    /// the bodies its parts showed.
    fn folders(&self, state: &mut DocState, bodies: &[TakenBody]) {
        let closed: BTreeSet<ComponentUid> = state
            .display
            .folders
            .iter()
            .filter(|(_, folders)| folders.bodies)
            .map(|(component, _)| *component)
            .collect();
        if closed.is_empty() {
            return;
        }
        let in_closed = |taken: &TakenBody| {
            let part = taken.below.last();
            part.and_then(|o| self.assembly.occurrence(*o))
                .is_some_and(|o| closed.contains(&o.component))
        };
        let lit = |body: &BodyUid| state.body_attributes.get(body).is_none_or(|a| a.visible);
        let opens = closed.contains(&self.component)
            && bodies
                .iter()
                .any(|taken| !taken.below.is_empty() && !in_closed(taken) && lit(&taken.body));
        let dark = bodies.iter().filter(|taken| {
            if taken.below.is_empty() {
                opens
            } else {
                in_closed(taken)
            }
        });
        let mut dark: Vec<BodyUid> = dark.map(|taken| taken.body).collect();
        if opens {
            let stays = |body: &&BodyUid| state.entry(body.feature).is_some();
            dark.extend(self.own.iter().filter(stays));
        }
        for body in dark {
            let attributes = state.body_attributes.entry(body).or_default();
            attributes.visible = false;
            // As when its light bulb is clicked.
            attributes.visible_when = None;
        }
        if opens && let Some(folders) = state.display.folders.get_mut(&self.component) {
            folders.bodies = false;
            if folders.is_default() {
                state.display.folders.remove(&self.component);
            }
        }
    }

    /// An analysis's picks, an occurrence alone standing for its bodies.
    fn picks(&self, picks: &mut Vec<MeasurePick>, bodies: &[TakenBody]) {
        let mut now: Vec<MeasurePick> = Vec::with_capacity(picks.len());
        for pick in picks.iter() {
            let whole = pick.body.is_none() && pick.datum.is_none() && pick.sketch.is_none();
            let given = pick
                .occurrence
                .as_ref()
                .filter(|_| whole)
                .and_then(|path| self.given(&path.0, bodies));
            let Some(given) = given else {
                now.push(pick.clone());
                continue;
            };
            let above = (!given.above.is_empty()).then(|| OccurrencePath(given.above.clone()));
            let bodies = given.bodies.iter().map(|body| MeasurePick {
                body: Some(*body),
                occurrence: above.clone(),
                ..MeasurePick::default()
            });
            let stay = given.stay.iter().map(|path| MeasurePick {
                occurrence: Some(path.clone()),
                ..MeasurePick::default()
            });
            for pick in bodies.chain(stay) {
                if !now.contains(&pick) {
                    now.push(pick);
                }
            }
        }
        // (An empty side is no analysis: it says then what it misses.)
        if !now.is_empty() {
            *picks = now;
        }
    }

    /// What a step of an explode view moves.
    fn step(&self, step: &mut ExplodeStep, bodies: &[TakenBody]) {
        let mut occurrences = Vec::with_capacity(step.occurrences.len());
        let mut moved: BTreeMap<Vec<OccurrenceUid>, BTreeSet<BodyUid>> = BTreeMap::new();
        for path in std::mem::take(&mut step.occurrences) {
            match self.given(&path.0, bodies) {
                Some(given) => {
                    occurrences.extend(given.stay);
                    moved.entry(given.above).or_default().extend(given.bodies);
                }
                None => occurrences.push(self.stays_at(&path.0).unwrap_or(path)),
            }
        }
        // Bodies it moved in an occurrence that goes: those made of them.
        // (One made of others too would take those along.)
        let into = |placed: &ExplodedBody| self.split(&placed.occurrence.0).is_some();
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut step.placed_bodies)
            .into_iter()
            .partition(into);
        step.placed_bodies = kept;
        for placed in &gone {
            let Some((above, below, _)) = self.split(&placed.occurrence.0) else {
                continue;
            };
            let beside: Vec<BodyUid> = gone
                .iter()
                .filter(|other| other.occurrence == placed.occurrence)
                .map(|other| other.body)
                .collect();
            let made = bodies.iter().filter(|taken| {
                taken.below == below
                    && taken.sources.contains(&placed.body)
                    && taken.sources.iter().all(|source| beside.contains(source))
            });
            moved
                .entry(above.to_vec())
                .or_default()
                .extend(made.map(|taken| taken.body));
        }
        for (above, moved) in moved {
            if above.is_empty() {
                for body in moved {
                    step.add_body(body, &above);
                }
                continue;
            }
            // Everything the component holds moved: it does.
            let stay: Vec<OccurrencePath> = self
                .stay
                .iter()
                .filter_map(|stay| self.kept_at(&above, stay))
                .collect();
            if !bodies.is_empty()
                && bodies.iter().all(|taken| moved.contains(&taken.body))
                && stay.iter().all(|path| occurrences.contains(path))
            {
                occurrences.retain(|path| !stay.contains(path));
                occurrences.push(OccurrencePath(above));
                continue;
            }
            for body in moved {
                step.add_body(body, &above);
            }
        }
        for path in occurrences {
            if !step.occurrences.contains(&path) {
                step.occurrences.push(path);
            }
        }
    }

    /// The light bulbs of a Display State.
    fn bulbs(
        &self,
        saved: &mut SavedDisplay,
        bodies: &[TakenBody],
        present: &BTreeSet<FeatureUid>,
    ) {
        let hides = |component: ComponentUid| {
            saved
                .folders
                .get(&component)
                .is_some_and(|folders| folders.bodies)
        };
        // Its closed Bodies folder would hide what was not in it: its own
        // bodies are hidden one by one instead.
        let opened = hides(self.component) && bodies.iter().any(|taken| !taken.below.is_empty());
        let off = |o: &OccurrenceUid| saved.occurrences.get(o) == Some(&false);
        let lit: Vec<(BodyUid, bool)> = bodies
            .iter()
            .filter_map(|taken| {
                let placed = taken
                    .below
                    .last()
                    .and_then(|o| self.assembly.occurrence(*o));
                let dark =
                    placed.map_or(opened, |o| hides(o.component)) || taken.below.iter().any(off);
                let known = |body: &BodyUid| saved.bodies.contains_key(body);
                let shown = |body: &BodyUid| saved.bodies.get(body) != Some(&false);
                (dark || taken.sources.iter().any(known))
                    .then(|| (taken.body, !dark && taken.sources.iter().any(shown)))
            })
            .collect();
        let dark: Vec<OccurrenceUid> = self
            .stay
            .iter()
            .filter_map(|stay| {
                let (_, over) = stay.split_last()?;
                over.iter().any(off).then(|| self.stand_in(stay))?
            })
            .collect();
        for taken in bodies {
            for body in &taken.sources {
                if !present.contains(&body.feature) {
                    saved.bodies.remove(body);
                }
            }
        }
        if opened {
            let stay = self.own.iter().filter(|b| present.contains(&b.feature));
            saved.bodies.extend(stay.map(|body| (*body, false)));
        }
        saved.bodies.extend(lit);
        saved
            .occurrences
            .extend(dark.into_iter().map(|o| (o, false)));
        if opened && let Some(folders) = saved.folders.get_mut(&self.component) {
            folders.bodies = false;
            if folders.is_default() {
                saved.folders.remove(&self.component);
            }
        }
    }

    /// The hatch choices of a sheet; whether any led into an occurrence
    /// that goes.
    fn hatches(&self, hatches: &mut Vec<HatchChoice>, bodies: &[TakenBody]) -> bool {
        let into = |choice: &HatchChoice| self.split(choice.path()).is_some();
        if !hatches.iter().any(into) {
            return false;
        }
        let (gone, mut kept): (Vec<_>, Vec<_>) =
            std::mem::take(hatches).into_iter().partition(into);
        let above: BTreeSet<&[OccurrenceUid]> = gone
            .iter()
            .filter_map(|choice| Some(self.split(choice.path())?.0))
            .collect();
        for above in above {
            for taken in bodies.iter().filter(|taken| !taken.below.is_empty()) {
                let path = [above, taken.below.as_slice()].concat();
                // (Of several made one, the first's, as its other looks.)
                let Some(source) = taken.sources.first() else {
                    continue;
                };
                let chosen = body_hatch(&gone, *source, &path);
                let choice = HatchChoice {
                    body: Some(taken.body),
                    occurrence: (!above.is_empty()).then(|| OccurrencePath(above.to_vec())),
                    angle: chosen.angle,
                    spacing: chosen.spacing,
                    sectioned: chosen.sectioned,
                };
                if !choice.is_empty() {
                    kept.push(choice);
                }
            }
            // What stays placed had the choices of the occurrences it was in
            // (mitcad#6651), behind its own. (Its path is renamed later.)
            for stay in &self.stay {
                let path = [above, stay.as_slice()].concat();
                let chosen = occurrence_hatch(&gone, &path);
                let own = kept
                    .iter_mut()
                    .find(|choice| choice.body.is_none() && choice.path() == path);
                if let Some(own) = own {
                    own.angle = own.angle.or(chosen.angle);
                    own.spacing = own.spacing.or(chosen.spacing);
                    own.sectioned = own.sectioned.or(chosen.sectioned);
                    continue;
                }
                let choice = HatchChoice {
                    body: None,
                    occurrence: Some(OccurrencePath(path)),
                    angle: chosen.angle,
                    spacing: chosen.spacing,
                    sectioned: chosen.sectioned,
                };
                if !choice.is_empty() {
                    kept.push(choice);
                }
            }
        }
        *hatches = kept;
        true
    }

    /// The kinds View › Show hides per occurrence. Answers those to hide in
    /// the whole design: at the root, when it is the component.
    fn scopes(&self, scoped: &mut BTreeMap<String, HiddenKinds>) -> HiddenKinds {
        let mut whole = HiddenKinds::default();
        let was: Vec<(Vec<OccurrenceUid>, HiddenKinds)> = scoped
            .iter()
            .filter_map(|(scope, kinds)| Some((path_uids(scope).ok()?, *kinds)))
            .collect();
        let above: BTreeSet<&[OccurrenceUid]> = was
            .iter()
            .filter_map(|(scope, _)| Some(self.split(scope)?.0))
            .collect();
        if above.is_empty() {
            return whole;
        }
        scoped.retain(|scope, _| !path_uids(scope).is_ok_and(|s| self.split(&s).is_some()));
        for above in above {
            // What stays placed in one of them is hidden there as it was
            // (mitcad#6654). (Its path is renamed later.)
            for stay in &self.stay {
                let path = [above, stay.as_slice()].concat();
                let over = |scope: &[OccurrenceUid]| {
                    (above.len() + 1..path.len()).contains(&scope.len()) && path.starts_with(scope)
                };
                let hidden = was
                    .iter()
                    .filter(|(scope, _)| over(scope))
                    .fold(HiddenKinds::default(), |all, (_, kinds)| all.with(*kinds));
                if !hidden.is_default() {
                    let scope = OccurrencePath(path).to_string();
                    let own = scoped.entry(scope).or_default();
                    *own = own.with(hidden);
                }
            }
            // Whether all the bodies of a kind, one at least, were hidden
            // in occurrences below the component.
            let all_hidden = |kind: BodyKind| {
                let mut of_kind = self.kinds.iter().filter(|(_, k)| *k == kind).peekable();
                of_kind.peek().is_some()
                    && of_kind.all(|(below, _)| {
                        let path = [above, below.as_slice()].concat();
                        was.iter().any(|(scope, kinds)| {
                            scope.len() > above.len()
                                && path.starts_with(scope)
                                && kinds.hides_body(Some(kind))
                        })
                    })
            };
            let kinds = HiddenKinds {
                surface_bodies: all_hidden(BodyKind::Sheet),
                mesh_bodies: all_hidden(BodyKind::Mesh),
                ..HiddenKinds::default()
            };
            if kinds.is_default() {
                continue;
            }
            if above.is_empty() {
                whole = kinds;
            } else {
                let scope = OccurrencePath(above.to_vec()).to_string();
                let kept = scoped.entry(scope).or_default();
                *kept = kept.with(kinds);
            }
        }
        whole
    }
}

impl DocState {
    /// Whether anything [`DocState::take_in`] rewrites is kept.
    fn names_occurrences_beside(&self) -> bool {
        !self.image_references.is_empty()
            || self.gravity.as_ref().is_some_and(|g| g.source.is_some())
            || !self.cam.setups.is_empty()
            || !self.cam.nests.is_empty()
            || !self.mass_overrides.is_empty()
            || !self.display.scoped.is_empty()
            || !self.display.isolated.is_empty()
            || !self.display.unselectable.is_empty()
            || !self.display.occurrence_origins.is_empty()
            || !self.display_states.is_empty()
            || !self.explode_views.is_empty()
            || !self.analyses.is_empty()
            || !self.accepted_overlaps.is_empty()
            || !self.simulation.studies.is_empty()
            || self
                .drawings
                .iter()
                .flat_map(|drawing| &drawing.sheets)
                .any(|sheet| !sheet.hatches.is_empty())
    }

    /// The items about the occurrences a component took in, about it and
    /// its new `bodies` now (the module documentation). Before
    /// [`super::Follow::Renamed`], which renames the rest.
    #[doc(hidden)]
    pub fn take_in(&mut self, taken: &TakenIn, bodies: &[TakenBody]) {
        self.take_in_directions(taken);
        self.take_in_picks(taken, bodies);
        self.take_in_shown(taken, bodies);
        for mut reference in self.placed_references_mut() {
            // (Bodies and features are renamed with their paths.)
            if reference.about().is_some() {
                continue;
            }
            let Some((above, below, place)) = reference.occurrence().and_then(|path| {
                let (above, below, place) = taken.split(&path.0)?;
                Some((above.to_vec(), below.to_vec(), *place))
            }) else {
                continue;
            };
            if reference.fix(&place)
                && let Some(path) = reference.occurrence_mut()
            {
                path.0 = above;
            }
            if let Some(copies_of) = reference.copies_of_mut() {
                *copies_of = taken.copies_now(&below, copies_of, bodies);
            }
        }
        for copy in self.cam.nests.iter_mut().flat_map(|n| &mut n.layout.copies) {
            if let Some((_, _, place)) = taken.split(&copy.occurrence.0) {
                copy.placement = copy.placement.after(&inverse(place));
            }
        }
        self.take_in_masses(taken, bodies);
        // Where accepted overlaps are on the bodies, in the component's
        // coordinates now (mitcad#7242).
        self.move_overlap_places(|side| match &side.occurrence {
            Some(path) => taken.split(&path.0).map(|(_, _, place)| *place),
            None => {
                let one = bodies.iter().find(|b| b.sources == [side.body])?;
                taken.places.get(&one.below).copied()
            }
        });
        for drawing in &mut self.drawings {
            Shared::change(drawing, |drawing| {
                drawing.change_sheets(|sheet| taken.hatches(&mut sheet.hatches, bodies))
            });
        }
        let whole = taken.scopes(&mut self.display.scoped);
        self.display.hidden = self.display.hidden.with(whole);
        for saved in &mut self.display_states {
            let whole = taken.scopes(&mut saved.scoped);
            saved.hidden = saved.hidden.with(whole);
        }
    }

    /// The planes, directions and coordinate systems of the analyses, the
    /// explode views and the simulation studies (mitcad#6512), and the areas
    /// of the studies' loads (mitcad#6653).
    fn take_in_directions(&mut self, taken: &TakenIn) {
        let present: BTreeSet<FeatureUid> = self.features.iter().map(|f| f.uid).collect();
        directions_beside(
            &mut self.analyses,
            &mut self.explode_views,
            &mut self.simulation.studies,
            &mut |from, first, reference| taken.direction(from, first, reference, &present),
        );
        let framed = |framed: &Framed| {
            (!framed.above.is_empty()).then(|| StudyFrame {
                coordinate_system: None,
                occurrence: OccurrencePath(framed.above.clone()),
            })
        };
        for study in &mut self.simulation.studies {
            for support in &mut study.supports {
                if let Some(at) = taken.framed(support.frame.as_ref(), &present) {
                    support.kind = support_in_design(&support.kind, &at.place);
                    support.frame = framed(at);
                }
            }
            for load in &mut study.loads {
                if let Some(at) = taken.framed(load.frame.as_ref(), &present) {
                    load.kind = load_in_design(&load.kind, &at.place);
                    load.frame = framed(at);
                }
                if let Some(area) = &mut load.area {
                    taken.area(area, &present);
                }
            }
        }
    }

    /// Isolate, the light bulbs of the display and the Display States, the
    /// explode views' steps and the components picked for analyses
    /// (mitcad#6512), and what the view does not pick with the shown origins
    /// (mitcad#6520).
    fn take_in_shown(&mut self, taken: &TakenIn, bodies: &[TakenBody]) {
        let present: BTreeSet<FeatureUid> = self.features.iter().map(|f| f.uid).collect();
        taken.isolated(&mut self.display.isolated, bodies);
        taken.unselectable(&mut self.display.unselectable, bodies);
        self.display
            .occurrence_origins
            .retain(|path| !path_uids(path).is_ok_and(|path| taken.split(&path).is_some()));
        taken.folders(self, bodies);
        for saved in &mut self.display_states {
            taken.isolated(&mut saved.isolated, bodies);
            taken.bulbs(saved, bodies, &present);
        }
        for step in self.explode_views.iter_mut().flat_map(|v| &mut v.steps) {
            taken.step(step, bodies);
        }
        for analysis in &mut self.analyses {
            for picks in analysis.def.component_picks_mut() {
                taken.picks(picks, bodies);
            }
        }
    }

    fn take_in_masses(&mut self, taken: &TakenIn, bodies: &[TakenBody]) {
        let mut made = Vec::new();
        // The one body an occurrence gave, which stands for it then.
        let only = |below: &[OccurrenceUid]| {
            let mut inside = bodies.iter().filter(|b| b.below.starts_with(below));
            match (inside.next(), inside.next()) {
                (Some(one), None) if !taken.stay.iter().any(|path| path.starts_with(below)) => {
                    Some(one.body)
                }
                _ => None,
            }
        };
        // By the depth below the component: the outermost stands for what
        // is in it, an occurrence's own before its component's, and either
        // before a body's.
        let mut whole = Vec::new();
        self.mass_overrides.retain(|target, value| match target {
            MassTarget::Body(body) => {
                for one in bodies.iter().filter(|b| b.sources == [*body]) {
                    if let Some(place) = taken.places.get(&one.below) {
                        made.push((MassTarget::Body(one.body), value.placed(place)));
                    }
                }
                // (It goes with its body, or stays with it elsewhere.)
                true
            }
            MassTarget::BodyAt(body, path) => {
                let Some((above, below, place)) = taken.split(path) else {
                    return true;
                };
                let one = bodies
                    .iter()
                    .find(|b| b.below == below && b.sources == [*body]);
                if let Some(one) = one {
                    let target = MassTarget::body_at(one.body, above.to_vec());
                    made.push((target, value.placed(place)));
                }
                false
            }
            MassTarget::Occurrence(path) => {
                let Some((above, below, place)) = taken.split(path) else {
                    return true;
                };
                if let Some(one) = only(below) {
                    let above = Some(above.to_vec());
                    whole.push((below.len(), one, above, value.placed(place)));
                }
                false
            }
            MassTarget::Component(component) => {
                for (below, place) in &taken.places {
                    let placed = below.last().and_then(|o| taken.assembly.occurrence(*o));
                    if placed.is_some_and(|o| o.component == *component)
                        && let Some(one) = only(below)
                    {
                        whole.push((below.len(), one, None, value.placed(place)));
                    }
                }
                // (It goes with its component, or stays with it elsewhere.)
                true
            }
        });
        self.mass_overrides.extend(made);
        whole.sort_by_key(|(depth, _, above, _)| (std::cmp::Reverse(*depth), above.is_some()));
        for (_, body, above, value) in whole {
            let target = match above {
                Some(above) => MassTarget::body_at(body, above),
                // At every placement: over what was deeper at any of them.
                None => {
                    self.mass_overrides.retain(
                        |target, _| !matches!(target, MassTarget::BodyAt(b, _) if *b == body),
                    );
                    MassTarget::Body(body)
                }
            };
            self.mass_overrides.insert(target, value);
        }
    }
}
