// SPDX-License-Identifier: MIT
//! Overkill (mitcad#4757): removes duplicate and overlapping entities
//! among those selected.
//!
//! - Duplicates: entities of one kind whose geometry and values agree
//!   within the tolerance and whose properties agree (those ignored
//!   aside: color, layer, line type, line type scale, line weight,
//!   transparency, plot style); the first in the draw order stays, the
//!   others are erased. A line drawn the other way round is a duplicate.
//! - Collinear lines: one lying within another is erased; partly
//!   overlapping ones are combined into one (Overlaps, on by default),
//!   and so are ones meeting end to end (End to End, off by default).
//! - Arcs and circles of one circle: an arc under a circle or under
//!   another arc is erased; overlapping arcs are combined (Overlaps) and
//!   so are arcs meeting end to end (End to End); arcs that close the
//!   circle become a circle.
//!
//! A combined line or arc is the longest one of its group made to reach
//! over the others. An entity bound to others (a hatch's boundary
//! object, a dimension's measured entity, an entity under a constraint)
//! is never erased or changed: of two duplicates, it is the one that
//! stays. Only the entities selected are compared, through the space's
//! spatial index (entities without end, among themselves).

use std::collections::{BTreeSet, HashMap, HashSet};
use std::f64::consts::TAU;

use serde::{Deserialize, Serialize};
use serde_json::Value as Json;

use mitcad_geom2d::geometry::P2;

use crate::entity::{Arc as ArcKind, Circle, Common, Entity, EntityKind, Line};
use crate::handle::Handle;
use crate::inquiry::{Report, ReportRow};
use crate::properties::GeometryValue;
use crate::rect::{Extent, Rect};
use crate::space::{Drafting, SpaceId};
use crate::store::{Store, StoreItem};

/// A property Overkill can ignore when comparing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Ignore {
    Color,
    Layer,
    Linetype,
    LinetypeScale,
    Lineweight,
    Transparency,
    PlotStyle,
}

impl Ignore {
    pub const ALL: [Ignore; 7] = [
        Ignore::Color,
        Ignore::Layer,
        Ignore::Linetype,
        Ignore::LinetypeScale,
        Ignore::Lineweight,
        Ignore::Transparency,
        Ignore::PlotStyle,
    ];

    /// What the JSON calls it (`linetype_scale`).
    pub fn id(self) -> &'static str {
        match self {
            Ignore::Color => "color",
            Ignore::Layer => "layer",
            Ignore::Linetype => "linetype",
            Ignore::LinetypeScale => "linetype_scale",
            Ignore::Lineweight => "lineweight",
            Ignore::Transparency => "transparency",
            Ignore::PlotStyle => "plot_style",
        }
    }

    /// What the UI calls it (`Line Type Scale`).
    pub fn name(self) -> &'static str {
        match self {
            Ignore::Color => "Color",
            Ignore::Layer => "Layer",
            Ignore::Linetype => "Line Type",
            Ignore::LinetypeScale => "Line Type Scale",
            Ignore::Lineweight => "Line Weight",
            Ignore::Transparency => "Transparency",
            Ignore::PlotStyle => "Plot Style",
        }
    }

    pub fn from_id(id: &str) -> Option<Ignore> {
        Ignore::ALL.into_iter().find(|i| i.id() == id)
    }
}

/// How Overkill compares.
#[derive(Clone, Debug, PartialEq)]
pub struct OverkillOptions {
    /// How far apart numbers may be and still agree, in the space's unit.
    pub tolerance: f64,
    /// The properties left out of the comparison.
    pub ignore: BTreeSet<Ignore>,
    /// Whether partly overlapping lines and arcs are combined.
    pub overlaps: bool,
    /// Whether lines and arcs meeting end to end are combined.
    pub end_to_end: bool,
}

/// The tolerance a new Overkill starts with.
pub const DEFAULT_TOLERANCE: f64 = 0.000001;

impl Default for OverkillOptions {
    fn default() -> Self {
        OverkillOptions {
            tolerance: DEFAULT_TOLERANCE,
            ignore: BTreeSet::new(),
            overlaps: true,
            end_to_end: false,
        }
    }
}

