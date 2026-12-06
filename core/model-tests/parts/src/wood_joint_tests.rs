// SPDX-License-Identifier: MIT
//! Wood Joint (mitcad#2604) in documents with the mock kernel: what reaches
//! the kernel for a grown joint (a dado), a through one (a box joint) and
//! loose pieces (a loose tenon, dowels), the parts changed under their ids,
//! the loose pieces new bodies, the refusals and a size edit. The volumes
//! are checked with OCCT in `cli.wood_joint`
//! (`tools/cli/tests/wood_joint.json`). Joints between members placed as
//! sibling components, as Build places timber (mitcad#2825): each member
//! changed in its own component and coordinates, a size edit and an undo,
//! Mortise and Tenon's too, and a member placed twice refused.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ModelError, Transform};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn line(start: [f64; 3], end: [f64; 3]) -> Curve3 {
    Curve3::Line { start, end }
}

fn body(text: &str) -> BodyUid {
    text.parse().unwrap()
}

/// Mortise and Tenon's boards: the rail Box1 (F1.b0) 100 long to x = 0,
/// 20 across and 60 high, its end face F1:side1 at x = 0; the post Box2
/// (F2.b0) 40 x 40 x 100 from x = 0 on, across the rail's end.
fn boards() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    *doc.kernel().curves.borrow_mut() = vec![
        line([0.0, 0.0, 0.0], [0.0, 20.0, 0.0]),
        line([0.0, 20.0, 0.0], [0.0, 20.0, 60.0]),
        line([0.0, 20.0, 60.0], [0.0, 0.0, 60.0]),
        line([0.0, 0.0, 60.0], [0.0, 0.0, 0.0]),
    ];
    for (corner, size) in [([-100, 0], [100, 20, 60]), ([0, -10], [40, 40, 100])] {
        add(
            &mut doc,
            json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
                   "length": size[0], "width": size[1], "height": size[2],
                   "operation": "new_body"}),
        )
        .unwrap();
    }
    doc
}

