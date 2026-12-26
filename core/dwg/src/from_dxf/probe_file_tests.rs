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
/// ([`super::refused`]), a proxy of a pair of versions left out or a proxy
/// entity, a record as the specification's text has it and MitCad does not
/// (`specified-…`), a region or a field's value of made-up bytes. A layout
/// that a drawing's file has in its version must open (mitcad#6522).
fn holds(name: &str, v: Version) -> &'static str {
    let layout = if name.starts_with("layout-table") {
        name != "layout-table-none" && super::refused("ACAD_TABLE", v)
    } else if matches!(name, "layout-mleader-none" | "layout-mleader-groups") {
        false
    } else if matches!(
        name,
        "layout-mleader" | "layout-mleader-alone" | "layout-annotation-multileaders"
    ) {
        super::refused("MULTILEADER", v)
    } else {
        name.starts_with("layout-") || name.starts_with("specified-")
    };
    let proxies = name.starts_with("proxy-entities-")
        || name.starts_with("proxies-")
            && !(v == Version::R2013 && matches!(name, "proxies-R2007" | "proxies-R2010"));
    let bodies = name == "kinds-k" && v >= Version::R2013;
    let variant = name.starts_with("sample2d-R2007-own-");
    if layout || proxies || bodies || variant {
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
        // As a drawing's own file has them, or left out of it.
        ("layout-table-overrides", Version::R2007, true),
        ("layout-table-overrides-fill", Version::R2004, false),
        ("layout-table-plain", Version::R2018, false),
        ("layout-table-none", Version::R2018, true),
        ("layout-mleader", Version::R2007, true),
        ("layout-mleader-alone", Version::R2010, false),
        ("layout-mleader-none", Version::R2010, true),
        ("layout-mleader-groups", Version::R2000, true),
        ("layout-field-256", Version::R2007, false),
        ("specified-alignment", Version::R2004, false),
        ("specified-no-reference", Version::R2010, false),
        ("proxy-entities-R2010", Version::R2013, false),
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
