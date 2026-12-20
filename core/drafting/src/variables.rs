// SPDX-License-Identifier: MIT
//! The drawing's variables as the command line's Variable command and a
//! variable's name typed alone read and set them (mitcad#5228): the
//! header's fields (`LTSCALE`, `INSUNITS`, `LUNITS`, `ANGBASE`, …), the
//! tables' current entries (`CLAYER`, `TEXTSTYLE`, `DIMSTYLE`), the
//! current line type (`CELTYPE`) and the settings the commands keep in
//! the header (`MIRRTEXT`, `TEXTSIZE`, `FILLETRAD`, `CHAMFERA`,
//! `CHAMFERB`, `OFFSETDIST`) and Edit Polyline's spline fit
//! (`SPLINETYPE`, `SPLINESEGS`, mitcad#5320), and the properties new
//! entities take besides their layer and line type (mitcad#5543: `CECOLOR`,
//! `CELWEIGHT`, `CETRANSPARENCY`, `CPLOTSTYLE`). Each new value is checked
//! as the command that sets it checks it. The other variables a file
//! brought are kept and shown read only.
//!
//! A variable is named without its `$` (`LTSCALE`), in any case; `$`
//! before it is taken too.

use crate::entity::{Color, Lineweight, STANDARD_LINEWEIGHTS};
use crate::header::{HeaderVar, Measurement};
use crate::raw::RawGroup;
use crate::space::Drafting;
use crate::units::{AngleFormat, DrawingUnits, LengthFormat, Units, parse_number};

/// The variables MitCad uses, in the order `?` lists them.
pub const USED: [&str; 32] = [
    "ANGBASE",
    "ANGDIR",
    "AUNITS",
    "AUPREC",
    "CANNOSCALE",
    "CECOLOR",
    "CELTSCALE",
    "CELTYPE",
    "CELWEIGHT",
    "CETRANSPARENCY",
    "CHAMFERA",
    "CHAMFERB",
    "CLAYER",
    "CPLOTSTYLE",
    "DIMSTYLE",
    "FILLETRAD",
    "INSUNITS",
    "LTSCALE",
    "LUNITS",
    "LUPREC",
    "LWDISPLAY",
    "MEASUREMENT",
    "MIRRTEXT",
    "MSLTSCALE",
    "OFFSETDIST",
    "PDMODE",
    "PDSIZE",
    "PSLTSCALE",
    "SPLINESEGS",
    "SPLINETYPE",
    "TEXTSIZE",
    "TEXTSTYLE",
];

/// What PDMODE, LUNITS and AUNITS take, said when another value is
/// typed.
const PDMODE_CODES: &str =
    "PDMODE is 0 to 4, with 32 for a circle, 64 for a square or 96 for both added.";
const LUNITS_CODES: &str = "LUNITS is 1 (scientific), 2 (decimal), 3 (engineering), \
     4 (architectural) or 5 (fractional).";
const AUNITS_CODES: &str = "AUNITS is 0 (degrees), 1 (degrees, minutes and seconds), \
     2 (gradians), 3 (radians) or 4 (surveyor's units).";

/// What SPLINETYPE and SPLINESEGS take, said when another value is typed
/// (mitcad#5320).
const SPLINETYPE_CODES: &str = "SPLINETYPE is 5 (quadratic) or 6 (cubic).";
const SPLINESEGS_RANGE: &str = "SPLINESEGS is the points a spline fit puts on a frame segment: \
     a whole number from -32768 to 32767, not 0.";

/// The header variable of the current line type, DXF's: group 6, the
/// line type's name, `ByLayer` or `ByBlock`.
pub const CELTYPE: &str = "$CELTYPE";

/// The header variable of the current color, DXF's (mitcad#5543): group
/// 62, 256 by layer, 0 by block or an index; a true color also as group
/// 420, its red, green and blue packed.
pub const CECOLOR: &str = "$CECOLOR";

/// The header variable of the current line weight, DXF's (mitcad#5543):
/// group 370, -1 by layer, -2 by block, -3 the default or hundredths of a
/// millimetre.
pub const CELWEIGHT: &str = "$CELWEIGHT";

