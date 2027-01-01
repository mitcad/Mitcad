// SPDX-License-Identifier: MIT
//! The outside of a tet10 mesh as triangles with a value per vertex, for
//! the results view's colour contours (mitcad#1335, section 14): every
//! element face that no other element shares, its six nodes cut into four
//! flat triangles, at the nodes' places moved by the displacement times a
//! scale (0 for the undeformed shape).

use std::collections::HashMap;

use mitcad_vec3::{self as v3, Vec3};

use crate::analysis::StaticResult;
use crate::mesh::{Mesh, TET10_FACES};
use crate::tensor::SymTensor;

/// A result quantity shown in colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Quantity {
    /// The displacement's size.
    Displacement,
    /// One displacement component (0: x, 1: y, 2: z).
    DisplacementComponent(usize),
    /// Von Mises stress, averaged at the nodes.
    VonMises,
    /// The largest principal stress.
    MaxPrincipal,
    /// The smallest principal stress.
    MinPrincipal,
    /// Tresca's stress.
    Tresca,
    /// One stress component (mitcad#5178), in [`SymTensor`]'s order: 0 xx,
    /// 1 yy, 2 zz, 3 xy, 4 yz, 5 zx.
    StressComponent(usize),
    /// The middle principal stress (mitcad#5178).
    MidPrincipal,
    /// One strain component (mitcad#5178), in the same order; the shear
    /// components are the engineering shear strains γ (twice the
    /// tensor's).
    StrainComponent(usize),
    /// The von Mises equivalent strain (mitcad#5178),
    /// √(⅔ e′ᵢⱼ e′ᵢⱼ) of the deviatoric strain e′.
    EquivalentStrain,
    /// The largest principal stretch (mitcad#6434): the length over the
    /// undeformed length in the direction it is largest, `√(1 + 2 E)` of
    /// the Green–Lagrange strain a study with large displacements keeps.
    Stretch,
}

/// The components' names after `stress_` and `strain_`.
const COMPONENTS: [&str; 6] = ["xx", "yy", "zz", "xy", "yz", "zx"];

impl Quantity {
    /// The quantity of a name: `displacement`, `displacement_x` (`_y`,
    /// `_z`), `von_mises`, `max_principal`, `mid_principal`,
    /// `min_principal`, `tresca`, `stress_xx` (`_yy`, `_zz`, `_xy`, `_yz`,
    /// `_zx`), `strain_xx` (and the others), `equivalent_strain` and
    /// `stretch`.
    pub fn named(name: &str) -> Option<Self> {
        if let Some(component) = name.strip_prefix("stress_") {
            return COMPONENTS
                .iter()
                .position(|c| *c == component)
                .map(Self::StressComponent);
        }
        if let Some(component) = name.strip_prefix("strain_") {
            return COMPONENTS
                .iter()
                .position(|c| *c == component)
                .map(Self::StrainComponent);
        }
        Some(match name {
            "displacement" => Self::Displacement,
            "displacement_x" => Self::DisplacementComponent(0),
            "displacement_y" => Self::DisplacementComponent(1),
            "displacement_z" => Self::DisplacementComponent(2),
            "von_mises" => Self::VonMises,
            "max_principal" => Self::MaxPrincipal,
            "mid_principal" => Self::MidPrincipal,
            "min_principal" => Self::MinPrincipal,
            "tresca" => Self::Tresca,
            "equivalent_strain" => Self::EquivalentStrain,
            "stretch" => Self::Stretch,
            _ => return None,
        })
    }

    /// Whether it is a length (else a stress or a strain).
    pub fn is_length(self) -> bool {
        matches!(self, Self::Displacement | Self::DisplacementComponent(_))
    }

    /// Whether it is a strain (no unit).
    pub fn is_strain(self) -> bool {
        matches!(
            self,
            Self::StrainComponent(_) | Self::EquivalentStrain | Self::Stretch
        )
    }

