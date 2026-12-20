// SPDX-License-Identifier: MIT
//! Edit Polyline (`pedit`, `PE`, mitcad#5221): a polyline picked (a line
//! or an arc picked is offered to become one, Yes the default), or
//! Multiple polylines selected, then its options as links until Enter:
//! Close or Open, Join (a selection joined end to end; Multiple: the
//! selected objects among themselves, gaps up to a fuzz distance closed
//! as Jointype says), Width (every segment's), Edit vertex, Fit, Spline
//! (the drawing's `$SPLINETYPE` and `$SPLINESEGS`), Decurve, Ltype gen,
//! Reverse and Undo (the last edit of this run taken back).
//!
//! Edit vertex marks the current vertex in the drawing area
//! ([`Request::mark`]) and offers Next, Previous, Break, Insert, Move,
//! Regen, Straighten, Tangent, Width and eXit; Break and Straighten mark
//! the vertex they go to with Next and Previous and work with Go. A
//! fitted polyline's vertex edits work on its frame
//! ([`crate::pedit::frame`]) and fit it again.
//!
//! The whole command is one undo step; the edits are the shared ones of
//! [`crate::pedit`], which the polyline grips and the model's
//! `drafting_edit_polyline` use too.

use mitcad_geom2d::geometry::P2;

use super::modify::{add_above, entity, set_kind};
use super::pick::picked;
use super::select::selected;
use super::{Ask, Command, Context, Request, Step, Value};
use crate::entity::{Entity, EntityKind, Polyline};
use crate::handle::Handle;
use crate::pedit::{self, JoinType};
use crate::space::{Drafting, SpaceId};

/// The refusal for an object Edit Polyline does not take.
const NOT_TAKEN: &str = "Edit Polyline takes polylines, lines and arcs.";

/// What a step of the command asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stage {
    /// The polyline, or Multiple.
    Pick,
    /// A line or an arc picked: turn it into a polyline?
    Convert,
    /// Multiple: the objects.
    SelectMany,
    /// Multiple with lines or arcs: turn them into polylines?
    ConvertMany,
    /// The options.
    Main,
    /// Width: every segment's.
    Width,
    /// Join of one polyline: the objects to join.
    Join,
    /// Join of Multiple: the fuzz distance, or Jointype.
    Fuzz,
    /// Jointype.
    JoinType,
    /// Ltype gen: On or Off.
    LtypeGen,
    /// Edit vertex: its options.
    Vertex,
    /// Break or Straighten: the vertex it goes to.
    Second(Span),
    /// Insert: where the new vertex goes.
    Insert,
    /// Move: where the vertex goes.
    Move,
    /// Tangent: its direction.
    Tangent,
    /// Width of a vertex: the segment's start width.
    StartWidth,
    /// Width of a vertex: the segment's end width.
    EndWidth,
}

/// What a second vertex is marked for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Span {
    Break,
    Straighten,
}

/// What an edit changed, to take it back (Undo): the entities as they
/// were with the one under each in the draw order, and those it added.
#[derive(Clone, Debug, Default)]
struct Snapshot {
    before: Vec<(Entity, Option<Handle>)>,
    added: Vec<Handle>,
}

/// The command `pedit`.
pub struct PeditCommand {
    stage: Stage,
    /// The polylines edited: one, or Multiple's.
    targets: Vec<Handle>,
    multiple: bool,
    /// Lines and arcs picked or selected, waiting for the answer to
    /// whether they become polylines.
    waiting: Vec<Handle>,
    /// The edits of this run, the last on top.
    undo: Vec<Snapshot>,
    /// Edit vertex: the current vertex and the one Break or Straighten
    /// goes to.
    current: usize,
    second: usize,
    /// Width of a vertex: the start width given.
    start_width: f64,
    /// Multiple's Jointype.
    join_type: JoinType,
}

impl Default for PeditCommand {
    fn default() -> PeditCommand {
        PeditCommand {
            stage: Stage::Pick,
            targets: Vec::new(),
            multiple: false,
            waiting: Vec::new(),
            undo: Vec::new(),
            current: 0,
            second: 0,
            start_width: 0.0,
            join_type: JoinType::Extend,
        }
    }
}

