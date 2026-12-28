// SPDX-License-Identifier: MIT
//! `model_import` (mitcad#4405, docs/mcp.md "Live tools" and "Tools and
//! results"): a mesh or CAD file read into the design with the model's
//! `import_file`, from a file the connection may read (`path`) or from the
//! file's bytes sent inline (`data`, base64, with `filename`). Both servers
//! check the arguments here; each checks a path against its own folders
//! (the headless workspace, the application's folders for designs) and
//! writes inline bytes to a private file of its own, named `filename`, so
//! the base feature's `source` and the undo step name the file as sent.
//! That private file ([`InlineFile`]) and the live server's plan
//! ([`live_plan`]) are here too, below the bridges, so that their unit
//! tests run in `core.mcp` (mitcad#4433: the bridges' crate has no test
//! binary).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use serde_json::{Value, json};

/// The extensions `import_file` reads (`core/model-api/src/reference/import-export.md`
/// "Files"), compared without case, then those of `import_par`
/// ([`PAR_EXTENSIONS`]). The imports with a history (.f3d, .ipt and the
/// others) are not among them.
pub const IMPORT_EXTENSIONS: &[&str] = &[
    "step", "stp", "iges", "igs", "brep", "brp", "stl", "obj", "glb", "gltf", "3mf", "serp", "par",
    "psm", "asm",
];

/// The files `import_par` reads (mitcad#6766): exact bodies and assembly
/// structure, no history.
const PAR_EXTENSIONS: [&str; 3] = ["par", "psm", "asm"];

/// Whether a file of this name is read by `import_par`.
fn is_par_file(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, extension)| {
        PAR_EXTENSIONS
            .iter()
            .any(|known| extension.eq_ignore_ascii_case(known))
    })
}

/// The most bytes of a file sent inline: about 5.6 MB in base64, so that
/// the request stays within the transport's 8 MiB ([`crate::MAX_FRAME_BYTES`]).
pub const IMPORT_DATA_BYTES: usize = 4 * 1024 * 1024;

/// The fields passed on to `import_file` as they are.
const PASSED: [&str; 4] = ["name", "unit_mm", "wrap", "annotations"];

/// Where `model_import`'s file comes from.
#[derive(Debug, PartialEq, Eq)]
pub enum ImportSource {
    /// A file the server checks against its folders.
    Path(String),
    /// The file's bytes, sent inline, and the name it is imported as.
    Data { filename: String, bytes: Vec<u8> },
}

/// The file of a `model_import` call: `path`, or `data` with `filename`;
/// refused in words when both or neither are given, when the path has
/// `..` or a format `import_file` does not read, when the name is not a
/// plain file name, or when the data is not base64 or holds more than
/// [`IMPORT_DATA_BYTES`].
pub fn import_source(arguments: &Value) -> Result<ImportSource, String> {
    let path = text(arguments, "path")?;
    let data = text(arguments, "data")?;
    let filename = text(arguments, "filename")?;
    match (path, data) {
        (Some(_), Some(_)) => Err("Give either path or data, not both.".to_owned()),
        (None, None) => Err(
            "Give the file to import: path, or its bytes in data (base64) with filename."
                .to_owned(),
        ),
        (Some(path), None) => {
            if filename.is_some() {
                return Err("filename goes with data: a path names its file itself.".to_owned());
            }
            check_path(path)?;
            check_fields(path, arguments)?;
            Ok(ImportSource::Path(path.to_owned()))
        }
        (None, Some(data)) => {
            let filename = filename.ok_or_else(|| {
                "data needs filename: its extension says which format the bytes are.".to_owned()
            })?;
            check_filename(filename)?;
            check_fields(filename, arguments)?;
            let bytes = decode(data)?;
            Ok(ImportSource::Data {
                filename: filename.to_owned(),
                bytes,
            })
        }
    }
}

/// `import_file`'s own fields refused with a file `import_par` reads,
/// which has its names and its unit itself.
fn check_fields(name: &str, arguments: &Value) -> Result<(), String> {
    let given = PASSED
        .iter()
        .find(|field| arguments.get(**field).is_some_and(|v| !v.is_null()));
    match given {
        Some(field) if is_par_file(name) => Err(format!(
            "{field} does not go with .par, .psm and .asm files: they come in with their own names and unit."
        )),
        _ => Ok(()),
    }
}

/// The command that reads the file at `path` (checked by the server):
/// `import_file` with `name`, `unit_mm`, `wrap` and `annotations` as the
/// call gives them, or `import_par`, whose assembly takes its linked files only from its own
/// folder and the folders in it: the server allowed that place, not the
/// ones the assembly names.
pub fn import_command(path: &str, arguments: &Value) -> Value {
    if is_par_file(path) {
        return json!({"cmd": "import_par", "path": path, "own_folder": true});
    }
    let mut command = json!({"cmd": "import_file", "path": path});
    for field in PASSED {
        if let Some(value) = arguments.get(field).filter(|value| !value.is_null()) {
            command[field] = value.clone();
        }
    }
    command
}

