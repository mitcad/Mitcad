// SPDX-License-Identifier: MIT
//! FieldCraft's quadratic elements and its measures of a finished mesh, on
//! several cores with the same result (mitcad#7201).
//!
//! `quadratic::tet10` puts a node on every edge, on the geometry for an edge
//! of the boundary, and has every element proven valid one after another. On
//! a mesh of 760 000 elements the proofs were most of its time. Here the
//! places on the geometry and the first proofs are found in parallel, the
//! proofs by [`crate::certified`]; an element whose node an earlier one has
//! backed off since is asked again in its turn, so the nodes are the same to
//! the bit.
//!
//! [`tet10`] is `third_party/fieldcraft/crates/mesh/src/tet/quadratic.rs` and
//! [`stats`] `tet::tet_quality_stats` of the vendored FieldCraft (MIT OR
//! Apache-2.0, used under MIT, Copyright (c) 2026 FieldCraft contributors),
//! written again since the files are not changed. When the vendored copy is
//! updated, they are compared; the tests below hold them to the same result.

use fieldcraft_mesh::quality::jacobian::TET_EDGES;
use fieldcraft_mesh::quality::{Metric, Validity, element_quality};
use fieldcraft_mesh::tet::complex::{IdMap, face_toward, sorted2};
use fieldcraft_mesh::tet::geometry::{BoundaryGeometry, Tessellation};
use fieldcraft_mesh::tet::quadratic::Quadratic;
use fieldcraft_mesh::tet::{TaggedFace, TetQuality};
use fieldcraft_mesh::{Error, Result};
use fieldcraft_model::{ElementKind, progress};
use mitcad_vec3::{self as v3, Vec3};

use crate::certified;

/// The parts of the way from its edge's middle to the geometry a node backs
/// off to, one after the other, while an element round it is not valid.
const BACK_OFF: [f64; 3] = [0.5, 0.25, 0.0];

/// The edges one task places, and the elements one proves or measures.
const EDGES: usize = 256;
const ELEMENTS: usize = 1024;

/// The mesh's quality, as FieldCraft's `tet_quality_stats`: the elements
/// measured in parallel and taken together in their order.
pub(crate) fn stats(points: &[Vec3], tets: &[[u32; 4]]) -> Result<TetQuality> {
    let measured = fieldcraft_parallel::map_grained(tets.len(), ELEMENTS, |i| -> Result<_> {
        let mut x = [[0.0; 3]; 4];
        for (x, &v) in x.iter_mut().zip(&tets[i]) {
            *x = *points.get(v as usize).ok_or_else(|| {
                Error::Failed("the elements' quality could not be measured".into())
            })?;
        }
        let quality = element_quality(ElementKind::Tet4, &x)?;
        let of = |metric: Metric| quality.get(metric).unwrap_or(f64::NAN);
        Ok([
            of(Metric::MinDihedral),
            of(Metric::MaxDihedral),
            of(Metric::RadiusRatio),
            of(Metric::ScaledJacobian),
            f64::from(u8::from(quality.validity() == Some(Validity::Valid))),
        ])
    });
    let mut out = TetQuality {
        tets: tets.len(),
        ..TetQuality::default()
    };
    if tets.is_empty() {
        return Ok(out);
    }
    (out.min_dihedral, out.min_radius_ratio) = (180.0, 1.0);
    out.min_scaled_jacobian = 1.0;
    let (mut ratios, mut jacobians) = (0.0, 0.0);
    for each in measured {
        let [least, most, ratio, jacobian, valid] = each?;
        out.min_dihedral = out.min_dihedral.min(least);
        out.max_dihedral = out.max_dihedral.max(most);
        out.min_radius_ratio = out.min_radius_ratio.min(ratio);
        out.min_scaled_jacobian = out.min_scaled_jacobian.min(jacobian);
        ratios += ratio;
        jacobians += jacobian;
        out.slivers += usize::from(!(least >= 10.0 && most <= 170.0));
        out.inadmissible += usize::from(valid == 0.0);
    }
    out.mean_radius_ratio = ratios / tets.len() as f64;
    out.mean_scaled_jacobian = jacobians / tets.len() as f64;
    Ok(out)
}

