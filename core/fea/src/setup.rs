// SPDX-License-Identifier: MIT
//! What a static analysis is asked to solve: bodies with their materials,
//! supports, loads and load cases (mitcad#1335, sections 7.2 and 7.3).
//! Supports and loads select the mesh's tagged faces, edges and vertices
//! ([`crate::mesh`]); the study maps topological names to the tags.

use mitcad_vec3::Vec3;

use crate::contacts::Contact;
use crate::face_part::{LoadArea, PartLoad};
use crate::loads_along::LoadLine;
use crate::material::Material;
use crate::mesh::Mesh;

/// Faces, edges and vertices by their tags.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    /// Face tags.
    pub faces: Vec<u32>,
    /// Edge tags.
    pub edges: Vec<u32>,
    /// Vertex tags.
    pub vertices: Vec<u32>,
}

impl Selection {
    /// The given faces.
    pub fn faces(faces: &[u32]) -> Self {
        Self {
            faces: faces.to_vec(),
            ..Self::default()
        }
    }

    /// The nodes the selection holds, ascending, without repeats.
    pub fn nodes(&self, mesh: &Mesh) -> Vec<usize> {
        let mut nodes: Vec<usize> = mesh
            .faces_tagged(&self.faces)
            .flat_map(|face| mesh.face_nodes(face))
            .chain(mesh.edges_tagged(&self.edges).flat_map(|edge| edge.nodes))
            .chain(mesh.vertices_tagged(&self.vertices))
            .collect();
        nodes.sort_unstable();
        nodes.dedup();
        nodes
    }
}

/// A line in space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Axis {
    /// A point on the line.
    pub origin: Vec3,
    /// Its direction (any length but zero).
    pub direction: Vec3,
}

/// How a support holds its selection.
#[derive(Clone, Debug, PartialEq)]
pub enum SupportKind {
    /// Every displacement component zero.
    Fixed,
    /// Chosen displacement components prescribed along the axes of a
    /// coordinate system (three orthonormal directions; the global one is
    /// X, Y, Z); a `None` component is free.
    Displacement {
        /// The coordinate system's axes.
        axes: [Vec3; 3],
        /// The prescribed value along each axis.
        values: [Option<f64>; 3],
    },
    /// The displacement normal to the selected faces is zero, the
    /// tangential ones are free (symmetry planes use this). Faces only.
    Frictionless,
    /// As [`SupportKind::Frictionless`], each node (its index) held along
    /// the direction given for it instead of its faces' own normal there: a
    /// topology optimisation's smoothed shape held as the face it was made
    /// from (a node with several has all of them). Faces only.
    Sliding {
        /// Nodes and their directions, unit vectors.
        directions: Vec<(usize, Vec3)>,
    },
    /// A pin in a cylindrical face: the radial, tangential and axial
    /// displacements about `axis`, each held or free. Faces only.
    Pin {
        /// The cylinder's axis.
        axis: Axis,
        /// Radial displacement held.
        radial: bool,
        /// Tangential displacement (rotation about the axis) held.
        tangential: bool,
        /// Axial displacement held.
        axial: bool,
    },
    /// Faces resting on something that gives (mitcad#6151): a stiffness
    /// spread evenly over them ([`crate::foundation`]). Faces only.
    Elastic {
        /// Force per length over all the faces together, or per length and
        /// area with `per_area`.
        stiffness: f64,
        /// See `stiffness`.
        per_area: bool,
        /// Whether it gives alike in every direction; else along the
        /// faces' normal only, and they slide freely.
        every_direction: bool,
    },
}

/// A support.
#[derive(Clone, Debug, PartialEq)]
pub struct Support {
    /// Its name, for reactions and messages.
    pub name: String,
    /// What it holds.
    pub selection: Selection,
    /// How.
    pub kind: SupportKind,
}

/// The entities a force is spread over.
#[derive(Clone, Debug, PartialEq)]
pub enum Target {
    /// Faces, by area.
    Faces(Vec<u32>),
    /// Edges, by length.
    Edges(Vec<u32>),
    /// Vertices, equally.
    Vertices(Vec<u32>),
}

