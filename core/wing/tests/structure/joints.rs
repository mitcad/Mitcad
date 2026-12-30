// SPDX-License-Identifier: MIT
//! Detachable joints (`docs/wings.md`, "Joints").

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_sketch::airfoil::TrailingEdge;
use mitcad_vec3::{distance, dot, sub, unit};
use mitcad_wing::joints::{JoinerForm, Joint, JointPart, JointSpec, joint};
use mitcad_wing::layout::Half;
use mitcad_wing::spars::{Run, RunSection};
use mitcad_wing::{Along, Boundary, SparSection, VerticalReference};

use crate::support::{near, wing};

/// Between two panels with dihedrals of 2 and 8 degrees.
fn made(form: JoinerForm, section: SparSection, sleeve: Option<f64>) -> Joint {
    let wing = wing(
        "2412",
        TrailingEdge::Standard,
        300.0,
        &[[400.0, 0.0, 2.0, 240.0], [300.0, 0.0, 8.0, 180.0]],
    );
    let spec = JointSpec {
        number: 1,
        at: Boundary::Panel(1),
        form,
        section,
        chord: Along::Ratio(0.45),
        reference: VerticalReference::Middle,
        offset: 0.0,
        depth: [110.0, 90.0],
        least_depth: None,
        clearance: 0.1,
        sleeve,
        pins: Vec::new(),
    };
    joint(&wing, &spec, Half::default()).unwrap()
}

fn axis(run: &Run) -> [f64; 3] {
    unit(sub(run.to, run.from)).unwrap()
}

const ROD: SparSection = SparSection::Rod { diameter: 8.0 };

#[test]
fn a_bent_rod_has_one_rim_where_it_bends() {
    let found = made(JoinerForm::Angled, ROD, None);
    let (part, joiner) = &found.parts[0];
    assert_eq!((*part, found.parts.len()), (JointPart::Joiner, 1));
    let [inner, outer] = &joiner.runs[..] else {
        panic!("{} runs", joiner.runs.len());
    };
    // Along the joiner into each side, and one line over the bend.
    near(distance(inner.from, inner.to), 110.0, 1e-9);
    near(distance(outer.from, outer.to), 90.0, 1e-9);
    assert!(distance(inner.to, outer.from) < 1e-9);
    assert_eq!(inner.ends[1], outer.ends[0]);
    // The plane is as steep to the one as to the other: an ellipse longer
    // than the rod by the cosine of half the bend, for both.
    let along = [axis(inner), axis(outer)].map(|way| dot(way, inner.ends[1].normal()));
    near(along[0], along[1], 1e-12);
    let half_bend = 0.5 * dot(axis(inner), axis(outer)).acos();
    assert!(half_bend > 0.04, "{half_bend}");
    let rims = [inner.loops(1), outer.loops(0)].map(|mut loops| {
        let SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } = loops.remove(0).remove(0).geometry
        else {
            panic!("no ellipse where the rod bends");
        };
        near(major_radius, 4.0 / half_bend.cos(), 1e-9);
        near(minor_radius, 4.0, 1e-9);
        (center, rotation)
    });
    near(rims[0].0[0], rims[1].0[0], 1e-9);
    near(rims[0].0[1], rims[1].0[1], 1e-9);
    // Turned the same way or by a half turn.
    near((rims[0].1 - rims[1].1).sin(), 0.0, 1e-7);
}

#[test]
fn a_bent_tube_of_four_sides_keeps_its_corners() {
    let bar = SparSection::RectangularTube {
        width: 6.0,
        height: 8.0,
        wall: 1.0,
    };
    let found = made(JoinerForm::Angled, bar, None);
    let runs = &found.parts[0].1.runs;
    let [
        RunSection::Corners {
            outer: before,
            bore: Some(bore_before),
            ..
        },
        RunSection::Corners {
            outer: after,
            bore: Some(bore_after),
            ..
        },
    ] = [runs[0].section, runs[1].section]
    else {
        panic!("a round section");
    };
    assert_eq!(before[1], after[0]);
    assert_eq!(bore_before[1], bore_after[0]);
    near(distance(before[0][0], before[0][1]), 6.0, 1e-9);
    near(distance(before[0][1], before[0][2]), 8.0, 1e-9);
}

#[test]
fn a_straight_joiner_and_the_sleeves() {
    let straight = made(JoinerForm::Straight, ROD, None);
    let runs = &straight.parts[0].1.runs;
    assert_eq!(runs.len(), 1);
    near(distance(runs[0].from, runs[0].to), 200.0, 1e-9);
    // Each sleeve ends in the station's plane, where the wing comes apart.
    let sleeved = made(JoinerForm::Angled, ROD, Some(0.6));
    for (part, end, other) in [
        (JointPart::InnerSleeve, 1, 0),
        (JointPart::OuterSleeve, 0, 1),
    ] {
        let (_, sleeve) = sleeved.parts.iter().find(|(p, _)| *p == part).unwrap();
        assert_eq!(sleeve.runs.len(), 1);
        let run = &sleeve.runs[0];
        assert!(run.ends[end].normal()[2].abs() > 1.0 - 1e-12);
        near(run.ends[end].origin[2], 400.0, 1e-9);
        assert!(run.ends[other].normal()[2].abs() < 1.0 - 1e-6);
        assert!(matches!(
            run.section,
            RunSection::Round { radius, bore: Some(bore) }
                if (radius - 4.7).abs() < 1e-12 && (bore - 4.1).abs() < 1e-12
        ));
    }
}
