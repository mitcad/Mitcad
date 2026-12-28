// SPDX-License-Identifier: MIT

use serde_json::{Value, json};

use super::super::CamTool;

fn tool(shape: Value, extra: Value) -> CamTool {
    let mut value = json!({
        "number": 7, "name": "", "shape": shape, "diameter": 10, "flute_length": 20, "length": 40
    });
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    serde_json::from_value(value).expect("a tool")
}

/// From the axis at the tip to the axis at the stick-out, never below the
/// tip or across the axis, and upward all the way.
fn well_formed(t: &CamTool) -> Vec<[f64; 2]> {
    let p = t.profile().expect("a milling tool");
    assert_eq!(p[0], [0.0, 0.0], "{:?}", t.shape);
    assert_eq!(*p.last().unwrap(), [0.0, t.length], "{:?}", t.shape);
    for w in p.windows(2) {
        assert!(w[1][1] >= w[0][1] - 1e-9, "{:?}: {p:?}", t.shape);
        assert!(w[1][0] >= -1e-9, "{:?}: {p:?}", t.shape);
    }
    p
}

fn close(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

#[test]
fn a_flat_end_mill_is_a_rectangle_with_its_shank() {
    let p = well_formed(&tool(
        json!({"kind": "flat"}),
        json!({"shank_diameter": 12}),
    ));
    assert_eq!(
        p,
        vec![
            [0.0, 0.0],
            [5.0, 0.0],
            [5.0, 20.0],
            [6.0, 20.0],
            [6.0, 40.0],
            [0.0, 40.0]
        ]
    );
}

#[test]
fn every_milling_kind_draws() {
    for (shape, extra) in [
        (json!({"kind": "ball"}), json!({})),
        (json!({"kind": "bull", "corner_radius": 1}), json!({})),
        (json!({"kind": "drill", "point_angle": 118}), json!({})),
        (
            json!({"kind": "chamfer", "angle": 90, "tip_diameter": 1}),
            json!({}),
        ),
        (json!({"kind": "engraver", "angle": 30}), json!({})),
        (json!({"kind": "spot_drill"}), json!({})),
        (json!({"kind": "countersink"}), json!({})),
        (
            json!({"kind": "tapered", "taper_angle": 3, "tip_diameter": 4}),
            json!({"diameter": 6.2}),
        ),
        (
            json!({"kind": "tapered", "taper_angle": 3, "tip": "ball", "tip_diameter": 4}),
            json!({"diameter": 6.2}),
        ),
        (
            json!({"kind": "face_mill", "corner_radius": 0.8}),
            json!({"diameter": 50, "flute_length": 6, "shank_diameter": 22}),
        ),
        (
            json!({"kind": "slot_mill"}),
            json!({"diameter": 20, "flute_length": 6, "neck": {"diameter": 8, "length": 12}}),
        ),
        (
            json!({"kind": "dovetail_mill", "angle": 60}),
            json!({"diameter": 20, "flute_length": 5}),
        ),
        (
            json!({"kind": "lollipop"}),
            json!({"neck": {"diameter": 5, "length": 15}}),
        ),
        (json!({"kind": "tap", "pitch": 1.5}), json!({})),
        (json!({"kind": "thread_mill", "pitch": 1.5}), json!({})),
        (json!({"kind": "reamer"}), json!({})),
        (
            json!({"kind": "counterbore", "pilot_diameter": 6.6, "pilot_length": 5}),
            json!({"diameter": 11, "flute_length": 8}),
        ),
        (
            json!({"kind": "boring_head", "min_diameter": 8, "max_diameter": 30}),
            json!({}),
        ),
        (
            json!({"kind": "probe"}),
            json!({"diameter": 4, "flute_length": 30}),
        ),
    ] {
        well_formed(&tool(shape, extra));
    }
}

#[test]
fn the_shapes_have_their_sizes() {
    // A flat tapered mill reaches its diameter at the top of its flutes.
    let t = tool(
        json!({"kind": "tapered", "taper_angle": 3, "tip_diameter": 4}),
        json!({"diameter": 4.0 + 40.0 * 3f64.to_radians().tan()}),
    );
    let p = well_formed(&t);
    assert!(
        close(p[1], [2.0, 0.0]) && close(p[2], [t.diameter / 2.0, 20.0]),
        "{p:?}"
    );
    // A T-slot: head, then the narrower neck.
    let p = well_formed(&tool(
        json!({"kind": "slot_mill"}),
        json!({"diameter": 20, "flute_length": 6, "neck": {"diameter": 8, "length": 12}}),
    ));
    assert!(
        p.iter().any(|q| close(*q, [4.0, 6.0])) && p.iter().any(|q| close(*q, [4.0, 18.0])),
        "{p:?}"
    );
    // A dovetail narrows going up: 10 − 5 / tan 60°.
    let p = well_formed(&tool(
        json!({"kind": "dovetail_mill", "angle": 60}),
        json!({"diameter": 20, "flute_length": 5}),
    ));
    assert!(
        close(p[2], [10.0 - 5.0 / 60f64.to_radians().tan(), 5.0]),
        "{p:?}"
    );
    // A lollipop's ball meets its neck.
    let p = well_formed(&tool(
        json!({"kind": "lollipop"}),
        json!({"neck": {"diameter": 6, "length": 15}}),
    ));
    let meet = 5.0 + (25.0f64 - 9.0).sqrt();
    assert!(p.iter().any(|q| close(*q, [3.0, meet])), "{p:?}");
    // A counterbore's pilot below its cutter.
    let p = well_formed(&tool(
        json!({"kind": "counterbore", "pilot_diameter": 6.6, "pilot_length": 5}),
        json!({"diameter": 11, "flute_length": 8}),
    ));
    assert_eq!(&p[1..5], &[[3.3, 0.0], [3.3, 5.0], [5.5, 5.0], [5.5, 13.0]]);
}

#[test]
fn lathe_tools_have_none() {
    assert!(
        tool(json!({"kind": "turning"}), json!({}))
            .profile()
            .is_none()
    );
}

#[test]
fn a_router_bits_outline_is_its_cutting_edge() {
    // A roundover of 6 mm radius from the axis: a quarter circle out to
    // 6 mm at 6 mm up, then the shank.
    let p = well_formed(&tool(
        json!({"kind": "router", "bit": {"profile": "roundover", "radius": 6}}),
        json!({"diameter": 12, "shank_diameter": 6.35}),
    ));
    assert!(p.iter().any(|q| close(*q, [6.0, 6.0])), "{p:?}");
    assert!(p.iter().any(|q| close(*q, [3.175, 40.0])), "{p:?}");
}

#[test]
fn a_grooving_parting_or_threading_tool_has_its_insert_and_holder() {
    let shapes = [
        json!({"kind": "grooving", "width": 3, "nose_radius": 0.2}),
        json!({"kind": "grooving", "width": 3, "nose_radius": 0.2, "inside": true}),
        json!({"kind": "parting", "width": 3}),
        json!({"kind": "threading", "angle": 60, "tip_radius": 0.07}),
        json!({"kind": "threading", "angle": 55, "inside": true}),
    ];
    // How far the holder reaches from the chuck: a right-hand one away from
    // it, a left-hand one towards it.
    let middle = |t: &CamTool| {
        let o = t.groove_or_thread_outline().expect("an outline");
        assert!(o.insert.len() >= 6 && o.holder.len() >= 4, "{:?}", t.shape);
        let z: Vec<f64> = o.holder.iter().map(|p| p[1]).collect();
        z.iter().sum::<f64>() / z.len() as f64
    };
    for shape in shapes {
        let code = |part: &str, name: &str| {
            tool(
                shape.clone(),
                json!({"name": name, "flute_length": 3,
                       "catalog": {"vendor": "", "part_number": part, "notes": ""}}),
            )
        };
        assert!(middle(&code("MGEHR 1616-3; MGMN300", "")) > 0.0);
        assert!(middle(&code("SNL0016Q16; 16IL AG60", "")) < 0.0);
        // Without a part number the name's, and right hand without a code.
        assert!(middle(&code("", "SEL 1616H16 16EL AG60")) < 0.0);
        assert!(middle(&code("GHDL 25-3", "")) < 0.0);
        for name in ["", "TOOL", "Tool 5", "TOOL 5", "SPB26-2 in SMBB1626 block"] {
            assert!(middle(&code("", name)) > 0.0, "{name}");
        }
    }
    for shape in [json!({"kind": "flat"}), json!({"kind": "turning"})] {
        assert!(tool(shape, json!({})).groove_or_thread_outline().is_none());
    }
}
