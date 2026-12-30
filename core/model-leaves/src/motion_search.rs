// SPDX-License-Identifier: MIT
//! Two bodies over a motion (mitcad#7238): where one runs into the other,
//! where they come closer than wanted, and how close they come. The
//! `interference` query with a `motion` (`model-api/src/
//! interference_motion.rs`) measures the exact shapes with the kernel at
//! positions of the motion; the search here decides which positions to
//! measure, so it is tested without a kernel. The `assembly_path` search
//! ([`crate::assembly_path`]) rules its spans out, bisects its contact and
//! refines its clearance with the same functions ([`ruled_out`],
//! [`bisect`], [`golden`]).
//!
//! A position is a number from the motion's start (0) to its length, in
//! the motion's unit (mm, radians, a study's steps).
//!
//! - **Nothing between two positions is passed over silently.** Between two
//!   positions the clearance changes at most by the way the pair's points
//!   move against each other ([`movement`]), so a span whose clearances add
//!   up to at least that holds no contact. Boxes are asked first
//!   ([`PairMotion::surely_apart`]), then the shapes; then whether what is
//!   near only slides along itself ([`PairMotion::slides`]: a pin turning in
//!   its hole, a carriage on its rail). Any other span is halved, the
//!   longest first, until it is ruled out, shorter than
//!   [`PairSettings::graze`], or the pair's measurements are used up. What
//!   is left then is [`PairFound::unchecked`].
//! - **Bodies that slide on each other all the way** (a pin turning in its
//!   hole) are told at once ([`PairMotion::slides_throughout`],
//!   mitcad#7642): what touches at the start and only moves along itself
//!   from there needs no measurement at the positions after it.
//! - **The start.** Bodies that touch where the motion starts do not run
//!   into each other as long as no overlap appears; bodies that overlap
//!   there, as long as it does not grow ([`Start`]).
//! - **The first contact** is where the two begin to touch before they
//!   overlap, to [`PairSettings::tolerance`] of movement, so that it does
//!   not depend on how much overlap the kernel can tell.

use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, BinaryHeap};

use crate::datum::{SurfaceGeometry, Vec3};
use crate::transform::Transform;
use mitcad_vec3::{add_scaled, cross, distance, dot, norm, sub, unit};

/// A clearance under this (mm) is a contact.
pub const TOUCHING: f64 = 1e-6;
/// Bodies nearer than this (mm) where the motion starts touch there: the
/// joints' solver places parts to about a millionth of a millimetre.
pub const TOUCHING_AT_START: f64 = 1e-3;
/// The overlap of a pair that overlaps from the start grows when it gets
/// larger by this part of itself.
const GROWS: f64 = 1e-3;
/// How far (mm) the two may slide touching before they overlap for that
/// touch to be the contact's beginning.
const LEAD_IN: f64 = 0.1;
/// Overlapping ranges whose largest overlap is refined.
const MOST_REFINED: usize = 4;

// ---------------------------------------------------------------------
// The rules shared with the assembly path's search.

/// Whether two clearances (mm) rule a contact out between them when the
/// bodies move at most `movement` mm against each other there.
pub fn ruled_out(a: f64, b: f64, movement: f64) -> bool {
    a + b >= movement
}

/// Whether two faces with these distances (mm) at two positions, `movement`
/// mm apart, surely stay `keep` mm apart between them. Parallel faces that
/// pass right through each other have distances that add up to the movement
/// itself, so unlike two bodies (which are thicker than nothing, see
/// [`ruled_out`]) faces need more than that, by more than the distances are
/// rounded.
pub fn faces_stay_apart(ends: [f64; 2], movement: f64, keep: f64) -> bool {
    ends[0] + ends[1] > movement + 2.0 * keep + TOUCHING
}

/// The least clearance (mm) there can be between two positions with these
/// clearances, `movement` mm apart.
pub fn least_between(a: f64, b: f64, movement: f64) -> f64 {
    ((a + b - movement) / 2.0).max(0.0)
}

