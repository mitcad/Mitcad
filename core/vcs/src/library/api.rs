// SPDX-License-Identifier: MIT
//! The libraries' JSON commands (`core/model-api/src/reference/linked-designs.md`,
//! "Component libraries"). They need no project: the application and
//! `mitcad-cli` run them with the cache of fetched libraries. A fetch's
//! failure (the network, signing in, a URL that is no library) is an
//! answer with `error` (`class`, `message`, `detail`) and `log`, as the
//! remote commands give; other failures are errors.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Arc;

use gix::ObjectId;
use serde_json::{Value, json};

use super::build::{self, Fit, Picker, System};
use super::flow::IndexedFlow;
use super::index::{DesignRead, IndexedThreads};
use super::kept_designs::Designs;
use super::manifest::{
    ACCEPTED_LICENSES, LIBRARY_MANIFEST, Manifest, ManifestComponent, PART_LIBRARY_LICENSE,
    PART_LIBRARY_LICENSE_NAME, PART_LIBRARY_LICENSE_URL, PART_LIBRARY_NOTE, license_note,
};
use super::needs::{NeedsMitcad, UsedVersion, needs_json, newer_json};
use super::numbers::OwnArticles;
use super::parts::DesignFrame;
use super::placement::Placement;
use super::search::{self, Fields, Found, Item, Texts, Word, words_of};
use super::{
    ClonesRead, FetchOptions, KeptManifest, LibraryCache, LibraryRepo, LibraryVersion, RepoKind,
    publish, repository_key,
};
use crate::VcsError;
use crate::api::{optional, text};
use crate::remote::commands::answer;
use crate::remote::{Control, GitCli};
use mitcad_model::Configurations;
use mitcad_model::modeled_threads::DesignThreads;
use mitcad_model::part_options::{self, CutLength, Naming};

fn invalid(message: impl Into<String>) -> VcsError {
    VcsError::Command(message.into())
}

/// Runs a library command; the answer as JSON.
pub fn command(
    json: &str,
    cache: &LibraryCache,
    git: Option<&GitCli>,
    control: Option<&Control>,
) -> Result<String, VcsError> {
    let command: Value =
        serde_json::from_str(json).map_err(|e| invalid(format!("not valid JSON: {e}")))?;
    let name = text(&command, "cmd")?;
    let answer = match name {
        "licenses" => licenses(),
        "library_fetch" => {
            let url = text(&command, "url")?;
            let mut log = Vec::new();
            // https:// without the git program unless `use_git` (the
            // preference Use the installed git program, mitcad#1224); the
            // git program is looked for only when the address needs it.
            let options = FetchOptions {
                use_git: command
                    .get("use_git")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                git: git.cloned(),
            };
            let result = cache.fetch_with(url, &options, control, &mut log);
            let (mut value, _) = answer(
                result,
                |_| json!({"url": crate::remote::redact(url), "kind": null, "id": null}),
            )?;
            value["log"] = json!(log);
            if let Some(list) = value.get("versions").and_then(Value::as_array).cloned() {
                let versions: Vec<LibraryVersion> =
                    serde_json::from_value(Value::Array(list)).unwrap_or_default();
                // What the versions need (mitcad#7272): read from the clone.
                let repo = value["dir"]
                    .as_str()
                    .and_then(|dir| LibraryRepo::open(std::path::Path::new(dir)).ok());
                value["versions"] = versions_json(repo.as_ref(), &versions);
                let used = repo.as_ref().and_then(|repo| repo.used_of(&versions));
                add_needs(&mut value, used.as_ref());
            }
            value
        }
        "library_list" => list(cache),
        "library_show" => show(cache, &command)?,
        "library_search" => search_libraries(cache, &command)?,
        // The same search on components the caller has (mitcad#7929).
        "library_match" => search::match_command(&command)?,
        "library_preview" => preview(cache, &command)?,
        "library_diff" => diff(cache, &command)?,
        "library_check" => publish::check_command(&command, Some(cache))?,
        // What the lists read from the designs, kept in a file (mitcad#6102).
        "library_index" => super::index::index_command(&command)?,
        "library_init" => publish::init_command(&command)?,
        "library_add" => publish::add_command(&command)?,
        "library_build_candidates" => build_candidates(cache, &command)?,
        "library_configure" => configure(cache, &command)?,
        // The piping libraries on this computer (mitcad#7161); without
        // `offers` false, what MitCad Cloud offered last stays listed beside
        // them (the application says no while it is off or another
        // account's).
        "library_piping" => {
            if command["offers"] == json!(false) {
                super::piping::keep_offers(cache, &[])?;
            }
            let libraries: Vec<Value> = super::piping::piping_libraries(cache)
                .into_iter()
                .map(|(id, closed)| json!({"id": id, "closed": closed}))
                .collect();
            json!({"libraries": libraries, "designs_read": super::piping::designs_read()})
        }
        // Library Sources' Remove and Add (mitcad#1436).
        "library_remove" => remove(cache, &command)?,
        // In-app tutorials (mitcad#2012): those of the fetched tutorials
        // repositories, and one installed into the user's data folder.
        "tutorial_list" => super::tutorials::list(cache, &command),
        "tutorial_install" => super::tutorials::install(cache, &command)?,
        // A tutorial's picture for the Start page's card (mitcad#2346).
        "tutorial_picture" => super::tutorials::picture(cache, &command)?,
        // The suppliers' shops by region and the product links of
        // articles (mitcad#950, `mitcad_model::supplier_shops`).
        "supplier_shops" => supplier_shops(&command, cache),
        "supplier_links" => supplier_links(&command),
        // A supplier's order list from parts list rows (mitcad#6166).
        "order_list" => order_list(&command)?,
        // The Library Manager (mitcad#2776): a library of one's own read
        // for people, edited, and the Community tree's curated placement
        // taken into its manifest.
        "library_manifest" => super::edit::manifest_command(&command, Some(cache))?,
        "library_edit" => super::edit::edit_command(&command, Some(cache))?,
        "library_placement_apply" => super::edit::placement_command(&command, Some(cache))?,
        // The user's own list of suppliers' part numbers (mitcad#6168).
        "my_part_numbers" | "import_my_part_numbers" | "remove_my_part_numbers" => {
            super::numbers::command(name, &command, cache)?
        }
        // The library parts of designs about to be published (mitcad#6093).
        "design_library_parts" => super::design_parts::command(&command)?,
        other => return Err(invalid(format!("unknown library command “{other}”"))),
    };
    Ok(answer.to_string())
}

/// The `licenses` command: the licences MitCad knows, each with its `name`
/// for people, its `note` and whether it is `offered` for a library or
/// project of one's own; the subscriber libraries' is not (mitcad#6093).
fn licenses() -> Value {
    let mut list: Vec<Value> = ACCEPTED_LICENSES
        .iter()
        .map(|(id, note)| json!({"id": id, "name": id, "note": note, "offered": true}))
        .collect();
    list.push(
        json!({"id": PART_LIBRARY_LICENSE, "name": PART_LIBRARY_LICENSE_NAME, "note": PART_LIBRARY_NOTE,
               "url": PART_LIBRARY_LICENSE_URL, "offered": false}),
    );
    json!({"licenses": list})
}