/// What Overkill did.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Overkilled {
    /// The duplicates erased.
    pub duplicates: Vec<Handle>,
    /// The lines and arcs erased into another they were combined with.
    pub combined: Vec<Handle>,
    /// The lines and arcs that grew over those combined into them (an arc
    /// that closed its circle is a circle now).
    pub changed: Vec<Handle>,
}

impl Overkilled {
    /// How many entities were erased.
    pub fn erased(&self) -> usize {
        self.duplicates.len() + self.combined.len()
    }

    /// The report: how many were erased, the total first.
    pub fn report(&self) -> Report {
        let row = |key: &str, name: &str, n: usize, main: bool| ReportRow {
            key: key.to_string(),
            name: name.to_string(),
            shown: n.to_string(),
            value: GeometryValue::Number(n as f64),
            main,
        };
        Report {
            kind: "overkill".to_string(),
            rows: vec![
                row("erased", "Entities erased", self.erased(), true),
                row("duplicates", "Duplicates", self.duplicates.len(), false),
                row("combined", "Overlaps combined", self.combined.len(), false),
            ],
            groups: Vec::new(),
        }
    }

    /// What the command line says, in words.
    pub fn note(&self) -> String {
        match (self.duplicates.len(), self.combined.len()) {
            (0, 0) => "No duplicates or overlaps found.".to_string(),
            (d, 0) => format!("Erased {d} {}.", plural(d, "duplicate", "duplicates")),
            (0, c) => format!(
                "Combined {c} overlapping {}.",
                plural(c, "entity", "entities")
            ),
            (d, c) => format!(
                "Erased {d} {} and combined {c} overlapping {}.",
                plural(d, "duplicate", "duplicates"),
                plural(c, "entity", "entities")
            ),
        }
    }
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

/// Removes the duplicates and overlaps among the entities `handles` of a
/// space (those not in it passed over). Refused in words when the space
/// does not exist or the tolerance is no length.
pub fn overkill(
    drafting: &mut Drafting,
    space: &SpaceId,
    handles: &[Handle],
    options: &OverkillOptions,
) -> Result<Overkilled, String> {
    if !options.tolerance.is_finite() || options.tolerance < 0.0 {
        return Err("The tolerance is a length of 0 or more.".to_string());
    }
    let store = drafting
        .space(space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    let mut picked: Vec<_> = handles
        .iter()
        .collect::<BTreeSet<_>>()
        .into_iter()
        .filter_map(|h| store.position(*h).map(|p| (p, *h)))
        .collect();
    picked.sort();
    let order: HashMap<Handle, usize> = picked
        .iter()
        .enumerate()
        .map(|(i, (_, h))| (*h, i))
        .collect();
    let mut work = Work {
        store,
        order,
        tol: options.tolerance,
        options,
        gone: HashSet::new(),
        out: Overkilled::default(),
        replaced: Vec::new(),
    };
    let ordered: Vec<Handle> = picked.iter().map(|(_, h)| *h).collect();
    work.duplicates(&ordered);
    work.lines(&ordered);
    work.circles(&ordered);
    let Work {
        out,
        gone,
        replaced,
        ..
    } = work;
    let store = drafting
        .space_mut(space)
        .ok_or_else(|| "The drawing has no such space.".to_string())?;
    let gone: Vec<Handle> = ordered.into_iter().filter(|h| gone.contains(h)).collect();
    store.remove_many(&gone);
    for e in replaced {
        store.replace(e);
    }
    Ok(out)
}

/// Whether an entity is bound to others: never erased or changed.
fn bound(e: &Entity) -> bool {
    !e.common.attached.reactors.is_empty() || !e.constrained_by.is_empty()
}

fn same_properties(a: &Common, b: &Common, ignore: &BTreeSet<Ignore>) -> bool {
    let heeds = |i: Ignore| !ignore.contains(&i);
    a.visible == b.visible
        && (!heeds(Ignore::Layer) || a.layer == b.layer)
        && (!heeds(Ignore::Color) || a.color == b.color)
        && (!heeds(Ignore::Linetype) || a.linetype == b.linetype)
        && (!heeds(Ignore::LinetypeScale) || (a.linetype_scale - b.linetype_scale).abs() <= 1e-9)
        && (!heeds(Ignore::Lineweight) || a.lineweight == b.lineweight)
        && (!heeds(Ignore::Transparency) || a.transparency == b.transparency)
        && (!heeds(Ignore::PlotStyle) || a.plot_style == b.plot_style)
}

fn near(a: P2, b: P2, tol: f64) -> bool {
    (a[0] - b[0]).abs() <= tol && (a[1] - b[1]).abs() <= tol
}

/// What a duplicate's values may differ in: handles of what it is tied
/// to, and what is worked out from the rest.
const UNCOMPARED: [&str; 6] = [
    "handle",
    "extent",
    "sources",
    "links",
    "annotation",
    "reactor",
];

/// Whether two values agree within the tolerance: numbers within it,
/// the rest equal; keys of [`UNCOMPARED`] (and a dimension's own block)
/// left out; a number left out on one side taken as 0.
fn json_near(a: &Json, b: &Json, tol: f64, skip_block: bool) -> bool {
    match (a, b) {
        (Json::Number(x), Json::Number(y)) => match (x.as_f64(), y.as_f64()) {
            (Some(x), Some(y)) => (x - y).abs() <= tol,
            _ => x == y,
        },
        (Json::Array(x), Json::Array(y)) => {
            x.len() == y.len()
                && x.iter()
                    .zip(y.iter())
                    .all(|(x, y)| json_near(x, y, tol, skip_block))
        }
        (Json::Object(x), Json::Object(y)) => {
            let keys: BTreeSet<&String> = x.keys().chain(y.keys()).collect();
            keys.into_iter()
                .filter(|k| !UNCOMPARED.contains(&k.as_str()) && !(skip_block && *k == "block"))
                .all(|k| match (x.get(k), y.get(k)) {
                    (Some(x), Some(y)) => json_near(x, y, tol, skip_block),
                    (Some(v), None) | (None, Some(v)) => v.as_f64().is_some_and(|v| v.abs() <= tol),
                    (None, None) => true,
                })
        }
        _ => a == b,
    }
}

/// Whether two entities' geometry and values agree within the tolerance.
fn same_kind(a: &EntityKind, b: &EntityKind, tol: f64) -> bool {
    match (a, b) {
        (EntityKind::Line(x), EntityKind::Line(y)) => {
            (near(x.start, y.start, tol) && near(x.end, y.end, tol))
                || (near(x.start, y.end, tol) && near(x.end, y.start, tol))
        }
        (EntityKind::Unknown(_) | EntityKind::Viewport(_) | EntityKind::Region(_), _) => false,
        _ if std::mem::discriminant(a) != std::mem::discriminant(b) => false,
        _ => {
            let (Ok(x), Ok(y)) = (serde_json::to_value(a), serde_json::to_value(b)) else {
                return false;
            };
            let skip_block = matches!(a, EntityKind::Dimension(_) | EntityKind::ArcDimension(_));
            json_near(&x, &y, tol, skip_block)
        }
    }
}

/// The entities of a space Overkill works through.
struct Work<'a> {
    store: &'a Store<Entity>,
    /// The selected entities' places in the draw order.
    order: HashMap<Handle, usize>,
    tol: f64,
    options: &'a OverkillOptions,
    gone: HashSet<Handle>,
    out: Overkilled,
    /// The entities that grew, as they are now.
    replaced: Vec<Entity>,
}

impl<'a> Work<'a> {
    /// The selected entities still there near a rectangle, but `h`.
    fn near_to(&self, h: Handle, rect: &Rect) -> Vec<Handle> {
        self.store
            .crossing(&rect.inflate(self.tol.max(1e-9)))
            .into_iter()
            .filter(|c| *c != h && self.order.contains_key(c) && !self.gone.contains(c))
            .collect()
    }

