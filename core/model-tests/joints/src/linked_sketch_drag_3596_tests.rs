// SPDX-License-Identifier: MIT
//! A drag along a Planar joint of a block sketched on a face of the other
//! block (mitcad#3596, GitHub mitcad/Mitcad#1218). The moving block's
//! sketch lies on the grounded block's top face, linked where both are
//! seen: its frame in the moving block's component follows both
//! occurrences' own placements before the joint (`links.rs`). The release
//! of a drag once wrote the moving occurrence's own placement, which moved
//! the sketch, and the block with it, the other way in its component; the
//! joint then placed the occurrence elsewhere than the drag left it, and
//! the release was refused, the block snapping back. The joint's start
//! values now keep where the drag leaves it, the occurrence's own
//! placement and the linked sketch stay as they are.
//!
//! The mock's extrusions lie where their sketch's frame puts them and
//! their start and end faces are planes through the middle of their
//! bounds. Base:1 is a grounded 10 x 10 x 5 block at the origin; Top:1 a
//! 4 x 6 x 3 block sketched on Base's top face (or, for comparison, on its
//! own xy plane), on a Planar joint with its bottom on Base's top. With
//! `moved`, a Move puts Base 18 lower after the sketch and before the
//! joint, as in the report.

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{allow_attachments, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn uid(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// The face of `body` with the role `role` (`start`, `end`).
fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .unwrap()
        .to_string()
}

fn assert_same(found: &Transform, wanted: &Transform, what: &str) {
    let close = (0..3)
        .all(|r| (0..3).all(|c| (found.linear[r][c] - wanted.linear[r][c]).abs() < 1e-6))
        && (0..3).all(|i| (found.translation[i] - wanted.translation[i]).abs() < 1e-5);
    assert!(close, "{what}: {found:?}, not {wanted:?}");
}

/// `t` moved by `by`.
fn shifted(t: &Transform, by: Vec3) -> Transform {
    let mut moved = *t;
    for (i, b) in by.iter().enumerate() {
        moved.translation[i] += b;
    }
    moved
}

struct Blocks {
    doc: Document<MockKernel>,
    base: OccurrenceUid,
    top: OccurrenceUid,
    joint: FeatureUid,
    /// Top's sketch.
    sketch: FeatureUid,
    /// The height of Top's bottom face in Top's component.
    bottom: f64,
}

/// The middle of Top's block in its sketch (a 4 x 6 rectangle from
/// (2, 1)).
const TOP_MIDDLE: [f64; 2] = [4.0, 4.0];

impl Blocks {
    fn placement(&self, o: OccurrenceUid) -> Transform {
        self.doc.placement(o).unwrap()
    }

    /// Top:1's own placement (before the features that place it).
    fn own(&self) -> Transform {
        self.doc.assembly().occurrence(self.top).unwrap().transform
    }

    fn frame_origin(&self) -> Value {
        let s = query(
            &self.doc,
            json!({"query": "sketch", "uid": self.sketch.to_string()}),
        );
        assert!(s["frame"].is_object(), "the sketch has no frame: {s}");
        s["frame"]["origin"].clone()
    }

    /// Drags Top:1 by the middle of its bottom face (the joint's origin on
    /// it) by `by` and lets go: the release keeps where the preview showed
    /// it, in one undo step. Its placement then. Grabbed there, the drag is
    /// a pure move: grabbed off the joint's origin, the solver's smallest
    /// step turns the block a little about the free rz too (`rigid.rs`,
    /// turns about the grabbed point weighed by the system's size).
    fn drag_top(&mut self, by: Vec3) -> Transform {
        let grab =
            self.placement(self.top)
                .apply_point([TOP_MIDDLE[0], TOP_MIDDLE[1], self.bottom]);
        let target: Vec3 = std::array::from_fn(|i| grab[i] + by[i]);
        let preview = self
            .doc
            .joint_drag(self.top, Some(grab), target)
            .unwrap_or_else(|e| panic!("the preview by {by:?}: {e}"));
        let shown = preview
            .placements
            .iter()
            .find(|(o, _)| *o == self.top)
            .map(|(_, t)| *t)
            .unwrap_or_else(|| panic!("the preview by {by:?} does not move Top:1"));
        let depth = self.doc.undo_depth();
        self.doc
            .drag_occurrence(self.top, Some(grab), target)
            .unwrap_or_else(|e| panic!("the release by {by:?}: {e}"));
        assert_eq!(self.doc.undo_depth(), depth + 1, "one undo step");
        let now = self.placement(self.top);
        assert_same(&now, &shown, "released where the preview showed it");
        assert_eq!(
            self.doc.status(self.joint),
            Some(&FeatureStatus::Ok),
            "the joint holds"
        );
        now
    }
}

/// A block in the active component: a rectangle of `sketch` at `corner`,
/// `size` large, extruded `height` high. Its body.
fn block_on(
    doc: &mut Document<MockKernel>,
    sketch: FeatureUid,
    corner: [f64; 2],
    size: [f64; 2],
    height: f64,
) -> BodyUid {
    let region = doc
        .add_rectangle(sketch, corner, &num(size[0]), &num(size[1]))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], height, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

fn blocks(linked: bool, moved: bool) -> Blocks {
    let mut doc = Document::new(MockKernel::default());
    let (_, base) = doc
        .create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    let base_sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let base_body = block_on(&mut doc, base_sketch, [0.0, 0.0], [10.0, 10.0], 5.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, top) = doc
        .create_component(Some("Top"), Transform::IDENTITY, true)
        .unwrap();
    allow_attachments(&mut doc);
    let base_top = face(&doc, base_body, "end");
    let sketch = if linked {
        // Picked where Base:1 shows its top face: linked.
        let created = command(
            &mut doc,
            json!({"cmd": "sketch.create",
                   "plane": {"face": base_top, "body": base_body},
                   "occurrence": base.to_string()}),
        );
        let sketch = uid(&created);
        let s = query(&doc, json!({"query": "sketch", "uid": sketch.to_string()}));
        assert_eq!(
            s["plane_link"],
            json!({"source": base.to_string(), "target": top.to_string()}),
            "{s}"
        );
        sketch
    } else {
        doc.add_sketch(SketchPlane::Xy).unwrap().uid
    };
    let top_body = block_on(&mut doc, sketch, [2.0, 1.0], [4.0, 6.0], 3.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(base, true).unwrap();
    if moved {
        command(
            &mut doc,
            json!({"cmd": "add_feature",
                   "def": {"type": "move_occurrence", "occurrences": [base.to_string()],
                           "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": -18}}}),
        );
    }
    let top_bottom = face(&doc, top_body, "start");
    let answer = command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "planar", "flip": true,
               "a": {"occurrence": top.to_string(),
                     "geometry": {"body": top_body, "face": top_bottom}},
               "b": {"occurrence": base.to_string(),
                     "geometry": {"body": base_body, "face": base_top}}}),
    );
    assert_eq!(answer["error"], Value::Null, "{answer}");
    let joint = uid(&answer);
    // Top's bottom: on Base's top face in Top's component when sketched
    // there, else on Top's xy plane.
    let bottom = if linked { 5.0 } else { 0.0 };
    let blocks = Blocks {
        doc,
        base,
        top,
        joint,
        sketch,
        bottom,
    };
    assert_eq!(blocks.doc.status(joint), Some(&FeatureStatus::Ok));
    assert_eq!(blocks.doc.status(sketch), Some(&FeatureStatus::Ok));
    // Top's bottom on Base's top: 5 above Base's origin.
    let lift = blocks.placement(base).translation[2] + 5.0;
    assert!(
        (blocks.placement(top).translation[2] + bottom - lift).abs() < 1e-6,
        "Top:1 on Base:1: {:?}",
        blocks.placement(top)
    );
    blocks
}

