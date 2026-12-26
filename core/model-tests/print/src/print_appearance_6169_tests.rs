// SPDX-License-Identifier: MIT
//! Print Appearance (mitcad#6169): an appearance's height image as relief
//! on a body's faces in the 3D print. With the mock kernel: the setting on
//! the body (one undo step, saved, copied), the relief in the 3MF and STL
//! files with `print_textures` and the same files without it, faces left
//! out by their feature, and the refusals. What each kind leaves out of a
//! real design is `cli.print_appearance` (`tools/cli/print-appearance-test.py`).
//!
//! The mock kernel meshes a body as its box, two triangles a side (-Z, +Z,
//! -Y, +Y, -X, +X), on its faces in their order; the tests give those
//! faces the sides' planes.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::exchange::TriangleMesh;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
const BODY: &str = "F2.b0";
const SIDES: [[f64; 3]; 6] = [
    [0.0, 0.0, -1.0],
    [0.0, 0.0, 1.0],
    [0.0, -1.0, 0.0],
    [0.0, 1.0, 0.0],
    [-1.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A grey PNG image, its rows stored without compression.
fn png(width: u32, height: u32, value: impl Fn(u32, u32) -> u8) -> Vec<u8> {
    let mut rows = Vec::new();
    for y in 0..height {
        rows.push(0);
        rows.extend((0..width).map(|x| value(x, y)));
    }
    let size = u16::try_from(rows.len()).unwrap();
    let mut data = vec![0x78, 0x01, 0x01];
    data.extend(size.to_le_bytes());
    data.extend((!size).to_le_bytes());
    data.extend(&rows);
    let (mut a, mut b) = (1u32, 0u32);
    for byte in &rows {
        a = (a + u32::from(*byte)) % 65521;
        b = (b + a) % 65521;
    }
    data.extend(((b << 16) | a).to_be_bytes());
    let mut head = Vec::new();
    head.extend(width.to_be_bytes());
    head.extend(height.to_be_bytes());
    head.extend([8, 0, 0, 0, 0]);
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    for (kind, body) in [(b"IHDR", head), (b"IDAT", data), (b"IEND", Vec::new())] {
        out.extend(u32::try_from(body.len()).unwrap().to_be_bytes());
        let mut chunk = kind.to_vec();
        chunk.extend(body);
        out.extend(&chunk);
        out.extend(mitcad_zip::crc32(&chunk).to_be_bytes());
    }
    out
}

/// An appearance `id` with the height image, 20 x 20 mm.
fn appearance(doc: &mut Document<MockKernel>, id: &str, image: &[u8]) {
    let data = mitcad_model::internal::base64::encode(image);
    command(
        doc,
        json!({"cmd": "create_appearance", "id": id, "name": id, "texture": {
            "size": [20, 20], "projection": "box",
            "displacement": {"path": "height.png", "data": data, "amount": 0.7}}}),
    );
}

fn face_names(doc: &Document<MockKernel>, body: &str) -> Vec<String> {
    let shape = doc.body_shape(body.parse().unwrap()).unwrap();
    doc.kernel()
        .faces(shape)
        .unwrap()
        .into_iter()
        .map(|f| f.names[0].clone())
        .collect()
}

/// The body's faces on the sides of its box.
fn faces_on_sides(doc: &Document<MockKernel>, body: &str) {
    let kernel = doc.kernel();
    kernel.lists_geometry.set(true);
    for (name, normal) in face_names(doc, body).into_iter().zip(SIDES) {
        kernel.stored_surfaces.borrow_mut().insert(
            name,
            SurfaceGeometry::Plane {
                origin: [0.0; 3],
                normal,
            },
        );
    }
}

/// A block 20 x 20 x 20 from the origin, F2.b0, with the appearance
/// `white`.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    faces_on_sides(&doc, BODY);
    // White but for one dark spot, the lowest place of the relief.
    let white = png(8, 8, |x, y| if x + y == 0 { 0 } else { 255 });
    appearance(&mut doc, "white", &white);
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": BODY, "appearance": "white"}),
    );
    doc
}

