// SPDX-License-Identifier: MIT
//! A base view of a sheet-metal body's Flat Pattern (mitcad#2280,
//! [`Subject::FlatPattern`]; reference/drawing-views.md, "Flat Pattern views").
//!
//! The view shows the body's developed blank (its Flat Pattern with the
//! body's own settings, `Document::developed_flat_pattern`, as the cut
//! sheet and the DXF take it) in place of the folded body: the kernel
//! projects the developed solid seen square on along the pattern's frame
//! (x along the frame's x, y along its y), so that the view is the flat
//! picture the cut sheet and the DXF draw. Its bend lines are added as thin
//! lines (up bends long dash dotted, down bends long dash double dotted,
//! [`mitcad_model_drawing::compose::edge_pen`]), each with its note (the
//! bend's number in the bend order, mitcad#3124, then its direction, angle
//! and inside radius, the bend table's values) unless the view turns them
//! off. A kerf bend, whose slits stand in for its line,
//! has none. Picks, holes, centre marks and line styles of the view are of
//! the developed solid ([`Shown::flat`]); its bend lines are picked as
//! lines of their own (`ViewPick::bend`).
//!
//! Its direction follows the pattern: whenever the sheet is worked out, a
//! Flat Pattern view's direction is the frame's where the body is placed
//! ([`DrawingFlatOps::current_sheet`]); a body whose pattern cannot be made
//! keeps its view, not drawn, with the reason in words.

use std::borrow::Cow;
use std::sync::Arc;

use serde_json::{Value, json};

use super::drawings::Shown;
use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::sheet::TEAR_CLEARANCE;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::Kernel;
use mitcad_model::profile::SegmentGeometry;
use mitcad_model::sheet::BendId;
use mitcad_model::sheet::flat::{FlatFailure, FlatPattern};
use mitcad_model::transform::Transform;
use mitcad_model_drawing::clip::ViewMap;
use mitcad_model_drawing::compose::{self, ViewNote};
use mitcad_model_drawing::def::{
    Drawing, DrawingSheet, DrawingView, Subject, ViewDirection, ViewFrame, ViewKind,
};
use mitcad_model_drawing::{P2, Units, ViewCurve, ViewEdge, ViewEdgeKind, ViewSpec};
use mitcad_vec3::{cross, unit_div as unit};

/// A body's Flat Pattern as it is evaluated.
pub(super) type Pattern<S> = Arc<Result<FlatPattern<S>, FlatFailure>>;

/// A bend line of a Flat Pattern view (mitcad#2280): its bend and piece,
/// its direction, its ends in the drawing's coordinates, the bend's angle
/// (degrees, without its sign) and inside radius, and the bend's number in
/// the bend order (mitcad#3124, from 1).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct BendLine {
    pub(super) bend: BendId,
    pub(super) piece: usize,
    pub(super) up: bool,
    pub(super) start: Vec3,
    pub(super) end: Vec3,
    pub(super) angle: f64,
    pub(super) radius: f64,
    pub(super) number: usize,
    /// A piece of a curved fold's crease (mitcad#6787), which has no radius
    /// and no number.
    pub(super) crease: bool,
    /// Its centre and its middle where it is an arc.
    pub(super) arc: Option<[Vec3; 2]>,
    /// It carries its bend's note: every line does, but of a bend drawn as
    /// a curve of short lines (mitcad#6670) the middle one alone.
    pub(super) noted: bool,
}

impl BendLine {
    /// Its middle, in the drawing's coordinates.
    pub(super) fn middle(&self) -> Vec3 {
        if let Some([_, middle]) = self.arc {
            return middle;
        }
        std::array::from_fn(|i| (self.start[i] + self.end[i]) / 2.0)
    }

