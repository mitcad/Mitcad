// SPDX-License-Identifier: MIT
//! The design decoded from definitions records (`mitcad_ipt::testdesign`)
//! replayed by the import on the model's mock geometry kernel: the
//! parameters with their expressions, the sketch with its constraints and
//! dimensions, and the extrusion, all parametric. (Here and not in
//! `core/ipt`, whose reader needs neither the model nor the import:
//! mitcad#831.)

use mitcad_import::{NoGeometry, Options, Outcome, import_design};
use mitcad_ipt::dc::Definitions;
use mitcad_ipt::params::DisplayUnit;
use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The import's settings with the api's commands, as `mitcad-ffi` gives
/// them (mitcad#778: a cut and paste moves by a command only with them).
fn options() -> Options {
    Options {
        commands: Some(mitcad_import::Commands::new::<MockKernel>(|doc, json| {
            doc.command(json).map_err(|e| e.to_string())
        })),
        ..Options::default()
    }
}

#[test]
fn the_cube_design_replays_parametric() {
    for major in [20, 22, 24, 25, 28] {
        let dc = Definitions::from_records(major, &mitcad_ipt::testdesign::cube_design(major));
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "cube.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(
            outcomes,
            [Outcome::Parametric, Outcome::Parametric],
            "{}",
            report.text()
        );
        assert_eq!(report.parameters.imported, 5, "{:?}", report.parameters);
        assert!(report.parameters.mismatched.is_empty());
        assert!(report.parameters.literal.is_empty());
        let params = doc.parameters();
        let side = params.get(params.find("Side").unwrap()).unwrap();
        assert_eq!(side.expression(), "10 mm");
        assert!((side.value() - 10.0).abs() < 1e-12);
        let d0 = params.get(params.find("d0").unwrap()).unwrap();
        assert_eq!(d0.expression(), "Side");
        // The sketch owns its dimension's parameter, the extrusion its
        // distance.
        assert!(params.owner(params.find("d0").unwrap()).is_some());
        assert!(params.owner(params.find("d2").unwrap()).is_some());
        assert_eq!(doc.bodies().len(), 1);
    }
}

/// An extrusion on two sides (10 mm and 5 mm) replays as Mitcad's two-sided
/// extent with both distances as its parameters.
#[test]
fn a_two_sided_extrusion_replays_parametric() {
    for major in [21, 24, 28] {
        let records = mitcad_ipt::testdesign::two_sided_cube_design(major, 0.5);
        let dc = Definitions::from_records(major, &records);
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "cube.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(
            outcomes,
            [Outcome::Parametric, Outcome::Parametric],
            "{}",
            report.text()
        );
        let params = doc.parameters();
        let d4 = params.get(params.find("d4").unwrap()).unwrap();
        assert!((d4.value() - 5.0).abs() < 1e-12, "{}", d4.expression());
        assert!(params.owner(params.find("d4").unwrap()).is_some());
        assert_eq!(doc.bodies().len(), 1);
    }
}

/// A sketch of a placed block (a square) and its extrusion replay
/// parametric.
#[test]
fn a_placed_sketch_block_replays_parametric() {
    for major in [24, 27] {
        let records = mitcad_ipt::testdesign::block_design(major);
        let dc = Definitions::from_records(major, &records);
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "block.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(
            outcomes,
            [Outcome::Parametric, Outcome::Parametric],
            "{}",
            report.text()
        );
        assert_eq!(doc.bodies().len(), 1);
    }
}

/// A block whose instance stores no placement (mitcad#3069), with two
/// dimensions on its lines, and its extrusion replay parametric: the
/// sketch whole, its dimensions read.
#[test]
fn an_unmoved_sketch_block_replays_parametric_with_its_dimensions() {
    let records = mitcad_ipt::testdesign::unmoved_block_design(25);
    let dc = Definitions::from_records(25, &records);
    let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "block.ipt", None);
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
    let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
    assert_eq!(
        outcomes,
        [Outcome::Parametric, Outcome::Parametric],
        "{}",
        report.text()
    );
    assert_eq!(doc.bodies().len(), 1);
    let params = doc.parameters();
    for name in ["d2", "d3"] {
        let id = params
            .find(name)
            .unwrap_or_else(|| panic!("{name}: {}", report.text()));
        let value = params.get(id).unwrap().value();
        assert!((value - 5.0).abs() < 1e-9, "{name} = {value}");
    }
}

