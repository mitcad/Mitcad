// SPDX-License-Identifier: MIT
//! The room between a slot connector's fasteners (mitcad#3655;
//! `reference/build.md`, "Connector fasteners kept clear").
//!
//! After a connector's fasteners are planned in its holes, each head and
//! washer is taken as a cylinder and each nut in a slot as a box, and held
//! [`CLEARANCE`] apart from those in the other holes, from the fasteners
//! other connectors brought and from the connector's own body (rays from a
//! head's axis, [`Kernel::segment_crossings`]; left out where the kernel
//! casts none). The distances are worked out here, without the kernel.
//!
//! A clashing fastener in an elongated hole that runs along its slot moves
//! along the hole, with everything in that hole: the least move that
//! clears, both of two moving when both can. The shank stays in the hole:
//! the play is the hole's length less the shank's width, half of it each
//! way. The move is a `shift` of the connector's hole frame in the
//! fasteners' joints. Where no move clears, they stay on their holes'
//! centres and the clash is reported ([`FastenerClash`]).
//!
//! A placed connector whose fasteners change size is worked out anew the
//! same way ([`clear_placed`], mitcad#6316).

use std::collections::{BTreeMap, BTreeSet};
use std::f64::consts::PI;

use crate::connect::{Hardware, Held, HostSlot, host_slots, over_slot};
use crate::geometry::{
    V3, add, cross, dot, inverse, moved_box, norm, parts, scale, sub, unit, x_axis,
};
use crate::parts::{PartInfo, as_input};
use crate::prelude::*;
use crate::{BuildRole, FrameMeta, MetaValue};
use mitcad_model::features::{FeatureDef, FrameOverride, GeomRef};
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ModelError};

/// The least room between two fasteners, and between a head and the
/// connector's body, mm: touching is a clash.
pub const CLEARANCE: f64 = 0.2;

/// Moves are rounded up to this, mm.
const STEP: f64 = 0.01;

/// How many clashes are cleared one after another before what is left is
/// reported.
const ROUNDS: usize = 32;

/// How far a placed fastener's origin may be from a planned one for the two
/// to be compared, mm: more than any screw's length and head.
const NEAR: f64 = 150.0;

/// A head, a washer or a nut as a convex solid in the BUILD host.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Solid {
    /// A cylinder from `base` along the unit `axis`.
    Round {
        base: V3,
        axis: V3,
        height: f64,
        radius: f64,
    },
    /// A box about its centre, its half sizes along its unit axes.
    Block { centre: V3, axes: [V3; 3], half: V3 },
}

impl Solid {
    /// What a piece of hardware fills beside its shank: a nut in a slot its
    /// box, a head or a washer the cylinder around what lies on the side of
    /// its seat away from what it bears on. `seat_box` is its box in its
    /// own frame's coordinates, `seat` that frame in the host. None when
    /// nothing is there (a countersunk head, level with its seat).
    pub(crate) fn of(held: &Held, seat_box: &BoundingBox, seat: &Transform) -> Option<Self> {
        let [_, x, y, z] = parts(seat);
        let (min, max) = (seat_box.min, seat_box.max);
        if held.in_slot {
            let middle: V3 = std::array::from_fn(|i| (min[i] + max[i]) / 2.0);
            return Some(Self::Block {
                centre: seat.apply_point(middle),
                axes: [x, y, z],
                half: std::array::from_fn(|i| (max[i] - min[i]) / 2.0),
            });
        }
        let (low, high) = if held.along {
            (min[2], max[2].min(0.0))
        } else {
            (min[2].max(0.0), max[2])
        };
        (high - low > 1e-6).then(|| Self::Round {
            base: seat.apply_point([0.0, 0.0, low]),
            axis: z,
            height: high - low,
            radius: across(seat_box),
        })
    }

    pub(crate) fn moved(self, by: V3) -> Self {
        match self {
            Self::Round {
                base,
                axis,
                height,
                radius,
            } => Self::Round {
                base: add(base, by),
                axis,
                height,
                radius,
            },
            Self::Block { centre, axes, half } => Self::Block {
                centre: add(centre, by),
                axes,
                half,
            },
        }
    }

    fn centre(&self) -> V3 {
        match self {
            Self::Round {
                base, axis, height, ..
            } => add(*base, scale(*axis, height / 2.0)),
            Self::Block { centre, .. } => *centre,
        }
    }

    /// Its unit directions: a cylinder's axis, a box's three.
    fn directions(&self) -> Vec<V3> {
        match self {
            Self::Round { axis, .. } => vec![*axis],
            Self::Block { axes, .. } => axes.to_vec(),
        }
    }

    /// The least of its points along the unit `n`.
    fn lowest(&self, n: V3) -> f64 {
        match self {
            Self::Round {
                base,
                axis,
                height,
                radius,
            } => {
                let c = dot(*axis, n);
                dot(*base, n) + (height * c).min(0.0) - radius * (1.0 - c * c).max(0.0).sqrt()
            }
            Self::Block { centre, axes, half } => {
                dot(*centre, n) - (0..3).map(|i| half[i] * dot(axes[i], n).abs()).sum::<f64>()
            }
        }
    }

