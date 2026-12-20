// SPDX-License-Identifier: MIT
//! What the modify commands of the transform group do to a space
//! (mitcad#4741): move, turn, scale and mirror a selection or copies of it
//! ([`transform`]), erase it ([`erase`]), stretch what a crossing window
//! holds ([`stretch`]), change the draw order ([`draw_order`]) and the
//! places of a path array ([`path_stations`]).
//!
//! Each works on the selection only: the entities are found by handle,
//! edited by chunk ([`crate::Store::modify_many`]) and copies go on top of
//! the draw order, so nothing walks the space. A dimension's or a table's
//! block of drawn lines goes with it: a copy gets a block of its own, and a
//! move maps the program's own (anonymous) block in place, as it does an
//! annotative dimension's representations' own blocks. An entity's
//! extended data and its annotative representations' places go with it
//! ([`Entity::transform`]); an associative hatch whose boundary moved
//! without it follows it ([`crate::hatch::follow::follow_edited`]).

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use mitcad_geom2d::geometry::{Curve2, P2, add, angle_after, dist};

use crate::entity::{Arc as ArcEntity, Entity, EntityKind};
use crate::handle::Handle;
use crate::hatch::follow::follow_edited;
use crate::header::Header;
use crate::outline::{Outline, bulge_segment};
use crate::query::Spatial;
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::store::{Store, StoreItem};
use crate::tables::BlockDef;
use crate::transform::Similarity;

/// Whether the drawing mirrors text (`$MIRRTEXT` 1); 0 or none keeps it
/// readable.
pub fn mirror_text(header: &Header) -> bool {
    header
        .other("$MIRRTEXT")
        .and_then(|v| v.groups.first())
        .and_then(|g| g.1.trim().parse::<i64>().ok())
        .is_some_and(|v| v != 0)
}

fn no_space() -> String {
    "The drawing has no such space.".to_string()
}

/// The entities of these handles in the space, in draw order, each once;
/// handles the space lacks are left out.
pub fn in_draw_order(store: &Store<Entity>, handles: &[Handle]) -> Vec<Arc<Entity>> {
    let mut found: Vec<(crate::store::DrawPos, Arc<Entity>)> = Vec::new();
    let mut seen = HashSet::new();
    for h in handles {
        if !seen.insert(*h) {
            continue;
        }
        if let (Some(pos), Some(e)) = (store.position(*h), store.get(*h)) {
            found.push((pos, Arc::clone(e)));
        }
    }
    found.sort_by_key(|(pos, _)| *pos);
    found.into_iter().map(|(_, e)| e).collect()
}

/// Why an entity cannot take `m` (`copy`: as a copy) exactly, in words;
/// None when it can.
pub fn refuses(kind: &EntityKind, m: &Similarity, copy: bool) -> Option<&'static str> {
    if copy && matches!(kind, EntityKind::Viewport(_)) {
        return Some("A sheet’s viewport is not copied in its sheet");
    }
    kind.refuses(m)
}

/// The block of a dimension's or a table's drawn lines.
fn block_of(kind: &EntityKind) -> Option<Handle> {
    match kind {
        EntityKind::Dimension(d) => d.block,
        EntityKind::ArcDimension(d) => d.dimension.block,
        EntityKind::Table(t) => t.block,
        _ => None,
    }
}

fn set_block(kind: &mut EntityKind, block: Option<Handle>) {
    match kind {
        EntityKind::Dimension(d) => d.block = block,
        EntityKind::ArcDimension(d) => d.dimension.block = block,
        EntityKind::Table(t) => t.block = block,
        _ => {}
    }
}

