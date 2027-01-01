// SPDX-License-Identifier: MIT
//! Pipe: a circular, square or triangular section swept along a path,
//! solid or hollow, with the operations of an extrusion.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::effects::names_participants;
use super::extrude::{Operation, apply_operation, check_participants, participant_bodies};
use super::geom_ref::PathRef;
use super::mapping::map_params;
use super::path::{self, CurvePath};
use super::sweep::{PathExtent, ProfileAt, SweepPlace};
use super::{
    ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput, References,
    ToolUse, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::links::OccurrenceLink;
use crate::notice::FeatureError;
use crate::parameters::ParamId;
use crate::sweeps::{FOLDS_RESOLVED, PathCurve, PipeCorners, PipeSection, PipeSpec};
use crate::transform::Transform;
use mitcad_model_base::curves::end_tangents;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PipeDef<P = ParamId> {
    pub path: CurvePath,
    #[serde(default, skip_serializing_if = "is_circular")]
    pub section: PipeSection,
    /// The diameter of the circle, or of the circle round the square or
    /// the triangle (`sectionSize` in .f3d designs).
    pub size: P,
    /// Makes the pipe hollow with this wall inside the section (`isHollow`
    /// and `sectionThickness` in .f3d designs).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub thickness: Option<P>,
    #[serde(
        default = "PathExtent::full",
        skip_serializing_if = "PathExtent::is_full"
    )]
    pub extent: PathExtent<P>,
    pub operation: Operation,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub participants: Vec<BodyUid>,
    /// The joints at the path's sharp corners (mitcad#1448): `mitered`
    /// (left out) or `rounded`.
    #[serde(default, skip_serializing_if = "is_mitered")]
    pub corners: PipeCorners,
    /// The sketch, 3D sketch or curve feature of another component the
    /// path runs along (mitcad#5438), with the occurrence it was picked at
    /// (as a Curve on Face's `datum_links`): read in its component and
    /// moved into the pipe's coordinates by the placements at its point of
    /// the timeline. Left out for a path of the pipe's own component.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub datum_links: BTreeMap<FeatureUid, OccurrenceLink>,
    /// Keep Appearances of a join (mitcad#5765, as an extrusion's,
    /// mitcad#5763): where the join merges several existing bodies into
    /// one, the faces of the bodies merged into it keep their looks. Left
    /// out or false: the joined body shows its own look alone; the other
    /// operations bring no other body's faces.
    #[serde(default, skip_serializing_if = "is_false")]
    pub keep_appearances: bool,
}

fn is_circular(section: &PipeSection) -> bool {
    *section == PipeSection::Circular
}

fn is_mitered(corners: &PipeCorners) -> bool {
    *corners == PipeCorners::Mitered
}

impl<P> PipeDef<P> {
    pub const TYPE: &'static str = "pipe";
    pub const BASE_NAME: &'static str = "Pipe";

    map_params! {
        PipeDef {
            path: clone,
            section: copy,
            size: param,
            thickness: option,
            extent: map,
            operation: copy,
            participants: clone,
            corners: copy,
            datum_links: clone,
            keep_appearances: copy,
        }
    }
}

/// The largest wall a section takes: the radius of the circle inside it.
fn inner_radius(section: PipeSection, size: f64) -> f64 {
    let radius = size / 2.0;
    match section {
        PipeSection::Circular => radius,
        PipeSection::Square => radius * std::f64::consts::FRAC_1_SQRT_2,
        PipeSection::Triangular => radius / 2.0,
    }
}

fn check_sizes(section: PipeSection, size: f64, thickness: Option<f64>) -> Result<(), String> {
    if !(size > 0.0 && size.is_finite()) {
        return Err(format!(
            "the section size must be greater than zero, got {size}"
        ));
    }
    if let Some(t) = thickness {
        if !(t > 0.0 && t.is_finite()) {
            return Err(format!(
                "the wall thickness must be greater than zero, got {t}"
            ));
        }
        if t >= inner_radius(section, size) {
            return Err(format!(
                "the wall thickness {t} fills the section; it must be less than {}",
                inner_radius(section, size)
            ));
        }
    }
    Ok(())
}

/// Curves meeting at a smaller angle than this (radians) join smoothly:
/// the pipe shell takes no corner there either.
const CORNER_ANGLE: f64 = 1.0e-2;

/// Whether the directions `a` and `b` differ by more than [`CORNER_ANGLE`].
fn turns(a: [f64; 3], b: [f64; 3]) -> bool {
    match (mitcad_vec3::unit(a), mitcad_vec3::unit(b)) {
        (Some(a), Some(b)) => mitcad_vec3::dot(a, b) < CORNER_ANGLE.cos(),
        _ => false,
    }
}

/// The directions at the joint of `a` and `b`: the one arriving along `a`
/// and the one leaving along `b`, each curve taken the way the joint meets
/// it; none when either is a point or a closed curve.
fn joint_directions(a: &PathCurve, b: &PathCurve) -> Option<([f64; 3], [f64; 3])> {
    let (a0, a1) = path::curve_ends(&a.curve)?;
    let (b0, b1) = path::curve_ends(&b.curve)?;
    let (ta0, ta1) = end_tangents(&a.curve)?;
    let (tb0, tb1) = end_tangents(&b.curve)?;
    // The pair of ends that meet.
    let pairs = [
        (a1, b0, ta1, tb0),
        (a1, b1, ta1, mitcad_vec3::scale(tb1, -1.0)),
        (a0, b0, mitcad_vec3::scale(ta0, -1.0), tb0),
        (
            a0,
            b1,
            mitcad_vec3::scale(ta0, -1.0),
            mitcad_vec3::scale(tb1, -1.0),
        ),
    ];
    let mut best = pairs[0];
    for pair in pairs {
        if mitcad_vec3::distance(pair.0, pair.1) < mitcad_vec3::distance(best.0, best.1) {
            best = pair;
        }
    }
    Some((best.2, best.3))
}

/// The sharp corners of a path: the joints of its curves (the last to the
/// first on a closed path) where the path turns, each curve taken the way
/// the joint meets it.
fn corner_count(path: &[PathCurve], closed: bool) -> usize {
    let joint =
        |a: &PathCurve, b: &PathCurve| joint_directions(a, b).is_some_and(|(a, b)| turns(a, b));
    let mut count = path
        .windows(2)
        .filter(|pair| joint(&pair[0], &pair[1]))
        .count();
    if closed && path.len() > 1 && joint(&path[path.len() - 1], &path[0]) {
        count += 1;
    }
    count
}