    /// The circle of an arc in a view along the blank's normal: its centre,
    /// its radius and its angles, counter-clockwise from the first to the
    /// second.
    pub(super) fn seen_arc(&self, project: impl Fn(Vec3) -> P2) -> Option<(P2, f64, [f64; 2])> {
        use std::f64::consts::TAU;
        let [center, middle] = self.arc?.map(&project);
        let angle = |p: Vec3| {
            let q = project(p);
            (q[1] - center[1]).atan2(q[0] - center[0])
        };
        let (a, b) = (angle(self.start), angle(self.end));
        let middle_angle = (middle[1] - center[1]).atan2(middle[0] - center[0]);
        let radius = (middle[0] - center[0]).hypot(middle[1] - center[1]);
        // Through its middle, whichever way the view turns it.
        let on = |from: f64, to: f64| (to - from).rem_euclid(TAU);
        let (from, to) = if on(a, middle_angle) <= on(a, b) {
            (a, b)
        } else {
            (b, a)
        };
        Some((center, radius, [from, from + on(from, to)]))
    }

    /// Its note: the bend's number, direction, angle and inside radius
    /// (`1: UP 90° R3`).
    pub(super) fn note(&self, units: Units) -> String {
        if self.crease {
            return compose::crease_note_text(self.up, self.angle, units);
        }
        format!(
            "{}: {}",
            self.number,
            compose::bend_note_text(self.up, self.angle, self.radius, units)
        )
    }
}

/// The order in force of a body's bends on its Flat Pattern (mitcad#3124):
/// its item's set order, or the automatic one.
pub(super) fn bend_numbers<K: Kernel>(
    doc: &Document<K>,
    body: BodyUid,
    pattern: &FlatPattern<K::Shape>,
) -> Vec<BendId> {
    let set = doc
        .flat_pattern_defs()
        .get(&body)
        .map_or(&[][..], |def| def.bend_order.as_slice());
    mitcad_model::sheet::bend_order::of_pattern(pattern, set)
}

pub(super) trait DrawingFlatOps<K: Kernel> {
    /// A body's developed blank as the cut sheet takes it: its Flat
    /// Pattern with its own settings (a new item's when it has none), or
    /// why it cannot be made, in words. `flipped` (mitcad#4696, a view's
    /// Flip): seen from the other side of the body's Seen From.
    fn flat_pattern_of(&self, body: BodyUid, flipped: bool) -> Result<Pattern<K::Shape>, String>;

    /// The body a view of the Flat Pattern `subject` kept in `frame` shows,
    /// in the coordinates the view looks in: its own component's for a view
    /// oriented in it (mitcad#7661), so that neither where the occurrence
    /// lies nor its moves change the view; else where the body is placed.
    fn flat_shown(
        &self,
        component: ComponentUid,
        subject: &Subject,
        frame: ViewFrame,
    ) -> Result<Shown, String>;

    /// What a view projects of a body it shows: the body's shape, or its
    /// Flat Pattern's developed solid.
    fn shown_shape(&self, s: &Shown) -> Result<K::Shape, String>;

    /// What keeps a body's projection and geometry in the caches: its
    /// shape's version, and for a Flat Pattern what its blank is made of.
    fn shown_version(&self, s: &Shown) -> u128;

    /// A Flat Pattern view's direction to the eye and x axis where the
    /// body is placed: along the pattern's frame, so that the view's x and
    /// y are the pattern's.
    fn flat_axes(&self, s: &Shown) -> Result<(Vec3, Vec3), String>;

