// SPDX-License-Identifier: MIT
//! The sheets of assembly instructions made of their plan (mitcad#7285):
//! what is there already is brought up to date, so that a page keeps what
//! the user added, moved, turned or wrote on it
//! (`mitcad_model::drawing::instructions_def` says what counts as theirs).

use std::collections::{BTreeMap, BTreeSet};

use super::plan::{PagePlan, Shows, TextPlan, ViewPlan, style};
use mitcad_model::drawing::P2;
use mitcad_model_drawing::annotate::SheetNote;
use mitcad_model_drawing::def::{
    Drawing, DrawingSheet, DrawingView, LETTERS, Subject, SubjectBody, ViewFrame, ViewKind,
};
use mitcad_model_drawing::instructions_def::{
    InstructionPage, Instructions, MadeText, MadeView, PageKind,
};
use mitcad_model_drawing::review_def::SubjectScope;
use mitcad_model_drawing::template::SheetTemplate;

/// The views and the texts made last, by their keys, with what became of
/// them: None for one the user deleted. A page's own items (its number, a
/// heading) have the sheet in their key.
#[derive(Default)]
struct Pool {
    views: BTreeMap<String, (MadeView, Option<DrawingView>)>,
    texts: BTreeMap<String, (MadeText, Option<SheetNote>)>,
}

/// An item's key in the pool: a step's and a part's go to whichever sheet
/// shows them now, a page's own stay with the page.
fn pooled(sheet: Option<usize>, key: &str) -> String {
    if key.starts_with("step/") || key.starts_with("part/") {
        key.to_owned()
    } else {
        match sheet {
            Some(sheet) => format!("{sheet}@{key}"),
            None => format!("new@{key}"),
        }
    }
}

/// The ids and letters the new items of a drawing get.
struct Fresh {
    view: u32,
    text: u32,
    letters: BTreeSet<String>,
}

impl Fresh {
    fn of(drawing: &Drawing) -> Self {
        Self {
            view: drawing.next_view_id(),
            text: drawing.next_annotation_id(),
            letters: drawing
                .sheets
                .iter()
                .flat_map(|s| &s.views)
                .filter_map(|v| v.kind.letter())
                .map(str::to_owned)
                .collect(),
        }
    }

    fn view(&mut self) -> u32 {
        self.view += 1;
        self.view - 1
    }

    fn text(&mut self) -> u32 {
        self.text += 1;
        self.text - 1
    }

    /// The first letter no view of the drawing has.
    fn letter(&mut self) -> String {
        let letter = (1..)
            .flat_map(|round| LETTERS.chars().map(move |c| c.to_string().repeat(round)))
            .find(|l| !self.letters.contains(l))
            .expect("the rounds go on");
        self.letters.insert(letter.clone());
        letter
    }
}

/// A value the user moved keeps how far they moved it from where it was
/// put last.
fn moved(now: P2, made: P2, plan: P2) -> P2 {
    if now == made {
        plan
    } else if plan == made {
        now
    } else {
        std::array::from_fn(|k| plan[k] + now[k] - made[k])
    }
}

/// Whether a view's kind is as it was made: a detail's letter is no matter.
fn same_kind(a: &ViewKind, b: &ViewKind) -> bool {
    match (a, b) {
        (
            ViewKind::Detail { center, radius, .. },
            ViewKind::Detail {
                center: c,
                radius: r,
                ..
            },
        ) => center == c && radius == r,
        _ => a == b,
    }
}

/// A view of the pages before it is shown anything.
fn blank_view(id: u32, kind: ViewKind, place: P2, scale: f64) -> DrawingView {
    DrawingView {
        id,
        kind,
        place,
        scale: Some(scale),
        scale_notation: None,
        style: None,
        label: None,
        label_offset: None,
        letter_offsets: [[0.0; 2]; 2],
        arrow_offsets: [0.0; 2],
        subject: None,
        breaks: Vec::new(),
        local_sections: Vec::new(),
        aligned: true,
        center_marks: false,
        retrieved_dimensions: false,
        model_annotations: false,
        annotations: Vec::new(),
        rotation: 0.0,
        sketch: Vec::new(),
        lines: Vec::new(),
        explode: None,
        explode_step_id: None,
        hidden: false,
        scope: None,
        frame: ViewFrame::Assembly,
        isometric_hidden_lines: false,
        inherit_breaks: false,
        thread_symbols: false,
        body_edges: Vec::new(),
        sketches: Vec::new(),
        hidden_marks: Vec::new(),
        model_space_number: None,
        hidden_placements: Vec::new(),
        show_zone: false,
        sheet_scale: false,
        given_direction: None,
    }
}

