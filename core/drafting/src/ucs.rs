// SPDX-License-Identifier: MIT
//! User coordinate systems of 2D drafting (mitcad#4902): an origin and an
//! angle in a space's coordinates ([`Ucs`], the command line's since
//! mitcad#4735), the current one of each place a command runs in
//! ([`UcsPlace`]: the model space, each sheet's paper space, each model
//! space viewport) with the ones before it for Previous ([`UcsState`],
//! kept in the drawing's header), the named ones saved with the drawing
//! (DXF's `UCS` table, [`NamedUcs`] in [`crate::Tables::ucss`]), the UCS
//! icon's setting, and the UCS an entity gives ([`ucs_of_entity`]).
//!
//! Typed coordinates are read in the current UCS of the place a command
//! runs in, `*` before them in the world's ([`crate::command::read_typed_in`]);
//! ortho, polar tracking, tracking and the grid follow it
//! ([`crate::snap::SnapAsk::ucs`]). The commands `ucs` and `ucs_icon`
//! ([`crate::command`]) change them.
//!
//! DXF: a 2D UCS lies in the drawing's plane, its x axis turned by its
//! angle and its y axis a quarter turn further. A named UCS of a file that
//! is tilted out of the plane is kept raw; the model space's current one
//! is the header's `$UCSORG`, `$UCSXDIR`, `$UCSYDIR` and `$UCSNAME`
//! ([`UcsState::read_header_var`], [`UcsState::header_vars`]). A paper
//! space's and a viewport's are written with their layouts and viewports
//! (mitcad#4748).

use std::collections::BTreeMap;
use std::f64::consts::{PI, TAU};

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use crate::command::Ucs;
use crate::entity::{Entity, EntityKind, is_default, is_true, yes};
use crate::handle::Handle;
use crate::header::HeaderVar;
use crate::raw::{Attached, RawGroup};
use crate::space::{Drafting, SpaceId};
use crate::tables::TableEntry;

/// How many earlier UCSs Previous goes back through, per place.
pub const PREVIOUS_KEPT: usize = 10;

/// How near to the plane an axis of a file's UCS must lie to be read as a
/// 2D one: its z over its length.
const PLANAR: f64 = 1e-9;

/// How near a file's y axis must be to its x axis turned a quarter
/// counter-clockwise, both of length one.
const SQUARE: f64 = 1e-6;

/// An angle in (-π, π]; one a rounding away from 0 (a whole turn) is 0.
pub fn normal_angle(angle: f64) -> f64 {
    if !angle.is_finite() {
        return 0.0;
    }
    let a = angle.rem_euclid(TAU);
    let a = if a > PI { a - TAU } else { a };
    if a.abs() < 1e-15 { 0.0 } else { a }
}