/// Bisects between a position where `inside` is false and one where it is
/// true until `near` takes the two; the last of each.
pub fn bisect<E>(
    mut clear: f64,
    mut hit: f64,
    mut near: impl FnMut(f64, f64) -> Result<bool, E>,
    mut inside: impl FnMut(f64) -> Result<bool, E>,
) -> Result<(f64, f64), E> {
    while !near(clear, hit)? {
        let middle = f64::midpoint(clear, hit);
        if middle <= clear.min(hit) || middle >= clear.max(hit) {
            break; // no position between them any more
        }
        if inside(middle)? {
            hit = middle;
        } else {
            clear = middle;
        }
    }
    Ok((clear, hit))
}

/// A golden-section search for the smallest value in `low..=high`, until
/// the two are `resolution` apart or a value is below `enough`. `value`
/// keeps the best itself.
pub fn golden<E>(
    mut low: f64,
    mut high: f64,
    resolution: f64,
    enough: f64,
    mut value: impl FnMut(f64) -> Result<f64, E>,
) -> Result<(), E> {
    const RATIO: f64 = 0.618_033_988_749_894_9;
    if high - low <= resolution {
        return Ok(());
    }
    let mut x1 = high - RATIO * (high - low);
    let mut x2 = low + RATIO * (high - low);
    let mut f1 = value(x1)?;
    let mut f2 = value(x2)?;
    let mut least = f1.min(f2);
    while high - low > resolution && least >= enough {
        if f1 <= f2 {
            high = x2;
            x2 = x1;
            f2 = f1;
            x1 = high - RATIO * (high - low);
            f1 = value(x1)?;
            least = least.min(f1);
        } else {
            low = x1;
            x1 = x2;
            f1 = f2;
            x2 = low + RATIO * (high - low);
            f2 = value(x2)?;
            least = least.min(f2);
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------
// Movement of a rigid body.

/// The longest way (mm) a point of the box with these `corners` goes from
/// placement `a` over `middle` to `b`: the way is a convex function of the
/// point, so a corner goes the farthest. Turning and sliding at once
/// count together. The way through the middle falls short of the curve by
/// about a third of what it is longer than the straight way; three times
/// that is added, which holds for a steady turn up to a whole one.
pub fn movement(a: &Transform, middle: &Transform, b: &Transform, corners: &[Vec3]) -> f64 {
    corners
        .iter()
        .map(|corner| {
            let [p, q, r] = [a, middle, b].map(|t| t.apply_point(*corner));
            let straight = distance(p, r);
            let bent = distance(p, q) + distance(q, r);
            2.0 * bent - straight
        })
        .fold(0.0, f64::max)
}

/// The angle (radians) between two placements.
pub fn turn_between(a: &Transform, b: &Transform) -> f64 {
    let trace: f64 = (0..3)
        .map(|r| (0..3).map(|c| a.linear[r][c] * b.linear[r][c]).sum::<f64>())
        .sum();
    ((trace - 1.0) / 2.0).clamp(-1.0, 1.0).acos()
}

/// Whether the motion `by` moves a surface along itself (a plane in its
/// plane, a cylinder about and along its axis, a cone and a torus about
/// theirs, a sphere about its centre), to `within` mm as far as `extent`
/// mm from its origin. Other surfaces: never.
pub fn keeps_surface(surface: &SurfaceGeometry, by: &Transform, extent: f64, within: f64) -> bool {
    // How far a point's image lies from the line.
    let off_line = |p: Vec3, origin: Vec3, axis: Vec3| {
        let from = sub(by.apply_point(p), origin);
        norm(add_scaled(from, axis, -dot(from, axis)))
    };
    let keeps_line = |origin: Vec3, axis: Vec3| {
        off_line(origin, origin, axis) <= within
            && off_line(add_scaled(origin, axis, extent), origin, axis) <= within
    };
    let same_side = |axis: Vec3| dot(by.apply_vector(axis), axis) > 0.0;
    match surface {
        SurfaceGeometry::Plane { origin, normal } => {
            let Some(normal) = unit(*normal) else {
                return false;
            };
            let aside = if normal[0].abs() < 0.9 {
                [1.0, 0.0, 0.0]
            } else {
                [0.0, 1.0, 0.0]
            };
            let Some(u) = unit(cross(normal, aside)) else {
                return false;
            };
            let v = cross(normal, u);
            same_side(normal)
                && [
                    *origin,
                    add_scaled(*origin, u, extent),
                    add_scaled(*origin, v, extent),
                ]
                .iter()
                .all(|p| dot(sub(by.apply_point(*p), *origin), normal).abs() <= within)
        }
        SurfaceGeometry::Cylinder { origin, axis, .. } => {
            unit(*axis).is_some_and(|axis| keeps_line(*origin, axis))
        }
        SurfaceGeometry::Cone { origin, axis, .. } => unit(*axis).is_some_and(|axis| {
            keeps_line(*origin, axis)
                && same_side(axis)
                && distance(by.apply_point(*origin), *origin) <= within
        }),
        SurfaceGeometry::Sphere { center, .. } => {
            distance(by.apply_point(*center), *center) <= within
        }
        SurfaceGeometry::Torus { center, axis, .. } => unit(*axis).is_some_and(|axis| {
            keeps_line(*center, axis) && distance(by.apply_point(*center), *center) <= within
        }),
        SurfaceGeometry::Other { .. } => false,
    }
}

// ---------------------------------------------------------------------
// The search of a pair.

/// Why a search ends before it is done; what it found stays.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Halt {
    /// Cancelled by the user.
    Cancelled,
    /// The check's time is over.
    Time,
}

/// What the kernel measured at a position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Measured {
    /// The clearance (mm, 0 touching or overlapping) and the volume the two
    /// share (mm³).
    Known { clearance: f64, volume: f64 },
    /// It has no answer there.
    Unknown,
}

/// Two bodies of a motion as the search asks about them.
pub trait PairMotion {
    /// The longest way (mm) a point of one body moves against the other
    /// from `a` to `b`; None where the motion cannot be made at one of them
    /// or between them.
    fn movement(&mut self, a: f64, b: f64) -> Result<Option<f64>, Halt>;

    /// A clearance (mm) the two surely have at `t`, by their boxes; None
    /// where the motion cannot be made.
    fn surely_apart(&mut self, t: f64) -> Result<Option<f64>, Halt>;

    /// The exact clearance and overlap at `t`.
    fn measure(&mut self, t: f64) -> Result<Measured, Halt>;

    /// Whether the faces that `movement` could bring closer than `keep` mm
    /// from `a` to `b` only slide along themselves, so that nothing comes
    /// closer by it.
    fn slides(&mut self, a: f64, b: f64, movement: f64, keep: f64) -> Result<bool, Halt>;

    /// Whether the two, which touch at the first of `positions`, only slide
    /// along themselves from there to every other one, so that they overlap
    /// at none: an answer that takes no measurement. False where it cannot
    /// be told.
    fn slides_throughout(&mut self, _positions: &[f64]) -> Result<bool, Halt> {
        Ok(false)
    }
}

/// How a pair is searched.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PairSettings {
    /// The motion's length in its unit (> 0).
    pub length: f64,
    /// Clearances below this are listed, mm (0: collisions only).
    pub wanted: f64,
    /// Overlaps up to this are none, mm³.
    pub min_volume: f64,
    /// The area (mm²) of the smaller body: what an overlap grows by at most
    /// for each mm it moves.
    pub area: f64,
    /// How closely the ends of a range are found, mm of movement.
    pub tolerance: f64,
    /// Between two positions without contact this close (mm of movement)
    /// nothing is looked for.
    pub graze: f64,
    /// The most positions measured to rule spans out.
    pub most_probes: usize,
}

