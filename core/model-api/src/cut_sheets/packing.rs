// SPDX-License-Identifier: MIT
//! A cut sheet's material and the nesting of its parts (mitcad#7222;
//! reference/sheet-metal.md, "nest_cut_sheet").
//!
//! [`nest_sheet`] lays a cut sheet's parts out with Nest Parts' engine
//! (`mitcad_model_drawing::nesting`): the path each part's cut takes, half
//! the kerf outside its outline and inside its holes, is what is packed,
//! with the other half as its margin, so that the spacing is the material
//! left between two cuts and no cut reaches into a neighbor. A part with a
//! grain turns only along the sheet's. Parts that do not fit on the sheet
//! go on to further sheets of the same size; one that fits on no empty
//! sheet refuses the whole nesting.
//!
//! What the layout was nested with is kept ([`NestedWith`]); [`out_of_date`]
//! says in words what is another size since.

use std::cell::Cell;
use std::collections::HashMap;

use super::nest::{panel_grain, stock_contour};
use super::{CutSheetsLocal, Layout, kerf, next_name};
use crate::ApiError;
use mitcad_model::cam::CamValue;
use mitcad_model::cam::nest::{NestStock as Stock, PartGrain, StockGrain};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, ModelError};
use mitcad_model_drawing::P2;
use mitcad_model_drawing::cut_sheet::{self, OutlineLoop, PartView};
use mitcad_model_drawing::cut_sheet_def::{
    self as def, CutPart, CutSheet, DEFAULT_SPACING, NestedPart, NestedWith,
};
use mitcad_model_drawing::def::Drawing;
use mitcad_model_drawing::nesting::{self, NestItem, NestRules, NestStep, NestStock, Unplaced};

/// How far two lengths may be apart and still be the same, mm.
const SAME: f64 = 1e-6;

/// The material a cut sheet is cut from.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Material {
    /// Its box from the sheet's lower left corner.
    pub(super) size: P2,
    /// An offcut's contour; none for a whole rectangle.
    pub(super) offcut: Option<Vec<P2>>,
}

impl Material {
    fn rectangle(size: P2) -> Self {
        Material { size, offcut: None }
    }

    /// Its outline.
    pub(super) fn contour(&self) -> Vec<P2> {
        let [w, h] = self.size;
        self.offcut
            .clone()
            .unwrap_or_else(|| vec![[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]])
    }

    /// Whether loops reach out of it.
    pub(super) fn left_by(&self, loops: &[OutlineLoop]) -> bool {
        match &self.offcut {
            None => cut_sheet::off_sheet(loops, self.size[0], self.size[1]),
            Some(contour) => loops
                .iter()
                .filter(|l| l.outer)
                .any(|l| !nesting::lies_in(contour, &l.polygon())),
        }
    }
}

/// The size of the sheet's rectangle, mm, or why it is none.
pub(super) fn rectangle<K: Kernel>(doc: &Document<K>, cut: &CutSheet) -> Result<P2, String> {
    let size = [
        kerf::length(doc, &cut.width)?,
        kerf::length(doc, &cut.height)?,
    ];
    def::check_size(size[0], size[1])?;
    Ok(size)
}

/// The sheet's material: its offcut, else its rectangle.
pub(super) fn material<K: Kernel>(doc: &Document<K>, cut: &CutSheet) -> Result<Material, String> {
    let Some(offcut) = &cut.offcut else {
        return Ok(Material::rectangle(rectangle(doc, cut)?));
    };
    let stock = Stock::Offcut {
        sketch: offcut.sketch,
        region: offcut.region.clone(),
        grain: cut.grain,
    };
    let contour = stock_contour(doc, &stock).map_err(|e| e.0)?;
    let size = contour.iter().fold([0.0f64; 2], |size, p| {
        [size[0].max(p[0]), size[1].max(p[1])]
    });
    Ok(Material {
        size,
        offcut: Some(contour),
    })
}

