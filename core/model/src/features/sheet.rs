// SPDX-License-Identifier: MIT
//! Fabrication rules and a base sheet built from named bounded profiles.

use super::mapping::map_params;
use super::sheet_limits::{self, SheetLimits};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureDef, FeatureInfo,
    FeatureOutput, ProfileRef, References, SketchOutput,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::profile::ProfileRegion;
use crate::sheet::process::SheetProcess;
use crate::sheet::*;
use crate::sheet_rules_library::RulesOrigin;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::marker::PhantomData;
use std::sync::Arc;

/// How a fold's developed length is worked out (mitcad#1939, reference/sheet-metal.md
/// "Sheet process profiles"). Every method gives the fold an effective
/// K-factor, the neutral surface's place in the thickness, so that the
/// fold engine develops each the same way; a measured allowance or
/// deduction can put it outside the material (beyond K = 1), as a nearly
/// sharp crease needs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    deny_unknown_fields,
    bound(deserialize = "P: Deserialize<'de>")
)]
pub enum Allowance<P> {
    /// The neutral surface `k` of the thickness from the inside (0 to 1).
    KFactor { k: P },
    /// A measured developed length of a 90 degree fold; other angles in
    /// proportion (the same neutral radius).
    BendAllowance { allowance: P },
    /// A measured bend deduction of a 90 degree fold: the allowance is
    /// twice the outside setback `r + t` less it.
    BendDeduction { deduction: P },
    /// A board's crease table: the row of the sheet's thickness (the
    /// nearest), flute, fold direction and side gives the fold's measured
    /// allowance or deduction. As a fold's own allowance with no rows, it
    /// picks the rules' rows in its `direction` (a fold along the flutes).
    CreaseTable {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        flute: Option<String>,
        #[serde(default, skip_serializing_if = "CreaseDirection::is_any")]
        direction: CreaseDirection,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rows: Vec<CreaseRow<P>>,
    },
    /// A kerf bend (a living hinge in laser sheet): the neutral surface
    /// in the middle (K = 0.5), and a slit lattice across the bend in the
    /// flat pattern instead of reliefs; the radius at least the lattice's
    /// minimum ([`SlitLattice::min_radius`]). The slit width is the rules'
    /// kerf unless given.
    KerfBend {
        slit_length: P,
        gap: P,
        pitch: P,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        slit_width: Option<P>,
    },
    /// A bend table (mitcad#3122): the allowance or deduction of a fold by
    /// the sheet's thickness, the inside radius and the bend angle, linear
    /// between the rows ([`allowance_table`]). Its rows are plain numbers,
    /// not parameters. A command may give `preset` (a shipped table) or
    /// `csv` (a table's CSV text) in place of the rows: the command
    /// settles them into rows ([`Allowance::settle`]); `preset` stays as
    /// the table's name while its rows are the shipped ones.
    BendTable {
        #[serde(
            default,
            skip_serializing_if = "allowance_table::BendTableValues::is_allowance"
        )]
        values: allowance_table::BendTableValues,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        preset: Option<String>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        rows: Vec<allowance_table::BendTableRow>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        csv: Option<String>,
    },
    /// A custom unfold equation (mitcad#3122): the fold's flat length as an
    /// expression of `thickness`, `radius` and `angle`
    /// ([`allowance_table::equation_allowance`]).
    Equation { expression: String },
}

/// Which way a crease runs to the board's flutes (or grain).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreaseDirection {
    /// Any direction (a row that matches every fold).
    #[default]
    Any,
    /// Along the flutes.
    Along,
    /// Across the flutes.
    Across,
}

impl CreaseDirection {
    pub fn is_any(&self) -> bool {
        *self == CreaseDirection::Any
    }
    fn words(self) -> &'static str {
        match self {
            CreaseDirection::Any => "in any direction",
            CreaseDirection::Along => "along the flutes",
            CreaseDirection::Across => "across the flutes",
        }
    }
}

/// Which side of the fold the sheet's reference (front) surface ends up
/// on: `inner` when the fold closes towards it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CreaseSide {
    #[default]
    Any,
    Inner,
    Outer,
}

impl CreaseSide {
    pub fn is_any(&self) -> bool {
        *self == CreaseSide::Any
    }
}

/// A row of a crease table: a measured allowance or deduction of a 90
/// degree fold of a board `thickness` thick, of a flute (any when left
/// out), in a direction and on a side. Exactly one of `allowance` and
/// `deduction`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct CreaseRow<P> {
    pub thickness: P,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flute: Option<String>,
    #[serde(default, skip_serializing_if = "CreaseDirection::is_any")]
    pub direction: CreaseDirection,
    #[serde(default, skip_serializing_if = "CreaseSide::is_any")]
    pub side: CreaseSide,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowance: Option<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub deduction: Option<P>,
}

impl<P> Allowance<P> {
    /// The allowance with its values mapped, slots under `prefix`
    /// (`allowance.k`, `allowance.rows[0].deduction`, ...).
    pub fn map<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<Allowance<Q>, E> {
        let slot = |name: &str| format!("{prefix}.{name}");
        Ok(match self {
            Allowance::KFactor { k } => Allowance::KFactor {
                k: f(&slot("k"), k)?,
            },
            Allowance::BendAllowance { allowance } => Allowance::BendAllowance {
                allowance: f(&slot("allowance"), allowance)?,
            },
            Allowance::BendDeduction { deduction } => Allowance::BendDeduction {
                deduction: f(&slot("deduction"), deduction)?,
            },
            Allowance::CreaseTable {
                flute,
                direction,
                rows,
            } => Allowance::CreaseTable {
                flute: flute.clone(),
                direction: *direction,
                rows: rows
                    .iter()
                    .enumerate()
                    .map(|(i, row)| {
                        let at = |name: &str| format!("{prefix}.rows[{i}].{name}");
                        Ok(CreaseRow {
                            thickness: f(&at("thickness"), &row.thickness)?,
                            flute: row.flute.clone(),
                            direction: row.direction,
                            side: row.side,
                            allowance: row
                                .allowance
                                .as_ref()
                                .map(|v| f(&at("allowance"), v))
                                .transpose()?,
                            deduction: row
                                .deduction
                                .as_ref()
                                .map(|v| f(&at("deduction"), v))
                                .transpose()?,
                        })
                    })
                    .collect::<Result<_, E>>()?,
            },
            Allowance::KerfBend {
                slit_length,
                gap,
                pitch,
                slit_width,
            } => Allowance::KerfBend {
                slit_length: f(&slot("slit_length"), slit_length)?,
                gap: f(&slot("gap"), gap)?,
                pitch: f(&slot("pitch"), pitch)?,
                slit_width: slit_width
                    .as_ref()
                    .map(|v| f(&slot("slit_width"), v))
                    .transpose()?,
            },
            Allowance::BendTable {
                values,
                preset,
                rows,
                csv,
            } => Allowance::BendTable {
                values: *values,
                preset: preset.clone(),
                rows: rows.clone(),
                csv: csv.clone(),
            },
            Allowance::Equation { expression } => Allowance::Equation {
                expression: expression.clone(),
            },
        })
    }