/// How the two bodies stand where the motion starts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Start {
    Clear,
    Touching,
    /// They share this volume, mm³.
    Overlapping(f64),
    /// Not known: treated as clear.
    Unknown,
}

/// A part of the motion, both ends in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Range {
    pub from: f64,
    pub to: f64,
}

/// A clearance or a volume at a position.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct At {
    pub at: f64,
    pub value: f64,
}

/// What a pair's search found.
#[derive(Debug, Clone, PartialEq)]
pub struct PairFound {
    pub start: Start,
    /// Where one runs into the other (from the start overlapping: where the
    /// overlap is larger than there), in order.
    pub collides: Vec<Range>,
    /// The largest overlap in them, mm³.
    pub deepest: Option<At>,
    /// Without a collision: where they are closer than wanted, in order.
    pub close: Vec<Range>,
    /// The smallest clearance measured, mm: refined for a pair closer than
    /// wanted.
    pub least: Option<At>,
    /// Where nothing is known, in order.
    pub unchecked: Vec<Range>,
    /// Why the search ended before it was done.
    pub halted: Option<Halt>,
}

/// A position as a key in their order (positions are never negative).
fn key(t: f64) -> u64 {
    (t.max(0.0) + 0.0).to_bits()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Class {
    Clear,
    /// Clear from the start, now touching without an overlap.
    Touches,
    /// Closer than wanted.
    Close,
    Collides,
    Unknown,
}

/// A span waiting for its turn, the one with the largest `first` first.
#[derive(Debug, Clone, Copy)]
struct Waiting {
    first: f64,
    a: f64,
    b: f64,
    /// None: the motion cannot be made somewhere in it.
    movement: Option<f64>,
}

impl PartialEq for Waiting {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Waiting {}

impl PartialOrd for Waiting {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Waiting {
    fn cmp(&self, other: &Self) -> Ordering {
        // (Of equal ones the earlier in the motion.)
        self.first
            .total_cmp(&other.first)
            .then(other.a.total_cmp(&self.a))
    }
}

enum Verdict {
    /// Nothing between the ends that the ends do not tell.
    Settled,
    /// Halved: `free` where it ends by itself (the end of a range).
    Halve { free: bool },
    /// Nothing can be known.
    Open,
}

/// The search of one pair: [`PairSearch::run`] finds what is listed, then
/// [`PairSearch::least`] how close the two come where nothing is.
#[derive(Debug, Clone)]
pub struct PairSearch {
    settings: PairSettings,
    start: Start,
    /// What was measured, by position.
    measured: BTreeMap<u64, (f64, Measured)>,
    /// Every position looked at, measured or told by the boxes.
    seen: BTreeSet<u64>,
    /// Measurements made to rule spans out.
    spent: usize,
}

impl PairSearch {
    pub fn new(settings: PairSettings) -> Self {
        Self {
            settings,
            start: Start::Unknown,
            measured: BTreeMap::new(),
            seen: BTreeSet::new(),
            spent: 0,
        }
    }

    fn measure(&mut self, pair: &mut impl PairMotion, t: f64) -> Result<Measured, Halt> {
        if let Some((_, known)) = self.measured.get(&key(t)) {
            return Ok(*known);
        }
        let found = pair.measure(t)?;
        self.measured.insert(key(t), (t, found));
        self.seen.insert(key(t));
        Ok(found)
    }

    /// The clearance wanted of this pair: bodies that touch or overlap
    /// where they start are not asked to keep one.
    fn wanted(&self) -> f64 {
        match self.start {
            Start::Clear | Start::Unknown => self.settings.wanted,
            Start::Touching | Start::Overlapping(_) => 0.0,
        }
    }

    fn class(&self, measured: Measured) -> Class {
        let Measured::Known { clearance, volume } = measured else {
            return Class::Unknown;
        };
        let limit = match self.start {
            Start::Overlapping(before) => self.overlap_limit(before),
            _ => self.settings.min_volume,
        };
        if volume > limit {
            return Class::Collides;
        }
        match self.start {
            Start::Touching | Start::Overlapping(_) => Class::Clear,
            Start::Clear | Start::Unknown => {
                if clearance <= TOUCHING {
                    Class::Touches
                } else if clearance < self.settings.wanted {
                    Class::Close
                } else {
                    Class::Clear
                }
            }
        }
    }

    /// Searches the motion from its start; `grid` are the positions the
    /// caller placed the bodies at, in order, the start and the end among
    /// them.
    pub fn run(&mut self, pair: &mut impl PairMotion, grid: &[f64]) -> PairFound {
        let mut unchecked = Vec::new();
        let mut halted = self.begin(pair, grid).err();
        if halted.is_some() {
            unchecked.extend(ends(grid));
        } else {
            match self.slides_throughout(pair, grid) {
                Ok(true) => {}
                Ok(false) => halted = self.rule_out(pair, grid, &mut unchecked).err(),
                Err(halt) => {
                    unchecked.extend(ends(grid));
                    halted = Some(halt);
                }
            }
        }
        let mut found = PairFound {
            start: self.start,
            collides: Vec::new(),
            deepest: None,
            close: Vec::new(),
            least: None,
            unchecked: merged(unchecked),
            halted,
        };
        if halted.is_none() {
            // The worst of what was found; a halt here leaves what is known.
            found.halted = self.refine(pair).err();
        }
        found.collides = self.collisions(pair);
        if found.collides.is_empty() && self.wanted() > 0.0 {
            found.close = self.runs(|class| matches!(class, Class::Close | Class::Touches));
        }
        found.deepest = self
            .volumes()
            .into_iter()
            .filter(|at| {
                found
                    .collides
                    .iter()
                    .any(|range| range.from <= at.at && at.at <= range.to)
            })
            .reduce(|best, at| if at.value > best.value { at } else { best });
        found.least = self.least_measured();
        found
    }

    /// How the two stand at the start.
    fn begin(&mut self, pair: &mut impl PairMotion, grid: &[f64]) -> Result<(), Halt> {
        let Some(&first) = grid.first() else {
            return Ok(());
        };
        self.seen.extend(grid.iter().map(|t| key(*t)));
        // Boxes apart: clear without a measurement.
        self.start = match pair.surely_apart(first)? {
            None => Start::Unknown,
            Some(apart) if apart > TOUCHING_AT_START => Start::Clear,
            Some(_) => match self.measure(pair, first)? {
                Measured::Unknown => Start::Unknown,
                Measured::Known { volume, .. } if volume > self.settings.min_volume => {
                    Start::Overlapping(volume)
                }
                Measured::Known { clearance, .. } if clearance <= TOUCHING_AT_START => {
                    Start::Touching
                }
                Measured::Known { .. } => Start::Clear,
            },
        };
        Ok(())
    }

    /// Whether bodies that touch at the start slide on each other over the
    /// whole of `grid`, the middles of its spans asked too.
    fn slides_throughout(&self, pair: &mut impl PairMotion, grid: &[f64]) -> Result<bool, Halt> {
        if self.start != Start::Touching {
            return Ok(false);
        }
        let positions: Vec<f64> = grid
            .windows(2)
            .flat_map(|w| [w[0], f64::midpoint(w[0], w[1])])
            .chain(grid.last().copied())
            .collect();
        pair.slides_throughout(&positions)
    }

    /// Rules the spans of `grid` out or halves them, the one the bodies
    /// move the most in first, so that what is left when the measurements
    /// are used up is short everywhere.
    fn rule_out(
        &mut self,
        pair: &mut impl PairMotion,
        grid: &[f64],
        unchecked: &mut Vec<Range>,
    ) -> Result<(), Halt> {
        let mut waiting = BinaryHeap::new();
        let mut result = Ok(());
        for (i, w) in grid.windows(2).enumerate() {
            match self.waiting(pair, w[0], w[1]) {
                Ok(span) => waiting.push(span),
                Err(halt) => {
                    unchecked.extend(ends(&grid[i..]));
                    result = Err(halt);
                    break;
                }
            }
        }
        while result.is_ok() {
            let Some(span) = waiting.pop() else {
                return Ok(());
            };
            result = self.settle(pair, span, &mut waiting, unchecked);
            if result.is_err() {
                unchecked.push(Range {
                    from: span.a,
                    to: span.b,
                });
            }
        }
        unchecked.extend(waiting.into_iter().map(|span| Range {
            from: span.a,
            to: span.b,
        }));
        result
    }

    fn waiting(&self, pair: &mut impl PairMotion, a: f64, b: f64) -> Result<Waiting, Halt> {
        let movement = pair.movement(a, b)?;
        Ok(Waiting {
            first: movement.unwrap_or(f64::INFINITY),
            a,
            b,
            movement,
        })
    }

    fn settle(
        &mut self,
        pair: &mut impl PairMotion,
        span: Waiting,
        waiting: &mut BinaryHeap<Waiting>,
        unchecked: &mut Vec<Range>,
    ) -> Result<(), Halt> {
        let before = self.measured.len();
        let verdict = self.judge(pair, span)?;
        let free = match verdict {
            Verdict::Settled => return Ok(()),
            Verdict::Open => None,
            Verdict::Halve { free } => Some(free),
        };
        let middle = f64::midpoint(span.a, span.b);
        let room = self.spent < self.settings.most_probes;
        let halves = free.is_some_and(|free| free || room) && middle > span.a && middle < span.b;
        if !halves {
            unchecked.push(Range {
                from: span.a,
                to: span.b,
            });
            return Ok(());
        }
        let halves = [
            self.waiting(pair, span.a, middle)?,
            self.waiting(pair, middle, span.b)?,
        ];
        if free == Some(false) {
            self.spent += 1 + (self.measured.len() - before);
        }
        self.seen.insert(key(middle));
        waiting.extend(halves);
        Ok(())
    }

    fn judge(&mut self, pair: &mut impl PairMotion, span: Waiting) -> Result<Verdict, Halt> {
        let Waiting { a, b, .. } = span;
        let sure = [pair.surely_apart(a)?, pair.surely_apart(b)?];
        let Some(movement) = span.movement else {
            // The motion cannot be made at an end or between: nearer to the
            // positions where it can, so that what is told is no longer than
            // it must be.
            let nowhere = sure[0].is_none() && sure[1].is_none();
            return Ok(if nowhere || b - a <= self.settings.length * 1e-4 {
                Verdict::Open
            } else {
                Verdict::Halve { free: true }
            });
        };
        let wanted = self.wanted();
        let clear = |x: f64, y: f64| ruled_out(x, y, movement + 2.0 * wanted);
        if let [Some(x), Some(y)] = sure
            && x.min(y) > TOUCHING
            && clear(x, y)
        {
            return Ok(Verdict::Settled);
        }
        let ends = [self.measure(pair, a)?, self.measure(pair, b)?];
        let classes = ends.map(|end| self.class(end));
        let [x, y] = ends.map(|end| match end {
            Measured::Known { clearance, .. } => clearance,
            Measured::Unknown => 0.0,
        });
        Ok(match classes {
            [Class::Unknown, Class::Unknown] => Verdict::Open,
            [Class::Collides, Class::Collides] => Verdict::Settled,
            // Beside a position without an answer: a stretch shorter than
            // a graze is none.
            [one, other] if one == Class::Unknown || other == Class::Unknown => {
                if movement <= self.settings.graze {
                    Verdict::Settled
                } else {
                    Verdict::Halve { free: true }
                }
            }
            [one, other] if one != other => {
                if movement <= self.settings.tolerance {
                    Verdict::Settled
                } else {
                    Verdict::Halve { free: true }
                }
            }
            // An overlap from the start that cannot have grown between.
            [Class::Clear, Class::Clear] if self.cannot_grow(&ends, movement) => Verdict::Settled,
            // Both without a collision, alike.
            [class, _] => {
                let keep = if class == Class::Clear { wanted } else { 0.0 };
                if ruled_out(x, y, movement + 2.0 * keep)
                    || movement <= self.settings.graze
                    || pair.slides(a, b, movement, keep)?
                {
                    Verdict::Settled
                } else {
                    Verdict::Halve { free: false }
                }
            }
        })
    }

    /// Whether bodies that overlap from the start cannot overlap more than
    /// there between two positions `movement` mm apart.
    fn cannot_grow(&self, ends: &[Measured; 2], movement: f64) -> bool {
        let Start::Overlapping(before) = self.start else {
            return false;
        };
        let [
            Measured::Known { volume: a, .. },
            Measured::Known { volume: b, .. },
        ] = *ends
        else {
            return false;
        };
        f64::midpoint(a, b) + self.settings.area * movement / 2.0 <= self.overlap_limit(before)
    }

    /// What bodies overlapping by `before` from the start may overlap by.
    fn overlap_limit(&self, before: f64) -> f64 {
        before + self.settings.min_volume.max(before * GROWS)
    }

    /// The positions measured, in order.
    fn classes(&self) -> Vec<(f64, Class)> {
        self.measured
            .values()
            .map(|(t, measured)| (*t, self.class(*measured)))
            .collect()
    }

    fn volumes(&self) -> Vec<At> {
        self.measured
            .values()
            .filter_map(|(at, measured)| match measured {
                Measured::Known { volume, .. } => Some(At {
                    at: *at,
                    value: *volume,
                }),
                Measured::Unknown => None,
            })
            .collect()
    }

    /// The positions measured where the two overlap, in order, with the
    /// volume they share: what an accepted overlap is compared at
    /// (mitcad#7242).
    pub fn overlaps(&self) -> Vec<At> {
        self.volumes()
            .into_iter()
            .filter(|at| at.value > self.settings.min_volume)
            .collect()
    }

    fn least_measured(&self) -> Option<At> {
        self.measured
            .values()
            .filter_map(|(at, measured)| match measured {
                Measured::Known { clearance, .. } => Some(At {
                    at: *at,
                    value: *clearance,
                }),
                Measured::Unknown => None,
            })
            .reduce(|best, at| if at.value < best.value { at } else { best })
    }

    /// The stretches of measured positions of these classes.
    fn runs(&self, of: impl Fn(Class) -> bool) -> Vec<Range> {
        let mut found: Vec<Range> = Vec::new();
        let mut open = false;
        for (t, class) in self.classes() {
            if !of(class) {
                open = false;
            } else if open {
                if let Some(range) = found.last_mut() {
                    range.to = t;
                }
            } else {
                found.push(Range { from: t, to: t });
                open = true;
            }
        }
        found
    }

    /// Where the two run into each other. Bodies clear at the start begin
    /// to where they touch, shortly before the overlap can be told.
    fn collisions(&self, pair: &mut impl PairMotion) -> Vec<Range> {
        let mut found = self.runs(|class| class == Class::Collides);
        let classes = self.classes();
        for range in &mut found {
            let (from, to) = (range.from, range.to);
            range.from = lead(pair, from, classes.iter().rev().filter(|(t, _)| *t < from));
            range.to = lead(pair, to, classes.iter().filter(|(t, _)| *t > to));
        }
        found
    }

    /// The largest overlap of the ranges, or the smallest clearance of a
    /// pair closer than wanted.
    fn refine(&mut self, pair: &mut impl PairMotion) -> Result<(), Halt> {
        let ranges = self.runs(|class| class == Class::Collides);
        if ranges.is_empty() {
            let close = self.runs(|class| matches!(class, Class::Close | Class::Touches));
            if self.wanted() > 0.0 && !close.is_empty() {
                self.least(pair, &|| f64::INFINITY)?;
            }
            return Ok(());
        }
        for range in ranges.iter().take(MOST_REFINED) {
            let width = range.to - range.from;
            if width <= 0.0 {
                continue;
            }
            // Enough positions in a short range too.
            for k in 1..4 {
                self.measure(pair, range.from + width * f64::from(k) / 4.0)?;
            }
            let inside: Vec<At> = self
                .volumes()
                .into_iter()
                .filter(|at| range.from <= at.at && at.at <= range.to)
                .collect();
            let Some(best) = (0..inside.len()).reduce(|best, i| {
                if inside[i].value > inside[best].value {
                    i
                } else {
                    best
                }
            }) else {
                continue;
            };
            let low = inside[best.saturating_sub(1)].at;
            let high = inside[(best + 1).min(inside.len() - 1)].at;
            golden(
                low,
                high,
                width * 1e-3,
                f64::NEG_INFINITY,
                |t| -> Result<f64, Halt> {
                    Ok(match self.measure(pair, t)? {
                        Measured::Known { volume, .. } => -volume,
                        Measured::Unknown => 0.0,
                    })
                },
            )?;
        }
        Ok(())
    }

    /// The smallest clearance of the pair over the motion, to a thousandth
    /// of a millimetre or a hundredth of itself. A pair that cannot come
    /// nearer than `others` (what other pairs have, asked anew at each
    /// step) is left as it is.
    pub fn least(
        &mut self,
        pair: &mut impl PairMotion,
        others: &dyn Fn() -> f64,
    ) -> Result<Option<At>, Halt> {
        let mut waiting = BinaryHeap::new();
        let seen: Vec<f64> = self.seen.iter().map(|bits| f64::from_bits(*bits)).collect();
        for w in seen.windows(2) {
            self.wait_for_least(pair, w[0], w[1], &mut waiting)?;
        }
        let most = self.spent + self.settings.most_probes;
        while let Some(span) = waiting.pop() {
            let best = self
                .least_measured()
                .map_or(f64::INFINITY, |least| least.value);
            let own = if best.is_finite() {
                best - (best * 0.01).max(self.settings.graze)
            } else {
                f64::INFINITY
            };
            let enough = own.min(others() - self.settings.graze);
            // (Waiting by the smallest clearance it can hold.)
            if -span.first >= enough || self.spent >= most {
                break;
            }
            let Some(movement) = span.movement else {
                continue;
            };
            let known = self.measured.len();
            self.measure(pair, span.a)?;
            self.measure(pair, span.b)?;
            self.spent += 1;
            if self.measured.len() > known {
                // Measured now, no longer told by the boxes.
                self.wait_for_least(pair, span.a, span.b, &mut waiting)?;
                continue;
            }
            if movement <= self.settings.graze
                || pair.slides(span.a, span.b, movement, enough.max(0.0))?
            {
                continue;
            }
            let middle = f64::midpoint(span.a, span.b);
            if middle <= span.a || middle >= span.b {
                continue;
            }
            self.measure(pair, middle)?;
            self.wait_for_least(pair, span.a, middle, &mut waiting)?;
            self.wait_for_least(pair, middle, span.b, &mut waiting)?;
        }
        // Between the positions beside it.
        if let Some(best) = self.least_measured()
            && best.value > TOUCHING
            && best.value <= others()
        {
            let at = key(best.at);
            let low = self
                .measured
                .range(..at)
                .next_back()
                .map_or(best.at, |(_, (t, _))| *t);
            let high = self
                .measured
                .range(at + 1..)
                .next()
                .map_or(best.at, |(_, (t, _))| *t);
            golden(
                low,
                high,
                self.settings.length * 1e-6,
                TOUCHING,
                |t| -> Result<f64, Halt> {
                    Ok(match self.measure(pair, t)? {
                        Measured::Known { clearance, .. } => clearance,
                        Measured::Unknown => f64::INFINITY,
                    })
                },
            )?;
        }
        Ok(self.least_measured())
    }

    /// A span in line by the smallest clearance it can hold.
    fn wait_for_least(
        &self,
        pair: &mut impl PairMotion,
        a: f64,
        b: f64,
        waiting: &mut BinaryHeap<Waiting>,
    ) -> Result<(), Halt> {
        let Some(movement) = pair.movement(a, b)? else {
            return Ok(()); // told as not checked
        };
        let mut ends = [0.0; 2];
        for (end, t) in ends.iter_mut().zip([a, b]) {
            *end = match self.measured.get(&key(t)) {
                Some((_, Measured::Known { clearance, .. })) => *clearance,
                Some((_, Measured::Unknown)) => return Ok(()),
                None => pair.surely_apart(t)?.unwrap_or(0.0),
            };
        }
        waiting.push(Waiting {
            first: -least_between(ends[0], ends[1], movement),
            a,
            b,
            movement: Some(movement),
        });
        Ok(())
    }

    /// The least clearance the boxes and what was measured leave possible
    /// anywhere in the motion: pairs are asked for their
    /// [`PairSearch::least`] by it, the smallest first.
    pub fn least_possible(&self, pair: &mut impl PairMotion) -> Result<f64, Halt> {
        let mut waiting = BinaryHeap::new();
        let seen: Vec<f64> = self.seen.iter().map(|bits| f64::from_bits(*bits)).collect();
        for w in seen.windows(2) {
            self.wait_for_least(pair, w[0], w[1], &mut waiting)?;
        }
        Ok(waiting.peek().map_or(f64::INFINITY, |span| -span.first))
    }
}

/// The farthest of the `positions` beside the end `from` of a range, from it
/// outwards, up to which the two only touch within [`LEAD_IN`] of it; `from`
/// itself without one.
fn lead<'a>(
    pair: &mut impl PairMotion,
    from: f64,
    positions: impl Iterator<Item = &'a (f64, Class)>,
) -> f64 {
    let mut end = from;
    for (t, class) in positions {
        let (a, b) = (t.min(from), t.max(from));
        if *class != Class::Touches
            || !matches!(pair.movement(a, b), Ok(Some(way)) if way <= LEAD_IN)
        {
            break;
        }
        end = *t;
    }
    end
}

/// The whole of what these positions go over; none of fewer than two.
fn ends(positions: &[f64]) -> Option<Range> {
    match positions {
        [first, .., last] => Some(Range {
            from: *first,
            to: *last,
        }),
        _ => None,
    }
}

/// Ranges in order, those that meet made one.
pub fn merged(mut ranges: Vec<Range>) -> Vec<Range> {
    ranges.sort_by(|a, b| a.from.total_cmp(&b.from));
    let mut out: Vec<Range> = Vec::with_capacity(ranges.len());
    for range in ranges {
        match out.last_mut() {
            Some(last) if range.from <= last.to => last.to = last.to.max(range.to),
            _ => out.push(range),
        }
    }
    out
}
