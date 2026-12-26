// SPDX-License-Identifier: MIT
//! Two more unfold methods of sheet rules (mitcad#3122): a **bend table**,
//! a fold's allowance or deduction by the sheet's thickness, the inside
//! radius and the bend angle, linear between its rows; and a **custom
//! equation**, the allowance as an expression of `thickness`, `radius` and
//! `angle` in the model's expression language. Both give the fold its
//! developed length, from which the fold engine takes an effective K-factor
//! as for every other method ([`crate::features::sheet::Allowance`]).
//!
//! The table's CSV form (import and export) and the tables shipped with
//! MitCad live here too.

use serde::{Deserialize, Serialize};

use crate::expr::{Dims, EvalContext, EvalError, Expr, Quantity};

/// What the values of a bend table are: the developed length of the fold
/// (its bend allowance) or its bend deduction, `2 (r + t) tan(angle / 2)`
/// less the allowance.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BendTableValues {
    #[default]
    Allowance,
    Deduction,
}

impl BendTableValues {
    pub fn is_allowance(&self) -> bool {
        *self == BendTableValues::Allowance
    }
    fn word(self) -> &'static str {
        match self {
            BendTableValues::Allowance => "allowance",
            BendTableValues::Deduction => "deduction",
        }
    }
}

/// A row of a bend table: the value of a fold of a sheet `thickness` thick
/// (mm) with the inside `radius` (mm), bent `angle_deg` degrees (90 for a
/// right angle).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BendTableRow {
    pub thickness: f64,
    pub radius: f64,
    pub angle_deg: f64,
    pub value: f64,
}

/// How near two keys of a table are the same row (mm and degrees): a fold
/// whose angle is 90 degrees up to the rounding of its radians takes the
/// 90 degree row.
const SAME: f64 = 1e-6;

fn short(value: f64) -> String {
    crate::features::bearing_sizes::short_number(value)
}

/// The rows of a bend table, checked: at least one; every number finite;
/// thicknesses positive, radii 0 or more, angles more than 0 and less than
/// a full turn (below 180 degrees for deductions, which the tangent of
/// half the angle gives); allowances positive; no two rows of one fold
/// with different values.
pub fn check_rows(values: BendTableValues, rows: &[BendTableRow]) -> Result<(), String> {
    if rows.is_empty() {
        return Err("the bend table has no rows".into());
    }
    for row in rows {
        let fold = || {
            format!(
                "{} mm sheet, radius {} mm, {}°",
                short(row.thickness),
                short(row.radius),
                short(row.angle_deg)
            )
        };
        if ![row.thickness, row.radius, row.angle_deg, row.value]
            .iter()
            .all(|v| v.is_finite())
        {
            return Err("a row of the bend table has a value that is not a number".into());
        }
        if row.thickness <= 0.0 {
            return Err("a row of the bend table has a thickness of 0 mm or less".into());
        }
        if row.radius < 0.0 {
            return Err("a row of the bend table has a negative inside radius".into());
        }
        if row.angle_deg <= 0.0 || row.angle_deg >= 360.0 {
            return Err(format!(
                "a row of the bend table has an angle of {}°: angles are more than 0° and less \
                 than 360°",
                short(row.angle_deg)
            ));
        }
        if values == BendTableValues::Deduction && row.angle_deg >= 180.0 - SAME {
            return Err(format!(
                "the bend table's row for {} gives a deduction, which a fold of 180° or more \
                 does not have: give allowances instead",
                fold()
            ));
        }
        if values == BendTableValues::Allowance && row.value <= 0.0 {
            return Err(format!(
                "the bend table's row for {} gives an allowance of 0 mm or less",
                fold()
            ));
        }
    }
    for (i, a) in rows.iter().enumerate() {
        if rows[..i].iter().any(|b| {
            (a.thickness - b.thickness).abs() <= SAME
                && (a.radius - b.radius).abs() <= SAME
                && (a.angle_deg - b.angle_deg).abs() <= SAME
                && a.value != b.value
        }) {
            return Err(format!(
                "two rows of the bend table give different values for a fold of {} mm sheet, \
                 radius {} mm, {}°",
                short(a.thickness),
                short(a.radius),
                short(a.angle_deg)
            ));
        }
    }
    Ok(())
}

