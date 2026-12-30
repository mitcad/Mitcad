// SPDX-License-Identifier: MIT
//! Infill Zones (mitcad#6068): zones of a body with infill densities of
//! their own, written by the 3MF export for a slicer as its modifier
//! volumes and read back by MitCad's own 3MF reader and import, counted by
//! the print's estimate and by the print settings; and Use in Print
//! Settings of a print strength study's optimised infill, whose results are
//! made up here (the optimiser is tested in `core/fea`).
//!
//! The mock kernel meshes a body as its box and measures it so.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use serde_json::{Value, json};

use mitcad_fea::mesh::TET10_EDGES;
use mitcad_fea::printed::{PrintedResults, PrintedStrength};
use mitcad_fea::store::StoredResults;
use mitcad_fea::topology::VoxelGrid;
use mitcad_fea::topology::infill::{
    InfillResults, InfillTrial, InfillZone, OUTSIDE, SHELL, TrialOutcome, UniformInfill,
};
use mitcad_fea::{Mesh, Method, StaticResult, StaticSolution, SymTensor, Tet10};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ModelError, RecomputeMonitor, SimulationResults};
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

/// A block 20 x 20 x 20 from the origin, F2.b0, that prints with 20 %
/// gyroid infill.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    // The volumes the estimates and the zones' shares are of.
    doc.kernel().physical.set(true);
    let set = |key: &str, value: Value| json!({"cmd": "set_property", "owner": "F2.b0", "set": "Print Process", "key": key, "value": value});
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            set("layer_height", json!(0.2)),
            set("extrusion_width", json!(0.45)),
            set("perimeters", json!(2)),
            set("top_solid_layers", json!(4)),
            set("bottom_solid_layers", json!(3)),
            set("fill_density", json!(20)),
            set("fill_pattern", json!("gyroid")),
        ]),
    );
    doc
}

/// A closed box as a zone of a feature's definition.
pub(super) fn zone(density: f64, low: [f64; 3], high: [f64; 3]) -> Value {
    let vertices: Vec<[f64; 3]> = (0..8)
        .map(|i| std::array::from_fn(|d| if (i >> d) & 1 == 1 { high[d] } else { low[d] }))
        .collect();
    let quads: [[u32; 4]; 6] = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let triangles: Vec<[u32; 3]> = quads
        .iter()
        .flat_map(|q| [[q[0], q[1], q[2]], [q[0], q[2], q[3]]])
        .collect();
    json!({"density": density, "vertices": vertices, "triangles": triangles})
}

/// The whole block at 10 % and a quarter of it at 50 %.
fn zones() -> Value {
    json!([
        zone(10.0, [0.0; 3], [20.0; 3]),
        zone(50.0, [0.0; 3], [10.0, 10.0, 20.0])
    ])
}

fn add_zones(doc: &mut Document<MockKernel>) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "infill_zones", "body": "F2.b0", "zones": zones()}}),
    );
    added["uid"].as_str().unwrap().to_owned()
}

fn folder(name: &str) -> PathBuf {
    mitcad_model::testing::unique_temp_dir(&format!("infill-zones-{name}"))
}

/// Exports the design to `name` with the fields `more`: the result, the
/// file and its path.
fn export(doc: &mut Document<MockKernel>, name: &str, more: Value) -> (Value, Vec<u8>, PathBuf) {
    let path = folder(name).join(name);
    let mut export = json!({"cmd": "export", "path": path.to_str().unwrap(), "bodies": ["F2.b0"]});
    for (key, value) in more.as_object().unwrap() {
        export[key] = value.clone();
    }
    let result = command(doc, export);
    let data = std::fs::read(&path).unwrap();
    (result, data, path)
}

fn file(data: &[u8], path: &str) -> String {
    let archive = mitcad_zip::Archive::new(data.to_vec()).unwrap();
    String::from_utf8(archive.read_by_name(path).unwrap()).unwrap()
}

