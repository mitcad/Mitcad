// SPDX-License-Identifier: MIT
//! FieldCraft's volume mesher (`third_party/fieldcraft`, mitcad#2630)
//! behind [`VolumeMesher`]: the surface in a canonical order (so that the
//! mesh depends on the geometry only, not on the order the faces are
//! listed in), its constrained Delaunay tetrahedralisation with the
//! boundary recovered, then Delaunay refinement to the size field
//! interleaved with smoothing, the improvement of the worst elements, and
//! quadratic elements whose boundary mid-edge nodes lie on the faces'
//! exact surfaces and curves, an element that would not be valid keeping
//! straight edges there.

use std::collections::{BTreeMap, BTreeSet};

use fieldcraft_mesh::cdt::{CdtOptions, TetMesh as CdtMesh, tetrahedralize};
use fieldcraft_mesh::size::{LocalSize, Region};
use fieldcraft_mesh::surface::{BoundarySurface, Defects, SurfaceOptions};
use fieldcraft_mesh::tet::canonical::CanonicalSoup;
use fieldcraft_mesh::tet::geometry::AnalyticSurface;
use fieldcraft_mesh::tet::{Order, QualityMesh, QualityOptions};
use fieldcraft_model::{ElementKind, progress};
use mitcad_vec3::{self as v3, Vec3};

use crate::chords::{HollowSplits, Shortest};
use crate::field::FieldSettings;
use crate::reference::Reference;
use crate::sizes::{LocalRegion, MeshSizes, OWN_SMALLEST};
use crate::stages;
use crate::surface::{FaceSurface, SurfaceMesh, Triangulation};
use crate::surface_sizing::{Onto, SizingSeconds, SurfaceSizing, sized_boundary};
use crate::volume::{BoundaryTriangle, MeshControl, MeshError, MeshStep, VolumeMesh, VolumeMesher};
use crate::walls::Walls;

/// The most tetrahedra one body's mesh may have.
pub const MAX_ELEMENTS: usize = 5_000_000;

/// The mesh's note when the remeshed surface was not used: the surface was
/// sized by splits and flips alone (`SurfaceSizing::unrelaxed`,
/// mitcad#5951).
pub const UNRELAXED_NOTE: &str = "the surface's remeshing was left out (its remeshed surface crossed itself): the surface was sized by splits and flips alone";

/// FieldCraft's mesher.
#[derive(Clone, Copy, Debug, Default)]
pub struct FieldCraftMesher;

/// A face's exact surface as FieldCraft takes it; none for another
/// surface or a degenerate one. A torus whose major radius is negative is
/// the inner sheet of the one it crosses itself on ([`crate::sheets`]).
pub fn analytic(surface: &FaceSurface) -> Option<AnalyticSurface> {
    Some(match *surface {
        FaceSurface::Plane { point, normal } => AnalyticSurface::Plane {
            normal: v3::unit(normal)?,
            point,
        },
        FaceSurface::Cylinder {
            origin,
            axis,
            radius,
        } if radius > 0.0 => AnalyticSurface::Cylinder {
            origin,
            axis: v3::unit(axis)?,
            radius,
        },
        FaceSurface::Cone {
            origin,
            axis,
            radius,
            half_angle,
        } if half_angle != 0.0 && half_angle.abs() < std::f64::consts::FRAC_PI_2 => {
            // FieldCraft's cone: its apex, the axis pointing into it (the
            // way the radius grows).
            let axis = v3::unit(axis)?;
            let axis = if half_angle > 0.0 {
                axis
            } else {
                v3::scale(axis, -1.0)
            };
            let half_angle = half_angle.abs();
            AnalyticSurface::Cone {
                apex: v3::add_scaled(origin, axis, -radius / half_angle.tan()),
                axis,
                half_angle,
            }
        }
        FaceSurface::Sphere { center, radius } if radius > 0.0 => {
            AnalyticSurface::Sphere { center, radius }
        }
        FaceSurface::Torus {
            center,
            axis,
            major,
            minor,
        } if major.abs() > 0.0 && minor > 0.0 => AnalyticSurface::Torus {
            center,
            axis: v3::unit(axis)?,
            major,
            minor,
        },
        _ => return None,
    })
}

/// The closest point of `surface` to `p` (mitcad#5951), as FieldCraft's
/// `AnalyticSurface::project` except for the parts of a cone or a torus it
/// does not reach. A face's cone has both nappes, the radius changing sign
/// at the apex, and a face may lie beyond the apex. FieldCraft's cone is
/// the nappe on the side where the radius grows and puts a point beyond
/// the apex onto the apex itself. Here the nearer of the two nappes is
/// taken. A torus is the tube round its major circle: the closest point
/// lies in `p`'s meridian plane, on the tube's circle round one of the two
/// points where that plane cuts the major circle. FieldCraft takes the
/// circle round the nearer point only. When the tube is wider than the
/// major radius (minor > major, a self-intersecting torus), the circle
/// round the farther point is the torus's inner sheet about the axis, and
/// here the nearer of the two circles' points is taken. Both together are
/// the closest point of every cone and torus. A screw of the mesher's
/// comparison has both: its domed head is on a torus's inner sheet, its
/// rim 3.1 mm off the outer one, and the chamfer under the head and its
/// tip lie beyond their cones' apexes. The vertex snap
/// ([`crate::curved::snap_vertices`]) moved the head's boundary nodes
/// toward the outer sheet, and the mesh held 12.9 % more volume than the
/// body. The checks measured the chamfer's nodes from the cone's apex,
/// 14.1 mm.
pub(crate) fn project(surface: &AnalyticSurface, p: Vec3) -> Option<Vec3> {
    let own = surface.project(p);
    let other = match *surface {
        AnalyticSurface::Cone {
            apex,
            axis,
            half_angle,
        } => AnalyticSurface::Cone {
            apex,
            axis: v3::scale(axis, -1.0),
            half_angle,
        }
        .project(p),
        AnalyticSurface::Torus {
            center,
            axis,
            major,
            minor,
        } => far_tube_point(center, axis, major, minor, p),
        _ => return own,
    };
    match (own, other) {
        (Some(o), Some(q)) => Some(if v3::distance(q, p) < v3::distance(o, p) {
            q
        } else {
            o
        }),
        (o, q) => o.or(q),
    }
}

/// The closest point to `p` of a torus's tube circle round the point of
/// its major circle farther from `p` in `p`'s meridian plane; none on the
/// axis.
fn far_tube_point(center: Vec3, axis: Vec3, major: f64, minor: f64, p: Vec3) -> Option<Vec3> {
    let a = v3::unit(axis)?;
    let d = v3::sub(p, center);
    let r = v3::unit(v3::sub(d, v3::scale(a, v3::dot(d, a))))?;
    let ring = v3::add_scaled(center, r, -major);
    let q = v3::add_scaled(ring, v3::unit(v3::sub(p, ring))?, minor);
    q.iter().all(|c| c.is_finite()).then_some(q)
}

