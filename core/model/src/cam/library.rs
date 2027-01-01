// SPDX-License-Identifier: MIT
//! The machine library (mitcad#1013, owner 12.11.2026: a tool library per
//! machine in the user's settings, with a copy in the project): one JSON
//! file per machine with its tool library, `cam/machines/<id>.json`, in
//!
//! - the **user's** folder, beside MitCad's other libraries
//!   ([`set_user_cam_library`], else `MITCAD_CAM_LIBRARY_DIR`);
//! - a **project's** folder `cam-library`, versioned with the project.
//!
//! A design keeps its own copies of the machines its setups use
//! (`CamState::machines`, with the library, id and version they came
//! from), so that a library change never changes a design by itself.
//!
//! A file: `{"format": "mitcad-cam-machine", "version": 3, "machine":
//! {...}, "tools": {"tools": [...]}}`; its id is its file name. The
//! version counts the saves of that file.

use std::path::{Path, PathBuf};
use std::sync::RwLock;

use serde::{Deserialize, Serialize};

use super::{CamMachine, CamToolLibrary, MachineOrigin, valid_id};
use mitcad_cam::Machine;

/// The `format` of a machine file.
pub const MACHINE_FORMAT: &str = "mitcad-cam-machine";
/// The machines' folder in a library.
pub const MACHINES_DIR: &str = "cam/machines";
/// A project's library folder.
pub const PROJECT_LIBRARY_DIR: &str = "cam-library";
/// The largest machine file read.
pub const MAX_FILE: u64 = 4 << 20;

/// Which library a machine file is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum CamLibrary {
    User,
    Project,
}

impl CamLibrary {
    pub const ALL: [CamLibrary; 2] = [CamLibrary::User, CamLibrary::Project];

    pub fn id(self) -> &'static str {
        match self {
            CamLibrary::User => "user",
            CamLibrary::Project => "project",
        }
    }

    pub fn parse(text: &str) -> Option<CamLibrary> {
        CamLibrary::ALL.into_iter().find(|l| l.id() == text)
    }
}

static USER_LIBRARY: RwLock<Option<PathBuf>> = RwLock::new(None);

/// Sets the user's CAM library folder (the application sets it beside its
/// other libraries).
pub fn set_user_cam_library(folder: Option<PathBuf>) {
    *USER_LIBRARY.write().unwrap_or_else(|e| e.into_inner()) = folder;
}

/// The user's CAM library folder: the one set, else
/// `MITCAD_CAM_LIBRARY_DIR`.
pub fn user_cam_library() -> Option<PathBuf> {
    USER_LIBRARY
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
        .or_else(|| {
            std::env::var_os("MITCAD_CAM_LIBRARY_DIR")
                .filter(|d| !d.is_empty())
                .map(PathBuf::from)
        })
}

/// A library's folder: the user's, or the project's (`project` the
/// project's folder).
pub fn library_folder(library: CamLibrary, project: Option<&Path>) -> Result<PathBuf, String> {
    match library {
        CamLibrary::User => {
            user_cam_library().ok_or_else(|| "There is no user library folder.".to_owned())
        }
        CamLibrary::Project => project
            .map(|p| p.join(PROJECT_LIBRARY_DIR))
            .ok_or_else(|| "The design is in no project.".to_owned()),
    }
}

/// A machine file as it is written.
#[derive(Serialize, Deserialize)]
struct MachineFile {
    format: String,
    #[serde(default)]
    version: u32,
    /// The machine's id in a file exported from Machines and Tools…
    /// (mitcad#2839); a library's file is named by its id and has none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    machine: Machine,
    #[serde(default)]
    tools: CamToolLibrary,
}

/// A machine of a library.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryMachine {
    pub library: CamLibrary,
    pub id: String,
    pub version: u32,
    pub path: PathBuf,
    pub machine: Machine,
    pub tools: CamToolLibrary,
}

impl LibraryMachine {
    /// The design's copy of it.
    pub fn copy(&self) -> CamMachine {
        CamMachine {
            id: self.id.clone(),
            machine: self.machine.clone(),
            tools: self.tools.clone(),
            origin: Some(MachineOrigin {
                library: self.library.id().to_owned(),
                id: self.id.clone(),
                version: self.version,
            }),
        }
    }
}