fn sub(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

fn dist(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

impl Ucs {
    /// A UCS of this origin and angle (the angle in (-π, π]).
    pub fn new(origin: P2, angle: f64) -> Ucs {
        Ucs {
            origin,
            angle: normal_angle(angle),
        }
    }

    /// Whether it is the world's coordinates.
    pub fn is_world(&self) -> bool {
        self.origin == [0.0, 0.0] && normal_angle(self.angle) == 0.0
    }

    /// Its x axis, a unit vector in the world's coordinates.
    pub fn x_axis(&self) -> P2 {
        let (s, c) = self.angle.sin_cos();
        [c, s]
    }

    /// Its y axis, a unit vector in the world's coordinates.
    pub fn y_axis(&self) -> P2 {
        let (s, c) = self.angle.sin_cos();
        [-s, c]
    }

    /// An offset in the world's coordinates as its own.
    pub fn offset_from_world(&self, d: P2) -> P2 {
        let (s, c) = self.angle.sin_cos();
        [d[0] * c + d[1] * s, -d[0] * s + d[1] * c]
    }

    /// A point in the world's coordinates as its own.
    pub fn point_from_world(&self, p: P2) -> P2 {
        self.offset_from_world(sub(p, self.origin))
    }

    /// The UCS whose origin is `origin` and whose x axis goes through
    /// `on_x` (two points); None when they are one point.
    pub fn through(origin: P2, on_x: P2) -> Option<Ucs> {
        let d = sub(on_x, origin);
        if !(d[0].is_finite() && d[1].is_finite()) || d[0].hypot(d[1]) <= 0.0 {
            return None;
        }
        Some(Ucs::new(origin, d[1].atan2(d[0])))
    }

    /// It with another origin, its axes kept.
    pub fn moved_to(self, origin: P2) -> Ucs {
        Ucs::new(origin, self.angle)
    }

    /// It turned about its origin by `by` (radians counter-clockwise).
    pub fn turned(self, by: f64) -> Ucs {
        Ucs::new(self.origin, self.angle + by)
    }

    /// Whether two UCSs are the same within rounding.
    pub fn same_as(&self, other: &Ucs) -> bool {
        let scale = 1.0 + self.origin[0].abs().max(self.origin[1].abs());
        dist(self.origin, other.origin) <= 1e-12 * scale
            && normal_angle(self.angle - other.angle).abs() <= 1e-12
    }
}

/// A named UCS: an entry of DXF's `UCS` table, saved with the drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct NamedUcs {
    /// DXF 5.
    pub handle: Handle,
    /// DXF 2.
    pub name: String,
    /// Its origin and angle (DXF 10, 20 and the x axis 11, 21; the y axis
    /// 12, 22 a quarter turn on).
    pub ucs: Ucs,
    /// The record's other groups as the file has them (its flags 70, the
    /// orthographic settings 79, 146, 346, 71 and 13 to 33), for the
    /// writer (mitcad#4748).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<RawGroup>,
    #[serde(flatten)]
    pub attached: Attached,
}

impl TableEntry for NamedUcs {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn name(&self) -> &str {
        &self.name
    }
}

/// A number of a DXF group as written: as Rust writes it, which reads
/// back to the same value.
fn number(v: f64) -> String {
    v.to_string()
}

impl NamedUcs {
    /// A named UCS read from a `UCS` table record's groups (without its
    /// handle and what it carries for other applications); None when it
    /// is no 2D one (its origin or an axis out of the plane, a y axis not
    /// a quarter turn on from its x axis, no x axis).
    pub fn from_dxf(handle: Handle, attached: Attached, rest: &[RawGroup]) -> Option<NamedUcs> {
        let value = |code: i32| -> Option<f64> {
            rest.iter()
                .find(|g| g.0 == code)
                .and_then(|g| g.1.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite())
        };
        let name = rest
            .iter()
            .find(|g| g.0 == 2)
            .map(|g| g.1.trim().to_string())
            .filter(|n| !n.is_empty())?;
        if value(30).is_some_and(|z| z != 0.0) {
            return None;
        }
        let origin = [value(10).unwrap_or(0.0), value(20).unwrap_or(0.0)];
        let x = [value(11)?, value(21)?, value(31).unwrap_or(0.0)];
        let y = [
            value(12).unwrap_or(-x[1]),
            value(22).unwrap_or(x[0]),
            value(32).unwrap_or(0.0),
        ];
        let ucs = planar_ucs(origin, x, y)?;
        let groups = rest
            .iter()
            .filter(|g| !matches!(g.0, 100 | 2 | 10 | 20 | 30 | 11 | 21 | 31 | 12 | 22 | 32))
            .cloned()
            .collect();
        Some(NamedUcs {
            handle,
            name,
            ucs,
            groups,
            attached,
        })
    }

    /// The record's groups as DXF writes them, after its handle and
    /// owner: its subclass markers, name, flags (as read, else none),
    /// origin and axes, then the other groups it was read with.
    pub fn dxf_groups(&self) -> Vec<RawGroup> {
        let (x, y) = (self.ucs.x_axis(), self.ucs.y_axis());
        let flags = self.groups.iter().find(|g| g.0 == 70);
        let mut out = vec![
            RawGroup::new(100, "AcDbSymbolTableRecord"),
            RawGroup::new(100, "AcDbUCSTableRecord"),
            RawGroup::new(2, self.name.clone()),
            flags.cloned().unwrap_or_else(|| RawGroup::new(70, "0")),
        ];
        let o = self.ucs.origin;
        for (code, v) in [(10, o[0]), (20, o[1]), (30, 0.0)] {
            out.push(RawGroup::new(code, number(v)));
        }
        for (code, v) in [(11, x[0]), (21, x[1]), (31, 0.0)] {
            out.push(RawGroup::new(code, number(v)));
        }
        for (code, v) in [(12, y[0]), (22, y[1]), (32, 0.0)] {
            out.push(RawGroup::new(code, number(v)));
        }
        out.extend(self.groups.iter().filter(|g| g.0 != 70).cloned());
        out
    }
}

/// A 2D UCS from a file's origin and axes; None when an axis leaves the
/// plane or the y axis is not the x axis turned a quarter counter-clockwise.
pub(crate) fn planar_ucs(origin: P2, x: [f64; 3], y: [f64; 3]) -> Option<Ucs> {
    let lx = (x[0] * x[0] + x[1] * x[1] + x[2] * x[2]).sqrt();
    let ly = (y[0] * y[0] + y[1] * y[1] + y[2] * y[2]).sqrt();
    if !(lx.is_finite() && ly.is_finite() && lx > 0.0 && ly > 0.0) {
        return None;
    }
    if x[2].abs() / lx > PLANAR || y[2].abs() / ly > PLANAR {
        return None;
    }
    let (xu, yu) = ([x[0] / lx, x[1] / lx], [y[0] / ly, y[1] / ly]);
    // y is x turned a quarter counter-clockwise: (-x1, x0).
    if (yu[0] + xu[1]).abs() > SQUARE || (yu[1] - xu[0]).abs() > SQUARE {
        return None;
    }
    Some(Ucs::new(origin, xu[1].atan2(xu[0])))
}

/// Whether a text can be a named UCS's name: DXF's table names (no `<`,
/// `>`, `/`, `\`, `"`, `:`, `;`, `?`, `*`, `|`, `,`, `=` or backquote, at
/// most 255 letters).
pub fn check_ucs_name(name: &str) -> Result<&str, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Type a name for the UCS.".to_string());
    }
    if name.chars().count() > 255 {
        return Err("A UCS's name has at most 255 letters.".to_string());
    }
    if let Some(c) = name.chars().find(|c| "<>/\\\":;?*|,=`".contains(*c)) {
        return Err(format!("A UCS's name cannot have “{c}” in it."));
    }
    Ok(name)
}

