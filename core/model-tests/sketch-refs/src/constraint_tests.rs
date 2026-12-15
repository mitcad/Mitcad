// SPDX-License-Identifier: MIT
//! Assembly constraints (mitcad#148) with the mock kernel: each type with
//! its flip, offset, limits and lock, several rows solved together and with
//! joints, degrees of freedom, drags, over-constrained and conflicting
//! sets named by rows, the static checks, the `constraint_row` query,
//! suppress, delete and the design file, and centers between two faces on
//! each side held parallel (mitcad#3495).
//!
//! The mock's blocks are 10 x 10 x 5 at their component's origin: the
//! planar end face's middle is (5, 5, 5) with the normal +Z, the start
//! face's (5, 5, 0) with -Z. Circles, cylinders, spheres and side planes
//! are set on the mock per test.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry, Vec3};
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model::transform::Transform;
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

fn near(a: Vec3, b: Vec3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-7)
}

fn assert_near(a: Vec3, b: Vec3) {
    assert!(near(a, b), "{a:?} != {b:?}");
}

fn block_in(doc: &mut Document<MockKernel>) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// A plate (`Plate:1`, O1, at the origin, grounded) and a pin (`Pin:1`,
/// O2, at x = 100), each a block.
struct Rig {
    doc: Document<MockKernel>,
    o1: OccurrenceUid,
    o2: OccurrenceUid,
    plate: BodyUid,
    pin: BodyUid,
}

fn rig() -> Rig {
    rig_with_pin_at(Transform::translation([100.0, 0.0, 0.0]))
}

/// The rig with the pin placed at `pin` (turned, for constraints that hold
/// directions).
fn rig_with_pin_at(pin: Transform) -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, o1) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let plate = block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, o2) = doc.create_component(Some("Pin"), pin, true).unwrap();
    let pin = block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(o1, true).unwrap();
    Rig {
        doc,
        o1,
        o2,
        plate,
        pin,
    }
}

impl Rig {
    fn run(&mut self, cmd: Value) -> Value {
        command(&mut self.doc, cmd)
    }

    fn refuse(&mut self, cmd: Value) -> String {
        self.doc.command(&cmd.to_string()).unwrap_err().to_string()
    }

    /// A command that adds or edits a feature that fails: its error.
    fn fails(&mut self, cmd: Value) -> String {
        let result = self.run(cmd);
        result["error"]
            .as_str()
            .unwrap_or_else(|| panic!("no error: {result}"))
            .to_owned()
    }

    fn faces(&self, body: BodyUid, role: &str) -> Vec<String> {
        self.doc
            .body_shape(body)
            .unwrap()
            .faces
            .iter()
            .filter(|f| f.role == role)
            .map(ToString::to_string)
            .collect()
    }

    fn face(&self, body: BodyUid, role: &str) -> String {
        self.faces(body, role).remove(0)
    }

    /// An edge between the face of `role` and a side face, made a circle.
    fn circle(&self, body: BodyUid, role: &str, center: Vec3, radius: f64) -> String {
        let shape = self.doc.body_shape(body).unwrap().clone();
        let (a, b) = shape
            .edges
            .iter()
            .find(|(a, b)| {
                (a.role == role) != (b.role == role) && (a.role == "side" || b.role == "side")
            })
            .expect("a rim edge");
        let edge = format!("E{{{a}|{b}}}")
            .parse::<EdgeName>()
            .unwrap()
            .to_string();
        self.doc.kernel().edge_curves.borrow_mut().insert(
            edge.clone(),
            CurveGeometry::Circle {
                center,
                normal: [0.0, 0.0, 1.0],
                radius,
                start: [center[0] + radius, center[1], center[2]],
                end: [center[0] + radius, center[1], center[2]],
            },
        );
        edge
    }

    /// The `i`-th side face, given a surface.
    fn side(&self, body: BodyUid, i: usize, surface: SurfaceGeometry) -> String {
        let face = self.faces(body, "side")[i].clone();
        self.doc
            .kernel()
            .surfaces
            .borrow_mut()
            .insert(face.clone(), surface);
        face
    }

    fn on_plate(&self, geometry: Value) -> Value {
        json!({"occurrence": self.o1.to_string(), "geometry": geometry})
    }

    fn on_pin(&self, geometry: Value) -> Value {
        json!({"occurrence": self.o2.to_string(), "geometry": geometry})
    }

    fn pin_face(&self, role: &str) -> Value {
        self.on_pin(json!({"body": self.pin, "face": self.face(self.pin, role)}))
    }

    fn plate_face(&self, role: &str) -> Value {
        self.on_plate(json!({"body": self.plate, "face": self.face(self.plate, role)}))
    }

    /// Adds a constraint set of `rows`; returns its uid.
    fn constrain(&mut self, rows: Value) -> String {
        let result = self.run(json!({"cmd": "add_constraint_set",
                                     "rows": rows}));
        result["uid"].as_str().unwrap().to_owned()
    }

