// SPDX-License-Identifier: MIT
//! The values of what a Wing Structure has beside its ribs and spars
//! ([`super::built`]) as the evaluated wing takes them (mitcad#7785).

use std::collections::BTreeMap;

use mitcad_model_base::segments::NamedSegment;
use mitcad_wing::controls::{ControlKind, ControlSpec, HingeSpec, MAX_HINGES};
use mitcad_wing::edges::{EdgeSection, EdgeSide, EdgeSpec, SpanPlace};
use mitcad_wing::joints::{JoinerForm, JointSpec, PinSpec};
use mitcad_wing::lightening::{HoleShape, LighteningSpec, bounds};
use mitcad_wing::skins::{ChordLimit, SkinSides, SkinSpec};
use mitcad_wing::{Boundary, Refusal, RibKey, VerticalReference};

use super::WingStructureDef;
use super::built::{
    ChordLimitDef, ControlDef, ControlKindDef, EdgeSectionDef, EdgeSideDef, EdgeStockDef,
    HingeHeight, HoleShapeDef, JoinerFormDef, JointDef, LighteningDef, SkinFormDef, SkinPartDef,
    SkinSidesDef, SpanPlaceDef,
};
use super::ids;
use super::settings::{above_zero, along, finite, not_negative, section, vertical_reference};
use crate::features::ProfileRef;
use crate::profile::ProfileRegion;

/// A smallest lightening opening that names none, mm.
const SMALLEST_OPENING: f64 = 3.0;
/// A nose's bevel and a control's travel where none is given, degrees.
const BEVEL: f64 = 30.0;
const TRAVEL: f64 = 20.0;

/// Gives the outline that a profile of a sketch has; an empty one where the
/// sketch is not asked for.
pub type Outlines<'a> = &'a mut dyn FnMut(&ProfileRef) -> Result<Vec<NamedSegment>, String>;

/// Lightening openings and the ribs that have them.
#[derive(Debug, Clone, PartialEq)]
pub struct Lightening {
    pub spec: LighteningSpec,
    /// The numbers of the rib groups; none: every one.
    pub groups: Vec<u32>,
    pub exclude: Vec<RibKey>,
}

/// The parts beside the ribs and the spars in the crate's terms.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Built {
    pub edges: Vec<EdgeSpec>,
    /// The sketched sections of edge stock, by its number.
    pub sections: BTreeMap<u32, Vec<NamedSegment>>,
    pub skins: Vec<SkinSpec>,
    pub lightening: Vec<Lightening>,
    pub joints: Vec<JointSpec>,
    pub controls: Vec<ControlSpec>,
}

/// The one closed outline of a profile, its faces named by the curves they
/// come from.
pub fn outline_of(regions: &[ProfileRegion]) -> Result<Vec<NamedSegment>, String> {
    let [region] = regions else {
        return Err(
            "a section or an opening drawn in a sketch is one closed profile: choose one"
                .to_owned(),
        );
    };
    let [outline] = region.loops.as_slice() else {
        return Err(
            "a section or an opening drawn in a sketch must have no holes in it".to_owned(),
        );
    };
    Ok(outline
        .segments
        .iter()
        .map(|segment| NamedSegment {
            name: segment
                .key
                .curve
                .entity()
                .map_or_else(|| "edge".to_owned(), |entity| format!("c{}", entity.0)),
            geometry: segment.geometry.clone(),
        })
        .collect())
}

impl Built {
    /// `panels`: the numbers of the structure's.
    pub fn new(
        def: &WingStructureDef<f64>,
        panels: &[u32],
        outlines: Outlines<'_>,
    ) -> Result<Self, Refusal> {
        let mut out = Self::default();
        for edge in &def.edges {
            let number = ids::part_number(&edge.id, 'e')?;
            let about = |why: String| Refusal::edge(why, number);
            if let EdgeSectionDef::Sketch { profile } = &edge.section {
                out.sections
                    .insert(number, outlines(profile).map_err(about)?);
            }
            let drawn = out.sections.get(&number).map(Vec::as_slice);
            out.edges
                .push(edge_spec(edge, number, panels, drawn).map_err(about)?);
        }
        for skin in &def.skins {
            let number = ids::part_number(&skin.id, 'k')?;
            let made = skin_spec(skin, number, panels);
            out.skins
                .push(made.map_err(|why| Refusal::part(why, 'k', number))?);
        }
        for one in &def.lightening {
            let number = ids::part_number(&one.id, 'l')?;
            let made =
                lightening(one, number, outlines).map_err(|why| Refusal::part(why, 'l', number))?;
            made.spec.check()?;
            out.lightening.push(made);
        }
        for joint in &def.joints {
            let number = ids::part_number(&joint.id, 'j')?;
            let made = joint_spec(joint, number, panels);
            out.joints
                .push(made.map_err(|why| Refusal::part(why, 'j', number))?);
        }
        for control in &def.controls {
            let number = ids::part_number(&control.id, 'c')?;
            let made = control_spec(control, number, panels);
            out.controls
                .push(made.map_err(|why| Refusal::part(why, 'c', number))?);
        }
        Ok(out)
    }
}