/// Whether the user worked in a view: something is on it, or made from it.
fn worked_in(drawing: &Drawing, sheet: &DrawingSheet, page: &InstructionPage, id: u32) -> bool {
    let Some(view) = sheet.view(id) else {
        return false;
    };
    !view.annotations.is_empty()
        || !view.sketch.is_empty()
        || !view.sketches.is_empty()
        || !view.local_sections.is_empty()
        || !sheet.links.is_empty()
        || !sheet.inspection.is_empty()
        || !sheet.parameter_tables.is_empty()
        || drawing
            .views_from(id)
            .into_iter()
            .any(|from| !page.made_view(from))
}

/// Whether the user added something of their own to a page.
fn has_own(drawing: &Drawing, si: usize, page: &InstructionPage) -> bool {
    let sheet = &drawing.sheets[si];
    sheet.views.iter().any(|v| !page.made_view(v.id))
        || sheet.notes.iter().any(|n| !page.made_text(n.id))
        || !sheet.linked.is_empty()
        || !sheet.legacy_sketch.is_empty()
        || !sheet.drawn_annotations.is_empty()
        || !sheet.links.is_empty()
        || !sheet.inspection.is_empty()
        || !sheet.parameter_tables.is_empty()
        || drawing.paper(si).is_some_and(|paper| !paper.is_empty())
        || sheet
            .views
            .iter()
            .any(|v| worked_in(drawing, sheet, page, v.id))
}

/// What the pages are made with besides their plan.
pub(super) struct Making<'a> {
    pub made: &'a Instructions,
    /// The bodies the pages showed before.
    pub before: &'a [SubjectBody],
    /// The template of a new page: none of its frame or title block drawn.
    pub template: SheetTemplate,
}

