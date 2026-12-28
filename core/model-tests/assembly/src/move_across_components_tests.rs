// SPDX-License-Identifier: MIT
//! Move/Copy's Point to Point across components (mitcad#3409, GitHub
//! #1144): a plate placed as a component of its own moved against a body
//! of another component, as its occurrence (also with the plate in another
//! branch of the assembly than the active component) and as a body of its
//! own component, with the mock kernel. The UI side of the same case:
//! `tools/ui-move-imported-p2p-test.sh`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
}

/// The corner of each box whose vertex the mock kernel knows, in its
/// component's coordinates.
const CORNER: [f64; 3] = [10.0, 0.0, 10.0];

/// A 10 x 10 x 10 box at the origin of the active component, with the
/// vertex at its corner (10, 0, 10) set in the mock kernel: the box's body
/// and the vertex's name.
fn box_with_vertex(doc: &mut Document<MockKernel>) -> (BodyUid, String) {
    let uid = doc
        .add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                        "width": 10, "height": 10, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    let vertex = format!("V{{{uid}:side0|{uid}:side1|{uid}:top}}")
        .parse::<mitcad_model::topo::VertexName>()
        .unwrap()
        .to_string();
    doc.kernel()
        .vertex_points
        .borrow_mut()
        .insert(vertex.clone(), CORNER);
    (BodyUid::new(uid, 0), vertex)
}

fn assert_ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid).unwrap();
    assert!(matches!(status, FeatureStatus::Ok), "{status:?}");
}

/// Where the occurrence path shows a box's known corner, in the design.
fn seen(doc: &Document<MockKernel>, path: &[OccurrenceUid]) -> [f64; 3] {
    doc.path_transform(path).apply_point(CORNER)
}

/// A body's box in its component's coordinates.
fn bounds(doc: &Document<MockKernel>, body: BodyUid) -> ([f64; 3], [f64; 3]) {
    let b = doc.body_shape(body).unwrap().bounds.unwrap();
    (b.min, b.max)
}

fn assert_bounds(doc: &Document<MockKernel>, body: BodyUid, min: [f64; 3], max: [f64; 3]) {
    let (low, high) = bounds(doc, body);
    assert!(
        near(low, min) && near(high, max),
        "{body}: {low:?} .. {high:?}, expected {min:?} .. {max:?}"
    );
}

