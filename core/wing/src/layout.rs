// SPDX-License-Identifier: MIT
//! Where the ribs are (`docs/wings.md`, "Ribs"): the stretches and what a
//! distribution puts into them, which rib an override means, and the plane
//! each rib lies in.

use mitcad_vec3::{Vec3, add, add_scaled, cross, dot, scale, sub, unit};

use crate::keys::{BodyOf, MAX_INSIDE};
use crate::refusal::Refusal;
use crate::spars;
use crate::spec::{
    Along, Boundary, Distribution, Given, Orientation, RibGroup, RibKey, RibOrigin, RibRef,
    RibShape, SparSpec, Within,
};
use crate::wing::Wing;

/// Places along the span closer than this are one place, mm.
const SAME: f64 = 1e-6;

/// Shares of a stretch closer than this are one share. (Two even divisions
/// with at most 400 intervals have no two shares nearer than 6e-6.)
const SAME_SHARE: f64 = 1e-6;

/// A remainder smaller than this share of a spacing makes no interval of its
/// own.
const REMAINDER: f64 = 1e-6;

/// The least part of the span's direction a rib's normal has: a rib nearly
/// along the span has no section.
const LEAST_ACROSS: f64 = 0.1;

/// A plane with axes of its own: the point `(a, b)` is `origin + a x_axis +
/// b y_axis`; the normal is `x_axis × y_axis`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Plane {
    pub origin: [f64; 3],
    pub x_axis: [f64; 3],
    pub y_axis: [f64; 3],
}

impl Plane {
    /// The plane through `at` square to `normal` (a unit vector), its y as
    /// near the root plane's as the plane allows, its origin the point
    /// nearest the wing's: parallel to the root it has the coordinates of
    /// the wing's sections.
    pub(crate) fn across(normal: Vec3, at: Vec3) -> Option<Self> {
        const UP: Vec3 = [0.0, 1.0, 0.0];
        let y_axis = unit(add_scaled(UP, normal, -normal[1]))?;
        let x_axis = cross(y_axis, normal);
        let origin = scale(normal, dot(at, normal));
        Some(Self {
            origin,
            x_axis,
            y_axis,
        })
    }

    pub fn normal(&self) -> [f64; 3] {
        cross(self.x_axis, self.y_axis)
    }

    /// The point with these coordinates in the plane.
    pub fn point(&self, p: [f64; 2]) -> [f64; 3] {
        add_scaled(
            add_scaled(self.origin, self.x_axis, p[0]),
            self.y_axis,
            p[1],
        )
    }

    /// The coordinates of `p` moved into the plane square to it.
    pub fn coordinates(&self, p: [f64; 3]) -> [f64; 2] {
        self.along(sub(p, self.origin))
    }

    /// A direction's part in the plane.
    pub(crate) fn along(&self, v: Vec3) -> [f64; 2] {
        [dot(v, self.x_axis), dot(v, self.y_axis)]
    }

    /// The plane moved along its normal.
    pub(crate) fn moved(&self, normal: Vec3, by: f64) -> Self {
        Self {
            origin: add_scaled(self.origin, normal, by),
            ..*self
        }
    }
}

/// Which half of the wing the ribs are for. Both halves have the same
/// numbers; only the keys, the bodies and the rib on the root's plane
/// differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Half {
    /// The half whose keys end in `:m`.
    pub mirrored: bool,
    /// The other half has ribs too: the root rib is one, centered on the
    /// root's plane, and belongs to the half that is not mirrored.
    pub paired: bool,
}

/// How a rib lies at its place along the span.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lie {
    /// Its middle plane goes through the place; where a face would stand
    /// out of the panels the structure has, the rib moves in as far.
    Centered,
    /// From this far outside the place outwards.
    Outwards(f64),
    /// From this far inside the place inwards.
    Inwards(f64),
}

