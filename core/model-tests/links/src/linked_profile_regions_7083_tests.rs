// SPDX-License-Identifier: MIT
//! A region of a linked sketch given without a link of its own
//! (mitcad#7083), with the mock kernel: a sweep and a loft of Part take a
//! region of the sketch of Frame that their path or center line runs along,
//! linked in `datum_links`. Both components are moved and turned; what the
//! kernel is given lies where the design shows the sketch, beside the path,
//! also after Frame's occurrence moves:
//!
//! - added and edited without the link, the definition then holds the
//!   path's; a surface sweep's `curves` go with its regions;
//! - opened from a design saved without it, also a loft that has the same
//!   region with the link too;
//! - saved as a design of its own, with the sketch frozen in it;
//! - a region of Part's own sketch stays where it is while the path runs
//!   along that sketch seen at another occurrence of Part.

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, SaveComponentOptions};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|error| panic!("{command}: {error}"));
    serde_json::from_str(&answer).unwrap()
}

/// Adds a feature to the active component; it must build.
fn add(doc: &mut Document<MockKernel>, definition: &Value) -> FeatureUid {
    let added = command(doc, json!({"cmd": "add_feature", "def": definition}));
    let uid = serde_json::from_value(added["uid"].clone()).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    uid
}

/// The definition of `feature` as the model keeps it.
fn def_of(doc: &Document<MockKernel>, feature: FeatureUid) -> Value {
    let query = json!({"query": "feature", "uid": feature.to_string()});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    answer["def"].clone()
}

/// Frame turned a quarter about Z and moved by `offset`.
fn frame_at(offset: [f64; 3]) -> Transform {
    Transform::translation(offset)
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap())
}

/// Part turned a quarter about X and moved.
fn part_at() -> Transform {
    Transform::translation([0.0, 50.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [1.0, 0.0, 0.0], FRAC_PI_2).unwrap())
}

/// Where Frame is, and where it is moved to.
const PLACED: [f64; 3] = [100.0, 0.0, 7.0];
const MOVED: [f64; 3] = [-30.0, 12.0, 60.0];

const BASE: [[f64; 3]; 4] = [
    [0.0, 0.0, 0.0],
    [20.0, 0.0, 0.0],
    [20.0, 10.0, 0.0],
    [0.0, 10.0, 0.0],
];
const UP: [[f64; 3]; 2] = [[10.0, 5.0, 0.0], [10.0, 5.0, 40.0]];
const REGION: &str = "r{c7[c10,c8],c8[c7,c9],c9[c8,c10],c10[c9,c7]}";

/// A 3D sketch on XY: the rectangle `BASE` (c7 to c10, `REGION`) and the
/// line `UP` from its middle (c11).
fn space(doc: &mut Document<MockKernel>) -> FeatureUid {
    let points: Vec<Value> = BASE
        .iter()
        .chain(&UP)
        .enumerate()
        .map(|(i, at)| json!({"id": format!("p{}", i + 1), "at": at}))
        .collect();
    let line = |id: u32, start: u32, end: u32| {
        json!({"id": format!("c{id}"), "type": "line",
               "start": format!("p{start}"), "end": format!("p{end}")})
    };
    add(
        doc,
        &json!({"type": "spatial_sketch", "support": "xy", "points": points,
                "curves": [line(7, 1, 2), line(8, 2, 3), line(9, 3, 4), line(10, 4, 1),
                           line(11, 5, 6)]}),
    )
}

/// The same rectangle in a planar sketch on XY and a line beside it (c11).
fn flat(doc: &mut Document<MockKernel>) -> FeatureUid {
    let points: Vec<Value> = BASE
        .iter()
        .chain(&BESIDE)
        .enumerate()
        .map(|(i, at)| json!({"id": format!("p{}", i + 1), "type": "point", "at": [at[0], at[1]]}))
        .collect();
    let line = |id: u32, start: u32, end: u32| {
        json!({"id": format!("c{id}"), "type": "line",
               "start": format!("p{start}"), "end": format!("p{end}")})
    };
    let mut entities = points;
    entities.extend([
        line(7, 1, 2),
        line(8, 2, 3),
        line(9, 3, 4),
        line(10, 4, 1),
        line(11, 5, 6),
    ]);
    add(
        doc,
        &json!({"type": "sketch", "plane": "xy", "entities": entities}),
    )
}

const BESIDE: [[f64; 3]; 2] = [[30.0, 0.0, 0.0], [30.0, 40.0, 0.0]];