/// The cube from a square of lines flagged 0x40 whose profile the
/// extrusion selected: the lines bound it, and both items are parametric.
#[test]
fn flagged_lines_of_a_selected_profile_make_the_cube() {
    for major in [21, 24] {
        let dc =
            Definitions::from_records(major, &mitcad_ipt::testdesign::flagged_cube_design(major));
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "cube.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(
            outcomes,
            [Outcome::Parametric, Outcome::Parametric],
            "{}",
            report.text()
        );
        assert_eq!(doc.bodies().len(), 1);
    }
}

/// A square and its offset, driven by the distance between a side and its
/// offset, comes in whole.
#[test]
fn the_offset_replays_parametric() {
    for major in [21, 24, 28] {
        let dc = Definitions::from_records(major, &mitcad_ipt::testdesign::offset_design(major));
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "offset.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(outcomes, [Outcome::Parametric], "{}", report.text());
    }
}

/// A sketch with a polygon, a circular and a rectangular pattern, points
/// on horizontal and vertical lines and an arc with a point on it comes in
/// whole.
#[test]
fn the_sketch_groups_replay_parametric() {
    for major in [21, 24, 25, 28] {
        let dc = Definitions::from_records(major, &mitcad_ipt::testdesign::groups_design(major));
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "groups.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(outcomes, [Outcome::Parametric], "{}", report.text());
    }
}

/// Work planes through work points and axes come in as Mitcad's planes
/// through points and lines, where the file has them.
#[test]
fn planes_through_points_and_axes_replay_parametric() {
    for major in [18, 24, 28] {
        let dc = Definitions::from_records(major, &mitcad_ipt::testdesign::planes_design(major));
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "planes.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(outcomes, [Outcome::Parametric; 4], "{}", report.text());
    }
}

/// Radial lines, a line of no length, a pattern on its originals and a
/// linear diameter: the sketch comes in whole.
#[test]
fn the_sketch_fixes_replay_parametric() {
    for major in [21, 24, 28] {
        let dc =
            Definitions::from_records(major, &mitcad_ipt::testdesign::sketch_fixes_design(major));
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "fixes.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(outcomes, [Outcome::Parametric], "{}", report.text());
    }
}

/// Functions in expressions come in as Mitcad's; a parameter nothing uses
/// whose expression does not give its value keeps the value.
#[test]
fn functions_replay_and_unused_parameters_keep_their_values() {
    let dc = Definitions::from_records(25, &mitcad_ipt::testdesign::function_design(25));
    let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "functions.ipt", None);
    let mut doc = Document::new(MockKernel::default());
    let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
    assert!(
        report.parameters.mismatched.is_empty(),
        "{:?}",
        report.parameters
    );
    let params = doc.parameters();
    let d0 = params.get(params.find("d0").unwrap()).unwrap();
    assert_eq!(d0.expression(), "SW / cos(30 deg)");
    assert!((d0.value() - 2.0 / 0.75f64.sqrt()).abs() < 1e-9);
    let d1 = params.get(params.find("d1").unwrap()).unwrap();
    assert_eq!(d1.expression(), "SW / 2");
    let d2 = params.get(params.find("d2").unwrap()).unwrap();
    assert!((d2.value() - std::f64::consts::FRAC_PI_4).abs() < 1e-9);
}

/// Two cubes and a combine of their bodies, the bodies named by the
/// extrusions that made them: every item parametric, one body left.
#[test]
fn a_combine_joins_the_bodies_its_record_names() {
    for major in [21, 24, 28] {
        let dc =
            Definitions::from_records(major, &mitcad_ipt::testdesign::combine_design(major, false));
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "combine.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(outcomes, [Outcome::Parametric; 5], "{}", report.text());
        assert_eq!(doc.bodies().len(), 1, "{}", report.text());
    }
}

