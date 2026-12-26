// SPDX-License-Identifier: MIT
//! The punched forms' plane geometry (mitcad#3121): each form's surfaces a
//! thickness apart, the louver's opening, the knockout's slots, the
//! footprints and what the Flat Pattern draws, and the sizes refused in
//! words.

use super::*;
use crate::sheet::bead::{len2, sub2};

const T: f64 = 1.0;

fn louver() -> PunchShape {
    PunchShape::Louver {
        length: 30.0,
        width: 10.0,
        height: 4.0,
        open_side: PunchSide::Left,
    }
}

fn dimple() -> PunchShape {
    PunchShape::Dimple {
        diameter: 12.0,
        depth: 3.0,
        draft: DEFAULT_DRAFT,
        radius: 2.0,
    }
}

const DEFAULT_DRAFT: f64 = std::f64::consts::FRAC_PI_6;

/// The distance from a point to the line through a line piece.
fn to_line(p: [f64; 2], piece: &Piece) -> f64 {
    let (a, b) = (piece.start(), piece.end());
    let d = sub2(b, a);
    (cross2(d, sub2(p, a)) / len2(d)).abs()
}

#[test]
fn a_louvers_surfaces_are_a_thickness_apart_and_it_opens() {
    let hood = louver().hood(T).unwrap();
    let (face, other) = (&hood.across[0], &hood.across_other[0]);
    assert!((to_line(other.start(), face) - T).abs() < 1e-9);
    assert!((to_line(other.end(), face) - T).abs() < 1e-9);
    // The other surface leaves its plane on the panel's material, inside
    // the closed side, and ends at the open side above the face's plane.
    assert!((other.start()[1] + T).abs() < 1e-9);
    assert!(other.start()[0] > -5.0);
    assert!((other.end()[0] - 5.0).abs() < 1e-9);
    assert!(other.end()[1] > 0.0);
    // Along: the ends ramp at 45 degrees; the other surface a thickness
    // below each line, on the other surface's plane at its ends.
    assert_eq!(hood.along.len(), 3);
    assert_eq!(hood.along_other.len(), 3);
    for (f, o) in hood.along.iter().zip(&hood.along_other) {
        assert!((to_line(o.start(), f) - T).abs() < 1e-9);
        assert!((to_line(o.end(), f) - T).abs() < 1e-9);
    }
    assert!((hood.along_other[0].start()[1] + T).abs() < 1e-9);
    assert!((hood.along_other[2].end()[1] + T).abs() < 1e-9);
}

#[test]
fn a_lance_is_raised_whole_and_a_low_one_is_a_half_shear() {
    let lance = PunchShape::Lance {
        length: 20.0,
        width: 6.0,
        height: 0.5,
    };
    let hood = lance.hood(T).unwrap();
    assert_eq!(hood.across[0].start(), [-3.0, 0.5]);
    assert_eq!(hood.across_other[0].end(), [3.0, -0.5]);
    assert!(lance.check(T).is_ok());
}

#[test]
fn a_dimples_surfaces_are_a_thickness_apart() {
    let section = dimple().dimple(T).unwrap();
    // The top is flat on the axis, the other surface a thickness under it.
    let top = section.face_half[0];
    let under = section.other_half[0];
    assert!((top.start()[1] - 3.0).abs() < 1e-9);
    assert!((under.start()[1] - 2.0).abs() < 1e-9);
    // Both leave their planes at the same distance from the axis.
    let lip = section.face_half.last().unwrap().end();
    let other_lip = section.other_half.last().unwrap().end();
    assert!((lip[0] - section.half).abs() < 1e-9);
    assert!((other_lip[0] - section.half).abs() < 1e-9);
    assert!((other_lip[1] + T).abs() < 1e-9);
    assert!(section.top > 0.0 && section.top < section.half);
}

#[test]
fn a_knockouts_slots_leave_its_tabs() {
    let knockout = PunchShape::Knockout {
        diameter: 20.0,
        tabs: 3,
        tab_width: 2.0,
        slot: 1.0,
    };
    knockout.check(T).unwrap();
    let slots = knockout_slots(&knockout).unwrap();
    assert_eq!(slots.len(), 3);
    for slot in &slots {
        // Closed: the last line ends where the first arc starts.
        assert!(len2(sub2(slot[3].end(), slot[0].start())) < 1e-9);
    }
    assert!((knockout.reach(T).unwrap() - 11.0).abs() < 1e-12);
}

#[test]
fn footprints_formed_outlines_and_marks() {
    let l = louver();
    assert_eq!(l.footprint(T).unwrap().len(), 4);
    // The outline and the two creases where the ends' ramps reach the top.
    let formed = l.formed(T).unwrap();
    assert_eq!(formed.len(), 6);
    assert!(formed.contains(&SegmentGeometry::Line {
        start: [11.0, -5.0],
        end: [11.0, 5.0]
    }));
    assert_eq!(l.mark(T).unwrap().len(), 2);
    let d = dimple();
    let section = d.dimple(T).unwrap();
    assert_eq!(
        d.footprint(T).unwrap(),
        vec![SegmentGeometry::Circle {
            center: [0.0, 0.0],
            radius: section.half,
            start: 0.0
        }]
    );
    assert_eq!(d.formed(T).unwrap().len(), 2);
    let flanged = PunchShape::FlangedHole {
        diameter: 8.0,
        height: 3.0,
        draft: 0.0,
    };
    // A straight collar: the hole and the collar's outside, a thickness out.
    let collar = flanged.collar(T).unwrap();
    assert!((collar.base - 5.0).abs() < 1e-12);
    assert!((collar.reach - 5.0).abs() < 1e-12);
    assert_eq!(flanged.formed(T).unwrap().len(), 2);
}