/// Where a fold lies outside a table: the key that is out of range, the
/// range of that key among the rows the fold narrowed to, and the keys of
/// the rows it narrowed to before.
struct Gap {
    key: usize,
    low: f64,
    high: f64,
    within: Vec<f64>,
}

fn key(row: &BendTableRow, key: usize) -> f64 {
    match key {
        0 => row.thickness,
        1 => row.radius,
        _ => row.angle_deg,
    }
}

/// The table's value at `at` (thickness, radius, angle in degrees): rows
/// matching a key within [`SAME`] narrow the table to them; between two
/// keys the values of both are taken and the value is linear between them;
/// the thickness first, then the radius, then the angle.
fn value_at(
    rows: &[&BendTableRow],
    at: [f64; 3],
    k: usize,
    within: &mut Vec<f64>,
) -> Result<f64, Gap> {
    if k == 3 {
        return Ok(rows[0].value);
    }
    let mut keys: Vec<f64> = rows.iter().map(|row| key(row, k)).collect();
    keys.sort_by(f64::total_cmp);
    keys.dedup_by(|a, b| (*a - *b).abs() <= SAME);
    let slice = |value: f64| {
        rows.iter()
            .copied()
            .filter(|row| (key(row, k) - value).abs() <= SAME)
            .collect::<Vec<_>>()
    };
    let x = at[k];
    let deeper = |value: f64, within: &mut Vec<f64>| {
        within.push(value);
        let found = value_at(&slice(value), at, k + 1, within);
        within.pop();
        found
    };
    if let Some(&same) = keys.iter().find(|v| (**v - x).abs() <= SAME) {
        return deeper(same, within);
    }
    let below = keys.iter().copied().rev().find(|v| *v < x);
    let above = keys.iter().copied().find(|v| *v > x);
    match (below, above) {
        (Some(low), Some(high)) => {
            let a = deeper(low, within)?;
            let b = deeper(high, within)?;
            Ok(a + (b - a) * (x - low) / (high - low))
        }
        _ => Err(Gap {
            key: k,
            low: keys[0],
            high: keys[keys.len() - 1],
            within: within.clone(),
        }),
    }
}

/// The value a bend table gives a fold of `thickness`, `radius` (mm) and
/// `angle_deg` (degrees, without its sign): a row's own value where its
/// keys match the fold's, else linear between the rows around it (the
/// thickness first, then the radius, then the angle). A fold outside the
/// rows is refused in words, naming the range it misses.
pub fn table_value(
    rows: &[BendTableRow],
    thickness: f64,
    radius: f64,
    angle_deg: f64,
) -> Result<f64, String> {
    let all: Vec<&BendTableRow> = rows.iter().collect();
    if all.is_empty() {
        return Err("the bend table has no rows".into());
    }
    value_at(&all, [thickness, radius, angle_deg], 0, &mut Vec::new()).map_err(|gap| {
        let what = match gap.key {
            0 => format!(
                "its thicknesses run from {} to {} mm",
                short(gap.low),
                short(gap.high)
            ),
            1 => format!(
                "its inside radii for {} mm sheet run from {} to {} mm",
                short(gap.within[0]),
                short(gap.low),
                short(gap.high)
            ),
            _ => format!(
                "its angles for {} mm sheet with an inside radius of {} mm run from {}° to {}°",
                short(gap.within[0]),
                short(gap.within[1]),
                short(gap.low),
                short(gap.high)
            ),
        };
        format!(
            "the bend table does not reach a fold of {} mm sheet with an inside radius of {} mm \
             bent {}°: {what}",
            short(thickness),
            short(radius),
            short(angle_deg)
        )
    })
}

/// The developed length of a fold of `angle` (radians, either sign) by a
/// bend table: the table's value, a deduction turned into the allowance
/// `2 (r + t) tan(angle / 2) - deduction`.
pub fn table_allowance(
    values: BendTableValues,
    rows: &[BendTableRow],
    thickness: f64,
    radius: f64,
    angle: f64,
) -> Result<f64, String> {
    let degrees = angle.abs().to_degrees();
    let value = table_value(rows, thickness, radius, degrees)?;
    match values {
        BendTableValues::Allowance => Ok(value),
        BendTableValues::Deduction => {
            if degrees >= 180.0 - SAME {
                return Err(format!(
                    "a fold bent {}° has no bend deduction: the bend table of deductions does not \
                     apply to it; give the table as allowances",
                    short(degrees)
                ));
            }
            Ok(2.0 * (radius + thickness) * (angle.abs() / 2.0).tan() - value)
        }
    }
}

