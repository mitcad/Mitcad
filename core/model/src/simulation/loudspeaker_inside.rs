// SPDX-License-Identifier: MIT
//! Air and Walls of a loudspeaker study (mitcad#7998): the air inside solved
//! by finite elements together with the walls' modes, the cones, the ports
//! and the drivers' circuit (`mitcad_acoustics::cavity`), and what is kept
//! of it: each way's response for 1 V, the standing waves, the walls' modes
//! and how much each panel moves, and what the pictures are made of — the
//! pressure anywhere in the air and the walls' movement at any of the
//! frequencies.

use std::io;

use mitcad_acoustics::{
    Absorber, Cavity, CavityChannel, CavityDriver, CavityInput, CavityRadiator, Complex, Control,
    Mouth, Opening, PortEnd, Walls,
};
use mitcad_vec3::{self as v3, Vec3};
use serde::{Deserialize, Serialize};

use super::cache::ResultsFolder;
use super::loudspeaker::{MOST_PER_OCTAVE, StudyLoudspeaker, grid};
use super::loudspeaker_box::AirSide;
use super::loudspeaker_mesh::{Geometry, MOUTHS, meters};
use super::loudspeaker_response::{BoxSetup, Slot};

/// The ending of the file the results are kept in.
pub const RESULTS_SUFFIX: &str = "loudspeaker-inside.bin";

/// The lowest frequency, Hz.
const FROM: f64 = 20.0;
/// The most of the standing waves and of the walls' modes that are listed.
const LISTED: usize = 60;

/// Complex numbers as the file has them: real and imaginary parts.
pub type Phasors = Vec<[f64; 2]>;

pub fn phasors(values: &[Complex]) -> Phasors {
    values.iter().map(|z| [z.re, z.im]).collect()
}

pub fn complex(values: &[[f64; 2]]) -> Vec<Complex> {
    values
        .iter()
        .map(|[re, im]| Complex::new(*re, *im))
        .collect()
}

fn tables(values: &[Vec<Complex>]) -> Vec<Phasors> {
    values.iter().map(|one| phasors(one)).collect()
}

/// What one way does to the box, for 1 V at its drivers. Each list runs
/// along the frequencies.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InsideWay {
    pub name: String,
    /// Ω.
    pub impedance: Phasors,
    /// Pa at the study's distance.
    pub pressure: Phasors,
    /// By the study's driver: its cone's speed the way it looks, m/s.
    pub cones: Vec<Phasors>,
    /// By port: the mean speed of the air out of its mouth, m/s; empty of a
    /// port between two chambers.
    pub mouths: Vec<Phasors>,
    /// By wall mode.
    pub walls: Vec<Phasors>,
    /// By panel: how fast it moves square to itself, the root mean square
    /// over it, m/s.
    pub panels: Vec<Vec<f64>>,
    /// By shape of the air's pressure ([`InsideView::shapes`]).
    pub(super) air: Vec<Phasors>,
}

/// A standing wave of the air.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StandingRow {
    /// Hz.
    pub frequency: f64,
    /// How strongly the cone that meets it the most does, 0 to 1, and its
    /// driver.
    pub meets: f64,
    pub driver: String,
    /// The same of the port to the outside that meets it the most; none
    /// without such a port.
    pub port_meets: Option<f64>,
    pub port: Option<String>,
}

/// A resonance of the air with its ports open.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OpenRow {
    /// Hz.
    pub frequency: f64,
    /// The port whose air has the largest part in it, one between two chambers
    /// too.
    pub port: String,
    /// Whether it is a tuning of the box.
    pub tuning: bool,
}

/// A mode of the walls.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallRow {
    /// Hz.
    pub frequency: f64,
    pub loss_factor: f64,
    /// The panel that moves the most in it.
    pub panel: String,
}

