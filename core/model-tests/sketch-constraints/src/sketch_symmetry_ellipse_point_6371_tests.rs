// SPDX-License-Identifier: MIT
//! Symmetry of a line's two ends about a point of an ellipse (mitcad#6371,
//! GitHub mitcad/Mitcad#1898), through the JSON api with the mock kernel.
//! The layout of the report's picture: a vertical construction line from the
//! bottom of a circle down to the top of an arc, both ends fully
//! constrained, passing through a point of a large ellipse that is still
//! free. The point is the end of the ellipse's own major axis or a point
//! held on the ellipse, and the ellipse a whole one or an elliptical arc.
//! The point goes to the line's middle and the ellipse follows; the older
//! Coincident of the point on the line, which the Symmetry implies, goes in
//! its favour. It stays so through drags, undo, redo, a reopened design and
//! a changed dimension. A radius dimension that keeps the point off the
//! middle is named in the refusal.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::{FeatureError, user_text_leaks};
use mitcad_model::sketch::conflict;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

/// The circle's radius and where its centre is on the vertical through the
/// ellipse's centre (0, 0); the lower arc's radius about that centre; the
/// height of the ellipse's point, off the line's middle.
const CIRCLE: f64 = 6.6;
const CIRCLE_AT: f64 = 82.0;
const ARC: f64 = 66.1;
const TOP: f64 = 72.6;
/// The line's ends: the circle's bottom and the arc's top; and its middle.
const UPPER: [f64; 2] = [0.0, CIRCLE_AT - CIRCLE];
const LOWER: [f64; 2] = [0.0, ARC];
const MIDDLE: [f64; 2] = [0.0, (UPPER[1] + LOWER[1]) / 2.0];

/// Which point of which curve the Symmetry is about.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Center {
    /// The end of the major axis of an ellipse a little taller than wide, as
    /// in the picture: at the line's middle its major radius is the smaller.
    MajorEnd,
    /// The end of the major axis of such an elliptical arc.
    ArcMajorEnd,
    /// A point held on a wide ellipse, whose major axis is level.
    Held,
    /// A point held on a wide elliptical arc.
    HeldOnArc,
}

const CENTERS: [Center; 4] = [
    Center::MajorEnd,
    Center::ArcMajorEnd,
    Center::Held,
    Center::HeldOnArc,
];

impl Center {
    fn on_arc(self) -> bool {
        matches!(self, Center::ArcMajorEnd | Center::HeldOnArc)
    }

    fn held(self) -> bool {
        matches!(self, Center::Held | Center::HeldOnArc)
    }

    /// The point's id in [`design`].
    fn point(self) -> &'static str {
        if self.held() { "p14" } else { "p10" }
    }
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let e = entity(s, id);
    [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
}

fn constraint(s: &Value, id: &str) -> Option<Value> {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .cloned()
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= TOL
}

fn dof(s: &Value) -> i64 {
    s["dof"].as_i64().unwrap()
}

/// `sketch.add_constraint` of the line's ends about the point.
fn symmetry(center: Center) -> Value {
    json!({"cmd": "sketch.add_constraint", "sketch": "F1",
           "constraint": {"type": "symmetric", "a": "p4", "b": "p5", "axis": center.point()}})
}

/// Adds that Symmetry; its id.
fn add_symmetry(doc: &mut Document<MockKernel>, center: Center) -> String {
    let made = command(doc, symmetry(center));
    made["constraints"][0]
        .as_str()
        .unwrap_or_else(|| panic!("{center:?}: no constraint in {made}"))
        .to_owned()
}

fn drag(doc: &mut Document<MockKernel>, point: &str, to: [f64; 2]) {
    command(
        doc,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": point, "to": to}),
    );
}

