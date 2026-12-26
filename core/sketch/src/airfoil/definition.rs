// SPDX-License-Identifier: MIT
//! An airfoil's definition (mitcad#6183): what the sketch's airfoil and the
//! wing's root and tip store and edit. As a feature's definition it is
//! generic over how a value refers to its parameter (`P`): [`ParamId`] in
//! the model, the parameter's name in design files, [`ValueInput`] in
//! commands, and `f64` with the parameters' values.
//!
//! Every number is a slot of its own ([`AirfoilDef::map_params`]), so a
//! literal becomes an ordinary model parameter with an automatic name as
//! any feature's value does (`resolve_value`): it has a unit, can be
//! renamed, driven by an expression and used by one elsewhere. The unit
//! follows from the slot's name (`slot_unit`): `_ratio` is a unitless
//! fraction entered and shown as a percentage
//! ([`mitcad_model_base::ratio`]), `_angle` an angle, anything else a
//! length.

use serde::{Deserialize, Serialize};

use super::designation;
use super::file_section::{FileSection, FileSurfaces};
use super::five_digit::NacaFiveDigit;
use super::four_digit::NacaFourDigit;
use super::four_digit_modified::NacaFourDigitModified;
use super::section::{AirfoilSection, MIN_TRAILING_EDGE};
use super::six_a_series::NacaSixASeries;
use super::six_series::NacaSixSeries;
use super::surfaces::{Offsets, Surfaces, UnitTrailingEdge};
use crate::geometry::P2;
use crate::ids::FeatureUid;
use crate::parameters::{ParamId, Parameters};
use crate::values::{ModelError, ValueInput};
use mitcad_model_base::internal::values::resolve_value;

/// `field` of the group `prefix` as a slot: `root.thickness_ratio`, or the
/// field alone without a prefix.
fn slot(prefix: &str, field: &str) -> String {
    if prefix.is_empty() {
        field.to_owned()
    } else {
        format!("{prefix}.{field}")
    }
}

/// Where a profile's shape comes from. Another family or a stored section
/// is another variant, its values and shape in a file of its own, and one
/// line in each `match` here.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum AirfoilProfile<P = ParamId> {
    NacaFourDigit(NacaFourDigit<P>),
    NacaFiveDigit(NacaFiveDigit<P>),
    NacaFourDigitModified(NacaFourDigitModified<P>),
    NacaSixSeries(NacaSixSeries<P>),
    NacaSixASeries(NacaSixASeries<P>),
    /// The section of a coordinate file, stored: it has no values.
    File(FileSection),
}

impl<P> AirfoilProfile<P> {
    /// Converts the values; `f` gets each one's slot, its field after
    /// `prefix` (`root.camber_ratio`), and value.
    pub fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<AirfoilProfile<Q>, E> {
        let mut f = |field: &str, value: &P| f(&slot(prefix, field), value);
        Ok(match self {
            Self::NacaFourDigit(naca) => AirfoilProfile::NacaFourDigit(naca.map_params(&mut f)?),
            Self::NacaFiveDigit(naca) => AirfoilProfile::NacaFiveDigit(naca.map_params(&mut f)?),
            Self::NacaFourDigitModified(naca) => {
                AirfoilProfile::NacaFourDigitModified(naca.map_params(&mut f)?)
            }
            Self::NacaSixSeries(naca) => AirfoilProfile::NacaSixSeries(naca.map_params(&mut f)?),
            Self::NacaSixASeries(naca) => AirfoilProfile::NacaSixASeries(naca.map_params(&mut f)?),
            Self::File(section) => AirfoilProfile::File(section.clone()),
        })
    }
}

impl AirfoilProfile<f64> {
    /// The profile a designation names: `2412`, `NACA 0012`, `23012`,
    /// `0012-63`, `63-212`, `63A409` (`designation.rs`). Its leading zeros
    /// count.
    pub fn from_designation(text: &str) -> Result<Self, String> {
        designation::read(text)
    }

    /// The designation of exactly this profile (`NACA 0012`); None for a
    /// custom one, which no designation names.
    pub fn designation(&self) -> Option<String> {
        let code = match self {
            Self::NacaFourDigit(naca) => naca.code(),
            Self::NacaFiveDigit(naca) => naca.code(),
            Self::NacaFourDigitModified(naca) => naca.code(),
            Self::NacaSixSeries(naca) => naca.code(),
            Self::NacaSixASeries(naca) => naca.code(),
            Self::File(_) => None,
        };
        code.map(|code| format!("NACA {code}"))
    }

    /// Whether every value is within its range, refused in words.
    pub fn check(&self) -> Result<(), String> {
        match self {
            Self::NacaFourDigit(naca) => naca.check(),
            Self::NacaFiveDigit(naca) => naca.check(),
            Self::NacaFourDigitModified(naca) => naca.check(),
            Self::NacaSixSeries(naca) => naca.check(),
            Self::NacaSixASeries(naca) => naca.check(),
            Self::File(section) => section.check(),
        }
    }

