// SPDX-License-Identifier: MIT
//! Kerf Cuts (mitcad/Mitcad#964; reference/manufacturing.md "Kerf Cuts"): a row of
//! parallel kerfs cut into the side of a flat board that ends up inside a
//! bend, so that the board bends to a radius when the kerfs close. The
//! layout is blocklayer.com's kerf spacing calculator's ([`layout`]); the
//! board is not bent.
//!
//! The picks: the board (`body`), the planar `face` cut into, and its end
//! measured from: an end face at right angles to `face` (`from_face`) or a
//! straight edge of `face` (`from_edge`). The kerfs run parallel to that
//! end, across the whole face, or slanted from it by the kerf angle (given,
//! or a helix's), which winds the board into a helix of the `hand` chosen.
//! The board's thickness is measured along the face's normal at the board's
//! middle, or at the bend where the kerfs do not find the same there, its
//! length from the end along the face. The kerfs may run over windows and
//! notches cut right through the board: the wood is then measured in the
//! stretches of it beside them. Each
//! kerf's profile ([`profile`]) is extruded across the board, all in one
//! extrusion, and cut from it; the board keeps its id and its faces their
//! names. The layout is kept with the result
//! ([`KerfCutsOutput`], the `kerf_cuts` query).

pub use mitcad_model_leaves::features::kerf_cuts::layout;
pub mod profile;

use serde::{Deserialize, Serialize};

use mitcad_vec3::{add, cross, dot, scale, sub, unit};

use self::layout::{
    BendSpec, Closing, Extent, KerfTool, Layout, LayoutInput, MeasureTo, RadiusSide, Taper,
};
use self::profile::{KERF_CURVE_STRIDE, kerf_profile};
use super::base::apply_tool;
use super::bend_board::wood::shared;
use super::board_state::{BoardShape, StepKind, board_now};
use super::face_refs::{add_faces, check_faces, kernel_error};
use super::mapping::map_params;
use super::mortise_tenon::{extrude, outline_points, ways_through};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
};
use crate::datum::CurveGeometry;
use crate::ids::BodyUid;
use crate::kernel::{BooleanOp, BoundingBox, Kernel, KernelError};
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::topo::{EdgeName, FaceName, TopoName};
use crate::transform::Transform;

/// How far the kerfs reach past the face and past the board's sides, so
/// that they leave no sliver (mm).
pub const OVERSHOOT: f64 = 1.0;

/// Where the bend is on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KerfExtent {
    /// A stretch of a longer board, `distance` from its end.
    #[default]
    InLongerBoard,
    /// The whole board.
    EndToEnd,
}

