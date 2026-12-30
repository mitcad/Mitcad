// SPDX-License-Identifier: MIT
//! What a Wing Structure's definition is made of (mitcad#7196,
//! `docs/wings.md` "The Wing Structure definition"): its rib groups,
//! overrides and spars. Every value has a slot by the id of what it is in,
//! never by its place in a list: `ribs[r1].distribution.spacing`,
//! `overrides[r1:root].thickness`, `spars[s1].start.chord_ratio`. A rib
//! inside a stretch is not told by its key alone, so its override's slots
//! say its place too (`RibOverrideDef::slot`).

use std::collections::{BTreeSet, HashMap};

use mitcad_wing::Within;
use serde::{Deserialize, Serialize};

use super::built::{Grain, LighteningOverride};
use crate::features::path::CurvePath;

fn yes() -> bool {
    true
}

fn is_yes(value: &bool) -> bool {
    *value
}

/// Maps the optional value of the field `name` of what has the slot `at`.
pub(super) fn option<P, Q, E>(
    at: &str,
    name: &str,
    value: &Option<P>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<Q>, E> {
    value
        .as_ref()
        .map(|value| f(&format!("{at}.{name}"), value))
        .transpose()
}

/// The halves of a wing that has both which get a structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StructureSides {
    Both,
    First,
    Mirrored,
}

/// What the wing's own bodies are beside the structure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourceUse {
    /// The shape the structure is made to: left out of mass, bills of
    /// materials and of every output that names no bodies.
    #[default]
    Reference,
    /// Bodies as any other.
    Physical,
}

impl SourceUse {
    pub(super) fn is_reference(&self) -> bool {
        *self == Self::Reference
    }
}

/// What the structure gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StructureOutput {
    /// A body for each rib and member.
    #[default]
    Bodies,
    /// A component for each of these bodies.
    Components,
    /// What touches as one solid, the rest apart.
    Joined,
}

impl StructureOutput {
    pub(super) fn is_bodies(&self) -> bool {
        *self == Self::Bodies
    }
}

/// Room kept inside the wing's surfaces for a skin, square to them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SkinAllowance<P> {
    /// Left out: none.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub upper_allowance: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub lower_allowance: Option<P>,
}

pub(super) fn map_skin<P, Q, E>(
    skin: &Option<SkinAllowance<P>>,
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Option<SkinAllowance<Q>>, E> {
    skin.as_ref()
        .map(|skin| {
            Ok(SkinAllowance {
                upper_allowance: option("skin", "upper_allowance", &skin.upper_allowance, f)?,
                lower_allowance: option("skin", "lower_allowance", &skin.lower_allowance, f)?,
            })
        })
        .transpose()
}

/// How a group's ribs are spread over a stretch.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    deny_unknown_fields,
    bound(deserialize = "P: Deserialize<'de>")
)]
pub enum RibDistribution<P> {
    /// That many, the stretch's ends among them.
    Count { count: P },
    /// From the start at that distance, and the end.
    Spacing { spacing: P },
    /// Evenly, no farther apart than that.
    MaxSpacing { spacing: P },
    /// Only at these places.
    Positions { positions: Vec<RibPosition<P>> },
}

/// A place in the group's panels taken together: a distance from their start
/// or a share of their spans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct RibPosition<P> {
    /// `x` and a number, not used by another position or extra rib of the
    /// group.
    pub id: String,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub distance: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub ratio: Option<P>,
}

/// One more rib in a panel: a distance from its inner end or a share of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct ExtraRibDef<P> {
    /// `x` and a number.
    pub id: String,
    /// The section's id.
    pub panel: String,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub distance: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub ratio: Option<P>,
}

/// How a rib's plane lies.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    deny_unknown_fields,
    bound(deserialize = "P: Deserialize<'de>")
)]
pub enum RibOrientation<P> {
    /// Parallel to the root.
    #[default]
    Root,
    /// Square to the panel's quarter chord line.
    Span,
    /// Square to a straight spar, by its id.
    Spar { spar: String },
    /// Turned from the root's plane; positive: the trailing edge outwards.
    Angle { angle: P },
}

impl<P> RibOrientation<P> {
    fn is_root(&self) -> bool {
        matches!(self, Self::Root)
    }

    fn map_params<Q, E>(
        &self,
        at: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<RibOrientation<Q>, E> {
        Ok(match self {
            Self::Root => RibOrientation::Root,
            Self::Span => RibOrientation::Span,
            Self::Spar { spar } => RibOrientation::Spar { spar: spar.clone() },
            Self::Angle { angle } => RibOrientation::Angle {
                angle: f(&format!("{at}.orientation.angle"), angle)?,
            },
        })
    }
}

/// How a rib follows the wing across its thickness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RibModeDef {
    /// Two parallel plane faces and one outline.
    #[default]
    Flat,
    /// The wing's inside itself between them.
    Conforming,
}

