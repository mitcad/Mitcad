// SPDX-License-Identifier: MIT
//! The bodies' force over time: windows of ten lengths of the wind's
//! travel, when the solve may stop, and how often the wake sheds a vortex.

/// The travel (in lengths of the body) before the force and the flow count.
pub const SETTLE: f64 = 30.0;
/// A window's travel.
pub const WINDOW: f64 = 10.0;
/// The most travel.
pub const MOST: f64 = 60.0;
/// The most travel of a wake that swings too slowly to tell how often by
/// then, or whose swing still grows: six swings of the slowest shedding (0.1 a
/// length) after settling.
pub const SLOW: f64 = 90.0;
/// Two windows whose means differ by less than this share of the drag are
/// the same flow.
pub const SAME: f64 = 0.01;
/// The lift's swing, as a share of the drag, below which nothing is shed.
const SWING: f64 = 1e-3;
/// A wake whose swing differs by more than this between two windows is not
/// the same: windows of a swing or more differ by less through where they
/// cut it.
const CHANGES: f64 = 1.15;
/// The least swing, as a share of the drag, that is told from rounding when
/// it grows.
const GROWING: f64 = 1e-4;
/// A swing that dies out under this share of the drag was the start's, no
/// shedding.
const DYING: f64 = 0.05;

/// The travel at which a solve settles, how long its windows are and when
/// it ends; the published values by default, less for a test's short flow.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Travel {
    pub settle: f64,
    pub window: f64,
    pub most: f64,
    /// The end of a wake that swings slowly ([`SLOW`]).
    pub slow: f64,
}

impl Default for Travel {
    fn default() -> Self {
        Self {
            settle: SETTLE,
            window: WINDOW,
            most: MOST,
            slow: SLOW,
        }
    }
}

/// The force coefficients along the wind, to its side and up at a travel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Reading {
    pub travel: f64,
    pub force: [f64; 3],
    pub torque: [f64; 3],
}

/// The readings of a solve.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Track {
    pub readings: Vec<Reading>,
}

/// What the readings say.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Summary {
    /// The mean coefficients: drag, side, lift, and the torques'. Of the
    /// windows that agree when the flow settled, else of all after settling.
    pub force: [f64; 3],
    pub torque: [f64; 3],
    /// Each window's mean force.
    pub windows: Vec<[f64; 3]>,
    /// The largest difference between the drag of the windows that agree, or
    /// of the last two, as a share of the mean; none with fewer than two.
    pub spread: Option<f64>,
    /// Whether the last two windows are the same flow.
    pub settled: bool,
    /// The largest drag and lift after settling.
    pub most: [f64; 3],
    /// The largest force across the wind at a moment of what the means are of:
    /// a wake that sheds swings it about a mean that can be zero.
    pub across: f64,
    /// Vortices shed per length of travel (the Strouhal number).
    pub shedding: Option<f64>,
    /// Whether the force across the wind swings and nothing tells how often.
    pub swings: bool,
}

/// What the force across the wind does from one window to the next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Wake {
    /// It holds still.
    Still,
    /// It swings more and more: the wake is on its way to another flow.
    Growing,
    /// It swings less and less: what is left of the start.
    Dying,
    /// It swings on.
    Swinging,
}

impl Track {
    fn after(&self, travel: f64) -> &[Reading] {
        let from = self.readings.partition_point(|r| r.travel <= travel);
        &self.readings[from..]
    }

    /// The means of the whole windows after settling.
    fn windows(&self, plan: &Travel) -> Vec<[f64; 3]> {
        let mut windows = Vec::new();
        let mut from = plan.settle;
        // A window counts once the readings reach its end.
        let end = self.readings.last().map_or(0.0, |r| r.travel);
        let step = self.step();
        while from + plan.window <= end + step {
            let inside: Vec<&Reading> = self
                .after(from)
                .iter()
                .take_while(|r| r.travel <= from + plan.window)
                .collect();
            if inside.is_empty() {
                break;
            }
            windows.push(mean(inside.iter().map(|r| r.force)));
            from += plan.window;
        }
        windows
    }

    /// The travel between two readings.
    fn step(&self) -> f64 {
        match self.readings.as_slice() {
            [first, .., last] => (last.travel - first.travel) / (self.readings.len() - 1) as f64,
            _ => 0.0,
        }
    }

