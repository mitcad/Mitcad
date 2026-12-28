// SPDX-License-Identifier: MIT
//! A projected view made a base view, and a base view made a projected view
//! of another (mitcad#6966).
//!
//! Either way the view draws what it drew: its axes, scale, style, subject,
//! explode view, frame and breaks stay, written as its own or taken from its
//! parent, and with them everything kept in its coordinates (annotations,
//! lines, sketches, local sections) and the views that come from it. A
//! conversion that could not keep them is refused in words, the sheet
//! unchanged. Where a converted view goes on its parent's line is the
//! command's (`model-api/src/drawing_convert_view.rs`).

use super::def::{
    BodyEdges, DrawingSheet, DrawingView, Side, StandardView, Subject, SubjectBody, ViewDirection,
    ViewFrame, ViewKind, ViewStyle,
};
use super::dot;
use crate::datum::Vec3;

/// How far apart two axes that are the same may be.
const SAME: f64 = 1e-9;
/// How far a standard view's axes may be from those worked out through its
/// parent's: their last digits.
const ROUNDED: f64 = 1e-14;

fn same_axes(a: (Vec3, Vec3), b: (Vec3, Vec3), within: f64) -> bool {
    (0..3).all(|i| (a.0[i] - b.0[i]).abs() < within && (a.1[i] - b.1[i]).abs() < within)
}

fn no_view(id: u32) -> String {
    format!("there is no view {id} on the sheet")
}

/// Whether two views show the same: the same bodies in any order, the same
/// occurrence, Display State or pattern.
fn same_subject(a: &Subject, b: &Subject) -> bool {
    match (a, b) {
        (Subject::Bodies { bodies: a }, Subject::Bodies { bodies: b }) => {
            let within = |a: &[SubjectBody], b: &[SubjectBody]| a.iter().all(|x| b.contains(x));
            within(a, b) && within(b, a)
        }
        _ => a == b,
    }
}

/// What a view and the views from it take of a style: what a conversion
/// must leave as it was.
struct Styled {
    id: u32,
    style: ViewStyle,
    body_edges: Vec<BodyEdges>,
}

impl DrawingSheet {
    /// Whether two views show the same bodies (whatever their order) in the
    /// same explode view and in the same frame, so that what one shows the
    /// other does at the same place of the model: always so for views of one
    /// base view.
    pub fn shows_the_same(&self, a: u32, b: u32) -> bool {
        self.subject_view(a).is_some()
            && self.subject_view(b).is_some()
            && (self.subject_view(a) == self.subject_view(b)
                || (same_subject(&self.subject(a), &self.subject(b))
                    && self.explode(a) == self.explode(b)
                    && self.explode_step(a) == self.explode_step(b)
                    && self.frame(a) == self.frame(b)))
    }

    /// The style a view's own or its nearest ancestor's gives, without an
    /// isometric view's rule ([`DrawingSheet::style`]): what the views from
    /// it take.
    fn given_style(&self, id: u32) -> ViewStyle {
        self.lineage(id)
            .ok()
            .and_then(|views| views.iter().find_map(|v| v.style))
            .unwrap_or_default()
    }

    /// The styles of a view and of the views from it, parents first.
    fn styled_from(&self, id: u32) -> Vec<Styled> {
        std::iter::once(id)
            .chain(self.dependents(id))
            .map(|id| Styled {
                id,
                style: self.style(id),
                body_edges: self.body_edges(id).to_vec(),
            })
            .collect()
    }

    fn view_mut(&mut self, id: u32) -> Option<&mut DrawingView> {
        self.views.iter_mut().find(|v| v.id == id)
    }

    /// Gives each view whose style a conversion changed (an isometric
    /// view's Hidden Edges follow its kind, mitcad#4116) the style it had as
    /// its own.
    fn keep_styles(&mut self, before: Vec<Styled>) {
        for had in before {
            if self.style(had.id) == had.style && self.body_edges(had.id) == had.body_edges {
                continue;
            }
            if let Some(view) = self.view_mut(had.id) {
                view.style = Some(had.style);
                view.body_edges = had.body_edges;
            }
            self.mark_isometric_hidden_lines(had.id);
        }
    }

