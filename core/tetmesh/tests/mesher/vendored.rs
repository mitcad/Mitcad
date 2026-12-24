// SPDX-License-Identifier: MIT
//! The vendored FieldCraft crates are FieldCraft's files unchanged
//! (mitcad#3240): the git object of each vendored source tree and licence
//! text, recomputed from the files on disk, is the one that
//! `third_party/fieldcraft/README.md` names for the upstream commit. A file
//! edited, added or removed by accident changes its tree's hash and fails
//! this test; moving to another upstream commit writes the new hashes into
//! the README in the same change.

use std::fs;
use std::path::{Path, PathBuf};

/// What the README's table must list: the sources and data taken from
/// FieldCraft (git trees) and its licence texts (git blobs). The crates'
/// `Cargo.toml` files are MitCad's and not listed.
const VENDORED: [&str; 6] = [
    "crates/mesh/src",
    "crates/model/src",
    "crates/model/data",
    "crates/parallel/src",
    "LICENSE-MIT",
    "LICENSE-APACHE",
];

fn fieldcraft_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../third_party/fieldcraft")
}

/// SHA-1 (FIPS 180-4), the hash of git's object names.
fn sha1(data: &[u8]) -> [u8; 20] {
    let mut h: [u32; 5] = [
        0x6745_2301,
        0xEFCD_AB89,
        0x98BA_DCFE,
        0x1032_5476,
        0xC3D2_E1F0,
    ];
    let mut message = data.to_vec();
    let bits = (data.len() as u64).wrapping_mul(8);
    message.push(0x80);
    while message.len() % 64 != 56 {
        message.push(0);
    }
    message.extend_from_slice(&bits.to_be_bytes());
    for block in message.as_chunks::<64>().0 {
        let mut w = [0u32; 80];
        for (i, word) in block.as_chunks::<4>().0.iter().enumerate() {
            w[i] = u32::from_be_bytes(*word);
        }
        for t in 16..80 {
            w[t] = (w[t - 3] ^ w[t - 8] ^ w[t - 14] ^ w[t - 16]).rotate_left(1);
        }
        let [mut a, mut b, mut c, mut d, mut e] = h;
        for (t, wt) in w.iter().enumerate() {
            let (f, k) = match t {
                0..=19 => ((b & c) | (!b & d), 0x5A82_7999),
                20..=39 => (b ^ c ^ d, 0x6ED9_EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1B_BCDC),
                _ => (b ^ c ^ d, 0xCA62_C1D6),
            };
            let next = a
                .rotate_left(5)
                .wrapping_add(f)
                .wrapping_add(e)
                .wrapping_add(k)
                .wrapping_add(*wt);
            e = d;
            d = c;
            c = b.rotate_left(30);
            b = a;
            a = next;
        }
        for (hi, v) in h.iter_mut().zip([a, b, c, d, e]) {
            *hi = hi.wrapping_add(v);
        }
    }
    let mut out = [0u8; 20];
    for (bytes, v) in out.as_chunks_mut::<4>().0.iter_mut().zip(h) {
        *bytes = v.to_be_bytes();
    }
    out
}

fn hex(id: &[u8; 20]) -> String {
    id.iter().map(|b| format!("{b:02x}")).collect()
}

/// A git object's name: the SHA-1 of its kind, size and content.
fn object_id(kind: &str, content: &[u8]) -> [u8; 20] {
    let mut object = format!("{kind} {}\0", content.len()).into_bytes();
    object.extend_from_slice(content);
    sha1(&object)
}

/// A file's mode in a git tree: executable or not (a checkout without the
/// executable bit, as on Windows, has none).
fn file_mode(path: &Path) -> &'static str {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = fs::metadata(path)
            .expect("a vendored file's metadata")
            .permissions()
            .mode();
        if mode & 0o111 != 0 {
            return "100755";
        }
    }
    #[cfg(not(unix))]
    let _ = path;
    "100644"
}

