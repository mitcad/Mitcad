// SPDX-License-Identifier: MIT
//! The documents an `.f3d` design refers to, imported from local files
//! before the design is replayed, to fill its components of other
//! documents (mitcad#196): where the files are is
//! `mitcad_import::reference_folder`, the filling
//! `mitcad_import::references`. Each document is imported once per import
//! and shared by every occurrence and level that refers to it (mitcad#229).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use mitcad_dump::Dump;
use mitcad_import::components::external_documents;
use mitcad_import::reference_folder::{Found, MAX_DEPTH, Resolver, stem_name};
use mitcad_import::references::Referenced;
use mitcad_import::{DesignReport, ReferenceReport};
use mitcad_model::{BodyUid, OccurrenceUid};

use crate::f3d_import::TimelineOptions;
use crate::kernel::OcctKernel;

/// A document imported from its file for the references to it.
pub(crate) struct Imported {
    document: crate::Document,
    /// Its occurrences by their GUIDs.
    guids: HashMap<String, Vec<OccurrenceUid>>,
    /// Its occurrences by their object ids in its file.
    objects: HashMap<u64, OccurrenceUid>,
    /// Those with their GUIDs and the documents filled in it in turn
    /// ([`Referenced::object_guids`], mitcad#2528).
    object_guids: Arc<mitcad_import::references::ObjectGuids>,
    /// Its bodies by the stored bodies they match
    /// ([`Referenced::stored_bodies`]).
    stored: HashMap<String, BodyUid>,
    /// Its bodies by the body objects its file names them by (mitcad#324).
    entities: std::collections::BTreeMap<u64, BodyUid>,
    /// Its import's timeline items by outcome.
    items: BTreeMap<String, usize>,
    /// The documents it refers to in turn.
    references: Vec<ReferenceReport>,
    /// Its import's fallbacks, light bulbs and joints, for the report
    /// (mitcad#2449).
    fallbacks: Vec<String>,
    light_bulbs: mitcad_import::LightBulbReport,
    joints: mitcad_import::JointReport,
    /// The solids its file stores and those its bodies match by volume
    /// (mitcad#2966).
    stored_bodies: usize,
    matching_bodies: usize,
    /// Its import's items one by one (mitcad#3690).
    item_notes: Vec<mitcad_import::ReferenceItemReport>,
}

/// A document imported for references with how long its import took (s),
/// or why it could not be.
type ImportedOrWhy = Result<(Arc<Imported>, f64), String>;

/// A document the design refers to, as [`crate::Document::load_references`]
/// plans it: its entry as it stands, or its import to run.
enum Planned {
    Done(Box<ReferenceReport>),
    Import(Box<ToImport>),
}

/// A document to import for the design, and once imported, the import
/// (and whether this reference's import made it, not an earlier one).
struct ToImport {
    entry: ReferenceReport,
    urn: String,
    file: String,
    design: Option<String>,
    /// [`ReferenceCache`]'s key.
    key: String,
    options: TimelineOptions,
    /// Whether the file is of another version of the document than the one
    /// the design uses ([`Found::note`], mitcad#4035).
    other_version: bool,
    result: Mutex<Option<(ImportedOrWhy, bool)>>,
}

/// The documents one import has imported for references, by their files
/// and designs (`<canonical file>!<design label>`): each once, or why it
/// could not be. Documents are imported side by side (mitcad#2449,
/// [`crate::Document::load_references`]): one being imported by another
/// thread is waited for, not imported again
/// (`mitcad_import::reference_cache`, with its tests there, mitcad#4444).
pub(crate) type ReferenceCache =
    mitcad_import::reference_cache::ReferenceCache<(Arc<Imported>, f64)>;

/// A document the design refers to, imported from its file.
pub(crate) struct Loaded {
    /// Its URN in the design.
    urn: String,
    /// The name its components take.
    name: String,
    imported: Arc<Imported>,
}

/// The documents a design refers to, imported before the design is
/// replayed ([`crate::Document::load_references`]).
#[derive(Default)]
pub(crate) struct References {
    loaded: Vec<Loaded>,
    /// What became of each document; `linked` and the components once the
    /// design's import has filled them ([`References::finish`]).
    entries: Vec<ReferenceReport>,
    /// What looking for the files said.
    warnings: Vec<String>,
    /// The documents imported from a file of another version than the one
    /// the design uses (mitcad#4035).
    other_versions: Vec<String>,
}

