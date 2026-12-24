// SPDX-License-Identifier: MIT
//! A slot connector's side and slot (mitcad#3654) with the mock kernel: a
//! bracket whose side wall lies on one edge comes out the same way at a
//! corner whichever profile was placed first, at coincident ends and at a
//! butt, its wall towards the middle of a side with two slots, else the
//! canonical way across the side (+Z, else +Y, else +X). Flip puts the wall
//! on the other edge and Flip again back, undo restoring it, and
//! `build_parts` says which way it is (mitcad#6326); Slot 1, Slot 2
//! and Each put it on those slot frames (Each one connector on each, in one
//! undo step); slots are counted by number with ten or more on a side; a
//! connector edited with Flip and Slot keeps them through a save, a reopen
//! and `build_upgrade`; a nut stays on its connector's frame when it flips;
//! a bracket's fasteners go into its holes over the slots (mitcad#3653)
//! wherever Flip and Slot put it.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ValueInput;
use mitcad_model::features::{FeatureDef, GeomRef, SketchPlane};
use mitcad_model::ids::ComponentUid;
use mitcad_model::internal::build::{dot, moved_box, parts, sub};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::*;

/// Geometric comparisons allow a nanometre.
const EPS: f64 = 1e-6;

/// Eleven slots on the x+ side of a 30 x 120 profile, 10 apart: by number
/// `slot_x+_1` at y = -50 to `slot_x+_11` at y = 50 (by name `_10` and
/// `_11` sort before `_2`).
const ELEVEN: [(&str, f64); 11] = [
    ("x+", -50.0),
    ("x+", -40.0),
    ("x+", -30.0),
    ("x+", -20.0),
    ("x+", -10.0),
    ("x+", 0.0),
    ("x+", 10.0),
    ("x+", 20.0),
    ("x+", 30.0),
    ("x+", 40.0),
    ("x+", 50.0),
];

/// A bracket of two plates 4 mm thick and 17 wide (y from -8.5 to 8.5),
/// legs 38 long, arm a on z = 0 along +X and arm b on x = 0 along +Z, and a
/// side wall 2 thick on one edge only (y from -10.5 to -8.5, 20 by 20 in
/// the corner), each a body of its own so that the mock kernel keeps them;
/// its frames as `bracket30`'s, 19 from the corner; with `holes`, two hole
/// frames on each leg's centre line, 11 and 27 from the corner
/// (`mount_a_hole_1`, `mount_a_hole_2`, `mount_b_hole_1`, `mount_b_hole_2`).
fn wall_bracket_design(holes: bool) -> String {
    let mut doc = Document::new(MockKernel::default());
    for (corner, size, height) in [
        ([0.0, -8.5], [38.0, 17.0], 4.0),
        ([0.0, -8.5], [4.0, 17.0], 38.0),
        ([0.0, -10.5], [20.0, 2.0], 20.0),
    ] {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(
                sketch,
                corner,
                &ValueInput::Number(size[0]),
                &ValueInput::Number(size[1]),
            )
            .unwrap()
            .region;
        doc.add_feature(
            &def(
                json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                        "extent": {"type": "distance", "distance": height},
                        "operation": "new_body"}),
            ),
            None,
        )
        .unwrap();
    }
    fixed_frame(
        &mut doc,
        "mount_a",
        [19.0, 0.0, 0.0],
        [0.0, 0.0, -1.0],
        [1.0, 0.0, 0.0],
    );
    fixed_frame(
        &mut doc,
        "mount_b",
        [0.0, 0.0, 19.0],
        [-1.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
    );
    if holes {
        for (n, along) in [(1, 11.0), (2, 27.0)] {
            fixed_frame(
                &mut doc,
                &format!("mount_a_hole_{n}"),
                [along, 0.0, 0.0],
                [0.0, 0.0, -1.0],
                [1.0, 0.0, 0.0],
            );
            fixed_frame(
                &mut doc,
                &format!("mount_b_hole_{n}"),
                [0.0, 0.0, along],
                [-1.0, 0.0, 0.0],
                [0.0, 0.0, 1.0],
            );
        }
    }
    doc.recompute();
    doc.to_json()
}

