// SPDX-License-Identifier: MIT
//! The Properties palette's rows of every entity kind (mitcad#5217): the
//! geometry rows of [`super::geometry`] and each kind's own values (a
//! text's style and justification, a hatch's pattern, a dimension's style
//! and overrides, a block reference's attributes and dynamic properties,
//! and so on), merged over a selection of one kind (a value the entities
//! differ in is none), with the choices a row takes, and set from their
//! typed texts as one entity's change.
//!
//! The rows of one entity are cheap to build: a selection of a hundred
//! thousand entities of one kind is merged row by row without keeping
//! each entity's rows. The choices of a row (styles, patterns) are worked
//! out once, after merging ([`add_choices`]); a block reference's dynamic
//! properties are read only for a selection of a few
//! ([`DYNAMIC_LIMIT`]).

use std::collections::HashMap;

use serde::Serialize;

use mitcad_geom2d::geometry::{P2, add, scale, sub};

use super::{GeometryValue, ValueKind, geometry, set_geometry, show};
use crate::annotation::{Annotate, Annotative};
use crate::dimension;
use crate::dimension::style::{
    DimVars, dimension_of, dimension_of_mut, set_override, variable_value,
};
use crate::dimension::style_edit::style_named;
use crate::dimension::value::{is_angle, measure, measure_arc};
use crate::dynamic::layout::ParameterKind;
use crate::dynamic::{
    DynamicValue, dynamic_block, flip_states, lookup_rows, parameter_named, reference,
    set_dynamic_value,
};
use crate::entity::{
    Color, Entity, EntityKind, GRADIENT_NAMES, PatternLine, PlotStyleRef, Transparency,
};
use crate::hatch::library;
use crate::layers::color_name;
use crate::space::{Drafting, SpaceId};
use crate::spline_edit::{self, SplineEdit};
use crate::tables::TableEntry;
use crate::units::{DrawingUnits, parse_number};

/// The key prefix of a block reference's attribute rows (`attribute:TAG`).
pub const ATTRIBUTE: &str = "attribute:";
/// The key prefix of a block reference's dynamic property rows
/// (`dynamic:<parameter>`), set through [`crate::dynamic::set_dynamic_value`].
pub const DYNAMIC: &str = "dynamic:";
/// The key prefix of a table's cell rows (`cell:<index>`).
pub const CELL: &str = "cell:";
/// The most block references whose dynamic properties are read for one
/// palette.
pub const DYNAMIC_LIMIT: usize = 256;
/// The most cells of a table given a row each.
pub const CELL_LIMIT: usize = 100;

const YES: &str = "Yes";
const NO: &str = "No";

/// A text's justifications by their names, with DXF 72 and 73.
pub const JUSTIFY: [(&str, u8, u8); 15] = [
    ("Left", 0, 0),
    ("Center", 1, 0),
    ("Right", 2, 0),
    ("Align", 3, 0),
    ("Middle", 4, 0),
    ("Fit", 5, 0),
    ("Top Left", 0, 3),
    ("Top Center", 1, 3),
    ("Top Right", 2, 3),
    ("Middle Left", 0, 2),
    ("Middle Center", 1, 2),
    ("Middle Right", 2, 2),
    ("Bottom Left", 0, 1),
    ("Bottom Center", 1, 1),
    ("Bottom Right", 2, 1),
];

/// A multiline text's attachments by their names (DXF 71, 1 to 9).
pub const ATTACHMENT: [&str; 9] = [
    "Top Left",
    "Top Center",
    "Top Right",
    "Middle Left",
    "Middle Center",
    "Middle Right",
    "Bottom Left",
    "Bottom Center",
    "Bottom Right",
];

/// A hatch's island detection by its names (DXF 75).
pub const ISLANDS: [&str; 3] = ["Normal", "Outer", "Ignore"];

/// A multileader's leader types by their names (DXF 170).
pub const LEADER_TYPE: [&str; 3] = ["None", "Straight", "Spline"];

/// A multileader's arrowhead when it names no block.
pub const CLOSED_FILLED: &str = "Closed Filled";

/// One row of the Properties palette.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PaletteRow {
    /// What the JSON and the app know it by (`radius`, `text_style`,
    /// `attribute:NAME`).
    pub key: String,
    /// Its label in English (the app has its own, translated, for the
    /// fixed keys; an attribute's tag and a parameter's label as the
    /// block names them).
    pub label: String,
    pub kind: ValueKind,
    /// None where the entities differ.
    pub value: Option<GeometryValue>,
    /// The value in the drawing's formats, as it can be typed again; empty
    /// where the entities differ.
    pub shown: String,
    /// Whether it can be set (else worked out or read only).
    pub editable: bool,
    /// The values it takes, when it takes one of a list.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub choices: Vec<String>,
}

fn row(
    units: &DrawingUnits,
    key: impl Into<String>,
    label: impl Into<String>,
    kind: ValueKind,
    value: GeometryValue,
    editable: bool,
) -> PaletteRow {
    PaletteRow {
        key: key.into(),
        label: label.into(),
        shown: show(units, kind, &value),
        kind,
        value: Some(value),
        editable,
        choices: Vec::new(),
    }
}

fn yes_no(on: bool) -> GeometryValue {
    GeometryValue::Text(if on { YES } else { NO }.to_string())
}

fn text(t: impl Into<String>) -> GeometryValue {
    GeometryValue::Text(t.into())
}

fn name_of<T: TableEntry>(table: &crate::tables::Table<T>, h: crate::Handle) -> String {
    table
        .get(h)
        .map(|e| e.name().to_string())
        .unwrap_or_default()
}

