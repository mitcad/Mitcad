// SPDX-License-Identifier: MIT
//! A connector's fasteners in its holes (mitcad#3653), with the mock
//! kernel. A connector's `fasteners[]` entries list the hole frames of
//! their face; `build_connect` puts a nut and a screw in each hole that
//! lies over a slot of a profile, on the hole's centre, and none between
//! the holes: a bracket with two holes along each leg on a corner of
//! 20 mm profiles gets two of each per leg; a bracket whose one hole is
//! off its face frame gets its screw on the hole (10.5 mm from the other
//! leg's face, not 9); a bracket as wide as a 60 mm side stands centred
//! across it, a fastener in the hole over each slot and none in the one
//! between them. A design whose fasteners sit on the face frames (placed
//! before the library listed the holes) gets them in the holes from
//! `build_upgrade`, once; saved and opened again it keeps them. The
//! hole frames themselves are held to the connector's holes, within
//! 0.5 mm of their centres, as `library check` holds them.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::build::BuildMeta;
use mitcad_model::ids::ComponentUid;
use mitcad_model::internal::build::{V3, dot, parts, sub};
use mitcad_model::internal::features::evaluate_source;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_build::prelude::*;
use mitcad_model_commands::build::{HoleFit, hole_fit, hole_frame_problems};
use mitcad_model_tests_support::test_library::*;

/// Geometric comparisons allow a nanometre.
const EPS: f64 = 1e-6;

/// A frame of a test design: its name, origin, z and x.
type Frame<'a> = (&'a str, V3, V3, V3);

