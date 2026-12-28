// SPDX-License-Identifier: MIT
//! Hole selection, finding the holes (H1a, `cam_holes`): a 60 × 40 × 10
//! plate with two Ø5 through holes, a Ø10 counterbore 3 deep over a Ø6
//! through hole, a Ø8 hole 6 deep with a drill point, a half Ø4 hole at
//! the edge, a Ø3 cross hole along X and a Ø12 boss 5 high on top. The
//! setup's work zero is on the stock's top (the boss's), so the plate's
//! top is at Z -5.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

use super::{command, query, router, states};

// Hole Selection on Drill (H1b).
#[path = "holes_h1b_tests.rs"]
mod holes_h1b_tests;
// The thread data of the holes found (H1c).
#[path = "holes_h1c_tests.rs"]
mod holes_h1c_tests;
// Holes tapped with a cosmetic taper pipe thread (mitcad#7229).
#[path = "taper_holes_7229_tests.rs"]
mod taper_holes_7229_tests;
// Holes whose modelled thread runs along a part of their wall
// (mitcad#7239).
#[path = "modelled_thread_part_7239_tests.rs"]
mod modelled_thread_part_7239_tests;
// Holes whose thread took all or a part of their wall: cosmetic tapering
// ones, copies, later cuts over them (mitcad#7246).
#[path = "threaded_bores_7246_tests.rs"]
mod threaded_bores_7246_tests;
// Holes with a Thread feature, and threaded holes in smaller copies and in
// moved and derived bodies (mitcad#7247).
#[path = "threaded_walls_7247_tests.rs"]
mod threaded_walls_7247_tests;
// Threaded holes in a body scaled after the thread (mitcad#7248).
#[path = "scaled_threaded_bores_7248_tests.rs"]
mod scaled_threaded_bores_7248_tests;
// Threaded holes in bodies joined to others after the thread (mitcad#7251).
#[path = "joined_threaded_bores_7251_tests.rs"]
mod joined_threaded_bores_7251_tests;

// The setup sheet (idea A9).
#[path = "setup_sheet_a9_tests.rs"]
mod setup_sheet_a9_tests;
// Its unit, its parts and the design's version (mitcad#7224).
#[path = "setup_sheet_7224_tests.rs"]
mod setup_sheet_7224_tests;

// Make Hole Operations with the holes' top under the stock top
// (mitcad#5406).
#[path = "holes_plan_stock_top_5406_tests.rs"]
mod holes_plan_stock_top_5406_tests;
// CAM templates (idea C1).
#[path = "templates_c1_tests.rs"]
mod templates_c1_tests;

// Helical Bore: its holes, their bottoms and Make Hole Operations
// (mitcad#6014).
#[path = "helical_bore_6014_tests.rs"]
mod helical_bore_6014_tests;

// What the operations before a drilling leave, each worked out once
// (mitcad#6477).
#[path = "earlier_operations_6477_tests.rs"]
mod earlier_operations_6477_tests;

// The tap drill of every thread from the thread table (mitcad#7220).
#[path = "tap_drill_7220_tests.rs"]
mod tap_drill_7220_tests;

// The same for a tapping on a lathe's axis (mitcad#7230).
#[path = "lathe_tap_drill_7230_tests.rs"]
mod lathe_tap_drill_7230_tests;

// Make Hole Operations of holes whose modelled thread took their wall
// (mitcad#7234).
#[path = "modelled_thread_holes_7234_tests.rs"]
mod modelled_thread_holes_7234_tests;

/// A cylindrical face of the plate: its axis from `low` along `direction`.
#[allow(clippy::too_many_arguments)]
fn wall(
    kernel: &MockKernel,
    face: &str,
    low: [f64; 3],
    direction: [f64; 3],
    diameter: f64,
    length: f64,
    internal: bool,
    share: f64,
) {
    let radius = diameter / 2.0;
    // A Hole feature's wall runs from the hole's start, the plate's top, into
    // the material, as the kernel has it: its thread is measured from there.
    let (low, direction) = if internal && face.contains(":hole") && direction[2] > 0.0 {
        (
            std::array::from_fn(|i| low[i] + length * direction[i]),
            direction.map(|d| -d),
        )
    } else {
        (low, direction)
    };
    kernel.face_cylinders.borrow_mut().insert(
        face.into(),
        Cylinder {
            axis: Axis {
                origin: low,
                direction,
            },
            radius,
            length,
            internal,
        },
    );
    kernel
        .face_areas
        .borrow_mut()
        .insert(face.into(), std::f64::consts::TAU * radius * length * share);
    kernel.surfaces.borrow_mut().insert(
        face.into(),
        SurfaceGeometry::Cylinder {
            origin: low,
            axis: direction,
            radius,
        },
    );
}

