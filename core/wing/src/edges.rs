// SPDX-License-Identifier: MIT
//! Leading and trailing edge stock (`docs/wings.md`, "Edge stock"): members
//! of their own at the wing's nose and tail, a body in every panel, and how
//! far the ribs have to stay behind and in front of them.
//!
//! A finished member never leaves the envelope: a fitted or a triangular one
//! is the envelope's own front or rear part, a bar is what of it lies in the
//! envelope. So the wing's outer contour is the designed one whatever the
//! stock is.

use mitcad_vec3::vec2;
use mitcad_vec3::{Vec3, add_scaled, dot, norm, sub, unit};

use crate::checks::{Finding, FindingKind};
use crate::layout::{Seat, along_panel, chosen};
use crate::level::{LevelSolid, level, outline, section, solid, whole};
use crate::refusal::Refusal;
use crate::spars::{Against, Allowances, Corners, Member, Run, RunSection, corner_run};
use crate::spec::{Along, RibShape};
use crate::wing::Wing;

/// A bar is this much longer than its body at both ends, so that no two faces
/// of what is cut with it lie in each other, mm.
const LONGER: f64 = 1.0;

/// A part shorter than this along the span is none, mm.
const LEAST_LENGTH: f64 = 0.02;

/// How deep a spar may stand in edge stock, and how much deeper one member
/// may be than the one it meets, before it is told, mm.
const FILLED: f64 = 0.01;

/// How far the envelope may stand out of a bar in front of its seat before
/// it is told, mm: a rod does not reach the last hundredths of the nose of a
/// cambered airfoil, however thick it is.
const UNFILLED: f64 = 0.1;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum EdgeSide {
    Leading,
    Trailing,
}

/// The section of an edge member, square to the span: widths along the chord.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum EdgeSection {
    /// The envelope's own front or rear part, `width` deep; at the member's
    /// outer end `end_width`. At the tail it is the triangular stock.
    Fitted { width: f64, end_width: f64 },
    /// A bar, its outer side at the wing's nose or tail.
    Rectangle { width: f64, height: f64 },
    /// A rod or a dowel, touching the nose or the tail.
    Round { diameter: f64 },
    /// The caller has the section; this is the box round it: how deep it is
    /// from the nose or the tail, and how far down and up from the chord it
    /// goes.
    Sketch { depth: f64, low: f64, high: f64 },
}

/// A place along the span.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpanPlace {
    /// The panel's number.
    pub panel: u32,
    pub at: Along,
}

#[derive(Debug, Clone, PartialEq)]
pub struct EdgeSpec {
    pub number: u32,
    pub side: EdgeSide,
    pub section: EdgeSection,
    pub start: SpanPlace,
    pub end: SpanPlace,
    /// Between the member and the ribs.
    pub clearance: f64,
    /// Left on every side of the blank it is made from.
    pub machining_allowance: f64,
}

/// A body of an edge member: its part in one panel.
#[derive(Debug, Clone, PartialEq)]
pub struct EdgePiece {
    pub edge: u32,
    pub side: EdgeSide,
    /// The panel's number.
    pub panel: u32,
    /// Its ends along z.
    pub from: f64,
    pub to: f64,
    /// The envelope there: all of the piece, or what a bar is kept within.
    pub within: LevelSolid,
    /// The bar, longer than the piece at both ends; None of a fitted one.
    pub bar: Option<Member>,
    /// For a section of the caller's: the origin, the nose or the tail at the
    /// inner end, and the way to the outer end, longer than the piece as
    /// `bar` is.
    pub along: Option<[Vec3; 2]>,
    /// The width and the height of the blank, its allowance on every side.
    pub blank: [f64; 2],
    /// Along the member, between its ends' middles.
    pub length: f64,
    /// Of each end against a cut square to the member, radians.
    pub end_angles: [f64; 2],
}

