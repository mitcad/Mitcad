// SPDX-License-Identifier: MIT
//! The `airfoil_profile` query (mitcad#6184): what the profile fields of an
//! airfoil's panel show, for the sketch's Airfoil and a wing's root and
//! tip. It names the profile that the inputs give and applies a designation
//! to them as a preset (`mitcad_sketch::airfoil::apply_preset`), so that a
//! panel has no rules of its own about codes, percentages and formulas. An
//! airfoil file's text is read into the profile that a panel or an agent
//! then sends (mitcad#6186). See `reference/sketch-geometry.md`, "An
//! airfoil's profile values" and "An airfoil from a file".

use serde::de::IntoDeserializer;
use serde::{Deserialize, Deserializer};
use serde_json::{Map, Value, json};

use super::ApiError;
use mitcad_model::Document;
use mitcad_model::expr::{Unit, value_to_expression, with_decimal_points};
use mitcad_model::features::ValueInput;
use mitcad_model::ids::FeatureUid;
use mitcad_model::internal::values::split_named;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::{Parameters, slot_unit};
use mitcad_model::ratio::{is_ratio_slot, ratio_input, ratio_text};
use mitcad_model::sketch::airfoil::{
    AirfoilFamily, AirfoilProfile, DroppedFormula, FileReading, FileSection, Formulas, KeptFormula,
    apply_preset, change_family, dropped_formulas, formulas_of,
};

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AirfoilProfileQuery {
    /// The profile's inputs as they are now; none for a new airfoil.
    #[serde(default)]
    profile: Option<AirfoilProfile<ValueInput>>,
    /// The family to change them to, `naca_five_digit`: what both have
    /// stays (mitcad#6187). `file`: they stay as they are, and `dropped`
    /// names the formulas an airfoil file has no place for.
    #[serde(default)]
    family: Option<FamilyName>,
    /// Applied to them as a preset: `NACA 2412`, `2412`.
    #[serde(default)]
    designation: Option<String>,
    /// The preset's numbers, or without one those the formulas give now, in
    /// place of formulas.
    #[serde(default)]
    replace_formulas: bool,
    /// The feature that owns the profile's parameters, when it exists and
    /// the inputs name them.
    #[serde(default)]
    owner: Option<FeatureUid>,
    /// The text of an airfoil file, read as the profile instead of the
    /// inputs (mitcad#6186).
    #[serde(default)]
    file: Option<String>,
}

/// A family by its `type`, or an airfoil file, whose type has none.
#[derive(Debug, Clone, Copy, PartialEq)]
enum FamilyName {
    Naca(AirfoilFamily),
    File,
}

impl<'de> Deserialize<'de> for FamilyName {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let name = String::deserialize(deserializer)?;
        if name == "file" {
            return Ok(Self::File);
        }
        AirfoilFamily::deserialize(name.into_deserializer()).map(Self::Naca)
    }
}

pub(super) fn airfoil_profile_json<K: Kernel>(
    doc: &Document<K>,
    query: &AirfoilProfileQuery,
) -> Result<Value, ApiError> {
    let params = doc.parameters();
    // The formulas of the inputs that `profile` has no place for.
    let dropped = |profile: &AirfoilProfile<ValueInput>| -> Value {
        let formulas = query
            .profile
            .as_ref()
            .map(|before| dropped_formulas(params, query.owner, before, profile));
        formulas.iter().flatten().map(dropped_json).collect()
    };
    let formulas = if query.replace_formulas {
        Formulas::Replace
    } else {
        Formulas::Keep
    };
    if let Some(text) = &query.file {
        let beside = match (&query.designation, query.family) {
            (Some(_), _) => Some("a designation"),
            (None, Some(_)) => Some("a family"),
            (None, None) => None,
        };
        if let Some(beside) = beside {
            return Err(ApiError(format!(
                "give {beside} or the text of an airfoil file, not both"
            )));
        }
        let reading = FileSection::read(text).map_err(ApiError)?;
        let file = reading_json(&reading);
        let profile = AirfoilProfile::File(reading.section);
        let mut answer = profile_json(params, &profile, &[])?;
        answer["file"] = file;
        answer["dropped"] = dropped(&profile);
        return Ok(answer);
    }
    let family = match query.family {
        Some(FamilyName::Naca(family)) => Some(family),
        Some(FamilyName::File) => return to_file(params, query),
        None => None,
    };
    let mut kept = Vec::new();
    let of_family = family.map(|family| match &query.profile {
        Some(current) => change_family(params, query.owner, current, family, formulas).profile,
        None => family.start().inputs(),
    });
    let current = of_family.as_ref().or(query.profile.as_ref());
    let profile = match (&query.designation, current) {
        (Some(designation), current) => {
            let preset = AirfoilProfile::from_designation(designation).map_err(ApiError)?;
            let applied = apply_preset(params, query.owner, current, &preset, formulas);
            kept = applied.kept.iter().map(kept_json).collect();
            applied.profile
        }
        (None, Some(profile)) => profile.clone(),
        (None, None) => {
            return Err(ApiError(
                "give the profile, its family, a designation or the text of an airfoil file"
                    .to_owned(),
            ));
        }
    };
    let mut answer = profile_json(params, &profile, &kept)?;
    answer["dropped"] = dropped(&profile);
    if let Some(section) = profile.file() {
        answer["file"] = section_json(section);
    }
    Ok(answer)
}

