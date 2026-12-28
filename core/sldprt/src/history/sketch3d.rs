// SPDX-License-Identifier: MIT
//! 3D sketches (`mo3DProfileFeature_c`) as the paths of sweeps and the guide
//! curves of lofts (mitcad#6526).
//!
//! Their entity records are laid out as a flat sketch's
//! ([`super::sketch`]), with these differences: a point keeps x, y and z in
//! the part's coordinates ([`super::sketch::points_3d`]); an arc's segment
//! keeps, after its sense (i32 1 or -1) and its centre's number (u16), the
//! number (u16) of a point on its axis, where a flat sketch's keeps
//! `fe ff ff ff`; a spline's control points have a z *(the private corpus:
//! two pipes' paths of lines, arcs and a spline, each spline from the one to
//! the other of its segment's points, each arc's ends at one radius about
//! its centre square to its axis)*.
//!
//! An arc of sense 1 goes counter-clockwise about its axis. One of sense -1
//! was seen once, going that way too as its smooth joint with the next arc
//! tells: the way it goes is taken from such a joint, and where there is
//! none it is not read.
//!
//! A spline that keeps the points it was drawn through but no curve is not
//! read: what the file's own spline does between them is not in it *(a
//! loft's four guide curves through twelve points each)*.
//!
//! The points are in metres, the curves made of them in millimetres.

use serde_json::{Value, json};

use super::sketch::{Segment3d, Shape3d};

type V = [f64; 3];

/// How near two curves' ends must be to join: the import's geometric
/// tolerance (metres).
const TOLERANCE: f64 = 1e-5;

fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V, b: V) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn length(a: V) -> f64 {
    dot(a, a).sqrt()
}

fn unit(a: V) -> Option<V> {
    let l = length(a);
    (l > 1e-12).then(|| a.map(|x| x / l))
}

fn near(a: V, b: V) -> bool {
    length(sub(a, b)) < TOLERANCE
}

fn mm(v: V) -> V {
    v.map(|x| x * 1000.0)
}

/// A curve of a path as it runs along it.
struct Run<'a> {
    from: V,
    to: V,
    forward: bool,
    shape: &'a Shape3d,
}

/// An arc about `centre` from its start, counter-clockwise about `normal` by
/// `angle`.
#[derive(Clone, Copy)]
struct Arc {
    centre: V,
    normal: V,
    angle: f64,
}

