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
//! end, across the whole face. The board's thickness is measured along the
//! face's normal from the middle of its outline, its length from the end
//! along the face. Each kerf's profile ([`profile`]) is extruded across
//! the board, all in one extrusion, and cut from it; the board keeps its
//! id and its faces their names. The layout is kept with the result
//! ([`KerfCutsOutput`], the `kerf_cuts` query).

pub mod layout;
pub mod profile;

use serde::{Deserialize, Serialize};

use mitcad_vec3::{add, cross, dot, scale, sub, unit};

use self::layout::{
    BendSpec, Closing, Extent, KerfTool, Layout, LayoutInput, MeasureTo, RadiusSide, Taper,
};
use self::profile::{KERF_CURVE_STRIDE, kerf_profile};
use super::base::apply_tool;
use super::face_refs::{add_faces, check_faces, kernel_error};
use super::mapping::map_params;
use super::mortise_tenon::{extrude, outline_points, through_length};
use super::{CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References};
use crate::datum::CurveGeometry;
use crate::ids::BodyUid;
use crate::kernel::{BooleanOp, Kernel};
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::topo::{EdgeName, FaceName, TopoName};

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
}

/// The definition's values, before the board is measured.
struct Values {
    extent: Extent,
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
}

/// `number` as `rule` wants it, else why not ("the kerf cuts' radius must
/// be greater than zero, got -300").
fn checked(number: f64, what: &str, rule: Rule) -> Result<f64, String> {
    let fine = match rule {
        Rule::Positive => number > 0.0 && number.is_finite(),
        Rule::NotNegative => number >= 0.0 && number.is_finite(),
        Rule::Sweep => number > 0.0 && number <= std::f64::consts::TAU + 1e-9,
        Rule::Included => (0.0..std::f64::consts::PI).contains(&number),
    };
    if fine {
        return Ok(number);
    }
    Err(match rule {
        Rule::Positive => format!("the kerf cuts' {what} must be greater than zero, got {number}"),
        Rule::NotNegative => format!("the kerf cuts' {what} must not be negative, got {number}"),
        Rule::Sweep => format!("the kerf cuts' {what} must be more than 0° and at most 360°"),
        Rule::Included => format!("the kerf cuts' {what} must be from 0° to less than 180°"),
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
        use Rule::{Included, NotNegative, Positive, Sweep};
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
                angle: needed(self.angle, "angle", Sweep, value)?,
            },
            SpecifyBy::Radius => BendSpec::Radius(needed(self.radius, "radius", Positive, value)?),
            SpecifyBy::Angle => BendSpec::Angle(needed(self.angle, "angle", Sweep, value)?),
            SpecifyBy::WidthHeight => BendSpec::WidthHeight {
                width: needed(self.width, "width", Positive, value)?,
                height: needed(self.height, "height", Positive, value)?,
            },
            SpecifyBy::Width => BendSpec::Width(needed(self.width, "width", Positive, value)?),
            SpecifyBy::Height => BendSpec::Height(needed(self.height, "height", Positive, value)?),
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
            bend,
            tool,
            closing,
            min_thickness: needed(self.min_thickness, "min thickness", Positive, value)?,
        })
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
        // The wood under a point of the face, `along` from the end and `side`
        // across, from just outside the face through the board.
        let wood = |kernel: &K, along: f64, side: f64| -> Result<Option<f64>, String> {
            let point = add(add(origin, scale(u, along)), scale(across, side));
            Ok(
                through_length(kernel, &shape, add(point, scale(n, OVERSHOOT)), into)
                    .map_err(kernel_error)?
                    .map(|length| length - OVERSHOOT)
                    .filter(|thickness| *thickness > 0.0),
            )
        };
        // The thickness at the middle of the face.
        let thickness = wood(
            ctx.kernel,
            0.5 * board_length,
            0.5 * (face_first + face_last),
        )?
        .ok_or("the board's thickness cannot be measured from the face")?;
        let layout = layout::layout(&LayoutInput {
            thickness,
            min_thickness: values.min_thickness,
            board_length,
            bend: values.bend,
            radius_side: self.radius_side,
            extent: values.extent,
            tool: values.tool,
            closing: values.closing,
        })?;
        for warning in &layout.warnings {
            ctx.warn(warning.clone());
        }
        // The same wood under every kerf, a quarter, half and three
        // quarters across: no kerf may cut deeper than the board allows
        // there (a step, a rib or a hole under the bend).
        for center in &layout.centers {
            for fraction in [0.25, 0.5, 0.75] {
                let side = face_first + fraction * (face_last - face_first);
                match wood(ctx.kernel, *center, side)? {
                    None => {
                        return Err(format!(
                            "there is no wood under the kerf {center:.1} mm from the end"
                        ));
                    }
                    Some(under) if (under - thickness).abs() > 0.01 => {
                        return Err(format!(
                            "the board is {under:.1} mm thick under the kerf {center:.1} mm from the end, not {thickness:.1} mm: Kerf Cuts needs a board of one thickness"
                        ));
                    }
                    Some(_) => {}
                }
            }
        }
        // Each kerf's profile in the frame along the board and into it,
        // extruded across the whole body, out through its sides.
        let frame = SketchFrame {
            origin,
            x_axis: u,
            y_axis: into,
        };
        let bounds = ctx
            .kernel
            .bounding_box(&shape)
            .map_err(kernel_error)?
            .ok_or("the board has no extent")?;
        let reach: Vec<f64> = bounds
            .corners()
            .map(|corner| dot(sub(corner, origin), across))
            .collect();
        let first = reach.iter().copied().fold(f64::INFINITY, f64::min);
        let last = reach.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let regions: Vec<_> = layout
            .centers
            .iter()
            .zip(0..)
            .map(|(center, i): (&f64, u32)| {
                kerf_profile(
                    &values.tool,
                    &layout.shape,
                    layout.depth,
                    *center,
                    OVERSHOOT,
                    i * KERF_CURVE_STRIDE,
                )
            })
            .collect();
        ctx.kerf_cuts = Some(KerfCutsOutput {
            layout,
            thickness,
            board_length,
        });
        let tool = extrude(
            ctx,
            frame,
            &regions,
            across,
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
        let full = r#"{"type":"kerf_cuts","body":"F1.b0","face":"F1:top","from_edge":"E{F1:side3|F1:top}","extent":"end_to_end","measure_to":"middle","distance":1.0,"specify_by":"width_height","radius":2.0,"radius_side":"inside","angle":3.0,"width":4.0,"height":5.0,"tool":"tapered_ball","kerf_width":6.0,"flute_length":7.0,"tip":8.0,"diameter":9.0,"taper_by":"flute_length","included_angle":10.0,"min_thickness":11.0,"kerfs_close":"glue_gap","glue_gap":12.0}"#;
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
                "glue_gap"
            ]
        );
        let error = serde_json::from_str::<FeatureDef<ValueInput>>(
            r#"{"type":"kerf_cuts","body":"F1.b0","face":"F1:top","tool":"router"}"#,
        )
        .unwrap_err();
        assert!(error.to_string().contains("unknown variant"), "{error}");
    }
}
