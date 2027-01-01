// SPDX-License-Identifier: MIT
//! Ways of joining two profiles as real library parts (mitcad#7472) with
//! the mock kernel, on synthetic 20 x 20 profiles with a core bore: a screw
//! alone, a plate with its screw, a barrel in a hole across the profile and
//! a screw sunk from the far side. Where their parts and the holes of both
//! profiles are, what happens to them when the profiles change, one undo
//! step for each command, the refusals and warnings, and the cut list's
//! holes with the supplier's codes.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::thread::ThreadEnd;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::library::{LibraryConnection, LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{BomStructure, Document, ValueInput};
use mitcad_model_build::prelude::*;
use mitcad_model_build::{BuildItem, part_holes};
use mitcad_model_tests_support::test_library::*;

type V3 = [f64; 3];

/// How thick the lips of the test profile's slots are.
const LIP: f64 = 1.8;

/// Cores around a section's middle: whichever way it is turned, two of them
/// lie along the slot its end meets.
const AROUND: [[f64; 2]; 4] = [[10.0, 0.0], [-10.0, 0.0], [0.0, 10.0], [0.0, -10.0]];

/// A frame of a test design: its name, origin, z and x.
type Frame<'a> = (&'a str, V3, V3, V3);

/// Boxes standing on XY, each a body of its own: a corner and a size, the
/// heights as expressions; with `mount:` frames, and rows of `S`.
fn boxes(boxes: &[([f64; 2], [f64; 2], &str)], frames: &[Frame<'_>], rows: &[u32]) -> String {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "S", "expression": "12 mm"}),
    )
    .unwrap();
    for (corner, size, height) in boxes {
        doc.add_feature(
            &def(json!({"type": "box", "plane": "xy", "corner": corner,
                        "length": size[0], "width": size[1], "height": height,
                        "operation": "new_body"})),
            None,
        )
        .unwrap();
    }
    for (name, origin, z, x) in frames {
        fixed_frame(&mut doc, name, *origin, *z, *x);
    }
    if !rows.is_empty() {
        let rows: Vec<Value> = rows
            .iter()
            .map(|l| json!({"name": format!("M5x{l}"), "values": {"S": format!("{l} mm")}}))
            .collect();
        command(
            &mut doc,
            json!({"cmd": "set_configurations", "configurations": {
                "parameters": ["S"], "default": rows[0]["name"], "rows": rows}}),
        )
        .unwrap();
    }
    doc.recompute();
    doc.to_json()
}

/// An M5 screw in rows by its length, its head `head` across and 2.75 high,
/// held under its head along its shank.
fn screw(head: f64) -> Part {
    Part {
        text: boxes(
            &[
                ([-head / 2.0; 2], [head; 2], "2.75 mm"),
                ([-2.5; 2], [5.0; 2], "2.75 mm + S"),
            ],
            &[("seat", [0.0, 0.0, 2.75], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])],
            &[12, 16, 20, 25],
        ),
        build: None,
        part_number: String::new(),
        name: "Screw M5".to_owned(),
        designation: "Screw {config}".to_owned(),
    }
}

/// A connector's body `t` thick, its `seat` where it bears inside a slot's
/// lips and `mount_b` along the slot.
fn body(name: &str, t: &str) -> Part {
    let x = [1.0, 0.0, 0.0];
    Part {
        text: boxes(
            &[([-8.0, -5.0], [16.0, 10.0], t)],
            &[
                ("seat", [0.0; 3], [0.0, 0.0, -1.0], x),
                ("mount_b", [0.0; 3], [0.0, 0.0, 1.0], x),
            ],
            &[],
        ),
        build: Some(json!({
            "role": "connector",
            "systems": [{"type": "I", "slot": 5, "grid": 20}],
            "frames": [{"name": "seat", "kind": "end"}, {"name": "mount_b", "kind": "slot"}],
            "connector": {
                "junctions": ["L", "T"], "space": "end",
                "mates": [{"frame": "seat", "to": "end"}, {"frame": "mount_b", "to": "slot"}],
                "fasteners": [], "machining": []
            }
        })),
        part_number: name.to_owned(),
        name: name.to_owned(),
        designation: String::new(),
    }
}

/// The plate with a screw of its own, and a thread for it in the end.
fn tapped() -> Part {
    let mut plate = body("Tapped plate", "1 mm");
    let connector = &mut plate.build.as_mut().unwrap()["connector"];
    connector["fasteners"] = json!([{"frame": "mount_b",
        "screw": {"library": LIBRARY, "component": "button5", "config": "M5x12"}}]);
    connector["machining"] = json!([{"on": "a", "frame": "end",
        "hole": {"diameter": "4.2 mm", "depth": "15 mm", "thread": "M5"}}]);
    plate
}

/// A 20 x 20 profile I 5 with a core bore `bore` wide and slots on the
/// sides `open`, with the supplier's codes for its ends.
fn cored(name: &str, bore: f64, open: &[&str]) -> Part {
    let mut doc: Document<MockKernel> =
        Document::from_json(&profile_design(20.0, open), MockKernel::default()).unwrap();
    fixed_frame(
        &mut doc,
        "core",
        [0.0; 3],
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
    );
    doc.recompute();
    let mut build = profile_build("I", 5.0, 20.0, open);
    build["slot"] = json!({"depth": "6.35 mm", "opening": "5.2 mm", "inner_width": "11.2 mm",
                           "lip": format!("{LIP} mm")});
    build["frames"]
        .as_array_mut()
        .unwrap()
        .push(json!({"name": "core", "kind": "bore", "diameter": format!("{bore} mm")}));
    let access = |axis: &str| {
        json!([{"at": "side", "diameter": "4.5 mm", "through": true, "from_end": "10 mm",
                "axis": axis}])
    };
    build["machining_codes"] = json!([
        {"code": "M5", "name": "Thread M5",
         "holes": [{"at": "end", "diameter": "4.2 mm", "thread": "M5"}]},
        {"code": "D4,5", "name": "Access hole", "holes": access("x")},
        {"code": "D4,5V", "name": "Vertical access hole", "holes": access("y")},
        {"code": "D9 SSV mounted", "name": "Quick connector mounted", "mounted": true,
         "connection": "quick",
         "holes": [{"at": "side", "diameter": "9 mm", "from_end": "8.2 mm"}]}
    ]);
    Part {
        text: doc.to_json(),
        build: Some(build),
        part_number: name.to_owned(),
        name: name.to_owned(),
        designation: format!("{name} L={{L}}"),
    }
}

