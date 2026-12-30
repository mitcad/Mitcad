// SPDX-License-Identifier: MIT
//! Mount Component on any flat face (mitcad#6892), with the mock kernel: a
//! bracket put on the top of a plate that is no Build profile.
//!
//! The plate is a box `PL` (120) x 80 x 10 on XY in a component of its own,
//! its top at z = 10 with straight edges at x = 0, x = PL, y = 0 and
//! y = 80. The bracket is a plate 40 x 40 x 4 with its face frame on its
//! underside and four hole frames 12 mm from its middle each way, so that
//! the middle of its mount holes is its own.
//!
//! - the click is measured from the two nearest straight edges, snaps to
//!   the face's middle, and an angle turns the component there; the mount
//!   follows the face when its size changes;
//! - the holes are the plate's own when it is placed once, the assembly's
//!   in the occurrence clicked when it is placed twice (or in all by
//!   choice, changed by an edit), and the assembly's in a linked plate;
//!   those follow the bracket and the plate;
//! - holes that are there are used: a position over all of them is offered
//!   and snapped to, and with two of four there only two are drilled;
//! - a hole off the face or over an opening refuses the mount, a warning
//!   without holes; one that breaks the face's edge is a warning;
//! - Count, a pattern, Replace Component, Undo and Save Component as Design
//!   work as on a profile, whose own mount keeps the record it had.
//!
//! In files of their own (mitcad#7709): what it goes on and whose the holes
//! are (`targets.rs`), the holes that are there (`existing_holes.rs`), the
//! references its distances are measured from (`references.rs`) and its
//! copies and its other commands (`copies.rs`).

use std::f64::consts::FRAC_PI_6;

use serde_json::{Value, json};

use mitcad_model::datum::{CurveGeometry, Datum, SurfaceGeometry};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Axis, Curve3, Cylinder, Plane};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions};
use mitcad_model_tests_support::test_library::*;

mod copies;
mod existing_holes;
mod references;
mod targets;

/// Geometric comparisons allow a micrometre.
const EPS: f64 = 1e-3;

/// A bracket named `name` in the active component: 40 x 40 x 4 on XY, its
/// face frame `base` on its underside and hole frames of `diameter` at
/// (±`half`, ±`half`). The active component again after.
fn bracket(doc: &mut Document<MockKernel>, name: &str, half: f64, diameter: f64) -> ComponentUid {
    let parent = doc.active_component();
    command(doc, json!({"cmd": "create_component", "name": name})).unwrap();
    let made = doc.active_component();
    doc.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [-20, -20],
                    "length": 40, "width": 40, "height": 4, "operation": "new_body"})),
        None,
    )
    .unwrap();
    doc.add_feature(
        &def(json!({"type": "joint_origin",
                    "geometry": {"origin": [0, 0, 0], "normal": [0, 0, -1], "x_axis": [1, 0, 0]},
                    "mount": {"name": "base", "kind": "face"}})),
        Some("mount:base"),
    )
    .unwrap();
    for (k, (x, y)) in [(-half, -half), (half, -half), (half, half), (-half, half)]
        .into_iter()
        .enumerate()
    {
        let hole = format!("hole_{}", k + 1);
        doc.add_feature(
            &def(json!({"type": "joint_origin",
                        "geometry": {"origin": [x, y, 0], "normal": [0, 0, -1],
                                     "x_axis": [1, 0, 0]},
                        "mount": {"name": hole, "kind": "hole", "diameter": diameter}})),
            Some(&format!("mount:{hole}")),
        )
        .unwrap();
    }
    command(
        doc,
        json!({"cmd": "activate_component", "component": parent.to_string()}),
    )
    .unwrap();
    doc.recompute();
    made
}

/// The plate, its placement and the bracket in one design.
struct Rig {
    doc: Document<MockKernel>,
    plate: ComponentUid,
    at: OccurrenceUid,
    /// The plate's box.
    solid: FeatureUid,
    bracket: ComponentUid,
}

/// A mock kernel whose boxes have flat sides with straight edges.
fn flat_sides(kernel: &MockKernel) {
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_edge_curves.set(true);
    kernel.box_face_outlines.set(true);
}

/// The plate's box in the active component.
fn plate_box(doc: &mut Document<MockKernel>) -> FeatureUid {
    doc.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [0, 0],
                    "length": "PL", "width": 80, "height": 10, "operation": "new_body"})),
        None,
    )
    .unwrap()
    .uid
}

/// The rig with the plate at the origin and a bracket of `diameter` holes.
fn rig(diameter: f64) -> Rig {
    let mut doc = design();
    flat_sides(doc.kernel());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "PL", "expression": "120 mm"}),
    )
    .unwrap();
    let (plate, at) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let solid = plate_box(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let bracket = bracket(&mut doc, "Bracket", 12.0, diameter);
    all_ok(&doc);
    Rig {
        doc,
        plate,
        at,
        solid,
        bracket,
    }
}

impl Rig {
    fn face(&self, role: &str) -> Value {
        json!({"body": BodyUid::new(self.solid, 0), "face": format!("{}:{role}", self.solid)})
    }

    /// The mount's fields: the bracket on the plate's top, clicked at
    /// (`x`, `y`), drilled through, with more fields over them.
    fn fields(&self, x: f64, y: f64, more: Value) -> Value {
        let mut fields = json!({
            "cmd": "build_mount",
            "component": self.bracket.to_string(),
            "at": {"occurrence": self.at.to_string(), "geometry": self.face("top"),
                   "point": [x, y, 10.0]},
            "hole": {"kind": "drill", "depth": "through"},
        });
        for (k, v) in more.as_object().unwrap() {
            fields[k] = v.clone();
        }
        fields
    }

    fn mount(&mut self, x: f64, y: f64, more: Value) -> Value {
        let fields = self.fields(x, y, more);
        let answer = command(&mut self.doc, fields).unwrap();
        all_ok(&self.doc);
        answer
    }

    /// The preview of [`Rig::fields`].
    fn preview(&self, x: f64, y: f64, more: Value) -> Value {
        let mut fields = self.fields(x, y, more);
        fields.as_object_mut().unwrap().remove("cmd");
        fields["query"] = json!("build_mount_preview");
        query(&self.doc, fields)
    }