/// The sketch solves, the ellipse's point is halfway between the line's
/// ends and still on the ellipse.
fn assert_holds(s: &Value, center: Center, what: &str) {
    assert_eq!(s["solved"], true, "{center:?}, {what}: {s}");
    let (a, b, p) = (at(s, "p4"), at(s, "p5"), at(s, center.point()));
    assert!(
        near([(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0], p),
        "{center:?}, {what}: {p:?} is not halfway between {a:?} and {b:?}: {s}"
    );
    if center.held() {
        // The wide ellipse's major axis is fixed, level, 90 mm long.
        let minor = entity(s, "c13")["minor_radius"].as_f64().unwrap();
        let on = (p[0] / 90.0).powi(2) + (p[1] / minor).powi(2);
        assert!(
            (on - 1.0).abs() <= TOL,
            "{center:?}, {what}: {p:?} is off the ellipse of minor radius {minor}: {s}"
        );
    }
}

/// The report's layout: the circle c3 about the fixed p2 with a radius
/// dimension; the fixed arc c9 about the origin p1; the construction line c6
/// from p4 on the circle (k1) to p5 on the arc (k2), vertical (k3), p4 plumb
/// with the circle's centre (k4), without which (`slides`) the line slides
/// sideways between the two curves; the ellipse or elliptical arc c13 about
/// p1 with the end p10 of its major axis, and for a held center the point
/// p14 on it (k6). The center is on the line (k5), above its middle. Returns
/// the design and the radius dimension's id.
fn design(center: Center, slides: bool) -> (Document<MockKernel>, String) {
    let polar = |r: f64, degrees: f64| {
        let t = degrees.to_radians();
        json!([r * t.cos(), r * t.sin()])
    };
    let mut entities = vec![
        json!({"id": "p1", "type": "point", "at": [0, 0], "fixed": true}),
        json!({"id": "p2", "type": "point", "at": [0, CIRCLE_AT], "fixed": true}),
        json!({"id": "c3", "type": "circle", "center": "p2", "radius": CIRCLE}),
        json!({"id": "p4", "type": "point", "at": UPPER}),
        json!({"id": "p5", "type": "point", "at": LOWER}),
        json!({"id": "c6", "type": "line", "start": "p4", "end": "p5", "construction": true}),
        json!({"id": "p7", "type": "point", "at": polar(ARC, 60.0), "fixed": true}),
        json!({"id": "p8", "type": "point", "at": polar(ARC, 120.0), "fixed": true}),
        json!({"id": "c9", "type": "arc", "center": "p1", "start": "p7", "end": "p8"}),
    ];
    // The end of the major axis, the minor radius and an arc's ends at 34
    // degrees of the ellipse's parameter on either side of the point.
    let (sin, cos) = 34.0_f64.to_radians().sin_cos();
    let (major, minor, half) = if center.held() {
        (json!([90, 0]), TOP, 90.0)
    } else {
        (json!([0, TOP]), 71.0, 71.0)
    };
    entities.push(json!({"id": "p10", "type": "point", "at": major, "fixed": center.held()}));
    if center.on_arc() {
        entities.extend([
            json!({"id": "p11", "type": "point", "at": [half * sin, TOP * cos]}),
            json!({"id": "p12", "type": "point", "at": [-half * sin, TOP * cos]}),
            json!({"id": "c13", "type": "elliptical_arc", "center": "p1", "major": "p10",
                   "minor_radius": minor, "start": "p11", "end": "p12"}),
        ]);
    } else {
        entities.push(
            json!({"id": "c13", "type": "ellipse", "center": "p1", "major": "p10",
                             "minor_radius": minor}),
        );
    }
    let mut constraints = vec![
        json!({"id": "k1", "type": "coincident", "point": "p4", "entity": "c3"}),
        json!({"id": "k2", "type": "coincident", "point": "p5", "entity": "c9"}),
        json!({"id": "k3", "type": "vertical", "line": "c6"}),
    ];
    if !slides {
        constraints.push(json!({"id": "k4", "type": "vertical_points", "a": "p4", "b": "p2"}));
    }
    constraints
        .push(json!({"id": "k5", "type": "coincident", "point": center.point(), "entity": "c6"}));
    if center.held() {
        entities.push(json!({"id": "p14", "type": "point", "at": [0, TOP]}));
        constraints
            .push(json!({"id": "k6", "type": "coincident", "point": "p14", "entity": "c13"}));
    }
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": entities, "constraints": constraints}}),
    );
    let radius = add_dimension(&mut doc, json!({"type": "radius", "curve": "c3"}), CIRCLE);
    let s = sketch(&doc);
    assert_eq!(s["solved"], true, "{center:?}: {s}");
    assert_eq!(s["redundant"], json!([]), "{center:?}: {s}");
    assert!(near(at(&s, center.point()), [0.0, TOP]), "{center:?}: {s}");
    (doc, radius)
}

