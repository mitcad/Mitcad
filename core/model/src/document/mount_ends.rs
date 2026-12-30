// SPDX-License-Identifier: MIT
//! What a pick at a round end offers a component's mount frames
//! (mitcad#7310; `reference/linked-designs.md`, "The frame that fits"): the
//! hole there and the round outside, whichever of the two was picked.
//!
//! The end of a collar, a pipe or a nipple is a ring: a round outside and a
//! hole on its axis, a flat face or its chamfers between them. A pick on the
//! outer edge or the outer round face, on the hole's rim or its wall, or on
//! the ring itself offers both, the one picked first. They are one end where
//! neither goes on over it (a flange below a neck is none) and they end
//! within the ring's width of each other, which a chamfer, a rounding or a
//! countersink of that ring can take.
//!
//! A mount frame picked offers itself alone. Where a body's faces do not
//! give the other side of an end (a thread cut into the only round face),
//! the component's own `hole` or `shaft` frame there does.

use super::Document;
use super::mount_setup::MOUNT_TOLERANCE;
use super::mounts::{Aim, FrameAt, TargetClass};
use crate::datum::{CurveGeometry, Vec3};
use crate::features::geom_ref::GeomRef;
use crate::features::joint::MountKind;
use crate::features::renamed;
use crate::ids::BodyUid;
use crate::joints::frame_parts;
use crate::kernel::{Curve3, Kernel};
use crate::thread_bore::{Line, NEAR, RoundFace, Wall, opens_at, round_faces, walls_among};
use crate::thread_seat::ThreadedEnd;
use crate::topo::{EdgeName, FaceName};
use mitcad_vec3::{dot, scale, unit};

/// A round edge of a body, by its name.
pub(super) struct RoundEdge {
    name: EdgeName,
    center: Vec3,
    axis: Vec3,
    radius: f64,
}

/// A hole or a round outside that a pick offers, in the coordinates of the
/// picked component.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct PickedEnd {
    /// A hole, or a round outside; None for a bare axis, which may be
    /// either.
    pub hole: Option<bool>,
    /// Where it is, when that is not what was picked: its rim, else its
    /// wall, or the component's mount frame there.
    pub geometry: Option<GeomRef>,
    /// The way out of the end, where it is known.
    pub out: Option<Vec3>,
    /// The end has this one way out, whatever side it is seen from: a round
    /// outside. (A hole through a plate can be gone into from both.)
    pub one_way: bool,
}

impl PickedEnd {
    fn as_picked(hole: Option<bool>, out: Option<Vec3>) -> Self {
        Self {
            hole,
            geometry: None,
            out,
            one_way: false,
        }
    }
}

/// What a pick offers: its round ends, the one picked first, and whether it
/// is flat, so that a face frame lies on it.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct PickOffers {
    pub ends: Vec<PickedEnd>,
    pub flat: bool,
}

/// A wall with where it opens along the line, and its radius there: a
/// chamfer or a countersink counted.
struct Opened {
    wall: Wall,
    top: f64,
    radius: f64,
}

impl Opened {
    /// How far apart two walls on one line may end where one goes over into
    /// the other: the length of a cone or a rounding between them.
    fn step(&self, other: &Self) -> f64 {
        2.0 * (self.wall.radius - other.wall.radius).abs() + NEAR
    }

    /// Whether `next` goes on over this one's end.
    fn goes_on(&self, next: &Self) -> bool {
        next.wall.to > self.top + NEAR && next.wall.from <= self.top + self.step(next)
    }
}

/// The walls of a body on a line, hollow ones and the outside's.
struct EndWalls {
    holes: Vec<Opened>,
    rounds: Vec<Opened>,
}

impl EndWalls {
    fn of(&self, hole: bool) -> &[Opened] {
        if hole { &self.holes } else { &self.rounds }
    }

    /// Whether a wall is the last of its side: nothing goes on over it.
    fn is_last(&self, wall: &Opened, hole: bool) -> bool {
        !self.of(hole).iter().any(|next| wall.goes_on(next))
    }

    /// The wall at the mouth of the hole that `wall` is of, a counterbore's
    /// or itself.
    fn mouth<'w>(&'w self, wall: &'w Opened) -> &'w Opened {
        let mut at = wall;
        // (Each step goes further out.)
        while let Some(next) = self.holes.iter().find(|next| at.goes_on(next)) {
            at = next;
        }
        at
    }

