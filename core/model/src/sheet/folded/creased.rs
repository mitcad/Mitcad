// SPDX-License-Identifier: MIT
//! Fold along a curved line (mitcad#6787): a flat sheet of board folded by
//! one angle along an open, smooth chain of sketch lines and arcs from edge
//! to edge.
//!
//! The sheet keeps its one chart, the drawn blank; the fold gives it the
//! embedding of a creased sheet ([`CreasedEmbedding`]). Its solid is worked
//! out here face by face and built by the kernel as given
//! ([`crate::kernel::Kernel::exact_body`]):
//!
//! - this module reads the line, says why a sheet or a line cannot be
//!   folded, and publishes the sheet;
//! - `creased_blank` lays the blank on the line's rulings and refuses what
//!   would run into itself;
//! - `creased_body` makes the faces.
//!
//! Unfold lays the whole sheet flat (its chart in the plane it was drawn
//! in) and Refold gives it the fold back, both by the chart, as for the
//! other curved sheets (`develop`).

use super::creased_blank::Blank;
use super::*;
use crate::features::sheet_folded::{SheetFoldDef, StationarySide};
use crate::ids::EntityUid;
use crate::notice::{FeatureError, NoticePlace};
use crate::sheet::process::SheetProcess;
use crate::sketch::geometry::Curve2;
use crate::sketch::solve::Solved;
use mitcad_vec3::{dot, sub, vec2};

type P2 = [f64; 2];

/// Ends of the line's curves this near are joined (mm).
const JOINED: f64 = 1e-5;
/// Curves that meet turned by no more run smoothly into each other
/// (radians).
const SMOOTH: f64 = 1e-5;

/// Why a sheet is not folded along its line: in words, with the places of
/// it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Refusal {
    pub said: String,
    pub places: Vec<NoticePlace>,
    /// For agents.
    pub detail: Option<String>,
}

impl Refusal {
    pub fn new(said: impl Into<String>, places: Vec<NoticePlace>) -> Self {
        Self {
            said: said.into(),
            places,
            detail: None,
        }
    }

    pub fn plain(said: impl Into<String>) -> Self {
        Self::new(said, Vec::new())
    }

    pub fn detailed(mut self, detail: String) -> Self {
        self.detail = Some(detail);
        self
    }

    pub fn text(self) -> String {
        let detail = self.detail.map(|d| format!("{} ({d})", self.said));
        let error = FeatureError::new(self.said).with_places(self.places);
        match detail {
            Some(detail) => error.with_detail(detail),
            None => error,
        }
        .text()
    }
}

/// What a sheet folded along a curved line says to every sheet feature but
/// Unfold and Refold, a second curved fold among them.
pub(super) const CREASED_REFUSAL: &str = "a sheet folded along a curved line takes no other \
     sheet metal feature or cut while it is folded: make them before the fold, or between an \
     Unfold and a Refold of the sheet";

/// Why a sheet of another process is not folded along a curved line.
const PROCESS_REFUSAL: &str = "A press brake folds along straight lines only: a curved bend line is \
     for creased board. Choose the Process Board in the sheet rules, or draw the line straight.";

/// The panel folded along a curved line and its fold, if the sheet has one.
pub(crate) fn creased_panel(state: &SheetState) -> Option<(PanelId, &CreasedEmbedding)> {
    state
        .charts
        .iter()
        .find_map(|p| match (p.domain, &p.embedding) {
            (SheetDomainRef::Panel(id), SheetEmbedding::Creased(e)) => Some((id, e)),
            _ => None,
        })
}

/// Whether `body` is a sheet folded along a curved line.
fn is_creased<K: Kernel>(ctx: &EvalContext<'_, K>, body: BodyUid) -> bool {
    ctx.env
        .sheets
        .get(&body)
        .is_some_and(|s| creased_panel(&s.value).is_some())
}

/// [`super::read`], which refuses a sheet folded along a curved line, for
/// Unfold and Refold, which take it.
pub(super) fn read_creased<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    body: BodyUid,
) -> Result<(SheetState, SheetRulesDef<f64>), String> {
    if !is_creased(ctx, body) {
        return read(ctx, body);
    }
    ctx.body(body)?;
    let state = ctx.require_sheet(body)?;
    checked(ctx, state)
}

