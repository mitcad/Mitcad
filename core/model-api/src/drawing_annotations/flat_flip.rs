// SPDX-License-Identifier: MIT
//! A Flat Pattern view seen from its other side (mitcad#4781, after the
//! Flip of mitcad#4696): what the view and the views from it keep in their
//! coordinates follows the mirrored projection, so that it stays on the
//! same features of the blank.
//!
//! A view that turns to the other side of its blank looks along the
//! reversed eye with its x axis reversed: every point of the blank lies at
//! its mirror image in the view's coordinates (about the view's origin,
//! the projection of the model's origin, which stays at the view's place).
//! The mirror is worked out from the view's axes before and after, as it
//! is drawn (`current_sheet`), so it holds for a view turned on the sheet
//! too. Then:
//!
//! - each detail view's circle (its centre, in its parent's coordinates)
//!   is mirrored, and the detail with it;
//! - the view's breaks (and its details') are mirrored on the axis the
//!   mirror turns over;
//! - each annotation of the view and of its details is carried by
//!   [`annotate::mirrored_with_view`] with its picks as each side shows
//!   them: a leader's text and a dimension's line and text where the
//!   mirror takes them. Their picks are model topology and bend lines,
//!   found again on the other side as they are;
//! - what is drawn in the view and in the views from it (lines, arcs,
//!   texts, hatches) and their local sections are mirrored (mitcad#4827):
//!   an arc from where its end went to where its start went, a text's
//!   letters' box about the mirrored middle of its box (they still read
//!   from left to right), a local section's corners and sides.
//!
//! The same happens when the Seen From of the body a Flat Pattern view
//! shows changes (`set_flat_pattern`'s `reference_side`): each such view of
//! every drawing turns to the other side as a Flip would turn it
//! ([`FlatFlipOps::seen_from_turns`]), in the same undo step as the change.
//!
//! Another fixed panel (`set_flat_pattern`'s `stationary`, or its x axis
//! setting) lays the blank elsewhere: the new fixed panel stays where it
//! is, the rest of the blank, the old fixed panel too, unfolds from it. In
//! a Flat Pattern view the blank turns in the view's plane and moves
//! (mitcad#4827, [`FlatFlipOps::fixed_panel_moves`]): how, is worked out
//! from where the new fixed panel lies in the view before and after. Each
//! Flat Pattern view of the body and its details carry along what they
//! keep in their coordinates, in the same undo step as the change: their
//! details' circles, their breaks (by quarter turns only: another turn is
//! refused in words), their annotations (turned as a view turned in its
//! plane turns them, then moved), what is drawn in them and their local
//! sections. A Flat Pattern view has no views projected or cut from it
//! (the drawing's check refuses them, mitcad#2280): its details are all
//! that share its coordinates.
//!
//! The frame of a Flat Pattern saved before mitcad#4967 saw a panel whose
//! material lies along its front frame's normal (a Face's) from the back;
//! any edit of it (`set_flat_pattern` with more than Show) gives it the
//! frame seen from its Seen From side ([`FlatPatternDef::keeps_frame`]),
//! which lays the blank mirrored in its views. A view then carries what it
//! keeps mirrored as a Flip mirrors it, then turned and moved; breaks turn
//! over on the view's y axis first, annotations go by
//! [`annotate::mirrored_with_view`] with their picks found again where
//! they are.

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::profile::SketchFrame;
use mitcad_model::sheet::flat::{FlatDomain, FlatPattern, FlatPatternDef, FlatXAxis};
use mitcad_model::sheet::{PanelId, SheetDomainRef, SheetReferenceSide};
use mitcad_model::transform::Transform;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::{self, Seen, SketchItem, ViewAnnotation};
use mitcad_model_drawing::def::{
    Drawing, DrawingSheet, DrawingUid, LocalSection, Subject, ViewDirection, ViewKind,
};
use mitcad_model_drawing::sheet::text_width;
use mitcad_vec3::{cross, dot, unit_div as unit};

