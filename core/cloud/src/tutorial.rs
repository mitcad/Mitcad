// SPDX-License-Identifier: MIT
//! Tutorial courses of MitCad Cloud (mitcad#2401; the service's side is
//! mitcad-cloud#60): a course is a tutorials folder (docs/tutorials.md:
//! `mitcad-tutorials.json` and one folder per tutorial in `tutorials/`)
//! published in MitCad Cloud, whose lessons are its tutorials. The app
//! fetches a course only from its own configured service, by the course's
//! id (a link's `publication`, [`crate::link`]), never from an address.
//!
//! - `GET /tutorials/{id}` (public): the course, its newest version, its
//!   package's SHA-256 and size and its lessons in the course's order.
//! - `GET /tutorials/{id}/versions/{n}/package` (an account's download; a
//!   service may allow it without a sign-in): the version's zip, whose
//!   SHA-256 must be the course's `package.sha256` (and its
//!   `X-Content-SHA256`) before anything of it is written.
//!
//! A course is installed into the tutorial store (the folder the app
//! installs tutorials into) under `_cloud/<course id>/` ([`CLOUD_DIR`]: a
//! name no tutorial id can have), unpacked there and nowhere else: every
//! path is checked as one path inside the course's folder ([`package_path`]:
//! no absolute paths, `..`, backslashes, colons, control characters or names
//! a system reserves), symbolic links and other special files are refused,
//! two paths that differ only in case are refused, and the service's limits
//! apply ([`MAX_PACKAGE`], [`MAX_FILES`], [`MAX_FILE`], and the app's own per
//! tutorial). The package is unpacked into a new folder beside it and put in
//! place only when all of it is written. Beside it `.mitcad-cloud-course.json`
//! ([`COURSE_MARK`]) records the service, the course, its version and hash.
//!
//! The JSON commands (`core/model-api/src/reference/documents.md`, "MitCad Cloud:
//! tutorial courses"): `tutorial_courses` (the installed courses and their
//! lessons, no network), `tutorial_course_install` (a course installed or
//! brought up to date) and `tutorial_courses_update` (Help › Tutorials ›
//! Update: each installed course of the service updated when the service
//! has a newer version, removed when the service no longer serves it). A
//! link's `link_target` reads the course and its lesson with [`target`].

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use mitcad_vcs::library::manifest::{read_json, valid_path};
use mitcad_vcs::library::tutorials::{
    TUTORIAL_MANIFEST, TUTORIALS_DIR, TUTORIALS_FORMAT, TUTORIALS_MANIFEST, TutorialManifest,
    TutorialsManifest,
};
use mitcad_vcs::remote::Control;
use mitcad_zip::Archive;
use reqwest::blocking::Response;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::community::{self, Maker};
use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, failure, segment};
use crate::link::{is_id, is_lesson};
use crate::turns::{self, Turn};
use crate::workcopy::sha256_hex;

/// The tutorial store's folder of MitCad Cloud's courses: a name that is no
/// tutorial's id, so a course never meets a tutorial of a git source.
pub const CLOUD_DIR: &str = "_cloud";
/// What an installed course's folder records of where it came from.
pub const COURSE_MARK: &str = ".mitcad-cloud-course.json";
/// The largest package downloaded, and the most its files hold unpacked
/// (the service's `tutorials.max_package_bytes`).
pub const MAX_PACKAGE: u64 = 200 << 20;
/// The most entries of a package, its files and its folders' own entries
/// together (the service's `tutorials.max_files`).
pub const MAX_FILES: usize = 5000;
/// The largest file of a package (the service's `tutorials.max_file_bytes`).
pub const MAX_FILE: u64 = 100 << 20;
/// The most files and bytes of one tutorial (docs/tutorials.md, as a git
/// source's).
const MAX_TUTORIAL_FILES: usize = 2000;
const MAX_TUTORIAL_BYTES: u64 = 100 << 20;
/// The longest path of a package, in bytes.
const MAX_PATH: usize = 255;

/// A course's package: its SHA-256 and size.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PackageRef {
    pub sha256: String,
    pub size: u64,
}

