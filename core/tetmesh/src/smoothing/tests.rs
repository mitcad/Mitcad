// SPDX-License-Identifier: MIT
//! The passes against FieldCraft's own, on the same meshes.

use fieldcraft_mesh::cdt::{CdtOptions, tetrahedralize};
use fieldcraft_mesh::surface::{BoundarySurface, SurfaceOptions};
use fieldcraft_mesh::tet::geometry::AnalyticSurface;
use fieldcraft_mesh::tet::improve::SIN_40;
use fieldcraft_mesh::tet::refine::{self, RefineOptions};
use fieldcraft_mesh::tet::{QualityOptions, complex_from_cdt, ops, smooth};

use super::*;
use crate::field::{FieldSettings, size_field};
use crate::quality::take_out_flat;

/// The facets round a cylinder.
const FACETS: u32 = 24;

/// A body's mesh as the volume mesher has it once it is refined.
pub(crate) struct Body {
    surface: BoundarySurface,
    global: f64,
    geometry: Tessellation,
    plain: Tessellation,
    size: Field,
    curve_faces: Vec<[u32; 2]>,
    pub(crate) mesh: TetComplex,
}

/// The surface of bodies one adds one after another.
#[derive(Default)]
struct Faces {
    points: Vec<Vec3>,
    triangles: Vec<[u32; 3]>,
    tags: Vec<u32>,
    exact: Vec<Option<AnalyticSurface>>,
}

impl Faces {
    /// A ring of points round Z at `radius` and `z`; its first point.
    fn ring(&mut self, radius: f64, z: f64) -> u32 {
        let first = self.points.len() as u32;
        for i in 0..FACETS {
            let (sin, cos) = (std::f64::consts::TAU * f64::from(i) / f64::from(FACETS)).sin_cos();
            self.points.push([radius * cos, radius * sin, z]);
        }
        first
    }

    /// The face between two rings, seen from outside with `a` first.
    fn band(&mut self, a: u32, b: u32, exact: AnalyticSurface) {
        let tag = self.exact.len() as u32;
        for i in 0..FACETS {
            let j = (i + 1) % FACETS;
            self.triangles.push([a + i, a + j, b + j]);
            self.triangles.push([a + i, b + j, b + i]);
            self.tags.extend([tag; 2]);
        }
        self.exact.push(Some(exact));
    }

    /// The disc in a ring, seen from outside with the ring counterclockwise
    /// or, `turned`, clockwise.
    fn disc(&mut self, ring: u32, z: f64, turned: bool, exact: AnalyticSurface) {
        let tag = self.exact.len() as u32;
        let middle = self.points.len() as u32;
        self.points.push([0.0, 0.0, z]);
        for i in 0..FACETS {
            let (a, b) = (ring + i, ring + (i + 1) % FACETS);
            self.triangles.push(if turned {
                [middle, b, a]
            } else {
                [middle, a, b]
            });
            self.tags.push(tag);
        }
        self.exact.push(Some(exact));
    }
}

fn plane(z: f64) -> AnalyticSurface {
    AnalyticSurface::Plane {
        normal: [0.0, 0.0, 1.0],
        point: [0.0, 0.0, z],
    }
}

fn cylinder(radius: f64) -> AnalyticSurface {
    AnalyticSurface::Cylinder {
        origin: [0.0; 3],
        axis: [0.0, 0.0, 1.0],
        radius,
    }
}