/// The material to draw when it cannot be worked out: as it was nested,
/// else the default size.
pub(super) fn stand_in(cut: &CutSheet) -> Material {
    let size = cut
        .nested
        .as_ref()
        .map_or([def::DEFAULT_WIDTH, def::DEFAULT_HEIGHT], |n| n.size);
    Material::rectangle(size)
}

/// The room between the cuts and from the edges, mm.
fn rules<K: Kernel>(doc: &Document<K>, cut: &CutSheet) -> Result<NestRules, String> {
    let of = |value: Option<&CamValue>, what: &str, or: f64| -> Result<f64, String> {
        let Some(value) = value else {
            return Ok(or);
        };
        let room = kerf::length(doc, value)?;
        if room < 0.0 {
            return Err(format!("the {what} must not be negative, got {room}"));
        }
        Ok(room)
    };
    let spacing = of(cut.spacing.as_ref(), "gap", DEFAULT_SPACING)?;
    Ok(NestRules {
        spacing,
        edge: of(cut.edge.as_ref(), "edge clearance", spacing)?,
    })
}

/// How a nesting is asked for; what is left out stays as the sheet has it.
#[derive(Debug, Default)]
pub(super) struct Ask<'a> {
    /// Between the cuts, and from the edges unless `edge` is given.
    pub(super) gap: Option<&'a CamValue>,
    pub(super) edge: Option<&'a CamValue>,
    /// The most sheets there are, the offcut not counted.
    pub(super) sheets: Option<u32>,
}

impl Ask<'_> {
    /// Kept with the cut sheet, checked.
    pub(super) fn keep<K: Kernel>(
        &self,
        doc: &Document<K>,
        cut: &mut CutSheet,
    ) -> Result<(), ApiError> {
        if let Some(gap) = self.gap {
            cut.spacing = Some(gap.clone());
            cut.edge = None;
        }
        if let Some(edge) = self.edge {
            cut.edge = Some(edge.clone());
        }
        if self.sheets == Some(0) {
            return Err(ApiError("There must be at least one sheet.".to_owned()));
        }
        rules(doc, cut).map(|_| ()).map_err(ApiError)
    }
}

/// A part's outline as it is packed: the path of its cut, with half the
/// kerf as its margin; its holes when others may lie in them.
fn packed(view: &PartView, kerf: f64) -> Option<NestItem> {
    let paths = cut_sheet::kerf_compensated(&view.outline.loops, kerf);
    let polygon = paths
        .iter()
        .filter(|l| l.outer)
        .map(OutlineLoop::polygon)
        .max_by(|a, b| {
            nesting::polygon_area(a)
                .abs()
                .total_cmp(&nesting::polygon_area(b).abs())
        })?;
    // A hole no wider than the kerf turns inside out: nothing lies in it.
    let holes = paths
        .iter()
        .filter(|l| !l.outer && l.signed_area() < 0.0)
        .map(OutlineLoop::polygon)
        .collect();
    (polygon.len() >= 3).then_some(NestItem {
        polygon,
        angles: vec![0.0],
        shape: 0,
        holes,
        margin: kerf / 2.0,
    })
}

/// A part's grain in its outline's coordinates, degrees; none: free.
fn grain_of<K: Kernel>(doc: &Document<K>, part: &CutPart, view: &PartView) -> Option<f64> {
    let (lo, hi) = view.outline.bounds()?;
    let along_length = if hi[0] - lo[0] >= hi[1] - lo[1] {
        0.0
    } else {
        90.0
    };
    match part.grain {
        Some(PartGrain::Free) => None,
        Some(PartGrain::Length) => Some(along_length),
        Some(PartGrain::Width) => Some(along_length + 90.0),
        // A Flat Pattern has no place in the design to take it from.
        None => {
            let frame = view.frame.as_ref()?;
            panel_grain(doc, part.body, &frame.transform?, frame.x, frame.y)
        }
    }
}