/// `mitcad-tutorials.json`'s name and description, as the service read
/// them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CourseInfo {
    pub name: String,
    pub description: String,
}

/// A lesson of a course (one of its tutorials) as the service lists it.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lesson {
    /// The tutorial's id: the link's `lesson`.
    pub id: String,
    pub title: String,
    pub description: String,
    pub language: String,
    pub version: String,
    pub min_mitcad: String,
    pub license: String,
    pub start: String,
}

/// `GET /tutorials/{id}`: a course (the service's `Tutorial`), the fields
/// the app reads.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Course {
    /// The publication's id: the link's `publication`.
    pub id: String,
    pub short_id: String,
    /// The course's page.
    pub url: String,
    pub title: String,
    pub licence: String,
    pub author: Maker,
    /// Hidden by moderation (only its author and staff are answered).
    pub hidden: bool,
    /// The version shown: the newest.
    pub version: u64,
    pub package: PackageRef,
    pub course: CourseInfo,
    /// In the course's order.
    pub lessons: Vec<Lesson>,
}

impl Course {
    /// The author's name as people read it.
    fn author_name(&self) -> String {
        if self.author.name.trim().is_empty() {
            self.author.handle.clone()
        } else {
            self.author.name.clone()
        }
    }

    fn title_or_name(&self) -> String {
        if self.title.trim().is_empty() {
            self.course.name.clone()
        } else {
            self.title.clone()
        }
    }
}

/// What an installed course's folder records ([`COURSE_MARK`]).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InstalledCourse {
    /// The service's address, as the app's setting has it.
    pub service: String,
    pub publication: String,
    pub short_id: String,
    pub title: String,
    pub author: String,
    pub licence: String,
    /// The course's page on the service.
    pub url: String,
    pub version: u64,
    pub sha256: String,
    /// The lessons' ids in the course's order.
    pub lessons: Vec<String>,
    pub installed_at: String,
}

fn not_found(message: &str) -> CloudError {
    CloudError::new(ErrorClass::NotFound, message)
}

fn damaged(message: impl Into<String>) -> CloudError {
    CloudError::new(ErrorClass::Other, message)
}

fn refused(message: impl Into<String>) -> CloudError {
    CloudError::new(ErrorClass::Invalid, message)
}

