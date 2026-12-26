// SPDX-License-Identifier: MIT
//! `sketch.project_sketch_again` (mitcad#4678, GitHub mitcad/Mitcad#1615):
//! the result of Project Sketch Again
//! ([`mitcad_model::Document::project_sketch_again`]) as the command gives
//! it. `sketch_again` lists, by the projected sketch's curves (or the
//! replacement's), what was added, updated, left unchanged and taken out
//! (`missing`, with the curves a replacement could not be mapped to for sure
//! as `unsure`); `notes` say the counts in words, and `warnings` what the
//! user is to check before keeping it: the constraints and dimensions that
//! stay on old geometry, the curves kept as references for what still uses
//! them, and the curves no replacement curve could be mapped to.

use serde_json::{Value, json};

use mitcad_model::notice::FeatureError;
use mitcad_model::sketch::Ref;
use mitcad_model::sketch::again::ProjectedAgain;

/// The ids of entities, joined for an agent's text.
fn joined(refs: &[Ref]) -> String {
    refs.iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join(", ")
}

/// What Project Again did with one projection, as `sketch.project_again`
/// lists it: the entities carried over, those kept with what holds them, and
/// the constraints and dimensions left on old geometry.
fn again_json(source: &Ref, one: &ProjectedAgain) -> Value {
    let carried: Vec<Value> = one
        .carried
        .iter()
        .map(|(from, to)| json!({"from": from.to_string(), "to": to.to_string()}))
        .collect();
    let kept: Vec<Value> = one
        .kept
        .iter()
        .map(|(entity, by)| {
            let mut by = by.clone();
            by.sort();
            by.dedup();
            json!({"entity": entity.to_string(), "held_by": by})
        })
        .collect();
    let left: Vec<String> = one.left.iter().map(ToString::to_string).collect();
    json!({"source": source.to_string(), "carried": carried, "kept": kept, "left": left})
}

/// Writes Project Sketch Again's result into a sketch command's `value`:
/// `sketch_again`, and its `notes` and `warnings` (added to those there).
pub(super) fn describe(done: &mitcad_model_commands::SketchAgain, value: &mut Value) {
    let added: Vec<Value> = done
        .added
        .iter()
        .map(|(source, made)| {
            let made: Vec<String> = made.iter().map(ToString::to_string).collect();
            json!({"source": source.to_string(), "entities": made})
        })
        .collect();
    let updated: Vec<Value> = done
        .updated
        .iter()
        .map(|(source, one)| again_json(source, one))
        .collect();
    let missing: Vec<Value> = done
        .missing
        .iter()
        .map(|(source, one)| again_json(source, one))
        .collect();
    let names = |refs: &[Ref]| -> Vec<String> { refs.iter().map(ToString::to_string).collect() };
    let mut summary = json!({
        "added": added,
        "updated": updated,
        "unchanged": names(&done.unchanged),
        "missing": missing,
        "unsure": names(&done.unsure),
    });
    if let Some(source) = done.source {
        summary["source"] = json!(source.to_string());
    }
    value["sketch_again"] = summary;
    // The counts in words, as information (each after a colon:
    // docs/translations.md "The model's messages").
    let mut notes: Vec<String> = Vec::new();
    let (added, updated) = (done.added.len(), done.updated.len());
    let (unchanged, missing) = (done.unchanged.len(), done.missing.len());
    if added > 0 {
        notes.push(format!("curves of the projected sketch added: {added}"));
    }
    if updated > 0 {
        notes.push(format!("curves of the projected sketch updated: {updated}"));
    }
    if unchanged > 0 {
        notes.push(format!(
            "curves of the projected sketch unchanged: {unchanged}"
        ));
    }
    if missing > 0 {
        notes.push(format!(
            "curves of the projected sketch taken out: {missing}"
        ));
    }
    // What to check before keeping it.
    let mut warnings: Vec<String> = Vec::new();
    if !done.unsure.is_empty() {
        warnings.push(
            FeatureError::new(
                "some curves of the projected sketch match no curve of the new sketch for sure: \
                 they are taken out; project them on their own where they are needed",
            )
            .with_detail(format!(
                "no curve of the replacement maps for sure to {}",
                joined(&done.unsure)
            ))
            .text(),
        );
    }
    for (source, one) in done.updated.iter().chain(&done.missing) {
        if !one.kept.is_empty() {
            let kept: Vec<Ref> = one.kept.iter().map(|(r, _)| *r).collect();
            let mut by: Vec<String> = one.kept.iter().flat_map(|(_, h)| h.clone()).collect();
            by.sort();
            by.dedup();
            let count = kept.len();
            warnings.push(
                FeatureError::new(format!(
                    "curves kept as construction references, as constraints, dimensions or \
                     curves still use them: {count}"
                ))
                .with_detail(format!(
                    "the projection of {source}: {} kept as construction references, held by {}",
                    joined(&kept),
                    by.join(", ")
                ))
                .text(),
            );
        }
        if !one.left.is_empty() {
            let left: Vec<String> = one.left.iter().map(ToString::to_string).collect();
            warnings.push(
                FeatureError::new("constraints or dimensions stay on the old geometry: check them")
                    .with_detail(format!(
                        "the projection of {source}: {} stay on the old geometry",
                        left.join(", ")
                    ))
                    .text(),
            );
        }
    }
    for (key, texts) in [("notes", notes), ("warnings", warnings)] {
        let mut list: Vec<Value> = value[key].as_array().cloned().unwrap_or_default();
        list.extend(texts.into_iter().map(Value::String));
        value[key] = Value::Array(list);
    }
}