    /// `build_mount_edit` of the bracket.
    fn edit(&mut self, change: Value) -> Result<Value, String> {
        let mut fields = json!({"cmd": "build_mount_edit", "component": self.bracket.to_string()});
        for (k, v) in change.as_object().unwrap() {
            fields[k] = v.clone();
        }
        command(&mut self.doc, fields)
    }

    fn set_length(&mut self, length: f64) {
        command(
            &mut self.doc,
            json!({"cmd": "set_parameter", "name": "PL", "value": length}),
        )
        .unwrap();
        all_ok(&self.doc);
    }

    /// The plate placed a second time, 500 mm along x.
    fn place_again(&mut self) -> OccurrenceUid {
        self.doc
            .copy_occurrence(self.at, Some(Transform::translation([500.0, 0.0, 0.0])))
            .unwrap()
    }

    /// The plate made `height` high.
    fn set_height(&mut self, height: f64) {
        let mut solid = feature_def(&self.doc, self.solid);
        solid["height"] = json!(height);
        self.doc.edit_feature(self.solid, &def(solid)).unwrap();
        all_ok(&self.doc);
    }

    /// Where the bracket is placed.
    fn bracket_occurrence(&self) -> OccurrenceUid {
        self.doc
            .assembly()
            .occurrences_of(self.bracket)
            .next()
            .unwrap()
            .uid
    }

    /// Whether the bracket's middle, on its underside, is at `at`.
    fn bracket_at(&self, at: [f64; 3]) -> bool {
        let placed = self.doc.placement(self.bracket_occurrence()).unwrap();
        let there = placed.translation;
        let near = (0..3).all(|i| (there[i] - at[i]).abs() < EPS);
        if !near {
            eprintln!("the bracket is at {there:?}, expected {at:?}");
        }
        near
    }

    /// The bracket's record of its mount.
    fn record(&self) -> Value {
        self.doc
            .assembly()
            .component(self.bracket)
            .and_then(|c| c.build.clone())
            .and_then(|r| r.mount)
            .unwrap()
    }

    /// Holes in the plate's top at `spots`, `diameter` wide, with `thread`,
    /// through it: a Hole feature whose rims and walls the mock knows.
    fn drill(&mut self, spots: &[[f64; 2]], diameter: f64, thread: Option<&str>) -> FeatureUid {
        self.drill_in((10.0, None), spots, diameter, thread)
    }

    /// [`Rig::drill`] in a plate `height` high, down to `floor` (its height
    /// too); through the plate without one.
    fn drill_in(
        &mut self,
        (height, floor): (f64, Option<f64>),
        spots: &[[f64; 2]],
        diameter: f64,
        thread: Option<&str>,
    ) -> FeatureUid {
        self.doc.activate_component(self.plate).unwrap();
        let depth = height - floor.unwrap_or(0.0);
        let points: Vec<[f64; 3]> = spots.iter().map(|[x, y]| [*x, *y, height]).collect();
        let mut hole = json!({"type": "hole",
            "placement": {"type": "face", "body": BodyUid::new(self.solid, 0),
                          "face": format!("{}:top", self.solid), "points": points},
            "diameter": diameter, "extent": {"type": "distance", "depth": depth}});
        if let Some(size) = thread {
            hole["thread"] = json!({"designation": size});
        }
        // The feature's uid is told by adding it; the mock learns the rims
        // and the design is worked out again.
        let uid = self.doc.add_feature(&def(hole), None).unwrap().uid;
        self.doc.activate_component(ComponentUid::ROOT).unwrap();
        self.tell_holes(uid, (height, floor), spots, diameter);
        // Evaluated anew, with its rims: its first result, made without
        // them, is kept until another takes its place in the design and it
        // is cleared. The depth, as a thread sets the bore and its hole's
        // diameter is not read.
        for depth in [depth - 1.0, depth] {
            let mut hole = feature_def(&self.doc, uid);
            hole["extent"]["depth"] = json!(depth);
            self.doc.edit_feature(uid, &def(hole)).unwrap();
            self.doc.clear_memory_cache();
        }
        all_ok(&self.doc);
        uid
    }

    /// Tells the mock the rims, the walls and the openings of the holes of
    /// `hole` in the plate's top.
    fn tell_holes(
        &self,
        hole: FeatureUid,
        (height, floor): (f64, Option<f64>),
        spots: &[[f64; 2]],
        diameter: f64,
    ) {
        let kernel = self.doc.kernel();
        let top: FaceName = format!("{}:top", self.solid).parse().unwrap();
        let r = diameter / 2.0;
        for (k, [x, y]) in spots.iter().enumerate() {
            let wall: FaceName = format!("{hole}:hole{k}.wall").parse().unwrap();
            let start = [x + r, *y, height];
            kernel.edge_curves.borrow_mut().insert(
                EdgeName::new(top.clone(), wall.clone()).to_string(),
                CurveGeometry::Circle {
                    center: [*x, *y, height],
                    normal: [0.0, 0.0, 1.0],
                    radius: r,
                    start,
                    end: start,
                },
            );
            kernel.face_cylinders.borrow_mut().insert(
                wall.to_string(),
                Cylinder {
                    axis: Axis {
                        origin: [*x, *y, floor.unwrap_or(0.0)],
                        direction: [0.0, 0.0, 1.0],
                    },
                    radius: r,
                    length: height - floor.unwrap_or(0.0),
                    internal: true,
                },
            );
            kernel
                .cut_edges
                .borrow_mut()
                .push((top.clone(), wall.clone()));
            kernel
                .openings
                .borrow_mut()
                .push(([x - r, y - r], [x + r, y + r], floor));
        }
    }

    /// Where the bracket's holes come when its middle is at (`x`, `y`) on
    /// the plate, turned by `angle`.
    fn spots(x: f64, y: f64, angle: f64) -> Vec<[f64; 3]> {
        let (s, c) = angle.sin_cos();
        [[-12.0, -12.0], [12.0, -12.0], [12.0, 12.0], [-12.0, 12.0]]
            .into_iter()
            .map(|[a, b]: [f64; 2]| [x + c * a - s * b, y + s * a + c * b, 10.0])
            .collect()
    }
}

/// `spots` at the height `z`.
fn at_height(spots: Vec<[f64; 3]>, z: f64) -> Vec<[f64; 3]> {
    spots.into_iter().map(|[x, y, _]| [x, y, z]).collect()
}

fn uids(value: &Value) -> Vec<FeatureUid> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().parse().unwrap())
        .collect()
}

