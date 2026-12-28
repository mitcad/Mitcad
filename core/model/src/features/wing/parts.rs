// SPDX-License-Identifier: MIT
//! What a wing of several panels is defined by beside the fields of a
//! single panel (mitcad#7196, docs/wings.md "The Wing definition"): its
//! sections, its wingtip, the halves it has and the bodies it makes.

use std::fmt;
use std::marker::PhantomData;
use std::str::FromStr;

use serde::de::value::MapAccessDeserializer;
use serde::de::{MapAccess, Visitor};
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::Value;

use mitcad_model_base::internal::ids::{parse_number, string_serde};

use crate::parameters::ParamId;
use crate::sketch::airfoil::{AirfoilProfile, TrailingEdge};

/// The id of a section, `p<number>`: the panel and the station at its outer
/// end. It stays with them whatever their place in the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct SectionId(u32);

impl SectionId {
    /// The section of a wing whose values are in the fields of a single
    /// panel. Its slots and faces have the names of those times.
    pub const FIRST: Self = Self(1);

    /// The highest number: a mirrored panel's body has its number and half
    /// a million, and the numbers above it are the wingtips'.
    pub const MAX: u32 = 499;

    pub fn new(number: u32) -> Option<Self> {
        (1..=Self::MAX).contains(&number).then_some(Self(number))
    }

    pub fn number(self) -> u32 {
        self.0
    }
}

impl fmt::Display for SectionId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "p{}", self.0)
    }
}

impl FromStr for SectionId {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        parse_number(text, "p").and_then(Self::new).ok_or_else(|| {
            format!(
                "a wing's section is named p1 to p{}, not “{text}”",
                Self::MAX
            )
        })
    }
}

string_serde!(SectionId, "a wing's section like \"p2\"");

/// Where a station's airfoil comes from: `"previous"`, `"root"` or an
/// airfoil of its own.
#[derive(Debug, Clone, PartialEq)]
pub enum SectionProfile<P = ParamId> {
    /// That of the station before.
    Previous,
    Root,
    Own(Box<AirfoilProfile<P>>),
}

const PREVIOUS: &str = "previous";
const ROOT: &str = "root";

/// The profile of a section that names none. (A function, so that serde
/// asks no `Default` of the parameter type.)
fn previous<P>() -> SectionProfile<P> {
    SectionProfile::Previous
}

impl<P> SectionProfile<P> {
    fn is_previous(&self) -> bool {
        matches!(self, Self::Previous)
    }

    fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SectionProfile<Q>, E> {
        Ok(match self {
            Self::Previous => SectionProfile::Previous,
            Self::Root => SectionProfile::Root,
            Self::Own(profile) => SectionProfile::Own(Box::new(profile.map_params(prefix, f)?)),
        })
    }
}

impl<P: Serialize> Serialize for SectionProfile<P> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Self::Previous => serializer.serialize_str(PREVIOUS),
            Self::Root => serializer.serialize_str(ROOT),
            Self::Own(profile) => profile.serialize(serializer),
        }
    }
}

// By hand, so that what is wrong with an airfoil is said in its own words
// (an untagged enum only says that nothing matched).
impl<'de, P: Deserialize<'de>> Deserialize<'de> for SectionProfile<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct Profile<P>(PhantomData<P>);

        impl<'de, P: Deserialize<'de>> Visitor<'de> for Profile<P> {
            type Value = SectionProfile<P>;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("\"previous\", \"root\" or an airfoil")
            }

            fn visit_str<E: serde::de::Error>(self, text: &str) -> Result<SectionProfile<P>, E> {
                match text {
                    PREVIOUS => Ok(SectionProfile::Previous),
                    ROOT => Ok(SectionProfile::Root),
                    other => Err(E::unknown_variant(other, &[PREVIOUS, ROOT])),
                }
            }

            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<SectionProfile<P>, A::Error> {
                AirfoilProfile::deserialize(MapAccessDeserializer::new(map))
                    .map(|profile| SectionProfile::Own(Box::new(profile)))
            }
        }

        deserializer.deserialize_any(Profile(PhantomData))
    }
}

