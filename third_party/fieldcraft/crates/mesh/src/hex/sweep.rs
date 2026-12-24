//! One-to-one sweeping from a source face to a target face through rings of linking faces:
//! planar to planar, or, when no planar source fits, from a curved face with an exact surface to
//! a target of any shape.
//!
//! **Recognition** (Blacker, *The Cooper tool*, Proc. 5th International Meshing Roundtable,
//! 1996). Starting from the source's loops, each loop edge leads to the linking face across it.
//! A linking face has one loop made of a *bottom* chain (the edges it shares with the previous
//! ring), one *side* edge, a *top* chain and another side edge; its top chains form the next ring.
//! Rings are followed until every top edge of a loop borders one planar face, the target. Every
//! face but the source and the target must be used exactly once.
//!
//! **Intervals** ([`super::interval`]): on each linking face the bottom and top chains have equal
//! sums and the two sides are equal; the source is mapped when it is a four-cornered single loop,
//! otherwise its loops are even for the free all-quad mesher. Every ring has the same number of
//! layers per stage.
//!
//! **Placement.** Edge nodes lie on both faces of their edge; each linking face gets the
//! transfinite grid of its four sides (Gordon and Hall 1973) projected onto its surface. The
//! interior nodes of each layer follow from the source mesh by the least-squares affine map that
//! carries the source boundary ring onto the layer's ring (Roca and Sarrate, *An automatic and
//! general least-squares projection procedure for sweep meshing*, Engineering with Computers
//! 26(4):391–406, 2010), plus the map's residuals at the ring interpolated by inverse-distance
//! weights (the boundary-residual correction of Knupp, *Next-generation sweep tool: a method for
//! generating all-hex meshes on two-and-one-half dimensional geometries*, Proc. 7th International
//! Meshing Roundtable, 1998). The last layer is projected onto the target face.
//!
//! **Curved sources.** The source is meshed in its least squares conformal flattening
//! ([`crate::quad::curved`]) by the same schemes, and its nodes are lifted onto it. No affine map
//! of the plane carries the source ring onto a layer, so each interior node runs on a straight
//! path to its image on the target (moved by the ring's weighted displacement and projected), at
//! the ring's weighted arc-length fraction, plus the ring's weighted departure from its own
//! straight paths ([`Paths`]).

use std::collections::{BTreeMap, BTreeSet};

use super::brep::Brep;
use super::geom::{add, scale};
use super::interval::Intervals;
use super::layered::Frame;
use super::region;
use super::{Ctx, Raw, project_to_face, project_to_faces};
use crate::quad::curved::{Chart, CurvedFace};
use crate::quad::transfinite_grid;
use crate::size::SizeField;
use crate::vec3::{P, dist, dot, lerp, sub};
use crate::{Error, Result};

/// Unit normals this close to parallel are one direction.
const SAME_DIRECTION: f64 = 1e-9; // unit-factors: a component of a unit vector
/// A face's metric is degenerate below this, relative to its diagonal's product.
const MIN_DET: f64 = 1e-12; // unit-factors: relative to the diagonal's product

/// The most source faces tried.
const MAX_SOURCES: usize = 8;
/// The most interior-node × ring-node × layer products the residual correction may spend.
const MAX_CORRECTION_WORK: u64 = 2_000_000_000;

/// A linking face of one stage: its bottom chain, sides and top chain (oriented edges as the face
/// traverses them).
#[derive(Debug, Clone)]
struct Link {
    face: usize,
    bottom: Vec<(usize, bool)>,
    right: (usize, bool),
    top: Vec<(usize, bool)>,
    left: (usize, bool),
}

/// The sweep's topology: per source loop, its stages, each a ring of linking faces in loop order.
struct Topology {
    source: usize,
    target: usize,
    rings: Vec<Vec<Vec<Link>>>,
}

/// Sweep the body, with the source's curves `2^refine` times finer than the size asks.
pub(crate) fn mesh(ctx: &Ctx, refine: u32) -> Result<Raw> {
    let brep = ctx.brep;
    // Planar sources first, largest first; then curved faces with an exact surface,
    // which sweep along their normals to a target of any shape.
    let area = |f: usize| brep.faces.get(f).map_or(0.0, |x| x.area);
    let by_area = |mut v: Vec<usize>| {
        v.sort_by(|&a, &b| area(b).total_cmp(&area(a)).then(a.cmp(&b)));
        v.truncate(MAX_SOURCES);
        v
    };
    let planar = by_area((0..brep.faces.len()).filter(|&f| brep.faces.get(f).is_some_and(|x| x.plane.is_some())).collect());
    let curved = by_area((0..brep.faces.len()).filter(|&f| brep.faces.get(f).is_some_and(|x| x.plane.is_none() && x.surface.is_some())).collect());
    if planar.is_empty() && curved.is_empty() {
        return Err(Error::Unsupported("no planar face or face with an exact surface to sweep from".into()));
    }
    let mut reasons = Vec::new();
    for &s in planar.iter().chain(&curved) {
        match topology(brep, s) {
            Ok(topo) => return build(ctx, &topo, refine),
            Err(e) => reasons.push(format!("from face {}: {e}", brep.face_tag(s))),
        }
    }
    Err(Error::Unsupported(reasons.into_iter().take(2).collect::<Vec<_>>().join("; ")))
}