/// What CECOLOR, CELWEIGHT and CETRANSPARENCY take, said when another
/// value is typed (mitcad#5543).
const CECOLOR_VALUES: &str =
    "CECOLOR is ByLayer, ByBlock, a color's name, Color 1 to Color 255 or #rrggbb.";
const CELWEIGHT_VALUES: &str =
    "CELWEIGHT is ByLayer, ByBlock, Default or a standard line weight in millimeters (0.35 mm).";

/// A variable's name as the command line shows it: without `$`, in
/// capitals.
pub fn shown_name(typed: &str) -> String {
    typed.trim().trim_start_matches('$').to_ascii_uppercase()
}

/// Whether the drawing keeps a variable of this name: one MitCad uses, or
/// another its file brought.
pub fn known(drafting: &Drafting, name: &str) -> bool {
    let name = shown_name(name);
    !name.is_empty()
        && (USED.contains(&name.as_str()) || drafting.header.other(&format!("${name}")).is_some())
}

/// Whether a variable is shown only: one of the file's MitCad keeps but
/// does not use.
pub fn read_only(name: &str) -> bool {
    !USED.contains(&shown_name(name).as_str())
}

/// Every variable the drawing keeps, as named, in order: those MitCad
/// uses, then its file's others.
pub fn names(drafting: &Drafting) -> Vec<String> {
    let mut out: Vec<String> = USED.iter().map(|n| n.to_string()).collect();
    out.sort();
    for var in &drafting.header.others {
        let name = shown_name(&var.name);
        if !name.is_empty() && !out.contains(&name) {
            out.push(name);
        }
    }
    out
}

/// A variable's value as the command line shows it (and as it can be
/// typed again); None for a variable the drawing does not keep.
pub fn value(drafting: &Drafting, name: &str) -> Option<String> {
    let name = shown_name(name);
    let header = &drafting.header;
    let units = &header.units;
    let tables = &drafting.tables;
    let on_off = |b: bool| if b { "1" } else { "0" }.to_string();
    let number = crate::command::show_number;
    Some(match name.as_str() {
        "LTSCALE" => number(header.ltscale),
        "CELTSCALE" => number(header.celtscale),
        "PSLTSCALE" => on_off(header.psltscale),
        "MSLTSCALE" => on_off(header.msltscale),
        "LWDISPLAY" => on_off(header.lwdisplay),
        "PDMODE" => header.pdmode.to_string(),
        "PDSIZE" => number(header.pdsize),
        "INSUNITS" => units.unit.code().to_string(),
        "LUNITS" => units.length_format.code().to_string(),
        "LUPREC" => units.length_precision.to_string(),
        "AUNITS" => units.angle_format.code().to_string(),
        "AUPREC" => units.angle_precision.to_string(),
        "ANGBASE" => absolute(units).show_angle(units.angle_base),
        "ANGDIR" => on_off(units.angle_clockwise),
        "MEASUREMENT" => match header.measurement {
            Measurement::Imperial => "0",
            Measurement::Metric => "1",
        }
        .to_string(),
        "MIRRTEXT" => on_off(crate::modify::mirror_text(header)),
        "CANNOSCALE" => header.cannoscale.clone(),
        "CLAYER" => tables.layers.get(tables.current_layer)?.name.clone(),
        "TEXTSTYLE" => tables
            .text_styles
            .get(tables.current_text_style)
            .map_or_else(|| "Standard".to_string(), |s| s.name.clone()),
        "DIMSTYLE" => tables
            .dim_styles
            .get(tables.current_dim_style)
            .map_or_else(|| "Standard".to_string(), |s| s.name.clone()),
        "CELTYPE" => current_linetype(drafting),
        // The properties new entities take (mitcad#5543), as the
        // Properties section names them.
        "CECOLOR" => crate::layers::color_name(current_color(drafting)),
        "CELWEIGHT" => crate::layers::lineweight_name(current_lineweight(drafting)),
        "CETRANSPARENCY" => crate::properties::palette::transparency_shown(header.cetransparency),
        "CPLOTSTYLE" => {
            if crate::plot::color_dependent(header) {
                "ByColor".to_string()
            } else {
                crate::plot::names::style_ref_name(
                    drafting,
                    crate::plot::names::current_style(header),
                )
            }
        }
        "TEXTSIZE" => number(other_number(drafting, "$TEXTSIZE").unwrap_or(0.0)),
        "FILLETRAD" => units.show_length(other_number(drafting, "$FILLETRAD").unwrap_or(0.0)),
        "CHAMFERA" => units.show_length(other_number(drafting, "$CHAMFERA").unwrap_or(0.0)),
        "CHAMFERB" => {
            let a = other_number(drafting, "$CHAMFERA").unwrap_or(0.0);
            units.show_length(other_number(drafting, "$CHAMFERB").unwrap_or(a))
        }
        "OFFSETDIST" => match other_number(drafting, "$OFFSETDIST") {
            Some(d) if d < 0.0 => "-1".to_string(),
            Some(d) => units.show_length(d),
            None => "-1".to_string(),
        },
        // Edit Polyline's spline fit (mitcad#5320): the type as Spline
        // takes it, the segments as kept (a negative value too).
        "SPLINETYPE" => match crate::pedit::spline_type(drafting) {
            crate::entity::PolylineFit::Quadratic => "5",
            _ => "6",
        }
        .to_string(),
        "SPLINESEGS" => other_int(drafting, "$SPLINESEGS")
            .unwrap_or(i64::from(crate::pedit::SPLINE_SEGMENTS))
            .to_string(),
        _ => {
            let var = header.other(&format!("${name}"))?;
            var.groups
                .iter()
                .map(|g| g.1.trim().to_string())
                .collect::<Vec<_>>()
                .join(", ")
        }
    })
}

