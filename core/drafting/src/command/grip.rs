// SPDX-License-Identifier: MIT
//! Grip Edit (mitcad#4739): the hot grip's modes, as the view starts them
//! when a grip of the selection is clicked. The selected entities (the
//! selection there is, given at once), then the hot grip; then the grip
//! stretches the entities it is on, or moves, turns, scales or mirrors
//! every selected entity about it. Enter goes on to the next mode
//! (Stretch, Move, Rotate, Scale, Mirror, around again); each mode is also
//! an option. Every value can be typed while dragging: a distance towards
//! the pointer (direct distance), coordinates, an angle, a factor.
//!
//! A polyline's grip has its own options too (mitcad#5221): a vertex grip
//! Add Vertex (a point: a vertex there after it) and Remove Vertex, a
//! segment's middle grip Add Vertex and Convert to Arc (a point the arc
//! runs through) or Convert to Line; they edit the first selected polyline
//! with a grip there.
//!
//! Move, Rotate, Scale and Mirror are the modify commands' own transform
//! ([`crate::modify::transform`]): what they refuse, how a mirrored text
//! reads (`$MIRRTEXT`), a dimension's block, extended data and annotative
//! representations go as with Move. Every mode, Stretch too, makes the
//! associative hatches of what it changed follow
//! ([`crate::hatch::follow::follow_edited`]).
//!
//! A dynamic block reference's own grips (mitcad#5230,
//! [`crate::dynamic::dynamic_grips`]) set its values instead, each one
//! undo step: a distance's grip asks for the point it is dragged to and
//! sets the distance there, snapped to what the parameter takes; a flip's
//! grip flips it at once; a lookup's or visibility's grip offers its rows
//! or states as options, the one the reference holds the default; a base
//! point's grip moves the reference as its insertion grip does. They have
//! no modes: Enter ends.

use mitcad_geom2d::geometry::P2;

use super::dynamic_cmd::text_step;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::dynamic::layout::ParameterKind;
use crate::dynamic::{
    DynamicGrip, DynamicValue, GripShape, dynamic_grips, flipped_value, grip_choices, grip_value,
    set_dynamic_value,
};
use crate::entity::{Entity, EntityKind};
use crate::grips::{GRIP_LIMIT, PolylineGrip, grips, polyline_grip, stretch};
use crate::handle::Handle;
use crate::hatch::follow::follow_edited;
use crate::modify;
use crate::select::selectable;
use crate::space::{Drafting, SpaceId};
use crate::transform::Similarity;

/// What the hot grip does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Mode {
    #[default]
    Stretch,
    Move,
    Rotate,
    Scale,
    Mirror,
}

impl Mode {
    const ALL: [Mode; 5] = [
        Mode::Stretch,
        Mode::Move,
        Mode::Rotate,
        Mode::Scale,
        Mode::Mirror,
    ];

    fn id(self) -> &'static str {
        match self {
            Mode::Stretch => "stretch",
            Mode::Move => "move",
            Mode::Rotate => "rotate",
            Mode::Scale => "scale",
            Mode::Mirror => "mirror",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Mode::Stretch => "Stretch",
            Mode::Move => "Move",
            Mode::Rotate => "Rotate",
            Mode::Scale => "Scale",
            Mode::Mirror => "Mirror",
        }
    }

    fn next(self) -> Mode {
        let i = Mode::ALL.iter().position(|m| *m == self).unwrap_or(0);
        Mode::ALL[(i + 1) % Mode::ALL.len()]
    }

    fn of_id(id: &str) -> Option<Mode> {
        Mode::ALL.iter().copied().find(|m| m.id() == id)
    }
}

/// A polyline grip's option that asks for a point (mitcad#5221).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PolylinePoint {
    /// Add Vertex: where the new vertex goes.
    AddVertex,
    /// Convert to Arc: a point the arc runs through.
    ConvertToArc,
}