impl EdgeSpec {
    fn check(&self) -> Result<(), String> {
        let above = |v: f64| v.is_finite() && v > 0.0;
        let sizes = match self.section {
            EdgeSection::Fitted { width, end_width } => above(width) && above(end_width),
            EdgeSection::Rectangle { width, height } => above(width) && above(height),
            EdgeSection::Round { diameter } => above(diameter),
            EdgeSection::Sketch { depth, low, high } => above(depth) && above(high - low),
        };
        if !sizes {
            return Err("the sizes of edge stock must be greater than zero".to_owned());
        }
        let least = |v: f64| v.is_finite() && v >= 0.0;
        if !least(self.clearance) {
            return Err("the fit clearance of edge stock must not be negative".to_owned());
        }
        if !least(self.machining_allowance) {
            return Err("the machining allowance of edge stock must not be negative".to_owned());
        }
        Ok(())
    }

    /// From where to where it goes along z.
    pub fn span(&self, wing: &Wing) -> Result<[f64; 2], String> {
        let place = |at: &SpanPlace| {
            let panel = wing
                .panels()
                .iter()
                .position(|p| p.number == at.panel)
                .ok_or_else(|| {
                    "edge stock ends in a wing panel that is no longer there: choose its panel \
                     again"
                        .to_owned()
                })?;
            along_panel(
                wing,
                panel,
                at.at,
                "an end of edge stock lies outside its panel",
            )
        };
        let (from, to) = (place(&self.start)?, place(&self.end)?);
        if to - from < LEAST_LENGTH {
            return Err(
                "edge stock has no length: its end must be farther from the root than its start"
                    .to_owned(),
            );
        }
        Ok([from, to])
    }

    /// How deep it is at `z`, from the nose or the tail along the chord:
    /// where the ribs are seated, without the clearance.
    fn depth(&self, [from, to]: [f64; 2], z: f64) -> f64 {
        match self.section {
            EdgeSection::Fitted { width, end_width } => {
                width + (end_width - width) * ((z - from) / (to - from)).clamp(0.0, 1.0)
            }
            EdgeSection::Rectangle { width, .. } => width,
            // The rib goes round the rear half of a rod.
            EdgeSection::Round { diameter } => 0.5 * diameter,
            EdgeSection::Sketch { depth, .. } => depth,
        }
    }

    /// How deep it reaches at `z`.
    fn reach(&self, span: [f64; 2], z: f64) -> f64 {
        match self.section {
            EdgeSection::Round { diameter } => diameter,
            _ => self.depth(span, z),
        }
    }
}

/// The share of the chord that a depth from the nose or the tail is at.
fn share(side: EdgeSide, depth: f64, chord: f64) -> f64 {
    match side {
        EdgeSide::Leading => depth / chord,
        EdgeSide::Trailing => 1.0 - depth / chord,
    }
}

/// The nose or the tail at `z`, and the way from it into the wing.
fn corner(wing: &Wing, side: EdgeSide, z: f64) -> Option<(Vec3, Vec3)> {
    let [nose, tail] = [0.0, 1.0].map(|ratio| wing.chord_point(z, ratio));
    let aft = unit(sub(tail, nose))?;
    Some(match side {
        EdgeSide::Leading => (nose, aft),
        EdgeSide::Trailing => (tail, aft.map(|v| -v)),
    })
}

/// The part of the chord a shape keeps at one end of it.
fn part(side: EdgeSide, depth: f64, chord: f64, skin: Allowances) -> Result<RibShape, String> {
    if depth >= chord {
        return Err(
            "edge stock is as deep as the wing's chord or deeper: use a smaller width".to_owned(),
        );
    }
    let at = share(side, depth, chord);
    let shape = RibShape {
        upper_allowance: skin.upper,
        lower_allowance: skin.lower,
        ..whole()
    };
    Ok(match side {
        EdgeSide::Leading => RibShape {
            chord_end_ratio: at,
            ..shape
        },
        EdgeSide::Trailing => RibShape {
            chord_start_ratio: at,
            ..shape
        },
    })
}

