// SPDX-License-Identifier: MIT
//! Insert Sheet Parts' source sketch (mitcad#5795, step 1; reference
//! `sheet-metal.md`, "Insert Sheet Parts"): a DXF, DWG or SVG drawing read
//! in millimetres, its chosen layers kept, its texts set aside (they name
//! the parts; as sketch texts their glyphs would be holes) and its points
//! and dimensions left out, its curves drawn twice kept once and its gaps
//! up to the Gap Tolerance closed, then inserted into one new sketch on the
//! chosen plane with a record of which entity of the file, on which layer,
//! became which curve. The answer says which profiles the automatic
//! recognition takes (each outermost region with its holes: an even depth
//! of regions around it), each profile's layer and the text inside it, and
//! where an outline does not close, with the reason.
//!
//! - DXF: `mitcad_dxf::read_file`, blocks expanded as the sketch's Insert
//!   DXF expands them.
//! - DWG: `mitcad_drafting::dwg::read_file`, a clip of the whole model
//!   space (`clipboard::copy`), flattened by `sketch_interop::clip_drawing`
//!   as the sketch's Paste does it; its hatches and dimensions stay out.
//! - SVG: `sketch::svg::read`, its paths as lines, splines, arcs and
//!   ellipses on one layer `0` (an SVG has no layers), at the scale given.

use std::collections::BTreeMap;
use std::f64::consts::TAU;
use std::path::Path;

use serde_json::{Value, json};

use super::shapes::{self, P2};
use crate::ApiError;
use crate::sketch::{SketchCommand, SketchOps, dxf_unit, read_dxf, read_svg};
use mitcad_dxf::{Drawing, Geometry, Point2, Spline, Units};
use mitcad_model::Document;
use mitcad_model::features::{OccurrencePath, SketchPlane};
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::sketch::Ref;
use mitcad_model::sketch::dxf::DxfRole;
use mitcad_model::topo::CurveId;

/// The source step's undo label starts so (`sheet.parts_from_sketch`'s
/// `with_source_step` merges with a step of this label).
pub(super) const SOURCE_LABEL: &str = "Insert Sheet Parts from ";

/// The Gap Tolerance when left out, mm (the import's geometric tolerance,
/// mitcad#224).
pub(super) const DEFAULT_GAP: f64 = 0.01;

/// A text of the drawing: what it says, where it stands, its layer.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct SourceText {
    pub text: String,
    pub at: P2,
    pub layer: String,
}

/// A drawing read for the source sketch.
pub(super) struct SourceDrawing {
    /// Its curves in millimetres, without texts and points.
    pub drawing: Drawing,
    /// What each entity becomes in the sketch.
    pub roles: Vec<DxfRole>,
    pub texts: Vec<SourceText>,
    /// The layers holding curves or texts, with how many entities each.
    pub layers: Vec<(String, usize)>,
    /// `dxf`, `dwg` or `svg`.
    pub format: &'static str,
    /// The file names no length unit (it was read in `unit`).
    pub unitless: bool,
    pub warnings: Vec<String>,
}

/// The file's format by its extension.
fn format_of(path: &str) -> Result<&'static str, ApiError> {
    let extension = Path::new(path)
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    match extension.as_str() {
        "dxf" => Ok("dxf"),
        "dwg" => Ok("dwg"),
        "svg" => Ok("svg"),
        _ => Err(ApiError(
            "Insert Sheet Parts reads DXF, DWG and SVG drawings: choose a file of one of them."
                .to_owned(),
        )),
    }
}

