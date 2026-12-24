//! A quad mesh of one face of a tessellated body: its boundary loops split into curves where the
//! neighbouring face changes or the boundary turns sharply ([`crate::planar::face_curves`], the
//! same rule as the planar 2D mesher), each curve divided by the size with an even total per loop
//! ([`crate::size::loop_divisions`]), and the face meshed in one flattening: mapped when it has
//! one loop of four curves (opposite curves divided alike) and the grid does not fold, free
//! otherwise. Element edges on a curve report the neighbouring face, as
//! [`crate::planar::mesh_region`] does.

use super::{CurvedFace, CurvedQuadMesh, Flat};
use crate::planar::face_curves;
use crate::quad::QuadOptions;
use crate::size::{MAX_DIVISIONS, UniformSize, divide_polyline, ideal_divisions, loop_divisions};
use crate::tet::geometry::AnalyticSurface;
use crate::{Error, Result};

/// A quad mesh of one face.
#[derive(Debug, Clone, PartialEq)]
pub struct FaceQuadMesh {
    pub mesh: CurvedQuadMesh,
    /// Element edges on a boundary curve that borders another face: (element index, edge
    /// number from 1, the neighbouring face).
    pub edges: Vec<(usize, u8, u32)>,
    /// Why a four-sided face was meshed free instead of mapped (its mapped grid folded); `None`
    /// when the mapped scheme was used or did not apply.
    pub mapped_fallback: Option<String>,
}

/// One face of a tessellated body: `tri_face` gives each triangle's face; points of
/// neighbouring faces within `tolerance` are the same point; `surface` is the face's exact
/// surface, if it has one.
#[derive(Debug, Clone, Copy)]
pub struct BodyFace<'a> {
    pub positions: &'a [[f64; 3]],
    pub triangles: &'a [[u32; 3]],
    pub tri_face: &'a [u32],
    pub face: u32,
    pub surface: Option<AnalyticSurface>,
    pub tolerance: f64,
}

/// Quad mesh of one face of a tessellated body, of about `size`.
pub fn face_quad_mesh(body: &BodyFace, size: f64, opts: &QuadOptions) -> Result<FaceQuadMesh> {
    if !(size > 0.0 && size.is_finite()) {
        return Err(Error::invalid(crate::message!["the element size must be a positive number, got ", crate::message::length(size)]));
    }
    let f = face_curves(body.positions, body.triangles, body.tri_face, body.face, body.tolerance)?;

    // The face's own points, renumbered in first-use order.
    let mut local = vec![u32::MAX; f.points.len()];
    let mut points = Vec::new();
    let mut tris = Vec::with_capacity(f.triangles.len());
    for t in &f.triangles {
        let mut out = [0u32; 3];
        for (k, &v) in t.iter().enumerate() {
            let slot = local.get_mut(v as usize).ok_or_else(|| Error::Failed("welded point".into()))?;
            if *slot == u32::MAX {
                points.push(f.points.get(v as usize).copied().ok_or_else(|| Error::Failed("welded point".into()))?);
                *slot = points.len() as u32 - 1;
            }
            out[k] = *slot;
        }
        tris.push(out);
    }

    // Boundary nodes, loop by loop, with each segment's neighbouring face.
    let field = UniformSize(size);
    let mut loops: Vec<Vec<[f64; 3]>> = Vec::with_capacity(f.loops.len());
    let mut segment_face: Vec<Vec<Option<u32>>> = Vec::with_capacity(f.loops.len());
    let mut corners: Option<[usize; 4]> = None;
    for curves in &f.loops {
        // Each curve's polyline runs on to the next curve's start.
        let polylines: Vec<Vec<[f64; 3]>> = curves
            .iter()
            .enumerate()
            .map(|(i, c)| {
                let next = curves.get((i + 1) % curves.len()).and_then(|n| n.points.first());
                c.points.iter().chain(next).copied().collect()
            })
            .collect();
        let ideal: Vec<f64> = polylines.iter().map(|p| ideal_divisions(&field, p)).collect::<Result<_>>()?;
        if let Some(x) = ideal.iter().find(|&&x| x > MAX_DIVISIONS as f64) {
            return Err(Error::Limit(format!("{x:.0} divisions of one boundary curve exceed the limit of {MAX_DIVISIONS}")));
        }
        let mut counts = if f.loops.len() == 1 && curves.len() == 4 {
            // Four-sided: opposite curves alike (the rounded mean), which also makes it even.
            let c = |k: usize| (0.5 * (ideal[k] + ideal[k + 2])).round().max(1.0) as usize;
            let (a, b) = (c(0), c(1));
            corners = Some([0, a, a + b, 2 * a + b]);
            vec![a, b, a, b]
        } else {
            loop_divisions(&ideal)?.into_iter().map(|n| n.max(1)).collect()
        };
        // At least 4 points on a lone loop, 6 with holes, kept even.
        let least = if f.loops.len() > 1 { 6 } else { 4 };
        while counts.iter().sum::<usize>() < least || !counts.iter().sum::<usize>().is_multiple_of(2) {
            let k = (0..counts.len()).max_by(|&a, &b| counts[a].cmp(&counts[b]).then(b.cmp(&a))).unwrap_or(0);
            if let Some(c) = counts.get_mut(k) {
                *c += 1;
            }
            corners = None;
        }
        let mut pts = Vec::new();
        let mut faces = Vec::new();
        for ((curve, poly), &n) in curves.iter().zip(&polylines).zip(&counts) {
            let fine = divide_polyline(&field, poly, n)?;
            for k in 0..n {
                let q = *fine.get(k).ok_or_else(|| Error::Failed("curve division".into()))?;
                // Onto the exact surface (the division lies on the tessellation's chords).
                pts.push(super::project_exact(body.surface, q)?);
                faces.push(curve.id);
            }
        }
        loops.push(pts);
        segment_face.push(faces);
    }

    let face = CurvedFace { points: &points, triangles: &tris, surface: body.surface };
    let flat = Flat::new(&face)?;
    // Only a grid that folds is answered with the free scheme; any other refusal propagates.
    let (mesh, mapped_fallback) = match (corners, loops.first()) {
        (Some(c), Some(only)) => match flat.mapped(only, c, opts)? {
            Ok(m) => (m.mesh, None),
            Err(fold) => (flat.free(&loops, &field, opts)?, Some(fold.into_error().to_string())),
        },
        _ => (flat.free(&loops, &field, opts)?, None),
    };

    // Boundary node ids run loop by loop from 0; segment k of a loop joins its nodes k and k + 1.
    let segment = |a: u32, b: u32| -> Option<u32> {
        let mut offset = 0u32;
        for (l, faces) in loops.iter().zip(&segment_face) {
            let n = l.len() as u32;
            if (offset..offset + n).contains(&a) && (offset..offset + n).contains(&b) {
                let (i, j) = (a - offset, b - offset);
                let k = if (i + 1) % n == j {
                    i
                } else if (j + 1) % n == i {
                    j
                } else {
                    return None;
                };
                return faces.get(k as usize).copied().flatten();
            }
            offset += n;
        }
        None
    };
    let mut edges = Vec::new();
    for (e, q) in mesh.quads.iter().enumerate() {
        for i in 0..4 {
            if let Some(f) = segment(q[i], q[(i + 1) % 4]) {
                edges.push((e, i as u8 + 1, f));
            }
        }
    }
    Ok(FaceQuadMesh { mesh, edges, mapped_fallback })
}
