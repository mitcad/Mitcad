// SPDX-License-Identifier: MIT
//! The side of a kept pair ([`super::pairs`]) that the changes made on its
//! other side are carried to: the board there, with the wood that went cut
//! out of it and the wood that came joined to it ([`Side`]).

use std::collections::BTreeSet;

use super::super::EvalContext;
use super::super::face_refs::kernel_error;
use super::pairs::{
    NOISE, either_way, face_names, intersection, one_shape, take, tolerance, volume, volume_of,
    wood,
};
use crate::ids::FeatureUid;
use crate::kernel::{BooleanOp, Kernel};
use crate::topo::{FaceName, RoleKey};

/// The side of a pair that changes are carried to. Its solids are each for
/// itself: a join gives back only those that the wood it joins reaches, and
/// between the changes the board can be in several.
pub(super) struct Side<S> {
    pub solids: Vec<S>,
    /// The volume it should have by the changes so far; None from a kernel
    /// that does not measure.
    expected: Option<f64>,
    /// The features that made the board's faces before.
    own: BTreeSet<FeatureUid>,
}

impl<S: Clone> Side<S> {
    pub fn new<K: Kernel<Shape = S>>(kernel: &K, board: &S) -> Result<Self, String> {
        let names = face_names(kernel, board)?;
        Ok(Self {
            solids: wood(kernel, [board.clone()])?,
            expected: volume(kernel, board)?,
            own: names.iter().flatten().map(|name| name.feature).collect(),
        })
    }

    /// Cuts the wood `gone` out of the board.
    pub fn cut<K: Kernel<Shape = S>>(
        &mut self,
        ctx: &mut EvalContext<'_, K>,
        gone: Vec<(usize, S)>,
    ) -> Result<(), String> {
        let kernel = ctx.kernel;
        let gone: Vec<S> = gone.into_iter().map(|(_, solid)| solid).collect();
        let tool = match &gone[..] {
            [] => return Ok(()),
            [one] => one.clone(),
            _ => ctx
                .unite(&gone.iter().collect::<Vec<_>>())
                .map_err(kernel_error)?,
        };
        // Two parts can have lost the same wood of the board.
        self.expected = self
            .expected
            .zip(volume(kernel, &tool)?)
            .map(|(expected, gone)| expected - gone);
        let board = one_shape(kernel, std::mem::take(&mut self.solids))?;
        let board = board.ok_or("there is nothing left of the board")?;
        let mut left = less_wood(ctx, &board, &tool)?;
        if named_twice(kernel, &left)? {
            // The wood gone has the names its faces had where it was, and
            // bares them where wood stays beside it, as the end of a wedge.
            // The kernel numbers the pieces of a face, but does not mind a
            // name that comes with such a number. Only then the names give
            // way, so that no other cut changes one.
            let held = names_of(kernel, std::slice::from_ref(&board))?;
            let brought = names_of(kernel, std::slice::from_ref(&tool))?;
            let taken = |name: &FaceName| {
                self.is_taken(&held, name)
                    || brought
                        .iter()
                        .any(|other| name != other && name.matches(other))
            };
            let tool = named_apart(ctx, tool, taken, "cut")?;
            left = less_wood(ctx, &board, &tool)?;
        }
        self.solids = left;
        Ok(())
    }

    /// Joins `lump` to the board; whether the two overlap.
    pub fn join<K: Kernel<Shape = S>>(
        &mut self,
        ctx: &mut EvalContext<'_, K>,
        lump: S,
    ) -> Result<bool, String> {
        let kernel = ctx.kernel;
        let board = self.solids.clone();
        let more = volume(kernel, &lump)?;
        let held = names_of(kernel, &self.solids)?;
        let lump = named_apart(ctx, lump, |name| self.is_taken(&held, name), "joined")?;
        let joined = ctx
            .boolean(
                BooleanOp::Join,
                &self.solids.iter().collect::<Vec<_>>(),
                &lump,
            )
            .map_err(kernel_error)?;
        let mut touched = joined.touched.iter();
        self.solids.retain(|_| touched.next() == Some(&false));
        self.solids.extend(wood(
            kernel,
            joined.pieces.into_iter().map(|piece| piece.shape),
        )?);
        // What they had in common the joined wood is less than the two.
        let two = volume_of(kernel, &board)?.zip(more);
        let is = volume_of(kernel, &self.solids)?;
        let missing = two.zip(is).map(|((board, more), is)| board + more - is);
        let twice = either_way(
            |turned| {
                let mut common = Vec::new();
                for solid in &board {
                    let (a, b) = if turned {
                        (&lump, solid)
                    } else {
                        (solid, &lump)
                    };
                    common.extend(intersection(kernel, a, b)?);
                }
                volume_of(kernel, &common)
            },
            |twice| {
                let off = twice.zip(missing).map(|(twice, is)| (twice - is).abs());
                Ok(off.is_none_or(|off| off <= tolerance(is.unwrap_or_default())))
            },
        )?;
        self.expected = self
            .expected
            .zip(more.zip(twice))
            .map(|(expected, (more, twice))| expected + more - twice);
        Ok(twice.is_some_and(|volume| volume > NOISE))
    }

