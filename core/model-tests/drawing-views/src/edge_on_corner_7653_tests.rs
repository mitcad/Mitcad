// SPDX-License-Identifier: MIT
//! A click beside a hole's corner in a section (mitcad#7653) on the mock
//! kernel: the hole's rims, seen edge on, are drawn as straight lines that
//! end at the corners. Close to a corner the corner is picked, farther in
//! the circle, also where the view draws the hole's centre line and the
//! middle of the rim is the circle's centre, and where the hole opens into
//! a larger circle of the same plane.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{CurveGeometry, SurfaceGeometry};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The hole's round face, where the view is given its axis.
const HOLE: &str = "F2:side(c1[c4,c2])";

/// The hole of 4 along z, about x 20, y 15, through the block's height.
const AXIS: [f64; 2] = [20.0, 15.0];
const RADIUS: f64 = 2.0;
const HEIGHT: f64 = 10.0;
/// The larger circle about the same axis on the top.
const LARGE: f64 = 8.0;

/// The views' scale, 2:1.
const SCALE: f64 = 2.0;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

fn view(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}"))
}

/// A section at 2:1 along a hole of 4 through a 40 x 30 x 10 block.
struct Section {
    doc: Document<MockKernel>,
    id: u64,
    /// Where the model's x 0, z 0 is on the sheet.
    low: [f64; 2],
    /// The hole's rim on the bottom (z 0).
    rim: String,
}

/// The [`Section`]; `axis`: with the hole's round face, whose centre line
/// the view draws. Without it the view draws no centre line.
fn section(axis: bool) -> Section {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": HEIGHT}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let find = |side: &str, with: &str| {
        names
            .iter()
            .find(|n| n.contains(side) && n.contains(with))
            .cloned()
            .unwrap_or_else(|| panic!("no edge of {side} and {with}: {names:?}"))
    };
    let circle = |z: f64, radius: f64| {
        let rim = [AXIS[0] + radius, AXIS[1], z];
        CurveGeometry::Circle {
            center: [AXIS[0], AXIS[1], z],
            normal: [0.0, 0.0, 1.0],
            radius,
            start: rim,
            end: rim,
        }
    };
    let rim = find(HOLE, ":start(");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        // The block's own edges far away: the corners are the cut's.
        for (k, name) in names.iter().enumerate() {
            let x = 300.0 + 5.0 * k as f64;
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, 300.0, 300.0],
                    end: [x + 1.0, 300.0, 300.0],
                },
            );
        }
        curves.insert(rim.clone(), circle(0.0, RADIUS));
        curves.insert(find(HOLE, ":end("), circle(HEIGHT, RADIUS));
        curves.insert(find("F2:side(c3[c2,c4])", ":end("), circle(HEIGHT, LARGE));
    }
    {
        let mut surfaces = doc.kernel().surfaces.borrow_mut();
        for (face, z, up) in [("start", 0.0, -1.0), ("end", HEIGHT, 1.0)] {
            surfaces.insert(
                format!("F2:{face}({R})"),
                SurfaceGeometry::Plane {
                    origin: [0.0, 0.0, z],
                    normal: [0.0, 0.0, up],
                },
            );
        }
        if axis {
            surfaces.insert(
                HOLE.to_owned(),
                SurfaceGeometry::Cylinder {
                    origin: [AXIS[0], AXIS[1], 0.0],
                    axis: [0.0, 0.0, 1.0],
                    radius: RADIUS,
                },
            );
        }
    }
    // The cut faces either side of the hole.
    doc.kernel().cuts_sections.set(true);
    *doc.kernel().drawn_cuts.borrow_mut() = [(0.0, AXIS[0] - RADIUS), (AXIS[0] + RADIUS, 40.0)]
        .into_iter()
        .map(|(from, to)| {
            vec![vec![
                [from, AXIS[1], 0.0],
                [to, AXIS[1], 0.0],
                [to, AXIS[1], HEIGHT],
                [from, AXIS[1], HEIGHT],
            ]]
        })
        .collect();
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 200], "scale": "2:1"}),
    );
    let place = point(&view(&doc, 1)["place"]);
    let on_top = |x: f64| [place[0] + SCALE * x, place[1] + SCALE * AXIS[1]];
    let id = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [on_top(-5.0), on_top(45.0)], "flip": true, "at": [150, 80]}),
    )["view"]
        .as_u64()
        .unwrap();
    let drawn = view(&doc, id);
    assert_eq!(drawn["scale"], SCALE, "{drawn}");
    let low = point(&drawn["box"][0]);
    Section { doc, id, low, rim }
}

impl Section {
    /// Where the part's point (x, z) is on the sheet.
    fn at(&self, x: f64, z: f64) -> [f64; 2] {
        [self.low[0] + SCALE * x, self.low[1] + SCALE * z]
    }

    /// What a click picks at `paper` mm of the sheet from the hole's corner
    /// on `side` (-1: at x 18, 1: at x 22) at height `z`, toward the hole,
    /// or away from it when negative.
    fn beside(&self, side: f64, z: f64, paper: f64, want: &str) -> Value {
        let corner = self.at(AXIS[0] + side * RADIUS, z);
        query(
            &self.doc,
            json!({"query": "drawing_pick", "drawing": "D1", "view": self.id, "want": want,
                   "at": [corner[0] - side * paper, corner[1]]}),
        )
    }

    fn assert_corner(&self, picked: &Value, side: f64, z: f64) {
        assert_eq!(picked["seen"], "point", "{picked}");
        let (at, corner) = (point(&picked["at"]), self.at(AXIS[0] + side * RADIUS, z));
        assert!(
            (at[0] - corner[0]).hypot(at[1] - corner[1]) < 1e-6,
            "{corner:?}: {picked}"
        );
    }

    fn assert_rim(&self, picked: &Value) {
        assert_eq!(picked["pick"]["edge"], self.rim.as_str(), "{picked}");
        assert_eq!(picked["seen"], "circle", "{picked}");
        assert_eq!(picked["edge_on"], true, "{picked}");
    }
}

#[test]
fn a_click_beside_a_holes_corner_in_a_section_picks_the_corner() {
    let part = section(false);
    for want in ["dimension", "any"] {
        for side in [-1.0, 1.0] {
            part.assert_corner(&part.beside(side, 0.0, 0.4, want), side, 0.0);
            // The middle of the hole's line, 8 mm on the sheet.
            part.assert_rim(&part.beside(side, 0.0, SCALE * RADIUS, want));
            // On the top the larger circle's line runs over the corner: the
            // corner on both its sides, but no more of the hole's own line
            // than on the bottom.
            for paper in [0.4, -0.4] {
                let picked = part.beside(side, HEIGHT, paper, want);
                part.assert_corner(&picked, side, HEIGHT);
            }
            let farther = part.beside(side, HEIGHT, 1.6, want);
            assert_eq!(farther["edge_on"], true, "{farther}");
        }
    }
}

#[test]
fn a_holes_circle_stays_in_reach_between_its_corner_and_its_centre_line() {
    let part = section(true);
    for side in [-1.0, 1.0] {
        part.assert_corner(&part.beside(side, 0.0, 0.4, "dimension"), side, 0.0);
        part.assert_rim(&part.beside(side, 0.0, 1.6, "dimension"));
    }
    // On the centre line the view draws: the circle's centre, as before.
    let middle = part.beside(1.0, 0.0, SCALE * RADIUS, "dimension");
    assert_eq!(middle["seen"], "point", "{middle}");
    assert_eq!(middle["pick"]["point"], "center", "{middle}");
}
