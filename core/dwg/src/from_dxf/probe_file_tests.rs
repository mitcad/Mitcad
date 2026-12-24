// SPDX-License-Identifier: MIT
//! The written files kept for a strict reader's check (mitcad#4877): with
//! `MITCAD_DXF_PROBE_DIR` set, each under its `4877/` with a manifest of
//! its own beside it (mitcad#6406), `manifest-<name>-<version>.tsv`: a
//! header line, then the file, its version and whether it must open. The
//! probe opens the files the manifests name; one manifest a file lets the
//! tests run beside each other.

use crate::Version;

/// Whether a file of a name must open in a strict reader, or is opened to
/// find a wrong record: a layout left out of a drawing's file
/// ([`super::refused`]), a proxy of a pair of versions left out, a region
/// whose body is made-up bytes.
fn holds(name: &str, v: Version) -> &'static str {
    let proxies = name.starts_with("proxies-")
        && !(v == Version::R2013 && matches!(name, "proxies-R2007" | "proxies-R2010"));
    let bodies = name == "kinds-k" && v >= Version::R2013;
    let variant = name.starts_with("sample2d-R2007-own-");
    if name.starts_with("layout-") || proxies || bodies || variant {
        "for information"
    } else {
        "must open"
    }
}

/// Keeps a file as `<name>-<version>.dwg`.
pub(super) fn keep(name: &str, v: Version, bytes: &[u8]) {
    keep_as(name, &format!("{name}-{}", v.name()), v, bytes);
}

/// Keeps a file as `<stem>.dwg`.
pub(super) fn keep_as(name: &str, stem: &str, v: Version, bytes: &[u8]) {
    let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir).join("4877");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{stem}.dwg")), bytes).unwrap();
    let line = format!("{stem}.dwg\t{}\t{}", v.name(), holds(name, v));
    let manifest = format!("file\tversion\tholds\n{line}\n");
    std::fs::write(dir.join(format!("manifest-{stem}.tsv")), manifest).unwrap();
}

#[test]
fn the_files_that_must_open_are_told_from_the_others() {
    for (name, v, must) in [
        ("sample2d-R2007-own", Version::R2007, true),
        ("sample2d-R2007-own-no-crc", Version::R2007, false),
        ("layout-table-overrides", Version::R2007, false),
        ("proxies-R2007", Version::R2013, true),
        ("proxies-R2010", Version::R2013, true),
        ("proxies-R2010", Version::R2018, false),
        ("proxies-R2004", Version::R2013, false),
        ("kinds-k", Version::R2010, true),
        ("kinds-k", Version::R2013, false),
    ] {
        assert_eq!(holds(name, v) == "must open", must, "{name} {v}");
    }
}
