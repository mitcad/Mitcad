// SPDX-License-Identifier: MIT
//! Simulation studies follow what they name (mitcad#6512): Make Unique
//! (`document/copy/beside.rs`), the moves (`document/follow_placed.rs`) and
//! the renames (`DocState::follow_renamed`: Save Component as Design with
//! Replace, Discard History, Replace Component, faces renamed).
//!
//! Each of them is a [`StudyChange`]: what names seen at an occurrence path
//! are now, and the path. A study names its bodies with their paths, and
//! with a path each what its loads point along, what the axes of its supports
//! and loads are taken from, a liquid's surface, a load's
//! area, a coordinate system, a bolt's body, an obstacle, a heated body and
//! the face of a fan or a vent, the rim of a port, a damping material and a
//! loudspeaker's driver. One without a
//! path stands where its component is placed first, as the study reads it
//! ([`StudyStanding`]), and still does after the change.
//!
//! The rest is named without a placement and holds in every one the study
//! has: faces, edges and vertices (of supports, loads, contacts, bolt
//! connectors, thermal conditions, local mesh sizes, kept faces, what hits
//! first in a drop), and the bodies materials, plasticity, idealisations,
//! heat, emissivities, laws of a drop and mesh sizes are set
//! on. They follow the study's bodies that have them: where one placement
//! has another body from now on, its names stand beside the others'.

use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use super::{DocState, Document};
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::placed_references::{About, PlacedReference};
use crate::simulation::aerodynamics::{StudyAerodynamics, StudySurface, StudyWing};
use crate::simulation::axis_reference::AxisReference;
use crate::simulation::bolts::BoltSpec;
use crate::simulation::contacts::{StudyContact, free_name};
use crate::simulation::cooling::{CoolingFan, CoolingHeat, CoolingVent, StudyCooling};
use crate::simulation::drop::{DropBall, StudyDrop};
use crate::simulation::load_direction::LoadDirection;
use crate::simulation::loudspeaker::{Rim, StudyDamping, StudyLoudspeaker, StudyPort};
use crate::simulation::nonlinear::StudyNonlinear;
use crate::simulation::topology::StudyTopology;
use crate::simulation::{
    Entities, LoadSpec, MeshSettings, SimulationStudy, StudyBody, StudyFrame, StudyLoad,
    StudySupport,
};
use crate::topo::FaceName;

/// What a change makes of names (anything's, in its JSON form) that are
/// about something seen at a path from the root, and of the path.
pub(super) type StudyChange<'a> = dyn Fn(Option<About>, &mut Value, &mut OccurrencePath) + 'a;

/// Where what the studies name stands before a change
/// ([`Document::study_standing`]). Empty for one that changes names and paths
/// alike whatever body they are of.
#[derive(Default)]
pub(super) struct StudyStanding {
    /// The first placement of each body and feature's component.
    bodies: BTreeMap<BodyUid, Vec<OccurrenceUid>>,
    features: BTreeMap<FeatureUid, Vec<OccurrenceUid>>,
    /// The names of the faces of each body studied.
    faces: BTreeMap<BodyUid, BTreeSet<String>>,
}

impl StudyStanding {
    /// Whether the faces of `body` were read: a name the change is asked for
    /// about it is then one of that very body's.
    pub(super) fn knows(&self, body: BodyUid) -> bool {
        self.faces.contains_key(&body)
    }
}

