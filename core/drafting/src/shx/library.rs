// SPDX-License-Identifier: MIT
//! Where a drawing's shape fonts come from, and what stands in for a
//! missing one.
//!
//! A text style names its font and big font by file (`romans.shx`,
//! `gbcbig.shx`; no extension means `.shx`). The library looks for them in
//! the user's font folders (a compiled `.shx`, else a source `.shp` of the
//! same name, compiled), and for a font that is not there:
//!
//! 1. the user's font map ([`FontMap`]: `missing.shx;replacement.shx`
//!    lines), when its replacement is there;
//! 2. the established alternatives of the font's family (`romans.shx` for
//!    `simplex.shx` and the other way round, `isocp.shx` for `isoct.shx`,
//!    the big fonts of the same code page), the first one there;
//! 3. a text font only: the established default font, [`DEFAULT_FONT`],
//!    when it is there, else MitCad's own [`BUILTIN_FONT`]. A big font or
//!    a line type's shape file has no stand-in: what it would draw is not
//!    drawn.
//!
//! Each step is said ([`Resolution::by`]), so that the application lists
//! every substitution in one report (`drafting_fonts`). The library the
//! renderer and the model's queries use is [`FontLibrary::shared`], which
//! the application sets up (`drafting_font_setup`).

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError, RwLock};

use serde::Serialize;

use super::text::{BigEncoding, StyleFonts};
use super::{FontKind, ShapeFont, compile_shp, read_shx};

/// MitCad's own shape font, as the user sees its name.
pub const BUILTIN_FONT: &str = "MitCad Lines";
/// The file name a font map or a text style names MitCad's own font by.
pub const BUILTIN_FILE: &str = "mitcad-lines.shx";
/// The established default font a missing text font is drawn with.
pub const DEFAULT_FONT: &str = "simplex.shx";

/// MitCad's own font (MIT, `core/drafting/fonts/mitcad-lines.shp`).
const BUILTIN_SOURCE: &str = include_str!("../../fonts/mitcad-lines.shp");

/// The largest font file read.
const FILE_MAX: u64 = 64 << 20;

/// What a font is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FontRole {
    /// A text style's font.
    Text,
    /// A text style's big font.
    Big,
    /// A shape file a complex line type takes its shapes from.
    Shapes,
}

/// How a font was found.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ResolvedBy {
    /// The font itself.
    Found,
    /// The replacement the user's font map gives.
    Map,
    /// An established alternative of its family.
    Table,
    /// The default font: [`DEFAULT_FONT`], else [`BUILTIN_FONT`].
    Default,
    /// Nothing: a big font or shape file without a stand-in.
    Missing,
}

/// Where a font named by a drawing comes from.
#[derive(Clone, Debug)]
pub struct Resolution {
    /// The name as the drawing gives it.
    pub requested: String,
    /// Its file name, in lower case ([`font_key`]).
    pub key: String,
    pub role: FontRole,
    pub by: ResolvedBy,
    /// The file name of the font drawn with ([`BUILTIN_FILE`] for MitCad's
    /// own); None when nothing is.
    pub used: Option<String>,
    /// The file read, None for MitCad's own font or nothing.
    pub file: Option<PathBuf>,
    pub font: Option<Arc<ShapeFont>>,
    /// Why a file of the requested name could not be read, when one is in
    /// a font folder.
    pub unreadable: Option<String>,
}

impl Resolution {
    /// Whether the drawing's font is drawn with another one, or not at all.
    pub fn substituted(&self) -> bool {
        self.by != ResolvedBy::Found
    }

    /// The name of the font drawn with as the user sees it: its file name,
    /// or [`BUILTIN_FONT`].
    pub fn used_name(&self) -> Option<&str> {
        self.used.as_deref().map(|used| {
            if used == BUILTIN_FILE {
                BUILTIN_FONT
            } else {
                used
            }
        })
    }
}

