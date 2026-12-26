// SPDX-License-Identifier: MIT
//! Community parts (mitcad#2360): a project of the community fetched into
//! this computer's cache of Community parts, for Insert from Community,
//! with its licence and attribution kept beside its designs.
//!
//! Insert from Community is a fork (owner 16.11.2026): a published project
//! is forked from its current publication (`forkPublication`), a draft
//! (mitcad-cloud#54: a project without a publication) from its newest saved
//! files (`forkProject`), each with `reuse` into the account's personal
//! space (an earlier fork of the same in the same place is answered instead
//! of a new one, and the service copies nothing). The fork's files are
//! downloaded as a plain local folder (as `download_copy` does), which
//! nothing uploads from. A part is taken from the cache again without a
//! fork or a download while the designs it names are those of the project
//! now, at the same versions (a publication is a fixed snapshot; a draft's
//! newer save is fetched again). Parts come as MitCad projects only (owner
//! 23.11.2026: no STEP, 3MF or STL). Open from the Community looks at a
//! publication without a fork and keeps it in the same cache
//! ([`crate::community_open`], mitcad#2983).
//!
//! The cache: `<dir>/<service key>/<publication id>/` (a draft's
//! `<dir>/<service key>/draft-<project id>/`) with the fork's files,
//! [`RECORD_FILE`] (where the part came from, its licence and attribution,
//! the designs at their versions, so that a newer publication of the same
//! project can be offered later) and [`ATTRIBUTION_FILE`] (the attribution
//! text the service gives a fork, as its downloads carry it). A fetch that
//! fails or is cancelled removes what it wrote. A folder of a fetch that
//! MitCad's end cut off, or of older versions, is left as it is and the
//! next free name (`<name>-2`, …) is used. A part is fetched once at a
//! time: a second window that asks for it meanwhile waits and takes what
//! the first one kept (mitcad#6498).
//!
//! The JSON command (`core/model-api/src/reference/documents.md`, "MitCad Cloud: the
//! community"): `publication_part`.

use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use mitcad_vcs::remote::Control;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::community::{self, AttributionEntry, Fork, ForkRequest, Maker};
use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, segment};
use crate::turns::{self, Turn};

/// The record of a part, beside its files.
pub const RECORD_FILE: &str = "community-part.json";
/// The attribution text, beside its files.
pub const ATTRIBUTION_FILE: &str = "ATTRIBUTION.txt";
/// The record's `format`.
pub const FORMAT: &str = "mitcad-community-part";
/// The record's `version`.
pub const VERSION: u32 = 1;
/// How many unfinished or older folders of one part are passed over.
const MAX_FOLDERS: u32 = 100;

/// Where a part comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PartSource<'a> {
    /// A published project, by its publication's id or short id.
    Publication(&'a str),
    /// A draft (a project without a publication), by its project id.
    Draft(&'a str),
}

/// The project a part is: its publication's fields, or a draft's.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PartOrigin {
    /// The publication's id ("" for a draft).
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub short_id: String,
    /// Its page on the web ("" none).
    #[serde(default)]
    pub url: String,
    #[serde(default)]
    pub title: String,
    /// The SPDX id.
    #[serde(default)]
    pub licence: String,
    /// The maker's name and handle.
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub author_handle: String,
    /// The original project, whose newer publications can be offered.
    #[serde(default)]
    pub project_id: String,
    #[serde(default)]
    pub project_name: String,
    /// The publication's date, a draft's newest save.
    #[serde(default)]
    pub created_at: String,
    #[serde(default)]
    pub attribution_line: String,
    /// `published` or `draft` (mitcad-cloud#54).
    #[serde(default)]
    pub state: String,
}

/// A design of the part, at the version fetched.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PartDesign {
    /// Relative to the part's folder, with `/`.
    pub path: String,
    #[serde(default)]
    pub file_id: String,
    #[serde(default)]
    pub version_id: String,
    #[serde(default)]
    pub number: i64,
}

