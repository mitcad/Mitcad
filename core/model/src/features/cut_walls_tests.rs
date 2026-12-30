// SPDX-License-Identifier: MIT
//! A cut's wall in a sheet found by the cut's own name and by the sheet's
//! (mitcad#7447), on hand-made shapes and records.

use super::*;
use crate::features::renamed::{Cause, Lost, find_name};
use crate::ids::{BodyUid, ComponentUid};
use crate::recompute::Versioned;
use crate::sheet::{CutWall, SheetState};
use crate::testing::{MockKernel, MockShape};
use crate::topo::TopoName;

const FRONT: &str = "F3:sheet_front(0)";
const BACK: &str = "F3:sheet_back(0)";

/// The wall of the rebuilt sheet along the cut's curve `slot`.
fn sheet_name(slot: u32) -> String {
    format!("F3:sheet_side0(F5:sheet_curve({slot}))")
}

fn between(a: &str, b: &str) -> String {
    EdgeName::new(a.parse().unwrap(), b.parse().unwrap()).to_string()
}

/// The sheet with holes of these walls, their rims on both sides, and more
/// faces.
fn sheet(walls: &[&str], more: &[&str]) -> MockShape {
    let face = |name: &str| -> FaceName { name.parse().unwrap() };
    MockShape {
        history: "sheet".into(),
        faces: [FRONT, BACK]
            .iter()
            .chain(walls)
            .chain(more)
            .map(|name| face(name))
            .collect(),
        edges: walls
            .iter()
            .flat_map(|wall| [(face(FRONT), face(wall)), (face(BACK), face(wall))])
            .collect(),
        bounds: None,
        parts: Vec::new(),
        prisms: Vec::new(),
    }
}

/// The panel `slot` of the sheet feature `feature`.
fn panel(feature: u64, slot: u32) -> SheetDomainRef {
    SheetDomainRef::Panel(PanelId {
        feature: FeatureUid(feature),
        slot,
    })
}

