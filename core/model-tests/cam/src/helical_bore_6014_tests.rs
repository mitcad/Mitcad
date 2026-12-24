// SPDX-License-Identifier: MIT
//! Helical Bore through the API (mitcad#6014): an 80 x 60 x 10 plate with a
//! Ø10 hole 6 deep, a Ø10 one through, a Ø24 one 4 deep, a Ø5 one through
//! (narrower than the 6 mm end mill), a Ø7 wall under material and a
//! round Ø7 pocket 3 deep known by its edge alone. The mock's openings
//! stand for the cuts. The stock is the plate and 1 mm under it: the top
//! at work Z 0, the bottom at -11.

use mitcad_model::datum::CurveGeometry;
use mitcad_model::kernel::Curve3;

use super::super::refused;
use super::*;

const BLIND: [f64; 2] = [15.0, 15.0];
const THROUGH: [f64; 2] = [60.0, 15.0];
const WIDE: [f64; 2] = [40.0, 40.0];
const NARROW: [f64; 2] = [10.0, 50.0];
const COVERED: [f64; 2] = [70.0, 45.0];
const POCKET: [f64; 2] = [24.0, 50.0];
const POCKET_EDGE: &str = "E{F7:side0|F7:top}";

fn plate_of_holes() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.box_faces.set(true);
    let up = [0.0, 0.0, 1.0];
    let mut cuts = Vec::new();
    for (feature, at, diameter, bottom, open) in [
        (2, BLIND, 10.0, 4.0, true),
        (3, THROUGH, 10.0, 0.0, true),
        (4, WIDE, 24.0, 6.0, true),
        (5, NARROW, 5.0, 0.0, true),
        (6, COVERED, 7.0, 5.0, false),
    ] {
        wall(
            &kernel,
            &format!("F{feature}:side0"),
            [at[0], at[1], bottom],
            up,
            diameter,
            10.0 - bottom,
            true,
            1.0,
        );
        if open {
            opening(&kernel, at, diameter, (bottom > 0.0).then_some(bottom));
        }
        cuts.push(cut(at, bottom, diameter, 10.0 - bottom, "cut"));
    }
    // The pocket (F7): no wall is given to the kernel, its edge is.
    cuts.push(cut(POCKET, 7.0, 7.0, 3.0, "cut"));
    opening(&kernel, POCKET, 7.0, Some(7.0));
    let on_edge = [POCKET[0] + 3.5, POCKET[1], 10.0];
    kernel.edge_curves.borrow_mut().insert(
        POCKET_EDGE.into(),
        CurveGeometry::Circle {
            center: [POCKET[0], POCKET[1], 10.0],
            normal: up,
            radius: 3.5,
            start: on_edge,
            end: on_edge,
        },
    );
    kernel.named_curves.borrow_mut().insert(
        POCKET_EDGE.into(),
        Curve3::Conic {
            center: [POCKET[0], POCKET[1], 10.0],
            normal: up,
            x_axis: [1.0, 0.0, 0.0],
            major: 3.5,
            minor: 3.5,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        },
    );
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 80, "width": 60, "height": 10, "operation": "new_body"}}),
    );
    command(&mut doc, Value::Array(cuts));
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "bottom": 1}}},
        ]),
    );
    doc
}

/// The square round a hole where the mock finds no material over `floor`.
fn opening(kernel: &MockKernel, at: [f64; 2], diameter: f64, floor: Option<f64>) {
    let r = diameter / 2.0;
    kernel
        .openings
        .borrow_mut()
        .push(([at[0] - r, at[1] - r], [at[0] + r, at[1] + r], floor));
}

/// A Helical Bore of the holes' walls (`F2:side0`) with the 6 mm end mill,
/// its kind's `values` and a finishing pass.
fn bore(faces: &[&str], values: Value) -> Value {
    let inputs: Vec<Value> = faces
        .iter()
        .map(|f| json!({"kind": "point", "at": {"body": "F1.b0", "face": f}}))
        .collect();
    let mut kind = json!({"type": "helical_bore", "finish": {"feed": 400}});
    for (k, v) in values.as_object().unwrap() {
        kind[k] = v.clone();
    }
    json!({"kind": kind, "tool": 1, "inputs": inputs})
}

/// Every hole of 8 to 30 mm: the two Ø10 and the Ø24.
fn by_range() -> Value {
    json!({"holes": {"mode": "diameter_range", "min": 8, "max": 30}})
}

