// SPDX-License-Identifier: MIT
//! Posts of the user's own and the program last posted (mitcad#2838,
//! GitHub mitcad/Mitcad#895; `mitcad_cam::my_post`).
//!
//! **My Post.** The design keeps the posts of the user's own its machines
//! name (`CamState::posts`, a controller `my:<id>`), as their files hold
//! them, so that a design posts the same wherever it is opened; the user's
//! and the project's libraries keep them as files (`cam/posts/<id>.json`).
//! A post the design does not keep, one a newer MitCad saved and one of
//! the other kind of machine are refused in words before anything is
//! written; the machine's controller stays as it is.
//!
//! **The program last posted.** Post Process records the program it wrote
//! to a file (`cam_post_record`, `CamState::posted`): its text, the day,
//! the MitCad that wrote it and the fingerprints of the computed program
//! and of the posting choices. `cam_post` compares a repeat post with it:
//! the same text, a post that writes the same program differently (the
//! changed lines), or a program from other toolpaths or other choices.

#[allow(unused_imports)]
use crate::ops::*;

use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use crate::cam::engine::my_post::{self as my, compare_lines};
use crate::cam::engine::{MyPost, Units};
use crate::cam::library::{self, CamLibrary};
use crate::cam::{DesignPost, MAX_BASELINE, PostBaseline, PostRecord, SetupRef};
use crate::fingerprint::Fingerprint;
use crate::kernel::Kernel;

/// The most posts of the user's own a design keeps.
pub const MAX_POSTS: usize = 64;

const MISSING: &str = "The controller is a post of your own that this design does not keep: \
                       put the post into the design again (Save as My Post, or from the \
                       library) or choose another controller.";

/// A fingerprint of data as text.
pub(super) fn fingerprint<T: Serialize + ?Sized>(tag: &str, value: &T) -> String {
    let mut f = Fingerprint::new(tag);
    let _ = serde_json::to_writer(&mut f, value);
    format!("{:032x}", f.finish())
}

/// The letters of a program's code: no 0, O, 1 or I, which read alike.
const CODE_LETTERS: &[u8; 32] = b"23456789ABCDEFGHJKLMNPQRSTUVWXYZ";

/// A program's code (setup sheets, SS1d): six letters from the program,
/// the dialect and the units, the same on the sheet and in the program.
/// `program` is the program's fingerprint without the post gate's
/// failed checks, so that a program written anyway has the code its sheet
/// shows.
pub(super) fn program_code(program: &str, dialect: &str, units: Units) -> String {
    let mut f = Fingerprint::new("mitcad-cam-program-code");
    f.str(program);
    f.str(dialect);
    f.str(match units {
        Units::Millimetres => "mm",
        Units::Inches => "in",
    });
    let mut bits = f.finish();
    (0..6)
        .map(|_| {
            let c = CODE_LETTERS[(bits & 31) as usize] as char;
            bits >>= 5;
            c
        })
        .collect()
}

fn text_hash(text: &str) -> String {
    let mut f = Fingerprint::new("mitcad-cam-posted-text");
    f.str(text);
    format!("{:032x}", f.finish())
}

/// An id made of a name: its letters and digits, the rest as hyphens.
fn id_of(name: &str) -> String {
    let mut id = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            id.push(c.to_ascii_lowercase());
        } else if !id.ends_with('-') && !id.is_empty() {
            id.push('-');
        }
    }
    let id: String = id.trim_end_matches('-').chars().take(56).collect();
    if id.is_empty() {
        "my-post".to_owned()
    } else {
        id
    }
}

/// `id`, or the first of "id-2", "id-3"… that is free.
fn free_id(id: &str, free: impl Fn(&str) -> bool) -> String {
    if free(id) {
        return id.to_owned();
    }
    // Room for the number within an id's 64 letters.
    let base: String = id.chars().take(56).collect();
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| free(id))
        .unwrap_or(base)
}

/// What is wrong with a post of the user's own for the machine it would
/// write for: the other kind's.
fn check_kind(post: &MyPost, lathe: bool) -> Result<(), ModelError> {
    if lathe && !post.is_lathe() {
        return Err(invalid(
            "The post of your own the lathe writes with is a milling post: a lathe needs a \
             turning post.",
        ));
    }
    if !lathe && post.is_lathe() {
        return Err(invalid(
            "The post of your own the machine writes with is a turning post: a milling machine \
             needs a milling post.",
        ));
    }
    Ok(())
}

