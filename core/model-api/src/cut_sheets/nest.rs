// SPDX-License-Identifier: MIT
//! Nest Parts (mitcad#3362, reference/manufacturing.md, "Nest Parts"): parts of the
//! design laid out on stock sheets for a CNC router, a milling setup per
//! sheet, and the job's PDF with a page per sheet.
//!
//! `nest_parts` works the layout out and keeps it with the design
//! (`Document::put_cam_nest`, `mitcad_model::cam::nest`):
//!
//! - Each part is seen along its machined face as a cut sheet's part is
//!   (`CutSheetsLocal::part_view`: its largest planar face unless one is
//!   chosen, its silhouette along the face's normal), and its outer
//!   outline is what is packed. Pockets and blind holes are not in the
//!   outline: they are machining of the blank.
//! - Its thickness is its extent along the face's normal; it has one
//!   nominal thickness when a planar face faces up at its top (the
//!   machined face) and one faces down at its bottom. The job's thickness
//!   is the one given, else the parts' most common one; a part of another
//!   thickness, and one without a nominal thickness, is listed and not
//!   placed.
//! - Its grain, degrees in its outline's coordinates: along the longer or
//!   the shorter side of its outline's box as set, else a BUILD panel's
//!   own (its record's, else along its longer side, `grain_of`), else
//!   free. A part with grain turns only so that its grain runs along its
//!   stock's (`nesting::grain_angles`).
//! - The stock: rectangles `width` × `height` (as many as needed, or
//!   `count`), offcuts drawn as a sketch's closed profile without holes.
//!   The packing is `mitcad_model_drawing::nesting::nest`.
//!
//! The sheets lie side by side to the right of the design (their
//! undersides at the design's Z 0), each copy's body there with its
//! machined face up. Every copy has a key (`S03-7`, its sheet's id and its
//! number there in reading order) shared by the PDF, the setups' bodies
//! and the `cam_nests` query.

use mitcad_model_cam::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::CutSheetsLocal;
use crate::ApiError;
use crate::annotations::present;
use crate::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::assembly::inverse;
use mitcad_model::cam::SetupRef;
use mitcad_model::cam::nest::{
    CamNest, NestCopy, NestIssue, NestIssueKind, NestLayout, NestPart, NestSheet, NestStock,
    PartGrain, sheet_id,
};
use mitcad_model::expr::LengthUnit;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model_build::{BuildRole, Grain, PartsBuild, grain_of};
use mitcad_model_drawing::P2;
use mitcad_model_drawing::cut_sheet::PartView;
use mitcad_model_drawing::cut_sheet_def::CutPart;
use mitcad_model_drawing::nesting::{self, NestItem, NestRules, PagePart, PageSheet, Unplaced};
use mitcad_vec3::{cross, dot};

/// How far apart two thicknesses or faces may be and still match, mm
/// (the import's geometric tolerance, mitcad#224).
const TOLERANCE: f64 = 0.01;
/// The room between the design and the first sheet, and between sheets,
/// mm.
const SHEET_GAP: f64 = 200.0;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum NestCommand {
        "nest_parts" => Nest(Box<NestPartsCommand>),
        "delete_nest" => Delete {
            nest: u32,
        },
        "export_nest_pdf" => ExportPdf {
            nest: u32,
            path: String,
        },
    }
}

/// `nest_parts`: a new nest (`nest` left out) or one nested again with
/// the fields given changed.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct NestPartsCommand {
    #[serde(default)]
    nest: Option<u32>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    parts: Option<Vec<NestPart>>,
    #[serde(default)]
    stocks: Option<Vec<NestStock>>,
    #[serde(default)]
    spacing: Option<f64>,
    #[serde(default)]
    edge: Option<f64>,
    /// The job's thickness; null: the parts' most common one.
    #[serde(default, deserialize_with = "present")]
    thickness: Option<Option<f64>>,
    /// A setup whose machine, post settings and operations the new
    /// sheets' setups copy.
    #[serde(default)]
    template: Option<SetupRef>,
    /// Fixed places of the copies, one per copy (mitcad#5795, Insert
    /// Sheet Parts' Keep Layout): nothing is packed. An empty list takes
    /// the places away (the parts are nested again); left out, a nest
    /// nested again keeps its places.
    #[serde(default)]
    places: Option<Vec<mitcad_model::cam::nest::NestPlace>>,
}

