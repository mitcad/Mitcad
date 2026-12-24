//! Quality optimisation of certified structured hexahedra. When the minimum is below the quality
//! floor, the worst elements' corners use the quality-guarded Laplacian and local max–min
//! steps of [`crate::relax`] (Freitag and Ollivier-Gooch 1997; Knupp 2000). The same local
//! checks cover the curved map of hex20 elements and their shared midside nodes.

use std::collections::BTreeMap;

use fieldcraft_model::{ElementKind, Model};

use super::{Cells, Ctx, Skin, project_to_face, project_to_faces};
use crate::message::Message;
use crate::relax::{self, Constraints, Freedom};
use crate::vec3::{P, add, dot, norm, scale, sub};
use crate::{Result, message};

/// Lower end of the acceptable hexahedral scaled-Jacobian range (Stimpson et al.,
/// SAND2007-1751, §7.11).
pub(super) const QUALITY_FLOOR: f64 = 0.5;
/// Limit the number of sweeps of the initial poor elements' vertices.
pub(super) const SWEEPS: usize = 4;

pub(super) fn improve(
    cells: &Cells,
    nodes: &[P],
    connectivity: &[u32],
    kind: ElementKind,
    skin: &[Skin],
    scores: &[f64],
) -> Result<(Option<Vec<P>>, Option<Message>)> {
    let worst = scores.iter().copied().fold(f64::INFINITY, f64::min);
    if worst >= QUALITY_FLOOR {
        return Ok((None, None));
    }
    if nodes.len() > relax::MAX_NODES {
        return Ok((None, Some(message![format!("quality optimisation skipped at the {}-node limit", relax::MAX_NODES)])));
    }

    // Raising the global minimum requires improving every element at that minimum.
    // Move their corners and retain all incident elements when checking each move.
    let cutoff = worst + relax::ROUND_OFF;
    let elements = connectivity.chunks_exact(kind.node_count());
    let geometry = Geometry::new(cells, nodes, kind, elements.clone(), skin);
    let weights: BTreeMap<u32, f64> = elements
        .clone()
        .zip(scores)
        .filter(|(_, score)| **score <= cutoff)
        .flat_map(|(ids, _)| ids.iter().take(kind.corner_count()).map(|&i| i + 1))
        .filter(|&label| geometry.freedom(label) != Some(Freedom::Fixed))
        .map(|label| (label, 1.0))
        .collect();
    if weights.is_empty() {
        return Ok((None, Some(message!["quality optimisation held constrained nodes"])));
    }

    let mut model = Model::default();
    for (e, ids) in elements.enumerate().filter(|(_, ids)| ids.iter().take(kind.corner_count()).any(|&i| weights.contains_key(&(i + 1)))) {
        let labels: Vec<_> = ids.iter().map(|&i| i + 1).collect();
        for (&i, &label) in ids.iter().zip(&labels) {
            if model.node(label).is_none() {
                model.set_node(label, nodes[i as usize])?;
            }
        }
        model.set_element(e as u32 + 1, kind, labels)?;
    }
    let result = relax::relax(&model, &weights, SWEEPS, &geometry)?;
    let status = if result.iterations == SWEEPS {
        message![format!("quality optimisation reached its {SWEEPS}-sweep limit")]
    } else {
        message![format!("quality optimisation stopped after {} sweeps", result.iterations)]
    };
    if result.positions.is_empty() {
        return Ok((None, Some(status)));
    }
    let mut candidate = nodes.to_vec();
    for (&n, &p) in &result.positions {
        if let Some(current) = candidate.get_mut(n as usize - 1) {
            *current = p;
        }
    }
    Ok((Some(candidate), Some(status)))
}

#[derive(Clone, Copy)]
enum Support {
    Interior,
    Face(usize),
    Edge(usize, usize),
    Fixed,
}

impl Support {
    fn on(self, face: usize) -> Self {
        match self {
            Self::Interior => Self::Face(face),
            Self::Face(a) if a != face => Self::Edge(a, face),
            Self::Edge(a, b) if a != face && b != face => Self::Fixed,
            _ => self,
        }
    }
}

struct Geometry<'c, 'a> {
    ctx: Option<&'c Ctx<'a>>,
    freedom: Vec<Freedom>,
    curves: Vec<Vec<P>>,
}

