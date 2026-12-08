// SPDX-License-Identifier: MIT
//! The body colours of STEP, IGES and OBJ exports (mitcad#3677), with the
//! mock kernel, in the pattern of a reported file that was written without
//! any colour: a body with an appearance is written in the appearance's
//! colour, a body without one in the look of a body without an appearance
//! (the default light grey), a body with an imported colour and no
//! appearance in that colour, and the command's `colors` still win. A
//! STEP file of the component tree gives each part its body's colour, the
//! faces with appearances of their own keep theirs, and MitCad's own
//! import reads the body's colour back as its appearance. BRep files take
//! no colour, as before.

use std::collections::BTreeMap;

use mitcad_model::Document;
use mitcad_model::appearance::{Appearance, AppearanceChange};
use mitcad_model::exchange::{
    BaseInput, ExportFormat, ExportOptions, ExportPlacement, FaceColor, ImportBody, ReadOptions,
};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::topo::{FaceName, RoleKey};
use mitcad_model::transform::Transform;

const BLUE: [f64; 3] = [0.1, 0.3, 0.8];
const GOLD: [f64; 3] = [0.9, 0.7, 0.1];
const RED: [f64; 3] = [1.0, 0.0, 0.0];

/// The look of a body without an appearance.
fn default_grey() -> [f64; 3] {
    Appearance::default().display_color()
}

fn body(name: &str, color: Option<[f64; 3]>) -> ImportBody<MockShape> {
    ImportBody {
        name: Some(name.to_owned()),
        color,
        shape: MockShape::imported(name, 6),
        face_colors: Vec::new(),
    }
}

fn import_face(feature: FeatureUid, i: u32) -> String {
    FaceName::new(feature, "import", Some(RoleKey::Index(i))).to_string()
}

fn appearance(doc: &mut Document<MockKernel>, name: &str, color: [f64; 3]) -> String {
    doc.create_appearance(&AppearanceChange {
        name: Some(name.to_owned()),
        base_color: Some(color),
        ..AppearanceChange::default()
    })
    .unwrap()
}

/// A design of three bodies: Housing with a blue appearance, Lid without
/// any, and Pin with a red colour from its base feature and no appearance.
fn design() -> (Document<MockKernel>, [BodyUid; 3]) {
    let mut doc = Document::new(MockKernel::default());
    let added = doc
        .add_base_feature(BaseInput::new(vec![
            body("Housing", None),
            body("Lid", None),
            body("Pin", Some(RED)),
        ]))
        .unwrap();
    let f = added.feature.uid;
    let uids = [BodyUid::new(f, 0), BodyUid::new(f, 1), BodyUid::new(f, 2)];
    let blue = appearance(&mut doc, "Blue", BLUE);
    doc.set_body_appearance(uids[0], Some(blue.as_str()))
        .unwrap();
    (doc, uids)
}

fn export(
    doc: &Document<MockKernel>,
    path: &str,
    format: ExportFormat,
    colors: &BTreeMap<BodyUid, [f64; 3]>,
) {
    doc.export_bodies(
        path,
        &[],
        &ExportOptions::new(format),
        colors,
        &ExportPlacement::default(),
    )
    .unwrap();
}

/// Bodies' names and the colours they were written in.
type Written = Vec<(String, Option<[f64; 3]>)>;

/// The last file `write_file` wrote: its format, and its bodies' names and
/// colours.
fn last_written(doc: &Document<MockKernel>) -> (ExportFormat, Written) {
    let (_, format, bodies) = doc.kernel().written.borrow().last().cloned().unwrap();
    (format, bodies)
}

#[test]
fn step_iges_and_obj_write_each_body_in_its_look() {
    let (doc, [housing, lid, pin]) = design();
    let expected = vec![
        ("Housing".to_owned(), Some(BLUE)),
        ("Lid".to_owned(), Some(default_grey())),
        ("Pin".to_owned(), Some(RED)),
    ];
    for (format, path) in [
        (ExportFormat::Step, "/out/design.step"),
        (ExportFormat::Iges, "/out/design.igs"),
        (ExportFormat::Obj, "/out/design.obj"),
    ] {
        export(&doc, path, format, &BTreeMap::new());
        assert_eq!(last_written(&doc), (format, expected.clone()), "{format:?}");
    }
    // The model gives the same colours to any caller.
    assert_eq!(
        [housing, lid, pin].map(|b| doc.export_look_color(b)),
        [BLUE, default_grey(), RED]
    );
}