    fn highest(&self, n: V3) -> f64 {
        -self.lowest(scale(n, -1.0))
    }

    /// Its point nearest to `p`.
    fn nearest(&self, p: V3) -> V3 {
        match self {
            Self::Round {
                base,
                axis,
                height,
                radius,
            } => {
                let d = sub(p, *base);
                let up = dot(d, *axis);
                let out = sub(d, scale(*axis, up));
                let far = norm(out);
                let out = if far > *radius {
                    scale(out, radius / far)
                } else {
                    out
                };
                add(*base, add(scale(*axis, up.clamp(0.0, *height)), out))
            }
            Self::Block { centre, axes, half } => {
                let d = sub(p, *centre);
                (0..3).fold(*centre, |q, i| {
                    add(q, scale(axes[i], dot(d, axes[i]).clamp(-half[i], half[i])))
                })
            }
        }
    }

    fn bounds(&self) -> BoundingBox {
        let axis = |i: usize| -> V3 { std::array::from_fn(|k| if k == i { 1.0 } else { 0.0 }) };
        BoundingBox {
            min: std::array::from_fn(|i| self.lowest(axis(i))),
            max: std::array::from_fn(|i| self.highest(axis(i))),
        }
    }
}

/// How far a box reaches from its z axis, along its x and y.
fn across(seat_box: &BoundingBox) -> f64 {
    let (min, max) = (seat_box.min, seat_box.max);
    [min[0], max[0], min[1], max[1]]
        .into_iter()
        .fold(0.0, |r: f64, v| r.max(v.abs()))
}

/// The room between two solids: their distance, or less than nothing where
/// they overlap: how far one must move to be free of the other, along the
/// best of their own directions.
///
/// Every value is what a plane between them leaves, so the room is never
/// overstated: the best of the solids' directions, then, for solids apart,
/// the plane across the line of nearest points, found by stepping from one
/// to the other and back.
pub(crate) fn room(a: &Solid, b: &Solid) -> f64 {
    let between = |n: V3| (a.lowest(n) - b.highest(n)).max(b.lowest(n) - a.highest(n));
    let (da, db) = (a.directions(), b.directions());
    let line = sub(a.centre(), b.centre());
    let mut tried: Vec<V3> = Vec::new();
    for d in da.iter().chain(&db) {
        tried.push(*d);
        tried.extend(unit(sub(line, scale(*d, dot(line, *d)))));
    }
    for p in &da {
        for q in &db {
            let square = cross(*p, *q);
            if norm(square) > 1e-6 {
                tried.extend(unit(square));
            }
        }
    }
    tried.extend(unit(line));
    let mut best = tried
        .into_iter()
        .map(between)
        .fold(f64::NEG_INFINITY, f64::max);
    let mut p = a.nearest(b.centre());
    for _ in 0..500 {
        let q = b.nearest(p);
        p = a.nearest(q);
        let apart = norm(sub(p, q));
        if apart < 1e-9 {
            break;
        }
        best = best.max(between(scale(sub(p, q), 1.0 / apart)));
        if apart - best < 1e-9 {
            break;
        }
    }
    best
}

/// A piece of hardware to keep clear: the hole it is in (of the holes it
/// is planned or read with), what it is, its solid on the hole's centre and
/// its component once it is placed.
#[derive(Debug, Clone)]
pub(crate) struct Item {
    pub(crate) hole: usize,
    pub(crate) kind: Hardware,
    pub(crate) solid: Solid,
    pub(crate) component: Option<ComponentUid>,
}

/// A hole of the connector with hardware in it: its frame's name, the unit
/// direction along it in the host, how far its fasteners may move there
/// and how far they have.
#[derive(Debug, Clone)]
pub(crate) struct Hole {
    pub(crate) frame: String,
    pub(crate) along: V3,
    pub(crate) play: [f64; 2],
    pub(crate) offset: f64,
}

/// What a connector's planned fasteners keep clear of beside the design's
/// placed ones: those planned with it (`build_connect`'s `slot` `each`), and
/// not those that go when it is made (`build_edit`, `build_upgrade`).
#[derive(Debug, Clone, Default)]
pub struct Aside {
    pub(crate) gone: BTreeSet<ComponentUid>,
    pub(crate) beside: Vec<Item>,
}

/// The connector's bodies and their placement in the host.
pub(crate) struct Body<'a, S> {
    pub(crate) shapes: Vec<&'a S>,
    pub(crate) placement: Transform,
}

/// What a connector's fastener has too little room to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum ClashWith {
    /// Two screw heads of the connector.
    Heads,
    /// Two of the connector's fasteners, not both screws' heads.
    Fasteners,
    /// A fastener and the connector itself.
    Connector,
    /// A fastener and one that another part brought.
    Others,
}

impl ClashWith {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Heads => "heads",
            Self::Fasteners => "fasteners",
            Self::Connector => "connector",
            Self::Others => "others",
        }
    }
}

