// SPDX-License-Identifier: MIT
//! Positions the file gives by expressions (mitcad#7141): a primitive's
//! corner, base or centre, a hole's point, a coil's base, an axis's
//! origin, a cell grid's anchor, a plane's origin. They keep following
//! their parameters in MitCad.
//!
//! A coordinate is a sum of the file's expressions times numbers and a
//! constant ([`Linear`]): turned into a plane's coordinates, moved by half
//! a box's size, dropped onto a line. A sum without a parameter is a plain
//! number and stays one, without a parameter of its own. MitCad's features
//! that take values for a position get the sums; those that take a point,
//! an axis or a plane get hidden construction geometry made of them:
//!
//! - a point: a construction point by `coordinates` in the component's own
//!   frame;
//! - an axis through it: `parallel_through_point`;
//! - a plane at it with the file's axes: `three_points`, the point and the
//!   ends of the two axes;
//! - a direction given by expressions: the axis through two points
//!   (`two_points`), the position and the position moved by the direction.
//!
//! The helpers are added before the slots of the feature that uses them:
//! adding a feature takes every pending slot as made
//! ([`super::params::Params::adopt`]).
//!
//! Distances from edges of a face (a hole's, a cylinder's, a cone's
//! `references`) are MitCad's `at` placement on the face ([`edges`]).

use mitcad_model::features::PlaceAt;
use mitcad_model::{ComponentUid, GeomRef, Kernel};
use mitcad_solidcraft::Feature;
use mitcad_solidcraft::expr::{literal, references};
use mitcad_solidcraft::inputs::Kind;
use mitcad_solidcraft::kinds::{EdgeDistance, Expr};
use serde_json::{Value, json};

use super::params::Reads;
use super::{Importer, NotMapped};
use mitcad_import_base::geom::{add, cross, distance, dot, norm, scale, sub, unit};

type Vec3 = [f64; 3];

/// A factor smaller than this is a turned axis's rounding, not a part of
/// the sum.
const NO_FACTOR: f64 = 1e-15;

/// The import's geometric tolerance (mm): how far MitCad's place of a
/// hole's or a cylinder's centre may lie from the file's.
const SAME_PLACE: f64 = 0.01;

/// A length: numbers times MitCad expressions, and a constant (mm).
#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct Linear {
    terms: Vec<(f64, String)>,
    constant: f64,
}

impl Linear {
    pub fn number(constant: f64) -> Self {
        Self {
            terms: Vec::new(),
            constant,
        }
    }

    /// One MitCad expression.
    pub fn term(expression: impl Into<String>) -> Self {
        Self {
            terms: vec![(1.0, expression.into())],
            constant: 0.0,
        }
    }

    pub fn is_number(&self) -> bool {
        self.terms.is_empty()
    }

    pub fn plus(&self, other: &Linear) -> Linear {
        let mut sum = self.clone();
        for (factor, e) in &other.terms {
            match sum.terms.iter_mut().find(|(_, own)| own == e) {
                Some((own, _)) => *own += factor,
                None => sum.terms.push((*factor, e.clone())),
            }
        }
        sum.terms.retain(|(factor, _)| factor.abs() > NO_FACTOR);
        sum.constant += other.constant;
        sum
    }

    pub fn times(&self, by: f64) -> Linear {
        if by.abs() <= NO_FACTOR {
            return Linear::default();
        }
        Linear {
            terms: self
                .terms
                .iter()
                .map(|(factor, e)| (factor * by, e.clone()))
                .collect(),
            constant: self.constant * by,
        }
    }

    pub fn minus(&self, other: &Linear) -> Linear {
        self.plus(&other.times(-1.0))
    }

