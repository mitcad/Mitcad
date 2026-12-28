// SPDX-License-Identifier: MIT
//! Linked drawing views (mitcad#3661, `mitcad_model_drawing::def::LinkedView`;
//! reference/drawing-views.md, "Linked drawing views"): a view of a linked design's own
//! drawing placed on a sheet of this design, with its own place and scale.
//!
//! The view, its dimensions and its annotations stay defined in the linked
//! design, in its coordinates and with its own picks; they are drawn there,
//! from the design read from its file as it is now (read only, worked out
//! on a kernel of its own, as the drawing book reads it, mitcad#2448), and
//! moved onto this sheet. Edits saved to the source show on the next draw;
//! no source design changes. What is drawn is kept in the projection cache
//! by the file's text, the drawing, the view and the scale, so that a sheet
//! drawn again, or a linked view moved, reads the file only after it
//! changed.
//!
//! The command `add_linked_drawing_view` places one; `edit_drawing_view`
//! moves, scales, hides and shows it and `delete_drawing_view` takes it
//! away, as for any view. The query `linked_drawing_views` lists the linked
//! designs with their drawings and views to choose from.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawings::{
    BROKEN_BOX, DrawingsOps, NOT_CACHED, ScaleInput, cache_only, clear_of, scale_notation_of,
    scale_value, view_area,
};
use mitcad_model::Document;
use mitcad_model::drawing::def::DrawingUid;
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::Kernel;
use mitcad_model::{BookSource, SourceDrawing};
use mitcad_model_drawing::DrawingCache;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::group_bounds;
use mitcad_model_drawing::compose::{Bounds, KeptStrokes};
use mitcad_model_drawing::def::{Drawing, DrawingSheet, LinkedView, ViewKind};
use mitcad_model_drawing::internal::LinkedDrawn;
use mitcad_model_drawing::sheet::{Group, Item};

/// `add_linked_drawing_view`: a view of a linked design's drawing on a
/// sheet of this design.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddLinkedViewCommand {
    /// The drawing of this design, and its sheet, that shows it.
    drawing: String,
    #[serde(default)]
    sheet: usize,
    /// The linked design: its link's path as the `linked_drawing_views`
    /// query lists it (`source`).
    source: String,
    /// The drawing in that design (`D2`) and the view in it.
    source_drawing: String,
    source_view: u32,
    /// Where the view's middle goes on the sheet; in the sheet's middle,
    /// clear of the other views, when left out.
    #[serde(default)]
    at: Option<P2>,
    /// `"1:2"`, `"2:1"`, an architectural scale (`"5/8\" = 1'"`, which it
    /// keeps, mitcad#5188) or a number; the view's own scale in its drawing
    /// when left out (or `"parent"`).
    #[serde(default)]
    scale: Option<Value>,
    /// This design's folder; left out, the folder it was read from.
    #[serde(default)]
    base: Option<String>,
    /// Its place on the sheet's grid while the drawing's Snap to Grid is
    /// on (mitcad#4137), as a dragged linked view's.
    #[serde(default)]
    on_grid: bool,
    /// `source` is a design that uses this one (mitcad#5815: the assembly
    /// a Drawing Only design is for, as the `linked_drawing_views` query
    /// lists it with `containing`), not one linked here: its file, relative
    /// to this design's folder, read only.
    #[serde(default)]
    containing: bool,
}

/// The groups a linked view's own drawing draws that are not of the view:
/// the sheet's frame, title block, revision table and hole table.
const NOT_OF_THE_VIEW: [&str; 7] = [
    "title-block",
    "frame",
    "zones",
    "revision-table",
    "hole-table",
    "hole-row",
    "hole-datum",
];