/// Fasteners of a connector with less than [`CLEARANCE`] between them that
/// no move along their holes clears.
#[derive(Debug, Clone)]
pub struct FastenerClash {
    pub with: ClashWith,
    /// The placed fasteners of it: both of a placed connector, the other
    /// part's of a planned one.
    pub fasteners: Vec<ComponentUid>,
    /// The connector's hole (or face) frames its own ones are on.
    pub frames: Vec<String>,
    /// How far they reach into each other, mm; 0 when they only touch.
    pub overlap: f64,
    /// The planned ones' boxes in the BUILD host, which have no component
    /// yet.
    pub boxes: Vec<BoundingBox>,
}

impl FastenerClash {
    /// The warning, in words.
    pub fn message(&self) -> String {
        match self.with {
            ClashWith::Heads => {
                "The screw heads of the connector touch each other: use screws with smaller heads"
            }
            ClashWith::Fasteners => {
                "The fasteners of the connector touch each other: use smaller fasteners"
            }
            ClashWith::Connector => {
                "A fastener touches the side of the connector: use one with a smaller head"
            }
            ClashWith::Others => {
                "The fasteners of the connector touch other fasteners beside them: use smaller fasteners"
            }
        }
        .to_owned()
    }

    /// Whether `other` is the same pair, seen from the other connector.
    fn same_pair(&self, other: &Self) -> bool {
        let of = |c: &Self| c.fasteners.iter().copied().collect::<BTreeSet<_>>();
        self.fasteners.len() == 2 && of(self) == of(other)
    }
}

/// How far a hole's fasteners may move along it each way (mitcad#3655):
/// half of its length less the shank's width, `shank` as measured, else
/// the hole's own width, which every shank through it is within. None for a
/// round hole, or one that does not run along the slot (`turn`: its nut
/// lies across it), and no further than the hole `frame` stays over a slot.
pub(crate) fn play_of(
    meta: Option<&FrameMeta>,
    shank: Option<f64>,
    turn: f64,
    frame: &Transform,
    slots: &[HostSlot],
) -> [f64; 2] {
    let size = |v: &Option<MetaValue>| v.as_ref().and_then(MetaValue::millimetres);
    let Some(meta) = meta.filter(|_| turn.abs() < 1e-9) else {
        return [0.0; 2];
    };
    let (Some(length), Some(width)) = (size(&meta.length), size(&meta.diameter)) else {
        return [0.0; 2];
    };
    let half = (length - shank.unwrap_or(width)) / 2.0;
    if half <= 1e-9 {
        return [0.0; 2];
    }
    let over =
        |at: f64| over_slot(&frame.after(&Transform::translation([at, 0.0, 0.0])), slots).is_some();
    if !over(0.0) {
        return [0.0; 2];
    }
    [-half, half].map(|end| {
        if over(end) {
            return end;
        }
        // The slot ends before the hole does.
        let (mut on, mut off) = (0.0, end);
        for _ in 0..40 {
            let middle = (on + off) / 2.0;
            if over(middle) {
                on = middle;
            } else {
                off = middle;
            }
        }
        on
    })
}

/// How wide a screw's shank is, measured (mitcad#3655): rays across it at
/// three depths, from outside its box to its axis. `own` is the frame it is
/// held by in its design, `seat_box` its box there. None where the kernel
/// casts no rays or it has no shank.
pub(crate) fn shank_width<K: Kernel>(
    doc: &Document<K>,
    bodies: &[K::Shape],
    own: &Transform,
    seat_box: &BoundingBox,
    along: bool,
) -> Option<f64> {
    let tip = if along {
        seat_box.max[2]
    } else {
        seat_box.min[2]
    };
    if tip.abs() <= 1e-6 || (tip > 0.0) != along {
        return None;
    }
    let reach = across(seat_box) + 1.0;
    let mut widest: Option<f64> = None;
    for depth in [0.25, 0.5, 0.75] {
        let axis = own.apply_point([0.0, 0.0, tip * depth]);
        for k in 0..8 {
            let turn = f64::from(k) * PI / 4.0;
            let from = own.apply_point([reach * turn.cos(), reach * turn.sin(), tip * depth]);
            for body in bodies {
                let hits = doc.kernel().segment_crossings(body, from, axis).ok()?;
                if let Some((t, true)) = hits.first() {
                    let radius = reach * (1.0 - t);
                    widest = Some(widest.map_or(radius, |w| w.max(radius)));
                }
            }
        }
    }
    widest.map(|r| 2.0 * r)
}

/// What an item clashes with: another item, one of the others, the body.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Against {
    Item(usize),
    Other(usize),
    Body,
}

/// Two solids with too little room, and for the body the way to it.
#[derive(Debug, Clone, Copy)]
struct Found {
    item: usize,
    against: Against,
    room: f64,
    towards: V3,
}

/// The room of heads to the body by item and offset, so that each is
/// measured once.
type BodyRooms = BTreeMap<(usize, u64), Option<(f64, V3)>>;

/// A connector's hardware with all it keeps clear of.
struct Scene<'a, K: Kernel> {
    doc: &'a Document<K>,
    items: &'a [Item],
    others: &'a [Item],
    body: &'a Body<'a, K::Shape>,
    rooms: BodyRooms,
}

