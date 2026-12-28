// SPDX-License-Identifier: MIT
//! The reader on one project and one family of each release in the
//! `.rvt`/`.rfa` corpus (`MITCAD_RVT_CORPUS`, skipped when unset), the
//! smallest of them: the imports' corpus tests read projects of 2024 only.
//! Files are named by the first 8 hex digits of their SHA-256 (the corpus
//! index's).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use mitcad_rvt::elements::Model;
use mitcad_rvt::{Kind, RvtFile};

/// The smallest file of each (release, family or project) of the corpus
/// index that is there: its size, content id and path.
fn smallest(dir: &Path) -> BTreeMap<(u32, bool), (u64, String, PathBuf)> {
    let index = std::fs::read_to_string(dir.join("index.tsv")).expect("the corpus index");
    let mut lines = index.lines().map(|l| l.split('\t').collect::<Vec<_>>());
    let header = lines.next().expect("the index's header");
    let column = |name: &str| header.iter().position(|h| *h == name).expect("a column");
    let columns = ["path", "sha256", "release", "kind"].map(column);
    let mut out = BTreeMap::new();
    for row in lines {
        let [path, sha, release, kind] = columns.map(|i| row.get(i).copied().unwrap_or_default());
        let path = dir.join(path);
        let (Ok(release), Ok(file)) = (release.parse::<u32>(), path.metadata()) else {
            continue;
        };
        if file.is_file() && matches!(kind, "family" | "project") {
            let id = sha.chars().take(8).collect::<String>();
            let entry = (file.len(), id, path);
            let best = out
                .entry((release, kind == "family"))
                .or_insert_with(|| entry.clone());
            if entry.0 < best.0 {
                *best = entry;
            }
        }
    }
    out
}

/// What is wrong with the file as a file of its release and kind.
fn problems(path: &Path, release: u32, family: bool) -> Result<Vec<String>, String> {
    let file = RvtFile::open(path).map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    if file.release() != Some(release) || (file.kind == Kind::Family) != family {
        out.push(format!("read as {:?} {:?}", file.release(), file.kind));
    }
    let schema = file.schema().map_err(|e| format!("schema: {e}"))?;
    out.extend(schema.stopped.iter().map(|s| format!("the schema: {s}")));
    let unknown = schema.unknown_encodings();
    out.extend(unknown.iter().map(|u| format!("field encoding {u}")));
    let model = Model::read(&file, &schema).map_err(|e| format!("elements: {e}"))?;
    let declared: BTreeSet<_> = model.declared.iter().map(|d| d.id).collect();
    if declared.is_empty() || model.elements.len() != declared.len() {
        out.push(format!(
            "{} elements of {}",
            model.elements.len(),
            declared.len()
        ));
    }
    let lost = model.elements.iter().filter(|e| e.partition.is_none());
    let lost = lost.count() + model.header_errors + model.object_errors;
    if lost > 0 {
        out.push(format!("{lost} records not found or not walked"));
    }
    // Projects of 2023 on keep their elements' geometry (mitcad#333).
    if !family && release >= 2023 && (model.geometry.is_empty() || model.geometry_errors > 0) {
        out.push(format!(
            "geometry of {} elements, {} records not walked",
            model.geometry.len(),
            model.geometry_errors
        ));
    }
    // A record read in part stops only at data the file's own schema does
    // not describe (extensible storage).
    for e in &model.elements {
        if let Some(error) = &e.error
            && !(error.contains("ESEntity") || error.contains("XMarshalledRec"))
        {
            out.push(format!("element {}: {error}", e.id));
        }
    }
    Ok(out)
}

#[test]
fn a_project_and_a_family_of_every_release_are_read() {
    let Some(dir) = std::env::var_os("MITCAD_RVT_CORPUS").map(PathBuf::from) else {
        eprintln!("MITCAD_RVT_CORPUS is not set: the corpus test is skipped");
        return;
    };
    if !dir.join("index.tsv").is_file() {
        eprintln!("no index under MITCAD_RVT_CORPUS: the corpus test is skipped");
        return;
    }
    let files = smallest(&dir);
    assert!(!files.is_empty(), "no corpus file found");
    let mut failures = Vec::new();
    for ((release, family), (_, id, path)) in &files {
        let found = problems(path, *release, *family).unwrap_or_else(|e| vec![e]);
        let shown = found.iter().take(5).cloned().collect::<Vec<_>>();
        if !shown.is_empty() {
            failures.push(format!("{id} ({release}): {}", shown.join("; ")));
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
