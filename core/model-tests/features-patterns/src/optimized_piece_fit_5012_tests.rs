// SPDX-License-Identifier: MIT
//! An optimized pattern of a cut whose tool is two separate slots
//! (mitcad#5012): a slot's copy that would leave a face of the tool in the
//! body where the original slot left none (its floor on a wall below the
//! plate the original goes through) does not fit and is left out; the
//! other slot's copy at the same element stays. Identical cuts every copy.
//!
//! The mock kernel's booleans keep every face of the tool unless
//! `lose` names it: the original slots' floors are lost (they lie on the
//! plate's far face), and so are the floors of the first slot's copies,
//! while the second slot's copies keep theirs, as a wall under them would.
//!
//! A copy that leaves the same faces of the tool but is bounded by another
//! kind of body face than its original (the block's side besides its top)
//! does not fit either.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::{Document, FeatureStatus};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

/// The names of the block's faces.
fn faces(doc: &Document<MockKernel>) -> Vec<String> {
    let uid: BodyUid = "F2.b0".parse().unwrap();
    doc.body_shape(uid)
        .expect("the block")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn face(name: &str) -> FaceName {
    name.parse()
        .unwrap_or_else(|e| panic!("face name {name}: {e:?}"))
}

/// The floor of the slot of `region` that extrusion `cut` made: the end
/// face of its extrusion.
fn floor(cut: FeatureUid, region: impl std::fmt::Display) -> String {
    format!("{cut}:end({region})")
}

/// That floor's copy at `element` of `pattern`.
fn copy_floor(
    pattern: FeatureUid,
    element: u32,
    cut: FeatureUid,
    region: impl std::fmt::Display,
) -> String {
    format!("{pattern}:inst{element}({})", floor(cut, region))
}

/// The circle that bounds the one-circle `region` (`r{c3}` gives `c3`).
fn circle(region: impl std::fmt::Display) -> String {
    let name = region.to_string();
    name.trim_start_matches("r{")
        .trim_end_matches('}')
        .to_owned()
}

/// The side of the slot of `cut` in `region`.
fn original_side(cut: FeatureUid, region: impl std::fmt::Display) -> String {
    format!("{cut}:side({})", circle(region))
}

/// That side's copy at `element` of `pattern`.
fn side(
    pattern: FeatureUid,
    element: u32,
    cut: FeatureUid,
    region: impl std::fmt::Display,
) -> String {
    format!("{pattern}:inst{element}({})", original_side(cut, region))
}

/// A row of three, 20 mm apart along x, of `cut`.
fn row(cut: FeatureUid, compute: &str) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [cut]},
           "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 3,
                          "distance": 20},
           "distance_type": "spacing", "compute": compute})
}

