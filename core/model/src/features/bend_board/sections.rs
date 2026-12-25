// SPDX-License-Identifier: MIT
//! Wood at a hinge: its section in the hinge's plane, turned about the
//! pivot to where the bend stretches it ([`turned`]), which is how a Bend
//! Board fills the wedge under a kerf and how a change that was made to the
//! flat board across the hinge changes that wedge ([`Fold`]).

use super::super::EvalContext;
use super::super::face_refs::kernel_error;
use super::hinges::{Fixed, Hinge, Row};
use super::pairs::{BoardPair, common, either_way, face_names, volume, wood};
use super::{MARGIN, patch_name, split_region};
use crate::ids::FeatureUid;
use crate::kernel::{Axis, BoundingBox, FaceRevolveSpec, Kernel, KernelError, ToolInput};
use crate::profile::SketchFrame;
use crate::topo::FaceName;
use crate::transform::{PrimitiveShape, PrimitiveSpec, Transform};

/// How far off a hinge's plane a face that lies in it can be measured (mm).
const IN_PLANE: f64 = 1e-5;
/// How far past the pivot line a face can go and still be turned about it
/// (mm): the kernel's own tolerance.
const PAST_PIVOT: f64 = 1e-6;
/// Wood that reaches less than this past a hinge's plane only touches it
/// (mm).
const TOUCHES: f64 = 1e-3;
/// From where to where beside a hinge's plane a piece's own wood is looked
/// for (mm); by the first of them the place looked at also keeps off the
/// board's far face, which other legs can touch.
const BESIDE: [f64; 2] = [0.01, 0.1];

/// The planar `face` of `segment`, wood on the side of a hinge that stays,
/// turned about the pivot line by `turn` towards the side that moves, and
/// placed with the staying side's motion `place`. `kerf_cuts` is the name of
/// the hinge's Kerf Cuts, for the message.
pub(super) fn turned<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    (segment, face): (&K::Shape, &FaceName),
    pivot: [f64; 3],
    axis: [f64; 3],
    turn: f64,
    place: &Transform,
    kerf_cuts: &str,
) -> Result<K::Shape, String> {
    let sector = ctx
        .kernel
        .revolve_face(&FaceRevolveSpec {
            feature: ctx.uid,
            body: segment,
            face,
            key: face,
            axis: Axis {
                origin: pivot,
                direction: axis.map(|c| c * turn.signum()),
            },
            angle1: turn.abs(),
            angle2: None,
            target: None,
        })
        // (Wood added in a kerf reaches past the pivot line.)
        .map_err(|error| cannot_be_turned(kerf_cuts, &kernel_error(error)))?;
    ctx.kernel
        .move_shape(&sector, place, None)
        .map_err(kernel_error)
}

fn cannot_be_turned(kerf_cuts: &str, why: &str) -> String {
    format!("the wood under {kerf_cuts}'s kerfs cannot be turned: {why}")
}

/// The turn of the wedge at `hinge` from its side that stays, and the
/// segment on that side: `k` or the one after it.
pub(super) fn turn_from(hinge: &Hinge, k: usize, fixed: Fixed) -> (f64, usize) {
    match fixed {
        Fixed::FromEnd => (hinge.turn, k),
        Fixed::OtherEnd => (-hinge.turn, k + 1),
    }
}

/// The axes of the model.
const MODEL: SketchFrame = SketchFrame {
    origin: [0.0; 3],
    x_axis: [1.0, 0.0, 0.0],
    y_axis: [0.0, 1.0, 0.0],
};

/// A hinge of a row where the board is bent. Its own frame has the pivot
/// for its origin, x along the row, y into the board and z along the pivot
/// line, so that a box measured in it is one along the board, wherever that
/// lies.
pub(super) struct Fold {
    /// From the flat board to the hinge's frame.
    into: Transform,
    /// From the hinge's frame, the board flat, to the bent board, with the
    /// side that stays.
    place: Transform,
    turn: f64,
    /// Which way along y the bend stretches the wood (1 or -1): away from
    /// the kerf.
    outwards: f64,
    /// The name of the hinge's Kerf Cuts, for messages.
    kerf_cuts: String,
}

