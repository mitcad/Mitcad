// SPDX-License-Identifier: MIT
//! The analysis mesher's diagnosis (mitcad#5585): for a body whose mesh has
//! far more elements than a reference mesher's at the same largest size,
//! or takes long, where the size field asks for elements below the largest
//! size and how many elements that makes, and what a meshing run did stage
//! by stage.
//!
//! [`size_report`] reads the size field the mesher uses
//! (`crate::field`, with the mesh's own settings,
//! [`crate::fieldcraft::quality_options`]) without meshing: its sources
//! apart (the curvature of the faces' exact surfaces, the curvature
//! estimated from the free-form faces' triangles, thin walls (none: the
//! mesh's settings leave thin-wall sizing off), local sizes, the edges of
//! the body shorter than the size), the faces whose points ask for the
//! smallest sizes, and each
//! field's element count: the integral of 6√2 / h³ (regular tetrahedra of
//! the field's size h) over the body's constrained Delaunay tetrahedra,
//! each bisected until it is no longer than twice the size there. From the
//! whole field's count, the sized surface's triangles (all there is in a wall
//! thinner than its elements) and the faces narrower than their elements it
//! says about how many elements the mesh will have ([`SizeReport::expected`]).
//!
//! [`run_report`] meshes the body as [`crate::mesh_body`] does, under a
//! time limit, and says how long each stage took (read from the mesher's
//! progress every few milliseconds), the tetrahedra the refinement started
//! from, the refinement and improvement counts, and how the elements'
//! sizes compare with the field's (an element's mean edge over the field's
//! size at its centroid): where the mesh is finer than the field asks.
//!
//! Since mitcad#5558 the run also says where the constrained Delaunay
//! tetrahedralisation added points on the surface's edges (its Steiner
//! points, by face: on edges inside a face or along its border), the
//! elements' worst quality stage by stage (the tetrahedralisation, each
//! improvement pass, the mesh made) and the worst elements of the mesh with
//! where they lie (how many of their faces and corners are on the boundary,
//! the body's faces their corners are on, their shortest edge over their
//! longest and their size against the field): where the mesh first gets
//! worse than the reference mesher's.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use fieldcraft_mesh::cdt::TetMesh as CdtMesh;
use fieldcraft_mesh::size::{LocalSize, SizeField};
use fieldcraft_mesh::surface::BoundarySurface;
use fieldcraft_mesh::tet::geometry::{AnalyticSurface, Tessellation};
use fieldcraft_mesh::tet::measure;
use fieldcraft_mesh::tet::refine::RefineOptions;
use fieldcraft_mesh::tet::{QualityMesh, QualityOptions};
use fieldcraft_model::progress;
use mitcad_vec3::{self as v3, Vec3};

use crate::field::{Field, FieldSettings, hollow_sizes, radii, radius_at, size_field};
use crate::fieldcraft::{self, Prepared, Step};
use crate::sizes::MeshSizes;
use crate::surface::{FaceSurface, SurfaceMesh};
use crate::surface_sizing::{SizingSeconds, SurfaceSizing};
use crate::volume::{MeshControl, MeshError};
use crate::walls::Walls;

/// Regular tetrahedra of edge h in a volume of h³ (6√2).
pub const PER_CUBE: f64 = 8.485_281_374_238_57;

/// The elements a mesh has for each regular tetrahedron of its sizes that
/// would fill the body (mitcad#7085). A size is no element's longest edge:
/// the mesher divides an element only when its circumscribed sphere's radius
/// is over 0.95 of the size there, which a regular one's is with edges of
/// 1.55 times the size, so its elements hold more than the regular one of
/// that size does, though not by a fixed share: no count made from the
/// volume is a lower bound.
///
/// Read together with [`PER_TRIANGLE`] from the meshes made since
/// mitcad#7364, whose surfaces' new division raised their counts by up to
/// 9 %: boxes of 20 and 30 x 10 x 10 mm at 1.2 and 1.7 mm have 0.838 and
/// 0.880 for each regular one, a cube of 10 mm at 0.87 mm 1.104. What the
/// three differ by is their surfaces' triangles (mitcad#7760).
pub const MADE_PER_REGULAR: f64 = 0.84;

/// The elements each triangle of the sized surface brings where the
/// refinement divides those it starts from (mitcad#7760).
///
/// In a wall thinner than its elements they are all there are: each is as
/// flat as the wall, so their number follows its area and not its volume
/// (mitcad#7092). A 3 mm plate with holes at 8.2 mm has 7,473 elements for
/// about 3,700 triangles of its sized surface. Where nothing divides them a
/// wall keeps [`PER_WALL_TRIANGLE`].
///
/// In a thicker body [`REGULAR_PER_SQUARE`] triangles have their elements in
/// the volume's count ([`MADE_PER_REGULAR`]). Halving a body's edges leaves
/// more triangles than that where a half is much shorter than the size, and
/// the elements behind them are smaller too. The cube of 10 mm at 0.87 mm,
/// its edges divided to 0.72 of the size, has 3.9 for each square of the size
/// and was 28 % low while the volume alone was counted.
pub const PER_TRIANGLE: f64 = 1.95;

/// The elements each triangle of the sized surface has in a wall thinner than
/// its elements that the refinement leaves as they are ([`divided_corners`],
/// mitcad#7760): a prism between two facing triangles is three tetrahedra. A
/// plain plate of 60 x 40 x 3 mm at 5 mm, divided alike on both its sides, has
/// 927 elements for 688 triangles, those of its rim included.
pub const PER_WALL_TRIANGLE: f64 = 1.5;

/// The regular triangles with edges of h in an area of h² (4 / √3).
pub const REGULAR_PER_SQUARE: f64 = 2.309_401_076_758_503;

/// About how many triangles a surface sized to h has for each h² of its area
/// (mitcad#7099). Regular ones with edges of h would be 2.3. The sizing
/// halves edges over [`crate::surface_sizing::SPLIT`] times the size and
/// collapses those under [`crate::surface_sizing::COLLAPSE`], which leaves
/// more: 2.8 to 3.3 when those two rules were followed on seven flat plates
/// apart from the mesher.
pub const TRIANGLES_PER_SQUARE: f64 = 3.0;

/// The thickness, in sizes, of a wall whose volume gives its regular triangles
/// their [`PER_TRIANGLE`] elements each: 1.26. A thinner wall's elements follow
/// its triangles alone, and its other side is looked for no farther.
const THICK: f64 = 2.0 * PER_TRIANGLE * REGULAR_PER_SQUARE / (MADE_PER_REGULAR * PER_CUBE);

/// An estimate stops counting beyond this many elements ([`Estimate::capped`]).
pub const ESTIMATE_CAP: f64 = 1.0e8;

/// A face's estimate ([`DrivingFace::adds`]) stops counting beyond this
/// many elements, so that naming the faces stays quick.
pub const FACE_ESTIMATE_CAP: f64 = 1.0e7;

/// The faces a report names.
pub const NAMED_FACES: usize = 8;

/// The sources of the size field's samples, in words.
pub const SOURCE_EXACT: &str = "curvature of the exact surfaces";
pub const SOURCE_ESTIMATED: &str = "curvature estimated from the free-form faces' triangles";
pub const SOURCE_WALLS: &str = "thin walls";
pub const SOURCE_LOCAL: &str = "local sizes";
/// The sizes along the body's edges shorter than the largest size
/// ([`crate::fieldcraft::SEGMENTS_PER_EDGE`], mitcad#5948): their samples
/// are the edges' segments.
pub const SOURCE_EDGES: &str = "short edges";
/// The sizes of thin walls' concave faces
/// ([`crate::fieldcraft::CHORD_FRACTION`], mitcad#5951): their samples are
/// the faces' points.
pub const SOURCE_CHORDS: &str = "thin walls' concave faces";

