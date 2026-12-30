// SPDX-License-Identifier: MIT
//! Piping components in a library's manifest (mitcad#7161): a component's
//! `piping` block, what `library check` says about it, and the piping
//! components of the fetched libraries that the model's resolver lists
//! (`LinkResolver::piping_parts`). The format is in `docs/libraries.md`,
//! *Piping components*; what the block means in
//! [`mitcad_model::piping_parts`].
//!
//! ```json
//! "piping": {"shape": "elbow_90", "material": "Stainless steel",
//!            "ends": [{"name": "end_a", "joint": "press", "side": "inside"},
//!                     {"name": "end_b", "joint": "press", "side": "inside"}]}
//! ```
//!
//! The ends in every size are the design's (its mount frames' `port`). A
//! library's index keeps them, so that listing the components reads no
//! design.
//!
//! The libraries that MitCad Cloud lets the account download and that are
//! not on this computer are listed too, from [`OFFERS`] in the library
//! cache: `piping_libraries` (`mitcad_cloud::piping`) writes there what
//! their manifests and indexes say, so that only the library whose
//! component is placed is got.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::SystemTime;

use gix::ObjectId;
use mitcad_model::library::is_non_standard;
use mitcad_model::piping_parts::{
    DesignEnds, PipeCut, PipingBlock, PipingPart, design_problems, part_sizes,
};
use serde_json::Value;

use super::index::{IndexedThreads, LibraryIndex};
use super::kept_designs::Designs;
use super::manifest::{Manifest, ManifestComponent, Problems};
use super::{LibraryCache, RepoKind};
use crate::VcsError;

/// What MitCad Cloud offers of the piping libraries that are not on this
/// computer, in the library cache's folder.
pub const OFFERS: &str = "mitcad-piping-offers.json";

/// The block of a component; None for one that is no piping component, or
/// whose block cannot be read (`library check` says why).
pub(super) fn block_of(component: &ManifestComponent) -> Option<PipingBlock> {
    PipingBlock::of(component.piping.as_ref()?).ok()
}

/// The option a component's pipe is cut to length by.
pub(super) fn length_option(component: &ManifestComponent) -> Option<String> {
    Some(block_of(component)?.length?.parameter)
}

/// What is wrong with a component's `piping` by itself.
pub fn check_component(component: &ManifestComponent, label: &str, out: &mut Problems) {
    let Some(value) = &component.piping else {
        return;
    };
    match PipingBlock::of(value) {
        Err(e) => out.error(format!("{label}: piping cannot be read: {e}")),
        Ok(block) => {
            for problem in block.problems() {
                out.error(format!("{label}: {problem}"));
            }
        }
    }
    if component.build.is_some() {
        out.error(format!(
            "{label}: a component has a build block or a piping block, not both"
        ));
    }
    if !component.parts.is_empty() {
        out.error(format!(
            "{label}: a piping component is placed whole; it has no parts"
        ));
    }
}

/// What is wrong between a component's `piping` and the design it names
/// (its file's text).
pub fn check_design(component: &ManifestComponent, label: &str, text: &str, out: &mut Problems) {
    let Some(block) = block_of(component) else {
        return;
    };
    // (A design that cannot be read is the folder check's to name.)
    let Ok((state, _)) = mitcad_model::file::load_state(text) else {
        return;
    };
    for problem in design_problems(&block, &state, &component.name) {
        out.error(format!("{label}: {}: {problem}", component.path));
    }
}

/// The standards of a component's row, and who sells it.
fn row_names(
    manifest: &Manifest,
    component: &ManifestComponent,
    row: Option<&str>,
) -> (Vec<String>, Vec<String>) {
    let block = row.and_then(|row| component.rows.get(row));
    let mut standards: Vec<String> = block
        .map(|row| row.standards.clone())
        .unwrap_or_default()
        .into_iter()
        .filter(|s| !is_non_standard(s))
        .collect();
    // (`ISO 4144 / EN 10241`: each is one.)
    if standards.is_empty() {
        standards = component
            .standard
            .split(" / ")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
    }
    let mut suppliers: Vec<String> = Vec::new();
    let articles = row.map(|row| manifest.named_supplier_parts(component, row));
    for name in articles
        .into_iter()
        .flatten()
        .map(|part| {
            if part.supplier_name.trim().is_empty() {
                part.supplier
            } else {
                part.supplier_name
            }
        })
        .chain([component.supplier.clone()])
    {
        let name = name.trim();
        if !name.is_empty() && !suppliers.iter().any(|s| s.eq_ignore_ascii_case(name)) {
            suppliers.push(name.to_owned());
        }
    }
    (standards, suppliers)
}

/// What a design says of its piping component: its pipe ends in every size,
/// its options in the order of its table, and whether it offers Modeled
/// Threads (None when that differs in its rows and options, or is not known).
struct OfDesign {
    ends: Vec<DesignEnds>,
    order: Vec<String>,
    threads: Option<bool>,
}