/// The current line type new entities take (`$CELTYPE`): `ByLayer`,
/// `ByBlock` or a line type's name.
pub fn current_linetype(drafting: &Drafting) -> String {
    drafting
        .header
        .other(CELTYPE)
        .and_then(|v| v.groups.iter().find(|g| g.0 == 6))
        .map(|g| g.1.trim().to_string())
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "ByLayer".to_string())
}

/// The color new entities take (`$CECOLOR`, mitcad#5543): by layer when
/// the drawing has none.
pub fn current_color(drafting: &Drafting) -> Color {
    let Some(var) = drafting.header.other(CECOLOR) else {
        return Color::ByLayer;
    };
    let group = |code: i32| {
        var.groups
            .iter()
            .find(|g| g.0 == code)
            .and_then(|g| g.1.trim().parse::<i64>().ok())
    };
    if let Some(packed) = group(420).filter(|v| (0..=0xff_ffff).contains(v)) {
        let byte = |shift: i64| ((packed >> shift) & 0xff) as u8;
        return Color::Rgb([byte(16), byte(8), byte(0)]);
    }
    match group(62) {
        Some(0) => Color::ByBlock,
        Some(i) if (1..=255).contains(&i) => Color::Index(i as u8),
        _ => Color::ByLayer,
    }
}

/// The line weight new entities take (`$CELWEIGHT`, mitcad#5543): by
/// layer when the drawing has none.
pub fn current_lineweight(drafting: &Drafting) -> Lineweight {
    let code = drafting
        .header
        .other(CELWEIGHT)
        .and_then(|v| v.groups.iter().find(|g| g.0 == 370))
        .and_then(|g| g.1.trim().parse::<i64>().ok());
    match code {
        Some(-2) => Lineweight::ByBlock,
        Some(-3) => Lineweight::Default,
        Some(w) => u16::try_from(w)
            .ok()
            .filter(|w| STANDARD_LINEWEIGHTS.contains(w))
            .map_or(Lineweight::ByLayer, Lineweight::Hundredths),
        None => Lineweight::ByLayer,
    }
}