/// A table's column letters of a column index (0 `A`, 26 `AA`).
pub fn column_letters(mut column: usize) -> String {
    let mut out = Vec::new();
    loop {
        out.push(b'A' + (column % 26) as u8);
        if column < 26 {
            break;
        }
        column = column / 26 - 1;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// A transparency as the palette shows it: `ByLayer`, `ByBlock` or a
/// percent (0 opaque to 90).
pub fn transparency_shown(t: Transparency) -> String {
    match t {
        Transparency::ByLayer => "ByLayer".to_string(),
        Transparency::ByBlock => "ByBlock".to_string(),
        Transparency::Alpha(a) => percent_of_alpha(a).to_string(),
    }
}

/// The percent of transparency (0 opaque) of an alpha (255 opaque).
pub fn percent_of_alpha(alpha: u8) -> u8 {
    (100.0 - f64::from(alpha) * 100.0 / 255.0)
        .round()
        .clamp(0.0, 100.0) as u8
}

/// The alpha (255 opaque) of a percent of transparency (0 opaque).
pub fn alpha_of_percent(percent: u8) -> u8 {
    (255.0 * (100.0 - f64::from(percent.min(100))) / 100.0).round() as u8
}

/// A transparency as typed: `ByLayer`, `ByBlock` or a percent from 0 to
/// 90.
pub fn parse_transparency(typed: &str) -> Result<Transparency, String> {
    let t = typed.trim();
    match t.to_lowercase().as_str() {
        "bylayer" | "by_layer" => return Ok(Transparency::ByLayer),
        "byblock" | "by_block" => return Ok(Transparency::ByBlock),
        _ => {}
    }
    match parse_number(t.trim_end_matches('%')) {
        Some(v) if (0.0..=90.0).contains(&v) => {
            Ok(Transparency::Alpha(alpha_of_percent(v.round() as u8)))
        }
        _ => Err(format!(
            "“{t}” is no transparency: type ByLayer, ByBlock or a percent from 0 to 90."
        )),
    }
}

/// A color as typed in a row: a name the palette shows (`Red`,
/// `Color 30`), an index from 1 to 255 or `#rrggbb`.
pub fn parse_color(typed: &str) -> Result<Color, String> {
    let t = typed.trim();
    if let Some(hex) = t.strip_prefix('#')
        && hex.len() == 6
        && let Ok(v) = u32::from_str_radix(hex, 16)
    {
        return Ok(Color::Rgb([(v >> 16) as u8, (v >> 8) as u8, v as u8]));
    }
    let index = t
        .strip_prefix("Color ")
        .or_else(|| t.strip_prefix("color "))
        .unwrap_or(t);
    if let Ok(i) = index.trim().parse::<u8>()
        && i >= 1
    {
        return Ok(Color::Index(i));
    }
    (1..=8u8)
        .map(Color::Index)
        .find(|c| color_name(*c).eq_ignore_ascii_case(t))
        .ok_or_else(|| format!("“{t}” is no color: type a color's name, 1 to 255 or #rrggbb."))
}

/// The rows of an entity: its geometry's, then its kind's own, in the
/// palette's order. `dynamic` reads a block reference's dynamic
/// properties.
pub fn rows(d: &Drafting, entity: &Entity, units: &DrawingUnits, dynamic: bool) -> Vec<PaletteRow> {
    use GeometryValue::{Number, Point};
    use ValueKind as K;
    let t = &d.tables;
    let mut out: Vec<PaletteRow> = Vec::new();
    if let EntityKind::Insert(i) = &entity.kind {
        out.push(row(
            units,
            "name",
            "Name",
            K::Text,
            text(name_of(&t.blocks, i.block)),
            false,
        ));
    }
    out.extend(geometry(entity, units).into_iter().map(|f| PaletteRow {
        key: f.key.to_string(),
        label: f.label.to_string(),
        kind: f.kind,
        value: Some(f.value),
        shown: f.shown,
        editable: f.editable,
        choices: Vec::new(),
    }));
    let annotative = |out: &mut Vec<PaletteRow>| {
        out.push(row(
            units,
            "annotative",
            "Annotative",
            K::Text,
            yes_no(entity.common.annotative.is_some()),
            true,
        ));
    };
    match &entity.kind {
        EntityKind::Text(x) => {
            out.push(row(
                units,
                "text_style",
                "Style",
                K::Text,
                text(name_of(&t.text_styles, x.style)),
                true,
            ));
            let justify = JUSTIFY
                .iter()
                .find(|(_, h, v)| *h == x.halign && *v == x.valign)
                .map_or("Left", |(n, _, _)| *n);
            out.push(row(
                units,
                "justify",
                "Justify",
                K::Text,
                text(justify),
                true,
            ));
            out.push(row(
                units,
                "width_factor",
                "Width Factor",
                K::Number,
                Number(x.width_factor),
                true,
            ));
            out.push(row(
                units,
                "oblique",
                "Obliquing",
                K::Sweep,
                Number(x.oblique),
                true,
            ));
            annotative(&mut out);
        }
        EntityKind::MText(x) => {
            out.push(row(
                units,
                "text_style",
                "Style",
                K::Text,
                text(name_of(&t.text_styles, x.style)),
                true,
            ));
            let attachment = ATTACHMENT
                .get(usize::from(x.attachment.clamp(1, 9)) - 1)
                .copied()
                .unwrap_or("Top Left");
            out.push(row(
                units,
                "attachment",
                "Justify",
                K::Text,
                text(attachment),
                true,
            ));
            annotative(&mut out);
        }
        EntityKind::AttDef(a) => {
            out.push(row(units, "tag", "Tag", K::Text, text(a.tag.clone()), true));
            out.push(row(
                units,
                "prompt",
                "Prompt",
                K::Text,
                text(a.prompt.clone()),
                true,
            ));
            out.push(row(
                units,
                "default",
                "Default",
                K::Text,
                text(a.text.text.clone()),
                true,
            ));
            out.push(row(
                units,
                "at",
                "Position",
                K::Point,
                Point(a.text.at),
                true,
            ));
            out.push(row(
                units,
                "height",
                "Height",
                K::Length,
                Number(a.text.height),
                true,
            ));
            out.push(row(
                units,
                "rotation",
                "Rotation",
                K::Angle,
                Number(a.text.rotation),
                true,
            ));
            out.push(row(
                units,
                "text_style",
                "Style",
                K::Text,
                text(name_of(&t.text_styles, a.text.style)),
                true,
            ));
            for (key, label, bit) in [
                ("invisible", "Invisible", 1u8),
                ("constant", "Constant", 2),
                ("verify", "Verify", 4),
                ("preset", "Preset", 8),
            ] {
                out.push(row(
                    units,
                    key,
                    label,
                    K::Text,
                    yes_no(a.modes & bit != 0),
                    true,
                ));
            }
            annotative(&mut out);
        }
        EntityKind::Spline(s) => {
            out.push(row(
                units,
                "degree",
                "Degree",
                K::Number,
                Number(f64::from(s.degree)),
                false,
            ));
            out.push(row(
                units,
                "control_points",
                "Control Points",
                K::Number,
                Number(s.control.len() as f64),
                false,
            ));
            out.push(row(
                units,
                "fit_points",
                "Fit Points",
                K::Number,
                Number(s.fit.len() as f64),
                false,
            ));
            out.push(row(
                units,
                "closed",
                "Closed",
                K::Text,
                yes_no(s.closed || s.periodic),
                false,
            ));
            // A spline through fit points: how far it may pass from them,
            // refitted when set (mitcad#5316).
            if !s.fit.is_empty() {
                out.push(row(
                    units,
                    "fit_tolerance",
                    "Fit Tolerance",
                    K::Length,
                    Number(s.fit_tolerance),
                    true,
                ));
            }
        }
        EntityKind::Hatch(h) => {
            let user = library::is_user(&h.pattern);
            let pattern = if h.gradient.is_some() {
                "Gradient"
            } else {
                h.pattern.as_str()
            };
            out.push(row(
                units,
                "pattern",
                "Pattern Name",
                K::Text,
                text(pattern),
                h.gradient.is_none(),
            ));
            if !h.solid && !user {
                out.push(row(
                    units,
                    "pattern_scale",
                    "Scale",
                    K::Number,
                    Number(h.scale),
                    true,
                ));
            }
            if !h.solid {
                out.push(row(
                    units,
                    "pattern_angle",
                    "Angle",
                    K::Sweep,
                    Number(h.angle),
                    true,
                ));
            }
            if user {
                out.push(row(
                    units,
                    "spacing",
                    "Spacing",
                    K::Length,
                    Number(user_spacing(&h.pattern_lines)),
                    true,
                ));
                out.push(row(
                    units,
                    "double",
                    "Double",
                    K::Text,
                    yes_no(h.double),
                    true,
                ));
            }
            let islands = ISLANDS
                .get(usize::from(h.style))
                .copied()
                .unwrap_or("Normal");
            out.push(row(
                units,
                "islands",
                "Island Detection",
                K::Text,
                text(islands),
                true,
            ));
            out.push(row(
                units,
                "associative",
                "Associative",
                K::Text,
                yes_no(h.associative),
                h.associative,
            ));
            if let Some(g) = &h.gradient {
                out.push(row(
                    units,
                    "gradient",
                    "Gradient",
                    K::Text,
                    text(g.name.clone()),
                    true,
                ));
                out.push(row(
                    units,
                    "gradient_angle",
                    "Gradient Angle",
                    K::Sweep,
                    Number(g.angle),
                    true,
                ));
                for (i, key, label) in [
                    (0, "gradient_color_1", "Color 1"),
                    (1, "gradient_color_2", "Color 2"),
                ] {
                    if let Some(c) = g.colors.get(i) {
                        out.push(row(units, key, label, K::Text, text(color_name(*c)), true));
                    }
                }
            }
            annotative(&mut out);
        }
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_) => {
            let Some(dim) = dimension_of(&entity.kind) else {
                return out;
            };
            let angle = matches!(&entity.kind, EntityKind::Dimension(x) if is_angle(x.kind));
            out.push(row(
                units,
                "dim_style",
                "Dim Style",
                K::Text,
                text(name_of(&t.dim_styles, dim.style)),
                true,
            ));
            out.push(row(
                units,
                "text_override",
                "Text Override",
                K::Text,
                text(dim.text.clone()),
                true,
            ));
            let measured = dim.measurement.or_else(|| match &entity.kind {
                EntityKind::Dimension(x) => measure(x),
                EntityKind::ArcDimension(x) => measure_arc(x),
                _ => None,
            });
            if let Some(v) = measured {
                let kind = if angle { K::Sweep } else { K::Length };
                out.push(row(
                    units,
                    "measurement",
                    "Measurement",
                    kind,
                    Number(v),
                    false,
                ));
            }
            if let Some(vars) = DimVars::of_entity(d, entity) {
                out.push(row(
                    units,
                    "dim_text_height",
                    "Text Height",
                    K::Length,
                    Number(vars.text_height),
                    true,
                ));
                out.push(row(
                    units,
                    "dim_arrow_size",
                    "Arrow Size",
                    K::Length,
                    Number(vars.arrow_size),
                    true,
                ));
                out.push(row(
                    units,
                    "dim_extension_beyond",
                    "Ext Line Ext",
                    K::Length,
                    Number(vars.extension_beyond),
                    true,
                ));
                out.push(row(
                    units,
                    "dim_extension_offset",
                    "Ext Line Offset",
                    K::Length,
                    Number(vars.extension_offset),
                    true,
                ));
                let decimals = if angle {
                    vars.angle_decimals
                } else {
                    vars.decimals
                };
                out.push(row(
                    units,
                    "dim_precision",
                    "Precision",
                    K::Number,
                    Number(f64::from(decimals)),
                    true,
                ));
            }
            annotative(&mut out);
        }
        EntityKind::Leader(l) => {
            out.push(row(
                units,
                "dim_style",
                "Dim Style",
                K::Text,
                text(name_of(&t.dim_styles, l.style)),
                true,
            ));
            out.push(row(
                units,
                "arrow",
                "Arrowhead",
                K::Text,
                yes_no(l.arrow),
                true,
            ));
            let path = if l.spline { "Spline" } else { "Straight" };
            out.push(row(units, "path", "Leader Type", K::Text, text(path), true));
            out.push(row(
                units,
                "hookline",
                "Landing",
                K::Text,
                yes_no(l.hookline),
                false,
            ));
            out.push(row(
                units,
                "vertices",
                "Vertices",
                K::Number,
                Number(l.vertices.len() as f64),
                false,
            ));
            annotative(&mut out);
        }
        EntityKind::MLeader(m) => {
            out.push(row(
                units,
                "mleader_style",
                "Multileader Style",
                K::Text,
                text(name_of(&t.mleader_styles, m.style)),
                true,
            ));
            let kind = LEADER_TYPE
                .get(usize::from(m.leader_type))
                .copied()
                .unwrap_or("Straight");
            out.push(row(
                units,
                "leader_type",
                "Leader Type",
                K::Text,
                text(kind),
                true,
            ));
            let arrow = m
                .arrow
                .map_or_else(|| CLOSED_FILLED.to_string(), |b| name_of(&t.blocks, b));
            out.push(row(
                units,
                "arrowhead",
                "Arrowhead",
                K::Text,
                text(arrow),
                true,
            ));
            out.push(row(
                units,
                "arrow_size",
                "Arrowhead Size",
                K::Length,
                Number(m.arrow_size),
                true,
            ));
            out.push(row(
                units,
                "landing",
                "Landing",
                K::Text,
                yes_no(m.landing),
                true,
            ));
            out.push(row(
                units,
                "dogleg",
                "Dogleg",
                K::Text,
                yes_no(m.dogleg),
                true,
            ));
            out.push(row(
                units,
                "landing_gap",
                "Landing Gap",
                K::Length,
                Number(m.landing_gap),
                true,
            ));
            out.push(row(
                units,
                "mleader_scale",
                "Overall Scale",
                K::Number,
                Number(m.scale),
                true,
            ));
            annotative(&mut out);
        }
        EntityKind::Table(x) => {
            out.push(row(
                units,
                "table_style",
                "Table Style",
                K::Text,
                text(name_of(&t.table_styles, x.style)),
                true,
            ));
            out.push(row(units, "at", "Position", K::Point, Point(x.at), true));
            let (rows_n, columns) = (x.row_heights.len(), x.column_widths.len());
            out.push(row(
                units,
                "rows",
                "Rows",
                K::Number,
                Number(rows_n as f64),
                false,
            ));
            out.push(row(
                units,
                "columns",
                "Columns",
                K::Number,
                Number(columns as f64),
                false,
            ));
            if columns > 0 {
                for (i, cell) in x.cells.iter().enumerate().take(CELL_LIMIT) {
                    let label = format!("Cell {}{}", column_letters(i % columns), i / columns + 1);
                    out.push(row(
                        units,
                        format!("{CELL}{i}"),
                        label,
                        K::Text,
                        text(cell.text.clone()),
                        true,
                    ));
                }
            }
        }
        EntityKind::Image(x) => {
            let width = x.u[0].hypot(x.u[1]) * x.size[0];
            let height = x.v[0].hypot(x.v[1]) * x.size[1];
            out.push(row(units, "at", "Position", K::Point, Point(x.at), true));
            out.push(row(
                units,
                "rotation",
                "Rotation",
                K::Angle,
                Number(x.u[1].atan2(x.u[0])),
                true,
            ));
            out.push(row(units, "width", "Width", K::Length, Number(width), true));
            out.push(row(
                units,
                "height",
                "Height",
                K::Length,
                Number(height),
                false,
            ));
            out.push(row(units, "scale", "Scale", K::Number, Number(width), true));
            out.push(row(
                units,
                "fade",
                "Fade",
                K::Number,
                Number(f64::from(x.fade)),
                true,
            ));
            out.push(row(
                units,
                "brightness",
                "Brightness",
                K::Number,
                Number(f64::from(x.brightness)),
                true,
            ));
            out.push(row(
                units,
                "contrast",
                "Contrast",
                K::Number,
                Number(f64::from(x.contrast)),
                true,
            ));
            out.push(row(
                units,
                "clipped",
                "Show Clipped",
                K::Text,
                yes_no(x.clipping),
                !x.clip.is_empty(),
            ));
        }
        // Its frame's place, turn and scale (its boundary mapped with it)
        // and its clip (mitcad#5316).
        EntityKind::Wipeout(w) => {
            let frame = w.frame();
            out.push(row(
                units,
                "at",
                "Position",
                K::Point,
                Point(frame.at),
                true,
            ));
            out.push(row(
                units,
                "rotation",
                "Rotation",
                K::Angle,
                Number(frame.rotation()),
                true,
            ));
            out.push(row(
                units,
                "scale",
                "Scale",
                K::Number,
                Number(frame.width()),
                true,
            ));
            out.push(row(
                units,
                "clipped",
                "Show Clipped",
                K::Text,
                yes_no(w.clipping),
                true,
            ));
            out.push(row(
                units,
                "vertices",
                "Vertices",
                K::Number,
                Number(w.boundary.len() as f64),
                false,
            ));
        }
        EntityKind::Viewport(v) => {
            out.push(row(
                units,
                "center",
                "Center",
                K::Point,
                Point(v.center),
                true,
            ));
            out.push(row(
                units,
                "width",
                "Width",
                K::Length,
                Number(v.width),
                true,
            ));
            out.push(row(
                units,
                "height",
                "Height",
                K::Length,
                Number(v.height),
                true,
            ));
            if v.view_height > 0.0 {
                out.push(row(
                    units,
                    "custom_scale",
                    "Custom Scale",
                    K::Number,
                    Number(v.height / v.view_height),
                    true,
                ));
            }
            out.push(row(
                units,
                "display_locked",
                "Display Locked",
                K::Text,
                yes_no(v.flags & VIEWPORT_LOCKED != 0),
                true,
            ));
            out.push(row(
                units,
                "frozen_layers",
                "Frozen Layers",
                K::Number,
                Number(v.frozen_layers.len() as f64),
                false,
            ));
        }
        EntityKind::MLine(m) => {
            out.push(row(
                units,
                "mline_style",
                "Style",
                K::Text,
                text(name_of(&t.mline_styles, m.style)),
                false,
            ));
            out.push(row(
                units,
                "mline_scale",
                "Scale",
                K::Number,
                Number(m.scale),
                true,
            ));
            let justification = ["Top", "Zero", "Bottom"]
                .get(usize::from(m.justification))
                .copied()
                .unwrap_or("Top");
            out.push(row(
                units,
                "mline_justification",
                "Justification",
                K::Text,
                text(justification),
                false,
            ));
        }
        EntityKind::Tolerance(x) => {
            out.push(row(units, "at", "Position", K::Point, Point(x.at), true));
            out.push(row(
                units,
                "dim_style",
                "Dim Style",
                K::Text,
                text(name_of(&t.dim_styles, x.style)),
                true,
            ));
        }
        EntityKind::Solid(s) | EntityKind::Trace(s) => {
            for (i, label) in ["Vertex 1", "Vertex 2", "Vertex 3", "Vertex 4"]
                .iter()
                .enumerate()
            {
                out.push(row(
                    units,
                    format!("corner_{}", i + 1),
                    *label,
                    K::Point,
                    Point(s.corners[i]),
                    true,
                ));
            }
        }
        EntityKind::Insert(i) => {
            for a in &i.attributes {
                out.push(row(
                    units,
                    format!("{ATTRIBUTE}{}", a.tag),
                    a.tag.clone(),
                    K::Text,
                    text(a.text.clone()),
                    true,
                ));
            }
            if dynamic {
                out.extend(dynamic_rows(d, entity, units));
            }
            annotative(&mut out);
        }
        _ => {}
    }
    if !entity.kind.can_be_annotative() {
        out.retain(|r| r.key != "annotative");
    }
    out
}

/// A viewport's flag of a locked display (DXF 90).
pub const VIEWPORT_LOCKED: u32 = 16384;

/// A user-defined hatch's spacing: its first family's distance between
/// lines.
fn user_spacing(lines: &[PatternLine]) -> f64 {
    lines
        .first()
        .map_or(library::DEFAULT_SPACING, |l| l.offset[0].hypot(l.offset[1]))
}

/// A block reference's dynamic properties as rows, each with the values
/// its parameter takes.
fn dynamic_rows(d: &Drafting, entity: &Entity, units: &DrawingUnits) -> Vec<PaletteRow> {
    let Some(r) = reference(d, entity) else {
        return Vec::new();
    };
    let def = dynamic_block(d, r.block);
    r.values
        .iter()
        .map(|v| {
            let (kind, value) = match &v.value {
                DynamicValue::Number(n) => (ValueKind::Length, GeometryValue::Number(*n)),
                DynamicValue::Pair(p) => (ValueKind::Point, GeometryValue::Point(*p)),
                DynamicValue::Text(t) => (ValueKind::Text, GeometryValue::Text(t.clone())),
            };
            let mut out = row(
                units,
                format!("{DYNAMIC}{}", v.parameter),
                v.label.clone(),
                kind,
                value,
                v.settable,
            );
            if let Some(def) = &def
                && let Some(p) = parameter_named(def, &v.parameter)
            {
                out.choices = match p.kind {
                    ParameterKind::Visibility => p.states.clone(),
                    ParameterKind::Flip => flip_states(p).to_vec(),
                    ParameterKind::Lookup => lookup_rows(def, p),
                    ParameterKind::Linear => p
                        .values
                        .as_ref()
                        .and_then(|s| s.allowed())
                        .map(|list| list.iter().map(|x| units.show_length(*x)).collect())
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
            }
            out
        })
        .collect()
}

/// Merges the rows of one more entity of the same kind into `merged`:
/// rows it lacks are dropped, values it differs in become none.
pub fn merge_into(merged: &mut Vec<PaletteRow>, next: &[PaletteRow]) {
    merged.retain_mut(|m| match next.iter().find(|n| n.key == m.key) {
        None => false,
        Some(n) => {
            if m.value != n.value {
                m.value = None;
                m.shown.clear();
            }
            m.editable &= n.editable;
            if m.choices != n.choices {
                m.choices.retain(|c| n.choices.contains(c));
            }
            true
        }
    });
}

/// The rows a selection of one kind shares, merged; none for a selection
/// of several kinds. Block references' dynamic properties are read when
/// they are at most [`DYNAMIC_LIMIT`].
pub fn selection_rows<'a>(
    d: &Drafting,
    entities: impl IntoIterator<Item = &'a Entity>,
    units: &DrawingUnits,
    dynamic: bool,
) -> Vec<PaletteRow> {
    let mut merged: Option<Vec<PaletteRow>> = None;
    let mut kind: Option<&str> = None;
    for e in entities {
        let name = e.kind.dxf_name();
        match kind {
            Some(k) if k != name => return Vec::new(),
            _ => kind = Some(name),
        }
        let these = rows(d, e, units, dynamic);
        match &mut merged {
            None => merged = Some(these),
            Some(m) => merge_into(m, &these),
        }
    }
    let mut out = merged.unwrap_or_default();
    add_choices(d, &mut out);
    out
}

/// Fills in the choices of the rows that take one of a list: styles,
/// patterns, justifications, yes or no.
pub fn add_choices(d: &Drafting, rows: &mut [PaletteRow]) {
    let t = &d.tables;
    let names = |mut list: Vec<String>| {
        list.sort_by_key(|n| n.to_lowercase());
        list
    };
    for r in rows.iter_mut() {
        if !r.choices.is_empty() || r.key.starts_with(DYNAMIC) {
            continue;
        }
        r.choices = match r.key.as_str() {
            "text_style" => names(t.text_styles.iter().map(|s| s.name().to_string()).collect()),
            "dim_style" => names(t.dim_styles.iter().map(|s| s.name().to_string()).collect()),
            "mleader_style" => names(
                t.mleader_styles
                    .iter()
                    .map(|s| s.name().to_string())
                    .collect(),
            ),
            "table_style" => names(
                t.table_styles
                    .iter()
                    .map(|s| s.name().to_string())
                    .collect(),
            ),
            "mline_style" => names(
                t.mline_styles
                    .iter()
                    .map(|s| s.name().to_string())
                    .collect(),
            ),
            "pattern" => library::names(),
            "justify" => JUSTIFY.iter().map(|(n, _, _)| n.to_string()).collect(),
            "attachment" => ATTACHMENT.iter().map(|n| n.to_string()).collect(),
            "islands" => ISLANDS.iter().map(|n| n.to_string()).collect(),
            "leader_type" => LEADER_TYPE.iter().map(|n| n.to_string()).collect(),
            "path" => vec!["Straight".to_string(), "Spline".to_string()],
            "gradient" => GRADIENT_NAMES.iter().map(|n| n.to_string()).collect(),
            "arrowhead" => {
                let mut list = vec![CLOSED_FILLED.to_string()];
                list.extend(names(
                    t.blocks
                        .iter()
                        .map(|b| b.name().to_string())
                        .filter(|n| n.starts_with('_'))
                        .collect(),
                ));
                list
            }
            "annotative" | "double" | "associative" | "arrow" | "landing" | "dogleg"
            | "clipped" | "display_locked" | "invisible" | "constant" | "verify" | "preset" => {
                vec![YES.to_string(), NO.to_string()]
            }
            _ => Vec::new(),
        };
    }
}

fn read_yes_no(typed: &str) -> Result<bool, String> {
    match typed.trim().to_lowercase().as_str() {
        "yes" | "y" | "on" | "true" | "1" => Ok(true),
        "no" | "n" | "off" | "false" | "0" => Ok(false),
        t => Err(format!("“{t}” is neither Yes nor No.")),
    }
}

fn read_number(typed: &str) -> Result<f64, String> {
    parse_number(typed.trim())
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("“{}” is no number.", typed.trim()))
}