/// What the pictures are made of; millimeters.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct InsideView {
    /// The corners of the air's elements.
    pub nodes: Vec<[f32; 3]>,
    pub tets: Vec<[u32; 4]>,
    /// By shape of the pressure, then by node.
    pub shapes: Vec<Vec<f32>>,
    /// The walls' surface.
    pub wall_nodes: Vec<[f32; 3]>,
    pub wall_triangles: Vec<[u32; 3]>,
    /// By wall mode, then by node.
    pub wall_shapes: Vec<Vec<[f32; 3]>>,
}

/// The air and the walls solved.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct InsideResults {
    pub key: String,
    /// Hz.
    pub frequencies: Vec<f64>,
    /// Whether the walls moved.
    pub walls_moved: bool,
    pub ways: Vec<InsideWay>,
    pub standing: Vec<StandingRow>,
    pub open: Vec<OpenRow>,
    pub walls: Vec<WallRow>,
    /// The panels' names.
    pub panels: Vec<String>,
    /// How many elements the air and the walls have.
    pub elements: [usize; 2],
    pub notes: Vec<String>,
    #[serde(skip)]
    pub view: InsideView,
}

/// By panel: some nodes of the walls on it, a few hundred of each: they tell
/// enough of how it moves.
fn places_on_panels(input: &CavityInput, walls: &Walls) -> Vec<Vec<usize>> {
    let finder = crate::mesh_tools::bvh::Bvh::of_triangles(
        walls
            .triangles
            .iter()
            .map(|t| t.map(|node| walls.nodes[node as usize]))
            .collect(),
    );
    input
        .panels
        .iter()
        .map(|groups| {
            let faces = &input.mesh.faces;
            let own: Vec<_> = faces.iter().filter(|f| groups.contains(&f.group)).collect();
            own.iter()
                .step_by(own.len() / 200 + 1)
                .filter_map(|face| {
                    let corner = mitcad_acoustics::cavity::TET_FACES[usize::from(face.side)][0];
                    let node = input.mesh.tets[face.tet as usize][corner];
                    let near = finder.closest(input.mesh.nodes[node as usize])?;
                    Some(walls.triangles[near.triangle][0] as usize)
                })
                .collect()
        })
        .collect()
}

/// The panel that moves the most in a wall mode, by the mean of the squares
/// at its places.
fn moving_panel(places: &[Vec<usize>], shape: &[Vec3]) -> Option<usize> {
    let mean = |own: &Vec<usize>| {
        own.iter()
            .map(|node| v3::dot(shape[*node], shape[*node]))
            .sum::<f64>()
            / own.len() as f64
    };
    places
        .iter()
        .enumerate()
        .filter(|(_, own)| !own.is_empty())
        .map(|(index, own)| (mean(own), index))
        .max_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, index)| index)
}

/// The way a study's driver moves the open air: along its look, or, with its
/// rear outside, against it.
struct Mounted {
    direction: Vec3,
    outside: bool,
    /// Its rear is outside and its front in a chamber.
    turned: bool,
}

fn mounted(geometry: &Geometry, index: usize) -> Mounted {
    let sides = &geometry.air.drivers[index];
    let axis = geometry.cones[index].1;
    let turned = sides.rear == AirSide::Outside && sides.front != AirSide::Outside;
    Mounted {
        direction: if turned { v3::scale(axis, -1.0) } else { axis },
        outside: turned || sides.front == AirSide::Outside,
        turned,
    }
}

