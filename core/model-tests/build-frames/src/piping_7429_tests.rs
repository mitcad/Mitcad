// SPDX-License-Identifier: MIT
//! Piping (mitcad#7429) with the mock kernel and small libraries in memory:
//! an option outside the table's rows (a material) is laid in each of its
//! values; the options are asked in the table's order and one that follows
//! from the others is not; a fitting takes the wall of its pipe; a flange
//! pair's bolts, nuts and washers are found by their standards, threads and
//! lengths, whatever their ids; a loose flange (a collar and a ring) gets
//! its other half; an end joined at its stop is not free at its rim. The
//! weld seam of a flange with play round its pipe is `cli.piping`'s.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::{V1, query};

use crate::piping_7161_tests::{
    ALONG, Component, DOWN, ID, Pipes, UP, URL, at, design_with, end, end_of, first_pipe, made,
    made_of, on, part, press_pipe, run, seat, sizes, weld_port,
};

/// A text parameter with the values it can have.
fn text(name: &str, values: &[&str]) -> Value {
    let quoted: Vec<String> = values.iter().map(|value| format!("'{value}'")).collect();
    json!({"cmd": "add_parameter", "name": name, "unit": "Text", "expression": quoted[0],
           "values": quoted})
}

fn length(name: &str, value: &str) -> Value {
    json!({"cmd": "add_parameter", "name": name, "expression": value})
}

fn weld_ends() -> Value {
    json!([{"name": "end_a", "joint": "butt_weld"}, {"name": "end_b", "joint": "butt_weld"}])
}

/// Welded pipes with walls of 3.6, 6.3 and 8 and elbows of 3.6 and 6.3 in
/// two bends, both in two materials that no row gives; and a reducer whose
/// insertion depth is an option beside its small end's size.
fn welded() -> Arc<Pipes> {
    let port = json!({"joint": "butt_weld", "size": "Size", "diameter": 60.3, "wall": "Wall",
                      "gap": 2});
    let grades = ["Steel", "Stainless steel"];
    let material = json!({"option": "Material",
                          "values": {"Steel": "Steel", "Stainless steel": "Stainless steel"}});
    let row = |wall: &str, more: Value| {
        let mut values = json!({"Size": "'DN 50'", "Wall": format!("{wall} mm")});
        let mut name = wall.to_owned();
        for (key, value) in more.as_object().unwrap() {
            values[key] = json!(format!("'{}'", value.as_str().unwrap()));
            name = format!("{name} {}", value.as_str().unwrap());
        }
        json!({"name": name, "values": values})
    };
    let pipe = made_of(
        vec![
            text("Size", &["DN 50"]),
            length("Wall", "3.6 mm"),
            text("Material", &grades),
            length("L", "500 mm"),
        ],
        vec![
            end("end_a", "face", DOWN, ALONG, json!(0), port.clone()),
            end("end_b", "face", UP, ALONG, json!("L"), port.clone()),
        ],
        json!({"options": ["Size", "Wall", "Material", "L"], "closed": true,
               "open": ["Material", "L"], "parameters": [],
               "rows": [row("3.6", json!({})), row("6.3", json!({})), row("8", json!({}))]}),
    );
    let mut bends = Vec::new();
    for wall in ["3.6", "6.3"] {
        for bend in ["3D", "5D"] {
            bends.push(row(wall, json!({"Bend": bend})));
        }
    }
    let elbow = made_of(
        vec![
            text("Size", &["DN 50"]),
            length("Wall", "3.6 mm"),
            text("Bend", &["3D", "5D"]),
            text("Material", &grades),
        ],
        vec![
            end("end_a", "face", DOWN, ALONG, json!(76), port.clone()),
            end("end_b", "face", ALONG, UP, json!(76), port),
        ],
        json!({"options": ["Size", "Wall", "Bend", "Material"], "closed": true,
               "open": ["Material"], "parameters": [], "rows": bends}),
    );
    let press = |size: &str, diameter: &str, depth: Value| {
        json!({"joint": "press", "side": "inside", "size": size, "diameter": diameter,
               "depth": depth})
    };
    let reducers: Vec<Value> = [("22", "15", 20), ("28", "15", 20), ("28", "22", 21)]
        .iter()
        .map(|(size, small, depth)| {
            json!({"name": format!("{size}x{small}"),
                   "values": {"Size": format!("'{size}'"), "Small": format!("'{small}'"),
                              "Insertion": format!("{depth} mm"), "D": format!("{size} mm"),
                              "D2": format!("{small} mm")}})
        })
        .collect();
    let reducer = made(
        &[
            ("Size", "'28'"),
            ("Small", "'15'"),
            ("Insertion", "20 mm"),
            ("D", "28 mm"),
            ("D2", "15 mm"),
        ],
        vec![
            end(
                "end_a",
                "hole",
                DOWN,
                ALONG,
                json!(30),
                press("Size", "D", json!(23)),
            ),
            end(
                "end_b",
                "hole",
                UP,
                ALONG,
                json!(30),
                press("Small", "D2", json!("Insertion")),
            ),
        ],
        json!({"options": ["Insertion", "Size", "Small"], "closed": true,
               "parameters": ["D", "D2"], "rows": reducers}),
    );
    Pipes::of(BTreeMap::from([
        (
            "elbow",
            Component::piping(
                "Welded elbow",
                elbow,
                json!({"shape": "elbow_90", "material": material.clone(), "ends": weld_ends()}),
            ),
        ),
        (
            "pipe",
            Component::piping(
                "Welded pipe",
                pipe,
                json!({"shape": "pipe", "material": material, "ends": weld_ends(),
                       "length": {"parameter": "L", "min": "30 mm", "max": "6 m"}}),
            ),
        ),
        (
            "reducer",
            Component::piping(
                "Press reducer",
                reducer,
                json!({"shape": "reducer", "material": "Copper",
                       "ends": [{"name": "end_a", "joint": "press", "side": "inside"},
                                {"name": "end_b", "joint": "press", "side": "inside"}]}),
            ),
        ),
    ]))
}

