// SPDX-License-Identifier: MIT
//! The wing a structure is made in (mitcad#7196): its definition's values
//! and where its root lies, never its body.

use mitcad_vec3::{dot, sub};
use mitcad_wing::{WingSpec, layout::Half};

use super::parts::StructureSides;
use super::record::PartSide;
use crate::features::wing::{self, WingDef};
use crate::features::{CheckContext, EvalContext, FeatureDef};
use crate::ids::FeatureUid;
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::profile::SketchFrame;
use crate::recompute::{FeatureStatus, Read};

/// What is said of a source that is no wing.
pub const NO_WING: &str = "a wing structure is made in a wing: choose a Wing feature";

/// The wing `uid` of the timeline before the feature that `ctx` checks.
pub fn definition<'a>(ctx: &'a CheckContext<'_>, uid: FeatureUid) -> Result<&'a WingDef, String> {
    match &ctx.feature(uid)?.def {
        FeatureDef::Wing(wing) => Ok(wing),
        _ => Err(NO_WING.to_owned()),
    }
}

/// The numbers of a wing's panels, from the root.
pub fn panel_numbers<P: Clone>(wing: &WingDef<P>) -> Vec<u32> {
    wing.all_sections()
        .unwrap_or_default()
        .iter()
        .map(|section| section.id.number())
        .collect()
}

/// A half of the wing that gets a structure: which one for the evaluated
/// wing, and the side of the root's plane it is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Side {
    pub half: Half,
    /// It runs against the normal of the root's plane.
    pub against: bool,
}

/// The halves of `wing` that `sides` chooses.
pub fn sides(wing: &WingDef<f64>, sides: Option<StructureSides>) -> Result<Vec<Side>, String> {
    let chosen: Vec<wing::Half> = wing
        .halves()
        .into_iter()
        .filter(|half| match sides {
            None | Some(StructureSides::Both) => true,
            Some(StructureSides::First) => !half.mirrored,
            Some(StructureSides::Mirrored) => half.mirrored,
        })
        .collect();
    if chosen.is_empty() {
        return Err(
            "the wing has no mirrored half to make a structure in: choose the other half or give \
             the wing both"
                .to_owned(),
        );
    }
    let paired = chosen.len() > 1;
    Ok(chosen
        .into_iter()
        .map(|half| Side {
            half: Half {
                mirrored: half.mirrored,
                paired,
            },
            against: half.against,
        })
        .collect())
}

/// The wing with its values.
pub struct Source {
    pub spec: WingSpec,
    pub panels: Vec<u32>,
    pub sides: Vec<Side>,
    pub frame: SketchFrame,
}

impl Source {
    /// Of a wing's values, with where its root lies.
    pub fn new(
        values: &WingDef<f64>,
        frame: SketchFrame,
        chosen: Option<StructureSides>,
    ) -> Result<Self, String> {
        Ok(Self {
            spec: values.spec()?,
            panels: panel_numbers(values),
            sides: sides(values, chosen)?,
            frame,
        })
    }

    /// Where the halves lie, in the order of `sides`.
    pub fn sites(&self) -> Vec<Site> {
        self.sides
            .iter()
            .map(|side| Site {
                root: self.frame,
                against: side.against,
            })
            .collect()
    }
}

/// The wing `uid` as it was evaluated, its read recorded: it covers the
/// wing's whole result, its values with it.
pub fn read<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    uid: FeatureUid,
    chosen: Option<StructureSides>,
) -> Result<Source, String> {
    let entry = ctx.feature_entry(uid)?;
    let FeatureDef::Wing(def) = &entry.def else {
        return Err(NO_WING.to_owned());
    };
    let name = &entry.name;
    if entry.component != ctx.component() {
        return Err(format!(
            "{name} is in another component: a wing structure is made in a wing of its own \
             component"
        ));
    }
    let result = ctx.env.result_of(uid);
    let output = result.and_then(|r| r.output.as_ref());
    ctx.reads.push(Read::Output(uid, output.map(|o| o.version)));
    let frame = match (result.map(|r| &r.status), output) {
        (Some(FeatureStatus::Suppressed), _) => {
            return Err(format!(
                "the wing structure needs {name}, which is suppressed"
            ));
        }
        (Some(FeatureStatus::Failed(_)), _) => {
            return Err(format!("the wing structure needs {name}, which failed"));
        }
        (_, output) => output
            .and_then(|o| o.extras.wing_frame)
            .ok_or_else(|| format!("the wing structure needs {name}, which has no result"))?,
    };
    let values = def.map_params(&mut |_, id: &ParamId| ctx.param(*id))?;
    Source::new(&values, frame, chosen)
}

/// The places of the wing's coordinates in its component, on one side of
/// the root's plane: a half is turned by its span's direction, no shape is
/// mirrored.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Site {
    pub root: SketchFrame,
    pub against: bool,
}

impl Site {
    /// Which side of the airplane it is. The nose is against x and up is y,
    /// so the half along the root's normal is the left one. `middle`: what
    /// lies on the root's plane.
    pub fn side(&self, middle: bool) -> PartSide {
        match (middle, self.against) {
            (true, _) => PartSide::Both,
            (false, false) => PartSide::Left,
            (false, true) => PartSide::Right,
        }
    }

    pub fn vector(&self, [x, y, z]: [f64; 3]) -> [f64; 3] {
        let normal = self.root.normal();
        let z = if self.against { -z } else { z };
        std::array::from_fn(|i| x * self.root.x_axis[i] + y * self.root.y_axis[i] + z * normal[i])
    }

    pub fn point(&self, at: [f64; 3]) -> [f64; 3] {
        let from_root = self.vector(at);
        std::array::from_fn(|i| self.root.origin[i] + from_root[i])
    }

    /// The coordinates in the wing of a point of its component.
    pub fn inside(&self, at: [f64; 3]) -> [f64; 3] {
        let from_root = sub(at, self.root.origin);
        let z = dot(from_root, self.root.normal());
        [
            dot(from_root, self.root.x_axis),
            dot(from_root, self.root.y_axis),
            if self.against { -z } else { z },
        ]
    }

    /// A plane of the wing's coordinates with its axes. On the side against
    /// the root's normal its own normal is the other way round: what is
    /// made on it does not ask which way that is.
    pub fn frame(&self, plane: &mitcad_wing::layout::Plane) -> SketchFrame {
        SketchFrame {
            origin: self.point(plane.origin),
            x_axis: self.vector(plane.x_axis),
            y_axis: self.vector(plane.y_axis),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A root on a plane at y = 5 whose normal is -y: x to +x, y to +z.
    const ROOT: SketchFrame = SketchFrame {
        origin: [10.0, 5.0, 0.0],
        x_axis: [1.0, 0.0, 0.0],
        y_axis: [0.0, 0.0, 1.0],
    };

    #[test]
    fn a_half_lies_on_its_side_of_the_root() {
        for (against, y) in [(false, -25.0), (true, 35.0)] {
            let site = Site {
                root: ROOT,
                against,
            };
            let at = site.point([1.0, 2.0, 30.0]);
            assert_eq!(at, [11.0, y, 2.0]);
            assert_eq!(site.inside(at), [1.0, 2.0, 30.0]);
        }
    }
}