/// Follow the rings of linking faces from source face `s`.
fn topology(brep: &Brep, s: usize) -> std::result::Result<Topology, String> {
    let source = brep.faces.get(s).ok_or("no such face")?;
    let mut used: BTreeSet<usize> = BTreeSet::from([s]);
    let mut rings = Vec::new();
    let mut target: Option<usize> = None;
    for front0 in &source.loops {
        // Front edges as the face below them traverses them, with that face.
        let mut front: Vec<(usize, bool, usize)> = front0.iter().map(|&(e, f)| (e, f, s)).collect();
        let mut stages: Vec<Vec<Link>> = Vec::new();
        loop {
            if stages.len() > brep.faces.len() {
                return Err("the rings do not end".into());
            }
            let across: Vec<usize> = front.iter().map(|&(e, _, below)| brep.edges.get(e).map_or(usize::MAX, |x| x.other(below))).collect();
            let first = across.first().copied().ok_or("an empty loop")?;
            // The target: one face closing the front, planar for a planar source, any for a
            // curved one.
            let closes = brep.faces.get(first).is_some_and(|x| x.plane.is_some() || source.plane.is_none());
            if across.iter().all(|&f| f == first) && closes && is_loop_of(brep, first, &front) {
                match target {
                    None => target = Some(first),
                    Some(t) if t == first => {}
                    // Loops ending on different caps parallel to the source: the body ends at
                    // more than one level, which is the reason to give (#444).
                    Some(_) => return Err(cap(brep, s, first).unwrap_or_else(|| "the loops end on different faces (not one-to-one)".into())),
                }
                break;
            }
            // Rotate the front to start where the face across changes, then take runs.
            let n = front.len();
            let start = (0..n).find(|&k| across.get((k + n - 1) % n) != across.get(k)).unwrap_or(0);
            let mut ring: Vec<Link> = Vec::new();
            let mut k = 0;
            while k < n {
                let f = across.get((start + k) % n).copied().ok_or("front index")?;
                if used.contains(&f) || ring.iter().any(|l| l.face == f) {
                    return Err(format!("face {} is reached twice (not a one-to-one sweep)", brep.face_tag(f)));
                }
                let mut run = Vec::new();
                while k < n && across.get((start + k) % n) == Some(&f) {
                    let &(e, fwd, _) = front.get((start + k) % n).ok_or("front index")?;
                    run.push((e, fwd));
                    k += 1;
                }
                ring.push(link(brep, f, &run).map_err(|e| cap(brep, s, f).or_else(|| levels(brep, s)).unwrap_or(e))?);
            }
            used.extend(ring.iter().map(|l| l.face));
            front = ring.iter().flat_map(|l| l.top.iter().map(move |&(e, fwd)| (e, fwd, l.face))).collect();
            stages.push(ring);
        }
        if stages.is_empty() {
            return Err("the source touches the target".into());
        }
        rings.push(stages);
    }
    let target = target.ok_or("no target face")?;
    used.insert(target);
    if used.len() != brep.faces.len() {
        return Err(format!("{} faces are not on the sweep path", brep.faces.len() - used.len()));
    }
    if brep.faces.get(target).map(|f| f.loops.len()) != Some(source.loops.len()) {
        return Err("the source and target have different numbers of loops".into());
    }
    Ok(Topology { source: s, target, rings })
}

/// Why face `f`, reached from a front swept from source `s`, cannot be a linking face when it is
/// a plane parallel to the source: a cap that only part of the ring reaches. The body then ends
/// at several levels (a step, a boss, a pocket floor), which no one-to-one sweep takes; saying so
/// names the reason where the linking-face split would only report the symptom (#444).
fn cap(brep: &Brep, s: usize, f: usize) -> Option<String> {
    let (_, ns) = brep.faces.get(s)?.plane?;
    let (_, nf) = brep.faces.get(f)?.plane?;
    (dot(ns, nf).abs() > 1.0 - SAME_DIRECTION).then(|| {
        format!(
            "face {} is parallel to the source and only part of the ring reaches it: the body ends at more than one level (a step, a boss or a pocket), and a one-to-one sweep has one target face; method `extrude` meshes such bodies level by level",
            brep.face_tag(f)
        )
    })
}

/// Why no linking face fits when the body ends at more than one level: its planar faces
/// parallel to source `s` (the source's own excepted) lie at two or more heights along the
/// source's normal, and a one-to-one sweep has one target face. The reason [`cap`] gives, for
/// the first such face, whichever face the rings happened to reach first: with the outer loop
/// swept first, the crank arm's rings met its round end (a cylinder its seam crosses) before any
/// cap, and the refusal named that face's broken chain instead of the levels.
pub(super) fn levels(brep: &Brep, s: usize) -> Option<String> {
    let (_, ns) = brep.faces.get(s)?.plane?;
    let tol = super::RELATIVE_TOLERANCE * brep.diagonal;
    let mut heights = brep.faces.iter().enumerate().filter(|&(f, _)| f != s).filter_map(|(f, face)| {
        let (p, n) = face.plane?;
        (dot(ns, n).abs() > 1.0 - SAME_DIRECTION).then(|| (dot(p, ns), f))
    });
    let (first, f) = heights.next()?;
    heights.any(|(h, _)| (h - first).abs() > tol).then(|| cap(brep, s, f)).flatten()
}

/// Whether the front's edges are exactly one loop of face `t`.
fn is_loop_of(brep: &Brep, t: usize, front: &[(usize, bool, usize)]) -> bool {
    let edges: BTreeSet<usize> = front.iter().map(|x| x.0).collect();
    brep.faces.get(t).is_some_and(|f| f.loops.iter().any(|l| l.iter().map(|x| x.0).collect::<BTreeSet<_>>() == edges))
}