/// Gives what a component's design says, by the component and the parameter
/// of its length; None when its ends cannot be read.
type ReadDesign<'a> = dyn Fn(&ManifestComponent, Option<&str>) -> Option<OfDesign> + 'a;

/// Whether a design with these threads offers Modeled Threads.
fn threads_offered(threads: Option<IndexedThreads>) -> Option<bool> {
    let same = threads.filter(|threads| !threads.conditional)?;
    Some(same.choice)
}

/// The options of a design file (or of what an index keeps of one) in the
/// order of its table.
fn option_order(design: &Value) -> Vec<String> {
    design["configurations"]["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|name| name.as_str().map(str::to_owned))
        .collect()
}

/// The piping components of a version of a library, `read` giving a
/// component's ends in every size.
fn version_parts(
    manifest: &Manifest,
    read: &ReadDesign<'_>,
    url: &str,
    rev: &str,
    access: &str,
) -> Vec<PipingPart> {
    // Components of one design share its ends.
    let mut designs: BTreeMap<(&str, Option<String>), Option<OfDesign>> = BTreeMap::new();
    let mut out = Vec::new();
    for component in &manifest.components {
        let Some(block) = block_of(component) else {
            continue;
        };
        let length = block.length.as_ref().map(|l| l.parameter.clone());
        let known = designs
            .entry((component.path.as_str(), length.clone()))
            .or_insert_with(|| read(component, length.as_deref()));
        let Some(design) = known else {
            continue;
        };
        let sizes = part_sizes(&block, design.ends.clone(), &|row, _| {
            row_names(manifest, component, row)
        });
        out.push(PipingPart {
            library: manifest.id.clone(),
            library_name: manifest.name.clone(),
            url: url.to_owned(),
            rev: rev.to_owned(),
            access: access.to_owned(),
            component: component.id.clone(),
            name: component.name.clone(),
            length: PipeCut::of(&block),
            sizes,
            offered: None,
            order: design.order.clone(),
            threads: design.threads,
        });
    }
    out
}

/// The versions read, by the commit and the access level: a commit never
/// changes. The versions in use of the few libraries a user has.
type Read = HashMap<(ObjectId, String, String), Arc<Vec<PipingPart>>>;

fn kept() -> &'static Mutex<Read> {
    static KEPT: OnceLock<Mutex<Read>> = OnceLock::new();
    KEPT.get_or_init(Mutex::default)
}

/// How many designs were read for their pipe ends since the start: those of
/// libraries whose index does not keep them, or not all of them.
static DESIGNS_READ: AtomicUsize = AtomicUsize::new(0);

/// How many versions are kept.
const MOST_KEPT: usize = 32;

/// A piping library on this computer: its id, who gets it from MitCad
/// Cloud, and its piping components.
type Here = (String, String, Arc<Vec<PipingPart>>);

/// The piping libraries on this computer, each at the version that this
/// MitCad uses ([`LibraryRepo::used`](super::LibraryRepo::used)), read
/// without fetching anything; one of which it can use no version is left out
/// (mitcad#7445). Of a library with an index no design is read, but for one
/// whose open options an older index says nothing of.
fn libraries_here(cache: &LibraryCache) -> Vec<Here> {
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
        if used.needs.is_some() {
            continue;
        }
        let version = &used.version;
        let Ok(commit) = repo.resolve(&version.rev) else {
            continue;
        };
        let Ok(manifest) = repo.manifest(commit) else {
            continue;
        };
        if manifest.components.iter().all(|c| c.piping.is_none()) || !manifest.problems().is_ok() {
            continue;
        }
        let url = repo.url().unwrap_or_default();
        let access = repo.access_of(&version.label, manifest.license.as_deref());
        let key = (commit, url.clone(), access.clone());
        let id = manifest.id.clone();
        let known = kept()
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .get(&key)
            .cloned();
        let parts = known.unwrap_or_else(|| {
            let designs = Designs::new(&repo, commit);
            let read = |component: &ManifestComponent, length: Option<&str>| {
                let kept = designs.read(component)?;
                // An index that has the rows alone would say that a pipe
                // placed with plain ends is a threaded one (mitcad#7573).
                let whole = kept
                    .lacks_open_values(length)
                    .then(|| designs.read_whole(component))
                    .flatten();
                if kept.is_whole() || whole.is_some() {
                    DESIGNS_READ.fetch_add(1, Ordering::Relaxed);
                }
                let ends = whole
                    .and_then(|design| design.pipe_ends(&component.name, length))
                    .or_else(|| kept.pipe_ends(&component.name, length))?;
                Some(OfDesign {
                    ends,
                    order: option_order(&kept.json),
                    threads: threads_offered(kept.threads()),
                })
            };
            let rev = commit.to_string();
            let parts = Arc::new(version_parts(&manifest, &read, &url, &rev, &access));
            let mut kept = kept().lock().unwrap_or_else(|e| e.into_inner());
            if kept.len() >= MOST_KEPT {
                kept.clear();
            }
            kept.insert(key, Arc::clone(&parts));
            parts
        });
        out.push((id, access, parts));
    }
    out
}