/// Runs a nest command.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: NestCommand,
) -> Result<Value, ApiError> {
    match command {
        NestCommand::Nest(c) => nest_parts(doc, *c),
        NestCommand::Delete { nest } => {
            doc.delete_cam_nest(nest)?;
            Ok(json!({ "nest": nest }))
        }
        NestCommand::ExportPdf { nest, path } => export_pdf(doc, nest, &path),
    }
}

fn nest_parts<K: Kernel>(doc: &mut Document<K>, c: NestPartsCommand) -> Result<Value, ApiError> {
    let mut nest = match c.nest {
        Some(id) => doc
            .cam()
            .nest(id)
            .cloned()
            .ok_or_else(|| ApiError("There is no such nest.".to_owned()))?,
        None => CamNest {
            id: 0,
            name: next_name(doc),
            parts: Vec::new(),
            stocks: Vec::new(),
            spacing: 6.0,
            edge: 10.0,
            thickness: None,
            layout: NestLayout::default(),
            places: Vec::new(),
        },
    };
    // New parts without places of their own are nested (mitcad#5795).
    match c.places {
        Some(places) => nest.places = places,
        None if c.parts.is_some() => nest.places.clear(),
        None => {}
    }
    if let Some(name) = c.name {
        nest.name = name;
    }
    if let Some(parts) = c.parts {
        nest.parts = parts;
    }
    if let Some(stocks) = c.stocks {
        nest.stocks = stocks;
    }
    if let Some(spacing) = c.spacing {
        nest.spacing = spacing;
    }
    if let Some(edge) = c.edge {
        nest.edge = edge;
    }
    if let Some(thickness) = c.thickness {
        nest.thickness = thickness;
    }
    nest.check().map_err(ApiError)?;
    nest.layout = lay_out(doc, &nest)?;
    let layout = nest.layout.clone();
    let (id, setups) = doc.put_cam_nest(nest, c.template.as_ref())?;
    let warnings: Vec<String> = layout
        .issues
        .iter()
        .map(|i| format!("{}: {}", i.name, i.message))
        .collect();
    Ok(json!({
        "nest": id,
        "thickness": layout.thickness,
        "sheets": layout.sheets.iter().map(|s| s.id.clone()).collect::<Vec<_>>(),
        "setups": setups,
        "copies": layout.copies.len(),
        "issues": layout.issues,
        "warnings": warnings,
    }))
}

/// `Nest 1`, `Nest 2`, …: the first name no nest has.
fn next_name<K: Kernel>(doc: &Document<K>) -> String {
    (1..)
        .map(|n| format!("Nest {n}"))
        .find(|name| {
            !doc.cam()
                .nests
                .iter()
                .any(|n| n.name.trim().eq_ignore_ascii_case(name))
        })
        .expect("a free name")
}

/// A part worked out: what is packed of it and how its copies are placed.
struct Worked {
    /// Its outer outline in its outline's coordinates.
    polygon: Vec<P2>,
    /// All its loops, for the PDF.
    loops: Vec<Vec<P2>>,
    /// From its body's component's coordinates to its outline's (x, y)
    /// and its depth along the face's normal (z).
    view: Transform,
    /// Its depth range along the normal.
    low: f64,
    high: f64,
    face: mitcad_model::topo::FaceName,
    /// Its grain in its outline's coordinates, degrees; none: free.
    grain: Option<f64>,
    name: String,
    /// Length and width of its outline's box, mm.
    size: [f64; 2],
}

/// Why a part cannot be nested, with its kind.
type Refusal = (NestIssueKind, String);