/// Where a command runs, as far as its UCS goes: the model space, a
/// sheet's paper space (by its key) or a model space viewport (by its
/// view's id; its model space in that viewport's UCS).
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum UcsPlace {
    Model,
    Paper(String),
    Viewport(u32),
}

impl UcsPlace {
    /// The place of a space, or of a model space viewport when one is
    /// given (it shows the model space).
    pub fn of(space: &SpaceId, viewport: Option<u32>) -> UcsPlace {
        match (space, viewport) {
            (SpaceId::Model, Some(id)) => UcsPlace::Viewport(id),
            (SpaceId::Model, None) => UcsPlace::Model,
            (SpaceId::Paper(key), _) => UcsPlace::Paper(key.clone()),
        }
    }
}

/// A UCS as set: its origin and angle and the named UCS it was set from
/// (DXF `$UCSNAME`; empty when unnamed or the world).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UcsSet {
    #[serde(default, skip_serializing_if = "Ucs::is_world")]
    pub ucs: Ucs,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub name: String,
}

impl UcsSet {
    /// An unnamed UCS.
    pub fn unnamed(ucs: Ucs) -> UcsSet {
        UcsSet {
            ucs,
            name: String::new(),
        }
    }

    /// The world's coordinates.
    pub fn world() -> UcsSet {
        UcsSet::default()
    }

