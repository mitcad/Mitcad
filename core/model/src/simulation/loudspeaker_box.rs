// SPDX-License-Identifier: MIT
//! The air of a loudspeaker study's bodies (mitcad#7998): the closed regions
//! the kernel finds between the box's bodies and the drivers with every
//! port's mouth closed, sorted into chambers and ports, with what is on each
//! side of each driver ([`find_air`]). A slit around a driver's frame is
//! closed first when it is narrow enough; a box that still leaks is refused
//! with the place.

use mitcad_acoustics::Side;
use mitcad_tetmesh::Triangulation;
use mitcad_vec3::{self as v3, Vec3};
use serde::Serialize;

use super::loudspeaker_air::{Axes, MouthPlane, Seal, inside, leak, passage, reach_of, seal};
use super::mesher::triangulation;
use crate::driver_data::ConeFace;
use crate::features::face_refs::sheet_spec;
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::mesh_tools::bvh::Bvh;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::surfaces::{PatchBoundary, PatchContinuity, PatchLoopSpec};
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, RegionKey, SegmentKey};

/// The bodies are triangulated to within this, mm.
const DEVIATION: f64 = 0.05;
/// The largest angle between neighboring triangles, in radians.
const ANGLE: f64 = 0.2;
/// A region's triangle this near a surface lies on it, mm: both are
/// triangulated to within [`DEVIATION`].
const ON: f64 = 0.15;
/// The features the study's own sheets are named after: none of a design's.
const SHEETS: u64 = 1 << 52;
/// A closed space without a driver or a port is told of from this volume on,
/// mm³ (a tenth of a litre).
const WORTH_TELLING: f64 = 1e5;

/// What a study's body is to the air.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AirPart {
    /// A panel, a brace, a port's tube.
    Wall,
    /// A body of a driver or a passive radiator, by its place in
    /// [`AirInput::drivers`].
    Driver(usize),
    /// Damping material, which the air goes through, by its place in the
    /// study's list.
    Damping(usize),
}

/// A body of the study where the design places it.
pub struct AirBody<'a, S> {
    pub name: String,
    pub shape: &'a S,
    pub part: AirPart,
}

/// A driver or a passive radiator.
#[derive(Debug, Clone, PartialEq)]
pub struct AirDriver {
    pub name: String,
    /// The places of its cone's faces, in the design's coordinates.
    pub cone: Vec<ConeFace>,
    /// Its back is closed: nothing of it moves the air behind.
    pub closed_back: bool,
}

impl AirDriver {
    /// Axes at the middle of its cone, `n` the way it looks.
    pub fn axes(&self) -> Option<Axes> {
        let mut way = [0.0; 3];
        let mut middle = [0.0; 3];
        for face in &self.cone {
            way = v3::add(way, face.normal);
            middle = v3::add_scaled(middle, face.at, 1.0 / self.cone.len() as f64);
        }
        Axes::along(middle, way)
    }
}

/// A rim on a body where the design places it.
pub struct AirRim<'a, S> {
    pub shape: &'a S,
    pub edges: &'a [EdgeName],
}

/// A port as the study names it.
pub struct AirPort<'a, S> {
    pub name: String,
    pub mouth: AirRim<'a, S>,
    pub inner: Option<AirRim<'a, S>>,
}

/// What the air is found between.
pub struct AirInput<'a, S> {
    pub bodies: Vec<AirBody<'a, S>>,
    pub drivers: Vec<AirDriver>,
    pub ports: Vec<AirPort<'a, S>>,
}

/// Why no air was found.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AirProblem {
    pub text: String,
    /// Where the box leaks, in the design's coordinates.
    pub at: Option<Vec3>,
    /// How wide it is there, mm.
    pub width: Option<f64>,
}

impl From<String> for AirProblem {
    fn from(text: String) -> Self {
        Self {
            text,
            at: None,
            width: None,
        }
    }
}

/// A side of a driver or an end of a port.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AirSide {
    Outside,
    /// By its place in [`BoxAir::chambers`].
    Chamber(usize),
    /// The driver's own closed back.
    Closed,
}