    fn set_json(&self, uid: &str) -> Value {
        query(&self.doc, json!({"query": "joints"}))["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["uid"] == uid)
            .unwrap()
            .clone()
    }

    fn placement(&self, o: OccurrenceUid) -> Transform {
        self.doc.placement(o).unwrap()
    }

    fn pin_dof(&self) -> u64 {
        query(
            &self.doc,
            json!({"query": "joint_dof", "occurrence": "Pin:1"}),
        )["dof"]
            .as_u64()
            .unwrap()
    }
}

#[test]
fn planes_align_facing_the_same_way_or_offset() {
    let mut rig = rig();
    let uid = rig.constrain(json!([{"type": "align", "a": rig.pin_face("start"),
                                    "b": rig.plate_face("end")}]));
    let set = rig.set_json(&uid);
    assert_eq!(set["name"], "Constraint1");
    assert_eq!(set["state"], "placed", "{set}");
    assert_eq!(set["moved"], json!([rig.o2.to_string()]));
    assert_eq!(set["rows"][0]["holds"], true);
    // Facing: the pin stands on the plate where it was in x and y.
    let placed = rig.placement(rig.o2);
    assert_near(placed.translation, [100.0, 0.0, 5.0]);
    assert_near(placed.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]);
    // A plane on a plane leaves three motions.
    assert_eq!(rig.pin_dof(), 3);

    // Offset 2: 2 mm above; flipped: the same way, the pin turned over
    // below the plate's top.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    def["rows"][0]["offset"] = json!(2);
    rig.run(json!({"cmd": "edit_feature", "uid": uid, "def": def}));
    assert_near(
        rig.placement(rig.o2).apply_point([5.0, 5.0, 0.0]),
        [105.0, 5.0, 7.0],
    );
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    def["rows"][0]["flip"] = json!(true);
    def["rows"][0]["offset"] = json!(0);
    rig.run(json!({"cmd": "edit_feature", "uid": uid, "def": def}));
    let placed = rig.placement(rig.o2);
    assert_near(placed.apply_vector([0.0, 0.0, -1.0]), [0.0, 0.0, 1.0]);
    assert!((placed.apply_point([5.0, 5.0, 0.0])[2] - 5.0).abs() < 1e-9);
}

#[test]
fn an_offset_between_limits_is_free_or_held_at_rest() {
    let mut rig = rig();
    // The pin starts at z = 0: its bottom 5 below the plate's top, outside
    // 1..8, so it comes up to 1; inside them it stays.
    let uid = rig.constrain(json!([{"type": "align", "a": rig.pin_face("start"),
                                    "b": rig.plate_face("end"),
                                    "limits": {"min": 1, "max": 8}}]));
    let set = rig.set_json(&uid);
    assert!(
        (set["rows"][0]["value"].as_f64().unwrap() - 1.0).abs() < 1e-9,
        "{set}"
    );
    assert!((rig.placement(rig.o2).translation[2] - 6.0).abs() < 1e-9);
    // Free between its limits: four motions.
    assert_eq!(rig.pin_dof(), 4);
    // Held at a rest value.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    def["rows"][0]["limits"]["rest"] = json!("3 mm");
    rig.run(json!({"cmd": "edit_feature", "uid": uid, "def": def}));
    assert!((rig.placement(rig.o2).translation[2] - 8.0).abs() < 1e-9);
    // Limits in the wrong order, or a rest outside them, are refused.
    let error = rig.refuse(json!({"cmd": "add_constraint_set",
        "rows": [{"type": "align", "a": rig.pin_face("start"), "b": rig.plate_face("end"),
                  "limits": {"min": 8, "max": 1}}]}));
    assert!(
        error.contains("row 1 (align): limits: the minimum"),
        "{error}"
    );
}

