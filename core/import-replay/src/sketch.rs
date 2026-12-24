// SPDX-License-Identifier: MIT
//! Sketches: the file's points, curves, constraints, dimensions and texts as
//! one Mitcad sketch definition (`reference/sketch-geometry.md`, *sketch*).
//!
//! - Ids: the dump numbers points (`p<i>`) and curves (`c<i>`) separately,
//!   Mitcad shares one number space, so points come first and curves
//!   after them. Points that only Mitcad needs (an ellipse's major axis
//!   end, the control points of a fitted spline) come last.
//! - Positions are the stored solved geometry (cm → mm), so the solver
//!   starts at the solution; arcs run counter-clockwise (a stored arc may
//!   run clockwise when its normal is the sketch's −Z).
//! - Constraints and dimensions are mapped by type; those Mitcad lacks are
//!   left out and counted. Driving dimensions refer to the parameter
//!   created for the file's (`"value": "d3"`).
//! - Polygons, sketch patterns, offsets and concentric circle dimensions
//!   become what Mitcad's own tools make (`groups.rs`); their helper
//!   entities (construction circles and lines, points on circles) come
//!   after all others.

use std::collections::{HashMap, HashSet};

use mitcad_dump::{
    AngularMeasurement, Geometry, RefValue, Reference, SketchConstraint, SketchCurve, SketchDetail,
    SketchDimension, Vec3,
};
use serde_json::{Value, json};

use crate::geom::{add, cross, mm, scale, unit};
use crate::params::ParamMap;

#[cfg(test)]
mod axis_distance_tests;
pub mod edges;
mod groups;
#[cfg(test)]
mod linear_in_space_tests;
#[cfg(test)]
mod offset_in_space_tests;
mod text_box;
// The letters of the file's texts from its history (mitcad#3875).
pub(crate) mod own_glyphs;
// Own curves that leave the sketch's plane: a 3D sketch (mitcad#4223).
pub(crate) mod lift;
// Inactive constraints and dimensions (mitcad#721), and the references of
// driven dimensions, shared with the FreeCAD import (`mitcad-import-base`).
pub(crate) use mitcad_import_base::sketch::inactive;
pub use mitcad_import_base::sketch::{has_references, without_references};
// Touches the file's numbers hold and no constraint does (mitcad#4168).
pub(crate) mod touches;
// Tangency ends, angular sectors and fixed points the file stores
// (mitcad#4377).
#[cfg(test)]
mod stored_relations_tests;
// Curves that end where a derived offset's curves do (mitcad#5533).
mod derived_points;

/// What a sketch translates to, without its plane.
#[derive(Debug, Default)]
pub struct SketchParts {
    pub entities: Vec<Value>,
    pub constraints: Vec<Value>,
    /// Dimensions as the file has them: driving ones with values, driven
    /// ones driven.
    pub dimensions: Vec<Value>,
    pub texts: Vec<Value>,
    /// The file's texts that were translated: their index among the
    /// file's texts, the Mitcad id (`t12`) and the string (mitcad#664).
    pub text_ids: Vec<(usize, String, String)>,
    /// Texts that follow the file's text parameters (`text_values` of the
    /// definition, mitcad#664; [`text_values`]).
    pub text_values: Vec<Value>,
    /// Circular and rectangular patterns and offsets (`patterns`,
    /// `offsets` of the definition).
    pub patterns: Vec<Value>,
    pub offsets: Vec<Value>,
    /// Parameters to create before the sketch is added: (placeholder in
    /// the values, suggested name, expression); offsets whose distance
    /// parameter is negative use its negation (`groups.rs`).
    pub new_params: Vec<(String, String, String)>,
    /// Entity id in the file (`p3`, `c5`) → Mitcad id (`p4`, `c50`).
    pub ids: HashMap<String, String>,
    /// Where each Mitcad point should be after solving (sketch mm).
    pub positions: Vec<(u32, [f64; 2])>,
    /// What was left out.
    pub dropped: Vec<String>,
    /// Curves the file links to geometry outside the sketch (projected or
    /// included). They come in as fixed reference entities; the source
    /// they follow is not stored in the curve (no linked projection).
    pub linked: usize,
    /// Distances between a line or a point of the sketch and a planar face
    /// or a construction plane outside it (mitcad#3697, mitcad#3699): the
    /// replay finds the face or plane (`face_dimensions.rs`).
    pub face_dimensions: Vec<FaceDimension>,
    /// Offset dimensions to a line or point off the sketch's plane (a
    /// linked line of an edge that lies off it, mitcad#4123) whose value
    /// the file keeps in space: their value in the plane is the one that
    /// gives the file's distance in space ([`offset_in_space`]).
    pub in_space: usize,
    /// Aligned distances between points, and lengths of lines, whose ends
    /// lie at different heights off the sketch's plane (points of the
    /// file's sketch that leave it, mitcad#4176): held in the plane at the
    /// value that gives the file's distance in space ([`linear_in_space`]).
    pub linear_in_space: usize,
    /// Original values of distances measured across a height difference.
    /// The planar sketch projects them, the 3D sketch restores them.
    pub spatial_lengths: Vec<lift::FileLength>,
}

/// A distance between a line of the sketch and a planar face of the model
/// (`SketchDistanceBetweenLineAndPlanarSurfaceDimension`, mitcad#3697), or
/// between a point of the sketch and a planar face or a construction plane
/// (`SketchDistanceBetweenPointAndSurfaceDimension`, mitcad#3699). The
/// stream decoder does not read which face or plane it names; the replay
/// finds it by where it is and dimensions the line or point to the face's
/// section with the sketch's plane, or to the line where the plane crosses
/// it (`face_dimensions.rs`).
#[derive(Debug, Clone, PartialEq)]
pub struct FaceDimension {
    /// The file's dimension id (`d0`), for what is left out.
    pub id: String,
    /// The line's or the point's Mitcad id.
    pub entity: String,
    /// A point's distance (`SketchDistanceBetweenPointAndSurfaceDimension`),
    /// else a line's.
    pub point: bool,
    /// The distance the file stores, mm.
    pub distance: f64,
    /// The dimension: a `line_distance` with the line as `b`, or a
    /// `point_line_distance` with the point, its value or driven, and its
    /// text; the section line becomes `a` or `line`.
    pub value: Value,
    /// What the API's dump says the dimension names; None from the
    /// streams (an undecoded reference).
    pub surface: Option<NamedSurface>,
}

/// The face or construction plane a dimension names, as the API's dump
/// gives it (mitcad#3699).
#[derive(Debug, Clone, PartialEq)]
pub struct NamedSurface {
    /// A construction plane (an origin plane or a construction feature),
    /// else a face.
    pub datum: bool,
    /// Its plane, mm, in the model's coordinates: a point of it and its
    /// normal; None when the dump has no plane geometry.
    pub plane: Option<([f64; 3], [f64; 3])>,
}

impl FaceDimension {
    /// The kind of the file's dimension, for what is left out.
    pub fn kind(&self) -> &'static str {
        if self.point {
            "SketchDistanceBetweenPointAndSurfaceDimension"
        } else {
            "SketchDistanceBetweenLineAndPlanarSurfaceDimension"
        }
    }
}

/// Point or curve.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Point,
    Curve,
}

struct Ids {
    map: HashMap<String, (u32, Kind)>,
    next: u32,
}

impl Ids {
    fn get(&self, id: &str) -> Option<(u32, Kind)> {
        self.map.get(id).copied()
    }

    fn name(&self, id: &str) -> Option<String> {
        self.get(id).map(|(n, k)| match k {
            Kind::Point => format!("p{n}"),
            Kind::Curve => format!("c{n}"),
        })
    }

    fn fresh(&mut self) -> u32 {
        self.next += 1;
        self.next - 1
    }
}

fn xy(p: Vec3) -> [f64; 2] {
    [mm(p[0]), mm(p[1])]
}

fn opt<T: Clone>(v: &Option<Option<T>>) -> Option<T> {
    v.clone().flatten()
}

/// Translates the entities, constraints, dimensions and texts.
pub fn translate(detail: &SketchDetail, params: &ParamMap) -> SketchParts {
    let mut parts = SketchParts::default();
    let points = detail.points.as_deref().unwrap_or(&[]);
    let curves = detail.curves.as_deref().unwrap_or(&[]);
    let mut ids = Ids {
        map: HashMap::new(),
        next: 1,
    };
    let mut point_at: HashMap<u32, [f64; 2]> = HashMap::new();

    // Points.
    for p in points {
        let (Some(id), Some(at)) = (p.id.as_deref(), p.xyz) else {
            continue;
        };
        let n = ids.fresh();
        ids.map.insert(id.to_owned(), (n, Kind::Point));
        let at = xy(at);
        point_at.insert(n, at);
        let mut e = json!({"id": format!("p{n}"), "type": "point", "at": at});
        if p.is_fixed == Some(true) || p.is_reference == Some(true) {
            e["fixed"] = json!(true);
        }
        if p.is_reference == Some(true) {
            e["reference"] = json!(true);
        }
        parts.entities.push(e);
    }
    // Curves get their numbers first, so that synthesized points come last.
    let curve_numbers: Vec<Option<u32>> = curves
        .iter()
        .map(|c| {
            let id = c.id.as_deref()?;
            let n = ids.fresh();
            ids.map.insert(id.to_owned(), (n, Kind::Curve));
            Some(n)
        })
        .collect();
    let mut extra_points = Vec::new();
    let mut joined = smooth_joined_ends(detail.constraints.as_deref().unwrap_or(&[]), curves);
    joined.extend(offset_joined_ends(
        detail.constraints.as_deref().unwrap_or(&[]),
        curves,
    ));
    for (c, n) in curves.iter().zip(curve_numbers) {
        let Some(n) = n else { continue };
        match curve(c, n, &joined, &mut ids, &mut point_at, &mut extra_points) {
            Ok(mut e) => {
                let id = c.id.as_deref().unwrap_or("?");
                if c.is_construction == Some(true) {
                    e["construction"] = json!(true);
                }
                if c.is_fixed == Some(true) || c.is_reference == Some(true) {
                    e["fixed"] = json!(true);
                }
                if c.is_linked == Some(true) {
                    parts.linked += 1;
                }
                if c.is_reference == Some(true) {
                    e["reference"] = json!(true);
                }
                if c.is_center_line == Some(true) && e["type"] == "line" {
                    e["centerline"] = json!(true);
                }
                let _ = id;
                parts.entities.push(e);
            }
            Err(reason) => {
                ids.map.remove(c.id.as_deref().unwrap_or_default());
                parts
                    .dropped
                    .push(format!("{}: {reason}", c.id.as_deref().unwrap_or("?")));
            }
        }
    }
    parts.entities.extend(extra_points);
    // Points that no curve uses keep their place; every point is checked
    // after solving.
    parts.positions = point_at.iter().map(|(n, at)| (*n, *at)).collect();
    parts.positions.sort_by_key(|(n, _)| *n);

    let fit_points: HashSet<String> = curves
        .iter()
        .filter_map(|c| c.fit_points.as_ref())
        .flatten()
        .cloned()
        .collect();
    let mut added = groups::Group::default();
    let mut dropped = Vec::new();
    let mut constraints = Vec::new();
    let mut dimensions = Vec::new();
    let mut face_dimensions = Vec::new();
    let dims = detail.dimensions.as_deref().unwrap_or(&[]);
    let mut sk = groups::Sketch {
        entities: parts
            .entities
            .iter()
            .filter_map(|e| Some((e["id"].as_str()?.to_owned(), e)))
            .collect(),
        at: &point_at,
        ids: &ids,
        params,
        next: ids.next,
    };
    // Offset dimensions that their offsets stand for.
    let mut offset_dimensions = std::collections::HashSet::new();
    // The lines of each text box (mitcad#3819), made a rectangle once the
    // file's constraints are read.
    let mut boxes: Vec<Vec<String>> = Vec::new();
    for c in detail.constraints.as_deref().unwrap_or(&[]) {
        if c.constraint_type.as_deref() == Some("TextBoxConstraint") {
            let lines: Vec<String> = resolve(&refs(c.refs.as_ref(), &[]), &ids)
                .unwrap_or_default()
                .into_iter()
                .filter(|(_, k)| *k == Kind::Curve)
                .map(|(n, _)| n)
                .collect();
            boxes.push(lines);
            continue;
        }
        let group = match c.constraint_type.as_deref() {
            Some("PolygonConstraint") => Some(groups::polygon(c, &mut sk)),
            Some("CircularPatternConstraint") => Some(groups::circular_pattern(c, &mut sk)),
            Some("RectangularPatternConstraint") => Some(groups::rectangular_pattern(c, &mut sk)),
            Some("MidPointConstraint") if groups::is_curve_pair(c, &ids) => {
                Some(groups::midpoint_on_curve(c, &mut sk))
            }
            Some("OffsetConstraint") => Some(groups::offset(c, &mut sk, dims).map(|(g, d)| {
                offset_dimensions.extend(d);
                g
            })),
            // An ellipse's major axis held horizontal, vertical or along a
            // line (mitcad#2831).
            Some(_) if groups::names_ellipse(c, &sk) => Some(groups::ellipse_axis(c, &mut sk)),
            _ => None,
        };
        let result = match group {
            Some(g) => g
                .map(|g| added.append(g))
                .map_err(|e| format!("{}: {e}", c.constraint_type.as_deref().unwrap_or_default())),
            // A fitted spline's tangent handles are no curves of the sketch,
            // and its curve is kept as it is: what only places the fit
            // points at their middles binds nothing.
            None if handle_constraint(c, &fit_points) => Ok(()),
            None => match fixed_smooth(c, &ids, &sk.entities) {
                Some(reason) => Err(reason),
                None => constraint(c, &ids, &sk.entities).map(|k| {
                    constraints.extend(k.map(|mut v| {
                        // At the ends the file's relation names (mitcad#4377).
                        if matches!(v["type"].as_str(), Some("tangent" | "smooth"))
                            && let Some(at) = tangent_contact(c, curves, &ids, sk.at)
                        {
                            v["at"] = json!(at);
                        }
                        trace_tangency(c, &v);
                        v
                    }))
                }),
            },
        };
        if let Err(reason) = result {
            dropped.push(format!("{}: {reason}", c.id.as_deref().unwrap_or("?")));
        }
    }
    for lines in &boxes {
        let rectangle = text_box::rectangle(lines, &sk.entities, sk.at, &constraints);
        constraints.extend(rectangle);
    }
    let heights = heights(detail, &ids);
    let mut in_space = 0;
    let mut linear_in_space_count = 0;
    let mut lengths = Vec::new();
    for d in dims {
        let result = match d.dimension_type.as_deref() {
            Some("SketchOffsetCurvesDimension") => {
                if d.id
                    .as_ref()
                    .is_some_and(|id| offset_dimensions.contains(id))
                {
                    Ok(())
                } else {
                    Err("SketchOffsetCurvesDimension: an offset that was left out".to_owned())
                }
            }
            Some(kind @ "SketchConcentricCircleDimension") => driving_value(d, kind, params)
                .and_then(|v| groups::concentric_dimension(d, &mut sk, v))
                .map(|g| added.append(g))
                .map_err(|e| format!("{kind}: {e}")),
            // A line and a planar face outside the sketch (mitcad#3697).
            Some(kind @ "SketchDistanceBetweenLineAndPlanarSurfaceDimension") => {
                face_dimension(d, &ids, params, &sk.entities, false)
                    .map(|f| face_dimensions.push(f))
                    .map_err(|e| format!("{kind}: {e}"))
            }
            // A point and a planar face or a construction plane outside the
            // sketch (mitcad#3699).
            Some(kind @ "SketchDistanceBetweenPointAndSurfaceDimension") => {
                face_dimension(d, &ids, params, &sk.entities, true)
                    .map(|f| face_dimensions.push(f))
                    .map_err(|e| format!("{kind}: {e}"))
            }
            // An offset to a line off the sketch's plane holds in space
            // (mitcad#4123).
            Some("SketchOffsetDimension") => {
                dimension(d, &ids, params, &sk.entities, sk.at).map(|mut v| {
                    if offset_in_space(&mut v, &heights, stored_value(d)).is_some() {
                        in_space += 1;
                    }
                    dimensions.push(v)
                })
            }
            // An aligned distance between points, or a line's length, whose
            // ends lie at different heights off the sketch's plane holds in
            // space (mitcad#4176).
            Some("SketchLinearDimension") => {
                dimension(d, &ids, params, &sk.entities, sk.at).map(|mut v| {
                    if let Some(h) = linear_height(&v, &heights, &sk.entities)
                        && h > SAME_HEIGHT
                    {
                        let value = v
                            .get("value")
                            .and_then(|v| serde_json::from_value(v.clone()).ok());
                        lengths.push((dimensions.len(), h, value));
                    }
                    if linear_in_space(&mut v, &heights, &sk.entities, stored_value(d)).is_some() {
                        linear_in_space_count += 1;
                    }
                    dimensions.push(v)
                })
            }
            _ => dimension(d, &ids, params, &sk.entities, sk.at).map(|v| dimensions.push(v)),
        };
        if let Err(reason) = result {
            dropped.push(format!("{}: {reason}", d.id.as_deref().unwrap_or("?")));
        }
    }
    let next = sk.next;
    ids.next = next;
    // Curves the groups make anew in place of the translated ones
    // (mitcad#3977), and the points those no longer use.
    for r in &added.replaced {
        if let Some(e) = parts.entities.iter_mut().find(|e| e["id"] == r["id"]) {
            *e = r.clone();
        }
    }
    if !added.removed.is_empty() {
        let removed: HashSet<&str> = added.removed.iter().map(String::as_str).collect();
        parts
            .entities
            .retain(|e| !e["id"].as_str().is_some_and(|id| removed.contains(id)));
        parts
            .positions
            .retain(|(n, _)| !removed.contains(format!("p{n}").as_str()));
    }
    parts.dropped.extend(dropped);
    parts.constraints = constraints;
    parts.constraints.extend(added.constraints);
    parts.entities.extend(added.entities);
    parts.dimensions = dimensions;
    parts.face_dimensions = face_dimensions;
    parts.in_space = in_space;
    parts.linear_in_space = linear_in_space_count;
    parts.dimensions.extend(added.dimensions);
    parts.new_params = added.params;
    // Curves that end where a derived offset's curves do, and relations and
    // dimensions at those points: points of the sketch's own, held there
    // (mitcad#5533).
    let held = derived_points::own_points(
        &mut parts.entities,
        &mut parts.constraints,
        &mut parts.dimensions,
        &added.offsets,
        &mut parts.positions,
        &mut || ids.fresh(),
    );
    parts.constraints.extend(held);
    // Constraint, dimension, pattern and offset ids share one space.
    for (i, item) in parts
        .constraints
        .iter_mut()
        .chain(parts.dimensions.iter_mut())
        .enumerate()
    {
        item["id"] = json!(format!("k{}", i + 1));
    }
    parts.spatial_lengths = lengths
        .into_iter()
        .map(|(index, height, value)| {
            let id =
                mitcad_model::sketch::ConstraintUid((parts.constraints.len() + index + 1) as u32);
            lift::FileLength { id, height, value }
        })
        .collect();
    let first_record = parts.constraints.len() + parts.dimensions.len();
    parts.patterns = added.patterns;
    parts.offsets = added.offsets;
    for (i, item) in parts
        .patterns
        .iter_mut()
        .chain(parts.offsets.iter_mut())
        .enumerate()
    {
        item["id"] = json!(format!("k{}", first_record + i + 1));
    }
    let positions: HashMap<u32, [f64; 2]> = parts.positions.iter().copied().collect();
    for (i, t) in detail.texts.as_deref().unwrap_or(&[]).iter().enumerate() {
        let n = ids.next + i as u32;
        match text(t, n, &ids, &parts.entities, &positions) {
            Ok(text) => {
                start_path_circle(&text, t, &mut parts.entities);
                let string = text["text"].as_str().unwrap_or_default().to_owned();
                parts.text_ids.push((i, format!("t{n}"), string));
                parts.texts.push(text);
            }
            // A text that cannot be placed is named among the items left
            // out, never gone without a word (mitcad#5379).
            Err(reason) => parts
                .dropped
                .push(format!("{}: {reason}", t["id"].as_str().unwrap_or("?"))),
        }
    }
    parts.ids = ids
        .map
        .keys()
        .filter_map(|k| Some((k.clone(), ids.name(k)?)))
        .collect();
    // The texts too (mitcad#1177: an extrusion names the texts whose
    // letters it selects).
    let texts = detail.texts.as_deref().unwrap_or(&[]);
    for (i, ours, _) in &parts.text_ids {
        if let Some(file) = texts.get(*i).and_then(|t| t["id"].as_str()) {
            parts.ids.insert(file.to_owned(), ours.clone());
        }
    }
    parts
}