use super::{DrawingAnnotationsLocal, ViewAt, shown_seen};
use crate::ApiError;
use crate::drawings::turned_breaks;
use crate::prelude::*;

/// A view's annotations' picks as the view shows them, or None where one
/// of them is not found there.
fn seen_on<K: Kernel>(
    doc: &Document<K>,
    view: &ViewAt<'_>,
    annotation: &ViewAnnotation,
) -> Option<Vec<Seen>> {
    let points = view.true_distance(annotation.kind, annotation.along, &annotation.picks);
    let seen = annotation
        .picks
        .iter()
        .map(|p| doc.resolve_found(view, p).map(|f| shown_seen(points, &f)))
        .collect::<Result<Vec<_>, _>>()
        .ok()?;
    // Its reference edge after its picks (mitcad#5429).
    super::with_reference(doc, view, annotation, seen).ok()
}

fn mirrored(m: [[f64; 2]; 2], p: P2) -> P2 {
    [
        m[0][0] * p[0] + m[0][1] * p[1],
        m[1][0] * p[0] + m[1][1] * p[1],
    ]
}

/// Where a text drawn in a view (its first line starting at `at`, its
/// letters `height` paper mm high, the view `scale` sheet mm per view mm)
/// starts when what the view shows is carried by `f` (mitcad#4827): its
/// letters' box about the place `f` takes the box's middle to, as its
/// letters still read from left to right on the sheet.
fn text_carried(words: &str, at: P2, height: f64, scale: f64, f: &dyn Fn(P2) -> P2) -> P2 {
    let lines: Vec<&str> = words.lines().collect();
    let width = lines
        .iter()
        .map(|l| text_width(l.trim_end(), height))
        .fold(0.0, f64::max);
    // Each line 1.6 times the letters' height below the one before it, as
    // `annotate::lay_out_sketch` sets them.
    let below = lines.len().saturating_sub(1) as f64 * height * 1.6;
    let s = scale.max(1e-9);
    let middle = [width / 2.0 / s, (height - below) / 2.0 / s];
    let moved = f([at[0] + middle[0], at[1] + middle[1]]);
    [moved[0] - middle[0], moved[1] - middle[1]]
}

/// What is drawn in views `ids` of `sheet` and their local sections
/// carried with what the views show (mitcad#4827): a text by
/// [`text_carried`] with `f`, each other item by `item`, each local
/// section by `local`; `letters` the drawing's letters' height.
fn drawn_carried(
    sheet: &mut DrawingSheet,
    ids: &[u32],
    letters: f64,
    f: &dyn Fn(P2) -> P2,
    item: &dyn Fn(&mut SketchItem),
    local: &dyn Fn(&mut LocalSection),
) {
    let scales: Vec<f64> = sheet.views.iter().map(|v| sheet.scale(v.id)).collect();
    for (view, scale) in sheet.views.iter_mut().zip(scales) {
        if !ids.contains(&view.id) {
            continue;
        }
        for drawn in &mut view.sketch {
            match drawn {
                SketchItem::Text {
                    text, at, height, ..
                } => *at = text_carried(text, *at, height.unwrap_or(letters), scale, f),
                other => item(other),
            }
        }
        for section in &mut view.local_sections {
            local(section);
        }
    }
}

/// A view point `p` of the blank before goes to `turn · p + shift`
/// (mitcad#4827): the blank turned in the view's plane and moved, as
/// another fixed panel lays it; or mirrored, turned and moved, where the
/// new fixed panel's frame lays the blank as its other side is seen
/// (`turn` a reflection: its y axis turned over, then turned).
#[derive(Debug, Clone, Copy)]
struct BlankMove {
    turn: [[f64; 2]; 2],
    shift: P2,
}