#[test]
fn a_pin_inserts_into_a_hole_turning_freely_or_locked() {
    let mut rig = rig();
    let hole = rig.circle(rig.plate, "end", [5.0, 5.0, 5.0], 2.0);
    let rim = rig.circle(rig.pin, "start", [5.0, 5.0, 0.0], 2.0);
    let a = rig.on_pin(json!({"body": rig.pin, "edge": rim}));
    let b = rig.on_plate(json!({"body": rig.plate, "edge": hole}));
    // The circles' sides are their faces': the pin's rim looks down, the
    // hole's up: an insert.
    let row = query(&rig.doc, json!({"query": "constraint_row", "a": a, "b": b}));
    assert_eq!(row["kinds"], json!({"a": "circle", "b": "circle"}));
    assert_eq!(row["type"], "insert");
    assert_eq!(row["types"][0], "insert");
    assert!(
        row["types"]
            .as_array()
            .unwrap()
            .contains(&json!("insert_axis"))
    );
    assert!((row["measures"]["angle"].as_f64().unwrap() - std::f64::consts::PI).abs() < 1e-9);

    let uid = rig.constrain(json!([{"type": "insert", "a": a, "b": b, "offset": -5}]));
    assert_eq!(rig.set_json(&uid)["state"], "placed");
    // The pin's bottom is at the plate's bottom, its centre on the hole's.
    assert_near(rig.placement(rig.o2).translation, [0.0, 0.0, 0.0]);
    assert_eq!(rig.pin_dof(), 1);

    // Locked at 90 degrees about the axis: no motion left.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    def["rows"][0]["lock_rotation"] = json!(true);
    def["rows"][0]["angle"] = json!("90 deg");
    rig.run(json!({"cmd": "edit_feature", "uid": uid, "def": def}));
    let placed = rig.placement(rig.o2);
    assert_near(placed.apply_vector([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
    assert_near(placed.apply_point([5.0, 5.0, 0.0]), [5.0, 5.0, 0.0]);
    assert_eq!(rig.pin_dof(), 0);

    // Flipped: the rim looks the hole's way, the pin turned over.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    def["rows"][0] = json!({"type": "insert", "a": a, "b": b, "flip": true});
    rig.run(json!({"cmd": "edit_feature", "uid": uid, "def": def}));
    let placed = rig.placement(rig.o2);
    assert_near(placed.apply_vector([0.0, 0.0, -1.0]), [0.0, 0.0, 1.0]);
    assert_near(placed.apply_point([5.0, 5.0, 0.0]), [5.0, 5.0, 5.0]);
}

#[test]
fn an_axis_insert_leaves_the_depth_free_and_a_drag_moves_it() {
    let mut rig = rig();
    let hole = rig.side(
        rig.plate,
        0,
        SurfaceGeometry::Cylinder {
            origin: [5.0, 5.0, 2.5],
            axis: [0.0, 0.0, 1.0],
            radius: 2.0,
        },
    );
    let rim = rig.circle(rig.pin, "start", [5.0, 5.0, 0.0], 2.0);
    let a = rig.on_pin(json!({"body": rig.pin, "edge": rim}));
    let b = rig.on_plate(json!({"body": rig.plate, "face": hole}));
    let row = query(&rig.doc, json!({"query": "constraint_row", "a": a, "b": b}));
    assert_eq!(row["type"], "insert_axis", "{row}");
    rig.constrain(json!([{"type": "insert_axis", "a": a, "b": b}]));
    // On the axis, at the height it had.
    assert_near(rig.placement(rig.o2).translation, [0.0, 0.0, 0.0]);
    assert_eq!(rig.pin_dof(), 2);
    // A drag along the axis moves it; across it, it stays on the axis.
    let dragged = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Pin:1",
                                         "point": [5, 5, 0], "target": [5, 5, 7]}),
    );
    let t = &dragged["placements"][0]["transform"];
    assert!((t[2][3].as_f64().unwrap() - 7.0).abs() < 1e-6, "{dragged}");
    rig.run(json!({"cmd": "drag_occurrence", "occurrence": "Pin:1",
                   "point": [5, 5, 0], "target": [9, 5, 3]}));
    let placed = rig.placement(rig.o2);
    let bottom = placed.apply_point([5.0, 5.0, 0.0]);
    assert!(
        (bottom[0] - 5.0).abs() < 1e-6 && (bottom[1] - 5.0).abs() < 1e-6,
        "{bottom:?}"
    );
    assert!((bottom[2] - 3.0).abs() < 1e-6, "{bottom:?}");
}

#[test]
fn an_angle_turns_the_pin_and_limits_hold_it() {
    let mut rig = rig();
    let uid = rig.constrain(json!([{"type": "angle", "a": rig.pin_face("end"),
                                    "b": rig.plate_face("end"), "angle": "90 deg"}]));
    assert_eq!(rig.set_json(&uid)["state"], "placed");
    let up = rig.placement(rig.o2).apply_vector([0.0, 0.0, 1.0]);
    assert!(up[2].abs() < 1e-9, "{up:?}");
    assert_eq!(rig.pin_dof(), 5);
    // Between 30 and 60 degrees from parallel: it comes to 30.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    def["rows"][0] = json!({"type": "angle", "a": rig.pin_face("end"), "b": rig.plate_face("end"),
                            "limits": {"min": "30 deg", "max": "60 deg"}});
    rig.run(json!({"cmd": "edit_feature", "uid": uid, "def": def}));
    let set = rig.set_json(&uid);
    assert!(
        (set["rows"][0]["value"].as_f64().unwrap() - 30f64.to_radians()).abs() < 1e-9,
        "{set}"
    );
    // The limits are angles: parameters made for them are in degrees.
    let def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    let min = def["rows"][0]["limits"]["min"].as_str().unwrap().to_owned();
    let params = query(&rig.doc, json!({"query": "parameters"}));
    let p = params
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == min.as_str())
        .unwrap()
        .clone();
    assert_eq!(p["unit"], "deg", "{p}");
    // An angle outside 0..180 degrees is refused.
    let error = rig.refuse(json!({"cmd": "add_constraint_set",
        "rows": [{"type": "angle", "a": rig.pin_face("end"), "b": rig.plate_face("end"),
                  "angle": "200 deg"}]}));
    assert!(error.contains("between 0 and 180 degrees"), "{error}");
}