fn plate_kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.cuts_keep_bounds.set(true);
    let up = [0.0, 0.0, 1.0];
    // F2, F3: Ø5 through at (10, 10) and (50, 10).
    wall(
        &kernel,
        "F2:side0",
        [10.0, 10.0, 0.0],
        up,
        5.0,
        10.0,
        true,
        1.0,
    );
    wall(
        &kernel,
        "F3:side0",
        [50.0, 10.0, 0.0],
        up,
        5.0,
        10.0,
        true,
        1.0,
    );
    // F4 over F5: a Ø10 counterbore 3 deep over a Ø6 through hole at
    // (30, 30), the hole's axis pointing down.
    wall(
        &kernel,
        "F4:side0",
        [30.0, 30.0, 7.0],
        up,
        10.0,
        3.0,
        true,
        1.0,
    );
    wall(
        &kernel,
        "F5:side0",
        [30.0, 30.0, 7.0],
        [0.0, 0.0, -1.0],
        6.0,
        7.0,
        true,
        1.0,
    );
    // F6: Ø8, 6 deep at (45, 30), a 118° point under it.
    wall(
        &kernel,
        "F6:side0",
        [45.0, 30.0, 4.0],
        up,
        8.0,
        6.0,
        true,
        1.0,
    );
    kernel.surfaces.borrow_mut().insert(
        "F6:bottom".into(),
        SurfaceGeometry::Cone {
            origin: [45.0, 30.0, 4.0],
            axis: up,
            radius: 4.0,
            half_angle: 59f64.to_radians(),
        },
    );
    // F7: half a Ø4 hole through at the edge (10, 0).
    wall(
        &kernel,
        "F7:side0",
        [10.0, 0.0, 0.0],
        up,
        4.0,
        10.0,
        true,
        0.5,
    );
    // F8: Ø3 along X at (0, 20, 5): not along the setup's Z.
    wall(
        &kernel,
        "F8:side0",
        [0.0, 20.0, 5.0],
        [1.0, 0.0, 0.0],
        3.0,
        60.0,
        true,
        1.0,
    );
    // F9: a Ø12 boss 5 high on top at (15, 28).
    wall(
        &kernel,
        "F9:side0",
        [15.0, 28.0, 10.0],
        up,
        12.0,
        5.0,
        false,
        1.0,
    );
    kernel
}

fn cut(center: [f64; 2], z: f64, diameter: f64, height: f64, operation: &str) -> Value {
    json!({"cmd": "add_feature", "def": {"type": "cylinder",
        "plane": {"origin": [0, 0, z], "normal": [0, 0, 1]}, "center": center,
        "diameter": diameter, "height": height, "operation": operation}})
}

fn plate() -> Document<MockKernel> {
    plate_with(true)
}

fn plate_with(boss: bool) -> Document<MockKernel> {
    let mut doc = Document::new(plate_kernel());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 60, "width": 40, "height": 10, "operation": "new_body"}},
            cut([10.0, 10.0], 0.0, 5.0, 10.0, "cut"),
            cut([50.0, 10.0], 0.0, 5.0, 10.0, "cut"),
            cut([30.0, 30.0], 7.0, 10.0, 3.0, "cut"),
            cut([30.0, 30.0], 0.0, 6.0, 7.0, "cut"),
            cut([45.0, 30.0], 4.0, 8.0, 6.0, "cut"),
            cut([10.0, 0.0], 0.0, 4.0, 10.0, "cut"),
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [58, 18],
             "length": 4, "width": 4, "height": 4, "operation": "cut"}},
        ]),
    );
    if boss {
        command(&mut doc, cut([15.0, 28.0], 10.0, 12.0, 5.0, "join"));
    }
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {}},
        ]),
    );
    doc
}

fn holes(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_holes", "setup": 1}))
}

