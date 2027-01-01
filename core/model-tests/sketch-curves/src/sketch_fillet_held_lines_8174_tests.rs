// SPDX-License-Identifier: MIT
//! Sketch Fillet at corners of two lines whose ends are two points held
//! together (mitcad#8174, MitCad Cloud report #2862), as Mirror and Trim
//! leave them: picked by either end, by the lines, or both.
//!
//! The outline, as the report's: a plate from x = -10 to 10 with a tab on
//! each side, 10 mm out and from y = -5 to 5, the left half symmetric to
//! the right one about a construction axis. Both upper inside corners are
//! shared ends (p2, p12). At the lower right one the tab's end p5 is held on
//! the plate's side, 0.0003 mm from that side's own end p6; at the lower
//! left one the ends p15 and p16 are held point to point. Fully constrained.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn same(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= 1e-6 && (a[1] - b[1]).abs() <= 1e-6
}

/// The points of the outline and where they are.
const POINTS: [(&str, [f64; 2]); 14] = [
    ("p1", [10.0, 15.0]),
    ("p2", [10.0, 5.0]),
    ("p3", [20.0, 5.0]),
    ("p4", [20.0, -5.0]),
    ("p5", [10.0, -5.0]),
    ("p6", [10.0, -5.0003]),
    ("p7", [10.0, -15.0]),
    ("p11", [-10.0, 15.0]),
    ("p12", [-10.0, 5.0]),
    ("p13", [-20.0, 5.0]),
    ("p14", [-20.0, -5.0]),
    ("p15", [-10.0, -5.0]),
    ("p16", [-10.0, -5.0]),
    ("p17", [-10.0, -15.0]),
];

/// The lines at the four inside corners.
const EIGHT: [&str; 8] = ["c31", "c32", "c34", "c35", "c37", "c38", "c40", "c41"];

/// Where the arcs of radius `r` have their centres, the upper right, lower
/// right, upper left and lower left one.
fn centers(r: f64) -> [[f64; 2]; 4] {
    let (x, y) = (10.0 + r, 5.0 + r);
    [[x, y], [x, -y], [-x, y], [-x, -y]]
}

/// How the lower ends are held.
#[derive(Clone, Copy, PartialEq)]
enum Hold {
    Active,
    /// The constraints are there and not active.
    Inactive,
    /// The ends are only near each other.
    None,
    /// A third line's end is held at the lower left corner as well.
    Third,
    /// A third line, in line with the plate's lower right side, shares the
    /// side's end p6 that the tab's end p5 is held to.
    Shared,
}

fn design(hold: Hold) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let point = |id: &str, at: [f64; 2], fixed: bool| json!({"id": id, "type": "point", "at": at, "fixed": fixed});
    let line = |id: &str, start: &str, end: &str| json!({"id": id, "type": "line", "start": start, "end": end});
    let mut entities: Vec<Value> = POINTS
        .iter()
        .map(|&(id, at)| point(id, at, false))
        .collect();
    entities.extend([
        point("p20", [0.0, 0.0], true),
        point("p21", [0.0, 10.0], true),
        json!({"id": "c30", "type": "line", "start": "p20", "end": "p21", "construction": true}),
        line("c31", "p1", "p2"),
        line("c32", "p2", "p3"),
        line("c33", "p3", "p4"),
        line("c34", "p4", "p5"),
        line("c35", "p6", "p7"),
        line("c36", "p7", "p17"),
        line("c37", "p17", "p16"),
        line("c38", "p15", "p14"),
        line("c39", "p14", "p13"),
        line("c40", "p13", "p12"),
        line("c41", "p12", "p11"),
        line("c42", "p11", "p1"),
    ]);
    let mut constraints = vec![
        json!({"id": "k50", "type": "vertical", "line": "c31"}),
        json!({"id": "k51", "type": "horizontal", "line": "c32"}),
        json!({"id": "k52", "type": "vertical", "line": "c33"}),
        json!({"id": "k53", "type": "horizontal", "line": "c34"}),
        json!({"id": "k54", "type": "vertical", "line": "c35"}),
        json!({"id": "k55", "type": "vertical_points", "a": "p2", "b": "p5"}),
        json!({"id": "k56", "type": "symmetric", "a": "p1", "b": "p11", "axis": "c30"}),
        json!({"id": "k57", "type": "symmetric", "a": "p2", "b": "p12", "axis": "c30"}),
        json!({"id": "k58", "type": "symmetric", "a": "p3", "b": "p13", "axis": "c30"}),
        json!({"id": "k59", "type": "symmetric", "a": "p4", "b": "p14", "axis": "c30"}),
        json!({"id": "k60", "type": "symmetric", "a": "p5", "b": "p15", "axis": "c30"}),
        json!({"id": "k61", "type": "symmetric", "a": "p7", "b": "p17", "axis": "c30"}),
    ];
    if hold != Hold::None {
        for (id, point, entity) in [("k62", "p5", "c35"), ("k63", "p16", "p15")] {
            let mut held =
                json!({"id": id, "type": "coincident", "point": point, "entity": entity});
            if hold == Hold::Inactive {
                held["active"] = json!(false);
            }
            constraints.push(held);
        }
    }
    if hold == Hold::Shared {
        entities.extend([point("p8", [10.0, 0.0], true), line("c43", "p6", "p8")]);
    }
    if hold == Hold::Third {
        entities.extend([
            point("p18", [-10.0, -5.0], false),
            point("p19", [-5.0, 0.0], true),
            line("c43", "p18", "p19"),
        ]);
        constraints.push(json!({"id": "k64", "type": "coincident", "point": "p18",
                                "entity": "p15"}));
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": entities,
            "constraints": constraints,
            "dimensions": [
                {"id": "k70", "type": "length", "line": "c31", "value": "10 mm"},
                {"id": "k71", "type": "length", "line": "c32", "value": "10 mm"},
                {"id": "k72", "type": "length", "line": "c33", "value": "10 mm"},
                {"id": "k73", "type": "length", "line": "c35", "value": "9.9997 mm"},
                {"id": "k74", "type": "horizontal_distance", "a": "p20", "b": "p2",
                 "value": "10 mm"},
                {"id": "k75", "type": "vertical_distance", "a": "p20", "b": "p2",
                 "value": "5 mm"},
                {"id": "k76", "type": "vertical_distance", "a": "p7", "b": "p20",
                 "value": "15 mm"}]}}),
    );
    assert_unmoved(&doc);
    if matches!(hold, Hold::Active | Hold::Third | Hold::Shared) {
        assert_eq!(
            sketch(&doc)["dof"],
            0,
            "{}",
            sketch(&doc)["fully_constrained"]
        );
    }
    doc
}

