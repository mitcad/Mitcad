// SPDX-License-Identifier: MIT
//! Holes that are in the face already (mitcad#7709):
//!
//! - the component goes along when they are moved, and a click on a
//!   profile's side near holes that fit goes on them;
//! - Drill, Tapped and Rivet nut chosen by hand over one that is there use
//!   it, are refused or cut it wider;
//! - an imported hole is read as the ISO coarse thread its bore is of;
//! - a clearance hole takes a through screw with its nut, a blind threaded
//!   one a screw that ends in it;
//! - each reason a hole that is there gets no screw is said in words.

use super::*;

use std::sync::Arc;

use mitcad_model::exchange::{BaseInput, ImportBody};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::testing::MockShape;
use mitcad_model::topo::RoleKey;

/// The bore of an M5 thread: its minor diameter, 5 - 1.0825 x 0.8.
const M5_BORE: f64 = 4.134;

/// Holes used as they are, with ISO 4762 screws without washers.
fn screwed() -> Value {
    json!({"hole": {"depth": "through"}, "hardware": {"screw": "iso4762", "washer": false}})
}

/// The circle of a hole's rim.
fn rim(center: [f64; 3], normal: [f64; 3], across: [f64; 3], radius: f64) -> CurveGeometry {
    let start = std::array::from_fn(|i| center[i] + radius * across[i]);
    CurveGeometry::Circle {
        center,
        normal,
        radius,
        start,
        end: start,
    }
}

#[test]
fn it_goes_along_when_the_holes_it_is_on_are_moved() {
    let mut r = rig(5.5);
    let hole = r.drill(&square(50.0, 40.0), 5.5, None);
    let mut fields = r.fields(51.0, 41.0, json!({"hole": {"depth": "through"}}));
    fields["at"]["snap"] = json!(4.0);
    let answer = command(&mut r.doc, fields).unwrap();
    all_ok(&r.doc);
    assert!(uids(&answer["holes"]).is_empty(), "{answer}");
    assert!(r.bracket_at([50.0, 40.0, 10.0]));
    let there = square(70.0, 45.0);
    r.doc.kernel().openings.borrow_mut().clear();
    r.tell_holes(hole, (10.0, None), &there, 5.5);
    let mut moved = feature_def(&r.doc, hole);
    moved["placement"]["points"] = json!(there.map(|[x, y]| [x, y, 10.0]));
    r.doc.edit_feature(hole, &def(moved)).unwrap();
    all_ok(&r.doc);
    assert!(r.bracket_at([70.0, 45.0, 10.0]));
}