fn add_dimension(doc: &mut Document<MockKernel>, dimension: Value, value: f64) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "dimension": dimension,
               "value": value}),
    );
    made["dimensions"][0]
        .as_str()
        .unwrap_or_else(|| panic!("no dimension in {made}"))
        .to_owned()
}

#[test]
fn the_ends_of_a_constrained_line_turn_about_an_ellipse_s_point() {
    for center in CENTERS {
        let (mut d, _) = design(center, false);
        let before = sketch(&d);
        // As in the picture: the line is fully constrained, the ellipse is
        // not.
        for id in ["p4", "p5", "c6"] {
            assert_eq!(
                entity(&before, id)["fully_constrained"],
                true,
                "{center:?}, {id}: {before}"
            );
        }
        assert_ne!(
            entity(&before, "c13")["fully_constrained"],
            true,
            "{center:?}: {before}"
        );

        let made = command(&mut d, symmetry(center));
        let s = sketch(&d);
        assert_holds(&s, center, "added");
        assert!(near(at(&s, center.point()), MIDDLE), "{center:?}: {s}");
        // The line stays where it was: the ellipse takes the change.
        assert!(near(at(&s, "p4"), UPPER), "{center:?}: {s}");
        assert!(near(at(&s, "p5"), LOWER), "{center:?}: {s}");
        assert_eq!(dof(&s), dof(&before) - 1, "{center:?}: {s}");
        // The point's Coincident on the line follows from the Symmetry and
        // goes, so that nothing is redundant.
        assert_eq!(
            made["implied_removed"],
            json!([{"constraint": "k5", "type": "coincident"}]),
            "{center:?}: {made}"
        );
        assert!(constraint(&s, "k5").is_none(), "{center:?}: {s}");
        assert_eq!(s["redundant"], json!([]), "{center:?}: {s}");
        let id = made["constraints"][0].as_str().unwrap();
        let row = constraint(&s, id).unwrap_or_else(|| panic!("{center:?}: no {id} in {s}"));
        assert_eq!(
            [&row["type"], &row["a"], &row["b"], &row["axis"]],
            [
                &json!("symmetric"),
                &json!("p4"),
                &json!("p5"),
                &json!(center.point())
            ],
            "{center:?}: {s}"
        );
    }
}

#[test]
fn the_ellipse_s_point_stays_halfway_as_the_line_and_the_point_are_dragged() {
    for center in CENTERS {
        let (mut d, _) = design(center, true);
        add_symmetry(&mut d, center);
        let s = sketch(&d);
        assert_holds(&s, center, "added");
        // The line's upper end dragged along the circle, the line with it.
        drag(&mut d, "p4", [3.0, 76.0]);
        let s = sketch(&d);
        assert_holds(&s, center, "the end dragged");
        assert!((at(&s, "p4")[0] - 3.0).abs() < 0.2, "{center:?}: {s}");
        assert!((at(&s, "p5")[0] - 3.0).abs() < 0.2, "{center:?}: {s}");
        // The ellipse's point dragged: the line follows it.
        drag(&mut d, center.point(), [-2.0, 71.0]);
        let s = sketch(&d);
        assert_holds(&s, center, "the point dragged");
        assert!(
            (at(&s, center.point())[0] + 2.0).abs() < 0.2,
            "{center:?}: {s}"
        );
    }
}

#[test]
fn the_ellipse_s_rim_dragged_leaves_its_point_at_the_line_s_middle() {
    let (mut d, _) = design(Center::MajorEnd, false);
    add_symmetry(&mut d, Center::MajorEnd);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "c13",
               "from": [-71, 0], "to": [-60, 0]}),
    );
    let s = sketch(&d);
    assert_holds(&s, Center::MajorEnd, "the rim dragged");
    assert!(near(at(&s, "p10"), MIDDLE), "{s}");
    let minor = entity(&s, "c13")["minor_radius"].as_f64().unwrap();
    assert!((minor - 60.0).abs() < 1e-3, "{minor}: {s}");
}

