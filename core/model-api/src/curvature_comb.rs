// SPDX-License-Identifier: MIT
//! The `curvature_comb` query (mitcad#2520): the curvature combs of sketch
//! curves and edges, with their inflection points, scaled together
//! (`mitcad_model::curvature_comb` makes each comb). Inspect > Curvature
//! Comb draws them over the view, and sketch mode over the sketch it
//! edits (`in_sketch`: sketch curves in their sketch's coordinates).
//!
//! mitcad#3636: a 3D sketch's curves too (its solved path pieces and its
//! reference curves, a helix by its own radius and pitch), each comb's
//! tightest bend and the smallest radius of them all, the portions under a
//! radius `limit`, and the radius at one picked place (`read`). These read
//! the curve itself, so neither `teeth` nor `scale` changes them.

use serde::Deserialize;
use serde_json::{Value, json};

use super::analysis::{component_placement, picked_edge_curves};
use super::{ApiError, parse};
use mitcad_model::Document;
use mitcad_model::check_comb_limit;
use mitcad_model::curvature_comb::{
    Bendable, Comb, DEFAULT_TEETH, MAX_TEETH, MIN_TEETH, ReadBend, Reading, auto_scale,
};
use mitcad_model::features::FeatureDef;
use mitcad_model::features::spatial_sketch::{
    SpatialCurveKind, SpatialReferenceCurve, direction_to_component, to_component,
};
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::kernel::{Curve3, Kernel};
use mitcad_model::sketch::geometry::Curve2;
use mitcad_model::transform::Transform;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CombQuery {
    /// Sketch curves (`{"sketch": "F1", "curve": "c3"}`, of a 2D or a 3D
    /// sketch) and edges (as `measure` takes them: `{"body", "edge"}`),
    /// each with the `occurrence` that places it when its component is
    /// placed more than once; or a curve's geometry as the `sketch` query
    /// gives it (`{"geometry": {...}}`) or a 3D curve's as the `sketch3d`
    /// query gives a reference curve's (`{"geometry3": {...}}`), combed in
    /// those coordinates.
    items: Vec<Value>,
    /// Teeth per curve, equally far apart along it.
    #[serde(default = "default_teeth")]
    teeth: usize,
    /// A tooth's length per curvature (mm per 1/mm); left out, the longest
    /// tooth of all the combs is `size` times a quarter of the diagonal of
    /// the box round their curves.
    #[serde(default)]
    scale: Option<f64>,
    #[serde(default = "default_size")]
    size: f64,
    /// Sketch curves in their sketch's own coordinates (z = 0 for a 2D
    /// sketch, the local frame of a 3D one; sketch mode), not placed in
    /// the design.
    #[serde(default)]
    in_sketch: bool,
    /// The radius limit (mm, mitcad#3636): the portions of each curve
    /// whose radius is under it, and the teeth there.
    #[serde(default)]
    limit: Option<f64>,
    /// The radius at a picked place (mitcad#3636, Read Radius).
    #[serde(default)]
    read: Option<ReadAt>,
}

/// A place to read the radius at: the item it is on and the point, in
/// that item's component's coordinates (where a pick's `at` is); the
/// curve's nearest point is read.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ReadAt {
    item: usize,
    at: [f64; 3],
}

fn default_teeth() -> usize {
    DEFAULT_TEETH
}

fn default_size() -> f64 {
    1.0
}

/// A sketch curve picked by its sketch and curve id.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct SketchCurveItem {
    sketch: String,
    curve: String,
    #[serde(default)]
    occurrence: Option<String>,
}

/// The curves of one item where they are combed (a curve's, or an edge
/// name's curves), and what places the item's component there (a read's
/// point goes through it).
struct ItemCurves {
    kind: &'static str,
    curves: Vec<Bendable<'static>>,
    placed: Transform,
}

/// Curvatures within this part of each other are equal (the smallest
/// radius' ties).
const TIE: f64 = 1e-9;

