// SPDX-License-Identifier: MIT
//! Assembly instructions (mitcad#7285; `reference/drawing-views.md`,
//! "Assembly instructions"): the command `add_assembly_instructions` makes
//! a drawing of an exploded view with a cover, a parts page and a page for
//! each step, in one undo step.
//!
//! The drawing is an ordinary one: its pages are sheets with base and
//! detail views and text notes. What the design asks for is worked out by
//! [`plan`] and made into sheets by [`pages`], when the drawing is made and
//! again after every command that changed the document ([`PagesBefore`]),
//! within the command's own undo step; what the user did on a page stays
//! (`mitcad_model::drawing::instructions_def`).

mod layout;
mod pages;
mod plan;

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::drawing_templates::template_choice;
use super::drawings::{DrawingsOps, Evaluated};
use mitcad_model::Document;
use mitcad_model::exchange::unique_name;
use mitcad_model::ids::{BodyUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::{Drawing, DrawingDefaults, DrawingSheet, DrawingUid, SubjectBody};
use mitcad_model_drawing::instructions_def::{InstructionWords, Instructions, PageKind};
use mitcad_model_drawing::review_def::{Placed, covers};
use mitcad_model_drawing::sheet::{Group, Item, Pen};
use mitcad_model_drawing::{Orientation, SheetSize};

/// `add_assembly_instructions`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddInstructions {
    /// The exploded view, by its name: its last step is the first thing
    /// put in place.
    explode: String,
    /// The drawing's name; the component's with "Instructions" when left
    /// out.
    #[serde(default)]
    name: Option<String>,
    /// The pages' size and orientation: A4, portrait, when left out.
    #[serde(default)]
    size: Option<SheetSize>,
    #[serde(default)]
    orientation: Option<Orientation>,
    /// 1 (when left out), 2, 4 or 6.
    #[serde(default)]
    steps_per_page: Option<u8>,
    /// Both made when left out.
    #[serde(default)]
    parts_page: Option<bool>,
    #[serde(default)]
    cover: Option<bool>,
    /// The texts of the pages in another language than English.
    #[serde(default)]
    words: Option<InstructionWords>,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum InstructionsCommand {
        "add_assembly_instructions" => Add(Box<AddInstructions>),
    }
}

/// Told when a component no step moves is added after the pages were made.
const UNPLACED: &str = "a component added to the design is moved by no step of the exploded view: \
                        the assembly instructions show it in place from the start";
/// Told on the first page of the steps for as long as it is so.
const UNPLACED_PAGE: &str = "components added after the instructions were made are moved by no \
                             step of the exploded view: every step shows them in place from the \
                             start";

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: InstructionsCommand,
) -> Result<Value, ApiError> {
    match command {
        InstructionsCommand::Add(c) => add(doc, *c),
    }
}

fn making<'a>(
    made: &'a Instructions,
    before: &'a [SubjectBody],
) -> Result<pages::Making<'a>, ApiError> {
    // The built-in template without a frame and a title block.
    let template = template_choice(&json!("blank"))?
        .ok_or_else(|| ApiError("the blank drawing template is missing".to_owned()))?;
    Ok(pages::Making {
        made,
        before,
        template,
    })
}