/// Split linking face `f`'s loop into bottom (the front `run`), sides and top.
fn link(brep: &Brep, f: usize, run: &[(usize, bool)]) -> std::result::Result<Link, String> {
    let face = brep.faces.get(f).ok_or("face index")?;
    let tag = face.id;
    let [lp] = face.loops.as_slice() else {
        return Err(format!("linking face {tag} has {} boundary loops (periodic or holed linking faces are not swept)", face.loops.len()));
    };
    let n = lp.len();
    let bottom_edges: BTreeSet<usize> = run.iter().map(|x| x.0).collect();
    let in_bottom = |k: usize| lp.get(k % n).is_some_and(|x| bottom_edges.contains(&x.0));
    let start = (0..n)
        .find(|&k| in_bottom(k) && !in_bottom(k + n - 1))
        .ok_or_else(|| format!("linking face {tag}: the shared edges do not form one chain"))?;
    let len = (0..n).take_while(|&k| in_bottom(start + k)).count();
    if len != run.len() || (0..n).filter(|&k| in_bottom(k)).count() != len {
        return Err(format!("linking face {tag}: the shared edges do not form one chain"));
    }
    if n < len + 3 {
        return Err(format!("linking face {tag} has no top side"));
    }
    let at = |k: usize| lp.get(k % n).copied().ok_or_else(|| "loop index".to_string());
    let bottom: Vec<(usize, bool)> = (0..len).map(|k| at(start + k)).collect::<std::result::Result<_, _>>()?;
    let right = at(start + len)?;
    let left = at(start + n - 1)?;
    let top: Vec<(usize, bool)> = (len + 1..n - 1).map(|k| at(start + k)).collect::<std::result::Result<_, _>>()?;
    Ok(Link { face: f, bottom, right, top, left })
}

/// Node positions while building.
struct Nodes {
    xyz: Vec<P>,
}

impl Nodes {
    fn add(&mut self, p: P) -> u32 {
        self.xyz.push(p);
        self.xyz.len() as u32 - 1
    }
    fn get(&self, i: u32) -> P {
        self.xyz.get(i as usize).copied().unwrap_or([0.0; 3])
    }
}

/// Node ids along oriented edge uses, end to end (each use's last node is the next one's first).
fn chain(edge_nodes: &[Vec<u32>], uses: &[(usize, bool)]) -> Vec<u32> {
    let mut out: Vec<u32> = Vec::new();
    for &(e, fwd) in uses {
        let mut ids = edge_nodes.get(e).cloned().unwrap_or_default();
        if !fwd {
            ids.reverse();
        }
        if !out.is_empty() && !ids.is_empty() {
            ids.remove(0);
        }
        out.extend(ids);
    }
    out
}