    /// Its type as commands write it.
    pub fn kind(&self) -> &'static str {
        match self {
            Allowance::KFactor { .. } => "k_factor",
            Allowance::BendAllowance { .. } => "bend_allowance",
            Allowance::BendDeduction { .. } => "bend_deduction",
            Allowance::CreaseTable { .. } => "crease_table",
            Allowance::KerfBend { .. } => "kerf_bend",
            Allowance::BendTable { .. } => "bend_table",
            Allowance::Equation { .. } => "equation",
        }
    }

    /// Settles what a command gave (mitcad#3122): a bend table's `csv`
    /// text is read into its rows (and its values, as the header names
    /// them), a `preset` without rows takes the shipped table's rows, and
    /// rows given with a preset that are not the shipped ones drop its
    /// name; the table's rows and an unfold equation are checked, so that
    /// a wrong table or expression is refused when it is entered.
    pub fn settle(&mut self) -> Result<(), String> {
        match self {
            Allowance::BendTable {
                values,
                preset,
                rows,
                csv,
            } => {
                if let Some(text) = csv.take() {
                    let (read_values, read_rows) = allowance_table::read_csv(&text)?;
                    *values = read_values;
                    *rows = read_rows;
                    *preset = None;
                }
                if let Some(id) = preset.clone() {
                    let shipped = allowance_table::BendTablePreset::find(&id).ok_or_else(|| {
                        format!(
                            "MitCad ships no bend table “{id}”; the tables are {}",
                            allowance_table::BEND_TABLE_PRESETS
                                .iter()
                                .map(|p| p.id)
                                .collect::<Vec<_>>()
                                .join(", ")
                        )
                    })?;
                    if rows.is_empty() {
                        *rows = shipped.rows();
                        *values = allowance_table::BendTableValues::Allowance;
                    } else if *rows != shipped.rows() || !values.is_allowance() {
                        *preset = None;
                    }
                }
                allowance_table::check_rows(*values, rows)
            }
            Allowance::Equation { expression } => allowance_table::check_equation(expression),
            _ => Ok(()),
        }
    }
}

/// The slot a value of an allowance may hold: `allowance.k` in `[0,1]`,
/// a deduction any finite value (a measured deduction may be 0 or below),
/// every other value positive.
fn allowance_value_ok(slot: &str, value: f64) -> bool {
    value.is_finite()
        && if slot.ends_with(".k") {
            (0.0..=1.0).contains(&value)
        } else if slot.ends_with(".deduction") {
            true
        } else {
            value > TOLERANCE
        }
}

/// A fold's effective allowance: the K-factor that places its neutral
/// surface and, for a kerf bend, its slit lattice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FoldAllowance {
    pub k: f64,
    /// The inside radius, raised to a kerf bend's lattice minimum when
    /// the fold takes the rules' radius.
    pub radius: f64,
    pub lattice: Option<SlitLattice>,
}

impl SheetRulesDef<f64> {
    /// The rules with a fold's own allowance in place of theirs (its
    /// per-bend override): a crease table without rows takes the rules'
    /// rows in its direction (and flute, when it names one).
    pub fn with_fold_allowance(&self, own: Option<&Allowance<f64>>) -> SheetRulesDef<f64> {
        let mut rules = self.clone();
        match (own, &self.allowance) {
            (None, _) => {}
            (
                Some(Allowance::CreaseTable {
                    flute,
                    direction,
                    rows,
                }),
                Allowance::CreaseTable {
                    flute: rules_flute,
                    rows: rules_rows,
                    ..
                },
            ) if rows.is_empty() => {
                rules.allowance = Allowance::CreaseTable {
                    flute: flute.clone().or_else(|| rules_flute.clone()),
                    direction: *direction,
                    rows: rules_rows.clone(),
                };
            }
            (Some(own), _) => rules.allowance = own.clone(),
        }
        rules
    }

