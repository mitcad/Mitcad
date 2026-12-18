// SPDX-License-Identifier: MIT
//! The tool of Trim and Split Face (mitcad#5358, GitHub mitcad/Mitcad#1727):
//! a face operation's tool ([`GeomRef`]: a plane, a face, a body or sketch
//! curves, `face_refs.rs`), or the curve of a curve feature
//! (`{"feature": "F7"}`, [`FeatureCurveRef`], as a surface extrusion's
//! `curves` names it: a Curve on Face, an Offset Curve, an Intersection
//! Curve, ...).
//!
//! | JSON | Meaning |
//! |---|---|
//! | `"xz"`, `{"body": "F2.b0", "face": "F2:top"}`, `{"sketch": "F1", "curves": ["c1"]}`, ... | a face operation's tool ([`GeomRef`]) |
//! | `{"feature": "F7"}` | the curve of a curve feature, lying on the surface |
//!
//! A curve feature's curve cuts the surface (Trim) or the faces (Split
//! Face) where it lies on them, with no sweep: the kernel imprints it
//! ([`crate::surface_modelling::TrimTool::OnSurface`],
//! [`Kernel::split_faces_along_curves`]). With Extend Trimming Tool (Extend
//! Splitting Tool, the feature's `extend`) an open curve is lengthened at
//! its free ends along the surface to the boundary of the face it ends on.
//! A curve that does not lie on the surface (within 0.01 mm, the import's
//! geometric tolerance, mitcad#224) is refused in words. The curve is read
//! on every recompute, so the cut follows it; the curve feature is a
//! reference of the trim or split. A curve has no plane to offset and no
//! direction to sweep along: `offset` and `direction` are refused with it.

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::face_refs::check_tool;
use super::geom_ref::{GeomRef, Want};
use super::sheet_curves::FeatureCurveRef;
use super::{CheckContext, EvalContext, References};
use crate::datum::Vec3;
use crate::kernel::Kernel;
use crate::sweeps::PathCurve;

/// What Trim and Split Face cut with (see the module documentation).
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(untagged)]
pub enum CutTool {
    /// The curve of a curve feature, `{"feature": "F7"}`.
    Curve(FeatureCurveRef),
    /// A plane, a face, a body or sketch curves.
    Tool(GeomRef),
}

impl<'de> Deserialize<'de> for CutTool {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = Value::deserialize(deserializer)?;
        let curve = value
            .as_object()
            .is_some_and(|o| o.contains_key("feature") && !o.contains_key("type"));
        if curve {
            serde_json::from_value(value)
                .map(Self::Curve)
                .map_err(D::Error::custom)
        } else {
            GeomRef::from_value(value)
                .map(Self::Tool)
                .map_err(D::Error::custom)
        }
    }
}

impl From<GeomRef> for CutTool {
    fn from(tool: GeomRef) -> Self {
        Self::Tool(tool)
    }
}

impl fmt::Display for CutTool {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Curve(curve) => write!(f, "the curve of {}", curve.feature),
            Self::Tool(tool) => tool.fmt(f),
        }
    }
}

impl CutTool {
    /// The face operation's tool; none for a curve feature's curve.
    pub fn geom(&self) -> Option<&GeomRef> {
        match self {
            Self::Tool(tool) => Some(tool),
            Self::Curve(_) => None,
        }
    }

    /// The curve feature's curve; none for another tool.
    pub fn curve(&self) -> Option<&FeatureCurveRef> {
        match self {
            Self::Curve(curve) => Some(curve),
            Self::Tool(_) => None,
        }
    }

    pub fn add_to(&self, references: &mut References) {
        match self {
            Self::Curve(curve) => {
                references.features.insert(curve.feature);
            }
            Self::Tool(tool) => tool.add_to(references),
        }
    }

    /// Checks the tool as [`check_tool`] does; a curve feature's curve:
    /// the feature makes a curve, and neither an `offset` nor a
    /// `direction` is given with it. `what` names the tool's role.
    pub(crate) fn check(
        &self,
        ctx: &CheckContext<'_>,
        offset: bool,
        direction: Option<Vec3>,
        what: &str,
    ) -> Result<(), String> {
        match self {
            Self::Tool(tool) => check_tool(ctx, tool, Want::Tool, offset, direction, what),
            Self::Curve(curve) => {
                curve.check(ctx)?;
                if offset {
                    return Err(format!(
                        "{what}: only a plane can be offset, not a curve feature's curve"
                    ));
                }
                if direction.is_some() {
                    return Err(format!(
                        "{what}: a direction applies to sketch curves, not a curve feature's \
                         curve"
                    ));
                }
                Ok(())
            }
        }
    }
}

