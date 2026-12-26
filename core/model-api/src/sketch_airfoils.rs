// SPDX-License-Identifier: MIT
//! `sketch.airfoil`, `sketch.edit_airfoil` and the `airfoils` of the
//! `sketch` query (mitcad#6184): an airfoil drawn from its values and kept
//! as one object of the sketch (`mitcad_sketch::sketch_airfoil`). See
//! `reference/sketch-geometry.md`, "Airfoils in a sketch".

use serde::Deserialize;
use serde_json::{Value, json};

use super::airfoil_profile::{dropped_json, kept_json, reading_json};
use mitcad_model::features::ValueInput;
use mitcad_model::features::sketch::SketchDef;
use mitcad_model::parameters::{ParamId, Parameters};
use mitcad_model::sketch::airfoil::{
    AirfoilDef, AirfoilFamily, AirfoilProfile, FileReading, FileSection, Formulas, Placement,
    TrailingEdge, apply_preset, change_family, dropped_formulas,
};
use mitcad_model::sketch::edit::SketchEdit;
use mitcad_model::sketch::sketch_airfoil::{AirfoilMade, SketchAirfoil};
use mitcad_model::sketch::{ConstraintUid, EntityIndex, Ref};

/// The chord length of a new airfoil that gives none, mm: Insert Points'.
const DEFAULT_CHORD: f64 = 100.0;

/// The fields the two commands share. Those left out keep what the edited
/// airfoil has; a new one takes the defaults.
#[derive(Debug, Default)]
pub(super) struct AirfoilFields {
    /// The profile's values, or only those that change; as an object, so
    /// that every family of profiles is read by its own definition.
    pub profile: Option<Value>,
    pub designation: Option<String>,
    /// The designation's numbers, or without one those the formulas give
    /// now, in place of formulas.
    pub replace_formulas: bool,
    pub trailing_edge: Option<TrailingEdge<ValueInput>>,
    pub chord: Option<ValueInput>,
    pub incidence_angle: Option<ValueInput>,
    pub pivot_ratio: Option<ValueInput>,
    pub x: Option<ValueInput>,
    pub y: Option<ValueInput>,
}

/// Runs either command: `airfoil` is the one edited, None for a new one.
/// The answer's own fields.
pub(super) fn draw(
    edit: &mut SketchEdit<'_>,
    airfoil: Option<ConstraintUid>,
    fields: AirfoilFields,
) -> Result<(Vec<String>, Value), String> {
    let current = match airfoil {
        Some(id) => Some(
            edit.def
                .airfoils
                .iter()
                .find(|a| a.id == id)
                .ok_or_else(|| {
                    mitcad_model::notice::said(
                        "the airfoil is no longer in the sketch",
                        format!("airfoil {id} does not exist"),
                    )
                })?
                .inputs(&|p| edit.parameters().name(p))?,
        ),
        None => None,
    };
    let Given {
        def: input,
        kept,
        dropped,
        file,
    } = definition(edit, current, fields)?;
    let made = match airfoil {
        Some(id) => edit.edit_airfoil(id, &input)?,
        None => edit.airfoil(&input)?,
    };
    let curves = made
        .airfoil
        .curves()
        .into_iter()
        .map(|c| Ref::Curve(c).to_string())
        .collect();
    let mut answer = json!({"airfoil": made_json(&made)});
    if !kept.is_empty() {
        answer["kept"] = json!(kept);
    }
    if !dropped.is_empty() {
        answer["dropped"] = json!(dropped);
    }
    if let Some(file) = file {
        answer["file"] = reading_json(&file);
    }
    Ok((curves, answer))
}

/// The definition to submit.
struct Given {
    def: AirfoilDef<ValueInput>,
    /// The formulas a designation left in place.
    kept: Vec<Value>,
    /// The formulas the new family of profiles has no input for.
    dropped: Vec<Value>,
    /// The airfoil file whose text the fields gave.
    file: Option<FileReading>,
}