/// A linked view drawn in its design at `scale` (None: its own), with its
/// anchor at the sheet's origin, or why it cannot be (its design is no
/// longer linked or cannot be read, its drawing or view is gone, or it
/// cannot be drawn there). From the cache when its design's file is as it
/// was; while the `drawing` query draws only from the cache, one not kept
/// is [`NOT_CACHED`].
pub(super) fn linked_drawn<K: Kernel>(
    doc: &Document<K>,
    linked: &LinkedView,
    base: Option<&Path>,
) -> Result<Arc<LinkedDrawn>, String> {
    let file = view_file(doc, linked, base)?;
    let label = file_label(&file);
    let text = std::fs::read_to_string(&file).map_err(|e| format!("cannot read {label} ({e})"))?;
    let mut fp = Fingerprint::new("linked-drawing-view-v1");
    fp.str(&text)
        .str(&linked.drawing.to_string())
        .u32(linked.view)
        .option(linked.scale, |fp, s| {
            fp.f64(s);
        })
        // Its architectural notation (mitcad#5188), which a detail's
        // label drawn with it writes.
        .option(linked.scale_notation_text(), |fp, n| {
            fp.str(&n);
        });
    let key = fp.finish();
    if let Some(kept) = doc.drawing_cache().linked_view(key) {
        return Ok(kept);
    }
    if cache_only() {
        return Err(NOT_CACHED.to_owned());
    }
    let kernel = doc
        .kernel()
        .fork()
        .ok_or_else(|| "this design's geometry kernel cannot draw linked views".to_owned())?;
    let mut source = Document::from_json_at(&text, &file, kernel)
        .map_err(|e| format!("cannot read {label}: {e}"))?;
    source.set_monitor(doc.monitor().cloned());
    source
        .try_recompute()
        .map_err(|e| format!("cannot work out {label}: {e}"))?;
    let drawn = Arc::new(draw_in_source(&source, linked, &label)?);
    doc.drawing_cache()
        .keep_linked_view(key, Arc::clone(&drawn));
    Ok(drawn)
}

/// The file a linked view's design is read from: a linked design's by its
/// link, a design that uses this one (`containing`, mitcad#5815) by its
/// path alone.
fn view_file<K: Kernel>(
    doc: &Document<K>,
    linked: &LinkedView,
    base: Option<&Path>,
) -> Result<PathBuf, String> {
    if linked.containing {
        doc.using_design_file(&linked.source, base)
    } else {
        doc.linked_design_file(linked.component, &linked.source, base)
    }
}

/// The file name of a path, for words.
fn file_label(file: &Path) -> String {
    file.file_name()
        .and_then(|n| n.to_str())
        .map_or_else(|| file.display().to_string(), str::to_owned)
}