/// A design of boxes, each a body of its own (the mock kernel's boxes
/// keep each one's faces): a corner on XY, a size along X, Y and Z (from
/// z = 0); with `mount:` frames.
fn boxes_design(boxes: &[([f64; 2], [f64; 3])], frames: &[Frame<'_>]) -> String {
    let mut doc = Document::new(MockKernel::default());
    for (corner, size) in boxes {
        doc.add_feature(
            &def(json!({"type": "box", "plane": "xy", "corner": corner,
                        "length": size[0], "width": size[1], "height": size[2],
                        "operation": "new_body"})),
            None,
        )
        .unwrap();
    }
    for (name, origin, z, x) in frames {
        fixed_frame(&mut doc, name, *origin, *z, *x);
    }
    doc.recompute();
    doc.to_json()
}

/// An angle bracket of two plates `t` thick and `w` wide, legs `leg`
/// long: arm a on z = 0 along +X, arm b on x = 0 along +Z (as the test
/// library's `angle30`); its face frames at `mount` from the corner, and
/// its hole frames: (face, how far along the leg, across it).
fn bracket(
    leg: f64,
    w: f64,
    t: f64,
    mount: f64,
    holes: &[(&str, f64, f64)],
    system: Value,
    with_frames: bool,
) -> Part {
    let down = [0.0, 0.0, -1.0];
    let back = [-1.0, 0.0, 0.0];
    let mut names = Vec::new();
    let mut frames: Vec<(String, V3, V3, V3)> = vec![
        (
            "mount_a".to_owned(),
            [mount, 0.0, 0.0],
            down,
            [1.0, 0.0, 0.0],
        ),
        (
            "mount_b".to_owned(),
            [0.0, 0.0, mount],
            back,
            [0.0, 0.0, 1.0],
        ),
    ];
    for (face, along, across) in holes {
        let n = names
            .iter()
            .filter(|(f, _): &&(String, String)| f.as_str() == *face)
            .count()
            + 1;
        let name = format!("{face}_hole_{n}");
        frames.push(if *face == "mount_a" {
            (name.clone(), [*along, *across, 0.0], down, [1.0, 0.0, 0.0])
        } else {
            (name.clone(), [0.0, *across, *along], back, [0.0, 0.0, 1.0])
        });
        names.push(((*face).to_owned(), name));
    }
    let listed: Vec<Frame<'_>> = frames
        .iter()
        .map(|(n, o, z, x)| (n.as_str(), *o, *z, *x))
        .collect();
    let text = boxes_design(
        &[
            ([0.0, -w / 2.0], [leg, w, t]),
            ([0.0, -w / 2.0], [t, w, leg]),
        ],
        &listed,
    );
    let mut build_frames = vec![
        json!({"name": "mount_a", "kind": "face"}),
        json!({"name": "mount_b", "kind": "face"}),
    ];
    build_frames.extend(
        names
            .iter()
            .map(|(_, n)| json!({"name": n, "kind": "hole", "diameter": "5.5 mm"})),
    );
    let fastener = |face: &str| {
        let mut f = json!({"frame": face,
                           "nut": {"library": LIBRARY, "component": "tnut8"},
                           "screw": {"library": "test-fasteners", "component": "screw6"}});
        if with_frames {
            f["frames"] = json!(
                names
                    .iter()
                    .filter(|(f, _)| f == face)
                    .map(|(_, n)| n.clone())
                    .collect::<Vec<_>>()
            );
        }
        f
    };
    Part {
        text,
        build: Some(json!({
            "role": "connector",
            "systems": [system],
            "frames": build_frames,
            "connector": {
                "junctions": ["L", "T"],
                "space": "inner_corner",
                "mates": [{"frame": "mount_a", "to": "slot"}, {"frame": "mount_b", "to": "slot"}],
                "fasteners": [fastener("mount_a"), fastener("mount_b")]
            }
        })),
        part_number: String::new(),
        name: "Bracket".to_owned(),
        designation: String::new(),
    }
}

/// Two holes along each 40 mm leg, as the parts library's 20x40 bracket
/// for I-type slot 5 has them (its face frames 19 mm from the corner).
const TWO_ALONG: [(&str, f64, f64); 4] = [
    ("mount_a", 11.74, 0.0),
    ("mount_a", 29.0, 0.0),
    ("mount_b", 11.74, 0.0),
    ("mount_b", 29.0, 0.0),
];

/// The test library with the brackets of these tests.
fn library() -> Arc<TestLibrary> {
    let mut parts = TestLibrary::new().parts.clone();
    let i5 = json!({"type": "I", "slot": 5});
    let b8 = json!({"type": "B", "slot": 8});
    for (name, part) in [
        (
            "bracket2040",
            bracket(40.0, 20.0, 3.0, 19.0, &TWO_ALONG, i5.clone(), true),
        ),
        (
            "bracket2040-plain",
            bracket(40.0, 20.0, 3.0, 19.0, &TWO_ALONG, i5.clone(), false),
        ),
        (
            "bracket20",
            bracket(
                20.0,
                20.0,
                3.0,
                9.0,
                &[("mount_a", 10.5, 0.0), ("mount_b", 10.5, 0.0)],
                i5,
                true,
            ),
        ),
        (
            "bracket60",
            bracket(
                40.0,
                60.0,
                4.0,
                20.0,
                &[
                    ("mount_a", 20.0, -15.0),
                    ("mount_a", 20.0, 0.0),
                    ("mount_a", 20.0, 15.0),
                    ("mount_b", 20.0, -15.0),
                    ("mount_b", 20.0, 0.0),
                    ("mount_b", 20.0, 15.0),
                ],
                b8,
                true,
            ),
        ),
    ] {
        parts.insert((name.to_owned(), V1.to_owned()), part);
    }
    Arc::new(TestLibrary { parts })
}

fn holed_design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library()));
    // Segments cross the boxes' faces: a connector's wall is measured.
    doc.kernel().box_faces.set(true);
    doc
}

