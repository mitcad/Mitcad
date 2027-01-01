// SPDX-License-Identifier: MIT
//! The `drawing_snap` query (mitcad#1173, reference/drawing-annotations.md "Dimension
//! spacing"): where a dimension goes when its placing click or its drag
//! snaps to the spacing of the dimension placed before it in its drawing,
//! and to multiples of it (`mitcad_model_drawing::spacing`). The
//! application asks it with the very command the click or the drag would
//! run, shows the answer while the dimension is placed or dragged, and
//! runs the command with the snapped place; the commands themselves place
//! exactly where they are told. A note's, a datum label's or a frame's
//! drag snaps its leader to multiples of 45 degrees instead (mitcad#1294,
//! `mitcad_model_drawing::annotate::snap_leader`). While the drawing's
//! Snap to Grid is on (mitcad#4137, `mitcad_model_drawing::grid`), places
//! snap to its grid instead: an annotation's to its view's, a text's and a
//! table's to the sheet's, and a view's drag (`edit_drawing_view` with its
//! `move`) to the sheet's. A point given instead of a command (mitcad#4635:
//! a drawn line's or arc's click, a break's side, a detail circle's click,
//! a dragged label's or letter's anchor) goes to the sheet's grid or to its
//! view's. A table's drag snaps its box flush onto the sheet's frame or
//! title block when it comes within reach of them, over the grid, and
//! names the dock (mitcad#5473, `drawing_annotations/table_dock.rs`). A new
//! view's placing click (`add_drawing_view` with its `at`) is answered
//! with the place and the box the command gives it, and a viewing arrow's
//! drag (`edit_drawing_view` with its `arrow_move`) in whole steps of the
//! grid (mitcad#5970). A point with its `slide` stays on the line along it
//! and goes to the grid's line across it: a section's cut line's end turned
//! onto a multiple of 45 degrees, an offset section's end along its leg and
//! its leg across itself (mitcad#6124). While Center Dimension Text is on
//! too (mitcad#7441) a linear dimension's click and drag put the middle of
//! its line on the grid, its text in the middle between its extension lines.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::annotations::{Units as WordUnits, frame_words};
use super::drawing_annotations::{
    AddAnnotationCommand, Asked, EditAnnotationCommand, ViewAt, bounds_json, dragged_balloon,
    drawn_table_place, snap_table_drag,
};
// A new annotation of what is drawn on the sheet (mitcad#5553).
use super::drawing_annotations::{adds_on_sheet, snap_new_drawn};
// A drag of one (mitcad#5682).
use super::drawing_annotations::snap_moved_drawn;
// A drag of an inspection item (mitcad#6963).
use super::drawing_annotations::snap_inspection_drag;
use super::drawing_annotations::snap_parameter_drag;
use super::drawings::{Evaluated, group_json};
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::annotate::{
    self, AnnotationType, Frame, Seen, SketchItem, ViewAnnotation,
};
use mitcad_model_drawing::def::Drawing;
use mitcad_model_drawing::grid;
use mitcad_model_drawing::spacing::{self, Family, Gauge, Snap};
use mitcad_model_drawing::{P2, Units};

/// `drawing_snap`: the command a placing click or a drag would run, and
/// whether it is placed freely (the application's Alt; Shift or Alt for a
/// drag).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SnapQuery {
    /// An `add_drawing_annotation` with its `at`, or an
    /// `edit_drawing_annotation` with its `move`.
    #[serde(default)]
    command: Option<Value>,
    /// Or a point a click or a drag puts on the sheet (mitcad#4635).
    #[serde(default)]
    point: Option<SnapPoint>,
    #[serde(default)]
    free: bool,
    /// Several selected items dragged together by this one's snap: a
    /// table's then only on the grid, not onto the frame or the title
    /// block (mitcad#5473).
    #[serde(default)]
    together: bool,
}

/// A point of the sheet `drawing_snap` puts on a grid (mitcad#4635): a
/// drawn line's or arc's click (`view`: its view's grid, for one drawn in
/// the view), a break's side (`along`: only that sheet coordinate), a
/// detail circle's click, a label's or a letter's anchor where its drag
/// takes it.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SnapPoint {
    drawing: String,
    /// Sheet mm.
    at: P2,
    /// The view whose grid it snaps to; the sheet's when left out.
    #[serde(default)]
    view: Option<u32>,
    /// `"x"` or `"y"`: only that coordinate snaps, the other as given.
    #[serde(default)]
    along: Option<SheetAxis>,
    /// A direction on the sheet: the point stays on the line along it
    /// through `at` (mitcad#6124, `grid::slide`).
    #[serde(default)]
    slide: Option<P2>,
}

/// A sheet's axis.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(super) enum SheetAxis {
    X,
    Y,
}