/// Reads a drawing for the source sketch: a unitless DXF or DWG in `unit`
/// (millimetres when left out), an SVG at `scale` (1 when left out).
pub(super) fn read_source(
    path: &str,
    unit: Option<&str>,
    scale: Option<f64>,
) -> Result<SourceDrawing, ApiError> {
    let format = format_of(path)?;
    let (drawing, roles, unitless, warnings) = match format {
        "dxf" => {
            let read = read_dxf(path)?;
            let unitless = read.units.millimeters().is_none();
            let drawing = read.to_millimeters(dxf_unit(unit)?);
            let roles = vec![DxfRole::Profile; drawing.entities.len()];
            let warnings = drawing.warnings.clone();
            (drawing, roles, unitless, warnings)
        }
        "dwg" => read_dwg(path, unit)?,
        _ => {
            let scale = scale.unwrap_or(1.0);
            if !(scale.is_finite() && scale > 0.0) {
                return Err(ApiError(
                    "The drawing's scale must be more than zero.".to_owned(),
                ));
            }
            let options = mitcad_model::sketch::svg::SvgOptions {
                scale,
                ..Default::default()
            };
            let svg = read_svg(path, &options)?;
            let (drawing, texts) = svg_drawing(&svg);
            let mut drawing = drawing;
            for text in texts {
                drawing.push(text.layer.clone(), text_geometry(&text));
            }
            let roles = vec![DxfRole::Profile; drawing.entities.len()];
            (drawing, roles, false, svg.warnings.clone())
        }
    };
    let layers = drawing.used_layers();
    // Texts aside, points out.
    let mut texts = Vec::new();
    let mut kept = Drawing {
        entities: Vec::new(),
        ..drawing.clone()
    };
    let mut kept_roles = Vec::new();
    for (entity, role) in drawing.entities.into_iter().zip(roles) {
        match &entity.geometry {
            Geometry::Text(text) => {
                let content = text.content.trim();
                if !content.is_empty() {
                    texts.push(SourceText {
                        text: content.to_owned(),
                        at: [text.position.x, text.position.y],
                        layer: entity.layer.clone(),
                    });
                }
            }
            Geometry::Point(_) => {}
            _ => {
                kept.entities.push(entity);
                kept_roles.push(role);
            }
        }
    }
    Ok(SourceDrawing {
        drawing: kept,
        roles: kept_roles,
        texts,
        layers,
        format,
        unitless,
        warnings,
    })
}

/// A text as a drawing entity, so that it is set aside with the others.
fn text_geometry(text: &SourceText) -> Geometry {
    Geometry::Text(mitcad_dxf::Text {
        position: Point2::new(text.at[0], text.at[1]),
        height: 1.0,
        rotation: 0.0,
        content: text.text.clone(),
        face: Default::default(),
    })
}

/// A DWG's model space as the sketch's Paste flattens it.
fn read_dwg(
    path: &str,
    unit: Option<&str>,
) -> Result<(Drawing, Vec<DxfRole>, bool, Vec<String>), ApiError> {
    use mitcad_model::drafting::SpaceId;
    use mitcad_model::drafting::clipboard;
    use mitcad_model::drafting::sketch_interop::{self, SketchRole};
    let read = mitcad_model::reader_guard::catch_panic(
        path,
        || mitcad_model::drafting::dwg::read_file(path).map_err(ApiError),
        ApiError,
    )?;
    let drafting = &read.dxf.drafting;
    let handles = drafting.model.handles();
    if handles.is_empty() {
        return Err(ApiError(
            "The drawing's model space is empty: there is nothing to make sheet parts of."
                .to_owned(),
        ));
    }
    let mut clip =
        clipboard::copy(drafting, &SpaceId::Model, &handles, [0.0, 0.0]).map_err(ApiError)?;
    let unitless = clip.mm_per_unit.is_none();
    if unitless {
        clip.mm_per_unit = dxf_unit(unit)?.millimeters();
    }
    let flat = sketch_interop::clip_drawing(&clip);
    let roles = flat
        .roles
        .iter()
        .map(|role| match role {
            SketchRole::Profile => DxfRole::Profile,
            SketchRole::Construction => DxfRole::Construction,
            SketchRole::CenterLine => DxfRole::CenterLine,
        })
        .collect();
    let mut warnings = read.dxf.warnings.clone();
    if flat.left_out > 0 {
        warnings.push(format!(
            "{} entities of the drawing (hatches, dimensions and the like) are no curves of a \
             sketch and were left out",
            flat.left_out
        ));
    }
    Ok((flat.drawing, roles, unitless, warnings))
}

