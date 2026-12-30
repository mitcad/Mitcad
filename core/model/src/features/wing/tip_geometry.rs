// SPDX-License-Identifier: MIT
//! What a wingtip takes from sketches and curves of the design
//! (mitcad#7785, docs/wings.md "Guided wingtips" and "Winglets"): the two
//! guide curves and a profile drawn in a sketch, in the coordinates of the
//! wing. A definition's values do not have them; the evaluation and the
//! document find them, and [`WingDef::spec_with`] takes them.

use std::f64::consts::TAU;

use mitcad_model_base::developed::parametrised;
use mitcad_model_base::segments;
use mitcad_sketch::airfoil::FileSection;
use mitcad_vec3::{distance, dot, scale, sub, unit};
use mitcad_wing::{GuidePoint, WingSpec};

use super::{WingDef, Wingtip};
use crate::features::extrude::{ProfileRef, profile_regions};
use crate::features::path::CurvePath;
use crate::features::{EvalContext, FeatureDef};
use crate::ids::FeatureUid;
use crate::kernel::{Curve3, Kernel};
use crate::profile::{ProfileRegion, SegmentGeometry, SketchFrame};
use crate::sketch::airfoil::AirfoilProfile;
use crate::sweeps::PathCurve;

/// The curves and the profile of a wingtip as they are now.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TipGeometry {
    /// Along the leading and the trailing edge, from the wing outwards.
    pub guides: Option<[Vec<GuidePoint>; 2]>,
    /// The one drawn in a sketch.
    pub profile: Option<AirfoilProfile<f64>>,
}

const NO_LENGTH: &str = "a guide curve of the wingtip has a piece without a length";

/// A direction of the design in the coordinates of the wing whose root lies
/// in `frame`.
fn turned(frame: &SketchFrame, v: [f64; 3]) -> [f64; 3] {
    [frame.x_axis, frame.y_axis, frame.normal()].map(|axis| dot(v, axis))
}

/// A point of the design in those coordinates.
fn placed(frame: &SketchFrame, p: [f64; 3]) -> [f64; 3] {
    turned(frame, sub(p, frame.origin))
}

/// The places along a guide curve in the coordinates of the wing whose root
/// lies in `frame`. A curve on either side of the root's plane is the guide
/// of both halves, and one that runs towards the root is taken the other way.
pub fn guide_points(frame: &SketchFrame, curves: &[PathCurve]) -> Result<Vec<GuidePoint>, String> {
    /// Pieces of a curve, and of each span of a spline that has more.
    const PIECES: usize = 128;
    const A_SPAN: usize = 16;
    /// Directions at a joint that differ by more than this are a corner.
    const CORNER: f64 = 5e-3;
    /// How far on either side a direction is looked for, of the curve.
    const STEP: f64 = 1e-5;
    let mut points: Vec<GuidePoint> = Vec::new();
    for piece in curves {
        let (on, from, to) = parametrised(&piece.curve).ok_or(NO_LENGTH)?;
        let count = match &piece.curve {
            Curve3::Line { .. } => 1,
            Curve3::BSpline { knots, .. } => PIECES.max(A_SPAN * knots.len()),
            _ => PIECES,
        };
        let step = STEP * (to - from);
        for i in 0..=count {
            let t = from + (to - from) * i as f64 / count as f64;
            let before = if i == 0 { t } else { t - step };
            let after = if i == count { t } else { t + step };
            let direction = unit(sub(on(after), on(before))).ok_or(NO_LENGTH)?;
            let place = GuidePoint {
                at: placed(frame, on(t)),
                direction: turned(frame, direction),
            };
            match points.last() {
                // Where the piece before ends.
                Some(last) if i == 0 => {
                    if distance(last.direction, place.direction) > CORNER {
                        return Err(
                            "a guide curve of the wingtip has a corner: join its pieces with one \
                             direction, or use a single curve"
                                .to_owned(),
                        );
                    }
                }
                _ => points.push(place),
            }
        }
    }
    if points.iter().map(|place| place.at[2]).sum::<f64>() < 0.0 {
        for place in &mut points {
            place.at[2] = -place.at[2];
            place.direction[2] = -place.direction[2];
        }
    }
    let height = |place: Option<&GuidePoint>| place.map_or(0.0, |place| place.at[2]);
    if height(points.last()) < height(points.first()) {
        points.reverse();
        for place in &mut points {
            place.direction = scale(place.direction, -1.0);
        }
    }
    Ok(points)
}

