// SPDX-License-Identifier: MIT
//! The fake service's tutorial courses (mitcad#2401; the service's
//! mitcad-cloud#60, `api/openapi.yaml` tag `tutorials`): a course is a
//! publication of a tutorials folder, each version one zip written by the
//! service, its SHA-256 the version's hash.
//!
//! - `GET /tutorials/{ref}[?version=n]` (public; `ref` the course's id or
//!   short id): the course, its lessons in its order and the version's
//!   package. A hidden course answers `404 not_available` (its author still
//!   sees it, `hidden` true).
//! - `GET /tutorials/{ref}/versions/{n|latest}/package` (an account's
//!   download; `401` without a sign-in): the zip with `ETag` and
//!   `X-Content-SHA256`; a hidden course's is refused to everyone (`404
//!   not_available`).
//!
//! A course's files may name `{{SERVICE}}`, written as the stand-in's own
//! address when its package is made (a page's remote script for the UI
//! tests of the tutorial pages' policy). The package is made anew for each
//! answer, always the same bytes for the same files.
//!
//! The test script's controls: `/fake/tutorials-hide` and
//! `/fake/tutorials-show` (`{"title"}`: moderation hides the course or
//! shows it again), `/fake/tutorials-version` (`{"title"}`: its author
//! publishes a new version, each lesson's version one higher) and
//! `/fake/tutorials-remote.js` (a script that logs
//! `mitcad:tutorial:remote script ran` when a page runs it). `/fake/state`
//! has the courses' ids by title (`tutorials`) and the packages served
//! (`package_reads`; the app's first try without a sign-in, refused with
//! `401`, downloads nothing and is not counted).

use std::collections::BTreeMap;

use mitcad_zip::{Method, Writer};
use serde_json::{Value, json};

use super::World;
use crate::fake::http::{Request, Response};
use crate::workcopy::sha256_hex;

/// A version of a course: its files as published.
pub struct CourseVersion {
    pub number: u64,
    pub files: Vec<(String, Vec<u8>)>,
    pub created: u64,
}

/// A course of the fake.
pub struct CourseRow {
    pub id: String,
    pub short_id: String,
    pub title: String,
    pub description: String,
    /// The author's account.
    pub author: String,
    pub handle: String,
    pub licence: String,
    pub hidden: bool,
    pub versions: Vec<CourseVersion>,
}

#[derive(Default)]
pub struct TutorialWorld {
    pub courses: Vec<CourseRow>,
    /// The packages served so far (`package_reads`): a request refused
    /// (no sign-in, hidden, no such version) downloads nothing.
    pub downloads: usize,
}

impl TutorialWorld {
    /// The courses' ids by their titles (`/fake/state`).
    pub fn ids(&self) -> Value {
        let ids: serde_json::Map<String, Value> = self
            .courses
            .iter()
            .map(|course| (course.title.clone(), json!(course.id)))
            .collect();
        Value::Object(ids)
    }

    fn index(&self, reference: &str) -> Option<usize> {
        self.courses
            .iter()
            .position(|c| c.id == reference || c.short_id == reference)
    }
}

/// The files of a version as published: `{{SERVICE}}` written as the
/// stand-in's address.
fn published(files: &[(String, Vec<u8>)], service: &str) -> Vec<(String, Vec<u8>)> {
    files
        .iter()
        .map(|(path, data)| {
            let data = match std::str::from_utf8(data) {
                Ok(text) if text.contains("{{SERVICE}}") => {
                    text.replace("{{SERVICE}}", service).into_bytes()
                }
                _ => data.clone(),
            };
            (path.clone(), data)
        })
        .collect()
}

/// The package of a version, as the service writes it: the files in path
/// order, deflated, without times.
fn package(files: &[(String, Vec<u8>)]) -> Vec<u8> {
    let mut sorted: Vec<&(String, Vec<u8>)> = files.iter().collect();
    sorted.sort_by(|a, b| a.0.cmp(&b.0));
    let mut writer = Writer::new();
    for (path, data) in sorted {
        writer
            .add(path, data, Method::Deflate)
            .expect("a small course");
    }
    writer.finish().expect("a small course")
}

