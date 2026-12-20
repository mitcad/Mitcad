// SPDX-License-Identifier: MIT
//! Recover (mitcad#5229): a damaged DXF or DWG file read as far as it can
//! be, then audited with its defects fixed ([`crate::audit`]). What was
//! mended is counted by kind ([`Repair`]) and said in words; where each
//! fault is goes to `details`, for the log and the agents' answer only.
//!
//! The DXF file's groups are mended by `dxf::recover`, the DWG file's
//! sections, pages and object map by [`mitcad_dwg::recover`].

use std::path::Path;

use serde_json::{Value, json};

use crate::audit::{self, Audited};
use crate::dwg::{self, DwgRead};
use crate::dxf::{DxfRead, read_pairs};

/// A kind of repair Recover makes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Repair {
    // A DXF file's.
    LinesSkipped,
    SectionsClosed,
    TablesClosed,
    BlocksClosed,
    EntriesCut,
    GroupsLeftOut,
    SectionsMade,
    EndMade,
    // A DWG file's.
    CutShort,
    PagesScanned,
    PagesSkipped,
    PagesCut,
    ChecksumsFailed,
    SectionsCut,
    SectionsMissing,
    MapRunsDamaged,
    MapEntriesSkipped,
    ObjectsDamaged,
    ObjectsFound,
    ObjectsNotRead,
}

const END_MADE: &str = "the missing end of the file made";
const CUT_SHORT: &str = "the file is cut short: read up to its end";
const SCANNED: &str = "the file's page maps were lost: its pages were found by a search";

/// `n` and the noun, singular or plural.
fn count(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

impl Repair {
    /// What the JSON knows it by.
    pub fn id(self) -> &'static str {
        match self {
            Repair::LinesSkipped => "lines_skipped",
            Repair::SectionsClosed => "sections_closed",
            Repair::TablesClosed => "tables_closed",
            Repair::BlocksClosed => "blocks_closed",
            Repair::EntriesCut => "entries_cut",
            Repair::GroupsLeftOut => "groups_left_out",
            Repair::SectionsMade => "sections_made",
            Repair::EndMade => "end_made",
            Repair::CutShort => "cut_short",
            Repair::PagesScanned => "pages_scanned",
            Repair::PagesSkipped => "pages_skipped",
            Repair::PagesCut => "pages_cut",
            Repair::ChecksumsFailed => "checksums_failed",
            Repair::SectionsCut => "sections_cut",
            Repair::SectionsMissing => "sections_missing",
            Repair::MapRunsDamaged => "map_runs_damaged",
            Repair::MapEntriesSkipped => "map_entries_skipped",
            Repair::ObjectsDamaged => "objects_damaged",
            Repair::ObjectsFound => "objects_found",
            Repair::ObjectsNotRead => "objects_not_read",
        }
    }

    /// `n` of it in words (`2 sections closed where they broke off`).
    pub fn words(self, n: usize) -> String {
        let (one, many, done) = match self {
            Repair::EndMade => return END_MADE.to_owned(),
            Repair::CutShort => return CUT_SHORT.to_owned(),
            Repair::PagesScanned => return SCANNED.to_owned(),
            Repair::LinesSkipped => (
                "line that is no DXF group",
                "lines that are no DXF groups",
                "skipped",
            ),
            Repair::SectionsClosed => ("section", "sections", "closed where they broke off"),
            Repair::TablesClosed => ("table", "tables", "closed where they broke off"),
            Repair::BlocksClosed => (
                "block definition",
                "block definitions",
                "closed where they broke off",
            ),
            Repair::EntriesCut => ("entry", "entries", "cut short by the file's end left out"),
            Repair::GroupsLeftOut => ("group", "groups", "outside any section left out"),
            Repair::SectionsMade => ("missing section", "missing sections", "made"),
            Repair::PagesSkipped => ("damaged page", "damaged pages", "skipped"),
            Repair::PagesCut => ("page", "pages", "read only in part"),
            Repair::ChecksumsFailed => (
                "page whose checksum fails",
                "pages whose checksums fail",
                "read as far as they decode",
            ),
            Repair::SectionsCut => (
                "section cut short",
                "sections cut short",
                "read up to the end of the file",
            ),
            Repair::SectionsMissing => ("section", "sections", "not found"),
            Repair::MapRunsDamaged => (
                "damaged part of the object map",
                "damaged parts of the object map",
                "read up to the damage",
            ),
            Repair::MapEntriesSkipped => (
                "entry of the object map",
                "entries of the object map",
                "skipped",
            ),
            Repair::ObjectsDamaged => ("damaged object", "damaged objects", "left out"),
            Repair::ObjectsFound => (
                "object the object map lost",
                "objects the object map lost",
                "found again",
            ),
            Repair::ObjectsNotRead => (
                "object that could not be read",
                "objects that could not be read",
                "left out",
            ),
        };
        let done = match (n, done) {
            (1, "closed where they broke off") => "closed where it broke off",
            (1, "read as far as they decode") => "read as far as it decodes",
            (_, done) => done,
        };
        format!("{} {done}", count(n, one, many))
    }
}