/// The bar of a rectangular or a round member between two stations.
fn bar(wing: &Wing, spec: &EdgeSpec, panel: u32, [from, to]: [f64; 2]) -> Option<Member> {
    const UP: Vec3 = [0.0, 1.0, 0.0];
    let ends = [from, to].map(|z| corner(wing, spec.side, z));
    let ends = [ends[0]?, ends[1]?];
    // Straight between its two ends, and on past them.
    let past = |i: usize| {
        let ((a, _), (b, _)) = (ends[i], ends[1 - i]);
        let way = sub(a, b);
        add_scaled(a, way, LONGER / way[2].abs())
    };
    let run = match spec.section {
        EdgeSection::Rectangle { width, height } => {
            let corners = |i: usize| -> Option<Corners> {
                let (_, inwards) = ends[i];
                let at = past(i);
                let up = unit(add_scaled(UP, inwards, -dot(UP, inwards)))?;
                let inner = add_scaled(at, inwards, width);
                // On past the nose or the tail too: the wing ends the body
                // there, and a cambered airfoil's nose is a little in front
                // of its chord.
                let outer = add_scaled(at, inwards, -LONGER);
                let half = 0.5 * height;
                let [front, rear] = match spec.side {
                    EdgeSide::Leading => [outer, inner],
                    EdgeSide::Trailing => [inner, outer],
                };
                Some([
                    add_scaled(front, up, half),
                    add_scaled(rear, up, half),
                    add_scaled(rear, up, -half),
                    add_scaled(front, up, -half),
                ])
            };
            let outer = [corners(0)?, corners(1)?];
            corner_run([level(outer[0][0][2]), level(outer[1][0][2])], outer, None)
        }
        EdgeSection::Round { diameter } => {
            let radius = 0.5 * diameter;
            let [a, b] = [0, 1].map(|i: usize| add_scaled(past(i), ends[i].1, radius));
            Run {
                from: a,
                to: b,
                ends: [level(a[2]), level(b[2])],
                section: RunSection::Round { radius, bore: None },
                seam: None,
            }
        }
        EdgeSection::Fitted { .. } | EdgeSection::Sketch { .. } => return None,
    };
    Some(Member {
        spar: spec.number,
        panel,
        runs: vec![run],
        swept: false,
        profile: Vec::new(),
        frame: level(from),
        against: Against::Nothing,
    })
}

/// The bodies of an edge member, in each of `panels` (all when it is empty)
/// that it goes through. `skin`: what the sheeting over it takes.
pub fn pieces(
    wing: &Wing,
    panels: &[u32],
    spec: &EdgeSpec,
    skin: Allowances,
) -> Result<Vec<EdgePiece>, Refusal> {
    let about = |why: String| Refusal::edge(why, spec.number);
    spec.check().map_err(about)?;
    let span = spec.span(wing).map_err(about)?;
    let mut out = Vec::new();
    for index in chosen(wing, panels).map_err(about)? {
        let panel = &wing.panels()[index];
        let ends = [span[0].max(panel.start), span[1].min(panel.end)];
        if ends[1] - ends[0] < LEAST_LENGTH {
            continue;
        }
        out.push(piece(wing, spec, panel.number, span, ends, skin).map_err(about)?);
    }
    if out.is_empty() {
        return Err(about(
            "edge stock lies outside the panels of the wing structure".to_owned(),
        ));
    }
    Ok(out)
}

fn piece(
    wing: &Wing,
    spec: &EdgeSpec,
    panel: u32,
    span: [f64; 2],
    [from, to]: [f64; 2],
    skin: Allowances,
) -> Result<EdgePiece, String> {
    const NO_CHORD: &str = "the wing has no chord where edge stock starts or ends";
    let chord = |z: f64| wing.placement(z).chord;
    let fitted = matches!(spec.section, EdgeSection::Fitted { .. });
    // What a bar is kept within is deeper than the bar, so that its own side
    // is the seat.
    let deep = |z: f64| {
        let reach = spec.reach(span, z);
        if fitted {
            reach
        } else {
            (reach + LONGER).min(0.5 * (reach + chord(z)))
        }
    };
    let at = |z: f64| {
        let shape = part(spec.side, deep(z), chord(z), skin)?;
        Ok(vec![outline(&section(wing, z, &shape)?, "")?])
    };
    let longest = chord(from).max(chord(to));
    let within = solid(&[from, to], longest, &at, "edge stock")?;
    let (a, b) = (
        corner(wing, spec.side, from).ok_or(NO_CHORD)?,
        corner(wing, spec.side, to).ok_or(NO_CHORD)?,
    );
    let way = sub(b.0, a.0);
    let length = norm(way);
    // The ends are parallel to the root: both cuts lean by the same.
    let lean = (way[2].abs() / length).clamp(-1.0, 1.0).acos();
    let widest = spec.reach(span, from).max(spec.reach(span, to));
    let height = match spec.section {
        EdgeSection::Rectangle { height, .. } => height,
        EdgeSection::Round { diameter } => diameter,
        EdgeSection::Sketch { low, high, .. } => high - low,
        EdgeSection::Fitted { .. } => within
            .faces
            .iter()
            .map(|face| {
                let points = face
                    .loops
                    .iter()
                    .flatten()
                    .flat_map(|s| crate::planar::dots(&s.geometry));
                let (low, high) = points.fold((f64::INFINITY, f64::NEG_INFINITY), |r, p| {
                    (r.0.min(p[1]), r.1.max(p[1]))
                });
                high - low
            })
            .fold(0.0, f64::max),
    };
    let more = 2.0 * spec.machining_allowance;
    Ok(EdgePiece {
        edge: spec.number,
        side: spec.side,
        panel,
        from,
        to,
        within,
        bar: bar(wing, spec, panel, [from, to]),
        along: matches!(spec.section, EdgeSection::Sketch { .. }).then(|| {
            let past = LONGER / way[2].abs();
            [
                add_scaled(a.0, way, -past),
                add_scaled([0.0; 3], way, 1.0 + 2.0 * past),
            ]
        }),
        blank: [widest + more, height + more],
        length,
        end_angles: [lean, lean],
    })
}

