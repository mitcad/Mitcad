// SPDX-License-Identifier: MIT
//! The lattice against closed solutions and a textbook's wing.

use std::f64::consts::PI;

use mitcad_aero::dense::Factors;
use mitcad_aero::horseshoe::horseshoe;
use mitcad_aero::{Aircraft, Control, Division, Lattice, Motion, Role, Station, Surface};
use mitcad_airfoil::Outline;

use crate::common::{Ideal, flat, ideal, lattice, model, sea_level, station, tapered};

/// Glauert's sine series for an untwisted straight-tapered wing of span 1
/// in the ideal flow ("The Elements of Aerofoil and Airscrew Theory",
/// 1926): the coefficients of `Γ = 2 b V Σ Aₙ sin nθ`, n odd, for an angle
/// of attack of 1.
fn series(aspect: f64, taper: f64) -> Vec<f64> {
    const TERMS: usize = 40;
    let root = 2.0 / (aspect * (1.0 + taper));
    let mut rows = Vec::with_capacity(TERMS * TERMS);
    let mut right = Vec::with_capacity(TERMS);
    for i in 1..=TERMS {
        let theta = i as f64 * 0.5 * PI / TERMS as f64;
        let mu = root * (1.0 - (1.0 - taper) * theta.cos()) * 2.0 * PI / 4.0;
        rows.extend((0..TERMS).map(|k| {
            let n = (2 * k + 1) as f64;
            (n * theta).sin() * (mu * n + theta.sin())
        }));
        right.push(mu * theta.sin());
    }
    Factors::new(TERMS, rows, &Control::none())
        .expect("a solution")
        .solve(&right)
}

/// An elliptic wing: its induced drag is `CL² / (π AR)`.
fn elliptic() -> Surface {
    let stations: Vec<Station> = (0..=60)
        .map(|i| {
            let y = 0.5 * (0.5 * PI * f64::from(i) / 60.0).sin();
            let chord = 0.05 * (1.0 - 4.0 * y * y).max(1e-6).sqrt();
            station(-0.25 * chord, y, 0.0, chord)
        })
        .collect();
    Surface {
        name: "Wing".to_owned(),
        role: Role::Wing,
        stations,
        mirrored: true,
    }
}

#[test]
fn an_elliptic_wing_has_the_least_induced_drag() {
    let wing = elliptic();
    let aspect = 1.0 / wing.area();
    let (lift, drag) = flat(&wing, &lattice(&wing, 40, 1), 0.02);
    let efficiency = lift * lift / (PI * aspect * drag);
    println!("elliptic, aspect ratio {aspect:.2}: efficiency {efficiency:.5}");
    assert!((efficiency - 1.0).abs() < 0.005, "{efficiency}");
}

/// The velocities of unit vortices the test flight takes: an elliptic
/// circulation makes the same downwash everywhere on its line, half of it
/// over the span.
#[test]
fn an_elliptic_circulation_makes_an_even_downwash() {
    let lattice = lattice(&elliptic(), 40, 1);
    let count = lattice.strips().len();
    let circulation: Vec<f64> = (0..count)
        .map(|i| {
            let y = lattice.place(i)[1];
            (1.0 - 4.0 * y * y).sqrt()
        })
        .collect();
    let influence = lattice.influence();
    for row in influence.chunks_exact(count) {
        let wash: f64 = row.iter().zip(&circulation).map(|(v, g)| v[2] * g).sum();
        assert!((wash + 0.5).abs() < 1e-3, "{wash}");
    }
}

/// The far field against the series: its circulation in, its induced drag
/// `π AR Σ n Aₙ²` out. (The wing's own lattice is not held to the series'
/// efficiency: a line has no chord, and near a square tip that is worth 5 %
/// at any aspect ratio.)
#[test]
fn the_induced_drag_of_the_series_is_met() {
    for (aspect, taper, slope, efficiency) in [
        (6.0, 1.0, 4.530, 0.954),
        (10.0, 1.0, 5.047, 0.921),
        (10.0, 0.5, 5.172, 0.978),
        (10.0, 0.4, 5.188, 0.983),
        (12.0, 1.0, 5.199, 0.907),
    ] {
        let a = series(aspect, taper);
        let odd = |k: usize| (2 * k + 1) as f64;
        let waste: f64 = (0..a.len()).map(|k| odd(k) * a[k] * a[k]).sum();
        // The series against its numbers computed apart.
        assert!((PI * aspect * a[0] - slope).abs() < 0.002);
        assert!((a[0] * a[0] / waste - efficiency).abs() < 0.001);
        let wing = tapered(aspect, taper);
        let lattice = lattice(&wing, 40, 1);
        let circulation: Vec<f64> = (0..lattice.strips().len())
            .map(|i| {
                let theta = (2.0 * lattice.place(i)[1]).acos();
                2.0 * (0..a.len())
                    .map(|k| a[k] * (odd(k) * theta).sin())
                    .sum::<f64>()
            })
            .collect();
        let drag: f64 = lattice.induced_drag(&circulation, 1.0).iter().sum();
        let found = 2.0 * drag * aspect;
        let exact = PI * aspect * waste;
        println!("{aspect} {taper}: {:.5}", found / exact);
        assert!((found / exact - 1.0).abs() < 0.002, "{}", found / exact);
    }
}

