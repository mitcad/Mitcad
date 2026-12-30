// SPDX-License-Identifier: MIT
//! A flat face a component is mounted on, read for Mount Component
//! (mitcad#6892; `reference/linked-designs.md`, "Mount Component"): its
//! outline, its middle and straight edges to place by, and the holes that
//! are in it already, with their threads and depths.
//!
//! The face is read on the occurrence clicked, as it was before a feature
//! (a mount being edited is planned on the face as it was before its own
//! holes): the definition's body, or the pieces assembly cuts left of it on
//! that occurrence. What a joint names (the face, its edges, the holes'
//! rims) is named on the definition's body when it has it, else on the
//! piece, as the joint resolves it.

use std::cell::OnceCell;
use std::collections::BTreeSet;

use super::cosmetic_threads::BodyThreads;
use super::mount_setup::{MOUNT_TOLERANCE, listed_edges_of, slot_centre};
use super::{Document, ModelError, invalid};
use crate::assembly_cut::Machined;
use crate::datum::{CurveGeometry, SurfaceGeometry, Vec3};
use crate::exchange::BodyKind;
use crate::face_outline::{curve_distance, face_curves, outline_middle};
use crate::features::hole_sizes;
use crate::features::thread_table::{self, ThreadStandard};
use crate::features::{FeatureDef, GeomRef};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::{frame_along, frame_parts};
use crate::kernel::{Curve3, Kernel};
use crate::thread_mates::ResolvedThread;
use crate::topo::{EdgeName, FaceBoundaryRef, FaceName};
use mitcad_vec3::{add_scaled, cross, dot, norm, scale, sub, unit};

/// How far from parallel an axis may be to the face's normal, or an edge to
/// its plane (the sine of the angle).
const SQUARE: f64 = 1e-3;

/// How far outside the face its axes are followed from, mm.
const LEAD: f64 = 0.5;

/// How far above a coarse thread's minor diameter its tap drill is taken to
/// reach, mm: the drill sizes' rounding.
const DRILL_SLACK: f64 = 0.051;

/// The thread of a hole in the face: made by a feature of a design, or
/// told by an imported hole's diameter (`imported`).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceHoleThread {
    /// `M5`, `M8x1`.
    pub designation: String,
    /// The screw size it takes (`M5`), None for a thread no such screw fits
    /// (an inch thread, a fine pitch).
    pub size: Option<String>,
    /// How far from the face the thread reaches, mm; None when the thread
    /// is told by the diameter, which gives no length.
    pub reach: Option<f64>,
    pub imported: bool,
}

/// A round hole that opens on the face.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceHole {
    /// Where its axis meets the face, in its component's coordinates.
    pub centre: Vec3,
    /// The diameter of its narrowest part: what a screw goes through.
    pub diameter: f64,
    /// Its rim on the face, as a joint names it; None when no edge of it
    /// is named.
    pub rim: Option<GeomRef>,
    /// How deep its round walls go, mm from the face.
    pub wall: f64,
    /// Where its axis meets material, mm from the face: a blind hole's
    /// floor, a tube's far wall. None through everything.
    pub floor: Option<f64>,
    pub thread: Option<FaceHoleThread>,
}

impl FaceHole {
    /// Whether the material closes it where its wall ends (a drill point is
    /// less than a radius deep).
    pub fn blind(&self) -> bool {
        self.floor
            .is_some_and(|f| f <= self.wall + self.diameter / 2.0 + MOUNT_TOLERANCE)
    }
}

/// A straight edge of the face: as a joint names it, and its ends.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceEdge {
    pub geometry: GeomRef,
    pub start: Vec3,
    pub end: Vec3,
}

/// A flat face a component goes on (see the module documentation), in its
/// component's coordinates.
#[derive(Debug, Clone)]
pub struct TargetFace<S> {
    /// The definition's body the face is on.
    pub body: BodyUid,
    /// The face as a joint names it.
    pub geometry: GeomRef,
    /// The body as the occurrence shows it: itself, or its pieces.
    pub shapes: Vec<S>,
    /// The unit normal, out of the material.
    pub normal: Vec3,
    /// The middle of the face's outline.
    pub middle: Vec3,
    /// Along the face's longest straight edge, else the face's own axis.
    pub along: Vec3,
    /// That edge; None on a face without straight edges.
    pub align: Option<GeomRef>,
    /// The straight edges that have names.
    pub edges: Vec<FaceEdge>,
    /// The outer circle of a round face: its edge, centre and radius.
    pub circle: Option<(GeomRef, Vec3, f64)>,
    pub curves: Vec<Curve3>,
    pub holes: Vec<FaceHole>,
}

