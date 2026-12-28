// SPDX-License-Identifier: MIT
//! A local section's depth measured to the model (mitcad#3854, GitHub
//! #1278; reference/drawing-views.md, "A local section's depth picked on a view across
//! it"): an edge, an axis or a hole's centre picked on another view of the
//! same base view that looks across the local section's view. The pick is
//! kept as model topology ([`LocalDepthRef`]); whenever the views are
//! worked out it is found again and the plane of the cut put through it,
//! square to the view ([`LocalCut::level`]), so that a change of the model
//! moves the cut with it. A pick that cannot be found again is said on the
//! view, which then cuts at the local section's own depth.

use serde::Deserialize;

use super::ApiError;
use super::drawing_annotations::{DrawingAnnotationsOps, PickInput, placed_curve};
use super::drawing_flat::DrawingFlatOps;
use super::drawings::{DrawingsOps, Shown};
use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry, Vec3};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::annotate::{PickPoint, ViewPick, Want};
use mitcad_model_drawing::def::{Drawing, DrawingSheet, DrawingView, LocalDepthRef, ViewKind};
use mitcad_model_drawing::{LocalCut, P2};
use mitcad_vec3::{dot, unit};

/// How far apart along the view's direction the points of an edge picked
/// whole may lie and still give one depth, mm.
const ACROSS: f64 = 1e-4;
/// How far from square to the view's direction (the sine of the angle) a
/// round face's axis may lie and still give one depth.
const SQUARE: f64 = 1e-6;

/// A local section's depth reference as a command gives it (mitcad#3854):
/// the view it is picked on and the pick there, as the `drawing_pick` query
/// lists one, or a sheet point on that view where the nearest pick is
/// found.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct LocalDepthInput {
    view: u32,
    #[serde(default)]
    pick: Option<ViewPick>,
    #[serde(default)]
    at: Option<P2>,
}

/// Why a local section's depth reference gives no depth: refused in words
/// when it is given, said on the view when it is lost later.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum DepthFault {
    /// The view it is picked on is not on the sheet.
    ViewGone,
    /// That view is the local section's own.
    SameView,
    /// That view does not come from the local section's base view.
    OtherSubject,
    /// That view does not look across the local section's view.
    NotAcross,
    /// Its body is not among those the view shows.
    BodyGone,
    /// Its edge is gone from the body.
    EdgeGone,
    /// Its face is gone from the body.
    FaceGone,
    /// A straight edge whose points lie at different depths.
    EdgeAlong,
    /// A round face whose axis does not lie across the view.
    AxisAlong,
    /// Something other than an edge, an axis or a centre.
    Unsupported,
}

impl DepthFault {
    /// The words when the reference is given.
    pub(super) fn refusal(self) -> &'static str {
        match self {
            Self::ViewGone => {
                "there is no such view on the sheet to pick a local section's depth on"
            }
            Self::SameView => {
                "a local section's depth is picked on another view, one that looks across it"
            }
            Self::OtherSubject => {
                "a local section's depth is picked on a view that comes from the same base view \
                 as the local section's"
            }
            Self::NotAcross => {
                "a local section's depth is picked on a view that looks across the local \
                 section's view, as a view projected to its side does"
            }
            Self::BodyGone => "the view the depth is picked on does not show that body",
            Self::EdgeGone => "the edge picked for the depth is not on its body",
            Self::FaceGone => "the face picked for the depth is not on its body",
            Self::EdgeAlong => {
                "the edge picked for the depth runs toward the eye of the local section's view: \
                 pick an edge that lies across it, an axis or a hole's center"
            }
            Self::AxisAlong => {
                "the axis picked for the depth runs toward the eye of the local section's view: \
                 pick an axis that lies across it, an edge or a hole's center"
            }
            Self::Unsupported => {
                "a local section's depth is picked on an edge, an axis or a hole's center"
            }
        }
    }

    /// The words on the view when the reference is lost after it was
    /// given: the local section then cuts at its own depth.
    pub(super) fn lost(self) -> &'static str {
        match self {
            Self::ViewGone | Self::SameView => {
                "the view a local section's depth was picked on is gone: it cuts at its depth \
                 value"
            }
            Self::OtherSubject | Self::NotAcross => {
                "the view a local section's depth was picked on no longer looks across it: it \
                 cuts at its depth value"
            }
            Self::BodyGone => {
                "the body a local section's depth was picked on is not shown any more: it cuts \
                 at its depth value"
            }
            Self::EdgeGone | Self::FaceGone => {
                "the edge or axis a local section's depth was picked on is gone from the model: \
                 it cuts at its depth value"
            }
            Self::EdgeAlong | Self::AxisAlong => {
                "the edge or axis a local section's depth was picked on no longer lies across \
                 the view: it cuts at its depth value"
            }
            Self::Unsupported => {
                "a local section's depth was picked on something that gives no depth: it cuts at \
                 its depth value"
            }
        }
    }
}