impl References {
    /// The documents (URNs) imported from a file of another version than
    /// the one the design uses (`mitcad_import::Options::other_versions`).
    pub(crate) fn other_versions(&self) -> &[String] {
        &self.other_versions
    }

    /// The documents imported, by their URNs, for the design's import.
    pub(crate) fn sources(&self) -> HashMap<String, Referenced<'_, OcctKernel>> {
        self.loaded
            .iter()
            .map(|l| {
                (
                    l.urn.clone(),
                    Referenced {
                        document: &l.imported.document.0,
                        occurrence_guids: &l.imported.guids,
                        occurrence_objects: &l.imported.objects,
                        name: l.name.clone(),
                        stored_bodies: &l.imported.stored,
                        entity_bodies: &l.imported.entities,
                        object_guids: Some(l.imported.object_guids.clone()),
                    },
                )
            })
            .collect()
    }

    /// Whether the design refers to documents (imported or not).
    pub(crate) fn has_documents(&self) -> bool {
        !self.entries.is_empty()
    }

    /// Puts what became of the documents into the design's report once its
    /// import has filled the components from them (`document` is the
    /// design's).
    pub(crate) fn finish(
        &self,
        path: &str,
        document: &mitcad_model::Document<OcctKernel>,
        design: &mut DesignReport,
    ) {
        design.warnings.extend(self.warnings.iter().cloned());
        let mut entries = self.entries.clone();
        for e in &mut entries {
            let inserted: Vec<_> = design
                .components
                .inserted
                .iter()
                .filter(|i| i.document == e.document)
                .collect();
            e.occurrences = inserted.iter().map(|i| i.occurrences).sum();
            e.components = inserted
                .iter()
                .map(|i| document.assembly().name(i.component))
                .collect();
            let linked: Vec<String> = design
                .components
                .link
                .linked
                .iter()
                .filter(|l| l.document == e.document)
                .map(|l| l.name.clone())
                .collect();
            if !linked.is_empty() {
                e.status = "linked".to_owned();
                e.components = linked;
            }
            if let Some((_, why)) = design
                .components
                .link
                .failed
                .iter()
                .find(|(d, _)| *d == e.document)
            {
                e.status = "failed".to_owned();
                e.note = Some(why.clone());
            }
        }
        let missing: Vec<String> = entries
            .iter()
            .filter(|e| e.status != "linked")
            .map(|e| format!("{} ({})", e.title(), e.status))
            .collect();
        if !missing.is_empty() {
            design.warnings.push(format!(
                "components of other documents stay empty, their documents not imported: {}; \
                 the documents are looked for in the folder next to the design ({}), in the \
                 folders and files given for them, and by the GUIDs their files list, last \
                 in the design's own folder",
                missing.join(", "),
                Path::new(path)
                    .with_extension("refs")
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_default()
            ));
        }
        if !design.components.link.positions_left_out.is_empty() {
            let left: Vec<String> = design
                .components
                .link
                .positions_left_out
                .iter()
                .map(|(why, n)| format!("{n} ({why})"))
                .collect();
            design.warnings.push(format!(
                "captured positions inside components of other documents left out: {}",
                left.join(", ")
            ));
        }
        design.references = entries;
    }
}

/// The documents a design refers to as its import plans them
/// ([`plan_references`]).
struct Plan {
    /// Each document's entry as it stands, or its import, in the design's
    /// order.
    planned: Vec<Planned>,
    /// What looking for the files said.
    warnings: Vec<String>,
    /// The files being imported with the design on top.
    stack: Vec<String>,
}