fn read_positive_number(typed: &str) -> Result<f64, String> {
    let v = read_number(typed)?;
    if v > 0.0 {
        Ok(v)
    } else {
        Err("It is a number more than 0.".to_string())
    }
}

fn read_length(units: &DrawingUnits, typed: &str) -> Result<f64, String> {
    units
        .parse_length(typed.trim())
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("“{}” is no length.", typed.trim()))
}

fn read_positive(units: &DrawingUnits, typed: &str) -> Result<f64, String> {
    let v = read_length(units, typed)?;
    if v > 0.0 {
        Ok(v)
    } else {
        Err("It is a length more than 0.".to_string())
    }
}

/// A swept angle as typed (the drawing's angle format, without its base
/// and direction).
fn read_sweep(units: &DrawingUnits, typed: &str) -> Result<f64, String> {
    let a = units
        .parse_angle(typed.trim())
        .filter(|v| v.is_finite())
        .ok_or_else(|| format!("“{}” is no angle.", typed.trim()))?;
    // parse_angle applies the base angle and direction; a sweep has none.
    Ok(units.to_user_angle(a))
}

fn read_point(units: &DrawingUnits, typed: &str) -> Result<P2, String> {
    let refused = || format!("“{}” is no point: type x,y.", typed.trim());
    let (x, y) = typed.trim().split_once(',').ok_or_else(refused)?;
    match (units.parse_length(x), units.parse_length(y)) {
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok([x, y]),
        _ => Err(refused()),
    }
}