/// A 40 x 40 profile with a slot in the middle of each side and core bores
/// at `cores` of its section.
fn many_cored(name: &str, cores: &[[f64; 2]]) -> Part {
    let mut doc: Document<MockKernel> =
        Document::from_json(&profile_design(40.0, &ALL_SIDES), MockKernel::default()).unwrap();
    let mut build = profile_build("I", 5.0, 20.0, &ALL_SIDES);
    build["section"] = json!({"width": "40 mm", "height": "40 mm"});
    for (i, [x, y]) in cores.iter().enumerate() {
        let core = format!("core_{}", i + 1);
        fixed_frame(
            &mut doc,
            &core,
            [*x, *y, 0.0],
            [0.0, 0.0, -1.0],
            [1.0, 0.0, 0.0],
        );
        build["frames"]
            .as_array_mut()
            .unwrap()
            .push(json!({"name": core, "kind": "bore", "diameter": "4.3 mm"}));
    }
    doc.recompute();
    Part {
        text: doc.to_json(),
        build: Some(build),
        part_number: name.to_owned(),
        name: name.to_owned(),
        designation: format!("{name} L={{L}}"),
    }
}

/// The library's connections.
fn connections() -> Vec<Value> {
    let system = json!([{"type": "I", "slot": 5, "grid": 20}]);
    let of = |component: &str| json!({"library": LIBRARY, "component": component});
    let screw = |component: &str, row: &str| json!({"library": LIBRARY, "component": component, "config": row});
    let thread = json!({"on": "a", "frame": "end",
                        "hole": {"diameter": "4.2 mm", "depth": "15 mm", "thread": "M5"}});
    let access = json!({"on": "b", "frame": "slot",
                        "hole": {"diameter": "4.5 mm", "through": true}});
    vec![
        json!({"id": "direct", "name": "Direct", "systems": system, "junctions": ["L", "T"],
               "screws": [{"screw": screw("button5", "M5x12"), "seat": "lip"}],
               "machining": [thread, access]}),
        json!({"id": "wide", "name": "Wide head", "systems": system, "junctions": ["L", "T"],
               "screws": [{"screw": screw("wide5", "M5x12"), "seat": "lip"}],
               "machining": [thread, access]}),
        json!({"id": "standard", "name": "Standard", "systems": system, "junctions": ["L", "T"],
               "part": of("plate5"), "frame": "seat", "along": "mount_b",
               "screws": [{"screw": screw("button5", "M5x12"), "seat": "lip", "under": "1 mm"}],
               "machining": [thread, access]}),
        json!({"id": "quick", "name": "Quick", "systems": system, "junctions": ["L", "T"],
               "mountable": true, "part": of("barrel5"), "frame": "seat", "along": "mount_b",
               "machining": [{"on": "a", "frame": "side", "turn": "along", "from_seat": "10 mm",
                              "hole": {"diameter": "9 mm", "past_core": "4 mm"}}]}),
        json!({"id": "counterbored", "name": "Counterbored", "systems": system,
               "junctions": ["L", "T"],
               "screws": [{"screw": screw("button5", "M5x25"), "seat": "far"}],
               "machining": [thread, {"on": "b", "frame": "far", "hole": {
                   "diameter": "5.5 mm", "through": true,
                   "kind": {"type": "counterbore", "diameter": "10 mm"}}}]}),
    ]
}

/// The test library with its connections.
struct Library(TestLibrary);

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        self.0.library_source(request)
    }

    fn library_connection(&self, request: &LibraryRequest) -> Result<LibraryConnection, String> {
        connections()
            .into_iter()
            .find(|c| c["id"] == json!(request.component))
            .map(|definition| LibraryConnection {
                library: request.library.clone(),
                url: URL.to_owned(),
                rev: V1.to_owned(),
                definition,
            })
            .ok_or_else(|| format!("no connection {}", request.component))
    }
}

pub(super) fn design() -> Document<MockKernel> {
    let mut parts = TestLibrary::new().parts.clone();
    for (id, part) in [
        ("c20", cored("Cored 20", 4.3, &ALL_SIDES)),
        ("c20-bored", cored("Bored 20", 5.5, &ALL_SIDES)),
        ("c20-closed", cored("Closed 20", 4.3, &["y+", "y-"])),
        ("c40-four", many_cored("Four 40", &AROUND)),
        (
            "c40-five",
            many_cored("Five 40", &[&AROUND[..], &[[0.0, 0.0]]].concat()),
        ),
        ("button5", screw(9.5)),
        ("wide5", screw(12.0)),
        ("plate5", body("Plate", "1 mm")),
        ("barrel5", body("Barrel", "2 mm")),
        ("tapped5", tapped()),
    ] {
        parts.insert((id.to_owned(), V1.to_owned()), part);
    }
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library(TestLibrary { parts }))));
    doc
}

pub(super) fn way(id: &str) -> Value {
    json!({"library": LIBRARY, "url": URL, "rev": "v1.0.0", "id": id})
}

/// A post 500 long standing at `x`.
pub(super) fn post(doc: &mut Document<MockKernel>, x: f64) -> Value {
    first(doc, "c20", [x, 0.0, 0.0], 500.0)
}