/// A feature's definition as the api gives it.
fn feature_def(doc: &Document<MockKernel>, feature: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": feature.to_string()}))["def"].clone()
}

/// Whether the points `points` of a mount are at `spots`, in any order.
fn at_spots(doc: &Document<MockKernel>, points: &Value, spots: &[[f64; 3]]) -> bool {
    let places: Vec<[f64; 3]> = uids(points)
        .iter()
        .map(|p| match doc.datum(*p) {
            Some(Datum::Point(point)) => point.point,
            other => panic!("{p} is no point: {other:?}"),
        })
        .collect();
    let near = |p: &[f64; 3], q: &[f64; 3]| (0..3).all(|i| (p[i] - q[i]).abs() < EPS);
    let all =
        places.len() == spots.len() && spots.iter().all(|s| places.iter().any(|p| near(p, s)));
    if !all {
        eprintln!("points {places:?}, expected {spots:?}");
    }
    all
}

fn close(a: &Value, b: f64) -> bool {
    a.as_f64().is_some_and(|a| (a - b).abs() < EPS)
}

fn texts(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .map(|v| v.as_str().map_or_else(|| v.to_string(), ToOwned::to_owned))
        .collect()
}

// Position.

#[test]
fn a_click_is_measured_from_the_two_nearest_edges_and_the_plate_gets_the_holes() {
    let mut r = rig(5.5);
    let answer = r.mount(40.0, 30.0, json!({}));
    let holes = uids(&answer["holes"]);
    assert_eq!(holes.len(), 4, "{answer}");
    assert!(answer["plane"].is_null(), "{answer}");
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(40.0, 30.0, 0.0)
    ));
    for f in holes.iter().chain(&uids(&answer["points"])) {
        assert_eq!(r.doc.feature(*f).unwrap().component, r.plate);
    }
    // A rigid joint with its place; the record says where it is measured
    // from and nothing of a profile.
    let joint: FeatureUid = answer["joint"].as_str().unwrap().parse().unwrap();
    let joint = feature_def(&r.doc, joint);
    assert_eq!(joint["kind"], "rigid", "{joint}");
    assert!(joint["place"]["edge1"].is_object(), "{joint}");
    let record = r.record();
    let place = &record["place"];
    let solid = r.solid;
    assert_eq!(
        place["edge1"]["edge"],
        json!(edge_name(solid, "top", "side0")),
        "{record}"
    );
    assert_eq!(
        place["edge2"]["edge"],
        json!(edge_name(solid, "top", "side3")),
        "{record}"
    );
    assert!(close(&place["offset1"], 30.0), "{record}");
    assert!(close(&place["offset2"], 40.0), "{record}");
    for key in ["side", "across", "rotate", "flip", "holes_in", "center"] {
        assert!(record.get(key).is_none(), "{key}: {record}");
    }
    assert!(record["at"].get("point").is_none(), "{record}");
}

fn edge_name(solid: FeatureUid, a: &str, b: &str) -> String {
    let face = |role: &str| -> FaceName { format!("{solid}:{role}").parse().unwrap() };
    EdgeName::new(face(a), face(b)).to_string()
}

#[test]
fn distances_keep_from_a_far_edge_and_the_middle_stays_the_middle() {
    // 20 from the far short edge, 15 from the far long one.
    let mut r = rig(5.5);
    let answer = r.mount(100.0, 65.0, json!({}));
    r.set_length(200.0);
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(180.0, 65.0, 0.0)
    ));
    // Near the middle it snaps to it and stays there.
    let mut r = rig(5.5);
    let mut fields = r.fields(61.0, 41.0, json!({}));
    fields["at"]["snap"] = json!(3.0);
    let answer = command(&mut r.doc, fields).unwrap();
    all_ok(&r.doc);
    assert_eq!(r.record()["center"], "middle", "{}", r.record());
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(60.0, 40.0, 0.0)
    ));
    r.set_length(200.0);
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(100.0, 40.0, 0.0)
    ));
}

#[test]
fn typed_distances_and_an_angle_place_it() {
    let mut r = rig(5.5);
    let answer = r.mount(40.0, 30.0, json!({}));
    let mut place = r.record()["place"].clone();
    place["offset1"] = json!("35 mm");
    place["offset2"] = json!("PL / 2");
    place["angle"] = json!("30 deg");
    let edited = r.edit(json!({"place": place})).unwrap();
    all_ok(&r.doc);
    assert_eq!(edited["holes"], answer["holes"], "the same holes, moved");
    assert_eq!(edited["points"], answer["points"]);
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(60.0, 35.0, FRAC_PI_6)
    ));
    // The expression lives on.
    r.set_length(140.0);
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(70.0, 35.0, FRAC_PI_6)
    ));
    command(&mut r.doc, json!({"cmd": "undo"})).unwrap();
    command(&mut r.doc, json!({"cmd": "undo"})).unwrap();
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(40.0, 30.0, 0.0)
    ));
}

#[test]
fn a_round_face_is_measured_from_its_centre() {
    let mut r = rig(5.5);
    let (disc, at) = r
        .doc
        .create_component(
            Some("Disc"),
            Transform::translation([0.0, 300.0, 0.0]),
            true,
        )
        .unwrap();
    let solid = r
        .doc
        .add_feature(
            &def(json!({"type": "cylinder", "plane": "xy", "center": [0, 0],
                        "diameter": 200, "height": 10, "operation": "new_body"})),
            None,
        )
        .unwrap()
        .uid;
    r.doc.activate_component(ComponentUid::ROOT).unwrap();
    // The mock's bounds of it are not round about its axis: its circle is
    // about their middle here.
    let body = BodyUid::new(solid, 0);
    let bounds = r.doc.body_shape(body).unwrap().bounds.unwrap();
    let centre: [f64; 3] = [
        (bounds.min[0] + bounds.max[0]) / 2.0,
        (bounds.min[1] + bounds.max[1]) / 2.0,
        bounds.max[2],
    ];
    let radius = (bounds.max[0] - bounds.min[0]) / 2.0;
    let start = [centre[0] + radius, centre[1], centre[2]];
    let kernel = r.doc.kernel();
    kernel.edge_curves.borrow_mut().insert(
        edge_name(solid, "top", "side0"),
        CurveGeometry::Circle {
            center: centre,
            normal: [0.0, 0.0, 1.0],
            radius,
            start,
            end: start,
        },
    );
    kernel.face_outlines.borrow_mut().insert(
        format!("{solid}:top"),
        vec![Curve3::Conic {
            center: centre,
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: radius,
            minor: radius,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        }],
    );
    let click = [centre[0] + 9.0, centre[1] + 5.0 + 300.0, centre[2]];
    let mut fields = r.fields(0.0, 0.0, json!({}));
    fields["at"] = json!({"occurrence": at.to_string(), "point": click,
        "geometry": {"body": body, "face": format!("{solid}:top")}});
    let answer = command(&mut r.doc, fields).unwrap();
    all_ok(&r.doc);
    let record = r.record();
    assert_eq!(record["center"], "circle", "{record}");
    // Its two distances are square to each other, whichever way they run.
    let run = |key: &str| record["place"][key].as_f64().unwrap_or(0.0);
    assert!(
        (run("offset1").hypot(run("offset2")) - 9f64.hypot(5.0)).abs() < EPS,
        "{record}"
    );
    for h in uids(&answer["holes"]) {
        assert_eq!(r.doc.feature(h).unwrap().component, disc);
    }
}

