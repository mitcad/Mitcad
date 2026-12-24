// SPDX-License-Identifier: MIT
//! Publishing a project in the community's gallery (mitcad#2363, the
//! Start page's project card): `publish` uploads the pictures the app made
//! as blobs into the project's space (those the service lacks) and makes
//! the publication (`POST /projects/{id}/publications`, `createPublication`
//! of `api/openapi.yaml`); `project_public` reads a project's public page
//! (`GET /projects/{id}/public`, `getPublicProject`), whose publications,
//! newest first, the card shows as "Published <date>".
//!
//! Publishing needs the project's Manager role, which the service checks;
//! the title, category and licence are checked here first, in words.
//!
//! A publication carries the MitCad project, its pictures and the web's 3D
//! view (owner 23.11.2026; no other downloads): the 3D view is one binary
//! glTF file of the published designs (`viewer`, mitcad#2387), the app's
//! `.glb` file of each design joined into one here
//! (`mitcad_gltf::join_glb`), uploaded with the pictures.
//!
//! The library components its designs use go with it (`library_uses`,
//! mitcad#6093), read from the design files named in `designs`: those of
//! this service's Community library. MitCad Cloud's page then names the
//! parts of Pro and Enterprise libraries, which keep their own licence.

use std::path::Path;

use serde_json::{Value, json};

use crate::error::{CloudError, ErrorClass, Result};
use crate::http::{Service, segment};
use crate::{community, session, workcopy};

/// The longest title the service takes.
pub const MAX_TITLE: usize = 200;
/// The most tags a publication carries.
pub const MAX_TAGS: usize = 12;
/// The longest derived file name the service takes.
pub const MAX_NAME: usize = 120;
/// The 3D view's file name in the publication.
pub const VIEWER_NAME: &str = "view.glb";

fn text<'a>(command: &'a Value, name: &str) -> Result<&'a str> {
    command
        .get(name)
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty())
        .ok_or_else(|| CloudError::invalid(format!("the command needs \"{name}\"")))
}

/// A field of the publication the user fills in: trimmed, not empty.
fn required(command: &Value, name: &str, words: &str) -> Result<String> {
    command
        .get(name)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| CloudError::invalid(format!("a publication needs {words}")))
}

fn strings(command: &Value, name: &str) -> Option<Vec<String>> {
    command.get(name).and_then(Value::as_array).map(|items| {
        items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect()
    })
}

/// A project id as one path segment.
fn project(command: &Value) -> Result<String> {
    let id = text(command, "project_id")?;
    segment(id).map_err(|_| CloudError::invalid("not a project of MitCad Cloud"))?;
    Ok(id.to_owned())
}

/// Runs one of the commands.
pub fn command(name: &str, command: &Value) -> Result<Value> {
    let service = Service::parse(text(command, "service")?)?;
    match name {
        "publish" => publish(&service, command),
        "project_public" => {
            let id = project(command)?;
            let path = format!("projects/{id}/public");
            let mut answer: Value = community::public(&service, &path, community::json_of)?;
            if let Some(items) = answer.get_mut("publications").and_then(Value::as_array_mut) {
                // Newest first, whatever order the service gave.
                items.sort_by_key(|p| {
                    std::cmp::Reverse(p["created_at"].as_str().unwrap_or_default().to_owned())
                });
                for item in items {
                    absolute_url(&service, item);
                }
            }
            Ok(json!({"project": answer}))
        }
        _ => Err(CloudError::invalid(format!(
            "not a MitCad Cloud command: {name}"
        ))),
    }
}

/// A page's address (`url`) made absolute when the service gives a path,
/// cleared when it is no web address.
fn absolute_url(service: &Service, value: &mut Value) {
    let Some(url) = value.get("url").and_then(Value::as_str) else {
        return;
    };
    let url = if url.starts_with('/') && !url.starts_with("//") {
        format!("{}{url}", service.address)
    } else {
        url.to_owned()
    };
    let web = url.starts_with("https://") || url.starts_with("http://");
    value["url"] = json!(if web { url } else { String::new() });
}

/// A derived file to publish: its kind (`image`, `viewer`), file name,
/// bytes and hash.
struct Derived {
    kind: &'static str,
    name: String,
    data: Vec<u8>,
    sha256: String,
}

impl Derived {
    fn new(kind: &'static str, name: String, data: Vec<u8>) -> Self {
        let sha256 = workcopy::sha256_hex(&data);
        Self {
            kind,
            name,
            data,
            sha256,
        }
    }
}

fn absolute(path: &str, what: &str) -> Result<std::path::PathBuf> {
    let path = Path::new(path);
    if !path.is_absolute() {
        return Err(CloudError::invalid(format!(
            "{what}'s path needs to be absolute"
        )));
    }
    Ok(path.to_path_buf())
}

fn read_picture(path: &str) -> Result<Derived> {
    let path = absolute(path, "a picture")?;
    let data = std::fs::read(&path).map_err(|e| CloudError::io("cannot read a picture", &e))?;
    let name: String = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("image.png")
        .chars()
        .take(MAX_NAME)
        .collect();
    Ok(Derived::new("image", name, data))
}

