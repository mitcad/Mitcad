// SPDX-License-Identifier: MIT
//! The meshes a loudspeaker study's longer solves take (mitcad#7998): the
//! air of its chambers with the ports' air, and the closed outside of the
//! box, each with a group for every face — a cone, a port's mouth, a panel
//! ([`read_geometry`] in the job's kernel, [`air_mesh`] and
//! [`outer_surfaces`] on any thread). Lengths are millimeters here and meters
//! in what `mitcad_acoustics` gets.

use std::collections::BTreeMap;

use mitcad_acoustics::{AirFace, AirMesh, Surface};
use mitcad_tetmesh::{MeshControl, MeshSizes, SurfaceMesh, Triangulation, mesh_body};
use mitcad_vec3::{self as v3, Vec3};

use super::MeshSettings;
use super::loudspeaker_air::inside;
use super::loudspeaker_box::{
    AirInput, AirPart, AirSide, BoxAir, DriverSurface, driver_surface, find_air, on_sheet,
};
use super::mesher::{AnalysisBody, analysis_body, triangulation};
use crate::exchange::MeshTolerance;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::mesh_tools::bvh::Bvh;

/// The groups of faces: a cone's is its driver's place, a port's mouth, a
/// panel's and that of everything else follow.
pub const MOUTHS: u32 = 10_000;
pub const PANELS: u32 = 20_000;
pub const OTHERS: u32 = u32::MAX;

/// The surfaces are triangulated to within this, mm, as for the air's
/// search.
const DEVIATION: f64 = 0.05;
const ANGLE: f64 = 0.2;
/// A face lies on a body this near, mm.
const ON: f64 = 0.15;
/// A driver's frame touches a wall within this, mm: a gasket's slit.
const FRAME: f64 = 1.0;
/// The most points a driver's frame is held at.
const FRAME_POINTS: usize = 12;
/// The study's own sheets' feature: none of a design's.
const SHEETS: u64 = 1 << 53;
/// Quadratic elements to a wavelength of the highest standing wave.
const AIR_ELEMENTS: f64 = 3.0;
/// The outside's elements to a wavelength, and how much shorter than that
/// the mesher is asked for: its longest edges are longer than its size.
const OUTER_ELEMENTS: f64 = 6.0;
const OUTER_SIZE: f64 = 0.7;
/// The outside is meshed up to this frequency; its edges are halved for the
/// higher ones.
const OUTER_MESHED: f64 = 5000.0;

/// A panel of the box: a wall body, or one side of a wall body that has
/// several.
#[derive(Clone, Debug, PartialEq)]
pub struct Panel {
    pub name: String,
    /// The group of its faces: by the wall body and the side, so that it is
    /// the same whichever surfaces are read.
    pub group: u32,
}

/// The sides of a box as someone in front of it names them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Way {
    Front,
    Back,
    Top,
    Bottom,
    Left,
    Right,
}

impl Way {
    fn name(self) -> &'static str {
        match self {
            Self::Front => "front",
            Self::Back => "back",
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left side",
            Self::Right => "right side",
        }
    }
}

/// How the box stands: its front and its top.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub front: Vec3,
    pub up: Vec3,
}

impl Stand {
    /// The box with its front along `front`, `up` made square to it; None
    /// when the two are one direction.
    pub fn new(front: Vec3, up: Vec3) -> Option<Self> {
        let front = v3::unit(front)?;
        let flat = v3::add_scaled(up, front, -v3::dot(up, front));
        if v3::norm(flat) < 1e-6 * v3::norm(up) {
            return None;
        }
        Some(Self {
            front,
            up: v3::unit(flat)?,
        })
    }

    /// To the right of someone who looks out of the box along its front.
    pub fn right(&self) -> Vec3 {
        v3::cross(self.front, self.up)
    }

    /// The side a normal belongs to; None when it looks askew.
    fn way(&self, normal: Vec3) -> Option<Way> {
        let sides = [
            (self.front, Way::Front, Way::Back),
            (self.up, Way::Top, Way::Bottom),
            // The sides as one in front of the box sees them.
            (self.right(), Way::Left, Way::Right),
        ];
        sides.iter().find_map(|(axis, along, against)| {
            let share = v3::dot(normal, *axis);
            if share > 0.95 {
                Some(*along)
            } else if share < -0.95 {
                Some(*against)
            } else {
                None
            }
        })
    }
}

/// A way this near to the one up or down, by the cosine between them, is no
/// way to a side.
const UPRIGHT: f64 = 0.9;

/// The way a study's driver looks outside: along its cone's look, or against
/// it when its rear is outside; None of one between two chambers.
pub fn outward(air: &BoxAir, cones: &[(Vec3, Vec3)], index: usize) -> Option<Vec3> {
    let sides = air.drivers[index];
    let axis = cones[index].1;
    if sides.front == AirSide::Outside {
        Some(axis)
    } else if sides.rear == AirSide::Outside {
        Some(v3::scale(axis, -1.0))
    } else {
        None
    }
}