/// A bar 200 long on a slot of a post, its near side `offset` up from the
/// post's end A, with more fields.
pub(super) fn bar(
    doc: &mut Document<MockKernel>,
    post: &Value,
    slot: &str,
    offset: f64,
    more: Value,
) -> Value {
    let part_of = derived(doc, component(post));
    let mut fields = json!({
        "part": part("c20"), "length": 200,
        "at": {"occurrence": post["occurrence"],
               "geometry": {"mount": format!("{part_of}:mount({slot})")}, "offset": offset},
    });
    for (name, value) in more.as_object().unwrap() {
        fields[name.as_str()] = value.clone();
    }
    let placed = place(doc, fields);
    all_ok(doc);
    placed
}

fn frame_of(doc: &Document<MockKernel>, c: ComponentUid, name: &str) -> Transform {
    let info = doc.part_info(c).unwrap();
    let at = doc.path_transform(&doc.placed_in_host(c).unwrap());
    at.after(
        info.mount(name)
            .unwrap_or_else(|| panic!("{} has no {name}", info.name)),
    )
}

/// The junction of two profiles.
pub(super) fn junction(doc: &Document<MockKernel>, a: &Value, b: &Value) -> String {
    let (a, b) = (component(a), component(b));
    doc.build_junctions(None)
        .into_iter()
        .find(|j| j.a.component == a && j.b.component == b)
        .unwrap_or_else(|| panic!("{a} does not meet {b}"))
        .id
}

pub(super) fn connect(
    doc: &mut Document<MockKernel>,
    junction: &str,
    more: Value,
) -> Result<Value, String> {
    let mut fields = json!({"cmd": "build_connect", "junction": junction});
    for (name, value) in more.as_object().unwrap() {
        fields[name.as_str()] = value.clone();
    }
    command(doc, fields)
}

/// A hole of a profile in the design: where it starts, the way it goes, its
/// diameter, depth (None: through), thread and counterbore.
#[derive(Debug, Clone, PartialEq)]
struct Hole {
    at: V3,
    way: V3,
    diameter: f64,
    depth: Option<f64>,
    thread: Option<String>,
    mouth: Option<[f64; 2]>,
}

fn hole(at: V3, way: V3, diameter: f64, depth: Option<f64>) -> Hole {
    Hole {
        at,
        way,
        diameter,
        depth,
        thread: None,
        mouth: None,
    }
}

/// The thread every screw of these connections goes into.
fn threaded(at: V3, way: V3) -> Hole {
    Hole {
        thread: Some("M5".to_owned()),
        ..hole(at, way, 4.2, Some(15.0))
    }
}

fn holes(doc: &Document<MockKernel>, profile: &Value) -> Vec<Hole> {
    let c = component(profile);
    let at = doc.path_transform(&doc.placed_in_host(c).unwrap());
    part_holes(doc, &doc.part_info(c).unwrap())
        .into_iter()
        .map(|h| Hole {
            at: at.apply_point(h.origin),
            way: at.apply_vector(h.direction),
            diameter: h.diameter,
            depth: h.depth,
            thread: h.thread,
            mouth: h.mouth.map(|(_, d, depth)| [d, depth]),
        })
        .collect()
}

#[track_caller]
fn assert_holes(what: &str, doc: &Document<MockKernel>, profile: &Value, wanted: &[Hole]) {
    let made = holes(doc, profile);
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let same = |a: &Hole, b: &Hole| {
        close(a.at, b.at)
            && close(a.way, b.way)
            && near(a.diameter, b.diameter)
            && match (a.depth, b.depth) {
                (Some(a), Some(b)) => near(a, b),
                (a, b) => a == b,
            }
            && a.thread == b.thread
            && match (a.mouth, b.mouth) {
                (Some(a), Some(b)) => near(a[0], b[0]) && near(a[1], b[1]),
                (a, b) => a == b,
            }
    };
    assert!(
        made.len() == wanted.len() && wanted.iter().all(|w| made.iter().any(|m| same(w, m))),
        "{what}: made {made:#?}, wanted {wanted:#?}"
    );
}

/// The parts that lead the connections, in the order they were made.
fn leads(doc: &Document<MockKernel>) -> Vec<ComponentUid> {
    doc.assembly()
        .components
        .iter()
        .filter(|c| c.build.as_ref().is_some_and(|b| b.connection.is_some()))
        .map(|c| c.uid)
        .collect()
}

fn warnings(answer: &Value) -> Vec<String> {
    // `build_edit` leaves them out when it has none.
    answer["warnings"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|w| w.as_str().unwrap().to_owned())
        .collect()
}

const X: V3 = [1.0, 0.0, 0.0];
const BACK: V3 = [-1.0, 0.0, 0.0];
const Y: V3 = [0.0, 1.0, 0.0];
const Z: V3 = [0.0, 0.0, 1.0];