impl Run<'_> {
    /// The two arcs there are between its ends: the one counter-clockwise
    /// about its axis when it is run forwards, then the other one.
    fn arcs(&self, centre: V, axis: V) -> Option<[Arc; 2]> {
        let normal = unit(sub(axis, centre))?;
        let normal = if self.forward {
            normal
        } else {
            normal.map(|x| -x)
        };
        let (a, b) = (sub(self.from, centre), sub(self.to, centre));
        let turn = dot(cross(a, b), normal).atan2(dot(a, b));
        let full = std::f64::consts::TAU;
        let angle = if turn > 1e-9 { turn } else { turn + full };
        Some([
            Arc {
                centre,
                normal,
                angle,
            },
            Arc {
                centre,
                normal: normal.map(|x| -x),
                angle: full - angle,
            },
        ])
    }

    /// The directions it leaves its start and reaches its end in; none of an
    /// arc whose way is not told by its sense.
    fn tangents(&self) -> Option<[V; 2]> {
        match self.shape {
            Shape3d::Line => {
                let t = unit(sub(self.to, self.from))?;
                Some([t, t])
            }
            Shape3d::Arc {
                sense: 1,
                centre,
                axis,
            } => Some(self.along(self.arcs(*centre, *axis)?[0])?),
            Shape3d::Arc { .. } | Shape3d::Unread => None,
            Shape3d::Spline { poles, .. } => {
                let n = poles.len();
                let (first, last) = (
                    unit(sub(*poles.get(1)?, poles[0]))?,
                    unit(sub(poles[n - 1], *poles.get(n.checked_sub(2)?)?))?,
                );
                Some(if self.forward {
                    [first, last]
                } else {
                    [last.map(|x| -x), first.map(|x| -x)]
                })
            }
        }
    }

    fn along(&self, arc: Arc) -> Option<[V; 2]> {
        Some([
            unit(cross(arc.normal, sub(self.from, arc.centre)))?,
            unit(cross(arc.normal, sub(self.to, arc.centre)))?,
        ])
    }

    /// Its curve between the direction `before` it and the one `after` it.
    fn curve(&self, before: Option<V>, after: Option<V>) -> Result<Value, String> {
        Ok(match self.shape {
            Shape3d::Line => {
                json!({"type": "line", "start": mm(self.from), "end": mm(self.to)})
            }
            Shape3d::Arc {
                sense,
                centre,
                axis,
            } => {
                let unread = "which way an arc of it goes was not read";
                let arcs = self.arcs(*centre, *axis).ok_or(unread)?;
                let smooth = |arc: &&Arc| {
                    let Some([first, last]) = self.along(**arc) else {
                        return false;
                    };
                    let same = |a: V, b: Option<V>| b.is_some_and(|b| dot(a, b) > 1.0 - 1e-6);
                    same(first, before) || same(last, after)
                };
                let arc = arcs
                    .iter()
                    .find(smooth)
                    .or((*sense == 1).then_some(&arcs[0]))
                    .ok_or(unread)?;
                let radial = sub(self.from, arc.centre);
                let radius = length(radial) * 1000.0;
                json!({"type": "conic", "center": mm(arc.centre), "normal": arc.normal,
                       "x_axis": unit(radial).ok_or(unread)?, "major": radius, "minor": radius,
                       "start": 0.0, "end": arc.angle, "closed": false})
            }
            Shape3d::Spline {
                degree,
                knots,
                poles,
            } => {
                let mut poles: Vec<V> = poles.iter().map(|p| mm(*p)).collect();
                let mut knots = knots.clone();
                if !self.forward {
                    poles.reverse();
                    let sum = knots[0] + knots[knots.len() - 1];
                    knots = knots.iter().rev().map(|k| sum - k).collect();
                }
                json!({"type": "spline", "degree": degree, "poles": poles, "knots": knots})
            }
            Shape3d::Unread => {
                return Err(
                    "a spline of it keeps the points it was drawn through but no curve".into(),
                );
            }
        })
    }
}