/// The lessons of a version: its tutorials' manifests, in their `order`
/// and then by title.
fn lessons(files: &[(String, Vec<u8>)], id: &str, address: &str) -> Vec<Value> {
    let mut found: Vec<Value> = files
        .iter()
        .filter(|(path, _)| {
            let parts: Vec<&str> = path.split('/').collect();
            parts.len() == 3 && parts[0] == "tutorials" && parts[2] == "tutorial.json"
        })
        .filter_map(|(_, data)| serde_json::from_slice::<Value>(data).ok())
        .collect();
    found.sort_by(|a, b| {
        let order = |v: &Value| v["order"].as_i64().unwrap_or(i64::MAX);
        order(a).cmp(&order(b)).then_with(|| {
            a["title"]
                .as_str()
                .unwrap_or_default()
                .cmp(b["title"].as_str().unwrap_or_default())
        })
    });
    found
        .into_iter()
        .map(|m| {
            let lesson = m["id"].as_str().unwrap_or_default().to_owned();
            json!({"id": lesson, "title": m["title"], "description": m["description"],
                   "language": m["language"], "version": m["version"],
                   "min_mitcad": m["min_mitcad"], "license": m["license"],
                   "start": m["start"].as_str().unwrap_or("index.html"),
                   "designs": m["designs"].as_array().cloned().unwrap_or_default(),
                   "app_link": format!("mitcad://cloud/tutorial?publication={id}&lesson={lesson}"),
                   "page_url": format!("{address}/m/x#lesson-{lesson}")})
        })
        .collect()
}

impl World {
    /// Publishes a course of `author`'s with `files` (the tutorials folder)
    /// as its first version; its id.
    pub fn add_course(
        &mut self,
        author: &str,
        title: &str,
        description: &str,
        licence: &str,
        files: Vec<(String, Vec<u8>)>,
    ) -> String {
        let id = self.id();
        let short_id = format!("t{}", self.tutorials.courses.len() + 1);
        let handle = self
            .accounts
            .iter()
            .find(|a| a.id == author)
            .map(|a| a.name.to_lowercase().replace(' ', "-"))
            .unwrap_or_default();
        self.tutorials.courses.push(CourseRow {
            id: id.clone(),
            short_id,
            title: title.to_owned(),
            description: description.to_owned(),
            author: author.to_owned(),
            handle,
            licence: licence.to_owned(),
            hidden: false,
            versions: vec![CourseVersion {
                number: 1,
                files,
                created: super::now(),
            }],
        });
        id
    }

    /// The course `index` as `GET /tutorials/{ref}` answers it, at
    /// `version` (None: the newest).
    fn course_json(&self, index: usize, version: Option<u64>) -> Option<Value> {
        let course = &self.tutorials.courses[index];
        let shown = match version {
            Some(n) => course.versions.iter().find(|v| v.number == n)?,
            None => course.versions.last()?,
        };
        let files = published(&shown.files, &self.public_url);
        let zip = package(&files);
        let manifest: Value = files
            .iter()
            .find(|(path, _)| path == "mitcad-tutorials.json")
            .and_then(|(_, data)| serde_json::from_slice(data).ok())
            .unwrap_or(Value::Null);
        let address = &self.public_url;
        let id = &course.id;
        Some(json!({
            "id": id, "short_id": course.short_id, "url": format!("{address}/m/{}", course.short_id),
            "project_id": id, "title": course.title, "description_html": course.description,
            "licence": course.licence, "tags": [],
            "author": {"handle": course.handle, "name": self.name_of(&course.author)},
            "created_at": mitcad_model::file::utc_text(shown.created), "hidden": course.hidden,
            "downloads": 0, "version": shown.number,
            "package": {"sha256": sha256_hex(&zip), "size": zip.len(),
                        "url": format!("/api/v1/tutorials/{id}/versions/{}/package", shown.number)},
            "files_url": format!("{address}/api/v1/tutorials/{id}/versions/{}/files/", shown.number),
            "course": {"name": manifest["name"], "description": manifest["description"]},
            "lessons": lessons(&files, id, address),
            "source": {"kind": "upload"}, "github": null,
            "versions": course.versions.iter().rev().map(|v| {
                let zip = package(&published(&v.files, address));
                json!({"version": v.number, "sha256": sha256_hex(&zip), "size": zip.len(),
                       "created_at": mitcad_model::file::utc_text(v.created),
                       "lessons": lessons(&v.files, id, address).len(),
                       "source": {"kind": "upload"}})
            }).collect::<Vec<_>>(),
            "files": files.iter().map(|(path, data)| json!({"path": path, "size": data.len(),
                                                           "sha256": sha256_hex(data)}))
                          .collect::<Vec<_>>(),
            "can_manage": false,
            "app_link": format!("mitcad://cloud/tutorial?publication={id}"),
        }))
    }

