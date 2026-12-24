// SPDX-License-Identifier: MIT
//! The Clamp Height (user 2026-12-15, `docs/cam.md`, "Clamp Height"): a
//! setup's height that every move across that is not a cut goes at or
//! above, for clamps, screws and anything else on the table that is not
//! modelled, wherever it stands, the cuts assumed to keep off them.
//!
//! [`lift_to_clamp`] takes an operation's toolpath as made and lifts its
//! rapids: a run of rapids that goes across lower than the Clamp Height
//! (a post writes a rapid up first when it rises and across first when it
//! sinks, so across at the higher of its ends) becomes up to it, across
//! and down to where the run ended. The run goes across no lower than it
//! went before (the highest of its points), so it is never lower than a
//! way that was safe. The cuts (lines and arcs at a feed: plunges, ramps,
//! helices, leads and the ways at the feed within the area an operation
//! cuts) stay as they are. A toolpath that ends below the Clamp Height
//! rises to it at its end, so that the next one starts from above it.

use crate::toolpath::{Move, P3, Toolpath};

/// Closer than this is the same height or the same place (mm).
const EPS: f64 = 1e-9;

/// `path` with every run of rapids that goes across below `clamp` lifted
/// to it (see the module), and how many runs were lifted. The drilling
/// cycles and the dwells keep to the moves they stand for.
pub fn lift_to_clamp(path: &Toolpath, clamp: f64) -> (Toolpath, usize) {
    let moves = &path.moves;
    let mut out: Vec<Move> = Vec::with_capacity(moves.len() + 8);
    // Each move's place in `out`: where its moves start and end.
    let mut span: Vec<(usize, usize)> = vec![(0, 0); moves.len()];
    let mut lifted = 0;
    let mut at: Option<P3> = None;
    let mut i = 0;
    while i < moves.len() {
        let Move::Rapid { .. } = moves[i] else {
            let start = out.len();
            out.push(moves[i]);
            span[i] = (start, out.len());
            at = Some(moves[i].to());
            i += 1;
            continue;
        };
        // A run of rapids: moves[i..j].
        let mut j = i;
        while j < moves.len() && matches!(moves[j], Move::Rapid { .. }) {
            j += 1;
        }
        let start = out.len();
        let end = moves[j - 1].to();
        match at {
            Some(a) if run_goes_low(a, &moves[i..j], clamp) => {
                let high = moves[i..j]
                    .iter()
                    .map(|m| m.to()[2])
                    .fold(clamp.max(a[2]), f64::max);
                if a[2] < high - EPS {
                    out.push(Move::Rapid {
                        to: [a[0], a[1], high],
                    });
                }
                out.push(Move::Rapid {
                    to: [end[0], end[1], high],
                });
                if end[2] < high - EPS {
                    out.push(Move::Rapid { to: end });
                }
                for s in &mut span[i..j] {
                    *s = (start, out.len());
                }
                lifted += 1;
            }
            None if end[2] < clamp - EPS && moves[i..j].iter().all(|m| m.to()[2] < clamp - EPS) => {
                // From wherever the tool is (above the Clamp Height: the
                // tool change, the safe height, the operation before):
                // across above it, then down.
                let first = moves[i].to();
                out.push(Move::Rapid {
                    to: [first[0], first[1], clamp],
                });
                keep(&mut out, &mut span, moves, i, j);
                lifted += 1;
            }
            _ => keep(&mut out, &mut span, moves, i, j),
        }
        at = Some(end);
        i = j;
    }
    if let Some(a) = at
        && a[2] < clamp - EPS
    {
        out.push(Move::Rapid {
            to: [a[0], a[1], clamp],
        });
    }
    let cycles = path
        .cycles
        .iter()
        .map(|c| {
            let mut c = c.clone();
            if c.count > 0 && c.first + c.count <= span.len() {
                let first = span[c.first].0;
                c.count = span[c.first + c.count - 1].1 - first;
                c.first = first;
            }
            c
        })
        .collect();
    let dwells = path
        .dwells
        .iter()
        .map(|d| {
            let mut d = *d;
            if let Some(s) = span.get(d.after) {
                d.after = s.1.saturating_sub(1);
            }
            d
        })
        .collect();
    (
        Toolpath {
            moves: out,
            cycles,
            dwells,
        },
        lifted,
    )
}

/// `moves[i..j]` as they are, each at its own place.
fn keep(out: &mut Vec<Move>, span: &mut [(usize, usize)], moves: &[Move], i: usize, j: usize) {
    for k in i..j {
        span[k] = (out.len(), out.len() + 1);
        out.push(moves[k]);
    }
}