/// Where each document the design (decoded in `dump`, the design `label` of
/// the file `path`) refers to is, and the import that brings it in with its
/// options (`cache`, the import's documents imported so far): first where
/// each is (the resolver learns as it goes, so in the design's order).
/// [`crate::Document::load_references`] imports them;
/// [`replayed_items`] counts what those imports replay (mitcad#2635), so
/// both follow the same documents.
fn plan_references(
    path: &str,
    label: &str,
    options: &TimelineOptions,
    dump: &Dump,
    cache: &ReferenceCache,
) -> Plan {
    let mut plan = Plan {
        planned: Vec::new(),
        warnings: Vec::new(),
        stack: options.stack.clone(),
    };
    let documents = external_documents(dump);
    if documents.is_empty() {
        return plan;
    }
    let mut resolver = Resolver::new(
        Path::new(path),
        &options.references,
        &options.reference_files,
    );
    plan.warnings.extend(resolver.warnings().iter().cloned());
    let here = std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_owned());
    // A design is known by its file and, in an `.f3z` package, its
    // label (the label `Found::design` names it by).
    let key = |file: &str, label: Option<&str>| format!("{file}!{}", label.unwrap_or(""));
    let is_package = Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("f3z"));
    let stack = &mut plan.stack;
    stack.push(key(&here, is_package.then_some(label)));
    resolver.set_importing(&importing(stack));
    let avoid = avoided(path, label, stack);
    let planned = &mut plan.planned;
    for external in documents {
        let urn = external.urn;
        let found = if urn.is_empty() {
            Found::default()
        } else {
            resolver.resolve_avoiding(&urn, external.guid.as_deref(), &avoid)
        };
        let mut entry = ReferenceReport {
            document: urn.clone(),
            name: found.name.clone(),
            version: found.version,
            file: found
                .file
                .as_ref()
                .map(|f| f.to_string_lossy().into_owned()),
            found: found.how.map(str::to_owned),
            status: "missing".to_owned(),
            note: found.note.clone(),
            ..ReferenceReport::default()
        };
        let Some(file) = found.file.clone() else {
            if options.skipped_references.contains(&urn) {
                entry.status = "skipped".to_owned();
            }
            planned.push(Planned::Done(Box::new(entry)));
            continue;
        };
        let file = file.to_string_lossy().into_owned();
        if entry.name.is_none() {
            entry.name = Some(stem_name(&file));
        }
        let canonical = std::fs::canonicalize(&file)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| file.clone());
        let this = key(&canonical, found.design.as_deref());
        if stack.contains(&this) {
            entry.status = "failed".to_owned();
            entry.note = Some("it refers back to a design being imported".to_owned());
            planned.push(Planned::Done(Box::new(entry)));
            continue;
        }
        if stack.len() >= MAX_DEPTH {
            entry.status = "failed".to_owned();
            entry.note = Some(format!(
                "references of references are followed {MAX_DEPTH} levels deep"
            ));
            planned.push(Planned::Done(Box::new(entry)));
            continue;
        }
        let options = TimelineOptions {
            design: found.design.clone(),
            dump: None,
            text: false,
            report_path: None,
            list: false,
            list_references: false,
            count_items: false,
            learn: None,
            references: resolver.folders(),
            reference_files: resolver.files(),
            stack: [stack.clone(), vec![this.clone()]].concat(),
            reference_cache: Some(cache.clone()),
            // (The items of the design opened only, mitcad#379.)
            accept_deviations: None,
            // (The design opened's timeline only, mitcad#4951.)
            last_item: None,
            // (Likewise, mitcad#5992.)
            replay_items: None,
            // Its items' traces name it (mitcad#2635).
            document_name: entry.name.clone(),
            // Its final bodies by their volumes only (mitcad#4857): the
            // design's import takes from a document's report its counts,
            // its bodies paired with the file's and which match by volume,
            // never the deviations of their surfaces, whose sampling took
            // up to a minute a document.
            no_compare: true,
            ..options.clone()
        };
        planned.push(Planned::Import(Box::new(ToImport {
            entry,
            urn,
            file,
            design: found.design,
            key: this,
            options,
            other_version: found.note.is_some(),
            result: Mutex::new(None),
        })));
    }
    plan
}

/// The timeline items an import of `path` with `options` replays
/// (mitcad#2635), read from the files, importing nothing: its design's
/// ([`crate::f3d_import::design_to_replay`]) and those of the documents it
/// refers to that the import imports ([`plan_references`], their own
/// references in turn), each document once however often and on whatever
/// level it is referred to, as the import's [`ReferenceCache`] imports it
/// once. `{"items": <sum>, "designs": [{"file", "design", "items"}]}`, the
/// design opened first, then the documents in the order they are planned.
/// The application's progress dialog counts the items against this sum.
pub(crate) fn replayed_items(
    path: &str,
    options: &TimelineOptions,
) -> Result<serde_json::Value, mitcad_model_api::ApiError> {
    let mut designs = Vec::new();
    let mut seen = HashSet::new();
    count_design(path, options, &mut seen, &mut designs)?;
    let items: u64 = designs
        .iter()
        .map(|d| d["items"].as_u64().unwrap_or(0))
        .sum();
    Ok(serde_json::json!({"items": items, "designs": designs}))
}