/// Commands and queries of this file, on a document.
pub trait CamMyPostCommands<K: Kernel> {
    /// Records the program Post Process wrote to a file for a setup
    /// (`cam_post_record`): the record `cam_post` gave with the text
    /// written and the day. One undo step, `Record Posted Program`; it
    /// replaces the setup's earlier record.
    fn record_cam_post(&mut self, setup: &SetupRef, record: PostRecord) -> Result<(), ModelError>;

    /// Puts a post of the user's own into the design as `id`
    /// (`cam_my_post_put`), replacing the one of that id: its version one
    /// up when it changed. Returns the controller that names it (`my:<id>`)
    /// and its version. Refused in words when it does not hold together.
    fn put_cam_my_post(&mut self, id: &str, post: &Value) -> Result<(String, u32), ModelError>;

    /// Takes a post of the user's own out of the design
    /// (`cam_my_post_delete`); refused while a machine or a setup writes
    /// with it.
    fn delete_cam_my_post(&mut self, id: &str) -> Result<(), ModelError>;

    /// The `cam_my_post_template` query: the post Save as My Post starts
    /// from. For a built-in dialect its copy as it writes today (`name` its
    /// name, `My <label>` when left out) with an id for it that the design
    /// does not use, for `generic` the plain post that is no controller's;
    /// for a post of the user's own (`my:<id>`) the design's post itself,
    /// one saved before with the lines it writes its cycles by.
    fn cam_my_post_template_json(
        &self,
        dialect: &str,
        name: Option<&str>,
    ) -> Result<Value, ModelError>;

    /// The `cam_my_post_read` query: a post file read by its path, with an
    /// id for it (the file's name) that names no other post of the design,
    /// of the user's library or of the project's (`project`, its folder).
    /// Refused in words when it is no post, one a newer MitCad saved, one
    /// with settings this MitCad does not know or, with `lathe`, one of the
    /// other kind of machine. The design is unchanged (`cam_my_post_put`
    /// keeps it).
    fn cam_my_post_read_json(
        &self,
        path: &Path,
        lathe: Option<bool>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError>;

    /// The `cam_my_post_export` query: the text of a post file of the
    /// design's post `my:<id>`, as the libraries keep it, and the file's
    /// name.
    fn cam_my_post_export_json(&self, dialect: &str) -> Result<Value, ModelError>;

    /// The design's posts of the user's own as `cam_dialects` lists them:
    /// `{id: "my:<id>", label (its name), extension, lathe, my_post,
    /// version}`, one that cannot be read with its `problem` in words.
    fn cam_my_post_dialects(&self) -> Vec<Value>;

    /// Copies a library's post into the design (`cam_my_post_from_library`)
    /// as it is; returns the controller that names it.
    fn copy_cam_my_post_from_library(
        &mut self,
        library_kind: CamLibrary,
        id: &str,
        project: Option<&Path>,
    ) -> Result<String, ModelError>;

    /// Writes the design's post of the user's own into the user's or the
    /// project's library (`cam_my_post_to_library`); returns the file. The
    /// design is unchanged.
    fn save_cam_my_post_to_library(
        &self,
        id: &str,
        library_kind: CamLibrary,
        project: Option<&Path>,
    ) -> Result<PathBuf, ModelError>;
}

impl<K: Kernel> CamMyPostCommands<K> for Document<K> {
    fn record_cam_post(&mut self, setup: &SetupRef, record: PostRecord) -> Result<(), ModelError> {
        let index = self.cam_setup_index(setup)?;
        let mut cam = self.state().cam.clone();
        let id = cam.setups[index].id;
        let lines = record.text.lines().count();
        let hash = text_hash(&record.text);
        let text = (record.text.len() <= MAX_BASELINE).then_some(record.text);
        let baseline = PostBaseline {
            setup: id,
            date: record.date,
            mitcad: record.mitcad,
            dialect: record.dialect,
            units: record.units,
            program: record.program,
            choices: record.choices,
            text,
            text_hash: hash,
            lines,
            code: record.code,
            file: record.file,
        };
        let setups: Vec<u32> = cam.setups.iter().map(|s| s.id).collect();
        cam.posted
            .retain(|p| p.setup != id && setups.contains(&p.setup));
        cam.posted.push(baseline);
        self.commit_cam(cam, "Record Posted Program", ())
    }