#[test]
fn options_outside_the_rows_are_laid_asked_in_order_and_take_the_pipes_wall() {
    let mut doc = design_with(welded());
    let asked = |doc: &Document<MockKernel>, choice: Value| {
        query(
            doc,
            json!({"query": "build_piping_choices", "choice": choice}),
        )
    };
    // The table's order, not the alphabet's; the material is chosen above.
    let elbow = asked(
        &doc,
        json!({"material": "Stainless steel", "joint": "welded", "shape": "elbow_90"}),
    );
    assert_eq!(elbow["choice"]["material"], "Stainless steel", "{elbow}");
    let names: Vec<&str> = elbow["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|option| option["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Wall", "Bend"]);
    // A reducer's small end by its size: its insertion depth follows.
    let mut choice = json!({"material": "Copper", "joint": "press", "shape": "reducer",
                            "size": "28", "connected_end": "end_a"});
    let reducer = asked(&doc, choice.clone());
    assert_eq!(
        reducer["options"],
        json!([{"name": "Small", "values": ["15", "22"], "value": "15"}])
    );
    choice["options"] = json!({"Small": "22"});
    assert_eq!(asked(&doc, choice)["picked"]["config"], "28x22");

    // A stainless pipe with a wall of its own is laid.
    let laid = |doc: &mut Document<MockKernel>, wall: &str| {
        run(
            doc,
            json!({"cmd": "build_piping", "length": 200,
                   "choice": {"material": "Stainless steel", "joint": "welded", "shape": "pipe",
                              "options": {"Wall": wall}}}),
        )
    };
    let pipe = laid(&mut doc, "6.3");
    let now = part(&doc, &pipe);
    assert_eq!(now["choice"]["options"]["Material"], "Stainless steel");
    assert_eq!(now["choice"]["options"]["Wall"], "6.3");
    // Its elbow has the same wall and material; the bend is a choice.
    let elbow = on(&mut doc, "elbow_90", &pipe, "end_b", json!({}));
    assert_eq!(elbow["warnings"], json!([]));
    assert_eq!(
        part(&doc, &elbow)["choice"]["options"],
        json!({"Size": "DN 50", "Wall": "6.3", "Bend": "3D", "Material": "Stainless steel"})
    );
    // A wall the library's elbows do not have is told.
    let thick = laid(&mut doc, "8");
    let elbow = on(&mut doc, "elbow_90", &thick, "end_b", json!({}));
    assert_eq!(
        elbow["warnings"],
        json!(["The walls of the two welded ends have different thicknesses."])
    );
}

/// An inch flange's face, bolted with four bolts of 7/8.
fn face_port() -> Value {
    json!({"joint": "flange", "size": "DN 50", "class": "300", "standard": "ASME B16.5",
           "gap": 2, "bolts": {"count": 4, "circle": 127, "size": "7/8", "thickness": 25}})
}

fn weld_end() -> Value {
    end("end_a", "face", DOWN, ALONG, json!(45), weld_port())
}

fn face() -> Value {
    end("face", "face", UP, ALONG, json!(0), face_port())
}

/// A flange that turns on its collar: the collar has the ends, the ring the
/// holes, a joint holds them.
fn loose_flange() -> String {
    let block = |corner: i32| {
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy",
               "corner": [corner, -5], "length": 10, "width": 10, "height": 10,
               "operation": "new_body"}})
    };
    let mut doc = Document::new(MockKernel::default());
    for step in [
        json!({"cmd": "create_component", "name": "Collar"}),
        block(-5),
        json!({"cmd": "add_feature", "def": weld_end()}),
        json!({"cmd": "add_feature", "def": face()}),
        json!({"cmd": "activate_component", "component": "C0"}),
        json!({"cmd": "ground_occurrence", "occurrence": "Collar:1"}),
        json!({"cmd": "create_component", "name": "Ring"}),
        block(20),
        json!({"cmd": "activate_component", "component": "C0"}),
        json!({"cmd": "add_joint", "kind": "revolute", "name": "Turn",
               "a": {"occurrence": "Ring:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Collar:1", "geometry": {"point": [0, 0, 0]}}}),
    ] {
        run(&mut doc, step);
    }
    doc.to_json()
}

