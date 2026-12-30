// SPDX-License-Identifier: MIT
//! Mount setup of any component (mitcad#4345; `reference/linked-designs.md`, "Mount
//! Component"): the flat face a component lies on and its mount holes,
//! picked once and kept as its mount frames in the existing format, a
//! `face` frame and `hole` frames with their diameters (`mount:<name>`
//! joint origins, `docs/libraries.md`, *Mount frames*). Build's Mount
//! Component puts the component on a profile by them and cuts the holes
//! into the profile; Place Component and Joint find them as any part's.
//!
//! The frames are made on the picked geometry, so that they follow an own
//! design's edits: the face frame on the face, each hole frame on the
//! hole's rim on that face (else on a fixed frame where the hole's axis
//! meets the face). Both have their z out of the component through the
//! face, as the mount frames' rules say: a frame whose geometry gives the
//! other way is turned over (its `flip`).
//!
//! A component without a solid (a mesh from STL, OBJ, glTF or 3MF) has no
//! faces to mount by and is refused in words. A STEP assembly is set up as
//! one component: its face and holes may be on any of its bodies; each
//! frame goes into the component whose body it is on.
//!
//! A slot (an oblong hole: two half circles joined by two straight edges,
//! mitcad#4533) is one mount hole: any of its edges or walls picks it, its
//! position is the slot's centre (halfway between its arcs' centres) and its
//! diameter the slot's width; its frame is a fixed frame there. The frames
//! are hidden as they are made (the light bulb off): they are what the mount
//! reads, not geometry to look at.

use std::collections::BTreeSet;

use super::mounts::path_down;
use super::{Document, FrameAt, ModelError, MountFrame, invalid};
use crate::datum::{CurveGeometry, SurfaceGeometry, Vec3};
use crate::exchange::BodyKind;
use crate::features::geom_ref::Resolver;
use crate::features::joint::{
    JointOriginDef, MOUNT_PREFIX, MountKind, MountSpec, MountValue, valid_mount_name,
};
use crate::features::{FeatureDef, GeomRef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::joints::{alignment, frame_parts, origin_frame};
use crate::kernel::Kernel;
use crate::topo::{EdgeName, FaceName};
use mitcad_model_base::internal::datum::canonical_axis;
use mitcad_vec3::{add, cross, dot, norm, scale, sub, unit};

/// How far a hole's rim may lie off the mount face and still be on it,
/// and how far two diameters may differ and still be the same (mm): the
/// design's geometric tolerance (mitcad#224).
pub const MOUNT_TOLERANCE: f64 = 0.01;

/// How far from parallel a hole's axis may be to the face's normal (the
/// sine of the angle).
const SQUARE: f64 = 1e-6;

/// The refusal of a component without a solid (mitcad#4345, K4).
pub const NEEDS_SOLID: &str = "the component needs a model with a solid to be mounted: a STEP, \
                               IGES or BRep file or a MitCad design; a mesh (STL, OBJ, glTF, \
                               3MF) has no faces and holes to mount by";

/// The refusal of a round mount face in the setup (mitcad#4605): a round
/// face makes a shaft mount, which needs no setup.
pub const SHAFT_FACE: &str = "the face picked is round: a component picked by a round face is \
                              mounted as a shaft into a hole, without a mount setup; click the \
                              hole to put it in";

/// The face frame's name when the setup gives none.
pub const MOUNT_FACE: &str = "base";

/// The prefix of the hole frames' names (`hole_1`, `hole_2`, ...).
pub const MOUNT_HOLE: &str = "hole_";

/// What `mount_setup` makes: the component's flat face and its holes.
#[derive(Debug, Clone, PartialEq)]
pub struct MountSetupInput {
    pub component: ComponentUid,
    /// A flat face of one of the component's bodies.
    pub face: GeomRef,
    /// The holes: each a round edge (a rim) or a hole's round face, square
    /// to the face; at least one.
    pub holes: Vec<GeomRef>,
    /// The face frame's name; [`MOUNT_FACE`] when left out.
    pub name: Option<String>,
}

/// A hole of a mount face: where its axis meets the face (in its body's
/// component's coordinates), its diameter, its rim when one lies on the
/// face, and the round face it was found by. A slot (mitcad#4533): its
/// centre, its width as the diameter, no rim.
#[derive(Debug, Clone, PartialEq)]
pub struct MountHole {
    pub body: BodyUid,
    pub centre: Vec3,
    pub diameter: f64,
    pub rim: Option<EdgeName>,
    pub face: Option<FaceName>,
    pub slot: bool,
}

/// A frame of a mount setup as it would be made: the component it goes
/// into, its joint origin, its name and the hole's diameter (0 for the
/// face).
type PlannedFrame = (ComponentUid, JointOriginDef<ValueInput>, String, f64);

/// The flat face a component lies on: its body, a point on it and its
/// normal out of the material.
#[derive(Debug, Clone, PartialEq)]
pub struct MountFace {
    pub body: BodyUid,
    pub face: FaceName,
    pub origin: Vec3,
    pub normal: Vec3,
}

/// What `mount_setup` made: the face frame and the hole frames, with their
/// names (without the `mount:` prefix) and the holes' diameters.
#[derive(Debug, Clone, PartialEq)]
pub struct MountSetupDone {
    pub face: (FeatureUid, String),
    pub holes: Vec<(FeatureUid, String, f64)>,
}

/// Whether two diameters are the same within [`MOUNT_TOLERANCE`].
pub fn same_hole_diameter(a: f64, b: f64) -> bool {
    (a - b).abs() <= MOUNT_TOLERANCE
}

/// Whether a hole's mount frame belongs to a face's (mitcad#6095): it lies in
/// the face's plane, its z along the face's (either way).
fn on_mount_face(face: &FrameAt, hole: &FrameAt) -> bool {
    let [origin, _, _, normal] = frame_parts(&face.at);
    let [centre, _, _, axis] = frame_parts(&hole.at);
    dot(sub(centre, origin), normal).abs() <= MOUNT_TOLERANCE
        && norm(cross(axis, normal)) <= SQUARE.sqrt()
}

/// [`Document::mount_frames_used`] among `frames`; `belongs` tells whether a
/// hole's frame is one of a face's.
fn face_and_holes<'a>(
    frames: &'a [FrameAt],
    face: Option<&str>,
    holes: Option<&[String]>,
    belongs: impl Fn(&FrameAt, &FrameAt) -> bool,
) -> (Option<&'a FrameAt>, Vec<&'a FrameAt>) {
    let faces: Vec<&FrameAt> = frames
        .iter()
        .filter(|f| f.frame.spec.kind == MountKind::Face)
        .collect();
    let mut found: Vec<&FrameAt> = frames
        .iter()
        .filter(|f| f.frame.spec.kind == MountKind::Hole && f.frame.spec.diameter_mm().is_some())
        .filter(|f| holes.is_none_or(|names| names.contains(&f.frame.spec.name)))
        .collect();
    let with_holes = faces
        .iter()
        .copied()
        .find(|f| found.iter().any(|h| belongs(f, h)));
    let used = match face {
        Some(wanted) => faces.iter().copied().find(|f| f.frame.spec.name == wanted),
        None => with_holes.or_else(|| faces.first().copied()),
    };
    if let Some(used) = used
        && holes.is_none()
        && with_holes.is_some()
    {
        found.retain(|h| belongs(used, h));
    }
    (used, found)
}