/// The place along z whose point of the chord at `depth(z)` from the nose or
/// the tail lies in a plane `off` from the rib's middle one.
fn in_plane(
    wing: &Wing,
    seat: &Seat,
    side: EdgeSide,
    depth: &dyn Fn(f64) -> f64,
    off: f64,
) -> Option<Vec3> {
    let point = |z: f64| -> Option<Vec3> {
        let (at, inwards) = corner(wing, side, z)?;
        Some(add_scaled(at, inwards, depth(z)))
    };
    let out = |p: Vec3| dot(sub(p, seat.plane.origin), seat.normal) - off;
    let (mut a, mut b) = (seat.at[2], seat.at[2] + 1e-3);
    let mut fa = out(point(a)?);
    for _ in 0..40 {
        let p = point(b)?;
        let fb = out(p);
        if fb.abs() <= 1e-9 {
            return Some(p);
        }
        if fb == fa {
            return None;
        }
        let next = b - fb * (b - a) / (fb - fa);
        (a, fa, b) = (b, fb, next);
        if !b.is_finite() {
            return None;
        }
    }
    None
}

/// How far along its chord the rib in `seat` has to end behind the wing's
/// nose (`Leading`) or in front of its tail, for the edge member `spec` to
/// have its clearance through the rib's whole thickness; None where the
/// member does not reach the rib.
pub fn seat_depth(wing: &Wing, seat: &Seat, spec: &EdgeSpec) -> Result<Option<f64>, Refusal> {
    let about = |why: String| Refusal::edge(why, spec.number);
    let span = spec.span(wing).map_err(about)?;
    let half = 0.5 * seat.thickness;
    let no_depth = |_: f64| 0.0;
    let seated = |z: f64| spec.depth(span, z) + spec.clearance;
    let across = || {
        about("a rib leans so far that it runs along the edge stock: turn the rib less".to_owned())
    };
    // The rib's own chord in its middle plane.
    let ends = [EdgeSide::Leading, EdgeSide::Trailing]
        .map(|side| in_plane(wing, seat, side, &no_depth, 0.0).map(|p| seat.plane.coordinates(p)));
    let (Some(nose), Some(tail)) = (ends[0], ends[1]) else {
        return Err(across());
    };
    let along = vec2::unit(vec2::sub(tail, nose)).ok_or_else(across)?;
    let mut most: Option<f64> = None;
    for off in [-half, 0.0, half] {
        let at = in_plane(wing, seat, spec.side, &no_depth, off).ok_or_else(across)?;
        if at[2] < span[0] - 1e-6 || at[2] > span[1] + 1e-6 {
            continue;
        }
        let back = in_plane(wing, seat, spec.side, &seated, off).ok_or_else(across)?;
        let place = vec2::dot(vec2::sub(seat.plane.coordinates(back), nose), along);
        let deep = match spec.side {
            EdgeSide::Leading => place,
            EdgeSide::Trailing => vec2::distance(nose, tail) - place,
        };
        most = Some(most.map_or(deep, |m| m.max(deep)));
    }
    Ok(most)
}