/// A dynamic block reference's grip made hot (mitcad#5230).
#[derive(Clone)]
struct DynamicHot {
    reference: Handle,
    grip: DynamicGrip,
}

/// The command `grip_edit`.
#[derive(Default)]
pub struct GripCommand {
    /// The selected entities it edits.
    selected: Option<Vec<Handle>>,
    /// The hot grip.
    grip: Option<P2>,
    mode: Mode,
    /// A polyline grip's option waiting for its point.
    pending: Option<PolylinePoint>,
    /// The hot grip when it is a dynamic block reference's own.
    dynamic: Option<DynamicHot>,
}

/// A new run of Grip Edit.
pub fn make_grip_edit() -> Box<dyn Command> {
    Box::<GripCommand>::default()
}

/// How near a point is to a grip to be on it: the grip's own coordinates,
/// as the view gives them, within rounding.
fn on_grip(a: P2, b: P2) -> bool {
    let scale = 1.0 + a[0].abs().max(a[1].abs());
    (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-9 * scale
}

/// The selected entities of the space, as they are now.
fn entities(drafting: &Drafting, space: &SpaceId, handles: &[Handle]) -> Vec<Entity> {
    let Some(store) = drafting.space(space) else {
        return Vec::new();
    };
    handles
        .iter()
        .filter_map(|h| store.get(*h))
        .map(|e| e.as_ref().clone())
        .collect()
}

/// Puts the stretched entities in their space, each placed again; the
/// associative hatches whose boundaries they are follow them.
fn put(cx: &mut Context<'_>, edited: Vec<Entity>) -> Result<(), String> {
    let handles: Vec<Handle> = edited.iter().map(|e| e.handle).collect();
    for mut e in edited {
        cx.drafting.place(&mut e);
        let Some(store) = cx.drafting.space_mut(cx.space) else {
            return Err("The drawing has no such space.".to_string());
        };
        if !store.replace(e) {
            return Err("An entity of the selection is no longer in the drawing.".to_string());
        }
    }
    follow_edited(cx.drafting, cx.space, &handles, &[]);
    // Associative dimensions follow too (mitcad#4745).
    crate::dimension::follow::follow_edited(cx.drafting, cx.space, &handles, &[]);
    Ok(())
}

/// The first selected polyline with a grip at the hot grip, and what that
/// grip is of it (mitcad#5221).
fn polyline_at(
    drafting: &Drafting,
    space: &SpaceId,
    selected: &[Handle],
    grip: P2,
) -> Option<(Entity, PolylineGrip)> {
    for e in entities(drafting, space, selected) {
        let found = match &e.kind {
            EntityKind::Polyline(p) => grips(&e)
                .iter()
                .position(|g| on_grip(g.at, grip))
                .and_then(|i| polyline_grip(p, i)),
            _ => None,
        };
        if let Some(found) = found {
            return Some((e, found));
        }
    }
    None
}

/// The options of a polyline's grip at the hot grip: ids and names.
fn polyline_options(
    drafting: &Drafting,
    space: &SpaceId,
    selected: &[Handle],
    grip: P2,
) -> Vec<(&'static str, &'static str)> {
    match polyline_at(drafting, space, selected, grip) {
        Some((_, PolylineGrip::Vertex(_))) => vec![
            ("add_vertex", "Add Vertex"),
            ("remove_vertex", "Remove Vertex"),
        ],
        Some((e, PolylineGrip::Segment(s))) => {
            let arc = matches!(&e.kind, EntityKind::Polyline(p) if p.vertices[s].bulge != 0.0);
            let convert = if arc {
                ("convert_line", "Convert to Line")
            } else {
                ("convert_arc", "Convert to Arc")
            };
            vec![("add_vertex", "Add Vertex"), convert]
        }
        None => Vec::new(),
    }
}

/// Moves, turns, scales or mirrors the selection by `m` as the modify
/// commands do.
fn mapped(cx: &mut Context<'_>, selected: &[Handle], m: &Similarity) -> Result<(), String> {
    modify::transform(cx.drafting, cx.space, selected, m, false).map(|_| ())
}

impl GripCommand {
    /// The step of a dynamic block reference's hot grip.
    fn dynamic_request(
        hot: &DynamicHot,
        grip: P2,
        drafting: &Drafting,
        space: &SpaceId,
    ) -> Request {
        let g = &hot.grip;
        match g.kind {
            ParameterKind::Lookup | ParameterKind::Visibility => {
                let prompt = if g.kind == ParameterKind::Visibility {
                    "Visibility state"
                } else {
                    g.label.as_str()
                };
                let (choices, current) = entities(drafting, space, &[hot.reference])
                    .first()
                    .and_then(|e| grip_choices(drafting, e, g))
                    .unwrap_or_default();
                text_step(prompt, &choices, current.as_deref())
            }
            ParameterKind::BasePoint => Request::new(Ask::Point, "Move to point").base(Some(grip)),
            _ => Request::new(Ask::Point, "Stretch to point").base(Some(grip)),
        }
    }

    /// Sets the value a dynamic grip's step gave.
    fn take_dynamic(hot: &DynamicHot, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        let g = &hot.grip;
        let e = entities(cx.drafting, cx.space, &[hot.reference])
            .into_iter()
            .next()
            .ok_or_else(|| "The block reference is no longer in the drawing.".to_string())?;
        let set = match (g.kind, value) {
            (_, Value::Enter) => return Ok(Step::Done),
            (ParameterKind::BasePoint, Value::Point(to)) => {
                let m = Similarity::translation([to[0] - g.at[0], to[1] - g.at[1]]);
                mapped(cx, &[hot.reference], &m)?;
                return Ok(Step::Done);
            }
            (
                ParameterKind::Lookup | ParameterKind::Visibility,
                Value::Option(t) | Value::Text(t),
            ) => DynamicValue::Text(t),
            (
                ParameterKind::Linear
                | ParameterKind::HorizontalConstraint
                | ParameterKind::VerticalConstraint,
                Value::Distance(v) | Value::Number(v),
            ) => DynamicValue::Number(v),
            (_, Value::Point(to)) => grip_value(cx.drafting, &e, g, to)
                .ok_or_else(|| format!("“{}” takes no value there.", g.label))?,
            _ => return Err(format!("Give a value of “{}”.", g.label)),
        };
        set_dynamic_value(cx.drafting, cx.space, hot.reference, &g.parameter, &set)?;
        Ok(Step::Done)
    }

    fn mode_request(&self, drafting: &Drafting, space: &SpaceId, grip: P2) -> Request {
        let (ask, prompt) = match self.mode {
            Mode::Stretch => (Ask::Point, "Stretch to point"),
            Mode::Move => (Ask::Point, "Move to point"),
            Mode::Rotate => (Ask::Angle, "Rotation angle"),
            Mode::Scale => (Ask::Distance, "Scale factor"),
            Mode::Mirror => (Ask::Point, "Second point of the mirror line"),
        };
        let mut request = Request::new(ask, prompt).base(Some(grip));
        for m in Mode::ALL {
            if m != self.mode {
                request = request.option(m.id(), m.name());
            }
        }
        let selected = self.selected.as_deref().unwrap_or(&[]);
        for (id, name) in polyline_options(drafting, space, selected, grip) {
            request = request.option(id, name);
        }
        request
    }

    /// Edits the polyline with a grip at the hot grip by its option `id`
    /// (`at`: the point Add Vertex and Convert to Arc ask for).
    fn edit_polyline(
        &self,
        grip: P2,
        id: &str,
        at: Option<P2>,
        cx: &mut Context<'_>,
    ) -> Result<(), String> {
        let selected = self.selected.as_deref().unwrap_or(&[]);
        let Some((mut e, which)) = polyline_at(cx.drafting, cx.space, selected, grip) else {
            return Err("This step has no such option.".to_string());
        };
        let EntityKind::Polyline(p) = &mut e.kind else {
            return Err("This step has no such option.".to_string());
        };
        let point = || at.ok_or_else(|| "Give a point.".to_string());
        match (id, which) {
            ("add_vertex", PolylineGrip::Vertex(i)) => {
                crate::pedit::add_vertex_after(p, i, point()?)?
            }
            ("add_vertex", PolylineGrip::Segment(s)) => {
                crate::pedit::add_segment_vertex(p, s, point()?)?
            }
            ("remove_vertex", PolylineGrip::Vertex(i)) => crate::pedit::remove_vertex(p, i)?,
            ("convert_arc", PolylineGrip::Segment(s)) => {
                crate::pedit::convert_segment(p, s, Some(point()?))?
            }
            ("convert_line", PolylineGrip::Segment(s)) => {
                crate::pedit::convert_segment(p, s, None)?
            }
            _ => return Err("This step has no such option.".to_string()),
        }
        put(cx, vec![e])
    }

    /// Applies the mode with its value about the hot grip.
    fn apply(&self, grip: P2, value: &Value, cx: &mut Context<'_>) -> Result<(), String> {
        let selected = self.selected.as_deref().unwrap_or(&[]);
        let m = match (self.mode, value) {
            (Mode::Stretch, Value::Point(to)) => {
                let all = entities(cx.drafting, cx.space, selected);
                let mut out = Vec::new();
                for e in &all {
                    let on: Vec<usize> = grips(e)
                        .iter()
                        .enumerate()
                        .filter(|(_, g)| on_grip(g.at, grip))
                        .map(|(i, _)| i)
                        .collect();
                    // A grip of its own at the hot grip: the first (an
                    // entity's coincident grips are one point).
                    if let Some(i) = on.first() {
                        out.push(stretch(e, *i, *to)?);
                    }
                }
                return put(cx, out);
            }
            (Mode::Move, Value::Point(to)) => {
                Similarity::translation([to[0] - grip[0], to[1] - grip[1]])
            }
            (Mode::Rotate, Value::Angle(a)) => Similarity::rotation(grip, *a),
            (Mode::Scale, Value::Distance(f) | Value::Number(f)) => {
                if !(f.is_finite() && *f > 0.0) {
                    return Err("A scale factor is above 0.".to_string());
                }
                Similarity::scaling(grip, *f)
            }
            (Mode::Mirror, Value::Point(to)) => {
                let line = if on_grip(*to, grip) {
                    None
                } else {
                    Similarity::mirror(grip, *to)
                };
                line.ok_or_else(|| {
                    "The mirror line needs a second point apart from the grip.".to_string()
                })?
            }
            _ => return Err(format!("Give the value {} takes.", self.mode.name())),
        };
        mapped(cx, selected, &m)
    }
}

impl Command for GripCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        match (&self.selected, self.grip, &self.dynamic, self.pending) {
            (None, _, _, _) => Request::new(Ask::Selection, "Select objects"),
            (Some(_), None, _, _) => Request::new(Ask::Point, "Hot grip"),
            (Some(_), Some(grip), Some(hot), _) => {
                GripCommand::dynamic_request(hot, grip, drafting, space)
            }
            (Some(_), Some(grip), None, Some(PolylinePoint::AddVertex)) => {
                Request::new(Ask::Point, "Point of the new vertex").base(Some(grip))
            }
            (Some(_), Some(grip), None, Some(PolylinePoint::ConvertToArc)) => {
                Request::new(Ask::Point, "Point the arc runs through").base(Some(grip))
            }
            (Some(_), Some(grip), None, None) => self.mode_request(drafting, space, grip),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        if let Some(hot) = self.dynamic.clone() {
            return GripCommand::take_dynamic(&hot, value, cx);
        }
        match (self.selected.clone(), self.grip, value) {
            (None, _, Value::Selection(handles)) => {
                let Some(store) = cx.drafting.space(cx.space) else {
                    return Err("The drawing has no such space.".to_string());
                };
                let tables = &cx.drafting.tables;
                let editable: Vec<Handle> = handles
                    .iter()
                    .copied()
                    .filter(|h| store.get(*h).is_some_and(|e| selectable(e, tables)))
                    .collect();
                if editable.is_empty() {
                    return Err(
                        "Select entities that are shown and not on a locked layer.".to_string()
                    );
                }
                if editable.len() > GRIP_LIMIT {
                    return Err(format!(
                        "Grips are shown for at most {GRIP_LIMIT} selected entities: select fewer."
                    ));
                }
                self.selected = Some(editable);
                Ok(Step::Next)
            }
            (None, _, Value::Enter) => Ok(Step::Done),
            (None, _, _) => Err("Select the entities whose grips to edit.".to_string()),
            (Some(selected), None, Value::Point(p)) => {
                let all = entities(cx.drafting, cx.space, &selected);
                if all
                    .iter()
                    .any(|e| grips(e).iter().any(|g| on_grip(g.at, p)))
                {
                    self.grip = Some(p);
                    return Ok(Step::Next);
                }
                // A dynamic block reference's own grip (mitcad#5230).
                let hot = all.iter().find_map(|e| {
                    dynamic_grips(cx.drafting, e)
                        .into_iter()
                        .find(|g| on_grip(g.at, p))
                        .map(|g| (e, g))
                });
                let Some((e, g)) = hot else {
                    return Err("Pick a grip of the selected entities.".to_string());
                };
                if g.shape == GripShape::Arrow {
                    // A flip's grip flips at once.
                    let value = flipped_value(cx.drafting, e, &g)
                        .ok_or_else(|| format!("“{}” cannot be flipped.", g.label))?;
                    set_dynamic_value(cx.drafting, cx.space, e.handle, &g.parameter, &value)?;
                    return Ok(Step::Done);
                }
                self.dynamic = Some(DynamicHot {
                    reference: e.handle,
                    grip: g,
                });
                self.grip = Some(p);
                Ok(Step::Next)
            }
            (Some(_), None, Value::Enter) => Ok(Step::Done),
            (Some(_), None, _) => Err("Pick a grip of the selected entities.".to_string()),
            // Enter at a polyline option's point goes back to the modes.
            (Some(_), Some(_), Value::Enter) if self.pending.is_some() => {
                self.pending = None;
                Ok(Step::Next)
            }
            (Some(_), Some(_), Value::Enter) => {
                self.mode = self.mode.next();
                Ok(Step::Next)
            }
            (Some(_), Some(grip), Value::Option(id)) => match Mode::of_id(&id) {
                Some(mode) => {
                    self.mode = mode;
                    self.pending = None;
                    Ok(Step::Next)
                }
                None => match id.as_str() {
                    "add_vertex" | "convert_arc" => {
                        let selected = self.selected.as_deref().unwrap_or(&[]);
                        if !polyline_options(cx.drafting, cx.space, selected, grip)
                            .iter()
                            .any(|(o, _)| *o == id)
                        {
                            return Err("This step has no such option.".to_string());
                        }
                        self.pending = Some(if id == "add_vertex" {
                            PolylinePoint::AddVertex
                        } else {
                            PolylinePoint::ConvertToArc
                        });
                        Ok(Step::Next)
                    }
                    _ => {
                        self.edit_polyline(grip, &id, None, cx)?;
                        Ok(Step::Done)
                    }
                },
            },
            (Some(_), Some(grip), Value::Point(at)) if self.pending.is_some() => {
                let id = match self.pending {
                    Some(PolylinePoint::AddVertex) => "add_vertex",
                    _ => "convert_arc",
                };
                self.edit_polyline(grip, id, Some(at), cx)?;
                Ok(Step::Done)
            }
            (Some(_), Some(_), _) if self.pending.is_some() => Err("Give a point.".to_string()),
            (Some(_), Some(grip), value) => {
                self.apply(grip, &value, cx)?;
                Ok(Step::Done)
            }
        }
    }
}

#[cfg(test)]
mod tests;
