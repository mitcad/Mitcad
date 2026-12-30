// SPDX-License-Identifier: MIT
//! The spars' members (`docs/wings.md`, "Spars").

use std::f64::consts::FRAC_PI_2;

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_sketch::airfoil::TrailingEdge;
use mitcad_vec3::vec2::Vec2;
use mitcad_vec3::{distance, dot};
use mitcad_wing::layout::{Half, layout, seat};
use mitcad_wing::spars::{Allowances, Corners, Member, RunSection, members};
use mitcad_wing::{
    Along, Distribution, Orientation, RibShape, Side, SparPath, SparSection, SparSpec,
    VerticalReference, Wing,
};

use crate::support::{away, exact, group, names, near, prism, shape, spar, tapered, wing};

const TUBE: SparSection = SparSection::Tube {
    diameter: 12.0,
    wall: 1.0,
};

const FOLLOW: SparPath = SparPath::Follow {
    sweep: true,
    dihedral: true,
    twist: true,
};

fn made(wing: &Wing, spar: &SparSpec, skin: Allowances) -> Vec<Member> {
    members(wing, &[], spar, skin).unwrap()
}

fn corners(member: &Member) -> [Corners; 2] {
    match member.runs[0].section {
        RunSection::Corners { outer, .. } => outer,
        RunSection::Round { .. } => panic!("a round section"),
    }
}

fn flat(p: [f64; 3]) -> Vec2 {
    [p[0], p[1]]
}

#[test]
fn a_tube_is_two_circles_along_a_line() {
    let found = made(
        &tapered(),
        &spar(2, TUBE, [0.25, 0.25], 1),
        Allowances::default(),
    );
    assert_eq!(found.len(), 1);
    let member = &found[0];
    assert_eq!((member.spar, member.panel, member.swept), (2, 0, false));
    assert_eq!(member.runs.len(), 1);
    let run = &member.runs[0];
    assert!(distance(run.from, [0.0; 3]) < 1e-9);
    assert!(distance(run.to, [0.0, 0.0, 500.0]) < 1e-9);
    for end in 0..2 {
        let loops = run.loops(end);
        assert_eq!(loops.len(), 2);
        for (segments, expected) in loops.iter().zip([6.0, 5.0]) {
            assert_eq!(segments.len(), 1);
            let SegmentGeometry::Circle { center, radius, .. } = segments[0].geometry else {
                panic!("not a circle: {:?}", segments[0]);
            };
            near(radius, expected, 1e-12);
            near(center[0].hypot(center[1]), 0.0, 1e-9);
        }
    }
    assert_eq!(names(&member.profile[1]), ["bore_side"]);
}

#[test]
fn what_cannot_be_made_is_refused() {
    let wing = prism();
    let refused = |spar: SparSpec| {
        let why = members(&wing, &[], &spar, Allowances::default()).unwrap_err();
        assert_eq!((why.spars, why.groups), (vec![spar.number], vec![]));
    };
    for section in [
        SparSection::Rod { diameter: 0.0 },
        SparSection::Tube {
            diameter: 12.0,
            wall: 6.0,
        },
        SparSection::Tube {
            diameter: 12.0,
            wall: 0.0,
        },
        SparSection::Rectangle {
            width: 10.0,
            height: -1.0,
        },
        SparSection::RectangularTube {
            width: 10.0,
            height: 4.0,
            wall: 2.0,
        },
        SparSection::Web {
            thickness: 2.0,
            lower_margin: 20.0,
            upper_margin: 20.0,
        },
        SparSection::Cap {
            side: Side::Upper,
            width: 400.0,
            thickness: 1.0,
        },
    ] {
        refused(spar(1, section, [0.3, 0.3], 1));
    }
    let good = spar(1, TUBE, [0.3, 0.3], 1);
    let mut past = good.clone();
    past.end.at = Along::Distance(500.1);
    refused(past);
    let mut nowhere = good.clone();
    nowhere.end.panel = 2;
    refused(nowhere);
    let mut back = good.clone();
    back.start.at = Along::Ratio(1.0);
    refused(back);
    let mut behind = good;
    behind.start.chord = Along::Distance(301.0);
    refused(behind);
}

