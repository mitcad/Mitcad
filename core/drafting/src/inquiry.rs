// SPDX-License-Identifier: MIT
//! Measure and inquiry (mitcad#4750): distances, angles, radii, areas and
//! perimeters of picked points and of entities, and an entity's data
//! (List), each as a [`Report`]: rows of a name and a value shown in the
//! drawing's units and formats ([`DrawingUnits`]), with the numbers in
//! the space's unit and radians for MCP and the CLI.
//!
//! Lengths are the space's (the drawing's unit; a sheet's paper space
//! paper millimeters), areas their squares. Round curves are measured
//! exactly (lines, circles, arcs, polyline bulges, a whole ellipse's
//! area); ellipse arcs and splines along 512 pieces each.

use std::f64::consts::{PI, TAU};

use serde::Serialize;

use mitcad_geom2d::geometry::{Curve2, P2, dist, polygon_area, polygon_contains};

use crate::entity::{Entity, EntityKind, Vertex};
use crate::handle::Handle;
use crate::layers::{color_name, linetype_name, lineweight_name};
use crate::outline::{bulge_segment, ellipse_curve, loop_curves, spline_curve};
use crate::properties::{GeometryValue, geometry, polyline_area, polyline_length};
use crate::tables::Tables;
use crate::units::{DrawingUnits, LengthFormat};

fn is_false(v: &bool) -> bool {
    !*v
}

/// A row of a report: a value with its name.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReportRow {
    /// What the JSON knows it by (`distance`).
    pub key: String,
    /// Its name as the UI shows it (`Distance`).
    pub name: String,
    /// The value in the drawing's formats.
    pub shown: String,
    /// The value itself: a number in the space's unit (an angle in
    /// radians, an area in square units), a point, or a text.
    pub value: GeometryValue,
    /// The report's main value, shown larger.
    #[serde(default, skip_serializing_if = "is_false")]
    pub main: bool,
}

/// The rows of one entity of a report (List's entities).
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ReportGroup {
    /// What the entity is, as the UI names it (`Line on layer Walls`).
    pub title: String,
    /// Its handle, for agents; the UI shows no handle.
    pub handle: Handle,
    pub rows: Vec<ReportRow>,
}

/// What a measure or an inquiry reports.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Report {
    /// What was measured: `distance`, `radius`, `angle`, `area` or `list`.
    pub kind: String,
    /// The values, the main one first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<ReportRow>,
    /// The entities' rows (List).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<ReportGroup>,
}

impl Report {
    fn new(kind: &str) -> Report {
        Report {
            kind: kind.to_string(),
            rows: Vec::new(),
            groups: Vec::new(),
        }
    }

    /// The value of a row by its key, a number.
    pub fn number(&self, key: &str) -> Option<f64> {
        self.rows
            .iter()
            .find(|r| r.key == key)
            .and_then(|r| match r.value {
                GeometryValue::Number(v) => Some(v),
                _ => None,
            })
    }

    /// The shown value of a row by its key.
    pub fn shown(&self, key: &str) -> Option<&str> {
        self.rows
            .iter()
            .find(|r| r.key == key)
            .map(|r| r.shown.as_str())
    }
}

/// How a row's number is shown.
#[derive(Clone, Copy)]
enum Show {
    Length,
    /// A direction, from the drawing's base angle in its direction.
    Direction,
    /// An angle swept, not a direction.
    Sweep,
    Area,
}

fn row(units: &DrawingUnits, key: &str, name: &str, show: Show, value: f64) -> ReportRow {
    let shown = match show {
        Show::Length => units.show_length(value),
        Show::Direction => units.show_angle(value),
        Show::Sweep => units.show_angle(units.from_user_angle(value)),
        Show::Area => show_area(units, value),
    };
    ReportRow {
        key: key.to_string(),
        name: name.to_string(),
        shown,
        value: GeometryValue::Number(value),
        main: false,
    }
}

fn main_row(mut r: ReportRow) -> ReportRow {
    r.main = true;
    r
}

/// An area in the drawing's formats: square units with the length's
/// decimals; a drawing in feet and inches shows square inches and square
/// feet (`144.00 sq in (1.00 sq ft)`).
pub fn show_area(units: &DrawingUnits, area: f64) -> String {
    let p = usize::from(units.length_precision.min(16));
    let text = |v: f64| {
        let t = format!("{v:.p$}");
        // No minus before a zero.
        if t.starts_with('-') && t[1..].chars().all(|c| c == '0' || c == '.') {
            t[1..].to_string()
        } else {
            t
        }
    };
    match units.length_format {
        LengthFormat::Engineering | LengthFormat::Architectural => {
            let per_inch = match units.mm_per_unit() {
                Some(mm) if mm > 0.0 => 25.4 / mm,
                _ => 1.0,
            };
            let square_inches = area / (per_inch * per_inch);
            format!(
                "{} sq in ({} sq ft)",
                text(square_inches),
                text(square_inches / 144.0)
            )
        }
        LengthFormat::Scientific => format!("{area:.p$E}"),
        _ => text(area),
    }
}

