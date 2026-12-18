// SPDX-License-Identifier: MIT
//! The boundary of a local section (mitcad#3589): how it runs between the
//! corners clicked on a view (straight, a thin freehand line in gentle
//! waves as drawing conventions draw a local section's limit, a smooth
//! spline through them) or along lines and arcs drawn in the view. Each
//! shape is given to the kernel as its exact sides (lines, arcs, cubic
//! Bézier curves), so that the cut follows the line drawn on the view.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::annotate_def::SketchItem;
use super::{BoundarySide, P2};

/// How a local section's boundary runs (mitcad#3589).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BoundaryShape {
    /// Straight from corner to corner (mitcad#3519).
    #[default]
    Straight,
    /// A thin freehand line from corner to corner, in gentle waves (ISO
    /// 128's continuous narrow freehand line, a local section's limit).
    Freehand,
    /// A smooth closed curve through the corners.
    Spline,
    /// Lines and arcs drawn in the view, picked as one closed loop: the
    /// local section's own `sides`.
    Sketched,
}

impl BoundaryShape {
    pub fn is_straight(&self) -> bool {
        *self == Self::Straight
    }
}

/// How far two sides' ends may lie apart and still join, view mm.
pub const BOUNDARY_JOIN: f64 = 1e-5;

/// How many waves a freehand boundary has along its whole length (about).
const FREEHAND_WAVES: f64 = 12.0;

/// A freehand wave's height, of its half wave's length.
const FREEHAND_HEIGHT: f64 = 0.1;

/// The heights of the waves in turn, so that the line looks drawn by hand.
const FREEHAND_RHYTHM: [f64; 5] = [1.0, 0.7, 1.2, 0.85, 1.05];

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn along(a: P2, d: P2, t: f64) -> P2 {
    [a[0] + t * d[0], a[1] + t * d[1]]
}

fn length(d: P2) -> f64 {
    d[0].hypot(d[1])
}

/// The straight sides from corner to corner.
pub fn straight_sides(corners: &[P2]) -> Vec<BoundarySide> {
    let n = corners.len();
    (0..n)
        .map(|i| BoundarySide::Line {
            from: corners[i],
            to: corners[(i + 1) % n],
        })
        .collect()
}

/// A thin freehand line through the corners: each side in half waves of
/// about a twenty-fourth of the boundary's length, one to each side of the
/// straight line in turn, their heights a tenth of their length in an
/// uneven rhythm; the line leaves and reaches each corner along the
/// straight side, so that neighbouring sides do not cross, and runs on
/// smoothly from one half wave to the next. In the view's coordinates, so
/// that it moves, scales and turns with the view.
pub fn freehand_sides(corners: &[P2]) -> Vec<BoundarySide> {
    let n = corners.len();
    let perimeter: f64 = (0..n)
        .map(|i| length(sub(corners[(i + 1) % n], corners[i])))
        .sum();
    let wave = perimeter / FREEHAND_WAVES;
    let mut out = Vec::new();
    // The half waves along the whole boundary, for the rhythm.
    let mut k = 0usize;
    for i in 0..n {
        let (a, b) = (corners[i], corners[(i + 1) % n]);
        let d = sub(b, a);
        let len = length(d);
        if !(len > 0.0 && wave > 0.0) {
            out.push(BoundarySide::Line { from: a, to: b });
            continue;
        }
        let u = [d[0] / len, d[1] / len];
        let normal = [-u[1], u[0]];
        let halves = ((2.0 * len / wave).round() as usize).clamp(2, 64);
        let h = len / halves as f64;
        // The control points' distance from the line where two half waves
        // meet: none at the corners.
        let lift = |j: usize, k: usize| -> f64 {
            if j == 0 || j == halves {
                0.0
            } else {
                4.0 / 3.0 * FREEHAND_HEIGHT * h * FREEHAND_RHYTHM[k % FREEHAND_RHYTHM.len()]
            }
        };
        for j in 0..halves {
            let sign = if k.is_multiple_of(2) { 1.0 } else { -1.0 };
            let q0 = along(a, u, j as f64 * h);
            let q1 = if j + 1 == halves {
                b
            } else {
                along(a, u, (j + 1) as f64 * h)
            };
            let c1 = along(along(q0, u, h / 3.0), normal, sign * lift(j, k));
            let c2 = along(
                along(q0, u, 2.0 * h / 3.0),
                normal,
                sign * lift(j + 1, k + 1),
            );
            out.push(BoundarySide::Bezier([q0, c1, c2, q1]));
            k += 1;
        }
    }
    out
}