fn set(doc: &mut Document<MockKernel>, setting: Value) -> Value {
    command(
        doc,
        json!({"cmd": "set_print_appearance", "uid": BODY, "setting": setting}),
    )["print_appearance"]
        .clone()
}

/// What the `bodies` query lists for the body.
fn listed(doc: &Document<MockKernel>, body: &str) -> Value {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|b| b["uid"] == body)
        .unwrap_or_else(|| panic!("no body {body}"))["print_appearance"]
        .clone()
}

fn export(doc: &mut Document<MockKernel>, name: &str, more: Value) -> (Value, Vec<u8>) {
    let folder = mitcad_model::testing::unique_temp_dir("print-appearance");
    let path = folder.join(name);
    let mut export = json!({"cmd": "export", "path": path.to_str().unwrap(), "bodies": [BODY]});
    for (key, value) in more.as_object().unwrap() {
        export[key] = value.clone();
    }
    let result = command(doc, export);
    let data = std::fs::read(&path).unwrap();
    mitcad_model::testing::remove_temp(&folder);
    (result, data)
}

/// The first part's points in a 3MF file.
fn points(data: &[u8]) -> Vec<[f64; 3]> {
    mitcad_3mf::read(data).unwrap().parts[0]
        .mesh
        .vertices
        .clone()
}

fn span(points: &[[f64; 3]], axis: usize) -> (f64, f64) {
    points
        .iter()
        .map(|p| p[axis])
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), x| {
            (low.min(x), high.max(x))
        })
}

fn near((low, high): (f64, f64), wanted: (f64, f64)) {
    assert!(
        (low - wanted.0).abs() < 1e-5 && (high - wanted.1).abs() < 1e-5,
        "{low} to {high}, not {wanted:?}"
    );
}

#[test]
fn a_depth_lifts_the_faces_in_the_print_only_when_asked() {
    let mut doc = block();
    let (_, smooth) = export(&mut doc, "body.3mf", json!({}));
    let (_, smooth_stl) = export(&mut doc, "body.stl", json!({}));
    // Without a depth the option changes nothing.
    let textures = json!({"print_textures": true});
    assert_eq!(export(&mut doc, "body.3mf", textures.clone()).1, smooth);
    assert_eq!(export(&mut doc, "body.stl", textures.clone()).1, smooth_stl);

    let own = set(&mut doc, json!({"depth": 0.5, "detail": 2}));
    assert_eq!(own["depth"], 0.5);
    assert_eq!(own["scope"], "all_but");
    assert_eq!(own["own"], true);
    // Without the option the depth changes nothing.
    assert_eq!(export(&mut doc, "body.3mf", json!({})).1, smooth);
    assert_eq!(export(&mut doc, "body.stl", json!({})).1, smooth_stl);

    // White everywhere: each face out by the depth but the one on the bed.
    let (result, relief) = export(&mut doc, "body.3mf", textures.clone());
    assert!(result.get("warnings").is_none(), "{result}");
    let relief = points(&relief);
    near(span(&relief, 0), (-0.5, 20.5));
    near(span(&relief, 1), (-0.5, 20.5));
    near(span(&relief, 2), (0.0, 20.5));
    for corner in [[0.0, 0.0, 0.0], [20.0, 0.0, 0.0], [0.0, 20.0, 0.0]] {
        assert!(relief.contains(&corner), "{corner:?} moved");
    }
    let (_, stl) = export(&mut doc, "body.stl", textures.clone());
    assert!(stl.len() > 20 * smooth_stl.len(), "{}", stl.len());

    // On the print bed it stands on the smooth face.
    let (_, turned) = export(
        &mut doc,
        "body.3mf",
        json!({"print_textures": true, "on_bed": true}),
    );
    near(span(&points(&turned), 2), (0.0, 20.5));

    // The formats without it say so.
    let error = refused(
        &mut doc,
        json!({"cmd": "export", "path": "body.step", "print_textures": true}),
    );
    assert!(error.contains("3MF and STL"), "{error}");
}

