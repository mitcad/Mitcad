// SPDX-License-Identifier: MIT
//! The stored body of the parts reported on GitHub mitcad/Mitcad#1657
//! (mitcad#4887; `MITCAD_MITCAD_REPORTED`/`github-1657`, when there): a part
//! saved by a program of 2006, whose stored body did not read ("a negative
//! node index") and which came in empty. Every part of that folder reads
//! its active configuration's bodies without an error, each a solid
//! without issues. Skipped without the folder or a part in it.

use std::path::PathBuf;

use mitcad_sldprt::PartFile;
use mitcad_xt::{BodyKind, Options};

#[test]
fn the_reported_older_part_s_stored_body_comes_in() {
    let Some(root) = std::env::var_os("MITCAD_MITCAD_REPORTED") else {
        eprintln!("MITCAD_MITCAD_REPORTED not set: skipped");
        return;
    };
    let folder = PathBuf::from(root).join("github-1657");
    let mut parts: Vec<PathBuf> = std::fs::read_dir(&folder)
        .map(|entries| {
            entries
                .filter_map(|e| e.ok().map(|e| e.path()))
                .filter(|p| mitcad_sldprt::is_part_path(p))
                .collect()
        })
        .unwrap_or_default();
    parts.sort();
    if parts.is_empty() {
        eprintln!("no part in {}: skipped", folder.display());
        return;
    }
    for (k, path) in parts.iter().enumerate() {
        let part = PartFile::open(path).expect("the part opens");
        let active = part.active().expect("the part has a configuration");
        let read = part.bodies(active.id, &Options::default());
        // The versions read, for the log (`--nocapture`; no file names).
        eprintln!(
            "part {}: {:?}",
            k + 1,
            read.transmits
                .iter()
                .map(|t| (t.modeller_version, t.schema.clone(), t.nodes))
                .collect::<Vec<_>>()
        );
        assert!(read.errors.is_empty(), "part {}: {:?}", k + 1, read.errors);
        assert!(!read.bodies.is_empty(), "part {}: no body", k + 1);
        assert!(read.warnings(false).is_empty(), "part {}", k + 1);
        for b in &read.bodies {
            assert_eq!(b.kind, BodyKind::Solid, "part {}", k + 1);
            assert!(b.issues.is_empty(), "part {}: {:?}", k + 1, b.issues);
            assert_eq!(b.check.free_edges, 0, "part {}", k + 1);
        }
    }
}