/// The kinds of annotation that snap: the dimensions.
pub(super) fn spaced(kind: AnnotationType) -> bool {
    matches!(
        kind,
        AnnotationType::Linear
            | AnnotationType::Ordinate
            | AnnotationType::Angle
            | AnnotationType::Radius
            | AnnotationType::Diameter
    )
}

/// The kinds of annotation whose drag snaps their leader to multiples of
/// 45 degrees (mitcad#1294): a note's text, a datum's square, a frame, a
/// hole callout's text (mitcad#2054), an edge break symbol's reference
/// line (mitcad#3793).
pub(super) fn led(kind: AnnotationType) -> bool {
    matches!(
        kind,
        AnnotationType::Note
            | AnnotationType::Datum
            | AnnotationType::Frame
            | AnnotationType::HoleCallout
            | AnnotationType::EdgeBreak
    )
}

/// A feature control frame's cells as the sheet draws them (their widths
/// decide where its leader leaves it); none for the others.
fn frame_cells<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    annotation: &ViewAnnotation,
) -> Vec<String> {
    let Some(tolerance) = annotation
        .frame
        .as_ref()
        .filter(|_| annotation.kind == AnnotationType::Frame)
    else {
        return Vec::new();
    };
    let units = drawing.sheets[si]
        .units
        .as_deref()
        .and_then(Units::by_symbol)
        .unwrap_or_else(|| Units::of(doc.parameters().context().default_length_unit))
        .for_drawing(&drawing.defaults);
    let letters = doc.all_datum_letters();
    let datums: Vec<&str> = letters.iter().map(String::as_str).collect();
    frame_words(tolerance, WordUnits::of_sheet(units), &datums).0
}

/// Whether a dimension's place was given (clicked, dragged or set): a
/// dimension placed for itself has no spacing of its own.
pub(super) fn placed_by_hand(annotation: &ViewAnnotation) -> bool {
    match annotation.kind {
        AnnotationType::Linear | AnnotationType::Ordinate | AnnotationType::Angle => {
            annotation.line_offset.is_some()
        }
        AnnotationType::Radius | AnnotationType::Diameter => {
            annotation.line_offset.is_some() || annotation.text_offset.is_some()
        }
        _ => false,
    }
}

pub(super) trait DrawingSpacingOps<K: Kernel> {
    /// `drawing_snap`: the place (`at`) or the drag (`move`) the command
    /// gets, snapped or as given, with where that puts the dimension.
    fn drawing_snap_json(&self, query: &SnapQuery) -> Result<Value, ApiError>;

    /// The spacing of the dimension of a family placed last in a drawing
    /// (the highest id, `except` left out), and its id; None when there is
    /// none.
    fn dimension_spacing(
        &self,
        drawing: &Drawing,
        family: Family,
        except: Option<u32>,
    ) -> Option<(f64, u32)>;
}

impl<K: Kernel> DrawingSpacingOps<K> for Document<K> {
    fn drawing_snap_json(&self, query: &SnapQuery) -> Result<Value, ApiError> {
        if let Some(point) = &query.point {
            if query.command.is_some() {
                return Err(ApiError(
                    "drawing_snap snaps a command or a point, not both".to_owned(),
                ));
            }
            return snap_point(self, point, query.free);
        }
        let mut fields: Map<String, Value> = query
            .command
            .as_ref()
            .and_then(Value::as_object)
            .cloned()
            .ok_or_else(|| ApiError("`command` is the command to snap, an object".to_owned()))?;
        let cmd = fields
            .remove("cmd")
            .and_then(|v| v.as_str().map(str::to_owned))
            .unwrap_or_default();
        match cmd.as_str() {
            "add_drawing_annotation" => {
                let c: AddAnnotationCommand = super::parse(Value::Object(fields), "command")?;
                snap_new(self, &c, query.free)
            }
            "edit_drawing_annotation" => {
                let c: EditAnnotationCommand = super::parse(Value::Object(fields), "command")?;
                snap_moved(self, &c, query.free, query.together)
            }
            // A view's drag on the sheet's grid (mitcad#4137); a viewing
            // arrow's in whole steps of it (mitcad#5970).
            "edit_drawing_view" => {
                let c: ViewMove = super::parse(Value::Object(fields), "command")?;
                snap_view_moved(self, &c, query.free)
            }
            // A new view's placing click (mitcad#5970): where the command
            // puts it with `on_grid`, with its box for the preview.
            "add_drawing_view" => super::drawings::view_landing_json(self, fields, query.free),
            other => Err(ApiError(format!(
                "drawing_snap snaps an add_drawing_annotation, an edit_drawing_annotation, an \
                 add_drawing_view or an edit_drawing_view, not {other:?}"
            ))),
        }
    }