#[test]
fn the_vertical_references() {
    // 2412 on 100 mm at 40 % of the chord: the camber is greatest there,
    // 2 mm, so the thickness is straight up and down: 5.80301 each way.
    let wing = wing(
        "2412",
        TrailingEdge::Standard,
        100.0,
        &[[100.0, 0.0, 0.0, 100.0]],
    );
    for (reference, y) in [
        (VerticalReference::Chord, 0.0),
        (VerticalReference::Camber, 2.0),
        (VerticalReference::Middle, 2.0),
        (VerticalReference::Upper, 7.80301),
        (VerticalReference::Lower, -3.80301),
    ] {
        let spec = SparSpec {
            reference,
            offset: 0.5,
            ..spar(1, SparSection::Rod { diameter: 2.0 }, [0.4, 0.4], 1)
        };
        let from = made(&wing, &spec, Allowances::default())[0].runs[0].from;
        near(from[0], 15.0, 1e-3);
        near(from[1], y + 0.5, 3e-4);
        near(from[2], 0.0, 1e-9);
    }
}

#[test]
fn a_bar_turns_about_its_axis() {
    let wing = prism();
    let turned = |rotation: f64| {
        let spec = SparSpec {
            rotation,
            ..spar(
                1,
                SparSection::Rectangle {
                    width: 10.0,
                    height: 4.0,
                },
                [0.25, 0.25],
                1,
            )
        };
        let [outer, _] = corners(&made(&wing, &spec, Allowances::default())[0]);
        outer
    };
    let expect = |found: Corners, expected: [Vec2; 4]| {
        for (p, q) in found.iter().zip(expected) {
            assert!(distance(*p, [q[0], q[1], 0.0]) < 1e-9, "{found:?}");
        }
    };
    expect(
        turned(0.0),
        [[-5.0, 2.0], [5.0, 2.0], [5.0, -2.0], [-5.0, -2.0]],
    );
    // The front edge goes up.
    expect(
        turned(FRAC_PI_2),
        [[2.0, 5.0], [2.0, -5.0], [-2.0, -5.0], [-2.0, 5.0]],
    );
}

/// Ribs square to a spar that is in one of the two panels only.
#[test]
fn ribs_are_square_to_a_spar_that_starts_at_a_station() {
    let bent = wing(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[200.0, 0.0, 0.0, 300.0], [200.0, 10.0, 20.0, 200.0]],
    );
    let mut outer = SparSpec {
        path: SparPath::PerPanel,
        ..spar(1, TUBE, [0.25, 0.25], 2)
    };
    outer.start.panel = 2;
    let shape = RibShape {
        orientation: Orientation::Spar(1),
        ..shape()
    };
    let ribs = group(Distribution::Count(2));
    for panels in [&[][..], &[2]] {
        let places = layout(&bent, panels, Half::default(), std::slice::from_ref(&ribs)).unwrap();
        let place = places
            .ribs
            .iter()
            .find(|r| (r.station - 200.0).abs() < 1e-9)
            .unwrap();
        let found = seat(
            &bent,
            panels,
            place,
            &shape,
            0.0,
            std::slice::from_ref(&outer),
        )
        .unwrap();
        let way = [10f64.to_radians().tan(), 20f64.to_radians().tan(), 1.0];
        let length = mitcad_vec3::norm(way);
        near(dot(found.normal, way) / length, 1.0, 1e-9);
    }
}