/// A slot (an oblong hole, mitcad#4533) among a body's edge `curves`: the
/// loop of two arcs square to `normal`, of one radius, joined end to end by
/// two straight edges, that `seed` (one of its arcs or straight edges)
/// belongs to. Its centre, halfway between the arcs' centres, and its
/// width (the arcs' diameter); None when `seed` is in no such loop (a round
/// hole's full circle is none).
pub fn slot_centre(
    curves: &[CurveGeometry],
    normal: Vec3,
    seed: &CurveGeometry,
) -> Option<(Vec3, f64)> {
    let normal = unit(normal)?;
    let near = |a: Vec3, b: Vec3| norm(sub(a, b)) <= MOUNT_TOLERANCE;
    // An arc (not a full circle) square to the face: centre, radius, ends.
    let arc = |curve: &CurveGeometry| match curve {
        CurveGeometry::Circle {
            center,
            normal: axis,
            radius,
            start,
            end,
        } if !near(*start, *end)
            && unit(*axis).is_some_and(|a| norm(cross(a, normal)) <= SQUARE.sqrt()) =>
        {
            Some((*center, *radius, *start, *end))
        }
        _ => None,
    };
    let arcs: Vec<(Vec3, f64, Vec3, Vec3)> = curves.iter().filter_map(arc).collect();
    let lines: Vec<(Vec3, Vec3)> = curves
        .iter()
        .filter_map(|c| match c {
            CurveGeometry::Line { start, end } => Some((*start, *end)),
            _ => None,
        })
        .collect();
    let first = match seed {
        CurveGeometry::Line { start, end } => *arcs.iter().find(|a| {
            [a.2, a.3]
                .iter()
                .any(|p| near(*p, *start) || near(*p, *end))
        })?,
        other => arc(other)?,
    };
    let joins = |p: Vec3, q: Vec3| {
        lines
            .iter()
            .any(|(s, e)| (near(*s, p) && near(*e, q)) || (near(*s, q) && near(*e, p)))
    };
    arcs.iter().find_map(|&(centre, radius, start, end)| {
        let same_plane = dot(sub(centre, first.0), normal).abs() <= MOUNT_TOLERANCE;
        if near(centre, first.0) || (radius - first.1).abs() > MOUNT_TOLERANCE || !same_plane {
            return None;
        }
        let joined = (joins(first.2, start) && joins(first.3, end))
            || (joins(first.2, end) && joins(first.3, start));
        joined.then(|| (scale(add(first.0, centre), 0.5), 2.0 * first.1))
    })
}

/// The slot on the mount face `on` whose rim arc is centred at `centre`
/// (on the face) with the diameter `diameter`, among a body's edge
/// `curves`: its centre on the face and its width.
fn slot_at(
    curves: &[CurveGeometry],
    on: &MountFace,
    centre: Vec3,
    diameter: f64,
) -> Option<(Vec3, f64)> {
    let seed = curves.iter().find(|c| {
        matches!(c, CurveGeometry::Circle { center, radius, start, end, .. }
            if norm(sub(*center, centre)) <= MOUNT_TOLERANCE
                && same_hole_diameter(2.0 * radius, diameter)
                && norm(sub(*start, *end)) > MOUNT_TOLERANCE)
    })?;
    slot_on(curves, on, seed)
}

/// The slot `seed` is an edge of, its centre moved onto the mount face's
/// plane, and its width.
fn slot_on(curves: &[CurveGeometry], on: &MountFace, seed: &CurveGeometry) -> Option<(Vec3, f64)> {
    let (centre, width) = slot_centre(curves, on.normal, seed)?;
    let along = dot(sub(on.origin, centre), on.normal);
    Some((add(centre, scale(on.normal, along)), width))
}

/// A shape's edges with their curves, named where the kernel names them.
pub(super) fn listed_edges_of<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
) -> Vec<(Option<String>, CurveGeometry)> {
    match kernel.edge_geometries(shape) {
        Ok(listed) => listed,
        Err(_) => kernel
            .edges(shape)
            .map(|edges| {
                edges
                    .into_iter()
                    .filter_map(|info| {
                        let name = info.name?;
                        let edge = name.parse::<EdgeName>().ok()?;
                        let curve = kernel.edge_geometry(shape, &edge).ok()?;
                        Some((Some(name), curve))
                    })
                    .collect()
            })
            .unwrap_or_default(),
    }
}