/// A smooth closed curve through the corners: the centripetal
/// Catmull-Rom spline, which neither loops nor overshoots within a side,
/// as one cubic Bézier curve from each corner to the next.
pub fn spline_sides(corners: &[P2]) -> Vec<BoundarySide> {
    let n = corners.len();
    let at = |i: usize| corners[i % n];
    (0..n)
        .map(|i| {
            let (p0, p1, p2, p3) = (at(i + n - 1), at(i), at(i + 1), at(i + 2));
            // The square roots of the distances (centripetal), and the
            // distances themselves.
            let (l1, l2, l3) = (
                length(sub(p1, p0)),
                length(sub(p2, p1)),
                length(sub(p3, p2)),
            );
            let (d1, d2, d3) = (l1.sqrt(), l2.sqrt(), l3.sqrt());
            let tiny = 1e-12;
            let b1 = if d1 > tiny && d2 > tiny {
                std::array::from_fn(|k| {
                    (l1 * p2[k] - l2 * p0[k] + (2.0 * l1 + 3.0 * d1 * d2 + l2) * p1[k])
                        / (3.0 * d1 * (d1 + d2))
                })
            } else {
                along(p1, sub(p2, p1), 1.0 / 3.0)
            };
            let b2 = if d3 > tiny && d2 > tiny {
                std::array::from_fn(|k| {
                    (l3 * p1[k] - l2 * p3[k] + (2.0 * l3 + 3.0 * d3 * d2 + l2) * p2[k])
                        / (3.0 * d3 * (d3 + d2))
                })
            } else {
                along(p1, sub(p2, p1), 2.0 / 3.0)
            };
            BoundarySide::Bezier([p1, b1, b2, p2])
        })
        .collect()
}

/// A drawn line or arc as a boundary side; a text or a hatch none.
fn side_of(item: &SketchItem) -> Option<BoundarySide> {
    match *item {
        SketchItem::Line { from, to, .. } => Some(BoundarySide::Line { from, to }),
        SketchItem::Arc {
            center,
            radius,
            start,
            end,
            ..
        } => Some(BoundarySide::Arc {
            center,
            radius,
            start,
            sweep: end - start,
        }),
        SketchItem::Text { .. } | SketchItem::Hatch { .. } => None,
    }
}

fn is_circle(side: &BoundarySide) -> bool {
    matches!(side, BoundarySide::Arc { sweep, .. } if sweep.abs() >= TAU - 1e-9)
}

/// The side run the other way.
fn reversed(side: BoundarySide) -> BoundarySide {
    match side {
        BoundarySide::Line { from, to } => BoundarySide::Line { from: to, to: from },
        BoundarySide::Arc {
            center,
            radius,
            start,
            sweep,
        } => BoundarySide::Arc {
            center,
            radius,
            start: start + sweep,
            sweep: -sweep,
        },
        BoundarySide::Bezier([a, b, c, d]) => BoundarySide::Bezier([d, c, b, a]),
    }
}

/// How far a point lies from a side.
fn distance_to(side: &BoundarySide, p: P2) -> f64 {
    match *side {
        BoundarySide::Line { from, to } => {
            let d = sub(to, from);
            let l2 = d[0] * d[0] + d[1] * d[1];
            let t = if l2 > 0.0 {
                (((p[0] - from[0]) * d[0] + (p[1] - from[1]) * d[1]) / l2).clamp(0.0, 1.0)
            } else {
                0.0
            };
            length(sub(p, along(from, d, t)))
        }
        BoundarySide::Arc {
            center,
            radius,
            start,
            sweep,
        } => {
            let angle = (p[1] - center[1]).atan2(p[0] - center[0]);
            let (low, high) = if sweep >= 0.0 {
                (start, start + sweep)
            } else {
                (start + sweep, start)
            };
            let within = is_circle(side) || (angle - low).rem_euclid(TAU) <= high - low;
            if within {
                (length(sub(p, center)) - radius).abs()
            } else {
                length(sub(p, side.start())).min(length(sub(p, side.end())))
            }
        }
        BoundarySide::Bezier(_) => (0..=BEZIER_PICK)
            .map(|i| length(sub(p, side.at(i as f64 / BEZIER_PICK as f64))))
            .fold(f64::INFINITY, f64::min),
    }
}

const BEZIER_PICK: usize = 32;