impl BlankMove {
    fn at(&self, p: P2) -> P2 {
        let q = mirrored(self.turn, p);
        [q[0] + self.shift[0], q[1] + self.shift[1]]
    }

    /// Its turn, radians counter-clockwise (after the y axis turned over,
    /// where it mirrors).
    fn angle(&self) -> f64 {
        self.turn[1][0].atan2(self.turn[0][0])
    }

    /// Whether it mirrors the blank.
    fn mirrors(&self) -> bool {
        self.turn[0][0] * self.turn[1][1] - self.turn[0][1] * self.turn[1][0] < 0.0
    }

    /// Its move alone, without the turn.
    fn slide(&self, p: P2) -> P2 {
        [p[0] + self.shift[0], p[1] + self.shift[1]]
    }
}

/// A Flat Pattern's blank as its views lay it (mitcad#4827): its frame in
/// the body's coordinates and where each of its panels and bends lies in
/// the frame.
#[derive(Debug, Clone, Copy)]
struct Blank<'a> {
    frame: &'a SketchFrame,
    domains: &'a [FlatDomain],
}

impl<'a> Blank<'a> {
    fn of<S>(pattern: &'a FlatPattern<S>) -> Self {
        Self {
            frame: &pattern.frame,
            domains: &pattern.domains,
        }
    }
}

/// How a Flat Pattern's panel `panel` (its own chart's coordinates) lies
/// in a view of the blank `blank` where the body is placed by `transform`,
/// the view looking square onto the blank along the pattern's frame (as
/// [`DrawingFlatOps::flat_axes`] sets it): the linear part and where the
/// chart's origin lies, with the view's direction to the eye and x axis.
/// None where the panel is not in the pattern or the frame is no frame.
fn panel_in_view(
    blank: Blank<'_>,
    panel: PanelId,
    transform: &Transform,
) -> Option<([[f64; 2]; 2], P2, Vec3, Vec3)> {
    let to_flat = blank
        .domains
        .iter()
        .find(|d| d.domain == SheetDomainRef::Panel(panel))?
        .to_flat;
    let frame = blank.frame;
    let x = unit(transform.apply_vector(frame.x_axis))?;
    let y = unit(transform.apply_vector(frame.y_axis))?;
    let eye = unit(cross(x, y))?;
    let x = unit(cross(cross(eye, x), eye)).unwrap_or(x);
    let y = cross(eye, x);
    let at = |q: P2| -> P2 {
        let f = to_flat.point(q);
        let local: Vec3 = std::array::from_fn(|i| {
            frame.origin[i] + f[0] * frame.x_axis[i] + f[1] * frame.y_axis[i]
        });
        let w = transform.apply_point(local);
        [dot(w, x), dot(w, y)]
    };
    let (o, a, b) = (at([0.0, 0.0]), at([1.0, 0.0]), at([0.0, 1.0]));
    Some((
        [[a[0] - o[0], b[0] - o[0]], [a[1] - o[1], b[1] - o[1]]],
        o,
        eye,
        x,
    ))
}