/// A new run of Edit Polyline.
pub fn make_pedit() -> Box<dyn Command> {
    Box::<PeditCommand>::default()
}

/// The polyline of a handle in the space, if it is one.
fn polyline(drafting: &Drafting, space: &SpaceId, h: Handle) -> Option<Polyline> {
    match &drafting.space(space)?.get(h)?.kind {
        EntityKind::Polyline(p) => Some(p.clone()),
        _ => None,
    }
}

/// Whether Edit Polyline offers to turn the object into a polyline.
fn convertible(kind: &EntityKind) -> bool {
    matches!(kind, EntityKind::Line(_) | EntityKind::Arc(_))
}

/// Yes and No, Yes the default.
fn yes_no(prompt: &str) -> Request {
    Request::new(Ask::Choice, prompt)
        .option("yes", "Yes")
        .option("no", "No")
        .default(Value::Option("yes".to_string()))
}

/// Takes a state of the drawing's entities before an edit.
fn snapshot(cx: &Context<'_>, handles: &[Handle]) -> Snapshot {
    let Some(store) = cx.drafting.space(cx.space) else {
        return Snapshot::default();
    };
    let before = handles
        .iter()
        .filter_map(|h| {
            let e = store.get(*h)?;
            let below = store.neighbours(*h).and_then(|(below, _)| below);
            Some(((**e).clone(), below))
        })
        .collect();
    Snapshot {
        before,
        added: Vec::new(),
    }
}

/// Puts the entities back as a snapshot has them.
fn restore(cx: &mut Context<'_>, snapshot: &Snapshot) -> Result<(), String> {
    let store = cx
        .drafting
        .space_mut(cx.space)
        .ok_or("The space of the command is gone.")?;
    for h in &snapshot.added {
        store.remove(*h);
    }
    for (e, below) in &snapshot.before {
        if store.replace(e.clone()) {
            continue;
        }
        store.push(e.clone());
        match below {
            Some(b) if store.contains(*b) => {
                store.move_next_to(e.handle, *b, true);
            }
            _ => {
                store.send_to_back(e.handle);
            }
        }
    }
    Ok(())
}

impl PeditCommand {
    /// The one polyline edited (Multiple's first).
    fn target(&self) -> Option<Handle> {
        self.targets.first().copied()
    }

    /// The vertices Edit vertex goes over: the polyline's frame.
    fn frame_len(&self, drafting: &Drafting, space: &SpaceId) -> usize {
        self.target()
            .and_then(|h| polyline(drafting, space, h))
            .map_or(0, |p| pedit::frame(&p).len())
    }

    /// Where a vertex of the frame is.
    fn vertex_at(&self, drafting: &Drafting, space: &SpaceId, i: usize) -> Option<P2> {
        let p = polyline(drafting, space, self.target()?)?;
        pedit::frame(&p).get(i).map(|v| v.at)
    }

