// SPDX-License-Identifier: MIT
//! The dimension commands (mitcad#4745), in the current dimension style.
//! Each point given on an entity's end, middle, center, vertex or point
//! (a snap, or its coordinates typed) ties the dimension to it
//! ([`crate::dimension::follow`]): the dimension follows the entity.
//!
//! - **Linear** (`dim_linear`, `DLI`) and **Aligned** (`dim_aligned`,
//!   `DAL`): two extension line origins (Enter or Object: an object, a
//!   line's or an arc's ends, or a polyline's segment's, mitcad#5346; or
//!   the object clicked at the first origin's step away from a snap
//!   point, mitcad#5562), then the dimension line's location. Linear measures
//!   horizontally or vertically as the location chooses, or by Horizontal,
//!   Vertical or Rotated; Text gives the dimension's own text (`<>` for
//!   the value).
//! - **Angular** (`dim_angular`, `DAN`): two lines (a polyline's straight
//!   segments too), an arc, or a circle
//!   and a second point on its angle; Enter for a vertex and two points;
//!   then the arc's location.
//! - **Radius** (`dim_radius`, `DRA`) and **Diameter** (`dim_diameter`,
//!   `DDI`): an arc, a circle or a polyline's arc segment (mitcad#5350:
//!   tied to the segment's center and a point on it), then where the text
//!   goes.
//! - **Ordinate** (`dim_ordinate`, `DOR`): the feature's point, then the
//!   leader's end; the leader's longer way chooses x or y, or Xdatum and
//!   Ydatum; measured from the current user coordinate system's origin
//!   (the space's, or its viewport's; the world's origin under the world
//!   UCS), along the drawing's x and y.
//! - **Baseline** (`dim_baseline`, `DBA`) and **Continue**
//!   (`dim_continue`, `DCO`): a linear, aligned or ordinate base
//!   dimension, then each next point until Enter.
//! - **Arc Length** (`dim_arc`, `DAR`): an arc or a polyline's arc segment
//!   (mitcad#5350: tied to the segment's vertices and its center), then
//!   the location.
//! - **Dimension Style** (`dim_style`, `D`): the style made current by its
//!   name, or Save the current one under a new name; Variable, then a
//!   dimension variable's DXF name (`DIMTXT`) and its value set that
//!   variable of the current style, its dimensions drawn again
//!   (mitcad#5031). A variable's name typed in place of a style's that
//!   names no style goes on to its value as Variable does.
//! - **Dimension Override** (`dim_override`, `DOV`): a variable by its DXF
//!   name and its value, or Clear, then the dimensions it is set on.

use std::f64::consts::TAU;

use mitcad_geom2d::geometry::P2;

use super::draw::{add_entity, angle_of, dist, same_point};
use super::pick::{Picked, picked_of, polyline_segment};
use super::{Ask, Command, Context, Request, Step, Value};
use crate::dimension::follow::{on_curve, on_segment_curve, tie, tie_points};
use crate::dimension::make;
use crate::dimension::style::{
    DimVars, dimension_of, scale_of, set_override, variable_code, variable_value,
};
use crate::dimension::style_edit::{set_variable, shown_value};
use crate::entity::{Dimension, EntityKind, LinkAt};
use crate::handle::Handle;
use crate::space::{Drafting, SpaceId};
use crate::ucs::UcsPlace;

/// A point tied to an entity's place, or not.
type Tie = Option<(Handle, LinkAt)>;

// What each pick step takes (mitcad#5351, `Request::types`): the nearest
// entity of these under the pointer, not a dimension over it.

/// Linear's and Aligned's object: a line, an arc or a polyline's segment.
const OBJECT_TYPES: &[&str] = &["LINE", "ARC", "LWPOLYLINE"];
/// Angular's first pick: an arc, a circle, a line or a polyline's
/// straight segment.
const ANGULAR_TYPES: &[&str] = &["ARC", "CIRCLE", "LINE", "LWPOLYLINE"];
/// Angular's second line: a line or a polyline's straight segment.
const STRAIGHT_TYPES: &[&str] = &["LINE", "LWPOLYLINE"];
/// Radius's and Diameter's curve: an arc, a circle or a polyline's arc
/// segment (mitcad#5350).
const ROUND_TYPES: &[&str] = &["ARC", "CIRCLE", "LWPOLYLINE"];
/// Arc Length's arc: an arc or a polyline's arc segment (mitcad#5350).
const ARC_TYPES: &[&str] = &["ARC", "LWPOLYLINE"];
/// Baseline's and Continue's base: a dimension.
const BASE_TYPES: &[&str] = &["DIMENSION"];

/// The current dimension style's handle.
fn current_style(drafting: &Drafting) -> Handle {
    drafting.tables.current_dim_style
}

/// The text option's own text, `<>` for the value.
fn own(text: &str, kind: &mut Dimension) {
    kind.text = text.to_string();
}