/// The `supplier_shops` command (mitcad#950): MitCad's suppliers with
/// their shops by region; with `region` and `shops` (supplier ids) also
/// `chosen`, those of the shops that sell in the region, then those that
/// are suppliers of My Part Numbers (mitcad#6168), chosen in every region
/// and without one (an empty `region`).
fn supplier_shops(command: &Value, cache: &LibraryCache) -> Value {
    use mitcad_model::supplier_shops::{chosen_shops, shops_json};
    let mut answer = shops_json(optional(command, "locale").unwrap_or(""));
    if let Some(region) = command.get("region").and_then(Value::as_str) {
        let shops: Vec<String> = command["shops"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect();
        let mut chosen: Vec<String> = chosen_shops(region, &shops)
            .into_iter()
            .map(str::to_owned)
            .collect();
        for own in super::numbers::chosen_own(cache, &shops) {
            if !chosen.contains(&own) {
                chosen.push(own);
            }
        }
        answer["chosen"] = json!(chosen);
    }
    answer
}

/// The `supplier_links` command (mitcad#950): the articles given
/// (`parts`, as `supplier_parts` has them) with each one's `product_url`
/// and `shop` in `region` where it has a link; `rows` (each with its
/// `supplier_parts`, as `parts_list` gives them) likewise, each row with
/// the links of its articles as `product_urls`.
fn supplier_links(command: &Value) -> Value {
    use mitcad_model::supplier_shops::with_links;
    let region = optional(command, "region").unwrap_or("");
    let parts = |value: &Value| -> Vec<Value> { value.as_array().cloned().unwrap_or_default() };
    let mut answer = json!({"region": region});
    if command.get("parts").is_some() {
        answer["parts"] = json!(with_links(&parts(&command["parts"]), region));
    }
    if let Some(rows) = command.get("rows").and_then(Value::as_array) {
        let linked: Vec<Value> = rows
            .iter()
            .map(|row| {
                let mut row = row.clone();
                let articles = with_links(&parts(&row["supplier_parts"]), region);
                let mut urls: Vec<&str> = Vec::new();
                for url in articles.iter().filter_map(|a| a["product_url"].as_str()) {
                    if !urls.contains(&url) {
                        urls.push(url);
                    }
                }
                let urls: Vec<String> = urls.into_iter().map(str::to_owned).collect();
                if let Some(object) = row.as_object_mut() {
                    if object.contains_key("supplier_parts") {
                        object.insert("supplier_parts".to_owned(), json!(articles));
                    }
                    object.insert("product_urls".to_owned(), json!(urls));
                }
                row
            })
            .collect();
        answer["rows"] = json!(linked);
    }
    answer
}

/// The `order_list` command (mitcad#6166): the order list for one supplier
/// (`mitcad_model::order_list`) of the `rows` given, as `parts_list` with
/// `order` gives them, of one design or several (each row with its
/// `design` and `design_path`); the other fields and the answer are the
/// `order_list` query's.
fn order_list(command: &Value) -> Result<Value, VcsError> {
    use mitcad_model::order_list::{OrderRequest, order_list, parts_of_rows};
    let text = |key: &str| optional(command, key).unwrap_or("").to_owned();
    let texts = |key: &str| -> Vec<String> {
        command[key]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect()
    };
    let request = OrderRequest {
        supplier: text("supplier"),
        region: text("region"),
        shops: texts("shops"),
        pack_suppliers: texts("pack_suppliers"),
        packs: match command.get("packs") {
            Some(packs) => serde_json::from_value(packs.clone())
                .map_err(|e| invalid(format!("the packs to order cannot be read: {e}")))?,
            None => Vec::new(),
        },
        form: text("form"),
        file_name: text("file_name"),
    };
    let rows = command["rows"].as_array().cloned().unwrap_or_default();
    let list = order_list(&parts_of_rows(&rows), &request).map_err(invalid)?;
    Ok(json!(list))
}

/// The repository a command names by `url` (else `id`).
fn repo_of(cache: &LibraryCache, command: &Value) -> Result<LibraryRepo, VcsError> {
    if let Some(url) = optional(command, "url")
        && let Some(repo) = cache.open_url(url)
    {
        return Ok(repo);
    }
    if let Some(id) = optional(command, "id")
        && let Some(repo) = cache.open_id(id)
    {
        return Ok(repo);
    }
    Err(VcsError::NotFound(format!(
        "the library {} has not been fetched here",
        optional(command, "url")
            .or_else(|| optional(command, "id"))
            .unwrap_or("(none given)")
    )))
}

/// The commit a command asks for (`rev`), else the newest version.
fn commit_of(repo: &LibraryRepo, command: &Value) -> Result<ObjectId, VcsError> {
    match optional(command, "rev") {
        Some(rev) => repo.resolve(rev),
        None => match repo.newest()? {
            Some(version) => repo.resolve(&version.rev),
            None => Err(VcsError::NotFound("the library has no versions".to_owned())),
        },
    }
}

/// The versions of `repo` for the answers, each with its `text`; one newer
/// than the version that this MitCad uses has `needs_mitcad` (mitcad#7272).
fn versions_json(repo: Option<&LibraryRepo>, versions: &[LibraryVersion]) -> Value {
    let needs = repo.map_or_else(Vec::new, |repo| repo.version_needs(versions));
    Value::Array(
        versions
            .iter()
            .enumerate()
            .map(|(at, v)| {
                let mut value = json!(v);
                value["text"] = json!(v.text());
                value["needs_mitcad"] = needs_json(needs.get(at).and_then(Option::as_ref));
                value
            })
            .collect(),
    )
}

/// What the version of a library that this MitCad uses needs, and what a
/// newer one waits for (mitcad#7272): `needs_mitcad` and
/// `newer_needs_mitcad`, null for nothing.
fn add_needs(value: &mut Value, used: Option<&UsedVersion>) {
    value["needs_mitcad"] = needs_json(used.and_then(|used| used.needs.as_ref()));
    value["newer_needs_mitcad"] = newer_json(used.and_then(|used| used.newer.as_ref()));
}

/// Adds the note on a version whose `min_mitcad` is no version.
fn add_note(notes: &mut Vec<String>, repo: &LibraryRepo, commit: ObjectId) {
    if let Some(note) = repo.unread_note(commit)
        && !notes.contains(&note)
    {
        notes.push(note);
    }
}

/// `library_list`: every fetched library and tutorials repository.
fn list(cache: &LibraryCache) -> Value {
    let mut libraries = Vec::new();
    let mut notes = Vec::new();
    for dir in cache.repos() {
        let Ok(repo) = LibraryRepo::open(&dir) else {
            continue;
        };
        let Ok(Some(head)) = repo.head() else {
            continue;
        };
        let versions = repo.versions().unwrap_or_default();
        let mut value = json!({
            "dir": dir.to_string_lossy(),
            "url": repo.url(),
            "kind": repo.kind(head),
            // A removed source's clone, which the pickers leave out (mitcad#1436).
            "removed": super::sources::is_removed(&dir),
            "versions": versions_json(Some(&repo), &versions),
        });
        match repo.kind(head) {
            RepoKind::Library => {
                // The version used here (mitcad#7272).
                let used = repo.used_of(&versions);
                add_needs(&mut value, used.as_ref());
                let newest = used
                    .as_ref()
                    .and_then(|used| repo.resolve(&used.version.rev).ok())
                    .unwrap_or(head);
                add_note(&mut notes, &repo, newest);
                let known = repo.version_head(newest);
                if !known.id.is_empty() {
                    value["id"] = json!(known.id);
                    value["name"] = json!(known.name);
                }
                if let Ok(manifest) = repo.manifest(newest) {
                    value["id"] = json!(manifest.id);
                    value["name"] = json!(manifest.name);
                    value["description"] = json!(manifest.description);
                    value["license"] = json!(manifest.license);
                    // Who gets its newest version from MitCad Cloud
                    // (mitcad#6093); it is used here whatever this says.
                    value["access"] =
                        access_json(&used.as_ref().map_or_else(String::new, |used| {
                            repo.access_of(&used.version.label, manifest.license.as_deref())
                        }));
                    value["authors"] = json!(manifest.authors);
                    value["components"] = json!(manifest.components.len());
                    value["problems"] = json!(manifest.problems());
                }
            }
            // Tutorials (mitcad#2012): listed apart by tutorial_list.
            RepoKind::Tutorials => {
                if let Ok((tutorials, entries, problems)) = repo.tutorials(head) {
                    value["name"] = json!(tutorials.name);
                    value["description"] = json!(tutorials.description);
                    value["tutorials"] = json!(entries.len());
                    value["problems"] = json!({"errors": [], "warnings": problems});
                }
            }
            RepoKind::Unknown => {}
        }
        libraries.push(value);
    }
    json!({"root": cache.root.to_string_lossy(), "libraries": libraries, "notes": notes})
}

/// `library_remove` (mitcad#1436): a source removed in Library Sources.
/// Its clones (the repository `url` names, in any form) are marked, so the
/// pickers and the search leave them out, unless one of `sources` (the
/// sources still listed) names the same repository; designs keep reading
/// their parts from them. With `removed: false` (the source added again)
/// the mark is taken off. `changed`: the clones' folders whose mark
/// changed; `repository`: the repository's key.
fn remove(cache: &LibraryCache, command: &Value) -> Result<Value, VcsError> {
    let url = text(command, "url")?;
    let removed = command
        .get("removed")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    let sources = sources_of(command).unwrap_or_default();
    let changed = cache.mark_removed(url, &sources, removed)?;
    Ok(json!({
        "url": crate::remote::redact(url),
        "repository": repository_key(url),
        "removed": removed,
        "changed": changed.iter().map(|dir| dir.to_string_lossy()).collect::<Vec<_>>(),
    }))
}

/// A design's configuration table, if it has one, in the form of
/// mitcad#798 (an old table's selectors made options, as opening the
/// design makes them). Row fields read apart (a row's `part_number`,
/// mitcad#375) are read with [`build::rows`].
pub(super) fn design_table(design: &Value) -> Option<Configurations> {
    let mut table = design.get("configurations")?.clone();
    if let Some(rows) = table.get_mut("rows").and_then(Value::as_array_mut) {
        for row in rows.iter_mut().filter_map(Value::as_object_mut) {
            row.retain(|key, _| {
                matches!(key.as_str(), "name" | "select" | "values" | "designation")
            });
        }
    }
    let mut table: Configurations = serde_json::from_value(table).ok()?;
    let names: BTreeSet<String> = design
        .get("parameters")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|p| Some(p.get("name")?.as_str()?.to_owned()))
        .collect();
    table.migrate_selectors(&|name| names.contains(name), None);
    Some(table)
}

/// The rows of a table as a search finds them (mitcad#7929): each name with
/// its first option's value, as MitCad Cloud's catalogue has them.
pub(super) fn row_sizes(table: &Configurations) -> Vec<(String, Option<String>)> {
    let first = table.options.first();
    table
        .rows
        .iter()
        .map(|row| {
            let value = first.and_then(|option| table.row_option_texts(row).remove(option));
            (row.name.clone(), value)
        })
        .collect()
}

/// What the lists answer about a component from its design: worked out
/// once for each version and kept (mitcad#7269, [`super::kept_designs`]).
/// Of the library alone: what is the user's own is joined to the answers.
pub(super) struct DesignFacts {
    /// Whether it has threads; None when its index does not say.
    pub threads: Option<IndexedThreads>,
    /// Its flow data; None when its index does not say (mitcad#7193).
    flow: Option<IndexedFlow>,
    /// The mount frames of a design of several parts.
    frames: Vec<DesignFrame>,
    /// Its configuration table, with the length option of a part cut to
    /// length ([`lengthened_state`]).
    table: Option<Configurations>,
    /// Its table's rows as the design has them.
    pub rows: Vec<build::Row>,
    /// The options of that table, in its default row; None without any.
    options: Option<Value>,
    /// Its entry in the installed libraries.
    installed: mitcad_model::library::InstalledComponent,
    /// Its rows' names, as opening the design gives them.
    row_names: Vec<String>,
}

impl DesignFacts {
    /// Those of `component`, whose design was read.
    pub fn of(component: &ManifestComponent, read: &DesignRead) -> Self {
        // A part cut to length whose design at this version has no length
        // option (mitcad#4462): its design with the option, so that the
        // table and the options offer the length as `library_configure`
        // does.
        let lengthened = lengthened_state(read, component);
        let length = lengthened
            .as_ref()
            .and_then(|_| CutLength::of(component.build.as_ref()));
        let table = design_table(&read.json)
            .or_else(|| length.as_ref().map(|_| Configurations::default()))
            .map(|mut table| {
                if let Some(length) = &length {
                    length.add_option(&mut table);
                }
                table
            });
        // Each option with its domain and allowed values in the default
        // row, for a chooser per option (mitcad#801).
        let options = table
            .as_ref()
            .filter(|table| !table.options.is_empty())
            .map(|_| {
                lengthened
                    .as_ref()
                    .or_else(|| read.state())
                    .and_then(|state| {
                        part_options::configure_state(
                            state,
                            &component.name,
                            None,
                            &[],
                            &BTreeSet::new(),
                        )
                        .ok()
                    })
                    .map_or_else(
                        || json!([]),
                        |c| part_options::options_json(&c.state, &BTreeMap::new()),
                    )
            });
        let row_names = read
            .state()
            .map(|state| {
                let rows = &state.configurations.rows;
                rows.iter().map(|row| row.name.clone()).collect()
            })
            .unwrap_or_default();
        Self {
            threads: read.threads(),
            flow: read.flow(),
            frames: if component.parts.is_empty() {
                Vec::new()
            } else {
                read.frames()
            },
            table,
            rows: build::rows(&read.json),
            options,
            installed: installed_component(component, Some(read)),
            row_names,
        }
    }

