// SPDX-License-Identifier: MIT
//! The saved form of a drafting drawing (mitcad#4733): the tables and a
//! manifest in the design's JSON, the entities in chunk files named by
//! their content.
//!
//! Each chunk of a space's or a block's store is one file,
//! `.mitcad/drafting/<aa>/<sha256>.json` ([`chunk_path`]): a small JSON
//! object with one entity per line, named by the SHA-256 of its bytes. The
//! manifest lists each space's chunks in draw order by SHA-256 and entity
//! count. A save writes only the chunks whose content tokens changed since
//! the last save ([`SaveCache`]), so an edit of one entity of a million
//! writes one chunk file and changes one line of the manifest; chunks are
//! read back as they were saved, so that the next save gives the same
//! files. A design of one file (no project store) keeps the chunks'
//! entities in the manifest instead ([`save_inline`]).
//!
//! The raw objects a drawing keeps of its file ([`Drafting::objects`]) are
//! chunked the same way, in files of their own format
//! ([`OBJECTS_FORMAT`], the list under `objects`), and so are its
//! constraints ([`Drafting::constraints`], mitcad#4753:
//! [`CONSTRAINTS_FORMAT`], the list under `constraints`).

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt;
use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use mitcad_model_base::Sha256;

use crate::constraint::Constraint;
use crate::entity::Entity;
use crate::handle::HandleSeed;
use crate::header::Header;
use crate::raw::RawObject;
use crate::space::Drafting;
use crate::store::{ChunkToken, Store, StoreItem};
use crate::tables::{BlockDef, Table, Tables};

/// The `format` of a chunk file of entities.
pub const CHUNK_FORMAT: &str = "mitcad-drafting-chunk";
/// The `format` of a chunk file of a drawing's raw objects.
pub const OBJECTS_FORMAT: &str = "mitcad-drafting-objects";
/// The `format` of a chunk file of a drawing's constraints (mitcad#4753).
pub const CONSTRAINTS_FORMAT: &str = "mitcad-drafting-constraints";
/// The newest chunk file version this code reads and the one it writes
/// (2: the entity kinds and raw data of full file fidelity; version 1
/// files are read as they are).
pub const CHUNK_VERSION: u32 = 2;
/// The newest saved drawing version this code reads and the one it writes
/// (4: the constraints, mitcad#4753, so that an older MitCad does not
/// load a drawing without them; 3: the header, its unit and variables,
/// mitcad#4900; 2: raw objects, the further tables, the entities' raw
/// data). Versions 1 to 3 are read as they are: no constraints;
/// millimetres, a new drawing's header, their `CHAIN` line type named
/// `CENTER` before 3.
pub const DRAFTING_VERSION: u32 = 4;
/// The folder of the chunk files in a project.
pub const CHUNK_DIR: &str = ".mitcad/drafting";

/// The path of the chunk file of `sha256` relative to a project's folder:
/// `.mitcad/drafting/<aa>/<sha256>.json`.
pub fn chunk_path(sha256: &Sha256) -> String {
    let name = sha256.to_string();
    format!("{CHUNK_DIR}/{}/{name}.json", &name[..2])
}

/// Where chunk files are kept, by their SHA-256 (a project's
/// `.mitcad/drafting`; the model's B-rep store has the same shape).
pub trait ChunkStore {
    /// The content of the file of `sha256`, or None when the store does not
    /// have it.
    fn get(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>>;
    /// Whether the store has the file of `sha256`.
    fn contains(&self, sha256: &Sha256) -> io::Result<bool>;
    /// Stores the content of the file of `sha256`, whole or not at all. A
    /// file that exists is left as it is.
    fn put(&self, sha256: &Sha256, content: &[u8]) -> io::Result<()>;
}

/// A chunk store in memory, counting the files it was given.
#[derive(Debug, Default)]
pub struct MemoryChunkStore {
    files: Mutex<BTreeMap<Sha256, Vec<u8>>>,
    puts: AtomicUsize,
}

impl MemoryChunkStore {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many files were put that it did not have.
    pub fn written(&self) -> usize {
        self.puts.load(Ordering::Relaxed)
    }