#[test]
fn a_block_sketched_on_the_other_drags_along_the_joint_plane_and_stays() {
    for moved in [true, false] {
        let mut b = blocks(true, moved);
        let base = b.placement(b.base);
        let own = b.own();
        let frame = b.frame_origin();
        let start = b.placement(b.top);

        // Along x, along y, then 5 along x pulled 15 out of the plane: the
        // joint keeps Top:1 on Base's top face, and the release where the
        // preview showed it.
        let along_x = b.drag_top([10.0, 0.0, 0.0]);
        assert_same(&along_x, &shifted(&start, [10.0, 0.0, 0.0]), "along x");
        let along_y = b.drag_top([0.0, 10.0, 0.0]);
        assert_same(&along_y, &shifted(&along_x, [0.0, 10.0, 0.0]), "along y");
        let pulled = b.drag_top([5.0, 0.0, 15.0]);
        assert_same(
            &pulled,
            &shifted(&along_y, [5.0, 0.0, 0.0]),
            "out of the plane",
        );

        // Base:1 stays grounded where it is placed; Top:1's own placement
        // and its sketch on Base's face stay as they were: the joint places
        // it.
        assert_same(&b.placement(b.base), &base, "Base:1");
        assert_same(&b.own(), &own, "Top:1's own placement");
        assert_eq!(b.frame_origin(), frame, "the linked sketch");

        // Recomputed, and the design reopened: where the drags left it.
        b.doc.recompute();
        assert_same(&b.placement(b.top), &pulled, "recomputed");
        let saved = b.doc.to_json();
        let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
        reopened.recompute();
        assert_same(&reopened.placement(b.top).unwrap(), &pulled, "reopened");
        assert_same(
            &reopened.placement(b.base).unwrap(),
            &base,
            "Base:1 reopened",
        );

        // Undo and redo bring each pose back.
        b.doc.undo();
        assert_same(&b.placement(b.top), &along_y, "undone once");
        b.doc.undo();
        b.doc.undo();
        assert_same(&b.placement(b.top), &start, "undone");
        b.doc.redo();
        assert_same(&b.placement(b.top), &along_x, "redone");
        assert_same(&b.placement(b.base), &base, "Base:1 after undo and redo");
    }
}