/// A part's outline, depth and grain (see the module's text).
fn work_out<K: Kernel>(doc: &Document<K>, part: &NestPart) -> Result<Worked, Refusal> {
    let unreadable = |text: &str| (NestIssueKind::Unreadable, text.to_owned());
    let shape = doc.body_shape(part.body).ok_or_else(|| {
        unreadable("The part's body is not in the design at the timeline marker.")
    })?;
    let cut = CutPart {
        id: 1,
        body: part.body,
        occurrence: (!part.occurrence.is_empty()).then(|| part.occurrence.clone()),
        face: part.face.clone(),
        place: [0.0, 0.0],
        rotation: 0.0,
        flat: false,
        marks: Vec::new(),
    };
    let view: std::sync::Arc<PartView> = doc
        .part_view(ComponentUid::ROOT, &cut)
        .map_err(|_| unreadable("The part's outline seen along its face cannot be worked out."))?;
    let frame = view.frame.as_ref().ok_or_else(|| {
        unreadable("The part's outline seen along its face cannot be worked out.")
    })?;
    let placed = frame.transform.unwrap_or(Transform::IDENTITY);
    let normal = cross(frame.x, frame.y);
    let to_view = Transform {
        linear: [frame.x, frame.y, normal],
        translation: [0.0; 3],
    };
    let view_of = to_view.after(&placed);
    let face: mitcad_model::topo::FaceName = view
        .face
        .parse()
        .map_err(|_| unreadable("The part's face cannot be read."))?;

    // Its depth along the normal: the body turned so that the normal is Z.
    let kernel = doc.kernel();
    let turned = kernel
        .transform_shape(shape, &view_of, None)
        .map_err(|_| unreadable("The part's body cannot be measured."))?;
    let bounds = kernel
        .bounding_box(&turned)
        .ok()
        .flatten()
        .ok_or_else(|| unreadable("The part's body is empty."))?;
    let (low, high) = (bounds.min[2], bounds.max[2]);
    // One nominal thickness: a planar face up at the top and one down at
    // the bottom.
    let mut top = false;
    let mut bottom = false;
    for info in kernel.faces(shape).unwrap_or_default() {
        if info.surface != "plane" {
            continue;
        }
        let Some(name) = info.names.first().and_then(|n| n.parse().ok()) else {
            continue;
        };
        let Ok(plane) = kernel.face_plane(shape, &name) else {
            continue;
        };
        let n = view_of.apply_vector(plane.normal);
        let length = dot(n, n).sqrt();
        if length <= 0.0 {
            continue;
        }
        let up = n[2] / length;
        let depth = view_of.apply_point(plane.origin)[2];
        if up > 1.0 - 1e-9 && (depth - high).abs() <= TOLERANCE {
            top = true;
        }
        if up < -1.0 + 1e-9 && (depth - low).abs() <= TOLERANCE {
            bottom = true;
        }
    }
    if !(top && bottom) {
        return Err((
            NestIssueKind::NoNominalThickness,
            "The part is not of one thickness: it needs a flat face on top and one underneath."
                .to_owned(),
        ));
    }

    // Its outer outline: the largest outer loop.
    let polygons: Vec<(bool, Vec<P2>)> = view
        .outline
        .loops
        .iter()
        .map(|l| (l.outer, l.polygon()))
        .collect();
    let polygon = polygons
        .iter()
        .filter(|(outer, p)| *outer && p.len() >= 3)
        .max_by(|a, b| {
            nesting::polygon_area(&a.1)
                .abs()
                .total_cmp(&nesting::polygon_area(&b.1).abs())
        })
        .map(|(_, p)| p.clone())
        .ok_or_else(|| unreadable("The part has no outline seen along its face."))?;
    let (lo, hi) = polygon.iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        },
    );
    let (w, h) = (hi[0] - lo[0], hi[1] - lo[1]);
    let along_length = if w >= h { 0.0 } else { 90.0 };
    let grain = match part.grain {
        Some(PartGrain::Free) => None,
        Some(PartGrain::Length) => Some(along_length),
        Some(PartGrain::Width) => Some(along_length + 90.0),
        None => panel_grain(doc, part, &placed, frame.x, frame.y),
    };
    Ok(Worked {
        loops: polygons.into_iter().map(|(_, p)| p).collect(),
        polygon,
        view: view_of,
        low,
        high,
        face,
        grain,
        name: source_name(doc, part),
        size: [w.max(h), w.min(h)],
    })
}

/// A BUILD panel's grain in its outline's coordinates (degrees), from its
/// record or along its longer side; none for another body, or a panel
/// seen along its edge.
fn panel_grain<K: Kernel>(
    doc: &Document<K>,
    part: &NestPart,
    placed: &Transform,
    x: [f64; 3],
    y: [f64; 3],
) -> Option<f64> {
    let component = doc.body_component(part.body)?;
    let info = doc.part_info(component)?;
    if info.meta.role != BuildRole::Panel {
        return None;
    }
    let bounds = doc.part_bounds(component)?;
    let (grain, _) = grain_of(
        info.record.grain.as_deref(),
        bounds.max[0] - bounds.min[0],
        bounds.max[1] - bounds.min[1],
    );
    let along = match grain {
        Grain::Width => [1.0, 0.0, 0.0],
        Grain::Height => [0.0, 1.0, 0.0],
    };
    let d = placed.apply_vector(along);
    let (u, v) = (dot(d, x), dot(d, y));
    (u.hypot(v) > 1e-6).then(|| v.atan2(u).to_degrees())
}