pub(super) fn query<K: Kernel>(doc: &Document<K>, query: &CombQuery) -> Result<Value, ApiError> {
    if !(MIN_TEETH..=MAX_TEETH).contains(&query.teeth) {
        return Err(ApiError(format!(
            "teeth must be from {MIN_TEETH} to {MAX_TEETH}, not {}",
            query.teeth
        )));
    }
    if query.scale.is_some_and(|s| !s.is_finite() || s < 0.0)
        || !(query.size.is_finite() && query.size > 0.0)
    {
        return Err(ApiError(
            "scale and size must be positive numbers".to_owned(),
        ));
    }
    if let Some(limit) = query.limit {
        check_comb_limit(limit).map_err(ApiError)?;
    }
    if let Some(read) = &query.read
        && read.item >= query.items.len()
    {
        return Err(ApiError(format!(
            "read: there is no item {} (items run from 0 to {})",
            read.item,
            query.items.len().saturating_sub(1)
        )));
    }
    let made: Vec<Result<ItemCurves, ApiError>> = query
        .items
        .iter()
        .map(|item| item_curves(doc, item, query.in_sketch))
        .collect();
    let combed: Vec<Result<(&'static str, Vec<Comb>), ApiError>> = made
        .iter()
        .map(|item| match item {
            Ok(item) => Ok((
                item.kind,
                item.curves
                    .iter()
                    .map(|curve| {
                        let mut comb = curve.comb(query.teeth);
                        if let Some(limit) = query.limit {
                            comb.limit_by(curve, limit);
                        }
                        comb
                    })
                    .collect(),
            )),
            Err(e) => Err(ApiError(e.0.clone())),
        })
        .collect();
    let scale_by = query.scale.unwrap_or_else(|| {
        auto_scale(
            combed.iter().flatten().flat_map(|(_, combs)| combs.iter()),
            query.size,
        )
    });
    let mut inflections = 0;
    let mut combs = Vec::new();
    let mut tightest: Vec<(usize, f64, [f64; 3])> = Vec::new();
    for (index, item) in combed.into_iter().enumerate() {
        match item {
            Ok((kind, item_combs)) => {
                for comb in &item_combs {
                    inflections += comb.inflections.len();
                    if let Some(t) = comb.tightest {
                        tightest.push((combs.len(), t.curvature, t.point));
                    }
                    let mut value = comb_json(comb, scale_by);
                    value["item"] = json!(index);
                    value["kind"] = json!(kind);
                    combs.push(value);
                }
            }
            Err(e) => combs.push(json!({"item": index, "error": e.0})),
        }
    }
    let mut answer = json!({
        "scale": scale_by,
        "teeth": query.teeth,
        "combs": combs,
        "inflections": inflections,
        "smallest": smallest_json(&tightest),
    });
    if let Some(limit) = query.limit {
        answer["limit"] = json!(limit);
    }
    if let Some(read) = &query.read {
        answer["reading"] = match &made[read.item] {
            Ok(item) => reading_json(item, read),
            Err(e) => json!({"item": read.item, "error": e.0}),
        };
    }
    Ok(answer)
}

/// The smallest radius of all the combs and the tightest places of the
/// combs that have it (to [`TIE`]): their indices in `combs` and their
/// points; null when every curve is straight.
fn smallest_json(tightest: &[(usize, f64, [f64; 3])]) -> Value {
    let Some(most) = tightest.iter().map(|t| t.1).reduce(f64::max) else {
        return Value::Null;
    };
    let ties: Vec<&(usize, f64, [f64; 3])> = tightest
        .iter()
        .filter(|t| t.1 >= most * (1.0 - TIE))
        .collect();
    json!({
        "radius": 1.0 / most,
        "combs": ties.iter().map(|t| t.0).collect::<Vec<_>>(),
        "points": ties.iter().map(|t| t.2).collect::<Vec<_>>(),
    })
}

/// The reading at `read`'s place: on the item's curve nearest the point.
fn reading_json(item: &ItemCurves, read: &ReadAt) -> Value {
    let at = item.placed.apply_point(read.at);
    let nearest = item
        .curves
        .iter()
        .map(|curve| {
            let t = curve.nearest(at);
            let reading = curve.reading(t);
            let d = (0..3)
                .map(|i| (reading.point[i] - at[i]).powi(2))
                .sum::<f64>();
            (d, reading)
        })
        .min_by(|a, b| a.0.total_cmp(&b.0));
    match nearest {
        Some((_, reading)) => {
            let mut value = reading_value(&reading);
            value["item"] = json!(read.item);
            value
        }
        None => json!({"item": read.item, "error": "the item has no curve to read"}),
    }
}

/// A reading as the answer gives it: `state` `bent` (with `radius`,
/// `curvature`, the osculating circle's `center` and its plane's `axis`),
/// `straight` (an infinite radius) or `undefined`.
fn reading_value(reading: &Reading) -> Value {
    let mut value = json!({"t": reading.t, "point": reading.point, "tangent": reading.tangent});
    match reading.bend {
        ReadBend::Bent {
            curvature,
            center,
            axis,
        } => {
            value["state"] = json!("bent");
            value["curvature"] = json!(curvature);
            value["radius"] = json!(1.0 / curvature);
            value["center"] = json!(center);
            value["axis"] = json!(axis);
        }
        ReadBend::Straight => {
            value["state"] = json!("straight");
            value["curvature"] = json!(0.0);
        }
        ReadBend::Undefined => value["state"] = json!("undefined"),
    }
    value
}

fn comb_json(comb: &Comb, scale_by: f64) -> Value {
    let teeth: Vec<Value> = comb
        .teeth
        .iter()
        .map(|tooth| {
            let mut value = json!({"t": tooth.t, "point": tooth.point, "tip": tooth.tip(scale_by),
                                   "curvature": tooth.curvature});
            if tooth.under {
                value["under"] = json!(true);
            }
            value
        })
        .collect();
    let inflections: Vec<Value> = comb
        .inflections
        .iter()
        .map(|inflection| json!({"t": inflection.t, "point": inflection.point}))
        .collect();
    let tightest = comb.tightest.map(
        |t| json!({"t": t.t, "point": t.point, "curvature": t.curvature, "radius": t.radius()}),
    );
    let under: Vec<Value> = comb
        .under
        .iter()
        .map(
            |portion| json!({"start": portion.start, "end": portion.end, "points": portion.points}),
        )
        .collect();
    json!({
        "closed": comb.closed,
        "straight": comb.is_straight(),
        "length": comb.length,
        "max_curvature": comb.max_curvature,
        "min_radius": (comb.max_curvature > 0.0).then(|| 1.0 / comb.max_curvature),
        "tightest": tightest,
        "under": under,
        "teeth": teeth,
        "inflections": inflections,
        // mitcad#3702: the curve stands still somewhere, so its smallest
        // radius cannot be told (Measure's Smallest radius of curvature).
        "undefined": comb.undefined,
    })
}

/// A curve placed by a rigid motion (none when it is the identity).
fn placed_by(curve: Bendable<'static>, placed: Transform) -> Bendable<'static> {
    if placed.is_identity() {
        return curve;
    }
    curve.placed(
        move |p| placed.apply_point(p),
        move |v| placed.apply_vector(v),
    )
}

fn item_curves<K: Kernel>(
    doc: &Document<K>,
    item: &Value,
    in_sketch: bool,
) -> Result<ItemCurves, ApiError> {
    if let Some(geometry) = item.get("geometry") {
        // A curve as the `sketch` query gives its geometry, combed where it
        // is (sketch mode's curves while they are dragged: nothing solved
        // again).
        let curve = curve_of(geometry)
            .ok_or_else(|| ApiError(format!("{geometry} is not a sketch curve's geometry")))?;
        return Ok(ItemCurves {
            kind: "geometry",
            curves: vec![Bendable::of_sketch_curve(&curve)],
            placed: Transform::IDENTITY,
        });
    }
    if let Some(geometry) = item.get("geometry3") {
        // A 3D sketch's curve as the 3D sketch's editing reads it (its
        // drag's preview, mitcad#3636), combed where it is.
        let curve = curve3_of(geometry)
            .and_then(|curve| Bendable::of_curve3(&curve))
            .ok_or_else(|| ApiError(format!("{geometry} is not a 3D curve's geometry")))?;
        return Ok(ItemCurves {
            kind: "geometry",
            curves: vec![curve],
            placed: Transform::IDENTITY,
        });
    }
    if item.get("sketch").is_some() {
        let picked: SketchCurveItem = parse(item.clone(), "a sketch curve")?;
        return sketch_curve(doc, &picked, in_sketch);
    }
    let (curves, placed) = picked_edge_curves(doc, item)?;
    if curves.is_empty() {
        return Err(ApiError(format!("{item} has no curve")));
    }
    Ok(ItemCurves {
        kind: "edge",
        curves: curves
            .iter()
            .filter_map(Bendable::of_curve3)
            .map(|curve| placed_by(curve, placed))
            .collect(),
        placed,
    })
}

/// A 3D curve's geometry as the `sketch3d` query gives a reference
/// curve's: `kind` `line` (`start`, `end`), `conic` (`center`, `normal`,
/// `x_axis`, `major`, `minor`, `start`, `end`, `closed`), `bspline`
/// (`degree`, `poles`, `weights`, `knots`) or `helix` (`center`, `axis`,
/// `x_axis`, `radius`, `pitch`, `start`, `end`). None for anything else.
fn curve3_of(geometry: &Value) -> Option<Curve3> {
    let number = |key: &str| geometry.get(key)?.as_f64();
    let point = |value: &Value| -> Option<[f64; 3]> {
        Some([
            value.get(0)?.as_f64()?,
            value.get(1)?.as_f64()?,
            value.get(2)?.as_f64()?,
        ])
    };
    let at = |key: &str| point(geometry.get(key)?);
    Some(match geometry.get("kind")?.as_str()? {
        "line" => Curve3::Line {
            start: at("start")?,
            end: at("end")?,
        },
        "conic" => Curve3::Conic {
            center: at("center")?,
            normal: at("normal")?,
            x_axis: at("x_axis")?,
            major: number("major")?,
            minor: number("minor")?,
            start: number("start").unwrap_or(0.0),
            end: number("end").unwrap_or(std::f64::consts::TAU),
            closed: geometry
                .get("closed")
                .and_then(Value::as_bool)
                .unwrap_or(false),
        },
        "bspline" => {
            let numbers = |key: &str| -> Option<Vec<f64>> {
                match geometry.get(key) {
                    None | Some(Value::Null) => Some(Vec::new()),
                    Some(list) => list.as_array()?.iter().map(Value::as_f64).collect(),
                }
            };
            let poles: Vec<[f64; 3]> = geometry
                .get("poles")?
                .as_array()?
                .iter()
                .map(point)
                .collect::<Option<_>>()?;
            let weights = numbers("weights")?;
            if !weights.is_empty() && weights.len() != poles.len() {
                return None;
            }
            Curve3::BSpline {
                degree: u32::try_from(geometry.get("degree")?.as_u64()?).ok()?,
                poles,
                weights,
                knots: numbers("knots")?,
            }
        }
        "helix" => Curve3::Helix {
            center: at("center")?,
            axis: at("axis")?,
            x_axis: at("x_axis")?,
            radius: number("radius")?,
            pitch: number("pitch")?,
            start: number("start")?,
            end: number("end")?,
        },
        _ => return None,
    })
}

/// A sketch curve from its geometry as the `sketch` query writes it
/// (`curve_json` in `sketch.rs`): a line's `start` and `end`, a circle's
/// `center` and `radius` (an arc's also `start_angle` and `end_angle`), an
/// ellipse's `major_radius`, `minor_radius` and `rotation`, a spline's
/// `degree`, `control`, `weights` and `knots`. None for anything else.
fn curve_of(geometry: &Value) -> Option<Curve2> {
    let number = |key: &str| geometry.get(key)?.as_f64();
    let point = |value: &Value| -> Option<[f64; 2]> {
        Some([value.get(0)?.as_f64()?, value.get(1)?.as_f64()?])
    };
    let at = |key: &str| point(geometry.get(key)?);
    if let Some(control) = geometry.get("control").and_then(Value::as_array) {
        let degree = geometry.get("degree")?.as_u64()? as usize;
        let control: Vec<[f64; 2]> = control.iter().map(point).collect::<Option<_>>()?;
        let numbers = |key: &str| -> Option<Vec<f64>> {
            match geometry.get(key) {
                None | Some(Value::Null) => Some(Vec::new()),
                Some(list) => list.as_array()?.iter().map(Value::as_f64).collect(),
            }
        };
        let weights = numbers("weights")?;
        let knots = numbers("knots")?;
        let valid = degree >= 1
            && control.len() > degree
            && knots.len() == control.len() + degree + 1
            && (weights.is_empty() || weights.len() == control.len());
        return valid.then_some(Curve2::Nurbs(mitcad_model::sketch::geometry::Nurbs {
            degree,
            control,
            weights,
            knots,
        }));
    }
    let center = at("center");
    let angles = number("start_angle").zip(number("end_angle"));
    if let (Some(center), Some(major), Some(minor)) =
        (center, number("major_radius"), number("minor_radius"))
    {
        let rotation = number("rotation").unwrap_or(0.0);
        return Some(match angles {
            Some((start, end)) => Curve2::EllipticalArc {
                center,
                major,
                minor,
                rotation,
                start,
                end,
            },
            None => Curve2::Ellipse {
                center,
                major,
                minor,
                rotation,
            },
        });
    }
    if let (Some(center), Some(radius)) = (center, number("radius")) {
        return Some(match angles {
            Some((start, end)) => Curve2::Arc {
                center,
                radius,
                start,
                end,
            },
            None => Curve2::Circle {
                center,
                radius,
                start: 0.0,
            },
        });
    }
    let (a, b) = (at("start")?, at("end")?);
    Some(Curve2::Line { a, b })
}

/// A sketch curve where it is combed: in its sketch's coordinates, or
/// placed in the design by the sketch's frame and its component's
/// placement. A 3D sketch's curve (mitcad#3636) as its last evaluation
/// solved it, or its reference curve's geometry.
fn sketch_curve<K: Kernel>(
    doc: &Document<K>,
    picked: &SketchCurveItem,
    in_sketch: bool,
) -> Result<ItemCurves, ApiError> {
    let uid: FeatureUid = picked
        .sketch
        .trim()
        .parse()
        .map_err(|e| ApiError(format!("sketch {}: {e}", picked.sketch)))?;
    let id = EntityUid::parse_curve(picked.curve.trim()).map_err(|e| ApiError(e.to_string()))?;
    let entry = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
    if let FeatureDef::SpatialSketch(_) = &entry.def {
        return spatial_curve(doc, picked, uid, id, in_sketch);
    }
    let curve = solved_curve(doc, uid, id)?;
    let curve = Bendable::of_sketch_curve(&curve);
    if in_sketch {
        return Ok(ItemCurves {
            kind: "sketch_curve",
            curves: vec![curve],
            placed: Transform::IDENTITY,
        });
    }
    let output = doc
        .sketch_output(uid)
        .ok_or_else(|| ApiError(format!("{} has not been computed", entry.name)))?;
    if output.developed.is_some() {
        return Err(ApiError(format!(
            "{} lies on a curved face: its combs show in the sketch",
            entry.name
        )));
    }
    let frame = output.frame;
    let placed = component_placement(
        doc,
        entry.component,
        picked.occurrence.as_deref(),
        &entry.name,
    )?;
    let normal = frame.normal();
    let curve = curve.placed(
        move |p| {
            let q = frame.point([p[0], p[1]]);
            placed.apply_point(std::array::from_fn(|i| q[i] + p[2] * normal[i]))
        },
        move |v| {
            placed.apply_vector(std::array::from_fn(|i| {
                v[0] * frame.x_axis[i] + v[1] * frame.y_axis[i] + v[2] * normal[i]
            }))
        },
    );
    Ok(ItemCurves {
        kind: "sketch_curve",
        curves: vec![curve],
        placed,
    })
}

/// A 3D sketch's curve (mitcad#3636) in its local frame, or placed in the
/// design by its frame and its component's placement: a path piece as
/// the last evaluation solved it, a reference curve (an included edge, a
/// helix) as the evaluation found it.
fn spatial_curve<K: Kernel>(
    doc: &Document<K>,
    picked: &SketchCurveItem,
    uid: FeatureUid,
    id: EntityUid,
    in_sketch: bool,
) -> Result<ItemCurves, ApiError> {
    let entry = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
    let output = doc
        .spatial_sketch(uid)
        .ok_or_else(|| ApiError(format!("{} has not been computed", entry.name)))?;
    let Some(frame) = output.frame.filter(|_| output.is_solved()) else {
        return Err(ApiError(format!("{} does not solve", entry.name)));
    };
    let defined = output
        .curves
        .get(&id)
        .ok_or_else(|| ApiError(format!("{} has no curve {}", entry.name, id.curve_name())))?;
    let local = match &defined.kind {
        SpatialCurveKind::Reference { .. } => output.references.get(&id).map(reference_curve),
        _ => output.local_curve(id),
    }
    .ok_or_else(|| {
        ApiError(format!(
            "{}'s curve {} has no geometry",
            entry.name,
            id.curve_name()
        ))
    })?;
    let curve = Bendable::of_curve3(&local).ok_or_else(|| {
        ApiError(format!(
            "{}'s curve {} is a point",
            entry.name,
            id.curve_name()
        ))
    })?;
    if in_sketch {
        return Ok(ItemCurves {
            kind: "sketch_curve",
            curves: vec![curve],
            placed: Transform::IDENTITY,
        });
    }
    let placed = component_placement(
        doc,
        entry.component,
        picked.occurrence.as_deref(),
        &entry.name,
    )?;
    let curve = curve.placed(
        move |p| placed.apply_point(to_component(&frame, p)),
        move |v| placed.apply_vector(direction_to_component(&frame, v)),
    );
    Ok(ItemCurves {
        kind: "sketch_curve",
        curves: vec![curve],
        placed,
    })
}

/// A 3D sketch's reference curve as a model curve, in the same local
/// coordinates: a helix by its own radius and pitch.
fn reference_curve(curve: &SpatialReferenceCurve) -> Curve3 {
    match curve.clone() {
        SpatialReferenceCurve::Line { start, end } => Curve3::Line { start, end },
        SpatialReferenceCurve::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        },
        SpatialReferenceCurve::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => Curve3::BSpline {
            degree: u32::try_from(degree).unwrap_or(u32::MAX),
            poles,
            weights,
            knots,
        },
        SpatialReferenceCurve::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        },
    }
}