/// Adds a dimension to the command's space and ties its points.
fn add_dimension(
    cx: &mut Context<'_>,
    kind: EntityKind,
    ties: &[(u8, Tie)],
) -> Result<Handle, String> {
    let handle = add_entity(cx, kind)?;
    let ties: Vec<(u8, Handle, LinkAt)> = ties
        .iter()
        .filter_map(|(code, t)| t.map(|(h, at)| (*code, h, at)))
        .collect();
    tie_points(cx.drafting, cx.space, handle, &ties);
    Ok(handle)
}

/// The entity picked in a space.
fn entity_kind(drafting: &Drafting, space: &SpaceId, handle: Handle) -> Option<EntityKind> {
    drafting.space(space)?.get(handle).map(|e| e.kind.clone())
}

/// A line's or an arc's ends picked, or those of a polyline's segment
/// picked (mitcad#5346: a side of a box drawn by Rectangle or Polyline),
/// with their ties.
fn ends_of(drafting: &Drafting, space: &SpaceId, p: Picked) -> Result<[(P2, Tie); 2], String> {
    match entity_kind(drafting, space, p.handle) {
        Some(EntityKind::Polyline(pl)) => {
            let (a, b, _) = polyline_segment(&pl, p.at)
                .ok_or_else(|| "Pick a line, an arc or a polyline's segment.".to_string())?;
            let vertex = |i: usize| u32::try_from(i).ok().map(|v| (p.handle, LinkAt::Vertex(v)));
            Ok([
                (pl.vertices[a].at, vertex(a)),
                (pl.vertices[b].at, vertex(b)),
            ])
        }
        Some(EntityKind::Line(l)) => Ok([
            (l.start, Some((p.handle, LinkAt::Start))),
            (l.end, Some((p.handle, LinkAt::End))),
        ]),
        Some(EntityKind::Arc(a)) => {
            let at = |t: f64| {
                [
                    a.center[0] + a.radius * t.cos(),
                    a.center[1] + a.radius * t.sin(),
                ]
            };
            Ok([
                (at(a.start_angle), Some((p.handle, LinkAt::Start))),
                (at(a.end_angle), Some((p.handle, LinkAt::End))),
            ])
        }
        _ => Err("Pick a line, an arc or a polyline's segment.".to_string()),
    }
}

/// A line picked, or a polyline's straight segment (mitcad#5346): its
/// ends with their ties; None for anything else.
fn straight_of(drafting: &Drafting, space: &SpaceId, p: Picked) -> Option<[(P2, Tie); 2]> {
    match entity_kind(drafting, space, p.handle)? {
        EntityKind::Line(_) => ends_of(drafting, space, p).ok(),
        EntityKind::Polyline(pl) => {
            let (_, _, straight) = polyline_segment(&pl, p.at)?;
            if straight {
                ends_of(drafting, space, p).ok()
            } else {
                None
            }
        }
        _ => None,
    }
}

/// An arc, a circle or a polyline's arc segment picked (mitcad#5350):
/// what Radius, Diameter and Arc Length measure.
#[derive(Clone, Copy, Debug)]
struct Round {
    handle: Handle,
    /// The polyline's segment; None for an arc or a circle.
    segment: Option<u32>,
    center: P2,
    radius: f64,
    /// Its start and end angles counter-clockwise; None for a circle.
    angles: Option<(f64, f64)>,
}

impl Round {
    /// The tie of its center.
    fn center_tie(&self) -> Tie {
        Some((
            self.handle,
            self.segment.map_or(LinkAt::Center, LinkAt::SegmentCenter),
        ))
    }

    /// The tie of a point on its circle at the point's angle.
    fn curve_tie(&self, kind: Option<&EntityKind>, p: P2) -> Tie {
        let kind = kind?;
        match self.segment {
            Some(seg) => on_segment_curve(self.handle, kind, seg, p),
            None => on_curve(self.handle, kind, p),
        }
    }

    /// The ties of its start and end (counter-clockwise): an arc's, or the
    /// vertices of a polyline's segment (from its end vertex for a
    /// clockwise one).
    fn end_ties(&self, drafting: &Drafting, space: &SpaceId) -> [Tie; 2] {
        let Some(seg) = self.segment else {
            return [
                Some((self.handle, LinkAt::Start)),
                Some((self.handle, LinkAt::End)),
            ];
        };
        let Some(EntityKind::Polyline(pl)) = entity_kind(drafting, space, self.handle) else {
            return [None, None];
        };
        let i = seg as usize;
        let n = pl.vertices.len();
        let (Some(v), Ok(next)) = (pl.vertices.get(i), u32::try_from((i + 1) % n.max(1))) else {
            return [None, None];
        };
        let tie = |at: u32| Some((self.handle, LinkAt::Vertex(at)));
        if v.bulge > 0.0 {
            [tie(seg), tie(next)]
        } else {
            [tie(next), tie(seg)]
        }
    }
}