/// An SVG drawing's paths as drawing entities on the layer `0`, and its
/// texts.
fn svg_drawing(svg: &mitcad_model::sketch::svg::SvgDrawing) -> (Drawing, Vec<SourceText>) {
    use mitcad_model::sketch::svg::Segment;
    const LAYER: &str = "0";
    let mut drawing = Drawing::new(Units::Millimeters);
    let p = |q: P2| Point2::new(q[0], q[1]);
    for shape in &svg.shapes {
        for path in &shape.paths {
            let mut first: Option<P2> = None;
            let mut last: Option<P2> = None;
            for segment in &path.segments {
                let (start, end, geometry) = match segment {
                    Segment::Line(a, b) => (
                        *a,
                        *b,
                        Geometry::Line {
                            start: p(*a),
                            end: p(*b),
                        },
                    ),
                    Segment::Bezier(control) if control.len() >= 2 => {
                        let degree = control.len() - 1;
                        let mut knots = vec![0.0; degree + 1];
                        knots.extend(std::iter::repeat_n(1.0, degree + 1));
                        (
                            control[0],
                            control[degree],
                            Geometry::Spline(Spline {
                                degree: degree as u32,
                                control_points: control.iter().map(|q| p(*q)).collect(),
                                knots,
                                weights: Vec::new(),
                                fit_points: Vec::new(),
                                closed: false,
                                periodic: false,
                            }),
                        )
                    }
                    Segment::Bezier(_) => continue,
                    Segment::Conic(conic) => {
                        let Some((start, end, geometry)) = conic_geometry(conic) else {
                            continue;
                        };
                        (start, end, geometry)
                    }
                };
                if first.is_none() {
                    first = Some(start);
                }
                last = Some(end);
                drawing.push(LAYER, geometry);
            }
            // A closed path's last side back to its start.
            if let (true, Some(a), Some(b)) = (path.closed, last, first)
                && (a[0] - b[0]).hypot(a[1] - b[1]) > 1e-9
            {
                drawing.push(
                    LAYER,
                    Geometry::Line {
                        start: p(a),
                        end: p(b),
                    },
                );
            }
        }
    }
    let texts = svg
        .texts
        .iter()
        .filter(|t| !t.content.trim().is_empty())
        .map(|t| SourceText {
            text: t.content.trim().to_owned(),
            at: t.at,
            layer: LAYER.to_owned(),
        })
        .collect();
    (drawing, texts)
}

/// An SVG arc or ellipse as a drawing entity, with its ends (the start
/// twice for a whole one).
fn conic_geometry(c: &mitcad_model::sketch::svg::Conic) -> Option<(P2, P2, Geometry)> {
    let a = c.u[0].hypot(c.u[1]);
    if !(a > 0.0 && c.b > 0.0) {
        return None;
    }
    let rotation = c.u[1].atan2(c.u[0]);
    let e1 = [c.u[0] / a, c.u[1] / a];
    let e2 = [-e1[1], e1[0]];
    let at = |t: f64| {
        let (s, k) = t.sin_cos();
        [
            c.center[0] + a * k * e1[0] + c.b * s * e2[0],
            c.center[1] + a * k * e1[1] + c.b * s * e2[1],
        ]
    };
    let round = (a - c.b).abs() <= 1e-9 * a;
    let center = Point2::new(c.center[0], c.center[1]);
    let (lo, hi) = if c.whole {
        (0.0, TAU)
    } else {
        (c.ta.min(c.tb), c.ta.max(c.tb))
    };
    let geometry = match (round, c.whole) {
        (true, true) => Geometry::Circle { center, radius: a },
        (true, false) => Geometry::arc(center, a, rotation + lo, rotation + hi),
        (false, _) if c.b > a => Geometry::Ellipse {
            center,
            major_axis: Point2::new(e2[0], e2[1]) * c.b,
            ratio: a / c.b,
            start_param: lo - std::f64::consts::FRAC_PI_2,
            end_param: hi - std::f64::consts::FRAC_PI_2,
        },
        (false, _) => Geometry::Ellipse {
            center,
            major_axis: Point2::new(e1[0], e1[1]) * a,
            ratio: c.b / a,
            start_param: lo,
            end_param: hi,
        },
    };
    let (start, end) = if c.tb >= c.ta {
        (at(c.ta), at(c.tb))
    } else {
        (at(c.tb), at(c.ta))
    };
    Some((start, end, geometry))
}