/// The curves of a 3D sketch (no construction geometry) as MitCad's fixed
/// curves, joined end to end from the end only one of them reaches.
pub fn path(segments: &[Segment3d]) -> Result<Value, String> {
    let mut left: Vec<&Segment3d> = segments.iter().filter(|s| !s.construction).collect();
    if left.is_empty() {
        return Err("its curves were not read".into());
    }
    let reached = |p: V| {
        left.iter()
            .map(|s| usize::from(near(s.start, p)) + usize::from(near(s.end, p)))
            .sum::<usize>()
    };
    let mut at = left
        .iter()
        .flat_map(|s| [s.start, s.end])
        .find(|p| reached(*p) == 1)
        .unwrap_or(left[0].start);
    let mut runs = Vec::new();
    while !left.is_empty() {
        let k = left
            .iter()
            .position(|s| near(s.start, at) || near(s.end, at))
            .ok_or("its curves do not join end to end")?;
        let s = left.remove(k);
        let forward = near(s.start, at);
        let (from, to) = if forward {
            (s.start, s.end)
        } else {
            (s.end, s.start)
        };
        runs.push(Run {
            from,
            to,
            forward,
            shape: &s.shape,
        });
        at = to;
    }
    let tangents: Vec<Option<[V; 2]>> = runs.iter().map(Run::tangents).collect();
    let curves = runs
        .iter()
        .enumerate()
        .map(|(k, run)| {
            let before = k.checked_sub(1).and_then(|j| tangents[j]).map(|t| t[1]);
            let after = tangents.get(k + 1).copied().flatten().map(|t| t[0]);
            run.curve(before, after)
        })
        .collect::<Result<Vec<Value>, String>>()?;
    Ok(json!({"fixed_curves": curves}))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn segment(start: V, end: V, shape: Shape3d) -> Segment3d {
        Segment3d {
            start,
            end,
            shape,
            construction: false,
        }
    }

    fn number(v: &Value) -> f64 {
        v.as_f64().unwrap_or(f64::NAN)
    }

    /// A line along x, a quarter round the y axis' direction drawn from its
    /// far end (its sense not telling its way), and a line on from there:
    /// the arc goes the short way, smoothly between them.
    #[test]
    fn a_path_joins_its_curves_and_turns_smoothly() {
        let (a, b, c, d) = (
            [0.0, 0.0, 0.0],
            [0.1, 0.0, 0.0],
            [0.12, 0.0, 0.02],
            [0.12, 0.0, 0.1],
        );
        let arc = |sense| Shape3d::Arc {
            sense,
            centre: [0.1, 0.0, 0.02],
            axis: [0.1, 0.5, 0.02],
        };
        for sense in [1, -1] {
            let path = path(&[
                segment(d, c, Shape3d::Line),
                segment(c, b, arc(sense)),
                segment(a, b, Shape3d::Line),
            ])
            .expect("a path");
            let curves = path["fixed_curves"].as_array().expect("curves");
            assert_eq!(curves.len(), 3, "{path}");
            // From one free end to the other: d to c, c to b, b to a.
            assert_eq!(curves[0]["start"], json!([120.0, 0.0, 100.0]));
            assert_eq!(curves[2]["end"], json!([0.0, 0.0, 0.0]));
            let turn = number(&curves[1]["end"]);
            assert!((turn - std::f64::consts::FRAC_PI_2).abs() < 1e-9, "{path}");
            assert!((number(&curves[1]["major"]) - 20.0).abs() < 1e-9);
        }
        // Alone, an arc of sense -1 does not tell its way.
        assert!(path(&[segment(c, b, arc(-1))]).is_err());
        assert!(path(&[segment(c, b, arc(1))]).is_ok());
    }

    #[test]
    fn a_path_of_a_spline_run_backwards() {
        let poles = vec![
            [0.1, 0.0, 0.0],
            [0.11, 0.0, 0.0],
            [0.12, 0.01, 0.0],
            [0.12, 0.03, 0.01],
        ];
        let spline = Shape3d::Spline {
            degree: 3,
            knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
            poles: poles.clone(),
        };
        let path = path(&[
            segment([0.12, 0.03, 0.01], [0.2, 0.03, 0.01], Shape3d::Line),
            segment(poles[0], poles[3], spline),
        ])
        .expect("a path");
        let curves = path["fixed_curves"].as_array().expect("curves");
        assert_eq!(curves[0]["type"], "line");
        assert_eq!(curves[0]["end"], json!([120.0, 30.0, 10.0]));
        assert_eq!(curves[1]["poles"][0], json!([120.0, 30.0, 10.0]));
        assert_eq!(curves[1]["knots"][7], json!(1.0));
    }

    #[test]
    fn a_path_that_is_not_one_chain_is_told_so() {
        let line = |a: V, b: V| segment(a, b, Shape3d::Line);
        let e = path(&[
            line([0.0; 3], [0.1, 0.0, 0.0]),
            line([0.2, 0.0, 0.0], [0.3, 0.0, 0.0]),
        ])
        .unwrap_err();
        assert!(e.contains("end to end"), "{e}");
        let e = path(&[segment([0.0; 3], [0.1, 0.0, 0.0], Shape3d::Unread)]).unwrap_err();
        assert!(e.contains("no curve"), "{e}");
        let mut aid = line([0.0; 3], [0.1, 0.0, 0.0]);
        aid.construction = true;
        assert!(path(&[aid]).is_err());
    }
}