/// A square frame of `profile` (`w` wide): two posts 600 long, 400 apart
/// along X, and two rungs between them on the first post's side `x+`
/// (its frame `on`: a slot, or the side's middle), flush with the posts'
/// ends: four L corners.
fn frame(profile: &str, w: f64, on: &str) -> Document<MockKernel> {
    let mut doc = holed_design();
    let post = |doc: &mut Document<MockKernel>, x: f64| {
        place(
            doc,
            json!({"part": part(profile), "at": {"point": [x, 0.0, 0.0], "direction": [0.0, 0.0, 1.0]},
                   "length": 600}),
        )
    };
    let first_post = post(&mut doc, 0.0);
    let pp = derived(&doc, component(&first_post));
    for from in ["a", "b"] {
        place(
            &mut doc,
            json!({"part": part(profile),
                   "at": {"occurrence": first_post["occurrence"],
                          "geometry": {"mount": format!("{pp}:mount({on})")},
                          "from": from, "offset": 0},
                   "length": 400.0 - w}),
        );
    }
    post(&mut doc, 400.0);
    all_ok(&doc);
    doc
}

/// A component's placement in the design.
fn world(doc: &Document<MockKernel>, c: ComponentUid) -> Transform {
    let path = doc.placed_in_host(c).unwrap();
    doc.host_placement().after(&doc.path_transform(&path))
}

/// A frame of a component in the design.
fn frame_of(doc: &Document<MockKernel>, c: ComponentUid, name: &str) -> Transform {
    let local = *doc.part_info(c).unwrap().mount(name).unwrap();
    world(doc, c).after(&local)
}

/// What a connector brought: its nuts (the parts with a `slot` frame) and
/// its other hardware.
fn hardware(doc: &Document<MockKernel>, connector: ComponentUid) -> (Vec<ComponentUid>, usize) {
    let brought: Vec<ComponentUid> = doc
        .assembly()
        .components
        .iter()
        .filter(|c| {
            c.build
                .as_ref()
                .is_some_and(|b| b.added_by == Some(connector))
        })
        .map(|c| c.uid)
        .collect();
    let nuts: Vec<ComponentUid> = brought
        .iter()
        .copied()
        .filter(|c| {
            doc.part_info(*c)
                .is_some_and(|i| i.mounts.contains_key("slot"))
        })
        .collect();
    let others = brought.len() - nuts.len();
    (nuts, others)
}

fn same(a: V3, b: V3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() <= EPS)
}

/// The slot frames of a profile in the design.
fn slots_of(doc: &Document<MockKernel>, profile: ComponentUid) -> Vec<Transform> {
    let info = doc.part_info(profile).unwrap();
    let at = world(doc, profile);
    info.slots().into_iter().map(|(_, s)| at.after(s)).collect()
}

/// Whether a point lies on a slot's centre line, on its face.
fn on_centre_line(point: V3, slot: &Transform) -> bool {
    let [o, _, y, z] = parts(slot);
    dot(sub(point, o), z).abs() <= EPS && dot(sub(point, o), y).abs() <= EPS
}

/// The checks of a connector's nuts: as many as `count`, each on one of
/// its hole frames (in the design, within a nanometre) and on the centre
/// line of a slot of the junction's profiles, none on a face frame (the
/// middle of a leg, between its holes); as many screws. Returns, for each
/// nut, the profile whose slot it is in.
fn check_nuts(
    doc: &Document<MockKernel>,
    connector: ComponentUid,
    profiles: [ComponentUid; 2],
    count: usize,
    what: &str,
) -> Vec<(ComponentUid, V3)> {
    let (nuts, others) = hardware(doc, connector);
    assert_eq!(nuts.len(), count, "{what}: nuts {nuts:?}");
    assert_eq!(others, count, "{what}: one screw a nut");
    let info = doc.part_info(connector).unwrap();
    let holes: Vec<V3> = info
        .mounts
        .keys()
        .filter(|n| n.contains("_hole_"))
        .map(|n| frame_of(doc, connector, n).translation)
        .collect();
    let faces: Vec<V3> = ["mount_a", "mount_b"]
        .map(|n| frame_of(doc, connector, n).translation)
        .to_vec();
    let mut out = Vec::new();
    for nut in nuts {
        let at = frame_of(doc, nut, "slot").translation;
        assert!(
            holes.iter().any(|h| same(*h, at)),
            "{what}: the nut at {at:?} is on none of the holes {holes:?}"
        );
        assert!(
            !faces.iter().any(|f| same(*f, at)),
            "{what}: the nut at {at:?} is on a face frame, between the holes"
        );
        let profile = profiles
            .into_iter()
            .find(|p| slots_of(doc, *p).iter().any(|s| on_centre_line(at, s)))
            .unwrap_or_else(|| panic!("{what}: the nut at {at:?} is on no slot's centre line"));
        out.push((profile, at));
    }
    out
}

