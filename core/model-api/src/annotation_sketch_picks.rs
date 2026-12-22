// SPDX-License-Identifier: MIT
//! Notes on a sketch's curve or point (mitcad#5780): a note's pick that
//! names a planar or 3D sketch and one of its curves or points
//! (`MeasurePick::sketch` with `curve` or `point`), construction geometry
//! too. Its arrow points at the point, or at the place `along` the curve
//! (a share of the curve's parameter from its start), worked out from the
//! sketch as its last evaluation solved it, every time it is asked for:
//! the arrow stays on the curve as the sketch's dimensions and parameters
//! change it. A click on the curve (`at`, in the sketch's component's
//! coordinates) becomes that share when the note is added or picked
//! again. The same resolution serves the preview, the add, the edit, the
//! `annotations` query and its cache key (`analysis.rs`, `pick_key`,
//! `measure_picks_now`).

use std::f64::consts::TAU;

use super::ApiError;
use super::analysis::MeasuredPicks;
use super::measure_axes::Element;
use super::prelude::*;
use mitcad_model::datum::Vec3;
use mitcad_model::developed::parametrised;
use mitcad_model::features::FeatureDef;
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::Kernel;
use mitcad_model::notice;
use mitcad_model::transform::Transform;
use mitcad_model::{Curve3, Document, MeasurePick};

/// How many places along a curve are tried before the nearest is
/// refined, and how many curve points make a sketch pick's extent.
const SAMPLES: usize = 256;
const EXTENT_SAMPLES: usize = 16;

/// The share along a curve kept in a file: in this many steps (a
/// micrometre on a metre-long curve).
const ALONG_STEPS: f64 = 1e6;

/// Why a sketch's geometry is refused as anything but a note's one pick.
pub(super) const NOTE_ONLY: &str = "only a note points at a sketch's curve or point";

/// A sketch pick's curve or point in its sketch's component's coordinates,
/// as the sketch last solved it, and the transform that places it in the
/// design (its `occurrence`, else the component's only placement). Why
/// not: the sketch is gone or is no sketch, the curve or point was deleted,
/// or the sketch is not solved (rolled back with the timeline marker).
pub(super) fn sketch_pick_curve<K: Kernel>(
    doc: &Document<K>,
    pick: &MeasurePick,
) -> Result<(Curve3, Transform), ApiError> {
    let Some((sketch, entity)) = pick.sketch_entity() else {
        return Err(ApiError(
            "a sketch pick is a sketch with one curve (c<n>) or point (p<n>)".to_owned(),
        ));
    };
    let what = if entity.is_point() { "point" } else { "curve" };
    let deleted = || {
        ApiError(notice::said(
            format!("the sketch's {what} the note points at was deleted"),
            format!("{entity} of {sketch} was deleted"),
        ))
    };
    if pick.gone {
        return Err(deleted());
    }
    let entry = doc.feature(sketch).ok_or_else(|| {
        ApiError(notice::said(
            "the sketch the note points at is gone".to_owned(),
            format!("the sketch {sketch} is gone"),
        ))
    })?;
    let has = match &entry.def {
        FeatureDef::Sketch(def) => def
            .entities
            .iter()
            .any(|e| e.id == entity.uid() && e.is_point() == entity.is_point()),
        FeatureDef::SpatialSketch(def) => {
            if entity.is_point() {
                def.point(entity.uid()).is_some()
            } else {
                def.curve(entity.uid()).is_some()
            }
        }
        _ => {
            return Err(ApiError(notice::said(
                format!("{} is no sketch", entry.name),
                format!("{} ({sketch}) is no sketch", entry.name),
            )));
        }
    };
    let curve = match &entry.def {
        FeatureDef::SpatialSketch(_) => doc
            .spatial_sketch(sketch)
            .and_then(|output| output.entity_curve(entity)),
        _ => doc.sketch_entity_curve(sketch, entity),
    };
    let curve = match curve {
        Some(curve) => curve,
        // Pattern copies and other entities its evaluation makes are not
        // in the stored definition: only a solved sketch tells.
        None if !has
            && (doc.sketch_output(sketch).is_some() || doc.spatial_sketch(sketch).is_some()) =>
        {
            return Err(ApiError(notice::said(
                format!("the sketch has no such {what} for the note to point at"),
                format!("{} ({sketch}) has no {entity}", entry.name),
            )));
        }
        None => {
            return Err(ApiError(notice::said(
                format!("{} is not solved here", entry.name),
                format!("{} ({sketch}) has no solved {entity}", entry.name),
            )));
        }
    };
    let transform =
        doc.component_transform(Some(entry.component), pick.occurrence.as_ref(), &entry.name)?;
    Ok((curve, transform))
}