/// A rib's shape with the edge stock's seats in it. The larger of the two
/// counts, the rib's own setback or what the member needs: a setback given
/// by hand is never added to the stock's.
pub fn seated(
    wing: &Wing,
    seat: &Seat,
    shape: &RibShape,
    edges: &[EdgeSpec],
) -> Result<RibShape, Refusal> {
    let mut out = *shape;
    if edges.is_empty() {
        return Ok(out);
    }
    let chord = wing.placement(seat.at[2]).chord;
    for spec in edges {
        let Some(needed) = seat_depth(wing, seat, spec)? else {
            continue;
        };
        match spec.side {
            EdgeSide::Leading => {
                let given = out.chord_start_ratio * chord + out.clearance;
                out.leading_edge_setback = out.leading_edge_setback.max(needed - given);
            }
            EdgeSide::Trailing => {
                let given = (1.0 - out.chord_end_ratio) * chord + out.clearance;
                out.trailing_edge_setback = out.trailing_edge_setback.max(needed - given);
            }
        }
    }
    Ok(out)
}

/// About the edge members with these numbers.
fn finding(
    kind: FindingKind,
    edges: &[u32],
    message: &str,
    points: Vec<Vec3>,
    amount: Option<f64>,
) -> Finding {
    Finding {
        kind,
        rib: None,
        spars: Vec::new(),
        parts: edges.iter().map(|number| ('e', *number)).collect(),
        message: message.to_owned(),
        points,
        amount,
    }
}

/// What does not fit about the edge stock: a spar in it, two members in one
/// place, a step or a gap between two at a panel break, a tip that goes on
/// past it, a bar too small for the contour.
pub fn edge_findings(
    wing: &Wing,
    edges: &[EdgeSpec],
    pieces: &[EdgePiece],
    members: &[Member],
    skin: Allowances,
) -> Result<Vec<Finding>, Refusal> {
    let mut findings = Vec::new();
    let mut spans = Vec::with_capacity(edges.len());
    for spec in edges {
        spans.push(
            spec.span(wing)
                .map_err(|why| Refusal::edge(why, spec.number))?,
        );
    }
    let nose = |side: EdgeSide, z: f64| corner(wing, side, z).map(|c| c.0);
    for (i, (a, span)) in edges.iter().zip(&spans).enumerate() {
        for (b, other) in edges.iter().zip(&spans).take(i) {
            if a.side != b.side {
                continue;
            }
            let both = [span[0].max(other[0]), span[1].min(other[1])];
            if both[1] - both[0] > LEAST_LENGTH {
                findings.push(finding(
                    FindingKind::EdgeConflict,
                    &[a.number, b.number],
                    "Two edge members lie in the same place: let one end where the other starts.",
                    nose(a.side, 0.5 * (both[0] + both[1]))
                        .into_iter()
                        .collect(),
                    Some(both[1] - both[0]),
                ));
            } else if (both[1] - both[0]).abs() <= LEAST_LENGTH {
                let step = a.reach(*span, both[0]) - b.reach(*other, both[0]);
                if step.abs() > FILLED {
                    findings.push(finding(
                        FindingKind::EdgeConflict,
                        &[a.number, b.number],
                        "Two edge members that meet at a panel break have different depths there.",
                        nose(a.side, both[0]).into_iter().collect(),
                        Some(step.abs()),
                    ));
                }
            }
        }
        if span[1] >= wing.half_span() - LEAST_LENGTH
            && wing.overall_half_span() > wing.half_span() + LEAST_LENGTH
        {
            findings.push(finding(
                FindingKind::EdgeConflict,
                &[a.number],
                "Edge stock ends at the last section, and the wingtip goes on past it: the tip \
                 needs a block of its own.",
                nose(a.side, span[1]).into_iter().collect(),
                Some(wing.overall_half_span() - wing.half_span()),
            ));
        }
        for member in members {
            if let Some((deep, at)) = through(wing, a, *span, member) {
                findings.push(Finding {
                    spars: vec![member.spar],
                    ..finding(
                        FindingKind::EdgeConflict,
                        &[a.number],
                        "A spar runs through edge stock: move the spar or use narrower stock.",
                        vec![at],
                        Some(deep),
                    )
                });
            }
        }
    }
    for piece in pieces {
        let Some(spec) = edges.iter().find(|e| e.number == piece.edge) else {
            continue;
        };
        if let Some((short, at)) = unfilled(wing, spec, piece, skin)? {
            findings.push(finding(
                FindingKind::EdgeConflict,
                &[piece.edge],
                "Edge stock is too small for the wing's contour in front of its seat: use a \
                 larger section or fitted stock.",
                vec![at],
                Some(short),
            ));
        }
    }
    Ok(findings)
}