fn build(ctx: &Ctx, topo: &Topology, refine: u32) -> Result<Raw> {
    let brep = ctx.brep;
    let source = brep.faces.get(topo.source).ok_or_else(|| Error::Failed("source face".into()))?;
    // The source's plane: its own for a planar source (u × v along the sweep, into the solid),
    // its conformal flattening for a curved one.
    let (patch_points, patch_triangles) = face_patch(brep, topo.source)?;
    let patch = CurvedFace { points: &patch_points, triangles: &patch_triangles, surface: None };
    let chart = match source.plane {
        Some((s_point, s_normal)) => {
            Source::Plane(Frame::translate(s_point, scale(s_normal, -1.0)).ok_or_else(|| Error::Failed("source normal".into()))?)
        }
        None => Source::Curved(Box::new(Chart::new(&patch)?)),
    };
    // Interval assignment over the B-rep edges.
    let mut ia = Intervals::default();
    let sides: BTreeSet<usize> = topo.rings.iter().flatten().flatten().flat_map(|l| [l.right.0, l.left.0]).collect();
    let fine = f64::from(1u32 << refine.min(8));
    for e in 0..brep.edges.len() {
        let (goal, min) = super::curve_goal(ctx.field, &brep.edge_points(e, true), ctx.opts.chordal_tolerance)?;
        // A refined retry refines the cross-section only; the curvature floor holds either way.
        ctx.edge_var(&mut ia, e, if sides.contains(&e) { goal } else { goal * fine }, min);
    }
    let vars = |uses: &[(usize, bool)]| uses.iter().map(|x| x.0).collect::<Vec<_>>();
    for stages in &topo.rings {
        for ring in stages {
            for l in ring {
                ia.equal.push((vars(&l.bottom), vars(&l.top)));
                ia.equal.push((vec![l.right.0], vec![l.left.0]));
            }
        }
    }
    // The same layers on every ring: stage by stage when the rings have as many stages.
    let side_of = |stages: &Vec<Vec<Link>>, k: usize| stages.get(k).and_then(|r| r.first()).map(|l| l.right.0);
    if let Some(first) = topo.rings.first() {
        for other in topo.rings.iter().skip(1) {
            if other.len() == first.len() {
                for k in 0..first.len() {
                    if let (Some(a), Some(b)) = (side_of(first, k), side_of(other, k)) {
                        ia.equal.push((vec![a], vec![b]));
                    }
                }
            } else {
                let all = |st: &Vec<Vec<Link>>| (0..st.len()).filter_map(|k| side_of(st, k)).collect::<Vec<_>>();
                ia.equal.push((all(first), all(other)));
            }
        }
    }
    let polylines: Vec<Vec<Vec<[f64; 2]>>> = source
        .loops
        .iter()
        .map(|lp| lp.iter().map(|&(e, f)| chart.plane(&brep.edge_points(e, f))).collect::<Result<Vec<_>>>())
        .collect::<Result<_>>()?;
    let scheme = region::classify(&polylines);
    let loop_vars: Vec<Vec<usize>> = source.loops.iter().map(|lp| vars(lp)).collect();
    region::constrain(&mut ia, &loop_vars, scheme);
    let counts = ia.solve()?;
    // A biased seed along the sweep carries its layers to every side edge of its stage: a
    // linking face's right side runs up as its left side runs down, and the first side of each
    // stage runs up on every ring.
    let mut ties: Vec<[(usize, bool); 2]> = Vec::new();
    for stages in &topo.rings {
        for ring in stages {
            for l in ring {
                ties.push([l.right, (l.left.0, !l.left.1)]);
            }
        }
    }
    if let Some(first) = topo.rings.first() {
        for other in topo.rings.iter().skip(1).filter(|o| o.len() == first.len()) {
            for (a, b) in first.iter().zip(other) {
                if let (Some(a), Some(b)) = (a.first(), b.first()) {
                    ties.push([a.right, b.right]);
                }
            }
        }
    }
    let carried = ctx.carried(&ties);
    // Edge nodes: B-rep vertices once, interiors on both faces of the edge.
    let mut nodes = Nodes { xyz: Vec::new() };
    let mut vertex_node: BTreeMap<u32, u32> = BTreeMap::new();
    let mut edge_nodes: Vec<Vec<u32>> = Vec::with_capacity(brep.edges.len());
    for (e, edge) in brep.edges.iter().enumerate() {
        let n = counts.get(e).copied().unwrap_or(1);
        let pts = ctx.divide_edge(e, true, n, &carried)?;
        let last = pts.len().saturating_sub(1);
        let mut ids = Vec::with_capacity(pts.len());
        for (k, p) in pts.iter().enumerate() {
            let end = if k == 0 {
                Some(edge.first())
            } else if k == last {
                Some(edge.last())
            } else {
                None
            };
            ids.push(match end {
                Some(v) => *vertex_node.entry(v).or_insert_with(|| nodes.add(brep.point(v))),
                None => nodes.add(project_to_faces(ctx, &edge.faces, *p)),
            });
        }
        edge_nodes.push(ids);
    }
    // Linking-face grids and the ring of every layer: rings_by_layer[loop][layer].
    let mut rings_by_layer: Vec<Vec<Vec<u32>>> = Vec::with_capacity(topo.rings.len());
    for stages in &topo.rings {
        let mut layers: Vec<Vec<u32>> = Vec::new();
        for (k, ring) in stages.iter().enumerate() {
            let n_side = ring.first().map_or(0, |l| chain(&edge_nodes, &[l.right]).len().saturating_sub(1));
            let mut rows: Vec<Vec<u32>> = vec![Vec::new(); n_side + 1];
            for l in ring {
                let grid = face_grid(ctx, &mut nodes, &edge_nodes, l)?;
                if grid.len() != n_side + 1 {
                    return Err(Error::Failed(format!("linking face {} has sides of different lengths", brep.face_tag(l.face))));
                }
                // Rows run along the face's bottom traversal, which is the front's direction.
                for (row, slot) in grid.iter().zip(rows.iter_mut()) {
                    let mut r = row.clone();
                    r.pop();
                    slot.extend(r);
                }
            }
            // A later stage's rings may start elsewhere around the loop: turn them to continue the
            // previous stage's columns.
            if let (Some(prev), Some(first)) = (layers.last(), rows.first()) {
                let n = first.len();
                let turn = (0..n)
                    .find(|&o| (0..n).all(|i| first.get((i + o) % n) == prev.get(i)))
                    .ok_or_else(|| Error::Failed(format!("stage {k} of the sweep does not continue the previous stage's ring")))?;
                for r in rows.iter_mut() {
                    r.rotate_left(turn);
                }
            }
            layers.extend(rows.into_iter().enumerate().filter(|(j, _)| k == 0 || *j > 0).map(|(_, r)| r));
        }
        rings_by_layer.push(layers);
    }
    let n_layers = rings_by_layer.first().map_or(0, Vec::len).saturating_sub(1);
    if n_layers == 0 || rings_by_layer.iter().any(|l| l.len() != n_layers + 1) {
        return Err(Error::Failed("the rings have different numbers of layers".into()));
    }
    // Source mesh on the layer-0 rings, which run as the source's loops do.
    let ring0: Vec<Vec<u32>> = rings_by_layer.iter().map(|l| l.first().cloned().unwrap_or_default()).collect();
    let loops2: Vec<Vec<[f64; 2]>> =
        ring0.iter().map(|r| chart.plane(&r.iter().map(|&i| nodes.get(i)).collect::<Vec<_>>())).collect::<Result<_>>()?;
    let plane_field = SourceField { source: &chart, field: ctx.field, failure: std::cell::RefCell::new(None) };
    // Where each loop's edge uses start in its ring: at the edges' first vertices.
    let starts: Vec<Vec<usize>> = source
        .loops
        .iter()
        .zip(&ring0)
        .map(|(lp, ring)| {
            lp.iter()
                .filter_map(|&(e, fwd)| {
                    brep.edge_vertices(e, fwd).first().and_then(|v| vertex_node.get(v)).and_then(|id| ring.iter().position(|x| x == id))
                })
                .collect()
        })
        .collect();
    // The rings may start mid-loop: give the mapped scheme its corners as ring positions.
    // Corners (curve uses) as ring positions, in order; `None` unless every one is found.
    let positions = |c: &[usize]| {
        let s0 = starts.first().cloned().unwrap_or_default();
        let mut pos: Vec<usize> = c.iter().filter_map(|&k| s0.get(k).copied()).collect();
        pos.sort_unstable();
        (pos.len() == c.len()).then_some(pos)
    };
    let (scheme, starts) = match scheme {
        region::Scheme::Mapped(c) => match positions(&c) {
            Some(pos) => (region::Scheme::Mapped([0, 1, 2, 3]), vec![pos]),
            None => (region::Scheme::Free, starts),
        },
        region::Scheme::Triangle(c) => match positions(&c) {
            Some(pos) => (region::Scheme::Triangle([0, 1, 2]), vec![pos]),
            None => (region::Scheme::Free, starts),
        },
        other => (other, starts),
    };
    let meshed = region::mesh(&loops2, &starts, scheme, &plane_field, &ctx.opts.quad);
    if let Some(e) = plane_field.failure.into_inner() {
        return Err(e);
    }
    let (mesh, used_scheme) = meshed?;
    let boundary_ids: Vec<u32> = ring0.concat();
    let n_boundary = boundary_ids.len();
    if mesh.boundary_nodes != n_boundary {
        return Err(Error::Failed("the source mesh changed its boundary".into()));
    }
    let interior2: Vec<[f64; 2]> = mesh.nodes.iter().skip(n_boundary).copied().collect();
    let count = mesh.quads.len().saturating_mul(n_layers);
    if count > ctx.opts.max_elements {
        return Err(Error::Limit(format!("the mesh would have {count} hexahedra; the limit is {}", ctx.opts.max_elements)));
    }
    let work = (interior2.len() as u64).saturating_mul(n_boundary as u64).saturating_mul(n_layers as u64);
    if work > MAX_CORRECTION_WORK {
        return Err(Error::Limit(format!("placing the sweep's interior nodes would take {work} steps; the limit is {MAX_CORRECTION_WORK}")));
    }
    let s_ring: Vec<[f64; 2]> = loops2.concat();
    // Interior nodes, layer by layer. The residual weights depend only on the source plane.
    let weights: Vec<Vec<(usize, f64)>> = interior2.iter().map(|p| shepard_weights(*p, &s_ring)).collect();
    // A curved source: each interior node follows the ring's layers (see [`Paths`]).
    let curved_paths = match chart {
        Source::Curved(_) => Some(Paths::new(ctx, topo, &chart, &interior2, &weights, &rings_by_layer, &nodes, n_layers)?),
        Source::Plane(_) => None,
    };
    let mut layer_nodes: Vec<Vec<u32>> = Vec::with_capacity(n_layers + 1);
    for j in 0..=n_layers {
        let ring: Vec<u32> = rings_by_layer.iter().flat_map(|l| l.get(j).cloned().unwrap_or_default()).collect();
        if ring.len() != n_boundary {
            return Err(Error::Failed(format!("layer {j}'s ring has {} nodes, the source's {n_boundary}", ring.len())));
        }
        let mut ids = ring.clone();
        if j == 0 {
            for p in &interior2 {
                let y = chart.face(*p)?;
                let y = if matches!(chart, Source::Curved(_)) { project_to_face(ctx, topo.source, y).unwrap_or(y) } else { y };
                ids.push(nodes.add(y));
            }
        } else if let Some(curved) = curved_paths.as_ref() {
            for (k, w) in weights.iter().enumerate() {
                let y = curved.at(k, j, w, n_layers);
                let y = if j == n_layers { project_to_face(ctx, topo.target, y).unwrap_or(y) } else { y };
                ids.push(nodes.add(y));
            }
        } else {
            let x: Vec<P> = ring.iter().map(|&i| nodes.get(i)).collect();
            let map = Affine::fit(&s_ring, &x)?;
            let residual: Vec<P> = s_ring.iter().zip(&x).map(|(s, xi)| sub(*xi, map.at(*s))).collect();
            for (p, w) in interior2.iter().zip(&weights) {
                let correction = w.iter().fold([0.0; 3], |acc, &(k, wk)| add(acc, scale(residual.get(k).copied().unwrap_or([0.0; 3]), wk)));
                let mut y = add(map.at(*p), correction);
                if j == n_layers {
                    y = project_to_face(ctx, topo.target, y).unwrap_or(y);
                }
                ids.push(nodes.add(y));
            }
        }
        layer_nodes.push(ids);
    }
    let mut hexes = Vec::with_capacity(count);
    for quad in &mesh.quads {
        for w in layer_nodes.windows(2) {
            let (lo, hi) = (&w[0], &w[1]);
            let b = quad.map(|v| lo.get(v as usize).copied().unwrap_or(0));
            let t = quad.map(|v| hi.get(v as usize).copied().unwrap_or(0));
            hexes.push([b[0], b[1], b[2], b[3], t[0], t[1], t[2], t[3]]);
        }
    }
    let stages: usize = topo.rings.first().map_or(0, Vec::len);
    let description = crate::message![format!(
        "swept from face {} to face {} through {stages} stage{} of linking faces: {n_layers} layers of {} {} source quadrilaterals",
        brep.face_tag(topo.source),
        brep.face_tag(topo.target),
        if stages == 1 { "" } else { "s" },
        mesh.quads.len(),
        match used_scheme {
            region::Scheme::Mapped(_) => "mapped",
            region::Scheme::Triangle(_) => "triangle",
            region::Scheme::Annulus => "annulus",
            region::Scheme::Disk => "disk",
            region::Scheme::Free => "free",
        }
    )];
    // General sweeps keep the least-squares placement. The loft corpus case gains
    // less than 0.001 in minimum scaled Jacobian for about three times the hex time.
    Ok(Raw { nodes: nodes.xyz, hexes, description, optimize_volume: false })
}