/// Every point of the outline is there and where it was: the corners stay as
/// points, held by the tab's dimensions and the symmetry.
fn assert_unmoved(doc: &Document<MockKernel>) {
    let s = sketch(doc);
    assert!(s["error"].is_null(), "{}", s["error"]);
    for (id, place) in POINTS {
        let point = s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["id"] == id)
            .unwrap_or_else(|| panic!("no {id} in {s}"));
        let now = xy(&point["at"]);
        assert!(same(now, place), "{id} moved from {place:?} to {now:?}");
    }
}

/// The sketch has exactly the arcs of radius `r` with these centres, each
/// tangent to its two lines, one radius that drives them and nothing free.
fn assert_arcs(doc: &Document<MockKernel>, r: f64, expected: &[[f64; 2]], picked: &Value) {
    assert_unmoved(doc);
    let s = sketch(doc);
    let arcs: Vec<([f64; 2], f64)> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "arc")
        .map(|e| {
            let g = &e["geometry"];
            (xy(&g["center"]), g["radius"].as_f64().unwrap())
        })
        .collect();
    assert_eq!(arcs.len(), expected.len(), "{picked}: {arcs:?}");
    for &center in expected {
        assert!(
            arcs.iter()
                .any(|&(c, radius)| same(c, center) && (radius - r).abs() <= 1e-6),
            "{picked}: no arc about {center:?}: {arcs:?}"
        );
    }
    let count = |list: &str, kind: &str| {
        s[list]
            .as_array()
            .unwrap()
            .iter()
            .filter(|k| k["type"] == kind)
            .count()
    };
    assert_eq!(
        count("constraints", "tangent"),
        2 * expected.len(),
        "{picked}"
    );
    assert_eq!(
        count("constraints", "equal"),
        expected.len() - 1,
        "{picked}"
    );
    assert_eq!(count("dimensions", "radius"), 1, "{picked}");
    assert_eq!(s["dof"], 0, "{picked}: {}", s["fully_constrained"]);
}

/// The ids of one of the sketch's lists.
fn ids(s: &Value, list: &str) -> Vec<Value> {
    let list = s[list].as_array().unwrap();
    list.iter().map(|e| e["id"].clone()).collect()
}

/// Sketch Fillet of `picked` (its `curves`, `points`, or `a` and `b`).
fn fillet(picked: &Value, radius: f64) -> Value {
    let mut fillet = json!({"cmd": "sketch.fillet", "sketch": "F1", "radius": radius});
    for (key, value) in picked.as_object().unwrap() {
        fillet[key] = value.clone();
    }
    fillet
}