#[test]
fn a_click_on_a_profiles_side_near_matching_holes_goes_on_them() {
    let mut doc = design();
    flat_sides(doc.kernel());
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    let on = component(&profile);
    let part = derived(&doc, on);
    let made = bracket(&mut doc, "Bracket", 12.0, 5.5);
    // The profile's x+ side: 40 x 1000 at x = 20.
    let body = doc.component_bodies(on)[0];
    let side = doc
        .body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.to_string().contains("side"))
        .expect("a side face")
        .clone();
    // (The mock's planes are named by the source's face.)
    let source = match &side.key {
        Some(RoleKey::Face(inner)) => inner.to_string(),
        _ => side.to_string(),
    };
    let plane = Plane {
        origin: [20.0, 0.0, 500.0],
        normal: [1.0, 0.0, 0.0],
    };
    let corners = [
        [20.0, -20.0, 0.0],
        [20.0, 20.0, 0.0],
        [20.0, 20.0, 1000.0],
        [20.0, -20.0, 1000.0],
    ];
    let kernel = doc.kernel();
    kernel.measures_selections.set(true);
    kernel.side_planes.borrow_mut().insert(source, plane);
    kernel.surfaces.borrow_mut().insert(
        side.to_string(),
        SurfaceGeometry::Plane {
            origin: plane.origin,
            normal: plane.normal,
        },
    );
    kernel.face_outlines.borrow_mut().insert(
        side.to_string(),
        (0..4)
            .map(|k| Curve3::Line {
                start: corners[k],
                end: corners[(k + 1) % 4],
            })
            .collect(),
    );
    // Four holes in it that the bracket fits, its middle 100 from end A.
    // Their axes are in the open: the material the mock knows is a strip
    // between them.
    kernel.filled.borrow_mut().insert(
        side.to_string(),
        vec![BoundingBox {
            min: [-20.0, -5.0, 0.0],
            max: [20.0, 5.0, 1000.0],
        }],
    );
    let spots = [[-12.0, 88.0], [12.0, 88.0], [12.0, 112.0], [-12.0, 112.0]];
    let answer = command(
        &mut doc,
        json!({"cmd": "add_feature", "component": on.to_string(),
               "def": {"type": "hole",
                       "placement": {"type": "plane",
                                     "plane": {"mount": format!("{part}:mount(slot_x+_1)")},
                                     "points": spots.map(|[y, z]| [20.0, y, z])},
                       "diameter": 5.5, "extent": {"type": "distance", "depth": 10}}}),
    )
    .unwrap();
    let hole: FeatureUid = answer["uid"].as_str().unwrap().parse().unwrap();
    for (k, [y, z]) in spots.into_iter().enumerate() {
        let wall: FaceName = format!("{hole}:hole{k}.wall").parse().unwrap();
        let kernel = doc.kernel();
        kernel.edge_curves.borrow_mut().insert(
            EdgeName::new(side.clone(), wall.clone()).to_string(),
            rim([20.0, y, z], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], 2.75),
        );
        kernel.face_cylinders.borrow_mut().insert(
            wall.to_string(),
            Cylinder {
                axis: Axis {
                    origin: [10.0, y, z],
                    direction: [1.0, 0.0, 0.0],
                },
                radius: 2.75,
                length: 10.0,
                internal: true,
            },
        );
        kernel.cut_edges.borrow_mut().push((side.clone(), wall));
    }
    for depth in [9, 10] {
        let mut told = feature_def(&doc, hole);
        told["extent"]["depth"] = json!(depth);
        doc.edit_feature(hole, &def(told)).unwrap();
        doc.clear_memory_cache();
    }
    all_ok(&doc);
    let preview = |z: f64| {
        query(
            &doc,
            json!({"query": "build_mount_preview", "component": made.to_string(),
                   "at": {"occurrence": profile["occurrence"], "point": [20.0, 1.0, z],
                          "geometry": {"body": body, "face": side}, "snap": 4},
                   "hole": {"depth": "through"}}),
        )
    };
    let near = preview(101.0);
    assert!(near["side"].is_null(), "{near}");
    assert_eq!(near["on_face"]["measured_from"], "existing", "{near}");
    for (i, at) in [20.0, 0.0, 100.0].into_iter().enumerate() {
        assert!(close(&near["on_face"]["at"][i], at), "{near}");
    }
    for h in near["holes"].as_array().unwrap() {
        assert!(h["existing"].is_object() && h["drill"].is_null(), "{near}");
    }
    // Away from them it is a mount on the side.
    let far = preview(500.0);
    assert!(far["side"].is_string(), "{far}");
    assert!(far["on_face"].is_null(), "{far}");
}

