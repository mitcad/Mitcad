// SPDX-License-Identifier: MIT
//! What the pages of assembly instructions show of the design as it is now
//! (mitcad#7285): the parts with their numbers and counts, each step's
//! picture, and where it all goes ([`super::layout`]). Changes nothing;
//! [`super::pages`] makes the drawing's sheets of it.

use std::collections::{BTreeMap, BTreeSet};

use super::layout::{self, Picture, Rect};
use crate::ApiError;
use crate::drawing_tables::{RowKey, row_of};
use mitcad_model::assembly::inverse;
use mitcad_model::datum::Vec3;
use mitcad_model::drawing::P2;
use mitcad_model::explode::{ExplodeStep, ExplodeView};
use mitcad_model::features::OccurrencePath;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ExplodeState};
use mitcad_model_drawing::compose::Bounds;
use mitcad_model_drawing::def::{Drawing, StandardView, SubjectBody, ViewDirection, ViewKind};
use mitcad_model_drawing::instructions_def::{InstructionWords, Instructions, PageKind};
use mitcad_model_drawing::scale_text;
use mitcad_model_drawing::sheet::text_width;
use mitcad_model_drawing::tables::Levels;
use mitcad_model_drawing::text_style::TextStyle;
use mitcad_vec3::{cross, dot, sub};

/// The direction the pages look at the design from at first.
const DIRECTION: ViewDirection = ViewDirection::Named(StandardView::Iso);
/// Parts smaller than this on paper get a detail (mm).
const SMALL: f64 = 8.0;
/// A detail is drawn only where it shows its parts this much larger.
const DETAIL_GAIN: f64 = 1.4;
/// A flat fastener (a washer, a nut) is seen on its face: its height is
/// less than this share of its width.
const FLAT: f64 = 0.6;
/// The largest letters of the cover's name, mm.
const COVER_NAME: f64 = 16.0;

/// What a view of the plan is.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Shows {
    /// The design assembled.
    Design,
    /// One step, by its identity.
    Step(u32),
    /// A part by itself.
    Part(Vec<SubjectBody>),
    /// The place of a small part in the view of this key.
    Detail { of: String, center: P2, radius: f64 },
}

/// A view of a page.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct ViewPlan {
    pub key: String,
    pub shows: Shows,
    /// None of a detail, which takes its parent's.
    pub direction: Option<ViewDirection>,
    /// The direction is one the user gave the view on its page.
    pub turned: bool,
    pub place: P2,
    pub scale: f64,
}

/// A text of a page.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct TextPlan {
    pub key: String,
    pub text: String,
    pub at: P2,
    pub height: f64,
    pub bold: bool,
}

/// A page as it is to be.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct PagePlan {
    /// The sheet that is this page now.
    pub sheet: Option<usize>,
    pub kind: PageKind,
    pub steps: Vec<u32>,
    pub name: String,
    pub views: Vec<ViewPlan>,
    pub texts: Vec<TextPlan>,
    pub boxes: Vec<[P2; 2]>,
}

/// What a step adds of one part.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Added {
    /// The part's index in [`Design::parts`].
    pub part: usize,
    pub count: usize,
}

/// A part of the design, a row of the Bill of Materials' parts.
#[derive(Debug, Clone)]
pub(super) struct Part {
    /// `C3`, or a body of the drawing's component itself.
    pub key: String,
    pub component: ComponentUid,
    pub name: String,
    /// Its number in the Bill of Materials; none for a Reference.
    pub number: Option<String>,
    pub count: usize,
    /// The bodies of its first placement, and their corners there.
    bodies: Vec<SubjectBody>,
    corners: Vec<Vec3>,
    /// Drawn at 1:1: a fastener or another standard part of a library.
    pub fastener: bool,
    direction: ViewDirection,
}

/// A body where the design has it.
struct Placed {
    body: BodyUid,
    path: Vec<OccurrenceUid>,
    corners: Vec<Vec3>,
    /// The part it is of, with the placement it counts for.
    part: Option<(usize, Vec<OccurrenceUid>)>,
}

/// The design as the pages show it.
pub(super) struct Design {
    pub view: ExplodeView,
    pub parts: Vec<Part>,
    state: ExplodeState,
    bodies: Vec<Placed>,
    /// The names Auto Explode gives the steps: a part's own.
    plain_names: BTreeSet<String>,
    name: String,
    /// The directions the user gave views on their pages, by their keys.
    turned: BTreeMap<String, ViewDirection>,
}

