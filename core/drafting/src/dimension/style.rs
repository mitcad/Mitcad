// SPDX-License-Identifier: MIT
//! The dimension variables a dimension is drawn with (mitcad#4745): its
//! dimension style's, with the overrides the dimension carries itself.
//!
//! An override is DXF's: the dimension's extended data of the application
//! `ACAD`, `1000 DSTYLE`, `1002 {`, then pairs of a `1070` group giving the
//! variable's DXF group and a group with its value (`1040` a real number,
//! `1070` a whole number, `1000` a text, `1005` a handle), up to `1002 }`.
//! A style's variables MitCad has no field for are in its `extra`, by
//! their DXF groups; [`DimVars`] reads those it draws with.

use crate::entity::{Dimension, Entity, EntityKind};
use crate::handle::Handle;
use crate::raw::{Attached, RawGroup, XData};
use crate::space::Drafting;
use crate::tables::{DimStyle, DxfValue};
use crate::units::DrawingUnits;

/// The application whose extended data holds the overrides.
const ACAD: &str = "ACAD";
/// The extended data's marker of the overrides.
const DSTYLE: &str = "DSTYLE";

/// The dimension variables a dimension is drawn with: its style's and its
/// overrides, by their DXF names.
#[derive(Clone, Debug, PartialEq)]
pub struct DimVars {
    /// DIMSCALE (40): the factor of the sizes; 0 the view's scale.
    pub scale: f64,
    /// DIMASZ (41).
    pub arrow_size: f64,
    /// DIMEXO (42): the gap between the point measured and its extension
    /// line.
    pub extension_offset: f64,
    /// DIMDLI (43): the step between baseline dimensions.
    pub baseline_spacing: f64,
    /// DIMEXE (44).
    pub extension_beyond: f64,
    /// DIMRND (45): the step lengths are rounded to; 0 none.
    pub rounding: f64,
    /// DIMTP (47): the plus tolerance.
    pub plus: f64,
    /// DIMTM (48): the minus tolerance (subtracted).
    pub minus: f64,
    /// DIMTOL (71): the tolerance written after the value.
    pub tolerance: bool,
    /// DIMLIM (72): the limits written instead of the value.
    pub limits: bool,
    /// DIMTIH (73).
    pub text_inside_horizontal: bool,
    /// DIMTOH (74).
    pub text_outside_horizontal: bool,
    /// DIMSE1 (75), DIMSE2 (76): an extension line left out.
    pub suppress_first: bool,
    pub suppress_second: bool,
    /// DIMZIN (78): 4 leading zeros left out, 8 trailing ones.
    pub zeros: u8,
    /// DIMAZIN (79): the same of angles.
    pub angle_zeros: u8,
    /// DIMTXT (140).
    pub text_height: f64,
    /// DIMLFAC (144): the factor of the lengths measured.
    pub length_factor: f64,
    /// DIMGAP (147).
    pub text_gap: f64,
    /// DIMADEC (179).
    pub angle_decimals: u8,
    /// DIMDEC (271).
    pub decimals: u8,
    /// DIMTDEC (272).
    pub tolerance_decimals: u8,
    /// DIMAUNIT (275): 0 decimal degrees, 1 degrees, minutes and seconds,
    /// 2 gradians, 3 radians.
    pub angle_unit: u8,
    /// DIMLUNIT (277): how lengths are written, as `$LUNITS` (1
    /// scientific, 2 decimal, 3 engineering, 4 architectural, 5
    /// fractional; 6, the system's decimal, as 2).
    pub length_unit: u8,
    /// DIMDSEP (278).
    pub decimal_separator: char,
    /// DIMTZIN (284).
    pub tolerance_zeros: u8,
    /// DIMPOST (3): the text around the value (`<>` for it).
    pub text_format: String,
    /// DIMTXSTY (340).
    pub text_style: Handle,
    /// The drawing's unit (mitcad#4745): feet and inches are written in
    /// it by DIMLUNIT 3 and 4.
    pub units: DrawingUnits,
}

/// A value of the style's extra groups or an override as a number.
pub(crate) fn number_of(v: &DxfValue) -> Option<f64> {
    match v {
        DxfValue::Int(i) => Some(*i as f64),
        DxfValue::Real(r) => Some(*r),
        DxfValue::Text(t) => t.trim().parse().ok(),
    }
    .filter(|v: &f64| v.is_finite())
}

