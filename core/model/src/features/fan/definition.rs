// SPDX-License-Identifier: MIT
//! The parts of a fan's definition (mitcad#8138), each generic over how a
//! value refers to its parameter as every definition is. A part's values
//! have slots named after it (`frame.size`, `stator.count`), so a part put
//! in or left out leaves the others' parameters as they are.

use serde::{Deserialize, Serialize};

use crate::parameters::ParamId;

/// What the feature makes, and so which parts its definition may have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FanKind {
    /// A rotor, in a square frame or without one.
    Axial,
    /// A rotor in a duct with a stator behind it.
    Ducted,
    /// A radial wheel, in a spiral housing or without one.
    Blower,
}

/// A body of the feature, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FanPart {
    Rotor,
    /// The frame, the duct with its stator, or the spiral housing.
    Housing,
    Lid,
}

impl FanPart {
    pub const ALL: [Self; 3] = [Self::Rotor, Self::Housing, Self::Lid];

    /// The body's index in the feature.
    pub fn index(self) -> u32 {
        self as u32
    }
}

/// An end of the hub or of the housing along the shaft: the front is where
/// the air comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FanSide {
    Front,
    Back,
}

/// A spinner's outline from the hub to its tip.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NoseShape {
    /// Half an ellipse.
    #[default]
    Elliptical,
    /// A parabola: round at its end, with an edge at the hub.
    Parabolic,
    Conical,
}

/// The kinds of a field for [`part!`].
macro_rules! field {
    ($s:ident, $f:ident, $prefix:expr, $field:ident, value) => {
        $f(concat!($prefix, ".", stringify!($field)), &$s.$field)?
    };
    ($s:ident, $f:ident, $prefix:expr, $field:ident, option) => {
        $s.$field
            .as_ref()
            .map(|value| $f(concat!($prefix, ".", stringify!($field)), value))
            .transpose()?
    };
    ($s:ident, $f:ident, $prefix:expr, $field:ident, copy) => {
        $s.$field
    };
}

/// The mapping of an optional part whose slots begin with `$prefix`.
macro_rules! part {
    ($map:ident, $name:ident, $prefix:expr, { $($field:ident: $kind:ident),* $(,)? }) => {
        pub(super) fn $map<P, Q, E>(
            part: &Option<$name<P>>,
            f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
        ) -> Result<Option<$name<Q>>, E> {
            let Some(part) = part else {
                return Ok(None);
            };
            Ok(Some($name {
                $($field: field!(part, f, $prefix, $field, $kind),)*
            }))
        }
    };
}

/// What the blades stand on. The middle of its cylinder lies on the
/// placement of an axial or a ducted fan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FanHub<P = ParamId> {
    /// A cylinder.
    Plain { diameter: P, length: P },
    /// A cup over the motor, open to one side: `wall` thick round
    /// `inner_diameter` and at its floor, `depth` deep inside.
    Cup {
        inner_diameter: P,
        depth: P,
        wall: P,
        open: FanSide,
    },
    /// A cylinder with a nose in front of it.
    Spinner {
        diameter: P,
        length: P,
        nose_length: P,
        #[serde(default, skip_serializing_if = "is_elliptical")]
        nose: NoseShape,
    },
}

fn is_elliptical(nose: &NoseShape) -> bool {
    *nose == NoseShape::Elliptical
}

impl<P> FanHub<P> {
    pub(super) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<FanHub<Q>, E> {
        Ok(match self {
            Self::Plain { diameter, length } => FanHub::Plain {
                diameter: f("hub.diameter", diameter)?,
                length: f("hub.length", length)?,
            },
            Self::Cup {
                inner_diameter,
                depth,
                wall,
                open,
            } => FanHub::Cup {
                inner_diameter: f("hub.inner_diameter", inner_diameter)?,
                depth: f("hub.depth", depth)?,
                wall: f("hub.wall", wall)?,
                open: *open,
            },
            Self::Spinner {
                diameter,
                length,
                nose_length,
                nose,
            } => FanHub::Spinner {
                diameter: f("hub.diameter", diameter)?,
                length: f("hub.length", length)?,
                nose_length: f("hub.nose_length", nose_length)?,
                nose: *nose,
            },
        })
    }
}

/// The hole for the shaft through the hub.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ShaftBore<P = ParamId> {
    pub diameter: P,
    /// Of a D-shaped shaft: from its flat to the round side across.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub across_flat: Option<P>,
}
part!(map_bore, ShaftBore, "bore", { diameter: value, across_flat: option });

/// Holes for the motor's screws, evenly on a circle about the shaft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ScrewCircle<P = ParamId> {
    pub count: P,
    pub circle_diameter: P,
    pub diameter: P,
}
part!(map_screws, ScrewCircle, "screws", {
    count: value, circle_diameter: value, diameter: value,
});

/// A ring that joins the blades' tips. Its outside is the rotor's diameter.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TipRing<P = ParamId> {
    /// Along the shaft.
    pub width: P,
    /// Inward from the diameter.
    pub thickness: P,
}
part!(map_ring, TipRing, "ring", { width: value, thickness: value });

/// The square frame of an axial fan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FanFrame<P = ParamId> {
    /// The side of the square.
    pub size: P,
    /// Along the shaft.
    pub depth: P,
    /// How far the hub's cylinder begins behind the frame's front.
    pub inset: P,
    /// Between two neighboring screw holes; with `hole_diameter`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub hole_spacing: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub hole_diameter: Option<P>,
    /// Of the four corners.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<P>,
    /// Rounds the edge the air comes in over.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub inlet_radius: Option<P>,
}
part!(map_frame, FanFrame, "frame", {
    size: value, depth: value, inset: value, hole_spacing: option, hole_diameter: option,
    corner_radius: option, inlet_radius: option,
});