/// A Mitcad point for a stored point id, or a new point at `at` when the
/// curve has none.
fn point_ref(
    stored: Option<&str>,
    at: Option<[f64; 2]>,
    ids: &mut Ids,
    point_at: &mut HashMap<u32, [f64; 2]>,
    extra: &mut Vec<Value>,
) -> Result<u32, String> {
    if let Some((n, Kind::Point)) = stored.and_then(|f| ids.get(f)) {
        return Ok(n);
    }
    let at = at.ok_or("a point of the curve is missing")?;
    let n = ids.fresh();
    point_at.insert(n, at);
    extra.push(json!({"id": format!("p{n}"), "type": "point", "at": at}));
    Ok(n)
}

fn curve(
    c: &SketchCurve,
    n: u32,
    joined: &HashSet<(String, String)>,
    ids: &mut Ids,
    point_at: &mut HashMap<u32, [f64; 2]>,
    extra: &mut Vec<Value>,
) -> Result<Value, String> {
    let kind = c.curve_type.as_deref().ok_or("curve type not decoded")?;
    let g = c.geometry.clone().unwrap_or_default();
    let id = format!("c{n}");
    let p = |n: u32| format!("p{n}");
    match kind {
        "SketchLine" => {
            let start = point_ref(
                opt(&c.start_sketch_point).as_deref(),
                g.start_point.map(xy),
                ids,
                point_at,
                extra,
            )?;
            let end = point_ref(
                opt(&c.end_sketch_point).as_deref(),
                g.end_point.map(xy),
                ids,
                point_at,
                extra,
            )?;
            if start == end {
                return Err("a line of zero length".to_owned());
            }
            Ok(json!({"id": id, "type": "line", "start": p(start), "end": p(end)}))
        }
        "SketchCircle" => {
            let center = point_ref(
                opt(&c.center_sketch_point).as_deref(),
                g.center.map(xy),
                ids,
                point_at,
                extra,
            )?;
            let radius = g.radius.or(c.radius).ok_or("no radius")?;
            let mut circle =
                json!({"id": id, "type": "circle", "center": p(center), "radius": mm(radius)});
            // Where the file's circle starts (its seam, read from the stored
            // bodies): the cylinder it makes has its seam edge there.
            if let Some(start) = c.f3d_seam.filter(|a| a.abs() > 1e-9) {
                circle["start_angle"] = json!(start);
            }
            Ok(circle)
        }
        "SketchArc" => {
            let center_at = g.center.map(xy);
            let center = point_ref(
                opt(&c.center_sketch_point).as_deref(),
                center_at,
                ids,
                point_at,
                extra,
            )?;
            let (from, to) = arc_ends(&g);
            let start = point_ref(
                opt(&c.start_sketch_point).as_deref(),
                from,
                ids,
                point_at,
                extra,
            )?;
            let end = point_ref(
                opt(&c.end_sketch_point).as_deref(),
                to,
                ids,
                point_at,
                extra,
            )?;
            let (start, end) = counter_clockwise(&g, start, end, point_at);
            Ok(
                json!({"id": id, "type": "arc", "center": p(center), "start": p(start), "end": p(end)}),
            )
        }
        "SketchEllipse" | "SketchEllipticalArc" => {
            let center_at = g.center.map(xy);
            let center = point_ref(
                opt(&c.center_sketch_point).as_deref(),
                center_at,
                ids,
                point_at,
                extra,
            )?;
            let major_dir = g
                .major_axis
                .or(c.major_axis)
                .and_then(unit)
                .ok_or("no major axis")?;
            let major_radius = g
                .major_radius
                .or(c.major_axis_radius)
                .ok_or("no major radius")?;
            let minor = g
                .minor_radius
                .or(c.minor_axis_radius)
                .ok_or("no minor radius")?;
            let c_at = center_at
                .or_else(|| point_at.get(&center).copied())
                .ok_or("no center")?;
            let major_at = [
                c_at[0] + mm(major_dir[0] * major_radius),
                c_at[1] + mm(major_dir[1] * major_radius),
            ];
            let major = point_ref(None, Some(major_at), ids, point_at, extra)?;
            let mut e = json!({"id": id, "type": "ellipse", "center": p(center),
                               "major": p(major), "minor_radius": mm(minor)});
            if kind == "SketchEllipticalArc" {
                let start = point_ref(
                    opt(&c.start_sketch_point).as_deref(),
                    None,
                    ids,
                    point_at,
                    extra,
                )?;
                let end = point_ref(
                    opt(&c.end_sketch_point).as_deref(),
                    None,
                    ids,
                    point_at,
                    extra,
                )?;
                let (start, end) = counter_clockwise(&g, start, end, point_at);
                e["type"] = json!("elliptical_arc");
                e["start"] = json!(p(start));
                e["end"] = json!(p(end));
            }
            Ok(e)
        }
        "SketchControlPointSpline"
        | "SketchFittedSpline"
        | "SketchFixedSpline"
        | "SketchConicCurve" => {
            let nurbs = g.nurbs.as_ref().ok_or("no NURBS data")?;
            spline(c, kind, nurbs, &id, joined, ids, point_at, extra)
        }
        other => Err(format!("{other} is not supported")),
    }
}

/// The 2D end points of a stored arc's geometry, start then end (along the
/// arc's normal).
fn arc_ends(g: &Geometry) -> (Option<[f64; 2]>, Option<[f64; 2]>) {
    let (Some(c), Some(n), Some(r0), Some(radius), Some(a0), Some(a1)) = (
        g.center,
        g.normal,
        g.reference_vector,
        g.radius,
        g.start_angle,
        g.end_angle,
    ) else {
        return (g.start_point.map(xy), g.end_point.map(xy));
    };
    let r0 = unit(r0).unwrap_or([1.0, 0.0, 0.0]);
    let y = cross(unit(n).unwrap_or([0.0, 0.0, 1.0]), r0);
    let at = |a: f64| {
        xy(add(
            c,
            add(scale(r0, radius * a.cos()), scale(y, radius * a.sin())),
        ))
    };
    (Some(at(a0)), Some(at(a1)))
}

/// Start and end in Mitcad's counter-clockwise order: stored arcs run along
/// the arc normal, which may be the sketch's −Z; the points are also
/// checked against the geometry, so swapped references do not matter.
fn counter_clockwise(
    g: &Geometry,
    start: u32,
    end: u32,
    point_at: &HashMap<u32, [f64; 2]>,
) -> (u32, u32) {
    let normal_z = g.normal.map_or(1.0, |n| n[2]);
    let (mut s, mut e) = (start, end);
    // The referenced start should be at the geometry's start angle.
    if let ((Some(gs), Some(_)), Some(ps), Some(pe)) =
        (arc_ends(g), point_at.get(&start), point_at.get(&end))
    {
        let d = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
        if d(gs, *pe) < d(gs, *ps) {
            std::mem::swap(&mut s, &mut e);
        }
    }
    if normal_z < 0.0 { (e, s) } else { (s, e) }
}