/// New handles for a copy: its own, its attributes', its annotative
/// representations' context data objects' (copies of the original's,
/// mitcad#5015); the extension dictionary and reactors stay with the
/// original.
fn renew(e: &mut Entity, drafting: &mut Drafting) {
    e.handle = drafting.next_handle();
    if let EntityKind::Insert(i) = &mut e.kind {
        for a in &mut i.attributes {
            a.handle = drafting.next_handle();
        }
    }
    e.common.attached.xdictionary = Handle::NONE;
    e.common.attached.reactors.clear();
    drafting.copy_context_data(e);
}

/// A hatch's boundary sources, a leader's annotation and a sheet
/// rectangle's tie within what was selected: a copy names the copies; a
/// source left behind ends the hatch's association.
fn relink(
    e: &mut Entity,
    copy: bool,
    selected: &HashSet<Handle>,
    renamed: &HashMap<Handle, Handle>,
) {
    // A copied side of a sheet's rectangle (mitcad#5618): a side of the
    // copied rectangle, or a line of its own when its first side stayed.
    if copy {
        e.common
            .attached
            .retie_sheet_rectangle(|h| renamed.get(&h).copied());
    }
    match &mut e.kind {
        EntityKind::Hatch(h) => {
            let mut sources = h.loops.iter().flat_map(|l| l.sources.iter());
            if sources.all(|s| selected.contains(s)) {
                if copy {
                    for l in &mut h.loops {
                        for s in &mut l.sources {
                            if let Some(n) = renamed.get(s) {
                                *s = *n;
                            }
                        }
                    }
                }
            } else {
                h.associative = false;
                for l in &mut h.loops {
                    l.sources.clear();
                }
            }
        }
        EntityKind::Leader(l) if copy => {
            l.annotation = l.annotation.and_then(|a| renamed.get(&a).copied());
        }
        _ => {}
    }
}

/// An anonymous block name of the block's kind (`*D` a dimension's) no
/// block has.
fn free_name(drafting: &Drafting, old: &str, names: &mut Option<HashSet<String>>) -> String {
    let mut chars = old.chars();
    let prefix = match (chars.next(), chars.next()) {
        (Some('*'), Some(c)) if c.is_ascii_alphabetic() => format!("*{c}"),
        _ => "*U".to_string(),
    };
    let names = names.get_or_insert_with(|| {
        drafting
            .tables
            .blocks
            .iter()
            .map(|b| b.name.to_lowercase())
            .collect()
    });
    let mut n = drafting.tables.blocks.len();
    loop {
        let name = format!("{prefix}{n}");
        if names.insert(name.to_lowercase()) {
            return name;
        }
        n += 1;
    }
}

/// A dimension's or a table's block mapped with it: in place when it is the
/// program's own and not copied, else as a new anonymous block. The block
/// it then names; None when the drawing has no such block.
fn mapped_block(
    drafting: &mut Drafting,
    block: Handle,
    m: &Similarity,
    mirror_text: bool,
    copy: bool,
    names: &mut Option<HashSet<String>>,
) -> Option<Handle> {
    let (mut entities, base, name, anonymous) = {
        let def = drafting.tables.blocks.get(block)?;
        let entities: Vec<Entity> = def.entities.iter().map(|e| (**e).clone()).collect();
        (entities, def.base, def.name.clone(), def.anonymous)
    };
    // The block's entities are drawn moved by its base point first.
    let in_block = Similarity::translation([-base[0], -base[1]])
        .then(m)
        .then(&Similarity::translation(base));
    for e in &mut entities {
        e.transform(&in_block, mirror_text);
        drafting.place(e);
    }
    if anonymous && !copy {
        let store = Store::from_items(entities).ok()?;
        drafting.tables_mut().blocks.get_mut(block)?.entities = store;
        return Some(block);
    }
    for e in &mut entities {
        renew(e, drafting);
    }
    let handle = drafting.next_handle();
    let mut def = BlockDef::new(handle, &free_name(drafting, &name, names), base);
    def.anonymous = true;
    def.entities = Store::from_items(entities).ok()?;
    drafting.tables_mut().blocks.insert(def);
    Some(handle)
}

