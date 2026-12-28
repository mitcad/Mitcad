// SPDX-License-Identifier: MIT
//! Offset and angled sections (mitcad#3954): section views whose cutting
//! line on their parent has more than one leg.
//!
//! An **offset section** runs in cutting legs along its line at different
//! depths, joined by jogs across it: one view along the common direction of
//! sight shows every leg's cut, and the jogs, being transitions, draw no
//! line across the cut. An **angled section** (an aligned section) has two
//! cutting legs or more (mitcad#6983), each meeting the one before it at a
//! bend at an angle: the view looks square to the first, and every other
//! leg's cut is turned about its bends into the first leg's plane so that
//! it shows in its true shape.
//!
//! A path is kept as its corners in the model's coordinates (points of the
//! line on the parent, anywhere along the parent's direction of sight),
//! with the section's origin at its first corner and its normal the first
//! leg's: the cut stays where it is when the parent turns on the sheet, as
//! a straight section's plane does.

use serde::{Deserialize, Serialize};

use super::def::section_plane;
use super::{AlignedCut, AlignedLeg, CutPath, OffsetLeg, P2, ViewSpec, cross, dot, unit};
use crate::datum::Vec3;

/// How close two lengths along or across a cutting line count as the same,
/// mm.
const SAME: f64 = 1e-6;

/// The least sine of the angle between an angled section's legs (about a
/// degree): legs nearer in line than that make no bend.
const MIN_BEND_SINE: f64 = 0.017;

/// The kind of a cutting line of more than one leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SectionPathKind {
    /// Legs along the line at different depths, joined by jogs across it
    /// (Offset Section).
    Offset,
    /// Legs meeting at bends at an angle, two or more (Angled Section).
    Angled,
}

impl SectionPathKind {
    /// Its name in commands and files.
    pub fn key(self) -> &'static str {
        match self {
            Self::Offset => "offset",
            Self::Angled => "angled",
        }
    }
}

/// A section's cutting line of more than one leg on its parent
/// (mitcad#3954).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SectionPath {
    pub kind: SectionPathKind,
    /// Its corners from the line's start to its end, three at least, in
    /// the model's coordinates (mm): an offset section's legs in turn along
    /// its line and across it, starting and ending along it; an angled
    /// section's start, bends and end.
    pub corners: Vec<Vec3>,
}

