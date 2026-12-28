// SPDX-License-Identifier: MIT
//! The curves a surface Extrude or a surface Revolve sweeps (mitcad#5021,
//! GitHub mitcad/Mitcad#1670): curves of a sketch ([`SketchCurves`], as
//! before) or the curve of a feature that makes one
//! ([`super::FeatureDef::makes_curve`]: a Curve on Face, an Intersection Curve, a
//! Helix Curve, a Composite Curve, ...), named as a path names it:
//!
//! | JSON | Meaning |
//! |---|---|
//! | `{"sketch": "F1", "curves": ["c1", "c2"], "chain": true}` | curves of a sketch ([`SketchCurves`]) |
//! | `{"feature": "F7"}` | the whole curve of a curve feature, its pieces in its own order |
//!
//! A curve feature's curve is read on every recompute
//! ([`EvalContext::feature_curve`]), so the surface follows it; the
//! feature is a reference of the surface feature. Its pieces go to the
//! kernel named `c1`, `c2`, ... in the curve's order, so that the walls
//! are `<feature>:side(c1)`, ... as a sketch curve's are. A curve feature
//! has no sketch plane: a surface extrusion takes it along a `direction`
//! of its own (as a 3D sketch's curves out of its plane, mitcad#2829), a
//! surface revolution about its axis without `project_axis`.

use serde::{Deserialize, Serialize};
use serde_json::Value;

use mitcad_vec3::{cross, dot, unit};

use super::path::SketchCurves;
use super::{CheckContext, EvalContext, References};
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::notice::said;
use crate::profile::SketchFrame;
use crate::sweeps::PathCurve;

/// What a person reads when the curve feature has no curve to sweep.
pub(crate) const NO_CURVE: &str =
    "the picked curve feature has no curve: it was suppressed, removed or failed";

/// The curves of a surface extrusion or revolution (see the module
/// documentation).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(untagged)]
pub enum SheetCurves {
    /// Curves of a planar or a 3D sketch.
    Sketch(SketchCurves),
    /// The curve of a curve feature (mitcad#5021).
    Feature(FeatureCurveRef),
}

/// The curve of a curve feature: `{"feature": "F7"}`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FeatureCurveRef {
    pub feature: FeatureUid,
}

impl<'de> Deserialize<'de> for SheetCurves {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        use serde::de::Error;
        let value = Value::deserialize(deserializer)?;
        if value.get("feature").is_some() {
            serde_json::from_value(value)
                .map(Self::Feature)
                .map_err(D::Error::custom)
        } else {
            serde_json::from_value(value)
                .map(Self::Sketch)
                .map_err(D::Error::custom)
        }
    }
}

impl From<SketchCurves> for SheetCurves {
    fn from(curves: SketchCurves) -> Self {
        Self::Sketch(curves)
    }
}

impl SheetCurves {
    /// The sketch's curves, none for a curve feature's.
    pub fn sketch_curves(&self) -> Option<&SketchCurves> {
        match self {
            Self::Sketch(curves) => Some(curves),
            Self::Feature(_) => None,
        }
    }

    /// The sketch of the curves, none for a curve feature's.
    pub fn sketch(&self) -> Option<FeatureUid> {
        self.sketch_curves().map(|c| c.sketch)
    }

    /// The curve feature, none for a sketch's curves.
    pub fn feature(&self) -> Option<FeatureUid> {
        match self {
            Self::Feature(f) => Some(f.feature),
            Self::Sketch(_) => None,
        }
    }

    pub fn add_references(&self, references: &mut References) {
        match self {
            Self::Sketch(curves) => curves.add_references(references),
            Self::Feature(f) => {
                references.features.insert(f.feature);
            }
        }
    }
}

impl FeatureCurveRef {
    /// The feature is there, before this one, and makes a curve; whether it
    /// has one now is the evaluation's ([`Self::pieces`]).
    pub fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_feature_curve(ctx, self.feature)
    }

    /// The curve's pieces in its order, in the feature's coordinates, named
    /// `c1`, `c2`, ... in that order (see the module documentation).
    pub fn pieces<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
    ) -> Result<Vec<PathCurve>, String> {
        feature_curve_pieces(ctx, self.feature)
    }
}

