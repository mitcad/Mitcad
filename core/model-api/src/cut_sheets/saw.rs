// SPDX-License-Identifier: MIT
//! Saw plans (`reference/sheet-metal.md`, "plan_saw_cuts"): a design's
//! rectangular sheet parts cut from sheets with straight cuts, for a table
//! or panel saw. A saw plan is a cut sheet with [`CutSheet::saw`]; its pages
//! are the different sheets, each with its cuts in words
//! (`saw_pages.rs`), and the layout comes from `straight_cuts.rs`.
//!
//! - `plan_saw_cuts` makes a plan or changes one and lays it out again;
//!   with the plan alone it computes it again from the model as it is now.
//! - `search_saw_savings` tries a parameter's values and tells how many
//!   sheets each takes; the design is as it was afterwards.
//! - `export_saw_plan` writes the pages as a PDF.
//! - The queries `saw_plan` and `saw_plan_parts` read a plan and the sheet
//!   parts a new one starts with.

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::kerf::length;
use super::{CutSheetsLocal, next_name};
use crate::ApiError;
use crate::annotations::present;
use crate::dispatch::named_enum;
use crate::drawings::{groups_json, pens_json};
use mitcad_model::PlateLimits;
use mitcad_model::cam::CamValue;
use mitcad_model::cam::nest::PartGrain;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, ModelError};
use mitcad_model_build::EditBuild;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::cut_sheet::PartView;
use mitcad_model_drawing::cut_sheet_def::{CutPart, CutSheet};
use mitcad_model_drawing::def::{Drawing, DrawingSheet, DrawingUid};
use mitcad_model_drawing::saw_pages::{self, Lengths, SawPage};
use mitcad_model_drawing::saw_plan_def::{
    SawPart, SawPlan, SawStock, SawnGroup, SawnKind, SawnOf, SawnPart, SawnPiece, SawnPlan,
    SawnSheet,
};
use mitcad_model_drawing::sheet::Sheet;
use mitcad_model_drawing::straight_cuts::{self, Kind, PieceOf, Rules, Stock, Stopped};

/// Lengths this close are the same, mm.
const SAME: f64 = 1e-3;
/// The values a savings search tries at most.
const MOST_VALUES: usize = 200;
/// A sheet this little used is told: its parts may come from elsewhere.
const LITTLE_USED: f64 = 0.35;
/// A piece left over at least this much of the sheet is told in words.
const KEPT_PIECE: f64 = 0.1;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum SawCommand {
        "plan_saw_cuts" => Plan(Box<PlanSawCutsCommand>),
        "search_saw_savings" => Savings(Box<SavingsCommand>),
        "export_saw_plan" => Export {
            drawing: String,
            path: String,
        },
    }
}

/// `plan_saw_cuts`: a new plan (`drawing` left out) or one with the fields
/// given changed, laid out.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct PlanSawCutsCommand {
    #[serde(default)]
    drawing: Option<String>,
    #[serde(default)]
    component: Option<String>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    stocks: Option<Vec<SawStock>>,
    #[serde(default)]
    kerf: Option<CamValue>,
    #[serde(default)]
    trim: Option<CamValue>,
    #[serde(default)]
    narrow: Option<CamValue>,
    /// The parts; null: every visible sheet part of the design.
    #[serde(default, deserialize_with = "present")]
    parts: Option<Option<Vec<SawPart>>>,
}

/// `search_saw_savings`.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SavingsCommand {
    drawing: String,
    parameter: String,
    from: CamValue,
    to: CamValue,
    step: CamValue,
}

/// The `saw_plan` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SawPlanQuery {
    drawing: String,
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: SawCommand,
) -> Result<Value, ApiError> {
    match command {
        SawCommand::Plan(c) => plan(doc, *c),
        SawCommand::Savings(c) => savings(doc, &c),
        SawCommand::Export { drawing, path } => {
            let (drawing, _) = find(doc, &drawing)?;
            export(doc, &drawing, None, &path, false, &|_| Ok(()))
        }
    }
}

/// A saw plan by its drawing's id or name.
fn find<K: Kernel>(doc: &Document<K>, text: &str) -> Result<(Drawing, SawPlan), ApiError> {
    let (drawing, cut) = doc.find_cut_sheet(text)?;
    let plan = cut
        .saw
        .ok_or_else(|| ApiError(format!("{} is not a saw plan", drawing.name)))?;
    Ok((drawing, plan))
}

fn lengths<K: Kernel>(doc: &Document<K>) -> Lengths {
    let unit = doc.parameters().context().default_length_unit;
    Lengths {
        millimetres: unit.millimetres(),
        symbol: unit.symbol(),
    }
}

/// A part's name: its component's when the body is its only one, else the
/// body's own.
fn short_name<K: Kernel>(doc: &Document<K>, body: BodyUid) -> String {
    match doc.body_component(body) {
        Some(c) if !c.is_root() && doc.physical_component_bodies(c).len() <= 1 => {
            doc.assembly().name(c)
        }
        _ => doc.body_name(body),
    }
}

/// A part's name in a plan: with its component's before it where another
/// part of the plan has the same.
fn part_name<K: Kernel>(doc: &Document<K>, parts: &[SawPart], body: BodyUid) -> String {
    let name = short_name(doc, body);
    let shared = parts
        .iter()
        .any(|p| p.body != body && short_name(doc, p.body) == name);
    match doc.body_component(body) {
        Some(c) if shared && !c.is_root() && doc.physical_component_bodies(c).len() > 1 => {
            format!("{}/{name}", doc.assembly().name(c))
        }
        _ => name,
    }
}