/// The stage a run is in while the diagnosis reads its mesh (not meshing).
pub const STAGE_DIAGNOSIS: &str = "Diagnosis";

/// The upper bounds of the size ratio bins of [`SizeRatios`]; the last bin
/// holds the rest.
pub const RATIO_BINS: [f64; 5] = [0.25, 0.5, 0.75, 1.0, 1.5];

/// A size field's element count.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Estimate {
    /// Regular tetrahedra of the field's size filling the body.
    pub elements: f64,
    /// Counting stopped at [`ESTIMATE_CAP`] elements ([`FACE_ESTIMATE_CAP`]
    /// for a face) or after as many pieces: at least this many.
    pub capped: bool,
}

/// One source of the size field's samples.
#[derive(Clone, Debug, PartialEq)]
pub struct SizeSource {
    /// What asks for the sizes ([`SOURCE_EXACT`] and the others).
    pub name: &'static str,
    /// The surface points where it asks for less than the largest size.
    pub samples: usize,
    /// The smallest size it asks for (mm; none without samples).
    pub smallest: Option<f64>,
    /// The elements of a field graded from its samples alone.
    pub estimate: Estimate,
}

/// A face whose points ask for sizes below the largest.
#[derive(Clone, Debug, PartialEq)]
pub struct DrivingFace {
    /// The face's index in the surface ([`SurfaceMesh::surfaces`]).
    pub face: u32,
    /// Its surface: "plane", "cylinder", "cone", "sphere", "torus" or
    /// "free-form".
    pub kind: &'static str,
    /// The radius its curvature sizes are made from, where its surface has
    /// one (a torus: the minor radius), mm.
    pub radius: Option<f64>,
    /// mm².
    pub area: f64,
    /// Its points asking for less than the largest size, by any source.
    pub samples: usize,
    /// The smallest size they ask for (mm) and the source asking it.
    pub smallest: f64,
    pub source: &'static str,
    /// The elements its samples alone add to a mesh of the largest size.
    pub adds: Estimate,
}

/// What the size field asks of a body (see the module).
#[derive(Clone, Debug, PartialEq)]
pub struct SizeReport {
    /// The largest element (mm).
    pub largest: f64,
    /// The smallest element (mm): the field asks for less only on hollow
    /// curved faces it is too large for (mitcad#6764).
    pub floor: f64,
    /// The size's largest change per unit length.
    pub grading: f64,
    /// The angle an element spans along a curved face (radians).
    pub arc: f64,
    /// Elements across a thin wall (the size is at most the wall's
    /// thickness over this).
    pub walls: f64,
    /// The surface the mesh starts from.
    pub points: usize,
    pub triangles: usize,
    pub faces: usize,
    pub free_form_faces: usize,
    /// The kernel's triangulation sized to the field: the surface above is
    /// the sized one ([`crate::surface_sizing`]).
    pub sizing: SurfaceSizing,
    /// Why the sized surface's constrained Delaunay tetrahedralisation was
    /// refused and where; none when it was made. When refused, the counts,
    /// the volume and the estimates below are those of the kernel's surface
    /// before the sizing, so the field can still be read.
    pub refused: Option<Refusal>,
    /// Its constrained Delaunay tetrahedralisation and its volume (mm³).
    pub constrained_points: usize,
    pub constrained_tets: usize,
    pub volume: f64,
    /// Elements at the largest size everywhere.
    pub uniform: Estimate,
    /// Elements at the whole field's sizes.
    pub field: Estimate,
    /// About how many elements the mesh will have: [`MADE_PER_REGULAR`] of
    /// the whole field's, and what the sized surface's triangles bring over
    /// that ([`PER_TRIANGLE`], [`PER_WALL_TRIANGLE`], mitcad#7760), both with
    /// the smaller elements faces narrower than the field's size get
    /// ([`narrow_faces`], mitcad#7232).
    pub expected: Estimate,
    pub sources: Vec<SizeSource>,
    /// The smallest size below the largest that a source asks for or a narrow
    /// face makes (mm); none when nothing makes the mesh finer. Unlike
    /// `floor`, elements of about this size are made.
    pub smallest: Option<f64>,
    /// The faces adding the most elements, the most first.
    pub driving: Vec<DrivingFace>,
    /// How long the report took.
    pub seconds: f64,
}

/// Why a constrained Delaunay tetrahedralisation was refused, and the face
/// nearest the place where it stopped.
#[derive(Clone, Debug, PartialEq)]
pub struct Refusal {
    /// What was refused, in words ([`REFUSED_POINTS`], [`REFUSED_TETS`],
    /// or another refusal's words).
    pub reason: String,
    /// The face's index in the surface ([`SurfaceMesh::surfaces`]), its
    /// kind and radius ("plane", "torus" and the others; none where the
    /// refusal names no place).
    pub face: Option<u32>,
    pub kind: &'static str,
    pub radius: Option<f64>,
    /// The sized surface's triangles on that face, and its needles (an
    /// angle below [`crate::surface_sizing::NEEDLE`]).
    pub triangles: usize,
    pub needles: usize,
}

/// The tetrahedralisation added more points on the surface's edges than it
/// may, to make them edges of its tetrahedra.
pub const REFUSED_POINTS: &str =
    "more points on the surface's edges than the tetrahedralisation may add";
/// The tetrahedralisation made more tetrahedra than it may.
pub const REFUSED_TETS: &str = "more tetrahedra than the tetrahedralisation may make";

/// The refusal `e` of `boundary`'s tetrahedralisation, with the face
/// nearest the point FieldCraft names.
fn refusal(
    e: &fieldcraft_mesh::Error,
    boundary: &fieldcraft_mesh::surface::BoundarySurface,
    soup_faces: &[u32],
    surface: &SurfaceMesh,
) -> Refusal {
    use fieldcraft_mesh::message::Part;
    let (reason, at) = match e {
        fieldcraft_mesh::Error::Measured(_, m) if e.is_limit() => (
            REFUSED_POINTS.to_owned(),
            m.0.iter().find_map(|p| match p {
                Part::Point(x) if x.len() == 3 => Some([x[0], x[1], x[2]]),
                _ => None,
            }),
        ),
        fieldcraft_mesh::Error::Limit(_) => (REFUSED_TETS.to_owned(), None),
        other => (fieldcraft::error(other.clone()).to_string(), None),
    };
    let points = boundary.points();
    let corners = |t: &[u32; 3]| t.map(|v| points.get(v as usize).copied().unwrap_or_default());
    // The triangle whose centroid is nearest the point.
    let nearest = at.and_then(|at| {
        boundary
            .triangles()
            .iter()
            .zip(boundary.tri_face())
            .map(|(t, &f)| {
                let [a, b, c] = corners(t);
                let centroid = v3::scale(v3::add(v3::add(a, b), c), 1.0 / 3.0);
                (v3::distance(centroid, at), f)
            })
            .min_by(|x, y| x.0.total_cmp(&y.0))
            .map(|(_, f)| f)
    });
    let face = nearest.and_then(|c| soup_faces.get(c as usize).copied());
    let (kind, radius) = match face {
        Some(f) => self::kind(surface.surfaces.get(f as usize)),
        None => ("", None),
    };
    let (mut triangles, mut needles) = (0, 0);
    if let Some(on) = nearest {
        for (t, &f) in boundary.triangles().iter().zip(boundary.tri_face()) {
            if f == on {
                triangles += 1;
                let [a, b, c] = corners(t);
                if crate::surface_sizing::smallest_angle(a, b, c) < crate::surface_sizing::NEEDLE {
                    needles += 1;
                }
            }
        }
    }
    Refusal {
        reason,
        face,
        kind,
        radius,
        triangles,
        needles,
    }
}