    /// The swing (root mean square) of the last two windows' force about
    /// their common mean, and what the wake does with it.
    fn wake(&self, plan: &Travel, windows: &[[f64; 3]]) -> Option<([f64; 3], Wake)> {
        let [.., a, b] = windows else {
            return None;
        };
        let middle = [0, 1, 2].map(|d| 0.5 * (a[d] + b[d]));
        let swing = |window: usize| {
            let from = plan.settle + window as f64 * plan.window;
            let to = from + plan.window;
            let squares = self
                .after(from)
                .iter()
                .take_while(|r| r.travel <= to)
                .map(|r| [0, 1, 2].map(|d| (r.force[d] - middle[d]).powi(2)));
            mean(squares).map(f64::sqrt)
        };
        let (before, last) = (swing(windows.len() - 2), swing(windows.len() - 1));
        let across = |s: [f64; 3]| s[1].hypot(s[2]);
        let size = 0.5 * (norm(*a) + norm(*b));
        let wake = if across(last) > CHANGES * across(before) && across(last) > GROWING * size {
            Wake::Growing
        } else if across(last) < SWING * size {
            Wake::Still
        } else if across(before) > CHANGES * across(last) && across(last) < DYING * size {
            Wake::Dying
        } else {
            Wake::Swinging
        };
        Some((last, wake))
    }

    /// Vortices shed per length after settling.
    fn frequency(&self, plan: &Travel) -> Option<f64> {
        let counted = self.after(plan.settle);
        shedding(counted, norm(mean(counted.iter().map(|r| r.force))))
    }

    /// Whether the last two windows are the same flow: their drag agrees, and
    /// so do the forces across the wind. A wake that sheds evenly cuts its
    /// swings anywhere in a window, whose mean is then off by up to
    /// `A / (π f W)` (amplitude `A`, `f` swings a length, `W` lengths): that
    /// much is no change of the flow.
    pub fn settled(&self, plan: &Travel) -> bool {
        let windows = self.windows(plan);
        let [.., a, b] = windows.as_slice() else {
            return false;
        };
        let Some((swing, wake)) = self.wake(plan, &windows) else {
            return false;
        };
        // A long bar's even wake holds itself for a while: the drag of its
        // windows agrees, 15 % under that of the flow that sheds.
        if wake == Wake::Growing {
            return false;
        }
        let same = SAME * 0.5 * (norm(*a) + norm(*b));
        let cut = match wake {
            Wake::Still | Wake::Dying | Wake::Growing => 0.0,
            Wake::Swinging => match self.frequency(plan) {
                Some(often) => {
                    2.0 * std::f64::consts::SQRT_2 / (std::f64::consts::PI * often * plan.window)
                }
                // Too few swings yet to tell how often it sheds.
                None => return false,
            },
        };
        (a[0] - b[0]).abs() <= same && (1..3).all(|d| (a[d] - b[d]).abs() <= same + cut * swing[d])
    }

    /// Whether the drag's last two windows agree and only the swing across the
    /// wind keeps the flow from being settled: it still grows, or is too slow
    /// to tell how often by now. Worth going on for past the usual end.
    pub fn swings_on(&self, plan: &Travel) -> bool {
        let windows = self.windows(plan);
        let [.., a, b] = windows.as_slice() else {
            return false;
        };
        let agrees = (a[0] - b[0]).abs() <= SAME * 0.5 * (norm(*a) + norm(*b));
        agrees
            && match self.wake(plan, &windows) {
                Some((_, Wake::Growing)) => true,
                Some((_, Wake::Swinging)) => self.frequency(plan).is_none(),
                _ => false,
            }
    }

