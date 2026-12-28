// SPDX-License-Identifier: MIT
//! A 3-axis operation's Boundary of edges, and the tool inside it, on it
//! or outside it, through the JSON api on the mock kernel: a block with a
//! top sloping up along X, the rim of an area on it given as four edges at
//! different heights. One of them gives the others (Select Chain at any
//! height); the four bound the tool's center seen from above; the whole
//! tool inside, or past them, with an additional offset; edges that do
//! not close and a tool that does not fit are refused in words; of two
//! areas the one beside the block is left out and said.

use serde_json::{Value, json};

use mitcad_model::exchange::TriangleMesh;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::{BodyUid, Document};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// The rim's corners on the top seen from above, in the model.
const LOW: [f64; 2] = [10.0, 8.0];
const HIGH: [f64; 2] = [30.0, 22.0];
/// The work zero in the model: the stock's front left corner.
const ZERO: [f64; 2] = [-5.0, -5.0];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Result<Value, String> {
    doc.query(&query.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

/// The top's height: rising 1 mm in 10 along X.
fn top_at(x: f64) -> f64 {
    10.0 + x / 10.0
}

fn rim(k: usize) -> String {
    format!("E{{F9:side{k}|F9:top}}")
}

/// The block 40 x 30 with its sloping top, the four edges of the rim
/// (`E{F9:side0|F9:top}` on), a flat and a ball end mill of 6 mm and a
/// setup with the stock 5 mm round it.
fn sloped() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    let corners = [
        [LOW[0], LOW[1]],
        [HIGH[0], LOW[1]],
        [HIGH[0], HIGH[1]],
        [LOW[0], HIGH[1]],
    ]
    .map(|[x, y]| [x, y, top_at(x)]);
    for k in 0..4 {
        kernel.extra_edges.borrow_mut().push(rim(k));
        kernel.named_curves.borrow_mut().insert(
            rim(k),
            Curve3::Line {
                start: corners[k],
                end: corners[(k + 1) % 4],
            },
        );
    }
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 14}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [100, 0], "width": 20, "height": 20},
            {"cmd": "cam_machine_put", "machine": {
                "id": "router",
                "machine": {"name": "Bench router", "controller": "grbl",
                    "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
                    "spindle": {"min_rpm": 8000, "max_rpm": 24000, "spin_up_seconds": 2,
                                "nose_diameter": 50, "nose_length": 80},
                    "max_feed": 5000, "rapid_feed": 6000, "tool_changer": {"kind": "manual"}},
                "tools": {"tools": [
                    {"number": 1, "shape": {"kind": "flat"}, "diameter": 6, "flute_length": 18, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
                    {"number": 3, "shape": {"kind": "ball"}, "diameter": 6, "flute_length": 18, "length": 25,
                     "cutting": {"spindle_rpm": 18000, "feed": 1500, "plunge_feed": 400}}]}}},
            {"cmd": "cam_setup_add", "setup": {"stock": {"kind": "around_bodies", "side": 5, "top": 1}}},
        ]),
    );
    let body: BodyUid = serde_json::from_value(json!("F2.b0")).unwrap();
    let shape = doc.body_shape(body).unwrap().clone();
    let mut mesh = TriangleMesh::default();
    for [x, y] in [[0.0, 0.0], [40.0, 0.0], [40.0, 30.0], [0.0, 30.0]] {
        mesh.vertices.push([x, y, top_at(x)]);
    }
    mesh.triangles = vec![[0, 1, 2], [0, 2, 3]];
    doc.kernel()
        .shape_meshes
        .borrow_mut()
        .insert(shape.history.clone(), mesh);
    doc
}

fn edges(which: &[usize]) -> Value {
    json!({"kind": "edges", "body": "F2.b0",
           "edges": which.iter().map(|&k| rim(k)).collect::<Vec<_>>()})
}

fn add(operation: Value) -> Value {
    json!({"cmd": "cam_operation_add", "setup": 1, "operation": operation})
}