/// A linked view drawn in its own design `source` (`label` its file's
/// name): its sheet alone with the views it comes from hidden (worked out,
/// as a view drawn from them needs, but not drawn), the view at the origin at
/// its scale, nothing of the sheet's own (its notes, lines, hole table,
/// frame and title block).
fn draw_in_source<K: Kernel>(
    source: &Document<K>,
    linked: &LinkedView,
    label: &str,
) -> Result<LinkedDrawn, String> {
    let named = linked.label();
    let drawing = source
        .drawings()
        .iter()
        .find(|d| d.uid == linked.drawing)
        .ok_or_else(|| format!("{named} is no longer in {label}"))?;
    let (si, view) = drawing
        .find_view(linked.view)
        .ok_or_else(|| format!("{named} is no longer in {} of {label}", drawing.name))?;
    let sheet = &drawing.sheets[si];
    let scale = linked.scale.unwrap_or_else(|| sheet.scale(view.id));
    // Its architectural notation (mitcad#5188): the one chosen for it
    // here, else its view's own in its drawing (a ratio chosen here has
    // none).
    let scale_notation = if linked.scale.is_some() {
        linked.scale_notation_text()
    } else {
        sheet.scale_notation(view.id)
    };
    let mut alone = DrawingSheet::clone(sheet);
    // The view and the views it comes from, which it is worked out from.
    let mut lineage = vec![view.id];
    let mut parent = view.kind.parent();
    while let Some(p) = parent.filter(|p| !lineage.contains(p)) {
        lineage.push(p);
        parent = sheet.known_view(p).and_then(|v| v.kind.parent());
    }
    alone.views.retain(|v| lineage.contains(&v.id));
    // Those of its drawing's other sheets too (mitcad#6961), which its label
    // here does not name: they are sheets of another drawing.
    alone.elsewhere.retain(|e| lineage.contains(&e.view.id));
    for e in &mut alone.elsewhere {
        e.reference.clear();
    }
    // Its label says no scale its sheet here does not know of
    // (mitcad#6965): a detail's own always does.
    let own_label = alone.named_label(view.id);
    let unnamed = own_label.is_none();
    for v in &mut alone.views {
        v.hidden = v.id != view.id;
        // Each keeps the scale it has on its sheet, whose first base view
        // may not be with it.
        v.sheet_scale = false;
        if v.id == view.id {
            if !matches!(v.kind, ViewKind::Detail { .. }) {
                v.label.clone_from(&own_label);
            }
            v.place = [0.0, 0.0];
            v.scale = Some(scale);
            v.scale_notation = scale_notation.clone();
        }
    }
    alone.notes.clear();
    alone.legacy_sketch.clear();
    alone.paper = None;
    alone.linked.clear();
    // Inspection items are their own drawing's (mitcad#6963).
    alone.inspection = Default::default();
    alone.template = None;
    alone.annotations.hole_table = false;
    alone.annotations.sketch_dimensions = false;
    let probe = Drawing {
        sheets: vec![alone.into()],
        revisions: Vec::new(),
        ..Drawing::clone(drawing)
    };
    let drawn = source
        .draw_sheet(&probe, 0, None)
        .map_err(|e| format!("cannot draw {named} in {label}: {e}"))?;
    if let Some(e) = drawn.evaluated.errors.get(&view.id) {
        return Err(format!("{named} cannot be drawn in {label}: {e}"));
    }
    let groups: Vec<Group> = drawn
        .composed
        .sheet
        .groups
        .into_iter()
        .filter(|g| !NOT_OF_THE_VIEW.contains(&g.class))
        .filter(|g| !(unnamed && g.class == "view-label"))
        .collect();
    let mut bounds = Bounds::empty();
    for g in &groups {
        let b = group_bounds(g);
        if !b.is_empty() {
            bounds.add(b.min);
            bounds.add(b.max);
        }
    }
    // The warnings of the view and of its annotations, as its design says
    // them, without its id there.
    let own = format!("view {}: ", view.id);
    let warnings = drawn
        .composed
        .warnings
        .iter()
        .filter_map(|w| w.strip_prefix(&own).map(str::to_owned))
        .collect();
    // Its strokes left off where it is shaded with Edges off (mitcad#4720):
    // kept for the line work of the sheet that shows it, as for a view of
    // that sheet's own design.
    let kept_strokes = drawn
        .composed
        .kept_strokes
        .into_iter()
        .filter(|k| {
            groups
                .iter()
                .any(|g| g.class == "view" && g.id.as_deref() == Some(k.group.as_str()))
        })
        .collect();
    Ok(LinkedDrawn {
        groups,
        bounds,
        drawing: drawing.name.clone(),
        kind: view.kind.key().to_owned(),
        label: own_label,
        model_space: view.model_space_number,
        sheet: si,
        scale,
        scale_notation,
        warnings,
        kept_strokes,
    })
}

/// A linked view's groups drawn on its sheet: moved to its place, each
/// group's id `L<id>` so that the application tells them from the sheet's
/// own views and annotations.
pub(super) fn placed_groups(linked: &LinkedView, drawn: &LinkedDrawn) -> Vec<Group> {
    let by = linked.place;
    drawn
        .groups
        .iter()
        .map(|g| {
            let mut placed = g.clone();
            placed.id = Some(format!("L{}", linked.id));
            for item in &mut placed.items {
                move_item(item, by);
            }
            placed
        })
        .collect()
}

/// A linked view's strokes its design leaves off the sheet where it is
/// shaded with Edges off (mitcad#4720), moved to its place and put under
/// its view group's id `L<id>` ([`placed_groups`]), where the sheet's line
/// work for the DXF and the DWG puts them back.
pub(super) fn placed_kept_strokes(linked: &LinkedView, drawn: &LinkedDrawn) -> Vec<KeptStrokes> {
    let by = linked.place;
    drawn
        .kept_strokes
        .iter()
        .map(|k| {
            let mut items = k.items.clone();
            for item in &mut items {
                move_item(item, by);
            }
            KeptStrokes {
                group: format!("L{}", linked.id),
                at: k.at,
                items,
            }
        })
        .collect()
}

fn move_item(item: &mut Item, by: P2) {
    let moved = |p: &mut P2| {
        p[0] += by[0];
        p[1] += by[1];
    };
    match item {
        Item::Line { a, b, .. } => {
            moved(a);
            moved(b);
        }
        Item::Arc { center, .. } => moved(center),
        Item::Polyline { points, .. } | Item::Fill { points } => points.iter_mut().for_each(moved),
        Item::Shade { points, paint } => {
            points.iter_mut().for_each(moved);
            *paint = paint.mapped(|p| [p[0] + by[0], p[1] + by[1]]);
        }
        Item::Text { at, .. } | Item::Image { at, .. } => moved(at),
    }
}

