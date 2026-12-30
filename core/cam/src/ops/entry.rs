// SPDX-License-Identifier: MIT
//! Entries: how the tool goes down into the material at the start of a
//! cut (docs/cam.md, "Entries, tabs and leads"). A straight plunge needs
//! a center-cutting end mill; a ramp goes down along the cut back and
//! forth at a shallow angle, a helix goes down round a circle beside the
//! cut's start, so that the end mill cuts with its side. Where the helix
//! does not fit the ramp is taken, and where the ramp has no room either
//! (a cut shorter than the tool's radius) the plunge.

use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};

use super::adaptive::{EarlierCut, Rest};
use super::path::{Path, dist2, seg_distance};
use crate::geom::Segment;
use crate::tool::Tool;
use crate::toolpath::{Move, P3, PathBuilder, Toolpath};
use crate::{CamError, EntryFeeds};

/// How the tool goes down into the material.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Entry {
    /// Straight down at the plunge feed.
    #[default]
    Plunge,
    /// Down along the cut, back and forth, at `angle` degrees from the
    /// horizontal.
    Ramp { angle: f64 },
    /// Down round a helix of the tool center's `radius` (mm) at `angle`
    /// degrees, ending at the start of the cut; then once round at the
    /// depth.
    Helix { radius: f64, angle: f64 },
}

fn angle_ok(a: f64) -> bool {
    a.is_finite() && a > 0.0 && a < 90.0
}

impl Entry {
    pub fn validate(&self) -> Result<(), CamError> {
        match *self {
            Entry::Plunge => Ok(()),
            Entry::Ramp { angle } => {
                if angle_ok(angle) {
                    Ok(())
                } else {
                    Err(CamError::new(
                        "The ramp angle must be more than 0 and less than 90 degrees.",
                    ))
                }
            }
            Entry::Helix { radius, angle } => {
                if !(radius.is_finite() && radius > 0.0) {
                    return Err(CamError::new("The helix radius must be more than zero."));
                }
                if !angle_ok(angle) {
                    return Err(CamError::new(
                        "The helix angle must be more than 0 and less than 90 degrees.",
                    ));
                }
                Ok(())
            }
        }
    }
}

/// The entry an operation made in the end.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EntryUsed {
    Plunge,
    Ramp,
    Helix,
}

/// Where an entry may go.
pub(crate) struct EntrySpace<'a> {
    /// Whether the tool center may run round the circle (center, radius)
    /// without cutting what must stay.
    pub helix_fits: &'a (dyn Fn([f64; 2], f64) -> bool + Sync),
    /// The shortest stretch of the cut a ramp may run along (mm): one that
    /// needs less at its angle runs along this much, less steep.
    pub min_ramp: f64,
    /// The most a helix goes down in one turn (Adaptive Clearing's
    /// Maximum Ramp Stepdown, mm): a wider helix turns at a shallower
    /// angle ([`helix_angle`]); none, the angle alone. A ramp taken where
    /// the helix does not fit keeps the operation's angle.
    pub max_helix_step: Option<f64>,
}

/// The angle (degrees) of a helix of the tool center's `radius` that is no
/// steeper than `angle` and goes down at most `max_step` a turn (Maximum
/// Ramp Stepdown): `atan(max_step / (2 pi radius))` where that is
/// shallower.
pub(crate) fn helix_angle(angle: f64, radius: f64, max_step: Option<f64>) -> f64 {
    match max_step {
        Some(step) if radius > 0.0 && step > 0.0 => {
            angle.min((step / (TAU * radius)).atan().to_degrees())
        }
        _ => angle,
    }
}