fn is_sha256(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// `GET /tutorials/{id}`: the course as the service has it now. A course
/// the service does not serve (hidden, removed, never there) is not found;
/// an answer about another course, without a version or a hash, or with a
/// lesson whose id is not a tutorial's, is refused.
pub fn course(service: &Service, publication: &str) -> Result<Course> {
    if !is_id(publication) {
        return Err(refused("not a course of MitCad Cloud"));
    }
    let path = format!("tutorials/{}", segment(publication)?);
    let course: Course = community::public(service, &path, community::json_of)?;
    if course.hidden {
        return Err(not_found("the course is not available"));
    }
    if !course.id.eq_ignore_ascii_case(publication) {
        return Err(damaged("MitCad Cloud answered with another course"));
    }
    if course.version == 0 || !is_sha256(&course.package.sha256) {
        return Err(damaged("MitCad Cloud named no version of the course"));
    }
    if let Some(bad) = course.lessons.iter().find(|l| !is_lesson(&l.id)) {
        return Err(damaged(format!(
            "the course has a lesson that is not a tutorial's id: {:?}",
            bad.id
        )));
    }
    Ok(course)
}

/// `link_target` of `mitcad://cloud/tutorial`: the course and the lesson
/// it starts (the link's, else the course's first), with the titles and
/// the author as the service has them (never the link's). Nothing of the
/// package is fetched.
pub fn target(service: &Service, publication: &str, lesson: Option<&str>) -> Result<Value> {
    let course = course(service, publication)?;
    let chosen = match lesson {
        Some(id) => course
            .lessons
            .iter()
            .find(|l| l.id == id)
            .ok_or_else(|| not_found("the lesson is not in that course"))?,
        None => course
            .lessons
            .first()
            .ok_or_else(|| not_found("the course has no lessons"))?,
    };
    let title = if chosen.title.trim().is_empty() {
        chosen.id.clone()
    } else {
        chosen.title.clone()
    };
    Ok(json!({"target": {
        "kind": "tutorial", "title": title, "author": course.author_name(),
        "course": {"id": course.id.to_ascii_lowercase(), "short_id": course.short_id,
                   "title": course.title_or_name(), "version": course.version,
                   "sha256": course.package.sha256.to_ascii_lowercase(),
                   "size": course.package.size, "licence": course.licence,
                   "url": course.url, "lessons": course.lessons.len()},
        "lesson": {"id": chosen.id, "title": title, "version": chosen.version,
                   "min_mitcad": chosen.min_mitcad, "license": chosen.license,
                   "named": lesson.is_some()},
    }}))
}

/// The package's bytes and the `X-Content-SHA256` the service gave with
/// them.
fn read_package(response: Response) -> Result<(Vec<u8>, Option<String>)> {
    use std::io::Read;
    if !response.status().is_success() {
        return Err(failure(response));
    }
    let header = response
        .headers()
        .get("x-content-sha256")
        .and_then(|value| value.to_str().ok())
        .map(|value| value.trim().to_ascii_lowercase());
    let mut data = Vec::new();
    response
        .take(MAX_PACKAGE + 1)
        .read_to_end(&mut data)
        .map_err(|e| {
            CloudError::new(ErrorClass::Network, format!("the download broke off: {e}"))
        })?;
    if data.len() as u64 > MAX_PACKAGE {
        return Err(CloudError::new(
            ErrorClass::TooLarge,
            "the course is larger than MitCad takes",
        ));
    }
    Ok((data, header))
}

/// The package of `course`'s version, its hash checked: the course's, and
/// the service's header when it gave one.
fn download(service: &Service, course: &Course) -> Result<Vec<u8>> {
    let path = format!(
        "tutorials/{}/versions/{}/package",
        segment(&course.id)?,
        course.version
    );
    let account = community::has_account(service);
    let (data, header) = match community::public(service, &path, read_package) {
        Ok(answer) => answer,
        // Without an account the service asks for one: the app signs in
        // and asks again.
        Err(error) if !account && error.class == ErrorClass::SignInEnded => {
            return Err(CloudError::new(
                ErrorClass::SignedOut,
                "downloading the course needs a MitCad Cloud account",
            )
            .with_detail(json!({"code": "sign_in_needed"})));
        }
        Err(error) => return Err(error),
    };
    let expected = course.package.sha256.to_ascii_lowercase();
    let actual = sha256_hex(&data);
    if actual != expected || header.as_deref().is_some_and(|h| h != expected) {
        return Err(damaged("the download of the course was damaged"));
    }
    Ok(data)
}

/// Windows' reserved device names, refused as a file's or folder's name on
/// every system (a package is the same everywhere).
fn reserved(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part).to_ascii_lowercase();
    matches!(stem.as_str(), "con" | "prn" | "aux" | "nul")
        || ((stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.len() == 4
            && stem.as_bytes()[3].is_ascii_digit())
}

/// Whether `path` (a package's entry, `/`-separated, without a trailing
/// slash) is a path inside the course's folder that every system writes as
/// it is: relative, no `.`, `..` or `.git`, no backslashes, colons, control
/// characters or `*?"<>|`, no name ending in a dot or space and no reserved
/// device name, at most [`MAX_PATH`] bytes.
pub fn package_path(path: &str) -> bool {
    valid_path(path)
        && path.len() <= MAX_PATH
        && !path
            .chars()
            .any(|c| c.is_control() || matches!(c, '*' | '?' | '"' | '<' | '>' | '|'))
        && path
            .split('/')
            .all(|part| !part.ends_with('.') && !part.ends_with(' ') && !reserved(part))
}

/// The tutorial of `path` (`tutorials/<id>/…`), if it is in one.
fn tutorial_of(path: &str) -> Option<&str> {
    let mut parts = path.split('/');
    if parts.next() != Some(TUTORIALS_DIR) {
        return None;
    }
    let id = parts.next()?;
    parts.next().map(|_| id)
}

/// Unpacks the package `data` into the new folder `dir`, within the
/// limits; the files written.
pub fn unpack(data: Vec<u8>, dir: &Path) -> Result<usize> {
    let archive =
        Archive::new(data).map_err(|e| damaged(format!("the course is no package: {e}")))?;
    let over_limits = || {
        CloudError::new(
            ErrorClass::TooLarge,
            format!(
                "the course is over MitCad's limits ({MAX_FILES} files and folders, {} MB a file, {} MB in all)",
                MAX_FILE >> 20,
                MAX_PACKAGE >> 20
            ),
        )
    };
    // Every entry counts, a folder's too (mitcad#2680), before anything is
    // written.
    if archive.entries().len() > MAX_FILES {
        return Err(over_limits());
    }
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut per_tutorial: BTreeMap<String, (usize, u64)> = BTreeMap::new();
    let (mut files, mut bytes) = (0usize, 0u64);
    fs::create_dir_all(dir).map_err(|e| CloudError::io("cannot make the course's folder", &e))?;
    for entry in archive.entries() {
        if entry.is_special() {
            return Err(refused(format!(
                "{} is a link or a special file; a course holds files",
                entry.name
            )));
        }
        let name = entry.name.strip_suffix('/').unwrap_or(&entry.name);
        if !package_path(name) {
            return Err(refused(format!(
                "{:?} is not a path inside the course",
                entry.name
            )));
        }
        // Two paths that differ only in case would be one file on Windows
        // and macOS.
        if !seen.insert(name.to_lowercase()) {
            return Err(refused(format!(
                "{name} is in the course twice (perhaps in another case)"
            )));
        }
        let mut path = dir.to_path_buf();
        for part in name.split('/') {
            path.push(part);
        }
        if entry.is_dir() {
            fs::create_dir_all(&path)
                .map_err(|e| CloudError::io("cannot make a folder of the course", &e))?;
            continue;
        }
        files += 1;
        bytes = bytes.saturating_add(entry.size);
        if entry.size > MAX_FILE || bytes > MAX_PACKAGE {
            return Err(over_limits());
        }
        if let Some(tutorial) = tutorial_of(name) {
            let counts = per_tutorial.entry(tutorial.to_owned()).or_default();
            counts.0 += 1;
            counts.1 = counts.1.saturating_add(entry.size);
            if counts.0 > MAX_TUTORIAL_FILES || counts.1 > MAX_TUTORIAL_BYTES {
                return Err(CloudError::new(
                    ErrorClass::TooLarge,
                    format!(
                        "a tutorial has at most {MAX_TUTORIAL_FILES} files and {} MB",
                        MAX_TUTORIAL_BYTES >> 20
                    ),
                ));
            }
        }
        let content = archive
            .read_with_limit(entry, MAX_FILE)
            .map_err(|e| damaged(format!("{name} of the course cannot be read: {e}")))?;
        if content.len() as u64 != entry.size {
            return Err(damaged(format!("{name} of the course is damaged")));
        }
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| CloudError::io("cannot make a folder of the course", &e))?;
        }
        fs::write(&path, &content)
            .map_err(|e| CloudError::io("cannot write a file of the course", &e))?;
    }
    Ok(files)
}

