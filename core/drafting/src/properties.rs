// SPDX-License-Identifier: MIT
//! An entity's own geometry values for the Properties palette
//! (mitcad#4743): a line's ends, length and angle, a circle's center,
//! radius, diameter, circumference and area, an arc's angles and length, a
//! text's place, height, rotation and contents, and so on, each shown in
//! the drawing's formats and, where it is the entity's own, typed again as
//! the command line reads it (lengths and angles in the drawing's units,
//! points `x,y`).
//!
//! The common properties a selection shares and their changes are
//! [`crate::layers`]'.

use std::f64::consts::TAU;

use serde::Serialize;

use mitcad_geom2d::geometry::P2;

use crate::command::show_number;
use crate::entity::{Color, Entity, EntityKind, MText, Vertex};
use crate::layers::color_name;
use crate::text::frame::{ColumnKind, Columns, Mask, SpacingStyle};
use crate::units::{DrawingUnits, parse_number};

// Every kind's own rows, merged over a selection, and set (mitcad#5217).
pub mod palette;

/// What a value is, for how it is shown and read.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ValueKind {
    Length,
    /// A direction, counter-clockwise from the x axis (shown from the
    /// drawing's base angle in its direction).
    Angle,
    /// An angle swept, not a direction.
    Sweep,
    Area,
    Number,
    Point,
    Text,
}

/// A value of the palette.
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(untagged)]
pub enum GeometryValue {
    Number(f64),
    Point(P2),
    Text(String),
}

/// One row of the palette's geometry.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct GeometryField {
    /// What the JSON and the app know it by (`radius`).
    pub key: &'static str,
    /// Its label in English (the app has its own, translated).
    pub label: &'static str,
    pub kind: ValueKind,
    pub value: GeometryValue,
    /// The value in the drawing's formats, as it can be typed again.
    pub shown: String,
    /// Whether it can be set (else worked out from the others).
    pub editable: bool,
}

fn show(units: &DrawingUnits, kind: ValueKind, value: &GeometryValue) -> String {
    match (kind, value) {
        (ValueKind::Length, GeometryValue::Number(v)) => units.show_length(*v),
        (ValueKind::Angle, GeometryValue::Number(v)) => units.show_angle(*v),
        (ValueKind::Sweep, GeometryValue::Number(v)) => units.show_angle(units.from_user_angle(*v)),
        (ValueKind::Area, GeometryValue::Number(v)) => {
            let p = usize::from(units.length_precision.min(16));
            format!("{v:.p$}")
        }
        (_, GeometryValue::Number(v)) => show_number(*v),
        (_, GeometryValue::Point(p)) => {
            format!("{},{}", units.show_length(p[0]), units.show_length(p[1]))
        }
        (_, GeometryValue::Text(t)) => t.clone(),
    }
}

/// A row before it is shown: key, label, kind, value, editable.
type Row = (&'static str, &'static str, ValueKind, GeometryValue, bool);

/// The rows of an entity's own geometry, in the palette's order; none for
/// a kind the palette shows no geometry of.
pub fn geometry(entity: &Entity, units: &DrawingUnits) -> Vec<GeometryField> {
    rows(entity)
        .into_iter()
        .map(|(key, label, kind, value, editable)| GeometryField {
            key,
            label,
            shown: show(units, kind, &value),
            kind,
            value,
            editable,
        })
        .collect()
}

/// An entity's own values as [`geometry`] gives them, without their
/// texts in the drawing's formats: each `(key, label, kind, value)`, in
/// the palette's order. Quick Select compares them (mitcad#5216).
pub fn own_values(entity: &Entity) -> Vec<(&'static str, &'static str, ValueKind, GeometryValue)> {
    rows(entity)
        .into_iter()
        .map(|(key, label, kind, value, _)| (key, label, kind, value))
        .collect()
}