/// Maps the selection by `m`, or (`copy`) adds mapped copies of it on top
/// of the draw order in its order. Refused, with nothing changed, when an
/// entity cannot take `m` ([`EntityKind::refuses`]). The handles mapped or
/// made, in draw order. A moved entity's associative hatches that were not
/// selected with it follow it.
pub fn transform(
    drafting: &mut Drafting,
    space: &SpaceId,
    handles: &[Handle],
    m: &Similarity,
    copy: bool,
) -> Result<Vec<Handle>, String> {
    let mirror_text = mirror_text(&drafting.header);
    let store = drafting.space(space).ok_or_else(no_space)?;
    let found = in_draw_order(store, handles);
    if let Some(why) = found.iter().find_map(|e| refuses(&e.kind, m, copy)) {
        return Err(format!("{why}: select the others."));
    }
    let selected: HashSet<Handle> = found.iter().map(|e| e.handle).collect();
    let mut items: Vec<Entity> = found.iter().map(|e| (**e).clone()).collect();
    drop(found);
    let mut renamed: HashMap<Handle, Handle> = HashMap::new();
    if copy {
        for e in &mut items {
            let old = e.handle;
            renew(e, drafting);
            renamed.insert(old, e.handle);
        }
    }
    let mut names = None;
    // A dimension moved without an entity it is tied to lets it go; a
    // copied one is tied to the copies of what was copied with it
    // (mitcad#4745).
    let mut untied: HashSet<(Handle, Handle)> = HashSet::new();
    for e in &mut items {
        e.transform(m, mirror_text);
        relink(e, copy, &selected, &renamed);
        if copy {
            crate::dimension::follow::relink(&mut e.kind, |h| renamed.get(&h).copied());
        } else {
            if let Some(d) = crate::dimension::style::dimension_of(&e.kind) {
                for l in &d.links {
                    if !selected.contains(&l.entity) {
                        untied.insert((l.entity, e.handle));
                    }
                }
            }
            crate::dimension::follow::relink(&mut e.kind, |h| selected.contains(&h).then_some(h));
        }
        if let Some(block) = block_of(&e.kind)
            && let Some(mapped) = mapped_block(drafting, block, m, mirror_text, copy, &mut names)
        {
            set_block(&mut e.kind, Some(mapped));
        }
        // An annotative dimension's representations drawn with blocks of
        // their own: mapped as its block is.
        let own_blocks: Vec<(usize, Handle)> = e
            .common
            .annotative
            .as_deref()
            .map(|a| {
                a.scales
                    .iter()
                    .enumerate()
                    .filter_map(|(i, r)| r.block.map(|b| (i, b)))
                    .collect()
            })
            .unwrap_or_default();
        for (i, block) in own_blocks {
            if let Some(mapped) = mapped_block(drafting, block, m, mirror_text, copy, &mut names)
                && let Some(rep) = e
                    .common
                    .annotative
                    .as_deref_mut()
                    .and_then(|a| a.scales.get_mut(i))
            {
                rep.block = Some(mapped);
            }
        }
        drafting.place(e);
    }
    let out: Vec<Handle> = items.iter().map(|e| e.handle).collect();
    let store = drafting.space_mut(space).ok_or_else(no_space)?;
    if copy {
        let tied: Vec<Handle> = items
            .iter()
            .filter(|e| {
                crate::dimension::style::dimension_of(&e.kind).is_some_and(|d| !d.links.is_empty())
            })
            .map(|e| e.handle)
            .collect();
        store.extend(items);
        for h in tied {
            crate::dimension::follow::link_sources(drafting, space, h);
        }
    } else {
        if !untied.is_empty() {
            let entities: Vec<Handle> = untied.iter().map(|(entity, _)| *entity).collect();
            store.modify_many(&entities, |e| {
                let me = e.handle;
                e.common
                    .attached
                    .reactors
                    .retain(|r| !untied.contains(&(me, *r)));
            });
        }
        let mut by_handle: HashMap<Handle, Entity> =
            items.into_iter().map(|e| (e.handle, e)).collect();
        store.modify_many(&out, |e| {
            if let Some(mapped) = by_handle.remove(&e.handle) {
                *e = mapped;
            }
        });
        follow_edited(drafting, space, &out, &out);
        crate::dimension::follow::follow_edited(drafting, space, &out, &out);
    }
    Ok(out)
}