/// Names in one text, those that differ by a running number alone as
/// `Upright 1–6`.
fn joined(names: &[String]) -> String {
    let split = |name: &str| -> Option<(String, u32)> {
        let stem = name.trim_end_matches(|c: char| c.is_ascii_digit());
        let digits = &name[stem.len()..];
        (!stem.is_empty() && !digits.starts_with('0'))
            .then(|| Some((stem.to_owned(), digits.parse().ok()?)))?
    };
    // A run's stem, first number and last number so far.
    type Run = (String, u32, u32);
    let mut runs: Vec<(String, Option<Run>)> = Vec::new();
    for name in names {
        match (split(name), runs.last_mut()) {
            (Some((stem, n)), Some((_, Some((of, _, last))))) if *of == stem && n == *last + 1 => {
                *last = n;
            }
            (Some((stem, n)), _) => runs.push((name.clone(), Some((stem, n, n)))),
            (None, _) => runs.push((name.clone(), None)),
        }
    }
    let said: Vec<String> = runs
        .into_iter()
        .map(|(name, run)| match run {
            Some((_, first, last)) if last > first => format!("{name}–{last}"),
            _ => name,
        })
        .collect();
    said.join(" / ")
}

// --- What the model says of the parts ----------------------------------------

/// A sheet part as the model has it now.
#[derive(Debug, Clone)]
struct Measured {
    /// The longer and the shorter side of the rectangle around it.
    size: P2,
    /// Whether it is that rectangle but for its holes.
    rectangle: bool,
    bent: bool,
    thickness: f64,
    material: String,
    /// How many the design places.
    quantity: u32,
}

/// The rectangle with the least area around an outline, one side along one
/// of its edges: its longer and shorter side, and whether the outline fills
/// it.
fn rectangle(view: &PartView) -> Option<(P2, bool)> {
    let outer: Vec<_> = view.outline.loops.iter().filter(|l| l.outer).collect();
    let points: Vec<P2> = outer.iter().flat_map(|l| l.polygon()).collect();
    let mut best: Option<(f64, P2)> = None;
    for l in &outer {
        let polygon = l.polygon();
        for (i, a) in polygon.iter().enumerate() {
            let b = polygon[(i + 1) % polygon.len()];
            let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
            let long = dx.hypot(dy);
            if long < SAME {
                continue;
            }
            let (x, y) = (dx / long, dy / long);
            let along = |f: &dyn Fn(&P2) -> f64| {
                let (lo, hi) = points
                    .iter()
                    .map(f)
                    .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                        (lo.min(v), hi.max(v))
                    });
                hi - lo
            };
            let w = along(&|p| p[0] * x + p[1] * y);
            let h = along(&|p| p[1] * x - p[0] * y);
            // The first of the same area is kept: rounding decides nothing.
            if best.is_none_or(|(area, _)| w * h < area * (1.0 - 1e-9)) {
                best = Some((w * h, [w.max(h), w.min(h)]));
            }
        }
    }
    let (area, size) = best?;
    let filled: f64 = outer.iter().map(|l| l.signed_area()).sum();
    let round = |v: f64| (v * 1e4).round() / 1e4;
    let full = outer.len() == 1 && (area - filled).abs() <= SAME * (size[0] + size[1]);
    Some((size.map(round), full))
}

/// Every sheet part of the design, by its body.
fn sheet_parts<K: Kernel>(doc: &Document<K>) -> BTreeMap<BodyUid, Result<Measured, String>> {
    doc.sheet_metal_list()
        .into_iter()
        .map(|row| {
            let part = CutPart {
                id: 1,
                body: row.body,
                occurrence: None,
                face: None,
                place: [0.0; 2],
                rotation: 0.0,
                flat: true,
                marks: Vec::new(),
                grain: None,
                coped: None,
            };
            let measured = doc.flat_part_view(&part).and_then(|view| {
                let (size, rectangle) =
                    rectangle(&view).ok_or_else(|| "its Flat Pattern has no outline".to_owned())?;
                let thickness = row
                    .thickness
                    .ok_or_else(|| "its thickness is not known".to_owned())?;
                Ok(Measured {
                    size,
                    rectangle,
                    bent: row.bends.is_some_and(|n| n > 0),
                    thickness: (thickness * 1e4).round() / 1e4,
                    material: row.material.clone(),
                    quantity: u32::try_from(row.quantity).unwrap_or(u32::MAX),
                })
            });
            (row.body, measured)
        })
        .collect()
}

/// The parts a new plan starts with: every sheet part the model view shows.
/// Those a saw does not make as they are (bent ones, other shapes than
/// rectangles) are listed but left out.
fn design_parts<K: Kernel>(
    doc: &Document<K>,
    known: &BTreeMap<BodyUid, Result<Measured, String>>,
) -> Vec<SawPart> {
    let shown = doc.shown_bodies();
    known
        .iter()
        .filter(|(body, _)| shown.shows(**body, None))
        .map(|(body, measured)| SawPart {
            body: *body,
            count: None,
            grain: PartGrain::Free,
            left_out: !measured.as_ref().is_ok_and(|m| m.rectangle && !m.bent),
            around: false,
        })
        .collect()
}

// --- Laying out --------------------------------------------------------------

/// A plan's own lengths, worked out and checked.
struct Set {
    kerf: f64,
    trim: f64,
    /// Each stock's shorter and longer side, and the thickness it is for.
    stocks: Vec<(P2, Option<f64>)>,
}