/// Its box on the sheet: what it draws, moved to its place.
pub(super) fn sheet_box(linked: &LinkedView, drawn: &LinkedDrawn) -> Option<[P2; 2]> {
    let b = &drawn.bounds;
    (!b.is_empty()).then(|| {
        let p = linked.place;
        [
            [b.min[0] + p[0], b.min[1] + p[1]],
            [b.max[0] + p[0], b.max[1] + p[1]],
        ]
    })
}

/// A linked view as the `drawing` query lists it among its sheet's views:
/// type `linked`, where its design, drawing and view are, how it is
/// placed, and what it draws (its box and group) or why it cannot be drawn
/// (`error`, `broken`, a box at its place to pick and delete it).
pub(super) fn linked_view_json<K: Kernel>(
    doc: &Document<K>,
    linked: &LinkedView,
    drawn: Option<&Result<Arc<LinkedDrawn>, String>>,
) -> Value {
    let file = view_file(doc, linked, None).ok();
    let mut value = json!({
        "id": linked.id,
        "type": "linked",
        "parent": Value::Null,
        "place": linked.place,
        "own_scale": linked.scale.is_some(),
        "hidden": linked.hidden,
        "label": linked.label(),
        // Where it is defined (mitcad#3661): the linked component, its
        // link's path and the file it is followed to, the drawing and the
        // view there.
        "component": linked.component,
        "source": linked.source,
        "file": file.as_ref().map(|f| f.display().to_string()),
        "source_drawing": linked.drawing,
        "source_view": linked.view,
        "source_sheet": Value::Null,
        "annotations": [],
        "sketch": [],
    });
    // A view of a design that uses this one (mitcad#5815).
    if linked.containing {
        value["containing"] = json!(true);
    }
    match drawn {
        Some(Ok(d)) => {
            value["scale"] = json!(d.scale);
            // An architectural scale as it was chosen (mitcad#5188), else
            // its ratio.
            value["scale_text"] = json!(
                d.scale_notation
                    .clone()
                    .unwrap_or_else(|| mitcad_model_drawing::scale_text(d.scale))
            );
            value["source_name"] = json!(d.drawing);
            value["source_kind"] = json!(d.kind);
            value["source_label"] = json!(d.label);
            value["source_sheet"] = json!(d.sheet);
            // Its view a model space view (mitcad#5591): its Source line
            // names it Model Space View with its number there (mitcad#6105).
            if let Some(number) = d.model_space {
                value["source_model_space"] = json!(true);
                value["source_model_space_number"] = json!(number);
            }
            if !d.warnings.is_empty() {
                value["warnings"] = json!(d.warnings);
            }
            if !linked.hidden {
                value["box"] = json!(sheet_box(linked, d));
                value["group"] = json!(format!("L{}", linked.id));
            }
        }
        Some(Err(e)) => {
            value["error"] = json!(e);
            value["broken"] = json!(true);
            if let Some(scale) = linked.scale {
                value["scale"] = json!(scale);
                value["scale_text"] = json!(
                    linked
                        .scale_notation_text()
                        .unwrap_or_else(|| mitcad_model_drawing::scale_text(scale))
                );
            }
            if !linked.hidden {
                let p = linked.place;
                let h = BROKEN_BOX / 2.0;
                value["box"] = json!([[p[0] - h, p[1] - h], [p[0] + h, p[1] + h]]);
            }
        }
        None => {}
    }
    value
}

