// SPDX-License-Identifier: MIT
//! The boundaries of a code's dark modules (mitcad#473): islands and
//! contacts at a corner make loops of their own, each a region.

use std::collections::BTreeSet;

use crate::code::boundaries;
use crate::geometry::Curve2;
use crate::ids::EntityUid;
use crate::regions::{RegionCurve, regions};
use crate::text::composite;
use crate::topo::CurveId;

/// The signed area of a loop (counter-clockwise positive).
fn area(l: &[[i64; 2]]) -> i64 {
    let n = l.len();
    (0..n)
        .map(|i| l[i][0] * l[(i + 1) % n][1] - l[(i + 1) % n][0] * l[i][1])
        .sum::<i64>()
        / 2
}

/// A loop as the contour `j` of a glyph.
fn contour(j: u32, l: &[[i64; 2]]) -> RegionCurve {
    let k = l.len();
    let at = |i: usize| [l[i % k][0] as f64, l[i % k][1] as f64];
    let parts: Vec<Curve2> = (0..k)
        .map(|i| Curve2::Line {
            a: at(i),
            b: at(i + 1),
        })
        .collect();
    RegionCurve {
        uid: CurveId::Glyph {
            text: EntityUid(1),
            glyph: 0,
            contour: j,
        },
        curve: composite(&parts).unwrap(),
        parts,
        edges: Vec::new(),
    }
}

#[test]
fn code_boundaries_keep_islands_and_corner_contacts_apart() {
    // A ring of eight dark modules round a light one, and a module that
    // touches the ring's corner only.
    let dark = [
        true, true, true, false, //
        true, false, true, false, //
        true, true, true, false, //
        false, false, false, true,
    ];
    let loops = boundaries(4, &dark);
    let mut areas: Vec<i64> = loops.iter().map(|l| area(l)).collect();
    areas.sort_unstable();
    // The ring's outside (9, counter-clockwise), its island (-1,
    // clockwise) and the lone module (1).
    assert_eq!(areas, vec![-1, 1, 9], "{loops:?}");
    // A C whose ends touch at a corner: its outside and the light module it
    // almost encloses are two loops that touch there, not one loop that
    // passes the corner twice.
    let c_shape = [
        true, true, false, //
        true, false, true, //
        true, true, true,
    ];
    let loops = boundaries(3, &c_shape);
    let mut areas: Vec<i64> = loops.iter().map(|l| area(l)).collect();
    areas.sort_unstable();
    assert_eq!(areas, vec![-1, 8], "{loops:?}");
    for l in &loops {
        let distinct: BTreeSet<[i64; 2]> = l.iter().copied().collect();
        assert_eq!(distinct.len(), l.len(), "{l:?}");
    }
    // As sketch profiles: the C (7 modules) and the light module, each a
    // region of its own.
    let curves: Vec<RegionCurve> = (0..).zip(&loops).map(|(j, l)| contour(j, l)).collect();
    let mut found: Vec<f64> = regions(&curves).iter().map(|r| r.area).collect();
    found.sort_by(f64::total_cmp);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        (found[0] - 1.0).abs() < 1e-6 && (found[1] - 7.0).abs() < 1e-6,
        "{found:?}"
    );
    // Contours whose corners touch where a side of each runs on in one
    // line (x = 3 below and above the corner): each is a region, as the
    // sides leaving the corner go (the derivative of a composite curve on
    // the edge's own side of a knot).
    let a = [[0, 8], [3, 8], [3, 9], [0, 9]];
    let b = [
        [0, 10],
        [2, 10],
        [2, 11],
        [3, 11],
        [3, 9],
        [4, 9],
        [4, 13],
        [0, 13],
    ];
    let mut found: Vec<f64> = regions(&[contour(0, &a), contour(1, &b)])
        .iter()
        .map(|r| r.area)
        .collect();
    found.sort_by(f64::total_cmp);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        (found[0] - 3.0).abs() < 1e-6 && (found[1] - 12.0).abs() < 1e-6,
        "{found:?}"
    );
}