    /// The effective allowance of a fold of `angle` (signed: a negative
    /// angle closes towards the front) with the inside radius `radius`
    /// (the rules' when None). A measured value is of a 90 degree fold:
    /// the neutral radius `allowance / (pi / 2)` gives the K-factor
    /// `(neutral - r) / t`, used for every angle. Refused, in words, where
    /// no neutral surface results (a deduction too large for the radius and
    /// thickness), where a crease table has no row for the fold, and a kerf
    /// bend tighter than its lattice allows.
    pub fn fold_allowance(&self, angle: f64, radius: Option<f64>) -> Result<FoldAllowance, String> {
        let t = self.thickness;
        let given = radius.unwrap_or(self.bend_radius);
        let quarter = std::f64::consts::FRAC_PI_2;
        let from_measured = |allowance: Option<f64>,
                             deduction: Option<f64>,
                             r: f64|
         -> Result<f64, String> {
            let developed = match (allowance, deduction) {
                (Some(a), None) => a,
                (None, Some(d)) => 2.0 * (r + t) - d,
                _ => return Err("a crease row needs an allowance or a deduction, not both".into()),
            };
            let neutral = developed / quarter;
            if neutral.is_nan() || neutral <= TOLERANCE || !developed.is_finite() {
                return Err(format!(
                    "the measured fold gives no bend allowance: a 90 degree fold of {} mm \
                     with an inside radius of {} mm must develop to more than 0 mm",
                    short(t),
                    short(r)
                ));
            }
            Ok((neutral - r) / t)
        };
        match &self.allowance {
            Allowance::KFactor { k } => Ok(FoldAllowance {
                k: *k,
                radius: given,
                lattice: None,
            }),
            Allowance::BendAllowance { allowance } => Ok(FoldAllowance {
                k: from_measured(Some(*allowance), None, given)?,
                radius: given,
                lattice: None,
            }),
            Allowance::BendDeduction { deduction } => Ok(FoldAllowance {
                k: from_measured(None, Some(*deduction), given)?,
                radius: given,
                lattice: None,
            }),
            Allowance::CreaseTable {
                flute,
                direction,
                rows,
            } => {
                let side = if angle < 0.0 {
                    CreaseSide::Inner
                } else {
                    CreaseSide::Outer
                };
                let flute = flute.as_deref().or(self.flute.as_deref());
                let row = crease_row(rows, t, flute, *direction, side).ok_or_else(|| {
                    format!(
                        "the crease table has no row for a fold of {} mm board{} {} with the \
                         front {} the fold",
                        short(t),
                        flute.map(|f| format!(" of flute {f}")).unwrap_or_default(),
                        direction.words(),
                        if side == CreaseSide::Inner {
                            "inside"
                        } else {
                            "outside"
                        }
                    )
                })?;
                Ok(FoldAllowance {
                    k: from_measured(row.allowance, row.deduction, given)?,
                    radius: given,
                    lattice: None,
                })
            }
            Allowance::KerfBend {
                slit_length,
                gap,
                pitch,
                slit_width,
            } => {
                let width = slit_width.or(self.kerf).unwrap_or(0.0);
                if width.is_nan() || width <= TOLERANCE {
                    return Err(
                        "a kerf bend needs a slit width: set the rules' kerf or the lattice's \
                         slit width"
                            .into(),
                    );
                }
                if *pitch <= width {
                    return Err(format!(
                        "the kerf bend's pitch ({} mm) must be larger than its slit width ({} mm)",
                        short(*pitch),
                        short(width)
                    ));
                }
                let lattice = SlitLattice {
                    slit_length: *slit_length,
                    gap: *gap,
                    pitch: *pitch,
                    slit_width: width,
                };
                let least = lattice.min_radius(t);
                let radius = match radius {
                    Some(r) if r + 1e-9 < least => {
                        return Err(format!(
                            "the kerf bend's radius ({} mm) is smaller than its slit lattice \
                             bends to ({} mm): space the slits closer or widen them",
                            short(r),
                            short(least)
                        ));
                    }
                    Some(r) => r,
                    None => given.max(least),
                };
                Ok(FoldAllowance {
                    k: 0.5,
                    radius,
                    lattice: Some(lattice),
                })
            }
            // A bend table's or an equation's flat length of this fold
            // (mitcad#3122), at its own angle: its neutral radius
            // `allowance / |angle|` gives the K-factor.
            Allowance::BendTable { values, rows, .. } => Ok(FoldAllowance {
                k: k_of_developed(
                    allowance_table::table_allowance(*values, rows, t, given, angle)?,
                    angle,
                    given,
                    t,
                    "the bend table",
                )?,
                radius: given,
                lattice: None,
            }),
            Allowance::Equation { expression } => Ok(FoldAllowance {
                k: k_of_developed(
                    allowance_table::equation_allowance(expression, t, given, angle)?,
                    angle,
                    given,
                    t,
                    "the unfold equation",
                )?,
                radius: given,
                lattice: None,
            }),
        }
    }
}

impl SheetRulesDef<f64> {
    /// The fold angle (radians) at which the rules check a bend table or
    /// an unfold equation against their own thickness and radius
    /// (mitcad#3122): 90 degrees, within the angles of a table's rows;
    /// none for the other methods.
    pub fn sample_angle(&self) -> Option<f64> {
        match &self.allowance {
            Allowance::BendTable { rows, .. } if !rows.is_empty() => {
                let low = rows
                    .iter()
                    .map(|r| r.angle_deg)
                    .fold(f64::INFINITY, f64::min);
                let high = rows
                    .iter()
                    .map(|r| r.angle_deg)
                    .fold(f64::NEG_INFINITY, f64::max);
                Some(90.0_f64.clamp(low, high).to_radians())
            }
            Allowance::Equation { .. } => Some(std::f64::consts::FRAC_PI_2),
            _ => None,
        }
    }
}

/// The effective K-factor of a fold of `angle` (radians, either sign) whose
/// flat length is `developed`, refused in words where no neutral surface
/// results (mitcad#3122).
fn k_of_developed(
    developed: f64,
    angle: f64,
    radius: f64,
    thickness: f64,
    method: &str,
) -> Result<f64, String> {
    let neutral = developed / angle.abs();
    if !developed.is_finite() || !neutral.is_finite() || neutral <= TOLERANCE {
        return Err(format!(
            "{method} gives no bend allowance for a fold of {} mm sheet with an inside radius \
             of {} mm bent {}°: it must develop to more than 0 mm",
            short(thickness),
            short(radius),
            short(angle.abs().to_degrees())
        ));
    }
    Ok((neutral - radius) / thickness)
}

