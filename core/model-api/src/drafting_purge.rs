// SPDX-License-Identifier: MIT
//! Purge, Audit and Overkill of 2D drafting as JSON (mitcad#4757;
//! `reference/drafting.md` "2D drafting: purge, audit and overkill"): the commands
//! `drafting_purge`, `drafting_audit` and `drafting_overkill`, each one
//! undo step when it changed the drawing, and the query
//! `drafting_purgeable`. The command line's Purge, Audit and Overkill do
//! the same by steps.
//!
//! Purge and Audit look at every entity of the drawing: they are
//! whole-drawing commands, as saving is. Overkill compares only the
//! entities given (all of a space when none are).

use std::collections::BTreeSet;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::audit;
use mitcad_model::drafting::constraint;
use mitcad_model::drafting::overkill::{self, Ignore, OverkillOptions};
use mitcad_model::drafting::purge::{self, PurgeKind, PurgeOptions, Purged};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::Drawing;

/// The `drafting_purgeable` query: what a purge would remove.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingPurgeableQuery {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingPurgeCommand {
        "drafting_purge" => Purge {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// What to purge (`layers`, `linetypes`, `text_styles`,
            /// `dim_styles`, `blocks`, `mline_styles`, `mleader_styles`,
            /// `table_styles`, `groups`, `zero_length`, `empty_texts`);
            /// every named kind when left out.
            #[serde(default)]
            kinds: Option<Vec<PurgeKind>>,
            /// The names to purge, `*` and `?` wildcards in any case;
            /// every name when left out.
            #[serde(default)]
            names: Vec<String>,
        },
        "drafting_audit" => Audit {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// Whether to fix what is found; false only reports.
            #[serde(default = "yes")]
            fix: bool,
        },
        "drafting_overkill" => Overkill {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): its paper space; else the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The entities to compare; every entity of the space when
            /// left out.
            #[serde(default)]
            handles: Option<Vec<Handle>>,
            /// How far numbers may be apart and agree, in the space's
            /// unit; 0.000001 when left out.
            #[serde(default)]
            tolerance: Option<f64>,
            /// Properties left out of the comparison (`color`, `layer`,
            /// `linetype`, `linetype_scale`, `lineweight`,
            /// `transparency`, `plot_style`).
            #[serde(default)]
            ignore: Vec<Ignore>,
            /// Whether partly overlapping lines and arcs are combined.
            #[serde(default = "yes")]
            overlaps: bool,
            /// Whether lines and arcs meeting end to end are combined.
            #[serde(default)]
            end_to_end: bool,
        },
    }
}

fn yes() -> bool {
    true
}

/// The layers a drawing's sheets freeze in their model space views:
/// used outside the drafting data, kept by Purge.
pub(crate) fn used_outside(drawing: &Drawing) -> BTreeSet<Handle> {
    drawing
        .sheets
        .iter()
        .flat_map(|sheet| sheet.views.iter())
        .filter_map(|v| v.subject.as_ref()?.model_space())
        .flat_map(|(_, _, frozen)| frozen.iter().copied())
        .collect()
}

/// What Purge removed, as JSON: a count and the entries by kind.
fn purged_json(purged: &Purged) -> Value {
    let mut by_kind = serde_json::Map::new();
    for (kind, entries) in &purged.removed {
        by_kind.insert(kind.id().to_owned(), json!(entries));
    }
    json!({"count": purged.total(), "removed": by_kind})
}

/// Runs `drafting_purgeable`: what a purge of every kind would remove.
pub(crate) fn purgeable<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingPurgeableQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let purged = match drawing.drafting.get() {
        Some(drafting) => purge::purgeable(drafting, &used_outside(drawing)),
        None => Purged::default(),
    };
    let mut out = purged_json(&purged);
    out["drawing"] = json!(drawing.uid);
    Ok(out)
}

/// Runs the commands.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingPurgeCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingPurgeCommand::Purge {
            drawing,
            kinds,
            names,
        } => {
            let options = PurgeOptions {
                kinds: match kinds {
                    Some(kinds) if kinds.is_empty() => {
                        return Err(ApiError("drafting_purge needs a kind to purge".to_owned()));
                    }
                    Some(kinds) => kinds.into_iter().collect(),
                    None => PurgeKind::NAMED.into_iter().collect(),
                },
                names: names.into_iter().filter(|n| n.trim() != "*").collect(),
            };
            run_purge(doc, &drawing, &options)
        }
        DraftingPurgeCommand::Audit { drawing, fix } => run_audit(doc, &drawing, fix),
        DraftingPurgeCommand::Overkill {
            drawing,
            sheet,
            handles,
            tolerance,
            ignore,
            overlaps,
            end_to_end,
        } => {
            let options = OverkillOptions {
                tolerance: tolerance.unwrap_or(overkill::DEFAULT_TOLERANCE),
                ignore: ignore.into_iter().collect(),
                overlaps,
                end_to_end,
            };
            run_overkill(doc, &drawing, sheet, handles, &options)
        }
    }
}