    fn same_as(&self, other: &UcsSet) -> bool {
        self.ucs.same_as(&other.ucs) && self.name == other.name
    }
}

/// The UCS of a place: the current one and those before it, latest last.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PlaceUcs {
    #[serde(flatten)]
    pub current: UcsSet,
    /// The UCSs before each change, latest last, at most
    /// [`PREVIOUS_KEPT`] (Previous goes back through them).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub previous: Vec<UcsSet>,
}

impl PlaceUcs {
    pub fn is_default(&self) -> bool {
        *self == PlaceUcs::default()
    }
}

/// How the UCS icon is shown (DXF's `UCSICON` setting): at all, and at the
/// UCS's origin when the origin is in the view (else in the view's lower
/// left corner).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UcsIcon {
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub shown: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub at_origin: bool,
}

impl Default for UcsIcon {
    fn default() -> Self {
        UcsIcon {
            shown: true,
            at_origin: true,
        }
    }
}

/// The current UCS of each place of a drawing and the UCS icon's setting,
/// kept in its header ([`crate::Header::ucs`]). A place without an entry
/// is in the world's coordinates.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UcsState {
    /// The model space's (on the Model tab).
    #[serde(default, skip_serializing_if = "PlaceUcs::is_default")]
    pub model: PlaceUcs,
    /// Each sheet's paper space's, by its key.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub papers: BTreeMap<String, PlaceUcs>,
    /// Each model space viewport's, by its view's id.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub viewports: BTreeMap<u32, PlaceUcs>,
    #[serde(default, skip_serializing_if = "is_default")]
    pub icon: UcsIcon,
}

/// The header variables of the model space's current UCS.
pub const UCS_HEADER_VARS: [&str; 4] = ["$UCSNAME", "$UCSORG", "$UCSXDIR", "$UCSYDIR"];

impl UcsState {
    pub fn is_default(&self) -> bool {
        *self == UcsState::default()
    }

    /// A place's UCS and those before it; None for a place in the world's
    /// coordinates with nothing before.
    pub fn place(&self, place: &UcsPlace) -> Option<&PlaceUcs> {
        match place {
            UcsPlace::Model => Some(&self.model),
            UcsPlace::Paper(key) => self.papers.get(key),
            UcsPlace::Viewport(id) => self.viewports.get(id),
        }
    }

    fn place_mut(&mut self, place: &UcsPlace) -> &mut PlaceUcs {
        match place {
            UcsPlace::Model => &mut self.model,
            UcsPlace::Paper(key) => self.papers.entry(key.clone()).or_default(),
            UcsPlace::Viewport(id) => self.viewports.entry(*id).or_default(),
        }
    }

    /// Drops a place's entry when it holds nothing.
    fn tidy(&mut self, place: &UcsPlace) {
        match place {
            UcsPlace::Model => {}
            UcsPlace::Paper(key) => {
                if self.papers.get(key).is_some_and(PlaceUcs::is_default) {
                    self.papers.remove(key);
                }
            }
            UcsPlace::Viewport(id) => {
                if self.viewports.get(id).is_some_and(PlaceUcs::is_default) {
                    self.viewports.remove(id);
                }
            }
        }
    }

    /// A place's current UCS as set.
    pub fn current_set(&self, place: &UcsPlace) -> UcsSet {
        self.place(place)
            .map(|p| p.current.clone())
            .unwrap_or_default()
    }

    /// A place's current UCS.
    pub fn current(&self, place: &UcsPlace) -> Ucs {
        self.place(place).map(|p| p.current.ucs).unwrap_or_default()
    }

