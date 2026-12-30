// SPDX-License-Identifier: MIT
//! Piping (mitcad#7645) with the mock kernel and a small library in memory:
//! a flange asked for that does not go to the picked end, by its size, its
//! standard or its thread, is refused in words and nothing is placed; one
//! that goes there is placed, also when its material and the name of its
//! size are not the pipe's; one that the other choices exclude is told.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model_tests_support::test_library::{command, query};

use crate::piping_7161_tests::{
    ALONG, Component, DOWN, ID, Pipes, UP, at, design_with, end, made, part, run, weld_port,
};

/// An end threaded 1/2, outside on a pipe and inside in a flange.
fn thread_end(name: &str, normal: [f64; 3], offset: Value, side: &str, designation: &str) -> Value {
    let kind = if side == "outside" { "shaft" } else { "hole" };
    let port = json!({"joint": "thread", "side": side, "size": "1/2"});
    let mut made = end(name, kind, normal, ALONG, offset, port);
    made["mount"]["thread"] = json!({"side": side, "designation": designation, "length": 13});
    if designation.ends_with("NPT") {
        made["mount"]["thread"]["standard"] = json!("npt");
    }
    made
}

/// A flange's face to another one.
fn face(size: &str, class: &str, standard: &str) -> Value {
    let port = json!({"joint": "flange", "size": size, "class": class, "standard": standard,
                      "gap": 2, "bolts": {"count": 4, "circle": 125, "size": "M16",
                                          "thickness": 18}});
    end("face", "face", UP, ALONG, json!(0), port)
}

/// Two pipes, a welded and a threaded one, and flanges for them. (The first
/// in the libraries' order is not the one that is asked for.)
fn library() -> Arc<Pipes> {
    let weld = |size: &str, diameter: f64| {
        let mut port = weld_port();
        port["size"] = json!(size);
        port["diameter"] = json!(diameter);
        end("end_a", "face", DOWN, ALONG, json!(45), port)
    };
    let socket = |designation: &str| thread_end("end_a", DOWN, json!(20), "inside", designation);
    let flange = |name: &'static str, material: &str, own: Value, joined: Value, face: Value| {
        let ends = json!([joined, {"name": "face", "joint": "flange"}]);
        let block = json!({"shape": "flange", "material": material, "ends": ends});
        Component::piping(name, made(&[], vec![own, face], Value::Null), block)
    };
    let pipe = |name: &'static str, ends: Vec<Value>, joined: [Value; 2]| {
        let block = json!({"shape": "pipe", "material": "Steel", "ends": joined,
                           "length": {"parameter": "L", "min": "30 mm", "max": "6 m"}});
        let design = made(&[("L", "500 mm")], ends, json!({"options": ["L"]}));
        Component::piping(name, design, block)
    };
    let welded = |name: &str| json!({"name": name, "joint": "butt_weld"});
    let threaded = |name: &str, side: &str| json!({"name": name, "joint": "thread", "side": side});
    let inch = || face("DN 50", "150", "ASME B16.5");
    let metric = || face("DN 50", "PN 16", "EN 1092-1");
    Pipes::of(BTreeMap::from([
        (
            "a-small",
            flange(
                "Small flange",
                "Steel",
                weld("DN 50", 60.3),
                welded("end_a"),
                inch(),
            ),
        ),
        (
            "b-large",
            flange(
                "Large flange",
                "Steel",
                weld("NPS 18", 457.0),
                welded("end_a"),
                inch(),
            ),
        ),
        (
            "c-stainless",
            flange(
                "Stainless flange",
                "Stainless steel",
                weld("NPS 2", 60.3),
                welded("end_a"),
                metric(),
            ),
        ),
        (
            "d-taper",
            flange(
                "Taper flange",
                "Steel",
                socket("1/2-14 NPT"),
                threaded("end_a", "inside"),
                metric(),
            ),
        ),
        (
            "e-parallel",
            flange(
                "Parallel flange",
                "Steel",
                socket("Rp 1/2"),
                threaded("end_a", "inside"),
                metric(),
            ),
        ),
        (
            "pipe",
            pipe(
                "Welded pipe",
                vec![
                    end("end_a", "face", DOWN, ALONG, json!(0), weld_port()),
                    end("end_b", "face", UP, ALONG, json!("L"), weld_port()),
                ],
                [welded("end_a"), welded("end_b")],
            ),
        ),
        (
            "threaded-pipe",
            pipe(
                "Threaded pipe",
                vec![
                    thread_end("end_a", DOWN, json!(0), "outside", "R 1/2"),
                    thread_end("end_b", UP, json!("L"), "outside", "R 1/2"),
                ],
                [threaded("end_a", "outside"), threaded("end_b", "outside")],
            ),
        ),
    ]))
}

