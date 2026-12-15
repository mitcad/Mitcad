// SPDX-License-Identifier: MIT
//! Joints of the root that work against each other because their sides are
//! on two parts of one rigid placement (mitcad#4701), with the mock
//! kernel, built like the report: the root holds Component1:1 and
//! Subroot:1, a subassembly holding Component2:1 and its pasted copy
//! Component2:2, 1000 along x. A rigid joint of the root from each copy to
//! a different place on Component1:1: while Subroot:1 is rigid, both act
//! on its one body and the second fails, in words that name the parts and
//! Subroot:1 as rigid and point to Flexible on its row; once Subroot:1 is
//! Flexible, both hold, each placing its copy alone.
//!
//! - The same words when the other relation is an As-Built Joint or a
//!   Constraint Set row.
//! - Unchanged words where Flexible would not free the parts (a rigid
//!   group of the subassembly joins them, both grounded in it) and where
//!   no rigid placement is the cause (two joints on one top-level
//!   occurrence); at the root, the two copies are placed independently.
//!
//! The components have no bodies: the joints are on fixed points of their
//! coordinates.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

/// Where the joints put the copies on Component1:1: 200 apart along y,
/// while the copies are 1000 apart along x in Subroot.
const A: Vec3 = [0.0, 0.0, 50.0];
const B: Vec3 = [0.0, 200.0, 50.0];

/// The new words while Subroot:1 is rigid.
const POINTED: &str = "work against each other: Component2:1 and Component2:2 both move with \
                       Subroot:1, which is rigid; select Flexible on its row in the Browser so \
                       that its parts move apart";

/// The words of a conflict a rigid placement does not cause.
const PRESENT: &str = "Joint1 and Joint2 work against each other and cannot all hold: free a \
                       motion of one of them, or remove one of them";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A command's answer, or its refusal as `{"refused": words}`.
fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    match doc.command(&command.to_string()) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => json!({"refused": e.to_string()}),
    }
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

struct Layout {
    doc: Document<MockKernel>,
    component1: OccurrenceUid,
    subroot: OccurrenceUid,
    copy1: OccurrenceUid,
    copy2: OccurrenceUid,
}

/// The reporter's layout; `inside` runs with Subroot active, after both
/// copies are placed in it.
fn layout(inside: impl FnOnce(&mut Document<MockKernel>, OccurrenceUid, OccurrenceUid)) -> Layout {
    let mut doc = Document::new(MockKernel::default());
    let (_, component1) = doc
        .create_component(Some("Component1"), Transform::IDENTITY, true)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, subroot) = doc
        .create_component(
            Some("Subroot"),
            Transform::translation([0.0, 500.0, 0.0]),
            true,
        )
        .unwrap();
    let (_, copy1) = doc
        .create_component(Some("Component2"), Transform::IDENTITY, false)
        .unwrap();
    let copy2 = doc
        .copy_occurrence(copy1, Some(Transform::translation([1000.0, 0.0, 0.0])))
        .unwrap();
    inside(&mut doc, copy1, copy2);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let names = |o: OccurrenceUid| doc.assembly().occurrence_name(o);
    assert_eq!(names(copy1), "Component2:1");
    assert_eq!(names(copy2), "Component2:2");
    assert_eq!(names(subroot), "Subroot:1");
    assert!(!doc.is_flexible(subroot));
    Layout {
        doc,
        component1,
        subroot,
        copy1,
        copy2,
    }
}

/// A rigid joint of the active component from `part`'s origin to `at` on
/// Component1:1.
fn join(doc: &mut Document<MockKernel>, part: &str, at: Vec3) -> Value {
    command(
        doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": part, "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Component1:1", "geometry": {"point": at}}}),
    )
}

/// The first notice of a failed feature, or its refusal's words.
fn notice(doc: &Document<MockKernel>, result: &Value) -> Value {
    if let Some(words) = result["refused"].as_str() {
        return json!({"message": words});
    }
    let uid = result["uid"]
        .as_str()
        .unwrap_or_else(|| panic!("a feature: {result}"));
    let feature = query(doc, json!({"query": "feature", "uid": uid}));
    feature["notices"][0].clone()
}

impl Layout {
    /// Where a path from the root puts its last occurrence's origin.
    fn at(&self, path: &[OccurrenceUid]) -> Vec3 {
        self.doc.path_transform(path).apply_point([0.0; 3])
    }