#[allow(clippy::too_many_arguments)]
fn spline(
    c: &SketchCurve,
    kind: &str,
    nurbs: &Value,
    id: &str,
    joined: &HashSet<(String, String)>,
    ids: &mut Ids,
    point_at: &mut HashMap<u32, [f64; 2]>,
    extra: &mut Vec<Value>,
) -> Result<Value, String> {
    let degree = nurbs["degree"].as_u64().ok_or("no degree")? as u32;
    let poles: Vec<[f64; 2]> = nurbs["controlPoints"]
        .as_array()
        .ok_or("no control points")?
        .iter()
        .map(|p| {
            let v: Vec3 = serde_json::from_value(p.clone()).map_err(|e| e.to_string())?;
            // A spline out of the sketch's plane (a 3D sketch) would be
            // flattened (sketch space, cm).
            if v[2].abs() > 1e-6 {
                return Err("a spline out of the sketch's plane".to_owned());
            }
            Ok(xy(v))
        })
        .collect::<Result<_, String>>()?;
    // The decoder calls a spline "periodic" where its knot vector is not
    // clamped; such a curve is a periodic one only where its control polygon
    // wraps (the first control points are the last ones). Without it the
    // curve is open and a B-spline like any other.
    let wraps = degree > 0
        && poles.len() > 2 * degree as usize
        && poles[..degree as usize]
            .iter()
            .zip(&poles[poles.len() - degree as usize..])
            .all(|(a, b)| (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9);
    if nurbs["isPeriodic"] == true && wraps {
        return Err("periodic splines are not supported".to_owned());
    }
    let knots: Vec<f64> = serde_json::from_value(nurbs["knots"].clone()).unwrap_or_default();
    let weights: Vec<f64> = if nurbs["isRational"] == true {
        serde_json::from_value(nurbs["weights"].clone()).unwrap_or_default()
    } else {
        Vec::new()
    };
    if knots.len() != poles.len() + degree as usize + 1 {
        return Err(format!(
            "{} knots for {} control points of degree {degree}",
            knots.len(),
            poles.len()
        ));
    }
    // Control point splines use their sketch points; the others get fixed
    // points of their own.
    let given: Vec<String> = if kind == "SketchControlPointSpline" {
        c.control_points.clone().unwrap_or_default()
    } else {
        Vec::new()
    };
    // Where a smooth join holds the curve's end (mitcad#3932), that end is
    // the file's sketch point, which the joined curve ends at too: the
    // solver joins curves only at a shared point. A clamped curve starts
    // at its first control point and ends at its last, so the stored
    // curve stays as it is; the point must be where the curve ends.
    let clamped = {
        let k = degree as usize + 1;
        knots.len() >= 2 * k
            && knots[..k].iter().all(|&x| x == knots[0])
            && knots[knots.len() - k..]
                .iter()
                .all(|&x| x == knots[knots.len() - 1])
    };
    let shared_end = |point: &Option<Option<String>>, at: [f64; 2]| -> Option<String> {
        let point = opt(point)?;
        let curve = c.id.clone()?;
        let (n, _) = ids.get(&point).filter(|(_, k)| *k == Kind::Point)?;
        let p = point_at.get(&n)?;
        (clamped
            && joined.contains(&(curve, point.clone()))
            && (p[0] - at[0]).hypot(p[1] - at[1]) <= SHARED_END_TOLERANCE)
            .then_some(point)
    };
    if poles.is_empty() {
        return Err("no control points".to_owned());
    }
    let last = poles.len() - 1;
    let ends = [
        shared_end(&c.start_sketch_point, poles[0]),
        shared_end(&c.end_sketch_point, poles[last]),
    ];
    let mut control = Vec::new();
    for (i, at) in poles.iter().enumerate() {
        let end = match i {
            0 => ends[0].as_deref(),
            i if i == last => ends[1].as_deref(),
            _ => None,
        };
        let stored = given.get(i).map(String::as_str);
        let made = extra.len();
        let n = point_ref(stored.or(end), Some(*at), ids, point_at, extra)?;
        if stored.is_none()
            && extra.len() > made
            && let Some(e) = extra.last_mut()
        {
            e["fixed"] = json!(true);
        }
        control.push(format!("p{n}"));
    }
    let mut e = json!({"id": id, "type": "spline", "degree": degree, "control": control,
                       "knots": knots});
    if !weights.is_empty() {
        e["weights"] = json!(weights);
    }
    if kind != "SketchControlPointSpline" {
        e["fixed"] = json!(true);
    }
    Ok(e)
}

/// The sketch-local ids a constraint or dimension refers to, in order:
/// the decoder's `entities` list, or an external dump's properties.
fn refs(map: Option<&std::collections::BTreeMap<String, RefValue>>, keys: &[&str]) -> Vec<RefOf> {
    let Some(map) = map else {
        return Vec::new();
    };
    if let Some(RefValue::List(list)) = map.get("entities") {
        return list.iter().map(RefOf::of).collect();
    }
    keys.iter()
        .filter_map(|k| map.get(*k))
        .map(RefOf::of)
        .collect()
}

/// A reference inside or outside the sketch.
#[derive(Debug, Clone)]
enum RefOf {
    Local(String),
    Outside,
}

impl RefOf {
    fn of(v: &RefValue) -> RefOf {
        match v {
            RefValue::Id(id) => RefOf::Local(id.clone()),
            RefValue::Ref(Reference::SketchEntity(e)) => {
                e.id.clone().flatten().map_or(RefOf::Outside, RefOf::Local)
            }
            _ => RefOf::Outside,
        }
    }
}

/// Resolved references: Mitcad ids with their kinds.
fn resolve(refs: &[RefOf], ids: &Ids) -> Result<Vec<(String, Kind)>, String> {
    refs.iter()
        .map(|r| match r {
            RefOf::Local(id) => ids
                .get(id)
                .map(|(n, k)| {
                    let name = match k {
                        Kind::Point => format!("p{n}"),
                        Kind::Curve => format!("c{n}"),
                    };
                    (name, k)
                })
                .ok_or_else(|| format!("refers to {id}, which was left out")),
            RefOf::Outside => Err("refers to geometry outside the sketch".to_owned()),
        })
        .collect()
}

/// How far (mm) the file's sketch point at a smooth-joined spline end may be
/// from the stored curve's end for the curve to end at that point
/// (mitcad#3932): the import's geometric tolerance (mitcad#224).
const SHARED_END_TOLERANCE: f64 = 0.01;

/// The ends of curves that a smooth constraint joins (mitcad#3932): `(curve,
/// point)` for each sketch point of the file that both curves of a
/// `SmoothConstraint` start or end at. A spline keeping the file's curve
/// (`spline`) ends at these points rather than at points of its own.
fn smooth_joined_ends(
    constraints: &[SketchConstraint],
    curves: &[SketchCurve],
) -> HashSet<(String, String)> {
    let ends = |id: &str| -> Vec<String> {
        curves
            .iter()
            .find(|c| c.id.as_deref() == Some(id))
            .map(|c| {
                [opt(&c.start_sketch_point), opt(&c.end_sketch_point)]
                    .into_iter()
                    .flatten()
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut joined = HashSet::new();
    for c in constraints
        .iter()
        .filter(|c| c.constraint_type.as_deref() == Some("SmoothConstraint"))
    {
        let pair = refs(c.refs.as_ref(), &["curveOne", "curveTwo"]);
        let [RefOf::Local(a), RefOf::Local(b)] = &pair[..] else {
            continue;
        };
        let (ea, eb) = (ends(a), ends(b));
        for p in ea.iter().filter(|p| eb.contains(p)) {
            joined.insert((a.clone(), p.clone()));
            joined.insert((b.clone(), p.clone()));
        }
    }
    joined
}

/// The ends of the curves of an offset's chains that meet (mitcad#3977):
/// `(curve, point)` for each sketch point of the file that two curves of
/// an `OffsetConstraint`'s source chain, or of its offset curves, start or
/// end at, and every end point of an offset curve. A spline among them
/// (`spline`) ends at these points rather than at points of its own, so
/// that MitCad's derived offset of the chain (`groups::spline_offset`)
/// finds its curves joined, as the model follows a chain by its shared
/// points, and its offset curves end at the file's points.
fn offset_joined_ends(
    constraints: &[SketchConstraint],
    curves: &[SketchCurve],
) -> HashSet<(String, String)> {
    let ends = |id: &str| -> Vec<String> {
        curves
            .iter()
            .find(|c| c.id.as_deref() == Some(id))
            .map(|c| {
                [opt(&c.start_sketch_point), opt(&c.end_sketch_point)]
                    .into_iter()
                    .flatten()
                    .collect()
            })
            .unwrap_or_default()
    };
    let mut joined = HashSet::new();
    for c in constraints
        .iter()
        .filter(|c| c.constraint_type.as_deref() == Some("OffsetConstraint"))
    {
        for key in ["parentCurves", "childCurves"] {
            let list: Vec<String> = c
                .props
                .as_ref()
                .and_then(|p| p.get(key))
                .and_then(Value::as_array)
                .map(|l| {
                    l.iter()
                        .filter_map(|v| v.as_str().map(str::to_owned))
                        .collect()
                })
                .unwrap_or_default();
            for (i, a) in list.iter().enumerate() {
                // An offset curve ends at the file's points: the offset
                // moves them with it.
                if key == "childCurves" {
                    for p in ends(a) {
                        joined.insert((a.clone(), p));
                    }
                }
                for b in &list[i + 1..] {
                    let (ea, eb) = (ends(a), ends(b));
                    for p in ea.iter().filter(|p| eb.contains(p)) {
                        joined.insert((a.clone(), p.clone()));
                        joined.insert((b.clone(), p.clone()));
                    }
                }
            }
        }
    }
    joined
}

/// The end points of a translated curve: a line's or an arc's start and
/// end, a spline's first and last control or fit points.
fn curve_ends(e: &Value) -> Vec<&str> {
    fn first_last(list: &Value) -> Vec<&str> {
        let list = list.as_array().map(Vec::as_slice).unwrap_or_default();
        [list.first(), list.last()]
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect()
    }
    match e["type"].as_str() {
        Some("line" | "arc" | "elliptical_arc") => [&e["start"], &e["end"]]
            .into_iter()
            .filter_map(Value::as_str)
            .collect(),
        Some("spline") => first_last(&e["control"]),
        Some("fitted_spline") => first_last(&e["points"]),
        _ => Vec::new(),
    }
}

/// Why a smooth constraint (mitcad#186) cannot be kept: one of its curves
/// is a fixed spline (a fitted spline keeps the file's curve here) that
/// does not end where the other curve ends, and the sketch would not take
/// it, losing its other constraints with it. Where the file's curves share
/// the end point, the spline ends at it (`smooth_joined_ends`, mitcad#3932)
/// and the join is kept: the solver holds the other curve to the fixed
/// spline's tangent and curvature there.
fn fixed_smooth(
    c: &SketchConstraint,
    ids: &Ids,
    entities: &HashMap<String, &Value>,
) -> Option<String> {
    if c.constraint_type.as_deref() != Some("SmoothConstraint") {
        return None;
    }
    let curves = resolve(&refs(c.refs.as_ref(), &["curveOne", "curveTwo"]), ids).ok()?;
    let fixed_spline = curves.iter().any(|(name, _)| {
        entities
            .get(name)
            .is_some_and(|e| e["type"] == "spline" && e["fixed"] == true)
    });
    if !fixed_spline {
        return None;
    }
    let ends = |i: usize| -> Vec<&str> {
        curves
            .get(i)
            .and_then(|(name, _)| entities.get(name))
            .map(|e| curve_ends(e))
            .unwrap_or_default()
    };
    let (ea, eb) = (ends(0), ends(1));
    let shared = if curves.len() == 2 && curves[0].0 == curves[1].0 {
        // A spline joined to itself: its ends meet.
        ea.len() == 2 && ea[0] == ea[1]
    } else {
        ea.iter().any(|p| eb.contains(p))
    };
    (!shared).then(|| {
        "SmoothConstraint: a smooth join with a fixed spline that does not end where the \
         other curve ends is not supported"
            .to_owned()
    })
}

/// A midpoint constraint between a fit point of a fitted spline and a curve
/// the sketch does not list: the point at the middle of the spline's
/// tangent handle there.
fn handle_constraint(c: &SketchConstraint, fit_points: &HashSet<String>) -> bool {
    if c.constraint_type.as_deref() != Some("MidPointConstraint") {
        return false;
    }
    matches!(
        &refs(c.refs.as_ref(), &["point", "midPointCurve"])[..],
        [RefOf::Outside, RefOf::Local(p)] | [RefOf::Local(p), RefOf::Outside] if fit_points.contains(p)
    )
}

fn constraint(
    c: &SketchConstraint,
    ids: &Ids,
    entities: &HashMap<String, &Value>,
) -> Result<Option<Value>, String> {
    let Some(kind) = c.constraint_type.as_deref() else {
        return Err("constraint type not decoded".to_owned());
    };
    // What ties the construction lines of a control point spline's polygon
    // or of a text's path to their spline or text constrains none of the
    // geometry: the lines share the control points' places and the text
    // keeps its own frame (mitcad#186). A text's box is read before this
    // as the rectangle it keeps (`text_box`, mitcad#3819).
    if matches!(
        kind,
        "ControlPolygonConstraint" | "TextBoxConstraint" | "TextPathConstraint"
    ) {
        return Ok(None);
    }
    let keys: &[&str] = match kind {
        "CoincidentConstraint" => &["point", "entity"],
        "HorizontalConstraint" | "VerticalConstraint" => &["line"],
        "HorizontalPointsConstraint" | "VerticalPointsConstraint" => &["pointOne", "pointTwo"],
        "ParallelConstraint" | "PerpendicularConstraint" | "CollinearConstraint" => {
            &["lineOne", "lineTwo"]
        }
        "TangentConstraint" | "SmoothConstraint" | "EqualConstraint" => &["curveOne", "curveTwo"],
        "ConcentricConstraint" => &["entityOne", "entityTwo"],
        "MidPointConstraint" => &["point", "midPointCurve"],
        "SymmetryConstraint" => &["entityOne", "entityTwo", "symmetryLine"],
        other => return Err(format!("{other} is not supported")),
    };
    let r = resolve(&refs(c.refs.as_ref(), keys), ids)?;
    let points: Vec<&String> = r
        .iter()
        .filter(|(_, k)| *k == Kind::Point)
        .map(|(n, _)| n)
        .collect();
    let curves: Vec<&String> = r
        .iter()
        .filter(|(_, k)| *k == Kind::Curve)
        .map(|(n, _)| n)
        .collect();
    let two_curves = |t: &str| -> Result<Value, String> {
        match curves[..] {
            [a, b] if points.is_empty() => Ok(json!({"type": t, "a": a, "b": b})),
            _ => Err(format!("{kind} needs two curves")),
        }
    };
    let value = match kind {
        "CoincidentConstraint" => match (&points[..], &curves[..]) {
            ([p, q], []) => json!({"type": "coincident", "point": p, "entity": q}),
            ([p], [c]) => json!({"type": "coincident", "point": p, "entity": c}),
            _ => return Err("a coincidence needs a point and a point or curve".to_owned()),
        },
        "HorizontalConstraint" | "VerticalConstraint" => {
            let t = if kind == "HorizontalConstraint" {
                "horizontal"
            } else {
                "vertical"
            };
            match (&points[..], &curves[..]) {
                ([], [l]) => json!({"type": t, "line": l}),
                ([a, b], []) => json!({"type": format!("{t}_points"), "a": a, "b": b}),
                _ => return Err(format!("{kind}: unexpected entities")),
            }
        }
        "HorizontalPointsConstraint" | "VerticalPointsConstraint" => {
            let t = if kind == "HorizontalPointsConstraint" {
                "horizontal_points"
            } else {
                "vertical_points"
            };
            match points[..] {
                [a, b] => json!({"type": t, "a": a, "b": b}),
                _ => return Err(format!("{kind} needs two points")),
            }
        }
        "ParallelConstraint" => two_curves("parallel")?,
        "PerpendicularConstraint" => two_curves("perpendicular")?,
        // Three points on a line (a centre line's ends and a point it
        // passes, such as the origin): the stored constraint names the
        // points, not a line. The sketch's line between two of them takes
        // the third.
        "CollinearConstraint" if curves.is_empty() && points.len() == 3 => {
            let ends = |line: &Value| -> Option<(String, String)> {
                Some((
                    line["start"].as_str()?.to_owned(),
                    line["end"].as_str()?.to_owned(),
                ))
            };
            let mut found = None;
            for (name, line) in entities {
                if line["type"] != "line" {
                    continue;
                }
                let Some((a, b)) = ends(line) else { continue };
                let others: Vec<&&String> = points
                    .iter()
                    .filter(|p| p.as_str() != a && p.as_str() != b)
                    .collect();
                if others.len() == 1
                    && points.iter().any(|p| **p == a)
                    && points.iter().any(|p| **p == b)
                {
                    // The smallest line name first, so the choice does not
                    // depend on the map's order.
                    if found
                        .as_ref()
                        .is_none_or(|(n, _): &(String, String)| name < n)
                    {
                        found = Some((name.clone(), others[0].to_string()));
                    }
                }
            }
            let (line, point) =
                found.ok_or("collinear points without a line through two of them")?;
            json!({"type": "coincident", "point": point, "entity": line})
        }
        "CollinearConstraint" => two_curves("collinear")?,
        "TangentConstraint" => two_curves("tangent")?,
        "SmoothConstraint" => two_curves("smooth")?,
        "EqualConstraint" => two_curves("equal")?,
        "ConcentricConstraint" => two_curves("concentric")?,
        "MidPointConstraint" => match (&points[..], &curves[..]) {
            ([p], [c]) => json!({"type": "midpoint", "point": p, "curve": c}),
            _ => return Err("a midpoint needs a point and a curve".to_owned()),
        },
        "SymmetryConstraint" => {
            // The axis is the last entity (the decoder's order and the
            // external dumps' symmetryLine).
            let (axis, rest) = r.split_last().ok_or("no entities")?;
            match rest {
                [(a, ka), (b, kb)] if axis.1 == Kind::Curve && ka == kb => {
                    json!({"type": "symmetric", "a": a, "b": b, "axis": axis.0})
                }
                _ => return Err("a symmetry needs two entities and a line".to_owned()),
            }
        }
        _ => unreachable!("checked above"),
    };
    Ok(Some(value))
}

/// The point at which a tangent or smooth relation of the file holds
/// (mitcad#4377), for its `at`: its tangency bytes (`_f3d.tangency`) name
/// the stored start or end of each of its two curves (`curveOne` and
/// `curveTwo`, the stored order); where those two ends are one point, or
/// two within the import's tolerance, that point (the first curve's). None
/// without the bytes, for a whole circle (it has no ends: the relation
/// holds where the curves touch, as before) and where the named ends are
/// apart (no contact at the ends). The direction byte is not needed: the
/// side a tangent keeps follows the sketch's geometry when it is added,
/// and that is the file's, where the byte was written.
fn tangent_contact(
    c: &SketchConstraint,
    curves: &[SketchCurve],
    ids: &Ids,
    at: &HashMap<u32, [f64; 2]>,
) -> Option<String> {
    let &[first, second, _] = c.f3d.as_ref()?.tangency.as_deref()? else {
        return None;
    };
    let members = refs(c.refs.as_ref(), &["curveOne", "curveTwo"]);
    let [RefOf::Local(one), RefOf::Local(two)] = &members[..] else {
        return None;
    };
    let end = |curve: &str, start: u8| -> Option<String> {
        let k = curves.iter().find(|k| k.id.as_deref() == Some(curve))?;
        opt(if start == 1 {
            &k.start_sketch_point
        } else {
            &k.end_sketch_point
        })
    };
    let place = |point: &str| match ids.get(point)? {
        (n, Kind::Point) => at.get(&n).copied(),
        _ => None,
    };
    let (a, b) = (end(one, first)?, end(two, second)?);
    if a != b {
        let (pa, pb) = (place(&a)?, place(&b)?);
        if (pa[0] - pb[0]).hypot(pa[1] - pb[1]) > SHARED_END_TOLERANCE {
            return None;
        }
    }
    ids.name(&a).filter(|n| n.starts_with('p'))
}

/// A distance between a line of the sketch and a planar face outside it
/// (mitcad#3697), or with `point` between a point of the sketch and a
/// planar face or a construction plane (mitcad#3699): the line or point,
/// the file's distance and the dimension without the face's side, which the
/// replay adds once it has found the face or plane.
fn face_dimension(
    d: &SketchDimension,
    ids: &Ids,
    params: &ParamMap,
    entities: &HashMap<String, &Value>,
    point: bool,
) -> Result<FaceDimension, String> {
    let (kind, keys) = if point {
        (
            "SketchDistanceBetweenPointAndSurfaceDimension",
            ["point", "surface"],
        )
    } else {
        (
            "SketchDistanceBetweenLineAndPlanarSurfaceDimension",
            ["line", "planarSurface"],
        )
    };
    let all = refs(d.refs.as_ref(), &keys);
    let own: Vec<RefOf> = all
        .iter()
        .filter(|r| matches!(r, RefOf::Local(_)))
        .cloned()
        .collect();
    if all.len() != 2 || own.len() != 1 {
        return Err(if point {
            "a distance to a face or plane needs a point of the sketch and the face or plane"
        } else {
            "a distance to a face needs a line of the sketch and the face"
        }
        .to_owned());
    }
    let entity = match (&resolve(&own, ids)?[..], point) {
        ([(c, Kind::Curve)], false) if entities.get(c).is_some_and(|e| e["type"] == "line") => {
            c.clone()
        }
        ([(p, Kind::Point)], true) => p.clone(),
        (_, false) => return Err("a distance to a face needs a line of the sketch".to_owned()),
        (_, true) => {
            return Err("a distance to a face or plane needs a point of the sketch".to_owned());
        }
    };
    let parameter = d.parameter.clone().flatten();
    let distance = parameter
        .as_ref()
        .and_then(Reference::parameter)
        .and_then(|p| p.value)
        .or(d.value)
        .map(mm)
        .ok_or("the file stores no distance")?;
    let value = if point {
        json!({"type": "point_line_distance", "point": entity})
    } else {
        json!({"type": "line_distance", "b": entity})
    };
    let value = finish(d, kind, params, value)?;
    Ok(FaceDimension {
        id: d.id.clone().unwrap_or_else(|| "?".to_owned()),
        entity,
        point,
        distance,
        value,
        surface: named_surface(d.refs.as_ref(), keys[1]),
    })
}

/// The face or construction plane the API's dump names under `key`
/// (mitcad#3699); None for the stream decoder's undecoded reference.
fn named_surface(
    map: Option<&std::collections::BTreeMap<String, RefValue>>,
    key: &str,
) -> Option<NamedSurface> {
    let (datum, geometry) = match map?.get(key)? {
        RefValue::Ref(Reference::ConstructionPlane(c)) => (true, c.geometry.as_ref()),
        RefValue::Ref(Reference::Face(f)) => (false, f.geometry.as_ref()),
        _ => return None,
    };
    let plane = geometry
        .filter(|g| g.geometry_type.as_deref() == Some("Plane"))
        .and_then(|g| Some((crate::geom::mm3(g.origin?), unit(g.normal?)?)));
    Some(NamedSurface { datum, plane })
}

/// A dimension as the file has it: driving with its value, or driven.
fn dimension(
    d: &SketchDimension,
    ids: &Ids,
    params: &ParamMap,
    entities: &HashMap<String, &Value>,
    at: &HashMap<u32, [f64; 2]>,
) -> Result<Value, String> {
    let Some(kind) = d.dimension_type.as_deref() else {
        return Err("dimension type not decoded".to_owned());
    };
    let keys: &[&str] = match kind {
        "SketchLinearDimension" => &["entityOne", "entityTwo"],
        "SketchOffsetDimension" => &["line", "entityTwo"],
        "SketchAngularDimension" => &["lineOne", "lineTwo"],
        "SketchRadialDimension" | "SketchDiameterDimension" => &["entity"],
        "SketchEllipseMajorRadiusDimension" | "SketchEllipseMinorRadiusDimension" => &["ellipse"],
        "SketchLinearDiameterDimension" => &["line", "entityTwo"],
        "SketchArcLengthDimension" => &["arc"],
        "SketchTangentDistanceDimension" => &["circleOrArc", "entityOne"],
        other => return Err(format!("{other} is not supported")),
    };
    let r = resolve(&refs(d.refs.as_ref(), keys), ids)?;
    let points: Vec<&String> = r
        .iter()
        .filter(|(_, k)| *k == Kind::Point)
        .map(|(n, _)| n)
        .collect();
    let curves: Vec<&String> = r
        .iter()
        .filter(|(_, k)| *k == Kind::Curve)
        .map(|(n, _)| n)
        .collect();
    let orientation = d
        .props
        .as_ref()
        .and_then(|p| p.get("orientation"))
        .and_then(Value::as_str)
        .unwrap_or("AlignedDimensionOrientation");
    let value = match kind {
        "SketchLinearDimension" => match (&points[..], &curves[..]) {
            ([a, b], []) => match orientation {
                "HorizontalDimensionOrientation" => axis_distance(d, 0, a, b, at),
                "VerticalDimensionOrientation" => axis_distance(d, 1, a, b, at),
                _ => json!({"type": "distance", "a": a, "b": b}),
            },
            ([], [l]) => json!({"type": "length", "line": l}),
            ([p], [l]) => json!({"type": "point_line_distance", "point": p, "line": l}),
            _ => return Err("a linear dimension of unexpected entities".to_owned()),
        },
        "SketchOffsetDimension" => match (&points[..], &curves[..]) {
            ([], [a, b]) => json!({"type": "line_distance", "a": a, "b": b}),
            ([p], [l]) => json!({"type": "point_line_distance", "point": p, "line": l}),
            _ => return Err("an offset dimension of unexpected entities".to_owned()),
        },
        "SketchAngularDimension" => match curves[..] {
            [a, b] => {
                let mut angle = json!({"type": "angle", "a": a, "b": b});
                if let Some([reverse_a, reverse_b]) = angle_side(d, a, b, entities, at) {
                    angle["reverse_a"] = json!(reverse_a);
                    angle["reverse_b"] = json!(reverse_b);
                }
                angle
            }
            _ => return Err("an angle needs two lines".to_owned()),
        },
        "SketchRadialDimension" | "SketchDiameterDimension" => match curves[..] {
            [c] => {
                let t = if kind == "SketchRadialDimension" {
                    "radius"
                } else {
                    "diameter"
                };
                json!({"type": t, "curve": c})
            }
            _ => return Err(format!("{kind} needs one curve")),
        },
        "SketchEllipseMajorRadiusDimension" | "SketchEllipseMinorRadiusDimension" => {
            match curves[..] {
                [c] => {
                    let t = if kind.contains("Major") {
                        "major_radius"
                    } else {
                        "minor_radius"
                    };
                    json!({"type": t, "ellipse": c})
                }
                _ => return Err(format!("{kind} needs an ellipse")),
            }
        }
        "SketchLinearDiameterDimension" => match (&points[..], &curves[..]) {
            ([p], [axis]) => json!({"type": "linear_diameter", "axis": axis, "entity": p}),
            ([], [axis, other]) => {
                json!({"type": "linear_diameter", "axis": axis, "entity": other})
            }
            _ => return Err("a linear diameter of unexpected entities".to_owned()),
        },
        "SketchArcLengthDimension" => match curves[..] {
            [c] => json!({"type": "arc_length", "arc": c}),
            _ => return Err("an arc length needs an arc".to_owned()),
        },
        // The gap between a circle or arc and a line, another circle or arc
        // (mitcad#3962) or a point (the entities come in either order), on
        // the side where the file's geometry has the file's value.
        "SketchTangentDistanceDimension" => {
            let round = |c: &&String| {
                entities
                    .get(c.as_str())
                    .is_some_and(|e| matches!(e["type"].as_str(), Some("circle" | "arc")))
            };
            let line = |c: &&String| {
                entities
                    .get(c.as_str())
                    .is_some_and(|e| e["type"] == "line")
            };
            let value = stored_value(d);
            let mut v = match (&points[..], &curves[..]) {
                ([], [a, b]) if round(a) && line(b) => {
                    tangent_line_distance(a, b, value, entities, at)
                }
                ([], [a, b]) if line(a) && round(b) => {
                    tangent_line_distance(b, a, value, entities, at)
                }
                ([], [a, b]) if round(a) && round(b) => {
                    tangent_circle_distance(a, b, value, entities, at)
                }
                ([p], [c]) if round(c) => tangent_point_distance(c, p, value, entities, at),
                _ => {
                    return Err(
                        "a tangent distance needs a circle or arc and a line, a circle, an arc \
                         or a point"
                            .to_owned(),
                    );
                }
            };
            // The near side is the default, not written.
            if v["side"] == "outside"
                && let Some(o) = v.as_object_mut()
            {
                o.remove("side");
            }
            v
        }
        _ => unreachable!("checked above"),
    };
    finish(d, kind, params, value)
}

/// The value the file stores for a dimension, mm: its parameter's value,
/// else its own (as the file has it for a driven one).
fn stored_value(d: &SketchDimension) -> Option<f64> {
    d.parameter
        .clone()
        .flatten()
        .as_ref()
        .and_then(Reference::parameter)
        .and_then(|p| p.value)
        .or(d.value)
        .map(mm)
}

/// Traces the file's sketch points and curve ends that lie off the sketch's
/// plane (more than 1e-6 mm along its normal, `MITCAD_IMPORT_TRACE`): the
/// import keeps their x and y (mitcad#4176).
pub fn trace_off_plane(detail: &SketchDetail) {
    if !crate::tracing() {
        return;
    }
    let off = |p: Vec3| mm(p[2]).abs() > 1e-6;
    let at = |p: Vec3| [mm(p[0]), mm(p[1]), mm(p[2])];
    for p in detail.points.as_deref().unwrap_or(&[]) {
        if let Some(xyz) = p.xyz.filter(|p| off(*p)) {
            eprintln!(
                "import:   point {} off the sketch's plane at {:?} (fixed {:?}, reference {:?})",
                p.id.as_deref().unwrap_or("?"),
                at(xyz),
                p.is_fixed,
                p.is_reference
            );
        }
    }
    for c in detail.curves.as_deref().unwrap_or(&[]) {
        let Some(g) = c.geometry.as_ref() else {
            continue;
        };
        let ends = [g.start_point, g.end_point, g.center];
        if ends.iter().flatten().any(|p| off(*p)) {
            eprintln!(
                "import:   curve {} {} off the sketch's plane: start {:?} end {:?} center {:?} (linked {:?}, construction {:?}, points {:?} {:?})",
                c.id.as_deref().unwrap_or("?"),
                c.curve_type.as_deref().unwrap_or("?"),
                g.start_point.map(at),
                g.end_point.map(at),
                g.center.map(at),
                c.is_linked,
                c.is_construction,
                c.start_sketch_point,
                c.end_sketch_point
            );
        }
    }
}

/// Heights (mm) off the sketch's plane closer than this are one height: an
/// offset dimension between them measures in the plane.
const SAME_HEIGHT: f64 = 1e-7;

/// The heights (mm, along the sketch's normal in the file's sketch space)
/// of the file's points and of its lines that run parallel to the sketch's
/// plane, by their Mitcad ids (mitcad#4123). A linked line of an edge off
/// the plane keeps the edge's height there; the sketch's own curves lie in
/// the plane. A line that leans out of the plane has none.
fn heights(detail: &SketchDetail, ids: &Ids) -> HashMap<String, f64> {
    let mut out = HashMap::new();
    for p in detail.points.as_deref().unwrap_or(&[]) {
        if let (Some(name), Some(at)) = (p.id.as_deref().and_then(|id| ids.name(id)), p.xyz) {
            out.insert(name, mm(at[2]));
        }
    }
    for c in detail.curves.as_deref().unwrap_or(&[]) {
        if c.curve_type.as_deref() != Some("SketchLine") {
            continue;
        }
        let Some(g) = c.geometry.as_ref() else {
            continue;
        };
        let (Some(s), Some(e)) = (g.start_point, g.end_point) else {
            continue;
        };
        if (mm(s[2]) - mm(e[2])).abs() > SAME_HEIGHT {
            continue;
        }
        if let Some(name) = c.id.as_deref().and_then(|id| ids.name(id)) {
            out.insert(name, mm(s[2] + e[2]) / 2.0);
        }
    }
    out
}

/// An offset dimension between two lines, or a point and a line, at
/// different heights off the sketch's plane (mitcad#4123: a linked line of
/// an edge that lies 0.046 mm off the plane, dimensioned 0.5 mm from a line
/// of the sketch). The file keeps the distance in space between them, the
/// lines both parallel to the plane: their distance in the plane is
/// `sqrt(value² − h²)` for the height `h` between them, which MitCad's
/// `line_distance` and `point_line_distance` (distances in the plane)
/// hold. The value becomes that expression of the file's parameter
/// (`sqrt((d16)^2 - (0.0457 mm)^2)`), or that number. Returns the height;
/// None (the dimension as it was) where both lie at one height, the
/// dimension is driven, or the file's value does not reach across the
/// height.
fn offset_in_space(
    value: &mut Value,
    heights: &HashMap<String, f64>,
    stored: Option<f64>,
) -> Option<f64> {
    let (a, b) = match value["type"].as_str()? {
        "line_distance" => ("a", "b"),
        "point_line_distance" => ("point", "line"),
        _ => return None,
    };
    let height = |key: &str| heights.get(value[key].as_str()?).copied();
    let h = (height(a)? - height(b)?).abs();
    hold_in_space(value, h, stored)
}

/// An aligned distance between two points (`distance`), or a line's
/// length (`length`), whose ends lie at different heights off the sketch's
/// plane (mitcad#4176: a sketch on a slanted construction plane whose own
/// line runs from a point 20.8 mm below the plane to one 10.0 mm below it,
/// its 40 mm length dimensioned between the two). The file keeps the
/// distance in space between the ends, where MitCad's `distance` and
/// `length` measure in the plane (the import keeps a point's x and y): the
/// value becomes the one in the plane, `sqrt(value² − h²)` for the height
/// `h` between the ends, as [`offset_in_space`] does for offsets. Returns
/// the height; None (the dimension as it was) where both ends lie at one
/// height, the dimension is driven, or the file's value does not reach
/// across the height. A horizontal or vertical distance measures along the
/// sketch's axes and stays as it is.
fn linear_in_space(
    value: &mut Value,
    heights: &HashMap<String, f64>,
    entities: &HashMap<String, &Value>,
    stored: Option<f64>,
) -> Option<f64> {
    let h = linear_height(value, heights, entities)?;
    hold_in_space(value, h, stored)
}

fn linear_height(
    value: &Value,
    heights: &HashMap<String, f64>,
    entities: &HashMap<String, &Value>,
) -> Option<f64> {
    let (a, b) = match value["type"].as_str()? {
        "distance" => (value["a"].as_str()?, value["b"].as_str()?),
        "length" => {
            let line = entities.get(value["line"].as_str()?)?;
            if line["type"] != "line" {
                return None;
            }
            (line["start"].as_str()?, line["end"].as_str()?)
        }
        _ => return None,
    };
    Some((heights.get(a)? - heights.get(b)?).abs())
}

/// The value in the plane of a dimension the file measures in space across
/// the height `h` (mm): `sqrt(value² − h²)` of the file's parameter, or of
/// its number. None (the value as it was) where `h` is within
/// [`SAME_HEIGHT`], the dimension has no value (driven), or the file's
/// value does not reach across the height.
fn hold_in_space(value: &mut Value, h: f64, stored: Option<f64>) -> Option<f64> {
    if h <= SAME_HEIGHT || stored.is_some_and(|v| v.abs() <= h) {
        return None;
    }
    let in_plane = match value.get("value")? {
        Value::String(s) => {
            // The file's value must reach across the height.
            stored?;
            let h = mitcad_model::expr::value_to_expression(h, mitcad_model::expr::Unit::MM);
            json!(format!("sqrt(({s})^2 - ({h})^2)"))
        }
        Value::Number(n) => {
            let v = n.as_f64()?;
            if v.abs() <= h {
                return None;
            }
            json!((v * v - h * h).sqrt().copysign(v))
        }
        _ => return None,
    };
    value["value"] = in_plane;
    Some(h)
}

/// A translated point's place, mm, by its Mitcad id.
fn place_of(point: &str, at: &HashMap<u32, [f64; 2]>) -> Option<[f64; 2]> {
    let n = point.strip_prefix('p')?.parse::<u32>().ok()?;
    at.get(&n).copied()
}

/// A translated circle's or arc's centre and radius, mm.
fn circle_of(
    curve: &str,
    entities: &HashMap<String, &Value>,
    at: &HashMap<u32, [f64; 2]>,
) -> Option<([f64; 2], f64)> {
    let e = entities.get(curve)?;
    let point = |key: &str| place_of(e[key].as_str()?, at);
    let centre = point("center")?;
    let radius = match e["type"].as_str()? {
        "circle" => e["radius"].as_f64()?,
        "arc" => {
            let s = point("start")?;
            (s[0] - centre[0]).hypot(s[1] - centre[1])
        }
        _ => return None,
    };
    Some((centre, radius))
}

/// Of the sides a tangent dimension can measure, each with what it measures
/// where the file has its geometry (mm), the one nearest to the file's
/// value (mitcad#3962); the first one (the near side, `outside`) when the
/// file gives no value or the geometry is not known. A tie keeps the
/// earlier one.
fn tangent_side<'a>(sides: &[(&'a str, Option<f64>)], value: Option<f64>) -> &'a str {
    let Some(value) = value else {
        return sides[0].0;
    };
    sides
        .iter()
        .filter_map(|(side, m)| Some((*side, (m.as_ref()? - value).abs())))
        .fold(None, |best: Option<(&str, f64)>, (side, off)| match best {
            Some((_, b)) if b <= off => best,
            _ => Some((side, off)),
        })
        .map_or(sides[0].0, |(side, _)| side)
}

