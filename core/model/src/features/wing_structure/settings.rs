// SPDX-License-Identifier: MIT
//! A Wing Structure's values as what the evaluated wing takes
//! (`mitcad_wing::spec`), each checked by itself (mitcad#7196). What takes
//! the wing's shape to tell is checked by `mitcad_wing`.

use std::f64::consts::FRAC_PI_2;

use mitcad_wing::lightening::LighteningSpec;
use mitcad_wing::spars::Allowances;
use mitcad_wing::{
    Along, Cutout, CutoutKind, Distribution, ExtraRib, Orientation, Refusal, RibGroup, RibKey,
    RibMode, RibRef, RibShape, Side, SparEnd, SparPath, SparSection, SparSpec, VerticalReference,
};

use super::WingStructureDef;
use super::built_settings::{Built, Outlines};
use super::ids;
use super::parts::{
    CutoutOverride, CutoutType, RibDistribution, RibGroupDef, RibModeDef, RibOrientation,
    RibOverrideDef, SkinAllowance, SparDef, SparEndDef, SparPathDef, SparSectionDef, VerticalFrom,
};
use crate::features::path::CurvePath;

/// Kept between an opening and an edge by a structure that names nothing
/// else, mm.
pub const MINIMUM_MATERIAL: f64 = 2.0;

/// The most ribs a stretch can have by a count: more have no body number.
const MOST_RIBS: f64 = 401.0;

/// The structure in the crate's terms.
#[derive(Debug, Clone, PartialEq)]
pub struct Settings {
    /// The numbers of its panels, from the root.
    pub panels: Vec<u32>,
    pub groups: Vec<RibGroup>,
    pub overrides: Vec<Override>,
    pub spars: Vec<SparSpec>,
    /// The structure's own, for the members.
    pub skin: Allowances,
    pub minimum_material: f64,
    /// Edge stock, skins, openings, joints and control surfaces.
    pub built: Built,
}

/// One rib's own values.
#[derive(Debug, Clone, PartialEq)]
pub struct Override {
    /// Which rib, and where it was in its stretch.
    pub rib: RibRef,
    def: RibOverrideDef<f64>,
}

/// Gives the points of the custom path of the spar with a number, in the
/// wing's coordinates.
pub type PathPoints<'a> = &'a mut dyn FnMut(u32, &CurvePath) -> Result<Vec<[f64; 3]>, String>;

impl Settings {
    /// `source`: the numbers of the source's panels.
    pub fn new(
        def: &WingStructureDef<f64>,
        source: &[u32],
        points: PathPoints<'_>,
        outlines: Outlines<'_>,
    ) -> Result<Self, Refusal> {
        ids::check(def, source)?;
        let panels = ids::chosen_panels(def, source)?;
        let skin = def.skin.as_ref();
        let groups = def
            .ribs
            .iter()
            .map(|group| {
                let number = ids::group_number(&group.id)?;
                rib_group(group, number, skin, &panels).map_err(|why| Refusal::group(why, number))
            })
            .collect::<Result<Vec<_>, Refusal>>()?;
        let overrides = def
            .overrides
            .iter()
            .map(|one| {
                let one = Override {
                    rib: ids::overridden(one)?,
                    def: one.clone(),
                };
                let refused = |why: String| Refusal::rib(why, one.rib.key);
                // Each value by itself: which rib it is laid over is only
                // known on the wing.
                if let Some(group) = groups
                    .iter()
                    .find(|group| group.number == one.rib.key.group)
                {
                    one.shape(&group.shape).map_err(refused)?;
                }
                for cutout in &one.def.cutouts {
                    clearance(cutout.clearance, ids::SPAR).map_err(refused)?;
                }
                Ok::<_, Refusal>(one)
            })
            .collect::<Result<_, _>>()?;
        for one in &def.overrides {
            let refused = |why: String| match ids::overridden(one) {
                Ok(rib) => Refusal::rib(why, rib.key),
                Err(_) => why.into(),
            };
            for own in &one.lightening {
                let sizes = [
                    own.edge_width,
                    own.web_width,
                    own.maximum_width,
                    own.maximum_height,
                ];
                for size in sizes.into_iter().flatten() {
                    above_zero(size, || {
                        "a rib's own limits for its lightening openings must be greater than zero"
                            .to_owned()
                    })
                    .map_err(refused)?;
                }
            }
        }
        let mut spars = Vec::with_capacity(def.spars.len());
        for spar in &def.spars {
            let number = ids::spar_number(&spar.id)?;
            let made = spar_spec(spar, number, &panels, points);
            spars.push(made.map_err(|why| Refusal::spar(why, number))?);
        }
        Ok(Self {
            built: Built::new(def, &panels, outlines)?,
            panels,
            groups,
            overrides,
            spars,
            skin: Allowances {
                upper: allowance(None, skin.and_then(|skin| skin.upper_allowance))?,
                lower: allowance(None, skin.and_then(|skin| skin.lower_allowance))?,
            },
            minimum_material: not_negative(def.minimum_material, MINIMUM_MATERIAL, || {
                "the material kept around openings must not be negative".to_owned()
            })?,
        })
    }