fn read_byte(typed: &str, max: u8) -> Result<u8, String> {
    match read_number(typed)? {
        v if (0.0..=f64::from(max)).contains(&v) => Ok(v.round() as u8),
        _ => Err(format!("It is a value from 0 to {max}.")),
    }
}

fn chosen<'a>(list: impl IntoIterator<Item = &'a str>, typed: &str) -> Option<usize> {
    list.into_iter()
        .position(|n| n.eq_ignore_ascii_case(typed.trim()))
}

/// Turns pattern lines by `turn` (radians) about the origin and scales
/// them by `ratio`.
fn transformed(lines: &[PatternLine], turn: f64, ratio: f64) -> Vec<PatternLine> {
    let (s, c) = turn.sin_cos();
    let rot = |p: P2| [(p[0] * c - p[1] * s) * ratio, (p[0] * s + p[1] * c) * ratio];
    lines
        .iter()
        .map(|l| PatternLine {
            angle: l.angle + turn,
            base: rot(l.base),
            offset: rot(l.offset),
            dashes: l.dashes.iter().map(|x| x * ratio).collect(),
        })
        .collect()
}

/// A hatch's lines worked out again from its pattern, angle, scale,
/// spacing and double; a pattern the library lacks has its lines turned
/// and scaled from `was` (angle and scale).
fn reline(h: &mut crate::entity::Hatch, mm_per_unit: f64, was: (f64, f64), spacing: f64) {
    if h.solid {
        h.pattern_lines.clear();
    } else if library::is_user(&h.pattern) {
        h.pattern_lines = library::user_lines(h.angle, spacing, h.double);
    } else if let Some(lines) = library::pattern_lines(&h.pattern, h.angle, h.scale, mm_per_unit) {
        h.pattern_lines = lines;
    } else if was.1 != 0.0 {
        h.pattern_lines = transformed(&h.pattern_lines, h.angle - was.0, h.scale / was.1);
    }
}