fn set_of<K: Kernel>(doc: &Document<K>, plan: &SawPlan) -> Result<Set, String> {
    let kerf = length(doc, &plan.kerf)?;
    if !(0.0..=20.0).contains(&kerf) {
        return Err("the kerf must be from 0 to 20 mm".to_owned());
    }
    let trim = length(doc, &plan.trim)?;
    if !(0.0..=500.0).contains(&trim) {
        return Err("the edge trim must be from 0 to 500 mm".to_owned());
    }
    if length(doc, &plan.narrow)? < 0.0 {
        return Err("the narrowest strip to tell about cannot be negative".to_owned());
    }
    let stocks = plan
        .stocks
        .iter()
        .map(|stock| {
            let (w, h) = (length(doc, &stock.width)?, length(doc, &stock.height)?);
            if !(w > 0.0 && h > 0.0 && w <= 100_000.0 && h <= 100_000.0) {
                return Err("a sheet needs a width and a length above zero".to_owned());
            }
            let thickness = stock
                .thickness
                .as_ref()
                .map(|t| length(doc, t))
                .transpose()?;
            Ok(([w.min(h), w.max(h)], thickness))
        })
        .collect::<Result<_, String>>()?;
    Ok(Set { kerf, trim, stocks })
}

/// A piece and what it is cut into moved along an axis.
fn shift(piece: &mut SawnPiece, axis: usize, by: f64) {
    piece.at[axis] += by;
    if let SawnOf::Lengthwise(pieces) | SawnOf::Across(pieces) = &mut piece.of {
        for piece in pieces {
            shift(piece, axis, by);
        }
    }
}

/// The pieces the fence is set to first, then those cut to size later (what
/// is over beside a part in them counts for none), what is left over last.
fn set_first(pieces: &mut [SawnPiece], axis: usize) {
    let [first, second, ..] = &pieces[..] else {
        return;
    };
    let mut at = first.at[axis];
    let kerf = second.at[axis] - at - first.size[axis];
    pieces.sort_by_key(|p| match p.of {
        SawnOf::Waste => 2,
        _ if p.size[axis] - saw_pages::needed(p, axis, kerf) > 1e-3 => 1,
        _ => 0,
    });
    for piece in pieces {
        shift(piece, axis, at - piece.at[axis]);
        at += piece.size[axis] + kerf;
    }
}

fn sawn_piece(piece: &straight_cuts::Piece) -> SawnPiece {
    SawnPiece {
        at: piece.at,
        size: piece.size,
        of: match &piece.of {
            PieceOf::Part { kind, .. } => SawnOf::Part(*kind),
            PieceOf::Waste => SawnOf::Waste,
            PieceOf::Cut { axis, pieces } => {
                let mut pieces: Vec<SawnPiece> = pieces.iter().map(sawn_piece).collect();
                set_first(&mut pieces, *axis);
                if *axis == 0 {
                    SawnOf::Lengthwise(pieces)
                } else {
                    SawnOf::Across(pieces)
                }
            }
        },
    }
}

/// The plan's parts as they are cut now, or why one cannot be.
fn wanted<K: Kernel>(
    doc: &Document<K>,
    plan: &SawPlan,
    known: &BTreeMap<BodyUid, Result<Measured, String>>,
) -> Result<Vec<SawnPart>, String> {
    let mut out = Vec::new();
    for (i, part) in plan.parts.iter().enumerate() {
        if part.left_out {
            continue;
        }
        let name = part_name(doc, &plan.parts, part.body);
        let measured = match known.get(&part.body) {
            Some(Ok(measured)) => measured,
            Some(Err(why)) => return Err(format!("{name} cannot be sawn: {why}")),
            None => {
                return Err(format!(
                    "{name} is no longer a sheet part of the design: leave it out of the saw plan"
                ));
            }
        };
        if !measured.rectangle && !part.around {
            return Err(format!(
                "{name} is not a rectangle: leave it out, or saw the rectangle around it"
            ));
        }
        let count = part.count.unwrap_or(measured.quantity);
        if count > 0 {
            out.push(SawnPart {
                part: i,
                size: measured.size,
                count,
                thickness: measured.thickness,
                material: measured.material.clone(),
            });
        }
    }
    Ok(out)
}

