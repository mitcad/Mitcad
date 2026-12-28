// SPDX-License-Identifier: MIT
//! Sheet rules kept in libraries (mitcad#6984; `reference/sheet-metal.md`,
//! "The Sheet Rules Library"): the `sheet_rules_library.` commands, the
//! `sheet_rules_library` and `sheet_rules_library_import` queries, and
//! `library_rules`, by which a sheet feature's `rules` or a `sheet_rules`
//! definition chooses library rules.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::sheet_rules_library::{
    PlaceRules, RulesChoice, RulesFolders, RulesImport, RulesItem, RulesPlace, StoredRules,
};
use mitcad_model::thread_library::ClashChoice;
use mitcad_model::{Document, RulesFields, RulesWrite, export_sheet_rules};

fn folders(project: Option<&str>) -> RulesFolders {
    RulesFolders::of(project.map(Path::new))
}

fn place(text: &str) -> Result<RulesPlace, ApiError> {
    RulesPlace::parse(text).map_err(ApiError)
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(super) enum SheetRulesLibraryCommand {
        "sheet_rules_library.new" => New {
            /// `user` or `project`.
            library: String,
            rules: Box<RulesFields>,
            /// The project's folder, for This project.
            #[serde(default)]
            project: Option<String>,
        },
        "sheet_rules_library.edit" => Edit {
            library: String,
            id: String,
            /// The fields changed.
            rules: Box<RulesFields>,
            /// The rules' `stamp` as the `sheet_rules_library` query gave
            /// it: refused when the file changed since.
            #[serde(default)]
            stamp: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "sheet_rules_library.delete" => Delete {
            library: String,
            id: String,
            #[serde(default)]
            stamp: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "sheet_rules_library.duplicate" => Duplicate {
            /// `built_in`, `user` or `project`.
            library: String,
            id: String,
            /// The place the copy goes to; the same one when left out.
            #[serde(default)]
            to: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "sheet_rules_library.save" => Save {
            /// The design's sheet rules.
            feature: FeatureUid,
            library: String,
            /// Their name (the feature's when left out), category and
            /// material.
            #[serde(default)]
            rules: Option<Box<RulesFields>>,
            #[serde(default)]
            project: Option<String>,
        },
        "sheet_rules_library.import" => Import {
            library: String,
            /// The file read.
            path: String,
            /// For rules the place has with other values.
            #[serde(default)]
            clashes: Option<ClashChoice>,
            #[serde(default)]
            project: Option<String>,
        },
        "sheet_rules_library.export" => Export {
            library: String,
            /// The rules written; all of the place when left out.
            #[serde(default)]
            ids: Option<Vec<String>>,
            /// The file written.
            path: String,
            #[serde(default)]
            project: Option<String>,
        },
        "sheet_rules_library.update" => Update {
            /// The design's rules updated; all offered when left out.
            #[serde(default)]
            features: Option<Vec<FeatureUid>>,
            #[serde(default)]
            project: Option<String>,
        },
        "sheet_rules_library.keep" => Keep {
            #[serde(default)]
            features: Option<Vec<FeatureUid>>,
            #[serde(default)]
            project: Option<String>,
        },
        "sheet_rules_library.detach" => Detach {
            feature: FeatureUid,
        },
    }
}

fn written(write: &RulesWrite) -> Value {
    json!({
        "library": write.place.id(),
        "id": write.id,
        "version": write.version,
        "name": write.name,
        "file": write.file.to_string_lossy(),
    })
}

fn import_plan(plan: &RulesImport) -> Value {
    json!({
        "added": plan.added,
        "replaced": plan.replaced,
        "matched": plan.matched,
        "kept": plan.kept,
        "clashes": plan.clashes,
        "files": plan.writes.iter().map(|(p, _)| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
    })
}

fn uids(features: &[FeatureUid]) -> Value {
    json!({"features": features.iter().map(ToString::to_string).collect::<Vec<_>>()})
}

/// Runs a `sheet_rules_library.` command.
pub(super) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: SheetRulesLibraryCommand,
) -> Result<Value, ApiError> {
    use SheetRulesLibraryCommand as C;
    Ok(match command {
        C::New {
            library,
            rules,
            project,
        } => written(&doc.new_library_rules(
            &folders(project.as_deref()),
            place(&library)?,
            &rules,
        )?),
        C::Edit {
            library,
            id,
            rules,
            stamp,
            project,
        } => written(&doc.edit_library_rules(
            &folders(project.as_deref()),
            place(&library)?,
            &id,
            &rules,
            stamp.as_deref(),
        )?),
        C::Delete {
            library,
            id,
            stamp,
            project,
        } => written(&doc.delete_library_rules(
            &folders(project.as_deref()),
            place(&library)?,
            &id,
            stamp.as_deref(),
        )?),
        C::Duplicate {
            library,
            id,
            to,
            project,
        } => {
            let from = place(&library)?;
            let to = to.as_deref().map_or(Ok(from), place)?;
            written(&doc.duplicate_library_rules(&folders(project.as_deref()), from, &id, to)?)
        }
        C::Save {
            feature,
            library,
            rules,
            project,
        } => written(&doc.save_sheet_rules(
            &folders(project.as_deref()),
            place(&library)?,
            feature,
            &rules.map(|r| *r).unwrap_or_default(),
        )?),
        C::Import {
            library,
            path,
            clashes,
            project,
        } => import_plan(&doc.import_sheet_rules(
            &folders(project.as_deref()),
            place(&library)?,
            Path::new(&path),
            clashes,
        )?),
        C::Export {
            library,
            ids,
            path,
            project,
        } => {
            let count = export_sheet_rules(
                &folders(project.as_deref()),
                place(&library)?,
                ids.as_deref(),
                Path::new(&path),
            )?;
            json!({"path": path, "count": count})
        }
        C::Update { features, project } => {
            let library = doc.sheet_rules_library(&folders(project.as_deref()));
            uids(&doc.update_sheet_rules(&library, features.as_deref())?)
        }
        C::Keep { features, project } => {
            let library = doc.sheet_rules_library(&folders(project.as_deref()));
            uids(&doc.keep_sheet_rules(&library, features.as_deref())?)
        }
        C::Detach { feature } => {
            doc.detach_sheet_rules(feature)?;
            uids(&[feature])
        }
    })
}

/// The `sheet_rules_library` query.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SheetRulesLibraryQuery {
    #[serde(default)]
    project: Option<String>,
    /// The body whose material's rules are marked `for_material`; without
    /// it the material of new bodies of the active component.
    #[serde(default)]
    body: Option<BodyUid>,
}

fn item_json(item: &RulesItem) -> Value {
    json!({
        "id": item.id,
        "version": item.version,
        "name": item.name,
        "category": item.category,
        "material": item.material,
        "rules": item.rules,
    })
}

/// The `sheet_rules_library` query (the Sheet Rules Library window, the
/// Rules pickers): each place with its folder and its rules, the files that
/// did not load, and the design's own rules with their origin and the
/// newer version offered.
pub(super) fn library_json<K: Kernel>(doc: &Document<K>, query: &SheetRulesLibraryQuery) -> Value {
    let library = doc.sheet_rules_library(&folders(query.project.as_deref()));
    let material = doc.sheet_rules_material(doc.active_component(), query.body);
    // A copy of a library's material is that material.
    let is_for = |item: &RulesItem| {
        material.is_some_and(|m| {
            item.is_for(&m.id, &m.name) || m.origin.as_ref().is_some_and(|o| item.is_for(&o.id, ""))
        })
    };
    let rules = |stored: &StoredRules, place: &PlaceRules| {
        let mut out = item_json(&stored.item);
        out["library"] = json!(place.place.id());
        out["read_only"] = json!(place.place == RulesPlace::BuiltIn);
        out["for_material"] = json!(is_for(&stored.item));
        if place.place != RulesPlace::BuiltIn {
            out["file"] = json!(stored.file.to_string_lossy());
            out["stamp"] = json!(stored.stamp);
        }
        out
    };
    let places: Vec<Value> = library
        .places
        .iter()
        .map(|place| {
            json!({
                "library": place.place.id(),
                "title": place.place.title(),
                "folder": place.folder.as_ref().map(|f| f.to_string_lossy().into_owned()),
                "rules": place.rules.iter().map(|r| rules(r, place)).collect::<Vec<_>>(),
            })
        })
        .collect();
    let problems: Vec<Value> = library
        .places
        .iter()
        .flat_map(|place| {
            place.problems.iter().map(|p| {
                json!({
                    "library": place.place.id(),
                    "file": p.file.to_string_lossy(),
                    "message": p.message,
                    "text": p.text(),
                })
            })
        })
        .collect();
    let updates = doc.sheet_rules_updates(&library);
    let design: Vec<Value> = doc
        .design_sheet_rules()
        .iter()
        .map(|own| {
            let mut out = json!({
                "feature": own.uid.to_string(),
                "name": own.name,
                "origin": own.origin,
                "rules": own.rules,
            });
            if let Some(update) = updates.iter().find(|u| u.uid == own.uid) {
                out["update"] = item_json(&update.item);
                out["update"]["library"] = json!(update.place.id());
            }
            out
        })
        .collect();
    json!({
        "places": places,
        "problems": problems,
        "design": design,
        "material": material.map(|m| json!({"id": m.id, "name": m.name})),
    })
}

/// The `sheet_rules_library_import` query: what Import… would do.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SheetRulesImportQuery {
    library: String,
    path: String,
    #[serde(default)]
    clashes: Option<ClashChoice>,
    #[serde(default)]
    project: Option<String>,
}

/// The `sheet_rules_library_import` query: the import planned, nothing
/// written; a file that cannot be imported is refused with why. Without a
/// choice the clashing rules are listed, not refused.
pub(super) fn import_json<K: Kernel>(
    doc: &Document<K>,
    query: &SheetRulesImportQuery,
) -> Result<Value, ApiError> {
    let plan = doc.plan_rules_import(
        &folders(query.project.as_deref()),
        place(&query.library)?,
        Path::new(&query.path),
        Some(query.clashes.unwrap_or(ClashChoice::KeepExisting)),
    )?;
    let mut out = import_plan(&plan);
    if query.clashes.is_none() {
        out["kept"] = json!([]);
    }
    Ok(out)
}

/// Turns `library_rules` (`{"library", "id"}` and the `project`) of a
/// `sheet_rules` definition, or of the `rules` a sheet feature is added
/// with, into those rules' values and origin (mitcad#6984).
pub(super) fn choose_in_definition<K: Kernel>(
    doc: &Document<K>,
    value: &mut Value,
) -> Result<(), ApiError> {
    let Some(def) = value.get_mut("def") else {
        return Ok(());
    };
    let own = def.get("type").and_then(Value::as_str) == Some("sheet_rules");
    let rules = if own {
        Some(&mut *def)
    } else {
        def.get_mut("rules")
    };
    let Some(object) = rules.and_then(Value::as_object_mut) else {
        return Ok(());
    };
    let Some(mut choice) = object.remove("library_rules") else {
        return Ok(());
    };
    if let Some(other) = object.keys().find(|k| *k != "type") {
        return Err(ApiError(format!(
            "library sheet rules give every value: leave out `{other}`"
        )));
    }
    let project = choice
        .as_object_mut()
        .and_then(|c| c.remove("project"))
        .and_then(|p| p.as_str().map(PathBuf::from));
    let choice: RulesChoice = serde_json::from_value(choice).map_err(|e| {
        ApiError(format!(
            "library sheet rules are named by their `library` and `id`: {e}"
        ))
    })?;
    let chosen = doc.library_sheet_rules(&RulesFolders::of(project.as_deref()), &choice)?;
    let mut fields = serde_json::to_value(chosen).map_err(|e| ApiError(e.to_string()))?;
    fields["origin"]["chosen"] = json!(true);
    if let Value::Object(fields) = fields {
        object.extend(fields);
    }
    Ok(())
}