/// The operation added last and generated: its toolpath's entry, or its
/// refusal.
fn generate(doc: &mut Document<MockKernel>, operation: Value) -> Result<Value, String> {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let last = paths["operations"].as_array().unwrap().last().unwrap();
    match last.get("error").and_then(Value::as_str) {
        Some(e) => Err(e.to_owned()),
        None => Ok(last.clone()),
    }
}

/// The holes a toolpath bores, in the order it cuts them: the centre, how
/// deep and how wide (the tool's reach round the centre).
fn bored(path: &Value) -> Vec<([f64; 2], f64, f64)> {
    let n = |v: &Value| v.as_f64().unwrap();
    let mut out: Vec<([f64; 2], f64, f64)> = Vec::new();
    for m in path["toolpath"]["moves"].as_array().unwrap() {
        let Some(center) = m.get("center") else {
            continue;
        };
        let center = [n(&center[0]), n(&center[1])];
        let to = [n(&m["to"][0]), n(&m["to"][1]), n(&m["to"][2])];
        let wide = 2.0 * (to[0] - center[0]).hypot(to[1] - center[1]) + 6.0;
        if ![BLIND, THROUGH, WIDE, NARROW, POCKET]
            .iter()
            .any(|h| (h[0] - center[0]).hypot(h[1] - center[1]) < 1e-6)
        {
            // The half circle off the wall.
            continue;
        }
        match out.last_mut() {
            Some((c, low, d)) if (c[0] - center[0]).hypot(c[1] - center[1]) < 1e-6 => {
                *low = low.min(to[2]);
                *d = d.max(wide);
            }
            _ => out.push((center, to[2], wide)),
        }
    }
    out
}

fn assert_bored(path: &Value, expected: &[([f64; 2], f64, f64)]) {
    let found = bored(path);
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (f, e) in found.iter().zip(expected) {
        assert!((f.0[0] - e.0[0]).hypot(f.0[1] - e.0[1]) < 1e-6, "{found:?}");
        assert!((f.1 - e.1).abs() < 1e-6, "{found:?}");
        assert!((f.2 - e.2).abs() < 1e-6, "{found:?}");
    }
}

fn near(value: &Value, expected: f64) {
    assert!(
        (value.as_f64().unwrap_or(f64::NAN) - expected).abs() < 1e-6,
        "{value}: {expected}"
    );
}

fn auto(doc: &Document<MockKernel>, operation: Value) -> Value {
    query(
        doc,
        json!({"query": "cam_operation_auto", "setup": 1, "changes": operation}),
    )["values"]
        .clone()
}

#[test]
fn holes_of_two_sizes_by_a_range_each_to_its_own_bottom() {
    let mut doc = plate_of_holes();
    let operation = bore(&[], by_range());
    // The nearest first: the blind one, the wide one, the through one.
    let path = generate(&mut doc, operation.clone()).unwrap();
    assert_bored(
        &path,
        &[
            (BLIND, -6.0, 10.0),
            (WIDE, -4.0, 24.0),
            (THROUGH, -11.0, 10.0),
        ],
    );
    let values = auto(&doc, operation);
    assert_eq!(values["bottom"]["source"], json!("picks_by_hole"));
    near(&values["bottom"]["min"], -11.0);
    near(&values["bottom"]["max"], -4.0);
    // 3 degrees round the widest hole's wall pass.
    assert_eq!(
        values["bore_angle"],
        json!({"value": 3.0, "source": "default"})
    );
    assert_eq!(values["bore_pitch"]["source"], json!("angle"));
    near(
        &values["bore_pitch"]["value"],
        std::f64::consts::TAU * 9.0 * 3f64.to_radians().tan(),
    );
    assert_eq!(
        values["bore_finish_stock"],
        json!({"value": 0.1, "source": "default"})
    );
    // The holes it takes, as a Drill's Hole Selection tells them.
    let id =
        query(&doc, json!({"query": "cam_operations", "setup": 1}))["operations"][0]["id"].clone();
    let holes = query(
        &doc,
        json!({"query": "cam_holes", "setup": 1, "operation": id}),
    );
    assert_eq!(holes["drilled"]["added"].as_array().unwrap().len(), 3);
    // Up to date, until the model changes.
    command(&mut doc, json!({"cmd": "cam_generate"}));
    assert_eq!(states(&doc), ["up_to_date"]);
    command(&mut doc, cut([70.0, 5.0], 5.0, 3.0, 5.0, "cut"));
    assert_eq!(states(&doc), ["out_of_date"]);
}

