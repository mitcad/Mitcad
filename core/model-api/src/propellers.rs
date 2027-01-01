// SPDX-License-Identifier: MIT
//! Propellers (mitcad#7254; `reference/solid-features.md`, "Propeller"; the
//! feature is `mitcad_model::features::propeller`): the `propeller_blade`
//! query, and the commands that put a station into a blade, change one and
//! take some out. Each command is an edit of the feature, one undo step:
//! the other stations keep their ids and their parameters.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{ApiError, DocumentApi, names, words_with_detail};
use mitcad_model::expr::{Unit, value_to_expression};
use mitcad_model::features::propeller::report::PropellerReport;
use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::FeatureUid;
use mitcad_model::internal::values::split_named;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, FeatureStatus};

/// The `propeller_blade` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PropellerBladeQuery {
    /// The Propeller; left out with `preview`.
    #[serde(default)]
    uid: Option<FeatureUid>,
    /// The previewed definition's blade instead of the feature's.
    #[serde(default)]
    preview: bool,
    /// The section at each of these distances from the shaft's axis, mm.
    #[serde(default)]
    radii: Vec<f64>,
}

/// The `add_propeller_station` command.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct AddStation {
    uid: FeatureUid,
    /// A station as the definition lists them. What it leaves out is what
    /// the blade has at its radius, or what the station `like` has.
    station: Map<String, Value>,
    /// The station to copy.
    #[serde(default)]
    like: Option<String>,
}

/// The `edit_propeller_station` command.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EditStation {
    uid: FeatureUid,
    station: String,
    /// The fields that change; null takes one away.
    changes: Map<String, Value>,
}

/// The `remove_propeller_stations` command.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RemoveStations {
    uid: FeatureUid,
    stations: Vec<String>,
}

pub(super) fn report_json(report: &PropellerReport) -> Value {
    json!(report)
}

/// The `propeller_blade` query.
pub(super) fn blade_json<K: Kernel>(
    doc: &Document<K>,
    query: &PropellerBladeQuery,
) -> Result<Value, ApiError> {
    if query.preview {
        let report = doc
            .preview_propeller(&query.radii)
            .ok_or_else(|| ApiError("no propeller that makes a blade is being previewed".into()))?;
        let mut value = report_json(&report);
        value["status"] = json!("preview");
        return Ok(value);
    }
    let uid = query
        .uid
        .ok_or_else(|| ApiError("the propeller_blade query needs the feature's uid".into()))?;
    let mut value = report_json(&doc.propeller_report(uid, &query.radii)?);
    let status = doc.status(uid);
    value["uid"] = json!(uid);
    value["name"] = json!(doc.feature(uid).map(|feature| &feature.name));
    value["status"] = json!(status.map_or("rolled_back", FeatureStatus::as_str));
    if let Some(FeatureStatus::Failed(error)) = status {
        value["error"] = json!(error.text());
    }
    Ok(value)
}

/// The propeller's definition with its parameters by name, as
/// `edit_feature` takes it.
fn definition<K: Kernel>(doc: &Document<K>, uid: FeatureUid) -> Result<Value, ApiError> {
    let feature = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("no feature {uid}")))?;
    // A Fan's blades have the same stations (mitcad#8138).
    if !matches!(feature.def, FeatureDef::Propeller(_) | FeatureDef::Fan(_)) {
        return Err(ApiError(format!("{} is not a Propeller", feature.name)));
    }
    let params = doc.parameters();
    let def = feature
        .def
        .map_params(&mut |_, id| Ok::<_, ApiError>(ValueInput::Name(params.name(*id))))?;
    serde_json::to_value(def).map_err(|e| ApiError(e.to_string()))
}

/// The definition's stations.
fn stations(def: &mut Value) -> Result<&mut Vec<Value>, ApiError> {
    def.get_mut("stations")
        .and_then(Value::as_array_mut)
        .ok_or_else(|| ApiError("the propeller has no stations".to_owned()))
}

/// Where the station `id` is among them.
fn place_of(stations: &[Value], id: &str) -> Result<usize, ApiError> {
    stations
        .iter()
        .position(|station| station["id"] == id)
        .ok_or_else(|| {
            ApiError(words_with_detail(
                "the propeller has no such station".to_owned(),
                format!("no station {id}"),
            ))
        })
}