/// A rib of a group, before its shape is known.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RibPlace {
    pub key: RibKey,
    /// The index in [`Wing::panels`] of the panel it lies in, the inner one
    /// at a boundary.
    pub panel: usize,
    /// Its place along z.
    pub station: f64,
    pub lie: Lie,
    /// The other rib of a pair at an end of the wing, which lies between
    /// the end and this one: [`seat`] needs its thickness.
    pub behind: Option<RibKey>,
    /// Of a rib inside a stretch.
    pub within: Option<Within>,
    /// [`BodyOf::number`].
    pub body: u32,
    /// From 1, in its group from the root outwards: for its name. The same
    /// on both halves, whose shared root rib is the first one of both.
    pub number: usize,
    /// The one rib of both halves, on the root's plane.
    pub shared: bool,
}

/// A stretch a distribution divided.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    pub group: u32,
    /// The number of the panel it starts with.
    pub panel: u32,
    pub intervals: u32,
    /// [`Within::between`].
    pub between: [Boundary; 2],
    /// The length of each interval but the last, of the stretch's.
    pub step: f64,
}

impl Stretch {
    /// The place of its rib `n`.
    fn within(&self, n: u32) -> Within {
        Within {
            of: self.intervals,
            between: self.between,
            share: f64::from(n) * self.step,
        }
    }

    /// The number of the rib at a share of it.
    fn at(&self, share: f64) -> Option<u32> {
        let n = (share / self.step).round();
        (n >= 1.0 && n < f64::from(self.intervals) && (n * self.step - share).abs() <= SAME_SHARE)
            .then_some(n as u32)
    }
}

/// The stretch with the ribs `key` is one of.
fn stretch_of<'a>(stretches: &'a [Stretch], key: &RibKey) -> Option<&'a Stretch> {
    let RibOrigin::Inside { panel, .. } = key.origin else {
        return None;
    };
    stretches
        .iter()
        .find(|s| s.group == key.group && s.panel == panel)
}

/// [`Layout::numbered`].
fn numbered(stretches: &[Stretch], rib: &RibRef) -> Option<Within> {
    let RibOrigin::Inside { n, .. } = rib.key.origin else {
        return None;
    };
    let stretch = stretch_of(stretches, &rib.key)?;
    let same = match rib.given {
        Given::Key => true,
        Given::Of(of) => of == stretch.intervals,
        Given::Within(was) => was.of == stretch.intervals && was.between == stretch.between,
    };
    (same && (1..stretch.intervals).contains(&n)).then(|| stretch.within(n))
}

/// [`Layout::resolve`]; `keys` are those of all the ribs there are.
fn resolved(
    stretches: &[Stretch],
    mut keys: impl Iterator<Item = RibKey>,
    rib: &RibRef,
) -> Option<RibKey> {
    let key = rib.key;
    let RibOrigin::Inside { panel, .. } = key.origin else {
        let there =
            keys.any(|k| k.group == key.group && k.origin == key.origin && k.second == key.second);
        return there.then_some(key);
    };
    if numbered(stretches, rib).is_some() {
        return Some(key);
    }
    let Given::Within(was) = rib.given else {
        return None;
    };
    let stretch = stretch_of(stretches, &key)?;
    if was.between != stretch.between || was.of == stretch.intervals {
        return None;
    }
    let n = stretch.at(was.share)?;
    Some(RibKey {
        origin: RibOrigin::Inside { panel, n },
        ..key
    })
}

/// The ribs of all groups on one half.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Layout {
    /// Group by group, each from the root outwards.
    pub ribs: Vec<RibPlace>,
    /// Ribs that are not made: excluded, or at the place of another one.
    pub left_out: Vec<RibKey>,
    pub stretches: Vec<Stretch>,
}

impl Layout {
    /// The rib that a definition means now: the one with its number while
    /// its stretch has the same ends and the same number of intervals, with
    /// another number of them the one at the same share between the same
    /// ends. None: unresolved, there is no such rib any more. It may be one
    /// of [`Layout::left_out`]: resolved, but nothing to do. The key keeps
    /// the half it names, which is not looked at here; the ribs it is about
    /// are those it [`RibKey::covers`].
    pub fn resolve(&self, rib: &RibRef) -> Option<RibKey> {
        let made = self.ribs.iter().map(|r| r.key);
        resolved(
            &self.stretches,
            made.chain(self.left_out.iter().copied()),
            rib,
        )
    }