#[test]
fn the_preview_names_the_place_and_moves_nothing() {
    let r = rig(5.5);
    let preview = r.preview(40.0, 30.0, json!({}));
    let place = &preview["on_face"];
    assert_eq!(place["measured_from"], "edges", "{preview}");
    assert!(close(&place["distances"][0], 30.0), "{preview}");
    assert!(close(&place["distances"][1], 40.0), "{preview}");
    assert!(close(&place["at"][0], 40.0), "{preview}");
    // The distances grow into the face from the edges at y = 0 and x = 0.
    assert!(close(&place["ways"][0][1], 1.0), "{preview}");
    assert!(close(&place["ways"][1][0], 1.0), "{preview}");
    assert!(preview["side"].is_null(), "{preview}");
    assert!(preview["blocked"].is_null(), "{preview}");
    assert_eq!(preview["target"], json!(r.plate), "{preview}");
    assert_eq!(preview["holes_in_assembly"], false, "{preview}");
    assert_eq!(preview["holes"].as_array().map(Vec::len), Some(4));
    assert!(
        r.doc
            .assembly()
            .component(r.bracket)
            .unwrap()
            .build
            .is_none()
    );
}

#[test]
fn a_body_of_the_assembly_itself_and_first_wall_through_a_solid() {
    let mut r = rig(5.5);
    // A block of the root's own, 60 x 60 x 25 at x = 300.
    let block = r
        .doc
        .add_feature(
            &def(json!({"type": "box", "plane": "xy", "corner": [300, 0],
                        "length": 60, "width": 60, "height": 25, "operation": "new_body"})),
            None,
        )
        .unwrap()
        .uid;
    let answer = command(
        &mut r.doc,
        json!({"cmd": "build_mount", "component": r.bracket.to_string(),
               "at": {"occurrence": "", "point": [330, 30, 25],
                      "geometry": {"body": BodyUid::new(block, 0), "face": format!("{block}:top")}},
               "hole": {"kind": "drill", "depth": "first_wall"}}),
    )
    .unwrap();
    all_ok(&r.doc);
    for h in uids(&answer["holes"]) {
        assert_eq!(r.doc.feature(h).unwrap().component, ComponentUid::ROOT);
        let d = feature_def(&r.doc, h);
        assert!(close(&number(&r.doc, &d["extent"]["depth"]), 25.0), "{d}");
        // The assembly's own body has one owner: it is no assembly cut.
        assert!(d["cut_scope"].is_null(), "{d}");
    }
}

/// A definition's value as a number.
fn number(doc: &Document<MockKernel>, value: &Value) -> Value {
    match value {
        Value::String(name) => {
            let id = doc.parameters().find(name).unwrap();
            json!(doc.parameters().value(id).unwrap())
        }
        other => other.clone(),
    }
}

// Whose the holes are.

/// The occurrences `build_operations` gives with each of `holes`, those of
/// the one mount there is.
fn holes_shown(doc: &Document<MockKernel>, holes: &[FeatureUid]) -> Vec<Value> {
    let answer = query(doc, json!({"query": "build_operations"}));
    let features = answer["operations"][0]["features"].as_array().unwrap();
    holes
        .iter()
        .map(|hole| {
            let made = features.iter().find(|f| f["uid"] == json!(hole));
            made.unwrap_or_else(|| panic!("{hole}: {answer}"))["occurrences"].clone()
        })
        .collect()
}

#[test]
fn a_plate_placed_twice_gets_the_holes_where_it_was_clicked_or_everywhere() {
    let mut r = rig(5.5);
    let second = r.place_again();
    let preview = r.preview(40.0, 30.0, json!({}));
    assert_eq!(preview["holes_in"], "occurrence", "{preview}");
    let answer = r.mount(40.0, 30.0, json!({}));
    assert!(answer["plane"].is_string(), "{answer}");
    let cuts = uids(&answer["holes"]);
    for h in &cuts {
        assert_eq!(r.doc.feature(*h).unwrap().component, ComponentUid::ROOT);
        assert_eq!(feature_def(&r.doc, *h)["cut_scope"]["follows"], true);
    }
    let machined = r.doc.machined_occurrences();
    assert_eq!(machined.at(&[r.at]).map(|m| m.cuts.len()), Some(4));
    assert!(machined.at(&[second]).is_none(), "the other is whole");
    assert_eq!(r.record()["holes_in"], "occurrence");
    // Deleting the mount shows them there (mitcad#7941).
    let here = json!([r.at.to_string()]);
    assert_eq!(holes_shown(&r.doc, &cuts), vec![here; 4]);
    // The choice changed by an edit moves them in the same step.
    let all = r.edit(json!({"holes_in": "all"})).unwrap();
    all_ok(&r.doc);
    assert_eq!(r.record()["holes_in"], "all");
    assert!(all["plane"].is_null(), "{all}");
    assert!(r.doc.machined_occurrences().is_empty());
    for h in uids(&all["holes"]) {
        assert_eq!(r.doc.feature(h).unwrap().component, r.plate);
    }
    let both = json!([r.at.to_string(), second.to_string()]);
    assert_eq!(holes_shown(&r.doc, &uids(&all["holes"])), vec![both; 4]);
    for h in &cuts {
        assert!(r.doc.feature(*h).is_none(), "{h} is still there");
    }
    // An edit of something else keeps it, and one undo goes back.
    r.edit(json!({"hole": {"kind": "drill", "depth": "distance", "distance": 6}}))
        .unwrap();
    all_ok(&r.doc);
    assert_eq!(r.record()["holes_in"], "all");
    command(&mut r.doc, json!({"cmd": "undo"})).unwrap();
    command(&mut r.doc, json!({"cmd": "undo"})).unwrap();
    assert_eq!(
        r.doc
            .machined_occurrences()
            .at(&[r.at])
            .map(|m| m.cuts.len()),
        Some(4)
    );
}

