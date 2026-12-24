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
//!   as it was before the thread, its size the thread's;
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

use super::{Document, ModelError, invalid};
use crate::FeatureStatus;
use crate::features::thread_table::{self, ThreadStandard};
use crate::features::{FeatureDef, ThreadData};
use crate::ids::BodyUid;
use crate::kernel::{Cylinder, Kernel};
use crate::simulation::bolt_finder::{
    BoltNominal, BoltSource, FoundBolt, fastener_size, intersect_spans, material_spans,
    merge_found_bolts, section_along, subtract_spans,
};
use crate::simulation::bolts::StudyBolt;
use crate::simulation::{AxisSpec, SimulationStudy, StudyBody};
use crate::topo::FaceName;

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
/// (a point on it, its unit direction) and radius.
struct Candidate {
    nominal: BoltNominal,
    origin: [f64; 3],
    direction: [f64; 3],
    radius: f64,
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
        for (index, body) in study.bodies.iter().enumerate() {
            let Some(candidate) = self.bolt_candidate(body, shapes[index]) else {
                continue;
            };
            if let Some(section) = self.found_section(&candidate, index, &shapes) {
                found.push(FoundBolt {
                    body: body.body,
                    occurrence: body.occurrence.clone(),
                    nominal: candidate.nominal,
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

    /// The body as a bolt: an inserted library fastener, else a body with a
    /// modelled external thread. `shape` is the body placed in the design;
    /// the thread's shank, read from the body before the thread in its
    /// component's coordinates, is placed there too (mitcad#3883).
    fn bolt_candidate(&self, body: &StudyBody, shape: &K::Shape) -> Option<Candidate> {
        self.library_bolt(body.body, shape).or_else(|| {
            let placement = self.simulation_body_placement(body);
            let candidate = self.threaded_bolt(body.body)?;
            Some(Candidate {
                origin: placement.apply_point(candidate.origin),
                direction: unit(placement.apply_vector(candidate.direction))?,
                ..candidate
            })
        })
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
        })
    }

    /// A body with a modelled external thread (a thread feature at the
    /// marker that worked): its size the thread's (a custom thread's of its
    /// values), its shank the threaded face as it was before the thread.
    fn threaded_bolt(&self, body: BodyUid) -> Option<Candidate> {
        let params = self.parameters();
        self.features()
            .filter(|entry| self.status(entry.uid) == Some(&FeatureStatus::Ok))
            .find_map(|entry| {
                let FeatureDef::Thread(def) = &entry.def else {
                    return None;
                };
                if !def.modeled {
                    return None;
                }
                let data = match &def.custom {
                    Some(custom) => {
                        ThreadData::custom(params.value(custom.major)?, params.value(custom.pitch)?)
                            .ok()?
                    }
                    None => def.thread.data().ok()?,
                };
                def.faces
                    .iter()
                    .filter(|face| face.body == body)
                    .find_map(|face| {
                        let before = self.body_before(entry.uid, body)?;
                        let cylinder = self.kernel().face_cylinder(before, &face.face).ok()?;
                        if cylinder.internal {
                            return None;
                        }
                        Some(Candidate {
                            nominal: BoltNominal {
                                source: BoltSource::Thread,
                                designation: data.designation.clone(),
                                diameter: data.major,
                                length: None,
                                pitch: data.pitch,
                            },
                            origin: cylinder.axis.origin,
                            direction: unit(cylinder.axis.direction)?,
                            radius: cylinder.radius,
                        })
                    })
            })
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
