// SPDX-License-Identifier: MIT
//! The lightest shape (mitcad#6645) solved as a study solves it, the shape
//! meshed and analysed as a body after each round, against what the load and
//! the allowed stress σ (the yield strength over the safety factor) give:
//!
//! - a bar pulled by F over the length L in a wide block takes F·L/σ;
//! - a force F at the distance L from a wall takes 2·F·L/σ, two bars at 45°
//!   (Michell's least for a space that high), and more when the bars are not
//!   thin;
//! - a bar pulled by F that may lengthen by δ takes F·L²/(E·δ), of which its
//!   kept ends have their share;
//! - a cantilever, an L-shaped bracket and a part with two load cases: the
//!   body's lowest safety factor outside the kept regions is the wanted one.
//!
//! The voxels are 2 mm and the bodies a few voxels thick, so that each
//! search takes seconds; σ is 100 MPa.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use serde_json::{Value, json};

use mitcad_fea::topology::Role;
use mitcad_fea::topology::lightest::{Lightest, LightestEnd};
use mitcad_fea::{Control, Mesh, Stage, TopologyResult};
use mitcad_model::simulation::SimulationStudy;
use mitcad_model::simulation::problem::{BodyInput, BodyMesh};
use mitcad_model::simulation::topology::{TopologyInputs, solve_topology};
use mitcad_tetmesh::MeshControl;

use crate::mesh::{body, side, steel};

/// The voxels' side, mm, and the meshes' cells.
const H: f64 = 2.0;
/// The yield strength, MPa, and the stress it allows at the factor 2.
const YIELD: f64 = 200.0;
const ALLOWED: f64 = 100.0;
/// The faces' names in the order of their tags; the last are patches of the
/// left and the right face and what does not lie in the space's box.
const FACES: [&str; 9] = [
    "F1:left",
    "F1:right",
    "F1:front",
    "F1:back",
    "F1:bottom",
    "F1:top",
    "F1:pad_left",
    "F1:pad_right",
    "F1:inner",
];

/// A patch in the YZ plane, in cells.
struct Pad {
    y: [usize; 2],
    z: [usize; 2],
}

impl Pad {
    fn holds(&self, p: [f64; 3]) -> bool {
        let within = |v: f64, [low, high]: [usize; 2]| v > low as f64 * H && v < high as f64 * H;
        within(p[1], self.y) && within(p[2], self.z)
    }
}

/// The design space: cube cells, some left out, with patches in its ends.
struct Space<'a> {
    cells: [usize; 3],
    solid: &'a dyn Fn([usize; 3]) -> bool,
    left: Option<Pad>,
    right: Option<Pad>,
    yield_strength: f64,
}

impl Space<'_> {
    fn input(&self) -> BodyInput {
        let tag = |centre: [f64; 3], at: (usize, bool)| {
            let (axis, high) = at;
            let plane = if high {
                self.cells[axis] as f64 * H
            } else {
                0.0
            };
            if (centre[axis] - plane).abs() > 0.1 * H {
                return 8;
            }
            let on = |pad: &Option<Pad>| pad.as_ref().is_some_and(|pad| pad.holds(centre));
            match at {
                (0, false) if on(&self.left) => 6,
                (0, true) if on(&self.right) => 7,
                _ => side(at),
            }
        };
        BodyInput {
            name: "Space".to_owned(),
            material: steel(self.yield_strength),
            mesh: BodyMesh {
                // No study here names an edge.
                mesh: Mesh {
                    edges: Vec::new(),
                    ..body(self.cells, H, self.solid, &tag)
                },
                faces: FACES.iter().map(|f| f.parse().unwrap()).collect(),
                face_aliases: Vec::new(),
                edges: Vec::new(),
                vertices: Vec::new(),
            },
        }
    }
}

fn whole(cells: [usize; 3]) -> Space<'static> {
    Space {
        cells,
        solid: &|_| true,
        left: None,
        right: None,
        yield_strength: YIELD,
    }
}