    /// The rows' own part numbers, by row.
    fn part_numbers(&self) -> BTreeMap<String, String> {
        self.rows
            .iter()
            .filter_map(|row| Some((row.name.clone(), row.part_number.clone()?)))
            .collect()
    }
}

/// A component as the lists show it; with its design (`facts`), its
/// configuration table, options and parts' frames too. Its `groups` are
/// those of the library's `placement` (mitcad#6930). `own`: the user's own
/// part numbers of its sizes (mitcad#6168).
fn component_json(
    manifest: &Manifest,
    component: &ManifestComponent,
    placement: &Placement,
    facts: Option<&DesignFacts>,
    own: &OwnArticles,
) -> Value {
    let license = manifest.license_of(component);
    let mut value = json!({
        "id": component.id,
        "name": component.name,
        "path": component.path,
        "category": component.home_category(),
        "categories": component.category_ids(),
        "groups": placement.component_groups(manifest, component),
        "standard": component.standard,
        "description": component.description,
        "keywords": component.keywords,
        "license": license,
        "license_note": license.as_deref().and_then(license_note),
        "preview": !component.preview.is_empty(),
        "designation": component.designation,
        "supplier": component.supplier,
        "part_number": component.part_number,
        "supplier_url": component.supplier_url,
        "build": component.build,
        // Mount frames of any part (mitcad#525).
        "mounts": component.mounts,
        // The standards and suppliers of its rows (mitcad#949): what the
        // Standard and Supplier filters offer.
        "standards": component.row_standards(&[]),
        "suppliers": own.suppliers(&component.row_suppliers(&manifest.suppliers)),
        // Not for print services (mitcad#2214): the component's, else the
        // library's; the pickers' details say so.
        "non_printable": manifest.non_printable_of(component),
        // Not sectioned in drawings (mitcad#3135): the component's, else
        // the library's.
        "not_sectioned": manifest.not_sectioned_of(component),
        // The parts of a design of several parts (mitcad#2909): Insert
        // from Library makes a component of each, or of the one chosen.
        "parts": component.parts,
        // What the Piping tool needs of it (mitcad#7161).
        "piping": component.piping,
        // Whether it goes on a pipe: a piping component, or one with a pipe
        // end among its mount frames (a valve, a pump, a gauge).
        "pipe_ends": component.piping.is_some()
            || component.mounts.as_ref().is_some_and(super::mounts::has_pipe_end),
        // Whether its design has a thread (mitcad#6716); null while the
        // design is not read or its index does not say.
        "threads": facts.and_then(|facts| facts.threads).map(|threads| threads.any),
        // Its choice Modeled Threads, off; null where there is nothing to
        // choose.
        "modeled_threads": facts.and_then(|facts| facts.threads).and_then(|threads| {
            threads.choice.then_some(false)
        }),
        // Which laws its flow data have and whether every path is known
        // (mitcad#7193); null without flow data, and while the design is not
        // read or its index does not say.
        "flow": facts.and_then(|facts| facts.flow.as_ref()).map(IndexedFlow::json),
    });
    // Metric, inch or both (mitcad#7713), null when it is not known: the
    // pickers' Units filter.
    value["unit_system"] = json!(manifest.unit_system_of(component));
    // Which part of the world its standards are of (mitcad#7833), null when
    // it is not known: the pickers' Standards filter.
    value["standards_regions"] = json!(component.regions());
    // Those of a component without rows (of a row: in the table below).
    if !own.whole().is_empty() {
        value["supplier_parts"] = json!(own.whole());
    }
    // With the design read, each part with its own mount frames
    // (mitcad#2947): Insert from Library places a part chosen alone by one
    // of them.
    if let Some(facts) = facts
        && !component.parts.is_empty()
    {
        value["parts"] = super::parts::parts_json(&component.parts, Some(&facts.frames));
    }
    if let Some(facts) = facts
        && let Some(table) = &facts.table
    {
        let design_rows: BTreeMap<&str, &build::Row> = facts
            .rows
            .iter()
            .map(|row| (row.name.as_str(), row))
            .collect();
        // `selectors`, `selector_values` and the rows' `select` are the
        // options' values as text, as pickers read them before mitcad#798.
        // A closed table's open options (mitcad#1950) are chosen beside its
        // rows: no selectors of the pickers that choose by rows.
        value["configurations"] = json!({
            "options": table.options,
            "closed": table.closed,
            "open": table.open,
            "selectors": table.row_options(),
            "selector_values": table.selector_values(),
            "default": table.default_row().map(|r| r.name.clone()),
            "rows": table.rows.iter().map(|r| {
                let mut row = json!({"name": r.name, "select": table.row_option_texts(r)});
                if let Some(number) = design_rows.get(r.name.as_str()).and_then(|o| o.part_number.as_ref()) {
                    row["part_number"] = json!(number);
                }
                if let Some(url) = design_rows.get(r.name.as_str()).and_then(|o| o.supplier_url.as_ref()) {
                    row["supplier_url"] = json!(url);
                }
                if let Some(designation) = &r.designation {
                    row["designation"] = json!(designation);
                }
                // A picture of its own (mitcad#484): library_preview with `config`.
                if component.row_previews.contains_key(&r.name) {
                    row["preview"] = json!(true);
                }
                // Its standards and suppliers' articles (mitcad#949), the
                // user's own part numbers first (mitcad#6168).
                let block = component.rows.get(&r.name);
                if let Some(block) = block {
                    row["standards"] = json!(block.standards);
                }
                let articles =
                    own.row(&r.name, manifest.named_supplier_parts(component, &r.name));
                if block.is_some() || !articles.is_empty() {
                    row["supplier_parts"] = json!(articles);
                }
                row
            }).collect::<Vec<_>>(),
        });
        let order: Vec<String> = table.rows.iter().map(|r| r.name.clone()).collect();
        let standards = component.row_standards(&order);
        // The region of each of them (mitcad#7833): the name a new placement
        // starts with.
        value["regions_by_standard"] = json!(super::regions::regions_by_standard(&standards));
        value["standards"] = json!(standards);
        if let Some(options) = &facts.options {
            value["options"] = options.clone();
        }
    }
    value
}

/// What the lists answer about a component from its design, for a library's
/// index to be checked against the designs (mitcad#6102): the component
/// with its table, options and parts, its entry in the installed libraries
/// and its rows' part numbers.
pub(super) fn answers(
    manifest: &Manifest,
    component: &ManifestComponent,
    read: &DesignRead,
) -> (
    Value,
    mitcad_model::library::InstalledComponent,
    BTreeMap<String, String>,
) {
    let facts = DesignFacts::of(component, read);
    (
        // Of the design alone, without the user's part numbers and the
        // curated groups.
        component_json(
            manifest,
            component,
            &Placement::default(),
            Some(&facts),
            &OwnArticles::default(),
        ),
        facts.installed.clone(),
        facts.part_numbers(),
    )
}

/// A component cut to length's design with its length an option, when the
/// design has none for it (mitcad#4462: a library version written before
/// its parts cut to length had the option); None for any other component
/// or design.
fn lengthened_state(
    read: &DesignRead,
    component: &ManifestComponent,
) -> Option<mitcad_model::DocState> {
    CutLength::of(component.build.as_ref())?;
    part_options::with_cut_length_option(read.state()?, component.build.as_ref())
}

/// A component's design as its options are read: with the length option of
/// a part cut to length ([`lengthened_state`]), else as it is.
pub(super) fn options_state<'a>(
    state: &'a mitcad_model::DocState,
    component: &ManifestComponent,
) -> Cow<'a, mitcad_model::DocState> {
    part_options::with_cut_length_option(state, component.build.as_ref())
        .map_or(Cow::Borrowed(state), Cow::Owned)
}

/// The component libraries on this computer, each at its newest version,
/// with their components (mitcad#2691): what the model's resolver lists
/// (`LinkResolver::installed_libraries`) for the `installed_libraries`
/// query. Read from the clones the pickers read, never fetched; a clone
/// that is no library, or whose manifest cannot be read or has errors, is
/// left out.
pub(crate) fn installed_libraries(
    cache: &LibraryCache,
) -> Vec<mitcad_model::library::InstalledLibrary> {
    let mut out = Vec::new();
    for repo in cache.clones_read(&[]).read {
        let Ok(Some(head)) = repo.head() else {
            continue;
        };
        if repo.kind(head) != RepoKind::Library {
            continue;
        }
        let Ok(Some(used)) = repo.used() else {
            continue;
        };
        let version = &used.version;
        let Ok(commit) = repo.resolve(&version.rev) else {
            continue;
        };
        // A manifest with errors is not read for an insert either.
        let Ok(manifest) = repo.manifest(commit) else {
            continue;
        };
        if !manifest.problems().is_ok() {
            continue;
        }
        let designs = Designs::new(&repo, commit);
        let components = manifest
            .components
            .iter()
            .map(|component| match designs.facts(component) {
                Some(facts) => facts.installed.clone(),
                None => installed_component(component, None),
            })
            .collect();
        out.push(mitcad_model::library::InstalledLibrary {
            id: manifest.id.clone(),
            name: manifest.name.clone(),
            url: crate::remote::redact(&repo.url().unwrap_or_default()),
            rev: commit.to_string(),
            label: version.label.clone(),
            license: manifest.license.clone().unwrap_or_default(),
            access: repo.access_of(&version.label, manifest.license.as_deref()),
            needs_mitcad: used.needs.as_ref().map(model_needs),
            newer_needs_mitcad: used.newer.as_ref().map(model_needs),
            components,
        });
    }
    out
}

/// What a version needs as the model's resolver tells it.
fn model_needs(needs: &NeedsMitcad) -> mitcad_model::library::LibraryNeedsMitcad {
    mitcad_model::library::LibraryNeedsMitcad {
        library: needs.library.clone(),
        mitcad: needs.mitcad.clone(),
    }
}