fn run_purge<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    options: &PurgeOptions,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    if old.drafting.get().is_none() {
        return Ok(json!({"drawing": uid, "count": 0, "removed": {}}));
    }
    let label = format!("Purge {}", old.name);
    let outside = used_outside(old);
    let mut changed = old.clone();
    let drafting = changed.drafting_mut().map_err(ApiError)?;
    // Not while an external reference is edited in place (mitcad#5215).
    if drafting.block_edit().is_some_and(|e| e.xref.is_some()) {
        return Err(ApiError(
            mitcad_model::drafting::xref::edit::CLOSE_FIRST.to_owned(),
        ));
    }
    let before = drafting.clone();
    let purged = purge::purge(drafting, options, &outside);
    // The constraints on what went go with it.
    constraint::keep(&before, drafting);
    let mut out = purged_json(&purged);
    out["drawing"] = json!(uid);
    if purged.total() > 0 {
        doc.set_drawing(uid, label, changed)?;
    }
    Ok(out)
}

fn run_audit<K: Kernel>(doc: &mut Document<K>, text: &str, fix: bool) -> Result<Value, ApiError> {
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let Some(drafting) = old.drafting.get() else {
        return Ok(json!({"drawing": uid, "count": 0, "fixed": false, "found": {}}));
    };
    if !fix {
        return Ok(audit_json(uid, &audit::check(drafting)));
    }
    let label = format!("Audit {}", old.name);
    let mut changed = old.clone();
    // What Audit makes again (layer 0, a style) takes handles past the
    // sheets' numbers.
    let drafting = changed.drafting_for_commands().map_err(ApiError)?;
    let before = drafting.clone();
    let audited = audit::audit(drafting, true);
    let drawn = *drafting != before;
    if drawn {
        doc.set_drawing(uid, label, changed)?;
    }
    Ok(audit_json(uid, &audited))
}

/// What Audit found, as JSON: per defect its count, its name in words and
/// the handles of what has it (at most 100 each).
pub(crate) fn audit_json(uid: impl serde::Serialize, audited: &audit::Audited) -> Value {
    let mut found = serde_json::Map::new();
    for defect in audit::Defect::ALL {
        let Some(handles) = audited.found.get(&defect) else {
            continue;
        };
        let listed: Vec<String> = handles
            .iter()
            .filter(|h| !h.is_none())
            .take(100)
            .map(Handle::to_string)
            .collect();
        let left = handles.iter().filter(|h| audited.left.contains(*h)).count();
        found.insert(
            defect.id().to_owned(),
            json!({
                "count": audited.count(defect),
                "name": defect.name(),
                "handles": listed,
                "left": left,
            }),
        );
    }
    json!({
        "drawing": uid,
        "count": audited.total(),
        "fixed": audited.fixed,
        "found": found,
        "message": audited.note(),
    })
}

fn run_overkill<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    sheet: Option<usize>,
    handles: Option<Vec<Handle>>,
    options: &OverkillOptions,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let space = match sheet.and_then(|si| old.sheets.get(si)) {
        Some(s) => format!("the paper space of {}", s.name),
        None => "the model space".to_owned(),
    };
    let Some(store) = old.space(sheet) else {
        return Ok(json!({"drawing": uid, "duplicates": [], "combined": [], "changed": []}));
    };
    let handles = match handles {
        Some(handles) => {
            if let Some(missing) = handles.iter().find(|h| !store.contains(**h)) {
                return Err(ApiError(format!("{space} has no entity {missing}")));
            }
            handles
        }
        None => store.handles(),
    };
    let label = format!("Overkill in {space} of {}", old.name);
    let id = old.space_id(sheet).map_err(ApiError)?;
    let mut changed = old.clone();
    let drafting = changed.drafting_mut().map_err(ApiError)?;
    let before = drafting.clone();
    let done = overkill::overkill(drafting, &id, &handles, options).map_err(ApiError)?;
    constraint::keep(&before, drafting);
    if done.erased() > 0 || !done.changed.is_empty() {
        doc.set_drawing(uid, label, changed)?;
    }
    let list = |hs: &[Handle]| hs.iter().map(Handle::to_string).collect::<Vec<_>>();
    Ok(json!({
        "drawing": uid,
        "duplicates": list(&done.duplicates),
        "combined": list(&done.combined),
        "changed": list(&done.changed),
        "message": done.note(),
    }))
}
