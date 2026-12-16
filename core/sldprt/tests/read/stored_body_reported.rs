// SPDX-License-Identifier: MIT
//! The stored body of the parts reported on GitHub mitcad/Mitcad#1657
//! (mitcad#4887; `MITCAD_MITCAD_REPORTED`/`github-1657`, when there): a part
//! saved by a program of 2006, whose stored body did not read ("a negative
//! node index") and which came in empty. Check loose parts and the part
//! in the reporter's ZIP attachment. Skipped without the test files.

use std::path::{Path, PathBuf};

use mitcad_asm::brep::Surface;
use mitcad_model_base::internal::sha256::Sha256;
use mitcad_sldprt::PartFile;
use mitcad_xt::{BodyKind, Options, XtBody};

const ARCHIVE_ID: &str = "f90eefc5";
const PART_ID: &str = "956090d9";

fn check_part(bytes: Vec<u8>, number: usize) {
    let reported = Sha256::of(&bytes).to_string().starts_with(PART_ID);
    let part = PartFile::parse(bytes).expect("the part opens");
    let active = part.active().expect("the part has a configuration");
    let read = part.bodies(active.id, &Options::default());
    // The versions read, for the log (`--nocapture`; no file names).
    eprintln!(
        "part {number}: {:?}",
        read.transmits
            .iter()
            .map(|t| (t.modeller_version, &t.schema, t.nodes))
            .collect::<Vec<_>>()
    );
    assert!(read.errors.is_empty(), "part {number}: {:?}", read.errors);
    assert!(!read.bodies.is_empty(), "part {number}: no body");
    assert!(read.warnings(false).is_empty(), "part {number}");
    for b in &read.bodies {
        assert_eq!(b.kind, BodyKind::Solid, "part {number}");
        assert!(b.issues.is_empty(), "part {number}: {:?}", b.issues);
        assert_eq!(b.check.free_edges, 0, "part {number}");
        assert!(b.check.is_clean(), "part {number}: {:?}", b.check);
    }
    if reported {
        assert_eq!(read.transmits.len(), 1);
        assert_eq!(read.transmits[0].modeller_version, Some(1_601_267));
        assert_eq!(read.bodies.len(), 1);
        check_reported_geometry(&read.bodies[0]);
    }
}

fn check_reported_geometry(body: &XtBody) {
    // The configuration stores a 50 × 50 × 30 mm block with a 20 mm
    // through-hole normal to the 50 × 50 faces.
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-6;
    let (lo, hi) = body.geometry_box.expect("the stored solid has bounds");
    assert!(lo.into_iter().all(|value| near(value, 0.0)), "{lo:?}");
    assert!(
        hi.into_iter()
            .zip([50.0, 50.0, 30.0])
            .all(|(a, b)| near(a, b)),
        "{hi:?}"
    );
    assert_eq!(body.body.faces.len(), 7);
    assert!(body.body.faces.iter().any(|face| {
        matches!(&body.body.surfaces[face.surface], Surface::Cone { radius, half_angle, .. }
            if near(*radius, 10.0) && near(*half_angle, 0.0))
    }));
}

#[test]
fn the_reported_older_part_s_stored_body_comes_in() {
    let Some(root) = std::env::var_os("MITCAD_MITCAD_REPORTED") else {
        eprintln!("MITCAD_MITCAD_REPORTED not set: skipped");
        return;
    };
    let folder = PathBuf::from(root).join("github-1657");
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            eprintln!("no github-1657 report folder: skipped");
            return;
        }
        Err(e) => panic!("cannot read the github-1657 report folder: {e}"),
    };
    let mut files: Vec<_> = entries
        .map(|entry| entry.expect("the report folder entry is readable").path())
        .filter(|path| path.is_file())
        .collect();
    files.sort();

    let mut checked = 0;
    for path in files {
        if mitcad_sldprt::is_part_path(&path) {
            checked += 1;
            let bytes = std::fs::read(&path).expect("the part is readable");
            check_part(bytes, checked);
        } else if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("zip"))
        {
            let bytes = std::fs::read(&path).expect("the archive is readable");
            if !Sha256::of(&bytes).to_string().starts_with(ARCHIVE_ID) {
                continue;
            }
            let archive = mitcad_zip::Archive::new(bytes).expect("the report archive opens");
            let entry = archive
                .entries()
                .iter()
                .find(|entry| {
                    !entry.is_dir() && mitcad_sldprt::is_part_path(Path::new(&entry.name))
                })
                .expect("the archive contains the reported part");
            let bytes = archive.read(entry).expect("the part entry is readable");
            assert!(Sha256::of(&bytes).to_string().starts_with(PART_ID));
            checked += 1;
            check_part(bytes, checked);
        }
    }
    if checked == 0 {
        eprintln!("no part in the github-1657 report folder: skipped");
    }
}
