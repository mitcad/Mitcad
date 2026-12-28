// SPDX-License-Identifier: MIT
//! Beads and punched forms in the drawing of a folding sheet
//! (mitcad#6759). The sheet's charts do not hold them: a bead or a punch is
//! pressed into the finished body. Their faces are read from the body's
//! mesh once, with those of the panels they are in, and each point is put
//! into its panel's or bend's chart, where the stages move it with the
//! rest: a bead's crown is a point at a depth outside the sheet.

use std::collections::{BTreeSet, HashMap};

use mitcad_vec3::{Vec3 as V3, add, dot, norm, scale, sub};

use super::mesh::{Seam, Vertex, curve_points};
use super::{Domain, FoldingPlan};
use crate::exchange::MeshTolerance;
use crate::kernel::Kernel;
use crate::sheet::folded::develop::{chart_coordinates, station};
use crate::sheet::pick;
use crate::sheet::*;

/// How finely the formed faces are drawn.
const TOLERANCE: MeshTolerance = MeshTolerance {
    deviation: 0.05,
    angle: std::f64::consts::PI / 12.0,
    face_triangles: 0,
    max_edge: 0.0,
};

/// A body point in a domain's chart: also a little beside the chart's
/// material and at any depth.
fn placed(d: &Domain, p: V3, thickness: f64) -> Option<([f64; 2], f64)> {
    match &d.finished {
        SheetEmbedding::Plane { .. } => chart_coordinates(&d.finished, p, thickness),
        SheetEmbedding::Cylinder(c) => {
            let from = sub(p, c.centre);
            let v = dot(from, c.axis);
            let across = sub(from, scale(c.axis, v));
            let radius = norm(across);
            let mut phi = dot(across, c.angular_direction).atan2(dot(across, c.radial_start));
            // As far beyond one end as beyond the other.
            let free = (std::f64::consts::TAU - c.angle_extent) / 2.0;
            if phi < -free {
                phi += std::f64::consts::TAU;
            }
            (radius > 1e-9).then(|| {
                let depth = if c.inner_is_front {
                    radius - c.inside_radius
                } else {
                    c.inside_radius + thickness - radius
                };
                ([phi * c.neutral_radius, v], depth)
            })
        }
        _ => None,
    }
}

/// The chart outlines of a domain: its regions' outer loops.
fn outer_loops(d: &Domain) -> Result<Vec<Vec<[f64; 2]>>, String> {
    d.regions
        .iter()
        .filter_map(|r| r.loops.first())
        .map(|l| {
            let mut points = Vec::new();
            for e in &l.edges {
                let own = curve_points(&e.curve)?;
                points.extend_from_slice(&own[..own.len() - 1]);
            }
            Ok(points)
        })
        .collect()
}