/// An arc, a circle (`circle`: also taken) or a polyline's arc segment
/// picked; None for anything else.
fn round_of(drafting: &Drafting, space: &SpaceId, p: Picked, circle: bool) -> Option<Round> {
    let round = |center, radius, angles, segment| Round {
        handle: p.handle,
        segment,
        center,
        radius,
        angles,
    };
    match entity_kind(drafting, space, p.handle)? {
        EntityKind::Circle(c) if circle => Some(round(c.center, c.radius, None, None)),
        EntityKind::Arc(a) => {
            let end = if a.end_angle == a.start_angle {
                a.start_angle + TAU
            } else {
                a.end_angle
            };
            Some(round(a.center, a.radius, Some((a.start_angle, end)), None))
        }
        EntityKind::Polyline(pl) => {
            let (i, _, straight) = polyline_segment(&pl, p.at)?;
            if straight {
                return None;
            }
            let (center, radius, start, end) = crate::pedit::segment_arc(&pl, i)?;
            let seg = u32::try_from(i).ok()?;
            Some(round(center, radius, Some((start, end)), Some(seg)))
        }
        _ => None,
    }
}

/// A point given, with the entity place it lies on.
fn point_tie(cx: &Context<'_>, p: P2) -> (P2, Tie) {
    (p, tie(cx.drafting, cx.space, p))
}

// --- Linear and Aligned ---------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum LinearStep {
    #[default]
    First,
    Object,
    Second,
    Place,
    Angle,
    Text,
}

/// The commands `dim_linear` and `dim_aligned`.
#[derive(Default)]
pub struct LinearCommand {
    aligned: bool,
    step: LinearStep,
    first: Option<(P2, Tie)>,
    second: Option<(P2, Tie)>,
    /// Its direction chosen (Horizontal, Vertical, Rotated).
    rotation: Option<f64>,
    text: String,
}

/// A new run of Linear.
pub fn make_dim_linear() -> Box<dyn Command> {
    Box::<LinearCommand>::default()
}

/// A new run of Aligned.
pub fn make_dim_aligned() -> Box<dyn Command> {
    Box::new(LinearCommand {
        aligned: true,
        ..LinearCommand::default()
    })
}

impl Command for LinearCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            // Enter, or Object, for the object to dimension (mitcad#5346:
            // the option shows that way on the command line); or the
            // object clicked away from a snap point (mitcad#5562).
            LinearStep::First => {
                Request::new(Ask::Point, "First extension line origin or pick an object")
                    .option("object", "Object")
                    .or_entity(OBJECT_TYPES)
            }
            LinearStep::Object => Request::entity_of("Object to dimension", OBJECT_TYPES),
            LinearStep::Second => Request::new(Ask::Point, "Second extension line origin")
                .base(self.first.map(|f| f.0)),
            LinearStep::Place => {
                let r = Request::new(Ask::Point, "Dimension line location").option("text", "Text");
                if self.aligned {
                    r
                } else {
                    r.option("horizontal", "Horizontal")
                        .option("vertical", "Vertical")
                        .option("rotated", "Rotated")
                }
            }
            LinearStep::Angle => Request::new(Ask::Angle, "Angle of the dimension line"),
            LinearStep::Text => Request::new(Ask::Text, "Dimension text"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.step, value) {
            (LinearStep::First, Value::Enter) => self.step = LinearStep::Object,
            (LinearStep::First, Value::Option(id)) if id == "object" => {
                self.step = LinearStep::Object;
            }
            (LinearStep::First, Value::Point(p)) => {
                self.first = Some(point_tie(cx, p));
                self.step = LinearStep::Second;
            }
            // An object clicked at the first origin's step (mitcad#5562),
            // or picked at the object's.
            (LinearStep::First, value @ Value::Pick { .. }) | (LinearStep::Object, value) => {
                let Some(p) = picked_of(&value, cx.drafting, cx.space, OBJECT_TYPES)? else {
                    return Ok(Step::Done);
                };
                let [a, b] = ends_of(cx.drafting, cx.space, p)?;
                self.first = Some(a);
                self.second = Some(b);
                self.step = LinearStep::Place;
            }
            (LinearStep::Second, Value::Point(p)) => {
                if self.first.is_some_and(|f| same_point(f.0, p)) {
                    return Err("Give a point other than the first.".to_string());
                }
                self.second = Some(point_tie(cx, p));
                self.step = LinearStep::Place;
            }
            (LinearStep::Place, Value::Option(id)) => {
                self.step = match id.as_str() {
                    "text" => LinearStep::Text,
                    "horizontal" if !self.aligned => {
                        self.rotation = Some(0.0);
                        LinearStep::Place
                    }
                    "vertical" if !self.aligned => {
                        self.rotation = Some(std::f64::consts::FRAC_PI_2);
                        LinearStep::Place
                    }
                    "rotated" if !self.aligned => LinearStep::Angle,
                    _ => return Err("This step has no such option.".to_string()),
                };
            }
            (LinearStep::Angle, Value::Angle(a)) => {
                self.rotation = Some(a);
                self.step = LinearStep::Place;
            }
            (LinearStep::Text, Value::Text(t)) => {
                self.text = t;
                self.step = LinearStep::Place;
            }
            (LinearStep::Text, Value::Enter) => self.step = LinearStep::Place,
            (LinearStep::Place, Value::Point(at)) => {
                let (Some((a, ta)), Some((b, tb))) = (self.first, self.second) else {
                    return Err("Give the extension lines' origins first.".to_string());
                };
                let rotation = if self.aligned {
                    None
                } else {
                    Some(
                        self.rotation
                            .unwrap_or_else(|| make::placed_rotation(a, b, at)),
                    )
                };
                let mut d = make::linear(a, b, at, rotation, current_style(cx.drafting));
                own(&self.text, &mut d);
                add_dimension(
                    cx,
                    EntityKind::Dimension(Box::new(d)),
                    &[(13, ta), (14, tb)],
                )?;
                return Ok(Step::Done);
            }
            (_, Value::Enter) => return Ok(Step::Done),
            _ => return Err("Give a point.".to_string()),
        }
        Ok(Step::Next)
    }
}