// --- Distance and angles --------------------------------------------------------

/// The distance between two points: its length, its direction, and how
/// far it goes along x and y.
pub fn distance_report(a: P2, b: P2, units: &DrawingUnits) -> Report {
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let mut report = Report::new("distance");
    report.rows.push(main_row(row(
        units,
        "distance",
        "Distance",
        Show::Length,
        dx.hypot(dy),
    )));
    report
        .rows
        .push(row(units, "angle", "Angle", Show::Direction, dy.atan2(dx)));
    report
        .rows
        .push(row(units, "delta_x", "Delta X", Show::Length, dx));
    report
        .rows
        .push(row(units, "delta_y", "Delta Y", Show::Length, dy));
    report
}

/// The angle at `vertex` from the direction of `first` to that of
/// `second`, the smaller way round (0 to a half turn).
pub fn angle_at(vertex: P2, first: P2, second: P2) -> Result<f64, String> {
    if first == vertex || second == vertex {
        return Err("An angle needs end points apart from its vertex.".to_string());
    }
    let a = (first[1] - vertex[1]).atan2(first[0] - vertex[0]);
    let b = (second[1] - vertex[1]).atan2(second[0] - vertex[0]);
    let sweep = (b - a).rem_euclid(TAU);
    Ok(if sweep > PI { TAU - sweep } else { sweep })
}

/// The angle between two lines (as given by two points each), the
/// smaller one (0 to a half turn): where they meet, or between their
/// directions when they are parallel.
pub fn angle_between(first: (P2, P2), second: (P2, P2)) -> Result<f64, String> {
    let d1 = [first.1[0] - first.0[0], first.1[1] - first.0[1]];
    let d2 = [second.1[0] - second.0[0], second.1[1] - second.0[1]];
    if d1 == [0.0, 0.0] || d2 == [0.0, 0.0] {
        return Err("A line of no length has no direction.".to_string());
    }
    let sweep = (d2[1].atan2(d2[0]) - d1[1].atan2(d1[0])).rem_euclid(TAU);
    let sweep = if sweep > PI { TAU - sweep } else { sweep };
    Ok(sweep)
}

/// An angle's report: the angle measured, shown as an angle swept.
pub fn angle_report(angle: f64, units: &DrawingUnits) -> Report {
    let mut report = Report::new("angle");
    report
        .rows
        .push(main_row(row(units, "angle", "Angle", Show::Sweep, angle)));
    report
}

/// The two points of a line entity (a line, a polyline of one straight
/// segment, a construction line or a ray), for the angle between lines.
pub fn line_of(entity: &Entity) -> Result<(P2, P2), String> {
    match &entity.kind {
        EntityKind::Line(l) => Ok((l.start, l.end)),
        EntityKind::XLine(x) | EntityKind::Ray(x) => Ok((
            x.base,
            [x.base[0] + x.direction[0], x.base[1] + x.direction[1]],
        )),
        EntityKind::Polyline(p) if p.vertices.len() == 2 && p.vertices[0].bulge == 0.0 => {
            Ok((p.vertices[0].at, p.vertices[1].at))
        }
        _ => Err("Select a line.".to_string()),
    }
}

// --- Radius -----------------------------------------------------------------------

/// The radius of a circle, an arc, or a polyline's arcs when they all
/// have one radius; refused in words for anything else.
pub fn radius_of(entity: &Entity) -> Result<f64, String> {
    match &entity.kind {
        EntityKind::Circle(c) => Ok(c.radius),
        EntityKind::Arc(a) => Ok(a.radius),
        EntityKind::Polyline(p) => {
            let n = p.vertices.len();
            let segments = if p.closed { n } else { n.saturating_sub(1) };
            let mut radii: Vec<f64> = Vec::new();
            for i in 0..segments {
                let (v, w) = (&p.vertices[i], &p.vertices[(i + 1) % n]);
                if let Curve2::Arc { radius, .. } = bulge_segment(v.at, w.at, v.bulge) {
                    radii.push(radius);
                }
            }
            match radii.first() {
                None => Err("This polyline has no arc: select an arc or a circle.".to_string()),
                Some(r) if radii.iter().all(|s| (s - r).abs() <= 1e-9 * r.max(1.0)) => Ok(*r),
                Some(_) => Err(
                    "This polyline's arcs have different radii: select an arc or a circle."
                        .to_string(),
                ),
            }
        }
        EntityKind::Ellipse(_) => {
            Err("An ellipse has no single radius: select an arc or a circle.".to_string())
        }
        _ => Err("Select an arc or a circle.".to_string()),
    }
}