#[test]
fn picked_walls_edges_and_sketch_circles() {
    let mut doc = plate_of_holes();
    // A picked wall and Same Diameter: the other Ø10 too.
    let path = generate(
        &mut doc,
        bore(&["F2:side0"], json!({"holes": {"mode": "same_diameter"}})),
    )
    .unwrap();
    assert_bored(&path, &[(BLIND, -6.0, 10.0), (THROUGH, -11.0, 10.0)]);
    // The round pocket's edge, no hole's wall: down to its floor.
    let mut edge = bore(&[], json!({}));
    edge["inputs"] = json!([{"kind": "point", "at": {"body": "F1.b0", "edge": POCKET_EDGE}}]);
    assert_bored(
        &generate(&mut doc, edge.clone()).unwrap(),
        &[(POCKET, -3.0, 7.0)],
    );
    assert_eq!(
        auto(&doc, edge.clone())["bottom"]["source"],
        json!("picked_floor")
    );
    // As an edge input too, to a Bottom given.
    edge["inputs"] = json!([{"kind": "edges", "body": "F1.b0", "edges": [POCKET_EDGE]}]);
    edge["depths"] = json!({"bottom": -2});
    assert_bored(&generate(&mut doc, edge).unwrap(), &[(POCKET, -2.0, 7.0)]);
    // A sketch's circle: how deep is not known.
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let sketch = "F8";
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": POCKET, "diameter": 9}),
    );
    let circle = made["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('c'))
        .unwrap_or_else(|| panic!("no circle in {made}"))
        .to_owned();
    let mut sketched = bore(&[], json!({}));
    sketched["inputs"] = json!([{"kind": "point", "at": {"sketch": sketch, "curve": circle}}]);
    let e = generate(&mut doc, sketched.clone()).unwrap_err();
    assert!(e.contains("set Bottom for this selection"), "{e}");
    sketched["depths"] = json!({"bottom": -5});
    assert_bored(
        &generate(&mut doc, sketched).unwrap(),
        &[(POCKET, -5.0, 9.0)],
    );
}

#[test]
fn what_cannot_be_bored_is_refused_in_words() {
    let mut doc = plate_of_holes();
    for (operation, words) in [
        (
            bore(&["F5:side0"], json!({})),
            "The tool is as wide as the hole or wider",
        ),
        (
            bore(&["F2:side0"], json!({"pitch": 19})),
            "deeper than the tool's flutes are long",
        ),
        (bore(&["F6:side0"], json!({})), "in the way inside"),
        (bore(&[], json!({})), "has no holes"),
        (
            {
                let mut deep = bore(&[], by_range());
                deep["depths"] = json!({"bottom": -8});
                deep
            },
            "leave the Bottom empty",
        ),
        (
            {
                let mut drill = bore(&["F2:side0"], json!({}));
                drill["tool"] = json!(2);
                drill
            },
            "end mill",
        ),
    ] {
        let e = generate(&mut doc, operation).unwrap_err();
        assert!(e.contains(words), "{words}: {e}");
    }
    let mut add = |changes: Value| {
        let mut operation = bore(&["F2:side0"], json!({}));
        for (k, v) in changes.as_object().unwrap() {
            operation[k] = v.clone();
        }
        refused(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        )
    };
    for (changes, words) in [
        (json!({"depths": {"step_down": 1}}), "has no Stepdown"),
        (
            json!({"kind": {"type": "helical_bore", "pitch": 0}}),
            "Pitch",
        ),
        (
            json!({"kind": {"type": "helical_bore", "angle": 90}}),
            "Ramping Angle",
        ),
        (
            json!({"kind": {"type": "helical_bore", "finish": {"stock": 0}}}),
            "Finishing Stock",
        ),
        (
            json!({"kind": {"type": "helical_bore", "finish": {"feed": -1}}}),
            "Finish Feedrate",
        ),
    ] {
        let e = add(changes);
        assert!(e.contains(words), "{words}: {e}");
    }
}