    /// The other side of the end that `own` is at: of a hole's mouth the
    /// round outside, of a round outside the hole.
    fn other(&self, own: &Opened, hole: bool) -> Option<&Opened> {
        if !self.is_last(own, hole) {
            return None;
        }
        self.of(!hole)
            .iter()
            .filter(|other| {
                let (inner, outer) = if hole { (own, *other) } else { (*other, own) };
                let ring = outer.wall.radius - inner.wall.radius;
                ring > NEAR
                    && (inner.top - outer.top).abs() <= ring + NEAR
                    && self.is_last(other, !hole)
            })
            .min_by(|a, b| {
                let off = |w: &Opened| (w.top - own.top).abs();
                off(a).total_cmp(&off(b))
            })
    }

    /// The wall that a round edge of the radius `radius` at the line's
    /// origin ends, and how far it is from that.
    fn ended_by(&self, hole: bool, radius: f64) -> Option<(&Opened, f64)> {
        self.of(hole)
            .iter()
            .filter(|w| w.wall.from < -NEAR)
            .map(|w| {
                let along = w.wall.to.abs().min(w.top.abs());
                let across = (w.wall.radius - radius)
                    .abs()
                    .min((w.radius - radius).abs());
                (w, along + across)
            })
            .filter(|(w, off)| *off <= w.wall.radius / 2.0)
            .min_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// The circle a boundary curve of a face is on: its centre, axis and
/// radius; None for any other curve.
fn circle_of(curve: &Curve3) -> Option<(Vec3, Vec3, f64)> {
    match curve {
        Curve3::Conic {
            center,
            normal,
            major,
            minor,
            ..
        } if (major - minor).abs() <= NEAR => Some((*center, *normal, *major)),
        _ => None,
    }
}

/// The body a pick is on, with what its ends are read from.
struct OnBody<'a, K: Kernel> {
    doc: &'a Document<K>,
    body: BodyUid,
    shape: &'a K::Shape,
    /// The mount frames of the picked component.
    frames: Vec<FrameAt>,
}

impl<K: Kernel> OnBody<'_, K> {
    fn walls(&self, line: &Line) -> EndWalls {
        let kernel = self.doc.kernel();
        let rounds = self.doc.rounds(self.body, self.shape);
        let faces: &[RoundFace] = rounds.faces.get_or_init(|| {
            let uneven = self.doc.body_steps().uneven(self.body);
            round_faces(kernel, self.shape, uneven)
        });
        let side = |hole: bool| {
            walls_among(kernel, self.shape, faces, line, hole)
                .into_iter()
                .map(|wall| {
                    let (top, radius) = opens_at(kernel, self.shape, line, &wall, hole);
                    Opened { wall, top, radius }
                })
                .collect()
        };
        EndWalls {
            holes: side(true),
            rounds: side(false),
        }
    }

    /// The rim of a wall: the round edge where it opens, else the wall.
    fn rim(&self, line: &Line, wall: &Opened) -> Option<GeomRef> {
        let rounds = self.doc.rounds(self.body, self.shape);
        let edges = rounds.edges.get_or_init(|| self.doc.round_edges(self.body));
        let edge = edges.iter().find(|edge| {
            line.has(edge.axis, &[edge.center])
                && (line.place(edge.center) - wall.top).abs() <= MOUNT_TOLERANCE
                && (edge.radius - wall.radius).abs() <= MOUNT_TOLERANCE
        });
        match edge {
            Some(edge) => Some(GeomRef::Edge {
                body: self.body,
                edge: edge.name.clone(),
            }),
            None => Some(GeomRef::Face {
                body: self.body,
                face: wall.wall.faces.first()?.clone(),
            }),
        }
    }