fn definition(
    edit: &SketchEdit<'_>,
    current: Option<AirfoilDef<ValueInput>>,
    fields: AirfoilFields,
) -> Result<Given, String> {
    let (mut profile, trailing_edge, placement) = match current {
        Some(def) => (Some(def.profile), def.trailing_edge, def.placement),
        None => (
            None,
            TrailingEdge::Standard,
            Placement {
                chord: ValueInput::Number(DEFAULT_CHORD),
                incidence_angle: ValueInput::Number(0.0),
                pivot_ratio: ValueInput::Number(0.0),
                x: ValueInput::Number(0.0),
                y: ValueInput::Number(0.0),
            },
        ),
    };
    let before = profile.clone();
    let formulas = if fields.replace_formulas {
        Formulas::Replace
    } else {
        Formulas::Keep
    };
    // A designation first, then the values given beside it.
    let mut kept = Vec::new();
    if let Some(designation) = &fields.designation {
        let preset = AirfoilProfile::from_designation(designation)?;
        let applied = apply_preset(
            edit.parameters(),
            Some(edit.owner()),
            profile.as_ref(),
            &preset,
            formulas,
        );
        kept = applied.kept;
        profile = Some(applied.profile);
    }
    let mut file = None;
    if let Some(given) = &fields.profile {
        kept.retain(|k| given.get(&k.field).is_none());
        // Another family keeps the inputs it shares (mitcad#6187).
        if let Some(family) = other_family(profile.as_ref(), given) {
            kept.clear();
            let owner = Some(edit.owner());
            profile = profile.map(|current| {
                change_family(edit.parameters(), owner, &current, family, formulas).profile
            });
        }
        let (changed, read) = changed_profile(profile.as_ref(), given)?;
        if changed.file().is_some() {
            // Nothing of the designation's profile is left.
            kept.clear();
        }
        profile = Some(changed);
        file = read;
    }
    let Some(profile) = profile else {
        return Err(
            "give the airfoil's designation (NACA 2412), its profile or the text of its file"
                .to_owned(),
        );
    };
    let dropped = before
        .map(|before| dropped_formulas(edit.parameters(), Some(edit.owner()), &before, &profile))
        .unwrap_or_default();
    let def = AirfoilDef {
        profile,
        trailing_edge: fields.trailing_edge.unwrap_or(trailing_edge),
        placement: Placement {
            chord: fields.chord.unwrap_or(placement.chord),
            incidence_angle: fields.incidence_angle.unwrap_or(placement.incidence_angle),
            pivot_ratio: fields.pivot_ratio.unwrap_or(placement.pivot_ratio),
            x: fields.x.unwrap_or(placement.x),
            y: fields.y.unwrap_or(placement.y),
        },
    };
    Ok(Given {
        def,
        kept: kept.iter().map(kept_json).collect(),
        dropped: dropped.iter().map(dropped_json).collect(),
        file,
    })
}

/// An airfoil file given by its text (mitcad#6186).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FileText {
    #[serde(rename = "type")]
    kind: String,
    text: String,
    #[serde(default)]
    name: Option<String>,
}

/// The family of a `given` profile that `current` is not of; None without
/// one, for the same one and for a file's section.
fn other_family(
    current: Option<&AirfoilProfile<ValueInput>>,
    given: &Value,
) -> Option<AirfoilFamily> {
    let family: AirfoilFamily = serde_json::from_value(given.get("type")?.clone()).ok()?;
    (current?.family() != Some(family)).then_some(family)
}