    fn entity(&self, h: Handle) -> Option<&Entity> {
        self.store.get(h).map(|e| e.as_ref())
    }

    /// An entity, borrowed from the space rather than from the work, so
    /// that the work can go on changing.
    fn held(&self, h: Handle) -> Option<&'a Entity> {
        let store: &'a Store<Entity> = self.store;
        store.get(h).map(|e| e.as_ref())
    }

    /// The duplicates: of each set, the first in the draw order stays
    /// (a bound one before it).
    fn duplicates(&mut self, ordered: &[Handle]) {
        let unbounded: Vec<Handle> = ordered
            .iter()
            .copied()
            .filter(|h| {
                self.entity(*h)
                    .is_some_and(|e| matches!(e.extent(), Extent::Unbounded))
            })
            .collect();
        for &h in ordered {
            if self.gone.contains(&h) {
                continue;
            }
            let Some(e) = self.held(h) else { continue };
            let others = match e.extent() {
                Extent::Rect(r) => self.near_to(h, &r),
                Extent::Unbounded => unbounded.iter().copied().filter(|c| *c != h).collect(),
                Extent::Empty => continue,
            };
            let mine = self.order[&h];
            for c in others {
                if self.order[&c] < mine || self.gone.contains(&c) {
                    continue;
                }
                let Some(other) = self.held(c) else { continue };
                if !same_properties(&e.common, &other.common, &self.options.ignore)
                    || !same_kind(&e.kind, &other.kind, self.tol)
                {
                    continue;
                }
                if bound(other) {
                    if !bound(e) {
                        self.gone.insert(h);
                        self.out.duplicates.push(h);
                        break;
                    }
                } else {
                    self.gone.insert(c);
                    self.out.duplicates.push(c);
                }
            }
        }
    }