/// The hole frames of the wall bracket with holes.
const HOLES: [&str; 4] = [
    "mount_a_hole_1",
    "mount_a_hole_2",
    "mount_b_hole_1",
    "mount_b_hole_2",
];

/// The wall bracket with holes (mitcad#3653): a T-nut and a screw in each
/// of its leg's holes over a slot.
fn holed_wall_bracket() -> Part {
    let mut frames = vec![
        json!({"name": "mount_a", "kind": "face"}),
        json!({"name": "mount_b", "kind": "face"}),
    ];
    frames.extend(
        HOLES
            .iter()
            .map(|n| json!({"name": n, "kind": "hole", "diameter": "6.6 mm"})),
    );
    let fastener = |face: &str| {
        json!({"frame": face,
               "frames": [format!("{face}_hole_1"), format!("{face}_hole_2")],
               "nut": {"library": LIBRARY, "component": "tnut8"},
               "screw": {"library": "test-fasteners", "component": "screw6"}})
    };
    Part {
        text: wall_bracket_design(true),
        build: Some(json!({
            "role": "connector",
            "systems": [{"type": "B", "slot": 8}],
            "frames": frames,
            "connector": {
                "junctions": ["L", "T"],
                "space": "inner_corner",
                "mates": [{"frame": "mount_a", "to": "slot"},
                          {"frame": "mount_b", "to": "slot"}],
                "fasteners": [fastener("mount_a"), fastener("mount_b")]
            }
        })),
        part_number: "WB30H".to_owned(),
        name: "Wall bracket B8 with holes".to_owned(),
        designation: String::new(),
    }
}

/// The test library with the wall bracket (`wall-bracket`, no fasteners;
/// `wall-bracket-holes`, a nut and a screw in each hole over a slot) and
/// a 30 x 120 profile with eleven slots on its x+ side (`p11`).
fn library() -> Arc<TestLibrary> {
    let mut library = TestLibrary {
        parts: TestLibrary::new().parts.clone(),
    };
    library.parts.insert(
        ("wall-bracket-holes".to_owned(), V1.to_owned()),
        holed_wall_bracket(),
    );
    library.parts.insert(
        ("wall-bracket".to_owned(), V1.to_owned()),
        Part {
            text: wall_bracket_design(false),
            build: Some(json!({
                "role": "connector",
                "systems": [{"type": "B", "slot": 8}],
                "frames": [{"name": "mount_a", "kind": "face"},
                           {"name": "mount_b", "kind": "face"}],
                "connector": {
                    "junctions": ["L", "T"],
                    "space": "inner_corner",
                    "mates": [{"frame": "mount_a", "to": "slot"},
                              {"frame": "mount_b", "to": "slot"}],
                    "fasteners": []
                }
            })),
            part_number: "WB30".to_owned(),
            name: "Wall bracket B8".to_owned(),
            designation: String::new(),
        },
    );
    library.parts.insert(
        ("p11".to_owned(), V1.to_owned()),
        Part {
            text: slotted_design(30.0, 120.0, &ELEVEN),
            build: Some(slotted_build(30.0, 30.0, 120.0, &ELEVEN)),
            part_number: "P30X120_11".to_owned(),
            name: "Profile 30x120 B8".to_owned(),
            designation: "Profile 30x120 B8 L={L}".to_owned(),
        },
    );
    Arc::new(library)
}

/// A design with that library.
fn new_design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library()));
    doc.kernel().box_faces.set(true);
    doc
}

/// Places a profile of the library `length` long from `point` along
/// `direction` (lying, it rests on the plane through `point`).
fn grounded(
    doc: &mut Document<MockKernel>,
    name: &str,
    point: [f64; 3],
    direction: [f64; 3],
    length: f64,
) -> ComponentUid {
    component(&place(
        doc,
        json!({"part": part(name), "at": {"point": point, "direction": direction},
               "length": length}),
    ))
}