    /// The sheet as it is drawn: each Flat Pattern view looking along its
    /// pattern's frame now (as it is where the pattern cannot be made).
    fn current_sheet<'a>(
        &self,
        component: ComponentUid,
        sheet: &'a DrawingSheet,
    ) -> Cow<'a, DrawingSheet>;

    /// A Flat Pattern view's bend lines (none for a body shown folded).
    fn bend_lines(&self, s: &Shown) -> Result<Vec<BendLine>, String>;

    /// A Flat Pattern view's bends' tangent lines (mitcad#5719), each piece
    /// once where material lies on both its sides
    /// ([`FlatPattern::drawn_tangents`]), their ends in the drawing's
    /// coordinates as its bend lines' (none for a body shown folded).
    fn tangent_lines(&self, s: &Shown) -> Result<Vec<[Vec3; 2]>, String>;

    /// The lines a Flat Pattern view adds to its projection (its bend lines,
    /// and its bends' tangent lines where the view draws tangent edges,
    /// `spec.smooth`, as edges of the blank `source`, the index of its
    /// shape among those projected) and, with `notes`, their notes in
    /// `units`.
    fn flat_lines(
        &self,
        s: &Shown,
        spec: &ViewSpec,
        notes: bool,
        units: Units,
        source: usize,
    ) -> Result<(Vec<ViewEdge>, Vec<ViewNote>), String>;

    /// A Flat Pattern view's Tears (mitcad#4188): each slit's one cut line
    /// in the view's coordinates, from the middle of its mouth to the middle
    /// of its bottom (none for a body shown folded).
    fn tear_lines(&self, s: &Shown, spec: &ViewSpec) -> Result<Vec<[P2; 2]>, String>;

    /// The unit a sheet's notes are written in, under its drawing's
    /// standard.
    fn notes_units(&self, drawing: &Drawing, sheet: &DrawingSheet) -> Units;

    /// A drawn Flat Pattern view's entry in the `drawing` query: its body,
    /// the blank's size in the view, its bends and its bend lines on the
    /// sheet with their pens and notes, and with `tangents` (the body's
    /// Tangent Edges in the view) its bends' tangent lines (mitcad#5719).
    #[allow(clippy::too_many_arguments)]
    fn flat_view_json(
        &self,
        s: &Shown,
        spec: &ViewSpec,
        map: &ViewMap,
        size: [f64; 2],
        notes: bool,
        units: Units,
        tangents: bool,
    ) -> Value;
}

impl<K: Kernel> DrawingFlatOps<K> for Document<K> {
    fn flat_pattern_of(&self, body: BodyUid, flipped: bool) -> Result<Pattern<K::Shape>, String> {
        if self.body_shape(body).is_none() {
            return Err(mitcad_model::notice::FeatureError::new("a body is gone")
                .with_detail(format!("the body {body} is gone"))
                .text());
        }
        // In words for a person, the ids for agents (mitcad#1741).
        let outcome = self
            .developed_flat_pattern_seen(body, flipped)
            .map_err(|e| e.to_string())?;
        if let Err(failure) = &*outcome {
            return Err(mitcad_model::notice::FeatureError::new(format!(
                "the Flat Pattern of {} cannot be made: {}",
                self.body_name(body),
                failure.diagnostics.join("; ")
            ))
            .with_detail(format!(
                "the Flat Pattern of {body} cannot be made: {}",
                failure.agent_reasons()
            ))
            .text());
        }
        Ok(outcome)
    }

    fn flat_shown(
        &self,
        component: ComponentUid,
        subject: &Subject,
        frame: ViewFrame,
    ) -> Result<Shown, String> {
        let (shown, _) = self.subject_shown(component, subject)?;
        let mut s = shown
            .into_iter()
            .next()
            .ok_or_else(|| mitcad_model::notice::FeatureError::new("a body is gone").text())?;
        if frame.effective(subject) == ViewFrame::Component {
            s.transform = Transform::IDENTITY;
        }
        Ok(s)
    }

    fn shown_shape(&self, s: &Shown) -> Result<K::Shape, String> {
        if s.flat {
            let pattern = self.flat_pattern_of(s.body, s.flipped)?;
            return match &*pattern {
                Ok(pattern) => Ok(pattern.solid.clone()),
                Err(failure) => Err(failure.diagnostics.join("; ")),
            };
        }
        self.body_shape(s.body)
            .cloned()
            .ok_or_else(|| format!("the body {} is gone", s.body))
    }