/// How a hole's axis meets the face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum FaceFit {
    /// Past the face's edge, or over an opening in it.
    NoMaterial,
    /// On the face, a hole of its diameter breaking through its edge.
    BreaksEdge,
    Fits,
}

/// Whether two face names are the same face or one a piece of the other.
fn same_face(a: &FaceName, b: &FaceName) -> bool {
    a.matches(b) || b.matches(a)
}

/// A circle on the face's plane: its centre, radius and edge.
type Rim = (Vec3, f64, Option<EdgeName>);

/// A round wall of a hole square to the face: where it starts and ends, mm
/// from the face, its radius and a point of its axis on the face's plane.
struct HoleWall {
    centre: Vec3,
    radius: f64,
    from: f64,
    to: f64,
    face: FaceName,
}

/// The holes' round walls of a shape square to a face at `origin` with the
/// outward `normal`.
fn hole_walls<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    origin: Vec3,
    normal: Vec3,
) -> Vec<HoleWall> {
    // The cylinders in one pass where the kernel lists them so.
    let names: Vec<String> = match kernel.face_geometries(shape) {
        Ok(listed) => listed
            .into_iter()
            .filter(|(_, surface)| {
                matches!(surface, SurfaceGeometry::Cylinder { axis, .. }
                    if unit(*axis).is_some_and(|a| norm(cross(a, normal)) <= SQUARE))
            })
            .filter_map(|(names, _)| names.into_iter().next())
            .collect(),
        Err(_) => kernel
            .faces(shape)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|info| info.names.into_iter().next())
            .collect(),
    };
    let mut walls = Vec::new();
    for name in names {
        let Ok(face) = name.parse::<FaceName>() else {
            continue;
        };
        let Ok(cylinder) = kernel.face_cylinder(shape, &face) else {
            continue;
        };
        let Some(axis) = unit(cylinder.axis.direction) else {
            continue;
        };
        if !cylinder.internal || norm(cross(axis, normal)) > SQUARE {
            continue;
        }
        let low = cylinder.axis.origin;
        let high = add_scaled(low, axis, cylinder.length);
        let depth = |p: Vec3| dot(sub(origin, p), normal);
        let (a, b) = (depth(low), depth(high));
        walls.push(HoleWall {
            centre: add_scaled(low, normal, a),
            radius: cylinder.radius,
            from: a.min(b),
            to: a.max(b),
            face,
        });
    }
    walls.sort_by(|a, b| a.from.total_cmp(&b.from));
    walls
}

/// The distances from the face at `point` along `-normal` where a shape's
/// material starts and ends, in order; None when the kernel cannot tell.
fn depths_at<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    point: Vec3,
    normal: Vec3,
) -> Option<Vec<f64>> {
    let bounds = kernel.bounding_box(shape).ok().flatten()?;
    let reach = norm(sub(bounds.max, bounds.min)) + 1.0;
    let from = add_scaled(point, normal, LEAD);
    let to = add_scaled(point, normal, -reach);
    let hits = kernel.segment_crossings(shape, from, to).ok()?;
    let mut depths: Vec<f64> = hits
        .iter()
        .map(|(t, _)| t * (LEAD + reach) - LEAD)
        .collect();
    depths.sort_by(f64::total_cmp);
    depths.dedup_by(|b, a| (*b - *a).abs() < 1e-6);
    Some(depths)
}

/// The ISO metric size whose coarse thread is tapped into a bore of
/// `diameter` mm: from the thread's minor diameter to its tap drill.
fn coarse_thread_of_bore(diameter: f64) -> Option<&'static str> {
    hole_sizes::sizes().iter().find_map(|size| {
        let coarse = thread_table::lookup(ThreadStandard::IsoMetric, &size.size).ok()?;
        let least = coarse.minor - MOUNT_TOLERANCE;
        let most = coarse.major - coarse.pitch + DRILL_SLACK;
        (diameter >= least && diameter <= most).then_some(size.size.as_str())
    })
}

