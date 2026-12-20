// SPDX-License-Identifier: MIT
//! The straight edge an auxiliary view is taken square to (mitcad#5184):
//! picked on its parent as a dimension's edge is (a model edge as
//! `drawing_pick` answers it, or a sheet point where the parent's straight
//! edge nearest it is found), and seen there as a line of some length. An
//! edge the parent sees end on (a point), a curved edge and a point of an
//! edge are refused in words: one line on the parent and the parent's
//! direction of sight fix the plane the auxiliary view looks square to.

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{Seen, Want};
use mitcad_model_drawing::def::Drawing;

use super::super::ApiError;
use super::super::prelude::*;
use super::{DrawingAnnotationsLocal, PickInput, free_form};

/// Why a pick gives an auxiliary view no direction: what a person reads.
pub(crate) const NOT_STRAIGHT: &str = "an auxiliary view is taken square to a straight edge of its parent: what was picked is no \
     straight line there";

/// How short a line seen on the parent is a point, view mm.
const POINT: f64 = 1e-6;

/// The straight edge picked on an auxiliary view's parent: its two ends in
/// the parent's view coordinates and the model point of its middle (the
/// drawing's coordinates), where the viewing arrow points.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct AuxiliaryEdge {
    pub(crate) line: [P2; 2],
    pub(crate) at: Vec3,
}

/// The straight edge `edge` names on the view `parent` of a drawing's
/// sheet `si`, as that view draws it now; why not, in words.
pub(crate) fn auxiliary_edge<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    parent: u32,
    edge: &PickInput,
) -> Result<AuxiliaryEdge, ApiError> {
    let evaluated = doc.evaluate_views(drawing, si);
    let view = doc
        .view_at(drawing, si, &evaluated, parent)
        .map_err(ApiError)?;
    let pick = match edge {
        PickInput::Pick(pick) => pick.clone(),
        PickInput::Drawn(_) => return Err(ApiError(NOT_STRAIGHT.to_owned())),
        PickInput::Point(at) => {
            doc.pick_at(&view, *at, Want::Line)
                .ok_or_else(|| ApiError(NOT_STRAIGHT.to_owned()))?
                .pick
        }
    };
    // A whole straight edge: no point of it, no face, no curve.
    if pick.edge.is_none()
        || pick.point.is_some()
        || pick.face.is_some()
        || pick.outline.is_some()
        || pick.drawn.is_some()
        || free_form(doc, &view, &pick)
    {
        return Err(ApiError(NOT_STRAIGHT.to_owned()));
    }
    let found = doc.resolve_found(&view, &pick).map_err(ApiError)?;
    match found.seen {
        Seen::Line(a, b) if (b[0] - a[0]).hypot(b[1] - a[1]) > POINT => Ok(AuxiliaryEdge {
            line: [a, b],
            at: found.at,
        }),
        _ => Err(ApiError(NOT_STRAIGHT.to_owned())),
    }
}