/// How the blank moves in a view from `before` to `after`, both laid with
/// panel `panel` where it is (mitcad#4827), with the view's direction to
/// the eye and x axis afterwards; None where it cannot be worked out, the
/// blank would change its size or shape, or nothing moves. A blank laid
/// mirrored (the new fixed panel's frame seeing the side of its chart the
/// old one's did not) is a reflection, which the view carries too.
fn blank_moved(
    before: Blank<'_>,
    after: Blank<'_>,
    panel: PanelId,
    transform: &Transform,
) -> Option<(BlankMove, Vec3, Vec3)> {
    let (lb, ob, _, _) = panel_in_view(before, panel, transform)?;
    let (la, oa, eye, x) = panel_in_view(after, panel, transform)?;
    let det = lb[0][0] * lb[1][1] - lb[0][1] * lb[1][0];
    if det.abs() < 1e-12 {
        return None;
    }
    let inverse = [
        [lb[1][1] / det, -lb[0][1] / det],
        [-lb[1][0] / det, lb[0][0] / det],
    ];
    let turn: [[f64; 2]; 2] = std::array::from_fn(|r| {
        std::array::from_fn(|c| la[r][0] * inverse[0][c] + la[r][1] * inverse[1][c])
    });
    // A turn, or a mirror and a turn: its columns of unit length, square
    // to each other.
    let length = |c: usize| turn[0][c].hypot(turn[1][c]);
    let across = turn[0][0] * turn[0][1] + turn[1][0] * turn[1][1];
    if (length(0) - 1.0).abs() > 1e-6 || (length(1) - 1.0).abs() > 1e-6 || across.abs() > 1e-6 {
        return None;
    }
    let moved = mirrored(turn, ob);
    let shift = [oa[0] - moved[0], oa[1] - moved[1]];
    let blank = BlankMove { turn, shift };
    // Where it stays, nothing moves.
    if !blank.mirrors()
        && turn[1][0].abs() < 1e-12
        && turn[0][0] > 0.0
        && shift.iter().all(|v| v.abs() < 1e-9)
    {
        return None;
    }
    Some((blank, eye, x))
}

/// The views of `sheet` whose coordinates are view `id`'s: it and its
/// details, theirs too.
///
/// On another sheet than the view's (mitcad#6961), its details there: the
/// view, and any between that is on another sheet, are listed too.
fn with_details(sheet: &DrawingSheet, id: u32) -> Vec<u32> {
    let mut ids = vec![id];
    loop {
        let more: Vec<u32> = sheet
            .views
            .iter()
            .chain(sheet.elsewhere.iter().map(|e| &e.view))
            .filter(|v| !ids.contains(&v.id))
            .filter(|v| matches!(&v.kind, ViewKind::Detail { parent, .. } if ids.contains(parent)))
            .map(|v| v.id)
            .collect();
        if more.is_empty() {
            return ids;
        }
        ids.extend(more);
    }
}

/// Carries what Flat Pattern view `id` of `sheet` and its details keep in
/// their coordinates with its blank moved by `moved` (mitcad#4827): its
/// details' circles, its breaks (by quarter turns only; refused in words
/// otherwise), its annotations, what is drawn in it and its local
/// sections; its stored direction set to `eye` and `x`.
fn follow_blank(
    sheet: &mut DrawingSheet,
    id: u32,
    moved: BlankMove,
    letters: f64,
    eye: Vec3,
    x: Vec3,
) -> Result<(), ApiError> {
    let ids = with_details(sheet, id);
    let angle = moved.angle();
    let degrees = angle.to_degrees();
    let quarters = (degrees / 90.0).round();
    let has_breaks = sheet
        .views
        .iter()
        .any(|v| ids.contains(&v.id) && !v.breaks.is_empty());
    if has_breaks && (degrees - 90.0 * quarters).abs() > 1e-6 {
        return Err(ApiError(
            "a drawing's Flat Pattern view of this body has breaks, and with this Fixed Face \
             its blank turns by other than quarter turns, which breaks cannot follow (Remove \
             Breaks first)"
                .to_owned(),
        ));
    }
    let at = |p: P2| moved.at(p);
    let slide = |p: P2| moved.slide(p);
    let mirrors = moved.mirrors();
    if mirrors {
        // Mirrored as a Flip mirrors them, then moved.
        drawn_carried(
            sheet,
            &ids,
            letters,
            &at,
            &|item| {
                item.mirrored(moved.turn);
                item.carried(&slide, 0.0, 1.0);
            },
            &|local| {
                local.mirrored(moved.turn);
                local.carried(&slide, 0.0);
            },
        );
    } else {
        drawn_carried(
            sheet,
            &ids,
            letters,
            &at,
            &|item| item.carried(&at, angle, 1.0),
            &|local| local.carried(&at, angle),
        );
    }
    for view in sheet.views.iter_mut().filter(|v| ids.contains(&v.id)) {
        if view.id == id && matches!(view.kind, ViewKind::Base { .. }) {
            view.kind = ViewKind::Base {
                direction: ViewDirection::Given {
                    toward_eye: eye,
                    x_axis: x,
                },
            };
        }
        if let ViewKind::Detail { parent, center, .. } = &mut view.kind
            && ids.contains(parent)
        {
            *center = at(*center);
        }
        // A mirror turns the view's y axis over first.
        if mirrors {
            for b in view.breaks.iter_mut().filter(|b| b.direction.axis() == 1) {
                (b.from, b.to) = (-b.to, -b.from);
            }
        }
        turned_breaks(&mut view.breaks, quarters as i64);
        for b in &mut view.breaks {
            let shift = moved.shift[b.direction.axis()];
            (b.from, b.to) = (b.from + shift, b.to + shift);
        }
        for annotation in &mut view.annotations {
            // Mirrored as a Flip mirrors one whose picks are not seen (the
            // blank laid anew is not drawn yet): its picks are found again
            // where they are.
            if mirrors {
                annotate::mirrored_with_view(annotation, moved.turn, None, None);
            } else {
                annotate::turned_with_view(annotation, degrees);
            }
            if let Some(p) = annotation.at {
                annotation.at = Some([p[0] + moved.shift[0], p[1] + moved.shift[1]]);
            }
        }
    }
    Ok(())
}