/// Connects `component` at every junction of the design; the connectors
/// with their junctions' profiles (a, b).
fn connect_all(
    doc: &mut Document<MockKernel>,
    component: &str,
) -> Vec<(ComponentUid, [ComponentUid; 2], String)> {
    let mut out = Vec::new();
    for j in doc.build_junctions(None) {
        let answer = command(
            doc,
            json!({"cmd": "build_connect", "junction": j.id, "part": part(component)}),
        )
        .unwrap_or_else(|e| panic!("{component} at {}: {e}", j.id));
        all_ok(doc);
        out.push((
            mitcad_model_tests_support::test_library::component(&answer),
            [j.a.component, j.b.component],
            j.id.clone(),
        ));
    }
    assert_eq!(out.len(), 4, "four corners");
    out
}

#[test]
fn a_bracket_s_fasteners_go_into_its_holes_over_the_slots() {
    let mut doc = frame("p20", 20.0, "slot_x+_1");
    // The preview names the holes it puts hardware in.
    let j = doc.build_junctions(None)[0].clone();
    let preview = query(
        &doc,
        json!({"query": "build_preview", "junction": j.id, "part": part("bracket2040")}),
    );
    let shown: Vec<&str> = preview["fasteners"]
        .as_array()
        .unwrap_or_else(|| panic!("{preview}"))
        .iter()
        .filter_map(|f| f["frame"].as_str())
        .collect();
    assert_eq!(
        shown,
        [
            "mount_a_hole_1",
            "mount_a_hole_2",
            "mount_b_hole_1",
            "mount_b_hole_2"
        ],
        "{preview}"
    );
    for (connector, profiles, id) in connect_all(&mut doc, "bracket2040") {
        // Two in each leg: two in a's slot, two in b's.
        let nuts = check_nuts(&doc, connector, profiles, 4, &id);
        for p in profiles {
            assert_eq!(
                nuts.iter().filter(|(q, _)| *q == p).count(),
                2,
                "{id}: {nuts:?}"
            );
        }
    }
    // Saved and opened again: the same fasteners.
    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.set_link_resolver(Some(library()));
    opened.kernel().box_faces.set(true);
    opened.recompute();
    all_ok(&opened);
    let answer = command(&mut opened, json!({"cmd": "build_upgrade"})).unwrap();
    assert_eq!(answer["count"], json!(0), "{answer}");
    for c in &opened.assembly().components {
        if c.build.as_ref().is_some_and(|b| b.junction.is_some()) {
            assert_eq!(hardware(&opened, c.uid).0.len(), 4, "{}", c.uid);
        }
    }
}

#[test]
fn a_single_hole_off_the_face_frame_takes_the_screw_at_its_centre() {
    let mut doc = frame("p20", 20.0, "slot_x+_1");
    for (connector, profiles, id) in connect_all(&mut doc, "bracket20") {
        let nuts = check_nuts(&doc, connector, profiles, 2, &id);
        // Each 10.5 mm from the other profile's face, as its hole (the face
        // frame is 9 mm from it).
        for (profile, at) in nuts {
            let other = if profile == profiles[0] {
                profiles[1]
            } else {
                profiles[0]
            };
            let distances: Vec<f64> = slots_of(&doc, other)
                .iter()
                .map(|s| {
                    let [o, _, _, z] = parts(s);
                    dot(sub(at, o), z)
                })
                .collect();
            assert!(
                distances.iter().any(|d| (d - 10.5).abs() <= EPS),
                "{id}: the nut at {at:?} is not 10.5 mm from the other profile's face: {distances:?}"
            );
        }
    }
}

