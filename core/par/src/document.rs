// SPDX-License-Identifier: MIT
//! A document: the compound file, its kind (the root storage's class id),
//! the release that saved it and its material.

use mitcad_cfb::{CfbError, CompoundFile, EntryKind, guid_bytes, guid_text};

use crate::bytes::{count_at, u16_at, u32_at, utf16_at};

/// The class ids of the kinds of document.
pub const COMPONENT_CLASS: &str = "23c52e80-4698-11ce-b307-0800363a1e02";
pub const SHEET_METAL_CLASS: &str = "dd8522e0-2375-11d0-ac05-080036fd1802";
pub const ASSEMBLY_CLASS: &str = "00c6bf00-483b-11ce-951a-08003601be52";
pub const ASSEMBLY_FAMILY_CLASS: &str = "04d613a0-a322-40b5-a2a4-36ca0de6f5d9";

/// The property set of a component's material, and the material's name in
/// it.
const MATERIAL_SET: &str = "cc024fca-6eb5-11ce-8aa2-08003601e988";
const MATERIAL_NAME: u32 = 3;

/// The release whose files the reader was tested with. Files of others are
/// read the same way; what does not read then names the file's release.
pub const TESTED_RELEASE: u16 = 219;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocKind {
    /// `.par`.
    Component,
    /// `.psm`.
    SheetMetal,
    /// `.asm`.
    Assembly,
}

/// An opened document.
pub struct Document {
    pub file: CompoundFile,
    pub kind: DocKind,
    /// The release that saved it (219), when the file says.
    pub release: Option<u16>,
}

impl Document {
    /// Opens a file, or says in words why it is not read.
    pub fn open(path: &std::path::Path) -> Result<Document, String> {
        let data = std::fs::read(path).map_err(|e| format!("the file cannot be read: {e}"))?;
        Document::parse(data)
    }

    pub fn parse(data: Vec<u8>) -> Result<Document, String> {
        let file = CompoundFile::parse(data).map_err(|e| match e {
            // (`.asm` is also the name of other programs' files: assembler
            // sources, other formats' assemblies.)
            CfbError::NotCompound => {
                "it is another kind of file with the same name ending, which this import does not read"
                    .to_owned()
            }
            _ => "the file is damaged or cut short".to_owned(),
        })?;
        let class = guid_text(&file.root().clsid);
        let kind = match class.as_str() {
            COMPONENT_CLASS => DocKind::Component,
            SHEET_METAL_CLASS => DocKind::SheetMetal,
            ASSEMBLY_CLASS => DocKind::Assembly,
            ASSEMBLY_FAMILY_CLASS => {
                return Err("the file holds a family of assemblies, which this import does not read: save the member you need as an assembly of its own and import that".to_owned());
            }
            _ => {
                return Err(
                    "it holds another kind of document, which this import does not read".to_owned(),
                );
            }
        };
        let release = file
            .read_path("/DocVersion2")
            .ok()
            .and_then(|b| u16_at(&b, 2))
            .filter(|&r| r > 0);
        Ok(Document {
            file,
            kind,
            release,
        })
    }

    /// A reason something of the file was not read, with the file's release
    /// when it is not the tested one.
    pub fn because(&self, why: &str) -> String {
        match self.release {
            Some(r) if r != TESTED_RELEASE => format!(
                "{why} (the file is of version {r}; this import has been tested with version {TESTED_RELEASE})"
            ),
            _ => why.to_owned(),
        }
    }

    /// The name of the component's material, when it has one.
    pub fn material(&self) -> Option<String> {
        // Property sets are root streams whose names begin with the
        // character 5.
        let entries = self.file.children("");
        let mut sets = entries
            .filter(|(_, e)| e.kind == EntryKind::Stream && e.name.starts_with('\u{5}'))
            .filter_map(|(_, e)| self.file.read(e).ok());
        sets.find_map(|set| property_text(&set, MATERIAL_SET, MATERIAL_NAME))
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty())
    }
}

/// A text property of a property set stream (MS-OLEPS): the set's format id
/// and the property's number.
fn property_text(b: &[u8], set: &str, property: u32) -> Option<String> {
    /// A string of UTF-16 code units; one of bytes.
    const TEXT: u32 = 31;
    const ANSI: u32 = 30;
    if u16_at(b, 0)? != 0xFFFE {
        return None;
    }
    let set = guid_bytes(set)?;
    let sets = count_at(b, 24)?.min(8);
    let at = (0..sets).find_map(|i| {
        let at = 28 + 20 * i;
        (b.get(at..at + 16)? == set).then(|| count_at(b, at + 16))?
    })?;
    let section = b.get(at..)?;
    let n = count_at(section, 4)?.min(section.len() / 8);
    let offset = (0..n).find_map(|i| {
        (u32_at(section, 8 + 8 * i)? == property).then(|| count_at(section, 12 + 8 * i))?
    })?;
    let value = section.get(offset..)?;
    let length = count_at(value, 4)?;
    match u32_at(value, 0)? {
        TEXT => utf16_at(value, 8, length),
        ANSI => {
            let raw = value.get(8..8usize.checked_add(length)?)?;
            let text = std::str::from_utf8(raw).ok()?;
            Some(text.trim_end_matches('\0').to_owned())
        }
        _ => None,
    }
}
