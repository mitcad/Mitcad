// SPDX-License-Identifier: MIT
//! Start Setback and End Setback of a Coil and a Helix Curve (mitcad#8169):
//! how far the winding is cut back from each of its original ends, to leave
//! room for the bend into a spring's loop. What stays is that part of the
//! same winding: its pitch, its radius and its place are kept, unlike flat
//! ends or a start angle.
//!
//! Each is given as the angle turned, the distance along the curve, a
//! fraction of the curve's whole length, or the distance along the axis
//! ([`Setback`]); [`Winding::kept`] turns both into the turn angles between
//! which the winding stays. The curve of a coil is the way of its section's
//! centre.

use std::f64::consts::{FRAC_PI_4, TAU};

use serde::{Deserialize, Serialize};

use crate::parameters::ParamId;

/// A setback from one end: `{"angle": "90 deg"}`, `{"arc_length": "12 mm"}`,
/// `{"fraction": 0.05}` or `{"axial_distance": "4.5 mm"}`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Setback<P = ParamId> {
    /// The angle turned about the axis.
    Angle(P),
    /// The distance along the curve.
    ArcLength(P),
    /// The share of the curve's whole length, below 1.
    Fraction(P),
    /// The distance along the axis; not for a spiral, which does not rise.
    AxialDistance(P),
}

impl<P> Setback<P> {
    /// Its value in the slot `<side>.<how>` (`start_setback.angle`), whose
    /// name tells its unit.
    pub(super) fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
        side: &str,
    ) -> Result<Setback<Q>, E> {
        Ok(match self {
            Self::Angle(v) => Setback::Angle(f(&format!("{side}.angle"), v)?),
            Self::ArcLength(v) => Setback::ArcLength(f(&format!("{side}.arc_length"), v)?),
            Self::Fraction(v) => Setback::Fraction(f(&format!("{side}.fraction"), v)?),
            Self::AxialDistance(v) => {
                Setback::AxialDistance(f(&format!("{side}.axial_distance"), v)?)
            }
        })
    }

    fn value(&self) -> &P {
        match self {
            Self::Angle(v) | Self::ArcLength(v) | Self::Fraction(v) | Self::AxialDistance(v) => v,
        }
    }
}

/// The two ends of a winding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum End {
    Start,
    End,
}

/// A setback's value, zero or more; one whole message for each end, as a
/// word put into a message stays English in the translated one (mitcad#7834).
fn checked(value: f64, end: End) -> Result<f64, String> {
    if value >= 0.0 && value.is_finite() {
        return Ok(value);
    }
    Err(match end {
        End::Start => format!("the start setback must be zero or more, got {value}"),
        End::End => format!("the end setback must be zero or more, got {value}"),
    })
}

/// Checks the values of the setbacks alone, without the winding.
pub(super) fn check_values(
    setbacks: [Option<&Setback>; 2],
    value: &dyn Fn(ParamId) -> f64,
) -> Result<(), String> {
    for (setback, end) in setbacks.into_iter().zip([End::Start, End::End]) {
        if let Some(setback) = setback {
            checked(value(*setback.value()), end)?;
        }
    }
    Ok(())
}

/// The setbacks with their values read; None where neither takes anything
/// away.
pub(super) fn given(
    setbacks: [Option<&Setback>; 2],
    value: &dyn Fn(ParamId) -> f64,
) -> Option<[Option<Setback<f64>>; 2]> {
    let read = setbacks.map(|setback| {
        let mut f = |_: &str, id: &ParamId| Ok::<f64, std::convert::Infallible>(value(*id));
        setback
            .map(|s| match s.map_params(&mut f, "") {
                Ok(read) => read,
                Err(never) => match never {},
            })
            .filter(|s| *s.value() != 0.0)
    });
    read.iter().any(Option::is_some).then_some(read)
}

/// The least that must be left of a winding, radians.
const LEAST_KEPT: f64 = 1e-6;

const NOTHING_LEFT: &str = "the setbacks take away the whole winding: make them smaller, so that a \
                            part of it stays between them";

/// A winding about an axis, by the angle turned from its original start: it
/// goes on by `pitch` a turn, over a flat end not at all and over a
/// transition by a pitch that changes linearly (a coil's ends,
/// [`crate::sweeps::CoilSpec::ends`]), and for each mm it goes on it rises by
/// `up` and moves out by `out`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Winding {
    /// The curve's distance from the axis at the start.
    pub radius: f64,
    pub pitch: f64,
    /// 1, or 0 for a flat spiral.
    pub up: f64,
    /// 0 for a straight one, a cone's tangent, 1 for a flat spiral.
    pub out: f64,
    /// The angle turned at the full pitch.
    pub turned: f64,
    /// The flat start, the start's and the end's transition, the flat end.
    pub ends: [f64; 4],
}

impl Winding {
    pub fn total(&self) -> f64 {
        self.turned + self.ends.iter().sum::<f64>()
    }