/// The body's volume as tetrahedra.
struct Domain {
    tets: Vec<[Vec3; 4]>,
    volume: f64,
}

impl Domain {
    fn new(points: &[Vec3], tets: &[[u32; 4]]) -> Domain {
        let tets: Vec<[Vec3; 4]> = tets
            .iter()
            .filter_map(|t| {
                let mut x = [[0.0; 3]; 4];
                for (k, &v) in t.iter().enumerate() {
                    x[k] = *points.get(v as usize)?;
                }
                Some(x)
            })
            .collect();
        let volume = tets.iter().map(tet_volume).sum();
        Domain { tets, volume }
    }
}

/// About how many elements a body gets when elements of `size` alone make
/// its mesh, from its surface's area and its volume and so known at once:
/// [`MADE_PER_REGULAR`] of the regular ones that fill it, or
/// [`PER_WALL_TRIANGLE`] for each triangle of its sized surface when that is
/// more, as it is for a body whose walls are thinner than its elements
/// (mitcad#7099). Whether the refinement divides those elements is not known
/// yet. A body of thick and thin parts gets the larger of the two, which is
/// less than [`SizeReport::expected`] counts part by part.
pub fn elements_of_size(surface: &SurfaceMesh, size: f64) -> f64 {
    let volume = surface.volume.unwrap_or(0.0);
    elements_of_volume_and_area(volume, surface.triangulation.area(), size)
}

/// [`elements_of_size`] of a body whose volume and area are measured without
/// its surface's triangles.
pub fn elements_of_volume_and_area(volume: f64, area: f64, size: f64) -> f64 {
    let by_volume = MADE_PER_REGULAR * PER_CUBE * volume / size.powi(3);
    let triangles = TRIANGLES_PER_SQUARE * area / size.powi(2);
    by_volume.max(PER_WALL_TRIANGLE * triangles)
}

fn tet_volume(x: &[Vec3; 4]) -> f64 {
    let a = v3::sub(x[1], x[0]);
    let b = v3::sub(x[2], x[0]);
    let c = v3::sub(x[3], x[0]);
    v3::dot(a, v3::cross(b, c)).abs() / 6.0
}

fn centroid<const N: usize>(x: &[Vec3; N]) -> Vec3 {
    let mut c = [0.0; 3];
    for p in x {
        c = v3::add(c, *p);
    }
    v3::scale(c, 1.0 / N as f64)
}

/// The mean of the edges between the points.
fn mean_edge<const N: usize>(x: &[Vec3; N]) -> f64 {
    let (mut sum, mut count) = (0.0, 0);
    for i in 0..N {
        for j in i + 1..N {
            sum += v3::distance(x[i], x[j]);
            count += 1;
        }
    }
    if count == 0 { 0.0 } else { sum / count as f64 }
}

/// The element count of a size field over the body (see the module),
/// counting stopped beyond `cap` elements or as many pieces.
fn estimate(domain: &Domain, field: &dyn SizeField, cap: f64) -> Estimate {
    let mut total = 0.0;
    let mut pieces = 0.0;
    let mut stack: Vec<[Vec3; 4]> = Vec::new();
    for tet in &domain.tets {
        stack.push(*tet);
        while let Some(x) = stack.pop() {
            pieces += 1.0;
            if total > cap || pieces > cap {
                return Estimate {
                    elements: total,
                    capped: true,
                };
            }
            let h = field.size(centroid(&x));
            if !(h > 0.0 && h.is_finite()) {
                continue;
            }
            let (mut a, mut b, mut longest) = (0, 1, -1.0);
            for i in 0..4 {
                for j in i + 1..4 {
                    let l = v3::distance(x[i], x[j]);
                    if l > longest {
                        (a, b, longest) = (i, j, l);
                    }
                }
            }
            if longest <= 2.0 * h {
                total += tet_volume(&x) * PER_CUBE / (h * h * h);
                continue;
            }
            let middle = v3::scale(v3::add(x[a], x[b]), 0.5);
            let (mut first, mut second) = (x, x);
            first[a] = middle;
            second[b] = middle;
            stack.push(first);
            stack.push(second);
        }
    }
    Estimate {
        elements: total,
        capped: false,
    }
}

/// The triangles of faces narrower than their elements, each with the size
/// of the elements the mesher makes there (mitcad#7232).
///
/// The size field asks for nothing on a narrow face (a ledge, a step round a
/// frame): no edge of it is short. But an element there has corners on both
/// of the face's long edges, so its shortest edge is at most the face's
/// width, and the refinement divides an element whose circumscribed sphere's
/// radius is over [`QualityOptions::radius_edge`] times its shortest edge,
/// unless that radius is under [`RefineOptions::min_shape_radius`] of the
/// field's size. The elements are then as large as in a field of that radius:
/// about twice the width. A frame with walls of 2 mm and ledges of 1 mm at
/// 3.9 mm has nodes 2 mm apart along the ledges, and twice the elements its
/// walls alone make.
///
/// A sized triangle spans such a face when one of its edges lies on the
/// face's border and its third corner on another part of it; its height over
/// that edge is the width. One in a corner of a face has two edges on the
/// border and says nothing of a width.
fn narrow_faces(
    boundary: &BoundarySurface,
    field: &dyn SizeField,
    options: &QualityOptions,
) -> Vec<([Vec3; 3], f64)> {
    let points = boundary.points();
    let key = |a: u32, b: u32| (a.min(b), a.max(b));
    let mut sides: HashMap<(u32, u32), u32> = HashMap::new();
    let mut border: HashSet<(u32, u32)> = HashSet::new();
    let mut on_border: HashSet<u32> = HashSet::new();
    for (t, &face) in boundary.triangles().iter().zip(boundary.tri_face()) {
        for k in 0..3 {
            let edge = key(t[k], t[(k + 1) % 3]);
            if sides.insert(edge, face).is_some_and(|other| other != face) {
                border.insert(edge);
                on_border.extend([edge.0, edge.1]);
            }
        }
    }
    let least = RefineOptions::default().min_shape_radius;
    let mut out = Vec::new();
    for t in boundary.triangles() {
        let mut along = (0..3).filter(|&k| border.contains(&key(t[k], t[(k + 1) % 3])));
        let (Some(k), None) = (along.next(), along.next()) else {
            continue;
        };
        if !on_border.contains(&t[(k + 2) % 3]) {
            continue;
        }
        let x = t.map(|v| points.get(v as usize).copied().unwrap_or_default());
        let edge = v3::distance(x[k], x[(k + 1) % 3]);
        let doubled = v3::norm(v3::cross(v3::sub(x[1], x[0]), v3::sub(x[2], x[0])));
        let h = field.size(centroid(&x));
        let size = (options.radius_edge * doubled / edge).max(least * h);
        if size > 0.0 && size < h {
            out.push((x, size));
        }
    }
    out
}

