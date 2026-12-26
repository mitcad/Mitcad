// SPDX-License-Identifier: MIT
//! What a Swept Flange's definition is checked for in words (mitcad#6670).

use crate::features::FeatureInfo;
use crate::ids::{BodyUid, FeatureUid};
use crate::parameters::ParamId;

use super::SheetSweptFlangeDef;

fn flange(values: [Option<ParamId>; 4]) -> SheetSweptFlangeDef {
    let [radius, k_factor, transverse_radius, transverse_k_factor] = values;
    SheetSweptFlangeDef {
        body: BodyUid::new(FeatureUid(3), 0),
        sketch: FeatureUid(4),
        curves: Vec::new(),
        path: Vec::new(),
        tangent_chain: false,
        radius,
        k_factor,
        transverse_radius,
        transverse_k_factor,
    }
}

/// Each radius and K-factor is checked as its own.
#[test]
fn its_radii_and_k_factors_are_checked_one_by_one() {
    let p = Some(ParamId::from_raw(1));
    let cases = [
        ([p, None, None, None], 0.0, "longitudinal bend radius"),
        ([None, p, None, None], 1.2, "longitudinal K-factor"),
        ([None, None, p, None], -1.0, "transverse bend radius"),
        ([None, None, None, p], -0.1, "transverse K-factor"),
    ];
    for (values, wrong, words) in cases {
        let d = flange(values);
        assert!(d.check_values(&|_| 0.5).is_ok());
        let error = d.check_values(&|_| wrong).unwrap_err();
        assert!(error.contains(words), "{error}");
    }
    assert!(flange([None; 4]).check_values(&|_| f64::NAN).is_ok());
}

/// The fields left out stay left out, and one given comes back.
#[test]
fn a_definition_without_its_own_values_keeps_to_the_rules() {
    let text = serde_json::json!({"body": "F3.b0", "sketch": "F4", "curves": ["c4", "c5"],
        "path": [{"panel": {"feature": "F3", "slot": 0},
                  "curve": {"type": "sketch", "sketch": "F2", "segment": "c5[c8,c6]"}}]});
    let plain: SheetSweptFlangeDef<f64> = serde_json::from_value(text.clone()).unwrap();
    assert!(!plain.tangent_chain);
    assert_eq!((plain.radius, plain.k_factor), (None::<f64>, None::<f64>));
    assert_eq!(serde_json::to_value(&plain).unwrap(), text);
    let own = SheetSweptFlangeDef {
        transverse_radius: Some(6.0),
        ..plain
    };
    let text = serde_json::to_value(&own).unwrap();
    assert_eq!(text["transverse_radius"], 6.0);
    assert!(text.get("transverse_k_factor").is_none());
    let read: SheetSweptFlangeDef<f64> = serde_json::from_value(text).unwrap();
    assert_eq!(read, own);
}