    pub fn len(&self) -> usize {
        self.files.lock().map(|f| f.len()).unwrap_or(0)
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Replaces a file's content (to test a damaged file).
    pub fn overwrite(&self, sha256: &Sha256, content: &[u8]) {
        if let Ok(mut files) = self.files.lock() {
            files.insert(*sha256, content.to_vec());
        }
    }

    /// Takes a file away (to test a missing file).
    pub fn take(&self, sha256: &Sha256) -> Option<Vec<u8>> {
        self.files.lock().ok().and_then(|mut f| f.remove(sha256))
    }
}

fn poisoned() -> io::Error {
    io::Error::other("the chunk store's lock was poisoned")
}

impl ChunkStore for MemoryChunkStore {
    fn get(&self, sha256: &Sha256) -> io::Result<Option<Vec<u8>>> {
        Ok(self
            .files
            .lock()
            .map_err(|_| poisoned())?
            .get(sha256)
            .cloned())
    }

    fn contains(&self, sha256: &Sha256) -> io::Result<bool> {
        Ok(self
            .files
            .lock()
            .map_err(|_| poisoned())?
            .contains_key(sha256))
    }

    fn put(&self, sha256: &Sha256, content: &[u8]) -> io::Result<()> {
        let mut files = self.files.lock().map_err(|_| poisoned())?;
        if !files.contains_key(sha256) {
            files.insert(*sha256, content.to_vec());
            self.puts.fetch_add(1, Ordering::Relaxed);
        }
        Ok(())
    }
}

/// Why a drawing could not be saved or read: what went wrong in words
/// (for a person) and the detail (a path, a digest, the parser's message;
/// for logs and agents).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileError {
    pub message: String,
    pub detail: String,
}

impl FileError {
    fn new(message: &str, detail: impl Into<String>) -> FileError {
        FileError {
            message: message.to_string(),
            detail: detail.into(),
        }
    }
}

impl fmt::Display for FileError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.detail.is_empty() {
            write!(f, "{}", self.message)
        } else {
            write!(f, "{} ({})", self.message, self.detail)
        }
    }
}

impl std::error::Error for FileError {}

/// A chunk in the manifest: its file by SHA-256, or (a design of one
/// file) its entities, and how many entities it has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedChunk {
    /// The SHA-256 of the chunk file, 64 lowercase hexadecimal digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub count: usize,
    /// The entities, when the chunk is kept in the manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entities: Option<Vec<Entity>>,
}

/// A block: its definition and its entities' chunks.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedBlock {
    #[serde(flatten)]
    pub def: BlockDef,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub chunks: Vec<SavedChunk>,
}

/// A drafting drawing as the design's JSON keeps it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedDrafting {
    pub version: u32,
    /// The drawing's header (mitcad#4900; before version 3 none: a new
    /// millimetre drawing's).
    #[serde(default)]
    pub header: Header,
    /// DXF's `$HANDSEED`.
    pub handseed: HandleSeed,
    pub tables: Tables,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<SavedBlock>,
    /// The model space's chunks in draw order.
    #[serde(default)]
    pub model: Vec<SavedChunk>,
    /// The paper spaces' chunks by their sheets' keys.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub papers: BTreeMap<String, Vec<SavedChunk>>,
    /// The raw objects' chunks in the file's order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub objects: Vec<SavedObjects>,
    /// The constraints' chunks (mitcad#4753; none before version 4).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub constraints: Vec<SavedConstraints>,
}

/// A chunk of constraints in the manifest (mitcad#4753): its file by
/// SHA-256, or (a design of one file) its constraints, and how many
/// constraints it has.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedConstraints {
    /// The SHA-256 of the chunk file, 64 lowercase hexadecimal digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub count: usize,
    /// The constraints, when the chunk is kept in the manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub constraints: Option<Vec<Constraint>>,
}

/// A chunk of raw objects in the manifest: its file by SHA-256, or (a
/// design of one file) its objects, and how many objects it has.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SavedObjects {
    /// The SHA-256 of the chunk file, 64 lowercase hexadecimal digits.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sha256: Option<String>,
    pub count: usize,
    /// The objects, when the chunk is kept in the manifest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub objects: Option<Vec<RawObject>>,
}