/// A circle of radius 4 about the origin of the active component's XY.
fn circle(doc: &mut Document<MockKernel>) -> FeatureUid {
    add(
        doc,
        &json!({"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "c2", "type": "circle", "center": "p1", "radius": 4}]}),
    )
}

/// `datum_links` of `sketch` seen at `source`, the feature at `target`.
fn links(sketch: FeatureUid, source: OccurrenceUid, target: OccurrenceUid) -> Value {
    let mut links = serde_json::Map::new();
    links.insert(
        sketch.to_string(),
        json!({"source": source.to_string(), "target": target.to_string()}),
    );
    Value::Object(links)
}

/// A sweep of the region of `sketch` along its line, no link on the region.
fn sweep(sketch: FeatureUid, links: &Value) -> Value {
    json!({"type": "sweep", "operation": "new_body",
           "profiles": [{"sketch": sketch.to_string(), "region": REGION}],
           "path": {"spatial_sketch": sketch.to_string(), "curves": ["c11"]},
           "datum_links": links})
}

/// A loft of the region of `sketch` and the circle of `own` along the
/// line, no link on either section.
fn loft(sketch: FeatureUid, own: FeatureUid, links: &Value) -> Value {
    json!({"type": "loft", "operation": "new_body",
           "sections": [
               {"type": "profile", "sketch": sketch.to_string(), "region": REGION},
               {"type": "profile", "sketch": own.to_string(), "region": "r{c2}"}],
           "centerline": {"spatial_sketch": sketch.to_string(), "curves": ["c11"]},
           "datum_links": links})
}

struct Design {
    doc: Document<MockKernel>,
    frame: OccurrenceUid,
    part: OccurrenceUid,
    part_component: ComponentUid,
    /// The sketch of Frame.
    sketch: FeatureUid,
    /// The circle of Part.
    own: FeatureUid,
    /// The paths' link to the sketch.
    links: Value,
}

/// Frame:1 with the sketch `draw` makes, and Part:1, active, with a circle.
fn design(draw: fn(&mut Document<MockKernel>) -> FeatureUid) -> Design {
    let mut doc = Document::new(MockKernel::default());
    let (_, frame) = doc
        .create_component(Some("Frame"), frame_at(PLACED), true)
        .unwrap();
    let sketch = draw(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (part_component, part) = doc.create_component(Some("Part"), part_at(), true).unwrap();
    let own = circle(&mut doc);
    Design {
        links: links(sketch, frame, part),
        doc,
        frame,
        part,
        part_component,
        sketch,
        own,
    }
}

/// What the kernel was given for `feature` in its last `calls` calls, one
/// outline after another, in Part's coordinates.
fn given(doc: &Document<MockKernel>, feature: FeatureUid, calls: usize) -> Vec<Vec<[f64; 3]>> {
    assert_eq!(doc.status(feature), Some(&FeatureStatus::Ok));
    let recorded = doc.kernel().given_outlines.borrow();
    let mut last: Vec<_> = recorded
        .iter()
        .rev()
        .filter(|(made, _)| *made == feature)
        .take(calls)
        .map(|(_, outlines)| outlines.clone())
        .collect();
    assert_eq!(last.len(), calls, "{feature} was not made");
    last.reverse();
    last.concat()
}

/// The ends of the line the sweep or the loft's center line was last given,
/// in Part's coordinates.
fn path(doc: &Document<MockKernel>, feature: FeatureUid, center_line: bool) -> Vec<[f64; 3]> {
    let kernel = doc.kernel();
    let paths = if center_line {
        kernel.guide_paths.borrow()
    } else {
        kernel.swept_paths.borrow()
    };
    let (_, path) = paths
        .iter()
        .rev()
        .find(|(made, _)| *made == feature)
        .unwrap_or_else(|| panic!("{feature} was made along no path"));
    path.iter()
        .flat_map(|piece| match &piece.curve {
            Curve3::Line { start, end } => [*start, *end],
            other => panic!("not a line: {other:?}"),
        })
        .collect()
}

/// The points `got` of Part, seen at `part_at`, are the points `local` of
/// what `place` places in the design, whichever way round.
fn assert_points(got: &[[f64; 3]], local: &[[f64; 3]], place: &Transform, what: &str) {
    let near = |a: &[f64; 3], b: &[f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-6);
    let got: Vec<[f64; 3]> = got.iter().map(|p| part_at().apply_point(*p)).collect();
    let want: Vec<[f64; 3]> = local.iter().map(|p| place.apply_point(*p)).collect();
    assert!(
        got.iter().all(|p| want.iter().any(|q| near(p, q)))
            && want.iter().all(|q| got.iter().any(|p| near(p, q))),
        "{what}: {got:?} against {want:?}"
    );
}

/// The section is Part's own circle where Part has it.
fn assert_own_circle(points: &[[f64; 3]], what: &str) {
    assert!(
        !points.is_empty()
            && points
                .iter()
                .all(|p| (p[0].hypot(p[1]) - 4.0).abs() < 1e-6 && p[2].abs() < 1e-6),
        "{what}: {points:?}"
    );
}

/// The sweep and the loft lie where the design shows Frame, at `offset`.
fn assert_shown(
    doc: &Document<MockKernel>,
    sweep: FeatureUid,
    loft: FeatureUid,
    offset: [f64; 3],
    what: &str,
) {
    let place = frame_at(offset);
    let swept = given(doc, sweep, 1);
    assert_eq!(swept.len(), 1, "{what}: {swept:?}");
    assert_points(&swept[0], &BASE, &place, what);
    assert_points(&path(doc, sweep, false), &UP, &place, what);
    let sections = given(doc, loft, 1);
    assert_eq!(sections.len(), 2, "{what}: {sections:?}");
    assert_points(&sections[0], &BASE, &place, what);
    assert_own_circle(&sections[1], what);
    assert_points(&path(doc, loft, true), &UP, &place, what);
}

/// Takes the link off every region of a design file; how many had one.
fn unlink_regions(value: &mut Value) -> usize {
    match value {
        Value::Object(fields) => {
            let own = usize::from(fields.contains_key("region") && fields.remove("link").is_some());
            own + fields.values_mut().map(unlink_regions).sum::<usize>()
        }
        Value::Array(items) => items.iter_mut().map(unlink_regions).sum(),
        _ => 0,
    }
}

/// The sections of the only loft of a design file.
fn loft_sections(value: &mut Value) -> Option<&mut Vec<Value>> {
    match value {
        Value::Object(fields) => {
            if fields.get("type").is_some_and(|t| t == "loft") {
                return fields.get_mut("sections").and_then(Value::as_array_mut);
            }
            fields.values_mut().find_map(loft_sections)
        }
        Value::Array(items) => items.iter_mut().find_map(loft_sections),
        _ => None,
    }
}

fn opened(file: &Value) -> Document<MockKernel> {
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    doc
}

#[test]
fn regions_without_a_link_lie_where_the_design_shows_the_path() {
    let mut d = design(space);
    let link = d.links[d.sketch.to_string()].clone();
    let sweep_def = sweep(d.sketch, &d.links);
    let loft_def = loft(d.sketch, d.own, &d.links);
    let swept = add(&mut d.doc, &sweep_def);
    let lofted = add(&mut d.doc, &loft_def);
    assert_shown(&d.doc, swept, lofted, PLACED, "added");
    // Edited without the links: the same.
    for (uid, def) in [(swept, &sweep_def), (lofted, &loft_def)] {
        command(
            &mut d.doc,
            json!({"cmd": "edit_feature", "uid": uid.to_string(), "def": def}),
        );
    }
    assert_shown(&d.doc, swept, lofted, PLACED, "edited");
    // The regions hold the path's link, Part's own circle none.
    assert_eq!(def_of(&d.doc, swept)["profiles"][0]["link"], link);
    let sections = def_of(&d.doc, lofted)["sections"].clone();
    assert_eq!(sections[0]["link"], link, "{sections}");
    assert!(sections[1].get("link").is_none(), "{sections}");
    d.doc
        .set_occurrence_transform(d.frame, frame_at(MOVED), false)
        .unwrap();
    assert_shown(&d.doc, swept, lofted, MOVED, "moved");
}

#[test]
fn curves_beside_a_region_without_a_link_go_with_it() {
    let mut d = design(space);
    let mut def = sweep(d.sketch, &d.links);
    def["surface"] = json!(true);
    def["curves"] = json!({"sketch": d.sketch.to_string(), "curves": ["c7"]});
    let swept = add(&mut d.doc, &def);
    // The region's walls and the curve's.
    let outlines = given(&d.doc, swept, 2);
    assert_eq!(outlines.len(), 2, "{outlines:?}");
    let place = frame_at(PLACED);
    assert_points(&outlines[0], &BASE, &place, "the region");
    assert_points(&outlines[1], &BASE[..2], &place, "the curve");
    assert_points(&path(&d.doc, swept, false), &UP, &place, "the path");
}

#[test]
fn a_design_saved_with_regions_without_a_link_opens_where_it_shows_them() {
    let mut d = design(space);
    let (sweep_def, loft_def) = (sweep(d.sketch, &d.links), loft(d.sketch, d.own, &d.links));
    let swept = add(&mut d.doc, &sweep_def);
    let lofted = add(&mut d.doc, &loft_def);
    let mut file: Value = serde_json::from_str(&d.doc.to_json()).unwrap();
    assert_eq!(unlink_regions(&mut file), 2, "{file}");
    let mut doc = opened(&file);
    assert_shown(&doc, swept, lofted, PLACED, "opened");
    doc.set_occurrence_transform(d.frame, frame_at(MOVED), false)
        .unwrap();
    assert_shown(&doc, swept, lofted, MOVED, "opened and moved");

    // A loft of the region without the link and with it: at two places when
    // it was saved, now at one. It opens; written again it is refused.
    let mut file: Value = serde_json::from_str(&d.doc.to_json()).unwrap();
    let sections = loft_sections(&mut file).expect("the loft");
    let mut unlinked = sections[0].clone();
    assert_eq!(unlink_regions(&mut unlinked), 1, "{unlinked}");
    sections[1] = unlinked;
    let mut doc = opened(&file);
    let sections = given(&doc, lofted, 1);
    assert_eq!(sections.len(), 2, "{sections:?}");
    for points in &sections {
        assert_points(points, &BASE, &frame_at(PLACED), "the region twice");
    }
    let twice = def_of(&doc, lofted);
    let refused = doc
        .command(
            &json!({"cmd": "edit_feature", "uid": lofted.to_string(), "def": twice}).to_string(),
        )
        .expect_err("one region as two sections")
        .to_string();
    assert!(refused.contains("listed more than once"), "{refused}");
}

#[test]
fn a_region_without_a_link_is_frozen_with_the_path_when_part_is_saved() {
    let mut d = design(flat);
    let mut def = sweep(d.sketch, &d.links);
    def["path"] = json!({"sketch": d.sketch.to_string(), "curves": ["c11"]});
    let swept = add(&mut d.doc, &def);
    let place = frame_at(PLACED);
    assert_points(&given(&d.doc, swept, 1)[0], &BASE, &place, "the region");
    let dir = mitcad_model::testing::unique_temp_path("7083-save");
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("part.mitcad");
    d.doc
        .save_component_as_design(d.part_component, &file, &SaveComponentOptions::default())
        .unwrap();
    let text = std::fs::read_to_string(&file).unwrap();
    let mut saved = Document::from_json_at(&text, &file, MockKernel::default()).unwrap();
    saved.recompute();
    let swept = saved
        .features()
        .find(|f| f.def.type_name() == "sweep")
        .expect("the sweep")
        .uid;
    let def = def_of(&saved, swept);
    assert!(def["profiles"][0].get("link").is_none(), "{def}");
    assert!(def.get("datum_links").is_none(), "{def}");
    assert_points(&given(&saved, swept, 1)[0], &BASE, &place, "saved");
    assert_points(&path(&saved, swept, false), &BESIDE, &place, "saved path");
}

#[test]
fn a_region_of_the_own_sketch_stays_while_the_path_is_at_another_occurrence() {
    let mut d = design(space);
    let other = d
        .doc
        .add_occurrence(d.part_component, ComponentUid::ROOT, frame_at(PLACED))
        .unwrap();
    let sketch = space(&mut d.doc);
    let links = links(sketch, other, d.part);
    let (sweep_def, loft_def) = (sweep(sketch, &links), loft(sketch, d.own, &links));
    let swept = add(&mut d.doc, &sweep_def);
    let lofted = add(&mut d.doc, &loft_def);
    let assert_stays = |doc: &Document<MockKernel>, offset: [f64; 3], what: &str| {
        for (feature, center_line) in [(swept, false), (lofted, true)] {
            assert_points(&given(doc, feature, 1)[0], &BASE, &part_at(), what);
            let path = path(doc, feature, center_line);
            assert_points(&path, &UP, &frame_at(offset), what);
        }
        for (feature, field) in [(swept, "profiles"), (lofted, "sections")] {
            let def = def_of(doc, feature);
            assert!(def[field][0].get("link").is_none(), "{what}: {def}");
        }
    };
    assert_stays(&d.doc, PLACED, "added");
    d.doc
        .set_occurrence_transform(other, frame_at(MOVED), false)
        .unwrap();
    assert_stays(&d.doc, MOVED, "moved");
    let file: Value = serde_json::from_str(&d.doc.to_json()).unwrap();
    assert_stays(&opened(&file), MOVED, "opened");
}