#[test]
fn a_plate_whose_policy_reads_no_others_gets_the_holes_in_the_assembly() {
    let mut r = rig(5.5);
    command(
        &mut r.doc,
        json!({"cmd": "set_policy", "component": r.plate.to_string(),
               "policy": {"reference_others": false}}),
    )
    .unwrap();
    let preview = r.preview(40.0, 30.0, json!({}));
    assert_eq!(preview["holes_in_assembly"], true, "{preview}");
    assert!(preview["holes_in"].is_null(), "{preview}");
    assert!(
        preview["holes_note"].as_str().unwrap().contains("policy"),
        "{preview}"
    );
    let answer = r.mount(40.0, 30.0, json!({}));
    assert!(answer["plane"].is_string(), "{answer}");
    let holes = uids(&answer["holes"]);
    assert_eq!(holes.len(), 4, "{answer}");
    for h in holes {
        assert_eq!(r.doc.feature(h).unwrap().component, ComponentUid::ROOT);
        assert_eq!(feature_def(&r.doc, h)["cut_scope"]["follows"], true);
    }
    // Placed once and not linked, the plate's own body is what they cut.
    assert!(r.doc.machined_occurrences().is_empty());
}

/// Holes in the assembly follow the bracket (an edit of its mount).
#[test]
fn holes_in_the_assembly_follow_the_component_moved_on_the_face() {
    let mut r = rig(5.5);
    r.place_again();
    let answer = r.mount(40.0, 30.0, json!({}));
    let mut place = r.record()["place"].clone();
    place["offset2"] = json!(70);
    let edited = r.edit(json!({"place": place})).unwrap();
    all_ok(&r.doc);
    assert_eq!(edited["holes"], answer["holes"], "the same holes");
    assert_eq!(edited["plane"], answer["plane"]);
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(70.0, 30.0, 0.0)
    ));
    // The tool goes where they are now.
    let last = last_hole(&r.doc);
    assert!(last.contains("58") || last.contains("82"), "{last}");
    assert_eq!(
        r.doc
            .machined_occurrences()
            .at(&[r.at])
            .map(|m| m.cuts.len()),
        Some(4)
    );
}

/// The last hole tool the kernel made.
fn last_hole(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rfind(|s| s.starts_with("hole "))
        .cloned()
        .unwrap()
}

/// Holes in the assembly follow the plate (its own joint driven): they stay
/// where they are on it.
#[test]
fn holes_in_the_assembly_follow_the_target_moved_by_its_joint() {
    let mut r = rig(5.5);
    r.place_again();
    command(
        &mut r.doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Plate:1", "geometry": {"point": [0.0, 0.0, 0.0]}},
               "b": {"geometry": {"point": [0.0, 0.0, 0.0]}}, "position": {"tx": 0}}),
    )
    .unwrap();
    all_ok(&r.doc);
    // The bracket's middle at (40, 30) on the plate, wherever that is.
    let at = r.at;
    let spots = |doc: &Document<MockKernel>| -> Vec<[f64; 3]> {
        let placed = doc.placement(at).unwrap();
        Rig::spots(40.0, 30.0, 0.0)
            .into_iter()
            .map(|p| placed.apply_point(p))
            .collect()
    };
    let placed = r.doc.placement(r.at).unwrap();
    let mut fields = r.fields(0.0, 0.0, json!({}));
    fields["at"]["point"] = json!(placed.apply_point([40.0, 30.0, 10.0]));
    let answer = command(&mut r.doc, fields).unwrap();
    all_ok(&r.doc);
    let before = spots(&r.doc);
    assert!(at_spots(&r.doc, &answer["points"], &before));
    command(
        &mut r.doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "values": {"tx": 25}}),
    )
    .unwrap();
    all_ok(&r.doc);
    let after = spots(&r.doc);
    assert!((after[0][0] - before[0][0]).abs() > 1.0, "the plate moved");
    // The bracket and its holes went along: the same place on the plate.
    assert!(at_spots(&r.doc, &answer["points"], &after));
    assert_eq!(
        r.doc
            .machined_occurrences()
            .at(&[r.at])
            .map(|m| m.cuts.len()),
        Some(4)
    );
}

/// The top of a linked block as the mock reads it back (its bounds are 0 to
/// 10 each way): a plane at z = 10 with an edge along x and one along y.
fn linked_top(doc: &Document<MockKernel>, linked: ComponentUid) -> (BodyUid, FaceName) {
    let body = doc.component_bodies(linked)[0];
    let faces = doc.body_shape(body).unwrap().faces.clone();
    let top = faces[1].clone();
    let kernel = doc.kernel();
    kernel.measures_selections.set(true);
    let plane = Plane {
        origin: [5.0, 5.0, 10.0],
        normal: [0.0, 0.0, 1.0],
    };
    kernel
        .side_planes
        .borrow_mut()
        .insert(top.to_string(), plane);
    kernel.surfaces.borrow_mut().insert(
        top.to_string(),
        SurfaceGeometry::Plane {
            origin: plane.origin,
            normal: plane.normal,
        },
    );
    let corners = [
        [0.0, 0.0, 10.0],
        [10.0, 0.0, 10.0],
        [10.0, 10.0, 10.0],
        [0.0, 10.0, 10.0],
    ];
    kernel.face_outlines.borrow_mut().insert(
        top.to_string(),
        (0..4)
            .map(|k| Curve3::Line {
                start: corners[k],
                end: corners[(k + 1) % 4],
            })
            .collect(),
    );
    for (other, end) in [(&faces[0], corners[1]), (&faces[2], corners[3])] {
        for (a, b) in [(&top, other), (other, &top)] {
            kernel.edge_curves.borrow_mut().insert(
                EdgeName::new(a.clone(), b.clone()).to_string(),
                CurveGeometry::Line {
                    start: corners[0],
                    end,
                },
            );
        }
    }
    (body, top)
}