/// A topology study held on `held` with the loads given, for a safety factor
/// of 2. Its first round has 80 design iterations.
fn study(held: &[&str], loads: Value, cases: Value, displacement: Option<f64>) -> SimulationStudy {
    let mut topology = json!({
        "target": "lightest",
        "min_safety_factor": 2.0,
        "voxel_size": H,
        "max_iterations": 80,
    });
    if let Some(limit) = displacement {
        topology["max_displacement"] = json!(limit);
    }
    serde_json::from_value(json!({
        "name": "Part",
        "kind": "topology",
        "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Wall", "faces": held, "type": "fixed"}],
        "loads": loads,
        "load_cases": cases,
        "topology": topology,
    }))
    .unwrap()
}

fn force(name: &str, face: &str, force: [f64; 3]) -> Value {
    json!({"name": name, "faces": [face], "type": "force", "force": force})
}

fn solve(
    study: &SimulationStudy,
    space: &Space,
    control: &Control,
) -> Result<TopologyResult, String> {
    study.check()?;
    let live = Mutex::new(None);
    let results = solve_topology(
        study,
        "key".to_owned(),
        vec![space.input()],
        String::new(),
        &TopologyInputs::default(),
        control,
        &MeshControl::new(),
        &live,
    );
    // Shown when the test fails: how the search went, body by body.
    if let Some(live) = live.lock().unwrap().as_ref() {
        for (i, body) in live.bodies.iter().enumerate() {
            eprintln!("body {}, {body}", i + 1);
        }
    }
    results.map(|results| results.topology.expect("the topology section"))
}

fn search(result: &TopologyResult) -> &Lightest {
    result.lightest.as_ref().expect("a search")
}

/// The body's volume without the kept regions, mm³.
fn free_volume(result: &TopologyResult) -> f64 {
    let kept = result.roles.iter().filter(|r| **r == Role::Solid).count();
    let found = search(result).found().expect("a body");
    found.amount - kept as f64 * H.powi(3)
}

/// `found` lies from 3 % under `exact` to `over` more.
fn within(what: &str, found: f64, exact: f64, over: f64, result: &TopologyResult) {
    let ratio = found / exact;
    assert!(
        (0.97..=1.0 + over).contains(&ratio),
        "{what}: {found:.1} mm³, exact {exact:.1} mm³ (ratio {ratio:.3}); {:?}",
        search(result)
    );
}

/// A block held and pulled at a stub on each end, as deep as the block and
/// three cells long, which is kept whole ([`pulled`]): in it the stress of the
/// hold and of the force becomes even. The stubs are a little higher than the
/// bar the force needs, as a face with rounded edges as high as the bar would
/// be pulled with more than the allowed stress.
struct Block {
    height: usize,
    stub: [usize; 2],
    depth: usize,
    solid: fn([usize; 3]) -> bool,
    /// The bar's height in cells.
    bar: f64,
}

/// The length of a block and of each of its stubs, in cells.
const LONG: usize = 18;
const STUB: usize = 3;

/// Whether the cell is not in a stub's length.
fn between([i, _, _]: [usize; 3]) -> bool {
    (STUB..LONG - STUB).contains(&i)
}

/// 28 mm high, with a bar of 18 mm.
fn high(depth: usize) -> Block {
    Block {
        height: 14,
        stub: [2, 12],
        depth,
        solid: |cell| between(cell) || (2..12).contains(&cell[1]),
        bar: 9.0,
    }
}

/// 24 mm high, with a bar of 11 mm.
fn low(depth: usize) -> Block {
    Block {
        height: 12,
        stub: [3, 9],
        depth,
        solid: |cell| between(cell) || (3..9).contains(&cell[1]),
        bar: 5.5,
    }
}

impl Block {
    fn space(&self) -> Space<'_> {
        let pad = || Pad {
            y: self.stub,
            z: [0, self.depth],
        };
        Space {
            solid: &self.solid,
            left: Some(pad()),
            right: Some(pad()),
            ..whole([LONG, self.height, self.depth])
        }
    }

    /// The cross-section of the bar the force needs, mm², and the length
    /// between the stubs, mm.
    fn bar(&self) -> (f64, f64) {
        (
            self.bar * self.depth as f64 * H * H,
            (LONG - 2 * STUB) as f64 * H,
        )
    }
}