#[test]
fn an_optimized_pattern_leaves_out_a_slot_copy_that_does_not_fit() {
    let mut b = block();
    // Two slots in one sketch: one extrusion cuts both, its tool two
    // separate solids.
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let first = b
        .doc
        .add_circle(sketch, [10.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let second = b
        .doc
        .add_circle(sketch, [10.0, 30.0], &num(5.0))
        .unwrap()
        .region;
    // (The block is Sketch1 F1 and Extrude1 F2, the slots' sketch F3.)
    let expected: FeatureUid = "F4".parse().unwrap();
    // The original slots leave no floor.
    *b.doc.kernel().lose.borrow_mut() = vec![
        face(&floor(expected, &first)),
        face(&floor(expected, &second)),
    ];
    let cut = add(
        &mut b.doc,
        json!({"type": "extrude",
               "profiles": [{"sketch": sketch, "region": first},
                            {"sketch": sketch, "region": second}],
               "extent": {"type": "distance", "distance": 5}, "operation": "cut"}),
    );
    assert_eq!(cut, expected);
    assert_eq!(b.doc.status(cut), Some(&FeatureStatus::Ok));
    let names = faces(&b.doc);
    assert!(!names.contains(&floor(cut, &first)), "{names:?}");
    assert!(!names.contains(&floor(cut, &second)), "{names:?}");

    // Identical: every copy of both slots is cut, the second slot's with
    // its floor.
    let pattern = add(&mut b.doc, row(cut, "identical"));
    assert_eq!(b.doc.status(pattern), Some(&FeatureStatus::Ok));
    let names = faces(&b.doc);
    for element in [1, 2] {
        assert!(
            names.contains(&side(pattern, element, cut, &first)),
            "{names:?}"
        );
        assert!(
            names.contains(&side(pattern, element, cut, &second)),
            "{names:?}"
        );
        let second_floor = copy_floor(pattern, element, cut, &second);
        assert!(names.contains(&second_floor), "{names:?}");
    }

    // The first slot's copies leave no floor, as the original does; the
    // second slot's copies leave one (a wall under them).
    b.doc.kernel().lose.borrow_mut().extend([
        face(&copy_floor(pattern, 1, cut, &first)),
        face(&copy_floor(pattern, 2, cut, &first)),
    ]);
    b.doc
        .edit_feature(pattern, &def(row(cut, "optimized")))
        .unwrap();
    assert_eq!(b.doc.status(pattern), Some(&FeatureStatus::Ok));
    let names = faces(&b.doc);
    for element in [1, 2] {
        // The first slot's copy fits and is cut ...
        assert!(
            names.contains(&side(pattern, element, cut, &first)),
            "{names:?}"
        );
        // ... the second slot's at the same element does not and is left
        // out: none of its faces is in the block.
        assert!(
            !names.contains(&side(pattern, element, cut, &second)),
            "{names:?}"
        );
        let second_floor = copy_floor(pattern, element, cut, &second);
        assert!(!names.contains(&second_floor), "{names:?}");
    }
    // The original slots stay as they were.
    assert!(names.contains(&original_side(cut, &first)), "{names:?}");
    assert!(names.contains(&original_side(cut, &second)), "{names:?}");
}

#[test]
fn an_optimized_pattern_keeps_copies_that_fit() {
    // Without a lost face every copy leaves the faces the original left:
    // every copy of both slots is cut, as with Identical.
    let mut b = block();
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let first = b
        .doc
        .add_circle(sketch, [10.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let second = b
        .doc
        .add_circle(sketch, [10.0, 30.0], &num(5.0))
        .unwrap()
        .region;
    let cut = add(
        &mut b.doc,
        json!({"type": "extrude",
               "profiles": [{"sketch": sketch, "region": first},
                            {"sketch": sketch, "region": second}],
               "extent": {"type": "distance", "distance": 5}, "operation": "cut"}),
    );
    let pattern = add(&mut b.doc, row(cut, "optimized"));
    assert_eq!(b.doc.status(pattern), Some(&FeatureStatus::Ok));
    let names = faces(&b.doc);
    for element in [1, 2] {
        for region in [&first, &second] {
            let name = side(pattern, element, cut, region);
            assert!(names.contains(&name), "{name} in {names:?}");
        }
    }
}

/// The edge between faces `a` and `b`, by name.
fn edge(a: &str, b: &str) -> String {
    EdgeName::new(face(a), face(b)).to_string()
}

/// The first of the block's faces whose name starts with `prefix`.
fn block_face(names: &[String], prefix: &str) -> String {
    names
        .iter()
        .find(|name| name.starts_with(prefix))
        .unwrap_or_else(|| panic!("{prefix}… in {names:?}"))
        .clone()
}

#[test]
fn an_optimized_pattern_leaves_out_a_slot_copy_bounded_by_other_body_faces() {
    // Every copy leaves the same faces of the tool as its original: what
    // differs is the body faces a copy is bounded by. The original slots,
    // and all but one copy, meet only the block's top; the second slot's
    // copy at the last element also meets the block's side, as a copy that
    // runs over the edge of a plate does. (The mock kernel lists those
    // edges by name: `extra_edges`.)
    let mut b = block();
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let first = b
        .doc
        .add_circle(sketch, [10.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let second = b
        .doc
        .add_circle(sketch, [10.0, 30.0], &num(5.0))
        .unwrap()
        .region;
    let cut = add(
        &mut b.doc,
        json!({"type": "extrude",
               "profiles": [{"sketch": sketch, "region": first},
                            {"sketch": sketch, "region": second}],
               "extent": {"type": "distance", "distance": 5}, "operation": "cut"}),
    );
    assert_eq!(b.doc.status(cut), Some(&FeatureStatus::Ok));
    let names = faces(&b.doc);
    let top = block_face(&names, &format!("{}:end(", b.extrude));
    let wall = block_face(&names, &format!("{}:side(", b.extrude));
    let expected: FeatureUid = "F5".parse().unwrap();
    let mut extra = Vec::new();
    for region in [&first, &second] {
        extra.push(edge(&top, &original_side(cut, region)));
        for element in [1, 2] {
            extra.push(edge(&top, &side(expected, element, cut, region)));
        }
    }
    extra.push(edge(&wall, &side(expected, 2, cut, &second)));
    *b.doc.kernel().extra_edges.borrow_mut() = extra;

    // Identical: every copy is cut.
    let pattern = add(&mut b.doc, row(cut, "identical"));
    assert_eq!(pattern, expected);
    assert_eq!(b.doc.status(pattern), Some(&FeatureStatus::Ok));
    let names = faces(&b.doc);
    for element in [1, 2] {
        for region in [&first, &second] {
            let name = side(pattern, element, cut, region);
            assert!(names.contains(&name), "{name} in {names:?}");
        }
    }

    // Optimized: the copy bounded by the block's side is left out, the
    // first slot's copy at the same element and the other copies stay.
    b.doc
        .edit_feature(pattern, &def(row(cut, "optimized")))
        .unwrap();
    assert_eq!(b.doc.status(pattern), Some(&FeatureStatus::Ok));
    let names = faces(&b.doc);
    for (element, region, kept) in [
        (1, &first, true),
        (1, &second, true),
        (2, &first, true),
        (2, &second, false),
    ] {
        let name = side(pattern, element, cut, region);
        assert_eq!(names.contains(&name), kept, "{name} in {names:?}");
    }
    let floor = copy_floor(pattern, 2, cut, &second);
    assert!(!names.contains(&floor), "{names:?}");
}