/// A sketch curve as its sketch solves now: the evaluation's solve when it
/// is of the definition and values there are now, else solved here, as the
/// `sketch` query does.
fn solved_curve<K: Kernel>(
    doc: &Document<K>,
    uid: FeatureUid,
    id: EntityUid,
) -> Result<Curve2, ApiError> {
    let entry = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
    let FeatureDef::Sketch(def) = &entry.def else {
        return Err(ApiError(format!("{} ({uid}) is not a sketch", entry.name)));
    };
    let solved = match doc.evaluated_solve(uid) {
        Some(solved) => solved,
        None => {
            let params = doc.parameters();
            let followed = doc.followed_sketch(uid, def);
            let mut def = followed.unwrap_or_else(|| def.clone());
            if !def.equations.is_empty() {
                let _ = mitcad_model::sketch::equation::follow_formulas(&mut def, params.table());
            }
            // Airfoils drawn from their values now (mitcad#6184).
            mitcad_model::sketch::sketch_airfoil::follow(&mut def, &mut |p| {
                params
                    .value(p)
                    .ok_or_else(|| format!("parameter {} does not exist", params.name(p)))
            })
            .map_err(ApiError)?;
            let solved = def
                .solve_with(
                    &mut |p| {
                        params
                            .value(p)
                            .ok_or_else(|| format!("parameter {} does not exist", params.name(p)))
                    },
                    &|p| params.name(p),
                )
                .map_err(|e| ApiError(format!("{} does not solve: {e}", entry.name)))?;
            std::sync::Arc::new(solved)
        }
    };
    solved
        .curves
        .get(&id)
        .cloned()
        .ok_or_else(|| ApiError(format!("{} has no curve {}", entry.name, id.curve_name())))
}
