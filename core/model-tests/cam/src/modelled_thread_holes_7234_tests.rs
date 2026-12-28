// SPDX-License-Identifier: MIT
//! Make Hole Operations of holes whose modelled thread left no piece of
//! their drilled wall (mitcad#7234): the plate of `holes_h1a_tests` without
//! its boss, two M6x1 - 6H holes 8 deep (F9) and one 6 deep (F10), their
//! threads modelled. The wall's name, which the body no longer has, stays
//! the hole's pick: planned operations add and generate, Hole Selection
//! compares with it, a template's operation is given it, and a toolpath
//! pattern goes round it (mitcad#7497).

use mitcad_model::cam::library::set_user_cam_library;
use mitcad_model::features::GeomRef;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::testing::unique_temp_dir;

use super::super::refused;
use super::*;

const DEEP: [[f64; 2]; 2] = [[20.0, 20.0], [40.0, 25.0]];
const SHALLOW: [f64; 2] = [20.0, 35.0];
const WALLS: [&str; 3] = ["F9:hole0.wall", "F9:hole1.wall", "F10:hole0.wall"];

/// The plate with its three tapped holes, a 6 mm spot drill (7) beside the
/// router's 6 mm end mill (1) and 5 mm drill (2).
fn threaded_plate() -> Document<MockKernel> {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    doc.kernel().measures_selections.set(true);
    doc.kernel().side_planes.borrow_mut().insert(
        "F1:top".into(),
        mitcad_model::kernel::Plane {
            origin: [0.0, 0.0, 10.0],
            normal: [0.0, 0.0, 1.0],
        },
    );
    let places = [
        (WALLS[0], DEEP[0], 8.0),
        (WALLS[1], DEEP[1], 8.0),
        (WALLS[2], SHALLOW, 6.0),
    ];
    for (face, at, depth) in places {
        let low = [at[0], at[1], 10.0 - depth];
        let up = [0.0, 0.0, 1.0];
        wall(doc.kernel(), face, low, up, 5.0, depth, true, 1.0);
    }
    for (points, depth) in [
        (json!([[20, 20, 10], [40, 25, 10]]), 8),
        (json!([[20, 35, 10]]), 6),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "hole",
                "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": points},
                "diameter": 5, "extent": {"type": "distance", "depth": depth},
                "thread": {"designation": "M6x1", "class": "6H", "modeled": true}}}),
        );
    }
    // The bores are empty out to their walls, with material round their
    // threads: three boxes each, whose corners are inside the major
    // diameter.
    for (_, at, depth) in places {
        for (x, y) in [(2.5, 1.0), (1.8, 1.8), (1.0, 2.5)] {
            doc.kernel().hollows.borrow_mut().push(BoundingBox {
                min: [at[0] - x, at[1] - y, 10.0 - depth],
                max: [at[0] + x, at[1] + y, 20.0],
            });
        }
    }
    let shape = doc.body_shape(BodyUid::new(FeatureUid(1), 0)).unwrap();
    for gone in WALLS {
        assert!(
            shape.faces.iter().all(|f| f.to_string() != gone),
            "{gone} is left on the body"
        );
        // Nor does the kernel know its surface any more, as a real one: the
        // mock tells a listed surface of a face the body has lost too, and
        // no test here would reach the bore the feature measured.
        doc.kernel().surfaces.borrow_mut().remove(gone);
        let wall: GeomRef = serde_json::from_value(json!({"body": "F1.b0", "face": gone})).unwrap();
        assert!(doc.resolve_axis(&wall).is_err(), "{gone} is still found");
    }
    command(
        &mut doc,
        json!([
            {"cmd": "cam_tool_put", "machine": "router", "tool": {
                "number": 7, "name": "6 mm spot drill", "shape": {"kind": "spot_drill", "point_angle": 90},
                "diameter": 6, "flute_length": 10, "length": 50,
                "cutting": {"spindle_rpm": 8000, "feed": 300, "plunge_feed": 150}}},
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": "aluminium_6061"}},
        ]),
    );
    doc
}