    /// Its unit: `mm`, `MPa`, or none for a strain.
    pub fn unit(self) -> &'static str {
        if self.is_length() {
            "mm"
        } else if self.is_strain() {
            ""
        } else {
            "MPa"
        }
    }

    /// Its value of a displacement, a stress and a strain at one place.
    pub fn value(self, displacement: Vec3, stress: &SymTensor, strain: &SymTensor) -> f64 {
        match self {
            Self::Displacement => v3::norm(displacement),
            Self::DisplacementComponent(k) => displacement[k.min(2)],
            Self::VonMises => stress.von_mises(),
            Self::MaxPrincipal => stress.principal()[0],
            Self::MidPrincipal => stress.principal()[1],
            Self::MinPrincipal => stress.principal()[2],
            Self::Tresca => stress.tresca(),
            Self::StressComponent(k) => stress.0[k.min(5)],
            Self::StrainComponent(k) => {
                let k = k.min(5);
                // The engineering shear strain: twice the tensor's.
                if k >= 3 {
                    2.0 * strain.0[k]
                } else {
                    strain.0[k]
                }
            }
            Self::EquivalentStrain => strain.equivalent_strain(),
            Self::Stretch => (1.0 + 2.0 * strain.principal()[0]).max(0.0).sqrt(),
        }
    }
}

/// Which stresses and strains are read at a node that several elements share
/// (mitcad#8205).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Averaging {
    /// The average over the elements of the body at the node.
    #[default]
    Averaged,
    /// Each element's own: at one node the elements may disagree.
    Unaveraged,
}

/// A quantity's values on a mesh.
#[derive(Clone, Debug, PartialEq)]
pub enum NodeValues {
    /// One per node.
    Nodes(Vec<f64>),
    /// Each element's own at its ten nodes.
    Elements(Vec<[f64; 10]>),
}

/// [`NodeValues`] as they are read.
#[derive(Clone, Copy, Debug)]
pub enum Values<'a> {
    /// One per node.
    Nodes(&'a [f64]),
    /// Each element's own at its ten nodes.
    Elements(&'a [[f64; 10]]),
}

impl<'a> From<&'a [f64]> for Values<'a> {
    fn from(values: &'a [f64]) -> Self {
        Self::Nodes(values)
    }
}

impl<'a> From<&'a Vec<f64>> for Values<'a> {
    fn from(values: &'a Vec<f64>) -> Self {
        Self::Nodes(values)
    }
}

impl<'a> From<&'a NodeValues> for Values<'a> {
    fn from(values: &'a NodeValues) -> Self {
        match values {
            NodeValues::Nodes(values) => Self::Nodes(values),
            NodeValues::Elements(values) => Self::Elements(values),
        }
    }
}

impl<'a> Values<'a> {
    /// Whether every node, or every element, of `mesh` has its own.
    pub fn fit(self, mesh: &Mesh) -> bool {
        match self {
            Self::Nodes(values) => values.len() == mesh.nodes.len(),
            Self::Elements(values) => values.len() == mesh.elements.len(),
        }
    }

    /// The value at the node `local` (0 to 9) of `element`.
    pub fn at(self, mesh: &Mesh, element: usize, local: usize) -> f64 {
        match self {
            Self::Nodes(values) => values[mesh.elements[element].nodes[local]],
            Self::Elements(values) => values[element][local],
        }
    }

    /// Every value with its node.
    pub fn each(self, mesh: &'a Mesh) -> Box<dyn Iterator<Item = (usize, f64)> + 'a> {
        match self {
            Self::Nodes(values) => Box::new(values.iter().copied().enumerate()),
            Self::Elements(values) => Box::new(
                mesh.elements
                    .iter()
                    .zip(values)
                    .flat_map(|(element, own)| element.nodes.into_iter().zip(*own)),
            ),
        }
    }

    /// What tells apart the vertices two elements have at one node: the
    /// element where each has values of its own, else the same for all.
    pub(crate) fn side(self, element: usize) -> usize {
        match self {
            Self::Nodes(_) => 0,
            Self::Elements(_) => element,
        }
    }
}

/// The outside of a mesh with a value at each vertex.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceField {
    /// The vertices' places.
    pub points: Vec<Vec3>,
    /// The value at each vertex.
    pub values: Vec<f64>,
    /// Triangles by vertex index, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// The element each triangle is of (mitcad#8205); of a beam's or a shell's
    /// surface -1 less its number among theirs. Empty where it is not known.
    pub owners: Vec<i64>,
    /// The smallest and largest value.
    pub min: f64,
    pub max: f64,
}