/// A part's name: its component's when the body is its component's only
/// one, else the component's and the body's, the body's for the design's
/// own bodies.
fn source_name<K: Kernel>(doc: &Document<K>, part: &NestPart) -> String {
    let body = doc.body_name(part.body);
    match doc.body_component(part.body) {
        Some(c) if !c.is_root() => {
            let component = doc.assembly().name(c);
            if doc.component_bodies(c).len() <= 1 {
                component
            } else {
                format!("{component}/{body}")
            }
        }
        _ => body,
    }
}

/// A stock's usable contour, its lower left corner at the origin, and
/// whether it is an offcut.
fn stock_contour<K: Kernel>(doc: &Document<K>, stock: &NestStock) -> Result<Vec<P2>, ApiError> {
    match stock {
        NestStock::Rectangle { width, height, .. } => Ok(vec![
            [0.0, 0.0],
            [*width, 0.0],
            [*width, *height],
            [0.0, *height],
        ]),
        NestStock::Offcut { sketch, region, .. } => {
            let (_, profile) = doc.profile_region(*sketch, region).ok_or_else(|| {
                ApiError("An offcut's sketch profile is gone: draw it again.".to_owned())
            })?;
            let polygons = profile.polygons();
            if polygons.len() != 1 {
                return Err(ApiError(
                    "An offcut is a closed sketch profile without holes.".to_owned(),
                ));
            }
            let mut points: Vec<P2> = Vec::new();
            for p in &polygons[0] {
                if points
                    .last()
                    .is_none_or(|q| (q[0] - p[0]).hypot(q[1] - p[1]) > 1e-9)
                {
                    points.push(*p);
                }
            }
            if points.len() > 1 {
                let (a, b) = (points[0], points[points.len() - 1]);
                if (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-9 {
                    points.pop();
                }
            }
            if points.len() < 3 {
                return Err(ApiError("An offcut's sketch profile is empty.".to_owned()));
            }
            let lo = points.iter().fold([f64::INFINITY; 2], |lo, p| {
                [lo[0].min(p[0]), lo[1].min(p[1])]
            });
            Ok(points
                .iter()
                .map(|p| [p[0] - lo[0], p[1] - lo[1]])
                .collect())
        }
    }
}

/// The parts' most common thickness (the one of most copies, the thicker
/// of two as common).
fn common_thickness(thicknesses: &[(f64, u32)]) -> Option<f64> {
    let mut groups: Vec<(f64, u32)> = Vec::new();
    for &(t, n) in thicknesses {
        match groups.iter_mut().find(|(g, _)| (g - t).abs() <= TOLERANCE) {
            Some(group) => group.1 += n,
            None => groups.push((t, n)),
        }
    }
    groups
        .into_iter()
        .max_by(|a, b| a.1.cmp(&b.1).then(a.0.total_cmp(&b.0)))
        .map(|(t, _)| t)
}

/// A length in the design's unit, to a tenth of a millimetre (thousandths
/// of larger units), without trailing zeros.
fn length(mm: f64, unit: LengthUnit) -> String {
    let decimals = if unit.millimetres() > 1.0 { 3 } else { 1 };
    let text = format!("{:.*}", decimals, mm / unit.millimetres());
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// A cut size: `720 × 560 × 18 mm`.
fn size_text(size: [f64; 3], unit: LengthUnit) -> String {
    format!(
        "{} × {} × {} {}",
        length(size[0], unit),
        length(size[1], unit),
        length(size[2], unit),
        unit.symbol()
    )
}

/// Where the sheets start: right of the design's bodies, at their front.
fn sheets_start<K: Kernel>(doc: &Document<K>) -> [f64; 3] {
    let kernel = doc.kernel();
    let mut right = 0.0f64;
    let mut front = f64::INFINITY;
    for instance in doc.instances() {
        let Some(shape) = doc.body_shape(instance.body) else {
            continue;
        };
        let Ok(Some(b)) = kernel.bounding_box(shape) else {
            continue;
        };
        for corner in b.corners() {
            let p = instance.transform.apply_point(corner);
            right = right.max(p[0]);
            front = front.min(p[1]);
        }
    }
    [
        right + SHEET_GAP,
        if front.is_finite() { front } else { 0.0 },
        0.0,
    ]
}

/// A nest's layout (see the module's text).
fn lay_out<K: Kernel>(doc: &Document<K>, nest: &CamNest) -> Result<NestLayout, ApiError> {
    let contours: Vec<Vec<P2>> = nest
        .stocks
        .iter()
        .map(|s| stock_contour(doc, s))
        .collect::<Result<_, _>>()?;
    let mut issues: Vec<NestIssue> = Vec::new();
    let mut worked: Vec<Option<Worked>> = Vec::new();
    for (i, part) in nest.parts.iter().enumerate() {
        match work_out(doc, part) {
            Ok(w) => worked.push(Some(w)),
            Err((kind, message)) => {
                issues.push(NestIssue {
                    part: i,
                    name: source_name(doc, part),
                    copies: part.count,
                    kind,
                    message,
                });
                worked.push(None);
            }
        }
    }
    let unit = doc.parameters().context().default_length_unit;
    let thicknesses: Vec<(f64, u32)> = worked
        .iter()
        .zip(&nest.parts)
        .filter_map(|(w, p)| w.as_ref().map(|w| (w.high - w.low, p.count)))
        .collect();
    // No part worked out: no sheet, every part listed with why.
    let thickness = nest
        .thickness
        .or_else(|| common_thickness(&thicknesses))
        .unwrap_or(0.0);
    for (i, w) in worked.iter_mut().enumerate() {
        if let Some(part) = w
            && ((part.high - part.low) - thickness).abs() > TOLERANCE
        {
            issues.push(NestIssue {
                part: i,
                name: part.name.clone(),
                copies: nest.parts[i].count,
                kind: NestIssueKind::Thickness,
                message: format!(
                    "The part is {} thick; the job's stock is {}.",
                    length_with_unit(part.high - part.low, unit),
                    length_with_unit(thickness, unit)
                ),
            });
            *w = None;
        }
    }

    // One item per copy, the stocks with their grain.
    let mut items: Vec<NestItem> = Vec::new();
    let mut owners: Vec<usize> = Vec::new();
    // A part may lie on stocks whose grain differs: its turns are worked
    // out per stock grain, and its items are tried with the turns of
    // either; the packing keeps each copy's grain along its sheet's by
    // packing the stocks of one grain at a time.
    let grains: Vec<f64> = nest.stocks.iter().map(|s| s.grain().degrees()).collect();
    let mixed = grains.iter().any(|g| (g - grains[0]).abs() > 1e-9);
    for (i, w) in worked.iter().enumerate() {
        let Some(w) = w else {
            continue;
        };
        for _ in 0..nest.parts[i].count {
            items.push(NestItem {
                polygon: w.polygon.clone(),
                angles: nesting::grain_angles(w.grain, grains[0]),
                shape: i,
            });
            owners.push(i);
        }
    }
    let rules = NestRules {
        spacing: nest.spacing,
        edge: nest.edge,
    };
    let stocks: Vec<nesting::NestStock> = nest
        .stocks
        .iter()
        .zip(&contours)
        .map(|(s, c)| nesting::NestStock {
            contour: c.clone(),
            count: match s {
                NestStock::Rectangle { count, .. } => *count,
                NestStock::Offcut { .. } => Some(1),
            },
            offcut: matches!(s, NestStock::Offcut { .. }),
        })
        .collect();
    let result = if !nest.places.is_empty() {
        fixed_places(nest, &items, &owners)
    } else if mixed {
        nest_by_grain(&items, &worked, &owners, &stocks, &grains, rules)
    } else {
        nesting::nest(&items, &stocks, rules)
    };

    // The sheets, side by side right of the design.
    let total = result.sheets.len();
    let start = sheets_start(doc);
    let mut sheets = Vec::new();
    let mut x = start[0];
    for (n, &stock) in result.sheets.iter().enumerate() {
        let contour = contours[stock].clone();
        let width = contour.iter().map(|p| p[0]).fold(0.0, f64::max);
        sheets.push(NestSheet {
            id: sheet_id(n + 1, total),
            stock,
            contour,
            origin: [x, start[1], start[2]],
        });
        x += width + SHEET_GAP;
    }
    // The copies, keyed in reading order on each sheet (top row first).
    let mut placed: Vec<&nesting::NestPlacement> = result.placed.iter().collect();
    let top_of = |p: &nesting::NestPlacement| {
        items[p.item]
            .polygon
            .iter()
            .map(|q| nesting::placed_point(*q, p.degrees, p.at))
            .fold([f64::INFINITY, f64::NEG_INFINITY], |acc, q| {
                [acc[0].min(q[0]), acc[1].max(q[1])]
            })
    };
    placed.sort_by(|a, b| {
        let (ta, tb) = (top_of(a), top_of(b));
        a.sheet
            .cmp(&b.sheet)
            .then(tb[1].total_cmp(&ta[1]))
            .then(ta[0].total_cmp(&tb[0]))
    });
    let mut copies = Vec::new();
    let mut numbers = vec![0usize; total];
    for p in placed {
        let part = owners[p.item];
        let Some(w) = &worked[part] else {
            continue;
        };
        numbers[p.sheet] += 1;
        let sheet = &sheets[p.sheet];
        let (s, c) = p.degrees.to_radians().sin_cos();
        let o = sheet.origin;
        let on_sheet = Transform {
            linear: [[c, -s, 0.0], [s, c, 0.0], [0.0, 0.0, 1.0]],
            translation: [o[0] + p.at[0], o[1] + p.at[1], o[2] - w.low],
        };
        let source = &nest.parts[part];
        copies.push(NestCopy {
            key: format!("{}-{}", sheet.id, numbers[p.sheet]),
            part,
            body: source.body,
            occurrence: source.occurrence.clone(),
            name: w.name.clone(),
            sheet: sheet.id.clone(),
            face: w.face.clone(),
            size: [w.size[0], w.size[1], w.high - w.low],
            rotation: p.degrees,
            at: p.at,
            placement: on_sheet.after(&w.view),
        });
    }
    // The copies left over, a line per part and reason.
    let mut left: Vec<(usize, Unplaced, u32)> = Vec::new();
    for (item, why) in &result.unplaced {
        let part = owners[*item];
        match left.iter_mut().find(|(p, w, _)| *p == part && w == why) {
            Some(entry) => entry.2 += 1,
            None => left.push((part, *why, 1)),
        }
    }
    for (part, why, n) in left {
        let name = worked[part]
            .as_ref()
            .map_or_else(|| source_name(doc, &nest.parts[part]), |w| w.name.clone());
        let (kind, message) = match why {
            Unplaced::FitsNoStock => (
                NestIssueKind::FitsNoStock,
                "The part fits on none of the stock, with its grain and the edge clearance."
                    .to_owned(),
            ),
            Unplaced::NoStockLeft => (
                NestIssueKind::NoStockLeft,
                "The stock the part fits on has run out.".to_owned(),
            ),
        };
        issues.push(NestIssue {
            part,
            name,
            copies: n,
            kind,
            message,
        });
    }
    issues.sort_by_key(|i| i.part);
    Ok(NestLayout {
        thickness,
        sheets,
        copies,
        issues,
    })
}

/// The middle of an outline's box, in the outline's coordinates.
fn box_middle(polygon: &[P2]) -> P2 {
    let (lo, hi) = polygon.iter().fold(
        ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]),
        |(lo, hi), p| {
            (
                [lo[0].min(p[0]), lo[1].min(p[1])],
                [hi[0].max(p[0]), hi[1].max(p[1])],
            )
        },
    );
    [(lo[0] + hi[0]) / 2.0, (lo[1] + hi[1]) / 2.0]
}