impl AirSide {
    pub fn side(self) -> Side {
        match self {
            Self::Outside => Side::Outside,
            Self::Chamber(chamber) => Side::Chamber(chamber),
            Self::Closed => Side::Closed,
        }
    }
}

/// A chamber of the box.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AirChamber {
    /// Its air without the ports', damping material and all, mm³.
    pub volume: f64,
    /// The damping material in it by the study's list, each with its volume,
    /// mm³.
    pub damping: Vec<(usize, f64)>,
    /// A place in its air.
    pub point: Vec3,
    /// Its surface, for the view.
    #[serde(skip)]
    pub surface: Triangulation,
}

/// What lies on each side of a driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct DriverSides {
    pub front: AirSide,
    pub rear: AirSide,
}

/// A port as it was found.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct FoundPort {
    /// The chamber it leads into from its mouth.
    pub from: AirSide,
    /// What its mouth opens to.
    pub to: AirSide,
    /// mm.
    pub length: f64,
    /// Its smallest section, mm².
    pub area: f64,
    /// Its mouth's, mm²: of a flared port more.
    pub mouth_area: f64,
    /// The length of a port of that section all the way with the same air to
    /// move, mm.
    pub even_length: f64,
    /// The mouth's middle, and the way out of it.
    pub mouth: Vec3,
    pub out: Vec3,
    /// A wall this near behind its inner end, mm.
    pub wall_behind: Option<f64>,
}

/// The slit around a driver's frame that counts as sealed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SealedSlit {
    pub driver: usize,
    /// Its widest part, mm.
    pub widest: f64,
}

/// The air of a box.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct BoxAir {
    pub chambers: Vec<AirChamber>,
    pub drivers: Vec<DriverSides>,
    pub ports: Vec<FoundPort>,
    pub sealed: Vec<SealedSlit>,
    /// What the user should know, in words.
    pub notes: Vec<String>,
}

/// The surface bodies that close the box, for the meshes of its air and of
/// its outside (`loudspeaker_mesh`).
pub struct AirShapes<S> {
    /// By port: the sheet over its mouth.
    pub mouths: Vec<S>,
    pub seals: Vec<S>,
}

/// A mouth as the study closes it.
struct Closed<S> {
    sheet: S,
    surface: Triangulation,
    plane: MouthPlane,
}

/// A closed region of air.
struct Region {
    point: Vec3,
    surface: Triangulation,
    volume: f64,
    /// By driver: the area of its cone and of the rest of it that the region
    /// touches, mm².
    drivers: Vec<[f64; 2]>,
    /// By closed mouth: whether it ends there.
    mouths: Vec<bool>,
}

/// A line's worth of segments as a closed loop of a planar region.
fn polygon(points: &[[f64; 2]], first: u32) -> ProfileLoop {
    let n = points.len();
    let id = |i: usize| EntityUid(first + (i % n) as u32);
    ProfileLoop {
        segments: (0..n)
            .map(|i| ProfileSegment {
                key: SegmentKey::between(id(i), id(i + n - 1), id(i + 1)),
                geometry: SegmentGeometry::Line {
                    start: points[i],
                    end: points[(i + 1) % n],
                },
            })
            .collect(),
    }
}

/// The surface body that closes a slit.
fn seal_sheet<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    seal: &Seal,
) -> Result<Vec<K::Shape>, String> {
    let words = |e: crate::kernel::KernelError| e.to_string();
    match seal {
        Seal::Ring {
            axes, outer, inner, ..
        } => {
            let loops = vec![polygon(outer, 1), polygon(inner, 1 + outer.len() as u32)];
            let keys = loops
                .iter()
                .flat_map(|l| l.segments.iter().map(|s| s.key.clone()));
            let key = RegionKey::new(keys).ok_or("the slit has no edge")?;
            let frame = SketchFrame {
                origin: axes.origin,
                x_axis: axes.u,
                y_axis: axes.v,
            };
            kernel
                .patch_regions(feature, &frame, &[ProfileRegion { key, loops }])
                .map_err(words)
        }
        Seal::Collar {
            axes,
            radius,
            from,
            to,
            ..
        } => {
            let middle = axes.point([0.0; 2], 0.5 * (from + to));
            let circle = PathCurve {
                name: "c1".to_owned(),
                curve: Curve3::Conic {
                    center: middle,
                    normal: axes.n,
                    x_axis: axes.u,
                    major: *radius,
                    minor: *radius,
                    start: 0.0,
                    end: std::f64::consts::TAU,
                    closed: true,
                },
            };
            let frame = SketchFrame {
                origin: middle,
                x_axis: axes.u,
                y_axis: axes.v,
            };
            let spec = sheet_spec(feature, &frame, axes.n, 0.5 * (to - from));
            kernel
                .extrude_sheet(&spec, &[vec![circle]])
                .map(|sheet| vec![sheet])
                .map_err(words)
        }
    }
}