#[test]
fn a_linked_plate_is_machined_in_the_assembly_and_its_file_stays() {
    let dir = mitcad_model::testing::unique_temp_path("6892-linked");
    let project = dir.join("project");
    mitcad_model::Project::init(&project).unwrap();
    let path = project.join("block.mitcad");
    let mut part = Document::new(MockKernel::default());
    part.add_feature(
        &def(json!({"type": "box", "plane": "xy", "corner": [0, 0],
                    "length": 10, "width": 10, "height": 10, "operation": "new_body"})),
        None,
    )
    .unwrap();
    part.save_file(&path, FileFormat::Project).unwrap();
    let before = std::fs::read(&path).unwrap();

    let mut doc = design();
    flat_sides(doc.kernel());
    let options = InsertOptions {
        base: Some(project.clone()),
        ..InsertOptions::default()
    };
    let (linked, at) = doc
        .insert_component(path.to_str().unwrap(), &options)
        .unwrap();
    let made = bracket(&mut doc, "Clip", 2.0, 1.1);
    let (body, top) = linked_top(&doc, linked);
    let fields = json!({
        "component": made.to_string(),
        "at": {"occurrence": at.to_string(), "geometry": {"body": body, "face": top},
               "point": [4.0, 5.0, 10.0]},
        "hole": {"kind": "drill", "depth": "through"},
    });
    let mut preview = fields.clone();
    preview["query"] = json!("build_mount_preview");
    let preview = query(&doc, preview);
    assert_eq!(
        preview["holes_note"], "Machined in this assembly; its own design stays as it is.",
        "{preview}"
    );
    assert!(preview["holes_in"].is_null(), "no choice: {preview}");
    let mut mount = fields;
    mount["cmd"] = json!("build_mount");
    let answer = command(&mut doc, mount).unwrap();
    all_ok(&doc);
    for h in uids(&answer["holes"]) {
        assert_eq!(doc.feature(h).unwrap().component, ComponentUid::ROOT);
    }
    assert_eq!(
        doc.machined_occurrences()
            .at(&[at])
            .map(|m| (m.component, m.cuts.len())),
        Some((linked, 4))
    );
    let holder = project.join("holder.mitcad");
    doc.save_file(&holder, FileFormat::Project).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before, "the linked file");
    let _ = std::fs::remove_dir_all(&dir);
}

// Holes that are there.

/// The spots of the bracket's four holes with its middle at (`x`, `y`).
fn square(x: f64, y: f64) -> [[f64; 2]; 4] {
    [
        [x - 12.0, y - 12.0],
        [x + 12.0, y - 12.0],
        [x + 12.0, y + 12.0],
        [x - 12.0, y + 12.0],
    ]
}

#[test]
fn it_snaps_to_four_threaded_holes_cuts_nothing_and_gets_four_screws() {
    let mut r = rig(6.6);
    r.drill(&square(50.0, 40.0), 5.0, Some("M6"));
    let mut more = json!({
        "hole": {"depth": "through"},
        "hardware": {"screw_part": {"library": "test-fasteners", "url": URL, "rev": "v1.0.0",
                                    "component": "screw6-seat"},
                     "washer": false},
    });
    let mut fields = r.fields(51.0, 41.0, more.clone());
    fields["at"]["snap"] = json!(4.0);
    more["at"] = fields["at"].clone();
    let preview = r.preview(51.0, 41.0, more);
    assert_eq!(preview["on_face"]["measured_from"], "existing", "{preview}");
    assert!(
        !preview["on_face"]["matches"].as_array().unwrap().is_empty(),
        "{preview}"
    );
    for hole in preview["holes"].as_array().unwrap() {
        assert_eq!(hole["existing"]["size"], "M6", "{preview}");
        // Named by its size alone, without the coarse pitch.
        assert_eq!(hole["existing"]["thread"], "M6", "{preview}");
    }
    let answer = command(&mut r.doc, fields).unwrap();
    all_ok(&r.doc);
    assert!(
        uids(&answer["holes"]).is_empty(),
        "nothing is cut: {answer}"
    );
    assert_eq!(
        answer["hardware"].as_array().map(Vec::len),
        Some(4),
        "{answer}"
    );
    let record = r.record();
    assert_eq!(
        record["existing"].as_array().map(Vec::len),
        Some(4),
        "{record}"
    );
    assert!(r.bracket_at([50.0, 40.0, 10.0]));
}

#[test]
fn two_of_four_holes_there_leaves_two_to_drill() {
    let mut r = rig(5.5);
    let four = square(50.0, 40.0);
    r.drill(&four[..2], 5.5, None);
    // Clicked where two of its holes come over the ones that are there.
    let answer = r.mount(50.0, 40.0, json!({"hole": {"depth": "through"}}));
    assert_eq!(uids(&answer["holes"]).len(), 2, "{answer}");
    let preview = {
        let mut fields = json!({"query": "build_mount_preview"});
        for (k, v) in r.record().as_object().unwrap() {
            fields[k] = v.clone();
        }
        fields["component"] = json!(r.bracket.to_string());
        query(&r.doc, fields)
    };
    let there = preview["holes"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|h| h["existing"].is_object())
        .count();
    assert_eq!(there, 2, "{preview}");
}

/// A profile's side is read where the mount's holes come (mitcad#7757): a
/// hole there is found with its thread, and where there is none the walls
/// of the others are not read.
#[test]
fn holes_on_a_plane_are_read_only_where_they_are_asked_for() {
    let mut r = rig(6.6);
    r.drill(&square(50.0, 40.0), 5.0, Some("M6"));
    let read = |spots: &[[f64; 3]]| {
        let top = ([0.0, 0.0, 10.0], [0.0, 0.0, 1.0]);
        r.doc.holes_on_plane(r.plate, &[r.at], top, spots, None)
    };
    let walls = || {
        let reads = r.doc.kernel().face_reads.lock().unwrap();
        reads.get("face_geometries").copied().unwrap_or(0)
    };
    let there = read(&[[38.0, 28.0, 10.0], [90.0, 40.0, 10.0]]);
    assert_eq!(there.len(), 1, "{there:?}");
    assert!((there[0].centre[0] - 38.0).abs() < EPS && (there[0].centre[1] - 28.0).abs() < EPS);
    let thread = there[0].thread.as_ref().unwrap();
    assert_eq!(thread.size.as_deref(), Some("M6"), "{thread:?}");
    let before = walls();
    assert!(before > 0, "the hole's walls were read");
    assert!(read(&[[90.0, 40.0, 10.0]]).is_empty());
    assert_eq!(walls(), before);
}