/// Sets a row of an entity from its typed text, as the palette's field
/// gives it; the geometry rows through [`set_geometry`]. Refused, in
/// words, for a key the entity has no value of to set and for a text that
/// is no such value. A block reference's dynamic properties are set by
/// the caller after (they change its block).
pub fn set_row(
    d: &Drafting,
    space: &SpaceId,
    entity: &mut Entity,
    key: &str,
    typed: &str,
    units: &DrawingUnits,
) -> Result<(), String> {
    let t = &d.tables;
    let typed_trim = typed.trim();
    let kind_name = entity.kind.dxf_name().to_string();
    let refused = || format!("A {kind_name} has no value “{key}” to set.");
    if geometry(entity, units)
        .iter()
        .any(|f| f.key == key && f.editable)
    {
        return set_geometry(entity, key, typed, units);
    }
    if matches!(
        entity.kind,
        EntityKind::Dimension(_) | EntityKind::ArcDimension(_)
    ) {
        return set_dimension(d, entity, key, typed, units);
    }
    if key == "annotative" {
        let on = read_yes_no(typed)?;
        if !entity.kind.can_be_annotative() {
            return Err(format!(
                "A {} cannot be annotative.",
                entity.kind.dxf_name()
            ));
        }
        match (on, entity.common.annotative.is_some()) {
            (true, false) => {
                entity.common.annotative = Some(Box::new(Annotative::at(d.current_scale())));
            }
            (false, true) => entity.common.annotative = None,
            _ => {}
        }
        return Ok(());
    }
    if let Some(tag) = key.strip_prefix(ATTRIBUTE) {
        let EntityKind::Insert(i) = &mut entity.kind else {
            return Err("Only a block reference has attributes.".to_string());
        };
        let a = i
            .attributes
            .iter_mut()
            .find(|a| a.tag.eq_ignore_ascii_case(tag))
            .ok_or_else(|| "The block reference has no attribute of that tag.".to_string())?;
        a.text = typed.to_string();
        return Ok(());
    }
    let mm_per_unit = d.mm_per_unit(space);
    match &mut entity.kind {
        EntityKind::Text(x) => match key {
            "text_style" => {
                x.style = style_of(
                    t.text_styles.by_name(typed_trim).map(|s| s.handle()),
                    typed_trim,
                )?
            }
            "justify" => {
                let i = chosen(JUSTIFY.iter().map(|(n, _, _)| *n), typed)
                    .ok_or_else(|| format!("“{typed_trim}” is no justification of a text."))?;
                let (_, h, v) = JUSTIFY[i];
                if matches!(h, 3 | 5) && x.align_at.is_none() {
                    return Err("Align and Fit take a second point: justify the text with the Text command.".to_string());
                }
                x.halign = h;
                x.valign = v;
                if h == 0 && v == 0 {
                    x.align_at = None;
                } else if x.align_at.is_none() {
                    x.align_at = Some(x.at);
                }
            }
            "width_factor" => x.width_factor = read_positive_number(typed)?,
            "oblique" => {
                let a = read_sweep(units, typed)?;
                let a = if a > std::f64::consts::PI {
                    a - std::f64::consts::TAU
                } else {
                    a
                };
                if a.abs() > 85f64.to_radians() {
                    return Err("An obliquing angle is from -85 to 85 degrees.".to_string());
                }
                x.oblique = a;
            }
            _ => return Err(refused()),
        },
        EntityKind::MText(x) => match key {
            "text_style" => {
                x.style = style_of(
                    t.text_styles.by_name(typed_trim).map(|s| s.handle()),
                    typed_trim,
                )?
            }
            "attachment" => {
                let i = chosen(ATTACHMENT, typed).ok_or_else(|| {
                    format!("“{typed_trim}” is no justification of a multiline text.")
                })?;
                x.attachment = i as u8 + 1;
            }
            _ => return Err(refused()),
        },
        EntityKind::AttDef(a) => match key {
            "tag" => {
                if typed_trim.is_empty() || typed_trim.contains(' ') {
                    return Err("A tag is a name without spaces.".to_string());
                }
                a.tag = typed_trim.to_string();
            }
            "prompt" => a.prompt = typed.to_string(),
            "default" => a.text.text = typed.to_string(),
            "at" => a.text.at = read_point(units, typed)?,
            "height" => a.text.height = read_positive(units, typed)?,
            "rotation" => {
                a.text.rotation = units
                    .parse_angle(typed_trim)
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| format!("“{typed_trim}” is no angle."))?;
            }
            "text_style" => {
                a.text.style = style_of(
                    t.text_styles.by_name(typed_trim).map(|s| s.handle()),
                    typed_trim,
                )?
            }
            "invisible" | "constant" | "verify" | "preset" => {
                let bit = match key {
                    "invisible" => 1u8,
                    "constant" => 2,
                    "verify" => 4,
                    _ => 8,
                };
                if read_yes_no(typed)? {
                    a.modes |= bit;
                } else {
                    a.modes &= !bit;
                }
            }
            _ => return Err(refused()),
        },
        EntityKind::Hatch(h) => {
            let was = (h.angle, h.scale);
            let mut spacing = user_spacing(&h.pattern_lines);
            match key {
                "pattern" => {
                    if h.gradient.is_some() {
                        return Err(
                            "A gradient fill has no pattern: choose its gradient.".to_string()
                        );
                    }
                    if library::is_solid(typed) {
                        h.pattern = library::SOLID.to_string();
                        h.solid = true;
                    } else if library::is_user(typed) {
                        h.pattern = library::USER.to_string();
                        h.solid = false;
                        h.pattern_type = 0;
                    } else {
                        let (def, custom) = library::find(typed)
                            .ok_or_else(|| format!("There is no hatch pattern “{typed_trim}”."))?;
                        h.pattern = def.name;
                        h.solid = false;
                        h.pattern_type = if custom { 2 } else { 1 };
                        if h.scale <= 0.0 {
                            h.scale = 1.0;
                        }
                    }
                }
                "pattern_scale" => h.scale = read_positive_number(typed)?,
                "pattern_angle" => h.angle = read_sweep(units, typed)?,
                "spacing" if library::is_user(&h.pattern) => spacing = read_positive(units, typed)?,
                "double" if library::is_user(&h.pattern) => h.double = read_yes_no(typed)?,
                "islands" => {
                    h.style = chosen(ISLANDS, typed).ok_or_else(|| {
                        format!("“{typed_trim}” is no island detection: Normal, Outer or Ignore.")
                    })? as u8;
                }
                "associative" => {
                    if read_yes_no(typed)? && !h.associative {
                        return Err(
                            "A hatch is made associative again by hatching its boundaries anew."
                                .to_string(),
                        );
                    }
                    h.associative = read_yes_no(typed)?;
                }
                "gradient" | "gradient_angle" | "gradient_color_1" | "gradient_color_2" => {
                    let g = h
                        .gradient
                        .as_mut()
                        .ok_or_else(|| "The hatch has no gradient.".to_string())?;
                    match key {
                        "gradient" => {
                            let i = chosen(GRADIENT_NAMES, typed)
                                .ok_or_else(|| format!("There is no gradient “{typed_trim}”."))?;
                            g.name = GRADIENT_NAMES[i].to_string();
                        }
                        "gradient_angle" => g.angle = read_sweep(units, typed)?,
                        _ => {
                            let i = usize::from(key == "gradient_color_2");
                            let c = parse_color(typed)?;
                            match g.colors.get_mut(i) {
                                Some(slot) => *slot = c,
                                None => return Err("The gradient has no such color.".to_string()),
                            }
                        }
                    }
                    return Ok(());
                }
                _ => return Err(refused()),
            }
            reline(h, mm_per_unit, was, spacing);
        }
        EntityKind::Leader(l) => match key {
            "dim_style" => {
                l.style = style_named(d, typed_trim)
                    .ok_or_else(|| format!("The drawing has no dimension style “{typed_trim}”."))?;
            }
            "arrow" => l.arrow = read_yes_no(typed)?,
            "path" => {
                l.spline = chosen(["Straight", "Spline"], typed).ok_or_else(|| {
                    format!("“{typed_trim}” is no leader type: Straight or Spline.")
                })? == 1;
            }
            _ => return Err(refused()),
        },
        EntityKind::MLeader(m) => match key {
            "mleader_style" => {
                m.style = t
                    .mleader_styles
                    .by_name(typed_trim)
                    .map(|s| s.handle())
                    .ok_or_else(|| {
                        format!("The drawing has no multileader style “{typed_trim}”.")
                    })?;
            }
            "leader_type" => {
                m.leader_type = chosen(LEADER_TYPE, typed).ok_or_else(|| {
                    format!("“{typed_trim}” is no leader type: None, Straight or Spline.")
                })? as u8;
            }
            "arrowhead" => {
                m.arrow = if typed_trim.eq_ignore_ascii_case(CLOSED_FILLED) {
                    None
                } else {
                    Some(
                        t.blocks
                            .by_name(typed_trim)
                            .map(|b| b.handle())
                            .ok_or_else(|| {
                                format!("The drawing has no block “{typed_trim}” for an arrowhead.")
                            })?,
                    )
                };
            }
            "arrow_size" => m.arrow_size = read_positive(units, typed)?,
            "landing" => m.landing = read_yes_no(typed)?,
            "dogleg" => m.dogleg = read_yes_no(typed)?,
            "landing_gap" => {
                let v = read_length(units, typed)?;
                if v < 0.0 {
                    return Err("A gap is 0 or more.".to_string());
                }
                m.landing_gap = v;
            }
            "mleader_scale" => m.scale = read_positive_number(typed)?,
            _ => return Err(refused()),
        },
        EntityKind::Table(x) => {
            if let Some(i) = key.strip_prefix(CELL) {
                let cell = i
                    .parse::<usize>()
                    .ok()
                    .and_then(|i| x.cells.get_mut(i))
                    .ok_or_else(|| "The table has no such cell.".to_string())?;
                cell.text = typed.to_string();
                // Drawn from its cells again, not its file's block.
                x.block = None;
            } else {
                match key {
                    "table_style" => {
                        x.style = t
                            .table_styles
                            .by_name(typed_trim)
                            .map(|s| s.handle())
                            .ok_or_else(|| {
                                format!("The drawing has no table style “{typed_trim}”.")
                            })?;
                        x.block = None;
                    }
                    "at" => {
                        x.at = read_point(units, typed)?;
                        x.block = None;
                    }
                    _ => return Err(refused()),
                }
            }
        }
        EntityKind::Image(x) => match key {
            "at" => x.at = read_point(units, typed)?,
            "rotation" => {
                let to = units
                    .parse_angle(typed_trim)
                    .filter(|v| v.is_finite())
                    .ok_or_else(|| format!("“{typed_trim}” is no angle."))?;
                let turn = to - x.u[1].atan2(x.u[0]);
                let (s, c) = turn.sin_cos();
                let rot = |p: P2| [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
                x.u = rot(x.u);
                x.v = rot(x.v);
            }
            "width" | "scale" => {
                let width = read_positive(units, typed)?;
                let now = x.u[0].hypot(x.u[1]) * x.size[0];
                if now <= 0.0 {
                    return Err("The image has no size to scale.".to_string());
                }
                let r = width / now;
                x.u = [x.u[0] * r, x.u[1] * r];
                x.v = [x.v[0] * r, x.v[1] * r];
            }
            "fade" => x.fade = read_byte(typed, 100)?,
            "brightness" => x.brightness = read_byte(typed, 100)?,
            "contrast" => x.contrast = read_byte(typed, 100)?,
            "clipped" => {
                let on = read_yes_no(typed)?;
                if on && x.clip.is_empty() {
                    return Err("The image has no clip boundary: clip it first.".to_string());
                }
                x.clipping = on;
            }
            _ => return Err(refused()),
        },
        EntityKind::Spline(s) => match key {
            // As Edit Spline's Fit data › Tolerance sets it (mitcad#5220).
            "fit_tolerance" => {
                let tolerance = read_length(units, typed)?;
                if tolerance < 0.0 {
                    return Err("A fit tolerance is 0 or more.".to_string());
                }
                *s = spline_edit::apply(s, &SplineEdit::Tolerance(tolerance))?;
            }
            _ => return Err(refused()),
        },
        EntityKind::Wipeout(w) => {
            let frame = w.frame();
            let o = frame.at;
            match key {
                "at" => {
                    let by = sub(read_point(units, typed)?, o);
                    w.map(&|p| add(p, by));
                }
                "rotation" => {
                    let to = units
                        .parse_angle(typed_trim)
                        .filter(|v| v.is_finite())
                        .ok_or_else(|| format!("“{typed_trim}” is no angle."))?;
                    let (s, c) = (to - frame.rotation()).sin_cos();
                    w.map(&|p| {
                        let d = sub(p, o);
                        add(o, [d[0] * c - d[1] * s, d[0] * s + d[1] * c])
                    });
                }
                "scale" => {
                    let to = read_positive_number(typed)?;
                    let now = frame.width();
                    if !(now.is_finite() && now > 0.0) {
                        return Err("The wipeout has no size to scale.".to_string());
                    }
                    let r = to / now;
                    w.map(&|p| add(o, scale(sub(p, o), r)));
                }
                "clipped" => w.clipping = read_yes_no(typed)?,
                _ => return Err(refused()),
            }
        }
        EntityKind::Viewport(v) => match key {
            "center" => v.center = read_point(units, typed)?,
            "width" => v.width = read_positive(units, typed)?,
            "height" => {
                let scale = (v.view_height > 0.0).then(|| v.height / v.view_height);
                v.height = read_positive(units, typed)?;
                if let Some(s) = scale {
                    v.view_height = v.height / s;
                }
            }
            "custom_scale" => {
                if v.flags & VIEWPORT_LOCKED != 0 {
                    return Err("The viewport's display is locked: unlock it first.".to_string());
                }
                v.view_height = v.height / read_positive_number(typed)?;
            }
            "display_locked" => {
                if read_yes_no(typed)? {
                    v.flags |= VIEWPORT_LOCKED;
                } else {
                    v.flags &= !VIEWPORT_LOCKED;
                }
            }
            _ => return Err(refused()),
        },
        EntityKind::MLine(m) => match key {
            "mline_scale" => {
                let v = read_number(typed)?;
                if v == 0.0 {
                    return Err("A scale is a number other than 0.".to_string());
                }
                m.scale = v;
            }
            _ => return Err(refused()),
        },
        EntityKind::Tolerance(x) => match key {
            "at" => x.at = read_point(units, typed)?,
            "dim_style" => {
                x.style = style_named(d, typed_trim)
                    .ok_or_else(|| format!("The drawing has no dimension style “{typed_trim}”."))?;
            }
            _ => return Err(refused()),
        },
        EntityKind::Solid(s) | EntityKind::Trace(s) => {
            let i = match key {
                "corner_1" => 0,
                "corner_2" => 1,
                "corner_3" => 2,
                "corner_4" => 3,
                _ => return Err(refused()),
            };
            s.corners[i] = read_point(units, typed)?;
        }
        _ => return Err(refused()),
    }
    Ok(())
}