/// `sheet_source_info`: what Insert Sheet Parts' panel shows of a drawing
/// before its source sketch is made.
pub(super) fn info_json(
    path: &str,
    unit: Option<&str>,
    scale: Option<f64>,
) -> Result<Value, ApiError> {
    let source = read_source(path, unit, scale)?;
    let bounds = source.drawing.bounds();
    Ok(json!({
        "format": source.format,
        "unitless": source.unitless,
        "layers": source.layers.iter().map(|(name, entities)| json!({
            "name": name,
            "entities": entities,
            "texts": source.texts.iter().filter(|t| &t.layer == name).count(),
        })).collect::<Vec<_>>(),
        "curves": source.drawing.entities.len(),
        "texts": source.texts.iter().map(text_json).collect::<Vec<_>>(),
        "bounds": bounds.map(|(lo, hi)| json!({"min": [lo.x, lo.y], "max": [hi.x, hi.y]})),
        "warnings": source.warnings,
    }))
}

fn text_json(text: &SourceText) -> Value {
    json!({"text": text.text, "at": text.at, "layer": text.layer})
}

/// `sheet.insert_source`'s fields.
#[derive(Debug, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SourceInput {
    path: String,
    /// The source sketch's plane, as `sketch.create`'s.
    #[serde(default)]
    plane: SketchPlane,
    #[serde(default)]
    occurrence: Option<OccurrencePath>,
    #[serde(default)]
    context: Option<OccurrencePath>,
    /// The unit of a DXF or DWG drawing that names none (`mm` by default).
    #[serde(default)]
    unit: Option<String>,
    /// An SVG drawing's scale (1 by default).
    #[serde(default)]
    scale: Option<f64>,
    /// Where the drawing's origin goes, in sketch coordinates.
    #[serde(default, rename = "at")]
    at_given: Option<[f64; 2]>,
    /// The layers to read; all when left out.
    #[serde(default)]
    layers: Option<Vec<String>>,
    /// Layers of bend lines: read as construction lines.
    #[serde(default)]
    bend_layers: Vec<String>,
    /// Gaps up to this (mm, 0.01 when left out) are closed.
    #[serde(default)]
    gap_tolerance: Option<f64>,
    /// The source sketch's name; `<file> Sheet` when left out.
    #[serde(default)]
    name: Option<String>,
}