    /// The place of a rib inside a stretch that is meant by its number: the
    /// stretch is the one it was named in, as far as the definition tells.
    /// That is what it is stored with.
    pub fn numbered(&self, rib: &RibRef) -> Option<Within> {
        numbered(&self.stretches, rib)
    }
}

/// The indices of the panels with the numbers `panels`, from the root
/// outwards; all of them when it is empty.
pub(crate) fn chosen(wing: &Wing, panels: &[u32]) -> Result<Vec<usize>, String> {
    let all = wing.panels();
    if panels.is_empty() {
        return Ok((0..all.len()).collect());
    }
    if panels.iter().any(|n| all.iter().all(|p| p.number != *n)) {
        return Err(
            "the wing structure is for a wing panel that is no longer there: choose its panels \
             again"
                .to_owned(),
        );
    }
    Ok((0..all.len())
        .filter(|i| panels.contains(&all[*i].number))
        .collect())
}

/// Where along z a panel's place is.
pub(crate) fn along_panel(wing: &Wing, panel: usize, at: Along, what: &str) -> Result<f64, String> {
    let p = &wing.panels()[panel];
    along(p.start, p.end, at, what)
}

/// A place between `start` and `end`; `what` is the error of one outside.
fn along(start: f64, end: f64, at: Along, what: &str) -> Result<f64, String> {
    let length = end - start;
    let from = match at {
        Along::Ratio(ratio) => ratio * length,
        Along::Distance(distance) => distance,
    };
    if from.is_finite() && from >= -SAME && from <= length + SAME {
        Ok(start + from.clamp(0.0, length))
    } else {
        Err(what.to_owned())
    }
}

/// The even or fixed intervals of a stretch `length` long: how many, and
/// the length of each but the last.
fn divide(distribution: &Distribution, length: f64) -> Result<(u32, f64), String> {
    let spaced = |spacing: f64| {
        if !(spacing.is_finite() && spacing > 0.0) {
            return Err("the distance between the ribs must be greater than zero".to_owned());
        }
        Ok((length / spacing - REMAINDER).ceil().max(1.0))
    };
    let intervals = match distribution {
        Distribution::Count(count) if *count < 2 => {
            return Err(
                "the number of ribs must be two or more: those at the two ends are among them"
                    .to_owned(),
            );
        }
        Distribution::Count(count) => f64::from(*count - 1),
        Distribution::Spacing(spacing) | Distribution::MaxSpacing(spacing) => spaced(*spacing)?,
        Distribution::Positions(_) => 1.0,
    };
    if intervals > f64::from(MAX_INSIDE + 1) {
        return Err(
            "there are more than 399 ribs between two ends: use fewer ribs or a larger distance \
             between them"
                .to_owned(),
        );
    }
    let step = match distribution {
        Distribution::Spacing(spacing) => *spacing,
        _ => length / intervals,
    };
    Ok((intervals as u32, step))
}

/// A group's ribs before the ones left out are.
struct Group<'a> {
    wing: &'a Wing,
    /// The structure's panels.
    structure: &'a [usize],
    half: Half,
    group: &'a RibGroup,
    ribs: Vec<RibPlace>,
    stretches: Vec<Stretch>,
}