/// `add_linked_drawing_view`: the view placed with its middle at `at` (or
/// in the sheet's middle, clear of the other views), at its own scale or
/// the one given; refused when its design is not linked here or cannot be
/// read, or its drawing or view is not there. One undo step.
pub(super) fn add_linked_view<K: Kernel>(
    doc: &mut Document<K>,
    c: AddLinkedViewCommand,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(&c.drawing)?.clone();
    if old.cut_sheet.is_some() {
        return Err(ApiError(format!(
            "{} is a cut sheet: it shows components, not views",
            old.name
        )));
    }
    let si = c.sheet;
    let sheet = old
        .sheets
        .get(si)
        .ok_or_else(|| ApiError(format!("{} has no sheet {si}", old.name)))?;
    let base = c.base.as_deref().map(PathBuf::from);
    let source = c.source.trim();
    // The linked component that holds the design, by the path its link
    // saves or the file it is followed to.
    let wanted = {
        let path = Path::new(source);
        let path = match (&base, path.is_relative()) {
            (Some(b), true) => b.join(path),
            _ => path.to_path_buf(),
        };
        std::fs::canonicalize(path).ok()
    };
    // A design that uses this one (mitcad#5815): by its file alone, which
    // must be there; no link is made to it.
    let (component, kept) = if c.containing {
        doc.using_design_file(source, base.as_deref())
            .map_err(ApiError)?;
        (None, source.to_owned())
    } else {
        let found = doc
            .link_states(base.as_deref())
            .into_iter()
            .find(|l| {
                l.path == source
                    || (wanted.is_some()
                        && l.file.as_ref().and_then(|f| std::fs::canonicalize(f).ok()) == wanted)
            })
            .ok_or_else(|| {
                ApiError(format!(
                    "{} is not a design linked in this design: insert it as a linked component \
                     first",
                    Path::new(source)
                        .file_name()
                        .and_then(|n| n.to_str())
                        .unwrap_or(source)
                ))
            })?;
        (Some(found.component), found.path)
    };
    let drawing: DrawingUid = c.source_drawing.parse().map_err(ApiError)?;
    let scale = match c.scale.as_ref().map(scale_value).transpose()? {
        None | Some(ScaleInput::Parent) => None,
        Some(ScaleInput::Given(s)) => Some(s),
        Some(ScaleInput::Fit | ScaleInput::Sheet) => {
            return Err(ApiError(
                "a linked view's scale is a ratio or a number, or its own drawing's (\"parent\")"
                    .to_owned(),
            ));
        }
    };
    // An architectural scale keeps its notation (mitcad#5188).
    let scale_notation = c
        .scale
        .as_ref()
        .and_then(scale_notation_of)
        .filter(|_| scale.is_some());
    let id = old.next_view_id();
    let mut linked = LinkedView {
        id,
        component,
        containing: c.containing,
        source: kept,
        drawing,
        view: c.source_view,
        place: [0.0, 0.0],
        scale,
        scale_notation,
        name: String::new(),
        hidden: false,
    };
    let drawn = linked_drawn(doc, &linked, base.as_deref()).map_err(ApiError)?;
    linked.name = match &drawn.label {
        Some(label) => format!("{}, {label}", drawn.drawing),
        None => format!("{}, view {}", drawn.drawing, linked.view),
    };
    let b = drawn.bounds;
    if b.is_empty() {
        return Err(ApiError(format!("{} would show nothing", linked.name)));
    }
    let size = [b.width(), b.height()];
    let middle = match c.at {
        Some(at) => at,
        None => {
            let (lo, hi) = view_area(sheet);
            let target = [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0];
            let boxes: Vec<Bounds> = doc
                .evaluate_views(&old, si)
                .views
                .iter()
                .map(|v| v.sheet_box())
                .filter(|b| !b.is_empty())
                .chain(sheet.linked.iter().filter_map(|l| {
                    let d = linked_drawn(doc, l, base.as_deref()).ok()?;
                    let [min, max] = sheet_box(l, &d)?;
                    Some(Bounds { min, max })
                }))
                .collect();
            clear_of(&boxes, (lo, hi), target, size, [1.0, 0.0], true)
        }
    };
    let center = b.center();
    linked.place = [middle[0] - center[0], middle[1] - center[1]];
    // Snap to Grid (mitcad#4137): its place on the sheet's grid.
    if c.on_grid
        && let Some(step) = old.defaults.snapping_grid()
    {
        linked.place = mitcad_model_drawing::grid::on_grid(linked.place, [0.0, 0.0], step);
    }
    let mut changed = old.clone();
    changed.sheets[si].linked.push(linked);
    changed.check().map_err(ApiError)?;
    doc.set_drawing(old.uid, format!("Add view {id} to {}", old.name), changed)?;
    Ok(json!({"drawing": old.uid, "sheet": si, "view": id}))
}

