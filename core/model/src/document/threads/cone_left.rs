// SPDX-License-Identifier: MIT
//! What later features left of a cosmetic tapering thread (mitcad#7638). Its
//! cone takes the wall along the thread, so what is left of the wall does not
//! tell how much of the thread a join or an Extrude closed or cut off: the
//! cone's own face does. How far that reaches along its axis is measured on
//! the body as the thread's feature left it and on the body at the marker,
//! both from where the cone's apex is now, and the listed thread ends where
//! the cone lost an end. A cone that lost none leaves the thread as it was
//! cut, also where the cone and the thread do not end together (a hole's
//! mouth on a slanted face).
//!
//! Where the thread lost the end it starts at, its diameters there and its
//! gauge plane are those of the start that is left.

use serde_json::{Value, json};

use super::{
    CopyTrail, Span, TAPER, ThreadOf, ThreadsLocal, derived, find_face, has_face, made_on_copy,
    unsplit,
};
use crate::body_history::WallsBefore;
use crate::document::Document;
use crate::features::cut_walls::CutWalls;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Axis, ConeFace, Kernel};
use crate::topo::FaceName;
use crate::transform::Transform;
use mitcad_vec3::{add_scaled, distance, dot, norm, sub, unit};

/// How much (mm) of a cone's end has to be gone for its thread to end there:
/// more than what the places read on an edge lie apart when a later feature
/// divided it.
const LEAST_GONE: f64 = 0.01;

/// How far (mm) the apex of a cone may lie from where the moves and scales
/// since took it: a slim cone's lies far from its face.
const SAME_APEX: f64 = 0.01;

/// Where a tapering thread was cut, and what took it from there.
pub(super) struct ConeCutOn<'a> {
    pub by: FeatureUid,
    pub body: BodyUid,
    /// The cone and the wall it was cut into, as they are named there.
    pub cone: &'a FaceName,
    pub wall: &'a FaceName,
    pub moved: Transform,
}

/// Where that cone and that wall are at the marker.
pub(super) struct ConeNow<'a> {
    pub body: BodyUid,
    pub cone: &'a FaceName,
    pub wall: &'a FaceName,
}

/// The faces of the cone named `cone` on a shape: the pieces of its name that
/// lie on one cone, the one with its apex at `apex` where that is given. (The
/// name may have a flat ring among its pieces, [`super::taper_cone`].)
fn cone_faces<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    cone: &FaceName,
    apex: Option<[f64; 3]>,
) -> Option<(ConeFace, Vec<FaceName>)> {
    let is_at = |own: &ConeFace, apex: Option<[f64; 3]>| {
        apex.is_none_or(|apex| distance(own.apex, apex) <= SAME_APEX)
    };
    // (A cone's face has no other name as a cut's wall, mitcad#7450.)
    if let Some(found) = find_face(kernel, shape, CutWalls::NONE, cone)
        && let Ok(own) = kernel.face_cone(shape, &found)
        && is_at(&own, apex)
    {
        return Some((own, vec![found]));
    }
    let whole = unsplit(cone);
    let faces = kernel.faces(shape).ok()?;
    let mut on: Option<ConeFace> = None;
    let mut pieces: Vec<FaceName> = Vec::new();
    for name in faces.iter().flat_map(|info| info.names.iter()) {
        if !name.contains(TAPER) {
            continue;
        }
        let Ok(piece) = name.parse::<FaceName>() else {
            continue;
        };
        if unsplit(&piece) != whole || pieces.contains(&piece) {
            continue;
        }
        let Ok(own) = kernel.face_cone(shape, &piece) else {
            continue;
        };
        if is_at(&own, on.map(|first| first.apex).or(apex)) {
            on.get_or_insert(own);
            pieces.push(piece);
        }
    }
    Some((on?, pieces))
}

