// SPDX-License-Identifier: MIT
//! Each body's own section hatching (mitcad#3135): by ISO 128-50 bodies
//! whose cut faces touch are hatched in different directions or spacings,
//! and one body keeps its hatching in every view of a sheet.
//!
//! A section's cut faces each know their body (`ViewProjection::
//! cut_sources`). [`assign`] gives every body cut on a sheet one pattern
//! for all its views: the patterns a sheet's choices fix first, then, in
//! the bodies' order, the first pattern of [`PALETTE`] that no body it
//! touches in any view has (the plain 45° one when none touches it, so a
//! drawing without touching bodies is hatched as before). [`draw`] hatches
//! a face's loops in its pattern.

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::FRAC_1_SQRT_2;

use super::sheet::{Group, Pen};
use super::{CutFace, P2};

pub use mitcad_model::drawing::hatch_def::HatchAngle;

/// The spacing of the plain hatching, paper mm.
pub const HATCH_SPACING: f64 = 2.5;

/// How close two bodies' cut faces come on the sheet to count as touching,
/// paper mm: closer than that their hatchings read as one.
pub const TOUCHING: f64 = 0.5;

/// The direction and spacing of a cut face's hatch lines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HatchPattern {
    pub angle: HatchAngle,
    /// Between the lines, paper mm.
    pub spacing: f64,
}

impl Default for HatchPattern {
    /// The plain hatching: 45° at [`HATCH_SPACING`].
    fn default() -> Self {
        Self {
            angle: HatchAngle::Deg45,
            spacing: HATCH_SPACING,
        }
    }
}

impl HatchPattern {
    fn same(&self, other: &Self) -> bool {
        self.angle == other.angle && (self.spacing - other.spacing).abs() < 1e-9
    }
}

/// The patterns given in turn to touching bodies: both directions at the
/// plain spacing, then wider, then closer.
pub const PALETTE: [HatchPattern; 6] = [
    HatchPattern {
        angle: HatchAngle::Deg45,
        spacing: HATCH_SPACING,
    },
    HatchPattern {
        angle: HatchAngle::Deg135,
        spacing: HATCH_SPACING,
    },
    HatchPattern {
        angle: HatchAngle::Deg45,
        spacing: 4.0,
    },
    HatchPattern {
        angle: HatchAngle::Deg135,
        spacing: 4.0,
    },
    HatchPattern {
        angle: HatchAngle::Deg45,
        spacing: 1.5,
    },
    HatchPattern {
        angle: HatchAngle::Deg135,
        spacing: 1.5,
    },
];

/// One hatched view's cut faces, for [`assign`].
#[derive(Debug, Clone)]
pub struct CutView<'a> {
    /// In view coordinates.
    pub faces: &'a [CutFace],
    /// The body each face is of: its index among the sheet's bodies; None
    /// (or past the end) when not known.
    pub bodies: Vec<Option<usize>>,
    /// Sheet millimetres per view millimetre.
    pub scale: f64,
}

/// What a sheet's choices fix of a body's pattern: its direction, its
/// spacing, or both.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Fixed {
    pub angle: Option<HatchAngle>,
    pub spacing: Option<f64>,
}