fn sub(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn length(v: Vec3) -> f64 {
    dot(v, v).sqrt()
}

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot2(a: P2, b: P2) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn unit2(v: P2) -> Option<P2> {
    let l = dot2(v, v).sqrt();
    (l > SAME).then(|| [v[0] / l, v[1] / l])
}

impl SectionPath {
    /// The cut the kernel makes along it ([`CutPath`]) for a section whose
    /// plane is its first leg's (`origin`, `normal`), drawn on a parent
    /// that looks along `-eye`; limited to its line (`bounded`), its first
    /// leg starts at its first corner and its last ends at its last, else
    /// they run on across everything. Why it cannot cut, if it cannot.
    pub fn cut(
        &self,
        origin: Vec3,
        normal: Vec3,
        eye: Vec3,
        bounded: bool,
    ) -> Result<CutPath, String> {
        if self.corners.len() < 3 || !self.corners.iter().flatten().all(|v| v.is_finite()) {
            return Err("a section line of more than one leg has three corners or more".to_owned());
        }
        // In the parent's plane: their parts along its direction left out.
        let flat = |v: Vec3| {
            let e = dot(v, eye);
            [v[0] - e * eye[0], v[1] - e * eye[1], v[2] - e * eye[2]]
        };
        let first = unit(flat(sub(self.corners[1], self.corners[0])))
            .ok_or_else(|| "a section line's legs have a length".to_owned())?;
        if dot(first, normal).abs() > SAME {
            return Err("a section's plane runs along its line's first leg".to_owned());
        }
        match self.kind {
            SectionPathKind::Offset => {
                let along = unit(cross(normal, eye))
                    .ok_or_else(|| "a section's plane holds its parent's direction".to_owned())?;
                let mut legs: Vec<OffsetLeg> = Vec::new();
                for w in self.corners.windows(2) {
                    let d = sub(w[1], w[0]);
                    let (dt, dd) = (dot(d, along), dot(d, normal));
                    if dd.abs() <= SAME && dt.abs() > SAME {
                        let t0 = dot(sub(w[0], origin), along);
                        let t1 = dot(sub(w[1], origin), along);
                        legs.push(OffsetLeg {
                            depth: dot(sub(w[0], origin), normal),
                            from: t0.min(t1),
                            to: t0.max(t1),
                        });
                    } else if !(dt.abs() <= SAME && dd.abs() > SAME) {
                        return Err(
                            "an offset section's legs run along its line or across it".to_owned()
                        );
                    }
                }
                if legs.len() < 2 {
                    return Err(
                        "an offset section has legs along its line at two depths at least"
                            .to_owned(),
                    );
                }
                legs.sort_by(|a, b| a.from.total_cmp(&b.from));
                if legs
                    .windows(2)
                    .any(|pair| (pair[1].from - pair[0].to).abs() > SAME)
                {
                    return Err(
                        "an offset section's legs along its line follow one another".to_owned()
                    );
                }
                if !bounded {
                    legs[0].from = f64::NEG_INFINITY;
                    if let Some(last) = legs.last_mut() {
                        last.to = f64::INFINITY;
                    }
                }
                Ok(CutPath::Offset { along, legs })
            }
            SectionPathKind::Angled => {
                // Every leg's normal on the same side of the line as the
                // first's.
                let side = if dot(normal, cross(eye, first)) < 0.0 {
                    -1.0
                } else {
                    1.0
                };
                let last = self.corners.len() - 2;
                let mut legs: Vec<AlignedLeg> = Vec::with_capacity(last + 1);
                for (k, w) in self.corners.windows(2).enumerate() {
                    let run = flat(sub(w[1], w[0]));
                    let along = unit(run)
                        .ok_or_else(|| "a section line's legs have a length".to_owned())?;
                    if legs
                        .last()
                        .is_some_and(|before| length(cross(before.along, along)) < MIN_BEND_SINE)
                    {
                        return Err("an angled section's legs meet at an angle".to_owned());
                    }
                    let square = if k == 0 {
                        normal
                    } else {
                        unit(cross(eye, along))
                            .ok_or_else(|| "a section line's legs have a length".to_owned())?
                            .map(|v| v * side)
                    };
                    legs.push(AlignedLeg {
                        start: w[0],
                        along,
                        normal: square,
                        from: if k == 0 && !bounded {
                            f64::NEG_INFINITY
                        } else {
                            0.0
                        },
                        to: if k == last && !bounded {
                            f64::INFINITY
                        } else {
                            length(run)
                        },
                    });
                }
                Ok(CutPath::Aligned(AlignedCut { axis: eye, legs }))
            }
        }
    }

    /// The direction of sight's normal at its line's end when it differs
    /// from the plane's: an angled section's last leg's normal.
    pub fn end_normal(&self, origin: Vec3, normal: Vec3, eye: Vec3) -> Option<Vec3> {
        match self.cut(origin, normal, eye, false) {
            Ok(CutPath::Aligned(a)) => a.legs.last().map(|leg| leg.normal),
            _ => None,
        }
    }
}

/// The corners of a cutting line clicked on a view (its coordinates) made
/// a path of `kind`: an angled section's distinct corners (three at least)
/// as they are; an offset section's legs squared to run along its line (`along`,
/// or its first leg's direction when None) or across it, legs running the
/// same way joined, and jogs at its ends left out. Why they make none, if
/// they do not.
pub fn squared(kind: SectionPathKind, points: &[P2], along: Option<P2>) -> Result<Vec<P2>, String> {
    let mut clicks: Vec<P2> = Vec::new();
    for p in points {
        if !p.iter().all(|v| v.is_finite()) {
            return Err("a section line's corners are points".to_owned());
        }
        if clicks
            .last()
            .is_none_or(|q| dot2(sub2(*p, *q), sub2(*p, *q)).sqrt() > SAME)
        {
            clicks.push(*p);
        }
    }
    match kind {
        SectionPathKind::Angled => {
            if clicks.len() < 3 {
                return Err(
                    "an angled section's line has two legs or more: three corners at least"
                        .to_owned(),
                );
            }
            for w in clicks.windows(3) {
                let (Some(u), Some(v)) = (unit2(sub2(w[1], w[0])), unit2(sub2(w[2], w[1]))) else {
                    return Err("a section line's legs have a length".to_owned());
                };
                if (u[0] * v[1] - u[1] * v[0]).abs() < MIN_BEND_SINE {
                    return Err("an angled section's legs meet at an angle".to_owned());
                }
            }
            Ok(clicks)
        }
        SectionPathKind::Offset => {
            let no_path = || {
                "an offset section has legs along its line at two depths at least, joined across it"
                    .to_owned()
            };
            if clicks.len() < 2 {
                return Err(no_path());
            }
            let u = along
                .and_then(unit2)
                .or_else(|| unit2(sub2(clicks[1], clicks[0])))
                .ok_or_else(no_path)?;
            let w = [-u[1], u[0]];
            let mut out: Vec<P2> = vec![clicks[0]];
            // Each leg's way: true along the line, false across it.
            let mut ways: Vec<bool> = Vec::new();
            for q in &clicks[1..] {
                let last = out[out.len() - 1];
                let d = sub2(*q, last);
                let (du, dw) = (dot2(d, u), dot2(d, w));
                let lengthwise = du.abs() >= dw.abs();
                let step = if lengthwise {
                    [u[0] * du, u[1] * du]
                } else {
                    [w[0] * dw, w[1] * dw]
                };
                if dot2(step, step).sqrt() <= SAME {
                    continue;
                }
                let next = [last[0] + step[0], last[1] + step[1]];
                if ways.last() == Some(&lengthwise) {
                    // The same way again: one leg.
                    let n = out.len();
                    out[n - 1] = next;
                    let leg = sub2(out[n - 1], out[n - 2]);
                    if dot2(leg, leg).sqrt() <= SAME {
                        out.pop();
                        ways.pop();
                    }
                } else {
                    out.push(next);
                    ways.push(lengthwise);
                }
            }
            while ways.first() == Some(&false) {
                ways.remove(0);
                out.remove(0);
            }
            while ways.last() == Some(&false) {
                ways.pop();
                out.pop();
            }
            let runs: Vec<f64> = out
                .windows(2)
                .zip(&ways)
                .filter(|(_, lengthwise)| **lengthwise)
                .map(|(w, _)| dot2(sub2(w[1], w[0]), u))
                .collect();
            if runs.len() < 2 {
                return Err(no_path());
            }
            if !(runs.iter().all(|d| *d > 0.0) || runs.iter().all(|d| *d < 0.0)) {
                return Err("an offset section's legs along its line all run one way".to_owned());
            }
            Ok(out)
        }
    }
}

/// Points of a view (`spec`'s coordinates) in the model: on the plane
/// through the origin square to its direction.
pub fn corners_of(spec: &ViewSpec, points: &[P2]) -> Vec<Vec3> {
    let (x, y) = (spec.x_axis, spec.y_axis());
    points
        .iter()
        .map(|p| std::array::from_fn(|k| p[0] * x[k] + p[1] * y[k]))
        .collect()
}

/// A section along a path on its parent view `spec`: its plane's origin
/// (the first corner) and normal (the first leg's, turned a quarter to its
/// left, `flip`: to its right, as [`section_plane`] turns it), the span of
/// its corners along its line from the origin, and the path. `points` are
/// [`squared`]'s.
pub fn plane_of(
    spec: &ViewSpec,
    kind: SectionPathKind,
    points: &[P2],
    flip: bool,
) -> Result<(Vec3, Vec3, [f64; 2], SectionPath), String> {
    if points.len() < 3 {
        return Err("a section line of more than one leg has three corners or more".to_owned());
    }
    let (origin, normal, _) = section_plane(spec, points[0], points[1], flip)
        .ok_or_else(|| "a section line has a length".to_owned())?;
    let corners = corners_of(spec, points);
    let line = cross(normal, spec.toward_eye);
    let mut span = [f64::INFINITY, f64::NEG_INFINITY];
    for c in &corners {
        let t = dot(sub(*c, origin), line);
        span = [span[0].min(t), span[1].max(t)];
    }
    let path = SectionPath { kind, corners };
    path.cut(origin, normal, spec.toward_eye, false)?;
    Ok((origin, normal, span, path))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn front() -> ViewSpec {
        // Seen from -Y: x along +X, y along +Z.
        ViewSpec {
            toward_eye: [0.0, -1.0, 0.0],
            x_axis: [1.0, 0.0, 0.0],
            hidden: false,
            smooth: false,
            exact: true,
            quick: true,
            section: None,
            deflection: 0.01,
            scale: None,
            uncut: Vec::new(),
            local: Vec::new(),
            section_path: None,
        }
    }

    /// Clicks a little off square make an offset path of legs along the
    /// line and across it, the jog clicked at its end left out.
    #[test]
    fn offset_clicks_are_squared() {
        let points = [
            [0.0, 0.0],
            [10.0, 0.2],
            [10.3, 5.0],
            [20.0, 5.0],
            [20.0, 9.0],
        ];
        let out = squared(SectionPathKind::Offset, &points, None).unwrap();
        assert_eq!(out.len(), 4, "{out:?}");
        let u = unit2(sub2(out[1], out[0])).unwrap();
        for w in out.windows(2) {
            let d = unit2(sub2(w[1], w[0])).unwrap();
            let c = dot2(d, u).abs();
            assert!(c < 1e-9 || (c - 1.0).abs() < 1e-9, "{out:?}");
        }
        // One leg along the line only: no offset section.
        assert!(squared(SectionPathKind::Offset, &[[0.0, 0.0], [10.0, 0.0]], None).is_err());
        // Legs along it running both ways: none either.
        assert!(
            squared(
                SectionPathKind::Offset,
                &[[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [2.0, 5.0]],
                None
            )
            .is_err()
        );
    }

    /// An offset path cuts in legs following one another along its line,
    /// each at its own depth, open at its ends unless bounded.
    #[test]
    fn an_offset_path_cuts_in_legs() {
        let spec = front();
        let points = [[0.0, 0.0], [10.0, 0.0], [10.0, 5.0], [20.0, 5.0]];
        let (origin, normal, span, path) =
            plane_of(&spec, SectionPathKind::Offset, &points, false).unwrap();
        assert_eq!(origin, [0.0, 0.0, 0.0]);
        let CutPath::Offset { along, legs } =
            path.cut(origin, normal, spec.toward_eye, false).unwrap()
        else {
            panic!("an offset cut");
        };
        assert_eq!(legs.len(), 2);
        assert!(legs[0].from.is_infinite() && legs[1].to.is_infinite());
        assert!((legs[0].to - legs[1].from).abs() < 1e-12);
        assert!((legs[0].depth - legs[1].depth).abs() > 4.9);
        assert!((span[1] - span[0] - 20.0).abs() < 1e-9);
        assert!(dot(along, normal).abs() < 1e-12);
        let CutPath::Offset { legs, .. } = path.cut(origin, normal, spec.toward_eye, true).unwrap()
        else {
            panic!("an offset cut");
        };
        assert!((legs[1].to - legs[0].from - 20.0).abs() < 1e-9);
    }

    /// An angled path's second leg cuts on the same side as its first, and
    /// legs in line make no bend.
    #[test]
    fn an_angled_path_bends() {
        let spec = front();
        let points = [[0.0, 0.0], [10.0, 0.0], [20.0, 10.0]];
        for flip in [false, true] {
            let (origin, normal, _, path) =
                plane_of(&spec, SectionPathKind::Angled, &points, flip).unwrap();
            let CutPath::Aligned(cut) = path.cut(origin, normal, spec.toward_eye, false).unwrap()
            else {
                panic!("an aligned cut");
            };
            let [first, second] = cut.legs[..] else {
                panic!("two legs: {cut:?}");
            };
            assert!(first.from.is_infinite() && second.to.is_infinite());
            assert!((first.to - 10.0).abs() < 1e-9 && second.from == 0.0);
            // Both normals on one side of the line: turning the second leg
            // onto the first's line turns its normal onto the first's.
            let turned = dot(
                cross(first.along, normal),
                cross(second.along, second.normal),
            );
            assert!(turned > 0.99, "{turned}");
            assert_eq!(
                path.end_normal(origin, normal, spec.toward_eye),
                Some(second.normal)
            );
        }
        assert!(
            squared(
                SectionPathKind::Angled,
                &[[0.0, 0.0], [10.0, 0.0], [20.0, 0.0]],
                None
            )
            .is_err()
        );
    }

    /// An angled path of three bends cuts in four legs, each starting where
    /// the one before it ends, all their normals on one side of the line;
    /// limited to its line it starts and ends at its own ends
    /// (mitcad#6983).
    #[test]
    fn an_angled_path_bends_more_than_once() {
        let spec = front();
        let points = [
            [0.0, 0.0],
            [10.0, 0.0],
            [20.0, 10.0],
            [30.0, 10.0],
            [40.0, 0.0],
        ];
        assert_eq!(
            squared(SectionPathKind::Angled, &points, None).unwrap(),
            points
        );
        for flip in [false, true] {
            let (origin, normal, _, path) =
                plane_of(&spec, SectionPathKind::Angled, &points, flip).unwrap();
            let cut = |bounded: bool| match path.cut(origin, normal, spec.toward_eye, bounded) {
                Ok(CutPath::Aligned(cut)) => cut,
                other => panic!("an aligned cut: {other:?}"),
            };
            let open = cut(false);
            assert_eq!(open.legs.len(), 4);
            assert!(open.legs[0].from.is_infinite() && open.legs[3].to.is_infinite());
            let square = cross(open.legs[0].along, open.legs[0].normal);
            for w in open.legs.windows(2) {
                let end: Vec3 = std::array::from_fn(|k| w[0].start[k] + w[0].along[k] * w[0].to);
                assert!(length(sub(end, w[1].start)) < 1e-9, "{open:?}");
                assert!(dot(square, cross(w[1].along, w[1].normal)) > 0.99);
            }
            let bounded = cut(true);
            assert_eq!(bounded.legs[0].from, 0.0);
            assert!((bounded.legs[3].to - 200f64.sqrt()).abs() < 1e-9);
        }
        // Two legs in line anywhere along it make no bend.
        assert!(
            squared(
                SectionPathKind::Angled,
                &[[0.0, 0.0], [10.0, 0.0], [20.0, 10.0], [30.0, 20.0]],
                None
            )
            .is_err()
        );
    }
}
