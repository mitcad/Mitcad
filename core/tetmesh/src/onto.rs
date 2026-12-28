// SPDX-License-Identifier: MIT
//! The place on the body's faces next to a point: on a face's exact surface
//! or the curve where two meet, and for a free-form face on the body's
//! reference triangulation of it ([`crate::reference`], mitcad#5949).
//!
//! The steps that put right what the volume mesher leaves off the faces, the
//! edges across a whole bend ([`crate::chords`]) and the corner nodes on
//! their chords ([`crate::curved::snap_vertices`]), knew the exact surfaces
//! alone. A body of the mesher's comparison has 36 plane faces and 74
//! free-form ones and no other: its bends and fillets of 1.5 to 6 mm radius
//! are splines. Its farthest node was 2.28 mm off its face. At an element
//! size of 16 mm that is the middle of an edge across 103° of a bend of
//! 6 mm (114° of 5 mm, 129° of 4 mm): a face of its large radii (100 mm and
//! more) would need an edge of 42 mm for it. The volume mesher leaves such
//! an edge on a cylinder's bend too, but there it was split.

use fieldcraft_mesh::tet::geometry::AnalyticSurface;
use mitcad_vec3::{self as v3, Vec3};

use crate::fieldcraft::{analytic, project};
use crate::optimize::on_curve;
use crate::reference::Reference;
use crate::surface::FaceSurface;

/// A corner node of a free-form face within this of the reference
/// triangulation, relative to the mesh's size, is as near its face as the
/// triangulation tells: its facets lie within a thousandth of the size of
/// the face ([`crate::sizes::MeshSizes::reference_tolerance`]), and the
/// nodes the mesh started from lie on the face itself.
pub(crate) const FACETS: f64 = 1e-3;

/// A corner node within this of its exact surface or curve, relative to the
/// mesh's size, is on it.
const EXACT: f64 = 1e-9;

/// The faces' exact surfaces and the free-form ones' triangulation.
pub(crate) struct Onto<'r> {
    exact: Vec<Option<AnalyticSurface>>,
    free_form: Vec<bool>,
    reference: Option<&'r Reference>,
}

impl<'r> Onto<'r> {
    pub(crate) fn new(surfaces: &[FaceSurface], reference: Option<&'r Reference>) -> Self {
        Self {
            exact: surfaces.iter().map(analytic).collect(),
            free_form: surfaces.iter().map(|s| !s.is_analytic()).collect(),
            reference,
        }
    }

    pub(crate) fn exact(&self) -> &[Option<AnalyticSurface>] {
        &self.exact
    }

    pub(crate) fn reference(&self) -> Option<&'r Reference> {
        self.reference
    }

    fn surface(&self, f: u32) -> Option<AnalyticSurface> {
        self.exact.get(f as usize).copied().flatten()
    }

    /// Whether one of `faces` is free-form. The mid nodes of edges there
    /// stay at the edges' middles until the finish ([`crate::curved::place`])
    /// puts them onto the triangulation and counts the ones that stay short.
    pub(crate) fn free_form(&self, faces: &[u32]) -> bool {
        faces
            .iter()
            .any(|&f| self.free_form.get(f as usize).copied().unwrap_or(false))
    }

    /// Whether an edge on `faces` lies in a plane or on a line.
    pub(crate) fn flat(&self, faces: [u32; 2]) -> bool {
        faces
            .iter()
            .all(|&f| matches!(self.surface(f), Some(AnalyticSurface::Plane { .. })))
    }

    /// The point next to `p` on the surface of `faces` (one face twice), or
    /// on the curve where two meet; none on a plane or a line, on a
    /// free-form face without its triangulation, or farther than half of
    /// `length`, which is another part of the surface.
    pub(crate) fn curved(&self, faces: [u32; 2], p: Vec3, length: f64) -> Option<Vec3> {
        if self.flat(faces) {
            return None;
        }
        let [f, g] = faces;
        let q = if self.free_form(&faces) {
            let reference = self.reference?;
            if f == g {
                reference.on_face(f, p)?
            } else {
                reference.on_edge(f, g, p)?
            }
        } else {
            let (sf, sg) = (self.surface(f)?, self.surface(g)?);
            if f == g {
                project(&sf, p)?
            } else {
                on_curve(&sf, &sg, p, length)?
            }
        };
        (q.iter().all(|c| c.is_finite()) && v3::distance(p, q) <= 0.5 * length).then_some(q)
    }

    /// How far the boundary edge from `a` to `b` on `faces` cuts across them:
    /// 0 on a plane, none where it is not known.
    pub(crate) fn cut(&self, faces: [u32; 2], a: Vec3, b: Vec3) -> Option<f64> {
        if self.flat(faces) {
            return Some(0.0);
        }
        let middle = v3::scale(v3::add(a, b), 0.5);
        let q = self.curved(faces, middle, v3::distance(a, b))?;
        Some(v3::distance(middle, q))
    }

    /// Where a corner node at `p` on `faces` belongs, in a mesh of elements
    /// of `size`: the point of its face's surface or its two faces' curve;
    /// none when it is there already, for a corner of the body and on a
    /// free-form face without its triangulation.
    pub(crate) fn node(&self, faces: &[u32], p: Vec3, size: f64) -> Option<Vec3> {
        let free_form = self.free_form(faces);
        let q = match *faces {
            [f] if free_form => self.reference?.on_face(f, p),
            [f, g] if free_form => self.reference?.on_edge(f, g, p),
            [f] => project(&self.surface(f)?, p),
            [f, g] => on_curve(&self.surface(f)?, &self.surface(g)?, p, size),
            _ => None,
        }?;
        let near = if free_form { FACETS } else { EXACT };
        (q.iter().all(|c| c.is_finite()) && v3::distance(p, q) > near * size).then_some(q)
    }
}