/// One line a hole: faces, centre, diameter, top, bottom, end, partial,
/// countersink and steps.
fn lines(answer: &Value) -> Vec<String> {
    answer["holes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|h| {
            let steps: Vec<String> = h["steps"]
                .as_array()
                .unwrap()
                .iter()
                .map(|s| format!("{}:{}..{}", s["diameter"], s["top"], s["bottom"]))
                .collect();
            format!(
                "{} {} {} at {},{} d{} {}..{} {} {}{}open:{} [{}]",
                h["id"],
                h["kind"].as_str().unwrap(),
                h["faces"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|f| f.as_str().unwrap())
                    .collect::<Vec<_>>()
                    .join("+"),
                h["center"][0],
                h["center"][1],
                h["diameter"],
                h["top"],
                h["bottom"],
                h["end"].as_str().unwrap_or("-"),
                if h["partial"] == json!(true) {
                    "partial "
                } else {
                    ""
                },
                if h["countersink"] == json!(true) {
                    "countersink "
                } else {
                    ""
                },
                h["open"],
                steps.join(" "),
            )
        })
        .collect()
}

fn groups(answer: &Value) -> Vec<(String, f64, usize, Vec<u64>)> {
    answer["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| {
            (
                g["kind"].as_str().unwrap().to_owned(),
                g["diameter"].as_f64().unwrap(),
                g["count"].as_u64().unwrap() as usize,
                g["holes"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|i| i.as_u64().unwrap())
                    .collect(),
            )
        })
        .collect()
}

#[test]
fn holes_along_z_with_their_steps_ends_and_groups() {
    let answer = holes(&plate());
    assert_eq!(
        lines(&answer),
        [
            "0 hole F7:side0 at 10.0,0.0 d4.0 -5.0..-15.0 through partial open:null [4.0:-5.0..-15.0]",
            "1 hole F2:side0 at 10.0,10.0 d5.0 -5.0..-15.0 through open:null [5.0:-5.0..-15.0]",
            "2 hole F3:side0 at 50.0,10.0 d5.0 -5.0..-15.0 through open:null [5.0:-5.0..-15.0]",
            "3 hole F4:side0+F5:side0 at 30.0,30.0 d6.0 -5.0..-15.0 through open:null \
             [10.0:-5.0..-8.0 6.0:-8.0..-15.0]",
            "4 hole F6:side0 at 45.0,30.0 d8.0 -5.0..-11.0 drill_point open:null [8.0:-5.0..-11.0]",
            "5 boss F9:side0 at 15.0,28.0 d12.0 0.0..-5.0 - open:true [12.0:0.0..-5.0]",
        ],
        "the cross hole along X is left out; without the point test a hole \
         under the boss's top is not known to be open: {answer:#}"
    );
    assert_eq!(answer["holes"][4]["depth"], json!(6.0));
    assert_eq!(
        groups(&answer),
        [
            ("hole".to_owned(), 4.0, 1, vec![0]),
            ("hole".to_owned(), 5.0, 2, vec![1, 2]),
            ("hole".to_owned(), 6.0, 1, vec![3]),
            ("hole".to_owned(), 8.0, 1, vec![4]),
            ("boss".to_owned(), 12.0, 1, vec![5]),
        ]
    );
    assert_eq!(answer["groups"][2]["steps"], json!(2));
}

/// Without the drill point the Ø8 hole has a floor; with the kernel's
/// point test the material under each hole decides, not the body's lowest
/// point.
#[test]
fn a_floor_or_a_break_out_under_the_hole() {
    let doc = plate();
    doc.kernel().surfaces.borrow_mut().remove("F6:bottom");
    let ends = |doc: &Document<MockKernel>| -> Vec<String> {
        holes(doc)["holes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|h| h["end"].as_str().unwrap_or("-").to_owned())
            .collect()
    };
    let expected = ["through", "through", "through", "through", "flat", "-"];
    assert_eq!(ends(&doc), expected);
    doc.kernel().copies_by_bounds.set(true);
    assert_eq!(ends(&doc), expected);
}

/// A setup from below (the kernel testing points) sees the counterbore
/// under its hole: the Ø6 step first, the hole still Ø6, through and open;
/// the Ø8 hole drilled from the other side is under material.
#[test]
fn a_flipped_setup_sees_the_holes_from_below() {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"machine": "router", "wcs": {"flip_z": true}}}),
    );
    let answer = query(&doc, json!({"query": "cam_holes", "setup": 2}));
    let lines = lines(&answer);
    let counterbore = lines
        .iter()
        .find(|l| l.contains("F4:side0"))
        .unwrap_or_else(|| panic!("{answer:#}"));
    assert!(
        counterbore.contains("F5:side0+F4:side0")
            && counterbore
                .contains(" d6.0 0.0..-10.0 through open:true [6.0:0.0..-7.0 10.0:-7.0..-10.0]"),
        "{counterbore}"
    );
    assert_eq!(lines.len(), 5, "{answer:#}");
    for line in &lines {
        let blind = line.contains(" F6:side0 ");
        assert!(line.contains(" through "), "{line}");
        assert_eq!(line.contains("open:false"), blind, "{line}");
        assert_eq!(line.contains("open:true"), !blind, "{line}");
    }
}