fn key(component: &str) -> Value {
    json!({"library": ID, "component": component})
}

#[test]
fn a_flange_asked_for_that_does_not_fit_is_refused_and_not_replaced() {
    let mut doc = design_with(library());
    let laid = |joint: &str| {
        json!({"cmd": "build_piping", "length": 200,
               "choice": {"material": "Steel", "joint": joint, "shape": "pipe"}})
    };
    let pipe = run(&mut doc, laid("welded"));
    let threaded = run(&mut doc, laid("threaded"));
    let small = run(
        &mut doc,
        json!({"cmd": "build_piping", "at": at(&pipe["occurrence"], "end_a"),
               "choice": {"shape": "flange", "component": key("a-small"),
                          "by_hand": ["component"]}}),
    );
    assert_eq!(part(&doc, &small)["choice"]["component"], key("a-small"));
    assert_eq!(small["warnings"], json!([]));

    // By the pipe's size, by the thread, and by the standard of a flange.
    for (component, placed, frame, reason, offered) in [
        (
            "b-large",
            &pipe,
            "end_b",
            "different outside diameters",
            vec!["b-large", "a-small"],
        ),
        (
            "d-taper",
            &threaded,
            "end_b",
            "threads of these two ends",
            vec!["d-taper", "e-parallel"],
        ),
        (
            "c-stainless",
            &small,
            "face",
            "different standards",
            vec!["c-stainless"],
        ),
    ] {
        let on = at(&placed["occurrence"], frame);
        let mut choice = json!({"shape": "flange", "component": key(component),
                                "by_hand": ["component"]});
        let shown = query(
            &doc,
            json!({"query": "build_piping_choices", "choice": choice, "at": on}),
        );
        let why = shown["problem"].as_str().unwrap_or_default().to_owned();
        assert!(why.contains(reason), "{component}: {shown}");
        assert_eq!(shown["picked"], Value::Null, "{component}");
        // It stays the choice, and those that fit are beside it.
        assert_eq!(shown["choice"]["component"], key(component));
        assert_eq!(shown["choice"]["by_hand"], json!(["component"]));
        let components = shown["components"].as_array().unwrap();
        let ids: Vec<&str> = components
            .iter()
            .map(|one| one["component"].as_str().unwrap())
            .collect();
        assert_eq!(ids, offered);
        // Nothing is placed, by hand or not.
        let before = doc.to_json();
        for by_hand in [json!(["component"]), json!([])] {
            choice["by_hand"] = by_hand;
            let step = json!({"cmd": "build_piping", "choice": choice, "at": on});
            let refusal = command(&mut doc, step).expect_err(component);
            assert!(refusal.contains(&why), "{component}: {refusal}");
        }
        assert_eq!(doc.to_json(), before, "{component}");
    }

    // One that fits, of another material and with another name of the size.
    let other = run(
        &mut doc,
        json!({"cmd": "build_piping", "at": at(&pipe["occurrence"], "end_b"),
               "choice": {"material": "Steel", "size": "DN 50", "component": key("c-stainless"),
                          "by_hand": ["component"]}}),
    );
    assert_eq!(
        part(&doc, &other)["choice"]["component"],
        key("c-stainless")
    );

    // A choice by hand that it does not have leads to another one, which
    // nobody chose; placed so, the answer names both.
    let choice = json!({"material": "Steel", "joint": "welded", "shape": "pipe",
                        "component": key("a-small"), "by_hand": ["shape", "component"]});
    let shown = query(
        &doc,
        json!({"query": "build_piping_choices", "choice": choice}),
    );
    assert_eq!(shown["choice"]["component"], key("pipe"), "{shown}");
    assert_eq!(shown["choice"]["by_hand"], json!(["shape"]));
    assert_eq!(shown["moved"], json!(["component"]));
    let placed = run(&mut doc, json!({"cmd": "build_piping", "choice": choice}));
    let warnings = placed["warnings"].as_array().unwrap();
    assert_eq!(warnings.len(), 1, "{placed}");
    let told = warnings[0].as_str().unwrap();
    assert!(
        told.contains("Small flange") && told.contains("Welded pipe"),
        "{told}"
    );
}