impl Group<'_> {
    fn push(&mut self, origin: RibOrigin, station: f64, within: Option<Within>) {
        let shared = self.half.paired && station <= SAME;
        self.ribs.push(RibPlace {
            key: RibKey {
                group: self.group.number,
                origin,
                second: false,
                mirrored: self.half.mirrored,
            },
            panel: self.wing.panel_at(station),
            station,
            lie: Lie::Centered,
            behind: None,
            within,
            body: 0,
            number: 0,
            shared,
        });
    }

    /// The rib of a boundary, or its pair.
    fn boundary(&mut self, boundary: Boundary, station: f64) {
        self.push(RibOrigin::Boundary(boundary), station, None);
        if !self.group.doubled.contains(&boundary) {
            return;
        }
        let Some(mut first) = self.ribs.pop() else {
            return;
        };
        let gap = self.group.double_gap;
        if first.shared {
            // One on each side of the root's plane, each its half's.
            first.shared = false;
            first.lie = Lie::Outwards(0.5 * gap);
            self.ribs.push(first);
            return;
        }
        let mut second = first;
        second.key.second = true;
        let structure = self.structure;
        let has = |i: usize| structure.contains(&i);
        let wing = self.wing;
        let panel = &wing.panels()[first.panel];
        let (start, end) = (panel.start, panel.end);
        // The root's end lies in the panel it starts, any other boundary in
        // the one it ends.
        let ends = station >= end - SAME;
        let (inside, outside) = if ends {
            (has(first.panel), has(first.panel + 1))
        } else {
            let starts = station <= start + SAME;
            (!starts, true)
        };
        match (inside, outside) {
            (true, true) => {
                first.lie = Lie::Inwards(0.5 * gap);
                second.lie = Lie::Outwards(0.5 * gap);
            }
            (true, false) => {
                first.lie = Lie::Inwards(gap);
                first.behind = Some(second.key);
                second.lie = Lie::Inwards(0.0);
            }
            (false, _) => {
                first.lie = Lie::Outwards(0.0);
                second.lie = Lie::Outwards(gap);
                second.behind = Some(first.key);
            }
        }
        self.ribs.push(first);
        self.ribs.push(second);
    }

    /// The runs of the group's neighboring panels, each its first and its
    /// last one.
    fn runs(panels: &[usize]) -> Vec<(usize, usize)> {
        let mut runs: Vec<(usize, usize)> = Vec::new();
        for i in panels {
            match runs.last_mut() {
                Some(run) if run.1 + 1 == *i => run.1 = *i,
                _ => runs.push((*i, *i)),
            }
        }
        runs
    }

    fn fill(&mut self, panels: &[usize]) -> Result<(), String> {
        let (wing, group) = (self.wing, self.group);
        let all = wing.panels();
        let (Some(first), Some(last)) = (panels.first(), panels.last()) else {
            return Ok(());
        };
        let offset = |value: f64| {
            if value.is_finite() && value >= 0.0 {
                Ok(value)
            } else {
                Err("the offsets of the ribs from the ends must not be negative".to_owned())
            }
        };
        let root = all[*first].start + offset(group.start_offset)?;
        let tip = all[*last].end - offset(group.end_offset)?;
        offset(group.double_gap)
            .map_err(|_| "the gap between two ribs of a pair must not be negative".to_owned())?;
        const NO_ROOM: &str = "the offsets from the ends leave no room for the ribs";
        if tip - root <= SAME {
            return Err(NO_ROOM.to_owned());
        }
        if let Distribution::Positions(positions) = &group.distribution {
            for (number, at) in positions {
                let z = along(
                    root,
                    tip,
                    *at,
                    "a rib's position lies outside the panels of its group",
                )?;
                if !panels
                    .iter()
                    .any(|i| z >= all[*i].start - SAME && z <= all[*i].end + SAME)
                {
                    return Err("a rib's position lies outside the panels of its group".to_owned());
                }
                self.push(RibOrigin::Extra(*number), z, None);
            }
            return Ok(());
        }
        let stretches: Vec<(usize, usize)> = if group.boundary_ribs {
            panels.iter().map(|i| (*i, *i)).collect()
        } else {
            Self::runs(panels)
        };
        for (k, (from, to)) in stretches.iter().enumerate() {
            let start = if k == 0 { root } else { all[*from].start };
            let end = if k + 1 == stretches.len() {
                tip
            } else {
                all[*to].end
            };
            if end - start <= SAME {
                return Err(NO_ROOM.to_owned());
            }
            let (intervals, step) = divide(&group.distribution, end - start)?;
            if k == 0 {
                if group.root_rib {
                    self.boundary(Boundary::Root, start);
                }
            } else if group.boundary_ribs && stretches[k - 1].1 + 1 != *from {
                // Panels between the two have no ribs of this group.
                self.boundary(Boundary::Panel(all[*from - 1].number), start);
            }
            let panel = all[*from].number;
            let stretch = Stretch {
                group: group.number,
                panel,
                intervals,
                between: [
                    from.checked_sub(1)
                        .map_or(Boundary::Root, |i| Boundary::Panel(all[i].number)),
                    Boundary::Panel(all[*to].number),
                ],
                step: step / (end - start),
            };
            for n in 1..intervals {
                self.push(
                    RibOrigin::Inside { panel, n },
                    start + f64::from(n) * step,
                    Some(stretch.within(n)),
                );
            }
            self.stretches.push(stretch);
            if k + 1 == stretches.len() {
                if group.tip_rib {
                    self.boundary(Boundary::Tip, end);
                }
            } else if group.boundary_ribs {
                self.boundary(Boundary::Panel(all[*to].number), end);
            }
        }
        Ok(())
    }
}