impl SavedDrafting {
    /// The SHA-256 texts of its chunks, entities' and objects', in order
    /// (None for a chunk kept in the manifest).
    fn chunk_files(&self) -> impl Iterator<Item = Option<&str>> + '_ {
        self.model
            .iter()
            .chain(self.papers.values().flatten())
            .chain(self.blocks.iter().flat_map(|b| b.chunks.iter()))
            .map(|c| c.sha256.as_deref().filter(|_| c.entities.is_none()))
            .chain(
                self.objects
                    .iter()
                    .map(|c| c.sha256.as_deref().filter(|_| c.objects.is_none())),
            )
            .chain(
                self.constraints
                    .iter()
                    .map(|c| c.sha256.as_deref().filter(|_| c.constraints.is_none())),
            )
    }

    /// The chunk files it names, each once, for the project's store
    /// (version control adds them with the design, mitcad#4734).
    pub fn references(&self) -> Vec<Sha256> {
        let mut seen = HashSet::new();
        let mut out = Vec::new();
        for text in self.chunk_files().flatten() {
            if let Ok(sha) = text.parse::<Sha256>()
                && seen.insert(sha)
            {
                out.push(sha);
            }
        }
        out
    }

    /// Whether every chunk keeps its entities or objects in the manifest
    /// (a design of one file): it then loads without a store.
    pub fn is_inline(&self) -> bool {
        self.chunk_files().all(|f| f.is_none())
    }
}

/// What the last save wrote: chunk files by content token, so that the
/// next save neither encodes nor writes a chunk that has not changed.
/// One cache per drawing and store; a cache of another drawing only costs
/// encoding.
#[derive(Clone, Debug, Default)]
pub struct SaveCache {
    chunks: HashMap<ChunkToken, (Sha256, usize)>,
}

impl SaveCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// How many chunks it knows.
    pub fn len(&self) -> usize {
        self.chunks.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chunks.is_empty()
    }
}

/// What a save did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SaveReport {
    /// Chunks in the drawing.
    pub chunks: usize,
    /// Chunks encoded again (their tokens were new to the cache).
    pub encoded: usize,
    /// Chunk files written (the store did not have them).
    pub written: usize,
}

#[derive(Serialize)]
struct ChunkHead {
    format: &'static str,
    version: u32,
}

/// A chunk file's format and version, its list passed over.
#[derive(Deserialize)]
struct ChunkFileHead {
    format: String,
    version: u32,
}

#[derive(Deserialize)]
struct ChunkFile<T> {
    #[serde(default = "Option::default")]
    entities: Option<Vec<T>>,
    #[serde(default = "Option::default")]
    objects: Option<Vec<T>>,
    #[serde(default = "Option::default")]
    constraints: Option<Vec<T>>,
}

/// What a chunk file keeps: entities, or a drawing's raw objects.
trait Kept: StoreItem + Serialize + DeserializeOwned {
    /// The `format` of its chunk files.
    const FORMAT: &'static str;
    /// The key of its list in a chunk file.
    const KEY: &'static str;
    /// Its chunk in the manifest.
    type Saved;
    fn saved(sha256: Option<String>, count: usize, items: Option<Vec<Self>>) -> Self::Saved;
    fn parts(saved: &Self::Saved) -> (Option<&str>, usize, Option<&Vec<Self>>);
}

impl Kept for Entity {
    const FORMAT: &'static str = CHUNK_FORMAT;
    const KEY: &'static str = "entities";
    type Saved = SavedChunk;

    fn saved(sha256: Option<String>, count: usize, entities: Option<Vec<Entity>>) -> SavedChunk {
        SavedChunk {
            sha256,
            count,
            entities,
        }
    }

    fn parts(saved: &SavedChunk) -> (Option<&str>, usize, Option<&Vec<Entity>>) {
        (
            saved.sha256.as_deref(),
            saved.count,
            saved.entities.as_ref(),
        )
    }
}

impl Kept for RawObject {
    const FORMAT: &'static str = OBJECTS_FORMAT;
    const KEY: &'static str = "objects";
    type Saved = SavedObjects;

    fn saved(
        sha256: Option<String>,
        count: usize,
        objects: Option<Vec<RawObject>>,
    ) -> SavedObjects {
        SavedObjects {
            sha256,
            count,
            objects,
        }
    }

    fn parts(saved: &SavedObjects) -> (Option<&str>, usize, Option<&Vec<RawObject>>) {
        (saved.sha256.as_deref(), saved.count, saved.objects.as_ref())
    }
}

impl Kept for Constraint {
    const FORMAT: &'static str = CONSTRAINTS_FORMAT;
    const KEY: &'static str = "constraints";
    type Saved = SavedConstraints;

    fn saved(
        sha256: Option<String>,
        count: usize,
        constraints: Option<Vec<Constraint>>,
    ) -> SavedConstraints {
        SavedConstraints {
            sha256,
            count,
            constraints,
        }
    }