/// A line weight as CELWEIGHT takes it: as the Properties section names
/// it (`ByLayer`, `Default`, `0.35 mm`), or as the variable keeps it (-1,
/// -2, -3 or hundredths of a millimetre).
fn typed_lineweight(typed: &str) -> Option<Lineweight> {
    crate::quick_select::parse_lineweight(typed).or_else(|| match typed.parse::<i64>().ok()? {
        -1 => Some(Lineweight::ByLayer),
        -2 => Some(Lineweight::ByBlock),
        -3 => Some(Lineweight::Default),
        w => u16::try_from(w)
            .ok()
            .filter(|w| STANDARD_LINEWEIGHTS.contains(w))
            .map(Lineweight::Hundredths),
    })
}

/// Sets a variable to a typed value, checked as its command checks it.
/// A refusal says in words why the value does not do.
pub fn set(drafting: &mut Drafting, name: &str, typed: &str) -> Result<(), String> {
    let name = shown_name(name);
    let typed = typed.trim();
    if !known(drafting, &name) {
        return Err(unknown(&name));
    }
    if read_only(&name) {
        return Err(format!("{name} is shown only: it cannot be set here."));
    }
    let units = *drafting.units();
    match name.as_str() {
        "LTSCALE" => drafting.header_mut().ltscale = positive(&name, typed)?,
        "CELTSCALE" => drafting.header_mut().celtscale = positive(&name, typed)?,
        "PSLTSCALE" => drafting.header_mut().psltscale = flag(&name, typed)?,
        "MSLTSCALE" => drafting.header_mut().msltscale = flag(&name, typed)?,
        "LWDISPLAY" => drafting.header_mut().lwdisplay = flag(&name, typed)?,
        "PDMODE" => {
            let mode = integer(&name, typed)?;
            // A figure 0 to 4, with a circle (32), a square (64) or both
            // (96) around it.
            if !(0..128).contains(&mode) || mode % 32 > 4 {
                return Err(PDMODE_CODES.to_string());
            }
            drafting.header_mut().pdmode = i32::try_from(mode).unwrap_or(0);
        }
        "PDSIZE" => drafting.header_mut().pdsize = number(&name, typed)?,
        "INSUNITS" => {
            let unit = i32::try_from(integer(&name, typed)?)
                .ok()
                .and_then(Units::from_code)
                .ok_or_else(|| "INSUNITS is a unit's code, 0 to 24.".to_string())?;
            let header = drafting.header_mut();
            header.units.unit = unit;
            header.measurement = Measurement::of(unit);
        }
        "LUNITS" => {
            let format = LengthFormat::from_code(integer(&name, typed)?)
                .ok_or_else(|| LUNITS_CODES.to_string())?;
            drafting.header_mut().units.length_format = format;
        }
        "AUNITS" => {
            let format = AngleFormat::from_code(integer(&name, typed)?)
                .ok_or_else(|| AUNITS_CODES.to_string())?;
            drafting.header_mut().units.angle_format = format;
        }
        "LUPREC" => drafting.header_mut().units.length_precision = precision(&name, typed)?,
        "AUPREC" => drafting.header_mut().units.angle_precision = precision(&name, typed)?,
        "ANGBASE" => {
            let angle = absolute(&units)
                .parse_angle(typed)
                .ok_or_else(|| format!("“{typed}” is no angle."))?;
            drafting.header_mut().units.angle_base = angle;
        }
        "ANGDIR" => drafting.header_mut().units.angle_clockwise = flag(&name, typed)?,
        "MEASUREMENT" => {
            drafting.header_mut().measurement = if flag(&name, typed)? {
                Measurement::Metric
            } else {
                Measurement::Imperial
            };
        }
        "MIRRTEXT" => {
            let on = flag(&name, typed)?;
            set_other(drafting, "$MIRRTEXT", 70, if on { "1" } else { "0" });
        }
        "CANNOSCALE" => {
            drafting.set_annotation_scale(typed)?;
        }
        "CLAYER" => {
            let layer = drafting
                .tables
                .layer_named(typed)
                .ok_or_else(|| format!("The drawing has no layer “{typed}”."))?;
            drafting.tables_mut().set_current_layer(layer)?;
        }
        "TEXTSTYLE" => {
            let style = drafting
                .tables
                .text_style_named(typed)
                .ok_or_else(|| format!("The drawing has no text style “{typed}”."))?;
            drafting.tables_mut().set_current_text_style(style)?;
        }
        "DIMSTYLE" => {
            let style = drafting
                .tables
                .dim_styles
                .by_name(typed)
                .map(|s| s.handle)
                .ok_or_else(|| format!("The drawing has no dimension style “{typed}”."))?;
            drafting.tables_mut().current_dim_style = style;
        }
        "CELTYPE" => set_current_linetype(drafting, typed)?,
        "CECOLOR" => {
            let color = crate::quick_select::parse_color(typed)
                .ok_or_else(|| CECOLOR_VALUES.to_string())?;
            let groups = match color {
                Color::ByLayer => vec![RawGroup::new(62, "256")],
                Color::ByBlock => vec![RawGroup::new(62, "0")],
                Color::Index(i) => vec![RawGroup::new(62, i.to_string())],
                Color::Rgb([r, g, b]) => vec![
                    RawGroup::new(62, crate::plot::nearest_index([r, g, b]).to_string()),
                    RawGroup::new(
                        420,
                        ((i64::from(r) << 16) | (i64::from(g) << 8) | i64::from(b)).to_string(),
                    ),
                ],
            };
            set_groups(drafting, CECOLOR, groups);
        }
        "CELWEIGHT" => {
            let code = match typed_lineweight(typed).ok_or_else(|| CELWEIGHT_VALUES.to_string())? {
                Lineweight::ByLayer => -1,
                Lineweight::ByBlock => -2,
                Lineweight::Default => -3,
                Lineweight::Hundredths(h) => i32::from(h),
            };
            set_other(drafting, CELWEIGHT, 370, &code.to_string());
        }
        "CETRANSPARENCY" => {
            let t = crate::properties::palette::parse_transparency(typed)
                .map_err(|_| "CETRANSPARENCY is ByLayer, ByBlock or a percent from 0 to 90.")?;
            drafting.header_mut().cetransparency = t;
        }
        "CPLOTSTYLE" => {
            if crate::plot::color_dependent(&drafting.header) {
                return Err(
                    "CPLOTSTYLE is set in a drawing of named plot styles: this drawing \
                     plots by color."
                        .to_string(),
                );
            }
            let name = crate::plot::edit::new_style_name(typed)?;
            let style = crate::plot::names::style_ref_of(drafting, &name);
            crate::plot::names::set_current_style(drafting.header_mut(), style);
        }
        "TEXTSIZE" => {
            let size = units
                .parse_length(typed)
                .filter(|v| *v > 0.0)
                .ok_or_else(|| "TEXTSIZE is a height greater than zero.".to_string())?;
            set_other(drafting, "$TEXTSIZE", 40, &size.to_string());
        }
        "FILLETRAD" | "CHAMFERA" | "CHAMFERB" => {
            let d = units
                .parse_length(typed)
                .filter(|v| *v >= 0.0)
                .ok_or_else(|| format!("{name} is a distance of zero or more."))?;
            set_other(drafting, &format!("${name}"), 40, &d.to_string());
        }
        "OFFSETDIST" => {
            let d = if typed == "-1" {
                -1.0
            } else {
                units
                    .parse_length(typed)
                    .filter(|v| *v > 0.0)
                    .ok_or_else(|| {
                        "OFFSETDIST is a distance greater than zero, or -1 for Through.".to_string()
                    })?
            };
            set_other(drafting, "$OFFSETDIST", 40, &d.to_string());
        }
        "SPLINETYPE" => {
            let kind = match integer(&name, typed) {
                Ok(5) => crate::entity::PolylineFit::Quadratic,
                Ok(6) => crate::entity::PolylineFit::Cubic,
                _ => return Err(SPLINETYPE_CODES.to_string()),
            };
            crate::pedit::set_spline_type(drafting, kind);
        }
        "SPLINESEGS" => {
            // Kept as typed, a negative value too; Spline puts its size
            // of points on a segment (`pedit::spline_segments_of`).
            let n = integer(&name, typed)
                .ok()
                .filter(|n| *n != 0 && i16::try_from(*n).is_ok())
                .ok_or_else(|| SPLINESEGS_RANGE.to_string())?;
            set_other(drafting, "$SPLINESEGS", 70, &n.to_string());
        }
        _ => return Err(unknown(&name)),
    }
    Ok(())
}