/// The closed loop of a view's drawn lines and arcs through the one
/// nearest to `at` (view coordinates, within `reach`): a whole circle
/// alone, else the lines and arcs whose ends lie within `join` of each
/// other, from it until they come back to its start, each run the way the
/// loop goes and starting exactly where the one before it ends ([`meet`]).
/// Refused in words: nothing drawn there, a loop that does not close or
/// that branches.
pub fn sketched_loop(
    items: &[SketchItem],
    at: P2,
    reach: f64,
    join: f64,
) -> Result<Vec<BoundarySide>, String> {
    sketched_loop_linked(items, at, reach, join).map(|found| found.sides)
}

/// A sketched boundary's loop and the drawn lines and arcs it runs along
/// (mitcad#3614): their ids in the loop's order, the first run the way it
/// is drawn, so that [`linked_loop`] makes the same loop of them again.
#[derive(Debug, Clone, PartialEq)]
pub struct SketchedLoop {
    pub sides: Vec<BoundarySide>,
    pub items: Vec<u32>,
}

/// How near the ends of lines and arcs drawn in a view lie to join in a
/// sketched boundary, paper mm (mitcad#3589): drawn lines' ends meet only as
/// near as they were clicked.
pub const SKETCH_JOIN: f64 = 0.5;

/// [`sketched_loop`] with the ids of the lines and arcs it runs along.
pub fn sketched_loop_linked(
    items: &[SketchItem],
    at: P2,
    reach: f64,
    join: f64,
) -> Result<SketchedLoop, String> {
    let sides = drawn_sides(items);
    let picked = sides
        .iter()
        .enumerate()
        .map(|(i, (_, s))| (i, distance_to(s, at)))
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
        .ok_or_else(|| "no line or arc drawn in the view is there".to_owned())?;
    loop_from(&sides, picked, join).map_err(|fault| fault.words().to_owned())
}

/// A linked sketched boundary made again of the drawn lines and arcs it
/// runs along (`linked`, their ids in the loop's order; mitcad#3614), after
/// they were edited: the loop from the first one, of those lines and arcs
/// only, so that lines drawn since do not change it. Refused ([`LoopFault`],
/// in words): a line or arc gone, lines and arcs that no longer close the
/// boundary or that branch.
pub fn linked_loop(
    items: &[SketchItem],
    linked: &[u32],
    join: f64,
) -> Result<SketchedLoop, LoopFault> {
    let mut sides = Vec::with_capacity(linked.len());
    for id in linked {
        let side = items
            .iter()
            .find(|item| item.id() == *id)
            .and_then(side_of)
            .filter(BoundarySide::is_valid)
            .ok_or(LoopFault::Gone)?;
        sides.push((*id, side));
    }
    if sides.is_empty() {
        return Err(LoopFault::Gone);
    }
    loop_from(&sides, 0, join)
}

/// The view's drawn lines and arcs of a size as boundary sides, with
/// their ids.
fn drawn_sides(items: &[SketchItem]) -> Vec<(u32, BoundarySide)> {
    items
        .iter()
        .filter_map(|item| side_of(item).map(|side| (item.id(), side)))
        .filter(|(_, side)| side.is_valid())
        .collect()
}

/// Why drawn lines and arcs do not make a sketched boundary's loop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LoopFault {
    /// A line or arc a linked boundary runs along is not drawn any more
    /// (mitcad#3614).
    Gone,
    /// The loop does not close.
    Open,
    /// More than one line or arc goes on from an end.
    Branch,
}

impl LoopFault {
    /// In words, of lines and arcs picked or given.
    pub fn words(self) -> &'static str {
        match self {
            Self::Gone => "a sketched boundary runs along lines and arcs drawn in its view",
            Self::Open => "the lines and arcs drawn there do not close a boundary",
            Self::Branch => "the lines and arcs drawn there branch: a boundary is one closed loop",
        }
    }
}

/// Why a drawn line or arc that a linked sketched boundary runs along
/// cannot be deleted (mitcad#3614).
pub const LINKED_LINE_GONE: &str =
    "a line or arc drawn in the view bounds a local section: remove the local section first";

