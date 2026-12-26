// SPDX-License-Identifier: MIT
//! A lathe setup's work zero along the spindle axis (mitcad#2761, GitHub
//! mitcad/Mitcad#831) through the JSON api on the mock kernel: the block
//! 40 x 30 x 10 turned about the design's Z through its middle
//! (turning_tests.rs), a part from its front to 10 mm behind it. Each work
//! zero (a stock corner, the front of the part, the front of the stock,
//! the back of the part, a point, a plane across the axis) with its
//! Origin Z moves the whole turning by the same distance along the axis:
//! the frame, the profile, the stock (a bar or a stock body), the spun
//! target, the toolpaths, the program and the checks agree with the
//! part's front as the zero, shifted. A slanted plane is refused in
//! words, and so are a lathe's own work zeros and a face on a mill, whose
//! stock corners keep their meaning.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

/// A two-axis lathe on a Fanuc control: a turning tool and a parting
/// blade 40 mm deep, which reaches the centre of the spun target's stock
/// too (its corners 25 mm from the axis, the stock 2 mm over them).
fn lathe() -> Value {
    json!({
        "id": "lathe",
        "machine": {
            "name": "Lathe",
            "controller": "fanuc_turning",
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000,
            "rapid_feed": 20000,
            "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
        },
        "tools": {"tools": [
            {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
             "diameter": 20, "flute_length": 3, "length": 30},
            {"number": 2, "name": "Parting", "shape": {"kind": "parting", "width": 3},
             "diameter": 20, "flute_length": 40, "length": 50}
        ]}
    })
}

/// The block (F2.b0) on the lathe with `stock` and the lathe values
/// `lathe`; with `stock_body`, a 60 x 60 x 20 block about the part's axis
/// (F4.b0) is the stock. Facing, roughing, finishing and (on a bar)
/// parting off at the part's back: no operation names a Z of its own, so
/// every Z of the turning follows the work zero.
fn turned(lathe_values: Value, stock_body: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    let stock = if stock_body {
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [-10, -15], "width": 60, "height": 60},
                {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
                  "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            ]),
        );
        json!({"kind": "body", "body": "F4.b0"})
    } else {
        json!({"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5})
    };
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": lathe()}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "bodies": ["F2.b0"],
            "stock": stock,
            "post": {"canned_cycles": true},
            "lathe": lathe_values
        }}),
    );
    let mut operations = vec![
        json!({"kind": {"type": "turn_face"}, "tool": 1}),
        json!({"kind": {"type": "turn_rough", "side": "outside"}, "tool": 1, "stock_to_leave": 0.2}),
        json!({"kind": {"type": "turn_finish", "side": "outside"}, "tool": 1}),
    ];
    // The stock body ends at the part's back: nothing to part off.
    if !stock_body {
        operations
            .push(json!({"kind": {"type": "turn_part_off"}, "tool": 2, "turning": {"peck": 3}}));
    }
    for operation in operations {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
        );
    }
    doc
}

/// The operations' states.
fn states(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "cam_operations", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["state"].as_str().unwrap().to_owned())
        .collect()
}

/// The first setup's work zero `origin` with the lathe values `lathe`.
fn set_zero(doc: &mut Document<MockKernel>, origin: &Value, lathe_values: &Value) {
    command(
        doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "wcs": {"origin": origin}, "lathe": lathe_values}}),
    );
}

fn f(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("not a number: {v}"))
}

/// Where a lathe setup has its work zero, and its stock and part from it.
#[derive(Debug)]
struct Frame {
    /// The work zero's design Z (the axis is the design's Z).
    origin_z: f64,
    stock_face: f64,
    stock_back: f64,
    stock_radius: f64,
    /// The outside profile's points `[x, z]`.
    profile: Vec<[f64; 2]>,
}

/// What a lathe setup computes, in its work coordinates.
#[derive(Debug)]
struct Turning {
    frame: Frame,
    /// Each operation's moves `[x, z]`.
    paths: Vec<Vec<[f64; 2]>>,
    /// The program with every Z word blanked, and the Z words.
    program: String,
    program_z: Vec<f64>,
    /// Generate's findings.
    findings: Vec<String>,
    /// The simulation: material left, gouges and rapid cuts.
    left: f64,
    gouges: usize,
    rapid_cuts: usize,
}