    /// The cutout of the spar `number` in a rib with these overrides, the
    /// last laid over the others.
    pub fn cutout(&self, number: u32, overrides: &[&Override]) -> Cutout {
        let mut cutout = self.spars.iter().find(|spar| spar.number == number).map_or(
            Cutout {
                kind: CutoutKind::None,
                clearance: 0.0,
            },
            |spar| spar.cutout,
        );
        for own in overrides.iter().filter_map(|one| one.cutout(number)) {
            if let Some(kind) = own.kind {
                cutout.kind = cutout_kind(kind);
            }
            if let Some(clearance) = own.clearance {
                cutout.clearance = clearance;
            }
        }
        cutout
    }

    /// The lightening openings of the rib `key` with these overrides.
    pub fn lightening(&self, key: &RibKey, overrides: &[&Override]) -> Vec<LighteningSpec> {
        self.built
            .lightening
            .iter()
            .filter(|one| one.groups.is_empty() || one.groups.contains(&key.group))
            .filter(|one| !one.exclude.iter().any(|left_out| left_out.covers(key)))
            .map(|one| {
                let mut spec = one.spec.clone();
                let own = overrides
                    .iter()
                    .flat_map(|over| &over.def.lightening)
                    .filter(|own| ids::part_number(&own.lightening, 'l') == Ok(spec.number));
                for own in own {
                    spec.edge = own.edge_width.unwrap_or(spec.edge);
                    spec.web = own.web_width.unwrap_or(spec.web);
                    spec.largest[0] = own.maximum_width.or(spec.largest[0]);
                    spec.largest[1] = own.maximum_height.or(spec.largest[1]);
                }
                spec
            })
            .collect()
    }
}

impl Override {
    /// The group's shape with this one's values laid over it, checked.
    pub fn shape(&self, group: &RibShape) -> Result<RibShape, String> {
        let own = &self.def;
        checked(
            RibShape {
                thickness: own.thickness.unwrap_or(group.thickness),
                mode: own.mode.map_or(group.mode, mode),
                orientation: match &own.orientation {
                    Some(own) => orientation(own)?,
                    None => group.orientation,
                },
                chord_start_ratio: own.chord_start_ratio.unwrap_or(group.chord_start_ratio),
                chord_end_ratio: own.chord_end_ratio.unwrap_or(group.chord_end_ratio),
                leading_edge_setback: own
                    .leading_edge_setback
                    .unwrap_or(group.leading_edge_setback),
                trailing_edge_setback: own
                    .trailing_edge_setback
                    .unwrap_or(group.trailing_edge_setback),
                upper_allowance: allowance(own.upper_allowance, Some(group.upper_allowance))?,
                lower_allowance: allowance(own.lower_allowance, Some(group.lower_allowance))?,
                clearance: own.clearance.unwrap_or(group.clearance),
            },
            "a rib with values of its own",
        )
    }

    pub fn material(&self) -> Option<&str> {
        self.def.material.as_deref()
    }

    /// The numbers of the spars whose openings it changes.
    pub fn cut_spars(&self) -> impl Iterator<Item = u32> + '_ {
        self.def
            .cutouts
            .iter()
            .filter_map(|cutout| ids::spar_number(&cutout.spar).ok())
    }

    fn cutout(&self, number: u32) -> Option<&CutoutOverride<f64>> {
        self.def
            .cutouts
            .iter()
            .find(|cutout| ids::spar_number(&cutout.spar) == Ok(number))
    }
}