    /// Where a point of Component1:1 is in the root.
    fn on_component1(&self, point: Vec3) -> Vec3 {
        self.doc
            .path_transform(&[self.component1])
            .apply_point(point)
    }

    fn all_solved(&self) {
        let joints = query(&self.doc, json!({"query": "joints"}));
        for joint in joints["joints"].as_array().unwrap() {
            assert_eq!(joint["solved"], true, "{joints}");
        }
    }
}

/// The report's case: the second joint fails in words that point to
/// Flexible on Subroot:1's row; Flexible, both hold.
#[test]
fn joints_on_two_parts_of_a_rigid_placement_point_to_flexible() {
    let mut l = layout(|_, _, _| {});
    let first = join(&mut l.doc, "Subroot:1/Component2:1", A);
    assert_eq!(first["error"], Value::Null, "{first}");
    assert_near(
        l.at(&[l.subroot, l.copy1]),
        l.on_component1(A),
        "Component2:1 on its place",
    );
    let second = join(&mut l.doc, "Subroot:1/Component2:2", B);
    let notice = notice(&l.doc, &second);
    let message = notice["message"].as_str().unwrap_or_default();
    assert_eq!(message, format!("Joint1 and Joint2 {POINTED}"), "{second}");
    // Names, never uids, in what a person reads.
    for uid in [l.subroot, l.copy1, l.copy2] {
        assert!(!message.contains(&uid.to_string()), "{message}");
    }
    // The joints and the placement painted.
    let places = notice["places"].as_array().cloned().unwrap_or_default();
    assert!(
        places.contains(&json!({"kind": "occurrence", "path": l.subroot.to_string()})),
        "{places:?}"
    );
    let joints: Vec<&Value> = places.iter().filter(|p| p["kind"] == "joint").collect();
    assert_eq!(joints.len(), 2, "{places:?}");

    // Flexible on Subroot:1's row: both hold, each copy where its joint
    // puts it; Subroot:1 and its design's own placements stay.
    l.doc.set_occurrence_flexible(l.subroot, true).unwrap();
    l.all_solved();
    assert_near(
        l.at(&[l.subroot, l.copy1]),
        l.on_component1(A),
        "Component2:1 on its place",
    );
    assert_near(
        l.at(&[l.subroot, l.copy2]),
        l.on_component1(B),
        "Component2:2 on its place",
    );
    assert_near(l.at(&[l.subroot]), [0.0, 500.0, 0.0], "Subroot:1 stays");
    let made = |o: OccurrenceUid| {
        l.doc
            .assembly()
            .occurrence(o)
            .unwrap()
            .transform
            .apply_point([0.0; 3])
    };
    assert_near(made(l.copy1), [0.0; 3], "Subroot's own Component2:1");
    assert_near(
        made(l.copy2),
        [1000.0, 0.0, 0.0],
        "Subroot's own Component2:2",
    );
}

/// Made Flexible first, as the guide's gantry: both joints hold as made.
#[test]
fn joints_on_two_parts_of_a_flexible_placement_hold() {
    let mut l = layout(|_, _, _| {});
    l.doc.set_occurrence_flexible(l.subroot, true).unwrap();
    for (part, at) in [("Component2:1", A), ("Component2:2", B)] {
        let joint = join(&mut l.doc, &format!("Subroot:1/{part}"), at);
        assert_eq!(joint["solved"], true, "{joint}");
    }
    l.all_solved();
    assert_near(
        l.at(&[l.subroot, l.copy1]),
        l.on_component1(A),
        "Component2:1",
    );
    assert_near(
        l.at(&[l.subroot, l.copy2]),
        l.on_component1(B),
        "Component2:2",
    );
}

/// The same words with an As-Built Joint as the other relation: it holds
/// Component2:1 to Component1:1 where they are, so the later joint on
/// Component2:2 cannot hold. (An As-Built Joint holds its sides where they
/// are at its point of the timeline, so a new one is not the one that
/// fails; when an earlier edit makes it fail, its words come from the same
/// code as a joint's.)
#[test]
fn an_as_built_joint_and_a_joint_on_two_parts_point_to_flexible() {
    let mut l = layout(|_, _, _| {});
    let path = format!("{}/{}", l.subroot, l.copy1);
    let held = command(
        &mut l.doc,
        json!({"cmd": "add_as_built_joint", "kind": "rigid",
               "a": path, "b": l.component1.to_string()}),
    );
    assert_eq!(held["error"], Value::Null, "{held}");
    let name = held["name"].as_str().unwrap().to_owned();
    let second = join(&mut l.doc, "Subroot:1/Component2:2", B);
    let notice = notice(&l.doc, &second);
    let message = notice["message"].as_str().unwrap_or_default();
    assert!(message.contains(&name), "{message}");
    assert!(message.contains(POINTED), "{message}");
}