/// Reads a machine file's text.
pub fn parse_machine(id: &str, text: &str) -> Result<(u32, CamMachine), String> {
    let file: MachineFile =
        serde_json::from_str(text).map_err(|e| format!("not a machine file: {e}"))?;
    if file.format != MACHINE_FORMAT {
        return Err(format!("not a machine file: its format is {}", file.format));
    }
    let machine = CamMachine {
        id: id.to_owned(),
        machine: file.machine,
        tools: file.tools,
        origin: None,
    };
    machine.check()?;
    Ok((file.version, machine))
}

/// A machine's tools as a file outside the design keeps them: without their
/// rows for the design's own materials (mitcad#7215), which no other design
/// has.
fn library_tools(machine: &CamMachine) -> CamToolLibrary {
    let mut machine = machine.clone();
    machine.leave_design();
    machine.tools
}

/// A machine file's text: the design's machine at a version.
pub fn machine_text(machine: &CamMachine, version: u32) -> String {
    let file = MachineFile {
        format: MACHINE_FORMAT.to_owned(),
        version,
        id: None,
        machine: machine.machine.clone(),
        tools: library_tools(machine),
    };
    let mut text = serde_json::to_string_pretty(&file).expect("a machine file always serializes");
    text.push('\n');
    text
}

/// A machine file to take elsewhere (Machines and Tools…' Export ›
/// Machine to File…, mitcad#2839): as a library keeps it, with the
/// machine's id and the library's version (1 for a design's machine).
pub fn exported_machine_text(machine: &CamMachine, version: u32) -> String {
    let file = MachineFile {
        format: MACHINE_FORMAT.to_owned(),
        version: version.max(1),
        id: Some(machine.id.clone()),
        machine: machine.machine.clone(),
        tools: library_tools(machine),
    };
    let mut text = serde_json::to_string_pretty(&file).expect("a machine file always serializes");
    text.push('\n');
    text
}

/// The library of MitCad's example machines (mitcad#2901): built into
/// MitCad and read-only, listed by `cam_library` with the user's and the
/// project's machines and copied into a design as theirs are; the copy is
/// the design's to edit, and saving it puts it into the user's or the
/// project's library.
pub const EXAMPLES: &str = "examples";

/// The example machines' files (`resources/cam/machines`), by id.
const EXAMPLE_FILES: &[(&str, &str)] = &[
    (
        "haas-mini-mill-pre-ngc",
        include_str!("../../../../resources/cam/machines/haas-mini-mill-pre-ngc.json"),
    ),
    // A small mill (R8, 1.5 kW): the speeds and feeds calculator's Small
    // rigidity, with its power check.
    (
        "tormach-1100m",
        include_str!("../../../../resources/cam/machines/tormach-1100m.json"),
    ),
    // A 600 x 500 mm router with the values its owner runs it with
    // (mitcad#8002).
    (
        "twotrees-ttc6050",
        include_str!("../../../../resources/cam/machines/twotrees-ttc6050.json"),
    ),
];

/// The example machines, each with its file's version.
pub fn example_machines() -> Vec<(u32, CamMachine)> {
    EXAMPLE_FILES
        .iter()
        .filter_map(|(id, text)| parse_machine(id, text).ok())
        .collect()
}

/// A machine file read back from anywhere (Import › Machine from File…):
/// the machine checked as `cam_machine_put` checks it, under the id the
/// file names, else `fallback_id`, and its version.
pub fn parse_machine_file(
    value: serde_json::Value,
    fallback_id: &str,
) -> Result<(u32, CamMachine), String> {
    let file: MachineFile = serde_json::from_value(value)
        .map_err(|_| "The machine file is damaged or of another kind.".to_owned())?;
    if file.format != MACHINE_FORMAT {
        return Err("The file is not a machine file.".to_owned());
    }
    let id = file
        .id
        .filter(|id| valid_id(id))
        .unwrap_or_else(|| fallback_id.to_owned());
    let machine = CamMachine {
        id,
        machine: file.machine,
        tools: file.tools,
        origin: None,
    };
    machine.check()?;
    Ok((file.version, machine))
}