    fn dimension_spacing(
        &self,
        drawing: &Drawing,
        family: Family,
        except: Option<u32>,
    ) -> Option<(f64, u32)> {
        // The dimensions placed by hand, the newest first.
        let mut placed: Vec<(u32, usize, u32)> = Vec::new();
        for (si, sheet) in drawing.sheets.iter().enumerate() {
            for view in &sheet.views {
                for a in &view.annotations {
                    if Some(a.id) != except && placed_by_hand(a) {
                        placed.push((a.id, si, view.id));
                    }
                }
            }
        }
        placed.sort_unstable_by_key(|a| std::cmp::Reverse(a.0));
        let mut sheets: HashMap<usize, Evaluated> = HashMap::new();
        for (id, si, view_id) in placed {
            let evaluated = sheets
                .entry(si)
                .or_insert_with(|| self.evaluate_views(drawing, si));
            let Ok(view) = self.view_at(drawing, si, evaluated, view_id) else {
                continue;
            };
            let Some(own) = drawing.sheets[si].view(view_id) else {
                continue;
            };
            let frame = view.frame();
            let gauge_of = |a: &ViewAnnotation| -> Option<Gauge> {
                let seen = self.annotation_seen(&view, a).ok()?;
                spacing::gauge(a, &seen, &frame)
            };
            let Some(g) = own
                .annotations
                .iter()
                .find(|a| a.id == id)
                .and_then(gauge_of)
            else {
                continue;
            };
            if g.family != family {
                continue;
            }
            // Stacked with the others of its view: its step from the one
            // inside it.
            let others: Vec<Gauge> = own
                .annotations
                .iter()
                .filter(|a| a.id != id && Some(a.id) != except && placed_by_hand(a))
                .filter_map(gauge_of)
                .collect();
            return Some((spacing::spacing(&g, &others), id));
        }
        None
    }
}

/// What the answer says of a dimension placed: where it goes and how its
/// spacing measures it; with the snap, its spacing, how many of it and the
/// dimension it came from.
pub(super) fn answer(
    key: &str,
    to: P2,
    placed: &ViewAnnotation,
    seen: &[Seen],
    frame: &Frame<'_>,
    snap: Option<(Snap, u32)>,
) -> Value {
    let mut value = json!({
        "snapped": snap.is_some(),
        "line_offset": placed.line_offset,
        "text_offset": placed.text_offset,
    });
    value[key] = json!(to);
    if let Some(g) = spacing::gauge(placed, seen, frame) {
        value["family"] = json!(g.family.key());
        value["beyond"] = json!(g.value);
    }
    if let Some((snap, from)) = snap {
        value["spacing"] = json!(snap.spacing);
        value["multiple"] = json!(snap.multiple);
        value["from"] = json!(from);
    }
    value
}

