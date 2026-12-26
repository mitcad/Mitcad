// SPDX-License-Identifier: MIT
//! The lines, arcs and circles a view of the model space shows, each with
//! what finds it again (mitcad#6831: a drawing sketch on a model space view
//! projects them and follows them).
//!
//! - What counts: a line, an arc, a circle and each segment of a polyline,
//!   those of the blocks its references show too (nested ones up to the
//!   renderer's depth, each copy of an arrayed one). Texts, hatches,
//!   dimensions, ellipses, splines and construction lines are none, nor is
//!   a circle or an arc a reference scaled unequally shows as an ellipse.
//! - What finds it again ([`DraftedItem`]): its handle, a polyline's
//!   segment by its number, and the references it is seen through, from the
//!   model space's own inwards. So it is found where it is now when it, or
//!   a reference to its block, was moved, scaled or turned.
//! - What is shown ([`CurveView`]): what is drawn in the view's window: not
//!   on a layer that is off, frozen, or frozen in the view, not invisible,
//!   and not where a clipped reference leaves it out. A curve the window
//!   cuts is given whole: its true length is the drafting's.

use std::f64::consts::TAU;

use mitcad_geom2d::geometry::{Curve2, P2, angle_after};
use serde::{Deserialize, Serialize};

use crate::entity::{Entity, EntityKind, Insert};
use crate::handle::Handle;
use crate::layers::shown_layer;
use crate::outline::bulge_curves;
use crate::rect::{Rect, curve_touches_rect, segment_touches_rect};
use crate::render::MAX_DEPTH;
use crate::store::Store;
use crate::tables::Tables;
use crate::transform::Placement;
use crate::xref::clip::Region;

/// The most copies of an arrayed reference looked into, as the snaps do.
const MAX_COPIES: u64 = 4096;

fn is_zero(value: &u32) -> bool {
    *value == 0
}

/// A block reference a drafted item is seen through: its handle and, of an
/// arrayed one, the copy.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReferenceCopy {
    pub reference: Handle,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub column: u32,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub row: u32,
}

/// A drafted line, arc, circle or polyline segment of a model space.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DraftedItem {
    /// The entity, of the model space or of a block.
    pub entity: Handle,
    /// A polyline's segment, from 0; none for any other entity.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub segment: Option<u32>,
    /// The references it is seen through, the model space's own first;
    /// none for an entity of the model space.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<ReferenceCopy>,
}

/// A view of a model space: its window, in the drawing's unit, and the
/// layers it freezes.
#[derive(Clone, Copy)]
pub struct CurveView<'a> {
    pub tables: &'a Tables,
    pub model: &'a Store<Entity>,
    pub frozen: &'a [Handle],
    pub window: Rect,
}

/// The lines, arcs and circles of an entity, a polyline's with their
/// numbers; those without a length left out.
fn curves_of(kind: &EntityKind) -> Vec<(Option<u32>, Curve2)> {
    let sized = |c: &Curve2| match c {
        Curve2::Line { a, b } => a != b,
        Curve2::Circle { radius, .. } | Curve2::Arc { radius, .. } => {
            radius.is_finite() && *radius > 0.0
        }
        _ => false,
    };
    let curves: Vec<(Option<u32>, Curve2)> = match kind {
        EntityKind::Line(l) => vec![(
            None,
            Curve2::Line {
                a: l.start,
                b: l.end,
            },
        )],
        EntityKind::Circle(c) => vec![(
            None,
            Curve2::Circle {
                center: c.center,
                radius: c.radius,
                start: 0.0,
            },
        )],
        EntityKind::Arc(a) => {
            let end = angle_after(a.start_angle, a.end_angle);
            // One that runs all the way round has no ends: a circle.
            let curve = if end - a.start_angle >= TAU - 1e-9 {
                Curve2::Circle {
                    center: a.center,
                    radius: a.radius,
                    start: 0.0,
                }
            } else {
                Curve2::Arc {
                    center: a.center,
                    radius: a.radius,
                    start: a.start_angle,
                    end,
                }
            };
            vec![(None, curve)]
        }
        EntityKind::Polyline(p) => (0..)
            .map(Some)
            .zip(bulge_curves(&p.vertices, p.closed))
            .collect(),
        _ => Vec::new(),
    };
    curves.into_iter().filter(|(_, c)| sized(c)).collect()
}