    /// Whether a face of wood that comes to the board cannot have `name`
    /// there: it is one of those it `held` already or a piece of one, or the
    /// other way round. A name of a later feature than those that made the
    /// board's faces before can be on both, as a hole's through both.
    fn is_taken(&self, held: &[FaceName], name: &FaceName) -> bool {
        held.iter().any(|other| {
            (name.matches(other) || other.matches(name))
                && (name != other || self.own.contains(&name.feature))
        })
    }

    /// Joins the parts of one lump to the board; whether they overlap it or
    /// one another.
    pub fn join_parts<K: Kernel<Shape = S>>(
        &mut self,
        ctx: &mut EvalContext<'_, K>,
        parts: Vec<S>,
    ) -> Result<bool, String> {
        // At once where they only touch each other: a join with the whole
        // board costs far more than one of the parts.
        if parts.len() > 1 {
            let whole = ctx
                .unite(&parts.iter().collect::<Vec<_>>())
                .map_err(kernel_error)?;
            let volumes = volume_of(ctx.kernel, &parts)?.zip(volume(ctx.kernel, &whole)?);
            if volumes.is_none_or(|(parts, whole)| (parts - whole).abs() <= NOISE + 1e-9 * parts) {
                return self.join(ctx, whole);
            }
        }
        let mut overlaps = false;
        for part in parts {
            overlaps |= self.join(ctx, part)?;
        }
        Ok(overlaps)
    }

    /// Whether the board has the volume the changes leave it.
    pub fn balances<K: Kernel<Shape = S>>(&self, kernel: &K) -> Result<bool, String> {
        let is = volume_of(kernel, &self.solids)?;
        Ok(self
            .expected
            .zip(is)
            .is_none_or(|(expected, is)| (expected - is).abs() <= tolerance(expected)))
    }
}

/// The solids of `board` without the wood `tool`.
fn less_wood<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    board: &K::Shape,
    tool: &K::Shape,
) -> Result<Vec<K::Shape>, String> {
    let cut = ctx
        .boolean(BooleanOp::Cut, &[board], tool)
        .map_err(kernel_error)?;
    wood(ctx.kernel, cut.pieces.into_iter().map(|piece| piece.shape))
}

/// The names of the solids' faces.
fn names_of<K: Kernel>(kernel: &K, solids: &[K::Shape]) -> Result<Vec<FaceName>, String> {
    let mut names = Vec::new();
    for solid in solids {
        names.extend(face_names(kernel, solid)?.into_iter().flatten());
    }
    Ok(names)
}

/// Whether two faces of the solids have one name.
fn named_twice<K: Kernel>(kernel: &K, solids: &[K::Shape]) -> Result<bool, String> {
    let mut held = BTreeSet::new();
    let names = names_of(kernel, solids)?;
    Ok(!names.into_iter().all(|name| held.insert(name)))
}

/// Whether the parts of the board on one side of a pair, its `pieces` and
/// `wedges`, overlap there: together they have more wood than the `board`.
pub(super) fn overlap<K: Kernel>(
    kernel: &K,
    pieces: &[Vec<K::Shape>],
    wedges: &[Vec<K::Shape>],
    board: &K::Shape,
) -> Result<bool, String> {
    let mut parts = Some(0.0);
    for part in pieces.iter().chain(wedges) {
        let volume = volume_of(kernel, part)?;
        parts = parts.zip(volume).map(|(parts, volume)| parts + volume);
    }
    let board = volume(kernel, board)?;
    Ok(parts
        .zip(board)
        .is_some_and(|(parts, board)| parts - board > tolerance(board)))
}

/// Of the wood `gone`, each solid from the one of `parts` with its index,
/// what no other of the parts still has in the same place.
pub(super) fn held_by_no_other<K: Kernel>(
    kernel: &K,
    gone: Vec<(usize, K::Shape)>,
    parts: &[Vec<K::Shape>],
) -> Result<Vec<(usize, K::Shape)>, String> {
    let mut left = Vec::with_capacity(gone.len());
    for (from, solid) in gone {
        let mut solids = vec![solid];
        for (_, others) in parts.iter().enumerate().filter(|(k, _)| *k != from) {
            for other in others {
                take(kernel, &mut solids, other)?;
            }
        }
        left.extend(solids.into_iter().map(|solid| (from, solid)));
    }
    Ok(left)
}

/// `wood`, to be joined to the board or cut out of it, with none of its
/// faces by a name that is `taken`: where it is flush with the board, a face
/// of it has that face's name too, and what refers to the name means the
/// board. Such a name is left out beside another one of the face and wrapped
/// by `role` (`F9:joined(F1:side2#0)`) without.
fn named_apart<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    wood: K::Shape,
    taken: impl Fn(&FaceName) -> bool,
    role: &str,
) -> Result<K::Shape, String> {
    let mut renames = Vec::new();
    for names in face_names(ctx.kernel, &wood)? {
        let (taken, free): (Vec<FaceName>, Vec<FaceName>) = names.into_iter().partition(&taken);
        for name in taken {
            let other = free.first().cloned().unwrap_or_else(|| {
                let key = RoleKey::Face(Box::new(name.clone()));
                FaceName::new(ctx.uid, role, Some(key))
            });
            renames.push((name, other));
        }
    }
    if renames.is_empty() {
        return Ok(wood);
    }
    ctx.kernel
        .rename_faces(&wood, "", &renames)
        .map_err(kernel_error)
}