/// Parts laid out, each thickness and material by itself.
fn lay_out<K: Kernel>(
    doc: &Document<K>,
    plan: &SawPlan,
    set: &Set,
    parts: Vec<SawnPart>,
) -> Result<SawnPlan, ApiError> {
    let same = |a: f64, b: f64| (a - b).abs() < SAME;
    let mut groups: Vec<(f64, String, Vec<&SawnPart>)> = Vec::new();
    for part in &parts {
        match groups
            .iter_mut()
            .find(|(t, m, _)| same(*t, part.thickness) && *m == part.material)
        {
            Some((_, _, of)) => of.push(part),
            None => groups.push((part.thickness, part.material.clone(), vec![part])),
        }
    }
    groups.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
    let unit = lengths(doc);
    let total = groups.len();
    let mut out = Vec::new();
    for (n, (thickness, material, of)) in groups.into_iter().enumerate() {
        // Parts of one size with the same grain are one kind.
        let mut kinds: Vec<(PartGrain, SawnKind, u32)> = Vec::new();
        for part in of {
            let grain = plan.parts[part.part].grain;
            match kinds.iter_mut().find(|(g, kind, _)| {
                *g == grain && same(kind.size[0], part.size[0]) && same(kind.size[1], part.size[1])
            }) {
                Some((_, kind, count)) => {
                    kind.parts.push(part.part);
                    *count += part.count;
                }
                None => kinds.push((
                    grain,
                    SawnKind {
                        size: part.size,
                        parts: vec![part.part],
                    },
                    part.count,
                )),
            }
        }
        // The sheet's longer side is its height and its grain.
        let shapes: Vec<Kind> = kinds
            .iter()
            .map(|(grain, kind, count)| {
                let [long, short] = kind.size;
                Kind {
                    size: match grain {
                        PartGrain::Width => [long, short],
                        _ => [short, long],
                    },
                    upright: true,
                    turned: *grain == PartGrain::Free,
                    count: *count,
                }
            })
            .collect();
        let usable: Vec<usize> = (0..set.stocks.len())
            .filter(|i| set.stocks[*i].1.is_none_or(|t| same(t, thickness)))
            .collect();
        let name = |kind: &SawnKind| kind_name(doc, plan, kind);
        if usable.is_empty() {
            return Err(ApiError(format!(
                "there is no sheet {} thick for {}",
                unit.text(thickness),
                name(&kinds[0].1)
            )));
        }
        let stocks: Vec<Stock> = usable
            .iter()
            .map(|i| Stock {
                size: set.stocks[*i].0,
                count: plan.stocks[*i].count,
            })
            .collect();
        let rules = Rules {
            kerf: set.kerf,
            trim: set.trim,
        };
        let monitor = doc.monitor();
        if let Some(monitor) = &monitor {
            monitor.evaluating(&name(&kinds[0].1));
        }
        let layout = straight_cuts::lay_out(&shapes, &stocks, rules, &|| {
            monitor.as_ref().is_none_or(|m| m.enter(n, total).is_ok())
        })
        .map_err(|stopped| match stopped {
            Stopped::FitsNoSheet(kind) => {
                let (grain, kind, _) = &kinds[kind];
                let bound = if *grain == PartGrain::Free {
                    ""
                } else {
                    " with its grain along the sheet's"
                };
                ApiError(format!(
                    "{} ({} {}) fits on no sheet{bound}: add a larger sheet, or leave it out",
                    name(kind),
                    unit.size(kind.size),
                    unit.symbol
                ))
            }
            Stopped::NoSheetLeft => ApiError(format!(
                "there are not enough sheets for the {} components",
                unit.text(thickness)
            )),
            Stopped::TooMany => ApiError(format!(
                "the saw plan would take more than {} sheets",
                straight_cuts::MAX_SHEETS
            )),
            Stopped::Cancelled => ModelError::Cancelled.into(),
        })?;
        out.push(SawnGroup {
            thickness,
            material,
            kinds: kinds.into_iter().map(|(_, kind, _)| kind).collect(),
            sheets: layout
                .sheets
                .iter()
                .map(|s| SawnSheet {
                    stock: usable[s.stock],
                    copies: s.copies,
                    cuts: s.cuts,
                    settings: s.settings,
                    piece: sawn_piece(&s.piece),
                })
                .collect(),
            bound: layout.bound,
        });
    }
    Ok(SawnPlan {
        kerf: set.kerf,
        trim: set.trim,
        stocks: set.stocks.iter().map(|(size, _)| *size).collect(),
        parts,
        groups: out,
    })
}

/// The plan worked out from the model as it is now.
fn saw<K: Kernel>(doc: &Document<K>, plan: &SawPlan) -> Result<SawnPlan, ApiError> {
    let set = set_of(doc, plan).map_err(ApiError)?;
    let parts = wanted(doc, plan, &sheet_parts(doc)).map_err(ApiError)?;
    if parts.is_empty() {
        return Err(ApiError(
            "The saw plan has no components to cut: convert the design's plates to sheet parts first, or take components in."
                .to_owned(),
        ));
    }
    lay_out(doc, plan, &set, parts)
}

// --- The commands ------------------------------------------------------------

fn plan<K: Kernel>(doc: &mut Document<K>, c: PlanSawCutsCommand) -> Result<Value, ApiError> {
    let old = c.drawing.as_ref().map(|text| find(doc, text)).transpose()?;
    if old.is_some() && c.component.is_some() {
        return Err(ApiError("component is only for a new saw plan".to_owned()));
    }
    let mut plan = old.as_ref().map(|(_, p)| p.clone()).unwrap_or_default();
    // Computed again alone, it is no edit in the undo's words.
    let again = c.stocks.is_none()
        && c.kerf.is_none()
        && c.trim.is_none()
        && c.narrow.is_none()
        && c.parts.is_none()
        && c.name.is_none();
    if let Some(stocks) = c.stocks {
        plan.stocks = stocks;
    }
    if let Some(kerf) = c.kerf {
        plan.kerf = kerf;
    }
    if let Some(trim) = c.trim {
        plan.trim = trim;
    }
    if let Some(narrow) = c.narrow {
        plan.narrow = narrow;
    }
    match c.parts {
        Some(Some(parts)) => plan.parts = parts,
        Some(None) => plan.parts = design_parts(doc, &sheet_parts(doc)),
        None if old.is_none() => plan.parts = design_parts(doc, &sheet_parts(doc)),
        None => {}
    }
    plan.sawn = None;
    plan.check().map_err(ApiError)?;
    plan.sawn = Some(saw(doc, &plan)?);
    let uid = match old {
        Some((old, _)) => {
            let mut changed = old.clone();
            if let Some(name) = c.name {
                changed.name = name;
            }
            if let Some(cut) = &mut changed.cut_sheet {
                cut.saw = Some(plan);
            }
            let label = if again {
                format!("Compute {} Again", old.name)
            } else {
                format!("Edit {}", old.name)
            };
            doc.set_drawing(old.uid, label, changed)?;
            old.uid
        }
        None => {
            let component = match &c.component {
                Some(text) => doc.component_by_ref(text)?,
                None => ComponentUid::ROOT,
            };
            let name = c.name.unwrap_or_else(|| next_plan_name(doc, component));
            doc.add_drawing(Drawing {
                uid: DrawingUid(0),
                name,
                component,
                sheets: vec![DrawingSheet::new("Sheet1").into()],
                revisions: Vec::new(),
                exported: 0,
                defaults: Default::default(),
                cut_sheet: Some(CutSheet {
                    saw: Some(plan),
                    ..CutSheet::default()
                }),
                instructions: None,
                drafting: Default::default(),
            })?
        }
    };
    let (drawing, plan) = find(doc, &uid.to_string())?;
    let mut answer = json!({
        "drawing": uid,
        "name": drawing.name,
        "component": drawing.component,
    });
    put_sheets(doc, &plan, &mut answer);
    Ok(answer)
}