/// A `tangent_distance` from the circle or arc `circle` to the line
/// `line`: the gap to its near side (`outside`), the depth of a circle the
/// line cuts (`inside`) or to its far side (`far`), whichever the file's
/// geometry gives the file's value with.
fn tangent_line_distance(
    circle: &str,
    line: &str,
    value: Option<f64>,
    entities: &HashMap<String, &Value>,
    at: &HashMap<u32, [f64; 2]>,
) -> Value {
    let apart = circle_line_apart(circle, line, entities, at);
    let side = tangent_side(
        &[
            ("outside", apart.map(|(d, r)| d - r)),
            ("inside", apart.map(|(d, r)| r - d)),
            ("far", apart.map(|(d, r)| d + r)),
        ],
        value,
    );
    json!({"type": "tangent_distance", "circle": circle, "line": line, "side": side})
}

/// The distance of a circle's or arc's centre from a line's infinite
/// extension, and the radius, mm.
fn circle_line_apart(
    circle: &str,
    line: &str,
    entities: &HashMap<String, &Value>,
    at: &HashMap<u32, [f64; 2]>,
) -> Option<(f64, f64)> {
    let (c, r) = circle_of(circle, entities, at)?;
    let l = entities.get(line)?;
    let s = place_of(l["start"].as_str()?, at)?;
    let e = place_of(l["end"].as_str()?, at)?;
    let (dx, dy) = (e[0] - s[0], e[1] - s[1]);
    let length = dx.hypot(dy);
    if length <= 1e-12 {
        return None;
    }
    Some((((c[0] - s[0]) * dy - (c[1] - s[1]) * dx).abs() / length, r))
}

