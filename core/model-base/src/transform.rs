// SPDX-License-Identifier: MIT
//! Placements of the transform family (moves, copies, patterns, mirrors,
//! alignments, scales and primitives): affine maps of model space and the
//! kernel data these features exchange. Millimetres and radians.

use mitcad_vec3::{add, cross, dot, norm, sub, unit};

use crate::ids::FeatureUid;
use crate::profile::SketchFrame;
use crate::topo::{FaceName, RoleKey};

/// An affine map of model space, `p' = linear · p + translation`: a rigid
/// motion, a mirror or a scale.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Transform {
    /// Row-major.
    pub linear: [[f64; 3]; 3],
    pub translation: [f64; 3],
}

/// Relative tolerance of the rigidity and identity checks.
const TOLERANCE: f64 = 1e-9;

impl Transform {
    pub const IDENTITY: Self = Self {
        linear: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [0.0; 3],
    };

    pub fn translation(offset: [f64; 3]) -> Self {
        Self {
            translation: offset,
            ..Self::IDENTITY
        }
    }

    /// Rotation by `angle` about the axis through `origin` along `direction`,
    /// counter-clockwise looking against the direction (right-hand rule).
    /// None for a zero direction.
    pub fn rotation(origin: [f64; 3], direction: [f64; 3], angle: f64) -> Option<Self> {
        let [x, y, z] = unit(direction)?;
        let (s, c) = angle.sin_cos();
        let t = 1.0 - c;
        let linear = [
            [t * x * x + c, t * x * y - s * z, t * x * z + s * y],
            [t * x * y + s * z, t * y * y + c, t * y * z - s * x],
            [t * x * z - s * y, t * y * z + s * x, t * z * z + c],
        ];
        Some(Self::about(origin, linear))
    }

    /// Reflection in the plane through `origin` with the normal. None for a
    /// zero normal.
    pub fn mirror(origin: [f64; 3], normal: [f64; 3]) -> Option<Self> {
        let n = unit(normal)?;
        let linear = std::array::from_fn(|r| {
            std::array::from_fn(|c| f64::from(u8::from(r == c)) - 2.0 * n[r] * n[c])
        });
        Some(Self::about(origin, linear))
    }

    /// Scale about `center` by factors along the model axes.
    pub fn scale(center: [f64; 3], factors: [f64; 3]) -> Self {
        let linear =
            std::array::from_fn(|r| std::array::from_fn(|c| if r == c { factors[r] } else { 0.0 }));
        Self::about(center, linear)
    }

    /// Scale about `center` by `factor` within the plane at right angles
    /// to `normal`, lengths along `normal` kept (a Size per Step across
    /// a pattern's directions only, mitcad#5710): `factor · I + (1 −
    /// factor) n nᵀ`. None when `normal` has no length.
    pub fn scale_in_plane(center: [f64; 3], normal: [f64; 3], factor: f64) -> Option<Self> {
        let n = unit(normal)?;
        let linear = std::array::from_fn(|r| {
            std::array::from_fn(|c| {
                let same = f64::from(u8::from(r == c));
                factor * same + (1.0 - factor) * n[r] * n[c]
            })
        });
        Some(Self::about(center, linear))
    }

    /// The rigid motion that takes the frame `from` onto `to`: origin onto
    /// origin, axes onto axes. Both frames must be orthonormal.
    pub fn between_frames(from: &SketchFrame, to: &SketchFrame) -> Self {
        let a = [from.x_axis, from.y_axis, from.normal()];
        let b = [to.x_axis, to.y_axis, to.normal()];
        // linear = B · Aᵀ, columns of A and B being the axes.
        let linear = std::array::from_fn(|r| {
            std::array::from_fn(|c| (0..3).map(|k| b[k][r] * a[k][c]).sum())
        });
        let mut map = Self {
            linear,
            translation: [0.0; 3],
        };
        let moved = map.apply_point(from.origin);
        map.translation = sub(to.origin, moved);
        map
    }