    fn put_cam_my_post(&mut self, id: &str, post: &Value) -> Result<(String, u32), ModelError> {
        if !my::valid_id(id) {
            return Err(invalid(
                "A post's id is 1 to 64 letters, digits, underscores or hyphens.",
            ));
        }
        let mut parsed = MyPost::parse(post).map_err(invalid)?;
        let mut cam = self.state().cam.clone();
        let existing = cam.posts.iter().position(|p| p.id == id);
        let version = match existing.and_then(|i| cam.posts[i].read().ok()) {
            Some(old) => {
                let mut same = parsed.clone();
                same.version = old.version;
                if same == old {
                    old.version
                } else if same == old.clone().completed() {
                    // Opened in the editor and kept as it was.
                    parsed = old;
                    parsed.version
                } else {
                    old.version + 1
                }
            }
            None => parsed.version.max(1),
        };
        parsed.version = version;
        let stored = DesignPost {
            id: id.to_owned(),
            post: serde_json::to_value(&parsed).map_err(|e| invalid(e.to_string()))?,
        };
        match existing {
            Some(i) => cam.posts[i] = stored,
            None => {
                if cam.posts.len() >= MAX_POSTS {
                    return Err(invalid(format!(
                        "A design keeps at most {MAX_POSTS} posts of your own."
                    )));
                }
                cam.posts.push(stored);
            }
        }
        let controller = format!("{}{id}", my::PREFIX);
        self.commit_cam(cam, "Set CAM Post", (controller, version))
    }

    fn delete_cam_my_post(&mut self, id: &str) -> Result<(), ModelError> {
        let controller = format!("{}{id}", my::PREFIX);
        let mut cam = self.state().cam.clone();
        let index = cam
            .posts
            .iter()
            .position(|p| p.id == id)
            .ok_or_else(|| invalid("The design keeps no such post."))?;
        if cam
            .machines
            .iter()
            .any(|m| m.machine.controller == controller)
            || cam
                .setups
                .iter()
                .any(|s| s.dialect.as_deref() == Some(controller.as_str()))
        {
            return Err(invalid(
                "A machine or a setup writes with the post: choose another controller for it \
                 first.",
            ));
        }
        cam.posts.remove(index);
        self.commit_cam(cam, "Delete CAM Post", ())
    }

    fn cam_my_post_template_json(
        &self,
        dialect: &str,
        name: Option<&str>,
    ) -> Result<Value, ModelError> {
        if let Some(id) = my::post_id(dialect) {
            let stored = self.state().cam.post(id).ok_or_else(|| invalid(MISSING))?;
            let post = stored.read().map_err(invalid)?.completed();
            return Ok(
                json!({"id": id, "controller": dialect, "lathe": post.is_lathe(),
                             "post": post}),
            );
        }
        let post = MyPost::from_builtin(dialect, name.unwrap_or("")).map_err(invalid)?;
        let id = free_id(&id_of(&post.name), |id| self.state().cam.post(id).is_none());
        Ok(
            json!({"id": id, "controller": format!("{}{id}", my::PREFIX),
                  "lathe": post.is_lathe(), "post": post}),
        )
    }

    fn cam_my_post_read_json(
        &self,
        path: &Path,
        lathe: Option<bool>,
        project: Option<&Path>,
    ) -> Result<Value, ModelError> {
        let size = std::fs::metadata(path)
            .map_err(|_| invalid("The file cannot be read."))?
            .len();
        if size > library::MAX_FILE {
            return Err(invalid("The file is larger than 4 MB."));
        }
        let bytes = std::fs::read(path).map_err(|_| invalid("The file cannot be read."))?;
        let text = String::from_utf8(bytes)
            .map_err(|_| invalid("This post file is not readable JSON."))?;
        let post = MyPost::parse_text(text.trim_start_matches('\u{feff}')).map_err(invalid)?;
        if let Some(lathe) = lathe {
            check_kind(&post, lathe)?;
        }
        let id = path
            .file_stem()
            .and_then(|s| s.to_str())
            .filter(|s| my::valid_id(s))
            .map_or_else(|| id_of(&post.name), str::to_owned);
        // Its own id where that names the same post already, never another
        // post's: of the design, or of a library the post is kept in next.
        let folders: Vec<PathBuf> = CamLibrary::ALL
            .into_iter()
            .filter_map(|kind| library::library_folder(kind, project).ok())
            .map(|folder| folder.join(library::POSTS_DIR))
            .collect();
        let id = free_id(&id, |id| {
            let of_design = self.state().cam.post(id).map(|p| p.read().ok());
            let of_libraries = folders
                .iter()
                .map(|folder| folder.join(format!("{id}.json")))
                .filter(|file| file.exists())
                .map(|file| {
                    let text = std::fs::read_to_string(file).ok()?;
                    MyPost::parse_text(&text).ok()
                });
            of_design
                .into_iter()
                .chain(of_libraries)
                .all(|other| other.as_ref() == Some(&post))
        });
        Ok(
            json!({"id": id, "controller": format!("{}{id}", my::PREFIX),
                  "lathe": post.is_lathe(), "post": post}),
        )
    }

