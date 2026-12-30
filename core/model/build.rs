// SPDX-License-Identifier: MIT
//! The fingerprint of the code a simulation study's results come from: the
//! model's simulation code, the analysis mesher (with the vendored volume
//! mesher) and the solver. It goes into every results key
//! (`simulation::cache::results_key`), so results a cache folder kept from
//! an earlier mesher or solver are out of date, not taken for current ones
//! (mitcad#1335). Given to the crate as `MITCAD_SIMULATION_SOURCE`: 16
//! hexadecimal digits of FNV-1a over each file's path and bytes, in the
//! order of their paths, without carriage returns (a checkout with Windows
//! line ends gives the same key).

use std::fs;
use std::path::{Path, PathBuf};

/// The folders whose files the results depend on, relative to this crate.
const FOLDERS: &[&str] = &[
    "src/simulation",
    "../tetmesh/src",
    "../fea/src",
    "../gpu/src",
    "../voxel/src",
    "../flow/src",
    "../vec3/src",
    "../airfoil/src",
    "../propeller/src",
    "../aero/src",
    "../../third_party/fieldcraft/crates/mesh/src",
    "../../third_party/fieldcraft/crates/model/src",
    "../../third_party/fieldcraft/crates/parallel/src",
    // Pump studies (mitcad#6075).
    "../pump/src",
    // Loudspeaker studies (mitcad#7998).
    "../acoustics/src",
];

/// The folder whose files with this beginning are a study's document side
/// (`src/document/simulation*.rs`).
const DOCUMENT: (&str, &str) = ("src/document", "simulation");

/// Files of their own: how a driver's values follow from each other and
/// where its cone is (mitcad#7998).
const FILES: &[&str] = &[
    "src/driver_data.rs",
    "src/driver_values.rs",
    "src/document/driver_data.rs",
    "src/document/driver_cone.rs",
];

const OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const PRIME: u64 = 0x0000_0100_0000_01b3;

fn mix(hash: &mut u64, bytes: &[u8]) {
    for &byte in bytes {
        if byte == b'\r' {
            continue;
        }
        *hash ^= u64::from(byte);
        *hash = hash.wrapping_mul(PRIME);
    }
}

/// Every file under `folder`, recursively.
fn files_under(folder: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(folder) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files_under(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn main() {
    let root = PathBuf::from(std::env::var_os("CARGO_MANIFEST_DIR").expect("set by cargo"));
    let mut files = Vec::new();
    for folder in FOLDERS {
        let folder = root.join(folder);
        println!("cargo:rerun-if-changed={}", folder.display());
        files_under(&folder, &mut files);
    }
    for file in FILES {
        let file = root.join(file);
        println!("cargo:rerun-if-changed={}", file.display());
        files.push(file);
    }
    let (document, prefix) = DOCUMENT;
    let document = root.join(document);
    println!("cargo:rerun-if-changed={}", document.display());
    if let Ok(entries) = fs::read_dir(&document) {
        for entry in entries.flatten() {
            let path = entry.path();
            let named = path
                .file_name()
                .and_then(|name| name.to_str())
                .is_some_and(|name| name.starts_with(prefix));
            if named && path.is_file() {
                files.push(path);
            }
        }
    }
    // By the path below the crate, '/' between its parts on every system.
    let mut named: Vec<(String, PathBuf)> = files
        .into_iter()
        .map(|path| {
            let relative = path.strip_prefix(&root).unwrap_or(&path);
            let name = relative
                .components()
                .map(|part| part.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            (name, path)
        })
        .collect();
    named.sort();
    let mut hash = OFFSET;
    for (name, path) in &named {
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        mix(&mut hash, name.as_bytes());
        mix(&mut hash, &[0]);
        mix(&mut hash, &bytes);
        mix(&mut hash, &[0]);
    }
    println!("cargo:rustc-env=MITCAD_SIMULATION_SOURCE={hash:016x}");
}
