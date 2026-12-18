// SPDX-License-Identifier: MIT
//! `sketch.blend_curve` from a model edge (mitcad#4138, see `reference/sketch-projections.md`,
//! "Project and Blend Curve take open edges of surface bodies"): an end
//! of the Sketch tab's Blend Curve may be a model edge, named (`{"body",
//! "edge"}`) or an open edge of a surface (`{"body", "free_edges":
//! {"opening", "at"}}`), instead of a curve of the sketch. The edge is
//! projected into the sketch as Project makes it
//! ([`mitcad_model::Document::project_blend_end`]), and the blend joins the
//! end of the projected curve nearer the pick; projection and blend are one
//! undo step `Blend Curve in <sketch>`, and a refusal of either leaves the
//! design as it was.

use serde::Deserialize;
use serde_json::Value;

use super::ApiError;
use super::sketch::SketchCommand;
use mitcad_model::Document;
use mitcad_model::features::geom_ref::GeomRef;
use mitcad_model::features::{EndCurve, OccurrencePath};
use mitcad_model::ids::{EntityUid, FeatureUid};
use mitcad_model::kernel::Kernel;

/// An end of `sketch.blend_curve`: a curve of the sketch, `"c3"`, or a
/// model edge, `{"body", "edge"}` or `{"body", "free_edges"}`.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum BlendPick {
    Curve(EntityUid),
    Edge(EndCurve),
}

impl BlendPick {
    fn is_edge(&self) -> bool {
        matches!(self, Self::Edge(_))
    }
}

impl<'de> Deserialize<'de> for BlendPick {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        use serde::de::Error as _;
        match Value::deserialize(d)? {
            Value::String(text) => EntityUid::parse_curve(&text)
                .map(Self::Curve)
                .map_err(D::Error::custom),
            value @ Value::Object(_) => match EndCurve::from_value(value) {
                Ok(edge @ (EndCurve::Ref(GeomRef::Edge { .. }) | EndCurve::FreeEdge { .. })) => {
                    Ok(Self::Edge(edge))
                }
                Ok(other) => Err(D::Error::custom(format!(
                    "{other} is not a model edge: a blend's end is a curve of the sketch \
                     (\"c3\") or an edge, {{\"body\", \"edge\"}} or {{\"body\", \"free_edges\"}}"
                ))),
                Err(e) => Err(D::Error::custom(e)),
            },
            _ => Err(D::Error::custom(
                "a blend's end is a curve of the sketch (\"c3\") or a model edge, {\"body\", \
                 \"edge\"} or {\"body\", \"free_edges\"}",
            )),
        }
    }
}

/// Whether a `sketch.blend_curve` takes a model edge at either end.
pub(super) fn has_edge(command: &SketchCommand) -> bool {
    matches!(command, SketchCommand::BlendCurve { curve1, curve2, .. }
        if curve1.is_edge() || curve2.is_edge())
}

/// An end as the sketch's Blend Curve takes it: a curve of the sketch and
/// a place `[x, y]` in sketch coordinates near the end to join. A model
/// edge is projected before ([`project_edges`]).
pub(super) fn sketch_end(
    pick: &BlendPick,
    at: &[f64],
    which: &str,
) -> Result<(EntityUid, [f64; 2]), String> {
    match (pick, at) {
        (BlendPick::Curve(curve), [x, y]) => Ok((*curve, [*x, *y])),
        (BlendPick::Curve(_), _) => Err(format!(
            "\"at{which}\" of a curve of the sketch is a place [x, y] in sketch coordinates"
        )),
        (BlendPick::Edge(_), _) => Err(format!(
            "\"curve{which}\" is a model edge, which is projected into the sketch before the \
             blend"
        )),
    }
}

/// The model edge of an end projected into the sketch: the projected
/// curve and the pick in sketch coordinates; a curve of the sketch as it
/// is.
fn projected<K: Kernel>(
    doc: &mut Document<K>,
    sketch: FeatureUid,
    pick: BlendPick,
    at: Vec<f64>,
    occurrence: Option<&OccurrencePath>,
    linked: bool,
    which: &str,
) -> Result<(BlendPick, Vec<f64>), ApiError> {
    let BlendPick::Edge(edge) = pick else {
        return Ok((pick, at));
    };
    let at: [f64; 3] = match at.as_slice() {
        [x, y, z] => [*x, *y, *z],
        _ => {
            return Err(ApiError(format!(
                "\"at{which}\" of a model edge is where it was picked, [x, y, z] in its \
                 component's coordinates"
            )));
        }
    };
    let (curve, place) =
        doc.project_blend_end(sketch, &edge, at, linked, occurrence.map(|o| &o.0[..]))?;
    Ok((BlendPick::Curve(curve), place.to_vec()))
}

/// The command with its model edges projected into the sketch: curves of
/// the sketch and places in sketch coordinates, as the sketch's Blend
/// Curve takes them. The caller makes the projections and the blend one
/// undo step.
pub(super) fn project_edges<K: Kernel>(
    doc: &mut Document<K>,
    command: SketchCommand,
) -> Result<SketchCommand, ApiError> {
    let SketchCommand::BlendCurve {
        sketch,
        curve1,
        at1,
        curve2,
        at2,
        continuity,
        occurrence1,
        occurrence2,
        linked,
    } = command
    else {
        return Ok(command);
    };
    let (curve1, at1) = projected(doc, sketch, curve1, at1, occurrence1.as_ref(), linked, "1")?;
    let (curve2, at2) = projected(doc, sketch, curve2, at2, occurrence2.as_ref(), linked, "2")?;
    Ok(SketchCommand::BlendCurve {
        sketch,
        curve1,
        at1,
        curve2,
        at2,
        continuity,
        occurrence1: None,
        occurrence2: None,
        linked,
    })
}