pub(super) fn above_zero(value: f64, message: impl FnOnce() -> String) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(message())
    }
}

pub(super) fn not_negative(
    value: Option<f64>,
    default: f64,
    message: impl FnOnce() -> String,
) -> Result<f64, String> {
    let value = value.unwrap_or(default);
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(message())
    }
}

pub(super) fn finite(value: Option<f64>, message: impl FnOnce() -> String) -> Result<f64, String> {
    let value = value.unwrap_or(0.0);
    if value.is_finite() {
        Ok(value)
    } else {
        Err(message())
    }
}

/// An allowance of a group or an override, else the one it stands for.
fn allowance(own: Option<f64>, other: Option<f64>) -> Result<f64, String> {
    not_negative(own.or(other), 0.0, || {
        "the room kept for the skin must not be negative".to_owned()
    })
}

/// A place given by a distance or by a ratio, one of them ([`ids::check`]).
pub(super) fn along(
    distance: Option<f64>,
    ratio: Option<f64>,
    message: impl FnOnce() -> String,
) -> Result<Along, String> {
    match (distance, ratio) {
        (Some(distance), _) if distance.is_finite() && distance >= 0.0 => {
            Ok(Along::Distance(distance))
        }
        (None, Some(ratio)) if (0.0..=1.0).contains(&ratio) => Ok(Along::Ratio(ratio)),
        _ => Err(message()),
    }
}

fn orientation(value: &RibOrientation<f64>) -> Result<Orientation, String> {
    Ok(match value {
        RibOrientation::Root => Orientation::Root,
        RibOrientation::Span => Orientation::Span,
        RibOrientation::Spar { spar } => Orientation::Spar(ids::spar_number(spar)?),
        RibOrientation::Angle { angle } => {
            if !(angle.is_finite() && angle.abs() < FRAC_PI_2) {
                return Err(
                    "the angle of the ribs must be less than 90 degrees either way".to_owned(),
                );
            }
            Orientation::Angle(*angle)
        }
    })
}

fn mode(value: RibModeDef) -> RibMode {
    match value {
        RibModeDef::Flat => RibMode::Flat,
        RibModeDef::Conforming => RibMode::Conforming,
    }
}

/// A shape whose every value is one a rib can have; `name`: the group's.
fn checked(shape: RibShape, name: &str) -> Result<RibShape, String> {
    above_zero(shape.thickness, || {
        format!("the thickness of {name} must be greater than zero")
    })?;
    let chord = 0.0..=1.0;
    if !chord.contains(&shape.chord_start_ratio) || !chord.contains(&shape.chord_end_ratio) {
        return Err(format!(
            "the part of the chord that {name} has lies on the chord, from 0 % at the leading \
             edge to 100 % at the trailing edge"
        ));
    }
    if shape.chord_start_ratio >= shape.chord_end_ratio {
        return Err(format!(
            "the part of the chord that {name} has must end behind its start"
        ));
    }
    for setback in [shape.leading_edge_setback, shape.trailing_edge_setback] {
        not_negative(Some(setback), 0.0, || {
            format!("the setbacks of {name} must not be negative")
        })?;
    }
    not_negative(Some(shape.clearance), 0.0, || {
        format!("the clearance of {name} must not be negative")
    })?;
    Ok(shape)
}

fn distribution(value: &RibDistribution<f64>, name: &str) -> Result<Distribution, String> {
    let spacing = |value: f64| {
        above_zero(value, || {
            format!("the spacing of {name} must be greater than zero")
        })
    };
    Ok(match value {
        RibDistribution::Count { count } => {
            let whole = count.round();
            if !((count - whole).abs() <= 1e-9 && (2.0..=MOST_RIBS).contains(&whole)) {
                return Err(mitcad_model_base::internal::parameters::count_error(
                    format!(
                        "the count of {name} must be a whole number from 2 to {MOST_RIBS}: the \
                         ribs at both ends are counted"
                    ),
                    *count,
                ));
            }
            Distribution::Count(whole as u32)
        }
        RibDistribution::Spacing { spacing: value } => Distribution::Spacing(spacing(*value)?),
        RibDistribution::MaxSpacing { spacing: value } => {
            Distribution::MaxSpacing(spacing(*value)?)
        }
        RibDistribution::Positions { positions } => Distribution::Positions(
            positions
                .iter()
                .map(|position| {
                    let at = along(position.distance, position.ratio, || {
                        format!("a position of {name} lies before or past its panels")
                    })?;
                    Ok::<_, String>((ids::extra_number(&position.id)?, at))
                })
                .collect::<Result<_, _>>()?,
        ),
    })
}