    /// `linear` about a fixed point.
    fn about(point: [f64; 3], linear: [[f64; 3]; 3]) -> Self {
        let mut map = Self {
            linear,
            translation: [0.0; 3],
        };
        map.translation = sub(point, map.apply_vector(point));
        map
    }

    /// The map that applies `first`, then this one.
    pub fn after(&self, first: &Transform) -> Self {
        Self {
            linear: std::array::from_fn(|r| {
                std::array::from_fn(|c| {
                    (0..3).map(|k| self.linear[r][k] * first.linear[k][c]).sum()
                })
            }),
            translation: self.apply_point(first.translation),
        }
    }

    pub fn apply_point(&self, p: [f64; 3]) -> [f64; 3] {
        add(self.apply_vector(p), self.translation)
    }

    pub fn apply_vector(&self, v: [f64; 3]) -> [f64; 3] {
        std::array::from_fn(|r| dot(self.linear[r], v))
    }

    pub fn determinant(&self) -> f64 {
        let m = &self.linear;
        dot(m[0], cross(m[1], m[2]))
    }

    /// True for rotations combined with translations.
    pub fn is_rigid(&self) -> bool {
        self.is_orthogonal() && self.determinant() > 0.0
    }

    /// The motion that undoes a rigid one. None for a map that is not
    /// rigid (a mirror, a scale).
    pub fn inverse_rigid(&self) -> Option<Transform> {
        if !self.is_rigid() {
            return None;
        }
        // A rotation's inverse is its transpose.
        let mut back = Self {
            linear: std::array::from_fn(|r| std::array::from_fn(|c| self.linear[c][r])),
            translation: [0.0; 3],
        };
        back.translation = back.apply_vector(self.translation).map(|v| -v);
        Some(back)
    }

    /// True for rigid motions and mirrors.
    pub fn is_orthogonal(&self) -> bool {
        (0..3).all(|r| {
            (0..3).all(|c| {
                let product: f64 = (0..3).map(|k| self.linear[k][r] * self.linear[k][c]).sum();
                (product - f64::from(u8::from(r == c))).abs() <= TOLERANCE
            })
        })
    }

    pub fn is_identity(&self) -> bool {
        let scale = self.translation.iter().fold(1.0_f64, |m, v| m.max(v.abs()));
        (0..3).all(|r| {
            (0..3).all(|c| (self.linear[r][c] - f64::from(u8::from(r == c))).abs() <= TOLERANCE)
        }) && self
            .translation
            .iter()
            .all(|v| v.abs() <= TOLERANCE * scale)
    }

    pub fn is_finite(&self) -> bool {
        self.linear.iter().flatten().all(|v| v.is_finite())
            && self.translation.iter().all(|v| v.is_finite())
    }

    /// A frame moved by a rigid motion.
    pub fn apply_frame(&self, frame: &SketchFrame) -> SketchFrame {
        SketchFrame {
            origin: self.apply_point(frame.origin),
            x_axis: self.apply_vector(frame.x_axis),
            y_axis: self.apply_vector(frame.y_axis),
        }
    }
}

/// Names the faces of a copy made by a pattern, mirror or copying move:
/// every face name `n` becomes `<feature>:inst<index>(n)`, or
/// `<feature>:copy<cell>(n)` for a copy named by its cell in a grid
/// ([`Cell`], mitcad#2694). Instance 0 is the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Instance {
    pub feature: FeatureUid,
    pub index: u32,
    /// Where the copy lies in a grid of copies, for a pattern that names
    /// its copies by their cells: the names then stay when the grid's
    /// counts change. None: the copy is named by its element number.
    pub cell: Option<Cell>,
}

impl Instance {
    /// The copy numbered `index` made by `feature`, named by its number.
    pub const fn new(feature: FeatureUid, index: u32) -> Self {
        Self {
            feature,
            index,
            cell: None,
        }
    }

    /// The role of the copy's faces: `inst2`, or `copy2.1` by its cell.
    pub fn role(&self) -> String {
        match &self.cell {
            Some(cell) => cell.role(),
            None => format!("inst{}", self.index),
        }
    }