    /// The courses' API; None for other paths.
    pub(super) fn tutorials_api(&mut self, request: &Request, parts: &[&str]) -> Option<Response> {
        let not_found = || {
            Response::error(
                404,
                "not_found",
                "It does not exist, or you cannot see it.",
                None,
            )
        };
        let not_available =
            || Response::error(404, "not_available", "This course is not available.", None);
        let response = match (request.method.as_str(), parts) {
            ("GET", ["tutorials", reference]) => {
                let Some(index) = self.tutorials.index(reference) else {
                    return Some(not_found());
                };
                let me = self.caller(request);
                let course = &self.tutorials.courses[index];
                if course.hidden && me.as_deref() != Some(course.author.as_str()) {
                    return Some(not_available());
                }
                let version = match request.query.get("version") {
                    Some(text) => match text.parse::<u64>() {
                        Ok(n) => Some(n),
                        Err(_) => return Some(not_found()),
                    },
                    None => None,
                };
                match self.course_json(index, version) {
                    Some(value) => Response::json(200, &value),
                    None => not_found(),
                }
            }
            ("GET", ["tutorials", reference, "versions", number, "package"]) => {
                let Some(index) = self.tutorials.index(reference) else {
                    return Some(not_found());
                };
                let course = &self.tutorials.courses[index];
                // A hidden course is served to nobody, its author neither.
                if course.hidden {
                    return Some(not_available());
                }
                if self.caller(request).is_none() {
                    return Some(Response::error(
                        401,
                        "unauthorized",
                        "Sign in to MitCad Cloud.",
                        None,
                    ));
                }
                let shown = if *number == "latest" {
                    course.versions.last()
                } else {
                    number
                        .parse::<u64>()
                        .ok()
                        .and_then(|n| course.versions.iter().find(|v| v.number == n))
                };
                let Some(shown) = shown else {
                    return Some(not_found());
                };
                let zip = package(&published(&shown.files, &self.public_url));
                self.tutorials.downloads += 1;
                let sha = sha256_hex(&zip);
                let mut response = Response::bytes(zip);
                response.headers = vec![
                    ("Content-Type".to_owned(), "application/zip".to_owned()),
                    ("ETag".to_owned(), format!("\"{sha}\"")),
                    ("X-Content-SHA256".to_owned(), sha),
                ];
                response
            }
            _ => return None,
        };
        Some(response)
    }

    /// `/fake/tutorials-…`.
    pub(super) fn tutorials_control(&mut self, what: &str, body: &Value) -> Response {
        if what == "tutorials-remote.js" {
            let mut response =
                Response::bytes(b"console.log('mitcad:tutorial:remote script ran');\n".to_vec());
            response.headers = vec![(
                "Content-Type".to_owned(),
                "application/javascript".to_owned(),
            )];
            return response;
        }
        let title = body["title"].as_str().unwrap_or_default();
        let Some(course) = self.tutorials.courses.iter_mut().find(|c| c.title == title) else {
            return Response::error(400, "bad_request", "no such course", None);
        };
        match what {
            "tutorials-hide" => course.hidden = true,
            "tutorials-show" => course.hidden = false,
            "tutorials-version" => {
                let Some(last) = course.versions.last() else {
                    return Response::error(400, "bad_request", "no version", None);
                };
                let number = last.number + 1;
                let files = last
                    .files
                    .iter()
                    .map(|(path, data)| {
                        let mut data = data.clone();
                        if path.ends_with("/tutorial.json")
                            && let Ok(mut manifest) = serde_json::from_slice::<Value>(&data)
                        {
                            manifest["version"] = json!(format!("1.{}", number - 1));
                            data = serde_json::to_vec_pretty(&manifest).unwrap_or(data);
                        }
                        (path.clone(), data)
                    })
                    .collect();
                course.versions.push(CourseVersion {
                    number,
                    files,
                    created: super::now(),
                });
            }
            _ => return Response::error(404, "not_found", "no such control", None),
        }
        Response::json(200, &json!({"tutorials": self.tutorials.ids()}))
    }
}