impl<K: Kernel> Scene<'_, K> {
    fn solid(&self, holes: &[Hole], item: usize) -> Solid {
        let item = &self.items[item];
        let hole = &holes[item.hole];
        item.solid.moved(scale(hole.along, hole.offset))
    }

    /// The least room from a head or a washer to the connector's body and
    /// the way to it, when less than [`CLEARANCE`]: rays from its axis in
    /// eight directions (along the hole, across it and between), near its
    /// seat and near its top. None with room, for a nut (it lies beyond
    /// the connector's face), or where the kernel casts no rays.
    fn body_room(&mut self, holes: &[Hole], item: usize) -> Option<(f64, V3)> {
        let hole = &holes[self.items[item].hole];
        let key = (item, hole.offset.to_bits());
        if let Some(known) = self.rooms.get(&key) {
            return *known;
        }
        let Solid::Round {
            base,
            axis,
            height,
            radius,
        } = self.solid(holes, item)
        else {
            return None;
        };
        let to_part = inverse(&self.body.placement);
        let side = cross(axis, hole.along);
        let reach = radius + CLEARANCE;
        let mut least: Option<(f64, V3)> = None;
        for level in [0.1, 0.9] {
            let from = add(base, scale(axis, height * level));
            for k in 0..8 {
                let turn = f64::from(k) * PI / 4.0;
                let way = add(scale(hole.along, turn.cos()), scale(side, turn.sin()));
                let to = add(from, scale(way, reach));
                for shape in &self.body.shapes {
                    let Ok(hits) = self.doc.kernel().segment_crossings(
                        shape,
                        to_part.apply_point(from),
                        to_part.apply_point(to),
                    ) else {
                        continue;
                    };
                    let room = match hits.first() {
                        Some((t, true)) => t * reach - radius,
                        // From inside the material.
                        Some((_, false)) => -radius,
                        None => continue,
                    };
                    if room < CLEARANCE - 1e-9 && least.is_none_or(|(l, _)| room < l) {
                        least = Some((room, way));
                    }
                }
            }
        }
        self.rooms.insert(key, least);
        least
    }

    /// All that has too little room at the holes' offsets.
    fn clashes(&mut self, holes: &[Hole]) -> Vec<Found> {
        let mut found = Vec::new();
        for i in 0..self.items.len() {
            let solid = self.solid(holes, i);
            let mut against = |other: &Solid, against: Against| {
                if !solid.bounds().overlaps(&other.bounds(), CLEARANCE) {
                    return;
                }
                let room = room(&solid, other);
                if room < CLEARANCE - 1e-9 {
                    found.push(Found {
                        item: i,
                        against,
                        room,
                        towards: [0.0; 3],
                    });
                }
            };
            for j in i + 1..self.items.len() {
                // What is in one hole goes together: a screw on its washer.
                if self.items[j].hole != self.items[i].hole {
                    against(&self.solid(holes, j), Against::Item(j));
                }
            }
            for (j, other) in self.others.iter().enumerate() {
                against(&other.solid, Against::Other(j));
            }
            if let Some((room, towards)) = self.body_room(holes, i) {
                found.push(Found {
                    item: i,
                    against: Against::Body,
                    room,
                    towards,
                });
            }
        }
        found
    }

    /// The offsets of a clash's holes, the item's own and the other one's,
    /// after the least move that clears it; None when none does.
    ///
    /// Each hole moves one way, the other or not at all, together until one
    /// of them is at its end and then the longer one alone. Along such a
    /// straight move the room between two convex solids is too small over
    /// one stretch only, so that a move that ends clear has one point where
    /// it becomes so.
    fn part(&self, holes: &[Hole], found: &Found) -> Option<(f64, Option<f64>)> {
        let own = &holes[self.items[found.item].hole];
        let start = self.solid(holes, found.item);
        let (other_hole, other) = match found.against {
            Against::Item(j) => (Some(&holes[self.items[j].hole]), self.solid(holes, j)),
            Against::Other(j) => (None, self.others[j].solid),
            Against::Body => return None,
        };
        let left = |hole: &Hole, way: f64| {
            if way > 0.0 {
                hole.play[1] - hole.offset
            } else if way < 0.0 {
                hole.offset - hole.play[0]
            } else {
                0.0
            }
        };
        let mut best: Option<(f64, f64, f64)> = None;
        for (a, b) in [
            (1.0, 1.0),
            (1.0, -1.0),
            (-1.0, 1.0),
            (-1.0, -1.0),
            (1.0, 0.0),
            (-1.0, 0.0),
            (0.0, 1.0),
            (0.0, -1.0),
        ] {
            if other_hole.is_none() && b != 0.0 {
                continue;
            }
            let ends = [left(own, a), other_hole.map_or(0.0, |h| left(h, b))];
            if (a != 0.0 && ends[0] <= 1e-9) || (b != 0.0 && ends[1] <= 1e-9) {
                continue;
            }
            let moves = |t: f64| (a * t.min(ends[0]), b * t.min(ends[1]));
            let clear = |t: f64| {
                let (by_a, by_b) = moves(t);
                let p = start.moved(scale(own.along, by_a));
                let q = other_hole.map_or(other, |h| other.moved(scale(h.along, by_b)));
                room(&p, &q) >= CLEARANCE
            };
            let longest = ends[0].max(ends[1]);
            let first = if a != 0.0 && b != 0.0 {
                ends[0].min(ends[1])
            } else {
                longest
            };
            let (mut short, mut far) = if clear(first) {
                (0.0, first)
            } else if longest > first && clear(longest) {
                (first, longest)
            } else {
                continue;
            };
            for _ in 0..50 {
                let middle = (short + far) / 2.0;
                if clear(middle) {
                    far = middle;
                } else {
                    short = middle;
                }
            }
            let even = ((far / STEP - 1e-6).ceil() * STEP).min(longest);
            let t = if clear(even) { even } else { far };
            if best.is_none_or(|(least, _, _)| t < least - 1e-9) {
                let (by_a, by_b) = moves(t);
                best = Some((t, by_a, by_b));
            }
        }
        let (_, by_a, by_b) = best?;
        Some((own.offset + by_a, other_hole.map(|h| h.offset + by_b)))
    }

    /// The offset of a head's hole after it has moved off the body's wall
    /// it is too near to; None when the wall is beside the hole's
    /// direction, or its play or the wall behind it leaves no better place.
    fn off_body(&mut self, holes: &[Hole], found: &Found) -> Option<f64> {
        let index = self.items[found.item].hole;
        let hole = &holes[index];
        let along = dot(found.towards, hole.along);
        if along.abs() < 0.2 {
            return None;
        }
        let step = ((CLEARANCE - found.room) / along.abs() / STEP - 1e-6).ceil() * STEP;
        let offset = (hole.offset - step * along.signum()).clamp(hole.play[0], hole.play[1]);
        let mut after = holes.to_vec();
        after[index].offset = offset;
        let better = self
            .body_room(&after, found.item)
            .is_none_or(|(room, _)| room > found.room + 1e-9);
        ((offset - hole.offset).abs() > 1e-9 && better).then_some(offset)
    }

    /// Moves the holes' offsets until nothing clashes; the fasteners of a
    /// clash that stays go back to their holes' centres, and what clashes
    /// then is returned.
    fn clear(&mut self, holes: &mut [Hole]) -> Vec<Found> {
        let mut stuck: BTreeSet<(usize, Against)> = BTreeSet::new();
        for _ in 0..ROUNDS {
            let worst = self
                .clashes(holes)
                .into_iter()
                .filter(|f| !stuck.contains(&(f.item, f.against)))
                .min_by(|a, b| a.room.total_cmp(&b.room));
            let Some(worst) = worst else {
                break;
            };
            let own = self.items[worst.item].hole;
            match worst.against {
                Against::Body => match self.off_body(holes, &worst) {
                    Some(offset) => holes[own].offset = offset,
                    None => {
                        stuck.insert((worst.item, worst.against));
                    }
                },
                _ => match self.part(holes, &worst) {
                    Some((offset, other)) => {
                        holes[own].offset = offset;
                        if let (Some(offset), Against::Item(j)) = (other, worst.against) {
                            holes[self.items[j].hole].offset = offset;
                        }
                    }
                    None => {
                        stuck.insert((worst.item, worst.against));
                    }
                },
            }
        }
        loop {
            let left = self.clashes(holes);
            let mut back = false;
            for f in &left {
                let mut touched = vec![self.items[f.item].hole];
                if let Against::Item(j) = f.against {
                    touched.push(self.items[j].hole);
                }
                for hole in touched {
                    if holes[hole].offset != 0.0 {
                        holes[hole].offset = 0.0;
                        back = true;
                    }
                }
            }
            if !back {
                return left;
            }
        }
    }

    fn report(&self, holes: &[Hole], found: &[Found]) -> Vec<FastenerClash> {
        found
            .iter()
            .map(|f| {
                let own = &self.items[f.item];
                let mut items = vec![(own, Some(f.item))];
                let with = match f.against {
                    Against::Item(j) => {
                        let other = &self.items[j];
                        items.push((other, Some(j)));
                        if own.kind == Hardware::Screw && other.kind == Hardware::Screw {
                            ClashWith::Heads
                        } else {
                            ClashWith::Fasteners
                        }
                    }
                    Against::Other(j) => {
                        items.push((&self.others[j], None));
                        ClashWith::Others
                    }
                    Against::Body => ClashWith::Connector,
                };
                FastenerClash {
                    with,
                    fasteners: items.iter().filter_map(|(i, _)| i.component).collect(),
                    frames: items
                        .iter()
                        .filter(|(_, mine)| mine.is_some())
                        .map(|(i, _)| holes[i.hole].frame.clone())
                        .collect(),
                    // To a nanometre.
                    overlap: ((-f.room).max(0.0) * 1e6).round() / 1e6,
                    boxes: items
                        .iter()
                        .filter(|(i, _)| i.component.is_none())
                        .map(|(i, mine)| match mine {
                            Some(k) => self.solid(holes, *k).bounds(),
                            None => i.solid.bounds(),
                        })
                        .collect(),
                }
            })
            .collect()
    }
}

