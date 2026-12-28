// SPDX-License-Identifier: MIT
//! A Jog's definition (mitcad#7240): what it keeps, what it leaves out and
//! what it is checked for in words.

use super::*;

#[test]
fn a_definition_leaves_out_what_is_the_default() {
    let text = serde_json::json!({"body": "F3.b0", "panel": {"feature": "F3", "slot": 0},
        "line": {"sketch": "F4", "curve": "c3"}, "stationary_side": "left", "offset": 10.0});
    let plain: SheetJogDef<f64> = serde_json::from_value(text.clone()).unwrap();
    assert_eq!(plain.measure, JogMeasure::Outside);
    assert!(plain.keep_length && !plain.flip && plain.angle.is_none());
    let written = serde_json::to_value(&plain).unwrap();
    for left_out in [
        "angle",
        "flip",
        "radius",
        "relief",
        "allowance",
        "keep_length",
    ] {
        assert!(written.get(left_out).is_none(), "{written}");
    }
    let own = SheetJogDef {
        measure: JogMeasure::Overall,
        keep_length: false,
        ..plain
    };
    let written = serde_json::to_value(&own).unwrap();
    assert_eq!(written["measure"], "overall");
    assert_eq!(written["keep_length"], false);
    let read: SheetJogDef<f64> = serde_json::from_value(written).unwrap();
    assert_eq!(read, own);
    // A field it does not know is refused.
    let mut wrong = text;
    wrong["height"] = serde_json::json!(3);
    assert!(serde_json::from_value::<SheetJogDef<f64>>(wrong).is_err());
}

#[test]
fn each_measure_is_its_own_inverse_way() {
    for measure in [JogMeasure::Outside, JogMeasure::Inside, JogMeasure::Overall] {
        assert_eq!(measure.offset(measure.rise(7.0, 2.0), 2.0), 7.0);
    }
    assert_eq!(JogMeasure::Inside.rise(7.0, 2.0), 9.0);
    assert_eq!(JogMeasure::Overall.rise(7.0, 2.0), 5.0);
}

#[test]
fn the_offset_and_the_angle_are_checked() {
    let d = SheetJogDef {
        body: BodyUid::new(crate::ids::FeatureUid(3), 0),
        panel: PanelId {
            feature: crate::ids::FeatureUid(3),
            slot: 0,
        },
        line: serde_json::from_value(serde_json::json!({"sketch": "F4", "curve": "c3"})).unwrap(),
        stationary_side: StationarySide::Left,
        offset: ParamId::from_raw(1),
        angle: Some(ParamId::from_raw(2)),
        measure: JogMeasure::Outside,
        position: SheetPosition::default(),
        flip: false,
        radius: None,
        relief: None,
        allowance: None,
        keep_length: true,
    };
    let check = |offset: f64, angle: f64| {
        d.check_values(&|p| {
            if p == ParamId::from_raw(1) {
                offset
            } else {
                angle
            }
        })
    };
    assert_eq!(check(10.0, std::f64::consts::FRAC_PI_2), Ok(()));
    assert!(check(0.0, 1.0).unwrap_err().contains("more than 0"));
    assert!(check(-3.0, 1.0).unwrap_err().contains("Flip"));
    for angle in [0.0, 1.6, f64::NAN] {
        assert!(check(10.0, angle).unwrap_err().contains("at most 90"));
    }
}