/// Which values give the bend.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpecifyBy {
    #[default]
    RadiusAngle,
    Radius,
    Angle,
    WidthHeight,
    Width,
    Height,
    /// A helix by its radius, rise per turn and turns.
    HelixRise,
    /// A helix by its radius, gap between turns and turns.
    HelixGap,
    /// A helix by its radius, overall height and turns.
    HelixHeight,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KerfToolKind {
    /// A saw or a straight bit.
    #[default]
    Straight,
    /// A V-bit or a tapered bit with a flat tip.
    TaperedFlat,
    /// A tapered ball nose.
    TaperedBall,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaperBy {
    /// The included angle.
    #[default]
    Angle,
    /// The flute length at which the bit reaches its diameter.
    FluteLength,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KerfsClose {
    #[default]
    Touching,
    GlueGap,
}

/// The hand of the helix slanted kerfs wind; ignored for square kerfs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Hand {
    #[default]
    Right,
    Left,
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// Lengths in millimetres, angles in radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields, bound(deserialize = "P: Deserialize<'de>"))]
pub struct KerfCutsDef<P = ParamId> {
    pub body: BodyUid,
    /// The planar face cut into: inside the bend.
    pub face: FaceName,
    /// The board's end measured from: an end face …
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_face: Option<FaceName>,
    /// … or a straight edge of `face`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub from_edge: Option<EdgeName>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub extent: KerfExtent,
    #[serde(default, skip_serializing_if = "is_default")]
    pub measure_to: MeasureTo,
    /// From the end to the bend's start or middle (In Longer Board).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance: Option<P>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub specify_by: SpecifyBy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub radius: Option<P>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub radius_side: RadiusSide,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// The bend's chord.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub width: Option<P>,
    /// How high the bend rises over its chord.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub height: Option<P>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub tool: KerfToolKind,
    /// A saw's or straight bit's kerf.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kerf_width: Option<P>,
    /// The deepest a straight bit cuts, or a tapered bit's taper by
    /// `taper_by`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub flute_length: Option<P>,
    /// A flat tip's width (default 0, a sharp V) or a ball's radius.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip: Option<P>,
    /// A tapered bit's widest cutting diameter.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub diameter: Option<P>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub taper_by: TaperBy,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub included_angle: Option<P>,
    /// The wood left under the kerfs.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_thickness: Option<P>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub kerfs_close: KerfsClose,
    /// With `glue_gap`: how open the kerfs stay; none or 0, blocklayer's
    /// spacing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub glue_gap: Option<P>,
    /// The kerfs' slant from square across the board (Radius + Angle,
    /// Radius, Angle; Width and Height refuse one, the helix specs ignore it
    /// and derive theirs); none, 0.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kerf_angle: Option<P>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub hand: Hand,
    /// The helix's rise per turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rise: Option<P>,
    /// The gap between the helix's turns.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turn_gap: Option<P>,
    /// The helix's overall height.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub helix_height: Option<P>,
    /// The helix's turns (In Longer Board).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub turns: Option<P>,
    /// The tool the sizes were taken from (mitcad#7226): for the panel only.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutter: Option<super::CutterOrigin>,
}

impl<P> KerfCutsDef<P> {
    pub const TYPE: &'static str = "kerf_cuts";
    pub const BASE_NAME: &'static str = "KerfCuts";

    map_params! {
        KerfCutsDef {
            body: copy,
            face: clone,
            from_face: clone,
            from_edge: clone,
            extent: copy,
            measure_to: copy,
            distance: option,
            specify_by: copy,
            radius: option,
            radius_side: copy,
            angle: option,
            width: option,
            height: option,
            tool: copy,
            kerf_width: option,
            flute_length: option,
            tip: option,
            diameter: option,
            taper_by: copy,
            included_angle: option,
            min_thickness: option,
            kerfs_close: copy,
            glue_gap: option,
            kerf_angle: option,
            hand: copy,
            rise: option,
            turn_gap: option,
            helix_height: option,
            turns: option,
            cutter: clone,
        }
    }
}

/// What the evaluation found: the layout and the board it measured. The
/// `kerf_cuts` query reads it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct KerfCutsOutput {
    pub layout: Layout,
    pub thickness: f64,
    pub board_length: f64,
    /// The kerf frame: origin O' on the face at the From end, midway across the board;
    /// x square to the kerfs, in the face, into the board (u for square kerfs); y into it.
    pub frame: SketchFrame,
    /// How deep below the face the kerfs close about: the layout's depth d, or the
    /// thickness T for blocklayer's spacing (Glue Gap with no gap or 0).
    pub pivot_depth: f64,
    /// The face's width square to u: face_last − face_first.
    pub board_width: f64,
    /// The helix's hand (ignored for square kerfs).
    pub hand: Hand,
    /// Square across the board (as k runs) from its centre line: where the
    /// board starts and ends, past the face's width where the
    /// long edges are chamfered, rounded or rabbeted. A kerf's line is
    /// inside it over these divided by cos ψ, wherever along the board it is.
    pub sides: [f64; 2],
    /// Of each kerf, where it runs over wood ([`stretches`]), along it from
    /// the centre line: more than one stretch where a window lies under it.
    /// None for a kerf from a kernel that cannot tell.
    #[serde(skip)]
    pub wood: Vec<Vec<[f64; 2]>>,
}

/// How far two measurements of the board's thickness may differ and still
/// be one thickness (mm).
const ONE_THICKNESS: f64 = 0.01;

/// Where a bounding box starts and ends along `direction` from `origin`.
fn extent(bounds: &BoundingBox, origin: [f64; 3], direction: [f64; 3]) -> [f64; 2] {
    bounds
        .corners()
        .map(|corner| dot(sub(corner, origin), direction))
        .fold([f64::INFINITY, f64::NEG_INFINITY], |[first, last], t| {
            [first.min(t), last.max(t)]
        })
}

/// How deep under the face the wood beside a window is looked for (mm).
const UNDER_THE_FACE: f64 = 0.1;

/// How deep in the wood under a kerf, as a part of it from the kerf's bottom,
/// the wood along the kerf is looked for: not half way, where the floor of a
/// groove from the other side is likelier to lie, along which a line tells
/// nothing.
const UNDER_THE_KERF: f64 = 0.45;

/// How deep under the face the wood along the layout's kerfs is looked for.
pub(super) fn under_the_kerf(layout: &Layout, thickness: f64) -> f64 {
    layout.depth + UNDER_THE_KERF * (thickness - layout.depth)
}

/// How far either side of a kerf's middle there must be wood along it for it
/// to run over wood (mm). It may run along the wall of a notch, as where a
/// tray's corners are cut out to its folds. (A slanted kerf's ends come out
/// short by as much times its slant.)
const EITHER_SIDE: f64 = 0.01;

/// The stretches where a kerf runs over wood, along it (`along`) from its
/// crossing of the centre line `at`, with wood on both sides of it (square to
/// it: `beside`), within `half` of the centre line (the face's width: what
/// lies past it is not the board's face, as a helix's next turn). None from a
/// kernel that cannot tell.
pub(super) fn stretches<K: Kernel>(
    kernel: &K,
    board: &K::Shape,
    at: [f64; 3],
    (along, beside): ([f64; 3], [f64; 3]),
    half: f64,
) -> Result<Vec<[f64; 2]>, String> {
    let one = wood_on_line(
        kernel,
        board,
        add(at, scale(beside, -EITHER_SIDE)),
        along,
        half,
    )?;
    let other = wood_on_line(
        kernel,
        board,
        add(at, scale(beside, EITHER_SIDE)),
        along,
        half,
    )?;
    Ok(shared(&one, &other))
}

/// The stretches of wood along a line.
type Stretches = Vec<[f64; 2]>;

/// Where a line has wood of the board, along it from `at`, within `half` of
/// that each way.
fn wood_on_line<K: Kernel>(
    kernel: &K,
    board: &K::Shape,
    at: [f64; 3],
    along: [f64; 3],
    half: f64,
) -> Result<Vec<[f64; 2]>, String> {
    // From outside the board, but for wood that goes on past the face there.
    let before = -half - OVERSHOOT;
    let from = add(at, scale(along, before));
    let crossings = match ways_through(kernel, board, from, along) {
        Ok(crossings) => crossings,
        Err(KernelError::Unsupported(_)) => return Ok(Vec::new()),
        Err(error) => return Err(kernel_error(error)),
    };
    // The first crossing leaves the wood where the line starts in it.
    let mut start = match crossings.first() {
        Some((_, false)) => Some(before),
        _ => None,
    };
    let mut wood = Vec::new();
    for (length, enters) in crossings {
        let t = before + length;
        if enters {
            start = start.or(Some(t));
        } else if let Some(start) = start.take() {
            wood.push([start.max(-half), t.min(half)]);
        }
    }
    Ok(wood)
}

/// The definition's values, before the board is measured.
struct Values {
    extent: Extent,
    /// ψ for the specs that take it; the helix specs derive theirs.
    kerf_angle: f64,
    bend: BendSpec,
    tool: KerfTool,
    closing: Closing,
    min_thickness: f64,
}

type Value<'a> = &'a mut dyn FnMut(ParamId) -> Result<f64, String>;

/// What a value must be.
#[derive(Clone, Copy)]
enum Rule {
    Positive,
    NotNegative,
    /// A bend's sweep: more than 0°, at most a full turn.
    Sweep,
    /// A bit's included angle: from 0° to less than 180°.
    Included,
    /// The kerfs' slant: from 0° to less than 90°.
    Slant,
}

/// `number` as `rule` wants it, else why not ("the kerf cuts' radius must
/// be greater than zero, got -300").
fn checked(number: f64, what: &str, rule: Rule) -> Result<f64, String> {
    let fine = match rule {
        Rule::Positive => number > 0.0 && number.is_finite(),
        Rule::NotNegative => number >= 0.0 && number.is_finite(),
        Rule::Sweep => number > 0.0 && number <= std::f64::consts::TAU + 1e-9,
        Rule::Included => (0.0..std::f64::consts::PI).contains(&number),
        Rule::Slant => (0.0..std::f64::consts::FRAC_PI_2).contains(&number),
    };
    if fine {
        return Ok(number);
    }
    Err(match rule {
        Rule::Positive => format!("the kerf cuts' {what} must be greater than zero, got {number}"),
        Rule::NotNegative => format!("the kerf cuts' {what} must not be negative, got {number}"),
        Rule::Sweep => format!("the kerf cuts' {what} must be more than 0° and at most 360°"),
        Rule::Included => format!("the kerf cuts' {what} must be from 0° to less than 180°"),
        Rule::Slant => format!("the kerf cuts' {what} must be from 0° to less than 90°"),
    })
}

/// The slot's value as `rule` wants it; a slot left out is refused, as
/// "the kerf cuts need <a what>".
fn needed(slot: Option<ParamId>, what: &str, rule: Rule, value: Value<'_>) -> Result<f64, String> {
    match slot {
        Some(id) => checked(value(id)?, what, rule),
        None => Err(format!("the kerf cuts need a {what}")),
    }
}

/// The slot's value as `rule` wants it, if it has one.
fn optional(
    slot: Option<ParamId>,
    what: &str,
    rule: Rule,
    value: Value<'_>,
) -> Result<Option<f64>, String> {
    slot.map(|id| checked(value(id)?, what, rule)).transpose()
}

impl KerfCutsDef {
    fn values(&self, value: Value<'_>) -> Result<Values, String> {
        use Rule::{Included, NotNegative, Positive, Slant, Sweep};
        let helix = matches!(
            self.specify_by,
            SpecifyBy::HelixRise | SpecifyBy::HelixGap | SpecifyBy::HelixHeight
        );
        // Read first: slanted kerfs may sweep past a full turn.
        let kerf_angle = if helix {
            0.0
        } else {
            optional(self.kerf_angle, "kerf angle", Slant, value)?.unwrap_or(0.0)
        };
        let sweep = if kerf_angle > 0.0 { Positive } else { Sweep };
        let extent = match self.extent {
            KerfExtent::InLongerBoard => Extent::InLongerBoard {
                measure_to: self.measure_to,
                distance: needed(self.distance, "distance", NotNegative, value)?,
            },
            KerfExtent::EndToEnd => Extent::EndToEnd,
        };
        let bend = match self.specify_by {
            SpecifyBy::RadiusAngle => BendSpec::RadiusAngle {
                radius: needed(self.radius, "radius", Positive, value)?,
                angle: needed(self.angle, "angle", sweep, value)?,
            },
            SpecifyBy::Radius => BendSpec::Radius(needed(self.radius, "radius", Positive, value)?),
            SpecifyBy::Angle => BendSpec::Angle(needed(self.angle, "angle", sweep, value)?),
            SpecifyBy::WidthHeight => BendSpec::WidthHeight {
                width: needed(self.width, "width", Positive, value)?,
                height: needed(self.height, "height", Positive, value)?,
            },
            SpecifyBy::Width => BendSpec::Width(needed(self.width, "width", Positive, value)?),
            SpecifyBy::Height => BendSpec::Height(needed(self.height, "height", Positive, value)?),
            SpecifyBy::HelixRise => BendSpec::HelixRise {
                radius: needed(self.radius, "radius", Positive, value)?,
                rise: needed(self.rise, "rise", Positive, value)?,
                turns: self.turns(&extent, value)?,
            },
            SpecifyBy::HelixGap => BendSpec::HelixGap {
                radius: needed(self.radius, "radius", Positive, value)?,
                gap: needed(self.turn_gap, "turn gap", NotNegative, value)?,
                turns: self.turns(&extent, value)?,
            },
            SpecifyBy::HelixHeight => BendSpec::HelixHeight {
                radius: needed(self.radius, "radius", Positive, value)?,
                height: needed(self.helix_height, "helix height", Positive, value)?,
                turns: self.turns(&extent, value)?,
            },
        };
        let taper = |value: Value<'_>| -> Result<Taper, String> {
            Ok(match self.taper_by {
                TaperBy::Angle => Taper::IncludedAngle(needed(
                    self.included_angle,
                    "included angle",
                    Included,
                    value,
                )?),
                TaperBy::FluteLength => {
                    Taper::FluteLength(needed(self.flute_length, "flute length", Positive, value)?)
                }
            })
        };
        let tool = match self.tool {
            KerfToolKind::Straight => KerfTool::Straight {
                width: needed(self.kerf_width, "kerf width", Positive, value)?,
                flute_length: optional(self.flute_length, "flute length", Positive, value)?,
            },
            KerfToolKind::TaperedFlat => KerfTool::TaperedFlat {
                tip: optional(self.tip, "tip", NotNegative, value)?.unwrap_or(0.0),
                diameter: needed(self.diameter, "diameter", Positive, value)?,
                taper: taper(value)?,
            },
            KerfToolKind::TaperedBall => KerfTool::TaperedBall {
                radius: needed(self.tip, "tip (the ball's radius)", Positive, value)?,
                diameter: needed(self.diameter, "diameter", Positive, value)?,
                taper: taper(value)?,
            },
        };
        let closing = match self.kerfs_close {
            KerfsClose::Touching => Closing::Touching,
            KerfsClose::GlueGap => {
                Closing::GlueGap(optional(self.glue_gap, "glue gap", NotNegative, value)?)
            }
        };
        Ok(Values {
            extent,
            kerf_angle,
            bend,
            tool,
            closing,
            min_thickness: needed(self.min_thickness, "min thickness", Positive, value)?,
        })
    }

    /// A helix's turns In Longer Board; End to End the board's length gives
    /// them.
    fn turns(&self, extent: &Extent, value: Value<'_>) -> Result<Option<f64>, String> {
        match extent {
            Extent::InLongerBoard { .. } => match self.turns {
                Some(id) => checked(value(id)?, "turns", Rule::Positive).map(Some),
                None => Err("the kerf cuts need their turns".to_owned()),
            },
            Extent::EndToEnd => Ok(None),
        }
    }

    fn check_from(&self) -> Result<(), String> {
        match (&self.from_face, &self.from_edge) {
            (None, None) => {
                Err("no From selected: an end face or an end edge of the board".to_owned())
            }
            (Some(_), Some(_)) => Err("From takes an end face or an end edge, not both".to_owned()),
            _ => Ok(()),
        }
    }
}

