// SPDX-License-Identifier: MIT
//! Thread libraries of one's own (mitcad#4520; `reference/holes-machine-elements.md`, "Thread
//! libraries"): the `thread_library.` commands of the Thread Library
//! window, the `thread_library` and `thread_library_import` queries, the
//! library sizes of `thread_sizes`, and a thread's or a tapped hole's
//! `custom.library_size`, which a command's definition chooses a library
//! size by.

use std::path::{Path, PathBuf};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::features::thread_table::{ThreadBasis, ThreadStandard};
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::thread_library::{
    ClashChoice, ImportPlan, LibrarySize, Major, OfferedSize, Pitch, SizeChoice, SizeContent,
    ThreadFolders, ThreadLibrary, ThreadPlace, stored_values,
};
use mitcad_model::{Document, DuplicateSource, SizeFields, ThreadLibraryWrite, export_thread_list};

fn folders(project: Option<&str>) -> ThreadFolders {
    ThreadFolders::of(project.map(Path::new))
}

fn place(text: &str) -> Result<ThreadPlace, ApiError> {
    ThreadPlace::parse(text).map_err(ApiError)
}

/// What Duplicate starts from: a library size, or a built-in one by its
/// standard and designation.
#[derive(Debug, Deserialize)]
#[serde(untagged)]
pub(super) enum DuplicateFrom {
    Library {
        library: String,
        id: String,
    },
    BuiltIn {
        standard: ThreadStandard,
        designation: String,
    },
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(super) enum ThreadLibraryCommand {
        "thread_library.new_list" => NewList {
            /// `user` or `project`.
            library: String,
            name: String,
            /// The project's folder, for This project.
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.rename_list" => RenameList {
            library: String,
            list: String,
            name: String,
            /// The list's `stamp` as the `thread_library` query gave it:
            /// refused when the file changed since.
            #[serde(default)]
            stamp: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.delete_list" => DeleteList {
            library: String,
            list: String,
            #[serde(default)]
            stamp: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.new_size" => NewSize {
            library: String,
            /// The list (made when the place has none of that name).
            list: String,
            size: SizeFields,
            #[serde(default)]
            stamp: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.edit_size" => EditSize {
            library: String,
            id: String,
            size: SizeFields,
            #[serde(default)]
            stamp: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.delete_size" => DeleteSize {
            library: String,
            id: String,
            #[serde(default)]
            stamp: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.duplicate_size" => DuplicateSize {
            from: DuplicateFrom,
            library: String,
            list: String,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.copy_size" => CopySize {
            library: String,
            id: String,
            /// The other place.
            to: String,
            list: String,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.save_size" => SaveSize {
            /// A custom thread or a custom tapped hole of the design;
            /// else the size's evaluated values given.
            #[serde(default)]
            feature: Option<FeatureUid>,
            #[serde(default)]
            basis: Option<ThreadBasis>,
            /// The major diameter in mm.
            #[serde(default)]
            major: Option<f64>,
            /// The pitch in mm.
            #[serde(default)]
            pitch: Option<f64>,
            library: String,
            list: String,
            /// The size's designation, when the feature has none.
            #[serde(default)]
            designation: Option<String>,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.import_list" => ImportList {
            library: String,
            /// The list file read.
            path: String,
            /// For ids the place has with other values.
            #[serde(default)]
            clashes: Option<ClashChoice>,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.export_list" => ExportList {
            library: String,
            list: String,
            /// The file written.
            path: String,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.update" => Update {
            /// The uses updated; all offered when left out.
            #[serde(default)]
            features: Option<Vec<FeatureUid>>,
            #[serde(default)]
            project: Option<String>,
        },
        "thread_library.keep" => Keep {
            #[serde(default)]
            features: Option<Vec<FeatureUid>>,
            #[serde(default)]
            project: Option<String>,
        },
    }
}

fn written(write: &ThreadLibraryWrite) -> Value {
    let mut out = json!({
        "library": write.place.id(),
        "list": write.list,
        "file": write.file.to_string_lossy(),
    });
    if let Some((id, version)) = &write.size {
        out["id"] = json!(id);
        out["version"] = json!(version);
    }
    out
}

