// SPDX-License-Identifier: MIT
//! A developed Sheet Cut from a sketch parallel to its face (mitcad#4772,
//! GitHub #1634), with no kernel: the wall of a channel's flange, its
//! material at x in [8, 10] (t = 2), its chart's front frame on x = 8 with
//! its u along z and its v along y. A sketch on the plane x = x0 (normal +x,
//! its x along -z and its y along y, as on the YZ plane) maps a point onto
//! the same chart point at every offset: on the front (8), on the back
//! (10), inside the material (9), between the channel's walls (-12.5) and
//! in front of the wall (20). The on-surface map that Perforate, Bead and
//! Punch keep takes the two surfaces only; a sketch that is not parallel to
//! the wall maps nowhere. The bends of a cut with two faces go each to the
//! face nearer to it.

use super::{bends_by_panel, sketch_parallel_map, sketch_surface_map};
use crate::ids::FeatureUid;
use crate::profile::SketchFrame;
use crate::sheet::{BendId, MaterialParity, PanelId, SheetDomainRef};

const T: f64 = 2.0;

/// The wall's chart: front on x = 8, normal -x, the material behind it
/// towards +x.
fn wall() -> (SketchFrame, MaterialParity) {
    (
        SketchFrame {
            origin: [8.0, 0.0, 3.0],
            x_axis: [0.0, 0.0, 1.0],
            y_axis: [0.0, 1.0, 0.0],
        },
        MaterialParity::Negative,
    )
}

/// A sketch on the plane x = `x0`, as on the YZ plane.
fn yz_at(x0: f64) -> SketchFrame {
    SketchFrame {
        origin: [x0, 0.0, 0.0],
        x_axis: [0.0, 0.0, -1.0],
        y_axis: [0.0, 1.0, 0.0],
    }
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
}

#[test]
fn a_parallel_sketch_maps_alike_at_every_offset() {
    let (frame, parity) = wall();
    // The sketch point (-5, 10) is z = 5, y = 10: on the wall's chart 2 mm
    // above its origin's z = 3, at v = 10.
    for x0 in [8.0, 10.0, 9.0, -12.5, 0.0, 20.0, -40.0] {
        let map = sketch_parallel_map(yz_at(x0), frame).expect("parallel");
        let at = map.point([-5.0, 10.0]);
        assert!(near(at, [2.0, 10.0]), "x0 = {x0}: {at:?}");
        // The on-surface map agrees where it applies: on the front and the
        // back surface only.
        let surface = sketch_surface_map(yz_at(x0), frame, parity, T);
        if x0 == 8.0 || x0 == 10.0 {
            assert_eq!(surface, Some(map), "x0 = {x0}");
        } else {
            assert_eq!(surface, None, "x0 = {x0}");
        }
    }
}

#[test]
fn a_sketch_facing_the_other_way_maps_mirrored() {
    let (frame, _) = wall();
    // Normal -x: its x along +z. The same 3D point (z = 5, y = 10) is the
    // sketch point (5, 10).
    let reversed = SketchFrame {
        origin: [-12.5, 0.0, 0.0],
        x_axis: [0.0, 0.0, 1.0],
        y_axis: [0.0, 1.0, 0.0],
    };
    let map = sketch_parallel_map(reversed, frame).expect("parallel");
    assert!(near(map.point([5.0, 10.0]), [2.0, 10.0]));
}

#[test]
fn a_sketch_not_parallel_maps_nowhere() {
    let (frame, parity) = wall();
    // The XY plane, square to the wall.
    let square = SketchFrame {
        origin: [0.0, 0.0, 0.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 1.0, 0.0],
    };
    assert_eq!(sketch_parallel_map(square, frame), None);
    // Tilted by a thousandth of a radian about y.
    let a: f64 = 1e-3;
    let tilted = SketchFrame {
        origin: [8.0, 0.0, 0.0],
        x_axis: [a.sin(), 0.0, -a.cos()],
        y_axis: [0.0, 1.0, 0.0],
    };
    assert_eq!(sketch_parallel_map(tilted, frame), None);
    assert_eq!(sketch_surface_map(tilted, frame, parity, T), None);
}

#[test]
fn each_bend_goes_with_the_nearer_face() {
    let panel = |f: u64| PanelId {
        feature: FeatureUid(f),
        slot: 0,
    };
    let bend = |f: u64| BendId {
        feature: FeatureUid(f),
        slot: 0,
    };
    // A channel: flange 4 - bend 4 - web 3 - bend 5 - flange 5, and a
    // lip 6 on flange 5 through bend 6.
    let (p, b) = (SheetDomainRef::Panel, SheetDomainRef::Bend);
    let seams = [
        (p(panel(4)), b(bend(4))),
        (b(bend(4)), p(panel(3))),
        (p(panel(3)), b(bend(5))),
        (b(bend(5)), p(panel(5))),
        (p(panel(5)), b(bend(6))),
        (b(bend(6)), p(panel(6))),
    ];
    let open = [bend(4), bend(5), bend(6)];
    let (first, second) = bends_by_panel(&seams, panel(4), panel(5), &open);
    assert_eq!(first, vec![bend(4)]);
    assert_eq!(second, vec![bend(5), bend(6)]);
    // The faces swapped, the bends follow them.
    let (first, second) = bends_by_panel(&seams, panel(5), panel(4), &open);
    assert_eq!(first, vec![bend(5), bend(6)]);
    assert_eq!(second, vec![bend(4)]);
    // A bend between the two faces, as near to both, goes with the first
    // face; one only the second face reaches goes with it.
    let seams = [
        (p(panel(4)), b(bend(7))),
        (b(bend(7)), p(panel(6))),
        (p(panel(5)), b(bend(8))),
        (b(bend(8)), p(panel(9))),
    ];
    let (first, second) = bends_by_panel(&seams, panel(4), panel(6), &[bend(7)]);
    assert_eq!((first, second), (vec![bend(7)], vec![]));
    let (first, second) = bends_by_panel(&seams, panel(4), panel(5), &[bend(8)]);
    assert_eq!((first, second), (vec![], vec![bend(8)]));
}