#[test]
fn the_grounded_block_does_not_drag() {
    let mut b = blocks(true, true);
    let before = b.doc.to_json();
    let depth = b.doc.undo_depth();
    let grab = b.placement(b.base).translation;
    let target = [grab[0] + 10.0, grab[1], grab[2]];
    let error = b
        .doc
        .drag_occurrence(b.base, Some(grab), target)
        .expect_err("a grounded occurrence to stay")
        .to_string();
    assert!(error.contains("grounded"), "{error}");
    assert_eq!(b.doc.undo_depth(), depth);
    assert_eq!(b.doc.to_json(), before);
}

/// The block grounded as the base by its insert, the first component
/// inserted into an empty Assembly design (mitcad#5831), does not drag
/// either; the block inserted after it, free, drags and leaves the base in
/// place, and the base drags as any other once it is ungrounded.
#[test]
fn the_first_inserted_block_does_not_drag_until_it_is_ungrounded() {
    let dir = mitcad_model::testing::unique_temp_dir("5831-drag");
    let path = dir.join("block.mitcad");
    let mut source = Document::new(MockKernel::default());
    let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
    block_on(&mut source, sketch, [0.0, 0.0], [10.0, 10.0], 5.0);
    std::fs::write(&path, source.to_json()).unwrap();
    let mut doc = Document::new_design_from_preset(
        MockKernel::default(),
        mitcad_model::expr::LengthUnit::Millimetre,
        mitcad_model::policy::DesignPreset::Assembly,
    );
    let mut placed = Vec::new();
    for (name, at) in [("Base", [0.0, 0.0, 0.0]), ("Top", [30.0, 0.0, 0.0])] {
        let answer = command(
            &mut doc,
            json!({"cmd": "insert_component", "path": path.to_string_lossy(),
                   "base": dir.to_string_lossy(), "link": false, "name": name,
                   "transform": {"translation": at}, "ground_first": true}),
        );
        let o: OccurrenceUid = answer["occurrence"].as_str().unwrap().parse().unwrap();
        placed.push(o);
    }
    let (base, top) = (placed[0], placed[1]);
    assert!(doc.assembly().occurrence(base).unwrap().grounded);
    assert!(!doc.assembly().occurrence(top).unwrap().grounded);
    let at = |doc: &Document<MockKernel>, o: OccurrenceUid| doc.placement(o).unwrap();

    // The base stays: refused, no step, nothing changed.
    let before = doc.to_json();
    let depth = doc.undo_depth();
    let error = doc
        .drag_occurrence(base, Some([0.0; 3]), [10.0, 0.0, 0.0])
        .expect_err("the base to stay")
        .to_string();
    assert!(error.contains("grounded"), "{error}");
    assert_eq!(doc.undo_depth(), depth);
    assert_eq!(doc.to_json(), before);

    // The free block drags; the base stays where it was inserted.
    doc.drag_occurrence(top, Some([30.0, 0.0, 0.0]), [30.0, 10.0, 0.0])
        .unwrap();
    assert_same(
        &at(&doc, top),
        &Transform::translation([30.0, 10.0, 0.0]),
        "Top:1 dragged",
    );
    assert_same(&at(&doc, base), &Transform::IDENTITY, "Base:1 stayed");

    // Ungrounded, the base drags.
    doc.set_occurrence_grounded(base, false).unwrap();
    doc.drag_occurrence(base, Some([0.0; 3]), [10.0, 0.0, 0.0])
        .unwrap();
    assert_same(
        &at(&doc, base),
        &Transform::translation([10.0, 0.0, 0.0]),
        "Base:1 dragged once ungrounded",
    );
}

/// The comparison: Top's block sketched on its own xy plane drags as
/// before, its own placement where the drag leaves it.
#[test]
fn a_block_sketched_on_its_own_plane_drags_as_before() {
    let mut b = blocks(false, true);
    let start = b.placement(b.top);
    let along_x = b.drag_top([10.0, 0.0, 0.0]);
    assert_same(&along_x, &shifted(&start, [10.0, 0.0, 0.0]), "along x");
    assert_same(&b.own(), &along_x, "Top:1's own placement");
    b.doc.recompute();
    assert_same(&b.placement(b.top), &along_x, "recomputed");
}