/// A node on an edge: the edge's middle, the node's place on the geometry and
/// how often it backed off.
#[derive(Clone, Copy)]
struct Mid {
    straight: Vec3,
    curved: Vec3,
    backed: usize,
}

/// The quadratic elements of linear ones, as FieldCraft's `quadratic::tet10`.
pub(crate) fn tet10(
    points: &[Vec3],
    tets: &[[u32; 4]],
    boundary: &[TaggedFace],
    curves: &IdMap<(u32, u32), u32>,
    curve_faces: &[[u32; 2]],
    geometry: &Tessellation,
) -> Result<Quadratic> {
    // The boundary's edges with the first face each lies on.
    let mut edge_face: IdMap<(u32, u32), u32> = IdMap::default();
    for b in boundary {
        let tet = tets
            .get(b.tet as usize)
            .ok_or_else(|| Error::Failed("an element's shape could not be checked".into()))?;
        let f = face_toward(*tet, usize::from(b.opposite));
        for i in 0..3 {
            let edge = sorted2(f[i], f[(i + 1) % 3]);
            edge_face.entry(edge).or_insert(b.face);
        }
    }
    // A number for every edge, in the order the elements have them; its
    // middle by the ends as the first element has them.
    let mut number: IdMap<(u32, u32), u32> = IdMap::default();
    let mut edges: Vec<(u32, u32)> = Vec::new();
    let mut elements: Vec<[u32; 10]> = Vec::with_capacity(tets.len());
    let first = points.len();
    for tet in tets {
        let mut element = [0; 10];
        element[..4].copy_from_slice(tet);
        for (k, &(i, j)) in TET_EDGES.iter().enumerate() {
            let n = *number.entry(sorted2(tet[i], tet[j])).or_insert_with(|| {
                edges.push((tet[i], tet[j]));
                (first + edges.len() - 1) as u32
            });
            element[4 + k] = n;
        }
        elements.push(element);
    }
    drop(number);
    if u32::try_from(first + edges.len()).is_err() {
        return Err(Error::Limit("too many nodes".into()));
    }
    progress::check()?;
    let placed = fieldcraft_parallel::map_grained(edges.len(), EDGES, |i| -> Result<Mid> {
        let (a, b) = edges[i];
        let end = |v: u32| {
            let point = points.get(v as usize).copied();
            point.ok_or_else(|| Error::Failed("an element's shape could not be checked".into()))
        };
        let straight = v3::scale(v3::add(end(a)?, end(b)?), 0.5);
        let edge = sorted2(a, b);
        let on = match curves.get(&edge) {
            Some(&curve) => curve_faces
                .get(curve as usize)
                .and_then(|faces| geometry.project_curve(*faces, straight)),
            None => edge_face
                .get(&edge)
                .and_then(|&face| geometry.project_face(face, straight)),
        };
        Ok(Mid {
            straight,
            curved: on
                .filter(|q| q.iter().all(|x| x.is_finite()))
                .unwrap_or(straight),
            backed: 0,
        })
    });
    let mut mids = placed.into_iter().collect::<Result<Vec<Mid>>>()?;
    let mut nodes = points.to_vec();
    nodes.extend(mids.iter().map(|mid| mid.curved));
    let straightened = back_off(&mut nodes, first, &mut mids, &elements)?;
    Ok(Quadratic {
        points: nodes,
        elements: elements.iter().map(|e| e.to_vec()).collect(),
        straightened,
    })
}