/// The screw size a thread takes: an ISO metric thread's of that size's
/// coarse pitch.
fn screw_of_thread(thread: &ResolvedThread) -> Option<String> {
    if thread.basis != ThreadStandard::IsoMetric || thread.starts > 1 || !thread.right_handed {
        return None;
    }
    hole_sizes::sizes()
        .iter()
        .find(|size| {
            thread_table::lookup(ThreadStandard::IsoMetric, &size.size).is_ok_and(|coarse| {
                (coarse.major - thread.major).abs() < 1e-3
                    && (coarse.pitch - thread.pitch).abs() < 1e-3
            })
        })
        .map(|size| size.size.clone())
}

impl<K: Kernel> Document<K> {
    /// The bodies the occurrence at `path` (from the root) of `component`
    /// shows, each with the definition's body it is or stands for and its
    /// shape; `before` a feature, as they were then.
    pub fn occurrence_bodies(
        &self,
        component: ComponentUid,
        path: &[OccurrenceUid],
        before: Option<FeatureUid>,
    ) -> Vec<(BodyUid, BodyUid, K::Shape)> {
        let replayed;
        let machined = match before.and_then(|f| self.state.position(f)) {
            None => &self.result.machined,
            Some(position) => {
                let mut then = Machined::default();
                for result in self.result.results.iter().take(position) {
                    if let Some(output) = result.output.as_deref() {
                        then.apply(result.uid, &output.machined);
                    }
                }
                replayed = then;
                &replayed
            }
        };
        machined
            .shown(path, self.component_bodies(component))
            .into_iter()
            .filter_map(|body| {
                let shape = match before {
                    Some(f) => self.body_before(f, body),
                    None => self.body_shape(body),
                }?;
                let of = machined.replaced_by(body).unwrap_or(body);
                Some((body, of, shape.clone()))
            })
            .collect()
    }