/// Which of the sized surface's `points` a tetrahedron touches that the
/// refinement divides (mitcad#7760): of the constrained Delaunay
/// tetrahedralisation `cdt` it starts from, one whose circumscribed sphere's
/// radius is over [`RefineOptions::size_factor`] of the size at its centroid,
/// or over [`QualityOptions::radius_edge`] times its shortest edge and
/// [`RefineOptions::min_shape_radius`] of the size. A plate whose sides are
/// divided alike has none; one whose sides differ, by holes or slanting
/// edges, has some.
fn divided_corners(
    cdt: &CdtMesh,
    points: usize,
    field: &dyn SizeField,
    options: &QualityOptions,
) -> Vec<bool> {
    let refine = RefineOptions::default();
    let mut divided = vec![false; points];
    for t in &cdt.tets {
        let x = t.map(|v| cdt.points.get(v as usize).copied().unwrap_or_default());
        let radius = measure::circumradius(&x);
        let h = field.size(centroid(&x));
        let (shortest, _) = measure::edge_range(&x);
        if radius > refine.size_factor * h
            || (radius > options.radius_edge * shortest && radius > refine.min_shape_radius * h)
        {
            for &v in t {
                // The surface's points come first, then those added on it.
                if let Some(d) = divided.get_mut(v as usize) {
                    *d = true;
                }
            }
        }
    }
    divided
}

/// The elements at a body's surface over the count of its volume
/// (mitcad#7092, mitcad#7760): for each triangle of the sized surface its
/// [`PER_TRIANGLE`] less what the volume's count holds for it. That is the
/// share of [`REGULAR_PER_SQUARE`] triangles in a thick body, and in a wall
/// thinner than [`THICK`] the volume behind the triangle, half of the wall's.
/// A third is counted at each corner, as a wall may change its thickness along
/// the triangle. Never below zero: a surface that could not be divided to its
/// size has too few triangles to say anything.
///
/// A corner of such a wall that is not `divided` ([`divided_corners`]) and has
/// no smaller size from a narrow face counts [`PER_WALL_TRIANGLE`] instead,
/// and no less than its volume.
///
/// `narrow` is the field of the narrow faces' sizes ([`narrow_faces`]), none
/// without any: where it asks for less than `field`, which the triangles
/// were sized to, the mesh has more triangles than the sized surface by
/// [`TRIANGLES_PER_SQUARE`].
fn over_volume_at_surface(
    boundary: &BoundarySurface,
    field: &dyn SizeField,
    narrow: Option<&dyn SizeField>,
    divided: &[bool],
) -> f64 {
    let points = boundary.points();
    let walls = Walls::new(points, boundary.triangles());
    let mut total = 0.0;
    for t in boundary.triangles() {
        let x = t.map(|v| points.get(v as usize).copied().unwrap_or_default());
        let middle = centroid(&x);
        let h = field.size(middle);
        let area = v3::norm(v3::cross(v3::sub(x[1], x[0]), v3::sub(x[2], x[0]))) / 2.0;
        for (&v, &corner) in t.iter().zip(&x) {
            let size = narrow.map_or(h, |n| h.min(n.size(centroid(&[corner, middle]))));
            // The triangle's area in squares of the size.
            let squares = area / (size * size);
            if !(size > 0.0 && squares > 0.0 && squares.is_finite()) {
                continue;
            }
            // The triangles the mesh has for this one.
            let triangles = 1.0 + TRIANGLES_PER_SQUARE * (squares - area / (h * h));
            // What they have over what the volume's count holds for them.
            let over = match walls.thickness(v, THICK * size) {
                Some(wall) => {
                    let held = MADE_PER_REGULAR * PER_CUBE * squares * wall / (2.0 * size);
                    if size < h || divided.get(v as usize).copied().unwrap_or(true) {
                        PER_TRIANGLE * triangles - held
                    } else {
                        (PER_WALL_TRIANGLE * triangles - held).max(0.0)
                    }
                }
                None => PER_TRIANGLE * (triangles - REGULAR_PER_SQUARE * squares),
            };
            total += over / 3.0;
        }
    }
    total.max(0.0)
}

/// The difference of two estimates: what `with` adds to `without`.
fn added(with: Estimate, without: Estimate) -> Estimate {
    Estimate {
        elements: (with.elements - without.elements).max(0.0),
        capped: with.capped,
    }
}