fn generate(doc: &mut Document<MockKernel>) -> Vec<Value> {
    let generated = command(doc, json!({"cmd": "cam_generate", "setup": 1}));
    generated["setups"][0]["operations"]
        .as_array()
        .unwrap()
        .clone()
}

/// How far each operation's cutting moves reach in the model: the least
/// and the largest X and Y.
fn reach(doc: &Document<MockKernel>) -> Vec<[f64; 4]> {
    let paths = query(doc, json!({"query": "cam_toolpaths", "setup": 1})).unwrap();
    paths["operations"]
        .as_array()
        .unwrap()
        .iter()
        .map(|op| {
            let mut out = [f64::INFINITY, f64::INFINITY, -f64::INFINITY, -f64::INFINITY];
            for m in op["toolpath"]["moves"].as_array().into_iter().flatten() {
                if m["kind"] == json!("rapid") {
                    continue;
                }
                for k in 0..2 {
                    let at = m["to"][k].as_f64().unwrap() + ZERO[k];
                    out[k] = out[k].min(at);
                    out[k + 2] = out[k + 2].max(at);
                }
            }
            out
        })
        .collect()
}

/// `reach` the rim's rectangle grown by `out`, within `off`.
fn assert_reach(reach: [f64; 4], out: f64, off: f64, what: &str) {
    let rim = [LOW[0] - out, LOW[1] - out, HIGH[0] + out, HIGH[1] + out];
    for k in 0..4 {
        assert!(
            (reach[k] - rim[k]).abs() <= off,
            "{what}: {reach:?} for {rim:?}"
        );
    }
}

#[test]
fn one_edge_of_a_sloping_rim_gives_the_whole_rim() {
    let doc = sloped();
    let request = |any: bool| {
        let mut q = json!({"query": "cam_edge_chain", "setup": 1, "body": "F2.b0", "edge": rim(2)});
        if any {
            q["any_height"] = json!(true);
        }
        q
    };
    // The 2D operations' chains are of level faces, as before.
    assert_eq!(
        query(&doc, request(false)).unwrap_err(),
        "The edge borders no face level with the work plane: pick its edges one by one."
    );
    let answer = query(&doc, request(true)).unwrap();
    assert_eq!(answer["edges"], json!([rim(2), rim(3), rim(0), rim(1)]));
    assert_eq!(answer["face"], json!("F9:top"));
    // Edges that go on into each other without a corner: no face needed.
    let doc = sloped();
    *doc.kernel().tangent_edge_chains.borrow_mut() = vec![(0..4).map(rim).collect()];
    let answer = query(&doc, request(true)).unwrap();
    assert_eq!(answer["edges"].as_array().unwrap().len(), 4);
    assert_eq!(answer["face"], Value::Null);
    // A rim with a gap: which way is not said.
    let doc = sloped();
    doc.kernel().extra_edges.borrow_mut().remove(0);
    assert_eq!(
        query(&doc, request(true)).unwrap_err(),
        "The outline round the edge does not close: pick its edges one by one."
    );
}

#[test]
fn edges_at_any_height_bound_the_tool_inside_on_and_outside() {
    let kinds = [
        json!({"kind": {"type": "raster_finish"}, "tool": 3, "stepover": 1}),
        json!({"kind": {"type": "slope_finish"}, "tool": 3, "stepover": 1}),
        json!({"kind": {"type": "round_finish", "pattern": "spiral"}, "tool": 3, "stepover": 1}),
    ];
    for kind in kinds {
        let mut doc = sloped();
        let with = |more: Value| {
            let mut op = kind.clone();
            // In two inputs, as two picks may come.
            op["inputs"] = json!([edges(&[2, 0]), edges(&[1, 3])]);
            for (k, v) in more.as_object().unwrap() {
                op[k] = v.clone();
            }
            add(op)
        };
        for more in [
            json!({}),
            json!({"tool_containment": "inside"}),
            json!({"tool_containment": "outside"}),
            json!({"tool_containment": "inside", "boundary_offset": 1}),
            json!({"boundary_offset": 1}),
            json!({"tool_containment": "center", "boundary_offset": -1}),
        ] {
            command(&mut doc, with(more));
        }
        for op in generate(&mut doc) {
            assert_eq!(op["state"], json!("up_to_date"), "{op}");
        }
        let reached = reach(&doc);
        for (reached, out) in reached.into_iter().zip([0.0, -3.0, 3.0, -4.0, 1.0, -1.0]) {
            // A spiral's last turn may stop short of a corner.
            assert_reach(reached, out, 0.02, &format!("{} by {out}", kind["kind"]));
        }
    }
}

