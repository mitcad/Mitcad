// SPDX-License-Identifier: MIT
//! The checks (`docs/wings.md`, "Checks").

use mitcad_sketch::airfoil::TrailingEdge;
use mitcad_wing::checks::{Finding, FindingKind, member_findings, rib_findings};
use mitcad_wing::envelope::flat_outline;
use mitcad_wing::openings::openings;
use mitcad_wing::spars::{Allowances, Member, RunSection, members};
use mitcad_wing::{
    Cutout, CutoutKind, Orientation, RibKey, RibShape, Side, SparPath, SparSection, SparSpec, Wing,
};

use crate::support::{away, exact, near, prism, seat_at, shape, spar, tapered, wing, wing_spec};

const NONE: Allowances = Allowances {
    upper: 0.0,
    lower: 0.0,
};

fn rod(diameter: f64) -> SparSection {
    SparSection::Rod { diameter }
}

fn all(wing: &Wing, spars: &[SparSpec], skin: Allowances) -> Vec<Member> {
    spars
        .iter()
        .flat_map(|s| members(wing, &[], s, skin).unwrap())
        .collect()
}

/// The findings of a rib in the middle of the straight wing, with rods of
/// these diameters `x` behind the leading edge and their cutouts.
fn on_rib(rods: &[(f64, f64, CutoutKind)], minimum: f64) -> Vec<Finding> {
    let wing = prism();
    let seat = seat_at(&wing, 250.0, &shape());
    let rib = flat_outline(&wing, &seat, &shape()).unwrap();
    let spars: Vec<SparSpec> = rods
        .iter()
        .enumerate()
        .map(|(i, (diameter, x, _))| spar(i as u32 + 1, rod(*diameter), [x / 300.0; 2], 1))
        .collect();
    let cutout = |number: u32| Cutout {
        kind: rods[number as usize - 1].2,
        clearance: 0.0,
    };
    let members = all(&wing, &spars, NONE);
    let found = openings(&seat, &rib, shape().mode, &members, &cutout).unwrap();
    let key: RibKey = "r1:x1".parse().unwrap();
    rib_findings(key, &seat, &rib, &found, minimum)
}

fn kinds(findings: &[Finding]) -> Vec<FindingKind> {
    findings.iter().map(|f| f.kind).collect()
}