#[test]
fn center_and_tangent() {
    let mut rig = rig();
    let left = rig.side(
        rig.plate,
        0,
        SurfaceGeometry::Plane {
            origin: [0.0, 5.0, 2.5],
            normal: [-1.0, 0.0, 0.0],
        },
    );
    let right = rig.side(
        rig.plate,
        1,
        SurfaceGeometry::Plane {
            origin: [10.0, 5.0, 2.5],
            normal: [1.0, 0.0, 0.0],
        },
    );
    let ball = rig.side(
        rig.pin,
        0,
        SurfaceGeometry::Sphere {
            center: [5.0, 5.0, 2.5],
            radius: 2.0,
        },
    );
    // The pin's top centred between the plate's sides; the pin's ball on
    // the plate's top: centre 2 above it.
    let uid = rig.constrain(json!([
        {"type": "center", "a": rig.pin_face("end"),
         "b": rig.on_plate(json!({"body": rig.plate, "face": left})),
         "b2": rig.on_plate(json!({"body": rig.plate, "face": right}))},
        {"type": "tangent", "a": rig.on_pin(json!({"body": rig.pin, "face": ball})),
         "b": rig.plate_face("end")}
    ]));
    let set = rig.set_json(&uid);
    assert_eq!(set["rows"][0]["holds"], true, "{set}");
    assert_eq!(set["rows"][1]["holds"], true, "{set}");
    let placed = rig.placement(rig.o2);
    assert_near(placed.apply_point([5.0, 5.0, 2.5]), [5.0, 5.0, 7.0]);
    // The ball takes one motion, the center one.
    assert_eq!(rig.pin_dof(), 4);
    // Inside (flip): the ball's centre 2 below the plate's top.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    def["rows"][1]["flip"] = json!(true);
    rig.run(json!({"cmd": "edit_feature", "uid": uid, "def": def}));
    assert!((rig.placement(rig.o2).apply_point([5.0, 5.0, 2.5])[2] - 3.0).abs() < 1e-9);
    // A tangent of a point is refused at recompute, naming the row.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    def["rows"][1]["a"] = rig.on_pin(json!("origin"));
    rig.run(json!({"cmd": "edit_feature", "uid": uid, "def": def}));
    let set = rig.set_json(&uid);
    let error = set["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("row 2 (tangent): a tangent row takes"),
        "{set}"
    );
    assert_eq!(set["state"], "failed");
}

#[test]
fn rows_solve_with_joints_and_conflicts_name_them() {
    let mut rig = rig();
    // A planar joint holds the pin's bottom on the plate's top; a center
    // row then centres it in x, leaving two motions.
    let joint = rig.run(json!({"cmd": "add_joint", "kind": "planar", "flip": true,
                               "a": rig.pin_face("start"), "b": rig.plate_face("end")}));
    assert_eq!(joint["state"], "placed");
    let left = rig.side(
        rig.plate,
        0,
        SurfaceGeometry::Plane {
            origin: [0.0, 5.0, 2.5],
            normal: [-1.0, 0.0, 0.0],
        },
    );
    let right = rig.side(
        rig.plate,
        1,
        SurfaceGeometry::Plane {
            origin: [10.0, 5.0, 2.5],
            normal: [1.0, 0.0, 0.0],
        },
    );
    let center = json!({"type": "center", "a": rig.pin_face("end"),
                        "b": rig.on_plate(json!({"body": rig.plate, "face": left})),
                        "b2": rig.on_plate(json!({"body": rig.plate, "face": right}))});
    let uid = rig.constrain(json!([center]));
    assert_eq!(rig.set_json(&uid)["state"], "placed");
    let placed = rig.placement(rig.o2);
    assert!((placed.apply_point([5.0, 5.0, 5.0])[0] - 5.0).abs() < 1e-9);
    assert!((placed.translation[2] - 5.0).abs() < 1e-9);
    assert_eq!(rig.pin_dof(), 2);
    let joints = query(&rig.doc, json!({"query": "joints"}));
    let dof = &joints["dof"][0];
    assert_eq!(dof["overconstrained"], false, "{dof}");

    // A row against the joint: the pin's top on the plate's top.
    let error = rig.fails(json!({"cmd": "add_constraint_set",
        "rows": [{"type": "align", "a": rig.pin_face("end"), "b": rig.plate_face("end")}]}));
    assert!(
        error.contains("over-constrained: Joint1 and Constraint2 row 1 (align) cannot all hold"),
        "{error}"
    );
    // Two rows of one set that contradict each other.
    rig.run(json!({"cmd": "undo"}));
    rig.run(json!({"cmd": "delete_feature", "uid": joint["uid"]}));
    let error = rig.fails(json!({"cmd": "add_constraint_set",
        "rows": [{"type": "align", "a": rig.pin_face("start"), "b": rig.plate_face("end")},
                 {"type": "align", "a": rig.pin_face("end"), "b": rig.plate_face("end")}]}));
    assert!(error.contains("Constraint2 row 2 (align)"), "{error}");
    assert!(error.contains("Constraint2 row 1 (align)"), "{error}");
}