/// The way the first driver outside looks that looks to a side, else the way
/// out of the first such port; None when all go up or down.
pub fn looks_aside(air: &BoxAir, cones: &[(Vec3, Vec3)], up: Vec3) -> Option<Vec3> {
    let up = v3::unit(up)?;
    let ports = air.ports.iter().filter(|port| port.to == AirSide::Outside);
    (0..cones.len())
        .filter_map(|index| outward(air, cones, index))
        .chain(ports.map(|port| port.out))
        .find(|way| v3::unit(*way).is_some_and(|way| v3::dot(way, up).abs() < UPRIGHT))
}

/// How a box stands, its front where [`looks_aside`] says. One whose drivers
/// and ports all go up or down has its front where the design has its own.
/// None only without a way up.
pub fn stand_of(air: &BoxAir, cones: &[(Vec3, Vec3)], up: Vec3) -> Option<Stand> {
    let up = v3::unit(up)?;
    let of_design = || {
        [[0.0, -1.0, 0.0], [0.0, 0.0, 1.0]]
            .into_iter()
            .find(|way| v3::dot(*way, up).abs() < UPRIGHT)
    };
    Stand::new(looks_aside(air, cones, up).or_else(of_design)?, up)
}

/// A closed surface to mesh with the group of each of its faces.
#[derive(Clone, Debug, Default)]
pub struct Grouped {
    pub surface: SurfaceMesh,
    /// By the surface's face index.
    pub groups: Vec<u32>,
}

/// What the longer solves need of the design.
#[derive(Clone, Debug, Default)]
pub struct Geometry {
    pub air: BoxAir,
    pub panels: Vec<Panel>,
    /// The air as one closed surface for each chamber or for chambers that
    /// ports join, the ports' air among it.
    pub inside: Vec<Grouped>,
    /// The outside of the box, one surface for each piece that stands free.
    pub outside: Vec<Grouped>,
    /// The damping material, by the study's list.
    pub damping: Vec<(usize, Triangulation)>,
    /// The walls to mesh, by the study's bodies.
    pub walls: Vec<(usize, AnalysisBody)>,
    /// By driver: where its frame is held on the walls.
    pub frames: Vec<Vec<Vec3>>,
    /// By driver: the middle of its cone and the way it looks.
    pub cones: Vec<(Vec3, Vec3)>,
}

/// Which parts of the geometry are wanted.
#[derive(Clone, Debug)]
pub struct Wanted {
    pub inside: bool,
    pub outside: bool,
    /// The outside is read as triangles with edges of at most this, mm, for
    /// an estimate; none: as a surface to mesh.
    pub outline: Option<f64>,
    /// The walls' mesh sizes, by the study's bodies; none: the walls do not
    /// move.
    pub walls: Option<Vec<MeshSettings>>,
    pub up: Vec3,
}

/// A body of the study as the faces are told apart by.
struct Known {
    part: AirPart,
    tree: Bvh,
    /// Whether it is a plate: its whole surface but the edges looks two
    /// opposite ways.
    plate: bool,
}

/// The normal and twice the area of a triangle; None without an area.
fn normal_of([a, b, c]: [Vec3; 3]) -> Option<(Vec3, f64)> {
    let across = v3::cross(v3::sub(b, a), v3::sub(c, a));
    Some((v3::unit(across)?, v3::norm(across)))
}

/// Whether most of a surface looks two opposite ways.
fn is_plate(surface: &Triangulation) -> bool {
    let normals: Vec<(Vec3, f64)> = (0..surface.triangles.len())
        .filter_map(|t| normal_of(surface.corners(t)))
        .collect();
    let whole: f64 = normals.iter().map(|(_, area)| area).sum();
    let Some((main, _)) = normals.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return false;
    };
    let along: f64 = normals
        .iter()
        .filter(|(normal, _)| v3::dot(*normal, *main).abs() > 0.98)
        .map(|(_, area)| area)
        .sum();
    along > 0.6 * whole
}

/// The panels found so far, by body and side.
struct Panels<'a> {
    stand: Stand,
    names: Vec<&'a str>,
    /// By group.
    found: BTreeMap<u32, String>,
}

impl Panels<'_> {
    /// The group of a face of a wall body that looks out of the box along
    /// `normal`.
    fn group(&mut self, body: usize, plate: bool, normal: Vec3) -> u32 {
        let side = if plate { None } else { self.stand.way(normal) };
        let own = self.names[body];
        let group = PANELS + 8 * body as u32 + side.map_or(0, |side| side as u32 + 1);
        self.found.entry(group).or_insert_with(|| {
            side.map_or_else(|| own.to_owned(), |side| format!("{own}, {}", side.name()))
        });
        group
    }
}

/// What the faces of a surface lie on.
struct Sorter<'a> {
    known: Vec<Known>,
    drivers: &'a [DriverSurface],
    /// By driver: the rear of its cone, on its bodies.
    rears: &'a [Bvh],
    mouths: Vec<Triangulation>,
}