    fn parts(saved: &SavedConstraints) -> (Option<&str>, usize, Option<&Vec<Constraint>>) {
        (
            saved.sha256.as_deref(),
            saved.count,
            saved.constraints.as_ref(),
        )
    }
}

/// A chunk file's bytes: `{"format":…,"version":2,"<key>":[`, one item
/// per line, `]}`.
fn encode_items<'a, T: Kept + 'a>(
    items: impl IntoIterator<Item = &'a T>,
) -> Result<Vec<u8>, FileError> {
    let head = serde_json::to_string(&ChunkHead {
        format: T::FORMAT,
        version: CHUNK_VERSION,
    })
    .map_err(|e| FileError::new("A drafting chunk could not be written", e.to_string()))?;
    // `{"format":…,"version":2}` without its closing brace.
    let mut out = head.into_bytes();
    out.pop();
    out.extend_from_slice(format!(",\"{}\":[", T::KEY).as_bytes());
    for (i, item) in items.into_iter().enumerate() {
        let separator: &[u8] = if i == 0 { b"\n" } else { b",\n" };
        out.extend_from_slice(separator);
        serde_json::to_writer(&mut out, item).map_err(|err| {
            FileError::new(
                "A drafting entity could not be written",
                format!("{}: {err}", item.handle()),
            )
        })?;
    }
    out.extend_from_slice(b"\n]}\n");
    Ok(out)
}

/// A chunk file's items.
fn decode_items<T: Kept>(bytes: &[u8]) -> Result<Vec<T>, FileError> {
    let damaged = |e: serde_json::Error| {
        FileError::new("A drafting chunk of the design is damaged", e.to_string())
    };
    let head: ChunkFileHead = serde_json::from_slice(bytes).map_err(damaged)?;
    if head.format != T::FORMAT {
        return Err(FileError::new(
            "A drafting chunk of the design is not one",
            format!("format “{}”", head.format),
        ));
    }
    if head.version > CHUNK_VERSION {
        return Err(FileError::new(
            "A drafting chunk of the design was saved by a newer MitCad",
            format!("version {}", head.version),
        ));
    }
    let file: ChunkFile<T> = serde_json::from_slice(bytes).map_err(damaged)?;
    let items = match T::KEY {
        "objects" => file.objects,
        "constraints" => file.constraints,
        _ => file.entities,
    };
    items.ok_or_else(|| {
        FileError::new(
            "A drafting chunk of the design is damaged",
            format!("no “{}”", T::KEY),
        )
    })
}

/// A chunk file's bytes: `{"format":…,"version":2,"entities":[`, one
/// entity per line, `]}`.
pub fn encode_chunk<'a>(
    entities: impl IntoIterator<Item = &'a Entity>,
) -> Result<Vec<u8>, FileError> {
    encode_items(entities)
}

/// A chunk file's entities.
pub fn decode_chunk(bytes: &[u8]) -> Result<Vec<Entity>, FileError> {
    decode_items(bytes)
}

/// An objects chunk file's bytes: `{"format":"mitcad-drafting-objects",
/// "version":2,"objects":[`, one object per line, `]}`.
pub fn encode_objects<'a>(
    objects: impl IntoIterator<Item = &'a RawObject>,
) -> Result<Vec<u8>, FileError> {
    encode_items(objects)
}

/// An objects chunk file's objects.
pub fn decode_objects(bytes: &[u8]) -> Result<Vec<RawObject>, FileError> {
    decode_items(bytes)
}

/// A save's state: the store and caches it writes with, and its report.
struct Saving<'a> {
    store: &'a dyn ChunkStore,
    cache: &'a SaveCache,
    next: SaveCache,
    report: SaveReport,
}

impl Saving<'_> {
    /// A store's chunks: their files written (only those the store does
    /// not have, encoding only those whose tokens the cache does not
    /// know), in the manifest by SHA-256.
    fn chunks<T: Kept>(&mut self, s: &Store<T>) -> Result<Vec<T::Saved>, FileError> {
        let mut out = Vec::with_capacity(s.chunk_count());
        for chunk in s.chunks() {
            self.report.chunks += 1;
            let token = chunk.token();
            let mut reused = self.cache.chunks.get(&token).copied();
            // A file taken away since: encode and write it again.
            if let Some((sha, _)) = reused
                && !self.store.contains(&sha).map_err(store_error)?
            {
                reused = None;
            }
            let (sha, count) = match reused {
                Some(known) => known,
                None => {
                    self.report.encoded += 1;
                    let bytes = encode_items(chunk.items().iter().map(|e| &**e))?;
                    let sha = Sha256::of(&bytes);
                    if !self.store.contains(&sha).map_err(store_error)? {
                        self.store.put(&sha, &bytes).map_err(store_error)?;
                        self.report.written += 1;
                    }
                    (sha, chunk.len())
                }
            };
            self.next.chunks.insert(token, (sha, count));
            out.push(T::saved(Some(sha.to_string()), count, None));
        }
        Ok(out)
    }
}