fn rib_group(
    group: &RibGroupDef<f64>,
    number: u32,
    skin: Option<&SkinAllowance<f64>>,
    panels: &[u32],
) -> Result<RibGroup, String> {
    let name = ids::group_name(group);
    let own = ids::group_panels(group, panels)?;
    let offset = |value: Option<f64>| {
        not_negative(value, 0.0, || {
            format!("the start and end offsets of {name} must not be negative")
        })
    };
    let shape = RibShape {
        thickness: group.thickness,
        mode: mode(group.mode),
        orientation: orientation(&group.orientation)?,
        chord_start_ratio: group.chord_start_ratio.unwrap_or(0.0),
        chord_end_ratio: group.chord_end_ratio.unwrap_or(1.0),
        leading_edge_setback: group.leading_edge_setback.unwrap_or(0.0),
        trailing_edge_setback: group.trailing_edge_setback.unwrap_or(0.0),
        upper_allowance: allowance(
            group.upper_allowance,
            skin.and_then(|skin| skin.upper_allowance),
        )?,
        lower_allowance: allowance(
            group.lower_allowance,
            skin.and_then(|skin| skin.lower_allowance),
        )?,
        clearance: group.clearance.unwrap_or(0.0),
    };
    let doubled = group
        .doubled
        .iter()
        .map(|end| ids::boundary(end, &own))
        .collect::<Result<_, _>>()?;
    let exclude = group
        .exclude
        .iter()
        .map(|one| ids::excluded(one, number))
        .collect::<Result<_, _>>()?;
    let extra = group
        .extra
        .iter()
        .map(|extra| {
            Ok::<_, String>(ExtraRib {
                number: ids::extra_number(&extra.id)?,
                panel: ids::panel_number(&extra.panel, &own)?,
                at: along(extra.distance, extra.ratio, || {
                    format!("an extra rib of {name} lies before or past its panel")
                })?,
            })
        })
        .collect::<Result<_, _>>()?;
    Ok(RibGroup {
        number,
        panels: own,
        distribution: distribution(&group.distribution, name)?,
        root_rib: group.root_rib,
        tip_rib: group.tip_rib,
        boundary_ribs: group.boundary_ribs,
        doubled,
        double_gap: not_negative(group.double_gap, 0.0, || {
            format!("the gap between the doubled ribs of {name} must not be negative")
        })?,
        start_offset: offset(group.start_offset)?,
        end_offset: offset(group.end_offset)?,
        exclude,
        extra,
        shape: checked(shape, name)?,
    })
}

fn cutout_kind(value: CutoutType) -> CutoutKind {
    match value {
        CutoutType::Hole => CutoutKind::Hole,
        CutoutType::SlotAbove => CutoutKind::SlotAbove,
        CutoutType::SlotBelow => CutoutKind::SlotBelow,
        CutoutType::RecessUpper => CutoutKind::RecessUpper,
        CutoutType::RecessLower => CutoutKind::RecessLower,
        CutoutType::None => CutoutKind::None,
    }
}

/// An opening's clearance around the spar `name`.
fn clearance(value: Option<f64>, name: &str) -> Result<f64, String> {
    not_negative(value, 0.0, || {
        format!("the clearance around {name} must not be negative")
    })
}

pub(super) fn vertical_reference(value: VerticalFrom) -> VerticalReference {
    match value {
        VerticalFrom::Chord => VerticalReference::Chord,
        VerticalFrom::Camber => VerticalReference::Camber,
        VerticalFrom::Middle => VerticalReference::Middle,
        VerticalFrom::Upper => VerticalReference::Upper,
        VerticalFrom::Lower => VerticalReference::Lower,
    }
}