#[cfg(test)]
mod tests {
    use std::f64::consts::FRAC_PI_8;

    use mitcad_fea::mesh::TET10_FACES;

    use super::*;
    use crate::chords::split_long;
    use crate::chords::tests::{on, tet10, volume};
    use crate::curved::{SNAP_RATIO_FLOOR, boundary_edges, element_valid, place, snap_vertices};
    use crate::surface::Triangulation;
    use crate::volume::{MeshControl, VolumeMesh};

    /// The comparison's free-form bend (mm), and half the angle of the edge
    /// across it whose middle is 2.28 mm off it.
    const RADIUS: f64 = 6.0;
    const HALF: f64 = 51.7;

    /// The bend's reference triangulation: facets of 2.5° from -30° to
    /// 120°, 12 mm along, all of face 0.
    fn facets() -> Triangulation {
        let mut t = Triangulation::default();
        for i in 0..=60u32 {
            for z in [-6.0, 6.0] {
                t.points.push(on(RADIUS, 2.5 * f64::from(i) - 30.0, z));
            }
        }
        for i in 0..60u32 {
            let [a, b, c, d] = [2 * i, 2 * i + 1, 2 * i + 2, 2 * i + 3];
            t.triangles.extend([[a, c, b], [b, c, d]]);
            t.faces.extend([0, 0]);
        }
        t
    }

    /// The farthest a corner node of face 0, or the middle of an edge with
    /// both its triangles on it, lies off the bend. The edges to face 1 are
    /// left out: [`facets`] has face 0 alone, so no curve between the two,
    /// and their middles stay 0.6004 mm off it.
    fn farthest(mesh: &VolumeMesh) -> f64 {
        let corners = mesh
            .boundary
            .iter()
            .filter(|b| b.face == 0)
            .flat_map(|b| [0, 1, 2].map(|k| mesh.elements[b.element][TET10_FACES[b.local][k]]));
        let edges = boundary_edges(mesh);
        let middles = edges.values().filter(|e| e.faces == [0, 0]).map(|e| e.mid);
        corners
            .chain(middles)
            .map(|n| (RADIUS - mesh.nodes[n][0].hypot(mesh.nodes[n][1])).abs())
            .fold(0.0, f64::max)
    }