/// The 3D view of the designs: their `.glb` files (`viewer`: absolute
/// paths, each named after its design) joined into one; None without any.
fn read_viewer(command: &Value) -> Result<Option<Derived>> {
    let paths = strings(command, "viewer").unwrap_or_default();
    if paths.is_empty() {
        return Ok(None);
    }
    let mut files: Vec<(String, Vec<u8>)> = Vec::new();
    for path in &paths {
        let path = absolute(path, "a 3D view file")?;
        let data = std::fs::read(&path)
            .map_err(|e| CloudError::io("cannot read the 3D view of a design", &e))?;
        let name = path
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("design")
            .to_owned();
        files.push((name, data));
    }
    let parts: Vec<mitcad_gltf::GlbPart> = files
        .iter()
        .map(|(name, data)| mitcad_gltf::GlbPart { name, bytes: data })
        .collect();
    let joined = mitcad_gltf::join_glb(&parts).map_err(|e| {
        CloudError::new(
            ErrorClass::Other,
            format!("the 3D view cannot be made: {}", e.words),
        )
    })?;
    Ok(Some(Derived::new("viewer", VIEWER_NAME.to_owned(), joined)))
}

/// The most library components a publication names.
const MAX_USES: usize = 1000;

/// The components of this service's Community library that the design
/// files `designs` (absolute paths) use, as the service takes them
/// (`LibraryUse`), each once.
fn library_uses(service: &Service, command: &Value) -> Result<Vec<Value>> {
    let paths = strings(command, "designs")
        .unwrap_or_default()
        .iter()
        .map(|path| absolute(path, "a design"))
        .collect::<Result<Vec<_>>>()?;
    let parts = mitcad_vcs::library::design_parts::parts_of_files(
        paths.iter().map(std::path::PathBuf::as_path),
    )
    .map_err(|e| CloudError::new(ErrorClass::Other, e.to_string()))?;
    let mut uses: Vec<Value> = Vec::new();
    for part in parts {
        let own = crate::libraries::library_url(service, &part.library);
        if !part.url.trim_end_matches('/').eq_ignore_ascii_case(&own) {
            continue;
        }
        let used = json!({"library": part.library, "component": part.component});
        if !uses.contains(&used) && uses.len() < MAX_USES {
            uses.push(used);
        }
    }
    Ok(uses)
}

/// `publish`: the pictures and the 3D view uploaded where the service
/// lacks them, then the publication made with them as its derived files
/// (the first image the thumbnail).
fn publish(service: &Service, command: &Value) -> Result<Value> {
    let id = project(command)?;
    let space = text(command, "space_id")?.to_owned();
    let title = required(command, "title", "a title")?;
    if title.chars().count() > MAX_TITLE {
        return Err(CloudError::invalid(format!(
            "a publication's title takes at most {MAX_TITLE} characters"
        )));
    }
    let category = required(command, "category", "a category")?;
    let licence = required(command, "licence", "a licence")?;
    let mut body = json!({"title": title, "category": category, "licence": licence});
    if let Some(description) = command.get("description").and_then(Value::as_str) {
        body["description"] = json!(description);
    }
    // Left out: the service takes the project's tags.
    if let Some(tags) = strings(command, "tags") {
        if tags.len() > MAX_TAGS {
            return Err(CloudError::invalid(format!(
                "a publication takes at most {MAX_TAGS} tags"
            )));
        }
        body["tags"] = json!(tags);
    }
    // Left out: every design at its newest version.
    if let Some(files) = strings(command, "files") {
        body["files"] = json!(files);
    }
    let uses = library_uses(service, command)?;
    if !uses.is_empty() {
        body["library_uses"] = json!(uses);
    }
    let mut files = strings(command, "images")
        .unwrap_or_default()
        .iter()
        .map(String::as_str)
        .map(read_picture)
        .collect::<Result<Vec<Derived>>>()?;
    if let Some(viewer) = read_viewer(command)? {
        files.push(viewer);
    }
    let derived: Vec<Value> = files
        .iter()
        .map(|p| json!({"kind": p.kind, "name": p.name, "sha256": p.sha256, "size": p.data.len()}))
        .collect();
    body["derived"] = json!(derived);
    let mut publication = session::with_api(service, |api| {
        if !files.is_empty() {
            let blobs: Vec<(String, u64)> = files
                .iter()
                .map(|p| (p.sha256.clone(), p.data.len() as u64))
                .collect();
            let missing = api.missing_blobs(&space, &blobs)?;
            for blob in &missing.missing {
                let file = files
                    .iter()
                    .find(|p| p.sha256 == blob.sha256)
                    .ok_or_else(|| {
                        CloudError::new(
                            ErrorClass::Other,
                            "MitCad Cloud asked for a blob MitCad did not send",
                        )
                    })?;
                api.upload_blob(&space, blob, file.data.clone())?;
            }
        }
        api.create_publication(&id, &body)
    })?;
    absolute_url(service, &mut publication);
    Ok(json!({"publication": publication}))
}