fn bounds(points: &[Vec3]) -> (Vec3, Vec3) {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    for p in points {
        for k in 0..3 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    (lo, hi)
}

/// A face's surface in words, with the radius its curvature sizes come
/// from.
fn kind(surface: Option<&FaceSurface>) -> (&'static str, Option<f64>) {
    match surface {
        Some(FaceSurface::Plane { .. }) => ("plane", None),
        Some(FaceSurface::Cylinder { radius, .. }) => ("cylinder", Some(*radius)),
        Some(FaceSurface::Cone { .. }) => ("cone", None),
        Some(FaceSurface::Sphere { radius, .. }) => ("sphere", Some(*radius)),
        Some(FaceSurface::Torus { minor, .. }) => ("torus", Some(*minor)),
        Some(FaceSurface::Other) | None => ("free-form", None),
    }
}

/// A face's samples, gathered while the sources are read.
#[derive(Default)]
struct FaceSamples {
    samples: Vec<(Vec3, f64)>,
    smallest: Option<(f64, &'static str)>,
    /// The last point noted, so a point asking by two sources counts once.
    last: Option<usize>,
    points: usize,
}

impl FaceSamples {
    fn note(&mut self, point: usize, p: Vec3, h: f64, source: &'static str) {
        self.samples.push((p, h));
        if self.smallest.is_none_or(|(s, _)| h < s) {
            self.smallest = Some((h, source));
        }
        if self.last != Some(point) {
            self.last = Some(point);
            self.points += 1;
        }
    }

    /// How strongly the face refines: its samples' weight as a line of
    /// sources, each asking h (a graded field around a line of size h adds
    /// elements as 1 / h per unit length).
    fn weight(&self, largest: f64) -> f64 {
        self.samples.iter().map(|(_, h)| largest / h - 1.0).sum()
    }
}

/// What the size field asks of a body's surface at these sizes (see the
/// module), refused in words where meshing would refuse it.
pub fn size_report(surface: &SurfaceMesh, sizes: &MeshSizes) -> Result<SizeReport, MeshError> {
    size_report_until(surface, sizes, &MeshControl::new())
}

/// [`size_report`] that ends with [`MeshError::Cancelled`] soon after the
/// control is cancelled (mitcad#6426): it looks between its stages and
/// between its estimates, and leaves FieldCraft's tetrahedralisation
/// (`constrained_of`) to end on its own.
pub fn size_report_until(
    surface: &SurfaceMesh,
    sizes: &MeshSizes,
    control: &MeshControl,
) -> Result<SizeReport, MeshError> {
    let started = Instant::now();
    surface.check().map_err(MeshError::Surface)?;
    control.check()?;
    let global = fieldcraft::global_size(surface, sizes)?;
    let prepared = fieldcraft::prepare(surface, sizes)?;
    control.check()?;
    let options = &prepared.options;
    let Prepared {
        soup,
        canonical,
        boundary,
        sizing,
        given,
        ..
    } = &prepared;
    // The sized surface's tetrahedralisation; when it is refused, where,
    // and the kernel's surface's instead, so the field's counts can still
    // be read (the mesh itself is refused at the same place).
    let (cdt, refused) = match fieldcraft::constrained_of(boundary, control)? {
        Ok(cdt) => (cdt, None),
        Err(e) if e.is_limit() => {
            let refused = refusal(&e, boundary, &soup.faces, surface);
            let cdt = fieldcraft::constrained_of(given, control)?
                .map_err(fieldcraft::constrained_error)?;
            (cdt, Some(refused))
        }
        Err(e) => return Err(fieldcraft::error(e)),
    };
    control.check()?;
    let domain = Domain::new(&cdt.points, &cdt.tets);
    let geometry = Tessellation::new(boundary, canonical.clone());
    let points = boundary.points();
    let (lo, hi) = bounds(points);
    let floor = options.min_size * global;

    // Each point's faces, and the smallest radius of the exact surfaces
    // through it with the face it is on.
    let mut faces_at: Vec<Vec<u32>> = vec![Vec::new(); points.len()];
    let mut exact = vec![(f64::INFINITY, u32::MAX); points.len()];
    let mut area = vec![0.0; canonical.len()];
    for (t, &f) in boundary.triangles().iter().zip(boundary.tri_face()) {
        let corners = t.map(|v| points.get(v as usize).copied().unwrap_or_default());
        if let Some(a) = area.get_mut(f as usize) {
            *a += v3::norm(v3::cross(
                v3::sub(corners[1], corners[0]),
                v3::sub(corners[2], corners[0]),
            )) / 2.0;
        }
        for (&v, &p) in t.iter().zip(&corners) {
            let Some(at) = faces_at.get_mut(v as usize) else {
                continue;
            };
            if !at.contains(&f) {
                at.push(f);
            }
            if let (Some(Some(s)), Some(e)) = (canonical.get(f as usize), exact.get_mut(v as usize))
            {
                let r = radius_at(s, p);
                if r < e.0 {
                    *e = (r, f);
                }
            }
        }
    }
    let settings = FieldSettings {
        global,
        options,
        hollow: sizes.hollow_arc(),
    };
    control.check()?;
    let hollow = hollow_sizes(boundary, &geometry, &settings).points;
    control.check()?;
    let radii = radii(boundary, &geometry);
    control.check()?;
    let thickness = geometry.thickness();
    control.check()?;

    // The samples as the field takes them (`size_field`), by source and
    // by face.
    let mut by_source: [Vec<(Vec3, f64)>; 3] = Default::default();
    let mut by_face: Vec<FaceSamples> = (0..canonical.len())
        .map(|_| FaceSamples::default())
        .collect();
    for (v, &p) in points.iter().enumerate() {
        let at = faces_at.get(v).map(Vec::as_slice).unwrap_or_default();
        if options.curvature_angle > 0.0
            && let Some(&r) = radii.get(v)
        {
            let least = hollow.get(v).copied().unwrap_or(f64::INFINITY);
            let h = (options.curvature_angle * r).max(floor).min(least);
            let (exact_radius, exact_face) =
                exact.get(v).copied().unwrap_or((f64::INFINITY, u32::MAX));
            if h < global {
                if r < exact_radius {
                    by_source[1].push((p, h));
                    for &f in at {
                        if canonical.get(f as usize).is_some_and(Option::is_none)
                            && let Some(s) = by_face.get_mut(f as usize)
                        {
                            s.note(v, p, h, SOURCE_ESTIMATED);
                        }
                    }
                } else {
                    by_source[0].push((p, h));
                    if let Some(s) = by_face.get_mut(exact_face as usize) {
                        s.note(v, p, h, SOURCE_EXACT);
                    }
                }
            }
        }
        if options.proximity > 0.0
            && let Some(&t) = thickness.get(v)
        {
            let h = (t / options.proximity).max(floor);
            if h < global {
                by_source[2].push((p, h));
                for &f in at {
                    if let Some(s) = by_face.get_mut(f as usize) {
                        s.note(v, p, h, SOURCE_WALLS);
                    }
                }
            }
        }
    }

    let field_of = |samples: &[(Vec3, f64)], locals: &[LocalSize]| {
        Field::new(global, samples, &[], locals, lo, hi, options.grading)
    };
    control.check()?;
    let uniform = estimate(&domain, &field_of(&[], &[]), ESTIMATE_CAP);
    control.check()?;
    let whole = size_field(boundary, &geometry, &settings);
    let field = estimate(&domain, &whole, ESTIMATE_CAP);
    control.check()?;
    // A refused surface has no tetrahedra of its own to judge.
    let divided = if refused.is_none() {
        divided_corners(&cdt, points.len(), &whole, options)
    } else {
        vec![true; points.len()]
    };
    let narrow = narrow_faces(boundary, &whole, options);
    let narrowest = narrow.iter().map(|n| n.1).reduce(f64::min);
    let expected = if narrow.is_empty() {
        Estimate {
            elements: MADE_PER_REGULAR * field.elements
                + over_volume_at_surface(boundary, &whole, None, &divided),
            capped: field.capped,
        }
    } else {
        let narrow = Field::new(global, &[], &narrow, &[], lo, hi, options.grading);
        let made = |p: Vec3| whole.size(p).min(narrow.size(p));
        let volume = estimate(&domain, &made, ESTIMATE_CAP);
        control.check()?;
        Estimate {
            elements: MADE_PER_REGULAR * volume.elements
                + over_volume_at_surface(boundary, &whole, Some(&narrow), &divided),
            capped: volume.capped,
        }
    };
    let mut sources = Vec::new();
    for (name, samples) in [SOURCE_EXACT, SOURCE_ESTIMATED, SOURCE_WALLS]
        .into_iter()
        .zip(&by_source)
    {
        control.check()?;
        sources.push(SizeSource {
            name,
            samples: samples.len(),
            smallest: samples.iter().map(|s| s.1).reduce(f64::min),
            estimate: if samples.is_empty() {
                uniform
            } else {
                estimate(&domain, &field_of(samples, &[]), ESTIMATE_CAP)
            },
        });
    }
    // The study's local sizes, then the short edges' (mitcad#5948) and the
    // thin walls' concave faces' (mitcad#5951), in the order
    // `quality_options` puts them.
    let edges = fieldcraft::edge_sizes(
        &surface.triangulation,
        global,
        floor,
        fieldcraft::edge_segments() / sizes.refined,
    )
    .len();
    let own = fieldcraft::locals(surface, sizes)
        .len()
        .min(options.locals.len());
    let (study, rest) = options.locals.split_at(own);
    let (along, chords) = rest.split_at(edges.min(rest.len()));
    for (name, locals) in [
        (SOURCE_LOCAL, study),
        (SOURCE_EDGES, along),
        (SOURCE_CHORDS, chords),
    ] {
        if !locals.is_empty() {
            control.check()?;
            sources.push(SizeSource {
                name,
                samples: locals.len(),
                smallest: locals.iter().map(|l| l.size).reduce(f64::min),
                estimate: estimate(&domain, &field_of(&[], locals), ESTIMATE_CAP),
            });
        }
    }

    // The faces: the strongest by their samples' weight, each estimated
    // alone, the most elements first.
    let mut candidates: Vec<(f64, usize)> = by_face
        .iter()
        .enumerate()
        .filter(|(_, s)| !s.samples.is_empty())
        .map(|(c, s)| (s.weight(global), c))
        .collect();
    candidates.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
    candidates.truncate(2 * NAMED_FACES);
    let mut driving: Vec<DrivingFace> = candidates
        .into_iter()
        .filter_map(|(_, c)| {
            if control.is_cancelled() {
                return None;
            }
            let s = by_face.get(c)?;
            let (smallest, source) = s.smallest?;
            let face = soup.faces.get(c).copied()?;
            let (kind, radius) = kind(surface.surfaces.get(face as usize));
            Some(DrivingFace {
                face,
                kind,
                radius,
                area: area.get(c).copied().unwrap_or(0.0),
                samples: s.points,
                smallest,
                source,
                adds: added(
                    estimate(&domain, &field_of(&s.samples, &[]), FACE_ESTIMATE_CAP),
                    uniform,
                ),
            })
        })
        .collect();
    control.check()?;
    driving.sort_by(|a, b| {
        b.adds
            .elements
            .total_cmp(&a.adds.elements)
            .then(a.face.cmp(&b.face))
    });
    driving.truncate(NAMED_FACES);

    let smallest = sources
        .iter()
        .filter_map(|s| s.smallest)
        .chain(narrowest)
        .filter(|&size| size < global)
        .reduce(f64::min);

    Ok(SizeReport {
        largest: global,
        floor,
        grading: options.grading,
        arc: options.curvature_angle,
        walls: options.proximity,
        points: points.len(),
        triangles: boundary.triangles().len(),
        faces: surface.surfaces.len(),
        free_form_faces: surface.surfaces.iter().filter(|s| !s.is_analytic()).count(),
        sizing: sizing.clone(),
        refused,
        constrained_points: cdt.points.len(),
        constrained_tets: cdt.tets.len(),
        volume: domain.volume,
        uniform,
        field,
        expected,
        sources,
        smallest,
        driving,
        seconds: started.elapsed().as_secs_f64(),
    })
}

/// A stage of a meshing run and how long it took.
#[derive(Clone, Debug, PartialEq)]
pub struct Phase {
    /// FieldCraft's stage ("Refinement round 2", "Improvement pass 1",
    /// "Snapping to the geometry") or the adapter's own
    /// ([`crate::fieldcraft::mesh_observed`]).
    pub stage: String,
    pub seconds: f64,
}

/// A refinement round's insertions.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Round {
    pub interior: usize,
    pub boundary: usize,
    pub skipped: usize,
    /// Why it stopped before every tetrahedron was good, in FieldCraft's
    /// words.
    pub stopped: Option<String>,
}

/// Elements by their mean edge over the field's size at their centroid
/// ([`RATIO_BINS`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SizeRatios {
    pub all: [usize; 6],
    /// Those with a face on the boundary.
    pub boundary: [usize; 6],
}