/// The plan for the tapped holes alone.
fn thread_plan(doc: &Document<MockKernel>) -> Value {
    let ask = |skip: &[Value]| {
        query(
            doc,
            json!({"query": "cam_hole_plan", "setup": 1, "min": 5, "max": 5, "skip_groups": skip}),
        )
    };
    let plain: Vec<Value> = ask(&[])["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["thread"].is_null())
        .map(|r| r["group"].clone())
        .collect();
    assert!(
        !plain.is_empty(),
        "the plate's plain holes of the same bore"
    );
    ask(&plain)
}

/// The plan's tools and operations added in one batch, as Make Operations
/// adds them (the taps' speeds by hand: this machine is too fast for them),
/// and generated: the operations' ids in the plan's order.
fn add_and_generate(doc: &mut Document<MockKernel>, plan: &Value) -> Vec<Value> {
    let tools = plan["tools"].as_array().unwrap().iter().map(|t| {
        let mut tool = t["tool"].clone();
        if tool["shape"]["kind"] == json!("tap") {
            tool["cutting"] = json!({"spindle_rpm": 8000, "feed": 8000, "plunge_feed": 8000});
        }
        json!({"cmd": "cam_tool_put", "machine": t["machine"], "tool": tool})
    });
    let operations = plan["operations"].as_array().unwrap().iter();
    let batch: Vec<Value> = tools
        .chain(operations.map(|o| json!({"cmd": "cam_operation_add", "setup": 1, "operation": o})))
        .collect();
    command(doc, Value::Array(batch));
    generated(doc)
}

/// The setup generated, every operation up to date: their ids.
fn generated(doc: &mut Document<MockKernel>) -> Vec<Value> {
    command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let answer = query(doc, json!({"query": "cam_operations", "setup": 1}));
    let operations = answer["operations"].as_array().unwrap();
    for o in operations {
        assert_eq!(o["state"], json!("up_to_date"), "{o:#}");
    }
    operations.iter().map(|o| o["id"].clone()).collect()
}

/// The centres of the holes an operation picks and of those its Hole
/// Selection adds.
fn drilled(doc: &Document<MockKernel>, ask: Value) -> [Vec<[f64; 2]>; 2] {
    let mut request = json!({"query": "cam_holes", "setup": 1});
    for (key, value) in ask.as_object().unwrap() {
        request[key] = value.clone();
    }
    let answer = query(doc, request);
    ["picked", "added"].map(|key| {
        answer["drilled"][key]
            .as_array()
            .unwrap_or_else(|| panic!("{:#}", answer["drilled"]))
            .iter()
            .map(|i| {
                let hole = &answer["holes"][i.as_u64().unwrap() as usize];
                [0, 1].map(|k| hole["center"][k].as_f64().unwrap())
            })
            .collect()
    })
}

/// Where an operation goes into the plate, sorted.
fn places(doc: &Document<MockKernel>, id: &Value) -> Vec<[i64; 2]> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let operations = paths["operations"].as_array().unwrap();
    let operation = operations.iter().find(|o| o["id"] == *id).unwrap();
    let mut at: Vec<[i64; 2]> = operation["toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("{operation:#}"))
        .iter()
        .filter(|m| m["to"][2].as_f64().is_some_and(|z| z < -0.5))
        .map(|m| [0, 1].map(|k| m["to"][k].as_f64().unwrap().round() as i64))
        .collect();
    at.sort_unstable();
    at.dedup();
    at
}

#[test]
fn planned_operations_of_modelled_threads_add_and_generate() {
    let mut doc = threaded_plate();
    let found = holes(&doc);
    let modelled = found["holes"].as_array().unwrap().iter();
    let modelled: Vec<&Value> = modelled
        .filter(|h| h["thread"]["modelled"] == json!(true))
        .collect();
    assert_eq!(modelled.len(), 3, "{found:#}");

    let plan = thread_plan(&doc);
    let operations = plan["operations"].as_array().unwrap().clone();
    let cycles: Vec<&str> = operations
        .iter()
        .map(|o| o["kind"]["cycle"].as_str().unwrap_or("drill"))
        .collect();
    assert_eq!(
        cycles,
        ["spot", "drill", "drill", "tapping", "tapping"],
        "{plan:#}"
    );
    for input in operations
        .iter()
        .flat_map(|o| o["inputs"].as_array().unwrap())
    {
        let face = input["at"]["face"].as_str().unwrap_or_default();
        assert!(WALLS.contains(&face), "{input}: {plan:#}");
    }

    let ids = add_and_generate(&mut doc, &plan);
    assert_eq!(ids.len(), 5);
    let mut by_depth = [0, 0];
    for (id, cycle) in ids.iter().zip(&cycles) {
        let [picked, added] = drilled(&doc, json!({"operation": id}));
        if *cycle == "spot" {
            // The plain holes of the same bore are left out: the Spot
            // names its holes itself.
            assert_eq!((picked.len(), added.len()), (3, 0), "{picked:?} {added:?}");
            assert_eq!(places(&doc, id), [[20, 20], [20, 35], [40, 25]]);
        } else if picked == [SHALLOW] {
            // Only Same Hole Depth: no other hole is 6 deep.
            assert!(added.is_empty(), "{added:?}");
            assert_eq!(places(&doc, id), [[20, 35]]);
            by_depth[0] += 1;
        } else {
            let mut both = [picked.clone(), added.clone()].concat();
            both.sort_by(|a, b| a[0].total_cmp(&b[0]));
            assert_eq!((picked.len(), added.len()), (1, 1), "{picked:?} {added:?}");
            assert_eq!(both, DEEP);
            assert_eq!(places(&doc, id), [[20, 20], [40, 25]]);
            by_depth[1] += 1;
        }
    }
    assert_eq!(by_depth, [2, 2], "a Drill and a Tap for each depth");
}

/// The rules alone and together, with the wall's name picked and with the
/// point on the bore's axis that templates gave such a hole before.
#[test]
fn hole_selection_compares_with_a_modelled_threads_hole() {
    let doc = threaded_plate();
    let by = |at: Value, rule: Value| {
        drilled(
            &doc,
            json!({"changes": {"kind": {"type": "drill", "holes": rule}, "tool": 2,
                               "inputs": [{"kind": "point", "at": at}], "depths": {"bottom": -3}}}),
        )
    };
    let wall = || json!({"body": "F1.b0", "face": WALLS[0]});
    let on_axis = || json!({"point": [20, 20, 10]});
    for at in [wall(), on_axis()] {
        let [picked, mut added] = by(at.clone(), json!({"mode": "same_thread"}));
        added.sort_by(|a, b| a[0].total_cmp(&b[0]));
        assert_eq!(picked, [DEEP[0]], "{at}");
        assert_eq!(added, [SHALLOW, DEEP[1]], "{at}");
        let deep = json!({"mode": "same_thread", "same_depth": true, "same_top": true});
        assert_eq!(by(at.clone(), deep), [vec![DEEP[0]], vec![DEEP[1]]], "{at}");
    }
}

/// Whether a bore is still in the body is asked of the kernel once for each
/// version of the body, however many operations read the wall: it takes
/// seconds on a real thread. The voids taken away here, the kernel would
/// call every bore filled.
#[test]
fn a_modelled_threads_bore_is_asked_of_the_kernel_once_a_body() {
    const GONE: &str = "A point of the CAM setup or operation cannot be found.";
    let mut doc = threaded_plate();
    let drill = |wall: &str| {
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "kind": {"type": "drill"}, "tool": 2, "depths": {"bottom": -6},
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": wall}}]}})
    };
    command(&mut doc, drill(WALLS[0]));
    doc.kernel().hollows.borrow_mut().clear();
    command(&mut doc, drill(WALLS[0]));
    // The body changed: asked again.
    command(&mut doc, cut([52.0, 34.0], 0.0, 4.0, 10.0, "cut"));
    let refusal = refused(&mut doc, drill(WALLS[0]));
    assert!(refusal.contains(GONE), "{refusal}");
}

/// A template's drilling put into another job is given the like hole there
/// by its wall's name, so that its Hole Selection compares with it.
#[test]
fn a_templates_drilling_takes_modelled_threads() {
    let _library = crate::USER_LIBRARY
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    set_user_cam_library(Some(unique_temp_dir("cam-templates-modelled")));
    let mut doc = threaded_plate();
    let drilling = json!({"name": "M6 holes", "tool": 2, "depths": {"bottom": -8},
        "kind": {"type": "drill", "holes": {"mode": "same_thread", "same_depth": true}},
        "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": WALLS[0]}}]});
    let id = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": drilling}),
    )["operation"]
        .clone();
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_template_save", "name": "Tapped", "operations": [id]}),
    );
    assert_eq!(saved["needs_picks"], json!([]), "{saved:#}");

    let mut other = threaded_plate();
    let inserted = command(
        &mut other,
        json!({"cmd": "cam_template_insert", "template": saved["id"], "setup": 1}),
    );
    set_user_cam_library(None);
    let ids = generated(&mut other);
    assert_eq!(json!(ids), inserted["operations"], "{inserted:#}");
    assert_eq!(
        drilled(&other, json!({"operation": ids[0]})),
        [vec![DEEP[0]], vec![DEEP[1]]]
    );
    assert_eq!(places(&other, &ids[0]), [[20, 20], [40, 25]]);
}