    /// `F9:inst2`, the part before the original name.
    pub fn prefix(&self) -> String {
        format!("{}:{}", self.feature, self.role())
    }

    /// The name of the copy of a face.
    pub fn face(&self, original: FaceName) -> FaceName {
        FaceName::new(
            self.feature,
            &self.role(),
            Some(RoleKey::Face(Box::new(original))),
        )
    }
}

/// A copy's place in a grid of copies (mitcad#2694): its steps from the
/// original along a pattern's first, second and third direction (a
/// circular pattern's first and second axis), negative before the
/// original. Its faces are named `copy<i>.<j>` (`copy<i>.<j>.<k>` when the
/// third is not 0; a negative step `n<steps>`, as in `copyn1.2`), so that
/// a reference to a face of copy (2, 1) finds that copy whatever the
/// grid's counts are. The copies of the first row on the original's side
/// (j = k = 0, i ≥ 0) keep the name `inst<i>`: their element number is
/// their step, which no count changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Cell(pub [i32; 3]);

impl Cell {
    /// `copy2.1`, `copy2.1.3`, `copyn1.0`.
    pub fn role(&self) -> String {
        let steps = if self.0[2] != 0 { 3 } else { 2 };
        let parts: Vec<String> = self.0[..steps]
            .iter()
            .map(|step| {
                if *step < 0 {
                    format!("n{}", step.unsigned_abs())
                } else {
                    step.to_string()
                }
            })
            .collect();
        format!("copy{}", parts.join("."))
    }

    /// The cell of a copy at these steps; None for a copy of the first row
    /// on the original's side, which keeps its element number's name.
    pub fn of(steps: [i32; 3]) -> Option<Self> {
        (steps[1] != 0 || steps[2] != 0 || steps[0] < 0).then_some(Self(steps))
    }
}

/// Whether a face role names a pattern's, mirror's or move's copy:
/// `inst<k>` or `copy<cell>` ([`Instance::role`]).
pub fn is_copy_role(role: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    if let Some(index) = role.strip_prefix("inst") {
        return digits(index);
    }
    role.strip_prefix("copy").is_some_and(|cell| {
        let steps: Vec<&str> = cell.split('.').collect();
        (2..=3).contains(&steps.len())
            && steps
                .iter()
                .all(|step| digits(step.strip_prefix('n').unwrap_or(step)))
    })
}

/// A primitive solid on `frame`: the box's first corner, the base centre
/// of a cylinder or a cone, the centre of a sphere or a torus, with the
/// frame normal as the height or axis direction.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PrimitiveShape {
    Box {
        length: f64,
        width: f64,
        height: f64,
    },
    Cylinder {
        radius: f64,
        height: f64,
    },
    Sphere {
        radius: f64,
    },
    Torus {
        major_radius: f64,
        minor_radius: f64,
    },
    /// A cone or a frustum (mitcad#2239): `radius` at the base on the
    /// frame, `top_radius` at `height` along the normal (0: an apex); the
    /// radii are not negative, not both zero and not equal, the height
    /// greater than zero. Faces `bottom` (none when `radius` is 0), `top`
    /// (none when `top_radius` is 0) and `side0`.
    Cone {
        radius: f64,
        top_radius: f64,
        height: f64,
    },
    /// A tube (mitcad#5761): a cylinder of `outer_radius` less a coaxial
    /// cylinder of `inner_radius`, the base centre on the frame and the
    /// height along the normal; 0 < `inner_radius` < `outer_radius`, the
    /// height greater than zero. Faces `bottom`, `top`, `side0` (the
    /// outside) and `side1` (the bore).
    Tube {
        outer_radius: f64,
        inner_radius: f64,
        height: f64,
    },
}

/// Input of `Kernel::primitive`; faces are named after `feature`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PrimitiveSpec {
    pub feature: FeatureUid,
    pub frame: SketchFrame,
    pub shape: PrimitiveShape,
}