/// Keeps a planned connector's fasteners clear (mitcad#3655): moves the
/// `holes`' offsets, `items` in them, away from each other, from the
/// design's other fasteners (and those `aside`) and from the connector's
/// body, and returns what no move clears.
pub(crate) fn clear<K: Kernel>(
    doc: &Document<K>,
    holes: &mut [Hole],
    items: &[Item],
    aside: &Aside,
    body: &Body<'_, K::Shape>,
) -> Vec<FastenerClash> {
    if items.is_empty() {
        return Vec::new();
    }
    let mut others = placed_near(doc, items, |c, _| aside.gone.contains(&c));
    others.extend(aside.beside.iter().cloned());
    let mut scene = Scene {
        doc,
        items,
        others: &others,
        body,
        rooms: BodyRooms::new(),
    };
    let left = scene.clear(holes);
    scene.report(holes, &left)
}

/// The override that puts a fastener `offset` along the connector's hole
/// frame, in its joint's side `b`; none on the hole's centre.
pub(crate) fn along_hole(offset: f64) -> Option<FrameOverride> {
    (offset != 0.0).then(|| FrameOverride {
        shift: Some([offset, 0.0, 0.0]),
        ..FrameOverride::default()
    })
}

/// How far along its hole such an override puts a fastener; None for any
/// other override, which somebody else gave the joint.
fn offset_in_hole(given: Option<&FrameOverride>) -> Option<f64> {
    let Some(given) = given else {
        return Some(0.0);
    };
    let [along, across, out] = given.shift.unwrap_or_default();
    let shift_alone = given.origin.is_none()
        && given.z_axis.is_none()
        && given.x_axis.is_none()
        && given.relative.is_none();
    (shift_alone && across.abs() < 1e-9 && out.abs() < 1e-9).then_some(along)
}