/// The transfinite grid of a linking face projected onto it: `grid[j][i]`, `i` along the bottom
/// as the front runs, `j` from bottom to top.
fn face_grid(ctx: &Ctx, nodes: &mut Nodes, edge_nodes: &[Vec<u32>], l: &Link) -> Result<Vec<Vec<u32>>> {
    // The face traverses bottom → right → top → left; the front runs against its bottom.
    let mut bottom = chain(edge_nodes, &l.bottom);
    bottom.reverse();
    let mut right = chain(edge_nodes, &[l.left]);
    right.reverse();
    let top = chain(edge_nodes, &l.top);
    let left = chain(edge_nodes, &[l.right]);
    let pts = |ids: &[u32]| ids.iter().map(|&i| nodes.get(i)).collect::<Vec<P>>();
    let grid = transfinite_grid(&pts(&bottom), &pts(&right), &pts(&top), &pts(&left))
        .map_err(|e| Error::Failed(format!("linking face {}: {e}", ctx.brep.face_tag(l.face))))?;
    let (nu, nv) = (bottom.len().saturating_sub(1), right.len().saturating_sub(1));
    let mut out = Vec::with_capacity(nv + 1);
    for j in 0..=nv {
        let mut row = Vec::with_capacity(nu + 1);
        for i in 0..=nu {
            let id = if j == 0 {
                bottom.get(i).copied()
            } else if j == nv {
                top.get(i).copied()
            } else if i == 0 {
                left.get(j).copied()
            } else if i == nu {
                right.get(j).copied()
            } else {
                let p = grid.get(j * (nu + 1) + i).copied().unwrap_or([0.0; 3]);
                Some(nodes.add(project_to_face(ctx, l.face, p).unwrap_or(p)))
            };
            row.push(id.ok_or_else(|| Error::Failed("grid side".into()))?);
        }
        out.push(row);
    }
    Ok(out)
}

