// SPDX-License-Identifier: MIT
//! Frame plates (mitcad#7286) with the mock kernel, on tubes 40 x 40 x 3
//! along sketch lines (`steel.rs`): a base plate placed, edited, removed,
//! undone and redone; it follows its member when that gets longer, turns and
//! gets larger; level on a leaning member; an end plate bolted through a
//! column's wall and two of them end to end; splice plates on one side and
//! both; a gusset and two of them; the rows of the Cut List and the parts
//! list; the refusals and warnings in words.

use std::f64::consts::{FRAC_PI_4, PI};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::testing::MockKernel;
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::steel::*;
use mitcad_model_tests_support::test_library::*;

fn plate(doc: &mut Document<MockKernel>, fields: Value) -> Result<Value, String> {
    run(doc, "build_frame_plate", fields)
}

/// A base plate's fields: 10 mm thick, 40 mm past the section, four holes
/// for M12 20 mm from the edges.
fn base(member: &Value, end: &str) -> Value {
    json!({"kind": "base", "at": [{"component": member, "end": end}], "thickness": 10,
           "overhang": [40], "holes": 4, "bolt": "M12", "edge_distance": 20})
}

fn plates(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "build_frame_plates"}))["plates"]
        .as_array()
        .unwrap()
        .clone()
}

/// What placing plates would refuse, in words.
fn problem(doc: &Document<MockKernel>, input: &Value) -> String {
    let answer = query(doc, json!({"query": "build_frame_plates", "input": input}));
    answer["problems"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("no problem: {answer}"))
        .to_owned()
}

/// A plate's two faces' middles in the design: at its z = 0 and its
/// thickness.
fn faces(doc: &Document<MockKernel>, plate: &Value, thickness: f64) -> (P3, P3) {
    (
        seen(doc, plate, [0.0; 3]),
        seen(doc, plate, [0.0, 0.0, thickness]),
    )
}

/// The overhang that makes a plate on a member's end `by` taller both ways
/// along `way`, a direction of the design.
fn taller(doc: &Document<MockKernel>, member: &Value, way: P3, by: f64) -> Value {
    let path = doc.placed_in_host(uid(member)).unwrap();
    let place = doc.path_transform(&path);
    let x = place.apply_vector([1.0, 0.0, 0.0]);
    let along = (0..3).map(|i| x[i] * way[i]).sum::<f64>().abs();
    if along > 0.5 {
        json!([by, by, 0, 0])
    } else {
        json!([0, 0, by, by])
    }
}

/// The M5 screws and washers of the test library.
fn hardware() -> Value {
    json!({"screw": "iso4762", "size": "M5", "washer": true, "nut": false,
           "library": LIBRARY, "url": URL, "rev": "v1.0.0",
           "washer_part": part("washer6-seat")})
}