#[test]
fn it_is_saved_posted_as_arcs_and_as_lines() {
    let mut doc = plate_of_holes();
    let mut operation = bore(&["F2:side0"], json!({"pitch": "1 mm", "angle": 6}));
    // (A number is kept as a real one.)
    operation["kind"]["finish"] = json!({"stock": 0.2, "feed": 400.0});
    operation["stepover"] = json!(2);
    let kind = operation["kind"].clone();
    generate(&mut doc, operation).unwrap();
    let read = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    let saved = query(&read, json!({"query": "cam_operations", "setup": 1}));
    assert_eq!(saved["operations"][0]["kind"]["finish"], kind["finish"]);
    assert_eq!(
        saved["operations"][0]["kind"]["type"],
        json!("helical_bore")
    );
    // The helix's lines: arcs that go down, or none.
    let helices = |doc: &Document<MockKernel>| {
        let posted = query(doc, json!({"query": "cam_post", "setup": 1}));
        let text = posted["text"].as_str().unwrap().to_owned();
        let arcs: Vec<&str> = text.lines().filter(|l| l.starts_with("G3 ")).collect();
        assert!(text.contains("Z-6"), "{text}");
        (
            arcs.len(),
            arcs.iter().filter(|l| l.contains(" Z-")).count(),
        )
    };
    // Two helices of 6 turns, a level turn and a half circle each.
    assert_eq!(helices(&doc), (16, 12));
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"post": {"arcs": false}}}),
    );
    assert_eq!(helices(&doc), (0, 0));
}

#[test]
fn make_hole_operations_bores_what_no_drill_fits() {
    let mut doc = plate_of_holes();
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "min": 8, "spot": false}),
    );
    let row = |plan: &Value, diameter: f64| {
        plan["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["diameter"] == json!(diameter))
            .unwrap_or_else(|| panic!("no Ø{diameter}: {plan:#}"))
            .clone()
    };
    // Past every drill: bored with the end mill at hand. A Ø10 has a drill
    // made for it, and the bore offered beside it.
    let wide = row(&plan, 24.0);
    assert_eq!(wide["operation"], json!("helical_bore"), "{plan:#}");
    assert_eq!(wide["number"], json!(1), "{plan:#}");
    assert!(wide.get("reason").is_none(), "{plan:#}");
    let ten = row(&plan, 10.0);
    assert!(ten.get("operation").is_none(), "{plan:#}");
    assert_eq!(ten["bore"]["number"], json!(1), "{plan:#}");
    // The end mill chosen for the Ø10 groups: bored too.
    let chosen: Vec<Value> = plan["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["diameter"] == json!(10.0))
        .map(|r| json!({"group": r["group"], "tool": 1}))
        .collect();
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "min": 8, "tools": chosen}),
    );
    // Nothing is drilled: no Spot and no tool put in the machine.
    assert_eq!(plan["tools"], json!([]), "{plan:#}");
    let operations = plan["operations"].as_array().unwrap().clone();
    assert!(
        operations.iter().all(|o| {
            o["kind"]["type"] == json!("helical_bore")
                && o["tool"] == json!(1)
                && o["name"].as_str().unwrap().starts_with("Bore Ø")
        }),
        "{plan:#}"
    );
    let batch: Vec<Value> = operations
        .iter()
        .map(|o| json!({"cmd": "cam_operation_add", "setup": 1, "operation": o}))
        .collect();
    command(&mut doc, Value::Array(batch));
    command(&mut doc, json!({"cmd": "cam_generate"}));
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let mut found: Vec<([f64; 2], f64, f64)> = paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|o| {
            assert!(o.get("error").is_none(), "{o}");
            bored(o)
        })
        .collect();
    found.sort_by(|a, b| a.1.total_cmp(&b.1));
    let deep: Vec<f64> = found
        .iter()
        .map(|f| (f.1 * 1000.0).round() / 1000.0)
        .collect();
    assert_eq!(deep, [-11.0, -6.0, -4.0], "{found:?}");
}

#[test]
fn a_lathe_has_no_helical_bore() {
    let mut doc = plate_of_holes();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": {"id": "lathe", "machine": {
                "name": "Lathe", "controller": "fanuc_turning",
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000, "rapid_feed": 20000,
                "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}},
                "tools": {"tools": [
                    {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
                     "diameter": 20, "flute_length": 3, "length": 30}]}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "lathe"}},
        ]),
    );
    let e = refused(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 2, "operation": bore(&["F2:side0"], json!({}))}),
    );
    assert!(e.contains("give it turning operations"), "{e}");
}