/// The element faces that no other element shares, as (element, local
/// face).
pub fn outer_faces(mesh: &Mesh) -> Vec<(usize, usize)> {
    let mut count: HashMap<[usize; 3], (usize, usize, u32)> = HashMap::new();
    for (index, element) in mesh.elements.iter().enumerate() {
        for (local, face) in TET10_FACES.iter().enumerate() {
            let mut corners = [
                element.nodes[face[0]],
                element.nodes[face[1]],
                element.nodes[face[2]],
            ];
            corners.sort_unstable();
            count
                .entry(corners)
                .and_modify(|entry| entry.2 += 1)
                .or_insert((index, local, 1));
        }
    }
    let mut outer: Vec<(usize, usize)> = count
        .into_values()
        .filter(|(_, _, n)| *n == 1)
        .map(|(element, local, _)| (element, local))
        .collect();
    outer.sort_unstable();
    outer
}

/// The outside of `mesh` coloured by `quantity` of `result`, the points
/// moved by the displacement times `scale`.
pub fn surface_field(
    mesh: &Mesh,
    result: &StaticResult,
    quantity: Quantity,
    scale: f64,
) -> SurfaceField {
    let node_values = node_values(mesh, result, quantity);
    node_field(mesh, &node_values, Some(&result.displacement), scale)
}

/// `quantity` of `result` at each node of `mesh` (stresses averaged at the
/// nodes): what [`surface_field`] colours by, and a section's cut face
/// (mitcad#3881, [`crate::cut`]).
pub fn node_values(mesh: &Mesh, result: &StaticResult, quantity: Quantity) -> Vec<f64> {
    let zero = SymTensor::default();
    match quantity {
        Quantity::Displacement | Quantity::DisplacementComponent(_) => result
            .displacement
            .iter()
            .map(|u| quantity.value(*u, &zero, &zero))
            .collect(),
        // Strains averaged at the nodes as stresses are (mitcad#5178).
        _ if quantity.is_strain() => result
            .nodal_strain(mesh)
            .iter()
            .map(|strain| quantity.value([0.0; 3], &zero, strain))
            .collect(),
        _ => result
            .nodal_stress(mesh)
            .iter()
            .map(|stress| quantity.value([0.0; 3], stress, &zero))
            .collect(),
    }
}

/// `quantity` of `result` on `mesh`: [`node_values`], or with
/// [`Averaging::Unaveraged`] each element's own stress or strain at its nodes
/// (mitcad#8205). A displacement is the node's alone either way.
pub fn values_of(
    mesh: &Mesh,
    result: &StaticResult,
    quantity: Quantity,
    averaging: Averaging,
) -> NodeValues {
    if averaging == Averaging::Averaged || quantity.is_length() {
        return NodeValues::Nodes(node_values(mesh, result, quantity));
    }
    let zero = SymTensor::default();
    let own = |tensors: &[[SymTensor; 10]], value: &dyn Fn(&SymTensor) -> f64| {
        NodeValues::Elements(
            tensors
                .iter()
                .map(|at_nodes| at_nodes.each_ref().map(value))
                .collect(),
        )
    };
    if quantity.is_strain() {
        own(&result.strain, &|strain| {
            quantity.value([0.0; 3], &zero, strain)
        })
    } else {
        own(&result.stress, &|stress| {
            quantity.value([0.0; 3], stress, &zero)
        })
    }
}