#[test]
fn a_base_plate_is_placed_changed_removed_undone_and_redone() {
    let mut doc = steel();
    let m = frame3d(
        &mut doc,
        &[
            ([0.0; 3], [0.0, 0.0, 1000.0]),
            ([600.0, 0.0, 0.0], [600.0, 0.0, 1000.0]),
        ],
    );
    let adds = row(&doc, &m[0])["adds"].clone();
    let mut fields = base(&m[0], "a");
    fields["at"] = json!([{"component": m[0], "end": "a"}, {"component": m[1], "end": "a"}]);
    let answer = plate(&mut doc, fields).unwrap();
    assert_eq!(answer["count"], 2, "{answer}");
    assert!(answer.get("warnings").is_none(), "{answer}");
    assert_eq!(doc.undo_label(), Some("Base Plate x2"));
    let made = &answer["plates"][0];
    assert_eq!(made["kind"], "base", "{made}");
    assert_eq!(made["member"], m[0], "{made}");
    assert_eq!(made["new"], true, "{made}");
    let member_name = doc.assembly().name(uid(&m[0]));
    assert_eq!(made["name"], format!("{member_name} Base Plate"), "{made}");
    assert_eq!(made["designation"], "Plate 120 x 120 x 10", "{made}");
    // Under the post's end: from z = 0 down to -10.
    let first = made["component"].clone();
    let (top, bottom) = faces(&doc, &first, 10.0);
    assert!(close(top, [0.0; 3]), "{top:?}");
    assert!(close(bottom, [0.0, 0.0, -10.0]), "{bottom:?}");
    // The Cut List: both plates in one row, with their holes and the
    // members' steel (7850 kg/m3).
    let list = cut_list(&doc)["plates"].clone();
    assert_eq!(list.as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list[0]["quantity"], 2, "{list}");
    assert_eq!(list[0]["designation"], "Plate 120 x 120 x 10");
    assert_eq!(list[0]["holes"], "4 x 13.5 mm", "{list}");
    let area = 120.0 * 120.0 - 4.0 * PI * 6.75 * 6.75;
    assert!((number(&list[0]["area"]) - area).abs() < 1e-6, "{list}");
    assert!(
        (number(&list[0]["mass"]) - 7850.0 * area * 10.0 / 1e9).abs() < 1e-9,
        "{list}"
    );
    // The members keep their lengths, and the parts list names the plate.
    assert!(near(number(&cut_row(&doc, &m[0])["length"]), 1000.0));
    let listed = doc
        .parts_list()
        .into_iter()
        .find(|r| r.component == uid(&first))
        .unwrap();
    assert_eq!(listed.designation, "Plate 120 x 120 x 10");
    assert_eq!(row(&doc, &m[0])["frame_plates"]["a"], first);
    // Undone and redone.
    assert!(doc.undo().is_some());
    assert!(plates(&doc).is_empty());
    assert!(doc.redo().is_some());
    all_ok(&doc);
    assert_eq!(plates(&doc).len(), 2);
    // Its place picked again changes it, and so does the plate itself.
    let mut fields = base(&m[0], "a");
    fields["thickness"] = json!("12 mm");
    fields["corner"] = json!("round");
    fields["corner_size"] = json!(10);
    let again = plate(&mut doc, fields.clone()).unwrap();
    assert_eq!(again["plates"][0]["component"], first, "{again}");
    assert_eq!(again["plates"][0]["new"], false, "{again}");
    fields["at"] = json!([{"component": first}]);
    fields["width"] = json!(200);
    let again = plate(&mut doc, fields).unwrap();
    assert_eq!(again["plates"][0]["component"], first, "{again}");
    assert_eq!(
        again["plates"][0]["designation"], "Plate 200 x 120 x 12",
        "{again}"
    );
    assert_eq!(plates(&doc).len(), 2);
    let shown = plates(&doc)
        .into_iter()
        .find(|p| p["component"] == first)
        .unwrap();
    assert_eq!(shown["fields"]["corner"], "round", "{shown}");
    assert_eq!(shown["fields"]["bolt"], "M12", "{shown}");
    // Removed alone, then with its member.
    run(&mut doc, "build_remove", json!({"component": first})).unwrap();
    assert_eq!(plates(&doc).len(), 1);
    assert_eq!(row(&doc, &m[0])["adds"], adds);
    run(&mut doc, "build_remove", json!({"component": m[1]})).unwrap();
    assert!(plates(&doc).is_empty());
}

#[test]
fn a_plate_follows_a_longer_a_turned_and_a_larger_member() {
    let mut doc = steel();
    let lines = |x: f64, y: f64| [([0.0, 0.0], [x, y]), ([-500.0, -500.0], [-500.0, -900.0])];
    let (sketch, m) = flat_frame(&mut doc, &lines(1000.0, 0.0));
    let answer = plate(&mut doc, base(&m[0], "b")).unwrap();
    let c = answer["plates"][0]["component"].clone();
    let (near_face, far_face) = faces(&doc, &c, 10.0);
    assert!(close(near_face, [1000.0, 0.0, 0.0]), "{near_face:?}");
    assert!(close(far_face, [1010.0, 0.0, 0.0]), "{far_face:?}");
    // Longer.
    move_lines(&mut doc, &sketch, &lines(1500.0, 0.0));
    let (near_face, _) = faces(&doc, &c, 10.0);
    assert!(close(near_face, [1500.0, 0.0, 0.0]), "{near_face:?}");
    // Turned.
    move_lines(&mut doc, &sketch, &lines(0.0, 1500.0));
    let (near_face, far_face) = faces(&doc, &c, 10.0);
    assert!(close(near_face, [0.0, 1500.0, 0.0]), "{near_face:?}");
    assert!(close(far_face, [0.0, 1510.0, 0.0]), "{far_face:?}");
    // Larger: 98 x 98, its plate 40 past it still.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": m[0], "set": true, "part": part("post98")}),
    )
    .unwrap_or_else(|e| panic!("size: {e}"));
    all_ok(&doc);
    assert_eq!(plates(&doc)[0]["designation"], "Plate 178 x 178 x 10");
}