#[test]
fn the_boundary_is_kept_as_given_and_only_where_it_means_something() {
    let mut doc = sloped();
    command(
        &mut doc,
        add(json!({"kind": {"type": "raster_finish"}, "tool": 3,
                   "inputs": [edges(&[0, 1, 2, 3])],
                   "tool_containment": "outside", "boundary_offset": "0.5 mm"})),
    );
    let read = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_setups"})).unwrap()["setups"][0]["operations"][0].clone()
    };
    let op = read(&doc);
    assert_eq!(op["tool_containment"], json!("outside"));
    assert_eq!(op["boundary_offset"], json!("0.5 mm"));
    generate(&mut doc);
    let before = reach(&doc);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": op["id"],
               "changes": {"tool_containment": null, "boundary_offset": null}}),
    );
    let op = read(&doc);
    assert_eq!(op.get("tool_containment"), None, "{op}");
    assert_eq!(op.get("boundary_offset"), None, "{op}");
    assert_eq!(op["state"], json!("out_of_date"), "{op}");
    generate(&mut doc);
    assert_ne!(reach(&doc), before);
    // A Pocket has no such boundary, Horizontal Finishing's picks are its
    // floors.
    for kind in [
        json!({"type": "pocket"}),
        json!({"type": "horizontal_finish"}),
    ] {
        let why = refused(
            &mut doc,
            add(json!({"kind": kind, "tool": 1, "tool_containment": "inside"})),
        );
        assert!(
            why.contains("Tool Containment is for the 3D operations with a Boundary."),
            "{why}"
        );
    }
    let why = refused(
        &mut doc,
        add(json!({"kind": {"type": "horizontal_finish"}, "tool": 1, "inputs": [edges(&[0])]})),
    );
    assert!(why.contains("A 3D operation takes bodies"), "{why}");
}

/// The rim, and beside it a strip 4 mm wide, the tool of 6 mm inside both.
#[test]
fn an_area_too_narrow_for_the_tool_is_left_out_and_said() {
    let mut doc = sloped();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [2, 25], "width": 36, "height": 4},
        ]),
    );
    let strip = json!({"kind": "region", "sketch": "F4", "region": R});
    command(
        &mut doc,
        add(
            json!({"kind": {"type": "raster_finish"}, "tool": 3, "stepover": 1,
                   "inputs": [strip, edges(&[0, 1, 2, 3])], "tool_containment": "inside"}),
        ),
    );
    let op = generate(&mut doc).remove(0);
    assert_eq!(op["state"], json!("up_to_date"), "{op}");
    assert_eq!(
        op["notes"],
        json!(["1 area of the Boundary is too narrow for the tool and is left out."])
    );
    assert_reach(reach(&doc)[0], -3.0, 0.02, "the rim's area");
}