/// Sets a row of a dimension's own: its style, text override or one of
/// its overrides of the style's variables (its block drawn again).
fn set_dimension(
    d: &Drafting,
    entity: &mut Entity,
    key: &str,
    typed: &str,
    units: &DrawingUnits,
) -> Result<(), String> {
    let typed_trim = typed.trim();
    let angle = matches!(&entity.kind, EntityKind::Dimension(x) if is_angle(x.kind));
    let code = match key {
        "dim_text_height" => Some(140u16),
        "dim_arrow_size" => Some(41),
        "dim_extension_beyond" => Some(44),
        "dim_extension_offset" => Some(42),
        "dim_precision" => Some(if angle { 179 } else { 271 }),
        _ => None,
    };
    if let Some(code) = code {
        let value = match code {
            179 | 271 => {
                let v = read_byte(typed, 8)?;
                variable_value(code, &v.to_string())?
            }
            _ => {
                let v = read_length(units, typed)?;
                if v < 0.0 || (code == 140 && v == 0.0) {
                    return Err("It is a length more than 0.".to_string());
                }
                variable_value(code, &format!("{v}"))?
            }
        };
        set_override(&mut entity.common.attached, code, Some(&value));
    } else {
        let kind_name = entity.kind.dxf_name().to_string();
        let Some(dim) = dimension_of_mut(&mut entity.kind) else {
            return Err(format!("A {kind_name} has no value “{key}” to set."));
        };
        match key {
            "dim_style" => {
                dim.style = style_named(d, typed_trim)
                    .ok_or_else(|| format!("The drawing has no dimension style “{typed_trim}”."))?;
            }
            "text_override" => dim.text = typed.to_string(),
            _ => return Err(format!("A {kind_name} has no value “{key}” to set.")),
        }
    }
    dimension::refresh(&mut entity.kind);
    Ok(())
}