    fn cam_my_post_export_json(&self, dialect: &str) -> Result<Value, ModelError> {
        let id = my::post_id(dialect).ok_or_else(|| {
            invalid(
                "Only a post of your own is exported: save the controller's post as My Post first.",
            )
        })?;
        let stored = self.state().cam.post(id).ok_or_else(|| invalid(MISSING))?;
        let post = stored.read().map_err(invalid)?;
        Ok(json!({"text": post.text(), "file": format!("{id}.json")}))
    }

    fn cam_my_post_dialects(&self) -> Vec<Value> {
        self.state()
            .cam
            .posts
            .iter()
            .map(|stored| {
                let controller = format!("{}{}", my::PREFIX, stored.id);
                match stored.read() {
                    Ok(post) => {
                        let mut value = json!({"id": controller, "label": post.name,
                                               "extension": post.extension(), "my_post": true,
                                               "version": post.version});
                        if post.is_lathe() {
                            value["lathe"] = json!(true);
                        }
                        // It has lines for probing the work zero
                        // (mitcad#2880).
                        if post.probes_work_zero() {
                            value["probes_work_zero"] = json!(true);
                        }
                        value
                    }
                    Err(problem) => json!({"id": controller, "label": stored.id,
                                           "my_post": true, "problem": problem}),
                }
            })
            .collect()
    }

    fn copy_cam_my_post_from_library(
        &mut self,
        library_kind: CamLibrary,
        id: &str,
        project: Option<&Path>,
    ) -> Result<String, ModelError> {
        let folder = library::library_folder(library_kind, project).map_err(invalid)?;
        let (found, _) = library::read_posts(library_kind, &folder);
        let item = found
            .into_iter()
            .find(|p| p.id == id)
            .ok_or_else(|| invalid("The library has no such post."))?;
        let value = serde_json::to_value(&item.post).map_err(|e| invalid(e.to_string()))?;
        self.put_cam_my_post(id, &value)
            .map(|(controller, _)| controller)
    }

    fn save_cam_my_post_to_library(
        &self,
        id: &str,
        library_kind: CamLibrary,
        project: Option<&Path>,
    ) -> Result<PathBuf, ModelError> {
        let stored = self
            .state()
            .cam
            .post(id)
            .ok_or_else(|| invalid("The design keeps no such post."))?;
        let post = stored.read().map_err(invalid)?;
        let folder = library::library_folder(library_kind, project).map_err(invalid)?;
        library::write_post(&folder, id, &post).map_err(invalid)
    }
}

/// What this crate alone calls of this file, on a document.
pub(crate) trait CamMyPostOps<K: Kernel> {
    /// The post of the user's own a controller names (`my:<id>`), read
    /// and checked for the kind of machine (`lathe`), with the data the
    /// design keeps of it; none for a built-in dialect. One the design
    /// does not keep, one this MitCad cannot read and one of the other
    /// kind are refused in words.
    fn cam_my_post(
        &self,
        controller: &str,
        lathe: bool,
    ) -> Result<Option<(MyPost, &DesignPost)>, ModelError>;

    /// The comparison of a repeat post with the program last posted for
    /// the setup (`compare`), and what to record when the text is written
    /// (`record`), as `cam_post` gives them.
    fn cam_post_compare(&self, setup: u32, text: &str, record: PostRecordFields) -> (Value, Value);

    /// The posts of the user's and the project's libraries as `cam_library`
    /// lists them, and what could not be read.
    fn cam_library_posts(&self, project: Option<&Path>) -> (Vec<Value>, Vec<String>);