impl RibModeDef {
    fn is_flat(&self) -> bool {
        *self == Self::Flat
    }
}

/// A rib a group leaves out, by its key without the group (`p1.3`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ExcludedRib {
    /// At an end or an extra one; of a rib inside a stretch, as the key
    /// reads now, stored with its place.
    Key(String),
    Placed(PlacedRib),
}

/// A rib inside a stretch and where it was: see [`RibOverrideDef`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlacedRib {
    pub rib: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub between: Option<[String; 2]>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
}

impl ExcludedRib {
    pub fn rib(&self) -> &str {
        match self {
            Self::Key(rib) => rib,
            Self::Placed(placed) => &placed.rib,
        }
    }

    /// Stores where the rib is in its stretch.
    pub(crate) fn keep(&mut self, within: &Within) {
        *self = Self::Placed(PlacedRib {
            rib: self.rib().to_owned(),
            of: Some(within.of),
            between: Some(within.between.map(|end| end.to_string())),
            share: Some(within.share),
        });
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct RibGroupDef<P> {
    /// `r` and a number from 1 to 999.
    pub id: String,
    /// Left out: Rib.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The sections' ids; none: every panel the structure has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<String>,
    pub distribution: RibDistribution<P>,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub root_rib: bool,
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub tip_rib: bool,
    /// Ribs at the panels' shared ends; without them the neighboring panels
    /// are one stretch.
    #[serde(default = "yes", skip_serializing_if = "is_yes")]
    pub boundary_ribs: bool,
    /// The ends that have two ribs: `root`, `tip` or a section's id.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub doubled: Vec<String>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub double_gap: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub start_offset: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub end_offset: Option<P>,
    /// Ribs left out.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<ExcludedRib>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<ExtraRibDef<P>>,
    pub thickness: P,
    /// Left out: what any body has.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(
        default = "Default::default",
        skip_serializing_if = "RibOrientation::is_root"
    )]
    pub orientation: RibOrientation<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_start_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_end_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub leading_edge_setback: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub trailing_edge_setback: Option<P>,
    /// All round, on top of the allowances.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
    /// Left out: the structure's skin's.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub upper_allowance: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub lower_allowance: Option<P>,
    #[serde(default, skip_serializing_if = "RibModeDef::is_flat")]
    pub mode: RibModeDef,
    /// Which way the sheet's fibers run; left out: along the chord.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<Grain>,
}

impl<P> RibGroupDef<P> {
    fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<RibGroupDef<Q>, E> {
        let at = format!("ribs[{}]", self.id);
        let at = at.as_str();
        let distribution = match &self.distribution {
            RibDistribution::Count { count } => RibDistribution::Count {
                count: f(&format!("{at}.distribution.count"), count)?,
            },
            RibDistribution::Spacing { spacing } => RibDistribution::Spacing {
                spacing: f(&format!("{at}.distribution.spacing"), spacing)?,
            },
            RibDistribution::MaxSpacing { spacing } => RibDistribution::MaxSpacing {
                spacing: f(&format!("{at}.distribution.spacing"), spacing)?,
            },
            RibDistribution::Positions { positions } => RibDistribution::Positions {
                positions: positions
                    .iter()
                    .map(|position| {
                        let at = format!("{at}.distribution.positions[{}]", position.id);
                        Ok(RibPosition {
                            id: position.id.clone(),
                            distance: option(&at, "distance", &position.distance, f)?,
                            ratio: option(&at, "ratio", &position.ratio, f)?,
                        })
                    })
                    .collect::<Result<_, E>>()?,
            },
        };
        let double_gap = option(at, "double_gap", &self.double_gap, f)?;
        let start_offset = option(at, "start_offset", &self.start_offset, f)?;
        let end_offset = option(at, "end_offset", &self.end_offset, f)?;
        let extra = self
            .extra
            .iter()
            .map(|extra| {
                let at = format!("{at}.extra[{}]", extra.id);
                Ok(ExtraRibDef {
                    id: extra.id.clone(),
                    panel: extra.panel.clone(),
                    distance: option(&at, "distance", &extra.distance, f)?,
                    ratio: option(&at, "ratio", &extra.ratio, f)?,
                })
            })
            .collect::<Result<_, E>>()?;
        Ok(RibGroupDef {
            id: self.id.clone(),
            name: self.name.clone(),
            panels: self.panels.clone(),
            distribution,
            root_rib: self.root_rib,
            tip_rib: self.tip_rib,
            boundary_ribs: self.boundary_ribs,
            doubled: self.doubled.clone(),
            double_gap,
            start_offset,
            end_offset,
            exclude: self.exclude.clone(),
            extra,
            thickness: f(&format!("{at}.thickness"), &self.thickness)?,
            material: self.material.clone(),
            orientation: self.orientation.map_params(at, f)?,
            chord_start_ratio: option(at, "chord_start_ratio", &self.chord_start_ratio, f)?,
            chord_end_ratio: option(at, "chord_end_ratio", &self.chord_end_ratio, f)?,
            leading_edge_setback: option(
                at,
                "leading_edge_setback",
                &self.leading_edge_setback,
                f,
            )?,
            trailing_edge_setback: option(
                at,
                "trailing_edge_setback",
                &self.trailing_edge_setback,
                f,
            )?,
            clearance: option(at, "clearance", &self.clearance, f)?,
            upper_allowance: option(at, "upper_allowance", &self.upper_allowance, f)?,
            lower_allowance: option(at, "lower_allowance", &self.lower_allowance, f)?,
            mode: self.mode,
            grain: self.grain,
        })
    }
}

