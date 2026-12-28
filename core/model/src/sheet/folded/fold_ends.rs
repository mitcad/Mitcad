// SPDX-License-Identifier: MIT
//! How a Fold's bend meets the material past an end of its line where the
//! line reaches the outline (mitcad#4595).
//!
//! Where material within the bend's reach crosses the normal through such
//! an end (an `Outline` end, mitcad#1424), the bend runs on past the end,
//! bounded by the outline. It runs on only as far as that material goes
//! before the outline closes across the bend ([`RunOn::Through`]): material
//! that comes into the bend's reach again further on (another wall of the
//! blank beyond a relief notch, across the line's continuation) is not this
//! bend's. Where the material within reach runs on past the end and joins
//! material across the line's continuation before the outline closes (a
//! wall beside a slot past the end, a corner notch narrower than the bend),
//! the bend ends at the line's end and a tear separates it from that
//! material ([`RunOn::Tear`]): a slit the tear clearance wide, as a Tear
//! bend relief cuts (mitcad#4052).
//!
//! The material past the bend's extent goes with the side it is joined to:
//! the moving side's tool takes everything past the extent
//! ([`moving_tool`]), and its regions that do not reach the bend's moving
//! tangent line stay with the fixed side ([`keep_moving`]).

use super::*;
use crate::sheet::BoundedCurve2Ext;

/// The moving side's seam line of a fold's moving tool (the generated curve
/// `53` of the fold, from the bend's first number `curves` on: the bend's
/// moving tangent line within its extent).
pub(super) const SEAM: u32 = 53;

/// The moving tool's lines across the fold line's continuation on the
/// fixed side, past the bend's extent at its start and its end: moving
/// material that reaches them is joined to the fixed side around the end.
const AROUND: [u32; 2] = [55, 60];

/// The refusal of a fold whose moving material runs on past an end of its
/// line into its fixed side.
pub(super) const AROUND_REFUSAL: &str = "Past an end of the Bend Line, the material on its \
     moving side runs on around the end into its fixed side, so the two sides cannot fold apart. \
     Cut a relief from the end of the line to the outline, or draw the line to where the sides \
     part.";

/// The refusal of a fold whose line has no material of its panel on one
/// side ([`no_material_beside`]), for the fixed side and the moving side.
const NO_MATERIAL: [&str; 2] = [
    "The Bend Line runs along an edge of the face or outside it: the face has no material on \
     the line's fixed side to stay in place. Draw the line across the face (a Face made from \
     the outline without its bend lines), or bend along that edge with Bend.",
    "The Bend Line runs along an edge of the face or outside it: the face has no material on \
     the line's moving side to fold. Draw the line across the face (a Face made from the \
     outline without its bend lines), or bend along that edge with Bend.",
];

/// The refusal of a fold line `width` long that has no material of the
/// panel beside it on its fixed or its moving side anywhere along it (a
/// line drawn along an edge of the face, such as the seam between two
/// regions of a Face that the bend lines divide, or outside the face), from
/// `swapped` as [`run_on`] takes it; none for a line with material on both
/// sides somewhere (across holes and cut windows too).
pub(super) fn no_material_beside(
    swapped: &[MaterialRegion],
    width: f64,
) -> Result<Option<String>, String> {
    // The material beside the line changes only at the boundary's points
    // and crossings of the line: probed between each two along it.
    let mut stops: Vec<f64> = stops_along(swapped, &[0.0])?
        .into_iter()
        .filter(|v| *v > 0.0 && *v < width)
        .chain([0.0, width])
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() <= TOLERANCE);
    let mut beside = [false, false];
    for pair in stops.windows(2) {
        let across = super::develop::chord(swapped, 0.5 * (pair[0] + pair[1]))?;
        beside[0] |= across
            .iter()
            .any(|c| c[0] < -TOLERANCE && c[1] > -TOLERANCE);
        beside[1] |= across.iter().any(|c| c[0] < TOLERANCE && c[1] > TOLERANCE);
    }
    Ok(beside
        .iter()
        .position(|side| !side)
        .map(|side| NO_MATERIAL[side].to_string()))
}

