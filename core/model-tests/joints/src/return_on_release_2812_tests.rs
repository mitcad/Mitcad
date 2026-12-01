// SPDX-License-Identifier: MIT
//! A slider whose slide returns to its rest value when a drag lets go
//! (mitcad#2812, the limit's `return_on_release`; GitHub mitcad/Mitcad#828:
//! a plunger with a rest value of 0 mm and limits of 0 to 40 mm held where
//! it was dropped). The slide follows the drag within its limits
//! (`joint_drag`), and `drag_occurrence` leaves it at its rest value; a
//! slide without the option still holds where the drag leaves it.
//!
//! A link without bodies slides on a fixed point of the root along z, so
//! the plunger's height is the slide's value.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn joint_json(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    query(doc, json!({"query": "joints"}))["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["uid"] == uid.to_string())
        .unwrap()
        .clone()
}

fn def(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["def"].clone()
}

fn assert_close(what: &str, value: f64, wanted: f64, tolerance: f64) {
    assert!(
        (value - wanted).abs() <= tolerance,
        "{what}: {value} instead of {wanted}"
    );
}

/// A plunger (a link without bodies, its occurrence `Plunger:1`) on a
/// slider along the root's z axis with `limits` for its slide.
struct Plunger {
    doc: Document<MockKernel>,
    plunger: OccurrenceUid,
    joint: FeatureUid,
}

impl Plunger {
    fn new(limits: Value) -> Plunger {
        let mut doc = Document::new(MockKernel::default());
        let (_, plunger) = doc
            .create_component(Some("Plunger"), Transform::translation([0.0; 3]), false)
            .unwrap();
        let added = run(
            &mut doc,
            json!({"cmd": "add_joint", "kind": "slider",
                   "a": {"occurrence": "Plunger:1", "geometry": {"point": [0.0, 0.0, 0.0]}},
                   "b": {"geometry": {"point": [0.0, 0.0, 0.0]}},
                   "limits": {"tz": limits}}),
        );
        assert_eq!(added["error"], Value::Null, "{added}");
        let joint = added["uid"].as_str().unwrap().parse().unwrap();
        Plunger {
            doc,
            plunger,
            joint,
        }
    }

    /// The plunger's height: the slide's value.
    fn height(&self) -> f64 {
        self.doc.placement(self.plunger).unwrap().translation[2]
    }

    /// The slide's value as the joint reports it at the marker.
    fn slide(&self) -> f64 {
        joint_json(&self.doc, self.joint)["values"]["tz"]
            .as_f64()
            .unwrap()
    }

    /// Where a drag of the plunger's origin to `height` would put the
    /// slide (`joint_drag`, the preview: changes nothing).
    fn preview(&self, height: f64) -> f64 {
        let grab = [0.0, 0.0, self.height()];
        let answer = query(
            &self.doc,
            json!({"query": "joint_drag", "occurrence": "Plunger:1", "point": grab,
                   "target": [0.0, 0.0, height]}),
        );
        answer["values"][self.joint.to_string()]["tz"]
            .as_f64()
            .unwrap_or_else(|| panic!("no slide value in {answer}"))
    }

    /// Drags the plunger's origin to `height` and lets go
    /// (`drag_occurrence`): the answer.
    fn drag(&mut self, height: f64) -> Value {
        let grab = [0.0, 0.0, self.height()];
        run(
            &mut self.doc,
            json!({"cmd": "drag_occurrence", "occurrence": "Plunger:1", "point": grab,
                   "target": [0.0, 0.0, height]}),
        )
    }

    /// Edits the joint's definition with `edit`.
    fn edit(&mut self, edit: impl FnOnce(&mut Value)) {
        let mut def = def(&self.doc, self.joint);
        edit(&mut def);
        let result = run(
            &mut self.doc,
            json!({"cmd": "edit_feature", "uid": self.joint, "def": def}),
        );
        assert_eq!(result["error"], Value::Null, "{result}");
    }
}