#[test]
fn a_half_white_image_lifts_its_half() {
    let mut doc = block();
    appearance(
        &mut doc,
        "half",
        &png(32, 2, |x, _| if x < 16 { 0 } else { 255 }),
    );
    command(
        &mut doc,
        json!({"cmd": "set_body_appearance", "uid": BODY, "appearance": "half"}),
    );
    let top = face_names(&doc, BODY)[1].clone();
    set(
        &mut doc,
        json!({"depth": 0.8, "detail": 1, "scope": "only", "faces": [top]}),
    );
    let (_, data) = export(&mut doc, "body.3mf", json!({"print_textures": true}));
    let inside: Vec<[f64; 3]> = points(&data)
        .into_iter()
        .filter(|p| p[2] > 19.0 && p[1] > 1.5 && p[1] < 18.5)
        .collect();
    let (mut white, mut black) = (0, 0);
    for p in &inside {
        if p[0] > 11.5 && p[0] < 18.5 {
            assert!((p[2] - 20.8).abs() < 1e-5, "{p:?}");
            white += 1;
        } else if p[0] > 1.5 && p[0] < 8.5 {
            assert_eq!(p[2], 20.0, "{p:?}");
            black += 1;
        }
    }
    assert!(white > 50 && black > 50, "{white} {black}");
}

#[test]
fn the_setting_is_one_undo_step_and_is_saved_and_copied() {
    let mut doc = block();
    assert_eq!(listed(&doc, BODY), Value::Null);
    let steps = query(&doc, json!({"query": "timeline"}));
    let faces = face_names(&doc, BODY);
    let own = set(
        &mut doc,
        json!({"depth": 0.5, "faces": [faces[3]], "exclude": ["holes", "emboss"]}),
    );
    assert_eq!(own["detail"], 0.4);
    assert_eq!(own["faces"], json!([faces[3]]));
    assert_eq!(own["exclude"], json!(["holes", "emboss"]));
    assert_eq!(listed(&doc, BODY), own);
    // No step of the timeline.
    assert_eq!(query(&doc, json!({"query": "timeline"})), steps);
    assert!(doc.undo().is_some());
    assert_eq!(listed(&doc, BODY), Value::Null);
    assert!(doc.redo().is_some());
    assert_eq!(listed(&doc, BODY), own);

    // Saved and opened.
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    // Its bodies are there once they are computed.
    opened.recompute();
    assert_eq!(listed(&opened, BODY), own);

    // On a pattern's copy, which takes it from the body it was made from.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "rectangular_pattern",
            "objects": {"type": "bodies", "bodies": [BODY]},
            "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 2, "distance": 40},
            "distance_type": "spacing"}}),
    );
    let copy = listed(&doc, "F3.b0");
    assert_eq!(copy["depth"], 0.5, "{copy}");
    assert_eq!(copy["own"], false);

    // A depth of 0 takes it away.
    assert_eq!(set(&mut doc, json!({"depth": 0})), Value::Null);
    assert_eq!(listed(&doc, BODY), Value::Null);
    assert!(!doc.to_json().contains("print_appearance"));
}

