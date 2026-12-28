// SPDX-License-Identifier: MIT
//! Which lines of a Contour Flange's section a refusal of walls that meet
//! names (mitcad#7307), without a kernel.

use super::*;

const ADVICE: &str = " Change them.";

/// The line of a wall or a bend of a sheet of its own: bend `k` leads into
/// line `k + 1`.
fn own_sheet(wall: bool, slot: u32) -> usize {
    slot as usize + usize::from(!wall)
}

#[test]
fn a_refusal_of_two_walls_names_their_lines_and_straights() {
    let refused = "sheet walls SheetContour1 and SheetContour1 (wall 4) pass through each other";
    let said = meeting(
        refused.to_owned(),
        "SheetContour1",
        &[40.0, 3.5, 40.0, 12.0],
        &own_sheet,
        ADVICE,
    );
    assert_eq!(
        said,
        format!(
            "{refused}. Lines 1 and 4 of the section have straights of 40 mm and 12 mm. Change \
             them."
        )
    );
    // Another feature's wall is no line of the section; a bend is the line's
    // it leads into; a text that ends in a period goes on after it.
    let refused = "sheet walls SheetFlange1 and SheetContour1 (bend) touch over a face.";
    let said = meeting(
        refused.to_owned(),
        "SheetContour1",
        &[40.0, 3.5],
        &own_sheet,
        ADVICE,
    );
    assert_eq!(
        said,
        format!("{refused} Line 2 of the section has a straight of 3.5 mm. Change them.")
    );
}

#[test]
fn other_refusals_and_other_features_stay_as_they_are() {
    for refused in [
        "contour line 1 has no length",
        // A feature whose name goes on after this one's.
        "sheet walls SheetContour10 and SheetFlange1 (wall 2) pass through each other",
    ] {
        let said = meeting(
            refused.to_owned(),
            "SheetContour1",
            &[40.0, 30.0],
            &own_sheet,
            ADVICE,
        );
        assert_eq!(said, refused);
    }
}