/// Whether a run of rapids from `a` goes across lower than `clamp`
/// anywhere: a rapid that moves in the plane, across at the higher of its
/// ends.
fn run_goes_low(a: P3, run: &[Move], clamp: f64) -> bool {
    let mut from = a;
    for m in run {
        let to = m.to();
        let across = (to[0] - from[0]).hypot(to[1] - from[1]) > EPS;
        if across && from[2].max(to[2]) < clamp - EPS {
            return true;
        }
        from = to;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::toolpath::{CycleKind, DrillCycle, Dwell};

    fn rapid(x: f64, y: f64, z: f64) -> Move {
        Move::Rapid { to: [x, y, z] }
    }

    fn line(x: f64, y: f64, z: f64) -> Move {
        Move::Line {
            to: [x, y, z],
            feed: 500.0,
        }
    }

    #[test]
    fn a_link_at_the_retract_height_goes_up_to_the_clamp_and_down_to_the_feed_height() {
        let path = Toolpath {
            moves: vec![
                rapid(0.0, 0.0, 15.0),
                rapid(0.0, 0.0, 1.0),
                line(0.0, 0.0, -5.0),
                line(10.0, 0.0, -5.0),
                // Up to the retract, across, down to the feed height.
                rapid(10.0, 0.0, 2.0),
                rapid(20.0, 0.0, 2.0),
                rapid(20.0, 0.0, 1.0),
                line(20.0, 0.0, -5.0),
                rapid(20.0, 0.0, 15.0),
            ],
            ..Default::default()
        };
        let (lifted, count) = lift_to_clamp(&path, 40.0);
        assert_eq!(count, 2, "{:?}", lifted.moves);
        let to: Vec<P3> = lifted.moves.iter().map(Move::to).collect();
        assert_eq!(
            to,
            vec![
                [0.0, 0.0, 40.0],
                [0.0, 0.0, 15.0],
                [0.0, 0.0, 1.0],
                [0.0, 0.0, -5.0],
                [10.0, 0.0, -5.0],
                [10.0, 0.0, 40.0],
                [20.0, 0.0, 40.0],
                [20.0, 0.0, 1.0],
                [20.0, 0.0, -5.0],
                // Up off the part, then on to the clamp at the end.
                [20.0, 0.0, 15.0],
                [20.0, 0.0, 40.0],
            ]
        );
        // The cuts are the same moves.
        assert_eq!(lifted.moves[3], path.moves[2]);
        assert_eq!(lifted.moves[8], path.moves[7]);
    }

    #[test]
    fn rapids_already_above_and_straight_up_or_down_stay() {
        let path = Toolpath {
            moves: vec![
                rapid(0.0, 0.0, 50.0),
                rapid(0.0, 0.0, 1.0),
                line(0.0, 0.0, -5.0),
                rapid(0.0, 0.0, 50.0),
                rapid(30.0, 0.0, 50.0),
                rapid(30.0, 0.0, 1.0),
                line(30.0, 0.0, -5.0),
                rapid(30.0, 0.0, 50.0),
            ],
            ..Default::default()
        };
        let (lifted, count) = lift_to_clamp(&path, 40.0);
        assert_eq!(count, 0);
        assert_eq!(lifted, path);
    }

    #[test]
    fn the_cycles_and_the_dwells_keep_to_their_moves() {
        let path = Toolpath {
            moves: vec![
                rapid(0.0, 0.0, 10.0),
                rapid(0.0, 0.0, 2.0),
                line(0.0, 0.0, -5.0),
                rapid(0.0, 0.0, 2.0),
                // A hop at the retract (B1).
                rapid(10.0, 0.0, 2.0),
                line(10.0, 0.0, -5.0),
                rapid(10.0, 0.0, 2.0),
                rapid(10.0, 0.0, 10.0),
            ],
            cycles: vec![DrillCycle {
                first: 1,
                count: 7,
                kind: CycleKind::Dwell,
                holes: vec![[0.0, 0.0], [10.0, 0.0]],
                clearance: 10.0,
                retract: 2.0,
                bottom: -5.0,
                peck: 0.0,
                feed: 100.0,
                dwell: 0.5,
                pitch: 0.0,
                rigid: false,
            }],
            dwells: vec![Dwell {
                after: 5,
                seconds: 0.5,
            }],
        };
        let (lifted, count) = lift_to_clamp(&path, 30.0);
        assert!(count >= 1);
        let c = &lifted.cycles[0];
        assert_eq!(
            c.first + c.count,
            lifted.moves.len() - 1,
            "{:?}",
            lifted.moves
        );
        assert_eq!(lifted.moves[lifted.dwells[0].after].to(), [10.0, 0.0, -5.0]);
        assert!(lifted.moves.iter().any(|m| m.to() == [10.0, 0.0, 30.0]));
    }
}