/// How a panel's chord goes from one end to the other (docs/wings.md
/// "Chord distribution").
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum ChordDistribution<P = ParamId> {
    /// Evenly along the span; not kept.
    Linear,
    /// Along an arc of an ellipse.
    Elliptical {
        /// Where on the arc the panel's inner end is, 0 at its wide end and
        /// 1 at its narrow one; beside `end_ratio` or neither.
        #[serde(skip_serializing_if = "Option::is_none")]
        start_ratio: Option<P>,
        #[serde(skip_serializing_if = "Option::is_none")]
        end_ratio: Option<P>,
    },
}

/// The distribution of a section that names none.
fn linear<P>() -> ChordDistribution<P> {
    ChordDistribution::Linear
}

impl<P> ChordDistribution<P> {
    fn is_linear(&self) -> bool {
        matches!(self, Self::Linear)
    }

    /// `f` gets the slots `<prefix>.start_ratio` and `<prefix>.end_ratio`.
    pub(super) fn map_params<Q, E>(
        &self,
        prefix: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ChordDistribution<Q>, E> {
        let mut ratio = |field: &str, value: &Option<P>| {
            value
                .as_ref()
                .map(|value| f(&format!("{prefix}.{field}"), value))
                .transpose()
        };
        Ok(match self {
            Self::Linear => ChordDistribution::Linear,
            Self::Elliptical {
                start_ratio,
                end_ratio,
            } => ChordDistribution::Elliptical {
                start_ratio: ratio("start_ratio", start_ratio)?,
                end_ratio: ratio("end_ratio", end_ratio)?,
            },
        })
    }
}

// By hand, as a variant without values would pass over what it is given.
impl<'de, P: Deserialize<'de>> Deserialize<'de> for ChordDistribution<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum Kind {
            Linear,
            Elliptical,
        }

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Given<P> {
            #[serde(rename = "type")]
            kind: Kind,
            #[serde(default = "Default::default")]
            start_ratio: Option<P>,
            #[serde(default = "Default::default")]
            end_ratio: Option<P>,
        }

        let given = Given::<P>::deserialize(deserializer)?;
        match (given.kind, given.start_ratio, given.end_ratio) {
            (Kind::Linear, None, None) => Ok(Self::Linear),
            (Kind::Linear, ..) => Err(serde::de::Error::custom(
                "only an elliptical chord distribution has a start and an end ratio",
            )),
            (Kind::Elliptical, start_ratio, end_ratio) => Ok(Self::Elliptical {
                start_ratio,
                end_ratio,
            }),
        }
    }
}

/// A panel and the station at its outer end; what is left out follows the
/// station before or the wing (docs/wings.md).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WingSection<P = ParamId> {
    pub id: SectionId,
    /// The panel's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub station_name: Option<String>,
    /// The panel's projected span, along the root plane's normal.
    pub span: P,
    /// Of the line that `sweep_reference_ratio` names.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub sweep_angle: Option<P>,
    /// The point of every chord whose line has the sweep; left out: 0.25.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub sweep_reference_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub dihedral_angle: Option<P>,
    /// Left out: the chord of the station before.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord: Option<P>,
    /// The station's own incidence; never beside `twist_angle`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub incidence_angle: Option<P>,
    /// The station's incidence less that of the station before.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub twist_angle: Option<P>,
    /// Left out: the wing's.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub twist_axis_ratio: Option<P>,
    /// The panel's; left out: linear.
    #[serde(
        default = "linear",
        skip_serializing_if = "ChordDistribution::is_linear"
    )]
    pub chord_distribution: ChordDistribution<P>,
    #[serde(
        default = "previous",
        skip_serializing_if = "SectionProfile::is_previous"
    )]
    pub profile: SectionProfile<P>,
    /// Left out: the wing's.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub trailing_edge: Option<TrailingEdge<P>>,
}