#[test]
fn an_inward_base_plate_takes_the_place_of_the_members_last_thickness() {
    let mut doc = steel();
    let m = frame3d(&mut doc, &[([0.0; 3], [0.0, 0.0, 1000.0])]);
    let mut fields = base(&m[0], "a");
    fields["direction"] = json!("inward");
    let answer = plate(&mut doc, fields.clone()).unwrap();
    let c = answer["plates"][0]["component"].clone();
    assert!(near(number(&cut_row(&doc, &m[0])["length"]), 990.0));
    assert!(near(number(&row(&doc, &m[0])["cut_back"]["a"]), 10.0));
    // One value: a thicker plate, a shorter member.
    fields["thickness"] = json!(15);
    plate(&mut doc, fields).unwrap();
    assert!(near(number(&cut_row(&doc, &m[0])["length"]), 985.0));
    run(&mut doc, "build_remove", json!({"component": c})).unwrap();
    assert!(near(number(&cut_row(&doc, &m[0])["length"]), 1000.0));
}

#[test]
fn a_level_base_plate_lies_flat_under_a_leaning_member() {
    let mut doc = steel();
    let m = frame3d(&mut doc, &[([0.0; 3], [1000.0, 0.0, 1000.0])]);
    let mut fields = base(&m[0], "a");
    fields["level"] = json!("up");
    fields["overhang"] = json!([20]);
    fields["holes"] = json!(0);
    let answer = plate(&mut doc, fields).unwrap();
    let c = answer["plates"][0]["component"].clone();
    // Square to the up direction though the member leans 45 degrees.
    let (top, bottom) = faces(&doc, &c, 10.0);
    assert!(
        close([0, 1, 2].map(|i| top[i] - bottom[i]), [0.0, 0.0, 10.0]),
        "{top:?} {bottom:?}"
    );
    // As wide as the cut through the tube, 40 / cos 45, and 20 past it.
    let plate = &plates(&doc)[0];
    let mut size = [number(&plate["size"][0]), number(&plate["size"][1])];
    size.sort_by(f64::total_cmp);
    assert!(near(size[0], 80.0), "{plate}");
    assert!(near(size[1], 40.0 * 2.0_f64.sqrt() + 40.0), "{plate}");
    // The member is cut to it; the Cut List gives the longest side to saw
    // and the angle.
    assert_eq!(count(&doc, |f| matches!(f, FeatureDef::PlateCut(_))), 1);
    let listed = cut_row(&doc, &m[0]);
    assert!(
        near(number(&listed["length"]), 1000.0 * 2.0_f64.sqrt()),
        "{listed}"
    );
    assert!(near(number(&listed["level"]["a"]), FRAC_PI_4), "{listed}");
    // Removed: the end square again.
    run(&mut doc, "build_remove", json!({"component": c})).unwrap();
    assert_eq!(count(&doc, |f| matches!(f, FeatureDef::PlateCut(_))), 0);
    assert!(cut_row(&doc, &m[0]).get("level").is_none());
}