/// [`replayed_items`] of one design and, depth first, the documents it
/// refers to that `seen` (their keys) does not hold yet.
fn count_design(
    path: &str,
    options: &TimelineOptions,
    seen: &mut HashSet<String>,
    designs: &mut Vec<serde_json::Value>,
) -> Result<(), mitcad_model_api::ApiError> {
    let (label, dump) = crate::f3d_import::design_to_replay(path, options)?;
    let items = dump.as_ref().map_or(0, |d| d.timeline_items().len());
    designs.push(serde_json::json!({"file": path, "design": label, "items": items}));
    // (Without a design, or without references, the import imports no
    // document either.)
    let Some(dump) = dump.filter(|_| !options.no_references) else {
        return Ok(());
    };
    let plan = plan_references(path, &label, options, &dump, &ReferenceCache::default());
    // (Its design let go before the documents are read, mitcad#923.)
    drop(dump);
    for planned in plan.planned {
        if let Planned::Import(task) = planned
            && seen.insert(task.key.clone())
        {
            // A document whose file does not read is not imported either:
            // it replays nothing.
            let _ = count_design(&task.file, &task.options, seen, designs);
        }
    }
    Ok(())
}

impl crate::Document {
    /// Imports the documents the design (decoded in `dump`, the design
    /// `label` of the file) refers to, each from its file with its own
    /// references, so that the design's components standing for their
    /// components can be filled from them when it is replayed
    /// ([`mitcad_import::import_design_with`]); the report says where each
    /// document was found and how it came in. A document already imported
    /// by this import (for another reference or level) is not imported
    /// again (mitcad#229).
    pub(crate) fn load_references(
        &mut self,
        path: &str,
        label: &str,
        options: &TimelineOptions,
        dump: &Dump,
    ) -> References {
        let mut out = References::default();
        let cache = options.reference_cache.clone().unwrap_or_default();
        let Plan {
            planned,
            warnings,
            stack,
        } = plan_references(path, label, options, dump, &cache);
        if planned.is_empty() {
            return out;
        }
        out.warnings.extend(warnings);
        let trace = std::env::var_os("MITCAD_IMPORT_TRACE").is_some();
        // First where each document is (plan_references), then their
        // imports, side by side with more than one thread (mitcad#2449),
        // then the entries, again in the design's order: the outcome does
        // not depend on which import ends first.
        let waiter = stack.last().cloned().unwrap_or_default();
        let monitor = self.0.monitor().cloned();
        let import = |task: &ToImport| {
            let (imported, fresh) = cache.get_or_import(&waiter, &task.key, || {
                if trace {
                    eprintln!(
                        "import: the document {} from {} ({})",
                        task.urn,
                        task.file,
                        task.design.as_deref().unwrap_or("its design")
                    );
                }
                let clock = std::time::Instant::now();
                let imported = import_reference(monitor.clone(), &task.file, &task.options);
                if trace {
                    eprintln!(
                        "import: the document {} imported in {:.2} s",
                        task.urn,
                        clock.elapsed().as_secs_f64()
                    );
                }
                imported.map(|i| (i, clock.elapsed().as_secs_f64()))
            });
            if trace && !fresh {
                eprintln!("import: the document {} again, imported before", task.urn);
            }
            *task.result.lock().unwrap_or_else(PoisonError::into_inner) = Some((imported, fresh));
        };
        let tasks: Vec<&ToImport> = planned
            .iter()
            .filter_map(|p| match p {
                Planned::Import(task) => Some(&**task),
                Planned::Done(_) => None,
            })
            .collect();
        // (Named as the design's other phases, mitcad#6827.)
        let name = crate::f3d_import::traced_name(path, options);
        // The design opened only: the documents its documents refer to are
        // imported in their threads one after another, so that at most
        // `threads` documents are imported at once.
        let workers = if options.stack.is_empty() {
            options.threads.unwrap_or(1).max(1).min(tasks.len())
        } else {
            1
        };
        crate::f3d_import::trace_phase(
            &name,
            &format!(
                "importing {} documents it refers to, {workers} at a time",
                tasks.len()
            ),
            options,
        );
        if workers > 1 {
            // Each a document at a time, the next one free in the design's
            // order; a thread with the stack of an import's own thread.
            // Another document starts beside those being imported only
            // with room for it (mitcad#5892).
            let next = AtomicUsize::new(0);
            let running = AtomicUsize::new(0);
            let waited = AtomicBool::new(false);
            std::thread::scope(|scope| {
                for _ in 0..workers {
                    let work = || {
                        loop {
                            wait_for_room(&running, options, &name, &waited);
                            let Some(task) = tasks.get(next.fetch_add(1, Ordering::Relaxed)) else {
                                break;
                            };
                            running.fetch_add(1, Ordering::SeqCst);
                            let _running = Running(&running);
                            import(task);
                        }
                    };
                    let spawned = std::thread::Builder::new()
                        .name("mitcad-import-references".to_owned())
                        .stack_size(crate::f3d_import::IMPORT_STACK)
                        .spawn_scoped(scope, work);
                    // (Not started: the others, or this thread, do its share.)
                    drop(spawned);
                }
            });
        }
        // Those no thread imported (one thread, or none started).
        for task in &tasks {
            let done = task
                .result
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .is_some();
            if !done {
                import(task);
            }
        }
        crate::f3d_import::trace_phase(&name, "the documents it refers to imported", options);
        for plan in planned {
            let task = match plan {
                Planned::Done(entry) => {
                    out.entries.push(*entry);
                    continue;
                }
                Planned::Import(task) => *task,
            };
            let ToImport {
                mut entry,
                urn,
                file,
                other_version,
                result,
                ..
            } = task;
            let (imported, fresh) = result
                .into_inner()
                .unwrap_or_else(PoisonError::into_inner)
                .unwrap_or_else(|| (Err("its import did not run".to_owned()), false));
            let imported = imported.map(|(imported, seconds)| {
                if fresh {
                    entry.seconds = Some(seconds);
                }
                imported
            });
            match imported {
                Ok(imported) => {
                    entry.items = imported.items.clone();
                    entry.references = imported.references.clone();
                    entry.fallbacks = imported.fallbacks.clone();
                    entry.light_bulbs = Some(imported.light_bulbs.clone());
                    entry.stored_bodies = imported.stored_bodies;
                    entry.matching_bodies = imported.matching_bodies;
                    entry.item_notes = imported.item_notes.clone();
                    entry.joints = (imported.joints != mitcad_import::JointReport::default())
                        .then(|| imported.joints.clone());
                    if other_version {
                        out.other_versions.push(urn.clone());
                    }
                    out.loaded.push(Loaded {
                        urn,
                        name: entry.name.clone().unwrap_or_else(|| stem_name(&file)),
                        imported,
                    });
                    // ("linked" once the design's import has filled them.)
                    entry.status = "found".to_owned();
                }
                Err(why) => {
                    entry.status = "failed".to_owned();
                    entry.note = Some(why);
                }
            }
            out.entries.push(entry);
        }
        out
    }
}

