// SPDX-License-Identifier: MIT
//! A part as printed (mitcad#5986, `mitcad_fea::printed`), checked by hand
//! on boxes: a bar in tension and a cantilever, solid and as printed
//! (every element infill of 20 % gyroid, or 30 % shell blended with
//! infill), against the rule of mixtures and the reference's infill law
//! `E_eff / E₀ = c ρⁿ`; a bar pulled along the build direction failing
//! first by its layer adhesion.

use mitcad_fea::printed::{
    PrintedSolid, blended, element_material, infill_law, infill_ratio, layer_safety,
    material_safety,
};
use mitcad_fea::{
    BodySetup, Constitutive, Control, Load, LoadKind, Material, Selection, SolverChoice,
    SolverSettings, StaticProblem, Support, SupportKind, Target, solve_static,
    solve_static_with_materials,
};

use crate::blocks::{block, nodes_at_x};

const E: f64 = 3000.0;
const NU: f64 = 0.35;

fn problem(mesh: mitcad_fea::Mesh) -> StaticProblem {
    StaticProblem {
        mesh,
        bodies: vec![BodySetup {
            name: "Bar".to_string(),
            material: 0,
        }],
        materials: vec![Material {
            name: "Filament".to_string(),
            youngs_modulus: Some(E),
            poisson_ratio: Some(NU),
            density: None,
            yield_strength: None,
        }],
        ..StaticProblem::default()
    }
}

fn direct() -> SolverSettings {
    SolverSettings {
        choice: SolverChoice::Direct,
        ..SolverSettings::default()
    }
}

/// A bar 40 × 10 × 10 on three symmetry planes, pulled by 50 MPa at x = 40.
fn tension() -> StaticProblem {
    let mut setup = problem(block([0.0; 3], [40.0, 10.0, 10.0], [4, 2, 2]));
    let plane = |name: &str, face| Support {
        name: name.to_string(),
        selection: Selection::faces(&[face]),
        kind: SupportKind::Frictionless,
    };
    setup.supports = vec![plane("X", 0), plane("Y", 2), plane("Z", 4)];
    setup.loads = vec![Load {
        name: "Pull".to_string(),
        kind: LoadKind::Pressure {
            faces: vec![1],
            pressure: -50.0,
        },
    }];
    setup
}

/// A cantilever 40 × 10 × 10 fixed at x = 0, 100 N down at x = 40.
fn cantilever() -> StaticProblem {
    let mut setup = problem(block([0.0; 3], [40.0, 10.0, 10.0], [8, 2, 2]));
    setup.supports = vec![Support {
        name: "Wall".to_string(),
        selection: Selection::faces(&[0]),
        kind: SupportKind::Fixed,
    }];
    setup.loads = vec![Load {
        name: "Tip".to_string(),
        kind: LoadKind::Force {
            target: Target::Faces(vec![1]),
            force: [0.0, 0.0, -100.0],
        },
    }];
    setup
}

/// The mean x displacement of the nodes at x = 40 (tension) or the mean
/// z displacement there (the cantilever).
fn end_displacement(setup: &StaticProblem, materials: Option<&[Constitutive]>, axis: usize) -> f64 {
    let solution = match materials {
        Some(materials) => {
            solve_static_with_materials(setup, materials, &direct(), &Control::none())
        }
        None => solve_static(setup, &direct(), &Control::none()),
    }
    .expect("solves");
    let end = nodes_at_x(&setup.mesh, 40.0);
    end.iter()
        .map(|&n| solution.cases[0].displacement[n][axis])
        .sum::<f64>()
        / end.len() as f64
}

fn isotropic_solid() -> PrintedSolid {
    PrintedSolid {
        modulus: E,
        modulus_z: E,
        poisson: NU,
    }
}

