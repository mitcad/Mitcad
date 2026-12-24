// SPDX-License-Identifier: MIT
//! A new view's preview while it is placed (mitcad#5931;
//! `reference/drawing-views.md` "Previews of views being placed"): the
//! `drawing_view_preview` query works out the view an `add_drawing_view`
//! command would add, as the command does it (its subject, orientation,
//! scale, a base view's fit, its place on the grid and in line with its
//! parent), and answers its place, scale and box with its visible lines
//! simplified to the screen's pixel, relative to its place. Nothing is
//! kept; the projection is the one the command makes (the projection
//! cache's), so that the command after it projects nothing again.
//!
//! The application asks once for each set of the tool's options and picks
//! and moves the answer with the pointer itself (`offset`, `motion`,
//! `along`, `grid`), so that a move asks the model nothing.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawings::{AddViewCommand, AddedMotion, preview_added_view, with_projections};
use mitcad_model::Document;
use mitcad_model::drawing::{ViewCurve, ViewSpline};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::compose::PlacedView;
use mitcad_model_drawing::def::ViewKind;

/// How finely the lines follow their curves when no `pixel` is given:
/// sheet millimetres.
const DEFAULT_PIXEL: f64 = 0.2;

/// How many points the lines keep at most when no `limit` is given: past
/// it the shortest lines are left out (`thinned`).
const DEFAULT_LIMIT: usize = 20_000;

/// The `drawing_view_preview` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ViewPreviewQuery {
    /// The `add_drawing_view` command the view would be added by, with its
    /// `at`.
    command: Value,
    /// The screen's pixel in sheet millimetres: the lines' points lie that
    /// far from their curves at most, and closer points are merged.
    #[serde(default)]
    pixel: Option<f64>,
    /// How many points the lines keep at most.
    #[serde(default)]
    limit: Option<usize>,
    /// Only from the projection cache: `{"uncached": true}` when the view
    /// would need the kernel (the application then asks again in a job).
    #[serde(default)]
    cached: bool,
}

/// The answer to `drawing_view_preview`.
pub(super) fn view_preview_json<K: Kernel>(
    doc: &Document<K>,
    query: &ViewPreviewQuery,
) -> Result<Value, ApiError> {
    let mut fields = query.command.as_object().cloned().ok_or_else(|| {
        ApiError("`command` is an add_drawing_view command, an object".to_owned())
    })?;
    let cmd = fields
        .remove("cmd")
        .and_then(|v| v.as_str().map(str::to_owned))
        .unwrap_or_default();
    if cmd != "add_drawing_view" {
        return Err(ApiError(format!(
            "drawing_view_preview previews an add_drawing_view, not {cmd:?}"
        )));
    }
    let pixel = query.pixel.unwrap_or(DEFAULT_PIXEL);
    if !(pixel.is_finite() && pixel > 0.0) {
        return Err(ApiError(
            "a preview's pixel is a length of paper above zero".to_owned(),
        ));
    }
    let limit = query.limit.unwrap_or(DEFAULT_LIMIT);
    let c: AddViewCommand = super::parse(Value::Object(fields), "command")?;
    let Some((added, placed, notes)) = preview_added_view(doc, &c, query.cached)? else {
        return Ok(json!({"uncached": true}));
    };
    let si = c.sheet_index();
    let sheet = &added.drawing.sheets[si];
    let view = sheet
        .view(added.id)
        .ok_or_else(|| ApiError(format!("view {} would show nothing", added.id)))?;
    let place = view.place;
    let (lines, points, thinned) = preview_lines(&placed, place, pixel, limit);
    let b = placed.sheet_box();
    let mut answer = json!({
        "drawing": added.drawing.uid,
        "sheet": si,
        "view": added.id,
        "type": kind_name(&view.kind),
        "place": rounded(place),
        "scale": placed.map.scale,
        "box": [rounded(b.min), rounded(b.max)],
        "lines": lines,
        "points": points,
        "thinned": thinned,
    });
    // The place before the grid and the line less the place asked for: the
    // application adds it to the pointer.
    if let Some(at) = c.asked_at() {
        answer["offset"] = json!(rounded([
            added.raw_place[0] - at[0],
            added.raw_place[1] - at[1]
        ]));
    }
    match added.motion {
        AddedMotion::Free => answer["motion"] = json!("free"),
        AddedMotion::Along(d) => {
            answer["motion"] = json!("along");
            answer["along"] = json!(d);
        }
        AddedMotion::Fixed => answer["motion"] = json!("fixed"),
    }
    if let Some(step) = added.grid {
        answer["grid"] = json!(step);
    }
    if let ViewKind::Projected { side, .. } = &view.kind {
        answer["side"] = json!(side);
    }
    Ok(with_projections(answer, &notes))
}

