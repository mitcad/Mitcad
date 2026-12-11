// SPDX-License-Identifier: MIT
//! A Tear bend relief's slit on the Flat Pattern as one cut line
//! (mitcad#4052).
//!
//! A Tear removes no material: a sound body only needs its slit
//! [`TEAR_CLEARANCE`] wide, from that much behind the bend's start line out
//! through the material beside the bend's end
//! (`folded::bends::relief_tool`). In the developed outline the slit is a
//! notch of three straight pieces: a side, its bottom the clearance long,
//! and a side running back the other way, both sides square to the bottom
//! (the bend's end and the material beside it, which the flat state lays
//! in one line). Each such notch is the Flat Pattern's tear, one cut line
//! from the middle of its mouth to the middle of its bottom; the DXF
//! drawing closes the outline across the mouth and draws that line
//! (`flat_dxf`), so the slit is cut once; the cut sheet's loops
//! (`flat_dxf::outline_loops`) are closed so too (mitcad#4188). The
//! outline itself (`regions`, its area) keeps the notch as the body has
//! it.

use crate::features::sheet::TEAR_CLEARANCE;
use crate::profile::SegmentGeometry;

use super::flat::FlatTear;
use super::flat_dxf::joined;
use super::{BoundedCurve2Ext, MaterialRegion};

/// How far a notch's bottom may differ from the clearance, and its sides
/// from square to it (the sine), for it to be a tear.
const CLEARANCE_NEAR: f64 = 1e-3 * TEAR_CLEARANCE;
const SQUARE_NEAR: f64 = 1e-6;

type P2 = [f64; 2];

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn length(v: P2) -> f64 {
    v[0].hypot(v[1])
}

fn middle(a: P2, b: P2) -> P2 {
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

fn ends(piece: &SegmentGeometry) -> Option<(P2, P2)> {
    match piece {
        SegmentGeometry::Line { start, end } => Some((*start, *end)),
        _ => None,
    }
}

/// A tear's notch in a closed loop of joined pieces: the index of its
/// bottom, the loop's points around it in the loop's order (`p` the first
/// side's far end, `q` and `r` the bottom's ends, `s` the second side's far
/// end) and how deep the slit runs (the shorter side).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Notch {
    bottom: usize,
    p: P2,
    q: P2,
    r: P2,
    s: P2,
    depth: f64,
}

impl Notch {
    fn first_way(&self) -> P2 {
        let d = sub(self.q, self.p);
        let l = length(d);
        [d[0] / l, d[1] / l]
    }

    fn second_way(&self) -> P2 {
        let d = sub(self.s, self.r);
        let l = length(d);
        [d[0] / l, d[1] / l]
    }

    /// Where the slit's mouth meets each side: `depth` back from the
    /// bottom along them.
    fn mouth(&self) -> (P2, P2) {
        let (a, c) = (self.first_way(), self.second_way());
        (
            [self.q[0] - a[0] * self.depth, self.q[1] - a[1] * self.depth],
            [self.r[0] + c[0] * self.depth, self.r[1] + c[1] * self.depth],
        )
    }

    fn tear(&self) -> FlatTear {
        let (m0, m1) = self.mouth();
        let start = middle(m0, m1);
        let end = middle(self.q, self.r);
        FlatTear {
            start,
            end,
            length: length(sub(end, start)),
        }
    }
}