/// The pattern of every body cut in `views` (by its index among the
/// sheet's bodies): one per body for all the views, those `fixed` fixes
/// as chosen, the others each the first of [`PALETTE`] (with what is fixed
/// of it) that no body it touches has.
pub fn assign(
    views: &[CutView<'_>],
    fixed: &BTreeMap<usize, Fixed>,
) -> BTreeMap<usize, HatchPattern> {
    let mut cut: BTreeSet<usize> = BTreeSet::new();
    for view in views {
        cut.extend(view.bodies.iter().flatten().copied());
    }
    let touch = touching(views);
    let neighbours = |b: usize| {
        touch
            .iter()
            .filter_map(move |&(x, y)| (x == b).then_some(y).or((y == b).then_some(x)))
    };
    let mut out: BTreeMap<usize, HatchPattern> = BTreeMap::new();
    // Those fixed whole first, so that the others keep clear of them.
    let whole = |b: &usize| {
        fixed
            .get(b)
            .and_then(|f| Some((f.angle?, f.spacing?)))
            .map(|(angle, spacing)| HatchPattern { angle, spacing })
    };
    for b in &cut {
        if let Some(pattern) = whole(b) {
            out.insert(*b, pattern);
        }
    }
    for b in &cut {
        if out.contains_key(b) {
            continue;
        }
        let own = fixed.get(b).copied().unwrap_or_default();
        let candidates: Vec<HatchPattern> = PALETTE
            .iter()
            .map(|p| HatchPattern {
                angle: own.angle.unwrap_or(p.angle),
                spacing: own.spacing.unwrap_or(p.spacing),
            })
            .collect();
        let taken: Vec<HatchPattern> = neighbours(*b)
            .filter_map(|n| out.get(&n).copied())
            .collect();
        let pattern = candidates
            .iter()
            .find(|c| !taken.iter().any(|t| t.same(c)))
            .unwrap_or(&candidates[0]);
        out.insert(*b, *pattern);
    }
    out
}

/// The pairs of bodies (the lower index first) whose cut faces touch in
/// some view: within [`TOUCHING`] of each other on the sheet.
pub fn touching(views: &[CutView<'_>]) -> BTreeSet<(usize, usize)> {
    let mut out = BTreeSet::new();
    for view in views {
        let tolerance = if view.scale.is_finite() && view.scale > 0.0 {
            TOUCHING / view.scale
        } else {
            TOUCHING
        };
        let boxes: Vec<[P2; 2]> = view.faces.iter().map(face_box).collect();
        for i in 0..view.faces.len() {
            let Some(a) = view.bodies.get(i).copied().flatten() else {
                continue;
            };
            for j in i + 1..view.faces.len() {
                let Some(b) = view.bodies.get(j).copied().flatten() else {
                    continue;
                };
                if a == b || out.contains(&(a.min(b), a.max(b))) {
                    continue;
                }
                if boxes_near(&boxes[i], &boxes[j], tolerance)
                    && faces_touch(&view.faces[i], &view.faces[j], tolerance)
                {
                    out.insert((a.min(b), a.max(b)));
                }
            }
        }
    }
    out
}

fn face_box(face: &CutFace) -> [P2; 2] {
    let mut b = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
    for p in face.iter().flatten() {
        for k in 0..2 {
            b[0][k] = b[0][k].min(p[k]);
            b[1][k] = b[1][k].max(p[k]);
        }
    }
    b
}

fn boxes_near(a: &[P2; 2], b: &[P2; 2], tolerance: f64) -> bool {
    (0..2).all(|k| a[0][k] <= b[1][k] + tolerance && b[0][k] <= a[1][k] + tolerance)
}

/// Whether a point of either face's loops lies within `tolerance` of the
/// other's loops.
fn faces_touch(a: &CutFace, b: &CutFace, tolerance: f64) -> bool {
    near_loops(a, b, tolerance) || near_loops(b, a, tolerance)
}

fn near_loops(points: &CutFace, loops: &CutFace, tolerance: f64) -> bool {
    let bounds = face_box(loops);
    let t2 = tolerance * tolerance;
    points.iter().flatten().any(|p| {
        (0..2).all(|k| p[k] >= bounds[0][k] - tolerance && p[k] <= bounds[1][k] + tolerance)
            && loops.iter().any(|lp| {
                (0..lp.len()).any(|i| segment_distance2(*p, lp[i], lp[(i + 1) % lp.len()]) <= t2)
            })
    })
}

/// The square of the distance from `p` to the segment from `a` to `b`.
fn segment_distance2(p: P2, a: P2, b: P2) -> f64 {
    let d = [b[0] - a[0], b[1] - a[1]];
    let w = [p[0] - a[0], p[1] - a[1]];
    let l2 = d[0] * d[0] + d[1] * d[1];
    let t = if l2 > 0.0 {
        ((w[0] * d[0] + w[1] * d[1]) / l2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let q = [w[0] - t * d[0], w[1] - t * d[1]];
    q[0] * q[0] + q[1] * q[1]
}

/// Hatches a face's loops (sheet points) in `pattern`, even-odd.
pub fn draw(group: &mut Group, loops: &[Vec<P2>], pattern: HatchPattern) {
    // Turned by the pattern's angle backwards the hatch lines are
    // horizontal (the cosine and the negated sine, exactly, so that the
    // plain hatching stays as it was drawn before).
    let (c, s) = match pattern.angle {
        HatchAngle::Deg45 => (FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
        HatchAngle::Deg135 => (-FRAC_1_SQRT_2, -FRAC_1_SQRT_2),
    };
    let turn = |p: P2| [p[0] * c - p[1] * s, p[0] * s + p[1] * c];
    let back = |p: P2| [p[0] * c + p[1] * s, -p[0] * s + p[1] * c];
    let spacing = if pattern.spacing.is_finite() && pattern.spacing > 0.0 {
        pattern.spacing
    } else {
        HATCH_SPACING
    };
    let turned: Vec<Vec<P2>> = loops
        .iter()
        .map(|l| l.iter().map(|p| turn(*p)).collect())
        .collect();
    let mut low = f64::INFINITY;
    let mut high = f64::NEG_INFINITY;
    for p in turned.iter().flatten() {
        low = low.min(p[1]);
        high = high.max(p[1]);
    }
    if high.partial_cmp(&low) != Some(std::cmp::Ordering::Greater) {
        return;
    }
    let mut y = (low / spacing).floor() * spacing + spacing / 2.0;
    while y < high {
        let mut xs = Vec::new();
        for lp in &turned {
            for i in 0..lp.len() {
                let p = lp[i];
                let q = lp[(i + 1) % lp.len()];
                if (p[1] <= y) != (q[1] <= y) {
                    xs.push(p[0] + (y - p[1]) / (q[1] - p[1]) * (q[0] - p[0]));
                }
            }
        }
        xs.sort_by(f64::total_cmp);
        for pair in xs.as_chunks::<2>().0 {
            group.line(Pen::Hatch, back([pair[0], y]), back([pair[1], y]));
        }
        y += spacing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sheet::Item;

    fn square(x: f64, y: f64, w: f64, h: f64) -> CutFace {
        vec![vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]]]
    }

    /// Three cut faces side by side, the first two touching and the third
    /// apart: the touching ones get both directions, the one apart the
    /// plain hatching; the same bodies in a second view keep their
    /// patterns (mitcad#3135).
    #[test]
    fn touching_bodies_alternate_and_keep_their_patterns() {
        let faces = [
            square(0.0, 0.0, 10.0, 10.0),
            square(10.0, 0.0, 10.0, 10.0),
            square(40.0, 0.0, 10.0, 10.0),
        ];
        let other = [square(0.0, 0.0, 5.0, 5.0), square(100.0, 0.0, 5.0, 5.0)];
        let views = [
            CutView {
                faces: &faces,
                bodies: vec![Some(0), Some(1), Some(2)],
                scale: 1.0,
            },
            CutView {
                faces: &other,
                bodies: vec![Some(1), Some(0)],
                scale: 2.0,
            },
        ];
        let patterns = assign(&views, &BTreeMap::new());
        assert_eq!(patterns[&0], PALETTE[0]);
        assert_eq!(patterns[&1].angle, HatchAngle::Deg135);
        assert_eq!(patterns[&2], HatchPattern::default());
        assert_eq!(touching(&views), BTreeSet::from([(0, 1)]));
    }

    /// A pattern fixed by the sheet's choices holds, and the body touching
    /// it takes another; a body with only its direction fixed takes a
    /// spacing its neighbour has not.
    #[test]
    fn fixed_patterns_hold_and_neighbours_keep_clear() {
        let faces = [
            square(0.0, 0.0, 10.0, 10.0),
            square(10.0, 0.0, 10.0, 10.0),
            square(20.0, 0.0, 10.0, 10.0),
        ];
        let views = [CutView {
            faces: &faces,
            bodies: vec![Some(0), Some(1), Some(2)],
            scale: 1.0,
        }];
        let fixed = BTreeMap::from([
            (
                1,
                Fixed {
                    angle: Some(HatchAngle::Deg45),
                    spacing: Some(HATCH_SPACING),
                },
            ),
            (
                2,
                Fixed {
                    angle: Some(HatchAngle::Deg45),
                    spacing: None,
                },
            ),
        ]);
        let patterns = assign(&views, &fixed);
        assert_eq!(patterns[&1], PALETTE[0]);
        assert_eq!(patterns[&0].angle, HatchAngle::Deg135);
        assert_eq!(patterns[&2].angle, HatchAngle::Deg45);
        assert!((patterns[&2].spacing - HATCH_SPACING).abs() > 0.1);
    }

    /// The lines of a 135° pattern fall to the right, those of the plain
    /// one rise, each at its spacing across the lines.
    #[test]
    fn a_pattern_draws_its_direction_and_spacing() {
        let face = square(0.0, 0.0, 20.0, 20.0);
        for (pattern, rising) in [
            (HatchPattern::default(), true),
            (
                HatchPattern {
                    angle: HatchAngle::Deg135,
                    spacing: 4.0,
                },
                false,
            ),
        ] {
            let mut g = Group::new("hatch");
            draw(&mut g, &face, pattern);
            let lines: Vec<(P2, P2)> = g
                .items
                .iter()
                .filter_map(|item| match item {
                    Item::Line { a, b, .. } => Some((*a, *b)),
                    _ => None,
                })
                .collect();
            assert!(!lines.is_empty());
            for (a, b) in &lines {
                let slope = (b[1] - a[1]) / (b[0] - a[0]);
                assert!(
                    (slope - if rising { 1.0 } else { -1.0 }).abs() < 1e-9,
                    "{slope}"
                );
            }
            // Across the square's diagonal of 20√2 at the spacing.
            let expected = (20.0 * std::f64::consts::SQRT_2 / pattern.spacing).round();
            assert!(
                (lines.len() as f64 - expected).abs() <= 1.0,
                "{} {expected}",
                lines.len()
            );
        }
    }
}