impl<K: Kernel> Document<K> {
    /// Where what the studies name stands now ([`StudyStanding`]).
    pub(super) fn study_standing(&self) -> StudyStanding {
        let mut standing = StudyStanding::default();
        let first = |component: Option<ComponentUid>| {
            component
                .and_then(|c| self.state.assembly.paths_to(c).into_iter().next())
                .unwrap_or_default()
        };
        for study in &self.state.simulation.studies {
            for about in named_in(study) {
                match about {
                    About::Body(body) => {
                        standing
                            .bodies
                            .entry(body)
                            .or_insert_with(|| first(self.body_component(body)));
                    }
                    About::Feature(feature) => {
                        standing.features.entry(feature).or_insert_with(|| {
                            first(self.state.entry(feature).map(|e| e.component))
                        });
                    }
                }
            }
            for body in &study.bodies {
                if standing.faces.contains_key(&body.body) {
                    continue;
                }
                let faces = self
                    .body_shape(body.body)
                    .and_then(|shape| self.kernel().faces(shape).ok());
                if let Some(faces) = faces {
                    let names = faces.into_iter().flat_map(|f| f.names).collect();
                    standing.faces.insert(body.body, names);
                }
            }
        }
        standing
    }
}

/// The bodies and features a study names where they are placed.
fn named_in(study: &SimulationStudy) -> Vec<About> {
    let mut named: Vec<About> = study
        .bodies
        .iter()
        .chain(&study.topology.obstacles)
        .map(|b| About::Body(b.body))
        .collect();
    for support in &study.supports {
        let mut support = support.clone();
        named.extend(
            support_geometry_mut(&mut support)
                .iter()
                .filter_map(PlacedReference::about),
        );
    }
    for load in &study.loads {
        let mut load = load.clone();
        let sketch = load.area.as_ref().and_then(|area| area.sketch);
        named.extend(sketch.map(About::Feature));
        named.extend(
            load_geometry_mut(&mut load)
                .iter()
                .filter_map(PlacedReference::about),
        );
    }
    let supports = study.supports.iter().map(|s| &s.frame);
    named.extend(
        supports
            .chain(study.loads.iter().map(|l| &l.frame))
            .flatten()
            .filter_map(|frame| frame.coordinate_system.map(About::Feature)),
    );
    // The wings an aircraft's surfaces are linked to (mitcad#7785).
    let wings = study.aerodynamics.surfaces.iter();
    named.extend(
        wings
            .filter_map(|surface| surface.wing.as_ref())
            .map(|wing| About::Feature(wing.feature)),
    );
    // The bodies with the rims of a loudspeaker's ports (mitcad#7998).
    let ports = study.loudspeaker.ports.iter();
    named.extend(
        ports
            .flat_map(|port| [Some(&port.mouth), port.inner.as_ref()])
            .flatten()
            .map(|rim| About::Body(rim.body.body)),
    );
    named
}

/// What an axis is taken from, with its occurrence.
fn axis_geometry(by: &mut Option<AxisReference>) -> Option<PlacedReference<'_>> {
    by.as_mut()
        .map(|by| PlacedReference::geometry(&mut by.reference, &mut by.occurrence))
}

/// The geometry a support's axis is taken from.
pub(super) fn support_geometry_mut(support: &mut StudySupport) -> Option<PlacedReference<'_>> {
    axis_geometry(&mut support.axis_reference)
}

/// The geometry a load points along, its axis is taken from or whose level
/// its liquid has, each with its occurrence.
pub(super) fn load_geometry_mut(load: &mut StudyLoad) -> Vec<PlacedReference<'_>> {
    let mut out = Vec::new();
    if let Some(LoadDirection::Along {
        reference,
        occurrence,
        ..
    }) = &mut load.direction
    {
        out.push(PlacedReference::geometry(reference, occurrence));
    }
    if let LoadSpec::Pressure {
        liquid: Some(liquid),
        ..
    } = &mut load.kind
        && let Some(surface) = &mut liquid.surface
    {
        out.push(PlacedReference::chosen(surface, &mut liquid.occurrence));
    }
    out.extend(axis_geometry(&mut load.axis_reference));
    out
}

impl DocState {
    /// The studies through a change (the module documentation). One that
    /// could not be kept with its new names stays as it was, and its check
    /// says what is gone.
    pub(super) fn follow_studies(&mut self, standing: &StudyStanding, change: &StudyChange<'_>) {
        for study in &mut self.simulation.studies {
            let followed = followed(study, standing, change);
            if followed != *study && followed.check().is_ok() {
                *study = followed;
            }
        }
    }
}