/// The input of the calculation. `slots` tell where each of the study's
/// drivers is.
fn input_of(
    values: &StudyLoudspeaker,
    setup: &BoxSetup,
    geometry: &Geometry,
    mesh: mitcad_acoustics::AirMesh,
    walls: Option<Walls>,
) -> CavityInput {
    let model = &setup.model;
    let frame =
        |index: usize| -> Vec<Vec3> { geometry.frames[index].iter().map(|p| meters(*p)).collect() };
    let mut drivers = Vec::new();
    let mut radiators = Vec::new();
    for (index, slot) in setup.slots.iter().enumerate() {
        let place = mounted(geometry, index);
        match *slot {
            Slot::Driver(d) => drivers.push(CavityDriver {
                driver: model.drivers[d].driver,
                groups: if geometry.air.drivers[index].rear == AirSide::Closed && place.outside {
                    Vec::new()
                } else {
                    vec![index as u32]
                },
                direction: place.direction,
                outside: place.outside,
                reversed: place.turned,
                frame: frame(index),
            }),
            Slot::Radiator(r) => radiators.push(CavityRadiator {
                radiator: model.radiators[r].radiator,
                groups: vec![index as u32],
                direction: place.direction,
                outside: place.outside,
                frame: frame(index),
            }),
        }
    }
    let mouths = geometry
        .air
        .ports
        .iter()
        .enumerate()
        .filter(|(_, port)| port.to == AirSide::Outside)
        .map(|(index, _)| Mouth {
            groups: vec![MOUTHS + index as u32],
            end: PortEnd::Flanged,
            quality: (values.losses.port > 0.0).then_some(values.losses.port),
        })
        .collect();
    let absorbers = values
        .damping
        .iter()
        .enumerate()
        .filter(|(index, _)| mesh.regions.contains(&(*index as u32 + 1)))
        .map(|(index, damping)| Absorber {
            region: index as u32 + 1,
            flow_resistivity: damping.material.flow_resistivity(),
        })
        .collect();
    CavityInput {
        air: model.air,
        mesh,
        absorbers,
        drivers,
        radiators,
        mouths,
        channels: model.channels.clone(),
        walls,
        panels: geometry.panels.iter().map(|p| vec![p.group]).collect(),
        highest: values.air_and_walls.highest,
        air_loss: if values.losses.absorption > 0.0 {
            1.0 / values.losses.absorption
        } else {
            0.0
        },
        space: values.space(),
        distance: model.distance,
    }
}

/// The shapes a response's `air` amplitudes go with, at the mesh's nodes:
/// each is the pressure of a response that has that one alone.
fn pressure_shapes(cavity: &Cavity, channel: &CavityChannel) -> Vec<Vec<f64>> {
    let count = channel.air.len();
    let one = CavityChannel {
        air: (0..count)
            .map(|shape| {
                (0..count)
                    .map(|at| Complex::new(if at == shape { 1.0 } else { 0.0 }, 0.0))
                    .collect()
            })
            .collect(),
        ..CavityChannel::default()
    };
    (0..count)
        .map(|at| cavity.pressure(&one, at).iter().map(|p| p.re).collect())
        .collect()
}

fn small(p: Vec3, scale: f64) -> [f32; 3] {
    p.map(|v| (v * scale) as f32)
}

/// The air's corners and elements with the pressure's shapes there.
fn view_of(mesh: &mitcad_acoustics::AirMesh, shapes: &[Vec<f64>]) -> InsideView {
    let mut place = vec![u32::MAX; mesh.nodes.len()];
    let mut own = Vec::new();
    let tets = mesh
        .tets
        .iter()
        .map(|tet| {
            [0, 1, 2, 3].map(|k| {
                let node = tet[k] as usize;
                if place[node] == u32::MAX {
                    place[node] = own.len() as u32;
                    own.push(node);
                }
                place[node]
            })
        })
        .collect();
    InsideView {
        nodes: own.iter().map(|n| small(mesh.nodes[*n], 1e3)).collect(),
        tets,
        shapes: shapes
            .iter()
            .map(|shape| own.iter().map(|n| shape[*n] as f32).collect())
            .collect(),
        ..InsideView::default()
    }
}

/// Everything the solve is given besides the geometry.
pub struct InsideInput<'a> {
    pub key: String,
    pub values: &'a StudyLoudspeaker,
    pub setup: &'a BoxSetup,
    /// By the study's driver.
    pub driver_names: &'a [String],
    pub geometry: &'a Geometry,
    pub mesh: mitcad_acoustics::AirMesh,
    /// The walls, whether each mode is one of the box as one piece, and how
    /// many elements they have; none: rigid.
    pub walls: Option<(Walls, Vec<bool>, usize)>,
}