#[test]
fn a_hole_with_room_is_fine() {
    let hole = CutoutKind::Hole;
    let found = on_rib(&[(12.0, 75.0, hole), (6.0, 150.0, hole)], 3.0);
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn little_material_is_measured() {
    let found = on_rib(&[(12.0, 90.0, CutoutKind::Hole)], 15.0);
    assert_eq!(kinds(&found), [FindingKind::LittleMaterial]);
    let left = away(&exact(300.0), [15.0, 0.0]) - 6.0;
    near(found[0].amount.unwrap(), left, 0.005);
    assert_eq!(found[0].spars, [1]);
    assert_eq!(found[0].points.len(), 2);
    near(found[0].points[0][2], 250.0, 1e-9);
    // 20 mm apart, 12 of them hole.
    let hole = CutoutKind::Hole;
    let found = on_rib(&[(12.0, 90.0, hole), (12.0, 110.0, hole)], 10.0);
    assert_eq!(kinds(&found), [FindingKind::LittleMaterial]);
    near(found[0].amount.unwrap(), 8.0, 0.005);
    assert_eq!(found[0].spars, [1, 2]);
}

#[test]
fn a_slot_has_its_material_on_the_other_side() {
    let slot = CutoutKind::SlotAbove;
    assert!(on_rib(&[(12.0, 90.0, slot)], 3.0).is_empty());
    let found = on_rib(&[(12.0, 90.0, slot)], 15.0);
    assert_eq!(kinds(&found), [FindingKind::LittleMaterial]);
    let left = away(&exact(300.0), [15.0, 0.0]) - 6.0;
    near(found[0].amount.unwrap(), left, 0.005);
}

/// At the nose the section is thinner than the rod: the slot goes through
/// below too.
#[test]
fn a_slot_through_its_closed_side() {
    for minimum in [0.0, 3.0] {
        let found = on_rib(&[(12.0, 3.0, CutoutKind::SlotAbove)], minimum);
        assert_eq!(kinds(&found), [FindingKind::SurfaceExit]);
        assert!(found[0].points.iter().any(|p| p[1] < 0.0));
    }
}

/// The section is 35.6 mm thick at the quarter chord.
#[test]
fn a_hole_through_the_outline() {
    let found = on_rib(&[(40.0, 75.0, CutoutKind::Hole)], 1.0);
    assert_eq!(
        kinds(&found),
        [FindingKind::SurfaceExit, FindingKind::Disconnected]
    );
    assert!(found[0].points.len() >= 4);
    for p in &found[1].points {
        near(p[0].hypot(p[1]), 20.0, 0.01);
    }
    assert_eq!(found[1].points.len(), 4);
}

#[test]
fn openings_that_run_together() {
    let hole = CutoutKind::Hole;
    let found = on_rib(&[(12.0, 75.0, hole), (12.0, 85.0, hole)], 1.0);
    assert_eq!(kinds(&found), [FindingKind::OverlappingOpenings]);
    // A slot from above and one from below that meet leave two pieces.
    let found = on_rib(
        &[
            (12.0, 75.0, CutoutKind::SlotAbove),
            (12.0, 80.0, CutoutKind::SlotBelow),
        ],
        0.0,
    );
    assert_eq!(
        kinds(&found),
        [FindingKind::OverlappingOpenings, FindingKind::Disconnected]
    );
    assert_eq!(found[1].spars, [1, 2]);
    // Beside each other they leave one.
    let found = on_rib(
        &[
            (12.0, 75.0, CutoutKind::SlotAbove),
            (12.0, 95.0, CutoutKind::SlotBelow),
        ],
        0.0,
    );
    assert!(found.is_empty(), "{found:?}");
}

#[test]
fn a_leaning_rib_past_the_end() {
    let wing = prism();
    let lean = RibShape {
        orientation: Orientation::Angle(0.4),
        ..shape()
    };
    let seat = seat_at(&wing, 480.0, &lean);
    let rib = flat_outline(&wing, &seat, &lean).unwrap();
    let key: RibKey = "r1:tip".parse().unwrap();
    let found = rib_findings(key, &seat, &rib, &[], 0.0);
    assert_eq!(kinds(&found), [FindingKind::PastEnd]);
    assert_eq!(found[0].rib, Some(key));
}

#[test]
fn a_member_out_of_the_envelope() {
    let wing = prism();
    let skin = Allowances {
        upper: 1.5,
        lower: 1.5,
    };
    let fits = all(&wing, &[spar(1, rod(12.0), [0.25, 0.25], 1)], skin);
    assert!(member_findings(&wing, skin, &fits).unwrap().is_empty());
    let large = all(&wing, &[spar(4, rod(40.0), [0.25, 0.25], 1)], skin);
    let found = member_findings(&wing, skin, &large).unwrap();
    assert_eq!(kinds(&found), [FindingKind::Envelope]);
    assert_eq!(found[0].spars, [4]);
    // As far as the radius is longer than the way from the middle to the
    // section, wherever round the circle that is.
    let section = exact(300.0);
    let out = |x: f64, radius: f64| radius - away(&section, [x, 0.0]);
    near(found[0].amount.unwrap(), out(0.0, 20.0) + 1.5, 0.001);
    let front = all(&wing, &[spar(4, rod(36.0), [0.1, 0.1], 1)], NONE);
    let found = member_findings(&wing, NONE, &front).unwrap();
    near(found[0].amount.unwrap(), out(-45.0, 18.0), 0.001);
    // Inside at the root, out of the thinner tip.
    let wing = tapered();
    let long = all(&wing, &[spar(1, rod(24.0), [0.25, 0.25], 1)], NONE);
    let found = member_findings(&wing, NONE, &long).unwrap();
    assert_eq!(kinds(&found), [FindingKind::Envelope]);
    near(found[0].points[0][2], 500.0, 1e-9);
}

/// The pieces of one spar, a body for each panel, where they do not go on.
#[test]
fn a_spar_from_one_panel_to_the_next() {
    let strip = |width: f64, path: SparPath, last: u32| SparSpec {
        path,
        ..spar(
            3,
            SparSection::Rectangle { width, height: 3.0 },
            [0.25, 0.25],
            last,
        )
    };
    // 4 degrees down over the first panel, none over the second: the
    // sections, as at the middle of each, are 2 degrees apart.
    let mut spec = wing_spec(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[300.0, 0.0, 0.0, 300.0]; 2],
    );
    for panel in &mut spec.panels {
        panel.outer.incidence = (-4f64).to_radians();
    }
    let twisted = Wing::new(&spec).unwrap();
    let of =
        |spar: SparSpec| member_findings(&twisted, NONE, &all(&twisted, &[spar], NONE)).unwrap();
    let found = of(strip(40.0, SparPath::PerPanel, 2));
    assert_eq!(kinds(&found), [FindingKind::PanelTransition]);
    assert_eq!(found[0].spars, [3]);
    near(found[0].points[0][2], 300.0, 1e-9);
    let step = 2.0 * 1f64.to_radians().sin() * 20f64.hypot(1.5);
    near(found[0].amount.unwrap(), step, 1e-6);
    // 0.216 mm at the corners is less than a tenth of 3 mm.
    assert!(of(strip(12.0, SparPath::PerPanel, 2)).is_empty());
    let follow = SparPath::Follow {
        sweep: true,
        dihedral: true,
        twist: true,
    };
    assert!(of(strip(40.0, follow, 2)).is_empty());
    // A panel between that the structure does not have.
    let three = wing(
        "0012",
        TrailingEdge::Standard,
        300.0,
        &[[200.0, 0.0, 0.0, 300.0]; 3],
    );
    let gap = |spar: &SparSpec, panels: &[u32]| {
        let made = members(&three, panels, spar, NONE).unwrap();
        member_findings(&three, NONE, &made).unwrap()
    };
    let pieces = strip(12.0, SparPath::PerPanel, 3);
    assert!(gap(&pieces, &[]).is_empty());
    let found = gap(&pieces, &[1, 3]);
    assert_eq!(kinds(&found), [FindingKind::PanelTransition]);
    near(found[0].amount.unwrap(), 200.0, 1e-9);
    near(found[0].points[0][2], 200.0, 1e-9);
    near(found[0].points[1][2], 400.0, 1e-9);
    assert!(gap(&strip(12.0, SparPath::Straight, 3), &[1, 3]).is_empty());
}

