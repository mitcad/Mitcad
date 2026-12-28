// SPDX-License-Identifier: MIT
//! Analysis results the kernel computes (physical properties, measurement,
//! interference, sections, comparison with a STEP file) and the materials
//! that give bodies their density.
//!
//! Units of the properties dialog, with Mitcad's millimetres:
//! lengths mm, areas mm², volumes mm³, densities g/cm³, masses kg, moments
//! of inertia kg mm², angles radians.

use crate::datum::Vec3;
use crate::topo::TopoName;

/// Exact symmetric Hausdorff distance from nearest-face distances at all
/// vertices of two bounded planar polygons (packed xyz, in boundary order).
/// The kernel first checks planarity, straight edges and a single closed
/// wire. Distance to a convex set is convex, so its maximum on a polygon
/// occurs at a vertex. Reject non-convex faces instead of sampling a maximum.
pub fn maximum_polygon_face_gap(a: &[f64], b: &[f64], distances: &[f64]) -> Option<f64> {
    if !convex_polygon(a) || !convex_polygon(b) || distances.len() != (a.len() + b.len()) / 3 {
        return None;
    }
    if distances.iter().any(|d| !d.is_finite() || *d < 0.0) {
        return None;
    }
    distances.iter().copied().reduce(f64::max)
}

fn convex_polygon(coordinates: &[f64]) -> bool {
    use mitcad_vec3::{cross, dot, sub, unit_above};
    let (vertices, remainder) = coordinates.as_chunks::<3>();
    if !remainder.is_empty() || vertices.len() < 3 || coordinates.iter().any(|p| !p.is_finite()) {
        return false;
    }
    let origin = vertices[0];
    let Some(normal) = (1..vertices.len() - 1).find_map(|i| {
        unit_above(
            cross(sub(vertices[i], origin), sub(vertices[i + 1], origin)),
            1e-12,
        )
    }) else {
        return false;
    };
    for i in 0..vertices.len() {
        let a = vertices[i];
        let b = vertices[(i + 1) % vertices.len()];
        let Some(direction) = unit_above(sub(b, a), 1e-12) else {
            return false;
        };
        if vertices
            .iter()
            .any(|p| dot(cross(direction, sub(*p, a)), normal) < -1e-6)
        {
            return false;
        }
    }
    true
}

/// Physical properties of a body.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PhysicalProperties {
    /// Of the closed solids.
    pub volume: f64,
    pub area: f64,
    pub mass: f64,
    /// Of the volume; of the surface for a body without volume.
    pub center_of_mass: Vec3,
    /// The inertia tensor about the centre of mass in model-parallel axes:
    /// Ixx = ∫(y² + z²) dm on the diagonal, Ixy = -∫xy dm off it.
    pub inertia: [[f64; 3]; 3],
    /// Ascending, with their unit axes.
    pub principal_moments: [f64; 3],
    pub principal_axes: [Vec3; 3],
}

/// What to measure: a body, or a face, edge or vertex of it by name (all
/// pieces of a name without `#k`).
#[derive(Debug, Clone, Copy)]
pub struct Selection<'a, S> {
    pub shape: &'a S,
    pub name: Option<&'a TopoName>,
}

/// A circular edge or arc, or a cylindrical or spherical face.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CircleMeasure {
    pub center: Vec3,
    /// The circle's normal or the cylinder's axis; zero for a sphere.
    pub axis: Vec3,
    pub radius: f64,
    /// The arc's angle, 2π for a full circle, 0 for faces.
    pub sweep: f64,
}

/// Measurements of one selection; the fields that apply are set.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Measurement {
    /// `body`, `face`, `edge` or `vertex`.
    pub kind: String,
    pub volume: Option<f64>,
    pub area: Option<f64>,
    pub length: Option<f64>,
    /// The coordinates of a vertex.
    pub point: Option<Vec3>,
    pub circle: Option<CircleMeasure>,
    /// The radius of the cylindrical face a closed edge that is no circle
    /// goes once round (mitcad#6404: the rim of a hole out of a ball or a
    /// slanted plane), the face's own; None between two cylindrical faces
    /// and for anything else. Never the edge's: it has no `circle`.
    pub wall_radius: Option<f64>,
    /// A face's total boundary length (mitcad#3551): its outer boundary
    /// and every hole's added together, each edge once, seams left out.
    pub boundary_length: Option<f64>,
    /// A face with holes, planar (mitcad#4132) or curved (mitcad#4688):
    /// its outer boundary's length (on a curved face the rims that go
    /// through and a trimmed patch's outline; 0 on a closed surface with
    /// cutouts alone) and its holes' boundaries added together, by
    /// `boundary_length`'s rules, the two adding up to it; None for a face
    /// without holes and anything else.
    pub outer_boundary_length: Option<f64>,
    pub inner_boundary_length: Option<f64>,
}