/// The machine's turning tool and a live 5 mm drill along the spindle.
fn mill_turn() -> Value {
    json!({
        "id": "mill-turn",
        "machine": {
            "name": "Mill-turn",
            "controller": "fanuc_turning",
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000,
            "rapid_feed": 20000,
            "lathe": {"turret_stations": 12, "chuck_diameter": 160, "chuck_length": 50,
                      "axes": {"c": true, "live_tools": true}}
        },
        "tools": {"tools": [
            {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
             "diameter": 20, "flute_length": 3, "length": 30},
            {"number": 5, "shape": {"kind": "drill"}, "diameter": 5, "mount": "axial",
             "flute_length": 30, "length": 60,
             "cutting": {"spindle_rpm": 2000, "feed": 200, "plunge_feed": 100}}
        ]}
    })
}

/// Auto Bottom goes to the floor of the bores a modelled thread took, the
/// picked one's and those Hole Selection adds.
#[test]
fn auto_bottom_finds_a_modelled_threads_blind_floor() {
    let doc = threaded_plate();
    for (at, floor) in [(DEEP[0], 2.0), (DEEP[1], 2.0), (SHALLOW, 4.0)] {
        doc.kernel().openings.borrow_mut().push((
            [at[0] - 2.5, at[1] - 2.5],
            [at[0] + 2.5, at[1] + 2.5],
            Some(floor),
        ));
    }
    for (wall, bottom) in [(WALLS[0], -8.0), (WALLS[2], -6.0)] {
        let answer = query(
            &doc,
            json!({"query": "cam_auto_bottom", "setup": 1, "operation": {
                "kind": {"type": "drill", "holes": {"mode": "same_thread", "same_depth": true}},
                "tool": 2, "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": wall}}]}}),
        );
        let z = answer["resolved_bottom"].as_f64().unwrap_or(f64::NAN);
        assert!((z - bottom).abs() < 1e-6, "{wall}: {answer:#}");
        assert_eq!(answer["bottom_source"], json!("blind_hole"), "{wall}");
    }
}