    /// The options step.
    fn main_request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        let mut r = Request::new(Ask::Choice, "Enter an option");
        if self.multiple {
            r = r.option("close", "Close").option("open", "Open");
        } else {
            let closed = self
                .target()
                .and_then(|h| polyline(drafting, space, h))
                .is_some_and(|p| p.closed);
            r = if closed {
                r.option("open", "Open")
            } else {
                r.option("close", "Close")
            };
        }
        r = r.option("join", "Join").option("width", "Width");
        if !self.multiple {
            r = r.option("edit_vertex", "Edit vertex");
        }
        r = r
            .option("fit", "Fit")
            .option("spline", "Spline")
            .option("decurve", "Decurve")
            .option("ltype_gen", "Ltype gen")
            .option("reverse", "Reverse");
        if !self.undo.is_empty() {
            r = r.option("undo", "Undo");
        }
        r
    }

    /// The vertex editing step.
    fn vertex_request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        Request::new(Ask::Choice, "Enter a vertex editing option")
            .option("next", "Next")
            .option("previous", "Previous")
            .option("break", "Break")
            .option("insert", "Insert")
            .option("move", "Move")
            .option("regen", "Regen")
            .option("straighten", "Straighten")
            .option("tangent", "Tangent")
            .option("width", "Width")
            .option("exit", "eXit")
            .default(Value::Option("next".to_string()))
            .mark(self.vertex_at(drafting, space, self.current))
    }

    /// Edits each polyline of `handles` with `f` as one edit of the run.
    fn edit_each(
        &mut self,
        cx: &mut Context<'_>,
        handles: &[Handle],
        f: impl Fn(&mut Polyline) -> Result<(), String>,
    ) -> Result<(), String> {
        let snap = snapshot(cx, handles);
        for h in handles {
            let Some(mut p) = polyline(cx.drafting, cx.space, *h) else {
                continue;
            };
            f(&mut p)?;
            set_kind(cx, *h, EntityKind::Polyline(p))?;
        }
        self.undo.push(snap);
        Ok(())
    }

    /// Edits the polyline (every one of Multiple) with `f`.
    fn edit_all(
        &mut self,
        cx: &mut Context<'_>,
        f: impl Fn(&mut Polyline) -> Result<(), String>,
    ) -> Result<(), String> {
        let targets = self.targets.clone();
        self.edit_each(cx, &targets, f)
    }

    /// Edits the one polyline with `f`.
    fn edit_one(
        &mut self,
        cx: &mut Context<'_>,
        f: impl Fn(&mut Polyline) -> Result<(), String>,
    ) -> Result<(), String> {
        let target = self.target().ok_or(NOT_TAKEN)?;
        self.edit_each(cx, &[target], f)
    }

    /// Turns the waiting lines and arcs into polylines (Yes) or leaves them
    /// out (No); refused when then nothing is left to edit.
    fn convert_waiting(&mut self, cx: &mut Context<'_>, yes: bool) -> Result<(), String> {
        let waiting = std::mem::take(&mut self.waiting);
        if yes {
            for h in waiting {
                let e = entity(cx, h)?;
                let p = pedit::polyline_from(&e.kind).ok_or(NOT_TAKEN)?;
                set_kind(cx, h, EntityKind::Polyline(p))?;
                self.targets.push(h);
            }
        }
        if self.targets.is_empty() {
            return Err("Nothing selected is a polyline.".to_string());
        }
        Ok(())
    }

    /// Join of the one polyline: the objects joined onto it end to end.
    fn join_one(&mut self, cx: &mut Context<'_>, handles: &[Handle]) -> Result<(), String> {
        let target = self.target().ok_or(NOT_TAKEN)?;
        let p = polyline(cx.drafting, cx.space, target).ok_or(NOT_TAKEN)?;
        if p.closed {
            return Err("A closed polyline cannot be joined: open it first.".to_string());
        }
        let first = pedit::path_of_vertices(&p.vertices, false);
        let others: Vec<Handle> = handles.iter().copied().filter(|h| *h != target).collect();
        let mut paths = Vec::new();
        for h in &others {
            let e = entity(cx, *h)?;
            paths.push(pedit::join_path(&e.kind).ok_or(
                "Join takes lines, arcs and open polylines that meet the polyline's ends.",
            )?);
        }
        let (path, used) = pedit::join_paths(first, &paths, 0.0, JoinType::Add);
        if used.is_empty() {
            return Err("Nothing selected meets an end of the polyline.".to_string());
        }
        let mut touched = vec![target];
        touched.extend(used.iter().map(|u| others[*u]));
        let snap = snapshot(cx, &touched);
        let mut joined = p.clone();
        joined.vertices = pedit::vertices_of_path(&path);
        joined.closed = path.closed;
        joined.curve = None;
        set_kind(cx, target, EntityKind::Polyline(joined))?;
        for u in used {
            cx.drafting
                .space_mut(cx.space)
                .ok_or("The space of the command is gone.")?
                .remove(others[u]);
        }
        self.undo.push(snap);
        Ok(())
    }

    /// Join of Multiple: the selected objects joined among themselves, gaps
    /// up to `fuzz` closed as Jointype says.
    fn join_many(&mut self, cx: &mut Context<'_>, fuzz: f64) -> Result<(), String> {
        if !(fuzz.is_finite() && fuzz >= 0.0) {
            return Err("The fuzz distance is zero or more.".to_string());
        }
        let mut kinds = Vec::new();
        for h in &self.targets {
            kinds.push(entity(cx, *h)?.kind);
        }
        let chains = pedit::join_all(&kinds, fuzz, self.join_type);
        let snap = snapshot(cx, &self.targets);
        let mut left = Vec::new();
        for (path, members) in chains {
            let first = self.targets[members[0]];
            left.push(first);
            if members.len() < 2 {
                continue;
            }
            let mut p = polyline(cx.drafting, cx.space, first).ok_or(NOT_TAKEN)?;
            p.vertices = pedit::vertices_of_path(&path);
            p.closed = path.closed;
            p.curve = None;
            set_kind(cx, first, EntityKind::Polyline(p))?;
            for m in &members[1..] {
                cx.drafting
                    .space_mut(cx.space)
                    .ok_or("The space of the command is gone.")?
                    .remove(self.targets[*m]);
            }
        }
        self.targets = left;
        self.undo.push(snap);
        Ok(())
    }

    /// Break of Edit vertex: the segments from the current vertex to the
    /// marked one taken away, the pieces polylines of their own.
    fn break_span(&mut self, cx: &mut Context<'_>) -> Result<(), String> {
        let target = self.target().ok_or(NOT_TAKEN)?;
        let p = polyline(cx.drafting, cx.space, target).ok_or(NOT_TAKEN)?;
        let pieces = pedit::break_at(&p, self.current, self.second)?;
        let original = entity(cx, target)?;
        let mut snap = snapshot(cx, &[target]);
        let mut pieces = pieces.into_iter();
        let first = pieces
            .next()
            .ok_or("Nothing of the polyline would be left.")?;
        set_kind(cx, target, EntityKind::Polyline(first))?;
        let mut anchor = target;
        for piece in pieces {
            anchor = add_above(
                cx,
                original.common.clone(),
                EntityKind::Polyline(piece),
                anchor,
            )?;
            snap.added.push(anchor);
        }
        self.undo.push(snap);
        self.current = 0;
        Ok(())
    }

    /// Takes the last edit of this run back.
    fn undo_last(&mut self, cx: &mut Context<'_>) -> Result<(), String> {
        let snap = self
            .undo
            .pop()
            .ok_or("Nothing of this run is left to take back.")?;
        restore(cx, &snap)?;
        // Multiple's joined polylines come back.
        if self.multiple {
            for (e, _) in &snap.before {
                if !self.targets.contains(&e.handle) {
                    self.targets.push(e.handle);
                }
            }
        }
        let n = self.frame_len(cx.drafting, cx.space);
        self.current = self.current.min(n.saturating_sub(1));
        Ok(())
    }

    /// The options step's option.
    fn take_main(&mut self, id: &str, cx: &mut Context<'_>) -> Result<Step, String> {
        match id {
            "close" => self.edit_all(cx, |p| {
                pedit::close(p);
                Ok(())
            })?,
            "open" => self.edit_all(cx, |p| {
                pedit::open(p);
                Ok(())
            })?,
            "join" => {
                self.stage = if self.multiple {
                    Stage::Fuzz
                } else {
                    Stage::Join
                }
            }
            "width" => self.stage = Stage::Width,
            "edit_vertex" if !self.multiple => {
                self.current = 0;
                self.stage = Stage::Vertex;
            }
            "fit" => self.edit_all(cx, |p| {
                pedit::fit(p);
                Ok(())
            })?,
            "spline" => {
                let kind = pedit::spline_type(cx.drafting);
                let segments = pedit::spline_segments_of(cx.drafting);
                self.edit_all(cx, move |p| {
                    pedit::spline(p, kind, segments);
                    Ok(())
                })?;
            }
            "decurve" => self.edit_all(cx, |p| {
                pedit::decurve(p);
                Ok(())
            })?,
            "ltype_gen" => self.stage = Stage::LtypeGen,
            "reverse" => self.edit_all(cx, |p| {
                pedit::reverse(p);
                Ok(())
            })?,
            "undo" => self.undo_last(cx)?,
            _ => return Err("This step has no such option.".to_string()),
        }
        Ok(Step::Next)
    }

    /// The vertex editing step's option.
    fn take_vertex(&mut self, id: &str, cx: &mut Context<'_>) -> Result<Step, String> {
        let n = self.frame_len(cx.drafting, cx.space);
        let closed = self
            .target()
            .and_then(|h| polyline(cx.drafting, cx.space, h))
            .is_some_and(|p| p.closed);
        match id {
            "next" => self.current = step(self.current, n, closed, true),
            "previous" => self.current = step(self.current, n, closed, false),
            "break" => {
                self.second = self.current;
                self.stage = Stage::Second(Span::Break);
            }
            "straighten" => {
                self.second = self.current;
                self.stage = Stage::Second(Span::Straighten);
            }
            "insert" => self.stage = Stage::Insert,
            "move" => self.stage = Stage::Move,
            // The polyline is drawn as it is after each edit already.
            "regen" => {}
            "tangent" => self.stage = Stage::Tangent,
            "width" => self.stage = Stage::StartWidth,
            "exit" => self.stage = Stage::Main,
            _ => return Err("This step has no such option.".to_string()),
        }
        Ok(Step::Next)
    }

    /// The start width the segment after the current vertex has.
    fn current_widths(&self, drafting: &Drafting, space: &SpaceId) -> (f64, f64) {
        let Some(p) = self.target().and_then(|h| polyline(drafting, space, h)) else {
            return (0.0, 0.0);
        };
        match pedit::frame(&p).get(self.current) {
            Some(v) if v.start_width != 0.0 || v.end_width != 0.0 => (v.start_width, v.end_width),
            _ => (p.width, p.width),
        }
    }
}

