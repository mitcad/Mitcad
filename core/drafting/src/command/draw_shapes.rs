// SPDX-License-Identifier: MIT
//! Rectangle, Polygon, Revision Cloud and Wipeout (mitcad#4740): closed
//! shapes from corners, a center or an edge.
//!
//! - Rectangle: two corners, a closed `LWPOLYLINE`; before them Chamfer
//!   (two distances), Fillet (a radius) and Width, after the first
//!   Dimensions (a length and a width, the other corner then only saying
//!   which way) and Rotation.
//! - Polygon: a number of sides, then a center, Inscribed in or
//!   Circumscribed about a circle of the radius given (its bottom edge
//!   level), or Edge, two ends of an edge (the polygon on its left).
//! - Revision Cloud: a closed polyline of arcs bulging out round a
//!   rectangle (Rectangular, two corners) or a polygon (Polygonal, points
//!   until Enter); Arc length sets the arcs' chord.
//! - Wipeout: points until Enter, a `WIPEOUT` from the third on.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mitcad_geom2d::geometry::P2;

use super::draw::{
    add, add_entity, angle_of, bulge_of, dist, polar, put_entity, same_point, scale, sub, turn,
    unit,
};
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{EntityKind, Polyline, Vertex, Wipeout};
use crate::handle::Handle;
use crate::header::Measurement;
use crate::space::{Drafting, SpaceId};

/// A closed polyline through these vertices.
fn closed(vertices: Vec<Vertex>, width: f64) -> EntityKind {
    EntityKind::Polyline(Polyline {
        vertices,
        closed: true,
        width,
        linetype_gen: false,
        curve: None,
    })
}

/// The signed area of a polygon (counter-clockwise positive).
fn area(points: &[P2]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - a[1] * b[0]
        })
        .sum::<f64>()
        / 2.0
}

// --- Rectangle ------------------------------------------------------------------------

/// The corners of a rectangle cut: none, chamfered or filleted.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum Corners {
    #[default]
    Square,
    Chamfer(f64, f64),
    Fillet(f64),
}

/// What Rectangle asks next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum RectStep {
    #[default]
    First,
    ChamferFirst,
    ChamferSecond(f64),
    Fillet,
    Width,
    Other(P2),
    Length(P2),
    Breadth(P2, f64),
    Rotation(P2),
}

/// The command `rectangle`.
#[derive(Default)]
pub struct RectangleCommand {
    step: RectStep,
    corners: Corners,
    width: f64,
    /// Dimensions' length and width.
    size: Option<(f64, f64)>,
    /// Rotation's angle.
    rotation: f64,
}

/// A new run of Rectangle.
pub fn make_rectangle() -> Box<dyn Command> {
    Box::<RectangleCommand>::default()
}

impl RectangleCommand {
    /// The rectangle from `first` towards `other`: its vertices.
    fn vertices(&self, first: P2, other: P2) -> Result<Vec<Vertex>, String> {
        let local = turn(sub(other, first), -self.rotation);
        let (sx, sy) = match self.size {
            Some((l, w)) => (l.copysign(local[0]), w.copysign(local[1])),
            None => (local[0], local[1]),
        };
        if sx == 0.0 || sy == 0.0 || !sx.is_finite() || !sy.is_finite() {
            return Err(
                "The corners must differ in both directions: give another corner.".to_string(),
            );
        }
        let mut corners = [[0.0, 0.0], [sx, 0.0], [sx, sy], [0.0, sy]];
        // Counter-clockwise, so that the corners turn left.
        if sx * sy < 0.0 {
            corners.reverse();
        }
        let (short, n) = (sx.abs().min(sy.abs()), corners.len());
        let mut vertices = Vec::new();
        for i in 0..n {
            let (before, at, after) = (corners[(i + n - 1) % n], corners[i], corners[(i + 1) % n]);
            let back = unit(sub(before, at));
            let on = unit(sub(after, at));
            match self.corners {
                Corners::Square => vertices.push(Vertex::at(at)),
                Corners::Chamfer(a, b) => {
                    if a + b > short + 1e-12 * short {
                        return Err(
                            "The chamfers do not fit the rectangle: give a corner farther away."
                                .to_string(),
                        );
                    }
                    vertices.push(Vertex::at(add(at, scale(back, a))));
                    vertices.push(Vertex::at(add(at, scale(on, b))));
                }
                Corners::Fillet(r) => {
                    if 2.0 * r > short + 1e-12 * short {
                        return Err(
                            "The fillets do not fit the rectangle: give a corner farther away."
                                .to_string(),
                        );
                    }
                    let mut start = Vertex::at(add(at, scale(back, r)));
                    start.bulge = bulge_of(FRAC_PI_2);
                    vertices.push(start);
                    vertices.push(Vertex::at(add(at, scale(on, r))));
                }
            }
        }
        // Into the drawing: turned by Rotation, from the first corner.
        for v in &mut vertices {
            v.at = add(first, turn(v.at, self.rotation));
        }
        // Chamfer and fillet points of 0 fall on the corner: once only.
        vertices.dedup_by(|b, a| same_point(a.at, b.at));
        Ok(vertices)
    }