/// The next free `Saw Plan <n>` in a component's Drawings folder.
fn next_plan_name<K: Kernel>(doc: &Document<K>, component: ComponentUid) -> String {
    let taken = |name: &str| {
        doc.drawings()
            .iter()
            .any(|d| d.component == component && d.name == name)
    };
    (1..)
        .map(|n| format!("Saw Plan {n}"))
        .find(|name| !taken(name))
        .unwrap_or_else(|| next_name(doc.drawings(), component, &[]))
}

/// Each value of a parameter with how many sheets the plan then takes. The
/// design is put back as it was, whatever happens.
fn savings<K: Kernel>(doc: &mut Document<K>, c: &SavingsCommand) -> Result<Value, ApiError> {
    let (_, plan) = find(doc, &c.drawing)?;
    let of = |value: &CamValue| length(doc, value).map_err(ApiError);
    let (from, to, step) = (of(&c.from)?, of(&c.to)?, of(&c.step)?);
    if step <= 0.0 || to < from {
        return Err(ApiError(
            "the search needs a step above zero and a last value that is not below the first"
                .to_owned(),
        ));
    }
    let steps = ((to - from) / step + 1e-9).floor();
    if steps >= MOST_VALUES as f64 {
        return Err(ApiError(format!(
            "the search tries at most {MOST_VALUES} values: take a longer step"
        )));
    }
    let values: Vec<f64> = (0..=steps as usize)
        .map(|n| {
            let value = from + n as f64 * step;
            (value * 1e6).round() / 1e6
        })
        .collect();
    let start = doc.command_start();
    let tried = try_values(doc, &plan, &c.parameter, &values);
    doc.back_to_start(start)?;
    let rows = tried?;
    // The last value of each run of the same number of sheets.
    let count = |row: &Value| row["sheets"].as_u64();
    let changes: Vec<Value> = rows
        .windows(2)
        .filter(|pair| count(&pair[0]) != count(&pair[1]))
        .map(|pair| {
            json!({
                "last": pair[0]["value"],
                "sheets": count(&pair[0]),
                "next": pair[1]["value"],
                "next_sheets": count(&pair[1]),
            })
        })
        .collect();
    Ok(json!({
        "drawing": c.drawing,
        "parameter": c.parameter,
        "values": rows,
        "changes": changes,
    }))
}

fn try_values<K: Kernel>(
    doc: &mut Document<K>,
    plan: &SawPlan,
    parameter: &str,
    values: &[f64],
) -> Result<Vec<Value>, ApiError> {
    let mut rows = Vec::new();
    for value in values {
        doc.set_parameter_value(parameter, *value)?;
        rows.push(match saw(doc, plan) {
            Ok(sawn) => json!({
                "value": value,
                "sheets": sawn.groups.iter().map(SawnGroup::count).sum::<usize>(),
                "bound": sawn.groups.iter().map(|g| g.bound).sum::<usize>(),
            }),
            Err(error) => {
                // A cancel ends the search; anything else is this value's.
                if doc.monitor().is_some_and(|m| m.is_cancelled()) {
                    return Err(ModelError::Cancelled.into());
                }
                json!({"value": value, "problem": error.0})
            }
        });
    }
    Ok(rows)
}

// --- What a plan says --------------------------------------------------------

/// What changed since the plan was laid out, in words.
fn out_of_date<K: Kernel>(
    doc: &Document<K>,
    plan: &SawPlan,
    known: &BTreeMap<BodyUid, Result<Measured, String>>,
) -> Vec<String> {
    let Some(sawn) = &plan.sawn else {
        return vec!["the saw plan has not been computed".to_owned()];
    };
    let near = |a: f64, b: f64| (a - b).abs() < SAME;
    let mut out = Vec::new();
    match set_of(doc, plan) {
        Err(why) => out.push(why),
        Ok(set) => {
            if !near(set.kerf, sawn.kerf) {
                out.push("the kerf changed".to_owned());
            }
            if !near(set.trim, sawn.trim) {
                out.push("the edge trim changed".to_owned());
            }
            let alike = set.stocks.len() == sawn.stocks.len()
                && set
                    .stocks
                    .iter()
                    .zip(&sawn.stocks)
                    .all(|((a, _), b)| near(a[0], b[0]) && near(a[1], b[1]));
            if !alike {
                out.push("the sheets' size changed".to_owned());
            }
        }
    }
    let unit = lengths(doc);
    match wanted(doc, plan, known) {
        Err(why) => out.push(why),
        Ok(now) => {
            for i in 0..plan.parts.len() {
                let is = now.iter().find(|p| p.part == i);
                let was = sawn.parts.iter().find(|p| p.part == i);
                let name = || part_name(doc, &plan.parts, plan.parts[i].body);
                match (was, is) {
                    (Some(was), Some(is)) => {
                        if !near(was.size[0], is.size[0]) || !near(was.size[1], is.size[1]) {
                            out.push(format!(
                                "{} is now {} {}",
                                name(),
                                unit.size(is.size),
                                unit.symbol
                            ));
                        }
                        if !near(was.thickness, is.thickness) {
                            out.push(format!(
                                "{} is now {} thick",
                                name(),
                                unit.text(is.thickness)
                            ));
                        }
                        if was.material != is.material {
                            out.push(format!("{} is now of {}", name(), is.material));
                        }
                        if was.count != is.count {
                            out.push(format!("the design now has {} of {}", is.count, name()));
                        }
                    }
                    (None, None) => {}
                    (Some(_), None) => out.push(format!("the design has no {} now", name())),
                    (None, Some(_)) => out.push(format!("{} came into the plan", name())),
                }
            }
        }
    }
    out
}

