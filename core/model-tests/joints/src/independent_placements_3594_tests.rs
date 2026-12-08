// SPDX-License-Identifier: MIT
//! A Rigid Joint made in the root between parts of different components
//! moves only what the joint needs (mitcad#3594): its moving side's
//! top-level occurrence, whole, with the occurrences inside it; every
//! other placement, the root's patterned bodies and a pattern's copies of
//! a component stay where they are, at the preview, the commit, an undo,
//! the joint's deletion and a reopen.
//!
//! The design is a small analogue of the reported one: in the root, a seed
//! of four bodies and a Circular Pattern of them about the root's Z axis
//! (eight places over a whole turn); a shell (`Shell:1`, placed off the
//! root's origin) with two halves inside it (`Upper:1`, `Lower:1`); a plate
//! (`Plate:1`) beside them. The shell is active, as the reporter had it,
//! and each joint is made in the root, which holds its picks. A second
//! design repeats a component (`Seed:1`, four bodies) with a Circular
//! Pattern of components about the root's Z axis instead: its copies are
//! occurrences, which their pattern places, and a joint on one moves its
//! other side, as a joint on the root's patterned bodies does. Components
//! are mock boxes; joint origins are points of their coordinates.

use std::collections::BTreeMap;
use std::f64::consts::TAU;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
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

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

fn near(a: Vec3, b: Vec3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(near(a, b), "{what}: {a:?} != {b:?}");
}

fn same(a: &Transform, b: &Transform) -> bool {
    near(a.translation, b.translation) && (0..3).all(|r| near(a.linear[r], b.linear[r]))
}

fn box_at(corner: [f64; 2], size: f64) -> Value {
    json!({"type": "box", "plane": "xy", "corner": corner, "length": size,
           "width": size, "height": size, "operation": "new_body"})
}

/// A component with a box at its origin, placed in the active component;
/// the active component stays.
fn part(doc: &mut Document<MockKernel>, name: &str, at: Transform) -> OccurrenceUid {
    let active = doc.active_component();
    let (_, occurrence) = doc.create_component(Some(name), at, true).unwrap();
    add(doc, box_at([0.0, 0.0], 4.0));
    doc.activate_component(active).unwrap();
    occurrence
}

/// An origin on a point of the component an occurrence path ends in; an
/// empty path is the root's own geometry.
fn at(path: &[OccurrenceUid], p: Vec3) -> Value {
    if path.is_empty() {
        return json!({"geometry": {"point": p}});
    }
    let path: Vec<String> = path.iter().map(ToString::to_string).collect();
    json!({"occurrence": path.join("/"), "geometry": {"point": p}})
}

/// Where every body is in the design, by its path and body.
fn world(doc: &Document<MockKernel>) -> BTreeMap<String, Transform> {
    doc.instances()
        .into_iter()
        .map(|i| {
            let path: Vec<String> = i.path.iter().map(ToString::to_string).collect();
            (format!("{}|{}", path.join("/"), i.body), i.transform)
        })
        .collect()
}

/// The root's bodies with their bounds: the seed and its patterned copies.
fn root_bounds(doc: &Document<MockKernel>) -> BTreeMap<BodyUid, ([f64; 3], [f64; 3])> {
    doc.component_bodies(ComponentUid::ROOT)
        .into_iter()
        .map(|b| {
            let bounds = doc
                .body_shape(b)
                .and_then(|s| s.bounds)
                .unwrap_or_else(|| panic!("{b} has no bounds"));
            (b, (bounds.min, bounds.max))
        })
        .collect()
}

fn world_point(doc: &Document<MockKernel>, path: &[OccurrenceUid], p: Vec3) -> Vec3 {
    doc.path_transform(path).apply_point(p)
}

