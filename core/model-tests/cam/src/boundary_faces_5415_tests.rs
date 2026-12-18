// SPDX-License-Identifier: MIT
//! A 3-axis operation's Boundary of curved faces (mitcad#5415) through the
//! JSON api on the mock kernel: a block with a spherical bowl cut into its
//! top, its bowl's face picked as the Boundary of Raster Finishing,
//! Waterline Finishing and 3D Roughing, the tool's center kept within the
//! area the face covers seen from above (the bowl's rim circle), as with a
//! sketch circle of the rim; the bowl split in two faces that meet gives
//! one region, the same toolpath; a vertical wall covers nothing.
//!
//! The mock kernel's faces are names: the test gives the block's top face
//! the bowl's triangles (`shape_face_meshes`), the bottom one the other
//! half of a bowl split in two, a side face a wall, and the bodies' mesh
//! the block's top with the bowl in it (`shape_meshes`).

use serde_json::{Value, json};

use mitcad_model::exchange::{FaceMeshes, TriangleMesh};
use mitcad_model::features::SketchPlane;
use mitcad_model::kernel::Kernel;
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::{BodyUid, Document};
use mitcad_model_api::DocumentApi;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The bowl: a sphere of radius 10 round (20, 15, 16), its rim the circle
/// of radius 8 round (20, 15) on the block's top (z = 10), its bottom at
/// z = 6. In the setup's work coordinates (the stock 5 mm round the block
/// and 1 mm above it, the work zero at its top's front left corner) the
/// rim's center is (25, 20) at z = -1.
const SPHERE: [f64; 3] = [20.0, 15.0, 16.0];
const SPHERE_RADIUS: f64 = 10.0;
const RIM_RADIUS: f64 = 8.0;
const RIM_CENTER: [f64; 2] = [25.0, 20.0];

type Triangle = [[f64; 3]; 3];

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

/// The bowl's height at a point of the block's top.
fn height(x: f64, y: f64) -> f64 {
    let r2 = (x - SPHERE[0]).powi(2) + (y - SPHERE[1]).powi(2);
    if r2 >= RIM_RADIUS * RIM_RADIUS {
        10.0
    } else {
        SPHERE[2] - (SPHERE_RADIUS * SPHERE_RADIUS - r2).sqrt()
    }
}

/// The block's top with the bowl in it, a grid of half millimetres.
fn top_mesh() -> TriangleMesh {
    let (nx, ny) = (80u32, 60u32);
    let mut mesh = TriangleMesh::default();
    for j in 0..=ny {
        for i in 0..=nx {
            let (x, y) = (f64::from(i) / 2.0, f64::from(j) / 2.0);
            mesh.vertices.push([x, y, height(x, y)]);
        }
    }
    let at = |i: u32, j: u32| j * (nx + 1) + i;
    for j in 0..ny {
        for i in 0..nx {
            mesh.triangles
                .push([at(i, j), at(i + 1, j), at(i + 1, j + 1)]);
            mesh.triangles
                .push([at(i, j), at(i + 1, j + 1), at(i, j + 1)]);
        }
    }
    mesh
}

/// The bowl's face: 16 rings of 360 sectors from its bottom up to its rim.
fn bowl_face() -> Vec<Triangle> {
    let (rings, sectors) = (16, 360);
    let rim = (RIM_RADIUS / SPHERE_RADIUS).asin();
    let at = |ring: usize, sector: usize| {
        let polar = rim * ring as f64 / rings as f64;
        let azimuth = std::f64::consts::TAU * sector as f64 / sectors as f64;
        let r = SPHERE_RADIUS * polar.sin();
        [
            SPHERE[0] + r * azimuth.cos(),
            SPHERE[1] + r * azimuth.sin(),
            SPHERE[2] - SPHERE_RADIUS * polar.cos(),
        ]
    };
    let mut out = Vec::new();
    for ring in 0..rings {
        for sector in 0..sectors {
            let next = (sector + 1) % sectors;
            let (a, b) = (at(ring, sector), at(ring, next));
            let (c, d) = (at(ring + 1, next), at(ring + 1, sector));
            if ring > 0 {
                out.push([a, b, c]);
            }
            out.push([a, c, d]);
        }
    }
    out
}

/// The faces' meshes, each face's triangles with their own corners, in
/// the order of `slots`.
fn face_meshes(slots: &[Vec<Triangle>]) -> FaceMeshes {
    let mut mesh = FaceMeshes::default();
    for slot in slots {
        for t in slot {
            let first = mesh.vertices.len() as u32;
            for p in t {
                mesh.vertices.push(*p);
                mesh.normals.push([0.0, 0.0, 1.0]);
            }
            mesh.triangles.push([first, first + 1, first + 2]);
        }
        mesh.face_triangles.push(slot.len() as u32);
    }
    mesh
}