/// A rim closed by a flat sheet.
fn closed<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    name: &str,
    rim: &AirRim<'_, K::Shape>,
) -> Result<Closed<K::Shape>, String> {
    let sheet = kernel
        .patch_loop(&PatchLoopSpec {
            feature,
            body: rim.shape,
            boundary: PatchBoundary::Edges(rim.edges),
            openings: &[],
            curves: &[],
            continuity: PatchContinuity::G0,
            edge_continuity: &[],
            points: &[],
        })
        .map_err(|e| format!("the mouth of {name} cannot be closed: {e}"))?;
    let surface = triangulation(kernel, &sheet, DEVIATION, ANGLE)
        .map_err(|e| format!("the mouth of {name}: {e}"))?;
    let plane = plane_of(&surface).map_err(|e| format!("the mouth of {name}: {e}"))?;
    Ok(Closed {
        sheet,
        surface,
        plane,
    })
}

/// The plane, the middle and the area of a flat sheet.
fn plane_of(surface: &Triangulation) -> Result<MouthPlane, String> {
    let cross = |t: usize| {
        let [a, b, c] = surface.corners(t);
        v3::cross(v3::sub(b, a), v3::sub(c, a))
    };
    let normal = (0..surface.triangles.len())
        .map(cross)
        .max_by(|a, b| v3::norm(*a).total_cmp(&v3::norm(*b)))
        .and_then(v3::unit)
        .ok_or("its rim encloses nothing")?;
    let (mut area, mut center) = (0.0, [0.0; 3]);
    for t in 0..surface.triangles.len() {
        // A sheet's triangles look one way; those of the other side, if a
        // kernel gives both, are the same area again.
        let part = 0.5 * v3::dot(cross(t), normal);
        if part > 0.0 {
            let [a, b, c] = surface.corners(t);
            area += part;
            center = v3::add_scaled(center, v3::add(v3::add(a, b), c), part / 3.0);
        }
    }
    if area < 1e-6 {
        return Err("its rim encloses nothing".to_owned());
    }
    let center = v3::scale(center, 1.0 / area);
    if surface
        .points
        .iter()
        .any(|p| v3::dot(v3::sub(*p, center), normal).abs() > 0.05)
    {
        return Err("its rim does not lie in one plane".to_owned());
    }
    Ok(MouthPlane {
        center,
        normal,
        area,
        reach: reach_of(center, &surface.points),
    })
}

/// A driver's surface, for telling what touches it.
pub(super) struct DriverSurface {
    pub tree: Bvh,
    /// By triangle: whether it is the cone's.
    pub cone: Vec<bool>,
    /// The whole surface, mm².
    area: f64,
}