#[test]
fn an_end_plate_is_bolted_through_the_wall_of_the_column() {
    let mut doc = steel();
    // A column along Y and a rail from its side at x = 20.
    let (_, m) = flat_frame(
        &mut doc,
        &[([0.0, -500.0], [0.0, 500.0]), ([20.0, 0.0], [620.0, 0.0])],
    );
    let fields = json!({"kind": "end", "at": [{"component": m[1]}], "thickness": 8,
                        "overhang": taller(&doc, &m[1], [0.0, 1.0, 0.0], 40.0),
                        "holes": 4, "bolt": "M5", "edge_distance": 15, "bolts": hardware()});
    let shown = query(
        &doc,
        json!({"query": "build_frame_plates", "input": fields}),
    );
    assert_eq!(shown["preview"][0]["end"], "a", "{shown}");
    assert_eq!(shown["preview"][0]["other"], m[0], "{shown}");
    // 8 of plate, 3 of wall and the washer's 1.5: the next length is 16.
    assert_eq!(
        shown["preview"][0]["bolts"],
        json!({"size": "M5", "length": 16.0}),
        "{shown}"
    );
    let answer = plate(&mut doc, fields.clone()).unwrap();
    assert_eq!(answer["count"], 1, "{answer}");
    assert!(answer.get("warnings").is_none(), "{answer}");
    // A screw and a washer in each hole.
    assert_eq!(answer["bolts"].as_array().unwrap().len(), 8, "{answer}");
    let c = answer["plates"][0]["component"].clone();
    let (x0, x1) = (
        seen(&doc, &c, [0.0; 3])[0],
        seen(&doc, &c, [0.0, 0.0, 8.0])[0],
    );
    assert!(
        near(x0.min(x1), 20.0) && near(x0.max(x1), 28.0),
        "{x0} {x1}"
    );
    // The rail is shorter by the plate, the column has the four holes.
    assert!(near(number(&cut_row(&doc, &m[1])["length"]), 592.0));
    assert_eq!(count(&doc, |f| matches!(f, FeatureDef::PlateCut(_))), 1);
    let column = cut_row(&doc, &m[0]);
    let holes = column["machining"].as_array().unwrap();
    assert_eq!(holes.len(), 4, "{column}");
    assert!(
        holes.iter().all(|h| near(number(&h["diameter"]), 5.5)),
        "{column}"
    );
    // Changed without bolts: they go, the holes stay.
    let components = doc.assembly().components.len();
    let mut plain = fields;
    plain.as_object_mut().unwrap().remove("bolts");
    let again = plate(&mut doc, plain).unwrap();
    assert_eq!(again["plates"][0]["component"], c, "{again}");
    assert_eq!(again["bolts"], json!([]), "{again}");
    assert_eq!(doc.assembly().components.len(), components - 8);
    assert_eq!(count(&doc, |f| matches!(f, FeatureDef::PlateCut(_))), 1);
    // Removed: the rail has its length back, the column no holes.
    run(&mut doc, "build_remove", json!({"component": c})).unwrap();
    assert!(near(number(&cut_row(&doc, &m[1])["length"]), 600.0));
    assert_eq!(count(&doc, |f| matches!(f, FeatureDef::PlateCut(_))), 0);
}

#[test]
fn a_bolted_end_plate_reads_its_members_where_the_lines_put_them() {
    let mut doc = steel();
    // The rail at `y` along the column, which ends at y = 500.
    let lines = |y: f64| [([0.0, -500.0], [0.0, 500.0]), ([20.0, y], [620.0, y])];
    let (sketch, m) = flat_frame(&mut doc, &lines(0.0));
    let fields = json!({"kind": "end", "at": [{"component": m[1]}], "thickness": 8,
                        "overhang": taller(&doc, &m[1], [0.0, 1.0, 0.0], 40.0),
                        "holes": 4, "bolt": "M5", "edge_distance": 15});
    plate(&mut doc, fields).unwrap();
    let warned = |doc: &Document<MockKernel>| -> Vec<String> {
        doc.features()
            .filter(|f| matches!(f.def, FeatureDef::PlateCut(_)))
            .flat_map(|f| doc.warnings(f.uid).to_vec())
            .collect()
    };
    let none: [&str; 0] = [];
    assert_eq!(warned(&doc), none);
    // Past the column's end: nothing for the bolts to go through.
    move_lines(&mut doc, &sketch, &lines(700.0));
    let said = warned(&doc);
    assert!(
        said.iter().any(|w| w.contains("does not reach the member")),
        "{said:?}"
    );
    move_lines(&mut doc, &sketch, &lines(200.0));
    assert_eq!(warned(&doc), none);
}