impl Sorter<'_> {
    /// The group of each face of a surface whose normals look out of the
    /// air (`of_air`), or out of the box.
    fn groups(&self, surface: &Triangulation, of_air: bool, panels: &mut Panels) -> Vec<u32> {
        let faces = surface.faces.iter().max().map_or(0, |f| *f as usize + 1);
        // By face: the area on each thing it may lie on.
        let mut areas: Vec<Vec<(u32, f64)>> = vec![Vec::new(); faces];
        for (t, face) in surface.faces.iter().enumerate() {
            let corners = surface.corners(t);
            let Some((normal, area)) = normal_of(corners) else {
                continue;
            };
            let [a, b, c] = corners;
            let middle = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
            let group = self.group(middle, normal, of_air, panels);
            let own = &mut areas[*face as usize];
            match own.iter_mut().find(|(known, _)| *known == group) {
                Some((_, sum)) => *sum += area,
                None => own.push((group, area)),
            }
        }
        areas
            .iter()
            .map(|own| {
                own.iter()
                    .max_by(|a, b| a.1.total_cmp(&b.1))
                    .map_or(OTHERS, |(group, _)| *group)
            })
            .collect()
    }

    fn group(&self, middle: Vec3, normal: Vec3, of_air: bool, panels: &mut Panels) -> u32 {
        if let Some(mouth) = self.mouths.iter().position(|m| on_sheet(m, middle)) {
            return MOUTHS + mouth as u32;
        }
        // The body whose surface it is: what is out of the air is into the
        // body.
        let wanted = if of_air { -1.0 } else { 1.0 };
        let mut best: Option<(f64, usize, usize)> = None;
        for (index, body) in self.known.iter().enumerate() {
            if matches!(body.part, AirPart::Damping(_)) {
                continue;
            }
            let least = best.map_or(ON, |(distance, ..)| distance);
            body.tree.near(middle, least, |t| {
                let corners = *body.tree.triangle(t);
                let near = crate::mesh_tools::bvh::closest_on_triangle(middle, &corners);
                let distance = v3::distance(near, middle);
                let same =
                    normal_of(corners).is_some_and(|(own, _)| v3::dot(own, normal) * wanted > 0.5);
                if same && best.is_none_or(|(least, ..)| distance < least) && distance <= ON {
                    best = Some((distance, index, t));
                }
            });
        }
        let Some((_, index, _)) = best else {
            return OTHERS;
        };
        match self.known[index].part {
            AirPart::Driver(driver) => {
                let own = &self.drivers[driver];
                let on_cone = own
                    .tree
                    .closest(middle)
                    .is_some_and(|near| near.distance <= ON && own.cone[near.triangle]);
                let on_rear = self.rears[driver]
                    .closest(middle)
                    .is_some_and(|near| near.distance <= ON);
                if on_cone || on_rear {
                    driver as u32
                } else {
                    OTHERS
                }
            }
            AirPart::Wall => {
                // Out of the box, for both: into the wall from the air.
                panels.group(index, self.known[index].plate, normal)
            }
            AirPart::Damping(_) => OTHERS,
        }
    }
}

/// The rear of a driver's cone: the triangles of its bodies that look away
/// from the listener right behind the cone (a thin cone's own back), or,
/// where the driver is drawn as a closed body, those within the cone's
/// outline — the magnet's back and the basket, which the air behind the
/// cone goes round.
fn rear_of(driver: &DriverSurface, axis: Vec3) -> Bvh {
    /// How far behind its front a cone's own back is, mm.
    const THIN: f64 = 8.0;
    let mut front_area = 0.0;
    let mut middle = [0.0; 3];
    let mut fronts = Vec::new();
    let mut backs = Vec::new();
    for t in 0..driver.cone.len() {
        let corners = *driver.tree.triangle(t);
        let Some((normal, area)) = normal_of(corners) else {
            continue;
        };
        let [a, b, c] = corners;
        let place = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
        let along = area * v3::dot(normal, axis);
        if driver.cone[t] {
            front_area += along.max(0.0);
            middle = v3::add_scaled(middle, place, along.max(0.0));
            fronts.push(corners);
        } else if along < -1e-3 * area {
            backs.push((corners, place, -along));
        }
    }
    if front_area <= 0.0 {
        return Bvh::of_triangles(Vec::new());
    }
    let middle = v3::scale(middle, 1.0 / front_area);
    let front = Bvh::of_triangles(fronts.clone());
    // The cone's own back: a ray to the front meets the cone at once.
    let own: Vec<_> = backs
        .iter()
        .filter(|(_, place, _)| {
            let start = v3::add_scaled(*place, axis, 1e-3);
            front.first_hit(start, axis, THIN, |_| true).is_some()
        })
        .collect();
    let own_area: f64 = own.iter().map(|(_, _, along)| along).sum();
    if own_area > 0.5 * front_area {
        return Bvh::of_triangles(own.iter().map(|(corners, ..)| *corners).collect());
    }
    let aside = |p: Vec3| {
        let d = v3::sub(p, middle);
        v3::norm(v3::add_scaled(d, axis, -v3::dot(d, axis)))
    };
    let radius = fronts
        .iter()
        .flatten()
        .map(|p| aside(*p))
        .fold(0.0, f64::max);
    let behind = backs
        .iter()
        .filter(|(_, place, _)| aside(*place) <= radius)
        .map(|(corners, ..)| *corners)
        .collect();
    Bvh::of_triangles(behind)
}