/// A face whose boundary triangles are finer than the field asks.
#[derive(Clone, Debug, PartialEq)]
pub struct FineFace {
    /// The face's index in the surface.
    pub face: u32,
    pub triangles: usize,
    /// Triangles whose mean edge is under half the field's size there.
    pub below_half: usize,
    /// The smallest such ratio.
    pub smallest: f64,
}

/// The quality mesh's counts, read when it is made.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MeshedCounts {
    /// Edges collapsed where the start was denser than the field asks.
    pub collapsed: usize,
    pub rounds: Vec<Round>,
    pub odt_moves: usize,
    pub improvement_passes: usize,
    pub improvement_inserted: usize,
    /// Stages that stopped early, in FieldCraft's words.
    pub notes: Vec<String>,
    pub elements: usize,
    pub ratios: SizeRatios,
    /// The faces with the most triangles under half the field's size, the
    /// most first.
    pub fine_faces: Vec<FineFace>,
    /// The elements with the lowest radius ratio, the worst first
    /// ([`WORST_ELEMENTS`], mitcad#5558).
    pub worst: Vec<WorstElement>,
}

/// What a meshing run did (see the module).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RunReport {
    /// "meshed", "stopped at the time limit", or why the mesher refused,
    /// in words.
    pub outcome: String,
    /// The volume mesher's own words when it refused the tetrahedralisation
    /// or the quality mesh: the count, facet or segment a limit was reached
    /// at, which `outcome` does not name (mitcad#5585); the last of
    /// `phases` is the stage.
    pub refused: Option<String>,
    pub meshed: bool,
    /// The whole run, the checks after meshing included.
    pub seconds: f64,
    pub phases: Vec<Phase>,
    /// What sizing the surface to the field did.
    pub sizing: Option<SurfaceSizing>,
    /// How long the sizing's parts took (mitcad#5585): the stage
    /// "Surface sized to the field" apart.
    pub sizing_seconds: Option<SizingSeconds>,
    /// The constrained Delaunay tetrahedralisation the refinement started
    /// from.
    pub constrained_points: Option<usize>,
    pub constrained_tets: Option<usize>,
    pub counts: Option<MeshedCounts>,
    /// Where the tetrahedralisation added points on the surface's edges
    /// (mitcad#5558).
    pub steiner: Option<SteinerPoints>,
    /// The worst quality stage by stage (mitcad#5558).
    pub quality: Option<QualityStages>,
}

/// The worst elements a run names ([`MeshedCounts::worst`]).
pub const WORST_ELEMENTS: usize = 5;

/// The points the constrained Delaunay tetrahedralisation added on one
/// face's edges to make them edges of its tetrahedra.
#[derive(Clone, Debug, PartialEq)]
pub struct SteinerFace {
    /// The face's index in the surface ([`SurfaceMesh::surfaces`]), its
    /// kind and radius (as [`DrivingFace`]'s).
    pub face: u32,
    pub kind: &'static str,
    pub radius: Option<f64>,
    /// Points on edges inside the face.
    pub inside: usize,
    /// Points on the edges along its border with another face.
    pub border: usize,
}

/// The points the constrained Delaunay tetrahedralisation added on the
/// sized surface's edges (its Steiner points), by where they lie. Each
/// is a point the surface did not have, on the boundary, where the
/// refinement then starts finer than the field asks.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SteinerPoints {
    pub total: usize,
    /// On edges inside one face, and on edges between two faces.
    pub inside: usize,
    pub between: usize,
    /// The faces with the most, the most first ([`NAMED_FACES`]).
    pub faces: Vec<SteinerFace>,
}

/// The elements' worst quality stage by stage, in the volume mesher's own
/// measure (FieldCraft's: the smallest sine of an element's dihedral
/// angles, or its weighted scaled Jacobian when lower; 1 at best, 0 for a
/// flat element), with the worst radius ratio where it is measured.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct QualityStages {
    /// The constrained Delaunay tetrahedralisation the refinement starts
    /// from.
    pub constrained: f64,
    pub constrained_radius_ratio: f64,
    /// After each improvement pass (FieldCraft's own record).
    pub improvement: Vec<f64>,
    /// The mesh made, its corners on the exact geometry (after snapping);
    /// none when it was not made.
    pub meshed: Option<f64>,
    pub meshed_radius_ratio: Option<f64>,
}