/// The axial coordinates (the first of `swapped`'s swapped coordinates)
/// where what lies across a fold line can change: of the boundary's points
/// (lines at their ends, curves at 64 points each) and of its crossings of
/// the lines `u = across` (straight between those points), unsorted.
fn stops_along(swapped: &[MaterialRegion], across: &[f64]) -> Result<Vec<f64>, String> {
    let mut stops = Vec::new();
    for edge in swapped.iter().flat_map(|r| &r.loops).flat_map(|l| &l.edges) {
        let (t0, t1) = (edge.curve.range.first, edge.curve.range.last);
        let n: u32 = if matches!(edge.curve.geometry, SegmentGeometry::Line { .. }) {
            1
        } else {
            64
        };
        let points = (0..=n)
            .map(|i| {
                edge.curve
                    .point(t0 + (t1 - t0) * f64::from(i) / f64::from(n))
            })
            .collect::<Result<Vec<_>, String>>()?;
        stops.extend(points.iter().map(|p| p[0]));
        for pair in points.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            for u in across {
                if (a[1] - u) * (b[1] - u) < 0.0 {
                    stops.push(a[0] + (b[0] - a[0]) * (u - a[1]) / (b[1] - a[1]));
                }
            }
        }
    }
    Ok(stops)
}

/// How a fold's bend meets the material past an `Outline` end of its line.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum RunOn {
    /// The outline closes across the bend past the end: the bend runs on to
    /// it. `Some(d)`: material comes into the bend's reach again further
    /// on, and the bend's extent ends `d` past the line's end, halfway
    /// between; `None`: none does, and the extent runs on as the panel's.
    Through(Option<f64>),
    /// The material within reach runs on and meets material across the
    /// line's continuation first: the bend ends at the line's end, torn
    /// from that material.
    Tear,
}

/// How the bend runs on past the end of a fold line at the axial
/// coordinate `at` (`outward` the sign of the axial direction past it),
/// from `swapped`: the panel's regions in the fold's operation frame with
/// its axes swapped, so that [`super::develop::chord`] at an axial
/// coordinate gives the material's intervals across the line (`u`, `0` on
/// the line, the moving side positive). The bend's reach across the line is
/// `tangent` to `far`.
///
/// What lies within the bend's reach changes only at the axial coordinates
/// of the boundary's points (lines at their ends, curves at 64 points each)
/// and where the boundary crosses the line's continuation or a tangent
/// line; each interval between them is probed at its middle, walking
/// outward from the end.
pub(super) fn run_on(
    swapped: &[MaterialRegion],
    at: f64,
    outward: f64,
    tangent: f64,
    far: f64,
) -> Result<RunOn, String> {
    let mut stops: Vec<f64> = stops_along(swapped, &[tangent, 0.0, far])?
        .into_iter()
        .map(|v| outward * (v - at))
        .filter(|d| *d > TOLERANCE)
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() <= TOLERANCE);
    // Past the last point there is no material: the walk ends there.
    stops.push(stops.last().copied().unwrap_or(0.0) + 1.0);
    let mut previous = 0.0;
    let mut closed: Option<f64> = None;
    for d in stops {
        let across = super::develop::chord(swapped, at + outward * 0.5 * (previous + d))?;
        let within = across
            .iter()
            .any(|c| c[0] < far - TOLERANCE && c[1] > tangent + TOLERANCE);
        if let Some(c) = closed {
            if within {
                return Ok(RunOn::Through(Some(0.5 * (c + previous))));
            }
        } else if !within {
            closed = Some(previous);
        } else if across.iter().any(|c| c[0] < -TOLERANCE && c[1] > TOLERANCE) {
            return Ok(RunOn::Tear);
        }
        previous = d;
    }
    Ok(RunOn::Through(None))
}