/// One of the line's curves in the chart, from its start to its end.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Drawn {
    curve: EntityUid,
    from: P2,
    to: P2,
    /// The directions it runs in at both ends, as angles.
    leaves: f64,
    arrives: f64,
    /// To the left, 1/mm.
    curvature: f64,
    length: f64,
}

impl Drawn {
    fn reversed(self) -> Self {
        Self {
            from: self.to,
            to: self.from,
            leaves: self.arrives + std::f64::consts::PI,
            arrives: self.leaves + std::f64::consts::PI,
            curvature: -self.curvature,
            ..self
        }
    }

    /// The sketch curve `curve` with its points mapped by `map`, an
    /// isometry that may turn the plane over.
    fn read(curve: EntityUid, geometry: &Curve2, map: &dyn Fn(P2) -> P2) -> Result<Self, Refusal> {
        let ends = |from: P2, to: P2| [map(from), map(to)];
        match geometry {
            Curve2::Line { a, b } => {
                let [from, to] = ends(*a, *b);
                let along = vec2::sub(to, from);
                let heading = along[1].atan2(along[0]);
                Ok(Self {
                    curve,
                    from,
                    to,
                    leaves: heading,
                    arrives: heading,
                    curvature: 0.0,
                    length: vec2::norm(along),
                })
            }
            Curve2::Arc {
                center,
                radius,
                start,
                end,
            } => {
                let [from, to] = ends(geometry.point(*start), geometry.point(*end));
                let centre = map(*center);
                // Which way round the map leaves the sketch's turns.
                let x = vec2::sub(map(vec2::add(*center, [1.0, 0.0])), centre);
                let y = vec2::sub(map(vec2::add(*center, [0.0, 1.0])), centre);
                let sweep = (end - start) * vec2::cross(x, y).signum();
                let out = vec2::sub(from, centre);
                let leaves = out[1].atan2(out[0]) + sweep.signum() * std::f64::consts::FRAC_PI_2;
                Ok(Self {
                    curve,
                    from,
                    to,
                    leaves,
                    arrives: leaves + sweep,
                    curvature: sweep.signum() / radius,
                    length: radius * sweep.abs(),
                })
            }
            Curve2::Circle { .. } => Err(closed()),
            Curve2::Ellipse { .. } | Curve2::EllipticalArc { .. } | Curve2::Nurbs(_) => {
                Err(Refusal::plain(
                    "The bend line has a spline or an ellipse in it: draw it of straight lines and \
                     arcs that run smoothly into each other.",
                ))
            }
        }
    }
}

fn closed() -> Refusal {
    Refusal::plain(
        "The bend line is closed: a fold needs a line from edge to edge of the sheet, open at both \
         ends.",
    )
}

/// The angle between two directions.
fn turned(from: f64, to: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    (to - from + PI).rem_euclid(TAU) - PI
}