    /// The sum in MitCad's expression language.
    pub fn expression(&self) -> String {
        if self.terms.is_empty() {
            return format!("{} mm", self.constant);
        }
        // One expression alone stays as the file has it.
        if let [(factor, e)] = self.terms.as_slice()
            && *factor == 1.0
            && self.constant == 0.0
        {
            return e.clone();
        }
        let mut out = String::new();
        for (factor, e) in &self.terms {
            let sign = match (out.is_empty(), *factor < 0.0) {
                (true, true) => "-",
                (true, false) => "",
                (false, true) => " - ",
                (false, false) => " + ",
            };
            out.push_str(sign);
            if factor.abs() != 1.0 {
                out.push_str(&format!("{} * ", factor.abs()));
            }
            if mitcad_model::expr::is_valid_name(e) {
                out.push_str(e);
            } else {
                out.push_str(&format!("({e})"));
            }
        }
        if self.constant != 0.0 {
            let sign = if self.constant < 0.0 { "-" } else { "+" };
            out.push_str(&format!(" {sign} {} mm", self.constant.abs()));
        }
        out
    }
}

/// A point of the file: its coordinates in the feature's component, and
/// where they are now.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Position {
    pub at: [Linear; 3],
    pub now: Vec3,
}

impl Position {
    pub fn fixed(p: Vec3) -> Self {
        Self {
            at: p.map(Linear::number),
            now: p,
        }
    }

    /// No coordinate follows a parameter.
    pub fn is_fixed(&self) -> bool {
        self.at.iter().all(Linear::is_number)
    }

    /// Its coordinate along `v`.
    pub fn along(&self, v: Vec3) -> Linear {
        (0..3).fold(Linear::default(), |sum, i| {
            sum.plus(&self.at[i].times(v[i]))
        })
    }

    /// Moved by `d` (now `now`) along `v`.
    pub fn moved(&self, v: Vec3, d: &Linear, now: f64) -> Position {
        Position {
            at: std::array::from_fn(|i| self.at[i].plus(&d.times(v[i]))),
            now: add(self.now, scale(v, now)),
        }
    }

    /// Its foot on the line through `self` along the unit direction `d`
    /// nearest to `p`.
    pub fn foot_of(&self, d: Vec3, p: Vec3) -> Position {
        let along = Position::fixed(p).along(d).minus(&self.along(d));
        self.moved(d, &along, dot(sub(p, self.now), d))
    }
}

/// A direction of the file: where it points now, and its components where
/// one of them follows a parameter (unitless MitCad expressions).
#[derive(Debug, Clone)]
pub(crate) struct Direction {
    pub now: Vec3,
    pub follows: Option<[String; 3]>,
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// A length expression of the file as a sum. One without a parameter
    /// in it is a number.
    pub(super) fn linear(&mut self, e: &str) -> Result<Linear, String> {
        self.linear_in(e, &Reads::Feature(Kind::Length))
    }

    /// [`Self::linear`] of an expression the file has elsewhere.
    pub(super) fn linear_in(&mut self, e: &str, reads: &Reads) -> Result<Linear, String> {
        if let Some(v) = literal(e, 1.0) {
            return Ok(Linear::number(v));
        }
        if references(e).is_empty() {
            let v = self.params.value_in(self.doc, e, Kind::Length, reads)?;
            return Ok(Linear::number(v));
        }
        Ok(Linear::term(self.params.expression(self.doc, e, reads)?))
    }

    /// A feature input as a sum that follows it: its named value is made
    /// first, as a user parameter the feature's own slot then uses.
    pub(super) fn input_linear(&mut self, f: &Feature, pointer: &str) -> Result<Linear, String> {
        let (name, expr) = self.input(f, pointer);
        let expr = expr.ok_or_else(|| format!("{} has no {pointer}", f.name))?;
        match name {
            Some(name) => {
                self.params.ensure(self.doc, &name)?;
                Ok(Linear::term(self.params.mitcad_name(&name)))
            }
            None => self.linear(&expr),
        }
    }

    /// A point of three length expressions.
    pub(super) fn position(&mut self, at: &[Expr; 3]) -> Result<Position, String> {
        let mut sums: [Linear; 3] = Default::default();
        let mut now = [0.0; 3];
        for (i, e) in at.iter().enumerate() {
            sums[i] = self.linear(e.as_str())?;
            now[i] = self.eval(e.as_str(), Kind::Length)?;
        }
        Ok(Position { at: sums, now })
    }