/// One of the worst elements of a mesh, by radius ratio, and where it
/// lies.
#[derive(Clone, Debug, PartialEq)]
pub struct WorstElement {
    pub radius_ratio: f64,
    /// The volume mesher's measure ([`QualityStages`]).
    pub quality: f64,
    /// Degrees.
    pub min_dihedral: f64,
    pub max_dihedral: f64,
    /// Its shortest edge over its longest: near 0 for a needle or a wedge,
    /// not for a sliver or a cap (flat with edges of one length).
    pub edge_ratio: f64,
    /// Its mean edge over the field's size at its centroid; none when the
    /// field could not be read.
    pub size_ratio: Option<f64>,
    /// Its faces on the boundary (0 to 4).
    pub boundary_faces: usize,
    /// Its corners on the boundary (0 to 4).
    pub boundary_corners: usize,
    /// The body's faces its corners lie on (their indices in the surface),
    /// each with its kind, in order.
    pub faces: Vec<(u32, &'static str)>,
}

/// The worst quality ([`QualityStages`]) and the worst radius ratio of
/// tetrahedra given by their corners.
fn worst_of(points: &[[f64; 3]], tets: impl Iterator<Item = [u32; 4]>) -> (f64, f64) {
    let (mut quality, mut ratio) = (f64::INFINITY, f64::INFINITY);
    for t in tets {
        let mut x = [[0.0; 3]; 4];
        let mut whole = true;
        for (k, &v) in t.iter().enumerate() {
            match points.get(v as usize) {
                Some(p) => x[k] = *p,
                None => whole = false,
            }
        }
        if whole {
            quality = quality.min(measure::quality(&x));
            ratio = ratio.min(measure::radius_ratio(&x));
        }
    }
    (quality, ratio)
}

/// An element's corners (its first four nodes).
fn corners_of(nodes: &[u32]) -> Option<[u32; 4]> {
    nodes.get(..4).and_then(|s| <[u32; 4]>::try_from(s).ok())
}

/// Where the tetrahedralisation `cdt` of `prepared`'s surface added points
/// on the surface's edges, by face.
fn steiner_points(cdt: &CdtMesh, prepared: &Prepared, surface: &SurfaceMesh) -> SteinerPoints {
    let boundary = &prepared.boundary;
    // Each edge's faces, by their index in the surface.
    let mut sides: HashMap<(u32, u32), Vec<u32>> = HashMap::new();
    for (t, &c) in boundary.triangles().iter().zip(boundary.tri_face()) {
        let face = prepared.soup.faces.get(c as usize).copied().unwrap_or(c);
        for k in 0..3 {
            let (a, b) = (t[k], t[(k + 1) % 3]);
            let at = sides.entry((a.min(b), a.max(b))).or_default();
            if !at.contains(&face) {
                at.push(face);
            }
        }
    }
    let mut report = SteinerPoints {
        total: cdt.steiner.len(),
        ..SteinerPoints::default()
    };
    let mut by_face: BTreeMap<u32, (usize, usize)> = BTreeMap::new();
    for s in &cdt.steiner {
        let [a, b] = s.segment;
        let Some(faces) = sides.get(&(a.min(b), a.max(b))) else {
            continue;
        };
        if let [face] = faces.as_slice() {
            report.inside += 1;
            by_face.entry(*face).or_default().0 += 1;
        } else {
            report.between += 1;
            for &face in faces {
                by_face.entry(face).or_default().1 += 1;
            }
        }
    }
    let mut faces: Vec<SteinerFace> = by_face
        .into_iter()
        .map(|(face, (inside, border))| {
            let (kind, radius) = kind(surface.surfaces.get(face as usize));
            SteinerFace {
                face,
                kind,
                radius,
                inside,
                border,
            }
        })
        .collect();
    faces.sort_by(|a, b| {
        (b.inside + b.border)
            .cmp(&(a.inside + a.border))
            .then(a.face.cmp(&b.face))
    });
    faces.truncate(NAMED_FACES);
    report.faces = faces;
    report
}

/// The [`WORST_ELEMENTS`] elements of `mesh` with the lowest radius ratio,
/// the worst first, each with its index; their size against the field is
/// left to the caller.
fn worst_elements(mesh: &QualityMesh, surface: &SurfaceMesh) -> Vec<(usize, WorstElement)> {
    let corner = |n: u32| mesh.points.get(n as usize).copied().unwrap_or_default();
    let mut scored: Vec<(f64, usize)> = mesh
        .elements
        .iter()
        .enumerate()
        .filter_map(|(e, nodes)| {
            let c = corners_of(nodes)?;
            Some((measure::radius_ratio(&c.map(corner)), e))
        })
        .collect();
    scored.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
    scored.truncate(WORST_ELEMENTS);
    // The boundary faces of those elements, and the body's faces at each
    // boundary corner.
    let mut faces_on: HashMap<usize, usize> = HashMap::new();
    let mut faces_at: HashMap<u32, Vec<u32>> = HashMap::new();
    for b in &mesh.boundary {
        let Some(c) = mesh
            .elements
            .get(b.tet as usize)
            .and_then(|n| corners_of(n))
        else {
            continue;
        };
        *faces_on.entry(b.tet as usize).or_default() += 1;
        for (k, &v) in c.iter().enumerate() {
            if k != usize::from(b.opposite) {
                let at = faces_at.entry(v).or_default();
                if !at.contains(&b.face) {
                    at.push(b.face);
                }
            }
        }
    }
    scored
        .into_iter()
        .filter_map(|(ratio, e)| {
            let c = corners_of(mesh.elements.get(e)?)?;
            let x = c.map(corner);
            let (min_dihedral, max_dihedral) = measure::dihedral_range(&x);
            let (shortest, longest) = measure::edge_range(&x);
            let mut faces: Vec<u32> = c
                .iter()
                .filter_map(|v| faces_at.get(v))
                .flatten()
                .copied()
                .collect();
            faces.sort_unstable();
            faces.dedup();
            Some((
                e,
                WorstElement {
                    radius_ratio: ratio,
                    quality: measure::quality(&x),
                    min_dihedral,
                    max_dihedral,
                    edge_ratio: if longest > 0.0 {
                        shortest / longest
                    } else {
                        0.0
                    },
                    size_ratio: None,
                    boundary_faces: faces_on.get(&e).copied().unwrap_or(0),
                    boundary_corners: c.iter().filter(|&v| faces_at.contains_key(v)).count(),
                    faces: faces
                        .into_iter()
                        .map(|f| (f, kind(surface.surfaces.get(f as usize)).0))
                        .collect(),
                },
            ))
        })
        .collect()
}

/// The stage's name with its round or pass.
fn phase_name(stage: &str, done: f64) -> String {
    if stage.is_empty() {
        "Starting".to_owned()
    } else if stage == "Refinement round" || stage == "Improvement pass" {
        format!("{stage} {}", done.max(0.0) as u64)
    } else {
        stage.to_owned()
    }
}

/// Reads the run's stage every few milliseconds until it is `finished`,
/// cancelling it at the time limit; the stages and whether the limit
/// stopped it. The diagnosis's own stage ([`STAGE_DIAGNOSIS`]) does not
/// count against the limit: the limit is the mesher's time, as a meshing
/// run without the diagnosis takes it (mitcad#5585).
fn watch(
    control: &MeshControl,
    finished: &AtomicBool,
    started: Instant,
    limit: Option<Duration>,
) -> (Vec<Phase>, bool) {
    let mut phases = Vec::new();
    let mut current: Option<(String, f64)> = None;
    let mut timed_out = false;
    // Seconds spent in the diagnosis's own stage, finished ones.
    let mut diagnosing = 0.0;
    loop {
        let done = finished.load(Ordering::Acquire);
        let now = started.elapsed().as_secs_f64();
        let (stage, count) = control.stage();
        let name = phase_name(&stage, count);
        if current.as_ref().is_none_or(|(n, _)| *n != name) {
            if let Some((n, at)) = current.take() {
                if n == STAGE_DIAGNOSIS {
                    diagnosing += now - at;
                }
                phases.push(Phase {
                    stage: n,
                    seconds: now - at,
                });
            }
            current = Some((name, now));
        }
        let running = match &current {
            Some((n, at)) if n == STAGE_DIAGNOSIS => diagnosing + (now - at),
            _ => diagnosing,
        };
        let elapsed = Duration::from_secs_f64((now - running).max(0.0));
        if done {
            if let Some((n, at)) = current.take() {
                phases.push(Phase {
                    stage: n,
                    seconds: now - at,
                });
            }
            return (phases, timed_out);
        }
        if let Some(limit) = limit
            && elapsed >= limit
            && !timed_out
        {
            control.cancel();
            timed_out = true;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// The bin of a size ratio.
fn bin(ratio: f64) -> usize {
    RATIO_BINS
        .iter()
        .position(|&b| ratio < b)
        .unwrap_or(RATIO_BINS.len())
}

/// The quality mesh's counts and sizes against the field, rebuilt from the
/// sized `boundary` and `exact` surfaces the mesh was made of.
fn meshed_counts(
    surface: &SurfaceMesh,
    sizes: &MeshSizes,
    mesh: &QualityMesh,
    boundary: &BoundarySurface,
    exact: &[Option<AnalyticSurface>],
) -> MeshedCounts {
    let report = &mesh.report;
    let mut counts = MeshedCounts {
        collapsed: report.collapsed,
        rounds: report
            .refine
            .iter()
            .map(|r| Round {
                interior: r.interior,
                boundary: r.boundary,
                skipped: r.skipped,
                stopped: r.stopped.clone(),
            })
            .collect(),
        odt_moves: report.odt_moves,
        improvement_passes: report.improve.passes,
        improvement_inserted: report.improve.inserted,
        notes: report.stopped.clone(),
        elements: mesh.elements.len(),
        ..MeshedCounts::default()
    };
    let worst = worst_elements(mesh, surface);
    counts.worst = worst.iter().map(|(_, w)| w.clone()).collect();
    // The field the mesh was made to, rebuilt from the same sized surface
    // and settings. Not sized a second time: that took as long as the
    // run's own sizing and counted against the time limit (mitcad#5585).
    let Ok(global) = fieldcraft::global_size(surface, sizes) else {
        return counts;
    };
    let options = fieldcraft::quality_options(surface, sizes, global);
    let geometry = Tessellation::new(boundary, exact.to_vec());
    let settings = FieldSettings {
        global,
        options: &options,
        hollow: sizes.hollow_arc(),
    };
    let field = size_field(boundary, &geometry, &settings);
    let corner = |n: u32| mesh.points.get(n as usize).copied().unwrap_or_default();
    for ((e, _), w) in worst.iter().zip(counts.worst.iter_mut()) {
        let Some(c) = mesh.elements.get(*e).and_then(|n| corners_of(n)) else {
            continue;
        };
        let x = c.map(corner);
        let h = field.size(centroid(&x));
        if h > 0.0 && h.is_finite() {
            w.size_ratio = Some(mean_edge(&x) / h);
        }
    }
    let mut on_boundary = vec![false; mesh.elements.len()];
    for b in &mesh.boundary {
        if let Some(x) = on_boundary.get_mut(b.tet as usize) {
            *x = true;
        }
    }
    for (e, nodes) in mesh.elements.iter().enumerate() {
        let Some(&[a, b, c, d]) = nodes.get(..4).and_then(|s| <&[u32; 4]>::try_from(s).ok()) else {
            continue;
        };
        let x = [corner(a), corner(b), corner(c), corner(d)];
        let h = field.size(centroid(&x));
        if !(h > 0.0 && h.is_finite()) {
            continue;
        }
        let k = bin(mean_edge(&x) / h);
        counts.ratios.all[k] += 1;
        if on_boundary.get(e).copied().unwrap_or(false) {
            counts.ratios.boundary[k] += 1;
        }
    }
    let mut faces: std::collections::BTreeMap<u32, FineFace> = std::collections::BTreeMap::new();
    for b in &mesh.boundary {
        let Some(nodes) = mesh.elements.get(b.tet as usize) else {
            continue;
        };
        let opposite = usize::from(b.opposite);
        let mut x = [[0.0; 3]; 3];
        let mut k = 0;
        for (i, &n) in nodes.iter().take(4).enumerate() {
            if i != opposite && k < 3 {
                x[k] = corner(n);
                k += 1;
            }
        }
        let h = field.size(centroid(&x));
        if k < 3 || !(h > 0.0 && h.is_finite()) {
            continue;
        }
        let ratio = mean_edge(&x) / h;
        let face = faces.entry(b.face).or_insert(FineFace {
            face: b.face,
            triangles: 0,
            below_half: 0,
            smallest: f64::INFINITY,
        });
        face.triangles += 1;
        if ratio < 0.5 {
            face.below_half += 1;
        }
        face.smallest = face.smallest.min(ratio);
    }
    let mut fine: Vec<FineFace> = faces.into_values().filter(|f| f.below_half > 0).collect();
    fine.sort_by(|a, b| b.below_half.cmp(&a.below_half).then(a.face.cmp(&b.face)));
    fine.truncate(NAMED_FACES);
    counts.fine_faces = fine;
    counts
}

/// Meshes a body's surface as [`crate::mesh_body`] does, stopped after
/// `seconds` (none: no limit), and says what the run did (see the module).
/// A refusal or the time limit is the report's outcome, not an error.
pub fn run_report(surface: &SurfaceMesh, sizes: &MeshSizes, seconds: Option<f64>) -> RunReport {
    let started = Instant::now();
    let mut report = RunReport::default();
    if let Err(why) = surface.check() {
        report.outcome = why;
        return report;
    }
    let control = MeshControl::new();
    let finished = AtomicBool::new(false);
    let limit = seconds
        .filter(|s| *s >= 0.0 && s.is_finite())
        .map(Duration::from_secs_f64);
    let mut constrained = None;
    let mut counts = None;
    let mut sized = None;
    let mut steiner = None;
    let mut quality: Option<QualityStages> = None;
    let mut refused = None;
    let mut observe = |step: Step<'_>| match step {
        Step::Refused(e) => refused = Some(e.to_string()),
        Step::Sized(sizing, seconds) => sized = Some((sizing.clone(), *seconds)),
        Step::Constrained(cdt, prepared) => {
            constrained = Some((cdt.points.len(), cdt.tets.len()));
            steiner = Some(steiner_points(cdt, prepared, surface));
            let (worst, ratio) = worst_of(&cdt.points, cdt.tets.iter().copied());
            quality = Some(QualityStages {
                constrained: worst,
                constrained_radius_ratio: ratio,
                ..QualityStages::default()
            });
        }
        Step::Meshed(mesh, boundary, exact) => {
            progress::stage(STAGE_DIAGNOSIS, None, "");
            counts = Some(meshed_counts(surface, sizes, mesh, boundary, exact));
            let (worst, ratio) = worst_of(
                &mesh.points,
                mesh.elements.iter().filter_map(|n| corners_of(n)),
            );
            let stages = quality.get_or_insert_with(QualityStages::default);
            stages.improvement.clone_from(&mesh.report.improve.worst);
            stages.meshed = Some(worst);
            stages.meshed_radius_ratio = Some(ratio);
        }
    };
    let (result, phases, timed_out) = std::thread::scope(|scope| {
        let watcher = scope.spawn(|| watch(&control, &finished, started, limit));
        let result = fieldcraft::mesh_observed(surface, sizes, &control, &mut observe);
        // The mid-edge nodes, edges and checks after meshing, timed as the
        // last stage ("Elements").
        let result = result.and_then(|volume| crate::finish(volume, surface, &control).map(|_| ()));
        finished.store(true, Ordering::Release);
        let (phases, timed_out) = watcher.join().unwrap_or_default();
        (result, phases, timed_out)
    });
    report.phases = phases;
    report.refused = refused;
    (report.sizing, report.sizing_seconds) = match sized {
        Some((sizing, seconds)) => (Some(sizing), Some(seconds)),
        None => (None, None),
    };
    (report.constrained_points, report.constrained_tets) = match constrained {
        Some((p, t)) => (Some(p), Some(t)),
        None => (None, None),
    };
    report.counts = counts;
    report.steiner = steiner;
    report.quality = quality;
    report.meshed = result.is_ok();
    report.outcome = match result {
        Ok(()) => "meshed".to_owned(),
        Err(MeshError::Cancelled) if timed_out => "stopped at the time limit".to_owned(),
        Err(e) => e.to_string(),
    };
    report.seconds = started.elapsed().as_secs_f64();
    report
}