    /// The component's own `hole` (or `shaft`) frame at the end `own`, its z
    /// out of it.
    fn frame_at(&self, line: &Line, own: &Opened, hole: bool) -> Option<GeomRef> {
        let kind = if hole {
            MountKind::Hole
        } else {
            MountKind::Shaft
        };
        self.frames
            .iter()
            .find(|found| {
                let spec = &found.frame.spec;
                let [origin, _, _, z] = frame_parts(&found.at);
                if spec.kind != kind
                    || !found.frame.path.is_empty()
                    || dot(z, line.along) < 0.0
                    || !line.has(z, &[origin])
                {
                    return false;
                }
                let end = ThreadedEnd::of(spec, found.at);
                let rim = end.filter(|_| hole).map_or(0.0, |end| end.rim());
                let thread = spec.thread.as_ref().and_then(|thread| thread.nominal());
                let ring = spec
                    .diameter_mm()
                    .or(thread.map(|thread| thread.major))
                    .map_or(0.0, |d| (own.wall.radius - d / 2.0).abs());
                (line.place(origin) + rim - own.top).abs() <= ring + MOUNT_TOLERANCE
            })
            .map(|found| GeomRef::Datum(found.frame.feature))
    }

    /// The other side of the end that the wall `own` is at, as a pick of its
    /// rim.
    fn other(&self, walls: &EndWalls, line: &Line, own: &Opened, hole: bool) -> Option<PickedEnd> {
        let mouth = if hole { walls.mouth(own) } else { own };
        let geometry = match walls.other(mouth, hole) {
            Some(other) => self.rim(line, other),
            None if walls.is_last(mouth, hole) => self.frame_at(line, mouth, !hole),
            None => None,
        }?;
        Some(PickedEnd {
            hole: Some(!hole),
            geometry: Some(geometry),
            out: Some(line.along),
            one_way: true,
        })
    }

    /// A round face picked: its end towards the viewer.
    fn on_face(&self, aim: &Aim<'_>, face: &FaceName) -> Vec<PickedEnd> {
        let kernel = self.doc.kernel();
        let cylinder = kernel.face_cylinder(self.shape, face).ok();
        let cone = kernel.face_cone(self.shape, face).ok();
        let hole = cylinder
            .map(|c| c.internal)
            .or(cone.map(|cone| cone.internal));
        let end = self
            .doc
            .axis_end(&aim.geometry, cylinder.as_ref(), aim.toward, false)
            .ok();
        let line = end.and_then(|(_, rim, out)| Line::new(rim, out));
        let (Some(hole), Some(line)) = (hole, line) else {
            return vec![PickedEnd::as_picked(hole, None)];
        };
        let picked = PickedEnd::as_picked(Some(hole), Some(line.along));
        let walls = self.walls(&line);
        let own = walls.of(hole).iter().find(|w| {
            w.wall
                .faces
                .iter()
                .any(|name| name.matches(face) || face.matches(name))
                || cylinder.is_some_and(|c| {
                    (w.wall.radius - c.radius).abs() <= NEAR
                        && w.wall.to >= -NEAR
                        && w.wall.from < -NEAR
                })
        });
        // A chamfer or a countersink: the wall it opens.
        let own = own.or_else(|| {
            let mut opened = walls.of(hole).iter().filter(|w| w.top > w.wall.to + NEAR);
            opened.next().filter(|_| cylinder.is_none())
        });
        let other = own.and_then(|own| self.other(&walls, &line, own, hole));
        std::iter::once(picked).chain(other).collect()
    }

    /// Whether the round faces that meet at an edge are a hole's, an
    /// outside's or both, those on its axis.
    fn sides_of(&self, edge: &EdgeName, line: &Line) -> (bool, bool) {
        let kernel = self.doc.kernel();
        let (mut hole, mut round) = (false, false);
        for face in edge.faces() {
            let internal = match kernel.face_cylinder(self.shape, face) {
                Ok(c) => line
                    .has(c.axis.direction, &[c.axis.origin])
                    .then_some(c.internal),
                Err(_) => kernel
                    .face_cone(self.shape, face)
                    .ok()
                    .filter(|cone| line.has(cone.axis, &[cone.apex]))
                    .map(|cone| cone.internal),
            };
            match internal {
                Some(true) => hole = true,
                Some(false) => round = true,
                None => {}
            }
        }
        (hole, round)
    }

