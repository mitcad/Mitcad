// SPDX-License-Identifier: MIT
//! What a Wing Structure is built of beside its ribs and spars
//! (`docs/wings.md`, "The Wing Structure definition"): edge stock, skins,
//! lightening openings, joints and control surfaces. Every value has a slot
//! by the id of what it is in, as a rib group's have ([`super::parts`]):
//! `edges[e1].section.width`, `skins[k1].thickness`,
//! `lightening[l1].edge_width`, `joints[j1].outer_depth`,
//! `controls[c1].hinges.width`.

use serde::{Deserialize, Serialize};

use super::parts::{SparSectionDef, SparVertical, option};
use crate::features::ProfileRef;

/// Which way a sheet's or a bar's fibers run in the part.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grain {
    /// Along the wing's span.
    Span,
    /// Along the chord.
    Chord,
    /// Halfway between them.
    Diagonal,
}

/// A place along the span: a panel and a share of it or a distance from its
/// inner end, one of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SpanPlaceDef<P> {
    /// The section's id.
    pub panel: String,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub at_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub at_distance: Option<P>,
}

impl<P> SpanPlaceDef<P> {
    fn map_params<Q, E>(
        &self,
        at: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<SpanPlaceDef<Q>, E> {
        Ok(SpanPlaceDef {
            panel: self.panel.clone(),
            at_ratio: option(at, "at_ratio", &self.at_ratio, f)?,
            at_distance: option(at, "at_distance", &self.at_distance, f)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EdgeSideDef {
    Leading,
    Trailing,
}

/// An edge member's section: widths along the chord.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    deny_unknown_fields,
    bound(deserialize = "P: Deserialize<'de>")
)]
pub enum EdgeSectionDef<P> {
    /// The wing's own front or rear part; at the tail the triangular stock.
    Fitted {
        width: P,
        /// At its outer end; left out: `width`.
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        end_width: Option<P>,
    },
    /// The same at the trailing edge alone.
    Triangular {
        width: P,
        #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
        end_width: Option<P>,
    },
    Rectangle {
        width: P,
        height: P,
    },
    Round {
        diameter: P,
    },
    /// A closed profile of a sketch: its origin at the nose or the tail, its
    /// x axis from there into the wing, y up.
    Sketch {
        profile: ProfileRef,
    },
}

impl<P> EdgeSectionDef<P> {
    fn map_params<Q, E>(
        &self,
        at: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<EdgeSectionDef<Q>, E> {
        let at = format!("{at}.section");
        let at = at.as_str();
        Ok(match self {
            Self::Fitted { width, end_width } => EdgeSectionDef::Fitted {
                width: f(&format!("{at}.width"), width)?,
                end_width: option(at, "end_width", end_width, f)?,
            },
            Self::Triangular { width, end_width } => EdgeSectionDef::Triangular {
                width: f(&format!("{at}.width"), width)?,
                end_width: option(at, "end_width", end_width, f)?,
            },
            Self::Rectangle { width, height } => EdgeSectionDef::Rectangle {
                width: f(&format!("{at}.width"), width)?,
                height: f(&format!("{at}.height"), height)?,
            },
            Self::Round { diameter } => EdgeSectionDef::Round {
                diameter: f(&format!("{at}.diameter"), diameter)?,
            },
            Self::Sketch { profile } => EdgeSectionDef::Sketch {
                profile: profile.clone(),
            },
        })
    }
}

/// Leading or trailing edge stock.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct EdgeStockDef<P> {
    /// `e` and a number from 1 to 499.
    pub id: String,
    /// Left out: Leading Edge or Trailing Edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub side: EdgeSideDef,
    pub section: EdgeSectionDef<P>,
    pub start: SpanPlaceDef<P>,
    pub end: SpanPlaceDef<P>,
    /// Between it and the ribs.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
    /// Left on every side of the blank it is cut from.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub machining_allowance: Option<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Left out: along the span.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<Grain>,
}

pub(super) fn map_edges<P, Q, E>(
    edges: &[EdgeStockDef<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<EdgeStockDef<Q>>, E> {
    edges
        .iter()
        .map(|edge| {
            let at = format!("edges[{}]", edge.id);
            let at = at.as_str();
            Ok(EdgeStockDef {
                id: edge.id.clone(),
                name: edge.name.clone(),
                side: edge.side,
                section: edge.section.map_params(at, f)?,
                start: edge.start.map_params(&format!("{at}.start"), f)?,
                end: edge.end.map_params(&format!("{at}.end"), f)?,
                clearance: option(at, "clearance", &edge.clearance, f)?,
                machining_allowance: option(
                    at,
                    "machining_allowance",
                    &edge.machining_allowance,
                    f,
                )?,
                material: edge.material.clone(),
                grain: edge.grain,
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkinFormDef {
    /// Sheeting, a body in every panel.
    #[default]
    Sheet,
    /// A hollow body closed at both ends, one over neighboring panels.
    Shell,
}

impl SkinFormDef {
    fn is_sheet(&self) -> bool {
        *self == Self::Sheet
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SkinSidesDef {
    #[default]
    Both,
    Upper,
    Lower,
}

impl SkinSidesDef {
    fn is_both(&self) -> bool {
        *self == Self::Both
    }
}

/// Where on the chord a skin starts or ends, one of the three.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct ChordLimitDef<P> {
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub ratio: Option<P>,
    /// From the leading edge.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub distance: Option<P>,
    /// The middle of this spar, by its id.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spar: Option<String>,
}

impl<P> ChordLimitDef<P> {
    fn map_params<Q, E>(
        &self,
        at: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ChordLimitDef<Q>, E> {
        Ok(ChordLimitDef {
            ratio: option(at, "ratio", &self.ratio, f)?,
            distance: option(at, "distance", &self.distance, f)?,
            spar: self.spar.clone(),
        })
    }
}

/// Sheeting or a hollow shell on the wing's surfaces.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct SkinPartDef<P> {
    /// `k` and a number from 1 to 499.
    pub id: String,
    /// Left out: Skin or Shell.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "SkinFormDef::is_sheet")]
    pub form: SkinFormDef,
    #[serde(default, skip_serializing_if = "SkinSidesDef::is_both")]
    pub sides: SkinSidesDef,
    /// The sections' ids; none: every panel the structure has.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub panels: Vec<String>,
    /// Left out: the leading edge.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub start: Option<ChordLimitDef<P>>,
    /// Left out: the trailing edge.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub end: Option<ChordLimitDef<P>>,
    /// Square to the surface.
    pub thickness: P,
    /// Of the lower side; left out: `thickness`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub lower_thickness: Option<P>,
    /// Of a shell's inner and outer end; left out: `thickness`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub root_wall: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub tip_wall: Option<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    /// Left out: along the span.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<Grain>,
}

pub(super) fn map_skins<P, Q, E>(
    skins: &[SkinPartDef<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<SkinPartDef<Q>>, E> {
    skins
        .iter()
        .map(|skin| {
            let at = format!("skins[{}]", skin.id);
            let at = at.as_str();
            let mut limit = |name: &str, value: &Option<ChordLimitDef<P>>| {
                value
                    .as_ref()
                    .map(|limit| limit.map_params(&format!("{at}.{name}"), f))
                    .transpose()
            };
            let (start, end) = (limit("start", &skin.start)?, limit("end", &skin.end)?);
            Ok(SkinPartDef {
                id: skin.id.clone(),
                name: skin.name.clone(),
                form: skin.form,
                sides: skin.sides,
                panels: skin.panels.clone(),
                start,
                end,
                thickness: f(&format!("{at}.thickness"), &skin.thickness)?,
                lower_thickness: option(at, "lower_thickness", &skin.lower_thickness, f)?,
                root_wall: option(at, "root_wall", &skin.root_wall, f)?,
                tip_wall: option(at, "tip_wall", &skin.tip_wall, f)?,
                material: skin.material.clone(),
                grain: skin.grain,
            })
        })
        .collect()
}

/// What lightening openings look like.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "snake_case",
    deny_unknown_fields,
    bound(deserialize = "P: Deserialize<'de>")
)]
pub enum HoleShapeDef<P> {
    Round,
    Ellipse,
    RoundedRectangle {
        corner_radius: P,
    },
    /// Along the rib's outline between two upright sides.
    Outline {
        corner_radius: P,
    },
    /// A closed profile of a sketch, put into the middle of each bay.
    Sketch {
        profile: ProfileRef,
    },
}

/// A part of the chord that stays whole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct KeptRange<P> {
    /// `x` and a number.
    pub id: String,
    pub start_ratio: P,
    pub end_ratio: P,
}

/// Openings that make ribs lighter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct LighteningDef<P> {
    /// `l` and a number from 1 to 499.
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The rib groups' ids; none: every group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ribs: Vec<String>,
    /// Ribs without them, by their keys (`r1:root`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<String>,
    pub shape: HoleShapeDef<P>,
    /// The part of the chord they are in.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_start_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_end_ratio: Option<P>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub kept: Vec<KeptRange<P>>,
    /// The least distance to the rib's outline.
    pub edge_width: P,
    /// The least distance to any other opening.
    pub web_width: P,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub maximum_width: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub maximum_height: Option<P>,
    /// One that would be smaller is left out; left out: 3 mm.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub minimum_size: Option<P>,
}

pub(super) fn map_lightening<P, Q, E>(
    openings: &[LighteningDef<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<LighteningDef<Q>>, E> {
    openings
        .iter()
        .map(|one| {
            let at = format!("lightening[{}]", one.id);
            let at = at.as_str();
            let radius = format!("{at}.shape.corner_radius");
            Ok(LighteningDef {
                id: one.id.clone(),
                name: one.name.clone(),
                ribs: one.ribs.clone(),
                exclude: one.exclude.clone(),
                shape: match &one.shape {
                    HoleShapeDef::Round => HoleShapeDef::Round,
                    HoleShapeDef::Ellipse => HoleShapeDef::Ellipse,
                    HoleShapeDef::RoundedRectangle { corner_radius } => {
                        HoleShapeDef::RoundedRectangle {
                            corner_radius: f(&radius, corner_radius)?,
                        }
                    }
                    HoleShapeDef::Outline { corner_radius } => HoleShapeDef::Outline {
                        corner_radius: f(&radius, corner_radius)?,
                    },
                    HoleShapeDef::Sketch { profile } => HoleShapeDef::Sketch {
                        profile: profile.clone(),
                    },
                },
                chord_start_ratio: option(at, "chord_start_ratio", &one.chord_start_ratio, f)?,
                chord_end_ratio: option(at, "chord_end_ratio", &one.chord_end_ratio, f)?,
                kept: one
                    .kept
                    .iter()
                    .map(|kept| {
                        let at = format!("{at}.kept[{}]", kept.id);
                        Ok(KeptRange {
                            id: kept.id.clone(),
                            start_ratio: f(&format!("{at}.start_ratio"), &kept.start_ratio)?,
                            end_ratio: f(&format!("{at}.end_ratio"), &kept.end_ratio)?,
                        })
                    })
                    .collect::<Result<_, E>>()?,
                edge_width: f(&format!("{at}.edge_width"), &one.edge_width)?,
                web_width: f(&format!("{at}.web_width"), &one.web_width)?,
                maximum_width: option(at, "maximum_width", &one.maximum_width, f)?,
                maximum_height: option(at, "maximum_height", &one.maximum_height, f)?,
                minimum_size: option(at, "minimum_size", &one.minimum_size, f)?,
            })
        })
        .collect()
}

/// One rib's own lightening openings: what is left out is the definition's.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct LighteningOverride<P> {
    /// The definition's id.
    pub lightening: String,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub edge_width: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub web_width: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub maximum_width: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub maximum_height: Option<P>,
}

impl<P> LighteningOverride<P> {
    /// `at`: the slot of the rib's override.
    pub(super) fn map_params<Q, E>(
        &self,
        at: &str,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<LighteningOverride<Q>, E> {
        let at = format!("{at}.lightening[{}]", self.lightening);
        let at = at.as_str();
        Ok(LighteningOverride {
            lightening: self.lightening.clone(),
            edge_width: option(at, "edge_width", &self.edge_width, f)?,
            web_width: option(at, "web_width", &self.web_width, f)?,
            maximum_width: option(at, "maximum_width", &self.maximum_width, f)?,
            maximum_height: option(at, "maximum_height", &self.maximum_height, f)?,
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JoinerFormDef {
    #[default]
    Straight,
    /// Bent at the joint, along the panel on each side.
    Angled,
}

impl JoinerFormDef {
    fn is_straight(&self) -> bool {
        *self == Self::Straight
    }
}

/// A pin beside a joiner.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct JointPinDef<P> {
    /// `x` and a number from 1 to 8.
    pub id: String,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_distance: Option<P>,
    pub diameter: P,
    /// Into each side.
    pub depth: P,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
}

/// Where the wing comes apart, and what holds it together there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct JointDef<P> {
    /// `j` and a number from 1 to 499.
    pub id: String,
    /// Left out: Joiner.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// `root`, or the id of the section at whose outer end it is.
    pub at: String,
    #[serde(default, skip_serializing_if = "JoinerFormDef::is_straight")]
    pub form: JoinerFormDef,
    /// A rod, a tube, a bar or a rectangular or square tube.
    pub section: SparSectionDef<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_ratio: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub chord_distance: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub vertical: Option<SparVertical<P>>,
    /// Along the joiner, into the side nearer the root and the other one.
    pub inner_depth: P,
    pub outer_depth: P,
    /// What it has to go in at least; left out: one and a half times its
    /// height.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub minimum_depth: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
    /// The wall of a sleeve in each side; left out: none.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub sleeve_wall: Option<P>,
    #[serde(default = "Vec::new", skip_serializing_if = "Vec::is_empty")]
    pub pins: Vec<JointPinDef<P>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sleeve_material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin_material: Option<String>,
}

pub(super) fn map_joints<P, Q, E>(
    joints: &[JointDef<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<JointDef<Q>>, E> {
    joints
        .iter()
        .map(|joint| {
            let at = format!("joints[{}]", joint.id);
            let at = at.as_str();
            Ok(JointDef {
                id: joint.id.clone(),
                name: joint.name.clone(),
                at: joint.at.clone(),
                form: joint.form,
                section: joint.section.map_params(at, f)?,
                chord_ratio: option(at, "chord_ratio", &joint.chord_ratio, f)?,
                chord_distance: option(at, "chord_distance", &joint.chord_distance, f)?,
                vertical: joint
                    .vertical
                    .as_ref()
                    .map(|vertical| {
                        Ok(SparVertical {
                            reference: vertical.reference,
                            offset: option(
                                &format!("{at}.vertical"),
                                "offset",
                                &vertical.offset,
                                f,
                            )?,
                        })
                    })
                    .transpose()?,
                inner_depth: f(&format!("{at}.inner_depth"), &joint.inner_depth)?,
                outer_depth: f(&format!("{at}.outer_depth"), &joint.outer_depth)?,
                minimum_depth: option(at, "minimum_depth", &joint.minimum_depth, f)?,
                clearance: option(at, "clearance", &joint.clearance, f)?,
                sleeve_wall: option(at, "sleeve_wall", &joint.sleeve_wall, f)?,
                pins: joint
                    .pins
                    .iter()
                    .map(|pin| {
                        let at = format!("{at}.pins[{}]", pin.id);
                        let at = at.as_str();
                        Ok(JointPinDef {
                            id: pin.id.clone(),
                            chord_ratio: option(at, "chord_ratio", &pin.chord_ratio, f)?,
                            chord_distance: option(at, "chord_distance", &pin.chord_distance, f)?,
                            diameter: f(&format!("{at}.diameter"), &pin.diameter)?,
                            depth: f(&format!("{at}.depth"), &pin.depth)?,
                            clearance: option(at, "clearance", &pin.clearance, f)?,
                        })
                    })
                    .collect::<Result<_, E>>()?,
                material: joint.material.clone(),
                sleeve_material: joint.sleeve_material.clone(),
                pin_material: joint.pin_material.clone(),
            })
        })
        .collect()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ControlKindDef {
    /// The two sides move against each other.
    Aileron,
    /// The two sides move together.
    Flap,
}

/// How high the hinge line is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HingeHeight {
    Upper,
    #[default]
    Middle,
    Lower,
}

impl HingeHeight {
    fn is_middle(&self) -> bool {
        *self == Self::Middle
    }
}

/// Flat hinges of two leaves and a pin, evenly spaced.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct HingesDef<P> {
    pub count: P,
    /// Along the hinge line.
    pub width: P,
    /// From the hinge line into each side.
    pub leaf: P,
    pub thickness: P,
    pub pin_diameter: P,
    /// Of the recesses round them.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub clearance: Option<P>,
}

/// An aileron or a flap, a part of its own.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct ControlDef<P> {
    /// `c` and a number from 1 to 499.
    pub id: String,
    /// Left out: Aileron or Flap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    pub kind: ControlKindDef,
    pub start: SpanPlaceDef<P>,
    pub end: SpanPlaceDef<P>,
    /// Where on the chord the hinge line is, at the start and at the end;
    /// the second left out: as at the start.
    pub hinge_ratio: P,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub hinge_end_ratio: Option<P>,
    #[serde(default, skip_serializing_if = "HingeHeight::is_middle")]
    pub height: HingeHeight,
    /// From the wing to the hinge line.
    pub gap: P,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub end_clearance: Option<P>,
    /// Of its nose, to both surfaces; left out: 30 degrees.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bevel_angle: Option<P>,
    /// Positive: the trailing edge down.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub neutral_angle: Option<P>,
    /// From the neutral angle, both positive; left out: 20 degrees.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub up_angle: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub down_angle: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub hinges: Option<HingesDef<P>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub material: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hinge_material: Option<String>,
}

pub(super) fn map_controls<P, Q, E>(
    controls: &[ControlDef<P>],
    f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
) -> Result<Vec<ControlDef<Q>>, E> {
    controls
        .iter()
        .map(|control| {
            let at = format!("controls[{}]", control.id);
            let at = at.as_str();
            Ok(ControlDef {
                id: control.id.clone(),
                name: control.name.clone(),
                kind: control.kind,
                start: control.start.map_params(&format!("{at}.start"), f)?,
                end: control.end.map_params(&format!("{at}.end"), f)?,
                hinge_ratio: f(&format!("{at}.hinge_ratio"), &control.hinge_ratio)?,
                hinge_end_ratio: option(at, "hinge_end_ratio", &control.hinge_end_ratio, f)?,
                height: control.height,
                gap: f(&format!("{at}.gap"), &control.gap)?,
                end_clearance: option(at, "end_clearance", &control.end_clearance, f)?,
                bevel_angle: option(at, "bevel_angle", &control.bevel_angle, f)?,
                neutral_angle: option(at, "neutral_angle", &control.neutral_angle, f)?,
                up_angle: option(at, "up_angle", &control.up_angle, f)?,
                down_angle: option(at, "down_angle", &control.down_angle, f)?,
                hinges: control
                    .hinges
                    .as_ref()
                    .map(|hinges| {
                        let at = format!("{at}.hinges");
                        let at = at.as_str();
                        Ok(HingesDef {
                            count: f(&format!("{at}.count"), &hinges.count)?,
                            width: f(&format!("{at}.width"), &hinges.width)?,
                            leaf: f(&format!("{at}.leaf"), &hinges.leaf)?,
                            thickness: f(&format!("{at}.thickness"), &hinges.thickness)?,
                            pin_diameter: f(&format!("{at}.pin_diameter"), &hinges.pin_diameter)?,
                            clearance: option(at, "clearance", &hinges.clearance, f)?,
                        })
                    })
                    .transpose()?,
                material: control.material.clone(),
                hinge_material: control.hinge_material.clone(),
            })
        })
        .collect()
}
