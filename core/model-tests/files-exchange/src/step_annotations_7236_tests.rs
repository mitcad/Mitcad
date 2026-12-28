// SPDX-License-Identifier: MIT
//! The design's annotations in STEP AP242 files (mitcad#7236), with the
//! mock kernel: what `export` hands the kernel of each kind, tied to the
//! faces of the body and drawn as a picture; the hidden, broken and rolled
//! back ones, those on bodies not exported and those the file has no place
//! for, in the answer's words; and what `import_file` makes of a file's
//! annotations, in one undo step with the import.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::exchange::*;
use mitcad_model::kernel::{Axis, Cylinder, Kernel, Plane};
use mitcad_model::step_annotations::*;
use mitcad_model::testing::{MockKernel, MockShape, ReadAnnotations};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn tried(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    tried(doc, command.clone()).unwrap_or_else(|e| panic!("{command}: {e}"))
}

fn annotations(doc: &Document<MockKernel>) -> Vec<Value> {
    let answer: Value =
        serde_json::from_str(&doc.query(r#"{"query": "annotations"}"#).unwrap()).unwrap();
    answer.as_array().unwrap().clone()
}

fn annotation(doc: &Document<MockKernel>, name: &str) -> Value {
    annotations(doc)
        .into_iter()
        .find(|a| a["name"] == name)
        .unwrap_or_else(|| panic!("no annotation {name}"))
}

fn face(role: &str) -> Value {
    json!({"body": "F2.b0", "face": format!("F2:{role}({R})")})
}

/// A 10 x 10 x 10 block (F2.b0) on XY, in a kernel that writes component
/// trees.
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    doc.kernel().step_trees.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "10 mm"}, "operation": "new_body"}},
        ]),
    );
    doc
}

fn add(doc: &mut Document<MockKernel>, fields: Value) {
    let mut value = json!({"cmd": "add_annotation"});
    for (key, field) in fields.as_object().unwrap() {
        value[key.as_str()] = field.clone();
    }
    command(doc, value);
}

/// The block with one of each kind.
fn annotated() -> Document<MockKernel> {
    let mut doc = block();
    add(
        &mut doc,
        json!({"a": face("end"), "b": face("start"), "name": "Height",
               "format": {"decimals": 2, "before": "2x", "after": "TYP"},
               "tolerance": {"type": "deviations", "upper": 0.2, "lower": -0.1}}),
    );
    add(
        &mut doc,
        json!({"a": face("end"), "b": face("start"), "kind": "distance", "name": "Fit",
               "tolerance": {"type": "fit", "code": "H7"}}),
    );
    add(
        &mut doc,
        json!({"a": face("end"), "b": {"body": "F2.b0", "face": "F2:side(c1[c4,c2])"},
               "kind": "angle", "name": "Square",
               "tolerance": {"type": "symmetric", "value": 0.5}}),
    );
    add(&mut doc, json!({"a": face("start"), "letter": "A"}));
    add(
        &mut doc,
        json!({"a": face("end"), "name": "Parallel", "frame":
               {"characteristic": "parallelism", "value": 0.05, "datums": ["A"]}}),
    );
    add(
        &mut doc,
        json!({"a": face("end"), "name": "Under", "on": "Height", "frame":
               {"characteristic": "flatness", "value": 0.02}}),
    );
    add(
        &mut doc,
        json!({"a": face("end"), "name": "Finish", "text": "Deburr\nall edges"}),
    );
    doc
}

/// A second body, F3.b0, with a note on its bottom.
fn welded_part(doc: &mut Document<MockKernel>) {
    doc.kernel().side_planes.borrow_mut().insert(
        "F3:import(0)".to_owned(),
        Plane {
            origin: [5.0, 5.0, 0.0],
            normal: [0.0, 0.0, -1.0],
        },
    );
    doc.add_base_feature(BaseInput::new(vec![ImportBody {
        name: Some("Part".to_owned()),
        color: None,
        shape: MockShape::imported("part", 6),
        face_colors: Vec::new(),
    }]))
    .unwrap();
    add(
        doc,
        json!({"a": {"body": "F3.b0", "face": "F3:import(0)"}, "at": [5, 5, 0],
               "text": "Weld here", "name": "Weld"}),
    );
}