pub(crate) trait FlatFlipOps<K: Kernel> {
    /// Carries what view `id` of sheet `si` (a Flat Pattern view) and the
    /// views from it keep in their coordinates from `before` over to
    /// `after`, where the view looks at its blank from the other side:
    /// its details' circles, its breaks and its annotations mirrored with
    /// the projection; the view's stored direction set to the one it is
    /// drawn along. Nothing changes when the view does not look from the
    /// other side in `after` (or cannot be worked out on either).
    fn follow_flat_flip(
        &self,
        before: &Drawing,
        after: &mut Drawing,
        si: usize,
        id: u32,
    ) -> Result<(), ApiError>;

    /// [`FlatFlipOps::follow_flat_flip`] for what of it is on sheet `si`:
    /// the view and the views from it there, or, on another sheet than the
    /// view's, its details there (mitcad#6961).
    fn follow_flat_flip_on(
        &self,
        before: &Drawing,
        after: &mut Drawing,
        si: usize,
        id: u32,
    ) -> Result<(), ApiError>;

    /// The drawings whose Flat Pattern views of `body` turn to the other
    /// side when the body's Seen From becomes `side` (mitcad#4781), each
    /// with its views' details, breaks and annotations carried over as a
    /// Flip carries them; none when the side stays.
    fn seen_from_turns(
        &self,
        body: BodyUid,
        side: SheetReferenceSide,
    ) -> Result<Vec<(DrawingUid, Drawing)>, ApiError>;

    /// The drawings whose Flat Pattern views of `body` see its blank turn
    /// or move when its fixed panel becomes `stationary` and its x axis
    /// setting `x_axis` (mitcad#4827; each left out: kept), each with what
    /// those views and their details keep in their coordinates carried
    /// with the blank ([`follow_blank`]). `turned` are the drawings a Seen
    /// From change in the same command gives ([`FlatFlipOps::seen_from_turns`],
    /// `side` the Seen From afterwards): they are carried on from there,
    /// and are among those given back. Refused in words where a view's
    /// breaks cannot follow. A change that gives a Flat Pattern saved
    /// before mitcad#4967 the frame seen from its Seen From side
    /// ([`FlatPatternDef::seen_side`]) lays the blank mirrored, which the
    /// views follow too, the fixed panel kept or not.
    fn fixed_panel_moves(
        &self,
        body: BodyUid,
        stationary: Option<PanelId>,
        x_axis: Option<FlatXAxis>,
        side: Option<SheetReferenceSide>,
        turned: Vec<(DrawingUid, Drawing)>,
    ) -> Result<Vec<(DrawingUid, Drawing)>, ApiError>;
}