#[test]
fn a_solid_printed_bar_is_the_bodys_own_material() {
    let setup = tension();
    let every = vec![
        element_material(&isotropic_solid(), [0.0, 0.0, 1.0], 1.0, 0.0);
        setup.mesh.elements.len()
    ];
    let printed = end_displacement(&setup, Some(&every), 0);
    let solid = end_displacement(&setup, None, 0);
    // σ L / E = 50 · 40 / 3000.
    let by_hand = 50.0 * 40.0 / E;
    assert!((solid - by_hand).abs() < 1e-9 * by_hand, "{solid}");
    assert!((printed - by_hand).abs() < 1e-9 * by_hand, "{printed}");
}

#[test]
fn a_bar_of_infill_or_shell_and_infill_follows_the_law_and_the_rule_of_mixtures() {
    let setup = tension();
    let (gyroid, _) = infill_law("gyroid");
    let ratio = infill_ratio(gyroid, 0.2);
    assert!((ratio - 0.2f64.powf(1.5)).abs() < 1e-15);
    let count = setup.mesh.elements.len();
    // Every element infill: E · 0.2^1.5.
    let infill = vec![element_material(&isotropic_solid(), [0.0, 0.0, 1.0], 0.0, ratio); count];
    let u = end_displacement(&setup, Some(&infill), 0);
    let by_hand = 50.0 * 40.0 / (E * ratio);
    assert!(
        (u - by_hand).abs() < 1e-8 * by_hand,
        "{u} against {by_hand}"
    );
    // 30 % shell in every element: the Voigt mixture 0.3 E + 0.7 E ρⁿ.
    let mixed = vec![element_material(&isotropic_solid(), [0.0, 0.0, 1.0], 0.3, ratio); count];
    let u = end_displacement(&setup, Some(&mixed), 0);
    let by_hand = 50.0 * 40.0 / (E * blended(0.3, ratio));
    assert!(
        (u - by_hand).abs() < 1e-8 * by_hand,
        "{u} against {by_hand}"
    );
}

#[test]
fn a_cantilever_as_printed_deflects_by_the_inverse_of_its_relative_stiffness() {
    let setup = cantilever();
    let solid = end_displacement(&setup, None, 2);
    assert!(solid < 0.0);
    let (gyroid, _) = infill_law("gyroid");
    let ratio = infill_ratio(gyroid, 0.2);
    let infill = vec![
        element_material(&isotropic_solid(), [0.0, 0.0, 1.0], 0.0, ratio);
        setup.mesh.elements.len()
    ];
    let printed = end_displacement(&setup, Some(&infill), 2);
    // Linear and the same Poisson's ratio: every displacement over ρⁿ.
    assert!(
        (printed - solid / ratio).abs() < 1e-8 * (solid / ratio).abs(),
        "{printed} {solid}"
    );
    // A full shell, solid: the body's own material.
    let full = vec![
        element_material(&isotropic_solid(), [0.0, 0.0, 1.0], 1.0, ratio);
        setup.mesh.elements.len()
    ];
    let shell = end_displacement(&setup, Some(&full), 2);
    assert!((shell - solid).abs() < 1e-9 * solid.abs());
}

#[test]
fn a_bar_pulled_along_the_build_direction_fails_first_by_its_layer_adhesion() {
    // Built along x, the bar's axis: its layers are across the pull.
    let setup = tension();
    let solid = PrintedSolid {
        modulus: E,
        modulus_z: 2700.0,
        poisson: NU,
    };
    let build = [1.0, 0.0, 0.0];
    let every = vec![element_material(&solid, build, 1.0, 0.0); setup.mesh.elements.len()];
    let solution =
        solve_static_with_materials(&setup, &every, &direct(), &Control::none()).expect("solves");
    // Along the build direction the bar takes the Z modulus: σ L / E_z.
    let end = nodes_at_x(&setup.mesh, 40.0);
    let u = end
        .iter()
        .map(|&n| solution.cases[0].displacement[n][0])
        .sum::<f64>()
        / end.len() as f64;
    assert!((u - 50.0 * 40.0 / 2700.0).abs() < 1e-8, "{u}");
    // σ_t 50 · 1.1 and σ_t,z 35, τ_z 0.6 σ_t,z: 50 MPa across the layers.
    let (tensile, tensile_z) = (55.0, 35.0);
    let stress = solution.cases[0].stress[0][0];
    let material = material_safety(&stress, tensile, 1.0);
    let layers = layer_safety(&stress, build, tensile_z, 0.6 * tensile_z, 1.0);
    assert!((material - 55.0 / 50.0).abs() < 1e-6, "{material}");
    assert!((layers - 35.0 / 50.0).abs() < 1e-6, "{layers}");
    assert!(layers < 1.0 && material > 1.0, "the layers fail first");
}