/// The closed loop of `sides` through the `picked` one: a whole circle
/// alone, else the sides whose ends lie within `join` of each other, from
/// it (run as it is) until they come back to its start, each run the way
/// the loop goes and starting exactly where the one before it ends
/// ([`meet`]).
fn loop_from(
    sides: &[(u32, BoundarySide)],
    picked: usize,
    join: f64,
) -> Result<SketchedLoop, LoopFault> {
    if is_circle(&sides[picked].1) {
        return Ok(SketchedLoop {
            sides: vec![sides[picked].1],
            items: vec![sides[picked].0],
        });
    }
    let mut used = vec![false; sides.len()];
    used[picked] = true;
    let mut chain = vec![sides[picked].1];
    let mut ids = vec![sides[picked].0];
    let near = |a: P2, b: P2| length(sub(a, b)) <= join.max(BOUNDARY_JOIN);
    loop {
        let first = chain[0].start();
        let end = chain.last().map_or(first, BoundarySide::end);
        if chain.len() > 1 && near(end, first) {
            break;
        }
        let next: Vec<(usize, bool)> = sides
            .iter()
            .enumerate()
            .filter(|(i, (_, s))| !used[*i] && !is_circle(s))
            .filter_map(|(i, (_, s))| {
                if near(s.start(), end) {
                    Some((i, false))
                } else if near(s.end(), end) {
                    Some((i, true))
                } else {
                    None
                }
            })
            .collect();
        let &[(i, back)] = next.as_slice() else {
            return Err(if next.is_empty() {
                LoopFault::Open
            } else {
                LoopFault::Branch
            });
        };
        used[i] = true;
        let mut side = if back {
            reversed(sides[i].1)
        } else {
            sides[i].1
        };
        // Starting exactly where the one before it ends.
        let last = chain.len() - 1;
        if !meet(&mut chain[last], &mut side) {
            return Err(LoopFault::Open);
        }
        chain.push(side);
        ids.push(sides[i].0);
    }
    // The last ending exactly where the first starts.
    let last = chain.len() - 1;
    let mut first = chain[0];
    if !meet(&mut chain[last], &mut first) {
        return Err(LoopFault::Open);
    }
    chain[0] = first;
    Ok(SketchedLoop {
        sides: chain,
        items: ids,
    })
}