/// The row of a crease table for a fold: among the rows whose flute,
/// direction and side match (a row's `any` and missing flute match
/// everything), the one of the nearest thickness, an exact match of more
/// fields first.
fn crease_row<'a>(
    rows: &'a [CreaseRow<f64>],
    thickness: f64,
    flute: Option<&str>,
    direction: CreaseDirection,
    side: CreaseSide,
) -> Option<&'a CreaseRow<f64>> {
    rows.iter()
        .filter(|row| {
            row.flute
                .as_deref()
                .is_none_or(|f| flute.is_some_and(|g| g.eq_ignore_ascii_case(f)))
                && (row.direction.is_any() || row.direction == direction)
                && (row.side.is_any() || row.side == side)
        })
        .min_by(|a, b| {
            let general = |row: &CreaseRow<f64>| {
                usize::from(row.flute.is_none())
                    + usize::from(row.direction.is_any())
                    + usize::from(row.side.is_any())
            };
            (a.thickness - thickness)
                .abs()
                .total_cmp(&(b.thickness - thickness).abs())
                .then(general(a).cmp(&general(b)))
        })
}

fn short(value: f64) -> String {
    super::bearing_sizes::short_number(value)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReliefKind {
    Rectangular,
    Round,
    /// A corner relief, or a legacy square-ended bend relief in a saved file.
    Tear,
    /// A bend relief that removes no material (mitcad#4052, the panels'
    /// Tear): a slit through the bend zone beside the bend's end,
    /// [`TEAR_CLEARANCE`] wide, from just behind the bend's start line out
    /// through the material beside it; its width and depth are not used.
    /// The Flat Pattern draws it as one cut line.
    Slit,
}

/// The width of a Tear bend relief's slit, and how far it reaches behind
/// the bend's start line (mm, mitcad#4052): the smallest gap a sound body
/// holds, as a half open corner's seam ([`super::sheet_folded::HALF_OPEN_SEAM`],
/// docs/sheet-metal.md "Corner joints of a closing flange"). Material
/// beside a bend's end that touched the bend's end over a face would give
/// no sound solid.
pub const TEAR_CLEARANCE: f64 = super::sheet_folded::HALF_OPEN_SEAM;

impl Relief<f64> {
    /// The width a bend relief cuts beside a bend's end: a Tear's
    /// clearance, else its width.
    pub fn cut_width(&self) -> f64 {
        if self.kind == ReliefKind::Slit {
            TEAR_CLEARANCE
        } else {
            self.width
        }
    }

    /// How far a bend relief reaches behind the bend's start line: a
    /// Tear's clearance, else its depth.
    pub fn cut_depth(&self) -> f64 {
        if self.kind == ReliefKind::Slit {
            TEAR_CLEARANCE
        } else {
            self.depth
        }
    }

    /// How far a flange's end at a concave corner is set in from the
    /// corner (`relieve_ends`, mitcad#2117): the relief's width, a Tear's
    /// too (mitcad#4446: the `.f3d` file's tear leaves that much material
    /// flat beside the flange's end and slits it there), a Tear without a
    /// width its clearance.
    pub fn end_set_in(&self) -> f64 {
        if self.kind == ReliefKind::Slit
            && !(self.width.is_finite() && self.width > crate::sheet::TOLERANCE)
        {
            TEAR_CLEARANCE
        } else {
            self.width
        }
    }

    /// The refusal of a bend relief that cuts material but has no size
    /// (mitcad#4052), in words; none for a sized one or a Tear.
    pub fn size_refusal(&self) -> Option<String> {
        if self.kind == ReliefKind::Slit
            || [self.width, self.depth]
                .iter()
                .all(|v| v.is_finite() && *v > crate::sheet::TOLERANCE)
        {
            return None;
        }
        Some(match self.kind {
            ReliefKind::Round => ROUND_RELIEF_SIZE.to_owned(),
            _ => RECTANGULAR_RELIEF_SIZE.to_owned(),
        })
    }
}

/// A Rectangular (or a saved Tear slot's) bend relief without a size
/// (mitcad#4052).
const RECTANGULAR_RELIEF_SIZE: &str = "A Rectangular bend relief needs a width and a depth above 0. \
     Give it a size, or choose Tear for a relief that removes no material.";
/// A Tear given as a corner relief (mitcad#4052).
pub(crate) const CORNER_SLIT: &str = "A corner relief is Rectangular, Round or Tear: the slit of a \
     bend relief's Tear does not relieve a corner.";
/// A Round bend relief without a size (mitcad#4052).
const ROUND_RELIEF_SIZE: &str = "A Round bend relief needs a width and a depth above 0. Give it a \
     size, or choose Tear for a relief that removes no material.";

const LEGACY_BEND_RELIEF: &str = "This saved Tear bend relief cuts a rectangular slot. Choose Rectangular, Round or Tear to replace it.";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Relief<P> {
    #[serde(rename = "type")]
    pub kind: ReliefKind,
    pub width: P,
    pub depth: P,
}

pub(super) fn warn_legacy_bend_relief<K: Kernel>(
    relief: Option<&Relief<f64>>,
    ctx: &mut EvalContext<'_, K>,
) {
    if relief.is_some_and(|relief| relief.kind == ReliefKind::Tear) {
        ctx.warn(LEGACY_BEND_RELIEF);
    }
}

impl<P> super::FeatureDef<P> {
    /// Whether this definition explicitly stores the retired bend relief.
    pub(crate) fn has_legacy_bend_relief(&self) -> bool {
        let relief = match self {
            Self::SheetRules(rules) => Some(&rules.bend_relief),
            Self::SheetFlange(flange) => flange.relief.as_ref(),
            Self::SheetBend(bend) => bend.relief.as_ref(),
            Self::SheetFold(fold) => fold.relief.as_ref(),
            Self::SheetContourFlange(contour) => contour.relief.as_ref(),
            Self::SheetJog(jog) => jog.relief.as_ref(),
            _ => None,
        };
        relief.is_some_and(|relief| relief.kind == ReliefKind::Tear)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SheetRulesDef<P = ParamId> {
    pub thickness: P,
    pub bend_radius: P,
    pub allowance: Allowance<P>,
    pub reference_side: SheetReferenceSide,
    pub bend_relief: Relief<P>,
    pub corner_relief: Relief<P>,
    /// The part's process profile (mitcad#1939): metal when left out,
    /// unless the material of the part says otherwise
    /// ([`crate::sheet::process`]).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<SheetProcess>,
    /// The width the cutting tool (a laser's beam) takes away, mm: kerf
    /// compensation of cut sheets, a kerf bend's slit width; none: 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kerf: Option<P>,
    /// The board's flute (`A`, `B`, `C`, `E`, `F`, `BC`, ...) that crease
    /// tables match; none for a sheet without flutes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flute: Option<String>,
    /// The options of the standard box these rules were made for
    /// (mitcad#1939, `add_standard_box`): its style, sizes, board and the
    /// features it made, which `edit_standard_box` changes together.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub standard_box: Option<serde_json::Value>,
    /// Whether a Flange whose bend meets another bend at a corner cuts
    /// `corner_relief` there by itself (mitcad#2342,
    /// [`SheetRulesDef::relieves_flange_corners`]). A version flag: rules
    /// saved without it (designs made before) keep their corners as they
    /// were until the rules are edited; adding or editing rules sets it
    /// (`Document::resolve`), unless the command gives `false`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flange_corner_relief: Option<bool>,
    /// The library rules these were copied from (mitcad#6984): the place,
    /// the item and the version. The feature never reads the library to
    /// rebuild; its values above are the copy. A change of them takes it
    /// away: the rules are then detached from the library's updates.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<RulesOrigin>,
    /// What the shop can cut and bend (mitcad#7292), for the Manufacturing
    /// Check; rules without it read as the defaults.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manufacturing: Option<SheetLimits<P>>,
}

impl<P> SheetRulesDef<P> {
    /// Whether flanges cut the rules' corner relief at their corners
    /// (mitcad#2342): rules of a new or edited design whose process folds
    /// metal (corner reliefs are metal's, [`crate::sheet::process`]).
    pub fn relieves_flange_corners(&self) -> bool {
        self.flange_corner_relief == Some(true)
            && self.process.is_none_or(|p| p == SheetProcess::Metal)
    }

    pub const TYPE: &'static str = "sheet_rules";
    pub const BASE_NAME: &'static str = "SheetRules";
    // Written by hand: the allowance and the reliefs map under nested slots.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SheetRulesDef<Q>, E> {
        Ok(SheetRulesDef {
            thickness: f("thickness", &self.thickness)?,
            bend_radius: f("bend_radius", &self.bend_radius)?,
            allowance: self.allowance.map("allowance", f)?,
            process: self.process,
            kerf: self.kerf.as_ref().map(|k| f("kerf", k)).transpose()?,
            flute: self.flute.clone(),
            standard_box: self.standard_box.clone(),
            flange_corner_relief: self.flange_corner_relief,
            origin: self.origin.clone(),
            manufacturing: self
                .manufacturing
                .as_ref()
                .map(|limits| limits.map_params(f))
                .transpose()?,
            reference_side: self.reference_side,
            bend_relief: Relief {
                kind: self.bend_relief.kind,
                width: f("bend_relief.width", &self.bend_relief.width)?,
                depth: f("bend_relief.depth", &self.bend_relief.depth)?,
            },
            corner_relief: Relief {
                kind: self.corner_relief.kind,
                width: f("corner_relief.width", &self.corner_relief.width)?,
                depth: f("corner_relief.depth", &self.corner_relief.depth)?,
            },
        })
    }
}

impl SheetRulesDef<f64> {
    pub(crate) fn validate(&self) -> Result<(), String> {
        // A Tear (mitcad#4052) is a bend relief's: a corner relief's Tear is
        // the crossing of the two bends.
        if self.corner_relief.kind == ReliefKind::Slit {
            return Err(CORNER_SLIT.into());
        }
        let slit = self.bend_relief.kind == ReliefKind::Slit;
        self.map_params(&mut |slot, value| {
            let good = if slot.starts_with("allowance.") {
                allowance_value_ok(slot, *value)
            } else if slot == "kerf" || (slit && slot.starts_with("bend_relief.")) {
                // A Tear's width and depth are not used.
                value.is_finite() && *value >= 0.0
            } else if slot.starts_with("manufacturing.") {
                sheet_limits::limit_value_ok(slot, *value)
            } else {
                value.is_finite() && *value > TOLERANCE
            };
            if good {
                Ok(*value)
            } else if slot.starts_with("manufacturing.") {
                Err(format!(
                    "the sheet rules' {} must be more than 0",
                    sheet_limits::limit_name(slot)
                ))
            } else if slot.starts_with("bend_relief.") {
                // In words: the shape needs a size, or Tear (mitcad#4052).
                Err(self
                    .bend_relief
                    .size_refusal()
                    .unwrap_or_else(|| format!("invalid sheet rule {slot}: {value}")))
            } else {
                Err(format!("invalid sheet rule {slot}: {value}"))
            }
        })?;
        // A bend table and an unfold equation (mitcad#3122), checked again
        // as a saved file gives them.
        match &self.allowance {
            Allowance::BendTable {
                values, rows, csv, ..
            } => {
                if csv.is_some() {
                    return Err(
                        "the bend table's CSV text has not been read into rows: enter the table \
                         again"
                            .into(),
                    );
                }
                allowance_table::check_rows(*values, rows)?;
            }
            Allowance::Equation { expression } => allowance_table::check_equation(expression)?,
            _ => {}
        }
        if let Allowance::CreaseTable { rows, .. } = &self.allowance {
            if rows.is_empty() {
                return Err("the rules' crease table has no rows".into());
            }
            if rows
                .iter()
                .any(|row| row.allowance.is_some() == row.deduction.is_some())
            {
                return Err(
                    "each row of a crease table needs an allowance or a deduction, not both".into(),
                );
            }
        }
        Ok(())
    }
}

impl FeatureInfo for SheetRulesDef {
    fn references(&self) -> References {
        References::default()
    }
    fn check(&self, _ctx: &CheckContext<'_>) -> Result<(), String> {
        self.origin.as_ref().map_or(Ok(()), RulesOrigin::check)
    }
    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        self.map_params(&mut |_, id| Ok::<_, String>(value(*id)))?
            .validate()
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::none()
    }

    fn stored(&self) -> bool {
        // Not stored: its value has no stored form.
        false
    }
}

impl<K: Kernel> Evaluate<K> for SheetRulesDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let rules = self.map_params(&mut |_, id| ctx.param(*id))?;
        rules.validate()?;
        warn_legacy_bend_relief(Some(&rules.bend_relief), ctx);
        // A bend table that does not reach the rules' own thickness and
        // radius, or an equation that gives them no allowance, says so on
        // the rules too (mitcad#3122); the folds it fails fail with it.
        if let Some(angle) = rules.sample_angle()
            && let Err(message) = rules.fold_allowance(angle, None)
        {
            ctx.warn(message);
        }
        Ok(FeatureOutput {
            sheet_rules: Some(rules),
            ..FeatureOutput::default()
        })
    }
}