/// A hollow print (0 %) is solved: the elements off its shell, here those
/// round the axis of a bar four boxes across, keep a millionth of the
/// stiffness, so that no node is loose, and as much of the strength, so that
/// they are judged by their strain and not found broken.
#[test]
fn a_hollow_print_is_solved_on_its_shell() {
    use mitcad_fea::printed::{PrintedBody, PrintedSafety, printed_materials};
    let mut setup = cantilever();
    setup.mesh = block([0.0; 3], [40.0, 10.0, 10.0], [8, 4, 4]);
    let body = PrintedBody {
        solid: isotropic_solid(),
        tensile: 55.0,
        tensile_z: 35.0,
        shear_z: 21.0,
        density: 1.2,
    };
    let (materials, printed) =
        printed_materials(&setup.mesh, &layout(1, 2, 0.0), &[body]).expect("a hollow print");
    assert!(printed.fraction.contains(&0.0));
    let solution = solve_static_with_materials(&setup, &materials, &direct(), &Control::none())
        .expect("a hollow print solves");
    let solid = end_displacement(&setup, None, 2);
    let hollow = end_displacement(&setup, Some(&materials), 2);
    assert!(hollow < solid && hollow.is_finite(), "{hollow} {solid}");
    let (_, _, lowest) = printed
        .min_safety(&setup.mesh, &solution.cases, PrintedSafety::Worst)
        .expect("a factor");
    assert!(lowest > 0.01, "{lowest}");
}

/// The same solid plastic whether the slicer calls its lines walls or 100 %
/// infill: PETG pulled along the build direction stretches by its modulus
/// across the layers, 1603 MPa (PolyMax PETG data sheet), wherever the
/// lines are, not by the 2100 MPa along them.
#[test]
fn a_core_of_full_infill_is_the_printed_solid_across_its_layers() {
    let setup = tension();
    let solid = PrintedSolid {
        modulus: 2100.0,
        modulus_z: 1603.0,
        poisson: 0.4,
    };
    let build = [1.0, 0.0, 0.0];
    for shell in [0.0, 0.2, 1.0] {
        let every = vec![element_material(&solid, build, shell, 1.0); setup.mesh.elements.len()];
        let u = end_displacement(&setup, Some(&every), 0);
        let by_hand = 50.0 * 40.0 / 1603.0;
        assert!(
            (u - by_hand).abs() < 1e-8 * by_hand,
            "{u} against {by_hand}"
        );
    }
}

fn layout(wall_loops: u32, layers: u32, infill_density: f64) -> mitcad_fea::printed::PrintLayout {
    mitcad_fea::printed::PrintLayout {
        layer_height: 0.2,
        line_width: 0.5,
        wall_loops,
        top_layers: layers,
        bottom_layers: layers,
        infill_density,
        infill_pattern: "gyroid".to_string(),
        build: [0.0, 0.0, 1.0],
    }
}