/// `edit_drawing_view` of a linked view: moved (`place`, `move`), scaled
/// (`scale`; `"parent"` its own drawing's), hidden or shown again; the
/// rest of a view's fields are its own drawing's, refused here. One undo
/// step.
#[allow(clippy::too_many_arguments)]
pub(super) fn edit_linked_view<K: Kernel>(
    doc: &mut Document<K>,
    old: &Drawing,
    id: u32,
    place: Option<P2>,
    shift: Option<P2>,
    scale: Option<&Value>,
    hidden: Option<bool>,
    other: bool,
) -> Result<Value, ApiError> {
    if other {
        return Err(ApiError(format!(
            "view {id} is a view of a linked design's drawing: it is moved, scaled, hidden or \
             deleted here, and edited in its own drawing"
        )));
    }
    let (si, _) = old
        .find_linked(id)
        .ok_or_else(|| ApiError(format!("{} has no view {id}", old.name)))?;
    let mut changed = old.clone();
    let sheet = &mut changed.sheets[si];
    let i = sheet.linked.iter().position(|l| l.id == id).expect("found");
    let view = &mut sheet.linked[i];
    if let Some(p) = place {
        view.place = p;
    }
    if let Some(d) = shift {
        view.place = [view.place[0] + d[0], view.place[1] + d[1]];
    }
    let moved = place.is_some() || shift.is_some();
    if let Some(scale) = scale {
        view.scale = match scale_value(scale)? {
            ScaleInput::Parent => None,
            ScaleInput::Given(s) => Some(s),
            ScaleInput::Fit | ScaleInput::Sheet => {
                return Err(ApiError(
                    "a linked view's scale is a ratio or a number, or its own drawing's \
                     (\"parent\")"
                        .to_owned(),
                ));
            }
        };
        // An architectural scale keeps its notation (mitcad#5188); any
        // other scale writes its ratio.
        view.scale_notation = scale_notation_of(scale).filter(|_| view.scale.is_some());
    }
    if let Some(h) = hidden {
        view.hidden = h;
    }
    let label = match (moved, scale.is_some(), hidden) {
        (true, false, None) => format!("Move view {id} of {}", old.name),
        (false, false, Some(true)) => format!("Hide view {id} of {}", old.name),
        (false, false, Some(false)) => format!("Show view {id} of {}", old.name),
        _ => format!("Edit view {id} of {}", old.name),
    };
    doc.set_drawing(old.uid, label, changed)?;
    Ok(json!({"drawing": old.uid, "view": id}))
}

/// `delete_drawing_view` of a linked view: it alone goes; its design and
/// drawing stay as they are. One undo step.
pub(super) fn delete_linked_view<K: Kernel>(
    doc: &mut Document<K>,
    old: &Drawing,
    id: u32,
) -> Result<Value, ApiError> {
    let (si, _) = old
        .find_linked(id)
        .ok_or_else(|| ApiError(format!("{} has no view {id}", old.name)))?;
    let mut changed = old.clone();
    changed.sheets[si].linked.retain(|l| l.id != id);
    doc.set_drawing(
        old.uid,
        format!("Delete view {id} of {}", old.name),
        changed,
    )?;
    Ok(json!({"drawing": old.uid, "deleted": [id]}))
}

fn source_json(source: &BookSource) -> Value {
    let drawings: Vec<Value> = source.drawings.iter().map(drawing_json).collect();
    let mut value = json!({
        "source": source.source,
        "design": source.label,
        "file": source.file.as_ref().map(|f| f.display().to_string()),
        "components": source.components,
        "drawings": drawings,
    });
    if let Some(problem) = &source.problem {
        value["problem"] = json!(problem);
    }
    value
}

fn drawing_json(d: &SourceDrawing) -> Value {
    let views: Vec<Value> = d
        .views
        .iter()
        .map(|v| {
            let mut value = json!({"view": v.id, "type": v.kind, "sheet": v.sheet,
                                   "sheet_name": v.sheet_name, "label": v.label});
            // A model space view (mitcad#5591), named Model Space View with
            // its number (mitcad#6105).
            if let Some(number) = v.model_space {
                value["model_space"] = json!(true);
                value["model_space_number"] = json!(number);
            }
            value
        })
        .collect();
    json!({"drawing": d.uid, "name": d.name, "component_name": d.component, "sheets": d.sheets,
           "views": views})
}