    /// A direction of three unitless expressions.
    pub(super) fn direction(&mut self, d: &[Expr; 3]) -> Result<Direction, String> {
        let mut now = [0.0; 3];
        let mut own: [String; 3] = Default::default();
        for (i, e) in d.iter().enumerate() {
            now[i] = self.eval(e.as_str(), Kind::Unitless)?;
            own[i] =
                self.params
                    .expression(self.doc, e.as_str(), &Reads::Feature(Kind::Unitless))?;
        }
        let follows = d.iter().any(|e| !references(e.as_str()).is_empty());
        Ok(Direction {
            now: unit(now).ok_or("a direction of no length")?,
            follows: follows.then_some(own),
        })
    }

    /// A coordinate a MitCad feature takes: a number, or the value of a
    /// sum in a slot of its own.
    pub(super) fn coordinate(&mut self, sum: &Linear) -> Value {
        if sum.is_number() {
            json!(sum.constant)
        } else {
            json!(self.params.unnamed(self.doc, &sum.expression()))
        }
    }

    /// `p` as a point reference: the point itself, or a hidden
    /// construction point that follows its coordinates.
    pub(super) fn point_reference(
        &mut self,
        p: &Position,
        component: ComponentUid,
    ) -> Result<Value, String> {
        if p.is_fixed() {
            return Ok(json!({"point": p.now}));
        }
        let [x, y, z] = std::array::from_fn(|i| p.at[i].expression());
        let def = json!({"type": "construction_point", "definition": {"type": "coordinates",
            "frame": "origin", "x": self.params.unnamed(self.doc, &x),
            "y": self.params.unnamed(self.doc, &y), "z": self.params.unnamed(self.doc, &z)}});
        Ok(json!(self.add_helper(&def, component)?.to_string()))
    }

    /// The line through `p` along `d` as an axis reference: fixed, or a
    /// hidden construction axis through the point.
    pub(super) fn axis_reference(
        &mut self,
        p: &Position,
        d: Vec3,
        component: ComponentUid,
    ) -> Result<Value, String> {
        if p.is_fixed() {
            return Ok(json!({"origin": p.now, "direction": d}));
        }
        let point = self.point_reference(p, component)?;
        self.axis_through(&point, d, component)
    }

    /// The hidden axis through a point reference along `d`.
    pub(super) fn axis_through(
        &mut self,
        point: &Value,
        d: Vec3,
        component: ComponentUid,
    ) -> Result<Value, String> {
        let def = json!({"type": "construction_axis", "definition": {
            "type": "parallel_through_point",
            "line": {"origin": [0.0, 0.0, 0.0], "direction": d}, "point": point}});
        Ok(json!(self.add_helper(&def, component)?.to_string()))
    }

    /// The point where the line through `p` along `d` meets the plane or
    /// planar face `on`, found again on every recompute.
    pub(super) fn dropped_onto(
        &mut self,
        p: &Position,
        d: Vec3,
        on: &Value,
        component: ComponentUid,
    ) -> Result<Value, String> {
        let line = self.axis_reference(p, d, component)?;
        let def = json!({"type": "construction_point", "definition": {
            "type": "edge_and_plane", "line": line, "plane": on}});
        Ok(json!(self.add_helper(&def, component)?.to_string()))
    }

    /// The definition of the plane at `p` with the unit axes `x` and `y`
    /// (at right angles): through the point and the ends of both.
    pub(super) fn plane_at(
        &mut self,
        p: &Position,
        x: Vec3,
        y: Vec3,
        component: ComponentUid,
    ) -> Result<Value, String> {
        let one = Linear::number(1.0);
        let origin = self.point_reference(p, component)?;
        let along_x = self.point_reference(&p.moved(x, &one, 1.0), component)?;
        let along_y = self.point_reference(&p.moved(y, &one, 1.0), component)?;
        Ok(
            json!({"type": "three_points", "point1": origin, "point2": along_x,
            "point3": along_y}),
        )
    }