pub(super) fn driver_surface(bodies: &[&Triangulation], cone: &[ConeFace]) -> DriverSurface {
    let mut triangles = Vec::new();
    let mut faces = Vec::new();
    let mut area = 0.0;
    for (body, surface) in bodies.iter().enumerate() {
        for t in 0..surface.triangles.len() {
            let [a, b, c] = surface.corners(t);
            area += 0.5 * v3::norm(v3::cross(v3::sub(b, a), v3::sub(c, a)));
            triangles.push([a, b, c]);
            faces.push((body, surface.faces.get(t).copied().unwrap_or(0)));
        }
    }
    let tree = Bvh::of_triangles(triangles);
    // The faces the cone's places lie on, looking the same way.
    let mut own = Vec::new();
    for place in cone {
        let mut nearest: Option<(f64, usize)> = None;
        tree.near(place.at, 2.0 * ON, |t| {
            let [a, b, c] = *tree.triangle(t);
            let normal = v3::unit(v3::cross(v3::sub(b, a), v3::sub(c, a)));
            if normal.is_none_or(|n| v3::dot(n, place.normal) < 0.9) {
                return;
            }
            let point = crate::mesh_tools::bvh::closest_on_triangle(place.at, &[a, b, c]);
            let distance = v3::distance(point, place.at);
            if nearest.is_none_or(|(least, _)| distance < least) {
                nearest = Some((distance, t));
            }
        });
        if let Some((_, t)) = nearest {
            own.push(faces[t]);
        }
    }
    DriverSurface {
        cone: faces.iter().map(|face| own.contains(face)).collect(),
        tree,
        area,
    }
}

/// Everything read of the bodies before the regions are looked for.
struct Read<'a, S> {
    input: &'a AirInput<'a, S>,
    surfaces: Vec<Triangulation>,
    drivers: Vec<DriverSurface>,
    /// The ports' mouths, then the inner rims that are given: whose they are.
    mouths: Vec<Closed<S>>,
    inner: Vec<Option<usize>>,
}

impl<'a, S> Read<'a, S> {
    /// The surfaces of the bodies `which` takes.
    fn of(&self, which: impl Fn(AirPart) -> bool) -> Vec<&Triangulation> {
        self.input
            .bodies
            .iter()
            .zip(&self.surfaces)
            .filter(|(body, _)| which(body.part))
            .map(|(_, surface)| surface)
            .collect()
    }

    /// The bodies the air does not go through.
    fn solid(&self) -> Vec<&Triangulation> {
        self.of(|part| !matches!(part, AirPart::Damping(_)))
    }
}

/// The regions of air the bodies, the closed mouths and the seals close off.
fn regions<K: Kernel>(
    kernel: &K,
    read: &Read<'_, K::Shape>,
    seals: &[K::Shape],
) -> Result<Vec<Region>, String> {
    let tools: Vec<&K::Shape> = read
        .input
        .bodies
        .iter()
        .filter(|body| !matches!(body.part, AirPart::Damping(_)))
        .map(|body| body.shape)
        .chain(read.mouths.iter().map(|mouth| &mouth.sheet))
        .chain(seals)
        .collect();
    let found = kernel
        .boundary_regions(FeatureUid(SHEETS), &tools, &[], &[])
        .map_err(|e| format!("the closed spaces of the box cannot be found: {e}"))?;
    let solid = read.solid();
    let mut out = Vec::new();
    for region in found.regions {
        if solid.iter().any(|body| inside(body, region.point)) {
            continue;
        }
        let surface = triangulation(kernel, &region.shape, DEVIATION, ANGLE)
            .map_err(|e| format!("a chamber: {e}"))?;
        let volume = kernel
            .mass_properties(&region.shape)
            .map_err(|e| format!("the volume of a chamber cannot be measured: {e}"))?
            .volume;
        let mut drivers = vec![[0.0; 2]; read.drivers.len()];
        let mut mouths = vec![false; read.mouths.len()];
        for t in 0..surface.triangles.len() {
            let [a, b, c] = surface.corners(t);
            let cross = v3::cross(v3::sub(b, a), v3::sub(c, a));
            let area = 0.5 * v3::norm(cross);
            let Some(normal) = v3::unit(cross) else {
                continue;
            };
            let middle = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
            for (driver, touched) in read.drivers.iter().zip(&mut drivers) {
                let Some(near) = driver.tree.closest(middle).filter(|c| c.distance <= ON) else {
                    continue;
                };
                // Out of the air is into the driver: a wall beside it looks
                // another way.
                let [p, q, r] = *driver.tree.triangle(near.triangle);
                let own = v3::unit(v3::cross(v3::sub(q, p), v3::sub(r, p)));
                if own.is_some_and(|own| v3::dot(own, normal) < -0.5) {
                    touched[usize::from(!driver.cone[near.triangle])] += area;
                }
            }
            for (mouth, ends) in read.mouths.iter().zip(&mut mouths) {
                let plane = &mouth.plane;
                let off = v3::dot(v3::sub(middle, plane.center), plane.normal).abs();
                if off <= 1e-3 && v3::dot(normal, plane.normal).abs() > 0.999 {
                    *ends |= on_sheet(&mouth.surface, middle);
                }
            }
        }
        out.push(Region {
            point: region.point,
            surface,
            volume,
            drivers,
            mouths,
        });
    }
    // The largest first, so that the chambers keep their order while the
    // design changes a little.
    out.sort_by(|a, b| b.volume.total_cmp(&a.volume));
    Ok(out)
}

