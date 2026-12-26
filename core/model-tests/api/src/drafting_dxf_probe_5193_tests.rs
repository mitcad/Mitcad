// SPDX-License-Identifier: MIT
//! The strict reader's probe set of the 2D test files (mitcad#5193): with
//! `MITCAD_DXF_PROBE_DIR` set, every drawing of the 2D corpora
//! (`MITCAD_DXF2D_CORPUS`; `MITCAD_DWG2D_CORPUS`, folders separated as in
//! `PATH`) and the five sample drawings the ticket names
//! (`MITCAD_DWG_SAMPLES`: `a/*_example-imperial.dwg` and
//! `a/blocks_and_tables_-_*.dwg`) is opened as a drawing
//! (`drafting_import_dxf`, `drafting_import_dwg`) and exported with
//! `drafting_export_dxf` in each version, r2000 to r2018, as
//! `5193/<version>/<source>_<name>.dxf`. `5193/manifest.tsv` names each
//! file, its version and what it holds (file, version and holds, tab
//! separated, the file relative to the manifest's folder), for the probe
//! of `mitcad_private/tools/drafting-2d/probe-dxf.ps1` to open in turn;
//! a file of an earlier run not in it is not probed. Each file written
//! must read back in its version. Ignored in the checks: run by hand with
//! `--ignored` and the variable.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::{read_file, version};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The versions exported: the export's name and the file's `$ACADVER`.
const VERSIONS: [(&str, &str); 6] = [
    ("r2000", "AC1015"),
    ("r2004", "AC1018"),
    ("r2007", "AC1021"),
    ("r2010", "AC1024"),
    ("r2013", "AC1027"),
    ("r2018", "AC1032"),
];

/// The sample drawings the ticket names, in `MITCAD_DWG_SAMPLES/a`.
const SAMPLES: [&str; 5] = [
    "architectural_example-imperial.dwg",
    "civil_example-imperial.dwg",
    "mechanical_example-imperial.dwg",
    "blocks_and_tables_-_imperial.dwg",
    "blocks_and_tables_-_metric.dwg",
];

/// A drawing exported: where it comes from (`dxf2d`, `dwg2d` or
/// `sample`), its path relative to its folder, its file, and whether it
/// is a `.dwg`.
struct Source {
    group: &'static str,
    relative: String,
    path: PathBuf,
    dwg: bool,
}

/// The files under a folder with an extension, as paths relative to it,
/// sorted.
fn files_with(root: &Path, extension: &str) -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(extension))
            {
                let relative = path
                    .strip_prefix(root)
                    .unwrap_or(&path)
                    .to_string_lossy()
                    .replace('\\', "/");
                out.push((relative, path));
            }
        }
    }
    out.sort();
    out
}

/// The drawings to export: the 2D DXF corpus, the 2D DWG corpus and the
/// samples, a file met twice (a corpus folder naming the samples' too)
/// once.
fn sources() -> Vec<Source> {
    let mut out = Vec::new();
    if let Some(root) = std::env::var_os("MITCAD_DXF2D_CORPUS") {
        for (relative, path) in files_with(&PathBuf::from(root), "dxf") {
            out.push(Source {
                group: "dxf2d",
                relative,
                path,
                dwg: false,
            });
        }
    }
    if let Some(roots) = std::env::var_os("MITCAD_DWG2D_CORPUS") {
        for root in std::env::split_paths(&roots) {
            for (relative, path) in files_with(&root, "dwg") {
                out.push(Source {
                    group: "dwg2d",
                    relative,
                    path,
                    dwg: true,
                });
            }
        }
    }
    if let Some(root) = std::env::var_os("MITCAD_DWG_SAMPLES") {
        let folder = PathBuf::from(root).join("a");
        for name in SAMPLES {
            out.push(Source {
                group: "sample",
                relative: name.to_owned(),
                path: folder.join(name),
                dwg: true,
            });
        }
    }
    let mut seen = BTreeSet::new();
    out.retain(|s| {
        let key = std::fs::canonicalize(&s.path).unwrap_or_else(|_| s.path.clone());
        seen.insert(key)
    });
    out
}

/// Text for one column of the manifest: no tabs or line breaks.
fn column(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// A command's answer, or its refusal.
fn run(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|r| serde_json::from_str(&r).unwrap())
        .map_err(|e| e.to_string())
}

#[test]
#[ignore = "writes the strict reader's probe set; run by hand with MITCAD_DXF_PROBE_DIR (--ignored)"]
fn the_2d_test_files_are_exported_in_every_version_for_the_probe() {
    let Some(probe) = std::env::var_os("MITCAD_DXF_PROBE_DIR") else {
        eprintln!("MITCAD_DXF_PROBE_DIR is not set: the probe set is not written");
        return;
    };
    let sources = sources();
    if sources.is_empty() {
        eprintln!(
            "MITCAD_DXF2D_CORPUS, MITCAD_DWG2D_CORPUS and MITCAD_DWG_SAMPLES are not set: \
             the probe set is empty"
        );
        return;
    }
    let out = PathBuf::from(probe).join("5193");
    for (name, _) in VERSIONS {
        std::fs::create_dir_all(out.join(name)).unwrap();
    }
    let mut manifest = String::from("file\tversion\tholds\n");
    let mut failures = Vec::new();
    for source in &sources {
        let label = format!("{} {}", source.group, source.relative);
        let mut doc = Document::new(MockKernel::default());
        let import = if source.dwg {
            "drafting_import_dwg"
        } else {
            "drafting_import_dxf"
        };
        let opened = match run(
            &mut doc,
            json!({"cmd": import, "path": source.path.to_str().unwrap(), "name": "Probe"}),
        ) {
            Ok(opened) => opened,
            Err(e) => {
                failures.push(format!("{label}: not opened: {e}"));
                continue;
            }
        };
        let stem = source
            .relative
            .rsplit_once('.')
            .map_or(source.relative.as_str(), |(stem, _)| stem)
            .replace('/', "_");
        let file = format!("{}_{stem}.dxf", source.group);
        for (name, code) in VERSIONS {
            let path = out.join(name).join(&file);
            let exported = match run(
                &mut doc,
                json!({"cmd": "drafting_export_dxf", "drawing": "Probe",
                       "path": path.to_str().unwrap(), "version": name}),
            ) {
                Ok(exported) => exported,
                Err(e) => {
                    failures.push(format!("{label} {name}: not exported: {e}"));
                    continue;
                }
            };
            if exported["version"] != code {
                failures.push(format!(
                    "{label} {name}: written as {}",
                    exported["version"]
                ));
            }
            match read_file(&path) {
                Ok(back) if version(&back.drafting) == code => {}
                Ok(back) => failures.push(format!(
                    "{label} {name}: read back as {}",
                    version(&back.drafting)
                )),
                Err(e) => failures.push(format!("{label} {name}: not read back: {e}")),
            }
            let notes: Vec<&str> = exported["notes"]
                .as_array()
                .map(|n| n.iter().filter_map(Value::as_str).collect())
                .unwrap_or_default();
            let mut holds = format!(
                "{label} exported as {code}: {} entities read, {} layouts",
                opened["entities"], exported["layouts"]
            );
            if !notes.is_empty() {
                holds.push_str("; ");
                holds.push_str(&notes.join("; "));
            }
            manifest.push_str(&format!("{name}/{file}\t{name}\t{}\n", column(&holds)));
        }
    }
    std::fs::write(out.join("manifest.tsv"), manifest).unwrap();
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}