/// The course's folder in the store `root`.
pub fn course_folder(root: &Path, publication: &str) -> PathBuf {
    root.join(CLOUD_DIR).join(publication.to_ascii_lowercase())
}

/// The installed course at `folder`, if its record is there and names the
/// folder's own course.
pub fn installed(folder: &Path) -> Option<InstalledCourse> {
    let data = fs::read(folder.join(COURSE_MARK)).ok()?;
    let mark: InstalledCourse = serde_json::from_slice(&data).ok()?;
    let name = folder.file_name()?.to_str()?;
    (is_id(&mark.publication) && mark.publication == name).then_some(mark)
}

/// The lessons of the course at `folder` (its tutorials' manifests, those
/// with problems apart), in `order` first, then by title; each with its
/// folder and its first page.
fn lessons(folder: &Path, order: &[String]) -> (Vec<Value>, Vec<String>) {
    let mut found: Vec<TutorialManifest> = Vec::new();
    let mut problems = Vec::new();
    match fs::read(folder.join(TUTORIALS_MANIFEST)) {
        Ok(data) => match read_json::<TutorialsManifest>(&data, TUTORIALS_MANIFEST) {
            Ok(manifest) if manifest.format == TUTORIALS_FORMAT && manifest.version == 1 => {}
            Ok(_) => problems.push(format!(
                "{TUTORIALS_MANIFEST} is not of a format this MitCad reads ({TUTORIALS_FORMAT}, version 1)"
            )),
            Err(e) => problems.push(e),
        },
        Err(_) => problems.push(format!("there is no {TUTORIALS_MANIFEST}")),
    }
    let tutorials = folder.join(TUTORIALS_DIR);
    let mut names: Vec<String> = fs::read_dir(&tutorials)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .filter_map(|entry| entry.file_name().to_str().map(str::to_owned))
        .collect();
    names.sort();
    for name in names {
        let path = format!("{TUTORIALS_DIR}/{name}/{TUTORIAL_MANIFEST}");
        let Ok(data) = fs::read(tutorials.join(&name).join(TUTORIAL_MANIFEST)) else {
            problems.push(format!("{TUTORIALS_DIR}/{name}: no {TUTORIAL_MANIFEST}"));
            continue;
        };
        match read_json::<TutorialManifest>(&data, &path) {
            Ok(tutorial) => {
                let wrong = tutorial.problems(&name);
                if wrong.is_empty() {
                    found.push(tutorial);
                } else {
                    problems.push(format!("{path}: {}", wrong.join("; ")));
                }
            }
            Err(e) => problems.push(e),
        }
    }
    let rank = |tutorial: &TutorialManifest| {
        order
            .iter()
            .position(|id| *id == tutorial.id)
            .unwrap_or(order.len())
    };
    found.sort_by(|a, b| {
        rank(a)
            .cmp(&rank(b))
            .then_with(|| a.title.to_lowercase().cmp(&b.title.to_lowercase()))
    });
    let listed = found
        .into_iter()
        .map(|tutorial| {
            let own = tutorials.join(&tutorial.id);
            let mut start = own.clone();
            for part in tutorial.start_page().split('/') {
                start.push(part);
            }
            let mut value = json!(tutorial);
            value["folder"] = json!(own.to_string_lossy());
            value["start_path"] = json!(start.to_string_lossy());
            value
        })
        .collect();
    (listed, problems)
}