/// The lift slope at high aspect ratios, one panel along the chord, comes
/// to the lifting line's from below: 2.2 % at 20, 0.4 % at 100.
#[test]
fn a_long_wing_lifts_as_the_lifting_line() {
    for (aspect, within) in [(20.0, 0.03), (100.0, 0.01)] {
        let wing = tapered(aspect, 1.0);
        let (lift, _) = flat(&wing, &lattice(&wing, 40, 1), 1e-3);
        let slope = PI * aspect * series(aspect, 1.0)[0];
        println!("{aspect}: {:.3}/{slope:.3}", lift / 1e-3);
        let ratio = lift / 1e-3 / slope;
        assert!(ratio < 1.0 && ratio > 1.0 - within, "{ratio}");
    }
}

/// Bertin and Smith, "Aerodynamics for Engineers", the worked example of
/// the vortex lattice method: a wing swept by 45° with an aspect ratio of 5
/// and a constant chord, four equal panels on each half, their control
/// points in the middle: 3.443 per radian.
#[test]
fn a_swept_wing_meets_the_textbook_example() {
    let edge = |k: usize| -0.5 + 0.125 * k as f64;
    let bound = |k: usize| [edge(k).abs() + 0.05, edge(k), 0.0];
    let mut rows = Vec::new();
    for i in 0..8 {
        let y = edge(i) + 0.0625;
        let point = [y.abs() + 0.15, y, 0.0];
        rows.extend(
            (0..8).map(|j| horseshoe(point, bound(j), bound(j + 1), [1.0, 0.0, 0.0], 0.0)[2]),
        );
    }
    let circulation = Factors::new(8, rows, &Control::none())
        .expect("a solution")
        .solve(&[-1.0; 8]);
    let slope = 2.0 * circulation.iter().sum::<f64>() * 0.125 / 0.2;
    println!("{slope:.4}");
    assert!((slope / 3.443 - 1.0).abs() < 0.001, "{slope}");
}

/// The usual division against twice as many strips.
#[test]
fn the_usual_division_is_fine_enough() {
    let wing = tapered(8.0, 0.5);
    let (lift, drag) = flat(&wing, &lattice(&wing, 40, 6), 0.05);
    let (fine_lift, fine_drag) = flat(&wing, &lattice(&wing, 80, 6), 0.05);
    println!("{lift:.5}/{fine_lift:.5} {drag:.6}/{fine_drag:.6}");
    assert!((lift / fine_lift - 1.0).abs() < 0.005);
    assert!((drag / fine_drag - 1.0).abs() < 0.005);
}

/// A wing in a sideslip from the right carries what its mirror image
/// carries from the left.
#[test]
fn a_sideslip_is_mirrored() {
    let mut wing = tapered(8.0, 0.5);
    wing.stations[1].leading[2] = 0.05;
    let lattice = lattice(&wing, 20, 2);
    let count = lattice.strips().len();
    let still = vec![0.0; count];
    let right = lattice.circulation(&Motion::straight(1.0, 0.05, 0.1), &still);
    let left = lattice.circulation(&Motion::straight(1.0, 0.05, -0.1), &still);
    for i in 0..count {
        assert!((right[i] - left[count - 1 - i]).abs() < 1e-12);
    }
    // Raised tips: the wind from the right lifts the right half more.
    let half = |list: &[f64]| list[count / 2..].iter().sum::<f64>();
    assert!(half(&right) > half(&left));
}

