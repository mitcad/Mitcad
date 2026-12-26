// SPDX-License-Identifier: MIT
//! The room between a connector's fasteners (mitcad#3655), with the mock
//! kernel: no interference check of a kernel's is needed.
//!
//! An angle bracket on 20 mm profiles as the parts library's for I-type
//! slot 5: legs 20 long and 3 thick, one 5.2 x 7 hole in each, 10.5 from
//! the other leg's outer face, for screws with heads 7 across and 4 high.
//! On the holes' centres the two heads touch in the corner; both screws
//! move 0.15 mm outwards in their holes and are clear of each other, also
//! after a save and a reopen, `build_upgrade` and Flip. With round holes,
//! or too little play, the screws stay on the holes' centres and the
//! answer warns, with the two screws as its places and how far they
//! overlap. The same for the fasteners of two connectors side by side.
//!
//! Screws swapped or given another size later (mitcad#6316): heads 8 across
//! move further along the holes in the same undo step, heads 12 across
//! stay on the centres with the warning; `build_clashes` answers the same.
//! Cancelled while the screws move, such a swap or edit leaves nothing in
//! the design and Redo as it was (mitcad#6784).
//! A connector's fasteners taken off and put in again (`build_edit` with
//! `fasteners`) stand as when it was placed, the connector as it was.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::internal::build::{V3, inverse};
use mitcad_model::test_support::{cancelled_leaves_redo, def};
use mitcad_model::testing::MockKernel;
use mitcad_model_build::prelude::*;
use mitcad_model_tests_support::test_library::*;

const EPS: f64 = 1e-6;

const HEADS_TOUCH: &str =
    "The screw heads of the connector touch each other: use screws with smaller heads";
const OTHERS_TOUCH: &str =
    "The fasteners of the connector touch other fasteners beside them: use smaller fasteners";

/// A frame of a test design: its name, origin, z and x.
type Frame<'a> = (&'a str, V3, V3, V3);

/// A design of boxes from z = 0, each a body of its own: a corner on XY and
/// a size; with `mount:` frames.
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

/// A screw with a head `head` across and 4 high and a shank 4 across and 8
/// long, held by a frame under its head along the shank.
fn screw(head: f64) -> Part {
    Part {
        text: boxes_design(
            &[
                ([-head / 2.0, -head / 2.0], [head, head, 4.0]),
                ([-2.0, -2.0], [4.0, 4.0, 12.0]),
            ],
            &[("seat", [0.0, 0.0, 4.0], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0])],
        ),
        build: None,
        part_number: String::new(),
        name: "Screw M4x8".to_owned(),
        designation: String::new(),
    }
}

/// [`screw`] in rows by its head: 7, 8 and 12 across.
fn screw_in_rows() -> Part {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "D", "expression": "7 mm"}),
    )
    .unwrap();
    for (corner, size, height) in [("-D / 2", "D", 4.0), ("-2 mm", "4 mm", 12.0)] {
        doc.add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": [corner, corner],
                        "length": size, "width": size, "height": height,
                        "operation": "new_body"}),
            ),
            None,
        )
        .unwrap();
    }
    fixed_frame(
        &mut doc,
        "seat",
        [0.0, 0.0, 4.0],
        [0.0, 0.0, 1.0],
        [1.0, 0.0, 0.0],
    );
    let row = |name: &str, d: &str| json!({"name": name, "values": {"D": d}});
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "parameters": ["D"], "default": "small",
            "rows": [row("small", "7 mm"), row("wide", "8 mm"), row("huge", "12 mm")]}}),
    )
    .unwrap();
    doc.recompute();
    Part {
        text: doc.to_json(),
        ..screw(7.0)
    }
}

/// An angle bracket of two plates 3 thick and 20 wide.
struct Bracket {
    /// How long its legs are.
    leg: f64,
    /// Each leg's hole from the other leg's outer face.
    hole: f64,
    /// The holes' length along the legs; None for round ones.
    length: Option<f64>,
    /// The faces with a fastener.
    faces: &'static [&'static str],
    /// Whether its fasteners list the hole frames.
    listed: bool,
    screw: &'static str,
    system: Value,
}

impl Bracket {
    fn small() -> Self {
        Self {
            leg: 20.0,
            hole: 10.5,
            length: Some(7.0),
            faces: &["mount_a", "mount_b"],
            listed: true,
            screw: "screw4",
            system: json!({"type": "I", "slot": 5}),
        }
    }