/// The vertex after (or before) `i` of `n`: round a closed polyline, kept
/// at an open one's end.
fn step(i: usize, n: usize, closed: bool, forward: bool) -> usize {
    if n == 0 {
        return 0;
    }
    match (forward, closed) {
        (true, true) => (i + 1) % n,
        (true, false) => (i + 1).min(n - 1),
        (false, true) => (i + n - 1) % n,
        (false, false) => i.saturating_sub(1),
    }
}

impl Command for PeditCommand {
    fn request(&self, drafting: &Drafting, space: &SpaceId) -> Request {
        match self.stage {
            Stage::Pick => {
                Request::new(Ask::Entity, "Select a polyline").option("multiple", "Multiple")
            }
            Stage::Convert => yes_no("The object is not a polyline. Turn it into one?"),
            Stage::SelectMany => Request::new(Ask::Selection, "Select objects"),
            Stage::ConvertMany => yes_no("Turn the lines and arcs into polylines?"),
            Stage::Main => self.main_request(drafting, space),
            Stage::Width => Request::new(Ask::Distance, "New width for all segments"),
            Stage::Join => Request::new(Ask::Selection, "Objects to join"),
            Stage::Fuzz => Request::new(Ask::Distance, "Fuzz distance")
                .option("jointype", "Jointype")
                .default(Value::Distance(0.0)),
            Stage::JoinType => {
                let current = match self.join_type {
                    JoinType::Extend => "extend",
                    JoinType::Add => "add",
                    JoinType::Both => "both",
                };
                Request::new(Ask::Choice, "Join type")
                    .option("extend", "Extend")
                    .option("add", "Add")
                    .option("both", "Both")
                    .default(Value::Option(current.to_string()))
            }
            Stage::LtypeGen => {
                let on = self
                    .targets
                    .first()
                    .and_then(|h| polyline(drafting, space, *h))
                    .is_some_and(|p| p.linetype_gen);
                Request::new(Ask::Choice, "Line type pattern over the vertices")
                    .option("on", "ON")
                    .option("off", "OFF")
                    .default(Value::Option(if on { "on" } else { "off" }.to_string()))
            }
            Stage::Vertex => self.vertex_request(drafting, space),
            Stage::Second(_) => Request::new(Ask::Choice, "Enter an option")
                .option("next", "Next")
                .option("previous", "Previous")
                .option("go", "Go")
                .option("exit", "eXit")
                .default(Value::Option("next".to_string()))
                .mark(self.vertex_at(drafting, space, self.second)),
            Stage::Insert => Request::new(Ask::Point, "Location of the new vertex")
                .base(self.vertex_at(drafting, space, self.current))
                .mark(self.vertex_at(drafting, space, self.current)),
            Stage::Move => Request::new(Ask::Point, "New location of the marked vertex")
                .base(self.vertex_at(drafting, space, self.current))
                .mark(self.vertex_at(drafting, space, self.current)),
            Stage::Tangent => Request::new(Ask::Angle, "Direction of the vertex tangent")
                .base(self.vertex_at(drafting, space, self.current))
                .mark(self.vertex_at(drafting, space, self.current)),
            Stage::StartWidth => {
                let (start, _) = self.current_widths(drafting, space);
                Request::new(Ask::Distance, "Starting width for the next segment")
                    .base(self.vertex_at(drafting, space, self.current))
                    .default(Value::Distance(start))
                    .mark(self.vertex_at(drafting, space, self.current))
            }
            Stage::EndWidth => Request::new(Ask::Distance, "Ending width for the next segment")
                .base(self.vertex_at(drafting, space, self.current))
                .default(Value::Distance(self.start_width))
                .mark(self.vertex_at(drafting, space, self.current)),
        }
    }