#[test]
fn the_query_counts_the_faces_and_says_why_one_stays_smooth() {
    let mut doc = block();
    let ask = |doc: &Document<MockKernel>, setting: Value| {
        query(
            doc,
            json!({"query": "print_appearance", "body": BODY, "setting": setting}),
        )
    };
    let all = ask(&doc, json!({"depth": 0.5, "detail": 1, "exclude": []}));
    assert_eq!(all["faces"], 6, "{all}");
    assert_eq!(all["relief"], 6, "{all}");
    assert_eq!(all["kinds"], json!({"print_bed_face": 1}));
    // Six faces of 400 mm², two triangles a square millimetre.
    assert_eq!(all["triangles"], 4800, "{all}");
    assert_eq!(all["amounts"][0]["amount"], 0.7, "{all}");
    assert_eq!(all["without_image"], json!([]));
    assert!(all.get("mesh").is_none());

    let faces = face_names(&doc, BODY);
    let some = ask(&doc, json!({"depth": 0.5, "faces": [faces[2], faces[3]]}));
    assert_eq!(some["picked"], 4, "{some}");
    assert_eq!(some["relief"], 3, "{some}");
    assert_eq!(some["left_out"], 1, "{some}");

    // An image of one brightness has no relief, found with the mesh.
    appearance(&mut doc, "flat", &png(2, 2, |_, _| 127));
    let flat = query(
        &doc,
        json!({"query": "print_appearance", "body": BODY, "appearance": "flat", "mesh": 100,
               "setting": {"depth": 0.5}}),
    );
    assert_eq!(flat["flat"], 5, "{flat}");
    assert_eq!(flat["relief"], 0, "{flat}");
    assert_eq!(flat["flat_images"][0]["name"], "flat", "{flat}");

    // An appearance without a height image, and a face that is no plane.
    command(
        &mut doc,
        json!([
            {"cmd": "create_appearance", "id": "plain", "name": "Plain"},
            {"cmd": "set_face_appearance", "uid": BODY, "faces": [faces[4]], "appearance": "plain"},
        ]),
    );
    doc.kernel().stored_surfaces.borrow_mut().insert(
        faces[5].clone(),
        SurfaceGeometry::Other {
            kind: "bspline".to_owned(),
        },
    );
    let some = ask(&doc, json!({"depth": 0.5}));
    assert_eq!(some["no_image"], 1, "{some}");
    assert_eq!(some["curved"], 1, "{some}");
    assert_eq!(some["relief"], 3, "{some}");
    assert_eq!(some["without_image"][0]["name"], "Plain", "{some}");

    // The triangles for the view, coarser than asked where they are many.
    let shown = query(
        &doc,
        json!({"query": "print_appearance", "body": BODY, "mesh": 600,
               "setting": {"depth": 0.5, "detail": 0.1}}),
    );
    let mesh = &shown["mesh"];
    assert!(mesh["detail"].as_f64().unwrap() > 1.9, "{}", mesh["detail"]);
    assert_eq!(mesh["placements"].as_array().unwrap().len(), 1);
    let states: Vec<&str> = mesh["groups"]
        .as_array()
        .unwrap()
        .iter()
        .map(|g| g["state"].as_str().unwrap())
        .collect();
    assert!(states.contains(&"relief") && states.contains(&"smooth"));
}

/// The faces of a Hole feature, by its name, though the geometry the mock
/// lists says planes: they stay smooth, and with the box off they do not.
#[test]
fn a_feature_s_faces_are_left_out_by_their_name() {
    let mut doc = block();
    let top = face_names(&doc, BODY)[1].clone();
    set(&mut doc, json!({"depth": 0.5}));
    // Made after the depth was set.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "hole",
            "placement": {"type": "face", "body": BODY, "face": top, "points": [[10, 10, 20]]},
            "diameter": 6, "extent": {"type": "through_all"}}}),
    );
    faces_on_sides(&doc, BODY);
    let count = face_names(&doc, BODY)
        .iter()
        .filter(|name| name.starts_with("F3:"))
        .count();
    assert!(count > 0);
    let answer = query(&doc, json!({"query": "print_appearance", "body": BODY}));
    assert_eq!(answer["kinds"]["holes"], count, "{answer}");
    // The hole's faces and the one on the bed.
    assert_eq!(answer["left_out"], count + 1, "{answer}");
}

#[test]
fn what_cannot_be_set_is_refused_in_words() {
    let mut doc = block();
    let mut refuse = |setting: Value| {
        refused(
            &mut doc,
            json!({"cmd": "set_print_appearance", "uid": BODY, "setting": setting}),
        )
    };
    let error = refuse(json!({"depth": 21}));
    assert!(error.contains("from 0 to 20 mm"), "{error}");
    let error = refuse(json!({"depth": 0.5, "detail": 0.01}));
    assert!(error.contains("from 0.05 to 10 mm"), "{error}");
    let error = refuse(json!({"depth": 0.5, "faces": ["F1:end(r{c1})"]}));
    assert!(error.contains("is not on"), "{error}");
}