/// Erases the selection; how many were erased.
pub fn erase(drafting: &mut Drafting, space: &SpaceId, handles: &[Handle]) -> usize {
    match drafting.space_mut(space) {
        Some(store) => store.remove_many(handles).len(),
        None => 0,
    }
}

/// Where a draw order change puts the selection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Order {
    /// On top of everything.
    Front,
    /// Under everything.
    Back,
    /// Directly above this entity.
    Above(Handle),
    /// Directly under this entity.
    Under(Handle),
}

/// Moves the selection in the draw order, keeping its own order. Refused
/// when the entity it goes above or under is selected or not in the space.
pub fn draw_order(
    drafting: &mut Drafting,
    space: &SpaceId,
    handles: &[Handle],
    order: Order,
) -> Result<usize, String> {
    let store = drafting.space_mut(space).ok_or_else(no_space)?;
    let selected: Vec<Handle> = in_draw_order(store, handles)
        .iter()
        .map(|e| e.handle)
        .collect();
    if let Order::Above(anchor) | Order::Under(anchor) = order {
        if selected.contains(&anchor) {
            return Err(
                "The entity to go above or under is among those selected: pick another."
                    .to_string(),
            );
        }
        if !store.contains(anchor) {
            return Err("That entity is not in this space: pick another.".to_string());
        }
    }
    // Each goes to the place in turn, so that the last one there is the
    // one that keeps it: from the top down to go above or to the back,
    // from the bottom up to go to the front or under.
    match order {
        Order::Front => selected.iter().for_each(|h| {
            store.bring_to_front(*h);
        }),
        Order::Back => selected.iter().rev().for_each(|h| {
            store.send_to_back(*h);
        }),
        Order::Above(anchor) => selected.iter().rev().for_each(|h| {
            store.move_next_to(*h, anchor, true);
        }),
        Order::Under(anchor) => selected.iter().for_each(|h| {
            store.move_next_to(*h, anchor, false);
        }),
    }
    Ok(selected.len())
}

/// Stretches what the crossing window `r` holds by `by`: an entity wholly
/// inside moves; of one it crosses, the points inside move
/// ([`EntityKind::stretch`]). How many changed.
pub fn stretch(
    drafting: &mut Drafting,
    space: &SpaceId,
    r: &Rect,
    by: P2,
) -> Result<usize, String> {
    let m = Similarity::translation(by);
    let store = drafting.space(space).ok_or_else(no_space)?;
    let mut whole: Vec<Handle> = Vec::new();
    let mut partial: Vec<Entity> = Vec::new();
    for h in store.crossing(r) {
        let Some(e) = store.get(h) else {
            continue;
        };
        if e.kind.refuses(&m).is_some() {
            continue;
        }
        if e.inside(r) {
            whole.push(h);
        } else {
            let mut changed = (**e).clone();
            if changed.kind.stretch(r, by) {
                partial.push(changed);
            }
        }
    }
    let count = whole.len() + partial.len();
    transform(drafting, space, &whole, &m, false)?;
    for e in &mut partial {
        drafting.place(e);
    }
    let handles: Vec<Handle> = partial.iter().map(|e| e.handle).collect();
    let mut by_handle: HashMap<Handle, Entity> =
        partial.into_iter().map(|e| (e.handle, e)).collect();
    let store = drafting.space_mut(space).ok_or_else(no_space)?;
    store.modify_many(&handles, |e| {
        if let Some(stretched) = by_handle.remove(&e.handle) {
            *e = stretched;
        }
    });
    follow_edited(drafting, space, &handles, &[]);
    crate::dimension::follow::follow_edited(drafting, space, &handles, &[]);
    Ok(count)
}