/// The local sizes as FieldCraft's regions.
pub(crate) fn locals(surface: &SurfaceMesh, sizes: &MeshSizes) -> Vec<LocalSize> {
    let t = &surface.triangulation;
    let mut out = Vec::new();
    for local in &sizes.local {
        let size = local.size;
        match &local.region {
            LocalRegion::Faces(faces) => {
                let triangles: Vec<[Vec3; 3]> = (0..t.triangles.len())
                    .filter(|&i| faces.contains(&t.faces[i]))
                    .map(|i| t.corners(i))
                    .collect();
                if !triangles.is_empty() {
                    out.push(LocalSize {
                        region: Region::Triangles(triangles),
                        size,
                    });
                }
            }
            LocalRegion::Segments(segments) => {
                for [a, b] in segments {
                    let lo = [0, 1, 2].map(|k| a[k].min(b[k]) - size / 4.0);
                    let hi = [0, 1, 2].map(|k| a[k].max(b[k]) + size / 4.0);
                    out.push(LocalSize {
                        region: Region::Box { lo, hi },
                        size,
                    });
                }
            }
            LocalRegion::Points(points) => {
                for &center in points {
                    out.push(LocalSize {
                        region: Region::Sphere {
                            center,
                            radius: size / 2.0,
                        },
                        size,
                    });
                }
            }
            LocalRegion::Box { low, high } => {
                out.push(LocalSize {
                    region: Region::Box {
                        lo: *low,
                        hi: *high,
                    },
                    size,
                });
            }
        }
    }
    out
}

/// The defects of a surface FieldCraft refused, in words.
fn defect_words(defects: &Defects) -> String {
    let mut counts: Vec<(&str, usize)> = Vec::new();
    for defect in &defects.listed {
        let words = match defect.kind() {
            "open_edge" => "edges with a triangle on one side only",
            "non_manifold_edge" => "edges shared by more than two triangles",
            "flipped" => "edges whose triangles face opposite ways",
            "non_manifold_vertex" => "points where two sheets of the surface touch",
            "self_intersection" => "triangles that cross each other",
            "degenerate" => "triangles with no area",
            "inverted" => "shells facing the wrong way",
            "flat" => "shells too flat to tell their inside",
            _ => "points or triangles that are not valid",
        };
        match counts.iter_mut().find(|(w, _)| *w == words) {
            Some((_, n)) => *n += 1,
            None => counts.push((words, 1)),
        }
    }
    let mut list: Vec<String> = counts
        .into_iter()
        .map(|(words, n)| format!("{words} ({n})"))
        .collect();
    if defects.total > defects.listed.len() {
        list.push(format!(
            "{} more defects",
            defects.total - defects.listed.len()
        ));
    }
    format!("its surface cannot be meshed: {}", list.join(", "))
}

/// FieldCraft's error in words (its own texts name points and ids).
pub(crate) fn error(e: fieldcraft_mesh::Error) -> MeshError {
    use fieldcraft_mesh::{Error, Kind};
    match e {
        Error::Model(fieldcraft_model::Error::Cancelled) => MeshError::Cancelled,
        Error::Surface(defects) => MeshError::Surface(defect_words(&defects)),
        other => MeshError::Failed(
            match other.kind() {
                Some(Kind::Limit) => {
                    "its mesh would need more elements than the mesher makes: coarser mesh sizes need fewer"
                }
                Some(Kind::Surface) => {
                    "its surface cannot be meshed: it is not closed or crosses itself"
                }
                Some(Kind::Invalid) => "the mesher refused its surface or the mesh sizes",
                Some(Kind::Unsupported) => "the mesher cannot mesh a body of this shape yet",
                _ => "the mesher could not fill its surface with elements",
            }
            .to_owned(),
        ),
    }
}

/// A refusal of the constrained tetrahedralisation in words
/// (mitcad#7364). A limit reached there counts no elements: most often it is
/// that of the points added on the surface's edges, which are long beside a
/// wall much thinner than they are, and a larger element makes them longer.
pub(crate) fn constrained_error(e: fieldcraft_mesh::Error) -> MeshError {
    if !e.is_limit() {
        return error(e);
    }
    MeshError::Failed(
        if matches!(e, fieldcraft_mesh::Error::Measured(..)) {
            "its walls are too thin for the elements these mesh sizes give"
        } else {
            "the mesher could not fill its surface with elements"
        }
        .to_owned(),
    )
}

/// The largest element of a surface's mesh (mm), refused in words when the
/// surface has no extent.
pub(crate) fn global_size(surface: &SurfaceMesh, sizes: &MeshSizes) -> Result<f64, MeshError> {
    let global = sizes.global(surface.triangulation.diagonal());
    if global > 0.0 && global.is_finite() {
        Ok(global)
    } else {
        Err(MeshError::Surface(
            "its surface has no extent to mesh".to_owned(),
        ))
    }
}

/// A surface in FieldCraft's form: the soup in canonical order, its faces'
/// exact surfaces by canonical tag and the boundary the mesher starts from,
/// sized to the field ([`crate::surface_sizing`]), with what the sizing did.
pub(crate) struct Prepared {
    /// The faces' surfaces by their own tags, each cone and torus the sheet
    /// its face lies on ([`crate::sheets::of_faces`], mitcad#5949).
    pub surfaces: Vec<FaceSurface>,
    pub soup: CanonicalSoup,
    pub canonical: Vec<Option<AnalyticSurface>>,
    pub boundary: BoundarySurface,
    pub sizing: SurfaceSizing,
    /// The mesher's settings the surface was sized with, for the volume.
    pub options: QualityOptions,
    /// The boundary as the kernel's triangulation gave it, before the
    /// sizing (the diagnosis reads it when the sized one is refused).
    pub given: BoundarySurface,
    /// How long the sizing took, by its parts (mitcad#5585).
    pub seconds: SizingSeconds,
}