#[test]
fn rows_are_checked_before_they_are_solved() {
    let mut rig = rig();
    let a = rig.pin_face("start");
    let b = rig.plate_face("end");
    let cases = [
        (
            json!({"type": "align", "a": a, "b": b, "lock_rotation": true}),
            "lock_rotation is for insert rows",
        ),
        (
            json!({"type": "insert", "a": a, "b": b, "limits": {"min": 1}}),
            "limits are for align and angle rows",
        ),
        (
            json!({"type": "center", "a": a, "b": b, "offset": 1}),
            "offset is for align and insert rows",
        ),
        (
            json!({"type": "align", "a": a, "b": b, "a2": a}),
            "a2 and b2 are for center rows",
        ),
        (
            json!({"type": "align", "a": a, "b": a}),
            "a and b are on the same occurrence",
        ),
        (
            json!({"type": "align", "a": a, "b": b, "offset": 1, "limits": {"min": 0, "max": 2}}),
            "with limits",
        ),
    ];
    for (row, message) in cases {
        let error = rig.refuse(json!({"cmd": "add_constraint_set",
                                      "rows": [row]}));
        assert!(error.contains(message), "{message}: {error}");
    }
    let error = rig.refuse(json!({"cmd": "add_constraint_set",
                                  "rows": []}));
    assert!(error.contains("at least one row"), "{error}");
    // A plane is no insert's circle.
    let error = rig.fails(json!({"cmd": "add_constraint_set",
        "rows": [{"type": "insert", "a": a, "b": b}]}));
    assert!(
        error.contains("row 1 (insert): an insert's a must be a circle"),
        "{error}"
    );
    let row = query(
        &rig.doc,
        json!({"query": "constraint_row", "a": a, "b": b, "type": "insert"}),
    );
    assert_eq!(row["fits"], false);
    assert_eq!(row["type"], "align");
}

#[test]
fn suppress_delete_and_the_design_file() {
    let mut rig = rig();
    let uid = rig.constrain(json!([{"type": "align", "a": rig.pin_face("start"),
                                    "b": rig.plate_face("end"), "offset": "2 mm"}]));
    assert_near(rig.placement(rig.o2).translation, [100.0, 0.0, 7.0]);
    rig.run(json!({"cmd": "suppress_feature", "uid": uid}));
    assert_near(rig.placement(rig.o2).translation, [100.0, 0.0, 0.0]);
    assert_eq!(rig.set_json(&uid)["state"], "suppressed");
    rig.run(json!({"cmd": "suppress_feature", "uid": uid, "suppressed": false}));
    assert_near(rig.placement(rig.o2).translation, [100.0, 0.0, 7.0]);

    let text = rig.doc.to_json();
    assert!(text.contains("\"constraint_set\""), "{text}");
    let mut copy = Document::from_json(&text, MockKernel::default()).unwrap();
    copy.recompute();
    assert_eq!(
        query(&rig.doc, json!({"query": "joints"})),
        query(&copy, json!({"query": "joints"}))
    );
    assert_eq!(copy.to_json(), text);
    assert_eq!(copy.placement(rig.o2), rig.doc.placement(rig.o2));

    // Deleting the pin deletes the set.
    let deleted = rig.run(json!({"cmd": "delete_occurrence", "occurrence": "Pin:1"}));
    assert!(
        deleted["deleted"].as_array().unwrap().contains(&json!(uid)),
        "{deleted}"
    );
    rig.run(json!({"cmd": "undo"}));
    assert_eq!(rig.set_json(&uid)["state"], "placed");
    let _ = rig.o1;
}

// Centers between two faces on each side, held parallel (mitcad#3495): a
// width that centers an insert in a slot, a box in a box, a pin between
// two planes, without midplanes.

/// The pin's placement at x = 100, turned about its block's middle by
/// `about_y` and then `about_z` (radians).
fn turned_pin(about_y: f64, about_z: f64) -> Transform {
    let middle = [105.0, 5.0, 2.5];
    let turn = |axis: Vec3, angle: f64| Transform::rotation(middle, axis, angle).unwrap();
    turn([0.0, 1.0, 0.0], about_y)
        .after(&turn([0.0, 0.0, 1.0], about_z))
        .after(&Transform::translation([100.0, 0.0, 0.0]))
}

/// The `i`-th side face of `body` made a plane; the reference on its
/// occurrence.
fn side_plane(rig: &Rig, body: BodyUid, i: usize, origin: Vec3, normal: Vec3) -> Value {
    let face = rig.side(body, i, SurfaceGeometry::Plane { origin, normal });
    let geometry = json!({"body": body, "face": face});
    if body == rig.plate {
        rig.on_plate(geometry)
    } else {
        rig.on_pin(geometry)
    }
}

fn assert_along_x(t: &Transform, local: Vec3) {
    let v = t.apply_vector(local);
    assert!((v[0].abs() - 1.0).abs() < 1e-7, "{v:?} is not along x");
}