/// The one of the cones `names`, given without piece numbers, that is on a
/// shape, whole or in pieces.
fn cone_among<K: Kernel>(kernel: &K, shape: &K::Shape, names: &[FaceName]) -> Option<FaceName> {
    if let Some(found) = names.iter().find(|name| has_face(kernel, shape, name)) {
        return Some(found.clone());
    }
    let wholes: Vec<FaceName> = names.iter().map(unsplit).collect();
    let faces = kernel.faces(shape).ok()?;
    faces
        .iter()
        .flat_map(|info| info.names.iter())
        .filter(|name| name.contains(TAPER))
        .filter_map(|name| name.parse::<FaceName>().ok())
        .map(|piece| unsplit(&piece))
        .find(|piece| wholes.contains(piece))
}

impl<K: Kernel> Document<K> {
    /// Whether the thread `of` cut a cone into `face`, on the body `on`, of
    /// which `shape` has nothing any more: all of the thread is gone, whatever
    /// is left of the face past it.
    pub(super) fn cone_is_gone(
        &self,
        of: &ThreadOf<'_>,
        on: BodyUid,
        face: &FaceName,
        shape: &K::Shape,
    ) -> bool {
        let kernel = self.kernel();
        let cone = derived(of.by, TAPER, face);
        !has_face(kernel, shape, &cone)
            && self
                .body_after(of.by, on)
                .is_some_and(|made| has_face(kernel, made, &cone))
    }

    /// Whether the cone that was cut there starts its thread at the high end
    /// of `along`, the axis of its wall: an internal thread narrows from its
    /// start, an external one widens. None where the cone cannot be measured.
    pub(super) fn cone_starts_high(
        &self,
        of: &ThreadOf<'_>,
        (by, body): (FeatureUid, BodyUid),
        wall: &FaceName,
        along: [f64; 3],
    ) -> Option<bool> {
        let kernel = self.kernel();
        let made = self.body_after(by, body)?;
        let cone = cone_among(kernel, made, &made_on_copy(of.by, TAPER, wall))?;
        let (cone, _) = cone_faces(kernel, made, &cone, None)?;
        Some((dot(cone.axis, along) > 0.0) == cone.internal)
    }

    /// Ends the listed `thread`, which has its place at the marker as long as
    /// it was cut, where later features closed or cut off an end of its cone.
    /// Whether some of it is left; None where the two states of the cone cannot
    /// be compared, and the thread stays as it is.
    pub(super) fn end_at_cone(
        &self,
        thread: &mut Value,
        cut: &ConeCutOn<'_>,
        now: &ConeNow<'_>,
    ) -> Option<bool> {
        let kernel = self.kernel();
        let made = self.body_after(cut.by, cut.body)?;
        let shape = self.body_shape(now.body)?;
        let (was, was_faces) = cone_faces(kernel, made, cut.cone, None)?;
        let from_was = Axis {
            origin: was.apex,
            direction: unit(was.axis)?,
        };
        // Where its apex and its axis are now, and how much longer it is.
        let along = cut.moved.apply_vector(from_was.direction);
        let longer = norm(along);
        let from_now = Axis {
            origin: cut.moved.apply_point(was.apex),
            direction: unit(along)?,
        };
        let (_, now_faces) = cone_faces(kernel, shape, now.cone, Some(from_now.origin))?;
        let reach = |shape: &K::Shape, faces: &[FaceName], axis: &Axis| {
            kernel.faces_along(shape, faces, axis).ok().flatten()
        };
        let cones = (
            reach(made, &was_faces, &from_was)?.map(|at| at * longer),
            reach(shape, &now_faces, &from_now)?,
        );
        let span = Span::of(thread)?;
        let place = |point: [f64; 3]| dot(sub(point, from_now.origin), from_now.direction);
        let (start, end) = (place(span.start), place(span.end));
        let (low, high) = (start.min(end), start.max(end));
        // Where the wall is wider than the thread's cone, the cone takes
        // nothing of it: there the wall tells what is left.
        let reaches = [
            cones.0[0] <= low + LEAST_GONE,
            cones.0[1] >= high - LEAST_GONE,
        ];
        let with_wall = || {
            let and_wall =
                |body: BodyUid, shape: &K::Shape, faces: &[FaceName], wall: &FaceName| {
                    let mut all = faces.to_vec();
                    all.extend(find_face(kernel, shape, self.cut_walls_on(body), wall));
                    all
                };
            let was = reach(
                made,
                &and_wall(cut.body, made, &was_faces, cut.wall),
                &from_was,
            )?;
            let is = reach(
                shape,
                &and_wall(now.body, shape, &now_faces, now.wall),
                &from_now,
            )?;
            Some((was.map(|at| at * longer), is))
        };
        let walls = if reaches == [true, true] {
            None
        } else {
            with_wall()
        };
        // The place of the thread's lower or higher end now, where it lost it.
        let ends = |side: usize| {
            let (was, is) = walls.filter(|_| !reaches[side]).unwrap_or(cones);
            let gone = if side == 0 {
                is[side] - was[side]
            } else {
                was[side] - is[side]
            };
            (gone > LEAST_GONE).then_some(is[side])
        };
        let from = ends(0).map_or(low, |at| at.max(low));
        let to = ends(1).map_or(high, |at| at.min(high));
        if to - from <= LEAST_GONE {
            return Some(false);
        }
        if from <= low && to >= high {
            return Some(true);
        }
        let ended = |point: [f64; 3], at: f64| {
            add_scaled(point, from_now.direction, at.clamp(from, to) - at)
        };
        let starts_at_end = thread["taper_from_end"].as_bool() == Some(true);
        let starts = if starts_at_end { end } else { start };
        let gone = (starts.clamp(from, to) - starts).abs();
        Span {
            start: ended(span.start, start),
            end: ended(span.end, end),
            from_end: span.from_end,
        }
        .give(thread);
        start_further(thread, gone);
        Some(true)
    }