/// The surface in FieldCraft's form at these sizes (see [`Prepared`]): the
/// kernel's triangulation in canonical order, then its edges split to the
/// size field the volume mesher takes from it and flipped inside the
/// faces, so the constrained Delaunay tetrahedralisation starts from
/// triangles of the elements' size instead of the kernel's long, thin ones
/// (mitcad#5585).
pub(crate) fn prepare(surface: &SurfaceMesh, sizes: &MeshSizes) -> Result<Prepared, MeshError> {
    let global = global_size(surface, sizes)?;
    let t = &surface.triangulation;
    let surfaces = crate::sheets::of_faces(surface);
    let analytic: Vec<Option<AnalyticSurface>> = surfaces.iter().map(analytic).collect();
    let soup = CanonicalSoup::new(&t.points, &t.triangles, &t.faces).map_err(error)?;
    let canonical = soup.analytic(&analytic);
    let smooth: Vec<bool> = canonical.iter().map(Option::is_some).collect();
    let given = BoundarySurface::new(
        &soup.positions,
        &soup.triangles,
        &soup.tri_face,
        &SurfaceOptions::default(),
    )
    .map_err(error)?
    .smooth_inside(&smooth);
    progress::stage(STAGE_SURFACE_SIZING, None, "");
    let options = quality_options(surface, sizes, global);
    let tolerance = sizes.surface_tolerance(t.diagonal());
    // The free-form faces' finer reference triangulation, where the sized
    // surface's points on those faces go (`surface_sizing::Work::lift`).
    let free_form = |f: u32| {
        surface
            .surfaces
            .get(f as usize)
            .is_some_and(|s| !s.is_analytic())
    };
    let reference = surface
        .reference
        .as_ref()
        .filter(|_| surface.surfaces.iter().any(|s| !s.is_analytic()))
        .map(|r| Reference::new(r, free_form));
    let onto = |faces: &[u32], p: Vec3| -> Option<Vec3> {
        let reference = reference.as_ref()?;
        let original = |c: u32| soup.faces.get(c as usize).copied();
        match *faces {
            [f] => {
                let f = original(f)?;
                free_form(f).then(|| reference.on_face(f, p)).flatten()
            }
            [f, g] => {
                let (f, g) = (original(f)?, original(g)?);
                (free_form(f) || free_form(g))
                    .then(|| reference.on_edge(f, g, p))
                    .flatten()
            }
            _ => None,
        }
    };
    let (boundary, sizing, seconds) = sized_boundary(
        &given,
        &canonical,
        &smooth,
        &FieldSettings {
            global,
            options: &options,
            hollow: sizes.hollow_arc(),
        },
        &tolerance,
        reference.is_some().then_some(&onto as Onto<'_>),
    )
    .map_err(sizing_error)?;
    Ok(Prepared {
        surfaces,
        soup,
        canonical,
        boundary,
        sizing,
        options,
        given,
        seconds,
    })
}

/// A refusal of the surface's sizing in words: a limit reached there is
/// the check of the sized surface's triangles, not the mesh's elements.
fn sizing_error(e: fieldcraft_mesh::Error) -> MeshError {
    if e.is_limit() {
        MeshError::Failed(
            "its surface, divided to the element sizes, is too large to check: coarser mesh sizes divide it less"
                .to_owned(),
        )
    } else {
        error(e)
    }
}

/// The constrained Delaunay tetrahedralisation of `boundary`, refused with
/// FieldCraft's own error (the diagnosis reads where it stopped). It has no
/// look at a cancel inside (third_party, changed only by an upstream diff),
/// so it runs on a thread of its own that a cancel leaves (mitcad#6426).
pub(crate) fn constrained_of(
    boundary: &BoundarySurface,
    control: &MeshControl,
) -> Result<Result<CdtMesh, fieldcraft_mesh::Error>, MeshError> {
    let boundary = boundary.clone();
    unless_cancelled(control, move || {
        tetrahedralize(
            &boundary,
            &CdtOptions {
                max_tets: 4 * MAX_ELEMENTS,
                ..CdtOptions::default()
            },
        )
    })
}

/// How often the wait of [`unless_cancelled`] looks at the cancel.
const LOOK: std::time::Duration = std::time::Duration::from_millis(50);

/// The stack of its thread, that of FieldCraft's own workers' size or more:
/// a thread's usual one is a fourth of it.
const STACK: usize = 8 << 20;

/// What `work` gives, or [`MeshError::Cancelled`] as soon as the control is
/// cancelled: `work` then goes on to its end on its thread, and what it
/// gives is nobody's.
fn unless_cancelled<T: Send + 'static>(
    control: &MeshControl,
    work: impl FnOnce() -> T + Send + 'static,
) -> Result<T, MeshError> {
    use std::sync::mpsc::{RecvTimeoutError, channel};
    control.check()?;
    let (send, receive) = channel();
    let running = std::thread::Builder::new()
        .name("tetrahedralisation".to_owned())
        .stack_size(STACK)
        .spawn(move || {
            // The receiver may have stopped waiting: nothing to tell then.
            let _ = send.send(work());
        })
        .map_err(|_| {
            MeshError::Failed("the mesher could not fill its surface with elements".to_owned())
        })?;
    loop {
        match receive.recv_timeout(LOOK) {
            Ok(done) => return Ok(done),
            Err(RecvTimeoutError::Timeout) => control.check()?,
            // It panicked: so does the mesher, as if it had run here.
            Err(RecvTimeoutError::Disconnected) => {
                return Err(match running.join() {
                    Err(panic) => std::panic::resume_unwind(panic),
                    Ok(()) => MeshError::Cancelled,
                });
            }
        }
    }
}

/// The thin-wall sizing: an element along a wall is at most this many times
/// the wall's thickness (FieldCraft's `proximity` is its inverse); 0: no
/// thin-wall sizing, the study's sizes alone.
///
/// Off (mitcad#5585). Over the 27 reference bodies that had not meshed, a
/// diagnosis run of each setting gave: at three times the thickness the
/// same bodies meshed as without thin-wall sizing (24 or 25 of 27), but
/// thin plates asked five to seven times the elements (up to 30 times the
/// reference mesher's) and took six times as long; at the thickness itself
/// the field asked up to 40 times the reference mesher's elements. The
/// bodies that still stopped did so at the time limit with the walls
/// playing no part. `MITCAD_MESH_WALL_FACTOR` sets a factor for comparisons.
pub const WALL_FACTOR: f64 = 0.0;

/// The sizing along the body's edges: an element along an edge of the body
/// is at most the edge's length over this many (0: no edge sizing), graded
/// from there at the study's growth, as the reference mesher sizes along
/// every edge (its "segments per edge", 1 by default; mitcad#5948).
///
/// An edge shorter than the study's size is where a wall thinner than the
/// size ends (its rim's short edges), where a small step or a narrow face
/// meets its neighbours, or where a hole is small: without this the field
/// was the study's size there, and the volume mesh filled such a wall with
/// elements whose corners all lay on its two sides, flat elements no node
/// move or flip improves (parts-4dfde390 at 50 mm: 15 138 elements against
/// the reference's 100 794, 38.6 % of them under a radius ratio of 0.3
/// against the reference's 0.07 %). Unlike the thin-wall sizing ([`WALL_FACTOR`]) it refines round the
/// short edges only, not the whole of a thin plate's faces, which is what
/// asked five to seven times the elements of plates (mitcad#5585). The
/// seams of closed faces are not edges between two faces in the
/// triangulation and are not sized. `MITCAD_MESH_EDGE_SEGMENTS` sets
/// another count for comparisons (0 turns it off).
pub const SEGMENTS_PER_EDGE: f64 = 1.0;

/// [`SEGMENTS_PER_EDGE`], or the count `MITCAD_MESH_EDGE_SEGMENTS` gives.
pub(crate) fn edge_segments() -> f64 {
    std::env::var("MITCAD_MESH_EDGE_SEGMENTS")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|f| f.is_finite() && *f >= 0.0)
        .unwrap_or(SEGMENTS_PER_EDGE)
}

/// The local sizes along the body's edges shorter than `global` times
/// `segments` ([`SEGMENTS_PER_EDGE`]): each edge's length over `segments`,
/// at least `floor`, as one ball round each of its segments.
///
/// The body's edges are read from the faces of the triangles: a segment
/// between triangles of two faces lies on an edge between them, and the
/// segments between the same two faces are cut into edges at the points
/// where three or more faces meet (the body's vertices) and where they
/// branch; a closed loop of segments with no such point is one edge.
pub(crate) fn edge_sizes(
    t: &Triangulation,
    global: f64,
    floor: f64,
    segments: f64,
) -> Vec<LocalSize> {
    if !(segments > 0.0 && global > 0.0) {
        return Vec::new();
    }
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    // Each segment's faces, each point's faces.
    let mut sides: BTreeMap<(u32, u32), Vec<u32>> = BTreeMap::new();
    let mut point_faces: Vec<Vec<u32>> = vec![Vec::new(); t.points.len()];
    for (tri, &f) in t.triangles.iter().zip(&t.faces) {
        for k in 0..3 {
            let (a, b) = (tri[k], tri[(k + 1) % 3]);
            sides.entry(key(a, b)).or_default().push(f);
            if let Some(at) = point_faces.get_mut(a as usize)
                && !at.contains(&f)
            {
                at.push(f);
            }
        }
    }
    // The segments between two faces, by the pair.
    let mut by_pair: BTreeMap<(u32, u32), Vec<(u32, u32)>> = BTreeMap::new();
    for (&(a, b), faces) in &sides {
        if let [f, g] = faces[..]
            && f != g
        {
            by_pair.entry(key(f, g)).or_default().push((a, b));
        }
    }
    let corner = |v: u32| point_faces.get(v as usize).is_some_and(|at| at.len() >= 3);
    let point = |v: u32| t.points.get(v as usize).copied().unwrap_or_default();
    let mut out = Vec::new();
    for pair in by_pair.values() {
        let mut next: BTreeMap<u32, Vec<u32>> = BTreeMap::new();
        for &(a, b) in pair {
            next.entry(a).or_default().push(b);
            next.entry(b).or_default().push(a);
        }
        let stop = |v: u32| corner(v) || next.get(&v).is_none_or(|n| n.len() != 2);
        // The edges from the points they end at first, then the closed
        // loops left.
        let starts: Vec<u32> = next
            .keys()
            .copied()
            .filter(|&v| stop(v))
            .chain(next.keys().copied())
            .collect();
        let mut used: BTreeSet<(u32, u32)> = BTreeSet::new();
        for start in starts {
            let Some(around) = next.get(&start) else {
                continue;
            };
            for &first in around {
                if !used.insert(key(start, first)) {
                    continue;
                }
                let mut chain = vec![start, first];
                let (mut previous, mut here) = (start, first);
                while !stop(here) && here != start {
                    let Some(&after) = next
                        .get(&here)
                        .and_then(|n| n.iter().find(|&&n| n != previous))
                    else {
                        break;
                    };
                    if !used.insert(key(here, after)) {
                        break;
                    }
                    (previous, here) = (here, after);
                    chain.push(here);
                }
                let length: f64 = chain
                    .windows(2)
                    .map(|w| v3::distance(point(w[0]), point(w[1])))
                    .sum();
                let size = (length / segments).max(floor);
                if !(length > 0.0 && size < global) {
                    continue;
                }
                for w in chain.windows(2) {
                    let (a, b) = (point(w[0]), point(w[1]));
                    out.push(LocalSize {
                        region: Region::Sphere {
                            center: v3::scale(v3::add(a, b), 0.5),
                            radius: v3::distance(a, b) / 2.0,
                        },
                        size,
                    });
                }
            }
        }
    }
    out
}