/// Solves the air and the walls.
pub fn solve_inside(input: InsideInput<'_>, control: &Control) -> Result<InsideResults, String> {
    let words = |e: mitcad_acoustics::AcousticsError| e.to_string();
    let InsideInput {
        key,
        values,
        setup,
        driver_names,
        geometry,
        mesh,
        walls,
    } = input;
    let elements = [mesh.tets.len(), walls.as_ref().map_or(0, |w| w.2)];
    let (walls, rigid) = match walls {
        Some((walls, rigid, _)) => (Some(walls), rigid),
        None => (None, Vec::new()),
    };
    let own = input_of(values, setup, geometry, mesh.clone(), walls.clone());
    let panels: Vec<String> = geometry.panels.iter().map(|p| p.name.clone()).collect();
    let wall_rows = walls
        .as_ref()
        .map(|walls| {
            let places = places_on_panels(&own, walls);
            walls
                .modes
                .iter()
                .enumerate()
                .filter(|(mode, one)| {
                    !rigid.get(*mode).copied().unwrap_or(false)
                        && one.frequency <= values.air_and_walls.highest
                })
                .take(LISTED)
                .map(|(_, one)| WallRow {
                    frequency: one.frequency,
                    loss_factor: one.loss,
                    panel: moving_panel(&places, &one.shape)
                        .and_then(|panel| panels.get(panel).cloned())
                        .unwrap_or_default(),
                })
                .collect()
        })
        .unwrap_or_default();
    let cavity = Cavity::new(own, control).map_err(words)?;
    let frequencies = grid(FROM, values.air_and_walls.highest, MOST_PER_OCTAVE);
    let response = cavity.respond(&frequencies, control).map_err(words)?;

    // The study's drivers in the order the calculation has them.
    let of_slot = |wanted: Slot| setup.slots.iter().position(|slot| *slot == wanted);
    let outer: Vec<usize> = (0..geometry.air.ports.len())
        .filter(|port| geometry.air.ports[*port].to == AirSide::Outside)
        .collect();
    let port_name = |mouth: usize| {
        outer
            .get(mouth)
            .and_then(|port| values.ports.get(*port))
            .map_or_else(String::new, |port| port.name.clone())
    };
    let between = |chambers: [u32; 2]| {
        let own = chambers.map(|chamber| AirSide::Chamber(chamber as usize));
        let mut ports = geometry.air.ports.iter().zip(&values.ports);
        ports
            .find(|(port, _)| own == [port.from, port.to] || own == [port.to, port.from])
            .map_or_else(String::new, |(_, port)| port.name.clone())
    };
    let strongest_of = |shares: &[f64]| {
        let shares = shares.iter().map(|share| share.abs()).enumerate();
        shares.max_by(|a, b| a.1.total_cmp(&b.1))
    };
    let (waves, meetings) = cavity.standing_waves();
    let standing = waves
        .frequencies
        .iter()
        .zip(meetings)
        .filter(|(f, _)| **f > 1.0 && **f <= values.air_and_walls.highest)
        .take(LISTED)
        .map(|(frequency, meeting)| {
            let strongest = strongest_of(&meeting.drivers);
            let mouth = strongest_of(&meeting.mouths);
            StandingRow {
                frequency: *frequency,
                meets: strongest.map_or(0.0, |(_, share)| share),
                driver: strongest
                    .and_then(|(d, _)| driver_names.get(of_slot(Slot::Driver(d))?).cloned())
                    .unwrap_or_default(),
                port_meets: mouth.map(|(_, share)| share),
                port: mouth.map(|(mouth, _)| port_name(mouth)),
            }
        })
        .collect();
    let open = cavity
        .open_modes()
        .iter()
        .filter(|mode| mode.frequency <= values.air_and_walls.highest)
        .take(LISTED)
        .map(|mode| OpenRow {
            frequency: mode.frequency,
            port: match mode.through {
                Opening::Mouth(mouth) => port_name(mouth),
                Opening::Chambers(chambers) => between(chambers),
            },
            tuning: mode.tuning,
        })
        .collect();

    let ways = setup
        .ways
        .iter()
        .zip(&response.channels)
        .map(|(way, channel)| {
            let cones = setup
                .slots
                .iter()
                .enumerate()
                .map(|(index, slot)| {
                    let speeds = match *slot {
                        Slot::Driver(d) => &channel.driver_speed[d],
                        Slot::Radiator(r) => &channel.radiator_speed[r],
                    };
                    let sign = if mounted(geometry, index).turned {
                        -1.0
                    } else {
                        1.0
                    };
                    speeds.iter().map(|v| [sign * v.re, sign * v.im]).collect()
                })
                .collect();
            let mut mouths = vec![Phasors::new(); geometry.air.ports.len()];
            for (mouth, port) in outer.iter().enumerate() {
                mouths[*port] = phasors(&channel.mouth_speed[mouth]);
            }
            InsideWay {
                name: way.name.clone(),
                impedance: phasors(&channel.impedance),
                pressure: phasors(&channel.pressure),
                cones,
                mouths,
                walls: tables(&channel.wall_speed),
                panels: channel.panel_speed.clone(),
                air: tables(&channel.air),
            }
        })
        .collect();
    let shapes = response
        .channels
        .first()
        .map(|channel| pressure_shapes(&cavity, channel))
        .unwrap_or_default();
    let mut view = view_of(&mesh, &shapes);
    if let Some(walls) = &walls {
        view.wall_nodes = walls.nodes.iter().map(|p| small(*p, 1e3)).collect();
        view.wall_triangles.clone_from(&walls.triangles);
        view.wall_shapes = walls
            .modes
            .iter()
            .map(|mode| mode.shape.iter().map(|u| small(*u, 1.0)).collect())
            .collect();
    }
    Ok(InsideResults {
        key,
        frequencies,
        walls_moved: walls.is_some(),
        ways,
        standing,
        open,
        walls: wall_rows,
        panels,
        elements,
        notes: Vec::new(),
        view,
    })
}

