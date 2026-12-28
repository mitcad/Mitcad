// SPDX-License-Identifier: MIT
//! Stock Contours' open sides and its check of the part inside the area
//! (adaptive bug 8, a user's part: a floor open along the stock's top and
//! left edges and the part's rim, whose walls are a long ellipse's end and
//! a rib).

#[allow(unused_imports)]
use crate::ops::*;

use super::*;

fn outline(points: &[[f64; 2]]) -> Contour {
    Contour::closed(points.iter().map(|p| Vertex::line(p[0], p[1])).collect())
}

const STOCK: [[f64; 2]; 2] = [[0.0, 0.0], [100.0, 60.0]];
const FAR: [[f64; 2]; 2] = [[-50.0, -50.0], [150.0, 110.0]];

#[test]
fn closest_boundary_runs_straight_out_from_an_end_on_the_stock_s_edge() {
    // Open from A (30, 60) on the top edge round the stock's corner to B
    // (40, 10); walls B, C, A. A's nearest side is the top, which leans
    // back from the open side's way out (the chord A-B faces left and a
    // little down), yet runs straight out of the stock.
    let outer = outline(&[
        [30.0, 60.0],
        [0.0, 60.0],
        [0.0, 0.0],
        [40.0, 10.0],
        [50.0, 30.0],
    ]);
    assert!(outer.area() > 0.0);
    let open = [true, true, true, false, false];
    let extended = extend(&outer, &open, ExtensionMethod::ClosestBoundary, STOCK, FAR)
        .unwrap_or_else(|r| panic!("{}", r.message));
    assert!(extended.area() > outer.area());
    // Run out above A, to the left and below B; the walls kept.
    for q in [[29.5, 80.0], [-20.0, 30.0], [39.5, -20.0], [30.0, 40.0]] {
        assert!(extended.contains(q), "{q:?}");
    }
    assert!(!extended.contains([55.0, 20.0]));
    assert!(!extended.contains([30.5, 80.0]));
    // Parallel and Tangent as before.
    for method in [ExtensionMethod::Parallel, ExtensionMethod::Tangent] {
        assert!(
            extend(&outer, &open, method, STOCK, FAR).is_ok(),
            "{method:?}"
        );
    }
}

#[test]
fn an_extension_turned_back_into_the_pocket_is_still_refused() {
    // As above with a notch: A (30, 50) a corner under the pocket's part
    // up to y 58, so straight up from A runs back through the pocket.
    let outer = outline(&[
        [30.0, 50.0],
        [0.0, 50.0],
        [0.0, 0.0],
        [40.0, 10.0],
        [60.0, 10.0],
        [60.0, 58.0],
        [25.0, 58.0],
    ]);
    assert!(outer.area() > 0.0);
    let open = [true, true, true, false, false, false, false];
    let refused = extend(&outer, &open, ExtensionMethod::ClosestBoundary, STOCK, FAR)
        .expect_err("runs back into the pocket");
    assert!(refused.message.contains("runs back into the pocket"));
    assert_eq!(refused.at, Some([30.0, 50.0]));
}

/// A wall of the part standing 5 above a bottom of 0 along the region's
/// front edge (y 0), its corner at `y`.
fn wall_to(y: f64) -> Part {
    Part {
        triangles: vec![[[10.0, -5.0, 5.0], [20.0, -5.0, 5.0], [15.0, y, 5.0]]],
    }
}

#[test]
fn a_curved_wall_s_point_within_the_outline_s_tolerance_does_not_stand_inside() {
    // The outline's lines stand for a curved wall within 0.005 and the
    // mesh's for its faces within 0.005: a corner of the wall 0.008 inside
    // the outline is the same wall (bug 8 found one 0.006 inside); one
    // 0.05 inside stands in the area.
    let region = Region::new(Contour::rectangle([0.0, 0.0], [50.0, 40.0]), Vec::new());
    assert_eq!(stray(&wall_to(0.008), 0.0, STOCK, 10.0, &region), None);
    assert_eq!(
        stray(&wall_to(0.05), 0.0, STOCK, 10.0, &region),
        Some([15.0, 0.05])
    );
    // Below the bottom it is no wall at all.
    assert_eq!(stray(&wall_to(5.0), 6.0, STOCK, 10.0, &region), None);
}

