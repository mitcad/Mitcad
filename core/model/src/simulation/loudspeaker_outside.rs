// SPDX-License-Identifier: MIT
//! Radiation of a loudspeaker study (mitcad#7998): the sound around the box
//! by boundary elements (`mitcad_acoustics::radiation`), every cone, port and
//! panel solved by itself so that the crossover needs no other solve. Here:
//! the problem made of the meshes and the study's surroundings, where the
//! sound is heard (straight in front, around the box to the sides and up),
//! what is kept — a stopped solve too, which goes on from there — and what
//! the sources do together at the speeds the drivers have.

use std::io;
use std::sync::Arc;

use mitcad_acoustics::radiation::{
    Directions, Estimate, baffled, coverage, directivity_index, estimate, field, panel_shares,
    power, read_results, together, write_results,
};
use mitcad_acoustics::{
    Air, Complex, Control, FrequencyResult, Method, Motion, Plane, RadiationProblem,
    RadiationResults, RadiationSettings, Surface, Symmetry, WallMode, Walls, level,
    solve_radiation,
};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::cache::ResultsFolder;
use super::loudspeaker::{RadiationMethod, StudyLoudspeaker, Surroundings, grid};
use super::loudspeaker_box::AirSide;
use super::loudspeaker_inside::{InsideResults, Phasors, complex, phasors};
use super::loudspeaker_inside::{read_packed, write_packed};
use super::loudspeaker_mesh::{Geometry, MOUTHS, Stand, looks_aside, meters};

/// The ending of the file the results are kept in.
pub const RESULTS_SUFFIX: &str = "loudspeaker-outside.bin";

/// The distance data sheets give a driver's level at, m.
const SHEET_DISTANCE: f64 = 1.0;
/// The surfaces' pressures are kept, for pictures around the box, up to the
/// frequency where they take this many bytes in all.
const KEPT_BYTES: f64 = 128e6;

/// What a source is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceKind {
    /// The study's driver or passive radiator by its place.
    Cone(usize),
    /// The study's port by its place.
    Port(usize),
    /// A panel as one way moves it.
    Panel { panel: usize, way: usize },
}

/// A source of sound on the box.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OutsideSource {
    pub kind: SourceKind,
    pub name: String,
    /// The air it pushes at 1 m/s, m³/s: its faces' area along its way.
    pub area: f64,
}

/// An endless wall or floor: a place on it and the way to the box's side, m.
type Side = [Vec3; 2];

/// The sound around the box solved.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct OutsideResults {
    pub key: String,
    /// The frequencies asked for, Hz.
    pub wanted: Vec<f64>,
    pub sources: Vec<OutsideSource>,
    /// The names of the panels that are on the outside.
    pub panels: Vec<String>,
    /// The air's density, kg/m³, and speed of sound, m/s.
    air: [f64; 2],
    floors: Vec<Side>,
    /// The middle the directions go out from, the way to the listener and the
    /// way up, m.
    pub center: Vec3,
    pub listening: Vec3,
    pub up: Vec3,
    /// Of the listener, and of the directivity, m.
    pub distances: [f64; 2],
    /// Degrees around the box, 0 to the listener.
    pub angles: Vec<f64>,
    /// By source and solved frequency: the pressure of a cone at 1 m/s in an
    /// endless wall 1 m before it, the way there left out of the phase, and
    /// at the listener. Empty of what is no cone.
    baffle: Vec<[Phasors; 2]>,
    pub notes: Vec<String>,
    #[serde(skip)]
    pub solved: RadiationResults,
}

/// Everything the solve is given besides the settings.
pub struct OutsideInput<'a> {
    pub key: String,
    pub values: &'a StudyLoudspeaker,
    /// By the study's driver.
    pub driver_names: &'a [String],
    pub geometry: &'a Geometry,
    pub surfaces: Vec<Surface>,
    /// The walls' movement, when it is among the sources.
    pub inside: Option<&'a InsideResults>,
}

/// Triangles with a pressure for each: the nodes (mm), the triangles and
/// the pressures.
type PressurePicture = (Vec<Vec3>, Vec<[u32; 3]>, Vec<Complex>);

/// The problem without its frequencies.
struct Setting {
    air: Air,
    surfaces: Vec<Surface>,
    sources: Vec<OutsideSource>,
    /// The groups of the panels that are on the outside.
    panels: Vec<u32>,
    floors: Vec<Side>,
    points: Vec<Vec3>,
    walls: Option<Arc<Walls>>,
    /// By way, wall mode and place on the inside's frequencies.
    speeds: Vec<Vec<Vec<Complex>>>,
    inside_frequencies: Vec<f64>,
    /// By source: the way its cone goes.
    directions: Vec<Vec3>,
}