/// A new dimension's placing click.
fn snap_new<K: Kernel>(
    doc: &Document<K>,
    c: &AddAnnotationCommand,
    free: bool,
) -> Result<Value, ApiError> {
    let Some(at) = c.at else {
        return Err(ApiError(
            "drawing_snap snaps a placing click: the command has no `at`".to_owned(),
        ));
    };
    let unsnapped = json!({"at": at, "snapped": false});
    // Snap to Grid (mitcad#4137): its step while the drawing's is on and
    // the click is not free.
    let grid = if free {
        None
    } else {
        doc.find_drawing(&c.drawing)
            .ok()
            .and_then(|d| d.defaults.snapping_grid())
    };
    let Some(asked) = Asked::of(&c.kind) else {
        // A text on the grid of its view, or of the sheet.
        return match grid {
            Some(step) if c.kind == "text" => {
                let drawing = doc.find_drawing(&c.drawing)?;
                let origin = grid_origin(drawing, c.view, AnnotationType::Note);
                Ok(on_the_grid("at", grid::on_grid(at, origin, step), step))
            }
            _ => Ok(unsnapped),
        };
    };
    // A dimension whose picks choose its type (mitcad#1272) snaps as the
    // one they choose.
    let snaps = match asked {
        Asked::Type(kind) => spaced(kind),
        Asked::Dimension => true,
    };
    // Every other annotation with a place of its own on the grid: a
    // leader's text, a balloon, a weld symbol on its view's, a table on the
    // sheet's (mitcad#4137).
    if let Some(step) = grid
        && !snaps
    {
        let kind = asked.kind();
        if !grid::has_place(kind) {
            return Ok(unsnapped);
        }
        let drawing = doc.find_drawing(&c.drawing)?;
        let origin = grid_origin(drawing, c.view, kind);
        return Ok(on_the_grid("at", grid::on_grid(at, origin, step), step));
    }
    // Of what is drawn on the sheet (mitcad#5553): on the sheet's grid, or
    // to the spacing of the dimension before (mitcad#5682), or as clicked.
    if snaps && adds_on_sheet(c) {
        return snap_new_drawn(doc, c, at, grid, free);
    }
    let Some(view_id) = c.view.filter(|_| snaps) else {
        return Ok(unsnapped);
    };
    let drawing = doc.find_drawing(&c.drawing)?;
    let (si, _) = drawing
        .find_view(view_id)
        .ok_or_else(|| ApiError(format!("{} has no view {view_id}", drawing.name)))?;
    let evaluated = doc.evaluate_views(drawing, si);
    let mut view = doc
        .view_at(drawing, si, &evaluated, view_id)
        .map_err(ApiError)?;
    // A dimension's clicks find where edge extensions' lines cross
    // (mitcad#4117).
    view.crossings = asked.kind().is_dimension();
    let (annotation, seen) =
        doc.placing_annotation(&view, c, asked, drawing.next_annotation_id())?;
    let frame = view.frame();
    let mut from = None;
    // Its text kept in the middle, its line's middle on the grid
    // (mitcad#7441).
    let centers =
        drawing.defaults.center_dimension_text && annotation.kind == AnnotationType::Linear;
    // On its view's grid while Snap to Grid is on, in place of the
    // spacing of the dimension before (mitcad#4137).
    let (to, snap) = match grid {
        Some(step) if centers => {
            let origin = grid_origin(drawing, Some(view_id), annotation.kind);
            let to = grid::place_centered(&annotation, &seen, &frame, at, origin, step);
            (to, None)
        }
        Some(step) => {
            let origin = grid_origin(drawing, Some(view_id), annotation.kind);
            let to = grid::snap_place(&annotation, &seen, &frame, at, origin, step);
            (to, None)
        }
        None if free => (at, None),
        None => {
            let snap = spacing::snap_place(&annotation, &seen, &frame, at, |family| {
                let (step, id) = doc.dimension_spacing(drawing, family, None)?;
                from = Some(id);
                Some(step)
            });
            (snap.map_or(at, |s| s.to), snap)
        }
    };
    let mut placed = annotation;
    annotate::placed_at(&mut placed, &seen, &frame, to);
    // A linear dimension's text on its view's grid nearest the middle
    // between its extension lines, as `add_drawing_annotation` with its
    // `on_grid` puts it (mitcad#4276).
    if let Some(step) = grid
        && placed.kind == AnnotationType::Linear
        && !centers
    {
        let origin = grid_origin(drawing, Some(view_id), placed.kind);
        let words = doc.value_words(drawing, si, &view, &placed);
        let lettered = view.frame_with(drawing.defaults.text(placed.height));
        grid::linear_text(&mut placed, &seen, &lettered, words.as_ref(), origin, step);
    }
    let mut value = answer("at", to, &placed, &seen, &frame, snap.zip(from));
    if let Some(step) = grid {
        value["snapped"] = json!(true);
        value["grid"] = json!(step);
        // Where its text goes, for the preview.
        if placed.kind == AnnotationType::Linear
            && let Some(text) = annotate::placing_point(&placed, &seen, &frame)
        {
            value["text_at"] = json!(text);
        }
    }
    made(&mut value, &placed, &seen, &frame);
    // What it writes there (mitcad#1691): the preview shows the value the
    // placed dimension gets, in the same words and precision.
    if let Some((_, measured, label)) = doc.placed_layout(drawing, si, &view, &placed) {
        value["label"] = json!(label);
        if let Some(measured) = measured {
            value["value"] = json!(measured);
        }
    }
    Ok(value)
}

/// What a placing click makes, for its preview (mitcad#1272): its `type`
/// and `along`; a linear dimension's `ends` (where its extension lines
/// start, on the sheet) and `direction` (what it measures along, a unit
/// vector on the sheet); an ordinate's `ends` (its origin and the point it
/// dimensions, on the sheet) and `direction` (the axis its Direction
/// chooses, mitcad#3566: its preview runs as the placed one, wherever the
/// pointer goes); an angle's `corner` (on the sheet), `rays` (unit, the
/// sector the click is in) and `reverse_a`/`reverse_b` (mitcad#4500).
pub(super) fn made(value: &mut Value, placed: &ViewAnnotation, seen: &[Seen], frame: &Frame<'_>) {
    value["type"] = json!(placed.kind.key());
    if let Some(along) = placed.along {
        value["along"] = json!(along);
    }
    // An angle's corner and the rays of the sector the click measures
    // (mitcad#4500), on the sheet: its preview's arc, arrows and value
    // follow the pointer into the sector it is in.
    if placed.kind == AnnotationType::Angle && seen.len() >= 2 {
        if let Ok((c, r1, r2)) = annotate::angle_rays(placed, seen) {
            value["corner"] = json!(frame.map.at(c));
            value["rays"] = json!([r1, r2]);
            value["reverse_a"] = json!(placed.reverse_a);
            value["reverse_b"] = json!(placed.reverse_b);
        }
        return;
    }
    if placed.kind == AnnotationType::Ordinate && seen.len() >= 2 {
        let (d, _) = annotate::ordinate_axes(placed);
        let (origin, point) = (seen[0].point(), seen[1].point());
        value["ends"] = json!([frame.map.at(origin), frame.map.at(point)]);
        value["direction"] = json!(d);
        return;
    }
    if placed.kind != AnnotationType::Linear || seen.len() < 2 {
        return;
    }
    let Ok((_, d)) = annotate::linear_axes(placed.along, placed.turn, seen) else {
        return;
    };
    let (a, b) = (seen[0].point(), seen[1].point());
    let (sa, sb) = (frame.map.at(a), frame.map.at(b));
    // The view's map scales and moves: its directions stay.
    value["ends"] = json!([sa, sb]);
    value["direction"] = json!(d);
}

