// SPDX-License-Identifier: MIT
//! Solids of revolution, prisms and cylinders with the names a fan's faces
//! have (mitcad#8138), and what is done with them, by the kernel.

use std::f64::consts::TAU;

use mitcad_vec3::add_scaled;

use crate::features::face_refs::kernel_error;
use crate::features::propeller::bodies::{holds, one_piece};
use crate::features::propeller::turned;
use crate::ids::{EntityUid, FeatureUid};
use crate::kernel::{
    Axis, BooleanOp, ExtrudeSpec, FilletSet, FilletSize, Kernel, KernelError, RevolveSpec,
};
use crate::notice::said;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::topo::{EdgeName, FaceName, RegionKey, SegmentKey};
use crate::transform::{PrimitiveShape, PrimitiveSpec, Transform};

/// A closed outline's curves in order with their faces' names; an empty name
/// for a curve that leaves no face (one on the axis of a revolution).
pub(super) type Loop = Vec<(String, SegmentGeometry)>;

/// The straight pieces between corners, each named by the corner it begins
/// at; the last one goes back to the first.
pub(super) fn polygon(corners: &[(&str, [f64; 2])]) -> Loop {
    (0..corners.len())
        .map(|i| {
            let (name, start) = corners[i];
            let (_, end) = corners[(i + 1) % corners.len()];
            (name.to_owned(), SegmentGeometry::Line { start, end })
        })
        .collect()
}

pub(super) fn line(name: &str, start: [f64; 2], end: [f64; 2]) -> (String, SegmentGeometry) {
    (name.to_owned(), SegmentGeometry::Line { start, end })
}

pub(super) fn circle(name: &str, center: [f64; 2], radius: f64) -> Loop {
    let geometry = SegmentGeometry::Circle {
        center,
        radius,
        start: 0.0,
    };
    vec![(name.to_owned(), geometry)]
}

/// A smooth curve through `at` from `from` to `to`, which is a little longer
/// than that, as `spans` cubics with its own points and directions between
/// them.
pub(super) fn curve(
    name: &str,
    at: impl Fn(f64) -> [f64; 2],
    [from, to]: [f64; 2],
    spans: u32,
) -> (String, SegmentGeometry) {
    let step = (to - from) / f64::from(spans);
    let near = 1e-4 * step;
    // Of each point and a third of the way along its direction.
    let place = |i: u32| {
        let t = from + step * f64::from(i);
        let (before, after) = (at(t - near), at(t + near));
        let third = [0, 1].map(|k| (after[k] - before[k]) / (2.0 * near) * step / 3.0);
        (at(t), third)
    };
    let mut poles = Vec::with_capacity(2 * spans as usize + 2);
    for i in 0..=spans {
        let (point, third) = place(i);
        if i == 0 {
            poles.push(point);
        } else {
            poles.push([point[0] - third[0], point[1] - third[1]]);
        }
        if i == spans {
            poles.push(point);
        } else {
            poles.push([point[0] + third[0], point[1] + third[1]]);
        }
    }
    let mut multiplicities = vec![2; spans as usize + 1];
    multiplicities[0] = 4;
    multiplicities[spans as usize] = 4;
    let geometry = SegmentGeometry::BSpline {
        degree: 3,
        poles,
        weights: Vec::new(),
        knots: (0..=spans).map(f64::from).collect(),
        multiplicities,
        periodic: false,
    };
    (name.to_owned(), geometry)
}

/// The other way round, of lines and the curves of [`curve`].
pub(super) fn reversed(outline: Loop) -> Loop {
    outline
        .into_iter()
        .rev()
        .map(|(name, geometry)| {
            let geometry = match geometry {
                SegmentGeometry::Line { start, end } => SegmentGeometry::Line {
                    start: end,
                    end: start,
                },
                SegmentGeometry::BSpline {
                    degree,
                    mut poles,
                    weights,
                    knots,
                    multiplicities,
                    periodic,
                } => {
                    poles.reverse();
                    // The knots and their multiplicities read the same from
                    // both ends.
                    SegmentGeometry::BSpline {
                        degree,
                        poles,
                        weights,
                        knots,
                        multiplicities,
                        periodic,
                    }
                }
                other => other,
            };
            (name, geometry)
        })
        .collect()
}