/// The machines of a library folder, and what could not be read. Links
/// are not followed; files larger than [`MAX_FILE`] are left out.
pub fn read_library(library: CamLibrary, folder: &Path) -> (Vec<LibraryMachine>, Vec<String>) {
    let mut machines = Vec::new();
    let mut problems = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder.join(MACHINES_DIR)) else {
        return (machines, problems);
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(id) = name.strip_suffix(".json") else {
            continue;
        };
        if !valid_id(id) || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if !entry.metadata().is_ok_and(|m| m.len() <= MAX_FILE) {
            problems.push(format!("{}: {name} is too large", library.id()));
            continue;
        }
        let text = match std::fs::read_to_string(entry.path()) {
            Ok(text) => text,
            Err(e) => {
                problems.push(format!("{}: {name}: {e}", library.id()));
                continue;
            }
        };
        match parse_machine(id, &text) {
            Ok((version, machine)) => machines.push(LibraryMachine {
                library,
                id: id.to_owned(),
                version,
                path: entry.path(),
                machine: machine.machine,
                tools: machine.tools,
            }),
            Err(e) => problems.push(format!("{}: {name}: {e}", library.id())),
        }
    }
    (machines, problems)
}

/// Writes the design's machine into a library folder as `id` (the next
/// version of the file there, else version 1); returns the file and the
/// version.
pub fn write_machine(
    folder: &Path,
    id: &str,
    machine: &CamMachine,
) -> Result<(PathBuf, u32), String> {
    write_machine_expecting(folder, id, machine, None)
}

/// [`write_machine`], refused when the file's version is no longer
/// `expected` (another save in between: a library folder the shop shares;
/// 0 for a file that must be new).
pub fn write_machine_expecting(
    folder: &Path,
    id: &str,
    machine: &CamMachine,
    expected: Option<u32>,
) -> Result<(PathBuf, u32), String> {
    if !valid_id(id) {
        return Err(
            "A machine's id is 1 to 64 letters, digits, underscores or hyphens.".to_owned(),
        );
    }
    let dir = folder.join(MACHINES_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("The library folder cannot be made: {e}"))?;
    let path = dir.join(format!("{id}.json"));
    let now = super::tool_library::current_version(&path, |text| {
        parse_machine(id, text).ok().map(|(version, _)| version)
    });
    super::tool_library::check_expected(&format!("The machine {id}"), expected, now)?;
    let version = now + 1;
    crate::file::write_atomically(&path, machine_text(machine, version).as_bytes())
        .map_err(|e| format!("The machine file cannot be written: {e}"))?;
    Ok((path, version))
}

/// Refuses a change of the library machine `id` when its file's version is
/// no longer `expected` (another save in between, mitcad#7226).
pub fn check_machine_version(folder: &Path, id: &str, expected: Option<u32>) -> Result<(), String> {
    let path = folder.join(MACHINES_DIR).join(format!("{id}.json"));
    let now = super::tool_library::current_version(&path, |text| {
        parse_machine(id, text).ok().map(|(version, _)| version)
    });
    super::tool_library::check_expected("The machine", expected, now)
}

// Posts of the user's own (mitcad#2838): one file per post,
// `cam/posts/<id>.json`, beside the machines, as a design keeps it
// (`mitcad_cam::my_post`); its id is its file name.

/// The posts' folder in a library.
pub const POSTS_DIR: &str = "cam/posts";

/// A post of the user's own in a library.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryPost {
    pub library: CamLibrary,
    pub id: String,
    pub path: PathBuf,
    pub post: mitcad_cam::MyPost,
}

/// The posts of a library folder, and what could not be read (in words).
/// Links are not followed; files larger than [`MAX_FILE`] are left out.
pub fn read_posts(library: CamLibrary, folder: &Path) -> (Vec<LibraryPost>, Vec<String>) {
    let mut posts = Vec::new();
    let mut problems = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder.join(POSTS_DIR)) else {
        return (posts, problems);
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(id) = name.strip_suffix(".json") else {
            continue;
        };
        if !valid_id(id) || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if !entry.metadata().is_ok_and(|m| m.len() <= MAX_FILE) {
            problems.push(format!("{}: {name} is too large", library.id()));
            continue;
        }
        match std::fs::read_to_string(entry.path())
            .map_err(|e| e.to_string())
            .and_then(|text| mitcad_cam::MyPost::parse_text(&text))
        {
            Ok(post) => posts.push(LibraryPost {
                library,
                id: id.to_owned(),
                path: entry.path(),
                post,
            }),
            Err(e) => problems.push(format!("{}: {name}: {e}", library.id())),
        }
    }
    (posts, problems)
}