fn export(doc: &mut Document<MockKernel>, more: Value) -> Value {
    let mut value =
        json!({"cmd": "export", "path": "out.step", "schema": "ap242", "format": "step"});
    for (key, field) in more.as_object().unwrap() {
        value[key.as_str()] = field.clone();
    }
    command(doc, value)
}

/// The annotations of the file written last, each with its definition.
fn written(doc: &Document<MockKernel>) -> Vec<(usize, FileAnnotation)> {
    let all = doc.kernel().written_annotations.borrow();
    let (definitions, _) = all.last().expect("a tree was written");
    definitions
        .iter()
        .enumerate()
        .flat_map(|(i, list)| list.iter().cloned().map(move |a| (i, a)))
        .collect()
}

fn found(list: &[(usize, FileAnnotation)], name: &str) -> FileAnnotation {
    list.iter()
        .find(|(_, a)| a.name == name)
        .map(|(_, a)| a.clone())
        .unwrap_or_else(|| panic!("no {name}"))
}

/// The face of the block a pick is on, by its name.
fn picked(doc: &Document<MockKernel>, pick: &FilePick) -> String {
    let FilePick::Face { body: 0, face } = pick else {
        panic!("{pick:?} is no face of the body");
    };
    let shape = doc.body_shape("F2.b0".parse().unwrap()).unwrap();
    doc.kernel().faces(shape).unwrap()[*face].names[0].clone()
}