/// The sizing of a thin wall's concave faces: an element's edge along a
/// concave face lies at most this share of the wall's thickness off the
/// face (its sagitta `h² / 8r` on a face of radius `r`), so at most
/// `sqrt(8 r · CHORD_FRACTION · t)` long in a wall `t` thick (0: none).
///
/// A straight edge along a concave face cuts through the hollow outside
/// the body. The quadratic elements put its middle node onto the face,
/// into the wall, which turns over the flat elements across a wall thinner
/// than the size: their corners lie on its two sides, and a middle node
/// moved by a large part of their height makes them invalid, so their
/// edges stay straight (mitcad#5951). On a thin-walled body whose concave
/// faces were sized by the study's size and curvature alone, 2 595 of its
/// edges stayed straight, up to 0.068 mm off a wall about 0.86 mm thick at
/// 1.3 mm, and the mesh's volume was 7.1 % above the body's though every
/// node lay on its face (the same shape ten times as large: 7.9 %). With
/// the sagitta at 2 % of the thickness the middle node moves by that much
/// at most, a small part of an element's height across the wall, and what
/// does stay straight adds at most about 1 % of the wall's volume. A
/// convex face needs no such size (its middle nodes move out of the wall)
/// and a thick wall asks for nothing below the study's size.
/// `MITCAD_MESH_CHORD_FRACTION` sets another share for comparisons (0
/// turns it off).
pub const CHORD_FRACTION: f64 = 0.02;

/// [`CHORD_FRACTION`], or the share `MITCAD_MESH_CHORD_FRACTION` gives.
pub(crate) fn chord_fraction() -> f64 {
    std::env::var("MITCAD_MESH_CHORD_FRACTION")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|f| f.is_finite() && *f >= 0.0)
        .unwrap_or(CHORD_FRACTION)
}

/// The smallest turn of the unit normals between two triangles of a face
/// that counts as curvature (a chord of the unit sphere; flat below it).
const MIN_TURN: f64 = 1e-6;

/// The local sizes of thin walls' concave faces ([`CHORD_FRACTION`]): at
/// each point of the kernel's triangulation on a concave face, the size
/// whose sagitta on the face's radius there is `fraction` of the wall's
/// thickness, at least `floor`, as a small ball round the point; none
/// where that is not below `global`.
///
/// A face is concave across an edge between two of its triangles where
/// each bends towards the other's outward side; its radius there is its
/// exact surface's where it is analytic, else the turn of the normals over
/// the distance between the triangles' centroids (as FieldCraft estimates
/// curvature). The thickness is the distance to the nearest triangle facing
/// the point from across the solid ([`Walls`]).
///
/// The curvature already asks for `arc` times the radius on every curved
/// face (`arc`: the study's angle of an element, radians), so a wall thicker
/// than `arc² r / (8 · fraction)` (0.96 r at the defaults) asks for nothing
/// more here: its thickness is not looked for beyond that, which on a thick
/// body took a search through most of its surface for every point
/// (mitcad#5585), and it gets no local size of its own.
pub(crate) fn chord_sizes(
    surface: &SurfaceMesh,
    global: f64,
    floor: f64,
    arc: f64,
    fraction: f64,
) -> Vec<LocalSize> {
    if !(fraction > 0.0 && global > 0.0) {
        return Vec::new();
    }
    let t = &surface.triangulation;
    let analytic: Vec<Option<AnalyticSurface>> = surface.surfaces.iter().map(analytic).collect();
    // The same surface the sizing starts from (`prepare`); a surface that
    // cannot be read is refused there.
    let Ok(soup) = CanonicalSoup::new(&t.points, &t.triangles, &t.faces) else {
        return Vec::new();
    };
    let canonical = soup.analytic(&analytic);
    let Ok(given) = BoundarySurface::new(
        &soup.positions,
        &soup.triangles,
        &soup.tri_face,
        &SurfaceOptions::default(),
    ) else {
        return Vec::new();
    };
    let points = given.points();
    let triangles = given.triangles();
    let faces = given.tri_face();
    let point = |v: u32| points.get(v as usize).copied().unwrap_or_default();
    let normal = |tri: &[u32; 3]| {
        let [a, b, c] = tri.map(point);
        v3::unit(v3::cross(v3::sub(b, a), v3::sub(c, a)))
    };
    let centroid = |tri: &[u32; 3]| {
        v3::scale(
            v3::add(v3::add(point(tri[0]), point(tri[1])), point(tri[2])),
            1.0 / 3.0,
        )
    };
    // The smallest concave radius at each point.
    let mut concave = vec![f64::INFINITY; points.len()];
    for (i, (tri, around)) in triangles.iter().zip(given.neighbors()).enumerate() {
        let face = faces.get(i).copied().unwrap_or(u32::MAX);
        let Some(n) = normal(tri) else { continue };
        for (e, &j) in around.iter().enumerate() {
            if j as usize <= i || faces.get(j as usize) != Some(&face) {
                continue;
            }
            let Some(other) = triangles.get(j as usize) else {
                continue;
            };
            let Some(m) = normal(other) else { continue };
            let d = v3::sub(centroid(other), centroid(tri));
            let turn = v3::norm(v3::sub(n, m));
            let apart = v3::norm(d);
            // Each bends towards the other's outward side: d·n > 0 and
            // (-d)·m > 0, together d·(n - m) > 0.
            if !(turn > MIN_TURN && apart > 0.0 && v3::dot(d, v3::sub(n, m)) > 0.0) {
                continue;
            }
            let (a, b) = (tri[e], tri[(e + 1) % 3]);
            let middle = v3::scale(v3::add(point(a), point(b)), 0.5);
            let radius = match canonical.get(face as usize).copied().flatten() {
                Some(exact) => exact.radius_at(middle),
                None => apart / turn,
            };
            for v in [a, b] {
                if let Some(r) = concave.get_mut(v as usize) {
                    *r = r.min(radius);
                }
            }
        }
    }
    if concave.iter().all(|r| !r.is_finite()) {
        return Vec::new();
    }
    let walls = Walls::new(points, triangles);
    let mut out = Vec::new();
    for (v, &r) in concave.iter().enumerate() {
        if !(r.is_finite() && r > 0.0) {
            continue;
        }
        // The size without this one, which it has to be below to matter.
        let asked = global.min((arc * r).max(floor));
        let reach = asked * asked / (8.0 * r * fraction);
        let Some(wall) = walls.thickness(v as u32, reach) else {
            continue;
        };
        let size = (8.0 * r * fraction * wall).sqrt().max(floor);
        if size < asked {
            out.push(LocalSize {
                region: Region::Sphere {
                    center: point(v as u32),
                    // A point; FieldCraft's local regions are balls of
                    // some radius.
                    radius: 1e-3 * size,
                },
                size,
            });
        }
    }
    out
}