/// A MitCad without the Tool Containment would cut past the Boundary: the
/// file has what it cannot read, and only then.
#[test]
fn an_older_mitcad_does_not_read_an_operation_without_its_containment() {
    let mut doc = sloped();
    command(
        &mut doc,
        add(json!({"kind": {"type": "raster_finish"}, "tool": 3,
                   "inputs": [edges(&[0, 1, 2, 3])]})),
    );
    assert!(!doc.to_json().contains("tool_containment"));
    let read = |doc: &Document<MockKernel>| {
        query(doc, json!({"query": "cam_setups"})).unwrap()["setups"][0]["operations"][0].clone()
    };
    let id = read(&doc)["id"].clone();
    for changes in [
        json!({"tool_containment": "inside"}),
        json!({"tool_containment": null, "boundary_offset": 1}),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_edit", "operation": id, "changes": changes}),
        );
        let saved = doc.to_json();
        let file: Value = serde_json::from_str(&saved).unwrap();
        let inputs = &file["cam"]["setups"][0]["operations"][0]["inputs"];
        let mark = json!({"kind": "tool_containment"});
        assert_eq!(inputs.as_array().unwrap().last(), Some(&mark), "{inputs}");
        // The CAM section as such a MitCad reads it.
        let why = serde_json::from_value::<mitcad_model::cam::CamState>(file["cam"].clone())
            .unwrap_err()
            .to_string();
        assert!(why.contains("tool_containment"), "{why}");
        // Here it opens as it was.
        let again = Document::from_json(&saved, MockKernel::default()).unwrap();
        for key in ["inputs", "tool_containment", "boundary_offset"] {
            assert_eq!(read(&again)[key], read(&doc)[key], "{key}");
        }
        assert_eq!(again.to_json(), saved);
    }
}

/// Edges that bound nothing seen from above are not the same as none
/// picked, which is the whole stock.
#[test]
fn upright_edges_alone_are_no_boundary_and_two_rims_over_each_other_are_one() {
    let mut doc = sloped();
    let upright = "E{F9:side0|F9:side1}".to_owned();
    // (An edge's name has its faces in order, as the kernel is asked for it.)
    let lower = |k: usize| format!("E{{F9:bottom|F9:side{k}}}");
    let corners = [
        [LOW[0], LOW[1], 2.0],
        [HIGH[0], LOW[1], 2.0],
        [HIGH[0], HIGH[1], 2.0],
        [LOW[0], HIGH[1], 2.0],
    ];
    {
        let kernel = doc.kernel();
        let mut names = kernel.extra_edges.borrow_mut();
        let mut curves = kernel.named_curves.borrow_mut();
        let mut line = |name: String, start: [f64; 3], end: [f64; 3]| {
            names.push(name.clone());
            curves.insert(name, Curve3::Line { start, end });
        };
        let [x, y, z] = corners[1];
        line(upright.clone(), [x, y, z], [x, y, top_at(x)]);
        // The lower rim runs the other way round.
        for k in 0..4 {
            line(lower(k), corners[(k + 1) % 4], corners[k]);
        }
    }
    let named = |names: &[String]| json!({"kind": "edges", "body": "F2.b0", "edges": names});
    let [upper, under] = [
        (0..4).map(rim).collect::<Vec<String>>(),
        (0..4).map(lower).collect::<Vec<String>>(),
    ];
    let mixed: Vec<String> = (0..4).flat_map(|k| [lower(k), rim(k)]).collect();
    let kinds = [
        json!({"kind": {"type": "raster_finish"}, "tool": 3, "stepover": 1}),
        json!({"kind": {"type": "slope_finish"}, "tool": 3, "stepover": 1}),
    ];
    for kind in &kinds {
        for inputs in [
            json!([named(std::slice::from_ref(&upright))]),
            json!([named(&upper)]),
            json!([named(&upper), named(&under)]),
            json!([named(&mixed)]),
            json!([named(&upper), named(std::slice::from_ref(&upright))]),
        ] {
            let mut op = kind.clone();
            op["inputs"] = inputs;
            command(&mut doc, add(op));
        }
    }
    let ops = generate(&mut doc);
    let reached = reach(&doc);
    for (k, op) in ops.iter().enumerate() {
        if k % 5 == 0 {
            assert_eq!(op["state"], json!("failed"), "{op}");
            assert_eq!(
                op["error"],
                json!(
                    "The Boundary picked closes no area seen from above: pick the edges round it, or use Select Chain on one of them."
                )
            );
            continue;
        }
        assert_eq!(op["state"], json!("up_to_date"), "{op}");
        assert_reach(reached[k], 0.0, 0.02, &format!("operation {k}"));
        // Cut once, as with the upper rim alone.
        let long = |op: &Value| op["cut_length"].as_f64().unwrap();
        let alone = long(&ops[k - k % 5 + 1]);
        assert!((long(op) - alone).abs() < 0.05 * alone, "{op} of {alone}");
    }
}