#[test]
fn the_body_stays_and_its_print_counts_the_zones() {
    let mut doc = block();
    let estimate = json!({"query": "print_estimate", "bodies": ["F2.b0"], "infill": 0.2});
    let before = query(&doc, estimate.clone());
    let uid = add_zones(&mut doc);
    let bodies = query(&doc, json!({"query": "bodies"}));
    assert_eq!(bodies.as_array().unwrap().len(), 1);

    // A quarter at 50 %, the rest at 10 %: 20 % on average.
    let settings = query(&doc, json!({"query": "print_settings", "body": "F2.b0"}));
    let found = &settings["infill_zones"];
    assert_eq!(found["feature"], json!(uid), "{settings}");
    assert_eq!(found["zones"][1]["density"], 50.0);
    assert!((found["zones"][1]["share"].as_f64().unwrap() - 0.25).abs() < 0.01);
    assert!(
        (found["mean"].as_f64().unwrap() - 20.0).abs() < 0.5,
        "{found}"
    );
    let after = query(&doc, estimate.clone());
    let mass = |v: &Value| v["mass"].as_f64().unwrap();
    assert!((mass(&after) / mass(&before) - 1.0).abs() < 0.02);

    // Denser: heavier. The density is edited like any feature's.
    let mut denser = zones();
    denser[1]["density"] = json!(90.0);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": {"type": "infill_zones", "body": "F2.b0", "zones": denser}}),
    );
    assert!(mass(&query(&doc, estimate.clone())) > 1.1 * mass(&before));
    // Suppressed: none.
    command(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": uid, "suppressed": true}),
    );
    assert_eq!(mass(&query(&doc, estimate)), mass(&before));

    // An open mesh is refused in words.
    let mut open = zones();
    open[1]["triangles"].as_array_mut().unwrap().pop();
    let why = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "infill_zones", "body": "F2.b0", "zones": open}}),
    );
    assert!(why.contains("zone 2: its mesh is not closed"), "{why}");
}

/// Every slicer's 3MF has the zones as its modifier volumes with its own
/// density key, and MitCad's reader gives them back.
#[test]
fn the_slicers_get_the_zones_as_modifier_volumes() {
    let mut doc = block();
    add_zones(&mut doc);
    for (dialect, settings, texts) in [
        (
            "prusaslicer",
            "Metadata/Slic3r_PE_model.config",
            vec![
                "<volume firstid=\"0\" lastid=\"11\">",
                "<volume firstid=\"12\" lastid=\"23\">",
                "key=\"volume_type\" value=\"ParameterModifier\"",
                "key=\"fill_density\" value=\"10%\"",
                "<volume firstid=\"24\" lastid=\"35\">",
                "key=\"volume_type\" value=\"ParameterModifier\"",
                "key=\"fill_density\" value=\"50%\"",
            ],
        ),
        (
            "bambu_studio",
            "Metadata/model_settings.config",
            vec![
                "<part id=\"2\" subtype=\"normal_part\">",
                "<part id=\"4\" subtype=\"modifier_part\">",
                "key=\"sparse_infill_density\" value=\"10%\"",
                "<part id=\"5\" subtype=\"modifier_part\">",
                "key=\"sparse_infill_density\" value=\"50%\"",
            ],
        ),
        (
            "orcaslicer",
            "Metadata/model_settings.config",
            vec!["key=\"sparse_infill_density\" value=\"50%\""],
        ),
        (
            "qidi_studio",
            "Metadata/model_settings.config",
            vec!["key=\"sparse_infill_density\" value=\"50%\""],
        ),
        (
            "cura",
            "3D/3dmodel.model",
            vec![
                "name=\"cura:infill_mesh\" preserve=\"true\" type=\"xs:string\">True<",
                "name=\"cura:infill_mesh_order\" preserve=\"true\" type=\"xs:string\">2<",
                "name=\"cura:infill_sparse_density\" preserve=\"true\" type=\"xs:string\">50<",
                "name=\"cura:wall_line_count\" preserve=\"true\" type=\"xs:string\">0<",
            ],
        ),
    ] {
        let (_, data, _) = export(
            &mut doc,
            &format!("{dialect}.3mf"),
            json!({"dialect": dialect}),
        );
        let written = file(&data, settings);
        let mut from = 0;
        for text in texts {
            // In this order.
            let at = written[from..]
                .find(text)
                .unwrap_or_else(|| panic!("{dialect}: {text} is not in {written}"));
            from += at;
        }
        let model = mitcad_3mf::read(&data).unwrap();
        assert_eq!(model.parts.len(), 1, "{dialect}");
        assert_eq!(model.parts[0].mesh.triangles.len(), 12, "{dialect}");
        let read: Vec<(f64, f64)> = model
            .modifiers
            .iter()
            .map(|m| (m.density, m.mesh.volume().round()))
            .collect();
        assert_eq!(read, [(10.0, 8000.0), (50.0, 2000.0)], "{dialect}");
    }

    // Without a slicer: the body alone, and a warning.
    let (result, data, _) = export(&mut doc, "plain.3mf", json!({}));
    let model = mitcad_3mf::read(&data).unwrap();
    assert_eq!((model.parts.len(), model.modifiers.len()), (1, 0));
    let warnings = result["warnings"].to_string();
    assert!(warnings.contains("infill zones"), "{result}");
}