/// `x ≈ c + M s`: the least-squares affine map from the source plane into space.
struct Affine {
    c: P,
    m: [P; 2],
}

impl Affine {
    fn fit(s: &[[f64; 2]], x: &[P]) -> Result<Affine> {
        if s.len() != x.len() || s.len() < 3 {
            return Err(Error::Failed("a sweep layer needs at least three ring nodes".into()));
        }
        // Normal equations of [1, s_u, s_v], centred for conditioning.
        let n = s.len() as f64;
        let (mu, mv) = (s.iter().map(|p| p[0]).sum::<f64>() / n, s.iter().map(|p| p[1]).sum::<f64>() / n);
        let (mut suu, mut suv, mut svv) = (0.0, 0.0, 0.0);
        let (mut xu, mut xv, mut xm) = ([0.0; 3], [0.0; 3], [0.0; 3]);
        for (p, xi) in s.iter().zip(x) {
            let (u, v) = (p[0] - mu, p[1] - mv);
            suu += u * u;
            suv += u * v;
            svv += v * v;
            xu = add(xu, scale(*xi, u));
            xv = add(xv, scale(*xi, v));
            xm = add(xm, scale(*xi, 1.0 / n));
        }
        let det = suu * svv - suv * suv;
        if !(det > MIN_DET * suu * svv) {
            return Err(Error::Failed("the source ring is collinear; the sweep's layers cannot be mapped".into()));
        }
        let mu_vec = scale(sub(scale(xu, svv), scale(xv, suv)), 1.0 / det);
        let mv_vec = scale(sub(scale(xv, suu), scale(xu, suv)), 1.0 / det);
        let c = sub(xm, add(scale(mu_vec, mu), scale(mv_vec, mv)));
        Ok(Affine { c, m: [mu_vec, mv_vec] })
    }

    fn at(&self, s: [f64; 2]) -> P {
        add(self.c, add(scale(self.m[0], s[0]), scale(self.m[1], s[1])))
    }
}

/// Inverse-distance (Shepard, power 4) weights of the ring nodes at `p`, normalized: the
/// residual correction at `p` is their weighted sum of the ring's residuals.
pub(super) fn shepard_weights(p: [f64; 2], ring: &[[f64; 2]]) -> Vec<(usize, f64)> {
    let mut w: Vec<(usize, f64)> = Vec::with_capacity(ring.len());
    for (k, s) in ring.iter().enumerate() {
        let d2 = (p[0] - s[0]).powi(2) + (p[1] - s[1]).powi(2);
        if d2 == 0.0 {
            return vec![(k, 1.0)];
        }
        w.push((k, 1.0 / (d2 * d2)));
    }
    let sum: f64 = w.iter().map(|x| x.1).sum();
    if sum > 0.0 {
        for x in &mut w {
            x.1 /= sum;
        }
    }
    w
}

/// The plane a sweep's source is meshed in.
enum Source<'a> {
    /// A planar source's own frame.
    Plane(Frame),
    /// A curved source's conformal flattening, mirrored so that counterclockwise in the plane
    /// turns about the inward normal, as a planar source's frame does.
    Curved(Box<Chart<'a>>),
}

impl Source<'_> {
    fn plane(&self, points: &[P]) -> Result<Vec<[f64; 2]>> {
        match self {
            Source::Plane(f) => Ok(points.iter().map(|p| f.coords(*p).0).collect()),
            Source::Curved(c) => Ok(c.to_plane(points)?.into_iter().map(|q| [q[0], -q[1]]).collect()),
        }
    }

    /// The point of the source at `q` (on its tessellation for a curved source).
    fn face(&self, q: [f64; 2]) -> Result<P> {
        match self {
            Source::Plane(f) => Ok(f.point(q, 0.0)),
            Source::Curved(c) => Ok(c.to_face([q[0], -q[1]])?.0),
        }
    }
}

/// The size field in the source's plane.
struct SourceField<'a> {
    source: &'a Source<'a>,
    field: &'a dyn SizeField,
    /// The first point the source could not place (a size field cannot fail; the caller checks).
    failure: std::cell::RefCell<Option<Error>>,
}

impl SizeField for SourceField<'_> {
    fn size(&self, p: [f64; 3]) -> f64 {
        match self.source {
            Source::Plane(f) => self.field.size(f.point([p[0], p[1]], 0.0)),
            Source::Curved(c) => match c.to_face([p[0], -p[1]]) {
                Ok((x, scale)) => self.field.size(x) * scale,
                Err(e) => {
                    self.failure.borrow_mut().get_or_insert(e);
                    f64::NAN
                }
            },
        }
    }
}

/// The source face's own tessellation: its points renumbered from 0 in first use, and its
/// triangles.
fn face_patch(brep: &Brep, f: usize) -> Result<(Vec<P>, Vec<[u32; 3]>)> {
    let face = brep.faces.get(f).ok_or_else(|| Error::Failed("source face".into()))?;
    let (points, triangles) = (brep.surface.points(), brep.surface.triangles());
    let mut local: BTreeMap<u32, u32> = BTreeMap::new();
    let mut out_points = Vec::new();
    let mut out = Vec::with_capacity(face.triangles.len());
    for &t in &face.triangles {
        let tri = triangles.get(t as usize).ok_or_else(|| Error::Failed("source triangle".into()))?;
        let mut ids = [0u32; 3];
        for (k, &v) in tri.iter().enumerate() {
            ids[k] = match local.get(&v) {
                Some(&l) => l,
                None => {
                    out_points.push(*points.get(v as usize).ok_or_else(|| Error::Failed("source point".into()))?);
                    let l = out_points.len() as u32 - 1;
                    local.insert(v, l);
                    l
                }
            };
        }
        out.push(ids);
    }
    Ok((out_points, out))
}