/// A placed dimension's drag.
fn snap_moved<K: Kernel>(
    doc: &Document<K>,
    c: &EditAnnotationCommand,
    free: bool,
    together: bool,
) -> Result<Value, ApiError> {
    let Some(delta) = c.shift else {
        return Err(ApiError(
            "drawing_snap snaps a drag: the command has no `move`".to_owned(),
        ));
    };
    let unsnapped = json!({"move": delta, "snapped": false});
    let drawing = doc.find_drawing(&c.drawing)?;
    // Snap to Grid (mitcad#4137): its step while the drawing's is on and
    // the drag is not free.
    let grid = if free {
        None
    } else {
        drawing.defaults.snapping_grid()
    };
    let id = c.annotation;
    let Some((si, on)) = drawing.find_annotation(id) else {
        return Ok(unsnapped);
    };
    // A text note, a line or an arc drawn outside the model: as dragged; a
    // text on the sheet's grid (mitcad#4137).
    let Some(view_id) = on else {
        // An annotation of what is drawn on the sheet (mitcad#5682): as a
        // view's annotation's drag snaps.
        let centers = drawing.defaults.center_dimension_text && !together;
        if let Some(value) = snap_moved_drawn(doc, drawing, si, id, delta, (free, centers), grid) {
            return Ok(value);
        }
        // An inspection item (mitcad#6963): a table onto the frame or the
        // title block, it and a fiducial on the grid.
        if drawing.find_inspection(id).is_some() {
            let dock = !free && !together;
            let snapped = snap_inspection_drag(doc, drawing, id, delta, dock, grid);
            return Ok(snapped.unwrap_or(unsnapped));
        }
        // A table of the design's parameters (mitcad#8220): as an
        // inspection table.
        if drawing.find_parameter_table(id).is_some() {
            let dock = !free && !together;
            let snapped = snap_parameter_drag(doc, drawing, id, delta, dock, grid);
            return Ok(snapped.unwrap_or(unsnapped));
        }
        let sheet = &drawing.sheets[si];
        let at = sheet
            .notes
            .iter()
            .find(|n| n.id == id)
            .map(|n| n.at)
            .or_else(|| text_at(drawing.sheet_sketch_item(si, id).as_slice(), id));
        return Ok(match (grid, at) {
            (Some(step), Some(at)) => on_the_grid(
                "move",
                grid::snap_drag(at, delta, [0.0, 0.0], step, [true, true]),
                step,
            ),
            _ => unsnapped,
        });
    };
    let Some(annotation) = drawing.sheets[si]
        .view(view_id)
        .and_then(|v| v.annotations.iter().find(|a| a.id == id))
    else {
        // A text drawn in a view (its place in the view's coordinates):
        // on its view's grid (mitcad#4137).
        let sheet = &drawing.sheets[si];
        if let Some(step) = grid
            && let Some(view) = sheet.view(view_id)
            && let Some(at) = text_at(&view.sketch, id)
        {
            let at = super::drawings::view_map(sheet, view).at(at);
            let to = grid::snap_drag(at, delta, view.place, step, [true, true]);
            return Ok(on_the_grid("move", to, step));
        }
        return Ok(unsnapped);
    };
    // A table whose box comes within reach of the sheet's frame or title
    // block: flush onto them, over the grid (mitcad#5473); a free drag
    // skips both, a selection dragged together keeps to the grid.
    if annotation.kind.is_table()
        && !free
        && !together
        && let Some(value) = snap_table_drag(doc, drawing, si, id, delta)
    {
        return Ok(value);
    }
    // A balloon goes on for its preview (mitcad#4558).
    if grid.is_none()
        && !(spaced(annotation.kind)
            || led(annotation.kind)
            || annotation.kind == AnnotationType::Balloon)
    {
        return Ok(unsnapped);
    }
    let origin = grid_origin(drawing, Some(view_id), annotation.kind);
    // A table on the sheet's grid, whatever its picks (mitcad#4137).
    if let (Some(step), Some(table)) = (grid, annotation.table.as_ref())
        && annotation.kind.is_table()
    {
        // A docked one from where the sheet draws it (mitcad#5473).
        let from = match table.dock {
            Some(_) => {
                let evaluated = doc.evaluate_views(drawing, si);
                drawn_table_place(doc, drawing, si, &evaluated, id).unwrap_or(table.place)
            }
            None => table.place,
        };
        let to = grid::snap_drag(from, delta, origin, step, [true, true]);
        return Ok(on_the_grid("move", to, step));
    }
    let evaluated = doc.evaluate_views(drawing, si);
    let Ok(view) = doc.view_at(drawing, si, &evaluated, view_id) else {
        return Ok(unsnapped);
    };
    // A broken one moves as dragged.
    let Ok(seen) = doc.annotation_seen(&view, annotation) else {
        return Ok(unsnapped);
    };
    if let Some(step) = grid
        && !spaced(annotation.kind)
        && !led(annotation.kind)
    {
        // A balloon's circle, a weld symbol's reference line, a finish
        // symbol on its view's grid (mitcad#4137).
        let frame = view.frame_with(drawing.defaults.text(annotation.height));
        match grid::snap_move(annotation, &seen, &frame, None, delta, origin, step) {
            Some(to) => {
                let mut placed = annotation.clone();
                annotate::moved(&mut placed, &seen, &frame, None, to);
                let mut value = on_the_grid("move", to, step);
                value["text_offset"] = json!(placed.text_offset);
                if let Some(preview) =
                    balloon_preview(doc, drawing, si, &evaluated, view_id, &view, &placed)
                {
                    value["preview"] = preview;
                }
                return Ok(value);
            }
            // A balloon the grid gives no place: where it is dragged, as
            // its drop puts it, with its preview (mitcad#4620).
            None if annotation.kind == AnnotationType::Balloon => {}
            None => return Ok(unsnapped),
        }
    }
    // A balloon off the grid (mitcad#4558): where it is dragged, with its
    // preview.
    if annotation.kind == AnnotationType::Balloon {
        let mut placed = annotation.clone();
        annotate::moved(&mut placed, &seen, &view.frame(), None, delta);
        let mut value = json!({
            "move": delta,
            "snapped": false,
            "text_offset": placed.text_offset,
        });
        if let Some(preview) =
            balloon_preview(doc, drawing, si, &evaluated, view_id, &view, &placed)
        {
            value["preview"] = preview;
        }
        return Ok(value);
    }
    if led(annotation.kind) {
        // Laid out with its own letters' height, as it is drawn.
        let frame = view.frame_with(drawing.defaults.text(annotation.height));
        let cells = frame_cells(doc, drawing, si, annotation);
        // While Snap to Grid is on (mitcad#4137): the 45 degree snap with
        // its text on the grid's line across the leader, else the angle
        // alone, else the text on its view's grid.
        let (snap, on_grid) = match grid {
            None if free => (None, false),
            Some(step) => {
                match grid::snap_leader(annotation, &seen, &frame, &cells, delta, origin, step) {
                    Some(snap) => (Some(snap), true),
                    None => (
                        annotate::snap_leader(annotation, &seen, &frame, &cells, delta),
                        false,
                    ),
                }
            }
            None => (
                annotate::snap_leader(annotation, &seen, &frame, &cells, delta),
                false,
            ),
        };
        let gridded = match (snap, grid) {
            (None, Some(step)) => {
                grid::snap_move(annotation, &seen, &frame, None, delta, origin, step)
            }
            _ => None,
        };
        let to = snap.map_or(gridded.unwrap_or(delta), |s| s.to);
        let mut placed = annotation.clone();
        annotate::moved(&mut placed, &seen, &frame, None, to);
        let mut value = json!({
            "move": to,
            "snapped": snap.is_some() || gridded.is_some(),
            "text_offset": placed.text_offset,
        });
        if let Some(snap) = snap {
            value["angle"] = json!(snap.angle);
        }
        if let Some(step) = grid
            && (on_grid || gridded.is_some())
        {
            value["grid"] = json!(step);
        }
        if annotation.kind == AnnotationType::HoleCallout
            && let Some((laid, _, _)) = doc.placed_layout(drawing, si, &view, &placed)
        {
            value["preview"] = json!({
                "group": group_json(&laid.group),
                "box": bounds_json(&laid.bounds),
            });
        }
        return Ok(value);
    }
    let frame = view.frame();
    // A linear, radius or diameter dimension's text from where it is
    // drawn, as the edit's drag has it (mitcad#2669, mitcad#3710).
    let words = matches!(
        annotation.kind,
        AnnotationType::Linear | AnnotationType::Radius | AnnotationType::Diameter
    )
    .then(|| doc.value_words(drawing, si, &view, annotation))
    .flatten();
    let lettered = view.frame_with(drawing.defaults.text(annotation.height));
    let mut from = None;
    let mut placed = annotation.clone();
    // A linear dimension dragged alone keeps its text in the middle, its
    // line's middle on the grid (mitcad#7441).
    let centered = grid
        .filter(|_| drawing.defaults.center_dimension_text && !together)
        .and_then(|step| {
            let words = words.as_ref();
            grid::move_centered(&mut placed, &seen, &lettered, words, delta, origin, step)
        });
    // On its view's grid while Snap to Grid is on, in place of the
    // spacing of the dimension before (mitcad#4137).
    let (to, snap) = match grid {
        Some(_) if centered.is_some() => (centered.unwrap_or(delta), None),
        Some(step) => {
            let to = match &words {
                Some(words) => grid::snap_move(
                    annotation,
                    &seen,
                    &lettered,
                    Some(words),
                    delta,
                    origin,
                    step,
                ),
                None => grid::snap_move(annotation, &seen, &frame, None, delta, origin, step),
            };
            (to.unwrap_or(delta), None)
        }
        None if free => (delta, None),
        None => {
            let snap = spacing::snap_move(annotation, &seen, &frame, delta, |family| {
                let (step, other) = doc.dimension_spacing(drawing, family, Some(id))?;
                from = Some(other);
                Some(step)
            });
            (snap.map_or(delta, |s| s.to), snap)
        }
    };
    match &words {
        _ if centered.is_some() => {}
        Some(words) => annotate::moved(&mut placed, &seen, &lettered, Some(words), to),
        None => annotate::moved(&mut placed, &seen, &frame, None, to),
    }
    let mut value = answer("move", to, &placed, &seen, &frame, snap.zip(from));
    if let Some(step) = grid {
        value["snapped"] = json!(true);
        value["grid"] = json!(step);
    }
    // The dimension itself where it goes, snapped or free (mitcad#3466):
    // the sheet draws it there in place of its whole box while it is
    // dragged.
    if let Some((laid, _, _)) = doc.placed_layout(drawing, si, &view, &placed) {
        value["preview"] = json!({
            "group": group_json(&laid.group),
            "box": bounds_json(&laid.bounds),
        });
    }
    Ok(value)
}

