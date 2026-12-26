// SPDX-License-Identifier: MIT
//! Exploded views and what the destination of moved bodies had (Move
//! Features into a Component with an existing component, mitcad#6668), with
//! the mock kernel: a step that moved every moved body moves those alone at
//! the destination, by the same distance and angle and about the same line,
//! and an empty destination as a whole. A sketch moved alone changes no
//! step. Undo puts the steps back.
//!
//! The design has a post of its own, Arm:1 with a pin and a spare sketch,
//! Bin:1, placed turned, with a lid, and the empty Tray:1.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::assembly::inverse;
use mitcad_model::explode::ExplodeStep;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;
type Placed = (ComponentUid, OccurrenceUid);

/// A sketch with a rectangle in the active component, and its region.
fn sketch(doc: &mut Doc, corner: [f64; 2], size: [f64; 2]) -> (FeatureUid, RegionKey) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, corner, &num(size[0]), &num(size[1]))
        .unwrap()
        .region;
    (sketch, region)
}

/// A block 5 mm high of the active component.
fn block(doc: &mut Doc, corner: [f64; 2], size: [f64; 2]) -> BodyUid {
    let (sketch, region) = sketch(doc, corner, size);
    let made = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    BodyUid::new(made.uid, 0)
}

struct Rig {
    doc: Doc,
    post: BodyUid,
    pin: BodyUid,
    lid: BodyUid,
    spare: FeatureUid,
    arm: Placed,
    bin: Placed,
    tray: Placed,
}

/// Every step done, and in the middle of the second.
const TIMES: [Option<f64>; 2] = [None, Some(1.5)];

/// How far the view takes each body from where the design has it.
type Shown = Vec<(BodyUid, Transform)>;

impl Rig {
    /// The design with the explode view `Apart`, whose two steps move the
    /// post and Arm:1: up, then along x and round about their middle.
    fn new() -> Self {
        let mut doc = Document::new(MockKernel::default());
        let post = block(&mut doc, [0.0, 0.0], [10.0, 10.0]);
        let along = Transform::translation([0.0, 60.0, 0.0]);
        let arm = doc.create_component(Some("Arm"), along, true).unwrap();
        let pin = block(&mut doc, [0.0, 0.0], [20.0, 10.0]);
        let (spare, _) = sketch(&mut doc, [50.0, 0.0], [10.0, 10.0]);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let turned = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], 0.5).unwrap();
        let beside = Transform::translation([100.0, 20.0, 5.0]).after(&turned);
        let bin = doc.create_component(Some("Bin"), beside, true).unwrap();
        let lid = block(&mut doc, [0.0, 0.0], [30.0, 30.0]);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let far = Transform::translation([-80.0, 0.0, 0.0]);
        let tray = doc.create_component(Some("Tray"), far, false).unwrap();
        let mut rig = Self {
            doc,
            post,
            pin,
            lid,
            spare,
            arm,
            bin,
            tray,
        };
        rig.run(
            &json!({"cmd": "add_explode_view", "name": "Apart", "steps": [
            {"bodies": [post], "occurrences": ["Arm:1"], "distance": 10, "direction": "z"},
            {"bodies": [post], "occurrences": ["Arm:1"], "distance": 5, "direction": "x",
             "angle": 30, "axis": [1, 2, 3]}]}),
        );
        rig
    }

    fn run(&mut self, command: &Value) {
        if let Err(e) = self.doc.command(&command.to_string()) {
            panic!("{command}: {e}");
        }
    }

    /// Moves `what` of the design itself, or of Arm:1, into `to`.
    fn move_into(&mut self, mut what: Value, of_arm: bool, to: Placed) {
        what["cmd"] = json!("move_to_component");
        if of_arm {
            what["component"] = json!(self.arm.0);
            what["source_occurrence"] = json!(self.arm.1.to_string());
        }
        what["destination"] = json!({"kind": "existing", "component": to.0,
                                     "occurrence": to.1.to_string()});
        self.run(&what);
    }

    fn steps(&self) -> &[ExplodeStep] {
        &self.doc.explode_views()[0].steps
    }

    /// How far the view takes each body, by where it draws them, at both
    /// times.
    #[track_caller]
    fn shown(&self) -> [Shown; 2] {
        TIMES.map(|time| {
            let explode = self.doc.explode_state("Apart", time).unwrap();
            assert_eq!(explode.warnings, Vec::<String>::new());
            let drawn = self.doc.explode_placements(&explode);
            let bodies = self.doc.instances().into_iter().map(|i| {
                let own = drawn
                    .bodies
                    .iter()
                    .find(|(path, body, _)| *path == i.path && *body == i.body)
                    .map(|(_, _, place)| *place);
                let whole = drawn.occurrences.iter().find(|(path, _)| *path == i.path);
                let place = own
                    .or(whole.map(|(_, place)| *place))
                    .unwrap_or(i.transform);
                (i.body, place.after(&inverse(&i.transform)))
            });
            bodies.collect()
        })
    }

    /// The post and the pin are shown moved, the lid where the design has
    /// it.
    #[track_caller]
    fn lid_alone_stays(&self, shown: &[Shown; 2]) {
        for shown in shown {
            same(&of(shown, self.lid), &Transform::IDENTITY);
            for body in [self.post, self.pin] {
                assert!(of(shown, body).translation[2].abs() > 1.0, "{shown:?}");
            }
        }
    }
}

