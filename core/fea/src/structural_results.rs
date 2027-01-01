// SPDX-License-Identifier: MIT
//! What a results file keeps of a mixed model's beams and shells
//! (mitcad#1335 section 12, mitcad#3280; the file's version 6): each
//! member's internal forces, stresses and displacements along it (its
//! diagrams), each shell body's largest stresses on both faces, and the
//! beam and shell bodies' own surfaces with a displacement and a stress at
//! every point, so that the results view colours the bodies as they are
//! modelled in the design. Version 8 (mitcad#4809) keeps each member's
//! line, its section's principal axes and its body's points too, so that
//! its diagrams are drawn along it ([`StructuralResults::member_field`]).

use mitcad_vec3::{self as v3, Vec3};

use crate::beam::{BeamForces, BeamStress};
use crate::surface::{Quantity, SurfaceField};
use crate::tensor::SymTensor;

/// A point along a member.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MemberStation {
    /// Its distance from the member's start.
    pub at: f64,
    /// The internal forces there.
    pub forces: BeamForces,
    /// The section's stresses there.
    pub stress: BeamStress,
    /// The member line's displacement and rotation there (global).
    pub displacement: [f64; 6],
}

/// A member's results.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemberResults {
    /// Its name (its body's).
    pub name: String,
    /// Its length.
    pub length: f64,
    /// Per load case, its stations from start to end.
    pub cases: Vec<Vec<MemberStation>>,
    /// Its line from start to end (version 8, mitcad#4809).
    pub start: Vec3,
    pub end: Vec3,
    /// Its section's principal axes 1 and 2 in space (the axes of its
    /// shear forces and bending moments).
    pub axes: [Vec3; 2],
    /// Its body's points among [`StructuralResults::points`]: from the
    /// first to before the second.
    pub surface: [u32; 2],
}

/// A member's internal force drawn along it (mitcad#4809).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberQuantity {
    /// The axial force, positive in tension (N).
    Axial,
    /// The shear force along principal axis 1 or 2 (N).
    Shear(usize),
    /// The torque about the member's axis (N·mm).
    Torsion,
    /// The bending moment about principal axis 1 or 2 (N·mm).
    Bending(usize),
}

impl MemberQuantity {
    /// The quantity of its name: `axial_force`, `shear_force_1`,
    /// `shear_force_2`, `torque`, `bending_moment_1`, `bending_moment_2`.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "axial_force" => Self::Axial,
            "shear_force_1" => Self::Shear(0),
            "shear_force_2" => Self::Shear(1),
            "torque" => Self::Torsion,
            "bending_moment_1" => Self::Bending(0),
            "bending_moment_2" => Self::Bending(1),
            _ => return None,
        })
    }

    /// Its unit: `N` for forces, `N·mm` for moments.
    pub fn unit(self) -> &'static str {
        match self {
            Self::Axial | Self::Shear(_) => "N",
            Self::Torsion | Self::Bending(_) => "N·mm",
        }
    }

    /// Its value of internal forces.
    pub fn value(self, forces: &BeamForces) -> f64 {
        match self {
            Self::Axial => forces.axial,
            Self::Shear(k) => forces.shear[k.min(1)],
            Self::Torsion => forces.torsion,
            Self::Bending(k) => forces.bending[k.min(1)],
        }
    }

    /// Which principal axis its diagram stands along: a shear force along
    /// its own axis, a bending moment along the axis its bending moves the
    /// member (the other one), the axial force and the torque along axis 1.
    fn across(self) -> usize {
        match self {
            Self::Shear(k) => k.min(1),
            Self::Bending(k) => 1 - k.min(1),
            Self::Axial | Self::Torsion => 0,
        }
    }
}

/// A member's diagram as drawn: its line, and the outline of the
/// diagram's values standing on it, one point per station.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MemberDiagram {
    /// The member's name.
    pub name: String,
    /// Each station's point on the member's line.
    pub base: Vec<Vec3>,
    /// Each station's point of the outline.
    pub outline: Vec<Vec3>,
    /// Each station's value.
    pub values: Vec<f64>,
}