/// The point of a part that a fixed place puts at its `middle`
/// (mitcad#6136), in its body's component's coordinates: the middle of the
/// box of its outline as the nest sees it, which is not the middle of the
/// box it was drawn in when the part lies turned in the design. None for a
/// part the nest cannot work out, which it lists and does not place.
pub(crate) fn placed_by<K: Kernel>(doc: &Document<K>, part: &NestPart) -> Option<[f64; 3]> {
    let w = work_out(doc, part).ok()?;
    let [x, y] = box_middle(&w.polygon);
    Some(inverse(&w.view).apply_point([x, y, w.low]))
}

/// The copies at their fixed places (mitcad#5795, `CamNest::places`): all
/// on one sheet of the first stock, each copy's outline turned by its
/// place's rotation about the middle of its box, that middle at the
/// place's. The places of a part are taken in order by its copies; a part
/// that could not be worked out has no items and its places are passed
/// over.
fn fixed_places(nest: &CamNest, items: &[NestItem], owners: &[usize]) -> nesting::NestResult {
    let mut used = vec![0usize; nest.parts.len()];
    let mut placed = Vec::new();
    for (item, &part) in owners.iter().enumerate() {
        let Some(place) = nest
            .places
            .iter()
            .filter(|p| p.part == part)
            .nth(used[part])
        else {
            continue;
        };
        used[part] += 1;
        let middle = box_middle(&items[item].polygon);
        // Where the turned middle lands with the copy at the origin.
        let turned = nesting::placed_point(middle, place.rotation, [0.0, 0.0]);
        placed.push(nesting::NestPlacement {
            item,
            sheet: 0,
            at: [place.middle[0] - turned[0], place.middle[1] - turned[1]],
            degrees: place.rotation,
        });
    }
    nesting::NestResult {
        sheets: if placed.is_empty() {
            Vec::new()
        } else {
            vec![0]
        },
        placed,
        unplaced: Vec::new(),
    }
}

