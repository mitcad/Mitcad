// SPDX-License-Identifier: MIT
//! Fatigue by hand calculation (mitcad#6150): the estimated curve and the
//! factors against Shigley's worked solutions, each mean stress line, Miner's
//! sum of small and large cycles, events that take turns and the examples of
//! ASTM E1049.

use super::*;
use crate::analysis::{StaticResult, StaticSolution};
use crate::applied::Applied;
use crate::mesh::{Mesh, Tet10};
use crate::solver::Method;
use crate::tensor::SymTensor;

#[track_caller]
fn close(found: f64, wanted: f64, share: f64) {
    assert!(
        (found - wanted).abs() <= share * wanted.abs(),
        "{found} is not {wanted}"
    );
}

/// One element with the same stress all over in each load case.
fn block(stresses: &[SymTensor]) -> (Mesh, StaticSolution) {
    let corners = [[0.0; 3], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut nodes = corners.to_vec();
    for (a, b) in [(0, 1), (1, 2), (0, 2), (0, 3), (1, 3), (2, 3)] {
        nodes.push([0, 1, 2].map(|k| 0.5 * (corners[a][k] + corners[b][k])));
    }
    let mesh = Mesh {
        nodes,
        elements: vec![Tet10 {
            nodes: [0, 1, 2, 3, 4, 5, 6, 7, 8, 9],
            body: 0,
        }],
        ..Mesh::default()
    };
    let cases = stresses
        .iter()
        .enumerate()
        .map(|(index, stress)| StaticResult {
            load_case: format!("Case {index}"),
            displacement: vec![[0.0; 3]; 10],
            strain: vec![[SymTensor::default(); 10]],
            stress: vec![[*stress; 10]],
            reactions: Vec::new(),
            iterations: 0,
            applied: Applied::default(),
        })
        .collect();
    let solution = StaticSolution {
        cases,
        method: Method::Direct,
        dofs: 0,
        memory: 0,
        device: String::new(),
        gpu_full: None,
    };
    (mesh, solution)
}

fn pull(stress: f64) -> SymTensor {
    SymTensor([stress, 0.0, 0.0, 0.0, 0.0, 0.0])
}

fn shear(stress: f64) -> SymTensor {
    SymTensor([0.0, 0.0, 0.0, stress, 0.0, 0.0])
}

fn body(curve: PartCurve, notch: f64) -> BodyFatigue {
    BodyFatigue {
        curve,
        notch,
        tensile: 600.0,
        yielding: 400.0,
    }
}

fn cycle(cycles: f64, amplitude: f64, mean: f64) -> FatigueEvent {
    FatigueEvent {
        cycles,
        load: EventLoad::Case {
            case: 0,
            parts: vec![CyclePart {
                amplitude,
                mean,
                count: 1.0,
            }],
        },
    }
}

fn worst(
    stresses: &[SymTensor],
    body: &BodyFatigue,
    events: &[FatigueEvent],
    criterion: Criterion,
    mean: MeanStress,
) -> BodyWorst {
    let (mesh, solution) = block(stresses);
    let settings = FatigueSettings { criterion, mean };
    let field = evaluate(
        &mesh,
        &solution,
        std::slice::from_ref(body),
        events,
        settings,
        None,
    )
    .unwrap();
    assert_eq!(field.damage.len(), mesh.nodes.len());
    field.bodies[0].clone().unwrap()
}

/// A made-up curve with round numbers: 400 MPa at 10³ cycles, 200 MPa at
/// 10⁶, its endurance limit.
fn round_curve() -> SnCurve {
    SnCurve::new(vec![[1e3, 400.0], [1e6, 200.0]], Some(200.0)).unwrap()
}

#[test]
fn the_estimated_curve_gives_the_books_lives() {
    // Problem 6-4: Sut 1600 MPa, 900 MPa reversed: 46 400 cycles.
    let strong = SnCurve::estimated_steel(1600.0).unwrap();
    assert!(strong.estimated());
    assert_eq!(strong.limit(), Some(700.0));
    close(strong.specimen().life(900.0), 46_400.0, 0.01);
    // Problem 6-6: Sut 1100 MPa: 624 MPa at 150 000 cycles.
    close(
        SnCurve::estimated_steel(1100.0)
            .unwrap()
            .specimen()
            .strength(150_000.0),
        624.0,
        0.01,
    );
    // Under a thousand cycles (problem 6-7, Sut 150 kpsi, f 0.80): 123 kpsi
    // at 500 cycles.
    let share = thousand(150.0 * 6.894_757);
    close(
        SnCurve::estimated_steel(150.0 * 6.894_757)
            .unwrap()
            .specimen()
            .strength(500.0),
        150.0 * 6.894_757 * 500f64.powf(share.log10() / 3.0),
        1e-9,
    );
    close(share, 0.80, 0.01);
    assert!(SnCurve::estimated_steel(0.0).is_err());
    // A measured endurance limit takes the estimated one's place.
    let known = SnCurve::estimated_with(1000.0, 420.0).unwrap();
    assert_eq!((known.limit(), known.estimated()), (Some(420.0), true));
    assert!(SnCurve::estimated_with(1000.0, 950.0).is_err());
}

fn thousand(tensile: f64) -> f64 {
    curve::thousand_cycle_share(tensile)
}

#[test]
fn the_factors_are_the_books_and_the_more_careful_edition() {
    // The 11th edition's solutions: ground at 1020 MPa 0.868, machined at
    // 570 MPa 0.767, hot rolled at 770 MPa 0.51.
    close(Finish::Ground.factor(1020.0), 0.868, 2e-3);
    close(Finish::Machined.factor(570.0), 0.767, 2e-3);
    close(Finish::HotRolled.factor(770.0), 0.489, 2e-3); // the 10th edition's, lower
    close(Finish::AsForged.factor(1000.0), 0.2818, 2e-3); // the 10th's again
    assert_eq!(Finish::Polished.factor(500.0), 1.0);
    // Never above the specimen.
    assert_eq!(Finish::Ground.factor(50.0), 1.0);
    close(curve::size_factor(25.0), 0.879, 2e-3);
    close(curve::size_factor(100.0), 1.51 * 100f64.powf(-0.157), 1e-12);
    assert_eq!(curve::size_factor(5.0), 1.0);
    for (reliability, factor) in [
        (Reliability::P50, 1.0),
        (Reliability::P90, 0.897),
        (Reliability::P95, 0.868),
        (Reliability::P99, 0.814),
        (Reliability::P999, 0.753),
        (Reliability::P9999, 0.702),
    ] {
        close(reliability.factor(), factor, 1e-3);
    }
    let mut factors = PartFactors::none();
    factors.loading = Loading::Torsion;
    factors.diameter = Some(25.0);
    assert_eq!(factors.values(500.0, true).loading, 1.0);
    assert_eq!(factors.values(500.0, false).loading, 0.59);
    close(factors.values(500.0, true).size, 0.879, 2e-3);
    factors.loading = Loading::Axial;
    assert_eq!(factors.values(500.0, true).loading, 0.85);
    assert_eq!(factors.values(500.0, true).size, 1.0);
}

/// Problem 6-12: a shaft of 68 kpsi steel, twisted one way and the other to a
/// shear stress of 23.6 kpsi, with an endurance limit of 14.4 kpsi in shear:
/// 38 500 cycles, on a line from the strength in shear (Eq. 6-58).
#[test]
fn a_twisted_shaft_lives_as_the_book_says() {
    let kpsi = 6.894_757;
    let twisted = PartFactors {
        loading: Loading::Torsion,
        ..PartFactors::none()
    };
    let mut factors = twisted.values(68.0 * kpsi, false);
    factors.finish = 14.4 / (34.0 * factors.loading);
    let curve = SnCurve::estimated_steel(68.0 * kpsi).unwrap();
    let part = curve.part(&factors);
    close(part.limit().unwrap(), 14.4 * kpsi, 1e-9);
    close(part.life(23.6 * kpsi), 38_500.0, 0.02);
    close(part.strength(1e3), 0.67 * 0.9 * 68.0 * kpsi, 1e-9);
    // By von Mises the shear stress already counts for more, and the
    // strengths are those in a pull.
    let factors = twisted.values(68.0 * kpsi, true);
    assert_eq!(factors.strengths(), [1.0, 1.0]);
    close(curve.part(&factors).strength(1e3), 0.9 * 68.0 * kpsi, 1e-9);
}

/// Problem 6-10: a machined 25 mm bar of 570 MPa steel in bending, 317.8 MPa
/// reversed: Se 192 MPa, safety 0.60 against it and about 25 000 cycles.
#[test]
fn a_machined_shaft_lives_as_the_book_says() {
    let factors = PartFactors {
        finish: Finish::Machined,
        diameter: Some(25.0),
        ..PartFactors::none()
    };
    let part = SnCurve::estimated_steel(570.0)
        .unwrap()
        .part(&factors.values(570.0, true));
    close(part.limit().unwrap(), 192.0, 0.01);
    // The book rounds f to 0.87 from 0.875.
    close(part.life(317.8), 25_444.0, 0.05);
    let bar = body(part, 1.0);
    let found = worst(
        &[pull(317.8)],
        &bar,
        &[cycle(1e7, 1.0, 0.0)],
        Criterion::SignedVonMises,
        MeanStress::Goodman,
    );
    close(found.safety, 0.60, 0.01);
}

#[test]
fn a_curve_is_a_line_in_log_cycles_and_log_stress() {
    let curve = round_curve();
    let smooth = curve.specimen();
    close(smooth.life(400.0), 1e3, 1e-9);
    // Halfway in the logarithms.
    close(smooth.life((400f64 * 200.0).sqrt()), 10f64.powf(4.5), 1e-9);
    close(smooth.strength(10f64.powf(4.5)), 80_000f64.sqrt(), 1e-9);
    assert_eq!(smooth.life(200.0), f64::INFINITY);
    assert_eq!(smooth.life(0.0), f64::INFINITY);
    assert_eq!(smooth.life(f64::INFINITY), 0.0);
    assert_eq!(smooth.strength(1e9), 200.0);
    // Past its first point at the same slope.
    close(smooth.life(800.0), 1.0, 1e-9);
    // Factors: none of them at 10³ cycles, all at 10⁶, half between.
    let part = curve.part(&FactorValues {
        finish: 0.64,
        size: 1.0,
        loading: 1.0,
        reliability: 1.0,
        notch: 1.0,
        sheared: false,
    });
    close(part.strength(1e3), 400.0, 1e-9);
    close(part.strength(10f64.powf(4.5)), 0.8 * 80_000f64.sqrt(), 1e-9);
    assert_eq!(part.limit(), Some(128.0));
    // A notch divides all of it.
    let notched = curve.part(&FactorValues {
        finish: 1.0,
        size: 1.0,
        loading: 1.0,
        reliability: 1.0,
        notch: 2.0,
        sheared: false,
    });
    close(notched.life(200.0), 1e3, 1e-9);
    assert_eq!(notched.limit(), Some(100.0));
}

#[test]
fn a_curve_reaches_its_limit_or_goes_on_without_one() {
    // The limit under the last point: on at the last slope, then level.
    let points = vec![[1e4, 300.0], [1e5, 300.0 / 10f64.powf(0.1)]];
    let limit = 300.0 / 10f64.powf(0.15);
    let curve = SnCurve::new(points.clone(), Some(limit)).unwrap();
    close(
        curve.specimen().life(limit * 1.000_001),
        10f64.powf(5.5),
        1e-3,
    );
    assert_eq!(curve.specimen().life(limit), f64::INFINITY);
    // Without a limit every stress ends somewhere.
    let curve = SnCurve::new(points, None).unwrap();
    close(curve.specimen().life(300.0 / 10f64.powf(0.4)), 1e8, 1e-9);
    assert_eq!(curve.specimen().limit(), None);
}

#[test]
fn what_is_no_curve_is_refused_in_words() {
    let refused =
        |points: Vec<[f64; 2]>, limit: Option<f64>| SnCurve::new(points, limit).unwrap_err();
    assert!(refused(vec![[1e3, 400.0]], None).contains("two points"));
    assert!(refused(vec![[1e3, 400.0], [1e3, 300.0]], None).contains("must grow"));
    assert!(refused(vec![[1e3, 400.0], [1e4, 400.0]], None).contains("must fall"));
    assert!(refused(vec![[1e3, -1.0], [1e4, -2.0]], None).contains("above zero"));
    assert!(refused(vec![[0.5, 400.0], [1e4, 300.0]], None).contains("one cycle"));
    assert!(refused(vec![[1e3, 400.0], [1e4, 300.0]], Some(310.0)).contains("last stress"));
}

/// Ten shocks at one place and many vibrations about a steady pull at
/// another: the shocks do the damage of today, but the loads can grow the
/// least where the vibrations are. Starting and stopping there is a cycle
/// from nothing to 267 MPa as often as the shocks come, and the vibrations
/// count beside it by Haibach's line. With each cycle's reversed stress x·σa
/// / (1 - x·σm/Sut) by Goodman's line (Shigley, eq. 6-41), and the S-N line's
/// k = 3 / log10 2, Miner's sum 10/N(133.5 about 133.5) + (10⁷ - 10)/N(40
/// about 227) is 1 at x = 1.6550. The vibrations alone would give
/// 1 / (σa/Se + σm/Sut) = 1.7291.
#[test]
fn the_lowest_safety_factor_is_not_always_where_the_damage_is() {
    let (mut mesh, mut solution) = block(&[pull(210.0), pull(1.0)]);
    // A second element of the same body beside the first, with nodes of its
    // own; the shocks load only the first, the vibrations only the second.
    let beside: Vec<_> = mesh
        .nodes
        .iter()
        .map(|p| [p[0] + 5.0, p[1], p[2]])
        .collect();
    mesh.nodes.extend(beside);
    mesh.elements.push(Tet10 {
        nodes: [10, 11, 12, 13, 14, 15, 16, 17, 18, 19],
        body: 0,
    });
    for (case, stresses) in solution
        .cases
        .iter_mut()
        .zip([[pull(210.0), pull(0.0)], [pull(0.0), pull(1.0)]])
    {
        case.displacement = vec![[0.0; 3]; 20];
        case.strain = vec![[SymTensor::default(); 10]; 2];
        case.stress = stresses.map(|stress| [stress; 10]).to_vec();
    }
    let events = [
        cycle(10.0, 1.0, 0.0),
        FatigueEvent {
            cycles: 1e7,
            load: EventLoad::Case {
                case: 1,
                parts: vec![CyclePart {
                    amplitude: 40.0,
                    mean: 227.0,
                    count: 1.0,
                }],
            },
        },
    ];
    let field = evaluate(
        &mesh,
        &solution,
        &[body(round_curve().specimen(), 1.0)],
        &events,
        FatigueSettings {
            criterion: Criterion::SignedVonMises,
            mean: MeanStress::Goodman,
        },
        None,
    )
    .unwrap();
    let worst = field.bodies[0].as_ref().unwrap();
    assert!(worst.node < 10 && worst.damage > 0.0);
    let (node, lowest) = worst.lowest_safety;
    assert!(node >= 10);
    close(lowest, 1.654_995_8, 1e-6);
    // The damaged place alone would tell far more.
    assert!(worst.safety > 1.5 * lowest);
}

#[test]
fn each_mean_stress_line() {
    let bar = body(round_curve().specimen(), 1.0);
    // From nothing to 300 MPa: 150 about 150.
    let events = [cycle(1e7, 0.5, 0.5)];
    for (mean, reversed, safety) in [
        (
            MeanStress::Goodman,
            150.0 / (1.0 - 0.25),
            1.0 / (150.0 / 200.0 + 0.25),
        ),
        // x·150/200 + (x·150/600)² = 1.
        (
            MeanStress::Gerber,
            150.0 / (1.0 - 0.0625),
            (-0.75 + (0.5625f64 + 0.25).sqrt()) / 0.125,
        ),
        (
            MeanStress::Soderberg,
            150.0 / (1.0 - 0.375),
            1.0 / (0.75 + 0.375),
        ),
        (MeanStress::None, 150.0, 200.0 / 150.0),
    ] {
        let found = worst(
            &[pull(300.0)],
            &bar,
            &events,
            Criterion::SignedVonMises,
            mean,
        );
        close(found.events[0].largest.reversed, reversed, 1e-9);
        close(found.safety, safety, 1e-6);
        // Pressed instead: the mean is no help and no harm.
        let pressed = worst(
            &[pull(-300.0)],
            &bar,
            &events,
            Criterion::SignedVonMises,
            mean,
        );
        close(pressed.events[0].largest.reversed, 150.0, 1e-9);
        close(pressed.events[0].largest.mean, -150.0, 1e-9);
    }
    // A mean over the tensile strength breaks it at once.
    let broken = worst(
        &[pull(1300.0)],
        &bar,
        &events,
        Criterion::SignedVonMises,
        MeanStress::Goodman,
    );
    assert_eq!(broken.damage, f64::INFINITY);
    assert!(broken.safety < 1.0);
}

#[test]
fn a_notch_raises_the_amplitude_and_the_mean() {
    // A 40 mm bar pulled from 0 to 79.6 MPa with a notch factor of 1.85, a
    // limit of 218.8 MPa and a strength of 620 MPa: a safety of 2.21
    // (class notes to Shigley's 10th edition, which round on the way; 2.197
    // by the numbers above).
    let curve = SnCurve::new(vec![[1e3, 540.0], [1e6, 218.8]], Some(218.8)).unwrap();
    let factors = PartFactors {
        notch: 1.85,
        ..PartFactors::none()
    };
    let bar = BodyFatigue {
        curve: curve.part(&factors.values(620.0, true)),
        notch: 1.85,
        tensile: 620.0,
        yielding: 530.0,
    };
    let found = worst(
        &[pull(79.6)],
        &bar,
        &[cycle(1e7, 0.5, 0.5)],
        Criterion::SignedVonMises,
        MeanStress::Goodman,
    );
    close(found.safety, 2.21, 0.01);
    close(
        found.safety,
        1.0 / (1.85 * 39.8 / 218.8 + 1.85 * 39.8 / 620.0),
        1e-6,
    );
}

/// 10 000 cycles of 160 MPa and 10⁷ under the endurance limit of a usual
/// steel part (510 MPa, machined, pulled, 99 %: limit 138.6 MPa). The
/// damages are worked out from Shigley's line (Eqs. 6-13 to 6-15) and
/// Haibach's slope 2k - 1 under the limit (Zenner and Poeting, ICF10 paper
/// 717, Figure 4), not by this code; counting only what is over the limit
/// gives 0.023 for each.
#[test]
fn small_cycles_count_beside_larger_ones() {
    let factors = PartFactors {
        finish: Finish::Machined,
        loading: Loading::Axial,
        reliability: Reliability::P99,
        ..PartFactors::none()
    };
    let part = SnCurve::estimated_steel(510.0)
        .unwrap()
        .part(&factors.values(510.0, true));
    let limit = part.limit().unwrap();
    close(limit, 138.63, 1e-3);
    let bar = body(part, 1.0);
    let count = |events: &[FatigueEvent]| {
        worst(
            &[pull(160.0)],
            &bar,
            events,
            Criterion::SignedVonMises,
            MeanStress::Goodman,
        )
    };
    for (small, damage) in [(0.94, 5.197), (0.8, 0.9519), (0.6, 0.06644)] {
        let small = cycle(1e7, small * limit / 160.0, 0.0);
        let both = count(&[cycle(1e4, 1.0, 0.0), small.clone()]);
        close(both.damage, damage, 2e-3);
        // By themselves they do nothing.
        assert_eq!(count(&[small]).damage, 0.0);
    }
    // The factor told is the largest the cycles are stood with: a little
    // over it the large ones pass the limit, and the small ones count.
    let events = |scale: f64| {
        [
            cycle(1e4, scale, 0.0),
            cycle(1e7, scale * 0.94 * limit / 160.0, 0.0),
        ]
    };
    let safety = count(&events(1.0)).safety;
    assert!(safety < 1.0);
    assert!(count(&events(safety * 0.999)).damage < 1.0);
    assert!(count(&events(safety * 1.001)).damage > 1.0);
}

#[test]
fn the_line_under_the_limit_starts_at_the_curves_knee() {
    // Measured down to its limit at 10⁵ cycles, before the factors' 10⁶:
    // k = 2 / log10 2 over it.
    let curve = SnCurve::new(vec![[1e3, 400.0], [1e5, 200.0]], Some(200.0)).unwrap();
    let smooth = curve.specimen();
    let exponent = 2.0 * 2.0 / 2f64.log10() - 1.0;
    close(
        smooth.life_beside_larger(180.0),
        1e5 * (200.0f64 / 180.0).powf(exponent),
        1e-9,
    );
    // Over the limit it is the curve, and without a limit too.
    close(smooth.life_beside_larger(300.0), smooth.life(300.0), 1e-12);
    let endless = SnCurve::new(vec![[1e3, 400.0], [1e5, 200.0]], None).unwrap();
    let endless = endless.specimen();
    close(endless.life_beside_larger(50.0), endless.life(50.0), 1e-12);
    // No stress is no harm.
    assert_eq!(smooth.life_beside_larger(0.0), f64::INFINITY);
}

/// Cycles of `case` from zero to full.
fn lift(cycles: f64, case: usize) -> FatigueEvent {
    FatigueEvent {
        cycles,
        load: EventLoad::Case {
            case,
            parts: vec![CyclePart {
                amplitude: 0.5,
                mean: 0.5,
                count: 1.0,
            }],
        },
    }
}

/// The example of ASME III NB-3222.4(e)(5), cycles of various origins: 1000
/// of 0 to +60 000 psi and 10 000 of 0 to -50 000 psi count as 1000 of
/// 110 000 and 9000 of 50 000 in range. Here in ksi on N = 10³ (100 / S)³,
/// S the amplitude: 1000 / 6010.5 + 9000 / 64 000 = 0.307; by themselves the
/// two would give 0.183.
#[test]
fn events_that_take_turns_make_the_larger_cycle() {
    let curve = SnCurve::new(vec![[1e3, 100.0], [1e6, 10.0]], None).unwrap();
    let bar = body(curve.specimen(), 1.0);
    let stresses = [pull(60.0), pull(-50.0)];
    let count = |events: &[FatigueEvent]| {
        worst(
            &stresses,
            &bar,
            events,
            Criterion::SignedVonMises,
            MeanStress::None,
        )
    };
    let events = [lift(1e3, 0), lift(1e4, 1)];
    let found = count(&events);
    close(found.damage, 0.307, 1e-9);
    let together = found.together.unwrap();
    assert_eq!(together.events, [0, 1]);
    close(together.cycle.amplitude, 55.0, 1e-9);
    close(together.cycle.mean, 5.0, 1e-9);
    // The events' own cycles are told as they are, and their shares are the
    // whole: of the cycle of both by 30 and 25.
    close(found.events[0].largest.amplitude, 30.0, 1e-9);
    close(found.events[1].largest.amplitude, 25.0, 1e-9);
    close(found.events[0].damage, 0.166375 * 30.0 / 55.0, 1e-9);
    close(
        found.events[1].damage,
        0.140625 + 0.166375 * 25.0 / 55.0,
        1e-9,
    );
    // The order they are listed in is nothing.
    close(count(&[lift(1e4, 1), lift(1e3, 0)]).damage, 0.307, 1e-9);
}

/// Turns of two events against the rainflow counting of the same stresses one
/// after the other.
#[test]
fn turns_count_as_the_same_loads_one_after_another() {
    let curve = SnCurve::new(vec![[1e3, 400.0], [1e6, 40.0]], None).unwrap();
    let bar = body(curve.specimen(), 1.0);
    let between = |high: f64, low: f64| cycle(1e3, 0.5 * (high - low), 0.5 * (high + low));
    let damage = |events: &[FatigueEvent]| {
        worst(
            &[pull(1.0)],
            &bar,
            events,
            Criterion::SignedVonMises,
            MeanStress::Goodman,
        )
        .damage
    };
    for [a, b, c, d] in [
        // Beside each other, over each other, one in the other, apart.
        [100.0, 0.0, 0.0, -100.0],
        [100.0, 0.0, 200.0, 40.0],
        [200.0, -100.0, 50.0, -20.0],
        [200.0, 150.0, -50.0, -100.0],
    ] {
        let turns = damage(&[between(a, b), between(c, d)]);
        // Of the two orders the more damaging one.
        let orders = [[a, b, c, d], [a, b, d, c]].map(|history| {
            let cycles: Vec<FatigueEvent> = rainflow_repeating(&history)
                .iter()
                .map(|c| cycle(1e3, 0.5 * c.range, c.mean))
                .collect();
            cycles
                .iter()
                .map(|c| damage(std::slice::from_ref(c)))
                .sum::<f64>()
        });
        close(turns, f64::max(orders[0], orders[1]), 1e-9);
    }
}

#[test]
fn a_turning_and_a_shearing_stress_keep_their_amplitude() {
    let bar = body(round_curve().specimen(), 1.0);
    let between = [FatigueEvent {
        cycles: 1.0,
        load: EventLoad::Between {
            first: 0,
            second: 1,
        },
    }];
    // Shear one way and the other: no mean, all of it amplitude, though no
    // sign can be told of either.
    let found = worst(
        &[shear(100.0), shear(-100.0)],
        &bar,
        &between,
        Criterion::SignedVonMises,
        MeanStress::Goodman,
    );
    let largest = found.events[0].largest;
    close(largest.amplitude, 100.0 * 3f64.sqrt(), 1e-9);
    assert_eq!(largest.mean, 0.0);
    let found = worst(
        &[shear(100.0), shear(-100.0)],
        &bar,
        &between,
        Criterion::LargestPrincipal,
        MeanStress::Goodman,
    );
    close(found.events[0].largest.amplitude, 100.0, 1e-9);
    // From 0 to a shear: the mean counts as a pull.
    let found = worst(
        &[shear(100.0)],
        &bar,
        &[cycle(1.0, 0.5, 0.5)],
        Criterion::SignedVonMises,
        MeanStress::Goodman,
    );
    close(found.events[0].largest.mean, 50.0 * 3f64.sqrt(), 1e-9);
}

/// Goodman's line on each principal stress (Shigley, eq. 6-41): cast iron of
/// 250 MPa cracks across its pull of 100 MPa, though a pressure of 110 MPa
/// beside it is larger.
#[test]
fn a_pull_beside_a_larger_pressure_counts_with_its_mean() {
    let iron = BodyFatigue {
        tensile: 250.0,
        ..body(round_curve().specimen(), 1.0)
    };
    let stress = SymTensor([100.0, -110.0, 0.0, 0.0, 0.0, 0.0]);
    let count = |stresses: &[SymTensor], event: FatigueEvent| {
        let criterion = Criterion::LargestPrincipal;
        let found = worst(stresses, &iron, &[event], criterion, MeanStress::Goodman);
        found.events[0].largest
    };
    // From nothing to full, and between half and full.
    let full = count(&[stress], cycle(1.0, 0.5, 0.5));
    close(full.reversed, 50.0 / (1.0 - 50.0 / 250.0), 1e-9);
    close(full.mean, 50.0, 1e-9);
    let half = count(&[stress], cycle(1.0, 0.25, 0.75));
    close(half.reversed, 25.0 / (1.0 - 75.0 / 250.0), 1e-9);
    // One way and the other the larger one counts; pressed only, nothing but
    // the amplitude does.
    close(count(&[stress], cycle(1.0, 1.0, 0.0)).reversed, 110.0, 1e-9);
    let pressed = count(&[pull(-100.0)], cycle(1.0, 0.5, 0.5));
    close(pressed.reversed, 50.0, 1e-9);
    close(pressed.mean, -50.0, 1e-9);
    // Between two load cases: a steady pull under an alternating one.
    let between = EventLoad::Between {
        first: 0,
        second: 1,
    };
    let steady = SymTensor([50.0, -55.0, 0.0, 0.0, 0.0, 0.0]);
    let event = FatigueEvent {
        cycles: 1.0,
        load: between,
    };
    close(count(&[stress, steady], event).mean, 75.0, 1e-9);
}

/// A shaft of 510 MPa steel twisted from nothing to 100 MPa of shear: the
/// mean von Mises stress of a twist counts whole (Shigley's problem 6-20 has
/// it without a sign), and a thrust of 10 MPa beside it does not take it
/// away: 104.3 MPa reversed.
#[test]
fn a_small_thrust_does_not_take_a_twists_mean_away() {
    let shaft = BodyFatigue {
        tensile: 510.0,
        ..body(round_curve().specimen(), 1.0)
    };
    let half = 50.0 * 3f64.sqrt();
    let alone = half / (1.0 - half / 510.0);
    close(alone, 104.3, 1e-3);
    for (thrust, share) in [(0.0, 1e-9), (-3.0, 0.02), (-10.0, 0.02)] {
        let stress = SymTensor([thrust, 0.0, 0.0, 100.0, 0.0, 0.0]);
        let found = worst(
            &[stress],
            &shaft,
            &[cycle(1.0, 0.5, 0.5)],
            Criterion::SignedVonMises,
            MeanStress::Goodman,
        );
        close(found.events[0].largest.reversed, alone, share);
    }
}

/// Two bodies under the same reversed loads, each by its own stress, curve and
/// endurance limit (Basquin's line through 400 MPa at 10³ and 200 MPa at 10⁶
/// cycles): 300 MPa lives 10³ · (400/300)^(3/log 2) = 17 600 cycles; the other
/// body's 250 MPa are under its limit of 500 MPa and do nothing, and it stands
/// the thousand cycles up to its 1000 MPa at 10³, four times as much.
#[test]
fn each_body_is_judged_by_its_own_curve() {
    let (mut mesh, mut solution) = block(&[pull(300.0)]);
    let beside: Vec<_> = mesh
        .nodes
        .iter()
        .map(|[x, y, z]| [x + 2.0, *y, *z])
        .collect();
    mesh.nodes.extend(beside);
    mesh.elements.push(Tet10 {
        nodes: [10, 11, 12, 13, 14, 15, 16, 17, 18, 19],
        body: 1,
    });
    let case = &mut solution.cases[0];
    case.displacement = vec![[0.0; 3]; 20];
    case.strain.push([SymTensor::default(); 10]);
    case.stress.push([pull(250.0); 10]);
    let strong = SnCurve::new(vec![[1e3, 1000.0], [1e6, 500.0]], Some(500.0)).unwrap();
    let field = evaluate(
        &mesh,
        &solution,
        &[
            body(round_curve().specimen(), 1.0),
            body(strong.specimen(), 1.0),
        ],
        &[cycle(1000.0, 1.0, 0.0)],
        FatigueSettings {
            criterion: Criterion::SignedVonMises,
            mean: MeanStress::Goodman,
        },
        None,
    )
    .unwrap();
    let [Some(weak), Some(strong)] = &field.bodies[..] else {
        panic!("{:?}", field.bodies);
    };
    close(weak.damage, 1000.0 / 17_584.0, 1e-3);
    assert!(weak.node < 10 && strong.node >= 10);
    assert_eq!(strong.damage, 0.0);
    close(strong.safety, 4.0, 1e-3);
}

/// The histories of ASTM E1049-85's Figs. 6 and 7.
const STANDARD: [f64; 9] = [-2.0, 1.0, -3.0, 5.0, -1.0, 3.0, -4.0, 4.0, -2.0];

fn sorted(mut cycles: Vec<CountedCycle>) -> Vec<(f64, f64, f64)> {
    cycles.sort_by(|a, b| (a.range, a.mean).partial_cmp(&(b.range, b.mean)).unwrap());
    cycles.iter().map(|c| (c.range, c.mean, c.count)).collect()
}

#[test]
fn the_rainflow_standards_own_examples() {
    // Table X1.3: a history that happens once.
    assert_eq!(
        sorted(rainflow(&STANDARD)),
        [
            (3.0, -0.5, 0.5),
            (4.0, -1.0, 0.5),
            (4.0, 1.0, 1.0),
            (6.0, 1.0, 0.5),
            (8.0, 0.0, 0.5),
            (8.0, 1.0, 0.5),
            (9.0, 0.5, 0.5),
        ]
    );
    // Table X1.4: one that repeats.
    assert_eq!(
        sorted(rainflow_repeating(&STANDARD)),
        [
            (3.0, -0.5, 1.0),
            (4.0, 1.0, 1.0),
            (7.0, 0.5, 1.0),
            (9.0, 0.5, 1.0),
        ]
    );
}