/// A radius's report: the radius and the diameter.
pub fn radius_report(radius: f64, units: &DrawingUnits) -> Report {
    let mut report = Report::new("radius");
    report.rows.push(main_row(row(
        units,
        "radius",
        "Radius",
        Show::Length,
        radius,
    )));
    report.rows.push(row(
        units,
        "diameter",
        "Diameter",
        Show::Length,
        2.0 * radius,
    ));
    report
}

// --- Areas and lengths ------------------------------------------------------------

/// What an area measure found: the area and the length around it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enclosed {
    pub area: f64,
    /// The length around it (an open entity's own length).
    pub perimeter: f64,
    /// Whether the entity was open and its area closed by a straight line
    /// from its end to its start.
    pub open: bool,
}

/// The points along a curve: a line's ends, other curves in 512 pieces.
fn fine_points(curve: &Curve2) -> Vec<P2> {
    let (t0, t1) = curve.domain();
    match curve {
        Curve2::Line { a, b } => vec![*a, *b],
        _ => {
            let n = 512;
            (0..=n)
                .map(|i| curve.point(t0 + (t1 - t0) * f64::from(i) / f64::from(n)))
                .collect()
        }
    }
}

/// A curve's length: exact for lines, circles and arcs.
pub fn curve_length(curve: &Curve2) -> f64 {
    match curve {
        Curve2::Line { a, b } => dist(*a, *b),
        Curve2::Circle { radius, .. } => TAU * radius,
        Curve2::Arc {
            radius, start, end, ..
        } => radius * (end - start).abs(),
        other => fine_points(other)
            .windows(2)
            .map(|w| dist(w[0], w[1]))
            .sum(),
    }
}

/// The polygon of a chain of curves in order, each turned to follow the
/// one before it.
fn chain_ring(curves: &[Curve2]) -> Vec<P2> {
    let mut out: Vec<P2> = Vec::new();
    for c in curves {
        let mut points = fine_points(c);
        if let (Some(last), Some(first), Some(end)) = (out.last(), points.first(), points.last())
            && dist(*last, *end) < dist(*last, *first)
        {
            points.reverse();
        }
        for p in points {
            if out.last() != Some(&p) {
                out.push(p);
            }
        }
    }
    if out.len() > 1 && out.first() == out.last() {
        out.pop();
    }
    out
}

/// The area of rings inside one another, even-odd: a ring inside one
/// other ring is a hole.
fn even_odd_area(rings: &[Vec<P2>]) -> f64 {
    rings
        .iter()
        .enumerate()
        .filter(|(_, r)| r.len() >= 3)
        .map(|(i, r)| {
            let depth = rings
                .iter()
                .enumerate()
                .filter(|(j, other)| *j != i && other.len() >= 3 && polygon_contains(other, r[0]))
                .count();
            let area = polygon_area(r).abs();
            if depth.is_multiple_of(2) { area } else { -area }
        })
        .sum::<f64>()
        .abs()
}

/// The area of the polygon of picked points (closed from the last to the
/// first) and its perimeter; refused for fewer than three.
pub fn points_area(points: &[P2]) -> Result<Enclosed, String> {
    if points.len() < 3 {
        return Err("An area needs three corners or more.".to_string());
    }
    let n = points.len();
    let perimeter = (0..n).map(|i| dist(points[i], points[(i + 1) % n])).sum();
    Ok(Enclosed {
        area: polygon_area(points).abs(),
        perimeter,
        open: false,
    })
}