/// The axes of a direction: across the view and up it.
fn axes(direction: &ViewDirection) -> (Vec3, Vec3) {
    let (eye, x) = direction.axes();
    (x, cross(eye, x))
}

fn seen(axes: &(Vec3, Vec3), p: Vec3) -> P2 {
    [dot(p, axes.0), dot(p, axes.1)]
}

fn bounds(direction: &ViewDirection, points: impl IntoIterator<Item = Vec3>) -> Bounds {
    let axes = axes(direction);
    let mut out = Bounds::empty();
    for p in points {
        out.add(seen(&axes, p));
    }
    out
}

/// How a fastener lies on the page, by its size in its own coordinates:
/// seen square to its axis with the axis across the page, or on its face
/// when it is flat. The indices of the axes towards the eye and across.
fn fastener_axes(size: Vec3) -> (usize, usize) {
    // Its axis is the one unlike the other two.
    let odd = (0..3)
        .min_by(|a, b| {
            let apart = |k: usize| (size[(k + 1) % 3] - size[(k + 2) % 3]).abs();
            apart(*a).total_cmp(&apart(*b))
        })
        .unwrap_or(2);
    let (i, j) = ((odd + 1) % 3, (odd + 2) % 3);
    if size[odd] < FLAT * (size[i] + size[j]) / 2.0 {
        (odd, i)
    } else {
        (i, odd)
    }
}

/// The box of each body with a shape, in its own coordinates.
fn boxes<K: Kernel>(doc: &Document<K>, of: &[SubjectBody]) -> BTreeMap<BodyUid, BoundingBox> {
    let bodies: BTreeSet<BodyUid> = of.iter().map(|b| b.body).collect();
    let (bodies, shapes): (Vec<BodyUid>, Vec<&K::Shape>) = bodies
        .into_iter()
        .filter_map(|b| Some((b, doc.body_shape(b)?)))
        .unzip();
    let kernel = doc.kernel();
    // All at once where the kernel does, else one by one.
    let measured = kernel.bounding_boxes(&shapes).unwrap_or_else(|_| {
        shapes
            .iter()
            .map(|s| kernel.bounding_box(s).ok().flatten())
            .collect()
    });
    let pairs = bodies.into_iter().zip(measured);
    pairs.filter_map(|(body, b)| Some((body, b?))).collect()
}

/// The place of a view that shows the middle of `b` at `at`.
fn placed(at: P2, b: &Bounds, scale: f64) -> P2 {
    let c = b.center();
    [at[0] - scale * c[0], at[1] - scale * c[1]]
}