#[test]
fn an_open_rim_and_a_wide_tool_are_refused_and_an_empty_area_left_out() {
    let mut doc = sloped();
    let raster = |inputs: Value, more: Value| {
        let mut op =
            json!({"kind": {"type": "raster_finish"}, "tool": 3, "stepover": 1, "inputs": inputs});
        for (k, v) in more.as_object().unwrap() {
            op[k] = v.clone();
        }
        add(op)
    };
    // The sketch's rectangle lies beside the block.
    let beside = json!({"kind": "region", "sketch": "F3", "region": R});
    command(&mut doc, raster(json!([edges(&[0, 1, 2])]), json!({})));
    command(
        &mut doc,
        raster(
            json!([edges(&[0, 1, 2, 3])]),
            json!({"tool_containment": "inside", "boundary_offset": 4.5}),
        ),
    );
    // Slope finishing cuts the surfaces only, not the bottom beside them.
    let slope = json!({"kind": {"type": "slope_finish"}});
    command(&mut doc, raster(json!([beside.clone()]), slope.clone()));
    command(
        &mut doc,
        raster(json!([beside, edges(&[0, 1, 2, 3])]), slope),
    );
    let ops = generate(&mut doc);
    for (op, why) in ops.iter().zip([
        "The edges picked as the Boundary do not close seen from above: pick the edges still missing round the area, or use Select Chain on one of them.",
        "The tool does not fit inside the Boundary: use a smaller tool, a smaller Additional Offset, or set the Tool Containment to Tool Center on Boundary.",
        "The boundary is not over the bodies.",
    ]) {
        assert_eq!(op["state"], json!("failed"), "{op}");
        assert_eq!(op["error"], json!(why));
    }
    assert_eq!(ops[3]["state"], json!("up_to_date"), "{}", ops[3]);
    assert_eq!(
        ops[3]["notes"],
        json!(["1 of the 2 areas of the Boundary have nothing to cut and are left out."])
    );
    assert_reach(
        *reach(&doc).last().unwrap(),
        0.0,
        0.02,
        "the area on the block",
    );
}

/// The rim with its corner beside `rim(0)`'s end cut off by a small edge,
/// and another at the far corner: six edges, `small(0)` between 0 and 1,
/// `small(1)` between 2 and 3.
fn chamfered() -> Document<MockKernel> {
    let doc = sloped();
    let at = |x: f64, y: f64| [x, y, top_at(x)];
    let corners = [
        (rim(0), at(10.0, 8.0), at(27.0, 8.0)),
        (small(0), at(27.0, 8.0), at(30.0, 11.0)),
        (rim(1), at(30.0, 11.0), at(30.0, 22.0)),
        (rim(2), at(30.0, 22.0), at(13.0, 22.0)),
        (small(1), at(13.0, 22.0), at(10.0, 19.0)),
        (rim(3), at(10.0, 19.0), at(10.0, 8.0)),
        // A wall edge down from the small one's end, and one along below.
        (wall(0), at(27.0, 8.0), [27.0, 8.0, 5.0]),
        (wall(1), [27.0, 8.0, 5.0], [30.0, 11.0, 5.0]),
        (wall(2), [30.0, 11.0, 5.0], at(30.0, 11.0)),
    ];
    let mut names = doc.kernel().extra_edges.borrow_mut();
    let mut curves = doc.kernel().named_curves.borrow_mut();
    for (name, start, end) in corners {
        if !names.contains(&name) {
            names.push(name.clone());
        }
        curves.insert(name, Curve3::Line { start, end });
    }
    drop((names, curves));
    doc
}

fn small(k: usize) -> String {
    format!("E{{F9:small{k}|F9:top}}")
}

fn wall(k: usize) -> String {
    format!("E{{F9:wall{k}|F9:other}}")
}