/// The pressure's phase without the way to a point.
fn arrived(air: &Air, frequency: f64, distance: f64) -> Complex {
    Complex::from_polar(1.0, air.wave_number(frequency) * distance)
}

/// The place of a frequency in an ascending list that has it, if it does.
fn place_of(frequencies: &[f64], wanted: f64) -> Option<usize> {
    let after = frequencies.partition_point(|f| *f < wanted * (1.0 - 1e-6));
    (frequencies.get(after)? / wanted - 1.0)
        .abs()
        .lt(&1e-6)
        .then_some(after)
}

/// See [`loudspeaker_mesh::outward`](super::loudspeaker_mesh::outward).
fn outward(geometry: &Geometry, index: usize) -> Option<Vec3> {
    super::loudspeaker_mesh::outward(&geometry.air, &geometry.cones, index)
}

/// The way from the box to the listener: the study's own, else where its
/// first driver or port to a side goes. Refused in words when all go up or
/// down, for then only the user knows it.
pub fn listening(values: &StudyLoudspeaker, geometry: &Geometry) -> Result<Vec3, String> {
    values
        .listening
        .or_else(|| looks_aside(&geometry.air, &geometry.cones, values.air_and_walls.up))
        .and_then(v3::unit)
        .ok_or_else(|| {
            "every driver and port of the box goes up or down: choose the way to the listener in the study's settings"
                .to_owned()
        })
}

/// The area of a group's faces along a direction, m²; along their own
/// normals without one.
fn area_along(surface: &Surface, group: u32, direction: Option<Vec3>) -> f64 {
    (0..surface.triangles.len())
        .filter(|t| surface.groups[*t] == group)
        .map(|t| {
            let across = surface.cross(t);
            0.5 * direction.map_or_else(|| v3::norm(across), |d| v3::dot(across, d))
        })
        .sum()
}

/// The walls' surface and shapes as the radiation takes them.
fn walls_of(inside: &InsideResults) -> Walls {
    let view = &inside.view;
    let point = |p: &[f32; 3], scale: f64| p.map(|v| f64::from(v) * scale);
    Walls {
        nodes: view.wall_nodes.iter().map(|p| point(p, 1e-3)).collect(),
        triangles: view.wall_triangles.clone(),
        modes: view
            .wall_shapes
            .iter()
            .map(|shape| WallMode {
                // Of these only the shape counts here: the speeds are known.
                frequency: 1.0,
                mass: 1.0,
                loss: 0.0,
                shape: shape.iter().map(|u| point(u, 1.0)).collect(),
            })
            .collect(),
    }
}

impl Setting {
    fn new(input: &OutsideInput<'_>, results: &OutsideResults) -> Result<Self, String> {
        let geometry = input.geometry;
        let surfaces = input.surfaces.clone();
        let finest = surfaces.last().ok_or("the box has no outside")?;
        let has = |group: u32| finest.groups.contains(&group);
        let mut sources = Vec::new();
        let mut directions = Vec::new();
        for (index, name) in input.driver_names.iter().enumerate() {
            let Some(direction) = outward(geometry, index).filter(|_| has(index as u32)) else {
                continue;
            };
            sources.push(OutsideSource {
                kind: SourceKind::Cone(index),
                name: name.clone(),
                area: area_along(finest, index as u32, Some(direction)),
            });
            directions.push(direction);
        }
        for (index, port) in input.values.ports.iter().enumerate() {
            let group = MOUTHS + index as u32;
            if has(group) {
                sources.push(OutsideSource {
                    kind: SourceKind::Port(index),
                    name: port.name.clone(),
                    area: area_along(finest, group, None),
                });
                directions.push(geometry.air.ports[index].out);
            }
        }
        if sources.is_empty() {
            return Err("no cone and no port is on the outside of the box".to_owned());
        }
        let mut walls = None;
        let mut speeds = Vec::new();
        let mut inside_frequencies = Vec::new();
        if let Some(inside) = input.inside.filter(|inside| inside.walls_moved) {
            walls = Some(Arc::new(walls_of(inside)));
            inside_frequencies.clone_from(&inside.frequencies);
            for (way, own) in inside.ways.iter().enumerate() {
                speeds.push(own.walls.iter().map(|mode| complex(mode)).collect());
                for (panel, own) in geometry.panels.iter().filter(|p| has(p.group)).enumerate() {
                    sources.push(OutsideSource {
                        kind: SourceKind::Panel { panel, way },
                        name: own.name.clone(),
                        area: area_along(finest, own.group, None),
                    });
                    directions.push([0.0; 3]);
                }
            }
        }
        let panels = geometry.panels.iter().map(|p| p.group);
        Ok(Self {
            air: input.values.air(),
            panels: panels.filter(|group| has(*group)).collect(),
            sources,
            floors: results.floors.clone(),
            points: results.points()?,
            walls,
            speeds,
            inside_frequencies,
            directions,
            surfaces,
        })
    }

