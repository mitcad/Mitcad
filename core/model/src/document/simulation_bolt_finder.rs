// SPDX-License-Identifier: MIT
//! Bolts of a simulation study found on the design (mitcad#3355; the rows
//! and their merging in `crate::simulation::bolt_finder`): Find Bolts
//! proposes a bolt body for each study body that is
//!
//! - an inserted library fastener whose size names a nominal diameter and
//!   length (its component's library row or designation, `M5x20`; a BUILD
//!   part's designation), its shank the longest outer cylindrical face of
//!   that diameter; or
//! - a body with a modelled external thread, its shank the threaded face
//!   as it was before the thread, moved and scaled with the body since
//!   (mitcad#7248), its size the one the thread has there (mitcad#7249);
//!   the thread may have come with a body that was joined to it, or be the
//!   copy of one (`BodyHistory::ways`, mitcad#7252);
//!
//! and whose shank passes through holes of at least two other study bodies.
//! A body surrounds the shank where four lines parallel to the bolt's axis,
//! [`PROBE_RADII`] shank radii off it on either side, all run inside it
//! while the axis itself does not (`Kernel::segments_crossings`): a
//! clearance hole's, a tapped hole's or a nut's body. The same lines on the
//! bolt find its head (where it is wider than its shank). The pretension
//! section goes across the shank in the middle of the clamped body nearest
//! the head (`bolt_finder::section_along`), its direction toward the head.
//!
//! The bodies are taken as the study meshes them: each body's shape placed
//! in the design as its occurrence places it (mitcad#3883), so a fastener
//! inserted away from its component's origin is found where the assembly
//! has it, its section in the design's coordinates. A body the study has in
//! more than one placement (mitcad#3896: one screw component placed in two
//! holes) is searched in each: a bolt per placement, each with its own
//! section and the study body's occurrence path.

use std::collections::HashSet;

use super::copied_holes::carry_thread;
use super::threaded_bores::{carried, wall_levels};
use super::threads::{find_face, unsplit};
use super::{Document, ModelError, invalid};
use crate::FeatureStatus;
use crate::body_history::{BodyHistory, Copier, WallsBefore};
use crate::features::combine::face_names;
use crate::features::hole::scaled_thread_size;
use crate::features::thread_table::{self, ThreadStandard};
use crate::features::{FeatureDef, ThreadData, ThreadDef};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Cylinder, Kernel};
use crate::simulation::bolt_finder::{
    BoltNominal, BoltSource, FoundBolt, fastener_size, intersect_spans, material_spans,
    merge_found_bolts, section_along, subtract_spans,
};
use crate::simulation::bolts::StudyBolt;
use crate::simulation::{AxisSpec, SimulationStudy, StudyBody};
use crate::topo::FaceName;
use crate::transform::Transform;

/// The lines that find what surrounds a shank run this many shank radii
/// off its axis: beyond a clearance hole's wall (1.2 d across at most in
/// the coarse series) and within a head (at least 1.5 d across).
pub const PROBE_RADII: f64 = 1.4;

/// A library fastener's shank: an outer cylinder whose diameter is the
/// nominal one within this share of it.
const SHANK_SHARE: f64 = 0.02;

/// A clamped body surrounds the shank over at least this share of the
/// nominal diameter.
const PIECE_SHARE: f64 = 0.05;

/// Pieces along a line, each `(from, to)` in its parameter.
type Pieces = Vec<(f64, f64)>;

/// A study body that may be a bolt: its nominal size and its shank's axis
/// (the point on it where the shank begins, its unit direction), radius and
/// length.
struct Candidate {
    nominal: BoltNominal,
    origin: [f64; 3],
    direction: [f64; 3],
    radius: f64,
    length: f64,
}

/// A modelled external thread as its feature cut it.
struct CutThread<'a> {
    by: FeatureUid,
    def: &'a ThreadDef,
    data: ThreadData,
    /// The body it was cut on.
    on: BodyUid,
    /// The face it was cut into, by its name without pieces, and that face
    /// as it was.
    wall: FaceName,
    shank: Cylinder,
}