/// A font's file name as the library looks for it: the name without its
/// folder, in lower case, `.shx` added when it has no extension. None for
/// no name (the drawing's own font, which the sheets write with) and for
/// an outline font (`.ttf`, `.otf`, `.ttc`, `.pfb`), which the application
/// draws.
pub fn font_key(name: &str) -> Option<String> {
    let name = name.trim().trim_matches('"').trim();
    let file = name.rsplit(['/', '\\']).next().unwrap_or(name).trim();
    if file.is_empty() {
        return None;
    }
    let lower = file.to_lowercase();
    match Path::new(&lower).extension().and_then(|e| e.to_str()) {
        None => Some(format!("{lower}.shx")),
        Some("ttf" | "otf" | "ttc" | "pfb" | "pfm" | "fon") => None,
        Some(_) => Some(lower),
    }
}

/// The user's font map: a missing font's replacement, one
/// `missing.shx;replacement.shx` a line; `#` starts a comment line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontMap {
    entries: Vec<(String, String)>,
}

impl FontMap {
    /// Reads a font map's text: the map and each line it could not read,
    /// in words.
    pub fn parse(text: &str) -> (FontMap, Vec<String>) {
        let mut map = FontMap::default();
        let mut problems = Vec::new();
        for (index, raw) in text.lines().enumerate() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let pair = line
                .split_once(';')
                .and_then(|(from, to)| Some((font_key(from)?, font_key(to)?)));
            match pair {
                Some((from, to)) => map.insert(from, to),
                None => problems.push(format!(
                    "Line {} of the font map is not a font file and its replacement separated by a semicolon.",
                    index + 1
                )),
            }
        }
        (map, problems)
    }

    /// Maps a font to its replacement, over an earlier entry.
    pub fn insert(&mut self, from: String, to: String) {
        self.entries.retain(|(f, _)| *f != from);
        self.entries.push((from, to));
    }

    /// A font's replacement, by its [`font_key`].
    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(from, _)| from == key)
            .map(|(_, to)| to.as_str())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The established alternatives of a text font's family, by stem: the
/// first of them that is there stands in for a missing one.
const TEXT_ALTERNATIVES: &[(&str, &[&str])] = &[
    ("simplex", &["romans"]),
    ("romans", &["simplex"]),
    ("txt", &["monotxt"]),
    ("monotxt", &["txt"]),
    ("romand", &["romans"]),
    ("romanc", &["romand", "romans"]),
    ("romant", &["romanc", "romand", "romans"]),
    ("complex", &["romanc", "romand", "romans"]),
    ("italic", &["italicc", "romans"]),
    ("italicc", &["italic", "romans"]),
    ("italict", &["italicc", "italic", "romans"]),
    ("isocp", &["isoct", "isocp2", "romans"]),
    ("isocp2", &["isocp", "romans"]),
    ("isocp3", &["isocp", "romans"]),
    ("isoct", &["isocp", "isoct2", "romans"]),
    ("isoct2", &["isoct", "isocp", "romans"]),
    ("isoct3", &["isoct", "isocp", "romans"]),
    ("scripts", &["scriptc"]),
    ("scriptc", &["scripts"]),
    ("greeks", &["greekc"]),
    ("greekc", &["greeks"]),
    ("gothice", &["gothicg", "gothici"]),
    ("gothicg", &["gothice", "gothici"]),
    ("gothici", &["gothice", "gothicg"]),
];

/// The big fonts of one code page each: any of a group stands in for
/// another of it (never one of another code page, whose codes mean other
/// characters).
const BIG_GROUPS: &[&[&str]] = &[
    // Japanese.
    &["bigfont", "extfont", "extfont2", "@extfont2"],
    // Simplified Chinese.
    &["gbcbig", "hztxt"],
    // Traditional Chinese.
    &["chineset"],
    // Korean.
    &["whgtxt", "whgdtxt", "whtgtxt", "whtmtxt"],
];

fn alternatives(key: &str, role: FontRole) -> Vec<String> {
    let stem = key.strip_suffix(".shx").unwrap_or(key);
    let names: Vec<&str> = match role {
        FontRole::Text => TEXT_ALTERNATIVES
            .iter()
            .find(|(name, _)| *name == stem)
            .map(|(_, alts)| alts.to_vec())
            .unwrap_or_default(),
        FontRole::Big => BIG_GROUPS
            .iter()
            .find(|group| group.contains(&stem))
            .map(|group| group.iter().copied().filter(|n| *n != stem).collect())
            .unwrap_or_default(),
        FontRole::Shapes => Vec::new(),
    };
    names.into_iter().map(|n| format!("{n}.shx")).collect()
}