/// Takes the tool from where it is, above the start of `path` and at or
/// above `top` (the material's top there), down to `z` at the start of
/// `path`: a plunge is one straight move at the plunge feed; a ramp or a
/// helix first comes down to `top` in a straight line at it, then goes
/// down at the ramp feed.
pub(crate) fn enter(
    b: &mut PathBuilder,
    entry: &Entry,
    path: &Path,
    top: f64,
    z: f64,
    feeds: EntryFeeds,
    space: &EntrySpace,
) -> EntryUsed {
    let feed = feeds.plunge;
    let here = b.at().expect("the tool is placed");
    let start = path.start().unwrap_or([here[0], here[1]]);
    let depth = top - z;
    if depth <= 1e-9 {
        b.line([start[0], start[1], z], feed);
        return EntryUsed::Plunge;
    }
    let down_to_top = |b: &mut PathBuilder| {
        if here[2] > top + 1e-9 {
            b.line([start[0], start[1], top], feed);
        }
    };
    let ramp_angle = match *entry {
        Entry::Plunge => None,
        Entry::Ramp { angle } => Some(angle),
        Entry::Helix { radius, angle } => {
            if let Some((center, ccw)) = helix_center(path, start, radius, space) {
                Helix {
                    center,
                    radius,
                    angle: helix_angle(angle, radius, space.max_helix_step),
                    ccw,
                }
                .cut(b, start, top, z, feeds);
                return EntryUsed::Helix;
            }
            Some(angle)
        }
    };
    if let Some(angle) = ramp_angle {
        let total = path.length();
        let horizontal = depth / angle.to_radians().tan();
        // A shallow level or a steep angle needs less than the shortest
        // stretch: the ramp runs along that, at less than the angle.
        let leg = total.min((horizontal / 2.0).max(space.min_ramp));
        if leg >= space.min_ramp && leg > 1e-6 {
            down_to_top(b);
            let legs = ((horizontal / (2.0 * leg)) - 1e-9).ceil().max(1.0) as usize;
            let forward = path.slice(0.0, leg);
            let back = forward.reversed();
            for i in 0..legs {
                let z0 = top - depth * (2 * i) as f64 / (2 * legs) as f64;
                let z1 = top - depth * (2 * i + 1) as f64 / (2 * legs) as f64;
                let z2 = if i + 1 == legs {
                    z
                } else {
                    top - depth * (2 * i + 2) as f64 / (2 * legs) as f64
                };
                forward.cut(b, z0, z1, feeds.ramp);
                back.cut(b, z1, z2, feeds.ramp);
            }
            return EntryUsed::Ramp;
        }
    }
    b.line([start[0], start[1], z], feed);
    EntryUsed::Plunge
}

/// Where `path`, of an operation that goes down by a ramp or a helix,
/// goes straight down into the material instead, the cut too short for
/// either ([`enter`]): each place once, at its first depth. Such a move
/// goes below all that was cut since the last rapid (coming down after a
/// tab goes back to the depth before it) and the cut runs on level (from
/// the top of a level the ramp or the helix goes on down). Left out where
/// the middle of the tool meets no material: `path` itself (with `tool`)
/// or one of the operations `before` cut there as deep already, or `air`
/// says there is none.
pub fn plunged(
    path: &Toolpath,
    tool: &Tool,
    before: &[EarlierCut],
    air: impl Fn(P3) -> bool,
) -> Vec<P3> {
    // As far round a cut's middle its floor is clear.
    let clear = (tool.flat_width() / 2.0).max(1e-6);
    let mut out: Vec<P3> = Vec::new();
    // What `before` cut at the depth asked for last: the places of a level
    // come one after another.
    let mut earlier: Option<(f64, Rest)> = None;
    let mut lowest = f64::INFINITY;
    for (i, w) in path.moves.windows(3).enumerate() {
        let (from, to, next) = (w[0].to(), w[1].to(), w[2].to());
        if matches!(w[0], Move::Rapid { .. }) {
            lowest = f64::INFINITY;
        }
        lowest = lowest.min(from[2]);
        let (p, z) = ([to[0], to[1]], to[2]);
        let straight_down = matches!(w[1], Move::Line { .. })
            && dist2([from[0], from[1]], p) < 1e-6
            && z < lowest - 1e-9
            && next[2] >= z;
        if !straight_down
            || out.iter().any(|q| dist2([q[0], q[1]], p) < clear)
            || air(to)
            || cut_there(&path.moves[..=i], p, z, clear)
        {
            continue;
        }
        if !before.is_empty() {
            if earlier.as_ref().is_none_or(|(at, _)| *at != z) {
                earlier = Some((z, Rest::at(before, z, 0.0)));
            }
            if earlier.as_ref().is_some_and(|(_, rest)| rest.cut_over(p)) {
                continue;
            }
        }
        out.push(to);
    }
    out
}