/// A disk for the motor and the struts that hold it in the frame.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MotorMount<P = ParamId> {
    pub diameter: P,
    /// Of the disk and the struts, along the shaft.
    pub thickness: P,
    pub struts: P,
    pub strut_width: P,
    /// How far each strut leans from the radius, the way the rotor turns.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub strut_angle: Option<P>,
    pub side: FanSide,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bore_diameter: Option<P>,
}
part!(map_mount, MotorMount, "mount", {
    diameter: value, thickness: value, struts: value, strut_width: value, strut_angle: option,
    side: copy, bore_diameter: option,
});

/// The round duct of a ducted fan.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FanDuct<P = ParamId> {
    pub wall: P,
    /// How far it reaches in front of the rotor's middle.
    pub front: P,
    /// Its whole length along the shaft.
    pub length: P,
    /// The round of the inlet's lip; longer than the wall is thick it turns
    /// outward. Left out: a sharp edge.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub lip_radius: Option<P>,
}
part!(map_duct, FanDuct, "duct", {
    wall: value, front: value, length: value, lip_radius: option,
});

/// The duct narrowing (or widening) to its outlet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FanNozzle<P = ParamId> {
    pub length: P,
    /// The outlet's area as a share of the area the blades sweep.
    pub area_ratio: P,
}
part!(map_nozzle, FanNozzle, "nozzle", { length: value, area_ratio: value });

/// The vanes behind the rotor and the motor's housing they hold.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FanStator<P = ParamId> {
    pub count: P,
    pub chord: P,
    pub thickness: P,
    /// Left out: flat vanes.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub camber_ratio: Option<P>,
    /// The vanes' angle to the shaft at the housing and at the duct, their
    /// front edges turned against the way the rotor turns.
    pub hub_angle: P,
    pub tip_angle: P,
    /// Between the hub's cylinder and the housing.
    pub gap: P,
    pub housing_diameter: P,
    pub housing_length: P,
    /// The cone behind it; left out: a flat end.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub tail_length: Option<P>,
    /// The room for the motor, open to the rotor; with `motor_length`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub motor_diameter: Option<P>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub motor_length: Option<P>,
}
part!(map_stator, FanStator, "stator", {
    count: value, chord: value, thickness: value, camber_ratio: option, hub_angle: value,
    tip_angle: value, gap: value, housing_diameter: value, housing_length: value,
    tail_length: option, motor_diameter: option, motor_length: option,
});

/// An opening for the motor's wires through the duct and the motor's
/// housing, midway between the first two vanes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WireGap<P = ParamId> {
    /// Across the shaft.
    pub width: P,
    /// Along it.
    pub length: P,
}
part!(map_wires, WireGap, "wires", { width: value, length: value });

/// A blower's wheel. Its outlet diameter is the fan's `diameter`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FanWheel<P = ParamId> {
    /// Where the blades begin.
    pub inlet_diameter: P,
    /// The blades' width along the shaft where they begin and at the
    /// diameter.
    pub inlet_width: P,
    pub outlet_width: P,
    /// Between a blade and the circle about the shaft: under 90 degrees the
    /// blade is curved backward, at 90 radial, over it forward.
    pub inlet_angle: P,
    pub outlet_angle: P,
    pub blade_thickness: P,
    pub back_plate: P,
    /// The thickness of the front shroud; left out: none.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub shroud: Option<P>,
    /// A shorter blade between every two, beginning at this share of the
    /// way out; left out: none.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub splitter_ratio: Option<P>,
}
part!(map_wheel, FanWheel, "wheel", {
    inlet_diameter: value, inlet_width: value, outlet_width: value, inlet_angle: value,
    outlet_angle: value, blade_thickness: value, back_plate: value, shroud: option,
    splitter_ratio: option,
});

/// A blower's spiral housing, whose front the lid closes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FanScroll<P = ParamId> {
    /// Between the wheel and the tongue, where the spiral begins.
    pub tongue_gap: P,
    /// How much farther out the spiral is after one turn.
    pub growth: P,
    /// Inside, along the shaft: of the whole housing, and so of the outlet.
    pub outlet_width: P,
    /// Inside, across the shaft, at the outlet's end.
    pub outlet_height: P,
    /// From the tongue to the outlet's end.
    pub outlet_length: P,
    /// The way the outlet blows, from the placement's x axis.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub outlet_angle: Option<P>,
    /// Of the spiral's wall, the back and the lid.
    pub wall: P,
    /// Between the wheel and the back.
    pub floor_gap: P,
    pub inlet_diameter: P,
    /// An inlet in the back as well.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub both_inlets: bool,
    /// A hole in the back for the motor or its shaft; not with
    /// `both_inlets`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub motor_hole_diameter: Option<P>,
}
part!(map_scroll, FanScroll, "scroll", {
    tongue_gap: value, growth: value, outlet_width: value, outlet_height: value,
    outlet_length: value, outlet_angle: option, wall: value, floor_gap: value,
    inlet_diameter: value, both_inlets: copy, motor_hole_diameter: option,
});

/// Ears round the spiral housing and its lid, each with a screw hole.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MountEars<P = ParamId> {
    pub count: P,
    pub hole_diameter: P,
}
part!(map_ears, MountEars, "ears", { count: value, hole_diameter: value });
