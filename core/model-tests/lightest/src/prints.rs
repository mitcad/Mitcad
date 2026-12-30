// SPDX-License-Identifier: MIT
//! The lightest print (mitcad#6645) of a bar 30 × 10 × 10 mm with one wall
//! loop, analysed as a print strength study analyses it: bent, it holds both
//! safety factors with no more plastic than the lightest infill of one
//! density that does (found by halving here), denser where the bending is;
//! pulled across its layers, their adhesion decides; held to a displacement,
//! it moves no further; and what is said when nothing allowed holds or the
//! least allowed already does.
//!
//! Every load is what the bar printed with 40 % infill carries at the
//! wanted factor, so that the lightest infill lies within 10 and 70 %
//! whatever the mesh makes of the clamped end.

use mitcad_fea::printed::{
    PrintLayout, PrintedBody, PrintedSafety, PrintedSolid, SAFETY_CAP, element_infills, infill_law,
    zoned_materials,
};
use mitcad_fea::topology::infill::lightest::{AnalysedPrint, optimise_lightest_infill};
use mitcad_fea::topology::infill::{InfillResults, InfillSettings, PrintToCheck, SHELL};
use mitcad_fea::topology::lightest::{Found, Lightest, LightestEnd, Wanted};
use mitcad_fea::{
    BodySetup, Control, FeaError, Load, LoadKind, Selection, SolverSettings, StaticProblem,
    Support, SupportKind, Target, solve_static_with_materials,
};

use crate::mesh::{body as cells, side, steel};

const WANTED: f64 = 2.0;
/// The infill whose bar carries the loads at the wanted factor.
const CARRIES: f64 = 0.4;
/// The meshes' cells, mm.
const H: f64 = 2.5;

fn plastic() -> PrintedBody {
    PrintedBody {
        solid: PrintedSolid {
            modulus: 3000.0,
            modulus_z: 3000.0,
            poisson: 0.3,
        },
        tensile: 50.0,
        tensile_z: 25.0,
        shear_z: 15.0,
        density: 1.2,
    }
}

/// One wall loop of 0.5 mm, two layers of 0.25 mm on top and bottom.
fn layout(infill: f64) -> PrintLayout {
    PrintLayout {
        layer_height: 0.25,
        line_width: 0.5,
        wall_loops: 1,
        top_layers: 2,
        bottom_layers: 2,
        infill_density: infill,
        infill_pattern: "gyroid".to_owned(),
        build: [0.0, 0.0, 1.0],
    }
}

fn support(name: &str, face: u32, kind: SupportKind) -> Support {
    Support {
        name: name.to_owned(),
        selection: Selection::faces(&[face]),
        kind,
    }
}

/// A bar of `n` cells with `force` on its face `face`.
fn bar(n: [usize; 3], supports: Vec<Support>, face: u32, force: [f64; 3]) -> StaticProblem {
    StaticProblem {
        mesh: cells(n, H, &|_| true, &|_, at| side(at)),
        bodies: vec![BodySetup {
            name: "Bar".to_owned(),
            material: 0,
        }],
        materials: vec![steel(1e4)],
        supports,
        loads: vec![Load {
            name: "Force".to_owned(),
            kind: LoadKind::Force {
                target: Target::Faces(vec![face]),
                force,
            },
        }],
        ..StaticProblem::default()
    }
}

/// Fixed at one end and pushed down at the other, printed lying.
fn bent(force: f64) -> StaticProblem {
    let wall = support("Wall", 0, SupportKind::Fixed);
    bar([12, 4, 4], vec![wall], 1, [0.0, 0.0, -force])
}

/// Printed standing and pulled up, free to contract.
fn pulled(force: f64) -> StaticProblem {
    let supports = [0, 2, 4]
        .map(|face| support("Plane", face, SupportKind::Frictionless))
        .to_vec();
    bar([4, 4, 12], supports, 5, [0.0, 0.0, force])
}