/// Where a driver's frame touches the walls: points of its surface, spread
/// as far from each other as they go.
fn frame_of(driver: &DriverSurface, walls: &[&Bvh]) -> Vec<Vec3> {
    let mut touching: Vec<Vec3> = Vec::new();
    for t in 0..driver.cone.len() {
        for p in *driver.tree.triangle(t) {
            let touches = |tree: &&Bvh| tree.closest(p).is_some_and(|c| c.distance <= FRAME);
            if walls.iter().any(touches) {
                touching.push(p);
            }
        }
    }
    let Some(first) = touching.first().copied() else {
        return Vec::new();
    };
    let mut out = vec![first];
    while out.len() < FRAME_POINTS {
        let apart = |p: &Vec3| {
            out.iter()
                .map(|q| v3::distance(*p, *q))
                .fold(f64::INFINITY, f64::min)
        };
        let far = touching
            .iter()
            .map(|p| (apart(p), *p))
            .max_by(|a, b| a.0.total_cmp(&b.0));
        match far {
            Some((distance, p)) if distance > 1.0 => out.push(p),
            _ => break,
        }
    }
    out
}

/// Reads what the longer solves need of the design in a kernel: the air is
/// found as for Box Response, then the chambers with their ports' air and
/// the box's outside are made closed bodies of their own, every face told by
/// what it lies on.
pub fn read_geometry<K: Kernel>(
    kernel: &K,
    input: &AirInput<'_, K::Shape>,
    wanted: &Wanted,
    stopped: &dyn Fn() -> bool,
) -> Result<Geometry, String> {
    let check = || {
        if stopped() {
            Err(mitcad_acoustics::AcousticsError::Cancelled.to_string())
        } else {
            Ok(())
        }
    };
    let (air, sheets) = find_air(kernel, input, stopped).map_err(|problem| problem.text)?;
    let mut surfaces = Vec::with_capacity(input.bodies.len());
    for body in &input.bodies {
        check()?;
        surfaces.push(
            triangulation(kernel, body.shape, DEVIATION, ANGLE)
                .map_err(|e| format!("body {}: {e}", body.name))?,
        );
    }
    let of_driver = |index: usize| -> Vec<&Triangulation> {
        input
            .bodies
            .iter()
            .zip(&surfaces)
            .filter(|(body, _)| body.part == AirPart::Driver(index))
            .map(|(_, surface)| surface)
            .collect()
    };
    let mut cones = Vec::with_capacity(input.drivers.len());
    for driver in &input.drivers {
        let axes = driver.axes().ok_or_else(|| {
            format!(
                "{} has no cone: pick the cone's faces in Driver Data, so that MitCad knows what moves",
                driver.name
            )
        })?;
        cones.push((axes.origin, axes.n));
    }
    let drivers: Vec<DriverSurface> = input
        .drivers
        .iter()
        .enumerate()
        .map(|(index, driver)| driver_surface(&of_driver(index), &driver.cone))
        .collect();
    for (driver, own) in input.drivers.iter().zip(&drivers) {
        if !own.cone.iter().any(|cone| *cone) {
            return Err(format!(
                "the cone of {} is not on its bodies any more: pick its faces again in Driver Data",
                driver.name
            ));
        }
    }
    let rears: Vec<Bvh> = drivers
        .iter()
        .zip(&cones)
        .map(|(driver, (_, axis))| rear_of(driver, *axis))
        .collect();
    let known: Vec<Known> = input
        .bodies
        .iter()
        .zip(&surfaces)
        .map(|(body, surface)| Known {
            part: body.part,
            tree: Bvh::of_triangles(
                (0..surface.triangles.len())
                    .map(|t| surface.corners(t))
                    .collect(),
            ),
            plate: is_plate(surface),
        })
        .collect();
    let walls: Vec<&Bvh> = known
        .iter()
        .filter(|body| body.part == AirPart::Wall)
        .map(|body| &body.tree)
        .collect();
    let frames = drivers.iter().map(|own| frame_of(own, &walls)).collect();
    let stand = stand_of(&air, &cones, wanted.up).ok_or("the study has no way up")?;
    let mut panels = Panels {
        stand,
        names: input.bodies.iter().map(|body| body.name.as_str()).collect(),
        found: BTreeMap::new(),
    };
    let sorter = Sorter {
        known,
        drivers: &drivers,
        rears: &rears,
        mouths: sheets
            .mouths
            .iter()
            .map(|sheet| triangulation(kernel, sheet, DEVIATION, ANGLE))
            .collect::<Result<_, String>>()?,
    };

    // The mouths between two chambers stay open: their air is one.
    let solids: Vec<&K::Shape> = input
        .bodies
        .iter()
        .filter(|body| !matches!(body.part, AirPart::Damping(_)))
        .map(|body| body.shape)
        .collect();
    let outer: Vec<&K::Shape> = sheets
        .mouths
        .iter()
        .zip(&air.ports)
        .filter(|(_, port)| port.to == AirSide::Outside)
        .map(|(sheet, _)| sheet)
        .collect();
    let mut inside_surfaces = Vec::new();
    let mut outside = Vec::new();
    if wanted.inside || wanted.outside {
        check()?;
        let tools: Vec<&K::Shape> = solids
            .iter()
            .chain(&outer)
            .copied()
            .chain(&sheets.seals)
            .collect();
        let found = kernel
            .boundary_regions(FeatureUid(SHEETS), &tools, &[], &[])
            .map_err(|e| format!("the closed spaces of the box cannot be found: {e}"))?
            .regions;
        let settings = MeshSettings::default();
        if wanted.inside {
            for region in &found {
                check()?;
                let own = analysis_body(kernel, &region.shape, &settings)
                    .map_err(|e| format!("a chamber: {e}"))?;
                let surface = &own.surface.triangulation;
                if air.chambers.iter().any(|c| inside(surface, c.point)) {
                    let groups = sorter.groups(surface, true, &mut panels);
                    inside_surfaces.push(Grouped {
                        surface: own.surface,
                        groups,
                    });
                }
            }
        }
        if wanted.outside {
            check()?;
            let shapes: Vec<&K::Shape> = found.iter().map(|region| &region.shape).collect();
            let whole = kernel
                .unite(&shapes)
                .and_then(|united| kernel.solids(&united))
                .map_err(|e| format!("the outside of the box cannot be made: {e}"))?;
            for piece in &whole {
                check()?;
                let surface = match wanted.outline {
                    Some(edge) => outline(kernel, piece, edge),
                    None => analysis_body(kernel, piece, &settings).map(|own| own.surface),
                }
                .map_err(|e| format!("the outside of the box: {e}"))?;
                let groups = sorter.groups(&surface.triangulation, false, &mut panels);
                outside.push(Grouped { surface, groups });
            }
        }
    }
    let mut meshed_walls = Vec::new();
    if let Some(settings) = &wanted.walls {
        for (index, (body, sizes)) in input.bodies.iter().zip(settings).enumerate() {
            if body.part != AirPart::Wall {
                continue;
            }
            check()?;
            let own = analysis_body(kernel, body.shape, sizes)
                .map_err(|e| format!("body {}: {e}", body.name))?;
            meshed_walls.push((index, own));
        }
    }
    let damping = input
        .bodies
        .iter()
        .zip(&surfaces)
        .filter_map(|(body, surface)| match body.part {
            AirPart::Damping(index) => Some((index, surface.clone())),
            _ => None,
        })
        .collect();
    Ok(Geometry {
        air,
        panels: panels
            .found
            .into_iter()
            .map(|(group, name)| Panel { name, group })
            .collect(),
        inside: inside_surfaces,
        outside,
        damping,
        walls: meshed_walls,
        frames,
        cones,
    })
}