/// Writes a post of the user's own into a library folder as `id`, as it
/// is (its version is the post's own); returns the file.
pub fn write_post(folder: &Path, id: &str, post: &mitcad_cam::MyPost) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("A post's id is 1 to 64 letters, digits, underscores or hyphens.".to_owned());
    }
    let dir = folder.join(POSTS_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("The library folder cannot be made: {e}"))?;
    let path = dir.join(format!("{id}.json"));
    crate::file::write_atomically(&path, post.text().as_bytes())
        .map_err(|e| format!("The post file cannot be written: {e}"))?;
    Ok(path)
}

/// The holders' folder in a library (TL6b).
pub const HOLDERS_DIR: &str = "cam/holders";
/// The `format` of a holder file.
pub const HOLDER_FORMAT: &str = "mitcad-cam-holder";
/// The largest holder file read (its picture's mesh makes it bigger than
/// a machine's).
pub const MAX_HOLDER_FILE: u64 = 16 << 20;

/// A holder of the user's own made from a part (TL6b, Save as Holder…):
/// its name, the revolved outline below the gauge line and the part's
/// mesh for the picture, both up from the nose's face
/// ([`mitcad_cam::holder::PartHolder`]); the part it came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HolderFile {
    pub format: String,
    #[serde(default)]
    pub version: u32,
    pub name: String,
    pub gauge_length: f64,
    pub outline: Vec<[f64; 2]>,
    /// The picture's mesh, packed as a point cloud's points are: the
    /// vertices' little-endian f32 and the triangles' u32, each base64.
    #[serde(with = "packed_mesh")]
    pub mesh: mitcad_cam::holder::HolderMesh,
    /// The design and the body it was saved from (shown, not read).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<HolderSource>,
}

/// Where a holder file came from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HolderSource {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    pub body: String,
}

/// A holder's mesh in its file and the design: `{vertices, triangles}`,
/// each base64 of little-endian f32 (x, y, h) or u32 (three corners).
mod packed_mesh {
    use mitcad_cam::holder::HolderMesh;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    #[derive(Serialize, Deserialize)]
    struct Packed {
        vertices: String,
        triangles: String,
    }

    pub fn serialize<S: Serializer>(mesh: &HolderMesh, serializer: S) -> Result<S::Ok, S::Error> {
        let vertices: Vec<u8> = mesh
            .vertices
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        let triangles: Vec<u8> = mesh
            .triangles
            .iter()
            .flatten()
            .flat_map(|v| v.to_le_bytes())
            .collect();
        Packed {
            vertices: crate::base64::encode(&vertices),
            triangles: crate::base64::encode(&triangles),
        }
        .serialize(serializer)
    }

    fn words(text: &str, per: usize) -> Result<Vec<[u8; 4]>, String> {
        let bytes = crate::base64::decode(text)?;
        if bytes.len() % (4 * per) != 0 {
            return Err("its length is not whole".to_owned());
        }
        Ok(bytes.as_chunks::<4>().0.to_vec())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<HolderMesh, D::Error> {
        use serde::de::Error;
        let packed = Packed::deserialize(deserializer)?;
        let v = words(&packed.vertices, 3)
            .map_err(|e| D::Error::custom(format!("the mesh's vertices: {e}")))?;
        let t = words(&packed.triangles, 3)
            .map_err(|e| D::Error::custom(format!("the mesh's triangles: {e}")))?;
        Ok(HolderMesh {
            vertices: v
                .as_chunks::<3>()
                .0
                .iter()
                .map(|c| [0, 1, 2].map(|k| f32::from_le_bytes(c[k])))
                .collect(),
            triangles: t
                .as_chunks::<3>()
                .0
                .iter()
                .map(|c| [0, 1, 2].map(|k| u32::from_le_bytes(c[k])))
                .collect(),
        })
    }
}

impl HolderFile {
    /// The file read and checked: a holder MitCad can draw and check.
    pub fn parse(value: &serde_json::Value) -> Result<HolderFile, String> {
        let file: HolderFile = serde_json::from_value(value.clone())
            .map_err(|e| format!("The holder file cannot be read: {e}"))?;
        file.check()?;
        Ok(file)
    }

