// SPDX-License-Identifier: MIT
//! A shaded view's faces painted so that the nearest face shows at each
//! point (mitcad#5141): a long thin strip in front of a small wall whose
//! middle is nearer (a fillet's band beside a counterbore), three bars
//! each in front of the next, two faces that pass through each other, and
//! faces that do not overlap, which keep their order and stay whole.

use super::P2;
use super::shade_order::{Facet, check, nearest_at, visible};

/// A facet whose corners lie at the depths `depth` gives.
fn facet(points: [P2; 3], depth: impl Fn(P2) -> f64) -> Facet {
    Facet {
        points,
        depths: points.map(depth),
    }
}

/// A convex quadrilateral (counter-clockwise) as two facets of one plane.
fn quad(corners: [P2; 4], depth: impl Fn(P2) -> f64 + Copy) -> [Facet; 2] {
    let [a, b, c, d] = corners;
    [facet([a, b, c], depth), facet([a, c, d], depth)]
}

/// The facets painted by their middles' depths, the farthest first: the
/// order before mitcad#5141.
fn by_middles(facets: &[Facet]) -> Vec<(Vec<P2>, usize)> {
    let mut order: Vec<usize> = (0..facets.len()).collect();
    order.sort_by(|a, b| {
        facets[*a]
            .middle_depth()
            .total_cmp(&facets[*b].middle_depth())
    });
    order
        .into_iter()
        .map(|k| (facets[k].points.to_vec(), k))
        .collect()
}

/// Whether a polygon is convex and counter-clockwise (the PDF fans each
/// into triangles).
fn convex(poly: &[P2]) -> bool {
    let n = poly.len();
    n >= 3
        && (0..n).all(|i| {
            let (a, b, c) = (poly[i], poly[(i + 1) % n], poly[(i + 2) % n]);
            (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0]) >= -1e-9
        })
}

/// The facets' visible order, checked: the nearest facet painted last at
/// every sample point, nothing left unpainted, each polygon convex and of
/// one of the facets.
fn shows_nearest(facets: &[Facet]) -> Vec<(Vec<P2>, usize)> {
    let painted = visible(facets);
    let seen = check(facets, &painted, 400);
    assert!(seen.samples > 1000, "{seen:?}");
    assert_eq!(seen.hidden_shown, 0, "{seen:?}");
    assert_eq!(seen.unpainted, 0, "{seen:?}");
    for (poly, k) in &painted {
        assert!(convex(poly), "{poly:?}");
        assert!(*k < facets.len());
    }
    painted
}

#[test]
fn a_long_strip_in_front_hides_a_wall_whose_middle_is_nearer() {
    // A plate far behind; a fillet's band 100 mm long and 4 mm wide,
    // falling away from the eye along its length; a hole's wall behind the
    // band's near end, its middle nearer than either of the band's long
    // triangles' middles.
    let mut facets = Vec::new();
    facets.extend(quad(
        [[-10.0, -10.0], [110.0, -10.0], [110.0, 14.0], [-10.0, 14.0]],
        |_| -20.0,
    ));
    let band = quad([[0.0, 0.0], [100.0, 0.0], [100.0, 4.0], [0.0, 4.0]], |p| {
        10.0 - 0.2 * p[0]
    });
    facets.extend(band);
    let wall = quad([[5.0, 1.0], [8.0, 1.0], [8.0, 3.0], [5.0, 3.0]], |p| {
        6.0 - 0.1 * p[1]
    });
    facets.extend(wall);
    for w in &wall {
        for b in &band {
            assert!(w.middle_depth() > b.middle_depth());
        }
    }

    // Before: the wall, nearer by its middle, painted over the band.
    let before = check(&facets, &by_middles(&facets), 400);
    assert!(before.hidden_shown > 0, "{before:?}");
    assert!(before.worst > 2.0, "{before:?}");

    // Now the band over it; nothing needed cutting: each facet whole,
    // once.
    let painted = shows_nearest(&facets);
    assert_eq!(painted.len(), facets.len());
    let mut seen: Vec<usize> = painted.iter().map(|(_, k)| *k).collect();
    seen.sort_unstable();
    assert_eq!(seen, (0..facets.len()).collect::<Vec<_>>());
    let at = |k: usize| painted.iter().position(|(_, f)| *f == k).unwrap();
    // The plate first, the wall before the band's triangle over it.
    assert!(at(0) < at(4) && at(1) < at(4));
    assert!(at(4) < at(2) || at(4) < at(3));
    assert!(at(5) < at(2) || at(5) < at(3));
}