    /// Keeps whether a converted view counts as looking along a given
    /// direction, which its dimensions follow ([`DrawingView::given_direction`]);
    /// nothing is kept for a view along one of the model's axes, where it
    /// changes nothing.
    fn keep_given_direction(&mut self, id: u32, was: bool) {
        let along_an_axis = self
            .axes(id)
            .is_ok_and(|(eye, _)| eye.iter().filter(|c| c.abs() < SAME).count() == 2);
        if !along_an_axis
            && self.along_a_given_direction(id) != was
            && let Some(view) = self.view_mut(id)
        {
            view.given_direction = Some(was);
        }
    }

    /// Makes a projected view a base view (mitcad#6966, *Convert to Base
    /// View*): it looks where it looked, turned as it was, and what it took
    /// from its parent is its own: scale, style, subject, explode view,
    /// frame and the breaks it inherited. The views from it stay its own;
    /// its old parent is as it was and no longer takes it along.
    pub fn convert_to_base(&mut self, id: u32) -> Result<(), String> {
        let view = self.view(id).ok_or_else(|| no_view(id))?;
        if !matches!(view.kind, ViewKind::Projected { .. }) {
            return Err("only a projected view is converted to a base view".to_owned());
        }
        // Its direction before its own rotation, which it keeps: its axes
        // are worked out as they were.
        let axes = self.own_axes(id)?;
        let direction = StandardView::of_axes(axes.0, axes.1)
            .filter(|standard| same_axes(standard.axes(), axes, ROUNDED))
            .map_or(
                ViewDirection::Given {
                    toward_eye: axes.0,
                    x_axis: axes.1,
                },
                ViewDirection::Named,
            );
        let (subject, scope) = self
            .lineage(id)?
            .last()
            .map(|base| (base.subject.clone(), base.scope.clone()))
            .unwrap_or_default();
        let scale = self.scale(id);
        let notation = self.scale_notation(id);
        let explode = self.explode(id);
        let explode_step = self.explode_step(id);
        let frame = self.frame(id);
        let breaks = self.breaks(id);
        let given_style = self.given_style(id);
        let given = self.along_a_given_direction(id);
        let before = self.styled_from(id);
        let edges = self.body_edges(id).to_vec();
        let view = self.view_mut(id).ok_or_else(|| no_view(id))?;
        view.kind = ViewKind::Base { direction };
        if view.scale.is_none() {
            view.scale = Some(scale);
            view.scale_notation = notation;
        }
        if view.style.is_none() {
            view.style = Some(given_style);
            view.body_edges = edges;
        }
        view.subject = subject;
        view.scope = scope;
        view.explode = explode;
        view.explode_step_id = explode_step;
        view.frame = frame;
        view.breaks = breaks;
        view.inherit_breaks = false;
        self.keep_styles(before);
        self.keep_given_direction(id, given);
        Ok(())
    }

    /// The side of `parent` on which a view projected from it would look as
    /// the base view `id` looks, by the sheet's projection method; refused in
    /// words when there is none.
    fn side_seen_as(&self, id: u32, parent: u32) -> Result<Side, String> {
        let axes = self.axes(id)?;
        let from = self.axes(parent)?;
        let seen = |side: Side| side.axes(from, self.projection);
        if let Some(side) = Side::ALL
            .into_iter()
            .find(|side| same_axes(seen(*side), axes, SAME))
        {
            return Ok(side);
        }
        // The same way seen, turned otherwise on the sheet.
        let turned = Side::ALL
            .into_iter()
            .any(|side| dot(seen(side).0, axes.0) > 1.0 - SAME);
        Err(if turned {
            "the view is turned on the sheet unlike a view projected from that one: turn it with \
             its Orientation or Rotation first"
        } else {
            "the view looks another way than any view projected from that one does: click another \
             view, or change its Orientation first"
        }
        .to_owned())
    }