/// The reported design: Stand placed twice in the root (Stand:1 60 mm
/// along X, Stand:2 60 mm along Y, its corner at (70, 0, 10) and (10, 60,
/// 10)), Cradle in Base (a branch of its own), and the plate (a component
/// of its own, as an import makes it) in Bay, 40 mm along -Y (its corner at
/// (10, -40, 10)).
struct Design {
    doc: Document<MockKernel>,
    stand_body: BodyUid,
    stand_vertex: String,
    stand1: OccurrenceUid,
    stand2: OccurrenceUid,
    cradle: ComponentUid,
    bay: ComponentUid,
    bay_o: OccurrenceUid,
    plate_c: ComponentUid,
    plate: OccurrenceUid,
    plate_body: BodyUid,
    plate_vertex: String,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    let (_, stand1) = doc
        .create_component(Some("Stand"), shift(60.0, 0.0, 0.0), true)
        .unwrap();
    let (stand_body, stand_vertex) = box_with_vertex(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let stand2 = doc
        .copy_occurrence(stand1, Some(shift(0.0, 60.0, 0.0)))
        .unwrap();
    doc.create_component(Some("Base"), shift(60.0, -80.0, 0.0), true)
        .unwrap();
    let (cradle, _) = doc
        .create_component(Some("Cradle"), Transform::IDENTITY, true)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (bay, bay_o) = doc
        .create_component(Some("Bay"), shift(0.0, -40.0, 0.0), true)
        .unwrap();
    let (plate_c, plate) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let (plate_body, plate_vertex) = box_with_vertex(&mut doc);
    doc.activate_component(bay).unwrap();
    let design = Design {
        doc,
        stand_body,
        stand_vertex,
        stand1,
        stand2,
        cradle,
        bay,
        bay_o,
        plate_c,
        plate,
        plate_body,
        plate_vertex,
    };
    assert!(near(seen(&design.doc, &[stand1]), [70.0, 0.0, 10.0]));
    assert!(near(seen(&design.doc, &[stand2]), [10.0, 60.0, 10.0]));
    assert!(near(
        seen(&design.doc, &[bay_o, plate]),
        [10.0, -40.0, 10.0]
    ));
    design
}

/// Components: the plate's occurrence moved in Bay (its parent) from its
/// corner to the corner of the second Stand, as the application writes it
/// with Bay active and with Cradle, in another branch, active: the corner
/// meets the target, the target and the active component stay, the
/// definition keeps both picks' occurrences, and one undo puts the plate
/// back.
#[test]
fn a_plate_occurrence_meets_a_vertex_of_a_separately_placed_component() {
    for active_cradle in [false, true] {
        let mut d = design();
        if active_cradle {
            d.doc.activate_component(d.cradle).unwrap();
        }
        let active = d.doc.active_component();
        let depth = d.doc.undo_depth();
        let from_path = format!("{}/{}", d.bay_o, d.plate);
        let moved = d
            .doc
            .add_feature_to(
                &def(json!({"type": "move_occurrence", "occurrences": [d.plate],
                    "transform": {"type": "point_to_point",
                        "from": {"body": d.plate_body, "vertex": d.plate_vertex},
                        "from_occurrence": from_path,
                        "to": {"body": d.stand_body, "vertex": d.stand_vertex},
                        "to_occurrence": d.stand2.to_string()}})),
                None,
                Some(d.bay),
            )
            .unwrap();
        assert_ok(&d.doc, moved.uid);
        let plate_seen = seen(&d.doc, &[d.bay_o, d.plate]);
        assert!(near(plate_seen, [10.0, 60.0, 10.0]), "{plate_seen:?}");
        assert!(near(
            d.doc.placement(d.plate).unwrap().translation,
            [0.0, 100.0, 0.0]
        ));
        // The target stays, in both places, and the active component.
        assert!(near(seen(&d.doc, &[d.stand2]), [10.0, 60.0, 10.0]));
        assert!(near(seen(&d.doc, &[d.stand1]), [70.0, 0.0, 10.0]));
        assert!(near(
            d.doc.placement(d.bay_o).unwrap().translation,
            [0.0, -40.0, 0.0]
        ));
        assert_eq!(d.doc.active_component(), active);
        // Bay's feature, with both picks' occurrences as written, which an
        // edit loads back.
        let saved = query(&d.doc, json!({"query": "feature", "uid": moved.uid}));
        assert_eq!(saved["def"]["transform"]["from_occurrence"], from_path);
        assert_eq!(
            saved["def"]["transform"]["to_occurrence"],
            d.stand2.to_string()
        );
        let timeline = query(&d.doc, json!({"query": "timeline"}));
        let entry = timeline["features"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["type"] == "move_occurrence")
            .unwrap()
            .clone();
        assert_eq!(entry["component"], d.bay.to_string());
        // One undo step, which puts the plate back.
        assert_eq!(d.doc.undo_depth(), depth + 1);
        d.doc.undo();
        assert!(near(seen(&d.doc, &[d.bay_o, d.plate]), [10.0, -40.0, 10.0]));
        assert!(near(
            d.doc.placement(d.plate).unwrap().translation,
            [0.0, 0.0, 0.0]
        ));
    }
}

/// Bodies: with the plate's component active, its body moves within that
/// component from its corner to the corner of Stand:1; the plate's
/// placement and the target stay, and one undo puts the body back.
#[test]
fn a_plate_body_moves_in_its_component_onto_a_vertex_of_another_component() {
    let mut d = design();
    d.doc.activate_component(d.plate_c).unwrap();
    let depth = d.doc.undo_depth();
    let moved = d
        .doc
        .add_feature(
            &def(json!({"type": "move", "bodies": [d.plate_body],
                "transform": {"type": "point_to_point",
                    "from": {"body": d.plate_body, "vertex": d.plate_vertex},
                    "to": {"body": d.stand_body, "vertex": d.stand_vertex},
                    "to_occurrence": d.stand1.to_string()}})),
            None,
        )
        .unwrap();
    assert_ok(&d.doc, moved.uid);
    // (70, 0, 10) in the design is (70, 40, 10) in the plate's coordinates
    // (Bay 40 mm along -Y): the body moves (60, 40, 0) there.
    assert_bounds(&d.doc, d.plate_body, [60.0, 40.0, 0.0], [70.0, 50.0, 10.0]);
    assert!(near(
        d.doc.placement(d.plate).unwrap().translation,
        [0.0, 0.0, 0.0]
    ));
    assert_bounds(&d.doc, d.stand_body, [0.0; 3], [10.0; 3]);
    assert!(near(seen(&d.doc, &[d.stand1]), [70.0, 0.0, 10.0]));
    assert_eq!(d.doc.active_component(), d.plate_c);
    assert_eq!(d.doc.undo_depth(), depth + 1);
    d.doc.undo();
    assert_bounds(&d.doc, d.plate_body, [0.0; 3], [10.0; 3]);
}

/// The plate placed twice, the second copy turned a quarter about Z and
/// 100 mm along Y: its body moved with its corner picked on that copy
/// (`from_occurrence`, as the application writes a pick of the move's own
/// geometry through a copy other than the one it is drawn at) puts the
/// corner where that copy shows it on the target; written without the path
/// (a pick at the first copy), the first copy's corner meets the target.
#[test]
fn a_body_of_a_component_placed_twice_meets_the_target_at_the_picked_copy() {
    let quarter = Transform::rotation(
        [0.0, 0.0, 0.0],
        [0.0, 0.0, 1.0],
        std::f64::consts::FRAC_PI_2,
    )
    .unwrap();
    for through_copy in [true, false] {
        let mut d = design();
        d.doc.activate_component(ComponentUid::ROOT).unwrap();
        let copy = d
            .doc
            .copy_occurrence(d.plate, Some(shift(0.0, 100.0, 0.0).after(&quarter)))
            .unwrap();
        // The copy shows the corner at (0, 110, 10).
        assert!(near(seen(&d.doc, &[copy]), [0.0, 110.0, 10.0]));
        d.doc.activate_component(d.plate_c).unwrap();
        let mut transform = json!({"type": "point_to_point",
            "from": {"body": d.plate_body, "vertex": d.plate_vertex},
            "to": {"body": d.stand_body, "vertex": d.stand_vertex},
            "to_occurrence": d.stand1.to_string()});
        if through_copy {
            transform["from_occurrence"] = json!(copy.to_string());
        }
        let moved = d
            .doc
            .add_feature(
                &def(json!({"type": "move", "bodies": [d.plate_body], "transform": transform})),
                None,
            )
            .unwrap();
        assert_ok(&d.doc, moved.uid);
        let first = d.doc.path_transform(&[d.bay_o, d.plate]);
        let second = d.doc.path_transform(&[copy]);
        let (min, _) = bounds(&d.doc, d.plate_body);
        // The body's corner, moved in the plate's coordinates.
        let corner = [min[0] + 10.0, min[1], min[2] + 10.0];
        if through_copy {
            // The target (70, 0, 10) in the copy's coordinates is
            // (-100, -70, 10): the body moves (-110, -70, 0).
            let at = second.apply_point(corner);
            assert!(near(at, [70.0, 0.0, 10.0]), "{at:?}");
            assert!(near(min, [-110.0, -70.0, 0.0]), "{min:?}");
        } else {
            // Through the first copy, in Bay: (60, 40, 0) as above.
            let at = first.apply_point(corner);
            assert!(near(at, [70.0, 0.0, 10.0]), "{at:?}");
            assert!(near(min, [60.0, 40.0, 0.0]), "{min:?}");
        }
        assert!(near(seen(&d.doc, &[d.stand1]), [70.0, 0.0, 10.0]));
    }
}

// --- Point to Point from an edge's middle, onto a face's middle, and
// from the middle of what moves (mitcad#5474, GitHub #1752)

/// A box of the active component at the origin, `size` (x, y, z): its
/// body.
fn sized_box(doc: &mut Document<MockKernel>, size: [f64; 3]) -> BodyUid {
    let uid = doc
        .add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": size[0],
                        "width": size[1], "height": size[2], "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// The reporter's pedestal: Base (a 200 x 200 x 20 box at the origin of
/// the root) and a hollow column of four 15 mm panels placed as
/// components of their own, away from the base: Side:1 and Side:2
/// (15 x 100 x 300) at x 500 and 585, Front:1 and Front:2 (70 x 15 x 300)
/// between them at y 300 and 385, all at z 40. The column is
/// 100 x 100 x 300 with its middle at (550, 350, 190). Also the design of
/// `move_middle_group_5642_tests`.
pub(crate) struct Pedestal {
    pub(crate) doc: Document<MockKernel>,
    pub(crate) base: OccurrenceUid,
    pub(crate) base_body: BodyUid,
    pub(crate) panels: [OccurrenceUid; 4],
}

pub(crate) fn pedestal() -> Pedestal {
    let mut doc = Document::new(MockKernel::default());
    // Boxes whose sides are planes and whose edges are lines.
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    let (_, base) = doc
        .create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    let base_body = sized_box(&mut doc, [200.0, 200.0, 20.0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, side1) = doc
        .create_component(Some("Side"), shift(500.0, 300.0, 40.0), true)
        .unwrap();
    sized_box(&mut doc, [15.0, 100.0, 300.0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let side2 = doc
        .copy_occurrence(side1, Some(shift(585.0, 300.0, 40.0)))
        .unwrap();
    let (_, front1) = doc
        .create_component(Some("Front"), shift(515.0, 300.0, 40.0), true)
        .unwrap();
    sized_box(&mut doc, [70.0, 15.0, 300.0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let front2 = doc
        .copy_occurrence(front1, Some(shift(515.0, 385.0, 40.0)))
        .unwrap();
    Pedestal {
        doc,
        base,
        base_body,
        panels: [side1, side2, front1, front2],
    }
}

/// Where each panel is placed now.
pub(crate) fn panel_places(p: &Pedestal) -> Vec<[f64; 3]> {
    p.panels
        .iter()
        .map(|o| p.doc.placement(*o).unwrap().translation)
        .collect()
}

/// The panels in a Rigid Group, one of them moved Point to Point with
/// Origin Middle onto the base's top face (its Face center, (100, 100,
/// 20)): the whole column moves, its middle (550, 350, 190) onto the face's
/// middle; with Along X only along X, so that the column centres over the
/// face in X and stays where it was in Y and Z. The definition has no
/// Origin Point, and the design saved and opened recomputes the same.
#[test]
fn a_rigid_group_of_panels_moves_from_its_middle_onto_a_face_center() {
    for along in ["all", "x"] {
        let mut p = pedestal();
        let before = panel_places(&p);
        let group = p
            .doc
            .add_feature(
                &def(json!({"type": "rigid_group", "occurrences": p.panels})),
                None,
            )
            .unwrap();
        assert_ok(&p.doc, group.uid);
        let mut transform = json!({"type": "point_to_point", "origin": "middle",
            "to": {"body": p.base_body, "face": format!("{}:top", p.base_body.feature)},
            "to_occurrence": p.base.to_string()});
        if along != "all" {
            transform["along"] = json!(along);
        }
        // One panel picked: the group takes the others along.
        let moved = p
            .doc
            .add_feature(
                &def(
                    json!({"type": "move_occurrence", "occurrences": [p.panels[0]],
                    "transform": transform}),
                ),
                None,
            )
            .unwrap();
        assert_ok(&p.doc, moved.uid);
        let by = if along == "all" {
            [-450.0, -250.0, -170.0]
        } else {
            [-450.0, 0.0, 0.0]
        };
        for (now, was) in panel_places(&p).iter().zip(&before) {
            let expected = std::array::from_fn(|k| was[k] + by[k]);
            assert!(
                near(*now, expected),
                "{along}: {now:?}, expected {expected:?}"
            );
        }
        // As written: the Origin, no Origin Point.
        let saved = query(&p.doc, json!({"query": "feature", "uid": moved.uid}));
        assert_eq!(saved["def"]["transform"]["origin"], "middle", "{saved}");
        assert!(saved["def"]["transform"].get("from").is_none(), "{saved}");
        // Saved and opened: the same.
        let kernel = MockKernel::default();
        kernel.box_faces.set(true);
        kernel.box_edges.set(true);
        let mut opened = Document::from_json(&p.doc.to_json(), kernel).unwrap();
        opened.recompute();
        assert_ok(&opened, moved.uid);
        for (o, now) in p.panels.iter().zip(panel_places(&p)) {
            let reopened = opened.placement(*o).unwrap().translation;
            assert!(near(reopened, now), "{along}: {reopened:?} != {now:?}");
        }
    }
}

/// Without the Rigid Group the middle is the moved panel's alone: Side:1's
/// middle (507.5, 350, 190) meets the face's middle, the other panels
/// stay.
#[test]
fn without_a_rigid_group_the_middle_is_the_moved_components_own() {
    let mut p = pedestal();
    let before = panel_places(&p);
    let moved = p
        .doc
        .add_feature(
            &def(
                json!({"type": "move_occurrence", "occurrences": [p.panels[0]],
                "transform": {"type": "point_to_point", "origin": "middle",
                    "to": {"body": p.base_body,
                           "face": format!("{}:top", p.base_body.feature)},
                    "to_occurrence": p.base.to_string()}}),
            ),
            None,
        )
        .unwrap();
    assert_ok(&p.doc, moved.uid);
    let now = panel_places(&p);
    assert!(
        near(now[0], [500.0 - 407.5, 300.0 - 250.0, 40.0 - 170.0]),
        "{:?}",
        now[0]
    );
    for (now, was) in now.iter().zip(&before).skip(1) {
        assert!(near(*now, *was), "{now:?} moved");
    }
}

/// Bodies: a plate's top front edge (its middle) moved onto the base's top
/// face (its middle), both in the root; then a Point to Point from the
/// middle of the plate (Origin Middle) onto the same face. An Origin Point
/// move is written as before, without `origin`.
#[test]
fn a_body_moves_from_an_edge_midpoint_and_from_its_middle_onto_a_face_center() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    let base = sized_box(&mut doc, [200.0, 200.0, 20.0]);
    let plate = sized_box(&mut doc, [40.0, 20.0, 10.0]);
    let face = json!({"body": base, "face": format!("{}:top", base.feature)});
    // The plate's edge between its front (y low) and its top: from
    // (0, 0, 10) to (40, 0, 10), its middle (20, 0, 10).
    let edge = json!({"body": plate,
        "edge": format!("E{{{0}:side0|{0}:top}}", plate.feature)});
    let moved = doc
        .add_feature(
            &def(json!({"type": "move", "bodies": [plate],
                "transform": {"type": "point_to_point", "from": edge, "to": face}})),
            None,
        )
        .unwrap();
    assert_ok(&doc, moved.uid);
    assert_bounds(&doc, plate, [80.0, 100.0, 10.0], [120.0, 120.0, 20.0]);
    let saved = query(&doc, json!({"query": "feature", "uid": moved.uid}));
    assert!(saved["def"]["transform"].get("origin").is_none(), "{saved}");
    // From the plate's middle, (100, 110, 15) now, onto the face's.
    let middle = doc
        .add_feature(
            &def(json!({"type": "move", "bodies": [plate],
                "transform": {"type": "point_to_point", "origin": "middle", "to": face}})),
            None,
        )
        .unwrap();
    assert_ok(&doc, middle.uid);
    assert_bounds(&doc, plate, [80.0, 90.0, 15.0], [120.0, 110.0, 25.0]);
}

/// Point to Position's Point takes a face's middle as well: the plate's
/// top face (20, 10, 10) to the position (0, 0, 0). An Origin Middle that
/// names an Origin Point too is refused.
#[test]
fn a_point_to_position_takes_a_face_center_and_middle_takes_no_origin_point() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    let plate = sized_box(&mut doc, [40.0, 20.0, 10.0]);
    let moved = doc
        .add_feature(
            &def(json!({"type": "move", "bodies": [plate],
                "transform": {"type": "point_to_position",
                    "point": {"body": plate, "face": format!("{}:top", plate.feature)},
                    "x": 0, "y": 0, "z": 0}})),
            None,
        )
        .unwrap();
    assert_ok(&doc, moved.uid);
    assert_bounds(&doc, plate, [-20.0, -10.0, -10.0], [20.0, 10.0, 0.0]);
    // An Origin Middle with an Origin Point too is refused.
    let both = doc.add_feature(
        &def(json!({"type": "move", "bodies": [plate],
            "transform": {"type": "point_to_point", "origin": "middle",
                "from": {"body": plate, "face": format!("{}:top", plate.feature)},
                "to": {"body": plate, "face": format!("{}:bottom", plate.feature)}}})),
        None,
    );
    let error = both.unwrap_err().to_string();
    assert!(error.contains("has no origin point"), "{error}");
}