/// Sent as one part (mitcad#5564), the part has the zones of every body in
/// it, each where the design places its body.
#[test]
fn one_part_of_two_bodies_has_both_bodies_zones_in_their_places() {
    let mut doc = block();
    add_zones(&mut doc);
    // The same block in a component 40 mm along X, with one zone.
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Far", "transform": {"translation": [40, 0, 0]}}),
    );
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    let added = command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": 20, "height": 20}),
    );
    let extrude = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": added["region"]}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    let far = format!("{}.b0", extrude["uid"].as_str().unwrap());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "infill_zones", "body": far,
               "zones": [zone(30.0, [0.0; 3], [10.0; 3])]}}),
    );
    for dialect in ["prusaslicer", "bambu_studio", "cura"] {
        let (result, data, _) = export(
            &mut doc,
            &format!("one-{dialect}.3mf"),
            json!({"dialect": dialect, "bodies": ["F2.b0", far], "merge": true}),
        );
        let model = mitcad_3mf::read(&data).unwrap();
        assert_eq!(model.parts.len(), 1, "{dialect}: {result}");
        // Each zone's density, volume and lowest X in the part.
        let read: Vec<(f64, f64, f64)> = model
            .modifiers
            .iter()
            .map(|m| {
                let low = m.mesh.vertices.iter().map(|v| v[0]);
                let low = low.fold(f64::INFINITY, f64::min);
                (m.density, m.mesh.volume().round(), low.round())
            })
            .collect();
        assert_eq!(
            read,
            [
                (10.0, 8000.0, 0.0),
                (50.0, 2000.0, 0.0),
                (30.0, 1000.0, 40.0)
            ],
            "{dialect}"
        );
    }
}

#[test]
fn an_import_makes_them_the_bodys_zones_again() {
    let mut doc = block();
    add_zones(&mut doc);
    let (_, _, path) = export(&mut doc, "again.3mf", json!({"dialect": "orcaslicer"}));
    let mut other = Document::new(MockKernel::default());
    command(
        &mut other,
        json!({"cmd": "import_file", "path": path.to_str().unwrap()}),
    );
    let bodies = query(&other, json!({"query": "bodies"}));
    assert_eq!(bodies.as_array().unwrap().len(), 1, "{bodies}");
    let body = bodies[0]["uid"].as_str().unwrap();
    let settings = query(&other, json!({"query": "print_settings", "body": body}));
    let densities: Vec<f64> = settings["infill_zones"]["zones"]
        .as_array()
        .expect("the zones")
        .iter()
        .map(|z| z["density"].as_f64().unwrap())
        .collect();
    assert_eq!(densities, [10.0, 50.0]);
    // One step of the import.
    command(&mut other, json!({"cmd": "undo"}));
    let bodies = query(&other, json!({"query": "bodies"}));
    assert!(bodies.as_array().unwrap().is_empty());
}