/// A kind's name: its parts' names.
fn kind_name<K: Kernel>(doc: &Document<K>, plan: &SawPlan, kind: &SawnKind) -> String {
    let mut names: Vec<String> = Vec::new();
    for part in &kind.parts {
        let name = part_name(doc, &plan.parts, plan.parts[*part].body);
        if !names.contains(&name) {
            names.push(name);
        }
    }
    joined(&names)
}

/// How much of a sheet its parts cover, 0 to 1.
fn covered(sheet: &SawnSheet, size: P2) -> f64 {
    let parts: f64 = sheet
        .piece
        .leaves()
        .iter()
        .filter(|p| matches!(p.of, SawnOf::Part(_)))
        .map(|p| p.area())
        .sum();
    parts / (size[0] * size[1])
}

/// The plan's pages, a sheet each, in the order its groups have them.
fn pages<K: Kernel>(doc: &Document<K>, plan: &SawPlan) -> Vec<SawPage> {
    let Some(sawn) = &plan.sawn else {
        return Vec::new();
    };
    let unit = lengths(doc);
    let narrow = length(doc, &plan.narrow).unwrap_or(0.0);
    let mut left_out: Vec<String> = plan
        .parts
        .iter()
        .filter(|p| p.left_out)
        .map(|p| part_name(doc, &plan.parts, p.body))
        .collect();
    left_out.dedup();
    let other = if left_out.is_empty() {
        String::new()
    } else {
        format!("From other material: {}.", joined(&left_out))
    };
    let mut out = Vec::new();
    let mut first = 1;
    for group in &sawn.groups {
        let kinds: Vec<(String, P2)> = group
            .kinds
            .iter()
            .map(|kind| (kind_name(doc, plan, kind), kind.size))
            .collect();
        let grain = group
            .kinds
            .iter()
            .flat_map(|k| &k.parts)
            .any(|p| plan.parts[*p].grain != PartGrain::Free);
        // The sheet with the least on it, when it is worth a word.
        let least = group
            .sheets
            .iter()
            .enumerate()
            .filter(|(_, s)| s.copies == 1 && group.count() > 1)
            .map(|(i, s)| (i, covered(s, sawn.stocks[s.stock])))
            .filter(|(_, used)| *used <= LITTLE_USED)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i);
        for (i, sheet) in group.sheets.iter().enumerate() {
            let size = sawn.stocks[sheet.stock];
            let last = first + sheet.copies - 1;
            let title = if sheet.copies == 1 {
                format!("Sheet {first}")
            } else {
                format!("Sheets {first}–{last} ({} pcs)", sheet.copies)
            };
            first = last + 1;
            let mut info = format!(
                "{} {}, sheet {}, kerf {}",
                group.material,
                unit.text(group.thickness),
                unit.size(size),
                unit.text(sawn.kerf)
            );
            info.push('.');
            let mut notes = Vec::new();
            for (axis, side) in [(0, "width"), (1, "length")] {
                if let Some(spare) = saw_pages::spare(&sheet.piece, axis, sawn.kerf)
                    && spare < narrow
                {
                    notes.push(format!(
                        "Only {} of the sheet's {side} is over: measure the sheet before sawing.",
                        unit.text(spare.max(0.0))
                    ));
                }
            }
            if least == Some(i) {
                let parts = sheet
                    .piece
                    .leaves()
                    .iter()
                    .filter(|p| matches!(p.of, SawnOf::Part(_)))
                    .count();
                notes.push(if parts == 1 {
                    "If this component comes from other material, this sheet is not needed."
                        .to_owned()
                } else {
                    format!(
                        "If these {parts} components come from other material, this sheet is not needed."
                    )
                });
            }
            out.push(SawPage {
                title,
                info,
                other: other.clone(),
                size,
                trim: sawn.trim,
                kerf: sawn.kerf,
                narrow,
                piece: sheet.piece.clone(),
                kinds: kinds.clone(),
                grain,
                notes,
            });
        }
    }
    out
}