/// The area an entity encloses and the length around it: a circle, an
/// ellipse, a polyline, a spline (an open one closed by a straight line
/// from its end to its start), a hatch (its holes left out), a wipeout,
/// a solid; refused in words for anything else.
pub fn entity_area(entity: &Entity) -> Result<Enclosed, String> {
    match &entity.kind {
        EntityKind::Circle(c) => Ok(Enclosed {
            area: PI * c.radius * c.radius,
            perimeter: TAU * c.radius,
            open: false,
        }),
        EntityKind::Ellipse(e) => {
            let curve = ellipse_curve(e);
            if let Curve2::Ellipse { major, minor, .. } = curve {
                return Ok(Enclosed {
                    area: PI * major * minor,
                    perimeter: curve_length(&curve),
                    open: false,
                });
            }
            let ring = fine_points(&curve);
            Ok(Enclosed {
                area: polygon_area(&ring).abs(),
                perimeter: curve_length(&curve),
                open: true,
            })
        }
        EntityKind::Polyline(p) => {
            if p.vertices.len() < 2 {
                return Err("This polyline encloses no area.".to_string());
            }
            // An open one is closed by a straight line: its last bulge
            // does not count.
            let mut vertices: Vec<Vertex> = p.vertices.clone();
            if !p.closed
                && let Some(last) = vertices.last_mut()
            {
                last.bulge = 0.0;
            }
            Ok(Enclosed {
                area: polyline_area(&vertices).abs(),
                perimeter: polyline_length(&p.vertices, p.closed),
                open: !p.closed,
            })
        }
        EntityKind::Spline(s) => {
            let curve = spline_curve(s.degree, &s.knots, &s.control, &s.weights)
                .ok_or_else(|| "This spline cannot be measured.".to_string())?;
            let ring = fine_points(&curve);
            let open = dist(ring[0], ring[ring.len() - 1]) > 1e-12;
            Ok(Enclosed {
                area: polygon_area(&ring).abs(),
                perimeter: curve_length(&curve),
                open,
            })
        }
        EntityKind::Hatch(h) => {
            let mut rings = Vec::new();
            let mut perimeter = 0.0;
            for l in &h.loops {
                let curves = loop_curves(&l.boundary);
                perimeter += curves.iter().map(curve_length).sum::<f64>();
                rings.push(chain_ring(&curves));
            }
            if rings.iter().all(|r| r.len() < 3) {
                return Err("This hatch has no boundary to measure.".to_string());
            }
            Ok(Enclosed {
                area: even_odd_area(&rings),
                perimeter,
                open: false,
            })
        }
        // Its outer loops' area less its holes', and every loop's length
        // (mitcad#5218); a region whose body was not read has none.
        EntityKind::Region(r) => {
            if r.loops.is_empty() {
                return Err("This region's shape cannot be read to measure it.".to_string());
            }
            Ok(Enclosed {
                area: r.area(),
                perimeter: r.perimeter(),
                open: false,
            })
        }
        EntityKind::Wipeout(w) => points_area(&w.hidden()),
        EntityKind::Solid(s) => {
            let [a, b, c, d] = s.corners;
            points_area(&[a, b, d, c])
        }
        _ => Err(
            "This entity encloses no area: select a circle, an ellipse, a polyline, a spline, \
             a hatch or a region."
                .to_string(),
        ),
    }
}

/// An area's report: the area, and the perimeter (the length of an open
/// entity, whose area is closed by a straight line).
pub fn area_report(enclosed: Enclosed, units: &DrawingUnits) -> Report {
    let mut report = Report::new("area");
    report.rows.push(main_row(row(
        units,
        "area",
        "Area",
        Show::Area,
        enclosed.area,
    )));
    if enclosed.open {
        report.rows.push(row(
            units,
            "length",
            "Length",
            Show::Length,
            enclosed.perimeter,
        ));
    } else {
        report.rows.push(row(
            units,
            "perimeter",
            "Perimeter",
            Show::Length,
            enclosed.perimeter,
        ));
    }
    report
}

/// An entity's length along its curves, where it has one (lines, arcs,
/// circles, polylines, ellipses, splines).
pub fn entity_length(entity: &Entity) -> Option<f64> {
    match &entity.kind {
        EntityKind::Line(l) => Some(dist(l.start, l.end)),
        EntityKind::Polyline(p) => Some(polyline_length(&p.vertices, p.closed)),
        EntityKind::Circle(c) => Some(TAU * c.radius),
        EntityKind::Arc(a) => Some(a.radius * (a.end_angle - a.start_angle).rem_euclid(TAU)),
        EntityKind::Ellipse(e) => Some(curve_length(&ellipse_curve(e))),
        EntityKind::Spline(s) => {
            spline_curve(s.degree, &s.knots, &s.control, &s.weights).map(|c| curve_length(&c))
        }
        _ => None,
    }
}

// --- List ---------------------------------------------------------------------------

