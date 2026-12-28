// SPDX-License-Identifier: MIT
//! Helical Bore in the document (mitcad#6014): the holes of its inputs as
//! the engine's circles, and each hole's own bottom.
//!
//! A hole is as wide as what was picked: the cylinder of a hole's wall, a
//! circular edge, a circle of a sketch, or a level face or sketch profile
//! that is one circle. With Bottom empty each goes to its own depth: a
//! wall (picked, or known by its edge) to where it ends, a hole that goes
//! through the setup's bodies to the stock's bottom, another circular edge
//! to the level floor inside it. Straight down in the hole (in the middle
//! and in rings by the wall) nothing of the bodies may stand over that
//! depth: a covered hole, a ring round a boss or an edge round material is
//! refused in words, with its place.

#[allow(unused_imports)]
use crate::ops::*;

use mitcad_cam::geom::Contour;
use mitcad_cam::ops::BoreHole;
use mitcad_vec3::sub;

use super::holes::{FoundHole, HoleBottom, SAME, coned_wall, same_axis};
use super::{BottomSource, Document, ResolvedBottom, SetupFrame};
use crate::cam::{CamInput, CamOperation, CamSetup};
use crate::features::geom_ref::GeomRef;
use crate::kernel::{Kernel, KernelError};
use crate::transform::Transform;

const NO_HOLES: &str =
    "The helical bore has no holes: pick holes' walls, round edges or sketch circles.";
const NOT_ROUND: &str =
    "A Helical Bore cuts round holes: pick holes' walls, whole circular edges or sketch circles.";
const NOT_A_WALL: &str = "A picked face is not the wall of a round hole.";
const NOT_SQUARE: &str = "A picked hole does not run along the tool.";
const ISLAND: &str = "Something stands inside a picked circle: clear round it with a Pocket.";
const COVERED: &str = "Material of the part is in the way inside a picked hole.";
const SKETCH_BOTTOM: &str =
    "A sketch circle does not tell how deep its hole is: set Bottom for this selection.";
const EDGE_BOTTOM: &str = "Auto Bottom finds no level floor inside a picked round edge. Pick the hole's wall, or set Bottom for this selection.";

/// An axis this close to the work Z (cosine of 0.1°) runs along the tool.
pub(super) const ALONG_Z: f64 = 0.999_998_5;
/// How far inside the wall the rings of the looks down are (mm).
const RINGS: [f64; 2] = [0.05, 0.15];
/// Looks down in each ring.
const RING_PLACES: usize = 8;
/// Material this much over a hole's floor (mm) is in the way: more than
/// the geometric tolerance and what a drill point rises by the wall.
const IN_THE_WAY: f64 = 0.02;

/// What a circle was picked as.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Picked {
    /// A hole's wall between two work Z.
    Wall { top: f64, bottom: f64 },
    /// A body's edge or level face at a work Z.
    Edge { z: f64 },
    /// A sketch's circle.
    Sketch,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Circle {
    pub(super) center: [f64; 2],
    pub(super) radius: f64,
    pub(super) picked: Picked,
}

/// The centre and radius of a closed outline that is one circle.
fn circle_of(contour: &Contour) -> Option<([f64; 2], f64)> {
    let mut found: Option<([f64; 2], f64)> = None;
    for s in contour.closed.then(|| contour.segments())? {
        let (center, _) = s.arc?;
        let radius = (s.start[0] - center[0]).hypot(s.start[1] - center[1]);
        match found {
            None => found = Some((center, radius)),
            Some((c, r)) if same_axis(c, center) && (r - radius).abs() < SAME => {}
            Some(_) => return None,
        }
    }
    found
}

