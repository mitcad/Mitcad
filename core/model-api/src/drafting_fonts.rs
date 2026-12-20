// SPDX-License-Identifier: MIT
//! Shape fonts of 2D drafting and their substitution (mitcad#4903;
//! `reference/drafting.md` "2D drafting", "Shape fonts and their substitution"): the
//! command `drafting_font_setup` gives the font library
//! (`mitcad_drafting::shx::FontLibrary::shared`) the user's font folders
//! and font map; the query `drafting_fonts` gives where each shape font a
//! drawing names comes from, every substitution among them and their
//! count, for the one report the application shows.

use std::collections::BTreeMap;
use std::path::PathBuf;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::shx::{
    BUILTIN_FONT, BigEncoding, DEFAULT_FONT, FontLibrary, FontMap, FontRole, Resolution,
    ResolvedBy, font_key,
};
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingFontCommand {
        "drafting_font_setup" => Setup {
            /// The folders shape fonts are looked for in, in order.
            #[serde(default)]
            folders: Vec<String>,
            /// The user's font map's text: a line
            /// `missing.shx;replacement.shx` each.
            #[serde(default)]
            map: String,
        },
    }
}

/// Runs `drafting_font_setup`. The library is the application's, shared
/// by its designs: the document is not changed.
pub(crate) fn run<K: Kernel>(
    _doc: &mut Document<K>,
    command: DraftingFontCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingFontCommand::Setup { folders, map } => {
            let folders: Vec<PathBuf> = folders
                .iter()
                .map(|f| f.trim())
                .filter(|f| !f.is_empty())
                .map(PathBuf::from)
                .collect();
            let (map, problems) = FontMap::parse(&map);
            let mapped = map.len();
            let library = FontLibrary::shared();
            library.configure(folders, map);
            Ok(json!({
                "folders": folder_names(library),
                "mapped": mapped,
                "problems": problems,
            }))
        }
    }
}

/// The `drafting_fonts` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingFontsQuery {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
}

/// A shape font a drawing names: the name as its first style gives it,
/// its role and the styles naming it.
struct Named {
    requested: String,
    role: FontRole,
    styles: Vec<String>,
}

/// Runs `drafting_fonts`: each shape font the drawing's text styles name
/// (their fonts and big fonts) and each shape file of its line types,
/// where it comes from, and the substitutions among them. Outline fonts
/// are the application's and not listed.
pub(crate) fn fonts<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingFontsQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let mut named: BTreeMap<(u8, String), Named> = BTreeMap::new();
    let mut codepage: Option<String> = None;
    if let Some(drafting) = drawing.drafting.get() {
        codepage = drafting
            .header
            .other("$DWGCODEPAGE")
            .and_then(|v| v.groups.first())
            .map(|g| g.1.trim().to_string());
        for style in drafting.tables.text_styles.iter() {
            add(&mut named, &style.font, FontRole::Text, &style.name);
            add(&mut named, &style.big_font, FontRole::Big, &style.name);
        }
        // A shape file's entry (70 bit 1) is kept raw: its file is 3.
        for object in drafting.objects.iter() {
            let shape_file = object.kind == "STYLE"
                && object
                    .value(70)
                    .and_then(|v| v.trim().parse::<i64>().ok())
                    .is_some_and(|flags| flags & 1 != 0);
            if shape_file && let Some(file) = object.value(3) {
                add(&mut named, file, FontRole::Shapes, "");
            }
        }
    }
    let library = FontLibrary::shared();
    let fonts: Vec<Value> = named
        .values()
        .filter_map(|n| {
            library
                .resolve(&n.requested, n.role)
                .map(|res| font_json(&res, &n.styles))
        })
        .collect();
    let substitutions: Vec<Value> = fonts
        .iter()
        .filter(|f| f["substituted"].as_bool() == Some(true))
        .cloned()
        .collect();
    let missing = fonts
        .iter()
        .filter(|f| f["by"] == json!(ResolvedBy::Missing))
        .count();
    let encoding = codepage.as_deref().and_then(BigEncoding::from_codepage);
    Ok(json!({
        "drawing": drawing.uid,
        "codepage": codepage,
        "encoding": encoding,
        "folders": folder_names(library),
        "default": DEFAULT_FONT,
        "builtin": BUILTIN_FONT,
        "substituted": substitutions.len(),
        "missing": missing,
        "fonts": fonts,
        "substitutions": substitutions,
    }))
}

/// The order of the roles in the answer.
fn rank(role: FontRole) -> u8 {
    match role {
        FontRole::Text => 0,
        FontRole::Big => 1,
        FontRole::Shapes => 2,
    }
}

/// A font a style names, once per file name and role.
fn add(named: &mut BTreeMap<(u8, String), Named>, name: &str, role: FontRole, style: &str) {
    let Some(key) = font_key(name) else {
        return;
    };
    let entry = named.entry((rank(role), key)).or_insert_with(|| Named {
        requested: name.trim().to_string(),
        role,
        styles: Vec::new(),
    });
    if !style.is_empty() && !entry.styles.iter().any(|s| s == style) {
        entry.styles.push(style.to_string());
    }
}

fn font_json(res: &Resolution, styles: &[String]) -> Value {
    json!({
        "font": res.requested,
        "file_name": res.key,
        "role": res.role,
        "by": res.by,
        "used": res.used_name(),
        "file": res.file.as_ref().map(|p| p.to_string_lossy().into_owned()),
        "kind": res.font.as_ref().map(|f| f.kind),
        "substituted": res.substituted(),
        "unreadable": res.unreadable,
        "styles": styles,
    })
}

fn folder_names(library: &FontLibrary) -> Vec<String> {
    library
        .folders()
        .iter()
        .map(|p| p.to_string_lossy().into_owned())
        .collect()
}