fn add<K: Kernel>(doc: &mut Document<K>, c: AddInstructions) -> Result<Value, ApiError> {
    let view = doc.explode_view(&c.explode)?;
    let component = view.component;
    if view.steps.is_empty() {
        return Err(ApiError(
            "the exploded view has no steps yet: add its steps or use Auto Explode, then make \
             the instructions"
                .to_owned(),
        ));
    }
    let explode = view.name.clone();
    let placed = doc.component_placements(component).unwrap_or_default();
    let (shown, hidden): (Vec<&Placed>, Vec<&Placed>) = placed.iter().partition(|p| p.shown);
    if shown.is_empty() {
        return Err(ApiError(
            "the 3D view shows no bodies to make instructions of: show the design first".to_owned(),
        ));
    }
    let recorded = |of: Vec<&Placed>| of.into_iter().map(Placed::subject_body).collect();
    let mut made = Instructions {
        explode,
        size: c.size.unwrap_or(SheetSize::A4),
        orientation: c.orientation.unwrap_or(Orientation::Portrait),
        steps_per_page: c.steps_per_page.unwrap_or(1),
        parts_page: c.parts_page.unwrap_or(true),
        cover: c.cover.unwrap_or(true),
        words: c.words.unwrap_or_default(),
        steps: Vec::new(),
        bodies: recorded(shown),
        unplaced: Vec::new(),
        hidden: recorded(hidden),
    };
    made.check().map_err(ApiError)?;
    let name = match c.name.as_deref().map(str::trim) {
        Some(name) if !name.is_empty() => name.to_owned(),
        _ => {
            let mut taken: BTreeSet<String> = doc
                .drawings()
                .iter()
                .filter(|d| d.component == component)
                .map(|d| d.name.clone())
                .collect();
            let of = doc.assembly().name(component);
            unique_name(&format!("{of} Instructions"), &mut taken)
        }
    };
    let blank = Drawing {
        uid: DrawingUid(0),
        name,
        component,
        sheets: Vec::new(),
        revisions: Vec::new(),
        exported: 0,
        defaults: DrawingDefaults::default(),
        cut_sheet: None,
        instructions: None,
        drafting: Default::default(),
    };
    let design = plan::Design::of(doc, &blank, &made)?;
    let planned = design.plan(&blank, &made);
    made.steps = design.order();
    let drawing = making(&made, &[])?.make(&blank, planned);
    let uid = doc.add_drawing(drawing)?;
    let added = doc.find_drawing(&uid.to_string())?;
    let mut answer = json!({
        "drawing": uid,
        "name": added.name,
        "component": component,
        "sheets": added
            .sheets
            .iter()
            .enumerate()
            .map(|(si, sheet)| json!({
                "sheet": si,
                "name": sheet.name,
                "page": sheet.page.as_ref().map(|p| p.kind.key()),
            }))
            .collect::<Vec<_>>(),
        "steps": steps_json(&design, added),
    });
    let warnings = hidden_steps(doc, &design, added);
    if !warnings.is_empty() {
        tell(&mut answer, &warnings);
    }
    Ok(answer)
}

/// The view that shows a step on its page, with its sheet; None when the
/// user deleted it.
fn step_view(drawing: &Drawing, step: u32) -> Option<(usize, u32)> {
    let key = format!("step/{step}");
    drawing.sheets.iter().enumerate().find_map(|(si, sheet)| {
        let page = sheet.page.as_ref().filter(|p| !p.gone)?;
        let made = page.views.iter().find(|v| v.key == key)?;
        sheet.view(made.id).map(|v| (si, v.id))
    })
}

/// Each step in the order things are put in place: its number, its name
/// and note, its sheet and view, and what it adds.
fn steps_json(design: &plan::Design, drawing: &Drawing) -> Vec<Value> {
    design
        .order()
        .into_iter()
        .enumerate()
        .filter_map(|(k, id)| {
            let step = design.view.steps.iter().find(|s| s.id == id)?;
            let place = step_view(drawing, id);
            let components: Vec<Value> = design
                .adds(id)
                .into_iter()
                .map(|added| {
                    let part = &design.parts[added.part];
                    json!({
                        "component": part.component,
                        "name": part.name,
                        "number": part.number,
                        "count": added.count,
                    })
                })
                .collect();
            Some(json!({
                "step": k + 1,
                "id": id,
                "name": step.name,
                "note": step.note,
                "sheet": place.map(|p| p.0),
                "view": place.map(|p| p.1),
                "components": components,
            }))
        })
        .collect()
}

/// The steps whose parts none of their view's lines show, hidden behind
/// what is in place, in words. A step is judged by its lines alone where
/// the projection tells which body a line is of.
fn hidden_steps<K: Kernel>(
    doc: &Document<K>,
    design: &plan::Design,
    drawing: &Drawing,
) -> Vec<String> {
    let mut out = Vec::new();
    // The sheet looked at last: its next step is on it too.
    let mut last: Option<(usize, Evaluated)> = None;
    for (k, id) in design.order().into_iter().enumerate() {
        let Some(index) = design.view.step_index(id) else {
            continue;
        };
        let Some((si, view)) = step_view(drawing, id) else {
            continue;
        };
        if last.as_ref().is_none_or(|(sheet, _)| *sheet != si) {
            last = Some((si, doc.evaluate_views(drawing, si)));
        }
        let Some((_, evaluated)) = &last else {
            continue;
        };
        let (Some(at), Some(own)) = (
            evaluated.index_of.get(&view),
            evaluated.view_shown.get(&view),
        ) else {
            continue;
        };
        let edges = &evaluated.views[*at].projection.edges;
        let adds: Vec<bool> = own
            .iter()
            .map(|k| {
                evaluated
                    .shown
                    .get(*k)
                    .is_some_and(|s| design.step_moves(index, &s.path, s.body))
            })
            .collect();
        let told = edges.iter().any(|e| e.source.is_some());
        let seen = edges
            .iter()
            .filter(|e| e.visible)
            .filter_map(|e| e.source)
            .any(|source| adds.get(source).copied().unwrap_or(false));
        if !told || seen || !adds.contains(&true) {
            continue;
        }
        let number = k + 1;
        let name = design.view.steps[index].name.trim();
        out.push(if name.is_empty() {
            format!(
                "the parts of step {number} are hidden behind what is in place: turn the view on \
                 the step's page to show them"
            )
        } else {
            format!(
                "the parts of step {number}, {name}, are hidden behind what is in place: turn \
                 the view on the step's page to show them"
            )
        });
    }
    out
}

