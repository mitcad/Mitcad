// SPDX-License-Identifier: MIT
//! Exploded views follow single bodies moved into a component (Move
//! Features into a Component, mitcad#6660), with the mock kernel: a step
//! that moved one of two moved bodies goes on moving that one alone, with a
//! new component, with one made in a chosen parent and with an existing one
//! placed turned. A step that turned what it moves about its middle turns
//! it about the same line. Undo puts the steps back.
//!
//! The design has three blocks of its own, the post, the rail and the foot,
//! and Bin:1, placed turned, with a block.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A block 5 mm high of the active component.
fn block(doc: &mut Doc, corner: [f64; 2], size: [f64; 2]) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, corner, &num(size[0]), &num(size[1]))
        .unwrap()
        .region;
    let made = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    BodyUid::new(made.uid, 0)
}

/// Where the moved bodies go.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Way {
    /// A new component where they were.
    New,
    /// A new component in the chosen Bin:1.
    NewInBin,
    /// Bin:1 itself.
    Bin,
}

struct Rig {
    doc: Doc,
    post: BodyUid,
    rail: BodyUid,
    foot: BodyUid,
    bin: (ComponentUid, OccurrenceUid),
}

/// Where Bin:1 is placed: turned half a radian about z, then moved.
const BIN: [f64; 3] = [100.0, 20.0, 5.0];
const TURN: f64 = 0.5;

fn turned(angle: f64) -> Transform {
    Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], angle).unwrap()
}

impl Rig {
    /// The design with the explode view `Apart` of `steps`, which gets the
    /// post, the rail and the foot.
    fn new(steps: impl Fn(BodyUid, BodyUid, BodyUid) -> Value) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let post = block(&mut doc, [0.0, 0.0], [10.0, 10.0]);
        let rail = block(&mut doc, [30.0, 0.0], [20.0, 10.0]);
        let foot = block(&mut doc, [0.0, 40.0], [10.0, 30.0]);
        let placed = Transform::translation(BIN).after(&turned(TURN));
        let bin = doc.create_component(Some("Bin"), placed, true).unwrap();
        block(&mut doc, [0.0, 0.0], [10.0, 10.0]);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        run(
            &mut doc,
            json!({"cmd": "add_explode_view", "name": "Apart",
                   "steps": steps(post, rail, foot)}),
        );
        Self {
            doc,
            post,
            rail,
            foot,
            bin,
        }
    }

    /// Moves the post and the rail; the path to the component they are in.
    fn move_both(&mut self, way: Way) -> Vec<OccurrenceUid> {
        let (component, occurrence) = self.bin;
        let mut command = json!({"cmd": "move_to_component", "bodies": [self.post, self.rail]});
        match way {
            Way::New => {}
            Way::NewInBin => {
                command["destination"] = json!({"kind": "new", "parent": component,
                    "parent_occurrence": occurrence.to_string(), "name": "Housing"});
            }
            Way::Bin => {
                command["destination"] = json!({"kind": "existing", "component": component,
                    "occurrence": occurrence.to_string()});
            }
        }
        run(&mut self.doc, command);
        let paths = [self.post, self.rail].map(|body| self.path(body));
        assert_eq!(paths[0], paths[1], "{way:?}");
        let depth = if way == Way::NewInBin { 2 } else { 1 };
        assert_eq!(paths[0].len(), depth, "{way:?}");
        assert_eq!(paths[0][0] == occurrence, way != Way::New, "{way:?}");
        assert!(self.path(self.foot).is_empty(), "{way:?}");
        paths[0].clone()
    }

    fn path(&self, body: BodyUid) -> Vec<OccurrenceUid> {
        let mut instances = self.doc.instances().into_iter();
        instances.find(|i| i.body == body).unwrap().path
    }

    /// Where the view draws each body, by its placements, which its motions
    /// agree with.
    #[track_caller]
    fn drawn(&self, time: Option<f64>) -> Vec<(BodyUid, Transform)> {
        let explode = self.doc.explode_state("Apart", time).unwrap();
        assert_eq!(explode.warnings, Vec::<String>::new());
        let placed = self.doc.explode_placements(&explode);
        let bodies = self.doc.instances().into_iter().map(|i| {
            let own = placed
                .bodies
                .iter()
                .find(|(path, body, _)| *path == i.path && *body == i.body)
                .map(|(_, _, place)| *place);
            let whole = placed.occurrences.iter().find(|(path, _)| *path == i.path);
            let place = own
                .or(whole.map(|(_, place)| *place))
                .unwrap_or(i.transform);
            let motion = self.doc.explode_motion(&explode, &i.path, Some(i.body));
            same_place(&motion.after(&i.transform), &place);
            (i.body, place)
        });
        bodies.collect()
    }

    /// Every body is drawn where it was. In Bin:1 the moved bodies are made
    /// again in its coordinates.
    #[track_caller]
    fn drawn_as_before(&self, way: Way, before: &[Vec<(BodyUid, Transform)>; 2]) {
        let into_bin =
            turned(-TURN).after(&Transform::translation(BIN.map(|coordinate| -coordinate)));
        for (time, before) in TIMES.into_iter().zip(before) {
            let after = self.drawn(time);
            assert_eq!((before.len(), after.len()), (4, 4), "{way:?}");
            for (body, was) in before {
                let mut now = at(&after, *body);
                if way == Way::Bin && [self.post, self.rail].contains(body) {
                    now = now.after(&into_bin);
                }
                same_place(&now, was);
            }
        }
    }
}

