// SPDX-License-Identifier: MIT
//! Surface cuts, trimmed and extended surfaces, and scales about a body's
//! centre, as the `.sldprt` reader gives them (mitcad#6547,
//! `core/sldprt`'s `history::surface_ops`): a `SurfaceCutFeature` as
//! MitCad's `split_body` that keeps the pieces holding its points, a
//! `SurfaceTrimFeature` as a `trim_surface` for each trimmed surface, a
//! `SurfaceExtendFeature` as `extend_surface`, and a `ScaleFeature` with
//! `_about_centre` as a `scale` about a construction point at the body's
//! centre of mass, which follows the body.
//!
//! A body is known by its kind where the replay has one of it only, else by
//! the items that made a face of it ([`Importer::bodies_by_makers`]).

use mitcad_model::surface_modelling::{OpeningEdges, TrimSpec, TrimTool};
use mitcad_model::{BodyKind, BodyUid, ToolInput};
use serde_json::{Map, Value, json};

use crate::geom::mm;
use crate::{Candidate, Importer, InputProvenance};

/// How far the box of a piece MitCad's trim keeps may lie from the file's,
/// and differ from it in size, as a share of the file's box's diagonal: the
/// file's holds the piece loosely, and two pieces of a surface with boxes
/// that alike are not told apart by them.
const SAME_BOX: f64 = 0.02;