/// The study of a [`Block`] pulled by `load`, its stubs kept: the voxels whose
/// centres lie within half a voxel's diagonal and the offset of the faces.
fn pulled(load: f64, displacement: Option<f64>) -> SimulationStudy {
    let pull = force("Pull", "F1:pad_right", [load, 0.0, 0.0]);
    let mut study = study(&["F1:pad_left"], json!([pull]), json!([]), displacement);
    study.topology.keep_offset = Some((STUB - 1) as f64 * H);
    study
}

/// The volume of the bar in a block pulled by the force that needs its
/// cross-section, with what the closed form gives.
fn pulled_bar(depth: usize) -> f64 {
    let block = high(depth);
    let (area, length) = block.bar();
    let study = pulled(ALLOWED * area, None);
    let result = solve(&study, &block.space(), &Control::none()).expect("finds a bar");
    assert!(search(&result).holds(), "{:?}", search(&result));
    // F·L/σ.
    let volume = free_volume(&result);
    within("a pulled bar", volume, area * length, 0.15, &result);
    volume
}

#[test]
fn a_pulled_bar_takes_its_force_times_its_length_over_the_stress() {
    // Twice the load beside the first: twice the volume.
    let (one, two) = std::thread::scope(|scope| {
        let one = scope.spawn(|| pulled_bar(4));
        let two = scope.spawn(|| pulled_bar(8));
        (one.join().expect("solves"), two.join().expect("solves"))
    });
    assert!(
        (two / one - 2.0).abs() <= 0.2,
        "{one:.1} mm³, twice the load {two:.1} mm³"
    );
}

#[test]
fn a_force_beside_a_wall_takes_two_bars() {
    let space = Space {
        right: Some(Pad {
            y: [9, 17],
            z: [0, 3],
        }),
        ..whole([10, 26, 3])
    };
    let load = 9.0 * ALLOWED * H * H;
    let push = force("Push", "F1:pad_right", [0.0, -load, 0.0]);
    let study = study(&["F1:left"], json!([push]), json!([]), None);
    let result = solve(&study, &space, &Control::none()).expect("finds a bracket");
    assert!(search(&result).holds(), "{:?}", search(&result));
    let exact = 2.0 * load * 10.0 * H / ALLOWED;
    let volume = free_volume(&result);
    // The closed form is of thin bars with pins at their ends. These are two
    // voxels thick and seven times as long, clamped at the wall, where they
    // also bend, and joined at the force, which takes about half as much more.
    assert!(
        volume <= 1.8 * exact,
        "{volume:.1} mm³, two bars at 45° {exact:.1} mm³; {:?}",
        search(&result)
    );
}

#[test]
fn a_displacement_takes_the_volume_of_its_stiffness() {
    let block = low(4);
    let space = Space {
        // The stress does not decide.
        yield_strength: 20.0 * YIELD,
        ..block.space()
    };
    let (area, free) = block.bar();
    let length = LONG as f64 * H;
    let load = ALLOWED * area;
    // What the bar lengthens by, its ends included.
    let limit = load * length / (210_000.0 * area);
    let study = pulled(load, Some(limit));
    let result = solve(&study, &space, &Control::none()).expect("finds a bar");
    let search = search(&result);
    let found = *search.found().expect("a body");
    assert!(
        search.holds() && found.displacement <= limit && found.factor > 10.0,
        "{search:?}"
    );
    // F·L²/(E·δ), without the share of the stubs, which are higher than the
    // bar.
    let exact = load * length * length / (210_000.0 * limit) * free / length;
    within(
        "a held displacement",
        free_volume(&result),
        exact,
        0.15,
        &result,
    );
}

/// The body's own factor: at least the wanted one and at most a tenth more.
fn has_the_wanted_factor(result: &TopologyResult) {
    let search = search(result);
    let found = search.found().expect("a body");
    assert!(search.holds(), "{search:?}");
    assert!((2.0..=2.2).contains(&found.factor), "{search:?}");
    assert!(result.volume_fraction() < 0.9, "{search:?}");
    assert!(search.message(false).starts_with("the shape holds"));
}