    fn part(&self) -> Part {
        let (down, back) = ([0.0, 0.0, -1.0], [-1.0, 0.0, 0.0]);
        let (x, z) = ([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]);
        let middle = self.leg / 2.0 - 1.0;
        let text = boxes_design(
            &[
                ([0.0, -10.0], [self.leg, 20.0, 3.0]),
                ([0.0, -10.0], [3.0, 20.0, self.leg]),
            ],
            &[
                ("mount_a", [middle, 0.0, 0.0], down, x),
                ("mount_b", [0.0, 0.0, middle], back, z),
                ("mount_a_hole_1", [self.hole, 0.0, 0.0], down, x),
                ("mount_b_hole_1", [0.0, 0.0, self.hole], back, z),
            ],
        );
        let hole = |name: &str| {
            let mut frame = json!({"name": name, "kind": "hole", "diameter": "5.2 mm"});
            if let Some(length) = self.length {
                frame["length"] = json!(format!("{length} mm"));
            }
            frame
        };
        let fasteners: Vec<Value> = self
            .faces
            .iter()
            .map(|face| {
                let mut f = json!({"frame": face,
                                   "nut": {"library": LIBRARY, "component": "tnut8"},
                                   "screw": {"library": LIBRARY, "component": self.screw}});
                if self.listed {
                    f["frames"] = json!([format!("{face}_hole_1")]);
                }
                f
            })
            .collect();
        Part {
            text,
            build: Some(json!({
                "role": "connector",
                "systems": [self.system],
                "frames": [{"name": "mount_a", "kind": "face"}, {"name": "mount_b", "kind": "face"},
                           hole("mount_a_hole_1"), hole("mount_b_hole_1")],
                "connector": {
                    "junctions": ["L", "T"],
                    "space": "inner_corner",
                    "mates": [{"frame": "mount_a", "to": "slot"}, {"frame": "mount_b", "to": "slot"}],
                    "fasteners": fasteners
                }
            })),
            part_number: String::new(),
            name: "Bracket".to_owned(),
            designation: String::new(),
        }
    }
}

fn library() -> Arc<TestLibrary> {
    let mut parts = TestLibrary::new().parts.clone();
    for (name, part) in [
        ("screw4", screw(7.0)),
        ("screw4-wide", screw(30.0)),
        ("screw4-head8", screw(8.0)),
        ("screw4-head12", screw(12.0)),
        ("screw4-rows", screw_in_rows()),
        (
            "slotted-rows",
            Bracket {
                screw: "screw4-rows",
                ..Bracket::small()
            }
            .part(),
        ),
        ("slotted", Bracket::small().part()),
        (
            "slotted-plain",
            Bracket {
                listed: false,
                ..Bracket::small()
            }
            .part(),
        ),
        // Round holes nearer the corner: the heads overlap by 1.5 mm.
        (
            "round",
            Bracket {
                hole: 9.0,
                length: None,
                ..Bracket::small()
            }
            .part(),
        ),
        // Hardly longer than the shank is wide.
        (
            "tight",
            Bracket {
                length: Some(5.7),
                ..Bracket::small()
            }
            .part(),
        ),
        // One screw, its head 0.1 mm from the other leg.
        (
            "by-the-wall",
            Bracket {
                hole: 6.6,
                faces: &["mount_a"],
                ..Bracket::small()
            }
            .part(),
        ),
        // On a side with two slots 30 mm apart, heads 30 mm across.
        (
            "wide-heads",
            Bracket {
                leg: 60.0,
                hole: 40.0,
                length: None,
                screw: "screw4-wide",
                system: json!({"type": "B", "slot": 8}),
                ..Bracket::small()
            }
            .part(),
        ),
    ] {
        parts.insert((name.to_owned(), V1.to_owned()), part);
    }
    Arc::new(TestLibrary { parts })
}

fn set_up(mut doc: Document<MockKernel>) -> Document<MockKernel> {
    doc.set_link_resolver(Some(library()));
    // Segments cross the boxes' faces: walls and shanks are measured.
    doc.kernel().box_faces.set(true);
    doc.recompute();
    doc
}