impl Body {
    /// A rod of radius 4 mm and 9 mm long with elements of `global`; with
    /// `gap`, in a tube 2 mm thick that far from it.
    pub(crate) fn rod(global: f64, gap: Option<f64>) -> Self {
        let mut faces = Faces::default();
        let (bottom, top) = (faces.ring(4.0, 0.0), faces.ring(4.0, 9.0));
        faces.band(bottom, top, cylinder(4.0));
        faces.disc(bottom, 0.0, true, plane(0.0));
        faces.disc(top, 9.0, false, plane(9.0));
        if let Some(gap) = gap {
            let (inner, outer) = (4.0 + gap, 6.0);
            let (a, b) = (faces.ring(inner, 0.0), faces.ring(inner, 9.0));
            let (c, d) = (faces.ring(outer, 0.0), faces.ring(outer, 9.0));
            faces.band(b, a, cylinder(inner));
            faces.band(c, d, cylinder(outer));
            faces.band(a, c, plane(0.0));
            faces.band(d, b, plane(9.0));
        }
        let surface = BoundarySurface::new(
            &faces.points,
            &faces.triangles,
            &faces.tags,
            &SurfaceOptions::default(),
        )
        .expect("a closed surface");
        let options = QualityOptions {
            proximity: 0.0,
            ..QualityOptions::default()
        };
        let cdt = tetrahedralize(&surface, &CdtOptions::default()).expect("tetrahedra");
        let (mesh, curve_faces) =
            complex_from_cdt(&surface, &cdt, &faces.exact, &options).expect("a complex");
        let geometry = Tessellation::new(&surface, faces.exact);
        let settings = FieldSettings {
            global,
            options: &options,
            hollow: None,
        };
        let size = size_field(&surface, &geometry, &settings);
        let mut body = Self {
            geometry,
            plain: Tessellation::new(&surface, Vec::new()),
            surface,
            global,
            size,
            curve_faces,
            mesh,
        };
        let mut mesh = body.mesh.clone();
        take_out_flat(&mut mesh, &body.ground().context()).expect("no flat elements");
        mesh.index_skin(global).expect("an index of the skin");
        refine::refine(
            &mut mesh,
            &body.ground().context(),
            &RefineOptions::default(),
        )
        .expect("a refined mesh");
        assert!(mesh.live_count() > 300, "{} elements", mesh.live_count());
        body.mesh = mesh;
        body
    }

    pub(crate) fn ground(&self) -> Ground<'_> {
        Ground {
            size: &self.size,
            controls: None,
            boundary: Boundary {
                faces: &self.plain,
                curves: &self.geometry,
            },
            curve_faces: &self.curve_faces,
            cell: self.global,
        }
    }

    /// The faces of the rod alone, its side on another surface.
    pub(crate) fn on_a_cylinder(&self, side: AnalyticSurface) -> Tessellation {
        let exact = [side, plane(0.0), plane(9.0)].map(Some);
        Tessellation::new(&self.surface, exact.to_vec())
    }
}

/// Both meshes the same to the bit, slot by slot.
pub(crate) fn assert_same(a: &TetComplex, b: &TetComplex) {
    assert_eq!(a.point_count(), b.point_count());
    for v in 0..a.point_count() as u32 {
        assert_eq!(a.kind(v), b.kind(v), "point {v}");
        let bits = |cx: &TetComplex| cx.xyz(v).expect("a point").map(f64::to_bits);
        assert_eq!(bits(a), bits(b), "point {v}");
    }
    assert_eq!(a.slots(), b.slots());
    assert!(a.live_tets().eq(b.live_tets()), "other elements");
    for (tet, _) in a.live_tets() {
        assert_eq!(a.adj(tet), b.adj(tet), "element {tet}");
        assert_eq!(a.tags(tet), b.tags(tet), "element {tet}");
    }
    assert_eq!(a.curve_edges(), b.curve_edges());
}

/// FieldCraft's own passes one after another, then these on one and on five
/// threads.
fn compare(body: &Body) {
    let ground = body.ground();
    let mut one_by_one = body.mesh.clone();
    let mut moves = vec![0];
    for _ in 0..3 {
        moves[0] += smooth::odt_pass(&mut one_by_one, &ground.context()).expect("a pass");
    }
    for _ in 0..2 {
        let mut wanted = vec![false; one_by_one.point_count()];
        for (_, corners) in one_by_one.live_tets() {
            if ops::tet_quality(&one_by_one, corners).expect("an element") < SIN_40 {
                for v in corners {
                    wanted[v as usize] = true;
                }
            }
        }
        let mut moved = 0;
        for v in (0..wanted.len()).filter(|&v| wanted[v]) {
            let to = smooth::smooth_vertex(&mut one_by_one, &ground.context(), v as u32);
            moved += usize::from(to.expect("a move"));
        }
        moves.push(moved);
    }
    assert!(moves.iter().all(|&m| m > 0), "{moves:?}");
    for threads in [1, 5] {
        let (at_once, moved) = fieldcraft_parallel::with_threads(threads, || {
            let mut mesh = body.mesh.clone();
            let mut moved = vec![delaunay_passes(&mut mesh, &ground, 3).expect("the passes")];
            for _ in 0..2 {
                let measured = Measured::new(&mesh).expect("the elements");
                moved.push(worst_pass(&mut mesh, &ground, &measured, SIN_40).expect("a pass"));
            }
            (mesh, moved)
        });
        assert_eq!(moved, moves);
        assert_same(&at_once, &one_by_one);
    }
}