/// Between two selections.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Separation {
    /// The minimum distance, 0 when they touch or one is inside the other.
    pub distance: f64,
    pub on_a: Vec3,
    pub on_b: Vec3,
    /// One lies (partly) inside a solid of the other.
    pub inside: bool,
    /// Between two planar faces (their normals, 0 to π), two straight edges
    /// (0 to π/2, or 0 to π from a shared vertex) or a straight edge and a
    /// planar face (0 to π/2); None for other selections.
    pub angle: Option<f64>,
}

/// Two bodies that overlap, by their indices in the list asked about.
#[derive(Debug, Clone)]
pub struct Interference<S> {
    pub first: usize,
    pub second: usize,
    pub volume: f64,
    /// The overlapping solid.
    pub shape: S,
}

/// What [`crate::Kernel::interference_check`] found.
#[derive(Debug, Clone)]
pub struct InterferenceCheck<S> {
    pub pairs: Vec<Interference<S>>,
    /// The pairs whose overlap could not be computed (mitcad#6392), by
    /// their indices in the list asked about: the boolean failed, or came
    /// out empty although a point lies inside both bodies. Not known to be
    /// clear of each other.
    pub uncomputed: Vec<(usize, usize)>,
}

/// The room between two coaxial cylinders, `length` along `axis` from
/// `origin` (mitcad#6575): where two mating cosmetic threads overlap.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ring {
    pub origin: Vec3,
    /// Along the ring, any length but zero.
    pub axis: Vec3,
    pub length: f64,
    /// The radii of the two cylinders; no inner one at zero.
    pub inner: f64,
    pub outer: f64,
}

/// What [`crate::Kernel::without_rings`] left of an overlap (mitcad#6575).
#[derive(Debug, Clone)]
pub struct WithoutRings<S> {
    /// The volume of the overlap inside the rings.
    pub excused: f64,
    /// The volume outside them, `shape`'s.
    pub remaining: f64,
    pub shape: S,
}

/// A cone past an end of a cylinder ([`crate::Kernel::end_cones`],
/// mitcad#6703: a countersink or a chamfer at the end of a thread), by its
/// places along the cylinder's axis from the axis's origin.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EndCone {
    /// Where the cone is as wide as the cylinder.
    pub junction: f64,
    /// Its faces' end towards the cylinder, and the other one.
    pub near: f64,
    pub far: f64,
    /// How much its radius changes per length along the axis, above 0.
    pub slope: f64,
}

/// The intersection of a body with a plane.
#[derive(Debug, Clone)]
pub struct Section<S> {
    /// The section curves (edges).
    pub curves: S,
    /// The planar faces where the plane cuts the solids.
    pub faces: S,
    pub edge_count: usize,
    pub face_count: usize,
    pub length: f64,
    pub area: f64,
    /// The inner loops of the faces (mitcad#6051): one for each opening or
    /// passage of the solids the plane passes through.
    pub hole_count: usize,
}