/// The ribs of `groups` on the panels with the numbers `panels` (empty: all),
/// on one half.
///
/// Ribs at one place are one rib, the one that comes first: of a group its
/// boundaries', then those inside, then the extra ones; of two groups the
/// earlier one's, when they share a part of the chord.
pub fn layout(
    wing: &Wing,
    panels: &[u32],
    half: Half,
    groups: &[RibGroup],
) -> Result<Layout, Refusal> {
    let structure = chosen(wing, panels)?;
    let all = wing.panels();
    let mut out = Layout::default();
    // Places taken: along z, the part of the chord, and whose.
    let mut taken: Vec<(f64, [f64; 2], RibKey)> = Vec::new();
    for group in groups {
        let refused = |why: String| Refusal::group(why, group.number);
        let own = chosen(wing, &group.panels).map_err(refused)?;
        let own: Vec<usize> = own.into_iter().filter(|i| structure.contains(i)).collect();
        let mut build = Group {
            wing,
            structure: &structure,
            half,
            group,
            ribs: Vec::new(),
            stretches: Vec::new(),
        };
        build.fill(&own).map_err(refused)?;
        if !own.is_empty() {
            for extra in &group.extra {
                let Some(panel) = all.iter().position(|p| p.number == extra.panel) else {
                    let why = "an extra rib is in a wing panel that is no longer there";
                    return Err(refused(why.to_owned()));
                };
                if !own.contains(&panel) {
                    continue;
                }
                let z = along_panel(
                    wing,
                    panel,
                    extra.at,
                    "an extra rib lies outside its wing panel",
                )
                .map_err(refused)?;
                build.push(RibOrigin::Extra(extra.number), z, None);
            }
        }
        let Group {
            ribs, stretches, ..
        } = build;
        // A boundary's comes before those inside, and these before the extra
        // ones, in the order they were made.
        let rank = |r: &RibPlace| match r.key.origin {
            RibOrigin::Boundary(_) => 0,
            RibOrigin::Inside { .. } => 1,
            RibOrigin::Extra(_) => 2,
        };
        let mut ordered = ribs;
        ordered.sort_by_key(rank);
        let chord = [group.shape.chord_start_ratio, group.shape.chord_end_ratio];
        let excluded: Vec<RibKey> = group
            .exclude
            .iter()
            .filter_map(|one| resolved(&stretches, ordered.iter().map(|r| r.key), one))
            .collect();
        out.stretches.extend(stretches);
        let mut kept: Vec<RibPlace> = Vec::new();
        // The names count the same ribs on both halves.
        let mut first = 1;
        for rib in ordered {
            let there = |(z, part, key): &(f64, [f64; 2], RibKey)| {
                (z - rib.station).abs() <= SAME
                    && part[0] < chord[1]
                    && chord[0] < part[1]
                    && !(key.group == rib.key.group && key.origin == rib.key.origin)
            };
            if excluded.iter().any(|k| k.covers(&rib.key)) || taken.iter().any(there) {
                out.left_out.push(rib.key);
                continue;
            }
            taken.push((rib.station, chord, rib.key));
            if rib.shared && half.mirrored {
                // The other half has it, as its first one.
                first = 2;
                out.left_out.push(rib.key);
                continue;
            }
            kept.push(rib);
        }
        for i in 0..kept.len() {
            let alone = kept[i]
                .behind
                .is_some_and(|key| kept.iter().all(|r| r.key != key));
            if alone {
                kept[i].behind = None;
                kept[i].lie = Lie::Centered;
            }
        }
        let twice = |(i, rib): (usize, &RibPlace)| kept[..i].iter().any(|r| r.key == rib.key);
        if kept.iter().enumerate().any(twice) {
            let why = "two extra ribs or positions of a group have the same number";
            return Err(refused(why.to_owned()));
        }
        kept.sort_by(|a, b| {
            a.station
                .total_cmp(&b.station)
                .then(a.key.second.cmp(&b.key.second))
        });
        for (i, rib) in kept.iter_mut().enumerate() {
            rib.number = i + first;
            rib.body = BodyOf::Rib(rib.key).number().map_err(refused)?;
        }
        out.ribs.extend(kept);
    }
    Ok(out)
}