/// The family `file` without a file yet: the inputs as they are and, in
/// `dropped`, every formula among them, which no file's section has a place
/// for.
fn to_file(params: &Parameters, query: &AirfoilProfileQuery) -> Result<Value, ApiError> {
    let Some(profile) = &query.profile else {
        return Err(ApiError(
            "give the profile that the airfoil file replaces, or the file's text".to_owned(),
        ));
    };
    if query.designation.is_some() {
        return Err(ApiError(
            "give a designation or the family of an airfoil file, not both".to_owned(),
        ));
    }
    let mut answer = profile_json(params, profile, &[])?;
    answer["dropped"] = formulas_of(params, query.owner, profile)
        .iter()
        .map(dropped_json)
        .collect();
    Ok(answer)
}

/// A profile's inputs as they are sent and shown, with what they give.
fn profile_json(
    params: &Parameters,
    profile: &AirfoilProfile<ValueInput>,
    kept: &[Value],
) -> Result<Value, ApiError> {
    let inputs = serde_json::to_value(profile).map_err(|e| ApiError(e.to_string()))?;
    let mut texts = Map::new();
    let mut values = Map::new();
    // None as soon as one input has no value: such a profile has no name.
    let numbers = profile.map_params("", &mut |field, input| {
        texts.insert(field.to_owned(), json!(shown(field, input)));
        let value = value_of(params, field, input);
        values.insert(field.to_owned(), json!(value));
        Ok::<Option<f64>, ApiError>(value)
    })?;
    let designation = numbers
        .map_params("", &mut |_, value: &Option<f64>| value.ok_or(()))
        .ok()
        .and_then(|numbers| numbers.designation());
    Ok(json!({
        "profile": inputs,
        "texts": texts,
        "values": values,
        "designation": designation,
        "kept": kept,
    }))
}

/// What a stored section says of the file it was read from; the deviation
/// is a share of the chord.
fn section_json(section: &FileSection) -> Value {
    json!({
        "name": section.name(),
        "points": section.points(),
        "deviation": section.deviation(),
    })
}

/// The same of a file read now, with its layout and what the reader skipped.
pub(super) fn reading_json(reading: &FileReading) -> Value {
    let mut file = section_json(&reading.section);
    file["layout"] = json!(reading.layout.name());
    file["warnings"] = json!(reading.warnings);
    file
}

/// A formula a designation left in place (`kept`).
pub(super) fn kept_json(formula: &KeptFormula) -> Value {
    json!({
        "field": formula.field,
        "formula": formula.formula,
        "value": formula.value,
        "text": formula.value.map(|v| shown_number(&formula.field, v)),
        "preset": formula.preset,
        "preset_text": shown_number(&formula.field, formula.preset),
    })
}

/// A formula of an input the new family does not have (`dropped`).
pub(super) fn dropped_json(formula: &DroppedFormula) -> Value {
    json!({"field": formula.field, "formula": formula.formula})
}

/// What a panel's field shows for an input: a ratio's plain number in
/// percent (`Thick = 0.12` as `Thick = 12 %`), a formula as it is.
fn shown(field: &str, input: &ValueInput) -> String {
    let text = match input {
        ValueInput::Number(value) => return shown_number(field, *value),
        ValueInput::Name(text) => text.trim(),
    };
    if !is_ratio_slot(field) {
        return text.to_owned();
    }
    match split_named(text) {
        Some((name, value)) => format!("{name} = {}", ratio_text(value)),
        None => ratio_text(text),
    }
}