/// The block with its bowl, a sketch circle on its rim (F3, the circle's
/// region returned), a router with a 6 mm flat end mill (1) and a 6 mm
/// ball end mill (3), and a setup. `halves`: the bowl is two faces that
/// meet down its middle (the top face and the bottom one), else the top
/// face alone. A side face (returned) is a vertical wall.
fn bowl_block(halves: bool) -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
        ]),
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let circle = doc
        .add_circle(sketch, [SPHERE[0], SPHERE[1]], &num(2.0 * RIM_RADIUS))
        .unwrap()
        .region
        .to_string();
    let body: BodyUid = serde_json::from_value(json!("F2.b0")).unwrap();
    let shape = doc.body_shape(body).unwrap().clone();
    let listed = doc.kernel().faces(&shape).unwrap();
    let top = format!("F2:end({R})");
    let bottom = format!("F2:start({R})");
    let wall = listed
        .iter()
        .map(|f| f.names[0].clone())
        .find(|n| n.contains(":side("))
        .expect("a side face");
    let bowl = bowl_face();
    let (left, right): (Vec<Triangle>, Vec<Triangle>) = if halves {
        bowl.iter()
            .partition(|t| t.iter().map(|p| p[0]).sum::<f64>() < 3.0 * SPHERE[0])
    } else {
        (bowl, Vec::new())
    };
    assert!(!left.is_empty());
    let slots: Vec<Vec<Triangle>> = listed
        .iter()
        .map(|f| {
            let name = &f.names[0];
            if *name == top {
                left.clone()
            } else if *name == bottom {
                right.clone()
            } else if *name == wall {
                vec![
                    [[0.0, 0.0, 0.0], [0.0, 30.0, 0.0], [0.0, 30.0, 10.0]],
                    [[0.0, 0.0, 0.0], [0.0, 30.0, 10.0], [0.0, 0.0, 10.0]],
                ]
            } else {
                Vec::new()
            }
        })
        .collect();
    doc.kernel()
        .shape_face_meshes
        .borrow_mut()
        .insert(shape.history.clone(), face_meshes(&slots));
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(shape.history.clone(), top_mesh());
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": {
            "id": "router",
            "machine": {
                "name": "Bench router",
                "controller": "grbl",
                "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                            "nose_diameter": 50, "nose_length": 80},
                "max_feed": 5000,
                "rapid_feed": 6000,
                "tool_changer": {"kind": "manual"}
            },
            "tools": {"tools": [
                {"number": 1, "name": "6 mm flat end mill", "shape": {"kind": "flat"}, "diameter": 6,
                 "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                {"number": 3, "shape": {"kind": "ball"}, "diameter": 6, "flute_length": 18, "length": 25,
                 "cutting": {"spindle_rpm": 18000, "feed": 1500, "plunge_feed": 400}}
            ]}
        }}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": 5, "top": 1}}}),
    );
    (doc, circle, wall)
}

fn add_operation(doc: &mut Document<MockKernel>, operation: Value) {
    command(
        doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation}),
    );
}

/// A face of the block as an input.
fn face(name: &str) -> Value {
    json!({"kind": "face", "body": "F2.b0", "face": name})
}

/// Generates the setup: each operation's state and error.
fn generate(doc: &mut Document<MockKernel>) -> Vec<Value> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .clone()
}

/// Each operation's cutting moves: (from, to) of every move but rapids.
fn cuts(doc: &Document<MockKernel>) -> Vec<Vec<([f64; 3], [f64; 3])>> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1}));
    paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| {
            let mut out = Vec::new();
            let mut at: Option<[f64; 3]> = None;
            for m in op["toolpath"]["moves"].as_array().into_iter().flatten() {
                let to = [0, 1, 2].map(|k| m["to"][k].as_f64().unwrap());
                if let Some(from) = at
                    && m["kind"] != json!("rapid")
                {
                    out.push((from, to));
                }
                at = Some(to);
            }
            out
        })
        .collect()
}