/// Settled semantic allocation. Removed references remain as tombstones so
/// that adding another region never reuses a previous panel's identity.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PanelSlot {
    pub profile: ProfileRef,
    pub slot: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SheetFaceDef<P = ParamId> {
    pub rules: FeatureUid,
    #[serde(deserialize_with = "super::extrude::profile_set")]
    pub profiles: Vec<ProfileRef>,
    /// A face joined to this sheet body (mitcad#242): the regions lie on
    /// the front or back surface of one of its planar panels and are added
    /// to that panel's material, through its thickness. Without it the
    /// face makes new bodies.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub body: Option<BodyUid>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panel_slots: Vec<PanelSlot>,
    #[serde(skip)]
    pub marker: PhantomData<P>,
    /// Which side of the sketch plane the material lies on (mitcad#3128):
    /// the rules' reference side, the other side, or half the thickness on
    /// each side.
    #[serde(default, skip_serializing_if = "FaceThicknessSide::is_default")]
    pub thickness_side: FaceThicknessSide,
    /// With `body`, a face whose sketch is not in a panel's plane is joined
    /// to the sheet by a bend of the rules' radius at the sheet's edge it
    /// lies on or near (mitcad#3128, Bend Edges).
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub bend_edges: bool,
}

/// The side of its sketch plane a Face's material lies on (mitcad#3128).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FaceThicknessSide {
    /// The rules' reference side: the sketch on the front (material along
    /// the sketch normal) or on the back.
    #[default]
    Default,
    /// The other side of the sketch plane than the rules' reference side.
    Flipped,
    /// Half the thickness on each side of the sketch plane.
    Symmetric,
}

