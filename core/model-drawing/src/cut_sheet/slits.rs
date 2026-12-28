// SPDX-License-Identifier: MIT
//! Slits no wider than the cutting beam (mitcad#7214, a Living Hinge's):
//! moved half the kerf in, their two sides would fall on each other and the
//! beam would cut the same line twice. Such a slit is one line instead, its
//! centre line, as a Kerf Bend's slits are; one that runs out of the
//! component goes to its edge, and the outline is closed across its mouth.

use super::*;

/// How far a slit may be wider than the beam, and its sides from parallel
/// and its ends from a half turn, and still be such a slit (mm, radians).
const SLACK: f64 = 1e-6;

/// `loops` without the slits a beam `kerf` wide cuts in one pass, and those
/// slits' centre lines. A slit has two parallel sides and round ends; one
/// wider than the beam stays, as every other hole does.
pub fn narrow_slits(loops: &[OutlineLoop], kerf: f64) -> (Vec<OutlineLoop>, Vec<Piece>) {
    if kerf.is_nan() || kerf <= 0.0 {
        return (loops.to_vec(), Vec::new());
    }
    let mut kept = Vec::with_capacity(loops.len());
    let mut lines = Vec::new();
    for l in loops {
        match whole_slit(&l.pieces, kerf) {
            Some(line) if !l.outer => lines.push(line),
            _ => kept.push(OutlineLoop {
                outer: l.outer,
                pieces: without_mouths(&l.pieces, kerf, &mut lines),
            }),
        }
    }
    (kept, lines)
}

/// The centre of the half circle that ends a slit no wider than `kerf`, if
/// piece `k` is one: between two parallel lines, the material outside it.
fn round_end(pieces: &[Piece], k: usize, kerf: f64) -> Option<P2> {
    let n = pieces.len();
    let Piece::Arc {
        center,
        radius,
        sweep,
        ..
    } = &pieces[k]
    else {
        return None;
    };
    let (before, after) = (&pieces[(k + n - 1) % n], &pieces[(k + 1) % n]);
    if !matches!((before, after), (Piece::Line(..), Piece::Line(..))) {
        return None;
    }
    let half = (sweep + PI).abs() <= SLACK && 2.0 * radius <= kerf + SLACK;
    let back = dot2(direction(before, true), direction(after, false)) <= -1.0 + SLACK;
    (half && back).then_some(*center)
}

/// The centre line of a hole that is one slit.
fn whole_slit(pieces: &[Piece], kerf: f64) -> Option<Piece> {
    if pieces.len() != 4 {
        return None;
    }
    let first = (0..2).find(|k| round_end(pieces, *k, kerf).is_some())?;
    Some(Piece::Line(
        round_end(pieces, first, kerf)?,
        round_end(pieces, first + 2, kerf)?,
    ))
}

/// `pieces` closed across the mouths of the slits that run out of them,
/// each slit's centre line added to `lines`.
fn without_mouths(pieces: &[Piece], kerf: f64, lines: &mut Vec<Piece>) -> Vec<Piece> {
    let n = pieces.len();
    let ends: Vec<Option<P2>> = (0..n).map(|k| round_end(pieces, k, kerf)).collect();
    // A slit takes its end and the lines on either side of it.
    let mut taken = vec![false; n];
    for k in (0..n).filter(|k| ends[*k].is_some()) {
        for at in [(k + n - 1) % n, k, (k + 1) % n] {
            if std::mem::replace(&mut taken[at], true) {
                // Two ends share a side: no slits out of an edge.
                return pieces.to_vec();
            }
        }
    }
    let start = (0..n).find(|k| !taken[*k]);
    let (Some(start), true) = (start, taken.contains(&true)) else {
        return pieces.to_vec();
    };
    let mut out: Vec<Piece> = Vec::with_capacity(n);
    for k in (start..start + n).map(|k| k % n) {
        if !taken[k] {
            push_joined(&mut out, pieces[k].clone());
        } else if let Some(center) = ends[k] {
            let side = &pieces[(k + n - 1) % n];
            let mouth = bridge(out.last(), side.start(), pieces[(k + 1) % n].end());
            lines.push(Piece::Line(
                center,
                meeting(center, direction(side, true), &mouth),
            ));
            push_joined(&mut out, mouth);
        }
    }
    // The loop closes on its first piece.
    if out.len() > 2
        && let Some(whole) = joined(&out[out.len() - 1], &out[0])
    {
        out.pop();
        out[0] = whole;
    }
    out
}