/// Sets the current line type (`CELTYPE`): `ByLayer`, `ByBlock`, a line
/// type the drawing has, or one of MitCad's library, loaded first.
pub fn set_current_linetype(drafting: &mut Drafting, typed: &str) -> Result<(), String> {
    let typed = typed.trim();
    let name = if typed.eq_ignore_ascii_case("bylayer") {
        "ByLayer".to_string()
    } else if typed.eq_ignore_ascii_case("byblock") {
        "ByBlock".to_string()
    } else {
        let measurement = drafting.header.measurement;
        let mut seed = drafting.seed;
        let handle = drafting
            .tables_mut()
            .load_linetype(&mut seed, typed, measurement)
            .ok_or_else(|| {
                format!("The drawing and the line type library have no line type “{typed}”.")
            })?;
        drafting.seed = seed;
        drafting
            .tables
            .linetypes
            .get(handle)
            .map_or_else(|| typed.to_string(), |l| l.name.clone())
    };
    set_other(drafting, CELTYPE, 6, &name);
    Ok(())
}

/// Why a name is refused.
fn unknown(name: &str) -> String {
    format!("“{name}” is no variable the drawing keeps.")
}

/// Units whose angles are measured from the x axis counter-clockwise:
/// `ANGBASE` itself is.
fn absolute(units: &DrawingUnits) -> DrawingUnits {
    DrawingUnits {
        angle_base: 0.0,
        angle_clockwise: false,
        ..*units
    }
}