    fn shown_version(&self, s: &Shown) -> u128 {
        let version = self.body_version(s.body).unwrap_or(0);
        if !s.flat {
            return version;
        }
        // The blank follows the sheet's rules too (a K factor changes it,
        // not the folded body): what it is made of, as it is now.
        let mut fp = Fingerprint::new("drawing-flat-pattern-v1");
        fp.str(&s.body.to_string()).u128(version);
        // Each side of a flipped view's blank its own (mitcad#4696).
        if s.flipped {
            fp.str("flipped");
        }
        match self.flat_pattern_of(s.body, s.flipped) {
            Ok(pattern) => {
                if let Ok(pattern) = &*pattern {
                    fp.str(&pattern.sheet_version)
                        .str(&json!(pattern.def).to_string())
                        .f64(pattern.thickness)
                        .f64(pattern.area)
                        .f64(pattern.volume);
                    for v in pattern
                        .frame
                        .origin
                        .iter()
                        .chain(&pattern.frame.x_axis)
                        .chain(&pattern.frame.y_axis)
                    {
                        fp.f64(*v);
                    }
                    for bend in &pattern.bends {
                        fp.f64(bend.angle).f64(bend.radius).f64(bend.allowance);
                        for line in &bend.centerlines {
                            for v in line.start.iter().chain(&line.end) {
                                fp.f64(*v);
                            }
                        }
                        if !bend.crease.is_empty() {
                            fp.str(&json!(bend.crease).to_string());
                        }
                    }
                    // The bends' numbers its notes and bend tables show
                    // (mitcad#3124).
                    fp.str(&json!(bend_numbers(self, s.body, pattern)).to_string());
                }
            }
            Err(e) => {
                fp.str(&e);
            }
        }
        fp.finish()
    }

    fn flat_axes(&self, s: &Shown) -> Result<(Vec3, Vec3), String> {
        let pattern = self.flat_pattern_of(s.body, s.flipped)?;
        let Ok(pattern) = &*pattern else {
            return Err("the Flat Pattern cannot be made".to_owned());
        };
        let x = unit(s.transform.apply_vector(pattern.frame.x_axis));
        let y = unit(s.transform.apply_vector(pattern.frame.y_axis));
        let (Some(x), Some(y)) = (x, y) else {
            return Err(format!(
                "the Flat Pattern of {} has no frame",
                self.body_name(s.body)
            ));
        };
        let eye = unit(cross(x, y)).ok_or_else(|| {
            format!(
                "the Flat Pattern of {} has no frame",
                self.body_name(s.body)
            )
        })?;
        // At right angles to the eye, after a placement that is not quite.
        let x = unit(cross(cross(eye, x), eye)).unwrap_or(x);
        Ok((eye, x))
    }