/// A curve placed by a reference; None for a circle or an arc that a
/// reference scaled unequally shows as an ellipse.
fn placed(curve: &Curve2, m: &Placement) -> Option<Curve2> {
    if *m == Placement::IDENTITY {
        return Some(curve.clone());
    }
    match curve {
        Curve2::Line { a, b } => Some(Curve2::Line {
            a: m.apply(*a),
            b: m.apply(*b),
        }),
        Curve2::Circle { center, radius, .. } => Some(Curve2::Circle {
            center: m.apply(*center),
            radius: radius * m.conformal()?.scale,
            start: 0.0,
        }),
        Curve2::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let shape = m.conformal()?;
            // Counter-clockwise from its start to its end: a mirror swaps
            // the two.
            let from = m.angle(if shape.mirrored { *end } else { *start });
            Some(Curve2::Arc {
                center: m.apply(*center),
                radius: radius * shape.scale,
                start: from,
                end: from + (end - start),
            })
        }
        _ => None,
    }
}

/// Whether a curve shows in `within`, the clipped references it is seen
/// through (`regions`) leaving it out nowhere there.
fn shows(curve: &Curve2, regions: &[Region], within: &Rect) -> bool {
    if !curve_touches_rect(curve, within) {
        return false;
    }
    if regions.is_empty() {
        return true;
    }
    let (t0, t1) = curve.domain();
    let mut pieces: Vec<Vec<P2>> = vec![curve.sample(t0, t1)];
    for region in regions {
        pieces = pieces.iter().flat_map(|p| region.cut_polyline(p)).collect();
    }
    pieces
        .iter()
        .flat_map(|p| p.windows(2))
        .any(|w| segment_touches_rect(w[0], w[1], within))
}

/// The view's curves gathered: through the space's and the blocks' own
/// indexes, in draw order.
struct Walk<'a> {
    view: CurveView<'a>,
    within: Rect,
    most: usize,
    regions: Vec<Region>,
    references: Vec<ReferenceCopy>,
    out: Vec<(DraftedItem, Curve2)>,
}

impl Walk<'_> {
    fn full(&self) -> bool {
        self.out.len() >= self.most
    }

    /// An entity seen through the reference whose layer is `through` (none
    /// for one of the model space), placed by `m`.
    fn entity(&mut self, e: &Entity, through: Option<Handle>, m: &Placement) {
        let Some(layer) = shown_layer(&e.common, self.view.tables, through, self.view.frozen)
        else {
            return;
        };
        if let EntityKind::Insert(insert) = &e.kind {
            self.reference(e, insert, layer, m);
            return;
        }
        for (segment, curve) in curves_of(&e.kind) {
            if self.full() {
                return;
            }
            if let Some(curve) = placed(&curve, m)
                && shows(&curve, &self.regions, &self.within)
            {
                self.out.push((
                    DraftedItem {
                        entity: e.handle,
                        segment,
                        references: self.references.clone(),
                    },
                    curve,
                ));
            }
        }
    }

    /// The entities of a reference's block, each of its copies.
    fn reference(&mut self, e: &Entity, insert: &Insert, layer: Handle, outer: &Placement) {
        if self.references.len() >= MAX_DEPTH {
            return;
        }
        let tables = self.view.tables;
        let Some(def) = tables.blocks.get(insert.block) else {
            return;
        };
        let Some(bounds) = def.entities.bounds() else {
            return;
        };
        let (columns, rows) = (insert.columns.max(1), insert.rows.max(1));
        if u64::from(columns) * u64::from(rows) > MAX_COPIES {
            return;
        }
        for column in 0..columns {
            for row in 0..rows {
                if self.full() {
                    return;
                }
                let m = Placement::of_insert(insert, def.base, column, row).then(outer);
                let Some(local) = m.inverse().and_then(|back| {
                    Rect::of_points(self.within.corners().into_iter().map(|p| back.apply(p)))
                }) else {
                    continue;
                };
                if !local.intersects(&bounds) {
                    continue;
                }
                let region = e
                    .common
                    .xclip
                    .as_deref()
                    .and_then(|clip| Region::of(clip, |p| m.apply(p)));
                let cut = region.is_some();
                self.regions.extend(region);
                self.references.push(ReferenceCopy {
                    reference: e.handle,
                    column,
                    row,
                });
                for chunk in &def.entities.view(&local, 0.0).chunks {
                    for inner in &chunk.entities {
                        self.entity(inner, Some(layer), &m);
                    }
                }
                self.references.pop();
                if cut {
                    self.regions.pop();
                }
            }
        }
    }
}