fn other_number(drafting: &Drafting, name: &str) -> Option<f64> {
    drafting
        .header
        .other(name)?
        .groups
        .iter()
        .find(|g| g.0 == 40)?
        .1
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
}

/// A whole number the header keeps among its others (group 70).
fn other_int(drafting: &Drafting, name: &str) -> Option<i64> {
    drafting
        .header
        .other(name)?
        .groups
        .iter()
        .find(|g| g.0 == 70)?
        .1
        .trim()
        .parse::<i64>()
        .ok()
}

/// Keeps a variable in the header's others: one group of this code.
fn set_other(drafting: &mut Drafting, name: &str, code: i32, value: &str) {
    set_groups(drafting, name, vec![RawGroup::new(code, value)]);
}

/// Keeps a variable in the header's others: these groups.
fn set_groups(drafting: &mut Drafting, name: &str, groups: Vec<RawGroup>) {
    let header = drafting.header_mut();
    match header
        .others
        .iter_mut()
        .find(|v| v.name.eq_ignore_ascii_case(name))
    {
        Some(var) => var.groups = groups,
        None => header.others.push(HeaderVar {
            name: name.to_string(),
            groups,
        }),
    }
}

fn number(name: &str, typed: &str) -> Result<f64, String> {
    parse_number(typed).ok_or_else(|| format!("{name} is a number."))
}

fn positive(name: &str, typed: &str) -> Result<f64, String> {
    number(name, typed)
        .ok()
        .filter(|v| *v > 0.0)
        .ok_or_else(|| format!("{name} is a number greater than zero."))
}

fn integer(name: &str, typed: &str) -> Result<i64, String> {
    typed
        .parse::<i64>()
        .map_err(|_| format!("{name} is a whole number."))
}

fn flag(name: &str, typed: &str) -> Result<bool, String> {
    match typed {
        "0" => Ok(false),
        "1" => Ok(true),
        _ => Err(format!("{name} is 0 or 1.")),
    }
}

fn precision(name: &str, typed: &str) -> Result<u8, String> {
    integer(name, typed)
        .ok()
        .and_then(|p| u8::try_from(p).ok())
        .filter(|p| *p <= 8)
        .ok_or_else(|| format!("{name} is 0 to 8 decimal places."))
}

#[cfg(test)]
#[path = "variables_tests.rs"]
mod tests;