    fn take(&mut self, value: Value, cx: &mut Context<'_>) -> Result<Step, String> {
        match (self.stage, value) {
            (Stage::Pick, Value::Option(id)) if id == "multiple" => {
                self.multiple = true;
                self.stage = Stage::SelectMany;
                Ok(Step::Next)
            }
            (Stage::Pick, value) => {
                let Some(pick) = picked(&value, cx.drafting, cx.space)? else {
                    return Ok(Step::Done);
                };
                let e = entity(cx, pick.handle)?;
                match &e.kind {
                    EntityKind::Polyline(_) => {
                        self.targets = vec![pick.handle];
                        self.stage = Stage::Main;
                    }
                    kind if convertible(kind) => {
                        self.waiting = vec![pick.handle];
                        self.stage = Stage::Convert;
                    }
                    _ => return Err(NOT_TAKEN.to_string()),
                }
                Ok(Step::Next)
            }
            (Stage::Convert, Value::Option(id)) => {
                if id == "no" {
                    return Ok(Step::Done);
                }
                self.convert_waiting(cx, true)?;
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::SelectMany, value) => {
                let handles = selected(value, cx.drafting, cx.space, |k| {
                    (!matches!(k, EntityKind::Polyline(_)) && !convertible(k)).then_some(NOT_TAKEN)
                })?;
                for h in handles {
                    let e = entity(cx, h)?;
                    if matches!(e.kind, EntityKind::Polyline(_)) {
                        self.targets.push(h);
                    } else {
                        self.waiting.push(h);
                    }
                }
                self.stage = if self.waiting.is_empty() {
                    Stage::Main
                } else {
                    Stage::ConvertMany
                };
                Ok(Step::Next)
            }
            (Stage::ConvertMany, Value::Option(id)) => {
                self.convert_waiting(cx, id == "yes")?;
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::Main, Value::Enter) => Ok(Step::Done),
            (Stage::Main, Value::Option(id)) => self.take_main(&id, cx),
            (Stage::Width, Value::Distance(w)) => {
                if !(w.is_finite() && w >= 0.0) {
                    return Err("A width is zero or more.".to_string());
                }
                self.edit_all(cx, move |p| {
                    pedit::set_width(p, w);
                    Ok(())
                })?;
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::Join, Value::Enter) => {
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::Join, value) => {
                let handles = selected(value, cx.drafting, cx.space, |_| None)?;
                self.join_one(cx, &handles)?;
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::Fuzz, Value::Option(id)) if id == "jointype" => {
                self.stage = Stage::JoinType;
                Ok(Step::Next)
            }
            (Stage::Fuzz, Value::Distance(fuzz)) => {
                self.join_many(cx, fuzz)?;
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::JoinType, Value::Option(id)) => {
                self.join_type = match id.as_str() {
                    "extend" => JoinType::Extend,
                    "add" => JoinType::Add,
                    "both" => JoinType::Both,
                    _ => return Err("This step has no such option.".to_string()),
                };
                self.stage = Stage::Fuzz;
                Ok(Step::Next)
            }
            (Stage::LtypeGen, Value::Option(id)) => {
                let on = id == "on";
                self.edit_all(cx, move |p| {
                    p.linetype_gen = on;
                    Ok(())
                })?;
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::Vertex, Value::Enter) => self.take_vertex("next", cx),
            (Stage::Vertex, Value::Option(id)) => self.take_vertex(&id, cx),
            (Stage::Second(span), Value::Option(id)) => {
                let n = self.frame_len(cx.drafting, cx.space);
                let closed = self
                    .target()
                    .and_then(|h| polyline(cx.drafting, cx.space, h))
                    .is_some_and(|p| p.closed);
                match id.as_str() {
                    "next" => self.second = step(self.second, n, closed, true),
                    "previous" => self.second = step(self.second, n, closed, false),
                    "go" => {
                        let (i, j) = (self.current, self.second);
                        match span {
                            Span::Break => self.break_span(cx)?,
                            Span::Straighten => {
                                self.edit_one(cx, move |p| pedit::straighten(p, i, j))?;
                                self.current = i.min(j);
                            }
                        }
                        self.stage = Stage::Vertex;
                    }
                    "exit" => self.stage = Stage::Vertex,
                    _ => return Err("This step has no such option.".to_string()),
                }
                Ok(Step::Next)
            }
            (Stage::Second(_), Value::Enter) => {
                let n = self.frame_len(cx.drafting, cx.space);
                let closed = self
                    .target()
                    .and_then(|h| polyline(cx.drafting, cx.space, h))
                    .is_some_and(|p| p.closed);
                self.second = step(self.second, n, closed, true);
                Ok(Step::Next)
            }
            (Stage::Insert, Value::Point(at)) => {
                let i = self.current;
                self.edit_one(cx, move |p| pedit::insert_vertex(p, i, at))?;
                self.current += 1;
                self.stage = Stage::Vertex;
                Ok(Step::Next)
            }
            (Stage::Move, Value::Point(to)) => {
                let i = self.current;
                self.edit_one(cx, move |p| pedit::move_vertex(p, i, to))?;
                self.stage = Stage::Vertex;
                Ok(Step::Next)
            }
            (Stage::Tangent, Value::Angle(angle)) => {
                let i = self.current;
                self.edit_one(cx, move |p| pedit::set_tangent(p, i, angle))?;
                self.stage = Stage::Vertex;
                Ok(Step::Next)
            }
            (Stage::StartWidth, Value::Distance(w)) => {
                if !(w.is_finite() && w >= 0.0) {
                    return Err("A width is zero or more.".to_string());
                }
                self.start_width = w;
                self.stage = Stage::EndWidth;
                Ok(Step::Next)
            }
            (Stage::EndWidth, Value::Distance(w)) => {
                let (i, start) = (self.current, self.start_width);
                self.edit_one(cx, move |p| pedit::set_vertex_width(p, i, start, w))?;
                self.stage = Stage::Vertex;
                Ok(Step::Next)
            }
            // Enter at a point or a direction: back to the vertex options.
            (Stage::Insert | Stage::Move | Stage::Tangent, Value::Enter) => {
                self.stage = Stage::Vertex;
                Ok(Step::Next)
            }
            (Stage::Width | Stage::LtypeGen, Value::Enter) => {
                self.stage = Stage::Main;
                Ok(Step::Next)
            }
            (Stage::Insert | Stage::Move, _) => Err("Give a point.".to_string()),
            (Stage::Tangent, _) => Err("Give a direction.".to_string()),
            (Stage::Width | Stage::StartWidth | Stage::EndWidth | Stage::Fuzz, _) => {
                Err("Give a width or a distance.".to_string())
            }
            _ => Err("Choose one of the options.".to_string()),
        }
    }
}
