// SPDX-License-Identifier: MIT
//! Keep pieces (mitcad#3208, GitHub mitcad/Mitcad#907): Split Body's
//! Separate Pieces mode. A body whose solids and sheets already lie apart
//! (an imported STEP part with a reference sheet beside its solid, a body
//! of several solids) keeps only the pieces picked, without a splitting
//! tool. Each pick is a face: it keeps the whole piece the face is on (the
//! solid it bounds, or the connected sheet it belongs to), found again by
//! its name at every evaluation. The body keeps its id, its name and its
//! appearance; the kept pieces stay where they are with their faces' names
//! (a later feature's references to them still resolve), and the others
//! are gone from this point of the timeline on. The pieces are the
//! kernel's ([`Kernel::connected_pieces`]): each solid, each group of faces
//! outside solids joined through shared edges; loose edges and vertices
//! are no piece and are not kept.
//!
//! A pick whose face is gone (an earlier change took it away) warns which
//! pick it is and keeps the others; when none is left the feature fails.
//! Every evaluation lists the pieces for the panel's dots
//! ([`PieceChoice`]: a point of each, a face of it, the picks that keep
//! it), also when it kept none.

use std::marker::PhantomData;

use serde::{Deserialize, Serialize};

use super::face_refs::{add_faces, check_faces, kernel_error};
use super::mapping::map_params;
use super::split_body::{KeepPiece, PieceChoice, inside_point};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References,
};
use crate::datum::Vec3;
use crate::exchange::BodyKind;
use crate::ids::BodyUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::topo::FaceName;

/// Has no values; `P` only matches the other feature types.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeepPiecesDef<P = ParamId> {
    /// The body whose pieces are kept; it keeps its id.
    pub body: BodyUid,
    /// A face of each piece to keep (the picks, in the order they were
    /// made): the whole solid or sheet the face is on is kept.
    pub faces: Vec<FaceName>,
    #[serde(skip)]
    pub values: PhantomData<P>,
}

impl<P> KeepPiecesDef<P> {
    pub const TYPE: &'static str = "keep_pieces";
    pub const BASE_NAME: &'static str = "KeepPieces";

    pub fn new(body: BodyUid, faces: Vec<FaceName>) -> Self {
        Self {
            body,
            faces,
            values: PhantomData,
        }
    }

    map_params! {
        KeepPiecesDef {
            body: copy,
            faces: clone,
            values: phantom,
        }
    }
}

impl FeatureInfo for KeepPiecesDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(&mut references, &self.faces);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, &self.faces, "pieces to keep")
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body]).making_own_bodies()
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for KeepPiecesDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let shape = ctx.surface_body(self.body)?;
        let pieces = ctx.kernel.connected_pieces(&shape).map_err(kernel_error)?;
        if pieces.is_empty() {
            return Err("the body has no solid or sheet to keep".to_owned());
        }
        // Each pick's piece, found again by its face (renamed faces by the
        // usual rules); a pick whose face is gone says which pick it is.
        let mut picked: Vec<Vec<usize>> = vec![Vec::new(); pieces.len()];
        let mut lost = Vec::new();
        for (i, face) in self.faces.iter().enumerate() {
            let name = match ctx.face_on(self.body, &shape, face) {
                Ok(name) => name,
                Err(why) => {
                    lost.push(format!("pick {}: {why}", i + 1));
                    continue;
                }
            };
            let on = pieces
                .iter()
                .position(|piece| ctx.kernel.count_faces(piece, &name).unwrap_or(0) > 0);
            match on {
                Some(k) => picked[k].push(i),
                None => lost.push(format!(
                    "pick {}: its face lies on no solid or sheet of the body",
                    i + 1
                )),
            }
        }
        ctx.piece_choices = choices(ctx.kernel, self.body, &pieces, &picked);
        let kept: Vec<usize> = (0..pieces.len())
            .filter(|k| !picked[*k].is_empty())
            .collect();
        if kept.is_empty() {
            return Err(format!(
                "none of the pieces to keep is found any more ({}): pick the pieces to keep again",
                lost.join("; ")
            ));
        }
        for reason in lost {
            ctx.warn(format!(
                "a piece to keep is no longer found ({reason}): the other pieces are kept; pick \
                 that piece again"
            ));
        }
        if pieces.len() == 1 {
            ctx.warn("the body is a single piece: there is nothing to take away");
        }
        let result = if kept.len() == pieces.len() {
            // Every piece kept: the body as it was.
            shape
        } else if let [one] = kept.as_slice() {
            pieces[*one].clone()
        } else {
            let chosen: Vec<K::Shape> = kept.iter().map(|k| pieces[*k].clone()).collect();
            ctx.kernel.compound(&chosen).map_err(kernel_error)?
        };
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, result)],
            ..FeatureOutput::default()
        })
    }
}

/// The pieces for the panel's dots: a point of each (inside a solid, the
/// centre of a sheet), its first named face (what a click on its dot
/// picks) and the picks that keep it. A piece without a named face or a
/// point is not listed.
fn choices<K: Kernel>(
    kernel: &K,
    body: BodyUid,
    pieces: &[K::Shape],
    picked: &[Vec<usize>],
) -> Vec<PieceChoice> {
    let mut choices = Vec::with_capacity(pieces.len());
    for (piece, picks) in pieces.iter().zip(picked) {
        let Some(face) = kernel
            .faces(piece)
            .ok()
            .and_then(|faces| faces.into_iter().find_map(|f| f.names.into_iter().next()))
            .and_then(|name| name.parse::<FaceName>().ok())
        else {
            continue;
        };
        let centre = kernel.mass_properties(piece).ok().map(|m| m.center);
        let solid = matches!(kernel.body_kind(piece), Ok(BodyKind::Solid));
        let inside = if solid {
            inside_point(kernel, piece, centre)
        } else {
            None
        };
        let Some(point) = inside.or(centre).or_else(|| box_centre(kernel, piece)) else {
            continue;
        };
        choices.push(PieceChoice {
            body,
            point,
            keep: KeepPiece::Point(point),
            kept: !picks.is_empty(),
            face: Some(face),
            picks: picks.clone(),
        });
    }
    choices
}

/// The middle of the piece's box.
fn box_centre<K: Kernel>(kernel: &K, piece: &K::Shape) -> Option<Vec3> {
    let b = kernel.bounding_box(piece).ok().flatten()?;
    Some(std::array::from_fn(|i| (b.min[i] + b.max[i]) / 2.0))
}