    fn check(&self) -> Result<(), String> {
        if self.format != HOLDER_FORMAT {
            return Err("The file is not a MitCad holder file.".to_owned());
        }
        if self.version > 1 {
            return Err("The holder file was written by a newer MitCad.".to_owned());
        }
        if self.name.trim().is_empty() {
            return Err("The holder has no name.".to_owned());
        }
        let ok_outline = self.outline.len() >= 3
            && self.outline.iter().flatten().all(|v| v.is_finite())
            && self.outline.iter().all(|p| p[0] >= 0.0);
        if !(self.gauge_length.is_finite() && self.gauge_length > 0.0) || !ok_outline {
            return Err("The holder's outline is not valid.".to_owned());
        }
        let n = self.mesh.vertices.len();
        if self.mesh.triangles.len() > mitcad_cam::holder::MAX_PART_HOLDER_TRIANGLES
            || self
                .mesh
                .triangles
                .iter()
                .flatten()
                .any(|&i| i as usize >= n)
            || self.mesh.vertices.iter().flatten().any(|v| !v.is_finite())
        {
            return Err("The holder's picture is not valid.".to_owned());
        }
        Ok(())
    }

    /// The name as tools write it, to compare: case and spaces free.
    pub fn key(name: &str) -> String {
        name.split_whitespace()
            .collect::<Vec<_>>()
            .join(" ")
            .to_lowercase()
    }
}

/// A holder of a library.
#[derive(Debug, Clone, PartialEq)]
pub struct LibraryHolder {
    pub library: CamLibrary,
    pub id: String,
    pub path: PathBuf,
    pub holder: HolderFile,
}

/// The holders of a library folder, and what could not be read (in
/// words). Links are not followed; files larger than [`MAX_HOLDER_FILE`]
/// are left out.
pub fn read_holders(library: CamLibrary, folder: &Path) -> (Vec<LibraryHolder>, Vec<String>) {
    let mut holders = Vec::new();
    let mut problems = Vec::new();
    let Ok(entries) = std::fs::read_dir(folder.join(HOLDERS_DIR)) else {
        return (holders, problems);
    };
    let mut entries: Vec<_> = entries.filter_map(Result::ok).collect();
    entries.sort_by_key(|e| e.file_name());
    for entry in entries {
        let Some(name) = entry.file_name().to_str().map(str::to_owned) else {
            continue;
        };
        let Some(id) = name.strip_suffix(".json") else {
            continue;
        };
        if !valid_id(id) || !entry.file_type().is_ok_and(|t| t.is_file()) {
            continue;
        }
        if !entry.metadata().is_ok_and(|m| m.len() <= MAX_HOLDER_FILE) {
            problems.push(format!("{}: {name} is too large", library.id()));
            continue;
        }
        match std::fs::read_to_string(entry.path())
            .map_err(|e| e.to_string())
            .and_then(|text| serde_json::from_str(&text).map_err(|e| e.to_string()))
            .and_then(|value| HolderFile::parse(&value))
        {
            Ok(holder) => holders.push(LibraryHolder {
                library,
                id: id.to_owned(),
                path: entry.path(),
                holder,
            }),
            Err(e) => problems.push(format!("{}: {name}: {e}", library.id())),
        }
    }
    (holders, problems)
}

/// Writes a holder into a library folder as `id`; returns the file.
pub fn write_holder(folder: &Path, id: &str, holder: &HolderFile) -> Result<PathBuf, String> {
    if !valid_id(id) {
        return Err("A holder's id is 1 to 64 letters, digits, underscores or hyphens.".to_owned());
    }
    let dir = folder.join(HOLDERS_DIR);
    std::fs::create_dir_all(&dir).map_err(|e| format!("The library folder cannot be made: {e}"))?;
    let path = dir.join(format!("{id}.json"));
    let mut text = serde_json::to_string(holder).expect("a holder always serializes");
    text.push('\n');
    crate::file::write_atomically(&path, text.as_bytes())
        .map_err(|e| format!("The holder file cannot be written: {e}"))?;
    Ok(path)
}

/// The fixtures' folder in a library (FX2).
pub const FIXTURES_DIR: &str = "cam/fixtures";
/// The largest fixture file read.
pub const MAX_FIXTURE_FILE: u64 = 256 << 20;
/// The longest name of a fixture.
const MAX_FIXTURE_NAME: usize = 80;

/// A fixture of the user's library: a design file, named as the file is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FixtureFile {
    pub name: String,
    pub path: PathBuf,
}