/// The piping components of the libraries on this computer, and of those
/// that MitCad Cloud offers besides them.
pub(crate) fn piping_parts(cache: &LibraryCache) -> Vec<Arc<Vec<PipingPart>>> {
    let here = libraries_here(cache);
    let offered = offers(cache);
    let more = offered.iter().filter(|parts| {
        parts
            .first()
            .is_some_and(|part| here.iter().all(|(id, ..)| *id != part.library))
    });
    here.iter()
        .map(|(_, _, parts)| parts)
        .chain(more)
        .map(Arc::clone)
        .collect()
}

/// The piping components of version `version` of a library that is not on
/// this computer, from its manifest and its index alone; none for a library
/// without an index that keeps their ends. An index written before it had
/// the values of the open options gives each row with those options as they
/// are saved: the others can be chosen once the library is here.
pub fn offered_parts(
    manifest: &Manifest,
    index: &[u8],
    url: &str,
    version: &str,
    access: &str,
) -> Vec<PipingPart> {
    let Ok(index) = LibraryIndex::parse(index) else {
        return Vec::new();
    };
    if !manifest.problems().is_ok() {
        return Vec::new();
    }
    let read = |component: &ManifestComponent, _: Option<&str>| {
        let design = index.designs.get(&component.path)?;
        let order = design.choices.as_ref().map(option_order);
        Some(OfDesign {
            ends: design.pipe_ends.clone()?,
            order: order.unwrap_or_default(),
            threads: threads_offered(design.threads),
        })
    };
    let mut parts = version_parts(manifest, &read, url, "", access);
    for part in &mut parts {
        part.offered = Some(version.to_owned());
    }
    parts
}

type Offers = Arc<Vec<Arc<Vec<PipingPart>>>>;

/// The offers read last, by their file, its time and its length.
type OffersRead = Option<(PathBuf, SystemTime, u64, Offers)>;

/// What MitCad Cloud offered last ([`OFFERS`]), a list for each library.
pub fn offers(cache: &LibraryCache) -> Offers {
    static READ: OnceLock<Mutex<OffersRead>> = OnceLock::new();
    let path = cache.root.join(OFFERS);
    let Some((time, length)) = fs::metadata(&path)
        .ok()
        .and_then(|meta| Some((meta.modified().ok()?, meta.len())))
    else {
        return Offers::default();
    };
    let mut read = READ
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    if let Some((at, of, bytes, known)) = read.as_ref()
        && *at == path
        && *of == time
        && *bytes == length
    {
        return Arc::clone(known);
    }
    let lists: Vec<Vec<PipingPart>> = fs::read(&path)
        .ok()
        .and_then(|data| serde_json::from_slice(&data).ok())
        .unwrap_or_default();
    let lists: Offers = Arc::new(lists.into_iter().map(Arc::new).collect());
    *read = Some((path, time, length, Arc::clone(&lists)));
    lists
}

/// Keeps what MitCad Cloud offers, a list for each library; an empty one
/// when it offers nothing (more).
pub fn keep_offers(cache: &LibraryCache, lists: &[Vec<PipingPart>]) -> Result<(), VcsError> {
    let path = cache.root.join(OFFERS);
    if lists.is_empty() && !path.exists() {
        return Ok(());
    }
    let data = serde_json::to_vec(lists).map_err(|e| VcsError::Command(e.to_string()))?;
    if fs::read(&path).is_ok_and(|kept| kept == data) {
        return Ok(());
    }
    fs::create_dir_all(&cache.root).map_err(|e| crate::io_error("write", &path, e))?;
    mitcad_model::file::write_atomically(&path, &data)
        .map_err(|e| crate::io_error("write", &path, e))
}

/// How many designs were read for their pipe ends since MitCad started; 0
/// while every piping library has an index that keeps them.
pub fn designs_read() -> usize {
    DESIGNS_READ.load(Ordering::Relaxed)
}

/// The ids of the piping libraries on this computer, and those of them that
/// are for Pro or Enterprise.
pub fn piping_libraries(cache: &LibraryCache) -> Vec<(String, bool)> {
    // (No level is known of one whose licence says that it is a subscriber
    // library's.)
    libraries_here(cache)
        .into_iter()
        .map(|(id, access, _)| (id, access != "everyone"))
        .collect()
}

/// The `piping` block of a component of a library at a version, as its
/// manifest has it.
pub(crate) fn component_piping(
    cache: &LibraryCache,
    request: &mitcad_model::library::LibraryRequest,
) -> Option<Value> {
    let (repo, commit) = cache
        .find(&request.library, &request.url, &request.rev)
        .ok()?;
    let manifest = repo.manifest(commit).ok()?;
    manifest.component(&request.component)?.piping.clone()
}