/// A component of an installed library with its design's options, rows,
/// default row and published parameters; a design that cannot be read
/// has none.
fn installed_component(
    component: &ManifestComponent,
    read: Option<&DesignRead>,
) -> mitcad_model::library::InstalledComponent {
    let mut out = mitcad_model::library::InstalledComponent {
        id: component.id.clone(),
        name: component.name.clone(),
        category: component.home_category().to_owned(),
        threads: read
            .and_then(DesignRead::threads)
            .map(|threads| threads.any),
        ..Default::default()
    };
    if let Some(state) = read.and_then(DesignRead::state) {
        let state = options_state(state, component);
        let table = &state.configurations;
        out.options = table.options.clone();
        out.rows = table.rows.iter().map(|row| row.name.clone()).collect();
        out.default_row = table.default_row().map(|row| row.name.clone());
        let of_rows = component.rows.values().flat_map(|row| &row.standards);
        out.fastener = mitcad_model::fasteners::Fastener::of(
            [&component.standard]
                .into_iter()
                .chain(of_rows)
                .map(String::as_str),
            &state,
        );
        let form = state.form();
        published_names(&form.fields, &form.sections, &mut out.published);
    }
    out
}

/// The names of a form's fields, its sections' in order.
fn published_names(
    fields: &[mitcad_model::FormField],
    sections: &[mitcad_model::FormSection],
    out: &mut Vec<String>,
) {
    out.extend(fields.iter().map(|field| field.name.clone()));
    for section in sections {
        published_names(&section.fields, &section.sections, out);
    }
}

/// The pattern a library component's designation follows, with its rows'
/// standards (mitcad#949) and the standard asked for (`chosen`; empty:
/// each row's first).
fn naming<'a>(
    component: &'a ManifestComponent,
    rows: &'a BTreeMap<String, mitcad_model::library::LibraryRow>,
    chosen: &'a str,
) -> Naming<'a> {
    Naming {
        pattern: &component.designation,
        standard: &component.standard,
        name: &component.name,
        fallback: if component.standard.trim().is_empty() {
            "{name} {config}"
        } else {
            "{standard} {config}"
        },
        rows: Some(rows),
        chosen,
    }
}

/// `library_configure` (mitcad#801): the `configure` query's answer
/// (`options` with their allowed values and `restricted_by`, `row`,
/// `designation_values`, `designation`, `moves`, `refused`, `problems`) on
/// a library component's design in the row `config` (its default row
/// when left out) with `values` tried ({option: a text option's text, a
/// number in mm or rad, or a constant expression}): what Insert from
/// Library and the BUILD pickers show before the part is inserted. The
/// values tried are not moved; one that breaks a rule is `refused`, and
/// the later options move.
fn configure(cache: &LibraryCache, command: &Value) -> Result<Value, VcsError> {
    let repo = repo_of(cache, command)?;
    let commit = commit_of(&repo, command)?;
    let manifest = repo.manifest(commit)?;
    let id = text(command, "component")?;
    let component = manifest
        .component(id)
        .ok_or_else(|| VcsError::NotFound(format!("{} has no component {id}", manifest.id)))?;
    let designs = Designs::new(&repo, commit);
    let mut read = designs.state(component, false);
    // The index says whether the design has threads (mitcad#6716), unless
    // that follows its options or the index does not keep it.
    let indexed = read
        .as_ref()
        .filter(|read| !read.whole)
        .map(|read| read.threads.filter(|threads| !threads.conditional));
    if indexed == Some(None)
        && let Some(whole) = designs.state(component, true)
    {
        read = Some(whole);
    }
    let read = read.ok_or_else(|| invalid(format!("the design of {id} cannot be read")))?;
    let state = options_state(&read.state, component);
    let mut values = Vec::new();
    if let Some(given) = command.get("values").and_then(Value::as_object) {
        for (name, value) in given {
            let value = part_options::command_value(&state.parameters, name, value)
                .map_err(|e| invalid(format!("{id}: {e}")))?;
            values.push((name.clone(), value));
        }
    }
    let pinned: BTreeSet<String> = values.iter().map(|(name, _)| name.clone()).collect();
    // The standard the Standard filter asks for (mitcad#949).
    let chosen = optional(command, "standard").unwrap_or("");
    let rows = manifest.named_rows(component);
    let mut answer = part_options::configure_json(
        &state,
        &component.name,
        optional(command, "config"),
        &values,
        &pinned,
        &BTreeMap::new(),
        Some(&naming(component, &rows, chosen)),
    )
    .map_err(|e| invalid(format!("{id}: {e}")))?;
    if let Some(Some(threads)) = indexed {
        let threads = DesignThreads {
            any: threads.any,
            choice: threads.choice,
        };
        answer["threads"] = json!(threads.any);
        answer["modeled_threads"] = threads.choice_json(false);
    }
    answer["component"] = json!(component.id);
    answer["library"] = json!(manifest.id);
    answer["rev"] = json!(commit.to_string());
    answer["needs_mitcad"] = needs_json(repo.needs(commit).as_ref());
    // The rows with their option values, standards and suppliers'
    // articles (mitcad#949), the user's own part numbers first
    // (mitcad#6168): what the Standard and Supplier filters narrow the
    // choosers to; the combination's row's standard and articles.
    let own = OwnArticles::of(&designs, &manifest, component);
    let table = &state.configurations;
    answer["rows"] = Value::Array(
        table
            .rows
            .iter()
            .map(|r| {
                let block = rows.get(&r.name);
                json!({
                    "name": r.name,
                    "select": table.row_option_texts(r),
                    "standards": block.map(|b| b.standards.clone()).unwrap_or_default(),
                    "supplier_parts": own.row(
                        &r.name,
                        block.map(|b| b.supplier_parts.clone()).unwrap_or_default(),
                    ),
                })
            })
            .collect(),
    );
    let row = answer["row"].as_str().map(str::to_owned);
    let block = row.as_deref().and_then(|name| rows.get(name));
    answer["standard"] = json!(block.and_then(|b| b.named_standard(chosen)));
    let designation = answer["designation"].as_str().unwrap_or("").to_owned();
    answer["supplier_parts"] = json!(own.combination(
        row.as_deref(),
        &designation,
        block.map(|b| b.supplier_parts.clone()).unwrap_or_default(),
    ));
    Ok(answer)
}

/// `library_show`: a library at a version (its manifest, components with
/// their tables, versions), or a tutorials repository's tutorials. With
/// `component` (mitcad#7269) only that one of the components, and only its
/// design is read: none for an id the version does not have, so that with
/// an empty one the library and its versions are answered alone. With
/// `manifest_components` false the manifest comes without its own list of
/// them, which is most of a large library's answer. With `read_designs`
/// false no design is read: a component whose design is neither kept nor in
/// the index is answered as `library_search` gives it.
fn show(cache: &LibraryCache, command: &Value) -> Result<Value, VcsError> {
    let repo = repo_of(cache, command)?;
    let commit = commit_of(&repo, command)?;
    let versions = repo.versions()?;
    let base = json!({
        "dir": repo.dir().to_string_lossy(),
        "url": repo.url(),
        "rev": commit.to_string(),
        "labels": repo.labels(commit)?,
        "time": repo.version(commit, "", false)?.time,
        "versions": versions_json(Some(&repo), &versions),
    });
    let mut value = base;
    match repo.kind(commit) {
        RepoKind::Library => {
            // Of the version shown (mitcad#7272), also one asked for; a
            // newer one that waits only beside the one used here.
            let used = repo.used_of(&versions);
            value["needs_mitcad"] = needs_json(repo.needs(commit).as_ref());
            value["newer_needs_mitcad"] = newer_json(
                used.as_ref()
                    .filter(|used| used.version.rev == commit)
                    .and_then(|used| used.newer.as_ref()),
            );
            let mut notes = Vec::new();
            add_note(&mut notes, &repo, commit);
            value["notes"] = json!(notes);
            let manifest = repo.manifest(commit)?;
            let designs = if command["read_designs"] == false {
                Designs::kept_only(&repo, commit)
            } else {
                Designs::new(&repo, commit)
            };
            let rev = commit.to_string();
            let label = versions
                .iter()
                .find(|v| v.rev == rev)
                .map_or("", |v| v.label.as_str());
            value["access"] = access_json(&repo.access_of(label, manifest.license.as_deref()));
            value["kind"] = json!("library");
            value["problems"] = json!(manifest.problems());
            let placement = repo.placement();
            let only = command.get("component").and_then(Value::as_str);
            value["components"] = Value::Array(
                manifest
                    .components
                    .iter()
                    .filter(|c| only.is_none_or(|id| c.id == id))
                    .map(|c| {
                        // First: the user's part numbers are matched by
                        // the sizes read with it.
                        let facts = designs.facts(c);
                        let own = OwnArticles::of(&designs, &manifest, c);
                        component_json(&manifest, c, &placement, facts.as_deref(), &own)
                    })
                    .collect(),
            );
            value["manifest"] = if command["manifest_components"] == false {
                manifest_head(&manifest)
            } else {
                json!(**manifest)
            };
        }
        RepoKind::Tutorials => {
            let (tutorials, entries, problems) = repo.tutorials(commit)?;
            value["kind"] = json!("tutorials");
            value["name"] = json!(tutorials.name);
            value["description"] = json!(tutorials.description);
            value["tutorials"] = json!(entries);
            value["problems"] = json!({"errors": [], "warnings": problems});
        }
        RepoKind::Unknown => {
            return Err(VcsError::File(
                "the repository is not a MitCad library at that version".to_owned(),
            ));
        }
    }
    Ok(value)
}

/// A library's manifest as JSON without its components.
fn manifest_head(manifest: &Manifest) -> Value {
    let head = Manifest {
        format: manifest.format.clone(),
        version: manifest.version,
        id: manifest.id.clone(),
        name: manifest.name.clone(),
        description: manifest.description.clone(),
        library_version: manifest.library_version.clone(),
        license: manifest.license.clone(),
        authors: manifest.authors.clone(),
        homepage: manifest.homepage.clone(),
        sources: manifest.sources.clone(),
        min_mitcad: manifest.min_mitcad.clone(),
        units: manifest.units.clone(),
        categories: manifest.categories.clone(),
        components: Vec::new(),
        materials: manifest.materials.clone(),
        printers: manifest.printers.clone(),
        processes: manifest.processes.clone(),
        suppliers: manifest.suppliers.clone(),
        replaces: manifest.replaces.clone(),
        non_printable: manifest.non_printable,
        not_sectioned: manifest.not_sectioned,
        connections: manifest.connections.clone(),
    };
    let mut head = json!(head);
    if let Some(fields) = head.as_object_mut() {
        fields.remove("components");
    }
    head
}