    /// The exact surfaces, with their trailing edge.
    pub fn surfaces(&self, edge: UnitTrailingEdge) -> Result<Box<dyn Surfaces>, String> {
        self.check()?;
        let surfaces: Box<dyn Surfaces> = match self {
            Self::NacaFourDigit(naca) => Box::new(Offsets::new(*naca, edge)),
            Self::NacaFiveDigit(naca) => Box::new(Offsets::new(naca.shape(), edge)),
            Self::NacaFourDigitModified(naca) => Box::new(Offsets::new(naca.shape(), edge)),
            Self::NacaSixSeries(naca) => Box::new(Offsets::new(naca.shape(), edge)),
            Self::NacaSixASeries(naca) => Box::new(Offsets::new(naca.shape(), edge)),
            Self::File(section) => Box::new(FileSurfaces::new(section, edge)?),
        };
        Ok(surfaces)
    }

    /// The values as command inputs.
    pub fn inputs(&self) -> AirfoilProfile<ValueInput> {
        converted(self.map_params("", &mut |_, value| Ok(ValueInput::Number(*value))))
    }
}

impl AirfoilProfile<ParamId> {
    /// The parameters as command inputs, by name.
    pub fn inputs_of(&self, params: &Parameters) -> AirfoilProfile<ValueInput> {
        converted(self.map_params("", &mut |_, id| Ok(ValueInput::Name(params.name(*id)))))
    }
}

/// The result of a conversion that cannot fail.
pub(super) fn converted<T>(result: Result<T, std::convert::Infallible>) -> T {
    match result {
        Ok(value) => value,
        Err(never) => match never {},
    }
}

/// How the section ends.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum TrailingEdge<P = ParamId> {
    /// As the profile's definition gives it: finite for a NACA four-digit
    /// profile, closed by a segment.
    #[default]
    Standard,
    /// The surfaces meet in a point.
    Sharp,
    /// This thick whatever the chord is, square to the mean line, closed by
    /// a segment.
    Custom { thickness: P },
}

/// The trailing edge of a definition that names none.
fn standard<P>() -> TrailingEdge<P> {
    TrailingEdge::Standard
}

impl<P> TrailingEdge<P> {
    pub fn is_standard(&self) -> bool {
        matches!(self, Self::Standard)
    }

    /// Converts the value as [`AirfoilProfile::map_params`] does; its slot
    /// is `<prefix>.thickness`.
    pub fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<TrailingEdge<Q>, E> {
        Ok(match self {
            Self::Standard => TrailingEdge::Standard,
            Self::Sharp => TrailingEdge::Sharp,
            Self::Custom { thickness } => TrailingEdge::Custom {
                thickness: f(&slot(prefix, "thickness"), thickness)?,
            },
        })
    }
}

impl TrailingEdge<f64> {
    /// The trailing edge on a chord of length 1, for a chord of `chord` mm.
    pub fn on_unit_chord(&self, chord: f64) -> Result<UnitTrailingEdge, String> {
        check_chord(chord)?;
        Ok(match self {
            Self::Standard => UnitTrailingEdge::AsDefined,
            Self::Sharp => UnitTrailingEdge::Thick(0.0),
            Self::Custom { thickness } => {
                if !(thickness.is_finite() && *thickness >= MIN_TRAILING_EDGE) {
                    return Err(
                        "the thickness of the trailing edge must be greater than zero: choose a \
                         sharp trailing edge for none"
                            .to_owned(),
                    );
                }
                UnitTrailingEdge::Thick(thickness / chord)
            }
        })
    }
}

fn check_chord(chord: f64) -> Result<(), String> {
    if chord.is_finite() && chord > 0.0 {
        Ok(())
    } else {
        Err("the chord length of an airfoil must be greater than zero".to_owned())
    }
}

/// Where a section lies in its plane, as Insert Points places an airfoil
/// file (mitcad#2232): the pivot, a point of the chord, is at `x` and `y`,
/// the chord runs along +X from the leading edge, and a positive incidence
/// turns it about the pivot so that the leading edge rises (clockwise).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Placement<P = ParamId> {
    /// The chord's length.
    pub chord: P,
    pub incidence_angle: P,
    /// The pivot's share of the chord from the leading edge: 0 the leading
    /// edge, 0.25 the quarter chord, 1 the trailing edge.
    pub pivot_ratio: P,
    pub x: P,
    pub y: P,
}