impl FaceThicknessSide {
    pub fn is_default(&self) -> bool {
        *self == Self::Default
    }

    /// The material's offsets from the sketch plane along its normal, the
    /// lower one first.
    pub(crate) fn offsets(self, thickness: f64, reference: SheetReferenceSide) -> (f64, f64) {
        let front = reference == SheetReferenceSide::Front;
        match self {
            Self::Symmetric => (-thickness / 2.0, thickness / 2.0),
            Self::Default if front => (0.0, thickness),
            Self::Flipped if !front => (0.0, thickness),
            _ => (-thickness, 0.0),
        }
    }

    /// The chart of a new face's panel: its material on the side of the
    /// sketch plane this side says. With the default the rules' reference
    /// side ([`SheetPatchExt::from_legacy`]); flipped, the same front
    /// surface with the material on the other side of the sketch plane, so
    /// that the panel's reference surface stays the sketch plane; symmetric,
    /// the front surface half the thickness below the sketch plane.
    pub(crate) fn chart(
        self,
        panel: &SheetPlanarPatch,
        thickness: f64,
        reference: SheetReferenceSide,
    ) -> Result<SheetPatch, String> {
        let mut patch = SheetPatch::from_legacy(panel, thickness, reference)?;
        let sketch = panel.frame;
        let normal = sketch.normal();
        let SheetEmbedding::Plane {
            front_frame,
            front_to_back_sign,
        } = &mut patch.embedding
        else {
            return Err("a new sheet face is planar".into());
        };
        match self {
            Self::Default => {}
            Self::Flipped => {
                // The front surface mirrored about the sketch plane, the
                // material running the other way from it.
                let offset =
                    mitcad_vec3::dot(mitcad_vec3::sub(front_frame.origin, sketch.origin), normal);
                for (i, n) in normal.iter().enumerate() {
                    front_frame.origin[i] -= 2.0 * offset * n;
                }
                *front_to_back_sign = MaterialParity::Negative;
            }
            Self::Symmetric => {
                for (i, n) in normal.iter().enumerate() {
                    front_frame.origin[i] = sketch.origin[i] - thickness / 2.0 * n;
                }
                *front_to_back_sign = MaterialParity::Positive;
            }
        }
        Ok(patch)
    }
}

impl<P> SheetFaceDef<P> {
    pub const TYPE: &'static str = "sheet_face";
    pub const BASE_NAME: &'static str = "SheetFace";
    map_params! {
        SheetFaceDef {
            rules: copy,
            profiles: clone,
            body: copy,
            panel_slots: clone,
            marker: phantom,
            thickness_side: copy,
            bend_edges: copy,
        }
    }

    pub(crate) fn settle(&mut self, old: Option<&Self>) {
        if let Some(old) = old {
            // A reference the edit renames keeps its panel (mitcad#2285:
            // Edit Standard Box gives the blank's region a new key when its
            // outline has another number of lines): a slot given with the
            // number of a settled slot and a profile of this definition
            // takes that slot's place, so the panel's identity, its body
            // and what names them stay. Other given slots are ignored: no
            // slot is made up, and every settled slot stays.
            let given: Vec<PanelSlot> = std::mem::take(&mut self.panel_slots)
                .into_iter()
                .filter(|s| self.profiles.contains(&s.profile))
                .collect();
            self.panel_slots = old.panel_slots.clone();
            for renamed in given {
                if let Some(slot) = self.panel_slots.iter_mut().find(|s| s.slot == renamed.slot) {
                    slot.profile = renamed.profile;
                }
            }
        }
        let mut missing: Vec<_> = self
            .profiles
            .iter()
            .filter(|p| !self.panel_slots.iter().any(|s| &s.profile == *p))
            .cloned()
            .collect();
        missing.sort_by_key(|p| (p.sketch, p.region.to_string()));
        let mut next = self
            .panel_slots
            .iter()
            .map(|s| s.slot)
            .max()
            .map_or(0, |s| s.saturating_add(1));
        for profile in missing {
            self.panel_slots.push(PanelSlot {
                profile,
                slot: next,
            });
            next = next.saturating_add(1);
        }
    }
}