impl Fold {
    /// The hinge `k` of the pair; None where the board stays flat.
    pub fn of<K: Kernel>(
        ctx: &EvalContext<'_, K>,
        pair: &BoardPair<K::Shape>,
        k: usize,
    ) -> Option<Self> {
        let hinge = &pair.row.hinges[k];
        let (turn, still) = turn_from(hinge, k, pair.fixed);
        let place = &pair.transforms[still];
        let name = ctx.feature_name(hinge.kerf_cuts);
        (turn != 0.0).then(|| Self::new(&pair.row, k, turn, place, name))
    }

    /// The hinge `k` of the row, about which the wedge turns by `turn` from
    /// the side that stays, moved by `still` ([`turn_from`]).
    pub fn new(row: &Row, k: usize, turn: f64, still: &Transform, kerf_cuts: String) -> Self {
        let into = into_hinge(row, k);
        let out = into.inverse_rigid().expect("a hinge's frame is rigid");
        Self {
            into,
            place: still.after(&out),
            turn,
            // A hinge that turns the leg after it from x to y opens on -y.
            outwards: -row.hinges[k].turn.signum(),
            kerf_cuts,
        }
    }

    /// The names of each face of `segment`, wood of the flat board, that
    /// lies on the kerf's side of the pivot, where the bend closes on the
    /// wood and stretches none. None are known from a kernel that does not
    /// measure faces.
    pub fn closing<K: Kernel>(
        &self,
        kernel: &K,
        segment: &K::Shape,
    ) -> Result<Vec<Vec<FaceName>>, String> {
        let here = kernel
            .move_shape(segment, &self.into, None)
            .map_err(kernel_error)?;
        let mut faces = measured_faces(kernel, &here)?.unwrap_or_default();
        faces.retain(|(_, bounds)| self.reach(bounds)[1] <= PAST_PIVOT);
        Ok(faces.into_iter().map(|(names, _)| names).collect())
    }

    /// From where to where `bounds` (in the hinge's frame) reach outwards
    /// from the pivot.
    fn reach(&self, bounds: &BoundingBox) -> [f64; 2] {
        let ends = [bounds.min[1], bounds.max[1]].map(|y| y * self.outwards);
        [ends[0].min(ends[1]), ends[0].max(ends[1])]
    }

    /// Where `solids` end at the hinge's plane, beyond the pivot: those
    /// sections turned to the wedge on the bent board. The solids lie on one
    /// side of the plane; `to_flat` takes them to the flat board. A kernel
    /// that does not measure faces finds none.
    pub fn sections<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        solids: &[K::Shape],
        to_flat: &Transform,
    ) -> Result<Vec<K::Shape>, String> {
        let kernel = ctx.kernel;
        let to_hinge = self.into.after(to_flat);
        let mut sectors = Vec::new();
        for solid in solids {
            let here = kernel
                .move_shape(solid, &to_hinge, None)
                .map_err(kernel_error)?;
            let Some(faces) = self.in_plane(kernel, &here)? else {
                continue;
            };
            // Wood on the kerf's side of the pivot is not stretched: the two
            // sides close on it.
            let beyond = if faces.iter().any(|(_, from)| *from < -PAST_PIVOT) {
                let bounds = tight_box(kernel, &here)?;
                let half = self.beyond_pivot(ctx, &bounds)?;
                let mut parts = Vec::new();
                for part in common(kernel, &here, &half)? {
                    let faces = self.in_plane(kernel, &part)?.unwrap_or_default();
                    parts.push((part, faces));
                }
                parts
            } else {
                vec![(here, faces)]
            };
            for (part, faces) in &beyond {
                for (names, _) in faces {
                    let face = self.reference(kernel, part, names)?;
                    sectors.push(turned(
                        ctx,
                        (part, &face),
                        [0.0; 3],
                        [0.0, 0.0, 1.0],
                        self.turn,
                        &self.place,
                        &self.kerf_cuts,
                    )?);
                }
            }
        }
        Ok(sectors)
    }

    /// The shape's faces in the hinge's plane that reach beyond the pivot,
    /// each by its names, with where it begins outwards from the pivot. None
    /// when it does not come to the plane.
    #[allow(clippy::type_complexity)]
    fn in_plane<K: Kernel>(
        &self,
        kernel: &K,
        shape: &K::Shape,
    ) -> Result<Option<Vec<(Vec<FaceName>, f64)>>, String> {
        let enclosing = match kernel.enclosing_box(shape) {
            Ok(Some(bounds)) => bounds,
            Ok(None) | Err(KernelError::Unsupported(_)) => return Ok(None),
            Err(error) => return Err(kernel_error(error)),
        };
        if enclosing.min[0] > IN_PLANE || enclosing.max[0] < -IN_PLANE {
            return Ok(None);
        }
        let Some(faces) = measured_faces(kernel, shape)? else {
            return Ok(None);
        };
        let mut found = Vec::new();
        for (names, bounds) in faces {
            if bounds.min[0] < -IN_PLANE || bounds.max[0] > IN_PLANE {
                continue;
            }
            let [from, to] = self.reach(&bounds);
            if to > PAST_PIVOT {
                found.push((names, from));
            }
        }
        Ok(Some(found))
    }

    /// A box over all of `bounds` (in the hinge's frame) that lies beyond
    /// the pivot.
    fn beyond_pivot<K: Kernel>(
        &self,
        ctx: &EvalContext<'_, K>,
        bounds: &BoundingBox,
    ) -> Result<K::Shape, String> {
        let far = (bounds.min[1] * self.outwards).max(bounds.max[1] * self.outwards) + MARGIN;
        let y = if self.outwards > 0.0 { 0.0 } else { -far };
        let from = [bounds.min[0] - MARGIN, y, bounds.min[2] - MARGIN];
        ctx.kernel
            .primitive(&PrimitiveSpec {
                feature: ctx.uid,
                frame: SketchFrame {
                    origin: from,
                    ..MODEL
                },
                shape: PrimitiveShape::Box {
                    length: bounds.max[0] + MARGIN - from[0],
                    width: far,
                    height: bounds.max[2] + MARGIN - from[2],
                },
            })
            .map_err(kernel_error)
    }

    /// The one of a face's names that finds it alone.
    fn reference<K: Kernel>(
        &self,
        kernel: &K,
        shape: &K::Shape,
        names: &[FaceName],
    ) -> Result<FaceName, String> {
        for name in names {
            if kernel.count_faces(shape, name).map_err(kernel_error)? == 1 {
                return Ok(name.clone());
            }
        }
        Err(cannot_be_turned(
            &self.kerf_cuts,
            "a face of its section has no name of its own",
        ))
    }
}