/// The plane and the thickness of one rib with its final shape (the group's
/// with its override's laid over it).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Seat {
    /// The rib's middle plane. Parallel to the root it has the coordinates
    /// of the wing's sections.
    pub plane: Plane,
    /// Its normal, outwards; the faces are half the thickness along it and
    /// against it.
    pub normal: [f64; 3],
    /// The quarter chord's point in it.
    pub at: [f64; 3],
    pub thickness: f64,
    /// [`RibPlace::shared`].
    pub shared: bool,
}

/// From the quarter chord of a panel's inner end to that of its outer one,
/// for each millimeter along z: the line that ribs are square to, straight
/// also where the quarter chord itself bends, so that the ribs of a panel are
/// parallel.
fn quarter_line(wing: &Wing, panel: usize) -> Vec3 {
    let p = &wing.panels()[panel];
    let from = wing.chord_point(p.start, crate::spec::QUARTER);
    let to = wing.chord_point(p.end, crate::spec::QUARTER);
    scale(sub(to, from), 1.0 / (p.end - p.start))
}

/// The place whose quarter chord point is `distance` farther along `normal`
/// than that at `from`; `rate` is how far a millimeter along z goes, about.
/// The line may bend: on an elliptical panel, or where the twist axis is not
/// the quarter chord.
fn away(wing: &Wing, normal: Vec3, from: f64, distance: f64, rate: f64) -> Option<f64> {
    const STEP: f64 = 1e-4;
    const NEAR: f64 = 1e-9;
    let at = |z: f64| dot(normal, wing.chord_point(z, crate::spec::QUARTER));
    let start = at(from);
    let mut z = from + distance / rate;
    for _ in 0..30 {
        let off = at(z) - start - distance;
        if off.abs() <= NEAR {
            return Some(z);
        }
        let slope = (at(z + STEP) - at(z - STEP)) / (2.0 * STEP);
        if slope.is_nan() || slope < LEAST_ACROSS {
            return None;
        }
        z -= off / slope;
    }
    None
}

/// The mean direction of two; the first when there is one.
fn mean(a: Vec3, b: Option<Vec3>) -> Option<Vec3> {
    let a = unit(a)?;
    match b {
        Some(b) => unit(add(a, unit(b)?)),
        None => Some(a),
    }
}