/// The moving side's trim tool of a fold in its operation frame (`u`
/// across the line, the moving side positive; `v` along it), for a bend
/// whose extent stops short of the panel's past an end: past `lower` (the
/// bend's extent starts at `lower[0]`, the material past it at
/// `lower[1]`, the same or a tear clearance further) and past `upper`
/// likewise, the tool takes everything across the panel (`inner` to
/// `outside`); within the extent, what lies past the moving tangent line
/// `far`. Its line along `far` within the extent is the fold's seam line
/// ([`SEAM`]), as on the rectangle `[far, low]..[outside, high]` it is
/// without either; its other lines have curves of their own. The curves are
/// numbered from `curves` on (100 for each bend of the feature before it).
#[allow(clippy::too_many_arguments)]
pub(super) fn moving_tool(
    feature: FeatureUid,
    curves: u32,
    tangent: f64,
    far: f64,
    inner: f64,
    outside: f64,
    low: f64,
    high: f64,
    lower: Option<[f64; 2]>,
    upper: Option<[f64; 2]>,
) -> Result<MaterialRegion, String> {
    // Each corner, counter-clockwise, with the slot of the line leaving it.
    let mut corners: Vec<([f64; 2], u32)> = vec![
        (
            if lower.is_some() {
                [inner, low]
            } else {
                [far, low]
            },
            50,
        ),
        ([outside, low], 51),
        ([outside, high], 52),
    ];
    match upper {
        Some([extent, past]) => corners.extend([
            ([inner, high], 54),
            ([inner, past], 55),
            ([tangent, past], 56),
            ([far, past], 57),
            ([far, extent], SEAM),
        ]),
        None => corners.push(([far, high], SEAM)),
    }
    if let Some([extent, past]) = lower {
        corners.extend([
            ([far, extent], 58),
            ([far, past], 59),
            ([tangent, past], 60),
            ([inner, past], 61),
        ]);
    }
    let segments = corners
        .iter()
        .zip(corners.iter().cycle().skip(1))
        .filter(|((a, _), (b, _))| (a[0] - b[0]).hypot(a[1] - b[1]) > TOLERANCE)
        .map(|((start, slot), (end, _))| SheetSegment {
            id: SheetCurveId::Generated {
                feature,
                slot: curves + *slot,
            },
            geometry: SegmentGeometry::Line {
                start: *start,
                end: *end,
            },
        })
        .collect();
    MaterialRegion::from_legacy(&SheetRegion {
        loops: vec![SheetLoop { segments }],
    })
}

/// Keeps, of the moving domain `domain` that [`moving_tool`] trimmed, the
/// regions that reach the bend's moving tangent line (a seam line of the
/// fold `feature`, its curves numbered from `curves` on), and gives them:
/// the others are material past the bend's extent that the fixed side
/// holds. A kept region that reaches across the line's continuation into
/// the fixed side is refused.
pub(super) fn keep_moving(
    state: &mut SheetState,
    domain: SheetDomainRef,
    feature: FeatureUid,
    curves: u32,
) -> Result<Vec<MaterialRegion>, String> {
    let has = |region: &MaterialRegion, slot: u32| {
        let curve = generated(feature, curves + slot).curve;
        region
            .loops
            .iter()
            .flat_map(|l| &l.edges)
            .any(|e| e.piece.curve == curve)
    };
    let patch = state
        .charts
        .iter_mut()
        .find(|p| p.domain == domain)
        .ok_or("a fold's material domain is unavailable")?;
    patch.regions.retain(|r| has(r, SEAM));
    if patch
        .regions
        .iter()
        .any(|r| AROUND.iter().any(|slot| has(r, *slot)))
    {
        return Err(AROUND_REFUSAL.into());
    }
    Ok(patch.regions.clone())
}

#[cfg(test)]
#[path = "fold_ends_tests.rs"]
mod tests;