/// The licences a search lets through: None for any.
fn license_filter(command: &Value) -> Option<BTreeSet<String>> {
    let list = command.get("licenses")?.as_array()?;
    Some(
        list.iter()
            .filter_map(Value::as_str)
            .map(|l| l.trim().to_ascii_lowercase())
            .collect(),
    )
}

fn license_passes(
    license: Option<&str>,
    filter: &Option<BTreeSet<String>>,
    unlicensed: bool,
) -> bool {
    match license.map(str::trim).filter(|l| !l.is_empty()) {
        None => unlicensed,
        Some(license) => filter
            .as_ref()
            .is_none_or(|set| set.contains(&license.to_ascii_lowercase())),
    }
}

/// The libraries a command limits itself to (`libraries`: ids or URLs).
fn libraries_filter(command: &Value) -> Option<BTreeSet<String>> {
    command.get("libraries").and_then(Value::as_array).map(|a| {
        a.iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    })
}

/// What a command asks of BUILD parts: `role`, `system` (`{"type",
/// "slot", "grid"}` or `B/8/30`), a linear part's `kind` and `size`.
fn picker_fields(command: &Value) -> Result<Picker<'_>, VcsError> {
    Ok(Picker {
        role: optional(command, "role"),
        system: command
            .get("system")
            .filter(|v| !v.is_null())
            .map(System::from_value)
            .transpose()
            .map_err(invalid)?,
        kind: optional(command, "kind"),
        size: command.get("size").filter(|v| !v.is_null()),
        mount: optional(command, "mount"),
    })
}

/// The words of the names of a component's groups, by its categories: a
/// library has few of them, and the curators may move them (mitcad#6930), so
/// they are made for each search.
#[derive(Default)]
struct GroupWords(BTreeMap<Vec<String>, Vec<Word>>);

impl GroupWords {
    fn add(&mut self, manifest: &Manifest, placement: &Placement, c: &ManifestComponent) {
        self.0.entry(Self::key(c)).or_insert_with(|| {
            let groups = placement.component_groups(manifest, c);
            let names = groups.iter().flat_map(|group| &group.names);
            names.flat_map(|name| words_of(name)).collect()
        });
    }

    fn of(&self, c: &ManifestComponent) -> &[Word] {
        self.0
            .get(&Self::key(c))
            .map(Vec::as_slice)
            .unwrap_or_default()
    }

    fn key(c: &ManifestComponent) -> Vec<String> {
        c.category_ids().into_iter().map(str::to_owned).collect()
    }
}

/// How a search found a component, beside its fields (mitcad#7929).
fn add_found(item: &mut Value, found: &Found) {
    item["match"] = json!(found.tier);
    if !found.rows.is_empty() {
        item["found_rows"] = json!(found.rows);
    }
}

/// A version's access level as the answers give it (mitcad#6093):
/// `everyone`, `pro` or `enterprise`, null when it is not known.
fn access_json(access: &str) -> Value {
    if access.is_empty() {
        Value::Null
    } else {
        json!(access)
    }
}

/// The library a found component is of: its address, the version read with
/// its access level, and its curated placement.
struct FoundIn<'a> {
    url: &'a str,
    /// What the version read needs, and a newer one (mitcad#7272).
    used: &'a UsedVersion,
    version: &'a LibraryVersion,
    access: &'a str,
    placement: &'a Placement,
}

/// A found component with its library's fields; with its design (`facts`),
/// its configuration table (`configurations`) as `library_show` gives it.
fn found_json(
    manifest: &Manifest,
    c: &ManifestComponent,
    library: &FoundIn<'_>,
    facts: Option<&DesignFacts>,
    own: &OwnArticles,
) -> Value {
    let mut item = component_json(manifest, c, library.placement, facts, own);
    item["access"] = access_json(library.access);
    item["library"] = json!(manifest.id);
    item["library_name"] = json!(manifest.name);
    item["url"] = json!(library.url);
    item["rev"] = json!(library.version.rev);
    item["version"] = json!(library.version.text());
    item["authors"] = json!(manifest.authors);
    add_needs(&mut item, Some(library.used));
    item
}

/// Whether a component has `number` as its part number, one of its rows'
/// or one of its rows' suppliers' articles (mitcad#949; compared without
/// case), the user's own among them (mitcad#6168).
fn has_part_number(
    designs: &Designs<'_>,
    manifest: &Manifest,
    c: &ManifestComponent,
    number: &str,
) -> bool {
    let same = |other: &str| other.trim().eq_ignore_ascii_case(number.trim());
    same(&c.part_number)
        || c.rows
            .values()
            .any(|row| row.supplier_parts.iter().any(|p| same(&p.part_number)))
        || OwnArticles::of(designs, manifest, c).has_part_number(number)
        || designs.facts(c).is_some_and(|facts| {
            let mut numbers = facts.rows.iter().filter_map(|row| row.part_number.as_ref());
            numbers.any(|n| same(n))
        })
}

/// Whether a component is sold by `supplier`: its own `supplier`, or a
/// supplier with articles on its rows (mitcad#949) or of the user's own
/// list (mitcad#6168), by id or name (compared without case).
fn has_supplier(
    designs: &Designs<'_>,
    manifest: &Manifest,
    c: &ManifestComponent,
    supplier: &str,
) -> bool {
    let same = |other: &str| other.trim().eq_ignore_ascii_case(supplier.trim());
    same(&c.supplier)
        || c.row_suppliers(&manifest.suppliers)
            .iter()
            .any(|s| same(&s.id) || same(&s.name))
        || OwnArticles::of(designs, manifest, c).has_supplier(supplier)
}

/// The clones a picker or the search read and those left out
/// (mitcad#1436), for the log: `read` (`dir`, `url`), `left_out` (`dir`,
/// `url`, `reason`, `text`).
fn clones_json(clones: &ClonesRead) -> Value {
    let read: Vec<Value> = clones
        .read
        .iter()
        .map(|repo| json!({"dir": repo.dir().to_string_lossy(), "url": repo.url()}))
        .collect();
    let left_out: Vec<Value> = clones
        .left_out
        .iter()
        .map(|clone| {
            json!({
                "dir": clone.dir.to_string_lossy(),
                "url": clone.url,
                "reason": clone.reason,
                "text": format!("{} ({}) left out: {}", clone.url, clone.dir.display(), clone.reason),
            })
        })
        .collect();
    json!({"read": read, "left_out": left_out})
}

/// The `sources` of a command as written (the enabled sources' URLs).
fn sources_of(command: &Value) -> Option<Vec<String>> {
    command.get("sources").and_then(Value::as_array).map(|a| {
        a.iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    })
}

/// A library fetched here, at its newest version.
struct Fetched {
    repo: LibraryRepo,
    url: String,
    used: UsedVersion,
    commit: ObjectId,
    manifest: Arc<KeptManifest>,
}

/// Why a library is not listed (mitcad#949): a clone whose repository an
/// enabled source has (after redirects: the source's clone has its
/// commits) or whose id a fetched library replaces. Its line `<id> left
/// out: same repository as <source>`.
fn left_out_json(id: &str, url: &str, why: &str) -> Value {
    json!({"id": id, "url": url, "reason": why, "text": format!("{id} left out: {why}")})
}

/// What leaves the fetched library `f` out (mitcad#949): another fetched
/// library that replaces its id, or, when it is no enabled source, an
/// enabled source whose clone has its newest commit.
fn fetched_left_out(
    f: &Fetched,
    all: &[Fetched],
    is_source: &dyn Fn(&str) -> bool,
) -> Option<String> {
    for other in all {
        if std::ptr::eq(other, f) || other.manifest.id == f.manifest.id {
            continue;
        }
        if other
            .manifest
            .replaces
            .iter()
            .any(|id| id == &f.manifest.id)
        {
            return Some(format!(
                "superseded by {} ({})",
                other.manifest.id, other.url
            ));
        }
    }
    if is_source(&f.url) {
        return None;
    }
    all.iter()
        .filter(|other| !std::ptr::eq(*other, f) && is_source(&other.url))
        .find(|other| {
            repository_key(&other.url) == repository_key(&f.url) || other.repo.contains(f.commit)
        })
        .map(|other| format!("same repository as {}", other.url))
}