/// The sheets and the totals of a plan in an answer.
fn put_sheets<K: Kernel>(doc: &Document<K>, plan: &SawPlan, answer: &mut Value) {
    let Some(sawn) = &plan.sawn else {
        return;
    };
    let unit = lengths(doc);
    let pages = pages(doc, plan);
    let mut page = pages.iter();
    let mut groups = Vec::new();
    // A note with the sheets it is on: one said of several is said once.
    let mut noted: Vec<(&String, Vec<&str>)> = Vec::new();
    let mut index = 0;
    for group in &sawn.groups {
        let mut area = 0.0;
        let mut used = 0.0;
        let mut largest: Option<P2> = None;
        let mut sheets = Vec::new();
        for sheet in &group.sheets {
            let size = sawn.stocks[sheet.stock];
            let copies = f64::from(sheet.copies);
            area += copies * size[0] * size[1];
            used += copies * covered(sheet, size) * size[0] * size[1];
            let left: Vec<P2> = sheet
                .piece
                .leaves()
                .iter()
                .filter(|p| p.of == SawnOf::Waste && p.area() >= KEPT_PIECE * size[0] * size[1])
                .map(|p| [p.size[1], p.size[0]])
                .collect();
            for piece in &left {
                if largest.is_none_or(|l| piece[0] * piece[1] > l[0] * l[1]) {
                    largest = Some(*piece);
                }
            }
            let mut counts = vec![0u32; group.kinds.len()];
            for leaf in sheet.piece.leaves() {
                if let SawnOf::Part(kind) = leaf.of {
                    counts[kind] += 1;
                }
            }
            let parts: Vec<Value> = counts
                .iter()
                .enumerate()
                .filter(|(_, n)| **n > 0)
                .map(|(kind, n)| {
                    json!({
                        "name": kind_name(doc, plan, &group.kinds[kind]),
                        "size": group.kinds[kind].size,
                        "count": n,
                    })
                })
                .collect();
            let Some(page) = page.next() else {
                break;
            };
            for note in page.notes.iter().filter(|n| n.starts_with("Only ")) {
                match noted.iter_mut().find(|(said, _)| *said == note) {
                    Some((_, titles)) => titles.push(&page.title),
                    None => noted.push((note, vec![&page.title])),
                }
            }
            sheets.push(json!({
                "sheet": index,
                "title": page.title,
                "copies": sheet.copies,
                "width": size[0],
                "length": size[1],
                "used": covered(sheet, size),
                "cuts": sheet.cuts,
                "settings": sheet.settings,
                "parts": parts,
                "left_over": left,
                "steps": saw_pages::steps(page, unit),
                "notes": page.notes,
            }));
            index += 1;
        }
        let count = group.count();
        groups.push(json!({
            "thickness": group.thickness,
            "material": group.material,
            "count": count,
            "bound": group.bound,
            // No plan takes fewer sheets.
            "optimal": count <= group.bound,
            "used": if area > 0.0 { used / area } else { 0.0 },
            "largest_left_over": largest,
            "sheets": sheets,
        }));
    }
    answer["count"] = json!(sawn.groups.iter().map(SawnGroup::count).sum::<usize>());
    answer["groups"] = json!(groups);
    let warnings: Vec<String> = noted
        .iter()
        .map(|(note, titles)| {
            if titles.len() > 1 && titles.len() == pages.len() {
                format!("Every sheet: {note}")
            } else {
                format!("{}: {note}", titles.join(", "))
            }
        })
        .collect();
    answer["warnings"] = json!(warnings);
}

fn part_row<K: Kernel>(
    doc: &Document<K>,
    parts: &[SawPart],
    part: &SawPart,
    known: &BTreeMap<BodyUid, Result<Measured, String>>,
) -> Value {
    let mut row = json!({
        "body": part.body,
        "name": part_name(doc, parts, part.body),
        "component": doc.body_component(part.body),
        "count": part.count,
        "grain": part.grain,
        "left_out": part.left_out,
        "around": part.around,
    });
    match known.get(&part.body) {
        Some(Ok(m)) => {
            row["length"] = json!(m.size[0]);
            row["width"] = json!(m.size[1]);
            row["thickness"] = json!(m.thickness);
            row["material"] = json!(m.material);
            row["quantity"] = json!(m.quantity);
            row["rectangle"] = json!(m.rectangle);
            row["bent"] = json!(m.bent);
        }
        Some(Err(why)) => row["problem"] = json!(why),
        None => row["problem"] = json!("it is no longer a sheet part of the design"),
    }
    row
}

/// The design's solids that are plates but no sheet parts yet.
fn plates_left<K: Kernel>(doc: &Document<K>) -> usize {
    doc.detect_sheet_parts(&PlateLimits::default())
        .iter()
        .filter(|row| row.proposed())
        .count()
}

/// `saw_plan`: the plan as it was asked and laid out, what made it out of
/// date, and what of the design is not in it.
pub(crate) fn plan_json<K: Kernel>(
    doc: &Document<K>,
    query: &SawPlanQuery,
) -> Result<Value, ApiError> {
    let (drawing, plan) = find(doc, &query.drawing)?;
    let known = sheet_parts(doc);
    let all = design_parts(doc, &known);
    let more: Vec<Value> = all
        .iter()
        .filter(|p| !p.left_out && !plan.parts.iter().any(|q| q.body == p.body))
        .map(|p| part_row(doc, &all, p, &known))
        .collect();
    let mut answer = json!({
        "drawing": drawing.uid,
        "name": drawing.name,
        "component": drawing.component,
        "stocks": plan.stocks,
        "kerf": plan.kerf,
        "trim": plan.trim,
        "narrow": plan.narrow,
        "parts": plan.parts.iter().map(|p| part_row(doc, &plan.parts, p, &known)).collect::<Vec<_>>(),
        "not_in_plan": more,
        "plates_to_convert": plates_left(doc),
        "out_of_date": out_of_date(doc, &plan, &known),
    });
    put_sheets(doc, &plan, &mut answer);
    Ok(answer)
}