/// Optimised results of the block on 2 mm voxels: a shell of one voxel,
/// the interior at 10 % with a block of 60 % in its middle, three wall
/// loops chosen of two to four, its layer adhesion worse than the uniform
/// infill's.
fn optimised() -> InfillResults {
    let cells = [10usize; 3];
    let mut level = vec![OUTSIDE; 1000];
    let mut dense = 0;
    for (index, k) in level.iter_mut().enumerate() {
        let at = [index % 10, index / 10 % 10, index / 100];
        let edge = at.iter().any(|&c| c == 0 || c == 9);
        let middle = at.iter().all(|c| (3..=6).contains(c));
        *k = if edge { SHELL } else { u8::from(middle) };
        dense += usize::from(middle);
    }
    let share = dense as f64 / 512.0;
    let trial = |wall_loops, outcome, compliance, layer_safety| InfillTrial {
        wall_loops,
        outcome,
        mean: 0.1 + 0.5 * share,
        mass: 4.0,
        compliance,
        iterations: 30,
        material_safety: Some(3.0),
        layer_safety,
    };
    InfillResults {
        grid: VoxelGrid {
            origin: [0.0; 3],
            size: 2.0,
            cells,
        },
        density: level
            .iter()
            .map(|k| if *k == 1 { 0.6 } else { 0.1 })
            .collect(),
        level,
        zones: vec![
            InfillZone {
                density: 0.1,
                share: 1.0 - share,
            },
            InfillZone {
                density: 0.6,
                share,
            },
        ],
        wall_loops: 3,
        trials: vec![
            trial(2, TrialOutcome::Solved, 1.1, Some(2.0)),
            trial(3, TrialOutcome::Solved, 1.0, Some(1.8)),
            trial(4, TrialOutcome::TooHeavy, 0.0, None),
        ],
        uniform: UniformInfill {
            wall_loops: 2,
            density: 0.2,
            mass: 4.0,
            compliance: 1.25,
            material_safety: Some(2.5),
            layer_safety: Some(2.1),
        },
        budget: 4.0,
        member_size: 0.9,
        filter_radius: 3.2,
        history: vec![1.3, 1.0],
        stopped: false,
        lightest: None,
    }
}

/// The block with a print strength study that optimises its infill and has
/// the made up results.
fn solved() -> Document<MockKernel> {
    solved_with(optimised())
}

fn solved_with(optimised: InfillResults) -> Document<MockKernel> {
    let mut doc = block();
    command(
        &mut doc,
        json!([
            {"cmd": "create_material", "id": "printed", "name": "Printed", "density": 1.27, "class": "plastic",
             "properties": {"youngs_modulus": 2000, "youngs_modulus_z": 1800, "poissons_ratio": 0.35,
                            "tensile_strength": 50, "tensile_strength_z": 30}},
            {"cmd": "add_simulation_study", "name": "Print", "kind": "print_strength", "bodies": ["F2.b0"],
             "materials": [{"body": "F2.b0", "material": "printed"}], "infill": {"wall_loops": [2, 4]}},
        ]),
    );
    let results = StoredResults {
        key: doc.simulation_key("Print").unwrap(),
        mesh: Mesh::default(),
        bodies: vec!["Body1".to_owned()],
        mesh_info: String::new(),
        solution: StaticSolution {
            cases: Vec::new(),
            method: Method::Direct,
            dofs: 0,
            memory: 0,
            device: String::new(),
            gpu_full: None,
        },
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: Some(PrintedResults {
            build: [0.0, 0.0, 1.0],
            fraction: Vec::new(),
            relative: Vec::new(),
            layers: Vec::new(),
            infill_density: 0.2,
            calibrated: true,
            bodies: vec![PrintedStrength {
                tensile: 50.0,
                tensile_z: 30.0,
                shear_z: 18.0,
                density: 1.27,
            }],
            infill: Vec::new(),
            optimised: Some(Box::new(optimised)),
        }),
        vibration: None,
        impact: None,
    };
    let id = doc.simulation_study("Print").unwrap().identity.id();
    doc.side_cache::<SimulationResults>()
        .put(id, Arc::new(results));
    doc
}