/// The found hole a wall or an edge is of, and which of its steps: as wide
/// and at its height. None for a sketch's circle.
fn step_of<'a>(circle: &Circle, found: &'a [FoundHole]) -> Option<(&'a FoundHole, usize)> {
    let (low, high) = match circle.picked {
        Picked::Wall { top, bottom } => (bottom, top),
        Picked::Edge { z } => (z, z),
        Picked::Sketch => return None,
    };
    found.iter().filter(|h| h.hole).find_map(|h| {
        let k = h.steps.iter().position(|s| {
            (s.diameter - 2.0 * circle.radius).abs() < SAME
                && s.bottom <= high + SAME
                && s.top >= low - SAME
        })?;
        same_axis(h.center, circle.center).then_some((h, k))
    })
}

/// A refusal about a hole, with its place.
pub(super) fn at_hole(sf: &SetupFrame, center: [f64; 2], z: f64, words: &str) -> String {
    super::placed_refusal(
        mitcad_cam::CamError::new(words).placed_at([center[0], center[1], z]),
        Some(&sf.frame),
    )
}

/// The holes a Helical Bore cuts, each with where its bottom comes from.
pub(crate) type BoreHoles = Vec<(BoreHole, BottomSource)>;

/// The one Bottom of all the holes, when they share it (else none: each
/// has its own).
pub(super) fn shared_bore_bottom(holes: &BoreHoles) -> Option<ResolvedBottom> {
    let (first, source) = holes.first()?;
    holes
        .iter()
        .all(|(h, _)| (h.bottom - first.bottom).abs() < 1e-6)
        .then(|| ResolvedBottom::new(first.bottom, *source))
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamBoreOps<K: Kernel> {
    /// The holes of a Helical Bore (its Hole Selection's already among its
    /// inputs, as Generate has them), each to `bottom` or, without it, to
    /// its own depth (the module's text).
    fn cam_bore_holes(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        bottom: Option<f64>,
    ) -> Result<BoreHoles, String>;

    /// The circles an input picks (one for each copy on a nest's sheet).
    fn cam_bore_circles(
        &self,
        sf: &SetupFrame,
        op: &CamOperation,
        input: &CamInput,
        found: &[FoundHole],
    ) -> Result<Vec<Circle>, String>;

    /// A picked wall of a hole.
    fn cam_bore_wall(&self, sf: &SetupFrame, input: &CamInput) -> Result<Vec<Circle>, String>;

    /// A circle with its depth (the module's text).
    fn cam_bore_hole(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        circle: &Circle,
        found: &[FoundHole],
        given: Option<f64>,
    ) -> Result<(BoreHole, BottomSource), String>;

    /// The highest work Z at which a line straight down at each of `places`
    /// enters the setup's bodies, none where it meets nothing; None as a
    /// whole when the kernel cannot tell.
    #[allow(clippy::type_complexity)]
    fn cam_first_met(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        places: &[[f64; 2]],
    ) -> Result<Option<Vec<Option<f64>>>, String>;
}

impl<K: Kernel> CamBoreOps<K> for Document<K> {
    fn cam_bore_holes(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        op: &CamOperation,
        bottom: Option<f64>,
    ) -> Result<BoreHoles, String> {
        let found = self.cam_holes(setup, sf)?;
        let mut circles: Vec<Circle> = Vec::new();
        for input in &op.inputs {
            for c in self.cam_bore_circles(sf, op, input, &found)? {
                // The two halves of a split wall, a wall and its edge: one
                // hole, the deeper wall's.
                match circles
                    .iter_mut()
                    .find(|o| same_axis(o.center, c.center) && (o.radius - c.radius).abs() < SAME)
                {
                    Some(old) => {
                        if let (Picked::Wall { bottom: a, .. }, Picked::Wall { bottom: b, .. }) =
                            (old.picked, c.picked)
                        {
                            if b < a {
                                *old = c;
                            }
                        } else if !matches!(old.picked, Picked::Wall { .. })
                            && !matches!(c.picked, Picked::Sketch)
                        {
                            *old = c;
                        }
                    }
                    None => circles.push(c),
                }
            }
        }
        if circles.is_empty() {
            return Err(NO_HOLES.to_owned());
        }
        circles
            .iter()
            .map(|c| self.cam_bore_hole(setup, sf, c, &found, bottom))
            .collect()
    }

    fn cam_bore_circles(
        &self,
        sf: &SetupFrame,
        op: &CamOperation,
        input: &CamInput,
        found: &[FoundHole],
    ) -> Result<Vec<Circle>, String> {
        // A point input names a hole by its wall, its edge or a sketch's
        // circle; the last two are read as the outlines they are.
        let outline = match input {
            CamInput::Point { at, occurrence, .. } => match at {
                GeomRef::Face { .. } => {
                    let mut walls = self.cam_bore_wall(sf, input)?;
                    for wall in &mut walls {
                        // The whole wall its face is a piece of: a thread
                        // along a part of it left the piece (mitcad#7239).
                        if let Some((hole, k)) = step_of(wall, found) {
                            wall.picked = Picked::Wall {
                                top: hole.steps[k].top,
                                bottom: hole.steps[k].bottom,
                            };
                        }
                    }
                    return Ok(walls);
                }
                GeomRef::Edge { body, edge } => CamInput::Edges {
                    body: *body,
                    edges: vec![edge.clone()],
                    occurrence: occurrence.clone(),
                },
                GeomRef::SketchCurves { sketch, curves } if !curves.is_empty() => {
                    CamInput::Curves {
                        sketch: *sketch,
                        curves: curves.iter().map(|c| c.curve_name()).collect(),
                        occurrence: occurrence.clone(),
                    }
                }
                // The point on a modelled thread's bore's axis that an
                // operation may still hold (`FoundHole::is_picked`).
                GeomRef::FixedPoint(_) => {
                    let hole = found
                        .iter()
                        .find(|h| h.is_picked(input))
                        .ok_or_else(|| NOT_ROUND.to_owned())?;
                    let step = hole
                        .steps
                        .iter()
                        .find(|s| (s.diameter - hole.diameter).abs() < SAME)
                        .ok_or_else(|| NOT_ROUND.to_owned())?;
                    return Ok(vec![Circle {
                        center: hole.center,
                        radius: hole.diameter / 2.0,
                        picked: Picked::Wall {
                            top: step.top,
                            bottom: step.bottom,
                        },
                    }]);
                }
                _ => return Err(NOT_ROUND.to_owned()),
            },
            CamInput::Stock | CamInput::Body { .. } | CamInput::Avoid { .. } => {
                return Err(NO_HOLES.to_owned());
            }
            other => other.clone(),
        };
        let sketch = outline.source().1.is_some();
        let one = CamOperation {
            inputs: vec![outline],
            ..op.clone()
        };
        let outlines = self.cam_outlines(&one, sf)?;
        if outlines.regions.iter().any(|(r, _)| !r.islands.is_empty()) {
            return Err(ISLAND.to_owned());
        }
        outlines
            .all
            .iter()
            .map(|(contour, z)| {
                let (center, radius) = circle_of(contour).ok_or_else(|| NOT_ROUND.to_owned())?;
                Ok(Circle {
                    center,
                    radius,
                    picked: if sketch {
                        Picked::Sketch
                    } else {
                        Picked::Edge { z: *z }
                    },
                })
            })
            .collect()
    }

    fn cam_bore_wall(&self, sf: &SetupFrame, input: &CamInput) -> Result<Vec<Circle>, String> {
        let CamInput::Point {
            at: GeomRef::Face { body, face },
            ..
        } = input
        else {
            return Err(NOT_ROUND.to_owned());
        };
        let shape = self
            .body_shape(*body)
            .ok_or_else(|| super::GONE_BODY.to_owned())?;
        // (A groove of a modelled thread is its bore, mitcad#7221.)
        let wall = self
            .cam_grooved_wall(*body, face)
            .or_else(|| self.kernel().face_cylinder(shape, face).ok())
            // (A taper pipe thread's cone is a part of its bore's wall,
            // mitcad#7229.)
            .or_else(|| {
                let faces = self.kernel().faces(shape).ok()?;
                Some(coned_wall(self, shape, &faces, face)?.cylinder)
            })
            .filter(|c| c.internal && c.radius > 0.0 && c.length > 0.0)
            // (The wall a modelled thread took, mitcad#7234.)
            .or_else(|| self.cam_threaded_wall(*body, face))
            .ok_or_else(|| NOT_A_WALL.to_owned())?;
        let picked = self.cam_input_placement(input)?;
        let mut out = Vec::new();
        for moved in self.cam_nest_moves(sf, input)? {
            let placement = moved.after(&picked);
            let work = |along: f64| {
                let p =
                    std::array::from_fn(|i| wall.axis.origin[i] + wall.axis.direction[i] * along);
                sf.frame.to_work(placement.apply_point(p))
            };
            let (a, b) = (work(0.0), work(wall.length));
            if ((a[2] - b[2]) / wall.length).abs() < ALONG_Z {
                return Err(NOT_SQUARE.to_owned());
            }
            out.push(Circle {
                center: [a[0], a[1]],
                radius: wall.radius,
                picked: Picked::Wall {
                    top: a[2].max(b[2]),
                    bottom: a[2].min(b[2]),
                },
            });
        }
        Ok(out)
    }

    fn cam_bore_hole(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        circle: &Circle,
        found: &[FoundHole],
        given: Option<f64>,
    ) -> Result<(BoreHole, BottomSource), String> {
        let hole = |bottom: f64, source: BottomSource| {
            (
                BoreHole {
                    center: circle.center,
                    diameter: 2.0 * circle.radius,
                    bottom,
                },
                source,
            )
        };
        if circle.picked == Picked::Sketch {
            return match given {
                Some(z) => Ok(hole(z, BottomSource::Explicit)),
                None => Err(SKETCH_BOTTOM.to_owned()),
            };
        }
        let refuse = |z: f64, words: &str| Err(at_hole(sf, circle.center, z, words));
        // The hole it is a step of: a picked wall's (its pieces joined), an
        // edge's of the edge's own size.
        let high = match circle.picked {
            Picked::Wall { top, .. } => top,
            Picked::Edge { z } => z,
            Picked::Sketch => unreachable!("a sketch's circle is taken above"),
        };
        let step = step_of(circle, found);
        let wall_bottom = match (step, circle.picked) {
            (Some((h, k)), _) => Some(h.steps[k].bottom),
            (None, Picked::Wall { bottom, .. }) => Some(bottom),
            (None, _) => None,
        };
        // Under material, or under a narrower step.
        if let Some((h, k)) = step
            && (h.open == Some(false)
                || h.steps[..k]
                    .iter()
                    .any(|s| s.diameter < 2.0 * circle.radius - SAME))
        {
            return refuse(high, COVERED);
        }
        // Straight down in the hole: where the bodies are met first.
        let mut places = vec![circle.center];
        for inset in RINGS {
            let r = circle.radius - inset;
            if r <= 0.0 {
                continue;
            }
            for i in 0..RING_PLACES {
                let t = std::f64::consts::TAU * i as f64 / RING_PLACES as f64;
                places.push([
                    circle.center[0] + r * t.cos(),
                    circle.center[1] + r * t.sin(),
                ]);
            }
        }
        let met = self.cam_first_met(setup, sf, &places)?;
        let floor = wall_bottom.unwrap_or(high);
        if let Some(met) = &met {
            let over = floor.max(given.unwrap_or(f64::NEG_INFINITY)) + IN_THE_WAY;
            if met.iter().flatten().any(|z| *z > over) {
                return refuse(high, COVERED);
            }
        }
        if let Some(z) = given {
            return Ok(hole(z, BottomSource::Explicit));
        }
        let through = || hole(sf.stock_min[2], BottomSource::StockCutout);
        if met.as_ref().is_some_and(|m| m.iter().all(Option::is_none)) {
            return Ok(through());
        }
        if let Some(z) = wall_bottom {
            // (A kernel that cannot look down: as the hole's end says.)
            let ends_through = step
                .is_some_and(|(h, k)| k + 1 == h.steps.len() && h.end == Some(HoleBottom::Through));
            return Ok(if met.is_none() && ends_through {
                through()
            } else {
                hole(z, BottomSource::BlindHole)
            });
        }
        // An edge that is no hole's: the level floor by its wall.
        let ring = met.as_deref().and_then(|m| m.get(1..)).unwrap_or(&[]);
        let level = ring.first().copied().flatten().filter(|z| {
            ring.iter()
                .all(|other| other.is_some_and(|o| (o - z).abs() < SAME))
        });
        match level {
            Some(z) => Ok(hole(z, BottomSource::PickedFloor)),
            None => refuse(high, EDGE_BOTTOM),
        }
    }

    #[allow(clippy::type_complexity)]
    fn cam_first_met(
        &self,
        setup: &CamSetup,
        sf: &SetupFrame,
        places: &[[f64; 2]],
    ) -> Result<Option<Vec<Option<f64>>>, String> {
        const UNREAD: &str = "The setup's bodies cannot be read inside a picked hole.";
        let (from_z, to_z) = (
            sf.stock_max[2].max(sf.bodies_top) + 1.0,
            sf.stock_min[2] - 1.0,
        );
        let mut met: Vec<Option<f64>> = vec![None; places.len()];
        for (body, placement) in self.cam_setup_bodies(setup)? {
            let Some(shape) = self.body_shape(body) else {
                continue;
            };
            if !placement.is_orthogonal() || !placement.is_finite() {
                return Err(UNREAD.to_owned());
            }
            let segments: Vec<([f64; 3], [f64; 3])> = places
                .iter()
                .map(|p| {
                    let at = |z: f64| to_body(&placement, sf.frame.to_model([p[0], p[1], z]));
                    (at(from_z), at(to_z))
                })
                .collect();
            for (segment, found) in segments.iter().zip(met.iter_mut()) {
                let crossings = match self.kernel().segment_crossings(shape, segment.0, segment.1) {
                    Ok(crossings) => crossings,
                    Err(KernelError::Unsupported(_)) => return Ok(None),
                    Err(_) => return Err(UNREAD.to_owned()),
                };
                if let Some((t, _)) = crossings.iter().find(|(_, enters)| *enters) {
                    let z = from_z + t * (to_z - from_z);
                    *found = Some(found.map_or(z, |f: f64| f.max(z)));
                }
            }
        }
        Ok(Some(met))
    }
}

/// A point of the design in the coordinates of a body `placement` places
/// (a rotation and a move: its inverse is its transpose).
fn to_body(placement: &Transform, p: [f64; 3]) -> [f64; 3] {
    let d = sub(p, placement.translation);
    let m = &placement.linear;
    std::array::from_fn(|c| (0..3).map(|r| m[r][c] * d[r]).sum::<f64>())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_whole_circle_is_a_hole() {
        let circle = Contour::circle([3.0, -2.0], 5.0);
        let (center, radius) = circle_of(&circle).unwrap();
        assert!(same_axis(center, [3.0, -2.0]) && (radius - 5.0).abs() < 1e-9);
        assert_eq!(circle_of(&Contour::rectangle([0.0; 2], [4.0; 2])), None);
        // Half a circle closed by a line.
        let half = Contour::closed(vec![
            mitcad_cam::geom::Vertex::new(5.0, 0.0, 1.0),
            mitcad_cam::geom::Vertex::line(-5.0, 0.0),
        ]);
        assert_eq!(circle_of(&half), None);
        let mut open = circle;
        open.closed = false;
        assert_eq!(circle_of(&open), None);
    }
}