/// The `joints` query's entry of a joint.
fn joint_json(doc: &Document<MockKernel>, uid: &str) -> Value {
    let joints = query(doc, json!({"query": "joints"}));
    joints["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["uid"] == uid)
        .cloned()
        .unwrap_or_else(|| panic!("no joint {uid}: {joints}"))
}

/// What is the same before and after: every body's place but those under
/// `moving` (a top-level occurrence), and the root's patterned bodies.
fn assert_kept(
    before: &BTreeMap<String, Transform>,
    after: &BTreeMap<String, Transform>,
    moving: Option<OccurrenceUid>,
    what: &str,
) {
    assert_eq!(
        before.keys().collect::<Vec<_>>(),
        after.keys().collect::<Vec<_>>(),
        "{what}: the bodies shown"
    );
    let prefix = moving.map(|o| o.to_string());
    for (key, was) in before {
        let path = key.split('|').next().unwrap_or_default();
        let under = prefix
            .as_ref()
            .is_some_and(|p| path == p || path.starts_with(&format!("{p}/")));
        if !under {
            assert!(same(was, &after[key]), "{what}: {key} moved");
        }
    }
}

struct Shells {
    doc: Document<MockKernel>,
    shell: ComponentUid,
    shell1: OccurrenceUid,
    upper1: OccurrenceUid,
    lower1: OccurrenceUid,
    plate1: OccurrenceUid,
}

/// The root's seed of four bodies and its Circular Pattern, the shell with
/// its halves, the plate; the shell active.
fn shells() -> Shells {
    let mut doc = Document::new(MockKernel::default());
    let seed: Vec<String> = [[48.0, -6.0], [48.0, 2.0], [54.0, -6.0], [54.0, 2.0]]
        .into_iter()
        .map(|corner| BodyUid::new(add(&mut doc, box_at(corner, 3.0)), 0).to_string())
        .collect();
    add(
        &mut doc,
        json!({"type": "circular_pattern", "objects": {"type": "bodies", "bodies": seed},
               "axis": {"type": "origin", "axis": "z"}, "quantity": 8, "angle": TAU}),
    );
    // The shell off the root's origin: its own placement.
    let (shell, shell1) = doc
        .create_component(Some("Shell"), shift(3.0, -4.0, 20.0), true)
        .unwrap();
    let upper1 = part(&mut doc, "Upper", shift(0.0, 0.0, 10.0));
    let lower1 = part(&mut doc, "Lower", shift(0.0, 0.0, -10.0));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let plate1 = part(&mut doc, "Plate", shift(100.0, 0.0, 0.0));
    doc.activate_component(shell).unwrap();
    Shells {
        doc,
        shell,
        shell1,
        upper1,
        lower1,
        plate1,
    }
}

impl Shells {
    /// A Rigid Joint's definition from `a` to `b`, for a preview.
    fn joint_def(a: &Value, b: &Value) -> Value {
        json!({"type": "joint", "kind": "rigid", "a": a, "b": b})
    }

    /// Previews the joint in the root: the paths it places elsewhere and
    /// where.
    fn preview(&mut self, a: &Value, b: &Value) -> BTreeMap<String, Value> {
        let text = json!({"cmd": "add_feature", "def": Self::joint_def(a, b), "component": "C0"})
            .to_string();
        let report: Value = serde_json::from_str(&self.doc.preview(&text).unwrap()).unwrap();
        assert_eq!(report["status"], "ok", "{report}");
        report["placements"]
            .as_array()
            .unwrap()
            .iter()
            .map(|p| {
                (
                    p["path"].as_str().unwrap().to_owned(),
                    p["transform"].clone(),
                )
            })
            .collect()
    }

    /// Makes the joint in the root; its uid.
    fn joint(&mut self, a: &Value, b: &Value) -> String {
        let result = run(
            &mut self.doc,
            json!({"cmd": "add_joint", "kind": "rigid", "a": a, "b": b, "component": "C0"}),
        );
        assert_eq!(result["error"], Value::Null, "{result}");
        result["uid"].as_str().unwrap().to_owned()
    }

    fn placement(&self, o: OccurrenceUid) -> Transform {
        self.doc.placement(o).unwrap()
    }
}

/// A preview's transform of a path, as rows.
fn previewed(placements: &BTreeMap<String, Value>, path: &str) -> Vec3 {
    let t = placements
        .get(path)
        .unwrap_or_else(|| panic!("the preview does not place {path}: {placements:?}"));
    [0, 1, 2].map(|r| t[r][3].as_f64().unwrap())
}

#[test]
fn a_plate_joined_to_a_shell_half_moves_alone() {
    let mut s = shells();
    // The shell is active and lies inside the root, which holds both picks.
    let answer = query(
        &s.doc,
        json!({"query": "joint_holder",
               "occurrences": [s.plate1.to_string(), format!("{}/{}", s.shell1, s.upper1)]}),
    );
    assert_eq!(answer["component"], "C0", "{answer}");
    assert_eq!(answer["relation"], "inside", "{answer}");
    let before = world(&s.doc);
    let pattern = root_bounds(&s.doc);
    assert!(pattern.len() > 4, "the seed and its copies: {pattern:?}");
    let (a, b) = (
        at(&[s.plate1], [0.0, 0.0, 0.0]),
        at(&[s.shell1, s.upper1], [5.0, 0.0, 0.0]),
    );
    // The socket on the upper half, in the design.
    let socket = [8.0, -4.0, 30.0];

    // Preview: only the plate moves, onto the socket.
    let placements = s.preview(&a, &b);
    assert_eq!(
        placements.keys().collect::<Vec<_>>(),
        [&s.plate1.to_string()],
        "{placements:?}"
    );
    assert_near(
        previewed(&placements, &s.plate1.to_string()),
        socket,
        "the plate previewed",
    );
    assert_kept(&before, &world(&s.doc), None, "a preview commits nothing");

    // Commit: as previewed.
    let uid = s.joint(&a, &b);
    assert_eq!(s.doc.active_component(), s.shell);
    assert_eq!(
        joint_json(&s.doc, &uid)["moved"],
        json!([s.plate1.to_string()])
    );
    assert_near(
        world_point(&s.doc, &[s.plate1], [0.0; 3]),
        socket,
        "the plate",
    );
    let joined = world(&s.doc);
    assert_kept(&before, &joined, Some(s.plate1), "the commit");
    assert!(same(&s.placement(s.shell1), &shift(3.0, -4.0, 20.0)));
    assert!(same(&s.placement(s.upper1), &shift(0.0, 0.0, 10.0)));
    assert!(same(&s.placement(s.lower1), &shift(0.0, 0.0, -10.0)));
    assert_eq!(root_bounds(&s.doc), pattern, "the patterned bodies");

    // Reopened: the same.
    let mut opened = Document::from_json(&s.doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    let reopened = world(&opened);
    assert_eq!(reopened.len(), joined.len());
    for (key, t) in &joined {
        assert!(same(t, &reopened[key]), "reopened: {key}");
    }

    // Undo: everything where it was; redo: as committed.
    s.doc.undo().unwrap();
    assert_kept(&before, &world(&s.doc), None, "the undo");
    s.doc.redo().unwrap();
    assert_kept(&joined, &world(&s.doc), None, "the redo");

    // Deleted: the plate goes back, nothing else moved.
    let uid: FeatureUid = uid.parse().unwrap();
    s.doc.delete_feature(uid, false).unwrap();
    assert_kept(&before, &world(&s.doc), None, "the deletion");
    assert_eq!(root_bounds(&s.doc), pattern, "the patterned bodies");
}

#[test]
fn a_shell_half_joined_to_the_pattern_moves_the_shell_whole() {
    // The nested pick is the moving side: the root's joint moves the
    // shell, the top-level occurrence it lies in, as a whole; the halves
    // keep their places in it. The plate and the patterned bodies stay.
    let mut s = shells();
    let before = world(&s.doc);
    let pattern = root_bounds(&s.doc);
    // A point of the root's own geometry, at a patterned copy.
    let target = [0.0, 50.0, 5.0];
    let (a, b) = (at(&[s.shell1, s.lower1], [0.0; 3]), at(&[], target));
    let shell_at = [0.0, 50.0, 15.0];

    let placements = s.preview(&a, &b);
    let shell_path = s.shell1.to_string();
    assert!(
        placements
            .keys()
            .all(|p| *p == shell_path || p.starts_with(&format!("{shell_path}/"))),
        "only the shell and what is in it: {placements:?}"
    );
    assert_near(
        previewed(&placements, &shell_path),
        shell_at,
        "the shell previewed",
    );

    let uid = s.joint(&a, &b);
    assert_eq!(joint_json(&s.doc, &uid)["moved"], json!([shell_path]));
    assert_near(s.placement(s.shell1).translation, shell_at, "the shell");
    assert_near(
        world_point(&s.doc, &[s.shell1, s.lower1], [0.0; 3]),
        target,
        "the half",
    );
    // The parent and its children moved together.
    assert!(same(&s.placement(s.upper1), &shift(0.0, 0.0, 10.0)));
    assert!(same(&s.placement(s.lower1), &shift(0.0, 0.0, -10.0)));
    assert_near(
        world_point(&s.doc, &[s.shell1, s.upper1], [0.0; 3]),
        [0.0, 50.0, 25.0],
        "the other half",
    );
    assert_kept(&before, &world(&s.doc), Some(s.shell1), "the commit");
    assert_eq!(root_bounds(&s.doc), pattern, "the patterned bodies");

    // Undo and the joint's deletion put the shell back at its own
    // placement.
    s.doc.undo().unwrap();
    assert_kept(&before, &world(&s.doc), None, "the undo");
    s.doc.redo().unwrap();
    let uid: FeatureUid = uid.parse().unwrap();
    s.doc.delete_feature(uid, false).unwrap();
    assert_kept(&before, &world(&s.doc), None, "the deletion");
    assert!(same(&s.placement(s.shell1), &shift(3.0, -4.0, 20.0)));
}

#[test]
fn a_shell_grounded_before_the_joint_stays_and_the_other_side_moves() {
    // Ground holds an occurrence where it is from then on: grounded before
    // the joint, the shell stays and the plate comes to it, though the
    // shell's half is the first pick.
    let mut s = shells();
    s.doc.set_occurrence_grounded(s.shell1, true).unwrap();
    let before = world(&s.doc);
    let (a, b) = (
        at(&[s.shell1, s.upper1], [5.0, 0.0, 0.0]),
        at(&[s.plate1], [0.0; 3]),
    );
    let placements = s.preview(&a, &b);
    assert_eq!(
        placements.keys().collect::<Vec<_>>(),
        [&s.plate1.to_string()],
        "{placements:?}"
    );
    let uid = s.joint(&a, &b);
    assert_eq!(
        joint_json(&s.doc, &uid)["moved"],
        json!([s.plate1.to_string()])
    );
    assert_near(
        world_point(&s.doc, &[s.plate1], [0.0; 3]),
        [8.0, -4.0, 30.0],
        "the plate",
    );
    assert_kept(&before, &world(&s.doc), Some(s.plate1), "the commit");
}

/// The shells' design with a Circular Pattern of a component of four
/// bodies (`Seed:1` at x = 50) about the root's Z axis instead of the
/// root's bodies: the seed and its seven copies, by where they are.
fn shells_with_copies() -> (Shells, OccurrenceUid, Vec<OccurrenceUid>) {
    let mut s = shells();
    s.doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, seed1) = s
        .doc
        .create_component(Some("Seed"), shift(50.0, 0.0, 0.0), true)
        .unwrap();
    for corner in [[-2.0, -6.0], [-2.0, 2.0], [4.0, -6.0], [4.0, 2.0]] {
        add(&mut s.doc, box_at(corner, 3.0));
    }
    s.doc.activate_component(ComponentUid::ROOT).unwrap();
    add(
        &mut s.doc,
        json!({"type": "circular_pattern",
               "objects": {"type": "components", "occurrences": [seed1.to_string()]},
               "axis": "z", "quantity": 8, "angle": TAU}),
    );
    let copies: Vec<OccurrenceUid> = s
        .doc
        .assembly()
        .occurrences
        .iter()
        .filter(|o| o.pattern.is_some())
        .map(|o| o.uid)
        .collect();
    assert_eq!(copies.len(), 7, "seven copies of the seed");
    s.doc.activate_component(s.shell).unwrap();
    (s, seed1, copies)
}

/// The copy of the seed whose origin is at `p`.
fn copy_at(s: &Shells, copies: &[OccurrenceUid], p: Vec3) -> OccurrenceUid {
    *copies
        .iter()
        .find(|o| near(s.placement(**o).translation, p))
        .unwrap_or_else(|| panic!("no copy at {p:?}"))
}

#[test]
fn a_joint_on_a_pattern_s_copy_moves_its_other_side() {
    // The copy is the first pick: its pattern places it, so the joint
    // moves the shell onto it, whole, as onto the root's patterned bodies;
    // the copies and the seed stay in line.
    let (mut s, seed1, copies) = shells_with_copies();
    let before = world(&s.doc);
    let kept: Vec<Transform> = copies.iter().map(|o| s.placement(*o)).collect();
    let seed_at = s.placement(seed1);
    let copy = copy_at(&s, &copies, [0.0, 50.0, 0.0]);
    let (a, b) = (at(&[copy], [0.0; 3]), at(&[s.shell1, s.upper1], [0.0; 3]));

    let placements = s.preview(&a, &b);
    let shell_path = s.shell1.to_string();
    assert!(
        placements
            .keys()
            .all(|p| *p == shell_path || p.starts_with(&format!("{shell_path}/"))),
        "only the shell and what is in it: {placements:?}"
    );
    let shown = previewed(&placements, &shell_path);

    let uid = s.joint(&a, &b);
    assert_eq!(joint_json(&s.doc, &uid)["moved"], json!([shell_path]));
    assert_near(
        s.placement(s.shell1).translation,
        shown,
        "the shell as previewed",
    );
    assert_near(
        world_point(&s.doc, &[s.shell1, s.upper1], [0.0; 3]),
        [0.0, 50.0, 0.0],
        "the upper half on the copy",
    );
    assert!(same(&s.placement(s.upper1), &shift(0.0, 0.0, 10.0)));
    assert!(same(&s.placement(s.lower1), &shift(0.0, 0.0, -10.0)));
    for (o, was) in copies.iter().zip(&kept) {
        assert!(same(&s.placement(*o), was), "{o} left its pattern's place");
    }
    assert!(same(&s.placement(seed1), &seed_at), "the seed moved");
    assert_kept(&before, &world(&s.doc), Some(s.shell1), "the commit");

    // Undo and deletion: the shell back at its own placement.
    s.doc.undo().unwrap();
    assert_kept(&before, &world(&s.doc), None, "the undo");
    s.doc.redo().unwrap();
    let uid: FeatureUid = uid.parse().unwrap();
    s.doc.delete_feature(uid, false).unwrap();
    assert_kept(&before, &world(&s.doc), None, "the deletion");
}

#[test]
fn a_copy_and_a_grounded_shell_say_why_neither_moves() {
    // Neither side can move: the copy is placed by its pattern and the
    // shell is grounded. The joint fails saying so, and nothing moves; a
    // drag of the copy is refused in words.
    let (mut s, _, copies) = shells_with_copies();
    s.doc.set_occurrence_grounded(s.shell1, true).unwrap();
    let before = world(&s.doc);
    let copy = copy_at(&s, &copies, [0.0, 50.0, 0.0]);
    let result = run(
        &mut s.doc,
        json!({"cmd": "add_joint", "kind": "rigid", "component": "C0",
               "a": at(&[copy], [0.0; 3]), "b": at(&[s.shell1, s.upper1], [0.0; 3])}),
    );
    let uid = result["uid"].as_str().unwrap().to_owned();
    let joint = joint_json(&s.doc, &uid);
    assert_eq!(joint["state"], "failed", "{joint}");
    let error = joint["error"].as_str().unwrap_or_default();
    let copy_name = s.doc.assembly().occurrence_name(copy);
    assert!(
        error.contains("neither side can move")
            && error.contains(&format!("{copy_name} is a copy that its pattern places"))
            && error.contains("Shell:1 is grounded"),
        "{joint}"
    );
    assert_kept(&before, &world(&s.doc), None, "a failed joint");

    let refused = s
        .doc
        .drag_occurrence(copy, None, [0.0, 80.0, 0.0])
        .unwrap_err()
        .to_string();
    assert!(
        refused.contains(&format!("{copy_name} is placed by its pattern")),
        "{refused}"
    );
}