#[test]
fn the_small_edges_between_the_picks_come_by_themselves() {
    let doc = chamfered();
    let path = |picked: &[String], to: Option<String>, more: Value| {
        let mut q = json!({"query": "cam_edge_path", "setup": 1, "body": "F2.b0",
            "picked": picked, "any_height": true});
        if let Some(to) = to {
            q["to"] = json!(to);
        }
        for (k, v) in more.as_object().unwrap() {
            q[k] = v.clone();
        }
        query(&doc, q)
    };
    let clicks = json!({"small": true});
    // The corner between two long edges, on the top and not down the wall.
    let answer = path(&[rim(0)], Some(rim(1)), clicks.clone()).unwrap();
    assert_eq!(answer, json!({"edges": [small(0)], "closed": false}));
    // Beside each other: nothing between.
    let answer = path(&[rim(1)], Some(rim(2)), clicks.clone()).unwrap();
    assert_eq!(answer, json!({"edges": [], "closed": false}));
    // The third long one leaves the fourth, as long as the second, to a
    // click of its own.
    let brought = json!({"small": true, "brought": [small(0)]});
    let so_far = [rim(0), small(0), rim(1)];
    let answer = path(&so_far, Some(rim(2)), brought.clone()).unwrap();
    assert_eq!(answer, json!({"edges": [], "closed": false}));
    // The last long one brings the last small one: closed.
    let so_far = [rim(0), small(0), rim(1), rim(2)];
    let answer = path(&so_far, Some(rim(3)), brought).unwrap();
    assert_eq!(answer, json!({"edges": [small(1)], "closed": true}));
    // The first pick alone brings none.
    let answer = path(&[], Some(rim(3)), clicks.clone()).unwrap();
    assert_eq!(answer, json!({"edges": [], "closed": false}));
    // Two that lie across: the edges between are smaller, both ways round.
    let answer = path(&[rim(0)], Some(rim(2)), clicks.clone()).unwrap();
    assert_eq!(answer["edges"].as_array().unwrap().len(), 4, "{answer}");
    assert_eq!(answer["closed"], json!(true));
    // One small pick and an edge far away: long ones are not taken unasked,
    // but to order.
    let answer = path(&[small(0)], Some(small(1)), clicks).unwrap();
    assert_eq!(answer, json!({"edges": [], "closed": false}));
    let answer = path(&[small(0)], Some(small(1)), json!({})).unwrap();
    assert_eq!(answer["edges"].as_array().unwrap().len(), 2, "{answer}");
    assert_eq!(answer["closed"], json!(false));
    // Only asked whether they close.
    let answer = path(&[rim(0), rim(2)], None, json!({"small": true})).unwrap();
    assert_eq!(answer, json!({"edges": [], "closed": false}));
    // Closed on demand, from one edge even.
    let answer = path(&[rim(0), rim(2)], None, json!({})).unwrap();
    assert_eq!(answer["closed"], json!(true));
    assert_eq!(answer["edges"].as_array().unwrap().len(), 4, "{answer}");
    // Nothing of the sloping rim is level: a 2D operation finds no way.
    let level = json!({"any_height": false});
    assert_eq!(
        path(&[rim(0)], Some(rim(2)), level).unwrap_err(),
        "No edges of the body lead from the picked edges to this one: pick the edges between them."
    );
    // An edge missing for good.
    doc.kernel()
        .extra_edges
        .borrow_mut()
        .retain(|e| *e != rim(3));
    assert_eq!(
        path(&[rim(0), rim(1), rim(2)], None, json!({})).unwrap_err(),
        "No edges of the body close the picked ones: pick the edges still missing round the area."
    );
}

/// A plate 140 x 60 with a bay in its front, 20 wide, 30 deep and 10 down:
/// the two front edges, the bay's rim, and down the wall and along its mouth,
/// the bay's walls leaning in by `lean` at the floor.
fn bay(lean: f64) -> Document<MockKernel> {
    let doc = sloped();
    let (top, floor) = (14.0, 4.0);
    let (left, right) = ([60.0 + lean, 0.0, floor], [80.0 - lean, 0.0, floor]);
    let edges = [
        (front(1), [0.0, 0.0, top], [60.0, 0.0, top]),
        (front(2), [80.0, 0.0, top], [140.0, 0.0, top]),
        (round_bay(1), [60.0, 0.0, top], [60.0, 30.0, top]),
        (round_bay(2), [60.0, 30.0, top], [80.0, 30.0, top]),
        (round_bay(3), [80.0, 30.0, top], [80.0, 0.0, top]),
        (mouth(1), [60.0, 0.0, top], left),
        (mouth(2), left, right),
        (mouth(3), right, [80.0, 0.0, top]),
    ];
    let mut names = doc.kernel().extra_edges.borrow_mut();
    let mut curves = doc.kernel().named_curves.borrow_mut();
    for (name, start, end) in edges {
        names.push(name.clone());
        curves.insert(name, Curve3::Line { start, end });
    }
    drop((names, curves));
    doc
}