    /// The selected lines still there that may change.
    fn free_lines(&self, ordered: &[Handle]) -> Vec<(Handle, Line)> {
        ordered
            .iter()
            .filter(|h| !self.gone.contains(*h))
            .filter_map(|h| {
                let e = self.entity(*h)?;
                match &e.kind {
                    EntityKind::Line(l) if !bound(e) && dist(l.start, l.end) > self.tol => {
                        Some((*h, l.clone()))
                    }
                    _ => None,
                }
            })
            .collect()
    }

    /// Collinear lines: those within another erased, overlapping and
    /// meeting ones combined as the options say.
    fn lines(&mut self, ordered: &[Handle]) {
        let lines = self.free_lines(ordered);
        let index: HashMap<Handle, usize> = lines
            .iter()
            .enumerate()
            .map(|(i, (h, _))| (*h, i))
            .collect();
        let mut sets = Sets::new(lines.len());
        for (i, (h, l)) in lines.iter().enumerate() {
            let Some(e) = self.entity(*h) else { continue };
            for c in self.near_to(*h, &Rect::new(l.start, l.end)) {
                let Some(&j) = index.get(&c) else { continue };
                if j <= i {
                    continue;
                }
                let Some(other) = self.entity(c) else {
                    continue;
                };
                if same_properties(&e.common, &other.common, &self.options.ignore)
                    && self.joined(l, &lines[j].1)
                {
                    sets.join(i, j);
                }
            }
        }
        for group in sets.groups() {
            // The longest stays (the first of equals).
            let keep = group
                .iter()
                .copied()
                .max_by(|a, b| {
                    length(&lines[*a].1)
                        .total_cmp(&length(&lines[*b].1))
                        .then(b.cmp(a))
                })
                .unwrap_or(group[0]);
            let (kh, kl) = &lines[keep];
            let len = length(kl);
            let dir = [
                (kl.end[0] - kl.start[0]) / len,
                (kl.end[1] - kl.start[1]) / len,
            ];
            let along = |p: P2| (p[0] - kl.start[0]) * dir[0] + (p[1] - kl.start[1]) * dir[1];
            let (mut lo, mut hi) = (0.0_f64, len);
            for &i in &group {
                let l = &lines[i].1;
                for t in [along(l.start), along(l.end)] {
                    lo = lo.min(t);
                    hi = hi.max(t);
                }
            }
            for &i in &group {
                if i != keep {
                    self.gone.insert(lines[i].0);
                    self.out.combined.push(lines[i].0);
                }
            }
            if lo < -self.tol || hi > len + self.tol {
                let Some(e) = self.entity(*kh) else { continue };
                let mut grown = e.clone();
                grown.kind = EntityKind::Line(Line {
                    start: [kl.start[0] + dir[0] * lo, kl.start[1] + dir[1] * lo],
                    end: [kl.start[0] + dir[0] * hi, kl.start[1] + dir[1] * hi],
                });
                self.out.changed.push(*kh);
                self.replaced.push(grown);
            }
        }
    }