fn plan_json(plan: &ImportPlan) -> Value {
    json!({
        "list": plan.new_list,
        "added": plan.added,
        "replaced": plan.replaced.iter().map(|(id, v)| json!({"id": id, "version": v})).collect::<Vec<_>>(),
        "matched": plan.matched,
        "kept": plan.kept,
        "clashes": plan.clashes,
        "files": plan.writes.iter().map(|(p, _)| p.to_string_lossy().into_owned()).collect::<Vec<_>>(),
    })
}

/// Runs a `thread_library.` command.
pub(super) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: ThreadLibraryCommand,
) -> Result<Value, ApiError> {
    use ThreadLibraryCommand as C;
    Ok(match command {
        C::NewList {
            library,
            name,
            project,
        } => {
            written(&doc.new_thread_list(&folders(project.as_deref()), place(&library)?, &name)?)
        }
        C::RenameList {
            library,
            list,
            name,
            stamp,
            project,
        } => written(&doc.rename_thread_list(
            &folders(project.as_deref()),
            place(&library)?,
            &list,
            &name,
            stamp.as_deref(),
        )?),
        C::DeleteList {
            library,
            list,
            stamp,
            project,
        } => written(&doc.delete_thread_list(
            &folders(project.as_deref()),
            place(&library)?,
            &list,
            stamp.as_deref(),
        )?),
        C::NewSize {
            library,
            list,
            size,
            stamp,
            project,
        } => written(&doc.new_thread_size(
            &folders(project.as_deref()),
            place(&library)?,
            &list,
            &size,
            stamp.as_deref(),
        )?),
        C::EditSize {
            library,
            id,
            size,
            stamp,
            project,
        } => written(&doc.edit_thread_size(
            &folders(project.as_deref()),
            place(&library)?,
            &id,
            &size,
            stamp.as_deref(),
        )?),
        C::DeleteSize {
            library,
            id,
            stamp,
            project,
        } => written(&doc.delete_thread_size(
            &folders(project.as_deref()),
            place(&library)?,
            &id,
            stamp.as_deref(),
        )?),
        C::DuplicateSize {
            from,
            library,
            list,
            project,
        } => {
            let source = match from {
                DuplicateFrom::Library { library, id } => DuplicateSource::Library {
                    place: place(&library)?,
                    id,
                },
                DuplicateFrom::BuiltIn {
                    standard,
                    designation,
                } => DuplicateSource::BuiltIn {
                    standard,
                    designation,
                },
            };
            written(&doc.duplicate_thread_size(
                &folders(project.as_deref()),
                &source,
                place(&library)?,
                &list,
            )?)
        }
        C::CopySize {
            library,
            id,
            to,
            list,
            project,
        } => written(&doc.copy_thread_size(
            &folders(project.as_deref()),
            place(&library)?,
            &id,
            place(&to)?,
            &list,
        )?),
        C::SaveSize {
            feature,
            basis,
            major,
            pitch,
            library,
            list,
            designation,
            project,
        } => {
            let content = match (feature, major, pitch) {
                (Some(feature), None, None) if basis.is_none() => {
                    doc.custom_thread_content(feature)?
                }
                (None, Some(major), Some(pitch)) => {
                    SizeContent::new(basis.unwrap_or_default(), "", major, pitch)
                }
                _ => {
                    return Err(ApiError(
                        "thread_library.save_size takes a custom thread (`feature`) or its \
                         `major` diameter and `pitch` (and `basis`)"
                            .to_owned(),
                    ));
                }
            };
            let designation = match designation.as_deref().map(str::trim) {
                Some(given) if !given.is_empty() => given.to_owned(),
                _ if !content.designation.is_empty() => content.designation.clone(),
                _ => {
                    return Err(ApiError(
                        "the thread has no designation: give the library size one".to_owned(),
                    ));
                }
            };
            let (major, pitch) = stored_values(content.basis, content.major, content.pitch);
            let fields = SizeFields {
                basis: Some(content.basis),
                designation: Some(designation),
                major: Some(major),
                pitch: Some(pitch),
                ..SizeFields::default()
            };
            written(&doc.new_thread_size(
                &folders(project.as_deref()),
                place(&library)?,
                &list,
                &fields,
                None,
            )?)
        }
        C::ImportList {
            library,
            path,
            clashes,
            project,
        } => plan_json(&doc.import_thread_list(
            &folders(project.as_deref()),
            place(&library)?,
            Path::new(&path),
            clashes,
        )?),
        C::ExportList {
            library,
            list,
            path,
            project,
        } => {
            let file = export_thread_list(
                &folders(project.as_deref()),
                place(&library)?,
                &list,
                Path::new(&path),
            )?;
            json!({"path": file.to_string_lossy()})
        }
        C::Update { features, project } => {
            let library = doc.thread_library(&folders(project.as_deref()));
            let updated = doc.update_thread_uses(&library, features.as_deref())?;
            json!({"features": updated.iter().map(ToString::to_string).collect::<Vec<_>>()})
        }
        C::Keep { features, project } => {
            let library = doc.thread_library(&folders(project.as_deref()));
            let kept = doc.keep_thread_uses(&library, features.as_deref())?;
            json!({"features": kept.iter().map(ToString::to_string).collect::<Vec<_>>()})
        }
    })
}