    fn motion(&self, source: usize, frequencies: &[f64]) -> Motion {
        match self.sources[source].kind {
            SourceKind::Cone(index) => Motion::Piston {
                groups: vec![index as u32],
                direction: self.directions[source],
            },
            SourceKind::Port(index) => Motion::Mouth {
                groups: vec![MOUTHS + index as u32],
            },
            SourceKind::Panel { panel, way } => {
                let speeds = self.speeds[way]
                    .iter()
                    .map(|mode| {
                        frequencies
                            .iter()
                            // The walls' movement is known as high as they
                            // are solved; above that they are at rest.
                            .map(|f| {
                                place_of(&self.inside_frequencies, *f)
                                    .and_then(|at| mode.get(at).copied())
                                    .unwrap_or_default()
                            })
                            .collect()
                    })
                    .collect();
                Motion::Walls {
                    groups: vec![self.panels[panel]],
                    walls: self.walls.clone().unwrap_or_default(),
                    speeds: Arc::new(speeds),
                }
            }
        }
    }

    fn problem(&self, frequencies: &[f64]) -> RadiationProblem {
        RadiationProblem {
            air: self.air,
            surfaces: self.surfaces.clone(),
            sources: (0..self.sources.len())
                .map(|source| self.motion(source, frequencies))
                .collect(),
            frequencies: frequencies.to_vec(),
            floors: self.floors.iter().map(plane).collect(),
            symmetry: Symmetry::Find,
            points: self.points.clone(),
        }
    }

    /// The highest of the frequencies up to which the surfaces are kept.
    fn kept_up_to(&self, frequencies: &[f64]) -> f64 {
        let edges: Vec<f64> = self.surfaces.iter().map(Surface::longest_edge).collect();
        let mut bytes = 0.0;
        let mut highest = 0.0;
        for f in frequencies {
            let longest = self.air.wavelength(*f)
                / settings_of(RadiationMethod::Auto).elements_per_wavelength;
            let triangles = edges.iter().position(|edge| *edge <= longest).map_or_else(
                || {
                    let last = edges.len() - 1;
                    let times = (edges[last] / longest).log2().ceil().exp2();
                    self.surfaces[last].triangles.len() as f64 * times * times
                },
                |fits| self.surfaces[fits].triangles.len() as f64,
            );
            // A pressure and a speed of each source, and the triangle.
            bytes += triangles * (32.0 * self.sources.len() as f64 + 32.0);
            if bytes > KEPT_BYTES {
                break;
            }
            highest = *f;
        }
        highest
    }
}

fn plane(side: &Side) -> Plane {
    Plane {
        point: side[0],
        normal: side[1],
    }
}

fn settings_of(method: RadiationMethod) -> RadiationSettings {
    RadiationSettings {
        method: match method {
            RadiationMethod::Auto => Method::Auto,
            RadiationMethod::Direct => Method::Direct,
            RadiationMethod::Iterative => Method::Iterative,
        },
        ..RadiationSettings::default()
    }
}

/// The frequencies a study asks for, Hz.
pub fn wanted(values: &StudyLoudspeaker) -> Vec<f64> {
    let radiation = &values.radiation;
    grid(radiation.lowest, radiation.highest, radiation.per_octave)
}

/// The walls and floors a study's box stands at, m: the wall upright behind
/// its front, or behind it from the listener when no driver tells its front.
fn floors(
    values: &StudyLoudspeaker,
    geometry: &Geometry,
    surface: &Surface,
    listening: Vec3,
) -> Vec<Side> {
    let up = v3::unit(values.air_and_walls.up).unwrap_or([0.0, 0.0, 1.0]);
    let ahead = looks_aside(&geometry.air, &geometry.cones, up).unwrap_or(listening);
    let front = Stand::new(ahead, up).map_or(ahead, |stand| stand.front);
    let lowest = |way: Vec3| -> Side {
        let least = surface
            .nodes
            .iter()
            .min_by(|a, b| v3::dot(**a, way).total_cmp(&v3::dot(**b, way)));
        [least.copied().unwrap_or_default(), way]
    };
    match values.surroundings {
        Surroundings::Open => Vec::new(),
        Surroundings::Floor => vec![lowest(up)],
        Surroundings::Wall => vec![lowest(front)],
        Surroundings::FloorAndWall => vec![lowest(up), lowest(front)],
    }
}