    /// Whether two lines are collinear and one lies within the other, or
    /// they overlap or meet as the options let them be combined.
    fn joined(&self, a: &Line, b: &Line) -> bool {
        let tol = self.tol;
        if off_line(a, b.start) > tol
            || off_line(a, b.end) > tol
            || off_line(b, a.start) > tol
            || off_line(b, a.end) > tol
        {
            return false;
        }
        let len = length(a);
        let dir = [(a.end[0] - a.start[0]) / len, (a.end[1] - a.start[1]) / len];
        let along = |p: P2| (p[0] - a.start[0]) * dir[0] + (p[1] - a.start[1]) * dir[1];
        let (b0, b1) = {
            let (s, e) = (along(b.start), along(b.end));
            (s.min(e), s.max(e))
        };
        let within = (b0 >= -tol && b1 <= len + tol) || (b0 <= tol && b1 >= len - tol);
        let overlap = b1.min(len) - b0.max(0.0);
        within
            || (overlap > tol && self.options.overlaps)
            || (overlap.abs() <= tol && self.options.end_to_end)
    }

    /// Arcs and circles of one circle: arcs under a circle or another arc
    /// erased, overlapping and meeting arcs combined as the options say.
    fn circles(&mut self, ordered: &[Handle]) {
        let round: Vec<(Handle, Round)> = ordered
            .iter()
            .filter(|h| !self.gone.contains(*h))
            .filter_map(|h| {
                let e = self.entity(*h)?;
                if bound(e) {
                    return None;
                }
                let r = match &e.kind {
                    EntityKind::Circle(c) if c.radius > self.tol => Round {
                        center: c.center,
                        radius: c.radius,
                        start: 0.0,
                        sweep: TAU,
                    },
                    EntityKind::Arc(a) if a.radius > self.tol => {
                        let sweep = (a.end_angle - a.start_angle).rem_euclid(TAU);
                        if sweep <= 1e-12 {
                            return None;
                        }
                        Round {
                            center: a.center,
                            radius: a.radius,
                            start: a.start_angle.rem_euclid(TAU),
                            sweep,
                        }
                    }
                    _ => return None,
                };
                Some((*h, r))
            })
            .collect();
        let index: HashMap<Handle, usize> = round
            .iter()
            .enumerate()
            .map(|(i, (h, _))| (*h, i))
            .collect();
        let mut sets = Sets::new(round.len());
        for (i, (h, r)) in round.iter().enumerate() {
            let Some(e) = self.entity(*h) else { continue };
            let Some(rect) = (match e.extent() {
                Extent::Rect(rect) => Some(rect),
                _ => None,
            }) else {
                continue;
            };
            for c in self.near_to(*h, &rect) {
                let Some(&j) = index.get(&c) else { continue };
                if j <= i {
                    continue;
                }
                let Some(other) = self.entity(c) else {
                    continue;
                };
                let o = &round[j].1;
                if same_properties(&e.common, &other.common, &self.options.ignore)
                    && near(r.center, o.center, self.tol)
                    && (r.radius - o.radius).abs() <= self.tol
                    && self.arcs_joined(r, o)
                {
                    sets.join(i, j);
                }
            }
        }
        for group in sets.groups() {
            let atol = self.tol / round[group[0]].1.radius;
            // The longest stays (a circle first, the first of equals).
            let keep = group
                .iter()
                .copied()
                .max_by(|a, b| {
                    round[*a]
                        .1
                        .sweep
                        .total_cmp(&round[*b].1.sweep)
                        .then(b.cmp(a))
                })
                .unwrap_or(group[0]);
            let mut whole = round[keep].1.clone();
            let mut left: Vec<usize> = group.iter().copied().filter(|i| *i != keep).collect();
            while !left.is_empty() {
                let before = left.len();
                left.retain(|i| match merged(&whole, &round[*i].1, atol) {
                    Some(m) => {
                        whole = m;
                        false
                    }
                    None => true,
                });
                if left.len() == before {
                    break;
                }
            }
            for &i in &group {
                if i != keep && !left.contains(&i) {
                    self.gone.insert(round[i].0);
                    self.out.combined.push(round[i].0);
                }
            }
            let kept = &round[keep];
            let grew = whole.sweep > kept.1.sweep + atol;
            if !grew {
                continue;
            }
            let Some(e) = self.entity(kept.0) else {
                continue;
            };
            let mut grown = e.clone();
            grown.kind = if whole.sweep >= TAU - atol {
                EntityKind::Circle(Circle {
                    center: whole.center,
                    radius: whole.radius,
                })
            } else {
                EntityKind::Arc(ArcKind {
                    center: whole.center,
                    radius: whole.radius,
                    start_angle: whole.start,
                    end_angle: (whole.start + whole.sweep).rem_euclid(TAU),
                })
            };
            self.out.changed.push(kept.0);
            self.replaced.push(grown);
        }
    }