/// What the ways do together at one of the frequencies: the volts at each
/// way's drivers (the filter's own times the amplifier's).
pub type Drive<'a> = &'a [Complex];

/// The panel that moves the most.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Liveliest {
    pub panel: String,
    /// Hz.
    pub frequency: f64,
    /// The root mean square of its speed, mm/s, and of its movement, mm.
    pub speed: f64,
    pub movement: f64,
}

impl InsideResults {
    /// The place of the frequency nearest to `frequency`.
    pub fn at(&self, frequency: f64) -> usize {
        let away = |f: &f64| (f / frequency).ln().abs();
        self.frequencies
            .iter()
            .enumerate()
            .min_by(|a, b| away(a.1).total_cmp(&away(b.1)))
            .map_or(0, |(at, _)| at)
    }

    /// Each panel's speed at a frequency when the ways are driven together,
    /// m/s. The ways' own speeds are root mean squares over the panel, whose
    /// phases are not kept: together they are at most their sum, which is
    /// what is told.
    pub fn panel_speeds(&self, at: usize, drive: Drive<'_>) -> Vec<f64> {
        (0..self.panels.len())
            .map(|panel| {
                self.ways
                    .iter()
                    .zip(drive)
                    .map(|(way, volts)| {
                        let speeds = way.panels.get(panel);
                        volts.norm() * speeds.and_then(|s| s.get(at)).copied().unwrap_or(0.0)
                    })
                    .sum()
            })
            .collect()
    }

    /// The panel that moves the most of all frequencies. `drives` are the
    /// ways' volts by frequency.
    pub fn liveliest(&self, drives: &[Vec<Complex>]) -> Option<Liveliest> {
        let mut best: Option<(f64, usize, usize)> = None;
        for (at, drive) in drives.iter().enumerate() {
            for (panel, speed) in self.panel_speeds(at, drive).into_iter().enumerate() {
                if speed > best.map_or(0.0, |(most, ..)| most) {
                    best = Some((speed, panel, at));
                }
            }
        }
        best.map(|(speed, panel, at)| {
            let frequency = self.frequencies[at];
            Liveliest {
                panel: self.panels[panel].clone(),
                frequency,
                speed: speed * 1e3,
                movement: speed / (std::f64::consts::TAU * frequency) * 1e3,
            }
        })
    }