impl OutsideResults {
    /// Results without a solved frequency.
    fn empty(input: &OutsideInput<'_>) -> Result<Self, String> {
        let values = input.values;
        let geometry = input.geometry;
        let surface = input.surfaces.last().ok_or("the box has no outside")?;
        let looking: Vec<(Vec3, Vec3)> = (0..geometry.cones.len())
            .filter_map(|index| Some((meters(geometry.cones[index].0), outward(geometry, index)?)))
            .collect();
        let first = looking
            .first()
            .copied()
            .or_else(|| {
                // Not a port between two chambers.
                let mut ports = geometry.air.ports.iter();
                let port = ports.find(|port| port.to == AirSide::Outside)?;
                Some((meters(port.mouth), port.out))
            })
            .ok_or("no cone and no port is on the outside of the box")?;
        let listening = listening(values, geometry)?;
        // The middle of the cones the listener sees.
        let seen: Vec<Vec3> = looking
            .iter()
            .filter(|(_, way)| v3::dot(*way, listening) > 0.5)
            .map(|(at, _)| *at)
            .collect();
        let center = if seen.is_empty() {
            first.0
        } else {
            v3::scale(
                seen.iter().fold([0.0; 3], |sum, p| v3::add(sum, *p)),
                1.0 / seen.len() as f64,
            )
        };
        let air = values.air();
        Ok(Self {
            key: input.key.clone(),
            wanted: wanted(values),
            panels: geometry
                .panels
                .iter()
                .filter(|p| surface.groups.contains(&p.group))
                .map(|p| p.name.clone())
                .collect(),
            air: [air.density, air.sound_speed],
            floors: floors(values, geometry, surface, listening),
            center,
            listening,
            up: values.air_and_walls.up,
            distances: [values.distance * 1e-3, values.radiation.distance * 1e-3],
            angles: Directions::circle(values.radiation.angle_step),
            ..Self::default()
        })
    }

    fn air(&self) -> Air {
        Air {
            density: self.air[0],
            sound_speed: self.air[1],
        }
    }

    fn directions(&self, distance: f64) -> Result<Directions, String> {
        Directions::new(self.center, self.listening, self.up, distance).map_err(|e| e.to_string())
    }

    /// Where the sound is wanted: the listener, then the circle to the sides,
    /// then the one up and down.
    fn points(&self) -> Result<Vec<Vec3>, String> {
        let mut out = vec![self.directions(self.distances[0])?.axis()];
        let around = self.directions(self.distances[1])?;
        out.extend(around.horizontal(&self.angles));
        out.extend(around.vertical(&self.angles));
        Ok(out)
    }

    /// Whether a point is on the box's side of every wall and floor.
    fn is_heard(&self, p: Vec3) -> bool {
        self.floors
            .iter()
            .all(|[at, normal]| v3::dot(v3::sub(p, *at), *normal) >= -1e-9)
    }

    /// How many of the frequencies asked for are solved.
    pub fn done(&self) -> usize {
        self.wanted
            .iter()
            .filter(|f| {
                self.solved
                    .solved
                    .iter()
                    .any(|one| (one.frequency / **f - 1.0).abs() < 1e-6)
            })
            .count()
    }

    pub fn is_complete(&self) -> bool {
        self.done() == self.wanted.len()
    }

    /// Writes the results, whole or not at all.
    pub fn write(&self, folder: &ResultsFolder) -> io::Result<std::path::PathBuf> {
        let bytes = write_results(&self.solved);
        write_packed(folder, &self.key, RESULTS_SUFFIX, self, &bytes)
    }

    /// Reads the results of a key; None when the folder has none.
    pub fn read(folder: &ResultsFolder, key: &str) -> io::Result<Option<Self>> {
        let Some((mut out, bytes)) = read_packed::<Self>(folder, key, RESULTS_SUFFIX)? else {
            return Ok(None);
        };
        let damaged = |why: String| io::Error::new(io::ErrorKind::InvalidData, why);
        out.solved = read_results(&bytes)
            .map_err(|e| damaged(format!("the results file of {key} is damaged: {e}")))?;
        let solved = out.solved.solved.len();
        let fits = out.key == key
            && out.baffle.len() == out.sources.len()
            && out
                .baffle
                .iter()
                .flatten()
                .all(|curve| curve.is_empty() || curve.len() == solved);
        if !fits {
            return Err(damaged(format!("the results file of {key} is damaged")));
        }
        Ok(Some(out))
    }
}

