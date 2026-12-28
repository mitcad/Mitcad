// SPDX-License-Identifier: MIT
//! Where a click at the pointer lands in a drafting space (mitcad#4738):
//! object snaps (end, middle, centre, node, quadrant, intersection,
//! apparent intersection, extension, insertion, perpendicular, tangent,
//! nearest, parallel, and the origin: mitcad#5932), object snap tracking
//! from acquired points, polar
//! tracking with an increment angle, ortho and the snap grid, as one query
//! over the space's spatial index ([`snap`]).
//!
//! - Only the entities whose extents meet the square of the aperture
//!   around the pointer are looked at, through each chunk's index: nothing
//!   per pointer move walks every entity of the space.
//! - An object snap (running, or typed for the next point:
//!   [`SnapOverride`]) wins over the guides. Of several snaps, a point
//!   within the aperture first (an end or an intersection a little before
//!   the others when about as near), then a perpendicular or tangent foot,
//!   or a centre, on an object under the pointer wherever the point lies,
//!   then an extension or a parallel path, then the nearest point.
//! - Without an object snap: where two tracking paths cross near the
//!   pointer, else the nearest path (polar rays from the base point at the
//!   increment angle, the horizontal and vertical of each acquired point),
//!   ortho holding the point to the axes through the base point, else the
//!   snap grid's nearest point.
//! - Ortho, polar tracking, tracking and the grid follow the user
//!   coordinate system ([`Ucs`]): their angles are counted from its x
//!   axis, the grid starts at its origin.
//! - Acquiring points for tracking (resting the pointer on an object snap
//!   point, [`Tracker`]) and the settings of a drawing ([`SnapSettings`],
//!   kept in its header) are here too, so that the view, MCP and the tests
//!   snap the same way.

use std::f64::consts::{FRAC_PI_2, TAU};

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use crate::command::{SnapOverride, Ucs};
use crate::entity::Entity;
use crate::handle::Handle;
use crate::rect::Rect;
use crate::store::Store;
use crate::tables::Tables;
use crate::units::{AngleFormat, DrawingUnits};

mod guides;
mod points;
mod tracker;

pub use tracker::{DWELL, MAX_ACQUIRED, Tracker};

/// An object snap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SnapKind {
    /// The end of a line, an arc, a polyline segment, an open curve.
    Endpoint,
    /// The middle of a line, an arc or a polyline segment.
    Midpoint,
    /// The centre of a circle, an arc or an ellipse: near it, or with the
    /// pointer on the curve.
    Center,
    /// A point entity.
    Node,
    /// The 0°, 90°, 180° and 270° points of a circle, an arc or an ellipse.
    Quadrant,
    /// Where two entities cross.
    Intersection,
    /// Where two entities would cross extended (lines on, arcs to their
    /// circles).
    ApparentIntersection,
    /// On a line's or an arc's extension past an acquired end.
    Extension,
    /// A block reference's or a text's insertion point.
    Insertion,
    /// The foot of the perpendicular from the base point.
    Perpendicular,
    /// Where a line from the base point touches a circle or an arc.
    Tangent,
    /// The point of an entity nearest the pointer.
    Nearest,
    /// On the path from the base point parallel to an acquired line.
    Parallel,
    /// The origin of the user coordinate system (what `0,0` typed at a
    /// point prompt means), and the world's origin when the user
    /// coordinate system is another (mitcad#5932): with or without an
    /// entity there.
    Origin,
}

impl SnapKind {
    /// Every object snap.
    pub const ALL: [SnapKind; 14] = [
        SnapKind::Endpoint,
        SnapKind::Midpoint,
        SnapKind::Center,
        SnapKind::Node,
        SnapKind::Quadrant,
        SnapKind::Intersection,
        SnapKind::ApparentIntersection,
        SnapKind::Extension,
        SnapKind::Insertion,
        SnapKind::Perpendicular,
        SnapKind::Tangent,
        SnapKind::Nearest,
        SnapKind::Parallel,
        SnapKind::Origin,
    ];