/// A probe says the value of the color under it, whatever is shown, the
/// infill and the printed factors too, which once said the stress there
/// (mitcad#6634). One element reaches from the middle at 60 % out into the
/// 10 % round it, every node with a stress of its own.
#[test]
fn a_probe_says_the_color_under_it_in_every_quantity() {
    let doc = solved();
    let mut results = (*doc.simulation_results("Print").expect("the results")).clone();
    let mut nodes = vec![
        [11.0, 11.0, 11.0],
        [3.0, 17.0, 3.0],
        [17.0, 3.0, 3.0],
        [3.0, 3.0, 17.0],
    ];
    for [a, b] in TET10_EDGES {
        nodes.push([0, 1, 2].map(|d| 0.5 * (nodes[a][d] + nodes[b][d])));
    }
    let tensor = |size: f64| -> [SymTensor; 10] {
        std::array::from_fn(|n| {
            let n = n as f64;
            SymTensor(
                [
                    3.0 + 0.7 * n,
                    1.0 - 0.3 * n,
                    2.0 + 0.3 * n,
                    0.5 * n,
                    0.4,
                    0.2 * n,
                ]
                .map(|v| size * v),
            )
        })
    };
    results.solution.cases = vec![StaticResult {
        load_case: "Load case 1".to_owned(),
        displacement: (0..10)
            .map(|n| [0.01, -0.02, 0.003].map(|v| v * f64::from(n)))
            .collect(),
        strain: vec![tensor(1e-4)],
        stress: vec![tensor(1.0)],
        reactions: Vec::new(),
        iterations: 0,
        applied: mitcad_fea::Applied::default(),
    }];
    let probes: Vec<Value> = nodes
        .iter()
        .enumerate()
        .map(|(n, at)| json!({"name": format!("P{n}"), "at": at}))
        .collect();
    results.mesh = Mesh {
        nodes: nodes.clone(),
        elements: vec![Tet10 {
            nodes: std::array::from_fn(|n| n),
            body: 0,
        }],
        ..Mesh::default()
    };
    let printed = results.printed.as_mut().expect("a printed part");
    printed.fraction = vec![0.4];
    printed.relative = vec![0.6];
    printed.layers = vec![Some(0.5)];
    let id = doc.simulation_study("Print").unwrap().identity.id();
    doc.side_cache::<SimulationResults>()
        .put(id, Arc::new(results));

    let field = |quantity: &str| {
        query(
            &doc,
            json!({"query": "simulation_field", "study": "Print", "quantity": quantity,
                   "scale": 0, "probes": probes}),
        )
    };
    for quantity in [
        "displacement",
        "displacement_x",
        "displacement_y",
        "displacement_z",
        "von_mises",
        "tresca",
        "max_principal",
        "mid_principal",
        "min_principal",
        "stress_xx",
        "stress_zz",
        "stress_xy",
        "strain_xx",
        "strain_zx",
        "equivalent_strain",
        "material_safety",
        "layer_safety",
        "print_safety",
        "infill_density",
        "infill_zones",
    ] {
        let answer = field(quantity);
        let points: Vec<f64> = serde_json::from_value(answer["points"].clone()).expect("points");
        let colors: Vec<f64> = serde_json::from_value(answer["values"].clone()).expect("values");
        assert_eq!(points.len(), 3 * colors.len());
        assert_eq!(colors.len(), 10, "{quantity}");
        let (low, high) = colors
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), v| {
                (low.min(*v), high.max(*v))
            });
        assert!(high > low, "{quantity} is {high} everywhere");
        for (place, color) in points.chunks(3).zip(&colors) {
            let probe = nodes
                .iter()
                .position(|node| (0..3).all(|d| (node[d] - place[d]).abs() < 1e-9))
                .expect("a node");
            let value = answer["probes"][probe]["value"]
                .as_f64()
                .unwrap_or_else(|| panic!("{quantity}: {}", answer["probes"][probe]));
            assert!(
                (value - color).abs() < 1e-9 * high.abs().max(low.abs()),
                "{quantity} at {place:?}: the probe says {value}, the color is of {color}"
            );
        }
    }
    let zones = field("infill_zones");
    assert!((zones["probes"][0]["value"].as_f64().unwrap() - 60.0).abs() < 1e-9);
    assert!((zones["probes"][1]["value"].as_f64().unwrap() - 10.0).abs() < 1e-9);
}