/// A joint of `kind` from the rail's end into the post, with `more`
/// fields.
fn joint(kind: &str, more: Value) -> Value {
    let mut def = json!({"type": "wood_joint", "kind": kind, "body": "F1.b0", "face": "F1:side1",
                         "other": "F2.b0"});
    for (key, value) in more.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

/// The extrusions that reached the kernel: (start offset, distance) each.
fn extrusions(doc: &Document<MockKernel>) -> Vec<(f64, f64)> {
    let number = |text: &str, after: &str, until: &str| -> f64 {
        let from = text.find(after).unwrap() + after.len();
        let to = from + text[from..].find(until).unwrap();
        text[from..to].parse().unwrap()
    };
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .map(|spec| {
            assert!(
                spec.contains("along [1.0, 0.0, 0.0]"),
                "out of the rail's end: {spec}"
            );
            (
                number(spec, "from offset ", ":"),
                number(spec, "distance ", " taper"),
            )
        })
        .collect()
}

fn assert_extrusions(doc: &Document<MockKernel>, expected: &[(f64, f64)]) {
    let got = extrusions(doc);
    assert_eq!(got.len(), expected.len(), "{got:?}");
    for (g, e) in got.iter().zip(expected) {
        assert!(
            (g.0 - e.0).abs() < 1e-9 && (g.1 - e.1).abs() < 1e-9,
            "{got:?} against {expected:?}"
        );
    }
}

fn history(doc: &Document<MockKernel>, uid: &str) -> String {
    doc.body_shape(body(uid)).unwrap().history.clone()
}

fn body_uids(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["uid"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_dado_grows_the_whole_end_and_cuts_its_housing() {
    let mut doc = boards();
    let uid = add(&mut doc, joint("dado", json!({"depth": 6}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // The housing from the end face, 0.1 past the end; the end from 0.3
    // inside the rail (5 % of the depth).
    assert_extrusions(&doc, &[(0.0, 6.1), (-0.3, 6.3)]);
    assert!(history(&doc, "F1.b0").starts_with("join(box(F1"));
    assert!(history(&doc, "F2.b0").starts_with("cut(box(F2"));
    assert_eq!(body_uids(&doc), ["F1.b0", "F2.b0"]);
    // The rail's whole 20 x 60 end, 6 out.
    let bounds = doc.body_shape(body("F1.b0")).unwrap().bounds.unwrap();
    assert!((bounds.max[0] - 6.0).abs() < 1e-9, "{bounds:?}");
    // Stored as given: the defaults left out.
    let stored = query(&doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(stored["def"]["type"], "wood_joint", "{stored}");
    assert_eq!(stored["def"]["kind"], "dado", "{stored}");
    for key in ["clearance", "flip", "count", "body_depth"] {
        assert!(stored["def"].get(key).is_none(), "{key} in {stored}");
    }
    assert_eq!(stored["name"], "WoodJoint1", "{stored}");
}

#[test]
fn a_box_joint_takes_its_fingers_through_the_other_part() {
    let mut doc = boards();
    let uid = add(&mut doc, joint("box_joint", json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // Two fingers of three, through the post's 40: their slots run 0.1
    // past it and 1 more, the fingers from 0.5 inside the rail; both of
    // one length, extruded together.
    assert_extrusions(&doc, &[(0.0, 41.1), (-0.5, 40.5)]);
    let bounds = doc.body_shape(body("F1.b0")).unwrap().bounds.unwrap();
    assert!((bounds.max[0] - 40.0).abs() < 1e-9, "{bounds:?}");
}

#[test]
fn loose_pieces_are_new_bodies_in_holes_of_both_parts() {
    let mut doc = boards();
    let uid = add(
        &mut doc,
        joint(
            "loose_tenon",
            json!({"width": 40, "thickness": 8, "depth": 20, "body_depth": 15}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // One hole through both parts from 15.1 inside the rail to 20.1 into
    // the post; the tenon from 15 inside the rail to 20 into the post.
    assert_extrusions(&doc, &[(-15.1, 35.2), (-15.0, 35.0)]);
    assert!(history(&doc, "F1.b0").starts_with("cut(box(F1"));
    assert!(history(&doc, "F2.b0").starts_with("cut(box(F2"));
    assert_eq!(body_uids(&doc), ["F1.b0", "F2.b0", "F3.b0"]);

    // Three dowels: three holes extruded together, each dowel apart.
    let mut doc = boards();
    let uid = add(
        &mut doc,
        joint(
            "dowel",
            json!({"diameter": 8, "depth": 20, "count": 3, "start_offset": 5, "end_offset": 5}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_extrusions(
        &doc,
        &[(-20.1, 40.2), (-20.0, 40.0), (-20.0, 40.0), (-20.0, 40.0)],
    );
    assert_eq!(
        body_uids(&doc),
        ["F1.b0", "F2.b0", "F3.b0", "F3.b1", "F3.b2"]
    );
}

#[test]
fn a_joint_that_does_not_reach_the_other_part_is_refused() {
    let mut doc = boards();
    *doc.kernel().touch.borrow_mut() = Some(vec![false]);
    let uid = add(&mut doc, joint("dado", json!({"depth": 6}))).unwrap();
    assert_eq!(error(&doc, uid), "the joint does not reach the other part");
}

#[test]
fn inconsistent_definitions_are_refused_before_they_are_added() {
    let mut doc = boards();
    let refused = |doc: &mut Document<MockKernel>, kind: &str, more: Value| -> String {
        add(doc, joint(kind, more)).unwrap_err().to_string()
    };
    let same = refused(&mut doc, "dado", json!({"depth": 6, "other": "F1.b0"}));
    assert!(
        same.contains("the joint needs two different parts"),
        "{same}"
    );
    let depth = refused(&mut doc, "dado", json!({}));
    assert!(depth.contains("the joint needs a depth"), "{depth}");
    let unused = refused(&mut doc, "bridle", json!({"thickness": 8, "depth": 6}));
    assert!(
        unused.contains("this kind of joint does not use the field depth"),
        "{unused}"
    );
    let zero = refused(
        &mut doc,
        "tongue_and_groove",
        json!({"depth": 6, "thickness": 0}),
    );
    assert!(
        zero.contains("the joint's thickness must be greater than zero"),
        "{zero}"
    );
    let count = refused(&mut doc, "box_joint", json!({"count": 1}));
    assert!(
        count.contains("the joint's count must be a whole number from 2 to 1000"),
        "{count}"
    );
    // A kind there is none of is not read as a definition.
    let kind: Result<mitcad_model::features::FeatureDef<mitcad_model::features::ValueInput>, _> =
        serde_json::from_value(
            json!({"type": "wood_joint", "kind": "nail", "body": "F1.b0", "face": "F1:side1",
               "other": "F2.b0"}),
        );
    assert!(kind.is_err());
}

#[test]
fn a_tongue_thicker_than_the_end_is_refused_in_words() {
    let mut doc = boards();
    let uid = add(
        &mut doc,
        joint("tongue_and_groove", json!({"depth": 10, "thickness": 24})),
    )
    .unwrap();
    assert_eq!(
        error(&doc, uid),
        "the tongue (24 mm) is thicker than the end face (20 mm)"
    );
}

#[test]
fn editing_the_depth_recomputes_both_parts() {
    let mut doc = boards();
    add(&mut doc, joint("dado", json!({"depth": 6}))).unwrap();
    let parameters = query(&doc, json!({"query": "parameters"}));
    let depth = parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["comment"] == "WoodJoint1 depth")
        .expect("the depth's parameter")["name"]
        .as_str()
        .unwrap()
        .to_owned();
    doc.kernel().specs.borrow_mut().clear();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": depth, "value": 10}),
    );
    assert_extrusions(&doc, &[(0.0, 10.1), (-0.5, 10.5)]);
    let bounds = doc.body_shape(body("F1.b0")).unwrap().bounds.unwrap();
    assert!((bounds.max[0] - 10.0).abs() < 1e-9, "{bounds:?}");
}

// The shaped kinds (second round): what changes, and the refusals.

/// How many extrusions reached the kernel.
fn extrusion_count(doc: &Document<MockKernel>) -> usize {
    doc.kernel().specs.borrow().len()
}

#[test]
fn shaped_joints_grow_or_cut_their_parts() {
    // Kind and fields, extrusions, the rail's and the post's first
    // operation, the bodies after.
    let cases = [
        (
            "dovetail_half_blind",
            json!({"depth": 12, "count": 2, "width": 10}),
            4,
            "join(",
            vec!["F1.b0", "F2.b0"],
        ),
        (
            "dovetail_sliding",
            json!({"depth": 10, "thickness": 8}),
            // The tongue; the groove routed: one sweep, the bit turned at
            // both ends (mitcad#2604, step 6).
            4,
            "join(",
            vec!["F1.b0", "F2.b0"],
        ),
        (
            "scarf",
            json!({"depth": 30}),
            2,
            "join(",
            vec!["F1.b0", "F2.b0"],
        ),
        (
            "biscuit",
            json!({"depth": 8}),
            3,
            "cut(",
            vec!["F1.b0", "F2.b0", "F3.b0"],
        ),
        (
            "pocket_hole",
            json!({"depth": 25}),
            3,
            "cut(",
            vec!["F1.b0", "F2.b0"],
        ),
        (
            "miter_spline",
            json!({"depth": 10, "thickness": 4}),
            2,
            "cut(",
            vec!["F1.b0", "F2.b0", "F3.b0"],
        ),
    ];
    for (kind, more, count, rail, bodies) in cases {
        let mut doc = boards();
        let uid = add(&mut doc, joint(kind, more)).unwrap();
        assert_eq!(status(&doc, uid), FeatureStatus::Ok, "{kind}");
        assert_eq!(extrusion_count(&doc), count, "{kind}");
        assert!(history(&doc, "F1.b0").starts_with(rail), "{kind}");
        assert!(history(&doc, "F2.b0").starts_with("cut("), "{kind}");
        assert_eq!(body_uids(&doc), bodies, "{kind}");
    }
}

#[test]
fn shaped_joints_refuse_what_does_not_fit() {
    let mut doc = boards();
    let refused = |doc: &mut Document<MockKernel>, kind: &str, more: Value| -> String {
        add(doc, joint(kind, more)).unwrap_err().to_string()
    };
    let thickness = refused(&mut doc, "dovetail_sliding", json!({"depth": 10}));
    assert!(
        thickness.contains("the joint needs a thickness"),
        "{thickness}"
    );
    let flip = refused(&mut doc, "biscuit", json!({"depth": 8, "flip": true}));
    assert!(
        flip.contains("this kind of joint does not use the field flip"),
        "{flip}"
    );
    let angle = refused(
        &mut doc,
        "dovetail_half_blind",
        json!({"depth": 12, "angle": 1.0}),
    );
    assert!(
        angle.contains("the dovetail's angle must be between 0 and 30 degrees"),
        "{angle}"
    );
    let pilot = refused(
        &mut doc,
        "pocket_hole",
        json!({"depth": 25, "pilot_diameter": 0}),
    );
    assert!(
        pilot.contains("the pocket hole's pilot diameter must be greater than zero"),
        "{pilot}"
    );
    // Too wide tails, found when the joint is built.
    let uid = add(
        &mut doc,
        joint(
            "dovetail_half_blind",
            json!({"depth": 12, "count": 2, "width": 27}),
        ),
    )
    .unwrap();
    assert_eq!(
        error(&doc, uid),
        "the dovetails' wide ends (30.2 mm with the clearance) leave no pins between them \
         (30 mm apart)"
    );
}

// Members placed as sibling components (mitcad#2825).

/// The boards as Build places timber members: the rail and the post each
/// a body of a component of its own placed once in the root, where they
/// meet as `boards()` has them. The rail's box runs from x = 0 to 100 in
/// its component, placed 100 back along x; the post's from x = -10 to 30,
/// placed 10 along x.
struct Members {
    doc: Document<MockKernel>,
    rail: BodyUid,
    post: BodyUid,
    components: [ComponentUid; 2],
    occurrences: [String; 2],
}

fn members() -> Members {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    *doc.kernel().curves.borrow_mut() = vec![
        line([0.0, 0.0, 0.0], [0.0, 20.0, 0.0]),
        line([0.0, 20.0, 0.0], [0.0, 20.0, 60.0]),
        line([0.0, 20.0, 60.0], [0.0, 0.0, 60.0]),
        line([0.0, 0.0, 60.0], [0.0, 0.0, 0.0]),
    ];
    let mut bodies = Vec::new();
    let mut components = Vec::new();
    let mut occurrences = Vec::new();
    for (name, at, corner, size) in [
        ("Rail", -100.0, [0, 0], [100, 20, 60]),
        ("Post", 10.0, [-10, -10], [40, 40, 100]),
    ] {
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (component, occurrence) = doc
            .create_component(Some(name), Transform::translation([at, 0.0, 0.0]), true)
            .unwrap();
        let uid = add(
            &mut doc,
            json!({"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
                   "length": size[0], "width": size[1], "height": size[2],
                   "operation": "new_body"}),
        )
        .unwrap();
        bodies.push(BodyUid::new(uid, 0));
        components.push(component);
        occurrences.push(occurrence.to_string());
    }
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Members {
        doc,
        rail: bodies[0],
        post: bodies[1],
        components: [components[0], components[1]],
        occurrences: [occurrences[0].clone(), occurrences[1].clone()],
    }
}

impl Members {
    /// A wood joint of `kind` in the root from the rail's end into the
    /// post, each picked where its occurrence places it, with `more`.
    fn joint(&self, kind: &str, more: Value) -> Value {
        let mut def = json!({"type": "wood_joint", "kind": kind,
                             "body": self.rail.to_string(),
                             "face": format!("{}:side1", self.rail.feature),
                             "other": self.post.to_string(),
                             "body_occurrence": self.occurrences[0],
                             "other_occurrence": self.occurrences[1]});
        for (key, value) in more.as_object().unwrap() {
            def[key] = value.clone();
        }
        def
    }

    fn history(&self, body: BodyUid) -> String {
        self.doc.body_shape(body).unwrap().history.clone()
    }

    /// The rail's far end in its own component: 100 before the joint.
    fn rail_end(&self) -> f64 {
        self.doc.body_shape(self.rail).unwrap().bounds.unwrap().max[0]
    }

    /// Both members are in their own components still.
    fn assert_in_place(&self) {
        assert_eq!(self.doc.body_component(self.rail), Some(self.components[0]));
        assert_eq!(self.doc.body_component(self.post), Some(self.components[1]));
    }
}

#[test]
fn a_dado_between_sibling_members_changes_each_in_its_component() {
    let mut m = members();
    let def = m.joint("dado", json!({"depth": 6}));
    let uid = add(&mut m.doc, def).unwrap();
    assert_eq!(status(&m.doc, uid), FeatureStatus::Ok);
    // Made where the design shows the members: out of the rail's end at
    // x = 0, as between the boards of one component.
    assert_extrusions(&m.doc, &[(0.0, 6.1), (-0.3, 6.3)]);
    // Each member read where it is placed, changed there and moved back
    // into its own component.
    assert!(
        m.history(m.rail).starts_with("moved(join(moved(box("),
        "{}",
        m.history(m.rail)
    );
    assert!(
        m.history(m.post).starts_with("moved(cut(moved(box("),
        "{}",
        m.history(m.post)
    );
    // The rail's end grew 6 in its own coordinates.
    assert!((m.rail_end() - 106.0).abs() < 1e-9, "{}", m.rail_end());
    m.assert_in_place();
    // The paths are stored with the joint.
    let stored = query(&m.doc, json!({"query": "feature", "uid": uid}));
    assert_eq!(
        stored["def"]["body_occurrence"], m.occurrences[0],
        "{stored}"
    );
    assert_eq!(
        stored["def"]["other_occurrence"], m.occurrences[1],
        "{stored}"
    );
    // In the root, which holds both members' occurrences.
    assert!(stored.get("component").is_none(), "{stored}");

    // A size edit rebuilds both members.
    let parameters = query(&m.doc, json!({"query": "parameters"}));
    let depth = parameters
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["comment"] == "WoodJoint1 depth")
        .expect("the depth's parameter")["name"]
        .as_str()
        .unwrap()
        .to_owned();
    m.doc.kernel().specs.borrow_mut().clear();
    command(
        &mut m.doc,
        json!({"cmd": "set_parameter", "name": depth, "value": 10}),
    );
    assert_extrusions(&m.doc, &[(0.0, 10.1), (-0.5, 10.5)]);
    assert!((m.rail_end() - 110.0).abs() < 1e-9, "{}", m.rail_end());
    m.assert_in_place();

    // One undo takes the edit back, another the joint.
    m.doc.undo().unwrap();
    assert!((m.rail_end() - 106.0).abs() < 1e-9, "{}", m.rail_end());
    m.doc.undo().unwrap();
    assert!((m.rail_end() - 100.0).abs() < 1e-9, "{}", m.rail_end());
    assert!(
        m.history(m.rail).starts_with("box("),
        "{}",
        m.history(m.rail)
    );
    assert!(
        m.history(m.post).starts_with("box("),
        "{}",
        m.history(m.post)
    );
    m.assert_in_place();
}

#[test]
fn bridles_and_loose_tenons_between_sibling_members() {
    let mut m = members();
    let def = m.joint("bridle", json!({"thickness": 8}));
    let uid = add(&mut m.doc, def).unwrap();
    assert_eq!(status(&m.doc, uid), FeatureStatus::Ok);
    assert!(
        m.history(m.rail).starts_with("moved(join("),
        "{}",
        m.history(m.rail)
    );
    assert!(
        m.history(m.post).starts_with("moved(cut("),
        "{}",
        m.history(m.post)
    );
    // Through the post's 40.
    assert!((m.rail_end() - 140.0).abs() < 1e-9, "{}", m.rail_end());
    m.assert_in_place();

    // A loose tenon: holes in both members, the tenon a body of the
    // joint's component (the root).
    let mut m = members();
    let def = m.joint(
        "loose_tenon",
        json!({"width": 40, "thickness": 8, "depth": 20, "body_depth": 15}),
    );
    let uid = add(&mut m.doc, def).unwrap();
    assert_eq!(status(&m.doc, uid), FeatureStatus::Ok);
    assert!(
        m.history(m.rail).starts_with("moved(cut("),
        "{}",
        m.history(m.rail)
    );
    assert!(
        m.history(m.post).starts_with("moved(cut("),
        "{}",
        m.history(m.post)
    );
    m.assert_in_place();
    assert_eq!(
        m.doc.body_component(BodyUid::new(uid, 0)),
        Some(ComponentUid::ROOT)
    );
}

#[test]
fn a_mortise_and_tenon_between_sibling_members() {
    let mut m = members();
    let def = json!({"type": "mortise_tenon", "body": m.rail.to_string(),
                     "face": format!("{}:side1", m.rail.feature),
                     "mortise_body": m.post.to_string(), "width": 40, "thickness": 8,
                     "length": 25, "body_occurrence": m.occurrences[0],
                     "mortise_occurrence": m.occurrences[1]});
    let uid = add(&mut m.doc, def).unwrap();
    assert_eq!(status(&m.doc, uid), FeatureStatus::Ok);
    assert!(
        m.history(m.rail).starts_with("moved(join("),
        "{}",
        m.history(m.rail)
    );
    assert!(
        m.history(m.post).starts_with("moved(cut("),
        "{}",
        m.history(m.post)
    );
    // The tenon 25 out of the rail's end, in the rail's coordinates.
    assert!((m.rail_end() - 125.0).abs() < 1e-9, "{}", m.rail_end());
    m.assert_in_place();
}

#[test]
fn a_member_placed_twice_is_refused_in_words() {
    let mut m = members();
    let def = m.joint("dado", json!({"depth": 6}));
    let uid = add(&mut m.doc, def).unwrap();
    assert_eq!(status(&m.doc, uid), FeatureStatus::Ok);
    // The post placed a second time: the joint would change both.
    m.doc
        .add_occurrence(
            m.components[1],
            ComponentUid::ROOT,
            Transform::translation([200.0, 0.0, 0.0]),
        )
        .unwrap();
    assert_eq!(
        error(&m.doc, uid),
        "a part of the joint is in a component placed more than once, and the joint would \
         change every placement of it"
    );
}
