// SPDX-License-Identifier: MIT
//! The feature history of the reporter's part of GitHub mitcad/Mitcad#1529
//! (mitcad#4551; `MITCAD_MITCAD_REPORTED`/`github-1529`, when it is there,
//! found by its content id, the first 8 hex digits of its SHA-256): a sheet
//! metal bracket of the record container whose tree has Russian default
//! names. 84 of its nodes are references to classes declared earlier whose
//! names no English default name matches; they stayed of an unknown type
//! (its two default planes among them) and its base flange found one of
//! its four bends, so its history could not be replayed and its report
//! named no feature but those. Each now takes its class: by its Russian
//! default name, or by an earlier node named alike but for its numbers
//! (`archive::resolve`). Its three through holes' sizes have Russian
//! names too; they are read as the English ones (mitcad#4797). Skipped
//! without the file.

use std::path::{Path, PathBuf};

use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;

/// The part's content id.
const PART: &str = "4a592255";

/// The part under `folder` with the content id.
fn find(folder: &Path, id: &str) -> Option<PathBuf> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(folder)
        .ok()?
        .filter_map(|e| e.ok().map(|e| e.path()))
        .collect();
    entries.sort();
    entries.into_iter().find(|p| {
        mitcad_sldprt::is_part_path(p)
            && std::fs::read(p).is_ok_and(|d| Sha256::of(&d).to_string().starts_with(id))
    })
}

#[test]
fn a_russian_sheet_metal_part_s_features_all_take_their_class() {
    let Some(root) = std::env::var_os("MITCAD_MITCAD_REPORTED") else {
        eprintln!("MITCAD_MITCAD_REPORTED not set: skipped");
        return;
    };
    let folder = PathBuf::from(root).join("github-1529");
    let Some(path) = find(&folder, PART) else {
        eprintln!("no part {PART} in {}: skipped", folder.display());
        return;
    };
    let part = PartFile::open(&path).expect("the part opens");
    let active = part.active().expect("the part has a configuration");
    let design = mitcad_sldprt::history::design_of(&part, active.id, "part")
        .expect("the part keeps a feature tree for its configuration");
    let listed: Vec<String> = design
        .features
        .iter()
        .map(|f| format!("{} ({}): {}", f.name, f.kind.name(), f.notes.join("; ")))
        .collect();
    // The features as read, for the log (`--nocapture`).
    eprintln!("{listed:#?}");
    // No node of an unknown type: the planes change no body, the sheet
    // metal and flat pattern nodes neither.
    assert!(
        design
            .features
            .iter()
            .all(|f| f.kind.name() != "feature of an unknown type"),
        "{listed:#?}"
    );
    // The base flange finds its four bends, which its chain of five lines
    // fits.
    assert!(
        listed.iter().all(|f| !f.contains("does not fit its")),
        "{listed:#?}"
    );
    let counts = design.counts();
    // Its two fillets, its three hole wizard holes and its two cuts.
    assert_eq!(counts.get("fillet").map(|c| c.0), Some(2), "{listed:#?}");
    assert_eq!(counts.get("hole").map(|c| c.0), Some(3), "{listed:#?}");
    assert_eq!(counts.get("extrude").map(|c| c.0), Some(2), "{listed:#?}");
    // Its holes' Russian sizes (`Диаметр сквозного отверстия`, `Глубина
    // сквозного отверстия`) are read, and close their sketches: the second
    // hole does not take the second cut's sketch (`Эскиз14`) after its
    // sizes (mitcad#4797).
    assert!(
        listed
            .iter()
            .all(|f| !f.contains("its diameter was not read")),
        "{listed:#?}"
    );
    assert!(
        listed.iter().any(|f| f.starts_with("Эскиз14 (sketch)")),
        "{listed:#?}"
    );
    // Read, its report says what became of the history: kept, or why not.
    let report = mitcad_sldprt::history::read_report(&design, &active.name);
    assert_eq!(report["read"], true);
    assert_eq!(
        report["reason"].is_string(),
        !design.replayable(),
        "{report:#}"
    );
}