/// The rows of [`geometry`] before they are shown.
fn rows(entity: &Entity) -> Vec<Row> {
    use GeometryValue::{Number, Point, Text};
    use ValueKind as K;
    let mut rows: Vec<Row> = Vec::new();
    match &entity.kind {
        EntityKind::Line(l) => {
            let d = [l.end[0] - l.start[0], l.end[1] - l.start[1]];
            rows.push(("start", "Start", K::Point, Point(l.start), true));
            rows.push(("end", "End", K::Point, Point(l.end), true));
            rows.push((
                "length",
                "Length",
                K::Length,
                Number(d[0].hypot(d[1])),
                true,
            ));
            rows.push(("angle", "Angle", K::Angle, Number(d[1].atan2(d[0])), false));
            rows.push(("delta_x", "Delta X", K::Length, Number(d[0]), false));
            rows.push(("delta_y", "Delta Y", K::Length, Number(d[1]), false));
        }
        EntityKind::Circle(c) => {
            rows.push(("center", "Center", K::Point, Point(c.center), true));
            rows.push(("radius", "Radius", K::Length, Number(c.radius), true));
            rows.push((
                "diameter",
                "Diameter",
                K::Length,
                Number(2.0 * c.radius),
                true,
            ));
            let area = std::f64::consts::PI * c.radius * c.radius;
            rows.push((
                "circumference",
                "Circumference",
                K::Length,
                Number(TAU * c.radius),
                false,
            ));
            rows.push(("area", "Area", K::Area, Number(area), false));
        }
        EntityKind::Arc(a) => {
            let sweep = (a.end_angle - a.start_angle).rem_euclid(TAU);
            rows.push(("center", "Center", K::Point, Point(a.center), true));
            rows.push(("radius", "Radius", K::Length, Number(a.radius), true));
            rows.push((
                "start_angle",
                "Start Angle",
                K::Angle,
                Number(a.start_angle),
                true,
            ));
            rows.push((
                "end_angle",
                "End Angle",
                K::Angle,
                Number(a.end_angle),
                true,
            ));
            rows.push(("total_angle", "Total Angle", K::Sweep, Number(sweep), false));
            rows.push((
                "arc_length",
                "Arc Length",
                K::Length,
                Number(sweep * a.radius),
                false,
            ));
        }
        EntityKind::Ellipse(e) => {
            let major = e.major_axis[0].hypot(e.major_axis[1]);
            rows.push(("center", "Center", K::Point, Point(e.center), true));
            rows.push((
                "major_radius",
                "Major Radius",
                K::Length,
                Number(major),
                false,
            ));
            rows.push((
                "minor_radius",
                "Minor Radius",
                K::Length,
                Number(major * e.ratio),
                false,
            ));
            rows.push(("ratio", "Radius Ratio", K::Number, Number(e.ratio), false));
        }
        EntityKind::Point(p) => rows.push(("at", "Position", K::Point, Point(p.at), true)),
        EntityKind::Polyline(p) => {
            rows.push((
                "vertices",
                "Vertices",
                K::Number,
                Number(p.vertices.len() as f64),
                false,
            ));
            rows.push(("width", "Global Width", K::Length, Number(p.width), true));
            let length = polyline_length(&p.vertices, p.closed);
            rows.push(("length", "Length", K::Length, Number(length), false));
            if p.closed {
                let area = polyline_area(&p.vertices).abs();
                rows.push(("area", "Area", K::Area, Number(area), false));
            }
        }
        EntityKind::XLine(x) | EntityKind::Ray(x) => {
            rows.push(("base", "Base Point", K::Point, Point(x.base), true));
            let angle = x.direction[1].atan2(x.direction[0]);
            rows.push(("angle", "Angle", K::Angle, Number(angle), false));
        }
        EntityKind::Text(t) => {
            rows.push(("text", "Contents", K::Text, Text(t.text.clone()), true));
            rows.push(("at", "Position", K::Point, Point(t.at), true));
            rows.push(("height", "Height", K::Length, Number(t.height), true));
            rows.push(("rotation", "Rotation", K::Angle, Number(t.rotation), true));
        }
        EntityKind::MText(t) => {
            rows.push(("text", "Contents", K::Text, Text(t.text.clone()), true));
            rows.push(("at", "Position", K::Point, Point(t.at), true));
            rows.push(("height", "Height", K::Length, Number(t.height), true));
            rows.push(("rotation", "Rotation", K::Angle, Number(t.rotation), true));
            rows.push(("width", "Width", K::Length, Number(t.width), true));
            mtext_rows(t, &mut rows);
        }
        EntityKind::Insert(i) => {
            rows.push(("at", "Position", K::Point, Point(i.at), true));
            rows.push(("rotation", "Rotation", K::Angle, Number(i.rotation), true));
            rows.push(("scale_x", "Scale X", K::Number, Number(i.scale[0]), true));
            rows.push(("scale_y", "Scale Y", K::Number, Number(i.scale[1]), true));
        }
        _ => {}
    }
    rows
}