/// The piece across a slit's mouth: on the circle the edge before it runs
/// on, else straight.
fn bridge(before: Option<&Piece>, from: P2, to: P2) -> Piece {
    if let Some(Piece::Arc {
        center,
        radius,
        sweep,
        ..
    }) = before
        && (dist(to, *center) - radius).abs() <= SLACK
    {
        let (a, b) = (sub(from, *center), sub(to, *center));
        let turn = cross2(a, b).atan2(dot2(a, b));
        if turn * sweep > 0.0 {
            return Piece::Arc {
                center: *center,
                radius: *radius,
                start: a[1].atan2(a[0]),
                sweep: turn,
            };
        }
    }
    Piece::Line(from, to)
}

/// Where the line from `center` along `along` meets the mouth.
fn meeting(center: P2, along: P2, mouth: &Piece) -> P2 {
    // Midway between the slit's parallel sides.
    let middle = lerp(mouth.start(), mouth.end(), 0.5);
    match mouth {
        Piece::Arc {
            center: c, radius, ..
        } => line_circle(center, add(center, along), *c, *radius)
            .into_iter()
            .min_by(|p, q| dist(*p, middle).total_cmp(&dist(*q, middle)))
            .unwrap_or(middle),
        _ => middle,
    }
}

/// Adds `piece`, as one with the last where it runs on from it.
fn push_joined(out: &mut Vec<Piece>, piece: Piece) {
    if let Some(last) = out.last_mut()
        && let Some(whole) = joined(last, &piece)
    {
        *last = whole;
    } else {
        out.push(piece);
    }
}