/// `saw_plan_parts`: what a new plan starts with.
pub(crate) fn parts_json<K: Kernel>(doc: &Document<K>) -> Value {
    let known = sheet_parts(doc);
    let all = design_parts(doc, &known);
    let plan = SawPlan::default();
    json!({
        "stocks": plan.stocks,
        "kerf": plan.kerf,
        "trim": plan.trim,
        "narrow": plan.narrow,
        "parts": all
            .iter()
            .map(|p| part_row(doc, &all, p, &known))
            .collect::<Vec<_>>(),
        "plates_to_convert": plates_left(doc),
    })
}

/// The plan's pages as drawn sheets; an empty page for a plan without any.
fn drawn<K: Kernel>(doc: &Document<K>, drawing: &Drawing, plan: &SawPlan) -> Vec<Sheet> {
    let mut sheets = saw_pages::pages(&pages(doc, plan), lengths(doc));
    if sheets.is_empty() {
        sheets.push(Sheet {
            width: saw_pages::PAGE[0],
            height: saw_pages::PAGE[1],
            title: drawing.name.clone(),
            groups: Vec::new(),
            widths: Default::default(),
        });
    }
    sheets
}

/// A saw plan's rows in the list of drawings, one for each page.
pub(crate) fn listed<K: Kernel>(doc: &Document<K>, plan: &SawPlan) -> Vec<Value> {
    let rows: Vec<Value> = pages(doc, plan)
        .iter()
        .map(|p| json!({"name": p.title, "size": "A4", "views": 0}))
        .collect();
    if rows.is_empty() {
        vec![json!({"name": "Sheet1", "size": "A4", "views": 0})]
    } else {
        rows
    }
}

/// The `drawing` query of a saw plan: its pages, the asked one with what is
/// drawn on it.
pub(crate) fn drawing_json<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    plan: &SawPlan,
    page: usize,
    geometry: bool,
) -> Result<Value, ApiError> {
    let sheets = drawn(doc, drawing, plan);
    // A page fewer after a change: the last one.
    let page = page.min(sheets.len() - 1);
    let rows: Vec<Value> = sheets
        .iter()
        .enumerate()
        .map(|(i, sheet)| {
            let mut row = json!({
                "name": sheet.title,
                "size": "A4",
                "orientation": "landscape",
                "projection": "third_angle",
                "width": sheet.width,
                "height": sheet.height,
                "title_block": {},
                "template": null,
                "units": "mm",
                "views": [],
                "scale": "1:1",
                "warnings": [],
                "annotations": [],
                "title_fields": [],
            });
            if geometry && i == page {
                row["groups"] = groups_json(sheet);
                row["pens"] = pens_json(&sheet.widths);
            }
            row
        })
        .collect();
    let mut answer = json!({
        "drawing": drawing.uid,
        "name": drawing.name,
        "component": drawing.component,
        "component_name": doc.assembly().name(drawing.component),
        "kind": "cut_sheet",
        "saw_plan": true,
        "sheet": page,
        "sheets": rows,
        "revisions": [],
        "next_revision": "A",
        "datum_letters": [],
        "decimals": null,
        "text_height": null,
        "out_of_date": out_of_date(doc, plan, &sheet_parts(doc)),
    });
    put_sheets(doc, plan, &mut answer);
    Ok(answer)
}

/// The plan's pages, or one of them, written as a PDF, or as an SVG file
/// each (the second and later named `<name>-2.svg`, …).
pub(crate) fn export<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    page: Option<usize>,
    path: &str,
    svg: bool,
    check: &dyn Fn(&str) -> Result<(), String>,
) -> Result<Value, ApiError> {
    let plan = drawing
        .cut_sheet
        .as_ref()
        .and_then(|cut| cut.saw.as_ref())
        .ok_or_else(|| ApiError(format!("{} is not a saw plan", drawing.name)))?;
    let mut sheets = drawn(doc, drawing, plan);
    if let Some(page) = page {
        if page >= sheets.len() {
            return Err(ApiError(format!("{} has no such sheet", drawing.name)));
        }
        sheets = vec![sheets.swap_remove(page)];
    }
    let written: Vec<(String, Vec<u8>)> = if svg {
        sheets
            .iter()
            .enumerate()
            .map(|(i, sheet)| {
                let file = if i == 0 {
                    path.to_owned()
                } else {
                    crate::drawing::numbered(path, i + 1)
                };
                (file, mitcad_model_drawing::svg::write(sheet).into_bytes())
            })
            .collect()
    } else {
        let bytes = mitcad_model_drawing::pdf::write(&sheets, &drawing.name);
        vec![(path.to_owned(), bytes)]
    };
    for (file, _) in &written {
        check(file).map_err(ApiError)?;
    }
    for (file, bytes) in &written {
        std::fs::write(file, bytes).map_err(|e| ApiError(format!("cannot write {file}: {e}")))?;
    }
    let late = out_of_date(doc, plan, &sheet_parts(doc));
    Ok(json!({
        "path": path,
        "files": written.iter().map(|(file, _)| file).collect::<Vec<_>>(),
        "format": if svg { "svg" } else { "pdf" },
        "drawing": drawing.uid,
        "name": drawing.name,
        "sheets": sheets.len(),
        "out_of_date": late,
        "warnings": if late.is_empty() {
            Vec::new()
        } else {
            vec![format!(
                "{} is out of date with the design: compute it again",
                drawing.name
            )]
        },
    }))
}
