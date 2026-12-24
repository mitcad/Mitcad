//! The quadrilateral mesh of a swept cross-section: the scheme of every filled region of the
//! arrangement and its interval constraints, then, on the assigned counts, the nodes of every
//! curve (shared by the regions on either side) and each region's quadrilaterals.

use std::collections::HashMap;

use super::arrangement::{Arrangement, Q};
use super::interval::Intervals;
use super::region::{self, Scheme};
use crate::quad::QuadOptions;
use crate::size::SizeField;
use crate::{Error, Result};

/// A meshed cross-section: its nodes and, per region of the arrangement, its quadrilaterals and
/// the scheme that made them (free for regions not filled).
pub(crate) struct Section {
    pub nodes: Vec<Q>,
    pub quads: Vec<Vec<[u32; 4]>>,
    pub schemes: Vec<Scheme>,
}

/// Relax across artificial cuts in a single-section extrusion. Boundary nodes stay on the
/// section outline. Only nodes inside a straight outline segment may slide along it.
pub(super) fn improve(nodes: &mut [Q], regions: &[Vec<[u32; 4]>]) -> Result<Option<crate::message::Message>> {
    let quads: Vec<_> = regions.iter().flatten().copied().collect();
    let minimum = |nodes: &[Q], quads: &[[u32; 4]]| -> Result<f64> {
        let mut worst = f64::INFINITY;
        for q in quads {
            let p = q.map(|i| nodes[i as usize]);
            let quality = crate::quality::planar_quad_quality(&p)?;
            if quality.validity() != Some(crate::quality::Validity::Valid) {
                return Ok(-1.0);
            }
            worst = worst.min(quality.get(crate::quality::Metric::ScaledJacobian).unwrap_or(-1.0));
        }
        Ok(worst)
    };
    let before = minimum(nodes, &quads)?;
    let floor = super::optimize::QUALITY_FLOOR;
    if before <= 0.0 || before >= floor {
        return Ok(None);
    }
    if nodes.len() > crate::relax::MAX_NODES {
        return Ok(Some(crate::message![format!("cross-section quality optimisation skipped at the {}-node limit", crate::relax::MAX_NODES)]));
    }
    let mut uses = HashMap::new();
    for q in &quads {
        for i in 0..4 {
            let (a, b) = (q[i], q[(i + 1) % 4]);
            *uses.entry((a.min(b), a.max(b))).or_insert(0) += 1;
        }
    }
    let mut rim = vec![Vec::new(); nodes.len()];
    for ((a, b), count) in uses {
        if count == 1 {
            rim[a as usize].push(b as usize);
            rim[b as usize].push(a as usize);
        }
    }
    let straight: Vec<bool> = rim
        .iter_mut()
        .enumerate()
        .map(|(i, adjacent)| {
            adjacent.sort_unstable();
            let &[a, b] = adjacent.as_slice() else { return Ok(false) };
            Ok(crate::predicates::orient2d_finite(nodes[a], nodes[i], nodes[b])? == crate::predicates::Sign::Zero)
        })
        .collect::<Result<_>>()?;
    let project = |current: &[Q], i: usize, trial: Q| match rim.get(i)?.as_slice() {
        [] => Some(trial),
        &[a, b] if straight[i] => {
            // Keep this node between its two neighbours on the same line.
            let (a, b) = (current[a], current[b]);
            let d = [b[0] - a[0], b[1] - a[1]];
            let t = ((trial[0] - a[0]) * d[0] + (trial[1] - a[1]) * d[1]) / (d[0] * d[0] + d[1] * d[1]);
            (0.0 < t && t < 1.0).then(|| [a[0] + t * d[0], a[1] + t * d[1]])
        }
        _ => None,
    };
    let mut candidate = nodes.to_vec();
    let limits = crate::quad::smooth::Limits { floor, project: &project };
    let (_, converged) = crate::quad::smooth::smooth_to(&mut candidate, &quads, 0, super::optimize::SWEEPS, &limits)?;
    let mut status = if converged {
        crate::message!["cross-section quality optimisation converged"]
    } else {
        crate::message!["cross-section quality optimisation reached its sweep limit"]
    };
    if minimum(&candidate, &quads)? > before + crate::relax::ROUND_OFF {
        nodes.copy_from_slice(&candidate);
    } else {
        status = status.then(crate::message![" and kept the original section"]);
    }
    Ok(Some(status))
}