/// Which operations are out of date in an older design because a face's
/// holes are cut over (mitcad#7120): a Pocket on a picked face, not one
/// with Stock Contours or on a sketch profile, whose paths stayed.
#[test]
fn only_a_pocket_on_a_face_without_stock_contours_goes_over_holes() {
    const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
    let face = serde_json::json!({
        "kind": "face", "body": "F2.b0", "face": format!("F2:end({R})")});
    let region = serde_json::json!({"kind": "region", "sketch": "F1", "region": R});
    let op = |kind: &str, inputs: &[&serde_json::Value], stock_contours: bool| -> CamOperation {
        serde_json::from_value(serde_json::json!({
            "id": 1, "name": "Cut", "kind": {"type": kind}, "tool": 1,
            "inputs": inputs, "stock_contours": stock_contours}))
        .unwrap()
    };
    assert!(pocket_over_holes(&op("pocket", &[&face], false)));
    assert!(pocket_over_holes(&op("pocket", &[&region, &face], false)));
    assert!(!pocket_over_holes(&op("pocket", &[&face], true)));
    assert!(!pocket_over_holes(&op("pocket", &[&region], false)));
    assert!(!pocket_over_holes(&op("facing", &[&face], false)));
}

/// A piece of floor level with the one round it does not go down, however
/// the part goes down beside it; one with a hole in it does.
#[test]
fn a_loop_goes_down_by_what_is_under_it_alone() {
    let flat = |lo: [f64; 2], hi: [f64; 2], z: f64| {
        let p = [[lo[0], lo[1]], [hi[0], lo[1]], hi, [lo[0], hi[1]]].map(|q| [q[0], q[1], z]);
        [[p[0], p[1], p[2]], [p[0], p[2], p[3]]]
    };
    let floor = |deep: f64| Part {
        triangles: [
            flat([0.0, 0.0], [20.0, 20.0], 0.0),
            flat([20.0, 0.0], [40.0, 20.0], deep),
        ]
        .concat(),
    };
    let left = Contour::rectangle([5.0, 5.0], [15.0, 15.0]);
    let right = Contour::rectangle([25.0, 5.0], [35.0, 15.0]);
    assert!(!floor(-3.0).goes_down(0.0, &left));
    assert!(floor(-3.0).goes_down(0.0, &right));
    assert!(!floor(0.0).goes_down(0.0, &right));
    // Nothing of the part there: a through hole.
    assert!(floor(0.0).goes_down(0.0, &Contour::rectangle([45.0, 5.0], [55.0, 15.0])));
}

/// A square frustum on the floor (Z 0) centred at (20, 15): `base` and
/// `top` its half-widths at Z 0 and Z 5, its four sides and its top.
fn frustum(base: f64, top: f64) -> Part {
    let c = [20.0, 15.0];
    let ring = |h: f64, z: f64| {
        [[-h, -h], [h, -h], [h, h], [-h, h]].map(|d| [c[0] + d[0], c[1] + d[1], z])
    };
    let (lo, hi) = (ring(base, 0.0), ring(top, 5.0));
    let mut triangles = Vec::new();
    for i in 0..4 {
        let j = (i + 1) % 4;
        triangles.push([lo[i], lo[j], hi[j]]);
        triangles.push([lo[i], hi[j], hi[i]]);
    }
    triangles.push([hi[0], hi[1], hi[2]]);
    triangles.push([hi[0], hi[2], hi[3]]);
    Part { triangles }
}

/// A boss inside a picked outline is found as an island, its
/// footprint above the bottom, not a section at one height: a drafted
/// boss its foot (or its section where the bottom cuts it), an
/// overhanging one its widest, the top; grown by the mesh's deviation.
#[test]
fn bosses_inside_an_outline_are_their_footprint_above_the_bottom() {
    let region = Region::new(
        outline(&[[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]]),
        vec![],
    );
    let grow = 2.0 * CAM_SURFACE_DEVIATION + 1e-3;
    for (base, top, bottom, half) in [
        (5.0, 3.0, -1.0, 5.0),
        (5.0, 3.0, 2.0, 4.2),
        (3.0, 5.0, -1.0, 5.0),
        (3.0, 5.0, 2.0, 5.0),
    ] {
        let found = with_bosses(&frustum(base, top), bottom, &region).expect("a boss");
        assert_eq!(found.islands.len(), 1, "{base} {top} {bottom}");
        let (lo, hi) = found.islands[0].bounds().unwrap();
        let case = format!("{base} {top} {bottom}: {lo:?} {hi:?}");
        assert!((lo[0] - (20.0 - half - grow)).abs() < 1e-3, "{case}");
        assert!((hi[1] - (15.0 + half + grow)).abs() < 1e-3, "{case}");
        assert!(
            stray(&frustum(base, top), bottom, STOCK, 10.0, &found).is_none(),
            "{case}"
        );
    }
    // Wholly below the bottom: nothing.
    assert!(with_bosses(&frustum(5.0, 3.0), 6.0, &region).is_none());
}