/// Whether one of `moves` cut within `clear` of `p` at `z` or below it, the
/// last ones looked at first.
fn cut_there(moves: &[Move], p: [f64; 2], z: f64, clear: f64) -> bool {
    moves.windows(2).rev().any(|w| {
        let (from, to) = (w[0].to(), w[1].to());
        let arc = match w[1] {
            Move::Rapid { .. } => return false,
            Move::Line { .. } => None,
            Move::Arc { center, ccw, .. } => Some((center, ccw)),
        };
        let cut = Segment {
            start: [from[0], from[1]],
            end: [to[0], to[1]],
            arc,
        };
        from[2].max(to[2]) <= z + 1e-6 && seg_distance(&cut, p) <= clear
    })
}

/// A helix of the tool center round `center`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Helix {
    pub center: [f64; 2],
    pub radius: f64,
    /// Degrees from the horizontal.
    pub angle: f64,
    pub ccw: bool,
}

impl Helix {
    /// From where the tool is, above `start` (a point of the circle):
    /// straight down to `top`, round and down to `z` in whole turns no
    /// steeper than the angle, then once round at `z` (the turns leave a
    /// slope on the floor). Straight down at the plunge feed, round at
    /// the ramp feed.
    pub(crate) fn cut(
        &self,
        b: &mut PathBuilder,
        start: [f64; 2],
        top: f64,
        z: f64,
        feeds: EntryFeeds,
    ) {
        let here = b.at().expect("the tool is placed");
        if here[2] > top + 1e-9 {
            b.line([start[0], start[1], top], feeds.plunge);
        }
        let feed = feeds.ramp;
        let depth = (top - z).max(0.0);
        let pitch = TAU * self.radius * self.angle.to_radians().tan();
        let turns = ((depth / pitch) - 1e-9).ceil().max(1.0) as usize;
        for i in 1..=turns {
            let zi = if i == turns {
                z
            } else {
                top - depth * i as f64 / turns as f64
            };
            b.arc([start[0], start[1], zi], self.center, self.ccw, feed);
        }
        b.arc([start[0], start[1], z], self.center, self.ccw, feed);
    }
}