/// What a place or a drag snapped to the grid answers (mitcad#4137): the
/// place (`at`) or the drag (`move`), snapped, and the grid's step.
pub(super) fn on_the_grid(key: &str, to: P2, step: f64) -> Value {
    let mut value = json!({"snapped": true, "grid": step});
    value[key] = json!(to);
    value
}

/// A dragged balloon where it goes (mitcad#4558): its circle with its
/// number and its leader from its anchor, the drag preview the sheet draws
/// in place of the balloon until the drop; none for another annotation.
fn balloon_preview<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    evaluated: &Evaluated,
    view_id: u32,
    view: &ViewAt<'_>,
    placed: &ViewAnnotation,
) -> Option<Value> {
    if placed.kind != AnnotationType::Balloon {
        return None;
    }
    let laid = dragged_balloon(doc, drawing, si, evaluated, view_id, view, placed)?;
    Some(json!({
        "group": group_json(&laid.group),
        "box": bounds_json(&laid.bounds),
    }))
}

/// Where the grid an item snaps to runs through (mitcad#4137): its view's
/// place for an annotation or a text on a view; the sheet's origin for a
/// table, which is placed on the sheet, and for what is on no view.
fn grid_origin(drawing: &Drawing, view: Option<u32>, kind: AnnotationType) -> P2 {
    if kind.is_table() {
        return [0.0, 0.0];
    }
    view.and_then(|id| drawing.find_view(id))
        .map_or([0.0, 0.0], |(_, v)| v.place)
}