impl Design {
    /// The design as `made` shows it; an error in words when its exploded
    /// view is gone or of another component.
    pub fn of<K: Kernel>(
        doc: &Document<K>,
        drawing: &Drawing,
        made: &Instructions,
    ) -> Result<Self, ApiError> {
        let component = drawing.component;
        let view = doc.explode_view(&made.explode)?.clone();
        if view.component != component {
            return Err(ApiError(
                "the exploded view is of another component than the drawing".to_owned(),
            ));
        }
        let state = doc.explode_state(&made.explode, None)?;
        let assembly = doc.assembly();
        let names: BTreeMap<ComponentUid, String> = doc
            .parts_list()
            .into_iter()
            .map(|row| (row.component, row.designation))
            .collect();
        let mut parts = Vec::new();
        let mut index: BTreeMap<RowKey, usize> = BTreeMap::new();
        for row in doc.bom_parts_below(component) {
            let (key, name) = match row.body {
                Some(body) => (body.to_string(), doc.body_name(body)),
                None => (
                    row.component.to_string(),
                    names
                        .get(&row.component)
                        .cloned()
                        .unwrap_or_else(|| assembly.name(row.component)),
                ),
            };
            for (component, body) in &row.members {
                let key = match body {
                    Some(body) => RowKey::Body(*body),
                    None => RowKey::Component(*component),
                };
                index.insert(key, parts.len());
            }
            let fastener = row.body.is_none()
                && assembly
                    .component(row.component)
                    .and_then(|c| c.library.as_ref())
                    .is_some_and(|library| library.not_sectioned);
            parts.push(Part {
                key,
                component: row.component,
                name,
                number: row.item,
                count: row.quantity,
                bodies: Vec::new(),
                corners: Vec::new(),
                fastener,
                direction: DIRECTION,
            });
        }
        // Every body the pages show where the design has it.
        let prefix = assembly
            .paths_to(component)
            .into_iter()
            .next()
            .unwrap_or_default();
        let back = inverse(&doc.path_transform(&prefix));
        let placement = |path: &[OccurrenceUid]| {
            let full = [prefix.as_slice(), path].concat();
            back.after(&doc.path_transform(&full))
        };
        let structures = doc.bom_structures();
        let boxes = boxes(doc, &made.bodies);
        let mut bodies = Vec::new();
        // Each fastener's own box, where its first placement has it.
        let mut own: BTreeMap<usize, (Transform, Vec3, Vec3)> = BTreeMap::new();
        for recorded in &made.bodies {
            let path = recorded
                .occurrence
                .as_ref()
                .map_or_else(Vec::new, |p| p.0.clone());
            let measured = boxes.get(&recorded.body).copied();
            let transform = placement(&path);
            let corners: Vec<Vec3> = measured
                .iter()
                .flat_map(BoundingBox::corners)
                .map(|p| transform.apply_point(p))
                .collect();
            let part = row_of(
                assembly,
                &structures,
                recorded.body,
                &path,
                Levels::Parts,
                0,
            )
            .and_then(|(key, placement)| Some((*index.get(&key)?, placement)));
            if let Some((i, placement)) = &part {
                let first = parts[*i].bodies.first().is_none_or(|b| {
                    let at = b.occurrence.as_ref().map_or(&[][..], |p| p.0.as_slice());
                    at.starts_with(placement)
                });
                // (A body of the drawing's component itself has no
                // placement: its row is that body alone.)
                if first {
                    let of_part = &mut parts[*i];
                    of_part.bodies.push(SubjectBody {
                        body: recorded.body,
                        occurrence: (!path.is_empty()).then(|| OccurrencePath(path.clone())),
                    });
                    of_part.corners.extend(&corners);
                    if of_part.fastener
                        && path == *placement
                        && let Some(BoundingBox { min, max }) = measured
                    {
                        let (_, low, high) = own.entry(*i).or_insert((transform, min, max));
                        for k in 0..3 {
                            low[k] = low[k].min(min[k]);
                            high[k] = high[k].max(max[k]);
                        }
                    }
                }
            }
            bodies.push(Placed {
                body: recorded.body,
                path,
                corners,
                part,
            });
        }
        for (i, (transform, low, high)) in own {
            let (eye, across) = fastener_axes(sub(high, low));
            let axis = |k: usize| {
                let mut v = [0.0; 3];
                v[k] = 1.0;
                transform.apply_vector(v)
            };
            parts[i].direction = ViewDirection::Given {
                toward_eye: axis(eye),
                x_axis: axis(across),
            };
        }
        let plain_names = view
            .steps
            .iter()
            .flat_map(ExplodeStep::moved_paths)
            .map(|p| assembly.path_name(&p.0))
            .collect();
        let name = if component.is_root() {
            assembly.root_name.clone()
        } else {
            assembly.name(component)
        };
        Ok(Self {
            view,
            parts,
            state,
            bodies,
            plain_names,
            name,
            turned: turned(drawing),
        })
    }

    /// The steps by their identities, the first thing put in place first.
    pub fn order(&self) -> Vec<u32> {
        self.view.steps.iter().rev().map(|s| s.id).collect()
    }

    /// What a step adds: the parts that come with it, in the Bill of
    /// Materials' order, each with how many.
    pub fn adds(&self, step: u32) -> Vec<Added> {
        let Some(index) = self.view.step_index(step) else {
            return Vec::new();
        };
        let mut placements: BTreeSet<(usize, &[OccurrenceUid])> = BTreeSet::new();
        for b in &self.bodies {
            if let Some((part, placement)) = &b.part
                && self.state.comes_with(&b.path, b.body) == Some(index)
            {
                placements.insert((*part, placement.as_slice()));
            }
        }
        let mut out: Vec<Added> = Vec::new();
        for (part, _) in placements {
            match out.last_mut().filter(|a| a.part == part) {
                Some(added) => added.count += 1,
                None => out.push(Added { part, count: 1 }),
            }
        }
        out
    }

    /// Whether the step at `index` of the exploded view moves a body.
    pub fn step_moves(&self, index: usize, path: &[OccurrenceUid], body: BodyUid) -> bool {
        self.state.step_moves(index, path, body)
    }

    /// Whether the body `body` at `path` is moved by a step.
    pub fn is_moved(&self, body: &SubjectBody) -> bool {
        let path = body.occurrence.as_ref().map_or(&[][..], |p| p.0.as_slice());
        self.state.comes_with(path, body.body).is_some()
    }