// --- Angular ------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum AngularStep {
    #[default]
    First,
    SecondLine,
    CirclePoint,
    Vertex,
    FirstEnd,
    SecondEnd,
    Place,
    Text,
}

/// The command `dim_angular`.
#[derive(Default)]
pub struct AngularCommand {
    step: AngularStep,
    /// Two lines' ends, with their ties.
    lines: Vec<[(P2, Tie); 2]>,
    /// A vertex and two ends, with their ties.
    vertex: Option<(P2, Tie)>,
    ends: Vec<(P2, Tie)>,
    text: String,
}

/// A new run of Angular.
pub fn make_dim_angular() -> Box<dyn Command> {
    Box::<AngularCommand>::default()
}

impl Command for AngularCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            AngularStep::First => Request::entity_of("Arc, circle or line", ANGULAR_TYPES),
            AngularStep::SecondLine => Request::entity_of("Second line", STRAIGHT_TYPES),
            AngularStep::CirclePoint => {
                Request::new(Ask::Point, "Second angle endpoint").base(self.vertex.map(|v| v.0))
            }
            AngularStep::Vertex => Request::new(Ask::Point, "Angle vertex"),
            AngularStep::FirstEnd => {
                Request::new(Ask::Point, "First angle endpoint").base(self.vertex.map(|v| v.0))
            }
            AngularStep::SecondEnd => {
                Request::new(Ask::Point, "Second angle endpoint").base(self.vertex.map(|v| v.0))
            }
            AngularStep::Place => {
                Request::new(Ask::Point, "Dimension arc line location").option("text", "Text")
            }
            AngularStep::Text => Request::new(Ask::Text, "Dimension text"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.step, value) {
            (AngularStep::First, Value::Enter) => self.step = AngularStep::Vertex,
            (AngularStep::First, value) => {
                let Some(p) = picked_of(&value, cx.drafting, cx.space, ANGULAR_TYPES)? else {
                    return Ok(Step::Done);
                };
                if let Some(ends) = straight_of(cx.drafting, cx.space, p) {
                    // A line, or a polyline's straight segment (mitcad#5346).
                    self.lines.push(ends);
                    self.step = AngularStep::SecondLine;
                    return Ok(Step::Next);
                }
                match entity_kind(cx.drafting, cx.space, p.handle) {
                    Some(EntityKind::Arc(a)) => {
                        self.vertex = Some((a.center, Some((p.handle, LinkAt::Center))));
                        self.ends = ends_of(cx.drafting, cx.space, p)?.to_vec();
                        self.step = AngularStep::Place;
                    }
                    Some(EntityKind::Circle(c)) => {
                        self.vertex = Some((c.center, Some((p.handle, LinkAt::Center))));
                        let on = round_point(c.center, c.radius, p.at);
                        self.ends = vec![(on, None)];
                        self.step = AngularStep::CirclePoint;
                    }
                    _ => {
                        return Err(
                            "Pick an arc, a circle, a line or a polyline's straight segment."
                                .to_string(),
                        );
                    }
                }
            }
            (AngularStep::SecondLine, value) => {
                let Some(p) = picked_of(&value, cx.drafting, cx.space, STRAIGHT_TYPES)? else {
                    return Ok(Step::Done);
                };
                let Some(ends) = straight_of(cx.drafting, cx.space, p) else {
                    return Err("Pick a line or a polyline's straight segment.".to_string());
                };
                let first = self.lines[0];
                let parallel =
                    crate::dimension::value::crossing(first[0].0, first[1].0, ends[0].0, ends[1].0)
                        .is_none();
                if parallel {
                    return Err("The lines are parallel: they make no angle.".to_string());
                }
                self.lines.push(ends);
                self.step = AngularStep::Place;
            }
            (AngularStep::CirclePoint, Value::Point(p)) => {
                self.ends.push(point_tie(cx, p));
                self.step = AngularStep::Place;
            }
            (AngularStep::Vertex, Value::Point(p)) => {
                self.vertex = Some(point_tie(cx, p));
                self.step = AngularStep::FirstEnd;
            }
            (AngularStep::FirstEnd | AngularStep::SecondEnd, Value::Point(p)) => {
                if self.vertex.is_some_and(|v| same_point(v.0, p)) {
                    return Err("Give a point other than the vertex.".to_string());
                }
                self.ends.push(point_tie(cx, p));
                self.step = if self.step == AngularStep::FirstEnd {
                    AngularStep::SecondEnd
                } else {
                    AngularStep::Place
                };
            }
            (AngularStep::Place, Value::Option(id)) if id == "text" => {
                self.step = AngularStep::Text;
            }
            (AngularStep::Text, Value::Text(t)) => {
                self.text = t;
                self.step = AngularStep::Place;
            }
            (AngularStep::Text, Value::Enter) => self.step = AngularStep::Place,
            (AngularStep::Place, Value::Point(at)) => {
                let style = current_style(cx.drafting);
                let (mut d, ties) = if let [l1, l2] = self.lines.as_slice() {
                    (
                        make::angular([l1[0].0, l1[1].0], [l2[0].0, l2[1].0], at, style),
                        vec![(13, l1[0].1), (14, l1[1].1), (15, l2[0].1), (10, l2[1].1)],
                    )
                } else {
                    let (Some((v, tv)), [(a, ta), (b, tb)]) = (self.vertex, self.ends.as_slice())
                    else {
                        return Err("Give the angle's points first.".to_string());
                    };
                    (
                        make::angular_3(v, *a, *b, at, style),
                        vec![(15, tv), (13, *ta), (14, *tb)],
                    )
                };
                own(&self.text, &mut d);
                add_dimension(cx, EntityKind::Dimension(Box::new(d)), &ties)?;
                return Ok(Step::Done);
            }
            (_, Value::Enter) => return Ok(Step::Done),
            _ => return Err("Give a point.".to_string()),
        }
        Ok(Step::Next)
    }
}