impl<K: Kernel> Document<K> {
    /// The components a component holds, it first, down through its
    /// occurrences.
    pub fn components_below(&self, component: ComponentUid) -> Vec<ComponentUid> {
        let a = &self.state.assembly;
        let mut out = vec![component];
        let mut i = 0;
        while i < out.len() {
            let parent = out[i];
            for o in a.children(parent) {
                if !out.contains(&o.component) {
                    out.push(o.component);
                }
            }
            i += 1;
        }
        out
    }

    /// Why a component cannot be mounted by its faces (mitcad#4345, K4):
    /// it has no bodies, or only meshes. Ok for a component with a solid
    /// or a surface body; a kernel that cannot tell a body's kind counts
    /// it as a solid.
    pub fn mount_solid_check(&self, component: ComponentUid) -> Result<(), ModelError> {
        if !self.state.assembly.exists(component) {
            return Err(invalid(format!("component {component} does not exist")));
        }
        let name = self.state.assembly.name(component);
        let bodies: Vec<BodyUid> = self
            .components_below(component)
            .into_iter()
            .flat_map(|c| self.component_bodies(c))
            .collect();
        if bodies.is_empty() {
            return Err(invalid(format!(
                "{name} has no bodies: {}",
                NEEDS_SOLID.trim_start_matches("the component ")
            )));
        }
        let meshes = bodies
            .iter()
            .filter(|b| {
                self.body_shape(**b)
                    .and_then(|s| self.kernel().body_kind(s).ok())
                    == Some(BodyKind::Mesh)
            })
            .count();
        if meshes == bodies.len() {
            return Err(invalid(format!(
                "{name} is a mesh: {}",
                NEEDS_SOLID.trim_start_matches("the component ")
            )));
        }
        Ok(())
    }

    /// The flat face a pick names: its body, its middle and its normal out
    /// of the material; refused in words for anything but a flat face of a
    /// body of `component` (or of a component it holds).
    pub fn mount_face(
        &self,
        component: ComponentUid,
        face: &GeomRef,
    ) -> Result<MountFace, ModelError> {
        let GeomRef::Face { body, face } = face else {
            return Err(invalid(
                "the mount face is a flat face of the component: pick the face it lies on",
            ));
        };
        self.check_mount_body(component, *body)?;
        let mut r = self.resolver();
        let shape = r.shape(*body).map_err(invalid)?;
        let found =
            crate::features::renamed::face_for(&mut r, (*body, &shape), face).map_err(invalid)?;
        let kernel = self.kernel();
        match kernel.face_geometry(&shape, &found) {
            Ok(SurfaceGeometry::Plane { .. }) => {}
            // A round face mounts the component as a shaft into a hole
            // (mitcad#4605): no face frame and no mount holes.
            Ok(SurfaceGeometry::Cylinder { .. }) => {
                return Err(invalid(SHAFT_FACE));
            }
            Ok(other) => {
                return Err(invalid(format!(
                    "the mount face is flat; the face picked is a {} face",
                    other.kind()
                )));
            }
            Err(e) => return Err(invalid(format!("the mount face cannot be read: {e}"))),
        }
        let plane = kernel
            .face_plane(&shape, &found)
            .map_err(|e| invalid(format!("the mount face cannot be read: {e}")))?;
        let normal = unit(plane.normal).ok_or_else(|| invalid("the mount face has no normal"))?;
        Ok(MountFace {
            body: *body,
            face: found,
            origin: plane.origin,
            normal,
        })
    }

    /// Refused unless `body` is a body of `component` or of a component it
    /// holds.
    fn check_mount_body(&self, component: ComponentUid, body: BodyUid) -> Result<(), ModelError> {
        let owner = self
            .body_component(body)
            .ok_or_else(|| invalid("the pick is on no body of the design"))?;
        if !self.components_below(component).contains(&owner) {
            return Err(invalid(format!(
                "the pick is not on {}: pick its own faces and holes",
                self.state.assembly.name(component)
            )));
        }
        Ok(())
    }