/// Runs `sheet.insert_source` (see the module's text): one undo step
/// `Insert Sheet Parts from <file>`.
pub(super) fn insert_source<K: Kernel>(
    doc: &mut Document<K>,
    input: SourceInput,
) -> Result<Value, ApiError> {
    let at = input.at_given.unwrap_or_default();
    let gap = input.gap_tolerance.unwrap_or(DEFAULT_GAP);
    if !(gap.is_finite() && (0.0..=10.0).contains(&gap)) {
        return Err(ApiError("The Gap Tolerance is from 0 to 10 mm.".to_owned()));
    }
    let source = read_source(&input.path, input.unit.as_deref(), input.scale)?;
    let file = Path::new(&input.path)
        .file_name()
        .map_or_else(|| input.path.clone(), |n| n.to_string_lossy().into_owned());
    // The chosen layers, all when left out; bend lines' layers too.
    let chosen: Vec<String> = match &input.layers {
        Some(layers) => {
            let mut all = layers.clone();
            all.extend(input.bend_layers.iter().cloned());
            all
        }
        None => source.layers.iter().map(|(name, _)| name.clone()).collect(),
    };
    let mut drawing = Drawing {
        entities: Vec::new(),
        ..source.drawing.clone()
    };
    let mut roles = Vec::new();
    for (entity, role) in source.drawing.entities.iter().zip(&source.roles) {
        if !chosen.contains(&entity.layer) {
            continue;
        }
        // A bend line is construction geometry: it divides no profile.
        let role = if input.bend_layers.contains(&entity.layer) {
            DxfRole::Construction
        } else {
            *role
        };
        drawing.entities.push(entity.clone());
        roles.push(role);
    }
    let texts: Vec<SourceText> = source
        .texts
        .iter()
        .filter(|t| chosen.contains(&t.layer))
        .cloned()
        .collect();
    if drawing.entities.is_empty() {
        return Err(ApiError(
            "The chosen layers hold no curves: choose the layers the outlines are drawn on."
                .to_owned(),
        ));
    }
    let duplicates = shapes::remove_duplicates(&mut drawing, &mut roles);
    let gaps_closed = shapes::close_gaps(&mut drawing, &mut roles, gap);
    let open = shapes::open_ends(&drawing, &roles);

    let label = format!("{SOURCE_LABEL}{file}");
    let depth = doc.undo_depth();
    let made = (|| -> Result<(FeatureUid, String, Vec<Vec<EntityUid>>), ApiError> {
        let created = doc.run_sketch_command(SketchCommand::Create {
            plane: input.plane.clone(),
            frame: None,
            name: Some(input.name.clone().unwrap_or_else(|| {
                let stem = Path::new(&file)
                    .file_stem()
                    .map_or_else(|| file.clone(), |s| s.to_string_lossy().into_owned());
                format!("{stem} Sheet")
            })),
            occurrence: input.occurrence.clone(),
            context: input.context.clone(),
            upright: false,
            project_face: false,
            project_face_construction: false,
            origin: None,
        })?;
        let uid: FeatureUid =
            serde_json::from_value(created["uid"].clone()).map_err(|e| ApiError(e.to_string()))?;
        let name = created["name"].as_str().unwrap_or_default().to_owned();
        let (inserted, _report) =
            doc.edit_sketch(uid, "Insert Sheet Parts into {sketch}", |edit| {
                mitcad_model::sketch::dxf::insert_drawing_as(edit, &drawing, at, &roles)
            })?;
        Ok((uid, name, inserted.entity_curves))
    })();
    let (uid, name, entity_curves) = match made {
        Ok(made) => made,
        Err(error) => {
            if doc.undo_depth() > depth {
                doc.merge_undo(depth, &label);
                let _ = doc.try_undo_dropping();
            }
            return Err(error);
        }
    };
    doc.merge_undo(depth, &label);

    // The record: which entity, on which layer, became which curve.
    let mut layer_of: BTreeMap<EntityUid, String> = BTreeMap::new();
    let mut record = Vec::new();
    let mut bend_lines = Vec::new();
    for (index, curves) in entity_curves.iter().enumerate() {
        let entity = &drawing.entities[index];
        for curve in curves {
            layer_of.insert(*curve, entity.layer.clone());
            record.push(json!({
                "curve": Ref::Curve(*curve).to_string(),
                "entity": index,
                "layer": entity.layer,
            }));
            if input.bend_layers.contains(&entity.layer)
                && matches!(entity.geometry, Geometry::Line { .. })
            {
                bend_lines.push(Ref::Curve(*curve).to_string());
            }
        }
    }
    let texts_at: Vec<SourceText> = texts
        .iter()
        .map(|t| SourceText {
            at: [t.at[0] + at[0], t.at[1] + at[1]],
            ..t.clone()
        })
        .collect();
    let regions = regions_json(doc, uid, &layer_of, &texts_at);
    let automatic: Vec<Value> = regions
        .iter()
        .filter(|r| r["automatic"] == true)
        .map(|r| r["region"].clone())
        .collect();
    let open_ends: Vec<Value> = open
        .iter()
        .map(|end| {
            let entity = &drawing.entities[end.entity];
            let curve = entity_curves
                .get(end.entity)
                .and_then(|c| c.first())
                .map(|c| Ref::Curve(*c).to_string());
            let reason = match end.nearest {
                Some(d) if d <= 10.0 => format!(
                    "This outline does not close: its end is {} mm from the nearest loose \
                     end. A Gap Tolerance of at least that closes it.",
                    rounded(d)
                ),
                _ => "This outline does not close: no other curve ends near this end.".to_owned(),
            };
            json!({
                "curve": curve,
                "layer": entity.layer,
                "at": [end.at[0] + at[0], end.at[1] + at[1]],
                "gap": end.nearest,
                "reason": reason,
            })
        })
        .collect();
    let mut warnings = source.warnings.clone();
    if !open_ends.is_empty() {
        warnings.push(format!(
            "{} curve ends meet no other curve: their outlines do not close and make no sheet part",
            open_ends.len()
        ));
    }
    let mut layers: Vec<Value> = Vec::new();
    for (name, _) in &source.layers {
        if !chosen.contains(name) {
            continue;
        }
        let curves: Vec<String> = layer_of
            .iter()
            .filter(|(_, layer)| *layer == name)
            .map(|(curve, _)| Ref::Curve(*curve).to_string())
            .collect();
        layers.push(json!({
            "name": name,
            "curves": curves,
            "bend_lines": input.bend_layers.contains(name),
            "regions": regions.iter().filter(|r| r["layer"] == name.as_str())
                .map(|r| r["region"].clone()).collect::<Vec<_>>(),
        }));
    }
    Ok(json!({
        "sketch": uid,
        "name": name,
        "format": source.format,
        "unitless": source.unitless,
        "curves": record.len(),
        "record": record,
        "layers": layers,
        "regions": regions,
        "automatic": automatic,
        "bend_lines": bend_lines,
        "texts": texts_at.iter().map(text_json).collect::<Vec<_>>(),
        "open_ends": open_ends,
        "duplicates_removed": duplicates,
        "gaps_closed": gaps_closed,
        "warnings": warnings,
    }))
}