impl CurveView<'_> {
    /// The window, a hair wider: a curve on its side shows.
    fn shown_window(&self) -> Rect {
        let size = self.window.size().max(1.0);
        self.window.inflate(1e-9 * size)
    }

    /// The curves the view shows in `within` of its window, in draw order,
    /// at most `most` of them; the one a block is edited in place through
    /// shows none.
    pub fn curves(&self, within: &Rect, most: usize) -> Vec<(DraftedItem, Curve2)> {
        let Some(within) = self.shown_window().intersection(within) else {
            return Vec::new();
        };
        let mut walk = Walk {
            view: *self,
            within,
            most,
            regions: Vec::new(),
            references: Vec::new(),
            out: Vec::new(),
        };
        let edited = self.tables.block_edit.as_ref().and_then(|b| b.reference);
        for chunk in &self.model.view(&within, 0.0).chunks {
            for e in &chunk.entities {
                if edited != Some(e.handle) {
                    walk.entity(e, None, &Placement::IDENTITY);
                }
            }
        }
        walk.out
    }

    /// The curve nearest a point of the model space, within `reach` of it.
    pub fn nearest(&self, p: P2, reach: f64) -> Option<(DraftedItem, Curve2)> {
        if !(p.iter().all(|v| v.is_finite()) && reach.is_finite() && reach > 0.0) {
            return None;
        }
        self.curves(&Rect::around(p, reach), usize::MAX)
            .into_iter()
            .map(|(item, curve)| (curve.closest(p).1, item, curve))
            .filter(|(d, _, _)| *d <= reach)
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, item, curve)| (item, curve))
    }

    /// Where the view shows an item now; refused in words when it is gone,
    /// no line, arc or circle any more, or not shown.
    pub fn curve(&self, item: &DraftedItem) -> Result<Curve2, String> {
        let gone = || "the drafted item is gone".to_owned();
        let hidden = || "the drafted item's layer is not shown in the view".to_owned();
        let mut store = self.model;
        let mut m = Placement::IDENTITY;
        let mut through = None;
        let mut regions: Vec<Region> = Vec::new();
        for copy in &item.references {
            let e = store.get(copy.reference).ok_or_else(gone)?;
            let EntityKind::Insert(insert) = &e.kind else {
                return Err(gone());
            };
            if copy.column >= insert.columns.max(1) || copy.row >= insert.rows.max(1) {
                return Err(gone());
            }
            let layer =
                shown_layer(&e.common, self.tables, through, self.frozen).ok_or_else(hidden)?;
            let def = self.tables.blocks.get(insert.block).ok_or_else(gone)?;
            m = Placement::of_insert(insert, def.base, copy.column, copy.row).then(&m);
            regions.extend(
                e.common
                    .xclip
                    .as_deref()
                    .and_then(|clip| Region::of(clip, |p| m.apply(p))),
            );
            through = Some(layer);
            store = &def.entities;
        }
        let e = store.get(item.entity).ok_or_else(gone)?;
        shown_layer(&e.common, self.tables, through, self.frozen).ok_or_else(hidden)?;
        let curve = curves_of(&e.kind)
            .into_iter()
            .find(|(segment, _)| *segment == item.segment)
            .and_then(|(_, curve)| placed(&curve, &m))
            .ok_or_else(|| "the drafted item is no line, arc or circle there".to_owned())?;
        if !shows(&curve, &regions, &self.shown_window()) {
            return Err("the drafted item lies outside what the view shows".to_owned());
        }
        Ok(curve)
    }
}

#[cfg(test)]
mod tests;