pub(super) fn map_ribs<P, Q, E>(
    groups: &[RibGroupDef<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<RibGroupDef<Q>>, E> {
    groups.iter().map(|group| group.map_params(f)).collect()
}

/// How a member goes through a rib.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CutoutType {
    /// Through and enclosed.
    #[default]
    Hole,
    SlotAbove,
    SlotBelow,
    RecessUpper,
    RecessLower,
    None,
}

/// A spar's cutout in every rib it goes through.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutoutDef {
    #[serde(rename = "type", default)]
    pub kind: CutoutType,
}

impl CutoutDef {
    fn is_hole(&self) -> bool {
        self.kind == CutoutType::Hole
    }
}

/// One rib's own opening for one spar: what is left out is the spar's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct CutoutOverride<P> {
    /// The spar's id.
    pub spar: String,
    #[serde(rename = "type", default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<CutoutType>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
}

/// One rib's own values: what is left out is its group's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct RibOverrideDef<P> {
    /// The rib's key: `r1:root`, `r1:p1.3`.
    pub rib: String,
    /// How many intervals its stretch had when this was given to it. This
    /// and the next two are of a rib inside a stretch; left out they are
    /// filled in as the structure is stored.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<u32>,
    /// The stretch's two ends then, from the root: `root`, or the id of the
    /// panel whose outer end it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub between: Option<[String; 2]>,
    /// The rib's place then, from the first of them, of the stretch's
    /// length.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub share: Option<f64>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub thickness: Option<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub orientation: Option<RibOrientation<P>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_start_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_end_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub leading_edge_setback: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub trailing_edge_setback: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub upper_allowance: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub lower_allowance: Option<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<RibModeDef>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub cutouts: Vec<CutoutOverride<P>>,
    /// Its own limits for lightening openings.
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub lightening: Vec<LighteningOverride<P>>,
}

impl<P> RibOverrideDef<P> {
    /// Stores where its rib is in its stretch.
    pub(crate) fn keep(&mut self, within: &Within) {
        self.of = Some(within.of);
        self.between = Some(within.between.map(|end| end.to_string()));
        self.share = Some(within.share);
    }

    /// What the slots of its values are in: `overrides[r1:root]`, and
    /// `overrides[r1:p1.3/6/root-p1]` for the third rib of a stretch of six
    /// intervals from the root to p1. The same key is another rib in a
    /// stretch divided otherwise, and an override may be of either: with the
    /// key alone the two would share their parameters.
    fn slot(&self) -> String {
        let mut at = format!("overrides[{}", self.rib);
        if let Some(of) = self.of {
            at.push_str(&format!("/{of}"));
        }
        if let Some([from, to]) = &self.between {
            at.push_str(&format!("/{from}-{to}"));
        }
        at.push(']');
        at
    }

    fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<RibOverrideDef<Q>, E> {
        let at = self.slot();
        let at = at.as_str();
        Ok(RibOverrideDef {
            rib: self.rib.clone(),
            of: self.of,
            between: self.between.clone(),
            share: self.share,
            thickness: option(at, "thickness", &self.thickness, f)?,
            material: self.material.clone(),
            orientation: self
                .orientation
                .as_ref()
                .map(|orientation| orientation.map_params(at, f))
                .transpose()?,
            chord_start_ratio: option(at, "chord_start_ratio", &self.chord_start_ratio, f)?,
            chord_end_ratio: option(at, "chord_end_ratio", &self.chord_end_ratio, f)?,
            leading_edge_setback: option(
                at,
                "leading_edge_setback",
                &self.leading_edge_setback,
                f,
            )?,
            trailing_edge_setback: option(
                at,
                "trailing_edge_setback",
                &self.trailing_edge_setback,
                f,
            )?,
            clearance: option(at, "clearance", &self.clearance, f)?,
            upper_allowance: option(at, "upper_allowance", &self.upper_allowance, f)?,
            lower_allowance: option(at, "lower_allowance", &self.lower_allowance, f)?,
            mode: self.mode,
            cutouts: self
                .cutouts
                .iter()
                .map(|cutout| {
                    let at = format!("{at}.cutouts[{}]", cutout.spar);
                    Ok(CutoutOverride {
                        spar: cutout.spar.clone(),
                        kind: cutout.kind,
                        clearance: option(&at, "clearance", &cutout.clearance, f)?,
                    })
                })
                .collect::<Result<_, E>>()?,
            lightening: self
                .lightening
                .iter()
                .map(|one| one.map_params(at, f))
                .collect::<Result<_, E>>()?,
        })
    }
}

pub(super) fn map_overrides<P, Q, E>(
    overrides: &[RibOverrideDef<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<RibOverrideDef<Q>>, E> {
    overrides.iter().map(|one| one.map_params(f)).collect()
}

/// `slots`, what the values of the stored overrides `old` have by their
/// slots, for the overrides `new` that take their place. One that is sent by
/// its rib's key alone, or with `of` alone, takes over what the stored one of
/// that key has, for the place is only filled in as it is stored. It does not
/// where the stored one is sent too, or where several have the key.
pub(crate) fn take_over<P, Q, T>(
    new: &[RibOverrideDef<P>],
    old: &[RibOverrideDef<Q>],
    slots: &mut HashMap<String, T>,
) {
    let sent: BTreeSet<String> = new.iter().map(RibOverrideDef::slot).collect();
    let stored: BTreeSet<String> = old.iter().map(RibOverrideDef::slot).collect();
    for one in new.iter().filter(|one| one.between.is_none()) {
        let now = one.slot();
        if stored.contains(&now) {
            continue;
        }
        let mut left = old
            .iter()
            .filter(|was| was.rib == one.rib && (one.of.is_none() || one.of == was.of))
            .map(RibOverrideDef::slot)
            .filter(|was| !sent.contains(was));
        let (Some(was), None) = (left.next(), left.next()) else {
            continue;
        };
        let values: Vec<String> = slots
            .keys()
            .filter(|slot| slot.starts_with(&was))
            .cloned()
            .collect();
        for slot in values {
            if let Some(value) = slots.remove(&slot) {
                slots.insert(format!("{now}{}", &slot[was.len()..]), value);
            }
        }
    }
}

/// A member's section, square to its axis: `width` along the chord,
/// `height` up.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    deny_unknown_fields,
    bound(deserialize = "P: Deserialize<'de>")
)]
pub enum SparSectionDef<P> {
    Rod {
        diameter: P,
    },
    Tube {
        diameter: P,
        wall: P,
    },
    Rectangle {
        width: P,
        height: P,
    },
    SquareTube {
        width: P,
        wall: P,
    },
    RectangularTube {
        width: P,
        height: P,
        wall: P,
    },
    /// Against the inside of the wing's upper surface.
    UpperCap {
        width: P,
        thickness: P,
    },
    LowerCap {
        width: P,
        thickness: P,
    },
    /// From the inside of the lower surface to that of the upper one, less
    /// the margins.
    Web {
        thickness: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        lower_margin: Option<P>,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        upper_margin: Option<P>,
    },
}