impl<P> WingSection<P> {
    /// A section that only has a span.
    pub fn new(id: SectionId, span: P) -> Self {
        Self {
            id,
            name: None,
            station_name: None,
            span,
            sweep_angle: None,
            sweep_reference_ratio: None,
            dihedral_angle: None,
            chord: None,
            incidence_angle: None,
            twist_angle: None,
            twist_axis_ratio: None,
            chord_distribution: ChordDistribution::Linear,
            profile: SectionProfile::Previous,
            trailing_edge: None,
        }
    }

    /// The slot of `field`: `sections[p2].span`, and for what a single
    /// panel has its own field's, so that `p1` keeps the parameters it had
    /// before the wing got other sections.
    pub(super) fn slot(id: SectionId, field: &str) -> String {
        match field {
            "span" | "sweep_angle" | "dihedral_angle" | "twist_angle" if id == SectionId::FIRST => {
                field.to_owned()
            }
            "chord" if id == SectionId::FIRST => "tip_chord".to_owned(),
            "profile" if id == SectionId::FIRST => "tip_profile".to_owned(),
            _ => format!("sections[{id}].{field}"),
        }
    }

    /// Converts the values; `f` gets each one's slot and value.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<WingSection<Q>, E> {
        let id = self.id;
        let span = f(&Self::slot(id, "span"), &self.span)?;
        let mut option = |field: &str, value: &Option<P>| {
            value
                .as_ref()
                .map(|value| f(&Self::slot(id, field), value))
                .transpose()
        };
        let sweep_angle = option("sweep_angle", &self.sweep_angle)?;
        let sweep_reference_ratio = option("sweep_reference_ratio", &self.sweep_reference_ratio)?;
        let dihedral_angle = option("dihedral_angle", &self.dihedral_angle)?;
        let chord = option("chord", &self.chord)?;
        let incidence_angle = option("incidence_angle", &self.incidence_angle)?;
        let twist_angle = option("twist_angle", &self.twist_angle)?;
        let twist_axis_ratio = option("twist_axis_ratio", &self.twist_axis_ratio)?;
        Ok(WingSection {
            id,
            name: self.name.clone(),
            station_name: self.station_name.clone(),
            span,
            sweep_angle,
            sweep_reference_ratio,
            dihedral_angle,
            chord,
            incidence_angle,
            twist_angle,
            twist_axis_ratio,
            chord_distribution: self
                .chord_distribution
                .map_params(&Self::slot(id, "chord_distribution"), f)?,
            profile: self.profile.map_params(&Self::slot(id, "profile"), f)?,
            trailing_edge: self
                .trailing_edge
                .as_ref()
                .map(|edge| edge.map_params(&Self::slot(id, "trailing_edge"), f))
                .transpose()?,
        })
    }
}

/// The point of the last station's chord whose line the tip's end lies on
/// (docs/wings.md "Tip alignment").
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TipAlignment<P = ParamId> {
    LeadingEdge,
    QuarterChord,
    MidChord,
    TrailingEdge,
    Custom { chord_ratio: P },
}

impl<P> TipAlignment<P> {
    fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<TipAlignment<Q>, E> {
        Ok(match self {
            Self::LeadingEdge => TipAlignment::LeadingEdge,
            Self::QuarterChord => TipAlignment::QuarterChord,
            Self::MidChord => TipAlignment::MidChord,
            Self::TrailingEdge => TipAlignment::TrailingEdge,
            Self::Custom { chord_ratio } => TipAlignment::Custom {
                chord_ratio: f("wingtip.alignment.chord_ratio", chord_ratio)?,
            },
        })
    }
}

impl TipAlignment<f64> {
    /// The point, as a share of the chord from the leading edge.
    pub(super) fn ratio(&self) -> f64 {
        match self {
            Self::LeadingEdge => 0.0,
            Self::QuarterChord => 0.25,
            Self::MidChord => 0.5,
            Self::TrailingEdge => 1.0,
            Self::Custom { chord_ratio } => *chord_ratio,
        }
    }
}

