// SPDX-License-Identifier: MIT
//! Holes whose modelled thread runs along a part of their drilled wall and
//! leaves the rest of it (mitcad#7239): the plate of `holes_h1a_tests`
//! without its boss and M6x1 - 6H holes 8 deep. F9's two have a modelled
//! thread 5 long that leaves the lower 3 mm of the wall, F10's a cosmetic
//! one (its whole wall is on the body), F11's one as F9's whose crests are a
//! cylinder of the body too, F12's one 5 long from 3 mm down, which leaves
//! the upper 3 mm. Each is found from its start to its bottom.

use mitcad_model::kernel::BoundingBox;

use super::*;

const TWO: [[f64; 2]; 2] = [[20.0, 20.0], [40.0, 22.0]];
const WHOLE: [f64; 2] = [20.0, 35.0];
const CRESTED: [f64; 2] = [30.0, 10.0];
const LOWER: [f64; 2] = [10.0, 28.0];
const UP: [f64; 3] = [0.0, 0.0, 1.0];
const DOWN: [f64; 3] = [0.0, 0.0, -1.0];

/// A hole's wall (or its thread's crests) between two heights, its axis from
/// the hole's start into the material as a drilled wall's: a thread along a
/// part of it is measured from there.
fn wall_from(kernel: &MockKernel, face: &str, at: [f64; 2], z: [f64; 2], diameter: f64) {
    let start = [at[0], at[1], z[1]];
    wall(kernel, face, start, DOWN, diameter, z[1] - z[0], true, 1.0);
}

fn threaded_plate() -> Document<MockKernel> {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    doc.kernel().measures_selections.set(true);
    doc.kernel().side_planes.borrow_mut().insert(
        "F1:top".into(),
        mitcad_model::kernel::Plane {
            origin: [0.0, 0.0, 10.0],
            normal: UP,
        },
    );
    let walls = [
        ("F9:hole0.wall", TWO[0]),
        ("F9:hole1.wall", TWO[1]),
        ("F10:hole0.wall", WHOLE),
        ("F11:hole0.wall", CRESTED),
        ("F12:hole0.wall", LOWER),
    ];
    for (face, at) in walls {
        wall_from(doc.kernel(), face, at, [2.0, 10.0], 5.0);
    }
    let part = json!({"modeled": true, "length": 5});
    for (places, more) in [
        (&TWO[..], part.clone()),
        (&[WHOLE][..], json!({})),
        (&[CRESTED][..], part),
        (
            &[LOWER][..],
            json!({"modeled": true, "length": 5, "offset": 3}),
        ),
    ] {
        let points: Vec<[f64; 3]> = places.iter().map(|p| [p[0], p[1], 10.0]).collect();
        let mut thread = json!({"designation": "M6x1", "class": "6H"});
        for (key, value) in more.as_object().unwrap() {
            thread[key] = value.clone();
        }
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "hole",
                "placement": {"type": "face", "body": "F1.b0", "face": "F1:top", "points": points},
                "diameter": 5, "extent": {"type": "distance", "depth": 8}, "thread": thread}}),
        );
    }
    let kernel = doc.kernel();
    // What the threads left of the walls, now that the features measured
    // them whole.
    for (face, at) in walls {
        match face {
            "F10:hole0.wall" => {}
            "F12:hole0.wall" => wall_from(kernel, face, at, [7.0, 10.0], 5.0),
            _ => wall_from(kernel, face, at, [2.0, 5.0], 5.0),
        }
    }
    let crests = "F11:thread(F11:hole0.wall)";
    wall_from(kernel, crests, CRESTED, [5.0, 10.0], 4.917);
    // The bores are empty out to their walls, with material round their
    // threads: three boxes each, whose corners are inside the major
    // diameter.
    for (_, at) in walls {
        for (x, y) in [(2.5, 1.0), (1.8, 1.8), (1.0, 2.5)] {
            kernel.hollows.borrow_mut().push(BoundingBox {
                min: [at[0] - x, at[1] - y, 2.0],
                max: [at[0] + x, at[1] + y, 20.0],
            });
        }
    }
    let mill = |number: u32, shape: Value, diameter: f64, flute: f64| {
        json!({"cmd": "cam_tool_put", "machine": "router", "tool": {
            "number": number, "shape": shape, "diameter": diameter, "flute_length": flute,
            "length": 40, "cutting": {"spindle_rpm": 8000, "feed": 300, "plunge_feed": 150}}})
    };
    command(
        &mut doc,
        json!([
            mill(7, json!({"kind": "spot_drill", "point_angle": 90}), 6.0, 10.0),
            mill(8, json!({"kind": "thread_mill", "angle": 60}), 4.0, 1.5),
            mill(9, json!({"kind": "flat"}), 3.0, 12.0),
            {"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": "aluminium_6061"}},
        ]),
    );
    doc
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap_or(f64::NAN)
}