/// The view whose local sections a view cuts: itself (a base or projected
/// view) or the one a detail (of a detail …) enlarges; None for the
/// others, which have none.
pub(super) fn local_owner(sheet: &DrawingSheet, id: u32) -> Option<&DrawingView> {
    let mut view = sheet.known_view(id)?;
    for _ in 0..=sheet.views.len() + sheet.elsewhere.len() {
        match view.kind {
            ViewKind::Detail { parent, .. } => view = sheet.known_view(parent)?,
            ViewKind::Base { .. } | ViewKind::Projected { .. } | ViewKind::Auxiliary { .. } => {
                return Some(view);
            }
            ViewKind::Section { .. } => return None,
        }
    }
    None
}

/// Whether the view `on` can give the depth of a local section of the
/// view `host` (mitcad#3854): another view of the drawing, of the same base
/// view or one that shows the same, looking across `host`'s direction; one
/// moved to another sheet gives it still (mitcad#6961).
fn compatible(sheet: &DrawingSheet, host: u32, on: u32) -> Result<Vec3, DepthFault> {
    if on == host {
        return Err(DepthFault::SameView);
    }
    if sheet.known_view(on).is_none() {
        return Err(DepthFault::ViewGone);
    }
    let host_eye = sheet.axes(host).map_err(|_| DepthFault::ViewGone)?.0;
    let on_eye = sheet.axes(on).map_err(|_| DepthFault::ViewGone)?.0;
    // One converted to a base view (mitcad#6966) shows what it showed.
    if !sheet.shows_the_same(on, host) {
        return Err(DepthFault::OtherSubject);
    }
    if dot(host_eye, on_eye).abs() > SQUARE {
        return Err(DepthFault::NotAcross);
    }
    Ok(host_eye)
}

/// Where a pick lies along `eye` (mitcad#3854), in the coordinates of the
/// bodies `shown` as they are placed: a point of an edge (its start, end,
/// or a straight edge's middle), a circle's or an arc's centre (the circle
/// picked whole or its centre), a straight edge whose points all lie at
/// one depth, or a cylinder's or a cone's axis lying across `eye`.
fn pick_level<K: Kernel>(
    doc: &Document<K>,
    shown: &[Shown],
    pick: &ViewPick,
    eye: Vec3,
) -> Result<f64, DepthFault> {
    if pick.drawn.is_some()
        || pick.on_face.is_some()
        || pick.on_cut.is_some()
        || pick.side.is_some()
        || pick.outline.is_some()
        || pick.extreme.is_some()
        || pick.bend.is_some()
    {
        return Err(DepthFault::Unsupported);
    }
    let s = shown
        .iter()
        .find(|s| s.body == pick.body && s.path.as_slice() == pick.path())
        .ok_or(DepthFault::BodyGone)?;
    let shape = doc.shown_shape(s).map_err(|_| DepthFault::BodyGone)?;
    if let Some(edge) = &pick.edge {
        let curve = doc
            .kernel()
            .edge_geometry(&shape, edge)
            .map_err(|_| DepthFault::EdgeGone)?;
        let level = |p: Vec3| dot(p, eye);
        return match (placed_curve(&curve, &s.transform), pick.point) {
            (CurveGeometry::Line { start, .. }, Some(PickPoint::Start))
            | (CurveGeometry::Circle { start, .. }, Some(PickPoint::Start))
            | (CurveGeometry::Other { start, .. }, Some(PickPoint::Start)) => Ok(level(start)),
            (CurveGeometry::Line { end, .. }, Some(PickPoint::End))
            | (CurveGeometry::Circle { end, .. }, Some(PickPoint::End))
            | (CurveGeometry::Other { end, .. }, Some(PickPoint::End)) => Ok(level(end)),
            (CurveGeometry::Line { start, end }, Some(PickPoint::Center)) => {
                Ok((level(start) + level(end)) / 2.0)
            }
            (CurveGeometry::Line { start, end }, None) => {
                let (a, b) = (level(start), level(end));
                if (a - b).abs() > ACROSS {
                    return Err(DepthFault::EdgeAlong);
                }
                Ok((a + b) / 2.0)
            }
            // A hole's centre: its rim picked whole or its centre.
            (CurveGeometry::Circle { center, .. }, Some(PickPoint::Center) | None) => {
                Ok(level(center))
            }
            (CurveGeometry::Other { .. }, Some(PickPoint::Center) | None) => {
                Err(DepthFault::Unsupported)
            }
            // Where a detail's circle cuts an edge (mitcad#4411) gives no
            // depth of its own.
            (_, Some(PickPoint::DetailStart | PickPoint::DetailEnd)) => {
                Err(DepthFault::Unsupported)
            }
        };
    }
    let face = pick.face.as_ref().ok_or(DepthFault::Unsupported)?;
    let surface = doc
        .kernel()
        .face_geometry(&shape, face)
        .map_err(|_| DepthFault::FaceGone)?;
    match surface {
        SurfaceGeometry::Cylinder { origin, axis, .. }
        | SurfaceGeometry::Cone { origin, axis, .. } => {
            let axis = unit(s.transform.apply_vector(axis)).ok_or(DepthFault::FaceGone)?;
            if dot(axis, eye).abs() > SQUARE {
                return Err(DepthFault::AxisAlong);
            }
            Ok(dot(s.transform.apply_point(origin), eye))
        }
        _ => Err(DepthFault::Unsupported),
    }
}