#[test]
fn a_slide_that_returns_on_release_goes_back_to_its_rest_value_of_zero() {
    let mut p =
        Plunger::new(json!({"min": 0, "max": "40 mm", "rest": 0, "return_on_release": true}));
    assert_close("at rest", p.height(), 0.0, 1e-9);
    // Kept in the joint's definition.
    let limits = &def(&p.doc, p.joint)["limits"]["tz"];
    assert_eq!(limits["return_on_release"], true, "{limits}");
    // Anywhere within its limits, and past the upper one (it stops there).
    for (to, follows) in [
        (10.0, 10.0),
        (25.0, 25.0),
        (39.5, 39.5),
        (40.0, 40.0),
        (55.0, 40.0),
    ] {
        // While the drag moves, the slide follows it within its limits.
        assert_close(&format!("preview to {to}"), p.preview(to), follows, 1e-3);
        let answer = p.drag(to);
        // Let go: back at the rest value.
        assert_close(&format!("released at {to}"), p.height(), 0.0, 1e-9);
        assert_close(&format!("slide after {to}"), p.slide(), 0.0, 1e-9);
        let said = answer["values"][p.joint.to_string()]["tz"]
            .as_f64()
            .unwrap();
        assert_close(&format!("answer after {to}"), said, 0.0, 1e-12);
        // No position is kept for the slide.
        assert!(
            def(&p.doc, p.joint).get("position").is_none(),
            "{}",
            def(&p.doc, p.joint)
        );
    }
}

#[test]
fn a_slide_that_returns_on_release_goes_back_to_a_rest_value_inside_its_limits() {
    let mut p =
        Plunger::new(json!({"min": 0, "max": "40 mm", "rest": "10 mm", "return_on_release": true}));
    assert_close("at rest", p.height(), 10.0, 1e-9);
    for to in [30.0, 2.0, 0.0, 40.0, 10.5] {
        assert_close(&format!("preview to {to}"), p.preview(to), to, 1e-3);
        p.drag(to);
        assert_close(&format!("released at {to}"), p.height(), 10.0, 1e-9);
        assert_close(&format!("slide after {to}"), p.slide(), 10.0, 1e-9);
    }
}

#[test]
fn a_slide_without_the_option_holds_where_the_drag_leaves_it() {
    let mut p = Plunger::new(json!({"min": 0, "max": "40 mm", "rest": 0}));
    assert!(
        def(&p.doc, p.joint)["limits"]["tz"]
            .get("return_on_release")
            .is_none()
    );
    p.drag(25.0);
    assert_close("held", p.height(), 25.0, 1e-3);
    let joint = joint_json(&p.doc, p.joint);
    let position = joint["position"]["tz"]
        .as_f64()
        .unwrap_or_else(|| panic!("no position in {joint}"));
    assert_close("position", position, 25.0, 1e-3);

    // The option turned on later: the position the drag left still holds
    // the slide (as the reported design's did) until a drag moves it,
    // which takes the position away.
    p.edit(|def| def["limits"]["tz"]["return_on_release"] = json!(true));
    assert_close("still held", p.height(), 25.0, 1e-3);
    p.drag(30.0);
    assert_close("released", p.height(), 0.0, 1e-9);
    assert!(def(&p.doc, p.joint).get("position").is_none());
    // Undone in one step: held at the position again.
    assert_eq!(
        run(&mut p.doc, json!({"cmd": "undo"}))["label"],
        "Drag Plunger:1"
    );
    assert_close("undone", p.height(), 25.0, 1e-3);

    // And off again: the drag keeps where it leaves the slide.
    p.edit(|def| def["limits"]["tz"]["return_on_release"] = json!(false));
    p.drag(12.0);
    assert_close("held again", p.height(), 12.0, 1e-3);
}

#[test]
fn a_driven_position_is_taken_away_by_a_drag_that_moves_the_slide() {
    let mut p =
        Plunger::new(json!({"min": 0, "max": "40 mm", "rest": "5 mm", "return_on_release": true}));
    run(
        &mut p.doc,
        json!({"cmd": "drive_joint", "joint": p.joint, "values": {"tz": 30}}),
    );
    // Drive Joint still holds it at its position.
    assert_close("driven", p.height(), 30.0, 1e-9);
    p.drag(35.0);
    assert_close("released", p.height(), 5.0, 1e-9);
    assert!(def(&p.doc, p.joint).get("position").is_none());
    // A drag that leaves it at rest changes nothing more.
    let answer = p.drag(5.0);
    assert_eq!(answer["error"], Value::Null, "{answer}");
    assert_close("still at rest", p.height(), 5.0, 1e-9);
}

#[test]
fn return_on_release_needs_a_rest_value() {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Plunger"), Transform::translation([0.0; 3]), false)
        .unwrap();
    let error = doc
        .command(
            &json!({"cmd": "add_joint", "kind": "slider",
                    "a": {"occurrence": "Plunger:1", "geometry": {"point": [0.0, 0.0, 0.0]}},
                    "b": {"geometry": {"point": [0.0, 0.0, 0.0]}},
                    "limits": {"tz": {"min": 0, "max": 40, "return_on_release": true}}})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("returning on release needs a rest value"),
        "{error}"
    );
}