#[test]
fn members_meet_flush_at_the_stations() {
    let bent = wing(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[200.0, 0.0, 0.0, 300.0], [200.0, 10.0, 20.0, 200.0]],
    );
    let spec = SparSpec {
        path: SparPath::PerPanel,
        ..spar(1, TUBE, [0.25, 0.25], 2)
    };
    let found = made(&bent, &spec, Allowances::default());
    assert_eq!(found.iter().map(|m| m.panel).collect::<Vec<_>>(), [1, 2]);
    let (inner, outer) = (&found[0].runs[0], &found[1].runs[0]);
    assert!(distance(inner.to, outer.from) < 1e-9);
    let tip = [
        200.0 * 10f64.to_radians().tan(),
        200.0 * 20f64.to_radians().tan(),
        400.0,
    ];
    assert!(distance(outer.to, tip) < 1e-6);
    // Cut off in the station's plane: an ellipse on the leaning tube.
    near(outer.ends[0].normal()[2].abs(), 1.0, 1e-12);
    let SegmentGeometry::Ellipse {
        major_radius,
        minor_radius,
        ..
    } = outer.loops(0)[0][0].geometry
    else {
        panic!("a leaning tube has no circle there");
    };
    let length = distance(outer.from, outer.to);
    near(major_radius, 6.0 * length / 200.0, 1e-6);
    near(minor_radius, 6.0, 1e-9);

    // One body that bends: both of its runs end in the plane halfway.
    let spec = SparSpec {
        path: FOLLOW,
        ..spec
    };
    let found = made(&bent, &spec, Allowances::default());
    assert_eq!(found.len(), 1);
    let runs = &found[0].runs;
    assert_eq!(runs.len(), 2);
    let normal = runs[0].ends[1].normal();
    let along = |i: usize| {
        let way = mitcad_vec3::sub(runs[i].to, runs[i].from);
        dot(way, normal) / mitcad_vec3::norm(way)
    };
    near(along(0), along(1), 1e-9);
    // 400 mm from the root to the tip, straight.
    let spec = SparSpec {
        path: SparPath::Straight,
        ..spec
    };
    let straight = made(&bent, &spec, Allowances::default());
    assert_eq!(straight[0].runs.len(), 1);
    assert!(distance(straight[0].runs[0].to, tip) < 1e-6);
}

#[test]
fn caps_and_webs_lie_against_the_envelope() {
    let wing = prism();
    let section = exact(300.0);
    let skin = Allowances {
        upper: 1.5,
        lower: 1.0,
    };
    for (side, allowance) in [(Side::Upper, 1.5), (Side::Lower, 1.0)] {
        let cap = SparSection::Cap {
            side,
            width: 20.0,
            thickness: 1.0,
        };
        let [outer, _] = corners(&made(&wing, &spar(1, cap, [0.4, 0.4], 1), skin)[0]);
        // Its two corners against the surface, and those inside.
        let (against, inside) = match side {
            Side::Upper => ([outer[0], outer[1]], [outer[3], outer[2]]),
            Side::Lower => ([outer[3], outer[2]], [outer[0], outer[1]]),
        };
        near(distance(against[0], against[1]), 20.0, 1e-6);
        for (p, q) in against.into_iter().zip(inside) {
            near(away(&section, flat(p)), allowance, 0.002);
            near(distance(p, q), 1.0, 1e-9);
            assert!(q[1].abs() < p[1].abs());
        }
    }
    let web = SparSection::Web {
        thickness: 2.0,
        lower_margin: 0.5,
        upper_margin: 1.0,
    };
    let [outer, _] = corners(&made(&wing, &spar(1, web, [0.4, 0.4], 1), skin)[0]);
    for (p, [x, depth]) in outer
        .iter()
        .zip([[44.0, 2.5], [46.0, 2.5], [46.0, 1.5], [44.0, 1.5]])
    {
        near(p[0], x, 1e-6);
        near(away(&section, flat(*p)), depth, 0.002);
    }
}

#[test]
fn a_web_deeper_than_the_noses_radius_at_a_bend() {
    // The nose of 2412 on 240 mm has a radius of 3.8 mm. 5 mm inside the
    // surface the curves of two panels that meet at an angle run back there
    // and cross themselves, far in front of the web.
    let wing = wing(
        "2412",
        TrailingEdge::Standard,
        300.0,
        &[[400.0, 0.0, 2.0, 240.0], [300.0, 0.0, 8.0, 180.0]],
    );
    let web = SparSection::Web {
        thickness: 1.5,
        lower_margin: 4.0,
        upper_margin: 4.0,
    };
    let skin = Allowances {
        upper: 1.0,
        lower: 1.0,
    };
    let mut spec = spar(3, web, [0.5, 0.5], 2);
    spec.path = SparPath::PerPanel;
    let found = made(&wing, &spec, skin);
    assert_eq!(found.len(), 2);
    // At the station, over the chord there: the airfoil's own formula with
    // each point 5 mm in along its normal.
    let chord = 400.0 * 2f64.to_radians().tan();
    for corners in [corners(&found[0])[1], corners(&found[1])[0]] {
        for (p, height) in corners.iter().zip([12.37, 12.37, -3.02, -3.02]) {
            near(p[2], 400.0, 1e-9);
            near(p[0], 60.0, 0.76);
            near(p[1] - chord, height, 0.2);
        }
    }
}