/// Such a wall is still an axis: each work axis of a mill setup, a lathe's
/// spindle axis, and a live tool's hole there, drilled to its floor with
/// no Bottom set.
#[test]
fn a_modelled_threads_wall_is_an_axis_and_a_live_tools_hole() {
    let mut doc = threaded_plate();
    let wall = |k: usize| json!({"body": "F1.b0", "face": WALLS[k]});
    for (axis, wcs) in [
        ("z", json!({"z": wall(0)})),
        (
            "x",
            json!({"orientation": "x_and_y", "x": wall(0), "y": "x"}),
        ),
        (
            "y",
            json!({"orientation": "x_and_y", "x": "x", "y": wall(0)}),
        ),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_setup_add", "setup": {"machine": "router", "wcs": wcs}}),
        );
        let setups = query(&doc, json!({"query": "cam_setups"}));
        let work = &setups["setups"].as_array().unwrap().last().unwrap()["work"];
        let along = [0, 1, 2].map(|k| work[axis][k].as_f64().unwrap_or(f64::NAN));
        assert!(
            along
                .iter()
                .zip([0.0, 0.0, 1.0])
                .all(|(a, b)| (a - b).abs() < 1e-9),
            "{axis}: {work}"
        );
    }

    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": mill_turn()}),
    );
    let setup = command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "mill-turn", "wcs": {"z": wall(0)},
               "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5}}}),
    )["setup"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": setup, "operation": {
            "kind": {"type": "drill"}, "tool": 5, "live": "face",
            "inputs": [{"kind": "point", "at": wall(1)}]}}),
    );
    let paths = query(&doc, json!({"query": "cam_toolpaths", "setup": setup}));
    let operation = &paths["operations"][0];
    let ends: Vec<[f64; 3]> = operation["toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("{operation:#}"))
        .iter()
        .filter_map(|m| serde_json::from_value(m["to"].clone()).ok())
        .collect();
    let deepest = ends
        .iter()
        .copied()
        .min_by(|a, b| a[2].total_cmp(&b[2]))
        .unwrap();
    // The spindle runs through the first hole: the second is 20.6 mm off.
    assert!((deepest[2] + 8.0).abs() < 1e-6, "{operation:#}");
    assert!(
        (deepest[0].hypot(deepest[1]) - 20.0f64.hypot(5.0)).abs() < 1e-6,
        "{operation:#}"
    );
}

/// Such a wall is a circular toolpath pattern's axis (mitcad#7497): an
/// upright hole's is where the copies go round, a slanted one's is refused
/// as any slanted axis is.
#[test]
fn a_pattern_goes_round_a_modelled_threads_upright_hole_only() {
    const SLANTED: &str = "F11:hole0.wall";
    let mut doc = threaded_plate();
    // A third M6 hole 8 deep, from (30, 14) on the top, 3 degrees aslant.
    let up = {
        let length = 0.05f64.hypot(1.0);
        [0.05 / length, 0.0, 1.0 / length]
    };
    let start = [30.0, 14.0, 10.0];
    let low: [f64; 3] = std::array::from_fn(|i| start[i] - 8.0 * up[i]);
    wall(doc.kernel(), SLANTED, low, up, 5.0, 8.0, true, 1.0);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "hole",
            "placement": {"type": "plane", "plane": {"origin": start, "normal": up},
                          "points": [start]},
            "diameter": 5, "extent": {"type": "distance", "depth": 8},
            "thread": {"designation": "M6x1", "class": "6H", "modeled": true}}}),
    );
    // Its bore is empty, with material round its thread: boxes about the
    // axis' middle, wider by what it leans to each side.
    let middle = (start[0] + low[0]) / 2.0;
    for (x, y) in [(2.75, 1.3), (2.05, 2.05), (1.3, 2.75)] {
        doc.kernel().hollows.borrow_mut().push(BoundingBox {
            min: [middle - x, start[1] - y, 2.0],
            max: [middle + x, start[1] + y, 20.0],
        });
    }
    doc.kernel().surfaces.borrow_mut().remove(SLANTED);
    let gone: GeomRef = serde_json::from_value(json!({"body": "F1.b0", "face": SLANTED})).unwrap();
    assert!(doc.resolve_axis(&gone).is_err(), "the wall is still found");

    let drill = json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
        "kind": {"type": "drill"}, "tool": 2, "depths": {"bottom": -6},
        "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": WALLS[0]}}]}});
    let drill = command(&mut doc, drill)["operation"].clone();
    let round = |wall: &str| {
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"patterns": [
            {"name": "Plates", "operations": [drill], "kind": {"type": "circular", "count": 3,
             "axis": {"at": {"body": "F1.b0", "face": wall}}}}]}})
    };
    command(&mut doc, round(WALLS[1]));
    let setups = query(&doc, json!({"query": "cam_setups"}));
    let row = &setups["setups"][0]["patterns"][0];
    for (k, at) in DEEP[1].into_iter().enumerate() {
        let center = row["center"][k].as_f64().unwrap_or(f64::NAN);
        assert!((center - at).abs() < 1e-6, "{row:#}");
    }
    let why = refused(&mut doc, round(SLANTED));
    assert!(why.contains("The axis is slanted"), "{why}");
}