/// A corner of 30 x 30 profiles at coincident ends: T standing from the
/// origin 1000 long, Q lying along +Y 400 long, its end A on T's end B at
/// z = 1000 (its axis there: lying, it rests on z = 985). Placed T first or
/// Q first; the newer is the junction's profile a. Returns the design, T
/// and Q.
fn coincident(t_first: bool) -> (Document<MockKernel>, [ComponentUid; 2]) {
    let mut doc = new_design();
    let place_t =
        |doc: &mut Document<MockKernel>| grounded(doc, "p30", [0.0; 3], [0.0, 0.0, 1.0], 1000.0);
    let place_q = |doc: &mut Document<MockKernel>| {
        grounded(doc, "p30", [0.0, 0.0, 985.0], [0.0, 1.0, 0.0], 400.0)
    };
    let (t, q) = if t_first {
        let t = place_t(&mut doc);
        (t, place_q(&mut doc))
    } else {
        let q = place_q(&mut doc);
        (place_t(&mut doc), q)
    };
    all_ok(&doc);
    (doc, [t, q])
}

/// A corner on a side with slots: Q a 60 x 60 lying along +X 400 long,
/// placed first, its end A on T's end B at z = 1000; T a `profile`
/// standing from the origin, the junction's profile a. A 60 x 60 T (two
/// slots 15 either side of each side's middle) has its x+ side at x = 30,
/// `slot_x+_1` at y = -15 and `slot_x+_2` at y = 15; `p11` its x+ side at
/// x = 15 with eleven slots.
fn two_slot(profile: &str) -> (Document<MockKernel>, [ComponentUid; 2]) {
    let mut doc = new_design();
    let q = grounded(&mut doc, "p60", [0.0, 0.0, 970.0], [1.0, 0.0, 0.0], 400.0);
    let t = grounded(&mut doc, profile, [0.0; 3], [0.0, 0.0, 1.0], 1000.0);
    all_ok(&doc);
    (doc, [t, q])
}

/// The only junction's id.
fn only_junction(doc: &Document<MockKernel>) -> String {
    let junctions = doc.build_junctions(None);
    assert_eq!(junctions.len(), 1, "{junctions:?}");
    assert_eq!(junctions[0].kind, "L", "{junctions:?}");
    junctions[0].id.clone()
}

/// `build_connect` with these fields; all features succeed.
fn connect(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut fields = fields;
    fields["cmd"] = json!("build_connect");
    let answer = command(doc, fields).unwrap_or_else(|e| panic!("build_connect: {e}"));
    all_ok(doc);
    answer
}

/// `build_edit` with these fields; all features succeed.
fn edit(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut fields = fields;
    fields["cmd"] = json!("build_edit");
    let answer = command(doc, fields).unwrap_or_else(|e| panic!("build_edit: {e}"));
    all_ok(doc);
    answer
}

/// A component's placement in the design.
fn world(doc: &Document<MockKernel>, c: ComponentUid) -> Transform {
    let path = doc.placed_in_host(c).unwrap();
    doc.host_placement().after(&doc.path_transform(&path))
}

/// A component's body box in the design.
fn world_box(doc: &Document<MockKernel>, c: ComponentUid) -> BoundingBox {
    moved_box(&doc.part_bounds(c).unwrap(), &world(doc, c))
}

/// Whether box `inner` lies in box `outer`.
fn within(inner: &BoundingBox, outer: &BoundingBox) -> bool {
    (0..3).all(|i| inner.min[i] >= outer.min[i] - EPS && inner.max[i] <= outer.max[i] + EPS)
}

fn same(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= EPS)
}

/// Asserts a component's box.
fn check_box(
    doc: &Document<MockKernel>,
    c: ComponentUid,
    min: [f64; 3],
    max: [f64; 3],
    what: &str,
) {
    let b = world_box(doc, c);
    assert!(
        same(b.min, min) && same(b.max, max),
        "{what}: {b:?}, not {min:?} to {max:?}"
    );
}

/// A vector of a preview's json.
fn json_vector(preview: &Value, key: &str) -> [f64; 3] {
    let v = preview[key]
        .as_array()
        .unwrap_or_else(|| panic!("{key} in {preview}"));
    [0, 1, 2].map(|i| v[i].as_f64().unwrap())
}

