// SPDX-License-Identifier: MIT
//! Leaders and offsets between a sheet's views (mitcad#5816;
//! `reference/drawing-annotations.md` "Leaders and offsets between a
//! sheet's views"): `add_drawing_link`, `edit_drawing_link` and
//! `delete_drawing_link`, each one undo step; the queries `drawing_links`
//! (each link with its ends where they are now and whether it holds) and
//! `drafting_viewport_snap` (the point of the drafting a model space view
//! shows that a click on it takes) and `drawing_link_distance` (an offset's
//! distance as its space writes it, and one typed as it reads it;
//! mitcad#6174).
//!
//! An end is a design view's pick, found again through the view's
//! projection; a point of the drafting a model space view shows (a drafted
//! item, a block reference too, found from the model space itself, not
//! from the view's curves, which leave block references out); or a point
//! of the sheet. A leader is drawn on every draw from its ends as they are
//! then ([`lay_out_links`]), so both ends follow their views and items. An
//! offset drives: after every command that changed the document, the
//! offsets of the drawings that have them are held ([`LinksBefore`]),
//! their second end's views moved within the command's own undo step.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drafting_layers::frozen_in_view;
use super::drafting_viewports::set_frame;
use super::drawing_annotations::{DrawingAnnotationsOps, PickInput, pick_on_sheet};
use super::drawings::{DrawingsOps, Evaluated};
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::command::Ucs;
use mitcad_model::drafting::snap::{self, SnapAsk, SnapKind, SnapSettings};
use mitcad_model::drafting::{DrawingUnits, Units as DraftingUnit};
use mitcad_model::expr::LengthUnit;
use mitcad_model::kernel::Kernel;
use mitcad_model::{DEFAULT_FRACTION_PRECISION, LengthDisplay, fractional_length_text};
use mitcad_model_drawing::annotate::{ViewPick, Want};
use mitcad_model_drawing::def::{Drawing, DrawingDefaults, DrawingUid};
use mitcad_model_drawing::sheet::{Anchor, Group, Item, Pen, TextFace};
use mitcad_model_drawing::view_link_def::{
    FoundOffset, LinkEnd, LinkKind, OffsetStatus, SheetAxis, ViewLink, hold_offsets,
};
use mitcad_model_drawing::{P2, trim_number};

/// How far from a click on a model space view a point of its drafting is
/// taken, paper mm, when the command gives none.
const APERTURE: f64 = 2.0;
/// A leader's arrowhead's length and half width, paper mm (a dimension's).
const ARROW_LENGTH: f64 = 3.0;
const ARROW_HALF_WIDTH: f64 = 0.8;
/// The gap between a leader's end and its text, paper mm.
const TEXT_GAP: f64 = 1.0;

/// An end as a command gives it: on a view (`view`) a design view's
/// `pick` or a click `at` on it (the pick nearest it), or on a model space
/// view a drafted item (`entity`, its handle) and its model point
/// (`point`, the drawing's unit), or a click `at` on it (the point of its
/// drafting it snaps to); without a view a point `at` of the sheet.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct EndInput {
    #[serde(default)]
    view: Option<u32>,
    #[serde(default)]
    pick: Option<ViewPick>,
    #[serde(default)]
    at: Option<P2>,
    #[serde(default)]
    entity: Option<Handle>,
    #[serde(default)]
    point: Option<P2>,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DrawingLinkCommand {
        "add_drawing_link" => Add {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// The sheet (from 0) its ends are on.
            sheet: usize,
            /// `leader` or `offset`.
            #[serde(rename = "type")]
            kind: LinkKind,
            /// A leader's arrowhead; an offset's fixed point.
            first: EndInput,
            /// A leader's other end; the point whose view an offset moves.
            second: EndInput,
            /// A leader's text at its second end.
            #[serde(default)]
            text: Option<String>,
            /// An offset's axis: `x` or `y`.
            #[serde(default)]
            axis: Option<SheetAxis>,
            /// An offset's distance in the first end's space; the distance
            /// there is now when left out.
            #[serde(default)]
            distance: Option<f64>,
        },
        "edit_drawing_link" => Edit {
            drawing: String,
            /// The link, by its id.
            link: u32,
            /// A new first or second end.
            #[serde(default)]
            first: Option<EndInput>,
            #[serde(default)]
            second: Option<EndInput>,
            /// A leader's new text; an empty one takes it away.
            #[serde(default)]
            text: Option<String>,
            /// An offset's new axis.
            #[serde(default)]
            axis: Option<SheetAxis>,
            /// An offset's new distance.
            #[serde(default)]
            distance: Option<f64>,
        },
        "delete_drawing_link" => Delete {
            drawing: String,
            link: u32,
        },
    }
}