/// A fastener of the design, read: the connector's frame it is on, its
/// joint and how far along the hole that puts it ([`offset_in_hole`]), how
/// it is held, its own frame in its coordinates and its box in that frame's.
struct PlacedPart {
    frame: String,
    joint: FeatureUid,
    offset: Option<f64>,
    held: Held,
    own: Transform,
    seat_box: BoundingBox,
}

impl PlacedPart {
    /// What it fills, its component placed by `place`.
    fn item(&self, component: ComponentUid, place: &Transform) -> Option<Item> {
        Some(Item {
            hole: 0,
            kind: self.held.kind,
            solid: Solid::of(&self.held, &self.seat_box, &place.after(&self.own))?,
            component: Some(component),
        })
    }
}

/// Reads a placed fastener. A screw and a washer are both read as a screw.
fn placed_part<K: Kernel>(doc: &Document<K>, info: &PartInfo) -> Option<PlacedPart> {
    let joint = info.record.joint?;
    let FeatureDef::Joint(def) = &doc.feature(joint)?.def else {
        return None;
    };
    let (own, name) = match &def.a.geometry {
        GeomRef::Mount { name, .. } => (*info.mounts.get(name)?, Some(name)),
        _ => (Transform::IDENTITY, None),
    };
    let kind = |k: &str| {
        name.and_then(|n| info.meta.frame(n))
            .is_some_and(|f| f.kind == k)
    };
    let in_slot = kind("slot");
    let bounds = doc.part_bounds(info.component)?;
    Some(PlacedPart {
        frame: match &def.b.geometry {
            GeomRef::Mount { name, .. } => name.clone(),
            _ => String::new(),
        },
        joint,
        offset: offset_in_hole(def.b.frame_override.as_ref()),
        held: Held {
            kind: if in_slot {
                Hardware::Nut
            } else {
                Hardware::Screw
            },
            in_slot,
            along: name.is_some() && !kind("bore"),
            bounds: Some(bounds),
        },
        own,
        seat_box: moved_box(&bounds, &inverse(&own)),
    })
}

/// The design's fasteners near `items` that a connector or another part
/// brought, but those `leave` names (by component and what brought it).
fn placed_near<K: Kernel>(
    doc: &Document<K>,
    items: &[Item],
    leave: impl Fn(ComponentUid, ComponentUid) -> bool,
) -> Vec<Item> {
    let mut out = Vec::new();
    for c in &doc.assembly().components {
        let Some(by) = c
            .build
            .as_ref()
            .filter(|r| r.role == BuildRole::Fastener)
            .and_then(|r| r.added_by)
        else {
            continue;
        };
        if leave(c.uid, by) {
            continue;
        }
        let Some(path) = doc.placed_in_host(c.uid) else {
            continue;
        };
        let place = doc.path_transform(&path);
        if !items
            .iter()
            .any(|i| norm(sub(i.solid.centre(), place.translation)) <= NEAR)
        {
            continue;
        }
        if let Some(item) = doc
            .part_info(c.uid)
            .and_then(|info| placed_part(doc, &info)?.item(c.uid, &place))
        {
            out.push(item);
        }
    }
    out
}

/// A placed slot connector with its fasteners as they stand (mitcad#3655):
/// its holes, each at offset 0 and without play, and what fills them.
struct PlacedConnector {
    info: PartInfo,
    placement: Transform,
    holes: Vec<Hole>,
    items: Vec<Item>,
    fasteners: Vec<InHole>,
}

/// A fastener in a hole of its placed connector: the hole and, where it
/// fills something, its item (indexes), its component and how it is held.
struct InHole {
    hole: usize,
    item: Option<usize>,
    component: ComponentUid,
    part: PlacedPart,
}