/// A fixture's name as its file can have it, or in words why not.
pub fn fixture_name(name: &str) -> Result<String, String> {
    let name = name.split_whitespace().collect::<Vec<_>>().join(" ");
    if name.is_empty() {
        return Err("Name the fixture.".to_owned());
    }
    if name.chars().count() > MAX_FIXTURE_NAME {
        return Err(format!(
            "A fixture's name has at most {MAX_FIXTURE_NAME} characters."
        ));
    }
    let device = {
        let stem = name.split('.').next().unwrap_or_default().to_uppercase();
        ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
            || (stem.len() == 4
                && (stem.starts_with("COM") || stem.starts_with("LPT"))
                && stem.ends_with(|c: char| c.is_ascii_digit()))
    };
    if name.starts_with('.')
        || name.ends_with('.')
        || device
        || name
            .chars()
            .any(|c| c.is_control() || "<>:\"/\\|?*".contains(c))
    {
        return Err(
            "The fixture's name is its file's: it cannot be used as one. Leave out < > : \" / \\ | ? * and dots at its ends."
                .to_owned(),
        );
    }
    Ok(name)
}

/// The file a new fixture of a name ([`fixture_name`]'s) is written to.
pub fn fixture_path(folder: &Path, name: &str) -> PathBuf {
    folder.join(FIXTURES_DIR).join(format!("{name}.mitcad"))
}

/// The fixtures of a library folder, by name. Links are not followed.
pub fn read_fixtures(folder: &Path) -> Vec<FixtureFile> {
    let Ok(entries) = std::fs::read_dir(folder.join(FIXTURES_DIR)) else {
        return Vec::new();
    };
    let mut out: Vec<FixtureFile> = entries
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .filter_map(|e| {
            let path = e.path();
            let name = path.file_name()?.to_str()?.strip_suffix(".mitcad")?;
            (!name.is_empty() && !name.starts_with('.')).then(|| FixtureFile {
                name: name.to_owned(),
                path: path.clone(),
            })
        })
        .collect();
    out.sort_by_key(|f| (f.name.to_lowercase(), f.name.clone()));
    out
}

/// The fixture of a name, case and spaces free.
pub fn find_fixture(folder: &Path, name: &str) -> Option<FixtureFile> {
    let key = HolderFile::key(name);
    read_fixtures(folder)
        .into_iter()
        .find(|f| HolderFile::key(&f.name) == key)
}

/// A fixture's design as text.
pub fn fixture_text(fixture: &FixtureFile) -> Result<String, String> {
    let name = &fixture.name;
    let size = std::fs::metadata(&fixture.path)
        .map_err(|e| format!("The fixture {name} cannot be read: {e}"))?
        .len();
    if size > MAX_FIXTURE_FILE {
        return Err(format!("The fixture {name} is too large a file."));
    }
    std::fs::read_to_string(&fixture.path)
        .map_err(|e| format!("The fixture {name} cannot be read: {e}"))
}

/// Writes a fixture's design.
pub fn write_fixture(path: &Path, design: &str) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("The library folder cannot be made: {e}"))?;
    }
    crate::file::write_atomically(path, design.as_bytes())
        .map_err(|e| format!("The fixture file cannot be written: {e}"))
}

/// Whether a library folder has a machine file of `id`.
pub fn has_machine(folder: &Path, id: &str) -> bool {
    valid_id(id)
        && folder
            .join(MACHINES_DIR)
            .join(format!("{id}.json"))
            .is_file()
}

/// Takes a machine's file out of a library folder (Machines and Tools…'s
/// library window, mitcad#2839); the designs that copied it keep their
/// copies.
pub fn remove_machine(folder: &Path, id: &str) -> Result<(), String> {
    if !has_machine(folder, id) {
        return Err("The library has no such machine.".to_owned());
    }
    std::fs::remove_file(folder.join(MACHINES_DIR).join(format!("{id}.json")))
        .map_err(|e| format!("The machine file cannot be removed: {e}"))
}