    /// The step's name as it is told and shown: its own, unless it only
    /// says which component it moves.
    fn own_name(&self, step: &ExplodeStep) -> Option<String> {
        let name = step.name.trim();
        (!name.is_empty() && !self.plain_names.contains(name)).then(|| name.to_owned())
    }

    /// Everything a step's picture shows, its trail lines too, in the
    /// component's coordinates.
    fn points(&self, index: usize) -> Vec<Vec3> {
        let mut out = Vec::new();
        for b in &self.bodies {
            if let Some(offset) = self.state.while_placing(index, &b.path, b.body) {
                out.extend(b.corners.iter().map(|p| offset.apply_point(*p)));
            }
        }
        for trail in self.state.trails.iter().filter(|t| t.step == index) {
            out.extend([trail.from, trail.to]);
        }
        out
    }

    /// Each part a step moves, one box a placement: its corners where the
    /// step shows it, and where it goes to.
    fn moved(&self, index: usize) -> Vec<(Vec<Vec3>, Vec<Vec3>)> {
        type FromTo = (Vec<Vec3>, Vec<Vec3>);
        let mut found: BTreeMap<(usize, &[OccurrenceUid]), FromTo> = BTreeMap::new();
        for b in &self.bodies {
            if !self.state.step_moves(index, &b.path, b.body) {
                continue;
            }
            let Some((part, placement)) = &b.part else {
                continue;
            };
            let Some(shown) = self.state.while_placing(index, &b.path, b.body) else {
                continue;
            };
            let place = found.entry((*part, placement.as_slice())).or_default();
            // Where the step leaves it: as the steps before it have it.
            let before = self.state.offset_through(index, &b.path, Some(b.body));
            place
                .0
                .extend(b.corners.iter().map(|p| shown.apply_point(*p)));
            place
                .1
                .extend(b.corners.iter().map(|p| before.apply_point(*p)));
        }
        found.into_values().collect()
    }