    /// The cosmetic tapering thread on `copy`, a copy on `body` of its face
    /// `original` through `copies`, less what later features took of the
    /// copy's cone `cone` (its name there; None where nothing of it is there).
    /// `measured` is the thread as what is left of the copy has it, None where
    /// nothing of the copy but the cone is there. `threads`: the thread, and
    /// the thread at the size of the copy. None where nothing is left of it.
    pub(super) fn coned_copy_json(
        &self,
        threads: (&ThreadOf<'_>, &ThreadOf<'_>),
        body: BodyUid,
        (copy, cone, original): (&FaceName, Option<&FaceName>, &FaceName),
        copies: &CopyTrail,
        measured: Option<Value>,
        before: &WallsBefore,
    ) -> Option<Value> {
        let (of, _) = threads;
        // (Where the original's cone is not at the marker any more, from the
        // body it was cut on.)
        let as_cut =
            || self.coned_copy_as_cut(threads, body, (copy, cone, original), copies, before);
        let mut listed = match measured {
            Some(mut thread) => {
                let span = self.coned_copy_span(threads, body, (copy, cone, original), before);
                match span {
                    Some(span) => span.give(&mut thread),
                    None => thread = as_cut().unwrap_or(thread),
                }
                thread
            }
            None => self
                .whole_coned_copy(threads, body, copy, cone?, original, before)
                .or_else(as_cut)?,
        };
        if !self.bodies_set_since(of.by, copies, None) {
            return Some(listed);
        }
        let Some(cut) = self.cut_into(of, (copy, original), copies) else {
            return Some(listed);
        };
        let kernel = self.kernel();
        let names = made_on_copy(of.by, TAPER, cut.face);
        let history = self.body_history(&of.steps);
        for way in history.ways(cut.by, body, cut.along, cut.face, before) {
            let made = self
                .body_after(cut.by, way.body)
                .and_then(|made| cone_among(kernel, made, &names));
            let Some(made) = made else {
                continue;
            };
            let cone = cone?;
            let Some(moved) = way.moved else {
                continue;
            };
            let from = ConeCutOn {
                by: cut.by,
                body: way.body,
                cone: &made,
                wall: cut.face,
                moved,
            };
            let now = ConeNow {
                body,
                cone,
                wall: copy,
            };
            match self.end_at_cone(&mut listed, &from, &now) {
                Some(true) => break,
                Some(false) => return None,
                None => {}
            }
        }
        Some(listed)
    }