/// Edits the feature to `def`, one undo step.
fn edited<K: Kernel>(
    doc: &mut Document<K>,
    uid: FeatureUid,
    def: Value,
) -> Result<Value, ApiError> {
    let def: FeatureDef<ValueInput> =
        serde_json::from_value(def).map_err(|e| ApiError(e.to_string()))?;
    let (created, _) = doc.edit_feature_naming(uid, &def, false, None)?;
    let mut reply = json!({"parameters": names(&created)});
    let warnings = doc.warnings(uid);
    if !warnings.is_empty() {
        reply["warnings"] = json!(warnings);
    }
    Ok(reply)
}

/// What a length or a ratio of a station comes to, mm or a fraction.
fn evaluated<K: Kernel>(doc: &Document<K>, value: &Value, kind: &str) -> Result<f64, ApiError> {
    if let Some(number) = value.as_f64() {
        return Ok(number);
    }
    let text = value
        .as_str()
        .ok_or_else(|| ApiError("a station's radius is a number or an expression".to_owned()))?;
    let expression = split_named(text).map_or(text, |(_, rest)| rest);
    let answer = doc
        .query(&json!({"query": "evaluate", "expression": expression, "kind": kind}).to_string())?;
    serde_json::from_str::<Value>(&answer)
        .ok()
        .and_then(|answer| answer["value"].as_f64())
        .ok_or_else(|| ApiError("a station's radius has no value".to_owned()))
}

/// The distance of a station from the shaft's axis, mm.
fn radius_of<K: Kernel>(
    doc: &Document<K>,
    station: &Map<String, Value>,
    outer: f64,
) -> Result<Option<f64>, ApiError> {
    Ok(match (station.get("radius"), station.get("radius_ratio")) {
        (Some(radius), None) => Some(evaluated(doc, radius, "length")?),
        (None, Some(ratio)) => Some(outer * evaluated(doc, ratio, "ratio")?),
        (None, None) => None,
        (Some(_), Some(_)) => {
            return Err(ApiError(
                "a station takes a radius or a share of the outer radius: one of the two, not both"
                    .to_owned(),
            ));
        }
    })
}

/// A copy of a station's fields that names no parameter of it: each value
/// with the expression its parameter has.
fn copied<K: Kernel>(doc: &Document<K>, value: &Value) -> Value {
    match value {
        Value::String(name) => {
            let params = doc.parameters();
            match params.find(name).and_then(|id| params.get(id)) {
                Some(parameter) => json!(parameter.expression()),
                None => value.clone(),
            }
        }
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(key, field)| {
                    let plain = matches!(key.as_str(), "type" | "id" | "name");
                    let field = if plain {
                        field.clone()
                    } else {
                        copied(doc, field)
                    };
                    (key.clone(), field)
                })
                .collect(),
        ),
        _ => value.clone(),
    }
}

/// What [`as_the_blade`] finds.
struct Taken {
    section: Value,
    angle: String,
    /// `sweep` and `lean`, each where it is not 0.
    shift: Vec<(&'static str, String)>,
}

/// The section, the angle and the place the blade has at `radius`, as a station there
/// that changes nothing of its chord: of the kind and the profile of the
/// station nearest to it.
fn as_the_blade<K: Kernel>(
    doc: &Document<K>,
    uid: FeatureUid,
    stations: &[Value],
    radius: f64,
) -> Result<Taken, ApiError> {
    let here = doc.propeller_section(uid, radius)?;
    let report = doc.propeller_report(uid, &[])?;
    let nearest = report
        .stations
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| {
            let far = |s: f64| (s - radius).abs();
            far(a.section.radius).total_cmp(&far(b.section.radius))
        })
        .map_or(0, |(i, _)| i);
    let length = |value: f64| value_to_expression(value, Unit::MM);
    let mut section = copied(doc, &stations[nearest]["section"]);
    match section["type"].as_str() {
        Some("circle") => section["diameter"] = json!(length(here.chord)),
        Some("ellipse") => {
            section["chord"] = json!(length(here.chord));
            section["thickness"] = json!(length(here.thickness));
        }
        _ => section["chord"] = json!(length(here.chord)),
    }
    let angle = value_to_expression(here.blade_angle_deg.to_radians(), Unit::DEG);
    // Of a straight blade neither, so that the station has no more values
    // than the others.
    let shift = [("sweep", here.sweep), ("lean", here.lean)]
        .into_iter()
        .filter(|(_, value)| *value != 0.0)
        .map(|(key, value)| (key, length(value)))
        .collect();
    Ok(Taken {
        section,
        angle,
        shift,
    })
}