    /// After a machine came from a library: the post of the user's own its
    /// controller names, from the same library, when the design does not
    /// keep it yet.
    fn bring_cam_my_post(
        &mut self,
        controller: &str,
        library_kind: CamLibrary,
        project: Option<&Path>,
    ) -> Result<(), ModelError>;
}

impl<K: Kernel> CamMyPostOps<K> for Document<K> {
    fn cam_my_post(
        &self,
        controller: &str,
        lathe: bool,
    ) -> Result<Option<(MyPost, &DesignPost)>, ModelError> {
        let Some(id) = my::post_id(controller) else {
            return Ok(None);
        };
        let stored = self.state().cam.post(id).ok_or_else(|| invalid(MISSING))?;
        let post = stored.read().map_err(invalid)?;
        check_kind(&post, lathe)?;
        Ok(Some((post, stored)))
    }

    fn cam_post_compare(&self, setup: u32, text: &str, record: PostRecordFields) -> (Value, Value) {
        let compare = match self.state().cam.posted.iter().find(|p| p.setup == setup) {
            None => json!({"state": "first"}),
            Some(last) => {
                let same_text = match &last.text {
                    Some(old) => old == text,
                    None => last.text_hash == text_hash(text),
                };
                let toolpaths = last.program != record.program;
                let choices = last.choices != record.choices;
                let state = if same_text {
                    "same"
                } else if toolpaths {
                    "toolpaths_changed"
                } else if choices {
                    "choices_changed"
                } else {
                    "post_changed"
                };
                let mut c = json!({
                    "state": state,
                    "posted": last.date,
                    "mitcad": last.mitcad,
                    "dialect": last.dialect,
                    "units": last.units,
                    "lines": last.lines,
                    "toolpaths_changed": toolpaths,
                    "choices_changed": choices,
                });
                if state == "post_changed" {
                    match &last.text {
                        Some(old) => {
                            let lines = compare_lines(old, text);
                            c["changed"] = json!(lines.changed);
                            c["removed"] = json!(lines.removed);
                            c["added"] = json!(lines.added);
                            c["changes"] = json!(lines.changes);
                            c["complete"] = json!(lines.complete);
                        }
                        // Too long to keep: a change, without its lines.
                        None => {
                            c["changes"] = json!([]);
                            c["complete"] = json!(false);
                        }
                    }
                }
                c
            }
        };
        let record_code = record.code.clone();
        let record = json!({
            "dialect": record.dialect,
            "units": record.units,
            "program": record.program,
            "choices": record.choices,
            "mitcad": mitcad_appinfo::program(),
        });
        let mut record = record;
        if let Some(code) = record_code {
            record["code"] = json!(code);
        }
        (compare, record)
    }

    fn cam_library_posts(&self, project: Option<&Path>) -> (Vec<Value>, Vec<String>) {
        let mut posts = Vec::new();
        let mut problems = Vec::new();
        for kind in CamLibrary::ALL {
            let Ok(folder) = library::library_folder(kind, project) else {
                continue;
            };
            let (found, trouble) = library::read_posts(kind, &folder);
            problems.extend(trouble);
            for p in found {
                let in_design = self
                    .state()
                    .cam
                    .post(&p.id)
                    .and_then(|d| d.read().ok())
                    .is_some_and(|d| d == p.post);
                posts.push(json!({
                    "library": kind.id(),
                    "id": p.id,
                    "controller": format!("{}{}", my::PREFIX, p.id),
                    "name": p.post.name,
                    "version": p.post.version,
                    "lathe": p.post.is_lathe(),
                    "path": p.path.display().to_string(),
                    "in_design": in_design,
                }));
            }
        }
        (posts, problems)
    }

    fn bring_cam_my_post(
        &mut self,
        controller: &str,
        library_kind: CamLibrary,
        project: Option<&Path>,
    ) -> Result<(), ModelError> {
        let Some(id) = my::post_id(controller) else {
            return Ok(());
        };
        if self.state().cam.post(id).is_some() {
            return Ok(());
        }
        let Ok(folder) = library::library_folder(library_kind, project) else {
            return Ok(());
        };
        let (found, _) = library::read_posts(library_kind, &folder);
        if let Some(item) = found.into_iter().find(|p| p.id == id) {
            let value = serde_json::to_value(&item.post).map_err(|e| invalid(e.to_string()))?;
            self.put_cam_my_post(id, &value)?;
        }
        Ok(())
    }
}

/// The record's fields `cam_post` knows before the text is written.
pub(crate) struct PostRecordFields {
    pub dialect: String,
    pub units: Units,
    pub program: String,
    pub choices: String,
    /// The program's code (SS1d); none on a lathe.
    pub code: Option<String>,
}