fn front(k: usize) -> String {
    format!("E{{F8:front{k}|F8:top}}")
}

fn round_bay(k: usize) -> String {
    format!("E{{F8:bay{k}|F8:top}}")
}

fn mouth(k: usize) -> String {
    format!("E{{F8:front{k}|F8:mouth}}")
}

/// Between the two front edges the shorter way is down the bay's leaning wall
/// and along its mouth, straight across it: it is taken, and said. An upright
/// wall is no way: the edges go round the bay, and there is nothing to say.
#[test]
fn a_way_straight_across_a_bay_is_named() {
    let (doc, upright) = (bay(2.0), bay(0.0));
    let ask = |doc: &Document<MockKernel>, picked: &[String], more: Value| {
        let mut q = json!({"query": "cam_edge_path", "setup": 1, "body": "F2.b0",
            "picked": picked, "any_height": true});
        for (k, v) in more.as_object().unwrap() {
            q[k] = v.clone();
        }
        query(doc, q).unwrap()
    };
    let sorted = |v: &Value| {
        let names = v.as_array().unwrap().iter();
        let mut names: Vec<String> = names.map(|n| n.as_str().unwrap().to_owned()).collect();
        names.sort();
        names
    };
    let down = [mouth(1), mouth(2), mouth(3)];
    let round = [round_bay(1), round_bay(2), round_bay(3)];
    // By a click, and to order.
    for small in [true, false] {
        let more = json!({"to": front(2), "small": small});
        let answer = ask(&doc, &[front(1)], more.clone());
        assert_eq!(sorted(&answer["edges"]), down, "{answer}");
        assert_eq!(sorted(&answer["across"]), down, "{answer}");
        let answer = ask(&upright, &[front(1)], more);
        assert_eq!(sorted(&answer["edges"]), round, "{answer}");
        assert!(answer.get("across").is_none(), "{answer}");
    }
    // One edge of the bay picked first: the rest of its rim comes, and there
    // is nothing to say.
    let answer = ask(
        &doc,
        &[front(1), round_bay(2)],
        json!({"to": front(2), "small": true}),
    );
    assert_eq!(sorted(&answer["edges"]), [round_bay(1), round_bay(3)]);
    assert!(answer.get("across").is_none(), "{answer}");
}

#[test]
fn a_cancel_stops_the_look_for_the_way() {
    let mut doc = bay(2.0);
    let ask = json!({"query": "cam_edge_path", "setup": 1, "body": "F2.b0",
        "picked": [front(1)], "to": front(2), "any_height": true});
    let monitor = std::sync::Arc::new(mitcad_model::RecomputeMonitor::new());
    monitor.cancel();
    doc.set_monitor(Some(monitor));
    let refused = query(&doc, ask.clone()).unwrap_err();
    assert!(refused.contains("canceled"), "{refused}");
    doc.set_monitor(None);
    assert_eq!(
        query(&doc, ask).unwrap()["edges"].as_array().unwrap().len(),
        3
    );
}

fn long(area: usize, k: usize) -> String {
    format!("E{{F7:long{area}{k}|F7:top}}")
}

fn round(area: usize, k: usize) -> String {
    format!("E{{F7:round{area}{k}|F7:top}}")
}