/// The outline of a field's surface (mitcad#5178: the undeformed outline
/// drawn with a deformed shape): each edge of its triangles that only one
/// triangle has, or where the two triangles' normals turn by more than
/// `angle` degrees, as its two points.
pub fn outline(field: &SurfaceField, angle: f64) -> Vec<[Vec3; 2]> {
    let normal = |t: &[u32; 3]| {
        let p = t.map(|v| field.points[v as usize]);
        v3::unit(v3::cross(v3::sub(p[1], p[0]), v3::sub(p[2], p[0])))
    };
    let mut sides: HashMap<(u32, u32), Vec<usize>> = HashMap::new();
    for (index, t) in field.triangles.iter().enumerate() {
        for (a, b) in [(t[0], t[1]), (t[1], t[2]), (t[2], t[0])] {
            sides.entry((a.min(b), a.max(b))).or_default().push(index);
        }
    }
    let limit = angle.to_radians().cos();
    let mut lines: Vec<((u32, u32), [Vec3; 2])> = sides
        .into_iter()
        .filter(|(_, triangles)| match triangles.as_slice() {
            [a, b] => match (normal(&field.triangles[*a]), normal(&field.triangles[*b])) {
                (Some(n), Some(m)) => v3::dot(n, m) < limit,
                _ => false,
            },
            _ => true,
        })
        .map(|((a, b), _)| ((a, b), [field.points[a as usize], field.points[b as usize]]))
        .collect();
    lines.sort_unstable_by_key(|(edge, _)| *edge);
    lines.into_iter().map(|(_, line)| line).collect()
}

/// Each node of `mesh` where the results view draws it: moved by
/// `displacement` times `scale` when given (a section's cut, mitcad#3881).
pub fn drawn_places(mesh: &Mesh, displacement: Option<&[Vec3]>, scale: f64) -> Vec<Vec3> {
    match displacement {
        Some(moved) => mesh
            .nodes
            .iter()
            .zip(moved)
            .map(|(node, u)| v3::add_scaled(*node, *u, scale))
            .collect(),
        None => mesh.nodes.clone(),
    }
}

/// The outside of `mesh` with `values` at its vertices, the points moved by
/// `displacement` times `scale` when given. A node is one vertex; where the
/// elements have values of their own each has its own vertex there
/// (mitcad#8205).
pub fn node_field<'a>(
    mesh: &Mesh,
    values: impl Into<Values<'a>>,
    displacement: Option<&[Vec3]>,
    scale: f64,
) -> SurfaceField {
    let values = values.into();
    let mut field = SurfaceField::default();
    let mut vertex_of: HashMap<(usize, usize), u32> = HashMap::new();
    for (element, face) in outer_faces(mesh) {
        // Corners 0, 1, 2 and the mid nodes of (0, 1), (1, 2), (2, 0).
        let v = TET10_FACES[face].map(|local| {
            let node = mesh.elements[element].nodes[local];
            *vertex_of
                .entry((values.side(element), node))
                .or_insert_with(|| {
                    field.points.push(match displacement {
                        Some(moved) => v3::add_scaled(mesh.nodes[node], moved[node], scale),
                        None => mesh.nodes[node],
                    });
                    field.values.push(values.at(mesh, element, local));
                    (field.points.len() - 1) as u32
                })
        });
        for triangle in [
            [v[0], v[3], v[5]],
            [v[3], v[1], v[4]],
            [v[5], v[4], v[2]],
            [v[3], v[4], v[5]],
        ] {
            field.triangles.push(triangle);
            field.owners.push(element as i64);
        }
    }
    field.min = field.values.iter().copied().fold(f64::INFINITY, f64::min);
    field.max = field
        .values
        .iter()
        .copied()
        .fold(f64::NEG_INFINITY, f64::max);
    if field.values.is_empty() {
        field.min = 0.0;
        field.max = 0.0;
    }
    field
}