/// Adds warnings to a command's result.
pub(crate) fn tell(result: &mut Value, texts: &[String]) {
    let Some(object) = result.as_object_mut() else {
        return;
    };
    // `warning_messages`, where a command gives them, are its warnings in
    // plain words, which these are already.
    if let Some(Value::Array(list)) = object.get_mut("warning_messages") {
        list.extend(texts.iter().map(|t| json!(t)));
    }
    match object.get_mut("warnings") {
        Some(Value::Array(list)) => list.extend(texts.iter().map(|t| json!(t))),
        _ => {
            object.insert("warnings".to_owned(), json!(texts));
        }
    }
}

/// The boxes round what each step of a page adds, under everything else.
pub(super) fn boxes(sheet: &DrawingSheet) -> Vec<Group> {
    let Some(page) = sheet.page.as_ref().filter(|p| !p.boxes.is_empty()) else {
        return Vec::new();
    };
    let mut group = Group::new("instruction-box");
    for [min, max] in &page.boxes {
        group.items.push(Item::Polyline {
            pen: Pen::Thin,
            points: vec![*min, [max[0], min[1]], *max, [min[0], max[1]]],
            closed: true,
        });
    }
    vec![group]
}

/// What a page of the instructions says is not in order, while it is so.
pub(super) fn sheet_warnings(drawing: &Drawing, si: usize) -> Vec<String> {
    let Some(made) = &drawing.instructions else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let kind = |sheet: &DrawingSheet| sheet.page.as_ref().filter(|p| !p.gone).map(|p| p.kind);
    let first = drawing
        .sheets
        .iter()
        .position(|s| kind(s) == Some(PageKind::Steps));
    if first == Some(si) && !made.unplaced.is_empty() {
        out.push(UNPLACED_PAGE.to_owned());
    }
    if drawing.sheets[si].page.as_ref().is_some_and(|p| p.gone) {
        out.push(
            "the steps of this page are gone from the exploded view: the page stays for what you \
             added to it"
                .to_owned(),
        );
    }
    out
}

/// What the `drawing` query tells of a sheet that is a page: its kind, the
/// numbers of its steps, and whether they are gone.
pub(super) fn page_json<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    sheet: &DrawingSheet,
) -> Option<Value> {
    let page = sheet.page.as_ref()?;
    let view = drawing
        .instructions
        .as_ref()
        .and_then(|made| doc.explode_view(&made.explode).ok());
    let steps: Vec<usize> = page
        .steps
        .iter()
        .filter_map(|id| view?.instruction_number(*id))
        .collect();
    Some(json!({"kind": page.kind.key(), "steps": steps, "gone": page.gone}))
}

/// What the `drawing` query tells of the instructions a drawing is.
pub(super) fn instructions_json(drawing: &Drawing) -> Option<Value> {
    let made = drawing.instructions.as_ref()?;
    Some(json!({
        "explode": made.explode,
        "size": made.size.key(),
        "orientation": made.orientation,
        "steps_per_page": made.steps_per_page,
        "parts_page": made.parts_page,
        "cover": made.cover,
        "unplaced": made.unplaced.len(),
    }))
}

// --- Following the design ---------------------------------------------------

/// The document before a command, to bring the pages of the assembly
/// instructions up to date after it within its undo step.
pub(crate) struct PagesBefore {
    revision: u64,
    depth: usize,
    recomputes: u64,
    skip: bool,
    /// A command that changes nothing the pages show unless it recomputes:
    /// a sketch's, or 2D drafting's.
    apart: bool,
}

impl PagesBefore {
    /// Before the command `cmd`: Undo and Redo bring back states with their
    /// pages, and change nothing more.
    pub(crate) fn of<K: Kernel>(doc: &Document<K>, cmd: Option<&str>) -> Self {
        let skip = matches!(cmd, Some("undo" | "redo"))
            || doc.drawings().iter().all(|d| d.instructions.is_none());
        let apart = cmd.is_some_and(|c| {
            ["sketch.", "sketch3d.", "draft"]
                .iter()
                .any(|p| c.starts_with(p))
        });
        Self {
            revision: doc.revision(),
            depth: doc.undo_depth(),
            recomputes: doc.recompute_count(),
            skip,
            apart,
        }
    }

