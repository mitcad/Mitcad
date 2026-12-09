// SPDX-License-Identifier: MIT
//! Maintain Source Construction Mode of an offset (mitcad#3835) around a
//! whole loop of the automatic face outline (mitcad#3184): a copy made of
//! construction curves only bounds no profile, so the loop's profiles stay
//! as they were; an ordinary copy makes the loop bound profiles as before,
//! with the option or without.

use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::ids::{EntityUid, FeatureUid};
use crate::parameters::Parameters;
use crate::values::ValueInput;
use crate::{EntityKind, Projection, ProjectionSource, Ref};

/// The corners of the 60 x 40 face, counter-clockwise.
const CORNERS: [[f64; 2]; 4] = [[0.0, 0.0], [60.0, 0.0], [60.0, 40.0], [0.0, 40.0]];

/// A sketch with the face's outline as four lines of the automatic outline
/// projection, construction lines with `construction`.
fn outline(params: &mut Parameters, construction: bool) -> (SketchEdit<'_>, Vec<EntityUid>) {
    let mut edit = SketchEdit::new(SketchDef::default(), params, FeatureUid(3), "Sketch3");
    let points: Vec<EntityUid> = CORNERS.iter().map(|c| edit.add_point(*c)).collect();
    let lines: Vec<EntityUid> = (0..4)
        .map(|i| {
            edit.add_curve(EntityKind::Line {
                start: points[i],
                end: points[(i + 1) % 4],
                centerline: false,
            })
        })
        .collect();
    if construction {
        edit.set_construction(&lines, true).unwrap();
    }
    edit.def.projections.push(Projection {
        source: "F2:end".parse::<ProjectionSource>().unwrap(),
        body: None,
        entities: lines.iter().map(|id| Ref::Curve(*id)).collect(),
        link: None,
        by_geometry: true,
        section: false,
        chain: Vec::new(),
        after: None,
        outline: true,
        automatic: true,
        boundaries: Vec::new(),
        part: None,
    });
    (edit, lines)
}

fn construction(edit: &SketchEdit, id: EntityUid) -> bool {
    edit.def.entity(id).is_some_and(|e| e.construction)
}

/// The outline offset outward (3 mm to the right of the counter-clockwise
/// loop), with the option `keep`: whether its results are construction
/// lines, and whether the loop bounds profiles after.
fn offset_outward(construction_loop: bool, keep: bool) -> (Vec<bool>, bool) {
    let mut params = Parameters::default();
    let (mut edit, lines) = outline(&mut params, construction_loop);
    let (_, made) = edit
        .offset_cornered_keeping(&lines, &ValueInput::Number(3.0), false, keep)
        .unwrap();
    assert_eq!(made.len(), 4);
    let flags = made.iter().map(|id| construction(&edit, *id)).collect();
    let bounds = !edit.def.projections[0].boundaries.is_empty();
    (flags, bounds)
}

#[test]
fn a_construction_copy_of_the_outline_leaves_its_profiles_as_they_were() {
    let (flags, bounds) = offset_outward(true, true);
    assert_eq!(flags, vec![true; 4]);
    assert!(!bounds, "the loop's profiles as they were");
}

#[test]
fn an_ordinary_copy_of_the_outline_bounds_profiles_as_before() {
    for (construction_loop, keep) in [(false, true), (false, false), (true, false)] {
        let (flags, bounds) = offset_outward(construction_loop, keep);
        assert_eq!(flags, vec![false; 4], "{construction_loop} {keep}");
        assert!(bounds, "{construction_loop} {keep}");
    }
}

#[test]
fn the_option_is_stored_with_the_offset_and_left_out_when_off() {
    for keep in [true, false] {
        let mut params = Parameters::default();
        let (mut edit, lines) = outline(&mut params, false);
        let (id, _) = edit
            .offset_cornered_keeping(&lines, &ValueInput::Number(-3.0), false, keep)
            .unwrap();
        let record = edit.def.offsets.iter().find(|o| o.id == id).unwrap();
        assert_eq!(record.keep_construction, keep);
        let stored = record.map_value(&mut |_, p| Ok::<_, ()>(p.raw())).unwrap();
        let json = serde_json::to_value(stored).unwrap();
        assert_eq!(json.get("keep_construction").is_some(), keep, "{json}");
    }
}