/// Points along one curve of a profile, its ends included.
fn sampled(geometry: &SegmentGeometry, count: usize) -> Vec<[f64; 2]> {
    let end_after = |start: f64, end: f64| if end <= start { end + TAU } else { end };
    match geometry {
        SegmentGeometry::Arc {
            center,
            radius,
            start_angle,
            end_angle,
        } => segments::sample(
            &SegmentGeometry::Arc {
                center: *center,
                radius: *radius,
                start_angle: *start_angle,
                end_angle: end_after(*start_angle, *end_angle),
            },
            count,
        ),
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => {
            let end = end_after(*start_angle, *end_angle);
            let (sin, cos) = rotation.sin_cos();
            (0..=count)
                .map(|i| {
                    let t = start_angle + (end - start_angle) * i as f64 / count as f64;
                    let (x, y) = (major_radius * t.cos(), minor_radius * t.sin());
                    [center[0] + x * cos - y * sin, center[1] + x * sin + y * cos]
                })
                .collect()
        }
        other => segments::sample(other, count),
    }
}

/// The airfoil that a closed profile of the sketch in `sketch` is: seen in
/// the wing's root plane, its trailing edge aft. Its size, its angle and its
/// place are the wingtip's to give.
pub fn drawn_profile(
    frame: &SketchFrame,
    sketch: &SketchFrame,
    region: &ProfileRegion,
) -> Result<AirfoilProfile<f64>, String> {
    /// Points of all the curves together, and the fewest of one.
    const POINTS: usize = 480;
    const FEWEST: usize = 12;
    /// How far before the profile's aft end the ends of its trailing edge
    /// are, as a share of its length.
    const AFT: f64 = 0.03;
    if dot(frame.normal(), sketch.normal()).abs() < 1.0 - 1e-6 {
        return Err(
            "the sketch of the wingtip's end profile must lie in a plane parallel to the wing's \
             root"
                .to_owned(),
        );
    }
    let [outline] = region.loops.as_slice() else {
        return Err("the wingtip's end profile must have no holes in it".to_owned());
    };
    let count = (POINTS / outline.segments.len().max(1)).max(FEWEST);
    // Each curve's points in order round the profile, and whether it is
    // straight.
    let mut pieces: Vec<(Vec<[f64; 2]>, bool)> = Vec::with_capacity(outline.segments.len());
    for (segment, reversed) in outline.segments.iter().zip(outline.reversed()) {
        let straight = matches!(segment.geometry, SegmentGeometry::Line { .. });
        let mut points: Vec<[f64; 2]> = sampled(&segment.geometry, count)
            .into_iter()
            .map(|p| {
                let [x, y, _] = placed(frame, sketch.point(p));
                [x, y]
            })
            .collect();
        if reversed {
            points.reverse();
        }
        pieces.push((points, straight));
    }
    let (mut ahead, mut aft) = (f64::INFINITY, f64::NEG_INFINITY);
    for [x, _] in pieces.iter().flat_map(|(points, _)| points) {
        ahead = ahead.min(*x);
        aft = aft.max(*x);
    }
    let at_the_end = |p: [f64; 2]| p[0] >= aft - AFT * (aft - ahead);
    // A straight edge across the aft end is left out, and what is after it
    // goes first; else what starts at the corner there does.
    let across = pieces.iter().position(|(points, straight)| {
        let ends = points.first().zip(points.last());
        *straight
            && ends.is_some_and(|(a, b)| {
                at_the_end(*a) && at_the_end(*b) && (a[1] - b[1]).abs() > (a[0] - b[0]).abs()
            })
    });
    if let Some(across) = across {
        pieces.rotate_left(across);
        pieces.remove(0);
    } else {
        let corner = pieces
            .iter()
            .enumerate()
            .filter_map(|(i, (points, _))| Some((i, *points.first()?)))
            .max_by(|(_, a), (_, b)| a[0].total_cmp(&b[0]))
            .filter(|(_, at)| at_the_end(*at));
        let Some((corner, _)) = corner else {
            return Err(
                "the wingtip's end profile has no trailing edge: its aft end, seen along the \
                 wing's root chord, must be a corner or a short straight edge"
                    .to_owned(),
            );
        };
        pieces.rotate_left(corner);
    }
    let mut points: Vec<[f64; 2]> = Vec::new();
    for (piece, _) in pieces {
        // A curve starts where the one before ends.
        let skipped = usize::from(!points.is_empty());
        points.extend(piece.into_iter().skip(skipped));
    }
    FileSection::from_outline(&points)
        .map(AirfoilProfile::File)
        .map_err(|error| format!("the wingtip's end profile: {error}"))
}