/// The improvement's vertex insertions per tetrahedron of the constrained
/// tetrahedralisation, at least [`MIN_INSERTIONS`] and at most FieldCraft's
/// own cap: a work limit in proportion to the body instead of FieldCraft's
/// 50 000 for every body, which a small body with flat elements it cannot
/// improve (across a thin wall) spent minutes on (mitcad#5585). An
/// insertion is kept only when it improves the worst element round it, so
/// a body with few bad elements uses few. `MITCAD_MESH_INSERTIONS` sets
/// another budget for comparisons.
pub const INSERTIONS_PER_TET: f64 = 0.5;

/// The fewest insertions the improvement may make ([`INSERTIONS_PER_TET`]).
pub const MIN_INSERTIONS: usize = 1_000;

/// [`WALL_FACTOR`], or the one `MITCAD_MESH_WALL_FACTOR` gives.
fn wall_factor() -> f64 {
    std::env::var("MITCAD_MESH_WALL_FACTOR")
        .ok()
        .and_then(|s| s.trim().parse::<f64>().ok())
        .filter(|f| f.is_finite() && *f >= 0.0)
        .unwrap_or(WALL_FACTOR)
}

/// The improvement's insertion budget for a constrained tetrahedralisation
/// of `constrained` tetrahedra ([`INSERTIONS_PER_TET`]).
pub(crate) fn insertion_budget(constrained: usize) -> usize {
    let cap = fieldcraft_mesh::tet::improve::ImproveOptions::default().max_insertions;
    if let Some(given) = std::env::var("MITCAD_MESH_INSERTIONS")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
    {
        return given;
    }
    ((constrained as f64 * INSERTIONS_PER_TET) as usize).clamp(MIN_INSERTIONS.min(cap), cap)
}

/// The improvement's most passes: FieldCraft's own (10 in the vendored
/// copy), or the number `MITCAD_MESH_IMPROVE_PASSES` gives, for comparisons
/// (mitcad#5842): FieldCraft's later versions let the schedule end by its
/// own rule (three passes without progress), the pass cap only a bound on
/// the work (200), which a run of the reference bodies can try with 200
/// here before the vendored copy changes.
pub(crate) fn improve_passes() -> usize {
    std::env::var("MITCAD_MESH_IMPROVE_PASSES")
        .ok()
        .and_then(|s| s.trim().parse::<usize>().ok())
        .filter(|n| *n > 0)
        .unwrap_or_else(|| fieldcraft_mesh::tet::improve::ImproveOptions::default().max_passes)
}

/// FieldCraft's settings for a surface's mesh at these sizes: the same for
/// the mesh and for its diagnosis ([`crate::diagnosis`]).
///
/// The size field is the study's settings (the largest and smallest size,
/// curvature, growth and local sizes), then the sizes along the body's
/// short edges ([`SEGMENTS_PER_EDGE`], after the study's local sizes in
/// `locals`, mitcad#5948) and on thin walls' concave faces
/// ([`CHORD_FRACTION`], mitcad#5951); the thin-wall sizing ([`WALL_FACTOR`]) is off
/// unless `MITCAD_MESH_WALL_FACTOR` sets it (mitcad#5585).
pub(crate) fn quality_options(
    surface: &SurfaceMesh,
    sizes: &MeshSizes,
    global: f64,
) -> QualityOptions {
    let diagonal = surface.triangulation.diagonal();
    let min_size = sizes.min_fraction(diagonal);
    let mut locals = locals(surface, sizes);
    // A finer mesh divides the short edges as well, and its chords' sagitta,
    // which goes with the square of their length (mitcad#sim-mend-mesh).
    let refined = sizes.refined;
    locals.extend(edge_sizes(
        &surface.triangulation,
        global,
        min_size * global,
        edge_segments() / refined,
    ));
    locals.extend(chord_sizes(
        surface,
        global,
        min_size * global,
        sizes.arc(),
        chord_fraction() * refined * refined,
    ));
    QualityOptions {
        size: Some(global),
        curvature_angle: sizes.arc(),
        grading: (sizes.growth - 1.0).max(0.05),
        min_size,
        order: Order::Quadratic,
        max_tets: MAX_ELEMENTS,
        locals,
        proximity: match wall_factor() {
            f if f > 0.0 => 1.0 / f,
            _ => 0.0,
        },
        ..QualityOptions::default()
    }
}

/// A step of a meshing run, for an observer ([`mesh_observed`]).
pub(crate) enum Step<'a> {
    /// What sizing the surface to the field did, and how long its parts
    /// took.
    Sized(&'a SurfaceSizing, &'a SizingSeconds),
    /// The constrained Delaunay tetrahedralisation the refinement starts
    /// from, with the prepared surface it was made of (its Steiner points'
    /// segments are that surface's edges, mitcad#5558).
    Constrained(&'a CdtMesh, &'a Prepared),
    /// FieldCraft's quality mesh, its faces' tags the surface's own again,
    /// with the sized surface and the exact surfaces it was made of (the
    /// diagnosis rebuilds the size field from them instead of sizing the
    /// surface a second time, mitcad#5585).
    Meshed(
        &'a QualityMesh,
        &'a BoundarySurface,
        &'a [Option<AnalyticSurface>],
    ),
    /// FieldCraft refused the tetrahedralisation or the quality mesh: its
    /// own error, which names the count, the facet or the segment a limit
    /// was reached at, where the words the mesh's refusal gives
    /// ([`error`]) do not (mitcad#5585).
    Refused(&'a fieldcraft_mesh::Error),
}