/// `a` and `b` as one piece, where `b` runs on from `a` on the same line or
/// circle.
fn joined(a: &Piece, b: &Piece) -> Option<Piece> {
    if dist(a.end(), b.start()) > SLACK {
        return None;
    }
    match (a, b) {
        (Piece::Line(p, _), Piece::Line(_, r)) => {
            let (d, e) = (direction(a, true), direction(b, false));
            (dot2(d, e) > 0.0 && cross2(d, sub(*r, *p)).abs() <= SLACK)
                .then_some(Piece::Line(*p, *r))
        }
        (
            Piece::Arc {
                center,
                radius,
                start,
                sweep,
            },
            Piece::Arc {
                center: c,
                radius: r,
                sweep: more,
                ..
            },
        ) => {
            let one = dist(*center, *c) <= SLACK && (radius - r).abs() <= SLACK;
            let on = sweep * more > 0.0 && (sweep + more).abs() < TAU - SLACK;
            (one && on).then(|| Piece::Arc {
                center: *center,
                radius: *radius,
                start: *start,
                sweep: sweep + more,
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_2;

    use super::*;

    fn half_turn(center: P2, radius: f64, start: f64) -> Piece {
        Piece::Arc {
            center,
            radius,
            start,
            sweep: -PI,
        }
    }

    /// A hole along x: clockwise, the material on its left.
    fn slit(x: [f64; 2], y: f64, width: f64) -> OutlineLoop {
        let r = width / 2.0;
        OutlineLoop {
            outer: false,
            pieces: vec![
                Piece::Line([x[0], y + r], [x[1], y + r]),
                half_turn([x[1], y], r, FRAC_PI_2),
                Piece::Line([x[1], y - r], [x[0], y - r]),
                half_turn([x[0], y], r, -FRAC_PI_2),
            ],
        }
    }

    /// A 100 x 60 plate with slits of `width` run out of its right side at
    /// the heights `ys`, 10 deep.
    fn plate(width: f64, ys: &[f64]) -> OutlineLoop {
        let r = width / 2.0;
        let mut pieces = vec![Piece::Line([0.0, 0.0], [100.0, 0.0])];
        let mut at = [100.0, 0.0];
        for y in ys {
            pieces.extend([
                Piece::Line(at, [100.0, y - r]),
                Piece::Line([100.0, y - r], [90.0, y - r]),
                half_turn([90.0, *y], r, -FRAC_PI_2),
                Piece::Line([90.0, y + r], [100.0, y + r]),
            ]);
            at = [100.0, y + r];
        }
        pieces.extend([
            Piece::Line(at, [100.0, 60.0]),
            Piece::Line([100.0, 60.0], [0.0, 60.0]),
            Piece::Line([0.0, 60.0], [0.0, 0.0]),
        ]);
        OutlineLoop {
            outer: true,
            pieces,
        }
    }

    fn line(piece: &Piece) -> [P2; 2] {
        let Piece::Line(a, b) = piece else {
            panic!("a line, not {piece:?}")
        };
        [*a, *b]
    }

    #[test]
    fn slits_as_wide_as_the_beam_are_one_line_each_and_the_outline_closed() {
        let loops = [plate(0.2, &[20.0, 40.0]), slit([10.0, 29.8], 30.0, 0.2)];
        let (kept, lines) = narrow_slits(&loops, 0.2);
        // The outline is the plate's rectangle again.
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].pieces.len(), 4, "{:?}", kept[0].pieces);
        assert!((kept[0].signed_area() - 6000.0).abs() < 1e-9);
        let got: Vec<[P2; 2]> = lines.iter().map(line).collect();
        let want = [
            [[90.0, 20.0], [100.0, 20.0]],
            [[90.0, 40.0], [100.0, 40.0]],
            [[29.8, 30.0], [10.0, 30.0]],
        ];
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(want) {
            assert!(
                dist(g[0], w[0]) < 1e-9 && dist(g[1], w[1]) < 1e-9,
                "{got:?}"
            );
        }
        // A wider beam cuts them in one pass too.
        assert_eq!(narrow_slits(&loops, 0.5).1.len(), 3);
    }

    #[test]
    fn a_slit_wider_than_the_beam_is_compensated_as_a_hole() {
        let loops = [plate(1.0, &[20.0]), slit([10.0, 29.0], 30.0, 1.0)];
        let (kept, lines) = narrow_slits(&loops, 0.2);
        assert!(lines.is_empty());
        assert_eq!(kept, loops);
        // Without a kerf nothing is changed either.
        assert_eq!(narrow_slits(&loops, 0.0), (loops.to_vec(), Vec::new()));
        // Its sides move in by half the beam: a slit 0.8 wide.
        let area = 19.0 * 0.8 + PI * 0.16;
        let moved = kerf_compensated(&kept, 0.2)[1].signed_area();
        assert!((moved + area).abs() < 1e-3, "{moved}");
    }

    /// Out of a round component the mouth is closed on its circle.
    #[test]
    fn a_slit_out_of_a_round_edge_goes_to_the_edge() {
        let (r, half): (f64, f64) = (50.0, 0.1);
        let x = (r * r - half * half).sqrt();
        let open = (half / r).asin();
        let round = OutlineLoop {
            outer: true,
            pieces: vec![
                Piece::Arc {
                    center: [0.0, 0.0],
                    radius: r,
                    start: open,
                    sweep: TAU - 2.0 * open,
                },
                Piece::Line([x, -half], [40.0, -half]),
                half_turn([40.0, 0.0], half, -FRAC_PI_2),
                Piece::Line([40.0, half], [x, half]),
            ],
        };
        let (kept, lines) = narrow_slits(&[round], 0.2);
        let [from, to] = line(&lines[0]);
        assert!(dist(from, [40.0, 0.0]) < 1e-9 && dist(to, [50.0, 0.0]) < 1e-9);
        // The outline is the whole circle again: its own arc and the one
        // across the mouth, each from the other's end.
        let [edge, mouth] = kept[0].pieces.as_slice() else {
            panic!("two arcs, not {:?}", kept[0].pieces)
        };
        let mut turned = 0.0;
        for piece in [edge, mouth] {
            let Piece::Arc {
                center,
                radius,
                sweep,
                ..
            } = piece
            else {
                panic!("an arc, not {piece:?}")
            };
            assert!(dist(*center, [0.0, 0.0]) < 1e-9 && (radius - r).abs() < 1e-9);
            assert!(*sweep > 0.0);
            turned += sweep;
        }
        assert!((turned - TAU).abs() < 1e-9, "{turned}");
        assert!(dist(edge.end(), mouth.start()) < 1e-9 && dist(mouth.end(), edge.start()) < 1e-9);
    }
}