impl<K: crate::ImportKernel> Importer<'_, K> {
    /// The body `makers` names (the items that made a face of it, its own
    /// first; empty where the file names none), a surface body or a solid:
    /// the only one of its kind, else the one with that face.
    fn body_known(&self, makers: Option<&Value>, sheet: bool) -> Result<BodyUid, String> {
        let kernel = self.doc.kernel();
        let kind = if sheet {
            BodyKind::Sheet
        } else {
            BodyKind::Solid
        };
        let of_kind: Vec<BodyUid> = crate::body_scope::bodies(self.doc)
            .iter()
            .filter(|b| kernel.body_kind(b.shape).is_ok_and(|k| k == kind))
            .map(|b| b.uid)
            .collect();
        // (One whole message per kind, docs/translations.md.)
        let (none, not_told, not_found) = if sheet {
            (
                "there is no surface body it works on",
                "which surface body it works on is not told",
                "the surface body it works on was not found",
            )
        } else {
            (
                "there is no body it works on",
                "which body it works on is not told",
                "the body it works on was not found",
            )
        };
        if let [only] = of_kind[..] {
            return Ok(only);
        }
        if of_kind.is_empty() {
            return Err(none.to_owned());
        }
        let known = makers
            .filter(|m| m.as_array().is_some_and(|m| !m.is_empty()))
            .ok_or(not_told)?;
        match self.bodies_by_makers(&json!([known]), false)?[..] {
            [body] if of_kind.contains(&body) => Ok(body),
            _ => Err(not_found.to_owned()),
        }
    }

    /// A surface cut: the solid (`_solid`) split by the surface body
    /// (`_surface`), of whose pieces those stay that hold one of
    /// `_keep_points` (mm).
    pub(crate) fn surface_cut(&self, m: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let keep: Vec<[f64; 3]> = m
            .get("_keep_points")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .filter(|p: &Vec<_>| !p.is_empty())
            .ok_or("which side it takes away was not decoded")?;
        let solid = self.body_known(m.get("_solid"), false)?;
        let surface = self.body_known(m.get("_surface"), true)?;
        let keep: Vec<Value> = keep.iter().map(|p| json!({"point": p})).collect();
        let c = Candidate::new(json!({"type": "split_body", "bodies": [solid.to_string()],
            "tool": {"body": surface.to_string()}, "extend": false, "keep": keep}));
        Ok(vec![c.with_provenance(InputProvenance::Read)])
    }

    /// A trim: each of `_trimmed` (its `body`, and the `centre` and
    /// `diagonal` of the box of the piece that stays, mm) by the surface
    /// body `_tool`.
    pub(crate) fn surface_trim(&self, m: &Map<String, Value>) -> Result<Vec<Candidate>, String> {
        let not_decoded = "the surfaces it trims were not decoded";
        let tool = self.body_known(m.get("_tool"), true)?;
        let mut defs = Vec::new();
        for t in m
            .get("_trimmed")
            .and_then(Value::as_array)
            .filter(|t| !t.is_empty())
            .ok_or(not_decoded)?
        {
            let centre: [f64; 3] = t
                .get("centre")
                .and_then(|c| serde_json::from_value(c.clone()).ok())
                .ok_or(not_decoded)?;
            let diagonal = t
                .get("diagonal")
                .and_then(Value::as_f64)
                .filter(|d| *d > 0.0)
                .ok_or(not_decoded)?;
            let body = self.body_known(t.get("body"), true)?;
            if body == tool {
                return Err("the surface it trims with was not told from the trimmed one".into());
            }
            self.check_piece(body, tool, centre, diagonal)?;
            defs.push(json!({"type": "trim_surface", "body": body.to_string(),
                "tool": {"body": tool.to_string()}, "extend": false, "keep": [centre]}));
        }
        let mut c = Candidate::new(Value::Null);
        c.defs = defs;
        Ok(vec![c.with_provenance(InputProvenance::Read)])
    }

    /// Whether the piece of `body` nearest `centre` once `tool` cuts it is the
    /// file's: its box has that centre and that diagonal ([`SAME_BOX`]). A
    /// piece that bends around the centre of its box can lie farther from it
    /// than another does.
    fn check_piece(
        &self,
        body: BodyUid,
        tool: BodyUid,
        centre: [f64; 3],
        diagonal: f64,
    ) -> Result<(), String> {
        let shape =
            |uid| crate::body_scope::shape(self.doc, uid).ok_or("a surface it trims was not found");
        let kernel = self.doc.kernel();
        let piece = kernel
            .trim_surface(&TrimSpec {
                body: shape(body)?,
                tool: TrimTool::Tool(ToolInput::Body {
                    shape: shape(tool)?,
                }),
                extend: false,
                keep: &[centre],
                keep_all: false,
            })
            .map_err(|e| e.to_string())?;
        let found = kernel
            .bounding_box(&piece)
            .ok()
            .flatten()
            .ok_or("the piece it keeps was not measured")?;
        let mut away = 0.0;
        let mut size = 0.0;
        for (i, c) in centre.iter().enumerate() {
            away += ((found.min[i] + found.max[i]) / 2.0 - c).powi(2);
            size += (found.max[i] - found.min[i]).powi(2);
        }
        let near = SAME_BOX * diagonal;
        if away.sqrt() <= near && (size.sqrt() - diagonal).abs() <= near {
            Ok(())
        } else {
            Err("the piece of a surface it keeps was not found".to_owned())
        }
    }

    /// An extension of the surface body `_body` past all of its free edges,
    /// `edges` of them, by `distance`: MitCad's Extend keeps the surface's
    /// own shape past its edges. Of a body with another number of free edges
    /// the file extends some only, which are not told apart.
    pub(crate) fn surface_extension(
        &self,
        m: &Map<String, Value>,
    ) -> Result<Vec<Candidate>, String> {
        let body = self.body_known(m.get("_body"), true)?;
        let edges = m
            .get("edges")
            .and_then(Value::as_u64)
            .ok_or("the edges it extends were not decoded")?;
        let distance = m
            .get("distance")
            .and_then(|d| d.get("value"))
            .and_then(Value::as_f64)
            .filter(|d| *d > 0.0)
            .ok_or("its distance was not decoded")?;
        let shape = crate::body_scope::shape(self.doc, body)
            .ok_or("the surface body it works on was not found")?;
        let kernel = self.doc.kernel();
        let openings = kernel.open_boundaries(shape).map_err(|e| e.to_string())?;
        let mut free = 0;
        for index in 0..openings.len() {
            let opening = OpeningEdges {
                index,
                faces: &[],
                at: &[],
            };
            free += kernel
                .opening_curves(shape, &opening)
                .map_err(|e| e.to_string())?
                .len();
        }
        if u64::try_from(free).ok() != Some(edges) {
            return Err("it extends some of its surface's edges: which is not read yet".to_owned());
        }
        let c = Candidate::new(
            json!({"type": "extend_surface", "body": body.to_string(), "openings": [{}],
            "distance": mm(distance), "mode": "natural"}),
        );
        Ok(vec![
            c.with_note("extended past its edges along the surface's own shape: whether the file does so was not read")
                .with_provenance(InputProvenance::Inferred),
        ])
    }

    /// The body a scale about its centre is of (`_body`, or the replay's one
    /// solid), and the construction point there (the candidate's first
    /// feature, `"$0"`).
    pub(crate) fn body_and_centre(
        &self,
        makers: Option<&Value>,
        sheet: bool,
    ) -> Result<(BodyUid, Value), String> {
        if sheet {
            return Err("it scales a surface body, whose center is not known".to_owned());
        }
        let body = self.body_known(makers, false)?;
        let point = json!({"type": "construction_point", "definition":
            {"type": "body_center", "body": {"body": body.to_string()}}});
        Ok((body, point))
    }
}