/// The length along a polyline's vertices, its bulges as arcs.
pub fn polyline_length(vertices: &[Vertex], closed: bool) -> f64 {
    let n = vertices.len();
    if n < 2 {
        return 0.0;
    }
    let segments = if closed { n } else { n - 1 };
    (0..segments)
        .map(|i| {
            let (a, b) = (&vertices[i], &vertices[(i + 1) % n]);
            let chord = (b.at[0] - a.at[0]).hypot(b.at[1] - a.at[1]);
            if a.bulge == 0.0 {
                chord
            } else {
                // The included angle is four times the bulge's arctangent.
                let angle = 4.0 * a.bulge.atan();
                let radius = chord / (2.0 * (angle / 2.0).sin()).abs();
                (angle * radius).abs()
            }
        })
        .sum()
}

/// The signed area a closed polyline's vertices enclose (straight
/// segments, each bulge's circular segment added).
pub fn polyline_area(vertices: &[Vertex]) -> f64 {
    let n = vertices.len();
    if n < 2 {
        return 0.0;
    }
    let mut area = 0.0;
    for i in 0..n {
        let (a, b) = (&vertices[i], &vertices[(i + 1) % n]);
        area += a.at[0] * b.at[1] - b.at[0] * a.at[1];
        if a.bulge != 0.0 {
            let chord = (b.at[0] - a.at[0]).hypot(b.at[1] - a.at[1]);
            let angle = 4.0 * a.bulge.atan();
            let radius = chord / (2.0 * (angle / 2.0).sin()).abs();
            // The circular segment between the chord and the arc, on the
            // side the bulge's sign gives.
            let segment = 0.5 * radius * radius * (angle.abs() - angle.abs().sin());
            area += 2.0 * segment * a.bulge.signum();
        }
    }
    area / 2.0
}

fn read_length(units: &DrawingUnits, text: &str) -> Result<f64, String> {
    units
        .parse_length(text)
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("“{text}” is no length."))
}

fn read_positive(units: &DrawingUnits, text: &str) -> Result<f64, String> {
    let v = read_length(units, text)?;
    if v > 0.0 {
        Ok(v)
    } else {
        Err("It is a length more than 0.".to_string())
    }
}

fn read_angle(units: &DrawingUnits, text: &str) -> Result<f64, String> {
    units
        .parse_angle(text)
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("“{text}” is no angle."))
}

fn read_point(units: &DrawingUnits, text: &str) -> Result<P2, String> {
    let refused = || format!("“{text}” is no point: type x,y.");
    let (x, y) = text.split_once(',').ok_or_else(refused)?;
    match (units.parse_length(x), units.parse_length(y)) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok([x, y]),
        _ => Err(refused()),
    }
}

fn read_factor(text: &str) -> Result<f64, String> {
    match parse_number(text.trim()) {
        Some(v) if v.is_finite() && v != 0.0 => Ok(v),
        _ => Err(format!("“{text}” is no scale: type a number other than 0.")),
    }
}

/// Sets a geometry value of an entity from its text, as the palette's
/// field gives it (in the drawing's units and formats). Refused, in
/// words, for a key the entity has no editable value of and for a text
/// that is no such value.
pub fn set_geometry(
    entity: &mut Entity,
    key: &str,
    text: &str,
    units: &DrawingUnits,
) -> Result<(), String> {
    let text = text.trim();
    let refused = format!("A {} has no value “{key}” to set.", entity.kind.dxf_name());
    match (&mut entity.kind, key) {
        (EntityKind::Line(l), "start") => l.start = read_point(units, text)?,
        (EntityKind::Line(l), "end") => l.end = read_point(units, text)?,
        (EntityKind::Line(l), "length") => {
            let length = read_positive(units, text)?;
            let d = [l.end[0] - l.start[0], l.end[1] - l.start[1]];
            let now = d[0].hypot(d[1]);
            if now == 0.0 {
                return Err("A line of no length has no direction to lengthen.".to_string());
            }
            l.end = [
                l.start[0] + d[0] / now * length,
                l.start[1] + d[1] / now * length,
            ];
        }
        (EntityKind::Circle(c), "center") => c.center = read_point(units, text)?,
        (EntityKind::Circle(c), "radius") => c.radius = read_positive(units, text)?,
        (EntityKind::Circle(c), "diameter") => c.radius = read_positive(units, text)? / 2.0,
        (EntityKind::Arc(a), "center") => a.center = read_point(units, text)?,
        (EntityKind::Arc(a), "radius") => a.radius = read_positive(units, text)?,
        (EntityKind::Arc(a), "start_angle") => a.start_angle = read_angle(units, text)?,
        (EntityKind::Arc(a), "end_angle") => a.end_angle = read_angle(units, text)?,
        (EntityKind::Ellipse(e), "center") => e.center = read_point(units, text)?,
        (EntityKind::Point(p), "at") => p.at = read_point(units, text)?,
        (EntityKind::Polyline(p), "width") => {
            let width = read_length(units, text)?;
            if width < 0.0 {
                return Err("A width is 0 or more.".to_string());
            }
            p.width = width;
        }
        (EntityKind::XLine(x) | EntityKind::Ray(x), "base") => x.base = read_point(units, text)?,
        (EntityKind::Text(t), "text") => t.text = text.to_string(),
        (EntityKind::Text(t), "at") => t.at = read_point(units, text)?,
        (EntityKind::Text(t), "height") => t.height = read_positive(units, text)?,
        (EntityKind::Text(t), "rotation") => t.rotation = read_angle(units, text)?,
        (EntityKind::MText(t), "text") => t.text = text.to_string(),
        (EntityKind::MText(t), "at") => t.at = read_point(units, text)?,
        (EntityKind::MText(t), "height") => t.height = read_positive(units, text)?,
        (EntityKind::MText(t), "rotation") => t.rotation = read_angle(units, text)?,
        (EntityKind::MText(t), "width") => {
            let width = read_length(units, text)?;
            if width < 0.0 {
                return Err("A width is 0 or more.".to_string());
            }
            t.width = width;
        }
        (EntityKind::MText(t), key) if MTEXT_KEYS.contains(&key) => set_mtext(t, key, text, units)?,
        (EntityKind::Insert(i), "at") => i.at = read_point(units, text)?,
        (EntityKind::Insert(i), "rotation") => i.rotation = read_angle(units, text)?,
        (EntityKind::Insert(i), "scale_x") => i.scale[0] = read_factor(text)?,
        (EntityKind::Insert(i), "scale_y") => i.scale[1] = read_factor(text)?,
        _ => return Err(refused),
    }
    Ok(())
}

