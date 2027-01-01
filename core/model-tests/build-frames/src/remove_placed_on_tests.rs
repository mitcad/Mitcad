// SPDX-License-Identifier: MIT
//! Removing a profile that others are placed on (mitcad#1811), with the
//! mock kernel: a frame of an upright on the ground, a cross profile on
//! its side and a second upright on the cross profile's end, and the same
//! three built from the cross profile out. Removing the cross profile
//! takes neither upright along: each stays where it was (within 1e-6 mm),
//! with no joint left to the removed one, the free ones listed and named
//! in words; undo brings the cross profile and its joints back. In a frame
//! of its own with a shaft joined to the second upright from outside it
//! (the arrangement of the report), the shaft stays too, also when the
//! upright it is joined to goes after the cross profile, its own move on
//! the timeline taken into account, and so does a collar joined to it
//! (mitcad#7950). Deleting the cross profile's
//! occurrence (`delete_occurrence`) keeps the second upright where it is
//! too. Delete Component on a BUILD part goes as a member (mitcad#1820):
//! a connector so removed takes its hole and fasteners along. A spacing set
//! edited to fewer members and a timber frame laid out again without one
//! keep what is joined on to the member that goes in place too, and put the
//! members that stay where the edit has them (mitcad#7954).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_tests_support::test_library::*;

/// A profile of the design's source placed on a slot of `host`'s side,
/// `offset` from its end A.
fn on_side(
    doc: &mut Document<MockKernel>,
    host: &Value,
    slot: &str,
    offset: f64,
    length: f64,
) -> Value {
    let hp = derived(doc, component(host));
    let placed = place(
        doc,
        json!({"part": {"source": "S1"},
               "at": {"occurrence": host["occurrence"],
                      "geometry": {"mount": format!("{hp}:mount({slot})")},
                      "offset": offset},
               "length": length}),
    );
    all_ok(doc);
    placed
}

/// A profile of the design's source placed on `host`'s end B, along
/// `direction` (a corner).
fn on_end(doc: &mut Document<MockKernel>, host: &Value, direction: [f64; 3], length: f64) -> Value {
    let hp = derived(doc, component(host));
    let placed = place(
        doc,
        json!({"part": {"source": "S1"},
               "at": {"occurrence": host["occurrence"],
                      "geometry": {"mount": format!("{hp}:mount(end_b)")},
                      "direction": direction},
               "length": length}),
    );
    all_ok(doc);
    placed
}

fn same(a: &Transform, b: &Transform) -> bool {
    close(a.translation, b.translation) && (0..3).all(|r| close(a.linear[r], b.linear[r]))
}