/// How much of the material the parts cover, 0 to 1.
pub(super) fn used(layout: &Layout) -> f64 {
    let covered: f64 = layout
        .parts
        .iter()
        .flat_map(|s| &s.loops)
        .map(OutlineLoop::signed_area)
        .sum();
    let whole = nesting::polygon_area(&layout.material.contour()).abs();
    if whole > 0.0 { covered / whole } else { 0.0 }
}

/// Where a part added by hand goes: the highest, then leftmost free place
/// among those there, else beside the sheet.
pub(super) struct FreePlaces {
    material: Material,
    others: Vec<NestItem>,
    /// The right end of what is there.
    right: f64,
}

/// The room left about a part added by hand, mm.
const HAND: NestRules = NestRules {
    spacing: DEFAULT_SPACING,
    edge: DEFAULT_SPACING,
};

impl FreePlaces {
    pub(super) fn on(layout: &Layout) -> Self {
        let mut places = FreePlaces {
            material: layout.material.clone(),
            others: Vec::new(),
            right: layout.material.size[0],
        };
        for state in &layout.parts {
            match &state.view {
                Ok(view) => {
                    places.take(
                        view,
                        state.part.place,
                        state.part.rotation,
                        state.kerf.width,
                    );
                }
                // The box it is shown as.
                Err(_) => {
                    let (lo, hi) = super::part_box(state);
                    places.right = places.right.max(hi[0]);
                    places.others.push(NestItem {
                        polygon: vec![lo, [hi[0], lo[1]], hi, [lo[0], hi[1]]],
                        angles: vec![0.0],
                        shape: 0,
                        holes: Vec::new(),
                        margin: 0.0,
                    });
                }
            }
        }
        places
    }

    /// A part lies there now.
    pub(super) fn take(&mut self, view: &PartView, place: P2, degrees: f64, kerf: f64) {
        let Some(item) = packed(view, kerf) else {
            return;
        };
        let turned = nesting::placed_point(cut_sheet::middle(&view.outline), degrees, [0.0; 2]);
        let by = [place[0] - turned[0], place[1] - turned[1]];
        let polygon: Vec<P2> = item
            .polygon
            .iter()
            .map(|p| nesting::placed_point(*p, degrees, by))
            .collect();
        self.right = polygon.iter().map(|p| p[0]).fold(self.right, f64::max);
        self.others.push(NestItem { polygon, ..item });
    }

    /// The place of the middle of a part's box.
    pub(super) fn find(&self, view: &PartView, kerf: f64) -> P2 {
        let middle = cut_sheet::middle(&view.outline);
        let found = packed(view, kerf).and_then(|item| {
            nesting::free_place(&self.material.contour(), &self.others, &item, HAND)
        });
        if let Some(at) = found {
            return [middle[0] + at[0], middle[1] + at[1]];
        }
        let (lo, hi) = view.outline.bounds().unwrap_or(([0.0; 2], [0.0; 2]));
        let half = [(hi[0] - lo[0]) / 2.0, (hi[1] - lo[1]) / 2.0];
        [
            self.right + DEFAULT_SPACING + kerf + half[0],
            self.material.size[1] - half[1],
        ]
    }
}