/// The program's text with its Z words taken out (comments dropped), and
/// the Z words' values in order.
fn program_words(text: &str) -> (String, Vec<f64>) {
    let mut rest = String::new();
    let mut zs = Vec::new();
    for line in text.lines() {
        let code = line.split('(').next().unwrap_or("");
        for word in code.split_whitespace() {
            match word.strip_prefix('Z') {
                Some(z) => {
                    zs.push(
                        z.parse::<f64>()
                            .unwrap_or_else(|_| panic!("{word} in {line}")),
                    );
                    rest.push_str("Z ");
                }
                None => {
                    rest.push_str(word);
                    rest.push(' ');
                }
            }
        }
        rest.push('\n');
    }
    (rest, zs)
}

/// Reads the first setup's frame.
fn frame(doc: &Document<MockKernel>, case: &str) -> Frame {
    let setups = query(doc, json!({"query": "cam_setups"}));
    let work = &setups["setups"][0]["work"];
    let part = &work["turning"]["part"];
    assert!(part.is_object(), "{case}: {work}");
    // The stock the view draws is the turning's.
    assert_eq!(work["stock_max"][2], part["stock_face"], "{case}");
    assert_eq!(
        work["stock_min"][2], work["turning"]["stock_back"],
        "{case}"
    );
    let outside = part["outside"].as_array().unwrap().iter();
    Frame {
        origin_z: f(&work["origin"][2]),
        stock_face: f(&part["stock_face"]),
        stock_back: f(&work["turning"]["stock_back"]),
        stock_radius: f(&part["stock_radius"]),
        profile: outside.map(|v| [f(&v["x"]), f(&v["z"])]).collect(),
    }
}

/// Generates the first setup and reads what it computes.
fn turning(doc: &mut Document<MockKernel>, case: &str) -> Turning {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    let setup = &generated["setups"][0];
    for op in setup["operations"].as_array().unwrap() {
        assert_eq!(op["state"], json!("up_to_date"), "{case}: {op}");
    }
    let findings = setup["findings"]
        .as_array()
        .map(|all| {
            all.iter()
                .map(|f| f["message"].as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default();
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}))["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| {
            op["turn_path"]["moves"]
                .as_array()
                .unwrap_or_else(|| panic!("{case}: {op}"))
                .iter()
                .map(|m| [f(&m["to"][0]), f(&m["to"][1])])
                .collect()
        })
        .collect();
    let post = query(doc, json!({"query": "cam_post", "setup": 1}));
    let (program, program_z) = program_words(post["text"].as_str().unwrap());
    let sim = query(doc, json!({"query": "cam_simulate", "setup": 1}));
    Turning {
        frame: frame(doc, case),
        paths,
        program,
        program_z,
        findings,
        left: f(&sim["left"]),
        gouges: sim["gouges"].as_array().map_or(0, Vec::len),
        rapid_cuts: sim["rapid_cuts"].as_array().map_or(0, Vec::len),
    }
}

fn near(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance
}

/// Whether `a` are `b`'s points `[x, z]`, every Z `d` less.
fn shifted_points(a: &[[f64; 2]], b: &[[f64; 2]], d: f64, tolerance: f64) -> bool {
    a.len() == b.len()
        && a.iter()
            .zip(b)
            .all(|(p, q)| near(p[0], q[0], tolerance) && near(p[1], q[1] - d, tolerance))
}

/// `got` is `reference` with its work zero `d` further away from the
/// chuck: the stock and the part `d` less in Z, the work zero's design Z
/// `d` more, everything across the axis as it was.
fn assert_frame_shifted(reference: &Frame, got: &Frame, d: f64, case: &str) {
    assert!(
        near(got.origin_z, reference.origin_z + d, 1e-9)
            && near(got.stock_face, reference.stock_face - d, 1e-9)
            && near(got.stock_back, reference.stock_back - d, 1e-9)
            && near(got.stock_radius, reference.stock_radius, 1e-9)
            && shifted_points(&got.profile, &reference.profile, d, 1e-9),
        "{case} (shift {d}):\n{got:?}\nthe part's front as the zero:\n{reference:?}"
    );
}