/// The `drawing_links` query: a sheet's leaders and offsets.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DrawingLinksQuery {
    drawing: String,
    #[serde(default)]
    sheet: usize,
}

/// The `drafting_viewport_snap` query: the point of the drafting a model
/// space view shows that a click on it takes.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingViewportSnapQuery {
    drawing: String,
    /// The model space view.
    view: u32,
    /// The click, sheet mm.
    at: P2,
    /// How far from it a point is taken, paper mm.
    #[serde(default)]
    aperture: Option<f64>,
}

fn err(text: impl Into<String>) -> ApiError {
    ApiError(text.into())
}

fn finite(p: P2) -> bool {
    p.iter().all(|v| v.is_finite())
}

/// The sheet a view is on, and whether it shows 2D drafting; refused in
/// words when the sheet has no such view or it is hidden.
fn view_on(drawing: &Drawing, si: usize, view: u32) -> Result<bool, ApiError> {
    let found = drawing
        .sheets
        .get(si)
        .and_then(|s| s.view(view))
        .ok_or_else(|| err("there is no such view on the sheet"))?;
    if found.hidden {
        return Err(err("the view is hidden: show it first"));
    }
    Ok(found
        .subject
        .as_ref()
        .and_then(|s| s.model_space())
        .is_some())
}

/// The drafted item and its model point a click at a sheet point on a
/// model space view takes: the object snap of its drafting nearest it
/// (an end, a middle, a centre, a quadrant, a node, a crossing, a block
/// reference's or a text's insertion point, the entities of a block
/// reference too), within `aperture` paper mm. Refused in words where
/// there is none.
fn drafting_snap_at(
    drawing: &Drawing,
    si: usize,
    view: u32,
    at: P2,
    aperture: f64,
) -> Result<(Handle, P2, SnapKind), ApiError> {
    let model = drawing.drafting_at(si, view, at).map_err(ApiError)?;
    let k = drawing
        .link_scale(
            si,
            &LinkEnd::Drafting {
                view,
                entity: Handle(0),
                local: [0.0, 0.0],
            },
        )
        .map_err(ApiError)?;
    let drafting = drawing
        .drafting
        .get()
        .ok_or_else(|| err("the drawing has no 2D drafting"))?;
    let settings = SnapSettings {
        object_snaps: true,
        running: vec![
            SnapKind::Endpoint,
            SnapKind::Midpoint,
            SnapKind::Center,
            SnapKind::Node,
            SnapKind::Quadrant,
            SnapKind::Intersection,
            SnapKind::Insertion,
        ],
        tracking: false,
        polar: false,
        ortho: false,
        grid_snap: false,
        ..SnapSettings::default()
    };
    let ask = SnapAsk {
        cursor: model,
        aperture: aperture / k,
        base: None,
        only: None,
        acquired: &[],
        ucs: Ucs::WORLD,
        settings: &settings,
    };
    // Only on what the view draws, without the layers it freezes
    // (mitcad#6468).
    let frozen = frozen_in_view(drawing, Some(view));
    let snapped = snap::snap_in_viewport(&drafting.tables, &frozen, &drafting.model, &ask);
    match (snapped.snap, snapped.entities.first()) {
        (Some(kind), Some(&entity)) => Ok((entity, snapped.point, kind)),
        _ => Err(err(
            "nothing of the drafting is there to hold on to: click an end, a center or a block's \
             insertion point",
        )),
    }
}

