// SPDX-License-Identifier: MIT
//! The walls of a cut across a bend told from its result's edges
//! (mitcad#7766), on hand-made charts and edges.

use super::*;
use crate::profile::SketchFrame;

/// A curve of the cut F7 in a chart: a line, by its number.
fn cut_line(slot: u32, start: [f64; 2], end: [f64; 2]) -> MaterialEdge {
    MaterialEdge {
        piece: CurvePieceRef {
            curve: SheetCurveId::Generated {
                feature: FeatureUid(7),
                slot,
            },
            piece: 0,
        },
        curve: BoundedCurve2::from_geometry(SegmentGeometry::Line { start, end }).unwrap(),
    }
}

/// A panel in x <= 0, its front at z = 0 and its back at z = 2, and a bend up
/// about the axis (0, y, 5) from x = 0 on, its front outside (radius 5), its
/// back at radius 3. A window y = 8 ... 12 runs through both: in the panel to
/// x = -5 (curve 0), in the bend to the angle 0.8 (curve 3); curves 1 and 2
/// are its side y = 8. Each is a wall of the cut square to the sheet, but the
/// one in the bend's middle leans to the angle `far_back` on the back. A
/// curve along which the wall no longer runs is not recorded.
#[test]
fn only_walls_square_in_the_bend_are_the_cuts_own() {
    let (panel, bend) = (
        SheetDomainRef::Panel(PanelId {
            feature: FeatureUid(3),
            slot: 0,
        }),
        SheetDomainRef::Bend(BendId {
            feature: FeatureUid(4),
            slot: 0,
        }),
    );
    let region = |edges| {
        vec![MaterialRegion {
            loops: vec![MaterialLoop { edges }],
        }]
    };
    let neutral = 4.0;
    let far = 0.8;
    let charts = [
        SheetPatch {
            domain: panel,
            regions: region(vec![
                cut_line(0, [-5.0, 12.0], [-5.0, 8.0]),
                cut_line(1, [-5.0, 8.0], [0.0, 8.0]),
            ]),
            embedding: SheetEmbedding::Plane {
                front_frame: SketchFrame::XY,
                front_to_back_sign: MaterialParity::Positive,
            },
        },
        SheetPatch {
            domain: bend,
            regions: region(vec![
                cut_line(2, [0.0, 8.0], [neutral * far, 8.0]),
                cut_line(3, [neutral * far, 8.0], [neutral * far, 12.0]),
            ]),
            embedding: SheetEmbedding::Cylinder(CylinderEmbedding {
                centre: [0.0, 0.0, 5.0],
                axis: [0.0, 1.0, 0.0],
                radial_start: [0.0, 0.0, -1.0],
                angular_direction: [1.0, 0.0, 0.0],
                inside_radius: 3.0,
                neutral_radius: neutral,
                angle_extent: std::f64::consts::FRAC_PI_2,
                inner_is_front: false,
            }),
        },
    ];
    let (across, in_panel, in_bend) = ("F7:start(r{c1})", "F7:side(c1)", "F7:side(c3)");
    let recorded = |far_back: f64, same: bool| -> Vec<(SheetDomainRef, u32, String)> {
        let line = |start: V3, end: V3| Curve3::Line { start, end };
        let mut edges = Vec::new();
        for (side, z, radius, end) in [("front", 0.0, 5.0, far), ("back", 2.0, 3.0, far_back)] {
            let mut add = |surface: &str, wall: &str, curve: Curve3| {
                let surface = format!("{surface}{side}(0)").parse().unwrap();
                let edge = crate::topo::EdgeName::new(surface, wall.parse().unwrap());
                edges.push((TopoName::Edge(edge), curve));
            };
            add("F3:sheet_", in_panel, line([-5.0, 8.0, z], [-5.0, 12.0, z]));
            add("F3:sheet_", across, line([-5.0, 8.0, z], [0.0, 8.0, z]));
            let arc = Curve3::Conic {
                center: [0.0, 8.0, 5.0],
                normal: [0.0, -1.0, 0.0],
                x_axis: [0.0, 0.0, -1.0],
                major: radius,
                minor: radius,
                start: 0.0,
                end,
                closed: false,
            };
            add("F4:sheet_bend_", across, arc);
            let at = |y: f64| [radius * end.sin(), y, 5.0 - radius * end.cos()];
            add("F4:sheet_bend_", in_bend, line(at(8.0), at(12.0)));
        }
        walls(FeatureUid(7), &charts, &edges, 2.0, same)
            .into_iter()
            .map(|wall| match wall.curve {
                SheetCurveId::Generated { slot, .. } => (wall.domain, slot, wall.face.to_string()),
                other => panic!("the cut's curve is {other}"),
            })
            .collect()
    };
    let mut all = vec![
        (panel, 0, in_panel.to_owned()),
        (panel, 1, across.to_owned()),
        (bend, 2, across.to_owned()),
        (bend, 3, in_bend.to_owned()),
    ];
    assert_eq!(recorded(far, true), all);
    assert_eq!(recorded(far, false), all, "square, the body built again");
    // The side y = 8 is the same plane beside the leaning wall.
    all.pop();
    assert_eq!(recorded(0.6, false), all, "leaning in the bend");
}