impl SheetFaceDef {
    /// The panels of a Face that makes new material domains (a new body, or
    /// a face joined by Bend Edges, mitcad#3128): one per region its
    /// profiles find, in the sketch's plane, each with the panel slot
    /// settled for its reference, in the order of their identities.
    pub(crate) fn panels<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<Vec<SheetPlanarPatch>, String> {
        let (sketch, found) = sheet_profile_regions(ctx, &self.profiles, SplitProfile::Refuse)?;
        let sketch_uid = sketch_uid_of(&self.profiles)?;
        let mut settled = self.clone();
        settled.settle(None);
        let mut panels = Vec::new();
        for (profile, region) in &found {
            // A region found under another key keeps the panel slot of its
            // reference, so that the panel's identity and names stay.
            let slot = settled
                .panel_slots
                .iter()
                .find(|s| s.profile == **profile)
                .expect("settled")
                .slot;
            panels.push(SheetPlanarPatch {
                id: SheetDomainId {
                    feature: ctx.uid,
                    slot,
                },
                frame: sketch.frame,
                region: SheetRegion {
                    loops: region
                        .loops
                        .iter()
                        .map(|l| {
                            let mut segments: Vec<SheetSegment> = l
                                .segments
                                .iter()
                                .map(|s| SheetSegment {
                                    id: SheetCurveId::Sketch {
                                        sketch: sketch_uid,
                                        segment: s.key.clone(),
                                    },
                                    geometry: s.geometry.clone(),
                                })
                                .collect();
                            // Ends the sketch's region takes as one vertex
                            // meet exactly in the sheet (mitcad#4267).
                            close_loop_gaps(&mut segments);
                            SheetLoop { segments }
                        })
                        .collect(),
                },
            });
        }
        panels.sort_by_key(|p| p.id);
        Ok(panels)
    }
}

impl FeatureInfo for SheetFaceDef {
    fn references(&self) -> References {
        let mut refs = References::default();
        super::extrude::profile_references(&self.profiles, &mut refs);
        refs.features.insert(self.rules);
        if let Some(body) = self.body {
            refs.body(body);
        }
        refs
    }
    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        super::extrude::check_profiles(ctx, &self.profiles)?;
        if let Some(body) = self.body {
            ctx.body(body)?;
        }
        if !matches!(ctx.feature(self.rules)?.def, FeatureDef::SheetRules(_)) {
            return Err(format!("{} is not a sheet rules feature", self.rules));
        }
        let mut slots = BTreeSet::new();
        for (i, slot) in self.panel_slots.iter().enumerate() {
            if !slots.insert(slot.slot)
                || self.panel_slots[..i]
                    .iter()
                    .any(|s| s.profile == slot.profile)
            {
                return Err("sheet panel allocation contains duplicate identities".into());
            }
        }
        Ok(())
    }
    fn creates_bodies(&self) -> bool {
        true
    }
    fn profiles(&self) -> &[ProfileRef] {
        &self.profiles
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these(self.body)
    }

    fn stored(&self) -> bool {
        true
    }
}

/// What a sheet profile reference does with a region a sketch change split
/// ([`sheet_profile_regions`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SplitProfile {
    /// Fail, naming the pieces, unless every piece besides the main one is
    /// selected by a reference of its own (a base Face: each panel's
    /// identity is the slot settled in the definition for its reference).
    Refuse,
    /// Use every piece (a joined Face: its material has no panel identity).
    Pieces,
}

/// The evaluated sketch of sheet profile references and the regions they
/// find, each with the reference whose slot it keeps.
pub(crate) type SheetProfilesOf<'a> = (Arc<SketchOutput>, Vec<(&'a ProfileRef, ProfileRegion)>);

/// The sketch of sheet profile references (all in one sketch).
fn sketch_uid_of(profiles: &[ProfileRef]) -> Result<FeatureUid, String> {
    Ok(profiles.first().ok_or("no profiles selected")?.sketch)
}