/// FieldCraft's mesh of a surface, each step shown to `observe` as it is
/// made, the stages named in the control's progress as they start (the
/// diagnosis reads them, [`crate::diagnosis::run_report`]).
pub(crate) fn mesh_observed(
    surface: &SurfaceMesh,
    sizes: &MeshSizes,
    control: &MeshControl,
    observe: &mut dyn FnMut(Step<'_>),
) -> Result<VolumeMesh, MeshError> {
    control.check()?;
    let global = global_size(surface, sizes)?;
    control.scoped(|| {
        stages::begin();
        progress::stage(STAGE_SURFACE, None, "");
        let prepared = prepare(surface, sizes)?;
        // Each stage looks at the cancel at its end too (mitcad#6426).
        control.check()?;
        stages::mark("surface-sized");
        observe(Step::Sized(&prepared.sizing, &prepared.seconds));
        progress::stage(STAGE_CONSTRAINED, None, "");
        let cdt = constrained_of(&prepared.boundary, control)?.map_err(|e| {
            observe(Step::Refused(&e));
            constrained_error(e)
        })?;
        control.check()?;
        stages::mark("constrained-tetrahedra");
        observe(Step::Constrained(&cdt, &prepared));
        let unrelaxed = prepared.sizing.unrelaxed;
        let Prepared {
            surfaces,
            soup,
            canonical,
            boundary,
            mut options,
            ..
        } = prepared;
        options.improve_options.max_insertions = insertion_budget(cdt.tets.len());
        options.improve_options.max_passes = improve_passes();
        progress::stage(STAGE_SIZES, None, "");
        // One exact surface per face: kept for the step below.
        let exact = canonical.clone();
        let mut mesh = crate::quality::quality_mesh(
            &boundary,
            &cdt,
            canonical,
            global,
            &options,
            sizes.hollow_arc(),
        )
        .map_err(|e| {
            observe(Step::Refused(&e));
            error(e)
        })?;
        control.check()?;
        stages::mark("volume-mesh");
        soup.restore_tags(&mut mesh);
        observe(Step::Meshed(&mesh, &boundary, &exact));
        progress::stage(STAGE_ELEMENTS, None, "");
        if mesh.kind != ElementKind::Tet10 {
            return Err(MeshError::Failed(
                "the mesher made other elements than quadratic tetrahedra".to_owned(),
            ));
        }
        let mut elements = Vec::with_capacity(mesh.elements.len());
        for element in &mesh.elements {
            let nodes: Vec<usize> = element.iter().map(|&n| n as usize).collect();
            let nodes: [usize; 10] = nodes.try_into().map_err(|_| {
                MeshError::Failed("the mesher made an element without ten nodes".to_owned())
            })?;
            elements.push(nodes);
        }
        let boundary = mesh
            .boundary
            .iter()
            .map(|b| BoundaryTriangle {
                element: b.tet as usize,
                local: usize::from(b.opposite),
                face: b.face,
            })
            .collect();
        let report = &mesh.report;
        let mut volume = VolumeMesh {
            nodes: mesh.points.clone(),
            elements,
            boundary,
            size: report.size,
            straightened: report.straightened,
            unsnapped: report.unsnapped,
            notes: report.stopped.clone(),
        };
        // Whether the remeshed surface was used, for the comparison's notes
        // (mitcad#5951).
        if unrelaxed {
            volume.notes.push(UNRELAXED_NOTE.to_owned());
        }
        // The free-form faces' reference triangulation, on which their hollows
        // are found and their nodes move (mitcad#5949).
        let reference = surface
            .reference
            .as_ref()
            .filter(|_| surface.surfaces.iter().any(|s| !s.is_analytic()))
            .map(|r| {
                Reference::new(r, |f: u32| {
                    surface
                        .surfaces
                        .get(f as usize)
                        .is_some_and(|s| !s.is_analytic())
                })
            });
        // The boundary nodes the volume mesher's guarded snap left on the
        // chords of thin walls' concave faces, onto their surfaces
        // (mitcad#5951, [`crate::curved::snap_vertices`]), and the ones its
        // refinement put on the chords of free-form faces, which it does not
        // move, onto the triangulation (mitcad#5949).
        control.check()?;
        let onto = crate::onto::Onto::new(&surfaces, reference.as_ref());
        volume.unsnapped =
            crate::curved::snap_vertices(&mut volume, &onto, crate::curved::SNAP_RATIO_FLOOR)?;
        stages::mark("nodes-onto-their-surfaces");
        // The edges the improvement left across a whole bend or fillet,
        // split at its surface (mitcad#5951, [`crate::chords`]), and the
        // elements in the hollows of concave faces taken out (mitcad#5949,
        // [`crate::hollows`]).
        let smallest = sizes.min_fraction(surface.triangulation.diagonal()) * global;
        crate::chords::split_long(
            &mut volume,
            &surfaces,
            reference.as_ref(),
            sizes.arc(),
            Shortest {
                half: crate::surface_sizing::COLLAPSE * smallest,
                hollow: sizes.hollow_arc().map(|arc| HollowSplits {
                    arc: crate::surface_sizing::COLLAPSE * arc,
                    half: crate::surface_sizing::COLLAPSE * OWN_SMALLEST * global,
                }),
            },
            control,
        )?;
        stages::mark("edges-across-bends");
        crate::optimize::improve(&mut volume, &surfaces, reference.as_ref(), control)?;
        Ok(volume)
    })
}

/// The stages [`mesh_observed`] names itself, around FieldCraft's own
/// ("Refinement round", "Improvement pass", "Snapping to the geometry").
pub(crate) const STAGE_SURFACE: &str = "Surface";
pub(crate) const STAGE_SURFACE_SIZING: &str = "Surface sized to the field";
pub(crate) const STAGE_CONSTRAINED: &str = "Constrained Delaunay";
pub(crate) const STAGE_SIZES: &str = "Size field and coarsening";
pub(crate) const STAGE_ELEMENTS: &str = "Elements";

/// The step a stage's name stands for; the mesher starts without a name.
pub(crate) fn step_of(stage: &str) -> Option<MeshStep> {
    Some(match stage {
        "" | STAGE_SURFACE => MeshStep::Surface,
        STAGE_SURFACE_SIZING => MeshStep::SurfaceSizing,
        STAGE_CONSTRAINED => MeshStep::Fill,
        STAGE_SIZES => MeshStep::Sizing,
        "Refinement round" => MeshStep::Refine,
        "Improvement pass" => MeshStep::Improve,
        "Snapping to the geometry" => MeshStep::Fit,
        STAGE_ELEMENTS => MeshStep::Smooth,
        _ => return None,
    })
}

impl VolumeMesher for FieldCraftMesher {
    fn mesh(
        &self,
        surface: &SurfaceMesh,
        sizes: &MeshSizes,
        control: &MeshControl,
    ) -> Result<VolumeMesh, MeshError> {
        mesh_observed(surface, sizes, control, &mut |_| {})
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The points a tetrahedralisation may add are no count of elements, and
    /// no refusal names the Element Size, which may not be what drives the
    /// mesh (mitcad#7364: 500 mm was set).
    #[test]
    fn a_refusal_names_what_was_too_much() {
        use fieldcraft_mesh::{Error, message::Message};
        let points = || Error::limit(Message(Vec::new()));
        let count = || Error::Limit("more than 10 tetrahedra".to_owned());
        let said = |e: MeshError| e.to_string();
        assert!(said(constrained_error(points())).starts_with("its walls are too thin"));
        assert!(said(constrained_error(count())).starts_with("the mesher could not fill"));
        assert!(said(error(count())).contains("more elements than the mesher makes"));
        for e in [
            constrained_error(points()),
            error(count()),
            sizing_error(count()),
        ] {
            assert!(!said(e.clone()).contains("element size meshes"), "{e}");
        }
    }

    /// A box from the origin to `size`, two triangles a side, faces 0 to 5.
    fn box_triangulation(size: [f64; 3]) -> Triangulation {
        let [l, w, h] = size;
        let points = vec![
            [0.0, 0.0, 0.0],
            [l, 0.0, 0.0],
            [l, w, 0.0],
            [0.0, w, 0.0],
            [0.0, 0.0, h],
            [l, 0.0, h],
            [l, w, h],
            [0.0, w, h],
        ];
        let quads: [[u32; 4]; 6] = [
            [0, 3, 2, 1],
            [4, 5, 6, 7],
            [0, 1, 5, 4],
            [2, 3, 7, 6],
            [1, 2, 6, 5],
            [0, 4, 7, 3],
        ];
        let mut triangles = Vec::new();
        let mut faces = Vec::new();
        for (f, [a, b, c, d]) in quads.into_iter().enumerate() {
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
            faces.extend([f as u32, f as u32]);
        }
        Triangulation {
            points,
            triangles,
            faces,
        }
    }

    /// One body's meshing says where it is all the way (mitcad#6747): read
    /// on the mesher's own thread as it passes from stage to stage.
    #[test]
    fn a_meshing_tells_each_of_its_steps() {
        let (low, high) = ([0.0; 3], [10.0; 3]);
        let planes = [
            (low, [0.0, 0.0, -1.0]),
            (high, [0.0, 0.0, 1.0]),
            (low, [0.0, -1.0, 0.0]),
            (high, [0.0, 1.0, 0.0]),
            (high, [1.0, 0.0, 0.0]),
            (low, [-1.0, 0.0, 0.0]),
        ];
        let surface = SurfaceMesh {
            triangulation: box_triangulation([10.0; 3]),
            surfaces: planes
                .map(|(point, normal)| FaceSurface::Plane { point, normal })
                .to_vec(),
            reference: None,
            volume: Some(1000.0),
        };
        let sizes = MeshSizes {
            max_size: Some(3.0),
            ..MeshSizes::default()
        };
        let control = MeshControl::new();
        assert_eq!(control.step(), Some((MeshStep::Surface, 0)));
        let mut seen = Vec::new();
        mesh_observed(&surface, &sizes, &control, &mut |_| {
            seen.push(control.step().expect("a step of the mesher's").0);
        })
        .expect("meshes");
        assert_eq!(
            seen,
            [MeshStep::SurfaceSizing, MeshStep::Fill, MeshStep::Fit]
        );
        let (step, round) = control.step().expect("a step");
        assert_eq!(step, MeshStep::Smooth);
        assert!(round >= 3, "the rounds are counted: {round}");
        assert_eq!(step_of("Refinement round"), Some(MeshStep::Refine));
        assert_eq!(step_of("Improvement pass"), Some(MeshStep::Improve));
        assert_eq!(step_of("another stage"), None);
    }

    #[test]
    fn a_thin_plate_is_sized_along_its_short_edges_only() {
        // 20 x 20 x 1 at 4 mm: the four 1 mm edges across the plate ask
        // for 1 mm, the eight 20 mm edges and the faces for nothing.
        let plate = box_triangulation([20.0, 20.0, 1.0]);
        let sizes = edge_sizes(&plate, 4.0, 0.08, 1.0);
        assert_eq!(sizes.len(), 4, "{sizes:?}");
        for local in &sizes {
            assert!((local.size - 1.0).abs() < 1e-12, "{local:?}");
            let Region::Sphere { center, radius } = local.region else {
                panic!("a ball round the edge: {local:?}");
            };
            assert!((center[2] - 0.5).abs() < 1e-12, "{local:?}");
            assert!((radius - 0.5).abs() < 1e-12, "{local:?}");
        }
        // Two segments per edge: half the size; none at 0.
        assert!(
            edge_sizes(&plate, 4.0, 0.08, 2.0)
                .iter()
                .all(|l| (l.size - 0.5).abs() < 1e-12)
        );
        assert!(edge_sizes(&plate, 4.0, 0.08, 0.0).is_empty());
        // Never below the floor; a block with no edge below the size asks
        // for nothing.
        assert!(
            edge_sizes(&plate, 4.0, 2.0, 1.0)
                .iter()
                .all(|l| (l.size - 2.0).abs() < 1e-12)
        );
        assert!(edge_sizes(&box_triangulation([10.0; 3]), 4.0, 0.08, 1.0).is_empty());
    }

    /// Refined four times by 0.7 (mitcad#sim-mend-mesh), a plate of 400 x 40
    /// x 5 mm asks along its 5 mm edges for 5, 3.5, 2.45 and 1.715 mm; its
    /// largest element is 20.1 mm and falls with them. A tube 1 mm thick
    /// round a bore of 10 mm asks for sqrt(8 · 10 · 0.02 · 1) = 1.265 mm on
    /// the bore, then 0.7 of it.
    #[test]
    fn a_finer_mesh_is_finer_at_short_edges_and_in_thin_tubes() {
        let surface = SurfaceMesh {
            triangulation: box_triangulation([400.0, 40.0, 5.0]),
            surfaces: vec![FaceSurface::Other; 6],
            reference: None,
            volume: None,
        };
        let bore = tube(10.0, 11.0, 20.0, 96);
        let smallest = |surface: &SurfaceMesh, sizes: &MeshSizes| {
            let global = sizes.global(surface.triangulation.diagonal());
            quality_options(surface, sizes, global)
                .locals
                .iter()
                .map(|l| l.size)
                .fold(f64::INFINITY, f64::min)
        };
        let mut plate = MeshSizes::default();
        let mut thin = MeshSizes {
            max_size: Some(3.0),
            ..MeshSizes::default()
        };
        for step in 0..4 {
            let factor = 0.7f64.powi(step);
            let edge = smallest(&surface, &plate);
            assert!((edge - 5.0 * factor).abs() < 1e-9, "{step}: {edge}");
            let chord = smallest(&bore, &thin);
            let expected = 1.6f64.sqrt() * factor;
            assert!(
                (chord - expected).abs() < 0.01 * expected,
                "{step}: {chord}"
            );
            plate = plate.finer(0.7, surface.triangulation.diagonal());
            thin = thin.finer(0.7, bore.triangulation.diagonal());
        }
    }

    /// A tube along z from 0 to `length`, `segments` facets round: its
    /// outer cylinder face 0, its inner (concave) one 1, its ends 2 and 3.
    fn tube(inner: f64, outer: f64, length: f64, segments: u32) -> SurfaceMesh {
        let n = segments;
        let mut points = Vec::new();
        for (radius, z) in [(outer, 0.0), (outer, length), (inner, 0.0), (inner, length)] {
            for i in 0..n {
                let angle = std::f64::consts::TAU * f64::from(i) / f64::from(n);
                points.push([radius * angle.cos(), radius * angle.sin(), z]);
            }
        }
        let (o0, o1, i0, i1) = (
            |k: u32| k % n,
            |k: u32| n + k % n,
            |k: u32| 2 * n + k % n,
            |k: u32| 3 * n + k % n,
        );
        let mut triangles = Vec::new();
        let mut faces = Vec::new();
        for k in 0..n {
            let quads = [
                (0, [o0(k), o0(k + 1), o1(k + 1), o1(k)]),
                (1, [i0(k), i1(k), i1(k + 1), i0(k + 1)]),
                (2, [o0(k), i0(k), i0(k + 1), o0(k + 1)]),
                (3, [o1(k), o1(k + 1), i1(k + 1), i1(k)]),
            ];
            for (f, [a, b, c, d]) in quads {
                triangles.extend([[a, b, c], [a, c, d]]);
                faces.extend([f, f]);
            }
        }
        let cylinder = |radius| FaceSurface::Cylinder {
            origin: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            radius,
        };
        SurfaceMesh {
            triangulation: Triangulation {
                points,
                triangles,
                faces,
            },
            surfaces: vec![
                cylinder(outer),
                cylinder(inner),
                FaceSurface::Plane {
                    point: [0.0; 3],
                    normal: [0.0, 0.0, -1.0],
                },
                FaceSurface::Plane {
                    point: [0.0, 0.0, length],
                    normal: [0.0, 0.0, 1.0],
                },
            ],
            reference: None,
            volume: None,
        }
    }

    /// An element's arc at four elements per quarter turn.
    const ARC: f64 = std::f64::consts::FRAC_PI_8;

    #[test]
    fn a_thin_walls_concave_face_is_sized_to_its_chords() {
        // A tube 0.8 mm thick round a 3 mm bore at 1.3 mm: the bore's points
        // ask for sqrt(8 · 3 · 0.02 · 0.8) = 0.62 mm, so that an edge along
        // it lies at most 0.016 mm off it; the convex outside and the flat
        // ends ask for nothing.
        let thin = tube(3.0, 3.8, 10.0, 48);
        assert!(thin.check().is_ok(), "{:?}", thin.check());
        let sizes = chord_sizes(&thin, 1.3, 0.01, ARC, 0.02);
        assert_eq!(sizes.len(), 96, "every point of the bore: {sizes:?}");
        let expected = (8.0_f64 * 3.0 * 0.02 * 0.8).sqrt();
        for local in &sizes {
            assert!((local.size - expected).abs() < 0.01 * expected, "{local:?}");
            let Region::Sphere { center, radius } = local.region else {
                panic!("a ball round the point: {local:?}");
            };
            assert!((center[0].hypot(center[1]) - 3.0).abs() < 1e-9, "{local:?}");
            assert!(radius > 0.0 && radius < 0.01, "{local:?}");
        }
        // Never below the floor; none when turned off.
        assert!(
            chord_sizes(&thin, 1.3, 0.7, ARC, 0.02)
                .iter()
                .all(|l| (l.size - 0.7).abs() < 1e-12)
        );
        assert!(chord_sizes(&thin, 1.3, 0.01, ARC, 0.0).is_empty());
        // A wall 10 mm thick: sqrt(8 · 3 · 0.02 · 10) = 2.2 mm, above the
        // size.
        assert!(chord_sizes(&tube(3.0, 13.0, 10.0, 48), 1.3, 0.01, ARC, 0.02).is_empty());
        // A wall 3 mm thick round a 2 mm bore: sqrt(8 · 2 · 0.02 · 3) =
        // 0.98 mm, below the size but above the 0.79 mm the bore's
        // curvature asks for already.
        assert!(chord_sizes(&tube(2.0, 5.0, 10.0, 48), 1.3, 0.01, ARC, 0.02).is_empty());
    }

    /// A bore of 2 mm radius on elements of 12 mm, 4 mm the smallest: three
    /// elements per 90° ask for 1.05 mm there, where the smallest element
    /// alone left three edges round it (mitcad#6764). A study that asks for
    /// two per 90° itself, and the outside of the tube, keep the 4 mm, and
    /// the mesher's own smallest element (0.24 mm) asks for nothing more.
    #[test]
    fn a_hole_smaller_than_the_smallest_element_keeps_its_arc() {
        let surface = tube(2.0, 30.0, 20.0, 48);
        let size = |sizes: &MeshSizes, p: Vec3| {
            let prepared = prepare(&surface, sizes).expect("a sized surface");
            let geometry = fieldcraft_mesh::tet::geometry::Tessellation::new(
                &prepared.boundary,
                prepared.canonical.clone(),
            );
            let settings = FieldSettings {
                global: sizes.global(100.0),
                options: &prepared.options,
                hollow: sizes.hollow_arc(),
            };
            let field = crate::field::size_field(&prepared.boundary, &geometry, &settings);
            fieldcraft_mesh::size::SizeField::size(&field, p)
        };
        let coarse = MeshSizes {
            max_size: Some(12.0),
            min_size: Some(4.0),
            ..MeshSizes::default()
        };
        let (bore, rim) = ([2.0, 0.0, 10.0], [2.0, 0.0, 0.0]);
        let asked = 2.0 * std::f64::consts::FRAC_PI_6;
        for p in [bore, rim] {
            let h = size(&coarse, p);
            assert!((h - asked).abs() < 0.1, "{h} at {p:?}");
            // A mesh finer by 0.7 is finer by 0.7 there as well.
            let finer = size(&coarse.finer(0.7, 100.0), p);
            assert!((finer - 0.7 * asked).abs() < 0.07, "{finer} at {p:?}");
        }
        let few = MeshSizes {
            curvature: 2.0,
            ..coarse.clone()
        };
        let h = size(&few, bore);
        assert!(h >= 4.0 - 1e-9, "{h}");
        let own = MeshSizes {
            min_size: None,
            ..coarse
        };
        let h = size(&own, bore);
        assert!((h - 2.0 * ARC).abs() < 0.05, "{h}");
    }

    #[test]
    fn a_point_beyond_a_cones_apex_or_on_a_torus_inner_sheet_projects_onto_itself() {
        let close = |a: Vec3, b: Vec3| v3::distance(a, b) < 1e-9;
        // A 45° cone from the origin, growing along +z: (10, 0, -10) lies on
        // the nappe beyond the apex. FieldCraft's projection gives the apex,
        // 14.1 mm away; the closest point is the point itself.
        let cone = AnalyticSurface::Cone {
            apex: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            half_angle: std::f64::consts::FRAC_PI_4,
        };
        let beyond = [10.0, 0.0, -10.0];
        let apex = cone.project(beyond).expect("FieldCraft's projection");
        assert!(
            (v3::distance(apex, beyond) - 200.0_f64.sqrt()).abs() < 1e-9,
            "{apex:?}"
        );
        assert!(close(project(&cone, beyond).unwrap(), beyond));
        // On the growing nappe as before.
        let onto = project(&cone, [3.0, 0.0, 5.0]).unwrap();
        assert!(close(onto, [4.0, 0.0, 4.0]), "{onto:?}");
        // A self-intersecting torus (minor 54.87 > major 8.25), a domed
        // face's rim on its inner sheet: 3.09 mm off the outer sheet, which
        // FieldCraft's projection gives.
        let (major, minor) = (8.25, 54.873718663856_f64);
        let dome = AnalyticSurface::Torus {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            major,
            minor,
        };
        let h = -(minor * minor - (10.0 + major) * (10.0 + major)).sqrt();
        let rim = [10.0, 0.0, h];
        let outer = dome.project(rim).expect("FieldCraft's projection");
        assert!(v3::distance(outer, rim) > 3.0, "{outer:?}");
        assert!(close(project(&dome, rim).unwrap(), rim));
        // A point just off the inner sheet goes onto it.
        let off = project(&dome, [10.0, 0.0, h + 0.1]).unwrap();
        assert!(
            ((off[0] + major).hypot(off[2]) - minor).abs() < 1e-9,
            "{off:?}"
        );
        // An ordinary torus as before.
        let ring = AnalyticSurface::Torus {
            center: [0.0; 3],
            axis: [0.0, 0.0, 1.0],
            major: 5.0,
            minor: 1.0,
        };
        assert!(close(
            project(&ring, [6.5, 0.0, 0.0]).unwrap(),
            [6.0, 0.0, 0.0]
        ));
        assert!(close(
            project(&ring, [3.5, 0.0, 0.0]).unwrap(),
            [4.0, 0.0, 0.0]
        ));
    }

    /// What cannot look at a cancel itself is left when the cancel comes
    /// (mitcad#6426), and gives what it makes otherwise.
    #[test]
    fn a_cancel_leaves_work_that_does_not_stop() {
        use std::time::{Duration, Instant};
        let control = MeshControl::new();
        assert_eq!(unless_cancelled(&control, || 7), Ok(7));
        // Goes on until the test lets it end.
        let (end, ended) = std::sync::mpsc::channel::<()>();
        let (began, running) = std::sync::mpsc::channel::<()>();
        let shared = &control;
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let _ = running.recv();
                shared.cancel();
            });
            let since = Instant::now();
            let left = unless_cancelled(shared, move || {
                let _ = began.send(());
                let _ = ended.recv_timeout(Duration::from_secs(20));
            });
            assert_eq!(left, Err(MeshError::Cancelled));
            assert!(since.elapsed() < Duration::from_secs(2));
        });
        drop(end);
        assert_eq!(unless_cancelled(&control, || 7), Err(MeshError::Cancelled));
    }
}
