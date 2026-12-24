// SPDX-License-Identifier: MIT
//! The area triangles cover seen down Z (mitcad#5415): one region per
//! piece of it, islands kept, overlaps and edges shared between faces
//! joined, walls seen edge-on covering nothing.

use std::f64::consts::PI;

use crate::covered::covered_regions;
use crate::geom::Region;

type Triangle = [[f64; 3]; 3];

/// The rectangle from `min` to `max` at height `z` as two triangles,
/// counter-clockwise seen from above (`up`) or clockwise.
fn rectangle(min: [f64; 2], max: [f64; 2], z: f64, up: bool) -> Vec<Triangle> {
    let a = [min[0], min[1], z];
    let b = [max[0], min[1], z];
    let c = [max[0], max[1], z];
    let d = [min[0], max[1], z];
    if up {
        vec![[a, b, c], [a, c, d]]
    } else {
        vec![[a, c, b], [a, d, c]]
    }
}

fn area(region: &Region) -> f64 {
    region.outer.area() + region.islands.iter().map(|i| i.area()).sum::<f64>()
}

/// A bowl: the lower half of a sphere of `radius` round `center`, `rings`
/// rings of `sectors` triangles, its height at a point the sphere's below
/// the center.
fn bowl(center: [f64; 3], radius: f64, rings: usize, sectors: usize) -> Vec<Triangle> {
    let at = |ring: usize, sector: usize| {
        let polar = PI / 2.0 * ring as f64 / rings as f64;
        let azimuth = 2.0 * PI * sector as f64 / sectors as f64;
        let r = radius * polar.sin();
        [
            center[0] + r * azimuth.cos(),
            center[1] + r * azimuth.sin(),
            center[2] - radius * polar.cos(),
        ]
    };
    let mut out = Vec::new();
    for ring in 0..rings {
        for sector in 0..sectors {
            let next = (sector + 1) % sectors;
            let (a, b) = (at(ring, sector), at(ring, next));
            let (c, d) = (at(ring + 1, next), at(ring + 1, sector));
            if ring > 0 {
                out.push([a, b, c]);
            }
            out.push([a, c, d]);
        }
    }
    out
}

#[test]
fn two_triangles_of_a_square_make_one_region_of_its_corners() {
    let regions = covered_regions(&rectangle([0.0, 0.0], [10.0, 5.0], 3.0, true));
    assert_eq!(regions.len(), 1);
    let region = &regions[0];
    assert!(region.islands.is_empty());
    assert_eq!(region.outer.vertices.len(), 4);
    assert!(region.outer.is_ccw());
    assert!((area(region) - 50.0).abs() < 1e-9);
    region.validate().unwrap();
}