// A multiline text's line spacing, background mask and columns
// (mitcad#5222).

/// The keys of a multiline text's rows besides its place and size.
const MTEXT_KEYS: [&str; 9] = [
    "line_spacing_style",
    "line_spacing",
    "background_mask",
    "mask_offset",
    "columns",
    "column_count",
    "column_width",
    "gutter",
    "column_height",
];

/// A mask as its row shows it: `Off`, `Background` (the drawing's) or its
/// color as the palette names colors.
fn mask_shown(mask: Option<&Mask>) -> String {
    match mask {
        None => "Off".to_string(),
        Some(Mask { color: None, .. }) => "Background".to_string(),
        Some(Mask {
            color: Some(color), ..
        }) => color_name(*color),
    }
}

/// A mask typed: `off`, `background`, a standard color's name, an index
/// (`30`, `Color 30`) or `#rrggbb`; its offset and frame kept.
fn mask_typed(text: &str, was: Option<&Mask>) -> Result<Option<Mask>, String> {
    let kept = was.copied().unwrap_or_default();
    let lower = text.trim().to_lowercase();
    let named = [
        "red", "yellow", "green", "cyan", "blue", "magenta", "white", "gray",
    ];
    let color = match lower.as_str() {
        "off" | "none" => return Ok(None),
        "background" => None,
        other => {
            let index = named
                .iter()
                .position(|n| *n == other)
                .map(|i| i as u8 + 1)
                .or_else(|| {
                    other
                        .strip_prefix("color")
                        .unwrap_or(other)
                        .trim()
                        .parse::<u8>()
                        .ok()
                        .filter(|i| *i >= 1)
                });
            match index {
                Some(i) => Some(Color::Index(i)),
                None => {
                    let hex = other.strip_prefix('#').filter(|h| h.len() == 6);
                    let rgb = hex.and_then(|h| u32::from_str_radix(h, 16).ok());
                    let Some(v) = rgb else {
                        return Err(format!(
                            "“{}” is no mask: type off, background or a color.",
                            text.trim()
                        ));
                    };
                    Some(Color::Rgb([(v >> 16) as u8, (v >> 8) as u8, v as u8]))
                }
            }
        }
    };
    Ok(Some(Mask { color, ..kept }))
}

fn columns_shown(columns: Option<&Columns>) -> &'static str {
    match columns.map(|c| c.kind) {
        None => "None",
        Some(ColumnKind::Static) => "Static",
        Some(ColumnKind::Dynamic) => "Dynamic",
    }
}