/// A document's import running beside others (`load_references`): no
/// longer counted once it ends.
struct Running<'a>(&'a AtomicUsize);

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Waits until another document the design refers to may be imported
/// beside the `running` ones (mitcad#5892,
/// `mitcad_import::memory_guard::room_for_another_import`): at once while
/// none runs or the memory is below the tight share, else when one has
/// ended or the memory has come down. Each document's import reads its
/// file's bodies and replays its timeline; several at once (a thread each,
/// up to the import's threads, eight in the application) can take a large
/// package's import past the memory that one at a time keeps within.
/// `waited`: whether the trace said so.
fn wait_for_room(
    running: &AtomicUsize,
    options: &TimelineOptions,
    name: &str,
    waited: &AtomicBool,
) {
    loop {
        let others = running.load(Ordering::SeqCst);
        if others == 0 {
            return;
        }
        let share = crate::f3d_import::import_memory(options).share();
        if mitcad_import::memory_guard::room_for_another_import(share, others) {
            return;
        }
        if !waited.swap(true, Ordering::Relaxed) {
            crate::f3d_import::trace_phase(
                name,
                "memory is tight: the next document waits for one being imported",
                options,
            );
        }
        std::thread::sleep(mitcad_import::memory_guard::MEMORY_POLL);
    }
}