#[test]
fn a_lathe_setup_or_an_unknown_one_is_refused() {
    let mut doc = plate();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": {"id": "lathe", "machine": {
                "name": "Lathe", "controller": "fanuc_turning",
                "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                "max_feed": 5000, "rapid_feed": 20000,
                "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}}}},
            {"cmd": "cam_setup_add", "setup": {"machine": "lathe"}},
        ]),
    );
    let refused = |setup: u32| {
        doc.query(&json!({"query": "cam_holes", "setup": setup}).to_string())
            .expect_err("refused")
            .to_string()
    };
    assert!(
        refused(2).contains("a lathe setup drills on its axis"),
        "{}",
        refused(2)
    );
    assert!(!refused(9).is_empty());
}

/// A wall in two pieces (as some files split a cylinder) is one hole,
/// whole, its top the higher piece's: open over it.
#[test]
fn the_pieces_of_a_split_wall_are_one_hole() {
    let mut doc = plate_with(false);
    let kernel = doc.kernel();
    kernel.copies_by_bounds.set(true);
    let up = [0.0, 0.0, 1.0];
    // Ø7 at (20, 20): 0 to 6 and 4 to 10, together a whole turn.
    wall(
        kernel,
        "F9:side0",
        [20.0, 20.0, 0.0],
        up,
        7.0,
        6.0,
        true,
        5.0 / 6.0,
    );
    wall(
        kernel,
        "F10:side0",
        [20.0, 20.0, 4.0],
        up,
        7.0,
        6.0,
        true,
        5.0 / 6.0,
    );
    command(&mut doc, cut([20.0, 20.0], 0.0, 7.0, 6.0, "cut"));
    command(&mut doc, cut([20.0, 20.0], 4.0, 7.0, 6.0, "cut"));
    let lines = lines(&holes(&doc));
    let hole: Vec<&String> = lines.iter().filter(|l| l.contains("d7.0")).collect();
    assert_eq!(
        hole,
        [
            "4 hole F9:side0+F10:side0 at 20.0,20.0 d7.0 0.0..-10.0 through open:true [7.0:0.0..-10.0]"
        ],
        "{lines:#?}"
    );
}

/// A component placed twice: a hole in each placement, with its
/// occurrence, the two alike.
#[test]
fn a_component_placed_twice_has_a_hole_in_each_placement() {
    let (mut doc, first, second) = super::plates();
    wall(
        doc.kernel(),
        "F2:side(c1[c4,c2])",
        [10.0, 10.0, 0.0],
        [0.0, 0.0, 1.0],
        4.0,
        10.0,
        true,
        1.0,
    );
    command(&mut doc, json!({"cmd": "cam_setup_add", "setup": {}}));
    let answer = holes(&doc);
    let found = answer["holes"].as_array().unwrap();
    assert_eq!(found.len(), 2, "{answer:#}");
    let at = |h: &Value| {
        [
            h["center"][0].as_f64().unwrap(),
            h["center"][1].as_f64().unwrap(),
        ]
    };
    // By Y: the second placement is 5 lower.
    assert_eq!(found[0]["occurrence"], json!(second));
    assert_eq!(found[1]["occurrence"], json!(first));
    let (b, a) = (at(&found[0]), at(&found[1]));
    assert_eq!([b[0] - a[0], b[1] - a[1]], [95.0, -5.0], "{answer:#}");
    assert_eq!(found[0]["faces"], json!(["F2:side(c1[c4,c2])"]));
    assert_eq!(answer["groups"][0]["holes"], json!([0, 1]), "{answer:#}");
}
