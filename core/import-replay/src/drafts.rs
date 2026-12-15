// SPDX-License-Identifier: MIT
//! Drafts (mitcad#1363): a `DraftFeature` as MitCad's `draft`, one per
//! body of its drafted faces, about the neutral plane the decoder read.
//!
//! The pull direction: the file pulls a face draft along the neutral
//! face's outward normal and a plane draft along the plane's normal, a
//! positive angle removing material on the pull side as MitCad's does (the
//! controlled model, a side face drafted 5 degrees about the bottom face,
//! grows by the wedge: the material is on the other side). MitCad pulls
//! from a face into its material and along a plane's normal, so a face
//! draft is `flip` and a plane draft is not (the `.ipt` decoder reads the
//! pull direction and gives the flip for it, `_ipt_flip`, mitcad#2789);
//! the other way is tried after it where the history checks the item.
//! A draft whose faces turn each about its own fixed edge (the `.ipt`
//! decoder's `_ipt_fixed_edges`, one edge reference per drafted face,
//! mitcad#2834) is MitCad's draft with `fixed_edges`, the plane giving the
//! pull direction.
//! What the file does not settle comes as guesses only the history can confirm: a second angle (whether the
//! draft is two-sided or symmetric is not decoded).
//!
//! A parting-line draft (its pull plane and parting tool, mitcad#4618) is
//! MitCad's draft from a parting line: the parting line the edges where
//! the drafted faces meet the faces of the parting tool, the pull
//! direction the pull plane's (pulled as a neutral plane or face is),
//! written as the draft's `pull` as the Draft command writes it
//! (mitcad#4819), any number of tool faces. A tool that meets the drafted
//! faces along no edge of the body (another body's faces) is not
//! translated. A two-sided one (a second angle that is not zero, the
//! decoder's opposite side's angle, mitcad#4819) is MitCad's two-sided
//! draft from a parting line: its `angle2` drafts the faces on the other
//! side of the line; one-sided, without the second angle, is tried after
//! it.

use mitcad_dump::{DraftDetail, Reference};
use mitcad_model::{BodyUid, EdgeName, FaceName};
use serde_json::{Value, json};

use crate::{Candidate, Importer, InputProvenance};

/// What the replay draws from a draft's neutral plane.
struct Neutral {
    /// The plane as a MitCad reference: a face of a body or a plane.
    plane: Value,
    /// A face (the pull direction from MitCad's side is `flip`).
    face: bool,
}