    /// A round edge picked, of the radius `radius`: a hole's rim, or the
    /// outer edge of a round end.
    fn on_edge(&self, aim: &Aim<'_>, edge: &EdgeName, radius: f64) -> Vec<PickedEnd> {
        let end = self
            .doc
            .axis_end(&aim.geometry, None, aim.toward, false)
            .ok();
        let line = end.and_then(|(_, rim, out)| Line::new(rim, out));
        let Some(line) = line else {
            return vec![PickedEnd::as_picked(None, None)];
        };
        let as_picked = |hole| PickedEnd::as_picked(hole, Some(line.along));
        let (hole, round) = self.sides_of(edge, &line);
        if hole && round {
            return vec![as_picked(Some(true)), as_picked(Some(false))];
        }
        // An outer edge is also seen from behind its end, so the side its
        // wall is on says which way is out.
        let back = Line {
            along: scale(line.along, -1.0),
            ..line
        };
        let ways = [(line, self.walls(&line)), (back, self.walls(&back))];
        let mut found: Option<(usize, bool, f64)> = None;
        for (i, (_, walls)) in ways.iter().enumerate() {
            for side in [true, false] {
                let known = hole || round;
                if known && side != hole {
                    continue;
                }
                if let Some((_, off)) = walls.ended_by(side, radius)
                    && found.is_none_or(|(_, _, least)| off < least - NEAR)
                {
                    found = Some((i, side, off));
                }
            }
        }
        let Some((way, side, _)) = found else {
            return vec![as_picked((hole || round).then_some(hole))];
        };
        let (line, walls) = &ways[way];
        let own = walls.ended_by(side, radius).map(|(own, _)| own);
        let picked = PickedEnd {
            one_way: !side,
            ..PickedEnd::as_picked(Some(side), Some(line.along))
        };
        let other = own.and_then(|own| self.other(walls, line, own, side));
        std::iter::once(picked).chain(other).collect()
    }