/// How far a section of `size` reaches from the path towards the inside
/// of a bend (mitcad#1497). Along a path in one plane: half the circle's
/// diameter, half the square's side (its sides follow the plane) or half
/// the triangle's side (its base corners; its height lies along the
/// plane's normal). Along any other path the radius of the circle round
/// the section, as the section may turn any way.
fn section_reach(section: PipeSection, size: f64, planar: bool) -> f64 {
    match (section, planar) {
        (PipeSection::Circular, _) | (PipeSection::Square, true) => size / 2.0,
        (PipeSection::Square, false) => size * std::f64::consts::FRAC_1_SQRT_2,
        (PipeSection::Triangular, true) => size / 3.0_f64.sqrt(),
        (PipeSection::Triangular, false) => 2.0 * size / 3.0,
    }
}

/// Whether the path lies in one plane (a straight one too). A helix does
/// not; a spline does when its control points do.
fn is_planar(path: &[PathCurve]) -> bool {
    use mitcad_vec3::{cross, distance, dot, norm, sub, unit_above};
    let mut points: Vec<[f64; 3]> = Vec::new();
    for piece in path {
        match &piece.curve {
            Curve3::Point(p) => points.push(*p),
            Curve3::Line { start, end } => points.extend([*start, *end]),
            Curve3::Conic {
                center,
                normal,
                x_axis,
                major,
                minor,
                ..
            } => points.extend((0..4_i32).map(|k| {
                path::conic_point(
                    *center,
                    *normal,
                    *x_axis,
                    (*major, *minor),
                    f64::from(k) * std::f64::consts::FRAC_PI_2,
                )
            })),
            Curve3::Helix { .. } => return false,
            Curve3::BSpline { poles, .. } => points.extend(poles.iter().copied()),
        }
    }
    let Some(&origin) = points.first() else {
        return true;
    };
    let far = points
        .iter()
        .copied()
        .max_by(|a, b| distance(*a, origin).total_cmp(&distance(*b, origin)))
        .unwrap_or(origin);
    let size = distance(far, origin);
    let along = sub(far, origin);
    let normal = points
        .iter()
        .map(|p| cross(along, sub(*p, origin)))
        .max_by(|a, b| norm(*a).total_cmp(&norm(*b)))
        .and_then(|n| unit_above(n, 1.0e-9 * size * size));
    // All on one line: in any plane through it.
    let Some(normal) = normal else {
        return true;
    };
    points
        .iter()
        .all(|p| dot(sub(*p, origin), normal).abs() <= 1.0e-6 * size.max(1.0))
}