#[test]
fn a_cantilevers_body_has_the_wanted_factor() {
    let space = whole([16, 8, 3]);
    let push = force("Push", "F1:right", [0.0, -500.0, 0.0]);
    let study = study(&["F1:left"], json!([push]), json!([]), None);
    let result = solve(&study, &space, &Control::none()).expect("finds a shape");
    has_the_wanted_factor(&result);
}

#[test]
fn a_bent_brackets_body_has_the_wanted_factor() {
    // An upright and a foot, five cells wide each; held at the top of the
    // upright, pushed down at the end of the foot.
    let space = Space {
        solid: &|[i, j, _]| i < 5 || j < 5,
        right: Some(Pad {
            y: [0, 5],
            z: [0, 3],
        }),
        ..whole([12, 12, 3])
    };
    let push = force("Push", "F1:pad_right", [0.0, -220.0, 0.0]);
    let study = study(&["F1:back"], json!([push]), json!([]), None);
    let result = solve(&study, &space, &Control::none()).expect("finds a bracket");
    has_the_wanted_factor(&result);
}

#[test]
fn a_part_with_two_load_cases_has_the_wanted_factor_in_both() {
    let space = whole([12, 6, 3]);
    let loads = json!([
        force("Down", "F1:right", [0.0, -400.0, 0.0]),
        force("Aside", "F1:right", [0.0, 0.0, 160.0]),
    ]);
    let cases = json!([
        {"name": "Down", "loads": [["Down", 1.0]]},
        {"name": "Aside", "loads": [["Aside", 1.0]]},
    ]);
    let study = study(&["F1:left"], loads, cases, None);
    let result = solve(&study, &space, &Control::none()).expect("finds a shape");
    has_the_wanted_factor(&result);
    // A multiplier of each load case.
    let cases: Vec<&str> = search(&result)
        .buckling
        .iter()
        .map(|b| b.load_case.as_str())
        .collect();
    assert_eq!(cases, ["Down", "Aside"]);
}

#[test]
fn a_space_too_weak_is_said_with_the_factor_it_reaches() {
    let space = whole([16, 8, 3]);
    let push = force("Push", "F1:right", [0.0, -2000.0, 0.0]);
    let study = study(&["F1:left"], json!([push]), json!([]), None);
    let why = solve(&study, &space, &Control::none()).expect_err("cannot hold");
    let said = "the whole design space does not carry the loads: its lowest safety factor is ";
    let factor: f64 = why
        .split_once(said)
        .and_then(|(_, rest)| rest.split_once(" of the 2 wanted"))
        .and_then(|(factor, _)| factor.parse().ok())
        .unwrap_or_else(|| panic!("{why}"));
    // By beam theory 0.8 at the wall and 0.91 beside the kept layer.
    assert!((0.6..1.1).contains(&factor), "{why}");
}

#[test]
fn a_cancelled_search_keeps_its_design_and_does_not_say_it_holds() {
    let space = whole([16, 8, 3]);
    let push = force("Push", "F1:right", [0.0, -500.0, 0.0]);
    let study = study(&["F1:left"], json!([push]), json!([]), None);
    let cancel = AtomicBool::new(false);
    // Some iterations into the first of the five rounds.
    let progress = |stage: Stage, fraction: f64| {
        if stage == Stage::Optimise && fraction > 0.02 {
            cancel.store(true, Ordering::Relaxed);
        }
    };
    let control = Control::none()
        .with_cancel(&cancel)
        .with_progress(&progress);
    let result = solve(&study, &space, &control).expect("keeps the design");
    assert!(!result.history.is_empty() && !result.density.is_empty());
    let search = search(&result);
    assert_eq!(search.end, LightestEnd::Stopped);
    assert!(!search.holds());
    let said = search.message(false);
    assert!(
        said.starts_with("the shape is not known to hold: stopped before it was checked"),
        "{said}"
    );
}