#[test]
fn a_width_center_holds_an_insert_parallel_in_a_slot_it_slides_down() {
    // The insert (the pin's block, its sides 6 apart) starts turned two
    // ways; the slot's walls are the plate's sides, 10 apart.
    let mut rig = rig_with_pin_at(turned_pin(0.3, 0.2));
    let left = side_plane(&rig, rig.plate, 0, [0.0, 5.0, 2.5], [-1.0, 0.0, 0.0]);
    let right = side_plane(&rig, rig.plate, 1, [10.0, 5.0, 2.5], [1.0, 0.0, 0.0]);
    let near = side_plane(&rig, rig.pin, 0, [2.0, 5.0, 2.5], [-1.0, 0.0, 0.0]);
    let far = side_plane(&rig, rig.pin, 1, [8.0, 5.0, 2.5], [1.0, 0.0, 0.0]);
    let uid = rig.constrain(json!([{"type": "center", "a": near, "a2": far,
                                    "b": left, "b2": right, "parallel": true}]));
    let set = rig.set_json(&uid);
    assert_eq!(set["state"], "placed", "{set}");
    assert_eq!(set["rows"][0]["holds"], true, "{set}");
    // The insert's middle on the slot's middle plane, its sides along the
    // walls.
    let placed = rig.placement(rig.o2);
    let middle = placed.apply_point([5.0, 5.0, 2.5]);
    assert!((middle[0] - 5.0).abs() < 1e-7, "{middle:?}");
    assert_along_x(&placed, [1.0, 0.0, 0.0]);
    // Down the slot, up and down and the turn about the walls' normal stay
    // free.
    assert_eq!(rig.pin_dof(), 3);
    // A drag down the slot moves it there, centred and parallel still.
    let to = [middle[0], middle[1] + 7.0, middle[2]];
    rig.run(json!({"cmd": "drag_occurrence", "occurrence": "Pin:1",
                   "point": middle, "target": to}));
    let dragged = rig.placement(rig.o2);
    let moved = dragged.apply_point([5.0, 5.0, 2.5]);
    assert!((moved[0] - 5.0).abs() < 1e-6, "{moved:?}");
    assert!((moved[1] - to[1]).abs() < 1e-6, "{moved:?}");
    assert_along_x(&dragged, [1.0, 0.0, 0.0]);
    assert_eq!(rig.set_json(&uid)["rows"][0]["holds"], true);

    // Without Parallel the same center leaves the turns free, as a center
    // always has; the design stores no `parallel` then.
    let mut def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    assert_eq!(def["rows"][0]["parallel"], true, "{def}");
    def["rows"][0]["parallel"] = json!(false);
    rig.run(json!({"cmd": "edit_feature", "uid": uid, "def": def}));
    let def = query(&rig.doc, json!({"query": "feature", "uid": uid}))["def"].clone();
    assert!(def["rows"][0].get("parallel").is_none(), "{def}");
    assert_eq!(rig.pin_dof(), 5);
}

/// The degrees of freedom of the rig's root: none of its joints and
/// constraints redundant or conflicting.
fn assert_not_overconstrained(rig: &Rig) {
    let joints = query(&rig.doc, json!({"query": "joints"}));
    let dof = &joints["dof"][0];
    assert_eq!(dof["overconstrained"], false, "{dof}");
    assert_eq!(dof["redundant"], json!([]), "{dof}");
    assert_eq!(dof["conflicting"], json!([]), "{dof}");
}

/// The rig with a box (the pin's block, its sides 4 x 4 about its middle)
/// in a box (the plate's, 10 x 10), turned, and the rows of a width
/// center held parallel between their x sides (`row(0)`) and y sides
/// (`row(2)`).
fn box_in_a_box() -> (Rig, impl Fn(usize) -> Value) {
    // Off the middle up and across too, so each width moves it.
    let start = Transform::translation([0.0, 2.0, 1.0]).after(&turned_pin(0.0, 0.25));
    let rig = rig_with_pin_at(start);
    let walls = [
        ([0.0, 5.0, 2.5], [-1.0, 0.0, 0.0]),
        ([10.0, 5.0, 2.5], [1.0, 0.0, 0.0]),
        ([5.0, 0.0, 2.5], [0.0, -1.0, 0.0]),
        ([5.0, 10.0, 2.5], [0.0, 1.0, 0.0]),
    ];
    let inner = [
        ([3.0, 5.0, 2.5], [-1.0, 0.0, 0.0]),
        ([7.0, 5.0, 2.5], [1.0, 0.0, 0.0]),
        ([5.0, 3.0, 2.5], [0.0, -1.0, 0.0]),
        ([5.0, 7.0, 2.5], [0.0, 1.0, 0.0]),
    ];
    let outer: Vec<Value> = (0..4)
        .map(|i| side_plane(&rig, rig.plate, i, walls[i].0, walls[i].1))
        .collect();
    let boxed: Vec<Value> = (0..4)
        .map(|i| side_plane(&rig, rig.pin, i, inner[i].0, inner[i].1))
        .collect();
    let row = move |k: usize| {
        json!({"type": "center", "a": boxed[k], "a2": boxed[k + 1],
               "b": outer[k], "b2": outer[k + 1], "parallel": true})
    };
    (rig, row)
}

/// The pin's box centred in the plate's in x and y, its sides along the
/// walls.
fn assert_centred_in_the_box(rig: &Rig) {
    let placed = rig.placement(rig.o2);
    let middle = placed.apply_point([5.0, 5.0, 2.5]);
    assert!(
        (middle[0] - 5.0).abs() < 1e-7 && (middle[1] - 5.0).abs() < 1e-7,
        "{middle:?}"
    );
    assert_along_x(&placed, [1.0, 0.0, 0.0]);
    let y = placed.apply_vector([0.0, 1.0, 0.0]);
    assert!((y[1].abs() - 1.0).abs() < 1e-7, "{y:?}");
}