fn place(place: &SpanPlaceDef<f64>, name: &str, panels: &[u32]) -> Result<SpanPlace, String> {
    Ok(SpanPlace {
        panel: ids::panel_number(&place.panel, panels)?,
        at: along(place.at_distance, place.at_ratio, || {
            format!("an end of {name} lies outside its panel")
        })?,
    })
}

fn edge_spec(
    edge: &EdgeStockDef<f64>,
    number: u32,
    panels: &[u32],
    drawn: Option<&[NamedSegment]>,
) -> Result<EdgeSpec, String> {
    let name = ids::edge_name(edge);
    Ok(EdgeSpec {
        number,
        side: match edge.side {
            EdgeSideDef::Leading => EdgeSide::Leading,
            EdgeSideDef::Trailing => EdgeSide::Trailing,
        },
        section: match &edge.section {
            EdgeSectionDef::Fitted { width, end_width }
            | EdgeSectionDef::Triangular { width, end_width } => EdgeSection::Fitted {
                width: *width,
                end_width: end_width.unwrap_or(*width),
            },
            EdgeSectionDef::Rectangle { width, height } => EdgeSection::Rectangle {
                width: *width,
                height: *height,
            },
            EdgeSectionDef::Round { diameter } => EdgeSection::Round {
                diameter: *diameter,
            },
            EdgeSectionDef::Sketch { .. } => sketched(drawn.unwrap_or_default())?,
        },
        start: place(&edge.start, name, panels)?,
        end: place(&edge.end, name, panels)?,
        clearance: edge.clearance.unwrap_or(0.0),
        machining_allowance: edge.machining_allowance.unwrap_or(0.0),
    })
}

/// The box round a section drawn from the nose or the tail into the wing.
fn sketched(drawn: &[NamedSegment]) -> Result<EdgeSection, String> {
    if drawn.is_empty() {
        // Not asked for: what stands for it is no size of anything.
        return Ok(EdgeSection::Sketch {
            depth: 1.0,
            low: -0.5,
            high: 0.5,
        });
    }
    let [low, high] = bounds(drawn);
    if high[0] <= 0.0 {
        return Err(
            "the sketched section of edge stock lies outside the wing: draw it on the side of \
             the sketch's origin where x is positive"
                .to_owned(),
        );
    }
    Ok(EdgeSection::Sketch {
        depth: high[0],
        low: low[1],
        high: high[1],
    })
}

fn limit(limit: Option<&ChordLimitDef<f64>>, whole: f64) -> Result<ChordLimit, String> {
    let Some(limit) = limit else {
        return Ok(ChordLimit::Ratio(whole));
    };
    Ok(match (limit.ratio, limit.distance, &limit.spar) {
        (Some(ratio), ..) => ChordLimit::Ratio(ratio),
        (_, Some(distance), _) => ChordLimit::Distance(distance),
        (_, _, Some(spar)) => ChordLimit::Spar(ids::spar_number(spar)?),
        (None, None, None) => ChordLimit::Ratio(whole),
    })
}

fn skin_spec(skin: &SkinPartDef<f64>, number: u32, panels: &[u32]) -> Result<SkinSpec, String> {
    let thickness = skin.thickness;
    Ok(SkinSpec {
        number,
        sides: match skin.sides {
            SkinSidesDef::Both => SkinSides::Both,
            SkinSidesDef::Upper => SkinSides::Upper,
            SkinSidesDef::Lower => SkinSides::Lower,
        },
        panels: skin
            .panels
            .iter()
            .map(|id| ids::panel_number(id, panels))
            .collect::<Result<_, _>>()?,
        start: limit(skin.start.as_ref(), 0.0)?,
        end: limit(skin.end.as_ref(), 1.0)?,
        upper: thickness,
        lower: skin.lower_thickness.unwrap_or(thickness),
        shell: (skin.form == SkinFormDef::Shell).then(|| {
            [
                skin.root_wall.unwrap_or(thickness),
                skin.tip_wall.unwrap_or(thickness),
            ]
        }),
    })
}