fn of(shown: &[(BodyUid, Transform)], body: BodyUid) -> Transform {
    shown.iter().find(|(b, _)| *b == body).unwrap().1
}

#[track_caller]
fn same(now: &Transform, was: &Transform) {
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

#[track_caller]
fn all_same(now: &[Shown; 2], was: &[Shown; 2]) {
    for (now, was) in now.iter().zip(was) {
        assert_eq!((now.len(), was.len()), (3, 3));
        for (body, was) in was {
            same(&of(now, *body), was);
        }
    }
}

/// The ticket's case: a body the steps move goes into Bin:1, which has a lid
/// of its own: the post, which they move as the design's own body, and the
/// pin, which they move with Arm:1. They move it there, and not the lid.
#[test]
fn steps_that_moved_a_body_leave_what_the_destination_had() {
    for of_arm in [false, true] {
        let mut rig = Rig::new();
        let views = rig.doc.explode_views().to_vec();
        let before = rig.shown();
        rig.lid_alone_stays(&before);

        let body = if of_arm { rig.pin } else { rig.post };
        rig.move_into(json!({"bodies": [body]}), of_arm, rig.bin);
        assert_eq!(rig.doc.body_component(body), Some(rig.bin.0));
        for (now, was) in rig.steps().iter().zip(&views[0].steps) {
            let placed: Vec<_> = now
                .placed_bodies
                .iter()
                .map(|placed| (placed.occurrence.0.clone(), placed.body))
                .collect();
            assert_eq!(placed, [(vec![rig.bin.1], body)]);
            assert_eq!(now.occurrences, was.occurrences);
            let own = if of_arm { vec![rig.post] } else { vec![] };
            assert_eq!(now.bodies, own);
            assert_eq!((&now.distance, &now.angle), (&was.distance, &was.angle));
        }
        all_same(&rig.shown(), &before);

        rig.doc.undo().unwrap();
        assert_eq!(rig.doc.explode_views(), views);
        assert_eq!(rig.shown(), before);
    }
}

/// An empty component takes the post: nothing else is in it, and the steps
/// move its occurrence as they do a new component's.
#[test]
fn steps_move_a_destination_that_was_empty_as_a_whole() {
    let mut rig = Rig::new();
    let before = rig.shown();
    rig.move_into(json!({"bodies": [rig.post]}), false, rig.tray);
    for step in rig.steps() {
        let moved: Vec<_> = step.occurrences.iter().map(|o| o.0.clone()).collect();
        assert_eq!(moved, [vec![rig.arm.1], vec![rig.tray.1]]);
        assert!(step.bodies.is_empty() && step.placed_bodies.is_empty());
    }
    all_same(&rig.shown(), &before);
}

/// The spare sketch alone goes from Arm:1, which the steps move, into Bin:1:
/// the steps move Arm:1 and the post as before, and not the lid.
#[test]
fn a_sketch_moved_alone_changes_no_step() {
    let mut rig = Rig::new();
    let views = rig.doc.explode_views().to_vec();
    let before = rig.shown();
    rig.move_into(json!({"features": [rig.spare]}), true, rig.bin);
    let moved = rig.doc.feature(rig.spare).unwrap().component;
    assert_eq!(moved, rig.bin.0);
    assert_eq!(rig.doc.explode_views(), views);
    assert_eq!(rig.shown(), before);

    rig.doc.undo().unwrap();
    assert_eq!(rig.doc.explode_views(), views);
    assert_eq!(rig.shown(), before);
}