/// The line `curves` draw, its points mapped by `map`: one open, smooth
/// chain, run the way its first curve does. `place` gives a mapped point's
/// place in space.
fn chain(
    solved: &Solved,
    curves: &[EntityUid],
    map: &dyn Fn(P2) -> P2,
    place: &dyn Fn(P2) -> [f64; 3],
) -> Result<Vec<CreasePiece>, Refusal> {
    let mut left = Vec::new();
    for (i, id) in curves.iter().enumerate() {
        if curves[..i].contains(id) {
            continue;
        }
        let geometry = crate::features::sketch::curve_of(solved, *id).ok_or_else(|| {
            Refusal::plain("The bend line is not in its sketch any more: pick the Bend Line again.")
        })?;
        left.push(Drawn::read(*id, geometry, map)?);
    }
    let at = |p: P2| vec![NoticePlace::point(place(p))];
    let near = |a: P2, b: P2| vec2::distance(a, b) <= JOINED;
    let mut line = vec![left.remove(0)];
    loop {
        let (head, tail) = (line[0].from, line[line.len() - 1].to);
        if near(head, tail) {
            return Err(Refusal {
                places: at(head),
                ..closed()
            });
        }
        let touching = |p: P2| -> Vec<usize> {
            (0..left.len())
                .filter(|i| near(left[*i].from, p) || near(left[*i].to, p))
                .collect()
        };
        let (after, before) = (touching(tail), touching(head));
        for (found, p) in [(&after, tail), (&before, head)] {
            if found.len() > 1 {
                return Err(Refusal::new(
                    "More than two of the bend line's curves meet at one point: pick one chain of \
                     lines and arcs.",
                    at(p),
                ));
            }
        }
        if let Some(i) = after.first() {
            let next = left.remove(*i);
            line.push(if near(next.from, tail) {
                next
            } else {
                next.reversed()
            });
        } else if let Some(i) = before.first() {
            let next = left.remove(*i);
            line.insert(
                0,
                if near(next.to, head) {
                    next
                } else {
                    next.reversed()
                },
            );
        } else {
            break;
        }
    }
    if let Some(apart) = left.first() {
        return Err(Refusal::new(
            "The bend line's curves do not join end to end: pick one chain of lines and arcs.",
            at(apart.from),
        ));
    }
    let corners: Vec<NoticePlace> = line
        .windows(2)
        .filter(|w| turned(w[0].arrives, w[1].leaves).abs() > SMOOTH)
        .map(|w| NoticePlace::point(place(w[0].to)))
        .collect();
    if !corners.is_empty() {
        return Err(Refusal::new(
            "The bend line has a corner: a curved fold needs lines and arcs that run smoothly \
             into each other. Make them tangent where they meet.",
            corners,
        ));
    }
    let mut pieces: Vec<CreasePiece> = Vec::new();
    for drawn in &line {
        match pieces.last_mut() {
            None => pieces.push(CreasePiece {
                start: drawn.from,
                heading: drawn.leaves,
                curvature: drawn.curvature,
                from: 0.0,
                to: drawn.length,
                curve: drawn.curve,
            }),
            // The same line or arc drawn on.
            Some(last)
                if (last.curvature - drawn.curvature).abs()
                    <= 1e-9 * last.curvature.abs().max(drawn.curvature.abs()) =>
            {
                last.to += drawn.length;
            }
            Some(last) => {
                let last = *last;
                pieces.push(CreasePiece {
                    start: last.point(last.to),
                    heading: last.heading_at(last.to),
                    curvature: drawn.curvature,
                    from: last.to,
                    to: last.to + drawn.length,
                    curve: drawn.curve,
                });
            }
        }
    }
    Ok(pieces)
}

/// Every curve of a Fold's Bend Line, the first giving its direction.
fn curves_of<P>(d: &SheetFoldDef<P>) -> Vec<EntityUid> {
    std::iter::once(d.line.curve)
        .chain(d.chain.iter().copied())
        .collect()
}

/// The two ends of a Fold's Bend Line in its sketch where it is straight;
/// None where it is curved.
pub(super) fn straight(
    solved: &Solved,
    d: &SheetFoldDef<f64>,
    frame: &SketchFrame,
) -> Result<Option<[P2; 2]>, Refusal> {
    let pieces = chain(solved, &curves_of(d), &|p| p, &|p| frame.point(p))?;
    Ok(match pieces.as_slice() {
        [only] if only.curvature == 0.0 => Some([only.point(only.from), only.point(only.to)]),
        _ => None,
    })
}

/// Whether a chart's pieces cross or touch each other.
fn crosses_itself(pieces: &[CreasePiece]) -> Option<P2> {
    // Lines and arcs met exactly: every pair by its supports.
    let on = |piece: &CreasePiece, p: P2| -> Option<f64> {
        let length = piece.to - piece.from;
        let along = match piece.centre() {
            None => {
                let (sin, cos) = piece.heading.sin_cos();
                let v = vec2::sub(p, piece.start);
                v[0] * cos + v[1] * sin
            }
            Some(centre) => {
                let v = vec2::sub(p, centre);
                let side = piece.curvature.signum();
                let heading = v[1].atan2(v[0]) + side * std::f64::consts::FRAC_PI_2;
                let turn = (side * (heading - piece.heading)).rem_euclid(std::f64::consts::TAU);
                // Just before the start is no whole turn on.
                let turn = if turn > std::f64::consts::TAU - 1e-9 {
                    0.0
                } else {
                    turn
                };
                turn / piece.curvature.abs()
            }
        };
        (along >= -JOINED && along <= length + JOINED).then_some(piece.from + along)
    };
    for (i, a) in pieces.iter().enumerate() {
        for b in &pieces[i + 1..] {
            for p in meetings(a, b) {
                let (Some(s), Some(t)) = (on(a, p), on(b, p)) else {
                    continue;
                };
                // (Neighbours meet where one goes over into the other.)
                if (s - t).abs() > 1e-3 {
                    return Some(p);
                }
            }
        }
    }
    None
}