/// Saves a drawing: its chunks into `store` (only those the store does
/// not have, encoding only those whose tokens `cache` does not know) and
/// its manifest.
pub fn save(
    d: &Drafting,
    store: &dyn ChunkStore,
    cache: &mut SaveCache,
) -> Result<(SavedDrafting, SaveReport), FileError> {
    let mut saving = Saving {
        store,
        cache: &*cache,
        next: SaveCache::new(),
        report: SaveReport::default(),
    };
    let model = saving.chunks(&d.model)?;
    let mut papers = BTreeMap::new();
    for (key, paper) in &d.papers {
        papers.insert(key.clone(), saving.chunks(paper)?);
    }
    let mut blocks = Vec::new();
    for block in d.tables.blocks.iter() {
        blocks.push(SavedBlock {
            def: bare(block),
            chunks: saving.chunks(&block.entities)?,
        });
    }
    let objects = saving.chunks(&d.objects)?;
    let constraints = saving.chunks(&d.constraints)?;
    let Saving { next, report, .. } = saving;
    *cache = next;
    let saved = SavedDrafting {
        version: DRAFTING_VERSION,
        header: (*d.header).clone(),
        handseed: d.seed,
        tables: bare_tables(&d.tables),
        blocks,
        model,
        papers,
        objects,
        constraints,
    };
    Ok((saved, report))
}

/// A store's chunks with their items in the manifest.
fn inline<T: Kept>(s: &Store<T>) -> Vec<T::Saved> {
    s.chunks()
        .map(|c| {
            let items = c.items().iter().map(|e| (**e).clone()).collect();
            T::saved(None, c.len(), Some(items))
        })
        .collect()
}

/// Saves a drawing with its entities and objects in the manifest (a
/// design of one file), chunk by chunk as the stores hold them.
pub fn save_inline(d: &Drafting) -> SavedDrafting {
    SavedDrafting {
        version: DRAFTING_VERSION,
        header: (*d.header).clone(),
        handseed: d.seed,
        tables: bare_tables(&d.tables),
        blocks: d
            .tables
            .blocks
            .iter()
            .map(|b| SavedBlock {
                def: bare(b),
                chunks: inline(&b.entities),
            })
            .collect(),
        model: inline(&d.model),
        papers: d
            .papers
            .iter()
            .map(|(k, p)| (k.clone(), inline(p)))
            .collect(),
        objects: inline(&d.objects),
        constraints: inline(&d.constraints),
    }
}

/// A block's definition without its entities (saved in its chunks).
fn bare(block: &BlockDef) -> BlockDef {
    BlockDef {
        entities: Store::new(),
        ..block.clone()
    }
}

/// The tables without the blocks (saved beside them).
fn bare_tables(tables: &Tables) -> Tables {
    Tables {
        blocks: Table::new(),
        ..tables.clone()
    }
}

fn store_error(e: io::Error) -> FileError {
    FileError::new(
        "The design's drafting chunks could not be reached",
        e.to_string(),
    )
}