    /// The thread of such a copy whose original's cone is on no body at the
    /// marker, so that the copy's cannot be told from it: measured on the wall
    /// it was cut into, as that was then, and taken from there by the copy's
    /// history. None while the original's cone is there.
    fn coned_copy_as_cut(
        &self,
        (of, sized): (&ThreadOf<'_>, &ThreadOf<'_>),
        body: BodyUid,
        (copy, cone, original): (&FaceName, Option<&FaceName>, &FaceName),
        copies: &CopyTrail,
        before: &WallsBefore,
    ) -> Option<Value> {
        let kernel = self.kernel();
        let own = made_on_copy(of.by, TAPER, original);
        let is_there = self
            .bodies()
            .into_iter()
            .any(|on| cone_among(kernel, on.shape, &own).is_some());
        if is_there {
            return None;
        }
        let as_cut = self.copies_as_cut((of, sized), body, (copy, original), copies, before);
        let mut thread = as_cut
            .iter()
            .find_map(|cut| self.thread_json(cut, body, copy, true))?;
        if of.reach
            && let Some(cone) = cone
        {
            thread["cone"] = json!(cone);
        }
        Some(thread)
    }
}

/// Gives a listed tapering thread that lost `gone` mm of its length where it
/// started the diameters it has where it starts now, and the place of its
/// gauge plane from there: at the start, with the diameter there, where the
/// plane went with what is gone.
fn start_further(thread: &mut Value, gone: f64) {
    let number = |thread: &Value, key: &str| thread[key].as_f64();
    let Some(taper) = number(thread, "taper").filter(|_| gone > 0.0) else {
        return;
    };
    let grown = if thread["internal"].as_bool() == Some(true) {
        -taper * gone
    } else {
        taper * gone
    };
    for key in ["start_major_diameter", "start_minor_diameter"] {
        if let Some(diameter) = number(thread, key) {
            thread[key] = json!(diameter + grown);
        }
    }
    if let Some(length) = number(thread, "gauge_length") {
        if length > gone {
            thread["gauge_length"] = json!(length - gone);
        } else {
            thread["gauge_length"] = json!(0.0);
            thread["gauge_major_diameter"] = thread["start_major_diameter"].clone();
        }
    }
    // (For the ring it shares with its mate, `ResolvedThread::start_gone`.)
    if thread.get("reach_start").is_some() {
        thread["start_gone"] = json!(gone);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An external thread's gauge plane keeps its place on the part, nearer the
    /// start that is left, until that is past it; an internal one's was at the
    /// start that is gone.
    #[test]
    fn a_shorter_thread_has_the_diameters_and_the_gauge_plane_of_its_start() {
        let near = |thread: &Value, key: &str, wanted: f64| {
            let value = thread[key].as_f64().unwrap();
            assert!((value - wanted).abs() < 1e-9, "{key} {value}: {thread:#}");
        };
        for (internal, gauge, gone, major, left, at_gauge) in [
            (false, 8.0, 3.2, 20.2, 4.8, 20.5),
            (false, 8.0, 9.6, 20.6, 0.0, 20.6),
            (true, 0.0, 3.2, 19.8, 0.0, 19.8),
        ] {
            let at_start = if internal { 20.0 } else { 20.5 };
            let mut thread = json!({
                "taper": 0.0625, "internal": internal, "gauge_length": gauge,
                "start_major_diameter": 20.0, "start_minor_diameter": 18.0,
                "gauge_major_diameter": at_start,
            });
            start_further(&mut thread, gone);
            near(&thread, "start_major_diameter", major);
            near(&thread, "start_minor_diameter", major - 2.0);
            near(&thread, "gauge_length", left);
            near(&thread, "gauge_major_diameter", at_gauge);
        }
    }
}
