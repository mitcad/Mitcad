// SPDX-License-Identifier: MIT
//! What `simulation_field` gives to draw over a study's results
//! (mitcad#6728): the elements' edges (`mesh_edges`), a grid of evenly
//! spaced lines (`grid`) and the study's supports and loads where the
//! deformed shape has them (`glyphs`). The lines are pairs of the field's
//! vertices, their own ones put after the others, so that they follow the
//! shape wherever the view moves its vertices. See
//! `reference/simulation.md`, "Simulation studies: what is drawn over the
//! results".

use serde_json::{Value, json};

use super::ApiError;
use super::simulation::glyph_json;
use mitcad_fea::cut::CutPlane;
use mitcad_fea::surface::SurfaceField;
use mitcad_fea::surface_lines::{Carrier, SurfaceLine, element_edges, grid_lines, put_lines};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::glyphs::{Glyph, GlyphKind};

/// What a query asks to have drawn over the results.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Wanted<'a> {
    pub study: &'a str,
    pub mesh_edges: bool,
    /// The grid's size, mm.
    pub grid: Option<f64>,
    pub glyphs: bool,
}

/// The surface the results are drawn on.
#[derive(Debug, Clone, Copy)]
pub(super) struct Surface<'a> {
    /// At rest and as drawn, before a section is cut: the same vertices.
    pub rest: &'a SurfaceField,
    pub drawn: &'a SurfaceField,
    /// How many of its first triangles are the solid elements' faces.
    pub solid_triangles: usize,
    /// The elements' edges where those triangles do not lie as the elements'
    /// faces give them: what a drop study's broken elements leave.
    pub edges: Option<&'a [SurfaceLine]>,
    /// The section it is cut by.
    pub plane: Option<CutPlane>,
    /// The load case shown.
    pub load_case: Option<&'a str>,
}

/// What is drawn over a field, for its answer.
#[derive(Debug, Clone, Default)]
pub(super) struct Overlays {
    mesh_edges: Option<Vec<[u32; 2]>>,
    grid: Option<Vec<[u32; 2]>>,
    glyphs: Option<Value>,
}

impl Wanted<'_> {
    pub(super) fn any(&self) -> bool {
        self.mesh_edges || self.grid.is_some() || self.glyphs
    }
}

/// Finds what `wanted` asks for on `surface` and puts its vertices after
/// those of `field`, the field the view gets.
pub(super) fn put<K: Kernel>(
    doc: &Document<K>,
    wanted: Wanted,
    surface: Surface,
    field: &mut SurfaceField,
) -> Result<Overlays, ApiError> {
    let plane = surface.plane.as_ref();
    let mut out = Overlays::default();
    if wanted.mesh_edges {
        let lines = match surface.edges {
            Some(left) => left.to_vec(),
            None => element_edges(surface.rest, surface.solid_triangles),
        };
        out.mesh_edges = Some(put_lines(field, surface.drawn, &lines, plane));
    }
    if let Some(size) = wanted.grid {
        if !(size.is_finite() && size > 0.0) {
            return Err(ApiError("the grid size must be above zero".to_owned()));
        }
        let lines = grid_lines(surface.rest, size).ok_or_else(|| {
            ApiError("the grid size is too small for these bodies: give a larger one".to_owned())
        })?;
        out.grid = Some(put_lines(field, surface.drawn, &lines, plane));
    }
    if wanted.glyphs {
        let carrier = Carrier::new(surface.rest, surface.drawn);
        let mut glyphs = doc.simulation_glyphs(wanted.study)?;
        let study = doc.simulation_study(wanted.study)?;
        // The loads of the load case shown.
        let case = surface
            .load_case
            .and_then(|shown| study.load_cases.iter().find(|case| case.name == shown));
        glyphs.retain(|glyph| match glyph.kind {
            GlyphKind::Support => true,
            GlyphKind::Load => case.is_none_or(|case| {
                case.loads
                    .iter()
                    .any(|(name, factor)| *name == glyph.name && *factor != 0.0)
            }),
            GlyphKind::Contact(_) | GlyphKind::Member => false,
        });
        for glyph in &mut glyphs {
            carry(glyph, |p| carrier.moved(p));
        }
        out.glyphs = Some(glyphs.iter().map(glyph_json).collect());
    }
    Ok(out)
}