/// The one hole or boss found at `at`.
fn found_at(answer: &Value, at: [f64; 2]) -> Value {
    let there: Vec<&Value> = answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| h["center"] == json!(at))
        .collect();
    assert_eq!(there.len(), 1, "at {at:?}: {there:#?}");
    there[0].clone()
}

#[test]
fn a_hole_is_found_from_its_start_past_the_piece_its_thread_left() {
    let answer = holes(&threaded_plate());
    for (at, faces) in [
        (TWO[0], json!(["F9:hole0.wall"])),
        (TWO[1], json!(["F9:hole1.wall"])),
        (WHOLE, json!(["F10:hole0.wall"])),
        (
            CRESTED,
            json!(["F11:hole0.wall", "F11:thread(F11:hole0.wall)"]),
        ),
        (LOWER, json!(["F12:hole0.wall"])),
    ] {
        let hole = found_at(&answer, at);
        assert_eq!(hole["top"], json!(0.0), "{hole:#}");
        assert_eq!(hole["bottom"], json!(-8.0), "{hole:#}");
        assert_eq!(hole["depth"], json!(8.0), "{hole:#}");
        assert_eq!(hole["diameter"], json!(5.0), "{hole:#}");
        assert_eq!(hole["steps"].as_array().unwrap().len(), 1, "{hole:#}");
        assert_eq!(hole["faces"], faces, "{hole:#}");
        assert_eq!(hole["end"], json!("flat"), "{hole:#}");
        assert_eq!(hole["partial"], json!(false), "{hole:#}");
        assert_eq!(hole["open"], json!(true), "{hole:#}");
    }
}

/// One Spot from the holes' start and one Drill to their bottom for all the
/// M6 holes, the whole wall's among them: Same Thread, Only Same Hole Depth
/// and Only Same Z Top find them alike.
#[test]
fn the_spot_starts_at_the_holes_start_and_the_drill_takes_them_all() {
    let mut doc = threaded_plate();
    let plan = query(
        &doc,
        json!({"query": "cam_hole_plan", "setup": 1, "min": 5, "max": 5, "tap": false}),
    );
    let of = |plan: &Value, test: &dyn Fn(&Value) -> bool| -> Vec<Value> {
        let all = plan["operations"].as_array().unwrap().iter();
        all.filter(|o| test(o)).cloned().collect()
    };
    let spots = of(&plan, &|o| o["kind"]["cycle"] == json!("spot"));
    assert_eq!(spots.len(), 1, "{plan:#}");
    let deep = number(&plan["spot"]["depth"]);
    assert!(deep > 0.0 && deep < 3.0, "{plan:#}");
    let bottom = number(&spots[0]["depths"]["bottom"]);
    assert!((bottom + deep).abs() < 1e-3, "{bottom}: {plan:#}");

    let drills = of(&plan, &|o| {
        o["kind"]["holes"]["mode"] == json!("same_thread")
    });
    assert_eq!(drills.len(), 1, "{plan:#}");
    assert_eq!(drills[0]["depths"]["bottom"], json!(-8.0), "{plan:#}");
    let rule = &drills[0]["kind"]["holes"];
    assert_eq!(rule["same_depth"], json!(true), "{plan:#}");
    assert_eq!(rule["same_top"], json!(true), "{plan:#}");

    let id = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": drills[0]}),
    )["operation"]
        .clone();
    let answer = query(
        &doc,
        json!({"query": "cam_holes", "setup": 1, "operation": id}),
    );
    let drilled = &answer["drilled"];
    let mut centers: Vec<[f64; 2]> = ["picked", "added"]
        .iter()
        .flat_map(|key| drilled[key].as_array().unwrap())
        .map(|i| {
            let center = &answer["holes"][i.as_u64().unwrap() as usize]["center"];
            [number(&center[0]), number(&center[1])]
        })
        .collect();
    centers.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    assert_eq!(
        centers,
        [LOWER, TWO[0], WHOLE, CRESTED, TWO[1]],
        "{drilled}"
    );
}