/// 6412 is hollow below: a flat cap that touches it with both its edges is
/// out between them. The number is from the polynomials, at 2000 places
/// along the cap.
#[test]
fn a_flat_cap_on_a_hollow_surface() {
    let wing = wing(
        "6412",
        TrailingEdge::Standard,
        300.0,
        &[[500.0, 0.0, 0.0, 300.0]],
    );
    let cap = SparSection::Cap {
        side: Side::Lower,
        width: 30.0,
        thickness: 1.0,
    };
    let found = all(&wing, &[spar(1, cap, [0.38, 0.38], 1)], NONE);
    let found = member_findings(&wing, NONE, &found).unwrap();
    assert_eq!(kinds(&found), [FindingKind::Envelope]);
    near(found[0].amount.unwrap(), 0.13413, 0.002);
}

#[test]
fn spars_through_each_other() {
    let wing = prism();
    let amount = |spars: &[SparSpec]| -> Option<f64> {
        let found = member_findings(&wing, NONE, &all(&wing, spars, NONE)).unwrap();
        assert!(
            found
                .iter()
                .all(|f| f.kind == FindingKind::SparInterference && f.spars == [1, 2]),
            "{found:?}"
        );
        assert!(found.len() < 2);
        found.first().and_then(|f| f.amount)
    };
    let at = |number: u32, section: SparSection, x: f64| spar(number, section, [x / 300.0; 2], 1);
    // Side by side: 10 and 13 mm apart.
    near(
        amount(&[at(1, rod(12.0), 80.0), at(2, rod(12.0), 90.0)]).unwrap(),
        2.0,
        1e-6,
    );
    assert_eq!(
        amount(&[at(1, rod(12.0), 80.0), at(2, rod(12.0), 93.0)]),
        None
    );
    // They cross: as deep as they are thick.
    let crossed = [
        spar(1, rod(8.0), [0.2, 0.4], 1),
        spar(2, rod(8.0), [0.4, 0.2], 1),
    ];
    near(amount(&crossed).unwrap(), 8.0, 1e-6);
    // The end of a rod beside another one: its nearest point is at 5.8 and
    // `y - 6`, 6.24 mm from the axis and then 5.97.
    let beside = |y: f64| SparSpec {
        path: SparPath::Custom(vec![[5.8, y, 250.0], [60.0, y, 250.0]]),
        ..at(2, rod(12.0), 90.0)
    };
    assert_eq!(amount(&[at(1, rod(12.0), 75.0), beside(8.3)]), None);
    assert!(amount(&[at(1, rod(12.0), 75.0), beside(7.4)]).is_some());
    // A joiner in a tube is in its bore, a thicker one in its wall.
    let tube = SparSection::Tube {
        diameter: 12.0,
        wall: 1.0,
    };
    assert_eq!(amount(&[at(1, tube, 90.0), at(2, rod(10.0), 90.0)]), None);
    assert!(amount(&[at(1, tube, 90.0), at(2, rod(10.2), 90.0)]).is_some());
}