    /// What the readings say. Before the flow settles the last tenth of
    /// them stands for the mean.
    pub fn summary(&self, plan: &Travel) -> Summary {
        let mut counted = self.after(plan.settle);
        let early = counted.is_empty();
        if early {
            counted = &self.readings[self.readings.len() * 9 / 10..];
        }
        if counted.is_empty() {
            return Summary::default();
        }
        let windows = self.windows(plan);
        let settled = self.settled(plan);
        // The windows the mean is of: those at the end that agree.
        let mut meant = counted;
        let mut last = windows.len().min(2);
        if settled {
            let end = windows[windows.len() - 1];
            last = windows
                .iter()
                .rev()
                .take_while(|w| (w[0] - end[0]).abs() <= SAME * norm(end))
                .count()
                .max(2);
            let from = plan.settle + (windows.len() - last) as f64 * plan.window;
            meant = self.after(from);
        }
        let force = mean(meant.iter().map(|r| r.force));
        let agreed = &windows[windows.len() - last..];
        let spread = (last > 1 && force[0] != 0.0).then(|| {
            let low = agreed.iter().fold(f64::INFINITY, |m, w| m.min(w[0]));
            let high = agreed.iter().fold(f64::NEG_INFINITY, |m, w| m.max(w[0]));
            (high - low) / force[0].abs()
        });
        let wake = self.wake(plan, &windows).map(|(_, wake)| wake);
        let shedding = if early || wake == Some(Wake::Dying) {
            None
        } else {
            self.frequency(plan)
        };
        Summary {
            force,
            torque: mean(meant.iter().map(|r| r.torque)),
            spread,
            settled,
            windows,
            most: [0, 1, 2].map(|d| {
                counted
                    .iter()
                    .fold(f64::NEG_INFINITY, |m, r| m.max(r.force[d]))
            }),
            across: meant
                .iter()
                .fold(0.0_f64, |m, r| m.max(r.force[1].hypot(r.force[2]))),
            swings: shedding.is_none() && matches!(wake, Some(Wake::Swinging | Wake::Growing)),
            shedding,
        }
    }
}

fn norm(v: [f64; 3]) -> f64 {
    v.iter().map(|v| v * v).sum::<f64>().sqrt()
}

fn mean(values: impl Iterator<Item = [f64; 3]>) -> [f64; 3] {
    let mut sum = [0.0; 3];
    let mut count = 0.0;
    for value in values {
        for d in 0..3 {
            sum[d] += value[d];
        }
        count += 1.0;
    }
    sum.map(|v| if count > 0.0 { v / count } else { 0.0 })
}