/// The rectangle round the selection's extents; None when none has one.
pub fn selection_extent(drafting: &Drafting, space: &SpaceId, handles: &[Handle]) -> Option<Rect> {
    let store = drafting.space(space)?;
    handles
        .iter()
        .filter_map(|h| store.get(*h))
        .filter_map(|e| e.extent().rect())
        .reduce(|a, b| a.union(&b))
}

/// The places of `count` items along a path's curves, evenly spaced by
/// length from its start to its end (a closed path: round it), each with
/// the angle of the path's direction there.
pub fn path_stations(kind: &EntityKind, count: usize) -> Result<Vec<(P2, f64)>, String> {
    let curves = match kind.outline() {
        Outline::Curves { curves, .. } if !curves.is_empty() => curves,
        Outline::Infinite { .. } => {
            return Err("A construction line has no ends: pick a curve with ends.".to_string());
        }
        _ => return Err("Pick a line, an arc, a polyline or another curve.".to_string()),
    };
    // Each curve with the sense it is run in: the path goes on from where
    // the curve before it ended.
    let ends = |c: &Curve2| {
        let (t0, t1) = c.domain();
        (c.point(t0), c.point(t1))
    };
    let mut reversed = vec![false; curves.len()];
    if curves.len() > 1 {
        let (s0, e0) = ends(&curves[0]);
        let (s1, e1) = ends(&curves[1]);
        let to_next = |p: P2| dist(p, s1).min(dist(p, e1));
        reversed[0] = to_next(s0) < to_next(e0);
    }
    for i in 1..curves.len() {
        let (_, prev_end) = {
            let (s, e) = ends(&curves[i - 1]);
            if reversed[i - 1] { (e, s) } else { (s, e) }
        };
        let (s, e) = ends(&curves[i]);
        reversed[i] = dist(e, prev_end) < dist(s, prev_end);
    }
    // The path as samples: (length so far, curve, parameter).
    let mut samples: Vec<(f64, usize, f64)> = Vec::new();
    let mut length = 0.0;
    let mut last: Option<P2> = None;
    for (i, c) in curves.iter().enumerate() {
        let (t0, t1) = c.domain();
        let (from, to) = if reversed[i] { (t1, t0) } else { (t0, t1) };
        let steps = if matches!(c, Curve2::Line { .. }) {
            1
        } else {
            256
        };
        for k in 0..=steps {
            let t = from + (to - from) * (k as f64) / (steps as f64);
            let p = c.point(t);
            if let Some(q) = last {
                length += dist(p, q);
            }
            last = Some(p);
            samples.push((length, i, t));
        }
    }
    if length.is_nan() || length <= 0.0 || !length.is_finite() {
        return Err("The path has no length: pick another curve.".to_string());
    }
    let (start, _) = ends(&curves[0]);
    let start = if reversed[0] {
        ends(&curves[0]).1
    } else {
        start
    };
    let closed = last.is_some_and(|p| dist(p, start) <= 1e-9 * length.max(1.0));
    let spacing = match (count, closed) {
        (0, _) => return Ok(Vec::new()),
        (1, _) => 0.0,
        (n, true) => length / n as f64,
        (n, false) => length / (n - 1) as f64,
    };
    let mut out = Vec::with_capacity(count);
    for j in 0..count {
        let s = (spacing * j as f64).min(length);
        // The first sample at or past s.
        let k = samples
            .partition_point(|(l, _, _)| *l < s)
            .min(samples.len() - 1);
        let (l1, i1, t1) = samples[k];
        let (i, t) = if k == 0 {
            (i1, t1)
        } else {
            let (l0, i0, t0) = samples[k - 1];
            if i0 == i1 && l1 > l0 {
                (i1, t0 + (t1 - t0) * (s - l0) / (l1 - l0))
            } else {
                (i1, t1)
            }
        };
        let [p, d, _] = curves[i].eval(t);
        let d = if reversed[i] { [-d[0], -d[1]] } else { d };
        out.push((p, d[1].atan2(d[0])));
    }
    Ok(out)
}