/// The fork the part was downloaded from; empty for one Open fetched
/// without a fork ([`crate::community_open`], mitcad#2983).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PartFork {
    pub project_id: String,
    #[serde(default)]
    pub licence: String,
    #[serde(default)]
    pub reused: bool,
}

/// [`RECORD_FILE`]: where a part came from, its licence and attribution.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct PartRecord {
    pub format: String,
    pub version: u32,
    /// The service's address.
    pub service: String,
    pub publication: PartOrigin,
    #[serde(default)]
    pub fork: PartFork,
    #[serde(default)]
    pub attribution: Vec<AttributionEntry>,
    #[serde(default)]
    pub attribution_text: String,
    #[serde(default)]
    pub designs: Vec<PartDesign>,
    #[serde(default)]
    pub fetched_at: String,
}

/// A file of a project's public page (`ProjectFile`).
#[derive(Debug, Clone, Deserialize)]
struct PageFile {
    #[serde(default)]
    file_id: String,
    path: String,
    #[serde(default)]
    version_id: String,
    #[serde(default)]
    number: i64,
    #[serde(default)]
    saved_at: String,
}

/// What a draft's public page (`GET /projects/{id}/public`) gives a part.
#[derive(Debug, Clone, Deserialize)]
struct DraftPage {
    #[serde(default)]
    name: String,
    #[serde(default)]
    title: String,
    #[serde(default)]
    licence: Option<String>,
    #[serde(default)]
    owner: Maker,
    #[serde(default)]
    files: Vec<PageFile>,
}

/// What is wanted of a source: its origin, its designs at their versions
/// now, its folder's name in the cache, and the originals it is made from
/// (a publication's attribution, the oldest first; none for a draft).
pub(crate) struct Wanted {
    pub(crate) origin: PartOrigin,
    pub(crate) designs: Vec<PartDesign>,
    pub(crate) folder: String,
    pub(crate) chain: Vec<AttributionEntry>,
}

fn is_design(path: &str) -> bool {
    path.to_ascii_lowercase().ends_with(".mitcad") && design_path(Path::new("."), path).is_some()
}

pub(crate) fn wanted(service: &Service, source: PartSource<'_>) -> Result<Wanted> {
    match source {
        PartSource::Publication(reference) => {
            let p = community::publication(service, reference)?;
            let id = segment(&p.id)
                .map_err(|_| CloudError::invalid("not a publication of MitCad Cloud"))?
                .to_owned();
            let designs = p
                .designs
                .iter()
                .filter(|design| is_design(&design.path))
                .map(|design| PartDesign {
                    path: design.path.clone(),
                    file_id: design.file_id.clone(),
                    version_id: design.version_id.clone(),
                    number: design.number,
                })
                .collect();
            Ok(Wanted {
                origin: PartOrigin {
                    id: p.id.clone(),
                    short_id: p.short_id.clone(),
                    url: p.url.clone(),
                    title: p.title.clone(),
                    licence: p.licence.clone(),
                    author: p.author.name.clone(),
                    author_handle: p.author.handle.clone(),
                    project_id: p.project_id.clone(),
                    project_name: p.project_name.clone(),
                    created_at: p.created_at.clone(),
                    attribution_line: p.attribution_line.clone(),
                    state: "published".to_owned(),
                },
                designs,
                folder: id,
                chain: p.attribution,
            })
        }
        PartSource::Draft(project) => {
            let id = segment(project)
                .map_err(|_| CloudError::invalid("not a project of MitCad Cloud"))?
                .to_owned();
            let page: DraftPage = community::public(
                service,
                &format!("projects/{id}/public"),
                community::json_of,
            )?;
            let files: Vec<&PageFile> = page.files.iter().filter(|f| is_design(&f.path)).collect();
            let title = if page.title.trim().is_empty() {
                page.name.clone()
            } else {
                page.title.clone()
            };
            let licence = page.licence.clone().unwrap_or_default();
            let newest = files
                .iter()
                .map(|f| f.saved_at.clone())
                .max()
                .unwrap_or_default();
            let attribution_line = format!("{title} by {} ({licence})", page.owner.name);
            Ok(Wanted {
                origin: PartOrigin {
                    title,
                    licence,
                    author: page.owner.name.clone(),
                    author_handle: page.owner.handle.clone(),
                    project_id: id.clone(),
                    project_name: page.name.clone(),
                    created_at: newest,
                    attribution_line,
                    state: "draft".to_owned(),
                    ..PartOrigin::default()
                },
                designs: files
                    .iter()
                    .map(|f| PartDesign {
                        path: f.path.clone(),
                        file_id: f.file_id.clone(),
                        version_id: f.version_id.clone(),
                        number: f.number,
                    })
                    .collect(),
                folder: format!("draft-{id}"),
                chain: Vec::new(),
            })
        }
    }
}