/// The same where the skin keeps points from their place: a rod 0.01 mm from
/// the tube round it, less than an edge of the tube's bore lies off it, so
/// that a move of one may cross the other.
#[test]
fn points_held_by_another_surface_go_where_they_go_one_after_another() {
    compare(&Body::rod(1.2, Some(0.01)));
}

/// A sweep of FieldCraft's `snap_to_geometry`, one point after another
/// towards its place in `places`; the points moved.
fn onto_one_by_one(cx: &mut TetComplex, places: &[Option<Point3>]) -> usize {
    let mut moved = 0;
    for (v, place) in (0u32..).zip(places) {
        let Some(place) = *place else { continue };
        let x = cx.xyz(v).expect("a point");
        let star = cx.star(v).expect("its elements");
        let floor = ops::worst(cx, &star).expect("their quality");
        let parts = [0.5, 0.25, 0.125].map(|part| {
            let to = v3::add_scaled(x, v3::sub(place.coords(), x), part);
            Point3::try_from(to).expect("a point")
        });
        for to in std::iter::once(place).chain(parts) {
            let worst = star.iter().fold(f64::INFINITY, |worst, &tet| {
                let corners = cx.tet(tet).expect("an element");
                let mut points = cx.coords(corners).expect("its corners");
                for (point, corner) in points.iter_mut().zip(corners) {
                    if corner == v {
                        *point = to.coords();
                    }
                }
                worst.min(measure::quality(&points))
            });
            if worst >= floor.min(0.3) && cx.try_move(v, to).expect("a move") {
                moved += 1;
                break;
            }
        }
    }
    moved
}

/// The points put onto the cylinders of a rod and of the bore round it, whose
/// facets lie further apart than the 0.01 mm between them: some are held by
/// the other surface, and the sweeps leave each where they do one after
/// another (mitcad#7201).
#[test]
fn points_go_onto_their_surfaces_as_one_after_another() {
    let body = Body::rod(1.2, Some(0.01));
    let ground = body.ground();
    let exact = Ground {
        boundary: Boundary {
            faces: &body.geometry,
            curves: &body.geometry,
        },
        ..body.ground()
    };
    let places = |cx: &TetComplex| -> Vec<Option<Point3>> {
        let place = |v: u32| {
            let on = matches!(cx.kind(v), VertexKind::Face(_) | VertexKind::Curve(_));
            let x = cx.xyz(v).expect("a point");
            let place = exact.context().place(cx.kind(v), x);
            place.filter(|p| on && cx.is_used(v) && v3::distance(p.coords(), x) > 1e-9)
        };
        (0..cx.point_count() as u32).map(place).collect()
    };
    for threads in [1, 5] {
        let (mut one_by_one, mut at_once) = (body.mesh.clone(), body.mesh.clone());
        let mut stay = 0;
        for _ in 0..3 {
            let wanted = places(&one_by_one);
            let moved = onto_one_by_one(&mut one_by_one, &wanted);
            let made = fieldcraft_parallel::with_threads(threads, || {
                onto_pass(&mut at_once, &ground, &wanted)
            });
            assert_eq!(made.expect("a sweep"), moved);
            assert!(moved > 0 || stay > 0, "nothing moves");
            assert_same(&at_once, &one_by_one);
            stay = places(&one_by_one).iter().flatten().count();
        }
        assert!(stay > 0, "every point reached its surface");
    }
}
