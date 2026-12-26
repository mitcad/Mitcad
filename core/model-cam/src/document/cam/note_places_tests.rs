// SPDX-License-Identifier: MIT
//! What an operation says about a place or a height (mitcad#6648): the
//! person's words with a unit after each height and without coordinates, the
//! places the view paints, and the detail for agents and the log as before.

use super::*;
use crate::notice::{FeatureError, NoticePlace, user_text_leaks};

/// The work zero at (10, 20, 30), its Y along the design's Z.
const FRAME: WorkFrame = WorkFrame {
    origin: [10.0, 20.0, 30.0],
    x: [1.0, 0.0, 0.0],
    y: [0.0, 0.0, 1.0],
    z: [0.0, -1.0, 0.0],
};

/// The failure or note read back, its words fit for a person.
fn read(text: &str) -> FeatureError {
    let read = FeatureError::from_text(text);
    assert_eq!(user_text_leaks(&read.message), None, "{text}");
    read
}

#[test]
fn each_way_straight_down_is_a_place_of_its_note() {
    assert_eq!(goes_straight_down(&[], -4.0, &FRAME), None);
    let one = read(&goes_straight_down(&[[1.0, 2.03125]], -4.0, &FRAME).unwrap());
    assert_eq!(
        one.message,
        "The tool goes straight down into the material in 1 place: no helix fits there. Set a Minimum Ramp Diameter to leave such an area for a smaller tool."
    );
    assert_eq!(
        one.detail,
        "The tool goes straight down into the material at X1 Y2: no helix fits there. Set a Minimum Ramp Diameter to leave such an area for a smaller tool."
    );
    assert_eq!(one.places, [NoticePlace::point([11.0, 24.0, 32.03125])]);

    let three = [[1.0, 2.0], [3.0, 2.0], [5.0, 2.0]];
    let three = read(&goes_straight_down(&three, -4.0, &FRAME).unwrap());
    assert!(three.message.contains(" in 3 places: "), "{three:?}");
    assert!(
        three.detail.contains(" at X1 Y2 and 2 more places: "),
        "{three:?}"
    );
    assert_eq!(
        three.places,
        [11.0, 13.0, 15.0].map(|x| NoticePlace::point([x, 24.0, 32.0]))
    );
}

#[test]
fn a_predrill_position_not_used_is_the_place_of_its_note() {
    for (what, why) in [
        (Drilled::Elsewhere, "it is outside the areas"),
        (
            Drilled::Unused("its area is left uncut"),
            "its area is left uncut",
        ),
    ] {
        let note = read(&what.note([1.0, 2.0], -1.0, &FRAME));
        assert_eq!(
            note.message,
            format!("A predrill position is not used: {why}.")
        );
        assert_eq!(
            note.detail,
            format!("The predrill position at X1 Y2 is not used: {why}.")
        );
        assert_eq!(note.places, [NoticePlace::point([11.0, 21.0, 32.0])]);
    }
}

#[test]
fn an_engines_refusal_keeps_its_detail() {
    let refusal = || CamError::new("It ends at Z -3 mm.").detailed("It ends at Z -3.");
    let read_back = read(&placed_refusal(refusal(), None));
    assert_eq!(read_back.message, "It ends at Z -3 mm.");
    assert_eq!(read_back.detail, "It ends at Z -3.");
    assert!(read_back.places.is_empty());
    let placed = read(&placed_refusal(
        refusal().placed_at([1.0, 2.0, -3.0]),
        Some(&FRAME),
    ));
    assert_eq!(placed.message, "It ends at Z -3 mm.");
    assert_eq!(
        placed.detail,
        "It ends at Z -3. At work X 1.000, Y 2.000, Z -3.000."
    );
    assert_eq!(placed.places, [NoticePlace::point([11.0, 23.0, 32.0])]);
    // One without either is its message.
    assert_eq!(placed_refusal(CamError::new("No."), None), "No.");
}