/// MitCad's own font, compiled once.
pub(crate) fn builtin() -> Arc<ShapeFont> {
    static BUILTIN: OnceLock<Arc<ShapeFont>> = OnceLock::new();
    BUILTIN
        .get_or_init(|| {
            // Its source is tested to compile (`shx/tests.rs`); an empty
            // font rather than a panic otherwise.
            Arc::new(
                compile_shp(BUILTIN_SOURCE).unwrap_or_else(|_| ShapeFont::new(FontKind::Unicode)),
            )
        })
        .clone()
}

/// A font looked for by its file name.
#[derive(Clone, Debug, Default)]
struct Lookup {
    found: Option<(Option<PathBuf>, Arc<ShapeFont>)>,
    unreadable: Option<String>,
}

#[derive(Clone, Debug, Default)]
struct Config {
    folders: Vec<PathBuf>,
    map: FontMap,
}

/// The fonts a drawing's styles name, found in the user's font folders and
/// kept once read.
#[derive(Debug, Default)]
pub struct FontLibrary {
    config: RwLock<Config>,
    cache: Mutex<HashMap<String, Lookup>>,
    /// Its setup ([`FontLibrary::generation`]).
    generation: AtomicU64,
}

impl FontLibrary {
    /// A library without font folders or a font map: every text font is
    /// drawn with MitCad's own.
    pub fn new() -> FontLibrary {
        FontLibrary::default()
    }

    /// The library the renderer and the model's queries use, which the
    /// application sets up.
    pub fn shared() -> &'static FontLibrary {
        static SHARED: OnceLock<FontLibrary> = OnceLock::new();
        SHARED.get_or_init(FontLibrary::new)
    }

    /// Where to look for fonts, in order, and the user's font map; the
    /// fonts read before are read again when next asked for.
    pub fn configure(&self, folders: Vec<PathBuf>, map: FontMap) {
        {
            let mut config = self.config.write().unwrap_or_else(PoisonError::into_inner);
            config.folders = folders;
            config.map = map;
        }
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        // Unique among every library's setups: what is known of one setup
        // is never taken for another's.
        static SETUPS: AtomicU64 = AtomicU64::new(0);
        self.generation.store(
            SETUPS.fetch_add(1, Ordering::Relaxed) + 1,
            Ordering::Relaxed,
        );
    }

    /// Which setup the library has ([`FontLibrary::configure`]): 0 before
    /// any (no folders, no map), else a number no other setup of any
    /// library has. The renderer's style key holds it, so that texts are
    /// drawn again with the fonts of a new setup.
    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::Relaxed)
    }

    /// The font folders, in order.
    pub fn folders(&self) -> Vec<PathBuf> {
        self.config
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .folders
            .clone()
    }

    /// The user's font map.
    pub fn map(&self) -> FontMap {
        self.config
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .map
            .clone()
    }

    /// MitCad's own font.
    pub fn builtin() -> Arc<ShapeFont> {
        builtin()
    }

    /// A font by its file name ([`font_key`]): from the font folders, else
    /// MitCad's own font by [`BUILTIN_FILE`].
    pub fn find(&self, key: &str) -> Option<Arc<ShapeFont>> {
        self.lookup(key).found.map(|(_, font)| font)
    }

    fn lookup(&self, key: &str) -> Lookup {
        if let Some(known) = self
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(key)
        {
            return known.clone();
        }
        let folders = self.folders();
        let mut lookup = search(&folders, key);
        if lookup.found.is_none() && key == BUILTIN_FILE {
            lookup.found = Some((None, builtin()));
        }
        self.cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(key.to_string(), lookup.clone());
        lookup
    }

    /// Where a font a drawing names comes from (see the module's steps).
    /// None for no name or an outline font, which are not shape fonts.
    pub fn resolve(&self, requested: &str, role: FontRole) -> Option<Resolution> {
        let key = font_key(requested)?;
        let first = self.lookup(&key);
        let mut res = Resolution {
            requested: requested.trim().to_string(),
            key: key.clone(),
            role,
            by: ResolvedBy::Missing,
            used: None,
            file: None,
            font: None,
            unreadable: first.unreadable.clone(),
        };
        let take = |res: &mut Resolution, by: ResolvedBy, used: &str, lookup: Lookup| {
            let Some((file, font)) = lookup.found else {
                return false;
            };
            res.by = by;
            res.used = Some(used.to_string());
            res.file = file;
            res.font = Some(font);
            true
        };
        if take(&mut res, ResolvedBy::Found, &key, first) {
            return Some(res);
        }
        let map = self.map();
        if let Some(to) = map.get(&key)
            && take(&mut res, ResolvedBy::Map, to, self.lookup(to))
        {
            return Some(res);
        }
        for alt in alternatives(&key, role) {
            if take(&mut res, ResolvedBy::Table, &alt, self.lookup(&alt)) {
                return Some(res);
            }
        }
        // A text font: the default font, else MitCad's own.
        if role == FontRole::Text
            && !take(
                &mut res,
                ResolvedBy::Default,
                DEFAULT_FONT,
                self.lookup(DEFAULT_FONT),
            )
        {
            res.by = ResolvedBy::Default;
            res.used = Some(BUILTIN_FILE.to_string());
            res.file = None;
            res.font = Some(builtin());
        }
        Some(res)
    }

    /// A text style's fonts as the text rendering draws with them: its
    /// font (always one, see [`FontLibrary::resolve`]) and its big font
    /// when there is one. `encoding` is the drawing's code page's, when it
    /// is an Asian one; else the big font's escape ranges decide. None when
    /// the style's font is no shape font (none named, or an outline font).
    pub fn style_fonts(
        &self,
        font: &str,
        big_font: &str,
        encoding: Option<BigEncoding>,
    ) -> Option<StyleFonts> {
        let main = self.resolve(font, FontRole::Text)?.font?;
        let big = self.resolve(big_font, FontRole::Big).and_then(|r| r.font);
        let encoding = encoding
            .or_else(|| big.as_deref().map(BigEncoding::guess))
            .unwrap_or(BigEncoding::ShiftJis);
        Some(StyleFonts {
            main,
            big,
            encoding,
        })
    }
}