    /// How many earlier UCSs a place's Previous can go back through.
    pub fn previous_count(&self, place: &UcsPlace) -> usize {
        self.place(place).map_or(0, |p| p.previous.len())
    }

    /// Makes `set` a place's current UCS, the one before kept for
    /// Previous; nothing changes when it is the current one already.
    pub fn set(&mut self, place: &UcsPlace, set: UcsSet) {
        let p = self.place_mut(place);
        if p.current.same_as(&set) {
            self.tidy(place);
            return;
        }
        let before = std::mem::replace(&mut p.current, set);
        p.previous.push(before);
        if p.previous.len() > PREVIOUS_KEPT {
            let extra = p.previous.len() - PREVIOUS_KEPT;
            p.previous.drain(..extra);
        }
        self.tidy(place);
    }

    /// Names a place's current UCS (it was saved under that name), its
    /// origin and angle unchanged and nothing kept for Previous.
    pub fn name_current(&mut self, place: &UcsPlace, name: &str) {
        self.place_mut(place).current.name = name.to_string();
        self.tidy(place);
    }

    /// Goes back to a place's UCS before the last change; None when there
    /// is none.
    pub fn go_previous(&mut self, place: &UcsPlace) -> Option<UcsSet> {
        let p = self.place_mut(place);
        let Some(before) = p.previous.pop() else {
            self.tidy(place);
            return None;
        };
        p.current = before.clone();
        self.tidy(place);
        Some(before)
    }

    /// The name of a named UCS taken from every place that was set from
    /// it (it was deleted): their UCS stays, unnamed.
    pub fn forget_name(&mut self, name: &str) {
        let places = std::iter::once(&mut self.model)
            .chain(self.papers.values_mut())
            .chain(self.viewports.values_mut());
        for p in places {
            for set in std::iter::once(&mut p.current).chain(p.previous.iter_mut()) {
                if set.name.eq_ignore_ascii_case(name) {
                    set.name.clear();
                }
            }
        }
    }

    /// Reads one of the header's variables of the model space's current
    /// UCS (`$UCSNAME`, `$UCSORG`, `$UCSXDIR`, `$UCSYDIR`); false when the
    /// name is none of them or its value does not read as a 2D UCS (the
    /// header then keeps it as the file has it).
    pub fn read_header_var(&mut self, name: &str, groups: &[RawGroup]) -> bool {
        let value = |code: i32| -> Option<f64> {
            groups
                .iter()
                .find(|g| g.0 == code)
                .and_then(|g| g.1.trim().parse::<f64>().ok())
                .filter(|v| v.is_finite())
        };
        let current = &mut self.model.current;
        match name {
            "$UCSNAME" => {
                let Some(g) = groups.iter().find(|g| g.0 == 2) else {
                    return false;
                };
                current.name = g.1.trim().to_string();
            }
            "$UCSORG" => {
                let (Some(x), Some(y)) = (value(10), value(20)) else {
                    return false;
                };
                if value(30).is_some_and(|z| z != 0.0) {
                    return false;
                }
                current.ucs.origin = [x, y];
            }
            "$UCSXDIR" => {
                let (Some(x), Some(y)) = (value(10), value(20)) else {
                    return false;
                };
                let z = value(30).unwrap_or(0.0);
                let len = (x * x + y * y + z * z).sqrt();
                if !(len.is_finite() && len > 0.0) || z.abs() / len > PLANAR {
                    return false;
                }
                current.ucs.angle = normal_angle(y.atan2(x));
            }
            "$UCSYDIR" => {
                // Taken when it is the x axis (read before it) turned a
                // quarter: then it says nothing more.
                let (Some(x), Some(y)) = (value(10), value(20)) else {
                    return false;
                };
                let z = value(30).unwrap_or(0.0);
                let len = (x * x + y * y + z * z).sqrt();
                let want = current.ucs.y_axis();
                if !(len.is_finite() && len > 0.0)
                    || z.abs() / len > PLANAR
                    || (x / len - want[0]).abs() > SQUARE
                    || (y / len - want[1]).abs() > SQUARE
                {
                    return false;
                }
            }
            _ => return false,
        }
        true
    }