    fn current_sheet<'a>(
        &self,
        component: ComponentUid,
        sheet: &'a DrawingSheet,
    ) -> Cow<'a, DrawingSheet> {
        let mut out = Cow::Borrowed(sheet);
        // The direction a Flat Pattern view looks along now, when it is
        // another than the one it keeps.
        let turned = |view: &DrawingView| -> Option<ViewKind> {
            let (ViewKind::Base { direction }, Some(subject @ Subject::FlatPattern { .. })) =
                (&view.kind, &view.subject)
            else {
                return None;
            };
            let (toward_eye, x_axis) = self
                .flat_shown(component, subject, view.frame)
                .and_then(|s| self.flat_axes(&s))
                .ok()?;
            let now = ViewDirection::Given { toward_eye, x_axis };
            (*direction != now).then_some(ViewKind::Base { direction: now })
        };
        for (i, view) in sheet.views.iter().enumerate() {
            if let Some(kind) = turned(view) {
                out.to_mut().views[i].kind = kind;
            }
        }
        // One on another sheet whose details are on this one (mitcad#6961).
        for (i, elsewhere) in sheet.elsewhere.iter().enumerate() {
            if let Some(kind) = turned(&elsewhere.view) {
                out.to_mut().elsewhere[i].view.kind = kind;
            }
        }
        out
    }

    fn bend_lines(&self, s: &Shown) -> Result<Vec<BendLine>, String> {
        if !s.flat {
            return Ok(Vec::new());
        }
        let pattern = self.flat_pattern_of(s.body, s.flipped)?;
        let Ok(pattern) = &*pattern else {
            return Ok(Vec::new());
        };
        let frame = &pattern.frame;
        let at = |p: [f64; 2]| {
            let local: Vec3 = std::array::from_fn(|i| {
                frame.origin[i] + p[0] * frame.x_axis[i] + p[1] * frame.y_axis[i]
            });
            s.transform.apply_point(local)
        };
        let order = bend_numbers(self, s.body, pattern);
        let mut out = Vec::new();
        // A kerf bend's slits are cuts in place of its line (mitcad#1939),
        // as the cut sheet draws it.
        for bend in pattern.bends.iter().filter(|b| b.slits.is_empty()) {
            let number = order
                .iter()
                .position(|b| *b == bend.bend)
                .map_or(0, |i| i + 1);
            for (piece, line) in bend.centerlines.iter().enumerate() {
                out.push(BendLine {
                    bend: bend.bend,
                    piece,
                    up: bend.direction == "up",
                    start: at(line.start),
                    end: at(line.end),
                    angle: bend.angle.to_degrees().abs(),
                    radius: bend.radius,
                    number,
                    crease: false,
                    arc: None,
                    noted: !bend.curved || piece == bend.centerlines.len() / 2,
                });
            }
            // A curved fold's crease (mitcad#6787).
            for (piece, curve) in bend.crease.iter().enumerate() {
                let (start, end, arc) = match *curve {
                    SegmentGeometry::Line { start, end } => (start, end, None),
                    SegmentGeometry::Arc {
                        center,
                        radius,
                        start_angle,
                        end_angle,
                    } => {
                        let on =
                            |a: f64| [center[0] + radius * a.cos(), center[1] + radius * a.sin()];
                        let middle = on((start_angle + end_angle) / 2.0);
                        (
                            on(start_angle),
                            on(end_angle),
                            Some([at(center), at(middle)]),
                        )
                    }
                    _ => continue,
                };
                out.push(BendLine {
                    bend: bend.bend,
                    piece,
                    up: bend.direction == "up",
                    start: at(start),
                    end: at(end),
                    angle: bend.angle.to_degrees().abs(),
                    radius: bend.radius,
                    number,
                    crease: true,
                    arc,
                    noted: true,
                });
            }
        }
        Ok(out)
    }

    fn tangent_lines(&self, s: &Shown) -> Result<Vec<[Vec3; 2]>, String> {
        if !s.flat {
            return Ok(Vec::new());
        }
        let pattern = self.flat_pattern_of(s.body, s.flipped)?;
        let Ok(pattern) = &*pattern else {
            return Ok(Vec::new());
        };
        let frame = &pattern.frame;
        let at = |p: [f64; 2]| {
            let local: Vec3 = std::array::from_fn(|i| {
                frame.origin[i] + p[0] * frame.x_axis[i] + p[1] * frame.y_axis[i]
            });
            s.transform.apply_point(local)
        };
        Ok(pattern
            .drawn_tangents()
            .iter()
            .map(|line| [at(line.start), at(line.end)])
            .collect())
    }

    fn flat_lines(
        &self,
        s: &Shown,
        spec: &ViewSpec,
        notes: bool,
        units: Units,
        source: usize,
    ) -> Result<(Vec<ViewEdge>, Vec<ViewNote>), String> {
        let mut edges = Vec::new();
        // Its bends' tangent lines (mitcad#5719): thin, as edges between
        // faces that meet smoothly, the blank's own, so that a choice of
        // tangent edges for its body keeps or leaves them (mitcad#5158).
        // The projection draws none of them: the developed faces meet in
        // one plane there.
        if spec.smooth {
            for [start, end] in self.tangent_lines(s)? {
                edges.push(ViewEdge {
                    visible: true,
                    kind: ViewEdgeKind::Smooth,
                    curve: ViewCurve::Line(spec.project(start), spec.project(end)),
                    source: Some(source),
                });
            }
        }
        let mut written = Vec::new();
        for line in self.bend_lines(s)? {
            let (a, b) = (spec.project(line.start), spec.project(line.end));
            edges.push(ViewEdge {
                visible: true,
                kind: ViewEdgeKind::Bend { up: line.up },
                curve: match line.seen_arc(|p| spec.project(p)) {
                    Some((center, radius, [start, end])) => ViewCurve::Arc {
                        center,
                        radius,
                        start,
                        end,
                    },
                    None => ViewCurve::Line(a, b),
                },
                source: None,
            });
            if notes && line.noted {
                written.push(ViewNote {
                    at: spec.project(line.middle()),
                    angle: (b[1] - a[1]).atan2(b[0] - a[0]),
                    text: line.note(units),
                });
            }
        }
        // A Lofted Flange's facet lines (mitcad#2512): thin, as edges
        // between faces that meet smoothly.
        if s.flat
            && let Ok(pattern) = self.flat_pattern_of(s.body, s.flipped)
            && let Ok(pattern) = &*pattern
        {
            let frame = &pattern.frame;
            let at = |p: [f64; 2]| {
                let local: Vec3 = std::array::from_fn(|i| {
                    frame.origin[i] + p[0] * frame.x_axis[i] + p[1] * frame.y_axis[i]
                });
                spec.project(s.transform.apply_point(local))
            };
            for line in &pattern.facet_lines {
                edges.push(ViewEdge {
                    visible: true,
                    kind: ViewEdgeKind::Smooth,
                    curve: ViewCurve::Line(at(line.start), at(line.end)),
                    source: None,
                });
            }
        }
        Ok((edges, written))
    }

    fn tear_lines(&self, s: &Shown, spec: &ViewSpec) -> Result<Vec<[P2; 2]>, String> {
        if !s.flat {
            return Ok(Vec::new());
        }
        let pattern = self.flat_pattern_of(s.body, s.flipped)?;
        let Ok(pattern) = &*pattern else {
            return Ok(Vec::new());
        };
        let frame = &pattern.frame;
        let at = |p: [f64; 2]| {
            let local: Vec3 = std::array::from_fn(|i| {
                frame.origin[i] + p[0] * frame.x_axis[i] + p[1] * frame.y_axis[i]
            });
            spec.project(s.transform.apply_point(local))
        };
        Ok(pattern
            .tears
            .iter()
            .map(|tear| [at(tear.start), at(tear.end)])
            .collect())
    }

    fn notes_units(&self, drawing: &Drawing, sheet: &DrawingSheet) -> Units {
        sheet
            .units
            .as_deref()
            .and_then(Units::by_symbol)
            .unwrap_or_else(|| Units::of(self.parameters().context().default_length_unit))
            .for_drawing(&drawing.defaults)
    }

    fn flat_view_json(
        &self,
        s: &Shown,
        spec: &ViewSpec,
        map: &ViewMap,
        size: [f64; 2],
        notes: bool,
        units: Units,
        tangents: bool,
    ) -> Value {
        // Its bends' tangent lines on the sheet as the view draws them
        // (mitcad#5719): none with Tangent Edges off.
        let tangent_lines: Vec<Value> = if tangents {
            self.tangent_lines(s)
                .unwrap_or_default()
                .iter()
                .map(|[a, b]| {
                    json!({
                        "line": [map.at(spec.project(*a)), map.at(spec.project(*b))],
                        "pen": compose::edge_pen(true, ViewEdgeKind::Smooth).name(),
                    })
                })
                .collect()
        } else {
            Vec::new()
        };
        let mut lines = self.bend_lines(s).unwrap_or_default();
        // In the bends' order (mitcad#3124), each bend's pieces in theirs.
        lines.sort_by_key(|line| (line.number, line.piece));
        let entries: Vec<Value> = lines
            .iter()
            .map(|line| {
                let kind = ViewEdgeKind::Bend { up: line.up };
                let mut entry = json!({
                    "bend": line.bend,
                    "piece": line.piece,
                    "up": line.up,
                    "pen": compose::edge_pen(true, kind).name(),
                    "angle": line.angle,
                    "radius": line.radius,
                    "line": [map.at(spec.project(line.start)), map.at(spec.project(line.end))],
                    "number": line.number,
                    "note": (notes && line.noted).then(|| line.note(units)),
                });
                // An arc of a curved fold's crease (mitcad#6787).
                if let Some(arc) = line.arc {
                    let [center, middle] = arc.map(|p| map.at(spec.project(p)));
                    entry["arc"] = json!({"center": center, "middle": middle});
                }
                entry
            })
            .collect();
        let mut bends: Vec<BendId> = lines.iter().map(|l| l.bend).collect();
        bends.dedup();
        // The side it is seen from (mitcad#4696): the body's Seen From, or
        // its other side when the view is flipped.
        let pattern = self.flat_pattern_of(s.body, s.flipped).ok();
        let pattern = pattern.as_ref().and_then(|p| p.as_ref().as_ref().ok());
        let seen_from = pattern.map(|p| p.def.reference_side);
        let mut value = json!({
            "body": s.body,
            "name": s.name,
            "occurrence": (!s.path.is_empty()).then(|| {
                s.path.iter().map(ToString::to_string).collect::<Vec<_>>().join("/")
            }),
            "size": size,
            "bends": bends.len(),
            "up": lines.iter().filter(|l| l.noted && l.up).count(),
            "down": lines.iter().filter(|l| l.noted && !l.up).count(),
            "bend_notes": notes,
            "flipped": s.flipped,
            "seen_from": seen_from,
            "bend_lines": entries,
            "tangent_edges": tangents,
            "tangent_lines": tangent_lines,
            // Its Tears' cut lines on the sheet (mitcad#4188), each slit
            // one line from its mouth to its bottom.
            "tears": self.tear_lines(s, spec).unwrap_or_default().iter().map(|[a, b]| {
                json!({
                    "line": [map.at(*a), map.at(*b)],
                    "length": (b[0] - a[0]).hypot(b[1] - a[1]),
                })
            }).collect::<Vec<_>>(),
        });
        // A blank that is an estimate says so, as the Flat Pattern it is of
        // does (mitcad#6670).
        if let Some(approximation) = pattern.and_then(|p| p.approximation()) {
            value["approximation"] = approximation;
        }
        value
    }
}