/// Whether a point in a flat sheet's plane lies on the sheet.
pub(super) fn on_sheet(surface: &Triangulation, p: Vec3) -> bool {
    (0..surface.triangles.len()).any(|t| {
        let near = crate::mesh_tools::bvh::closest_on_triangle(p, &surface.corners(t));
        v3::distance(near, p) < 2e-3
    })
}

/// A place in the air right behind a driver, for looking for the leak.
fn behind(read: &Read<'_, impl Sized>, driver: usize, axes: &Axes) -> Option<Vec3> {
    let solid = read.solid();
    let mut places: Vec<(f64, Vec3)> = read
        .of(|part| part == AirPart::Driver(driver))
        .iter()
        .flat_map(|surface| (0..surface.triangles.len()).map(|t| surface.corners(t)))
        .filter_map(|[a, b, c]| {
            let normal = v3::unit(v3::cross(v3::sub(b, a), v3::sub(c, a)))?;
            let middle = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
            (v3::dot(normal, axes.n) < -0.5)
                .then(|| (axes.local(middle).1, v3::add_scaled(middle, normal, 0.5)))
        })
        .collect();
    places.sort_by(|a, b| a.0.total_cmp(&b.0));
    places
        .into_iter()
        .take(200)
        .map(|(_, p)| p)
        .find(|p| !solid.iter().any(|body| inside(body, *p)))
}

/// The sides of a driver among the regions; None when no region touches it.
fn sides_of(
    regions: &[Region],
    driver: usize,
    name: &str,
    has_cone: bool,
    area: f64,
) -> Result<Option<[Option<usize>; 2]>, String> {
    /// Less than this of a side is a trace, mm².
    const TRACE: f64 = 1.0;
    let touching: Vec<usize> = (0..regions.len())
        .filter(|r| regions[*r].drivers[driver].iter().sum::<f64>() > TRACE)
        .collect();
    if touching.is_empty() {
        return Ok(None);
    }
    if touching
        .iter()
        .any(|r| regions[*r].drivers[driver].iter().sum::<f64>() > 0.99 * area)
    {
        return Err(format!(
            "{name} stands free in a chamber: both sides of its cone are in the same air"
        ));
    }
    if !has_cone {
        return match touching[..] {
            [only] => Ok(Some([None, Some(only)])),
            _ => Err(format!(
                "{name} has air of the box on both sides: pick the faces of its cone in Driver Data, so that its front is known"
            )),
        };
    }
    let largest = |side: usize, but: Option<usize>| {
        touching
            .iter()
            .copied()
            .filter(|r| Some(*r) != but && regions[*r].drivers[driver][side] > TRACE)
            .max_by(|a, b| {
                let area = |r: &usize| regions[*r].drivers[driver][side];
                area(a).total_cmp(&area(b))
            })
    };
    let front = largest(0, None);
    let rear = largest(1, front);
    Ok(Some([front, rear]))
}