#[test]
fn the_results_compare_the_zones_with_the_uniform_infill() {
    let doc = solved();
    let results = query(
        &doc,
        json!({"query": "simulation_results", "study": "Print"}),
    );
    assert_eq!(results["current"], true, "{results}");
    let found = &results["printed"]["optimised"];
    assert_eq!(found["wall_loops"], 3);
    assert_eq!(found["zones"][1]["density"], 60.0);
    assert_eq!(found["zones"][1]["share"], 0.125);
    assert_eq!(found["mean_density"], 16.25);
    // 1.25 over 1.0: a quarter stiffer.
    assert!((found["stiffness_gain"].as_f64().unwrap() - 0.25).abs() < 1e-12);
    let tried = found["tried"].as_array().unwrap();
    let outcomes: Vec<(&Value, &Value)> = tried
        .iter()
        .map(|t| (&t["outcome"], &t["chosen"]))
        .collect();
    assert_eq!(
        outcomes,
        [
            (&json!("solved"), &json!(false)),
            (&json!("solved"), &json!(true)),
            (&json!("too_heavy"), &json!(false))
        ]
    );
    assert_eq!(tried[2]["stiffness"], Value::Null);
    // The layer adhesion's is lower than the uniform's: said in words.
    assert_eq!(found["lower_safety"], json!(["layer"]));
    let note = found["notes"][0].as_str().unwrap();
    assert!(note.contains("1.80 with the zones and 2.10"), "{note}");
    // The estimates of both prints.
    let estimate = &results["printed"]["optimised"]["estimate"];
    assert!(estimate["zones"]["mass"].as_f64().unwrap() > 0.0, "{found}");
    assert!(estimate["uniform"]["filament_length"].as_f64().unwrap() > 0.0);
}

#[test]
fn use_in_print_settings_is_one_step_and_keeps_the_results() {
    let mut doc = solved();
    let used = command(
        &mut doc,
        json!({"cmd": "use_simulation_infill", "name": "Print"}),
    );
    assert_eq!(
        (&used["wall_loops"], &used["replaced"]),
        (&json!(3), &json!(false))
    );
    assert_eq!(used["zones"].as_array().unwrap().len(), 2);
    let feature = used["feature"].as_str().unwrap().to_owned();
    let settings = query(&doc, json!({"query": "print_settings", "body": "F2.b0"}));
    let walls = settings["process"]["values"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["key"] == "perimeters")
        .unwrap();
    assert_eq!(walls["value"], 3);
    assert_eq!(settings["infill_zones"]["feature"], json!(feature));
    assert_eq!(settings["infill_zones"]["mean"], 16.25);
    // The study keeps the two loops its budget is of; its results are
    // still current.
    let study = &query(&doc, json!({"query": "simulation_studies"}))[0];
    assert_eq!(study["print"]["wall_loops"], 2);
    let results = query(
        &doc,
        json!({"query": "simulation_results", "study": "Print"}),
    );
    assert_eq!(results["current"], true);
    // The zones reach the slicer.
    let (_, data, _) = export(&mut doc, "used.3mf", json!({"dialect": "prusaslicer"}));
    let model = mitcad_3mf::read(&data).unwrap();
    let densities: Vec<f64> = model.modifiers.iter().map(|m| m.density).collect();
    assert_eq!(densities, [10.0, 60.0]);
    // The first holds the whole block, the second its middle of 8 mm: four
    // voxels, which the smoothing rounds all over, by at most 0.6 voxels
    // (1.2 mm) at any place.
    assert!(model.modifiers[0].mesh.volume() > 8000.0);
    let middle = model.modifiers[1].mesh.volume();
    let least = (8.0_f64 - 2.0 * 1.2).powi(3);
    assert!((least..8.0_f64.powi(3)).contains(&middle), "{middle}");

    // Again: the same feature, changed.
    let again = command(
        &mut doc,
        json!({"cmd": "use_simulation_infill", "name": "Print"}),
    );
    assert_eq!(
        (&again["feature"], &again["replaced"]),
        (&json!(feature), &json!(true))
    );

    // The first one in one undo step.
    let mut doc = solved();
    command(
        &mut doc,
        json!({"cmd": "use_simulation_infill", "name": "Print"}),
    );
    command(&mut doc, json!({"cmd": "undo"}));
    let settings = query(&doc, json!({"query": "print_settings", "body": "F2.b0"}));
    assert_eq!(settings["infill_zones"], Value::Null);
    let study = &query(&doc, json!({"query": "simulation_studies"}))[0];
    assert_eq!(study["print"]["wall_loops"], Value::Null);
}