/// A `tangent_circle_distance` between the circles or arcs `a` and `b`
/// (mitcad#3962): between their near sides outside each other
/// (`outside`), one within the other (`inside`), between their far sides
/// (`far`) or from one's near side to the other's far side (`near_far`,
/// the near one first), whichever the file's geometry gives the file's
/// value with.
fn tangent_circle_distance(
    a: &str,
    b: &str,
    value: Option<f64>,
    entities: &HashMap<String, &Value>,
    at: &HashMap<u32, [f64; 2]>,
) -> Value {
    let pair = circle_of(a, entities, at).zip(circle_of(b, entities, at));
    let measure = |f: fn(f64, f64, f64) -> f64| {
        pair.map(|((ca, ra), (cb, rb))| f((cb[0] - ca[0]).hypot(cb[1] - ca[1]), ra, rb))
    };
    let side = tangent_side(
        &[
            ("outside", measure(|d, ra, rb| d - ra - rb)),
            ("inside", measure(|d, ra, rb| (ra - rb).abs() - d)),
            ("far", measure(|d, ra, rb| d + ra + rb)),
            ("near_far", measure(|d, ra, rb| d - ra + rb)),
            ("far_near", measure(|d, ra, rb| d + ra - rb)),
        ],
        value,
    );
    match side {
        // `b`'s near side to `a`'s far side: `b` goes first.
        "far_near" => json!({"type": "tangent_circle_distance", "a": b, "b": a,
                             "side": "near_far"}),
        _ => json!({"type": "tangent_circle_distance", "a": a, "b": b, "side": side}),
    }
}

/// A `tangent_point_distance` from the circle or arc `circle` to the point
/// `point` (mitcad#3962): from its near side to a point outside it
/// (`outside`), to one inside (`inside`) or from its far side (`far`),
/// whichever the file's geometry gives the file's value with.
fn tangent_point_distance(
    circle: &str,
    point: &str,
    value: Option<f64>,
    entities: &HashMap<String, &Value>,
    at: &HashMap<u32, [f64; 2]>,
) -> Value {
    let apart = circle_of(circle, entities, at)
        .zip(place_of(point, at))
        .map(|((c, r), p)| ((p[0] - c[0]).hypot(p[1] - c[1]), r));
    let side = tangent_side(
        &[
            ("outside", apart.map(|(d, r)| d - r)),
            ("inside", apart.map(|(d, r)| r - d)),
            ("far", apart.map(|(d, r)| d + r)),
        ],
        value,
    );
    json!({"type": "tangent_point_distance", "circle": circle, "point": point, "side": side})
}

/// A dimension's text position and its value: driving with the file's
/// parameter or value, or driven with the file's parameter as its
/// reference.
fn finish(
    d: &SketchDimension,
    kind: &str,
    params: &ParamMap,
    mut value: Value,
) -> Result<Value, String> {
    if let Some(t) = d.text_position {
        value["text"] = json!(xy(t));
    }
    match driving_value(d, kind, params)? {
        Some(v) => {
            // An ellipse's dimension that holds the whole axis: its radius
            // is half.
            let axis = d.f3d.as_ref().and_then(|f| f.axis_length).unwrap_or(false);
            value["value"] = match (axis, v) {
                (true, Value::String(s)) => json!(format!("({s}) / 2")),
                (true, v) => json!(v.as_f64().unwrap_or(0.0) / 2.0),
                (false, v) => v,
            }
        }
        None => {
            value["driven"] = json!(true);
            // The file's parameter of a driven dimension is its reference
            // (mitcad#250), not a parameter of its own.
            if let Some(name) = driven_parameter(d, params) {
                value["reference"] = json!(name);
            }
        }
    }
    Ok(value)
}

/// The side of an angle dimension between the lines `a` and `b`
/// (mitcad#296): of the four sectors the lines' extensions make, the one
/// the file shows its value in when that sector's angle is the file's
/// value, else the neighbouring one nearer to it when the supplement is
/// (the file's points are where its value holds). None when the file gives
/// no value or neither angle is it (the model then takes the angle closer
/// to the value, as for sketches stored without a side).
fn angle_side(
    d: &SketchDimension,
    a: &str,
    b: &str,
    entities: &HashMap<String, &Value>,
    at: &HashMap<u32, [f64; 2]>,
) -> Option<[bool; 2]> {
    let ends = |line: &str| {
        let e = entities.get(line)?;
        let point = |key: &str| {
            let n = e[key].as_str()?.strip_prefix('p')?.parse::<u32>().ok()?;
            at.get(&n).copied()
        };
        Some((point("start")?, point("end")?))
    };
    // The sector the file stores (mitcad#4377); the text's place only for
    // a file without it.
    let stored = d.f3d.as_ref().and_then(|f| f.angular.as_ref());
    if let (Some(m), Some(la), Some(lb)) = (stored, ends(a), ends(b))
        && let Some(side) = stored_angle_side(m, la, lb)
    {
        if crate::tracing() {
            eprintln!(
                "import:   angle {a} {b}: stored quadrant {:?} (arc in sector {:?}, word {:?}, {:.4} deg) -> {side:?}",
                m.quadrant,
                stored_arc_sector(m),
                m.quadrant_word,
                m.angle.unwrap_or(f64::NAN).to_degrees()
            );
        }
        return Some(side);
    }
    let parameter = d.parameter.clone().flatten();
    let value = parameter
        .as_ref()
        .and_then(Reference::parameter)
        .and_then(|p| p.value)
        .or(d.value)?;
    let side = mitcad_model::sketch::geometry::angle_side_for(
        ends(a)?,
        ends(b)?,
        value,
        d.text_position.map(xy),
        1e-3,
    );
    if crate::tracing() {
        eprintln!(
            "import:   angle {a} {b}: value {value} (parameter {:?}, stored {:?}), ends {:?} {:?}, text {:?} -> {side:?}",
            parameter
                .as_ref()
                .and_then(Reference::parameter)
                .and_then(|p| p.value),
            d.value,
            ends(a),
            ends(b),
            d.text_position
        );
    }
    side
}