impl WingDef {
    /// The wingtip's curves and profile as the features before the wing give
    /// them, its root in `frame`; None for a wingtip that takes none.
    pub(crate) fn tip_geometry<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        frame: &SketchFrame,
    ) -> Result<Option<TipGeometry>, String> {
        let Some(tip) = self.wingtip.as_deref().filter(|tip| tip.needs_geometry()) else {
            return Ok(None);
        };
        let mut found = TipGeometry::default();
        if let Some([lead, trail]) = tip.guides() {
            let lead = lead.resolve(ctx)?;
            let trail = trail.resolve(ctx)?;
            found.guides = Some([guide_points(frame, &lead)?, guide_points(frame, &trail)?]);
        }
        if let Some(profile) = tip.sketch_profile() {
            let (sketch, regions) = profile_regions(ctx, std::slice::from_ref(profile))?;
            let region = regions.first().ok_or("the wingtip has no end profile")?;
            found.profile = Some(drawn_profile(frame, &sketch.frame, region)?);
        }
        Ok(Some(found))
    }
}

/// `spec`, the input of the Wing `uid` by its values, with its wingtip's
/// curves and profile: for what measures the whole of it later in the
/// timeline.
pub(crate) fn whole_spec<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    frame: &SketchFrame,
    spec: WingSpec,
) -> Result<WingSpec, String> {
    let entry = ctx.feature_entry(uid)?;
    let FeatureDef::Wing(def) = &entry.def else {
        return Ok(spec);
    };
    let Some(geometry) = def.tip_geometry(ctx, frame)? else {
        return Ok(spec);
    };
    def.map_params(&mut |_, id| ctx.param(*id))?
        .spec_with(Some(&geometry))
}

impl<P> Wingtip<P> {
    /// The guide curves, the leading one first.
    pub fn guides(&self) -> Option<[&CurvePath; 2]> {
        match self {
            Self::Guided {
                leading_guide,
                trailing_guide,
                ..
            } => Some([leading_guide, trailing_guide]),
            _ => None,
        }
    }

    pub(crate) fn guides_mut(&mut self) -> Option<[&mut CurvePath; 2]> {
        match self {
            Self::Guided {
                leading_guide,
                trailing_guide,
                ..
            } => Some([leading_guide, trailing_guide]),
            _ => None,
        }
    }

    /// The profile at its end that is drawn in a sketch.
    pub fn sketch_profile(&self) -> Option<&ProfileRef> {
        match self {
            Self::Guided { profile, .. } | Self::Winglet { profile, .. } => profile.sketch(),
            _ => None,
        }
    }

    /// Whether it is made of more than its values: of curves or a profile of
    /// the design.
    pub fn needs_geometry(&self) -> bool {
        self.guides().is_some() || self.sketch_profile().is_some()
    }
}