#[test]
fn every_kind_is_handed_over_as_data_with_its_picture() {
    let mut doc = annotated();
    let answer = export(&mut doc, json!({}));
    assert_eq!(answer["annotations"]["written"], 7, "{answer}");
    assert!(answer.get("warnings").is_none(), "{answer}");
    let list = written(&doc);
    assert_eq!(list.len(), 7);
    // All lie on the design's own definition, each with a picture.
    for (definition, one) in &list {
        assert_eq!(*definition, 0);
        assert!(!one.picture.lines.is_empty(), "{}", one.name);
    }

    let height = found(&list, "Height");
    assert_eq!(height.kind, FileAnnotationKind::Distance);
    assert_eq!(height.measure, "offset");
    assert!((height.value - 10.0).abs() < 1e-9);
    assert_eq!(height.decimals, Some(2));
    assert_eq!(
        (height.before.as_str(), height.text.as_str()),
        ("2x", "TYP")
    );
    assert_eq!(
        height.tolerance,
        FileTolerance::Deviations {
            upper: 0.2,
            lower: -0.1
        }
    );
    assert_eq!(picked(&doc, &height.a[0]), format!("F2:end({R})"));
    assert_eq!(picked(&doc, &height.b[0]), format!("F2:start({R})"));

    // An ISO 286 class with the deviations of the size: H7 of 10 mm is
    // 0 to +0.015.
    let FileTolerance::Fit {
        hole,
        variance,
        grade,
        deviations: Some((upper, lower)),
    } = found(&list, "Fit").tolerance
    else {
        panic!("no fit");
    };
    assert_eq!((hole, variance.as_str(), grade.as_str()), (true, "H", "7"));
    assert!((upper - 0.015).abs() < 1e-9 && lower.abs() < 1e-9);

    // An angle and its tolerance in radians.
    let square = found(&list, "Square");
    assert_eq!(square.kind, FileAnnotationKind::Angle);
    assert!((square.value - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
    let half = 0.5_f64.to_radians();
    assert_eq!(
        square.tolerance,
        FileTolerance::Deviations {
            upper: half,
            lower: -half
        }
    );

    let datum = found(&list, "DatumA");
    assert_eq!(
        (datum.kind, datum.letter.as_str()),
        (FileAnnotationKind::Datum, "A")
    );
    let frame = found(&list, "Parallel").frame.unwrap();
    assert_eq!(frame.characteristic, "parallelism");
    assert!((frame.value - 0.05).abs() < 1e-12);
    assert_eq!(frame.datums, [("A".to_owned(), None)]);
    // A frame under a dimension names it by its place in the list.
    let under = found(&list, "Under");
    assert_eq!(list[under.on.unwrap()].1.name, "Height");
    assert_eq!(found(&list, "Finish").text, "Deburr\nall edges");
}

#[test]
fn what_is_left_out_is_said_in_words() {
    let mut doc = annotated();
    // Hidden, about a plane of the origin, and on a second body.
    command(
        &mut doc,
        json!({"cmd": "edit_annotation", "name": "Finish", "visible": false}),
    );
    add(
        &mut doc,
        json!({"a": face("end"), "b": {"datum": "xy"}, "name": "Above"}),
    );
    welded_part(&mut doc);
    let answer = export(&mut doc, json!({"bodies": ["F2.b0"]}));
    let said = &answer["annotations"];
    assert_eq!(said["hidden"], json!(["Finish"]), "{answer}");
    assert_eq!(said["not_exported"], json!(["Weld"]));
    assert_eq!(said["not_data"][0]["name"], "Above");
    assert_eq!(said["not_data"][0]["reason"], "construction");
    let warnings: Vec<&str> = answer["warnings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_str().unwrap())
        .collect();
    assert!(
        warnings.contains(&"an annotation is left out: it is hidden in the design"),
        "{warnings:?}"
    );
    assert!(
        warnings.contains(&"an annotation is left out: it is about a body that is not in the file"),
        "{warnings:?}"
    );
    assert!(
        warnings
            .iter()
            .any(|w| w.starts_with("Above: ")
                && w.contains("it is about a plane, an axis or a sketch")),
        "{warnings:?}"
    );
    // The hidden one when asked for.
    let answer = export(
        &mut doc,
        json!({"bodies": ["F2.b0"], "hidden_annotations": true}),
    );
    assert_eq!(answer["annotations"]["hidden"], json!([]));
    assert_eq!(found(&written(&doc), "Finish").text, "Deburr\nall edges");
}

#[test]
fn rolled_back_and_broken_ones_are_left_out() {
    let mut doc = annotated();
    welded_part(&mut doc);
    command(&mut doc, json!({"cmd": "set_marker", "position": 2}));
    let answer = export(&mut doc, json!({}));
    assert_eq!(answer["annotations"]["rolled_back"], json!(["Weld"]));
    assert_eq!(answer["annotations"]["written"], 7);
    command(&mut doc, json!({"cmd": "set_marker", "position": 3}));
    // The part's feature deleted: the note's face is gone.
    command(&mut doc, json!({"cmd": "delete_feature", "uid": "F3"}));
    let answer = export(&mut doc, json!({}));
    assert_eq!(
        answer["annotations"]["broken"][0]["name"], "Weld",
        "{answer}"
    );
    assert_eq!(
        answer["warnings"],
        json!(["Weld: left out, as it is broken in the design"])
    );
}

#[test]
fn annotations_are_an_option_of_ap242_files_only() {
    let mut doc = annotated();
    // Without them the tree has none, nor views.
    let answer = export(&mut doc, json!({"annotations": false}));
    assert!(answer.get("annotations").is_none(), "{answer}");
    assert!(written(&doc).is_empty());
    // AP214 has no place for them: said, and refused when asked for.
    let answer = export(&mut doc, json!({"schema": "ap214"}));
    assert_eq!(
        answer["warnings"],
        json!(["7 annotations are not in the file: AP214 has no place for annotations, AP242 has"])
    );
    assert!(written(&doc).is_empty());
    for more in [
        json!({"schema": "ap214", "annotations": true}),
        json!({"format": "brep", "path": "out.brep", "annotations": true}),
    ] {
        let mut value =
            json!({"cmd": "export", "path": "out.step", "schema": "ap242", "format": "step"});
        for (key, field) in more.as_object().unwrap() {
            value[key.as_str()] = field.clone();
        }
        let error = tried(&mut doc, value).unwrap_err();
        assert!(error.contains("STEP AP242"), "{error}");
    }
    // A design without any: nothing said, no views.
    let mut plain = block();
    let answer = export(&mut plain, json!({}));
    assert!(answer.get("annotations").is_none(), "{answer}");
}

#[test]
fn named_views_go_with_the_annotations() {
    let mut doc = annotated();
    command(
        &mut doc,
        json!({"cmd": "add_named_view", "name": "Front", "eye": [5, -100, 5], "target": [5, 0, 5],
               "up": [0, 0, 1], "height": 40}),
    );
    export(&mut doc, json!({}));
    let all = doc.kernel().written_annotations.borrow();
    let (_, views) = all.last().unwrap();
    assert_eq!(views.len(), 1);
    assert_eq!(views[0].name, "Front");
    assert_eq!(views[0].annotations, [0, 1, 2, 3, 4, 5, 6]);
}

#[test]
fn each_occurrence_has_its_own_annotations_at_its_place() {
    let mut doc = block();
    doc.components_from_bodies(&["F2.b0".parse().unwrap()])
        .unwrap();
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "O1", "transform": {"translation": [0, 0, 50]}}),
    );
    let on = |role: &str, occurrence: &str| {
        let mut pick = face(role);
        pick["occurrence"] = json!(occurrence);
        pick
    };
    add(
        &mut doc,
        json!({"a": on("end", "O2"), "b": on("start", "O2"), "name": "Upper"}),
    );
    // Between the two: a picture alone, said.
    add(
        &mut doc,
        json!({"a": on("end", "O1"), "b": on("start", "O2"), "name": "Gap"}),
    );
    let answer = export(&mut doc, json!({}));
    assert_eq!(answer["annotations"]["names"], json!(["Upper"]), "{answer}");
    assert_eq!(
        answer["annotations"]["not_data"][0]["reason"],
        "two_components"
    );
    let trees = doc.kernel().written_trees.borrow();
    let (_, definitions) = trees.last().unwrap();
    // The design and a definition for each occurrence, as they differ.
    assert_eq!(definitions.len(), 3);
    let list = written(&doc);
    let (home, upper) = list.iter().find(|(_, a)| a.name == "Upper").unwrap();
    assert!(*home > 0);
    // Its picture is in the component's coordinates: within the block's
    // height and what the text needs, not 50 mm up.
    let top = upper
        .picture
        .lines
        .iter()
        .flatten()
        .map(|p| p[2])
        .fold(f64::NEG_INFINITY, f64::max);
    assert!(top < 30.0, "{top}");
}