    /// The plane square to a direction that follows its parameters, through
    /// `p`: normal to the line from the point to the point moved by the
    /// direction. The point and the plane.
    pub(super) fn plane_square_to(
        &mut self,
        p: &Position,
        components: &[String; 3],
        component: ComponentUid,
    ) -> Result<(Value, Value), String> {
        let from = self.point_reference(p, component)?;
        let mut tip = p.clone();
        for (sum, e) in tip.at.iter_mut().zip(components) {
            *sum = sum.plus(&Linear::term(format!("({e}) * 1 mm")));
        }
        let to = self.point_reference(&tip, component)?;
        let axis = self.add_helper(
            &json!({"type": "construction_axis", "definition": {"type": "two_points",
                "point1": from, "point2": to}}),
            component,
        )?;
        let plane = self.add_helper(
            &json!({"type": "construction_plane", "definition": {"type": "normal_to_line",
                "line": axis.to_string(), "point": from}}),
            component,
        )?;
        Ok((from, json!(plane.to_string())))
    }

    /// The `at` placement of a hole, a cylinder or a cone placed by
    /// distances from one or two straight edges of its face (formats 35, 41
    /// and 78), or on the centre of a round one (format 77). `placed` is
    /// where the file placed it, on the face; `into` the direction into the
    /// face.
    ///
    /// SolidCraft measures each distance from the edge's line in the face's
    /// plane, towards the face, and never backwards (`ReferenceFrame` in
    /// its `crates/doc/src/hole_reference.rs`): so the side is the one the
    /// file's point lies on. MitCad's positive side is that of the face's
    /// middle; where that is the other one (a face with a notch) the slot
    /// is the distance turned over. With one edge the point keeps its place
    /// along the edge: MitCad's second line is the one through the file's
    /// point square to the edge. The place MitCad gives is compared with
    /// the file's before the feature is made.
    pub(super) fn at_edges(
        &mut self,
        f: &Feature,
        references: &[EdgeDistance],
        placed: &Position,
        into: Vec3,
        component: ComponentUid,
    ) -> Result<Value, NotMapped> {
        let (body, face) = self.face_named(
            component,
            None,
            placed.now,
            f.face_names.first().map(String::as_str),
        )?;
        let on_face = json!({"body": body.to_string(), "face": face});
        let plane = self.mitcad_frame(&on_face)?;
        let normal = plane.normal();
        if let [
            EdgeDistance {
                edge,
                circle: Some(offset),
                ..
            },
        ] = references
        {
            return self.at_circle(f, *edge, offset, &on_face, into, component);
        }
        if references.iter().any(|r| r.circle.is_some()) {
            return Err("a reference circle is the only reference".into());
        }
        let onto = |p: Vec3| sub(p, scale(normal, dot(sub(p, plane.o), normal)));
        let start = onto(placed.now);
        // The face's own body, whose edges they are.
        let own = self
            .bodies
            .iter()
            .find(|(_, uid)| **uid == body)
            .map(|(name, _)| name.clone());
        // Each edge: its reference, a point of its line in the plane, the
        // way its distance grows, and the distance now.
        let mut lines: Vec<(Value, Vec3, Vec3, f64)> = Vec::new();
        for (i, r) in references.iter().enumerate() {
            let (on, edge) = self.edge_named(
                component,
                own.as_deref(),
                r.edge,
                f.edge_names.get(i).map(String::as_str),
            )?;
            let reference = json!({"body": on.to_string(), "edge": edge});
            let geom: GeomRef =
                serde_json::from_value(reference.clone()).map_err(|e| e.to_string())?;
            let line = self.doc.resolve_axis(&geom)?;
            let across = unit(cross(normal, line.direction))
                .ok_or("an edge it is measured from runs square to its face")?;
            let foot = onto(line.origin);
            let side = dot(sub(start, foot), across);
            // On the line itself the face's middle tells the side, as
            // MitCad takes it.
            let toward = if side < -1e-9 {
                scale(across, -1.0)
            } else if side > 1e-9 {
                across
            } else {
                let middle = self.face_middle(&on_face).unwrap_or(start);
                if dot(sub(middle, foot), across) < 0.0 {
                    scale(across, -1.0)
                } else {
                    across
                }
            };
            let d = self.eval(r.distance.as_str(), Kind::Length)?;
            if d < 0.0 {
                return Err("a distance from an edge is negative".into());
            }
            lines.push((reference, foot, toward, d));
        }
        // Where the file puts the centre now.
        let gap =
            |(_, foot, toward, d): &(Value, Vec3, Vec3, f64)| d - dot(sub(start, *foot), *toward);
        let expected = match lines.as_slice() {
            [a] => add(start, scale(a.2, gap(a))),
            [a, b] => {
                let e2 = cross(normal, a.2);
                let across = dot(b.2, e2);
                if across.abs() < 1e-6 {
                    return Err("the edges it is measured from are parallel".into());
                }
                let second = (gap(b) - gap(a) * dot(a.2, b.2)) / across;
                add(start, add(scale(a.2, gap(a)), scale(e2, second)))
            }
            _ => return Err("it is measured from more than two edges".into()),
        };
        let second = match lines.get(1) {
            Some((reference, ..)) => reference.clone(),
            None => self.square_to_edge(&lines[0].0, placed, &on_face, component)?,
        };
        // MitCad's positive side of each line, read from its own placement:
        // the way the place moves when that distance grows from nothing.
        // Where it is the other side, the distance is turned over.
        let place = |one: f64, two: f64| -> Result<Vec3, String> {
            let at: PlaceAt<f64> = serde_json::from_value(json!({"face": on_face,
                "edge1": lines[0].0, "offset1": one,
                "edge2": second, "offset2": two}))
            .map_err(|e| e.to_string())?;
            Ok(self.doc.place_frame(&at)?.frame.origin)
        };
        let corner = place(0.0, 0.0)?;
        let mut turned = [false; 2];
        for (k, (_, _, toward, _)) in lines.iter().enumerate() {
            let grown = if k == 0 {
                place(1.0, 0.0)?
            } else {
                place(0.0, 1.0)?
            };
            turned[k] = dot(sub(grown, corner), *toward) < 0.0;
        }
        let signed = |k: usize| {
            let d = lines.get(k).map_or(0.0, |l| l.3);
            if turned[k] { -d } else { d }
        };
        if distance(place(signed(0), signed(1))?, expected) > SAME_PLACE {
            return Err(
                "its distances from the edges do not lead to the place the file gives it".into(),
            );
        }
        let mut offsets = Vec::new();
        for (k, over) in turned.iter().enumerate().take(lines.len()) {
            let pointer = format!("/references/{k}/distance");
            offsets.push(if *over {
                self.slot_of(f, &pointer, |n| format!("-{n}"))?
            } else {
                self.slot(f, &pointer)?
            });
        }
        if offsets.len() == 1 {
            offsets.push(self.params.unnamed(self.doc, "0 mm"));
        }
        Ok(
            json!({"face": on_face, "edge1": lines[0].0, "offset1": offsets[0],
            "edge2": second, "offset2": offsets[1]}),
        )
    }