/// Flanges for a welded pipe with their gasket, and inch bolts, nuts and
/// washers whose ids and rows' names say nothing.
fn flanged() -> Arc<Pipes> {
    let weld = json!({"name": "end_a", "joint": "butt_weld"});
    let bolted = json!({"name": "face", "joint": "flange"});
    let flange = |ends: Value| json!({"shape": "flange", "material": "Steel", "ends": ends});
    let table = |options: &[&str], rows: &[(&str, &[&str])]| {
        let rows: Vec<Value> = rows
            .iter()
            .map(|(name, values)| {
                let values: BTreeMap<&str, String> = options
                    .iter()
                    .zip(*values)
                    .map(|(option, value)| (*option, format!("'{value}'")))
                    .collect();
                json!({"name": name, "values": values})
            })
            .collect();
        json!({"options": options, "closed": true, "parameters": [], "rows": rows})
    };
    Pipes::of(BTreeMap::from([
        (
            "a1",
            Component::fastener(
                "Cap screw",
                made(
                    &[("Length", "'3 in'"), ("Size", "'7/8-9 UNC'")],
                    vec![seat("shaft", DOWN)],
                    table(
                        &["Length", "Size"],
                        &[
                            ("r1", &["3 in", "7/8-9 UNC"]),
                            ("r2", &["4 in", "7/8-9 UNC"]),
                            ("r3", &["3 1/4 in", "7/8-9 UNC"]),
                            ("r4", &["3 1/4 in", "7/8-14 UNF"]),
                        ],
                    ),
                ),
                "ASME B18.2.1",
            ),
        ),
        (
            "a2",
            Component::fastener(
                "Nut",
                made(
                    &[("Size", "'7/8-14 UNF'")],
                    vec![seat("hole", DOWN)],
                    table(
                        &["Size"],
                        &[("r1", &["7/8-14 UNF"]), ("r2", &["7/8-9 UNC"])],
                    ),
                ),
                "ASME B18.2.2",
            ),
        ),
        (
            "a3",
            Component::fastener(
                "Washer",
                made(
                    &[("Size", "'7/8'")],
                    vec![seat("hole", DOWN)],
                    table(&["Size"], &[("r1", &["7/8"])]),
                ),
                "ASME B18.21.1",
            ),
        ),
        (
            "flange",
            Component::piping(
                "Flange",
                made(&[], vec![weld_end(), face()], Value::Null),
                flange(json!([weld.clone(), bolted.clone()])),
            ),
        ),
        (
            "gasket",
            Component::piping(
                "Gasket",
                made(
                    &[],
                    vec![
                        end("end_a", "face", DOWN, ALONG, json!(0), face_port()),
                        end("end_b", "face", UP, ALONG, json!(2), face_port()),
                    ],
                    Value::Null,
                ),
                json!({"shape": "gasket", "material": "Fibre",
                       "ends": [{"name": "end_a", "joint": "flange"},
                                {"name": "end_b", "joint": "flange"}]}),
            ),
        ),
        (
            "loose-flange",
            Component::piping(
                "Loose flange",
                loose_flange(),
                flange(json!([weld.clone(), bolted])),
            ),
        ),
        (
            "pipe",
            Component::piping(
                "Welded pipe",
                made(
                    &[("L", "500 mm")],
                    vec![
                        end("end_a", "face", DOWN, ALONG, json!(0), weld_port()),
                        end("end_b", "face", UP, ALONG, json!("L"), weld_port()),
                    ],
                    json!({"options": ["L"]}),
                ),
                json!({"shape": "pipe", "material": "Steel", "ends": weld_ends(),
                       "length": {"parameter": "L", "min": "30 mm", "max": "6 m"}}),
            ),
        ),
        (
            "weld-ring",
            Component::piping(
                "Weld ring",
                made(&[], vec![weld_end()], Value::Null),
                flange(json!([weld])),
            ),
        ),
    ]))
}