pub(crate) fn text_of(v: &DxfValue) -> String {
    match v {
        DxfValue::Int(i) => i.to_string(),
        DxfValue::Real(r) => r.to_string(),
        DxfValue::Text(t) => t.clone(),
    }
}

pub(crate) fn small(v: f64) -> u8 {
    v.clamp(0.0, 255.0) as u8
}

impl DimVars {
    /// A style's variables.
    pub fn of_style(style: &DimStyle) -> DimVars {
        let mut out = DimVars {
            scale: style.scale,
            arrow_size: style.arrow_size,
            extension_offset: style.extension_offset,
            baseline_spacing: style.baseline_spacing,
            extension_beyond: style.extension_beyond,
            rounding: 0.0,
            plus: 0.0,
            minus: 0.0,
            tolerance: false,
            limits: false,
            text_inside_horizontal: style.text_inside_horizontal,
            text_outside_horizontal: style.text_outside_horizontal,
            suppress_first: false,
            suppress_second: false,
            zeros: style.zeros,
            angle_zeros: 0,
            text_height: style.text_height,
            length_factor: style.length_factor,
            text_gap: style.text_gap,
            angle_decimals: style.angle_decimals,
            decimals: style.decimals,
            tolerance_decimals: style.decimals,
            angle_unit: 0,
            length_unit: 2,
            decimal_separator: style.decimal_separator,
            tolerance_zeros: 0,
            text_format: style.text_format.clone(),
            text_style: style.text_style,
            units: DrawingUnits::default(),
        };
        for (code, value) in &style.extra {
            out.set(*code, value);
        }
        out
    }

    /// The variables a dimension of a drawing is drawn with: its style's
    /// (`Standard`'s ISO values when its style is gone) and its overrides.
    pub fn of(drafting: &Drafting, style: Handle, attached: &Attached) -> DimVars {
        let mut out = match drafting.tables.dim_styles.get(style) {
            Some(s) => DimVars::of_style(s),
            None => DimVars::of_style(&DimStyle::iso(Handle::NONE, "Standard", Handle::NONE)),
        };
        out.units = *drafting.units();
        for (code, value) in overrides(attached) {
            out.set(code, &value);
        }
        out
    }

    /// The variables of a dimension entity (of an arc length dimension
    /// too); None for another kind.
    pub fn of_entity(drafting: &Drafting, entity: &Entity) -> Option<DimVars> {
        let d = dimension_of(&entity.kind)?;
        Some(DimVars::of(drafting, d.style, &entity.common.attached))
    }

    /// Sets the variable of a DXF group; a group it does not draw with is
    /// passed over.
    pub fn set(&mut self, code: u16, value: &DxfValue) {
        match code {
            3 => {
                self.text_format = text_of(value);
                return;
            }
            340 => {
                if let Some(h) = Handle::parse_hex(&text_of(value)) {
                    self.text_style = h;
                }
                return;
            }
            _ => {}
        }
        let Some(n) = number_of(value) else {
            return;
        };
        match code {
            40 => self.scale = n,
            41 => self.arrow_size = n,
            42 => self.extension_offset = n,
            43 => self.baseline_spacing = n,
            44 => self.extension_beyond = n,
            45 => self.rounding = n.abs(),
            47 => self.plus = n,
            48 => self.minus = n,
            71 => self.tolerance = n != 0.0,
            72 => self.limits = n != 0.0,
            73 => self.text_inside_horizontal = n != 0.0,
            74 => self.text_outside_horizontal = n != 0.0,
            75 => self.suppress_first = n != 0.0,
            76 => self.suppress_second = n != 0.0,
            78 => self.zeros = small(n),
            79 => self.angle_zeros = small(n),
            140 => self.text_height = n,
            144 => self.length_factor = n,
            147 => self.text_gap = n,
            179 => self.angle_decimals = small(n),
            271 => self.decimals = small(n),
            272 => self.tolerance_decimals = small(n),
            275 => self.angle_unit = small(n),
            277 => self.length_unit = small(n),
            278 => {
                if let Some(c) = char::from_u32(n as u32).filter(|c| !c.is_control()) {
                    self.decimal_separator = c;
                }
            }
            284 => self.tolerance_zeros = small(n),
            _ => {}
        }
    }