/// How far (view mm) a projected edge may lie outside a Tear's slit and
/// still be an edge of its notch (mitcad#4188): the kernel's projection of
/// the blank's straight edges is exact to well within it, and the slit is
/// [`TEAR_CLEARANCE`] wide.
const NOTCH_NEAR: f64 = 1e-6;

/// A Tear's slit in a view: from the middle of its mouth (`at`) along
/// `way` (a unit vector) to the middle of its bottom, `length` on.
struct Slot {
    at: P2,
    way: P2,
    length: f64,
}

impl Slot {
    fn of([a, b]: [P2; 2]) -> Option<Slot> {
        let d = [b[0] - a[0], b[1] - a[1]];
        let length = d[0].hypot(d[1]);
        (length > 0.0).then(|| Slot {
            at: a,
            way: [d[0] / length, d[1] / length],
            length,
        })
    }

    /// How far along the slit from its mouth and how far across it a
    /// point lies.
    fn local(&self, p: P2) -> (f64, f64) {
        let d = [p[0] - self.at[0], p[1] - self.at[1]];
        (
            d[0] * self.way[0] + d[1] * self.way[1],
            self.way[0] * d[1] - self.way[1] * d[0],
        )
    }

    fn across(&self, n: f64) -> bool {
        n.abs() <= TEAR_CLEARANCE / 2.0 + NOTCH_NEAR
    }