    /// After the command: the pages as the design and its exploded view are
    /// now, and a notice in its result of a new component no step moves.
    /// Nothing when the command changed nothing or made no undo step, and
    /// while the timeline is rolled back, when the design is not whole; a
    /// drawing that cannot be changed now (another component edited in
    /// place) is left as it is.
    pub(crate) fn hold<K: Kernel>(self, doc: &mut Document<K>, result: &mut Value) {
        if self.skip
            || doc.revision() == self.revision
            || doc.undo_depth() <= self.depth
            || (self.apart && doc.recompute_count() == self.recomputes)
            || doc.marker() < doc.features().count()
        {
            return;
        }
        let Some(label) = doc.undo_label().map(str::to_owned) else {
            return;
        };
        let depth = doc.undo_depth();
        let uids: Vec<DrawingUid> = doc
            .drawings()
            .iter()
            .filter(|d| d.instructions.is_some())
            .map(|d| d.uid)
            .collect();
        let mut held = false;
        let mut new = false;
        for uid in uids {
            let Some(drawing) = doc.drawings().iter().find(|d| d.uid == uid) else {
                continue;
            };
            let Some(now) = followed(doc, drawing) else {
                continue;
            };
            if doc.set_drawing(uid, label.clone(), now.drawing).is_ok() {
                held = true;
                new |= now.new;
            }
        }
        if held && doc.undo_depth() > depth {
            doc.merge_undo_with(depth - 1, &label, false);
        }
        if new {
            tell(result, &[UNPLACED.to_owned()]);
        }
    }
}

/// A drawing of instructions as the design is now.
struct Followed {
    drawing: Drawing,
    /// A component no step moves came to it.
    new: bool,
}

/// None while the exploded view or the component is gone, and when no page
/// would be left: the drawing then stays as it is.
fn followed<K: Kernel>(doc: &Document<K>, old: &Drawing) -> Option<Followed> {
    let was = old.instructions.as_ref()?;
    let live = doc.component_placements(old.component)?;
    let mut made = was.clone();
    let added = refresh(
        &mut made,
        &live,
        // A feature that fails takes its bodies away until it is mended:
        // they are not gone from the design.
        doc.stats().error.is_none(),
        |body, path| {
            doc.explode_view(&was.explode).is_ok_and(|v| {
                v.steps
                    .iter()
                    .any(|s| s.carries(path) || moves_body(s, body, path))
            })
        },
    );
    // Off once the user deleted the pages.
    made.cover &= pages::has(old, PageKind::Cover);
    made.parts_page &= pages::has(old, PageKind::Parts);
    let design = plan::Design::of(doc, old, &made).ok()?;
    made.unplaced.retain(|b| !design.is_moved(b));
    let before = made.unplaced.len();
    let unplaced: Vec<SubjectBody> = made
        .bodies
        .iter()
        .filter(|b| added.contains(*b) && !design.is_moved(b))
        .cloned()
        .collect();
    made.unplaced.extend(unplaced);
    let new = made.unplaced.len() > before;
    let planned = design.plan(old, &made);
    if planned.is_empty() {
        return None;
    }
    made.steps = design.order();
    let drawing = making(&made, &was.bodies).ok()?.make(old, planned);
    Some(Followed { drawing, new })
}

/// Whether a step moves a body by itself, without the rest of its
/// occurrence.
fn moves_body(
    step: &mitcad_model::explode::ExplodeStep,
    body: BodyUid,
    path: &[OccurrenceUid],
) -> bool {
    if path.is_empty() {
        step.bodies.contains(&body)
    } else {
        step.placed_bodies
            .iter()
            .any(|b| b.body == body && b.occurrence.0 == path)
    }
}