/// The points where the supports of two pieces meet.
fn meetings(a: &CreasePiece, b: &CreasePiece) -> Vec<P2> {
    let line = |p: &CreasePiece| {
        let (sin, cos) = p.heading.sin_cos();
        (p.start, [cos, sin])
    };
    let line_circle = |(from, along): (P2, P2), centre: P2, radius: f64| -> Vec<P2> {
        let v = vec2::sub(centre, from);
        let (t, off) = (vec2::dot(v, along), vec2::cross(along, v));
        let half2 = radius * radius - off * off;
        if half2 < 0.0 {
            return Vec::new();
        }
        let half = half2.sqrt();
        [t - half, t + half]
            .map(|t| vec2::add(from, vec2::scale(along, t)))
            .to_vec()
    };
    match (a.centre(), b.centre()) {
        (None, None) => {
            let ((p, u), (q, v)) = (line(a), line(b));
            let cross = vec2::cross(u, v);
            if cross.abs() < 1e-12 {
                return Vec::new();
            }
            let t = vec2::cross(vec2::sub(q, p), v) / cross;
            vec![vec2::add(p, vec2::scale(u, t))]
        }
        (None, Some(c)) => line_circle(line(a), c, 1.0 / b.curvature.abs()),
        (Some(c), None) => line_circle(line(b), c, 1.0 / a.curvature.abs()),
        (Some(c), Some(e)) => {
            let (r, q) = (1.0 / a.curvature.abs(), 1.0 / b.curvature.abs());
            let apart = vec2::sub(e, c);
            let far = vec2::norm(apart);
            if far < 1e-9 {
                return Vec::new();
            }
            // The line through both circles' meeting points.
            let along = vec2::scale(apart, 1.0 / far);
            let t = (far * far + r * r - q * q) / (2.0 * far);
            line_circle(
                (vec2::add(c, vec2::scale(along, t)), vec2::perp(along)),
                c,
                r,
            )
        }
    }
}

/// Folds a flat sheet along a curved line.
pub(super) fn fold<K: Kernel>(
    d: &SheetFoldDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    mut state: SheetState,
    rules: &SheetRulesDef<f64>,
) -> Result<FeatureOutput<K::Shape>, String> {
    let e = laid_out(d, ctx, &state, rules).map_err(Refusal::text)?;
    state.charts[0].embedding = SheetEmbedding::Creased(e);
    publish(ctx, state, rules, None)
}