/// The block as two lumps half a millimetre apart: with half a millimetre
/// of relief on both sides of the gap they would run into each other.
#[test]
fn a_relief_that_runs_into_itself_is_refused_in_words() {
    let mut doc = block();
    let quads: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let mut mesh = TriangleMesh {
        vertices: Vec::new(),
        triangles: Vec::new(),
    };
    for (low, high) in [(0.0, 10.0), (10.5, 20.0)] {
        let first = u32::try_from(mesh.vertices.len()).unwrap();
        mesh.vertices.extend((0..8usize).map(|i| {
            [
                if i & 1 == 1 { high } else { low },
                if i & 2 == 2 { 20.0 } else { 0.0 },
                if i & 4 == 4 { 20.0 } else { 0.0 },
            ]
        }));
        mesh.triangles.extend(quads.iter().flat_map(|q| {
            let [a, b, c, d] = q.map(|v| v + first);
            [[a, b, c], [a, c, d]]
        }));
    }
    let history = doc
        .body_shape(BODY.parse().unwrap())
        .unwrap()
        .history
        .clone();
    doc.kernel().shape_meshes.borrow_mut().insert(history, mesh);

    // The query's `check` says the same before anything is set
    // (mitcad#6519); its mesh for the view alone does not ask.
    let asked = |depth: f64, field: &str, value: Value| {
        let mut query = json!({"query": "print_appearance", "body": BODY,
                               "setting": {"depth": depth, "detail": 1}});
        query[field] = value;
        query
    };
    assert_eq!(query(&doc, asked(0.2, "check", json!(true)))["on"], true);
    assert_eq!(query(&doc, asked(0.0, "check", json!(true)))["on"], false);
    assert!(query(&doc, asked(0.5, "mesh", json!(600)))["mesh"].is_object());
    let error = doc
        .query(&asked(0.5, "check", json!(true)).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("would run into itself"), "{error}");
    assert!(error.contains("smaller Depth"), "{error}");

    set(&mut doc, json!({"depth": 0.2, "detail": 1}));
    export(&mut doc, "body.3mf", json!({"print_textures": true}));
    set(&mut doc, json!({"depth": 0.5, "detail": 1}));
    let folder = mitcad_model::testing::unique_temp_dir("print-appearance-crossing");
    let path = folder.join("body.stl");
    let error = refused(
        &mut doc,
        json!({"cmd": "export", "path": path.to_str().unwrap(), "bodies": [BODY],
               "print_textures": true}),
    );
    assert!(error.contains("would run into itself"), "{error}");
    assert!(error.contains("smaller Depth"), "{error}");
    assert!(!path.exists());
    mitcad_model::testing::remove_temp(&folder);
}

#[test]
fn a_body_joined_into_one_part_is_sent_smooth_with_a_warning() {
    let mut doc = block();
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    let added = command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [20, 0],
               "width": 20, "height": 20}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": added["region"]}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    let bodies: Vec<String> = doc.bodies().iter().map(|b| b.uid.to_string()).collect();
    assert_eq!(bodies.len(), 2);
    set(&mut doc, json!({"depth": 0.4}));
    let said = "is not written: it is joined with the other bodies";

    // Joined (mitcad#5564): the union's faces are smooth, and one warning
    // names the one body that has a print appearance.
    for name in ["one.3mf", "one.stl"] {
        let one = json!({"bodies": bodies, "merge": true});
        let (_, smooth) = export(&mut doc, name, one.clone());
        let mut relief = one;
        relief["print_textures"] = json!(true);
        let (result, data) = export(&mut doc, name, relief);
        assert_eq!(data, smooth, "{name}");
        let warnings = result["warnings"].to_string();
        assert_eq!(warnings.matches(said).count(), 1, "{warnings}");
    }

    // Bodies the union cannot take go in as they are, with their relief.
    doc.kernel().fail.borrow_mut().insert("unite");
    let (result, data) = export(
        &mut doc,
        "one.3mf",
        json!({"bodies": bodies, "merge": true, "print_textures": true}),
    );
    assert!(!result["warnings"].to_string().contains(said), "{result}");
    let (_, high) = span(&points(&data), 2);
    assert!((high - 20.4).abs() < 1e-5, "{high}");
}