    /// A hole a pick names on the mount face `on`: a round edge (a rim) or
    /// a hole's round face, its axis square to the face; where its axis
    /// meets the face and its diameter. A slot's arc, straight edge or wall
    /// (mitcad#4533) names the slot: its centre and width. Refused in words
    /// otherwise.
    pub fn mount_hole(
        &self,
        component: ComponentUid,
        on: &MountFace,
        pick: &GeomRef,
    ) -> Result<MountHole, ModelError> {
        let not_round = || {
            invalid(
                "a mount hole is a round edge or a hole's round face; the edge picked is not \
                 round",
            )
        };
        let (body, point, axis, diameter, face, seed) = match pick {
            GeomRef::Edge { body, edge } => {
                self.check_mount_body(component, *body)?;
                let mut r = self.resolver();
                let shape = r.shape(*body).map_err(invalid)?;
                let found = crate::features::renamed::edge_for(&mut r, (*body, &shape), edge)
                    .map_err(invalid)?;
                let curve = self
                    .kernel()
                    .edge_geometry(&shape, &found)
                    .map_err(|e| invalid(format!("the hole cannot be read: {e}")))?;
                match &curve {
                    CurveGeometry::Circle {
                        center,
                        normal,
                        radius,
                        ..
                    } => (
                        *body,
                        *center,
                        unit(*normal).ok_or_else(|| invalid("the hole's edge has no axis"))?,
                        2.0 * radius,
                        None,
                        Some(curve.clone()),
                    ),
                    // A slot's straight edge: the slot it bounds.
                    CurveGeometry::Line { .. } => {
                        let curves = self.edge_curves(*body);
                        let (centre, width) = slot_on(&curves, on, &curve).ok_or_else(not_round)?;
                        return Ok(MountHole {
                            body: *body,
                            centre,
                            diameter: width,
                            rim: None,
                            face: None,
                            slot: true,
                        });
                    }
                    _ => return Err(not_round()),
                }
            }
            GeomRef::Face { body, face } => {
                self.check_mount_body(component, *body)?;
                let mut r = self.resolver();
                let shape = r.shape(*body).map_err(invalid)?;
                let found = crate::features::renamed::face_for(&mut r, (*body, &shape), face)
                    .map_err(invalid)?;
                let cylinder = self.kernel().face_cylinder(&shape, &found).map_err(|_| {
                    invalid(
                        "a mount hole is a round edge or a hole's round face; the face picked \
                         is not round",
                    )
                })?;
                (
                    *body,
                    cylinder.axis.origin,
                    unit(cylinder.axis.direction)
                        .ok_or_else(|| invalid("the hole's face has no axis"))?,
                    2.0 * cylinder.radius,
                    Some(found),
                    None,
                )
            }
            _ => {
                return Err(invalid(
                    "a mount hole is a round edge or a hole's round face of the component",
                ));
            }
        };
        if norm(cross(axis, on.normal)) > SQUARE.sqrt() {
            return Err(invalid(
                "the hole is not square to the mount face: its axis must cross the face at a \
                 right angle",
            ));
        }
        // Where the axis meets the face's plane, in the face body's
        // component; the hole's body may be another of the component's
        // (a STEP assembly), seen through the same component when both are
        // in it.
        let along = dot(sub(on.origin, point), on.normal) / dot(axis, on.normal);
        let centre = add(point, scale(axis, along));
        // A slot's arc or wall (mitcad#4533): the whole slot.
        let curves = self.edge_curves(body);
        let slot = match &seed {
            Some(curve) => slot_on(&curves, on, curve),
            None => slot_at(&curves, on, centre, diameter),
        };
        if let Some((centre, width)) = slot {
            return Ok(MountHole {
                body,
                centre,
                diameter: width,
                rim: None,
                face,
                slot: true,
            });
        }
        let rim = self.rim_on_face(body, on, centre, diameter);
        Ok(MountHole {
            body,
            centre,
            diameter,
            rim,
            face,
            slot: false,
        })
    }

    /// A body's edges with their curves, named where the kernel names them.
    pub(super) fn listed_edges(&self, body: BodyUid) -> Vec<(Option<String>, CurveGeometry)> {
        self.body_shape(body)
            .map(|shape| listed_edges_of(self.kernel(), shape))
            .unwrap_or_default()
    }

    /// A body's edge curves (for its slots).
    fn edge_curves(&self, body: BodyUid) -> Vec<CurveGeometry> {
        self.listed_edges(body)
            .into_iter()
            .map(|(_, curve)| curve)
            .collect()
    }

    /// A round edge of `body` on the mount face's plane with its centre at
    /// `centre` and its diameter `diameter` (within [`MOUNT_TOLERANCE`]).
    fn rim_on_face(
        &self,
        body: BodyUid,
        on: &MountFace,
        centre: Vec3,
        diameter: f64,
    ) -> Option<EdgeName> {
        let listed = self.listed_edges(body);
        listed.into_iter().find_map(|(name, curve)| {
            let CurveGeometry::Circle {
                center,
                normal,
                radius,
                ..
            } = curve
            else {
                return None;
            };
            let n = unit(normal)?;
            let square = norm(cross(n, on.normal)) <= SQUARE.sqrt();
            let on_centre = norm(sub(center, centre)) <= MOUNT_TOLERANCE;
            let size = same_hole_diameter(2.0 * radius, diameter);
            if !(square && on_centre && size) {
                return None;
            }
            name?.parse::<EdgeName>().ok()
        })
    }

    /// The holes of a component's mount face (mitcad#4345): the round
    /// hole faces of the face's body whose axes cross the face square to it
    /// and that open on it, each once (a face split in halves counts once),
    /// in the order of their centres along the face. With `like` (a hole
    /// picked), those of its diameter only: picking one offers all holes of
    /// that size on the face. A slot (mitcad#4533) is one hole at its
    /// centre, its width as its diameter, found by either of its walls.
    pub fn mount_holes_on(
        &self,
        component: ComponentUid,
        face: &GeomRef,
        like: Option<&GeomRef>,
    ) -> Result<Vec<MountHole>, ModelError> {
        let on = self.mount_face(component, face)?;
        let wanted = match like {
            Some(pick) => Some(self.mount_hole(component, &on, pick)?.diameter),
            None => None,
        };
        let shape = self
            .body_shape(on.body)
            .ok_or_else(|| invalid("the mount face's body has no result"))?;
        let kernel = self.kernel();
        let faces = kernel
            .faces(shape)
            .map_err(|e| invalid(format!("the holes cannot be listed: {e}")))?;
        let curves = self.edge_curves(on.body);
        let mut out: Vec<MountHole> = Vec::new();
        for info in faces {
            let Some(name) = info.names.first() else {
                continue;
            };
            let Ok(face_name) = name.parse::<FaceName>() else {
                continue;
            };
            let Ok(cylinder) = kernel.face_cylinder(shape, &face_name) else {
                continue;
            };
            if !cylinder.internal {
                continue;
            }
            let Some(axis) = unit(cylinder.axis.direction) else {
                continue;
            };
            if norm(cross(axis, on.normal)) > SQUARE.sqrt() {
                continue;
            }
            // It opens on the face: one of its ends lies in the face's
            // plane.
            let low = cylinder.axis.origin;
            let high = add(low, scale(axis, cylinder.length));
            let off = |p: Vec3| dot(sub(p, on.origin), on.normal).abs();
            let centre = if off(low) <= MOUNT_TOLERANCE {
                low
            } else if off(high) <= MOUNT_TOLERANCE {
                high
            } else {
                continue;
            };
            let diameter = 2.0 * cylinder.radius;
            // A slot's half round wall: the slot, once for both walls.
            let (centre, diameter, slot) = match slot_at(&curves, &on, centre, diameter) {
                Some((middle, width)) => (middle, width, true),
                None => (centre, diameter, false),
            };
            if wanted.is_some_and(|d| !same_hole_diameter(d, diameter)) {
                continue;
            }
            if out
                .iter()
                .any(|h| norm(sub(h.centre, centre)) <= MOUNT_TOLERANCE)
            {
                continue;
            }
            let rim = if slot {
                None
            } else {
                self.rim_on_face(on.body, &on, centre, diameter)
            };
            out.push(MountHole {
                body: on.body,
                centre,
                diameter,
                rim,
                face: Some(face_name),
                slot,
            });
        }
        out.sort_by(|a, b| {
            a.centre
                .iter()
                .zip(&b.centre)
                .map(|(x, y)| x.total_cmp(y))
                .find(|o| o.is_ne())
                .unwrap_or(std::cmp::Ordering::Equal)
        });
        Ok(out)
    }