/// The fold of `d` on the flat sheet `state`, or why there is none.
fn laid_out<K: Kernel>(
    d: &SheetFoldDef<f64>,
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
    rules: &SheetRulesDef<f64>,
) -> Result<CreasedEmbedding, Refusal> {
    if rules.process != Some(SheetProcess::Board) {
        return Err(Refusal::plain(PROCESS_REFUSAL));
    }
    if !d.angle.is_finite() || d.angle.abs() <= 1e-9 || d.angle.abs() >= std::f64::consts::PI - 1e-6
    {
        return Err(Refusal::plain(
            "The angle of a fold along a curved line must be more than 0 and less than 180 \
             degrees.",
        ));
    }
    let bent = || {
        Refusal::plain(
            "The sheet has bends or more faces already: a fold along a curved line is made on one \
             flat face, before any other bend.",
        )
    };
    let ([patch], true, true, true) = (
        state.charts.as_slice(),
        state.bends.is_empty(),
        state.joins.is_empty(),
        state.opened.is_empty() && state.opened_panels.is_empty(),
    ) else {
        return Err(bent());
    };
    if patch.domain != SheetDomainRef::Panel(d.panel) || patch.regions.len() != 1 {
        return Err(bent());
    }
    let (frame, parity) = plane(patch).map_err(|_| bent())?;
    if state.approximation.is_some() {
        return Err(bent());
    }
    if !state.overlays.is_empty() {
        return Err(Refusal::plain(
            "The sheet has beads or punched forms, which a fold along a curved line does not \
             take: leave them out.",
        ));
    }
    let sketch = ctx.sketch(d.line.sketch).map_err(Refusal::plain)?;
    // The sketch lies on the front or the back of the face.
    let depth =
        |p: P2| dot(sub(sketch.frame.point(p), frame.origin), frame.normal()) * parity.sign();
    let depths = [[0.0, 0.0], [100.0, 0.0], [0.0, 100.0]].map(depth);
    let on = |at: f64| depths.iter().all(|v| (v - at).abs() <= TOLERANCE);
    if !on(0.0) && !on(rules.thickness) {
        return Err(Refusal::plain(
            "The bend line is not drawn on a surface of the face it folds: draw it in a sketch on \
             that face.",
        ));
    }
    let to_chart = |p: P2| {
        let v = sub(sketch.frame.point(p), frame.origin);
        [dot(v, frame.x_axis), dot(v, frame.y_axis)]
    };
    let pieces = chain(&sketch.solved, &curves_of(d), &to_chart, &|p| {
        frame.point(p)
    })?;
    if let Some(p) = crosses_itself(&pieces) {
        return Err(Refusal::new(
            "The bend line crosses itself: draw it as one line from edge to edge of the sheet.",
            vec![NoticePlace::point(frame.point(p))],
        ));
    }
    let length = pieces.last().map_or(0.0, |p| p.to);
    Ok(CreasedEmbedding {
        fold: ctx.uid,
        sketch: d.line.sketch,
        pieces,
        front_frame: frame,
        front_to_back_sign: parity,
        angle: d.angle,
        anchor: length / 2.0,
        fixed_left: d.stationary_side == StationarySide::Left,
        thickness: rules.thickness,
    })
}

/// The solid of the creased sheet `state`: worked out from its chart, built
/// by the kernel.
pub(super) fn solid<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    state: &SheetState,
) -> Result<K::Shape, String> {
    let (panel, e) = creased_panel(state).ok_or("the sheet has no fold along a curved line")?;
    let [region] = state.charts[0].regions.as_slice() else {
        return Err(Refusal::plain(
            "The sheet is in several pieces: a fold along a curved line takes one.",
        )
        .text());
    };
    if state.charts.len() != 1 {
        return Err(CREASED_REFUSAL.into());
    }
    let spec = Blank::new(e, region)
        .and_then(|blank| super::creased_body::body(&blank, panel))
        .map_err(Refusal::text)?;
    ctx.kernel.exact_body(&spec).map_err(|error| {
        Refusal::plain("The folded sheet could not be built along this bend line.")
            .detailed(error.to_string())
            .text()
    })
}

/// The crease of a sheet folded along a curved line, on its material and in
/// its chart, also while an Unfold lays the sheet flat: with its fold and
/// the panel.
#[allow(clippy::type_complexity)]
pub(crate) fn crease(
    state: &SheetState,
) -> Option<Result<(PanelId, &CreasedEmbedding, Vec<SegmentGeometry>), String>> {
    let (panel, e) = creased_panel(state).or_else(|| {
        state.opened_panels.iter().find_map(|o| match &o.folded {
            SheetEmbedding::Creased(e) => Some((o.panel, e)),
            _ => None,
        })
    })?;
    let patch = state
        .charts
        .iter()
        .find(|p| p.domain == SheetDomainRef::Panel(panel))?;
    let mut lines = Vec::new();
    for region in &patch.regions {
        match Blank::traced(e, region) {
            Ok(blank) => lines.extend(blank.crease_lines()),
            Err(refusal) => return Some(Err(refusal.text())),
        }
    }
    Some(Ok((panel, e, lines)))
}

#[cfg(test)]
#[path = "creased_tests.rs"]
mod tests;