/// Simple sweep theory: the pressures of a swept wing's section are those of
/// the air across its quarter-chord line, `cos²` of the sweep times those of
/// the whole speed, on every chord along the flow. So its own moment is
/// `½ρV² S c cm cos²`: half of the straight wing's at 45°.
#[test]
fn a_swept_wings_own_moment_goes_with_the_air_across_it() {
    let (chord, half, moment) = (0.2, 0.8, -0.05);
    for degrees in [0.0_f64, 30.0, 45.0] {
        let pitching = |moment: f64| {
            let swept = half * degrees.to_radians().tan();
            let wing = Surface {
                name: "Wing".to_owned(),
                role: Role::Wing,
                stations: vec![
                    station(0.0, 0.0, 0.0, chord),
                    station(swept, half, 0.0, chord),
                ],
                mirrored: true,
            };
            let section = Ideal {
                zero_lift: 0.0,
                drag: 0.01,
                moment,
                flap: 0.6,
            };
            let model = model(Aircraft {
                surfaces: vec![wing],
                controls: Vec::new(),
                sections: vec![Box::new(section)],
                fuselage: None,
                mass: None,
                extra_drag_area: 0.0,
                air: sea_level(),
            });
            model
                .straight(10.0, 0.05, &[], None, &Control::none())
                .expect("a state")
                .pitching()
        };
        let own = pitching(moment) - pitching(0.0);
        let across = degrees.to_radians().cos().powi(2);
        let area = 2.0 * half * chord;
        let wanted = 0.5 * sea_level().density * 100.0 * area * chord * moment * across;
        assert!(
            (own / wanted - 1.0).abs() < 1e-6,
            "{degrees}: {own} {wanted}"
        );
    }
}

/// A section cut along the flight, its mean line the NACA 44 one: thin
/// airfoil theory gives it −4.15° without lift and the moment −0.106 (Abbott
/// and von Doenhoff, "Theory of Wing Sections", 1959). Swept without end it
/// keeps that angle: the slope of its mean line and the angle of the air
/// grow alike by the shorter chord. Its own moment goes with the cosine of
/// the sweep: `cos²` by the air across it, over `cos` by the greater bend (a
/// lattice on the bent surface, worked out apart, has 0.905 at 25° and 0.817
/// at 35° halfway out).
#[test]
fn a_swept_wing_keeps_its_sections_angle_without_lift() {
    let (chord, half, speed) = (0.2, 0.8, 10.0);
    let cut = Outline::naca4(0.04, 0.4, 0.12);
    for degrees in [0.0_f64, 25.0, 35.0] {
        let sweep = degrees.to_radians();
        let wing = Surface {
            name: "Wing".to_owned(),
            role: Role::Wing,
            stations: vec![
                station(0.0, 0.0, 0.0, chord),
                station(half * sweep.tan(), half, 0.0, chord),
            ],
            mirrored: true,
        };
        let stretches = wing.stretches();
        assert!((stretches[0] - stretches[1]).abs() < 1e-12);
        assert!((wing.swept() - sweep.tan()).abs() < 1e-12);
        let across = cut.stretched(stretches[0]);
        let made = |moment: f64| {
            model(Aircraft {
                surfaces: vec![wing.clone()],
                controls: Vec::new(),
                sections: vec![Box::new(Ideal {
                    zero_lift: across.zero_lift(),
                    drag: 0.0,
                    moment,
                    flap: 0.0,
                })],
                fuselage: None,
                mass: None,
                extra_drag_area: 0.0,
                air: sea_level(),
            })
        };
        let at = |moment: f64, angle: f64| {
            made(moment)
                .straight(speed, angle.to_radians(), &[], None, &Control::none())
                .expect("a state")
        };
        let (low, high) = (at(0.0, -5.0).lift, at(0.0, -3.0).lift);
        let zero = -5.0 - 2.0 * low / (high - low);
        assert!((zero + 4.15).abs() < 0.06, "{degrees}: {zero}");
        let own = at(across.moment(), -4.15).pitching() - at(0.0, -4.15).pitching();
        let size = 0.5 * sea_level().density * speed * speed * 2.0 * half * chord * chord;
        let wanted = -0.106 * sweep.cos();
        assert!(
            (own / size - wanted).abs() < 0.003,
            "{degrees}: {} {wanted}",
            own / size
        );
    }
}

/// The last stations of a rounded tip, swept without end, take the section
/// of 45°; where the sweep changes, the mean of both sides.
#[test]
fn the_sections_of_a_bent_wing_are_stretched_station_by_station() {
    let wing = Surface {
        name: "Wing".to_owned(),
        role: Role::Wing,
        stations: vec![
            station(0.0, 0.0, 0.0, 0.2),
            station(0.0, 0.5, 0.0, 0.2),
            station(0.5, 1.0, 0.0, 0.2),
            station(0.7, 1.05, 0.0, 0.2),
        ],
        mirrored: true,
    };
    let root2 = 2.0_f64.sqrt();
    let wanted = [1.0, 0.5 * (1.0 + root2), root2, root2];
    for (found, wanted) in wing.stretches().iter().zip(wanted) {
        assert!((found - wanted).abs() < 1e-9, "{found} {wanted}");
    }
}