/// A stored major diameter as JSON (`{"in": 0.8}`).
fn major_json(major: Major) -> Value {
    serde_json::to_value(major).unwrap_or(Value::Null)
}

fn pitch_json(pitch: Pitch) -> Value {
    serde_json::to_value(pitch).unwrap_or(Value::Null)
}

/// A size as the queries list it: its fields as stored, its values in mm
/// and its basic diameters.
pub(super) fn size_json(size: &LibrarySize) -> Value {
    let mut out = json!({
        "id": size.id,
        "version": size.version,
        "basis": size.basis,
        "designation": size.designation,
        "major": major_json(size.major),
        "pitch": pitch_json(size.pitch),
        "major_diameter": size.major_mm(),
        "pitch_mm": size.pitch_mm(),
    });
    if let Ok(data) = size.data() {
        out["minor_diameter"] = json!(data.minor);
        out["pitch_diameter"] = json!(data.pitch_diameter);
    }
    out
}

fn offered_json(offered: &OfferedSize) -> Value {
    let mut out = size_json(&offered.size);
    out["library"] = json!(offered.place.id());
    out["place"] = json!(offered.place.title());
    out["list"] = json!(offered.list);
    out["shadowed"] = json!(offered.shadowed);
    out["choosable"] = json!(offered.choosable());
    if let Some(conflict) = &offered.conflict {
        out["conflict"] = json!(conflict);
    }
    out
}

/// The library sizes `thread_sizes` adds with `library` (item 12): every
/// size of My library and This project with its place, list, shadowing
/// and conflict, and the lists that did not load.
pub(super) fn library_sizes_json<K: Kernel>(doc: &Document<K>, project: Option<&str>) -> Value {
    let library = doc.thread_library(&folders(project));
    json!({
        "sizes": library.sizes().iter().map(offered_json).collect::<Vec<_>>(),
        "problems": problems_json(&library),
    })
}

fn problems_json(library: &ThreadLibrary) -> Vec<Value> {
    library
        .problems()
        .into_iter()
        .map(|(place, p)| {
            json!({
                "library": place.id(),
                "file": p.file.to_string_lossy(),
                "record": p.record,
                "message": p.message,
                "text": p.text(),
            })
        })
        .collect()
}

/// The `thread_library` query.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ThreadLibraryQuery {
    #[serde(default)]
    project: Option<String>,
}

