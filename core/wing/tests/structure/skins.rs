// SPDX-License-Identifier: MIT
//! Sheets on the wing's surfaces (`docs/wings.md`, "The outer shape").

use mitcad_sketch::airfoil::TrailingEdge;
use mitcad_vec3::vec2::Vec2;
use mitcad_wing::Side;
use mitcad_wing::level::LevelSolid;
use mitcad_wing::skins::{ChordLimit, SkinPiece, SkinSides, SkinSpec, pieces, seats};

use crate::support::{area, near, outline, prism, reach, wing};

/// A sheet of 1.5 mm from 30 % of the chord to the trailing edge.
fn sheet(number: u32, sides: SkinSides) -> SkinSpec {
    SkinSpec {
        number,
        sides,
        panels: Vec::new(),
        start: ChordLimit::Ratio(0.3),
        end: ChordLimit::Ratio(1.0),
        upper: 1.5,
        lower: 1.5,
        shell: None,
    }
}

fn section(piece: &SkinPiece) -> Vec<Vec2> {
    let loops = &piece.body.faces[0].loops;
    assert_eq!(loops.len(), 1);
    let points = outline(&loops[0]);
    assert!(area(&points) > 0.0);
    points
}

/// 0012 is as high above the chord as below it: two sheets that part the
/// trailing edge stay on their own side of the chord line and both reach it.
#[test]
fn two_sheets_part_the_trailing_edge() {
    let wing = prism();
    let both = [sheet(1, SkinSides::Both)];
    let found = pieces(&wing, (&[], &both), &both[0], &[], &[]).unwrap();
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].side, Some(Side::Upper));
    assert_eq!(found[1].side, Some(Side::Lower));
    let [upper, lower] = [0, 1].map(|i: usize| section(&found[i]));
    near(reach(&upper, 1)[0], 0.0, 1e-4);
    near(reach(&lower, 1)[1], 0.0, 1e-4);
    near(reach(&upper, 0)[1], 225.0, 0.001);
    near(reach(&lower, 0)[1], 225.0, 0.001);
    near(area(&upper), area(&lower), 0.001);

    // Two skins of one surface each make the same bodies.
    let two = [sheet(1, SkinSides::Upper), sheet(2, SkinSides::Lower)];
    for (i, spec) in two.iter().enumerate() {
        let alone = pieces(&wing, (&[], &two), spec, &[], &[]).unwrap();
        assert_eq!(alone.len(), 1);
        assert_eq!(alone[0].side, found[i].side);
        let own = section(&alone[0]);
        near(area(&own), area([&upper, &lower][i]), 1e-6);
    }
}

/// Without one on the other surface a sheet has the whole trailing edge: it
/// goes down to the lower surface where the wing is as thick as the sheet,
/// 1.5 mm square to the surface, half of it below the chord.
#[test]
fn a_sheet_alone_has_the_whole_trailing_edge() {
    let wing = prism();
    let one = [sheet(1, SkinSides::Upper)];
    let found = pieces(&wing, (&[], &one), &one[0], &[], &[]).unwrap();
    assert_eq!(found.len(), 1);
    let points = section(&found[0]);
    near(reach(&points, 1)[0], -0.75, 0.02);
    near(reach(&points, 0)[1], 225.0, 0.001);
}

/// From where to where a solid is along z.
fn along(solid: &LevelSolid) -> [f64; 2] {
    [0, 1].map(|i: usize| solid.faces[i].plane.origin[2])
}

/// Sheeting round the nose keeps to the surface of its own panel up to a
/// station where two panels meet at an angle: there the offsets of both would
/// cross, and its inside would step from the one to the other.
#[test]
fn a_d_box_lies_on_its_own_panel_up_to_a_bend() {
    let wing = wing(
        "2412",
        TrailingEdge::Standard,
        300.0,
        &[[400.0, 0.0, 2.0, 240.0], [300.0, 0.0, 8.0, 180.0]],
    );
    let skins = [SkinSpec {
        start: ChordLimit::Ratio(0.0),
        end: ChordLimit::Ratio(0.3),
        ..sheet(1, SkinSides::Both)
    }];
    let found = pieces(&wing, (&[], &skins), &skins[0], &[], &[400.0]).unwrap();
    assert_eq!(found.len(), 2);
    for piece in &found {
        assert!(piece.body.deviation < 0.001, "{} mm", piece.body.deviation);
        // Straight along the panel: nothing divides its faces.
        assert!(piece.body.surfaces.iter().all(|s| !s.name.ends_with("_2")));
    }

    // Each rib has the seats of the panels it is in, and of no other that it
    // only touches; each goes past the rib's faces, but not into the next
    // seat.
    let places = |span: [f64; 2]| -> Vec<[f64; 2]> {
        let found = seats(&wing, &[], &skins[0], &[], span).unwrap();
        assert!(found.iter().all(|seat| seat.deviation < 0.001));
        found.iter().map(along).collect()
    };
    assert_eq!(places([99.0, 101.0]), [[98.0, 102.0]]);
    assert_eq!(places([399.0, 401.0]), [[398.0, 400.0], [400.0, 402.0]]);
    // The two ribs of a joint, and thick ones at the root and the tip.
    assert_eq!(places([398.0, 400.0]), [[397.0, 401.0]]);
    assert_eq!(places([400.0, 402.0]), [[399.0, 403.0]]);
    assert_eq!(places([-2.5, 2.5]), [[-3.5, 3.5]]);
    assert_eq!(places([695.0, 700.0]), [[694.0, 701.0]]);
}
