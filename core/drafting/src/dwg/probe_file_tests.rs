// SPDX-License-Identifier: MIT
//! The written files kept for a strict reader's check (mitcad#4877): with
//! `MITCAD_DXF_PROBE_DIR` set, each under its `4877/` as
//! `<name>-<version>.dwg` with the DXF it was written from, and a manifest
//! of its own (mitcad#6406), `manifest-<name>-<version>.tsv`: a header
//! line, then the `.dwg`, its version and that it must open. The probe
//! opens the files the manifests name; one manifest a file lets the tests
//! run beside each other.

use mitcad_dwg::Version;

use crate::dxf::{DxfVersion, WriteOptions};
use crate::space::Drafting;

pub(super) fn keep(name: &str, d: &Drafting, v: Version, bytes: &[u8]) {
    let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") else {
        return;
    };
    let dir = std::path::PathBuf::from(dir).join("4877");
    std::fs::create_dir_all(&dir).unwrap();
    let stem = format!("{name}-{}", v.name());
    std::fs::write(dir.join(format!("{stem}.dwg")), bytes).unwrap();
    // The DXF it was written from, beside it.
    let options = WriteOptions {
        version: DxfVersion::of_code(v.id()),
        ..WriteOptions::default()
    };
    let text = crate::dxf::write_bytes(d, &options);
    std::fs::write(dir.join(format!("{stem}.dxf")), text).unwrap();
    let line = format!("{stem}.dwg\t{}\tmust open", v.name());
    let manifest = format!("file\tversion\tholds\n{line}\n");
    std::fs::write(dir.join(format!("manifest-{stem}.tsv")), manifest).unwrap();
}
