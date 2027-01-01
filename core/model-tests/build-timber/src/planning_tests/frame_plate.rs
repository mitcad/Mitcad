// SPDX-License-Identifier: MIT
//! The offsets of frame plates (`frame_plate.rs`).

use mitcad_model::features::ValueInput;
use mitcad_model_build::internal::spaced;

#[test]
fn two_gussets_stand_half_their_spacing_either_way() {
    let number = ValueInput::Number;
    assert_eq!(spaced(None, &number(40.0)), [number(-20.0), number(20.0)]);
    assert_eq!(
        spaced(Some(&number(5.0)), &number(40.0)),
        [number(-15.0), number(25.0)]
    );
    assert_eq!(
        spaced(None, &ValueInput::Name("apart".to_owned()))[1],
        ValueInput::Name("(0 mm) + (apart) / 2".to_owned())
    );
}