/// `library_search`: the components of every fetched library (at its
/// newest version), by words, licence and category; BUILD parts also by
/// `role`, `system`, `supplier` and `part_number`. Items without a licence
/// only with `unlicensed`. With `sources` (the enabled sources' URLs), a
/// clone that is the same repository as a source's under another id, or
/// whose id a fetched library `replaces`, is left out (`left_out`,
/// mitcad#949). The designs are read only for the user's own part numbers
/// and for `part_number`; with `read_designs` false (mitcad#7269) not for
/// those either: what is kept and the indexes answer, and `designs_unread`
/// tells whether a design that is in neither was left out.
/// The words are searched as [`super::search`] says, the best match first;
/// without words the libraries' own order holds. With `language` they may be
/// words of that language too (mitcad#7930, [`super::own_words`]).
fn search_libraries(cache: &LibraryCache, command: &Value) -> Result<Value, VcsError> {
    let text = optional(command, "text").unwrap_or("");
    let searched = !text.trim().is_empty();
    let language = search::language_of(command);
    let filter = license_filter(command);
    let unlicensed = command
        .get("unlicensed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let category = optional(command, "category");
    let only = libraries_filter(command);
    let picker = picker_fields(command)?;
    let supplier = optional(command, "supplier");
    let part_number = optional(command, "part_number");
    let written = sources_of(command);
    let sources: Option<Vec<String>> = written.as_ref().map(|list| {
        list.iter()
            .map(String::as_str)
            .map(repository_key)
            .collect()
    });
    let is_source = |url: &str| {
        sources
            .as_ref()
            .is_none_or(|list| list.contains(&repository_key(url)))
    };
    let build_only = !picker.is_empty();
    let mut fetched: Vec<Fetched> = Vec::new();
    let mut notes = Vec::new();
    // One clone per repository, removed sources' left out (mitcad#1436).
    let clones = cache.clones_read(written.as_deref().unwrap_or(&[]));
    let clones_read = clones_json(&clones);
    for repo in clones.read {
        let Ok(Some(head)) = repo.head() else {
            continue;
        };
        let url = repo.url().unwrap_or_default();
        if repo.kind(head) != RepoKind::Library {
            continue;
        }
        let Some(used) = repo.used()? else {
            continue;
        };
        let commit = repo.resolve(&used.version.rev)?;
        add_note(&mut notes, &repo, commit);
        let Ok(manifest) = repo.manifest(commit) else {
            continue;
        };
        fetched.push(Fetched {
            repo,
            url,
            used,
            commit,
            manifest,
        });
    }
    let mut components = Vec::new();
    let mut left_out = Vec::new();
    let mut hidden = 0;
    let read_designs = command["read_designs"] != false;
    struct Listed<'a> {
        library: &'a Fetched,
        designs: Designs<'a>,
        access: String,
        placement: Placement,
        texts: Arc<Vec<Texts>>,
        groups: GroupWords,
    }
    let mut listed: Vec<Listed<'_>> = Vec::new();
    // Each library's components that pass what is asked beside the words, by
    // their places.
    let mut candidates: Vec<(usize, usize)> = Vec::new();
    for f in &fetched {
        if let Some(why) = fetched_left_out(f, &fetched, &is_source) {
            left_out.push(left_out_json(&f.manifest.id, &f.url, &why));
            continue;
        }
        let (repo, manifest) = (&f.repo, &f.manifest);
        if only
            .as_ref()
            .is_some_and(|set| !set.contains(&manifest.id) && !set.contains(&f.url))
        {
            continue;
        }
        let designs = if read_designs {
            Designs::new(repo, f.commit)
        } else {
            Designs::kept_only(repo, f.commit)
        };
        let placement = repo.placement();
        let mut groups = GroupWords::default();
        for (at, c) in manifest.components.iter().enumerate() {
            if category.is_some_and(|wanted| !c.in_category(wanted)) {
                continue;
            }
            if build_only && !matches!(build::fit_picker(c, &picker), Fit::Fits(_)) {
                continue;
            }
            if supplier.is_some_and(|s| !has_supplier(&designs, manifest, c, s)) {
                continue;
            }
            if searched {
                groups.add(manifest, &placement, c);
            }
            candidates.push((listed.len(), at));
        }
        listed.push(Listed {
            library: f,
            access: repo.access_of(&f.used.version.label, manifest.license.as_deref()),
            texts: if searched {
                designs.texts(manifest)
            } else {
                Arc::default()
            },
            designs,
            placement,
            groups,
        });
    }
    let results = if searched {
        let items: Vec<Item<'_>> = candidates
            .iter()
            .map(|(library, at)| {
                let one = &listed[*library];
                Item {
                    texts: &one.texts[*at],
                    groups: one.groups.of(&one.library.manifest.components[*at]),
                    found: false,
                }
            })
            .collect();
        Some(search::search(
            text,
            &items,
            command["correct"] != false,
            language,
        ))
    } else {
        None
    };
    let order: Vec<(usize, Option<&Found>)> = match &results {
        Some(results) => results.found.iter().map(|f| (f.at, Some(f))).collect(),
        None => (0..candidates.len()).map(|at| (at, None)).collect(),
    };
    for (at, found) in order {
        let (library, at) = candidates[at];
        let one = &listed[library];
        let manifest = &one.library.manifest;
        let c = &manifest.components[at];
        if part_number.is_some_and(|n| !has_part_number(&one.designs, manifest, c, n)) {
            continue;
        }
        let license = manifest.license_of(c);
        if !license_passes(license.as_deref(), &filter, unlicensed) {
            hidden += 1;
            continue;
        }
        let library = FoundIn {
            url: &one.library.url,
            used: &one.library.used,
            version: &one.library.used.version,
            access: &one.access,
            placement: &one.placement,
        };
        let own = OwnArticles::of(&one.designs, manifest, c);
        let mut item = found_json(manifest, c, &library, None, &own);
        if let Some(found) = found {
            add_found(&mut item, found);
        }
        components.push(item);
    }
    let designs_unread = listed.iter().any(|one| one.designs.any_unread());
    let mut answer = json!({"components": components, "hidden": hidden, "left_out": left_out,
                            "clones": clones_read, "notes": notes});
    if !read_designs {
        answer["designs_unread"] = json!(designs_unread);
    }
    if let Some(results) = &results {
        results.add_to(&mut answer, text, language);
    }
    Ok(answer)
}

/// `library_build_candidates` (mitcad#375): the BUILD parts of the fetched
/// libraries (at their newest versions) that fit a junction of two
/// profiles (a connector's `junctions`, `systems` and `space` against the
/// junction's), or a picker's `role`, `system`, `kind` and `size`; best first, and apart
/// the parts that nearly fit with the reason. For a
/// junction also the ways of joining profiles the libraries list
/// (mitcad#7472), `connections` and `refused_connections`. A clone that
/// cannot be read is in `unread` with why.
fn build_candidates(cache: &LibraryCache, command: &Value) -> Result<Value, VcsError> {
    let junction = command.get("junction").filter(|j| j.is_object());
    let picker = picker_fields(command)?;
    if junction.is_none() && picker.role.is_none() {
        return Err(invalid(
            "library_build_candidates needs a junction, or a role (and a system, kind or size)              for a picker",
        ));
    }
    let text = optional(command, "text").unwrap_or("");
    let searched = !text.trim().is_empty();
    let language = search::language_of(command);
    let filter = license_filter(command);
    let unlicensed = command
        .get("unlicensed")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let only = libraries_filter(command);
    // By how good a match to the words is (mitcad#7929), then by the fit.
    let mut fits: Vec<(u8, u32, String, Value)> = Vec::new();
    let mut refused = Vec::new();
    let mut joining: Vec<Value> = Vec::new();
    let mut refused_joining: Vec<Value> = Vec::new();
    let mut hidden = 0;
    let mut notes = Vec::new();
    // One clone per repository, removed sources' left out (mitcad#1436).
    let clones = cache.clones_read(sources_of(command).as_deref().unwrap_or(&[]));
    let clones_read = clones_json(&clones);
    // One that cannot be read hides nothing of the others, and is told.
    let mut unread: Vec<Value> = clones
        .unread
        .iter()
        .map(|clone| unread_json(&clone.dir, &clone.url, &clone.reason))
        .collect();
    for repo in clones.read {
        let (used, commit, manifest) = match read_library(&repo) {
            Ok(Some(library)) => library,
            Ok(None) => continue,
            Err(why) => {
                unread.push(why);
                continue;
            }
        };
        let version = &used.version;
        add_note(&mut notes, &repo, commit);
        let url = repo.url().unwrap_or_default();
        let access = repo.access_of(&version.label, manifest.license.as_deref());
        if only
            .as_ref()
            .is_some_and(|set| !set.contains(&manifest.id) && !set.contains(&url))
        {
            continue;
        }
        let designs = Designs::new(&repo, commit);
        let placement = repo.placement();
        let library = FoundIn {
            url: &url,
            used: &used,
            version,
            access: &access,
            placement: &placement,
        };
        if let Some(junction) = junction {
            for entry in &manifest.connections {
                let field = |key: &str| entry[key].as_str().unwrap_or_default();
                let texts = Texts::of(&Fields {
                    name: field("name"),
                    id: field("id"),
                    other: vec![
                        field("description"),
                        field("supplier"),
                        manifest.name.as_str(),
                        manifest.id.as_str(),
                    ],
                    ..Fields::default()
                });
                let item = Item {
                    texts: &texts,
                    groups: &[],
                    found: false,
                };
                if searched
                    && search::search(text, &[item], false, language)
                        .found
                        .is_empty()
                {
                    continue;
                }
                let mut fit = super::connections::fit(entry, junction);
                let needs = match fit {
                    Fit::Fits(_) => used.needs.as_ref(),
                    _ => None,
                };
                if let Some(needs) = needs {
                    fit = Fit::Near(needs.reason());
                }
                let mut item = json!({
                    "id": field("id"), "name": field("name"),
                    "description": field("description"), "supplier": field("supplier"),
                    "preview": field("preview"), "library": manifest.id,
                    "library_name": manifest.name, "url": url, "rev": version.rev,
                    "version": version.text(), "connection": true,
                    "mountable": entry["mountable"] == true,
                    "part": entry["part"],
                    // Whether its other way round is another one: a hole
                    // across the profile, from its other side.
                    "flips": entry["machining"].as_array().is_some_and(|list| {
                        list.iter().any(|m| m["frame"] == "side")
                    }),
                });
                match fit {
                    Fit::Fits(_) => joining.push(item),
                    Fit::Near(reason) => {
                        item["reason"] = json!(reason);
                        if let Some(needs) = needs {
                            item["needs_mitcad"] = needs.json();
                        }
                        refused_joining.push(item);
                    }
                    Fit::No => {}
                }
            }
        }
        // How good a match each component is, by its place; none without words.
        let mut tiers: BTreeMap<usize, u8> = BTreeMap::new();
        if searched {
            let texts = designs.texts(&manifest);
            let mut groups = GroupWords::default();
            for c in &manifest.components {
                groups.add(&manifest, &placement, c);
            }
            let items: Vec<Item<'_>> = texts
                .iter()
                .zip(&manifest.components)
                .map(|(texts, c)| Item {
                    texts,
                    groups: groups.of(c),
                    found: false,
                })
                .collect();
            let results = search::search(text, &items, false, language);
            tiers.extend(results.found.iter().map(|found| (found.at, found.tier)));
        }
        for (at, c) in manifest.components.iter().enumerate() {
            let tier = tiers.get(&at).copied();
            let fit = match junction {
                Some(junction) => build::fit_junction(c, junction),
                None => build::fit_picker(c, &picker),
            };
            if fit == Fit::No || (searched && tier.is_none()) {
                continue;
            }
            if !license_passes(manifest.license_of(c).as_deref(), &filter, unlicensed) {
                hidden += 1;
                continue;
            }
            // It fits, but its library needs a newer MitCad (mitcad#7272): a
            // greyed row with that reason.
            if let (Fit::Fits(_), Some(needs)) = (&fit, &used.needs) {
                refused.push(json!({
                    "id": c.id,
                    "name": c.name,
                    "library": manifest.id,
                    "reason": needs.reason(),
                    "needs_mitcad": needs.json(),
                    "unit_system": manifest.unit_system_of(c),
                    "standards_regions": c.regions(),
                }));
                continue;
            }
            match fit {
                Fit::Fits(score) => {
                    // With its rows: every row a part of the picker (mitcad#484).
                    let facts = designs.facts(c);
                    let own = OwnArticles::of(&designs, &manifest, c);
                    fits.push((
                        tier.unwrap_or(0),
                        score,
                        c.name.to_lowercase(),
                        found_json(&manifest, c, &library, facts.as_deref(), &own),
                    ));
                }
                // A greyed row: which part, and why.
                Fit::Near(reason) => refused.push(json!({
                    "id": c.id,
                    "name": c.name,
                    "library": manifest.id,
                    "reason": reason,
                    "unit_system": manifest.unit_system_of(c),
                    "standards_regions": c.regions(),
                })),
                Fit::No => {}
            }
        }
    }
    fits.sort_by(|a, b| {
        let by_fit = b.1.cmp(&a.1).then_with(|| a.2.cmp(&b.2));
        a.0.cmp(&b.0).then(by_fit)
    });
    Ok(json!({
        "components": fits.into_iter().map(|(_, _, _, item)| item).collect::<Vec<_>>(),
        "refused": refused,
        "connections": joining,
        "refused_connections": refused_joining,
        "hidden": hidden,
        "clones": clones_read,
        "notes": notes,
        "unread": unread,
    }))
}