// What does not fit.

#[test]
fn a_hole_past_the_edge_or_over_an_opening_refuses_the_mount() {
    let mut r = rig(5.5);
    // Its near holes 2 mm past the edge at y = 0.
    let preview = r.preview(50.0, 10.0, json!({}));
    assert!(
        preview["blocked"]["message"]
            .as_str()
            .unwrap()
            .contains("past the edge of the face"),
        "{preview}"
    );
    assert_eq!(
        preview["blocked"]["holes"].as_array().map(Vec::len),
        Some(2),
        "{preview}"
    );
    let count = r.doc.state().features.len();
    let fields = r.fields(50.0, 10.0, json!({}));
    let error = command(&mut r.doc, fields).unwrap_err();
    assert!(error.contains("past the edge of the face"), "{error}");
    assert_eq!(r.doc.state().features.len(), count, "nothing changed");
    // Over a pocket 4 deep where one hole comes.
    r.doc
        .kernel()
        .openings
        .borrow_mut()
        .push(([60.0, 45.0], [70.0, 60.0], Some(6.0)));
    let preview = r.preview(50.0, 40.0, json!({}));
    assert_eq!(
        preview["blocked"]["holes"].as_array().map(Vec::len),
        Some(1),
        "{preview}"
    );
    // Without holes it is a warning only.
    let answer = r.mount(50.0, 10.0, json!({"hole": {"kind": "none"}}));
    assert!(
        texts(&answer["warnings"])
            .iter()
            .any(|w| w.contains("no hole is made there")),
        "{answer}"
    );
    assert!(uids(&answer["holes"]).is_empty(), "{answer}");
}

#[test]
fn a_hole_that_breaks_the_edge_is_a_warning_and_reaching_over_it_is_nothing() {
    let mut r = rig(5.5);
    // The holes' axes 1 mm inside the edge; the bracket 7 mm over it.
    let preview = r.preview(50.0, 13.0, json!({}));
    assert!(preview["blocked"].is_null(), "{preview}");
    assert!(
        texts(&preview["warnings"])
            .iter()
            .any(|w| w.contains("breaks through the edge")),
        "{preview}"
    );
    // 4 mm inside, the bracket still 4 mm over the edge: no message.
    let answer = r.mount(50.0, 16.0, json!({}));
    assert!(texts(&answer["warnings"]).is_empty(), "{answer}");
}