/// Two sides of a loop made to meet exactly, `a`'s end at `b`'s start: a
/// line's end moved to the other's (drawn lines' ends meet only as near as
/// they were clicked); two arcs only when they meet within
/// [`BOUNDARY_JOIN`].
fn meet(a: &mut BoundarySide, b: &mut BoundarySide) -> bool {
    if let BoundarySide::Line { from, .. } = b {
        *from = a.end();
        return true;
    }
    if let BoundarySide::Line { to, .. } = a {
        *to = b.start();
        return true;
    }
    length(sub(a.end(), b.start())) <= BOUNDARY_JOIN
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::annotate_def::SketchPen;
    use crate::drawing::boundary_outline;

    const SQUARE: [P2; 4] = [[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]];

    fn on(a: P2, b: P2) -> bool {
        length(sub(a, b)) < 1e-9
    }

    #[test]
    fn a_freehand_line_runs_through_the_corners_in_waves_beside_the_sides() {
        let sides = freehand_sides(&SQUARE);
        assert!(sides.len() >= 8, "{}", sides.len());
        // Joined end to end, through every corner.
        for (i, s) in sides.iter().enumerate() {
            assert!(on(s.end(), sides[(i + 1) % sides.len()].start()), "{i}");
        }
        for c in SQUARE {
            assert!(sides.iter().any(|s| on(s.start(), c)), "{c:?}");
        }
        // Off the straight sides, but not far: within a millimetre.
        let outline = boundary_outline(&sides);
        let off = outline
            .iter()
            .map(|p| {
                straight_sides(&SQUARE)
                    .iter()
                    .map(|s| distance_to(s, *p))
                    .fold(f64::INFINITY, f64::min)
            })
            .fold(0.0, f64::max);
        assert!(off > 0.05 && off < 1.0, "{off}");
    }

    #[test]
    fn a_spline_runs_through_the_corners_smoothly() {
        let sides = spline_sides(&SQUARE);
        assert_eq!(sides.len(), 4);
        for (i, s) in sides.iter().enumerate() {
            assert!(on(s.start(), SQUARE[i]));
            assert!(on(s.end(), SQUARE[(i + 1) % 4]));
            // The same direction on both sides of a corner.
            let (BoundarySide::Bezier(a), BoundarySide::Bezier(b)) = (s, &sides[(i + 1) % 4])
            else {
                panic!("not Bézier curves");
            };
            let (into, out) = (sub(a[3], a[2]), sub(b[1], b[0]));
            let cross = into[0] * out[1] - into[1] * out[0];
            assert!(cross.abs() < 1e-9 * length(into) * length(out), "{i}");
            assert!(into[0] * out[0] + into[1] * out[1] > 0.0, "{i}");
        }
    }

    fn line(id: u32, from: P2, to: P2) -> SketchItem {
        SketchItem::Line {
            id,
            from,
            to,
            pen: SketchPen::default(),
            refs: Vec::new(),
            rectangle: None,
        }
    }

    #[test]
    fn a_sketched_loop_follows_the_drawn_lines_and_arcs_around() {
        // Three lines and a half circle, one line drawn the other way, and
        // a line apart.
        let items = vec![
            line(1, [0.0, 0.0], [20.0, 0.0]),
            line(2, [20.0, 10.0], [20.0, 0.0]),
            SketchItem::Arc {
                id: 3,
                center: [10.0, 10.0],
                radius: 10.0,
                start: 0.0,
                end: std::f64::consts::PI,
                pen: SketchPen::default(),
                refs: Vec::new(),
            },
            line(4, [0.0, 10.0], [0.0, 0.0]),
            line(5, [50.0, 50.0], [60.0, 50.0]),
        ];
        let joined = |sides: &[BoundarySide]| {
            (0..sides.len()).all(|i| {
                length(sub(sides[i].end(), sides[(i + 1) % sides.len()].start())) <= BOUNDARY_JOIN
            })
        };
        let sides = sketched_loop(&items, [10.0, 0.2], 1.0, 1e-3).unwrap();
        assert_eq!(sides.len(), 4);
        assert!(joined(&sides), "{sides:?}");
        // Nothing there; a line alone.
        assert!(sketched_loop(&items, [100.0, 100.0], 1.0, 1e-3).is_err());
        let error = sketched_loop(&items, [55.0, 50.0], 1.0, 1e-3).unwrap_err();
        assert!(error.contains("do not close"), "{error}");
        // Ends clicked a little apart: within `join` they meet exactly, the
        // lines' ends moved; beyond it the loop is open.
        let mut apart = items.clone();
        apart[1] = line(2, [20.1, 10.0], [20.0, 0.15]);
        let sides = sketched_loop(&apart, [10.0, 0.2], 0.5, 0.3).unwrap();
        assert_eq!(sides.len(), 4);
        assert!(joined(&sides), "{sides:?}");
        assert!(sketched_loop(&apart, [10.0, 0.2], 0.5, 0.05).is_err());
        // A whole circle alone.
        let circle = vec![SketchItem::Arc {
            id: 1,
            center: [0.0, 0.0],
            radius: 5.0,
            start: 0.0,
            end: TAU,
            pen: SketchPen::default(),
            refs: Vec::new(),
        }];
        assert_eq!(
            sketched_loop(&circle, [5.0, 0.0], 1.0, 1e-3).unwrap().len(),
            1
        );
    }

    #[test]
    fn a_linked_loop_is_made_again_of_its_own_lines_and_arcs() {
        // A square of four lines, one drawn the other way, and a line
        // from a corner.
        let mut items = vec![
            line(1, [0.0, 0.0], [20.0, 0.0]),
            line(2, [20.0, 10.0], [20.0, 0.0]),
            line(3, [20.0, 10.0], [0.0, 10.0]),
            line(4, [0.0, 10.0], [0.0, 0.0]),
        ];
        let found = sketched_loop_linked(&items, [10.0, 0.2], 1.0, 1e-3).unwrap();
        assert_eq!(found.items, vec![1, 2, 3, 4]);
        // The same loop from its ids.
        assert_eq!(linked_loop(&items, &found.items, 1e-3).unwrap(), found);
        // A line from a corner drawn since: a pick there branches, the
        // linked loop keeps to its own.
        items.push(line(5, [20.0, 0.0], [30.0, -5.0]));
        let error = sketched_loop_linked(&items, [10.0, 0.2], 1.0, 1e-3).unwrap_err();
        assert!(error.contains("branch"), "{error}");
        assert_eq!(linked_loop(&items, &found.items, 1e-3).unwrap(), found);
        // A corner moved by its two lines: the loop follows them.
        items[0] = line(1, [-2.0, -2.0], [20.0, 0.0]);
        assert_eq!(
            linked_loop(&items, &found.items, 1e-3),
            Err(LoopFault::Open)
        );
        items[3] = line(4, [0.0, 10.0], [-2.0, -2.0]);
        let moved = linked_loop(&items, &found.items, 1e-3).unwrap();
        assert_eq!(moved.items, found.items);
        assert!(on(moved.sides[0].start(), [-2.0, -2.0]));
        // One of them gone.
        items.remove(1);
        assert_eq!(
            linked_loop(&items, &found.items, 1e-3),
            Err(LoopFault::Gone)
        );
    }
}