// --- Stretch ------------------------------------------------------------------

/// An arc with one end moved by `by`: the other end stays and the arc
/// keeps its height over its chord; with both ends moved it moves whole.
fn stretch_arc(a: &mut ArcEntity, inside: &dyn Fn(P2) -> bool, by: P2) -> bool {
    fn arc_point(a: &ArcEntity, t: f64) -> P2 {
        [
            a.center[0] + a.radius * t.cos(),
            a.center[1] + a.radius * t.sin(),
        ]
    }
    let (p0, q0) = (arc_point(a, a.start_angle), arc_point(a, a.end_angle));
    let (mut p, mut q) = (p0, q0);
    match (inside(p0), inside(q0)) {
        (false, false) => return false,
        (true, true) => {
            a.center = add(a.center, by);
            return true;
        }
        (true, false) => p = add(p0, by),
        (false, true) => q = add(q0, by),
    }
    let span = angle_after(a.start_angle, a.end_angle) - a.start_angle;
    let height = (span / 4.0).tan() * dist(p0, q0) / 2.0;
    let chord = dist(p, q);
    if chord.is_nan() || chord <= 0.0 || !height.is_finite() {
        return false;
    }
    match bulge_segment(p, q, 2.0 * height / chord) {
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => {
            a.center = center;
            a.radius = radius;
            a.start_angle = start;
            a.end_angle = end;
            true
        }
        _ => false,
    }
}

impl EntityKind {
    /// Stretches the entity a crossing window `r` crosses by `by`: the
    /// points of it inside `r` move (a line's ends, a polyline's
    /// vertices, an arc's ends keeping its height over its chord, a
    /// spline's control and fit points, a dimension's points); an entity
    /// placed by one point (a circle, an ellipse, a text, a block
    /// reference, a point, …) moves when that point is inside. False when
    /// nothing changed.
    pub fn stretch(&mut self, r: &Rect, by: P2) -> bool {
        self.stretch_where(&|p| r.contains(p), by)
    }

