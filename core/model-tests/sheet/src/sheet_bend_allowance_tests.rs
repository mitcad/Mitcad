// SPDX-License-Identifier: MIT
//! Bend tables and unfold equations as allowance methods (mitcad#3122;
//! reference/sheet-metal.md, "Bend tables and unfold equations") through the JSON api:
//! a wrong equation or table refused when it is entered, a shipped table or
//! a CSV text saved as rows, the `sheet_bend_table` query (the shipped
//! tables and a table's CSV export) and the method the sheet bodies name.
//! The developed lengths with OCCT are `cli.sheet_bend_table_equation`.

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn rules(allowance: Value) -> Value {
    json!({"type":"sheet_rules","thickness":2,"bend_radius":0.5,
        "allowance":allowance,"reference_side":"front",
        "bend_relief":{"type":"round","width":1,"depth":2},
        "corner_relief":{"type":"round","width":1,"depth":2}})
}

fn add(doc: &mut Document<MockKernel>, allowance: Value) -> Result<FeatureUid, String> {
    let answer = doc
        .command(&json!({"cmd":"add_feature","def":rules(allowance)}).to_string())
        .map_err(|e| e.to_string())?;
    let answer: Value = serde_json::from_str(&answer).unwrap();
    Ok(serde_json::from_value(answer["uid"].clone()).unwrap())
}

#[test]
fn a_wrong_equation_or_table_is_refused_when_it_is_entered() {
    let mut doc = Document::new(MockKernel::default());
    for (allowance, said) in [
        (
            json!({"type":"equation","expression":"angle * (radius + 0.44 * thicknes)"}),
            "the unfold equation uses “thicknes”",
        ),
        (
            json!({"type":"equation","expression":"thickness * radius"}),
            "the unfold equation must give a length",
        ),
        (
            json!({"type":"bend_table","rows":[]}),
            "the bend table has no rows",
        ),
        (
            json!({"type":"bend_table","csv":"thickness,radius,angle,allowance\n2,0.5,ninety,2\n"}),
            "line 2 of the bend table's CSV text has no angle",
        ),
        (
            json!({"type":"bend_table","preset":"brass"}),
            "MitCad ships no bend table “brass”",
        ),
    ] {
        let error = add(&mut doc, allowance.clone()).unwrap_err();
        assert!(error.contains(said), "{allowance}: {error}");
    }
    // A right one is kept as typed.
    let uid = add(
        &mut doc,
        json!({"type":"equation","expression":"angle * (radius + 0.44 * thickness)"}),
    )
    .unwrap();
    assert!(matches!(doc.status(uid), Some(FeatureStatus::Ok)));
    let answer = query(&doc, json!({"query":"sheet_rules","feature":uid}));
    assert_eq!(
        answer["rules"]["allowance"],
        json!({"type":"equation","expression":"angle * (radius + 0.44 * thickness)"})
    );
    // Editing it to a wrong one is refused too, and the rules stay.
    let error = doc
        .command(
            &json!({"cmd":"edit_feature","uid":uid,
                "def":rules(json!({"type":"equation","expression":"angle *"}))})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("the unfold equation cannot be read"),
        "{error}"
    );
    let answer = query(&doc, json!({"query":"sheet_rules","feature":uid}));
    assert_eq!(answer["rules"]["allowance"]["type"], "equation");
}

#[test]
fn a_shipped_table_or_csv_text_is_saved_as_rows_and_exported_as_csv() {
    let mut doc = Document::new(MockKernel::default());
    let answer = query(&doc, json!({"query":"sheet_bend_table"}));
    let ids: Vec<&str> = answer["presets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["steel", "stainless_steel", "aluminium"]);

    let steel = add(&mut doc, json!({"type":"bend_table","preset":"steel"})).unwrap();
    assert!(matches!(doc.status(steel), Some(FeatureStatus::Ok)));
    let saved = query(&doc, json!({"query":"sheet_rules","feature":steel}));
    let rows = saved["rules"]["allowance"]["rows"].as_array().unwrap();
    assert_eq!(
        rows.len(),
        answer["presets"][0]["rows"].as_u64().unwrap() as usize
    );
    assert_eq!(saved["rules"]["allowance"]["preset"], "steel");
    let exported = query(&doc, json!({"query":"sheet_bend_table","rules":steel}));
    assert_eq!(exported["preset"], "steel");
    assert_eq!(exported["values"], "allowance");
    let csv = exported["csv"].as_str().unwrap();
    assert!(
        csv.starts_with("thickness_mm,radius_mm,angle_deg,allowance_mm\r\n"),
        "{csv}"
    );

    // The exported text read back as another rules' table: the same rows,
    // without the shipped table's name.
    let own = add(&mut doc, json!({"type":"bend_table","csv":csv})).unwrap();
    let saved_own = query(&doc, json!({"query":"sheet_rules","feature":own}));
    assert_eq!(saved_own["rules"]["allowance"]["rows"], json!(rows));
    assert_eq!(saved_own["rules"]["allowance"]["preset"], Value::Null);
    assert_eq!(saved_own["rules"]["allowance"]["csv"], Value::Null);

    // An allowance as the panel gives it, and a shipped table by its id.
    let panel = query(
        &doc,
        json!({"query":"sheet_bend_table","allowance":{"type":"bend_table","values":"deduction",
            "rows":[{"thickness":2,"radius":0.5,"angle_deg":90,"value":1.5}]}}),
    );
    assert_eq!(
        panel["csv"],
        "thickness_mm,radius_mm,angle_deg,deduction_mm\r\n2,0.5,90,1.5\r\n"
    );
    let shipped = query(
        &doc,
        json!({"query":"sheet_bend_table","preset":"aluminium"}),
    );
    assert_eq!(shipped["preset"], "aluminium");
    // Rules of another method have no table to export.
    let k = add(&mut doc, json!({"type":"k_factor","k":0.44})).unwrap();
    let error = doc
        .query(&json!({"query":"sheet_bend_table","rules":k}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("not a bend table"), "{error}");
}

#[test]
fn the_sheet_bodies_name_the_method_and_a_fold_outside_the_table_warns_the_rules() {
    let mut doc = Document::new(MockKernel::default());
    let uid = add(
        &mut doc,
        json!({"type":"bend_table","rows":[
            {"thickness":2,"radius":1,"angle_deg":90,"value":3.1},
            {"thickness":2,"radius":4,"angle_deg":90,"value":7.8}]}),
    )
    .unwrap();
    // The rules' radius of 0.5 mm is below the table's radii: a warning in
    // words on the rules.
    let warnings = doc.warnings(uid);
    assert!(
        warnings.iter().any(|w| w.contains(
            "the bend table does not reach a fold of 2 mm sheet with an inside radius of 0.5 mm \
             bent 90°: its inside radii for 2 mm sheet run from 1 to 4 mm"
        )),
        "{warnings:?}"
    );
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(20.0))
        .unwrap()
        .region;
    let face =
        json!({"type":"sheet_face","rules":uid,"profiles":[{"sketch":sketch,"region":region}]});
    doc.add_feature(&def(face), None).unwrap();
    let bodies = query(&doc, json!({"query":"sheet_bodies"}));
    assert_eq!(bodies[0]["allowance"], "bend_table", "{bodies}");
    assert_eq!(bodies[0]["k_factor"], Value::Null);
}