/// The print's lowest factors and how far its loaded face (`face`) moves.
fn analyse(
    problem: &StaticProblem,
    face: u32,
    print: &PrintToCheck,
) -> Result<AnalysedPrint<()>, FeaError> {
    let mesh = &problem.mesh;
    let (law, _) = infill_law(&print.layout.infill_pattern);
    let infills = print.field.map_or_else(Vec::new, |field| {
        element_infills(mesh, law, &|p| field.at(p))
    });
    let (materials, printed) =
        zoned_materials(mesh, print.layout, &[plastic()], &infills).map_err(FeaError::Setup)?;
    let solution = solve_static_with_materials(
        problem,
        &materials,
        &SolverSettings::default(),
        &Control::none(),
    )?;
    let lowest = |which| {
        printed
            .min_safety(mesh, &solution.cases, which)
            .map_or(SAFETY_CAP, |(_, _, value)| value)
    };
    let moved = &solution.cases[0].displacement;
    let displacement = mesh
        .faces
        .iter()
        .filter(|f| f.face == face)
        .flat_map(|f| mitcad_fea::mesh::TET10_FACES[f.local].map(|k| (f.element, k)))
        .map(|(element, k)| {
            let u = moved[mesh.elements[element].nodes[k]];
            (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt()
        })
        .fold(0.0, f64::max);
    Ok(AnalysedPrint {
        found: Found {
            amount: 0.0,
            factor: lowest(PrintedSafety::Material),
            layer_factor: Some(lowest(PrintedSafety::Layer)),
            kept_factor: None,
            displacement,
        },
        factors: printed.lowest_by_node(mesh, &solution.cases),
        kept: (),
    })
}

/// The bar printed with one infill everywhere.
fn uniform(problem: &StaticProblem, face: u32, infill: f64) -> Found {
    let print = PrintToCheck {
        layout: &layout(infill),
        field: None,
        leading: false,
    };
    analyse(problem, face, &print).expect("analyses").found
}

/// The force that the print with [`CARRIES`] infill carries at the wanted
/// factor: the factors go as one over the force, up to their cap.
fn carried(of: &dyn Fn(f64) -> StaticProblem, face: u32) -> f64 {
    let mut force = 10.0;
    loop {
        let factor = uniform(&of(force), face, CARRIES).lowest();
        if factor < 0.9 * SAFETY_CAP {
            return force * factor / WANTED;
        }
        force *= 4.0;
        assert!(force < 1e5, "the bar breaks at some load");
    }
}

/// The lightest print of `problem` with one wall loop; the study's own
/// print has 20 % infill.
fn lightest(
    problem: &StaticProblem,
    face: u32,
    max_displacement: Option<f64>,
) -> Result<InfillResults, FeaError> {
    let layout = layout(0.2);
    let settings = InfillSettings {
        wall_loops: [1, 1],
        voxel_size: Some(2.0),
        max_iterations: 30,
        lightest: Some(Wanted {
            safety_factor: WANTED,
            max_displacement,
        }),
        ..InfillSettings::of(&layout)
    };
    let mut analyser = |print: &PrintToCheck| analyse(problem, face, print);
    optimise_lightest_infill(
        problem,
        &layout,
        &plastic(),
        &settings,
        &Control::none(),
        &mut analyser,
        &|_| {},
    )
    .map(|(results, ())| results)
}

fn search(results: &InfillResults) -> &Lightest {
    &results.lightest.as_ref().expect("a search").search
}

/// The least infill of one density, 10 to 70 %, with which `holds` is true,
/// by halving, and the whole print's mass with it: it goes as the density,
/// which two prints of one density with the same shell give.
fn lightest_uniform(results: &InfillResults, holds: &dyn Fn(f64) -> bool) -> (f64, f64) {
    let (mut low, mut high) = (0.1, 0.7);
    assert!(!holds(low) && holds(high), "between the ends");
    while high - low > 0.004 {
        let middle = 0.5 * (low + high);
        if holds(middle) {
            high = middle;
        } else {
            low = middle;
        }
    }
    let own = &results.lightest.as_ref().expect("a search").own;
    let other = &results.uniform;
    assert_eq!(own.wall_loops, other.wall_loops);
    let slope = (other.mass - own.mass) / (other.density - own.density);
    (high, own.mass + slope * (high - own.density))
}

#[test]
fn a_bent_bar_holds_with_less_than_any_uniform_infill() {
    let force = carried(&bent, 1);
    let problem = bent(force);
    let results = lightest(&problem, 1, None).expect("finds a print");
    let search = search(&results);
    let found = search.found().expect("a print");
    // Both factors on the analysis as printed.
    assert!(search.holds(), "{search:?}");
    assert!(found.factor >= WANTED, "{search:?}");
    assert!(
        found.layer_factor.is_some_and(|l| l >= WANTED),
        "{search:?}"
    );
    let (density, mass) = lightest_uniform(&results, &|infill| {
        uniform(&problem, 1, infill).lowest() >= WANTED
    });
    assert!(
        found.amount <= 1.01 * mass,
        "{} g, {mass} g with {density} everywhere; {search:?}",
        found.amount
    );
    assert!(found.amount <= results.uniform.mass * (1.0 + 1e-9));
    // Denser in the half beside the wall.
    let grid = &results.grid;
    let half = grid.cells[0] / 2;
    let mean = |root: bool| {
        let inside: Vec<f64> = (0..results.level.len())
            .filter(|&c| results.level[c] < SHELL && (grid.cell_coords(c)[0] < half) == root)
            .map(|c| results.zones[usize::from(results.level[c])].density)
            .collect();
        inside.iter().sum::<f64>() / inside.len() as f64
    };
    let (root, tip) = (mean(true), mean(false));
    assert!(
        root > 1.05 * tip,
        "{root} at the root, {tip} at the tip; {:?} {search:?}",
        results.zones
    );
}

#[test]
fn a_pull_across_the_layers_is_decided_by_their_adhesion() {
    let force = carried(&pulled, 5);
    let results = lightest(&pulled(force), 5, None).expect("finds a print");
    let search = search(&results);
    let found = search.found().expect("a print");
    assert!(search.holds(), "{search:?}");
    let layers = found.layer_factor.expect("the layers' factor");
    assert!(layers < found.factor, "{search:?}");
    assert!((WANTED..=1.1 * WANTED).contains(&layers), "{search:?}");
}

#[test]
fn a_print_held_to_a_displacement_moves_no_further() {
    // Loads that the strength carries four times over; the face may move as
    // far as with 40 % infill.
    let problem = bent(0.25 * carried(&bent, 1));
    let limit = uniform(&problem, 1, CARRIES).displacement;
    let results = lightest(&problem, 1, Some(limit)).expect("finds a print");
    let search = search(&results);
    let found = search.found().expect("a print");
    assert!(search.holds() && found.lowest() > WANTED, "{search:?}");
    assert!(
        (0.9 * limit..=limit).contains(&found.displacement),
        "{limit} mm; {search:?}"
    );
    let (density, mass) = lightest_uniform(&results, &|infill| {
        uniform(&problem, 1, infill).displacement <= limit
    });
    assert!(
        found.amount <= 1.01 * mass,
        "{} g, {mass} g with {density} everywhere; {search:?}",
        found.amount
    );
}

#[test]
fn what_no_print_allowed_carries_is_said_with_the_factor_it_reaches() {
    // Ten times what 40 % carries: 70 % is less than three times as strong.
    let problem = bent(10.0 * carried(&bent, 1));
    let reached = uniform(&problem, 1, 0.7).lowest();
    let why = lightest(&problem, 1, None)
        .expect_err("cannot hold")
        .to_string();
    let factor: f64 = why
        .split_once(
            "the densest print allowed does not carry the loads: its lowest safety factor is ",
        )
        .and_then(|(_, rest)| rest.split_once(" of the 2 wanted"))
        .and_then(|(factor, _)| factor.parse().ok())
        .unwrap_or_else(|| panic!("{why}"));
    assert!((factor / reached - 1.0).abs() < 0.02, "{why}, {reached}");
}

#[test]
fn the_least_print_allowed_that_already_holds_is_said() {
    let problem = bent(0.1 * carried(&bent, 1));
    let results = lightest(&problem, 1, None).expect("finds a print");
    let search = search(&results);
    assert_eq!(search.end, LightestEnd::Least, "{search:?}");
    assert!(search.holds());
    assert_eq!(results.zones.len(), 1);
    assert_eq!(results.zones[0].density, 0.1);
    // The whole interior, not a rounding more: the design takes no more.
    assert_eq!(results.zones[0].share, 1.0);
    let said = search.message(true);
    assert!(
        said.starts_with("the lowest infill with the fewest wall loops already holds"),
        "{said}"
    );
}
