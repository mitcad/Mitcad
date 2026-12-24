//! Seven-block cubed sphere, using the projection-block topology and transfinite grids.
//!
//! The cube and six surrounding blocks follow C. Ronchi, R. Iacono and P. S. Paolucci,
//! "The cubed sphere", Journal of Computational Physics 124:93–114 (1996).

use super::{Ctx, Raw, Surface};
use crate::project::{Geometry, ProjectOptions, Topology, project_mesh_with_field};
use crate::vec3::P;
use crate::{Error, Result};

struct Sphere(Surface);

impl Geometry for Sphere {
    fn project(&self, _face: u32, point: P) -> Option<P> {
        self.0.project(point)
    }

    fn normal(&self, _face: u32, point: P) -> Option<P> {
        self.0.normal(point)
    }
}

pub(super) fn recognizes(ctx: &Ctx<'_>) -> bool {
    matches!(ctx.brep.faces.as_slice(), [face] if matches!(face.snap, Some(Surface::Sphere { .. })))
}

pub(super) fn mesh(ctx: &Ctx<'_>) -> Result<Raw> {
    let [face] = ctx.brep.faces.as_slice() else {
        return Err(Error::Unsupported("not a sphere with one face".into()));
    };
    let Some(Surface::Sphere { center, radius }) = face.snap else {
        return Err(Error::Unsupported("not a single exact spherical face".into()));
    };
    // A closed, outward-oriented triangulation of a full sphere must face away from its
    // centre everywhere. A planar cap through the centre fails this exact orientation test.
    for triangle in ctx.brep.surface.triangles() {
        let [Some(a), Some(b), Some(c)] = triangle.map(|i| ctx.brep.surface.points().get(i as usize).copied()) else {
            return Err(Error::Invalid("sphere boundary has an invalid vertex".into()));
        };
        if crate::predicates::tet_volume_sign_finite(center, a, b, c)? != crate::predicates::Sign::Positive {
            return Err(Error::Unsupported("the spherical boundary does not enclose its centre".into()));
        }
    }
    if ctx.edge_seeds.iter().any(Option::is_some) {
        return Err(Error::Unsupported("sphere blocking cannot preserve edge seeds".into()));
    }
    let ratio = ctx.opts.sphere_cube_ratio;
    if !ratio.is_finite() || !(0.0..1.0).contains(&ratio) || ratio == 0.0 {
        return Err(Error::Invalid("sphere cube ratio must be finite and between zero and one".into()));
    }
    let topology = Topology::sphere(center, radius, ratio)?;
    let size = crate::size::checked_size(ctx.field, center)?;
    let options = ProjectOptions {
        size,
        max_elements: ctx.opts.max_elements,
        max_arc_angle: crate::size::chord_angle(radius, ctx.opts.chordal_tolerance).min(super::max_curve_turn(ctx.opts.chordal_tolerance)),
        ..ProjectOptions::default()
    };
    let sphere = Sphere(Surface::Sphere { center, radius });
    let projected = project_mesh_with_field(&topology, ctx.brep.surface, &sphere, &options, ctx.field)?;
    Ok(Raw {
        nodes: projected.nodes,
        hexes: projected.hexes,
        description: crate::message![format!("seven-block mapped sphere (cube ratio {ratio})")],
        optimize_volume: true,
    })
}