    /// Whether its texts are written horizontal (DIMTIH and DIMTOH both
    /// on): the sheets' unidirectional dimensioning; else aligned with
    /// their dimension lines, as ISO writes them.
    pub fn horizontal_text(&self) -> bool {
        self.text_inside_horizontal && self.text_outside_horizontal
    }
}

/// The dimension of a dimension entity or an arc length dimension.
pub fn dimension_of(kind: &EntityKind) -> Option<&Dimension> {
    match kind {
        EntityKind::Dimension(d) => Some(d),
        EntityKind::ArcDimension(d) => Some(&d.dimension),
        _ => None,
    }
}

/// The same, to change.
pub fn dimension_of_mut(kind: &mut EntityKind) -> Option<&mut Dimension> {
    match kind {
        EntityKind::Dimension(d) => Some(d),
        EntityKind::ArcDimension(d) => Some(&mut d.dimension),
        _ => None,
    }
}

/// The value of an override's group by its type.
fn xdata_value(g: &RawGroup) -> DxfValue {
    let t = g.1.trim();
    match g.0 {
        1040..=1042 => t
            .parse()
            .map_or_else(|_| DxfValue::Text(g.1.clone()), DxfValue::Real),
        1070 | 1071 => t
            .parse()
            .map_or_else(|_| DxfValue::Text(g.1.clone()), DxfValue::Int),
        _ => DxfValue::Text(g.1.clone()),
    }
}

/// Where the overrides' groups are among the `ACAD` extended data's: the
/// index of `1000 DSTYLE` and of its closing `1002 }`.
fn dstyle_span(x: &XData) -> Option<(usize, usize)> {
    let start = x
        .groups
        .iter()
        .position(|g| g.0 == 1000 && g.1.trim().eq_ignore_ascii_case(DSTYLE))?;
    let open = x.groups.get(start + 1)?;
    if open.0 != 1002 || open.1.trim() != "{" {
        return None;
    }
    let end = x.groups[start + 2..]
        .iter()
        .position(|g| g.0 == 1002 && g.1.trim() == "}")
        .map(|i| start + 2 + i)?;
    Some((start, end))
}

/// The overrides a dimension carries, by DXF group, in the file's order.
pub fn overrides(attached: &Attached) -> Vec<(u16, DxfValue)> {
    let Some(x) = attached.xdata_of(ACAD) else {
        return Vec::new();
    };
    let Some((start, end)) = dstyle_span(x) else {
        return Vec::new();
    };
    let inner = &x.groups[start + 2..end];
    let mut out = Vec::new();
    for pair in inner.chunks(2) {
        let [code, value] = pair else {
            break;
        };
        if code.0 != 1070 {
            continue;
        }
        let Ok(code) = code.1.trim().parse::<u16>() else {
            continue;
        };
        out.push((code, xdata_value(value)));
    }
    out
}

/// The extended data group a variable's value is written with: 1040 for
/// real numbers, 1005 for handles, 1000 for texts, else 1070.
fn value_code(code: u16) -> i32 {
    match code {
        40..=59 | 140..=149 => 1040,
        340..=349 => 1005,
        1..=9 => 1000,
        _ => 1070,
    }
}

fn value_text(v: &DxfValue) -> String {
    match v {
        DxfValue::Int(i) => i.to_string(),
        DxfValue::Real(r) => format!("{r}"),
        DxfValue::Text(t) => t.clone(),
    }
}

/// Sets an override of a dimension (None takes it away), keeping its
/// other overrides and its other extended data.
pub fn set_override(attached: &mut Attached, code: u16, value: Option<&DxfValue>) {
    let mut all = overrides(attached);
    all.retain(|(c, _)| *c != code);
    if let Some(v) = value {
        all.push((code, v.clone()));
    }
    let mut groups = Vec::with_capacity(all.len() * 2 + 3);
    if !all.is_empty() {
        groups.push(RawGroup::new(1000, DSTYLE));
        groups.push(RawGroup::new(1002, "{"));
        for (c, v) in &all {
            groups.push(RawGroup::new(1070, c.to_string()));
            groups.push(RawGroup::new(value_code(*c), value_text(v)));
        }
        groups.push(RawGroup::new(1002, "}"));
    }
    let at = attached
        .xdata
        .iter()
        .position(|x| x.app.eq_ignore_ascii_case(ACAD));
    match at {
        Some(i) => {
            let x = &mut attached.xdata[i];
            match dstyle_span(x) {
                Some((start, end)) => {
                    let tail = x.groups.split_off(end + 1);
                    x.groups.truncate(start);
                    x.groups.extend(groups);
                    x.groups.extend(tail);
                }
                None => x.groups.extend(groups),
            }
            if x.groups.is_empty() {
                attached.xdata.remove(i);
            }
        }
        None if !groups.is_empty() => attached.xdata.push(XData {
            app: ACAD.to_string(),
            groups,
        }),
        None => {}
    }
}