    /// Its name as the hint at the pointer shows it.
    pub fn name(self) -> &'static str {
        match self {
            SnapKind::Endpoint => "Endpoint",
            SnapKind::Midpoint => "Midpoint",
            SnapKind::Center => "Center",
            SnapKind::Node => "Node",
            SnapKind::Quadrant => "Quadrant",
            SnapKind::Intersection => "Intersection",
            SnapKind::ApparentIntersection => "Apparent intersection",
            SnapKind::Extension => "Extension",
            SnapKind::Insertion => "Insertion",
            SnapKind::Perpendicular => "Perpendicular",
            SnapKind::Tangent => "Tangent",
            SnapKind::Nearest => "Nearest",
            SnapKind::Parallel => "Parallel",
            SnapKind::Origin => "Origin",
        }
    }

    /// The object snap an override typed at a point prompt names; None for
    /// `NON` (no object snap) and `TT` (a tracking point).
    pub fn of_override(o: SnapOverride) -> Option<SnapKind> {
        Some(match o {
            SnapOverride::Endpoint => SnapKind::Endpoint,
            SnapOverride::Midpoint => SnapKind::Midpoint,
            SnapOverride::Intersection => SnapKind::Intersection,
            SnapOverride::ApparentIntersection => SnapKind::ApparentIntersection,
            SnapOverride::Extension => SnapKind::Extension,
            SnapOverride::Center => SnapKind::Center,
            SnapOverride::Quadrant => SnapKind::Quadrant,
            SnapOverride::Tangent => SnapKind::Tangent,
            SnapOverride::Perpendicular => SnapKind::Perpendicular,
            SnapOverride::Parallel => SnapKind::Parallel,
            SnapOverride::Node => SnapKind::Node,
            SnapOverride::Insertion => SnapKind::Insertion,
            SnapOverride::Nearest => SnapKind::Nearest,
            SnapOverride::Origin => SnapKind::Origin,
            SnapOverride::None | SnapOverride::Tracking => return None,
        })
    }

    fn bit(self) -> u16 {
        1 << (self as u16)
    }
}

/// A drawing's snap settings (kept in its header, saved with it): which
/// object snaps run, and whether object snap tracking, polar tracking,
/// ortho and the snap grid are on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SnapSettings {
    /// The running object snaps are on.
    pub object_snaps: bool,
    /// The running object snaps.
    pub running: Vec<SnapKind>,
    /// Object snap tracking: acquired points send horizontal and vertical
    /// paths.
    pub tracking: bool,
    /// Polar tracking: rays from the base point at every multiple of
    /// `polar_angle`.
    pub polar: bool,
    /// The polar increment angle, radians, from the user coordinate
    /// system's x axis.
    pub polar_angle: f64,
    /// Ortho: a point is held to the axes through the base point.
    pub ortho: bool,
    /// Snap to the grid where no other snap holds.
    pub grid_snap: bool,
    /// The grid's spacing along the user coordinate system's x and y, in
    /// the space's unit.
    pub grid: [f64; 2],
    /// `PDFOSNAP` (mitcad#5219): the object snaps find the geometry of the
    /// PDF underlays' pages.
    pub underlay_snaps: bool,
}

impl Default for SnapSettings {
    /// A new drawing's: Endpoint, Center, Intersection, Extension and
    /// Origin (mitcad#5932) running, tracking and polar tracking at 90°
    /// on, ortho and the grid off, the grid 10 units. A drawing saved with
    /// settings of its own keeps its running list.
    fn default() -> Self {
        SnapSettings {
            object_snaps: true,
            running: vec![
                SnapKind::Endpoint,
                SnapKind::Center,
                SnapKind::Intersection,
                SnapKind::Extension,
                SnapKind::Origin,
            ],
            tracking: true,
            polar: true,
            polar_angle: FRAC_PI_2,
            ortho: false,
            grid_snap: false,
            grid: [10.0, 10.0],
            underlay_snaps: true,
        }
    }
}

impl SnapSettings {
    /// Whether these are a new drawing's (left out of the saved header).
    pub fn is_default(&self) -> bool {
        *self == SnapSettings::default()
    }

    /// Why the settings cannot be taken, in words.
    pub fn check(&self) -> Result<(), String> {
        if !(self.polar_angle.is_finite() && self.polar_angle > 1e-6 && self.polar_angle <= TAU) {
            return Err("The polar angle is above 0° and at most 360°.".to_string());
        }
        if !self.grid.iter().all(|g| g.is_finite() && *g > 0.0) {
            return Err("The grid spacing is a length above 0.".to_string());
        }
        Ok(())
    }
}