/// The frames a connector's joint joins: its own and the profile's.
fn joined(doc: &Document<MockKernel>, c: ComponentUid) -> (String, String) {
    let joint = doc
        .assembly()
        .component(c)
        .and_then(|c| c.build.as_ref())
        .and_then(|b| b.joint)
        .unwrap();
    let name = |g: &GeomRef| match g {
        GeomRef::Mount { name, .. } => name.clone(),
        other => panic!("{c}'s joint is on {other:?}"),
    };
    match &doc.feature(joint).unwrap().def {
        FeatureDef::Joint(j) => (name(&j.a.geometry), name(&j.b.geometry)),
        _ => panic!("{joint} is no joint"),
    }
}

/// A mount frame of a component in the design.
fn frame_of(doc: &Document<MockKernel>, c: ComponentUid, name: &str) -> Transform {
    let local = *doc.part_info(c).unwrap().mount(name).unwrap();
    world(doc, c).after(&local)
}

/// A connector's own frame (the mate on the profile) in the design.
fn own_frame(doc: &Document<MockKernel>, c: ComponentUid) -> Transform {
    let (own, _) = joined(doc, c);
    frame_of(doc, c, &own)
}

/// The record's Flip and Slot.
fn kept(doc: &Document<MockKernel>, c: ComponentUid) -> (bool, Option<u32>) {
    let record = doc.assembly().component(c).unwrap().build.clone().unwrap();
    (record.connector_flip, record.connector_slot)
}