/// [`read_library`]'s answer: the version used, its commit and manifest.
type LibraryRead = Result<Option<(UsedVersion, ObjectId, Arc<KeptManifest>)>, Value>;

/// The library in a clone, at the version it is used at; None for a clone
/// of something else. The error is the clone's entry in the `unread` of
/// `library_build_candidates`.
fn read_library(repo: &LibraryRepo) -> LibraryRead {
    let unread = |reason: &str| unread_json(repo.dir(), &repo.url().unwrap_or_default(), reason);
    let failed = |e: VcsError| unread(&e.to_string());
    let Some(head) = repo.head().map_err(failed)? else {
        return Ok(None);
    };
    // Not `kind`: it takes a commit that cannot be read for one of something
    // else.
    if repo
        .blob_id(head, LIBRARY_MANIFEST)
        .map_err(failed)?
        .is_none()
    {
        return Ok(None);
    }
    let Some(used) = repo.used().map_err(failed)? else {
        return Ok(None);
    };
    let commit = repo.resolve(&used.version.rev).map_err(failed)?;
    let error = match repo.manifest(commit) {
        Ok(manifest) => return Ok(Some((used, commit, manifest))),
        Err(e) => e,
    };
    let Some(needs) = &used.needs else {
        return Err(failed(error));
    };
    // Written for a newer MitCad (mitcad#7272): that is why.
    let mut entry = unread(&needs.reason());
    entry["needs_mitcad"] = needs.json();
    Err(entry)
}

/// A clone that could not be read, for the user: `url` ("" when not even
/// that is known), `dir` and the `reason`.
fn unread_json(dir: &Path, url: &str, reason: &str) -> Value {
    json!({
        "url": crate::remote::redact(url),
        "dir": dir.to_string_lossy(),
        "reason": reason,
    })
}

/// The Build parts of `role` made for `system` in the fetched libraries
/// at their newest versions (`LinkResolver::build_parts`, mitcad#4374:
/// Mount Component's slot nut), as `library_build_candidates` picks them
/// for a picker: best first, then by name; each with its design's rows.
/// Read from the clones the pickers read, never fetched; a part made for
/// no system is left out when a system is asked for.
pub(crate) fn build_parts(
    cache: &LibraryCache,
    role: &str,
    system: Option<&mitcad_model::build::System>,
) -> Result<Vec<mitcad_model::library::LibraryBuildPart>, String> {
    let wanted = system.map(|s| System {
        kind: s.kind.trim().to_ascii_uppercase(),
        slot: s.slot,
        grid: s.grid,
    });
    let picker = Picker {
        role: Some(role),
        system: wanted.clone(),
        kind: None,
        size: None,
        mount: None,
    };
    let mut fits: Vec<(u32, String, mitcad_model::library::LibraryBuildPart)> = Vec::new();
    for repo in cache.clones_read(&[]).read {
        let Ok(Some(head)) = repo.head() else {
            continue;
        };
        if repo.kind(head) != RepoKind::Library {
            continue;
        }
        // Chosen without asking: only of a version that this MitCad can use
        // (mitcad#7272).
        let Ok(Some(used)) = repo.used() else {
            continue;
        };
        if used.needs.is_some() {
            continue;
        }
        let Ok(commit) = repo.resolve(&used.version.rev) else {
            continue;
        };
        let Ok(manifest) = repo.manifest(commit) else {
            continue;
        };
        let url = repo.url().unwrap_or_default();
        let designs = Designs::new(&repo, commit);
        for c in &manifest.components {
            let Fit::Fits(score) = build::fit_picker(c, &picker) else {
                continue;
            };
            if wanted.is_some()
                && build::BuildPart::of(c).is_none_or(|part| part.systems().is_empty())
            {
                continue;
            }
            let rows = designs
                .facts(c)
                .map(|facts| facts.row_names.clone())
                .unwrap_or_default();
            fits.push((
                score,
                c.name.to_lowercase(),
                mitcad_model::library::LibraryBuildPart {
                    library: manifest.id.clone(),
                    url: url.clone(),
                    rev: commit.to_string(),
                    component: c.id.clone(),
                    name: c.name.clone(),
                    build: c.build.clone(),
                    rows,
                },
            ));
        }
    }
    fits.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    Ok(fits.into_iter().map(|(_, _, part)| part).collect())
}

/// `library_preview`: a component's preview image (PNG, base64), or null;
/// with `config`, that row's own when it has one (mitcad#484). With
/// `pictures` (a list of `component` and `config`) those of one version at
/// once (mitcad#7269), each null when it has none: the tiles in sight need
/// the repository opened once. A `component` that is a connection's id gives
/// the connection's picture (mitcad#7472).
fn preview(cache: &LibraryCache, command: &Value) -> Result<Value, VcsError> {
    let repo = repo_of(cache, command)?;
    let commit = commit_of(&repo, command)?;
    let manifest = repo.manifest(commit)?;
    let path_of = |id: &str, row: Option<&str>| -> Option<&str> {
        match manifest.component(id) {
            Some(component) => Some(
                row.and_then(|row| component.row_previews.get(row))
                    .unwrap_or(&component.preview),
            ),
            None => manifest
                .connections
                .iter()
                .find(|c| c["id"] == id)
                .map(|c| c["preview"].as_str().unwrap_or_default()),
        }
    };
    let png = |path: &str| -> Result<Value, VcsError> {
        if path.is_empty() {
            return Ok(Value::Null);
        }
        Ok(repo
            .read(commit, path)?
            .filter(|data| {
                data.len() <= super::manifest::MAX_PREVIEW && data.starts_with(b"\x89PNG")
            })
            .map_or(Value::Null, |data| {
                json!(mitcad_model::library::encode_base64(&data))
            }))
    };
    if let Some(pictures) = command.get("pictures").and_then(Value::as_array) {
        let read: Vec<Value> = pictures
            .iter()
            .map(|picture| {
                let (id, row) = (optional(picture, "component"), optional(picture, "config"));
                // One that cannot be read leaves the others.
                let data = id
                    .and_then(|id| path_of(id, row))
                    .and_then(|path| png(path).ok())
                    .unwrap_or(Value::Null);
                json!({"component": id, "config": row, "png": data})
            })
            .collect();
        return Ok(json!({"pictures": read}));
    }
    let id = text(command, "component")?;
    let path = path_of(id, optional(command, "config"))
        .ok_or_else(|| VcsError::NotFound(format!("{} has no component {id}", manifest.id)))?;
    Ok(json!({"png": png(path)?}))
}

/// `library_diff`: what changes for parts of a library between two
/// versions: the design's changes (parameters, features, the
/// configuration table), the row's values, the designation and the
/// licence; a component or row the newer version lacks.
fn diff(cache: &LibraryCache, command: &Value) -> Result<Value, VcsError> {
    let id = text(command, "id")?;
    let url = optional(command, "url").unwrap_or("");
    let from = text(command, "from")?;
    let to = text(command, "to")?;
    let (repo, from_commit) = cache.find(id, url, from)?;
    let to_commit = repo.resolve(to)?;
    let parts = command
        .get("parts")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let from_manifest = repo.manifest(from_commit)?;
    let to_manifest = repo.manifest(to_commit)?;
    let mut out = Vec::new();
    for part in parts {
        let component = part.get("component").and_then(Value::as_str).unwrap_or("");
        let config = part.get("config").and_then(Value::as_str);
        let mut value = json!({"component": component, "config": config});
        let (Ok(old), Ok(new)) = (
            repo.source(from_commit, component, url),
            repo.source(to_commit, component, url),
        ) else {
            value["missing"] = json!(true);
            value["changed"] = json!(true);
            value["text"] = json!(format!(
                "{component} is not in {}: the part cannot follow that version",
                short(&to_commit)
            ));
            out.push(value);
            continue;
        };
        let mut lines = Vec::new();
        // The design without its configuration table: the row's values
        // are compared on their own, other rows do not concern the part.
        let without_table = |text: &str| -> String {
            match serde_json::from_str::<Value>(text) {
                Ok(mut value) => {
                    if let Some(object) = value.as_object_mut() {
                        object.remove("configurations");
                        // Nor does what is hidden in the design
                        // (mitcad#7679).
                        object.remove("display");
                    }
                    value.to_string()
                }
                Err(_) => text.to_owned(),
            }
        };
        let design =
            mitcad_model_diff::diff_files(&without_table(&old.text), &without_table(&new.text))
                .map_err(|e| VcsError::File(e.to_string()))?;
        if let Some(config) = config {
            let row = |text: &str| {
                let value: Value = serde_json::from_str(text).ok()?;
                let table: Configurations =
                    serde_json::from_value(value.get("configurations")?.clone()).ok()?;
                table.row(config).cloned()
            };
            match (row(&old.text), row(&new.text)) {
                (_, None) => {
                    value["missing"] = json!(true);
                    lines.push(format!(
                        "{config} is not a configuration of {} in {}",
                        new.name,
                        short(&to_commit)
                    ));
                }
                (Some(a), Some(b)) if a != b => {
                    let names: BTreeSet<&String> = a.values.keys().chain(b.values.keys()).collect();
                    for name in names {
                        let (x, y) = (a.values.get(name), b.values.get(name));
                        if x != y {
                            lines.push(format!(
                                "{config}: {name} {} -> {}",
                                x.map_or("-", String::as_str),
                                y.map_or("-", String::as_str)
                            ));
                        }
                    }
                }
                _ => {}
            }
        }
        if !design.identical {
            lines.push(format!("design: {}", design.summary));
        }
        if old.license != new.license {
            lines.push(format!("license {} -> {}", old.license, new.license));
        }
        if old.path != new.path {
            lines.push(format!("file {} -> {}", old.path, new.path));
        }
        value["changed"] = json!(!lines.is_empty());
        value["missing"] = value.get("missing").cloned().unwrap_or(json!(false));
        value["lines"] = json!(lines);
        value["text"] = json!(if lines.is_empty() {
            "no changes".to_owned()
        } else {
            lines.join("; ")
        });
        value["design"] = json!(design);
        out.push(value);
    }
    let mut library = Vec::new();
    if from_manifest.license != to_manifest.license {
        library.push(format!(
            "the library's license {} -> {}",
            from_manifest.license.as_deref().unwrap_or("none"),
            to_manifest.license.as_deref().unwrap_or("none")
        ));
    }
    if from_manifest.library_version != to_manifest.library_version {
        library.push(format!(
            "library version {} -> {}",
            from_manifest.library_version, to_manifest.library_version
        ));
    }
    Ok(json!({
        "id": id,
        "from": from_commit.to_string(),
        "to": to_commit.to_string(),
        "from_labels": repo.labels(from_commit)?,
        "to_labels": repo.labels(to_commit)?,
        "library": library,
        "parts": out,
    }))
}