impl FeatureInfo for KerfCutsDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        add_faces(
            &mut references,
            std::iter::once(&self.face).chain(&self.from_face),
        );
        if let Some(edge) = &self.from_edge {
            references.edges(std::slice::from_ref(edge));
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        check_faces(ctx, std::slice::from_ref(&self.face), "face to cut")?;
        self.check_from()?;
        if let Some(face) = &self.from_face {
            check_faces(ctx, std::slice::from_ref(face), "From face")?;
        }
        if let Some(edge) = &self.from_edge {
            ctx.edges(std::slice::from_ref(edge))?;
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        self.values(&mut |id| Ok(value(id))).map(|_| ())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body]).making_own_bodies()
    }

    fn stored(&self) -> bool {
        // Not stored: its layout is made again.
        false
    }
}

impl<K: Kernel> Evaluate<K> for KerfCutsDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let values = self.values(&mut |id| ctx.param(id))?;
        self.check_from()?;
        let shape = ctx.surface_body(self.body)?;
        let face = ctx.face_on(self.body, &shape, &self.face)?;
        let plane = ctx
            .kernel
            .face_plane(&shape, &face)
            .map_err(|_| "the face to cut must be planar".to_owned())?;
        let n = unit(plane.normal).ok_or("the face to cut has no normal")?;
        let outline = outline_points(
            &ctx.kernel
                .curves_of(&shape, &TopoName::Face(face.clone()))
                .map_err(kernel_error)?,
        );
        if outline.is_empty() {
            return Err("the face to cut has no edges".to_owned());
        }
        let centroid = scale(
            outline.iter().fold([0.0; 3], |sum, p| add(sum, *p)),
            1.0 / outline.len() as f64,
        );
        // The end: a point of it and the direction along the board.
        let (end, u) = if let Some(from) = &self.from_face {
            let from = ctx.face_on(self.body, &shape, from)?;
            let end = ctx
                .kernel
                .face_plane(&shape, &from)
                .map_err(|_| "From must be a planar end face of the board".to_owned())?;
            let m = unit(end.normal).ok_or("From has no normal")?;
            if dot(m, n).abs() > 1e-6 {
                return Err(
                    "From must be an end of the board, at right angles to the face".to_owned(),
                );
            }
            (end.origin, scale(m, -1.0))
        } else {
            let edge = self.from_edge.clone().expect("one From");
            let edge = ctx.require_edges(self.body, &shape, &[edge])?.remove(0);
            let not_on_face = || "From must be a straight edge of the face to cut".to_owned();
            let CurveGeometry::Line { start, end } = ctx
                .kernel
                .edge_geometry(&shape, &edge)
                .map_err(kernel_error)?
            else {
                return Err(not_on_face());
            };
            let e = unit(sub(end, start)).ok_or_else(not_on_face)?;
            if dot(e, n).abs() > 1e-6 || dot(sub(start, plane.origin), n).abs() > 1e-6 {
                return Err(not_on_face());
            }
            let u = cross(n, e);
            let u = if dot(sub(centroid, start), u) < 0.0 {
                scale(u, -1.0)
            } else {
                u
            };
            (start, u)
        };
        // The frame's origin: the end, on the face.
        let origin = sub(end, scale(n, dot(sub(end, plane.origin), n)));
        let along: Vec<f64> = outline.iter().map(|p| dot(sub(*p, origin), u)).collect();
        let near = along.iter().copied().fold(f64::INFINITY, f64::min);
        let board_length = along.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        if near.abs() > 0.01 {
            return Err("From must be an end of the board".to_owned());
        }
        // The board's axes: along it (u), into it from the face, across it.
        let into = scale(n, -1.0);
        let across = unit(cross(u, into)).ok_or("the board has no width")?;
        let sides: Vec<f64> = outline
            .iter()
            .map(|p| dot(sub(*p, origin), across))
            .collect();
        let face_first = sides.iter().copied().fold(f64::INFINITY, f64::min);
        let face_last = sides.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let board_width = face_last - face_first;
        // O': on the face at the From end, midway across the board.
        let centre = add(origin, scale(across, 0.5 * (face_first + face_last)));
        // On a board that is bent now (not on one flattened again), the
        // thicknesses the Kerf Cuts of its Bend Boards measured.
        let steps = ctx.board_steps(self.body);
        let bent = board_now(&steps).shape == Some(BoardShape::Bent);
        let mut before_bending = Vec::new();
        if bent {
            for step in &steps {
                if let StepKind::Bend(bend_board) = &step.kind {
                    for bend in &bend_board.bends {
                        before_bending.push(ctx.kerf_cuts_output(bend.kerf_cuts)?.thickness);
                    }
                }
            }
        }
        // Where a line into the board from a point of the face, from just
        // outside it, leaves the wood; None where it meets none at all, over
        // a cut right through the board.
        let ends = |kernel: &K, point: [f64; 3]| -> Result<Option<Vec<f64>>, String> {
            let crossings = ways_through(kernel, &shape, add(point, scale(n, OVERSHOOT)), into)
                .map_err(kernel_error)?;
            Ok((!crossings.is_empty()).then(|| {
                crossings
                    .iter()
                    .filter(|(_, enters)| !enters)
                    .map(|(length, _)| length - OVERSHOOT)
                    .filter(|thickness| *thickness > 0.0)
                    .collect()
            }))
        };
        // The board's thickness there: the last way out (a hollow board's far
        // wall), but on a bent board, where another leg can lie past it, the
        // way out at the thickness it had before, else the first.
        let thickness_of = |ends: &[f64]| -> Option<f64> {
            if !bent {
                return ends.last().copied();
            }
            let known = |end: &&f64| {
                before_bending
                    .iter()
                    .any(|thickness| (*end - thickness).abs() <= ONE_THICKNESS)
            };
            ends.iter().find(known).or(ends.first()).copied()
        };
        // The kerfs slant by ψ, given or the helix's: along k, x' square to
        // them in the face, into the board (u and across for square kerfs).
        let s = match self.hand {
            Hand::Right => -1.0,
            Hand::Left => 1.0,
        };
        let kerf_axes = |psi: f64| {
            (
                sub(scale(u, psi.cos()), scale(across, s * psi.sin())),
                add(scale(across, psi.cos()), scale(u, s * psi.sin())),
            )
        };
        // The layout on a board of this thickness, with the same wood under
        // every kerf, on its line a quarter of the board's width before and
        // after the centre line and on it: no kerf may cut deeper than the
        // board allows there (a step, a rib or a hole under the bend). A
        // sample past an end of the board, where a slanted kerf's corner runs
        // out, is skipped. Over a cut right through the board there is nothing
        // to cut: where a sample meets one, the middle of each stretch of wood
        // along the kerf is looked at as well, and there must be one. With the
        // layout, those stretches of each kerf.
        let fit = |kernel: &K, thickness: f64| -> Result<(Layout, Vec<Stretches>), String> {
            let layout = layout::layout(&LayoutInput {
                thickness,
                min_thickness: values.min_thickness,
                board_length,
                bend: values.bend,
                radius_side: self.radius_side,
                extent: values.extent,
                tool: values.tool,
                closing: values.closing,
                board_width,
                kerf_angle: values.kerf_angle,
            })?;
            let psi = layout.bend.kerf_angle;
            let (x, k) = kerf_axes(psi);
            let half = 0.5 * board_width / psi.cos();
            let quarter = 0.5 * half;
            let deep = under_the_kerf(&layout, thickness);
            let mut wood = Vec::with_capacity(layout.centers.len());
            for center in &layout.centers {
                let on_centre_line = add(centre, scale(u, *center));
                let no_wood =
                    || format!("there is no wood under the kerf {center:.1} mm from the end");
                // Whether there is wood at `t` along the kerf; not of another
                // thickness.
                let has_wood = |t: f64| -> Result<bool, String> {
                    let Some(ends) = ends(kernel, add(on_centre_line, scale(k, t)))? else {
                        return Ok(false);
                    };
                    match thickness_of(&ends) {
                        None => Err(no_wood()),
                        Some(under) if (under - thickness).abs() > ONE_THICKNESS => Err(format!(
                            "the board is {under:.1} mm thick under the kerf {center:.1} mm from the end, not {thickness:.1} mm: Kerf Cuts needs a board of one thickness"
                        )),
                        Some(_) => Ok(true),
                    }
                };
                let mut over_a_cut = false;
                for t in [-quarter, 0.0, quarter] {
                    let along = center + t * s * psi.sin();
                    if (0.0..=board_length).contains(&along) {
                        over_a_cut |= !has_wood(t)?;
                    }
                }
                let along = |depth: f64| {
                    let from = add(on_centre_line, scale(into, depth));
                    stretches(kernel, &shape, from, (k, x), half)
                };
                let under = along(deep)?;
                if over_a_cut {
                    // Those just under the face as well: a groove from the
                    // other side can leave none under the kerf.
                    let mut found = false;
                    for [from, to] in under.iter().chain(&along(UNDER_THE_FACE)?) {
                        found |= has_wood(0.5 * (from + to))?;
                    }
                    if !found {
                        return Err(no_wood());
                    }
                }
                wood.push(under);
            }
            Ok((layout, wood))
        };
        // The thickness: the wood under the face's centre line at the
        // board's middle or, where the kerfs do not find the same (a kerf in
        // the opposite face, a fold or a step at the middle), at the bend.
        // There the kerfs would agree on a wrong one too, so it must be one
        // piece of wood, not two legs with a gap between; and on a bent board
        // no thicker than before, not a fold with the leg past it.
        let middle = 0.5 * board_length;
        let bend = match values.extent {
            Extent::InLongerBoard { distance, .. } => distance,
            Extent::EndToEnd => middle,
        };
        // Where the centre line has no wood there, over a window, the stretches
        // of wood beside it are tried, just under the face.
        let mut places = vec![
            (middle, add(centre, scale(u, middle)), false),
            (bend, add(centre, scale(u, bend)), true),
        ];
        let mut found = Err("the board's thickness cannot be measured from the face".to_owned());
        let mut next = 0;
        while let Some(&(at, point, again)) = places.get(next) {
            next += 1;
            let Some(ends) = ends(ctx.kernel, point)? else {
                if next == 2 {
                    let under = add(point, scale(into, UNDER_THE_FACE));
                    let half = 0.5 * board_width;
                    places.extend(
                        stretches(ctx.kernel, &shape, under, (across, u), half)?
                            .iter()
                            .map(|[from, to]| add(point, scale(across, 0.5 * (from + to))))
                            .map(|beside| (at, beside, true)),
                    );
                }
                continue;
            };
            let Some(thickness) = thickness_of(&ends) else {
                continue;
            };
            if !bent {
                if again && ends.len() > 1 {
                    continue;
                }
            } else if before_bending
                .iter()
                .all(|before| thickness > before + ONE_THICKNESS)
            {
                found = Err(format!(
                    "the board is {thickness:.1} mm thick {at:.1} mm from the end, more than before it was bent: Kerf Cuts needs a straight stretch of it"
                ));
                continue;
            }
            found = fit(ctx.kernel, thickness).map(|(layout, wood)| (thickness, layout, wood));
            if found.is_ok() {
                break;
            }
        }
        let (thickness, layout, wood) = found?;
        for warning in &layout.warnings {
            ctx.warn(warning.clone());
        }
        let (x_axis, k) = kerf_axes(layout.bend.kerf_angle);
        debug_assert!(
            (0..3).all(|i| (cross(x_axis, into)[i] - k[i]).abs() < 1e-9),
            "the kerf frame (x', into, k) is right-handed"
        );
        // Each kerf's profile in the kerf frame, at its position square to
        // the kerfs, extruded along them across the whole body, out through
        // its sides. Its origin is O', on the centre line of the face.
        let frame = SketchFrame {
            origin: centre,
            x_axis,
            y_axis: into,
        };
        let bounds = ctx
            .kernel
            .bounding_box(&shape)
            .map_err(kernel_error)?
            .ok_or("the board has no extent")?;
        let [first, last] = extent(&bounds, frame.origin, k);
        // Across the board its box along the world's axes is loose where the
        // board is turned from them: there the box in the board's own axes.
        let sides = if across.iter().any(|c| c.abs() > 1.0 - 1e-9) {
            extent(&bounds, frame.origin, across)
        } else {
            let world = SketchFrame {
                origin: [0.0; 3],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
            };
            let own = SketchFrame {
                origin: centre,
                x_axis: across,
                y_axis: u,
            };
            let turned = ctx
                .kernel
                .move_shape(&shape, &Transform::between_frames(&own, &world), None)
                .map_err(kernel_error)?;
            let bounds = ctx
                .kernel
                .bounding_box(&turned)
                .map_err(kernel_error)?
                .ok_or("the board has no extent")?;
            [bounds.min[0], bounds.max[0]]
        };
        let regions: Vec<_> = layout
            .positions
            .iter()
            .zip(0..)
            .map(|(position, i): (&f64, u32)| {
                kerf_profile(
                    &values.tool,
                    &layout.shape,
                    layout.depth,
                    *position,
                    OVERSHOOT,
                    i * KERF_CURVE_STRIDE,
                )
            })
            .collect();
        let pivot_depth = match values.closing {
            Closing::GlueGap(None | Some(0.0)) => thickness,
            _ => layout.depth,
        };
        ctx.kerf_cuts = Some(KerfCutsOutput {
            layout,
            thickness,
            board_length,
            frame,
            pivot_depth,
            board_width,
            hand: self.hand,
            sides,
            wood,
        });
        let tool = extrude(
            ctx,
            frame,
            &regions,
            k,
            first - OVERSHOOT,
            last - first + 2.0 * OVERSHOOT,
        )?;
        let changes = apply_tool(
            ctx,
            BooleanOp::Cut,
            &[(self.body, shape.clone())],
            &tool,
            "kerf_cuts",
        )?;
        Ok(FeatureOutput {
            changes,
            tool: Some(tool),
            ..FeatureOutput::default()
        })
    }
}