    /// The flat face `pick` of the occurrence at `path` (from the root) of
    /// `component`, read as it was before the feature `before` (see the
    /// module documentation). Refused in words for anything but a flat face
    /// of a solid body.
    pub fn target_face(
        &self,
        component: ComponentUid,
        path: &[OccurrenceUid],
        pick: &GeomRef,
        before: Option<FeatureUid>,
    ) -> Result<TargetFace<K::Shape>, ModelError> {
        let GeomRef::Face { body, face } = pick else {
            return Err(invalid("a component is mounted on a flat face: click one"));
        };
        let body = self.result.machined.replaced_by(*body).unwrap_or(*body);
        let shown: Vec<(BodyUid, K::Shape)> = self
            .occurrence_bodies(component, path, before)
            .into_iter()
            .filter(|(_, of, _)| *of == body)
            .map(|(shown, _, shape)| (shown, shape))
            .collect();
        if shown.is_empty() {
            return Err(invalid(
                "the face picked is not there any more: click another",
            ));
        }
        let kernel = self.kernel();
        match kernel.body_kind(&shown[0].1) {
            Ok(BodyKind::Mesh) => {
                return Err(invalid(
                    "the body clicked is a mesh: a component is mounted on a flat face of a \
                     solid body",
                ));
            }
            Ok(BodyKind::Sheet) => {
                return Err(invalid(
                    "the body clicked is a surface body: a component is mounted on a flat face \
                     of a solid body",
                ));
            }
            _ => {}
        }
        // The body as a joint resolves it: the definition's when it has the
        // face, else the piece that has it.
        let definition = match before {
            Some(f) => self.body_before(f, body),
            None => self.body_shape(body),
        };
        let has = |shape: &K::Shape| {
            crate::features::renamed::find_face(kernel, shape, face)
                .ok()
                .map(|renamed| renamed.unwrap_or_else(|| face.clone()))
                .filter(|found| kernel.face_geometry(shape, found).is_ok())
        };
        let mut named: Vec<(BodyUid, &K::Shape)> = Vec::new();
        named.extend(definition.map(|shape| (body, shape)));
        named.extend(
            shown
                .iter()
                .filter(|(uid, _)| *uid != body)
                .map(|(uid, shape)| (*uid, shape)),
        );
        let (owner, shape, face) = named
            .iter()
            .find_map(|(uid, shape)| Some((*uid, *shape, has(shape)?)))
            .ok_or_else(|| invalid("the face picked is not there any more: click another"))?;
        let normal = match kernel.face_geometry(shape, &face) {
            Ok(SurfaceGeometry::Plane { normal, .. }) => normal,
            _ => {
                return Err(invalid(
                    "the face clicked is not flat: a component is mounted on a flat face",
                ));
            }
        };
        let plane = kernel
            .face_plane(shape, &face)
            .map_err(|e| invalid(format!("the face clicked cannot be read: {e}")))?;
        let normal = unit(plane.normal)
            .or_else(|| unit(normal))
            .ok_or_else(|| invalid("the face clicked cannot be read"))?;
        let origin = plane.origin;

        // Its boundary, and its edges by name.
        let boundary = face_curves(kernel, shape, &face);
        let mut lines: Vec<(EdgeName, Vec3, Vec3)> = Vec::new();
        let mut circles: Vec<(EdgeName, Vec3, f64)> = Vec::new();
        let add_line = |lines: &mut Vec<(EdgeName, Vec3, Vec3)>, name: EdgeName, a, b| {
            if !lines.iter().any(|(n, _, _)| *n == name) && norm(sub(b, a)) > 1e-6 {
                lines.push((name, a, b));
            }
        };
        for (name, curve) in &boundary {
            let Some(FaceBoundaryRef::Named(name)) = name else {
                continue;
            };
            match curve {
                Curve3::Line { start, end } => add_line(&mut lines, name.clone(), *start, *end),
                Curve3::Conic {
                    center,
                    major,
                    minor,
                    closed: true,
                    ..
                } if (major - minor).abs() < 1e-9 => {
                    circles.push((name.clone(), *center, *major));
                }
                _ => {}
            }
        }
        let on_plane = |p: Vec3| dot(sub(p, origin), normal).abs() <= MOUNT_TOLERANCE;
        for (name, curve) in listed_edges_of(kernel, shape) {
            let Some(name) = name.and_then(|n| n.parse::<EdgeName>().ok()) else {
                continue;
            };
            if !name.faces().iter().any(|f| same_face(f, &face)) {
                continue;
            }
            match curve {
                CurveGeometry::Line { start, end } if on_plane(start) && on_plane(end) => {
                    add_line(&mut lines, name, start, end);
                }
                CurveGeometry::Circle {
                    center,
                    radius,
                    start,
                    end,
                    ..
                } if on_plane(center)
                    && norm(sub(start, end)) <= 1e-6
                    && !circles.iter().any(|(n, _, _)| *n == name) =>
                {
                    circles.push((name, center, radius));
                }
                _ => {}
            }
        }
        let as_edge = |edge: &EdgeName| GeomRef::Edge {
            body: owner,
            edge: edge.clone(),
        };
        // Its longest straight edge: the first of equally long ones, as
        // `face_edge_axis` takes it.
        let mut longest: Option<(f64, usize)> = None;
        for (i, (_, a, b)) in lines.iter().enumerate() {
            let length = norm(sub(*b, *a));
            if longest.is_none_or(|(most, _)| length > most + 1e-9) {
                longest = Some((length, i));
            }
        }
        let align = longest.map(|(_, i)| &lines[i]);
        let along = align
            .and_then(|(_, a, b)| unit(sub(*b, *a)))
            .unwrap_or_else(|| frame_parts(&frame_along(origin, normal))[1]);
        let curves: Vec<Curve3> = boundary.into_iter().map(|(_, c)| c).collect();
        let middle = outline_middle(curves.iter(), origin, normal, along).unwrap_or(origin);
        // A round face: its largest circle, when it is the whole outline.
        let circle = circles
            .iter()
            .filter(|_| lines.is_empty())
            .max_by(|a, b| a.2.total_cmp(&b.2))
            .filter(|(_, centre, radius)| {
                norm(sub(*centre, middle)) <= MOUNT_TOLERANCE
                    && curves
                        .iter()
                        .filter_map(|c| curve_distance(c, *centre))
                        .all(|d| d <= radius + MOUNT_TOLERANCE)
            })
            .map(|(name, centre, radius)| (as_edge(name), *centre, *radius));

        // The holes there are, on the body as it is shown; their rims as a
        // joint names them.
        let mut holes: Vec<FaceHole> = Vec::new();
        let threads = OnceCell::new();
        for (uid, piece) in &shown {
            for hole in self.holes_in_face(piece, Some(&face), (origin, normal), None) {
                if holes
                    .iter()
                    .any(|h| norm(sub(h.centre, hole.centre)) <= MOUNT_TOLERANCE)
                {
                    continue;
                }
                let own = hole
                    .rim
                    .clone()
                    .map(|edge| GeomRef::Edge { body: *uid, edge });
                // The definition's rim there, when it has the hole.
                let rim = circles
                    .iter()
                    .filter(|(_, c, _)| norm(sub(*c, hole.centre)) <= MOUNT_TOLERANCE)
                    .min_by(|a, b| a.2.total_cmp(&b.2))
                    .map(|(name, _, _)| as_edge(name))
                    .or(own);
                holes.push(FaceHole {
                    centre: hole.centre,
                    diameter: hole.diameter,
                    rim,
                    wall: hole.wall,
                    floor: hole.floor,
                    thread: self.thread_of_hole(component, body, &threads, &hole, normal),
                });
            }
        }
        holes.sort_by(|a, b| {
            a.centre
                .iter()
                .zip(&b.centre)
                .map(|(x, y)| x.total_cmp(y))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        let align = align.map(|(name, _, _)| as_edge(name));
        let edges = lines
            .iter()
            .map(|(name, start, end)| FaceEdge {
                geometry: as_edge(name),
                start: *start,
                end: *end,
            })
            .collect();
        Ok(TargetFace {
            body,
            geometry: GeomRef::Face { body: owner, face },
            shapes: shown.into_iter().map(|(_, shape)| shape).collect(),
            normal,
            middle,
            along,
            align,
            edges,
            circle,
            curves,
            holes,
        })
    }

    /// The round holes with their axes at the points `spots` that open on the
    /// plane through `origin` with the outward `normal` of the occurrence at
    /// `path` (from the root) of `component`, as they were before the feature
    /// `before`: a profile's side, whose face is not named. The other holes
    /// there are not read: a long profile can have very many, and every copy
    /// of a mount asks again (mitcad#7757).
    pub fn holes_on_plane(
        &self,
        component: ComponentUid,
        path: &[OccurrenceUid],
        (origin, normal): (Vec3, Vec3),
        spots: &[Vec3],
        before: Option<FeatureUid>,
    ) -> Vec<FaceHole> {
        let mut holes: Vec<FaceHole> = Vec::new();
        for (uid, of, shape) in self.occurrence_bodies(component, path, before) {
            let threads = OnceCell::new();
            for hole in self.holes_in_face(&shape, None, (origin, normal), Some(spots)) {
                if holes
                    .iter()
                    .any(|h| norm(sub(h.centre, hole.centre)) <= MOUNT_TOLERANCE)
                {
                    continue;
                }
                holes.push(FaceHole {
                    centre: hole.centre,
                    diameter: hole.diameter,
                    rim: hole
                        .rim
                        .clone()
                        .map(|edge| GeomRef::Edge { body: uid, edge }),
                    wall: hole.wall,
                    floor: hole.floor,
                    thread: self.thread_of_hole(component, of, &threads, &hole, normal),
                });
            }
        }
        holes
    }

    /// The round holes that open on a face of `shape` (`origin` and
    /// `normal` its plane; without `face` on any face in it): each once, a
    /// counterbore or a countersink and the bore below it one hole. Slots
    /// are none. With `spots` only those with their axes there.
    fn holes_in_face(
        &self,
        shape: &K::Shape,
        face: Option<&FaceName>,
        (origin, normal): (Vec3, Vec3),
        spots: Option<&[Vec3]>,
    ) -> Vec<ReadHole> {
        let kernel = self.kernel();
        let listed = listed_edges_of(kernel, shape);
        let flat = |p: Vec3| add_scaled(p, normal, dot(sub(origin, p), normal));
        // The circles on the face.
        let mut rims: Vec<Rim> = Vec::new();
        for (name, curve) in &listed {
            let CurveGeometry::Circle {
                center,
                radius,
                start,
                end,
                normal: axis,
            } = curve
            else {
                continue;
            };
            let edge = name.as_ref().and_then(|n| n.parse::<EdgeName>().ok());
            let square = unit(*axis).is_some_and(|a| norm(cross(a, normal)) <= SQUARE);
            if square
                && norm(sub(*start, *end)) <= 1e-6
                && norm(sub(flat(*center), *center)) <= MOUNT_TOLERANCE
                && match (&edge, face) {
                    (Some(e), Some(face)) => e.faces().iter().any(|f| same_face(f, face)),
                    _ => true,
                }
            {
                rims.push((flat(*center), *radius, edge));
            }
        }
        let asked = |centre: &Vec3| {
            spots.is_none_or(|spots| {
                spots
                    .iter()
                    .any(|s| norm(sub(*s, *centre)) <= MOUNT_TOLERANCE)
            })
        };
        let mut centres: Vec<Vec3> = rims.iter().map(|(c, _, _)| *c).filter(asked).collect();
        // No circle there: no walls to read either.
        if centres.is_empty() && !listed.is_empty() {
            return Vec::new();
        }
        let walls = hole_walls(kernel, shape, origin, normal);
        // Where the kernel lists no circles, the walls that end on the
        // face; a slot's half round wall is no hole.
        if listed.is_empty() {
            centres.extend(
                walls
                    .iter()
                    .filter(|w| w.from.abs() <= MOUNT_TOLERANCE)
                    .map(|w| w.centre)
                    .filter(asked),
            );
        }
        let curves: Vec<CurveGeometry> = listed.into_iter().map(|(_, c)| c).collect();
        let mut holes: Vec<ReadHole> = Vec::new();
        for centre in centres {
            if holes
                .iter()
                .any(|h| norm(sub(h.centre, centre)) <= MOUNT_TOLERANCE)
            {
                continue;
            }
            // Its walls, one after the other from the face down.
            let mut chain = walls.iter().filter(|w| {
                norm(sub(w.centre, centre)) <= MOUNT_TOLERANCE && w.to > MOUNT_TOLERANCE
            });
            let Some(first) = chain.next() else {
                continue;
            };
            let depths = depths_at(kernel, shape, centre, normal);
            // Material at its middle: a round boss' edge over a hole from
            // the other side.
            let floor = depths.as_ref().and_then(|d| d.first().copied());
            if floor.is_some_and(|f| f <= first.from + 1e-6) {
                continue;
            }
            let (mut radius, mut to) = (first.radius, first.to);
            let mut faces = vec![first.face.clone()];
            for wall in chain {
                let below = floor.is_some_and(|f| wall.from >= f);
                if below || wall.from > to + first.radius {
                    break;
                }
                radius = radius.min(wall.radius);
                to = to.max(wall.to);
                faces.push(wall.face.clone());
            }
            let seed = curves.iter().find(|c| {
                matches!(c, CurveGeometry::Circle { center, start, end, .. }
                    if norm(sub(*center, centre)) <= MOUNT_TOLERANCE
                        && norm(sub(*start, *end)) > MOUNT_TOLERANCE)
            });
            if seed.is_some_and(|s| slot_centre(&curves, normal, s).is_some()) {
                continue;
            }
            let rim = rims
                .iter()
                .filter(|(c, _, _)| norm(sub(*c, centre)) <= MOUNT_TOLERANCE)
                .min_by(|a, b| a.1.total_cmp(&b.1))
                .and_then(|(_, _, edge)| edge.clone());
            holes.push(ReadHole {
                centre,
                diameter: 2.0 * radius,
                rim,
                wall: to,
                floor,
                faces,
            });
        }
        holes
    }

    /// The thread of a hole of the definition's body `body`: the one a
    /// feature made there, else on a body that was imported the coarse ISO
    /// thread whose bore the hole is. `threads` keeps the body's for its
    /// other holes: finding them reads every thread of the design.
    fn thread_of_hole(
        &self,
        component: ComponentUid,
        body: BodyUid,
        threads: &OnceCell<BodyThreads>,
        hole: &ReadHole,
        normal: Vec3,
    ) -> Option<FaceHoleThread> {
        let threads = threads.get_or_init(|| self.mating_threads_on(&BTreeSet::from([body])));
        let made = threads.of(body).find(|t| {
            let Some(axis) = unit(sub(t.end, t.start)) else {
                return false;
            };
            let off = sub(t.start, hole.centre);
            t.internal
                && !t.tapers
                && norm(cross(axis, normal)) <= SQUARE
                && norm(sub(off, scale(normal, dot(off, normal)))) <= MOUNT_TOLERANCE
        });
        if let Some(thread) = made {
            let depth = |p: Vec3| dot(sub(hole.centre, p), normal);
            // A coarse thread is named by its size alone, as an imported
            // hole's is: `M5`, not `M5x0.8`.
            let size = screw_of_thread(thread);
            return Some(FaceHoleThread {
                designation: size.clone().unwrap_or_else(|| thread.designation.clone()),
                size,
                reach: Some(depth(thread.start).max(depth(thread.end))),
                imported: false,
            });
        }
        let imported = hole.faces.iter().any(|f| {
            self.state
                .entry(f.feature)
                .is_some_and(|e| matches!(e.def, FeatureDef::Base(_)))
        }) && !self.links_a_design(component);
        let size = imported
            .then(|| coarse_thread_of_bore(hole.diameter))
            .flatten()?;
        Some(FaceHoleThread {
            designation: size.to_owned(),
            size: Some(size.to_owned()),
            reach: None,
            imported: true,
        })
    }

    /// Whether a component's bodies come from a linked MitCad design, whose
    /// threads are known: a hole without one there has none.
    fn links_a_design(&self, component: ComponentUid) -> bool {
        self.state
            .assembly
            .component(component)
            .and_then(|c| c.link.as_ref())
            .is_some_and(|l| {
                std::path::Path::new(&l.path)
                    .extension()
                    .is_some_and(|e| e.eq_ignore_ascii_case("mitcad"))
            })
    }

    /// How a hole with its axis at `point` (on the face, in its component's
    /// coordinates) fits the face: `diameter` the hole that would be cut,
    /// None for none. `Fits` where the kernel cannot tell.
    pub fn face_fit(
        &self,
        face: &TargetFace<K::Shape>,
        point: Vec3,
        diameter: Option<f64>,
    ) -> FaceFit {
        let kernel = self.kernel();
        let mut told = false;
        let meets = face.shapes.iter().any(|shape| {
            let Some(depths) = depths_at(kernel, shape, point, face.normal) else {
                return false;
            };
            told = true;
            depths.iter().any(|d| d.abs() <= MOUNT_TOLERANCE)
        });
        if told && !meets {
            return FaceFit::NoMaterial;
        }
        let breaks = diameter.is_some_and(|d| {
            face.curves
                .iter()
                .filter_map(|c| curve_distance(c, point))
                .any(|gap| gap < d / 2.0 - 1e-6)
        });
        if breaks {
            FaceFit::BreaksEdge
        } else {
            FaceFit::Fits
        }
    }
}

/// A hole as the body has it, before its rim is named for a joint and its
/// thread looked up.
struct ReadHole {
    centre: Vec3,
    diameter: f64,
    rim: Option<EdgeName>,
    wall: f64,
    floor: Option<f64>,
    faces: Vec<FaceName>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bore_is_a_coarse_threads_from_its_minor_diameter_to_its_tap_drill() {
        assert_eq!(coarse_thread_of_bore(4.134), Some("M5"));
        assert_eq!(coarse_thread_of_bore(4.2), Some("M5"));
        assert_eq!(coarse_thread_of_bore(5.0), Some("M6"));
        assert_eq!(coarse_thread_of_bore(6.8), Some("M8"));
        assert_eq!(coarse_thread_of_bore(5.5), None);
        assert_eq!(coarse_thread_of_bore(4.0), None);
    }
}