/// The scheme of each filled region (`used`), its constraints added to `ia` (one variable per
/// curve of the arrangement, by curve index).
pub(crate) fn schemes(arr: &Arrangement, used: &[bool], ia: &mut Intervals) -> Vec<Scheme> {
    let oriented = |c: usize, fwd: bool| -> Vec<Q> {
        let mut v: Vec<Q> =
            arr.curves.get(c).map(|x| x.points.iter().map(|&p| arr.points.get(p).copied().unwrap_or([0.0; 2])).collect()).unwrap_or_default();
        if !fwd {
            v.reverse();
        }
        v
    };
    let mut schemes: Vec<Scheme> = vec![Scheme::Free; arr.regions.len()];
    for (r, region) in arr.regions.iter().enumerate() {
        if !used.get(r).copied().unwrap_or(false) {
            continue;
        }
        let polylines: Vec<Vec<Vec<Q>>> = region.loops.iter().map(|lp| lp.iter().map(|&(c, f)| oriented(c, f)).collect()).collect();
        let scheme = region::classify(&polylines);
        let vars: Vec<Vec<usize>> = region.loops.iter().map(|lp| lp.iter().map(|x| x.0).collect()).collect();
        region::constrain(ia, &vars, scheme);
        if let Some(slot) = schemes.get_mut(r) {
            *slot = scheme;
        }
    }
    schemes
}

/// Mesh the filled regions on the curve counts `counts`: `place(c, n)` gives the `n + 1` points
/// of curve `c` (its interior ones are used; its ends are the arrangement's points, shared).
/// The schemes come from [`schemes`]; a structured one whose grid would fold is meshed free.
pub(crate) fn mesh(
    arr: &Arrangement,
    used: &[bool],
    mut schemes: Vec<Scheme>,
    counts: &[usize],
    place: &dyn Fn(usize, usize) -> Result<Vec<Q>>,
    field: &dyn SizeField,
    opts: &QuadOptions,
) -> Result<Section> {
    // Nodes: curve ends, then curve interiors.
    let mut nodes: Vec<Q> = Vec::new();
    let mut point_node: HashMap<usize, u32> = HashMap::new();
    let mut curve_nodes: Vec<Vec<u32>> = Vec::with_capacity(arr.curves.len());
    for (c, curve) in arr.curves.iter().enumerate() {
        let n = counts.get(c).copied().unwrap_or(1);
        let pts = place(c, n)?;
        let mut ids = Vec::with_capacity(pts.len());
        let last = pts.len().saturating_sub(1);
        for (k, p) in pts.iter().enumerate() {
            let end = if k == 0 {
                curve.points.first()
            } else if k == last {
                curve.points.last()
            } else {
                None
            };
            let id = match end {
                Some(&pid) => *point_node.entry(pid).or_insert_with(|| {
                    nodes.push(arr.points.get(pid).copied().unwrap_or([0.0; 2]));
                    nodes.len() as u32 - 1
                }),
                None => {
                    nodes.push(*p);
                    nodes.len() as u32 - 1
                }
            };
            ids.push(id);
        }
        curve_nodes.push(ids);
    }
    let mut region_quads: Vec<Vec<[u32; 4]>> = vec![Vec::new(); arr.regions.len()];
    for (r, region) in arr.regions.iter().enumerate() {
        if !used.get(r).copied().unwrap_or(false) {
            continue;
        }
        let mut loops_ids: Vec<Vec<u32>> = Vec::with_capacity(region.loops.len());
        let mut starts: Vec<Vec<usize>> = Vec::new();
        for lp in &region.loops {
            let mut ids = Vec::new();
            let mut st = Vec::new();
            for &(c, fwd) in lp {
                st.push(ids.len());
                let mut seq: Vec<u32> = curve_nodes.get(c).cloned().unwrap_or_default();
                if !fwd {
                    seq.reverse();
                }
                seq.pop();
                ids.extend(seq);
            }
            loops_ids.push(ids);
            starts.push(st);
        }
        let at = |i: u32| nodes.get(i as usize).copied().unwrap_or([0.0; 2]);
        let loops: Vec<Vec<Q>> = loops_ids.iter().map(|l| l.iter().map(|&i| at(i)).collect()).collect();
        let scheme = schemes.get(r).copied().unwrap_or(Scheme::Free);
        let (mesh, used_scheme) = region::mesh(&loops, &starts, scheme, field, opts).map_err(|e| region_error(r, e))?;
        if let Some(slot) = schemes.get_mut(r) {
            *slot = used_scheme;
        }
        let mut local: Vec<u32> = loops_ids.concat();
        for p in mesh.nodes.iter().skip(mesh.boundary_nodes) {
            nodes.push(*p);
            local.push(nodes.len() as u32 - 1);
        }
        let quads = region_quads.get_mut(r).ok_or_else(|| Error::Failed("region index".into()))?;
        for q in &mesh.quads {
            quads.push(q.map(|i| local.get(i as usize).copied().unwrap_or(0)));
        }
    }
    Ok(Section { nodes, quads: region_quads, schemes })
}