/// How deep a spar's member stands into an edge member, and where.
fn through(wing: &Wing, spec: &EdgeSpec, span: [f64; 2], member: &Member) -> Option<(f64, Vec3)> {
    const PLACES: usize = 8;
    let mut worst: Option<(f64, Vec3)> = None;
    for run in &member.runs {
        for i in 0..=PLACES {
            let z = run.from[2] + (run.to[2] - run.from[2]) * i as f64 / PLACES as f64;
            if z < span[0] || z > span[1] {
                continue;
            }
            let (at, inwards) = corner(wing, spec.side, z)?;
            let nearest = run.nearest_along(z, inwards.map(|v| -v))?;
            let deep = spec.reach(span, z) - dot(sub(nearest, at), inwards);
            if deep > FILLED && worst.is_none_or(|w| deep > w.0) {
                worst = Some((deep, nearest));
            }
        }
    }
    worst
}

/// How far the envelope in front of a bar's seat stands out of the bar.
fn unfilled(
    wing: &Wing,
    spec: &EdgeSpec,
    piece: &EdgePiece,
    skin: Allowances,
) -> Result<Option<(f64, Vec3)>, Refusal> {
    const PLACES: usize = 4;
    const ROUND: usize = 24;
    let about = |why: String| Refusal::edge(why, spec.number);
    let span = spec.span(wing).map_err(about)?;
    let mut worst: Option<(f64, Vec3)> = None;
    if matches!(spec.section, EdgeSection::Fitted { .. }) {
        return Ok(None);
    }
    for i in 0..=PLACES {
        let z = piece.from + (piece.to - piece.from) * i as f64 / PLACES as f64;
        let depth = spec.depth(span, z);
        let shape = part(spec.side, depth, wing.placement(z).chord, skin).map_err(about)?;
        let cut = section(wing, z, &shape).map_err(about)?;
        let Some((at, inwards)) = corner(wing, spec.side, z) else {
            continue;
        };
        for side in [0, 1] {
            let [from, to] = cut.range[side];
            for k in 0..=ROUND {
                let w = from + (to - from) * k as f64 / ROUND as f64;
                let p = cut.curves[side].at(w).map_err(about)?;
                let p = [p[0], p[1], z];
                let off = sub(p, at);
                let x = dot(off, inwards);
                let y = norm(add_scaled(off, inwards, -x));
                let above = off[1] - x * inwards[1] >= 0.0;
                let short = match spec.section {
                    EdgeSection::Rectangle { height, .. } => y - 0.5 * height,
                    EdgeSection::Round { diameter } => {
                        (x - 0.5 * diameter).hypot(y) - 0.5 * diameter
                    }
                    EdgeSection::Sketch { low, high, .. } => {
                        if above {
                            y - high
                        } else {
                            y + low
                        }
                    }
                    EdgeSection::Fitted { .. } => 0.0,
                };
                if short > UNFILLED && worst.is_none_or(|w| short > w.0) {
                    worst = Some((short, p));
                }
            }
        }
    }
    Ok(worst)
}

/// What a rib clears of a rod behind its middle, as [`crate::openings`] takes
/// it: the rod's members, one after the other.
pub fn rods(edges: &[EdgeSpec], pieces: &[EdgePiece]) -> Vec<Member> {
    let round = |piece: &&EdgePiece| {
        edges.iter().any(|spec| {
            spec.number == piece.edge && matches!(spec.section, EdgeSection::Round { .. })
        })
    };
    pieces
        .iter()
        .filter(round)
        .filter_map(|piece| piece.bar.clone())
        .collect()
}