/// The shape's faces by their names, each with its box; without those that
/// have no geometry. None from a kernel that does not measure faces.
#[allow(clippy::type_complexity)]
fn measured_faces<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
) -> Result<Option<Vec<(Vec<FaceName>, BoundingBox)>>, String> {
    let names = face_names(kernel, shape)?;
    let all: Vec<usize> = (0..names.len()).collect();
    let boxes = match kernel.face_bounding_boxes(shape, &all) {
        Ok(boxes) => boxes,
        Err(KernelError::Unsupported(_)) => return Ok(None),
        Err(error) => return Err(kernel_error(error)),
    };
    let faces = names.into_iter().zip(boxes);
    Ok(Some(
        faces
            .filter_map(|(names, bounds)| Some((names, bounds?)))
            .collect(),
    ))
}

/// From the flat board to the frame of hinge `k` ([`Fold`]).
fn into_hinge(row: &Row, k: usize) -> Transform {
    let own = SketchFrame {
        origin: row.hinges[k].pivot,
        ..row.frame
    };
    Transform::between_frames(&own, &MODEL)
}

fn tight_box<K: Kernel>(kernel: &K, shape: &K::Shape) -> Result<BoundingBox, String> {
    kernel
        .bounding_box(shape)
        .map_err(kernel_error)?
        .ok_or_else(|| "a part of the board is empty".to_owned())
}

/// Where `shape`, wood of the flat board, lies about hinge `k`: how far it
/// reaches before the hinge's plane and past it (0 where it only touches
/// it).
pub(super) fn beside<K: Kernel>(
    kernel: &K,
    row: &Row,
    k: usize,
    shape: &K::Shape,
) -> Result<([f64; 2], BoundingBox), String> {
    let here = kernel
        .move_shape(shape, &into_hinge(row, k), None)
        .map_err(kernel_error)?;
    let bounds = tight_box(kernel, &here)?;
    Ok((reaches(&bounds), bounds))
}

/// How far a box in a hinge's frame reaches before its plane and past it (0
/// where it only touches it).
fn reaches(bounds: &BoundingBox) -> [f64; 2] {
    [-bounds.min[0], bounds.max[0]].map(|d| if d > TOUCHES { d } else { 0.0 })
}