/// Finds the air of a box: see the module docs. `stopped` tells between two
/// steps whether to end.
pub fn find_air<K: Kernel>(
    kernel: &K,
    input: &AirInput<'_, K::Shape>,
    stopped: &dyn Fn() -> bool,
) -> Result<(BoxAir, AirShapes<K::Shape>), AirProblem> {
    let check = || {
        if stopped() {
            Err(AirProblem::from(
                mitcad_acoustics::AcousticsError::Cancelled.to_string(),
            ))
        } else {
            Ok(())
        }
    };
    if input.drivers.is_empty() {
        return Err(
            "no driver is among the study's bodies: give a component its driver data"
                .to_owned()
                .into(),
        );
    }
    let mut surfaces = Vec::with_capacity(input.bodies.len());
    for body in &input.bodies {
        check()?;
        surfaces.push(
            triangulation(kernel, body.shape, DEVIATION, ANGLE)
                .map_err(|e| format!("body {}: {e}", body.name))?,
        );
    }
    let mut mouths = Vec::new();
    let mut sheets = 0;
    let mut feature = || {
        sheets += 1;
        FeatureUid(SHEETS + sheets)
    };
    for port in &input.ports {
        mouths.push(closed(kernel, feature(), &port.name, &port.mouth)?);
    }
    let mut inner = Vec::with_capacity(input.ports.len());
    for port in &input.ports {
        inner.push(match &port.inner {
            Some(rim) => {
                mouths.push(closed(kernel, feature(), &port.name, rim)?);
                Some(mouths.len() - 1)
            }
            None => None,
        });
    }
    let drivers = input
        .drivers
        .iter()
        .enumerate()
        .map(|(index, driver)| {
            let own: Vec<&Triangulation> = input
                .bodies
                .iter()
                .zip(&surfaces)
                .filter(|(body, _)| body.part == AirPart::Driver(index))
                .map(|(_, surface)| surface)
                .collect();
            driver_surface(&own, &driver.cone)
        })
        .collect();
    let read = Read {
        input,
        surfaces,
        drivers,
        mouths,
        inner,
    };
    check()?;
    let mut found = regions(kernel, &read, &[])?;
    let sides = |found: &[Region]| {
        input
            .drivers
            .iter()
            .enumerate()
            .map(|(i, driver)| {
                let area = read.drivers[i].area;
                sides_of(found, i, &driver.name, !driver.cone.is_empty(), area)
            })
            .collect::<Result<Vec<_>, String>>()
    };
    let mut sealed = Vec::new();
    let mut seals = Vec::new();
    let mut around = sides(&found)?;
    // The first driver that needs closed air and has none. One closed at its
    // back may stand on the box, away from its air.
    let open = |around: &[Option<[Option<usize>; 2]>]| {
        let none = |own: &Option<[Option<usize>; 2]>| own.is_none();
        around
            .iter()
            .zip(&input.drivers)
            .position(|(own, driver)| none(own) && !driver.closed_back)
            .or_else(|| around.iter().all(none).then_some(0))
    };
    if open(&around).is_some() {
        // A slit around a frame, before a leak is looked for.
        for (index, driver) in input.drivers.iter().enumerate() {
            check()?;
            let own = read.of(|part| part == AirPart::Driver(index));
            let others = read
                .of(|part| !matches!(part, AirPart::Damping(_)) && part != AirPart::Driver(index));
            if around[index].is_some() {
                continue;
            }
            let Some(slit) = driver.axes().and_then(|axes| seal(&own, &others, &axes)) else {
                continue;
            };
            sealed.push(SealedSlit {
                driver: index,
                widest: slit.widest(),
            });
            seals.extend(
                seal_sheet(kernel, feature(), &slit).map_err(|e| {
                    format!("the slit around {} cannot be closed: {e}", driver.name)
                })?,
            );
        }
        if !seals.is_empty() {
            check()?;
            found = regions(kernel, &read, &seals)?;
            around = sides(&found)?;
        }
    }
    if let Some(open) = open(&around) {
        check()?;
        return Err(leaking(&read, open));
    }
    let air = sort(input, &read, found, &around, sealed)?;
    let mouths = read
        .mouths
        .into_iter()
        .take(input.ports.len())
        .map(|mouth| mouth.sheet)
        .collect();
    Ok((air, AirShapes { mouths, seals }))
}