/// The service's folder in the cache: the first 16 hexadecimal digits of
/// the SHA-256 of its address, so that two services' parts never meet.
pub fn service_key(service: &Service) -> String {
    let digest = ring::digest::digest(&ring::digest::SHA256, service.address.as_bytes());
    digest.as_ref()[..8]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// A design's path of the service as one inside the part's folder: relative,
/// with `/`, without `..`; None for any other.
pub fn design_path(folder: &Path, path: &str) -> Option<PathBuf> {
    if path.is_empty() || path.starts_with('/') || path.contains('\\') {
        return None;
    }
    let relative = Path::new(path);
    if !relative
        .components()
        .all(|part| matches!(part, Component::Normal(_)))
    {
        return None;
    }
    Some(folder.join(relative))
}

/// The record in `folder` when it is the part of the same publication or
/// draft with the same designs at the same versions, whole: every design
/// it names is there.
pub fn cached(folder: &Path, origin: &PartOrigin, designs: &[PartDesign]) -> Option<PartRecord> {
    let text = std::fs::read_to_string(folder.join(RECORD_FILE)).ok()?;
    let record: PartRecord = serde_json::from_str(&text).ok()?;
    let versions = |list: &[PartDesign]| {
        let mut pairs: Vec<(String, String)> = list
            .iter()
            .map(|d| (d.path.clone(), d.version_id.clone()))
            .collect();
        pairs.sort();
        pairs
    };
    let whole = record.format == FORMAT
        && record.publication.id == origin.id
        && record.publication.project_id == origin.project_id
        && !record.designs.is_empty()
        && versions(&record.designs) == versions(designs)
        && record
            .designs
            .iter()
            .all(|design| design_path(folder, &design.path).is_some_and(|path| path.is_file()));
    whole.then_some(record)
}

fn non_empty(folder: &Path) -> bool {
    std::fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_some())
}

/// The command's answer: the part's folder, its designs (absolute paths,
/// in the project's order), whether it came from the cache, and its
/// record.
pub fn answer(folder: &Path, record: &PartRecord, from_cache: bool) -> Value {
    let designs: Vec<String> = record
        .designs
        .iter()
        .filter_map(|design| design_path(folder, &design.path))
        .map(|path| path.to_string_lossy().into_owned())
        .collect();
    json!({"root": folder.to_string_lossy(), "designs": designs, "cached": from_cache,
           "part": record})
}

fn now_text() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    mitcad_model::file::utc_text(seconds)
}

/// Where a part is or goes in the cache.
pub(crate) enum Place {
    /// It is there: its folder and its record.
    Kept(PathBuf, Box<PartRecord>),
    /// The first free folder for it (not there yet, or empty).
    Free(PathBuf),
}