/// The place of a text drawn outside the model among `items`, by its id.
fn text_at(items: &[SketchItem], id: u32) -> Option<P2> {
    items.iter().find_map(|item| match item {
        SketchItem::Text { id: own, at, .. } if *own == id => Some(*at),
        _ => None,
    })
}

/// A view's drag as `edit_drawing_view` gives it, for `drawing_snap`
/// (mitcad#4137); its other fields are not looked at.
#[derive(Debug, Deserialize)]
pub(super) struct ViewMove {
    drawing: String,
    view: u32,
    #[serde(default, rename = "move")]
    shift: Option<P2>,
    /// Or a viewing arrow dragged along its leg (mitcad#5970).
    #[serde(default)]
    arrow_move: Option<ArrowStep>,
}

/// A section's or an auxiliary view's viewing arrow dragged along its leg
/// as `edit_drawing_view`'s `arrow_move` gives it: which (`end`) and how
/// far (`by`, sheet mm).
#[derive(Debug, Clone, Copy, Deserialize)]
pub(super) struct ArrowStep {
    end: usize,
    by: f64,
}

/// A viewing arrow's drag (mitcad#5970): while the drawing's Snap to Grid
/// is on and it is not free, in whole steps of its grid along its leg;
/// else as given. Answer: `{"arrow_move": {"end", "by"}, "snapped"}`, with
/// `grid` when snapped.
fn snap_arrow_moved<K: Kernel>(
    doc: &Document<K>,
    c: &ViewMove,
    arrow: ArrowStep,
    free: bool,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&c.drawing)?;
    let id = c.view;
    if drawing.find_view(id).is_none() {
        return Err(ApiError(format!("{} has no view {id}", drawing.name)));
    }
    if !arrow.by.is_finite() {
        return Err(ApiError(
            "an arrow's move is a number of millimeters".to_owned(),
        ));
    }
    let grid = if free {
        None
    } else {
        drawing.defaults.snapping_grid()
    };
    Ok(match grid {
        Some(step) => {
            // Whole steps; none at all is no move (not "-0").
            let by = grid::nearest(arrow.by, 0.0, step) + 0.0;
            json!({"arrow_move": {"end": arrow.end, "by": by}, "snapped": true, "grid": step})
        }
        None => json!({"arrow_move": {"end": arrow.end, "by": arrow.by}, "snapped": false}),
    })
}