/// Interior node paths of a sweep from a curved source, where no affine map of the plane
/// carries the source ring onto the layers. Each interior node `p` of the source goes to its
/// image on the target, `q`: `p` moved by the inverse-distance weighted (Shepard) mean of the
/// ring's source-to-target displacements and projected onto the target. Layer `j` puts it at
/// the weighted mean of the ring nodes' arc-length fractions along their side edges, on the
/// straight path from `p` to `q`, plus the weighted mean of the ring's departures from their own
/// straight paths (the boundary-residual correction of Knupp 1998 on straight paths in place of
/// an affine map).
struct Paths {
    /// Per interior node: its source point and its target point.
    ends: Vec<(P, P)>,
    /// Per ring node: its arc-length fraction at each layer, and its departure from its straight
    /// path there.
    fraction: Vec<Vec<f64>>,
    residual: Vec<Vec<P>>,
}

impl Paths {
    #[allow(clippy::too_many_arguments)]
    fn new(
        ctx: &Ctx,
        topo: &Topology,
        chart: &Source,
        interior: &[[f64; 2]],
        weights: &[Vec<(usize, f64)>],
        rings_by_layer: &[Vec<Vec<u32>>],
        nodes: &Nodes,
        n_layers: usize,
    ) -> Result<Paths> {
        // Ring columns: per boundary node of the source, its node at every layer.
        let n_ring: usize = rings_by_layer.iter().map(|l| l.first().map_or(0, Vec::len)).sum();
        let mut columns: Vec<Vec<P>> = vec![Vec::with_capacity(n_layers + 1); n_ring];
        for j in 0..=n_layers {
            let ring: Vec<u32> = rings_by_layer.iter().flat_map(|l| l.get(j).cloned().unwrap_or_default()).collect();
            if ring.len() != n_ring {
                return Err(Error::Failed(format!("layer {j}'s ring has {} nodes, the source's {n_ring}", ring.len())));
            }
            for (c, &i) in columns.iter_mut().zip(&ring) {
                c.push(nodes.get(i));
            }
        }
        let mut fraction = Vec::with_capacity(n_ring);
        let mut residual = Vec::with_capacity(n_ring);
        for c in &columns {
            let mut run = vec![0.0; c.len()];
            for j in 1..c.len() {
                run[j] = run[j - 1] + dist(c[j - 1], c[j]);
            }
            let total = run.last().copied().unwrap_or(0.0);
            let t: Vec<f64> = run.iter().map(|r| if total > 0.0 { r / total } else { 0.0 }).collect();
            let (a, b) = (c.first().copied().unwrap_or([0.0; 3]), c.last().copied().unwrap_or([0.0; 3]));
            residual.push(c.iter().zip(&t).map(|(x, &tj)| sub(*x, lerp(a, b, tj))).collect());
            fraction.push(t);
        }
        let mut ends = Vec::with_capacity(interior.len());
        for (p2, w) in interior.iter().zip(weights) {
            let p = chart.face(*p2)?;
            let p = project_to_face(ctx, topo.source, p).unwrap_or(p);
            let shift = w.iter().fold([0.0; 3], |acc, &(k, wk)| {
                let c = columns.get(k);
                let d = match (c.and_then(|c| c.first()), c.and_then(|c| c.last())) {
                    (Some(a), Some(b)) => sub(*b, *a),
                    _ => [0.0; 3],
                };
                add(acc, scale(d, wk))
            });
            let guess = add(p, shift);
            ends.push((p, project_to_face(ctx, topo.target, guess).unwrap_or(guess)));
        }
        Ok(Paths { ends, fraction, residual })
    }

    /// Interior node `k` at layer `j` of `n`, with its ring weights `w`.
    fn at(&self, k: usize, j: usize, w: &[(usize, f64)], n: usize) -> P {
        let Some(&(p, q)) = self.ends.get(k) else { return [0.0; 3] };
        if j >= n {
            return q;
        }
        let t: f64 = w.iter().map(|&(r, wr)| wr * self.fraction.get(r).and_then(|f| f.get(j)).copied().unwrap_or(0.0)).sum();
        let correction =
            w.iter().fold([0.0; 3], |acc, &(r, wr)| add(acc, scale(self.residual.get(r).and_then(|x| x.get(j)).copied().unwrap_or([0.0; 3]), wr)));
        add(lerp(p, q, t), correction)
    }
}

#[cfg(test)]
mod tests {
    use super::super::geom::Surface;
    use super::super::geom::TriangleTree;
    use super::*;
    use crate::hex::HexOptions;
    use crate::size::UniformSize;
    use crate::surface::{BoundarySurface, SurfaceOptions};
    use crate::tet::geometry::sin_cos;
    use crate::vec3::{cross, det, norm};