/// How far a chart point lies outside loops (0 inside one).
fn outside(loops: &[Vec<[f64; 2]>], p: [f64; 2]) -> f64 {
    let mut best = f64::INFINITY;
    for l in loops {
        let mut inside = false;
        for i in 0..l.len() {
            let (a, b) = (l[i], l[(i + 1) % l.len()]);
            if (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < (b[0] - a[0]) * (p[1] - a[1]) / (b[1] - a[1]) + a[0]
            {
                inside = !inside;
            }
            let d = [b[0] - a[0], b[1] - a[1]];
            let t = (((p[0] - a[0]) * d[0] + (p[1] - a[1]) * d[1])
                / (d[0] * d[0] + d[1] * d[1]).max(1e-300))
            .clamp(0.0, 1.0);
            best = best.min((p[0] - a[0] - t * d[0]).hypot(p[1] - a[1] - t * d[1]));
        }
        if inside {
            return 0.0;
        }
    }
    best
}

impl FoldingPlan {
    /// Draws the sheet's beads and punched forms as the finished body
    /// `shape` has them, in place of the plain panels they are in. A sheet
    /// without any stays as it is; so does one whose forms cannot be read,
    /// and the plan's notes say so.
    pub(crate) fn add_formed<K: Kernel>(
        &mut self,
        kernel: &K,
        shape: &K::Shape,
        state: &SheetState,
    ) {
        if !state.overlays.iter().any(|o| o.kind.develops()) {
            return;
        }
        if self.read_formed(kernel, shape, state).is_err() {
            self.notes
                .retain(|n| n != "Beads and punched forms are drawn as finished at every stage.");
            self.notes.push(
                "Beads and punched forms are not drawn: their faces could not be read.".into(),
            );
        }
    }

    fn read_formed<K: Kernel>(
        &mut self,
        kernel: &K,
        shape: &K::Shape,
        state: &SheetState,
    ) -> Result<(), String> {
        let t = self.thickness;
        let faces = kernel.faces(shape).map_err(|e| e.to_string())?;
        let mesh = kernel
            .face_meshes(shape, &TOLERANCE)
            .map_err(|e| e.to_string())?;
        if faces.len() != mesh.face_triangles.len() {
            return Err("the body's faces and its mesh do not fit".into());
        }
        // Every face that is no panel's or bend's own is a form's.
        let own: Vec<Option<usize>> = faces
            .iter()
            .map(|f| {
                let id = f.names.iter().find_map(|n| pick::parse_face(n))?.domain();
                self.domains.iter().position(|d| d.id == id)
            })
            .collect();
        // The panels the forms are in; a bead that runs across bends is in
        // any of the sheet's flat and bent faces.
        let mut home: BTreeSet<usize> = BTreeSet::new();
        let mut anywhere = false;
        for overlay in &state.overlays {
            let panel = match &overlay.kind {
                SheetOverlayKind::Bead(b) => {
                    let section = b.section.section()?;
                    anywhere |= crate::sheet::folded::bead::reaches_bend(state, b, &section)?;
                    b.panel
                }
                SheetOverlayKind::Punch(p) => p.panel,
                _ => continue,
            };
            let id = SheetDomainRef::Panel(panel);
            home.extend(self.domains.iter().position(|d| d.id == id));
        }
        let candidates: Vec<(usize, Vec<Vec<[f64; 2]>>)> = self
            .domains
            .iter()
            .enumerate()
            .filter(|(i, _)| anywhere || home.contains(i))
            .map(|(i, d)| Ok((i, outer_loops(d)?)))
            .collect::<Result<_, String>>()?;
        let mut vertices: Vec<Vertex> = Vec::new();
        let mut triangles: Vec<([u32; 3], usize)> = Vec::new();
        let mut lines: Vec<[u32; 2]> = Vec::new();
        let mut drawn: BTreeSet<usize> = home.clone();
        // The forms' faces first: the domains they turn out to be in are
        // the ones whose own faces are taken from the body too.
        for own_faces in [false, true] {
            let mut first = 0;
            for (face, count) in mesh.face_triangles.iter().enumerate() {
                let range = first..first + *count as usize;
                first = range.end;
                match own[face] {
                    None if !own_faces => {}
                    Some(d) if own_faces && drawn.contains(&d) => {}
                    _ => continue,
                }
                let mut found: HashMap<(u32, usize), u32> = HashMap::new();
                let mut sides: HashMap<(u32, u32), u32> = HashMap::new();
                for triangle in &mesh.triangles[range] {
                    let corners = triangle.map(|i| mesh.vertices[i as usize]);
                    let middle = scale(add(add(corners[0], corners[1]), corners[2]), 1.0 / 3.0);
                    let domain = match own[face] {
                        Some(d) => d,
                        None => candidates
                            .iter()
                            .filter_map(|(i, loops)| {
                                let (at, depth) = placed(&self.domains[*i], middle, t)?;
                                let off = (-depth).max(depth - t).max(0.0);
                                Some((*i, outside(loops, at) + off))
                            })
                            .min_by(|a, b| a.1.total_cmp(&b.1))
                            .map(|(i, _)| i)
                            .ok_or("a formed face lies on no panel")?,
                    };
                    drawn.insert(domain);
                    let d = &self.domains[domain];
                    let mut out = [0; 3];
                    for (k, i) in triangle.iter().enumerate() {
                        out[k] = match found.get(&(*i, domain)) {
                            Some(v) => *v,
                            None => {
                                let (at, depth) = placed(d, mesh.vertices[*i as usize], t)
                                    .ok_or("a formed face lies on no panel")?;
                                let s = station(&d.finished, at[0], t);
                                let n = mesh.normals[*i as usize];
                                vertices.push(Vertex {
                                    material: self.material(domain, 0, at, depth),
                                    normal: [dot(n, s.x), dot(n, s.y), dot(n, s.f)],
                                });
                                let v = vertices.len() as u32 - 1;
                                found.insert((*i, domain), v);
                                v
                            }
                        };
                    }
                    triangles.push((out, domain));
                    for k in 0..3 {
                        let (a, b) = (out[k], out[(k + 1) % 3]);
                        *sides.entry((a.min(b), a.max(b))).or_default() += 1;
                    }
                }
                // The face's boundary, without the seams between a panel
                // and a bend.
                let mut edge: Vec<[u32; 2]> = sides
                    .into_iter()
                    .filter(|(_, n)| *n == 1)
                    .map(|((a, b), _)| [a, b])
                    .filter(|side| {
                        let at = side.map(|i| vertices[i as usize].material);
                        !self.domains[at[0].domain].seams.iter().any(|s| {
                            let wide = Seam { near: 1e-3, ..*s };
                            at.iter().all(|m| wide.holds(m.at))
                        })
                    })
                    .collect();
                edge.sort_unstable();
                lines.extend(edge);
            }
        }
        let mut mesh = std::mem::take(&mut self.mesh);
        mesh.replace(&drawn, vertices, triangles, lines);
        self.mesh = mesh;
        Ok(())
    }
}