/// Reads a saved drawing, its chunk files from `store` (None for a design
/// of one file, whose chunks are in the manifest). Each chunk file is
/// checked against its SHA-256 and entity count. With a cache, the next
/// save writes nothing for the chunks read. Saved forms of older versions
/// are read as they are (version 1 had no objects, versions 1 and 2 no
/// header: millimetres).
pub fn load(
    saved: &SavedDrafting,
    store: Option<&dyn ChunkStore>,
    cache: Option<&mut SaveCache>,
) -> Result<Drafting, FileError> {
    if saved.version > DRAFTING_VERSION {
        return Err(FileError::new(
            "The design's drafting was saved by a newer MitCad",
            format!("version {}", saved.version),
        ));
    }
    let mut next = SaveCache::new();
    let model = load_store::<Entity>(&saved.model, "model space", store, &mut next)?;
    let mut papers = BTreeMap::new();
    for (key, chunks) in &saved.papers {
        papers.insert(
            key.clone(),
            load_store::<Entity>(chunks, key.as_str(), store, &mut next)?,
        );
    }
    let mut tables = bare_tables(&saved.tables);
    // Before mitcad#4900 a new drawing named its long-dash dotted line
    // type `CHAIN`, no standard name.
    if saved.version < 3 {
        tables.rename_old_chain();
    }
    for block in &saved.blocks {
        let mut def = block.def.clone();
        def.entities =
            load_store::<Entity>(&block.chunks, block.def.name.as_str(), store, &mut next)?;
        if tables.blocks.insert(def).is_some() {
            return Err(FileError::new(
                "The design's drafting has a block twice",
                format!("handle {}", block.def.handle),
            ));
        }
    }
    let objects = load_store::<RawObject>(&saved.objects, "objects", store, &mut next)?;
    let constraints =
        load_store::<Constraint>(&saved.constraints, "constraints", store, &mut next)?;
    let mut d = Drafting {
        header: Arc::new(saved.header.clone()),
        tables: Arc::new(tables),
        model,
        papers,
        objects,
        seed: saved.handseed,
        constraints,
        standing: Default::default(),
    };
    let handles = d.handles();
    let mut seen = HashSet::with_capacity(handles.len());
    for h in handles {
        if !seen.insert(h) {
            return Err(FileError::new(
                "The design's drafting uses a handle twice",
                format!("handle {h}"),
            ));
        }
        d.seed.reserve(h);
    }
    if let Some(cache) = cache {
        *cache = next;
    }
    Ok(d)
}

/// A store from its saved chunks, each checked; the chunks read from
/// files are remembered in `next` under their new tokens.
fn load_store<T: Kept>(
    chunks: &[T::Saved],
    what: &str,
    store: Option<&dyn ChunkStore>,
    next: &mut SaveCache,
) -> Result<Store<T>, FileError> {
    let mut lists: Vec<Vec<T>> = Vec::with_capacity(chunks.len());
    let mut digests: Vec<(usize, Option<Sha256>)> = Vec::with_capacity(chunks.len());
    for chunk in chunks {
        let (sha256, count, items) = T::parts(chunk);
        let (items, sha) = read_items::<T>(sha256, items, store)?;
        if items.len() != count {
            return Err(FileError::new(
                "A drafting chunk of the design is damaged",
                format!(
                    "{what}: {} entities where the design has {count}",
                    items.len()
                ),
            ));
        }
        lists.push(items);
        digests.push((count, sha));
    }
    let s = Store::from_chunks(lists).map_err(|h| {
        FileError::new(
            "The design's drafting has an entity twice",
            format!("{what}: handle {h}"),
        )
    })?;
    // The store holds the chunks as saved (no empty one, none split):
    // remember their files under their new tokens.
    let kept: Vec<(usize, Sha256)> = digests
        .iter()
        .filter(|(count, _)| *count > 0)
        .filter_map(|(count, d)| d.map(|d| (*count, d)))
        .collect();
    if kept.len() == s.chunk_count() && s.chunks().zip(&kept).all(|(c, k)| c.len() == k.0) {
        for (c, (count, sha)) in s.chunks().zip(kept) {
            next.chunks.insert(c.token(), (sha, count));
        }
    }
    Ok(s)
}

/// A chunk's items and its file's SHA-256 (None when kept in the
/// manifest).
fn read_items<T: Kept>(
    sha256: Option<&str>,
    items: Option<&Vec<T>>,
    store: Option<&dyn ChunkStore>,
) -> Result<(Vec<T>, Option<Sha256>), FileError> {
    if let Some(items) = items {
        return Ok((items.clone(), None));
    }
    let Some(text) = sha256 else {
        return Err(FileError::new(
            "A drafting chunk of the design names no file",
            "",
        ));
    };
    let sha: Sha256 = text
        .parse()
        .map_err(|e: String| FileError::new("A drafting chunk of the design is damaged", e))?;
    let path = chunk_path(&sha);
    let Some(store) = store else {
        return Err(FileError::new(
            "The design's drafting chunks are not with it",
            path,
        ));
    };
    let Some(bytes) = store.get(&sha).map_err(store_error)? else {
        return Err(FileError::new(
            "A drafting chunk of the design is missing",
            path,
        ));
    };
    if Sha256::of(&bytes) != sha {
        return Err(FileError::new(
            "A drafting chunk of the design is damaged",
            path,
        ));
    }
    Ok((decode_items(&bytes)?, Some(sha)))
}