    fn length(value: &Value, what: &str) -> Result<f64, String> {
        match value {
            Value::Distance(d) if *d >= 0.0 => Ok(*d),
            Value::Distance(_) => Err(format!("A {what} cannot be negative.")),
            _ => Err("Give a length.".to_string()),
        }
    }
}

impl Command for RectangleCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        let (chamfer, fillet) = match self.corners {
            Corners::Chamfer(a, b) => ((a, b), 0.0),
            Corners::Fillet(r) => ((0.0, 0.0), r),
            Corners::Square => ((0.0, 0.0), 0.0),
        };
        match self.step {
            RectStep::First => Request::new(Ask::Point, "First corner point")
                .option("chamfer", "Chamfer")
                .option("fillet", "Fillet")
                .option("width", "Width"),
            RectStep::ChamferFirst => Request::new(Ask::Distance, "First chamfer distance")
                .default(Value::Distance(chamfer.0)),
            RectStep::ChamferSecond(first) => {
                Request::new(Ask::Distance, "Second chamfer distance")
                    .default(Value::Distance(first))
            }
            RectStep::Fillet => {
                Request::new(Ask::Distance, "Fillet radius").default(Value::Distance(fillet))
            }
            RectStep::Width => {
                Request::new(Ask::Distance, "Line width").default(Value::Distance(self.width))
            }
            RectStep::Other(first) => Request::new(Ask::Point, "Other corner point")
                .base(Some(first))
                .option("dimensions", "Dimensions")
                .option("rotation", "Rotation"),
            RectStep::Length(first) => {
                Request::new(Ask::Distance, "Length of the rectangle").base(Some(first))
            }
            RectStep::Breadth(first, _) => {
                Request::new(Ask::Distance, "Width of the rectangle").base(Some(first))
            }
            RectStep::Rotation(first) => Request::new(Ask::Angle, "Rotation angle")
                .base(Some(first))
                .default(Value::Angle(self.rotation)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if value == Value::Enter {
            return Ok(Step::Done);
        }
        self.step = match (self.step, value) {
            (RectStep::First, Value::Point(p)) => RectStep::Other(p),
            (RectStep::First, Value::Option(id)) => match id.as_str() {
                "chamfer" => RectStep::ChamferFirst,
                "fillet" => RectStep::Fillet,
                "width" => RectStep::Width,
                _ => return Err("This step has no such option.".to_string()),
            },
            (RectStep::ChamferFirst, v) => RectStep::ChamferSecond(Self::length(&v, "chamfer")?),
            (RectStep::ChamferSecond(a), v) => {
                let b = Self::length(&v, "chamfer")?;
                self.corners = if a == 0.0 && b == 0.0 {
                    Corners::Square
                } else {
                    Corners::Chamfer(a, b)
                };
                RectStep::First
            }
            (RectStep::Fillet, v) => {
                let r = Self::length(&v, "radius")?;
                self.corners = if r == 0.0 {
                    Corners::Square
                } else {
                    Corners::Fillet(r)
                };
                RectStep::First
            }
            (RectStep::Width, v) => {
                self.width = Self::length(&v, "width")?;
                RectStep::First
            }
            (RectStep::Other(first), Value::Point(p)) => {
                let vertices = self.vertices(first, p)?;
                add_entity(cx, closed(vertices, self.width))?;
                return Ok(Step::Done);
            }
            (RectStep::Other(first), Value::Option(id)) => match id.as_str() {
                "dimensions" => RectStep::Length(first),
                "rotation" => RectStep::Rotation(first),
                _ => return Err("This step has no such option.".to_string()),
            },
            (RectStep::Length(first), v) => {
                let l = Self::length(&v, "length")?;
                if l == 0.0 {
                    return Err("A length must be more than 0.".to_string());
                }
                RectStep::Breadth(first, l)
            }
            (RectStep::Breadth(first, l), v) => {
                let w = Self::length(&v, "width")?;
                if w == 0.0 {
                    return Err("A width must be more than 0.".to_string());
                }
                self.size = Some((l, w));
                RectStep::Other(first)
            }
            (RectStep::Rotation(first), Value::Angle(a)) => {
                self.rotation = a;
                RectStep::Other(first)
            }
            (RectStep::Rotation(_), _) => return Err("Give an angle.".to_string()),
            _ => return Err("Give a point.".to_string()),
        };
        Ok(Step::Next)
    }
}