/// The regions sheet profile references find in their evaluated sketch
/// (mitcad#1444), as Extrude finds its profiles
/// ([`super::extrude::profile_regions`], [`super::SketchOutput::found`]):
/// a reference finds its region by its key; when a sketch change altered
/// the key (a corner rounded, a curve replaced or moved), the region inside
/// the outline its key traces now, else the one with the most curves in
/// common, with the warning `region r{…} found as r{…} after a change in
/// Sketch1`. The region found carries the reference's key, so each region
/// is returned with the reference whose panel slot and face names it keeps.
///
/// A reference whose region the change split into pieces: with `split`
/// [`SplitProfile::Pieces`] every piece is used, the main one under the
/// reference's key. With [`SplitProfile::Refuse`] the main piece keeps the
/// reference's slot only when each other piece is the region another
/// reference finds (the pieces selected since, each settled with a slot of
/// its own); else the Face fails, naming the pieces and asking for the
/// profiles to be selected again, rather than give a piece a slot at
/// evaluation that a later edit could hand to another region. A reference
/// that finds no region fails as Extrude does (`Sketch1 has no profile
/// r{…}`). Two references that find the same region (an old key and the
/// current one) use it once, under the one that names it exactly. A stored
/// piece of a face sketch's area that lies in an area another reference
/// finds whole now is left out, as Extrude leaves it out (mitcad#4410,
/// mitcad#4490).
pub(crate) fn sheet_profile_regions<'a, K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    profiles: &'a [ProfileRef],
    split: SplitProfile,
) -> Result<SheetProfilesOf<'a>, String> {
    let sketch_uid = sketch_uid_of(profiles)?;
    // Another component's sketch through its link (mitcad#3553).
    let link = super::extrude::sketch_link(profiles, sketch_uid);
    let sketch = ctx.linked_sketch(sketch_uid, link)?;
    let name = ctx.feature_name(sketch_uid);
    let mut all = Vec::with_capacity(profiles.len());
    for profile in profiles {
        let regions = sketch
            .found(&profile.region)
            .ok_or_else(|| super::extrude::no_profile(&name, &profile.region))?;
        all.push((profile, regions));
    }
    if split == SplitProfile::Refuse {
        for (profile, regions) in &all {
            let unselected = regions.regions.iter().skip(1).any(|piece| {
                !all.iter()
                    .any(|(_, other)| other.regions[0].profile.loops == piece.profile.loops)
            });
            if unselected {
                return Err(format!(
                    "region {} is split into {region_names} after a change in {name}; select \
                     the profiles again",
                    profile.region,
                    region_names = regions.keys()
                ));
            }
        }
    }
    // Each region with its reference and whether that reference names it
    // by the region's own key.
    let mut found: Vec<(&ProfileRef, ProfileRegion, bool)> = Vec::new();
    for (profile, regions) in all {
        if let Some(warning) = regions.warning(&profile.region, &name) {
            let place =
                crate::notice::NoticePlace::region_of(profile.sketch, profile.region.to_string());
            ctx.warn_at(warning, vec![place]);
        }
        let mut pieces = regions.profiles(&profile.region);
        if split == SplitProfile::Refuse {
            // The other pieces are the regions of references of their own
            // (checked above), whose slots they take.
            pieces.truncate(1);
        }
        for region in pieces {
            match found.iter_mut().find(|(_, r, _)| r.loops == region.loops) {
                Some(known) => {
                    if regions.exact && !known.2 {
                        *known = (profile, region, true);
                    }
                }
                None => found.push((profile, region, regions.exact)),
            }
        }
    }
    // A stored piece of a face sketch's area inside an area another
    // reference finds whole now is left out, as Extrude leaves it out
    // (`extrude::without_pieces_within`, mitcad#4410, mitcad#4490).
    let mut regions: Vec<ProfileRegion> = found.iter().map(|(_, r, _)| r.clone()).collect();
    super::extrude::without_pieces_within(&sketch, &mut regions);
    let found = found
        .into_iter()
        .filter(|(_, region, _)| regions.iter().any(|r| r.loops == region.loops))
        .map(|(profile, region, _)| (profile, region))
        .collect();
    Ok((sketch, found))
}

impl<K: Kernel> Evaluate<K> for SheetFaceDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        if let Some(body) = self.body {
            return crate::sheet::folded::join_face(self, body, ctx);
        }
        if self.bend_edges {
            return Err(
                "Bend Edges join a face to a sheet: choose the sheet the face joins".into(),
            );
        }
        let rules = ctx.sheet_rules(self.rules)?;
        let panels = self.panels(ctx)?;
        let charts: Vec<_> = panels
            .iter()
            .map(|p| {
                self.thickness_side
                    .chart(p, rules.value.thickness, rules.value.reference_side)
            })
            .collect::<Result<_, _>>()?;
        let joins = crate::sheet::planar_joins(&charts)?;
        let spec = SheetShapeSpec {
            thickness: rules.value.thickness,
            patches: &charts,
            ports: &[],
            tolerance: TOLERANCE,
        };
        let geometry = ctx
            .kernel
            .sheet_shape(&spec, &ctx.uid.to_string())
            .map_err(|e| e.to_string())?;
        if geometry.solids.is_empty() {
            return Err("sheet Face produced no solid".into());
        }
        let owner = ctx
            .env
            .features
            .iter()
            .find(|f| f.uid == ctx.uid)
            .expect("current feature")
            .component;
        let mut output = FeatureOutput::default();
        let mut assigned = BTreeSet::new();
        for solid in geometry.solids {
            if solid.membership.is_empty()
                || solid.membership.iter().any(|member| {
                    member.region != 0
                        || !charts.iter().any(|p| p.domain == member.domain)
                        || !assigned.insert(*member)
                })
            {
                return Err("sheet kernel returned ambiguous domain membership".into());
            }
            let slot = solid
                .membership
                .iter()
                .map(|member| member.domain.slot())
                .min()
                .expect("not empty");
            let body = BodyUid::new(ctx.uid, slot);
            output.changes.push(BodyChange::Set(body, solid.shape));
            output.sheets.insert(
                body,
                SheetChange::Set(SheetState {
                    schema: 2,
                    algorithm: ALGORITHM_VERSION,
                    body,
                    owner,
                    shape_generation: String::new(),
                    rules: self.rules,
                    rules_version: format!("{:032x}", rules.version),
                    panels: panels
                        .iter()
                        .filter(|p| {
                            solid
                                .membership
                                .iter()
                                .any(|m| m.domain == SheetDomainRef::Panel(p.id))
                        })
                        .cloned()
                        .collect(),
                    charts: charts
                        .iter()
                        .filter(|p| solid.membership.iter().any(|m| m.domain == p.domain))
                        .cloned()
                        .collect(),
                    bends: Vec::new(),
                    joins: joins
                        .iter()
                        .filter(|j| {
                            [j.first.boundary.domain, j.second.boundary.domain]
                                .iter()
                                .all(|domain| solid.membership.iter().any(|m| m.domain == *domain))
                        })
                        .cloned()
                        .collect(),
                    opened: Vec::new(),
                    opened_panels: Vec::new(),
                    lineage: Vec::new(),
                    overlays: Vec::new(),
                    gaps: Vec::new(),
                    invalidated: None,
                    cut_walls: Vec::new(),
                    copiers: Vec::new(),
                    blockers: Vec::new(),
                    approximation: None,
                }),
            );
        }
        if assigned.len() != panels.len() {
            return Err("sheet kernel omitted a material domain".into());
        }
        for message in geometry.diagnostics {
            ctx.warn(message);
        }
        Ok(output)
    }
}

#[cfg(test)]
#[path = "sheet_allowance_tests.rs"]
mod allowance_tests;