/// Every step done, and in the middle of the second.
const TIMES: [Option<f64>; 2] = [None, Some(1.5)];

fn at(drawn: &[(BodyUid, Transform)], of: BodyUid) -> Transform {
    drawn.iter().find(|(body, _)| *body == of).unwrap().1
}

#[track_caller]
fn same_place(now: &Transform, was: &Transform) {
    let entries = |t: &Transform| -> Vec<f64> {
        let linear = t.linear.iter().flatten();
        linear.chain(&t.translation).copied().collect()
    };
    let (a, b) = (entries(now), entries(was));
    assert!(
        a.iter().zip(&b).all(|(a, b)| (a - b).abs() < 1e-6),
        "{now:?} is not {was:?}"
    );
}

/// The ticket's case: the first step moves the post, the second turns the
/// post and the foot, which stays. The post and the rail go into a
/// component, and the steps move the post there and not the rail.
#[test]
fn a_step_that_moved_one_of_two_moved_bodies_moves_it_where_it_is_now() {
    for way in [Way::New, Way::NewInBin, Way::Bin] {
        let mut rig = Rig::new(|post, _, foot| {
            json!([
                {"bodies": [post], "distance": 10, "direction": "z"},
                {"bodies": [post, foot], "distance": 5, "direction": "x",
                 "angle": 30, "axis": "z"}])
        });
        let views = rig.doc.explode_views().to_vec();
        let before = TIMES.map(|time| rig.drawn(time));
        assert!((at(&before[0], rig.post).translation[2] - 10.0).abs() < 1e-9);
        same_place(&at(&before[0], rig.rail), &Transform::IDENTITY);

        let path = rig.move_both(way);
        let steps = &rig.doc.explode_views()[0].steps;
        for (step, own) in steps.iter().zip([vec![], vec![rig.foot]]) {
            let placed: Vec<_> = step
                .placed_bodies
                .iter()
                .map(|placed| (placed.occurrence.0.clone(), placed.body))
                .collect();
            assert_eq!(placed, [(path.clone(), rig.post)], "{way:?}");
            assert_eq!(step.bodies, own, "{way:?}");
            assert!(step.occurrences.is_empty(), "{way:?}: {step:?}");
        }
        for (now, was) in steps.iter().zip(&views[0].steps) {
            assert_eq!(now.distance, was.distance, "{way:?}");
            assert_eq!(now.angle, was.angle, "{way:?}");
        }
        rig.drawn_as_before(way, &before);
        let moved = rig.doc.explode_views().to_vec();
        let read: Doc = Document::from_json(&rig.doc.to_json(), MockKernel::default()).unwrap();
        assert_eq!(read.explode_views(), moved, "{way:?}");

        rig.doc.undo().unwrap();
        assert_eq!(rig.doc.explode_views(), views, "{way:?}");
        assert_eq!(TIMES.map(|time| rig.drawn(time)), before, "{way:?}");
        rig.doc.redo().unwrap();
        assert_eq!(rig.doc.explode_views(), moved, "{way:?}");
    }
}

/// A step that turns both bodies about their middle, after the post alone
/// was raised, turns their new occurrence, whose middle is elsewhere, about
/// the line the bodies turned about.
#[test]
fn a_step_turns_the_moved_bodies_about_the_same_line() {
    for way in [Way::New, Way::NewInBin] {
        let mut rig = Rig::new(|post, rail, _| {
            json!([
                {"bodies": [post], "distance": 10, "direction": "z"},
                {"bodies": [post, rail], "distance": 40, "direction": "y",
                 "angle": 20, "axis": [1, 2, 3]}])
        });
        let views = rig.doc.explode_views().to_vec();
        let before = TIMES.map(|time| rig.drawn(time));

        let path = rig.move_both(way);
        let step = &rig.doc.explode_views()[0].steps[1];
        let moved: Vec<_> = step.occurrences.iter().map(|o| o.0.clone()).collect();
        assert_eq!(moved, [path], "{way:?}");
        assert!(step.bodies.is_empty() && step.placed_bodies.is_empty());
        rig.drawn_as_before(way, &before);

        rig.doc.undo().unwrap();
        assert_eq!(rig.doc.explode_views(), views, "{way:?}");
        assert_eq!(TIMES.map(|time| rig.drawn(time)), before, "{way:?}");
    }
}