/// A counterbore a later feature cuts over such a hole stays its step, and
/// the bore starts under it.
#[test]
fn a_later_counterbore_over_the_thread_stays_a_step() {
    let mut doc = threaded_plate();
    command(&mut doc, cut(CRESTED, 8.0, 9.0, 2.0, "cut"));
    let kernel = doc.kernel();
    wall_from(kernel, "F13:side0", CRESTED, [8.0, 10.0], 9.0);
    let crests = "F11:thread(F11:hole0.wall)";
    wall_from(kernel, crests, CRESTED, [5.0, 8.0], 4.917);
    let hole = found_at(&holes(&doc), CRESTED);
    assert_eq!(
        hole["steps"],
        json!([
            {"diameter": 9.0, "top": 0.0, "bottom": -2.0},
            {"diameter": 5.0, "top": -2.0, "bottom": -8.0},
        ]),
        "{hole:#}"
    );
}

/// The lowest and the highest work Z of the arcs an operation cuts, where
/// each starts and ends (a thread's first ends a quarter pitch up).
fn arcs(doc: &mut Document<MockKernel>, operation: Value) -> [f64; 2] {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    let last = paths["operations"].as_array().unwrap().last().unwrap();
    let moves = last["toolpath"]["moves"]
        .as_array()
        .unwrap_or_else(|| panic!("{last:#}"));
    let heights = moves
        .windows(2)
        .filter(|pair| pair[1].get("center").is_some())
        .flat_map(|pair| [number(&pair[0]["to"][2]), number(&pair[1]["to"][2])]);
    heights.fold([f64::INFINITY, f64::NEG_INFINITY], |[low, high], z| {
        [low.min(z), high.max(z)]
    })
}

/// On the face of the piece: a Helical Bore goes to the hole's bottom (the
/// upper piece ends at Z-3), a Thread Milling from the hole's start to the
/// thread's end (the lower piece runs from Z-5 to Z-8).
#[test]
fn a_helical_bore_and_a_thread_milling_take_the_whole_bore() {
    let mut doc = threaded_plate();
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    for at in [TWO[0], TWO[1], WHOLE, CRESTED, LOWER] {
        kernel.openings.borrow_mut().push((
            [at[0] - 2.5, at[1] - 2.5],
            [at[0] + 2.5, at[1] + 2.5],
            Some(2.0),
        ));
    }
    let on = |face: &str| json!([{"kind": "point", "at": {"body": "F1.b0", "face": face}}]);
    let [low, _] = arcs(
        &mut doc,
        json!({"kind": {"type": "helical_bore", "finish": {}}, "tool": 9,
               "inputs": on("F12:hole0.wall")}),
    );
    assert!((low + 8.0).abs() < 1e-6, "the bore ends at {low}");
    let [low, high] = arcs(
        &mut doc,
        json!({"kind": {"type": "thread_mill", "already_drilled": true}, "tool": 8,
               "inputs": on("F9:hole0.wall")}),
    );
    assert!((low + 5.0).abs() < 1e-6, "the thread ends at {low}");
    assert!(high > -1e-6, "the thread starts at {high}");
}