/// An end given to a command, found on sheet `si`: refused in words when
/// what it names is not there.
fn end_of<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    input: &EndInput,
) -> Result<LinkEnd, ApiError> {
    let Some(view) = input.view else {
        if input.pick.is_some() || input.entity.is_some() || input.point.is_some() {
            return Err(err(
                "a point of the sheet is given by its place alone: name a view for a pick or a \
                 drafted item",
            ));
        }
        let at = input
            .at
            .filter(|p| finite(*p))
            .ok_or_else(|| err("a point of the sheet needs its place on the sheet"))?;
        return Ok(LinkEnd::Sheet { at });
    };
    if view_on(drawing, si, view)? {
        if input.pick.is_some() {
            return Err(err(
                "a view of the 2D drafting is picked by a point of its drafting, not by a pick of \
                 the model",
            ));
        }
        let (entity, model) = match (input.entity, input.point, input.at) {
            (Some(entity), Some(point), None) if finite(point) => (entity, point),
            (None, None, Some(at)) if finite(at) => {
                let (entity, model, _) = drafting_snap_at(drawing, si, view, at, APERTURE)?;
                (entity, model)
            }
            _ => {
                return Err(err(
                    "a point of the drafting is given by a drafted item and its point, or by a \
                     click on the view",
                ));
            }
        };
        return drawing
            .drafting_end(si, view, entity, model)
            .map_err(ApiError);
    }
    if input.entity.is_some() || input.point.is_some() {
        return Err(err(
            "a design view is picked on its model: give a pick or a click on the view",
        ));
    }
    let evaluated = doc.evaluate_views(drawing, si);
    let at = doc
        .view_at(drawing, si, &evaluated, view)
        .map_err(|_| err("the view cannot be drawn, so nothing on it can be picked"))?;
    let pick = match (&input.pick, input.at) {
        (Some(pick), None) => pick.clone(),
        (None, Some(click)) if finite(click) => doc
            .picks_of(&at, &[PickInput::Point(click)], Want::Any)
            .ok()
            .and_then(|(picks, _)| picks.into_iter().next())
            .ok_or_else(|| err("nothing of the model is there to hold on to"))?,
        _ => {
            return Err(err(
                "a point of a design view is given by a pick or by a click on the view",
            ));
        }
    };
    pick_on_sheet(doc, &at, &pick).map_err(ApiError)?;
    Ok(LinkEnd::View {
        view,
        pick: Box::new(pick),
    })
}

/// A sheet's views worked out: as the drawing of the sheet gives them, or
/// made once when a design view's pick needs them.
#[derive(Default)]
struct Views<'e> {
    given: Option<&'e Evaluated>,
    made: Option<Evaluated>,
}

impl Views<'_> {
    fn get<K: Kernel>(&mut self, doc: &Document<K>, drawing: &Drawing, si: usize) -> &Evaluated {
        if let Some(given) = self.given {
            return given;
        }
        self.made
            .get_or_insert_with(|| doc.evaluate_views(drawing, si))
    }
}

/// Where the ends of a sheet's links are now, sheet mm, or why they are
/// lost; `views` the sheet's views worked out.
fn end_point<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    end: &LinkEnd,
    views: &mut Views<'_>,
) -> Result<P2, String> {
    if let Some(found) = drawing.plain_end_on_sheet(si, end) {
        return found;
    }
    let LinkEnd::View { view, pick } = end else {
        return Err("the end is not found".to_owned());
    };
    let sheet = drawing
        .sheets
        .get(si)
        .ok_or_else(|| "the sheet is gone".to_owned())?;
    let shown = sheet
        .view(*view)
        .ok_or_else(|| "the view it was picked on is gone from the sheet".to_owned())?;
    if shown.hidden {
        return Err("the view it was picked on is hidden".to_owned());
    }
    let evaluated = views.get(doc, drawing, si);
    let at = doc
        .view_at(drawing, si, evaluated, *view)
        .map_err(|_| "the view it was picked on cannot be drawn".to_owned())?;
    pick_on_sheet(doc, &at, pick)
        .map_err(|e| format!("what it was picked on is not found on its view: {e}"))
}

/// The offsets of sheet `si` with their ends found.
fn found_offsets<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    views: &mut Views<'_>,
) -> Vec<FoundOffset> {
    drawing.sheets[si]
        .links
        .iter()
        .filter(|l| l.kind == LinkKind::Offset)
        .map(|l| FoundOffset {
            link: l.id,
            first: end_point(doc, drawing, si, &l.first, views),
            second: end_point(doc, drawing, si, &l.second, views),
            scale: drawing.link_scale(si, &l.first),
        })
        .collect()
}

/// Holds the offsets of sheet `si` of `drawing` (mitcad#5816): their views
/// moved, the frames of the model space views among them following. What
/// holds each, or why not.
pub(crate) fn hold_sheet<K: Kernel>(
    doc: &Document<K>,
    drawing: &mut Drawing,
    si: usize,
) -> OffsetStatus {
    if !drawing.sheets[si]
        .links
        .iter()
        .any(|l| l.kind == LinkKind::Offset)
    {
        return Vec::new();
    }
    let found = found_offsets(doc, drawing, si, &mut Views::default());
    let before: Vec<(u32, P2)> = drawing.sheets[si]
        .views
        .iter()
        .map(|v| (v.id, v.place))
        .collect();
    let mut sheet = drawing.sheets[si].clone();
    let (status, moved) = hold_offsets(&mut sheet, &found);
    if moved {
        drawing.sheets[si] = sheet;
        // The frames of the model space views moved follow them.
        let moved_views: Vec<u32> = before
            .iter()
            .filter(|(id, place)| {
                drawing.sheets[si].view(*id).is_some_and(|v| {
                    v.place != *place
                        && !v.hidden
                        && v.subject.as_ref().and_then(|s| s.model_space()).is_some()
                })
            })
            .map(|(id, _)| *id)
            .collect();
        for id in moved_views {
            // A frame that cannot follow leaves the view where it is held:
            // the next edit of the view writes its frame.
            let _ = set_frame(drawing, si, id, None);
        }
    }
    status
}