/// Reads a placed slot connector; None for any other component.
fn placed_connector<K: Kernel>(
    doc: &Document<K>,
    connector: ComponentUid,
) -> Option<PlacedConnector> {
    let info = doc
        .part_info(connector)
        .filter(|i| i.record.role == BuildRole::Connector && i.record.connection.is_none())?;
    let meta = info
        .meta
        .connector
        .as_ref()
        .filter(|m| !m.is_outer() && info.meta.wood.is_none())?;
    let placement = doc.path_transform(&doc.placed_in_host(connector)?);
    let mut holes: Vec<Hole> = Vec::new();
    let mut items: Vec<Item> = Vec::new();
    let mut fasteners: Vec<InHole> = Vec::new();
    for c in &doc.assembly().components {
        if !c
            .build
            .as_ref()
            .is_some_and(|r| r.role == BuildRole::Fastener && r.added_by == Some(connector))
        {
            continue;
        }
        let (Some(fastener), Some(path)) = (doc.part_info(c.uid), doc.placed_in_host(c.uid)) else {
            continue;
        };
        let Some(mut part) = placed_part(doc, &fastener) else {
            continue;
        };
        let Some(at) = info.mounts.get(&part.frame) else {
            continue;
        };
        // The entry of its frame says which of the loose ones is the
        // washer.
        let washer = meta
            .fasteners
            .iter()
            .filter(|f| f.frame == part.frame || f.frames.contains(&part.frame))
            .filter_map(|f| f.washer.as_ref())
            .any(|w| {
                fastener
                    .source
                    .as_ref()
                    .is_some_and(|s| s.library.component == w.component)
            });
        if washer && part.held.kind == Hardware::Screw {
            part.held.kind = Hardware::Washer;
        }
        let hole = holes
            .iter()
            .position(|h| h.frame == part.frame)
            .unwrap_or_else(|| {
                holes.push(Hole {
                    frame: part.frame.clone(),
                    along: placement.apply_vector(x_axis(at)),
                    play: [0.0; 2],
                    offset: 0.0,
                });
                holes.len() - 1
            });
        let item = part.item(c.uid, &doc.path_transform(&path)).map(|item| {
            items.push(Item { hole, ..item });
            items.len() - 1
        });
        fasteners.push(InHole {
            hole,
            item,
            component: c.uid,
            part,
        });
    }
    Some(PlacedConnector {
        info,
        placement,
        holes,
        items,
        fasteners,
    })
}

impl PlacedConnector {
    /// The connector's bodies where it is.
    fn body<'a, K: Kernel>(&self, doc: &'a Document<K>) -> Body<'a, K::Shape> {
        Body {
            shapes: doc
                .component_bodies(self.info.component)
                .into_iter()
                .filter_map(|b| doc.body_shape(b))
                .collect(),
            placement: self.placement,
        }
    }

    /// Puts the fasteners of its elongated holes back on the holes'
    /// centres, with the play they have there now, as they are planned
    /// (mitcad#6316); returns those holes. A hole somebody moved a
    /// fastener of otherwise keeps them as they stand, as a round one does.
    fn centre<K: Kernel>(&mut self, doc: &Document<K>) -> BTreeSet<usize> {
        let elongated: BTreeSet<usize> = (0..self.holes.len())
            .filter(|h| {
                self.info
                    .meta
                    .frame(&self.holes[*h].frame)
                    .is_some_and(|f| f.length.is_some())
                    && self
                        .fasteners
                        .iter()
                        .filter(|f| f.hole == *h)
                        .all(|f| f.part.offset.is_some())
            })
            .collect();
        if elongated.is_empty() {
            return elongated;
        }
        let slots = host_slots(doc);
        for index in &elongated {
            let mut shank: Option<f64> = None;
            for fastener in self.fasteners.iter().filter(|f| f.hole == *index) {
                if let (Some(item), Some(offset)) = (fastener.item, fastener.part.offset) {
                    let item = &mut self.items[item];
                    item.solid = item.solid.moved(scale(self.holes[*index].along, -offset));
                }
                if fastener.part.held.kind == Hardware::Screw {
                    let bodies: Vec<K::Shape> = doc
                        .component_bodies(fastener.component)
                        .into_iter()
                        .filter_map(|b| doc.body_shape(b).cloned())
                        .collect();
                    let width = shank_width(
                        doc,
                        &bodies,
                        &fastener.part.own,
                        &fastener.part.seat_box,
                        fastener.part.held.along,
                    );
                    shank = match (shank, width) {
                        (Some(a), Some(b)) => Some(a.max(b)),
                        (a, b) => a.or(b),
                    };
                }
            }
            let hole = &mut self.holes[*index];
            let frame = self.placement.after(&self.info.mounts[&hole.frame]);
            let turn = over_slot(&frame, &slots).unwrap_or(0.0);
            hole.play = play_of(
                self.info.meta.frame(&hole.frame),
                shank,
                turn,
                &frame,
                &slots,
            );
        }
        elongated
    }
}