/// The distance from `p` to the segment from `a` to `b`.
fn to_segment(p: [f64; 3], a: [f64; 3], b: [f64; 3]) -> f64 {
    let d = [0, 1, 2].map(|k| b[k] - a[k]);
    let length2: f64 = d.iter().map(|v| v * v).sum();
    let t = if length2 > 0.0 {
        ([0, 1, 2].map(|k| (p[k] - a[k]) * d[k]).iter().sum::<f64>() / length2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    [0, 1, 2]
        .map(|k| p[k] - (a[k] + t * d[k]))
        .iter()
        .map(|v| v * v)
        .sum::<f64>()
        .sqrt()
}

/// The farthest any cutting move's end of `a` is from the cutting moves
/// of `b`.
fn farthest(a: &[([f64; 3], [f64; 3])], b: &[([f64; 3], [f64; 3])]) -> f64 {
    a.iter()
        .flat_map(|(from, to)| [*from, *to])
        .map(|p| {
            b.iter()
                .map(|(s, e)| to_segment(p, *s, *e))
                .fold(f64::INFINITY, f64::min)
        })
        .fold(0.0, f64::max)
}

/// Every cutting move's ends within `radius` (and 1 µm) of the rim's
/// center.
fn within_rim(moves: &[([f64; 3], [f64; 3])], radius: f64) {
    assert!(!moves.is_empty());
    for (from, to) in moves {
        for p in [from, to] {
            let r = (p[0] - RIM_CENTER[0]).hypot(p[1] - RIM_CENTER[1]);
            assert!(r <= radius + 1e-6, "{p:?} is {r} from the rim's center");
        }
    }
}

#[test]
fn a_bowls_face_bounds_raster_finishing_as_a_sketch_circle_of_its_rim_does() {
    let (mut doc, circle, wall) = bowl_block(false);
    let top = format!("F2:end({R})");
    // 1: the bowl's face; 2: the sketch circle on its rim; 3: the face and
    // the wall, which covers nothing seen from above; 4: the wall alone.
    let raster = |inputs: Value| json!({"kind": {"type": "raster_finish"}, "tool": 3, "stepover": 1, "inputs": inputs});
    add_operation(&mut doc, raster(json!([face(&top)])));
    add_operation(
        &mut doc,
        raster(json!([{"kind": "region", "sketch": "F3", "region": circle}])),
    );
    add_operation(&mut doc, raster(json!([face(&top), face(&wall)])));
    add_operation(&mut doc, raster(json!([face(&wall)])));
    let states = generate(&mut doc);
    for op in &states[..3] {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    assert_eq!(states[3]["state"], json!("failed"));
    assert_eq!(
        states[3]["error"],
        json!(
            "The faces picked as the Boundary cover no area seen from above (walls seen edge-on): pick faces that face up or down, or a sketch profile."
        )
    );
    let ops = cuts(&doc);
    // The tool's center within the rim: over the bowl only, none of the
    // block's top round it.
    within_rim(&ops[0], RIM_RADIUS);
    assert!(
        ops[0].iter().any(|(_, to)| to[2] < -4.0),
        "down into the bowl"
    );
    // The same toolpath as the sketch circle's, within a fifth of a
    // millimetre (the face's rim a polygon of 360 sides in the circle).
    let face_to_circle = farthest(&ops[0], &ops[1]);
    let circle_to_face = farthest(&ops[1], &ops[0]);
    assert!(face_to_circle < 0.2, "{face_to_circle}");
    assert!(circle_to_face < 0.2, "{circle_to_face}");
    // The wall adds nothing.
    assert_eq!(ops[2], ops[0]);
}

#[test]
fn two_faces_of_a_bowl_that_meet_make_one_region() {
    let (mut whole, _, _) = bowl_block(false);
    let (mut halves, _, _) = bowl_block(true);
    let top = format!("F2:end({R})");
    let bottom = format!("F2:start({R})");
    add_operation(
        &mut whole,
        json!({"kind": {"type": "raster_finish"}, "tool": 3, "stepover": 1,
               "inputs": [face(&top)]}),
    );
    add_operation(
        &mut halves,
        json!({"kind": {"type": "raster_finish"}, "tool": 3, "stepover": 1,
               "inputs": [face(&top), face(&bottom)]}),
    );
    for doc in [&mut whole, &mut halves] {
        let states = generate(doc);
        assert_eq!(states[0]["state"], json!("up_to_date"), "{}", states[0]);
    }
    // One run over the whole bowl, not one per half.
    let (one, two) = (&cuts(&whole)[0], &cuts(&halves)[0]);
    assert!(farthest(one, two) < 1e-6);
    assert!(farthest(two, one) < 1e-6);
    assert_eq!(one.len(), two.len());
}

#[test]
fn waterline_finishing_and_3d_roughing_take_the_bowls_face_too() {
    let (mut doc, _, _) = bowl_block(false);
    let top = format!("F2:end({R})");
    add_operation(
        &mut doc,
        json!({"kind": {"type": "waterline_finish"}, "tool": 3, "inputs": [face(&top)]}),
    );
    add_operation(
        &mut doc,
        json!({"kind": {"type": "roughing_3d"}, "tool": 1, "inputs": [face(&top)]}),
    );
    let states = generate(&mut doc);
    for op in &states {
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
    }
    let ops = cuts(&doc);
    within_rim(&ops[0], RIM_RADIUS);
    within_rim(&ops[1], RIM_RADIUS);
}