/// Every part of a cut sheet nested: the drawing's own sheet laid out, and
/// the further sheets its parts went on to, not yet in the design. A part
/// that cannot be worked out keeps its place on the first.
pub(super) fn nest_sheet<K: Kernel>(
    doc: &Document<K>,
    drawing: &mut Drawing,
    most: Option<u32>,
) -> Result<Vec<Drawing>, ApiError> {
    let component = drawing.component;
    let Some(cut) = drawing.cut_sheet.clone() else {
        return Err(ApiError(format!("{} is not a cut sheet", drawing.name)));
    };
    let rules = rules(doc, &cut).map_err(ApiError)?;
    let own = kerf::own(doc, &cut).map_err(ApiError)?;
    // The offcut first, then as many rectangles as needed.
    let whole = Material::rectangle(rectangle(doc, &cut).map_err(ApiError)?);
    let mut materials = Vec::new();
    if cut.offcut.is_some() {
        materials.push(material(doc, &cut).map_err(ApiError)?);
    }
    materials.push(whole);
    let stocks: Vec<NestStock> = materials
        .iter()
        .map(|m| NestStock {
            contour: m.contour(),
            count: if m.offcut.is_some() { Some(1) } else { most },
            offcut: m.offcut.is_some(),
        })
        .collect();

    // What is packed; copies of one part are of one shape.
    let mut views = Vec::new();
    let mut items: Vec<NestItem> = Vec::new();
    let mut left: Vec<CutPart> = Vec::new();
    let mut shapes: HashMap<String, usize> = HashMap::new();
    for part in &cut.parts {
        let Ok(view) = doc.part_view(component, part) else {
            left.push(part.clone());
            continue;
        };
        let kerf = kerf::part_kerf(doc, own, part.body).width;
        let Some(mut item) = packed(&view, kerf) else {
            left.push(part.clone());
            continue;
        };
        let grain = grain_of(doc, part, &view);
        item.angles = nesting::grain_angles(grain, cut.grain.degrees());
        let key = format!(
            "{}|{}|{:?}|{}|{:?}",
            part.body,
            part.occurrence
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default(),
            part.face.as_ref().map(ToString::to_string),
            part.flat,
            grain
        );
        let next = shapes.len();
        item.shape = *shapes.entry(key).or_insert(next);
        items.push(item);
        views.push((part, view, kerf));
    }

    // A nesting that takes long runs in the application's job: it shows how
    // far it has come and its Cancel stops it.
    let result = watched(
        doc,
        |item| doc.body_name(views[item].0.body),
        |watch| nesting::nest_watched(&items, &stocks, rules, watch),
    )?;
    match result.unplaced.first() {
        Some((_, Unplaced::FitsNoStock)) => {
            return Err(ApiError(
                "A component is larger than the sheet, with its grain and the room from the edges: make the sheet larger."
                    .to_owned(),
            ));
        }
        Some((_, Unplaced::NoStockLeft)) => {
            return Err(ApiError(
                "The components need more sheets than there are: allow more sheets or make them larger."
                    .to_owned(),
            ));
        }
        None => {}
    }

    // Each sheet's parts, in their order.
    let mut sheets: Vec<CutSheet> = result
        .sheets
        .iter()
        .map(|stock| {
            let material = &materials[*stock];
            CutSheet {
                parts: Vec::new(),
                offcut: cut.offcut.clone().filter(|_| material.offcut.is_some()),
                nested: Some(NestedWith {
                    size: material.size,
                    spacing: rules.spacing,
                    edge: rules.edge,
                    parts: Vec::new(),
                }),
                ..cut.clone()
            }
        })
        .collect();
    for p in &result.placed {
        let (part, view, kerf) = &views[p.item];
        let sheet = &mut sheets[p.sheet];
        sheet.parts.push(CutPart {
            place: nesting::placed_point(cut_sheet::middle(&view.outline), p.degrees, p.at),
            rotation: def::normalized_degrees(p.degrees),
            ..(*part).clone()
        });
        if let Some(nested) = &mut sheet.nested {
            nested.parts.push(NestedPart {
                id: part.id,
                size: size_of(view),
                kerf: *kerf,
            });
        }
    }
    let mut sheets = sheets.into_iter();
    let Some(mut first) = sheets.next() else {
        // Nothing to lay out: what the nesting asked for stays with it.
        drawing.cut_sheet = Some(cut.clone());
        return Ok(Vec::new());
    };
    first.parts.extend(left);
    first.parts.sort_by_key(|p| p.id);
    drawing.cut_sheet = Some(first);
    let mut names = vec![drawing.name.clone()];
    Ok(sheets
        .map(|sheet| {
            let mut further = drawing.clone();
            further.name = further_name(doc, drawing, &names);
            names.push(further.name.clone());
            further.exported = 0;
            further.cut_sheet = Some(sheet);
            further
        })
        .collect())
}