/// Whether a `piece` of the board, split at hinge `k`, has wood before the
/// hinge's plane and past it, anywhere. None from a kernel without boxes.
pub(super) fn either_side<K: Kernel>(
    kernel: &K,
    row: &Row,
    k: usize,
    piece: &K::Shape,
) -> Result<Option<[bool; 2]>, String> {
    let here = kernel
        .move_shape(piece, &into_hinge(row, k), None)
        .map_err(kernel_error)?;
    match kernel.bounding_box(&here) {
        Ok(Some(bounds)) => Ok(Some(reaches(&bounds).map(|d| d > 0.0))),
        Ok(None) | Err(KernelError::Unsupported(_)) => Ok(None),
        Err(error) => Err(kernel_error(error)),
    }
}

/// Whether a `piece` of the board has wood under the kerf of hinge `k` right
/// before the hinge's plane and right past it: where the kerf runs over
/// wood, `under` it along the row's y from the pivot. That is the wood a
/// hinge divides; what one leg holds over the plane in the kerf's mouth or
/// above it goes with that leg. None from a kernel that does not measure.
pub(super) fn wood_beside<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    row: &Row,
    k: usize,
    under: [f64; 2],
    piece: &K::Shape,
) -> Result<Option<[bool; 2]>, String> {
    let kernel = ctx.kernel;
    if volume(kernel, piece)?.is_none() {
        return Ok(None);
    }
    let here = kernel
        .move_shape(piece, &into_hinge(row, k), None)
        .map_err(kernel_error)?;
    let [from, to] = row.hinges[k].wood;
    let mut found = [false; 2];
    for (side, x) in [(0, -BESIDE[1]), (1, BESIDE[0])] {
        let slab = kernel
            .primitive(&PrimitiveSpec {
                feature: ctx.uid,
                frame: SketchFrame {
                    origin: [x, under[0] + BESIDE[0], from + BESIDE[0]],
                    ..MODEL
                },
                shape: PrimitiveShape::Box {
                    length: BESIDE[1] - BESIDE[0],
                    width: under[1] - under[0] - 2.0 * BESIDE[0],
                    height: to - from - 2.0 * BESIDE[0],
                },
            })
            .map_err(kernel_error)?;
        // The kernel can fail to cut the slab by a piece that the split only
        // slit, and still tell it the other way round.
        let wood = either_way(
            |turned| {
                let (a, b) = if turned {
                    (&here, &slab)
                } else {
                    (&slab, &here)
                };
                common(kernel, a, b)
            },
            |_| Ok(true),
        )?;
        found[side] = !wood.is_empty();
    }
    Ok(Some(found))
}

/// `solids`, wood of the flat board, split in the plane of hinge `k` where
/// they lie on both sides of it. The rectangle they are split with is a Bend
/// Board's at that hinge by its name, but as large as each of them needs.
pub(super) fn split_at<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    pair: &BoardPair<K::Shape>,
    k: usize,
    solids: Vec<K::Shape>,
) -> Result<Vec<K::Shape>, String> {
    let mut parts = Vec::with_capacity(solids.len());
    for solid in solids {
        let (reach, bounds) = beside(ctx.kernel, &pair.row, k, &solid)?;
        if reach.contains(&0.0) {
            parts.push(solid);
            continue;
        }
        let row = &pair.row;
        let frame = SketchFrame {
            origin: row.hinges[k].pivot,
            x_axis: row.frame.y_axis,
            y_axis: row.axis,
        };
        let region = split_region(
            k,
            [bounds.min[1] - MARGIN, bounds.min[2] - MARGIN],
            [bounds.max[1] + MARGIN, bounds.max[2] + MARGIN],
        );
        let named_by: FeatureUid = pair.bend_board;
        let patch = ctx
            .kernel
            .patch_regions(named_by, &frame, std::slice::from_ref(&region))
            .map_err(kernel_error)?
            .into_iter()
            .next()
            .ok_or("the split at a hinge could not be made")?;
        let tool = ToolInput::Face {
            shape: &patch,
            face: &patch_name(named_by, &region),
        };
        // (Wood on both sides of the plane is always divided by it.)
        let pieces = ctx
            .kernel
            .split_body(ctx.uid, &solid, &tool, false)
            .map_err(kernel_error)?;
        parts.extend(wood(ctx.kernel, pieces)?);
    }
    Ok(parts)
}