    /// The detail a step's picture needs at `scale`: the circle round the
    /// place of one of its parts, in the view's coordinates, when the
    /// largest part it moves is under [`SMALL`] on paper. `room` is the
    /// radius the detail has on the page.
    fn detail(
        &self,
        index: usize,
        direction: &ViewDirection,
        scale: f64,
        room: f64,
    ) -> Option<(P2, f64)> {
        let moved = self.moved(index);
        let size = |points: &[Vec3]| {
            let b = bounds(direction, points.iter().copied());
            if b.is_empty() {
                0.0
            } else {
                b.width().max(b.height())
            }
        };
        let largest = moved.iter().map(|(at, _)| size(at)).fold(0.0, f64::max);
        if largest <= 0.0 || largest * scale >= SMALL {
            return None;
        }
        // The one nearest the eye: the likeliest to be seen.
        let eye = direction.axes().0;
        let near = |points: &[Vec3]| {
            points
                .iter()
                .map(|p| dot(*p, eye))
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let (at, goal) = moved
            .iter()
            .filter(|(at, _)| !at.is_empty())
            .max_by(|a, b| near(&a.0).total_cmp(&near(&b.0)))?;
        // Round the part and the place it goes to, unless that is too wide
        // for the part to be seen well: then round the part.
        let round = |points: &mut dyn Iterator<Item = Vec3>| {
            let b = bounds(direction, points);
            (b.center(), 0.5 * b.width().hypot(b.height()) * 1.15)
        };
        let own = size(at);
        let widest = own * room / SMALL;
        let (center, radius) = round(&mut at.iter().chain(goal).copied());
        let (center, radius) = if radius <= widest {
            (center, radius)
        } else {
            let (center, least) = round(&mut at.iter().copied());
            (center, least.max(widest.min(3.0 * least)))
        };
        (radius > 1e-6 && room / radius >= DETAIL_GAIN * scale).then_some((center, radius))
    }

    /// The pages: each sheet of `drawing` that is one now kept as that
    /// page, its size and the directions the user gave its views too.
    pub fn plan(&self, drawing: &Drawing, made: &Instructions) -> Vec<PagePlan> {
        let words = &made.words;
        let page_size = |sheet: Option<usize>| -> P2 {
            let (width, height) = sheet
                .and_then(|i| drawing.sheets.get(i))
                .map_or_else(|| made.size.oriented(made.orientation), |s| s.dimensions());
            [width, height]
        };
        let now = |kind: PageKind| -> Vec<usize> {
            drawing
                .sheets
                .iter()
                .enumerate()
                .filter(|(_, s)| s.page.as_ref().is_some_and(|p| p.kind == kind && !p.gone))
                .map(|(i, _)| i)
                .collect()
        };
        let mut out = Vec::new();
        if made.cover {
            let sheet = now(PageKind::Cover).first().copied();
            out.push(self.cover(sheet, page_size(sheet), words));
        }
        if made.parts_page {
            let sheets = now(PageKind::Parts);
            out.extend(self.parts_pages(&sheets, page_size(sheets.first().copied()), words));
        }
        out.extend(self.step_pages(drawing, made, &page_size));
        for page in &mut out {
            let [width, _] = page_size(page.sheet);
            // Filled in by the sheet, so that a page moved on by one added
            // before it is right by itself.
            let text = InstructionWords::with(&words.page, "{sheet_number}");
            let shown = InstructionWords::with(&words.page, 88);
            let [at, letters] = layout::PAGE_NUMBER;
            page.texts.push(TextPlan {
                key: "page".to_owned(),
                at: [(width - text_width(&shown, letters)) / 2.0, at],
                text,
                height: letters,
                bold: false,
            });
        }
        out
    }

    fn cover(&self, sheet: Option<usize>, page: P2, words: &InstructionWords) -> PagePlan {
        let area = layout::content(page);
        let height = layout::fitting_height(&self.name, COVER_NAME, area.width());
        let base = area.max[1] - height - 6.0;
        let room = Rect {
            min: area.min,
            max: [area.max[0], base - 10.0],
        };
        let (direction, turned) = self.direction("cover", DIRECTION);
        let all = bounds(
            &direction,
            self.bodies.iter().flat_map(|b| b.corners.iter().copied()),
        );
        let mut views = Vec::new();
        if !all.is_empty() {
            let scale = layout::steady(room.fit([all.width(), all.height()]));
            views.push(ViewPlan {
                key: "cover".to_owned(),
                shows: Shows::Design,
                direction: Some(direction),
                turned,
                place: placed(room.center(), &all, scale),
                scale,
            });
        }
        PagePlan {
            sheet,
            kind: PageKind::Cover,
            steps: Vec::new(),
            name: words.cover.clone(),
            views,
            texts: vec![TextPlan {
                key: "cover/name".to_owned(),
                // The name the title block would show: the design's as it
                // is when the page is drawn.
                text: "{name}".to_owned(),
                at: [area.min[0], base],
                height,
                bold: true,
            }],
            boxes: Vec::new(),
        }
    }

    /// A view's direction: the one the user gave it, else `first`; whether
    /// it is the user's.
    fn direction(&self, key: &str, first: ViewDirection) -> (ViewDirection, bool) {
        match self.turned.get(key) {
            Some(given) => (*given, true),
            None => (first, false),
        }
    }

    /// A part's picture at `scale` (None: as it fits) with its texts.
    #[allow(clippy::too_many_arguments)]
    fn picture(
        &self,
        part: &Part,
        key: &str,
        cell: &layout::Cell,
        scale: Option<f64>,
        count: usize,
        words: &InstructionWords,
        page: &mut PagePlan,
    ) {
        let (direction, turned) = self.direction(key, part.direction);
        let b = bounds(&direction, part.corners.iter().copied());
        if !b.is_empty() {
            let fit = layout::steady(cell.picture.fit([b.width(), b.height()]));
            // A fastener is never drawn larger than it is.
            let scale = scale.unwrap_or(if part.fastener { fit.min(1.0) } else { fit });
            page.views.push(ViewPlan {
                key: key.to_owned(),
                shows: Shows::Part(part.bodies.clone()),
                direction: Some(direction),
                turned,
                place: placed(cell.picture.center(), &b, scale),
                scale,
            });
        }
        let mut text = |what: &str, text: String, at: P2, height: f64, bold: bool| {
            if !text.is_empty() {
                page.texts.push(TextPlan {
                    key: format!("{key}/{what}"),
                    text,
                    at,
                    height,
                    bold,
                });
            }
        };
        let counted = InstructionWords::with(&words.count, count);
        text("count", counted, cell.count, cell.count_height, true);
        if let Some(number) = &part.number {
            let number = InstructionWords::with(&words.number, number);
            text("number", number, cell.number, cell.text, false);
        }
        let name = layout::wrapped(&part.name, cell.text, cell.width, 2).join("\n");
        text("name", name, cell.name, cell.text, false);
    }

    fn parts_pages(&self, sheets: &[usize], page: P2, words: &InstructionWords) -> Vec<PagePlan> {
        // A Reference has no count and is not needed for the assembly.
        let listed: Vec<&Part> = self.parts.iter().filter(|p| p.count > 0).collect();
        let pictures: Vec<Picture> = listed
            .iter()
            .map(|p| {
                let b = bounds(&p.direction, p.corners.iter().copied());
                Picture {
                    size: if b.is_empty() {
                        [0.0; 2]
                    } else {
                        [b.width(), b.height()]
                    },
                    actual: p.fastener && !b.is_empty(),
                }
            })
            .collect();
        let cells = layout::parts_pages(page, &pictures);
        let count = cells.last().map_or(1, |c| c.page + 1);
        let area = layout::content(page);
        (0..count)
            .map(|k| {
                let mut out = PagePlan {
                    sheet: sheets.get(k).copied(),
                    kind: PageKind::Parts,
                    steps: Vec::new(),
                    name: if k == 0 {
                        words.parts.clone()
                    } else {
                        format!("{} {}", words.parts, k + 1)
                    },
                    views: Vec::new(),
                    texts: Vec::new(),
                    boxes: Vec::new(),
                };
                let head = area.max[1] - layout::PARTS_HEADING;
                out.texts.push(TextPlan {
                    key: "heading".to_owned(),
                    text: words.parts.clone(),
                    at: [area.min[0], head],
                    height: layout::fitting_height(
                        &words.parts,
                        layout::PARTS_HEADING,
                        area.width(),
                    ),
                    bold: true,
                });
                let here = || cells.iter().zip(&listed).filter(move |(c, _)| c.page == k);
                if here().any(|(c, _)| c.scale == Some(1.0)) {
                    out.texts.push(TextPlan {
                        key: "actual".to_owned(),
                        text: layout::wrapped(&words.actual_size, 3.2, area.width(), 2).join("\n"),
                        at: [area.min[0], head - 7.0],
                        height: 3.2,
                        bold: false,
                    });
                }
                for (cell, part) in here() {
                    let key = format!("part/{}", part.key);
                    let c = &cell.cell;
                    self.picture(part, &key, c, cell.scale, part.count, words, &mut out);
                    // One too large for the page says how small it is.
                    if let Some(scale) = cell.scale.filter(|s| *s != 1.0) {
                        let text = InstructionWords::with(&words.scale, scale_text(scale));
                        let wide = text_width(&text, c.text);
                        out.texts.push(TextPlan {
                            key: format!("{key}/scale"),
                            at: [c.picture.max[0] - wide, c.count[1]],
                            text,
                            height: c.text,
                            bold: false,
                        });
                    }
                }
                out
            })
            .collect()
    }

    /// The steps a page each, or several on one: each kept on the sheet
    /// that has most of them already.
    fn step_sheets(
        &self,
        drawing: &Drawing,
        made: &Instructions,
    ) -> Vec<(Option<usize>, Vec<u32>)> {
        let mut now: Vec<(usize, &[u32])> = drawing
            .sheets
            .iter()
            .enumerate()
            .filter_map(|(i, s)| Some((i, s.page.as_ref()?)))
            .filter(|(_, p)| p.kind == PageKind::Steps && !p.gone)
            .map(|(i, p)| (i, p.steps.as_slice()))
            .collect();
        // A step that had a page and is on none: its page was deleted.
        let deleted = |step: &u32| {
            made.steps.contains(step) && !now.iter().any(|(_, steps)| steps.contains(step))
        };
        let order: Vec<u32> = self.order().into_iter().filter(|s| !deleted(s)).collect();
        order
            .chunks(usize::from(made.steps_per_page.max(1)))
            .map(|steps| {
                let shared = |of: &[u32]| of.iter().filter(|s| steps.contains(s)).count();
                let best = now
                    .iter()
                    .enumerate()
                    .map(|(k, (_, of))| (k, shared(of)))
                    .filter(|(_, n)| *n > 0)
                    // The first of those with the most.
                    .max_by_key(|(k, n)| (*n, std::cmp::Reverse(*k)))
                    .map(|(k, _)| k);
                (best.map(|k| now.remove(k).0), steps.to_vec())
            })
            .collect()
    }

    fn step_pages(
        &self,
        drawing: &Drawing,
        made: &Instructions,
        page_size: &dyn Fn(Option<usize>) -> P2,
    ) -> Vec<PagePlan> {
        let words = &made.words;
        let sizes = layout::sizes(made.steps_per_page);
        let last = self.view.steps.len();
        // As wide as the last number, so that every step starts alike.
        let number_width = text_width(&InstructionWords::with(&words.step, last), sizes.number);
        struct Shown<'a> {
            id: u32,
            index: usize,
            key: String,
            step: &'a ExplodeStep,
            adds: Vec<Added>,
            place: Rect,
            frame: Option<(Rect, Vec<layout::Cell>)>,
            name: Vec<String>,
            note: Vec<String>,
            direction: Option<ViewDirection>,
        }
        let sheets = self.step_sheets(drawing, made);
        let mut pages: Vec<(Option<usize>, Vec<Shown<'_>>)> = Vec::new();
        for (sheet, steps) in sheets {
            let page = page_size(sheet);
            let shown = steps
                .iter()
                .enumerate()
                .filter_map(|(k, id)| {
                    let index = self.view.step_index(*id)?;
                    let step = &self.view.steps[index];
                    let place = layout::slot(page, made.steps_per_page, k);
                    let adds = self.adds(*id);
                    let beside = number_width.min(0.6 * place.width());
                    let frame = layout::parts_box(place, beside, adds.len(), &sizes);
                    let name = self.own_name(step).map_or_else(Vec::new, |name| {
                        let room = frame
                            .as_ref()
                            .map_or(place.width(), |(f, _)| f.min[0] - place.min[0] - 3.0);
                        layout::wrapped(&name, sizes.name, room.max(beside), 3)
                    });
                    let key = format!("step/{id}");
                    Some(Shown {
                        id: *id,
                        index,
                        step,
                        adds,
                        place,
                        frame,
                        name,
                        note: layout::wrapped(&step.note, sizes.note, place.width(), 12),
                        direction: self.turned.get(&key).copied(),
                        key,
                    })
                })
                .collect();
            pages.push((sheet, shown));
        }
        // One direction, one scale and one place in the step's room for
        // every picture: the design does not jump from page to page.
        let heading = |s: &Shown<'_>| {
            let named = layout::lines_height(s.name.len(), sizes.name);
            let number = sizes.number * 1.4 + named;
            s.frame
                .as_ref()
                .map_or(number, |(f, _)| number.max(f.height()))
        };
        let all = || pages.iter().flat_map(|(_, steps)| steps);
        let head = all().map(heading).fold(0.0, f64::max);
        let noted = |s: &Shown<'_>| layout::lines_height(s.note.len(), sizes.note);
        let note = all().map(noted).fold(0.0, f64::max);
        let picture = |s: &Shown<'_>| layout::picture(s.place, head, note);
        let mut whole = Bounds::empty();
        for s in all().filter(|s| s.direction.is_none()) {
            let b = bounds(&DIRECTION, self.points(s.index));
            if !b.is_empty() {
                whole.add(b.min);
                whole.add(b.max);
            }
        }
        let own = |s: &Shown<'_>| -> Option<(ViewDirection, Bounds)> {
            match s.direction {
                None => (!whole.is_empty()).then_some((DIRECTION, whole)),
                Some(direction) => {
                    let b = bounds(&direction, self.points(s.index));
                    (!b.is_empty()).then_some((direction, b))
                }
            }
        };
        let fitting = |detail: bool| {
            all()
                .filter_map(|s| {
                    let room = picture(s);
                    let room = if detail {
                        layout::with_detail(room).0
                    } else {
                        room
                    };
                    let (_, b) = own(s)?;
                    Some(room.fit([b.width(), b.height()]))
                })
                .reduce(f64::min)
                .map_or(1.0, layout::steady)
        };
        let circle = |s: &Shown<'_>, scale: f64| {
            let (_, room) = layout::with_detail(picture(s));
            let radius = room.width().min(room.height()) / 2.0;
            let direction = s.direction.unwrap_or(DIRECTION);
            let (center, reach) = self.detail(s.index, &direction, scale, radius)?;
            Some((center, reach, room.center(), radius))
        };
        let mut scale = fitting(false);
        let detailed = all().any(|s| circle(s, scale).is_some());
        if detailed {
            scale = fitting(true);
        }
        let mut out = Vec::new();
        for (sheet, steps) in &pages {
            let numbers: Vec<usize> = steps.iter().map(|s| last - s.index).collect();
            let numbered = match (numbers.first(), numbers.last()) {
                (Some(a), Some(b)) if a != b => format!("{a}-{b}"),
                (Some(a), _) => a.to_string(),
                (None, _) => String::new(),
            };
            let mut page = PagePlan {
                sheet: *sheet,
                kind: PageKind::Steps,
                steps: steps.iter().map(|s| s.id).collect(),
                name: InstructionWords::with(&words.step, numbered),
                views: Vec::new(),
                texts: Vec::new(),
                boxes: Vec::new(),
            };
            for (s, number) in steps.iter().zip(&numbers) {
                let room = if detailed {
                    layout::with_detail(picture(s)).0
                } else {
                    picture(s)
                };
                if let Some((direction, b)) = own(s) {
                    page.views.push(ViewPlan {
                        key: s.key.clone(),
                        shows: Shows::Step(s.id),
                        direction: Some(direction),
                        turned: s.direction.is_some(),
                        place: placed(room.center(), &b, scale),
                        scale,
                    });
                    if let Some((center, reach, place, radius)) = circle(s, scale) {
                        page.views.push(ViewPlan {
                            key: format!("{}/detail", s.key),
                            shows: Shows::Detail {
                                of: s.key.clone(),
                                center,
                                radius: reach,
                            },
                            direction: None,
                            turned: false,
                            place,
                            scale: layout::steady(radius / reach),
                        });
                    }
                }
                let top = s.place.max[1] - sizes.number;
                let mut text = |what: &str, text: String, at: P2, height: f64, bold: bool| {
                    if !text.is_empty() {
                        page.texts.push(TextPlan {
                            key: format!("{}/{what}", s.key),
                            text,
                            at,
                            height,
                            bold,
                        });
                    }
                };
                let left = s.place.min[0];
                text(
                    "number",
                    InstructionWords::with(&words.step, number),
                    [left, top],
                    sizes.number,
                    true,
                );
                text(
                    "name",
                    s.name.join("\n"),
                    [left, top - sizes.name * 1.8],
                    sizes.name,
                    false,
                );
                text(
                    "note",
                    s.note.join("\n"),
                    [left, s.place.min[1] + noted(s) - sizes.note],
                    sizes.note,
                    false,
                );
                debug_assert_eq!(s.step.id, s.id);
                if let Some((frame, cells)) = &s.frame {
                    page.boxes.push([frame.min, frame.max]);
                    for (added, cell) in s.adds.iter().zip(cells) {
                        let part = &self.parts[added.part];
                        let key = format!("{}/part/{}", s.key, part.key);
                        self.picture(part, &key, cell, None, added.count, words, &mut page);
                    }
                }
            }
            out.push(page);
        }
        out
    }
}