/// The kernel and whose solids it makes.
pub(super) struct Maker<'a, K: Kernel> {
    pub kernel: &'a K,
    pub feature: FeatureUid,
    /// The shaft: its middle, x along the first blade, z to the front.
    pub frame: SketchFrame,
}

impl<K: Kernel> Maker<'_, K> {
    pub(super) fn name(&self, role: &str) -> FaceName {
        FaceName::new(self.feature, role, None)
    }

    /// The frame `z` along the shaft, turned about it.
    pub(super) fn at(&self, z: f64, angle: f64) -> SketchFrame {
        let mut frame = turned(&self.frame, angle);
        frame.origin = add_scaled(frame.origin, frame.normal(), z);
        frame
    }

    /// The region of loops, the first one round the others, with its faces'
    /// names.
    fn region(
        &self,
        loops: Vec<Loop>,
    ) -> Result<(ProfileRegion, Vec<(FaceName, FaceName)>), String> {
        const EMPTY: &str = "a part of the fan has no outline";
        let mut names = Vec::new();
        let mut profile = Vec::with_capacity(loops.len());
        let mut first = 1_u32;
        for one in loops {
            let count = u32::try_from(one.len()).map_err(|e| e.to_string())?;
            let mut segments = Vec::with_capacity(one.len());
            for (i, (name, geometry)) in (0..count).zip(one) {
                let id = |k: u32| EntityUid(first + k % count);
                let key = if count == 1 {
                    SegmentKey::closed(id(0))
                } else {
                    SegmentKey::between(id(i), id(i + count - 1), id(i + 1))
                };
                if !name.is_empty() {
                    names.push((FaceName::side(self.feature, key.clone()), self.name(&name)));
                }
                segments.push(ProfileSegment { key, geometry });
            }
            first += count;
            profile.push(ProfileLoop { segments });
        }
        let key = profile
            .first()
            .and_then(|outer| RegionKey::new(outer.segments.iter().map(|s| s.key.clone())))
            .ok_or(EMPTY)?;
        Ok((
            ProfileRegion {
                key,
                loops: profile,
            },
            names,
        ))
    }

    /// The loops on the plane `from` along the shaft, up to `to`, the two
    /// ends named; the plane's x axis is turned by `angle`.
    pub(super) fn prism(
        &self,
        loops: Vec<Loop>,
        angle: f64,
        [from, to]: [f64; 2],
        [start, end]: [&str; 2],
    ) -> Result<K::Shape, String> {
        let (region, mut names) = self.region(loops)?;
        names.push((
            FaceName::start(self.feature, region.key.clone()),
            self.name(start),
        ));
        names.push((
            FaceName::end(self.feature, region.key.clone()),
            self.name(end),
        ));
        let frame = self.at(0.0, angle);
        let shape = self
            .kernel
            .extrude(&ExtrudeSpec {
                feature: self.feature,
                frame,
                regions: std::slice::from_ref(&region),
                direction: frame.normal(),
                start: from,
                end: to,
            })
            .map_err(kernel_error)?;
        self.renamed(&shape, &names)
    }

    /// The outline, in (distance from the shaft, along it), turned all the
    /// way round; its seam is at `angle`.
    pub(super) fn spun(&self, outline: Loop, angle: f64) -> Result<K::Shape, String> {
        let (region, names) = self.region(vec![outline])?;
        let base = turned(&self.frame, angle);
        let normal = base.normal();
        let shape = self
            .kernel
            .revolve(&RevolveSpec {
                feature: self.feature,
                frame: SketchFrame {
                    origin: base.origin,
                    x_axis: base.x_axis,
                    y_axis: normal,
                },
                regions: &[region],
                axis: Axis {
                    origin: base.origin,
                    direction: normal,
                },
                angle1: TAU,
                angle2: None,
                target: None,
            })
            .map_err(kernel_error)?;
        self.renamed(&shape, &names)
    }

    /// A cylinder about the axis through `center` of the plane, from `from`
    /// to `to` along the shaft, its faces named `[back, front, round]`; its
    /// seam is at `angle`.
    pub(super) fn cylinder(
        &self,
        center: [f64; 2],
        radius: f64,
        [from, to]: [f64; 2],
        angle: f64,
        [back, front, round]: [&str; 3],
    ) -> Result<K::Shape, String> {
        let mut frame = turned(&self.frame, angle);
        frame.origin = add_scaled(self.frame.point(center), frame.normal(), from);
        let shape = self
            .kernel
            .primitive(&PrimitiveSpec {
                feature: self.feature,
                frame,
                shape: PrimitiveShape::Cylinder {
                    radius,
                    height: to - from,
                },
            })
            .map_err(kernel_error)?;
        let names = [("bottom", back), ("top", front), ("side0", round)]
            .map(|(old, new)| (self.name(old), self.name(new)));
        self.renamed(&shape, &names)
    }

    pub(super) fn renamed(
        &self,
        shape: &K::Shape,
        names: &[(FaceName, FaceName)],
    ) -> Result<K::Shape, String> {
        self.kernel
            .rename_faces(shape, "", names)
            .map_err(kernel_error)
    }

    /// `body` and `more` as one solid, else `message`.
    pub(super) fn joined(
        &self,
        body: K::Shape,
        more: &[K::Shape],
        message: &str,
    ) -> Result<K::Shape, String> {
        if more.is_empty() {
            return Ok(body);
        }
        let tool = self.kernel.compound(more).map_err(kernel_error)?;
        let joined = self
            .kernel
            .boolean(BooleanOp::Join, &[&body], &tool)
            .map_err(|e| said(message, kernel_error(e)))?;
        one_piece(
            self.kernel,
            joined.pieces.into_iter().map(|piece| piece.shape).collect(),
            message,
        )
    }

    /// `body` without the tools, still one solid, else `message`.
    pub(super) fn cut(
        &self,
        body: K::Shape,
        tools: &[K::Shape],
        message: &str,
    ) -> Result<K::Shape, String> {
        let mut body = body;
        for tool in tools {
            let cut = self
                .kernel
                .boolean(BooleanOp::Cut, &[&body], tool)
                .map_err(|e| said(message, kernel_error(e)))?;
            if cut.touched.first() == Some(&false) {
                continue;
            }
            body = one_piece(
                self.kernel,
                cut.pieces.into_iter().map(|piece| piece.shape).collect(),
                message,
            )?;
        }
        Ok(body)
    }

    /// What `body` and `tool` share, as one solid or several.
    pub(super) fn common(
        &self,
        body: &K::Shape,
        tool: &K::Shape,
        message: &str,
    ) -> Result<Vec<K::Shape>, String> {
        let common = self
            .kernel
            .boolean(BooleanOp::Intersect, &[body], tool)
            .map_err(|e| said(message, kernel_error(e)))?;
        if common.pieces.is_empty() {
            return Err(message.to_owned());
        }
        Ok(common.pieces.into_iter().map(|piece| piece.shape).collect())
    }

    /// `shape` turned about the shaft by `angle`, the faces whose names begin
    /// with `from` named with `to` in its place.
    pub(super) fn turned_copy(
        &self,
        shape: &K::Shape,
        angle: f64,
        [from, to]: [&str; 2],
        parts: &[&str],
    ) -> Result<K::Shape, String> {
        let turn = Transform::rotation(self.frame.origin, self.frame.normal(), angle)
            .ok_or("the fan's axis has no direction")?;
        let turned = self
            .kernel
            .transform_shape(shape, &turn, None)
            .map_err(kernel_error)?;
        self.renamed(&turned, &self.pairs([from, to], parts))
    }

    /// The names of `parts` after `from` and after `to`.
    pub(super) fn pairs(&self, [from, to]: [&str; 2], parts: &[&str]) -> Vec<(FaceName, FaceName)> {
        parts
            .iter()
            .map(|part| {
                (
                    self.name(&format!("{from}{part}")),
                    self.name(&format!("{to}{part}")),
                )
            })
            .collect()
    }

    /// Fails with `message` unless `solid` has every one of these faces.
    pub(super) fn has(
        &self,
        solid: &K::Shape,
        roles: impl IntoIterator<Item = String>,
        message: &str,
    ) -> Result<(), String> {
        let names: Vec<FaceName> = roles.into_iter().map(|role| self.name(&role)).collect();
        holds(self.kernel, solid, &names, message)
    }

    /// `body` with the edge between two of its faces rounded.
    pub(super) fn rounded(
        &self,
        body: &K::Shape,
        [a, b]: [&str; 2],
        radius: f64,
        message: &str,
    ) -> Result<K::Shape, String> {
        let edges = [EdgeName::new(self.name(a), self.name(b))];
        let set = FilletSet {
            edges: &edges,
            faces: &[],
            topology: Default::default(),
            size: FilletSize::Constant { radius },
            tangent_chain: false,
            curvature: false,
            weight: 0.0,
            two_span: false,
        };
        self.kernel
            .fillet(self.feature, body, &[set], true)
            .map_err(|e| match e {
                KernelError::Unsupported(_) => kernel_error(e),
                KernelError::Failed(detail) => said(message, detail),
            })
    }

    /// The hole of a shaft, out of the hub at both ends: round, or with a
    /// flat `across` from the round side opposite it.
    pub(super) fn shaft_hole(
        &self,
        diameter: f64,
        across: Option<f64>,
        reach: [f64; 2],
    ) -> Result<K::Shape, String> {
        let radius = 0.5 * diameter;
        let Some(across) = across else {
            return self.cylinder(
                [0.0; 2],
                radius,
                reach,
                0.0,
                ["bore_back", "bore_front", "bore"],
            );
        };
        // The flat square to the first blade, on its side.
        let flat = across - radius;
        let half = (flat / radius).clamp(-1.0, 1.0).acos();
        let outline = vec![
            (
                "bore".to_owned(),
                SegmentGeometry::Arc {
                    center: [0.0; 2],
                    radius,
                    start_angle: half,
                    end_angle: TAU - half,
                },
            ),
            line(
                "bore_flat",
                [flat, -radius * half.sin()],
                [flat, radius * half.sin()],
            ),
        ];
        self.prism(vec![outline], 0.0, reach, ["bore_back", "bore_front"])
    }

    /// Round holes along the shaft, `count` evenly on a circle, the first at
    /// `angle`, named `<name>1`, ….
    pub(super) fn holes(
        &self,
        name: &str,
        count: u32,
        [circle, diameter]: [f64; 2],
        angle: f64,
        reach: [f64; 2],
    ) -> Result<Vec<K::Shape>, String> {
        (0..count)
            .map(|i| {
                let (sin, cos) = (angle + TAU * f64::from(i) / f64::from(count)).sin_cos();
                let number = i + 1;
                self.cylinder(
                    [0.5 * circle * cos, 0.5 * circle * sin],
                    0.5 * diameter,
                    reach,
                    0.0,
                    [
                        &format!("{name}{number}_back"),
                        &format!("{name}{number}_front"),
                        &format!("{name}{number}"),
                    ],
                )
            })
            .collect()
    }
}

/// A direction of the plane at `angle` from its x axis.
pub(super) fn way(angle: f64) -> [f64; 2] {
    let (sin, cos) = angle.sin_cos();
    [cos, sin]
}

/// `v` turned a quarter turn, to its left.
pub(super) fn left(v: [f64; 2]) -> [f64; 2] {
    [-v[1], v[0]]
}

/// `p` and `by` along `v`.
pub(super) fn along(p: [f64; 2], v: [f64; 2], by: f64) -> [f64; 2] {
    [p[0] + by * v[0], p[1] + by * v[1]]
}