    /// A sector of a spherical shell (radii 20 and 24, longitude 0 to 60°, latitude ±30°): two
    /// sphere patches (tags 0 inner, 1 outer), two cones (2, 3) and two planes through the axis
    /// (4, 5), every face a structured grid of `n × n` cells.
    fn shell_sector(n: usize) -> (BoundarySurface, Vec<Option<Surface>>) {
        let (ri, ro) = (20.0, 24.0);
        let at = |r: f64, lon: f64, lat: f64| {
            let (so, co) = sin_cos(lon.to_radians());
            let (sa, ca) = sin_cos(lat.to_radians());
            [r * ca * co, r * ca * so, r * sa]
        };
        let mut pts: Vec<P> = Vec::new();
        let mut tris = Vec::new();
        let mut tags = Vec::new();
        // A face f(s, t), s and t in [0, 1], turned so its normal points `outward(p)`.
        let mut face = |f: &dyn Fn(f64, f64) -> P, outward: &dyn Fn(P) -> P, tag: u32| {
            let base = pts.len() as u32;
            for j in 0..=n {
                for i in 0..=n {
                    pts.push(f(i as f64 / n as f64, j as f64 / n as f64));
                }
            }
            let id = |i: usize, j: usize| base + (j * (n + 1) + i) as u32;
            for j in 0..n {
                for i in 0..n {
                    let q = [id(i, j), id(i + 1, j), id(i + 1, j + 1), id(i, j + 1)];
                    let p = |k: u32| pts[k as usize];
                    let c = scale(add(add(p(q[0]), p(q[1])), add(p(q[2]), p(q[3]))), 0.25);
                    let n0 = cross(sub(p(q[1]), p(q[0])), sub(p(q[2]), p(q[0])));
                    let q = if dot(n0, outward(c)) < 0.0 { [q[0], q[3], q[2], q[1]] } else { q };
                    tris.push([q[0], q[1], q[2]]);
                    tris.push([q[0], q[2], q[3]]);
                    tags.extend([tag, tag]);
                }
            }
        };
        let (lon, lat) = (|s: f64| 60.0 * s, |t: f64| -30.0 + 60.0 * t);
        let radius = |s: f64| ri + (ro - ri) * s;
        face(&|s, t| at(ri, lon(s), lat(t)), &|p| scale(p, -1.0), 0);
        face(&|s, t| at(ro, lon(s), lat(t)), &|p| p, 1);
        face(&|s, t| at(radius(t), lon(s), -30.0), &|_| [0.0, 0.0, -1.0], 2);
        face(&|s, t| at(radius(t), lon(s), 30.0), &|_| [0.0, 0.0, 1.0], 3);
        face(&|s, t| at(radius(s), 0.0, lat(t)), &|_| [0.0, -1.0, 0.0], 4);
        let (s60, c60) = sin_cos(60f64.to_radians());
        face(&|s, t| at(radius(s), 60.0, lat(t)), &|_| [-s60, c60, 0.0], 5);
        let surface = BoundarySurface::new(&pts, &tris, &tags, &SurfaceOptions::default()).unwrap();
        let sphere = |r: f64| Some(Surface::Sphere { center: [0.0; 3], radius: r });
        let cone = |up: f64| Some(Surface::Cone { apex: [0.0; 3], axis: [0.0, 0.0, up], half_angle: 60f64.to_radians() });
        let plane = |n: P| Some(Surface::Plane { point: [0.0; 3], normal: n });
        (surface, vec![sphere(ri), sphere(ro), cone(-1.0), cone(1.0), plane([0.0, -1.0, 0.0]), plane([-s60, c60, 0.0])])
    }

    /// The corner determinants of a hex8 (bottom 0–3, top 4–7), all positive for a valid one.
    fn corners_positive(x: &[P], h: &[u32; 8]) -> bool {
        let p = |k: usize| x[h[k] as usize];
        (0..4).all(|k| {
            let (b, t) = (k, k + 4);
            let (bn, bp) = ((k + 1) % 4, (k + 3) % 4);
            det(sub(p(bn), p(b)), sub(p(bp), p(b)), sub(p(t), p(b))) > 0.0 && det(sub(p(bp + 4), p(t)), sub(p(bn + 4), p(t)), sub(p(b), p(t))) > 0.0
        })
    }

    #[test]
    fn a_curved_source_sweeps_along_its_normals_to_a_curved_target() {
        let (surface, faces) = shell_sector(8);
        let brep = Brep::new(&surface, &faces).unwrap();
        let tree = TriangleTree::new(&surface).unwrap();
        let opts = HexOptions::default();
        let field = UniformSize(2.0);
        let ctx = Ctx::new(&brep, &tree, &field, &opts).unwrap();
        let inner = (0..brep.faces.len()).find(|&f| brep.faces[f].id == 0).unwrap();
        let outer = (0..brep.faces.len()).find(|&f| brep.faces[f].id == 1).unwrap();
        let topo = topology(&brep, inner).unwrap();
        assert_eq!(topo.target, outer);
        let raw = build(&ctx, &topo, 0).unwrap();
        assert!(raw.hexes.len() > 100, "{}", raw.hexes.len());
        assert!(raw.hexes.iter().all(|h| corners_positive(&raw.nodes, h)), "an inverted hex");
        // Every node between the spheres; the volume of the shell sector.
        assert!(raw.nodes.iter().all(|p| (20.0 - 1e-9..=24.0 + 1e-9).contains(&norm(*p))));
        let volume: f64 = raw
            .hexes
            .iter()
            .map(|h| {
                let p = |k: usize| raw.nodes[h[k] as usize];
                // Six tetrahedra about the diagonal 0–6.
                [[0, 1, 2, 6], [0, 2, 3, 6], [0, 3, 7, 6], [0, 7, 4, 6], [0, 4, 5, 6], [0, 5, 1, 6]]
                    .iter()
                    .map(|t| det(sub(p(t[1]), p(t[0])), sub(p(t[2]), p(t[0])), sub(p(t[3]), p(t[0]))) / 6.0)
                    .sum::<f64>()
            })
            .sum::<f64>()
            .abs();
        let exact = (24f64.powi(3) - 20f64.powi(3)) / 3.0 * 60f64.to_radians() * 1.0;
        assert!((volume - exact).abs() < 0.02 * exact, "{volume} vs {exact}");
    }
}
