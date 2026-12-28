// SPDX-License-Identifier: MIT
//! Rooms cut in boxes ([`MockKernel::box_rooms`], mitcad#7514): a shape
//! stays a box by its bounds, with the boxes cut out of it beside, and
//! falls into the boxes left where a room reaches across it. Enough for a
//! cabinet: a box with a room between each two uprights, its uprights loose
//! once the top and the bottom are cut off.

use std::sync::PoisonError;

use mitcad_model_base::ids::FeatureUid;
use mitcad_model_base::kernel::{BooleanOp, BooleanOutput, BooleanPiece, BoundingBox, Plane};
use mitcad_model_base::topo::FaceName;

use crate::{MockKernel, MockShape, box_boolean, box_side, plain_face, plain_role};

const EPS: f64 = 1e-9;

/// A box cut out of a shape, and the feature its faces are named after.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Room {
    feature: FeatureUid,
    bounds: BoundingBox,
}

/// The boxes `rooms` leave of `bounds` where they reach across it, the low
/// side of a room before its high side.
fn left_of(bounds: BoundingBox, rooms: &[Room]) -> Vec<BoundingBox> {
    for Room { bounds: room, .. } in rooms {
        let meets =
            (0..3).all(|k| bounds.max[k].min(room.max[k]) - bounds.min[k].max(room.min[k]) > EPS);
        if !meets {
            continue;
        }
        let short: Vec<usize> = (0..3)
            .filter(|k| room.min[*k] > bounds.min[*k] + EPS || room.max[*k] < bounds.max[*k] - EPS)
            .collect();
        match short[..] {
            [] => return Vec::new(),
            [k] => {
                let mut left = Vec::new();
                if room.min[k] > bounds.min[k] + EPS {
                    let mut low = bounds;
                    low.max[k] = room.min[k];
                    left.extend(left_of(low, rooms));
                }
                if room.max[k] < bounds.max[k] - EPS {
                    let mut high = bounds;
                    high.min[k] = room.max[k];
                    left.extend(left_of(high, rooms));
                }
                return left;
            }
            _ => {}
        }
    }
    vec![bounds]
}

impl MockKernel {
    fn rooms_of(&self, shape: &MockShape) -> Vec<Room> {
        self.rooms
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&shape.history)
            .cloned()
            .unwrap_or_default()
    }

    /// [`box_boolean`] on each part of each target, with the rooms: a cut
    /// that leaves a part's bounds makes one, and the parts fall into the
    /// boxes their rooms leave.
    pub(crate) fn boolean_with_rooms(
        &self,
        op: BooleanOp,
        targets: &[&MockShape],
        tool: &MockShape,
        lost: &[FaceName],
    ) -> BooleanOutput<MockShape> {
        let mut pieces = Vec::new();
        let mut touched = Vec::with_capacity(targets.len());
        for (i, target) in targets.iter().enumerate() {
            let parts: Vec<&MockShape> = if target.parts.is_empty() {
                vec![target]
            } else {
                target.parts.iter().collect()
            };
            let mut cut = box_boolean(op, &parts, tool, lost);
            let reached = cut.touched.contains(&true);
            touched.push(reached);
            if !reached {
                continue;
            }
            for (k, part) in parts.iter().enumerate() {
                if !cut.touched[k] {
                    if op == BooleanOp::Cut {
                        pieces.push(BooleanPiece {
                            shape: (*part).clone(),
                            sources: vec![i],
                        });
                    }
                    continue;
                }
                let Some(at) = cut.pieces.iter().position(|p| p.sources == [k]) else {
                    continue;
                };
                let shape = cut.pieces.remove(at).shape;
                let mut rooms = self.rooms_of(part);
                if op == BooleanOp::Cut
                    && shape.bounds == part.bounds
                    && let (Some(face), Some(bounds)) = (tool.faces.first(), tool.bounds)
                {
                    rooms.push(Room {
                        feature: face.feature,
                        bounds,
                    });
                }
                let boxes = shape
                    .bounds
                    .map_or_else(Vec::new, |bounds| left_of(bounds, &rooms));
                let several = boxes.len() > 1;
                for (n, bounds) in boxes.into_iter().enumerate() {
                    let mut piece = shape.clone();
                    piece.bounds = Some(bounds);
                    if several {
                        piece.history.push_str(&format!("#{n}"));
                    }
                    self.rooms
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(piece.history.clone(), rooms.clone());
                    pieces.push(BooleanPiece {
                        shape: piece,
                        sources: vec![i],
                    });
                }
            }
        }
        BooleanOutput { pieces, touched }
    }

    /// The room of `shape` that `face` is a side of, no larger than the
    /// shape, and the side's plane, its normal into the room; None for
    /// another face.
    pub(crate) fn room_side(
        &self,
        shape: &MockShape,
        face: &FaceName,
    ) -> Option<(BoundingBox, Plane)> {
        if !self.box_rooms.get() {
            return None;
        }
        let bounds = shape.bounds?;
        let (axis, high) = box_side(plain_role(face))?;
        let feature = plain_face(face).feature;
        let room = self
            .rooms_of(shape)
            .into_iter()
            .find(|room| room.feature == feature)?
            .bounds;
        let within = BoundingBox {
            min: std::array::from_fn(|k| room.min[k].max(bounds.min[k])),
            max: std::array::from_fn(|k| room.max[k].min(bounds.max[k])),
        };
        let mut origin: [f64; 3] = std::array::from_fn(|k| (within.min[k] + within.max[k]) / 2.0);
        origin[axis] = if high { room.max[axis] } else { room.min[axis] };
        let mut normal = [0.0; 3];
        normal[axis] = if high { -1.0 } else { 1.0 };
        Some((within, Plane { origin, normal }))
    }
}