/// The notch whose bottom is piece `i` of the closed loop `pieces`, if it
/// is a tear's.
fn notch_at(pieces: &[SegmentGeometry], i: usize) -> Option<Notch> {
    let n = pieces.len();
    if n < 4 {
        return None;
    }
    let (a0, a1) = ends(&pieces[(i + n - 1) % n])?;
    let (b0, b1) = ends(&pieces[i])?;
    let (c0, c1) = ends(&pieces[(i + 1) % n])?;
    // The pieces of a loop may run either way: the shared ends decide.
    let near = |x: P2, y: P2| length(sub(x, y)) <= 1e-9;
    let (q, r) = if near(a0, b0) || near(a1, b0) {
        (b0, b1)
    } else {
        (b1, b0)
    };
    let p = if near(a1, q) {
        a0
    } else if near(a0, q) {
        a1
    } else {
        return None;
    };
    let s = if near(c0, r) {
        c1
    } else if near(c1, r) {
        c0
    } else {
        return None;
    };
    let bottom = length(sub(r, q));
    let (first, second) = (length(sub(q, p)), length(sub(s, r)));
    // (A Tear at a flange's edge is the clearance's square: as deep as wide.)
    if (bottom - TEAR_CLEARANCE).abs() > CLEARANCE_NEAR
        || first.min(second) < TEAR_CLEARANCE - CLEARANCE_NEAR
    {
        return None;
    }
    let way = |v: P2, l: f64| [v[0] / l, v[1] / l];
    let (a, b, c) = (
        way(sub(q, p), first),
        way(sub(r, q), bottom),
        way(sub(s, r), second),
    );
    let dot = |x: P2, y: P2| x[0] * y[0] + x[1] * y[1];
    // Both sides square to the bottom, the second running back along the
    // first.
    if dot(a, b).abs() > SQUARE_NEAR || dot(c, b).abs() > SQUARE_NEAR || dot(a, c) > -1.0 + 1e-9 {
        return None;
    }
    Some(Notch {
        bottom: i,
        p,
        q,
        r,
        s,
        depth: first.min(second),
    })
}

/// The tears' notches of a closed loop, none sharing a piece.
fn notches(pieces: &[SegmentGeometry]) -> Vec<Notch> {
    let n = pieces.len();
    let mut used = vec![false; n];
    let mut found = Vec::new();
    for i in 0..n {
        let around = [(i + n - 1) % n, i, (i + 1) % n];
        if around.iter().any(|&k| used[k]) {
            continue;
        }
        if let Some(notch) = notch_at(pieces, i) {
            for k in around {
                used[k] = true;
            }
            found.push(notch);
        }
    }
    found
}

/// A closed loop's joined pieces with each tear's notch closed across its
/// mouth, and the tears' cut lines (mitcad#4052): a side the slit runs
/// all along goes, the other is shortened to the mouth, and pieces left in
/// one line are joined again.
pub(crate) fn collapsed(pieces: Vec<SegmentGeometry>) -> (Vec<SegmentGeometry>, Vec<FlatTear>) {
    let found = notches(&pieces);
    if found.is_empty() {
        return (pieces, Vec::new());
    }
    let n = pieces.len();
    let mut replaced: Vec<Option<Vec<SegmentGeometry>>> = vec![None; n];
    let line = |start: P2, end: P2| SegmentGeometry::Line { start, end };
    let long = |a: P2, b: P2| length(sub(b, a)) > 1e-9;
    for notch in &found {
        let i = notch.bottom;
        let (m0, m1) = notch.mouth();
        replaced[(i + n - 1) % n] = Some(if long(notch.p, m0) {
            vec![line(notch.p, m0)]
        } else {
            Vec::new()
        });
        replaced[i] = Some(vec![line(m0, m1)]);
        replaced[(i + 1) % n] = Some(if long(m1, notch.s) {
            vec![line(m1, notch.s)]
        } else {
            Vec::new()
        });
    }
    let mut out = Vec::with_capacity(n);
    for (piece, replacement) in pieces.into_iter().zip(replaced) {
        match replacement {
            Some(new) => out.extend(new),
            None => out.push(piece),
        }
    }
    // The mouth runs on in line with the outline beside it: one piece.
    (joined(out), found.iter().map(Notch::tear).collect())
}

/// The tears of a Flat Pattern's outline (flat coordinates), each as one
/// cut line. (A loop with a piece that has no exact geometry has none:
/// a tear's notch is three lines.)
pub(crate) fn tears(regions: &[MaterialRegion]) -> Vec<FlatTear> {
    let mut out = Vec::new();
    for region in regions {
        for contour in &region.loops {
            let Ok(pieces) = contour
                .edges
                .iter()
                .map(|e| e.curve.geometry_piece())
                .collect::<Result<Vec<_>, _>>()
            else {
                continue;
            };
            out.extend(notches(&joined(pieces)).iter().map(Notch::tear));
        }
    }
    out
}

#[cfg(test)]
#[path = "flat_tears_tests.rs"]
mod tests;