/// The sector of a stored angular measurement ([`AngularMeasurement`]) its
/// arc point lies in, numbered as its quadrant (0 between `P0 - P1` and
/// `P2 - P3`, 1 with `P0 - P1` reversed, 2 with both, 3 with `P2 - P3`
/// reversed), from its own points alone: for a trace (mitcad#4546) that
/// sets each file's quadrant against where its arc is drawn. None for
/// parallel lines or an arc point on a line.
fn stored_arc_sector(m: &AngularMeasurement) -> Option<u32> {
    use mitcad_model::sketch::geometry as g;
    let points: Vec<[f64; 2]> = m.points.as_ref()?.iter().map(|&p| xy(p)).collect();
    let &[p0, p1, p2, p3] = &points[..] else {
        return None;
    };
    let (u, w) = (g::sub(p0, p1), g::sub(p2, p3));
    let det = g::cross(u, w);
    if det.abs() <= 1e-12 {
        return None;
    }
    // The corner: p1 + s u = p3 + t w.
    let s = g::cross(g::sub(p3, p1), w) / det;
    let corner = [p1[0] + s * u[0], p1[1] + s * u[1]];
    // The arc point as alpha u + beta w from the corner.
    let r = g::sub(xy(m.arc_point?), corner);
    let (alpha, beta) = (g::cross(r, w) / det, g::cross(u, r) / det);
    if alpha.abs() <= 1e-12 || beta.abs() <= 1e-12 {
        return None;
    }
    Some(match (alpha > 0.0, beta > 0.0) {
        (true, true) => 0,
        (false, true) => 1,
        (false, false) => 2,
        (true, false) => 3,
    })
}

/// Traces (`MITCAD_IMPORT_TRACE`) a tangency relation's stored bytes
/// (`_f3d.tangency`) and the constraint the replay makes of it, with the
/// `at` its ends gave (mitcad#4546: whether a sketch needs the direction
/// byte).
fn trace_tangency(c: &SketchConstraint, v: &Value) {
    if !crate::tracing() {
        return;
    }
    if let Some(bytes) = c.f3d.as_ref().and_then(|f| f.tangency.as_ref()) {
        eprintln!(
            "import:   tangency {}: bytes {bytes:?} -> {} at {}",
            c.id.as_deref().unwrap_or("?"),
            v["type"].as_str().unwrap_or("?"),
            v["at"].as_str().unwrap_or("-")
        );
    }
}

/// Traces (`MITCAD_IMPORT_TRACE`) the points of a sketch the file fixes
/// other than its origin, with their place (mm), to set against the
/// decoder's lanes of them (mitcad#4546).
pub fn trace_fixed_points(detail: &SketchDetail) {
    if !crate::tracing() {
        return;
    }
    for p in detail.points.as_deref().unwrap_or(&[]) {
        if p.is_fixed == Some(true)
            && let Some(at) = p.xyz.filter(|a| mm(a[0]).abs() + mm(a[1]).abs() > 1e-9)
        {
            eprintln!(
                "import:   fixed point {} at [{:.4}, {:.4}] mm",
                p.id.as_deref().unwrap_or("?"),
                mm(at[0]),
                mm(at[1])
            );
        }
    }
}

/// The side of an angle dimension between the lines `a` and `b` (start,
/// end, mm) from the measurement the file stores (mitcad#4377,
/// [`AngularMeasurement`]): its points `P0 - P1` and `P2 - P3` lie along the
/// two lines (in either order), its quadrant says which of them the angle's
/// rays reverse (0 neither, 1 the first, 2 both, 3 the second: the sectors
/// in turn round the corner), and of that side and the one opposite it
/// (the same angle) the one the stored arc point is in. None when the
/// points do not lie along the lines (to 1e-4 rad) or are one place.
fn stored_angle_side(
    m: &AngularMeasurement,
    a: ([f64; 2], [f64; 2]),
    b: ([f64; 2], [f64; 2]),
) -> Option<[bool; 2]> {
    use mitcad_model::sketch::geometry as g;
    let quadrant = m.quadrant?;
    let points: Vec<[f64; 2]> = m.points.as_ref()?.iter().map(|&p| xy(p)).collect();
    let &[p0, p1, p2, p3] = &points[..] else {
        return None;
    };
    let (u, w) = (g::sub(p0, p1), g::sub(p2, p3));
    let (da, db) = (g::sub(a.1, a.0), g::sub(b.1, b.0));
    if [u, w, da, db].iter().any(|v| g::norm(*v) <= 1e-9) {
        return None;
    }
    let along = |x: [f64; 2], y: [f64; 2]| g::cross(g::unit(x), g::unit(y)).abs() <= 1e-4;
    let (flip_u, flip_w) = match quadrant {
        0 => (false, false),
        1 => (true, false),
        2 => (true, true),
        _ => (false, true),
    };
    // Whether each line's ray runs against its own direction.
    let ray = |v: [f64; 2], line: [f64; 2], flip: bool| (g::dot(v, line) < 0.0) != flip;
    let side = if along(u, da) && along(w, db) {
        [ray(u, da, flip_u), ray(w, db, flip_w)]
    } else if along(u, db) && along(w, da) {
        [ray(w, da, flip_w), ray(u, db, flip_u)]
    } else {
        return None;
    };
    let opposite = [!side[0], !side[1]];
    let arc = m.arc_point.map(xy);
    Some(match arc.and_then(|at| g::angle_side_at(a, b, at)) {
        Some(s) if s == opposite => opposite,
        _ => side,
    })
}

/// A horizontal (`axis` 0) or vertical (`axis` 1) distance between the
/// points `a` and `b` (mitcad#3767). The file keeps such a dimension's
/// sign: a negative value (`Overhang - WallThk - 0.25 mm`, -3.25 mm) puts
/// the points the other way round, and a change of its parameters may move
/// the point across. The model's plain form holds a distance that is never
/// negative and refuses such a value, so a dimension with a negative value
/// comes in signed (`b - a` is the value itself), its points ordered so
/// that the file's points meet it: `b - a` has the value's sign where the
/// points are apart along the axis, else the file's order is kept. A
/// dimension whose value is not negative keeps the plain form.
fn axis_distance(
    d: &SketchDimension,
    axis: usize,
    a: &str,
    b: &str,
    at: &HashMap<u32, [f64; 2]>,
) -> Value {
    let t = if axis == 0 {
        "horizontal_distance"
    } else {
        "vertical_distance"
    };
    let value = d
        .parameter
        .clone()
        .flatten()
        .as_ref()
        .and_then(Reference::parameter)
        .and_then(|p| p.value)
        .or(d.value);
    let Some(value) = value.filter(|v| *v < 0.0) else {
        return json!({"type": t, "a": a, "b": b});
    };
    let place = |p: &str| {
        let n = p.strip_prefix('p')?.parse::<u32>().ok()?;
        at.get(&n).map(|xy| xy[axis])
    };
    // The file's points the other way round: `a - b` is the value.
    let swapped = match (place(a), place(b)) {
        (Some(pa), Some(pb)) => (pb - pa) * mm(value) < 0.0,
        _ => false,
    };
    let (a, b) = if swapped { (b, a) } else { (a, b) };
    json!({"type": t, "a": a, "b": b, "signed": true})
}

/// The value of a driving dimension: its parameter by its Mitcad name
/// (negated for a concentric circle dimension with a negative value),
/// else its value; None for a driven dimension.
fn driving_value(
    d: &SketchDimension,
    kind: &str,
    params: &ParamMap,
) -> Result<Option<Value>, String> {
    let parameter = d.parameter.clone().flatten();
    if d.is_driving == Some(false) {
        return Ok(None);
    }
    let Some(p) = parameter.as_ref().and_then(Reference::parameter) else {
        return Ok(None);
    };
    let v = p.value;
    let negate = kind == "SketchConcentricCircleDimension" && v.is_some_and(|v| v < 0.0);
    let name = p.name.as_deref().unwrap_or_default();
    Ok(Some(match params.get(name) {
        Some(mitcad) if negate => json!(format!("-({mitcad})")),
        Some(mitcad) => json!(mitcad),
        None => {
            let v = v.ok_or("its parameter has no value")?;
            let v = if negate { -v } else { v };
            let angle = matches!(kind, "SketchAngularDimension");
            json!(if angle { v } else { mm(v) })
        }
    }))
}

/// The Mitcad name of the parameter the file has for a dimension it keeps
/// driven (mitcad#250); None for a driving one or one without a parameter
/// that was created.
fn driven_parameter(d: &SketchDimension, params: &ParamMap) -> Option<String> {
    if d.is_driving != Some(false) {
        return None;
    }
    let parameter = d.parameter.clone().flatten()?;
    let name = parameter.parameter()?.name.clone()?;
    params.get(&name).map(str::to_owned)
}

/// The sketch's texts that follow the text parameters the file made for
/// them (mitcad#664), as the definition's `text_values`: each parameter of
/// `params` (the text's number in its role and its Mitcad name, see
/// [`ParamMap::texts_of`]) goes to the text its role numbers when that
/// text's string is the parameter's text, else to the only other text with
/// that string; `text_of` gives a parameter's text. A parameter whose text
/// no text has is left alone, so a text never changes on import.
pub(crate) fn text_values(
    parts: &SketchParts,
    params: &[(Option<usize>, String)],
    text_of: &dyn Fn(&str) -> Option<String>,
) -> Vec<Value> {
    let mut used: Vec<&str> = Vec::new();
    let mut out = Vec::new();
    for (number, name) in params {
        let Some(value) = text_of(name).filter(|v| !v.is_empty()) else {
            continue;
        };
        let free = |(_, id, string): &&(usize, String, String)| {
            *string == value && !used.contains(&id.as_str())
        };
        let numbered = number
            .and_then(|n| n.checked_sub(1))
            .and_then(|i| parts.text_ids.iter().find(|(index, _, _)| *index == i))
            .filter(|t| free(t));
        let found = numbered.or_else(|| {
            let mut same = parts.text_ids.iter().filter(|t| free(t));
            let first = same.next();
            if same.next().is_none() { first } else { None }
        });
        if let Some((_, id, _)) = found {
            used.push(id);
            out.push(json!({"text": id, "value": name}));
        }
    }
    out
}

/// A sketch definition without its texts' text parameters (mitcad#664):
/// an import falls back on it when the model refuses one.
pub(crate) fn without_text_values(def: &Value) -> Value {
    let mut def = def.clone();
    if let Some(map) = def.as_object_mut() {
        map.remove("text_values");
    }
    def
}