/// Works the places of `fasteners`' connectors' fasteners out anew after
/// they changed (mitcad#6316: another fastener, another size), as when they
/// are placed: along their elongated holes from the holes' centres, a
/// connector's after another's. The moves join the undo steps after `depth`
/// into one, named as the last of them. Nothing without such a step. When
/// the document refuses the moves, the steps stay for the command to take
/// back: it runs from its first step on under
/// [`Document::taken_back_if_failed`] (mitcad#6784).
pub(crate) fn clear_placed<K: Kernel>(
    doc: &mut Document<K>,
    fasteners: &[ComponentUid],
    depth: usize,
) -> Result<(), ModelError> {
    if doc.undo_depth() <= depth {
        return Ok(());
    }
    let mut done: BTreeSet<ComponentUid> = BTreeSet::new();
    // Those of the connectors before, where they go.
    let mut beside: Vec<Item> = Vec::new();
    let mut moves: Vec<(FeatureUid, f64)> = Vec::new();
    for connector in doc.connectors_of(fasteners) {
        let Some(mut placed) = placed_connector(doc, connector) else {
            continue;
        };
        let elongated = placed.centre(doc);
        if elongated.is_empty() || placed.items.is_empty() {
            continue;
        }
        let mut others = placed_near(doc, &placed.items, |_, by| {
            by == connector || done.contains(&by)
        });
        others.extend(beside.iter().cloned());
        let body = placed.body(doc);
        let mut scene = Scene {
            doc: &*doc,
            items: &placed.items,
            others: &others,
            body: &body,
            rooms: BodyRooms::new(),
        };
        // What no move clears is on its hole's centre then; the answer
        // reads it there (`ClearanceBuild::clashes_of`).
        scene.clear(&mut placed.holes);
        for fastener in &placed.fasteners {
            let to = placed.holes[fastener.hole].offset;
            if elongated.contains(&fastener.hole)
                && fastener
                    .part
                    .offset
                    .is_some_and(|from| (from - to).abs() > 1e-9)
            {
                moves.push((fastener.part.joint, to));
            }
        }
        for item in &placed.items {
            let hole = &placed.holes[item.hole];
            let mut item = item.clone();
            item.solid = item.solid.moved(scale(hole.along, hole.offset));
            beside.push(item);
        }
        done.insert(connector);
    }
    if moves.is_empty() {
        return Ok(());
    }
    let label = doc.undo_label().unwrap_or("Edit").to_owned();
    doc.apply(|state| {
        for (joint, offset) in &moves {
            let entry = state
                .entry(*joint)
                .ok_or(ModelError::NoSuchFeature(*joint))?
                .clone();
            if let FeatureDef::Joint(mut def) = as_input(&entry.def, &state.parameters) {
                def.b.frame_override = along_hole(*offset);
                state.edit_feature(*joint, &FeatureDef::Joint(def))?;
            }
        }
        Ok((label.clone(), ()))
    })?;
    doc.merge_undo(depth, &label);
    Ok(())
}

/// The clashes of placed connectors' fasteners, as an extension trait
/// (mitcad#777).
pub trait ClearanceBuild<K: Kernel> {
    /// Which fasteners of a placed slot connector have less than
    /// [`CLEARANCE`] to each other, to the connector's body or to other
    /// parts' fasteners (mitcad#3655), as they stand; none for any other
    /// component.
    fn fastener_clashes(&self, connector: ComponentUid) -> Vec<FastenerClash>;

    /// Those of several connectors, a pair of two of them once.
    fn clashes_of(&self, connectors: &[ComponentUid]) -> Vec<FastenerClash> {
        let mut out: Vec<FastenerClash> = Vec::new();
        for connector in connectors {
            for clash in self.fastener_clashes(*connector) {
                if !out.iter().any(|known| known.same_pair(&clash)) {
                    out.push(clash);
                }
            }
        }
        out
    }

    /// The connectors among `components` and those that brought the
    /// fasteners among them, each once (mitcad#6316).
    fn connectors_of(&self, components: &[ComponentUid]) -> Vec<ComponentUid>;
}

impl<K: Kernel> ClearanceBuild<K> for Document<K> {
    fn fastener_clashes(&self, connector: ComponentUid) -> Vec<FastenerClash> {
        let Some(placed) = placed_connector(self, connector).filter(|p| !p.items.is_empty()) else {
            return Vec::new();
        };
        let others = placed_near(self, &placed.items, |_, by| by == connector);
        let body = placed.body(self);
        let mut scene = Scene {
            doc: self,
            items: &placed.items,
            others: &others,
            body: &body,
            rooms: BodyRooms::new(),
        };
        // As they stand: nothing moves.
        let found = scene.clashes(&placed.holes);
        scene.report(&placed.holes, &found)
    }

    fn connectors_of(&self, components: &[ComponentUid]) -> Vec<ComponentUid> {
        let role = |c: ComponentUid| {
            let record = self.assembly().component(c)?.build.as_ref()?;
            Some((record.role, record.added_by))
        };
        let mut out: Vec<ComponentUid> = Vec::new();
        for component in components {
            let connector = match role(*component) {
                Some((BuildRole::Connector, _)) => Some(*component),
                Some((BuildRole::Fastener, by)) => {
                    by.filter(|c| matches!(role(*c), Some((BuildRole::Connector, _))))
                }
                _ => None,
            };
            if let Some(connector) = connector
                && !out.contains(&connector)
            {
                out.push(connector);
            }
        }
        out
    }
}