/// The cache key's part of a sketch pick (mitcad#716): the curve as
/// solved and where it is placed, so that the note is laid out again
/// whenever either changes.
pub(super) fn sketch_pick_key<K: Kernel>(
    doc: &Document<K>,
    fp: &mut Fingerprint,
    pick: &MeasurePick,
) -> Result<(), ApiError> {
    let (curve, transform) = sketch_pick_curve(doc, pick)?;
    fp.str(&format!("{curve:?}"));
    for row in &transform.linear {
        for v in row {
            fp.f64(*v);
        }
    }
    for v in &transform.translation {
        fp.f64(*v);
    }
    Ok(())
}

/// What a note's sketch pick gives the layout: its arrow's point (the
/// point, or the place along the curve) as a point element, and the
/// curve's points as the extent a note's text keeps clear of; no faces.
pub(super) fn sketch_measured<K: Kernel>(
    doc: &Document<K>,
    pick: &MeasurePick,
) -> Result<MeasuredPicks, ApiError> {
    let (curve, transform) = sketch_pick_curve(doc, pick)?;
    let local = point_along(&curve, pick.along.unwrap_or(0.5))
        .ok_or_else(|| ApiError("the sketch's curve has no point to point at".to_owned()))?;
    let anchor = transform.apply_point(local);
    let mut extent: Vec<Vec3> = (0..=EXTENT_SAMPLES)
        .filter_map(|i| point_along(&curve, i as f64 / EXTENT_SAMPLES as f64))
        .map(|p| transform.apply_point(p))
        .collect();
    extent.push(anchor);
    Ok(MeasuredPicks {
        single: None,
        between: None,
        elements: [Some(Element::Point(anchor)), None],
        extent,
        faces: Vec::new(),
        outlines: [Vec::new(), Vec::new()],
    })
}

/// The pick as a note keeps it, with `at` (a click on the curve, in the
/// sketch's component's coordinates) turned into its place along the
/// curve: the share of the curve's parameter nearest the click, rounded
/// to [`ALONG_STEPS`]. A point keeps no place; without `at` the pick's own
/// place stays.
pub(super) fn placed_sketch_pick<K: Kernel>(
    doc: &Document<K>,
    pick: &MeasurePick,
    at: Option<Vec3>,
) -> Result<MeasurePick, ApiError> {
    let mut placed = pick.clone();
    // A point has no place along it: the click is not needed, and a place
    // given with it is left for the pick's check to refuse.
    if pick.point.is_some() {
        return Ok(placed);
    }
    let Some(at) = at else {
        return Ok(placed);
    };
    if at.iter().any(|c| !c.is_finite()) {
        return Err(ApiError("a point is three numbers".to_owned()));
    }
    let (curve, _) = sketch_pick_curve(doc, pick)?;
    if let Some(along) = along_of(&curve, at) {
        placed.along = Some((along * ALONG_STEPS).round() / ALONG_STEPS);
    }
    Ok(placed)
}