/// What an entity is, as the UI names it.
pub fn kind_name(kind: &EntityKind) -> &'static str {
    match kind {
        EntityKind::Line(_) => "Line",
        EntityKind::Polyline(_) => "Polyline",
        EntityKind::Circle(_) => "Circle",
        EntityKind::Arc(_) => "Arc",
        EntityKind::Ellipse(e) if (e.end - e.start).abs() < TAU - 1e-12 => "Elliptical Arc",
        EntityKind::Ellipse(_) => "Ellipse",
        EntityKind::Spline(_) => "Spline",
        EntityKind::Point(_) => "Point",
        EntityKind::XLine(_) => "Construction Line",
        EntityKind::Ray(_) => "Ray",
        EntityKind::Text(_) => "Text",
        EntityKind::MText(_) => "Multiline Text",
        EntityKind::Hatch(_) => "Hatch",
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_) => "Dimension",
        EntityKind::Leader(_) => "Leader",
        EntityKind::Insert(_) => "Block Reference",
        EntityKind::Wipeout(_) => "Wipeout",
        EntityKind::AttDef(_) => "Attribute Definition",
        EntityKind::Solid(_) => "Solid",
        EntityKind::Trace(_) => "Trace",
        EntityKind::Image(_) => "Image",
        EntityKind::MLine(_) => "Multiline",
        EntityKind::Region(_) => "Region",
        EntityKind::Tolerance(_) => "Tolerance",
        EntityKind::MLeader(_) => "Multileader",
        EntityKind::Table(_) => "Table",
        EntityKind::Viewport(_) => "Viewport",
        EntityKind::PdfUnderlay(_) => "PDF Underlay",
        EntityKind::Unknown(_) => "Unknown Entity",
    }
}

fn text_row(key: &str, name: &str, text: String) -> ReportRow {
    ReportRow {
        key: key.to_string(),
        name: name.to_string(),
        shown: text.clone(),
        value: GeometryValue::Text(text),
        main: false,
    }
}

/// List: each entity's kind, layer, color, line type, line weight and
/// own values (the Properties palette's geometry, a length and an area
/// where it has them), in the drawing's formats.
pub fn list_report<'a>(
    entities: impl IntoIterator<Item = &'a Entity>,
    tables: &Tables,
    units: &DrawingUnits,
) -> Report {
    let mut report = Report::new("list");
    for e in entities {
        let layer = tables
            .layers
            .get(e.common.layer)
            .map_or_else(String::new, |l| l.name.clone());
        let kind = kind_name(&e.kind);
        let title = if layer.is_empty() {
            kind.to_string()
        } else {
            format!("{kind} on layer {layer}")
        };
        let mut rows = vec![
            text_row("layer", "Layer", layer),
            text_row("color", "Color", color_name(e.common.color)),
            text_row(
                "linetype",
                "Line Type",
                linetype_name(tables, e.common.linetype),
            ),
            text_row(
                "lineweight",
                "Line Weight",
                lineweight_name(e.common.lineweight),
            ),
        ];
        let fields = geometry(e, units);
        let has = |key: &str| fields.iter().any(|f| f.key == key);
        for f in &fields {
            rows.push(ReportRow {
                key: f.key.to_string(),
                name: f.label.to_string(),
                shown: f.shown.clone(),
                value: f.value.clone(),
                main: false,
            });
        }
        // What the palette leaves out: a length and an area where the
        // entity has them.
        if !has("length")
            && !has("arc_length")
            && !has("circumference")
            && let Some(length) = entity_length(e)
        {
            rows.push(row(units, "length", "Length", Show::Length, length));
        }
        let closed = match &e.kind {
            EntityKind::Polyline(p) => p.closed,
            EntityKind::Spline(_) | EntityKind::Ellipse(_) | EntityKind::Arc(_) => false,
            _ => true,
        };
        if !has("area")
            && closed
            && let Ok(enclosed) = entity_area(e)
        {
            rows.push(row(units, "area", "Area", Show::Area, enclosed.area));
            // A region's length around it (mitcad#5218).
            if matches!(e.kind, EntityKind::Region(_)) && !has("perimeter") {
                rows.push(row(
                    units,
                    "perimeter",
                    "Perimeter",
                    Show::Length,
                    enclosed.perimeter,
                ));
            }
        }
        if let EntityKind::Hatch(h) = &e.kind {
            let pattern = if h.solid {
                "Solid".to_string()
            } else {
                h.pattern.clone()
            };
            rows.push(text_row("pattern", "Pattern", pattern));
        }
        if let EntityKind::Insert(i) = &e.kind
            && let Some(block) = tables.blocks.get(i.block)
            && !block.anonymous
        {
            rows.push(text_row("block", "Block", block.name.clone()));
        }
        report.groups.push(ReportGroup {
            title,
            handle: e.handle,
            rows,
        });
    }
    report
}

#[cfg(test)]
#[path = "inquiry/tests.rs"]
mod tests;