#[test]
fn a_web_ends_under_its_cap() {
    let wing = prism();
    let cap = SparSection::Cap {
        side: Side::Upper,
        width: 20.0,
        thickness: 1.0,
    };
    let web = |upper_margin: f64| SparSection::Web {
        thickness: 2.0,
        lower_margin: 0.0,
        upper_margin,
    };
    let findings = |margin: f64| {
        let spars = [
            spar(1, cap, [0.3, 0.3], 1),
            spar(2, web(margin), [0.3, 0.3], 1),
        ];
        member_findings(&wing, NONE, &all(&wing, &spars, NONE)).unwrap()
    };
    assert!(findings(1.0).is_empty());
    let through = findings(0.0);
    assert_eq!(kinds(&through), [FindingKind::SparInterference]);
    let deep = through[0].amount.unwrap();
    assert!((1.0..1.3).contains(&deep), "{deep}");
}

/// A wide cap is flat 1.2 mm under the surface: that is room for its web
/// only, not for a rod that is 0.8 mm deep in it.
#[test]
fn a_rod_in_a_cap() {
    let wing = prism();
    let cap = SparSection::Cap {
        side: Side::Upper,
        width: 80.0,
        thickness: 1.0,
    };
    let cap = spar(1, cap, [0.35, 0.35], 1);
    let RunSection::Corners { outer, .. } =
        all(&wing, std::slice::from_ref(&cap), NONE)[0].runs[0].section
    else {
        panic!("a cap has corners");
    };
    let under = 0.5 * (outer[0][2][1] + outer[0][3][1]);
    let rod = SparSpec {
        offset: under + 0.8 - 6.0,
        ..spar(2, rod(12.0), [0.35, 0.35], 1)
    };
    let found = member_findings(&wing, NONE, &all(&wing, &[cap, rod], NONE)).unwrap();
    assert_eq!(kinds(&found), [FindingKind::SparInterference]);
    near(found[0].amount.unwrap(), 0.8, 0.03);
}