/// The point of a circle nearest to `p`.
fn round_point(center: P2, radius: f64, p: P2) -> P2 {
    let t = angle_of(center, p);
    [center[0] + radius * t.cos(), center[1] + radius * t.sin()]
}

// --- Radius and Diameter ---------------------------------------------------------

/// The commands `dim_radius` and `dim_diameter`.
#[derive(Default)]
pub struct RoundCommand {
    diameter: bool,
    round: Option<Round>,
    asking_text: bool,
    text: String,
}

/// A new run of Radius.
pub fn make_dim_radius() -> Box<dyn Command> {
    Box::<RoundCommand>::default()
}

/// A new run of Diameter.
pub fn make_dim_diameter() -> Box<dyn Command> {
    Box::new(RoundCommand {
        diameter: true,
        ..RoundCommand::default()
    })
}

impl Command for RoundCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.asking_text {
            return Request::new(Ask::Text, "Dimension text");
        }
        match self.round {
            None => Request::entity_of("Arc, circle or polyline's arc segment", ROUND_TYPES),
            Some(r) => Request::new(Ask::Point, "Dimension line location")
                .option("text", "Text")
                .base(Some(r.center)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.asking_text {
            if let Value::Text(t) = value {
                self.text = t;
            }
            self.asking_text = false;
            return Ok(Step::Next);
        }
        let Some(round) = self.round else {
            let Some(p) = picked_of(&value, cx.drafting, cx.space, ROUND_TYPES)? else {
                return Ok(Step::Done);
            };
            // An arc, a circle, or a polyline's arc segment (mitcad#5350).
            let Some(round) = round_of(cx.drafting, cx.space, p, true) else {
                return Err("Pick an arc, a circle or a polyline's arc segment.".to_string());
            };
            self.round = Some(round);
            return Ok(Step::Next);
        };
        let (center, radius) = (round.center, round.radius);
        match value {
            Value::Option(id) if id == "text" => {
                self.asking_text = true;
                Ok(Step::Next)
            }
            Value::Point(at) => {
                if same_point(at, center) {
                    return Err("Give a point other than the center.".to_string());
                }
                let mut d = make::round(
                    center,
                    radius,
                    at,
                    self.diameter,
                    current_style(cx.drafting),
                );
                own(&self.text, &mut d);
                let kind = entity_kind(cx.drafting, cx.space, round.handle);
                let curve = |p: Option<P2>| p.and_then(|p| round.curve_tie(kind.as_ref(), p));
                let ties = if self.diameter {
                    vec![(15, curve(d.p15)), (10, curve(Some(d.definition)))]
                } else {
                    vec![(10, round.center_tie()), (15, curve(d.p15))]
                };
                add_dimension(cx, EntityKind::Dimension(Box::new(d)), &ties)?;
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }
}

// --- Ordinate ---------------------------------------------------------------------

/// The command `dim_ordinate`.
#[derive(Default)]
pub struct OrdinateCommand {
    feature: Option<(P2, Tie)>,
    /// Its datum chosen: true X, false Y.
    x: Option<bool>,
    asking_text: bool,
    text: String,
}

/// A new run of Ordinate.
pub fn make_dim_ordinate() -> Box<dyn Command> {
    Box::<OrdinateCommand>::default()
}

impl Command for OrdinateCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.asking_text {
            return Request::new(Ask::Text, "Dimension text");
        }
        match self.feature {
            None => Request::new(Ask::Point, "Feature location"),
            Some((p, _)) => Request::new(Ask::Point, "Leader endpoint")
                .option("xdatum", "Xdatum")
                .option("ydatum", "Ydatum")
                .option("text", "Text")
                .base(Some(p)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.asking_text {
            if let Value::Text(t) = value {
                self.text = t;
            }
            self.asking_text = false;
            return Ok(Step::Next);
        }
        let Some((feature, tf)) = self.feature else {
            return match value {
                Value::Point(p) => {
                    self.feature = Some(point_tie(cx, p));
                    Ok(Step::Next)
                }
                Value::Enter => Ok(Step::Done),
                _ => Err("Give a point.".to_string()),
            };
        };
        match value {
            Value::Option(id) => {
                match id.as_str() {
                    "xdatum" => self.x = Some(true),
                    "ydatum" => self.x = Some(false),
                    "text" => self.asking_text = true,
                    _ => return Err("This step has no such option.".to_string()),
                }
                Ok(Step::Next)
            }
            Value::Point(end) => {
                let x = self.x.unwrap_or_else(|| make::ordinate_is_x(feature, end));
                let origin = cx
                    .drafting
                    .header
                    .ucs
                    .current(&UcsPlace::of(cx.space, cx.viewport))
                    .origin;
                let mut d = make::ordinate(origin, feature, end, x, current_style(cx.drafting));
                own(&self.text, &mut d);
                add_dimension(cx, EntityKind::Dimension(Box::new(d)), &[(13, tf)])?;
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }
}

// --- Baseline and Continue ---------------------------------------------------------

/// The commands `dim_baseline` and `dim_continue`.
#[derive(Default)]
pub struct SeriesCommand {
    baseline: bool,
    /// The dimension the next one starts from.
    base: Option<Handle>,
}

/// A new run of Baseline.
pub fn make_dim_baseline() -> Box<dyn Command> {
    Box::new(SeriesCommand {
        baseline: true,
        base: None,
    })
}

/// A new run of Continue.
pub fn make_dim_continue() -> Box<dyn Command> {
    Box::<SeriesCommand>::default()
}

impl Command for SeriesCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        let Some(base) = self.base else {
            return Request::entity_of("Base dimension", BASE_TYPES);
        };
        let ordinate = drafting
            .space(space)
            .and_then(|s| s.get(base))
            .and_then(|e| dimension_of(&e.kind).map(|d| d.kind))
            == Some(crate::entity::DimKind::Ordinate);
        if ordinate {
            Request::new(Ask::Point, "Feature location")
        } else {
            Request::new(Ask::Point, "Second extension line origin")
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let Some(base) = self.base else {
            let Some(p) = picked_of(&value, cx.drafting, cx.space, BASE_TYPES)? else {
                return Ok(Step::Done);
            };
            let ok = cx
                .drafting
                .space(cx.space)
                .and_then(|s| s.get(p.handle))
                .and_then(|e| dimension_of(&e.kind).cloned())
                .is_some_and(|d| make::next_from(&d, [0.0, 0.0], true, 0.0).is_some());
            if !ok {
                return Err("Pick a linear, aligned or ordinate dimension.".to_string());
            }
            self.base = Some(p.handle);
            return Ok(Step::Next);
        };
        let to = match value {
            Value::Point(p) => p,
            Value::Enter => return Ok(Step::Done),
            _ => return Err("Give a point.".to_string()),
        };
        let Some(entity) = cx
            .drafting
            .space(cx.space)
            .and_then(|s| s.get(base))
            .map(|e| (**e).clone())
        else {
            return Err("The base dimension is gone.".to_string());
        };
        let Some(d) = dimension_of(&entity.kind) else {
            return Err("The base dimension is gone.".to_string());
        };
        let vars = DimVars::of(cx.drafting, d.style, &entity.common.attached);
        let step = vars.baseline_spacing * scale_of(cx.drafting, &entity, None);
        let Some(mut next) = make::next_from(d, to, self.baseline, step) else {
            return Err("Pick a linear, aligned or ordinate dimension.".to_string());
        };
        if self.baseline && d.kind != crate::entity::DimKind::Ordinate {
            // The base's own text stays with it.
            next.text = String::new();
        }
        // The next one starts where the base starts or ends: tied as it is.
        let start_code = if self.baseline { 13 } else { 14 };
        let start_tie = d
            .links
            .iter()
            .find(|l| l.point == start_code)
            .map(|l| (l.entity, l.at));
        let (_, end_tie) = point_tie(cx, to);
        let ties = if d.kind == crate::entity::DimKind::Ordinate {
            vec![(13, end_tie)]
        } else {
            vec![(13, start_tie), (14, end_tie)]
        };
        let made = add_dimension(cx, EntityKind::Dimension(Box::new(next)), &ties)?;
        // A continued series goes on from the one just made; a baseline
        // series steps out from it.
        self.base = Some(made);
        Ok(Step::Next)
    }
}

// --- Arc Length --------------------------------------------------------------------

/// The command `dim_arc`.
#[derive(Default)]
pub struct ArcLengthCommand {
    arc: Option<Round>,
    asking_text: bool,
    text: String,
}

/// A new run of Arc Length.
pub fn make_dim_arc() -> Box<dyn Command> {
    Box::<ArcLengthCommand>::default()
}

impl Command for ArcLengthCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        if self.asking_text {
            return Request::new(Ask::Text, "Dimension text");
        }
        match &self.arc {
            None => Request::entity_of("Arc or polyline's arc segment", ARC_TYPES),
            Some(a) => Request::new(Ask::Point, "Arc length dimension location")
                .option("text", "Text")
                .base(Some(a.center)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if self.asking_text {
            if let Value::Text(t) = value {
                self.text = t;
            }
            self.asking_text = false;
            return Ok(Step::Next);
        }
        let Some(arc) = self.arc else {
            let Some(p) = picked_of(&value, cx.drafting, cx.space, ARC_TYPES)? else {
                return Ok(Step::Done);
            };
            // An arc, or a polyline's arc segment (mitcad#5350).
            let Some(a) = round_of(cx.drafting, cx.space, p, false) else {
                return Err("Pick an arc or a polyline's arc segment.".to_string());
            };
            self.arc = Some(a);
            return Ok(Step::Next);
        };
        match value {
            Value::Option(id) if id == "text" => {
                self.asking_text = true;
                Ok(Step::Next)
            }
            Value::Point(at) => {
                if dist(at, arc.center) <= 0.0 {
                    return Err("Give a point other than the center.".to_string());
                }
                let Some((start, end)) = arc.angles else {
                    return Err("Pick an arc or a polyline's arc segment.".to_string());
                };
                let mut d = make::arc_length(
                    arc.center,
                    arc.radius,
                    start,
                    end,
                    at,
                    current_style(cx.drafting),
                );
                own(&self.text, &mut d.dimension);
                // The arc's ends: a polyline's segment's vertices.
                let [from, to] = arc.end_ties(cx.drafting, cx.space);
                add_dimension(
                    cx,
                    EntityKind::ArcDimension(Box::new(d)),
                    &[(13, from), (14, to), (15, arc.center_tie())],
                )?;
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }
}

// --- Dimension Style ---------------------------------------------------------------

/// A dimension variable's DXF group by its name as typed (any case), or
/// the refusal Dimension Style's Variable and Dimension Override give.
fn variable_named(typed: &str) -> Result<u16, String> {
    variable_code(typed).ok_or_else(|| {
        "That is no dimension variable MitCad draws with (DIMTXT, DIMDEC, …).".to_string()
    })
}

/// The command `dim_style`.
#[derive(Default)]
pub struct DimStyleCommand {
    saving: bool,
    /// The option Variable taken: the variable's DXF name asked next.
    choosing: bool,
    /// A variable of the current style typed by its DXF name (its group),
    /// its value asked next (mitcad#5031).
    variable: Option<u16>,
}

/// A new run of Dimension Style.
pub fn make_dim_style() -> Box<dyn Command> {
    Box::<DimStyleCommand>::default()
}

/// A variable's value in the current style, as typed: the default of its
/// value's step.
fn current_value(drafting: &Drafting, code: u16) -> Option<String> {
    let style = drafting.tables.dim_styles.get(current_style(drafting))?;
    let mut vars = DimVars::of_style(style);
    vars.units = *drafting.units();
    let text = match shown_value(&vars, code)? {
        crate::tables::DxfValue::Int(i) => i.to_string(),
        crate::tables::DxfValue::Real(r) => format!("{r}"),
        crate::tables::DxfValue::Text(t) => t,
    };
    (!text.is_empty()).then_some(text)
}

impl Command for DimStyleCommand {
    fn request(&self, drafting: &Drafting, _space: &SpaceId) -> Request {
        if let Some(code) = self.variable {
            let r = Request::new(Ask::Text, "Its value");
            return match current_value(drafting, code) {
                Some(v) => r.default(Value::Text(v)),
                None => r,
            };
        }
        if self.choosing {
            return Request::new(Ask::Text, "Dimension variable to set");
        }
        if self.saving {
            return Request::new(Ask::Text, "Name of the new dimension style");
        }
        let current = drafting
            .tables
            .dim_styles
            .get(drafting.tables.current_dim_style)
            .map(|s| s.name.clone())
            .unwrap_or_default();
        let r = Request::new(Ask::Text, "Dimension style to make current")
            .option("save", "Save")
            .option("variable", "Variable");
        if current.is_empty() {
            r
        } else {
            r.default(Value::Text(current))
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if let Some(code) = self.variable {
            // The variable's value, set in the current style (mitcad#5031).
            return match value {
                Value::Text(t) if !t.trim().is_empty() => {
                    let value = variable_value(code, &t)?;
                    let style = current_style(cx.drafting);
                    set_variable(cx.drafting, style, code, &value)?;
                    Ok(Step::Done)
                }
                Value::Text(_) | Value::Enter => Ok(Step::Done),
                _ => Err("Type the variable's value.".to_string()),
            };
        }
        if self.choosing {
            // The variable's DXF name, as Dimension Override takes it.
            return match value {
                Value::Text(t) if !t.trim().is_empty() => {
                    self.variable = Some(variable_named(&t)?);
                    Ok(Step::Next)
                }
                Value::Text(_) | Value::Enter => Ok(Step::Done),
                _ => Err("Type a dimension variable's name.".to_string()),
            };
        }
        let name = match value {
            Value::Option(id) if id == "save" && !self.saving => {
                self.saving = true;
                return Ok(Step::Next);
            }
            Value::Option(id) if id == "variable" && !self.saving => {
                self.choosing = true;
                return Ok(Step::Next);
            }
            Value::Text(t) if !t.trim().is_empty() => t.trim().to_string(),
            Value::Text(_) | Value::Enter => return Ok(Step::Done),
            _ => return Err("Type a dimension style's name.".to_string()),
        };
        if !self.saving {
            let known = cx
                .drafting
                .tables
                .dim_styles
                .by_name(&name)
                .map(|s| s.handle);
            let Some(handle) = known else {
                // A dimension variable's DXF name sets that variable of the
                // current style (mitcad#5031).
                if let Some(code) = variable_code(&name) {
                    self.variable = Some(code);
                    return Ok(Step::Next);
                }
                return Err("The drawing has no dimension style of that name.".to_string());
            };
            cx.drafting.tables_mut().current_dim_style = handle;
            return Ok(Step::Done);
        }
        let tables = &cx.drafting.tables;
        if tables.dim_styles.by_name(&name).is_some() {
            return Err("A dimension style of that name is there already.".to_string());
        }
        let Some(mut style) = tables.dim_styles.get(tables.current_dim_style).cloned() else {
            return Err("The drawing has no current dimension style.".to_string());
        };
        let handle = cx.drafting.next_handle();
        style.handle = handle;
        style.name = name;
        style.attached = Default::default();
        let tables = cx.drafting.tables_mut();
        tables.dim_styles.insert(style);
        tables.current_dim_style = handle;
        Ok(Step::Done)
    }
}

// --- Dimension Override -------------------------------------------------------------

/// The command `dim_override`.
#[derive(Default)]
pub struct DimOverrideCommand {
    /// The variable's DXF group and its value; None for Clear.
    set: Option<(u16, Option<crate::tables::DxfValue>)>,
    clear: bool,
}

/// A new run of Dimension Override.
pub fn make_dim_override() -> Box<dyn Command> {
    Box::<DimOverrideCommand>::default()
}

impl Command for DimOverrideCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match (&self.set, self.clear) {
            (None, false) => {
                Request::new(Ask::Text, "Dimension variable to override").option("clear", "Clear")
            }
            (Some((_, None)), _) => Request::new(Ask::Text, "Its value"),
            _ => Request::new(Ask::Selection, "Select dimensions"),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let asking_value = matches!(self.set, Some((_, None)));
        let asking_variable = self.set.is_none() && !self.clear;
        match value {
            Value::Option(id) if asking_variable && id == "clear" => {
                self.clear = true;
                Ok(Step::Next)
            }
            Value::Text(t) if asking_variable => {
                self.set = Some((variable_named(&t)?, None));
                Ok(Step::Next)
            }
            Value::Text(t) if asking_value => {
                let Some((code, _)) = self.set else {
                    return Ok(Step::Done);
                };
                self.set = Some((code, Some(variable_value(code, &t)?)));
                Ok(Step::Next)
            }
            Value::Selection(handles) if !asking_variable && !asking_value => {
                let set = self.set.clone();
                let clear = self.clear;
                let Some(store) = cx.drafting.space_mut(cx.space) else {
                    return Err("The drawing has no such space.".to_string());
                };
                store.modify_many(&handles, |e| {
                    if dimension_of(&e.kind).is_none() {
                        return;
                    }
                    if clear {
                        let codes: Vec<u16> =
                            crate::dimension::style::overrides(&e.common.attached)
                                .into_iter()
                                .map(|(c, _)| c)
                                .collect();
                        for code in codes {
                            set_override(&mut e.common.attached, code, None);
                        }
                    } else if let Some((code, Some(v))) = &set {
                        set_override(&mut e.common.attached, *code, Some(v));
                    }
                    // Drawn again by its variables.
                    crate::dimension::refresh(&mut e.kind);
                });
                Ok(Step::Done)
            }
            Value::Enter => Ok(Step::Done),
            _ if asking_variable => Err("Type a dimension variable's name.".to_string()),
            _ if asking_value => Err("Type the variable's value.".to_string()),
            _ => Err("Select dimensions.".to_string()),
        }
    }
}

#[cfg(test)]
#[path = "dim_cmds_tests.rs"]
mod tests;