#[test]
fn a_wide_bracket_stands_centred_on_a_side_with_two_slots_with_a_fastener_over_each() {
    let mut doc = frame("p60", 60.0, "side_x+");
    for (connector, profiles, id) in connect_all(&mut doc, "bracket60") {
        // On a's side's middle, between its slots.
        let joint = doc.part_info(connector).unwrap().record.joint.unwrap();
        let mitcad_model::features::FeatureDef::Joint(def) = &doc.feature(joint).unwrap().def
        else {
            panic!("{id}: no joint");
        };
        let mitcad_model::features::GeomRef::Mount { name, .. } = &def.b.geometry else {
            panic!("{id}: not on a frame");
        };
        assert!(name.starts_with("side_"), "{id}: on {name}");
        // A fastener in the holes over the slots, two a leg; the holes
        // between the slots stay empty.
        let nuts = check_nuts(&doc, connector, profiles, 4, &id);
        let middles: Vec<V3> = ["mount_a_hole_2", "mount_b_hole_2"]
            .map(|n| frame_of(&doc, connector, n).translation)
            .to_vec();
        assert!(
            !nuts
                .iter()
                .any(|(_, at)| middles.iter().any(|m| same(*m, *at))),
            "{id}: a fastener between the slots: {nuts:?}"
        );
        for p in profiles {
            assert_eq!(
                nuts.iter().filter(|(q, _)| *q == p).count(),
                2,
                "{id}: {nuts:?}"
            );
        }
    }
}

/// The design's text with the source of `component` listing its face
/// frames' hole frames in `fasteners[].frames`, as a newer library does.
fn with_hole_frames(text: &str, component: &str) -> String {
    let mut design: Value = serde_json::from_str(text).unwrap();
    let mut found = false;
    for source in design["library_sources"].as_array_mut().unwrap() {
        if !source.to_string().contains(component) {
            continue;
        }
        let Some(fasteners) = source["build"]["connector"]["fasteners"].as_array_mut() else {
            continue;
        };
        for f in fasteners {
            let face = f["frame"].as_str().unwrap().to_owned();
            f["frames"] = json!([format!("{face}_hole_1"), format!("{face}_hole_2")]);
        }
        found = true;
    }
    assert!(found, "no source of {component} in the design");
    design.to_string()
}