/// Imports a document the design refers to from `file` into a document of
/// its own (`monitor`, the design's: a stop of the design's import stops
/// it too).
fn import_reference(
    monitor: Option<Arc<mitcad_model::RecomputeMonitor>>,
    file: &str,
    options: &TimelineOptions,
) -> Result<Arc<Imported>, String> {
    let mut document = crate::Document(mitcad_model::Document::new(OcctKernel));
    document.0.set_monitor(monitor);
    let mut sub = document.import_timeline(file, options).map_err(|e| e.0)?;
    if sub.designs.is_empty() {
        return Err("the file holds no design".to_owned());
    }
    let d = sub.designs.remove(0);
    // Its bodies by the stored bodies they match: the report's
    // `F36.b0 Body3` is the body `F36.b0`.
    let stored = d
        .bodies
        .iter()
        .filter_map(|b| {
            let uid = b.mitcad.as_deref()?.split_whitespace().next()?;
            Some((b.file.clone(), uid.parse::<BodyUid>().ok()?))
        })
        .collect();
    // Only what the design's copies of it read stays (mitcad#5976): its
    // definition, assembly, light bulbs and placements, and the results of
    // its features, which the copies take under their own names instead of
    // evaluating every feature again (mitcad#6081; the same B-reps, so they
    // are not held twice). What the import tried besides goes. Where the
    // memory is tight the results go too, as they would be held until the
    // design's own import comes to its copies.
    let tight = crate::f3d_import::import_memory(options).share()
        >= mitcad_import::memory_guard::MEMORY_TIGHT;
    let (results, bytes) = document.0.keep_for_copies(!tight);
    crate::memory::release_free_memory();
    crate::f3d_import::trace_phase(
        &crate::f3d_import::traced_name(file, options),
        &format!(
            "kept for the copies of it: the results of {} features; {results} other evaluated results ({} MiB) released",
            document.0.kept_for_copies(),
            bytes >> 20
        ),
        options,
    );
    Ok(Arc::new(Imported {
        items: d
            .counts()
            .into_iter()
            .map(|(o, n)| (o.as_str().to_owned(), n))
            .collect(),
        references: d.references.clone(),
        fallbacks: d
            .items
            .iter()
            .filter(|i| i.outcome == mitcad_import::Outcome::Fallback)
            .map(|i| match &i.note {
                Some(note) => format!("{}: {note}", i.name),
                None => i.name.clone(),
            })
            .collect(),
        light_bulbs: d.light_bulbs.clone(),
        joints: d.joints.clone(),
        stored_bodies: d.bodies.len(),
        matching_bodies: d.bodies.iter().filter(|b| b.matches_by_volume()).count(),
        item_notes: d.item_notes(),
        guids: d.components.occurrence_guids.clone(),
        objects: d.components.occurrence_objects.clone(),
        object_guids: d.components.object_guids.clone(),
        stored,
        entities: d.body_entities.clone(),
        document,
    }))
}

/// The files of the documents the design refers to (found as
/// [`crate::Document::load_references`] finds them), opened, with the GUIDs
/// its inputs name their entities with (lower case) and its keys for them:
/// for the entities it names in them (`mitcad_f3d_design::resolve_external_inputs`).
/// `label` is the design's label in its file. With them, the URNs of the
/// derives' source designs whose files were found only at another version
/// than the one the derives name (mitcad#4185).
pub(crate) fn external_files(
    path: &str,
    label: &str,
    options: &TimelineOptions,
    dump: &Dump,
) -> (Vec<(String, String, mitcad_f3d_file::F3dFile)>, Vec<String>) {
    let mut documents = external_documents(dump);
    // The derives' source designs, for their placements (mitcad#324).
    let sources = mitcad_import::derive::source_documents(dump);
    for d in &sources {
        if !documents.iter().any(|x| x.urn == d.urn) {
            documents.push(d.clone());
        }
    }
    let mut out = Vec::new();
    let mut other_versions = Vec::new();
    if documents.is_empty() {
        return (out, other_versions);
    }
    let mut resolver = Resolver::new(
        Path::new(path),
        &options.references,
        &options.reference_files,
    );
    // (As `plan_references` has them: the design and those around it.)
    resolver.set_importing(&importing(
        &[options.stack.clone(), vec![format!("{path}!")]].concat(),
    ));
    let avoid = avoided(path, label, &options.stack);
    for d in documents {
        let Some(guid) = d.guid.as_deref().map(str::to_lowercase) else {
            continue;
        };
        let found = resolver.resolve_avoiding(&d.urn, d.guid.as_deref(), &avoid);
        let Some(file) = found.file else {
            continue;
        };
        // A derive's source design found only at another version: the
        // version the derive was made in is not at hand (mitcad#4185).
        if found.note.is_some() && sources.iter().any(|s| s.urn == d.urn) {
            if mitcad_import::tracing() {
                eprintln!(
                    "import: a derive's source design {}: {}",
                    d.urn,
                    found.note.as_deref().unwrap_or_default()
                );
            }
            other_versions.push(d.urn.clone());
        }
        let Ok(designs) = mitcad_f3d_design::package(&file) else {
            continue;
        };
        let wanted = found.design;
        let pick = designs.labels().position(|label| match &wanted {
            Some(w) => label == w.as_str() || label.ends_with(&format!("!{w}")),
            None => true,
        });
        // Only the design picked is inflated (mitcad#923).
        if let Some(index) = pick
            && let Ok((_, f)) = designs.into_document(index)
        {
            out.push((guid, d.key.clone().unwrap_or_default(), f));
        }
    }
    (out, other_versions)
}