fn kind_name(kind: &ViewKind) -> &'static str {
    match kind {
        ViewKind::Base { .. } => "base",
        ViewKind::Projected { .. } => "projected",
        ViewKind::Section { .. } => "section",
        ViewKind::Detail { .. } => "detail",
        ViewKind::Auxiliary { .. } => "auxiliary",
    }
}

/// A sheet point to a tenth of a micrometre: enough for the screen, short
/// in the answer.
fn rounded(p: P2) -> [f64; 2] {
    [(p[0] * 1e4).round() / 1e4, (p[1] * 1e4).round() / 1e4]
}

/// The view's visible lines and its cut faces' loops on the sheet,
/// relative to `place`, each a polyline within `pixel` of its curve with
/// points closer than `pixel` merged; a line that stays inside one pixel
/// is left out. Past `limit` points the shortest lines are left out. Gives
/// the lines, their points and whether any were left out for the limit.
fn preview_lines(
    placed: &PlacedView,
    place: P2,
    pixel: f64,
    limit: usize,
) -> (Vec<Vec<[f64; 2]>>, usize, bool) {
    let scale = placed.map.scale.abs().max(1e-12);
    // The deviation allowed in view millimetres.
    let deviation = pixel / scale;
    let to_sheet = |p: P2| {
        let s = placed.map.at(p);
        [s[0] - place[0], s[1] - place[1]]
    };
    let mut lines: Vec<(f64, Vec<[f64; 2]>)> = Vec::new();
    let mut keep = |points: Vec<P2>| {
        let sheet: Vec<P2> = points.into_iter().map(to_sheet).collect();
        if let Some(line) = simplified(&sheet, pixel) {
            let length = line
                .windows(2)
                .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
                .sum();
            lines.push((length, line.into_iter().map(rounded).collect()));
        }
    };
    for edge in placed.projection.edges.iter().filter(|e| e.visible) {
        keep(curve_points(&edge.curve, deviation));
    }
    for face in &placed.projection.cuts {
        for ring in face {
            let mut closed = ring.clone();
            if let Some(first) = ring.first() {
                closed.push(*first);
            }
            keep(closed);
        }
    }
    let total: usize = lines.iter().map(|(_, l)| l.len()).sum();
    let mut thinned = false;
    if total > limit {
        thinned = true;
        lines.sort_by(|a, b| b.0.total_cmp(&a.0));
        let mut kept = 0;
        lines.retain(|(_, l)| {
            if kept + l.len() > limit {
                return false;
            }
            kept += l.len();
            true
        });
    }
    let points = lines.iter().map(|(_, l)| l.len()).sum();
    (lines.into_iter().map(|(_, l)| l).collect(), points, thinned)
}

/// A curve as a polyline within `deviation` of it (view millimetres).
fn curve_points(curve: &ViewCurve, deviation: f64) -> Vec<P2> {
    match curve {
        ViewCurve::Line(a, b) => vec![*a, *b],
        ViewCurve::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let sweep = end - start;
            let step = if *radius > deviation {
                2.0 * (1.0 - deviation / radius).acos()
            } else {
                sweep.abs().max(1e-3)
            };
            let n = ((sweep.abs() / step.max(1e-3)).ceil() as usize).clamp(2, 256);
            (0..=n)
                .map(|i| {
                    let a = start + sweep * i as f64 / n as f64;
                    [center[0] + radius * a.cos(), center[1] + radius * a.sin()]
                })
                .collect()
        }
        ViewCurve::Polyline(points) | ViewCurve::Spline(ViewSpline { points, .. }) => {
            points.clone()
        }
    }
}

/// A polyline with its points closer than `pixel` to the point kept
/// before merged (its last point kept); None when it all lies inside one
/// pixel.
fn simplified(points: &[P2], pixel: f64) -> Option<Vec<P2>> {
    let (first, rest) = points.split_first()?;
    let mut out = vec![*first];
    let mut reach: f64 = 0.0;
    for (i, p) in rest.iter().enumerate() {
        let last = out[out.len() - 1];
        let d = (p[0] - last[0]).hypot(p[1] - last[1]);
        reach = reach.max((p[0] - first[0]).hypot(p[1] - first[1]));
        if d >= pixel || i + 1 == rest.len() {
            out.push(*p);
        }
    }
    (reach >= pixel && out.len() >= 2).then_some(out)
}

#[cfg(test)]
mod tests {
    use super::simplified;

    #[test]
    fn a_polyline_keeps_its_ends_and_merges_points_closer_than_a_pixel() {
        let line = simplified(&[[0.0, 0.0], [0.05, 0.0], [0.1, 0.0], [1.0, 0.0]], 0.2).unwrap();
        assert_eq!(line, vec![[0.0, 0.0], [1.0, 0.0]]);
        // A line inside one pixel is left out.
        assert!(simplified(&[[0.0, 0.0], [0.1, 0.0]], 0.2).is_none());
        assert!(simplified(&[], 0.2).is_none());
    }
}