/// A link's words in an undo step.
fn noun(kind: LinkKind) -> &'static str {
    match kind {
        LinkKind::Leader => "Linked Leader",
        LinkKind::Offset => "Offset",
    }
}

/// A leader's text as given: none for an empty one.
fn text_of(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

/// The link's answer: its id, where its ends are and whether it holds.
fn answer<K: Kernel>(doc: &Document<K>, drawing: &Drawing, si: usize, id: u32) -> Value {
    let mut views = Views::default();
    let status = offset_status(doc, drawing, si, &mut views);
    let entry = drawing.sheets[si]
        .links
        .iter()
        .find(|l| l.id == id)
        .map(|l| link_json(doc, drawing, si, l, &status, &mut views));
    json!({"drawing": drawing.uid, "sheet": si, "link": id, "entry": entry})
}

/// Whether each offset of sheet `si` holds, or why not, without moving
/// anything.
fn offset_status<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    views: &mut Views<'_>,
) -> OffsetStatus {
    let found = found_offsets(doc, drawing, si, views);
    let mut sheet = drawing.sheets[si].clone();
    let (status, moved) = hold_offsets(&mut sheet, &found);
    if !moved {
        return status;
    }
    // Not where they are held (the model moved what they hold on to since
    // a view last moved): each says so until the drawing is changed again.
    let own = &drawing.sheets[si];
    status
        .into_iter()
        .map(|(id, result)| {
            let off = own
                .links
                .iter()
                .find(|l| l.id == id)
                .and_then(|l| l.second.view())
                .is_some_and(|v| sheet.view(v).map(|s| s.place) != own.view(v).map(|d| d.place));
            let result = match result {
                Ok(()) if off => Err(
                    "the view is not where the offset holds it: it moves there with the next \
                     change of the drawing"
                        .to_owned(),
                ),
                other => other,
            };
            (id, result)
        })
        .collect()
}

/// A link as the `drawing_links` query lists it.
fn link_json<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    link: &ViewLink,
    status: &OffsetStatus,
    views: &mut Views<'_>,
) -> Value {
    let first = end_point(doc, drawing, si, &link.first, views);
    let second = end_point(doc, drawing, si, &link.second, views);
    let mut entry = serde_json::to_value(link).unwrap_or(Value::Null);
    entry["ends"] = json!([first.as_ref().ok(), second.as_ref().ok()]);
    let mut error = first.as_ref().err().or(second.as_ref().err()).cloned();
    if link.kind == LinkKind::Offset {
        let scale = drawing.link_scale(si, &link.first);
        if let Ok(scale) = &scale {
            entry["scale"] = json!(scale);
            if let Some(distance) = link.distance {
                entry["paper"] = json!(distance * scale);
            }
        }
        if let (Ok(a), Ok(b), Ok(scale), Some(k)) = (&first, &second, &scale, link.offset_axis()) {
            entry["measured"] = json!((b[k] - a[k]) / scale);
        }
        if error.is_none() {
            error = status
                .iter()
                .find(|(id, _)| *id == link.id)
                .and_then(|(_, r)| r.clone().err());
        }
    }
    entry["held"] = json!(error.is_none());
    if let Some(error) = error {
        entry["error"] = json!(error);
    }
    entry
}