#[test]
fn end_plates_and_splice_plates_join_two_members_in_line() {
    let lines = [([0.0, 0.0], [500.0, 0.0]), ([500.0, 0.0], [1000.0, 0.0])];
    let mut doc = steel();
    let (_, m) = flat_frame(&mut doc, &lines);
    // Both ends get a plate, both members are shorter by it.
    let ends = json!({"kind": "end", "at": [{"component": m[0], "end": "b"}], "thickness": 8,
                      "overhang": [30], "holes": 4, "hole_diameter": 9});
    let answer = plate(&mut doc, ends.clone()).unwrap();
    assert_eq!(answer["count"], 2, "{answer}");
    for member in &m {
        assert!(near(number(&cut_row(&doc, member)["length"]), 492.0));
    }
    // Picked from the other member it is the same pair.
    let mut other = ends;
    other["at"] = json!([{"component": m[1], "end": "a"}]);
    let again = plate(&mut doc, other).unwrap();
    assert_eq!(again["plates"][0]["new"], false, "{again}");
    assert_eq!(plates(&doc).len(), 2);
    // Either plate removed takes the pair.
    run(
        &mut doc,
        "build_remove",
        json!({"component": answer["plates"][1]["component"]}),
    )
    .unwrap();
    assert!(plates(&doc).is_empty());
    for member in &m {
        assert!(near(number(&cut_row(&doc, member)["length"]), 500.0));
    }
    // A splice to weld: 40 wide, twice as long, over the joint.
    let mut splice = json!({"kind": "splice", "at": [{"component": m[0]}], "thickness": 5});
    let answer = plate(&mut doc, splice.clone()).unwrap();
    assert_eq!(answer["count"], 1, "{answer}");
    assert_eq!(answer["plates"][0]["designation"], "Plate 40 x 80 x 5");
    let middle = seen(&doc, &answer["plates"][0]["component"], [0.0; 3]);
    assert!(near(middle[0], 500.0), "{middle:?}");
    // It looks up: on the members' tops at z = 20.
    assert!(near(middle[2], 20.0), "{middle:?}");
    assert_eq!(count(&doc, |f| matches!(f, FeatureDef::PlateCut(_))), 0);
    // Both sides, bolted: a second plate, and holes in both members.
    splice["both_sides"] = json!(true);
    splice["depth"] = json!(160);
    splice["holes"] = json!(4);
    splice["bolt"] = json!("M5");
    splice["edge_distance"] = json!(12);
    let answer = plate(&mut doc, splice).unwrap();
    assert_eq!(answer["count"], 2, "{answer}");
    let below = seen(&doc, &answer["plates"][1]["component"], [0.0; 3]);
    assert!(near(below[2], -20.0), "{below:?}");
    assert_eq!(count(&doc, |f| matches!(f, FeatureDef::PlateCut(_))), 2);
    for member in &m {
        let listed = cut_row(&doc, member);
        assert_eq!(listed["machining"].as_array().unwrap().len(), 2, "{listed}");
    }
}