impl<'c, 'a> Geometry<'c, 'a> {
    fn new(cells: &Cells<'c, 'a>, nodes: &[P], kind: ElementKind, elements: std::slice::ChunksExact<'_, u32>, skin: &[Skin]) -> Self {
        let ctx = cells.ctxs.first().filter(|c| cells.ctxs.len() == 1 && c.opts.seeds.is_empty());
        let mut support = vec![Support::Interior; nodes.len()];
        if cells.ctxs.len() > 1 {
            // Hold common cell-interface nodes, including midside nodes, on their cut.
            let mut owners = vec![None; nodes.len()];
            for (e, ids) in elements.clone().enumerate() {
                let owner = cells.cell(e);
                for &i in ids {
                    if let Some(first) = owners.get_mut(i as usize)
                        && *first.get_or_insert(owner) != owner
                    {
                        support[i as usize] = Support::Fixed;
                    }
                }
            }
        }
        for b in skin {
            let Some(ids) = elements.clone().nth(b.element as usize) else { continue };
            let Some(face) = kind.faces().get(b.face as usize - 1) else { continue };
            for &i in *face {
                if let Some(s) = ids.get(i).and_then(|&n| support.get_mut(n as usize)) {
                    *s = s.on(b.brep);
                }
            }
        }
        let curves: Vec<_> = ctx.into_iter().flat_map(|c| (0..c.brep.edges.len()).map(|i| c.brep.edge_points(i, true))).collect();
        let freedom = support
            .into_iter()
            .zip(nodes)
            .map(|(s, &p)| match (s, ctx) {
                (Support::Interior, _) => Freedom::Free,
                (Support::Face(f), Some(c)) if on_face(c, f, p) => Freedom::Face(f as u32),
                (Support::Edge(a, b), Some(c)) => {
                    let edge = c.brep.faces.get(a).into_iter().flat_map(|f| f.loops.iter().flatten()).find(|&&(i, _)| {
                        c.brep.edges[i].other(a) == b
                            && on_curve(&curves[i], p, c.tol).is_some_and(|q| norm(sub(p, q)) <= c.tol + c.opts.chordal_tolerance)
                    });
                    edge.map_or(Freedom::Fixed, |&(i, _)| Freedom::Curve(i as u32))
                }
                _ => Freedom::Fixed,
            })
            .collect();
        Self { ctx, freedom, curves }
    }
}

/// Within the part of the surface covered by this face, to the original chordal tolerance.
fn on_face(ctx: &Ctx, face: usize, p: P) -> bool {
    let Some(f) = ctx.brep.faces.get(face) else { return false };
    let tol = ctx.tol + if f.plane.is_some() { 0.0 } else { ctx.opts.chordal_tolerance };
    ctx.tree.closest_within(p, tol, &|t| ctx.brep.tag(t) == Some(f.id)).is_some()
}

/// Project along the original edge's tessellation. Endpoints of open edges are geometry vertices.
fn on_curve(points: &[P], p: P, tol: f64) -> Option<P> {
    let q = points
        .windows(2)
        .filter_map(|w| {
            let a = w[0];
            let d = sub(w[1], a);
            let length2 = dot(d, d);
            (length2 > 0.0).then(|| add(a, scale(d, (dot(sub(p, a), d) / length2).clamp(0.0, 1.0))))
        })
        .min_by(|a, b| norm(sub(p, *a)).total_cmp(&norm(sub(p, *b))))?;
    let (first, last) = (*points.first()?, *points.last()?);
    (first == last || (norm(sub(q, first)) > tol && norm(sub(q, last)) > tol)).then_some(q)
}

impl Constraints for Geometry<'_, '_> {
    fn freedom(&self, node: u32) -> Option<Freedom> {
        self.freedom.get(node.checked_sub(1)? as usize).copied()
    }

    fn slide_face(&self, face: u32, p: P, d: P) -> Option<P> {
        let ctx = self.ctx?;
        let f = face as usize;
        let q = project_to_face(ctx, f, add(p, d))?;
        on_face(ctx, f, q).then_some(q)
    }

    fn slide_curve(&self, curve: u32, p: P, d: P) -> Option<P> {
        let ctx = self.ctx?;
        let faces = &ctx.brep.edges.get(curve as usize)?.faces;
        let q = on_curve(self.curves.get(curve as usize)?, add(p, d), ctx.tol)?;
        let q = project_to_faces(ctx, faces, q);
        faces.iter().all(|&f| on_face(ctx, f, q)).then_some(q)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hex::{Brep, HexOptions, TriangleTree};
    use crate::size::UniformSize;

    #[test]
    fn curve_sliding_stays_on_the_tagged_edge_and_respects_endpoints() {
        let surface = crate::hex::tests::prism(&[[0.0, 0.0], [2.0, 0.0], [2.0, 1.0], [0.0, 1.0]], 0.0, 1.0);
        let brep = Brep::new(&surface, &[]).unwrap();
        let tree = TriangleTree::new(&surface).unwrap();
        let opts = HexOptions::default();
        let field = UniformSize(1.0);
        let ctx = Ctx::new(&brep, &tree, &field, &opts).unwrap();
        let mesh = crate::hex::hex_mesh(&surface, &[], &field, &opts).unwrap();
        let skin: Vec<_> = mesh
            .boundary
            .iter()
            .map(|face| Skin {
                element: face.element,
                face: face.face,
                cell: 0,
                brep: brep.faces.iter().position(|surface| surface.id == face.brep_face).unwrap(),
            })
            .collect();
        let cells = Cells::one(&ctx);
        let geometry = Geometry::new(&cells, &mesh.nodes, mesh.kind, mesh.connectivity.chunks_exact(mesh.kind.node_count()), &skin);
        let node = mesh.nodes.iter().position(|&p| p == [1.0, 0.0, 0.0]).unwrap();
        let Some(Freedom::Curve(edge)) = geometry.freedom(node as u32 + 1) else {
            panic!("the node in the middle of a tagged edge must be able to slide");
        };
        let moved = geometry.slide_curve(edge, mesh.nodes[node], [0.25, 0.3, 0.4]).unwrap();
        assert!((moved[0] - 1.25).abs() < 1e-12);
        assert!(moved[1].abs() < 1e-12 && moved[2].abs() < 1e-12);
        assert!(geometry.slide_curve(edge, mesh.nodes[node], [-2.0, 0.0, 0.0]).is_none());
    }
}