/// Runs `add_drawing_link`, `edit_drawing_link` and `delete_drawing_link`,
/// one undo step each.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DrawingLinkCommand,
) -> Result<Value, ApiError> {
    match command {
        DrawingLinkCommand::Add {
            drawing,
            sheet,
            kind,
            first,
            second,
            text,
            axis,
            distance,
        } => {
            let old = doc.find_drawing(&drawing)?.clone();
            if sheet >= old.sheets.len() {
                return Err(err("the drawing has no such sheet"));
            }
            let first = end_of(doc, &old, sheet, &first)?;
            let second = end_of(doc, &old, sheet, &second)?;
            let id = old.next_link_id();
            let mut link = ViewLink {
                id,
                kind,
                first,
                second,
                text: text_of(text),
                axis,
                distance,
            };
            if kind == LinkKind::Offset {
                if text_of(link.text.clone()).is_some() {
                    return Err(err("an offset has no text"));
                }
                let k = axis
                    .ok_or_else(|| err("give the offset's axis: x or y"))?
                    .index();
                if link.distance.is_none() {
                    // Dropped in place: the distance there is now.
                    let mut none = Views::default();
                    let a =
                        end_point(doc, &old, sheet, &link.first, &mut none).map_err(ApiError)?;
                    let b =
                        end_point(doc, &old, sheet, &link.second, &mut none).map_err(ApiError)?;
                    let scale = old.link_scale(sheet, &link.first).map_err(ApiError)?;
                    link.distance = Some((b[k] - a[k]) / scale);
                }
                old.sheets[sheet]
                    .check_offset(&link, None)
                    .map_err(ApiError)?;
            }
            link.check().map_err(ApiError)?;
            let mut changed = old.clone();
            changed.sheets[sheet].links.push(link);
            let status = hold_sheet(doc, &mut changed, sheet);
            if let Some((_, Err(why))) = status.iter().find(|(l, _)| *l == id) {
                return Err(err(format!("the offset cannot hold: {why}")));
            }
            let result = answer(doc, &changed, sheet, id);
            doc.set_drawing(old.uid, format!("Add {}", noun(kind)), changed)?;
            Ok(result)
        }
        DrawingLinkCommand::Edit {
            drawing,
            link,
            first,
            second,
            text,
            axis,
            distance,
        } => {
            let old = doc.find_drawing(&drawing)?.clone();
            let (si, k) = old
                .find_link(link)
                .ok_or_else(|| err("the drawing has no such leader or offset"))?;
            if first.is_none()
                && second.is_none()
                && text.is_none()
                && axis.is_none()
                && distance.is_none()
            {
                return Err(err(
                    "edit_drawing_link needs something to change: first, second, text, axis or \
                     distance",
                ));
            }
            let mut edited = old.sheets[si].links[k].clone();
            if let Some(input) = &first {
                edited.first = end_of(doc, &old, si, input)?;
            }
            if let Some(input) = &second {
                edited.second = end_of(doc, &old, si, input)?;
            }
            match edited.kind {
                LinkKind::Leader => {
                    if axis.is_some() || distance.is_some() {
                        return Err(err("a leader has no axis and no distance"));
                    }
                    if text.is_some() {
                        edited.text = text_of(text);
                    }
                }
                LinkKind::Offset => {
                    if text.is_some() {
                        return Err(err("an offset has no text"));
                    }
                    if axis.is_some() {
                        edited.axis = axis;
                    }
                    if distance.is_some() {
                        edited.distance = distance;
                    }
                }
            }
            edited.check().map_err(ApiError)?;
            old.sheets[si]
                .check_offset(&edited, Some(link))
                .map_err(ApiError)?;
            let kind = edited.kind;
            let mut changed = old.clone();
            changed.sheets[si].links[k] = edited;
            let status = hold_sheet(doc, &mut changed, si);
            if let Some((_, Err(why))) = status.iter().find(|(l, _)| *l == link) {
                return Err(err(format!("the offset cannot hold: {why}")));
            }
            let result = answer(doc, &changed, si, link);
            doc.set_drawing(old.uid, format!("Edit {}", noun(kind)), changed)?;
            Ok(result)
        }
        DrawingLinkCommand::Delete { drawing, link } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let (si, k) = old
                .find_link(link)
                .ok_or_else(|| err("the drawing has no such leader or offset"))?;
            let mut changed = old.clone();
            let gone = changed.sheets[si].links.remove(k);
            doc.set_drawing(uid, format!("Delete {}", noun(gone.kind)), changed)?;
            Ok(json!({"drawing": uid, "sheet": si, "deleted": link}))
        }
    }
}

/// Runs the `drawing_links` query: each leader and offset of the sheet
/// with its ends where they are now (`ends`, sheet mm, null for one lost),
/// an offset's `scale` (paper mm per unit of its distance), `paper` (its
/// distance on the paper) and `measured` (the distance there is now), and
/// whether it holds (`held`; why not in `error`).
pub(crate) fn links<K: Kernel>(
    doc: &Document<K>,
    query: &DrawingLinksQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let si = query.sheet;
    if si >= drawing.sheets.len() {
        return Err(err("the drawing has no such sheet"));
    }
    let mut views = Views::default();
    let status = offset_status(doc, drawing, si, &mut views);
    let entries: Vec<Value> = drawing.sheets[si]
        .links
        .iter()
        .map(|l| link_json(doc, drawing, si, l, &status, &mut views))
        .collect();
    Ok(json!({"drawing": drawing.uid, "sheet": si, "links": entries}))
}