/// A body's surface as triangles with short edges, not to be meshed.
fn outline<K: Kernel>(kernel: &K, shape: &K::Shape, edge: f64) -> Result<SurfaceMesh, String> {
    let tolerance = MeshTolerance {
        deviation: 0.5,
        angle: 0.5,
        face_triangles: 0,
        max_edge: edge,
    };
    let faced = kernel
        .triangle_mesh_faces(shape, &tolerance)
        .map_err(|e| format!("its faces could not be triangulated: {e}"))?;
    Ok(SurfaceMesh {
        triangulation: Triangulation {
            points: faced.mesh.vertices,
            triangles: faced.mesh.triangles,
            faces: faced.faces,
        },
        ..SurfaceMesh::default()
    })
}

/// The longest edges the outside is meshed with, mm: from those for a
/// quarter of the highest frequency to those for all of it.
fn outer_sizes(highest: f64, sound_speed: f64) -> [f64; 3] {
    let finest = highest.min(OUTER_MESHED);
    [0.25, 0.5, 1.0].map(|share| OUTER_SIZE * sound_speed / (finest * share) / OUTER_ELEMENTS * 1e3)
}

/// About the surfaces that [`outer_surfaces`] gives, for an estimate: the
/// outside as it was read ([`Wanted::outline`]) with its edges halved to the
/// same lengths.
pub fn outline_surfaces(geometry: &Geometry, highest: f64, sound_speed: f64) -> Vec<Surface> {
    let mut whole = Surface::default();
    for body in &geometry.outside {
        let own = &body.surface.triangulation;
        let first = whole.nodes.len() as u32;
        whole.nodes.extend(own.points.iter().map(|p| meters(*p)));
        for (t, triangle) in own.triangles.iter().enumerate() {
            // A triangle without an area is nothing to the sound.
            if normal_of(own.corners(t)).is_none() {
                continue;
            }
            whole.triangles.push(triangle.map(|node| first + node));
            let face = own.faces.get(t).copied().unwrap_or(0) as usize;
            whole
                .groups
                .push(body.groups.get(face).copied().unwrap_or(OTHERS));
        }
    }
    let along: Vec3 = std::array::from_fn(|axis| {
        let places = whole.nodes.iter().map(|p| p[axis]);
        let (low, high) = places.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
            (low.min(v), high.max(v))
        });
        (high - low).max(0.0)
    });
    let largest = v3::norm(along) / 6.0;
    outer_sizes(highest, sound_speed)
        .into_iter()
        .map(|size| whole.refined((size * 1e-3).min(largest)))
        .collect()
}