    /// The hidden axis in the face's plane, square to `edge`, through the
    /// file's point.
    fn square_to_edge(
        &mut self,
        edge: &Value,
        placed: &Position,
        face: &Value,
        component: ComponentUid,
    ) -> Result<Value, String> {
        let point = self.point_reference(placed, component)?;
        let across = self.add_helper(
            &json!({"type": "construction_plane", "definition": {"type": "normal_to_line",
                "line": edge, "point": point}}),
            component,
        )?;
        let axis = self.add_helper(
            &json!({"type": "construction_axis", "definition": {"type": "two_planes",
                "plane1": face, "plane2": across.to_string()}}),
            component,
        )?;
        Ok(json!(axis.to_string()))
    }

    /// On a round edge's centre moved by the file's offsets (`circle_frame`
    /// in SolidCraft's `hole_reference.rs`: x the component's X square to
    /// the axis, else its Y; y the axis out of the material crossed with
    /// x), dropped onto the face along the drill.
    fn at_circle(
        &mut self,
        f: &Feature,
        pick: Vec3,
        offset: &mitcad_solidcraft::kinds::CircleOffset,
        face: &Value,
        into: Vec3,
        component: ComponentUid,
    ) -> Result<Value, NotMapped> {
        let (body, edge) = self.edge_named(
            component,
            None,
            pick,
            f.edge_names.first().map(String::as_str),
        )?;
        let round = json!({"body": body.to_string(), "edge": edge});
        let geom: GeomRef = serde_json::from_value(round.clone()).map_err(|e| e.to_string())?;
        let axis = self.doc.resolve_axis(&geom)?;
        if unit(axis.direction).is_none_or(|d| dot(d, into).abs() < 1.0 - 1e-6) {
            return Err("the round edge it is centered on is not square to it".into());
        }
        let out = scale(into, -1.0);
        let centre = self.add_helper(
            &json!({"type": "construction_point", "definition": {"type": "center",
                "entity": round}}),
            component,
        )?;
        // MitCad's frame of a plane has the same x axis (the model's X laid
        // in the plane, its Y where X is square to it).
        let frame = self.add_helper(
            &json!({"type": "construction_plane", "definition": {"type": "normal_to_line",
                "line": {"origin": [0.0, 0.0, 0.0], "direction": out},
                "point": centre.to_string()}}),
            component,
        )?;
        let moved = [&offset.x, &offset.y]
            .iter()
            .any(|e| literal(e.as_str(), 1.0) != Some(0.0));
        let point = if moved {
            let x = self.slot(f, "/references/0/circle/x")?;
            let y = self.slot(f, "/references/0/circle/y")?;
            let z = self.params.unnamed(self.doc, "0 mm");
            self.add_helper(
                &json!({"type": "construction_point", "definition": {"type": "coordinates",
                    "frame": frame.to_string(), "x": x, "y": y, "z": z}}),
                component,
            )?
        } else {
            centre
        };
        let line = self.axis_through(&json!(point.to_string()), out, component)?;
        let on = self.add_helper(
            &json!({"type": "construction_point", "definition": {"type": "edge_and_plane",
                "line": line, "plane": face}}),
            component,
        )?;
        Ok(json!({"point": on.to_string(), "plane": face}))
    }

