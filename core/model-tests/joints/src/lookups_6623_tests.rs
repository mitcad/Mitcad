// SPDX-License-Identifier: MIT
//! A joint drag's step and a played explode's frame read each occurrence a
//! few times (mitcad#6623): the application asks for one at every mouse
//! move and every frame. The count is the assembly's operation counter
//! ([`Assembly::lookups`]), which counts every occurrence for a search of
//! the whole list; searched for each occurrence placed, as before, four
//! times the components made sixteen times the reads.
//!
//! A Machine placed in the root holds units, each with a block of its own
//! inside and Flexible, and a Slide with a Tip on it that a slider joint
//! lets move along x.
//!
//! [`Assembly::lookups`]: mitcad_model::assembly::Assembly::lookups

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::assembly::Flex;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

/// The two sizes compared: four times the units.
const FEW: usize = 40;
const MANY: usize = 4 * FEW;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

struct Machine {
    doc: Document<MockKernel>,
    machine: OccurrenceUid,
    units: Vec<OccurrenceUid>,
    block: OccurrenceUid,
    slide: OccurrenceUid,
    tip: OccurrenceUid,
}

fn machine(count: usize) -> Machine {
    let mut doc = Document::new(MockKernel::default());
    let at = |x: f64, y: f64, z: f64| Transform::translation([x, y, z]);
    let (whole, machine) = doc
        .create_component(Some("Machine"), at(0.0, 0.0, 100.0), true)
        .unwrap();
    let (unit, first) = doc
        .create_component(Some("Unit"), at(0.0, 0.0, 0.0), true)
        .unwrap();
    let (_, block) = doc
        .create_component(Some("Block"), at(0.0, 3.0, 0.0), true)
        .unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 5, "width": 5, "height": 5, "operation": "new_body"}}),
    );
    doc.activate_component(whole).unwrap();
    let (_, slide) = doc
        .create_component(Some("Slide"), at(0.0, 50.0, 0.0), true)
        .unwrap();
    let (_, tip) = doc
        .create_component(Some("Tip"), at(0.0, 0.0, 7.0), false)
        .unwrap();
    doc.activate_component(whole).unwrap();
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Slide:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 50, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // The other units in one command. Grounded, so that the solver has only
    // the Slide to move.
    let units = doc
        .apply(|state| {
            let mut units = vec![first];
            for k in 1..count {
                units.push(
                    state
                        .assembly
                        .place(unit, whole, at(20.0 * k as f64, 0.0, 0.0)),
                );
            }
            for o in &units {
                let placed = state.assembly.occurrence_mut(*o).expect("placed");
                placed.grounded = true;
                placed.flexible = Some(Flex::default());
            }
            Ok(("Place Units".to_owned(), units))
        })
        .unwrap();
    Machine {
        doc,
        machine,
        units,
        block,
        slide,
        tip,
    }
}

fn text(path: &[OccurrenceUid]) -> String {
    let uids: Vec<String> = path.iter().map(ToString::to_string).collect();
    uids.join("/")
}

/// The answer to a query and how many occurrences its lookups read.
fn counted(doc: &Document<MockKernel>, asked: Value) -> (Value, u64) {
    let before = doc.assembly().lookups();
    let answer = query(doc, asked);
    (answer, doc.assembly().lookups() - before)
}

/// Each placement listed is the path's own in the design moved by its
/// `move`, every path of `wanted` once and no other.
fn assert_placed(m: &Machine, listed: &Value, wanted: &[(Vec<OccurrenceUid>, Vec3)]) {
    let listed = listed.as_array().unwrap();
    assert_eq!(listed.len(), wanted.len(), "{listed:?}");
    for (path, by) in wanted {
        let name = text(path);
        let entry = listed
            .iter()
            .find(|entry| entry["path"] == name)
            .unwrap_or_else(|| panic!("no placement of {name}"));
        let shown: Vec<Vec<f64>> = serde_json::from_value(entry["transform"].clone()).unwrap();
        let own = m.doc.path_transform(path);
        let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert!(
            (0..3).all(|r| {
                (0..3).all(|c| near(shown[r][c], own.linear[r][c]))
                    && near(shown[r][3], own.translation[r] + by[r])
            }),
            "{name}: {shown:?} is not {own:?} moved by {by:?}"
        );
    }
}

/// Four times the components, about four times the reads; the square would
/// be sixteen times.
fn assert_grows_with_the_components(what: &str, few: u64, many: u64) {
    println!("{what}: {few} occurrences read for {FEW} units, {many} for {MANY}");
    assert!(few > 0, "{what}: nothing counted");
    assert!(
        many <= 6 * few,
        "{what}: {few} occurrences read for {FEW} units, {many} for {MANY}"
    );
}

#[test]
fn a_joint_drag_step_reads_each_occurrence_a_few_times() {
    let step = |count: usize| {
        let m = machine(count);
        let path = [m.machine, m.slide];
        let from = m.doc.placement(m.slide).unwrap().translation;
        let (dragged, reads) = counted(
            &m.doc,
            json!({"query": "joint_drag", "occurrence": text(&path),
                   "target": [from[0] + 25.0, from[1], from[2]]}),
        );
        // The Slide moves along its joint, the Tip with it, nothing else.
        let by = [25.0, 0.0, 0.0];
        assert_placed(
            &m,
            &dragged["design"],
            &[(path.to_vec(), by), (vec![m.machine, m.slide, m.tip], by)],
        );
        reads
    };
    assert_grows_with_the_components("a drag step", step(FEW), step(MANY));
}

#[test]
fn an_explode_frame_reads_each_occurrence_a_few_times() {
    let frame = |count: usize| {
        let mut m = machine(count);
        let units: Vec<String> = m.units.iter().map(ToString::to_string).collect();
        run(
            &mut m.doc,
            json!({"cmd": "add_explode_view", "name": "Apart", "component": "Machine",
                   "steps": [{"occurrences": units, "distance": 10, "direction": "z"}]}),
        );
        let (shown, reads) = counted(
            &m.doc,
            json!({"query": "explode_view", "name": "Apart", "placements": true}),
        );
        assert_eq!(shown["warnings"], json!([]));
        // Every unit 10 up, and the block inside it with it.
        let up = [0.0, 0.0, 10.0];
        let wanted: Vec<(Vec<OccurrenceUid>, Vec3)> = m
            .units
            .iter()
            .flat_map(|unit| {
                [
                    (vec![m.machine, *unit], up),
                    (vec![m.machine, *unit, m.block], up),
                ]
            })
            .collect();
        assert_placed(&m, &shown["placements"], &wanted);
        assert_eq!(shown["body_placements"], json!([]));
        assert_eq!(shown["design_trails"].as_array().unwrap().len(), count);

        // The frame's two parts from one walk are what each gives alone.
        let alone = m.doc.explode_state("Apart", None).unwrap();
        let (state, placed) = m.doc.explode_frame("Apart", None).unwrap();
        assert_eq!(state, alone);
        assert_eq!(placed, m.doc.explode_placements(&alone));
        reads
    };
    assert_grows_with_the_components("an explode frame", frame(FEW), frame(MANY));
}