/// Options of [`crate::Kernel::compare_step`].
#[derive(Debug, Clone, PartialEq)]
pub struct CompareOptions {
    /// Points sampled on the faces of each side.
    pub samples: usize,
    /// Fuzzy tolerance of the boolean differences, mm.
    pub fuzzy: f64,
    /// The STEP body to compare with, by name or 0-based index; all bodies
    /// of the file when None.
    pub step_body: Option<String>,
    /// How long the comparison may take, s: the boolean differences are
    /// missing when they do not finish by then, and fewer points are
    /// sampled. None: no limit.
    pub seconds: Option<f64>,
    /// Leave out the boolean differences when every point was sampled and
    /// none lies farther than this from the other side, mm (0: never):
    /// of nearly coincident bodies they are slow and say little more
    /// (mitcad#69). Infinite: always left out, also where not every point
    /// was sampled (bodies whose measures agree, mitcad#4917).
    pub booleans_above: f64,
    /// The second side's faces narrower than this, mm (their area at most
    /// this times their box's diagonal), and the vertices and edges that
    /// bound such a face (also where they bound another face too), give no
    /// sample points (0: every face does): a sliver's points measure its
    /// length, not its width (mitcad#5097: its boundary's too).
    /// [`Kernel::compare_shapes`] only; the .f3d import's final comparison
    /// leaves out the stored body's slivers so (mitcad#5063).
    ///
    /// [`Kernel::compare_shapes`]: crate::kernel::Kernel::compare_shapes
    pub b_sliver_width: f64,
    /// A point found this near a face of the other side, mm, is measured:
    /// no other face or edge is tried for a nearer one (its distance is one
    /// to a point of the other side, so never less than the true one, and
    /// it is at most this; 0: always the nearest).
    /// [`Kernel::compare_shapes`] only. A point lying farther than it took
    /// every face and edge whose box held it: the .f3d import's final
    /// comparison asks a tenth of its geometric tolerance, as the bodies
    /// of the replay often lie a stored value's rounding off the file's
    /// (0.0001 mm), everywhere on some faces (mitcad#5394).
    ///
    /// [`Kernel::compare_shapes`]: crate::kernel::Kernel::compare_shapes
    pub resolution: f64,
    /// Measure both sides' volumes ([`Comparison::volume_a`] and
    /// [`Comparison::volume_b`], 0 without).
    /// [`Kernel::compare_shapes`] only: the .f3d and .sldprt imports' final
    /// comparison has measured the bodies already, and their volumes took
    /// near a third of its time (mitcad#6072).
    ///
    /// [`Kernel::compare_shapes`]: crate::kernel::Kernel::compare_shapes
    pub volumes: bool,
}

/// The default [`CompareOptions::resolution`], mm (the geometry's own
/// default, `geometry/analysis/include/mitcad/analysis/compare.hpp`).
pub const COMPARE_RESOLUTION: f64 = 1e-5;

impl Default for CompareOptions {
    fn default() -> Self {
        Self {
            samples: 2000,
            fuzzy: 1e-4,
            step_body: None,
            seconds: None,
            booleans_above: 0.0,
            b_sliver_width: 0.0,
            resolution: COMPARE_RESOLUTION,
            volumes: true,
        }
    }
}

/// Distances of sample points of one side from the other's surface.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Deviation {
    pub max: f64,
    pub rms: f64,
    /// The sample with the largest distance.
    pub at: Vec3,
    /// The points measured, of `points` sampled: fewer when the time
    /// limit cut them short (mitcad#4992).
    pub samples: usize,
    pub points: usize,
    /// Every face with a point had one measured: the points come one on
    /// each face first, so a measure cut short has still seen every face.
    pub every_face: bool,
    /// How long the points took to measure, s.
    pub seconds: f64,
    /// The points not found within the comparison's resolution of a face
    /// (their search went through every face and edge near them), and
    /// their seconds; the seconds of the kernel's searches on free-form
    /// faces, of all points (mitcad#4992); the seconds of the questions
    /// whether points lie in a face, of all points.
    pub searched: usize,
    pub searched_seconds: f64,
    pub free_form_seconds: f64,
    pub classified_seconds: f64,
}

/// Mitcad's bodies (A) against a STEP file (B).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Comparison {
    /// The names of the STEP bodies compared.
    pub step_bodies: Vec<String>,
    pub volume_a: f64,
    pub volume_b: f64,
    /// Volumes of A - B and B - A; None when the boolean failed.
    pub a_minus_b: Option<f64>,
    pub b_minus_a: Option<f64>,
    /// (|A - B| + |B - A|) / max(|A|, |B|).
    pub relative_difference: Option<f64>,
    pub a_to_b: Deviation,
    pub b_to_a: Deviation,
    /// Of the points measured: a lower bound of the largest distance when
    /// not `complete`.
    pub max_deviation: f64,
    /// Every point of both sides measured (mitcad#4992).
    pub complete: bool,
    /// The largest difference of the bounding box corners, mm.
    pub bounds_difference: f64,
}