// --- Polygon ----------------------------------------------------------------------------

/// What Polygon asks next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum PolygonStep {
    #[default]
    Sides,
    Center(usize),
    Kind(usize, P2),
    Radius(usize, P2, bool),
    EdgeFirst(usize),
    EdgeSecond(usize, P2),
}

/// The command `polygon`.
#[derive(Default)]
pub struct PolygonCommand {
    step: PolygonStep,
}

/// A new run of Polygon.
pub fn make_polygon() -> Box<dyn Command> {
    Box::<PolygonCommand>::default()
}

/// The most sides a polygon takes.
const MOST_SIDES: usize = 1024;

/// A regular polygon of `n` corners `radius` from `center`, the first at
/// `angle`, counter-clockwise.
fn regular(n: usize, center: P2, radius: f64, angle: f64) -> Vec<Vertex> {
    (0..n)
        .map(|i| Vertex::at(polar(center, radius, angle + TAU * i as f64 / n as f64)))
        .collect()
}

impl Command for PolygonCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.step {
            PolygonStep::Sides => {
                Request::new(Ask::Number, "Number of sides").default(Value::Number(4.0))
            }
            PolygonStep::Center(_) => {
                Request::new(Ask::Point, "Center of polygon").option("edge", "Edge")
            }
            PolygonStep::Kind(..) => Request::new(Ask::Choice, "Inscribed or circumscribed")
                .option("inscribed", "Inscribed in circle")
                .option("circumscribed", "Circumscribed about circle")
                .default(Value::Option("inscribed".to_string())),
            PolygonStep::Radius(_, center, _) => {
                Request::new(Ask::Distance, "Radius of circle").base(Some(center))
            }
            PolygonStep::EdgeFirst(_) => Request::new(Ask::Point, "First endpoint of edge"),
            PolygonStep::EdgeSecond(_, first) => {
                Request::new(Ask::Point, "Second endpoint of edge").base(Some(first))
            }
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if value == Value::Enter {
            return Ok(Step::Done);
        }
        self.step = match (self.step, value) {
            (PolygonStep::Sides, Value::Number(n)) => {
                if n.fract() != 0.0 || n < 3.0 || n > MOST_SIDES as f64 {
                    return Err(format!(
                        "A polygon has a whole number of sides from 3 to {MOST_SIDES}."
                    ));
                }
                PolygonStep::Center(n as usize)
            }
            (PolygonStep::Sides, _) => return Err("Give a number of sides.".to_string()),
            (PolygonStep::Center(n), Value::Point(c)) => PolygonStep::Kind(n, c),
            (PolygonStep::Center(n), Value::Option(id)) if id == "edge" => {
                PolygonStep::EdgeFirst(n)
            }
            (PolygonStep::Kind(n, c), Value::Option(id)) => {
                PolygonStep::Radius(n, c, id == "inscribed")
            }
            (PolygonStep::Kind(..), _) => {
                return Err("Choose Inscribed in circle or Circumscribed about circle.".to_string());
            }
            (PolygonStep::Radius(n, c, inscribed), Value::Distance(r)) => {
                if r <= 0.0 || !r.is_finite() {
                    return Err("A radius must be more than 0.".to_string());
                }
                // The bottom edge level: its corners either side of
                // straight down.
                let half = PI / n as f64;
                let radius = if inscribed { r } else { r / half.cos() };
                let vertices = regular(n, c, radius, -FRAC_PI_2 - half);
                add_entity(cx, closed(vertices, 0.0))?;
                return Ok(Step::Done);
            }
            (PolygonStep::Radius(..), _) => return Err("Give a radius.".to_string()),
            (PolygonStep::EdgeFirst(n), Value::Point(p)) => PolygonStep::EdgeSecond(n, p),
            (PolygonStep::EdgeSecond(n, a), Value::Point(b)) => {
                if same_point(a, b) {
                    return Err("An edge needs two different points.".to_string());
                }
                // The center on the edge's left, the corners from `a`.
                let side = dist(a, b);
                let half = PI / n as f64;
                let radius = side / 2.0 / half.sin();
                let middle = scale(add(a, b), 0.5);
                let inward = scale(unit([a[1] - b[1], b[0] - a[0]]), side / 2.0 / half.tan());
                let center = add(middle, inward);
                let vertices = regular(n, center, radius, angle_of(center, a));
                add_entity(cx, closed(vertices, 0.0))?;
                return Ok(Step::Done);
            }
            _ => return Err("Give a point.".to_string()),
        };
        Ok(Step::Next)
    }
}