/// Two posts 600 long, 400 apart, and two rungs between them, flush with
/// the posts' ends, on the first post's frame `on`: four corners.
fn frame(profile: &str, w: f64, on: &str) -> Document<MockKernel> {
    let mut doc = set_up(Document::new(MockKernel::default()));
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

fn small_frame() -> Document<MockKernel> {
    frame("p20", 20.0, "slot_x+_1")
}

fn junctions(doc: &Document<MockKernel>) -> Vec<String> {
    let ids: Vec<String> = doc
        .build_junctions(None)
        .iter()
        .map(|j| j.id.clone())
        .collect();
    assert_eq!(ids.len(), 4, "four corners");
    ids
}

fn connect(doc: &mut Document<MockKernel>, fields: Value) -> Value {
    let mut fields = fields;
    fields["cmd"] = json!("build_connect");
    let answer = command(doc, fields).unwrap_or_else(|e| panic!("build_connect: {e}"));
    all_ok(doc);
    answer
}

/// Saved and opened again, as the application opens it: with
/// `build_upgrade`, whose answer it returns.
fn reopened(text: &str) -> (Document<MockKernel>, Value) {
    let mut doc = set_up(Document::from_json(text, MockKernel::default()).unwrap());
    all_ok(&doc);
    let answer = command(&mut doc, json!({"cmd": "build_upgrade"})).unwrap();
    all_ok(&doc);
    (doc, answer)
}

/// Where a connector's nuts and screws are, by their own frames `slot` and
/// `seat`, in the connector's coordinates: (component, frame, origin).
fn seats(
    doc: &Document<MockKernel>,
    connector: ComponentUid,
) -> Vec<(ComponentUid, &'static str, V3)> {
    let at = |c: ComponentUid| doc.path_transform(&doc.placed_in_host(c).unwrap());
    let to_connector = inverse(&at(connector));
    doc.assembly()
        .components
        .iter()
        .filter(|c| {
            c.build
                .as_ref()
                .is_some_and(|b| b.added_by == Some(connector))
        })
        .map(|c| {
            let info = doc.part_info(c.uid).unwrap();
            let name = if info.mounts.contains_key("slot") {
                "slot"
            } else {
                "seat"
            };
            let own = at(c.uid).after(info.mount(name).unwrap());
            (c.uid, name, to_connector.apply_point(own.translation))
        })
        .collect()
}

/// Asserts that a connector has a nut and a screw in each leg's hole, each
/// `d` from the other leg's outer face: the nut on the leg's face, the
/// screw's head on its wall.
fn check_seats(doc: &Document<MockKernel>, connector: ComponentUid, d: f64, what: &str) {
    let found = seats(doc, connector);
    assert_eq!(found.len(), 4, "{what}: {found:?}");
    for (name, wanted) in [
        ("slot", [d, 0.0, 0.0]),
        ("slot", [0.0, 0.0, d]),
        ("seat", [d, 0.0, 3.0]),
        ("seat", [3.0, 0.0, d]),
    ] {
        assert!(
            found
                .iter()
                .any(|(_, n, at)| *n == name && (0..3).all(|i| (at[i] - wanted[i]).abs() <= EPS)),
            "{what}: no {name} at {wanted:?}: {found:?}"
        );
    }
}

/// The screws of a connector.
fn screws(doc: &Document<MockKernel>, connector: ComponentUid) -> Vec<ComponentUid> {
    seats(doc, connector)
        .into_iter()
        .filter(|(_, name, _)| *name == "seat")
        .map(|(c, _, _)| c)
        .collect()
}

/// The places of an answer's one warning notice, as texts, sorted.
fn warned_places(answer: &Value, message: &str) -> Vec<String> {
    assert_eq!(answer["warnings"], json!([message]), "{answer}");
    let notices = answer["notices"].as_array().unwrap();
    assert_eq!(notices.len(), 1, "{answer}");
    assert_eq!(notices[0]["message"], json!(message));
    assert_eq!(notices[0]["level"], json!("warning"));
    let mut places: Vec<String> = notices[0]["places"]
        .as_array()
        .unwrap()
        .iter()
        .map(ToString::to_string)
        .collect();
    places.sort();
    places
}

/// The occurrences of components as places, sorted.
fn occurrences(doc: &Document<MockKernel>, components: &[ComponentUid]) -> Vec<String> {
    let mut out: Vec<String> = components
        .iter()
        .map(|c| {
            let path: Vec<String> = doc.assembly().paths_to(*c)[0]
                .iter()
                .map(ToString::to_string)
                .collect();
            json!({"kind": "occurrence", "path": path.join("/")}).to_string()
        })
        .collect();
    out.sort();
    out
}

#[test]
fn screws_whose_heads_touch_move_outwards_in_their_elongated_holes() {
    let mut doc = small_frame();
    // At 10.5 the heads touch at a corner of each: 0.15 mm outwards on
    // both leaves 0.21 mm between them.
    let moved: f64 = 10.65;
    let apart = moved - 3.5 - (3.0 + 4.0);
    assert!(apart.hypot(apart) >= 0.2);
    let mut placed = Vec::new();
    for id in junctions(&doc) {
        let fields = json!({"junction": id, "part": part("slotted")});
        let mut preview = fields.clone();
        preview["query"] = json!("build_preview");
        let preview = query(&doc, preview);
        assert_eq!(preview["warnings"], json!([]), "{preview}");
        let answer = connect(&mut doc, fields);
        assert_eq!(answer["warnings"], json!([]), "{answer}");
        assert_eq!(answer.get("clashes"), None, "{answer}");
        let c = component(&answer);
        check_seats(&doc, c, moved, &id);
        placed.push(c);
    }

    // Saved and opened again: nothing is placed anew, all is where it was.
    let (mut opened, answer) = reopened(&doc.to_json());
    assert_eq!(answer["count"], json!(0), "{answer}");
    for c in &placed {
        check_seats(&opened, *c, moved, "opened again");
    }
    // Placed anew by Flip, clear again: its old screws are not in the way.
    let answer = command(
        &mut opened,
        json!({"cmd": "build_edit", "component": placed[0].to_string(), "flip": true}),
    )
    .unwrap();
    all_ok(&opened);
    assert_eq!(answer.get("clashes"), None, "{answer}");
    check_seats(&opened, placed[0], moved, "flipped");
}

#[test]
fn fasteners_put_into_their_holes_by_an_upgrade_move_too() {
    let mut doc = small_frame();
    let id = junctions(&doc).remove(0);
    let c = component(&connect(
        &mut doc,
        json!({"junction": id, "part": part("slotted-plain")}),
    ));
    // On the face frames, as before the library listed the holes.
    check_seats(&doc, c, 9.0, "on the face frames");
    let mut design: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let mut listed = 0;
    for source in design["library_sources"].as_array_mut().unwrap() {
        // Not by index, which would add the keys to the other parts' blocks.
        let Some(fasteners) = source
            .pointer_mut("/build/connector/fasteners")
            .and_then(Value::as_array_mut)
        else {
            continue;
        };
        for f in fasteners {
            f["frames"] = json!([format!("{}_hole_1", f["frame"].as_str().unwrap())]);
            listed += 1;
        }
    }
    assert_eq!(listed, 2);
    let (opened, answer) = reopened(&design.to_string());
    // The connector, two nuts and two screws.
    assert_eq!(answer["count"], json!(5), "{answer}");
    assert_eq!(answer.get("clashes"), None, "{answer}");
    check_seats(&opened, c, 10.65, "upgraded");
    let (again, answer) = reopened(&opened.to_json());
    assert_eq!(answer["count"], json!(0), "{answer}");
    check_seats(&again, c, 10.65, "opened again");
}

#[test]
fn heads_no_move_clears_stay_on_their_holes_with_a_warning() {
    // Round holes 9 mm from the corner, where the heads overlap by 1.5 mm;
    // holes too short for the move, where they touch.
    for (name, d, overlap) in [("round", 9.0, 1.5), ("tight", 10.5, 0.0)] {
        let mut doc = small_frame();
        let id = junctions(&doc).remove(0);
        let fields = json!({"junction": id, "part": part(name)});
        // The preview warns too, with the heads' boxes: no parts yet.
        let mut preview = fields.clone();
        preview["query"] = json!("build_preview");
        let preview = query(&doc, preview);
        let places = warned_places(&preview, HEADS_TOUCH);
        assert_eq!(places.len(), 2, "{name}: {places:?}");
        assert!(places.iter().all(|p| p.contains("box")), "{places:?}");

        let answer = connect(&mut doc, fields);
        let c = component(&answer);
        check_seats(&doc, c, d, name);
        let heads = screws(&doc, c);
        assert_eq!(
            warned_places(&answer, HEADS_TOUCH),
            occurrences(&doc, &heads),
            "{name}"
        );
        let clashes = answer["clashes"].as_array().unwrap();
        assert_eq!(clashes.len(), 1, "{name}: {answer}");
        assert_eq!(clashes[0]["with"], json!("heads"));
        assert_eq!(clashes[0]["fasteners"], json!(heads), "{name}");
        assert_eq!(
            clashes[0]["frames"],
            json!(["mount_a_hole_1", "mount_b_hole_1"])
        );
        let got = clashes[0]["overlap"].as_f64().unwrap();
        assert!((got - overlap).abs() <= EPS, "{name}: {got}");
    }
}

#[test]
fn a_head_too_near_the_other_leg_moves_off_it() {
    let mut doc = small_frame();
    let id = junctions(&doc).remove(0);
    let answer = connect(
        &mut doc,
        json!({"junction": id, "part": part("by-the-wall")}),
    );
    assert_eq!(answer["warnings"], json!([]), "{answer}");
    let found = seats(&doc, component(&answer));
    assert_eq!(found.len(), 2, "{found:?}");
    // 3.5 mm of head and 0.2 mm of room from the leg's 3 mm.
    for (_, name, at) in found {
        assert!((at[0] - 6.7).abs() <= EPS, "{name}: {at:?}");
    }
}

#[test]
fn heads_of_connectors_side_by_side_warn_with_both_connectors_screws() {
    let mut doc = frame("p60", 60.0, "side_x+");
    let ids = junctions(&doc);
    let on =
        |slot: Value, id: &str| json!({"junction": id, "part": part("wide-heads"), "slot": slot});
    // Placed one after the other: the second one's screws touch the
    // first's, one on each profile.
    let first = connect(&mut doc, on(json!(1), &ids[0]));
    assert_eq!(first["warnings"], json!([]), "{first}");
    let second = connect(&mut doc, on(json!(2), &ids[0]));
    let mut both = screws(&doc, component(&first));
    both.extend(screws(&doc, component(&second)));
    assert_eq!(
        warned_places(&second, OTHERS_TOUCH),
        occurrences(&doc, &both)
    );
    let clashes = second["clashes"].as_array().unwrap();
    assert_eq!(clashes.len(), 2, "{second}");
    assert!(
        clashes.iter().all(|c| c["with"] == json!("others")),
        "{second}"
    );

    // Placed together: each pair once.
    let each = connect(&mut doc, on(json!("each"), &ids[1]));
    assert_eq!(each["count"], json!(2), "{each}");
    assert_eq!(warned_places(&each, OTHERS_TOUCH).len(), 4, "{each}");
    assert_eq!(each["clashes"].as_array().unwrap().len(), 2, "{each}");
}

/// A connector of `name` at each of the first `count` corners.
fn connected(name: &str, count: usize) -> (Document<MockKernel>, Vec<ComponentUid>) {
    let mut doc = small_frame();
    let ids = junctions(&doc);
    let connectors = ids[..count]
        .iter()
        .map(|id| {
            component(&connect(
                &mut doc,
                json!({"junction": id, "part": part(name)}),
            ))
        })
        .collect();
    (doc, connectors)
}

fn swap(doc: &mut Document<MockKernel>, fasteners: &[ComponentUid], to: &str) -> Value {
    let answer = command(
        doc,
        json!({"cmd": "build_swap_fasteners", "fasteners": fasteners, "part": part(to)}),
    )
    .unwrap_or_else(|e| panic!("build_swap_fasteners: {e}"));
    all_ok(doc);
    answer
}

#[test]
fn screws_swapped_for_larger_heads_move_as_when_placed_or_warn() {
    let (mut doc, connectors) = connected("slotted", 2);
    let both: Vec<ComponentUid> = connectors.iter().flat_map(|c| screws(&doc, *c)).collect();
    let depth = doc.undo_depth();

    // Heads 8 across: 0.65 mm outwards from the holes' centres in both
    // connectors, with their nuts, in the swap's own undo step.
    let answer = swap(&mut doc, &both, "screw4-head8");
    assert_eq!(answer["count"], json!(4), "{answer}");
    assert_eq!(answer["warnings"], json!([]), "{answer}");
    assert_eq!(answer.get("clashes"), None, "{answer}");
    for c in &connectors {
        check_seats(&doc, *c, 11.15, "heads 8 across");
    }
    assert_eq!(doc.undo_depth(), depth + 1);
    assert!(doc.undo_label().unwrap().starts_with("Swap 4 fasteners"));
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    for c in &connectors {
        check_seats(&doc, *c, 10.65, "undone");
    }

    // Heads 12 across, in one connector: no move clears them. They stay on
    // the holes' centres and the answer says so; the other connector's
    // stay where they are.
    let c = connectors[0];
    let heads = screws(&doc, c);
    let answer = swap(&mut doc, &heads, "screw4-head12");
    check_seats(&doc, c, 10.5, "heads 12 across");
    check_seats(&doc, connectors[1], 10.65, "not swapped");
    assert_eq!(
        warned_places(&answer, HEADS_TOUCH),
        occurrences(&doc, &heads)
    );
    let clashes = answer["clashes"].as_array().unwrap();
    assert_eq!(clashes.len(), 1, "{answer}");
    assert_eq!(clashes[0]["with"], json!("heads"));
    assert_eq!(clashes[0]["fasteners"], json!(heads));
    let overlap = clashes[0]["overlap"].as_f64().unwrap();
    assert!((overlap - 2.5).abs() <= EPS, "{overlap}");

    // The query says the same of the design as it stands: of all its
    // connectors, of one by a screw of its, and nothing of the other one.
    for fields in [json!({}), json!({"components": [heads[0].to_string()]})] {
        let mut asked = fields;
        asked["query"] = json!("build_clashes");
        let now = query(&doc, asked);
        assert_eq!(now["clashes"], answer["clashes"], "{now}");
        assert_eq!(now["notices"], answer["notices"], "{now}");
    }
    let other = query(
        &doc,
        json!({"query": "build_clashes", "components": [connectors[1].to_string()]}),
    );
    assert_eq!(
        other,
        json!({"clashes": [], "warnings": [], "notices": []}),
        "{other}"
    );

    // Back to small heads: clear again, where they were placed.
    let answer = swap(&mut doc, &heads, "screw4");
    assert_eq!(answer.get("clashes"), None, "{answer}");
    check_seats(&doc, c, 10.65, "small heads again");
}

#[test]
fn a_screw_of_another_size_moves_as_when_placed_or_warns() {
    let (mut doc, connectors) = connected("slotted-rows", 1);
    let c = connectors[0];
    check_seats(&doc, c, 10.65, "placed");
    let heads = screws(&doc, c);
    let resize = |doc: &mut Document<MockKernel>, screw: ComponentUid, row: &str| {
        let answer = command(
            doc,
            json!({"cmd": "build_edit", "component": screw.to_string(), "config": row}),
        )
        .unwrap_or_else(|e| panic!("build_edit: {e}"));
        all_ok(doc);
        assert_eq!(answer["changed"], json!(["config"]), "{answer}");
        answer
    };

    // One head 8 across beside one 7 across, then both.
    let depth = doc.undo_depth();
    let answer = resize(&mut doc, heads[0], "wide");
    assert_eq!(answer.get("clashes"), None, "{answer}");
    check_seats(&doc, c, 10.7, "one wide head");
    assert_eq!(doc.undo_depth(), depth + 1);
    let answer = resize(&mut doc, heads[1], "wide");
    assert_eq!(answer.get("clashes"), None, "{answer}");
    check_seats(&doc, c, 11.15, "two wide heads");
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    check_seats(&doc, c, 10.7, "undone");
    command(&mut doc, json!({"cmd": "redo"})).unwrap();

    // Saved and opened again: where they were.
    let (mut opened, answer) = reopened(&doc.to_json());
    assert_eq!(answer["count"], json!(0), "{answer}");
    check_seats(&opened, c, 11.15, "opened again");

    // Heads 12 across: no room for the second.
    resize(&mut opened, heads[0], "huge");
    let answer = resize(&mut opened, heads[1], "huge");
    check_seats(&opened, c, 10.5, "two huge heads");
    assert_eq!(
        warned_places(&answer, HEADS_TOUCH),
        occurrences(&opened, &heads)
    );
    assert_eq!(answer["clashes"][0]["fasteners"], json!(heads), "{answer}");
}

#[test]
fn fasteners_taken_off_go_into_the_same_connector_again() {
    let refasten = |doc: &mut Document<MockKernel>, c: ComponentUid, on: bool| {
        let answer = command(
            doc,
            json!({"cmd": "build_edit", "component": c.to_string(), "fasteners": on}),
        )
        .unwrap_or_else(|e| panic!("build_edit: {e}"));
        all_ok(doc);
        answer
    };
    // Heads that overlap, and heads that move clear: one connector each,
    // the only part of its source, flipped.
    for (name, d, warned) in [("round", 9.0, true), ("slotted", 10.65, false)] {
        let (mut doc, connectors) = connected(name, 1);
        let c = connectors[0];
        command(
            &mut doc,
            json!({"cmd": "build_edit", "component": c.to_string(), "flip": true}),
        )
        .unwrap();
        check_seats(&doc, c, d, name);
        let record = |doc: &Document<MockKernel>| doc.part_info(c).unwrap().record;
        let before = record(&doc);
        assert!(before.connector_flip);
        let at = doc.path_transform(&doc.placed_in_host(c).unwrap());

        // Off: its fasteners go, and their sources with them.
        let depth = doc.undo_depth();
        let sources = doc.state().library_sources.0.len();
        let answer = refasten(&mut doc, c, false);
        assert_eq!(answer["changed"], json!(["fasteners"]), "{answer}");
        assert!(seats(&doc, c).is_empty(), "{name}");
        assert!(doc.state().library_sources.0.len() < sources, "{name}");
        assert_eq!(doc.undo_depth(), depth + 1);
        // Off again changes nothing.
        let answer = refasten(&mut doc, c, false);
        assert_eq!(answer["changed"], json!([]), "{answer}");
        assert_eq!(doc.undo_depth(), depth + 1);

        // On: the same connector where it was, its fasteners in its holes.
        // Twice: those it has are replaced.
        for (k, what) in ["on", "on again"].into_iter().enumerate() {
            let answer = refasten(&mut doc, c, true);
            assert_eq!(answer["changed"], json!(["fasteners"]), "{answer}");
            check_seats(&doc, c, d, what);
            assert_eq!(doc.undo_depth(), depth + 2 + k);
            if warned {
                assert_eq!(
                    warned_places(&answer, HEADS_TOUCH),
                    occurrences(&doc, &screws(&doc, c)),
                    "{name}: {what}"
                );
            } else {
                assert_eq!(answer.get("clashes"), None, "{answer}");
            }
            let now = record(&doc);
            assert!(now.connector_flip, "{name}: {what}");
            assert_eq!(now.source, before.source);
            assert_eq!(now.joint, before.joint);
            assert_eq!(now.adds.len(), before.adds.len(), "{name}: {what}");
            let stands = doc.path_transform(&doc.placed_in_host(c).unwrap());
            assert!(close(stands.translation, at.translation));
        }

        // Flip still takes its fasteners along.
        command(
            &mut doc,
            json!({"cmd": "build_edit", "component": c.to_string(), "flip": false}),
        )
        .unwrap();
        all_ok(&doc);
        check_seats(&doc, c, d, "flipped back");
    }

    // On its own, and of a connector only.
    let (mut doc, connectors) = connected("round", 1);
    let c = connectors[0];
    let screw = screws(&doc, c)[0];
    for (fields, reason) in [
        (
            json!({"component": c.to_string(), "fasteners": true, "flip": true}),
            "on their own",
        ),
        (
            json!({"component": screw.to_string(), "fasteners": true}),
            "is no connector",
        ),
    ] {
        let mut edit = fields;
        edit["cmd"] = json!("build_edit");
        let refused = command(&mut doc, edit).unwrap_err();
        assert!(refused.contains(reason), "{refused}");
    }
}

/// Cancelled before its last evaluation, which is of the moves that keep
/// the screws clear of each other (mitcad#6784).
#[test]
fn a_swap_cancelled_while_the_screws_move_leaves_redo() {
    let (doc, connectors) = connected("slotted", 1);
    let heads = screws(&doc, connectors[0]);
    let swap = json!({"cmd": "build_swap_fasteners", "fasteners": heads,
                      "part": part("screw4-head8")});
    cancelled_leaves_redo(
        1,
        || connected("slotted", 1).0,
        |doc| command(doc, swap.clone()),
    );
}

/// The same for one screw given another size.
#[test]
fn a_screws_edit_cancelled_while_the_screws_move_leaves_redo() {
    let (doc, connectors) = connected("slotted-rows", 1);
    let screw = screws(&doc, connectors[0])[0];
    let edit = json!({"cmd": "build_edit", "component": screw.to_string(), "config": "wide"});
    cancelled_leaves_redo(
        1,
        || connected("slotted-rows", 1).0,
        |doc| command(doc, edit.clone()),
    );
}