/// Backs the nodes from number `first` on, `mids`, of every element that is
/// not valid off towards their edges' middles ([`BACK_OFF`]) until all are,
/// looking again at the elements round each node that moved; how many nodes
/// backed off.
fn back_off(
    nodes: &mut [Vec3],
    first: usize,
    mids: &mut [Mid],
    elements: &[[u32; 10]],
) -> Result<usize> {
    let valid = |nodes: &[Vec3], e: usize| -> Result<bool> {
        certified::positive(&elements[e].map(|n| nodes[n as usize]))
    };
    let mut straightened = 0;
    let mut check: Vec<usize> = (0..elements.len()).collect();
    // The last sweep each node moved in, from 1.
    let mut moved = vec![0usize; mids.len()];
    for sweep in 1..=BACK_OFF.len() * mids.len() + 1 {
        progress::check()?;
        let found = {
            let nodes = &*nodes;
            fieldcraft_parallel::map_grained(check.len(), ELEMENTS, |i| valid(nodes, check[i]))
        };
        let mut any = false;
        for (&e, found) in check.iter().zip(found) {
            let own = elements[e];
            let since = own[4..].iter().any(|&n| moved[n as usize - first] == sweep);
            let good = if since { valid(nodes, e)? } else { found? };
            if good {
                continue;
            }
            for &n in &own[4..] {
                let mid = &mut mids[n as usize - first];
                let Some(&part) = BACK_OFF.get(mid.backed) else {
                    continue;
                };
                let node = &mut nodes[n as usize];
                if *node == mid.straight {
                    continue;
                }
                *node = v3::add_scaled(mid.straight, v3::sub(mid.curved, mid.straight), part);
                straightened += usize::from(mid.backed == 0);
                mid.backed += 1;
                moved[n as usize - first] = sweep;
                any = true;
            }
        }
        if !any {
            break;
        }
        check = (0..elements.len())
            .filter(|&e| {
                let mut own = elements[e][4..].iter();
                own.any(|&n| moved[n as usize - first] == sweep)
            })
            .collect();
    }
    Ok(straightened)
}

#[cfg(test)]
mod tests {
    use fieldcraft_mesh::tet::geometry::AnalyticSurface;
    use fieldcraft_mesh::tet::{quadratic, tet_quality_stats};

    use super::*;
    use crate::smoothing::tests::Body;

    /// The nodes, the elements and the count of a rod's are FieldCraft's,
    /// whether they reach a cylinder a little wider than the rod or have to
    /// back off from one far wider; and so are the measures.
    #[test]
    fn the_elements_are_fieldcrafts() {
        let body = Body::rod(1.6, None);
        let made = body.mesh.compact().expect("a mesh");
        let boundary: Vec<TaggedFace> = made
            .boundary
            .iter()
            .map(|&(tet, opposite, face)| TaggedFace {
                tet,
                opposite: opposite as u8,
                face,
            })
            .collect();
        let curves: IdMap<(u32, u32), u32> = made
            .curves
            .iter()
            .map(|&((a, b), curve)| (sorted2(a, b), curve))
            .collect();
        let mut backed = Vec::new();
        for radius in [4.01, 4.6] {
            let geometry = body.on_a_cylinder(AnalyticSurface::Cylinder {
                origin: [0.0; 3],
                axis: [0.0, 0.0, 1.0],
                radius,
            });
            let faces = body.ground().curve_faces;
            let (points, tets) = (&made.points, &made.tets);
            let theirs = quadratic::tet10(points, tets, &boundary, &curves, faces, &geometry)
                .expect("quadratic elements");
            let ours =
                tet10(points, tets, &boundary, &curves, faces, &geometry).expect("the elements");
            assert!(ours == theirs, "{radius}");
            backed.push(ours.straightened);
        }
        assert!(backed[1] > backed[0], "{backed:?}");
        let theirs = tet_quality_stats(&made.points, &made.tets).expect("measured");
        assert_eq!(stats(&made.points, &made.tets).expect("measured"), theirs);
    }
}