/// What a load applies.
#[derive(Clone, Debug, PartialEq)]
pub enum LoadKind {
    /// A total force spread over faces (by area), edges (by length) or
    /// vertices (equally).
    Force {
        /// Where.
        target: Target,
        /// The total force.
        force: Vec3,
    },
    /// A pressure normal to the faces, positive pushing into the body.
    Pressure {
        /// Face tags.
        faces: Vec<u32>,
        /// The pressure.
        pressure: f64,
    },
    /// A moment about an axis, spread over faces (a couple: no net force).
    Moment {
        /// Face tags.
        faces: Vec<u32>,
        /// The axis (its direction and sense; the right-hand rule).
        axis: Axis,
        /// The moment's size.
        moment: f64,
    },
    /// Gravity: the acceleration vector acting on every body's mass
    /// (density times volume).
    Gravity {
        /// The acceleration (for millimetres and seconds, the standard
        /// gravity is 9806.65 mm/s²).
        acceleration: Vec3,
    },
    /// A force and a moment applied at a point and carried onto faces by a
    /// distributing coupling: the faces get a traction that is uniform for
    /// the force and linear about their centroid for the moment, with the
    /// same total force and moment about the point.
    Remote {
        /// Face tags.
        faces: Vec<u32>,
        /// The point of application.
        point: Vec3,
        /// The force.
        force: Vec3,
        /// The moment.
        moment: Vec3,
    },
    /// A bearing load on a cylindrical face: a pressure that varies with
    /// the cosine of the angle from the force's direction over the loaded
    /// half, totalling the force (which must be perpendicular to the axis).
    Bearing {
        /// Face tags.
        faces: Vec<u32>,
        /// The cylinder's axis.
        axis: Axis,
        /// The total force.
        force: Vec3,
    },
    /// Every body turning steadily about an axis: the centrifugal force
    /// `ρ ω² r` of its mass, away from the axis (mitcad#6074). It keeps
    /// the shape's radii as given: the growth of the force as the body
    /// stretches is left out.
    Rotation {
        /// The axis.
        axis: Axis,
        /// The rotation speed, radians per unit of time (for tonnes,
        /// millimetres and newtons, per second).
        speed: f64,
    },
    /// What acts along blades or wings, strip by strip: each strip's force
    /// and moment on its part of the faces, kept exactly (mitcad#6074).
    Along {
        /// Face tags.
        faces: Vec<u32>,
        /// The blades or half-wings; each place of the faces belongs to
        /// the line that goes most nearly toward it.
        lines: Vec<LoadLine>,
    },
    /// A force or a pressure on the part of the faces an area cuts out of
    /// them, or a liquid's pressure (mitcad#6151, [`crate::face_part`]).
    OnPart {
        /// Face tags.
        faces: Vec<u32>,
        /// The area; none: the whole faces.
        area: Option<LoadArea>,
        /// What acts on it.
        load: PartLoad,
    },
    /// A mass at a point, carried onto faces as a remote load is
    /// (mitcad#6151, [`crate::point_mass`]). It loads nothing by itself:
    /// gravity and rotation pull it whatever the load case lists besides
    /// them, and it counts in a modal analysis' mass.
    PointMass {
        /// Face tags.
        faces: Vec<u32>,
        /// Where its center of mass is.
        point: Vec3,
        /// Its mass.
        mass: f64,
        /// Its moments and products of inertia about that center, a
        /// symmetric matrix along X, Y and Z (zero: none).
        inertia: [Vec3; 3],
    },
}

impl LoadKind {
    /// Whether it acts on the bodies' mass, which needs their density.
    pub fn on_mass(&self) -> bool {
        matches!(self, Self::Gravity { .. } | Self::Rotation { .. })
    }
}

/// A load.
#[derive(Clone, Debug, PartialEq)]
pub struct Load {
    /// Its name, for messages.
    pub name: String,
    /// What it applies.
    pub kind: LoadKind,
}

/// A load case: loads (indices into [`StaticProblem::loads`]) with their
/// factors.
#[derive(Clone, Debug, PartialEq)]
pub struct LoadCase {
    /// Its name.
    pub name: String,
    /// (load, factor) pairs.
    pub loads: Vec<(usize, f64)>,
}

/// A body of the analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct BodySetup {
    /// Its name, for messages.
    pub name: String,
    /// Its material (an index into [`StaticProblem::materials`]).
    pub material: usize,
}

/// A linear static analysis' input.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StaticProblem {
    /// The mesh of every body.
    pub mesh: Mesh,
    /// The bodies (the elements' `body` indices).
    pub bodies: Vec<BodySetup>,
    /// The materials.
    pub materials: Vec<Material>,
    /// The supports, common to every load case.
    pub supports: Vec<Support>,
    /// The loads.
    pub loads: Vec<Load>,
    /// The load cases; none means one case of every load with factor 1.
    pub load_cases: Vec<LoadCase>,
    /// Contacts between bodies (bonded: tied together), common to every
    /// load case.
    pub contacts: Vec<Contact>,
}