impl<K: Kernel> FlatFlipOps<K> for Document<K> {
    fn follow_flat_flip(
        &self,
        before: &Drawing,
        after: &mut Drawing,
        si: usize,
        id: u32,
    ) -> Result<(), ApiError> {
        // The views from it on its sheet, then its details on other sheets
        // (mitcad#6961), each sheet with the view as it is there.
        after.link_sheets();
        for k in 0..after.sheets.len() {
            if k == si || !after.sheets[k].dependents(id).is_empty() {
                self.follow_flat_flip_on(before, after, k, id)?;
                after.link_sheets();
            }
        }
        Ok(())
    }

    fn follow_flat_flip_on(
        &self,
        before: &Drawing,
        after: &mut Drawing,
        si: usize,
        id: u32,
    ) -> Result<(), ApiError> {
        // The mirror from the view's axes before and after, as it is drawn;
        // its kind as drawn now; it and the views from it.
        let found = {
            let (Some(was), Some(now)) = (before.sheets.get(si), after.sheets.get(si)) else {
                return Ok(());
            };
            let was = self.current_sheet(before.component, was);
            let now = self.current_sheet(after.component, now);
            match (was.axes(id), now.axes(id)) {
                // Only a view seen from the other side: its eye reversed.
                (Ok((eye, x)), Ok((new_eye, new_x))) if dot(eye, new_eye) < -1.0 + 1e-9 => {
                    let (y, new_y) = (cross(eye, x), cross(new_eye, new_x));
                    let m = [
                        [dot(x, new_x), dot(y, new_x)],
                        [dot(x, new_y), dot(y, new_y)],
                    ];
                    let mut ids: Vec<u32> = now.view(id).map(|v| v.id).into_iter().collect();
                    ids.extend(now.dependents(id));
                    Some((m, now.view(id).map(|v| v.kind.clone()), ids))
                }
                _ => None,
            }
        };
        let Some((m, direction, ids)) = found else {
            return Ok(());
        };
        // What is drawn in it and in the views from it, and their local
        // sections, on the same features of the blank (mitcad#4827).
        let text = after.defaults.text(None);
        drawn_carried(
            &mut after.sheets[si],
            &ids,
            text,
            &|p| mirrored(m, p),
            &|item| item.mirrored(m),
            &|local| local.mirrored(m),
        );
        let sheet = &mut after.sheets[si];
        // The direction it is drawn along from now on.
        if let (Some(ViewKind::Base { direction }), Some(i)) = (direction, sheet.view_index(id)) {
            sheet.views[i].kind = ViewKind::Base { direction };
        }
        // Its details enlarge what they enlarged, and its breaks take out
        // what they took out (a view with breaks turns by quarter turns
        // only, so the mirror is along an axis of the view).
        let along_axes = m[0][1].abs() < 1e-9 && m[1][0].abs() < 1e-9;
        for view in sheet.views.iter_mut().filter(|v| ids.contains(&v.id)) {
            if let ViewKind::Detail { center, .. } = &mut view.kind {
                *center = mirrored(m, *center);
            }
            if along_axes {
                for b in &mut view.breaks {
                    if m[b.direction.axis()][b.direction.axis()] < 0.0 {
                        (b.from, b.to) = (-b.to, -b.from);
                    }
                }
            }
        }
        // Its annotations and its details' with their picks as each side
        // shows them.
        let any = after.sheets[si]
            .views
            .iter()
            .any(|v| ids.contains(&v.id) && !v.annotations.is_empty());
        if !any {
            return Ok(());
        }
        let evaluated_before = self.evaluate_views(before, si);
        let evaluated_after = self.evaluate_views(after, si);
        let mut carried: Vec<(u32, Vec<ViewAnnotation>)> = Vec::new();
        for &vid in &ids {
            let Some(view) = after.sheets[si].view(vid) else {
                continue;
            };
            let Some(old_view) = before.sheets[si].view(vid) else {
                continue;
            };
            let on_before = self.view_at(before, si, &evaluated_before, vid).ok();
            let on_after = self.view_at(after, si, &evaluated_after, vid).ok();
            let (frame_before, frame_after) = (
                on_before.as_ref().map(|v| v.frame()),
                on_after.as_ref().map(|v| v.frame()),
            );
            let mut annotations = view.annotations.clone();
            for annotation in &mut annotations {
                let old = old_view
                    .annotations
                    .iter()
                    .find(|a| a.id == annotation.id)
                    .cloned()
                    .unwrap_or_else(|| annotation.clone());
                let seen_before = on_before.as_ref().and_then(|v| seen_on(self, v, &old));
                let seen_after = on_after.as_ref().and_then(|v| seen_on(self, v, annotation));
                let b = seen_before.as_deref().zip(frame_before.as_ref());
                let a = seen_after.as_deref().zip(frame_after.as_ref());
                annotate::mirrored_with_view(annotation, m, b, a);
            }
            carried.push((vid, annotations));
        }
        let sheet = &mut after.sheets[si];
        for (vid, annotations) in carried {
            if let Some(i) = sheet.view_index(vid) {
                sheet.views[i].annotations = annotations;
            }
        }
        Ok(())
    }