/// The `add_propeller_station` command.
pub(super) fn add_station<K: Kernel>(
    doc: &mut Document<K>,
    command: AddStation,
) -> Result<Value, ApiError> {
    let AddStation {
        uid,
        mut station,
        like,
    } = command;
    let mut def = definition(doc, uid)?;
    let pitched = def.get("pitch").is_some();
    let now = doc.propeller_report(uid, &[]);
    let list = stations(&mut def)?;
    // The outer radius by the diameter's parameter, also of a propeller
    // that makes no blade as it is.
    let outer = {
        let of = definition(doc, uid)?;
        0.5 * evaluated(doc, &of["diameter"], "length")?
    };
    let radius = radius_of(doc, &station, outer)?.ok_or_else(|| {
        ApiError("a station needs a radius or a share of the outer radius".to_owned())
    })?;
    if let Some(like) = &like {
        let source = copied(doc, &list[place_of(list, like)?]);
        for (key, value) in source.as_object().into_iter().flatten() {
            let own = matches!(key.as_str(), "id" | "name" | "radius" | "radius_ratio");
            if !own && !station.contains_key(key) {
                station.insert(key.clone(), value.clone());
            }
        }
    }
    let round = |station: &Map<String, Value>| {
        station
            .get("section")
            .is_some_and(|section| section["type"] == "circle")
    };
    let no_section = !station.contains_key("section");
    let no_angle =
        !pitched && !station.contains_key("blade_angle") && (no_section || !round(&station));
    if no_section || no_angle {
        // A propeller that makes no blade has no section to take.
        now?;
        let taken = as_the_blade(doc, uid, list, radius)?;
        if no_section {
            station.insert("section".to_owned(), taken.section);
            for (key, value) in taken.shift {
                station.entry(key).or_insert(json!(value));
            }
        }
        if no_angle && !round(&station) {
            station.insert("blade_angle".to_owned(), json!(taken.angle));
        }
    }
    let id = match station.get("id") {
        Some(id) => id.as_str().unwrap_or_default().to_owned(),
        None => mitcad_model::features::propeller::next_station_id(
            list.iter().filter_map(|station| station["id"].as_str()),
        ),
    };
    station.insert("id".to_owned(), json!(id));
    // In its place from the hub outward.
    let mut at = list.len();
    for (i, other) in list.iter().enumerate() {
        let there = other
            .as_object()
            .map(|other| radius_of(doc, other, outer))
            .transpose()?
            .flatten();
        if there.is_some_and(|there| there > radius) {
            at = i;
            break;
        }
    }
    list.insert(at, Value::Object(station));
    let mut reply = edited(doc, uid, def)?;
    reply["station"] = json!(id);
    reply["index"] = json!(at);
    Ok(reply)
}

/// The `edit_propeller_station` command.
pub(super) fn edit_station<K: Kernel>(
    doc: &mut Document<K>,
    command: EditStation,
) -> Result<Value, ApiError> {
    let EditStation {
        uid,
        station,
        changes,
    } = command;
    if changes.contains_key("id") {
        return Err(ApiError(
            "a station keeps its id: give it a name to call it something else".to_owned(),
        ));
    }
    let mut def = definition(doc, uid)?;
    let list = stations(&mut def)?;
    let at = place_of(list, &station)?;
    let Some(fields) = list[at].as_object_mut() else {
        return Err(ApiError("the propeller has no such station".to_owned()));
    };
    // One of the two places the other's value.
    if changes.get("radius").is_some_and(|v| !v.is_null()) {
        fields.remove("radius_ratio");
    }
    if changes.get("radius_ratio").is_some_and(|v| !v.is_null()) {
        fields.remove("radius");
    }
    for (key, value) in changes {
        if value.is_null() {
            fields.remove(&key);
            continue;
        }
        // The section's own fields that change, but for another kind.
        if key == "section"
            && let (Value::Object(new), Some(Value::Object(old))) = (&value, fields.get_mut(&key))
            && new.get("type").is_none_or(|kind| *kind == old["type"])
        {
            for (key, value) in new {
                if value.is_null() {
                    old.remove(key);
                } else {
                    old.insert(key.clone(), value.clone());
                }
            }
            continue;
        }
        fields.insert(key, value);
    }
    edited(doc, uid, def)
}

/// The `remove_propeller_stations` command.
pub(super) fn remove_stations<K: Kernel>(
    doc: &mut Document<K>,
    command: &RemoveStations,
) -> Result<Value, ApiError> {
    if command.stations.is_empty() {
        return Err(ApiError("name the stations to remove".to_owned()));
    }
    let mut def = definition(doc, command.uid)?;
    let list = stations(&mut def)?;
    for id in &command.stations {
        let at = place_of(list, id)?;
        list.remove(at);
    }
    edited(doc, command.uid, def)
}