/// The shell fractions at their two ends, checked by hand on the bar 10 mm
/// across: walls of 20 lines of 0.5 mm (10 mm) take every point of every
/// element, no walls and no skins take none.
#[test]
fn shell_fractions_are_whole_or_none_at_their_ends() {
    let mesh = tension().mesh;
    let all = mitcad_fea::printed::shell_fractions(&mesh, &layout(20, 0, 0.2));
    assert!(all.iter().all(|f| (f - 1.0).abs() < 1e-12), "{all:?}");
    let none = mitcad_fea::printed::shell_fractions(&mesh, &layout(0, 0, 0.2));
    assert!(none.iter().all(|f| *f == 0.0), "{none:?}");
    // Thin walls and skins: each element of this mesh, two boxes across,
    // has corners on a side or top or bottom face (only two corners of a
    // box are off them), so each is partly in the shell; the middle of the
    // bar is not.
    let thin = mitcad_fea::printed::shell_fractions(&mesh, &layout(2, 4, 0.2));
    assert!(thin.iter().all(|f| *f > 0.0), "{thin:?}");
    assert!(thin.iter().any(|f| *f < 1.0), "{thin:?}");
}

/// The mass of a bar 100 × 20 × 10 with one wall of 0.45 mm, skins of 0.4
/// mm and 15 % infill of 1.24 g/cm³, by its boxes: the core 99.1 × 19.1 ×
/// 9.2 = 17 413.9 mm³ holds 2612.1, the shell the other 2586.1, so 6.446 g,
/// on elements of 5 mm and on ones of 10 mm, both far over the wall. With
/// the points of an element all counting alike it was 9.93 g.
#[test]
fn a_print_of_thin_walls_has_the_mass_of_its_walls_and_infill() {
    use mitcad_fea::printed::{PrintedBody, printed_materials};
    let body = PrintedBody {
        solid: isotropic_solid(),
        tensile: 55.0,
        tensile_z: 35.0,
        shear_z: 21.0,
        density: 1.24,
    };
    let mut thin = layout(1, 2, 0.15);
    thin.line_width = 0.45;
    for n in [[20, 4, 2], [10, 2, 1]] {
        let mesh = block([0.0; 3], [100.0, 20.0, 10.0], n);
        let (_, printed) = printed_materials(&mesh, &thin, &[body]).expect("a print");
        let mass = printed.mass(&mesh);
        assert!((mass / 6.446 - 1.0).abs() < 0.015, "{n:?}: {mass} g");
    }
}

/// A plate with skins of 0.8 mm pulled across its layers by 5 MPa, away
/// from its side walls: the whole force passes the 20 % infill between the
/// skins, so the layer factor is 40.5 · s / 5, s the infill's strength
/// beside the solid's, with one element through the thickness as with ten.
/// The skins' volume hid it: one element through showed 4.5 times as much.
#[test]
fn the_skins_do_not_hide_the_infill_between_them() {
    use mitcad_fea::printed::{
        PrintedBody, PrintedSafety, infill_layer_strength, printed_materials,
    };
    let body = PrintedBody {
        solid: isotropic_solid(),
        tensile: 52.3,
        tensile_z: 40.5,
        shear_z: 24.3,
        density: 1.24,
    };
    let mut plate = layout(0, 4, 0.2);
    plate.infill_pattern = "cubic".to_string();
    let by_hand = 40.5 * infill_layer_strength(infill_law("cubic").0, 0.2) / 5.0;
    for (height, through) in [(6.0, 1), (6.0, 2), (12.0, 2), (8.0, 10)] {
        let mut setup = problem(block([0.0; 3], [4.0, 4.0, height], [1, 1, through]));
        // The plate goes on beside: no strain along it.
        let plane = |name: &str, faces: &[u32]| Support {
            name: name.to_string(),
            selection: Selection::faces(faces),
            kind: SupportKind::Frictionless,
        };
        setup.supports = vec![plane("X", &[0, 1]), plane("Y", &[2, 3]), plane("Z", &[4])];
        setup.loads = vec![Load {
            name: "Pull".to_string(),
            kind: LoadKind::Pressure {
                faces: vec![5],
                pressure: -5.0,
            },
        }];
        let (materials, printed) =
            printed_materials(&setup.mesh, &plate, &[body]).expect("a print");
        let solution = solve_static_with_materials(&setup, &materials, &direct(), &Control::none())
            .expect("solved");
        let (_, _, layer) = printed
            .min_safety(&setup.mesh, &solution.cases, PrintedSafety::Layer)
            .expect("a factor");
        // Elements over the skins' thickness average the stress between them
        // and the infill: the factor comes out lower, never higher.
        let least = if through == 10 { 0.999 } else { 0.5 };
        assert!(
            layer < by_hand * 1.001 && layer > by_hand * least,
            "{height} mm, {through} through: {layer} against {by_hand}"
        );
        // Pressed, it crushes by the infill's strength as well.
        let mut pressed = setup.clone();
        if let LoadKind::Pressure { pressure, .. } = &mut pressed.loads[0].kind {
            *pressure = 5.0;
        }
        let solution =
            solve_static_with_materials(&pressed, &materials, &direct(), &Control::none())
                .expect("solved");
        let (_, _, material) = printed
            .min_safety(&setup.mesh, &solution.cases, PrintedSafety::Material)
            .expect("a factor");
        assert!(
            material < by_hand * 52.3 / 40.5 * 1.001,
            "{height} mm, {through} through: {material}"
        );
        // Ten elements through have the skins in elements of their own.
        assert_eq!(printed.coarse(&setup.mesh), through < 10);
    }
}