    fn inside(&self, p: P2) -> bool {
        let (t, n) = self.local(p);
        self.across(n) && t >= -NOTCH_NEAR && t <= self.length + NOTCH_NEAR
    }

    /// An edge without what lies in the slit: an edge all inside it (its
    /// bottom, the shorter side) goes; a side that runs on past the mouth
    /// keeps the part outside.
    fn without(&self, edge: ViewEdge) -> Vec<ViewEdge> {
        let ViewCurve::Line(a, b) = edge.curve else {
            let points = match &edge.curve {
                ViewCurve::Arc {
                    center,
                    radius,
                    start,
                    end,
                } => [*start, (start + end) / 2.0, *end]
                    .iter()
                    .map(|t| [center[0] + radius * t.cos(), center[1] + radius * t.sin()])
                    .collect(),
                ViewCurve::Polyline(points) => points.clone(),
                ViewCurve::Spline(spline) => spline.points.clone(),
                ViewCurve::Line(..) => Vec::new(),
            };
            if !points.is_empty() && points.iter().all(|p| self.inside(*p)) {
                return Vec::new();
            }
            return vec![edge];
        };
        if self.inside(a) && self.inside(b) {
            return Vec::new();
        }
        let ((ta, na), (tb, nb)) = (self.local(a), self.local(b));
        if !self.across(na) || !self.across(nb) || (tb - ta).abs() <= NOTCH_NEAR {
            return vec![edge];
        }
        // Along the slit, past its mouth or its bottom: the parts outside.
        let point = |t: f64| {
            let f = (t - ta) / (tb - ta);
            [a[0] + (b[0] - a[0]) * f, a[1] + (b[1] - a[1]) * f]
        };
        let (lo, hi) = (ta.min(tb), ta.max(tb));
        let mut out = Vec::new();
        for (from, to) in [(lo, hi.min(0.0)), (lo.max(self.length), hi)] {
            if to - from > NOTCH_NEAR {
                let (p, q) = if ta <= tb { (from, to) } else { (to, from) };
                out.push(ViewEdge {
                    curve: ViewCurve::Line(point(p), point(q)),
                    ..edge.clone()
                });
            }
        }
        out
    }
}