    /// The names of the mount frames at the marker in `component` and the
    /// components it holds (without the `mount:` prefix).
    pub fn mount_frame_names(&self, component: ComponentUid) -> BTreeSet<String> {
        self.frames_under(component)
            .into_iter()
            .map(|f| f.frame.spec.name)
            .collect()
    }

    /// Whether a component has its mount setup: a face frame and at least
    /// one hole frame with a diameter to mount it by
    /// ([`Document::mount_frames_used`]).
    pub fn has_mount_setup(&self, component: ComponentUid) -> bool {
        let frames = self.frames_under(component);
        let (face, holes) = self.mount_frames_used(component, &frames, None, None);
        face.is_some() && !holes.is_empty()
    }

    /// The mount frames a component is mounted by (mitcad#6095): its face
    /// frame and its hole frames with a diameter, among its `frames`. `face`
    /// and `holes` name the ones wanted. Without `face` it is the first face
    /// frame that has mount holes, and without `holes` they are those of the
    /// face used, so that a pin's or a bore's frame is no screw hole and a
    /// component with two mount faces lies on the one with the holes. A
    /// face's holes are those in its plane ([`on_mount_face`]) on parts that
    /// no joint moves against the face's (mitcad#7928): of a hinge lying
    /// flat, the holes of one leaf. When no face frame has a hole: the first
    /// face frame and every hole. The face is None when there is none (of
    /// the name wanted).
    pub fn mount_frames_used<'a>(
        &self,
        component: ComponentUid,
        frames: &'a [FrameAt],
        face: Option<&str>,
        holes: Option<&[String]>,
    ) -> (Option<&'a FrameAt>, Vec<&'a FrameAt>) {
        face_and_holes(frames, face, holes, |f, h| {
            on_mount_face(f, h) && !self.frames_move_apart(component, &f.frame, &h.frame)
        })
    }

    /// Whether the joints in `component`, or in a part of it that holds
    /// both, let the parts two of its mount frames are on move against each
    /// other ([`DocState::parts_move_apart`]).
    fn frames_move_apart(&self, component: ComponentUid, a: &MountFrame, b: &MountFrame) -> bool {
        let shared = a.path.iter().zip(&b.path).take_while(|(a, b)| a == b);
        let level = shared.count();
        let parent = match level.checked_sub(1).map(|last| a.path[last]) {
            None => component,
            Some(holder) => match self.state.assembly.occurrence(holder) {
                Some(o) => o.component,
                None => return false,
            },
        };
        self.state.parts_move_apart(
            parent,
            a.path.get(level).copied(),
            b.path.get(level).copied(),
        )
    }

    /// Sets a component up for Mount Component (mitcad#4345, see the
    /// module documentation): its face frame on the face picked and a hole
    /// frame with its diameter on each hole, as one undo step
    /// `Mount Setup of <name>`. Refused, with nothing changed, for a
    /// component without a solid, a face that is not flat, a hole not
    /// square to the face or not on the component, no holes, a hole
    /// picked twice, or a name taken by another of its mount frames. A
    /// slot's edges picked together (its whole loop, mitcad#4533) are one
    /// hole. The frames are hidden (their light bulbs off).
    pub fn mount_setup(&mut self, input: &MountSetupInput) -> Result<MountSetupDone, ModelError> {
        let component = input.component;
        self.state.editable(component)?;
        let planned = self.planned_setup(input)?;
        let label = format!("Mount Setup of {}", self.state.assembly.name(component));
        self.apply(|state| {
            let mut made: Vec<(FeatureUid, String, f64)> = Vec::new();
            for (owner, def, frame, diameter) in planned {
                // Named as Build's parts name their frames (features may
                // share a name).
                let feature_name = format!("{MOUNT_PREFIX}{frame}");
                let uid = state
                    .add_feature_in(&FeatureDef::JointOrigin(def), Some(&feature_name), owner)?
                    .uid;
                // What the mount reads, not shown (mitcad#4533).
                state.feature_visibility.insert(uid, false);
                made.push((uid, frame, diameter));
            }
            let face = made.remove(0);
            Ok((
                label,
                MountSetupDone {
                    face: (face.0, face.1),
                    holes: made,
                },
            ))
        })
    }

    /// The mount frames a setup would make, in `input.component`'s
    /// coordinates, without making them (mitcad#4533: Mount Component's
    /// preview of a component whose setup is picked but not made yet).
    /// Their features are no features of the design: each a uid no feature
    /// has. Refused as [`Document::mount_setup`] refuses.
    pub fn mount_setup_frames(&self, input: &MountSetupInput) -> Result<Vec<FrameAt>, ModelError> {
        let planned = self.planned_setup(input)?;
        let assembly = &self.state.assembly;
        let mut r = self.resolver();
        let mut out = Vec::new();
        for (k, (owner, def, _, _)) in planned.into_iter().enumerate() {
            let local = origin_frame(&mut r, &def.geometry)
                .map_err(invalid)?
                .after(&alignment(0.0, 0.0, def.flip));
            let path = path_down(assembly, input.component, owner)
                .ok_or_else(|| invalid("a mount frame's body is not in the component"))?;
            let Some(spec) = def.mount else {
                continue;
            };
            out.push(FrameAt {
                at: self.path_transform(&path).after(&local),
                local,
                frame: MountFrame {
                    spec,
                    path,
                    feature: FeatureUid(u64::MAX - k as u64),
                },
            });
        }
        Ok(out)
    }

    /// The frames of a mount setup, checked (see [`Document::mount_setup`]).
    fn planned_setup(&self, input: &MountSetupInput) -> Result<Vec<PlannedFrame>, ModelError> {
        let component = input.component;
        self.mount_solid_check(component)?;
        let on = self.mount_face(component, &input.face)?;
        if input.holes.is_empty() {
            return Err(invalid(
                "pick the component's mount holes: at least one round edge or hole face on the \
                 mount face",
            ));
        }
        let mut holes: Vec<MountHole> = Vec::new();
        for pick in &input.holes {
            let hole = self.mount_hole(component, &on, pick)?;
            if let Some(same) = holes
                .iter()
                .find(|h| norm(sub(h.centre, hole.centre)) <= MOUNT_TOLERANCE)
            {
                // Another edge of the same slot (its whole loop picked).
                if same.slot && hole.slot {
                    continue;
                }
                return Err(invalid("a mount hole is picked twice"));
            }
            holes.push(hole);
        }
        let name = input.name.clone().unwrap_or_else(|| MOUNT_FACE.to_owned());
        if !valid_mount_name(&name) {
            return Err(invalid(format!(
                "“{name}” is no mount frame name (1 to 64 of letters, digits, _ - + .)"
            )));
        }
        let mut taken = self.mount_frame_names(component);
        if taken.contains(&name) {
            return Err(invalid(format!(
                "{} has a mount frame {name} already: give the face another name",
                self.state.assembly.name(component)
            )));
        }
        taken.insert(name.clone());
        let mut hole_names = Vec::new();
        let mut k = 1;
        for _ in &holes {
            while taken.contains(&format!("{MOUNT_HOLE}{k}")) {
                k += 1;
            }
            let hole_name = format!("{MOUNT_HOLE}{k}");
            taken.insert(hole_name.clone());
            hole_names.push(hole_name);
        }
        // The face frame: on the face, turned over when the face's own
        // normal points into the material.
        let face_flip = match self
            .body_shape(on.body)
            .map(|s| self.kernel().face_geometry(s, &on.face))
        {
            Some(Ok(SurfaceGeometry::Plane { normal, .. })) => dot(normal, on.normal) < 0.0,
            _ => false,
        };
        let face_owner = self
            .body_component(on.body)
            .ok_or_else(|| invalid("the mount face's body has no component"))?;
        let face_def = JointOriginDef::<ValueInput> {
            geometry: GeomRef::Face {
                body: on.body,
                face: on.face.clone(),
            },
            frame_override: None,
            offset: None,
            angle: None,
            flip: face_flip,
            mount: Some(MountSpec::new(&name, MountKind::Face)),
        };
        let mut planned: Vec<PlannedFrame> = vec![(face_owner, face_def, name.clone(), 0.0)];
        for (hole, hole_name) in holes.iter().zip(&hole_names) {
            let owner = self
                .body_component(hole.body)
                .ok_or_else(|| invalid("a mount hole's body has no component"))?;
            let (geometry, flip) = match &hole.rim {
                // On the rim: its frame's z is the circle's axis as joints
                // read it, turned over when that points into the material.
                Some(rim) => {
                    let axis = self
                        .body_shape(hole.body)
                        .and_then(|s| self.kernel().edge_geometry(s, rim).ok())
                        .and_then(|c| match c {
                            CurveGeometry::Circle { normal, .. } => unit(normal),
                            _ => None,
                        })
                        .map(canonical_axis)
                        .unwrap_or(on.normal);
                    (
                        GeomRef::Edge {
                            body: hole.body,
                            edge: rim.clone(),
                        },
                        dot(axis, on.normal) < 0.0,
                    )
                }
                // No rim on the face (a counterbore, a chamfer): a fixed
                // frame where the axis meets the face.
                None => (
                    GeomRef::FixedPlane {
                        origin: hole.centre,
                        normal: on.normal,
                        x_axis: None,
                    },
                    false,
                ),
            };
            let mut spec = MountSpec::new(hole_name, MountKind::Hole);
            spec.diameter = Some(MountValue::Number(hole.diameter));
            planned.push((
                owner,
                JointOriginDef {
                    geometry,
                    frame_override: None,
                    offset: None,
                    angle: None,
                    flip,
                    mount: Some(spec),
                },
                hole_name.clone(),
                hole.diameter,
            ));
        }
        Ok(planned)
    }
}