/// A physical material: what a body's density comes from.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Material {
    /// The id in files and commands, e.g. `aluminum`.
    pub id: &'static str,
    pub name: &'static str,
    /// g/cm³.
    pub density: f64,
}

/// Bodies without a material are steel, the default material.
pub const DEFAULT_MATERIAL: &str = "steel";

/// Built-in materials with typical densities. A body may name any material
/// id (a library may come later); only these give a density.
pub const MATERIALS: &[Material] = &[
    Material {
        id: "steel",
        name: "Steel",
        density: 7.85,
    },
    Material {
        id: "stainless_steel",
        name: "Stainless Steel",
        density: 8.0,
    },
    Material {
        id: "cast_iron",
        name: "Cast Iron",
        density: 7.2,
    },
    Material {
        id: "aluminum",
        name: "Aluminum",
        density: 2.70,
    },
    Material {
        id: "copper",
        name: "Copper",
        density: 8.96,
    },
    Material {
        id: "brass",
        name: "Brass",
        density: 8.5,
    },
    Material {
        id: "titanium",
        name: "Titanium",
        // Ti-6Al-4V's, whose other values it takes (mitcad#5713); 4.51
        // before, unalloyed titanium's.
        density: 4.43,
    },
    Material {
        id: "abs",
        name: "ABS Plastic",
        density: 1.06,
    },
    Material {
        id: "pla",
        name: "PLA Plastic",
        density: 1.24,
    },
    Material {
        id: "nylon",
        name: "Nylon",
        density: 1.14,
    },
    Material {
        id: "polycarbonate",
        name: "Polycarbonate",
        density: 1.2,
    },
    Material {
        id: "glass",
        name: "Glass",
        density: 2.5,
    },
    Material {
        id: "water",
        name: "Water",
        density: 1.0,
    },
    // A standard photopolymer resin of resin printers, cured (mitcad#1102):
    // the middle of the 1.1-1.2 g/cm³ standard resins' data sheets give.
    Material {
        id: "resin_standard",
        name: "Resin - Standard",
        density: 1.15,
    },
    // The alloys and the plastic the CAM cuts by a row of their own
    // (mitcad#7215).
    Material {
        id: "steel_1040",
        name: "Steel 1040",
        density: 7.845,
    },
    Material {
        id: "steel_4140",
        name: "Alloy Steel 4140",
        density: 7.85,
    },
    Material {
        id: "stainless_316",
        name: "Stainless Steel 316",
        density: 8.0,
    },
    Material {
        id: "aluminum_7075",
        name: "Aluminum 7075",
        density: 2.81,
    },
    // Acetal copolymer, as sheets and rods for machining are.
    Material {
        id: "pom",
        name: "POM",
        density: 1.41,
    },
    // What model aircraft are built of (mitcad#7196): a laminate of carbon
    // fiber and epoxy, medium balsa and aircraft spruce. Typical round
    // figures, not taken from a published table: no source is cited for them.
    Material {
        id: "carbon_fiber",
        name: "Carbon Fiber",
        density: 1.6,
    },
    Material {
        id: "wood_balsa",
        name: "Wood - Balsa",
        density: 0.16,
    },
    Material {
        id: "wood_spruce",
        name: "Wood - Spruce",
        density: 0.45,
    },
];

pub fn material(id: &str) -> Option<&'static Material> {
    MATERIALS.iter().find(|m| m.id == id)
}