/// The whole turning of `got` is `reference`'s with its work zero `d`
/// further away from the chuck: its frame, and every work Z `d` less in
/// the toolpaths and the program, the checks and the simulation the same.
fn assert_shifted(reference: &Turning, got: &Turning, d: f64, case: &str) {
    let show =
        || format!("{case} (shift {d}):\n{got:?}\nthe part's front as the zero:\n{reference:?}");
    assert_frame_shifted(&reference.frame, &got.frame, d, case);
    assert_eq!(got.paths.len(), reference.paths.len(), "{}", show());
    for (g, r) in got.paths.iter().zip(&reference.paths) {
        assert!(shifted_points(g, r, d, 1e-6), "{}", show());
    }
    // The program: the same words, its Z words d less (to the written
    // thousandth).
    assert_eq!(got.program, reference.program, "{}", show());
    assert_eq!(got.program_z.len(), reference.program_z.len(), "{}", show());
    for (g, r) in got.program_z.iter().zip(&reference.program_z) {
        assert!(near(*g, r - d, 1.5e-3), "{g} for {r}: {}", show());
    }
    // The checks find the same.
    assert_eq!(got.findings, reference.findings, "{}", show());
    assert_eq!(got.gouges, 0, "{}", show());
    assert_eq!(got.rapid_cuts, 0, "{}", show());
    assert!(near(got.left, reference.left, 0.01), "{}", show());
}

/// Every one of `cases` (a work zero, its lathe values and its shift)
/// moves the setup's frame by its shift, and the first case of each shift
/// the whole turning with it: a work zero of a shift already generated,
/// posted and simulated differs only in how its frame is found.
fn assert_zeros(
    doc: &mut Document<MockKernel>,
    reference: &Turning,
    cases: &[(Value, Value, f64)],
) {
    let mut run = vec![0.0];
    for (origin, lathe_values, d) in cases {
        set_zero(doc, origin, lathe_values);
        let case = format!("{origin} {lathe_values}");
        if run.contains(d) {
            assert_frame_shifted(&reference.frame, &frame(doc, &case), *d, &case);
        } else {
            assert_shifted(reference, &turning(doc, &case), *d, &case);
            run.push(*d);
        }
    }
}