/// A tracking point: an object snap point the pointer rested on, or a
/// temporary tracking point typed (`TT`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Acquired {
    pub at: P2,
    /// The object snap it was acquired at; None for a temporary tracking
    /// point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub snap: Option<SnapKind>,
    /// The line or arc it lies on: an end's extension, a line's direction
    /// for Parallel.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on: Option<OnCurve>,
}

impl Acquired {
    /// A temporary tracking point.
    pub fn temporary(at: P2) -> Acquired {
        Acquired {
            at,
            snap: None,
            on: None,
        }
    }

    /// Whether it sends horizontal and vertical tracking paths (a point on
    /// a line acquired for Parallel sends none).
    fn tracks(&self) -> bool {
        !matches!(self.snap, Some(SnapKind::Parallel | SnapKind::Nearest))
    }
}

/// The line or arc a snap point lies on.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OnCurve {
    Line {
        a: P2,
        b: P2,
    },
    /// Counter-clockwise from `start` to `end` (angles, `end` after
    /// `start`).
    Arc {
        center: P2,
        radius: f64,
        start: f64,
        end: f64,
    },
}

/// What holds a point that is no object snap.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Guide {
    /// On a polar tracking ray from the base point.
    Polar,
    /// On an axis through the base point (ortho).
    Ortho,
    /// On a tracking path of an acquired point, or where two paths cross.
    Tracking,
    /// A point of the snap grid.
    Grid,
}

/// A line the view draws for a guide or an extension: from where it
/// starts (a base or acquired point) through the snapped point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct GuideLine {
    pub from: P2,
    pub to: P2,
}

/// What the snap query asks: the pointer and what snaps it.
#[derive(Clone, Debug)]
pub struct SnapAsk<'a> {
    /// The pointer, in the space's coordinates.
    pub cursor: P2,
    /// How far from the pointer an object snap reaches, in the space's
    /// unit (the view's aperture in pixels over its scale).
    pub aperture: f64,
    /// The point the step measures from (the rubber band's start): the
    /// origin of polar tracking and ortho, perpendicular and tangent from
    /// it.
    pub base: Option<P2>,
    /// An object snap override typed for the next point: that snap alone
    /// (`NON`: none).
    pub only: Option<SnapOverride>,
    /// The tracking points.
    pub acquired: &'a [Acquired],
    /// The user coordinate system of ortho, polar tracking, tracking and
    /// the grid.
    pub ucs: Ucs,
    pub settings: &'a SnapSettings,
}

/// Where the pointer snaps.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Snapped {
    /// The point a click there gives.
    pub point: P2,
    /// The object snap, if one holds.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub snap: Option<SnapKind>,
    /// The guide that holds it, if no object snap does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub guide: Option<Guide>,
    /// The entities the point lies on.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub entities: Vec<Handle>,
    /// The tracking, polar, ortho, extension and parallel lines to draw.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<GuideLine>,
    /// A guide's length from its start (the base or acquired point).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub distance: Option<f64>,
    /// A guide's direction, radians counter-clockwise from the world's x
    /// axis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub angle: Option<f64>,
    /// The line or arc an object snap point lies on (what acquiring it
    /// keeps).
    #[serde(skip)]
    pub on: Option<OnCurve>,
    /// How many entities the query looked at (the scale tests).
    #[serde(skip)]
    pub looked_at: usize,
}

impl Snapped {
    /// The pointer itself: nothing snaps.
    pub fn free(at: P2) -> Snapped {
        Snapped {
            point: at,
            snap: None,
            guide: None,
            entities: Vec::new(),
            lines: Vec::new(),
            distance: None,
            angle: None,
            on: None,
            looked_at: 0,
        }
    }