#[test]
fn undo_redo_a_reopened_design_and_a_new_radius_keep_the_symmetry() {
    for center in CENTERS {
        let (mut d, radius) = design(center, false);
        let id = add_symmetry(&mut d, center);

        // One step back: the point where it was, on the line again.
        command(&mut d, json!({"cmd": "undo"}));
        let s = sketch(&d);
        assert!(constraint(&s, &id).is_none(), "{center:?}: {s}");
        assert!(constraint(&s, "k5").is_some(), "{center:?}: {s}");
        assert!(near(at(&s, center.point()), [0.0, TOP]), "{center:?}: {s}");
        command(&mut d, json!({"cmd": "redo"}));
        let s = sketch(&d);
        assert!(constraint(&s, &id).is_some(), "{center:?}: {s}");
        assert_holds(&s, center, "redone");
        assert!(near(at(&s, center.point()), MIDDLE), "{center:?}: {s}");

        // Saved and opened again: the same constraint and place.
        let mut loaded = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
        loaded.recompute();
        let s = sketch(&loaded);
        assert_eq!(
            constraint(&s, &id).unwrap()["axis"],
            center.point(),
            "{center:?}: {s}"
        );
        assert_holds(&s, center, "reopened");
        assert!(near(at(&s, center.point()), MIDDLE), "{center:?}: {s}");

        // The circle 2 mm larger in radius lowers the line's upper end by 2
        // mm, and the ellipse's point by 1 mm.
        command(
            &mut loaded,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": radius,
                   "value": CIRCLE + 2.0}),
        );
        let s = sketch(&loaded);
        assert_holds(&s, center, "a new radius");
        assert!(
            near(at(&s, center.point()), [0.0, MIDDLE[1] - 1.0]),
            "{center:?}: {s}"
        );
    }
}

/// The radius toward the point dimensioned: the ellipse cannot reach the
/// line's middle. The refusal says so in words and lists the dimension.
#[test]
fn a_radius_that_keeps_the_point_off_the_middle_is_named() {
    for center in [Center::MajorEnd, Center::Held] {
        let (mut d, _) = design(center, false);
        let kind = if center.held() {
            "minor_radius"
        } else {
            "major_radius"
        };
        let radius = add_dimension(&mut d, json!({"type": kind, "ellipse": "c13"}), TOP);
        let before = sketch(&d);
        let error = rejected(&mut d, symmetry(center));
        let (message, ids) = conflict::split(&error);
        let ids = ids.unwrap_or_else(|| panic!("{center:?}: no conflict in {error}"));
        assert!(ids.contains(&radius), "{center:?}: {radius} in {error}");
        let said = FeatureError::from_text(message);
        assert!(
            said.message.starts_with(
                "the new constraint can't hold with other constraints of the sketch (in conflict: "
            ),
            "{center:?}: {error}"
        );
        assert_eq!(user_text_leaks(&said.message), None, "{center:?}: {error}");
        assert!(
            said.agent_text().contains(&kind.replace('_', " ")),
            "{center:?}: {error}"
        );
        // Refused: the sketch is as it was.
        let s = sketch(&d);
        assert_eq!(s["constraints"], before["constraints"], "{center:?}");
        assert!(near(at(&s, center.point()), [0.0, TOP]), "{center:?}: {s}");
        // Without the dimension it is added.
        command(
            &mut d,
            json!({"cmd": "sketch.remove", "sketch": "F1", "items": [radius]}),
        );
        add_symmetry(&mut d, center);
        assert_holds(&sketch(&d), center, "the dimension removed");
    }
}

/// The ellipse itself is no center, and two ellipses are not a pair to
/// mirror.
#[test]
fn an_ellipse_is_neither_a_center_nor_half_of_a_pair() {
    let (mut d, _) = design(Center::MajorEnd, false);
    let made = command(
        &mut d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [200, 0], "major": [230, 0],
               "minor_radius": 10}),
    );
    let other = made["made"][0]
        .as_str()
        .unwrap_or_else(|| panic!("no ellipse in {made}"))
        .to_owned();
    let before = sketch(&d);
    for refused in [
        json!({"type": "symmetric", "a": "p4", "b": "p5", "axis": "c13"}),
        json!({"type": "symmetric", "a": "c13", "b": other, "axis": "p4"}),
    ] {
        rejected(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": refused}),
        );
        assert_eq!(sketch(&d)["constraints"], before["constraints"]);
    }
}