fn lightening(
    one: &LighteningDef<f64>,
    number: u32,
    outlines: Outlines<'_>,
) -> Result<Lightening, String> {
    let shape = match &one.shape {
        HoleShapeDef::Round => HoleShape::Round,
        HoleShapeDef::Ellipse => HoleShape::Ellipse,
        HoleShapeDef::RoundedRectangle { corner_radius } => HoleShape::RoundedRectangle {
            corner_radius: *corner_radius,
        },
        HoleShapeDef::Outline { corner_radius } => HoleShape::Outline {
            corner_radius: *corner_radius,
        },
        HoleShapeDef::Sketch { profile } => {
            let drawn = outlines(profile)?;
            if drawn.is_empty() {
                HoleShape::Round
            } else {
                HoleShape::Sketch(drawn)
            }
        }
    };
    Ok(Lightening {
        spec: LighteningSpec {
            number,
            shape,
            chord: [
                one.chord_start_ratio.unwrap_or(0.0),
                one.chord_end_ratio.unwrap_or(1.0),
            ],
            kept: one
                .kept
                .iter()
                .map(|kept| [kept.start_ratio, kept.end_ratio])
                .collect(),
            edge: one.edge_width,
            web: one.web_width,
            largest: [one.maximum_width, one.maximum_height],
            smallest: one.minimum_size.unwrap_or(SMALLEST_OPENING),
        },
        groups: one
            .ribs
            .iter()
            .map(|id| ids::group_number(id))
            .collect::<Result<_, _>>()?,
        exclude: one
            .exclude
            .iter()
            .map(|rib| ids::rib_key(rib))
            .collect::<Result<_, _>>()?,
    })
}

fn joint_spec(joint: &JointDef<f64>, number: u32, panels: &[u32]) -> Result<JointSpec, String> {
    let name = ids::joint_name(joint);
    let outside = || format!("{name} or one of its pins lies outside the chord");
    let vertical = joint.vertical.as_ref();
    Ok(JointSpec {
        number,
        at: if joint.at == "root" {
            Boundary::Root
        } else {
            Boundary::Panel(ids::panel_number(&joint.at, panels)?)
        },
        form: match joint.form {
            JoinerFormDef::Straight => JoinerForm::Straight,
            JoinerFormDef::Angled => JoinerForm::Angled,
        },
        section: section(&joint.section, name)?,
        chord: along(joint.chord_distance, joint.chord_ratio, outside)?,
        reference: vertical_reference(
            vertical
                .map(|vertical| vertical.reference)
                .unwrap_or_default(),
        ),
        offset: finite(vertical.and_then(|vertical| vertical.offset), || {
            format!("the vertical offset of {name} is not a finite distance")
        })?,
        depth: [joint.inner_depth, joint.outer_depth],
        least_depth: joint
            .minimum_depth
            .map(|depth| {
                not_negative(Some(depth), 0.0, || {
                    format!("the least depth of {name} must not be negative")
                })
            })
            .transpose()?,
        clearance: joint.clearance.unwrap_or(0.0),
        sleeve: joint.sleeve_wall,
        pins: joint
            .pins
            .iter()
            .map(|pin| {
                Ok::<_, String>(PinSpec {
                    chord: along(pin.chord_distance, pin.chord_ratio, outside)?,
                    diameter: pin.diameter,
                    depth: pin.depth,
                    clearance: pin.clearance.unwrap_or(0.0),
                })
            })
            .collect::<Result<_, _>>()?,
    })
}

fn control_spec(
    control: &ControlDef<f64>,
    number: u32,
    panels: &[u32],
) -> Result<ControlSpec, String> {
    let name = ids::control_name(control);
    let hinges = control
        .hinges
        .as_ref()
        .map(|own| {
            let whole = own.count.round();
            let most = f64::from(MAX_HINGES);
            if !((own.count - whole).abs() <= 1e-9 && (1.0..=most).contains(&whole)) {
                return Err(mitcad_model_base::internal::parameters::count_error(
                    format!("the hinges of {name} must be a whole number from 1 to {MAX_HINGES}"),
                    own.count,
                ));
            }
            Ok(HingeSpec {
                count: whole as u32,
                width: above_zero(own.width, || {
                    format!("the sizes of the hinges of {name} must be greater than zero")
                })?,
                leaf: own.leaf,
                thickness: own.thickness,
                pin_diameter: own.pin_diameter,
                clearance: own.clearance.unwrap_or(0.0),
            })
        })
        .transpose()?;
    let travel = TRAVEL.to_radians();
    Ok(ControlSpec {
        number,
        kind: match control.kind {
            ControlKindDef::Aileron => ControlKind::Aileron,
            ControlKindDef::Flap => ControlKind::Flap,
        },
        start: place(&control.start, name, panels)?,
        end: place(&control.end, name, panels)?,
        hinge: [
            control.hinge_ratio,
            control.hinge_end_ratio.unwrap_or(control.hinge_ratio),
        ],
        height: match control.height {
            HingeHeight::Upper => VerticalReference::Upper,
            HingeHeight::Middle => VerticalReference::Middle,
            HingeHeight::Lower => VerticalReference::Lower,
        },
        gap: control.gap,
        end_clearance: control.end_clearance.unwrap_or(0.0),
        bevel: control.bevel_angle.unwrap_or(BEVEL.to_radians()),
        neutral: control.neutral_angle.unwrap_or(0.0),
        travel: [
            control.up_angle.unwrap_or(travel),
            control.down_angle.unwrap_or(travel),
        ],
        hinges,
    })
}