fn region_error(r: usize, e: Error) -> Error {
    match e {
        Error::Limit(m) => Error::Limit(m),
        other => Error::Failed(format!("cross-section region {r}: {other}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn min_quality(nodes: &[Q], regions: &[Vec<[u32; 4]>]) -> f64 {
        regions
            .iter()
            .flatten()
            .map(|q| {
                let quality = crate::quality::planar_quad_quality(&q.map(|i| nodes[i as usize])).unwrap();
                assert_eq!(quality.validity(), Some(crate::quality::Validity::Valid));
                quality.get(crate::quality::Metric::ScaledJacobian).unwrap()
            })
            .fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn section_with_an_internal_cut_improves_and_preserves_the_outline() {
        // Two blocks meet along the skewed cut through nodes 1, 4 and 7.
        let original = vec![[0.0, 0.0], [0.15, 0.0], [2.0, 0.0], [0.0, 0.2], [0.75, 0.2], [2.0, 0.2], [0.0, 0.4], [0.15, 0.4], [2.0, 0.4]];
        let regions = vec![vec![[0, 1, 4, 3], [3, 4, 7, 6]], vec![[1, 2, 5, 4], [4, 5, 8, 7]]];
        let before = min_quality(&original, &regions);
        let mut after = original.clone();
        assert!(improve(&mut after, &regions).unwrap().is_some());
        assert!(min_quality(&after, &regions) > before);
        for i in [0, 2, 6, 8] {
            assert_eq!(after[i], original[i], "corner {i} moved");
        }
        for (i, axis, value) in [(1, 1, 0.0), (7, 1, 0.4), (3, 0, 0.0), (5, 0, 2.0)] {
            assert_eq!(after[i][axis], value, "rim node {i} left its segment");
            assert!((0.0..=[0.4, 2.0][axis]).contains(&after[i][1 - axis]));
        }
        assert_ne!(after[4], original[4], "internal cut did not move");
        assert_ne!(after[1], original[1], "the cut endpoint did not slide");
    }

    #[test]
    fn an_immovable_poor_section_keeps_its_original_nodes() {
        let mut nodes = vec![[0.0, 0.0], [2.0, 0.0], [3.0, 0.2], [1.0, 0.2]];
        let original = nodes.clone();
        let regions = vec![vec![[0, 1, 2, 3]]];
        assert!(min_quality(&nodes, &regions) < super::super::optimize::QUALITY_FLOOR);
        let status = improve(&mut nodes, &regions).unwrap().unwrap();
        assert_eq!(nodes, original);
        assert!(status.to_string().contains("kept the original section"), "{status}");
    }
}