/// The recorded bodies brought up to the design's (`live`): those that are
/// gone taken out where the design is `whole`, new ones the 3D view shows
/// and hidden ones a step moves now taken in, in the design's order.
/// Answers those that came with a component that is new to the pages.
fn refresh(
    made: &mut Instructions,
    live: &[Placed],
    whole: bool,
    moved: impl Fn(BodyUid, &[OccurrenceUid]) -> bool,
) -> Vec<SubjectBody> {
    let is = |list: &[SubjectBody], p: &Placed| list.iter().any(|b| covers(b, p.body, &p.path));
    if whole {
        for list in [&mut made.bodies, &mut made.unplaced, &mut made.hidden] {
            list.retain(|b| live.iter().any(|p| covers(b, p.body, &p.path)));
        }
    }
    // A component that has a body on the pages has been told of already,
    // or has a step; a body of the drawing's component itself is by itself.
    let paths: BTreeSet<Vec<OccurrenceUid>> = made
        .bodies
        .iter()
        .filter_map(|b| b.occurrence.as_ref().map(|p| p.0.clone()))
        .collect();
    let mut new = Vec::new();
    let mut order: Vec<SubjectBody> = Vec::with_capacity(live.len());
    for p in live {
        if is(&made.bodies, p) {
            order.push(p.subject_body());
        } else if p.shown && !is(&made.hidden, p) || moved(p.body, &p.path) {
            made.hidden.retain(|b| !covers(b, p.body, &p.path));
            order.push(p.subject_body());
            if p.path.is_empty() || !paths.contains(&p.path) {
                new.push(p.subject_body());
            }
        } else if !is(&made.hidden, p) {
            made.hidden.push(p.subject_body());
        }
    }
    // Those a failed feature hides from the design for now, at the end.
    let missing: Vec<SubjectBody> = made
        .bodies
        .iter()
        .filter(|b| !live.iter().any(|p| covers(b, p.body, &p.path)))
        .cloned()
        .collect();
    order.extend(missing);
    made.bodies = order;
    new
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::ids::FeatureUid;

    fn placed(feature: u64, path: &[u32], shown: bool) -> Placed {
        Placed {
            body: BodyUid {
                feature: FeatureUid(feature),
                index: 0,
            },
            path: path.iter().map(|p| OccurrenceUid(*p)).collect(),
            shown,
        }
    }

    fn instructions(of: &[Placed]) -> Instructions {
        Instructions {
            explode: "Explode1".to_owned(),
            size: SheetSize::A4,
            orientation: Orientation::Portrait,
            steps_per_page: 1,
            parts_page: true,
            cover: true,
            words: InstructionWords::default(),
            steps: vec![1],
            bodies: of.iter().map(Placed::subject_body).collect(),
            unplaced: Vec::new(),
            hidden: Vec::new(),
        }
    }

    #[test]
    fn the_pages_take_in_what_is_added_and_shown() {
        let first = placed(1, &[1], true);
        let mut made = instructions(std::slice::from_ref(&first));
        // One is added before it, and a hidden one.
        let live = [placed(2, &[2], true), first.clone(), placed(3, &[3], false)];
        let new = refresh(&mut made, &live, true, |_, _| false);
        assert_eq!(new, [live[0].subject_body()]);
        assert_eq!(
            made.bodies,
            [live[0].subject_body(), first.subject_body()],
            "in the design's order"
        );
        assert_eq!(made.hidden, [live[2].subject_body()]);
        // Shown for a moment, it is left out all the same; moved by a
        // step, it is wanted.
        let shown = [live[0].clone(), first.clone(), placed(3, &[3], true)];
        assert!(refresh(&mut made, &shown, true, |_, _| false).is_empty());
        assert_eq!(made.bodies.len(), 2);
        refresh(&mut made, &shown, true, |_, path| {
            path == [OccurrenceUid(3)]
        });
        assert_eq!(made.bodies.len(), 3);
        assert!(made.hidden.is_empty());
    }

    #[test]
    fn a_failed_feature_takes_nothing_off_the_pages() {
        let (a, b) = (placed(1, &[1], true), placed(2, &[2], true));
        let mut made = instructions(&[a.clone(), b.clone()]);
        let left = [b.clone()];
        assert!(refresh(&mut made, &left, false, |_, _| false).is_empty());
        assert_eq!(made.bodies.len(), 2);
        // Mended, nothing is new; deleted, it goes.
        assert!(refresh(&mut made, &[a, b], true, |_, _| false).is_empty());
        refresh(&mut made, &left, true, |_, _| false);
        assert_eq!(made.bodies, [left[0].subject_body()]);
    }

    #[test]
    fn a_warning_joins_those_of_the_command() {
        let mut result = json!({"warnings": ["one"]});
        tell(&mut result, &["two".to_owned()]);
        assert_eq!(result, json!({"warnings": ["one", "two"]}));
        let mut result = json!({"warnings": ["F1: one"], "warning_messages": ["one"]});
        tell(&mut result, &["two".to_owned()]);
        assert_eq!(result["warning_messages"], json!(["one", "two"]));
        let mut result = json!({});
        tell(&mut result, &["two".to_owned()]);
        assert_eq!(result, json!({"warnings": ["two"]}));
    }
}