    /// Whether two arcs of one circle may be combined: one under the
    /// other, or overlapping or meeting as the options let them.
    fn arcs_joined(&self, a: &Round, b: &Round) -> bool {
        let atol = self.tol / a.radius;
        if a.sweep >= TAU - atol || b.sweep >= TAU - atol {
            return true;
        }
        let within = |outer: &Round, inner: &Round| {
            let off = signed_off(outer.start, inner.start, atol);
            off >= -atol && off + inner.sweep <= outer.sweep + atol
        };
        if within(a, b) || within(b, a) {
            return true;
        }
        // How far one goes on past where the other starts.
        let meet = |first: &Round, second: &Round| {
            let off = signed_off(first.start, second.start, atol);
            (off >= -atol && off <= first.sweep + atol).then_some(first.sweep - off)
        };
        match meet(a, b).or_else(|| meet(b, a)) {
            Some(over) if over > atol => self.options.overlaps,
            Some(_) => self.options.end_to_end,
            None => false,
        }
    }
}

/// An arc or a circle: counter-clockwise from `start` by `sweep` (a
/// circle's sweep is a whole turn).
#[derive(Clone, Debug)]
struct Round {
    center: P2,
    radius: f64,
    start: f64,
    sweep: f64,
}

/// Where `to` starts after `from`, counter-clockwise, as an angle in
/// (-tolerance, a turn - tolerance].
fn signed_off(from: f64, to: f64, atol: f64) -> f64 {
    let off = (to - from).rem_euclid(TAU);
    if off > TAU - atol { off - TAU } else { off }
}

/// Two arcs of one circle as one, when one starts on the other.
fn merged(a: &Round, b: &Round, atol: f64) -> Option<Round> {
    let join = |first: &Round, second: &Round| {
        let off = signed_off(first.start, second.start, atol);
        (off >= -atol && off <= first.sweep + atol).then(|| Round {
            sweep: (off + second.sweep).max(first.sweep).min(TAU),
            ..first.clone()
        })
    };
    join(a, b).or_else(|| join(b, a))
}

fn dist(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

fn length(l: &Line) -> f64 {
    dist(l.start, l.end)
}

/// How far a point is from a line's carrier.
fn off_line(l: &Line, p: P2) -> f64 {
    let len = length(l);
    let d = [l.end[0] - l.start[0], l.end[1] - l.start[1]];
    ((p[0] - l.start[0]) * d[1] - (p[1] - l.start[1]) * d[0]).abs() / len
}

/// Sets of indices joined two by two.
struct Sets {
    parent: Vec<usize>,
}

impl Sets {
    fn new(n: usize) -> Sets {
        Sets {
            parent: (0..n).collect(),
        }
    }

    fn root(&mut self, i: usize) -> usize {
        let mut r = i;
        while self.parent[r] != r {
            r = self.parent[r];
        }
        let mut i = i;
        while self.parent[i] != r {
            let next = self.parent[i];
            self.parent[i] = r;
            i = next;
        }
        r
    }

    fn join(&mut self, a: usize, b: usize) {
        let (ra, rb) = (self.root(a), self.root(b));
        if ra != rb {
            self.parent[ra.max(rb)] = ra.min(rb);
        }
    }

    /// The sets of more than one, each in index order.
    fn groups(&mut self) -> Vec<Vec<usize>> {
        let mut by_root: HashMap<usize, Vec<usize>> = HashMap::new();
        for i in 0..self.parent.len() {
            let r = self.root(i);
            by_root.entry(r).or_default().push(i);
        }
        let mut out: Vec<Vec<usize>> = by_root.into_values().filter(|g| g.len() > 1).collect();
        out.sort();
        out
    }
}

#[cfg(test)]
#[path = "overkill/tests.rs"]
mod tests;