/// Moves every place of `glyph`; its directions stay.
fn carry(glyph: &mut Glyph, moved: impl Fn([f64; 3]) -> [f64; 3]) {
    let places = glyph
        .triangles
        .iter_mut()
        .flatten()
        .chain(glyph.segments.iter_mut().flatten())
        .chain(&mut glyph.points)
        .chain(glyph.anchors.iter_mut().map(|a| &mut a.at))
        .chain(glyph.arrows.iter_mut().map(|a| &mut a.at));
    for place in places {
        *place = moved(*place);
    }
}

fn pairs_json(pairs: &[[u32; 2]]) -> Value {
    json!(pairs.iter().flatten().copied().collect::<Vec<u32>>())
}

impl Overlays {
    /// Writes them into the field's answer; what was not asked for is left
    /// out of it.
    pub(super) fn write(self, answer: &mut Value) {
        if let Some(edges) = self.mesh_edges {
            answer["mesh_edges"] = pairs_json(&edges);
        }
        if let Some(grid) = self.grid {
            answer["grid"] = pairs_json(&grid);
        }
        if let Some(glyphs) = self.glyphs {
            answer["glyphs"] = glyphs;
        }
    }
}

/// Joins what is drawn over the results `second` to that of `first`, whose
/// field has `vertices` vertices and stands `dx` before the other along X.
pub(super) fn join(first: &mut Value, second: &Value, vertices: usize, dx: f64) {
    for key in ["mesh_edges", "grid"] {
        let Some(more) = second[key].as_array() else {
            continue;
        };
        let mut pairs = first[key].as_array().cloned().unwrap_or_default();
        pairs.extend(
            more.iter()
                .filter_map(Value::as_u64)
                .map(|v| json!(v + vertices as u64)),
        );
        first[key] = json!(pairs);
    }
    if let Some(more) = second["glyphs"].as_array() {
        let mut glyphs = first["glyphs"].as_array().cloned().unwrap_or_default();
        glyphs.extend(more.iter().map(|glyph| shifted(glyph.clone(), dx)));
        first["glyphs"] = json!(glyphs);
    }
}

/// A glyph's answer moved by `dx` along X.
fn shifted(mut glyph: Value, dx: f64) -> Value {
    let shift = |place: &mut Value| {
        if let Some(x) = place.as_f64() {
            *place = json!(x + dx);
        }
    };
    for key in ["triangles", "segments", "points"] {
        if let Some(places) = glyph[key].as_array_mut() {
            places.iter_mut().step_by(3).for_each(shift);
        }
    }
    for key in ["anchors", "arrows"] {
        if let Some(items) = glyph[key].as_array_mut() {
            for item in items {
                shift(&mut item["at"][0]);
            }
        }
    }
    glyph
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_results_beside_keep_their_own_lines_and_symbols() {
        let mut first = json!({
            "mesh_edges": [0, 1],
            "grid": [1, 2],
            "glyphs": [{"name": "Fixed1"}],
        });
        let second = json!({
            "mesh_edges": [0, 1],
            "grid": [2, 3],
            "glyphs": [{
                "name": "Force1",
                "triangles": [],
                "segments": [1.0, 2.0, 3.0, 4.0, 5.0, 6.0],
                "points": [],
                "anchors": [],
                "arrows": [{"at": [1.0, 2.0, 3.0], "direction": [1.0, 0.0, 0.0]}],
            }],
        });
        join(&mut first, &second, 10, 100.0);
        assert_eq!(first["mesh_edges"], json!([0, 1, 10, 11]));
        assert_eq!(first["grid"], json!([1, 2, 12, 13]));
        let moved = &first["glyphs"][1];
        assert_eq!(moved["segments"], json!([101.0, 2.0, 3.0, 104.0, 5.0, 6.0]));
        assert_eq!(moved["arrows"][0]["at"], json!([101.0, 2.0, 3.0]));
        assert_eq!(moved["arrows"][0]["direction"], json!([1.0, 0.0, 0.0]));
    }

    #[test]
    fn what_was_not_asked_for_is_not_in_the_answer() {
        let mut answer = json!({"solved": true});
        Overlays::default().write(&mut answer);
        assert_eq!(answer, json!({"solved": true}));
        let mut alone = json!({});
        join(&mut alone, &json!({}), 4, 1.0);
        assert_eq!(alone, json!({}));
    }
}