#[test]
fn all_four_tab_corners_by_points_lines_or_both() {
    for picked in [
        json!({"points": ["p2", "p12", "p5", "p15"]}),
        json!({"points": ["p2", "p12", "p6", "p16"]}),
        json!({"curves": EIGHT}),
        json!({"curves": EIGHT, "points": ["p2", "p5", "p6", "p15", "p16"]}),
        json!({"curves": ["c34", "c35"], "points": ["p2", "p12", "p16"]}),
    ] {
        let mut d = design(Hold::Active);
        let before = sketch(&d);
        let result = command(&mut d, fillet(&picked, 2.0));
        assert_eq!(result["made"].as_array().unwrap().len(), 4, "{result}");
        assert_arcs(&d, 2.0, &centers(2.0), &picked);
        // The one radius drives all four; the tabs stay.
        command(
            &mut d,
            json!({"cmd": "set_parameter", "name": result["parameters"][0], "value": 3}),
        );
        assert_arcs(&d, 3.0, &centers(3.0), &picked);
        // One step back for the radius, one for all the arcs.
        command(&mut d, json!({"cmd": "undo"}));
        command(&mut d, json!({"cmd": "undo"}));
        assert_unmoved(&d);
        let after = sketch(&d);
        for list in ["entities", "constraints", "dimensions"] {
            assert_eq!(ids(&after, list), ids(&before, list), "{picked}");
        }
    }
}

#[test]
fn a_held_corner_is_rounded_once_however_it_is_picked() {
    for (ends, lines, center) in [
        (["p5", "p6"], ["c34", "c35"], centers(2.0)[1]),
        (["p15", "p16"], ["c38", "c37"], centers(2.0)[3]),
    ] {
        for picked in [
            json!({"points": [ends[0]]}),
            json!({"points": [ends[1]]}),
            json!({"points": ends}),
            json!({"curves": lines}),
            json!({"a": lines[1], "b": lines[0]}),
            json!({"curves": lines, "points": ends}),
        ] {
            let mut d = design(Hold::Active);
            let result = command(&mut d, fillet(&picked, 2.0));
            assert_eq!(result["made"].as_array().unwrap().len(), 1, "{result}");
            assert_arcs(&d, 2.0, &[center], &picked);
        }
    }
}

#[test]
fn ends_that_are_no_corner_of_two_and_a_radius_that_does_not_fit_are_refused() {
    // Near each other but not held: no corner by a point, and only the two
    // shared corners of the eight lines.
    for hold in [Hold::None, Hold::Inactive] {
        let mut d = design(hold);
        let before = sketch(&d);
        for p in ["p5", "p6", "p15", "p16"] {
            let error = rejected(&mut d, fillet(&json!({"points": [p]}), 2.0));
            assert!(error.contains("one curve ends there"), "{error}");
        }
        assert_eq!(sketch(&d)["entities"], before["entities"]);
        let result = command(&mut d, fillet(&json!({"curves": EIGHT}), 2.0));
        assert_eq!(result["made"].as_array().unwrap().len(), 2, "{result}");
    }
    // Three lines held at one place: none of its ends names two of them.
    let mut d = design(Hold::Third);
    for p in ["p15", "p16", "p18"] {
        rejected(&mut d, fillet(&json!({"points": [p]}), 2.0));
    }
    assert_unmoved(&d);
    // The third line shares the end that the tab's end is held to: an arc
    // would take the plate's side away from it.
    let mut d = design(Hold::Shared);
    let before = sketch(&d);
    for picked in [
        json!({"points": ["p5"]}),
        json!({"points": ["p6"]}),
        json!({"curves": ["c34", "c35", "c43"]}),
    ] {
        let error = rejected(&mut d, fillet(&picked, 2.0));
        if picked["points"][0] == "p5" {
            assert!(error.contains("3 curves end there"), "{error}");
        }
        assert_eq!(sketch(&d)["entities"], before["entities"], "{picked}");
    }
    let mut nine = EIGHT.to_vec();
    nine.push("c43");
    let picked = json!({"curves": nine});
    command(&mut d, fillet(&picked, 2.0));
    let [upper_right, _, upper_left, lower_left] = centers(2.0);
    assert_arcs(&d, 2.0, &[upper_right, upper_left, lower_left], &picked);
    // Larger than the tab's and the plate's sides are long.
    let mut d = design(Hold::Active);
    let before = sketch(&d);
    for picked in [
        json!({"points": ["p6"]}),
        json!({"a": "c34", "b": "c35"}),
        json!({"curves": EIGHT}),
    ] {
        let error = rejected(&mut d, fillet(&picked, 11.0));
        assert!(error.contains("not fit"), "{picked}: {error}");
        let after = sketch(&d);
        for list in ["entities", "constraints", "dimensions"] {
            assert_eq!(after[list], before[list], "{picked}");
        }
    }
}