/// `current` with the values `given` names; a new airfoil's profile is
/// given whole, and so is another file, by its text (whose reading comes
/// with it) or by the curves `airfoil_profile` answered.
fn changed_profile(
    current: Option<&AirfoilProfile<ValueInput>>,
    given: &Value,
) -> Result<(AirfoilProfile<ValueInput>, Option<FileReading>), String> {
    let Some(fields) = given.as_object() else {
        return Err("\"profile\" is an object with the profile's type and values".to_owned());
    };
    let mut whole = json!({});
    if fields.contains_key("text") || fields.contains_key("upper") {
        whole["type"] = json!("file");
    } else if let Some(current) = current {
        let stored = serde_json::to_value(current).map_err(|e| e.to_string())?;
        if fields.get("type").is_none_or(|t| *t == stored["type"]) {
            whole = stored;
        }
    }
    for (field, value) in fields {
        whole[field.as_str()] = value.clone();
    }
    // Read here for what it says of the file; the refusal is the reader's.
    if let Ok(file) = serde_json::from_value::<FileText>(whole.clone())
        && file.kind == "file"
    {
        let mut reading = FileSection::read(&file.text)?;
        reading.section = reading.section.named(file.name);
        return Ok((AirfoilProfile::File(reading.section.clone()), Some(reading)));
    }
    serde_json::from_value(whole)
        .map(|profile| (profile, None))
        .map_err(|e| format!("profile: {e}"))
}

/// The answer's `airfoil`: its id, and what it drew by name.
fn made_json(made: &AirfoilMade) -> Value {
    let mut value = ids_json(&made.airfoil);
    value["leading_edge"] = json!(Ref::Point(made.parts.leading_edge));
    value["upper_end"] = json!(Ref::Point(made.parts.upper_end()));
    value["lower_end"] = json!(Ref::Point(made.parts.lower_end()));
    value["chord_end"] = json!(Ref::Point(made.parts.chord_end));
    value["deviation"] = json!(made.deviation);
    value
}

fn ids_json(airfoil: &SketchAirfoil) -> Value {
    json!({
        "id": airfoil.id,
        "upper": Ref::Curve(airfoil.upper),
        "lower": Ref::Curve(airfoil.lower),
        "trailing_edge": airfoil.trailing_edge.map(Ref::Curve),
        "chord": Ref::Curve(airfoil.chord),
        "pivot": Ref::Point(airfoil.pivot),
        "quarter_chord": Ref::Point(airfoil.quarter_chord),
    })
}

/// The `sketch` query's `airfoils`: each one's ids, its definition with
/// the parameters' names (`section`), the same with their values now
/// (`values`), its parameters by field, and its designation (null for a
/// profile no code gives).
pub(super) fn airfoils_json(def: &SketchDef, params: &Parameters) -> Vec<Value> {
    let index = EntityIndex::new(&def.entities);
    def.airfoils
        .iter()
        .map(|airfoil| {
            let mut value = ids_json(airfoil);
            if let Ok(parts) = airfoil.parts(&index) {
                value["leading_edge"] = json!(Ref::Point(parts.leading_edge));
                value["upper_end"] = json!(Ref::Point(parts.upper_end()));
                value["lower_end"] = json!(Ref::Point(parts.lower_end()));
                value["chord_end"] = json!(Ref::Point(parts.chord_end));
            }
            let mut fields = serde_json::Map::new();
            let named = airfoil
                .section
                .map_params("", &mut |slot, id: &ParamId| {
                    fields.insert(
                        slot.to_owned(),
                        json!({"parameter": params.name(*id), "value": params.value(*id),
                               "expression": params.get(*id).map(|p| p.expression().to_owned())}),
                    );
                    Ok::<_, ()>(params.name(*id))
                })
                .ok();
            let values = airfoil.section.values(params).ok();
            value["section"] = json!(named);
            value["values"] = json!(values);
            // A file's curves are no values, and the section has them.
            if let Some(Value::Object(profile)) = value.pointer_mut("/values/profile") {
                profile.remove("upper");
                profile.remove("lower");
            }
            value["parameters"] = Value::Object(fields);
            value["designation"] = json!(values.as_ref().and_then(|v| v.profile.designation()));
            value
        })
        .collect()
}