/// The derives of the design `label` of `path` (timeline indices) made in a
/// design being imported around it (mitcad#2966): one on the import's
/// stack other than the design itself, found as its references are found.
/// Their bodies are copies of that design's own parts, which it places
/// itself (`mitcad_import::Options::context_derives`). None for the design
/// opened.
pub(crate) fn context_derives(
    path: &str,
    label: &str,
    options: &TimelineOptions,
    dump: &Dump,
) -> Vec<i64> {
    if options.stack.is_empty() {
        return Vec::new();
    }
    let sources = mitcad_import::derive::item_sources(dump);
    if sources.is_empty() {
        return Vec::new();
    }
    let canonical = |file: &Path| {
        std::fs::canonicalize(file)
            .map(|p| p.to_string_lossy().into_owned())
            .unwrap_or_else(|_| file.to_string_lossy().into_owned())
    };
    // A design is known by its file and, in a package, its label, as on
    // the stack (where the references are planned).
    let key = |file: &str, label: Option<&str>| format!("{file}!{}", label.unwrap_or(""));
    let is_package = Path::new(path)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("f3z"));
    let own = key(&canonical(Path::new(path)), is_package.then_some(label));
    let around: Vec<&String> = options.stack.iter().filter(|k| **k != own).collect();
    if around.is_empty() {
        return Vec::new();
    }
    let mut resolver = Resolver::new(
        Path::new(path),
        &options.references,
        &options.reference_files,
    );
    let mut out = Vec::new();
    for (index, source) in sources {
        let found = resolver.resolve(&source.urn, source.guid.as_deref());
        let Some(file) = found.file else {
            continue;
        };
        let this = key(&canonical(&file), found.design.as_deref());
        if around.contains(&&this) {
            if mitcad_import::tracing() {
                eprintln!(
                    "import: item {index}: a derive made in {this}, which is being imported \
                     around it"
                );
            }
            out.push(index);
        }
    }
    out
}

/// The `.f3d` files of the designs on an import's `stack` (keyed
/// `<file>!<label>`, the label empty outside a package): never taken for a
/// document found in a design's own folder (mitcad#3539).
fn importing(stack: &[String]) -> Vec<std::path::PathBuf> {
    stack
        .iter()
        .filter_map(|k| k.strip_suffix('!'))
        .map(std::path::PathBuf::from)
        .collect()
}

/// The labels of the designs of the package `path` that are being imported
/// (`label` and those on the import's `stack`): not taken for a document
/// by the GUIDs their manifests list (mitcad#229).
fn avoided(path: &str, label: &str, stack: &[String]) -> Vec<String> {
    let here = std::fs::canonicalize(path)
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|_| path.to_owned());
    let prefix = format!("{here}!");
    let mut out = vec![label.to_owned()];
    for k in stack {
        if let Some(l) = k.strip_prefix(&prefix)
            && !l.is_empty()
            && !out.iter().any(|o| o == l)
        {
            out.push(l.to_owned());
        }
    }
    out
}