#[test]
fn a_flange_pair_is_bolted_by_what_the_library_says_of_its_bolts_a_loose_one_too() {
    for component in ["flange", "loose-flange"] {
        let mut doc = design_with(flanged());
        let pipe = run(
            &mut doc,
            json!({"cmd": "build_piping", "length": 200,
                   "choice": {"material": "Steel", "joint": "welded", "shape": "pipe"}}),
        );
        let of = |component: &str| {
            json!({"flange_set": true,
                   "choice": {"shape": "flange",
                              "component": {"library": ID, "component": component}}})
        };
        let flange = on(&mut doc, "flange", &pipe, "end_b", of(component));
        assert_eq!(flange["warnings"], json!([]), "{component}");
        let set = flange["set"].as_array().unwrap();
        let mut roles: Vec<&str> = set
            .iter()
            .map(|item| item["role"].as_str().unwrap())
            .collect();
        roles.sort_unstable();
        let four = |role| [role; 4].into_iter();
        let expected = four("bolt").chain(["flange", "gasket"]);
        let expected = expected.chain(four("nut")).chain(four("washer"));
        assert_eq!(roles, expected.collect::<Vec<_>>(), "{component}");
        // Through 25 + 2 + 25, the washer (10 in this library) and the nut
        // (3/4 in): the shortest is 3 1/4 in, of the nut's thread.
        let named = |role: &str| {
            let item = set.iter().find(|item| item["role"] == role).unwrap();
            item["name"].as_str().unwrap().to_owned()
        };
        assert!(named("bolt").contains("B18.2.1 r3"), "{}", named("bolt"));
        assert!(named("nut").contains("B18.2.2 r2"), "{}", named("nut"));
        // The nuts on the washers: the pipe 200, the gap 2, the flange 45,
        // the gasket 2, the plate 25 and the washer 10.
        for item in set.iter().filter(|item| item["role"] == "nut") {
            let asked = json!({"query": "mount_frames", "occurrence": item["occurrence"]});
            let height = query(&doc, asked)["frames"][0]["frame"]["origin"][2]
                .as_f64()
                .unwrap();
            assert!((height - 284.0).abs() < 1e-6, "{component}: {height}");
        }
        if component == "loose-flange" {
            assert_eq!(part(&doc, &flange)["shape"], "flange");
            continue;
        }
        // One without a face says why nothing goes with it.
        let ring = on(&mut doc, "flange", &pipe, "end_a", of("weld-ring"));
        assert_eq!(ring["set"], json!([]));
        assert_eq!(
            ring["warnings"],
            json!([
                "This flange has no free face for another flange, so the matching flange, the \
                 gasket and the bolts are left out."
            ])
        );
    }
}

#[test]
fn an_end_joined_at_its_stop_is_not_free_at_its_rim() {
    let port = json!({"joint": "press", "side": "inside", "size": "Size", "diameter": "D",
                      "depth": "Depth"});
    let coupling = made(
        &[
            ("Size", "'22'"),
            ("D", "22 mm"),
            ("Depth", "21 mm"),
            ("Reach", "37 mm"),
        ],
        vec![
            end(
                "stop_a",
                "hole",
                DOWN,
                ALONG,
                json!("Reach - Depth"),
                Value::Null,
            ),
            end("end_a", "hole", DOWN, ALONG, json!("Reach"), port.clone()),
            end("end_b", "hole", UP, ALONG, json!("Reach"), port),
        ],
        sizes(&["D", "Depth", "Reach"], false),
    );
    let press = |name: &str, side: &str| json!({"name": name, "joint": "press", "side": side});
    let mut doc = design_with(Pipes::of(BTreeMap::from([
        (
            "coupling",
            Component::piping(
                "Press coupling",
                coupling,
                json!({"shape": "coupling", "material": "Stainless steel",
                       "ends": [press("end_a", "inside"), press("end_b", "inside")]}),
            ),
        ),
        (
            "pipe",
            Component::piping(
                "Press pipe",
                press_pipe(),
                json!({"shape": "pipe", "material": "Stainless steel",
                       "length": {"parameter": "L", "min": "30 mm", "max": "6 m"},
                       "ends": [press("end_a", "outside"), press("end_b", "outside")]}),
            ),
        ),
    ])));
    let pipe = first_pipe(&mut doc, "22", 500.0);
    // As Place Component puts it there, by the frame at its stop.
    let coupling = run(
        &mut doc,
        json!({"cmd": "insert_component",
               "library": {"id": ID, "url": URL, "rev": V1, "component": "coupling",
                           "config": "22"},
               "mount": {"frame": "stop_a", "at": at(&pipe["occurrence"], "end_b")}}),
    );
    assert_eq!(end_of(&doc, &pipe, "end_b")["free"], false);
    assert_eq!(end_of(&doc, &coupling, "end_a")["free"], false);
    assert_eq!(end_of(&doc, &coupling, "end_b")["free"], true);
}