/// The bar goes along +X from the post's side at x = 10, so its parts and
/// holes are worked out by hand from there: the lips end at 10 - 1.8.
#[test]
fn each_connection_has_its_parts_and_holes_at_a_corner_and_along_the_post() {
    for (offset, kind) in [(0.0, "L"), (100.0, "T")] {
        let z = offset + 10.0;
        let end = [10.0, 0.0, z];
        let through = hole(end, BACK, 4.5, None);
        let sunk = Hole {
            mouth: Some([10.0, 6.35]),
            ..hole([-10.0, 0.0, z], X, 5.5, None)
        };
        let barrel = hole([18.2, 0.0, z - 10.0], Z, 9.0, Some(14.0));
        for (id, lead_at, row, screw_at, of_bar, of_post) in [
            (
                "direct",
                8.2,
                Some("M5x12"),
                None,
                threaded(end, X),
                Some(&through),
            ),
            (
                "standard",
                8.2,
                None,
                Some(7.2),
                threaded(end, X),
                Some(&through),
            ),
            ("quick", 8.2, None, None, barrel.clone(), None),
            // Its head on the floor of the far slot: 20 - 6.35 from x = 10.
            (
                "counterbored",
                -3.65,
                Some("M5x25"),
                None,
                threaded(end, X),
                Some(&sunk),
            ),
        ] {
            let what = format!("{id} at the {kind}");
            let mut doc = design();
            let t = post(&mut doc, 0.0);
            let p = bar(&mut doc, &t, "slot_x+_1", offset, json!({}));
            let at = junction(&doc, &p, &t);
            assert_eq!(doc.build_junctions(None)[0].kind, kind);
            let depth = doc.undo_depth();
            let made = connect(&mut doc, &at, json!({"connection": way(id)}))
                .unwrap_or_else(|e| panic!("{what}: {e}"));
            all_ok(&doc);
            assert_eq!(warnings(&made), Vec::<String>::new(), "{what}");
            assert_eq!(doc.undo_depth(), depth + 1, "{what}");
            let lead = component(&made);
            let seat = frame_of(&doc, lead, "seat").translation;
            assert!(close(seat, [lead_at, 0.0, z]), "{what}: {seat:?}");
            let record = doc.part_info(lead).unwrap();
            assert_eq!(record.config().as_deref(), row, "{what}");
            let screws: Vec<V3> = record
                .record
                .adds
                .iter()
                .filter_map(|a| match a {
                    BuildItem::Component(c) => Some(frame_of(&doc, *c, "seat").translation),
                    BuildItem::Feature(_) => None,
                })
                .collect();
            assert_eq!(screws.len(), usize::from(screw_at.is_some()), "{what}");
            if let Some(x) = screw_at {
                assert!(close(screws[0], [x, 0.0, z]), "{what}: {screws:?}");
            }
            assert_holes(&what, &doc, &p, &[of_bar]);
            assert_holes(&what, &doc, &t, of_post.cloned().as_slice());
        }
    }
}

#[test]
fn two_cores_in_line_are_bored_each_from_its_own_side() {
    // The bar is 40 wide from z = 100: its cores on the slot are at 110 and
    // 130, a middle one at 120.
    let down: V3 = [0.0, 0.0, -1.0];
    let outer = [
        hole([18.2, 0.0, 100.0], Z, 9.0, Some(14.0)),
        hole([18.2, 0.0, 140.0], down, 9.0, Some(14.0)),
    ];
    for flip in [false, true] {
        let mut doc = design();
        let t = post(&mut doc, 0.0);
        let mut quick = way("quick");
        quick["flip"] = json!(flip);
        let more = json!({"part": part("c40-four"), "connection": quick});
        let p = bar(&mut doc, &t, "slot_x+_1", 100.0, more);
        assert_eq!(warnings(&p), Vec::<String>::new());
        assert_holes("two cores", &doc, &p, &outer);
        // Each barrel is turned with its hole.
        let mut ways: Vec<(f64, V3)> = leads(&doc)
            .into_iter()
            .map(|c| {
                let along = frame_of(&doc, c, "mount_b");
                (along.translation[2], along.apply_vector(X))
            })
            .collect();
        ways.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert!(
            ways.len() == 2 && close(ways[0].1, Z) && close(ways[1].1, down),
            "{ways:?}"
        );
    }
    // The way to a middle core is through another's hole: that is said.
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let more = json!({"part": part("c40-five"), "connection": way("quick")});
    let p = bar(&mut doc, &t, "slot_x+_1", 100.0, more);
    let said = warnings(&p);
    assert!(
        said.len() == 1 && said[0].contains("meets another hole inside"),
        "{said:?}"
    );
}

#[test]
fn the_holes_follow_a_profile_moved_turned_and_lengthened() {
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let quick = bar(
        &mut doc,
        &t,
        "slot_x+_1",
        100.0,
        json!({"connection": way("quick")}),
    );
    // On its end B: its length moves the end away from its origin.
    let direct = bar(
        &mut doc,
        &t,
        "slot_y+_1",
        300.0,
        json!({"flip": true, "connection": way("direct")}),
    );
    let mut edit = |answer: &Value, fields: Value| {
        let mut c = fields;
        c["cmd"] = json!("build_edit");
        c["component"] = answer["component"].clone();
        let edited = command(&mut doc, c).unwrap_or_else(|e| panic!("build_edit: {e}"));
        all_ok(&doc);
        assert_eq!(warnings(&edited), Vec::<String>::new(), "{edited}");
    };
    edit(&quick, json!({"at": {"offset": 200}}));
    edit(&quick, json!({"rotate": "90 deg"}));
    edit(&direct, json!({"at": {"offset": 350}}));
    edit(&direct, json!({"length": 260}));
    // Still along the post, whichever side of the bar that is now.
    assert_holes(
        "the barrel's",
        &doc,
        &quick,
        &[hole([18.2, 0.0, 200.0], Z, 9.0, Some(14.0))],
    );
    let end = [0.0, 10.0, 360.0];
    assert_holes("the thread", &doc, &direct, &[threaded(end, Y)]);
    assert_holes(
        "the access hole",
        &doc,
        &t,
        &[hole(end, [0.0, -1.0, 0.0], 4.5, None)],
    );
}