fn short(id: &ObjectId) -> String {
    id.to_hex_with_len(7).to_string()
}

/// A library command's JSON answer as text for people (`mitcad-cli
/// library`); a fetch's failure is an error, as is a check that found
/// errors.
pub fn describe(command: &str, answer: &str) -> Result<String, VcsError> {
    use std::fmt::Write;
    let command: Value =
        serde_json::from_str(command).map_err(|e| invalid(format!("not valid JSON: {e}")))?;
    let answer: Value =
        serde_json::from_str(answer).map_err(|e| invalid(format!("not valid JSON: {e}")))?;
    let s = |v: &Value| v.as_str().unwrap_or("").to_owned();
    let versions = |v: &Value| -> String {
        v.as_array()
            .map(|a| {
                a.iter()
                    .map(|x| s(&x["text"]))
                    .collect::<Vec<_>>()
                    .join(", ")
            })
            .unwrap_or_default()
    };
    // What a library's version needs, or a newer one waits for (mitcad#7272).
    let needs = |out: &mut String, indent: &str, v: &Value| {
        for field in ["needs_mitcad", "newer_needs_mitcad"] {
            if let Some(text) = v[field]["text"].as_str() {
                let _ = writeln!(out, "{indent}{text}");
            }
        }
    };
    let mut out = String::new();
    match command.get("cmd").and_then(Value::as_str).unwrap_or("") {
        "library_fetch" => {
            if !answer["error"].is_null() {
                let mut message = s(&answer["error"]["message"]);
                let detail = s(&answer["error"]["detail"]);
                if !detail.is_empty() {
                    message.push_str(&format!("\n{detail}"));
                }
                return Err(VcsError::Command(message));
            }
            let what = if answer["kind"] == "tutorials" {
                "tutorials"
            } else {
                "library"
            };
            let _ = writeln!(
                out,
                "{} {what} {}{} from {}",
                if answer["cloned"] == true {
                    "Fetched"
                } else {
                    "Updated"
                },
                s(&answer["name"]),
                if s(&answer["id"]).is_empty() {
                    String::new()
                } else {
                    format!(" ({})", s(&answer["id"]))
                },
                s(&answer["url"])
            );
            let _ = writeln!(out, "Versions: {}", versions(&answer["versions"]));
            needs(&mut out, "", &answer);
            for warning in answer["problems"]["warnings"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let _ = writeln!(out, "Warning: {}", s(warning));
            }
            for error in answer["problems"]["errors"]
                .as_array()
                .into_iter()
                .flatten()
            {
                let _ = writeln!(out, "Error: {}", s(error));
            }
        }
        "library_list" => {
            let _ = writeln!(out, "Libraries in {}:", s(&answer["root"]));
            for l in answer["libraries"].as_array().into_iter().flatten() {
                let _ = writeln!(
                    out,
                    "  {} {}: {} components, {}, {}; versions {}",
                    s(&l["id"]),
                    s(&l["name"]),
                    l["components"],
                    l["license"].as_str().unwrap_or("no license"),
                    s(&l["url"]),
                    versions(&l["versions"])
                );
                needs(&mut out, "    ", l);
            }
        }
        "library_show" => {
            let m = &answer["manifest"];
            let _ = writeln!(
                out,
                "{} ({}) at {} {}, license {}",
                s(&m["name"]),
                s(&m["id"]),
                s(&answer["rev"]).chars().take(7).collect::<String>(),
                answer["labels"]
                    .as_array()
                    .map(|a| a.iter().map(&s).collect::<Vec<_>>().join(", "))
                    .unwrap_or_default(),
                m["license"].as_str().unwrap_or("none")
            );
            let _ = writeln!(out, "Versions: {}", versions(&answer["versions"]));
            needs(&mut out, "", &answer);
            for c in answer["components"].as_array().into_iter().flatten() {
                let rows = c["configurations"]["rows"].as_array().map_or(0, Vec::len);
                let _ = writeln!(
                    out,
                    "  {} {}{}: {}{}",
                    s(&c["id"]),
                    s(&c["name"]),
                    if s(&c["standard"]).is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", s(&c["standard"]))
                    },
                    s(&c["path"]),
                    if rows > 0 {
                        format!(
                            ", {rows} sizes (default {})",
                            s(&c["configurations"]["default"])
                        )
                    } else {
                        String::new()
                    }
                );
            }
        }
        "library_search" | "library_build_candidates" => {
            let supplier = |c: &Value| {
                let (who, number) = (s(&c["supplier"]), s(&c["part_number"]));
                match (who.is_empty(), number.is_empty()) {
                    (true, true) => String::new(),
                    (false, true) => format!("  {who}"),
                    (true, false) => format!("  {number}"),
                    (false, false) => format!("  {who} {number}"),
                }
            };
            if let Some(text) = answer["corrected"]["text"].as_str() {
                let _ = writeln!(out, "Showing results for “{text}”");
            }
            for c in answer["components"].as_array().into_iter().flatten() {
                let _ = writeln!(
                    out,
                    "{}/{}  {}{}{}  {}  {}",
                    s(&c["library"]),
                    s(&c["id"]),
                    s(&c["name"]),
                    if s(&c["standard"]).is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", s(&c["standard"]))
                    },
                    supplier(c),
                    c["license"].as_str().unwrap_or("no license"),
                    s(&c["version"])
                );
                if let Some(text) = c["needs_mitcad"]["text"].as_str() {
                    let _ = writeln!(out, "    {text}");
                }
            }
            for c in answer["refused"].as_array().into_iter().flatten() {
                let _ = writeln!(
                    out,
                    "not {}/{}  {}: {}",
                    s(&c["library"]),
                    s(&c["id"]),
                    s(&c["name"]),
                    s(&c["reason"])
                );
            }
            // Clones that cannot be read, by their address or folder.
            for l in answer["unread"].as_array().into_iter().flatten() {
                let (url, dir) = (s(&l["url"]), s(&l["dir"]));
                let name = if url.is_empty() { dir } else { url };
                let _ = writeln!(out, "not read: {name}: {}", s(&l["reason"]));
            }
            // Clones of a source's repository under another id (mitcad#949).
            for l in answer["left_out"].as_array().into_iter().flatten() {
                let _ = writeln!(out, "not listed: {}", s(&l["text"]));
            }
            if answer["hidden"].as_u64().unwrap_or(0) > 0 {
                let _ = writeln!(out, "{} more without an accepted license", answer["hidden"]);
            }
        }
        "library_diff" => {
            let label = |key: &str, labels: &str| {
                let short: String = s(&answer[key]).chars().take(7).collect();
                match answer[labels].get(0).and_then(Value::as_str) {
                    Some(l) => format!("{l} ({short})"),
                    None => short,
                }
            };
            let _ = writeln!(
                out,
                "Changes in {} from {} to {}:",
                s(&answer["id"]),
                label("from", "from_labels"),
                label("to", "to_labels")
            );
            for line in answer["library"].as_array().into_iter().flatten() {
                let _ = writeln!(out, "  {}", s(line));
            }
            for p in answer["parts"].as_array().into_iter().flatten() {
                let config = p["config"]
                    .as_str()
                    .map(|c| format!(" {c}"))
                    .unwrap_or_default();
                let _ = writeln!(out, "  {}{config}: {}", s(&p["component"]), s(&p["text"]));
            }
        }
        "library_check" => {
            for e in answer["errors"].as_array().into_iter().flatten() {
                let _ = writeln!(out, "Error: {}", s(e));
            }
            for w in answer["warnings"].as_array().into_iter().flatten() {
                let _ = writeln!(out, "Warning: {}", s(w));
            }
            if answer["ok"] != true {
                return Err(VcsError::Command(out.trim_end().to_owned()));
            }
            // A wrong unit of the flow data is seen here (mitcad#7193).
            for drop in answer["drops"].as_array().into_iter().flatten() {
                let _ = writeln!(out, "Flow: {}", s(drop));
            }
            let _ = writeln!(
                out,
                "{}: {} components, no errors",
                s(&answer["id"]),
                answer["components"]
            );
        }
        "library_index" => {
            for e in answer["errors"].as_array().into_iter().flatten() {
                let _ = writeln!(out, "Error: {}", s(e));
            }
            if answer["ok"] != true {
                out.push_str("The index is not written.");
                return Err(VcsError::Command(out));
            }
            let _ = writeln!(
                out,
                "{}: the index of {} written, {} KB",
                s(&answer["id"]),
                match answer["designs"].as_u64().unwrap_or(0) {
                    1 => "1 design".to_owned(),
                    n => format!("{n} designs"),
                },
                answer["bytes"].as_u64().unwrap_or(0).div_ceil(1024)
            );
        }
        // The user's own list (mitcad#6168).
        "my_part_numbers" | "import_my_part_numbers" | "remove_my_part_numbers" => {
            out = super::numbers::describe(&command, &answer);
        }
        _ => {
            out = serde_json::to_string_pretty(&answer).expect("JSON");
            out.push('\n');
        }
    }
    Ok(out)
}