/// [`FeatureCurveRef::check`] of `feature`: refused in words when it makes
/// no curve, the agents' detail naming it.
pub(crate) fn check_feature_curve(
    ctx: &CheckContext<'_>,
    feature: FeatureUid,
) -> Result<(), String> {
    // A curve feature a replacement does not have (mitcad#7075): the
    // evaluation reports it.
    if feature.is_missing() {
        return Ok(());
    }
    let entry = ctx.feature(feature)?;
    if entry.def.makes_curve() {
        return Ok(());
    }
    Err(said(
        "the picked feature makes no curve: pick sketch curves or a curve feature's curve",
        format!(
            "{} ({feature}) makes no curve: the curves are a sketch's curves or a curve \
             feature's curve",
            entry.name
        ),
    ))
}

/// The pieces of `feature`'s curve, named `c1`, `c2`, ... in its order; a
/// curve feature without a curve (suppressed, removed or failed) refused in
/// words.
pub(crate) fn feature_curve_pieces<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    feature: FeatureUid,
) -> Result<Vec<PathCurve>, String> {
    if feature.is_missing() {
        return Err(super::MISSING_PROFILE.to_owned());
    }
    let name = ctx.feature_name(feature);
    let curve = ctx
        .feature_curve(feature)
        .map_err(|e| said(NO_CURVE, format!("{name} ({feature}): {e}")))?;
    if curve.is_empty() {
        return Err(said(
            NO_CURVE,
            format!("the curve of {name} ({feature}) has no pieces"),
        ));
    }
    Ok(curve
        .iter()
        .enumerate()
        .map(|(i, piece)| PathCurve {
            name: EntityUid(i as u32 + 1).curve_name(),
            curve: piece.curve.clone(),
        })
        .collect())
}

/// A frame at `origin` whose normal is `normal` (a unit vector or any
/// length but zero): the frame a curve feature's curve is swept in, which
/// has no sketch plane. Its x axis lies across the normal, along the
/// model's X axis where it can (else its Y axis).
pub(crate) fn frame_across(origin: [f64; 3], normal: [f64; 3]) -> Result<SketchFrame, String> {
    let n = unit(normal).ok_or_else(|| "the direction must not be zero".to_owned())?;
    let seed = if dot(n, [1.0, 0.0, 0.0]).abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let y = unit(cross(n, seed)).ok_or_else(|| "the direction must not be zero".to_owned())?;
    let x = cross(y, n);
    Ok(SketchFrame {
        origin,
        x_axis: x,
        y_axis: y,
    })
}

/// The first point of the pieces (the start of the first one), for the
/// origin of [`frame_across`].
pub(crate) fn first_point(pieces: &[PathCurve]) -> [f64; 3] {
    pieces
        .first()
        .and_then(|p| mitcad_model_base::curves::curve_ends(&p.curve))
        .map(|(start, _)| start)
        .or_else(|| {
            pieces
                .first()
                .and_then(|p| super::path::samples(&p.curve).first().copied())
        })
        .unwrap_or([0.0; 3])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curves_read_a_sketch_or_a_feature() {
        let sketch: SheetCurves =
            serde_json::from_value(serde_json::json!({"sketch": "F1", "curves": ["c1", "c2"]}))
                .unwrap();
        assert_eq!(sketch.sketch(), Some("F1".parse().unwrap()));
        assert_eq!(sketch.feature(), None);
        let feature: SheetCurves =
            serde_json::from_value(serde_json::json!({"feature": "F7"})).unwrap();
        assert_eq!(feature.feature(), Some("F7".parse().unwrap()));
        assert_eq!(feature.sketch(), None);
        // Written back as they were read.
        assert_eq!(
            serde_json::to_value(&feature).unwrap(),
            serde_json::json!({"feature": "F7"})
        );
        assert_eq!(
            serde_json::to_value(&sketch).unwrap(),
            serde_json::json!({"sketch": "F1", "curves": ["c1", "c2"]})
        );
        // A feature beside a sketch's fields is neither.
        assert!(
            serde_json::from_value::<SheetCurves>(
                serde_json::json!({"feature": "F7", "sketch": "F1"})
            )
            .is_err()
        );
    }

    #[test]
    fn a_frame_across_a_direction_has_it_as_its_normal() {
        for normal in [[0.0, 0.0, 2.0], [1.0, 0.0, 0.0], [1.0, 1.0, 1.0]] {
            let frame = frame_across([1.0, 2.0, 3.0], normal).unwrap();
            let n = unit(normal).unwrap();
            let made = frame.normal();
            assert!((0..3).all(|k| (made[k] - n[k]).abs() < 1e-12), "{made:?}");
            assert!(dot(frame.x_axis, frame.y_axis).abs() < 1e-12);
            assert_eq!(frame.origin, [1.0, 2.0, 3.0]);
        }
        assert!(frame_across([0.0; 3], [0.0; 3]).is_err());
    }
}