/// Runs a nesting so that the job it runs in shows how far it has come
/// (`name` gives the part being placed) and its Cancel stops it.
pub(super) fn watched<K: Kernel, T>(
    doc: &Document<K>,
    name: impl Fn(usize) -> String,
    nest: impl FnOnce(&dyn Fn(NestStep) -> bool) -> Option<T>,
) -> Result<T, ApiError> {
    let Some(monitor) = doc.monitor() else {
        return nest(&|_| true).ok_or_else(|| ModelError::Cancelled.into());
    };
    let shown = Cell::new(None);
    let watch = |step: NestStep| {
        if shown.replace(Some(step.done)) != Some(step.done) {
            if let Some(item) = step.item {
                monitor.evaluating(&name(item));
            }
            monitor.test_pause();
        }
        monitor.enter(step.done, step.total).is_ok()
    };
    nest(&watch).ok_or_else(|| ModelError::Cancelled.into())
}

/// The name of a further sheet: the next free `CutSheet<n>` after one of
/// those, else the sheet's own name with a number.
fn further_name<K: Kernel>(doc: &Document<K>, drawing: &Drawing, given: &[String]) -> String {
    let numbered = drawing
        .name
        .strip_prefix("CutSheet")
        .is_some_and(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit()));
    if numbered {
        return next_name(doc.drawings(), drawing.component, given);
    }
    (2..)
        .map(|n| format!("{} {n}", drawing.name))
        .find(|name| {
            !given.contains(name)
                && !doc
                    .drawings()
                    .iter()
                    .any(|d| d.component == drawing.component && d.name == *name)
        })
        .expect("a free name")
}

/// The box of a part's outline before it is turned.
fn size_of(view: &PartView) -> P2 {
    view.outline
        .bounds()
        .map_or([0.0; 2], |(lo, hi)| [hi[0] - lo[0], hi[1] - lo[1]])
}

/// Why the layout is out of date with what it was nested from, in words;
/// empty when it is not, or was never nested.
pub(super) fn out_of_date<K: Kernel>(
    doc: &Document<K>,
    cut: &CutSheet,
    layout: &Layout,
) -> Vec<&'static str> {
    let Some(nested) = &cut.nested else {
        return Vec::new();
    };
    let apart = |a: f64, b: f64| (a - b).abs() > SAME;
    let mut why = Vec::new();
    if layout.problems.is_empty() && (0..2).any(|k| apart(layout.material.size[k], nested.size[k]))
    {
        why.push("The sheet's size has changed since its components were nested.");
    }
    if rules(doc, cut).is_ok_and(|r| apart(r.spacing, nested.spacing) || apart(r.edge, nested.edge))
    {
        why.push("The spacing has changed since the components were nested.");
    }
    let of = |differs: &dyn Fn(&NestedPart, P2, f64) -> bool| {
        nested.parts.iter().any(|n| {
            layout.parts.iter().any(|s| {
                s.part.id == n.id
                    && s.view
                        .as_ref()
                        .is_ok_and(|view| differs(n, size_of(view), s.kerf.width))
            })
        })
    };
    if of(&|n, size, _| (0..2).any(|k| apart(size[k], n.size[k]))) {
        why.push("A component has another size than when it was nested.");
    }
    if of(&|n, _, kerf| apart(kerf, n.kerf)) {
        why.push("The kerf has changed since the components were nested.");
    }
    why
}

/// The grain's name as the commands take it.
pub(super) fn grain_name(grain: StockGrain) -> &'static str {
    match grain {
        StockGrain::Width => "width",
        StockGrain::Height => "height",
    }
}