impl<P> SparSectionDef<P> {
    pub(super) fn map_params<Q, E>(
        &self,
        spar: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SparSectionDef<Q>, E> {
        let at = format!("{spar}.section");
        let mut one = |name: &str, value: &P| f(&format!("{at}.{name}"), value);
        Ok(match self {
            Self::Rod { diameter } => SparSectionDef::Rod {
                diameter: one("diameter", diameter)?,
            },
            Self::Tube { diameter, wall } => SparSectionDef::Tube {
                diameter: one("diameter", diameter)?,
                wall: one("wall", wall)?,
            },
            Self::Rectangle { width, height } => SparSectionDef::Rectangle {
                width: one("width", width)?,
                height: one("height", height)?,
            },
            Self::SquareTube { width, wall } => SparSectionDef::SquareTube {
                width: one("width", width)?,
                wall: one("wall", wall)?,
            },
            Self::RectangularTube {
                width,
                height,
                wall,
            } => SparSectionDef::RectangularTube {
                width: one("width", width)?,
                height: one("height", height)?,
                wall: one("wall", wall)?,
            },
            Self::UpperCap { width, thickness } => SparSectionDef::UpperCap {
                width: one("width", width)?,
                thickness: one("thickness", thickness)?,
            },
            Self::LowerCap { width, thickness } => SparSectionDef::LowerCap {
                width: one("width", width)?,
                thickness: one("thickness", thickness)?,
            },
            Self::Web {
                thickness,
                lower_margin,
                upper_margin,
            } => SparSectionDef::Web {
                thickness: one("thickness", thickness)?,
                lower_margin: lower_margin
                    .as_ref()
                    .map(|value| one("lower_margin", value))
                    .transpose()?,
                upper_margin: upper_margin
                    .as_ref()
                    .map(|value| one("upper_margin", value))
                    .transpose()?,
            },
        })
    }
}

/// An end of a member: a panel, a place along it and one on the chord.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SparEndDef<P> {
    /// The section's id.
    pub panel: String,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub at_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub at_distance: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_distance: Option<P>,
}

impl<P> SparEndDef<P> {
    fn map_params<Q, E>(
        &self,
        at: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SparEndDef<Q>, E> {
        Ok(SparEndDef {
            panel: self.panel.clone(),
            at_ratio: option(at, "at_ratio", &self.at_ratio, f)?,
            at_distance: option(at, "at_distance", &self.at_distance, f)?,
            chord_ratio: option(at, "chord_ratio", &self.chord_ratio, f)?,
            chord_distance: option(at, "chord_distance", &self.chord_distance, f)?,
        })
    }
}

/// What a member's height is measured from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum VerticalFrom {
    Chord,
    Camber,
    /// Halfway between the two surfaces at that point of the chord.
    #[default]
    Middle,
    Upper,
    Lower,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SparVertical<P> {
    #[serde(default)]
    pub reference: VerticalFrom,
    /// Upwards; left out: none.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub offset: Option<P>,
}

/// What a member runs along.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum SparPathDef {
    /// One line from the start to the end.
    #[default]
    Straight,
    /// A line in every panel.
    PerPanel,
    /// Through the wing at every section.
    Follow {
        #[serde(default = "yes", skip_serializing_if = "is_yes")]
        follow_sweep: bool,
        #[serde(default = "yes", skip_serializing_if = "is_yes")]
        follow_dihedral: bool,
        #[serde(default = "yes", skip_serializing_if = "is_yes")]
        follow_twist: bool,
    },
    /// Curves of a sketch, a 3D sketch or edges, as a sweep's path.
    Custom { curves: CurvePath },
}

impl SparPathDef {
    fn is_straight(&self) -> bool {
        matches!(self, Self::Straight)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SparDef<P> {
    /// `s` and a number from 1 to 499.
    pub id: String,
    /// Left out: Spar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub section: SparSectionDef<P>,
    pub start: SparEndDef<P>,
    pub end: SparEndDef<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub vertical: Option<SparVertical<P>>,
    /// About its axis; positive raises the edge towards the leading edge.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub rotation_angle: Option<P>,
    #[serde(default, skip_serializing_if = "SparPathDef::is_straight")]
    pub path: SparPathDef,
    /// Of its opening on every side.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
    #[serde(default, skip_serializing_if = "CutoutDef::is_hole")]
    pub cutout: CutoutDef,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
}

impl<P> SparDef<P> {
    fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SparDef<Q>, E> {
        let at = format!("spars[{}]", self.id);
        let at = at.as_str();
        Ok(SparDef {
            id: self.id.clone(),
            name: self.name.clone(),
            section: self.section.map_params(at, f)?,
            start: self.start.map_params(&format!("{at}.start"), f)?,
            end: self.end.map_params(&format!("{at}.end"), f)?,
            vertical: self
                .vertical
                .as_ref()
                .map(|vertical| {
                    Ok(SparVertical {
                        reference: vertical.reference,
                        offset: option(&format!("{at}.vertical"), "offset", &vertical.offset, f)?,
                    })
                })
                .transpose()?,
            rotation_angle: option(at, "rotation_angle", &self.rotation_angle, f)?,
            path: self.path.clone(),
            clearance: option(at, "clearance", &self.clearance, f)?,
            cutout: self.cutout,
            material: self.material.clone(),
        })
    }
}

pub(super) fn map_spars<P, Q, E>(
    spars: &[SparDef<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<SparDef<Q>>, E> {
    spars.iter().map(|spar| spar.map_params(f)).collect()
}