/// The `linked_drawing_views` query (mitcad#3661, Insert Drawing View…):
/// each linked design once (not this design's own drawings), read from its
/// file as it is now, with its drawings and each drawing's views; a design
/// that cannot be read with its problem. Given this design's own `file`,
/// after them each design of its project that links this one
/// (mitcad#5815: the assemblies a Drawing Only design is for), with
/// `containing` and its path relative to this design's folder as `source`.
pub(super) fn sources_json<K: Kernel>(
    doc: &Document<K>,
    base: Option<&str>,
    file: Option<&str>,
) -> Value {
    let base = base.map(PathBuf::from);
    let sources = doc.drawing_book_sources(base.as_deref());
    let mut listed: Vec<Value> = sources
        .iter()
        .filter(|s| s.source.is_some())
        .map(source_json)
        .collect();
    let own = file.map(str::trim).filter(|f| !f.is_empty());
    for using in own.map_or_else(Vec::new, |own| doc.designs_using(Path::new(own))) {
        let drawings: Vec<Value> = using.drawings.iter().map(drawing_json).collect();
        listed.push(json!({
            "source": using.path,
            "design": using.label,
            "file": using.file.display().to_string(),
            "components": using.components,
            "containing": true,
            "drawings": drawings,
        }));
    }
    json!({ "sources": listed })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_command_reads_its_fields_and_refuses_others() {
        let c: AddLinkedViewCommand = serde_json::from_value(json!({
            "drawing": "D1", "sheet": 1, "source": "part.mitcad", "source_drawing": "D2",
            "source_view": 3, "at": [100, 80], "scale": "1:2"
        }))
        .unwrap();
        assert_eq!(c.sheet, 1);
        assert_eq!(c.source_view, 3);
        assert_eq!(c.at, Some([100.0, 80.0]));
        assert!(!c.on_grid);
        // Snap to Grid (mitcad#4137): its place on the sheet's grid.
        let c: AddLinkedViewCommand = serde_json::from_value(json!({
            "drawing": "D1", "source": "part.mitcad", "source_drawing": "D2",
            "source_view": 3, "on_grid": true
        }))
        .unwrap();
        assert!(c.on_grid);
        let error = serde_json::from_value::<AddLinkedViewCommand>(json!({
            "drawing": "D1", "source": "part.mitcad", "source_drawing": "D2", "source_view": 3,
            "frame": "component"
        }))
        .unwrap_err()
        .to_string();
        assert!(error.contains("unknown field `frame`"), "{error}");
    }

    #[test]
    fn its_groups_move_to_its_place_with_its_id() {
        let mut g = Group::new("view");
        g.id = Some("view-1".to_owned());
        g.line(
            mitcad_model_drawing::sheet::Pen::Thick,
            [0.0, 0.0],
            [10.0, 0.0],
        );
        g.text(
            [1.0, 2.0],
            3.5,
            0.0,
            mitcad_model_drawing::sheet::Anchor::Start,
            "A",
        );
        let drawn = LinkedDrawn {
            groups: vec![g],
            bounds: Bounds {
                min: [0.0, 0.0],
                max: [10.0, 5.0],
            },
            drawing: "Drawing1".to_owned(),
            kind: "base".to_owned(),
            label: None,
            model_space: None,
            sheet: 0,
            scale: 1.0,
            scale_notation: None,
            warnings: Vec::new(),
            kept_strokes: vec![KeptStrokes {
                group: "view-1".to_owned(),
                at: 0,
                items: vec![Item::Line {
                    pen: mitcad_model_drawing::sheet::Pen::Thin,
                    a: [0.0, 5.0],
                    b: [10.0, 5.0],
                }],
            }],
        };
        let linked = LinkedView {
            id: 7,
            component: None,
            containing: false,
            source: "part.mitcad".to_owned(),
            drawing: DrawingUid(1),
            view: 1,
            place: [100.0, 50.0],
            scale: None,
            scale_notation: None,
            name: String::new(),
            hidden: false,
        };
        let placed = placed_groups(&linked, &drawn);
        assert_eq!(placed[0].id.as_deref(), Some("L7"));
        assert_eq!(
            placed[0].items[0],
            Item::Line {
                pen: mitcad_model_drawing::sheet::Pen::Thick,
                a: [100.0, 50.0],
                b: [110.0, 50.0]
            }
        );
        assert_eq!(
            sheet_box(&linked, &drawn),
            Some([[100.0, 50.0], [110.0, 55.0]])
        );
        // Its strokes left off with Edges off (mitcad#4720): moved with
        // it, under its group's id, where they go in the group.
        assert_eq!(
            placed_kept_strokes(&linked, &drawn),
            vec![KeptStrokes {
                group: "L7".to_owned(),
                at: 0,
                items: vec![Item::Line {
                    pen: mitcad_model_drawing::sheet::Pen::Thin,
                    a: [100.0, 55.0],
                    b: [110.0, 55.0],
                }],
            }]
        );
    }
}