/// Runs the `drafting_viewport_snap` query: the drafted item (`entity`), its
/// model point (`point`, the drawing's unit), where that is on the sheet
/// (`at`) and the object snap (`snap`) a click on a model space view takes;
/// `"entity": null` where nothing is near.
pub(crate) fn viewport_snap<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingViewportSnapQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    if !finite(query.at) {
        return Err(err("the click is a pair of numbers"));
    }
    let aperture = query.aperture.unwrap_or(APERTURE);
    if !(aperture.is_finite() && aperture > 0.0) {
        return Err(err("the aperture is a positive length"));
    }
    let (si, _) = drawing
        .find_view(query.view)
        .ok_or_else(|| err("there is no such view in the drawing"))?;
    if !view_on(drawing, si, query.view)? {
        return Err(err("the view shows no 2D drafting"));
    }
    Ok(
        match drafting_snap_at(drawing, si, query.view, query.at, aperture) {
            Ok((entity, point, kind)) => {
                let at = drawing
                    .drafting_on_sheet(si, query.view, point)
                    .map_err(ApiError)?;
                json!({"drawing": drawing.uid, "sheet": si, "view": query.view,
                       "entity": entity, "point": point, "at": at, "snap": kind})
            }
            Err(_) => json!({"drawing": drawing.uid, "sheet": si, "view": query.view,
                             "entity": null}),
        },
    )
}

/// A sheet's linked leaders laid out from their ends as they are now
/// (mitcad#5816): a thin line from the second end to an arrowhead on the
/// first, with its text beside the second end; one whose end is lost is a
/// warning, as an offset that does not hold is.
pub(crate) fn lay_out_links<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    evaluated: &Evaluated,
    groups: &mut Vec<Group>,
    warnings: &mut Vec<String>,
) {
    let links = &drawing.sheets[si].links;
    if links.is_empty() {
        return;
    }
    let mut views = Views {
        given: Some(evaluated),
        made: None,
    };
    let height = drawing.defaults.text(None);
    for link in links.iter().filter(|l| l.kind == LinkKind::Leader) {
        let tip = end_point(doc, drawing, si, &link.first, &mut views);
        let tail = end_point(doc, drawing, si, &link.second, &mut views);
        let (tip, tail) = match (tip, tail) {
            (Ok(tip), Ok(tail)) => (tip, tail),
            (Err(e), _) | (_, Err(e)) => {
                warnings.push(format!("a linked leader on the sheet: {e}"));
                continue;
            }
        };
        let d = [tip[0] - tail[0], tip[1] - tail[1]];
        let length = d[0].hypot(d[1]);
        let mut g = Group::new("leader");
        g.id = Some(format!("L{}", link.id));
        if length > ARROW_LENGTH {
            let u = [d[0] / length, d[1] / length];
            let base = [tip[0] - u[0] * ARROW_LENGTH, tip[1] - u[1] * ARROW_LENGTH];
            let side = [-u[1] * ARROW_HALF_WIDTH, u[0] * ARROW_HALF_WIDTH];
            g.items.push(Item::Line {
                pen: Pen::Thin,
                a: tail,
                b: base,
            });
            g.items.push(Item::Fill {
                points: vec![
                    tip,
                    [base[0] + side[0], base[1] + side[1]],
                    [base[0] - side[0], base[1] - side[1]],
                ],
            });
        } else {
            g.items.push(Item::Line {
                pen: Pen::Thin,
                a: tail,
                b: tip,
            });
        }
        if let Some(text) = &link.text {
            // Beside the second end, away from the arrow.
            let leftward = d[0] > 0.0;
            g.items.push(Item::Text {
                at: [
                    tail[0] + if leftward { -TEXT_GAP } else { TEXT_GAP },
                    tail[1] - height / 2.0,
                ],
                height,
                angle: 0.0,
                anchor: if leftward { Anchor::End } else { Anchor::Start },
                text: text.clone(),
                face: TextFace {
                    bold: false,
                    italic: false,
                },
            });
        }
        groups.push(g);
    }
    if links.iter().any(|l| l.kind == LinkKind::Offset) {
        for (_, result) in offset_status(doc, drawing, si, &mut views) {
            if let Err(e) = result {
                warnings.push(format!("an offset on the sheet: {e}"));
            }
        }
    }
}

