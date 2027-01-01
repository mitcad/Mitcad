// SPDX-License-Identifier: MIT
//! The milling tool kinds beyond end mills and drills: saved, checked,
//! put with `cam_tool_put`'s values, and refused by the operations that do
//! not use them yet.

use serde_json::{Value, json};

use super::*;

fn tool(shape: Value, extra: Value) -> CamTool {
    let mut value = json!({
        "number": 7, "name": "", "shape": shape, "diameter": 10, "flute_length": 20, "length": 40
    });
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    serde_json::from_value(value).expect("a tool")
}

/// Every new kind with its fields, as saved.
fn every_kind() -> Vec<CamTool> {
    vec![
        tool(json!({"kind": "spot_drill"}), json!({})),
        tool(json!({"kind": "countersink", "angle": 82}), json!({})),
        tool(
            json!({"kind": "tapered", "taper_angle": 3, "tip_diameter": 4}),
            json!({"diameter": 6.2}),
        ),
        tool(
            json!({"kind": "tapered", "taper_angle": 3, "tip": "ball", "tip_diameter": 4}),
            json!({"diameter": 6.2}),
        ),
        tool(
            json!({"kind": "face_mill", "corner_radius": 0.8}),
            json!({"diameter": 50, "flute_length": 6, "tool_material": "insert"}),
        ),
        tool(
            json!({"kind": "slot_mill"}),
            json!({"diameter": 20, "flute_length": 6, "neck": {"diameter": 8, "length": 12}}),
        ),
        tool(
            json!({"kind": "dovetail_mill", "angle": 60}),
            json!({"diameter": 20, "flute_length": 5, "neck": {"diameter": 8, "length": 10}}),
        ),
        tool(
            json!({"kind": "lollipop"}),
            json!({"flute_length": 10, "neck": {"diameter": 5, "length": 20}}),
        ),
        tool(
            json!({"kind": "tap", "pitch": 1.5, "tap_drill": 8.5}),
            json!({"tool_material": "hss"}),
        ),
        tool(
            json!({"kind": "tap", "pitch": 1.5, "left_hand": true, "forming": true}),
            json!({}),
        ),
        tool(json!({"kind": "thread_mill", "pitch": 1.5}), json!({})),
        tool(json!({"kind": "thread_mill"}), json!({})),
        tool(json!({"kind": "reamer"}), json!({})),
        tool(
            json!({"kind": "counterbore", "pilot_diameter": 6.6, "pilot_length": 5}),
            json!({"diameter": 11, "flute_length": 8}),
        ),
        tool(
            json!({"kind": "boring_head", "min_diameter": 8, "max_diameter": 30}),
            json!({"diameter": 12}),
        ),
        tool(
            json!({"kind": "probe"}),
            json!({"diameter": 4, "flute_length": 30, "length": 50,
                   "catalog": {"vendor": "Shop", "part_number": "P-4", "notes": "T1 on the mill"}}),
        ),
    ]
}

/// An old tool saves exactly as before: no new keys.
#[test]
fn an_old_tool_saves_as_before() {
    let t = tool(
        json!({"kind": "bull", "corner_radius": 1}),
        json!({"shank_diameter": 8}),
    );
    assert_eq!(
        serde_json::to_value(&t).unwrap(),
        json!({"number": 7, "name": "", "shape": {"kind": "bull", "corner_radius": 1.0},
               "diameter": 10.0, "shank_diameter": 8.0, "flute_length": 20.0, "length": 40.0,
               "flutes": 2})
    );
    let tap = tool(json!({"kind": "tap", "pitch": 1.5}), json!({}));
    assert_eq!(
        serde_json::to_value(&tap).unwrap()["shape"],
        json!({"kind": "tap", "pitch": 1.5})
    );
}

/// Only the kinds the engine has an exact shape for are cut with; the
/// others are refused in words.
#[test]
fn the_engine_takes_only_the_kinds_it_cuts_with() {
    let kinds = every_kind();
    let shape = |t: &CamTool| serde_json::to_value(t.engine().unwrap().shape).unwrap();
    assert_eq!(
        shape(&kinds[0]),
        json!({"kind": "drill", "point_angle": 90.0})
    );
    assert_eq!(
        shape(&kinds[1]),
        json!({"kind": "v_bit", "angle": 82.0, "tip_diameter": 0.0})
    );
    assert_eq!(
        shape(&kinds[2]),
        json!({"kind": "v_bit", "angle": 6.0, "tip_diameter": 4.0})
    );
    assert_eq!(
        shape(&kinds[3]),
        json!({"kind": "tapered_ball_end_mill", "tip_diameter": 4.0, "taper_angle": 3.0})
    );
    // As wide as its cone is at the top of the flutes, or its shank when a
    // catalog's taper would pass that (mitcad#8012).
    let wide = |t: &CamTool| t.engine().unwrap().diameter;
    let (sin, cos) = 3f64.to_radians().sin_cos();
    let top = 40.0 * sin / cos + 4.0 * (1.0 - sin) / cos;
    assert!((wide(&kinds[3]) - top).abs() < 1e-9, "{}", wide(&kinds[3]));
    let slim = tool(
        json!({"kind": "tapered", "taper_angle": 3, "tip": "ball", "tip_diameter": 4}),
        json!({"diameter": 5, "shank_diameter": 5}),
    );
    slim.check().unwrap();
    assert_eq!(wide(&slim), 5.0);
    let refused = |i: usize| kinds[i].engine().unwrap_err();
    assert!(refused(4).starts_with("Tool 7 is a face mill: only a Facing cuts with it"));
    assert_eq!(
        refused(5),
        "Tool 7 is a slot mill: no milling operation uses slot mills yet."
    );
    assert_eq!(
        refused(8),
        "Tool 7 is a tap: only a drilling taps with it (Cycle Type Tapping)."
    );
    assert_eq!(refused(15), "Tool 7 is a probe, which never cuts.");
    for t in &kinds[4..15] {
        assert!(t.engine().is_err(), "{:?}", t.shape);
    }
}