    /// The hint at the pointer, in the drawing's formats, the angle from
    /// the user coordinate system's x axis: the object snap's name
    /// (`Endpoint`), a guide's with its length and angle (`Polar: 25 <
    /// 45°`), `Tracking` where two paths cross, `Grid`; empty when nothing
    /// snaps.
    pub fn hint(&self, units: &DrawingUnits, ucs: Ucs) -> String {
        if let Some(kind) = self.snap {
            return kind.name().to_string();
        }
        let name = match self.guide {
            None => return String::new(),
            Some(Guide::Grid) => return "Grid".to_string(),
            Some(Guide::Polar) => "Polar",
            Some(Guide::Ortho) => "Ortho",
            Some(Guide::Tracking) => "Tracking",
        };
        match (self.distance, self.angle) {
            (Some(d), Some(a)) => {
                let mut angle = units.show_angle(a - ucs.angle);
                if units.angle_format == AngleFormat::Degrees {
                    angle.push('°');
                }
                format!("{name}: {} < {angle}", units.show_length(d))
            }
            _ => name.to_string(),
        }
    }
}

/// The object snaps that hold for a query: the override's alone, else the
/// running ones while they are on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Kinds(u16);

impl Kinds {
    fn of(ask: &SnapAsk<'_>) -> Kinds {
        match ask.only {
            Some(SnapOverride::None) => Kinds(0),
            Some(o) => match SnapKind::of_override(o) {
                Some(kind) => Kinds(kind.bit()),
                // A tracking point (`TT`) is clicked with the running
                // snaps.
                None => Kinds::running(ask.settings),
            },
            None => Kinds::running(ask.settings),
        }
    }

    fn running(settings: &SnapSettings) -> Kinds {
        if !settings.object_snaps {
            return Kinds(0);
        }
        Kinds(settings.running.iter().fold(0, |bits, k| bits | k.bit()))
    }

    pub(crate) fn has(self, kind: SnapKind) -> bool {
        self.0 & kind.bit() != 0
    }

    fn any(self) -> bool {
        self.0 != 0
    }
}

/// Where the pointer snaps in a space: the object snap that holds, else
/// a guide's point, else the pointer itself. Looks only at the entities
/// the index finds near the pointer.
/// Invisible entities are passed over.
pub fn snap(store: &Store<Entity>, ask: &SnapAsk<'_>) -> Snapped {
    snap_with(store, None, ask)
}

/// Where the pointer snaps in a space of a drawing with these tables: as
/// [`snap`], and on the entities of the block references near the pointer
/// too, placed where the references show them (mitcad#4747), each found
/// through its block's own index. Only on what is drawn (mitcad#6468): not
/// on an entity that is invisible or whose layer is off or frozen, in a
/// block too, nor on the reference a block is edited in place through.
pub fn snap_in(tables: &Tables, store: &Store<Entity>, ask: &SnapAsk<'_>) -> Snapped {
    snap_in_viewport(tables, &[], store, ask)
}

/// [`snap_in`] through a model space viewport that freezes the layers
/// `frozen`: what it does not draw is not snapped to (mitcad#6468).
pub fn snap_in_viewport(
    tables: &Tables,
    frozen: &[Handle],
    store: &Store<Entity>,
    ask: &SnapAsk<'_>,
) -> Snapped {
    let shown = points::Shown {
        tables,
        frozen,
        except: &[],
    };
    snap_with(store, Some(shown), ask)
}

/// [`snap_in`] passing over the entities `except` of the space
/// (mitcad#7453): what a drag moves does not snap to where it was.
pub fn snap_in_except(
    tables: &Tables,
    except: &[Handle],
    store: &Store<Entity>,
    ask: &SnapAsk<'_>,
) -> Snapped {
    let shown = points::Shown {
        tables,
        frozen: &[],
        except,
    };
    snap_with(store, Some(shown), ask)
}

fn snap_with(
    store: &Store<Entity>,
    shown: Option<points::Shown<'_>>,
    ask: &SnapAsk<'_>,
) -> Snapped {
    let aperture = if ask.aperture.is_finite() {
        ask.aperture.max(0.0)
    } else {
        0.0
    };
    let kinds = Kinds::of(ask);
    let mut looked_at = 0;
    if kinds.any() && ask.cursor.iter().all(|v| v.is_finite()) {
        let near = Rect::around(ask.cursor, aperture);
        let found = points::object_snap(store, shown, ask, kinds, aperture, &near, &mut looked_at);
        if let Some(mut s) = found {
            s.looked_at = looked_at;
            return s;
        }
    }
    let mut s = guides::guide(ask, aperture).unwrap_or_else(|| Snapped::free(ask.cursor));
    s.looked_at = looked_at;
    s
}

#[cfg(test)]
mod tests;