/// Nests on stocks of two grains: the stocks of each grain in turn (the
/// offcuts' grain first, then the order the stocks are given), the copies
/// left over by one grain tried on the next, each copy turned to lie
/// along its stock's grain.
fn nest_by_grain(
    items: &[NestItem],
    worked: &[Option<Worked>],
    owners: &[usize],
    stocks: &[nesting::NestStock],
    grains: &[f64],
    rules: NestRules,
) -> nesting::NestResult {
    let mut order: Vec<f64> = Vec::new();
    for (k, g) in grains.iter().enumerate() {
        if stocks[k].offcut && !order.iter().any(|o| (o - g).abs() < 1e-9) {
            order.push(*g);
        }
    }
    for g in grains {
        if !order.iter().any(|o| (o - g).abs() < 1e-9) {
            order.push(*g);
        }
    }
    let mut out = nesting::NestResult::default();
    let mut left: Vec<usize> = (0..items.len()).collect();
    let mut last_reasons: Vec<(usize, Unplaced)> = Vec::new();
    for g in order {
        let kinds: Vec<usize> = (0..stocks.len())
            .filter(|k| (grains[*k] - g).abs() < 1e-9)
            .collect();
        let sub_stocks: Vec<nesting::NestStock> =
            kinds.iter().map(|k| stocks[*k].clone()).collect();
        let sub_items: Vec<NestItem> = left
            .iter()
            .map(|i| NestItem {
                angles: nesting::grain_angles(worked[owners[*i]].as_ref().and_then(|w| w.grain), g),
                ..items[*i].clone()
            })
            .collect();
        let result = nesting::nest(&sub_items, &sub_stocks, rules);
        let base = out.sheets.len();
        out.sheets.extend(result.sheets.iter().map(|k| kinds[*k]));
        for p in &result.placed {
            out.placed.push(nesting::NestPlacement {
                item: left[p.item],
                sheet: base + p.sheet,
                ..*p
            });
        }
        // A copy no stock of any grain fits counts as fitting none; one
        // some stock fits but whose stock ran out, as run out.
        let mut reasons: Vec<(usize, Unplaced)> = Vec::new();
        for (i, why) in &result.unplaced {
            let item = left[*i];
            let before = last_reasons
                .iter()
                .find(|(j, _)| *j == item)
                .map(|(_, w)| *w);
            let why = match (before, why) {
                (Some(Unplaced::NoStockLeft), _) | (_, Unplaced::NoStockLeft) => {
                    Unplaced::NoStockLeft
                }
                _ => Unplaced::FitsNoStock,
            };
            reasons.push((item, why));
        }
        left = reasons.iter().map(|(i, _)| *i).collect();
        last_reasons = reasons;
    }
    out.unplaced = last_reasons;
    out.placed.sort_by_key(|p| (p.sheet, p.item));
    out
}