#[test]
fn an_underside_counts_and_a_vertical_wall_covers_nothing() {
    let below = covered_regions(&rectangle([0.0, 0.0], [4.0, 4.0], 0.0, false));
    assert_eq!(below.len(), 1);
    assert!((area(&below[0]) - 16.0).abs() < 1e-9);
    let wall: Vec<Triangle> = vec![
        [[0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [5.0, 0.0, 4.0]],
        [[0.0, 0.0, 0.0], [5.0, 0.0, 4.0], [0.0, 0.0, 4.0]],
    ];
    assert!(covered_regions(&wall).is_empty());
    assert!(covered_regions(&[]).is_empty());
}

#[test]
fn overlapping_and_touching_pieces_join_and_apart_ones_do_not() {
    // Two 2 x 2 squares overlapping by 1 x 1 at different heights.
    let mut overlapping = rectangle([0.0, 0.0], [2.0, 2.0], 0.0, true);
    overlapping.extend(rectangle([1.0, 1.0], [3.0, 3.0], 5.0, true));
    let regions = covered_regions(&overlapping);
    assert_eq!(regions.len(), 1);
    assert!((area(&regions[0]) - 7.0).abs() < 1e-9);
    assert_eq!(regions[0].outer.vertices.len(), 8);
    // Side by side along an edge, its points not shared: one region.
    let mut beside = rectangle([0.0, 0.0], [2.0, 2.0], 0.0, true);
    beside.extend(rectangle([2.0, -1.0], [4.0, 3.0], 1.0, true));
    let regions = covered_regions(&beside);
    assert_eq!(regions.len(), 1);
    assert!((area(&regions[0]) - 12.0).abs() < 1e-9);
    // Corner to corner: two regions, each of its own four corners.
    let mut corner = rectangle([0.0, 0.0], [2.0, 2.0], 0.0, true);
    corner.extend(rectangle([2.0, 2.0], [4.0, 4.0], 0.0, true));
    let regions = covered_regions(&corner);
    assert_eq!(regions.len(), 2);
    for region in &regions {
        assert_eq!(region.outer.vertices.len(), 4);
        assert!((area(region) - 4.0).abs() < 1e-9);
    }
    // Apart: two.
    let mut apart = rectangle([0.0, 0.0], [1.0, 1.0], 0.0, true);
    apart.extend(rectangle([5.0, 0.0], [6.0, 1.0], 0.0, true));
    assert_eq!(covered_regions(&apart).len(), 2);
}

#[test]
fn a_ring_keeps_its_hole_and_a_piece_inside_the_hole_is_its_own() {
    // A 10 x 10 frame 2 wide round a 6 x 6 hole, with a 2 x 2 square in
    // the hole's middle.
    let mut ring = Vec::new();
    ring.extend(rectangle([0.0, 0.0], [10.0, 2.0], 0.0, true));
    ring.extend(rectangle([0.0, 8.0], [10.0, 10.0], 0.0, true));
    ring.extend(rectangle([0.0, 2.0], [2.0, 8.0], 0.0, true));
    ring.extend(rectangle([8.0, 2.0], [10.0, 8.0], 0.0, true));
    ring.extend(rectangle([4.0, 4.0], [6.0, 6.0], 0.0, true));
    let mut regions = covered_regions(&ring);
    regions.sort_by(|a, b| area(b).total_cmp(&area(a)));
    assert_eq!(regions.len(), 2);
    assert_eq!(regions[0].islands.len(), 1);
    assert!(!regions[0].islands[0].is_ccw());
    assert!((area(&regions[0]) - 64.0).abs() < 1e-9);
    assert!(regions[1].islands.is_empty());
    assert!((area(&regions[1]) - 4.0).abs() < 1e-9);
    for region in &regions {
        region.validate().unwrap();
    }
}

#[test]
fn a_bowl_covers_its_rim_circle_and_its_halves_cover_the_same() {
    let triangles = bowl([20.0, 15.0, 16.0], 10.0, 24, 96);
    let regions = covered_regions(&triangles);
    assert_eq!(regions.len(), 1);
    let rim = &regions[0];
    assert!(rim.islands.is_empty());
    // Its rim's 96 points on the circle of radius 10.
    assert_eq!(rim.outer.vertices.len(), 96);
    for v in &rim.outer.vertices {
        assert!(((v.x - 20.0).hypot(v.y - 15.0) - 10.0).abs() < 1e-9);
    }
    // Split in two faces down the middle: one region, the same outline.
    let (left, right): (Vec<Triangle>, Vec<Triangle>) = triangles
        .iter()
        .partition(|t| t.iter().map(|p| p[0]).sum::<f64>() < 60.0);
    assert!(!left.is_empty() && !right.is_empty());
    let joined = covered_regions(&[left, right].concat());
    assert_eq!(joined.len(), 1);
    assert!(joined[0].islands.is_empty());
    assert!(joined[0].outer.same_outline(&rim.outer, 1e-9));
}

#[test]
fn a_whole_sphere_folds_over_itself_and_covers_one_disc() {
    // The bowl and the same bowl upside down: the sphere's top half over
    // its bottom half.
    let lower = bowl([0.0, 0.0, 0.0], 5.0, 12, 48);
    let upper: Vec<Triangle> = lower
        .iter()
        .map(|t| t.map(|p| [p[0], p[1], -p[2]]))
        .collect();
    let regions = covered_regions(&[lower, upper].concat());
    assert_eq!(regions.len(), 1);
    assert!(regions[0].islands.is_empty());
    let polygon = 48.0 / 2.0 * 25.0 * (2.0 * PI / 48.0).sin();
    assert!((area(&regions[0]) - polygon).abs() < 1e-9);
}

/// Found outlines are grown outward (rounded corners), joined with
/// what they overlap; a kept outline nothing reaches comes back as it is.
#[test]
fn joined_islands_grow_outward_and_join_overlaps() {
    use crate::covered::joined_islands;
    use crate::geom::Contour;
    let square = Contour::rectangle([0.0, 0.0], [2.0, 2.0]);
    let grown = joined_islands(std::slice::from_ref(&square), 0.5, &[]);
    assert_eq!(grown.len(), 1);
    let want = 4.0 + 4.0 * 2.0 * 0.5 + PI * 0.25;
    assert!((grown[0].area() - want).abs() < 1e-6, "{}", grown[0].area());
    // Clockwise in, grown outward all the same.
    let grown = joined_islands(&[square.reversed()], 0.5, &[]);
    assert!((grown[0].area() - want).abs() < 1e-6);
    // Overlapping a kept outline: one island; a far one kept as it is.
    let near = Contour::rectangle([2.2, 0.0], [5.0, 2.0]);
    let far = Contour::rectangle([20.0, 20.0], [21.0, 21.0]).reversed();
    let out = joined_islands(&[square], 0.5, &[near, far.clone()]);
    assert_eq!(out.len(), 2, "{out:?}");
    assert!(out.iter().any(|c| c == &far));
    let joined = out.iter().find(|c| *c != &far).unwrap();
    let (lo, hi) = joined.bounds().unwrap();
    assert!(
        (lo[0] + 0.5).abs() < 1e-6 && (hi[0] - 5.0).abs() < 1e-6,
        "{lo:?} {hi:?}"
    );
}
