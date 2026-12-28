// SPDX-License-Identifier: MIT
//! Outlines of grooving, parting and threading tools for a picture, as
//! [`InsertGeometry::outline`](super::InsertGeometry::outline) has them for
//! turning tools and boring bars: the insert and its holder as `[x, z]`
//! polygons from the controlled point.
//!
//! These tools keep no insert or holder code, so only what cuts is to
//! size: a grooving or parting insert's width and corners, a thread's
//! angle and tip, how deep the tool reaches, the holder's size. The rest
//! has the proportions such tools have. The controlled point is the one
//! the operations move: a grooving or parting insert's corner towards the
//! chuck (also of a left-hand tool), a threading insert's tip.

use super::ToolOutline;
use super::insert::round_corners;

/// Steps of a rounded corner or tip.
const STEPS: u32 = 8;

/// The holder of a grooving, parting or threading tool.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OutlineHolder {
    /// The shank's width or the bar's diameter (mm).
    pub size: f64,
    /// A bar along the axis, cutting in a bore (drawn below the axis).
    pub inside: bool,
    /// The holder lies towards the chuck.
    pub left_hand: bool,
}

impl OutlineHolder {
    fn size(&self) -> f64 {
        if self.size.is_finite() && self.size > 0.0 {
            self.size
        } else {
            20.0
        }
    }

    /// `[x, z]` of `(z, x)` points of a right-hand outside tool, a
    /// left-hand one mirrored about `middle`.
    fn put(&self, points: &[(f64, f64)], middle: f64) -> Vec<[f64; 2]> {
        let xs = if self.inside { -1.0 } else { 1.0 };
        points
            .iter()
            .map(|&(z, x)| [xs * x, if self.left_hand { 2.0 * middle - z } else { z }])
            .collect()
    }
}

/// Points of an arc round `(cz, cx)`, both ends included (degrees, 0 along
/// +z, 90 along +x).
fn arc(out: &mut Vec<(f64, f64)>, centre: (f64, f64), r: f64, from: f64, to: f64) {
    for i in 0..=STEPS {
        let a = (from + (to - from) * f64::from(i) / f64::from(STEPS)).to_radians();
        out.push((centre.0 + r * a.cos(), centre.1 + r * a.sin()));
    }
}

/// A grooving or parting tool: an insert `width` wide with its corners
/// rounded by `corner`, on a blade that reaches `reach` deep.
pub fn grooving_outline(
    width: f64,
    corner: f64,
    reach: f64,
    holder: &OutlineHolder,
) -> ToolOutline {
    let (w, size) = (width, holder.size().max(width));
    let r = corner.clamp(0.0, w / 2.0);
    // The insert: its front edge, its sides leaning in behind it.
    let long = if holder.inside {
        (4.0 * w).min(reach + 0.8 * size).max(2.0 * w)
    } else {
        4.0 * w
    };
    let (thin, back) = (0.075 * w, 1.5 * w);
    let mut insert = vec![(thin, long), (thin, back)];
    if r > 0.0 {
        arc(&mut insert, (r, r), r, 180.0, 270.0);
        arc(&mut insert, (w - r, r), r, 270.0, 360.0);
    } else {
        insert.extend([(0.0, 0.0), (w, 0.0)]);
    }
    insert.extend([(w - thin, back), (w - thin, long)]);
    // The blade, narrower than the insert, flush with the holder's side.
    let (left, right, tip) = (0.1 * w, 0.9 * w, w.min(0.5 * reach));
    let (end, high) = if holder.inside {
        (left + 3.0 * size, reach + size)
    } else {
        (left + size, reach + 1.2 * size)
    };
    let body = [
        (left, tip),
        (right, tip),
        (right, reach),
        (end, reach),
        (end, high),
        (left, high),
    ];
    ToolOutline {
        insert: holder.put(&insert, w / 2.0),
        holder: holder.put(&body, w / 2.0),
    }
}