/// A point in meters.
pub fn meters(p: Vec3) -> Vec3 {
    v3::scale(p, 1e-3)
}

/// The mesh of the air for standing waves up to `highest` Hz, the damping
/// material's elements in regions of their own (its place in the study's
/// list plus one).
pub fn air_mesh(
    geometry: &Geometry,
    highest: f64,
    sound_speed: f64,
    control: &MeshControl,
) -> Result<AirMesh, String> {
    let mut out = AirMesh::default();
    let wavelength = sound_speed / highest * 1e3;
    for body in &geometry.inside {
        let diagonal = body.surface.triangulation.diagonal();
        let mut size = (wavelength / AIR_ELEMENTS).min(diagonal / 8.0);
        // Several elements through a mat of damping material.
        for (_, mat) in &geometry.damping {
            let thickness = 2.0 * mat.enclosed_volume().abs() / mat.area().max(1e-9);
            size = size.min((thickness / 1.5).max(diagonal / 40.0));
        }
        let sizes = MeshSizes {
            max_size: Some(size),
            ..MeshSizes::default()
        };
        let meshed = mesh_body(&body.surface, &sizes, control)
            .map_err(|e| format!("the air of the box could not be meshed: {e}"))?;
        let first = out.nodes.len() as u32;
        let first_tet = out.tets.len() as u32;
        for element in &meshed.mesh.elements {
            let corners = [0, 1, 2, 3].map(|k| meshed.mesh.nodes[element.nodes[k]]);
            let middle = v3::scale(
                corners.iter().fold([0.0; 3], |sum, p| v3::add(sum, *p)),
                0.25,
            );
            let region = geometry
                .damping
                .iter()
                .find(|(_, mat)| inside(mat, middle))
                .map_or(0, |(index, _)| *index as u32 + 1);
            out.regions.push(region);
            out.tets.push(element.nodes.map(|node| first + node as u32));
        }
        out.nodes
            .extend(meshed.mesh.nodes.iter().map(|p| meters(*p)));
        out.faces.extend(meshed.mesh.faces.iter().map(|face| {
            AirFace {
                tet: first_tet + face.element as u32,
                side: face.local as u8,
                group: body
                    .groups
                    .get(face.face as usize)
                    .copied()
                    .unwrap_or(OTHERS),
            }
        }));
    }
    if out.tets.is_empty() {
        return Err("the box has no air to solve".to_owned());
    }
    out.chambers = chambers_of(&geometry.air, &out);
    Ok(out)
}

/// By element of the air the place of its chamber in the box, for a box with a
/// port between two chambers: their air is one body. That of a port whose
/// inner end is picked lies in no chamber and counts to the nearest one.
/// Empty of a box without such a port, whose chambers are bodies of their own.
fn chambers_of(air: &BoxAir, mesh: &AirMesh) -> Vec<u32> {
    /// Askew, so that it hardly ever meets the edges of a box.
    const WAY: Vec3 = [0.36, 0.48, 0.8];
    const NONE: u32 = u32::MAX;
    let joins = |port: &super::loudspeaker_box::FoundPort| matches!(port.to, AirSide::Chamber(_));
    if !air.ports.iter().any(joins) {
        return Vec::new();
    }
    let surfaces: Vec<(Bvh, f64)> = air
        .chambers
        .iter()
        .map(|chamber| {
            let own = &chamber.surface;
            let triangles = (0..own.triangles.len()).map(|t| own.corners(t));
            (
                Bvh::of_triangles(triangles.collect()),
                own.enclosed_volume(),
            )
        })
        .collect();
    // Within a surface the first side met is seen from behind.
    let holds = |(tree, volume): &(Bvh, f64), p: Vec3| {
        let hit = tree.first_hit(p, WAY, f64::MAX, |_| true);
        hit.and_then(|(t, _)| normal_of(*tree.triangle(t)))
            .is_some_and(|(normal, _)| v3::dot(normal, WAY) * volume > 0.0)
    };
    let mut out: Vec<u32> = mesh
        .tets
        .iter()
        .map(|tet| {
            let corners = tet[..4].iter().map(|node| mesh.nodes[*node as usize]);
            // Millimeters, and the mean of the four.
            let middle = v3::scale(corners.fold([0.0; 3], v3::add), 1e3 / 4.0);
            let place = surfaces.iter().position(|one| holds(one, middle));
            place.map_or(NONE, |place| place as u32)
        })
        .collect();
    // From neighbor to neighbor into the ports.
    let mut of_node = vec![NONE; mesh.nodes.len()];
    let mut found: Vec<usize> = (0..out.len()).filter(|tet| out[*tet] != NONE).collect();
    while !found.is_empty() {
        for tet in found {
            for node in mesh.tets[tet] {
                let own = &mut of_node[node as usize];
                if *own == NONE {
                    *own = out[tet];
                }
            }
        }
        found = Vec::new();
        for (tet, own) in out.iter_mut().enumerate() {
            let mut near = mesh.tets[tet].iter().map(|node| of_node[*node as usize]);
            if *own == NONE
                && let Some(chamber) = near.find(|chamber| *chamber != NONE)
            {
                *own = chamber;
                found.push(tet);
            }
        }
    }
    out
}