#[test]
fn fasteners_on_a_face_frame_go_into_the_holes_on_upgrade_once() {
    let mut doc = frame("p20", 20.0, "slot_x+_1");
    let connected = connect_all(&mut doc, "bracket2040-plain");
    // Placed before the library listed the holes: one nut a leg, on the
    // face frame.
    for (connector, _, id) in &connected {
        let (nuts, _) = hardware(&doc, *connector);
        assert_eq!(nuts.len(), 2, "{id}");
        let faces = ["mount_a", "mount_b"].map(|n| frame_of(&doc, *connector, n).translation);
        for nut in nuts {
            let at = frame_of(&doc, nut, "slot").translation;
            assert!(faces.iter().any(|f| same(*f, at)), "{id}: {at:?}");
        }
    }

    // Opened with the newer source: the fasteners go into the holes, in
    // one undo step.
    let text = with_hole_frames(&doc.to_json(), "bracket2040-plain");
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.set_link_resolver(Some(library()));
    opened.kernel().box_faces.set(true);
    opened.recompute();
    all_ok(&opened);
    let depth = opened.undo_depth();
    let answer = command(&mut opened, json!({"cmd": "build_upgrade"})).unwrap();
    all_ok(&opened);
    assert_eq!(opened.undo_depth(), depth + 1);
    assert_eq!(
        opened.undo_label(),
        Some("Put connectors' fasteners in their holes")
    );
    // Each connector and its eight new pieces (four nuts, four screws).
    assert_eq!(answer["count"], json!(4 * (1 + 8)), "{answer}");
    for (connector, profiles, id) in &connected {
        check_nuts(&opened, *connector, *profiles, 4, id);
        // Its record lists what it brought now.
        let adds = opened.part_info(*connector).unwrap().record.adds.len();
        assert_eq!(adds, 8, "{id}");
    }

    // Saved and opened again: the same; nothing more to do.
    let text = opened.to_json();
    let mut again = Document::from_json(&text, MockKernel::default()).unwrap();
    again.set_link_resolver(Some(library()));
    again.kernel().box_faces.set(true);
    again.recompute();
    all_ok(&again);
    let depth = again.undo_depth();
    let answer = command(&mut again, json!({"cmd": "build_upgrade"})).unwrap();
    assert_eq!(answer["count"], json!(0), "{answer}");
    assert_eq!(again.undo_depth(), depth);
    for (connector, profiles, id) in &connected {
        check_nuts(&again, *connector, *profiles, 4, id);
    }
}

/// A plate 40 x 20 x 4 with a square hole 6 x 6 at (20, 0) (four boxes
/// around it), its face on z = 0 facing -Z, and hole frames: on the hole,
/// 0.8 mm off it, on the material.
fn plate_with_a_hole() -> (Document<MockKernel>, BuildMeta) {
    let down = [0.0, 0.0, -1.0];
    let x = [1.0, 0.0, 0.0];
    let text = boxes_design(
        &[
            ([0.0, -10.0], [17.0, 20.0, 4.0]),
            ([23.0, -10.0], [17.0, 20.0, 4.0]),
            ([17.0, -10.0], [6.0, 7.0, 4.0]),
            ([17.0, 3.0], [6.0, 7.0, 4.0]),
        ],
        &[
            ("mount", [20.0, 0.0, 0.0], down, x),
            ("on", [20.0, 0.0, 0.0], down, x),
            ("off", [20.8, 0.0, 0.0], down, x),
            ("solid", [10.0, 0.0, 0.0], down, x),
        ],
    );
    let mut doc = Document::from_json(&text, MockKernel::default()).unwrap();
    doc.kernel().box_faces.set(true);
    doc.recompute();
    let meta: BuildMeta = serde_json::from_value(json!({
        "role": "connector",
        "frames": [{"name": "mount", "kind": "face"}, {"name": "on", "kind": "hole"},
                   {"name": "off", "kind": "hole"}, {"name": "solid", "kind": "hole"}],
        "connector": {"junctions": ["surface"], "space": "outer",
                      "mates": [{"frame": "mount", "to": "slot"}],
                      "fasteners": [{"frame": "mount", "frames": ["on", "off", "solid"]}]}
    }))
    .unwrap();
    (doc, meta)
}