/// The same words with a Constraint Set row as the failing relation.
#[test]
fn a_constraint_row_against_a_joint_on_two_parts_points_to_flexible() {
    let mut l = layout(|_, _, _| {});
    let first = join(&mut l.doc, "Subroot:1/Component2:1", A);
    assert_eq!(first["error"], Value::Null, "{first}");
    // Joint1 keeps Component2:2's xy plane 50 off Component1:1's (A is 50
    // up): a row asking for 20 cannot hold.
    let set = json!({"cmd": "add_constraint_set", "component": "C0",
                     "rows": [{"type": "align", "flip": true, "offset": 20,
                               "a": {"occurrence": "Subroot:1/Component2:2", "geometry": "xy"},
                               "b": {"occurrence": "Component1:1", "geometry": "xy"}}]});
    let refused = command(&mut l.doc, set);
    let notice = notice(&l.doc, &refused);
    let message = notice["message"].as_str().unwrap_or_default();
    assert!(message.contains(POINTED), "{refused} {notice}");
    assert!(message.starts_with("Joint1 and "), "{refused} {notice}");
}

/// A rigid group of Subroot on both copies: Flexible would not free them,
/// so the words stay as they are.
#[test]
fn parts_a_rigid_group_joins_keep_the_present_words() {
    let mut l = layout(|doc, _, _| {
        let group = command(
            doc,
            json!({"cmd": "add_rigid_group",
                   "occurrences": ["Component2:1", "Component2:2"]}),
        );
        assert_eq!(group["error"], Value::Null, "{group}");
    });
    join(&mut l.doc, "Subroot:1/Component2:1", A);
    let second = join(&mut l.doc, "Subroot:1/Component2:2", B);
    let notice = notice(&l.doc, &second);
    let message = notice["message"].as_str().unwrap_or_default();
    assert_eq!(message, PRESENT, "{second}");
}

/// Both copies grounded in Subroot: Flexible would not free them either.
#[test]
fn parts_grounded_in_the_placement_keep_the_present_words() {
    let mut l = layout(|doc, copy1, copy2| {
        doc.set_occurrence_grounded(copy1, true).unwrap();
        doc.set_occurrence_grounded(copy2, true).unwrap();
    });
    join(&mut l.doc, "Subroot:1/Component2:1", A);
    let second = join(&mut l.doc, "Subroot:1/Component2:2", B);
    let notice = notice(&l.doc, &second);
    let message = notice["message"].as_str().unwrap_or_default();
    assert_eq!(message, PRESENT, "{second}");
}

/// The copies at the root: each joint places its copy alone, as before;
/// two joints on one copy keep their present words.
#[test]
fn at_the_root_the_copies_are_independent() {
    let mut doc = Document::new(MockKernel::default());
    let (_, component1) = doc
        .create_component(Some("Component1"), Transform::IDENTITY, true)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, copy1) = doc
        .create_component(
            Some("Component2"),
            Transform::translation([0.0, 500.0, 0.0]),
            true,
        )
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let copy2 = doc
        .copy_occurrence(copy1, Some(Transform::translation([1000.0, 500.0, 0.0])))
        .unwrap();
    for (part, at) in [("Component2:1", A), ("Component2:2", B)] {
        let joint = join(&mut doc, part, at);
        assert_eq!(joint["solved"], true, "{joint}");
    }
    let on = |doc: &Document<MockKernel>, p: Vec3| doc.path_transform(&[component1]).apply_point(p);
    let at = |doc: &Document<MockKernel>, o: OccurrenceUid| {
        doc.path_transform(&[o]).apply_point([0.0; 3])
    };
    assert_near(at(&doc, copy1), on(&doc, A), "Component2:1");
    assert_near(at(&doc, copy2), on(&doc, B), "Component2:2");

    // A third joint on Component2:1 to another place: two joints on one
    // top-level occurrence, which no placement ties.
    let third = join(&mut doc, "Component2:1", [0.0, -300.0, 50.0]);
    let notice = notice(&doc, &third);
    let message = notice["message"].as_str().unwrap_or_default();
    assert!(
        message.contains("work against each other and cannot all hold"),
        "{third}"
    );
    assert!(!message.contains("select Flexible"), "{message}");
}