/// An installed course as the commands answer it.
fn course_json(folder: &Path, mark: &InstalledCourse) -> Value {
    let (lessons, problems) = lessons(folder, &mark.lessons);
    let mut value = json!(mark);
    value["folder"] = json!(folder.to_string_lossy());
    value["tutorials"] = json!(lessons);
    value["problems"] = json!(problems);
    value
}

/// `tutorial_courses`: the courses installed in the store `root` (no
/// network).
pub fn list(root: &Path) -> Value {
    let mut courses = Vec::new();
    let mut folders: Vec<PathBuf> = fs::read_dir(root.join(CLOUD_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    for folder in folders {
        if let Some(mark) = installed(&folder) {
            courses.push(course_json(&folder, &mark));
        }
    }
    courses.sort_by_key(|c| c["title"].as_str().unwrap_or_default().to_lowercase());
    json!({"courses": courses})
}

fn now_text() -> String {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    mitcad_model::file::utc_text(seconds)
}

/// Whether the installed course at `folder` is `course`'s version from
/// `service`, and its files are there.
fn up_to_date(folder: &Path, service: &Service, course: &Course) -> bool {
    installed(folder).is_some_and(|mark| {
        mark.service == service.address
            && mark.version == course.version
            && mark.sha256.eq_ignore_ascii_case(&course.package.sha256)
            && folder.join(TUTORIALS_MANIFEST).is_file()
    })
}

/// Installs `course` (fetched from `service`) into the store `root`,
/// unless it is installed at this version: its package downloaded, its hash
/// checked, unpacked beside the course's folder and put in its place.
/// "installed", "updated" or "unchanged". Another window that installs the
/// same course meanwhile is waited for (mitcad#6498). Cancelled, the store
/// stays as it was.
fn install_course(
    service: &Service,
    course: &Course,
    root: &Path,
    control: Option<&Control>,
) -> Result<&'static str> {
    let publication = course.id.to_ascii_lowercase();
    let folder = course_folder(root, &publication);
    let _turn = turn(&folder, control)?;
    if up_to_date(&folder, service, course) {
        return Ok("unchanged");
    }
    let data = download(service, course)?;
    turns::stop_when_cancelled(control)?;
    let parent = root.join(CLOUD_DIR);
    let temporary = parent.join(format!(".{publication}.{}.tmp", std::process::id()));
    let _ = fs::remove_dir_all(&temporary);
    let written = unpack(data, &temporary).and_then(|_| {
        if temporary.join(TUTORIALS_MANIFEST).is_file() {
            Ok(())
        } else {
            Err(damaged(format!(
                "the course has no {TUTORIALS_MANIFEST}: not a tutorials folder"
            )))
        }
    });
    if let Err(error) = written {
        let _ = fs::remove_dir_all(&temporary);
        return Err(error);
    }
    let mark = InstalledCourse {
        service: service.address.clone(),
        publication: publication.clone(),
        short_id: course.short_id.clone(),
        title: course.title_or_name(),
        author: course.author_name(),
        licence: course.licence.clone(),
        url: course.url.clone(),
        version: course.version,
        sha256: course.package.sha256.to_ascii_lowercase(),
        lessons: course.lessons.iter().map(|l| l.id.clone()).collect(),
        installed_at: now_text(),
    };
    let record = serde_json::to_vec_pretty(&mark).unwrap_or_default();
    if let Err(e) = fs::write(temporary.join(COURSE_MARK), record) {
        let _ = fs::remove_dir_all(&temporary);
        return Err(CloudError::io("cannot write the course's record", &e));
    }
    // The installed version goes aside in one step and comes back when the
    // new one cannot take its place: MitCad may end at any time while a
    // closed window's installation runs (mitcad#6498).
    let old = parent.join(format!(".{publication}.{}.old", std::process::id()));
    let _ = fs::remove_dir_all(&old);
    let replaced = folder.exists();
    if replaced {
        fs::rename(&folder, &old).map_err(|e| {
            let _ = fs::remove_dir_all(&temporary);
            CloudError::io("cannot replace the installed course", &e)
        })?;
    }
    if let Err(e) = fs::rename(&temporary, &folder) {
        if replaced {
            let _ = fs::rename(&old, &folder);
        }
        let _ = fs::remove_dir_all(&temporary);
        return Err(CloudError::io("cannot put the course in place", &e));
    }
    let _ = fs::remove_dir_all(&old);
    Ok(if replaced { "updated" } else { "installed" })
}

/// The turn to change the course at `folder` ([`crate::turns`]).
fn turn(folder: &Path, control: Option<&Control>) -> Result<Turn> {
    turns::take(&format!("course {}", folder.display()), control)
}

fn root_of(command: &Value) -> Result<PathBuf> {
    command
        .get("folder")
        .and_then(Value::as_str)
        .filter(|folder| !folder.is_empty())
        .map(PathBuf::from)
        .ok_or_else(|| refused("the command needs \"folder\""))
}

fn service_of(command: &Value) -> Result<Service> {
    let address = command
        .get("service")
        .and_then(Value::as_str)
        .filter(|address| !address.is_empty())
        .ok_or_else(|| refused("the command needs \"service\""))?;
    Service::parse(address)
}

/// `tutorial_course_install`: the course `publication` installed (or
/// brought up to date) from `service` into the store `folder`; the course
/// as `tutorial_courses` lists it, and `state`.
fn install(command: &Value, control: Option<&Control>) -> Result<Value> {
    let service = service_of(command)?;
    let root = root_of(command)?;
    let publication = command
        .get("publication")
        .and_then(Value::as_str)
        .filter(|id| is_id(id))
        .ok_or_else(|| refused("the command needs \"publication\", a course's id"))?
        .to_ascii_lowercase();
    let course = course(&service, &publication)?;
    let state = install_course(&service, &course, &root, control)?;
    let folder = course_folder(&root, &publication);
    let mark = installed(&folder).ok_or_else(|| damaged("the installed course has no record"))?;
    Ok(json!({"state": state, "course": course_json(&folder, &mark)}))
}

/// `tutorial_courses_update`: each course of the store `folder` installed
/// from `service` brought up to date: "updated" (a newer version
/// installed), "unchanged", "removed" (the service no longer serves it:
/// hidden or removed) or "failed" (with the error; the installed copy
/// stays). Courses of another service are left as they are ("other
/// service"). Cancelled, it stops before the next course.
fn update(command: &Value, control: Option<&Control>) -> Result<Value> {
    let service = service_of(command)?;
    let root = root_of(command)?;
    let mut results = Vec::new();
    let mut folders: Vec<PathBuf> = fs::read_dir(root.join(CLOUD_DIR))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|t| t.is_dir()))
        .map(|entry| entry.path())
        .collect();
    folders.sort();
    for folder in folders {
        turns::stop_when_cancelled(control)?;
        let Some(mark) = installed(&folder) else {
            continue;
        };
        let mut result = json!({"publication": mark.publication, "title": mark.title,
                                "version": mark.version});
        if mark.service != service.address {
            result["state"] = json!("other_service");
            results.push(result);
            continue;
        }
        match course(&service, &mark.publication) {
            Ok(found) => match install_course(&service, &found, &root, control) {
                Ok(state) => {
                    result["state"] = json!(state);
                    result["version"] = json!(found.version);
                }
                Err(error) => {
                    result["state"] = json!("failed");
                    result["error"] = json!(error);
                }
            },
            Err(error) if error.class == ErrorClass::NotFound => {
                let _turn = turn(&folder, control)?;
                match fs::remove_dir_all(&folder) {
                    Ok(()) => result["state"] = json!("removed"),
                    Err(e) => {
                        result["state"] = json!("failed");
                        result["error"] = json!(CloudError::io(
                            "cannot remove the course no longer served",
                            &e
                        ));
                    }
                }
            }
            Err(error) => {
                result["state"] = json!("failed");
                result["error"] = json!(error);
            }
        }
        results.push(result);
    }
    Ok(json!({"courses": results}))
}