    /// Two elements on one straight edge across 103° of the outside of a
    /// free-form bend: split at its triangulation like a cylinder's, the
    /// halves' middles straight until the finish puts them there. Without
    /// the triangulation it stays.
    #[test]
    fn an_edge_across_a_free_form_bend_is_split_on_its_reference() {
        let corners = [
            on(RADIUS, 45.0 - HALF, 0.0),
            on(RADIUS, 45.0 + HALF, 0.0),
            on(RADIUS, 45.0, 4.0),
            on(RADIUS, 45.0, -4.0),
            [0.0; 3],
        ];
        let mut mesh = tet10(&corners, &[[0, 1, 2, 4], [0, 1, 3, 4]], &|c| {
            (![0, 1, 4].iter().all(|n| c.contains(n))).then(|| u32::from(c.contains(&4)))
        });
        assert!((farthest(&mesh) - 2.2813).abs() < 1e-3);
        let surfaces = [FaceSurface::Other, FaceSurface::Other];
        let control = MeshControl::new();
        let mut alone = mesh.clone();
        let splits = split_long(&mut alone, &surfaces, None, FRAC_PI_8, 0.48, &control);
        assert_eq!(splits, Ok(0));
        assert_eq!(alone, mesh);

        let fine = Reference::new(&facets(), |f| f == 0);
        let splits = split_long(&mut mesh, &surfaces, Some(&fine), FRAC_PI_8, 0.48, &control);
        assert_eq!(splits, Ok(1));
        assert_eq!((mesh.elements.len(), mesh.boundary.len()), (4, 8));
        assert!((volume(&mesh) - 75.34).abs() < 0.05, "{}", volume(&mesh));
        assert_eq!((mesh.straightened, mesh.unsnapped), (0, 0));
        // The halves' middles. The triangulation's point next to the edge's
        // middle is on a facet beside the corner at 45°, at 44.52°, so one
        // half spans 52.17° and its middle is 0.6117 mm off (0.6004 for
        // even halves).
        let off = farthest(&mesh);
        assert!((off - 0.6117).abs() < 1e-3, "{off}");
        // The finish puts them onto the triangulation, 0.0014 mm inside.
        assert_eq!(
            place(&mut mesh, &surfaces, Some(&fine), &control),
            Ok((0, 0))
        );
        assert!(farthest(&mesh) < 2e-3, "{}", farthest(&mesh));
        assert!((0..4).all(|e| element_valid(&mesh, e) == Ok(true)));
    }

    /// Four elements in the wall round a node the refinement left on a
    /// chord inside the same bend, 0.707 mm off it: it goes onto the
    /// triangulation (the elements' lowest shape 0.78 to 0.63), and stays
    /// where that would leave them under 0.3 (0.6 mm of wall behind it:
    /// 0.59 to 0.27). A node of the face itself, nearer to it than the
    /// triangulation's facets, stays where it is.
    #[test]
    fn a_node_on_a_free_form_faces_chord_goes_onto_its_reference() {
        let fine = Reference::new(&facets(), |f| f == 0);
        let (a, b) = (on(RADIUS, 16.9, 0.0), on(RADIUS, 73.1, 0.0));
        let chord = v3::scale(v3::add(a, b), 0.5);
        let build = |node: Vec3, behind: f64| {
            let corners = [
                a,
                on(RADIUS, 45.0, 3.0),
                b,
                on(RADIUS, 45.0, -3.0),
                on(RADIUS + behind, 45.0, 0.0),
                node,
            ];
            let ring = [[5, 0, 1, 4], [5, 1, 2, 4], [5, 2, 3, 4], [5, 3, 0, 4]];
            let mut mesh = tet10(&corners, &ring, &|c| (!c.contains(&4)).then_some(0));
            mesh.size = 16.0;
            mesh
        };
        let surfaces = [FaceSurface::Other];
        let faces = Onto::new(&surfaces, Some(&fine));
        let off = |mesh: &VolumeMesh| RADIUS - mesh.nodes[5][0].hypot(mesh.nodes[5][1]);

        let mut mesh = build(chord, 3.0);
        assert!((off(&mesh) - 0.7072).abs() < 1e-3, "{}", off(&mesh));
        assert_eq!(snap_vertices(&mut mesh, &faces, SNAP_RATIO_FLOOR), Ok(0));
        assert!((-1e-9..2e-3).contains(&off(&mesh)), "{}", off(&mesh));

        let mut thin = build(chord, 0.6);
        assert_eq!(snap_vertices(&mut thin, &faces, SNAP_RATIO_FLOOR), Ok(1));
        assert!(off(&thin) > 2e-3, "{}", off(&thin));

        // Between two of the facets' corners, 0.0014 mm outside the facet.
        let on_face = on(RADIUS, 46.25, 0.0);
        let mut there = build(on_face, 3.0);
        assert_eq!(snap_vertices(&mut there, &faces, SNAP_RATIO_FLOOR), Ok(0));
        assert_eq!(there.nodes[5], on_face);
    }
}