impl<K: crate::ImportKernel> Importer<'_, K> {
    pub(crate) fn draft(&self, d: &DraftDetail) -> Result<Vec<Candidate>, String> {
        let faces = d.input_faces.as_deref().unwrap_or_default();
        if faces.is_empty() {
            return Err("a draft: its drafted faces were not decoded".to_owned());
        }
        let angle_ref = d.draft_definition.as_ref().and_then(|x| x.angle.clone());
        let angle_value = angle_ref
            .as_ref()
            .and_then(Reference::parameter)
            .and_then(|p| p.value)
            .ok_or("a draft: its angle was not decoded")?;
        if angle_value == 0.0 {
            return Err(
                "a draft of angle zero leaves its faces as they are: MitCad's draft needs an angle"
                    .to_owned(),
            );
        }
        let angle = self
            .value(&angle_ref)
            .ok_or("a draft: its angle was not decoded")?;
        let angle_two = d
            .angle_two
            .as_ref()
            .filter(|r| {
                r.parameter()
                    .and_then(|p| p.value)
                    .is_some_and(|v| v != 0.0)
            })
            .and_then(|r| self.value(&Some(r.clone())));
        // From a parting line (mitcad#4618).
        if d.plane.is_none() && d.parting_tool.is_some() {
            return self.parting_draft(d, faces, angle, angle_two);
        }
        // Each face's own fixed edge, in the faces' order (the `.ipt`
        // decoder's, mitcad#2834): the faces turn about them, not the plane.
        let fixed = match d.other.get("_ipt_fixed_edges") {
            Some(v) => Some(
                serde_json::from_value::<Vec<Reference>>(v.clone())
                    .ok()
                    .filter(|edges| edges.len() == faces.len())
                    .ok_or("a draft: its fixed edges were not decoded")?,
            ),
            None => None,
        };
        let mut by_body: Vec<(BodyUid, Vec<String>)> = Vec::new();
        // With fixed edges, each body's edges in the order of its faces.
        let mut edges_by_body: Vec<Vec<String>> = Vec::new();
        for (i, r) in faces.iter().enumerate() {
            let Reference::Face(fp) = r else {
                return Err("a draft: a drafted face is not a face".to_owned());
            };
            let (b, f) = self
                .face_input(fp)
                .ok_or("a draft: a drafted face was not found")?;
            let Some(fixed) = &fixed else {
                crate::sweeps::group_face(&mut by_body, b, f.to_string());
                continue;
            };
            let Reference::Edge(efp) = &fixed[i] else {
                return Err("a draft: a fixed edge is not an edge".to_owned());
            };
            let (eb, edges) = self
                .edge_input(efp)
                .ok_or("a draft: a fixed edge was not found")?;
            let edge = edges.first().ok_or("a draft: a fixed edge was not found")?;
            if eb != b {
                return Err("a draft: a fixed edge lies on another body than its face".to_owned());
            }
            let k = match by_body.iter().position(|(body, _)| *body == b) {
                Some(k) => k,
                None => {
                    by_body.push((b, Vec::new()));
                    edges_by_body.push(Vec::new());
                    by_body.len() - 1
                }
            };
            let f = f.to_string();
            if !by_body[k].1.contains(&f) {
                by_body[k].1.push(f);
                edges_by_body[k].push(edge.to_string());
            }
        }
        let neutral = self.draft_neutral(d)?;
        let chain = d.is_tangent_chain.unwrap_or(true);
        let defs = |flip: bool, chain: bool, two: Option<&Value>, symmetric: bool| {
            by_body
                .iter()
                .enumerate()
                .map(|(k, (b, f))| {
                    let mut v = json!({"type": "draft", "body": b.to_string(), "faces": f,
                        "plane": neutral.plane, "angle": angle, "flip": flip,
                        "tangent_chain": chain});
                    if let Some(edges) = edges_by_body.get(k) {
                        v["fixed_edges"] = json!(edges);
                    }
                    if let Some(a) = two {
                        v["angle2"] = a.clone();
                    }
                    if symmetric {
                        v["symmetric"] = json!(true);
                    }
                    v
                })
                .collect::<Vec<Value>>()
        };
        let candidate = |defs: Vec<Value>, guess: bool, note: Option<&str>| {
            let mut c = Candidate::new(Value::Null);
            c.defs = defs;
            c.guess = guess;
            c.note = note.map(str::to_owned);
            c.input_provenance = InputProvenance::Inferred;
            c
        };
        // The `.ipt` decoder reads the pull direction and gives MitCad's flip
        // for it (mitcad#2789); the `.f3d` file pulls along the neutral
        // face's outward normal.
        let flip = d
            .other
            .get("_ipt_flip")
            .and_then(Value::as_bool)
            .unwrap_or(neutral.face);
        // A second angle whose sides option is not decoded: guesses only.
        let unsettled = angle_two.is_some();
        let mut out = Vec::new();
        let mut first = candidate(
            defs(flip, chain, angle_two.as_ref(), false),
            unsettled,
            angle_two
                .as_ref()
                .map(|_| "two-sided: its second angle on the other side of the plane"),
        );
        if !unsettled && d.is_tangent_chain.is_some() {
            // The faces, the plane, the angle and the tangent chain are
            // decoded fields; the pull direction follows from the plane
            // (the controlled model).
            first.input_provenance = InputProvenance::Read;
        }
        out.push(first);
        if angle_two.is_some() {
            out.push(candidate(
                defs(flip, chain, None, true),
                true,
                Some("symmetric about the plane"),
            ));
            out.push(candidate(
                defs(flip, chain, None, false),
                true,
                Some("one-sided: its second angle not used"),
            ));
        }
        out.push(candidate(
            defs(!flip, chain, angle_two.as_ref(), false),
            true,
            Some("pulled the other way"),
        ));
        if !chain {
            out.push(candidate(
                defs(flip, true, angle_two.as_ref(), false),
                true,
                Some("with the faces tangent to the drafted ones"),
            ));
        }
        Ok(out)
    }

    /// The plane a draft's faces turn about: its neutral face or plane.
    fn draft_neutral(&self, d: &DraftDetail) -> Result<Neutral, String> {
        if let Some(p) = &d.plane {
            let plane = self
                .plane_ref(p)
                .ok_or("a draft: its neutral plane was not found")?;
            return Ok(Neutral {
                plane,
                face: matches!(p, Reference::Face(_)),
            });
        }
        if let Some(faces) = &d.neutral_faces {
            return Err(format!(
                "a draft about {} neutral faces: MitCad's draft turns faces about one plane",
                faces.len()
            ));
        }
        Err("a draft: its neutral plane was not decoded".to_owned())
    }

    /// A parting-line draft (mitcad#4618) as MitCad's draft from a parting
    /// line, one per body of its drafted faces: the parting line the edges
    /// between the drafted faces and the parting tool's faces on the same
    /// body, as the replay's bodies have them before the draft; the pull
    /// direction the pull plane's, pulled as a neutral plane or face is,
    /// as the draft's `pull` (mitcad#4819). Two-sided (`angle_two`,
    /// mitcad#4819), the faces on the other side drafted by that angle;
    /// one-sided is tried after it. The other pull direction is tried
    /// after those.
    fn parting_draft(
        &self,
        d: &DraftDetail,
        faces: &[Reference],
        angle: Value,
        angle_two: Option<Value>,
    ) -> Result<Vec<Candidate>, String> {
        let pull = d
            .pull_plane
            .as_ref()
            .ok_or("a parting-line draft: its pull direction was not decoded")?;
        let plane = self
            .plane_ref(pull)
            .ok_or("a parting-line draft: its pull direction was not found")?;
        let mut tool_faces: Vec<(BodyUid, FaceName)> = Vec::new();
        for r in d.parting_tool.as_deref().unwrap_or_default() {
            let Reference::Face(fp) = r else {
                return Err("a parting-line draft: its parting tool is not faces".to_owned());
            };
            tool_faces.push(
                self.face_input(fp)
                    .ok_or("a parting-line draft: a face of its parting tool was not found")?,
            );
        }
        let mut by_body: Vec<(BodyUid, Vec<FaceName>)> = Vec::new();
        for r in faces {
            let Reference::Face(fp) = r else {
                return Err("a draft: a drafted face is not a face".to_owned());
            };
            let (b, f) = self
                .face_input(fp)
                .ok_or("a draft: a drafted face was not found")?;
            match by_body.iter_mut().find(|(body, _)| *body == b) {
                Some((_, list)) if list.contains(&f) => {}
                Some((_, list)) => list.push(f),
                None => by_body.push((b, vec![f])),
            }
        }
        let shapes = self.body_shapes();
        let kernel = self.doc.kernel();
        let mut edges_by_body: Vec<Vec<String>> = Vec::new();
        for (b, drafted) in &by_body {
            let shape = shapes
                .iter()
                .find(|(uid, _)| uid == b)
                .map(|(_, s)| s)
                .ok_or("a parting-line draft: the body of its drafted faces was not found")?;
            let mut edges: Vec<EdgeName> = Vec::new();
            for f in drafted {
                for (tb, tf) in &tool_faces {
                    let edge = EdgeName::new(f.clone(), tf.clone());
                    if tb == b && !edges.contains(&edge) && kernel.count_edges(shape, &edge) > 0 {
                        edges.push(edge);
                    }
                }
            }
            if edges.is_empty() {
                return Err(
                    "a parting-line draft whose parting tool meets its drafted faces along no \
                     edge of the body: MitCad drafts from a parting line of the body's edges"
                        .to_owned(),
                );
            }
            edges_by_body.push(edges.iter().map(ToString::to_string).collect());
        }
        let chain = d.is_tangent_chain.unwrap_or(true);
        let flip = d
            .other
            .get("_ipt_flip")
            .and_then(Value::as_bool)
            .unwrap_or(matches!(pull, Reference::Face(_)));
        // The pull direction as `pull`, as the Draft command writes it
        // (mitcad#4819); the plane would give only that.
        let defs = |flip: bool, two: Option<&Value>| {
            by_body
                .iter()
                .zip(&edges_by_body)
                .map(|((b, f), edges)| {
                    let faces: Vec<String> = f.iter().map(ToString::to_string).collect();
                    let mut v = json!({"type": "draft", "body": b.to_string(), "faces": faces,
                        "pull": plane, "angle": angle, "flip": flip, "tangent_chain": chain,
                        "parting_edges": edges});
                    if let Some(a) = two {
                        v["angle2"] = a.clone();
                    }
                    v
                })
                .collect::<Vec<Value>>()
        };
        let mut first = Candidate::new(Value::Null);
        first.defs = defs(flip, angle_two.as_ref());
        // The faces, the pull plane, the parting tool, the angle and the
        // tangent chain are decoded fields; the parting line follows from
        // the faces and the tool. The second angle is decoded too, but
        // which side of the line it drafts is MitCad's reading of it.
        first.input_provenance = if d.is_tangent_chain.is_some() && angle_two.is_none() {
            InputProvenance::Read
        } else {
            InputProvenance::Inferred
        };
        if angle_two.is_some() {
            first.note = Some(
                "two-sided: its second angle on the other side of the parting line".to_owned(),
            );
        }
        let mut out = vec![first];
        if angle_two.is_some() {
            let mut one = Candidate::new(Value::Null);
            one.defs = defs(flip, None);
            one.guess = true;
            one.note = Some("one-sided: its second angle not used".to_owned());
            one.input_provenance = InputProvenance::Inferred;
            out.push(one);
        }
        let mut other = Candidate::new(Value::Null);
        other.defs = defs(!flip, angle_two.as_ref());
        other.guess = true;
        other.note = Some("pulled the other way".to_owned());
        other.input_provenance = InputProvenance::Inferred;
        out.push(other);
        Ok(out)
    }
}