// Shaft mounts (mitcad#4605).

/// How far past a hole's end the first point lies that tells whether the
/// end is open (in the air) or closed (in the material), mm. The points go
/// from there to one radius past the end: past a drill point's tip (a 118°
/// point is 0.6 radii deep) and in a floor thinner than the radius alike.
const BEYOND: f64 = 0.05;

/// The distances past a hole's end of radius `radius` that are probed.
fn probes_past(radius: f64) -> [f64; 5] {
    [0.0, 0.25, 0.5, 0.75, 1.0].map(|f| (f * radius).max(BEYOND))
}

/// A shaft a component is mounted by into a hole (mitcad#4605): its round
/// face picked, the end of it that goes into the hole (its tip, where its
/// axis leaves that end of the round face) and the way it goes in, in its
/// body's component's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct MountShaft {
    pub body: BodyUid,
    pub face: FaceName,
    pub tip: Vec3,
    /// Along the axis out of the tip: the way the shaft goes into a hole.
    pub direction: Vec3,
    pub diameter: f64,
    /// The round face's length along the axis.
    pub length: f64,
    /// The round edge at the tip (the end face's rim), when the body has
    /// one: the shaft's joint frame is on it, so that it follows the
    /// shaft's edits.
    pub rim: Option<EdgeName>,
}