/// A multiline text's rows after its width: its line spacing's style and
/// factor, its mask and the mask's offset, its columns with their count,
/// width, gutter and height.
fn mtext_rows(t: &MText, rows: &mut Vec<Row>) {
    use GeometryValue::{Number, Text};
    use ValueKind as K;
    rows.push((
        "line_spacing_style",
        "Line Spacing Style",
        K::Text,
        Text(t.spacing_style.name().to_string()),
        true,
    ));
    rows.push((
        "line_spacing",
        "Line Spacing Factor",
        K::Number,
        Number(t.line_spacing),
        true,
    ));
    let mask = t.mask.as_deref();
    rows.push((
        "background_mask",
        "Background Mask",
        K::Text,
        Text(mask_shown(mask)),
        true,
    ));
    if let Some(m) = mask {
        rows.push((
            "mask_offset",
            "Mask Offset",
            K::Number,
            Number(m.offset),
            true,
        ));
    }
    let columns = t.columns.as_deref();
    rows.push((
        "columns",
        "Columns",
        K::Text,
        Text(columns_shown(columns).to_string()),
        true,
    ));
    if let Some(c) = columns {
        if c.kind == ColumnKind::Static {
            rows.push((
                "column_count",
                "Column Count",
                K::Number,
                Number(f64::from(c.count)),
                true,
            ));
        }
        rows.push((
            "column_width",
            "Column Width",
            K::Length,
            Number(c.width),
            true,
        ));
        rows.push(("gutter", "Gutter Width", K::Length, Number(c.gutter), true));
        rows.push((
            "column_height",
            "Column Height",
            K::Length,
            Number(t.defined_height),
            true,
        ));
    }
}

/// Sets one of a multiline text's rows of [`MTEXT_KEYS`].
fn set_mtext(t: &mut MText, key: &str, text: &str, units: &DrawingUnits) -> Result<(), String> {
    let no_columns = || "The text has no columns: set its columns first.".to_string();
    match key {
        "line_spacing_style" => {
            t.spacing_style = match text.trim().to_lowercase().as_str() {
                "at least" | "at_least" => SpacingStyle::AtLeast,
                "exactly" => SpacingStyle::Exactly,
                _ => return Err("Type at least or exactly.".to_string()),
            };
        }
        "line_spacing" => match parse_number(text.trim()) {
            Some(f) if f.is_finite() && (0.25..=4.0).contains(&f) => t.line_spacing = f,
            _ => return Err("A line spacing factor is from 0.25 to 4.".to_string()),
        },
        "background_mask" => t.mask = mask_typed(text, t.mask.as_deref())?.map(Box::new),
        "mask_offset" => {
            let Some(mask) = t.mask.as_deref_mut() else {
                return Err("The text has no mask: set its mask first.".to_string());
            };
            match parse_number(text.trim()) {
                Some(f) if f.is_finite() && (1.0..=5.0).contains(&f) => mask.offset = f,
                _ => return Err("A mask's offset is from 1 to 5.".to_string()),
            }
        }
        "columns" => {
            let kind = match text.trim().to_lowercase().as_str() {
                "none" | "no columns" => None,
                "static" => Some(ColumnKind::Static),
                "dynamic" => Some(ColumnKind::Dynamic),
                _ => return Err("Type none, static or dynamic.".to_string()),
            };
            t.columns = match (kind, t.columns.take()) {
                (None, _) => None,
                (Some(kind), Some(mut c)) => {
                    c.kind = kind;
                    if kind == ColumnKind::Static {
                        c.count = c.count.max(2);
                    }
                    Some(c)
                }
                (Some(kind), None) => Some(Box::new(Columns {
                    kind,
                    count: if kind == ColumnKind::Static { 2 } else { 1 },
                    width: t.width,
                    gutter: 0.0,
                    auto_height: kind == ColumnKind::Dynamic,
                    reversed: false,
                    heights: Vec::new(),
                })),
            };
        }
        "column_count" => {
            let c = t.columns.as_deref_mut().ok_or_else(no_columns)?;
            match parse_number(text.trim()) {
                Some(n) if n.fract() == 0.0 && (2.0..=100.0).contains(&n) => c.count = n as u16,
                _ => return Err("A text has from 2 to 100 static columns.".to_string()),
            }
        }
        "column_width" => {
            let width = read_positive(units, text)?;
            let c = t.columns.as_deref_mut().ok_or_else(no_columns)?;
            c.width = width;
            t.width = width;
        }
        "gutter" => {
            let gutter = read_length(units, text)?;
            if gutter < 0.0 {
                return Err("A gutter's width is 0 or more.".to_string());
            }
            t.columns.as_deref_mut().ok_or_else(no_columns)?.gutter = gutter;
        }
        "column_height" => {
            let height = read_length(units, text)?;
            if height < 0.0 {
                return Err("A column's height is 0 or more.".to_string());
            }
            t.columns.as_deref().ok_or_else(no_columns)?;
            t.defined_height = height;
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
#[path = "properties/tests.rs"]
mod tests;