pub(super) fn section(value: &SparSectionDef<f64>, name: &str) -> Result<SparSection, String> {
    let size = |value: f64| {
        above_zero(value, || {
            format!("the sizes of the section of {name} must be greater than zero")
        })
    };
    // Twice the wall must leave an inside.
    let fits = |wall: f64, side: f64| {
        if 2.0 * wall < side {
            Ok(wall)
        } else {
            Err(format!(
                "the wall of {name} does not fit its tube: it must be less than half the tube's \
                 size"
            ))
        }
    };
    let margin = |value: Option<f64>| {
        not_negative(value, 0.0, || {
            format!("the margins of {name} must not be negative")
        })
    };
    Ok(match value {
        SparSectionDef::Rod { diameter } => SparSection::Rod {
            diameter: size(*diameter)?,
        },
        SparSectionDef::Tube { diameter, wall } => SparSection::Tube {
            diameter: size(*diameter)?,
            wall: fits(size(*wall)?, *diameter)?,
        },
        SparSectionDef::Rectangle { width, height } => SparSection::Rectangle {
            width: size(*width)?,
            height: size(*height)?,
        },
        SparSectionDef::SquareTube { width, wall } => SparSection::RectangularTube {
            width: size(*width)?,
            height: *width,
            wall: fits(size(*wall)?, *width)?,
        },
        SparSectionDef::RectangularTube {
            width,
            height,
            wall,
        } => SparSection::RectangularTube {
            width: size(*width)?,
            height: size(*height)?,
            wall: fits(size(*wall)?, width.min(*height))?,
        },
        SparSectionDef::UpperCap { width, thickness } => SparSection::Cap {
            side: Side::Upper,
            width: size(*width)?,
            thickness: size(*thickness)?,
        },
        SparSectionDef::LowerCap { width, thickness } => SparSection::Cap {
            side: Side::Lower,
            width: size(*width)?,
            thickness: size(*thickness)?,
        },
        SparSectionDef::Web {
            thickness,
            lower_margin,
            upper_margin,
        } => SparSection::Web {
            thickness: size(*thickness)?,
            lower_margin: margin(*lower_margin)?,
            upper_margin: margin(*upper_margin)?,
        },
    })
}

fn spar_end(end: &SparEndDef<f64>, name: &str, panels: &[u32]) -> Result<SparEnd, String> {
    Ok(SparEnd {
        panel: ids::panel_number(&end.panel, panels)?,
        at: along(end.at_distance, end.at_ratio, || {
            format!("an end of {name} lies outside its panel")
        })?,
        chord: along(end.chord_distance, end.chord_ratio, || {
            format!("an end of {name} lies outside the chord")
        })?,
    })
}

fn spar_spec(
    spar: &SparDef<f64>,
    number: u32,
    panels: &[u32],
    points: PathPoints<'_>,
) -> Result<SparSpec, String> {
    let name = ids::spar_name(spar);
    let vertical = spar.vertical.as_ref();
    Ok(SparSpec {
        number,
        section: section(&spar.section, name)?,
        start: spar_end(&spar.start, name, panels)?,
        end: spar_end(&spar.end, name, panels)?,
        reference: vertical_reference(
            vertical
                .map(|vertical| vertical.reference)
                .unwrap_or_default(),
        ),
        offset: finite(vertical.and_then(|vertical| vertical.offset), || {
            format!("the vertical offset of {name} is not a finite distance")
        })?,
        rotation: finite(spar.rotation_angle, || {
            format!("the rotation of {name} is not a finite angle")
        })?,
        path: match &spar.path {
            SparPathDef::Straight => SparPath::Straight,
            SparPathDef::PerPanel => SparPath::PerPanel,
            SparPathDef::Follow {
                follow_sweep,
                follow_dihedral,
                follow_twist,
            } => SparPath::Follow {
                sweep: *follow_sweep,
                dihedral: *follow_dihedral,
                twist: *follow_twist,
            },
            SparPathDef::Custom { curves } => SparPath::Custom(points(number, curves)?),
        },
        cutout: Cutout {
            kind: cutout_kind(spar.cutout.kind),
            clearance: clearance(spar.clearance, name)?,
        },
    })
}