/// The lesson "Your first sketch" of the seeded course: its own script and
/// style, a step through the bridge, and what the tutorial pages' policy
/// refuses (mitcad#2401): a remote script (the stand-in's own address) and
/// `eval`. What the page sees goes to MitCad's log as "Tutorial page says:".
const FIRST_SKETCH: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Your first sketch</title>
<link rel="stylesheet" href="style.css">
<script>
document.addEventListener('securitypolicyviolation', function (event) {
  console.log('mitcad:tutorial:policy blocked ' + event.effectiveDirective + ' ' + event.blockedURI);
});
</script>
<script src="{{SERVICE}}/fake/tutorials-remote.js"></script>
<script src="step.js"></script>
</head><body>
<h1>Your first sketch</h1>
<p>Click Create Sketch, then the XY plane.</p>
<script>
function say(text) { console.log('mitcad:tutorial:' + text); }
try { eval('1 + 1'); say('eval ran'); } catch (error) { say('eval refused'); }
if (window.mitcad) {
  say('bridge yes');
  mitcad.startStep({id: 'sketch', text: 'Click Create Sketch, then the XY plane.',
                    target: {command: 'sketch.create'}, done: {mode: 'sketch'}})
    .then(function () { say('started sketch'); }, function (error) { say('step refused: ' + error.message); });
} else {
  say('bridge no');
}
</script>
</body></html>
"#;

const EXTRUDE_BLOCK: &str = r#"<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Extrude a block</title></head><body>
<h1>Extrude a block</h1>
<p>Extrude the sketch's rectangle 20 mm.</p>
<script>
console.log('mitcad:tutorial:' + (window.mitcad ? 'bridge yes' : 'bridge no'));
if (window.mitcad) {
  mitcad.startStep({id: 'extrude', text: 'Click Extrude.', target: {command: 'solid.extrude'},
                    done: {started: 'solid.extrude'}})
    .then(function () { console.log('mitcad:tutorial:started extrude'); });
}
</script>
</body></html>
"#;

/// The course "Sketch basics" by `author` (`cloud test-server --scenario
/// links`): two lessons, "Your first sketch" (`first-sketch`, first in the
/// course's order) and "Extrude a block" (`extrude-block`), CC BY 4.0.
pub(super) fn seed_course(world: &mut World, author: &str) -> String {
    let manifest = |id: &str, title: &str, order: i64| {
        json!({"id": id, "title": title, "language": "en", "version": "1.0",
               "min_mitcad": "0.1.0", "license": "CC-BY-4.0",
               "description": format!("{title}, step by step."), "start": "index.html",
               "order": order})
        .to_string()
        .into_bytes()
    };
    let files: BTreeMap<&str, Vec<u8>> = [
        (
            "mitcad-tutorials.json",
            json!({"format": "mitcad-tutorials", "version": 1, "name": "Sketch basics",
                   "description": "Short lessons on sketches and extrudes"})
            .to_string()
            .into_bytes(),
        ),
        (
            "LICENSE",
            b"Creative Commons Attribution 4.0 International\n".to_vec(),
        ),
        (
            "tutorials/first-sketch/tutorial.json",
            manifest("first-sketch", "Your first sketch", 1),
        ),
        (
            "tutorials/first-sketch/index.html",
            FIRST_SKETCH.as_bytes().to_vec(),
        ),
        (
            "tutorials/first-sketch/step.js",
            b"console.log('mitcad:tutorial:own script ran');\n".to_vec(),
        ),
        (
            "tutorials/first-sketch/style.css",
            b"body { font: 14px/1.5 sans-serif; margin: 12px; }\n".to_vec(),
        ),
        (
            "tutorials/extrude-block/tutorial.json",
            manifest("extrude-block", "Extrude a block", 2),
        ),
        (
            "tutorials/extrude-block/index.html",
            EXTRUDE_BLOCK.as_bytes().to_vec(),
        ),
    ]
    .into_iter()
    .collect();
    let files = files
        .into_iter()
        .map(|(path, data)| (path.to_owned(), data))
        .collect();
    world.add_course(
        author,
        "Sketch basics",
        "Short lessons on sketches and extrudes.",
        "CC-BY-4.0",
        files,
    )
}
