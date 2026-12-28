// SPDX-License-Identifier: MIT
//! What a view's local sections leave of the faces it is shaded with
//! (mitcad#3519, mitcad#7142): a triangle is cut along the boundary and
//! where it passes the plane of the cut, as the kernel cuts the bodies its
//! lines are drawn from.
//!
//! All of it is told in the view's own coordinates, a point's third being
//! how far it lies toward the eye. What a local section leaves is told as
//! convex parts of that space ([`LegPart`]): all that lies behind its plane,
//! and nearer the eye what lies outside its boundary, cut into triangles
//! round it as far as a box and without an end beyond the box.

use mitcad_model::sketch::region_triangles::region_triangles;
use mitcad_model_drawing::shade::Gradient;
use mitcad_model_drawing::shade_order::Facet;
use mitcad_model_drawing::{LegPart, LocalCut, P2, triangle_pieces};

/// How far round the boundary the box lies, in parts of its size.
const ROUND: f64 = 0.1;

/// What a local section whose plane lies at `level` toward the eye leaves
/// of a view, in parts that share no space.
fn left_by(boundary: &[P2], level: f64) -> Vec<LegPart> {
    let plane = [0.0, 0.0, level];
    // Nearer the eye than the plane, to the left of each of these lines.
    let nearer = |lines: &[[P2; 2]]| {
        let mut sides = vec![(plane, [0.0, 0.0, 1.0])];
        sides.extend(lines.iter().map(|[a, b]| {
            let (x, y) = (b[0] - a[0], b[1] - a[1]);
            let length = x.hypot(y);
            ([a[0], a[1], 0.0], [-y / length, x / length, 0.0])
        }));
        LegPart::beyond(&sides)
    };
    let ends = |k: usize| {
        let (low, high) = boundary
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), p| {
                (low.min(p[k]), high.max(p[k]))
            });
        (low, high)
    };
    let ((x0, x1), (y0, y1)) = (ends(0), ends(1));
    let round = ROUND * (x1 - x0).max(y1 - y0);
    let (x0, x1, y0, y1) = (x0 - round, x1 + round, y0 - round, y1 + round);
    // The box's corners, counter-clockwise.
    let [a, b, c, d] = [[x0, y0], [x1, y0], [x1, y1], [x0, y1]];
    let mut parts = vec![
        LegPart::beyond(&[(plane, [0.0, 0.0, -1.0])]),
        nearer(&[[a, d]]),
        nearer(&[[c, b]]),
        nearer(&[[b, a], [d, a], [b, c]]),
        nearer(&[[d, c], [d, a], [b, c]]),
    ];
    let mut points = boundary.to_vec();
    let n = points.len() as u32;
    points.extend([a, b, c, d]);
    let hole: Vec<u32> = (0..n).collect();
    for triangle in region_triangles(&points, &[n, n + 1, n + 2, n + 3], &[hole]) {
        let [p, q, r] = triangle.map(|i| points[i as usize]);
        parts.push(nearer(&[[p, q], [q, r], [r, p]]));
    }
    parts
}

/// The triangles of a shaded view (each with its gradient and its body's
/// index among those shown) without what its local sections take away of
/// the bodies they cut, `front` the front of what the view shows toward the
/// eye. A body left whole (`whole`, by its index) stays. A piece keeps its
/// triangle's gradient, which is exact over any part of it.
pub(super) fn cut(
    mut facets: Vec<(Facet, Gradient, usize)>,
    local: &[LocalCut],
    front: f64,
    whole: &[usize],
) -> Vec<(Facet, Gradient, usize)> {
    for section in local {
        let parts = left_by(&section.boundary, section.plane_at(front));
        let mut kept = Vec::with_capacity(facets.len());
        for (facet, paint, owner) in facets {
            if whole.contains(&owner) {
                kept.push((facet, paint, owner));
                continue;
            }
            let corners: [[f64; 3]; 3] = std::array::from_fn(|i| {
                let [x, y] = facet.points[i];
                [x, y, facet.depths[i]]
            });
            for piece in triangle_pieces(&parts, &corners) {
                let at: Vec<[f64; 3]> = piece
                    .iter()
                    .map(|w| {
                        std::array::from_fn(|k| (0..3).map(|i| w[i] * corners[i][k]).sum::<f64>())
                    })
                    .collect();
                for i in 1..at.len().saturating_sub(1) {
                    let part = [at[0], at[i], at[i + 1]];
                    let facet = Facet {
                        points: part.map(|p| [p[0], p[1]]),
                        depths: part.map(|p| p[2]),
                    };
                    kept.push((facet, paint, owner));
                }
            }
        }
        facets = kept;
    }
    facets
}