/// The joints with a side in `occurrence` (anywhere on its path).
fn joints_on(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> usize {
    doc.features()
        .filter(|e| {
            matches!(&e.def, FeatureDef::Joint(j)
                if j.a.occurrence.0.contains(&occurrence) || j.b.occurrence.0.contains(&occurrence))
        })
        .count()
}

fn uids(value: &Value) -> Vec<String> {
    let mut list: Vec<String> = value
        .as_array()
        .unwrap_or_else(|| panic!("no list: {value}"))
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    list.sort();
    list
}

/// Whether a notice of `answer` says in words that the part of
/// `occurrence` stayed, painting it.
fn said_stays(answer: &Value, occurrence: OccurrenceUid) -> bool {
    let tail = occurrence.to_string();
    answer["notices"].as_array().is_some_and(|notices| {
        notices.iter().any(|n| {
            n["level"] == "info"
                && n["message"]
                    .as_str()
                    .is_some_and(|m| m.contains("stays where it was"))
                && n["places"].as_array().is_some_and(|places| {
                    places.iter().any(|p| {
                        p["kind"] == "occurrence"
                            && p["path"]
                                .as_str()
                                .is_some_and(|path| path.rsplit('/').next() == Some(tail.as_str()))
                    })
                })
        })
    })
}

/// Removes `cross` (Delete Member) and checks: the parts of `stay` stay
/// where they were, none with a joint to it; `freed` are listed and said
/// in words, and lose their joint; undo brings it and its joints back,
/// the parts where they were.
fn remove_cross(doc: &mut Document<MockKernel>, cross: &Value, stay: &[&Value], freed: &[&Value]) {
    let x: ComponentUid = component(cross);
    let xo = occurrence(cross);
    let before: Vec<Transform> = stay.iter().map(|p| placed(doc, occurrence(p))).collect();
    let joints_before = joints_on(doc, xo);
    assert!(joints_before > 0, "nothing is joined to the cross profile");
    let removed = command(
        doc,
        json!({"cmd": "build_remove", "component": cross["component"]}),
    )
    .unwrap();
    all_ok(doc);
    assert!(doc.assembly().component(x).is_none());
    assert_eq!(joints_on(doc, xo), 0, "a joint to the removed part is left");
    for (p, was) in stay.iter().zip(&before) {
        let c = component(p);
        assert!(
            doc.assembly().component(c).is_some(),
            "{c} went with the cross profile: {removed}"
        );
        let now = placed(doc, occurrence(p));
        assert!(same(&now, was), "{c} moved: {now:?}, was {was:?}");
    }
    let wanted = uids(&json!(
        freed
            .iter()
            .map(|p| p["component"].clone())
            .collect::<Vec<_>>()
    ));
    assert_eq!(uids(&removed["removed"]["freed"]), wanted, "{removed}");
    for p in freed {
        let info = doc.part_info(component(p)).unwrap();
        assert!(info.record.joint.is_none(), "{:?}", info.record);
        assert!(said_stays(&removed, occurrence(p)), "{removed}");
    }
    // Undo: the cross profile and its joints, the parts where they were.
    command(doc, json!({"cmd": "undo"})).unwrap();
    all_ok(doc);
    assert!(doc.assembly().component(x).is_some());
    assert_eq!(joints_on(doc, xo), joints_before);
    for p in freed {
        let joint = doc.part_info(component(p)).unwrap().record.joint;
        assert!(joint.is_some_and(|j| doc.feature(j).is_some()));
    }
    for (p, was) in stay.iter().zip(&before) {
        assert!(same(&placed(doc, occurrence(p)), was));
    }
}

#[test]
fn removing_the_cross_profile_leaves_the_upright_placed_on_its_end() {
    let mut doc = design();
    // An upright on the ground, the cross profile on its side, the second
    // upright on the cross profile's end, standing up.
    let u1 = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let x = on_side(&mut doc, &u1, "slot_x+_1", 500.0, 460.0);
    let u2 = on_end(&mut doc, &x, [0.0, 0.0, 1.0], 1000.0);
    remove_cross(&mut doc, &x, &[&u1, &u2], &[&u2]);
}

#[test]
fn a_shaft_on_the_second_upright_stays_and_stays_when_the_upright_goes() {
    let mut doc = design();
    // The frame in a component of its own, the BUILD host while active.
    let (_, frame) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    let u1 = first(&mut doc, "p30", [0.0; 3], 500.0);
    let x = on_side(&mut doc, &u1, "slot_x+_1", 250.0, 460.0);
    let u2 = on_end(&mut doc, &x, [0.0, 0.0, 1.0], 500.0);
    // A shaft beside the frame, moved down on the timeline and then joined
    // to the second upright's end from outside the frame.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, shaft) = doc
        .create_component(Some("Shaft"), Transform::IDENTITY, false)
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_feature",
               "def": {"type": "move_occurrence", "occurrences": [shaft.to_string()],
                       "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": -21}}}),
    )
    .unwrap();
    let u2p = derived(&doc, component(&u2));
    let joint = command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": shaft.to_string(), "geometry": "xy"},
               "b": {"occurrence": format!("{frame}/{}", occurrence(&u2)),
                     "geometry": {"mount": format!("{u2p}:mount(end_b)")}}}),
    )
    .unwrap();
    assert_eq!(joint["error"], Value::Null, "{joint}");
    // A collar joined to the shaft, the shaft as the joint's first side: the
    // collar's old place must not pull the shaft away (mitcad#7950).
    let (_, collar) = doc
        .create_component(
            Some("Collar"),
            Transform::translation([0.0, 300.0, 70.0]),
            false,
        )
        .unwrap();
    let joint = command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": shaft.to_string(), "geometry": "xy"},
               "b": {"occurrence": collar.to_string(), "geometry": "xy"}}),
    )
    .unwrap();
    assert_eq!(joint["error"], Value::Null, "{joint}");
    all_ok(&doc);
    let collar_at = placed(&doc, collar);
    let shaft_at = placed(&doc, shaft);
    // The cross profile goes: the uprights and the shaft stay.
    let u2_at = placed(&doc, occurrence(&u2));
    let removed = command(
        &mut doc,
        json!({"cmd": "build_remove", "component": x["component"]}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(
        uids(&removed["removed"]["freed"]),
        uids(&json!([u2["component"]]))
    );
    assert!(same(&placed(&doc, occurrence(&u2)), &u2_at));
    assert!(same(&placed(&doc, shaft), &shaft_at), "{removed}");
    // The second upright goes too: the shaft joined to it stays where it
    // was, freed of it, its move still on the timeline.
    let removed = command(
        &mut doc,
        json!({"cmd": "build_remove", "component": u2["component"]}),
    )
    .unwrap();
    all_ok(&doc);
    assert!(doc.assembly().occurrence(shaft).is_some());
    assert_eq!(joints_on(&doc, shaft), 1, "only the collar's joint");
    let now = placed(&doc, shaft);
    assert!(
        same(&now, &shaft_at),
        "{now:?}, was {shaft_at:?}: {removed}"
    );
    assert!(same(&placed(&doc, collar), &collar_at), "{removed}");
    assert!(said_stays(&removed, shaft), "{removed}");
    // Undo twice: all as it was.
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    all_ok(&doc);
    assert!(doc.assembly().component(component(&x)).is_some());
    assert!(same(&placed(&doc, shaft), &shaft_at));
    assert!(same(&placed(&doc, occurrence(&u2)), &u2_at));
    assert_eq!(joints_on(&doc, shaft), 2);
}

#[test]
fn deleting_the_cross_profiles_occurrence_leaves_the_upright_placed_on_it() {
    let mut doc = design();
    let u1 = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let x = on_side(&mut doc, &u1, "slot_x+_1", 500.0, 460.0);
    let u2 = on_end(&mut doc, &x, [0.0, 0.0, 1.0], 1000.0);
    let was = placed(&doc, occurrence(&u2));
    command(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": x["occurrence"]}),
    )
    .unwrap();
    all_ok(&doc);
    assert!(doc.assembly().component(component(&u2)).is_some());
    assert_eq!(joints_on(&doc, occurrence(&x)), 0);
    let now = placed(&doc, occurrence(&u2));
    assert!(same(&now, &was), "{now:?}, was {was:?}");
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    all_ok(&doc);
    assert!(same(&placed(&doc, occurrence(&u2)), &was));
    assert!(joints_on(&doc, occurrence(&x)) > 0);
}

/// Delete Component on a BUILD part (mitcad#1820): the view's context
/// menu takes the occurrence's component as a member, as the Delete key
/// does (`BrowserController::deleteOccurrences`: a component that
/// `build_parts` lists is a `build_remove`). A connector at a T so removed
/// takes along the hole it machined in a profile and the nut and screw it
/// added; the two profiles stay where they were; undo brings all back.
#[test]
fn delete_component_on_a_connector_takes_its_holes_and_fasteners_along() {
    let mut doc = design();
    let t = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let p = on_side(&mut doc, &t, "slot_x+_1", 500.0, 300.0);
    let junctions = query(&doc, json!({"query": "build_junctions"}));
    let id = junctions["junctions"][0]["id"].clone();
    let answer = command(
        &mut doc,
        json!({"cmd": "build_connect", "junction": id, "part": part("bracket30")}),
    )
    .unwrap();
    all_ok(&doc);
    let connector = component(&answer);
    let hole: mitcad_model::ids::FeatureUid = answer["adds"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|a| a.as_str().unwrap().parse().ok())
        .unwrap_or_else(|| panic!("no hole: {answer}"));
    let fasteners: Vec<ComponentUid> = doc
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
    assert_eq!(fasteners.len(), 2, "{answer}");
    let t_at = placed(&doc, occurrence(&t));
    let p_at = placed(&doc, occurrence(&p));
    // What the menu does with the right-clicked occurrence: its component
    // is a BUILD part, so it goes as one.
    let picked = occurrence(&answer);
    let of = doc.assembly().occurrence(picked).unwrap().component;
    let parts = query(&doc, json!({"query": "build_parts"}));
    assert!(
        parts["parts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|part| part["component"] == of.to_string()),
        "{parts}"
    );
    let removed = command(
        &mut doc,
        json!({"cmd": "build_remove", "component": of.to_string()}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(
        removed["removed"]["components"].as_array().unwrap().len(),
        3,
        "{removed}"
    );
    assert!(doc.assembly().component(connector).is_none());
    assert!(doc.feature(hole).is_none(), "the hole is left: {removed}");
    for c in &fasteners {
        assert!(
            doc.assembly().component(*c).is_none(),
            "a fastener is left: {removed}"
        );
    }
    assert!(same(&placed(&doc, occurrence(&t)), &t_at));
    assert!(same(&placed(&doc, occurrence(&p)), &p_at));
    // Undo: the connector, its hole and its fasteners back.
    command(&mut doc, json!({"cmd": "undo"})).unwrap();
    all_ok(&doc);
    assert!(doc.assembly().component(connector).is_some());
    assert!(doc.feature(hole).is_some());
    for c in &fasteners {
        assert!(doc.assembly().component(*c).is_some());
    }
    assert!(same(&placed(&doc, occurrence(&t)), &t_at));
    assert!(same(&placed(&doc, occurrence(&p)), &p_at));
}

/// Joins three blocks to a member that an edit will take away, `at` being the
/// path to it: `A` to the member, `B` to `A` with `A` as the joint's first
/// side, and `C` in a rigid group with `A`. Each was somewhere else before.
fn chain_on(doc: &mut Document<MockKernel>, at: &str) -> [OccurrenceUid; 3] {
    let before = [[0.0, 700.0, 0.0], [0.0, 300.0, 70.0], [90.0, 800.0, 20.0]];
    let [a, b, c] = [0, 1, 2].map(|i| {
        let at = Transform::translation(before[i]);
        doc.create_component(Some(["A", "B", "C"][i]), at, false)
            .unwrap()
            .1
    });
    command(
        doc,
        json!({"cmd": "add_rigid_group", "occurrences": [a.to_string(), c.to_string()]}),
    )
    .unwrap();
    for (first, second) in [(a, at.to_owned()), (a, b.to_string())] {
        let joint = command(
            doc,
            json!({"cmd": "add_joint", "kind": "rigid",
                   "a": {"occurrence": first.to_string(), "geometry": "xy"},
                   "b": {"occurrence": second, "geometry": "xy"}}),
        )
        .unwrap();
        assert_eq!(joint["error"], Value::Null, "{joint}");
    }
    all_ok(doc);
    // The joints moved all three, so none is where its own transform has it.
    for (o, from) in [a, b, c].into_iter().zip(before) {
        assert!(!close(placed(doc, o).translation, from), "{o} did not move");
    }
    [a, b, c]
}

/// The occurrence of a component that is placed once.
fn only(doc: &Document<MockKernel>, component: ComponentUid) -> OccurrenceUid {
    let mut all = doc
        .assembly()
        .occurrences
        .iter()
        .filter(|o| o.component == component);
    let one = all.next().unwrap().uid;
    assert!(all.next().is_none());
    one
}

/// How far each of `members` went from `before`.
fn moved_by(
    doc: &Document<MockKernel>,
    members: &[OccurrenceUid],
    before: &[Transform],
) -> Vec<[f64; 3]> {
    members
        .iter()
        .zip(before)
        .map(|(o, was)| {
            let now = placed(doc, *o).translation;
            [0, 1, 2].map(|i| now[i] - was.translation[i])
        })
        .collect()
}

#[test]
fn what_is_joined_on_stays_when_a_spacing_set_gets_fewer_members() {
    let mut doc = design();
    let post = first(&mut doc, "p30", [0.0; 3], 1000.0);
    let on = derived(&doc, component(&post));
    let set = place(
        &mut doc,
        json!({"part": {"source": "S1"},
               "at": {"occurrence": post["occurrence"],
                      "geometry": {"mount": format!("{on}:mount(slot_x+_1)")}},
               "length": 200,
               "spacing": {"mode": "centre", "distance": 300}}),
    );
    all_ok(&doc);
    let members: Vec<ComponentUid> = set["set"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c.as_str().unwrap().parse().unwrap())
        .collect();
    assert_eq!(members.len(), 5, "{set}");
    let at: Vec<OccurrenceUid> = members.iter().map(|c| only(&doc, *c)).collect();
    let chain = chain_on(&mut doc, &at[4].to_string());
    let chain_at = chain.map(|o| placed(&doc, o));
    let stay = &at[..3];
    let stay_at: Vec<Transform> = stay.iter().map(|o| placed(&doc, *o)).collect();
    // Members 30 wide on 1000: their middles at 15, 315, 615, 915 and 985,
    // then at 15, 515 and 985.
    let edited = command(
        &mut doc,
        json!({"cmd": "build_edit", "component": members[0], "spacing": {"distance": 500}}),
    )
    .unwrap();
    all_ok(&doc);
    assert_eq!(edited["count"], 3, "{edited}");
    assert!(doc.assembly().occurrence(at[4]).is_none());
    for (o, was) in chain.iter().zip(&chain_at) {
        let now = placed(&doc, *o);
        assert!(same(&now, was), "{o}: {now:?}, was {was:?}");
    }
    let moved = moved_by(&doc, stay, &stay_at);
    for (by, wanted) in moved.iter().zip([0.0, 200.0, 370.0]) {
        assert!(close(*by, [0.0, 0.0, wanted]), "{moved:?}");
    }
}

#[test]
fn what_is_joined_on_stays_when_a_timber_frame_loses_a_member() {
    let mut doc = design();
    let made = command(
        &mut doc,
        json!({"cmd": "build_frame", "kind": "wall", "part": part("rows98"),
               "start": [0, 0, 0], "end": [1800, 0, 0], "height": 2400, "spacing": 400}),
    )
    .unwrap();
    all_ok(&doc);
    let stud = |doc: &Document<MockKernel>, key: &str| {
        query(doc, json!({"query": "build_parts"}))["parts"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["frame"] == made["frame"] && p["member"] == key)
            .map(|p| only(doc, component(p)))
    };
    let own: ComponentUid = made["frame_component"].as_str().unwrap().parse().unwrap();
    let frame = only(&doc, own);
    // Held, so that the chain is what moves when it is joined.
    doc.set_occurrence_grounded(frame, true).unwrap();
    let going = stud(&doc, "stud.4").unwrap();
    let chain = chain_on(&mut doc, &format!("{frame}/{going}"));
    let chain_at = chain.map(|o| placed(&doc, o));
    let stay = ["stud.start", "stud.1", "stud.2", "stud.end"].map(|k| stud(&doc, k).unwrap());
    let stay_at = stay.map(|o| placed(&doc, o));
    // Studs at every 600 in place of every 400: the third and fourth go.
    command(
        &mut doc,
        json!({"cmd": "build_edit", "component": made["frame"], "frame": {"spacing": 600}}),
    )
    .unwrap();
    all_ok(&doc);
    assert!(doc.assembly().occurrence(going).is_none());
    for (o, was) in chain.iter().zip(&chain_at) {
        let now = placed(&doc, *o);
        assert!(same(&now, was), "{o}: {now:?}, was {was:?}");
    }
    let moved = moved_by(&doc, &stay, &stay_at);
    for (by, wanted) in moved.iter().zip([0.0, 200.0, 400.0, 0.0]) {
        assert!(close(*by, [wanted, 0.0, 0.0]), "{moved:?}");
    }
}