/// The smallest radius of curvature of a curve along its run; none for a
/// straight one (a point, a line, a spline of degree one: its kinks are
/// corners, not bends).
fn smallest_bend(curve: &Curve3) -> Option<f64> {
    match curve {
        Curve3::Point(_) | Curve3::Line { .. } => None,
        Curve3::Conic {
            major,
            minor,
            start,
            end,
            closed,
            ..
        } => {
            let (a, b) = (*major, *minor);
            let (t0, t1) = if *closed {
                (0.0, std::f64::consts::TAU)
            } else {
                (*start, *end)
            };
            if !(a > 0.0 && b > 0.0 && t0.is_finite() && t1.is_finite() && t0 <= t1) {
                return None;
            }
            // The radius is |r'|³ / (a b); |r'|² = a² sin² t + b² cos² t
            // runs one way between quarter turns, so its least value is at
            // an end of the arc or at a quarter turn inside it.
            let speed2 = |t: f64| (a * t.sin()).powi(2) + (b * t.cos()).powi(2);
            let quarter = std::f64::consts::FRAC_PI_2;
            let mut least = speed2(t0).min(speed2(t1));
            let mut k = (t0 / quarter).ceil();
            while k * quarter < t1 && k <= (t0 / quarter).ceil() + 8.0 {
                least = least.min(speed2(k * quarter));
                k += 1.0;
            }
            Some(least.powf(1.5) / (a * b))
        }
        Curve3::Helix { radius, pitch, .. } => {
            let (radius, rise) = (*radius, pitch / std::f64::consts::TAU);
            if radius > 0.0 {
                Some((radius * radius + rise * rise) / radius)
            } else {
                None
            }
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => spline_bend(*degree as usize, poles, weights, knots, false),
    }
}

/// The smallest radius of curvature of a B-spline, sampled inside each of
/// its knot spans (never across a knot, where a spline may kink).
/// `narrowed`: each span's tightest sample then narrowed down between the
/// samples beside it.
fn spline_bend(
    p: usize,
    poles: &[[f64; 3]],
    weights: &[f64],
    knots: &[f64],
    narrowed: bool,
) -> Option<f64> {
    use mitcad_vec3::{add, cross, norm, scale, sub};
    if p < 2 || poles.len() <= p || knots.len() != poles.len() + p + 1 {
        return None;
    }
    const SAMPLES: usize = 16;
    const NARROWINGS: usize = 40;
    let at = |t: f64| path::bspline_point(p, poles, weights, knots, t);
    let mut least = f64::INFINITY;
    for span in knots[p..=poles.len()].windows(2) {
        let (u0, width) = (span[0], span[1] - span[0]);
        if !(width > 0.0 && width.is_finite()) {
            continue;
        }
        let h = width * 1.0e-3;
        let radius = |t: f64| {
            let (before, here, after) = (at(t - h), at(t), at(t + h));
            let d1 = scale(sub(after, before), 0.5 / h);
            let d2 = scale(add(sub(after, here), sub(before, here)), 1.0 / (h * h));
            let (speed, turn) = (norm(d1), norm(cross(d1, d2)));
            if speed > 0.0 && turn > 0.0 {
                speed.powi(3) / turn
            } else {
                f64::INFINITY
            }
        };
        let step = width / SAMPLES as f64;
        let (mut tightest, mut place) = (f64::INFINITY, u0 + 0.5 * width);
        for k in 0..SAMPLES {
            let t = u0 + step * (k as f64 + 0.5);
            let found = radius(t);
            if found < tightest {
                (tightest, place) = (found, t);
            }
        }
        if narrowed && tightest.is_finite() {
            let mut low = (place - step).max(u0 + h);
            let mut high = (place + step).min(u0 + width - h);
            for _ in 0..NARROWINGS {
                let a = low + (high - low) / 3.0;
                let b = high - (high - low) / 3.0;
                if radius(a) < radius(b) {
                    high = b;
                } else {
                    low = a;
                }
            }
            tightest = tightest.min(radius((low + high) / 2.0));
        }
        least = least.min(tightest);
    }
    least.is_finite().then_some(least)
}

/// [`smallest_bend`], a spline's narrowed down between the samples: what the
/// largest section that fits is measured by.
fn tightest_bend(curve: &Curve3) -> Option<f64> {
    match curve {
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => spline_bend(*degree as usize, poles, weights, knots, true),
        other => smallest_bend(other),
    }
}

/// How long a straight piece of the path must be for the miters at its
/// ends (mitcad#1497): `reach` times the length of the difference of the
/// corners' leans. A corner turning by θ cuts the side of the pipe that
/// leans towards its other leg back from the corner by `x tan(θ/2)`, `x`
/// being how far the side lies from the path that way; the lean is that
/// leg's direction across the piece, `tan(θ/2)` long. None when the path
/// turns right back at an end.
fn miter_need(path: &[PathCurve], i: usize, closed: bool, reach: f64) -> Option<(f64, f64)> {
    use mitcad_vec3::{dot, norm, scale, sub, unit};
    let Curve3::Line { start, end } = &path[i].curve else {
        return None;
    };
    let along = unit(sub(*end, *start))?;
    let n = path.len();
    let before = if i > 0 {
        Some(&path[i - 1])
    } else if closed && n > 1 {
        Some(&path[n - 1])
    } else {
        None
    };
    let after = if i + 1 < n {
        Some(&path[i + 1])
    } else if closed && n > 1 {
        Some(&path[0])
    } else {
        None
    };
    // `other` across the piece over 1 + cos θ: tan(θ/2) long.
    let lean = |other: [f64; 3]| -> Option<[f64; 3]> {
        let other = unit(other)?;
        let cos = dot(other, along);
        if cos > CORNER_ANGLE.cos() {
            return Some([0.0; 3]);
        }
        if 1.0 + cos < 1.0e-9 {
            return None;
        }
        Some(scale(sub(other, scale(along, cos)), 1.0 / (1.0 + cos)))
    };
    let lean_before = match before.and_then(|b| joint_directions(b, &path[i])) {
        Some((arriving, _)) => lean(arriving)?,
        None => [0.0; 3],
    };
    let lean_after = match after.and_then(|a| joint_directions(&path[i], a)) {
        Some((_, leaving)) => lean(leaving)?,
        None => [0.0; 3],
    };
    let need = reach * norm(sub(lean_after, lean_before));
    Some((mitcad_vec3::distance(*start, *end), need))
}

/// A length for a message: at most three decimals, no trailing zeros.
pub(super) fn mm(value: f64) -> String {
    let text = format!("{value:.3}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// A length something has to stay below, for a message: as [`mm`], rounded
/// down, so that what it says fits.
fn mm_below(value: f64) -> String {
    mm((value * 1000.0 + 1.0e-6).floor() / 1000.0)
}

/// A place where the pipe folds through itself (mitcad#1497): a curve of
/// the path that bends tighter than the section reaches from it, or a
/// straight piece too short for the miters at its ends; the curve named
/// (`place`) with the numbers.
#[derive(Debug, Clone, PartialEq)]
enum Fold {
    Bend {
        radius: f64,
        place: String,
        reach: f64,
    },
    Short {
        place: String,
        length: f64,
        need: f64,
    },
}

impl Fold {
    /// The warning where the pipe was built folded or not at all.
    fn warning(&self) -> String {
        match self {
            Fold::Bend {
                radius,
                place,
                reach,
            } => format!(
                "the path bends with radius {} mm at {}; the pipe needs at least {} mm",
                mm(*radius),
                place,
                mm(*reach)
            ),
            Fold::Short {
                place,
                length,
                need,
            } => format!(
                "{} is {} mm long; the pipe's mitered corners need at least {} mm there",
                place,
                mm(*length),
                mm(*need)
            ),
        }
    }

    /// The same where the pipe is refused: what to change, with the
    /// `largest` size of the section that fits ([`Room::largest`]).
    fn refused(&self, largest: f64) -> String {
        let largest = mm_below(largest);
        match self {
            Fold::Bend {
                radius,
                place,
                reach,
            } => format!(
                "the path bends with radius {} mm at {}; the pipe needs at least {} mm; \
                 make Section Size smaller than {largest} mm",
                mm(*radius),
                place,
                mm(*reach)
            ),
            Fold::Short {
                place,
                length,
                need,
            } => format!(
                "{} is {} mm long; the pipe's mitered corners need at least {} mm there; \
                 make Section Size smaller than {largest} mm",
                place,
                mm(*length),
                mm(*need)
            ),
        }
    }

    /// The note where the geometry built the pipe in pieces there, fused
    /// into one solid (mitcad#1697).
    fn note(&self) -> String {
        match self {
            Fold::Bend {
                radius,
                place,
                reach,
            } => format!(
                "the path bends with radius {} mm at {}, tighter than the {} mm the pipe reaches; \
                 the pipe was built in pieces there, joined into one solid",
                mm(*radius),
                place,
                mm(*reach)
            ),
            Fold::Short {
                place,
                length,
                need,
            } => format!(
                "{} is {} mm long, shorter than the {} mm the pipe's mitered corners need; \
                 the pipe was built in pieces there, joined into one solid",
                place,
                mm(*length),
                mm(*need)
            ),
        }
    }
}

/// The folds of a refused pipe in one text, the last with the `largest` size
/// of the section that fits them all.
fn folds_refused(folds: &[Fold], largest: f64) -> String {
    let last = folds.len().saturating_sub(1);
    let said: Vec<String> = folds
        .iter()
        .enumerate()
        .map(|(i, fold)| {
            if i == last {
                fold.refused(largest)
            } else {
                fold.warning()
            }
        })
        .collect();
    said.join("; ")
}

/// The refusal of a pipe that its folds (`said`) stop.
fn not_built(said: &str) -> String {
    format!("the pipe could not be built: {said}")
}

/// The refusal of a pipe the geometry did not build (`error`), with the
/// likely cause, the folds of the path, and the `largest` size of the section
/// that fits (mitcad#8171). (mitcad#6957) Where the geometry says
/// that the section reaches the center of a bend, the folds say it with the
/// curve's name instead; without one of them (a pipe along a part of its
/// path, a section that ends at the center) the curve (`place`) is named
/// after the geometry's words.
fn refusal(
    error: String,
    folds: &[Fold],
    largest: impl Fn() -> f64,
    place: impl Fn() -> String,
) -> String {
    if !path::reaches_a_bend(&error) {
        return if folds.is_empty() {
            error
        } else {
            format!("{error}: {}", folds_refused(folds, largest()))
        };
    }
    if folds.iter().any(|fold| matches!(fold, Fold::Bend { .. })) {
        let said = folds_refused(folds, largest());
        let mut error = FeatureError::from_text(&error);
        let detail = format!("{}: {said}", error.agent_text());
        error.message = not_built(&said);
        return error.with_detail(detail).into();
    }
    let named = path::bend_named(&error, &place());
    if folds.is_empty() {
        FeatureError::from_text(&named)
            .suffixed("; make Section Size smaller")
            .into()
    } else {
        format!("{named}: {}", folds_refused(folds, largest()))
    }
}

/// The path a section runs along, for the size of the section that fits it
/// (mitcad#8171).
struct Room<'a> {
    pieces: &'a [PathCurve],
    /// The 3D Equation Curves the pieces come from ([`path::equation_sources`]).
    sources: Vec<Option<path::EquationSource>>,
    closed: bool,
    section: PipeSection,
    corners: PipeCorners,
    /// The part of the path the pipe covers; None for all of it.
    part: Option<path::SweptPart>,
    /// How far along a helix its turns are checked ([`overlapping_turns`]);
    /// None: not at all.
    turns: Option<f64>,
}

impl Room<'_> {
    /// The largest size of the section, `size` at most, that fits: every
    /// bend and mitered piece of a path covered whole ([`tight_bends`]),
    /// the distance of the path from itself and a helix's turns. A bend or
    /// a miter gives it at once, what the section reaches being in
    /// proportion to its size; a narrower section may meet the path nearer
    /// by, so the distances are looked at again until none is too small.
    fn largest(&self, size: f64) -> f64 {
        const STEPS: usize = 64;
        let mut largest = size;
        if self.part.is_none() {
            let reach = section_reach(self.section, size, is_planar(self.pieces));
            for (i, piece) in self.pieces.iter().enumerate() {
                if let Some(radius) = tightest_bend(&piece.curve) {
                    largest = largest.min(size * radius / reach);
                }
                if self.corners == PipeCorners::Mitered
                    && let Some((length, need)) = miter_need(self.pieces, i, self.closed, reach)
                    && need > length
                {
                    largest = largest.min(size * length / need);
                }
            }
        }
        let checked = super::path_meets::Checked::new(self.pieces, &self.sources);
        for _ in 0..STEPS {
            let width = 2.0 * inner_radius(self.section, largest);
            let near = path::near_pass(self.pieces, &self.sources, width, self.part)
                .map(|(near, _)| near.gap)
                .or_else(|| {
                    super::path_meets::near_pass(self.pieces, &checked, width, self.part)
                        .map(|passing| passing.near.gap)
                })
                .map(|gap| largest * gap / width);
            let turns = self.turns.and_then(|part| {
                self.pieces
                    .iter()
                    .filter_map(|piece| {
                        overlapping_turns(&piece.curve, part, self.section, largest)
                    })
                    .map(|overlap| overlap.largest)
                    .reduce(f64::min)
            });
            match near.into_iter().chain(turns).reduce(f64::min) {
                Some(fit) if fit < largest => largest = fit,
                _ => break,
            }
        }
        largest
    }
}

/// Where the path bends tighter than the section reaches from it, or a
/// straight piece is too short for the miters at its ends (mitcad#1497):
/// the pipe there folds through itself. One fold for each such curve of
/// the path, naming it (`place`) with the numbers.
fn tight_bends(
    path: &[PathCurve],
    closed: bool,
    section: PipeSection,
    size: f64,
    corners: PipeCorners,
    place: &dyn Fn(&PathCurve) -> String,
) -> Vec<Fold> {
    let reach = section_reach(section, size, is_planar(path));
    // Rounding errors of a bend or a piece drawn to the limit. (mitcad#6957)
    // A section that ends at the center of a bend within the tolerance of the
    // geometry (`kAxisTouch` in geometry/src/bend_reach.hpp) does not fold.
    let slack = 1.0e-9 * reach.max(1.0);
    let touch = slack.max(1.0e-6);
    let mut problems = Vec::new();
    for (i, piece) in path.iter().enumerate() {
        if let Some(radius) = smallest_bend(&piece.curve)
            && radius < reach - touch
        {
            problems.push(Fold::Bend {
                radius,
                place: place(piece),
                reach,
            });
        }
        // Rounded corners end the legs square at the corner: no miters.
        if corners == PipeCorners::Mitered
            && let Some((length, need)) = miter_need(path, i, closed, reach)
            && length < need - slack
        {
            problems.push(Fold::Short {
                place: place(piece),
                length,
                need,
            });
        }
    }
    problems
}

/// (mitcad#1788) Where the turns of a helix of the path lie closer to each
/// other than the section is wide: the pipe's turns pass through each
/// other. `gap`: how close the turns come (the least distance between
/// points of the helix half a turn to a turn and a half apart along it);
/// `largest`: the size of the section that just fits that gap; `near`: the
/// two points of the helix that close, in the middle of the swept part.
#[derive(Debug, Clone, PartialEq)]
struct TurnsOverlap {
    gap: f64,
    largest: f64,
    near: [[f64; 3]; 2],
}

impl TurnsOverlap {
    /// The refusal in words, the two points as its places; the points for
    /// agents in its detail.
    fn refusal(&self, size: f64) -> String {
        let said = format!(
            "the helix's turns lie {} mm apart, so a section of {} mm makes the pipe's turns pass \
             through each other; make Section Size smaller than {} mm or the helix's pitch larger",
            mm(self.gap),
            mm(size),
            mm_below(self.largest)
        );
        let point = |p: [f64; 3]| format!("({}, {}, {})", mm(p[0]), mm(p[1]), mm(p[2]));
        let detail = format!(
            "{said} (the turns come that close at {} and {})",
            point(self.near[0]),
            point(self.near[1])
        );
        crate::notice::FeatureError::new(said)
            .with_detail(detail)
            .with_places(self.near.map(crate::notice::NoticePlace::point))
            .text()
    }
}

/// (mitcad#3579) A path along a 3D Equation Curve (the curve, a Move's
/// moved copy of it or a sketch curve projected from either,
/// [`path::equation_sources`]) that comes closer to itself than the
/// section is wide, away from where it runs, without crossing: refused in
/// words before the geometry kernel is asked, as the pipe would pass
/// through itself there; the two nearest points are the places, the
/// numbers are sizes. The width is the diameter of the circle inside the
/// section ([`inner_radius`]), which the section holds however it is
/// turned about the path: two such tubes overlap as soon as their center
/// lines come closer than that. A crossing is
/// [`path::refuse_crossing`]'s; a bend tighter than the section is a
/// [`tight_bends`] fold. Along a part of the path (mitcad#3590) only that
/// part counts ([`Room::part`], [`path::swept_part`]): a pass beyond it is
/// no pipe's.
fn refuse_near_pass<K: Kernel>(
    ctx: &EvalContext<'_, K>,
    path_ref: &CurvePath,
    room: &Room<'_>,
    size: f64,
) -> Result<(), String> {
    let width = 2.0 * inner_radius(room.section, size);
    let Some((near, source)) = path::near_pass(room.pieces, &room.sources, width, room.part) else {
        // Any path, its pieces against each other (mitcad#5639).
        return refuse_path_near_pass(path_ref, room, size);
    };
    let said = format!(
        "the path comes within {} mm of itself, closer than the pipe's section of {} mm is \
         wide, so the pipe would pass through itself there; make Section Size smaller than {} mm \
         or keep the parts of the curve further apart",
        mm(near.gap),
        mm(size),
        mm_below(room.largest(size))
    );
    let point = |p: [f64; 3]| format!("({}, {}, {})", mm(p[0]), mm(p[1]), mm(p[2]));
    let detail = format!(
        "{said} ({} ({}) comes that close at {} and {})",
        ctx.feature_name(source.feature),
        source.feature,
        point(near.near[0]),
        point(near.near[1])
    );
    Err(crate::notice::FeatureError::new(said)
        .with_detail(detail)
        .with_places(near.near.map(crate::notice::NoticePlace::point))
        .text())
}

/// (mitcad#5639) [`refuse_near_pass`] for any path: where the part of
/// the path the pipe covers comes closer to itself than the circle inside
/// the section of `size` is wide, across its pieces or
/// along one of them ([`super::path_meets::near_pass`]; a 3D Equation
/// Curve's piece against itself is the curve's own check, a helix's turns
/// are [`overlapping_turns`]'). Refused in words with the two nearest
/// points as the places; a path whose Chain Selection added curves to the
/// picked ones says so ([`path::chain_added`]).
fn refuse_path_near_pass(path_ref: &CurvePath, room: &Room<'_>, size: f64) -> Result<(), String> {
    use super::path_meets::{Checked, near_pass};
    let pieces = room.pieces;
    let width = 2.0 * inner_radius(room.section, size);
    let checked = Checked::new(pieces, &room.sources);
    let Some(passing) = near_pass(pieces, &checked, width, room.part) else {
        return Ok(());
    };
    let near = passing.near;
    let said = if path::chain_added(path_ref, pieces) {
        format!(
            "the path comes within {} mm of itself, closer than the pipe's section of {} mm is \
             wide, so the pipe would pass through itself there: Chain Selection also took the \
             curves joined to the picked ones; turn it off to run the pipe along the picked \
             curves alone",
            mm(near.gap),
            mm(size)
        )
    } else {
        format!(
            "the path comes within {} mm of itself, closer than the pipe's section of {} mm is \
             wide, so the pipe would pass through itself there; make Section Size smaller than \
             {} mm or keep the parts of the path further apart",
            mm(near.gap),
            mm(size),
            mm_below(room.largest(size))
        )
    };
    let point = |p: [f64; 3]| format!("({}, {}, {})", mm(p[0]), mm(p[1]), mm(p[2]));
    let detail = format!(
        "{said} ({} come that close at {} and {})",
        path::piece_names(pieces, passing.pieces),
        point(near.near[0]),
        point(near.near[1])
    );
    Err(crate::notice::FeatureError::new(said)
        .with_detail(detail)
        .with_places(near.near.map(crate::notice::NoticePlace::point))
        .text())
}

/// Whether the turns of `curve`, a helix swept over the `part` of it from
/// its start (a fraction of its length), pass through each other under a
/// section of `size` (mitcad#1788). Only certain overlaps: the circle
/// inside the section, which the section holds however it is turned about
/// the path, swept along two turns closer than its diameter. Tighter turns
/// of the helix itself (a radius smaller than the section reaches) are
/// bends ([`smallest_bend`]); the next turn but one lies further than the
/// next.
fn overlapping_turns(
    curve: &Curve3,
    part: f64,
    section: PipeSection,
    size: f64,
) -> Option<TurnsOverlap> {
    use std::f64::consts::{PI, TAU};
    let Curve3::Helix {
        center,
        axis,
        x_axis,
        radius,
        pitch,
        start,
        end,
    } = curve
    else {
        return None;
    };
    let (r, rise) = (*radius, pitch.abs() / TAU);
    let span = (end - start).abs() * part;
    if !(r > 0.0 && rise > 0.0 && span.is_finite() && span > PI) {
        return None;
    }
    // Points of the helix `theta` apart along it (radians) lie this far
    // apart, wherever they are.
    let apart =
        |theta: f64| (4.0 * r * r * (theta / 2.0).sin().powi(2) + (rise * theta).powi(2)).sqrt();
    let (from, to) = (PI, span.min(3.0 * PI));
    // The least distance sampled, then narrowed down between the samples
    // beside it.
    const SAMPLES: u32 = 512;
    let step = (to - from) / f64::from(SAMPLES);
    let mut best = from;
    for k in 0..=SAMPLES {
        let theta = from + step * f64::from(k);
        if apart(theta) < apart(best) {
            best = theta;
        }
    }
    let (mut low, mut high) = ((best - step).max(from), (best + step).min(to));
    for _ in 0..80 {
        let a = low + (high - low) / 3.0;
        let b = high - (high - low) / 3.0;
        if apart(a) < apart(b) {
            high = b;
        } else {
            low = a;
        }
    }
    let theta = (low + high) / 2.0;
    let gap = apart(theta);
    // The width of the circle inside a section of size 1: the circle's
    // diameter, the square's side, two thirds of the triangle's height.
    let width = match section {
        PipeSection::Circular | PipeSection::Square => 1.0,
        PipeSection::Triangular => 2.0 / 3.0,
    };
    if width * size <= gap * (1.0 + 1.0e-9) {
        return None;
    }
    let first = *start + (span - theta) / 2.0;
    let at = |t: f64| path::helix_point(*center, *axis, *x_axis, (r, *pitch), t);
    Some(TurnsOverlap {
        gap,
        largest: gap / width,
        near: [at(first), at(first + theta)],
    })
}

impl FeatureInfo for PipeDef {
    fn references(&self) -> References {
        let mut references = References::default();
        self.path.add_references(&mut references);
        for body in &self.participants {
            references.body(*body);
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        check_participants(ctx, self.operation, &self.participants)?;
        self.path.check(ctx).map_err(|e| format!("path: {e}"))?;
        path::check_path_links(&self.datum_links, [&self.path])
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        self.extent.check_values(value)?;
        check_sizes(self.section, value(self.size), self.thickness.map(value))
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn new_component(&self) -> bool {
        self.operation == Operation::NewComponent
    }

    fn tool_use(&self) -> Option<ToolUse> {
        Some(ToolUse {
            operation: self.operation,
            participants: self.participants.clone(),
        })
    }

    fn keeps_merged_appearances(&self) -> bool {
        self.keep_appearances && self.operation == Operation::Join
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::by_operation(self.operation, &self.participants)
    }

    fn stored(&self) -> bool {
        true
    }

    fn names_its_bodies(&self) -> bool {
        names_participants(self.operation, &self.participants)
    }
}

impl<K: Kernel> Evaluate<K> for PipeDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let participants = participant_bodies(ctx, self.operation, &self.participants)?;
        let feature = ctx.uid;
        let tool = self.pipe_tool(ctx, feature, None)?;
        apply_operation(ctx, self.operation, participants, tool, "pipe")
    }

    /// The pipe of a pattern's copy built again along its path as the
    /// copy's values solve the path's sketch (mitcad#5891), moved by
    /// `placement`: a copy that steps a parameter of the sketch, or a table
    /// pattern's row (the context's `rebuild_tools`). Parallel arches whose
    /// feet a sketch keeps on a base circle change span copy by copy, the
    /// section the same. Other copies, and a path of edges, of a curve
    /// feature, of a 3D sketch or of another component's sketch, move the
    /// finished pipe.
    fn placed_tool(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        placement: &Transform,
    ) -> Option<Result<K::Shape, String>> {
        let of_sketch = matches!(
            self.path,
            CurvePath::Sketch(_)
                | CurvePath::Path(PathRef::SketchCurve { .. } | PathRef::SketchCurves { .. })
        );
        if !ctx.rebuild_tools || !of_sketch || !self.datum_links.is_empty() || !placement.is_rigid()
        {
            return None;
        }
        Some(self.pipe_tool(ctx, feature, Some(placement)))
    }
}

impl PipeDef {
    /// The pipe's tool, its faces named after `feature`; its path moved by
    /// `placement` where a pattern's copy builds it again (mitcad#5891).
    fn pipe_tool<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        placement: Option<&Transform>,
    ) -> Result<K::Shape, String> {
        let size = ctx.param(self.size)?;
        let thickness = self.thickness.map(|id| ctx.param(id)).transpose()?;
        check_sizes(self.section, size, thickness)?;
        // A path of another component (mitcad#5438), by its link.
        path::take_path_links(ctx, &self.datum_links);
        let mut path = self
            .path
            .resolve_linked(ctx)
            .map_err(|e| format!("path: {e}"))?;
        if let Some(placement) = placement {
            for piece in &mut path {
                piece.curve = super::rib::moved_curve(placement, &piece.curve);
            }
        }
        // A 3D Equation Curve that crosses itself (mitcad#3513).
        path::refuse_crossing(ctx, &self.path, &path, path::CrossingUse::PipePath)?;
        let closed = path::is_closed(&path);
        // The preview tells the panel whether the path has corners
        // (mitcad#1448), also when the pipe then fails.
        ctx.sweep_place = Some(SweepPlace {
            closed,
            profile_at: if closed {
                ProfileAt::Inside
            } else {
                ProfileAt::Start
            },
            corners: corner_count(&path, closed),
            start_tip: false,
            end_tip: false,
        });
        // The section starts the path, so only a closed path has a part
        // before it.
        let (extent1, extent2) = match &self.extent {
            PathExtent::Partial {
                fraction2: Some(_), ..
            } if !closed => {
                return Err("only a pipe along a closed path has a second fraction".to_owned());
            }
            extent => extent.fractions(ctx, true)?,
        };
        // One that comes closer to itself than the section is wide
        // (mitcad#3579): along a part of the path, only that part
        // (mitcad#3590), from the section at the path's start.
        let part = (!self.extent.is_full()).then(|| {
            let length: f64 = path::piece_lengths(&path).iter().sum();
            path::swept_part(length, closed, 0.0, extent1, extent2)
        });
        // (mitcad#1788) A helix whose turns lie closer than the section is
        // wide: refused at once, before the geometry joins the turns that
        // pass through each other (minutes, and a ribbed sleeve, not a
        // pipe along the helix). A lone helix as far as the pipe runs
        // along it, a helix among other curves along the whole path.
        let turns = match (path.len(), &self.extent) {
            (1, _) => Some(extent1),
            (_, PathExtent::Full) => Some(1.0),
            _ => None,
        };
        let room = Room {
            pieces: &path,
            sources: path::equation_sources(ctx, &self.path, &path),
            closed,
            section: self.section,
            corners: self.corners,
            part,
            turns,
        };
        refuse_near_pass(ctx, &self.path, &room, size)?;
        if let Some(part) = turns {
            for piece in &path {
                if let Some(mut overlap) = overlapping_turns(&piece.curve, part, self.section, size)
                {
                    overlap.largest = overlap.largest.min(room.largest(size));
                    return Err(overlap.refusal(size));
                }
            }
        }
        // A bend tighter than the section, or miters that overlap
        // (mitcad#1497): checked along the whole path only, as a part of
        // it may leave the place out.
        let bends = if self.extent.is_full() {
            let names: &EvalContext<'_, K> = ctx;
            let place = |piece: &PathCurve| self.place(names, piece);
            tight_bends(&path, closed, self.section, size, self.corners, &place)
        } else {
            Vec::new()
        };
        let spec = PipeSpec {
            feature,
            path: &path,
            extent1,
            extent2,
            section: self.section,
            size,
            thickness,
            corners: self.corners,
        };
        let tool = match ctx.kernel.pipe(&spec) {
            Ok(tool) => tool,
            Err(e) => {
                let names: &EvalContext<'_, K> = ctx;
                return Err(refusal(
                    e.to_string(),
                    &bends,
                    || room.largest(size),
                    || self.path.curve_in_words(names),
                ));
            }
        };
        // (mitcad#1697) Where the pipe passes through itself, the geometry
        // builds it in pieces fused into one solid and says so: the folds
        // are notes then. Where it could not, they stay warnings.
        let resolved = ctx
            .kernel
            .infos(&tool)
            .iter()
            .any(|info| info == FOLDS_RESOLVED);
        // (mitcad#8171) A round section that reaches past the center of a
        // bend passes through itself for certain, which the geometry's own
        // check of the solid does not tell. Along open edges, which the
        // panel takes since then, such a pipe is refused; along other paths
        // it stays with its warning, as saved designs hold such bodies.
        if !resolved
            && self.section == PipeSection::Circular
            && self.along_open_edges()
            && bends.iter().any(|fold| matches!(fold, Fold::Bend { .. }))
        {
            return Err(not_built(&folds_refused(&bends, room.largest(size))));
        }
        if resolved && bends.is_empty() {
            ctx.inform(FOLDS_RESOLVED);
        }
        for bend in bends {
            if resolved {
                ctx.inform(bend.note());
            } else {
                ctx.warn(bend.warning());
            }
        }
        Ok(tool)
    }

    /// Whether the path has free edges of a surface body.
    fn along_open_edges(&self) -> bool {
        matches!(
            &self.path,
            CurvePath::Path(PathRef::Edges { openings, .. }) if !openings.is_empty()
        )
    }

    /// A curve of the path for a message a person reads
    /// ([`CurvePath::curve_in_words`]).
    fn place<K: Kernel>(&self, ctx: &EvalContext<'_, K>, _piece: &PathCurve) -> String {
        self.path.curve_in_words(ctx)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(name: &str, a: [f64; 3], b: [f64; 3]) -> PathCurve {
        PathCurve {
            name: name.to_owned(),
            curve: Curve3::Line { start: a, end: b },
        }
    }

    fn conic(major: f64, minor: f64, start: f64, end: f64, closed: bool) -> Curve3 {
        Curve3::Conic {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major,
            minor,
            start,
            end,
            closed,
        }
    }

    fn close(a: f64, b: f64, tolerance: f64) -> bool {
        (a - b).abs() <= tolerance
    }

    #[test]
    fn bends_of_arcs_ellipses_helices_and_splines() {
        // A circular arc: its radius.
        let arc = smallest_bend(&conic(3.0, 3.0, 0.2, 1.4, false)).unwrap();
        assert!(close(arc, 3.0, 1e-12), "{arc}");
        // An ellipse 10 by 4: b²/a = 1.6 at the ends of its major axis,
        // also for an arc across one of them; an arc between them bends
        // least tightly at its end nearer one.
        let full = smallest_bend(&conic(10.0, 4.0, 0.0, 0.0, true)).unwrap();
        assert!(close(full, 1.6, 1e-12), "{full}");
        let across = smallest_bend(&conic(10.0, 4.0, -0.5, 0.5, false)).unwrap();
        assert!(close(across, 1.6, 1e-12), "{across}");
        let between = smallest_bend(&conic(10.0, 4.0, 0.3, 1.0, false)).unwrap();
        let speed2 = 100.0 * 0.3_f64.sin().powi(2) + 16.0 * 0.3_f64.cos().powi(2);
        assert!(close(between, speed2.powf(1.5) / 40.0, 1e-12), "{between}");
        // A helix of radius 4 rising 3 a radian: (16 + 9) / 4.
        let helix = Curve3::Helix {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            radius: 4.0,
            pitch: 3.0 * std::f64::consts::TAU,
            start: 0.0,
            end: 20.0,
        };
        assert!(close(smallest_bend(&helix).unwrap(), 6.25, 1e-12));
        // A quarter circle of radius 7 as a rational quadratic spline.
        let quarter = Curve3::BSpline {
            degree: 2,
            poles: vec![[7.0, 0.0, 0.0], [7.0, 7.0, 0.0], [0.0, 7.0, 0.0]],
            weights: vec![1.0, std::f64::consts::FRAC_1_SQRT_2, 1.0],
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        };
        let bend = smallest_bend(&quarter).unwrap();
        assert!(close(bend, 7.0, 1e-4), "{bend}");
        // Straight: lines and splines of degree one.
        let polyline = Curve3::BSpline {
            degree: 1,
            poles: vec![[0.0; 3], [5.0, 0.0, 0.0], [5.0, 5.0, 0.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.5, 1.0, 1.0],
        };
        assert_eq!(smallest_bend(&polyline), None);
        assert_eq!(
            smallest_bend(&line("c1", [0.0; 3], [1.0, 0.0, 0.0]).curve),
            None
        );
    }

    #[test]
    fn miters_need_room_on_a_short_piece() {
        // An L chamfered 2 mm back from its corner: the chamfer turns 45°
        // at each end, each miter cutting 5 tan(22.5°) back on the inside.
        let path = [
            line("c1", [0.0; 3], [38.0, 0.0, 0.0]),
            line("c3", [38.0, 0.0, 0.0], [40.0, 2.0, 0.0]),
            line("c2", [40.0, 2.0, 0.0], [40.0, 30.0, 0.0]),
        ];
        let (length, need) = miter_need(&path, 1, false, 5.0).unwrap();
        assert!(close(length, 8.0_f64.sqrt(), 1e-12), "{length}");
        let tan = (std::f64::consts::PI / 8.0).tan();
        assert!(close(need, 10.0 * tan, 1e-12), "{need}");
        // The first piece has only the corner at its end.
        let (_, need) = miter_need(&path, 0, false, 5.0).unwrap();
        assert!(close(need, 5.0 * tan, 1e-12), "{need}");
        let place = |piece: &PathCurve| piece.name.clone();
        let said: Vec<String> = tight_bends(
            &path,
            false,
            PipeSection::Circular,
            10.0,
            PipeCorners::Mitered,
            &place,
        )
        .iter()
        .map(Fold::warning)
        .collect();
        assert_eq!(
            said,
            ["c3 is 2.828 mm long; the pipe's mitered corners need at least 4.142 mm there"]
        );
        let said = tight_bends(
            &path,
            false,
            PipeSection::Circular,
            10.0,
            PipeCorners::Rounded,
            &place,
        );
        assert!(said.is_empty(), "{said:?}");
        // A jog (an S): the two miters lean the same way on the piece,
        // one cutting where the other adds; any length will do.
        let jog = [
            line("c1", [0.0; 3], [10.0, 0.0, 0.0]),
            line("c2", [10.0, 0.0, 0.0], [12.0, 2.0, 0.0]),
            line("c3", [12.0, 2.0, 0.0], [22.0, 2.0, 0.0]),
        ];
        let (_, need) = miter_need(&jog, 1, false, 5.0).unwrap();
        assert!(close(need, 0.0, 1e-12), "{need}");
    }

    #[test]
    fn a_closed_circle_tighter_than_the_section_warns() {
        let path = [PathCurve {
            name: "c1".to_owned(),
            curve: conic(3.0, 3.0, 0.0, std::f64::consts::TAU, true),
        }];
        let place = |piece: &PathCurve| format!("Sketch1's {}", piece.name);
        let said: Vec<String> = tight_bends(
            &path,
            true,
            PipeSection::Circular,
            10.0,
            PipeCorners::Mitered,
            &place,
        )
        .iter()
        .map(Fold::warning)
        .collect();
        assert_eq!(
            said,
            ["the path bends with radius 3 mm at Sketch1's c1; the pipe needs at least 5 mm"]
        );
        // Built in pieces by the geometry (mitcad#1697): a note.
        let fold = tight_bends(
            &path,
            true,
            PipeSection::Circular,
            10.0,
            PipeCorners::Mitered,
            &place,
        );
        assert_eq!(
            fold[0].note(),
            "the path bends with radius 3 mm at Sketch1's c1, tighter than the 5 mm the pipe \
             reaches; the pipe was built in pieces there, joined into one solid"
        );
        // A square of side 5 reaches 2.5 mm from a path in its plane.
        let said = tight_bends(
            &path,
            true,
            PipeSection::Square,
            5.0,
            PipeCorners::Mitered,
            &place,
        );
        assert!(said.is_empty(), "{said:?}");
    }

    #[test]
    fn reaches_of_sections_in_and_out_of_a_plane() {
        let flat = [
            line("c1", [0.0; 3], [10.0, 0.0, 0.0]),
            line("c2", [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
        ];
        let bent = [
            line("c1", [0.0; 3], [10.0, 0.0, 0.0]),
            line("c2", [10.0, 0.0, 0.0], [10.0, 10.0, 0.0]),
            line("c3", [10.0, 10.0, 0.0], [10.0, 10.0, 10.0]),
        ];
        assert!(is_planar(&flat));
        assert!(!is_planar(&bent));
        assert!(is_planar(&[line("c1", [0.0; 3], [1.0, 2.0, 3.0])]));
        assert_eq!(section_reach(PipeSection::Circular, 10.0, false), 5.0);
        assert_eq!(section_reach(PipeSection::Square, 10.0, true), 5.0);
        assert!(close(
            section_reach(PipeSection::Square, 10.0, false),
            50.0_f64.sqrt(),
            1e-12
        ));
        // An equilateral triangle 9 high: sides of 6√3, the circle round
        // it of radius 6.
        assert!(close(
            section_reach(PipeSection::Triangular, 9.0, true),
            3.0 * 3.0_f64.sqrt(),
            1e-12
        ));
        assert_eq!(section_reach(PipeSection::Triangular, 9.0, false), 6.0);
    }

    /// A helix of radius 10 about z rising 5 a turn, `turns` turns.
    fn helix(turns: f64) -> Curve3 {
        Curve3::Helix {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            radius: 10.0,
            pitch: 5.0,
            start: 0.0,
            end: turns * std::f64::consts::TAU,
        }
    }

    #[test]
    fn turns_closer_than_the_section_overlap() {
        // (mitcad#1788) Four turns rising 5 a turn: the turns come closest
        // a little less than a turn apart along the helix, 5 cos α apart
        // (α the helix's angle, tan α = 5 / 20π), closer than a section of
        // 8 is wide.
        let cos = 1.0 / (1.0 + (5.0 / (20.0 * std::f64::consts::PI)).powi(2)).sqrt();
        let overlap = overlapping_turns(&helix(4.0), 1.0, PipeSection::Circular, 8.0).unwrap();
        assert!(close(overlap.gap, 5.0 * cos, 1e-4), "{overlap:?}");
        assert!(close(overlap.largest, overlap.gap, 1e-12), "{overlap:?}");
        // The two points are that far apart, one on each of two turns, in
        // the middle of the helix (10 mm up).
        let [a, b] = overlap.near;
        assert!(close(mitcad_vec3::distance(a, b), overlap.gap, 1e-9));
        assert!(close((a[2] + b[2]) / 2.0, 10.0, 1e-9), "{a:?} {b:?}");
        assert!(close(b[2] - a[2], 5.0, 0.05), "{a:?} {b:?}");
        assert_eq!(
            FeatureError::from_text(&overlap.refusal(8.0)).message,
            "the helix's turns lie 4.984 mm apart, so a section of 8 mm makes the pipe's turns \
             pass through each other; make Section Size smaller than 4.984 mm or the helix's \
             pitch larger"
        );
        // A section of 2 fits between the turns.
        assert_eq!(
            overlapping_turns(&helix(4.0), 1.0, PipeSection::Circular, 2.0),
            None
        );
        // The circle inside a square is as wide as its side: a square of
        // side 4.9 may pass between the turns (its corners turned away from
        // them), one of side 5 is refused. A triangle's circle is two
        // thirds of its height wide: one 7 high passes, one 8 high is
        // refused, as is any higher than 1.5 times the gap.
        let square = overlapping_turns(&helix(4.0), 1.0, PipeSection::Square, 5.0).unwrap();
        assert!(close(square.largest, overlap.gap, 1e-12));
        assert_eq!(
            overlapping_turns(&helix(4.0), 1.0, PipeSection::Square, 4.9),
            None
        );
        let triangle = overlapping_turns(&helix(4.0), 1.0, PipeSection::Triangular, 8.0).unwrap();
        assert!(close(triangle.largest, overlap.gap * 1.5, 1e-9));
        assert_eq!(
            overlapping_turns(&helix(4.0), 1.0, PipeSection::Triangular, 7.0),
            None
        );
        // Less than a turn, also as the part of four turns a pipe runs
        // along: no turn before to pass through.
        for (turns, part) in [(0.75, 1.0), (4.0, 0.2)] {
            assert_eq!(
                overlapping_turns(&helix(turns), part, PipeSection::Circular, 8.0),
                None
            );
        }
    }

    #[test]
    fn the_largest_section_fits_the_bends_and_the_distances() {
        // (mitcad#8171) A U of legs 30 mm apart, its corners rounded with 3 mm:
        // 40 mm is too wide for the legs' distance, and the 30 mm that fit
        // between them still too wide for the roundings: 6 mm.
        let round = |center: [f64; 3], start: f64| PathCurve {
            name: "arc".to_owned(),
            curve: Curve3::Conic {
                center,
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: 3.0,
                minor: 3.0,
                start,
                end: start + std::f64::consts::FRAC_PI_2,
                closed: false,
            },
        };
        let hairpin = [
            line("c1", [0.0; 3], [37.0, 0.0, 0.0]),
            round([37.0, 3.0, 0.0], -std::f64::consts::FRAC_PI_2),
            line("c2", [40.0, 3.0, 0.0], [40.0, 27.0, 0.0]),
            round([37.0, 27.0, 0.0], 0.0),
            line("c3", [37.0, 30.0, 0.0], [0.0, 30.0, 0.0]),
        ];
        let largest = |pieces: &[PathCurve], size: f64| {
            Room {
                pieces,
                sources: vec![None; pieces.len()],
                closed: false,
                section: PipeSection::Circular,
                corners: PipeCorners::Mitered,
                part: None,
                turns: None,
            }
            .largest(size)
        };
        let fits = largest(&hairpin, 40.0);
        assert!(close(fits, 6.0, 1e-9), "{fits}");
        assert_eq!(mm_below(fits), "6");
        // The parabola y = x², whose bend of 0.5 mm lies between two of the
        // samples: 1 mm, not the 1.02 mm of the sample beside it.
        let parabola = [PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::BSpline {
                degree: 2,
                poles: vec![[-1.0, 1.0, 0.0], [0.0, -1.0, 0.0], [1.0, 1.0, 0.0]],
                weights: Vec::new(),
                knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
            },
        }];
        let fits = largest(&parabola, 8.0);
        assert!(close(fits, 1.0, 1e-4), "{fits}");
    }
}