    /// How far it has gone on at the angle `t`, and by how much per radian.
    fn advance(&self, t: f64) -> (f64, f64) {
        let [flat, grows, falls, _] = self.ends;
        let full = self.pitch / TAU;
        let mut x = t - flat;
        if x < 0.0 {
            return (0.0, 0.0);
        }
        if x < grows {
            return (full * x * x / (2.0 * grows), full * x / grows);
        }
        x -= grows;
        let mut gone = full * grows / 2.0;
        if x <= self.turned {
            return (gone + full * x, full);
        }
        x -= self.turned;
        gone += full * self.turned;
        if x < falls {
            return (
                gone + full * (x - x * x / (2.0 * falls)),
                full * (1.0 - x / falls),
            );
        }
        (gone + full * falls / 2.0, 0.0)
    }

    /// How far it has gone on along (or, a flat spiral, out from) the axis
    /// at the angle `t`.
    pub fn gone_on(&self, t: f64) -> f64 {
        self.advance(t).0
    }

    /// The length of the curve per radian at the angle `t`.
    fn speed(&self, t: f64) -> f64 {
        let (gone, slope) = self.advance(t);
        let radius = self.radius + self.out * gone;
        (radius * radius + slope * slope * (self.up * self.up + self.out * self.out)).sqrt()
    }

    /// Whether every radian of it is as long as every other.
    fn is_even(&self) -> bool {
        self.out == 0.0 && self.ends == [0.0; 4]
    }

    /// The length of the curve from its start to the angle `t`: Gauss's rule
    /// of five points over pieces of an eighth of a turn, on which the
    /// integrand is a smooth root of a low polynomial (the pieces end where
    /// the pitch begins or ceases to change).
    fn length(&self, t: f64) -> f64 {
        if self.is_even() {
            return self.speed(0.0) * t;
        }
        const POINTS: [(f64, f64); 5] = [
            (0.0, 0.568_888_888_888_888_9),
            (0.538_469_310_105_683, 0.478_628_670_499_366_5),
            (-0.538_469_310_105_683, 0.478_628_670_499_366_5),
            (0.906_179_845_938_664, 0.236_926_885_056_189_1),
            (-0.906_179_845_938_664, 0.236_926_885_056_189_1),
        ];
        let [flat, grows, falls, _] = self.ends;
        let mut joints = [flat, flat + grows, flat + grows + self.turned, 0.0, t];
        joints[3] = joints[2] + falls;
        let mut length = 0.0;
        let mut from = 0.0;
        for to in joints.map(|joint| joint.min(t)) {
            if to <= from {
                continue;
            }
            let pieces = ((to - from) / FRAC_PI_4).ceil().max(1.0);
            let half = (to - from) / pieces / 2.0;
            for k in 0..pieces as usize {
                let middle = from + half * (2.0 * k as f64 + 1.0);
                length += half
                    * POINTS
                        .iter()
                        .map(|(x, w)| w * self.speed(middle + half * x))
                        .sum::<f64>();
            }
            from = to;
        }
        length
    }

    /// The angle between `from` and `to` at which `measure`, which grows all
    /// the way, reaches `wanted`; halved down to the numbers' own precision.
    fn angle_at(from: f64, to: f64, wanted: f64, measure: impl Fn(f64) -> f64) -> f64 {
        let (mut low, mut high) = (from, to);
        for _ in 0..100 {
            let middle = 0.5 * (low + high);
            if middle <= low || middle >= high {
                break;
            }
            if measure(middle) < wanted {
                low = middle;
            } else {
                high = middle;
            }
        }
        0.5 * (low + high)
    }

    /// The angle turned from the start at which the setback of one end cuts
    /// the winding; None when it takes all of it.
    fn cut(&self, setback: &Setback<f64>, end: End) -> Result<Option<f64>, String> {
        let total = self.total();
        let from_start = |all: f64, taken: f64| match end {
            End::Start => taken,
            End::End => all - taken,
        };
        let taken = checked(*setback.value(), end)?;
        Ok(match setback {
            Setback::Angle(_) => (taken < total).then(|| from_start(total, taken)),
            Setback::ArcLength(_) | Setback::Fraction(_) => {
                let all = self.length(total);
                let taken = match setback {
                    Setback::Fraction(_) => taken * all,
                    _ => taken,
                };
                (taken < all).then(|| {
                    let at = from_start(all, taken);
                    if self.is_even() {
                        total * (at / all)
                    } else {
                        Self::angle_at(0.0, total, at, |t| self.length(t))
                    }
                })
            }
            Setback::AxialDistance(_) => {
                if self.up == 0.0 {
                    return Err(
                        "a spiral does not rise along its axis: give its setbacks as an angle, an \
                         arc length or a ratio"
                            .to_owned(),
                    );
                }
                let all = self.gone_on(total) * self.up;
                (taken < all).then(|| {
                    let at = from_start(all, taken);
                    if self.ends == [0.0; 4] {
                        total * (at / all)
                    } else {
                        // Between the flat ends, where it rises all the way.
                        Self::angle_at(self.ends[0], total - self.ends[3], at, |t| {
                            self.gone_on(t) * self.up
                        })
                    }
                })
            }
        })
    }