    fn seen_from_turns(
        &self,
        body: BodyUid,
        side: SheetReferenceSide,
    ) -> Result<Vec<(DrawingUid, Drawing)>, ApiError> {
        let current = self
            .flat_pattern_defs()
            .get(&body)
            .map_or(SheetReferenceSide::Front, |d| d.reference_side);
        if current == side {
            return Ok(Vec::new());
        }
        let shows = |kind: &ViewKind, subject: &Option<Subject>| {
            matches!(kind, ViewKind::Base { .. })
                && matches!(subject, Some(Subject::FlatPattern { body: b, .. }) if *b == body)
        };
        let mut out = Vec::new();
        for drawing in self.drawings() {
            let mut changed = Drawing::clone(drawing);
            for si in 0..drawing.sheets.len() {
                let ids: Vec<u32> = drawing.sheets[si]
                    .views
                    .iter()
                    .filter(|v| shows(&v.kind, &v.subject))
                    .map(|v| v.id)
                    .collect();
                for id in ids {
                    // Seen from the other side, as its Flip would show it
                    // now; then following the body's Seen From again, which
                    // the change makes that side.
                    let before = changed.clone();
                    let toggle = |d: &mut Drawing| {
                        if let Some(i) = d.sheets[si].view_index(id)
                            && let Some(Subject::FlatPattern { flipped, .. }) =
                                &mut d.sheets[si].views[i].subject
                        {
                            *flipped = !*flipped;
                        }
                        d.link_sheets();
                    };
                    toggle(&mut changed);
                    self.follow_flat_flip(&before, &mut changed, si, id)?;
                    toggle(&mut changed);
                }
            }
            if changed != **drawing {
                out.push((drawing.uid, changed));
            }
        }
        Ok(out)
    }