/// A length for a message: to a thousandth of a millimetre, without
/// trailing zeros.
fn rounded(mm: f64) -> String {
    let text = format!("{mm:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The source sketch's profiles: each one's key, layer (most of its
/// outline's curves'), depth (how many outlines lie around it), whether
/// the automatic recognition takes it (an even depth: a part, not a hole's
/// disc), the text inside its outline and outside its holes, its area and
/// box.
fn regions_json<K: Kernel>(
    doc: &Document<K>,
    sketch: FeatureUid,
    layer_of: &BTreeMap<EntityUid, String>,
    texts: &[SourceText],
) -> Vec<Value> {
    let Some(output) = doc.sketch_output(sketch) else {
        return Vec::new();
    };
    let regions = &output.region_info;
    let inner: Vec<Option<P2>> = regions
        .iter()
        .map(|r| mitcad_model::sketch::svg::interior_point(&r.outline, &r.holes, r.centroid))
        .collect();
    regions
        .iter()
        .enumerate()
        .map(|(i, region)| {
            let depth = inner[i].map_or(0, |p| {
                regions
                    .iter()
                    .enumerate()
                    .filter(|(j, other)| *j != i && shapes::inside(p, &other.outline))
                    .count()
            });
            let layer = region_layer(&region.profile, layer_of);
            let label = texts
                .iter()
                .find(|t| {
                    shapes::inside(t.at, &region.outline)
                        && !region.holes.iter().any(|h| shapes::inside(t.at, h))
                })
                .map(|t| t.text.clone());
            let (lo, hi) = shapes::bounds(&region.outline);
            json!({
                "region": region.profile.key.to_string(),
                "layer": layer,
                "depth": depth,
                "automatic": depth.is_multiple_of(2),
                "label": label,
                "loops": region.profile.loops.len(),
                "area": region.area,
                "bounds": {"min": lo, "max": hi},
            })
        })
        .collect()
}

/// The layer most of a profile's outline's curves came from.
pub(super) fn region_layer(
    region: &mitcad_model::profile::ProfileRegion,
    layer_of: &BTreeMap<EntityUid, String>,
) -> Option<String> {
    let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
    for segment in region.loops.first().into_iter().flat_map(|l| &l.segments) {
        if let CurveId::Curve(uid) = &segment.key.curve
            && let Some(layer) = layer_of.get(uid)
        {
            *counts.entry(layer.as_str()).or_default() += 1;
        }
    }
    counts
        .into_iter()
        .max_by_key(|(_, n)| *n)
        .map(|(layer, _)| layer.to_owned())
}