/// The turn to fetch `wanted` into the cache under `dir` ([`crate::turns`]),
/// held from before [`place`] until the part is kept.
pub(crate) fn turn(
    service: &Service,
    dir: &Path,
    wanted: &Wanted,
    control: Option<&Control>,
) -> Result<Turn> {
    let folder = dir.join(service_key(service)).join(&wanted.folder);
    turns::take(&format!("part {}", folder.display()), control)
}

/// The place of `wanted` in the cache under `dir`. With `needs_fork` only a
/// part a fork brought counts as kept: Insert from Community is a fork, so
/// one Open fetched without it (mitcad#2983) is not taken for it.
pub(crate) fn place(
    service: &Service,
    dir: &Path,
    wanted: &Wanted,
    needs_fork: bool,
) -> Result<Place> {
    let base = dir.join(service_key(service));
    let mut folder = base.join(&wanted.folder);
    let mut next = 2;
    loop {
        if let Some(record) = cached(&folder, &wanted.origin, &wanted.designs)
            && (!needs_fork || !record.fork.project_id.is_empty())
        {
            return Ok(Place::Kept(folder, Box::new(record)));
        }
        if !non_empty(&folder) {
            return Ok(Place::Free(folder));
        }
        if next > MAX_FOLDERS {
            return Err(CloudError::new(
                ErrorClass::Other,
                "the cache of Community parts holds too many unfinished copies of this part",
            ));
        }
        folder = base.join(format!("{}-{next}", wanted.folder));
        next += 1;
    }
}

/// Those of `designs` whose files came into `folder`; refused when none did.
pub(crate) fn designs_in(folder: &Path, designs: Vec<PartDesign>) -> Result<Vec<PartDesign>> {
    let there: Vec<PartDesign> = designs
        .into_iter()
        .filter(|design| design_path(folder, &design.path).is_some_and(|path| path.is_file()))
        .collect();
    if there.is_empty() {
        return Err(CloudError::new(
            ErrorClass::Other,
            "the part's designs did not come with its files",
        ));
    }
    Ok(there)
}

/// A part's record fetched now from `service`, its fork and attribution
/// still empty.
pub(crate) fn new_record(
    service: &Service,
    publication: PartOrigin,
    designs: Vec<PartDesign>,
) -> PartRecord {
    PartRecord {
        format: FORMAT.to_owned(),
        version: VERSION,
        service: service.address.clone(),
        publication,
        designs,
        fetched_at: now_text(),
        ..PartRecord::default()
    }
}

/// Writes the attribution and the record beside the part's files in
/// `folder`.
pub(crate) fn keep_record(folder: &Path, record: &PartRecord) -> Result<()> {
    let attribution = if record.attribution_text.trim().is_empty() {
        format!("{}\n", record.publication.attribution_line)
    } else {
        record.attribution_text.clone()
    };
    let keep = |name: &str, data: &[u8]| {
        mitcad_model::file::write_atomically(&folder.join(name), data)
            .map_err(|e| CloudError::io("the part could not be kept", &e))
    };
    keep(ATTRIBUTION_FILE, attribution.as_bytes())?;
    // The record last: a folder without it is an unfinished fetch.
    let text = serde_json::to_string_pretty(record)
        .map_err(|e| CloudError::invalid(format!("the part's record: {e}")))?;
    keep(RECORD_FILE, text.as_bytes())
}

/// Insert from Community's fetch: the publication or draft `source` as a
/// part in the cache under `dir` (see the module's text). `licence` is the
/// fork's (one the original allows, "" the original's). A part not in the
/// cache needs an account (the fork's rule): without one it is refused
/// before anything is forked or written.
pub fn fetch(
    service: &Service,
    source: PartSource<'_>,
    licence: &str,
    dir: &Path,
    control: Option<&Control>,
) -> Result<Value> {
    let wanted = wanted(service, source)?;
    if wanted.designs.is_empty() {
        return Err(CloudError::invalid(
            "the project has no MitCad design to insert",
        ));
    }
    let _turn = turn(service, dir, &wanted, control)?;
    let folder = match place(service, dir, &wanted, true)? {
        Place::Kept(folder, record) => return Ok(answer(&folder, &record, true)),
        Place::Free(folder) => folder,
    };
    turns::stop_when_cancelled(control)?;
    let request = ForkRequest {
        licence: licence.to_owned(),
        reuse: true,
        ..ForkRequest::default()
    };
    let fork = match source {
        PartSource::Publication(reference) => community::fork(service, reference, &request)?,
        PartSource::Draft(project) => community::fork_project(service, project, &request)?,
    };
    download_part(service, fork, wanted, licence, &folder, control).inspect_err(|_| {
        // The folder was new or empty: what there is of it is this fetch's
        // own.
        let _ = std::fs::remove_dir_all(&folder);
    })
}