/// The `flip` that `build_parts` answers for a component.
fn told_flip(doc: &Document<MockKernel>, c: ComponentUid) -> Value {
    let answer = query(doc, json!({"query": "build_parts"}));
    let uid = json!(c.to_string());
    answer["parts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == uid)
        .unwrap_or_else(|| panic!("{c} in {answer}"))["flip"]
        .clone()
}

/// The wall bracket's box at the coincident 30 corner: in the inner corner
/// (against T's inner side y = 15 and Q's underside z = 985), its wall
/// towards +X by default (the canonical way across a side of one slot),
/// towards -X flipped.
fn coincident_box(flip: bool) -> ([f64; 3], [f64; 3]) {
    let (lo, hi) = if flip { (-10.5, 8.5) } else { (-8.5, 10.5) };
    ([lo, 15.0, 947.0], [hi, 53.0, 985.0])
}

#[test]
fn the_default_side_does_not_depend_on_which_profile_was_placed_first() {
    // Coincident ends: the junction's a is the newer profile.
    for flip in [false, true] {
        for t_first in [true, false] {
            let what = format!("coincident ends, T first {t_first}, flip {flip}");
            let (mut doc, [t, q]) = coincident(t_first);
            let j = &doc.build_junctions(None)[0];
            assert_eq!(j.a.component, if t_first { q } else { t }, "{what}");
            let id = only_junction(&doc);
            let answer = connect(
                &mut doc,
                json!({"junction": id, "part": part("wall-bracket"), "flip": flip}),
            );
            let (min, max) = coincident_box(flip);
            check_box(&doc, component(&answer), min, max, &what);
        }
    }
    // A butt: Q's end A on T's x+ side 15 below T's end B; Q is a either
    // way. The bracket under Q against T's side, its wall towards +Y.
    for t_first in [true, false] {
        let what = format!("a butt, T first {t_first}");
        let mut doc = new_design();
        let place_t = |doc: &mut Document<MockKernel>| {
            grounded(doc, "p30", [0.0; 3], [0.0, 0.0, 1.0], 1000.0)
        };
        let place_q = |doc: &mut Document<MockKernel>| {
            grounded(doc, "p30", [15.0, 0.0, 970.0], [1.0, 0.0, 0.0], 400.0)
        };
        if t_first {
            place_t(&mut doc);
            place_q(&mut doc);
        } else {
            place_q(&mut doc);
            place_t(&mut doc);
        }
        all_ok(&doc);
        let id = only_junction(&doc);
        let answer = connect(
            &mut doc,
            json!({"junction": id, "part": part("wall-bracket")}),
        );
        check_box(
            &doc,
            component(&answer),
            [15.0, -8.5, 932.0],
            [53.0, 10.5, 970.0],
            &what,
        );
    }
}

#[test]
fn flip_moves_the_side_wall_to_the_other_edge_and_back() {
    let (mut doc, _) = coincident(true);
    let id = only_junction(&doc);
    // The preview says which way its body leans: its wall's edge.
    let preview = query(
        &doc,
        json!({"query": "build_preview", "junction": id, "part": part("wall-bracket")}),
    );
    assert_eq!(preview["problems"], json!([]), "{preview}");
    assert!(preview["flipped"].is_boolean(), "{preview}");
    assert_eq!(preview["flips"], json!(true), "{preview}");
    assert!(
        same(json_vector(&preview, "leans"), [1.0, 0.0, 0.0]),
        "{preview}"
    );
    let flipped = query(
        &doc,
        json!({"query": "build_preview", "junction": id, "part": part("wall-bracket"),
               "flip": true}),
    );
    assert_eq!(flipped["flip"], json!(true), "{flipped}");
    assert!(
        same(json_vector(&flipped, "leans"), [-1.0, 0.0, 0.0]),
        "{flipped}"
    );

    let answer = connect(
        &mut doc,
        json!({"junction": id, "part": part("wall-bracket")}),
    );
    let c = component(&answer);
    let (min, max) = coincident_box(false);
    check_box(&doc, c, min, max, "placed");
    assert_eq!(kept(&doc, c), (false, None));
    // Flip: the wall on the other edge, in one undo step.
    let depth = doc.undo_depth();
    let changed = edit(&mut doc, json!({"component": c.to_string(), "flip": true}));
    assert_eq!(changed["changed"], json!(["flip"]), "{changed}");
    assert_eq!(doc.undo_depth(), depth + 1);
    let (min_f, max_f) = coincident_box(true);
    check_box(&doc, c, min_f, max_f, "flipped");
    assert_eq!(kept(&doc, c), (true, None));
    // Flip again: back.
    edit(&mut doc, json!({"component": c.to_string(), "flip": false}));
    check_box(&doc, c, min, max, "flipped back");
    assert_eq!(kept(&doc, c), (false, None));
    // Undo: flipped; undo again: as placed.
    doc.undo();
    all_ok(&doc);
    check_box(&doc, c, min_f, max_f, "undone once");
    assert_eq!(kept(&doc, c), (true, None));
    doc.undo();
    all_ok(&doc);
    check_box(&doc, c, min, max, "undone twice");
    assert_eq!(kept(&doc, c), (false, None));
}

#[test]
fn build_parts_tells_a_connector_s_flip_from_its_record() {
    // mitcad#6326: the Flip command sends the opposite of this `flip`, so a
    // connector it turned must read true for the next Flip to put it back.
    let (mut doc, _) = coincident(true);
    let id = only_junction(&doc);
    // Flipped by build_edit, and back.
    let c = component(&connect(
        &mut doc,
        json!({"junction": id, "part": part("wall-bracket")}),
    ));
    assert_eq!(told_flip(&doc, c), json!(false), "placed");
    edit(&mut doc, json!({"component": c.to_string(), "flip": true}));
    assert_eq!(told_flip(&doc, c), json!(true), "flipped by build_edit");
    edit(&mut doc, json!({"component": c.to_string(), "flip": false}));
    assert_eq!(told_flip(&doc, c), json!(false), "flipped back");
    doc.undo();
    all_ok(&doc);
    assert_eq!(told_flip(&doc, c), json!(true), "undone");
    // Flipped by build_connect, and back.
    let c = component(&connect(
        &mut doc,
        json!({"junction": id, "part": part("wall-bracket"), "flip": true}),
    ));
    assert_eq!(told_flip(&doc, c), json!(true), "flipped by build_connect");
    edit(&mut doc, json!({"component": c.to_string(), "flip": false}));
    assert_eq!(told_flip(&doc, c), json!(false), "connected, flipped back");
}

/// The wall bracket's box on slot `slot` of the two-slot corner: its wall
/// towards the side's middle (slot 1 at y = -15: +Y; slot 2 at y = 15:
/// -Y), so that two brackets mirror each other; away from it flipped.
fn on_slot(slot: u32, flip: bool) -> ([f64; 3], [f64; 3]) {
    let y: f64 = if slot == 1 { -15.0 } else { 15.0 };
    let towards_middle = -y.signum();
    let wall = if flip {
        -towards_middle
    } else {
        towards_middle
    };
    let (lo, hi) = if wall > 0.0 {
        (y - 8.5, y + 10.5)
    } else {
        (y - 10.5, y + 8.5)
    };
    ([30.0, lo, 932.0], [68.0, hi, 970.0])
}

/// Asserts that connector `c` is on slot `slot` of the two-slot corner:
/// joined to that slot frame, its own frame on the slot's line on T's x+
/// face, its box as [`on_slot`] says.
fn check_on(doc: &Document<MockKernel>, c: ComponentUid, slot: u32, flip: bool, what: &str) {
    let y = if slot == 1 { -15.0 } else { 15.0 };
    let (_, frame) = joined(doc, c);
    assert_eq!(frame, format!("slot_x+_{slot}"), "{what}");
    let own = own_frame(doc, c).translation;
    assert!(
        (own[0] - 30.0).abs() <= EPS && (own[1] - y).abs() <= EPS,
        "{what}: its frame at {own:?}"
    );
    let (min, max) = on_slot(slot, flip);
    check_box(doc, c, min, max, what);
}

#[test]
fn slot_one_slot_two_and_each_go_on_those_slot_frames() {
    let (mut doc, _) = two_slot("p60");
    let id = only_junction(&doc);
    let bracket = part("wall-bracket");
    // The default: the first slot across the side.
    let preview = query(
        &doc,
        json!({"query": "build_preview", "junction": id, "part": bracket}),
    );
    assert_eq!(preview["slot"], json!(1), "{preview}");
    assert_eq!(preview["slots"], json!(2), "{preview}");
    assert_eq!(preview["slot_frame"], json!("slot_x+_1"), "{preview}");
    let c = component(&connect(&mut doc, json!({"junction": id, "part": bracket})));
    check_on(&doc, c, 1, false, "the default");
    assert_eq!(kept(&doc, c), (false, None));
    for slot in [1, 2] {
        for flip in [false, true] {
            let what = format!("slot {slot}, flip {flip}");
            let answer = connect(
                &mut doc,
                json!({"junction": id, "part": bracket, "slot": slot, "flip": flip}),
            );
            let c = component(&answer);
            check_on(&doc, c, slot, flip, &what);
            assert_eq!(kept(&doc, c), (flip, Some(slot)), "{what}");
        }
    }
    // Each: one on each slot, in one undo step; the preview shows both.
    let preview = query(
        &doc,
        json!({"query": "build_preview", "junction": id, "part": bracket, "slot": "each"}),
    );
    assert_eq!(
        preview["frames"].as_array().map(Vec::len),
        Some(2),
        "{preview}"
    );
    let depth = doc.undo_depth();
    let answer = connect(
        &mut doc,
        json!({"junction": id, "part": bracket, "slot": "each"}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(answer["count"], json!(2), "{answer}");
    let members: Vec<ComponentUid> = answer["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().parse().unwrap())
        .collect();
    assert_eq!(members[0], component(&answer));
    check_on(&doc, members[0], 1, false, "each, the first");
    check_on(&doc, members[1], 2, false, "each, the second");
    // A slot the side does not have is refused.
    let refused = command(
        &mut doc,
        json!({"cmd": "build_connect", "junction": id, "part": bracket, "slot": 3}),
    );
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn slots_are_counted_by_number_with_ten_or_more_on_a_side() {
    let (mut doc, _) = two_slot("p11");
    let id = only_junction(&doc);
    let bracket = part("wall-bracket");
    let preview = query(
        &doc,
        json!({"query": "build_preview", "junction": id, "part": bracket, "slot": 10}),
    );
    assert_eq!(preview["slots"], json!(11), "{preview}");
    assert_eq!(preview["slot_frame"], json!("slot_x+_10"), "{preview}");
    for (slot, y) in [
        (None, -50.0),
        (Some(2), -40.0),
        (Some(10), 40.0),
        (Some(11), 50.0),
    ] {
        let mut fields = json!({"junction": id, "part": bracket});
        if let Some(slot) = slot {
            fields["slot"] = json!(slot);
        }
        let c = component(&connect(&mut doc, fields));
        let (_, frame) = joined(&doc, c);
        let number = slot.unwrap_or(1);
        assert_eq!(frame, format!("slot_x+_{number}"), "slot {slot:?}");
        let own = own_frame(&doc, c).translation;
        assert!(
            (own[0] - 15.0).abs() <= EPS && (own[1] - y).abs() <= EPS,
            "slot {slot:?}: its frame at {own:?}"
        );
    }
}

#[test]
fn an_edited_connector_keeps_flip_and_slot_through_save_reopen_and_upgrade() {
    let (mut doc, _) = two_slot("p60");
    let id = only_junction(&doc);
    let c = component(&connect(
        &mut doc,
        json!({"junction": id, "part": part("wall-bracket")}),
    ));
    let changed = edit(
        &mut doc,
        json!({"component": c.to_string(), "slot": 2, "flip": true}),
    );
    assert_eq!(changed["changed"], json!(["flip", "slot"]), "{changed}");
    // On slot 2 (y = 15), its wall away from the middle (+Y).
    let (min, max) = ([30.0, 6.5, 932.0], [68.0, 25.5, 970.0]);
    check_box(&doc, c, min, max, "edited");
    assert_eq!(kept(&doc, c), (true, Some(2)));
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.set_link_resolver(Some(library()));
    opened.kernel().box_faces.set(true);
    opened.recompute();
    all_ok(&opened);
    check_box(&opened, c, min, max, "reopened");
    assert_eq!(kept(&opened, c), (true, Some(2)));
    let depth = opened.undo_depth();
    let answer = command(&mut opened, json!({"cmd": "build_upgrade"})).unwrap();
    assert_eq!(answer["count"], json!(0), "{answer}");
    assert_eq!(opened.undo_depth(), depth);
    check_box(&opened, c, min, max, "upgraded");
    assert_eq!(kept(&opened, c), (true, Some(2)));
    // Flip alone keeps its slot.
    edit(
        &mut opened,
        json!({"component": c.to_string(), "flip": false}),
    );
    check_box(
        &opened,
        c,
        [30.0, 4.5, 932.0],
        [68.0, 23.5, 970.0],
        "flipped back on slot 2",
    );
    assert_eq!(kept(&opened, c), (false, Some(2)));
    // Slot is a connector's: a profile refuses it.
    let profile = doc.build_junctions(None)[0].a.component;
    let refused = command(
        &mut doc,
        json!({"cmd": "build_edit", "component": profile.to_string(), "slot": 1}),
    );
    assert!(refused.is_err(), "{refused:?}");
}

#[test]
fn a_nut_stays_on_its_connector_s_frame_when_it_flips() {
    // bracket30 (a block the same either way, its nut on mount_a): on the
    // junction's profile a as placed, on b flipped (its hardware placed
    // anew there, mitcad#3653).
    let (mut doc, _) = coincident(true);
    let j = doc.build_junctions(None).remove(0);
    let c = component(&connect(
        &mut doc,
        json!({"junction": j.id, "part": part("bracket30"), "machining": false}),
    ));
    let nut_of = |doc: &Document<MockKernel>| {
        let (nuts, _) = nuts_of(doc, c);
        assert_eq!(nuts.len(), 1, "{nuts:?}");
        nuts[0]
    };
    let on_mount = |doc: &Document<MockKernel>, nut: ComponentUid| {
        same(
            frame_of(doc, nut, "slot").translation,
            frame_of(doc, c, "mount_a").translation,
        )
    };
    let nut = nut_of(&doc);
    assert!(on_mount(&doc, nut), "placed: the nut is not on mount_a");
    assert!(within(
        &world_box(&doc, nut),
        &world_box(&doc, j.a.component)
    ));
    edit(&mut doc, json!({"component": c.to_string(), "flip": true}));
    let nut = nut_of(&doc);
    assert!(on_mount(&doc, nut), "flipped: the nut is not on mount_a");
    assert!(
        within(&world_box(&doc, nut), &world_box(&doc, j.b.component)),
        "flipped: the nut {:?} is not in profile b {:?}",
        world_box(&doc, nut),
        world_box(&doc, j.b.component)
    );
}

/// The nuts a connector brought (its parts with a `slot` frame) and how
/// many parts it brought in all.
fn nuts_of(doc: &Document<MockKernel>, c: ComponentUid) -> (Vec<ComponentUid>, usize) {
    let brought: Vec<ComponentUid> = doc
        .assembly()
        .components
        .iter()
        .filter(|x| x.build.as_ref().is_some_and(|b| b.added_by == Some(c)))
        .map(|x| x.uid)
        .collect();
    let nuts = brought
        .iter()
        .copied()
        .filter(|x| {
            doc.part_info(*x)
                .is_some_and(|i| i.mounts.contains_key("slot"))
        })
        .collect();
    (nuts, brought.len())
}

/// Asserts that a connector has a nut and a screw in each of its four
/// holes, each nut on a hole frame and on the centre line of a slot of T
/// or Q (mitcad#3653): two in each.
fn check_holes(doc: &Document<MockKernel>, c: ComponentUid, [t, q]: [ComponentUid; 2], what: &str) {
    let (nuts, brought) = nuts_of(doc, c);
    assert_eq!(nuts.len(), 4, "{what}: nuts {nuts:?}");
    assert_eq!(brought, 8, "{what}: a screw a nut");
    let holes: Vec<[f64; 3]> = HOLES
        .iter()
        .map(|n| frame_of(doc, c, n).translation)
        .collect();
    let on_slot = |profile: ComponentUid, at: [f64; 3]| {
        let info = doc.part_info(profile).unwrap();
        let place = world(doc, profile);
        info.slots().into_iter().any(|(_, s)| {
            let [o, _, y, z] = parts(&place.after(s));
            dot(sub(at, o), y).abs() <= EPS && dot(sub(at, o), z).abs() <= EPS
        })
    };
    let mut in_t = 0;
    for nut in nuts {
        let at = frame_of(doc, nut, "slot").translation;
        assert!(
            holes.iter().any(|h| same(*h, at)),
            "{what}: the nut at {at:?} is on none of the holes {holes:?}"
        );
        if on_slot(t, at) {
            in_t += 1;
        } else {
            assert!(on_slot(q, at), "{what}: the nut at {at:?} is in no slot");
        }
    }
    assert_eq!(in_t, 2, "{what}: two nuts in T's slot");
}

#[test]
fn fasteners_follow_a_connector_into_its_holes_when_it_flips_or_changes_slot() {
    // mitcad#3653 and mitcad#3654 together: the nuts and screws go into
    // the holes over the slots wherever the bracket stands, placed anew
    // when Flip or Slot moves it.
    let (mut doc, profiles) = two_slot("p60");
    let id = only_junction(&doc);
    let c = component(&connect(
        &mut doc,
        json!({"junction": id, "part": part("wall-bracket-holes")}),
    ));
    // On slot 1, not centred on the side: its holes lie over slot 1's
    // line, none over the side's middle.
    let (_, frame) = joined(&doc, c);
    assert_eq!(frame, "slot_x+_1");
    check_holes(&doc, c, profiles, "placed");
    let (before, _) = nuts_of(&doc, c);
    let depth = doc.undo_depth();
    edit(
        &mut doc,
        json!({"component": c.to_string(), "slot": 2, "flip": true}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    let (_, frame) = joined(&doc, c);
    assert_eq!(frame, "slot_x+_2");
    check_holes(&doc, c, profiles, "on slot 2, flipped");
    let (after, _) = nuts_of(&doc, c);
    assert!(
        after.iter().all(|n| !before.contains(n)),
        "the nuts were placed anew: {before:?} {after:?}"
    );
    // Undo: back on slot 1 with its first nuts.
    doc.undo();
    all_ok(&doc);
    check_holes(&doc, c, profiles, "undone");
    assert_eq!(nuts_of(&doc, c).0, before);
}