/// The modelled external threads of a design, and what became of its walls.
struct CutThreads<'a, K: Kernel> {
    threads: Vec<CutThread<'a>>,
    history: BodyHistory<'a, K>,
    /// The walls the bodies had before the joins that were asked about.
    before: WallsBefore,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn unit(v: [f64; 3]) -> Option<[f64; 3]> {
    let length = dot(v, v).sqrt();
    (length.is_finite() && length > 1e-12).then(|| v.map(|x| x / length))
}

/// Two unit directions across `axis` (a unit direction) and across each
/// other.
fn across(axis: [f64; 3]) -> Option<([f64; 3], [f64; 3])> {
    let other = if axis[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let along = dot(other, axis);
    let u = unit(std::array::from_fn(|k| other[k] - along * axis[k]))?;
    let v = [
        axis[1] * u[2] - axis[2] * u[1],
        axis[2] * u[0] - axis[0] * u[2],
        axis[0] * u[1] - axis[1] * u[0],
    ];
    Some((u, v))
}

impl<K: Kernel> Document<K> {
    /// The bolts found among the study's bodies as the design is now, in
    /// the study's order of their bodies.
    pub fn detect_simulation_bolts(
        &self,
        study: &SimulationStudy,
    ) -> Result<Vec<FoundBolt>, ModelError> {
        let name = &study.name;
        let mut placed = Vec::with_capacity(study.bodies.len());
        for body in &study.bodies {
            let body_name = self.simulation_body_label(study, body);
            let shape = self
                .simulation_body_shape(body)
                .ok_or_else(|| invalid(format!("{name}: body {body_name} is gone")))?
                .map_err(|e| {
                    invalid(format!(
                        "{name}: body {body_name} cannot be placed where its component is: {e}"
                    ))
                })?;
            placed.push(shape);
        }
        let shapes: Vec<&K::Shape> = placed.iter().map(|shape| shape.as_ref()).collect();
        // One bolt per study body: a body the study has in more than one
        // placement (a screw component placed twice) may be a bolt in each,
        // its section on its own shank (mitcad#3896).
        let mut found: Vec<FoundBolt> = Vec::new();
        let steps = self.body_steps();
        let cut = CutThreads {
            threads: self.cut_threads(),
            history: self.body_history(&steps),
            before: WallsBefore::default(),
        };
        for (index, body) in study.bodies.iter().enumerate() {
            // (Of a body with several threads, the first that clamps.)
            let candidates = self.bolt_candidates(body, shapes[index], &cut);
            let bolt = candidates.into_iter().find_map(|candidate| {
                let section = self.found_section(&candidate, index, &shapes)?;
                Some((candidate.nominal, section))
            });
            if let Some((nominal, section)) = bolt {
                found.push(FoundBolt {
                    body: body.body,
                    occurrence: body.occurrence.clone(),
                    nominal,
                    section,
                });
            }
        }
        Ok(found)
    }

    /// Finds the study's bolts again and merges them into its bolts (bolts
    /// added by hand stay; an automatic bolt keeps its name, preload and
    /// suppression). One undo step; none when nothing changes. Returns the
    /// bolts.
    pub fn find_simulation_bolts(&mut self, name: &str) -> Result<Vec<StudyBolt>, ModelError> {
        let mut study = self.simulation_study(name)?.clone();
        let found = self.detect_simulation_bolts(&study)?;
        study.bolts = merge_found_bolts(&study.bolts, found);
        let bolts = study.bolts.clone();
        self.edit_simulation_study(name, study)?;
        Ok(bolts)
    }

    /// The body as a bolt: an inserted library fastener, else what its
    /// modelled external threads make of it, one for each. `shape` is the
    /// body placed in the design; a thread's shank, found in the coordinates
    /// of the body's component, is placed there too (mitcad#3883).
    fn bolt_candidates(
        &self,
        body: &StudyBody,
        shape: &K::Shape,
        cut: &CutThreads<'_, K>,
    ) -> Vec<Candidate> {
        if let Some(bolt) = self.library_bolt(body.body, shape) {
            return vec![bolt];
        }
        let placement = self.simulation_body_placement(body);
        self.threaded_bolts(body.body, cut)
            .into_iter()
            .filter_map(|bolt| {
                Some(Candidate {
                    origin: placement.apply_point(bolt.origin),
                    direction: unit(placement.apply_vector(bolt.direction))?,
                    ..bolt
                })
            })
            .collect()
    }

    /// A library fastener's body: its size from its component's library
    /// item (a BUILD part's designation and row, an inserted part's row and
    /// designation), its shank the longest outer cylindrical face of the
    /// nominal diameter.
    fn library_bolt(&self, body: BodyUid, shape: &K::Shape) -> Option<Candidate> {
        let component = self.body_component(body)?;
        let def = self.state.assembly.component(component)?;
        let mut texts: Vec<String> = Vec::new();
        if let Some(entry) = self.build_list_entry(component) {
            texts.push(entry.designation);
            texts.extend(entry.library.config);
        }
        if let Some(library) = &def.library {
            texts.extend(library.config.clone());
            texts.push(library.designation.clone());
        }
        let (designation, diameter, length, fine) = texts.iter().find_map(|t| fastener_size(t))?;
        let coarse = || {
            thread_table::lookup(ThreadStandard::IsoMetric, &format!("M{diameter}"))
                .ok()
                .map(|thread| thread.pitch)
        };
        let pitch = fine.or_else(coarse)?;
        let kernel = self.kernel();
        let mut shank: Option<Cylinder> = None;
        for face in kernel
            .faces(shape)
            .ok()?
            .iter()
            .filter(|f| f.surface == "cylinder")
        {
            let Some(name) = face.names.iter().find_map(|n| n.parse::<FaceName>().ok()) else {
                continue;
            };
            let Ok(cylinder) = kernel.face_cylinder(shape, &name) else {
                continue;
            };
            if cylinder.internal
                || !(cylinder.length.is_finite() && cylinder.length > 0.0)
                || (2.0 * cylinder.radius - diameter).abs() > SHANK_SHARE * diameter
            {
                continue;
            }
            if shank.as_ref().is_none_or(|s| cylinder.length > s.length) {
                shank = Some(cylinder);
            }
        }
        let shank = shank?;
        Some(Candidate {
            nominal: BoltNominal {
                source: BoltSource::Library,
                designation,
                diameter,
                length: Some(length),
                pitch,
            },
            origin: shank.axis.origin,
            direction: unit(shank.axis.direction)?,
            radius: shank.radius,
            length: shank.length,
        })
    }

    /// The modelled external threads of the thread features at the marker
    /// that worked, in the order of the timeline, each with its size (a
    /// custom thread's of its values) and the face it is on as it was before
    /// the thread.
    fn cut_threads(&self) -> Vec<CutThread<'_>> {
        let params = self.parameters();
        let mut found = Vec::new();
        for entry in self.features() {
            let FeatureDef::Thread(def) = &entry.def else {
                continue;
            };
            if !def.modeled || self.status(entry.uid) != Some(&FeatureStatus::Ok) {
                continue;
            }
            let data = match &def.custom {
                Some(custom) => params
                    .value(custom.major)
                    .zip(params.value(custom.pitch))
                    .and_then(|(major, pitch)| ThreadData::custom(major, pitch).ok()),
                None => def.thread.data().ok(),
            };
            let Some(data) = data else {
                continue;
            };
            for face in &def.faces {
                let threaded = self.body_before(entry.uid, face.body).and_then(|before| {
                    let wall = find_face(
                        self.kernel(),
                        before,
                        self.cut_walls_on(face.body),
                        &face.face,
                    )?;
                    let shank = self.kernel().face_cylinder(before, &wall).ok()?;
                    (!shank.internal).then_some((wall, shank))
                });
                let Some((wall, shank)) = threaded else {
                    continue;
                };
                found.push(CutThread {
                    by: entry.uid,
                    def,
                    data: data.clone(),
                    on: face.body,
                    wall: unsplit(&wall),
                    shank,
                });
            }
        }
        found
    }

    /// The shanks that modelled external threads make of a body: of the
    /// threads cut on it, on a body that was joined to it since
    /// (mitcad#7252) and on what it or a part of it is a copy of.
    fn threaded_bolts(&self, body: BodyUid, cut: &CutThreads<'_, K>) -> Vec<Candidate> {
        let Some(shape) = self.body_shape(body).filter(|_| !cut.threads.is_empty()) else {
            return Vec::new();
        };
        // The walls it has, each with those it is a copy of.
        let mut seen: HashSet<FaceName> = HashSet::new();
        let walls: Vec<Vec<FaceName>> = face_names(self.kernel(), shape)
            .iter()
            .flatten()
            .filter_map(|name| name.parse::<FaceName>().ok())
            .map(|face| wall_levels(&unsplit(&face)))
            .filter(|levels| seen.insert(levels[0].clone()))
            .collect();
        let mut bolts = Vec::new();
        for thread in &cut.threads {
            let mut named = false;
            for levels in &walls {
                if let Some(own) = levels.iter().position(|wall| *wall == thread.wall) {
                    named = true;
                    bolts.extend(self.shanks_on(body, thread, &levels[..own], cut));
                }
            }
            // (One with no face left that names it.)
            if !named && thread.on == body {
                bolts.extend(self.shanks_on(body, thread, &[], cut));
            }
        }
        bolts
    }

    /// The shanks that `thread` makes of `body` where its wall, or the copy
    /// of it that `copied` name, outermost first, each with those inside it,
    /// came to the body: where the moves, scales, joins and copiers since put
    /// it, as wide and as long as they made it, at the size the `threads`
    /// query lists there (mitcad#7249). None where a scale left it not round
    /// or the copies do not have the thread.
    fn shanks_on(
        &self,
        body: BodyUid,
        thread: &CutThread<'_>,
        copied: &[FaceName],
        cut: &CutThreads<'_, K>,
    ) -> Vec<Candidate> {
        let history = &cut.history;
        let copies: Vec<Copier> = copied
            .iter()
            .map(|wall| (wall.feature, wall.role.clone()))
            .collect();
        if !carry_thread(&self.state, &copies, thread.by) {
            return Vec::new();
        }
        let size = history
            .thread_scale(thread.by, body, &copies, &thread.wall)
            .and_then(|scale| match scale.diameters {
                1.0 => Some(thread.data.clone()),
                factor => scaled_thread_size(
                    thread.def.thread.standard,
                    thread.def.custom.as_ref(),
                    &thread.data,
                    factor,
                )
                .ok(),
            });
        let Some(size) = size else {
            return Vec::new();
        };
        // A pattern or mirror of features builds its copies again, from the
        // shank as it was made; what moved its body before is not in them.
        let rebuilt = copies.iter().rev();
        let rebuilt = rebuilt
            .take_while(|(copier, _)| history.copies_features(*copier))
            .count();
        let (whole, rebuilt) = copies.split_at(copies.len() - rebuilt);
        let built = rebuilt
            .iter()
            .rev()
            .try_fold(Transform::IDENTITY, |built, (copier, role)| {
                Some(history.copy_step(*copier, role, None)?.after(&built))
            });
        let Some(built) = built else {
            return Vec::new();
        };
        let (by, wall) = match rebuilt.first() {
            Some((copier, _)) => (*copier, &copied[whole.len()]),
            None => (thread.by, &thread.wall),
        };
        history
            .ways(by, body, whole, wall, &cut.before)
            .into_iter()
            .filter(|way| !rebuilt.is_empty() || way.body == thread.on)
            .filter_map(|way| {
                let (shank, _) = carried(&thread.shank, &way.moved?.after(&built))?;
                Some(Candidate {
                    nominal: BoltNominal {
                        source: BoltSource::Thread,
                        designation: size.designation.clone(),
                        diameter: size.major,
                        length: None,
                        pitch: size.pitch,
                    },
                    origin: shank.axis.origin,
                    direction: shank.axis.direction,
                    radius: shank.radius,
                    length: shank.length,
                })
            })
            .collect()
    }

    /// The pretension section of a candidate (the study's body `index`)
    /// whose shank passes through holes of at least two other study
    /// bodies; none otherwise.
    fn found_section(
        &self,
        bolt: &Candidate,
        index: usize,
        shapes: &[&K::Shape],
    ) -> Option<AxisSpec> {
        let kernel = self.kernel();
        let (axis, origin) = (bolt.direction, bolt.origin);
        // The lines reach past every study body along the axis.
        let mut low = f64::INFINITY;
        let mut high = f64::NEG_INFINITY;
        for shape in shapes {
            if let Ok(Some(bounds)) = kernel.bounding_box(shape) {
                for corner in bounds.corners() {
                    let t = dot(std::array::from_fn(|k| corner[k] - origin[k]), axis);
                    low = low.min(t);
                    high = high.max(t);
                }
            }
        }
        if !(low.is_finite() && high.is_finite()) {
            return None;
        }
        let (start, end) = (low - 1.0, high + 1.0);
        let (u, v) = across(axis)?;
        let off = PROBE_RADII * bolt.radius;
        // The axis, then the four lines around it.
        let offsets = [
            [0.0; 3],
            u.map(|x| x * off),
            u.map(|x| -x * off),
            v.map(|x| x * off),
            v.map(|x| -x * off),
        ];
        let segments: Vec<([f64; 3], [f64; 3])> = offsets
            .iter()
            .map(|offset| {
                let at = |t: f64| -> [f64; 3] {
                    std::array::from_fn(|k| origin[k] + offset[k] + t * axis[k])
                };
                (at(start), at(end))
            })
            .collect();
        // Where a body is on the axis, and where it surrounds it (on all
        // four lines), along the axis.
        let pieces = |shape: &K::Shape| -> Option<(Pieces, Pieces)> {
            let crossings = kernel.segments_crossings(shape, &segments).ok()?;
            if crossings.len() != segments.len() {
                return None;
            }
            let mut lines = crossings
                .iter()
                .map(|line| material_spans(line, start, end));
            let on_axis = lines.next()?;
            let around = lines.reduce(|a, b| intersect_spans(&a, &b))?;
            Some((on_axis, around))
        };
        let (shank, head) = pieces(shapes[index])?;
        // (Not where the shank was cut away since, nor on a body that one
        // was cut out of.)
        if intersect_spans(&shank, &[(0.0, bolt.length)]).is_empty() {
            return None;
        }
        let shank_low = shank.iter().map(|p| p.0).reduce(f64::min)?;
        let shank_high = shank.iter().map(|p| p.1).reduce(f64::max)?;
        let extent = [(shank_low, shank_high)];
        // Where the bolt itself is on the lines (its head) no other body
        // is clamped: a body there overlaps it.
        let wide = head.clone();
        let head = match (head.first(), head.last()) {
            (Some(first), Some(last)) => Some((first.0 + last.1) / 2.0),
            _ => None,
        };
        let floor = PIECE_SHARE * bolt.nominal.diameter;
        let mut clamped = Vec::new();
        for (other, shape) in shapes.iter().copied().enumerate() {
            if other == index {
                continue;
            }
            let Some((on_axis, around)) = pieces(shape) else {
                continue;
            };
            let surrounding = subtract_spans(&subtract_spans(&around, &on_axis), &wide);
            let kept: Vec<(f64, f64)> = intersect_spans(&surrounding, &extent)
                .into_iter()
                .filter(|(from, to)| to - from > floor)
                .collect();
            if !kept.is_empty() {
                clamped.push(kept);
            }
        }
        if clamped.len() < 2 {
            return None;
        }
        let t = section_along(&clamped, head)?;
        let direction = if head.is_none_or(|h| h >= t) {
            axis
        } else {
            axis.map(|x| -x)
        };
        Some(AxisSpec {
            origin: std::array::from_fn(|k| origin[k] + t * axis[k]),
            direction,
        })
    }
}