/// A plate 40 x 20 x 12 whose face on z = 12 faces +Z, with a recess 9 mm
/// deep (x 12 to 25, y -3 to 3, longer on one side of the hole than the
/// other) in front of a bore 6 x 6 at (20, 0) through the last 3 mm: a
/// bracket's hole that opens into a recess on its face (mitcad#3734).
/// Frames on the bore's centre and 0.8 mm off it.
fn plate_with_a_recessed_bore() -> (Document<MockKernel>, BuildMeta) {
    let up = [0.0, 0.0, 1.0];
    let x = [1.0, 0.0, 0.0];
    let text = boxes_design(
        &[
            ([0.0, -10.0], [12.0, 20.0, 12.0]),
            ([25.0, -10.0], [15.0, 20.0, 12.0]),
            ([12.0, -10.0], [13.0, 7.0, 12.0]),
            ([12.0, 3.0], [13.0, 7.0, 12.0]),
            ([12.0, -3.0], [5.0, 6.0, 3.0]),
            ([23.0, -3.0], [2.0, 6.0, 3.0]),
        ],
        &[
            ("mount", [20.0, 0.0, 12.0], up, x),
            ("on", [20.0, 0.0, 12.0], up, x),
            ("off", [20.8, 0.0, 12.0], up, x),
        ],
    );
    let mut doc = Document::from_json(&text, MockKernel::default()).unwrap();
    doc.kernel().box_faces.set(true);
    doc.recompute();
    let meta: BuildMeta = serde_json::from_value(json!({
        "role": "connector",
        "frames": [{"name": "mount", "kind": "face"}, {"name": "on", "kind": "hole"},
                   {"name": "off", "kind": "hole"}],
        "connector": {"junctions": ["surface"], "space": "outer",
                      "mates": [{"frame": "mount", "to": "slot"}],
                      "fasteners": [{"frame": "mount", "frames": ["on", "off"]}]}
    }))
    .unwrap();
    (doc, meta)
}

/// mitcad#3734: a hole is measured at its bore, however deep behind a
/// recess (here 9 mm; the check went to 8 mm), and of depths as narrow
/// across (6 mm in the recess and in the bore) at the shortest one (the
/// bore's 6 mm, not the recess's 13 mm, whose middle is 1.5 mm off the
/// bore's): the frame on the bore's centre is on its hole.
#[test]
fn a_bore_behind_a_recess_is_measured_at_the_bore() {
    let (doc, meta) = plate_with_a_recessed_bore();
    let evaluated = evaluate_source(doc.kernel(), doc.state()).unwrap();
    let fit = |name: &str| hole_fit(doc.kernel(), &evaluated.bodies, &evaluated.mounts[name]);
    match fit("on").unwrap() {
        HoleFit::On(off) => assert!(off[0].abs() <= EPS && off[1].abs() <= EPS, "{off:?}"),
        other => panic!("on: {other:?}"),
    }
    match fit("off").unwrap() {
        HoleFit::On(off) => assert!(
            (off[0] + 0.8).abs() <= EPS && off[1].abs() <= EPS,
            "{off:?}"
        ),
        other => panic!("off: {other:?}"),
    }
    let problems = hole_frame_problems(doc.kernel(), &meta, &evaluated.mounts, &evaluated.bodies);
    assert_eq!(
        problems,
        [
            "build.connector.fasteners[0]: the hole frame off lies 0.80 mm from its hole's centre \
          (at most 0.5 mm)"
        ],
        "{problems:#?}"
    );
}

#[test]
fn hole_frames_are_held_to_their_holes() {
    let (doc, meta) = plate_with_a_hole();
    let evaluated = evaluate_source(doc.kernel(), doc.state()).unwrap();
    let fit = |name: &str| hole_fit(doc.kernel(), &evaluated.bodies, &evaluated.mounts[name]);
    match fit("on").unwrap() {
        HoleFit::On(off) => assert!(off[0].abs() <= EPS && off[1].abs() <= EPS, "{off:?}"),
        other => panic!("on: {other:?}"),
    }
    match fit("off").unwrap() {
        HoleFit::On(off) => assert!(
            (off[0] + 0.8).abs() <= EPS && off[1].abs() <= EPS,
            "{off:?}"
        ),
        other => panic!("off: {other:?}"),
    }
    assert_eq!(fit("solid").unwrap(), HoleFit::NoHole);
    let problems = hole_frame_problems(doc.kernel(), &meta, &evaluated.mounts, &evaluated.bodies);
    assert_eq!(
        problems,
        [
            "build.connector.fasteners[0]: the hole frame off lies 0.80 mm from its hole's centre \
             (at most 0.5 mm)",
            "build.connector.fasteners[0]: the hole frame solid lies on no hole of the design",
        ],
        "{problems:#?}"
    );
}