fn style_of(found: Option<crate::Handle>, typed: &str) -> Result<crate::Handle, String> {
    found.ok_or_else(|| format!("The drawing has no text style “{typed}”."))
}

/// A dynamic property's typed text as the value
/// [`crate::dynamic::set_dynamic_value`] takes: a length for a linear
/// parameter, `x,y` for an XY one, else a name.
pub fn dynamic_value(
    kind: ParameterKind,
    typed: &str,
    units: &DrawingUnits,
) -> Result<DynamicValue, String> {
    match kind {
        ParameterKind::Linear => read_length(units, typed).map(DynamicValue::Number),
        ParameterKind::Xy => read_point(units, typed).map(DynamicValue::Pair),
        _ => Ok(DynamicValue::Text(typed.trim().to_string())),
    }
}

/// Sets a block reference's dynamic property from its typed text, as the
/// palette's row `dynamic:<parameter>` gives it: the parameter's kind
/// reads the text ([`dynamic_value`]), then
/// [`crate::dynamic::set_dynamic_value`] sets it (the reference shows
/// another block after).
pub fn set_dynamic_row(
    d: &mut Drafting,
    space: &SpaceId,
    handle: crate::Handle,
    parameter: &str,
    typed: &str,
    units: &DrawingUnits,
) -> Result<(), String> {
    let kind = {
        let entity = d
            .space(space)
            .and_then(|s| s.get(handle))
            .ok_or_else(|| "The entity is no longer in the drawing.".to_string())?;
        let r = reference(d, entity).ok_or_else(|| {
            "Only a dynamic block's reference has dynamic properties.".to_string()
        })?;
        let def = dynamic_block(d, r.block).ok_or_else(|| {
            "Only a dynamic block's reference has dynamic properties.".to_string()
        })?;
        parameter_named(&def, parameter)
            .map(|p| p.kind)
            .ok_or_else(|| format!("The block has no parameter “{}”.", parameter.trim()))?
    };
    let value = dynamic_value(kind, typed, units)?;
    set_dynamic_value(d, space, handle, parameter, &value).map(|_| ())
}