/// A Flat Pattern view's edges with its Tears' notches (mitcad#4188)
/// drawn as the cut sheet and the DXF draw them: the edges of each slit
/// (its two sides and its bottom, which the developed blank has as the
/// body has them) left out, and one line from the middle of its mouth to
/// the middle of its bottom in their place. `source` is the blank's index
/// among the shapes projected; edges of other shapes are kept.
pub(super) fn with_tears(edges: Vec<ViewEdge>, tears: &[[P2; 2]], source: usize) -> Vec<ViewEdge> {
    if tears.is_empty() {
        return edges;
    }
    let slots: Vec<Slot> = tears.iter().filter_map(|t| Slot::of(*t)).collect();
    let mut out = Vec::with_capacity(edges.len() + tears.len());
    for edge in edges {
        if edge.source.is_some_and(|k| k != source) {
            out.push(edge);
            continue;
        }
        let mut pieces = vec![edge];
        for slot in &slots {
            pieces = pieces.into_iter().flat_map(|e| slot.without(e)).collect();
        }
        out.extend(pieces);
    }
    out.extend(tears.iter().map(|&[a, b]| ViewEdge {
        visible: true,
        kind: ViewEdgeKind::Sharp,
        curve: ViewCurve::Line(a, b),
        source: Some(source),
    }));
    out
}

#[cfg(test)]
#[path = "drawing_flat_tests.rs"]
mod tests;