/// The tutorial courses' commands.
pub(crate) fn command(name: &str, command: &Value, control: Option<&Control>) -> Result<Value> {
    match name {
        "tutorial_courses" => Ok(list(&root_of(command)?)),
        "tutorial_course_install" => install(command, control),
        "tutorial_courses_update" => update(command, control),
        _ => Err(refused(format!("not a tutorial courses command: {name}"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn package_paths_stay_inside_the_course() {
        for good in [
            "mitcad-tutorials.json",
            "tutorials/sketch/index.html",
            "tutorials/sketch/images/step 1.png",
            "LICENSE",
            "tutorials/sketch/con-rod.mitcad",
        ] {
            assert!(package_path(good), "{good}");
        }
        for bad in [
            "",
            "/etc/passwd",
            "../outside.html",
            "tutorials/../../outside",
            "tutorials/./x",
            "tutorials//x",
            "C:/Windows/x",
            "tutorials\\x\\..\\..\\y",
            ".git/config",
            "tutorials/x/.GIT/hooks/post-checkout",
            "tutorials/x/CON",
            "tutorials/x/aux.html",
            "tutorials/x/com1.txt",
            "tutorials/x/name.",
            "tutorials/x/name ",
            "tutorials/x/a\u{0}b",
            "tutorials/x/a\nb",
            "tutorials/x/a?b",
            "tutorials/x/a|b",
        ] {
            assert!(!package_path(bad), "{bad:?}");
        }
        assert!(!package_path(&format!("tutorials/{}", "a".repeat(250))));
    }

    #[test]
    fn a_files_tutorial() {
        assert_eq!(tutorial_of("tutorials/sketch/index.html"), Some("sketch"));
        assert_eq!(tutorial_of("tutorials/sketch/images/a.png"), Some("sketch"));
        assert_eq!(tutorial_of("tutorials/sketch"), None);
        assert_eq!(tutorial_of("mitcad-tutorials.json"), None);
        assert_eq!(tutorial_of("LICENSE"), None);
    }
}