#[test]
fn the_commands_colors_still_win_and_brep_files_take_none() {
    let (doc, [housing, lid, _]) = design();
    let colors = BTreeMap::from([(housing, GOLD), (lid, GOLD)]);
    export(&doc, "/out/design.step", ExportFormat::Step, &colors);
    assert_eq!(
        last_written(&doc).1,
        vec![
            ("Housing".to_owned(), Some(GOLD)),
            ("Lid".to_owned(), Some(GOLD)),
            ("Pin".to_owned(), Some(RED)),
        ]
    );
    // BRep files hold no colours: as before, only the imported one.
    export(
        &doc,
        "/out/design.brep",
        ExportFormat::Brep,
        &BTreeMap::new(),
    );
    assert_eq!(
        last_written(&doc).1,
        vec![
            ("Housing".to_owned(), None),
            ("Lid".to_owned(), None),
            ("Pin".to_owned(), Some(RED)),
        ]
    );
}

#[test]
fn the_step_tree_gives_each_part_its_bodys_look() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().step_trees.set(true);
    let (bracket, _) = doc
        .add_component(Some("Bracket"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let (plain, _) = doc
        .add_component(
            Some("Plain"),
            ComponentUid::ROOT,
            Transform::translation([50.0, 0.0, 0.0]),
        )
        .unwrap();
    let mut uids = Vec::new();
    for (component, name) in [(bracket, "Bracket"), (plain, "Plain")] {
        let added = doc
            .add_base_feature(BaseInput {
                component: Some(component),
                ..BaseInput::new(vec![body(name, None)])
            })
            .unwrap();
        uids.push(BodyUid::new(added.feature.uid, 0));
    }
    let gold = appearance(&mut doc, "Gold", GOLD);
    doc.set_body_appearance(uids[0], Some(gold.as_str()))
        .unwrap();
    export(&doc, "/out/tree.step", ExportFormat::Step, &BTreeMap::new());
    assert!(doc.kernel().written.borrow().is_empty());
    let mut colors = doc
        .kernel()
        .written_tree_colors
        .borrow()
        .last()
        .cloned()
        .unwrap();
    colors.sort_by(|a, b| a.0.cmp(&b.0));
    assert_eq!(
        colors,
        vec![
            ("Bracket".to_owned(), Some(GOLD)),
            ("Plain".to_owned(), Some(default_grey())),
        ]
    );
}

#[test]
fn face_appearances_keep_their_colors_over_the_bodys_look() {
    let mut doc = Document::new(MockKernel::default());
    let added = doc
        .add_base_feature(BaseInput::new(vec![body("Panel", None)]))
        .unwrap();
    let f = added.feature.uid;
    let panel = BodyUid::new(f, 0);
    let blue = appearance(&mut doc, "Blue", BLUE);
    let gold = appearance(&mut doc, "Gold", GOLD);
    doc.set_body_appearance(panel, Some(blue.as_str())).unwrap();
    doc.set_face_appearance(panel, &[import_face(f, 2)], Some(gold.as_str()))
        .unwrap();
    for (format, path) in [
        (ExportFormat::Step, "/out/panel.step"),
        (ExportFormat::Iges, "/out/panel.igs"),
    ] {
        export(&doc, path, format, &BTreeMap::new());
        assert_eq!(
            last_written(&doc).1,
            vec![("Panel".to_owned(), Some(BLUE))],
            "{format:?}"
        );
        let faces = doc.kernel().written_face_colors.borrow().last().cloned();
        assert_eq!(
            faces,
            Some(vec![vec![FaceColor {
                face: 2,
                color: GOLD
            }]]),
            "{format:?}"
        );
    }
}

#[test]
fn the_written_colors_come_back_as_the_bodies_appearances() {
    let (mut doc, _) = design();
    export(
        &doc,
        "/out/design.step",
        ExportFormat::Step,
        &BTreeMap::new(),
    );
    // Read back as the kernel reads the written file: each body with the
    // colour it was written in.
    let written = last_written(&doc).1;
    let again: Vec<ImportBody<MockShape>> = written
        .iter()
        .map(|(name, color)| body(name, *color))
        .collect();
    doc.kernel()
        .files
        .borrow_mut()
        .insert("/models/again.step".to_owned(), again);
    let imported = doc
        .import_file("/models/again.step", &ReadOptions::default(), None)
        .unwrap();
    let f = imported.feature.uid;
    let looks: Vec<Option<[f64; 3]>> = (0..3)
        .map(|i| {
            let id = doc.body_attributes(BodyUid::new(f, i)).appearance?;
            doc.appearance(&id).map(Appearance::display_color)
        })
        .collect();
    assert_eq!(looks, vec![Some(BLUE), Some(default_grey()), Some(RED)]);
}