/// A fin on a tailplane steers as one of about 1.5 times its aspect ratio
/// when the tailplane's span is twice its height (Katzoff and Mutterperl,
/// NACA Technical Note 797, 1941). For a fin 180 mm high with chords of 140
/// and 100 mm on a tailplane of 500 mm a lattice of its own, made finer until
/// it stood still, gave a slope of 2.98 a radian; the fin alone has 2.02.
#[test]
fn a_fin_on_a_tailplane_steers_half_as_much_more() {
    const SIDE: f64 = 0.01;
    let tail = Surface {
        name: "Tailplane".to_owned(),
        role: Role::Tailplane,
        stations: vec![station(0.8, 0.0, 0.0, 0.12), station(0.8, 0.25, 0.0, 0.12)],
        mirrored: true,
    };
    let fin = |root: f64| Surface {
        name: "Fin".to_owned(),
        role: Role::Fin,
        stations: vec![station(0.8, 0.0, root, 0.14), station(0.84, 0.0, 0.18, 0.1)],
        mirrored: false,
    };
    // A little air from the side: the side force by the fin's area.
    let slope = |surfaces: &[Surface]| {
        let usual = |s: &Surface| Division::of(s.role);
        let lattice = Lattice::new(surfaces, &[], &usual, &Control::none()).expect("a lattice");
        let motion = Motion {
            velocity: [1.0, -SIDE, 0.0],
            ..Motion::default()
        };
        let strips = lattice.strips();
        let sum: f64 = lattice
            .circulation(&motion, &vec![0.0; strips.len()])
            .iter()
            .zip(strips)
            .filter(|(_, s)| s.up[1].abs() > 0.5)
            .map(|(g, s)| g * s.width)
            .sum();
        2.0 * sum.abs() / (SIDE * 0.18 * 0.12)
    };
    let alone = slope(&[fin(0.0)]);
    let on = slope(&[tail.clone(), fin(0.0)]);
    // A root that ends a little above, as on a rounded fuselage's back.
    let above = slope(&[tail, fin(0.004)]);
    println!("a fin alone {alone:.3}, on a tailplane {on:.3}, above it {above:.3}");
    assert!((alone - 2.02).abs() < 0.03, "{alone}");
    assert!((on - 2.98).abs() < 0.04, "{on}");
    assert!((above - 2.98).abs() < 0.04, "{above}");
}

/// In a sideslip a wing's lift rolls it away from the wind, also without
/// dihedral: NACA Report 1269 (Queijo, 1956, equations 7 and 8) gives −0.044
/// by the lift for a straight wing of aspect ratio 8, an independent ring
/// lattice with its wake along the wind −0.055. With 5° of dihedral at a
/// lift of 0.4 that lattice gives −0.096.
#[test]
fn a_wings_lift_rolls_it_in_a_sideslip() {
    let rolls = |rise: f64| {
        let wing = Surface {
            name: "Wing".to_owned(),
            role: Role::Wing,
            stations: vec![
                station(-0.05, 0.0, 0.0, 0.2),
                station(-0.05, 0.8, 0.8 * rise, 0.2),
            ],
            mirrored: true,
        };
        let model = model(Aircraft {
            surfaces: vec![wing],
            controls: Vec::new(),
            sections: vec![ideal(0.0)],
            fuselage: None,
            mass: None,
            extra_drag_area: 0.0,
            air: sea_level(),
        });
        let state = |sideslip: f64| {
            let motion = Motion::straight(10.0, 5.0_f64.to_radians(), sideslip);
            model
                .state(&motion, &[], None, &Control::none())
                .expect("a state")
        };
        let pressure = 0.5 * sea_level().density * 100.0 * model.reference.area;
        let (right, left) = (state(0.02), state(-0.02));
        let roll = -(right.moment[0] - left.moment[0]) / (pressure * 1.6 * 0.04);
        (roll, state(0.0).lift / pressure)
    };
    let (flat, lift) = rolls(0.0);
    println!("flat {flat:.4} at a lift of {lift:.3}");
    assert!((flat / lift + 0.053).abs() < 0.004, "{flat} {lift}");
    let (raised, lift) = rolls(5.0_f64.to_radians().tan());
    println!("raised {raised:.4} at a lift of {lift:.3}");
    assert!((lift - 0.4).abs() < 0.01, "{lift}");
    assert!((raised + 0.096).abs() < 0.004, "{raised}");
}