    /// The pressure at the view's nodes at a frequency, Pa.
    pub fn pressure(&self, at: usize, drive: Drive<'_>) -> Vec<Complex> {
        let mut out = vec![Complex::new(0.0, 0.0); self.view.nodes.len()];
        for (index, shape) in self.view.shapes.iter().enumerate() {
            let amplitude: Complex = self
                .ways
                .iter()
                .zip(drive)
                .filter_map(|(way, volts)| {
                    let [re, im] = *way.air.get(index)?.get(at)?;
                    Some(Complex::new(re, im) * volts)
                })
                .sum();
            for (sum, share) in out.iter_mut().zip(shape) {
                *sum += amplitude * f64::from(*share);
            }
        }
        out
    }

    /// The movement of the walls' nodes at a frequency, mm.
    pub fn wall_movement(&self, at: usize, drive: Drive<'_>) -> Vec<[Complex; 3]> {
        let none = Complex::new(0.0, 0.0);
        let mut out = vec![[none; 3]; self.view.wall_nodes.len()];
        let turn = Complex::new(0.0, std::f64::consts::TAU * self.frequencies[at]);
        for (mode, shape) in self.view.wall_shapes.iter().enumerate() {
            let speed: Complex = self
                .ways
                .iter()
                .zip(drive)
                .filter_map(|(way, volts)| {
                    let [re, im] = *way.walls.get(mode)?.get(at)?;
                    Some(Complex::new(re, im) * volts)
                })
                .sum();
            let moved = speed / turn * 1e3;
            for (sum, own) in out.iter_mut().zip(shape) {
                for axis in 0..3 {
                    sum[axis] += moved * f64::from(own[axis]);
                }
            }
        }
        out
    }

    /// Writes the results, whole or not at all.
    pub fn write(&self, folder: &ResultsFolder) -> io::Result<std::path::PathBuf> {
        let mut own = Packed::default();
        let view = &self.view;
        own.floats(view.nodes.as_flattened());
        own.whole(view.tets.as_flattened());
        own.count(view.shapes.len());
        for shape in &view.shapes {
            own.floats(shape);
        }
        own.floats(view.wall_nodes.as_flattened());
        own.whole(view.wall_triangles.as_flattened());
        own.count(view.wall_shapes.len());
        for shape in &view.wall_shapes {
            own.floats(shape.as_flattened());
        }
        write_packed(folder, &self.key, RESULTS_SUFFIX, self, &own.0)
    }

    /// Reads the results of a key; None when the folder has none.
    pub fn read(folder: &ResultsFolder, key: &str) -> io::Result<Option<Self>> {
        let Some((mut out, bytes)) = read_packed::<Self>(folder, key, RESULTS_SUFFIX)? else {
            return Ok(None);
        };
        if out.key != key {
            return Err(damaged(key));
        }
        out.view = InsideView::unpacked(&bytes)
            .filter(InsideView::fits)
            .ok_or_else(|| damaged(key))?;
        Ok(Some(out))
    }
}

impl InsideView {
    /// As [`InsideResults::write`] writes it; None when the bytes end early.
    fn unpacked(bytes: &[u8]) -> Option<Self> {
        let mut own = Unpacked(bytes);
        let mut view = Self {
            nodes: own.floats()?.as_chunks::<3>().0.to_vec(),
            tets: own.whole()?.as_chunks::<4>().0.to_vec(),
            ..Self::default()
        };
        for _ in 0..own.count()? {
            view.shapes.push(own.floats()?);
        }
        view.wall_nodes = own.floats()?.as_chunks::<3>().0.to_vec();
        view.wall_triangles = own.whole()?.as_chunks::<3>().0.to_vec();
        for _ in 0..own.count()? {
            view.wall_shapes
                .push(own.floats()?.as_chunks::<3>().0.to_vec());
        }
        Some(view)
    }