/// The drawings with offsets before a command (mitcad#5816), to hold them
/// after it within its undo step.
pub(crate) struct LinksBefore {
    revision: u64,
    depth: usize,
    skip: bool,
}

impl LinksBefore {
    /// Before the command `cmd`: Undo and Redo bring back states that were
    /// held, and change nothing more.
    pub(crate) fn of<K: Kernel>(doc: &Document<K>, cmd: Option<&str>) -> Self {
        let skip = matches!(cmd, Some("undo" | "redo"))
            || !doc.drawings().iter().any(|d| {
                d.sheets
                    .iter()
                    .any(|s| s.links.iter().any(|l| l.kind == LinkKind::Offset))
            });
        Self {
            revision: doc.revision(),
            depth: doc.undo_depth(),
            skip,
        }
    }

    /// After the command: the offsets of each drawing that has them held,
    /// their views moved within the command's own undo step. Nothing when
    /// the command changed nothing or made no undo step; a drawing that
    /// cannot be changed now (another component edited in place) is left
    /// as it is.
    pub(crate) fn hold<K: Kernel>(self, doc: &mut Document<K>) {
        if self.skip || doc.revision() == self.revision || doc.undo_depth() <= self.depth {
            return;
        }
        let Some(label) = doc.undo_label().map(str::to_owned) else {
            return;
        };
        let depth = doc.undo_depth();
        let uids: Vec<DrawingUid> = doc
            .drawings()
            .iter()
            .filter(|d| {
                d.sheets
                    .iter()
                    .any(|s| s.links.iter().any(|l| l.kind == LinkKind::Offset))
            })
            .map(|d| d.uid)
            .collect();
        let mut held = false;
        for uid in uids {
            let Some(drawing) = doc.drawings().iter().find(|d| d.uid == uid) else {
                continue;
            };
            let old: Drawing = Drawing::clone(drawing);
            let mut changed = old.clone();
            let mut moved = false;
            for si in 0..changed.sheets.len() {
                let before: Vec<P2> = changed.sheets[si].views.iter().map(|v| v.place).collect();
                hold_sheet(doc, &mut changed, si);
                let after: Vec<P2> = changed.sheets[si].views.iter().map(|v| v.place).collect();
                moved |= before != after;
            }
            if moved && doc.set_drawing(uid, label.clone(), changed).is_ok() {
                held = true;
            }
        }
        if held && doc.undo_depth() > depth {
            doc.merge_undo_with(depth - 1, &label, false);
        }
    }
}

// --- An offset's distance typed and shown (mitcad#6174) ---------------------

/// The `drawing_link_distance` query: the distance of an offset as the space
/// it is measured in writes it, and a distance typed there.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DrawingLinkDistanceQuery {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    /// An offset of the drawing, by its id: the distance it holds.
    #[serde(default)]
    link: Option<u32>,
    /// Or the two points and the axis of one to be made, as
    /// `add_drawing_link` takes them: the distance there is now.
    #[serde(default)]
    first: Option<EndInput>,
    #[serde(default)]
    second: Option<EndInput>,
    #[serde(default)]
    axis: Option<SheetAxis>,
    /// A distance as typed.
    #[serde(default)]
    text: Option<String>,
}

/// How the distances of an offset are written and typed: as the space of
/// its first end writes its lengths.
enum DistanceForm {
    /// A drafted plan's: the drawing's drafting unit and length format, the
    /// distance in that unit.
    Drafting(DrawingUnits),
    /// The model's on a design view (the design's unit and Length Display)
    /// or the paper's on the sheet (the Paper Units, else the sheet's own,
    /// else the design's; decimals): the distance in millimetres.
    Millimetres {
        unit: LengthUnit,
        display: LengthDisplay,
    },
}

/// The drafting unit of a length unit, for the one reader of typed lengths
/// ([`DrawingUnits::parse_length`]).
fn drafting_unit(unit: LengthUnit) -> DraftingUnit {
    match unit {
        LengthUnit::Micrometre => DraftingUnit::Microns,
        LengthUnit::Millimetre => DraftingUnit::Millimeters,
        LengthUnit::Centimetre => DraftingUnit::Centimeters,
        LengthUnit::Metre => DraftingUnit::Meters,
        LengthUnit::Kilometre => DraftingUnit::Kilometers,
        LengthUnit::Inch => DraftingUnit::Inches,
        LengthUnit::Foot => DraftingUnit::Feet,
        LengthUnit::Yard => DraftingUnit::Yards,
        LengthUnit::Mile => DraftingUnit::Miles,
        LengthUnit::Mil => DraftingUnit::Mils,
    }
}

