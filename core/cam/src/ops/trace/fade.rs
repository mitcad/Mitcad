// SPDX-License-Identifier: MIT
//! Fade In and Fade Out of a Trace (GitHub #2143; docs/cam.md, "Trace"): an
//! open line starts at its Top, slopes down to its full depth over a length
//! and up again at its other end, as a flute does. Every pass runs along the
//! deeper of its level and the fades' profile, so that the passes together
//! leave the profile and none goes deeper than its step.

use serde::{Deserialize, Serialize};

use super::super::path::Path;
use super::super::texture::{DEFAULT_TOLERANCE, Scoop, held_feed};
use crate::CamError;
use crate::tool::{Cutting, fmt_mm};
use crate::toolpath::PathBuilder;

/// How a fade goes down (Fade Shape).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FadeShape {
    /// At one slope.
    #[default]
    Linear,
    /// Along an arc that runs out level at the full depth.
    Smooth,
}

/// The fades at the ends of a Trace's open lines (mm, 0 for none), as the
/// lines are drawn whichever way they are cut.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Fades {
    /// At the line's start.
    #[serde(default)]
    pub fade_in: f64,
    /// At its end.
    #[serde(default)]
    pub fade_out: f64,
    #[serde(default)]
    pub shape: FadeShape,
}

/// What became of a Trace's fades.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FadesTold {
    /// How many of its lines are closed: they have no ends to fade.
    pub closed: usize,
    /// The Fade In and Fade Out of the lines too short for theirs.
    pub shortened: Vec<[f64; 2]>,
}

/// Lengths this near each other are one (mm); a fade no longer is none.
const SAME: f64 = 1e-6;
/// Places nearer than this along a line are one (mm).
const NEAR: f64 = 1e-7;
/// How far a Smooth fade's lines may be from its arc, as a share of the
/// depth: a shallow engraving is as true as a deep flute.
const DEPTH_SHARE: f64 = 0.02;

impl Fades {
    /// Whether no line fades.
    pub fn is_none(&self) -> bool {
        self.fade_in <= SAME && self.fade_out <= SAME
    }

    pub(super) fn validate(&self) -> Result<(), CamError> {
        for (length, name) in [(self.fade_in, "Fade In"), (self.fade_out, "Fade Out")] {
            if !(length.is_finite() && length >= 0.0) {
                return Err(CamError::new(format!("The {name} must be zero or more.")));
            }
        }
        Ok(())
    }

    /// Both lengths on a line `length` long: made shorter by one factor where
    /// together they are longer, so that they meet at the full depth.
    pub(super) fn fitted(&self, length: f64) -> [f64; 2] {
        let both = [self.fade_in, self.fade_out].map(|l| if l <= SAME { 0.0 } else { l });
        let sum = both[0] + both[1];
        if sum > length {
            both.map(|l| l * (length / sum))
        } else {
            both
        }
    }
}

/// One fitted fade, seen from its end of the line.
#[derive(Clone, Copy, Debug)]
struct Fade {
    len: f64,
    /// A Smooth one's arc: half of a Texture's scoop twice as long.
    arc: Option<Scoop>,
}

impl Fade {
    /// How far below the Top it is `s` from the end, on the way to `depth`.
    fn below(&self, s: f64, depth: f64) -> f64 {
        if s <= 0.0 {
            0.0
        } else if s >= self.len {
            depth
        } else {
            match &self.arc {
                Some(arc) => arc.below(s),
                None => depth * s / self.len,
            }
        }
    }

    /// How far from the end it is `below` the Top.
    fn reached(&self, below: f64, depth: f64) -> f64 {
        if below <= 0.0 {
            0.0
        } else if below >= depth {
            self.len
        } else {
            match &self.arc {
                Some(arc) => arc.reached(below),
                None => self.len * below / depth,
            }
        }
    }
}

/// The height of the tip along an open line that fades, in the direction it
/// is cut.
#[derive(Clone, Copy, Debug)]
pub(super) struct Profile {
    top: f64,
    depth: f64,
    length: f64,
    ends: [Option<Fade>; 2],
    /// How far its lines may be from an arc.
    tolerance: f64,
}

impl Profile {
    /// The profile of a line `length` long from `top` down to `bottom` with
    /// fades of the lengths `fitted`; none without a fade.
    pub(super) fn new(
        shape: FadeShape,
        fitted: [f64; 2],
        length: f64,
        top: f64,
        bottom: f64,
    ) -> Result<Option<Profile>, CamError> {
        let depth = top - bottom;
        let mut ends = [None; 2];
        for (end, len) in ends.iter_mut().zip(fitted) {
            if len <= SAME {
                continue;
            }
            let arc = match shape {
                FadeShape::Linear => None,
                FadeShape::Smooth if len < depth - SAME => {
                    return Err(CamError::new(format!(
                        "A Smooth fade must be at least as long as the line is deep: one is {} mm long, the line {} mm deep. Make the fade longer, cut less deep or set Fade Shape to Linear.",
                        fmt_mm(len),
                        fmt_mm(depth)
                    )));
                }
                FadeShape::Smooth => Some(Scoop::new(2.0 * len, depth)),
            };
            *end = Some(Fade { len, arc });
        }
        Ok(ends.iter().any(Option::is_some).then_some(Profile {
            top,
            depth,
            length,
            ends,
            tolerance: DEFAULT_TOLERANCE.min(DEPTH_SHARE * depth),
        }))
    }