/// Whether `import_file` or `import_par` reads a file of this name, by its
/// extension; in words which formats they read when not.
pub fn check_extension(name: &str) -> Result<(), String> {
    let extension = name
        .rsplit_once('.')
        .map(|(_, extension)| extension)
        .filter(|extension| !extension.is_empty() && !extension.contains(['/', '\\']));
    match extension {
        Some(extension)
            if IMPORT_EXTENSIONS
                .iter()
                .any(|known| extension.eq_ignore_ascii_case(known)) =>
        {
            Ok(())
        }
        _ => Err(format!(
            "model_import reads STEP (.step, .stp), IGES (.iges, .igs), BRep (.brep, .brp), STL, OBJ, glTF (.glb, .gltf), 3MF, SERP, .par, .psm and .asm files; {} is not one of them. Designs with their history are opened, not imported here.",
            match extension {
                Some(extension) => format!("a .{} file", crate::echoed(extension)),
                None => "a file without an extension".to_owned(),
            }
        )),
    }
}

/// A string field, or none when it is left out or null.
fn text<'a>(arguments: &'a Value, field: &str) -> Result<Option<&'a str>, String> {
    match arguments.get(field) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(text)) if text.is_empty() => Err(format!("{field} is empty.")),
        Some(Value::String(text)) => Ok(Some(text)),
        Some(_) => Err(format!("{field} must be a string.")),
    }
}

/// A path's own checks, before the server's folders: no `..`, a format
/// `import_file` reads.
fn check_path(path: &str) -> Result<(), String> {
    if path.split(['/', '\\']).any(|part| part == "..") {
        return Err("Paths cannot contain '..'.".to_owned());
    }
    check_extension(path)
}

/// A plain file name the private file can take on every system: no
/// folders, no characters a file name cannot hold, no device name.
fn check_filename(name: &str) -> Result<(), String> {
    let refused = || {
        Err::<(), _>(
            "filename must be a plain file name with its extension, such as part.stl: no folders or characters a file name cannot hold."
                .to_owned(),
        )
    };
    if name.len() > 255
        || name.starts_with([' ', '.'])
        || name.ends_with([' ', '.'])
        || name.chars().any(|c| {
            c.is_control() || matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
        })
    {
        return refused();
    }
    // The devices a Windows file name cannot be, also with an extension.
    let stem = name.split('.').next().unwrap_or_default().trim_end();
    let device = ["CON", "PRN", "AUX", "NUL"]
        .iter()
        .any(|device| stem.eq_ignore_ascii_case(device))
        || ["COM", "LPT"].iter().any(|prefix| {
            stem.len() == 4
                && stem.is_char_boundary(3)
                && stem[..3].eq_ignore_ascii_case(prefix)
                && stem[3..].chars().all(|c| c.is_ascii_digit())
        });
    if stem.is_empty() || device {
        return refused();
    }
    check_extension(name)
}