/// A curve's point at a parameter, and the parameter's range: a closed
/// circle or ellipse once round from its start.
#[allow(clippy::type_complexity)]
fn span(curve: &Curve3) -> Option<(Box<dyn Fn(f64) -> Vec3 + '_>, f64, f64)> {
    let (at, from, to) = parametrised(curve)?;
    if let Curve3::Conic {
        closed: true,
        start,
        ..
    } = curve
    {
        return Some((at, *start, *start + TAU));
    }
    Some((at, from, to))
}

/// The point a share `along` of the curve's parameter from its start (0 to
/// 1); a point's own place.
pub(super) fn point_along(curve: &Curve3, along: f64) -> Option<Vec3> {
    if let Curve3::Point(p) = curve {
        return Some(*p);
    }
    let (at, from, to) = span(curve)?;
    Some(at(from + (to - from) * along.clamp(0.0, 1.0)))
}

/// The share of the curve's parameter whose point is nearest `p`: the
/// nearest of [`SAMPLES`] places, refined between its neighbours.
pub(super) fn along_of(curve: &Curve3, p: Vec3) -> Option<f64> {
    let (at, from, to) = span(curve)?;
    let range = to - from;
    if !range.is_finite() || range == 0.0 {
        return Some(0.0);
    }
    let far = |share: f64| {
        let q = at(from + range * share);
        (0..3).map(|i| (q[i] - p[i]).powi(2)).sum::<f64>()
    };
    let step = 1.0 / SAMPLES as f64;
    let nearest = (0..=SAMPLES)
        .map(|i| i as f64 * step)
        .min_by(|a, b| far(*a).total_cmp(&far(*b)))?;
    let (mut low, mut high) = ((nearest - step).max(0.0), (nearest + step).min(1.0));
    for _ in 0..80 {
        let a = low + (high - low) / 3.0;
        let b = high - (high - low) / 3.0;
        if far(a) <= far(b) {
            high = b;
        } else {
            low = a;
        }
    }
    // The sample stays unless the refined place is truly nearer: a click
    // past an end keeps that end exactly, not a share a hair inside it.
    let refined = (low + high) / 2.0;
    Some(if far(refined) < far(nearest) {
        refined
    } else {
        nearest
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_becomes_its_share_along_a_line_and_back() {
        let line = Curve3::Line {
            start: [0.0, 0.0, 0.0],
            end: [10.0, 0.0, 0.0],
        };
        let along = along_of(&line, [2.5, 3.0, 0.0]).unwrap();
        // The search finds it within a few billionths; a note keeps it
        // rounded to millionths.
        assert!((along - 0.25).abs() < 1e-7, "{along}");
        assert_eq!((along * ALONG_STEPS).round() / ALONG_STEPS, 0.25);
        let p = point_along(&line, along).unwrap();
        assert!((p[0] - 2.5).abs() < 1e-6 && p[1].abs() < 1e-12);
        // Past an end: the end.
        assert_eq!(along_of(&line, [-4.0, 1.0, 0.0]), Some(0.0));
        assert_eq!(along_of(&line, [14.0, -1.0, 0.0]), Some(1.0));
    }

    #[test]
    fn a_click_off_an_arcs_centre_stays_where_it_was_on_the_arc() {
        // A quarter arc of radius 5 from +X to +Y.
        let arc = Curve3::Conic {
            center: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
            closed: false,
        };
        let angle: f64 = 0.3;
        let along = along_of(&arc, [7.0 * angle.cos(), 7.0 * angle.sin(), 0.0]).unwrap();
        let p = point_along(&arc, along).unwrap();
        assert!((p[0] - 5.0 * angle.cos()).abs() < 1e-6, "{p:?}");
        assert!((p[1] - 5.0 * angle.sin()).abs() < 1e-6, "{p:?}");
        // A closed circle goes once round from its start.
        let circle = Curve3::Conic {
            center: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: TAU,
            closed: true,
        };
        let along = along_of(&circle, [0.0, -5.0, 0.0]).unwrap();
        assert!((along - 0.75).abs() < 1e-6, "{along}");
    }
}