/// Every work zero on a bar: the stock corners and the front of the part
/// put Z 0 at the part's front; the front of the stock 1 mm in front of
/// it, the back of the part 10 mm behind it; Origin Z gives that place
/// its Z (a number or a value with its unit); a point or a plane across
/// the axis gives its own Z.
#[test]
fn every_lathe_work_zero_moves_the_whole_turning_with_it() {
    let plain = json!({"program_number": 2001});
    let mut doc = turned(plain.clone(), false);
    let reference = turning(&mut doc, "the default work zero");
    // The part's front at Z 0, 20 from the axis; the bar 22, 1 mm in
    // front of it and 5 behind the part's back.
    assert_eq!(reference.frame.origin_z, 10.0);
    assert_eq!(reference.frame.stock_face, 1.0);
    assert_eq!(reference.frame.stock_back, -15.0);
    assert_eq!(reference.frame.stock_radius, 22.0);
    assert_eq!(reference.frame.profile.first().unwrap()[1], 0.0);
    assert_eq!(reference.frame.profile.last().unwrap()[1], -10.0);

    let with_z = |z: Value| json!({"program_number": 2001, "origin_z": z});
    let cases = [
        (
            json!({"kind": "stock", "corner": "top_front_left"}),
            plain.clone(),
            0.0,
        ),
        (
            json!({"kind": "stock", "corner": "bottom_center"}),
            plain.clone(),
            0.0,
        ),
        (json!({"kind": "part_front"}), plain.clone(), 0.0),
        (json!({"kind": "stock_front"}), plain.clone(), 1.0),
        (json!({"kind": "part_back"}), plain.clone(), -10.0),
        // The place at Z 5: Z 0 5 mm behind the part's front.
        (json!({"kind": "part_front"}), with_z(json!(5)), -5.0),
        // The part's back at Z -10: Z 0 back at its front.
        (json!({"kind": "part_back"}), with_z(json!(-10)), 0.0),
        (json!({"kind": "part_back"}), with_z(json!("-10 mm")), 0.0),
        // The stock's front at Z -50: Z 0 50 mm in front of it.
        (json!({"kind": "stock_front"}), with_z(json!(-50)), 51.0),
        // A point 3 mm behind the part's front.
        (
            json!({"kind": "point", "at": {"point": [30, 15, 7]}}),
            plain.clone(),
            -3.0,
        ),
        // The plane the block stands on, across the axis: its back.
        (json!({"kind": "point", "at": "xy"}), plain.clone(), -10.0),
        // A plane across the axis facing the chuck, 6 mm behind the
        // front, at Z 2.
        (
            json!({"kind": "point", "at": {"origin": [0, 0, 4], "normal": [0, 0, -1]}}),
            with_z(json!(2)),
            -8.0,
        ),
    ];
    assert_zeros(&mut doc, &reference, &cases);

    // Origin Z is kept when it is given and left out when it is not.
    set_zero(&mut doc, &json!({"kind": "part_back"}), &with_z(json!(-10)));
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert_eq!(setups["setups"][0]["lathe"]["origin_z"], json!(-10.0));
    assert_eq!(
        setups["setups"][0]["wcs"]["origin"],
        json!({"kind": "part_back"})
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    // Another work zero or Origin Z makes the toolpaths out of date.
    set_zero(&mut doc, &json!({"kind": "part_back"}), &with_z(json!(-9)));
    assert!(
        states(&doc).iter().all(|s| s != "up_to_date"),
        "{:?}",
        states(&doc)
    );
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    set_zero(
        &mut doc,
        &json!({"kind": "stock_front"}),
        &with_z(json!(-9)),
    );
    assert!(
        states(&doc).iter().all(|s| s != "up_to_date"),
        "{:?}",
        states(&doc)
    );
    set_zero(&mut doc, &json!({"kind": "part_front"}), &plain);
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert!(setups["setups"][0]["lathe"].get("origin_z").is_none());
}

/// A stock body keeps its own size and moves with the work zero: the
/// 20 mm high block stands 10 mm in front of the part's front and ends at
/// its back.
#[test]
fn a_stock_body_moves_with_the_lathe_work_zero() {
    let plain = json!({"program_number": 2001});
    let mut doc = turned(plain.clone(), true);
    let reference = turning(&mut doc, "the default work zero");
    assert_eq!(reference.frame.stock_face, 10.0);
    assert_eq!(reference.frame.stock_back, -10.0);
    assert_eq!(reference.frame.stock_radius, 30.0);
    let cases = [
        (json!({"kind": "part_front"}), plain.clone(), 0.0),
        (json!({"kind": "stock_front"}), plain.clone(), 10.0),
        (json!({"kind": "part_back"}), plain.clone(), -10.0),
        (
            json!({"kind": "stock_front"}),
            json!({"program_number": 2001, "origin_z": 3}),
            7.0,
        ),
        (json!({"kind": "point", "at": "xy"}), plain.clone(), -10.0),
    ];
    assert_zeros(&mut doc, &reference, &cases);
}

/// The spun target (mitcad#2629) keeps the block's corners, 25 mm from
/// the axis, and moves with the work zero like the section does.
#[test]
fn the_spun_target_moves_with_the_lathe_work_zero() {
    let spun = json!({"program_number": 2001, "spun_target": true});
    let mut doc = turned(spun.clone(), false);
    let reference = turning(&mut doc, "the default work zero");
    let corner = 20.0_f64.hypot(15.0);
    let reach = reference
        .frame
        .profile
        .iter()
        .map(|p| p[0])
        .fold(0.0, f64::max);
    assert!(reach >= corner && reach < corner + 0.01, "{reference:?}");
    let cases = [
        (json!({"kind": "stock_front"}), spun.clone(), 1.0),
        (json!({"kind": "part_back"}), spun.clone(), -10.0),
        (
            json!({"kind": "part_front"}),
            json!({"program_number": 2001, "spun_target": true, "origin_z": 5}),
            -5.0,
        ),
    ];
    assert_zeros(&mut doc, &reference, &cases);
}

/// A slanted plane is refused in the setup's work, in words; the setup
/// keeps it, so another pick puts it right.
#[test]
fn a_slanted_plane_is_not_a_lathe_work_zero() {
    let plain = json!({"program_number": 2001});
    let mut doc = turned(plain.clone(), false);
    set_zero(
        &mut doc,
        &json!({"kind": "point", "at": {"origin": [0, 0, 4], "normal": [1, 0, 1]}}),
        &plain,
    );
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert_eq!(
        setups["setups"][0]["work"]["error"],
        json!("The face picked as the work zero must be flat across the spindle axis."),
        "{}",
        setups["setups"][0]["work"]
    );
    set_zero(&mut doc, &json!({"kind": "point", "at": "xy"}), &plain);
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert!(setups["setups"][0]["work"]["turning"].is_object());
}

/// On a mill the lathe's own work zeros and a face or plane as the work
/// zero are refused in words; its stock corners and points work as
/// before, and a lathe value is left alone.
#[test]
fn a_mill_refuses_the_lathe_work_zeros_in_words() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {"name": "Router", "controller": "grbl",
                            "travel": {"min": [0, 0, -100], "max": [500, 500, 0]},
                            "spindle": {"min_rpm": 8000, "max_rpm": 24000,
                                        "nose_diameter": 50, "nose_length": 80},
                            "max_feed": 5000, "rapid_feed": 6000},
                "tools": {"tools": [{"number": 1, "shape": {"kind": "flat"}, "diameter": 6,
                                     "flute_length": 18, "length": 25}]}}},
        ]),
    );
    let lathe_zero = "The front or back of the part and the front of the stock are \
                      work zeros of a lathe: pick a stock point or a point.";
    let face_zero = "A flat face or a plane is a work zero of a lathe: on a mill \
                     pick a vertex, a point or a circular edge's center.";
    for kind in ["part_front", "stock_front", "part_back"] {
        let why = refused(
            &mut doc,
            json!({"cmd": "cam_setup_add", "setup": {"wcs": {"origin": {"kind": kind}}}}),
        );
        assert!(why.contains(lathe_zero), "{kind}: {why}");
    }
    let why = refused(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"wcs": {"origin": {"kind": "point", "at": "xy"}}}}),
    );
    assert!(why.contains(face_zero), "{why}");

    // The stock's top front left corner: the block's box 1 mm higher.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {
            "stock": {"kind": "around_bodies", "side": 0, "top": 1, "bottom": 0}}}),
    );
    let work = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_setups"}))["setups"][0]["work"].clone()
    };
    assert_eq!(
        work(&doc)["origin"],
        json!([0.0, 0.0, 11.0]),
        "{}",
        work(&doc)
    );
    // An Origin Z of a lathe does nothing on a mill.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"lathe": {"origin_z": 5}}}),
    );
    assert_eq!(
        work(&doc)["origin"],
        json!([0.0, 0.0, 11.0]),
        "{}",
        work(&doc)
    );
    // A point picked: the work zero there.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "wcs": {"origin": {"kind": "point", "at": {"point": [10, 5, 10]}}}}}),
    );
    assert_eq!(
        work(&doc)["origin"],
        json!([10.0, 5.0, 10.0]),
        "{}",
        work(&doc)
    );
    // Editing to a lathe's work zero is refused and changes nothing.
    let why = refused(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "wcs": {"origin": {"kind": "stock_front"}}}}),
    );
    assert!(why.contains(lathe_zero), "{why}");
    assert_eq!(
        work(&doc)["origin"],
        json!([10.0, 5.0, 10.0]),
        "{}",
        work(&doc)
    );
}