impl<P> Placement<P> {
    /// Converts the values as [`AirfoilProfile::map_params`] does.
    pub fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<Placement<Q>, E> {
        Ok(Placement {
            chord: f(&slot(prefix, "chord"), &self.chord)?,
            incidence_angle: f(&slot(prefix, "incidence_angle"), &self.incidence_angle)?,
            pivot_ratio: f(&slot(prefix, "pivot_ratio"), &self.pivot_ratio)?,
            x: f(&slot(prefix, "x"), &self.x)?,
            y: f(&slot(prefix, "y"), &self.y)?,
        })
    }
}

impl Placement<f64> {
    /// The chord is longer than zero and the rest are numbers.
    pub fn check(&self) -> Result<(), String> {
        check_chord(self.chord)?;
        if [self.incidence_angle, self.pivot_ratio, self.x, self.y]
            .iter()
            .all(|v| v.is_finite())
        {
            Ok(())
        } else {
            Err("the incidence, pivot and place of an airfoil must be finite numbers".to_owned())
        }
    }

    /// A point given on a chord from the origin to (1, 0), where it is in
    /// the plane.
    pub fn point(&self, p: P2) -> P2 {
        let (sin, cos) = self.incidence_angle.sin_cos();
        let along = (p[0] - self.pivot_ratio) * self.chord;
        let across = p[1] * self.chord;
        [
            self.x + cos * along + sin * across,
            self.y - sin * along + cos * across,
        ]
    }
}

/// An airfoil section: its profile, its trailing edge and where it lies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AirfoilDef<P = ParamId> {
    pub profile: AirfoilProfile<P>,
    #[serde(
        default = "standard",
        skip_serializing_if = "TrailingEdge::is_standard"
    )]
    pub trailing_edge: TrailingEdge<P>,
    pub placement: Placement<P>,
}

impl<P> AirfoilDef<P> {
    /// Converts the values; `f` gets each one's slot and value, in the
    /// order that numbers new parameters. The slots are the paths in the
    /// definition after `prefix`: `airfoils[a1].profile.camber_ratio`,
    /// `airfoils[a1].trailing_edge.thickness`,
    /// `airfoils[a1].placement.chord`.
    pub fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<AirfoilDef<Q>, E> {
        Ok(AirfoilDef {
            profile: self.profile.map_params(&slot(prefix, "profile"), f)?,
            trailing_edge: self
                .trailing_edge
                .map_params(&slot(prefix, "trailing_edge"), f)?,
            placement: self.placement.map_params(&slot(prefix, "placement"), f)?,
        })
    }
}

impl AirfoilDef<ParamId> {
    /// The definition with its parameters' values (mm, radians, fractions).
    pub fn values(&self, params: &Parameters) -> Result<AirfoilDef<f64>, String> {
        self.map_params("", &mut |_, id| {
            params
                .value(*id)
                .ok_or_else(|| "a parameter of the airfoil no longer exists".to_owned())
        })
    }
}

/// What [`AirfoilDef::resolve`] made.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedAirfoil {
    pub def: AirfoilDef<ParamId>,
    /// The names of the parameters created.
    pub created: Vec<String>,
    pub section: AirfoilSection,
}

impl AirfoilDef<ValueInput> {
    /// Turns the inputs of a command into parameters of the feature
    /// `owner`, called `owner_name` in their comments, and checks the
    /// section they give. An edited airfoil gives its definition as `old`:
    /// each slot keeps its own parameter, with its name and what uses it.
    ///
    /// All or nothing: with an input that is refused (a unit, a cycle, an
    /// unknown name) or a section that is not valid, `params` stay as they
    /// are, and with them the definition there was.
    pub fn resolve(
        &self,
        params: &mut Parameters,
        owner: FeatureUid,
        owner_name: &str,
        prefix: &str,
        old: Option<&AirfoilDef<ParamId>>,
    ) -> Result<ResolvedAirfoil, ModelError> {
        let mut before: Vec<(String, ParamId)> = Vec::new();
        if let Some(old) = old {
            converted(old.map_params(prefix, &mut |slot, id| {
                before.push((slot.to_owned(), *id));
                Ok(*id)
            }));
        }
        let mut changed = params.clone();
        let mut created = Vec::new();
        let def = self.map_params(prefix, &mut |slot, value| {
            let label = slot.rsplit('.').next().unwrap_or(slot);
            let comment = format!("{owner_name} {label}");
            let own = before.iter().find(|(s, _)| s == slot).map(|(_, id)| id);
            let (id, new) = resolve_value(&mut changed, slot, value, owner, &comment, own)?;
            created.extend(new);
            Ok::<ParamId, ModelError>(id)
        })?;
        let section = def
            .values(&changed)
            .and_then(|values| AirfoilSection::new(&values))
            .map_err(ModelError::Invalid)?;
        *params = changed;
        Ok(ResolvedAirfoil {
            def,
            created,
            section,
        })
    }
}