#[test]
fn impossible_tools_are_refused_by_name() {
    let refused = |shape: Value, extra: Value| tool(shape, extra).check().unwrap_err();
    // 2 mm tip + 2 × 20 × tan 3° = 4.1 mm at the top of the flutes.
    assert_eq!(
        refused(
            json!({"kind": "tapered", "taper_angle": 3, "tip_diameter": 2}),
            json!({"diameter": 4})
        ),
        "Tool 7's taper is 4.096 mm across at the top of its flutes: its diameter must be at least that."
    );
    assert!(refused(json!({"kind": "tap", "pitch": 0}), json!({})).contains("pitch above zero"));
    assert!(
        refused(
            json!({"kind": "tap", "pitch": 1.5, "tap_drill": 12}),
            json!({})
        )
        .contains("tap drill")
    );
    assert!(
        refused(
            json!({"kind": "counterbore", "pilot_diameter": 12, "pilot_length": 5}),
            json!({})
        )
        .contains("pilot")
    );
    assert_eq!(
        refused(
            json!({"kind": "boring_head", "min_diameter": 12, "max_diameter": 30}),
            json!({})
        ),
        "Tool 7 is set to 10 mm, outside the bores it takes (12 to 30 mm)."
    );
    assert!(refused(json!({"kind": "dovetail_mill", "angle": 45}), json!({})).contains("point"));
    assert!(
        refused(
            json!({"kind": "slot_mill"}),
            json!({"neck": {"diameter": 12, "length": 5}})
        )
        .contains("neck")
    );
    assert!(
        refused(
            json!({"kind": "slot_mill"}),
            json!({"neck": {"diameter": 6, "length": 30}})
        )
        .contains("within its stick-out")
    );
    assert!(
        refused(json!({"kind": "face_mill", "corner_radius": 6}), json!({})).contains("corner")
    );
    assert!(
        refused(
            json!({"kind": "turning"}),
            json!({"number": 3, "tool_material": "carbide"})
        )
        .contains("lathe tool")
    );
}

/// `cam_tool_put`'s values: defaults filled in, lengths with units.
#[test]
fn the_new_kinds_are_put_with_values() {
    let params = Parameters::default();
    let put = |value: Value| -> Result<CamTool, String> {
        serde_json::from_value::<CamToolInput>(value)
            .map_err(|e| e.to_string())?
            .resolve(&params)
    };
    let tap = put(
        json!({"number": 4, "shape": {"kind": "tap", "pitch": "1.5 mm", "tap_drill": 8.5},
                         "diameter": "10 mm", "tool_material": "hss"}),
    )
    .unwrap();
    assert_eq!(
        tap.shape,
        ToolKind::Tap {
            pitch: 1.5,
            left_hand: false,
            forming: false,
            tap_drill: Some(8.5)
        }
    );
    assert_eq!(tap.name, "10 mm tap");
    assert_eq!(tap.tool_material, Some(ToolMaterial::Hss));
    let slot = put(json!({"number": 5, "shape": {"kind": "slot_mill"}, "diameter": 20,
                          "flute_length": 6, "length": 40, "neck": {"diameter": 8, "length": "12 mm"}}))
    .unwrap();
    assert_eq!(
        slot.neck,
        Some(Neck {
            diameter: 8.0,
            length: 12.0
        })
    );
    let spot = put(json!({"number": 6, "shape": {"kind": "spot_drill"}, "diameter": 10})).unwrap();
    assert_eq!(spot.shape, ToolKind::SpotDrill { point_angle: 90.0 });
    // An empty catalog is left out.
    let probe = put(
        json!({"number": 1, "shape": {"kind": "probe"}, "diameter": 4,
                           "catalog": {"vendor": ""}}),
    )
    .unwrap();
    assert_eq!(probe.catalog, None);
    assert!(put(json!({"number": 1, "shape": {"kind": "tap"}, "diameter": 10})).is_err());
}