/// Combined properties of bodies: masses add, the centre of mass is the
/// mass-weighted mean, and inertia tensors move to it by the parallel axis
/// theorem. Principal moments and axes are not combined (zero).
pub fn combine(parts: &[PhysicalProperties]) -> PhysicalProperties {
    let mut total = PhysicalProperties {
        volume: 0.0,
        area: 0.0,
        mass: 0.0,
        center_of_mass: [0.0; 3],
        inertia: [[0.0; 3]; 3],
        principal_moments: [0.0; 3],
        principal_axes: [[0.0; 3]; 3],
    };
    let weight = |p: &PhysicalProperties| if p.mass > 0.0 { p.mass } else { p.volume };
    let weights: f64 = parts.iter().map(weight).sum();
    for part in parts {
        total.volume += part.volume;
        total.area += part.area;
        total.mass += part.mass;
        if weights > 0.0 {
            for i in 0..3 {
                total.center_of_mass[i] += part.center_of_mass[i] * weight(part) / weights;
            }
        }
    }
    // kg mm²: I about c = I about the part's centre + m (|r|² E - r rᵀ).
    for part in parts {
        let r: Vec3 = std::array::from_fn(|i| part.center_of_mass[i] - total.center_of_mass[i]);
        let r2 = r.iter().map(|v| v * v).sum::<f64>();
        for i in 0..3 {
            for j in 0..3 {
                let shift = if i == j {
                    r2 - r[i] * r[j]
                } else {
                    -r[i] * r[j]
                };
                total.inertia[i][j] += part.inertia[i][j] + part.mass * shift;
            }
        }
    }
    total
}

#[cfg(test)]
mod tests {
    #[test]
    fn maximum_face_gap_requires_two_convex_polygons_and_all_vertex_distances() {
        let square = [0., 0., 0., 20., 0., 0., 20., 20., 0., 0., 20., 0.];
        let reversed = [0., 20., 0., 20., 20., 0., 20., 0., 0., 0., 0., 0.];
        assert_eq!(
            super::maximum_polygon_face_gap(&square, &reversed, &[5.; 8]),
            Some(5.)
        );
        let distances = [5., 17., 17., 5., 5., 16., 16., 5.];
        assert_eq!(
            super::maximum_polygon_face_gap(&square, &square, &distances),
            Some(17.)
        );
        let concave = [
            0., 0., 0., 20., 0., 0., 10., 10., 0., 20., 20., 0., 0., 20., 0.,
        ];
        assert_eq!(
            super::maximum_polygon_face_gap(&square, &concave, &[5.; 9]),
            None
        );
        assert_eq!(
            super::maximum_polygon_face_gap(&concave, &square, &[5.; 9]),
            None
        );
        assert_eq!(
            super::maximum_polygon_face_gap(&square, &square, &[5.; 7]),
            None
        );
        let mut invalid = [5.; 8];
        invalid[3] = f64::NAN;
        assert_eq!(
            super::maximum_polygon_face_gap(&square, &square, &invalid),
            None
        );
    }

    use super::*;

    fn cube(center: Vec3, mass: f64, side: f64) -> PhysicalProperties {
        let moment = mass * side * side / 6.0;
        PhysicalProperties {
            volume: side.powi(3),
            area: 6.0 * side * side,
            mass,
            center_of_mass: center,
            inertia: [[moment, 0.0, 0.0], [0.0, moment, 0.0], [0.0, 0.0, moment]],
            principal_moments: [moment; 3],
            principal_axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        }
    }

    #[test]
    fn combined_properties_use_the_parallel_axis_theorem() {
        let total = combine(&[
            cube([-10.0, 0.0, 0.0], 1.0, 2.0),
            cube([10.0, 0.0, 0.0], 1.0, 2.0),
        ]);
        assert_eq!(total.mass, 2.0);
        assert_eq!(total.volume, 16.0);
        assert_eq!(total.center_of_mass, [0.0; 3]);
        let own = 4.0 / 6.0;
        assert!((total.inertia[0][0] - 2.0 * own).abs() < 1e-12);
        assert!((total.inertia[1][1] - (2.0 * own + 2.0 * 100.0)).abs() < 1e-12);
        assert!((total.inertia[2][2] - (2.0 * own + 2.0 * 100.0)).abs() < 1e-12);
        assert_eq!(total.inertia[0][1], 0.0);
    }

    #[test]
    fn steel_is_the_default_material() {
        // g/cm³.
        assert_eq!(material(DEFAULT_MATERIAL).unwrap().density, 7.85);
        assert_eq!(material("aluminum").unwrap().density, 2.70);
        assert!(material("unobtainium").is_none());
        let mut ids: Vec<_> = MATERIALS.iter().map(|m| m.id).collect();
        ids.sort_unstable();
        ids.dedup();
        assert_eq!(ids.len(), MATERIALS.len());
    }
}