impl Making<'_> {
    /// The pages' whole subject.
    fn subject(bodies: &[SubjectBody]) -> Subject {
        Subject::Bodies {
            bodies: bodies.to_vec(),
        }
    }

    /// A planned view on its page: made, or brought up to date. None for
    /// one the user deleted.
    fn view(
        &self,
        plan: &ViewPlan,
        was: Option<(MadeView, Option<DrawingView>)>,
        parents: &BTreeMap<String, u32>,
        fresh: &mut Fresh,
    ) -> (MadeView, Option<DrawingView>) {
        let letter = |fresh: &mut Fresh, was: Option<&DrawingView>| {
            was.and_then(|v| v.kind.letter())
                .map(str::to_owned)
                .unwrap_or_else(|| fresh.letter())
        };
        let now = was.as_ref().and_then(|(_, view)| view.as_ref());
        let kind = match (&plan.shows, plan.direction) {
            (Shows::Detail { of, center, radius }, _) => ViewKind::Detail {
                // One whose picture was deleted goes with it (`make`).
                parent: parents.get(of).copied().unwrap_or(0),
                center: *center,
                radius: *radius,
                letter: match &was {
                    Some((_, None)) => String::new(),
                    _ => letter(fresh, now),
                },
            },
            (_, direction) => ViewKind::Base {
                direction: direction.expect("a base view's plan has a direction"),
            },
        };
        let mut made = MadeView {
            key: plan.key.clone(),
            id: 0,
            kind,
            place: plan.place,
            scale: plan.scale,
            turned: plan.turned,
        };
        let Some((last, view)) = was else {
            let id = fresh.view();
            made.id = id;
            let mut view = blank_view(id, made.kind.clone(), plan.place, plan.scale);
            // What it shows is brought up to date here, never by hand.
            let scope = Some(SubjectScope::Chosen);
            match &plan.shows {
                Shows::Detail { .. } => {
                    // Its letter alone, which needs no language.
                    view.label = made.kind.letter().map(str::to_owned);
                }
                Shows::Part(bodies) => {
                    view.subject = Some(Self::subject(bodies));
                    view.scope = scope;
                    view.style = Some(crate::drawing_explode_step::STYLE);
                }
                Shows::Design | Shows::Step(_) => {
                    view.subject = Some(Self::subject(&self.made.bodies));
                    view.scope = scope;
                    view.style = Some(crate::drawing_explode_step::STYLE);
                    if let Shows::Step(step) = plan.shows {
                        view.explode = Some(self.made.explode.clone());
                        view.explode_step_id = Some(step);
                    }
                }
            }
            return (made, Some(view));
        };
        // Deleted: its number is given to no other view.
        let Some(mut view) = view else {
            return (made, None);
        };
        made.id = view.id;
        let turned_now = !same_kind(&view.kind, &last.kind);
        if turned_now {
            // Turned on its page (a detail's circle moved): the plan is
            // for that direction already, and starts from its own place.
            view.place = plan.place;
        } else {
            view.place = moved(view.place, last.place, plan.place);
        }
        if let ViewKind::Detail { .. } = &view.kind
            && (turned_now || last.turned)
        {
            made.turned = true;
            made.kind = view.kind.clone();
        } else {
            view.kind = made.kind.clone();
        }
        if view.scale == Some(last.scale) {
            view.scale = Some(plan.scale);
        }
        match &plan.shows {
            Shows::Detail { .. } => {}
            Shows::Part(bodies) => view.subject = Some(Self::subject(bodies)),
            Shows::Design | Shows::Step(_) => {
                // Unless the user chose what it shows.
                if view.subject.as_ref() == Some(&Self::subject(self.before)) {
                    view.subject = Some(Self::subject(&self.made.bodies));
                }
            }
        }
        (made, Some(view))
    }

    /// A planned text on its page, as [`Making::view`].
    fn text(
        &self,
        plan: &TextPlan,
        was: Option<(MadeText, Option<SheetNote>)>,
        fresh: &mut Fresh,
    ) -> (MadeText, Option<SheetNote>) {
        let mut made = MadeText {
            key: plan.key.clone(),
            id: 0,
            text: plan.text.clone(),
            at: plan.at,
            height: plan.height,
        };
        let Some((last, note)) = was else {
            made.id = fresh.text();
            let note = SheetNote {
                height: Some(plan.height),
                style: style(plan.bold),
                ..SheetNote::text(made.id, plan.text.clone(), plan.at)
            };
            return (made, Some(note));
        };
        let Some(mut note) = note else {
            return (made, None);
        };
        made.id = note.id;
        note.at = moved(note.at, last.at, plan.at);
        if note.text == last.text {
            note.text.clone_from(&plan.text);
        }
        if note.height == Some(last.height) {
            note.height = Some(plan.height);
        }
        (made, Some(note))
    }

    /// The drawing with its pages as planned: `old`'s own sheets stay
    /// after the page they followed, and so does a page whose steps are
    /// gone while the user has something of their own on it.
    pub(super) fn make(&self, old: &Drawing, pages: Vec<PagePlan>) -> Drawing {
        let mut fresh = Fresh::of(old);
        let kept: BTreeMap<usize, usize> = pages
            .iter()
            .enumerate()
            .filter_map(|(k, p)| Some((p.sheet?, k)))
            .collect();
        let wanted: BTreeSet<String> = pages
            .iter()
            .flat_map(|p| {
                let views = p.views.iter().map(|v| &v.key);
                let texts = p.texts.iter().map(|t| &t.key);
                views.chain(texts).map(|key| pooled(p.sheet, key))
            })
            .collect();
        // What was made last, taken off its sheet; what is left there is
        // the user's.
        let mut pool = Pool::default();
        let mut rest: BTreeMap<usize, DrawingSheet> = BTreeMap::new();
        // The sheets that stay as they are, after the page before them.
        let mut after: BTreeMap<Option<usize>, Vec<DrawingSheet>> = BTreeMap::new();
        let mut before = None;
        for (si, sheet) in old.sheets.iter().enumerate() {
            let mut left = DrawingSheet::clone(sheet);
            let Some(page) = sheet.page.as_ref().filter(|p| !p.gone) else {
                after.entry(before).or_default().push(left);
                continue;
            };
            let stays = kept.contains_key(&si);
            let own = has_own(old, si, page);
            let mut taken: BTreeSet<u32> = BTreeSet::new();
            for made in &page.views {
                let key = pooled(Some(si), &made.key);
                if wanted.contains(&key) {
                    let view = sheet.view(made.id).cloned();
                    pool.views.entry(key).or_insert((made.clone(), view));
                } else if !stays || worked_in(old, sheet, page, made.id) {
                    // Of a step or a part that is gone: it stays with what
                    // the user added to it, or with its page.
                    continue;
                }
                taken.insert(made.id);
            }
            left.views.retain(|v| !taken.contains(&v.id));
            let mut taken: BTreeSet<u32> = BTreeSet::new();
            for made in &page.texts {
                let key = pooled(Some(si), &made.key);
                if wanted.contains(&key) {
                    let note = sheet.notes.iter().find(|n| n.id == made.id).cloned();
                    pool.texts.entry(key).or_insert((made.clone(), note));
                } else if !stays {
                    continue;
                }
                taken.insert(made.id);
            }
            left.notes.retain(|n| !taken.contains(&n.id));
            if stays {
                before = Some(si);
                rest.insert(si, left);
            } else if own {
                if let Some(page) = &mut left.page {
                    page.gone = true;
                    page.boxes.clear();
                }
                after.entry(before).or_default().push(left);
            }
        }
        let mut sheets = after.remove(&None).unwrap_or_default();
        for plan in pages {
            let sheet = plan.sheet.and_then(|si| rest.remove(&si));
            let made = self.page(&plan, sheet, &mut pool, &mut fresh);
            sheets.push(made);
            if let Some(si) = plan.sheet {
                sheets.extend(after.remove(&Some(si)).unwrap_or_default());
            }
        }
        let mut drawing = old.clone();
        // A sheet that came out as it was stays shared with the undo step.
        drawing.sheets = sheets
            .into_iter()
            .map(|sheet| {
                old.sheets
                    .iter()
                    .find(|was| ***was == sheet)
                    .cloned()
                    .unwrap_or_else(|| sheet.into())
            })
            .collect();
        drawing.instructions = Some(self.made.clone());
        drawing
    }

    fn page(
        &self,
        plan: &PagePlan,
        sheet: Option<DrawingSheet>,
        pool: &mut Pool,
        fresh: &mut Fresh,
    ) -> DrawingSheet {
        let mut sheet = sheet.unwrap_or_else(|| {
            let mut sheet = DrawingSheet::new(plan.name.clone());
            sheet.size = self.made.size;
            sheet.orientation = self.made.orientation;
            sheet.template = Some(self.template.clone());
            sheet
        });
        let was = sheet.page.take();
        if was.as_ref().is_some_and(|p| p.name == sheet.name) {
            sheet.name.clone_from(&plan.name);
        }
        let mut page = InstructionPage::new(plan.kind, plan.steps.clone());
        page.name.clone_from(&plan.name);
        page.boxes.clone_from(&plan.boxes);
        let mut views = Vec::with_capacity(plan.views.len() + sheet.views.len());
        let mut parents: BTreeMap<String, u32> = BTreeMap::new();
        for planned in &plan.views {
            let last = pool.views.remove(&pooled(plan.sheet, &planned.key));
            // A detail of a picture the user deleted went with it.
            if let Shows::Detail { of, .. } = &planned.shows
                && !parents.contains_key(of)
            {
                continue;
            }
            let (made, view) = self.view(planned, last, &parents, fresh);
            if let Some(view) = view {
                parents.insert(made.key.clone(), view.id);
                views.push(view);
            }
            page.views.push(made);
        }
        let mut notes = Vec::with_capacity(plan.texts.len() + sheet.notes.len());
        for planned in &plan.texts {
            let last = pool.texts.remove(&pooled(plan.sheet, &planned.key));
            let (made, note) = self.text(planned, last, fresh);
            notes.extend(note);
            page.texts.push(made);
        }
        views.append(&mut sheet.views);
        notes.append(&mut sheet.notes);
        sheet.views = views;
        sheet.notes = notes;
        sheet.page = Some(page);
        sheet
    }
}

/// Whether a drawing still has a page of a kind.
pub(super) fn has(drawing: &Drawing, kind: PageKind) -> bool {
    drawing
        .sheets
        .iter()
        .filter_map(|s| s.page.as_ref())
        .any(|p| p.kind == kind)
}