/// A threading tool: a three-cornered insert lying flat, its tooth of the
/// included `angle` (degrees) with its tip rounded by `tip_radius`, `depth`
/// high.
pub fn threading_outline(
    angle: f64,
    tip_radius: f64,
    depth: f64,
    holder: &OutlineHolder,
) -> ToolOutline {
    let size = holder.size();
    let half = (angle.clamp(1.0, 179.0) / 2.0).to_radians();
    let sin = half.sin();
    // The tip's arc ends on the flanks within the tooth.
    let r = tip_radius.max(0.0).min(0.9 * depth / (1.0 - sin));
    // The flanks meet below the rounded tip, which is the controlled point.
    let sharp = r - r / sin;
    let foot = (depth - sharp) * half.tan();
    let edge = (8.0 * depth).min(size).max(3.0 * foot);
    // The tooth is near the insert's end towards the chuck.
    let start = -(foot + 0.08 * edge);
    let mut insert = vec![(-foot, depth)];
    if r > 0.0 {
        let flank = half.to_degrees();
        arc(&mut insert, (0.0, r), r, 180.0 + flank, 360.0 - flank);
    } else {
        insert.push((0.0, 0.0));
    }
    insert.push((foot, depth));
    let corners = [
        (start + edge, depth),
        (start + edge / 2.0, depth + edge * 60f64.to_radians().sin()),
        (start, depth),
    ];
    insert.extend(round_corners(&corners, 0.04 * edge).0);
    let (left, low) = (start + 0.1 * edge, depth + 0.15 * edge);
    let (end, high) = if holder.inside {
        (left + 3.0 * size, low + size)
    } else {
        (left + size, depth + edge + 0.8 * size)
    };
    let body = [(left, low), (end, low), (end, high), (left, high)];
    ToolOutline {
        insert: holder.put(&insert, 0.0),
        holder: holder.put(&body, 0.0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const RIGHT: OutlineHolder = OutlineHolder {
        size: 16.0,
        inside: false,
        left_hand: false,
    };
    const LEFT: OutlineHolder = OutlineHolder {
        left_hand: true,
        ..RIGHT
    };
    const BAR: OutlineHolder = OutlineHolder {
        inside: true,
        ..RIGHT
    };

    /// `[x min, x max, z min, z max]`.
    fn extent(points: &[[f64; 2]]) -> [f64; 4] {
        points.iter().fold(
            [
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ],
            |e, p| {
                [
                    e[0].min(p[0]),
                    e[1].max(p[0]),
                    e[2].min(p[1]),
                    e[3].max(p[1]),
                ]
            },
        )
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "{a} is not {b}");
    }

    #[test]
    fn a_grooving_insert_is_as_wide_as_it_cuts_from_its_corner_at_the_chuck() {
        for holder in [RIGHT, LEFT] {
            let o = grooving_outline(3.0, 0.2, 16.0, &holder);
            let e = extent(&o.insert);
            near(e[0], 0.0);
            near(e[2], 0.0);
            near(e[3], 3.0);
            // The blade reaches as deep as the tool, narrower than the
            // insert, before the shank widens.
            let blade: Vec<_> = o.holder.iter().filter(|p| p[0] < 16.0 - 1e-9).collect();
            assert!(blade.iter().all(|p| p[1] > 0.0 && p[1] < 3.0), "{blade:?}");
        }
        // The shank away from the chuck, a left-hand one towards it.
        let right = extent(&grooving_outline(3.0, 0.2, 16.0, &RIGHT).holder);
        let left = extent(&grooving_outline(3.0, 0.2, 16.0, &LEFT).holder);
        near(right[2], 0.3);
        near(right[3], 16.3);
        near(left[2], 3.0 - 16.3);
        near(left[3], 2.7);
    }

    #[test]
    fn a_grooving_insert_s_corners_are_rounded_or_sharp() {
        let round = grooving_outline(3.0, 0.4, 16.0, &RIGHT).insert;
        assert!(round.iter().all(|p| p[0].hypot(p[1]) > 0.1), "{round:?}");
        let sharp = grooving_outline(3.0, 0.0, 16.0, &RIGHT).insert;
        assert!(sharp.contains(&[0.0, 0.0]) && sharp.contains(&[0.0, 3.0]));
    }

    #[test]
    fn a_bar_lies_along_the_axis_below_it() {
        let groove = grooving_outline(2.0, 0.2, 3.0, &BAR);
        let thread = threading_outline(60.0, 0.07, 1.5, &BAR);
        for o in [&groove, &thread] {
            let (i, h) = (extent(&o.insert), extent(&o.holder));
            near(i[1], 0.0);
            assert!(h[1] < 0.0, "{h:?}");
            assert!(h[3] > 40.0, "{h:?}");
            // The insert does not stand out of the bar's far side.
            assert!(i[0] > h[0], "{i:?} {h:?}");
        }
        near(extent(&groove.holder)[0], -19.0);
    }

    #[test]
    fn a_threading_insert_has_its_angle_and_its_rounded_tip_at_zero() {
        for (angle, tip) in [(60.0, 0.07), (55.0, 0.2), (60.0, 0.0), (29.0, 0.0)] {
            for holder in [RIGHT, LEFT] {
                let o = threading_outline(angle, tip, 2.0, &holder);
                near(extent(&o.insert)[0], 0.0);
                // The flanks: from the tooth's foot down to the tip's arc.
                let tooth: Vec<_> = o.insert.iter().filter(|p| p[0] < 2.0 - 1e-9).collect();
                let foot = o
                    .insert
                    .iter()
                    .filter(|p| (p[0] - 2.0).abs() < 1e-9)
                    .map(|p| p[1].abs())
                    .fold(f64::INFINITY, f64::min);
                let end = tooth.first().unwrap();
                let slope = (foot - end[1].abs()) / (2.0 - end[0]);
                near(slope.atan().to_degrees(), angle / 2.0);
            }
        }
    }

    #[test]
    fn odd_sizes_still_give_an_outline() {
        let outlines = [
            grooving_outline(30.0, 15.0, 5.0, &BAR),
            grooving_outline(0.5, 0.25, 200.0, &RIGHT),
            threading_outline(119.0, 50.0, 4.0, &BAR),
            threading_outline(1.0, 0.0, 0.1, &LEFT),
            threading_outline(60.0, 0.1, 2.0, &OutlineHolder { size: 0.0, ..RIGHT }),
        ];
        for o in outlines {
            for polygon in [&o.insert, &o.holder] {
                assert!(polygon.len() >= 4);
                assert!(polygon.iter().flatten().all(|v| v.is_finite()));
            }
        }
    }
}