/// What the kernel could not write as data is told by the annotation's
/// name.
#[test]
fn what_the_kernel_did_not_write_is_told_by_name() {
    let mut doc = annotated();
    doc.kernel().unwritten.borrow_mut().push(Unwritten {
        definition: 0,
        annotation: 0,
        reason: UnwrittenReason::PickNotWritten,
        picture: true,
    });
    let answer = export(&mut doc, json!({}));
    assert_eq!(answer["annotations"]["written"], 6, "{answer}");
    assert_eq!(
        answer["warnings"],
        json!([
            "Height: in the file as a picture only, as a face, an edge or a point it is about is \
             not in the file on its own"
        ])
    );
}

// Import.

const PATH: &str = "part.step";

/// A design whose kernel reads a block with planes at 0 and 10 mm (faces 0
/// and 1) and a hole's wall of 5 mm radius (face 2) at `PATH`.
fn importing(list: Vec<FileAnnotation>) -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.measures_selections.set(true);
    kernel.nearest_points.set(true);
    kernel.step_trees.set(true);
    kernel.files.borrow_mut().insert(
        PATH.to_owned(),
        vec![ImportBody {
            name: Some("Part".to_owned()),
            color: None,
            shape: MockShape::imported("part", 6),
            face_colors: Vec::new(),
        }],
    );
    for (name, z, up) in [("F1:import(0)", 0.0, -1.0), ("F1:import(1)", 10.0, 1.0)] {
        kernel.side_planes.borrow_mut().insert(
            name.to_owned(),
            Plane {
                origin: [5.0, 5.0, z],
                normal: [0.0, 0.0, up],
            },
        );
    }
    kernel.face_cylinders.borrow_mut().insert(
        "F1:import(2)".to_owned(),
        Cylinder {
            axis: Axis {
                origin: [5.0, 5.0, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 5.0,
            length: 10.0,
            internal: true,
        },
    );
    kernel.file_annotations.borrow_mut().insert(
        PATH.to_owned(),
        ReadAnnotations {
            annotations: list.into_iter().map(|a| (0, a)).collect(),
            ..ReadAnnotations::default()
        },
    );
    doc
}

fn on_face(face: usize) -> Vec<FilePick> {
    vec![FilePick::Face { body: 0, face }]
}

fn height(name: &str, value: f64) -> FileAnnotation {
    let mut file = FileAnnotation::new(FileAnnotationKind::Distance, name);
    file.a = on_face(1);
    file.b = on_face(0);
    file.value = value;
    file
}

fn import(doc: &mut Document<MockKernel>) -> Value {
    command(doc, json!({"cmd": "import_file", "path": PATH}))
}

#[test]
fn a_file_s_annotations_become_the_design_s_in_the_import_s_step() {
    let mut overall = height("Overall", 10.0);
    overall.decimals = Some(1);
    overall.tolerance = FileTolerance::Deviations {
        upper: 0.1,
        lower: -0.1,
    };
    overall.before = "2x".to_owned();
    let mut bore = FileAnnotation::new(FileAnnotationKind::Diameter, "Bore");
    bore.a = on_face(2);
    bore.value = 10.0;
    bore.tolerance = FileTolerance::Fit {
        hole: true,
        variance: "H".to_owned(),
        grade: "7".to_owned(),
        deviations: Some((0.015, 0.0)),
    };
    let mut frame = FileAnnotation::new(FileAnnotationKind::Frame, "Position");
    frame.a = on_face(2);
    frame.frame = Some(FileFrame {
        characteristic: "position".to_owned(),
        value: 0.1,
        diameter: true,
        condition: Some(FileCondition::Maximum),
        datums: vec![("A".to_owned(), None)],
    });
    frame.on = Some(1);
    let mut datum = FileAnnotation::new(FileAnnotationKind::Datum, "");
    datum.a = on_face(0);
    datum.letter = "A".to_owned();
    let mut note = FileAnnotation::new(FileAnnotationKind::Note, "Note");
    note.a = on_face(1);
    note.text = "Deburr".to_owned();
    let mut doc = importing(vec![overall, bore, frame, datum, note]);
    let answer = import(&mut doc);
    let said = &answer["annotations"];
    assert_eq!(said["added"], 5, "{answer}");
    assert_eq!(said["remarks"], json!([]), "{answer}");
    assert_eq!(doc.undo_label(), Some("Import part.step"));

    let overall = annotation(&doc, "Overall");
    assert_eq!(overall["kind"], "offset");
    assert_eq!(overall["label"]["text"], "2x 10.0 ±0.1");
    let bore = annotation(&doc, "Bore");
    assert_eq!(bore["label"]["text"], "Ø10 H7");
    let frame = annotation(&doc, "Position");
    assert_eq!(frame["on"], "Bore");
    assert_eq!(frame["label"]["text"], "⌖ | Ø0.1 Ⓜ | A");
    assert!(frame["label"].get("warning").is_none(), "{frame}");
    assert_eq!(annotation(&doc, "DatumA")["letter"], "A");
    assert_eq!(annotation(&doc, "Note")["text"], "Deburr");
    // One undo takes the import and its annotations back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(annotations(&doc).is_empty());
    assert_eq!(doc.bodies().len(), 0);
}

#[test]
fn a_value_the_geometry_does_not_have_stays_and_is_marked() {
    let mut off = height("Off", 10.25);
    off.tolerance = FileTolerance::Deviations {
        upper: 0.2,
        lower: 0.1,
    };
    // Two sizes and no value of its own: kept as they are.
    let mut limits = height("Limits", 9.9);
    limits.nominal = false;
    limits.tolerance = FileTolerance::Limits {
        upper: 0.3,
        lower: 0.0,
    };
    let mut doc = importing(vec![off, limits]);
    let answer = import(&mut doc);
    assert_eq!(answer["annotations"]["disagree"], 1, "{answer}");
    assert_eq!(
        answer["annotations"]["remarks"],
        json!([{"name": "Off", "text": "the file gives 10.25, the geometry measures 10"}])
    );
    let off = annotation(&doc, "Off");
    assert_eq!(off["label"]["text"], "10.25 +0.2/+0.1");
    assert_eq!(off["disagrees"], true);
    assert_eq!(
        off["label"]["warning"],
        "the text gives 10.25, the geometry measures 10"
    );
    let limits = annotation(&doc, "Limits");
    assert_eq!(limits["label"]["text"], "10.2/9.9");
    assert!(limits.get("disagrees").is_none(), "{limits}");
    // And goes out again as the file had it.
    export(&mut doc, json!({}));
    let again = found(&written(&doc), "Off");
    assert!((again.value - 10.25).abs() < 1e-9);
    assert_eq!(
        again.tolerance,
        FileTolerance::Deviations {
            upper: 0.2,
            lower: 0.1
        }
    );
    assert_eq!(again.text, "");
}

#[test]
fn what_the_design_has_no_kind_for_comes_in_as_a_note() {
    let mut depth = FileAnnotation::new(FileAnnotationKind::Distance, "Depth");
    depth.a = on_face(2);
    depth.value = 8.0;
    depth.measure = "depth".to_owned();
    // A common datum, and a word the design's frames have no place for.
    let mut frame = FileAnnotation::new(FileAnnotationKind::Frame, "Runout");
    frame.a = on_face(2);
    frame.frame = Some(FileFrame {
        characteristic: "total_runout".to_owned(),
        value: 0.05,
        datums: vec![("A-B".to_owned(), Some(FileCondition::Maximum))],
        ..FileFrame::default()
    });
    frame.text = "free state".to_owned();
    let mut gone = FileAnnotation::new(FileAnnotationKind::Note, "Gone");
    gone.a = vec![FilePick::Face { body: 3, face: 0 }];
    gone.text = "On no body".to_owned();
    let mut doc = importing(vec![depth, frame, gone]);
    {
        let mut files = doc.kernel().file_annotations.borrow_mut();
        let file = files.get_mut(PATH).unwrap();
        file.pictures_only = 2;
        file.left_out = vec!["Finish: it points at no face or edge".to_owned()];
    }
    let answer = import(&mut doc);
    let said = &answer["annotations"];
    assert_eq!(said["as_notes"], 2, "{answer}");
    assert_eq!(said["left_out"], 2);
    assert_eq!(said["pictures_only"], 2);
    assert_eq!(annotation(&doc, "Depth")["text"], "Depth 8");
    assert_eq!(
        annotation(&doc, "Runout")["text"],
        "⌰ | 0.05 | A-B Ⓜ\nfree state"
    );
    let remarks = said["remarks"].as_array().unwrap();
    for expected in [
        json!({"name": "Gone", "text": "not brought in: the body it is on did not come in"}),
        json!({"name": "Finish", "text": "it points at no face or edge"}),
        json!({"text": "2 pictures of annotations have no data in the file and did not come in"}),
    ] {
        assert!(remarks.contains(&expected), "{expected} in {remarks:?}");
    }
}

#[test]
fn letters_and_names_the_design_has_are_not_taken_twice() {
    let mut datum = FileAnnotation::new(FileAnnotationKind::Datum, "DatumA");
    datum.a = on_face(0);
    datum.letter = "A".to_owned();
    let mut frame = FileAnnotation::new(FileAnnotationKind::Frame, "Parallel");
    frame.a = on_face(1);
    frame.frame = Some(FileFrame {
        characteristic: "parallelism".to_owned(),
        value: 0.05,
        datums: vec![("A".to_owned(), None)],
        ..FileFrame::default()
    });
    let mut doc = importing(vec![frame, datum, height("Offset1", 10.0)]);
    import(&mut doc);
    // The same file again, whose faces are the second feature's.
    for (first, second) in [
        ("F1:import(0)", "F2:import(0)"),
        ("F1:import(1)", "F2:import(1)"),
    ] {
        let plane = doc.kernel().side_planes.borrow()[first];
        doc.kernel()
            .side_planes
            .borrow_mut()
            .insert(second.to_owned(), plane);
    }
    let answer = command(
        &mut doc,
        json!({"cmd": "import_file", "path": PATH, "wrap": false}),
    );
    assert_eq!(
        answer["annotations"]["remarks"],
        json!([{"name": "DatumB",
                "text": "datum A of the file is B here: the design has a datum A"}]),
        "{answer}"
    );
    assert_eq!(annotation(&doc, "DatumB")["letter"], "B");
    assert_eq!(
        annotation(&doc, "Parallel 1")["frame"]["datums"],
        json!(["B"])
    );
    assert_eq!(
        annotation(&doc, "Parallel")["frame"]["datums"],
        json!(["A"])
    );
    annotation(&doc, "Offset2");
}

#[test]
fn without_annotations_only_the_bodies_come_in() {
    let mut doc = importing(vec![height("Overall", 10.0)]);
    let answer = command(
        &mut doc,
        json!({"cmd": "import_file", "path": PATH, "annotations": false}),
    );
    assert!(answer.get("annotations").is_none(), "{answer}");
    assert!(annotations(&doc).is_empty());
    assert_eq!(doc.bodies().len(), 1);
}

/// A part the file places twice has its annotations once, at the first
/// place, and the report says so.
#[test]
fn a_part_placed_twice_has_its_annotations_at_the_first_place() {
    let mut doc = importing(vec![height("Overall", 10.0)]);
    let place = |x: f64| ImportInstance {
        part: 0,
        name: None,
        transform: Transform::translation([x, 0.0, 0.0]),
    };
    let assembly = ImportAssembly {
        parts: vec![ImportPart {
            name: Some("Block".to_owned()),
            bodies: vec![ImportBody {
                name: Some("Part".to_owned()),
                color: None,
                shape: MockShape::imported("part", 6),
                face_colors: Vec::new(),
            }],
            instances: Vec::new(),
        }],
        roots: vec![place(0.0), place(40.0)],
    };
    doc.kernel()
        .assemblies
        .borrow_mut()
        .insert(PATH.to_owned(), assembly);
    let answer = import(&mut doc);
    assert_eq!(answer["annotations"]["added"], 1, "{answer}");
    assert_eq!(
        answer["annotations"]["remarks"],
        json!([{"text":
            "an annotation is on a component placed more than once: it stands at the first place"}])
    );
    assert_eq!(annotation(&doc, "Overall")["a"]["occurrence"], "O1");
}

/// Out, in and out again: the same data.
#[test]
fn a_design_s_annotations_come_back_the_same() {
    let mut doc = annotated();
    export(&mut doc, json!({}));
    let first: Vec<FileAnnotation> = written(&doc).into_iter().map(|(_, a)| a).collect();
    // The imported block's faces are where the first's are.
    let shape = doc.body_shape("F2.b0".parse().unwrap()).unwrap().clone();
    let names: Vec<String> = doc
        .kernel()
        .faces(&shape)
        .unwrap()
        .into_iter()
        .map(|f| f.names[0].clone())
        .collect();
    let mut again = importing(first.clone());
    again.kernel().side_planes.borrow_mut().clear();
    for (i, name) in names.iter().enumerate() {
        let plane = doc
            .kernel()
            .face_plane(&shape, &name.parse().unwrap())
            .unwrap();
        again
            .kernel()
            .side_planes
            .borrow_mut()
            .insert(format!("F1:import({i})"), plane);
    }
    let answer = import(&mut again);
    assert_eq!(answer["annotations"]["remarks"], json!([]), "{answer}");
    export(&mut again, json!({}));
    let mut second: Vec<FileAnnotation> = written(&again).into_iter().map(|(_, a)| a).collect();
    second.sort_by(|a, b| a.name.cmp(&b.name));
    let mut first = first;
    first.sort_by(|a, b| a.name.cmp(&b.name));
    assert_eq!(first.len(), second.len());
    for (one, two) in first.iter().zip(&second) {
        assert_eq!(one.name, two.name);
        assert_eq!(one.kind, two.kind, "{}", one.name);
        assert_eq!(one.a, two.a, "{}", one.name);
        assert_eq!(one.b, two.b, "{}", one.name);
        assert_eq!(one.measure, two.measure, "{}", one.name);
        assert_eq!(one.tolerance, two.tolerance, "{}", one.name);
        assert!((one.value - two.value).abs() < 1e-9, "{}", one.name);
        assert_eq!(one.decimals, two.decimals, "{}", one.name);
        assert_eq!(
            (&one.before, &one.text, &one.letter, &one.frame),
            (&two.before, &two.text, &two.letter, &two.frame),
            "{}",
            one.name
        );
        assert_eq!(one.on.is_some(), two.on.is_some(), "{}", one.name);
    }
}

/// A hole callout is the sizes it states, each a dimension of the hole's
/// wall.
#[test]
fn a_hole_callout_is_its_sizes_and_its_thread() {
    let holed = |more: Value| {
        let mut doc = block();
        let mut def = json!({"type": "hole",
            "placement": {"type": "face", "body": "F2.b0", "face": format!("F2:end({R})"),
                          "points": [[5, 5, 10]]},
            "diameter": 5, "extent": {"type": "distance", "depth": 8}});
        for (key, field) in more.as_object().unwrap() {
            def[key.as_str()] = field.clone();
        }
        command(&mut doc, json!({"cmd": "add_feature", "def": def}));
        add(
            &mut doc,
            json!({"kind": "hole_callout", "name": "Drilled", "at": [5, 7.5, 10],
                   "a": {"body": "F2.b0", "face": "F3:hole0.wall"}}),
        );
        doc
    };
    let mut doc = holed(json!({}));
    let answer = export(&mut doc, json!({}));
    assert_eq!(answer["annotations"]["written"], 1, "{answer}");
    let list = written(&doc);
    assert_eq!(list.len(), 2);
    let drill = found(&list, "Drilled");
    assert_eq!(drill.kind, FileAnnotationKind::Diameter);
    assert!((drill.value - 5.0).abs() < 1e-9);
    let depth = found(&list, "Drilled depth");
    assert_eq!(
        (depth.kind, depth.measure.as_str()),
        (FileAnnotationKind::Distance, "depth")
    );
    assert!((depth.value - 8.0).abs() < 1e-9);
    assert_eq!(drill.a, depth.a);

    let mut doc = holed(json!({"thread": {"designation": "M6x1", "class": "6H"}}));
    export(&mut doc, json!({}));
    let list = written(&doc);
    assert_eq!(found(&list, "Drilled").text, "M6x1 - 6H");
    assert!((found(&list, "Drilled thread depth").value - 8.0).abs() < 1e-9);
}

/// What an application asks about before the import: whether a STEP file
/// has annotations as data.
#[test]
fn a_file_s_structure_says_whether_it_has_annotations() {
    let dir = mitcad_model::testing::unique_temp_dir("step-annotations");
    let doc = Document::new(MockKernel::default());
    for (name, entity, expected) in [
        (
            "size.step",
            "#7=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#1,#2);",
            true,
        ),
        ("form.stp", "#7=FLATNESS_TOLERANCE('','',#1,#2);", true),
        (
            "note.stp",
            "#7=PROPERTY_DEFINITION('semantic text','',#1);",
            true,
        ),
        ("drawn.step", "#7=DRAUGHTING_CALLOUT('',(#1));", false),
        (
            "size.igs",
            "#7=DIMENSIONAL_CHARACTERISTIC_REPRESENTATION(#1,#2);",
            false,
        ),
    ] {
        let path = dir.join(name);
        std::fs::write(
            &path,
            format!("ISO-10303-21;\n{entity}\nEND-ISO-10303-21;\n"),
        )
        .unwrap();
        let answer: Value = serde_json::from_str(
            &doc.query(&json!({"query": "file_structure", "path": path}).to_string())
                .unwrap(),
        )
        .unwrap();
        assert_eq!(answer["annotations"], expected, "{name}");
    }
    mitcad_model::testing::remove_temp(&dir);
}