#[test]
fn a_hole_chosen_by_hand_over_one_that_is_there_uses_it_is_refused_or_cuts_it() {
    enum Then {
        Used,
        Refused,
        Cut(&'static str, Value),
    }
    let cases = [
        // There: the plate's height, the hole and its thread. Chosen.
        (10.0, 5.5, None, json!({"kind": "drill"}), Then::Used),
        (
            10.0,
            5.5,
            None,
            json!({"kind": "drill", "diameter": 8}),
            Then::Cut("diameter", json!(8.0)),
        ),
        (
            10.0,
            M5_BORE,
            Some("M5"),
            json!({"kind": "tapped"}),
            Then::Used,
        ),
        (10.0, 5.5, None, json!({"kind": "tapped"}), Then::Refused),
        (
            10.0,
            5.5,
            None,
            json!({"kind": "tapped", "thread": "M8"}),
            Then::Cut("thread", json!("M8")),
        ),
        (
            2.0,
            5.5,
            None,
            json!({"kind": "rivet_nut"}),
            Then::Cut("diameter", json!(7.0)),
        ),
    ];
    for (height, there, thread, mut hole, then) in cases {
        let mut r = rig(5.5);
        r.set_height(height);
        r.drill_in((height, None), &square(50.0, 40.0), there, thread);
        hole["depth"] = json!("through");
        let fields = r.fields(50.0, 40.0, json!({"hole": hole.clone()}));
        let answer = command(&mut r.doc, fields);
        match then {
            Then::Used => {
                let answer = answer.unwrap();
                assert!(uids(&answer["holes"]).is_empty(), "{hole}: {answer}");
            }
            Then::Refused => {
                let error = answer.unwrap_err();
                assert!(error.contains("too wide for the hole chosen"), "{error}");
            }
            Then::Cut(key, value) => {
                let holes = uids(&answer.unwrap()["holes"]);
                assert_eq!(holes.len(), 4, "{hole}");
                for h in holes {
                    let d = feature_def(&r.doc, h);
                    if key == "thread" {
                        assert_eq!(d["thread"]["designation"], value, "{d}");
                    } else {
                        let value = value.as_f64().unwrap();
                        assert!(close(&number(&r.doc, &d[key]), value), "{d}");
                    }
                    // The wall a rivet nut grips is the hole's own.
                    if d["rivet_nut"].is_object() {
                        assert!(close(&number(&r.doc, &d["extent"]["depth"]), 2.0), "{d}");
                    }
                }
            }
        }
        all_ok(&r.doc);
    }
}

#[test]
fn an_imported_hole_of_a_threads_bore_takes_that_threads_screw() {
    let mut r = rig(5.5);
    r.doc.kernel().data_holds_bounds.set(true);
    let mut shape = MockShape::imported("part", 3);
    shape.bounds = Some(BoundingBox {
        min: [0.0; 3],
        max: [100.0, 80.0, 10.0],
    });
    let imported = r
        .doc
        .add_base_feature(BaseInput::new(vec![ImportBody {
            name: None,
            color: None,
            shape,
            face_colors: Vec::new(),
        }]))
        .unwrap();
    let body = imported.bodies[0].uid;
    // Its faces: a hole's wall, the top and another hole's wall.
    let faces = r.doc.body_shape(body).unwrap().faces.clone();
    let top = &faces[1];
    let plane = Plane {
        origin: [50.0, 40.0, 10.0],
        normal: [0.0, 0.0, 1.0],
    };
    let corners = [
        [0.0, 0.0, 10.0],
        [100.0, 0.0, 10.0],
        [100.0, 80.0, 10.0],
        [0.0, 80.0, 10.0],
    ];
    let kernel = r.doc.kernel();
    kernel.measures_selections.set(true);
    kernel
        .side_planes
        .borrow_mut()
        .insert(top.to_string(), plane);
    kernel.surfaces.borrow_mut().insert(
        top.to_string(),
        SurfaceGeometry::Plane {
            origin: plane.origin,
            normal: plane.normal,
        },
    );
    kernel.face_outlines.borrow_mut().insert(
        top.to_string(),
        (0..4)
            .map(|k| Curve3::Line {
                start: corners[k],
                end: corners[(k + 1) % 4],
            })
            .collect(),
    );
    for (wall, x) in [(&faces[0], 38.0), (&faces[2], 62.0)] {
        kernel.edge_curves.borrow_mut().insert(
            EdgeName::new(top.clone(), wall.clone()).to_string(),
            rim([x, 28.0, 10.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], 2.1),
        );
        kernel.face_cylinders.borrow_mut().insert(
            wall.to_string(),
            Cylinder {
                axis: Axis {
                    origin: [x, 28.0, 0.0],
                    direction: [0.0, 0.0, 1.0],
                },
                radius: 2.1,
                length: 10.0,
                internal: true,
            },
        );
        kernel
            .openings
            .borrow_mut()
            .push(([x - 2.1, 25.9], [x + 2.1, 30.1], None));
    }
    // By two of the bracket's holes.
    let mut more = screwed();
    more["holes"] = json!(["hole_1", "hole_2"]);
    more["at"] = json!({"occurrence": "", "point": [50.5, 28.0, 10.0], "snap": 4,
                        "geometry": {"body": body, "face": top}});
    let preview = r.preview(0.0, 0.0, more.clone());
    let holes = preview["holes"].as_array().unwrap();
    assert_eq!(holes.len(), 2, "{preview}");
    for h in holes {
        assert_eq!(h["existing"]["thread"], "M5", "{preview}");
        assert_eq!(h["existing"]["imported"], true, "{preview}");
        // The bracket's 4 mm and 1.5 times the thread's 5 mm.
        assert!(close(&h["screw_length"], 16.0), "{preview}");
    }
    let answer = r.mount(0.0, 0.0, more);
    assert!(uids(&answer["holes"]).is_empty(), "{answer}");
    assert_eq!(
        answer["hardware"].as_array().map(Vec::len),
        Some(2),
        "{answer}"
    );
}

#[test]
fn a_clearance_hole_gets_a_through_screw_and_its_nut() {
    let mut r = rig(5.5);
    // The test library with an M5 nut too.
    let mut parts = TestLibrary::new().parts.clone();
    let mut nut = parts[&("iso4762".to_owned(), V1.to_owned())].clone();
    nut.text = nut.text.replace("\"M5x16\"", "\"M5\"");
    nut.name = "Hexagon nut".to_owned();
    parts.insert(("iso4032".to_owned(), V1.to_owned()), nut);
    r.doc
        .set_link_resolver(Some(Arc::new(TestLibrary { parts })));
    r.drill(&square(50.0, 40.0), 5.5, None);
    for (nut, length, pieces) in [(false, 16.0, 1), (true, 25.0, 2)] {
        let mut more = screwed();
        more["hardware"]["nut"] = json!(nut);
        let preview = r.preview(50.0, 40.0, more);
        assert!(texts(&preview["warnings"]).is_empty(), "{preview}");
        for h in preview["holes"].as_array().unwrap() {
            assert!(h["existing"]["thread"].is_null(), "{preview}");
            // Through the bracket's 4 mm and the plate's 10, the nut's 4.7
            // and 2 beyond it.
            assert!(close(&h["screw_length"], length), "{preview}");
            assert_eq!(texts(&h["hardware"]).len(), pieces, "{preview}");
        }
    }
    let mut more = screwed();
    more["hardware"]["nut"] = json!(true);
    let answer = r.mount(50.0, 40.0, more);
    assert!(uids(&answer["holes"]).is_empty(), "{answer}");
    assert_eq!(
        answer["hardware"].as_array().map(Vec::len),
        Some(8),
        "{answer}"
    );
}

#[test]
fn a_blind_threaded_hole_limits_its_screw() {
    // 14 deep: the 16 mm screw ends 12 in it; 9 deep: no screw is so short.
    for (depth, length) in [(14.0, Some(16.0)), (9.0, None)] {
        let mut r = rig(5.5);
        r.set_height(20.0);
        r.drill_in(
            (20.0, Some(20.0 - depth)),
            &square(50.0, 40.0),
            M5_BORE,
            Some("M5"),
        );
        let preview = r.preview(50.0, 40.0, screwed());
        for h in preview["holes"].as_array().unwrap() {
            assert!(close(&h["existing"]["depth"], depth), "{preview}");
            assert_eq!(h["screw_length"].as_f64(), length, "{preview}");
            assert_eq!(
                texts(&h["hardware"]).len(),
                usize::from(length.is_some()),
                "{preview}"
            );
        }
        let said = texts(&preview["warnings"])
            .iter()
            .any(|w| w.contains("not deep enough for the screw"));
        assert_eq!(said, length.is_none(), "{preview}");
    }
}

#[test]
fn a_hole_that_is_there_and_takes_no_screw_says_why() {
    struct Case {
        /// The component's holes, and the ones that are there.
        own: f64,
        there: f64,
        thread: Option<&'static str>,
        blind: bool,
        /// Over the ISO 4762 screws.
        hardware: Value,
        why: &'static str,
    }
    let case = |own, there, thread, why| Case {
        own,
        there,
        thread,
        blind: false,
        hardware: json!({}),
        why,
    };
    let cases = [
        case(
            6.6,
            5.2,
            Some("M6x0.75"),
            "no screw of the list fits the thread",
        ),
        Case {
            hardware: json!({"size": "M5"}),
            ..case(
                6.6,
                5.0,
                Some("M6"),
                "has an M6 thread, which the chosen screw size does not fit",
            )
        },
        case(6.6, 6.65, Some("M8"), "too narrow for the M8 screw"),
        case(
            1.0,
            5.5,
            None,
            "no screw size fits the component's hole; it gets no screw",
        ),
        case(5.5, 4.0, None, "too narrow for an M5 screw"),
        Case {
            blind: true,
            ..case(5.5, 6.0, None, "has no thread and does not go through")
        },
        Case {
            hardware: json!({"nut": true}),
            ..case(5.5, 8.5, None, "is wider than the M5 nut")
        },
        Case {
            hardware: json!({"screw_part": {"library": "test-fasteners", "url": URL,
                                            "rev": "v1.0.0", "component": "screw6-seat"}}),
            ..case(
                6.6,
                M5_BORE,
                Some("M5"),
                "the chosen screw does not fit the hole that is there",
            )
        },
    ];
    for case in cases {
        let mut r = rig(case.own);
        let floor = case.blind.then_some(4.0);
        r.drill_in((10.0, floor), &square(50.0, 40.0), case.there, case.thread);
        let mut more = screwed();
        for (key, value) in case.hardware.as_object().unwrap() {
            more["hardware"][key] = value.clone();
        }
        let answer = r.mount(50.0, 40.0, more);
        let warnings = texts(&answer["warnings"]);
        // One for each hole, by its number.
        for k in 1..=4 {
            let hole = format!("Hole {k}: ");
            assert!(
                warnings
                    .iter()
                    .any(|w| w.starts_with(&hole) && w.contains(case.why)),
                "{hole}{}: {answer}",
                case.why
            );
        }
        assert!(uids(&answer["holes"]).is_empty(), "{answer}");
        assert_eq!(answer["hardware"], json!([]), "{}: {answer}", case.why);
    }
}