/// The outside of the box as triangles for frequencies up to `highest` Hz,
/// coarse to fine: each frequency takes the coarsest that suits it.
pub fn outer_surfaces(
    geometry: &Geometry,
    highest: f64,
    sound_speed: f64,
    control: &MeshControl,
) -> Result<Vec<Surface>, String> {
    let mut out = Vec::new();
    for size in outer_sizes(highest, sound_speed) {
        let mut whole = Surface::default();
        for body in &geometry.outside {
            let diagonal = body.surface.triangulation.diagonal();
            let sizes = MeshSizes {
                max_size: Some(size.min(diagonal / 6.0)),
                // Small roundings and screw holes do not matter to the
                // sound: the elements need not follow them.
                min_size: Some(size.min(diagonal / 6.0) / 4.0),
                curvature: 2.0,
                ..MeshSizes::default()
            };
            let meshed = mesh_body(&body.surface, &sizes, control)
                .map_err(|e| format!("the outside of the box could not be meshed: {e}"))?;
            let mesh = &meshed.mesh;
            let mut place = vec![u32::MAX; mesh.nodes.len()];
            for face in &mesh.faces {
                let nodes = mesh.face_nodes(face);
                let corners = [nodes[0], nodes[1], nodes[2]].map(|node| {
                    if place[node] == u32::MAX {
                        place[node] = whole.nodes.len() as u32;
                        whole.nodes.push(meters(mesh.nodes[node]));
                    }
                    place[node]
                });
                whole.triangles.push(corners);
                whole.groups.push(
                    body.groups
                        .get(face.face as usize)
                        .copied()
                        .unwrap_or(OTHERS),
                );
            }
        }
        if whole.triangles.is_empty() {
            return Err("the box has no outside".to_owned());
        }
        out.push(whole);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plate of the sizes given with a corner at the origin.
    fn block([x, y, z]: [f64; 3]) -> Triangulation {
        let p = |i: usize| {
            [
                if i & 1 == 0 { 0.0 } else { x },
                if i & 2 == 0 { 0.0 } else { y },
                if i & 4 == 0 { 0.0 } else { z },
            ]
        };
        // Each side counter-clockwise from outside.
        let quads = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let mut out = Triangulation {
            points: (0..8).map(p).collect(),
            ..Triangulation::default()
        };
        for (face, [a, b, c, d]) in quads.into_iter().enumerate() {
            out.triangles.extend([[a, b, c], [a, c, d]]);
            out.faces.extend([face as u32; 2]);
        }
        out
    }

    /// A panel of its own is one panel whichever side of it is looked at; the
    /// sides of a box made of one body are panels of their own, named as one
    /// in front of the box names them.
    #[test]
    fn a_box_of_one_body_has_a_panel_for_each_side() {
        assert!(is_plate(&block([300.0, 400.0, 18.0])));
        assert!(!is_plate(&block([300.0, 400.0, 250.0])));

        let stand = Stand::new([0.0, -1.0, 0.0], [0.0, 0.3, 1.0]).unwrap();
        assert_eq!(stand.up, [0.0, 0.0, 1.0]);
        let mut panels = Panels {
            stand,
            names: vec!["Shell", "Brace"],
            found: BTreeMap::new(),
        };
        let top = panels.group(0, false, [0.0, 0.0, 1.0]);
        // The front looks along -y: a listener there has +x to the right.
        let right = panels.group(0, false, [1.0, 0.0, 0.0]);
        let askew = panels.group(0, false, [0.7, 0.7, 0.1]);
        let brace = panels.group(1, true, [0.0, 0.0, 1.0]);
        assert_eq!(panels.group(1, true, [0.0, 0.0, -1.0]), brace);
        assert_eq!(panels.group(0, false, [0.0, 0.0, 1.0]), top);
        let name = |group: u32| panels.found[&group].as_str();
        assert_eq!(name(top), "Shell, top");
        assert_eq!(name(right), "Shell, right side");
        assert_eq!(name(askew), "Shell");
        assert_eq!(name(brace), "Brace");
    }

    /// The front of a box is where its first driver looks that looks to a
    /// side: past one that fires down, and against the look of one that is
    /// mounted with its rear outside. A box that only fires down stands as
    /// the design does.
    #[test]
    fn a_box_with_a_driver_that_fires_down_has_a_front() {
        let up = [0.0, 0.0, 2.0];
        let down = ([0.0; 3], [0.0, 0.0, -1.0]);
        let inward = ([0.0; 3], [1.0, 0.0, 0.0]);
        let chamber = AirSide::Chamber(0);
        let sides = |front, rear| super::super::loudspeaker_box::DriverSides { front, rear };
        let air = BoxAir {
            drivers: vec![
                sides(AirSide::Outside, chamber),
                sides(chamber, AirSide::Outside),
            ],
            ..BoxAir::default()
        };
        let front = |cones: &[(Vec3, Vec3)]| stand_of(&air, cones, up).unwrap().front;
        assert_eq!(front(&[down, inward]), [-1.0, 0.0, 0.0]);
        assert_eq!(looks_aside(&air, &[down], up), None);
        assert_eq!(front(&[down]), [0.0, -1.0, 0.0]);
    }

    /// The air of two chambers that a port joins is told apart at the port's
    /// middle when its inner end is picked and its air is in neither; without
    /// such a port nothing is told apart.
    #[test]
    fn the_air_of_two_joined_chambers_is_told_apart() {
        use super::super::loudspeaker_box::{AirChamber, FoundPort};
        // Chambers of 100 mm, a way of 80 mm between them.
        let chamber = |from: f64| {
            let mut surface = block([100.0; 3]);
            surface.points.iter_mut().for_each(|p| p[0] += from);
            AirChamber {
                volume: 1e6,
                damping: Vec::new(),
                point: [from + 50.0, 50.0, 50.0],
                surface,
            }
        };
        let port = FoundPort {
            from: AirSide::Chamber(0),
            to: AirSide::Chamber(1),
            length: 80.0,
            area: 100.0,
            mouth_area: 100.0,
            even_length: 80.0,
            mouth: [180.0, 50.0, 50.0],
            out: [1.0, 0.0, 0.0],
            wall_behind: None,
        };
        let mut air = BoxAir {
            chambers: vec![chamber(0.0), chamber(180.0)],
            ports: vec![port],
            ..BoxAir::default()
        };
        // A chain of elements along x, 20 mm each, that share their ends'
        // nodes: three nodes in the plane of every end.
        let mut mesh = AirMesh::default();
        for k in 0..15 {
            let x = 0.02 * f64::from(k);
            mesh.nodes
                .extend([[x, 0.05, 0.05], [x, 0.053, 0.05], [x, 0.05, 0.053]]);
        }
        for k in 0..14u32 {
            let [a, b, c, d] = [3 * k, 3 * k + 1, 3 * k + 2, 3 * k + 3];
            mesh.tets.push([a, b, c, d, a, b, c, d, a, b]);
        }
        let wanted: Vec<u32> = (0..14).map(|k| u32::from(k >= 7)).collect();
        assert_eq!(chambers_of(&air, &mesh), wanted);
        air.ports[0].to = AirSide::Outside;
        assert!(chambers_of(&air, &mesh).is_empty());
    }

    /// The rear of a cone drawn as a thin sheet is its own back, not the
    /// magnet's behind it; of a driver drawn as one closed body it is the
    /// back within the cone's outline.
    #[test]
    fn the_rear_of_a_cone_is_found_on_its_driver() {
        let axis = [0.0, 0.0, 1.0];
        let area = |tree: &Bvh, count: usize| -> f64 {
            (0..count)
                .filter_map(|t| normal_of(*tree.triangle(t)))
                .map(|(_, area)| area / 2.0)
                .sum()
        };
        let cone_on_top = |surface: &Triangulation, height: f64| {
            driver_surface(
                &[surface],
                &[crate::driver_data::ConeFace {
                    at: [40.0, 50.0, height],
                    normal: axis,
                }],
            )
        };
        // 1 mm thin: its own back.
        let thin = block([100.0, 100.0, 1.0]);
        let rear = rear_of(&cone_on_top(&thin, 1.0), axis);
        assert!((area(&rear, 2) - 1e4).abs() < 1e-6);
        assert!(rear.closest([50.0, 50.0, 0.0]).unwrap().distance < 1e-9);
        // 60 mm thick: the back of the whole body.
        let thick = block([100.0, 100.0, 60.0]);
        let rear = rear_of(&cone_on_top(&thick, 60.0), axis);
        assert!((area(&rear, 2) - 1e4).abs() < 1e-6);
    }
}