    /// The header's variables of the model space's current UCS, as DXF
    /// writes them (`$UCSNAME` only for a named one); `kept` names those
    /// the header keeps as a file had them (written from there instead).
    pub fn header_vars(&self, kept: impl Fn(&str) -> bool) -> Vec<HeaderVar> {
        let current = &self.model.current;
        let (x, y) = (current.ucs.x_axis(), current.ucs.y_axis());
        let o = current.ucs.origin;
        let point = |name: &str, p: P2| HeaderVar {
            name: name.to_string(),
            groups: vec![
                RawGroup::new(10, number(p[0])),
                RawGroup::new(20, number(p[1])),
                RawGroup::new(30, "0"),
            ],
        };
        let vars = [
            HeaderVar {
                name: "$UCSNAME".to_string(),
                groups: vec![RawGroup::new(2, current.name.clone())],
            },
            point("$UCSORG", o),
            point("$UCSXDIR", x),
            point("$UCSYDIR", y),
        ];
        let mut out = Vec::with_capacity(vars.len());
        for v in vars {
            // An unnamed UCS has no `$UCSNAME` (an empty value is left
            // out).
            let unnamed = v.name == "$UCSNAME" && current.name.is_empty();
            if !unnamed && !kept(&v.name) {
                out.push(v);
            }
        }
        out
    }
}

/// The UCS an entity gives (the Entity option of the command `ucs`), the
/// entity picked near `near`, the current UCS `current`:
///
/// - a line: its end nearer the point the origin, its x axis toward the
///   other end;
/// - an arc: its center the origin, its x axis toward its end nearer the
///   point; a circle: its center, the x axis toward the point;
/// - an ellipse: its center, the x axis along its major axis;
/// - a polyline: its first vertex, the x axis toward its second;
/// - a construction line or a ray: its point, the x axis along it;
/// - a text, a multiline text, an attribute definition or a block
///   reference: its insertion point, the x axis along its rotation;
/// - a point: its place, the current UCS's axes.
///
/// Any other kind is refused in words.
pub fn ucs_of_entity(entity: &Entity, near: P2, current: Ucs) -> Result<Ucs, String> {
    let along = |origin: P2, to: P2| {
        Ucs::through(origin, to)
            .ok_or_else(|| "The entity has no length to align with.".to_string())
    };
    match &entity.kind {
        EntityKind::Line(l) => {
            if dist(near, l.start) <= dist(near, l.end) {
                along(l.start, l.end)
            } else {
                along(l.end, l.start)
            }
        }
        EntityKind::Arc(a) => {
            let end_at = |angle: f64| {
                let (s, c) = angle.sin_cos();
                [a.center[0] + a.radius * c, a.center[1] + a.radius * s]
            };
            let (start, end) = (end_at(a.start_angle), end_at(a.end_angle));
            let to = if dist(near, start) <= dist(near, end) {
                start
            } else {
                end
            };
            along(a.center, to)
        }
        EntityKind::Circle(c) => {
            if dist(near, c.center) > 0.0 {
                along(c.center, near)
            } else {
                Ok(Ucs::new(c.center, current.angle))
            }
        }
        EntityKind::Ellipse(e) => Ok(Ucs::new(e.center, e.major_axis[1].atan2(e.major_axis[0]))),
        EntityKind::Polyline(p) => {
            let first = p
                .vertices
                .first()
                .ok_or_else(|| "The polyline has no vertices.".to_string())?;
            let next = p
                .vertices
                .iter()
                .skip(1)
                .find(|v| dist(v.at, first.at) > 0.0)
                .ok_or_else(|| "The polyline has no length to align with.".to_string())?;
            along(first.at, next.at)
        }
        EntityKind::XLine(l) | EntityKind::Ray(l) => {
            if l.direction[0].hypot(l.direction[1]) > 0.0 {
                Ok(Ucs::new(l.base, l.direction[1].atan2(l.direction[0])))
            } else {
                Err("The construction line has no direction.".to_string())
            }
        }
        EntityKind::Text(t) => Ok(Ucs::new(t.at, t.rotation)),
        EntityKind::MText(t) => Ok(Ucs::new(t.at, t.rotation)),
        EntityKind::AttDef(a) => Ok(Ucs::new(a.text.at, a.text.rotation)),
        EntityKind::Insert(i) => Ok(Ucs::new(i.at, i.rotation)),
        EntityKind::Point(p) => Ok(Ucs::new(p.at, current.angle)),
        _ => Err(
            "A UCS cannot be aligned with this kind of entity: pick a line, an arc, a \
                  circle, a polyline, a text or a block reference."
                .to_string(),
        ),
    }
}