/// What a solve will take, with the problem as it stands.
pub fn estimate_outside(input: &OutsideInput<'_>, control: &Control) -> Result<Estimate, String> {
    let empty = OutsideResults::empty(input)?;
    let setting = Setting::new(input, &empty)?;
    estimate(
        &setting.problem(&empty.wanted),
        &settings_of(input.values.radiation.method),
        control,
    )
    .map_err(|e| e.to_string())
}

/// Solves the frequencies the study asks for that `before` has not. `keep` is
/// given what is solved so far after each frequency; a stop is no error: what
/// is solved comes back.
pub fn solve_outside(
    input: &OutsideInput<'_>,
    before: Option<&OutsideResults>,
    control: &Control,
    keep: &mut dyn FnMut(&OutsideResults),
) -> Result<OutsideResults, String> {
    let words = |e: mitcad_acoustics::AcousticsError| e.to_string();
    let mut results = OutsideResults::empty(input)?;
    let setting = Setting::new(input, &results)?;
    results.sources.clone_from(&setting.sources);
    results.baffle = vec![Default::default(); setting.sources.len()];
    if let Some(before) = before.filter(|before| results.goes_on_from(before)) {
        results.baffle.clone_from(&before.baffle);
        results.solved = before.solved.clone();
    }
    let wanted = results.wanted.clone();
    let kept = setting.kept_up_to(&wanted);
    let (low, high): (Vec<f64>, Vec<f64>) = wanted.iter().copied().partition(|f| *f <= kept);
    let mut stopped = false;
    for (frequencies, keep_surfaces) in [(low, true), (high, false)] {
        if frequencies.is_empty() || stopped {
            continue;
        }
        let problem = setting.problem(&frequencies);
        let settings = RadiationSettings {
            keep_surfaces,
            ..settings_of(input.values.radiation.method)
        };
        let so_far = std::mem::take(&mut results.solved);
        // What is ready is shown at once; the solver has the rest.
        let mut shown = OutsideResults {
            solved: so_far.clone(),
            ..results.clone()
        };
        let mut one_ready = |one: &FrequencyResult| {
            shown.take(one, &setting);
            keep(&shown);
        };
        let solved =
            solve_radiation(&problem, &settings, control, so_far, &mut one_ready).map_err(words)?;
        results.baffle.clone_from(&shown.baffle);
        stopped = !solved.complete;
        results.solved = solved;
    }
    results.solved.complete = results.is_complete();
    Ok(results)
}

impl OutsideResults {
    /// Puts a solved frequency in its place, with what each cone would give
    /// in an endless wall.
    fn take(&mut self, one: &FrequencyResult, setting: &Setting) {
        let list = &mut self.solved.solved;
        let at = list.partition_point(|other| other.frequency < one.frequency);
        list.insert(at, one.clone());
        let Some(surface) = setting.surfaces.last() else {
            return;
        };
        let f = one.frequency;
        for (source, curves) in self.baffle.iter_mut().enumerate() {
            if !matches!(setting.sources[source].kind, SourceKind::Cone(_)) {
                continue;
            }
            let motion = setting.motion(source, &[f]);
            let middle = middle_of(surface, &motion);
            let before = v3::add_scaled(middle, setting.directions[source], SHEET_DISTANCE);
            let points = [before, setting.points[0]];
            let heard = baffled(&setting.air, surface, &motion, f, 0, &points);
            let near = heard[0] * arrived(&setting.air, f, SHEET_DISTANCE);
            curves[0].insert(at, phasors(&[near])[0]);
            curves[1].insert(at, phasors(&[heard[1]])[0]);
        }
    }
}

/// The middle of a cone's faces, m.
fn middle_of(surface: &Surface, motion: &Motion) -> Vec3 {
    let Motion::Piston { groups, .. } = motion else {
        return [0.0; 3];
    };
    let (mut sum, mut whole) = ([0.0; 3], 0.0);
    for t in 0..surface.triangles.len() {
        if groups.contains(&surface.groups[t]) {
            let area = v3::norm(surface.cross(t));
            sum = v3::add_scaled(sum, surface.centroid(t), area);
            whole += area;
        }
    }
    v3::scale(sum, 1.0 / whole.max(f64::MIN_POSITIVE))
}