/// A hole a shaft goes into (mitcad#4605), on any body of the design: where
/// it opens (its mouth, on its axis) and the way into it, in its body's
/// component's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub struct ShaftHole {
    pub body: BodyUid,
    pub mouth: Vec3,
    /// Along the axis from the mouth into the hole.
    pub inward: Vec3,
    pub diameter: f64,
    /// How far the hole's round wall reaches from the mouth (0 when only
    /// its rim was found).
    pub length: f64,
    /// The far end is closed: the material goes on past the wall's end.
    pub blind: bool,
    /// The round edge at the mouth, when the body has one.
    pub rim: Option<EdgeName>,
    /// The hole's round wall, when found.
    pub face: Option<FaceName>,
}

impl<K: Kernel> Document<K> {
    /// The shaft a round face picked on `component` (or a component it
    /// holds) is (mitcad#4605): a cylinder face with the material inside.
    /// Its tip is the end its axis points to, the other end with `flip`.
    /// Refused in words for anything else.
    pub fn mount_shaft(
        &self,
        component: ComponentUid,
        pick: &GeomRef,
        flip: bool,
    ) -> Result<MountShaft, ModelError> {
        let GeomRef::Face { body, face } = pick else {
            return Err(invalid(
                "a shaft is mounted by its round face: click the round face of the component",
            ));
        };
        self.check_mount_body(component, *body)?;
        let mut r = self.resolver();
        let shape = r.shape(*body).map_err(invalid)?;
        let found =
            crate::features::renamed::face_for(&mut r, (*body, &shape), face).map_err(invalid)?;
        let cylinder = self.kernel().face_cylinder(&shape, &found).map_err(|_| {
            invalid("a shaft is mounted by its round face; the face picked is not round")
        })?;
        if cylinder.internal {
            return Err(invalid(
                "the round face picked is a hole's wall: a shaft is mounted by its outside",
            ));
        }
        let axis = unit(cylinder.axis.direction)
            .ok_or_else(|| invalid("the shaft's round face has no axis"))?;
        let low = cylinder.axis.origin;
        let high = add(low, scale(axis, cylinder.length));
        let (tip, direction) = if flip {
            (low, scale(axis, -1.0))
        } else {
            (high, axis)
        };
        let rim = self.round_edge_at(*body, tip, direction, None);
        Ok(MountShaft {
            body: *body,
            face: found,
            tip,
            direction,
            diameter: 2.0 * cylinder.radius,
            length: cylinder.length,
            rim,
        })
    }