/// The git tree of a folder as it is on disk: its entries in git's order
/// (by name, a folder's name compared as if it ended in `/`), each its
/// mode, name and object.
fn tree_id(dir: &Path) -> [u8; 20] {
    let mut entries: Vec<(Vec<u8>, String, [u8; 20], &str)> = Vec::new();
    for entry in fs::read_dir(dir).expect("a vendored folder is readable") {
        let entry = entry.expect("a vendored folder's entry");
        let path = entry.path();
        let name = entry
            .file_name()
            .into_string()
            .expect("vendored names are UTF-8");
        let kind = entry.file_type().expect("a vendored entry's type");
        assert!(
            !kind.is_symlink(),
            "{} is a link; the vendored crates have none",
            path.display()
        );
        let (key, id, mode) = if kind.is_dir() {
            (format!("{name}/"), tree_id(&path), "40000")
        } else {
            let content = fs::read(&path).expect("a vendored file is readable");
            (name.clone(), object_id("blob", &content), file_mode(&path))
        };
        entries.push((key.into_bytes(), name, id, mode));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    let mut content = Vec::new();
    for (_, name, id, mode) in &entries {
        content.extend_from_slice(format!("{mode} {name}\0").as_bytes());
        content.extend_from_slice(id);
    }
    object_id("tree", &content)
}

/// The git object of a vendored path: a folder's tree or a file's blob.
fn vendored_id(path: &Path) -> [u8; 20] {
    if path.is_dir() {
        tree_id(path)
    } else {
        object_id(
            "blob",
            &fs::read(path).expect("a vendored file is readable"),
        )
    }
}

/// The README table's rows: the vendored path (the first cell) and the git
/// object named for it (the last cell), both in backticks.
fn readme_objects() -> Vec<(String, String)> {
    let readme = fs::read_to_string(fieldcraft_dir().join("README.md")).expect("the README");
    readme
        .lines()
        .filter(|line| line.starts_with('|'))
        .filter_map(|line| {
            let cells: Vec<&str> = line.trim_matches('|').split('|').map(str::trim).collect();
            let path = cells.first()?.strip_prefix('`')?.strip_suffix('`')?;
            let id = cells.last()?.strip_prefix('`')?.strip_suffix('`')?;
            (id.len() == 40 && id.bytes().all(|b| b.is_ascii_hexdigit()))
                .then(|| (path.to_string(), id.to_string()))
        })
        .collect()
}

#[test]
fn sha1_gives_git_object_names() {
    assert_eq!(
        hex(&sha1(b"abc")),
        "a9993e364706816aba3e25717850c26c9cd0d89d"
    );
    // Two blocks: the padding does not fit after 56 bytes.
    assert_eq!(
        hex(&sha1(
            b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"
        )),
        "84983e441c3bd26ebaae4aa1f95129e5e54670f1"
    );
    assert_eq!(
        hex(&object_id("blob", b"")),
        "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391"
    );
    assert_eq!(
        hex(&object_id("tree", b"")),
        "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
    );
}

#[test]
fn the_vendored_fieldcraft_files_are_the_upstream_commits_unchanged() {
    let listed = readme_objects();
    let paths: Vec<&str> = listed.iter().map(|(path, _)| path.as_str()).collect();
    assert_eq!(
        paths, VENDORED,
        "third_party/fieldcraft/README.md lists the vendored trees and licence texts with their git objects"
    );
    let dir = fieldcraft_dir();
    let changed: Vec<String> = listed
        .iter()
        .filter_map(|(path, expected)| {
            let actual = hex(&vendored_id(&dir.join(path)));
            (actual != *expected).then(|| format!("{path}: {actual}, the README names {expected}"))
        })
        .collect();
    assert!(
        changed.is_empty(),
        "vendored FieldCraft files differ from the upstream commit the README names (a vendored \
         crate changes only by a reviewed upstream diff, docs/development.md, licence policy):\n{}",
        changed.join("\n")
    );
}