// By hand, as a variant without values would pass over what it is given.
impl<'de, P: Deserialize<'de>> Deserialize<'de> for TipAlignment<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Clone, Copy, PartialEq, Deserialize)]
        #[serde(rename_all = "snake_case")]
        enum Kind {
            LeadingEdge,
            QuarterChord,
            MidChord,
            TrailingEdge,
            Custom,
        }

        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Given<P> {
            #[serde(rename = "type")]
            kind: Kind,
            #[serde(default = "Default::default")]
            chord_ratio: Option<P>,
        }

        let given = Given::<P>::deserialize(deserializer)?;
        if given.kind != Kind::Custom && given.chord_ratio.is_some() {
            return Err(serde::de::Error::custom(
                "only a custom tip alignment has a chord ratio of its own",
            ));
        }
        Ok(match given.kind {
            Kind::LeadingEdge => Self::LeadingEdge,
            Kind::QuarterChord => Self::QuarterChord,
            Kind::MidChord => Self::MidChord,
            Kind::TrailingEdge => Self::TrailingEdge,
            Kind::Custom => Self::Custom {
                chord_ratio: given.chord_ratio.ok_or_else(|| {
                    serde::de::Error::custom("a custom tip alignment needs its chord ratio")
                })?,
            },
        })
    }
}

/// How the wing ends after its last station (docs/wings.md "Wingtips"). A
/// value left out has the default of its type.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum Wingtip<P = ParamId> {
    Flat,
    Beveled {
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        extension: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        rotation_angle: Option<P>,
        #[serde(default, skip_serializing_if = "super::super::is_false")]
        separate_body: bool,
    },
    Rounded {
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        extension: Option<P>,
        #[serde(default, skip_serializing_if = "super::super::is_false")]
        separate_body: bool,
    },
    Elliptical {
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        extension: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        termination_ratio: Option<P>,
        /// Beside no `termination_ratio`.
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        alignment: Option<TipAlignment<P>>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        offset: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        height: Option<P>,
        #[serde(default, skip_serializing_if = "super::super::is_false")]
        separate_body: bool,
    },
    Raked {
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        extension: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        sweep_angle: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        alignment: Option<TipAlignment<P>>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        chord_ratio: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        height: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        rotation_angle: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        leading_edge_radius: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        trailing_edge_radius: Option<P>,
        #[serde(default, skip_serializing_if = "super::super::is_false")]
        separate_body: bool,
    },
    Pointed {
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        extension: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        termination_ratio: Option<P>,
        /// Beside no `termination_ratio`.
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        alignment: Option<TipAlignment<P>>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        offset: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        height: Option<P>,
        #[serde(default, skip_serializing_if = "super::super::is_false")]
        separate_body: bool,
    },
}

/// Reads a definition's wingtip: an alignment on a tip that has no point to
/// align is refused in words, not as a field no one knows (or, on a flat
/// end, passed over).
pub(super) fn read_wingtip<'de, D: Deserializer<'de>, P: Deserialize<'de>>(
    deserializer: D,
) -> Result<Option<Box<Wingtip<P>>>, D::Error> {
    let Some(given) = Option::<Value>::deserialize(deserializer)? else {
        return Ok(None);
    };
    let kind = given.get("type").and_then(Value::as_str);
    if matches!(kind, Some("flat" | "beveled" | "rounded")) && given.get("alignment").is_some() {
        return Err(serde::de::Error::custom(
            "a flat, a beveled and a rounded wingtip have no point to align: choose an \
             elliptical, a raked or a pointed one, or leave the alignment out",
        ));
    }
    Wingtip::deserialize(given)
        .map(|tip| Some(Box::new(tip)))
        .map_err(serde::de::Error::custom)
}

/// Converts a value that may be left out.
fn optional<P, Q, E>(
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    slot: &str,
    value: &Option<P>,
) -> Result<Option<Q>, E> {
    value.as_ref().map(|value| f(slot, value)).transpose()
}

impl<P> Wingtip<P> {
    /// The alignment, and whether the tip's end is placed on the chord
    /// beside it.
    pub(super) fn alignment(&self) -> (Option<&TipAlignment<P>>, bool) {
        match self {
            Self::Flat | Self::Beveled { .. } | Self::Rounded { .. } => (None, false),
            Self::Elliptical {
                alignment,
                termination_ratio,
                ..
            }
            | Self::Pointed {
                alignment,
                termination_ratio,
                ..
            } => (alignment.as_ref(), termination_ratio.is_some()),
            Self::Raked { alignment, .. } => (alignment.as_ref(), false),
        }
    }