/// The strongest frequency of the force across the wind, per length of
/// travel: the peak of its spectrum under a Hann window, between the two
/// frequencies beside it by a parabola. None when the force hardly swings
/// or not three times over the readings.
fn shedding(readings: &[Reading], size: f64) -> Option<f64> {
    let n = readings.len();
    if n < 32 {
        return None;
    }
    let length = readings[n - 1].travel - readings[0].travel;
    if length.is_nan() || length <= 0.0 {
        return None;
    }
    let middle = mean(readings.iter().map(|r| r.force));
    // The direction across the wind in which it swings more.
    let swing = |d: usize| {
        let sum: f64 = readings
            .iter()
            .map(|r| (r.force[d] - middle[d]).powi(2))
            .sum();
        (sum / n as f64).sqrt()
    };
    let d = if swing(2) >= swing(1) { 2 } else { 1 };
    if swing(d) < SWING * size {
        return None;
    }
    let power = |frequency: f64| -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for reading in readings {
            let t = (reading.travel - readings[0].travel) / length;
            let hann = 0.5 - 0.5 * (std::f64::consts::TAU * t).cos();
            let phase = std::f64::consts::TAU * frequency * t * length;
            let value = hann * (reading.force[d] - middle[d]);
            re += value * phase.cos();
            im -= value * phase.sin();
        }
        re.hypot(im)
    };
    // A quarter of the spectrum's own step, up to a frequency of 2 (bodies
    // shed at 0.1 to 0.4) or what the readings can tell.
    let step = 0.25 / length;
    let highest = 2.0f64.min(0.25 * n as f64 / length);
    let first = 3.0 / length;
    let count = ((highest - first) / step).floor();
    if count < 2.0 {
        return None;
    }
    let powers: Vec<f64> = (0..=count as usize)
        .map(|k| power(first + k as f64 * step))
        .collect();
    let best = (0..powers.len()).max_by(|a, b| powers[*a].total_cmp(&powers[*b]))?;
    if best == 0 || best + 1 == powers.len() {
        return None;
    }
    let (a, b, c) = (powers[best - 1], powers[best], powers[best + 1]);
    let bend = a - 2.0 * b + c;
    let shift = if bend < 0.0 {
        0.5 * (a - c) / bend
    } else {
        0.0
    };
    Some(first + (best as f64 + shift) * step)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(force: impl Fn(f64) -> [f64; 3]) -> Track {
        Track {
            readings: (1..=6000)
                .map(|k| {
                    let travel = f64::from(k) * 0.01;
                    Reading {
                        travel,
                        force: force(travel),
                        torque: [0.0; 3],
                    }
                })
                .collect(),
        }
    }

    #[test]
    fn a_swinging_lift_gives_its_frequency_and_the_mean_drag() {
        let swinging = track(|t| {
            let phase = std::f64::consts::TAU * 0.137 * t;
            [
                0.66 + 0.003 * (2.0 * phase).sin(),
                0.0,
                0.07 + 0.016 * phase.sin(),
            ]
        });
        let summary = swinging.summary(&Travel::default());
        let shedding = summary.shedding.expect("a frequency");
        assert!((shedding - 0.137).abs() < 0.0014, "{shedding}");
        assert!((summary.force[0] - 0.66).abs() < 1e-3);
        assert_eq!(summary.windows.len(), 3);
        assert!(summary.settled);
        assert!((summary.most[2] - 0.086).abs() < 1e-3);
    }

    /// A body that sheds nothing: the start's swing across the wind is gone
    /// long before the first window, and the solve ends with the second one, at
    /// 50 lengths, as after an even start.
    #[test]
    fn a_wake_that_holds_still_ends_with_the_second_window() {
        let mut still = track(|t| [1.2 + 0.3 * (-t).exp(), 0.3 * (-0.5 * t).exp(), 0.0]);
        let plan = Travel::default();
        let all = still.readings.clone();
        let until = |travel: f64| all.partition_point(|r| r.travel <= travel + 1e-6);
        still.readings.truncate(until(SETTLE + 2.0 * WINDOW));
        assert!(still.settled(&plan));
        assert!(!still.swings_on(&plan));
        still.readings.truncate(until(SETTLE + WINDOW));
        assert!(!still.settled(&plan));
    }

    #[test]
    fn a_drifting_drag_is_not_settled_and_a_steady_one_sheds_nothing() {
        let drifting = track(|t| [1.0 + 0.01 * t, 0.0, 0.0]);
        let summary = drifting.summary(&Travel::default());
        assert!(!summary.settled);
        // The last two windows, 1.45 and 1.55, over the mean of all, 1.45.
        assert!((summary.spread.expect("windows") - 0.1 / 1.45).abs() < 1e-3);
        let steady = track(|_| [1.08, 0.0, 0.0]).summary(&Travel::default());
        assert!(steady.settled);
        assert_eq!(steady.shedding, None);
        assert_eq!(steady.spread, Some(0.0));
    }

    /// A round bar at a Reynolds number of 100 sheds evenly: published drag
    /// 1.33 to 1.34, lift swinging by ±0.28 to ±0.37, Strouhal number 0.163 to
    /// 0.169 (table 2 of arXiv 1901.08766). It has settled, wherever the
    /// windows cut the swings.
    #[test]
    fn an_even_wake_has_settled_wherever_its_windows_begin() {
        for k in 0..24 {
            let bar = track(|t| {
                let phase = std::f64::consts::TAU * (0.165 * t + f64::from(k) / 24.0);
                [1.33 + 0.009 * (2.0 * phase).sin(), 0.0, 0.33 * phase.sin()]
            });
            let summary = bar.summary(&Travel::default());
            assert!(summary.settled, "phase {k}: {:?}", summary.windows);
            let shedding = summary.shedding.expect("a frequency");
            assert!((shedding - 0.165).abs() < 1e-3, "phase {k}: {shedding}");
            // The mean lift is next to nothing, the largest is not.
            assert!(summary.force[2].abs() < 0.05, "phase {k}");
            assert!((summary.across - 0.33).abs() < 1e-3, "phase {k}");
        }
    }

    /// Slow shedding is waited for: a square bar's (0.12 to 0.13) and a plate's
    /// (0.145) and, with the drag and the lift published for it, a sphere's at a
    /// Reynolds number of 300 (0.656, 0.069 ± 0.016 and 0.137; Johnson and Patel
    /// 1999), at any phase. At 50 lengths, where the drag's windows agree, none
    /// of them can be told yet.
    #[test]
    fn slow_shedding_is_waited_for_and_told() {
        let plan = Travel::default();
        for (often, drag, lift, swing) in [
            (0.125, 1.5, 0.0, 0.3),
            (0.137, 0.656, 0.069, 0.016),
            (0.145, 2.0, 0.0, 0.2),
            (0.1, 1.5, 0.0, 0.3),
        ] {
            for k in 0..12 {
                let whole = Track {
                    readings: (1..=9000)
                        .map(|n| {
                            let travel = f64::from(n) * 0.01;
                            let phase =
                                std::f64::consts::TAU * (often * travel + f64::from(k) / 12.0);
                            Reading {
                                travel,
                                force: [drag, 0.0, lift + swing * phase.sin()],
                                torque: [0.0; 3],
                            }
                        })
                        .collect(),
                };
                let at = |travel: usize| Track {
                    readings: whole.readings[..100 * travel].to_vec(),
                };
                assert!(!at(50).settled(&plan), "{often}, phase {k}");
                // The end of the solve: settled at 60, or worth going on.
                let end = [60, 70, 80, 90]
                    .into_iter()
                    .find(|travel| at(*travel).settled(&plan) || !at(*travel).swings_on(&plan))
                    .expect("an end");
                let summary = at(end).summary(&plan);
                assert!(summary.settled, "{often}, phase {k}, {end}");
                let told = summary.shedding.expect("a frequency");
                assert!((told - often).abs() < 1e-3, "{often}, phase {k}: {told}");
            }
        }
    }

    /// Slower than the longest solve can tell: said, not left out.
    #[test]
    fn a_swing_too_slow_to_tell_is_said() {
        let slow = track(|t| [1.0, 0.0, 0.2 * (std::f64::consts::TAU * 0.04 * t).sin()]);
        let summary = slow.summary(&Travel::default());
        assert_eq!(summary.shedding, None);
        assert!(summary.swings && !summary.settled);
    }

    /// While the wake's swing still grows the flow is not the final one,
    /// however well the drag's windows agree: a round bar's wake at a Reynolds
    /// number of 100 grows by a factor e in 8 lengths, its drag 1.16 before and
    /// 1.34 after.
    #[test]
    fn a_wake_that_still_grows_has_not_settled() {
        let bar = track(|t| {
            let swing = 1e-5 * (0.12 * t).exp();
            let phase = std::f64::consts::TAU * 0.165 * t;
            [1.16 + swing * swing, 0.0, swing * phase.sin()]
        });
        let summary = bar.summary(&Travel::default());
        let [.., a, b] = summary.windows.as_slice() else {
            panic!("windows");
        };
        assert!((a[0] - b[0]).abs() < 1e-3 * b[0]);
        assert!(!summary.settled);
    }

    /// The mean and the spread told are those of the windows that agree: a
    /// first window on the way to the final flow counts in neither.
    #[test]
    fn a_window_before_the_flow_settled_is_not_in_the_mean() {
        let bar = track(|t| [if t <= 40.0 { 1.382 } else { 1.48 }, 0.0, 0.0]);
        let summary = bar.summary(&Travel::default());
        assert!(summary.settled);
        assert!(
            (summary.force[0] - 1.48).abs() < 1e-9,
            "{:?}",
            summary.force
        );
        assert!(summary.spread.expect("windows") < 1e-9);
    }

    /// What is left of the start dies out: no vortices are shed.
    #[test]
    fn a_swing_that_dies_out_is_no_shedding() {
        let steady = track(|t| {
            let phase = std::f64::consts::TAU * 0.12 * t;
            [1.74, 0.0, 0.2 * (-0.057 * t).exp() * phase.sin()]
        });
        let summary = steady.summary(&Travel::default());
        assert!(summary.settled);
        assert_eq!(summary.shedding, None);
    }

    #[test]
    fn a_solve_stopped_early_still_has_a_force() {
        let mut early = track(|_| [1.2, 0.1, 0.0]);
        early.readings.truncate(500);
        let summary = early.summary(&Travel::default());
        assert!((summary.force[0] - 1.2).abs() < 1e-12);
        assert!(!summary.settled && summary.windows.is_empty());
        assert_eq!(Track::default().summary(&Travel::default()).force, [0.0; 3]);
    }
}