/// The states of sheets F3.b0, F3.b1 and on, each with the cut's walls by
/// their curves' numbers, in the panel of F3 with the sheet's number.
fn records(sheets: &[&[(u32, &'static str)]]) -> SheetStates {
    let placed: Vec<Vec<_>> = (0..)
        .zip(sheets)
        .map(|(index, walls)| {
            walls
                .iter()
                .map(|(slot, face)| (panel(3, index), *slot, *face))
                .collect()
        })
        .collect();
    placed_records(&placed)
}

/// [`records`] with the panel or bend of each wall.
fn placed_records(sheets: &[Vec<(SheetDomainRef, u32, &str)>]) -> SheetStates {
    let state = |index: u32, walls: &[(SheetDomainRef, u32, &str)]| SheetState {
        schema: 2,
        algorithm: 2,
        body: BodyUid::new(FeatureUid(3), index),
        owner: ComponentUid::ROOT,
        shape_generation: String::new(),
        rules: FeatureUid(1),
        rules_version: String::new(),
        panels: Vec::new(),
        charts: Vec::new(),
        bends: Vec::new(),
        joins: Vec::new(),
        opened: Vec::new(),
        opened_panels: Vec::new(),
        lineage: Vec::new(),
        overlays: Vec::new(),
        gaps: Vec::new(),
        cut_walls: walls
            .iter()
            .map(|(domain, slot, face)| CutWall {
                domain: *domain,
                curve: SheetCurveId::Generated {
                    feature: FeatureUid(5),
                    slot: *slot,
                },
                face: face.parse().unwrap(),
                copy: None,
                of: None,
            })
            .collect(),
        copiers: Vec::new(),
        invalidated: None,
        blockers: Vec::new(),
        approximation: None,
    };
    (0..)
        .zip(sheets)
        .map(|(index, walls)| {
            let value = state(index, walls);
            (value.body, Versioned { version: 0, value })
        })
        .collect()
}

/// What `name` finds on the shape: the name found, which must need no
/// warning, or why it finds nothing.
fn found(shape: &MockShape, sheets: &SheetStates, name: &str) -> Result<String, Lost> {
    let name: TopoName = name.parse().unwrap();
    let walls = CutWalls::of(Some(sheets));
    find_name(&MockKernel::default(), shape, walls, &name).map(|again| {
        let (again, _) = again.expect("the shape has another name for it");
        assert!(
            again.cause.is_none(),
            "{name} warns of a change nobody made"
        );
        again.name.to_string()
    })
}

/// The hole's wall, its rim and a rounding of the rim, each way: on the
/// sheet built again by the cut's names, on the sheet as the cut left it by
/// the sheet's.
#[test]
fn a_holes_wall_is_found_by_its_other_name() {
    let sheets = records(&[&[(0, "F5:side(c1)"), (1, "F5:side(c2)")]]);
    let named = |first: &str, second: &str| {
        let rim = between(FRONT, first);
        let round = format!("F8:fillet({rim})");
        (
            sheet(&[first, second], &[&round]),
            [first.to_owned(), rim, round],
        )
    };
    let (cut, by_cut) = named("F5:side(c1)", "F5:side(c2)");
    let (built_again, by_sheet) = named(&sheet_name(0), &sheet_name(1));
    for (own, other) in by_cut.iter().zip(&by_sheet) {
        assert_eq!(found(&built_again, &sheets, own).as_ref(), Ok(other));
        assert_eq!(found(&cut, &sheets, other).as_ref(), Ok(own));
    }
}

/// A hole that is gone stays gone, also beside another hole of the same cut
/// or where two sheets tell different walls of one curve; a wall that is
/// two walls of the sheet now is a question that says so.
#[test]
fn a_gone_hole_is_lost_and_two_walls_are_ambiguous() {
    let one = sheet(&[&sheet_name(0)], &[]);
    let rim = between(FRONT, "F5:side(c1)");
    // The cut's other hole is the one left.
    let other = records(&[&[(0, "F5:side(c2)")]]);
    // Neither sheet's panel is the wall's: which record is meant is open.
    let apart = records(&[&[], &[(0, "F5:side(c1)")], &[(0, "F5:side(c2)")]]);
    for sheets in [&other, &apart] {
        for name in ["F5:side(c1)", &rim] {
            assert_eq!(found(&one, sheets, name), Err(Lost::Gone), "{name}");
        }
    }

    let two = sheet(&[&sheet_name(0), &sheet_name(1)], &[]);
    let pieces = records(&[&[(0, "F5:side(c1)#0"), (1, "F5:side(c1)#1")]]);
    for name in ["F5:side(c1)", &rim] {
        let Err(Lost::Ambiguous(message)) = found(&two, &pieces, name) else {
            panic!("{name} is one of two walls");
        };
        let said = crate::notice::FeatureError::from_text(&message).message;
        assert!(said.contains("could be any of 2 walls"), "{name}: {said}");
    }
    // Each piece by its number is one wall.
    assert_eq!(found(&two, &pieces, "F5:side(c1)#1"), Ok(sheet_name(1)));
}

/// A colour set on a hole's wall of the rebuilt sheet stays that hole's: with
/// the hole gone, the cut's other hole has its curve's number, and so the
/// name the wall had (mitcad#7450).
#[test]
fn a_gone_holes_colour_does_not_go_to_the_cuts_other_hole() {
    let faces = |names: &[&str]| -> Vec<Vec<FaceName>> {
        names.iter().map(|n| vec![n.parse().unwrap()]).collect()
    };
    let sheets = records(&[&[(0, "F5:side(c1)"), (1, "F5:side(c2)")]]);
    let own = OwnNames::of(CutWalls::of(Some(&sheets)));
    let both = faces(&[FRONT, &sheet_name(0), &sheet_name(1)]);
    let finder = FaceFinder::new(&both, &own);
    let name: FaceName = sheet_name(0).parse().unwrap();
    let kept = finder.kept_name(&name, true).unwrap();
    assert_eq!(kept.to_string(), "F5:side(c1)");
    assert_eq!(finder.found(&kept), [(1, &name)]);

    let sheets = records(&[&[(0, "F5:side(c2)")]]);
    let own = OwnNames::of(CutWalls::of(Some(&sheets)));
    let one = faces(&[FRONT, &sheet_name(0)]);
    assert!(FaceFinder::new(&one, &own).found(&kept).is_empty());
}

const BEND_FRONT: &str = "F4:sheet_bend_front(0)";
const FLANGE_FRONT: &str = "F4:sheet_front(0)";
/// A cut's wall through the panel of F3, the bend of F4 and its panel, and
/// what the sheet built again calls it in each.
const LONG: &str = "F5:start(r{c1})";
const IN_PANEL: &str = "F3:sheet_side0(F5:sheet_curve(0))";
const IN_BEND: &str = "F4:sheet_bend_side0(F5:sheet_curve(1))";
const IN_FLANGE: &str = "F4:sheet_side0(F5:sheet_curve(2))";
/// The cut's wall in the flange alone.
const SHORT: &str = "F5:side(c1)";
const SHORT_IN_FLANGE: &str = "F4:sheet_side0(F5:sheet_curve(3))";

fn across_a_bend() -> SheetStates {
    let bend = SheetDomainRef::Bend(BendId {
        feature: FeatureUid(4),
        slot: 0,
    });
    placed_records(&[vec![
        (panel(3, 0), 0, LONG),
        (bend, 1, LONG),
        (panel(4, 0), 2, LONG),
        (panel(4, 0), 3, SHORT),
    ]])
}

/// A sheet with a bend and these walls, each with the surface it meets.
fn bent(walls: &[(&str, &str)]) -> MockShape {
    let mut shape = sheet(&[], &[BEND_FRONT, FLANGE_FRONT]);
    for (surface, wall) in walls {
        let wall: FaceName = wall.parse().unwrap();
        if !shape.faces.contains(&wall) {
            shape.faces.push(wall.clone());
        }
        shape.edges.push((surface.parse().unwrap(), wall));
    }
    shape
}

/// A hole across a bend (mitcad#7766): its rim in the panel, in the bend and
/// in the flange, and a wall in one of them, each way without a warning. The
/// long wall is three walls of the sheet built again, which the cut's name
/// for it does not tell apart.
#[test]
fn a_hole_across_a_bend_is_found_by_its_other_name() {
    let sheets = across_a_bend();
    let own = [
        (FRONT, LONG),
        (BEND_FRONT, LONG),
        (FLANGE_FRONT, LONG),
        (FLANGE_FRONT, SHORT),
    ];
    let other = [
        (FRONT, IN_PANEL),
        (BEND_FRONT, IN_BEND),
        (FLANGE_FRONT, IN_FLANGE),
        (FLANGE_FRONT, SHORT_IN_FLANGE),
    ];
    let (cut, built_again) = (bent(&own), bent(&other));
    for ((surface, by_cut), (_, by_sheet)) in own.iter().zip(&other) {
        let (by_cut, by_sheet) = (between(surface, by_cut), between(surface, by_sheet));
        assert_eq!(
            found(&built_again, &sheets, &by_cut).as_ref(),
            Ok(&by_sheet)
        );
        assert_eq!(found(&cut, &sheets, &by_sheet).as_ref(), Ok(&by_cut));
    }
    let short = found(&built_again, &sheets, SHORT);
    assert_eq!(short.as_deref(), Ok(SHORT_IN_FLANGE));
    assert_eq!(found(&cut, &sheets, SHORT_IN_FLANGE).as_deref(), Ok(SHORT));
    assert!(matches!(
        found(&built_again, &sheets, LONG),
        Err(Lost::Ambiguous(_))
    ));

    // The wall in the bend alone finds the cut's whole wall and says so.
    let name: TopoName = IN_BEND.parse().unwrap();
    let whole = find_name(
        &MockKernel::default(),
        &cut,
        CutWalls::of(Some(&sheets)),
        &name,
    );
    let (whole, _) = whole.unwrap().expect("the cut's wall");
    assert_eq!(whole.name.to_string(), LONG);
    assert_eq!(whole.cause, Some(Cause::Joined));
}

/// A hole across a bend that is gone, whole or in the bend alone, is lost:
/// the rest of its wall in the panels is not taken for it.
#[test]
fn a_gone_hole_across_a_bend_is_lost() {
    let sheets = across_a_bend();
    let in_bend = [between(BEND_FRONT, LONG), between(BEND_FRONT, IN_BEND)];
    let left = bent(&[(FRONT, IN_PANEL)]);
    for name in in_bend.iter().map(String::as_str).chain([IN_BEND, SHORT]) {
        assert_eq!(found(&left, &sheets, name), Err(Lost::Gone), "{name}");
    }
    let none = bent(&[]);
    for name in in_bend.iter().map(String::as_str).chain([LONG, IN_BEND]) {
        assert_eq!(found(&none, &sheets, name), Err(Lost::Gone), "{name}");
    }
}