fn normal_of(
    wing: &Wing,
    panels: &[u32],
    place: &RibPlace,
    orientation: Orientation,
    spars: &[SparSpec],
) -> Result<Vec3, Refusal> {
    const ROOT: Vec3 = [0.0, 0.0, 1.0];
    if place.shared {
        // The mean of the two halves, whatever each is alone.
        return Ok(ROOT);
    }
    let all = wing.panels();
    let next = place.panel + 1;
    let boundary = next < all.len() && place.station >= all[place.panel].end - SAME;
    let turned = "a rib at this angle runs along the span: turn it less";
    match orientation {
        Orientation::Root => Ok(ROOT),
        Orientation::Angle(angle) => {
            if !(angle.is_finite() && angle.cos() > LEAST_ACROSS) {
                return Err(turned.to_owned().into());
            }
            Ok([-angle.sin(), 0.0, angle.cos()])
        }
        Orientation::Span => mean(
            quarter_line(wing, place.panel),
            boundary.then(|| quarter_line(wing, next)),
        )
        .ok_or_else(|| turned.to_owned().into()),
        Orientation::Spar(number) => {
            let spar = spars.iter().find(|s| s.number == number).ok_or_else(|| {
                "the spar the ribs are square to is no longer there: choose another one or \
                 another orientation"
                    .to_owned()
            })?;
            let near = spars::direction(wing, panels, spar, place.panel);
            let far = if boundary {
                spars::direction(wing, panels, spar, next).ok()
            } else {
                None
            };
            // At a boundary the spar may be on one side of it only.
            let (first, second) = match (near, far) {
                (Ok(near), far) => (near, far),
                (Err(_), Some(far)) => (far, None),
                (Err(why), None) => return Err(Refusal::spar(why, number)),
            };
            mean(first, second).ok_or_else(|| turned.to_owned().into())
        }
    }
}

/// Where the rib of `place` lies when it has `shape`. `behind` is the final
/// thickness of the rib [`RibPlace::behind`] names (0 without one), `spars`
/// are the structure's, for an orientation square to one of them, and
/// `panels` its panels as in [`layout`].
pub fn seat(
    wing: &Wing,
    panels: &[u32],
    place: &RibPlace,
    shape: &RibShape,
    behind: f64,
    spars: &[SparSpec],
) -> Result<Seat, Refusal> {
    let thickness = shape.thickness;
    if !(thickness.is_finite() && thickness > 0.0) {
        return Err("a rib's thickness must be greater than zero"
            .to_owned()
            .into());
    }
    let normal = normal_of(wing, panels, place, shape.orientation, spars)?;
    let all = wing.panels();
    // So many millimeters of thickness from a place, in a panel.
    let beside = |panel: usize, from: f64, distance: f64| -> Result<f64, String> {
        let line = quarter_line(wing, panel);
        unit(line)
            .filter(|way| dot(normal, *way) >= LEAST_ACROSS)
            .and_then(|_| away(wing, normal, from, distance, dot(normal, line)))
            .ok_or_else(|| "a rib at this angle runs along the span: turn it less".to_owned())
    };
    let half = 0.5 * thickness;
    let outer = if place.station >= all[place.panel].end - SAME {
        (place.panel + 1).min(all.len() - 1)
    } else {
        place.panel
    };
    let z = match place.lie {
        Lie::Outwards(gap) => beside(outer, place.station, gap + behind + half)?,
        Lie::Inwards(gap) => beside(place.panel, place.station, -(gap + behind + half))?,
        Lie::Centered if place.shared => place.station,
        Lie::Centered => {
            // Within the neighboring panels the structure has round it.
            let structure = chosen(wing, panels)?;
            let mut home = place.panel;
            if !structure.contains(&home) {
                home = outer;
            }
            let (mut first, mut last) = (home, home);
            while first > 0 && structure.contains(&(first - 1)) {
                first -= 1;
            }
            while structure.contains(&(last + 1)) {
                last += 1;
            }
            let low = beside(first, all[first].start, half)?;
            let high = beside(last, all[last].end, -half)?;
            if low > high {
                let why = "a rib is thicker than the wing panel it lies in";
                return Err(why.to_owned().into());
            }
            place.station.clamp(low, high)
        }
    };
    let at = wing.chord_point(z, crate::spec::QUARTER);
    let plane = Plane::across(normal, at)
        .ok_or_else(|| "a rib at this angle runs along the span: turn it less".to_owned())?;
    Ok(Seat {
        plane,
        normal,
        at,
        thickness,
        shared: place.shared,
    })
}
