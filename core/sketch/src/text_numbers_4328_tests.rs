// SPDX-License-Identifier: MIT
//! A sketch text's height, place, angle and spacing as parameters
//! (mitcad#4328): a parameter's name or an expression is followed, the
//! text's own number keeps the last value, a plain number replaces the
//! formula, a value the text cannot have is refused, and a move keeps the
//! coordinates a formula gives.

use super::*;
use crate::def::SketchDef;
use crate::edit::SketchEdit;
use crate::expr::{ParamSpec, Unit};
use crate::ids::FeatureUid;
use crate::modify::{Item, Map2};
use crate::parameters::Parameters;
use crate::text_numbers::TextNumberKind;
use crate::values::ValueInput;

const TOL: f64 = 1e-9;

fn name(text: &str) -> ValueInput {
    ValueInput::Name(text.to_owned())
}

/// Parameters `Size` 4 mm and `Pos` 10 mm.
fn parameters() -> Parameters {
    let mut params = Parameters::default();
    params
        .add(ParamSpec::user("Size", "4 mm", Unit::MM), None)
        .unwrap();
    params
        .add(ParamSpec::user("Pos", "10 mm", Unit::MM), None)
        .unwrap();
    params
}

/// A sketch with one text `A` at the origin, 5 mm high.
fn one_text(params: &mut Parameters) -> (SketchDef, EntityUid) {
    let mut edit = SketchEdit::new(SketchDef::default(), params, FeatureUid(1), "Sketch1");
    let id = edit
        .text(SketchText::new(EntityUid(0), "A", [0.0, 0.0], 5.0))
        .unwrap();
    (edit.finish().unwrap().0, id)
}

fn text(def: &SketchDef) -> &SketchText {
    &def.texts[0]
}

#[test]
fn numbers_follow_their_parameters() {
    let mut params = parameters();
    let (def, id) = one_text(&mut params);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.set_text_number(id, TextNumberKind::Height, &name("Size"))
        .unwrap();
    edit.set_text_number(id, TextNumberKind::X, &name("Pos * 2"))
        .unwrap();
    edit.set_text_number(id, TextNumberKind::Y, &name("Pos / 2 + 1 mm"))
        .unwrap();
    edit.set_text_number(id, TextNumberKind::Angle, &name("Pos / 1 mm * 9 deg"))
        .unwrap();
    edit.set_text_number(id, TextNumberKind::Spacing, &name("Pos / 1 mm"))
        .unwrap();
    // The expressions are the sketch's own parameters, the name the
    // document's.
    assert_eq!(edit.report.parameters.len(), 4);
    let (def, _) = edit.finish().unwrap();
    let size = params.find("Size").unwrap();
    assert_eq!(def.text_number(id, TextNumberKind::Height), Some(size));
    let own = def.text_number(id, TextNumberKind::X).unwrap();
    assert_eq!(params.owner(own), Some(FeatureUid(1)));
    assert_eq!(params.get(own).unwrap().expression(), "Pos * 2");
    let t = text(&def);
    assert!((t.height - 4.0).abs() < TOL);
    assert!((t.at[0] - 20.0).abs() < TOL && (t.at[1] - 6.0).abs() < TOL);
    assert!((t.angle - std::f64::consts::FRAC_PI_2).abs() < TOL);
    assert!((t.spacing - 10.0).abs() < TOL);

    // A changed parameter: the evaluation lays the text out with the new
    // values; the stored ones are the last.
    let pos = params.find("Pos").unwrap();
    params.set_expression(size, "6 mm").unwrap();
    params.set_expression(pos, "4 mm").unwrap();
    assert!((text(&def).height - 4.0).abs() < TOL);
    let mut evaluated = def.clone();
    evaluated
        .apply_text_numbers(&mut |p| params.value(p).ok_or_else(String::new))
        .unwrap();
    let t = text(&evaluated);
    assert!((t.height - 6.0).abs() < TOL);
    assert!((t.at[0] - 8.0).abs() < TOL && (t.at[1] - 3.0).abs() < TOL);
    assert!((t.angle - 36f64.to_radians()).abs() < TOL);
    assert!((t.spacing - 4.0).abs() < TOL);
    // An edit reads them as they are now.
    let edit = SketchEdit::new(def.clone(), &mut params, FeatureUid(1), "Sketch1");
    assert_eq!(text(&edit.def), text(&evaluated));

    // The records are saved by name and read back.
    let named = def
        .map_params(&mut |_, p| Ok::<_, ()>(params.name(*p)))
        .unwrap();
    let file = serde_json::to_value(&named).unwrap();
    assert_eq!(
        file["text_numbers"][0],
        serde_json::json!({"text": "t1", "of": "height", "value": "Size"}),
        "{file}"
    );
    let back: SketchDef<String> = serde_json::from_value(file).unwrap();
    assert_eq!(back.text_numbers, named.text_numbers);
}