/// The center of a helix through `start`, tangent to the path there, on
/// whichever side it fits; with whether it runs counter-clockwise.
pub(crate) fn helix_center(
    path: &Path,
    start: [f64; 2],
    radius: f64,
    space: &EntrySpace,
) -> Option<([f64; 2], bool)> {
    let t = path.tangent_at(0.0);
    let left = [-t[1], t[0]];
    for (n, ccw) in [(left, true), ([-left[0], -left[1]], false)] {
        let c = [start[0] + radius * n[0], start[1] + radius * n[1]];
        if (space.helix_fits)(c, radius) {
            return Some((c, ccw));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Cutting;
    use crate::geom::Contour;

    fn run(entry: Entry, path: &Path, fits: bool) -> (EntryUsed, Toolpath) {
        run_at(entry, path, fits, EntryFeeds::same(300.0))
    }

    fn run_at(entry: Entry, path: &Path, fits: bool, feeds: EntryFeeds) -> (EntryUsed, Toolpath) {
        let mut b = PathBuilder::new();
        let s = path.start().unwrap();
        b.rapid([s[0], s[1], 2.0]);
        let f = move |_: [f64; 2], _: f64| fits;
        let space = EntrySpace {
            helix_fits: &f,
            min_ramp: 3.0,
            max_helix_step: None,
        };
        let used = enter(&mut b, &entry, path, 0.0, -3.0, feeds, &space);
        (used, b.finish())
    }

    /// The feeds of the moves going down (the rapid left out), straight
    /// ones and arcs apart.
    fn feeds_of(p: &Toolpath) -> (Vec<f64>, Vec<f64>) {
        let (mut lines, mut arcs) = (Vec::new(), Vec::new());
        for m in &p.moves {
            match *m {
                Move::Line { feed, .. } => lines.push(feed),
                Move::Arc { feed, .. } => arcs.push(feed),
                Move::Rapid { .. } => {}
            }
        }
        (lines, arcs)
    }

    #[test]
    fn ramps_and_helixes_go_down_at_the_ramp_feed_and_plunges_at_the_plunge_feed() {
        // Ramp Feedrate (RF1): the way down to the top straight at the
        // plunge feed, the helix's turns and the ramp's legs at the ramp
        // feed; a plunge all at the plunge feed.
        let feeds = EntryFeeds {
            plunge: 300.0,
            ramp: 1050.0,
        };
        let path = Path::of(&Contour::rectangle([0.0, 0.0], [40.0, 20.0]));
        let helix = Entry::Helix {
            radius: 2.0,
            angle: 3.0,
        };
        let (used, p) = run_at(helix, &path, true, feeds);
        assert_eq!(used, EntryUsed::Helix);
        let (lines, arcs) = feeds_of(&p);
        assert_eq!(lines, vec![300.0], "down to the top");
        assert!(
            !arcs.is_empty() && arcs.iter().all(|&f| f == 1050.0),
            "{arcs:?}"
        );
        let (used, p) = run_at(Entry::Ramp { angle: 5.0 }, &path, false, feeds);
        assert_eq!(used, EntryUsed::Ramp);
        let (lines, _) = feeds_of(&p);
        assert_eq!(lines[0], 300.0, "down to the top");
        assert!(
            lines.len() > 2 && lines[1..].iter().all(|&f| f == 1050.0),
            "{lines:?}"
        );
        let (used, p) = run_at(Entry::Plunge, &path, false, feeds);
        assert_eq!(used, EntryUsed::Plunge);
        assert_eq!(feeds_of(&p), (vec![300.0], vec![]));
        // Without a ramp feed all at the plunge feed, as before.
        let old = Cutting {
            spindle_rpm: 8000.0,
            feed: 1500.0,
            plunge_feed: 300.0,
            ramp_feed: None,
        };
        assert_eq!(old.entry_feeds(), EntryFeeds::same(300.0));
        let new = Cutting {
            ramp_feed: Some(1050.0),
            ..old
        };
        assert_eq!(new.entry_feeds(), feeds);
    }

    #[test]
    fn a_ramp_goes_back_and_forth_along_the_cut_and_ends_at_its_start() {
        let path = Path::of(&Contour::rectangle([0.0, 0.0], [40.0, 20.0]));
        let (used, p) = run(Entry::Ramp { angle: 5.0 }, &path, false);
        assert_eq!(used, EntryUsed::Ramp);
        let end = p.moves.last().unwrap().to();
        assert!((end[0]).abs() < 1e-9 && end[1].abs() < 1e-9 && (end[2] + 3.0).abs() < 1e-12);
        // Never steeper than the angle: Z falls at most tan(5 deg) per mm.
        let mut at = p.moves[1].to();
        assert_eq!(at, [0.0, 0.0, 0.0]);
        for m in &p.moves[2..] {
            let to = m.to();
            let run = (to[0] - at[0]).hypot(to[1] - at[1]);
            assert!(at[2] - to[2] <= run * 5f64.to_radians().tan() + 1e-9);
            at = to;
        }
    }

    #[test]
    fn a_helix_turns_down_to_the_depth_and_once_round_there() {
        let path = Path::of(&Contour::rectangle([0.0, 0.0], [40.0, 20.0]));
        let (used, p) = run(
            Entry::Helix {
                radius: 2.0,
                angle: 3.0,
            },
            &path,
            true,
        );
        assert_eq!(used, EntryUsed::Helix);
        let arcs: Vec<&Move> = p
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Arc { .. }))
            .collect();
        // 3 mm at 2*pi*2*tan(3 deg) = 0.659 mm a turn: five turns and the
        // flat one.
        assert_eq!(arcs.len(), 6);
        for m in &arcs {
            let Move::Arc { to, center, .. } = **m else {
                unreachable!()
            };
            assert_eq!([to[0], to[1]], [0.0, 0.0]);
            assert!((center[0].hypot(center[1]) - 2.0).abs() < 1e-12);
        }
        assert_eq!(arcs[5].to()[2], -3.0);
        assert_eq!(arcs[4].to()[2], -3.0);
    }

    #[test]
    fn a_helix_that_does_not_fit_ramps_and_a_short_cut_plunges() {
        let path = Path::of(&Contour::rectangle([0.0, 0.0], [40.0, 20.0]));
        let helix = Entry::Helix {
            radius: 2.0,
            angle: 3.0,
        };
        assert_eq!(run(helix, &path, false).0, EntryUsed::Ramp);
        let short = Path::polyline(&[[0.0, 0.0], [1.0, 0.0]]);
        let (used, p) = run(helix, &short, false);
        assert_eq!(used, EntryUsed::Plunge);
        assert_eq!(
            p.moves.last(),
            Some(&Move::Line {
                to: [0.0, 0.0, -3.0],
                feed: 300.0
            })
        );
    }

    /// A level so shallow, or an angle so steep, that the ramp needs less
    /// than the shortest stretch: it runs along that stretch at less than
    /// the angle, on a cut that has the room; only a cut shorter than it
    /// plunges (GitHub #2077).
    #[test]
    fn a_shallow_level_ramps_along_the_shortest_stretch() {
        let long = Path::of(&Contour::rectangle([0.0, 0.0], [40.0, 20.0]));
        let short = Path::polyline(&[[0.0, 0.0], [2.9, 0.0]]);
        let enter_at = |path: &Path, entry: Entry, depth: f64| {
            let mut b = PathBuilder::new();
            b.rapid([0.0, 0.0, 2.0]);
            let space = EntrySpace {
                helix_fits: &|_, _| false,
                min_ramp: 3.0,
                max_helix_step: None,
            };
            let feeds = EntryFeeds::same(300.0);
            let used = enter(&mut b, &entry, path, 0.0, -depth, feeds, &space);
            (used, b.finish())
        };
        // 0.525 mm is where half the length 5 degrees need is 3 mm.
        for (angle, depth) in [
            (5.0, 0.01),
            (5.0, 0.5),
            (5.0, 0.524),
            (5.0, 0.526),
            (45.0, 3.0),
        ] {
            let helix = Entry::Helix { radius: 2.0, angle };
            for entry in [Entry::Ramp { angle }, helix] {
                let case = format!("{entry:?}, {depth} mm");
                let (used, p) = enter_at(&long, entry, depth);
                assert_eq!(used, EntryUsed::Ramp, "{case}");
                let mill = Tool::flat_end_mill(1, 6.0);
                assert!(plunged(&p, &mill, &[], |_| false).is_empty(), "{case}");
                assert_eq!(p.moves[1].to(), [0.0, 0.0, 0.0], "{case}");
                assert_eq!(p.moves.last().unwrap().to(), [0.0, 0.0, -depth], "{case}");
                for w in p.moves[1..].windows(2) {
                    let (from, to) = (w[0].to(), w[1].to());
                    let run = (to[0] - from[0]).hypot(to[1] - from[1]);
                    let fall = from[2] - to[2];
                    assert!(run >= 3.0 - 1e-9, "{case}: a leg of {run}");
                    assert!(fall <= run * angle.to_radians().tan() + 1e-9, "{case}");
                }
                assert_eq!(
                    enter_at(&short, entry, depth).0,
                    EntryUsed::Plunge,
                    "{case}"
                );
            }
        }
    }

    /// Maximum Ramp Stepdown: no turn of the helix goes down more than
    /// it; a ramp taken where the helix does not fit keeps its angle.
    #[test]
    fn a_helix_keeps_to_the_most_a_turn_and_a_ramp_to_its_angle() {
        let path = Path::of(&Contour::rectangle([0.0, 0.0], [40.0, 20.0]));
        let entry = Entry::Helix {
            radius: 2.0,
            angle: 3.0,
        };
        let cut = |fits: bool, step: Option<f64>| {
            let mut b = PathBuilder::new();
            b.rapid([0.0, 0.0, 2.0]);
            let f = move |_: [f64; 2], _: f64| fits;
            let space = EntrySpace {
                helix_fits: &f,
                min_ramp: 3.0,
                max_helix_step: step,
            };
            let used = enter(
                &mut b,
                &entry,
                &path,
                0.0,
                -3.0,
                EntryFeeds::same(300.0),
                &space,
            );
            (used, b.finish())
        };
        // The Z of each move's start and end.
        let drops = |p: &Toolpath| -> Vec<f64> {
            p.moves
                .windows(2)
                .filter(|w| matches!(w[1], Move::Arc { .. }))
                .map(|w| w[0].to()[2] - w[1].to()[2])
                .collect()
        };
        let (used, plain) = cut(true, None);
        assert_eq!(used, EntryUsed::Helix);
        let (_, capped) = cut(true, Some(0.25));
        let d = drops(&capped);
        assert!(d.iter().all(|&s| s <= 0.25 + 1e-9), "{d:?}");
        assert!(d.len() > drops(&plain).len());
        assert_eq!(capped.moves.last().unwrap().to()[2], -3.0);
        // Steeper than a turn of 0.659 mm: as without it.
        assert_eq!(cut(true, Some(1.0)).1, plain);
        // No room for the helix: the ramp at its own 3 degrees either way.
        assert_eq!(cut(false, Some(0.25)).1, cut(false, None).1);
        assert_eq!(cut(false, None).0, EntryUsed::Ramp);
    }
}