    /// The angles turned from the original start between which the winding
    /// stays.
    pub fn kept(&self, setbacks: &[Option<Setback<f64>>; 2]) -> Result<[f64; 2], String> {
        let [start, end] = setbacks;
        let from = match start {
            Some(setback) => self.cut(setback, End::Start)?,
            None => Some(0.0),
        };
        let to = match end {
            Some(setback) => self.cut(setback, End::End)?,
            None => Some(self.total()),
        };
        match (from, to) {
            (Some(from), Some(to)) if to - from > LEAST_KEPT => Ok([from, to]),
            _ => Err(NOTHING_LEFT.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The reported spring: 46.5 turns of pitch 4.5 at a radius of 12.75.
    const SPRING: Winding = Winding {
        radius: 12.75,
        pitch: 4.5,
        up: 1.0,
        out: 0.0,
        turned: 46.5 * TAU,
        ends: [0.0; 4],
    };

    fn close(a: f64, b: f64, within: f64) {
        assert!((a - b).abs() <= within, "{a} is not {b}");
    }

    /// The length of the curve between two angles, by short chords, without
    /// [`Winding::length`]: chords cut every turn short by the square of
    /// their length, which two counts of them tell and take away.
    fn measured(w: &Winding, from: f64, to: f64) -> f64 {
        const STEPS: usize = 20_000;
        let at = |t: f64| {
            let gone = w.gone_on(t);
            let r = w.radius + w.out * gone;
            [r * t.cos(), r * t.sin(), w.up * gone]
        };
        let chords = |steps: usize| -> f64 {
            let t = |k: usize| from + (to - from) * k as f64 / steps as f64;
            (0..steps)
                .map(|k| mitcad_vec3::distance(at(t(k)), at(t(k + 1))))
                .sum()
        };
        (4.0 * chords(2 * STEPS) - chords(STEPS)) / 3.0
    }

    #[test]
    fn each_way_of_measuring_cuts_each_end_where_it_says() {
        let growing = Winding {
            out: 0.3,
            turned: 3.0 * TAU,
            ..SPRING
        };
        let ended = Winding {
            ends: [1.0, 2.0, 0.5, 1.5],
            ..growing
        };
        let spiral = Winding {
            up: 0.0,
            out: 1.0,
            turned: 3.0 * TAU,
            ..SPRING
        };
        for w in [SPRING, growing, ended, spiral] {
            let total = w.total();
            let all = measured(&w, 0.0, total);
            // Unlike at the two ends.
            let kept = w
                .kept(&[Some(Setback::Angle(0.7)), Some(Setback::Angle(1.9))])
                .unwrap();
            assert_eq!(kept, [0.7, total - 1.9]);
            let kept = w
                .kept(&[
                    Some(Setback::ArcLength(20.0)),
                    Some(Setback::Fraction(0.25)),
                ])
                .unwrap();
            close(measured(&w, 0.0, kept[0]), 20.0, 1e-5);
            close(measured(&w, kept[1], total), 0.25 * all, 1e-5);
            let kept = w
                .kept(&[Some(Setback::Fraction(0.1)), Some(Setback::ArcLength(31.0))])
                .unwrap();
            close(measured(&w, 0.0, kept[0]), 0.1 * all, 1e-5);
            close(measured(&w, kept[1], total), 31.0, 1e-5);
            let axial = w.kept(&[
                Some(Setback::AxialDistance(1.25)),
                Some(Setback::AxialDistance(4.5)),
            ]);
            if w.up == 0.0 {
                assert!(axial.unwrap_err().contains("does not rise"));
                continue;
            }
            let kept = axial.unwrap();
            close(w.gone_on(kept[0]), 1.25, 1e-9);
            close(w.gone_on(total) - w.gone_on(kept[1]), 4.5, 1e-9);
        }
        // Of the straight spring, a pitch along the axis is a whole turn.
        let kept = SPRING
            .kept(&[None, Some(Setback::AxialDistance(4.5))])
            .unwrap();
        assert_eq!(kept[0], 0.0);
        close(kept[1], 45.5 * TAU, 1e-9);
    }

    #[test]
    fn setbacks_that_leave_nothing_are_refused() {
        let total = SPRING.total();
        for setbacks in [
            [Some(Setback::Angle(total)), None],
            [None, Some(Setback::Fraction(1.0))],
            [None, Some(Setback::AxialDistance(209.25))],
            [
                Some(Setback::Fraction(0.5)),
                Some(Setback::Angle(total / 2.0)),
            ],
            [
                Some(Setback::AxialDistance(150.0)),
                Some(Setback::Fraction(0.6)),
            ],
        ] {
            assert_eq!(SPRING.kept(&setbacks).unwrap_err(), NOTHING_LEFT);
        }
        // Just enough is left.
        assert!(
            SPRING
                .kept(&[Some(Setback::Angle(total - 1e-3)), None])
                .is_ok()
        );
        // Each end is named.
        let refused = |setbacks| SPRING.kept(&setbacks).unwrap_err();
        assert_eq!(
            refused([Some(Setback::Angle(-1.0)), None]),
            "the start setback must be zero or more, got -1"
        );
        assert_eq!(
            refused([None, Some(Setback::ArcLength(f64::NAN))]),
            "the end setback must be zero or more, got NaN"
        );
    }
}