/// A sheet-metal face (mitcad#211): its style's rules and the face come in
/// as Mitcad's sheet rules (named after the style, with the style's
/// parameters and K-factor) and sheet face, at the face's place on the
/// timeline, the material on the side the plate's direction gives; a
/// second face of the style uses the same rules; a
/// changed `Thickness` rebuilds the rules.
#[test]
fn a_sheet_metal_face_replays_as_sheet_rules_and_a_sheet_face() {
    use mitcad_model::features::FeatureDef;
    let style = mitcad_ipt::sheet::Style {
        name: Some("Default_mm".to_owned()),
        unfold: Some("Default_KFactor".to_owned()),
        k_factor: Some((0.44, "0.440 ul".to_owned())),
    };
    for (major, direction, side) in [
        (24, [0.0, 0.0, 1.0], "front"),
        (28, [0.0, 0.0, -1.0], "back"),
    ] {
        let records = mitcad_ipt::testdesign::sheet_face_design(major, direction, 0, 2);
        let dc = Definitions::from_records(major, &records);
        let design =
            mitcad_ipt::design::design_with(&dc, DisplayUnit::Mm, "sheet.ipt", None, &style);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
        assert_eq!(outcomes, [Outcome::Parametric; 3], "{}", report.text());
        // The timeline: the sketch, the rules and the face, by name.
        let timeline: Vec<(String, &str)> = doc
            .features()
            .map(|f| {
                let kind = match &f.def {
                    FeatureDef::Sketch(_) => "sketch",
                    FeatureDef::SheetRules(_) => "sheet_rules",
                    FeatureDef::SheetFace(_) => "sheet_face",
                    _ => "other",
                };
                (f.name.clone(), kind)
            })
            .collect();
        assert_eq!(
            timeline,
            [
                ("Sketch1".to_owned(), "sketch"),
                ("Sheet rules Default_mm".to_owned(), "sheet_rules"),
                ("Face1".to_owned(), "sheet_face"),
                ("Face2".to_owned(), "sheet_face"),
            ]
        );
        let rules: serde_json::Value =
            serde_json::from_str(&doc.query(r#"{"query": "sheet_rules"}"#).unwrap()).unwrap();
        let r = &rules[0]["rules"];
        assert_eq!(r["reference_side"], side, "{rules}");
        assert!(
            (r["thickness"].as_f64().unwrap() - 1.0).abs() < 1e-9,
            "{rules}"
        );
        assert!((r["allowance"]["k"].as_f64().unwrap() - 0.44).abs() < 1e-12);
        assert!((r["corner_relief"]["width"].as_f64().unwrap() - 4.0).abs() < 1e-9);
        assert_eq!(doc.bodies().len(), 2);
        // Both faces follow the one rule.
        assert_eq!(rules.as_array().map(Vec::len), Some(1), "{rules}");
        // The thickness follows the style's parameter.
        doc.set_parameter_expression("Thickness", "2 mm", None)
            .unwrap();
        let rules: serde_json::Value =
            serde_json::from_str(&doc.query(r#"{"query": "sheet_rules"}"#).unwrap()).unwrap();
        assert!((rules[0]["rules"]["thickness"].as_f64().unwrap() - 2.0).abs() < 1e-9);
        assert!((rules[0]["rules"]["bend_radius"].as_f64().unwrap() - 2.0).abs() < 1e-9);
    }
}

/// A dimension between geometry projected from the model is driven while
/// its parameter `d0` is in the part's table: the import makes `d0` the
/// sketch's reference with the value the sketch measures (mitcad#250),
/// not a user parameter beside a reference of the dimension's own; `Gap`
/// = `d0` follows it.
#[test]
fn a_driven_dimensions_table_parameter_is_its_reference() {
    use mitcad_model::expr::ParamKind;
    for major in [21, 24, 28] {
        let records = mitcad_ipt::testdesign::driven_reference_design(major);
        let dc = Definitions::from_records(major, &records);
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "driven.ipt", None);
        let mut doc = Document::new(MockKernel::default());
        let report = import_design(&mut doc, &design.dump, &mut NoGeometry, &options());
        assert_eq!(report.items.len(), 1, "{}", report.text());
        let params = doc.parameters();
        let d0 = params
            .find("d0")
            .unwrap_or_else(|| panic!("major {major}: no d0\n{}", report.text()));
        let p = params.get(d0).unwrap();
        assert_eq!(
            p.kind(),
            ParamKind::Reference,
            "major {major}\n{}",
            report.text()
        );
        assert!(params.owner(d0).is_some());
        assert!((p.value() - 10.0).abs() < 1e-9, "{}", p.value());
        let gap = params.get(params.find("Gap").unwrap()).unwrap();
        assert!((gap.value() - 10.0).abs() < 1e-9, "{}", gap.value());
        // No reference of the dimension's own beside it.
        let references = params
            .iter()
            .filter(|p| p.kind() == ParamKind::Reference)
            .count();
        assert_eq!(references, 1, "major {major}");
    }
}

/// The directions of a rectangular pattern of features stored without a
/// pattern direction record (mitcad#288): two directions `40df52ce…`, or a
/// path whose first line the copies follow (reversed by its boolean); with
/// a boolean of the pattern set the direction is left to the history.
#[test]
fn pattern_directions_without_a_direction_record_are_read() {
    use mitcad_ipt::testdesign::{PatternDirections, feature_pattern_design};
    let pattern = |major: u8, directions: PatternDirections, set: &[usize]| {
        let records = feature_pattern_design(major, directions, set);
        let dc = Definitions::from_records(major, &records);
        let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "pattern.ipt", None);
        let dump = serde_json::to_value(&design.dump).unwrap();
        let item = dump["timeline"]["items"]
            .as_array()
            .unwrap()
            .iter()
            .find(|i| i["objectType"] == "RectangularPatternFeature")
            .cloned()
            .unwrap_or_else(|| panic!("major {major}: no pattern: {:?}", design.notes));
        (item["detail"].clone(), design.notes)
    };
    let close = |v: &serde_json::Value, e: [f64; 3]| {
        let v: Vec<f64> = v
            .as_array()
            .unwrap_or_else(|| panic!("no direction: {v}"))
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect();
        v.len() == 3 && (0..3).all(|k| (v[k] - e[k]).abs() < 1e-12)
    };
    for major in [16, 24, 28] {
        let (d, notes) = pattern(major, PatternDirections::Vectors, &[]);
        assert!(
            close(&d["directionOne"], [0.75f64.sqrt(), 0.0, -0.5]),
            "{d}"
        );
        assert!(close(&d["directionTwo"], [0.0, 0.0, -1.0]), "{d}");
        assert_eq!(d["quantityOne"]["name"], "d4", "{d}");
        assert_eq!(d["distanceTwo"]["name"], "d7", "{d}");
        assert_eq!(d["isSymmetricInDirectionOne"], false, "{d}");
        assert_eq!(d["isSymmetricInDirectionTwo"], false, "{d}");
        assert!(d.get("_ipt_sense").is_none(), "{d}");
        // The third element along the first direction, second along the
        // second: element 2 + 3 x 1.
        assert_eq!(d["suppressedElementsIds"], serde_json::json!([5]), "{d}");
        assert!(notes.is_empty(), "{notes:?}");
        let (d, notes) = pattern(major, PatternDirections::Vectors, &[0]);
        assert!(d.get("directionOne").is_none(), "{d}");
        assert!(
            notes.iter().any(|n| n.contains("found with the history")),
            "{notes:?}"
        );
        // The last setting of each direction is its symmetric one
        // (mitcad#6193): the directions stay read, and which elements are
        // left out is not (their numbers are not known then).
        for (set, symmetric) in [(6, [true, false]), (7, [false, true])] {
            let (d, notes) = pattern(major, PatternDirections::Vectors, &[set]);
            assert!(close(&d["directionTwo"], [0.0, 0.0, -1.0]), "{d}");
            assert_eq!(d["isSymmetricInDirectionOne"], symmetric[0], "{d}");
            assert_eq!(d["isSymmetricInDirectionTwo"], symmetric[1], "{d}");
            assert!(d.get("_ipt_sense").is_none(), "{d}");
            assert!(d.get("suppressedElementsIds").is_none(), "{d}");
            assert!(
                notes.iter().any(|n| n.contains("skipped elements")),
                "{notes:?}"
            );
        }
    }
    let (d, _) = pattern(16, PatternDirections::Path(false), &[]);
    assert!(close(&d["directionOne"], [-1.0, 0.0, 0.0]), "{d}");
    assert!(d.get("directionTwo").is_none(), "{d}");
    assert!(d.get("isSymmetricInDirectionTwo").is_none(), "{d}");
    assert_eq!(d["suppressedElementsIds"], serde_json::json!([]), "{d}");
    let (d, _) = pattern(16, PatternDirections::Path(true), &[]);
    assert!(close(&d["directionOne"], [1.0, 0.0, 0.0]), "{d}");
}

/// The browser's light bulbs (mitcad#2649): a sketch no feature uses comes
/// in shown or hidden as the file keeps it, so does a work plane, and the
/// used sketch is hidden (as Mitcad's default hides it) or shown as the
/// file says; the report counts them as the `.f3d` import's does. The part
/// copied into a component of an assembly, as the `.iam` import copies each
/// part it replays, keeps them.
#[test]
fn sketches_and_work_planes_come_in_with_the_files_light_bulbs() {
    use mitcad_import::LightBulbReport;
    use mitcad_model::ids::ComponentUid;
    use mitcad_model::transform::Transform;
    const NAMES: [&str; 5] = [
        "Sketch1",
        "Sketch2",
        "Sketch3",
        "Work Plane1",
        "Work Plane2",
    ];
    let shown = |doc: &Document<MockKernel>, component: ComponentUid| -> Vec<(String, bool)> {
        doc.features()
            .filter(|f| f.component == component && NAMES.contains(&f.name.as_str()))
            .filter_map(|f| Some((f.name.clone(), doc.feature_shown(f.uid)?)))
            .collect()
    };
    // Every feature with a light bulb, by kind in timeline order.
    let bulbs = |doc: &Document<MockKernel>, component: ComponentUid| -> Vec<(&str, bool)> {
        doc.features()
            .filter(|f| f.component == component)
            .filter_map(|f| Some((f.def.type_name(), doc.feature_shown(f.uid)?)))
            .collect()
    };
    for major in [24, 28] {
        for used_shown in [false, true] {
            let records = mitcad_ipt::testdesign::light_bulbs_design(major, used_shown);
            let dc = Definitions::from_records(major, &records);
            let design = mitcad_ipt::design::design(&dc, DisplayUnit::Mm, "bulbs.ipt", None);
            let mut part = Document::new(MockKernel::default());
            let report = import_design(&mut part, &design.dump, &mut NoGeometry, &options());
            let outcomes: Vec<Outcome> = report.items.iter().map(|i| i.outcome).collect();
            assert_eq!(outcomes, [Outcome::Parametric; 6], "{}", report.text());
            let expected: Vec<(String, bool)> = [
                ("Sketch1", used_shown),
                ("Sketch2", true),
                ("Sketch3", false),
                ("Work Plane1", false),
                ("Work Plane2", true),
            ]
            .iter()
            .map(|(n, on)| ((*n).to_owned(), *on))
            .collect();
            assert_eq!(
                shown(&part, ComponentUid::ROOT),
                expected,
                "{}",
                report.text()
            );
            // Set where they differ from the default: the hidden sketch
            // and work plane, and the used sketch where it is shown.
            assert_eq!(
                report.light_bulbs,
                LightBulbReport {
                    sketch_bulbs: 3,
                    sketch_bulbs_unknown: 0,
                    construction_bulbs: 2,
                    construction_bulbs_unknown: 0,
                    hidden_by_file: 2 + usize::from(!used_shown),
                    hidden_by_default: 0,
                    bulbs_set: 2 + usize::from(used_shown),
                    copied: 0,
                    copies_differ: 0,
                    carrier_planes: 0,
                    // Sketch2, Work Plane2 and the used Sketch1 where the
                    // file shows it.
                    sketches_shown: 1 + usize::from(used_shown),
                    sketches_shown_in_file: 1 + usize::from(used_shown),
                    construction_shown: 1,
                    construction_shown_in_file: 1,
                    differ_from_file: 0,
                    sketch_folders_hidden: 0,
                    body_folders_hidden: 0,
                    construction_folders_hidden: 0,
                }
            );
            assert!(
                report
                    .text()
                    .contains("light bulbs: 3 sketches (0 unknown)")
            );

            let mut assembly = Document::new(MockKernel::default());
            let (component, _) = assembly
                .add_component_copy(
                    &part,
                    Some("bulbs"),
                    ComponentUid::ROOT,
                    Transform::IDENTITY,
                )
                .unwrap();
            let in_part = bulbs(&part, ComponentUid::ROOT);
            assert_eq!(
                in_part.iter().map(|(_, on)| *on).collect::<Vec<_>>(),
                expected.iter().map(|(_, on)| *on).collect::<Vec<_>>(),
                "{in_part:?}"
            );
            assert_eq!(bulbs(&assembly, component), in_part);
        }
    }
}