/// The file's bytes from standard base64 (the URL-safe symbols too,
/// whitespace and line breaks passed over), refused above
/// [`IMPORT_DATA_BYTES`] before they are decoded.
fn decode(data: &str) -> Result<Vec<u8>, String> {
    let symbols = data
        .bytes()
        .filter(|b| !b.is_ascii_whitespace() && *b != b'=')
        .count();
    let size = symbols / 4 * 3 + (symbols % 4).saturating_sub(1);
    if size > IMPORT_DATA_BYTES {
        return Err(too_large(size));
    }
    let not_base64 = || "data is not the file's bytes in base64.".to_owned();
    let mut bytes = Vec::with_capacity(size);
    let mut buffer = 0u32;
    let mut bits = 0u32;
    let mut padded = false;
    for symbol in data.bytes() {
        if symbol.is_ascii_whitespace() {
            continue;
        }
        if symbol == b'=' {
            padded = true;
            continue;
        }
        if padded {
            return Err(not_base64());
        }
        let value = match symbol {
            b'A'..=b'Z' => symbol - b'A',
            b'a'..=b'z' => symbol - b'a' + 26,
            b'0'..=b'9' => symbol - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            _ => return Err(not_base64()),
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push(((buffer >> bits) & 0xff) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    // One symbol alone at the end holds no whole byte.
    if bits >= 6 {
        return Err(not_base64());
    }
    if bytes.is_empty() {
        return Err("data holds no bytes.".to_owned());
    }
    Ok(bytes)
}

/// The refusal of inline data above the limit, in MiB.
fn too_large(size: usize) -> String {
    const MIB: f64 = 1024.0 * 1024.0;
    format!(
        "The file in data is {:.1} MiB; at most {} MiB can be sent inline. Put the file where this connection reads files and give its path instead.",
        size as f64 / MIB,
        IMPORT_DATA_BYTES / (1024 * 1024)
    )
}

// The private file of inline bytes and the live server's plan (moved from
// core/ffi/src/mcp/model_import.rs, mitcad#4433).

/// The start of the private folders' names in the system's folder for
/// temporary files; [`remove_inline_file`] removes only such a folder.
const FOLDER_PREFIX: &str = "mitcad-mcp-import-";

/// A file sent inline, written to a private folder of its own; dropped,
/// the file and its folder are removed.
pub struct InlineFile {
    file: PathBuf,
}

impl InlineFile {
    /// Writes `bytes` as `filename` (a plain name [`import_source`]
    /// checked) in a new private folder.
    pub fn write(filename: &str, bytes: &[u8]) -> Result<Self, String> {
        static NEXT_FOLDER: AtomicU64 = AtomicU64::new(0);
        let cannot = |e: io::Error| format!("The file sent inline could not be written: {e}");
        let temporary = std::env::temp_dir();
        let mut made = None;
        for _ in 0..32 {
            let folder = temporary.join(format!(
                "{FOLDER_PREFIX}{}-{}",
                std::process::id(),
                NEXT_FOLDER.fetch_add(1, Ordering::Relaxed)
            ));
            match private_folder(&folder) {
                Ok(()) => {
                    made = Some(folder);
                    break;
                }
                // A folder left by an earlier process of the same id.
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {}
                Err(e) => return Err(cannot(e)),
            }
        }
        let folder = made.ok_or_else(|| {
            "The file sent inline could not be written: no private folder could be made.".to_owned()
        })?;
        let inline = Self {
            file: folder.join(filename),
        };
        private_file(&inline.file, bytes).map_err(cannot)?;
        Ok(inline)
    }

    /// The private file's path.
    pub fn path(&self) -> &Path {
        &self.file
    }

    /// The file's path, kept after `self` is gone (the live server's,
    /// which [`remove_inline_file`] removes after the import).
    pub fn keep(mut self) -> PathBuf {
        std::mem::take(&mut self.file)
    }
}

impl Drop for InlineFile {
    fn drop(&mut self) {
        // Empty once kept.
        if !self.file.as_os_str().is_empty() {
            remove_inline_file(&self.file);
        }
    }
}

/// Makes `folder`, readable only by this user where the system has such
/// rights (on Windows the user's own folder for temporary files is).
fn private_folder(folder: &Path) -> io::Result<()> {
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(folder)
}

/// Writes a new file (never one that is there, nor through a link).
fn private_file(file: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut written = options.open(file)?;
    written.write_all(bytes)?;
    written.flush()
}

/// Removes a file [`InlineFile::write`] made and its folder; any other
/// path is left as it is.
pub fn remove_inline_file(file: &Path) {
    let Some(folder) = file.parent() else {
        return;
    };
    let ours = folder
        .file_name()
        .and_then(|name| name.to_str())
        .is_some_and(|name| name.starts_with(FOLDER_PREFIX))
        && folder.parent() == Some(std::env::temp_dir().as_path());
    if ours {
        let _ = fs::remove_file(file);
        let _ = fs::remove_dir(folder);
    }
}

/// The live `model_import`'s plan (mitcad#4405): the call checked, and for
/// a path `{"path", "extensions"}` (the given path, which the application
/// checks against its folders for designs with these extensions, and the
/// import's command without its path in `command`), or for inline
/// bytes `{"temporary", "filename", "command"}`: the private file written,
/// which [`remove_inline_file`] removes after the import.
pub fn live_plan(arguments: &Value) -> Result<Value, String> {
    Ok(match import_source(arguments)? {
        ImportSource::Path(given) => {
            let mut command = import_command(&given, arguments);
            if let Some(command) = command.as_object_mut() {
                command.remove("path");
            }
            json!({"path": given, "extensions": IMPORT_EXTENSIONS, "command": command})
        }
        ImportSource::Data { filename, bytes } => {
            let file = InlineFile::write(&filename, &bytes)?.keep();
            let Some(temporary) = file.to_str().map(str::to_owned) else {
                remove_inline_file(&file);
                return Err("MCP paths must be valid UTF-8".to_owned());
            };
            let command = import_command(&temporary, arguments);
            json!({"temporary": temporary, "filename": filename, "command": command})
        }
    })
}