/// A shell body's results per load case.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ShellSummary {
    /// The largest von Mises stress on its bottom and its top face.
    pub max_von_mises: [f64; 2],
    /// The largest displacement of its mid-surface.
    pub max_displacement: f64,
}

/// A shell body's results.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ShellResults {
    /// Its name (its body's).
    pub name: String,
    /// Its thickness.
    pub thickness: f64,
    /// Per load case.
    pub cases: Vec<ShellSummary>,
}

/// The beam and shell bodies' surfaces' values in one load case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DisplayCase {
    /// Each surface point's displacement.
    pub displacement: Vec<Vec3>,
    /// Each surface point's stress.
    pub stress: Vec<SymTensor>,
}

/// A mixed model's beams' and shells' results.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StructuralResults {
    /// The members.
    pub members: Vec<MemberResults>,
    /// The shell bodies.
    pub shells: Vec<ShellResults>,
    /// The beam and shell bodies' surface points.
    pub points: Vec<Vec3>,
    /// Their triangles, counter-clockwise seen from outside.
    pub triangles: Vec<[u32; 3]>,
    /// The values on the surface per load case, in the order of the
    /// solution's cases.
    pub cases: Vec<DisplayCase>,
}

impl StructuralResults {
    /// The beam and shell bodies' surfaces coloured by `quantity` of load
    /// case `case`, the points moved by the displacement times `scale`.
    pub fn field(&self, case: usize, quantity: Quantity, scale: f64) -> SurfaceField {
        let Some(values) = self.cases.get(case) else {
            return SurfaceField::default();
        };
        // Beams and shells keep no strains (the study refuses a strain
        // shown on them, mitcad#5178).
        let no_strain = SymTensor::default();
        let value =
            |i: usize| quantity.value(values.displacement[i], &values.stress[i], &no_strain);
        let points: Vec<Vec3> = self
            .points
            .iter()
            .zip(&values.displacement)
            .map(|(p, u)| v3::add_scaled(*p, *u, scale))
            .collect();
        let field_values: Vec<f64> = (0..self.points.len()).map(value).collect();
        let (min, max) = field_values
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(*v), hi.max(*v))
            });
        SurfaceField {
            points,
            values: field_values,
            triangles: self.triangles.clone(),
            owners: (1..=self.triangles.len() as i64).map(|k| -k).collect(),
            min: if min.is_finite() { min } else { 0.0 },
            max: if max.is_finite() { max } else { 0.0 },
        }
    }

    /// The members' diagrams of `quantity` in case `case` (mitcad#4809):
    /// the field of the member bodies' surfaces, undeformed, each point
    /// valued as its member is where the point lies along it, with each
    /// member's diagram as a band standing on its line (the band's points
    /// valued as their stations), and the diagrams' outlines. The largest
    /// value stands `size` (mm) off its member; none: a tenth of the box
    /// around the members' lines.
    pub fn member_field(
        &self,
        case: usize,
        quantity: MemberQuantity,
        size: Option<f64>,
    ) -> (SurfaceField, Vec<MemberDiagram>) {
        let mut field = SurfaceField::default();
        let mut diagrams = Vec::new();
        // The diagrams' triangles, put after all the bodies'.
        let mut bands: Vec<[u32; 3]> = Vec::new();
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        let mut largest = 0.0f64;
        for member in &self.members {
            for p in [member.start, member.end] {
                for k in 0..3 {
                    low[k] = low[k].min(p[k]);
                    high[k] = high[k].max(p[k]);
                }
            }
            for station in member.cases.get(case).into_iter().flatten() {
                largest = largest.max(quantity.value(&station.forces).abs());
            }
        }
        if self.members.is_empty() {
            return (field, diagrams);
        }
        let size = size.unwrap_or_else(|| 0.1 * v3::distance(low, high));
        let scale = if largest > 0.0 && size.is_finite() {
            size / largest
        } else {
            0.0
        };
        let mut values = Vec::new();
        for member in &self.members {
            let Some(stations) = member.cases.get(case).filter(|s| !s.is_empty()) else {
                continue;
            };
            let along = v3::sub(member.end, member.start);
            let length = v3::norm(along);
            let x = if length > 0.0 {
                v3::scale(along, 1.0 / length)
            } else {
                [0.0; 3]
            };
            // The value where a distance from the start lies.
            let value_at = |at: f64| -> f64 {
                let k = stations
                    .windows(2)
                    .position(|w| at <= w[1].at)
                    .unwrap_or(stations.len().saturating_sub(2));
                if stations.len() < 2 {
                    return quantity.value(&stations[0].forces);
                }
                let (a, b) = (&stations[k], &stations[k + 1]);
                let s = if b.at > a.at {
                    ((at - a.at) / (b.at - a.at)).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let (va, vb) = (quantity.value(&a.forces), quantity.value(&b.forces));
                va + s * (vb - va)
            };
            // The member's body.
            let [first, last] = member.surface;
            let range = first as usize..(last as usize).min(self.points.len());
            let offset = field.points.len() as u32;
            for p in &self.points[range.clone()] {
                field.points.push(*p);
                values.push(value_at(v3::dot(v3::sub(*p, member.start), x)));
            }
            for t in &self.triangles {
                if t.iter().all(|&i| range.contains(&(i as usize))) {
                    field.triangles.push(t.map(|i| i - first + offset));
                }
            }
            // The band: two points per station, on the line and off it.
            let across = member.axes[quantity.across()];
            let mut diagram = MemberDiagram {
                name: member.name.clone(),
                ..MemberDiagram::default()
            };
            let start = field.points.len() as u32;
            for station in stations {
                let value = quantity.value(&station.forces);
                let base = v3::add_scaled(member.start, x, station.at);
                let top = v3::add_scaled(base, across, value * scale);
                field.points.push(base);
                field.points.push(top);
                values.push(value);
                values.push(value);
                diagram.base.push(base);
                diagram.outline.push(top);
                diagram.values.push(value);
            }
            for k in 0..stations.len() as u32 - 1 {
                let (b0, t0, b1, t1) = (
                    start + 2 * k,
                    start + 2 * k + 1,
                    start + 2 * k + 2,
                    start + 2 * k + 3,
                );
                bands.push([b0, b1, t1]);
                bands.push([b0, t1, t0]);
            }
            diagrams.push(diagram);
        }
        field.triangles.extend(bands);
        let (min, max) = values
            .iter()
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(*v), hi.max(*v))
            });
        field.values = values;
        field.min = if min.is_finite() { min } else { 0.0 };
        field.max = if max.is_finite() { max } else { 0.0 };
        (field, diagrams)
    }

    /// The largest displacement of any surface point in case `case`: (the
    /// point, its size).
    pub fn max_displacement(&self, case: usize) -> Option<(Vec3, f64)> {
        let values = self.cases.get(case)?;
        values
            .displacement
            .iter()
            .zip(&self.points)
            .map(|(u, p)| (*p, v3::norm(*u)))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }

    /// The largest von Mises stress of any surface point in case `case`.
    pub fn max_von_mises(&self, case: usize) -> Option<(Vec3, f64)> {
        let values = self.cases.get(case)?;
        values
            .stress
            .iter()
            .zip(&self.points)
            .map(|(s, p)| (*p, s.von_mises()))
            .max_by(|a, b| a.1.total_cmp(&b.1))
    }
}

/// Appends `other`'s triangles to `field`, its points after `field`'s.
pub fn join_fields(field: &mut SurfaceField, other: SurfaceField) {
    if other.points.is_empty() {
        return;
    }
    // The elements' numbers stay only where both know them.
    if field.owners.len() == field.triangles.len() && other.owners.len() == other.triangles.len() {
        field.owners.extend(&other.owners);
    } else {
        field.owners.clear();
    }
    let offset = field.points.len() as u32;
    let empty = field.points.is_empty();
    field.points.extend(other.points);
    field.values.extend(other.values);
    field
        .triangles
        .extend(other.triangles.iter().map(|t| t.map(|i| i + offset)));
    if empty {
        field.min = other.min;
        field.max = other.max;
    } else {
        field.min = field.min.min(other.min);
        field.max = field.max.max(other.max);
    }
}