// --- Revision cloud ---------------------------------------------------------------------

/// The bulge of a revision cloud's arcs: each turns a third of a circle,
/// bulging out.
fn cloud_bulge() -> f64 {
    bulge_of(TAU / 3.0)
}

/// A cloud round a polygon: each side cut into arcs of about `arc`
/// chord, bulging out.
fn cloud(points: &[P2], arc: f64) -> Vec<Vertex> {
    let mut points = points.to_vec();
    if area(&points) < 0.0 {
        points.reverse();
    }
    let n = points.len();
    let mut vertices = Vec::new();
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        let count = ((dist(a, b) / arc).round() as usize).max(1);
        for k in 0..count {
            let mut v = Vertex::at(add(a, scale(sub(b, a), k as f64 / count as f64)));
            v.bulge = cloud_bulge();
            vertices.push(v);
        }
    }
    vertices
}

/// What Revision Cloud asks next.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum CloudStep {
    #[default]
    Start,
    ArcLength,
    Corner(P2),
    Next,
}

/// The command `revcloud`.
#[derive(Default)]
pub struct RevisionCloudCommand {
    step: CloudStep,
    /// Polygonal, else Rectangular.
    polygonal: bool,
    arc: Option<f64>,
    points: Vec<P2>,
    entity: Option<Handle>,
}

/// A new run of Revision Cloud.
pub fn make_revision_cloud() -> Box<dyn Command> {
    Box::<RevisionCloudCommand>::default()
}

impl RevisionCloudCommand {
    /// The arcs' chord: the one given, else the classic one of the
    /// drawing's measurement (15 metric, 0.5 imperial).
    fn arc(&self, drafting: &Drafting, space: &SpaceId) -> f64 {
        self.arc
            .unwrap_or(match (space, drafting.header.measurement) {
                (SpaceId::Model, Measurement::Imperial) => 0.5,
                _ => 15.0,
            })
    }
}

impl Command for RevisionCloudCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        match self.step {
            CloudStep::Start => {
                let prompt = if self.polygonal {
                    "Start point"
                } else {
                    "First corner point"
                };
                Request::new(Ask::Point, prompt)
                    .option("arc", "Arc length")
                    .option("polygonal", "Polygonal")
                    .option("rectangular", "Rectangular")
            }
            CloudStep::ArcLength => Request::new(Ask::Distance, "Arc length")
                .default(Value::Distance(self.arc(drafting, space))),
            CloudStep::Corner(first) => {
                Request::new(Ask::Point, "Opposite corner point").base(Some(first))
            }
            CloudStep::Next => {
                Request::new(Ask::Point, "Next point").base(self.points.last().copied())
            }
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let arc = self.arc(cx.drafting, cx.space);
        match (self.step, value) {
            (CloudStep::Start, Value::Option(id)) => match id.as_str() {
                "arc" => self.step = CloudStep::ArcLength,
                "polygonal" => self.polygonal = true,
                "rectangular" => self.polygonal = false,
                _ => return Err("This step has no such option.".to_string()),
            },
            (CloudStep::Start, Value::Point(p)) => {
                self.points.push(p);
                self.step = if self.polygonal {
                    CloudStep::Next
                } else {
                    CloudStep::Corner(p)
                };
            }
            (CloudStep::ArcLength, Value::Distance(d)) => {
                if d <= 0.0 || !d.is_finite() {
                    return Err("An arc length must be more than 0.".to_string());
                }
                self.arc = Some(d);
                self.step = CloudStep::Start;
            }
            (CloudStep::Corner(a), Value::Point(c)) => {
                if a[0] == c[0] || a[1] == c[1] {
                    return Err(
                        "The corners must differ in both directions: give another corner."
                            .to_string(),
                    );
                }
                let corners = [a, [c[0], a[1]], c, [a[0], c[1]]];
                add_entity(cx, closed(cloud(&corners, arc), 0.0))?;
                return Ok(Step::Done);
            }
            (CloudStep::Next, Value::Point(p)) => {
                if self.points.iter().any(|q| same_point(*q, p)) {
                    return Err("Give a point not given before.".to_string());
                }
                self.points.push(p);
                if self.points.len() >= 3 {
                    let vertices = cloud(&self.points, arc);
                    put_entity(cx, &mut self.entity, closed(vertices, 0.0))?;
                }
            }
            (_, Value::Enter) => return Ok(Step::Done),
            (CloudStep::ArcLength, _) => return Err("Give a length.".to_string()),
            _ => return Err("Give a point.".to_string()),
        }
        Ok(Step::Next)
    }
}