/// What Recover mended and what Audit then found and fixed.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Recovery {
    /// The repairs made, by kind, each with its count (none of 0).
    pub repairs: Vec<(Repair, usize)>,
    /// Where each fault was: for the log and the agents' answer, never
    /// for a person's message.
    pub details: Vec<String>,
    /// Audit's findings, its defects fixed.
    pub audited: Audited,
    /// The entities read.
    pub entities: usize,
}

impl Recovery {
    fn new(mut repairs: Vec<(Repair, usize)>, details: Vec<String>) -> Self {
        repairs.retain(|&(_, n)| n > 0);
        Recovery {
            repairs,
            details,
            ..Recovery::default()
        }
    }

    /// How many of a repair were made.
    pub fn count(&self, repair: Repair) -> usize {
        self.repairs
            .iter()
            .find(|(r, _)| *r == repair)
            .map_or(0, |&(_, n)| n)
    }

    /// What Recover did, in words: the entities read, each repair, and
    /// Audit's note.
    pub fn summary(&self) -> String {
        let read = count(self.entities, "entity", "entities");
        let repairs: Vec<String> = self.repairs.iter().map(|&(r, n)| r.words(n)).collect();
        let mended = if repairs.is_empty() {
            "nothing was found damaged".to_owned()
        } else {
            repairs.join(", ")
        };
        format!("Recovered {read}: {mended}. {}", self.audited.note())
    }

    /// The repairs, the summary and the details as JSON (Audit's findings
    /// are given by the caller, as `drafting_audit` gives them).
    pub fn json(&self) -> Value {
        let repairs: Vec<Value> = self
            .repairs
            .iter()
            .map(|&(r, n)| json!({"kind": r.id(), "count": n, "text": r.words(n)}))
            .collect();
        json!({
            "entities": self.entities,
            "repairs": repairs,
            "summary": self.summary(),
            "details": self.details,
        })
    }

    fn audit(&mut self, drafting: &mut crate::space::Drafting) {
        self.audited = audit::audit(drafting, true);
    }
}

/// Reads a damaged ASCII DXF file as far as it can be read, its groups
/// mended, then audits it with its defects fixed. Refused, with the reason
/// in words, when nothing of a drawing can be found in it.
pub fn dxf(bytes: &[u8]) -> Result<(DxfRead, Recovery), String> {
    let (pairs, mended) = crate::dxf::recover::mend(bytes)?;
    let made = mended.sections_made.len();
    let own = pairs
        .iter()
        .filter(|p| p.is(0, "SECTION"))
        .count()
        .saturating_sub(made);
    if own == 0 {
        return Err("no section of a DXF drawing could be found in it".to_owned());
    }
    let mut read = read_pairs(&pairs)?;
    let mut recovery = Recovery::new(
        vec![
            (Repair::LinesSkipped, mended.lines_skipped),
            (Repair::SectionsClosed, mended.sections_closed),
            (Repair::TablesClosed, mended.tables_closed),
            (Repair::BlocksClosed, mended.blocks_closed),
            (Repair::EntriesCut, mended.entries_cut),
            (Repair::GroupsLeftOut, mended.groups_left_out),
            (Repair::SectionsMade, made),
            (Repair::EndMade, usize::from(mended.end_made)),
        ],
        mended.details,
    );
    recovery.audit(&mut read.drafting);
    recovery.entities = read.read_count();
    Ok((read, recovery))
}

/// Reads a damaged `.dwg` drawing as far as it can be read, then audits
/// it with its defects fixed. Refused, with the reason in words, when it
/// is no drawing of a version the reader reads or nothing of it can be
/// found.
pub fn dwg(bytes: &[u8]) -> Result<(DwgRead, Recovery), String> {
    let (mut read, damage) = dwg::recover(bytes)?;
    let mut recovery = Recovery::new(
        vec![
            (Repair::CutShort, usize::from(damage.cut_short)),
            (Repair::PagesScanned, usize::from(damage.pages_scanned)),
            (Repair::PagesSkipped, damage.pages_skipped),
            (Repair::PagesCut, damage.pages_cut),
            (Repair::ChecksumsFailed, damage.checksums_failed),
            (Repair::SectionsCut, damage.sections_cut),
            (Repair::SectionsMissing, damage.sections_missing.len()),
            (Repair::MapRunsDamaged, damage.map_runs_damaged),
            (Repair::MapEntriesSkipped, damage.map_entries_skipped),
            (Repair::ObjectsDamaged, damage.objects_damaged),
            (Repair::ObjectsFound, damage.objects_found),
            (Repair::ObjectsNotRead, read.failed),
        ],
        damage.details,
    );
    for name in &damage.sections_missing {
        recovery
            .details
            .push(format!("the section {name} was not found"));
    }
    recovery.audit(&mut read.dxf.drafting);
    recovery.entities = read.dxf.read_count();
    Ok((read, recovery))
}

/// [`dxf`] of a file.
pub fn dxf_file(path: impl AsRef<Path>) -> Result<(DxfRead, Recovery), String> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    dxf(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

/// [`dwg`] of a file.
pub fn dwg_file(path: impl AsRef<Path>) -> Result<(DwgRead, Recovery), String> {
    let path = path.as_ref();
    let bytes = std::fs::read(path).map_err(|e| format!("{}: {e}", path.display()))?;
    dwg(&bytes).map_err(|e| format!("{}: {e}", path.display()))
}

#[cfg(test)]
#[path = "recover_dwg_tests.rs"]
mod dwg_tests;