/// One zone that fills the interior, its share a rounding over the whole as
/// kept results can have it, is taken as the whole (mitcad#7197).
#[test]
fn one_zone_of_the_whole_interior_is_used() {
    let mut found = optimised();
    found.zones.truncate(1);
    found.zones[0].share = 1.0 + f64::EPSILON;
    for level in &mut found.level {
        if *level == 1 {
            *level = 0;
        }
    }
    let mut doc = solved_with(found);
    let used = command(
        &mut doc,
        json!({"cmd": "use_simulation_infill", "name": "Print"}),
    );
    let zones = used["zones"].as_array().unwrap();
    assert_eq!(zones.len(), 1, "{used}");
    assert_eq!(zones[0]["share"], 1.0, "{used}");
}

/// Cancelled while its zones are built, after the print settings were set
/// in steps of their own: the design, its Undo and its Redo are as they
/// were (mitcad#6473).
#[test]
fn use_in_print_settings_cancelled_at_its_zones_leaves_the_design_as_it_was() {
    let use_it = json!({"cmd": "use_simulation_infill", "name": "Print"});
    let zones = command(&mut solved(), use_it)["feature"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap();
    let mut doc = solved();
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "F2.b0", "set": "Print Process", "key": "perimeters", "value": 5}),
    );
    command(&mut doc, json!({"cmd": "undo"}));
    let as_it_is = |doc: &Document<MockKernel>| {
        (
            doc.to_json(),
            doc.revision(),
            doc.undo_depth(),
            doc.undo_label().map(str::to_owned),
            doc.redo_label().map(str::to_owned),
        )
    };
    let before = as_it_is(&doc);
    assert!(before.4.is_some(), "a step to redo");
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.limit_evaluations([(zones, Duration::ZERO)]);
    doc.set_monitor(Some(monitor.clone()));
    assert_eq!(
        doc.use_simulation_infill("Print").unwrap_err(),
        ModelError::Cancelled
    );
    assert!(monitor.is_cancelled());
    assert_eq!(as_it_is(&doc), before);
}

#[test]
fn what_cannot_be_optimised_or_used_is_said_in_words() {
    let mut doc = solved();
    // Changed since: no current results.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Print", "infill": {"levels": 4}}),
    );
    let why = refused(
        &mut doc,
        json!({"cmd": "use_simulation_infill", "name": "Print"}),
    );
    assert!(why.contains("no current results"), "{why}");
    // Off again.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Print", "infill": false}),
    );
    let why = refused(
        &mut doc,
        json!({"cmd": "use_simulation_infill", "name": "Print"}),
    );
    assert!(why.contains("does not optimize its infill"), "{why}");
    // Gravity, and a target above the highest density.
    command(
        &mut doc,
        json!({"cmd": "edit_simulation_study", "name": "Print", "infill": {"target": 80},
               "loads": [{"name": "Weight", "type": "gravity"}]}),
    );
    let check = query(&doc, json!({"query": "simulation_check", "study": "Print"}));
    let problems = check["problems"].to_string();
    assert!(problems.contains("takes no gravity"), "{problems}");
    assert!(problems.contains("the target infill 80 %"), "{problems}");
    // Another kind of study has none.
    let why = refused(
        &mut doc,
        json!({"cmd": "add_simulation_study", "bodies": ["F2.b0"], "infill": true}),
    );
    assert!(
        why.contains("only a print strength study optimizes its infill"),
        "{why}"
    );
}