    /// A flat face picked: the ring between a round end's outer edge and its
    /// hole's rim, the nearer of the two first; no ends for any other face.
    fn on_ring(&self, aim: &Aim<'_>, face: &FaceName) -> Vec<PickedEnd> {
        let ring = self
            .doc
            .kernel()
            .face_boundary(self.shape, face)
            .ok()
            .and_then(|curves| {
                curves
                    .iter()
                    .map(|(_, curve)| circle_of(curve))
                    .collect::<Option<Vec<_>>>()
            });
        let Some(((center, _, first), rest)) = ring
            .as_deref()
            .and_then(|circles| circles.split_first())
            .map(|(first, rest)| (*first, rest))
        else {
            return Vec::new();
        };
        let Ok((_, _, normal)) = self.doc.axis_end(&aim.geometry, None, None, false) else {
            return Vec::new();
        };
        let Some(line) = Line::new(center, normal) else {
            return Vec::new();
        };
        let (mut small, mut large) = (first, first);
        for (center, axis, radius) in rest {
            if !line.has(*axis, &[*center]) {
                return Vec::new();
            }
            small = small.min(*radius);
            large = large.max(*radius);
        }
        let two = rest
            .iter()
            .chain(std::iter::once(&(center, normal, first)))
            .all(|(_, _, r)| (r - small).abs() <= NEAR || (r - large).abs() <= NEAR);
        if !two || large - small <= NEAR {
            return Vec::new();
        }
        let walls = self.walls(&line);
        let Some((outer, _)) = walls.ended_by(false, large) else {
            return Vec::new();
        };
        let Some(hole) = self.other(&walls, &line, outer, false) else {
            return Vec::new();
        };
        let Some(rim) = self.rim(&line, outer) else {
            return Vec::new();
        };
        let round = PickedEnd {
            hole: Some(false),
            geometry: Some(rim),
            out: Some(line.along),
            one_way: true,
        };
        let outside = aim.point.is_some_and(|point| {
            let off = line.off(point);
            large - off < off - small
        });
        if outside {
            vec![round, hole]
        } else {
            vec![hole, round]
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The round edges of a body.
    fn round_edges(&self, body: BodyUid) -> Vec<RoundEdge> {
        self.listed_edges(body)
            .into_iter()
            .filter_map(|(name, curve)| {
                let CurveGeometry::Circle {
                    center,
                    normal,
                    radius,
                    ..
                } = curve
                else {
                    return None;
                };
                Some(RoundEdge {
                    name: name?.parse().ok()?,
                    center,
                    axis: unit(normal)?,
                    radius,
                })
            })
            .collect()
    }

    /// What the pick of a placement offers a component's mount frames.
    pub(super) fn pick_offers(&self, aim: &Aim<'_>) -> PickOffers {
        let frames = self.frames_in(&aim.path, aim.target);
        if let Some(found) = self.frame_picked(&frames, &aim.geometry) {
            let own = |hole| PickOffers {
                ends: vec![PickedEnd::as_picked(Some(hole), None)],
                flat: false,
            };
            return match found.frame.spec.kind {
                MountKind::Hole => own(true),
                MountKind::Shaft => own(false),
                MountKind::Face | MountKind::Grid | MountKind::Foot => PickOffers {
                    ends: Vec::new(),
                    flat: true,
                },
            };
        }
        let class = self.target_class(&aim.geometry);
        let on = match &aim.geometry {
            GeomRef::Face { body, .. } | GeomRef::Edge { body, .. } => {
                self.body_shape(*body).map(|shape| OnBody {
                    doc: self,
                    body: *body,
                    shape,
                    frames,
                })
            }
            _ => None,
        };
        let flat = matches!(class, TargetClass::Plane);
        let ends = match (class, &aim.geometry, on) {
            (TargetClass::Other(_), ..) => Vec::new(),
            (TargetClass::Plane, GeomRef::Face { face, .. }, Some(on)) => {
                match renamed::face_for(&mut self.resolver(), (on.body, on.shape), face) {
                    Ok(face) => on.on_ring(aim, &face),
                    Err(_) => Vec::new(),
                }
            }
            (TargetClass::Plane, ..) => Vec::new(),
            (TargetClass::Axis(..), GeomRef::Face { face, .. }, Some(on)) => {
                match renamed::face_for(&mut self.resolver(), (on.body, on.shape), face) {
                    Ok(face) => on.on_face(aim, &face),
                    Err(_) => Vec::new(),
                }
            }
            (TargetClass::Axis(_, Some(diameter)), GeomRef::Edge { edge, .. }, Some(on)) => {
                match renamed::edge_for(&mut self.resolver(), (on.body, on.shape), edge) {
                    Ok(edge) => on.on_edge(aim, &edge, diameter / 2.0),
                    Err(_) => Vec::new(),
                }
            }
            (TargetClass::Axis(..), ..) => vec![PickedEnd::as_picked(None, None)],
        };
        PickOffers { ends, flat }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opened(diameter: f64, to: f64, from: f64) -> Opened {
        Opened {
            wall: Wall {
                faces: Vec::new(),
                radius: diameter / 2.0,
                from,
                to,
                up: true,
                taper: false,
            },
            top: to,
            radius: diameter / 2.0,
        }
    }

    #[test]
    fn a_collars_outside_and_its_hole_are_one_end() {
        // The outside rounded by 1 mm, the hole's rim on the ring.
        let walls = EndWalls {
            holes: vec![opened(30.3, 0.0, -20.0)],
            rounds: vec![opened(42.0, -1.0, -25.0)],
        };
        assert!(walls.other(&walls.rounds[0], false).is_some());
        assert!(walls.other(&walls.holes[0], true).is_some());
        // An outer edge at the line's origin ends the outside.
        assert!(walls.ended_by(false, 20.0).is_some());
    }

    #[test]
    fn a_flange_below_a_neck_has_no_hole_at_its_end() {
        // The hole goes through the neck, which goes on over the flange.
        let walls = EndWalls {
            holes: vec![opened(20.0, 15.0, -10.0)],
            rounds: vec![opened(26.0, 15.0, 0.0), opened(80.0, 0.0, -10.0)],
        };
        assert!(walls.other(&walls.rounds[1], false).is_none());
        assert!(walls.other(&walls.rounds[0], false).is_some());
        // From the hole: the neck's outside.
        let other = walls.other(&walls.holes[0], true).unwrap();
        assert_eq!(other.wall.diameter(), 26.0);
    }

    #[test]
    fn a_holes_mouth_is_its_counterbores() {
        let walls = EndWalls {
            holes: vec![opened(36.0, 0.0, -3.0), opened(30.3, -3.0, -20.0)],
            rounds: vec![opened(42.0, 0.0, -25.0)],
        };
        assert_eq!(walls.mouth(&walls.holes[1]).wall.diameter(), 36.0);
        let hole = walls.other(&walls.rounds[0], false).unwrap();
        assert_eq!(hole.wall.diameter(), 36.0);
    }
}