/// The bar pulled by 50 MPa along x at 100 % infill: every element's
/// relative factor is 1 and the solid isotropic (equal moduli), so the
/// material's safety factor is 55 / 50 at every node, the layer adhesion's
/// (layers along z, no stress across or along them) the cap of 10, the
/// mass 4000 mm³ × 1.2 g/cm³ = 4.8 g; the cache keeps the printed part.
#[test]
fn a_printed_bar_in_tension_has_its_safety_factors_and_mass() {
    use mitcad_fea::printed::{PrintedBody, PrintedSafety, printed_materials};
    let setup = tension();
    let body = PrintedBody {
        solid: PrintedSolid {
            modulus: E,
            modulus_z: E,
            poisson: NU,
        },
        tensile: 55.0,
        tensile_z: 35.0,
        shear_z: 21.0,
        density: 1.2,
    };
    let (materials, printed) =
        printed_materials(&setup.mesh, &layout(2, 4, 1.0), &[body]).expect("a print");
    assert!(printed.relative.iter().all(|r| (r - 1.0).abs() < 1e-12));
    let solution = solve_static_with_materials(&setup, &materials, &direct(), &Control::none())
        .expect("solved");
    let case = &solution.cases[0];
    for (which, expected) in [
        (PrintedSafety::Material, 55.0 / 50.0),
        (PrintedSafety::Layer, 10.0),
        (PrintedSafety::Worst, 55.0 / 50.0),
    ] {
        let values = printed.node_safety(&setup.mesh, case, which);
        assert!(
            values.iter().all(|v| (v - expected).abs() < 1e-6),
            "{which:?}: {:?}",
            values
                .iter()
                .fold((f64::MAX, f64::MIN), |(l, h), v| (l.min(*v), h.max(*v)))
        );
    }
    assert!((printed.mass(&setup.mesh) - 4.8).abs() < 1e-9);

    let stored = mitcad_fea::store::StoredResults {
        key: "printed".to_string(),
        mesh: setup.mesh.clone(),
        bodies: vec!["Bar".to_string()],
        mesh_info: String::new(),
        solution,
        eigen: None,
        thermal: None,
        nonlinear: None,
        contact: None,
        structural: None,
        topology: None,
        printed: Some(printed),
        vibration: None,
        impact: None,
    };
    let read = mitcad_fea::store::decode(&mitcad_fea::store::encode(&stored)).expect("read back");
    assert_eq!(read, stored);
}