/// What a plot style shows in the palette: `ByLayer`, `ByBlock`, the
/// plot style table's default (`Normal`) or a named plot style by its
/// name (`names`, [`crate::plot::plot_style_names`]).
pub fn plot_style_shown(names: &HashMap<crate::Handle, String>, style: PlotStyleRef) -> String {
    match style {
        PlotStyleRef::ByLayer => "ByLayer".to_string(),
        PlotStyleRef::ByBlock => "ByBlock".to_string(),
        PlotStyleRef::Default => NORMAL_STYLE.to_string(),
        PlotStyleRef::Handle(h) => names
            .get(&h)
            .cloned()
            .unwrap_or_else(|| NORMAL_STYLE.to_string()),
    }
}

/// The plot styles a row of a drawing of named plot styles offers:
/// ByLayer, ByBlock, then the drawing's names (`Normal` first).
pub fn plot_style_choices(names: &HashMap<crate::Handle, String>) -> Vec<String> {
    let mut named: Vec<String> = names.values().cloned().collect();
    if !named.iter().any(|n| n.eq_ignore_ascii_case(NORMAL_STYLE)) {
        named.push(NORMAL_STYLE.to_string());
    }
    named.sort_by_key(|n| (!n.eq_ignore_ascii_case(NORMAL_STYLE), n.to_lowercase()));
    named.dedup();
    let mut out = vec!["ByLayer".to_string(), "ByBlock".to_string()];
    out.extend(named);
    out
}

/// A plot style as typed: `ByLayer`, `ByBlock` or one of the drawing's
/// named plot styles (any case); `Normal` without a name of its own is
/// the table's default.
pub fn parse_plot_style(
    names: &HashMap<crate::Handle, String>,
    typed: &str,
) -> Result<PlotStyleRef, String> {
    let t = typed.trim();
    match t.to_lowercase().as_str() {
        "bylayer" | "by_layer" => return Ok(PlotStyleRef::ByLayer),
        "byblock" | "by_block" => return Ok(PlotStyleRef::ByBlock),
        _ => {}
    }
    if let Some((h, _)) = names
        .iter()
        .filter(|(_, n)| n.eq_ignore_ascii_case(t))
        .min_by_key(|(h, _)| **h)
    {
        return Ok(PlotStyleRef::Handle(*h));
    }
    if t.eq_ignore_ascii_case(NORMAL_STYLE) {
        return Ok(PlotStyleRef::Default);
    }
    Err(format!("The drawing has no plot style “{t}”."))
}

/// The default plot style of a table of named plot styles.
pub const NORMAL_STYLE: &str = "Normal";

#[cfg(test)]
#[path = "palette_tests.rs"]
mod tests;