#[test]
fn another_connection_or_none_takes_its_own_parts_and_holes_in_one_step() {
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let p = bar(&mut doc, &t, "slot_x+_1", 100.0, json!({}));
    let bare = doc.to_json();
    let at = junction(&doc, &p, &t);
    connect(&mut doc, &at, json!({"connection": way("standard")})).unwrap();
    let standard = doc.to_json();
    let refused = connect(&mut doc, &at, json!({"connection": way("counterbored")})).unwrap_err();
    assert!(refused.contains("already connected"), "{refused}");
    let depth = doc.undo_depth();
    connect(
        &mut doc,
        &at,
        json!({"connection": way("counterbored"), "replace": true}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(leads(&doc).len(), 1);
    let of_post = holes(&doc, &t);
    assert_eq!(of_post.len(), 1, "{of_post:?}");
    assert_eq!(of_post[0].mouth, Some([10.0, 6.35]));
    let now = query(&doc, json!({"query": "build_junctions"}));
    assert_eq!(
        now["junctions"][0]["connection"]["id"],
        json!("counterbored"),
        "{now}"
    );
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(doc.to_json(), standard);
    connect(&mut doc, &at, json!({"disconnect": true})).unwrap();
    all_ok(&doc);
    assert_holes("none", &doc, &t, &[]);
    assert_holes("none", &doc, &p, &[]);
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(doc.to_json(), bare);
}

#[test]
fn a_hole_two_connections_need_stays_until_both_are_gone() {
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let one = bar(&mut doc, &t, "slot_x+_1", 100.0, json!({}));
    let two = bar(&mut doc, &t, "slot_x-_1", 100.0, json!({}));
    let features = doc.features().count();
    let [first, second] = [&one, &two].map(|p| junction(&doc, p, &t));
    connect(&mut doc, &first, json!({"connection": way("direct")})).unwrap();
    // The first one's bar covers the way in for the other's key.
    connect(&mut doc, &second, json!({"connection": way("direct")})).unwrap();
    all_ok(&doc);
    assert_eq!(holes(&doc, &t).len(), 1);
    connect(&mut doc, &first, json!({"disconnect": true})).unwrap();
    all_ok(&doc);
    assert_holes("the bar that went", &doc, &one, &[]);
    assert_holes(
        "the one left",
        &doc,
        &t,
        &[hole([-10.0, 0.0, 110.0], X, 4.5, None)],
    );
    connect(&mut doc, &second, json!({"disconnect": true})).unwrap();
    all_ok(&doc);
    assert_eq!(
        doc.features().count(),
        features,
        "a hole or its point stays"
    );
}

#[test]
fn a_bar_between_two_posts_is_connected_at_both_ends_when_asked() {
    for (both, wanted) in [(None, 2), (Some(false), 1)] {
        let mut doc = design();
        let t = post(&mut doc, 0.0);
        post(&mut doc, 220.0);
        let depth = doc.undo_depth();
        let mut more = json!({"connection": way("direct")});
        if let Some(both) = both {
            more["both_ends"] = json!(both);
        }
        let placed = bar(&mut doc, &t, "slot_x+_1", 100.0, more);
        assert_eq!(doc.undo_depth(), depth + 1);
        assert_eq!(placed["other_end"], json!(true), "{placed}");
        assert_eq!(leads(&doc).len(), wanted);
        let made = holes(&doc, &placed);
        assert!(
            made.iter().any(|h| close(h.at, [10.0, 0.0, 110.0])),
            "{made:?}"
        );
        assert_eq!(
            made.iter().any(|h| close(h.at, [210.0, 0.0, 110.0])),
            wanted == 2,
            "{made:?}"
        );
    }
}

#[test]
fn similar_junctions_are_connected_in_one_step() {
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let corner = bar(&mut doc, &t, "slot_x+_1", 0.0, json!({}));
    let along = [100.0, 200.0].map(|z| bar(&mut doc, &t, "slot_x+_1", z, json!({})));
    let at = along.each_ref().map(|p| junction(&doc, p, &t));
    let alike: Vec<String> = doc
        .similar_junctions(&at[0])
        .into_iter()
        .map(|j| j.id)
        .collect();
    assert_eq!(
        alike,
        at,
        "not the corner's {}",
        junction(&doc, &corner, &t)
    );
    let depth = doc.undo_depth();
    connect(
        &mut doc,
        &at[0],
        json!({"junctions": alike, "connection": way("quick")}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1);
    for (p, wanted) in [(&along[0], 1), (&along[1], 1), (&corner, 0)] {
        assert_eq!(holes(&doc, p).len(), wanted);
    }
}

#[test]
fn a_connection_the_profiles_cannot_take_is_refused_in_words() {
    let system_only = json!({"part": part("p20")});
    for (more, closed, why) in [
        (
            system_only,
            false,
            "has no core bore for the thread of Direct",
        ),
        (
            json!({"part": part("c20-bored")}),
            false,
            "is not the size the thread of Direct needs",
        ),
        (json!({"part": part("p40")}), false, "Direct does not fit"),
        (
            json!({}),
            true,
            "has no slot on the side the other profile meets",
        ),
    ] {
        let mut doc = design();
        let t = post(&mut doc, 0.0);
        let p = bar(&mut doc, &t, "slot_x+_1", 100.0, more);
        // The bar's far end on a side without a slot.
        let b = if closed {
            first(&mut doc, "c20-closed", [220.0, 0.0, 0.0], 500.0)
        } else {
            t
        };
        let at = junction(&doc, &p, &b);
        let before = doc.to_json();
        let refused = connect(&mut doc, &at, json!({"connection": way("direct")})).unwrap_err();
        assert!(refused.contains(why), "{refused}");
        assert_eq!(doc.to_json(), before, "a refusal must leave the design");
    }
}

#[test]
fn a_profile_that_no_longer_takes_its_connection_says_so_and_keeps_it() {
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let p = bar(
        &mut doc,
        &t,
        "slot_x+_1",
        100.0,
        json!({"connection": way("direct")}),
    );
    let edited = command(
        &mut doc,
        json!({"cmd": "build_edit", "component": p["component"], "tilt": "30 deg"}),
    )
    .unwrap();
    let said = warnings(&edited).join(" / ");
    assert!(
        said.contains("stays as it was") && said.contains("is not square: Direct needs"),
        "{said}"
    );
    assert_eq!(leads(&doc).len(), 1);
    // Placed where it cannot be connected: the profile alone, and why.
    let slanted = bar(
        &mut doc,
        &t,
        "slot_x-_1",
        300.0,
        json!({"tilt": "30 deg", "connection": way("direct")}),
    );
    let said = warnings(&slanted).join(" / ");
    assert!(
        said.contains("are not connected: ") && said.contains("is not square"),
        "{said}"
    );
    assert_eq!(leads(&doc).len(), 1);
}

#[test]
fn what_is_in_the_way_is_a_warning_with_its_place() {
    let covered = |doc: &mut Document<MockKernel>| {
        post(doc, -20.0);
    };
    let crossed = |doc: &mut Document<MockKernel>| {
        let t = component_named(doc, "Cored 20 L=500");
        bar(
            doc,
            &t,
            "slot_y+_1",
            100.0,
            json!({"connection": way("direct")}),
        );
    };
    type Before<'a> = &'a dyn Fn(&mut Document<MockKernel>);
    let nothing: Before<'_> = &|_| {};
    for (before, id, why, at) in [
        (
            &covered as Before<'_>,
            "direct",
            "covers the hole the key goes in by",
            [-10.0, 0.0, 110.0],
        ),
        (
            &crossed as Before<'_>,
            "direct",
            "A hole of the connection meets another hole inside",
            [10.0, 0.0, 110.0],
        ),
        (
            nothing,
            "wide",
            "The screw's head does not fit in the slot of",
            [8.2, 0.0, 110.0],
        ),
    ] {
        let mut doc = design();
        let t = post(&mut doc, 0.0);
        before(&mut doc);
        let p = bar(&mut doc, &t, "slot_x+_1", 100.0, json!({}));
        let made = {
            let at = junction(&doc, &p, &t);
            connect(&mut doc, &at, json!({"connection": way(id)})).unwrap()
        };
        let notice = made["notices"]
            .as_array()
            .unwrap_or_else(|| panic!("no notices: {made}"))
            .iter()
            .find(|n| n["message"].as_str().unwrap().contains(why))
            .unwrap_or_else(|| panic!("no '{why}': {made}"));
        let point: V3 = serde_json::from_value(notice["places"][0]["at"].clone())
            .unwrap_or_else(|e| panic!("{e}: {notice}"));
        assert!(close(point, at), "{notice}");
        // Made all the same.
        assert!(leads(&doc).contains(&component(&made)));
    }
}

/// A placed profile's answer again, by its name.
fn component_named(doc: &Document<MockKernel>, name: &str) -> Value {
    let info = doc
        .build_parts_info()
        .into_iter()
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no {name}"));
    let path = doc.placed_in_host(info.component).unwrap();
    json!({"component": info.component, "occurrence": path.last().unwrap()})
}

#[test]
fn a_frame_s_joints_take_one_connection_or_name_what_does_not() {
    let mut doc = design();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.add_rectangle(
        sketch,
        [0.0, 0.0],
        &ValueInput::Number(500.0),
        &ValueInput::Number(300.0),
    )
    .unwrap();
    let frame = place(
        &mut doc,
        json!({"part": part("c20"),
               "lines": {"curves": [{"sketch": sketch}], "corners": "butt"}}),
    );
    all_ok(&doc);
    let lead = frame["members"][0].clone();
    let mut edit = |fields: Value| {
        let mut c = fields;
        c["cmd"] = json!("build_edit");
        c["component"] = lead.clone();
        c["set"] = json!(true);
        let depth = doc.undo_depth();
        let edited = command(&mut doc, c).unwrap_or_else(|e| panic!("build_edit: {e}"));
        all_ok(&doc);
        assert_eq!(doc.undo_depth(), depth + 1);
        (leads(&doc).len(), warnings(&edited))
    };
    let (made, said) = edit(json!({"connection": way("quick")}));
    assert_eq!((made, said), (4, Vec::new()));
    let (left, said) = edit(json!({"connection": null}));
    assert_eq!((left, said), (0, Vec::new()));
    // Mitered: no end is square.
    let (made, said) = edit(json!({"corners": "mitre", "connection": way("quick")}));
    assert_eq!(made, 0);
    assert_eq!(said.len(), 4, "{said:?}");
    assert!(
        said.iter().all(|s| s.contains(" are not connected: ")),
        "{said:?}"
    );
}

/// A connector component goes on the end that meets, not on end A.
#[test]
fn a_connector_on_a_profile_s_end_b_stands_on_that_end() {
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let p = bar(&mut doc, &t, "slot_x+_1", 100.0, json!({"flip": true}));
    let at = junction(&doc, &p, &t);
    let made = connect(&mut doc, &at, json!({"part": part("plate5")})).unwrap();
    all_ok(&doc);
    let plate = component(&made);
    let seat = frame_of(&doc, plate, "seat").translation;
    assert!(close(seat, [10.0, 0.0, 110.0]), "{seat:?}");
    let along = frame_of(&doc, plate, "mount_b").apply_vector(X);
    assert!(along[2].abs() > 1.0 - 1e-6, "across the slot: {along:?}");
}

/// A connector replaced by one of the same source of the design, as the
/// panel does for another Flip or Slot: the source has no other part.
#[test]
fn a_connector_is_replaced_by_one_of_its_own_source() {
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let p = bar(&mut doc, &t, "slot_x+_1", 100.0, json!({}));
    let at = junction(&doc, &p, &t);
    let first = connect(&mut doc, &at, json!({"part": part("plate5")})).unwrap();
    let one = doc.to_json();
    let source = |doc: &Document<MockKernel>| {
        doc.state()
            .library_sources
            .find(LIBRARY, "plate5", V1)
            .expect("the plate's source")
    };
    let id = source(&doc);
    let depth = doc.undo_depth();
    let again = connect(
        &mut doc,
        &at,
        json!({"part": {"source": id.to_string()}, "replace": true}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(source(&doc), id);
    let old = component(&first);
    let now: Vec<ComponentUid> = doc
        .build_junctions(None)
        .into_iter()
        .filter(|j| j.id == at)
        .flat_map(|j| j.connectors)
        .collect();
    assert_eq!(now, [component(&again)], "it was {old}");
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(doc.to_json(), one);
}

#[test]
fn the_cut_list_has_every_hole_and_the_supplier_s_code_for_each_end() {
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let direct = json!({"connection": way("direct")});
    // The post: an access hole at end A along X, one at end B along Y (the
    // vertical one), and one farther in, which no code has.
    let thread = bar(&mut doc, &t, "slot_x+_1", 0.0, direct.clone());
    let part_of = derived(&doc, component(&t));
    bar(
        &mut doc,
        &t,
        "slot_y+_1",
        0.0,
        json!({"connection": way("direct"),
               "at": {"occurrence": t["occurrence"], "from": "b", "offset": 0,
                      "geometry": {"mount": format!("{part_of}:mount(slot_y+_1)")}}}),
    );
    bar(&mut doc, &t, "slot_x+_1", 300.0, direct);
    // The user's own.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "component": t["component"],
               "def": {"type": "hole", "diameter": 3.2,
                       "placement": {"type": "plane", "points": [[0, 10, 240]],
                                     "plane": {"mount": format!("{part_of}:mount(slot_y+_1)")}},
                       "extent": {"type": "distance", "depth": 5}}}),
    )
    .unwrap();
    all_ok(&doc);
    let list = query(&doc, json!({"query": "build_cut_list"}));
    let row = |p: &Value| {
        list["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["components"]
                    .as_array()
                    .unwrap()
                    .contains(&p["component"])
            })
            .cloned()
            .unwrap_or_else(|| panic!("no row: {list}"))
    };
    let of_post = row(&t);
    let machining = of_post["machining"].as_array().unwrap();
    assert_eq!(machining.len(), 4, "{of_post}");
    let of = |end: &str| {
        let code = &of_post["codes"][end];
        let own: Vec<f64> = code["own"]
            .as_array()
            .unwrap()
            .iter()
            .map(|i| {
                let hole = &machining[usize::try_from(i.as_u64().unwrap()).unwrap()];
                assert_eq!(hole["place"]["end"], json!(end), "{hole}");
                hole["place"]["from_end"].as_f64().unwrap()
            })
            .collect();
        (code["code"].clone(), own)
    };
    assert_eq!(of("a"), (json!("D4,5"), vec![240.0]), "{of_post}");
    assert_eq!(of("b"), (json!("D4,5V"), vec![190.0]), "{of_post}");
    let own: Vec<&Value> = machining
        .iter()
        .filter(|m| m["own"] == json!(true))
        .collect();
    assert_eq!(own.len(), 1, "{of_post}");
    assert_eq!(
        (
            &own[0]["diameter"],
            &own[0]["depth"],
            &own[0]["place"]["side"]
        ),
        (&json!(3.2), &json!(5.0), &json!("y+")),
    );
    let ends = row(&thread)["codes"].clone();
    assert_eq!(
        (&ends["a"]["code"], &ends["b"]),
        (&json!("M5"), &Value::Null)
    );
}

/// Mounted: the profile's code orders the connector, so nothing else does.
/// Bought apart its hole has no code of its own, and no near one is given.
#[test]
fn a_connector_delivered_mounted_is_in_the_profile_s_code_and_not_ordered_again() {
    let mut doc = design();
    let t = post(&mut doc, 0.0);
    let mut mounted = way("quick");
    mounted["mounted"] = json!(true);
    for (offset, connection, code, structure) in [
        (
            100.0,
            mounted,
            json!("D9 SSV mounted"),
            BomStructure::Reference,
        ),
        (200.0, way("quick"), Value::Null, BomStructure::Purchased),
    ] {
        let p = bar(
            &mut doc,
            &t,
            "slot_x+_1",
            offset,
            json!({"connection": connection}),
        );
        let list = query(&doc, json!({"query": "build_cut_list"}));
        let row = list["rows"]
            .as_array()
            .unwrap()
            .iter()
            .find(|r| r["components"] == json!([p["component"]]))
            .unwrap_or_else(|| panic!("no row of its own: {list}"));
        let end = &row["codes"]["a"];
        assert_eq!(end["code"], code, "{row}");
        let work = if code.is_null() {
            json!([0])
        } else {
            json!([])
        };
        assert_eq!(end["own"], work, "{row}");
        let lead = *leads(&doc).last().unwrap();
        assert_eq!(doc.bom_structure(lead, None), structure);
    }
}

/// Makes two sides of a profile's body the wall of its core bore, `width`
/// wide and `length` long from end A: pieces, one of them off the centre as
/// far as a supplier draws it.
fn bored(doc: &Document<MockKernel>, profile: &Value, width: f64, length: f64) {
    let body = BodyUid::new(derived(doc, component(profile)), 0);
    let walls: Vec<String> = doc
        .body_shape(body)
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .filter(|name| name.contains("side"))
        .take(2)
        .collect();
    let kernel = doc.kernel();
    for (wall, beside) in walls.into_iter().zip([0.0, 0.02]) {
        kernel
            .listed_surfaces
            .borrow_mut()
            .insert(wall.clone(), "cylinder".to_owned());
        kernel.face_cylinders.borrow_mut().insert(
            wall,
            Cylinder {
                axis: Axis {
                    origin: [beside, 0.0, 0.0],
                    direction: Z,
                },
                radius: width / 2.0,
                length,
                internal: true,
            },
        );
    }
}

/// The Thread features of a profile, with their depth and the end of the
/// bore they are measured from.
fn wall_threads(doc: &Document<MockKernel>, profile: &Value) -> Vec<(f64, ThreadEnd)> {
    doc.features()
        .filter(|f| f.component == component(profile))
        .filter_map(|f| match &f.def {
            FeatureDef::Thread(t) => {
                assert_eq!(t.faces.len(), 2, "on both pieces of the bore");
                let length = t.length.and_then(|l| doc.parameters().value(l));
                Some((length.unwrap(), t.location))
            }
            _ => None,
        })
        .collect()
}

/// A core bore as wide as M5's drill leaves a Hole feature nothing to cut
/// (mitcad#8176): the thread is on its wall, and is planned, listed, moved
/// and taken away as the drilled hole.
#[test]
fn a_core_as_wide_as_the_drill_takes_the_thread_on_its_wall() {
    // M5 is bored 4.134 wide. The profile lists 4.3 for its core, and the
    // drawn one may be wider, up to the thread.
    for (width, on_wall) in [(4.0, false), (4.2, true), (4.6, true), (5.1, false)] {
        let mut doc = design();
        let t = post(&mut doc, 0.0);
        // On its end B: its length moves the end away from its origin.
        let p = bar(&mut doc, &t, "slot_x+_1", 100.0, json!({"flip": true}));
        let bare = doc.to_json();
        let at = junction(&doc, &p, &t);
        let end = [10.0, 0.0, 110.0];
        // Made with a hole, as designs saved before have it, and the same
        // connection chosen again.
        connect(&mut doc, &at, json!({"connection": way("direct")})).unwrap();
        assert!(wall_threads(&doc, &p).is_empty(), "{width}");
        bored(&doc, &p, width, 200.0);
        let again = json!({"connection": way("direct"), "replace": true});
        connect(&mut doc, &at, again).unwrap();
        all_ok(&doc);
        let wanted = if on_wall {
            vec![(15.0, ThreadEnd::HighEnd)]
        } else {
            Vec::new()
        };
        assert_eq!(wall_threads(&doc, &p), wanted, "{width}");
        assert_holes("the thread", &doc, &p, &[threaded(end, X)]);
        let list = query(&doc, json!({"query": "build_cut_list"}));
        let rows = list["rows"].as_array().unwrap();
        let row = rows
            .iter()
            .find(|r| r["components"] == json!([p["component"]]))
            .unwrap_or_else(|| panic!("no row of its own: {list}"));
        assert_eq!(row["codes"]["b"]["code"], json!("M5"), "{row}");
        assert_eq!(row["features"], json!(0), "{row}");
        // Longer: the bore's end B moves, the thread with it.
        bored(&doc, &p, width, 260.0);
        let longer = json!({"cmd": "build_edit", "component": p["component"], "length": 260});
        command(&mut doc, longer).unwrap();
        assert_eq!(wall_threads(&doc, &p), wanted, "{width}");
        assert_holes("longer", &doc, &p, &[threaded(end, X)]);
        command(&mut doc, json!({"cmd": "undo"})).unwrap();
        connect(&mut doc, &at, json!({"disconnect": true})).unwrap();
        assert_holes("none", &doc, &p, &[]);
        assert!(wall_threads(&doc, &p).is_empty(), "{width}");
        for _ in 0..3 {
            command(&mut doc, json!({"cmd": "undo"})).unwrap();
        }
        assert_eq!(doc.to_json(), bare);
        // The profile's own end machining, at both ends.
        bored(&doc, &p, width, 200.0);
        let tapped = |end: &str| json!({"end": end, "hole": {"diameter": 4.2, "depth": 12.0, "thread": "M5"}});
        let mut machine = |fields: Value| {
            let mut edit = json!({"cmd": "build_edit", "component": p["component"]});
            for (name, value) in fields.as_object().unwrap() {
                edit[name.as_str()] = value.clone();
            }
            command(&mut doc, edit).unwrap();
            let parts = query(&doc, json!({"query": "build_parts"}));
            let part = parts["parts"]
                .as_array()
                .unwrap()
                .iter()
                .find(|part| part["component"] == p["component"])
                .unwrap();
            (part["machining"].clone(), wall_threads(&doc, &p))
        };
        let both = json!([tapped("a"), tapped("b")]);
        let (listed, made) = machine(json!({"machining": both}));
        assert_eq!(listed, both, "{width}");
        let wanted = if on_wall {
            vec![(12.0, ThreadEnd::LowEnd), (12.0, ThreadEnd::HighEnd)]
        } else {
            Vec::new()
        };
        assert_eq!(made, wanted, "{width}");
        let (listed, made) = machine(json!({"machining": []}));
        assert_eq!((listed, made), (json!([]), Vec::new()), "{width}");
    }
}

/// A connector placed without its end machining gets its thread with its
/// fasteners: the cut list tells one on the bore's wall as a drilled one.
#[test]
fn a_connector_s_thread_made_with_its_fasteners_is_listed() {
    for (width, on_wall) in [(4.0, false), (4.2, true)] {
        let mut doc = design();
        let t = post(&mut doc, 0.0);
        let p = bar(&mut doc, &t, "slot_x+_1", 100.0, json!({"flip": true}));
        bored(&doc, &p, width, 200.0);
        let at = junction(&doc, &p, &t);
        let bare = json!({"part": part("tapped5"), "fasteners": false, "machining": false});
        let plate = component(&connect(&mut doc, &at, bare).unwrap());
        assert_holes("without", &doc, &p, &[]);
        // Again: the thread that it has stays the only one.
        for what in ["fasteners on", "on again"] {
            let edit =
                json!({"cmd": "build_edit", "component": plate.to_string(), "fasteners": true});
            command(&mut doc, edit).unwrap();
            all_ok(&doc);
            assert_eq!(wall_threads(&doc, &p).len(), usize::from(on_wall), "{what}");
            assert_holes(what, &doc, &p, &[threaded([10.0, 0.0, 110.0], X)]);
            let list = query(&doc, json!({"query": "build_cut_list"}));
            let row = list["rows"]
                .as_array()
                .unwrap()
                .iter()
                .find(|r| r["components"] == json!([p["component"]]))
                .unwrap_or_else(|| panic!("no row of its own: {list}"));
            assert_eq!(row["codes"]["b"]["code"], json!("M5"), "{width}: {row}");
            assert_eq!(row["features"], json!(0), "{width}: {row}");
        }
    }
}
