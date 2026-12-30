// SPDX-License-Identifier: MIT
//! The written files kept for a strict reader's check (mitcad#4877): with
//! `MITCAD_DXF_PROBE_DIR` set, each under its `4877/` with a manifest of
//! its own beside it (mitcad#6406), `manifest-<name>-<version>.tsv`: a
//! header line, then the file, its version and whether it must open. The
//! probe opens the files the manifests name; one manifest a file lets the
//! tests run beside each other.

use crate::Version;

/// Whether a file of a name must open in a strict reader, or is opened to
/// find a wrong record: R2004's data as a proxy in R2000, which a drawing's
/// file leaves out ([`super::proxy`]), and a region or a field's value of
/// made-up bytes. Every layout a drawing's file has must open (mitcad#6522,
/// mitcad#6601).
fn holds(name: &str, v: Version) -> &'static str {
    let proxies = name.starts_with("proxies-") && v == Version::R2000;
    let made_up = name == "layout-field-256" || name == "kinds-k" && v >= Version::R2013;
    if proxies || made_up {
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