/// A view's drag (mitcad#4137): while the drawing's Snap to Grid is on,
/// its place to the nearest point of the sheet's grid, an aligned view's
/// along its parent only (its other coordinate is its parent's); a linked
/// view's place too.
fn snap_view_moved<K: Kernel>(
    doc: &Document<K>,
    c: &ViewMove,
    free: bool,
) -> Result<Value, ApiError> {
    let Some(delta) = c.shift else {
        if let Some(arrow) = c.arrow_move {
            return snap_arrow_moved(doc, c, arrow, free);
        }
        return Err(ApiError(
            "drawing_snap snaps a drag: the command has no `move`".to_owned(),
        ));
    };
    let drawing = doc.find_drawing(&c.drawing)?;
    let id = c.view;
    let (place, axes) = if let Some((si, view)) = drawing.find_view(id) {
        let mut axes = [true, true];
        if let Some(k) = drawing.sheets[si].aligned_axis(id) {
            axes[k] = false;
        }
        // An auxiliary view on a slanted projection line (mitcad#5184)
        // slides along it: no grid point lies on it in general, so the
        // drag is not snapped; along a sheet axis, as a projected view.
        if let Some(d) = drawing.sheets[si].aligned_direction(id) {
            if d[1].abs() < 1e-9 {
                axes[1] = false;
            } else if d[0].abs() < 1e-9 {
                axes[0] = false;
            } else {
                axes = [false, false];
            }
        }
        (view.place, axes)
    } else if let Some((_, linked)) = drawing.find_linked(id) {
        (linked.place, [true, true])
    } else {
        return Err(ApiError(format!("{} has no view {id}", drawing.name)));
    };
    let grid = if free {
        None
    } else {
        drawing.defaults.snapping_grid()
    };
    Ok(match grid {
        Some(step) => on_the_grid(
            "move",
            grid::snap_drag(place, delta, [0.0, 0.0], step, axes),
            step,
        ),
        None => json!({"move": delta, "snapped": false}),
    })
}

/// A point of the sheet (mitcad#4635): while the drawing's Snap to Grid is
/// on and it is not free, the nearest point of the sheet's grid, or of its
/// view's (of the same step through the view's place) for a point drawn
/// in a view; `along` one sheet axis only that coordinate, the other as
/// given; with `slide` the place nearest it on the line along that
/// direction where the line crosses the grid's (mitcad#6124). Answer:
/// `{"at", "snapped", "grid"}`; while Snap to Grid is off or free, `at` as
/// given with `"snapped": false`.
fn snap_point<K: Kernel>(
    doc: &Document<K>,
    point: &SnapPoint,
    free: bool,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&point.drawing)?;
    if !point.at.iter().all(|v| v.is_finite()) {
        return Err(ApiError(
            "a point to snap is two numbers of millimeters".to_owned(),
        ));
    }
    if let Some(d) = point.slide {
        if point.along.is_some() {
            return Err(ApiError(
                "a point to snap keeps one coordinate or slides along a direction, not both"
                    .to_owned(),
            ));
        }
        let length = d[0].hypot(d[1]);
        if !length.is_finite() || length < 1e-9 {
            return Err(ApiError(
                "the direction a point to snap slides along has a length".to_owned(),
            ));
        }
    }
    let origin = match point.view {
        None => [0.0, 0.0],
        Some(id) => match (drawing.find_view(id), drawing.find_linked(id)) {
            (Some((_, view)), _) => view.place,
            (None, Some((_, linked))) => linked.place,
            (None, None) => {
                return Err(ApiError(format!("{} has no view {id}", drawing.name)));
            }
        },
    };
    let grid = if free {
        None
    } else {
        drawing.defaults.snapping_grid()
    };
    let Some(step) = grid else {
        return Ok(json!({"at": point.at, "snapped": false}));
    };
    if let Some(d) = point.slide {
        return Ok(on_the_grid(
            "at",
            grid::slide(point.at, d, origin, step),
            step,
        ));
    }
    let mut to = grid::on_grid(point.at, origin, step);
    match point.along {
        Some(SheetAxis::X) => to[1] = point.at[1],
        Some(SheetAxis::Y) => to[0] = point.at[0],
        None => {}
    }
    Ok(on_the_grid("at", to, step))
}