/// The directions the user gave the pages' views, by the views' keys.
fn turned(drawing: &Drawing) -> BTreeMap<String, ViewDirection> {
    let made = drawing
        .sheets
        .iter()
        .filter_map(|s| s.page.as_ref())
        .filter(|p| !p.gone)
        .flat_map(|p| &p.views);
    made.filter_map(|made| {
        let (_, view) = drawing.find_view(made.id)?;
        match (&view.kind, &made.kind) {
            (ViewKind::Base { direction }, ViewKind::Base { direction: was })
                if made.turned || direction != was =>
            {
                Some((made.key.clone(), *direction))
            }
            _ => None,
        }
    })
    .collect()
}

/// A text's style on a page.
pub(super) fn style(bold: bool) -> TextStyle {
    TextStyle {
        bold,
        ..TextStyle::NORMAL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fastener_lies_as_it_is_laid_on_the_page() {
        // A screw along z: seen from its side, its axis across the page.
        let (eye, across) = fastener_axes([8.5, 8.5, 21.0]);
        assert!(eye != 2 && across == 2);
        // A long one along x.
        let (eye, across) = fastener_axes([80.0, 13.0, 13.2]);
        assert!(eye != 0 && across == 0);
        // A washer and a nut on their faces.
        assert_eq!(fastener_axes([12.0, 12.0, 1.0]).0, 2);
        assert_eq!(fastener_axes([4.7, 8.0, 8.8]).0, 0);
    }

    #[test]
    fn a_views_place_puts_its_middle_where_asked() {
        let direction = ViewDirection::Named(StandardView::Top);
        let b = bounds(&direction, [[10.0, 20.0, 0.0], [30.0, 60.0, 5.0]]);
        assert_eq!((b.width(), b.height()), (20.0, 40.0));
        // The box's middle is at 20, 40 in the view: half of it at 1:2.
        assert_eq!(placed([100.0, 100.0], &b, 0.5), [90.0, 80.0]);
    }
}