#[test]
fn three_bars_each_in_front_of_the_next_are_cut() {
    // The sides of a triangle as long thin triangles, each from a point
    // before its start to a wide end past its end, rising toward the eye
    // along it: at each corner the wide end of the one ending there lies
    // over the point of the one starting there, all the way round.
    let corners: [P2; 3] = [[0.0, 0.0], [40.0, 0.0], [20.0, 34.0]];
    let mut facets = Vec::new();
    for k in 0..3 {
        let s = corners[(k + 2) % 3];
        let e = corners[k];
        let d = [e[0] - s[0], e[1] - s[1]];
        let length = (d[0] * d[0] + d[1] * d[1]).sqrt();
        let u = [d[0] / length, d[1] / length];
        let n = [-u[1], u[0]];
        let at = |along: f64, across: f64| {
            [
                s[0] + u[0] * along + n[0] * across,
                s[1] + u[1] * along + n[1] * across,
            ]
        };
        let depth = move |p: P2| {
            let along = (p[0] - s[0]) * u[0] + (p[1] - s[1]) * u[1];
            10.0 * (along + 6.0) / (length + 12.0)
        };
        facets.push(facet(
            [at(-6.0, 0.0), at(length + 3.0, -3.0), at(length + 3.0, 3.0)],
            depth,
        ));
    }
    // Whatever order whole facets are painted in, one corner is wrong.
    let before = check(&facets, &by_middles(&facets), 400);
    assert!(before.hidden_shown > 0, "{before:?}");
    let painted = shows_nearest(&facets);
    assert!(cut(&facets, &painted), "{painted:?}");
}

/// Whether some facet is painted as pieces rather than whole.
fn cut(facets: &[Facet], painted: &[(Vec<P2>, usize)]) -> bool {
    painted
        .iter()
        .any(|(poly, k)| *poly != facets[*k].points.to_vec())
}

#[test]
fn faces_that_pass_through_each_other_are_split_where_they_cross() {
    // A square square to the eye and a smaller one tilted through it: its
    // right half in front, its left half behind.
    let mut facets = Vec::new();
    facets.extend(quad(
        [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        |_| 0.0,
    ));
    facets.extend(quad(
        [[2.0, 2.0], [8.0, 2.0], [8.0, 8.0], [2.0, 8.0]],
        |p| p[0] - 5.0,
    ));
    let before = check(&facets, &by_middles(&facets), 400);
    assert!(before.hidden_shown > 0, "{before:?}");
    let painted = shows_nearest(&facets);
    assert!(cut(&facets, &painted), "{painted:?}");
}

#[test]
fn faces_apart_keep_their_order_and_stay_whole() {
    let facets = [
        facet([[0.0, 0.0], [4.0, 0.0], [0.0, 4.0]], |_| 3.0),
        facet([[10.0, 0.0], [14.0, 0.0], [10.0, 4.0]], |_| 1.0),
        // Clockwise: painted counter-clockwise.
        facet([[20.0, 0.0], [20.0, 4.0], [24.0, 0.0]], |_| 2.0),
        // Seen edge on: no area on paper, left out.
        facet([[30.0, 0.0], [32.0, 0.0], [34.0, 0.0]], |p| p[0]),
    ];
    let painted = visible(&facets);
    assert_eq!(
        painted,
        vec![
            (facets[1].points.to_vec(), 1),
            (vec![[24.0, 0.0], [20.0, 4.0], [20.0, 0.0]], 2),
            (facets[0].points.to_vec(), 0),
        ]
    );
    assert_eq!(check(&facets, &painted, 200).hidden_shown, 0);
    assert!(visible(&[]).is_empty());
}

#[test]
fn faces_in_one_plane_are_painted_once_each() {
    // Two bodies' faces flush with each other, overlapping: no order
    // between them is wrong, and neither is cut.
    let mut facets = Vec::new();
    facets.extend(quad(
        [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        |p| 0.5 * p[0] + 0.25 * p[1],
    ));
    facets.extend(quad(
        [[5.0, 5.0], [15.0, 5.0], [15.0, 15.0], [5.0, 15.0]],
        |p| 0.5 * p[0] + 0.25 * p[1],
    ));
    let painted = shows_nearest(&facets);
    assert_eq!(painted.len(), facets.len());
}

#[test]
fn the_facet_nearest_the_eye_at_a_point_is_found() {
    // A square at depth 1 and one before it at depth 2, overlapping from
    // (5, 5) to (10, 10) (mitcad#6258: the body a right click means).
    let mut facets = Vec::new();
    facets.extend(quad(
        [[5.0, 5.0], [15.0, 5.0], [15.0, 15.0], [5.0, 15.0]],
        |_| 2.0,
    ));
    facets.extend(quad(
        [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]],
        |_| 1.0,
    ));
    let square = |at: P2| nearest_at(&facets, at).map(|i| i / 2);
    assert_eq!(square([8.0, 7.0]), Some(0));
    assert_eq!(square([3.0, 2.0]), Some(1));
    assert_eq!(square([12.0, 13.0]), Some(0));
    assert_eq!(square([12.0, 2.0]), None);
    assert_eq!(nearest_at(&[], [0.0, 0.0]), None);
}