// --- Wipeout ----------------------------------------------------------------------------

/// The command `wipeout`.
#[derive(Default)]
pub struct WipeoutCommand {
    points: Vec<P2>,
    entity: Option<Handle>,
}

/// A new run of Wipeout.
pub fn make_wipeout() -> Box<dyn Command> {
    Box::<WipeoutCommand>::default()
}

impl Command for WipeoutCommand {
    fn request(&self, _drafting: &Drafting, _space: &SpaceId) -> Request {
        match self.points.last() {
            None => Request::new(Ask::Point, "First point"),
            Some(last) => Request::new(Ask::Point, "Next point").base(Some(*last)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match value {
            Value::Point(p) => {
                if self.points.iter().any(|q| same_point(*q, p)) {
                    return Err("Give a point not given before.".to_string());
                }
                self.points.push(p);
                if self.points.len() >= 3 {
                    let kind = EntityKind::Wipeout(Wipeout::new(self.points.clone()));
                    put_entity(cx, &mut self.entity, kind)?;
                }
                Ok(Step::Next)
            }
            Value::Enter => Ok(Step::Done),
            _ => Err("Give a point.".to_string()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::draw::testing::{Typist, near, near_p, options, prompt};
    use super::*;

    fn polyline(t: &Typist) -> Polyline {
        match t.last() {
            EntityKind::Polyline(p) => p,
            other => panic!("not a polyline: {other:?}"),
        }
    }

    fn wipeout(t: &Typist) -> Wipeout {
        match t.last() {
            EntityKind::Wipeout(w) => w,
            other => panic!("not a wipeout: {other:?}"),
        }
    }

    fn corners(p: &Polyline) -> Vec<P2> {
        p.vertices.iter().map(|v| v.at).collect()
    }

    #[test]
    fn rectangle_plain_dimensions_rotation_fillet_and_chamfer() {
        let mut t = Typist::new();
        let r = t.typed("rec");
        assert_eq!(r.command.as_deref(), Some("rectangle"));
        assert_eq!(options(&r), ["chamfer", "fillet", "width"]);
        let r = t.typed_all(&["0,0", "20,10"]);
        assert!(r.ended.is_some() && r.before.is_some());
        let p = polyline(&t);
        assert!(p.closed);
        assert_eq!(
            corners(&p),
            [[0.0, 0.0], [20.0, 0.0], [20.0, 10.0], [0.0, 10.0]]
        );
        // Dimensions: 30 by 5, to the lower left of the first corner.
        t.typed_all(&["rec", "0,0", "d", "30", "5", "-1,-1"]);
        let c = corners(&polyline(&t));
        assert_eq!(c.len(), 4);
        assert!(c.iter().any(|p| near_p(*p, [-30.0, -5.0])), "{c:?}");
        // Turned a quarter, 20 by 10: 20 along y, 10 along x towards the
        // other corner.
        t.typed_all(&["rec", "0,0", "r", "90", "d", "20", "10", "1,1"]);
        let c = corners(&polyline(&t));
        assert!(c.iter().any(|p| near_p(*p, [10.0, 20.0])), "{c:?}");
        assert!(c.iter().any(|p| near_p(*p, [0.0, 20.0])), "{c:?}");
        // Fillet 2: eight vertices, every second an arc of a quarter turn.
        t.typed_all(&["rec", "f", "2", "0,0", "20,10"]);
        let p = polyline(&t);
        assert_eq!(p.vertices.len(), 8);
        assert!(near(p.vertices[0].bulge, bulge_of(FRAC_PI_2)));
        assert!(near_p(p.vertices[0].at, [0.0, 2.0]) && near_p(p.vertices[1].at, [2.0, 0.0]));
        // Chamfer 1 and 3, width 0.5.
        t.typed_all(&["rec", "c", "1", "3", "w", "0.5", "0,0", "20,10"]);
        let p = polyline(&t);
        assert_eq!(p.vertices.len(), 8);
        assert!(near(p.width, 0.5));
        assert!(p.vertices.iter().all(|v| v.bulge == 0.0));
        // Too big a fillet is refused.
        t.typed_all(&["rec", "f", "8", "0,0"]);
        let r = t.typed("20,10");
        assert!(r.message.unwrap().contains("do not fit"));
    }

    #[test]
    fn polygon_inscribed_circumscribed_and_by_edge() {
        let mut t = Typist::new();
        let r = t.typed("pol");
        assert_eq!(r.command.as_deref(), Some("polygon"));
        let r = t.typed_all(&["6", "0,0"]);
        assert_eq!(prompt(&r), "Inscribed or circumscribed");
        // Enter takes Inscribed.
        t.enter();
        t.typed("10");
        let p = polyline(&t);
        assert_eq!(p.vertices.len(), 6);
        assert!(
            p.vertices
                .iter()
                .all(|v| near(dist(v.at, [0.0, 0.0]), 10.0))
        );
        // The bottom edge level.
        assert!(near(p.vertices[0].at[1], p.vertices[1].at[1]));
        // A square about a circle of 5: corners at ±5.
        t.typed_all(&["pol", "4", "0,0", "c", "5"]);
        let c = corners(&polyline(&t));
        assert!(c.iter().any(|p| near_p(*p, [5.0, 5.0])), "{c:?}");
        // A square on the edge 0,0 to 10,0: above it.
        t.typed_all(&["pol", "4", "e", "0,0", "10,0"]);
        let c = corners(&polyline(&t));
        assert!(near_p(c[0], [0.0, 0.0]), "{c:?}");
        assert!(c.iter().any(|p| near_p(*p, [10.0, 10.0])), "{c:?}");
        t.typed("pol");
        let r = t.typed("2");
        assert!(r.message.unwrap().contains("3 to"));
    }

    #[test]
    fn revision_cloud_round_a_rectangle_and_a_polygon() {
        let mut t = Typist::new();
        let r = t.typed("revcloud");
        assert_eq!(r.command.as_deref(), Some("revcloud"));
        let r = t.typed_all(&["a", "10", "0,0"]);
        assert_eq!(prompt(&r), "Opposite corner point");
        let r = t.typed("40,20");
        assert!(r.ended.is_some());
        // 40 by 20 in arcs of 10: 4 + 2 + 4 + 2.
        let p = polyline(&t);
        assert!(p.closed);
        assert_eq!(p.vertices.len(), 12);
        assert!(p.vertices.iter().all(|v| v.bulge > 0.0));
        // Polygonal: the cloud from the third point, one entity.
        let before = t.kinds().len();
        t.typed_all(&["revcloud", "p", "0,0", "30,0", "30,30"]);
        assert_eq!(t.kinds().len(), before + 1);
        t.typed("0,30");
        let r = t.enter();
        assert!(r.ended.is_some());
        assert_eq!(t.kinds().len(), before + 1);
        // Four sides of 30, each two arcs of the metric length, 15.
        let p = polyline(&t);
        assert_eq!(p.vertices.len(), 8);
        assert!(p.vertices.iter().all(|v| v.bulge > 0.0));
    }

    #[test]
    fn wipeout_from_its_third_point() {
        let mut t = Typist::new();
        t.typed_all(&["wipeout", "0,0", "10,0"]);
        assert!(t.kinds().is_empty());
        t.typed("10,10");
        assert_eq!(wipeout(&t).boundary.len(), 3);
        assert_eq!(t.kinds().len(), 1);
        t.typed("0,10");
        let r = t.enter();
        assert!(r.ended.is_some() && r.before.is_some());
        assert_eq!(wipeout(&t).boundary.len(), 4);
        assert_eq!(t.kinds().len(), 1);
    }
}