/// Two pockets 40 x 30 with corners of radius 4 in a level top, 10 apart:
/// `long(area, k)` and after it round the area `round(area, k)`; an edge of
/// the top leads from the first one's right side to the second one's left.
fn two_rounded_pockets() -> Document<MockKernel> {
    use std::f64::consts::FRAC_PI_2;
    let doc = sloped();
    let (top, r) = (14.0, 4.0);
    let mut edges = vec![(
        "E{F7:link|F7:top}".to_owned(),
        Curve3::Line {
            start: [140.0, 26.0, top],
            end: [150.0, 26.0, top],
        },
    )];
    for area in 0..2 {
        let (x0, y0) = (100.0 + 50.0 * area as f64, 0.0);
        let (x1, y1) = (x0 + 40.0, y0 + 30.0);
        let sides = [
            ([x0 + r, y0], [x1 - r, y0], [x1 - r, y0 + r]),
            ([x1, y0 + r], [x1, y1 - r], [x1 - r, y1 - r]),
            ([x1 - r, y1], [x0 + r, y1], [x0 + r, y1 - r]),
            ([x0, y1 - r], [x0, y0 + r], [x0 + r, y0 + r]),
        ];
        for (k, (from, to, center)) in sides.into_iter().enumerate() {
            let line = Curve3::Line {
                start: [from[0], from[1], top],
                end: [to[0], to[1], top],
            };
            let arc = Curve3::Conic {
                center: [center[0], center[1], top],
                normal: [0.0, 0.0, 1.0],
                x_axis: [1.0, 0.0, 0.0],
                major: r,
                minor: r,
                start: (k as f64 - 1.0) * FRAC_PI_2,
                end: k as f64 * FRAC_PI_2,
                closed: false,
            };
            edges.push((long(area, k), line));
            edges.push((round(area, k), arc));
        }
    }
    let mut names = doc.kernel().extra_edges.borrow_mut();
    let mut curves = doc.kernel().named_curves.borrow_mut();
    for (name, curve) in edges {
        names.push(name.clone());
        curves.insert(name, curve);
    }
    drop((names, curves));
    doc
}

/// A Pocket's area (edges level with each other): the long edges clicked one
/// after the other bring every corner, the last two with the last click, and
/// a second area is not joined to the first one, closed or open.
#[test]
fn the_last_corner_of_a_pocket_comes_and_two_areas_stay_two() {
    let doc = two_rounded_pockets();
    let click = |picked: &[String], to: String| {
        // The corners came by themselves.
        let brought: Vec<&String> = picked.iter().filter(|e| e.contains("round")).collect();
        let answer = query(
            &doc,
            json!({"query": "cam_edge_path", "setup": 1, "body": "F2.b0",
                "picked": picked, "brought": brought, "to": to, "small": true}),
        )
        .unwrap();
        let edges = answer["edges"].as_array().unwrap().iter();
        let mut edges: Vec<String> = edges.map(|e| e.as_str().unwrap().to_owned()).collect();
        edges.sort();
        (edges, answer["closed"] == json!(true))
    };
    let mut picked: Vec<String> = Vec::new();
    for area in 0..2 {
        assert_eq!(click(&picked, long(area, 0)), (vec![], false));
        picked.push(long(area, 0));
        for (k, corners) in [(1, vec![0]), (2, vec![1]), (3, vec![2, 3])] {
            let corners: Vec<String> = corners.into_iter().map(|c| round(area, c)).collect();
            assert_eq!(
                click(&picked, long(area, k)),
                (corners.clone(), k == 3),
                "area {area}, edge {k}"
            );
            picked.push(long(area, k));
            picked.extend(corners);
        }
    }
    // The first area still open where the edge between the two leads: the
    // second one closes by its own corner.
    let open = [round(0, 0), long(0, 1), round(0, 1)];
    picked.retain(|e| !open.contains(e) && *e != long(1, 3) && *e != round(1, 2));
    assert_eq!(
        click(&picked, long(1, 3)),
        (vec![round(1, 2)], false),
        "{picked:?}"
    );
    // Two long sides across from each other: both ends of the area.
    let (ends, closed) = click(&[long(0, 0)], long(0, 2));
    assert_eq!((ends.len(), closed), (6, true), "{ends:?}");
}