/// The files of `fork` downloaded into `folder` and its record kept beside
/// them.
fn download_part(
    service: &Service,
    fork: Fork,
    wanted: Wanted,
    licence: &str,
    folder: &Path,
    control: Option<&Control>,
) -> Result<Value> {
    turns::stop_when_cancelled(control)?;
    let download = json!({"service": service.address, "id": fork.project.id,
                          "dir": folder.to_string_lossy()});
    crate::api::download_copy(&download, control)?;
    let designs = designs_in(folder, wanted.designs)?;
    let record = PartRecord {
        fork: PartFork {
            project_id: fork.project.id.clone(),
            licence: fork
                .project
                .licence
                .clone()
                .unwrap_or_else(|| licence.to_owned()),
            reused: fork.reused,
        },
        attribution: fork.attribution,
        attribution_text: fork.attribution_text,
        ..new_record(service, wanted.origin, designs)
    };
    keep_record(folder, &record)?;
    Ok(answer(folder, &record, false))
}

/// A command's text field, refused when it is missing or empty.
pub(crate) fn needed<'a>(command: &'a Value, field: &str) -> Result<&'a str> {
    optional(command, field)
        .ok_or_else(|| CloudError::invalid(format!("the command needs \"{field}\"")))
}

fn optional<'a>(command: &'a Value, field: &str) -> Option<&'a str> {
    command
        .get(field)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
}

/// `publication_part`: `service`, `ref` (a publication) or `project` (a
/// draft's project id), `dir` (the cache of Community parts), `licence`
/// (optional).
pub(crate) fn command(command: &Value, control: Option<&Control>) -> Result<Value> {
    let service = Service::parse(needed(command, "service")?)?;
    let source = match (optional(command, "ref"), optional(command, "project")) {
        (Some(reference), _) => PartSource::Publication(reference),
        (None, Some(project)) => PartSource::Draft(project),
        (None, None) => {
            return Err(CloudError::invalid(
                "the command needs \"ref\" or \"project\"",
            ));
        }
    };
    fetch(
        &service,
        source,
        optional(command, "licence").unwrap_or_default(),
        Path::new(needed(command, "dir")?),
        control,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_design_path_stays_in_the_part() {
        let folder = Path::new("/cache/abc/p1");
        assert_eq!(
            design_path(folder, "gears/sun.mitcad"),
            Some(folder.join("gears/sun.mitcad"))
        );
        for bad in [
            "",
            "/etc/passwd",
            "../other/x.mitcad",
            "a/../../x.mitcad",
            "a\\b.mitcad",
            "./x.mitcad",
        ] {
            assert_eq!(design_path(folder, bad), None, "{bad}");
        }
        assert!(is_design("parts/Ring.MITCAD"));
        assert!(!is_design("notes.txt"));
        assert!(!is_design("../x.mitcad"));
    }

    #[test]
    fn two_services_keep_their_parts_apart() {
        let one = Service::parse("https://cloud.example").expect("address");
        let two = Service::parse("https://other.example").expect("address");
        assert_eq!(service_key(&one).len(), 16);
        assert_ne!(service_key(&one), service_key(&two));
        assert_eq!(service_key(&one), service_key(&one));
    }
}