#[test]
fn two_width_centers_at_right_angles_are_not_redundant() {
    // mitcad#3530: both rows hold the turn about their common direction
    // (up and down); it is counted once, in one set and in two
    // constraints, and a third row across both takes no turn either.
    let (mut rig, row) = box_in_a_box();
    let uid = rig.constrain(json!([row(0), row(2)]));
    let set = rig.set_json(&uid);
    assert_eq!(set["state"], "placed", "{set}");
    assert_eq!(set["rows"][0]["holds"], true, "{set}");
    assert_eq!(set["rows"][1]["holds"], true, "{set}");
    assert_centred_in_the_box(&rig);
    assert_eq!(rig.pin_dof(), 1);
    assert_not_overconstrained(&rig);

    let (mut rig, row) = box_in_a_box();
    let first = rig.constrain(json!([row(0)]));
    let second = rig.constrain(json!([row(2)]));
    // In effect: placed when it moved the box, satisfied when the box was
    // already where it holds.
    let in_effect = |set: &Value| {
        assert!(
            set["state"] == "placed" || set["state"] == "satisfied",
            "{set}"
        );
        assert_eq!(set["rows"][0]["holds"], true, "{set}");
    };
    for uid in [&first, &second] {
        in_effect(&rig.set_json(uid));
    }
    assert_centred_in_the_box(&rig);
    assert_eq!(rig.pin_dof(), 1);
    assert_not_overconstrained(&rig);
    // Up and down too: the box's bottom and top centred between the
    // plate's (both 5 high), the turns all held already.
    let third = rig.constrain(json!([{"type": "center", "parallel": true,
        "a": rig.pin_face("start"), "a2": rig.pin_face("end"),
        "b": rig.plate_face("start"), "b2": rig.plate_face("end")}]));
    in_effect(&rig.set_json(&third));
    assert_centred_in_the_box(&rig);
    let middle = rig.placement(rig.o2).apply_point([5.0, 5.0, 2.5]);
    assert!((middle[2] - 2.5).abs() < 1e-7, "{middle:?}");
    assert_eq!(rig.pin_dof(), 0);
    assert_not_overconstrained(&rig);

    // Without the first, the second holds both of its turns again.
    rig.run(json!({"cmd": "suppress_feature", "uid": first}));
    assert_eq!(rig.set_json(&second)["rows"][0]["holds"], true);
    assert_not_overconstrained(&rig);
}

#[test]
fn a_pin_centers_between_two_planes_along_them() {
    // The pin's axis as a cylindrical face and as its rim (a circle): the
    // same axis either way.
    for rim in [false, true] {
        let mut rig = rig_with_pin_at(turned_pin(0.3, 0.0));
        let left = side_plane(&rig, rig.plate, 0, [0.0, 5.0, 2.5], [-1.0, 0.0, 0.0]);
        let right = side_plane(&rig, rig.plate, 1, [10.0, 5.0, 2.5], [1.0, 0.0, 0.0]);
        let pin = if rim {
            let edge = rig.circle(rig.pin, "start", [5.0, 5.0, 0.0], 2.0);
            rig.on_pin(json!({"body": rig.pin, "edge": edge}))
        } else {
            let face = rig.side(
                rig.pin,
                0,
                SurfaceGeometry::Cylinder {
                    origin: [5.0, 5.0, 0.0],
                    axis: [0.0, 0.0, 1.0],
                    radius: 2.0,
                },
            );
            rig.on_pin(json!({"body": rig.pin, "face": face}))
        };
        let uid = rig.constrain(json!([{"type": "center", "a": pin, "b": left,
                                        "b2": right, "parallel": true}]));
        let set = rig.set_json(&uid);
        assert_eq!(set["rows"][0]["holds"], true, "rim {rim}: {set}");
        // The axis in the plane midway between the faces.
        let placed = rig.placement(rig.o2);
        assert!(
            (placed.apply_point([5.0, 5.0, 0.0])[0] - 5.0).abs() < 1e-7,
            "rim {rim}"
        );
        let axis = placed.apply_vector([0.0, 0.0, 1.0]);
        assert!(axis[0].abs() < 1e-7, "rim {rim}: {axis:?}");
        // Along the planes, about its axis and about the planes' normal it
        // still moves.
        assert_eq!(rig.pin_dof(), 4, "rim {rim}");
    }
}