/// The names an unfold equation may use.
pub const EQUATION_NAMES: [&str; 3] = ["thickness", "radius", "angle"];

/// The developed length of a fold by an unfold equation: the expression
/// with `thickness` and `radius` (lengths) and `angle` (the fold's angle,
/// without its sign) set. Its result is a length; an angle times a length,
/// an arc (`angle * (radius + 0.44 * thickness)`), is that length too, and
/// a plain number is in millimetres.
pub fn equation_allowance(
    expression: &str,
    thickness: f64,
    radius: f64,
    angle: f64,
) -> Result<f64, String> {
    let expr = Expr::parse(expression)
        .map_err(|e| format!("the unfold equation cannot be read: {}", e.message()))?;
    let names = |name: &str| match name {
        "thickness" => Some(Quantity::length(thickness)),
        "radius" => Some(Quantity::length(radius)),
        "angle" => Some(Quantity::angle(angle.abs())),
        _ => None,
    };
    let value = expr
        .eval(&names, &EvalContext::default())
        .map_err(|e| match e {
            EvalError::UnknownReference { name, .. } => format!(
                "the unfold equation uses “{name}”: it may use thickness, radius and angle only"
            ),
            e => format!("the unfold equation cannot be worked out: {}", e.message()),
        })?;
    let arc = Dims::LENGTH.checked_mul(Dims::ANGLE);
    if !(value.dims == Dims::LENGTH || value.is_dimensionless() || Some(value.dims) == arc) {
        let gives = crate::expr::Unit::display_for(value.dims)
            .map_or("a derived quantity", crate::parameters::describe);
        return Err(format!(
            "the unfold equation must give a length, the flat length of the fold; it gives {gives}"
        ));
    }
    if !value.value.is_finite() {
        return Err("the unfold equation gives no number".into());
    }
    Ok(value.value)
}

/// Checks an unfold equation as it is entered: it must read, use only
/// `thickness`, `radius` and `angle`, and give a length for a sample fold
/// (2 mm sheet, 2 mm inside radius, 90 degrees).
pub fn check_equation(expression: &str) -> Result<(), String> {
    if expression.trim().is_empty() {
        return Err(
            "the unfold equation is empty: give the flat length of a fold in terms of \
                    thickness, radius and angle"
                .into(),
        );
    }
    equation_allowance(expression, 2.0, 2.0, std::f64::consts::FRAC_PI_2).map(|_| ())
}

/// A bend table shipped with MitCad: its id (`preset` in the rules), its
/// name and its rows.
pub struct BendTablePreset {
    pub id: &'static str,
    pub label: &'static str,
    thicknesses: &'static [f64],
    radii: &'static [f64],
}

/// The angles of the shipped tables' rows, degrees. Their allowances grow
/// in proportion to the angle, so rows between would add nothing.
const PRESET_ANGLES: [f64; 3] = [5.0, 90.0, 180.0];

/// The tables shipped with MitCad: starting values for air bending on a
/// press brake, worked out by the correction factor of DIN 6935 (the
/// neutral surface at `k t / 2` from the inside, `k = 0.65 + 0.5 lg(r /
/// t)`, 1 from `r / t = 5` on) over the thicknesses and inside radii usual
/// for each material. Measured values of one's own tooling replace them.
pub static BEND_TABLE_PRESETS: [BendTablePreset; 3] = [
    BendTablePreset {
        id: "steel",
        label: "Steel",
        thicknesses: &[0.5, 0.75, 1.0, 1.25, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0],
        radii: &[0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0],
    },
    BendTablePreset {
        id: "stainless_steel",
        label: "Stainless Steel",
        thicknesses: &[0.5, 0.8, 1.0, 1.2, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0],
        radii: &[0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0],
    },
    BendTablePreset {
        id: "aluminium",
        label: "Aluminium",
        thicknesses: &[0.5, 0.8, 1.0, 1.5, 2.0, 2.5, 3.0, 4.0, 5.0, 6.0],
        radii: &[0.5, 1.0, 1.5, 2.0, 3.0, 4.0, 6.0, 8.0],
    },
];