impl DistanceForm {
    /// The form of the distances measured from `first` on sheet `si`.
    fn of<K: Kernel>(
        doc: &Document<K>,
        drawing: &Drawing,
        si: usize,
        first: &LinkEnd,
    ) -> Result<Self, ApiError> {
        let design = doc.parameters().context().default_length_unit;
        Ok(match first {
            LinkEnd::Drafting { .. } => Self::Drafting(drawing.drafting.units()),
            LinkEnd::View { .. } => Self::Millimetres {
                unit: design,
                display: doc.length_display(),
            },
            LinkEnd::Sheet { .. } => {
                let own = drawing.sheets.get(si).and_then(|s| s.units.as_deref());
                let unit = match (drawing.defaults.paper_units, own) {
                    (Some(unit), _) => unit,
                    (None, Some(symbol)) => {
                        DrawingDefaults::paper_unit(symbol).map_err(ApiError)?
                    }
                    (None, None) => design,
                };
                Self::Millimetres {
                    unit,
                    display: LengthDisplay::Decimal,
                }
            }
        })
    }

    /// The units a typed distance is read in.
    fn units(&self) -> DrawingUnits {
        match self {
            Self::Drafting(units) => *units,
            Self::Millimetres { unit, .. } => DrawingUnits::of(drafting_unit(*unit)),
        }
    }

    /// A distance typed, in the offset's own measure; None for no length.
    fn read(&self, text: &str) -> Option<f64> {
        let units = self.units();
        let length = units.parse_length(text)?;
        let distance = match self {
            Self::Drafting(_) => length,
            Self::Millimetres { .. } => units.to_mm(length),
        };
        distance.is_finite().then_some(distance)
    }

    /// A distance as the space writes it, which can be typed again.
    fn show(&self, distance: f64) -> String {
        match self {
            Self::Drafting(units) => units.show_length(distance),
            Self::Millimetres { unit, display } => {
                fractional_length_text(distance, *display, DEFAULT_FRACTION_PRECISION)
                    .unwrap_or_else(|| {
                        // The decimals that tell 0.0001 mm in the unit.
                        let mm = unit.millimetres();
                        let decimals = (4.0 + (mm.log10() - 1e-9).ceil()).clamp(0.0, 9.0) as usize;
                        trim_number(distance / mm, decimals)
                    })
            }
        }
    }
}

/// Runs the `drawing_link_distance` query: an offset's `distance` (the one
/// `link` holds, or the one there is now between `first` and `second` along
/// `axis`) in its own measure, as its space writes it (`shown`), the `unit`
/// a plain number is typed in there, and with `text` the distance typed
/// (`typed`, in the same measure; null for a text that is no length).
pub(crate) fn distance<K: Kernel>(
    doc: &Document<K>,
    query: &DrawingLinkDistanceQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let (si, form, distance) = match (query.link, &query.first, &query.second, query.axis) {
        (Some(id), None, None, None) => {
            let (si, k) = drawing
                .find_link(id)
                .ok_or_else(|| err("the drawing has no such leader or offset"))?;
            let link = &drawing.sheets[si].links[k];
            let distance = link
                .distance
                .filter(|_| link.kind == LinkKind::Offset)
                .ok_or_else(|| err("a leader has no axis and no distance"))?;
            let form = DistanceForm::of(doc, drawing, si, &link.first)?;
            (si, form, distance)
        }
        (None, Some(first), Some(second), Some(axis)) => {
            let si = query.sheet;
            if si >= drawing.sheets.len() {
                return Err(err("the drawing has no such sheet"));
            }
            let first = end_of(doc, drawing, si, first)?;
            let second = end_of(doc, drawing, si, second)?;
            let mut views = Views::default();
            let a = end_point(doc, drawing, si, &first, &mut views).map_err(ApiError)?;
            let b = end_point(doc, drawing, si, &second, &mut views).map_err(ApiError)?;
            let scale = drawing.link_scale(si, &first).map_err(ApiError)?;
            let k = axis.index();
            let form = DistanceForm::of(doc, drawing, si, &first)?;
            (si, form, (b[k] - a[k]) / scale)
        }
        _ => {
            return Err(err(
                "an offset's distance is asked by the offset, or by its two points and its axis",
            ));
        }
    };
    let mut answer = json!({
        "drawing": drawing.uid,
        "sheet": si,
        "distance": distance,
        "shown": form.show(distance),
        "unit": json!(form.units())["unit"],
    });
    if let Some(text) = &query.text {
        answer["typed"] = json!(form.read(text));
    }
    Ok(answer)
}
