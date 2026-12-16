// SPDX-License-Identifier: MIT
//! An operation's height picked in the model (`cam_height_of`,
//! 2026-12-12): the work Z of a flat level face, a level edge or a point;
//! a sloped or upright one refused in words. On the mock kernel's box
//! (40 x 30 x 10), the work zero the stock's top front left corner.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::kernel::{Curve3, Plane};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
use mitcad_model_api::DocumentApi;

use super::{command, router};

/// An upright edge of the box.
const UPRIGHT: &str = "E{F1:side1|F1:side2}";

fn plate() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.measures_selections.set(true);
    {
        let mut planes = kernel.side_planes.borrow_mut();
        planes.insert(
            "F1:top".to_owned(),
            Plane {
                origin: [20.0, 15.0, 10.0],
                normal: [0.0, 0.0, 1.0],
            },
        );
        planes.insert(
            "F1:side1".to_owned(),
            Plane {
                origin: [40.0, 15.0, 5.0],
                normal: [1.0, 0.0, 0.0],
            },
        );
    }
    kernel.named_curves.borrow_mut().insert(
        "E{F1:side1|F1:top}".into(),
        Curve3::Line {
            start: [40.0, 0.0, 10.0],
            end: [40.0, 30.0, 10.0],
        },
    );
    kernel.named_curves.borrow_mut().insert(
        UPRIGHT.parse::<EdgeName>().unwrap().to_string(),
        Curve3::Line {
            start: [40.0, 30.0, 0.0],
            end: [40.0, 30.0, 10.0],
        },
    );
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "top": 2}}},
        ]),
    );
    doc
}

fn height(doc: &Document<MockKernel>, at: Value) -> Result<f64, String> {
    let q = json!({"query": "cam_height_of", "setup": 1, "at": at});
    doc.query(&q.to_string())
        .map(|a| {
            serde_json::from_str::<Value>(&a).unwrap()["z"]
                .as_f64()
                .unwrap()
        })
        .map_err(|e| e.to_string())
}

#[test]
fn a_level_face_edge_or_point_gives_its_work_z() {
    let doc = plate();
    // The top is 2 mm under the stock's top, the work zero.
    let top = height(
        &doc,
        json!({"type": "face", "body": "F1.b0", "face": "F1:top"}),
    )
    .unwrap();
    assert!((top + 2.0).abs() < 1e-9, "{top}");
    let edge = height(
        &doc,
        json!({"type": "edge", "body": "F1.b0", "edge": "E{F1:side1|F1:top}"}),
    )
    .unwrap();
    assert!((edge + 2.0).abs() < 1e-9, "{edge}");
    let point = height(&doc, json!({"point": [5, 5, 4]})).unwrap();
    assert!((point + 8.0).abs() < 1e-9, "{point}");
}

#[test]
fn an_upright_face_or_edge_is_refused() {
    let doc = plate();
    let e = height(
        &doc,
        json!({"type": "face", "body": "F1.b0", "face": "F1:side1"}),
    )
    .unwrap_err();
    assert!(e.contains("flat and level"), "{e}");
    let e = height(
        &doc,
        json!({"type": "edge", "body": "F1.b0", "edge": UPRIGHT.parse::<EdgeName>().unwrap().to_string()}),
    )
    .unwrap_err();
    assert!(e.contains("must be level"), "{e}");
}