/// The entity of a space nearest to a point, found through the spatial
/// index by squares growing from the point (never by walking the space);
/// None when the space has none.
pub fn nearest_entity(drafting: &Drafting, space: &SpaceId, p: P2) -> Option<Handle> {
    let store = drafting.space(space)?;
    if store.is_empty() || !(p[0].is_finite() && p[1].is_finite()) {
        return None;
    }
    let reach = store.bounds().map_or(1.0, |b| {
        let far = [
            (p[0] - b.min[0]).abs().max((p[0] - b.max[0]).abs()),
            (p[1] - b.min[1]).abs().max((p[1] - b.max[1]).abs()),
        ];
        far[0].hypot(far[1])
    });
    let scale = 1.0 + p[0].abs().max(p[1].abs());
    let mut tolerance = 1e-9 * scale;
    loop {
        if let Some(pick) = store.pick(p, tolerance) {
            return Some(pick.handle);
        }
        if tolerance > 2.0 * reach.max(scale) {
            return None;
        }
        tolerance *= 4.0;
    }
}

impl Drafting {
    /// The current UCS of a place.
    pub fn ucs(&self, place: &UcsPlace) -> Ucs {
        self.header.ucs.current(place)
    }

    /// The named UCS of this name (any case).
    pub fn named_ucs(&self, name: &str) -> Option<&NamedUcs> {
        self.tables.ucss.by_name(name)
    }

    /// Saves a UCS under a name: a new named UCS, or the one of that name
    /// (any case) given it, keeping its handle and the groups it was read
    /// with. Its handle; refused for a name DXF does not take.
    pub fn save_named_ucs(&mut self, name: &str, ucs: Ucs) -> Result<Handle, String> {
        let name = check_ucs_name(name)?.to_string();
        if let Some(old) = self.tables.ucss.by_name(&name).map(|u| u.handle) {
            let tables = self.tables_mut();
            if let Some(entry) = tables.ucss.get_mut(old) {
                entry.ucs = ucs;
                entry.name = name;
            }
            return Ok(old);
        }
        let handle = self.next_handle();
        self.tables_mut().ucss.insert(NamedUcs {
            handle,
            name,
            ucs,
            groups: Vec::new(),
            attached: Attached::default(),
        });
        Ok(handle)
    }

    /// Deletes a named UCS: the places set from it keep their UCS,
    /// unnamed. Refused when there is none of that name.
    pub fn delete_named_ucs(&mut self, name: &str) -> Result<(), String> {
        let Some(entry) = self.tables.ucss.by_name(name.trim()).cloned() else {
            return Err(format!("There is no UCS named “{}”.", name.trim()));
        };
        self.tables_mut().ucss.remove(entry.handle);
        self.header_mut().ucs.forget_name(&entry.name);
        Ok(())
    }
}

#[cfg(test)]
mod tests;