/// Whether a path in `study` is one that `through` tells of.
pub(super) fn leads_through(
    study: &SimulationStudy,
    through: &dyn Fn(&[OccurrenceUid]) -> bool,
) -> bool {
    let found = Cell::new(false);
    followed(study, &StudyStanding::default(), &|_, _, path| {
        found.set(found.get() || through(&path.0));
    });
    found.get()
}

fn followed(
    study: &SimulationStudy,
    standing: &StudyStanding,
    change: &StudyChange<'_>,
) -> SimulationStudy {
    let following = Following {
        was: study,
        standing,
        change,
    };
    let mut followed = study.clone();
    following.study(&mut followed);
    followed
}

/// A study followed through a change.
struct Following<'a> {
    /// The study before it.
    was: &'a SimulationStudy,
    standing: &'a StudyStanding,
    change: &'a StudyChange<'a>,
}

fn add<T: PartialEq>(items: &mut Vec<T>, item: T) {
    if !items.contains(&item) {
        items.push(item);
    }
}

impl Following<'_> {
    /// `names` of something seen at `path`, and the path, as they are now.
    fn changed<T: Clone + Serialize + DeserializeOwned>(
        &self,
        about: Option<About>,
        names: &T,
        path: &OccurrencePath,
    ) -> (T, OccurrencePath) {
        let Ok(mut value) = serde_json::to_value(names) else {
            return (names.clone(), path.clone());
        };
        let mut now = path.clone();
        (self.change)(about, &mut value, &mut now);
        match serde_json::from_value(value) {
            Ok(new) => (new, now),
            Err(_) => (names.clone(), path.clone()),
        }
    }

    /// Where something named without a path stands.
    fn stands(&self, about: Option<About>) -> OccurrencePath {
        let first = match about {
            Some(About::Body(body)) => self.standing.bodies.get(&body),
            Some(About::Feature(feature)) => self.standing.features.get(&feature),
            None => None,
        };
        OccurrencePath(first.cloned().unwrap_or_default())
    }

    fn place(&self, about: Option<About>, given: &OccurrencePath) -> OccurrencePath {
        if given.is_empty() {
            self.stands(about)
        } else {
            given.clone()
        }
    }

    /// One without a path keeps none: its component's first placement is
    /// still the one it stood at.
    fn body(&self, of: &StudyBody) -> StudyBody {
        let about = Some(About::Body(of.body));
        let (body, path) = self.changed(about, &of.body, &self.place(about, &of.occurrence));
        StudyBody {
            body,
            occurrence: if of.occurrence.is_empty() {
                OccurrencePath::default()
            } else {
                path
            },
        }
    }

    /// One of the study's bodies named by a setting of it: without a path
    /// it is the study's one placement of the body, wherever that is.
    fn member(&self, of: &StudyBody) -> StudyBody {
        let studied = self
            .was
            .body_index(of.body, &of.occurrence)
            .ok()
            .filter(|_| of.occurrence.is_empty())
            .map(|i| self.was.bodies[i].clone());
        let Some(studied) = studied else {
            return self.body(of);
        };
        StudyBody {
            body: self.body(&studied).body,
            occurrence: OccurrencePath::default(),
        }
    }

    /// Bodies in their placements, each once: two may have become one.
    fn bodies(&self, bodies: &mut Vec<StudyBody>) {
        let mut now = Vec::with_capacity(bodies.len());
        for body in bodies.iter() {
            add(&mut now, self.body(body));
        }
        *bodies = now;
    }

    fn members(&self, bodies: &mut Vec<StudyBody>) {
        let mut now = Vec::with_capacity(bodies.len());
        for body in bodies.iter() {
            add(&mut now, self.member(body));
        }
        *bodies = now;
    }

    /// The bodies that `body`, named for every placement the study has it
    /// in, is now.
    fn everywhere(&self, body: BodyUid) -> Vec<BodyUid> {
        let mut now = Vec::new();
        for placed in self.was.bodies.iter().filter(|b| b.body == body) {
            add(&mut now, self.body(placed).body);
        }
        if now.is_empty() {
            now.push(body);
        }
        now
    }

    fn uids(&self, bodies: &mut Vec<BodyUid>) {
        let mut now = Vec::with_capacity(bodies.len());
        for body in bodies.iter().flat_map(|body| self.everywhere(*body)) {
            add(&mut now, body);
        }
        *bodies = now;
    }

    /// Settings of one body each: one of its own for each body it is now.
    fn settings<T: Clone>(&self, items: &mut Vec<T>, body: fn(&mut T) -> &mut BodyUid) {
        let mut set = BTreeSet::new();
        let mut now = Vec::with_capacity(items.len());
        for mut item in std::mem::take(items) {
            for new in self.everywhere(*body(&mut item)) {
                if set.insert(new) {
                    let mut item = item.clone();
                    *body(&mut item) = new;
                    now.push(item);
                }
            }
        }
        *items = now;
    }

    /// Names of faces, edges or vertices, `faces` the texts of the faces
    /// each is named by: as each of the study's bodies that have it name it
    /// now. A name on none of them (a body that is not there at the marker)
    /// is renamed as any of the bodies would be.
    fn names<T: Clone + PartialEq + Serialize + DeserializeOwned>(
        &self,
        names: &mut Vec<T>,
        faces: fn(&T) -> Vec<String>,
    ) {
        let mut now = Vec::with_capacity(names.len());
        for name in names.iter() {
            let faces = faces(name);
            let on = |body: &&StudyBody| {
                self.standing
                    .faces
                    .get(&body.body)
                    .is_some_and(|known| faces.iter().all(|face| known.contains(face)))
            };
            let known = self.was.bodies.iter().any(|body| on(&body));
            let mut followed = false;
            for body in &self.was.bodies {
                if known && !on(&body) {
                    continue;
                }
                let about = Some(About::Body(body.body));
                let (new, _) = self.changed(about, name, &self.place(about, &body.occurrence));
                if known || new != *name {
                    add(&mut now, new);
                    followed = true;
                }
            }
            if !followed {
                add(&mut now, name.clone());
            }
        }
        *names = now;
    }

    fn faces(&self, faces: &mut Vec<FaceName>) {
        self.names(faces, |face| vec![face.to_string()]);
    }

    fn entities(&self, at: &mut Entities) {
        self.faces(&mut at.faces);
        self.names(&mut at.edges, |edge| {
            edge.faces().iter().map(ToString::to_string).collect()
        });
        self.names(&mut at.vertices, |vertex| {
            vertex.faces().iter().map(ToString::to_string).collect()
        });
    }

    /// Geometry with its occurrence; without one it is where the study has
    /// its body, else at its component's first placement.
    fn reference(&self, reference: &mut PlacedReference<'_>) {
        let about = reference.about();
        let given = reference.occurrence().filter(|path| !path.is_empty());
        let studied = match about {
            Some(About::Body(body)) => self
                .was
                .bodies
                .iter()
                .find(|b| b.body == body && !b.occurrence.is_empty()),
            Some(About::Feature(_)) | None => None,
        };
        let at = match (given, studied) {
            (Some(path), _) => path.clone(),
            (None, Some(body)) => body.occurrence.clone(),
            (None, None) => self.stands(about),
        };
        let kept = given.is_some();
        let (named, path) = self.changed(about, &reference.named(), &at);
        reference.set_named(named);
        if kept {
            reference.set_occurrence(path);
        }
    }

    fn frame(&self, frame: &mut Option<StudyFrame>) {
        let Some(frame) = frame else {
            return;
        };
        if let Some(system) = &mut frame.coordinate_system {
            let about = Some(About::Feature(*system));
            *system = self.changed(about, &*system, &self.stands(about)).0;
        }
        if !frame.occurrence.is_empty() {
            frame.occurrence = self.changed(None, &(), &frame.occurrence).1;
        }
    }

    fn load(&self, load: &mut StudyLoad) {
        self.entities(&mut load.at);
        self.frame(&mut load.frame);
        for mut reference in load_geometry_mut(load) {
            self.reference(&mut reference);
        }
        if let Some(area) = &mut load.area {
            let about = area.sketch.map(About::Feature);
            let names = (area.sketch, area.regions.clone());
            let ((sketch, regions), path) =
                self.changed(about, &names, &self.place(about, &area.occurrence));
            area.sketch = sketch;
            area.regions = regions;
            if !area.occurrence.is_empty() {
                area.occurrence = path;
            }
        }
    }

    fn bolt(&self, bolt: &mut BoltSpec) {
        match bolt {
            BoltSpec::Body {
                body, occurrence, ..
            } => {
                let now = self.member(&StudyBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                });
                *body = now.body;
                *occurrence = now.occurrence;
            }
            BoltSpec::Connector { ends, .. } => {
                for end in ends {
                    self.faces(end);
                }
            }
        }
    }

    /// The one face, edge or vertex something of a drop study is at: the
    /// first of the study's bodies that has it goes on having it.
    fn only(&self, at: &mut Entities) {
        self.entities(at);
        at.faces.truncate(1);
        at.edges.truncate(1);
        at.vertices.truncate(1);
    }

    /// Bodies' heats: one of a placement, or of each the study has the body
    /// in. One of its own counts before one of all where both are now a
    /// body's in the same placement, as [`StudyCooling::heat_of`] has it.
    fn heats(&self, heats: &mut Vec<CoolingHeat>) {
        let mut now: Vec<(bool, CoolingHeat)> = Vec::with_capacity(heats.len());
        for heat in heats.iter() {
            let CoolingHeat {
                body,
                occurrence,
                power,
                temperature,
            } = heat;
            let own = !occurrence.is_empty();
            let placed = if own {
                vec![self.body(&StudyBody {
                    body: *body,
                    occurrence: occurrence.clone(),
                })]
            } else {
                let everywhere = self.everywhere(*body).into_iter();
                everywhere
                    .map(|body| StudyBody {
                        body,
                        occurrence: OccurrencePath::default(),
                    })
                    .collect()
            };
            for StudyBody { body, occurrence } in placed {
                let new = CoolingHeat {
                    body,
                    occurrence,
                    power: *power,
                    temperature: *temperature,
                };
                let same = now
                    .iter_mut()
                    .find(|(_, h)| h.body == new.body && h.occurrence == new.occurrence);
                match same {
                    None => now.push((own, new)),
                    Some(kept) if own && !kept.0 => *kept = (own, new),
                    Some(_) => {}
                }
            }
        }
        *heats = now.into_iter().map(|(_, heat)| heat).collect();
    }

    /// The face of a fan or a vent, on the study's body that has it in the
    /// occurrence; without one, on the first that has it.
    fn opening(&self, face: &mut FaceName, occurrence: &mut OccurrencePath) {
        let (was, at) = (face.clone(), occurrence.clone());
        let given = !at.is_empty();
        let name = was.to_string();
        let there: Vec<&StudyBody> = self
            .was
            .bodies
            .iter()
            .filter(|body| !given || body.occurrence == at)
            .collect();
        let follow = |body: &StudyBody| {
            let about = Some(About::Body(body.body));
            let (new, _) = self.changed(about, &was, &self.place(about, &body.occurrence));
            let path = if given {
                self.body(body).occurrence
            } else {
                OccurrencePath::default()
            };
            (new, path)
        };
        let on = there.iter().find(|body| {
            let known = self.standing.faces.get(&body.body);
            known.is_some_and(|known| known.contains(&name))
        });
        let now = match on {
            Some(body) => Some(follow(body)),
            // A face on none of them (a body that is not there at the
            // marker) is renamed as on any of them.
            None => there
                .iter()
                .map(|body| follow(body))
                .find(|(new, path)| *new != was || *path != at)
                .or_else(|| given.then(|| self.changed(None, &was, &at))),
        };
        if let Some((new, path)) = now {
            *face = new;
            *occurrence = path;
        }
    }

    // The study and its parts that name the model are taken apart without
    // `..`: a new field does not compile until it is said here whether it
    // names a body, a face or an occurrence (`_`: it does not).

    fn study(&self, study: &mut SimulationStudy) {
        let SimulationStudy {
            name: _,
            kind: _,
            bodies,
            materials,
            supports,
            loads,
            load_cases: _,
            mesh,
            solver: _,
            contact_tolerance: _,
            eigen: _,
            thermal,
            temperatures: _,
            contacts,
            auto_contacts: _,
            convergence: _,
            nonlinear,
            bolts,
            idealisations,
            probes: _,
            topology: optimised,
            print: _,
            infill: _,
            propeller: _,
            wind_turbine: _,
            fan: _,
            airflow: _,
            pump: _,
            aerodynamics,
            flight: _,
            parameters: _,
            kept_results: _,
            over_time: _,
            fatigue: _,
            vibration: _,
            drop: impact,
            cooling,
            loudspeaker,
            identity: _,
        } = study;
        self.bodies(bodies);
        self.settings(materials, |material| &mut material.body);
        self.plastic(nonlinear);
        self.settings(idealisations, |ideal| &mut ideal.body);
        for support in supports {
            self.entities(&mut support.at);
            self.frame(&mut support.frame);
            if let Some(mut reference) = support_geometry_mut(support) {
                self.reference(&mut reference);
            }
        }
        for load in loads {
            self.load(load);
        }
        for condition in thermal {
            self.entities(&mut condition.at);
            self.uids(&mut condition.bodies);
        }
        // A body touching itself (mitcad#8099) is each body it is now, every
        // one in a contact of its own.
        let mut more = Vec::new();
        for contact in contacts.iter_mut() {
            for side in &mut contact.sides {
                self.faces(side);
            }
            if let Some(body) = contact.itself {
                let mut now = self.everywhere(body).into_iter();
                contact.itself = now.next();
                more.extend(now.map(|body| StudyContact {
                    itself: Some(body),
                    ..contact.clone()
                }));
            }
        }
        for mut contact in more {
            contact.name = free_name(contacts);
            contacts.push(contact);
        }
        for bolt in bolts {
            self.bolt(&mut bolt.kind);
        }
        self.mesh(mesh);
        self.topology(optimised);
        self.aircraft(aerodynamics);
        self.impact(impact);
        self.cooling(cooling);
        self.loudspeaker(loudspeaker);
    }

    fn plastic(&self, nonlinear: &mut StudyNonlinear) {
        let StudyNonlinear {
            large_displacements: _,
            steps: _,
            max_iterations: _,
            max_bisections: _,
            tolerance: _,
            load_case: _,
            plastic,
            rubber: _,
        } = nonlinear;
        self.settings(plastic, |plastic| &mut plastic.body);
    }

    fn mesh(&self, mesh: &mut MeshSettings) {
        let MeshSettings {
            max_size: _,
            min_size: _,
            curvature: _,
            growth: _,
            local,
        } = mesh;
        for local in local {
            self.entities(&mut local.at);
            self.uids(&mut local.bodies);
        }
    }

    fn topology(&self, topology: &mut StudyTopology) {
        let StudyTopology {
            target: _,
            volume_fraction: _,
            mass: _,
            voxel_size: _,
            filter_radius: _,
            keep_offset: _,
            keep_faces,
            keep_bodies,
            obstacles,
            symmetry: _,
            extrusion: _,
            milling: _,
            two_sided_milling: _,
            overhang: _,
            max_iterations: _,
            tolerance: _,
            threshold: _,
            smoothing: _,
            verify: _,
            min_safety_factor: _,
            max_displacement: _,
        } = topology;
        self.faces(keep_faces);
        // (A kept body without a path is kept in every placement.)
        let mut kept = Vec::with_capacity(keep_bodies.len());
        for body in keep_bodies.iter() {
            if body.occurrence.is_empty() {
                for body in self.everywhere(body.body) {
                    let occurrence = OccurrencePath::default();
                    add(&mut kept, StudyBody { body, occurrence });
                }
            } else {
                add(&mut kept, self.body(body));
            }
        }
        *keep_bodies = kept;
        self.bodies(obstacles);
    }

    fn aircraft(&self, aircraft: &mut StudyAerodynamics) {
        let StudyAerodynamics {
            surfaces,
            controls,
            fuselage,
            forward: _,
            up: _,
            speed: _,
            height: _,
            temperature: _,
            mass: _,
            center_of_gravity: _,
            added_masses: _,
            rough_surface: _,
            extra_drag_area: _,
            target_margin: _,
        } = aircraft;
        for surface in surfaces {
            let StudySurface {
                name: _,
                role: _,
                bodies,
                wing,
                mirror: _,
                stations: _,
                section: _,
                section_source: _,
            } = surface;
            self.members(bodies);
            if let Some(StudyWing {
                feature,
                occurrence,
                controls: _,
            }) = wing
            {
                let about = Some(About::Feature(*feature));
                let (now, path) = self.changed(about, feature, &self.place(about, occurrence));
                *feature = now;
                if !occurrence.is_empty() {
                    *occurrence = path;
                }
            }
        }
        for control in controls {
            self.members(&mut control.bodies);
        }
        self.members(fuselage);
    }

    fn impact(&self, impact: &mut StudyDrop) {
        let StudyDrop {
            height: _,
            speed: _,
            direction: _,
            first,
            friction: _,
            ball,
            time: _,
            mass_scaling: _,
            frames: _,
            bodies,
        } = impact;
        self.only(first);
        if let Some(DropBall {
            mass: _,
            diameter: _,
            at,
            point: _,
            direction: _,
        }) = ball
        {
            self.only(at);
        }
        self.settings(bodies, |law| &mut law.body);
    }

    fn cooling(&self, cooling: &mut StudyCooling) {
        let StudyCooling {
            ambient: _,
            height: _,
            wind: _,
            down: _,
            heat,
            emissivities,
            fans,
            vents,
            detail: _,
            cell_size: _,
        } = cooling;
        self.heats(heat);
        self.settings(emissivities, |own| &mut own.body);
        for CoolingFan {
            name: _,
            face,
            occurrence,
            curve: _,
            study: _,
            inward: _,
        } in fans
        {
            self.opening(face, occurrence);
        }
        for CoolingVent {
            name: _,
            face,
            occurrence,
            open: _,
        } in vents
        {
            self.opening(face, occurrence);
        }
    }
    fn loudspeaker(&self, loudspeaker: &mut StudyLoudspeaker) {
        let StudyLoudspeaker {
            ports,
            damping,
            ways,
            losses: _,
            voltage: _,
            distance: _,
            in_wall: _,
            surroundings: _,
            temperature: _,
            listening: _,
            air_and_walls: _,
            radiation: _,
            fit: _,
            listed_parts: _,
        } = loudspeaker;
        for StudyPort {
            name: _,
            mouth,
            inner,
            length: _,
            parameter: _,
        } in ports
        {
            self.rim(mouth);
            if let Some(inner) = inner {
                self.rim(inner);
            }
        }
        for StudyDamping { body, material: _ } in damping {
            *body = self.body(body);
        }
        // A driver is a placement of its component: no body names it.
        for driver in ways.iter_mut().flat_map(|way| &mut way.drivers) {
            *driver = self.changed(None, &(), driver).1;
        }
    }

    fn rim(&self, rim: &mut Rim) {
        let Rim { body, edges } = rim;
        let about = Some(About::Body(body.body));
        let place = self.place(about, &body.occurrence);
        *edges = self.changed(about, &*edges, &place).0;
        *body = self.body(body);
    }
}