/// mitcad#4256: a part centred on a wedge, between two faces across each
/// other (an imported relationship centring a profile on a part's two
/// slanted faces, their normals 126° apart): its point ends on the plane
/// that halves the wedge's angle.
#[test]
fn a_center_between_faces_across_each_other_is_on_the_plane_halving_their_angle() {
    let mut rig = rig_with_pin_at(Transform::translation([100.0, 7.0, 0.0]));
    // The wedge's faces meet along the z axis, 30° to either side of x,
    // their normals pointing away from each other; their origins at
    // different distances from the edge.
    let (c, s) = (30f64.to_radians().cos(), 30f64.to_radians().sin());
    let upper = side_plane(&rig, rig.plate, 0, [10.0 * c, 10.0 * s, 2.5], [-s, c, 0.0]);
    let lower = side_plane(&rig, rig.plate, 1, [5.0 * c, -5.0 * s, 1.0], [-s, -c, 0.0]);
    let point = rig.on_pin(json!("origin"));
    let fits = query(
        &rig.doc,
        json!({"query": "constraint_row", "type": "center", "a": point, "b": upper,
               "b2": lower}),
    );
    assert_eq!(fits["fits"], true, "{fits}");
    let uid = rig.constrain(json!([{"type": "center", "a": point, "b": upper, "b2": lower}]));
    let set = rig.set_json(&uid);
    assert_eq!(set["rows"][0]["holds"], true, "{set}");
    // On the plane y = 0, which halves the wedge; one equation.
    let o = rig.placement(rig.o2).apply_point([0.0; 3]);
    assert!(o[1].abs() < 1e-7, "{o:?}");
    assert_eq!(rig.pin_dof(), 5);
}

#[test]
fn a_center_refuses_pairs_that_give_no_parallel_at_their_field() {
    let mut rig = rig();
    let left = side_plane(&rig, rig.plate, 0, [0.0, 5.0, 2.5], [-1.0, 0.0, 0.0]);
    let right = side_plane(&rig, rig.plate, 1, [10.0, 5.0, 2.5], [1.0, 0.0, 0.0]);
    let floor = side_plane(&rig, rig.plate, 2, [5.0, 0.0, 2.5], [0.0, -1.0, 0.0]);
    let near = side_plane(&rig, rig.pin, 0, [2.0, 5.0, 2.5], [-1.0, 0.0, 0.0]);
    let across = side_plane(&rig, rig.pin, 1, [5.0, 8.0, 2.5], [0.0, 1.0, 0.0]);
    let round = rig.side(
        rig.pin,
        2,
        SurfaceGeometry::Cylinder {
            origin: [5.0, 5.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 2.0,
        },
    );
    let round = rig.on_pin(json!({"body": rig.pin, "face": round}));
    let point = rig.on_pin(json!("origin"));
    let check = |a: &Value, a2: Option<&Value>, b2: &Value, parallel: bool| {
        let mut q = json!({"query": "constraint_row", "type": "center", "a": a,
                           "b": left, "b2": b2, "parallel": parallel});
        if let Some(a2) = a2 {
            q["a2"] = a2.clone();
        }
        query(&rig.doc, q)
    };
    let refused = |answer: Value, reference: &str, words: &str| {
        assert_eq!(answer["fits"], false, "{answer}");
        assert_eq!(answer["reference"], reference, "{answer}");
        assert!(
            answer["error"].as_str().unwrap().contains(words),
            "{answer}"
        );
    };
    // A point has no direction; a planar and a round moving face give
    // none; without Parallel they center as before.
    refused(
        check(&point, None, &right, true),
        "a",
        "no direction to hold parallel",
    );
    assert_eq!(check(&point, None, &right, false)["fits"], true);
    refused(
        check(&near, Some(&round), &right, true),
        "a2",
        "both planar or both cylindrical",
    );
    assert_eq!(check(&near, Some(&round), &right, false)["fits"], true);
    // Two planar moving faces across each other have no middle, with
    // Parallel or not (mitcad#3530).
    for parallel in [true, false] {
        refused(
            check(&near, Some(&across), &right, parallel),
            "a2",
            "the two moving faces of a center are not parallel",
        );
    }
    // Faces across each other on the other side center on the plane that
    // halves their angle (mitcad#4256), with Parallel or not.
    for parallel in [true, false] {
        assert_eq!(check(&near, None, &floor, parallel)["fits"], true);
    }
    // The same face twice, or a face in Geometry 2's plane facing the
    // other way, leave no width between them (mitcad#3530).
    let flush = side_plane(&rig, rig.plate, 3, [0.0, 8.0, 1.0], [1.0, 0.0, 0.0]);
    for b2 in [&left, &flush] {
        for parallel in [true, false] {
            refused(
                check(&near, None, b2, parallel),
                "b2",
                "the two faces of a center lie in one plane",
            );
        }
    }
    // At recompute the row is named; Parallel is a center's only.
    let error = rig.fails(json!({"cmd": "add_constraint_set",
        "rows": [{"type": "center", "a": near, "a2": across, "b": left, "b2": right,
                  "parallel": true}]}));
    assert!(
        error.contains("row 1 (center): the two moving faces of a center are not parallel"),
        "{error}"
    );
    rig.run(json!({"cmd": "undo"}));
    let error = rig.fails(json!({"cmd": "add_constraint_set",
        "rows": [{"type": "center", "a": near, "b": left, "b2": left}]}));
    assert!(
        error.contains("row 1 (center): the two faces of a center lie in one plane"),
        "{error}"
    );
    rig.run(json!({"cmd": "undo"}));
    let error = rig.refuse(json!({"cmd": "add_constraint_set",
        "rows": [{"type": "align", "a": near, "b": left, "parallel": true}]}));
    assert!(error.contains("parallel is for center rows"), "{error}");
}