#[cfg(test)]
mod tests {
    use crate::features::{FeatureDef, ValueInput};

    fn parse(json: &str) -> FeatureDef<ValueInput> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn the_definition_round_trips_with_its_slots() {
        let short = r#"{"type":"kerf_cuts","body":"F1.b0","face":"F1:top","from_face":"F1:side3"}"#;
        assert_eq!(serde_json::to_string(&parse(short)).unwrap(), short);
        let full = r#"{"type":"kerf_cuts","body":"F1.b0","face":"F1:top","from_edge":"E{F1:side3|F1:top}","extent":"end_to_end","measure_to":"middle","distance":1.0,"specify_by":"width_height","radius":2.0,"radius_side":"inside","angle":3.0,"width":4.0,"height":5.0,"tool":"tapered_ball","kerf_width":6.0,"flute_length":7.0,"tip":8.0,"diameter":9.0,"taper_by":"flute_length","included_angle":10.0,"min_thickness":11.0,"kerfs_close":"glue_gap","glue_gap":12.0,"kerf_angle":13.0,"hand":"left","rise":14.0,"turn_gap":15.0,"helix_height":16.0,"turns":17.0}"#;
        let def = parse(full);
        assert_eq!(serde_json::to_string(&def).unwrap(), full);
        let mut slots = Vec::new();
        def.map_params(&mut |slot, _| {
            slots.push(slot.to_owned());
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(
            slots,
            [
                "distance",
                "radius",
                "angle",
                "width",
                "height",
                "kerf_width",
                "flute_length",
                "tip",
                "diameter",
                "included_angle",
                "min_thickness",
                "glue_gap",
                "kerf_angle",
                "rise",
                "turn_gap",
                "helix_height",
                "turns"
            ]
        );
        let error = serde_json::from_str::<FeatureDef<ValueInput>>(
            r#"{"type":"kerf_cuts","body":"F1.b0","face":"F1:top","tool":"router"}"#,
        )
        .unwrap_err();
        assert!(error.to_string().contains("unknown variant"), "{error}");
    }
}