#[test]
fn a_punch_draws_its_forms_at_its_points_in_the_chart() {
    let punch = SheetPunch {
        panel: PanelId {
            feature: crate::ids::FeatureUid(3),
            slot: 0,
        },
        side: SheetReferenceSide::Front,
        points: vec![[20.0, 20.0], [60.0, 20.0]],
        u_axis: [0.0, 1.0],
        v_axis: [-1.0, 0.0],
        shape: louver(),
        flat: PunchFlat::Footprint,
        clearance: 4.0,
        thickness: T,
        outline: Vec::new(),
    };
    let drawn = punch.drawn().unwrap();
    assert_eq!(drawn.len(), 8);
    // Turned a quarter: the louver's length along the chart's y.
    assert!(drawn.contains(&SegmentGeometry::Line {
        start: [25.0, 5.0],
        end: [25.0, 35.0]
    }));
    let footprints = punch.footprints().unwrap();
    assert_eq!(footprints.len(), 2);
    assert!(footprints[1].contains(&[55.0, 35.0]));
}

#[test]
fn sizes_that_make_no_form_are_refused_in_words() {
    let short = PunchShape::Louver {
        length: 7.0,
        width: 10.0,
        height: 4.0,
        open_side: PunchSide::Left,
    };
    assert_eq!(
        short.check(T).unwrap_err(),
        "a louver needs a length of more than twice its height"
    );
    let low = PunchShape::Louver {
        length: 30.0,
        width: 10.0,
        height: 0.8,
        open_side: PunchSide::Left,
    };
    assert!(low.check(T).unwrap_err().contains("does not open"));
    let deep = PunchShape::Dimple {
        diameter: 6.0,
        depth: 6.0,
        draft: 0.6,
        radius: 1.0,
    };
    assert!(deep.check(T).unwrap_err().contains("its top has no width"));
    let tight = PunchShape::Dimple {
        diameter: 12.0,
        depth: 1.0,
        draft: 0.0,
        radius: 2.0,
    };
    assert!(tight.check(T).unwrap_err().contains("bends do not fit"));
    let crowded = PunchShape::Knockout {
        diameter: 4.0,
        tabs: 12,
        tab_width: 2.0,
        slot: 1.0,
    };
    assert!(
        crowded
            .check(T)
            .unwrap_err()
            .contains("no room for its slots")
    );
    let flared = PunchShape::FlangedHole {
        diameter: 8.0,
        height: 3.0,
        draft: 1.6,
    };
    assert!(flared.check(T).unwrap_err().contains("draft"));
}

/// A form of the user's own (mitcad#3265): its footprint is its box, its
/// mark a cross of half its reach, and formed it draws the outline the
/// punch keeps (its footprint while it has none).
#[test]
fn a_form_of_a_component_draws_its_outline_or_its_box() {
    let shape = PunchShape::Component {
        tool: crate::ids::BodyUid::new(crate::ids::FeatureUid(20), 0),
        cutter: None,
        min: [-6.0, -4.0],
        max: [6.0, 4.0],
    };
    assert_eq!(shape.form(), PunchForm::Component);
    assert!(shape.check(T).is_ok());
    assert!((shape.reach(T).unwrap() - 52f64.sqrt()).abs() < 1e-12);
    let footprint = shape.footprint(T).unwrap();
    assert_eq!(footprint.len(), 4);
    assert!(footprint.contains(&SegmentGeometry::Line {
        start: [6.0, -4.0],
        end: [6.0, 4.0]
    }));
    let mut punch = SheetPunch {
        panel: PanelId {
            feature: crate::ids::FeatureUid(3),
            slot: 0,
        },
        side: SheetReferenceSide::Front,
        points: vec![[20.0, 20.0]],
        u_axis: [1.0, 0.0],
        v_axis: [0.0, 1.0],
        shape,
        flat: PunchFlat::Formed,
        clearance: 4.0,
        thickness: T,
        outline: Vec::new(),
    };
    // No outline: the box.
    assert_eq!(punch.drawn().unwrap().len(), 4);
    punch.outline = vec![SegmentGeometry::Circle {
        center: [0.0, 0.0],
        radius: 5.0,
        start: 0.0,
    }];
    assert_eq!(
        punch.drawn().unwrap(),
        vec![SegmentGeometry::Circle {
            center: [20.0, 20.0],
            radius: 5.0,
            start: 0.0,
        }]
    );
    // The footprint and the mark do not draw the outline.
    punch.flat = PunchFlat::Footprint;
    assert_eq!(punch.drawn().unwrap().len(), 4);
    punch.flat = PunchFlat::Mark;
    assert_eq!(punch.drawn().unwrap().len(), 2);
    let empty = PunchShape::Component {
        tool: crate::ids::BodyUid::new(crate::ids::FeatureUid(20), 0),
        cutter: None,
        min: [1.0, -4.0],
        max: [1.0, 4.0],
    };
    assert!(empty.check(T).unwrap_err().contains("covers nothing"));
}