    /// The hole a pick names on any body of the design (mitcad#4605): a
    /// hole's round face (the material outside it) or a round edge of it
    /// (its rim). A round face opens at the end past which the body has no
    /// material (the other end of a blind hole is closed); a hole open at
    /// both ends opens at the end nearer `near` (the click, in the body's
    /// component's coordinates), else at the end its axis points to. A rim
    /// opens where it is, into the round wall it bounds, else away from
    /// the flat face it lies on. Refused in words for anything else.
    pub fn shaft_hole(&self, pick: &GeomRef, near: Option<Vec3>) -> Result<ShaftHole, ModelError> {
        let not_hole = || {
            invalid(
                "a shaft goes into a hole: click the hole's round face or its rim; the pick is \
                 neither",
            )
        };
        match pick {
            GeomRef::Face { body, face } => {
                let mut r = self.resolver();
                let shape = r.shape(*body).map_err(invalid)?;
                let found = crate::features::renamed::face_for(&mut r, (*body, &shape), face)
                    .map_err(invalid)?;
                let cylinder = self
                    .kernel()
                    .face_cylinder(&shape, &found)
                    .map_err(|_| not_hole())?;
                if !cylinder.internal {
                    return Err(invalid(
                        "the round face picked is a shaft's outside, not a hole's wall: click a \
                         hole",
                    ));
                }
                let axis =
                    unit(cylinder.axis.direction).ok_or_else(|| invalid("the hole has no axis"))?;
                let low = cylinder.axis.origin;
                let high = add(low, scale(axis, cylinder.length));
                // Past each end: in the air (open) or in the material.
                let past_low = self.closed_past(*body, low, scale(axis, -1.0), cylinder.radius);
                let past_high = self.closed_past(*body, high, axis, cylinder.radius);
                let from_high = match (past_low, past_high) {
                    (Some(true), Some(false)) => true,
                    (Some(false), Some(true)) => false,
                    // Open at both ends (or not told): the end nearer the
                    // click, else the end the axis points to.
                    _ => near.is_none_or(|p| norm(sub(p, high)) <= norm(sub(p, low))),
                };
                let (mouth, inward, far_closed) = if from_high {
                    (high, scale(axis, -1.0), past_low == Some(true))
                } else {
                    (low, axis, past_high == Some(true))
                };
                let diameter = 2.0 * cylinder.radius;
                let rim = self.round_edge_at(*body, mouth, inward, Some(diameter));
                Ok(ShaftHole {
                    body: *body,
                    mouth,
                    inward,
                    diameter,
                    length: cylinder.length,
                    blind: far_closed,
                    rim,
                    face: Some(found),
                })
            }
            GeomRef::Edge { body, edge } => {
                let mut r = self.resolver();
                let shape = r.shape(*body).map_err(invalid)?;
                let found = crate::features::renamed::edge_for(&mut r, (*body, &shape), edge)
                    .map_err(invalid)?;
                let kernel = self.kernel();
                let CurveGeometry::Circle {
                    center,
                    normal,
                    radius,
                    ..
                } = kernel
                    .edge_geometry(&shape, &found)
                    .map_err(|e| invalid(format!("the hole's rim cannot be read: {e}")))?
                else {
                    return Err(not_hole());
                };
                let axis = unit(normal).ok_or_else(|| invalid("the hole's rim has no axis"))?;
                let diameter = 2.0 * radius;
                // The round wall the rim bounds: one of the faces the
                // edge's name names, else any hole wall of the body ending
                // at the rim.
                let wall = |name: &FaceName| -> Option<(FaceName, Vec3, f64)> {
                    let cylinder = kernel.face_cylinder(&shape, name).ok()?;
                    let along = unit(cylinder.axis.direction)?;
                    let square = norm(cross(along, axis)) <= SQUARE.sqrt();
                    let size = same_hole_diameter(2.0 * cylinder.radius, diameter);
                    if !(cylinder.internal && square && size) {
                        return None;
                    }
                    let low = cylinder.axis.origin;
                    let high = add(low, scale(along, cylinder.length));
                    if norm(sub(low, center)) <= MOUNT_TOLERANCE {
                        Some((name.clone(), along, cylinder.length))
                    } else if norm(sub(high, center)) <= MOUNT_TOLERANCE {
                        Some((name.clone(), scale(along, -1.0), cylinder.length))
                    } else {
                        None
                    }
                };
                let named = found.faces().iter().find_map(&wall);
                let listed = || {
                    kernel.faces(&shape).ok()?.into_iter().find_map(|info| {
                        let name = info.names.first()?.parse::<FaceName>().ok()?;
                        wall(&name)
                    })
                };
                if let Some((face, inward, length)) = named.or_else(listed) {
                    let blind =
                        self.closed_past(*body, add(center, scale(inward, length)), inward, radius)
                            == Some(true);
                    return Ok(ShaftHole {
                        body: *body,
                        mouth: center,
                        inward,
                        diameter,
                        length,
                        blind,
                        rim: Some(found),
                        face: Some(face),
                    });
                }
                // No wall found: away from the flat face the rim lies on
                // (its normal points out of the material).
                let flat = found.faces().iter().find_map(|name| {
                    let plane = kernel.face_plane(&shape, name).ok()?;
                    let n = unit(plane.normal)?;
                    (norm(cross(n, axis)) <= SQUARE.sqrt()).then_some(n)
                });
                let inward = flat.map(|n| scale(n, -1.0)).ok_or_else(|| {
                    invalid(
                        "the hole the rim picked belongs to cannot be told: click the hole's round \
                         face",
                    )
                })?;
                Ok(ShaftHole {
                    body: *body,
                    mouth: center,
                    inward,
                    diameter,
                    length: 0.0,
                    blind: false,
                    rim: Some(found),
                    face: None,
                })
            }
            _ => Err(not_hole()),
        }
    }

    /// A round edge of `body` centred at `at` (within [`MOUNT_TOLERANCE`]),
    /// square to `axis`, of the diameter `diameter` when given.
    fn round_edge_at(
        &self,
        body: BodyUid,
        at: Vec3,
        axis: Vec3,
        diameter: Option<f64>,
    ) -> Option<EdgeName> {
        self.listed_edges(body)
            .into_iter()
            .find_map(|(name, curve)| {
                let CurveGeometry::Circle {
                    center,
                    normal,
                    radius,
                    start,
                    end,
                } = curve
                else {
                    return None;
                };
                let n = unit(normal)?;
                let whole = norm(sub(start, end)) <= MOUNT_TOLERANCE;
                let square = norm(cross(n, axis)) <= SQUARE.sqrt();
                let here = norm(sub(center, at)) <= MOUNT_TOLERANCE;
                let size = diameter.is_none_or(|d| same_hole_diameter(2.0 * radius, d));
                if !(whole && square && here && size) {
                    return None;
                }
                name?.parse::<EdgeName>().ok()
            })
    }

    /// The occurrences from component `from` down to `to` (the first way):
    /// empty when they are the same, None when `to` is not below `from`.
    pub fn occurrences_down(
        &self,
        from: ComponentUid,
        to: ComponentUid,
    ) -> Option<Vec<crate::ids::OccurrenceUid>> {
        path_down(&self.state.assembly, from, to)
    }

    /// Whether a hole's end at `end` (in `body`'s component's coordinates)
    /// is closed: some point on the axis past it, going `way`, from just
    /// past the end to one `radius` past it, lies in the body's material.
    /// None when the kernel cannot tell.
    fn closed_past(&self, body: BodyUid, end: Vec3, way: Vec3, radius: f64) -> Option<bool> {
        let shape = self.body_shape(body)?;
        let points = probes_past(radius).map(|d| add(end, scale(way, d)));
        let inside = self.kernel().points_inside(shape, &points).ok()?;
        (!inside.is_empty()).then(|| inside.iter().any(|&i| i))
    }
}