/// A unit vector at right angles to the unit vector `v`.
#[doc(hidden)]
pub fn perpendicular(v: [f64; 3]) -> [f64; 3] {
    let other = if v[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    unit(cross(v, other)).expect("not parallel")
}

/// The rotation about `pivot` that turns the unit vector `from` onto `to`,
/// about `fallback` (a unit vector at right angles to `from`) when they are
/// opposite.
#[doc(hidden)]
pub fn rotation_between(
    pivot: [f64; 3],
    from: [f64; 3],
    to: [f64; 3],
    fallback: [f64; 3],
) -> Transform {
    let axis = cross(from, to);
    let angle = norm(axis).atan2(dot(from, to));
    if angle.abs() <= 1e-12 {
        return Transform::IDENTITY;
    }
    let axis = if norm(axis) <= 1e-12 { fallback } else { axis };
    Transform::rotation(pivot, axis, angle).expect("a non-zero axis")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: [f64; 3], b: [f64; 3]) -> bool {
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9)
    }

    #[test]
    fn rotations_follow_the_right_hand_rule() {
        let quarter =
            Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2).unwrap();
        assert!(near(quarter.apply_point([1.0, 0.0, 5.0]), [0.0, 1.0, 5.0]));
        assert!(quarter.is_rigid());
        let about =
            Transform::rotation([10.0, 0.0, 0.0], [0.0, 0.0, 2.0], std::f64::consts::PI).unwrap();
        assert!(near(about.apply_point([20.0, 0.0, 0.0]), [0.0, 0.0, 0.0]));
        assert!(Transform::rotation([0.0; 3], [0.0; 3], 1.0).is_none());
    }

    #[test]
    fn mirrors_and_scales() {
        let mirror = Transform::mirror([30.0, 0.0, 0.0], [1.0, 0.0, 0.0]).unwrap();
        assert!(near(
            mirror.apply_point([15.0, 20.0, 3.0]),
            [45.0, 20.0, 3.0]
        ));
        assert!(mirror.is_orthogonal() && !mirror.is_rigid());
        assert!((mirror.determinant() + 1.0).abs() < 1e-12);
        let scale = Transform::scale([1.0, 1.0, 1.0], [2.0, 1.0, 0.5]);
        assert!(near(scale.apply_point([3.0, 3.0, 3.0]), [5.0, 3.0, 2.0]));
        assert!(!scale.is_orthogonal());
    }

    #[test]
    fn a_scale_in_a_plane_keeps_lengths_along_its_normal() {
        // In the plane of x and y about (10, 0, 5), by 0.5.
        let flat = Transform::scale_in_plane([10.0, 0.0, 5.0], [0.0, 0.0, 2.0], 0.5).unwrap();
        assert!(near(flat.apply_point([20.0, 4.0, 8.0]), [15.0, 2.0, 8.0]));
        assert!((flat.determinant() - 0.25).abs() < 1e-12);
        // A tilted plane: along its normal nothing changes, across it all
        // lengths halve.
        let n = [0.0, 0.6, 0.8];
        let tilted = Transform::scale_in_plane([0.0; 3], n, 0.5).unwrap();
        assert!(near(tilted.apply_vector(n), n));
        assert!(near(tilted.apply_vector([1.0, 0.0, 0.0]), [0.5, 0.0, 0.0]));
        assert!(near(
            tilted.apply_vector([0.0, 0.8, -0.6]),
            [0.0, 0.4, -0.3]
        ));
        assert!(Transform::scale_in_plane([0.0; 3], [0.0; 3], 0.5).is_none());
    }

    #[test]
    fn composition_and_frames() {
        let shift = Transform::translation([5.0, 0.0, 0.0]);
        let turn =
            Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], std::f64::consts::FRAC_PI_2).unwrap();
        // Shift first, then turn.
        let both = turn.after(&shift);
        assert!(near(both.apply_point([0.0; 3]), [0.0, 5.0, 0.0]));
        assert!(
            Transform::IDENTITY
                .after(&Transform::IDENTITY)
                .is_identity()
        );

        let to = SketchFrame {
            origin: [1.0, 2.0, 3.0],
            x_axis: [0.0, 1.0, 0.0],
            y_axis: [0.0, 0.0, 1.0],
        };
        let map = Transform::between_frames(&SketchFrame::XY, &to);
        assert!(map.is_rigid());
        assert!(near(map.apply_point([1.0, 0.0, 0.0]), [1.0, 3.0, 3.0]));
        let moved = map.apply_frame(&SketchFrame::XY);
        assert!(near(moved.origin, to.origin) && near(moved.normal(), to.normal()));
    }

    #[test]
    fn rotation_between_vectors() {
        let r = rotation_between([0.0; 3], [0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 0.0, 0.0]);
        assert!(near(r.apply_vector([0.0, 0.0, 1.0]), [1.0, 0.0, 0.0]));
        let flip = rotation_between([0.0; 3], [0.0, 0.0, 1.0], [0.0, 0.0, -1.0], [1.0, 0.0, 0.0]);
        assert!(near(flip.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, -1.0]));
        assert!(near(flip.apply_vector([1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]));
        assert!(
            near(perpendicular([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]) || {
                let p = perpendicular([0.0, 0.0, 1.0]);
                dot(p, [0.0, 0.0, 1.0]).abs() < 1e-12 && (norm(p) - 1.0).abs() < 1e-12
            }
        );
    }

    #[test]
    fn instances_wrap_face_names() {
        let original: FaceName = "F2:side(c1[c4,c2])".parse().unwrap();
        let instance = Instance::new(FeatureUid(9), 2);
        let name = instance.face(original.clone());
        assert_eq!(name.to_string(), "F9:inst2(F2:side(c1[c4,c2]))");
        assert_eq!(instance.prefix(), "F9:inst2");
        let split: FaceName = "F9:inst1(F2:end(r{c5})#1)".parse().unwrap();
        assert_eq!(split.to_string(), "F9:inst1(F2:end(r{c5})#1)");
        assert!(split.features().contains(&FeatureUid(2)));

        // Copies of a grid by their cells (mitcad#2694).
        let cell = Instance {
            cell: Cell::of([2, 1, 0]),
            ..Instance::new(FeatureUid(9), 5)
        };
        assert_eq!(cell.prefix(), "F9:copy2.1");
        let name = cell.face(original.clone());
        assert_eq!(name.to_string(), "F9:copy2.1(F2:side(c1[c4,c2]))");
        assert_eq!(name.to_string().parse::<FaceName>().unwrap(), name);
        assert_eq!(Cell([2, 1, 3]).role(), "copy2.1.3");
        assert_eq!(Cell([-1, 0, 0]).role(), "copyn1.0");
        assert_eq!(Cell::of([2, 0, 0]), None);
        assert_eq!(Cell::of([-2, 0, 0]), Some(Cell([-2, 0, 0])));
        for role in ["inst2", "copy2.1", "copy2.1.3", "copyn1.0", "copy0.n2"] {
            assert!(is_copy_role(role), "{role}");
        }
        for role in [
            "inst",
            "instx",
            "copy2",
            "copy",
            "copy2.x",
            "side",
            "copy1.2.3.4",
        ] {
            assert!(!is_copy_role(role), "{role}");
        }
    }

    #[test]
    fn inverse_rigid_undoes_a_turn_and_a_shift() {
        let turn = Transform::rotation([1.0, 2.0, 3.0], [0.0, 0.0, 1.0], 0.7).unwrap();
        let motion = turn.after(&Transform::translation([4.0, -5.0, 6.0]));
        let back = motion.inverse_rigid().unwrap();
        for map in [back.after(&motion), motion.after(&back)] {
            for r in 0..3 {
                for c in 0..3 {
                    let unit = f64::from(u8::from(r == c));
                    assert!((map.linear[r][c] - unit).abs() <= 1e-12, "{map:?}");
                }
                assert!(map.translation[r].abs() <= 1e-12, "{map:?}");
            }
        }
        assert_eq!(Transform::scale([0.0; 3], [2.0; 3]).inverse_rigid(), None);
        let mirror = Transform::mirror([0.0; 3], [1.0, 0.0, 0.0]).unwrap();
        assert_eq!(mirror.inverse_rigid(), None);
    }
}