/// Looks for a font file in the folders: a compiled `.shx` of the name in
/// any folder first, then a source `.shp` of its stem; any case.
fn search(folders: &[PathBuf], key: &str) -> Lookup {
    let mut lookup = Lookup::default();
    let stem = key.strip_suffix(".shx");
    let mut names = vec![key.to_string()];
    if let Some(stem) = stem {
        names.push(format!("{stem}.shp"));
    }
    for name in &names {
        for folder in folders {
            let Some(path) = file_in(folder, name) else {
                continue;
            };
            match read_font(&path) {
                Ok(font) => {
                    lookup.found = Some((Some(path), Arc::new(font)));
                    return lookup;
                }
                Err(reason) => {
                    if lookup.unreadable.is_none() {
                        lookup.unreadable = Some(reason);
                    }
                }
            }
        }
    }
    lookup
}

/// The file of a name in a folder, in any case.
fn file_in(folder: &Path, name: &str) -> Option<PathBuf> {
    let exact = folder.join(name);
    if exact.is_file() {
        return Some(exact);
    }
    std::fs::read_dir(folder)
        .ok()?
        .flatten()
        .find(|entry| {
            entry.file_name().to_string_lossy().to_lowercase() == name
                && entry
                    .file_type()
                    .is_ok_and(|t| t.is_file() || t.is_symlink())
        })
        .map(|entry| entry.path())
}

fn read_font(path: &Path) -> Result<ShapeFont, String> {
    let size = std::fs::metadata(path).map(|m| m.len()).unwrap_or(0);
    if size > FILE_MAX {
        return Err("the file is too large for a shape font".to_string());
    }
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let is_source = path
        .extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| e.eq_ignore_ascii_case("shp"));
    if is_source {
        compile_shp(&String::from_utf8_lossy(&bytes)).map_err(|e| e.to_string())
    } else {
        read_shx(&bytes).map_err(|e| e.to_string())
    }
}
