// SPDX-License-Identifier: MIT
//! The mesh of a machine's table made from a part file (FX2, docs/cam.md
//! "The machine's table"): packed into the machine and read again.

use super::engine::table::{MAX_PART_TRIANGLES, PackedMesh, Table, TableKind};

/// What is said of a mesh that is not one.
const UNREADABLE: &str = "The table's shape cannot be read: choose its file again.";

/// The mesh as the machine keeps it.
#[allow(clippy::cast_possible_truncation)]
#[doc(hidden)]
pub fn pack(vertices: &[[f64; 3]], triangles: &[[u32; 3]]) -> PackedMesh {
    let v: Vec<u8> = vertices
        .iter()
        .flatten()
        .flat_map(|c| (*c as f32).to_le_bytes())
        .collect();
    let t: Vec<u8> = triangles
        .iter()
        .flatten()
        .flat_map(|i| i.to_le_bytes())
        .collect();
    PackedMesh {
        vertices: crate::base64::encode(&v),
        triangles: crate::base64::encode(&t),
    }
}

/// The mesh's vertices (x, y, z one after another) and its triangles'
/// corners, checked.
#[doc(hidden)]
pub fn unpack(mesh: &PackedMesh) -> Result<(Vec<f32>, Vec<u32>), String> {
    let words = |text: &str| -> Result<Vec<[u8; 4]>, String> {
        let bytes = crate::base64::decode(text).map_err(|_| UNREADABLE.to_owned())?;
        if bytes.len() % 12 != 0 {
            return Err(UNREADABLE.to_owned());
        }
        Ok(bytes.as_chunks::<4>().0.to_vec())
    };
    let vertices: Vec<f32> = words(&mesh.vertices)?
        .into_iter()
        .map(f32::from_le_bytes)
        .collect();
    let triangles: Vec<u32> = words(&mesh.triangles)?
        .into_iter()
        .map(u32::from_le_bytes)
        .collect();
    let count = vertices.len() / 3;
    if triangles.is_empty()
        || triangles.len() / 3 > MAX_PART_TRIANGLES
        || triangles.iter().any(|&i| i as usize >= count)
        || vertices.iter().any(|v| !v.is_finite())
    {
        return Err(UNREADABLE.to_owned());
    }
    Ok((vertices, triangles))
}

/// Refuses a part's table whose mesh cannot be read.
pub(crate) fn check(table: &Table) -> Result<(), String> {
    match &table.kind {
        TableKind::Part { mesh, .. } => unpack(mesh).map(|_| ()),
        _ => Ok(()),
    }
}