/// The curve of a curve feature in runs that join end to end, each a chain
/// the kernel imprints: its pieces in its order, a new run where a piece
/// does not start where the one before it ends (as the paths of sweeps
/// join curves, within 1e-6 of their size). A curve feature without a
/// curve (suppressed, removed or failed) is refused in words.
pub(crate) fn curve_chains<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    curve: &FeatureCurveRef,
) -> Result<Vec<Vec<PathCurve>>, String> {
    Ok(joined_runs(curve.pieces(ctx)?))
}

/// The pieces in runs that join end to end (see [`curve_chains`]).
fn joined_runs(pieces: Vec<PathCurve>) -> Vec<Vec<PathCurve>> {
    use mitcad_model_base::curves::curve_ends;
    let mut runs: Vec<Vec<PathCurve>> = Vec::new();
    for piece in pieces {
        let joins = runs
            .last()
            .and_then(|run| run.last())
            .and_then(|last| curve_ends(&last.curve))
            .zip(curve_ends(&piece.curve))
            .is_some_and(|((_, end), (start, _))| {
                let size = end
                    .iter()
                    .chain(&start)
                    .fold(1.0_f64, |size, v| size.max(v.abs()));
                mitcad_vec3::norm(mitcad_vec3::sub(end, start)) <= 1e-6 * size
            });
        match runs.last_mut() {
            Some(run) if joins => run.push(piece),
            _ => runs.push(vec![piece]),
        }
    }
    runs
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::kernel::Curve3;

    fn line(name: &str, start: [f64; 3], end: [f64; 3]) -> PathCurve {
        PathCurve {
            name: name.to_owned(),
            curve: Curve3::Line { start, end },
        }
    }

    #[test]
    fn the_tool_reads_a_curve_feature_or_a_face_operations_tool() {
        let curve: CutTool = serde_json::from_value(serde_json::json!({"feature": "F7"})).unwrap();
        assert_eq!(
            curve.curve().map(|c| c.feature),
            Some("F7".parse().unwrap())
        );
        assert_eq!(
            serde_json::to_value(&curve).unwrap(),
            serde_json::json!({"feature": "F7"})
        );
        let plane: CutTool = serde_json::from_value(serde_json::json!("xz")).unwrap();
        assert!(plane.curve().is_none() && plane.geom().is_some());
        assert_eq!(
            serde_json::to_value(&plane).unwrap(),
            serde_json::json!("xz")
        );
        let face: CutTool =
            serde_json::from_value(serde_json::json!({"body": "F2.b0", "face": "F2:top"})).unwrap();
        assert!(matches!(face.geom(), Some(GeomRef::Face { .. })));
        let sketch: CutTool =
            serde_json::from_value(serde_json::json!({"sketch": "F1", "curves": ["c1"]})).unwrap();
        assert!(matches!(sketch.geom(), Some(GeomRef::SketchCurves { .. })));
        // A construction reference names its feature with a type.
        let datum: CutTool =
            serde_json::from_value(serde_json::json!({"type": "construction", "feature": "F3"}))
                .unwrap();
        assert!(matches!(datum.geom(), Some(GeomRef::Datum(_))));
        assert!(
            serde_json::from_value::<CutTool>(serde_json::json!({"feature": "F7", "curve": "c1"}))
                .is_err()
        );
    }

    #[test]
    fn a_curve_runs_where_its_pieces_join() {
        let runs = joined_runs(vec![
            line("c1", [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]),
            line("c2", [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
            line("c3", [20.0, 0.0, 0.0], [30.0, 0.0, 0.0]),
        ]);
        let names: Vec<Vec<&str>> = runs
            .iter()
            .map(|run| run.iter().map(|p| p.name.as_str()).collect())
            .collect();
        assert_eq!(names, vec![vec!["c1", "c2"], vec!["c3"]]);
    }
}