    fn fixed_panel_moves(
        &self,
        body: BodyUid,
        stationary: Option<PanelId>,
        x_axis: Option<FlatXAxis>,
        side: Option<SheetReferenceSide>,
        turned: Vec<(DrawingUid, Drawing)>,
    ) -> Result<Vec<(DrawingUid, Drawing)>, ApiError> {
        // The settings the views' blanks have now (the item's, or a new
        // one's) and those the change gives.
        let Ok(outcome) = self.developed_flat_pattern(body) else {
            return Ok(turned);
        };
        let Ok(current) = &*outcome else {
            return Ok(turned);
        };
        let was = current.def.clone();
        let mut now = was.clone();
        if let Some(panel) = stationary {
            now.stationary = panel;
        }
        if let Some(x) = x_axis {
            now.x_axis = x;
        }
        // An edit gives a Flat Pattern saved before mitcad#4967 the frame
        // seen from its Seen From side, as `set_flat_pattern` does: the
        // blank laid mirrored where its fixed panel was seen from its back.
        if !FlatPatternDef::keeps_frame(stationary, x_axis, side) {
            now.seen_side = true;
        }
        if now.stationary == was.stationary
            && now.x_axis == was.x_axis
            && now.seen_side == was.seen_side
        {
            return Ok(turned);
        }
        let side = side.unwrap_or(was.reference_side);
        let other = |s: SheetReferenceSide| match s {
            SheetReferenceSide::Front => SheetReferenceSide::Back,
            SheetReferenceSide::Back => SheetReferenceSide::Front,
        };
        let letters_of = |d: &Drawing| d.defaults.text(None);
        let mut out = turned;
        for drawing in self.drawings() {
            let given = out.iter().position(|(uid, _)| *uid == drawing.uid);
            let base = match given {
                Some(i) => out[i].1.clone(),
                None => Drawing::clone(drawing),
            };
            let mut changed = base.clone();
            for si in 0..changed.sheets.len() {
                let views: Vec<(u32, Subject)> = changed.sheets[si]
                    .views
                    .iter()
                    .filter(|v| matches!(v.kind, ViewKind::Base { .. }))
                    .filter(|v| {
                        matches!(&v.subject,
                            Some(Subject::FlatPattern { body: b, .. }) if *b == body)
                    })
                    .filter_map(|v| v.subject.clone().map(|s| (v.id, s)))
                    .collect();
                for (id, subject) in views {
                    let Subject::FlatPattern { flipped, .. } = &subject else {
                        continue;
                    };
                    // The blank on the side the view shows after the
                    // change, laid by each panel.
                    let seen = if *flipped { other(side) } else { side };
                    let before_def = FlatPatternDef {
                        reference_side: seen,
                        ..was.clone()
                    };
                    let after_def = FlatPatternDef {
                        reference_side: seen,
                        ..now.clone()
                    };
                    let Some(shown) = self
                        .subject_shown(changed.component, &subject)
                        .ok()
                        .and_then(|(shown, _)| shown.into_iter().next())
                    else {
                        continue;
                    };
                    let (before, after) = (
                        self.flat_pattern_with(body, &before_def),
                        self.flat_pattern_with(body, &after_def),
                    );
                    let (Ok(before), Ok(after)) = (&*before, &*after) else {
                        continue;
                    };
                    let Some((moved, eye, x)) = blank_moved(
                        Blank::of(before),
                        Blank::of(after),
                        now.stationary,
                        &shown.transform,
                    ) else {
                        continue;
                    };
                    let letters = letters_of(&changed);
                    // Its details on other sheets too (mitcad#6961).
                    for k in 0..changed.sheets.len() {
                        if k == si || !changed.sheets[k].dependents(id).is_empty() {
                            follow_blank(&mut changed.sheets[k], id, moved, letters, eye, x)?;
                        }
                    }
                    changed.link_sheets();
                }
            }
            if changed != base {
                match given {
                    Some(i) => out[i].1 = changed,
                    None => out.push((drawing.uid, changed)),
                }
            }
        }
        Ok(out)
    }
}

// Another fixed panel: the blank's move and what follows it (mitcad#4827).
#[cfg(test)]
#[path = "flat_flip_move_4827_tests.rs"]
mod move_tests;

// The frame seen from the Seen From side, a Flat Pattern saved before it
// given that frame by an edit, and no views projected or cut from a Flat
// Pattern view (mitcad#4967).
#[cfg(test)]
#[path = "flat_flip_views_4967_tests.rs"]
mod frame_tests;