    /// Whether every list has the length the others ask for.
    fn fits(&self) -> bool {
        let (nodes, walls) = (self.nodes.len(), self.wall_nodes.len());
        self.tets.iter().flatten().all(|n| (*n as usize) < nodes)
            && self.shapes.iter().all(|shape| shape.len() == nodes)
            && self
                .wall_triangles
                .iter()
                .flatten()
                .all(|n| (*n as usize) < walls)
            && self.wall_shapes.iter().all(|shape| shape.len() == walls)
    }
}

/// Lists of numbers one after another as bytes.
#[derive(Default)]
struct Packed(Vec<u8>);

impl Packed {
    fn count(&mut self, count: usize) {
        self.0.extend((count as u64).to_le_bytes());
    }

    fn floats(&mut self, values: &[f32]) {
        self.count(values.len());
        self.0.extend(values.iter().flat_map(|v| v.to_le_bytes()));
    }

    fn whole(&mut self, values: &[u32]) {
        self.count(values.len());
        self.0.extend(values.iter().flat_map(|v| v.to_le_bytes()));
    }
}

/// See [`Packed`]; None past the end.
struct Unpacked<'a>(&'a [u8]);

impl Unpacked<'_> {
    fn count(&mut self) -> Option<usize> {
        let (own, rest) = self.0.split_first_chunk::<8>()?;
        self.0 = rest;
        usize::try_from(u64::from_le_bytes(*own)).ok()
    }

    fn words(&mut self) -> Option<&[[u8; 4]]> {
        let bytes = self.count()?.checked_mul(4)?;
        let (own, rest) = self.0.split_at_checked(bytes)?;
        self.0 = rest;
        Some(own.as_chunks::<4>().0)
    }

    fn floats(&mut self) -> Option<Vec<f32>> {
        Some(
            self.words()?
                .iter()
                .map(|w| f32::from_le_bytes(*w))
                .collect(),
        )
    }

    fn whole(&mut self) -> Option<Vec<u32>> {
        Some(
            self.words()?
                .iter()
                .map(|w| u32::from_le_bytes(*w))
                .collect(),
        )
    }
}

fn damaged(key: &str) -> io::Error {
    io::Error::new(
        io::ErrorKind::InvalidData,
        format!("the results file of {key} is damaged"),
    )
}

/// Writes a value as text with bytes after it, whole or not at all.
pub(super) fn write_packed(
    folder: &ResultsFolder,
    key: &str,
    suffix: &str,
    header: &impl Serialize,
    bytes: &[u8],
) -> io::Result<std::path::PathBuf> {
    let text = serde_json::to_vec(header)?;
    let mut all = (text.len() as u64).to_le_bytes().to_vec();
    all.extend(&text);
    all.extend(bytes);
    std::fs::create_dir_all(folder.folder())?;
    let path = folder.folder().join(format!("{key}.{suffix}"));
    let temporary = folder.folder().join(format!(".{key}.{suffix}.tmp"));
    std::fs::write(&temporary, all)?;
    std::fs::rename(&temporary, &path)?;
    Ok(path)
}

/// Reads what [`write_packed`] wrote; None when there is no such file.
pub(super) fn read_packed<T: serde::de::DeserializeOwned>(
    folder: &ResultsFolder,
    key: &str,
    suffix: &str,
) -> io::Result<Option<(T, Vec<u8>)>> {
    let all = match std::fs::read(folder.folder().join(format!("{key}.{suffix}"))) {
        Ok(all) => all,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    header_and_rest(&all).map(Some).ok_or_else(|| damaged(key))
}

fn header_and_rest<T: serde::de::DeserializeOwned>(all: &[u8]) -> Option<(T, Vec<u8>)> {
    let mut own = Unpacked(all);
    let length = own.count()?;
    let (text, bytes) = own.0.split_at_checked(length)?;
    Some((serde_json::from_slice(text).ok()?, bytes.to_vec()))
}

#[cfg(test)]
#[path = "loudspeaker_inside_tests.rs"]
mod tests;