    /// The same drawn ten times as finely.
    pub(super) fn finer(self) -> Profile {
        Profile {
            tolerance: self.tolerance / 10.0,
            ..self
        }
    }

    pub(super) fn reversed(self) -> Profile {
        let [a, b] = self.ends;
        Profile {
            ends: [b, a],
            ..self
        }
    }

    pub(super) fn top(&self) -> f64 {
        self.top
    }

    pub(super) fn length(&self) -> f64 {
        self.length
    }

    /// Whether it slopes down from its start: its own way into the material.
    pub(super) fn fades_in(&self) -> bool {
        self.ends[0].is_some()
    }

    /// The height of the tip `s` along the line.
    pub(super) fn height(&self, s: f64) -> f64 {
        let left = self.length - s;
        let below = match self.ends {
            [Some(fade), _] if s < fade.len => fade.below(s, self.depth),
            [_, Some(fade)] if left < fade.len => fade.below(left, self.depth),
            _ => self.depth,
        };
        self.top - below
    }

    /// From where to where along the line it is no higher than `z`.
    pub(super) fn span(&self, z: f64) -> [f64; 2] {
        let below = self.top - z;
        let [from, left] = self
            .ends
            .map(|e| e.map_or(0.0, |fade| fade.reached(below, self.depth)));
        [from, (self.length - left).max(from)]
    }

    /// Cuts along `path` between the places `from` and `to` (the tool is at
    /// the first) at the profile, nowhere below `z`: on the way down no
    /// faster than the plunge feed.
    pub(super) fn follow(
        &self,
        b: &mut PathBuilder,
        path: &Path,
        [from, to]: [f64; 2],
        z: f64,
        cutting: &Cutting,
    ) {
        if to - from <= NEAR {
            return;
        }
        let [level, rise] = self.span(z);
        let mut places = vec![level, rise];
        for (k, fade) in self.ends.iter().enumerate() {
            let Some(arc) = fade.as_ref().and_then(|f| f.arc.as_ref()) else {
                continue;
            };
            let marks = arc.marks(self.tolerance).into_iter();
            places.extend(marks.map(|s| if k == 0 { s } else { self.length - s }));
        }
        places.retain(|s| *s > from + NEAR && *s < to - NEAR);
        places.push(to);
        places.sort_by(f64::total_cmp);
        let height = |s: f64| {
            if s >= level - NEAR && s <= rise + NEAR {
                z
            } else {
                self.height(s).max(z)
            }
        };
        let mut at = from;
        for s in places {
            if s - at <= NEAR {
                continue;
            }
            let (z0, z1) = (height(at), height(s));
            let feed = held_feed(cutting.feed, cutting.plunge_feed, s - at, z0 - z1);
            path.slice(at, s).cut(b, z0, z1, feed);
            at = s;
        }
    }

    /// The stretch from an unfaded start that a ramp at `angle` degrees may
    /// go back and forth along on its way down by `depth` to `z`, and how
    /// far it goes in all: as [`super::super::entry::enter`] ramps, but
    /// nowhere below the fade of the other end. None: there is no room.
    pub(super) fn ramp_room(
        &self,
        z: f64,
        depth: f64,
        angle: f64,
        min_ramp: f64,
    ) -> Option<[f64; 2]> {
        let horizontal = depth / angle.to_radians().tan();
        // The profile only bends upwards: a ramp clear of it at both ends
        // of its lowest leg is clear of it all along.
        let clear = |leg: f64, legs: f64| self.height(leg) <= z + depth / (2.0 * legs) + 1e-9;
        let leg = self.length.min((horizontal / 2.0).max(min_ramp));
        if leg < min_ramp || leg <= SAME {
            return None;
        }
        let legs = (horizontal / (2.0 * leg) - 1e-9).ceil().max(1.0);
        if clear(leg, legs) {
            return Some([leg, 2.0 * leg * legs]);
        }
        let mut n = legs.max(1.0);
        loop {
            let leg = horizontal / (2.0 * n);
            if leg < min_ramp || leg <= SAME {
                return None;
            }
            if leg <= self.length && clear(leg, n) {
                return Some([leg, horizontal]);
            }
            n += 1.0;
        }
    }
}
