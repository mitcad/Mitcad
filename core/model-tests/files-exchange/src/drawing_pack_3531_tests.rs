// SPDX-License-Identifier: MIT
//! Export Drawing Pack's face DXFs of any design of the pack (mitcad#3531)
//! on the mock kernel: `pack_items` offers each body's planar faces, the
//! largest first, numbered and named after the body's face stem, so that a
//! design read without a window gives its faces as well as the one open in
//! a window. One pack of two designs writes a face of each, and each file
//! is the one Export Face as DXF… writes of the same face; neither design
//! changes. A body without a planar face says so.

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

/// A box (F1.b0) in the root with the part number `number`, its top and
/// bottom `top` mm² and its sides smaller, as the kernel measures them.
fn design(corner: [f64; 2], size: [f64; 3], number: &str) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": corner,
               "length": size[0], "width": size[1], "height": size[2],
               "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity", "key": "Part number",
               "value": number}),
    );
    {
        let mut areas = doc.kernel().face_areas.borrow_mut();
        let [x, y, z] = size;
        for (face, area) in [
            ("F1:top", x * y),
            ("F1:bottom", x * y),
            ("F1:side0", x * z),
            ("F1:side2", x * z),
            ("F1:side1", y * z),
            ("F1:side3", y * z),
        ] {
            areas.insert(face.to_owned(), area);
        }
    }
    doc
}

fn items(doc: &Document<MockKernel>, name: &str) -> Value {
    let request = json!({"name": name}).to_string();
    serde_json::from_str(&mitcad_model_api::pack_items(doc, &request).unwrap()).unwrap()
}

fn body_row<'a>(items: &'a Value, body: &str) -> &'a Value {
    items["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["row"] == "body" && row["body"] == body)
        .unwrap_or_else(|| panic!("no row of {body}: {items}"))
}

#[test]
fn a_body_offers_its_planar_faces_the_largest_first() {
    let doc = design([20.0, 10.0], [100.0, 60.0, 3.0], "P-100");
    let items = items(&doc, "Plate");
    let plate = body_row(&items, "F1.b0");
    let faces = plate["faces"].as_array().unwrap();
    // The six sides of the box, the two largest (equal) first by name.
    assert_eq!(faces.len(), 6, "{plate}");
    assert_eq!(
        faces[0],
        json!({"kind": "face_dxf", "body": "F1.b0", "face": "F1:bottom", "name": "Body1",
               "index": 1, "area": 6000.0, "stem": "P-100 face 1"})
    );
    assert_eq!(faces[1]["face"], "F1:top");
    assert_eq!(faces[1]["stem"], "P-100 face 2");
    let areas: Vec<f64> = faces.iter().map(|f| f["area"].as_f64().unwrap()).collect();
    assert!(areas.windows(2).all(|w| w[0] >= w[1]), "{areas:?}");
    let indices: Vec<u64> = faces.iter().map(|f| f["index"].as_u64().unwrap()).collect();
    assert_eq!(indices, [1, 2, 3, 4, 5, 6]);
    assert!(plate["notes"].get("faces").is_none(), "{plate}");
}

#[test]
fn a_body_without_a_planar_face_says_so() {
    let doc = design([0.0, 0.0], [10.0, 10.0, 10.0], "R-1");
    // Every side of the box a cylinder to the kernel.
    {
        let mut surfaces = doc.kernel().surfaces.borrow_mut();
        for side in ["top", "bottom", "side0", "side1", "side2", "side3"] {
            surfaces.insert(
                format!("F1:{side}"),
                mitcad_model::datum::SurfaceGeometry::Cylinder {
                    origin: [0.0; 3],
                    axis: [0.0, 0.0, 1.0],
                    radius: 5.0,
                },
            );
        }
    }
    let items = items(&doc, "Round");
    let row = body_row(&items, "F1.b0");
    assert_eq!(row["faces"], json!([]), "{row}");
    assert_eq!(row["notes"]["faces"], "the body has no planar face");
}

#[test]
fn one_pack_writes_faces_of_two_designs_as_export_face_as_dxf_does() {
    let dir = mitcad_model::testing::unique_temp_dir("drawing-pack-3531");
    let file = |name: &str| dir.join(name).to_string_lossy().into_owned();
    // The design open in a window and one that is not: both read alike,
    // each offering its faces.
    let designs = [
        (
            design([20.0, 10.0], [100.0, 60.0, 3.0], "P-100"),
            "Plate",
            0usize,
        ),
        (design([0.0, 100.0], [30.0, 20.0, 10.0], "BR-7"), "Block", 2),
    ];
    for (mut doc, name, pick) in designs {
        let depth = doc.undo_depth();
        let offered = items(&doc, name);
        let face = body_row(&offered, "F1.b0")["faces"][pick].clone();
        let stem = face["stem"].as_str().unwrap().to_owned();
        let mut item = face.as_object().unwrap().clone();
        item.insert("path".into(), json!(file(&format!("{stem}.dxf"))));
        let request = json!({"title": name, "items": [item]});
        let answer: Value = serde_json::from_str(
            &mitcad_model_api::export_pack_items(&mut doc, &request.to_string()).unwrap(),
        )
        .unwrap();
        assert_eq!(answer["written"], 1, "{answer}");
        // The same face by Export Face as DXF….
        let single = file(&format!("{name} single.dxf"));
        let written = command(
            &mut doc,
            json!({"cmd": "export_face_dxf", "body": "F1.b0", "face": face["face"],
                   "path": single}),
        );
        assert_eq!(answer["items"][0]["result"]["face"], written["face"]);
        assert_eq!(
            std::fs::read(file(&format!("{stem}.dxf"))).unwrap(),
            std::fs::read(&single).unwrap(),
            "{name}: the pack's face DXF differs from Export Face as DXF…'s"
        );
        // Nothing was added to the design.
        assert_eq!(doc.undo_depth(), depth);
    }
    for name in ["P-100 face 1.dxf", "BR-7 face 3.dxf"] {
        assert!(std::path::Path::new(&file(name)).exists(), "{name}");
    }
    mitcad_model::testing::remove_temp(&dir);
}