fn shown_number(field: &str, value: f64) -> String {
    let text = value_to_expression(value, slot_unit(field));
    if is_ratio_slot(field) {
        ratio_text(&text)
    } else {
        text
    }
}

/// The value an input has with the document's parameters; None for one that
/// cannot be read.
fn value_of(params: &Parameters, field: &str, input: &ValueInput) -> Option<f64> {
    let text = match input {
        ValueInput::Number(value) => return Some(*value),
        ValueInput::Name(text) => split_named(text).map_or(text.as_str(), |(_, value)| value),
    };
    if is_ratio_slot(field) {
        match ratio_input(text) {
            Ok(Some(ValueInput::Number(value))) => return Some(value),
            Ok(_) => {}
            Err(_) => return None,
        }
    }
    let unit: Unit = slot_unit(field);
    params
        .table()
        .evaluate(&with_decimal_points(text), unit)
        .ok()
        .map(|quantity| quantity.value)
        .filter(|value| value.is_finite())
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::DocumentApi;
    use mitcad_model::Document;
    use mitcad_model::testing::MockKernel;

    fn query(doc: &Document<MockKernel>, mut query: Value) -> Result<Value, String> {
        query["query"] = json!("airfoil_profile");
        doc.query(&query.to_string())
            .map(|r| serde_json::from_str(&r).unwrap())
            .map_err(|e| e.0)
    }

    fn naca(camber: Value, position: Value, thickness: Value) -> Value {
        json!({"type": "naca_four_digit", "camber_ratio": camber,
               "camber_position_ratio": position, "thickness_ratio": thickness})
    }

    #[test]
    fn a_designation_fills_a_new_profile_in_percent() {
        let doc = Document::new(MockKernel::default());
        let answer = query(&doc, json!({"designation": "2412"})).unwrap();
        assert_eq!(answer["designation"], json!("NACA 2412"));
        assert_eq!(
            answer["profile"],
            naca(json!(0.02), json!(0.4), json!(0.12))
        );
        assert_eq!(
            answer["texts"],
            json!({"camber_ratio": "2 %", "camber_position_ratio": "40 %",
                   "thickness_ratio": "12 %"})
        );
        assert_eq!(answer["kept"], json!([]));
        assert!(query(&doc, json!({"designation": "24"})).is_err());
        assert!(query(&doc, json!({})).is_err());
    }

    #[test]
    fn typed_inputs_are_named_only_when_a_code_gives_exactly_them() {
        let doc = Document::new(MockKernel::default());
        let named = |thickness: &str| {
            let profile = naca(json!("2 %"), json!("0,4"), json!(thickness));
            query(&doc, json!({"profile": profile})).unwrap()
        };
        assert_eq!(named("12 %")["designation"], json!("NACA 2412"));
        assert_eq!(named("0.15")["designation"], json!("NACA 2415"));
        assert_eq!(named("0.15")["texts"]["thickness_ratio"], json!("15 %"));
        assert_eq!(named("12.5 %")["designation"], json!(null));
        // One that cannot be read has no value, and the profile no name.
        assert_eq!(named("Thick *")["designation"], json!(null));
        assert_eq!(named("Thick *")["values"]["thickness_ratio"], json!(null));
    }

    #[test]
    fn a_preset_names_the_formulas_it_keeps_and_can_replace_them() {
        let mut doc = Document::new(MockKernel::default());
        doc.command(r#"{"cmd": "add_parameter", "name": "Thick", "expression": "0.2"}"#)
            .unwrap();
        let profile = naca(json!("0 %"), json!("0 %"), json!("Thick / 2"));
        let answer = query(
            &doc,
            json!({"profile": profile, "designation": "NACA 2412"}),
        )
        .unwrap();
        // The kept formula gives 10 %: a code's thickness too.
        assert_eq!(answer["designation"], json!("NACA 2410"));
        assert_eq!(answer["texts"]["camber_ratio"], json!("2 %"));
        assert_eq!(answer["texts"]["thickness_ratio"], json!("Thick / 2"));
        let kept = &answer["kept"][0];
        assert_eq!(kept["field"], json!("thickness_ratio"));
        assert_eq!(kept["formula"], json!("Thick / 2"));
        assert_eq!(kept["text"], json!("10 %"));
        assert_eq!(kept["preset_text"], json!("12 %"));
        let answer = query(
            &doc,
            json!({"profile": profile, "designation": "2412", "replace_formulas": true}),
        )
        .unwrap();
        assert_eq!(answer["kept"], json!([]));
        assert_eq!(answer["designation"], json!("NACA 2412"));
        assert_eq!(answer["texts"]["thickness_ratio"], json!("12 %"));
    }

    #[test]
    fn a_new_parameter_s_name_is_kept_with_its_value() {
        let doc = Document::new(MockKernel::default());
        let profile = naca(json!("0 %"), json!("0 %"), json!("Thick = 15 %"));
        let answer = query(&doc, json!({"profile": profile, "designation": "0012"})).unwrap();
        assert_eq!(answer["texts"]["thickness_ratio"], json!("Thick = 12 %"));
        assert_eq!(answer["designation"], json!("NACA 0012"));
        assert_eq!(answer["values"]["thickness_ratio"], json!(0.12));
    }

    /// The family's own codes (mitcad#6187): leading zeros, the letter and
    /// the hyphen are in the name that comes back.
    #[test]
    fn a_designation_of_each_family_gives_its_fields() {
        let doc = Document::new(MockKernel::default());
        for (typed, name, family, fields) in [
            (
                "23012",
                "NACA 23012",
                "naca_five_digit",
                json!({"design_lift_coefficient": "0.3", "camber_position_ratio": "15 %",
                       "thickness_ratio": "12 %"}),
            ),
            (
                "naca 0008-34",
                "NACA 0008-34",
                "naca_four_digit_modified",
                json!({"camber_ratio": "0 %", "camber_position_ratio": "0 %",
                       "thickness_ratio": "8 %", "leading_edge_index": "3",
                       "thickness_position_ratio": "40 %"}),
            ),
            (
                "63-006",
                "NACA 63-006",
                "naca_six_series",
                json!({"design_lift_coefficient": "0", "uniform_load_ratio": "100 %",
                       "thickness_ratio": "6 %"}),
            ),
            (
                "64a210",
                "NACA 64A210",
                "naca_six_a_series",
                json!({"design_lift_coefficient": "0.2", "thickness_ratio": "10 %"}),
            ),
        ] {
            let answer = query(&doc, json!({"designation": typed})).unwrap();
            assert_eq!(answer["designation"], json!(name));
            assert_eq!(answer["profile"]["type"], json!(family));
            assert_eq!(answer["texts"], fields, "{typed}");
            // The inputs alone give the name back.
            let again = query(&doc, json!({"profile": answer["profile"]})).unwrap();
            assert_eq!(again["designation"], json!(name));
        }
    }

    #[test]
    fn a_family_keeps_what_both_have_and_names_the_formulas_it_has_no_field_for() {
        let mut doc = Document::new(MockKernel::default());
        doc.command(r#"{"cmd": "add_parameter", "name": "Bend", "expression": "0.04"}"#)
            .unwrap();
        let profile = naca(json!("Bend / 2"), json!("40 %"), json!("Thick = 15 %"));
        let answer = query(
            &doc,
            json!({"profile": profile, "family": "naca_five_digit"}),
        )
        .unwrap();
        assert_eq!(answer["profile"]["type"], json!("naca_five_digit"));
        assert_eq!(answer["texts"]["thickness_ratio"], json!("Thick = 15 %"));
        // 40 % is beyond the family's range: its first profile's 15 %.
        assert_eq!(answer["texts"]["camber_position_ratio"], json!("15 %"));
        assert_eq!(answer["designation"], json!("NACA 23015"));
        assert_eq!(
            answer["dropped"],
            json!([{"field": "camber_ratio", "formula": "Bend / 2"}])
        );
        assert_eq!(answer["kept"], json!([]));
        // The same by a designation, and without the formulas on request.
        let preset = json!({"profile": profile, "designation": "23012"});
        assert_eq!(
            query(&doc, preset.clone()).unwrap()["dropped"],
            answer["dropped"]
        );
        let mut replaced = preset;
        replaced["replace_formulas"] = json!(true);
        assert_eq!(query(&doc, replaced).unwrap()["dropped"], answer["dropped"]);
        // The family alone, with the numbers the formulas give.
        let mut lift = profile.clone();
        lift["thickness_ratio"] = json!("Bend * 3");
        let numbers = query(
            &doc,
            json!({"profile": lift, "family": "naca_five_digit", "replace_formulas": true}),
        )
        .unwrap();
        assert_eq!(numbers["texts"]["thickness_ratio"], json!("12 %"));
        assert_eq!(numbers["dropped"], answer["dropped"]);
        // An airfoil file has a place for none; the inputs stay.
        let file = query(&doc, json!({"profile": lift, "family": "file"})).unwrap();
        assert_eq!(file["profile"], lift);
        assert_eq!(
            file["dropped"],
            json!([{"field": "camber_ratio", "formula": "Bend / 2"},
                   {"field": "thickness_ratio", "formula": "Bend * 3"}])
        );
        assert!(query(&doc, json!({"family": "file"})).is_err());
        // A new profile of the family, and one of none.
        let new = query(&doc, json!({"family": "naca_six_a_series"})).unwrap();
        assert_eq!(new["designation"], json!("NACA 63A212"));
        assert!(query(&doc, json!({"family": "naca_seven_series"})).is_err());
    }

    /// 64 is 64A and back; the 6A-series has no 66.
    #[test]
    fn the_series_goes_along_between_the_6_and_the_6a() {
        let doc = Document::new(MockKernel::default());
        let changed = |code: &str, family: &str| {
            let profile = query(&doc, json!({"designation": code})).unwrap()["profile"].clone();
            query(&doc, json!({"profile": profile, "family": family})).unwrap()["designation"]
                .clone()
        };
        assert_eq!(changed("64-212", "naca_six_a_series"), json!("NACA 64A212"));
        assert_eq!(changed("65A008", "naca_six_series"), json!("NACA 65-008"));
        assert_eq!(changed("66-212", "naca_six_a_series"), json!("NACA 63A212"));
    }

    /// A made-up section of 13 points.
    const FILE: &str = "ROOT SECTION
1.0000 0.0010
0.7500 0.0540
0.5000 0.0890
0.2500 0.1000
0.1000 0.0780
0.0250 0.0410
0.0000 0.0000
0.0250 -0.0300
0.1000 -0.0440
0.2500 -0.0490
0.5000 -0.0400
0.7500 -0.0220
1.0000 -0.0010
";

    #[test]
    fn a_file_s_text_is_read_into_a_profile_that_is_sent_back() {
        let doc = Document::new(MockKernel::default());
        let answer = query(&doc, json!({"file": FILE})).unwrap();
        assert_eq!(answer["profile"]["type"], json!("file"));
        assert_eq!(answer["designation"], json!(null));
        assert_eq!(answer["texts"], json!({}));
        let file = &answer["file"];
        assert_eq!(file["name"], json!("ROOT SECTION"));
        assert_eq!(file["points"], json!(13));
        assert_eq!(file["layout"], json!("selig"));
        assert_eq!(file["warnings"], json!([]));
        let deviation = file["deviation"].as_f64().unwrap();
        assert!(deviation < 2e-4, "{deviation}");
        // The profile alone tells the same of its file, but for what only
        // the file had.
        let stored = query(&doc, json!({"profile": answer["profile"]})).unwrap();
        assert_eq!(stored["profile"], answer["profile"]);
        assert_eq!(
            stored["file"],
            json!({"name": "ROOT SECTION", "points": 13, "deviation": file["deviation"]})
        );
    }

    #[test]
    fn a_file_that_is_no_airfoil_is_refused_in_words() {
        let doc = Document::new(MockKernel::default());
        let said = query(&doc, json!({"file": "0 0\n10 0\n10 5\n"})).unwrap_err();
        assert!(said.starts_with("the file is not an airfoil"), "{said}");
        let said = query(&doc, json!({"file": FILE, "designation": "2412"})).unwrap_err();
        assert_eq!(
            said,
            "give a designation or the text of an airfoil file, not both"
        );
        let said = query(&doc, json!({"file": FILE, "family": "naca_five_digit"})).unwrap_err();
        assert_eq!(
            said,
            "give a family or the text of an airfoil file, not both"
        );
    }
}