/// A length with its unit's symbol.
fn length_with_unit(mm: f64, unit: LengthUnit) -> String {
    format!("{} {}", length(mm, unit), unit.symbol())
}

/// `export_nest_pdf`: a page per sheet (`nesting::pdf_pages`).
fn export_pdf<K: Kernel>(doc: &Document<K>, id: u32, path: &str) -> Result<Value, ApiError> {
    let nest = doc
        .cam()
        .nest(id)
        .ok_or_else(|| ApiError("There is no such nest.".to_owned()))?;
    if nest.layout.sheets.is_empty() {
        return Err(ApiError(
            "The nest has no sheet: nest its parts first.".to_owned(),
        ));
    }
    let unit = doc.parameters().context().default_length_unit;
    let pages = nest_pages(doc, nest, unit)?;
    let sheets = nesting::pdf_pages(&pages);
    let bytes = mitcad_model_drawing::pdf::write(&sheets, &nest.name);
    std::fs::write(path, bytes).map_err(|e| ApiError(format!("cannot write {path}: {e}")))?;
    Ok(json!({
        "path": path,
        "nest": id,
        "pages": sheets.len(),
        "copies": nest.layout.copies.len(),
    }))
}

/// The nest's sheets as pages: each copy's outline where it lies, its
/// key, name and cut size. A part whose outline changed since it was
/// nested is refused: its place on the sheet would no longer hold.
fn nest_pages<K: Kernel>(
    doc: &Document<K>,
    nest: &CamNest,
    unit: LengthUnit,
) -> Result<Vec<PageSheet>, ApiError> {
    // Each part's loops in its outline's coordinates, worked out once.
    let mut loops: Vec<Option<Vec<Vec<P2>>>> = vec![None; nest.parts.len()];
    for copy in &nest.layout.copies {
        if loops[copy.part].is_none()
            && let Some(part) = nest.parts.get(copy.part)
        {
            let mut part = part.clone();
            part.face = Some(copy.face.clone());
            let changed = || {
                ApiError(
                    "A part changed since it was nested: nest the parts again before writing the PDF."
                        .to_owned(),
                )
            };
            let w = work_out(doc, &part).map_err(|_| changed())?;
            let size = [w.size[0], w.size[1], w.high - w.low];
            if (0..3).any(|k| (size[k] - copy.size[k]).abs() > TOLERANCE) {
                return Err(changed());
            }
            loops[copy.part] = Some(w.loops);
        }
    }
    let thickness = length_with_unit(nest.layout.thickness, unit);
    Ok(nest
        .layout
        .sheets
        .iter()
        .map(|sheet| {
            let (lo, hi) = sheet.bounds();
            let stock = match nest.stocks.get(sheet.stock) {
                Some(NestStock::Offcut { .. }) => "Offcut",
                _ => "Stock",
            };
            let grain = nest
                .stocks
                .get(sheet.stock)
                .map_or("", |s| s.grain().words());
            PageSheet {
                title: format!("{} {}", nest.name.trim(), sheet.id),
                info: format!(
                    "{stock} {} × {} {}, {thickness} thick, grain {grain}",
                    length(hi[0] - lo[0], unit),
                    length(hi[1] - lo[1], unit),
                    unit.symbol()
                ),
                stock: sheet.contour.clone(),
                parts: nest
                    .copies_on(&sheet.id)
                    .map(|copy| PagePart {
                        key: copy.key.clone(),
                        name: copy.name.clone(),
                        size: size_text(copy.size, unit),
                        loops: loops[copy.part]
                            .iter()
                            .flatten()
                            .map(|l| {
                                l.iter()
                                    .map(|p| nesting::placed_point(*p, copy.rotation, copy.at))
                                    .collect()
                            })
                            .collect(),
                    })
                    .collect(),
            }
        })
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_common_thickness_is_the_jobs() {
        assert_eq!(
            common_thickness(&[(18.0, 4), (12.0, 2), (18.004, 1)]),
            Some(18.0)
        );
        assert_eq!(common_thickness(&[(12.0, 2), (18.0, 2)]), Some(18.0));
        assert_eq!(common_thickness(&[]), None);
    }

    #[test]
    fn cut_sizes_are_in_the_designs_unit() {
        assert_eq!(
            size_text([720.0, 560.0, 18.0], LengthUnit::Millimetre),
            "720 × 560 × 18 mm"
        );
        assert_eq!(
            size_text([254.0, 127.0, 19.05], LengthUnit::Inch),
            "10 × 5 × 0.75 in"
        );
    }
}