/// The dimension variables MitCad draws with: their DXF names and groups,
/// in group order (mitcad#4745; the list Dimension Override, Dimension
/// Style and `drafting_edit_dim_style` take, mitcad#5031).
pub const VARIABLES: &[(&str, u16)] = &[
    ("DIMPOST", 3),
    ("DIMSCALE", 40),
    ("DIMASZ", 41),
    ("DIMEXO", 42),
    ("DIMDLI", 43),
    ("DIMEXE", 44),
    ("DIMRND", 45),
    ("DIMTP", 47),
    ("DIMTM", 48),
    ("DIMTOL", 71),
    ("DIMLIM", 72),
    ("DIMTIH", 73),
    ("DIMTOH", 74),
    ("DIMSE1", 75),
    ("DIMSE2", 76),
    ("DIMZIN", 78),
    ("DIMAZIN", 79),
    ("DIMTXT", 140),
    ("DIMLFAC", 144),
    ("DIMGAP", 147),
    ("DIMADEC", 179),
    ("DIMDEC", 271),
    ("DIMTDEC", 272),
    ("DIMAUNIT", 275),
    ("DIMLUNIT", 277),
    ("DIMDSEP", 278),
    ("DIMTZIN", 284),
];

/// The DXF group of a dimension variable typed by its name (`DIMTXT`,
/// any case); None for one MitCad does not draw with.
pub fn variable_code(name: &str) -> Option<u16> {
    let name = name.trim();
    VARIABLES
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, code)| *code)
}

/// The DXF name of a dimension variable by its group; None for one MitCad
/// does not draw with.
pub fn variable_name(code: u16) -> Option<&'static str> {
    VARIABLES
        .iter()
        .find(|(_, c)| *c == code)
        .map(|(name, _)| *name)
}

/// A typed value of a variable: a text for DIMPOST, the character's code
/// for DIMDSEP, else a number (whole for the switches and counts).
pub fn variable_value(code: u16, typed: &str) -> Result<DxfValue, String> {
    let t = typed.trim();
    match code {
        3 => Ok(DxfValue::Text(t.to_string())),
        278 => {
            let mut chars = t.chars();
            match (chars.next(), chars.next()) {
                (Some(c), None) => Ok(DxfValue::Int(i64::from(u32::from(c)))),
                _ => Err("Type the decimal separator as one character.".to_string()),
            }
        }
        40..=59 | 140..=149 => t
            .parse::<f64>()
            .ok()
            .filter(|v| v.is_finite())
            .map(DxfValue::Real)
            .ok_or_else(|| "Type a number.".to_string()),
        _ => t
            .parse::<i64>()
            .ok()
            .filter(|v| (0..=255).contains(v))
            .map(DxfValue::Int)
            .ok_or_else(|| "Type a whole number from 0 to 255.".to_string()),
    }
}

/// The factor a dimension's sizes are drawn times in a view of annotation
/// scale `view_factor` (None: the model space's own): an override of
/// DIMSCALE of a dimension that is not annotative, else
/// [`Drafting::dimension_scale`].
pub fn scale_of(drafting: &Drafting, entity: &Entity, view_factor: Option<f64>) -> f64 {
    if entity.common.annotative.is_none()
        && let Some((_, v)) = overrides(&entity.common.attached)
            .into_iter()
            .find(|(c, _)| *c == 40)
        && let Some(s) = number_of(&v)
    {
        return if s > 0.0 {
            s
        } else {
            view_factor.unwrap_or(1.0)
        };
    }
    drafting.dimension_scale(entity, view_factor)
}