/// A local section's depth reference found again (mitcad#3854): its
/// plane's level along `host`'s direction, in the coordinates of the bodies
/// `shown` (those `host` shows, placed as it shows them).
pub(super) fn reference_level<K: Kernel>(
    doc: &Document<K>,
    sheet: &DrawingSheet,
    host: u32,
    shown: &[Shown],
    reference: &LocalDepthRef,
) -> Result<f64, DepthFault> {
    let eye = compatible(sheet, host, reference.view)?;
    pick_level(doc, shown, &reference.pick, eye)
}

/// The levels of the local sections `spec_local` stands for (those of the
/// view `id` of `sheet`, or of the view a detail enlarges) set by their
/// depth references (mitcad#3854), with the words for each reference lost.
pub(super) fn set_levels<K: Kernel>(
    doc: &Document<K>,
    sheet: &DrawingSheet,
    id: u32,
    shown: &[Shown],
    spec_local: &mut [LocalCut],
) -> Vec<String> {
    let mut lost = Vec::new();
    let Some(owner) = local_owner(sheet, id) else {
        return lost;
    };
    if owner.local_sections.len() != spec_local.len() {
        return lost;
    }
    for (local, cut) in owner.local_sections.iter().zip(spec_local) {
        let Some(reference) = &local.depth_from else {
            continue;
        };
        match reference_level(doc, sheet, owner.id, shown, reference) {
            Ok(level) => cut.level = Some(level),
            Err(fault) => {
                let words = fault.lost().to_owned();
                if !lost.contains(&words) {
                    lost.push(words);
                }
            }
        }
    }
    lost
}

/// A depth reference given to a local section of the view `host` of
/// sheet `si` (mitcad#3854), checked: its view one of the same base view
/// across `host`, its pick (or the one a click at `at` makes there, as a
/// dimension's click does) giving a depth now.
pub(super) fn depth_ref_of<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    host: u32,
    input: &LocalDepthInput,
) -> Result<LocalDepthRef, ApiError> {
    let sheet = drawing
        .sheets
        .get(si)
        .ok_or_else(|| ApiError("the view's sheet is gone".to_owned()))?;
    // Picked on the sheet itself.
    if sheet.view(input.view).is_none() {
        return Err(ApiError(DepthFault::ViewGone.refusal().to_owned()));
    }
    let eye = compatible(sheet, host, input.view).map_err(|f| ApiError(f.refusal().to_owned()))?;
    let evaluated = doc.evaluate_views(drawing, si);
    let view = doc
        .view_at(drawing, si, &evaluated, input.view)
        .map_err(|_| {
            ApiError(
                "the view the depth is picked on cannot be drawn, so nothing on it can be picked"
                    .to_owned(),
            )
        })?;
    let pick = match (&input.pick, input.at) {
        (Some(pick), None) => pick.clone(),
        (None, Some(at)) => doc
            .picks_of(&view, &[PickInput::Point(at)], Want::Any)
            .map_err(|_| {
                ApiError(
                    "nothing to pick there for a local section's depth: click an edge, an axis \
                     or a hole's center"
                        .to_owned(),
                )
            })?
            .0
            .into_iter()
            .next()
            .ok_or_else(|| ApiError(DepthFault::Unsupported.refusal().to_owned()))?,
        _ => {
            return Err(ApiError(
                "a local section's depth is given by a pick or by a point on the view, one of \
                 them"
                    .to_owned(),
            ));
        }
    };
    pick_level(doc, &view.shown, &pick, eye).map_err(|f| ApiError(f.refusal().to_owned()))?;
    Ok(LocalDepthRef {
        view: input.view,
        pick,
    })
}

#[cfg(test)]
mod tests {
    use super::DepthFault;

    #[test]
    fn every_fault_says_what_is_wrong_in_words() {
        let all = [
            DepthFault::ViewGone,
            DepthFault::SameView,
            DepthFault::OtherSubject,
            DepthFault::NotAcross,
            DepthFault::BodyGone,
            DepthFault::EdgeGone,
            DepthFault::FaceGone,
            DepthFault::EdgeAlong,
            DepthFault::AxisAlong,
            DepthFault::Unsupported,
        ];
        for fault in all {
            assert!(!fault.refusal().is_empty());
            assert!(fault.lost().ends_with("it cuts at its depth value"));
        }
    }
}