#[test]
fn what_is_no_flat_face_of_another_solid_is_refused_in_words() {
    let mut r = rig(5.5);
    let own = {
        let body = r.doc.component_bodies(r.bracket)[0];
        let at = r
            .doc
            .assembly()
            .occurrences_of(r.bracket)
            .next()
            .unwrap()
            .uid;
        json!({"occurrence": at.to_string(), "point": [0, 0, 4],
               "geometry": {"body": body, "face": format!("{}:top", body.feature)}})
    };
    let fields = r.fields(0.0, 0.0, json!({"at": own}));
    let error = command(&mut r.doc, fields).unwrap_err();
    assert!(error.contains("not mounted on itself"), "{error}");
    // A component that holds the one mounted.
    command(
        &mut r.doc,
        json!({"cmd": "create_component", "name": "Holder"}),
    )
    .unwrap();
    let holder = r.doc.active_component();
    let box_at = plate_box(&mut r.doc);
    bracket(&mut r.doc, "Inner", 12.0, 5.5);
    r.doc.activate_component(ComponentUid::ROOT).unwrap();
    let at = r.doc.assembly().occurrences_of(holder).next().unwrap().uid;
    let mut fields = r.fields(40.0, 30.0, json!({"component": "Inner"}));
    fields["at"]["occurrence"] = json!(at.to_string());
    fields["at"]["geometry"] =
        json!({"body": BodyUid::new(box_at, 0), "face": format!("{box_at}:top")});
    let count = r.doc.state().features.len();
    let error = command(&mut r.doc, fields).unwrap_err();
    assert!(error.contains("holds the one being mounted"), "{error}");
    // A round face.
    let face = format!("{}:side1", r.solid);
    r.doc.kernel().surfaces.borrow_mut().insert(
        face,
        SurfaceGeometry::Cylinder {
            origin: [120.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 5.0,
        },
    );
    let mut fields = r.fields(120.0, 0.0, json!({}));
    fields["at"]["geometry"] = r.face("side1");
    let error = command(&mut r.doc, fields).unwrap_err();
    assert!(error.contains("not flat"), "{error}");
    let fields = r.fields(40.0, 30.0, json!({"hole": {"kind": "slot_nut"}}));
    let error = command(&mut r.doc, fields).unwrap_err();
    assert!(error.contains("slot of a Build profile"), "{error}");
    assert_eq!(r.doc.state().features.len(), count, "nothing changed");
}

// Copies.

#[test]
fn count_goes_along_the_first_reference_and_names_the_copy_that_does_not_fit() {
    let mut r = rig(5.5);
    r.set_length(300.0);
    let fields = r.fields(40.0, 30.0, json!({"repeat": {"count": 6, "distance": 50}}));
    let count = r.doc.state().features.len();
    let error = command(&mut r.doc, fields).unwrap_err();
    assert!(error.contains("copy 6 does not fit"), "{error}");
    assert_eq!(r.doc.state().features.len(), count, "nothing changed");
    let answer = r.mount(40.0, 30.0, json!({"repeat": {"count": 3, "distance": 50}}));
    let copies = texts(&answer["copies"]);
    assert_eq!(copies.len(), 3, "{answer}");
    for (k, copy) in copies.iter().enumerate() {
        assert!(
            at_spots(
                &r.doc,
                &points_of(&r.doc, copy.parse().unwrap()),
                &Rig::spots(40.0 + 50.0 * k as f64, 30.0, 0.0)
            ),
            "copy {}",
            k + 1
        );
    }
}

/// The points a mount added.
fn points_of(doc: &Document<MockKernel>, component: ComponentUid) -> Value {
    let record = doc
        .assembly()
        .component(component)
        .and_then(|c| c.build.clone())
        .unwrap();
    record
        .adds
        .iter()
        .filter_map(|item| match item {
            mitcad_model_build::BuildItem::Feature(f)
                if feature_def(doc, *f)["type"] == "construction_point" =>
            {
                Some(json!(f))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn a_patterns_copy_lands_on_the_same_face_or_is_refused() {
    let mut r = rig(5.5);
    r.mount(40.0, 30.0, json!({}));
    let at = r.bracket_occurrence();
    let pattern = |axis: &str, distance: f64| {
        json!({"pattern": {"type": "rectangular_pattern",
            "objects": {"type": "components", "occurrences": [at.to_string()]},
            "direction1": {"axis": axis, "quantity": 2, "distance": distance},
            "distance_type": "spacing"}})
    };
    let error = r.edit(pattern("z", 30.0)).unwrap_err();
    assert!(error.contains("lands on no flat face"), "{error}");
    let answer = r.edit(pattern("y", 25.0)).unwrap();
    all_ok(&r.doc);
    let copies = texts(&answer["copies"]);
    assert_eq!(copies.len(), 2, "{answer}");
    assert!(at_spots(
        &r.doc,
        &points_of(&r.doc, copies[1].parse().unwrap()),
        &Rig::spots(40.0, 55.0, 0.0)
    ));
}

// What else there is.

#[test]
fn replace_undo_and_delete_treat_it_as_a_mount_on_a_profile() {
    let mut r = rig(5.5);
    let answer = r.mount(40.0, 30.0, json!({}));
    let wider = bracket(&mut r.doc, "Wider", 12.0, 6.6);
    let at = r.bracket_occurrence();
    command(
        &mut r.doc,
        json!({"cmd": "replace_component", "occurrence": at.to_string(),
               "with": wider.to_string(), "all": true}),
    )
    .unwrap();
    all_ok(&r.doc);
    for h in uids(&answer["holes"]) {
        let d = feature_def(&r.doc, h);
        assert!(close(&number(&r.doc, &d["diameter"]), 6.6), "{d}");
    }
    assert!(at_spots(
        &r.doc,
        &answer["points"],
        &Rig::spots(40.0, 30.0, 0.0)
    ));
    command(
        &mut r.doc,
        json!({"cmd": "build_remove", "component": wider.to_string()}),
    )
    .unwrap();
    all_ok(&r.doc);
    for h in uids(&answer["holes"]) {
        assert!(r.doc.feature(h).is_none(), "{h} stays");
    }
    assert!(r.doc.assembly().exists(r.plate));
}

/// A component Unit in `doc` that holds a plate placed twice and a clip
/// mounted on the first, its middle at (40, 30): the clip's holes are the
/// unit's cuts. The unit and the plate's first occurrence.
fn unit(doc: &mut Document<MockKernel>) -> (ComponentUid, OccurrenceUid) {
    command(doc, json!({"cmd": "create_component", "name": "Unit"})).unwrap();
    let unit = doc.active_component();
    let (_, at) = doc
        .create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    let solid = plate_box(doc);
    doc.activate_component(unit).unwrap();
    doc.copy_occurrence(at, Some(Transform::translation([0.0, 200.0, 0.0])))
        .unwrap();
    let clip = bracket(doc, "Clip", 12.0, 5.5);
    let answer = command(
        doc,
        json!({"cmd": "build_mount", "component": clip.to_string(),
               "at": {"occurrence": at.to_string(), "point": [40, 30, 10],
                      "geometry": {"body": BodyUid::new(solid, 0), "face": format!("{solid}:top")}},
               "hole": {"kind": "drill", "depth": "through"}}),
    )
    .unwrap();
    all_ok(doc);
    assert!(answer["plane"].is_string(), "{answer}");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    (unit, at)
}

#[test]
fn save_component_as_design_keeps_a_mount_on_a_face_with_its_holes() {
    let mut r = rig(5.5);
    unit(&mut r.doc);
    let dir = mitcad_model::testing::unique_temp_path("6892-save");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("Unit.mitcad");
    command(
        &mut r.doc,
        json!({"cmd": "save_component_as_design", "component": "Unit",
               "path": path, "base": dir, "replace": false}),
    )
    .unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let kernel = MockKernel::default();
    flat_sides(&kernel);
    let mut saved = Document::from_json_at(&text, &path, kernel).unwrap();
    saved.recompute();
    all_ok(&saved);
    let clips: Vec<_> = saved
        .assembly()
        .components
        .iter()
        .filter(|c| c.build.as_ref().is_some_and(|b| b.mount.is_some()))
        .collect();
    assert_eq!(clips.len(), 1);
    let holes = saved
        .state()
        .features
        .iter()
        .filter(|e| feature_def(&saved, e.uid)["cut_scope"]["follows"] == true)
        .count();
    assert_eq!(holes, 4, "the unit's cuts came along");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_mount_saved_on_a_profiles_side_opens_and_edits_as_before() {
    let mut doc = design();
    flat_sides(doc.kernel());
    let profile = first(&mut doc, "p40", [0.0, 0.0, 0.0], 1000.0);
    let made = bracket(&mut doc, "Bracket", 12.0, 5.5);
    let answer = command(
        &mut doc,
        json!({"cmd": "build_mount", "component": made.to_string(),
               "at": {"occurrence": profile["occurrence"], "point": [20.0, 0.0, 500.0],
                      "offset": 100.0, "from": "a"},
               "hole": {"kind": "drill", "depth": "through"}}),
    )
    .unwrap();
    all_ok(&doc);
    // The record's fields are the ones it always had.
    let record = doc
        .assembly()
        .component(made)
        .and_then(|c| c.build.clone())
        .unwrap();
    let mount = record.mount.clone().unwrap();
    let mut keys: Vec<&str> = mount
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    keys.sort_unstable();
    assert_eq!(keys, ["at", "hole", "side"], "{mount}");
    assert_eq!(record.adds.len(), 8);
    let joint = feature_def(&doc, record.joint.unwrap());
    assert_eq!(joint["kind"], "slider", "{joint}");
    assert!(joint["place"].is_null(), "{joint}");
    // Read again, it is written the same and is edited in place.
    let text = doc.to_json();
    let kernel = MockKernel::default();
    flat_sides(&kernel);
    let mut again = Document::from_json(&text, kernel).unwrap();
    again.recompute();
    assert_eq!(again.to_json(), text);
    let edited = command(
        &mut again,
        json!({"cmd": "build_mount_edit", "component": made.to_string(),
               "at": {"offset": 200.0, "from": "a"}}),
    )
    .unwrap();
    assert_eq!(edited["holes"], answer["holes"], "{edited}");
}
