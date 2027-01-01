// SPDX-License-Identifier: MIT
//! Tangent between an arc and a spline that a Coincident holds the arc's end
//! on, inside the spline (mitcad#8057, GitHub mitcad/Mitcad#2119), with the
//! mock kernel: `sketch.add_constraint` takes it with `check` and for good,
//! in either order and at the named end, as one Tangent with one degree of
//! freedom less; the same Tangent again is refused. The Coincident stays and
//! the two stay tangent at that end through drags, undo and redo, and a save
//! and an open. Before, it was refused as taking no freedom away.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::sketch::geometry::{Curve2, Nurbs};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

/// The sketch's entity `id`.
fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn text(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("no text: {v}"))
        .to_owned()
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

/// A point's place.
fn at(s: &Value, id: &str) -> [f64; 2] {
    xy(&entity(s, id)["at"])
}

fn spline_curve(s: &Value, id: &str) -> Curve2 {
    let g = &entity(s, id)["geometry"];
    let numbers = |v: &Value| -> Vec<f64> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect()
    };
    Curve2::Nurbs(Nurbs {
        degree: g["degree"].as_u64().unwrap() as usize,
        control: g["control"].as_array().unwrap().iter().map(xy).collect(),
        weights: numbers(&g["weights"]),
        knots: numbers(&g["knots"]),
    })
}

/// The ids of the sketch's constraints of a type.
fn constraints(s: &Value, kind: &str) -> Vec<String> {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == kind)
        .map(|c| text(&c["id"]))
        .collect()
}

/// The sine of the angle between the arc and the spline at the arc's start,
/// which is on the spline.
fn turn(s: &Value, arc: &str, spline: &str, what: &str) -> f64 {
    assert!(s["error"].is_null(), "{what}: {s}");
    assert_eq!(s["solved"], true, "{what}: {s}");
    let arc = entity(s, arc);
    let (p, c) = (at(s, &text(&arc["start"])), at(s, &text(&arc["center"])));
    let curve = spline_curve(s, spline);
    let (t, gap) = curve.closest(p);
    assert!(gap < 1e-6, "{what}: the end is {gap} off the spline: {s}");
    let d = curve.eval(t)[1];
    let r = [p[0] - c[0], p[1] - c[1]];
    (d[0] * r[0] + d[1] * r[1]) / (d[0].hypot(d[1]) * r[0].hypot(r[1]))
}

#[test]
fn an_arc_whose_end_is_held_inside_a_spline_takes_a_tangent_there() {
    for order in ["arc first", "spline first", "at the end"] {
        let mut d = Document::new(MockKernel::default());
        command(&mut d, json!({"cmd": "sketch.create"}));
        let spline = text(
            &command(
                &mut d,
                json!({"cmd": "sketch.spline", "sketch": "F1", "degree": 3,
                       "points": [[0, 0], [8, 12], [20, 14], [30, 0]]}),
            )["made"][0],
        );
        // The arc's start on the spline at 0.4 of it, its centre 6 degrees
        // off the spline's normal there.
        command(
            &mut d,
            json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center",
                   "center": [14.585, 0.904], "start": [11.136, 9.216],
                   "end": [6.273, -2.545]}),
        );
        let s = sketch(&d);
        let arc = s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["type"] == "arc")
            .unwrap_or_else(|| panic!("no arc: {s}"))
            .clone();
        let (start, end) = (text(&arc["start"]), text(&arc["end"]));
        let arc = text(&arc["id"]);
        let add = |constraint: Value| json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": constraint});
        command(
            &mut d,
            add(json!({"type": "coincident", "point": start, "entity": spline})),
        );
        let before = sketch(&d);
        assert!(turn(&before, &arc, &spline, order).abs() > 0.05, "{before}");
        let free = before["dof"].as_i64().unwrap();

        let tangent = add(match order {
            "arc first" => json!({"type": "tangent", "a": arc, "b": spline}),
            "spline first" => json!({"type": "tangent", "a": spline, "b": arc}),
            _ => json!({"type": "tangent", "a": arc, "b": spline, "at": start}),
        });
        let mut check = tangent.clone();
        check["check"] = json!(true);
        command(&mut d, check.clone());
        assert_eq!(
            sketch(&d)["constraints"],
            before["constraints"],
            "{order}: checked"
        );

        command(&mut d, tangent.clone());
        let holds = |d: &Document<MockKernel>, what: &str| {
            let s = sketch(d);
            let off = turn(&s, &arc, &spline, &format!("{order}, {what}"));
            assert!(off.abs() < 1e-6, "{order}, {what}: {off} off: {s}");
            assert_eq!(constraints(&s, "tangent").len(), 1, "{order}, {what}: {s}");
            assert_eq!(
                constraints(&s, "coincident"),
                constraints(&before, "coincident"),
                "{order}, {what}: {s}"
            );
            assert_eq!(s["dof"].as_i64().unwrap(), free - 1, "{order}, {what}: {s}");
            s
        };
        let s = holds(&d, "added");

        // The same Tangent again.
        for again in [check, tangent] {
            assert!(d.command(&again.to_string()).is_err(), "{order}: {again}");
        }
        holds(&d, "refused twice");

        // The arc's other end, then the spline.
        let p = at(&s, &end);
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end,
                   "to": [p[0] - 2.0, p[1] - 1.0]}),
        );
        holds(&d, "arc dragged");
        let bend = text(&entity(&s, &spline)["control"][1]);
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": bend, "to": [7, 15]}),
        );
        let dragged = holds(&d, "spline dragged");

        for _ in 0..3 {
            command(&mut d, json!({"cmd": "undo"}));
        }
        let undone = sketch(&d);
        assert!(constraints(&undone, "tangent").is_empty(), "{undone}");
        assert_eq!(undone["dof"].as_i64().unwrap(), free, "{undone}");
        for _ in 0..3 {
            command(&mut d, json!({"cmd": "redo"}));
        }
        holds(&d, "redone");

        let mut opened = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
        opened.recompute();
        let s = holds(&opened, "opened again");
        let (was, now) = (at(&dragged, &start), at(&s, &start));
        assert!(
            (was[0] - now[0]).hypot(was[1] - now[1]) < 1e-6,
            "{order}: opening moved the contact: {was:?}, {now:?}"
        );
    }
}