    /// Stretches the entity by `by` as [`EntityKind::stretch`] does, its
    /// points for which `inside` holds moving: a frame of any shape (a
    /// dynamic block's stretch frame of any polygon, mitcad#5230).
    pub fn stretch_where(&mut self, inside: &dyn Fn(P2) -> bool, by: P2) -> bool {
        let anchor = match self {
            EntityKind::Circle(c) => Some(c.center),
            EntityKind::Ellipse(e) => Some(e.center),
            EntityKind::Point(p) => Some(p.at),
            EntityKind::XLine(l) | EntityKind::Ray(l) => Some(l.base),
            EntityKind::Text(t) => Some(t.at),
            EntityKind::AttDef(a) => Some(a.text.at),
            EntityKind::MText(t) => Some(t.at),
            EntityKind::Insert(i) => Some(i.at),
            EntityKind::Image(i) => Some(i.at),
            EntityKind::Tolerance(t) => Some(t.at),
            EntityKind::Table(t) => Some(t.at),
            EntityKind::Viewport(v) => Some(v.center),
            EntityKind::PdfUnderlay(u) => Some(u.at),
            _ => None,
        };
        if let Some(p) = anchor {
            return inside(p) && self.transform(&Similarity::translation(by), false);
        }
        let shift = |p: &mut P2| -> bool {
            if inside(*p) {
                *p = add(*p, by);
                true
            } else {
                false
            }
        };
        let mut any = false;
        match self {
            EntityKind::Line(l) => {
                any |= shift(&mut l.start);
                any |= shift(&mut l.end);
            }
            // A fitted polyline's frame stretched and fitted again
            // (mitcad#5221).
            EntityKind::Polyline(p) if crate::pedit::fit_of(p).is_some() => {
                any |= crate::pedit::edit_frame(p, |f| {
                    let mut moved = false;
                    for v in &mut f.vertices {
                        moved |= shift(&mut v.at);
                    }
                    moved
                });
            }
            EntityKind::Polyline(p) => {
                for v in &mut p.vertices {
                    any |= shift(&mut v.at);
                }
            }
            EntityKind::Arc(a) => any = stretch_arc(a, inside, by),
            EntityKind::Spline(s) => {
                for p in s.control.iter_mut().chain(s.fit.iter_mut()) {
                    any |= shift(p);
                }
            }
            EntityKind::Leader(l) => {
                for p in &mut l.vertices {
                    any |= shift(p);
                }
            }
            // Moved whole, its frame moves with it; else the frame is
            // fitted to the stretched boundary (mitcad#5316).
            EntityKind::Wipeout(w) => {
                if !w.boundary.is_empty() && w.boundary.iter().all(|p| inside(*p)) {
                    w.map(&|p| add(p, by));
                    any = true;
                } else {
                    for p in &mut w.boundary {
                        any |= shift(p);
                    }
                    if any {
                        w.refit_frame();
                    }
                }
            }
            EntityKind::Solid(s) | EntityKind::Trace(s) => {
                for p in &mut s.corners {
                    any |= shift(p);
                }
            }
            EntityKind::MLine(l) => {
                any |= shift(&mut l.start);
                for v in &mut l.vertices {
                    any |= shift(&mut v.at);
                }
            }
            EntityKind::Hatch(h) => {
                // Straight boundaries' points; a curved edge stays.
                for l in &mut h.loops {
                    match &mut l.boundary {
                        crate::entity::Boundary::Polyline { vertices, .. } => {
                            for v in vertices {
                                any |= shift(&mut v.at);
                            }
                        }
                        crate::entity::Boundary::Edges { edges } => {
                            for edge in edges {
                                if let crate::entity::HatchEdge::Line { start, end } = edge {
                                    any |= shift(start);
                                    any |= shift(end);
                                }
                            }
                        }
                    }
                }
                for p in &mut h.seeds {
                    any |= shift(p);
                }
            }
            EntityKind::Dimension(d) => {
                any = stretch_dimension(d, &shift);
            }
            EntityKind::ArcDimension(d) => {
                any = stretch_dimension(&mut d.dimension, &shift);
                if let Some(p) = d.p17.as_mut() {
                    any |= shift(p);
                }
            }
            EntityKind::MLeader(l) => {
                for branch in &mut l.leaders {
                    any |= shift(&mut branch.landing);
                    for line in &mut branch.lines {
                        for p in line {
                            any |= shift(p);
                        }
                    }
                }
                if let crate::kinds::MLeaderContent::Text { at, .. }
                | crate::kinds::MLeaderContent::Block { at, .. } = &mut l.content
                {
                    any |= shift(at);
                }
            }
            _ => {}
        }
        any
    }
}

/// A dimension's points inside moved; its drawn block and measurement then
/// no longer fit it and are dropped (drawn again from its points).
fn stretch_dimension(d: &mut crate::entity::Dimension, shift: &impl Fn(&mut P2) -> bool) -> bool {
    let mut any = shift(&mut d.definition);
    any |= shift(&mut d.text_at);
    for p in [&mut d.p13, &mut d.p14, &mut d.p15, &mut d.p16]
        .into_iter()
        .flatten()
    {
        any |= shift(p);
    }
    if any {
        d.block = None;
        d.measurement = None;
    }
    any
}

#[cfg(test)]
mod tests;