/// The refusal of a box that no closed air is behind a driver of.
fn leaking(read: &Read<'_, impl Sized>, driver: usize) -> AirProblem {
    let name = &read.input.drivers[driver].name;
    let Some(axes) = read.input.drivers[driver].axes() else {
        return format!(
            "no closed air was found behind {name}: pick the faces of its cone in Driver Data, so that MitCad can look for the leak"
        )
        .into();
    };
    let mut bodies = read.solid();
    bodies.extend(read.mouths.iter().map(|mouth| &mouth.surface));
    match behind(read, driver, &axes).and_then(|from| leak(&bodies, from)) {
        Some(place) => AirProblem {
            text: format!(
                "the box leaks behind {name}: the opening is about {:.1} mm wide at its narrowest place",
                place.width
            ),
            at: Some(place.at),
            width: Some(place.width),
        },
        None => format!(
            "no closed air was found behind {name}, and the place where the box leaks was not found: look for a very small gap between the panels"
        )
        .into(),
    }
}

/// A port among the regions, before its chamber has a place.
struct Sorted {
    from: usize,
    to: Option<usize>,
    /// The region between its mouth and its inner rim, when that is given.
    duct: Option<usize>,
    /// The air of the port that its chamber's region has in it, mm³.
    air: f64,
    port: FoundPort,
}

/// The port `index` among the regions.
fn sort_port(
    read: &Read<'_, impl Sized>,
    found: &[Region],
    index: usize,
) -> Result<Sorted, String> {
    let name = &read.input.ports[index].name;
    let mouth = &read.mouths[index].plane;
    let ends_at = |mouth: usize, but: Option<usize>| {
        (0..found.len()).find(|r| Some(*r) != but && found[*r].mouths[mouth])
    };
    let nowhere = || format!("{name} leads into no closed chamber of the box");
    let mut port = FoundPort {
        from: AirSide::Outside,
        to: AirSide::Outside,
        length: 0.0,
        area: 0.0,
        mouth_area: mouth.area,
        even_length: 0.0,
        mouth: mouth.center,
        out: mouth.normal,
        wall_behind: None,
    };
    if let Some(inner) = read.inner[index] {
        let duct = (0..found.len())
            .find(|r| found[*r].mouths[index] && found[*r].mouths[inner])
            .ok_or_else(|| {
                format!("the two rims of {name} are not the ends of one closed way of air")
            })?;
        let from = ends_at(inner, Some(duct)).ok_or_else(nowhere)?;
        port.area = mouth.area.min(read.mouths[inner].plane.area);
        port.length = found[duct].volume / port.area;
        port.even_length = port.length;
        // Out of the duct.
        let step = v3::add_scaled(mouth.center, mouth.normal, 0.2);
        if inside(&found[duct].surface, step) {
            port.out = v3::scale(mouth.normal, -1.0);
        }
        return Ok(Sorted {
            from,
            to: ends_at(index, Some(duct)),
            duct: Some(duct),
            air: 0.0,
            port,
        });
    }
    let way = passage(&read.solid(), mouth).map_err(|e| format!("{name}: {e}"))?;
    let step = v3::add_scaled(mouth.center, way.inward, 0.2);
    let from = (0..found.len())
        .find(|r| found[*r].mouths[index] && inside(&found[*r].surface, step))
        .ok_or_else(nowhere)?;
    port.area = way.area;
    port.length = way.length;
    port.even_length = way.even_length;
    port.wall_behind = way.wall_behind;
    port.out = v3::scale(way.inward, -1.0);
    Ok(Sorted {
        from,
        to: ends_at(index, Some(from)),
        duct: None,
        air: way.volume,
        port,
    })
}

/// A closed surface's volume, mm³.
fn volume_of(surface: &Triangulation) -> f64 {
    let Some(first) = surface.points.first().copied() else {
        return 0.0;
    };
    (0..surface.triangles.len())
        .map(|t| {
            let [a, b, c] = surface.corners(t).map(|p| v3::sub(p, first));
            v3::dot(a, v3::cross(b, c)) / 6.0
        })
        .sum::<f64>()
        .abs()
}