/// How fast a way moves the sources, for 1 V at its drivers.
#[derive(Debug, Clone, Default)]
pub struct WayMotion {
    /// By the study's driver and solved frequency: the air its cone pushes
    /// into the open, m³/s, or, where a measured curve takes the model's
    /// place, the pressure it gives 1 m before an endless wall, Pa.
    pub cones: Vec<Vec<ConeMotion>>,
    /// By port: the air it pushes into the open, m³/s.
    pub ports: Vec<Vec<Complex>>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ConeMotion {
    Flow(Complex),
    Measured(Complex),
}

/// What is heard of the ways, for 1 V at each one's drivers.
pub struct Heard {
    /// By way, point and solved frequency, Pa: what the crossover adds.
    pub pressure: Vec<Vec<Vec<Complex>>>,
    /// By way, solved frequency and source: the sources' speeds.
    speeds: Vec<Vec<Vec<Complex>>>,
}

/// The directivity and the power of the whole loudspeaker, by solved
/// frequency.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Sound {
    /// Hz.
    pub frequencies: Vec<f64>,
    /// dB at the listener, and the phase there without the way, degrees.
    pub level: Vec<f64>,
    pub phase: Vec<f64>,
    /// The sound power, dB over 1 pW.
    pub power: Vec<f64>,
    /// dB.
    pub directivity_index: Vec<f64>,
    /// Degrees.
    pub angles: Vec<f64>,
    /// dB at the directivity's distance by angle, to the sides and up; none
    /// behind a wall or under the floor.
    pub horizontal: Vec<Vec<Option<f64>>>,
    pub vertical: Vec<Vec<Option<f64>>>,
    /// The angles to the left and right, then down and up, within which the
    /// level stays within 6 dB of the one straight ahead.
    pub coverage: Vec<[Option<f64>; 4]>,
    /// By cone: what the box makes of it for the listener beside an endless
    /// wall, dB.
    pub edges: Vec<EdgeCurve>,
    /// The panels' sound beside the drivers' for the listener.
    pub panels: Vec<PanelCurve>,
    /// Of all panels together, dB.
    pub walls: Vec<Option<f64>>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EdgeCurve {
    pub name: String,
    pub level: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelCurve {
    pub name: String,
    /// dB beside the drivers and ports together; none where the walls'
    /// movement is not known.
    pub share: Vec<Option<f64>>,
}

/// One picowatt.
const PICOWATT: f64 = 1e-12;

impl OutsideResults {
    /// The solved frequencies, Hz.
    pub fn frequencies(&self) -> Vec<f64> {
        self.solved.solved.iter().map(|one| one.frequency).collect()
    }

    /// The speeds of the sources and the pressure at every point for each
    /// way.
    pub fn heard(&self, ways: &[WayMotion]) -> Heard {
        let none = Complex::new(0.0, 0.0);
        let speeds: Vec<Vec<Vec<Complex>>> = ways
            .iter()
            .enumerate()
            .map(|(way, motion)| {
                (0..self.solved.solved.len())
                    .map(|at| {
                        self.sources
                            .iter()
                            .enumerate()
                            .map(|(index, source)| match source.kind {
                                SourceKind::Cone(cone) => match motion.cones[cone][at] {
                                    ConeMotion::Flow(flow) => flow / source.area,
                                    ConeMotion::Measured(pressure) => {
                                        let [re, im] = self.baffle[index][0][at];
                                        pressure / Complex::new(re, im)
                                    }
                                },
                                SourceKind::Port(port) => motion.ports[port][at] / source.area,
                                SourceKind::Panel { way: own, .. } if own == way => {
                                    Complex::new(1.0, 0.0)
                                }
                                SourceKind::Panel { .. } => none,
                            })
                            .collect()
                    })
                    .collect()
            })
            .collect();
        let points = self
            .solved
            .solved
            .first()
            .and_then(|one| one.pressure.first())
            .map_or(0, Vec::len);
        let pressure = speeds
            .iter()
            .map(|own| {
                let by_frequency: Vec<Vec<Complex>> = self
                    .solved
                    .solved
                    .iter()
                    .zip(own)
                    .map(|(one, speeds)| together(one, speeds))
                    .collect();
                (0..points)
                    .map(|p| by_frequency.iter().map(|all| all[p]).collect())
                    .collect()
            })
            .collect();
        Heard { pressure, speeds }
    }

    /// Whether what `before` has solved counts here: the same sources, however
    /// they are named now. A finer mesh of the same faces has a little other
    /// area.
    fn goes_on_from(&self, before: &OutsideResults) -> bool {
        let same = |(old, new): (&OutsideSource, &OutsideSource)| {
            old.kind == new.kind && (old.area - new.area).abs() <= 0.01 * new.area.abs()
        };
        before.key == self.key
            && before.sources.len() == self.sources.len()
            && before.sources.iter().zip(&self.sources).all(same)
    }

    /// The speeds of the sources when each way's drivers get such volts.
    fn driven(&self, heard: &Heard, volts: &[Vec<Complex>], at: usize) -> Vec<Complex> {
        (0..self.sources.len())
            .map(|source| {
                heard
                    .speeds
                    .iter()
                    .zip(volts)
                    .map(|(own, volts)| own[at][source] * volts[at])
                    .sum()
            })
            .collect()
    }

    /// The whole loudspeaker's sound. `pressure` is what the crossover's sum
    /// gives at every point, `volts` each way's drivers' by solved frequency,
    /// `inside_up_to` the highest frequency the walls' movement is known at.
    pub fn sound(
        &self,
        heard: &Heard,
        pressure: &[Vec<Complex>],
        volts: &[Vec<Complex>],
        inside_up_to: f64,
    ) -> Result<Sound, String> {
        let air = self.air();
        let points = self.points()?;
        let is_heard: Vec<bool> = points.iter().map(|p| self.is_heard(*p)).collect();
        let frequencies = self.frequencies();
        let count = self.angles.len();
        let one_circle = |first: usize, at: usize| -> Vec<Option<f64>> {
            (first..first + count)
                .map(|p| is_heard[p].then(|| level(pressure[p][at])))
                .collect()
        };
        let direct: Vec<usize> = (0..self.sources.len())
            .filter(|s| !matches!(self.sources[*s].kind, SourceKind::Panel { .. }))
            .collect();
        let mut out = Sound {
            angles: self.angles.clone(),
            edges: Vec::new(),
            panels: self
                .panels
                .iter()
                .enumerate()
                .filter(|(panel, _)| !self.of_panel(*panel).is_empty())
                .map(|(_, name)| PanelCurve {
                    name: name.clone(),
                    share: Vec::new(),
                })
                .collect(),
            ..Sound::default()
        };
        let panels: Vec<Vec<usize>> = (0..self.panels.len())
            .map(|panel| self.of_panel(panel))
            .filter(|own| !own.is_empty())
            .collect();
        let mut arrived_pressure = Vec::with_capacity(frequencies.len());
        for (at, one) in self.solved.solved.iter().enumerate() {
            let f = one.frequency;
            let speeds = self.driven(heard, volts, at);
            let ahead = pressure[0][at];
            arrived_pressure.push(ahead * arrived(&air, f, self.distances[0]));
            out.level.push(level(ahead));
            let watts = power(one, &speeds);
            out.power
                .push(10.0 * (watts / PICOWATT).max(f64::MIN_POSITIVE).log10());
            out.directivity_index
                .push(directivity_index(&air, ahead, self.distances[0], watts));
            let (aside, above) = (one_circle(1, at), one_circle(1 + count, at));
            let within = |levels: &[Option<f64>]| {
                let shown: Vec<f64> = levels.iter().map(|l| l.unwrap_or(-300.0)).collect();
                coverage(&self.angles, &shown)
            };
            let ([left, right], [down, up]) = (within(&aside), within(&above));
            out.coverage.push([left, right, down, up]);
            out.horizontal.push(aside);
            out.vertical.push(above);
            // A panel is one source for each way: together they are the
            // panel's.
            let known = f <= inside_up_to * (1.0 + 1e-6) && !panels.is_empty();
            for (curve, own) in out.panels.iter_mut().zip(&panels) {
                let share = panel_shares(one, &speeds, &direct, own, Some(0)).all;
                curve
                    .share
                    .push((known && share.is_finite()).then_some(share));
            }
            let every = panels.concat();
            let all = panel_shares(one, &speeds, &direct, &every, Some(0)).all;
            out.walls.push((known && all.is_finite()).then_some(all));
        }
        for (source, own) in self.sources.iter().enumerate() {
            if !matches!(own.kind, SourceKind::Cone(_)) {
                continue;
            }
            out.edges.push(EdgeCurve {
                name: own.name.clone(),
                level: self
                    .solved
                    .solved
                    .iter()
                    .zip(&self.baffle[source][1])
                    .map(|(one, [re, im])| {
                        let wall = Complex::new(*re, *im);
                        level(one.pressure[source][0]) - level(wall)
                    })
                    .collect(),
            });
        }
        out.phase = mitcad_acoustics::unwrapped_phase(&arrived_pressure);
        out.frequencies = frequencies;
        Ok(out)
    }

    /// The point of an angle of the directivity, among those a sum is given
    /// at: to the side (negative to the left) or, `vertical`, up. None of an
    /// angle that was not solved, or behind a wall.
    pub fn point_at(&self, vertical: bool, degrees: f64) -> Option<usize> {
        let at = self
            .angles
            .iter()
            .position(|own| (own - degrees).abs() < 0.01)?;
        let place = 1 + at + if vertical { self.angles.len() } else { 0 };
        let points = self.points().ok()?;
        self.is_heard(*points.get(place)?).then_some(place)
    }

    /// The level, dB, and the phase without the way there, degrees, of the
    /// pressures at an angle of the directivity by solved frequency. They are
    /// solved at the directivity's distance and given at the listener's, as
    /// the level straight ahead is, so that the files of Save Response stand
    /// beside each other: far from the box a sound falls as the distance grows.
    pub fn curve_at_angle(&self, pressure: &[Complex]) -> (Vec<f64>, Vec<f64>) {
        let air = self.air();
        let nearer = self.distances[1] / self.distances[0];
        let here: Vec<Complex> = pressure
            .iter()
            .zip(&self.solved.solved)
            .map(|(p, one)| p * arrived(&air, one.frequency, self.distances[1]) * nearer)
            .collect();
        (
            here.iter().map(|p| level(*p)).collect(),
            mitcad_acoustics::unwrapped_phase(&here),
        )
    }

    /// The sources of a panel, one for each way.
    fn of_panel(&self, wanted: usize) -> Vec<usize> {
        (0..self.sources.len())
            .filter(|s| {
                matches!(self.sources[*s].kind, SourceKind::Panel { panel, .. } if panel == wanted)
            })
            .collect()
    }

    /// The solved frequency nearest to one, among those with their surface
    /// kept.
    pub fn pictured(&self, frequency: f64) -> Option<usize> {
        let away = |at: usize| (self.solved.solved[at].frequency / frequency).ln().abs();
        (0..self.solved.solved.len())
            .filter(|at| self.solved.solved[*at].surface.is_some())
            .min_by(|a, b| away(*a).total_cmp(&away(*b)))
    }

    /// The highest frequency a picture can be made at, Hz.
    pub fn pictured_up_to(&self) -> Option<f64> {
        let solved = self.solved.solved.iter().rev();
        solved
            .filter(|one| one.surface.is_some())
            .map(|one| one.frequency)
            .next()
    }

    /// The pressure at points around the box (mm), Pa, at a solved
    /// frequency's place; None at a point behind a wall or under the floor.
    pub fn around(
        &self,
        heard: &Heard,
        volts: &[Vec<Complex>],
        at: usize,
        points: &[Vec3],
        control: &Control,
    ) -> Result<Vec<Option<Complex>>, String> {
        let one = &self.solved.solved[at];
        let surface = one
            .surface
            .as_ref()
            .ok_or("no picture can be made around the box at so high a frequency")?;
        let problem = RadiationProblem {
            air: self.air(),
            surfaces: Vec::new(),
            sources: Vec::new(),
            frequencies: Vec::new(),
            floors: self.floors.iter().map(plane).collect(),
            symmetry: Symmetry::None,
            points: Vec::new(),
        };
        let places: Vec<Vec3> = points.iter().map(|p| meters(*p)).collect();
        let by_source =
            field(&problem, surface, one.frequency, &places, control).map_err(|e| e.to_string())?;
        let speeds = self.driven(heard, volts, at);
        Ok(places
            .iter()
            .enumerate()
            .map(|(p, place)| {
                self.is_heard(*place).then(|| {
                    by_source
                        .iter()
                        .zip(&speeds)
                        .map(|(pressure, speed)| pressure[p] * speed)
                        .sum()
                })
            })
            .collect())
    }

    /// The pressure on the box's outside at a solved frequency's place.
    pub fn on_the_box(
        &self,
        heard: &Heard,
        volts: &[Vec<Complex>],
        at: usize,
    ) -> Option<PressurePicture> {
        let surface = self.solved.solved[at].surface.as_ref()?;
        let speeds = self.driven(heard, volts, at);
        let pressure = (0..surface.surface.triangles.len())
            .map(|t| {
                surface
                    .pressure
                    .iter()
                    .zip(&speeds)
                    .map(|(own, speed)| own[t] * speed)
                    .sum()
            })
            .collect();
        Some((
            surface
                .surface
                .nodes
                .iter()
                .map(|p| v3::scale(*p, 1e3))
                .collect(),
            surface.surface.triangles.clone(),
            pressure,
        ))
    }
}

#[cfg(test)]
#[path = "loudspeaker_outside_tests.rs"]
mod tests;