impl BendTablePreset {
    /// The shipped table of an id.
    pub fn find(id: &str) -> Option<&'static BendTablePreset> {
        BEND_TABLE_PRESETS.iter().find(|p| p.id == id)
    }

    /// Its rows: allowances in millimetres to three decimals.
    pub fn rows(&self) -> Vec<BendTableRow> {
        let mut rows = Vec::new();
        for &t in self.thicknesses {
            for &r in self.radii {
                let ratio = r / t;
                let k = if ratio >= 5.0 {
                    1.0
                } else {
                    (0.65 + 0.5 * ratio.log10()).clamp(0.0, 1.0)
                };
                for angle_deg in PRESET_ANGLES {
                    let allowance = angle_deg.to_radians() * (r + k * t / 2.0);
                    rows.push(BendTableRow {
                        thickness: t,
                        radius: r,
                        angle_deg,
                        value: (allowance * 1000.0).round() / 1000.0,
                    });
                }
            }
        }
        rows
    }
}

/// A bend table as CSV: a header `thickness_mm,radius_mm,angle_deg,` and
/// `allowance_mm` or `deduction_mm`, then a line per row.
pub fn write_csv(values: BendTableValues, rows: &[BendTableRow]) -> String {
    let mut csv = format!("thickness_mm,radius_mm,angle_deg,{}_mm\r\n", values.word());
    for row in rows {
        csv.push_str(&format!(
            "{},{},{},{}\r\n",
            row.thickness, row.radius, row.angle_deg, row.value
        ));
    }
    csv
}

/// A bend table read from CSV text: a header naming the columns
/// `thickness`, `radius`, `angle` and one of `allowance` and `deduction`
/// (any order, any case, a unit suffix `_mm` or `_deg` allowed), then a
/// line per row. Commas, semicolons or tabs separate the cells; with
/// semicolons or tabs a decimal comma is read too. Empty lines and lines
/// starting with `#` are skipped. A cell that is not a number is refused
/// with its line.
pub fn read_csv(text: &str) -> Result<(BendTableValues, Vec<BendTableRow>), String> {
    let mut lines = text
        .lines()
        .enumerate()
        .map(|(i, line)| (i + 1, line.trim().trim_start_matches('\u{feff}')))
        .filter(|(_, line)| !line.is_empty() && !line.starts_with('#'));
    let (_, header) = lines
        .next()
        .ok_or("the bend table's CSV text is empty: it needs a header and rows")?;
    let separator = if header.contains(';') {
        ';'
    } else if header.contains('\t') {
        '\t'
    } else {
        ','
    };
    let names: Vec<String> = header
        .split(separator)
        .map(|cell| {
            let cell = cell.trim().trim_matches('"').trim().to_ascii_lowercase();
            cell.trim_end_matches("_mm")
                .trim_end_matches("_deg")
                .trim_end_matches(" (mm)")
                .trim_end_matches(" (deg)")
                .trim()
                .to_owned()
        })
        .collect();
    let column = |name: &str| names.iter().position(|n| n == name);
    let (Some(t), Some(r), Some(a)) = (column("thickness"), column("radius"), column("angle"))
    else {
        return Err(
            "the bend table's CSV header must name the columns thickness, radius, angle \
                    and allowance or deduction"
                .into(),
        );
    };
    let (values, v) = match (column("allowance"), column("deduction")) {
        (Some(v), None) => (BendTableValues::Allowance, v),
        (None, Some(v)) => (BendTableValues::Deduction, v),
        _ => {
            return Err(
                "the bend table's CSV header must name one column of allowances or \
                        deductions, not both"
                    .into(),
            );
        }
    };
    let mut rows = Vec::new();
    for (line, text) in lines {
        let cells: Vec<&str> = text.split(separator).map(str::trim).collect();
        let number = |index: usize, what: &str| -> Result<f64, String> {
            let cell = cells
                .get(index)
                .copied()
                .unwrap_or("")
                .trim_matches('"')
                .trim();
            let cell = if separator == ',' {
                cell.to_owned()
            } else {
                cell.replace(',', ".")
            };
            cell.parse::<f64>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| format!("line {line} of the bend table's CSV text has no {what}"))
        };
        rows.push(BendTableRow {
            thickness: number(t, "thickness")?,
            radius: number(r, "radius")?,
            angle_deg: number(a, "angle")?,
            value: number(v, values.word())?,
        });
    }
    check_rows(values, &rows)?;
    Ok((values, rows))
}

#[cfg(test)]
#[path = "allowance_table_tests.rs"]
mod tests;