    /// Makes a base view a projected view of `parent` (mitcad#6966, *Convert
    /// to Projected View*), in line with it: only where a view projected from
    /// `parent` to one side would look just as it does and show the same.
    /// Its breaks stay its own (Inherit Break off); its scale and its style
    /// too where they differ from its parent's, else it takes them from now
    /// on. It stays at its place: the command moves it onto its parent's
    /// line. Gives the side.
    pub fn convert_to_projected(&mut self, id: u32, parent: u32) -> Result<Side, String> {
        let view = self.view(id).ok_or_else(|| no_view(id))?;
        if !matches!(view.kind, ViewKind::Base { .. }) {
            return Err("only a base view is converted to a projected view".to_owned());
        }
        if parent == id {
            return Err(
                "a view is not projected from itself: click the view it is to be projected from"
                    .to_owned(),
            );
        }
        if self.view(parent).is_none() {
            return Err("a view is projected from a view on its own sheet".to_owned());
        }
        if self.dependents(id).contains(&parent) {
            return Err(
                "that view comes from the view to convert: click a view that does not".to_owned(),
            );
        }
        for shown in [self.subject(id), self.subject(parent)] {
            if shown.model_space().is_some() {
                return Err(
                    "a model space view has no projected views and cannot become one".to_owned(),
                );
            }
            if shown.flat_pattern().is_some() {
                return Err(
                    "a Flat Pattern view has no projected views and cannot become one".to_owned(),
                );
            }
        }
        if !self.shows_the_same(id, parent) {
            return Err(
                "the two views show different things: a projected view shows the bodies, the \
                 explode view and the frame of the view it comes from"
                    .to_owned(),
            );
        }
        let side = self.side_seen_as(id, parent)?;
        let same_scale = self.scale(id) == self.scale(parent)
            && self.scale_notation(id) == self.scale_notation(parent);
        let scale = self.scale(id);
        let given_style = self.given_style(id);
        let same_style = given_style == self.given_style(parent)
            && self.body_edges(id) == self.body_edges(parent);
        let given = self.along_a_given_direction(id);
        let before = self.styled_from(id);
        self.place_after(id, parent);
        let view = self.view_mut(id).ok_or_else(|| no_view(id))?;
        view.kind = ViewKind::Projected { parent, side };
        // Turned as its parent's projected view is: its turn is the side's.
        view.rotation = 0.0;
        view.aligned = true;
        view.inherit_breaks = false;
        view.subject = None;
        view.scope = None;
        view.explode = None;
        view.explode_step_id = None;
        view.frame = ViewFrame::Assembly;
        if same_scale {
            view.scale = None;
            view.scale_notation = None;
        } else {
            view.scale = Some(scale);
        }
        if same_style {
            view.style = None;
            view.body_edges = Vec::new();
            view.isometric_hidden_lines = false;
        } else {
            view.style = Some(given_style);
        }
        self.keep_styles(before);
        self.keep_given_direction(id, given);
        Ok(side)
    }

    /// Puts a view and the views from it right after `parent` in the
    /// sheet's order when they stand before it: a parent comes before the
    /// views from it. The others keep their order.
    fn place_after(&mut self, id: u32, parent: u32) {
        if self.view_index(id) > self.view_index(parent) {
            return;
        }
        let from = self.dependents(id);
        let (moved, mut rest): (Vec<_>, Vec<_>) = std::mem::take(&mut self.views)
            .into_iter()
            .partition(|v| v.id == id || from.contains(&v.id));
        let at = rest
            .iter()
            .position(|v| v.id == parent)
            .map_or(rest.len(), |i| i + 1);
        rest.splice(at..at, moved);
        self.views = rest;
    }
}