/// Makes chambers and ports of the regions.
fn sort<S>(
    input: &AirInput<'_, S>,
    read: &Read<'_, S>,
    found: Vec<Region>,
    around: &[Option<[Option<usize>; 2]>],
    sealed: Vec<SealedSlit>,
) -> Result<BoxAir, AirProblem> {
    let ports = (0..input.ports.len())
        .map(|index| sort_port(read, &found, index))
        .collect::<Result<Vec<_>, String>>()?;
    let is_duct = |region: usize| ports.iter().any(|port| port.duct == Some(region));
    let used = |region: usize| {
        around
            .iter()
            .flatten()
            .any(|sides| sides.contains(&Some(region)))
            || ports
                .iter()
                .any(|port| port.from == region || port.to == Some(region))
    };
    // The place of each region's chamber.
    let mut place = vec![None; found.len()];
    let mut count = 0;
    let mut left_out = 0.0;
    for region in 0..found.len() {
        if is_duct(region) {
            continue;
        }
        if used(region) {
            place[region] = Some(count);
            count += 1;
        } else if found[region].volume >= WORTH_TELLING {
            left_out += found[region].volume;
        }
    }
    let side = |region: Option<usize>| {
        region
            .and_then(|region| place[region])
            .map_or(AirSide::Outside, AirSide::Chamber)
    };
    let mut air = BoxAir {
        drivers: around
            .iter()
            .zip(&input.drivers)
            .map(|(sides, driver)| {
                let [front, rear] = sides.unwrap_or_default();
                DriverSides {
                    front: side(front),
                    rear: if driver.closed_back {
                        AirSide::Closed
                    } else {
                        side(rear)
                    },
                }
            })
            .collect(),
        ports: ports
            .iter()
            .map(|sorted| FoundPort {
                from: side(Some(sorted.from)),
                to: side(sorted.to),
                ..sorted.port
            })
            .collect(),
        ..BoxAir::default()
    };
    for slit in &sealed {
        air.notes.push(format!(
            "The slit of up to {:.1} mm around the frame of {} counts as sealed: a gasket has to close it.",
            slit.widest, input.drivers[slit.driver].name
        ));
    }
    air.sealed = sealed;
    for (port, sorted) in input.ports.iter().zip(&ports) {
        if let Some(near) = sorted.port.wall_behind {
            air.notes.push(format!(
                "A wall is {near:.0} mm behind the inner end of {}. If the port bends there, pick the rim of its inner end.",
                port.name
            ));
        }
    }
    if left_out > 0.0 {
        air.notes.push(format!(
            "{:.1} L of closed space have no driver and no port and are left out.",
            left_out * 1e-6
        ));
    }
    for (region, own) in found.into_iter().enumerate() {
        let Some(chamber) = place[region] else {
            continue;
        };
        let port_air: f64 = ports
            .iter()
            .filter(|port| port.from == region)
            .map(|port| port.air)
            .sum();
        debug_assert_eq!(chamber, air.chambers.len());
        air.chambers.push(AirChamber {
            volume: own.volume - port_air,
            damping: Vec::new(),
            point: own.point,
            surface: own.surface,
        });
    }
    // Which chamber a body of damping material is in.
    for (body, surface) in input.bodies.iter().zip(&read.surfaces) {
        let AirPart::Damping(index) = body.part else {
            continue;
        };
        let within = (0..surface.triangles.len())
            .filter_map(|t| {
                let [a, b, c] = surface.corners(t);
                let normal = v3::unit(v3::cross(v3::sub(b, a), v3::sub(c, a)))?;
                let middle = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
                Some(v3::add_scaled(middle, normal, -0.3))
            })
            .take(20)
            .find_map(|p| (0..air.chambers.len()).find(|c| inside(&air.chambers[*c].surface, p)));
        match within {
            Some(chamber) => air.chambers[chamber]
                .damping
                .push((index, volume_of(surface))),
            None => air.notes.push(format!(
                "The damping material {} is in no chamber of the box and is left out.",
                body.name
            )),
        }
    }
    Ok(air)
}

#[cfg(test)]
#[path = "loudspeaker_box_tests.rs"]
mod tests;