#[test]
fn a_gusset_stands_in_the_corner_of_two_members() {
    let mut doc = steel();
    let (sketch, m) = flat_frame(
        &mut doc,
        &[([0.0, 0.0], [1000.0, 0.0]), ([0.0, 0.0], [0.0, 600.0])],
    );
    let mut fields = json!({"kind": "gusset", "at": [{"component": m[0], "other": m[1]}],
                            "thickness": 6, "leg1": 80, "leg2": 60});
    // Its corners: the tubes' inner corner at (20, 20) and the ends of its
    // legs, 6 mm in the middle of the tubes.
    let shown = query(
        &doc,
        json!({"query": "build_frame_plates", "input": fields}),
    );
    let outline = shown["preview"][0]["plates"][0]["outline"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(outline.len(), 3, "{shown}");
    for corner in [[20.0, 20.0], [100.0, 20.0], [20.0, 80.0]] {
        assert!(
            outline.iter().any(|p| {
                near(number(&p[0]), corner[0])
                    && near(number(&p[1]), corner[1])
                    && near(number(&p[2]).abs(), 3.0)
            }),
            "{corner:?}: {shown}"
        );
    }
    // One member picked near the corner finds the other one.
    let mut near_corner = fields.clone();
    near_corner["at"] = json!([{"component": m[0], "near": [40, 20, 0]}]);
    let found = query(
        &doc,
        json!({"query": "build_frame_plates", "input": near_corner}),
    );
    assert_eq!(found["preview"][0]["other"], m[1], "{found}");
    let answer = plate(&mut doc, fields.clone()).unwrap();
    assert_eq!(answer["plates"][0]["designation"], "Plate 80 x 60 x 6");
    assert!(near(number(&cut_list(&doc)["plates"][0]["area"]), 2400.0));
    // It follows its members.
    move_lines(
        &mut doc,
        &sketch,
        &[
            ([0.0, 100.0], [1000.0, 100.0]),
            ([0.0, 100.0], [0.0, 700.0]),
        ],
    );
    let c = answer["plates"][0]["component"].clone();
    let corner = seen(&doc, &c, [0.0; 3]);
    assert!(
        near(corner[0], 20.0) && near(corner[1], 120.0),
        "{corner:?}"
    );
    // Its inner corner and its tips cut off: 2400 less 10 x 10 / 2, and
    // each tip's triangle.
    fields["corner_cut"] = json!(10);
    fields["shape"] = json!("clipped");
    fields["nose"] = json!(6);
    plate(&mut doc, fields.clone()).unwrap();
    let area = number(&cut_list(&doc)["plates"][0]["area"]);
    // (6, 0) at one tip and (0, 6) at the other moved out from the long
    // edge: the outline (10,0) (80,0) (80,6) (6,60) (0,60) (0,10).
    let expected = {
        let p: [[f64; 2]; 6] = [
            [10.0, 0.0],
            [80.0, 0.0],
            [80.0, 6.0],
            [6.0, 60.0],
            [0.0, 60.0],
            [0.0, 10.0],
        ];
        (0..6)
            .map(|i| p[i][0] * p[(i + 1) % 6][1] - p[i][1] * p[(i + 1) % 6][0])
            .sum::<f64>()
            / 2.0
    };
    assert!(near(area, expected), "{area} for {expected}");
    // Two, 20 mm apart.
    fields["spacing"] = json!(20);
    let two = plate(&mut doc, fields).unwrap();
    assert_eq!(two["count"], 2, "{two}");
    assert_eq!(cut_list(&doc)["plates"][0]["quantity"], 2);
    let z = |i: usize| seen(&doc, &two["plates"][i]["component"], [0.0; 3])[2];
    assert!(near((z(0) - z(1)).abs(), 20.0), "{} {}", z(0), z(1));
    // One of the two removed leaves the other.
    run(
        &mut doc,
        "build_remove",
        json!({"component": two["plates"][1]["component"]}),
    )
    .unwrap();
    assert_eq!(plates(&doc).len(), 1);
}

#[test]
fn what_cannot_be_is_refused_in_words() {
    let mut doc = steel();
    let m = frame3d(
        &mut doc,
        &[
            ([0.0; 3], [0.0, 0.0, 1000.0]),
            // Beside its foot.
            ([50.0, 0.0, -100.0], [50.0, 0.0, 500.0]),
            // An L with the first at the top.
            ([0.0, 0.0, 1000.0], [0.0, 600.0, 1000.0]),
            // Far away.
            ([3000.0, 0.0, 0.0], [3000.0, 800.0, 0.0]),
        ],
    );
    let inside = problem(&doc, &base(&m[0], "a"));
    assert!(inside.contains("would be inside"), "{inside}");
    assert!(
        inside.contains(&doc.assembly().name(uid(&m[1]))),
        "{inside}"
    );
    let refused = plate(&mut doc, base(&m[0], "a")).unwrap_err();
    assert!(refused.contains("would be inside"), "{refused}");
    let free = problem(
        &doc,
        &json!({"kind": "end", "at": [{"component": m[3], "end": "a"}], "thickness": 8}),
    );
    assert!(free.contains("meets no other member"), "{free}");
    let gusset = |a: &Value, b: &Value, leg: f64| json!({"kind": "gusset", "at": [{"component": a, "other": b}], "thickness": 6, "leg1": leg});
    let long = problem(&doc, &gusset(&m[0], &m[2], 700.0));
    assert!(long.contains("longer than its member"), "{long}");
    let apart = problem(&doc, &gusset(&m[0], &m[3], 80.0));
    assert!(apart.contains("do not meet"), "{apart}");
    let in_line = problem(&doc, &gusset(&m[0], &m[1], 80.0));
    assert!(in_line.contains("in line"), "{in_line}");
    // The panel's row is Tip Height (mitcad#8029).
    for (nose, words) in [
        (0, "the tip height must be greater than zero"),
        (
            80,
            "the tip height leaves nothing of the gusset's long edge",
        ),
    ] {
        let mut clipped = gusset(&m[0], &m[2], 80.0);
        clipped["shape"] = json!("clipped");
        clipped["nose"] = json!(nose);
        let refused = problem(&doc, &clipped);
        assert!(refused.contains(words), "{refused}");
    }
    let apart = problem(
        &doc,
        &json!({"kind": "splice", "at": [{"component": m[3]}], "thickness": 5}),
    );
    assert!(apart.contains("end to end"), "{apart}");
    // A mitered end takes a level plate only, and an end with a plate no
    // miter.
    run(
        &mut doc,
        "build_edit",
        json!({"component": m[3], "ends": {"b": {"angle": "30 deg", "tilt": "x"}}}),
    )
    .unwrap();
    let mitred = problem(&doc, &base(&m[3], "b"));
    assert!(mitred.contains("mitered"), "{mitred}");
    plate(&mut doc, base(&m[3], "a")).unwrap();
    let refused = run(
        &mut doc,
        "build_edit",
        json!({"component": m[3], "ends": {"a": {"angle": "30 deg", "tilt": "x"}}}),
    )
    .unwrap_err();
    assert!(refused.contains("has a plate"), "{refused}");
    // No end cap where a plate is.
    let refused = run(
        &mut doc,
        "build_end_cap",
        json!({"ends": [{"component": m[3], "end": "a"}], "thickness": 5}),
    )
    .unwrap_err();
    assert!(
        refused.contains("Base Plate is placed on End A"),
        "{refused}"
    );
    assert!(refused.contains("needs a free end"), "{refused}");
}

#[test]
fn a_hole_too_near_an_edge_is_warned_of_with_its_place() {
    let mut doc = steel();
    let m = frame3d(&mut doc, &[([0.0; 3], [0.0, 0.0, 1000.0])]);
    let mut fields = base(&m[0], "a");
    fields["edge_distance"] = json!(12);
    let shown = query(
        &doc,
        json!({"query": "build_frame_plates", "input": fields}),
    );
    let problems = shown["preview"][0]["hole_problems"].as_array().unwrap();
    assert_eq!(problems.len(), 4, "{shown}");
    let text = problems[0]["text"].as_str().unwrap();
    assert!(text.contains("from the edge"), "{text}");
    let at = &problems[0]["at"];
    assert!(
        near(number(&at[0]).abs(), 48.0) && near(number(&at[1]).abs(), 48.0),
        "{at}"
    );
    // Said by the command too, once, and the plate is made.
    let answer = plate(&mut doc, fields).unwrap();
    assert_eq!(answer["warnings"].as_array().unwrap().len(), 1, "{answer}");
    // Holes that meet the member's wall.
    let mut inner = base(&m[0], "a");
    inner["edge_distance"] = json!(38);
    let shown = query(&doc, json!({"query": "build_frame_plates", "input": inner}));
    assert!(
        shown["preview"][0]["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w.as_str().unwrap().contains("member's wall")),
        "{shown}"
    );
}
