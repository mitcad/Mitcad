// SPDX-License-Identifier: MIT
//! Streamlines through any velocity: the solver's flow, or a wing's wake
//! (mitcad#6073), by the classical fourth-order Runge-Kutta method in steps
//! of equal length.

use mitcad_vec3::{self as v3, Vec3};

/// The velocity at a point, over the wind's speed; none where there is no
/// flow (inside a body, outside the tunnel).
pub type Velocity<'a> = dyn Fn(Vec3) -> Option<Vec3> + 'a;

/// How lines are followed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steps {
    /// A step's length (mm).
    pub length: f64,
    /// The most steps in one direction.
    pub most: usize,
    /// A point of the line is kept every so many steps.
    pub keep: usize,
}

/// A streamline.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub points: Vec<Vec3>,
    /// The speed over the wind's at each point.
    pub speeds: Vec<f64>,
    /// When the air passes each point, from the first: the way (mm) over
    /// the speed over the wind's; divided by the wind's speed it is a time.
    pub times: Vec<f64>,
}

/// The speed over the wind's below which a line ends (still air).
const STILL: f64 = 1e-3;

/// The line through a point, followed down the wind and, with `both`, up
/// it. Empty where there is no flow.
pub fn trace(velocity: &Velocity<'_>, from: Vec3, steps: &Steps, both: bool) -> Line {
    let down = follow(velocity, from, steps, 1.0);
    if !both {
        return down;
    }
    let mut up = follow(velocity, from, steps, -1.0);
    // The upstream part turned round, without the point both begin at.
    let start = up.times.last().copied().unwrap_or(0.0);
    up.points.reverse();
    up.speeds.reverse();
    up.times.reverse();
    up.times.iter_mut().for_each(|t| *t = start - *t);
    up.points.pop();
    up.speeds.pop();
    up.times.pop();
    up.points.extend(down.points);
    up.speeds.extend(down.speeds);
    up.times.extend(down.times.iter().map(|t| t + start));
    up
}

fn follow(velocity: &Velocity<'_>, from: Vec3, steps: &Steps, sense: f64) -> Line {
    let mut line = Line::default();
    let direction = |p: Vec3| -> Option<(Vec3, f64)> {
        let u = velocity(p)?;
        let speed = v3::norm(u);
        (speed > STILL).then(|| (v3::scale(u, sense / speed), speed))
    };
    let Some((mut along, mut speed)) = direction(from) else {
        return line;
    };
    let (mut at, mut time) = (from, 0.0);
    let keep = steps.keep.max(1);
    line.points.push(at);
    line.speeds.push(speed);
    line.times.push(time);
    let h = steps.length;
    for step in 1..=steps.most {
        let next = (|| {
            let (k2, _) = direction(v3::add_scaled(at, along, 0.5 * h))?;
            let (k3, _) = direction(v3::add_scaled(at, k2, 0.5 * h))?;
            let (k4, _) = direction(v3::add_scaled(at, k3, h))?;
            let sum = v3::add(v3::add(along, k4), v3::scale(v3::add(k2, k3), 2.0));
            let next = v3::add_scaled(at, sum, h / 6.0);
            direction(next).map(|(d, s)| (next, d, s))
        })();
        let ended = next.is_none();
        if let Some((next, d, s)) = next {
            time += h / (0.5 * (speed + s));
            (at, along, speed) = (next, d, s);
        }
        if (step % keep == 0 || ended || step == steps.most) && line.times.last() != Some(&time) {
            line.points.push(at);
            line.speeds.push(speed);
            line.times.push(time);
        }
        if ended {
            break;
        }
    }
    line
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A solid rotation's lines close on themselves.
    #[test]
    fn the_lines_of_a_rotation_are_circles() {
        let spin = |p: Vec3| Some([-p[1], p[0], 0.0]);
        let steps = Steps {
            length: 0.02,
            most: 314,
            keep: 10,
        };
        let line = trace(&spin, [1.0, 0.0, 0.5], &steps, false);
        for p in &line.points {
            assert!((p[0].hypot(p[1]) - 1.0).abs() < 1e-7, "{p:?}");
            assert_eq!(p[2], 0.5);
        }
        // Once round is 2 pi of way at a speed of 1.
        let end = line.points.last().expect("points");
        assert!((v3::distance(*end, [1.0, 0.0, 0.5]) - 0.003_19).abs() < 1e-4);
        assert!((line.times.last().expect("times") - 314.0 * 0.02).abs() < 1e-6);
    }

    #[test]
    fn a_line_is_followed_both_ways_and_ends_at_a_body() {
        let wind = |p: Vec3| (p[0].abs() < 2.0).then_some([0.5, 0.0, 0.0]);
        let steps = Steps {
            length: 0.1,
            most: 1000,
            keep: 1,
        };
        let line = trace(&wind, [0.0; 3], &steps, true);
        assert!(line.points[0][0] < -1.8 && line.points.last().expect("points")[0] > 1.8);
        assert!(line.points.windows(2).all(|w| w[1][0] > w[0][0]));
        assert!(line.times.windows(2).all(|w| w[1] > w[0]));
        assert_eq!(line.times[0], 0.0);
        assert!(
            trace(&wind, [3.0, 0.0, 0.0], &steps, true)
                .points
                .is_empty()
        );
    }
}