    /// A point in the middle of a planar face, as MitCad takes it.
    pub(super) fn face_middle(&self, face: &Value) -> Option<Vec3> {
        let body = face.get("body")?.as_str()?.parse().ok()?;
        let name: mitcad_model::FaceName = face.get("face")?.as_str()?.parse().ok()?;
        self.doc
            .kernel()
            .face_plane(self.doc.body_shape(body)?, &name)
            .ok()
            .map(|p| p.origin)
    }
}

/// Whether two unit directions are the same.
pub(crate) fn same_direction(a: Vec3, b: Vec3) -> bool {
    norm(sub(a, b)) < 1e-9
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A sum is written so that it reads as one value; one without terms is
    /// a number.
    #[test]
    fn sums_are_written_as_expressions() {
        let l = Linear::term("L");
        let half = l.times(-0.5);
        assert_eq!(half.expression(), "-0.5 * L");
        let sum = Linear::term("a + b")
            .plus(&half)
            .plus(&Linear::number(-3.0));
        assert_eq!(sum.expression(), "(a + b) - 0.5 * L - 3 mm");
        assert_eq!(Linear::term("a + b").expression(), "a + b");
        assert!(Linear::number(4.0).is_number());
        assert_eq!(Linear::number(4.0).expression(), "4 mm");
        // Terms that cancel leave the constant.
        assert_eq!(sum.minus(&sum), Linear::default());
    }

    #[test]
    fn a_foot_on_a_line_keeps_what_follows() {
        let line = Position {
            at: [Linear::term("w"), Linear::number(2.0), Linear::number(0.0)],
            now: [10.0, 2.0, 0.0],
        };
        // Along z only the picked point's height counts.
        let foot = line.foot_of([0.0, 0.0, 1.0], [0.0, 0.0, 7.0]);
        assert_eq!(foot.now, [10.0, 2.0, 7.0]);
        assert_eq!(foot.at[0].expression(), "w");
        assert_eq!(foot.at[2], Linear::number(7.0));
        // Along x the line's own x drops out.
        let foot = line.foot_of([1.0, 0.0, 0.0], [4.0, 0.0, 0.0]);
        assert_eq!(foot.now, [4.0, 2.0, 0.0]);
        assert!(foot.is_fixed(), "{foot:?}");
    }
}