/// A sketch text (SCHEMA.md `Text`): content, height, position, angle,
/// font; `textStyle` bits bold (1) and italic (2) (underline, 4, has no
/// outline); the flips; and from its `definition` a multi-line text's
/// frame (its rectangle's corners), alignment and character spacing, or a
/// text along or fitted on a sketch curve. A text nothing places is an
/// error that says why (mitcad#5379): a text along a path whose path did
/// not come in, without a stored position, would stand at the sketch's
/// origin.
fn text(
    t: &Value,
    n: u32,
    ids: &Ids,
    entities: &[Value],
    positions: &HashMap<u32, [f64; 2]>,
) -> Result<Value, String> {
    let text = t["text"].as_str().ok_or("text not decoded")?;
    let height = t["height"].as_f64().ok_or("text height not decoded")?;
    let on_path = matches!(
        t["definition"]["_type"].as_str(),
        Some("AlongPathTextDefinition" | "FitOnPathTextDefinition")
    );
    // The path a text along a curve follows, where that curve came in.
    let path_curve = on_path
        .then(|| {
            t["definition"]["path"]["id"]
                .as_str()
                .and_then(|id| ids.name(id))
                .filter(|name| name.starts_with('c'))
        })
        .flatten();
    // A text in a box or on a path needs no position of its own (the API
    // gives none: the box or the path places it).
    let placed_by = path_curve.is_some() || t["definition"]["rectangleLines"].is_array();
    let at: Option<Vec3> = serde_json::from_value(t["position"].clone()).ok();
    if at.is_none() && !placed_by {
        // The `.f3d` decoder's kind 1 is a text on a path: one whose tie to
        // its path is not read comes as a text without a box.
        let along_path = on_path || t["_f3d"]["kind"] == 1;
        return Err(if along_path {
            "a text along a path whose path is not decoded".to_owned()
        } else {
            "a text without a position".to_owned()
        });
    }
    let mut v = json!({
        "id": format!("t{n}"), "text": text,
        "at": at.map_or([0.0, 0.0], xy), "height": mm(height),
    });
    // Without a stored angle, a box's first line runs along the text's
    // baseline: the file's box starts at the text's corner.
    let angle = t["angle"]
        .as_f64()
        .or_else(|| first_line_angle(&t["definition"]["rectangleLines"], ids, entities, positions))
        .unwrap_or(0.0);
    if angle != 0.0 {
        v["angle"] = json!(angle);
    }
    // The file's height is that of the capital letters, and a text in a
    // box wraps its lines at its width.
    v["cap_height"] = json!(true);
    if t["definition"]["rectangleLines"].is_array() {
        v["wrap"] = json!(true);
    }
    // The `.ipt` decoder's measures (mitcad#414): the lines' own spacing,
    // aligned by their pens, the top at the first line's highest outline.
    if let Some(s) = t["lineSpacing"].as_f64().filter(|s| *s > 0.0) {
        v["line_spacing"] = json!(mm(s));
    }
    for (key, mitcad) in [("penAligned", "pen_align"), ("inkTop", "ink_top")] {
        if t[key] == true {
            v[mitcad] = json!(true);
        }
    }
    if let Some(f) = t["fontName"].as_str() {
        v["font"] = json!(f);
    }
    if let Some(style) = t["textStyle"].as_i64() {
        if style & 1 != 0 {
            v["bold"] = json!(true);
        }
        if style & 2 != 0 {
            v["italic"] = json!(true);
        }
    }
    for (key, mitcad) in [("isHorizontalFlip", "flip_x"), ("isVerticalFlip", "flip_y")] {
        if t[key] == true {
            v[mitcad] = json!(true);
        }
    }
    if let Some(glyphs) = stored_glyphs(t, &v, height) {
        v["glyphs"] = glyphs;
    }
    let definition = &t["definition"];
    // The dump's enums (values or names): left, centre, right; top, middle,
    // bottom.
    let choice = |value: &Value, names: [&'static str; 3]| -> Option<&'static str> {
        let i = match value {
            Value::Number(k) => usize::try_from(k.as_u64()?).ok()?,
            Value::String(s) => names.iter().position(|n| s.to_lowercase().starts_with(n))?,
            _ => return None,
        };
        names.get(i).copied()
    };
    let align = |v: &mut Value| {
        if let Some(a) = choice(
            &definition["horizontalAlignment"],
            ["left", "center", "right"],
        ) && a != "left"
        {
            v["align"] = json!(a);
        }
        if let Some(s) = definition["characterSpacing"].as_f64()
            && s != 0.0
        {
            v["spacing"] = json!(s);
        }
    };
    match definition["_type"].as_str() {
        Some("MultiLineTextDefinition") => {
            if let Some(frame) = frame_corners(
                &definition["rectangleLines"],
                ids,
                entities,
                positions,
                angle,
            ) {
                v["frame"] = json!(frame);
            }
            align(&mut v);
            if let Some(a) = choice(
                &definition["verticalAlignment"],
                ["top", "middle", "bottom"],
            ) {
                v["valign"] = json!(a);
            }
        }
        Some(kind @ ("AlongPathTextDefinition" | "FitOnPathTextDefinition")) => {
            if let Some(curve) = &path_curve {
                let above = definition["isAbovePath"].as_bool().unwrap_or(true);
                let mut path = json!({"curve": curve});
                if !above {
                    path["above"] = json!(false);
                }
                if kind == "FitOnPathTextDefinition" {
                    path["fit"] = json!(true);
                }
                v["path"] = path;
                // The file's characters along a path keep their own widths
                // (mitcad#1177: the drill index's pair of ones stands as
                // far apart as two ones alone).
                v["no_kerning"] = json!(true);
                align(&mut v);
                // A text below its path is the file's text above the path
                // turned round, so its ends swap (mitcad#1177: the drill
                // index's left-aligned text ends where its circle starts).
                let swap_ends = |v: &mut Value| match v["align"].as_str() {
                    None => v["align"] = json!("right"),
                    Some("right") => {
                        v.as_object_mut().map(|o| o.remove("align"));
                    }
                    _ => {}
                };
                let turn_round = |v: &mut Value| {
                    for flip in ["flip_x", "flip_y"] {
                        if v[flip] == true {
                            v.as_object_mut().map(|o| o.remove(flip));
                        } else {
                            v[flip] = json!(true);
                        }
                    }
                };
                // A whole circle as the path (mitcad#1177, mitcad#5104):
                // the file runs it from its start against its own turning
                // (clockwise for a circle turning counter-clockwise about
                // the sketch normal), its text on the left of that run. A
                // text above reads along the run; one below is that text
                // turned round, hanging from the circle, reading against
                // the run. Mitcad's circle turns counter-clockwise from
                // the same start, its text above on its left. So on a
                // counter-clockwise circle a text above is turned half
                // round on it (both flips: each character turned about its
                // place, the order read from the other end) with its ends
                // swapped, and one below hangs on Mitcad's right with its
                // ends swapped (the drill index of mitcad#1177); on a
                // clockwise circle a text above is Mitcad's own, and one
                // below hangs on Mitcad's right turned half round.
                let whole_circle = t["_f3d"]["pathStart"].is_number();
                let clockwise = t["_f3d"]["pathClockwise"] == true;
                // An open arc whose text has its characters' up away from
                // the arc's centre (mitcad#5628): the text reads against
                // Mitcad's arc, which runs counter-clockwise. Standing on
                // the arc it lies outside, hanging from it inside, so it is
                // Mitcad's text turned half round on the arc, its ends
                // swapped (it starts from the arc's end, where it begins
                // reading). A reported turned body's text stands on its arc
                // from outside; laid on Mitcad's left it stood inside,
                // reaching into the bore.
                let up_outward = !whole_circle && t["_f3d"]["pathUpOutward"] == true;
                match (whole_circle, clockwise, above) {
                    (true, false, true) => {
                        turn_round(&mut v);
                        swap_ends(&mut v);
                    }
                    (true, true, false) => turn_round(&mut v),
                    _ if up_outward => {
                        turn_round(&mut v);
                        swap_ends(&mut v);
                    }
                    (_, _, true) => {}
                    (_, _, false) => swap_ends(&mut v),
                }
                // How the text lies on its path, for the trace (mitcad#5628:
                // whether the file's side and turn reached the replay).
                if crate::tracing() {
                    eprintln!(
                        "import: text t{n} along {curve}: whole circle {whole_circle}, clockwise {clockwise}, above {above}, up away from the arc's centre {up_outward}; flips x {} y {}, align {}",
                        v["flip_x"] == true,
                        v["flip_y"] == true,
                        v["align"].as_str().unwrap_or("left"),
                    );
                }
            }
        }
        _ => {}
    }
    Ok(v)
}

/// A whole circle that a text runs along starts where the file's circle
/// starts as a path (`_f3d.pathStart`, mitcad#1177): the model lays the
/// text out from the circle's start. A circle that makes faces keeps its
/// start where the stored bodies have their seam; one without a seam of
/// its own (mitcad#5104: a profile circle that no feature extrudes, the
/// path of a text) starts where the file's does.
fn start_path_circle(text: &Value, t: &Value, entities: &mut [Value]) {
    let (Some(curve), Some(start)) = (
        text["path"]["curve"].as_str(),
        t["_f3d"]["pathStart"].as_f64(),
    ) else {
        return;
    };
    let Some(circle) = entities.iter_mut().find(|e| {
        e["id"] == curve
            && e["type"] == "circle"
            && (e["construction"] == true || e.get("start_angle").is_none())
    }) else {
        return;
    };
    if start.abs() > 1e-9 {
        circle["start_angle"] = json!(start);
    } else {
        circle.as_object_mut().map(|o| o.remove("start_angle"));
    }
}

/// The glyph outlines a file stores with a text (SCHEMA.md `Text.glyphs`,
/// cm) as the model text's `glyphs` (mitcad#416): in units of the text's
/// height (`height`, cm), for the string, font and style of the model text
/// `v`. The model uses them while that font is not installed.
fn stored_glyphs(t: &Value, v: &Value, height: f64) -> Option<Value> {
    let list = t["glyphs"].as_array()?;
    if list.len() != v["text"].as_str()?.chars().count() || height <= 0.0 {
        return None;
    }
    let glyphs = list
        .iter()
        .map(|g| {
            let advance = g["advance"].as_f64()? / height;
            let contours: Vec<Vec<Vec<[f64; 2]>>> = match &g["contours"] {
                Value::Null => Vec::new(),
                c => serde_json::from_value(c.clone()).ok()?,
            };
            let contours: Vec<Vec<Vec<[f64; 2]>>> = contours
                .iter()
                .map(|contour| {
                    contour
                        .iter()
                        .map(|piece| {
                            piece
                                .iter()
                                .map(|p| [p[0] / height, p[1] / height])
                                .collect()
                        })
                        .collect()
                })
                .collect();
            let mut out = json!({});
            if advance != 0.0 {
                out["advance"] = json!(advance);
            }
            // How many pieces make each edge of a contour (SCHEMA.md
            // `Text.glyphs`, mitcad#2930), where they take each contour's.
            let edges: Option<Vec<Vec<usize>>> = serde_json::from_value(g["edges"].clone()).ok();
            if let Some(edges) = edges.filter(|e| {
                e.len() == contours.len()
                    && e.iter().zip(&contours).all(|(e, c)| {
                        e.iter().all(|&n| n > 0) && e.iter().sum::<usize>() == c.len()
                    })
            }) && !contours.is_empty()
            {
                out["edges"] = json!(edges);
            }
            if !contours.is_empty() {
                out["contours"] = json!(contours);
            }
            Some(out)
        })
        .collect::<Option<Vec<Value>>>()?;
    let mut stored = json!({
        "text": v["text"],
        "font": v["font"].as_str().unwrap_or(""),
        "glyphs": glyphs,
    });
    for key in ["bold", "italic"] {
        if v[key] == true {
            stored[key] = json!(true);
        }
    }
    // Outlines the file drew the text with (its own widths and spacing,
    // the `.sldprt` import's): they stand for the font where it is
    // installed too (mitcad#2930).
    if t["glyphsAsDrawn"] == true {
        stored["as_drawn"] = json!(true);
    }
    Some(stored)
}

/// The direction of the first of a text box's lines, start to end, as the
/// text's angle.
fn first_line_angle(
    lines: &Value,
    ids: &Ids,
    entities: &[Value],
    positions: &HashMap<u32, [f64; 2]>,
) -> Option<f64> {
    let name = ids.name(lines.as_array()?.first()?["id"].as_str()?)?;
    let e = entities.iter().find(|e| e["id"] == name.as_str())?;
    let at = |key: &str| -> Option<[f64; 2]> {
        positions
            .get(&e[key].as_str()?.strip_prefix('p')?.parse::<u32>().ok()?)
            .copied()
    };
    let (a, b) = (at("start")?, at("end")?);
    Some((b[1] - a[1]).atan2(b[0] - a[0]))
}

/// The corners of a multi-line text's rectangle as Mitcad points: the one
/// at the text's lower left, the next along its baseline and the next up.
fn frame_corners(
    lines: &Value,
    ids: &Ids,
    entities: &[Value],
    positions: &HashMap<u32, [f64; 2]>,
    angle: f64,
) -> Option<Vec<String>> {
    let mut corners: Vec<(String, [f64; 2])> = Vec::new();
    let mut sides: Vec<(String, String)> = Vec::new();
    for line in lines.as_array()? {
        let name = ids.name(line["id"].as_str()?)?;
        let e = entities.iter().find(|e| e["id"] == name.as_str())?;
        let ends = [
            e["start"].as_str()?.to_owned(),
            e["end"].as_str()?.to_owned(),
        ];
        for p in &ends {
            let at = *positions.get(&p.strip_prefix('p')?.parse::<u32>().ok()?)?;
            if !corners.iter().any(|(q, _)| q == p) {
                corners.push((p.clone(), at));
            }
        }
        sides.push((ends[0].clone(), ends[1].clone()));
    }
    if corners.len() != 4 || sides.len() != 4 {
        return None;
    }
    let (s, c) = angle.sin_cos();
    let along = |p: [f64; 2]| p[0] * c + p[1] * s;
    let up = |p: [f64; 2]| -p[0] * s + p[1] * c;
    let origin = corners
        .iter()
        .min_by(|a, b| (along(a.1) + up(a.1)).total_cmp(&(along(b.1) + up(b.1))))?
        .clone();
    let next: Vec<&(String, [f64; 2])> = corners
        .iter()
        .filter(|(p, _)| {
            sides
                .iter()
                .any(|(a, b)| (a == &origin.0 && b == p) || (b == &origin.0 && a == p))
        })
        .collect();
    if next.len() != 2 {
        return None;
    }
    let x = next
        .iter()
        .max_by(|a, b| along(a.1).total_cmp(&along(b.1)))?;
    let y = next.iter().max_by(|a, b| up(a.1).total_cmp(&up(b.1)))?;
    Some(vec![origin.0, x.0.clone(), y.0.clone()])
}

/// The entity ids (`p3`, `c7`) a JSON value names, outside its own `id`.
fn named_entities(v: &Value, out: &mut Vec<String>) {
    match v {
        Value::String(s) => {
            let mut chars = s.chars();
            if matches!(chars.next(), Some('p' | 'c'))
                && s.len() > 1
                && chars.all(|c| c.is_ascii_digit())
            {
                out.push(s.clone());
            }
        }
        Value::Array(a) => a.iter().for_each(|x| named_entities(x, out)),
        Value::Object(m) => m
            .iter()
            .filter(|(k, _)| k.as_str() != "id")
            .for_each(|(_, x)| named_entities(x, out)),
        _ => {}
    }
}

/// The points of a sketch whose stored position may differ a little from
/// where the solver puts them: those of the reference (linked) entities,
/// and of the entities the constraints tie to them (a stub whose end lies
/// on a linked line).
pub fn reference_points(
    entities: &[Value],
    constraints: &[Value],
    dimensions: &[Value],
) -> HashSet<u32> {
    let points_of = |e: &Value| {
        let mut ids = Vec::new();
        if e["type"] == "point" {
            if let Some(id) = e["id"].as_str() {
                ids.push(id.to_owned());
            }
        } else {
            named_entities(e, &mut ids);
        }
        ids
    };
    let mut near: HashSet<String> = HashSet::new();
    for e in entities.iter().filter(|e| e["reference"] == true) {
        near.extend(points_of(e));
        if let Some(id) = e["id"].as_str() {
            near.insert(id.to_owned());
        }
    }
    let mut tied: Vec<String> = Vec::new();
    for v in constraints.iter().chain(dimensions) {
        let mut ids = Vec::new();
        named_entities(v, &mut ids);
        if ids.iter().any(|i| near.contains(i)) {
            tied.extend(ids);
        }
    }
    near.extend(tied);
    // The points of the curves named, and the points themselves.
    let mut out = HashSet::new();
    for e in entities {
        let Some(id) = e["id"].as_str() else { continue };
        if !near.contains(id) {
            continue;
        }
        for p in points_of(e) {
            if let Some(n) = p.strip_prefix('p').and_then(|n| n.parse::<u32>().ok()) {
                out.insert(n);
            }
        }
    }
    out
}

/// Whether a constraint or dimension of a definition ties the sketch to
/// projections of the model's edges only (mitcad#3327): it names reference
/// (linked) curves, directly or by their points, and every one of them is
/// among `projected`, the curves the import made projections that follow
/// the replay's edges. A reference curve that follows no edge (kept as fixed
/// geometry, as the file stores it) is not checked against the model, so a
/// constraint on it the file does not meet says nothing of the model.
pub fn names_projected(item: &Value, entities: &[Value], projected: &HashSet<String>) -> bool {
    let mut named = Vec::new();
    named_entities(item, &mut named);
    let mut tied = Vec::new();
    for e in entities
        .iter()
        .filter(|e| e["reference"] == true && e["type"] != "point")
    {
        let Some(id) = e["id"].as_str() else { continue };
        let mut points = Vec::new();
        named_entities(e, &mut points);
        if named.iter().any(|n| n == id || points.contains(n)) {
            tied.push(id);
        }
    }
    !tied.is_empty() && tied.iter().all(|id| projected.contains(*id))
}

/// The ids of the points of reference (linked) curves that hold the
/// sketch's own curves: a point a constraint or dimension ties to an own
/// curve (not reference, not a point) or to one of its points, such as
/// a linked arc's end that an own circle passes through. Solved with the
/// reference curves free, these stay where the file has them where the
/// reference curves' inconsistency can be taken up by their other points
/// (`Importer`'s sketch levels): otherwise the solve shares it with the
/// own curves, and a circle through such an end comes out micrometres off
/// the file's (round 11 of mitcad#343).
pub fn pinned_reference_points(
    entities: &[Value],
    constraints: &[Value],
    dimensions: &[Value],
) -> HashSet<String> {
    let mut reference_points: HashSet<String> = HashSet::new();
    let mut own: HashSet<String> = HashSet::new();
    for e in entities {
        if e["type"] == "point" {
            continue;
        }
        let mut ids = Vec::new();
        named_entities(e, &mut ids);
        if e["reference"] == true {
            reference_points.extend(ids);
        } else if let Some(id) = e["id"].as_str() {
            own.insert(id.to_owned());
            own.extend(ids);
        }
    }
    // Ends an own curve shares with a reference curve, and the reference
    // points the constraints tie to the own curves.
    let mut out: HashSet<String> = reference_points.intersection(&own).cloned().collect();
    for v in constraints.iter().chain(dimensions) {
        let mut ids = Vec::new();
        named_entities(v, &mut ids);
        if ids.iter().any(|i| own.contains(i)) {
            out.extend(
                ids.into_iter()
                    .filter(|i| i.starts_with('p') && reference_points.contains(i)),
            );
        }
    }
    out
}

/// How far the solved points are from where the file had them, mm,
/// where the points of the reference entities may be off by `slack`
/// (the file's linked curves can be a few hundredths of a millimetre
/// inconsistent among themselves: an arc whose end lies off its circle).
pub fn position_error_slack(
    expected: &[(u32, [f64; 2])],
    solved: &std::collections::BTreeMap<mitcad_model::EntityUid, [f64; 2]>,
    reference: &HashSet<u32>,
    slack: f64,
) -> f64 {
    expected
        .iter()
        .filter_map(|(n, at)| {
            let s = solved.get(&mitcad_model::EntityUid(*n))?;
            let d = (s[0] - at[0]).hypot(s[1] - at[1]);
            Some(if reference.contains(n) && d <= slack {
                0.0
            } else {
                d
            })
        })
        .fold(0.0, f64::max)
}

/// How far the solved points are from where the file had them, mm.
pub fn position_error(
    expected: &[(u32, [f64; 2])],
    solved: &std::collections::BTreeMap<mitcad_model::EntityUid, [f64; 2]>,
) -> f64 {
    expected
        .iter()
        .filter_map(|(n, at)| {
            let s = solved.get(&mitcad_model::EntityUid(*n))?;
            Some((s[0] - at[0]).hypot(s[1] - at[1]))
        })
        .fold(0.0, f64::max)
}

#[cfg(test)]
mod reference_slack_tests {
    use super::*;
    use serde_json::json;
    use std::collections::BTreeMap;

    /// mitcad#3327: a constraint the file does not meet is the file's
    /// state only where every reference curve it names (directly or by a
    /// point) follows an edge of the model as a projection.
    #[test]
    fn a_constraint_ties_the_sketch_to_projections_only_where_its_curves_are_projected() {
        let entities = vec![
            json!({"id": "p1", "type": "point", "at": [10.0, 0.0]}),
            json!({"id": "p2", "type": "point", "at": [10.0, 30.0]}),
            json!({"id": "p3", "type": "point", "at": [10.0, 25.0]}),
            json!({"id": "p4", "type": "point", "at": [0.0, 0.0]}),
            json!({"id": "p5", "type": "point", "at": [0.0, 30.0]}),
            json!({"id": "c6", "type": "line", "start": "p1", "end": "p2",
                   "reference": true, "fixed": true}),
            json!({"id": "c7", "type": "line", "start": "p4", "end": "p5",
                   "reference": true, "fixed": true}),
            json!({"id": "c8", "type": "line", "start": "p3", "end": "p4"}),
        ];
        let projected: HashSet<String> = ["c6".to_owned()].into();
        let midpoint = json!({"id": "k0", "type": "midpoint", "point": "p3", "curve": "c6"});
        assert!(names_projected(&midpoint, &entities, &projected));
        // By a point of the projected curve.
        let on_end = json!({"id": "k1", "type": "horizontal_points", "a": "p3", "b": "p2"});
        assert!(names_projected(&on_end, &entities, &projected));
        // A reference curve that follows no edge, alone or beside a
        // projected one.
        let on_fixed = json!({"id": "k2", "type": "midpoint", "point": "p3", "curve": "c7"});
        assert!(!names_projected(&on_fixed, &entities, &projected));
        let both = json!({"id": "k3", "type": "parallel", "a": "c6", "b": "c7"});
        assert!(!names_projected(&both, &entities, &projected));
        // Only the sketch's own geometry.
        let own = json!({"id": "k4", "type": "vertical", "line": "c8"});
        assert!(!names_projected(&own, &entities, &projected));
        assert!(!names_projected(&midpoint, &entities, &HashSet::new()));
    }

    #[test]
    fn points_tied_to_reference_curves_may_move_a_little() {
        let entities = vec![
            json!({"id": "p1", "type": "point", "at": [0.0, 0.0]}),
            json!({"id": "p2", "type": "point", "at": [1.0, 0.0]}),
            json!({"id": "p3", "type": "point", "at": [0.5, 0.0]}),
            json!({"id": "p4", "type": "point", "at": [5.0, 5.0]}),
            json!({"id": "p5", "type": "point", "at": [6.0, 5.0]}),
            json!({"id": "c6", "type": "line", "start": "p1", "end": "p2",
                   "reference": true, "fixed": true}),
            json!({"id": "c7", "type": "line", "start": "p3", "end": "p4"}),
            json!({"id": "c8", "type": "line", "start": "p4", "end": "p5"}),
        ];
        // p3 lies on the reference line c6; nothing ties c8 to it.
        let constraints =
            vec![json!({"id": "k0", "type": "coincident", "point": "p3", "entity": "c6"})];
        let near = reference_points(&entities, &constraints, &[]);
        let expected = |n: u32| near.contains(&n);
        assert!(expected(1) && expected(2) && expected(3));
        assert!(!expected(4) && !expected(5), "{near:?}");
        // The solver moved p3 by 0.01 mm and p5 by the same: only the
        // point tied to the reference curve is forgiven.
        let positions = vec![(3, [0.5, 0.0]), (5, [6.0, 5.0])];
        let solved = BTreeMap::from([
            (mitcad_model::EntityUid(3), [0.5, 0.01]),
            (mitcad_model::EntityUid(5), [6.0, 5.01]),
        ]);
        let error = position_error_slack(&positions, &solved, &near, 0.05);
        assert!((error - 0.01).abs() < 1e-12, "{error}");
        // Beyond the slack nothing is forgiven.
        let far = BTreeMap::from([(mitcad_model::EntityUid(3), [0.5, 0.2])]);
        let error = position_error_slack(&positions[..1], &far, &near, 0.05);
        assert!((error - 0.2).abs() < 1e-12, "{error}");
    }

    #[test]
    fn reference_points_holding_own_curves_are_pinned() {
        let entities = vec![
            json!({"id": "p1", "type": "point", "at": [0.0, 0.0]}),
            json!({"id": "p2", "type": "point", "at": [1.0, 0.0]}),
            json!({"id": "p3", "type": "point", "at": [2.0, 0.0]}),
            json!({"id": "p4", "type": "point", "at": [0.0, 1.0]}),
            json!({"id": "p5", "type": "point", "at": [3.0, 0.0]}),
            json!({"id": "p6", "type": "point", "at": [9.0, 9.0]}),
            json!({"id": "c7", "type": "arc", "center": "p1", "start": "p2", "end": "p3",
                   "reference": true, "fixed": true}),
            json!({"id": "c8", "type": "line", "start": "p3", "end": "p5",
                   "reference": true, "fixed": true}),
            json!({"id": "c9", "type": "circle", "center": "p4", "radius": 2.0}),
            json!({"id": "c10", "type": "line", "start": "p5", "end": "p6"}),
        ];
        // p2 lies on the own circle c9; p1 is held at a distance from its
        // centre; p5 is an end the own line c10 shares; p3 holds nothing.
        let constraints =
            vec![json!({"id": "k0", "type": "coincident", "point": "p2", "entity": "c9"})];
        let dimensions = vec![json!({"id": "k1", "type": "distance", "a": "p1", "b": "p4"})];
        let pinned = pinned_reference_points(&entities, &constraints, &dimensions);
        let mut got: Vec<&str> = pinned.iter().map(String::as_str).collect();
        got.sort_unstable();
        assert_eq!(got, ["p1", "p2", "p5"]);
    }
}

#[cfg(test)]
mod face_dimension_tests {
    use super::*;

    /// A sketch with a vertical line from (0, 40) to (0, 50) mm and a 10 mm
    /// distance from it to a face outside the sketch, the face as the
    /// stream decoder gives it (a reference it does not decode) or as the
    /// API's dump names it.
    fn detail(refs: Value) -> SketchDetail {
        let map = json!({
            "points": [{"id": "p1", "xyz": [0.0, 4.0, 0.0]},
                       {"id": "p2", "xyz": [0.0, 5.0, 0.0]}],
            "curves": [{"id": "c0", "type": "SketchLine",
                        "startSketchPoint": "p1", "endSketchPoint": "p2"}],
            "dimensions": [{"id": "d0",
                            "type": "SketchDistanceBetweenLineAndPlanarSurfaceDimension",
                            "parameter": {"kind": "parameter", "name": "d5",
                                          "expression": "10 mm", "value": 1.0, "unit": "mm"},
                            "isDriving": true, "textPosition": [-0.5, 4.5, 0.0],
                            "refs": refs}],
        });
        SketchDetail::from_map(map.as_object().unwrap().clone())
    }

    /// mitcad#3697: the dimension waits for the replay's face, with the
    /// line, the file's distance and its value; nothing is left out.
    #[test]
    fn a_distance_to_a_face_waits_for_the_face() {
        let face = json!({"kind": "error", "objectType": "BRepFace", "error": "not decoded"});
        let api_face = json!({"kind": "face", "objectType": "BRepFace", "body": "Block"});
        for (refs, surface) in [
            (json!({"entities": ["c0", face]}), None),
            (
                json!({"line": "c0", "planarSurface": api_face}),
                Some(NamedSurface {
                    datum: false,
                    plane: None,
                }),
            ),
        ] {
            let parts = translate(&detail(refs), &ParamMap::default());
            assert!(parts.dropped.is_empty(), "{:?}", parts.dropped);
            assert!(parts.dimensions.is_empty());
            assert_eq!(
                parts.face_dimensions,
                vec![FaceDimension {
                    id: "d0".to_owned(),
                    entity: "c3".to_owned(),
                    point: false,
                    distance: 10.0,
                    value: json!({"type": "line_distance", "b": "c3",
                                  "text": [-5.0, 45.0], "value": 10.0}),
                    surface,
                }]
            );
        }
    }

    /// A circle's centre at (20, 15) mm and a 20 mm distance from it to a
    /// construction plane outside the sketch (the YZ plane), as the stream
    /// decoder gives it or as the API's dump names it.
    fn point_detail(refs: Value) -> SketchDetail {
        let map = json!({
            "points": [{"id": "p1", "xyz": [2.0, 1.5, 0.0]}],
            "curves": [],
            "dimensions": [{"id": "d0",
                            "type": "SketchDistanceBetweenPointAndSurfaceDimension",
                            "parameter": {"kind": "parameter", "name": "cx",
                                          "expression": "20 mm", "value": 2.0, "unit": "mm"},
                            "isDriving": true, "textPosition": [1.0, 1.5, 0.0],
                            "refs": refs}],
        });
        SketchDetail::from_map(map.as_object().unwrap().clone())
    }

    /// mitcad#3699: a point's distance to a face or construction plane
    /// waits for the replay's plane as a `point_line_distance`, with the
    /// plane the dump names (mm) when it names one; nothing is left out.
    #[test]
    fn a_point_s_distance_to_a_plane_waits_for_the_plane() {
        let plane = json!({"kind": "error", "objectType": "ConstructionPlane",
                           "error": "not decoded"});
        let api_plane = json!({"kind": "construction_plane", "name": "YZ", "origin": "YZ",
                               "timeline_index": null,
                               "geometry": {"type": "Plane", "origin": [0.0, 0.0, 0.0],
                                            "normal": [1.0, 0.0, 0.0]}});
        for (refs, surface) in [
            (json!({"entities": ["p1", plane]}), None),
            (
                json!({"point": "p1", "surface": api_plane}),
                Some(NamedSurface {
                    datum: true,
                    plane: Some(([0.0, 0.0, 0.0], [1.0, 0.0, 0.0])),
                }),
            ),
        ] {
            let parts = translate(&point_detail(refs), &ParamMap::default());
            assert!(parts.dropped.is_empty(), "{:?}", parts.dropped);
            assert!(parts.dimensions.is_empty());
            assert_eq!(
                parts.face_dimensions,
                vec![FaceDimension {
                    id: "d0".to_owned(),
                    entity: "p1".to_owned(),
                    point: true,
                    distance: 20.0,
                    value: json!({"type": "point_line_distance", "point": "p1",
                                  "text": [10.0, 15.0], "value": 20.0}),
                    surface,
                }]
            );
            assert_eq!(
                parts.face_dimensions[0].kind(),
                "SketchDistanceBetweenPointAndSurfaceDimension"
            );
        }
    }

    /// A distance from a point to a face is not a line's: left out, named.
    #[test]
    fn a_distance_to_a_face_needs_a_line() {
        let face = json!({"kind": "error", "objectType": "BRepFace", "error": "not decoded"});
        let parts = translate(
            &detail(json!({"entities": ["p1", face]})),
            &ParamMap::default(),
        );
        assert!(parts.face_dimensions.is_empty());
        assert_eq!(
            parts.dropped,
            vec![
                "d0: SketchDistanceBetweenLineAndPlanarSurfaceDimension: a distance to a face \
                 needs a line of the sketch"
                    .to_owned()
            ]
        );
    }
}