#[test]
fn a_plain_number_replaces_the_formula() {
    let mut params = parameters();
    let (def, id) = one_text(&mut params);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.set_text_number(id, TextNumberKind::X, &name("Pos * 2"))
        .unwrap();
    edit.set_text_number(id, TextNumberKind::Height, &name("Size"))
        .unwrap();
    // A plain number typed as text, with a decimal comma, and a number.
    edit.set_text_number(id, TextNumberKind::X, &name("7,5 mm"))
        .unwrap();
    edit.set_text_number(id, TextNumberKind::Height, &ValueInput::Number(3.0))
        .unwrap();
    edit.set_text_number(id, TextNumberKind::Angle, &name("30 deg"))
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    assert!(def.text_numbers.is_empty(), "{:?}", def.text_numbers);
    let t = text(&def);
    assert!((t.at[0] - 7.5).abs() < TOL);
    assert!((t.height - 3.0).abs() < TOL);
    assert!((t.angle - 30f64.to_radians()).abs() < TOL);
}

#[test]
fn a_value_a_text_cannot_have_is_refused() {
    let mut params = parameters();
    let (def, id) = one_text(&mut params);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    let error = edit
        .set_text_number(id, TextNumberKind::Height, &name("Size - Pos"))
        .unwrap_err();
    assert!(error.contains("greater than zero"), "{error}");
    let error = edit
        .set_text_number(id, TextNumberKind::Height, &ValueInput::Number(0.0))
        .unwrap_err();
    assert!(error.contains("greater than zero"), "{error}");
    let error = edit
        .set_text_number(id, TextNumberKind::Spacing, &name("-100"))
        .unwrap_err();
    assert!(error.contains("-100 %"), "{error}");
    // An angle for a length.
    assert!(
        edit.set_text_number(id, TextNumberKind::X, &name("Pos * 1 deg"))
            .is_err()
    );
    assert!(edit.def.text_numbers.is_empty());

    // A parameter changed to a value the text cannot have fails the
    // evaluation in words.
    edit.set_text_number(id, TextNumberKind::Height, &name("Size"))
        .unwrap();
    let (def, _) = edit.finish().unwrap();
    let size = params.find("Size").unwrap();
    params.set_expression(size, "-1 mm").unwrap();
    let mut evaluated = def.clone();
    let error = evaluated
        .apply_text_numbers(&mut |p| params.value(p).ok_or_else(String::new))
        .unwrap_err();
    assert!(error.contains("greater than zero"), "{error}");
    // An edit keeps the last valid one.
    let edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    assert!((text(&edit.def).height - 4.0).abs() < TOL);
}

#[test]
fn a_move_keeps_what_a_formula_places() {
    let mut params = parameters();
    let (def, id) = one_text(&mut params);
    let mut edit = SketchEdit::new(def, &mut params, FeatureUid(1), "Sketch1");
    edit.set_text_number(id, TextNumberKind::X, &name("Pos"))
        .unwrap();
    edit.move_texts(&[id], &Map2::translation([3.0, 2.0]))
        .unwrap();
    // x follows the parameter, y moved.
    let t = text(&edit.def);
    assert!((t.at[0] - 10.0).abs() < TOL && (t.at[1] - 2.0).abs() < TOL);
    // Deleting the text drops its records.
    edit.remove(&[Item::Text(id)]).unwrap();
    let (def, _) = edit.finish().unwrap();
    assert!(def.texts.is_empty() && def.text_numbers.is_empty());
}