    /// Whether the tip is a body of its own.
    pub fn separate_body(&self) -> bool {
        match self {
            Self::Flat => false,
            Self::Beveled { separate_body, .. }
            | Self::Rounded { separate_body, .. }
            | Self::Elliptical { separate_body, .. }
            | Self::Raked { separate_body, .. }
            | Self::Pointed { separate_body, .. } => *separate_body,
        }
    }

    /// Converts the values; `f` gets each one's slot, `wingtip.extension`,
    /// and value.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<Wingtip<Q>, E> {
        Ok(match self {
            Self::Flat => Wingtip::Flat,
            Self::Beveled {
                extension,
                rotation_angle,
                separate_body,
            } => Wingtip::Beveled {
                extension: optional(f, "wingtip.extension", extension)?,
                rotation_angle: optional(f, "wingtip.rotation_angle", rotation_angle)?,
                separate_body: *separate_body,
            },
            Self::Rounded {
                extension,
                separate_body,
            } => Wingtip::Rounded {
                extension: optional(f, "wingtip.extension", extension)?,
                separate_body: *separate_body,
            },
            Self::Elliptical {
                extension,
                termination_ratio,
                alignment,
                offset,
                height,
                separate_body,
            } => Wingtip::Elliptical {
                extension: optional(f, "wingtip.extension", extension)?,
                termination_ratio: optional(f, "wingtip.termination_ratio", termination_ratio)?,
                alignment: alignment
                    .as_ref()
                    .map(|alignment| alignment.map_params(f))
                    .transpose()?,
                offset: optional(f, "wingtip.offset", offset)?,
                height: optional(f, "wingtip.height", height)?,
                separate_body: *separate_body,
            },
            Self::Raked {
                extension,
                sweep_angle,
                alignment,
                chord_ratio,
                height,
                rotation_angle,
                leading_edge_radius,
                trailing_edge_radius,
                separate_body,
            } => Wingtip::Raked {
                extension: optional(f, "wingtip.extension", extension)?,
                sweep_angle: optional(f, "wingtip.sweep_angle", sweep_angle)?,
                alignment: alignment
                    .as_ref()
                    .map(|alignment| alignment.map_params(f))
                    .transpose()?,
                chord_ratio: optional(f, "wingtip.chord_ratio", chord_ratio)?,
                height: optional(f, "wingtip.height", height)?,
                rotation_angle: optional(f, "wingtip.rotation_angle", rotation_angle)?,
                leading_edge_radius: optional(
                    f,
                    "wingtip.leading_edge_radius",
                    leading_edge_radius,
                )?,
                trailing_edge_radius: optional(
                    f,
                    "wingtip.trailing_edge_radius",
                    trailing_edge_radius,
                )?,
                separate_body: *separate_body,
            },
            Self::Pointed {
                extension,
                termination_ratio,
                alignment,
                offset,
                height,
                separate_body,
            } => Wingtip::Pointed {
                extension: optional(f, "wingtip.extension", extension)?,
                termination_ratio: optional(f, "wingtip.termination_ratio", termination_ratio)?,
                alignment: alignment
                    .as_ref()
                    .map(|alignment| alignment.map_params(f))
                    .transpose()?,
                offset: optional(f, "wingtip.offset", offset)?,
                height: optional(f, "wingtip.height", height)?,
                separate_body: *separate_body,
            },
        })
    }
}

/// Which halves of the wing there are.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WingSymmetry {
    #[default]
    Half,
    /// The other side of the root's plane.
    Mirrored,
    Both,
}

impl WingSymmetry {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

/// The bodies the wing is made as.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WingBodies {
    #[default]
    Joined,
    /// A body for each half of a wing that has both.
    Halves,
    /// A body for each panel.
    Panels,
}

impl WingBodies {
    pub(super) fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