/// The `thread_library` query (the Thread Library window): each place
/// with its folder, its lists (name, file, stamp, sizes) and problems; the
/// design's copies of library sizes and the updates offered.
pub(super) fn library_json<K: Kernel>(doc: &Document<K>, query: &ThreadLibraryQuery) -> Value {
    let library = doc.thread_library(&folders(query.project.as_deref()));
    let sizes = library.sizes();
    let places: Vec<Value> = ThreadPlace::ALL
        .into_iter()
        .map(|place| {
            let lib = library.place(place);
            let lists: Vec<Value> = lib
                .lists
                .iter()
                .map(|list| {
                    let rows: Vec<Value> = list
                        .sizes
                        .iter()
                        .filter_map(|s| {
                            sizes
                                .iter()
                                .find(|o| o.place == place && o.size.id == s.id)
                                .map(offered_json)
                        })
                        .collect();
                    json!({
                        "name": list.name,
                        "file": list.file.to_string_lossy(),
                        "stamp": list.stamp,
                        "sizes": rows,
                    })
                })
                .collect();
            json!({
                "library": place.id(),
                "title": place.title(),
                "folder": lib.folder.as_ref().map(|f| f.to_string_lossy().into_owned()),
                "lists": lists,
            })
        })
        .collect();
    let copies: Vec<Value> = doc
        .thread_copies()
        .iter()
        .map(|c| {
            json!({
                "feature": c.uid.to_string(),
                "name": c.name,
                "library": c.origin.library,
                "id": c.origin.id,
                "version": c.origin.version,
                "declined": c.origin.declined,
                "designation": c.content.as_ref().map(|c| c.designation.clone()),
            })
        })
        .collect();
    let updates: Vec<Value> = doc
        .thread_updates(&library)
        .iter()
        .map(|u| {
            json!({
                "feature": u.copy.uid.to_string(),
                "name": u.copy.name,
                "library": u.offered.place.id(),
                "id": u.offered.size.id,
                "from_version": u.copy.origin.version,
                "size": offered_json(&u.offered),
            })
        })
        .collect();
    json!({
        "places": places,
        "problems": problems_json(&library),
        "copies": copies,
        "updates": updates,
    })
}

/// The `thread_library_import` query: what Import List… would do.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ThreadImportQuery {
    library: String,
    path: String,
    #[serde(default)]
    clashes: Option<ClashChoice>,
    #[serde(default)]
    project: Option<String>,
}

/// The `thread_library_import` query: the import planned, nothing written;
/// a file that cannot be imported is refused with why.
pub(super) fn import_json<K: Kernel>(
    doc: &Document<K>,
    query: &ThreadImportQuery,
) -> Result<Value, ApiError> {
    let plan = doc.plan_thread_import(
        &folders(query.project.as_deref()),
        place(&query.library)?,
        Path::new(&query.path),
        // Without a choice the clashes are listed, not refused.
        Some(query.clashes.unwrap_or(ClashChoice::KeepExisting)),
    )?;
    let mut out = plan_json(&plan);
    if query.clashes.is_none() {
        out["kept"] = json!([]);
    }
    Ok(out)
}

/// Turns `custom.library_size` of a thread's or a tapped hole's definition
/// into the size's custom thread (mitcad#4520, items 5 and 12): its values
/// (mm), basis, designation and origin; the size standard `custom`. The
/// command's other fields (class, hand, options) stay.
pub(super) fn choose_in_definition<K: Kernel>(
    doc: &Document<K>,
    value: &mut Value,
) -> Result<(), ApiError> {
    let Some(def) = value.get_mut("def") else {
        return Ok(());
    };
    let hole = match def.get("type").and_then(Value::as_str) {
        Some("thread") => false,
        Some("hole") => true,
        _ => return Ok(()),
    };
    let custom = if hole {
        def.get_mut("thread").and_then(|t| t.get_mut("custom"))
    } else {
        def.get_mut("custom")
    };
    let Some(object) = custom.and_then(Value::as_object_mut) else {
        return Ok(());
    };
    let Some(mut choice) = object.remove("library_size") else {
        return Ok(());
    };
    if let Some(other) = object.keys().next() {
        return Err(ApiError(format!(
            "a library thread size gives the thread's size: leave out `custom.{other}`"
        )));
    }
    let project = choice
        .as_object_mut()
        .and_then(|c| c.remove("project"))
        .and_then(|p| p.as_str().map(PathBuf::from));
    let choice = SizeChoice::read(&choice).map_err(ApiError)?;
    let (offered, origin) =
        doc.library_thread_size(&ThreadFolders::of(project.as_deref()), &choice)?;
    let custom = json!({
        "major": offered.size.major_mm(),
        "pitch": offered.size.pitch_mm(),
        "basis": offered.size.basis,
        "designation": offered.size.designation,
        "origin": origin,
    });
    // The size standard is custom; a table designation goes.
    if !def.get("thread").is_some_and(Value::is_object) {
        def["thread"] = json!({});
    }
    let size = &mut def["thread"];
    size["standard"] = json!("custom");
    if let Some(size) = size.as_object_mut() {
        size.remove("designation");
    }
    if hole {
        size["custom"] = custom;
    } else {
        def["custom"] = custom;
    }
    Ok(())
}
