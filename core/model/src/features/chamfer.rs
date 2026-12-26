// SPDX-License-Identifier: MIT
//! Chamfer: bevels edges of one body in edge sets, with an equal distance,
//! two distances or a distance and an angle (the chamfer types).
//!
//! Two distances and distance-angle measure the first distance (and the
//! angle, from that face) on a reference face, stored as a face name
//! (the "left"/"right" sides of .f3d chamfers, resolved by the importer);
//! without one on the first face of each edge's name. `flip` takes the
//! other face. The corner type shapes the vertices where three or more
//! bevelled edges meet (see the kernel's `chamfer`).
//!
//! In files and commands a single set without faces or a reference face is
//! written with `edges`, `size` and `flip` next to `body`; the general form
//! lists `sets`.
//!
//! The vertex form (mitcad#3943) lists `vertices` instead: corners of the
//! body cut off, each by the triangle through the points at its distances
//! along its three edges (one `distance` for all three, or `distances` by
//! edge), the rest of those edges left sharp. A chamfer is of one form:
//! the vertex form has no edges, sets, size, flip or corner type.

use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::face_refs::{add_faces, check_faces, kernel_error, require_faces};
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, FeatureInfo, FeatureOutput,
    References, is_false,
};
use crate::ids::{BodyUid, FeatureUid};
// The corner type is the kernel's input (mitcad#777).
use super::fillet::{
    SetbackDef, add_setback_references, check_setback_distance, check_setback_vertices,
    map_setbacks, setbacks_on,
};
pub use crate::kernel::ChamferCorner;
use crate::kernel::{
    Chamfer, ChamferSize, CornerSetback, Kernel, KernelError, VertexChamfer, VertexChamferDistances,
};
use crate::parameters::ParamId;
use crate::topo::{EdgeName, FaceName, VertexName};

/// The narrowest strip of a face an importer's chamfer keeps beside its
/// bevel where, at its exact size, it goes past that narrow face
/// ([`Kernel::chamfer_keeping_strips`], mitcad#5849), in mm. Narrower
/// strips are the rounding of the replay's own faces (a face a fraction of
/// a micrometre wider than the chamfer), taken away with the face as in the
/// model's own designs; the same distance within which the import's joins
/// take two planar faces as lying on each other (mitcad#5072).
pub(crate) const KEPT_STRIP: f64 = 1e-5;

/// Distances in millimetres, the angle in radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum ChamferSizeDef<P = ParamId> {
    EqualDistance { distance: P },
    TwoDistances { distance1: P, distance2: P },
    DistanceAngle { distance: P, angle: P },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChamferSetDef<P = ParamId> {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
    /// Every edge of these faces.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub faces: Vec<FaceName>,
    /// Every edge of the body as it is when the chamfer is computed (the
    /// FreeCAD import's "use all edges", mitcad#793): no edges or faces
    /// listed, the only set of the chamfer.
    #[serde(default, skip_serializing_if = "is_false")]
    pub all_edges: bool,
    pub size: ChamferSizeDef<P>,
    /// The face the first distance (and the angle) is measured on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reference_face: Option<FaceName>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub flip: bool,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub tangent_chain: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ChamferDef<P = ParamId> {
    pub body: BodyUid,
    /// The edge sets; empty in the vertex form.
    pub sets: Vec<ChamferSetDef<P>>,
    pub corner: ChamferCorner,
    /// Setback Corners (mitcad#3952): with blend corners, the setback
    /// asked for at listed vertices of the body in place of the worked-out
    /// one there. Empty: every corner worked out, as before the list.
    pub setbacks: Vec<SetbackDef<P>>,
    /// The vertex form's corners (mitcad#3943); empty in the edge form.
    pub vertices: Vec<ChamferVertexDef<P>>,
}

/// One edge of a vertex chamfer's corner with its distance from the vertex
/// (mitcad#3943).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ChamferEdgeDistanceDef<P = ParamId> {
    pub edge: EdgeName,
    pub distance: P,
}

/// How far a vertex chamfer's corner reaches along its edges.
#[derive(Debug, Clone, PartialEq)]
pub enum ChamferVertexSizeDef<P = ParamId> {
    /// Equal Distance: one distance along each of the vertex's three edges.
    Equal(P),
    /// Three Distances: each of the vertex's three edges with its own.
    Edges(Vec<ChamferEdgeDistanceDef<P>>),
}

/// A corner of a vertex chamfer (mitcad#3943): `{"vertex", "distance"}` or
/// `{"vertex", "distances": [{"edge", "distance"}, …]}`.
#[derive(Debug, Clone, PartialEq)]
pub struct ChamferVertexDef<P = ParamId> {
    pub vertex: VertexName,
    pub size: ChamferVertexSizeDef<P>,
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
struct ChamferVertexForm<P> {
    vertex: VertexName,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    distance: Option<P>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    distances: Option<Vec<ChamferEdgeDistanceDef<P>>>,
}

#[derive(Serialize)]
struct ChamferVertexFormRef<'a, P> {
    vertex: &'a VertexName,
    #[serde(skip_serializing_if = "Option::is_none")]
    distance: Option<&'a P>,
    #[serde(skip_serializing_if = "Option::is_none")]
    distances: Option<&'a [ChamferEdgeDistanceDef<P>]>,
}

impl<P: Serialize> Serialize for ChamferVertexDef<P> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let (distance, distances) = match &self.size {
            ChamferVertexSizeDef::Equal(distance) => (Some(distance), None),
            ChamferVertexSizeDef::Edges(edges) => (None, Some(edges.as_slice())),
        };
        ChamferVertexFormRef {
            vertex: &self.vertex,
            distance,
            distances,
        }
        .serialize(serializer)
    }
}

impl<'de, P: Deserialize<'de>> Deserialize<'de> for ChamferVertexDef<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let form = ChamferVertexForm::<P>::deserialize(deserializer)?;
        let size = match (form.distance, form.distances) {
            (Some(distance), None) => ChamferVertexSizeDef::Equal(distance),
            (None, Some(edges)) => ChamferVertexSizeDef::Edges(edges),
            _ => {
                return Err(serde::de::Error::custom(
                    "a vertex of a chamfer has either `distance` or `distances`",
                ));
            }
        };
        Ok(Self {
            vertex: form.vertex,
            size,
        })
    }
}

fn yes() -> bool {
    true
}

fn is_true(value: &bool) -> bool {
    *value
}

fn is_chamfer_corner(value: &ChamferCorner) -> bool {
    *value == ChamferCorner::Chamfer
}

/// The file and command form: `edges`, `size` and `flip` for one plain set,
/// or `sets`, or `vertices` (the vertex form, mitcad#3943).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
struct ChamferForm<P> {
    body: BodyUid,
    #[serde(default)]
    edges: Option<Vec<EdgeName>>,
    #[serde(default)]
    size: Option<ChamferSizeDef<P>>,
    // Options, so that the vertex form can refuse them even when they say
    // what their absence says.
    #[serde(default)]
    flip: Option<bool>,
    #[serde(default)]
    sets: Option<Vec<ChamferSetDef<P>>>,
    #[serde(default)]
    corner: Option<ChamferCorner>,
    #[serde(default)]
    setbacks: Option<Vec<SetbackDef<P>>>,
    #[serde(default)]
    vertices: Option<Vec<ChamferVertexDef<P>>>,
}

#[derive(Serialize)]
struct ChamferFormRef<'a, P> {
    body: &'a BodyUid,
    #[serde(skip_serializing_if = "Option::is_none")]
    edges: Option<&'a [EdgeName]>,
    #[serde(skip_serializing_if = "Option::is_none")]
    size: Option<&'a ChamferSizeDef<P>>,
    #[serde(skip_serializing_if = "is_false")]
    flip: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    sets: Option<&'a [ChamferSetDef<P>]>,
    #[serde(skip_serializing_if = "is_chamfer_corner")]
    corner: ChamferCorner,
    #[serde(skip_serializing_if = "<[_]>::is_empty")]
    setbacks: &'a [SetbackDef<P>],
    #[serde(skip_serializing_if = "Option::is_none")]
    vertices: Option<&'a [ChamferVertexDef<P>]>,
}

impl<P: Serialize> Serialize for ChamferDef<P> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        if !self.vertices.is_empty() {
            // The vertex form: the body and its corners only.
            return ChamferFormRef {
                body: &self.body,
                edges: None,
                size: None,
                flip: false,
                sets: None,
                corner: ChamferCorner::Chamfer,
                setbacks: &[],
                vertices: Some(self.vertices.as_slice()),
            }
            .serialize(serializer);
        }
        let plain = match self.sets.as_slice() {
            [set]
                if set.faces.is_empty()
                    && !set.all_edges
                    && set.reference_face.is_none()
                    && set.tangent_chain =>
            {
                Some(set)
            }
            _ => None,
        };
        let form = ChamferFormRef {
            body: &self.body,
            edges: plain.map(|set| set.edges.as_slice()),
            size: plain.map(|set| &set.size),
            flip: plain.is_some_and(|set| set.flip),
            sets: plain.is_none().then_some(self.sets.as_slice()),
            corner: self.corner,
            setbacks: &self.setbacks,
            vertices: None,
        };
        form.serialize(serializer)
    }
}

impl<'de, P: Deserialize<'de>> Deserialize<'de> for ChamferDef<P> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let form = ChamferForm::<P>::deserialize(deserializer)?;
        if let Some(vertices) = form.vertices {
            // The vertex form (mitcad#3943): nothing of the edge form.
            let mixed: Vec<&str> = [
                ("edges", form.edges.is_some()),
                ("size", form.size.is_some()),
                ("flip", form.flip.is_some()),
                ("sets", form.sets.is_some()),
                ("corner", form.corner.is_some()),
                ("setbacks", form.setbacks.is_some()),
            ]
            .into_iter()
            .filter_map(|(field, given)| given.then_some(field))
            .collect();
            if !mixed.is_empty() {
                return Err(serde::de::Error::custom(format!(
                    "a chamfer of `vertices` has no `{}`",
                    mixed.join("`, `")
                )));
            }
            if vertices.is_empty() {
                return Err(serde::de::Error::custom(
                    "a chamfer's `vertices` lists at least one vertex",
                ));
            }
            return Ok(Self {
                body: form.body,
                sets: Vec::new(),
                corner: ChamferCorner::Chamfer,
                setbacks: Vec::new(),
                vertices,
            });
        }
        let flip = form.flip.unwrap_or(false);
        let sets = match (form.edges, form.size, form.sets) {
            (Some(edges), Some(size), None) => vec![ChamferSetDef {
                edges,
                faces: Vec::new(),
                all_edges: false,
                size,
                reference_face: None,
                flip,
                tangent_chain: true,
            }],
            (None, None, Some(sets)) if !flip => sets,
            _ => {
                return Err(serde::de::Error::custom(
                    "a chamfer has either `edges`, `size` and `flip`, `sets` or `vertices`",
                ));
            }
        };
        Ok(Self {
            body: form.body,
            sets,
            corner: form.corner.unwrap_or_default(),
            setbacks: form.setbacks.unwrap_or_default(),
            vertices: Vec::new(),
        })
    }
}

impl<P> ChamferDef<P> {
    pub const TYPE: &'static str = "chamfer";
    pub const BASE_NAME: &'static str = "Chamfer";

    /// Slots: `size.distance` (...) for the first set, `sets[i].size.distance`
    /// for the others, then `setbacks[i].distance` (mitcad#3952); in the
    /// vertex form `vertices[i].distance` and
    /// `vertices[i].distances[k].distance` (mitcad#3943).
    // Written by hand: each set and size kind has slots of its own (above).
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<ChamferDef<Q>, E> {
        let mut sets = Vec::with_capacity(self.sets.len());
        for (i, set) in self.sets.iter().enumerate() {
            let prefix = if i == 0 {
                "size".to_owned()
            } else {
                format!("sets[{i}].size")
            };
            let mut slot = |name: &str, value: &P| f(&format!("{prefix}.{name}"), value);
            let size = match &set.size {
                ChamferSizeDef::EqualDistance { distance } => ChamferSizeDef::EqualDistance {
                    distance: slot("distance", distance)?,
                },
                ChamferSizeDef::TwoDistances {
                    distance1,
                    distance2,
                } => ChamferSizeDef::TwoDistances {
                    distance1: slot("distance1", distance1)?,
                    distance2: slot("distance2", distance2)?,
                },
                ChamferSizeDef::DistanceAngle { distance, angle } => {
                    ChamferSizeDef::DistanceAngle {
                        distance: slot("distance", distance)?,
                        angle: slot("angle", angle)?,
                    }
                }
            };
            sets.push(ChamferSetDef {
                edges: set.edges.clone(),
                faces: set.faces.clone(),
                all_edges: set.all_edges,
                size,
                reference_face: set.reference_face.clone(),
                flip: set.flip,
                tangent_chain: set.tangent_chain,
            });
        }
        let mut vertices = Vec::with_capacity(self.vertices.len());
        for (i, corner) in self.vertices.iter().enumerate() {
            let size = match &corner.size {
                ChamferVertexSizeDef::Equal(distance) => {
                    ChamferVertexSizeDef::Equal(f(&format!("vertices[{i}].distance"), distance)?)
                }
                ChamferVertexSizeDef::Edges(edges) => {
                    let mut mapped = Vec::with_capacity(edges.len());
                    for (k, edge) in edges.iter().enumerate() {
                        mapped.push(ChamferEdgeDistanceDef {
                            edge: edge.edge.clone(),
                            distance: f(
                                &format!("vertices[{i}].distances[{k}].distance"),
                                &edge.distance,
                            )?,
                        });
                    }
                    ChamferVertexSizeDef::Edges(mapped)
                }
            };
            vertices.push(ChamferVertexDef {
                vertex: corner.vertex.clone(),
                size,
            });
        }
        Ok(ChamferDef {
            body: self.body,
            sets,
            corner: self.corner,
            setbacks: map_setbacks(&self.setbacks, f)?,
            vertices,
        })
    }

    /// The distances of the vertex form's corners, each corner's in its
    /// order.
    fn vertex_distances(&self) -> impl Iterator<Item = &P> {
        self.vertices.iter().flat_map(|corner| match &corner.size {
            ChamferVertexSizeDef::Equal(distance) => vec![distance],
            ChamferVertexSizeDef::Edges(edges) => edges.iter().map(|edge| &edge.distance).collect(),
        })
    }
}

/// A refusal's largest distance that fits, "at most 2 mm fits" (the
/// geometry's words in millimetres: a bevel that would cross itself round
/// a rounded corner, mitcad#4563), in the design's length unit: "at most
/// 0.07874 in fits". Rounded down (what is named fits), three decimals of
/// a millimetre's worth; the rest of the error as it is.
fn fits_in_unit(error: String, unit: crate::expr::LengthUnit) -> String {
    // (Word by word: these are no messages of their own.)
    const START: &str = "most ";
    const MM: &str = " mm";
    const FITS: &str = " fits";
    if unit == crate::expr::LengthUnit::Millimetre || !error.contains(FITS) {
        return error;
    }
    let per_unit = unit.millimetres();
    let decimals = (3.0 + per_unit.log10().ceil()).clamp(0.0, 9.0) as usize;
    let scale = 10f64.powi(decimals as i32);
    let mut out = String::with_capacity(error.len());
    let mut rest = error.as_str();
    while let Some(at) = rest.find(START) {
        let after = &rest[at + START.len()..];
        out.push_str(&rest[..at + START.len()]);
        let digits = after
            .find(|c: char| !(c.is_ascii_digit() || c == '.'))
            .unwrap_or(after.len());
        match after[..digits].parse::<f64>() {
            Ok(mm)
                if after[digits..].starts_with(MM)
                    && after[digits + MM.len()..].starts_with(FITS) =>
            {
                let value = (mm / per_unit * scale + 1e-6).floor() / scale;
                let text = format!("{value:.decimals$}");
                let text = if text.contains('.') {
                    text.trim_end_matches('0').trim_end_matches('.')
                } else {
                    text.as_str()
                };
                out.push_str(text);
                out.push(' ');
                out.push_str(unit.symbol());
                out.push_str(FITS);
                rest = &after[digits + MM.len() + FITS.len()..];
            }
            _ => rest = after,
        }
    }
    out.push_str(rest);
    out
}

fn check_angle(angle: f64) -> Result<(), String> {
    if angle > 0.0 && angle < std::f64::consts::FRAC_PI_2 {
        Ok(())
    } else {
        Err(format!(
            "the chamfer angle must be between 0 and 90 degrees, got {angle} rad"
        ))
    }
}

impl FeatureInfo for ChamferDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        for set in &self.sets {
            references.edges(&set.edges);
            add_faces(&mut references, &set.faces);
            add_faces(&mut references, &set.reference_face);
        }
        add_setback_references(&mut references, &self.setbacks);
        for corner in &self.vertices {
            for face in corner.vertex.faces() {
                references.features.extend(face.features());
            }
            if let ChamferVertexSizeDef::Edges(edges) = &corner.size {
                references.edges(edges.iter().map(|edge| &edge.edge));
            }
        }
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        if !self.vertices.is_empty() {
            return self.check_vertices(ctx);
        }
        if self.sets.is_empty() {
            return Err("no edges selected".to_owned());
        }
        // Setback Corners (mitcad#3952): of blend corners only, each
        // vertex once.
        if !self.setbacks.is_empty() && self.corner != ChamferCorner::Blend {
            return Err(
                "the chamfer sets no corner back: listed setbacks need the Blend corner type"
                    .to_owned(),
            );
        }
        check_setback_vertices(&self.setbacks)?;
        for (i, set) in self.sets.iter().enumerate() {
            let at = |e: String| {
                if self.sets.len() > 1 {
                    format!("sets[{i}]: {e}")
                } else {
                    e
                }
            };
            super::fillet::check_all_edges(set.all_edges, &set.edges, &set.faces, self.sets.len())
                .map_err(at)?;
            if set.edges.is_empty() && set.faces.is_empty() && !set.all_edges {
                return Err(at("no edges selected".to_owned()));
            }
            if !set.edges.is_empty() {
                ctx.edges(&set.edges).map_err(at)?;
            }
            if !set.faces.is_empty() {
                check_faces(ctx, &set.faces, "faces").map_err(at)?;
            }
            if let Some(face) = &set.reference_face {
                check_faces(ctx, std::slice::from_ref(face), "reference face").map_err(at)?;
            }
            for edge in &set.edges {
                if self.sets[..i].iter().any(|s| s.edges.contains(edge)) {
                    return Err(at(crate::notice::placed(
                        "an edge is in two edge sets",
                        crate::notice::NoticePlace::edge(edge.to_string()),
                        format!("edge {edge} is in two edge sets"),
                    )));
                }
            }
        }
        Ok(())
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        for id in self.vertex_distances() {
            let v = value(*id);
            if !(v.is_finite() && v > 0.0) {
                return Err(format!(
                    "a vertex chamfer's distance must be a length greater than zero, got {v}"
                ));
            }
        }
        let positive = |id: ParamId| {
            let v = value(id);
            if v > 0.0 {
                Ok(())
            } else {
                Err(format!(
                    "chamfer distance must be greater than zero, got {v}"
                ))
            }
        };
        for set in &self.sets {
            match &set.size {
                ChamferSizeDef::EqualDistance { distance } => positive(*distance)?,
                ChamferSizeDef::TwoDistances {
                    distance1,
                    distance2,
                } => positive(*distance1).and(positive(*distance2))?,
                ChamferSizeDef::DistanceAngle { distance, angle } => {
                    positive(*distance).and(check_angle(value(*angle)))?
                }
            }
        }
        for setback in &self.setbacks {
            check_setback_distance(value(setback.distance))?;
        }
        Ok(())
    }

    fn changed_bodies(&self) -> ChangedBodies {
        ChangedBodies::these([self.body])
    }

    fn stored(&self) -> bool {
        true
    }
}

impl<K: Kernel> Evaluate<K> for ChamferDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        if !self.vertices.is_empty() {
            let shape = ctx.surface_body(self.body)?;
            let uid = ctx.uid;
            let cut = self.cut_corners(ctx, uid, &shape)?;
            return Ok(FeatureOutput {
                changes: vec![BodyChange::Set(self.body, cut)],
                ..FeatureOutput::default()
            });
        }
        let sizes = self.sizes(ctx)?;
        let shape = ctx.surface_body(self.body)?;
        // The names the kernel gets: a face or edge a sketch change renamed
        // is found again (mitcad#272); the definition keeps its names.
        let mut found = self.clone();
        for set in &mut found.sets {
            if set.all_edges {
                set.edges = super::fillet::every_edge(ctx.kernel, &shape)?;
                continue;
            }
            set.edges = ctx.require_edges(self.body, &shape, &set.edges)?;
            // Pieces of one edge found as that edge (mitcad#5129): once.
            let mut seen = std::collections::HashSet::new();
            set.edges.retain(|edge| seen.insert(edge.clone()));
            set.faces = require_faces(ctx, self.body, &shape, &set.faces)?;
            if let Some(face) = &set.reference_face {
                set.reference_face = Some(ctx.face_on(self.body, &shape, face)?);
            }
        }
        // The setbacks asked for at listed corners (mitcad#3952).
        let setbacks = setbacks_on(ctx, &shape, &self.setbacks)?;
        // The picked edges where they were, for the timeline (mitcad#957).
        let inputs = super::inputs::picked_edges(
            ctx.kernel,
            &shape,
            found
                .sets
                .iter()
                .map(|set| (set.edges.as_slice(), set.faces.as_slice())),
        );
        // Corners of a sheet beside a bend (mitcad#1765) are bevelled as
        // Corner Chamfer bevels them, so that the body stays a sheet.
        if setbacks.is_empty()
            && let Some(edges) = found.sheet_corners(&sizes)
            && let Some(mut output) =
                crate::sheet::folded::dressup_corners(ctx, self.body, &shape, &edges)?
        {
            output.inputs = inputs;
            return Ok(output);
        }
        let uid = ctx.uid;
        let bevelled = found.apply(ctx, uid, &shape, sizes, &setbacks, true)?;
        Ok(FeatureOutput {
            changes: vec![BodyChange::Set(self.body, bevelled)],
            inputs,
            ..FeatureOutput::default()
        })
    }
}

impl ChamferDef {
    /// Bevels the sets' edges of `shape`, the new faces named after
    /// `feature` (the chamfer's copies on a pattern's copies, mitcad#105,
    /// are named after the pattern).
    pub(crate) fn bevel<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        shape: &K::Shape,
    ) -> Result<K::Shape, String> {
        if !self.vertices.is_empty() {
            return self.cut_corners(ctx, feature, shape);
        }
        let sizes = self.sizes(ctx)?;
        let setbacks = setbacks_on(ctx, shape, &self.setbacks)?;
        self.apply(ctx, feature, shape, sizes, &setbacks, false)
    }

    /// The vertex form's checks that need no geometry (mitcad#3943): no
    /// edge sets beside it, each vertex once and of features before this
    /// one, Three Distances naming three different edges.
    fn check_vertices(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        use crate::notice::{NoticePlace, placed};
        // Setbacks (mitcad#3952) belong to the edge sets' blend corners.
        if !self.sets.is_empty() || !self.setbacks.is_empty() {
            return Err("a chamfer has either edge sets or vertices, not both".to_owned());
        }
        for (i, corner) in self.vertices.iter().enumerate() {
            let vertex = corner.vertex.to_string();
            if self.vertices[..i].iter().any(|c| c.vertex == corner.vertex) {
                return Err(placed(
                    "a vertex is listed twice",
                    NoticePlace::vertex(vertex.clone()),
                    format!("vertex {vertex} is listed twice"),
                ));
            }
            for feature in corner.vertex.faces().iter().flat_map(FaceName::features) {
                ctx.feature(feature).map_err(|e| {
                    crate::notice::about_place(NoticePlace::vertex(vertex.clone()), &e)
                })?;
            }
            if let ChamferVertexSizeDef::Edges(edges) = &corner.size {
                if edges.len() != 3 {
                    return Err(placed(
                        "Three Distances needs one distance for each of the vertex's three edges",
                        NoticePlace::vertex(vertex.clone()),
                        format!(
                            "vertices[{i}] lists {} distances; vertex {vertex} has three edges",
                            edges.len()
                        ),
                    ));
                }
                let names: Vec<EdgeName> = edges.iter().map(|edge| edge.edge.clone()).collect();
                ctx.edges(&names)
                    .map_err(|e| format!("vertices[{i}].distances: {e}"))?;
            }
        }
        Ok(())
    }

    /// Cuts the vertex form's corners off `shape`, the new faces named
    /// after `feature` (mitcad#3943).
    fn cut_corners<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        shape: &K::Shape,
    ) -> Result<K::Shape, String> {
        // The names the kernel gets: a vertex or edge a sketch change
        // renamed is found again (mitcad#272), and every value read first.
        enum Found {
            Equal(f64),
            Edges(Vec<(EdgeName, f64)>),
        }
        let mut found: Vec<(VertexName, Found)> = Vec::with_capacity(self.vertices.len());
        for corner in &self.vertices {
            let vertex = ctx.vertex_on(shape, &corner.vertex)?;
            let size = match &corner.size {
                ChamferVertexSizeDef::Equal(distance) => Found::Equal(ctx.positive(*distance)?),
                ChamferVertexSizeDef::Edges(edges) => {
                    let mut by_edge = Vec::with_capacity(edges.len());
                    for edge in edges {
                        let name = ctx.edge_on(self.body, shape, &edge.edge)?;
                        by_edge.push((name, ctx.positive(edge.distance)?));
                    }
                    Found::Edges(by_edge)
                }
            };
            found.push((vertex, size));
        }
        let corners: Vec<VertexChamfer<'_>> = found
            .iter()
            .map(|(vertex, size)| VertexChamfer {
                vertex,
                distances: match size {
                    Found::Equal(distance) => VertexChamferDistances::Equal(*distance),
                    Found::Edges(edges) => VertexChamferDistances::Edges(edges),
                },
            })
            .collect();
        let cut = ctx
            .kernel
            .vertex_chamfer(feature, shape, &corners)
            .map_err(kernel_error)?;
        ctx.warn_notes(&cut);
        Ok(cut)
    }

    /// The edges of a chamfer of equal distances, each with its distance,
    /// as sheet corners take them (mitcad#1765); None for other chamfers.
    fn sheet_corners(
        &self,
        sizes: &[ChamferSize],
    ) -> Option<Vec<(EdgeName, crate::sheet::folded::CornerSize)>> {
        let mut edges = Vec::new();
        for (set, size) in self.sets.iter().zip(sizes) {
            let ChamferSize::EqualDistance { distance } = size else {
                return None;
            };
            if !set.faces.is_empty() || set.all_edges {
                return None;
            }
            let corner = crate::sheet::folded::CornerSize::Chamfer([*distance, *distance]);
            edges.extend(set.edges.iter().map(|e| (e.clone(), corner)));
        }
        Some(edges)
    }

    fn sizes<K: Kernel>(&self, ctx: &mut EvalContext<'_, K>) -> Result<Vec<ChamferSize>, String> {
        let mut sizes = Vec::with_capacity(self.sets.len());
        for set in &self.sets {
            sizes.push(match &set.size {
                ChamferSizeDef::EqualDistance { distance } => ChamferSize::EqualDistance {
                    distance: ctx.positive(*distance)?,
                },
                ChamferSizeDef::TwoDistances {
                    distance1,
                    distance2,
                } => ChamferSize::TwoDistances {
                    distance1: ctx.positive(*distance1)?,
                    distance2: ctx.positive(*distance2)?,
                },
                ChamferSizeDef::DistanceAngle { distance, angle } => {
                    let distance = ctx.positive(*distance)?;
                    let angle_value = ctx.param(*angle)?;
                    check_angle(angle_value)
                        .map_err(|e| format!("{}: {e}", ctx.param_name(*angle)))?;
                    ChamferSize::DistanceAngle {
                        distance,
                        angle: angle_value,
                    }
                }
            });
        }
        Ok(sizes)
    }

    /// `setbacks` and `listing` as the fillet's (mitcad#3952).
    fn apply<K: Kernel>(
        &self,
        ctx: &mut EvalContext<'_, K>,
        feature: FeatureUid,
        shape: &K::Shape,
        sizes: Vec<ChamferSize>,
        setbacks: &[CornerSetback],
        listing: bool,
    ) -> Result<K::Shape, String> {
        let sets: Vec<Chamfer<'_>> = self
            .sets
            .iter()
            .zip(sizes)
            .map(|(set, size)| Chamfer {
                edges: &set.edges,
                faces: &set.faces,
                size,
                reference: set.reference_face.as_ref(),
                flip: set.flip,
                tangent_chain: set.tangent_chain,
            })
            .collect();
        // Its blend corners with their worked-out setbacks, for the panel
        // (mitcad#3952).
        if listing && self.corner == ChamferCorner::Blend {
            ctx.setback_corners = ctx
                .kernel
                .chamfer_setback_corners(shape, &sets, self.corner)
                .ok();
        }
        let unit = ctx.env.params.context().default_length_unit;
        // In an importer's document (its join tolerance set, mitcad#298) a
        // bevel that goes past a narrow face keeps the strip of that face
        // its exact size leaves, as the file's body has it (mitcad#5849); a
        // kernel without it bevels as in the model's own designs.
        let kept = match ctx.join_tolerance() {
            Some(_) => match ctx.kernel.chamfer_keeping_strips(
                feature,
                shape,
                &sets,
                self.corner,
                setbacks,
                KEPT_STRIP,
            ) {
                Err(KernelError::Unsupported(_)) => None,
                result => Some(result),
            },
            None => None,
        };
        let bevelled = match kept {
            Some(result) => result,
            None if setbacks.is_empty() => ctx.kernel.chamfer(feature, shape, &sets, self.corner),
            None => ctx
                .kernel
                .chamfer_with_setbacks(feature, shape, &sets, self.corner, setbacks),
        }
        .map_err(|error| fits_in_unit(kernel_error(error), unit))?;
        ctx.warn_notes(&bevelled);
        Ok(bevelled)
    }
}

/// What the geometry notes about a chamfer it built, as whole messages, so
/// that each is a template of the model's messages as the fillet's
/// [`super::fillet::GEOMETRY_NOTES`] are (mitcad#6141): a corner type that
/// shapes nothing, `dressup.cpp`'s other notes, then what
/// `dressup_check.cpp` finds wrong with the result, each finding without
/// its full stop ([`super::fillet::DRESSUP_FINDINGS`] puts them together).
/// A test checks that the geometry still says each of them.
pub const GEOMETRY_NOTES: [&str; 17] = [
    "the miter corner type shapes nothing here: no three bevelled edges meet at a vertex",
    "the blend corner type shapes nothing here: no three bevelled edges meet at a vertex",
    "the chamfer is built 0.1 % smaller than asked and leaves a sliver of a face it should take away: at its exact size the geometry kernel cannot build it",
    "the chamfer leaves a small piece of a face it takes away, which could not be removed: check the result",
    "the chamfer leaves {plural_count} small pieces of a face it takes away, which could not be removed: check the result",
    "The chamfer reaches {reach} mm out of the body, where a chamfer of convex edges only takes material away: it folds back on itself or ends in a spike there",
    "A face of the chamfer reaches {reach} mm out of the body, where a chamfer of convex edges only takes material away: it folds back on itself or ends in a spike there",
    "The corner of the chamfer reaches {reach} mm out of the body, where a chamfer of convex edges only takes material away: it folds back on itself or ends in a spike there",
    "The chamfer reaches {reach} mm into the body, where a chamfer of concave edges only adds material: it folds back on itself or ends in a spike there",
    "A face of the chamfer reaches {reach} mm into the body, where a chamfer of concave edges only adds material: it folds back on itself or ends in a spike there",
    "The corner of the chamfer reaches {reach} mm into the body, where a chamfer of concave edges only adds material: it folds back on itself or ends in a spike there",
    "The chamfer hangs {reach} mm past the edge of the face beside it, where a chamfer of concave edges only fills the corner between its faces",
    "A face of the chamfer hangs {reach} mm past the edge of the face beside it, where a chamfer of concave edges only fills the corner between its faces",
    "The corner of the chamfer hangs {reach} mm past the edge of the face beside it, where a chamfer of concave edges only fills the corner between its faces",
    "A face beside the chamfer is turned over on its surface (it faces into the body), where the chamfer hangs out past it",
    "The chamfer cuts a face it runs over down to a sliver: it leaves a notch there",
    "The chamfer cuts a face it runs over down to a sliver: it leaves a notch there (and {more} more)",
];

/// What the geometry tells of a chamfer it built that is no warning, as
/// whole messages (mitcad#6153): `dressup.cpp`'s information and remarks, as
/// the fillet's [`super::fillet::GEOMETRY_INFOS`], which has the one about
/// joined faces for both. A test checks that the geometry still says each of
/// them.
pub const GEOMETRY_INFOS: [&str; 3] = [
    "the chamfer is built 0.1 % smaller than asked: at its exact size it takes a face away, which the geometry kernel cannot build",
    "The chamfer's tangent chain stops where other sharp edges meet: an edge that continues it is left sharp.",
    "The chamfer's tangent chain stops where other sharp edges meet: {plural_count} edges that continue it are left sharp.",
];

#[cfg(test)]
mod tests {
    use crate::features::{FeatureDef, ValueInput};

    /// Each note listed is still the geometry's (mitcad#6141).
    #[test]
    fn the_listed_notes_are_the_geometrys() {
        crate::test_support::assert_geometry_words(
            &[
                include_str!("../../../../geometry/src/dressup.cpp"),
                include_str!("../../../../geometry/src/dressup_check.cpp"),
            ]
            .concat(),
            &super::GEOMETRY_NOTES,
            &[
                &[
                    "the ",
                    "miter",
                    " corner type shapes nothing here: no three bevelled edges meet at a vertex",
                ],
                &[
                    "the ",
                    "blend",
                    " corner type shapes nothing here: no three bevelled edges meet at a vertex",
                ],
                &[
                    "the ",
                    "chamfer",
                    " is built 0.1 % smaller than asked and leaves a sliver of a face it should take away: at its exact size the geometry kernel cannot build it",
                ],
                &[
                    "the ",
                    "chamfer",
                    " leaves ",
                    "a small piece",
                    " of a face it takes away, which could not be removed: check the result",
                ],
                &[
                    "the ",
                    "chamfer",
                    " leaves ",
                    "{plural_count}",
                    " small pieces",
                    " of a face it takes away, which could not be removed: check the result",
                ],
                &[
                    "The ",
                    "chamfer",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "out of the body, where a ",
                    "chamfer",
                    " of convex edges only takes material away",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "A face of the ",
                    "chamfer",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "out of the body, where a ",
                    "chamfer",
                    " of convex edges only takes material away",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "The corner of the ",
                    "chamfer",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "out of the body, where a ",
                    "chamfer",
                    " of convex edges only takes material away",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "The ",
                    "chamfer",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "into the body, where a ",
                    "chamfer",
                    " of concave edges only adds material",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "A face of the ",
                    "chamfer",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "into the body, where a ",
                    "chamfer",
                    " of concave edges only adds material",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "The corner of the ",
                    "chamfer",
                    " reaches ",
                    "{reach}",
                    " mm ",
                    "into the body, where a ",
                    "chamfer",
                    " of concave edges only adds material",
                    ": it folds back on itself or ends in a spike there",
                ],
                &[
                    "The ",
                    "chamfer",
                    " hangs ",
                    "{reach}",
                    " mm past the edge of the face beside it, where a ",
                    "chamfer",
                    " of concave edges only fills the corner between its faces",
                ],
                &[
                    "A face of the ",
                    "chamfer",
                    " hangs ",
                    "{reach}",
                    " mm past the edge of the face beside it, where a ",
                    "chamfer",
                    " of concave edges only fills the corner between its faces",
                ],
                &[
                    "The corner of the ",
                    "chamfer",
                    " hangs ",
                    "{reach}",
                    " mm past the edge of the face beside it, where a ",
                    "chamfer",
                    " of concave edges only fills the corner between its faces",
                ],
                &[
                    "A face beside the ",
                    "chamfer",
                    " is turned over on its surface (it faces into the body), where the ",
                    "chamfer",
                    " hangs out past it",
                ],
                &[
                    "The ",
                    "chamfer",
                    " cuts a face it runs over down to a sliver: it leaves a notch there",
                ],
                &[
                    "The ",
                    "chamfer",
                    " cuts a face it runs over down to a sliver: it leaves a notch there",
                    " (and ",
                    "{more}",
                    " more)",
                ],
            ],
            &["{plural_count}", "chamfer", "{reach}", "{more}"],
        );
    }

    /// Each information and remark listed is still the geometry's
    /// (mitcad#6153).
    #[test]
    fn the_listed_infos_are_the_geometrys() {
        crate::test_support::assert_geometry_words(
            include_str!("../../../../geometry/src/dressup.cpp"),
            &super::GEOMETRY_INFOS,
            &[
                &[
                    "the ",
                    "chamfer",
                    " is built 0.1 % smaller than asked: at its exact size it takes a face away, which the geometry kernel cannot build",
                ],
                &[
                    "The ",
                    "chamfer",
                    "'s tangent chain stops where other sharp edges meet: ",
                    "an edge that continues it is",
                    " left sharp.",
                ],
                &[
                    "The ",
                    "chamfer",
                    "'s tangent chain stops where other sharp edges meet: ",
                    "{plural_count}",
                    " edges that continue it are",
                    " left sharp.",
                ],
            ],
            &["{plural_count}", "chamfer"],
        );
    }

    fn parse(json: &str) -> FeatureDef<ValueInput> {
        serde_json::from_str(json).unwrap()
    }

    #[test]
    fn the_distance_that_fits_is_named_in_the_designs_unit() {
        // mitcad#4563: the geometry names it in millimetres, in the message
        // and in the detail of its last line alike.
        use crate::expr::LengthUnit;
        let error = "chamfer failed; the chamfer is wider than the rounded corner its edges run round \
                     and would cross itself there; at most 2 mm fits\n[placed: {\"message\":\"… at most 2 mm \
                     fits\",\"detail\":\"… at most 2 mm fits as Distance 2\",\"places\":[]}]";
        assert_eq!(
            super::fits_in_unit(error.to_owned(), LengthUnit::Millimetre),
            error
        );
        let inches = super::fits_in_unit(error.to_owned(), LengthUnit::Inch);
        assert_eq!(
            inches.matches("at most 0.07874 in fits").count(),
            3,
            "{inches}"
        );
        assert!(!inches.contains(" mm fits"), "{inches}");
        assert!(
            inches.ends_with("as Distance 2\",\"places\":[]}]"),
            "{inches}"
        );
        // Rounded down: 1 mm is 0.0393700787 in.
        let one = super::fits_in_unit("at most 1 mm fits".to_owned(), LengthUnit::Inch);
        assert_eq!(one, "at most 0.03937 in fits");
        let centimetres =
            super::fits_in_unit("at most 0.75 mm fits".to_owned(), LengthUnit::Centimetre);
        assert_eq!(centimetres, "at most 0.075 cm fits");
        // Other numbers stay as they are.
        let other = "at most 3 bevels; reaches 2 mm along it";
        assert_eq!(
            super::fits_in_unit(other.to_owned(), LengthUnit::Inch),
            other
        );
    }

    #[test]
    fn the_short_form_stays_and_sets_round_trip() {
        let short = r#"{"type":"chamfer","body":"F2.b0","edges":["E{F2:a|F2:b}"],"size":{"type":"two_distances","distance1":1.0,"distance2":3.0},"flip":true}"#;
        assert_eq!(serde_json::to_string(&parse(short)).unwrap(), short);
        let full = parse(
            r#"{"type":"chamfer","body":"F2.b0","sets":[
                {"faces":["F2:a"],"size":{"type":"equal_distance","distance":2.0}},
                {"edges":["E{F2:a|F2:b}"],"size":{"type":"distance_angle","distance":5.0,"angle":0.5},
                 "reference_face":"F2:b","tangent_chain":false}],"corner":"miter"}"#,
        );
        assert_eq!(parse(&serde_json::to_string(&full).unwrap()), full);
        let mut slots = Vec::new();
        full.map_params(&mut |slot, _| {
            slots.push(slot.to_owned());
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(
            slots,
            [
                "size.distance",
                "sets[1].size.distance",
                "sets[1].size.angle"
            ]
        );
        let error = serde_json::from_str::<FeatureDef<ValueInput>>(
            r#"{"type":"chamfer","body":"F2.b0","sets":[],"flip":true}"#,
        )
        .unwrap_err();
        assert!(error.to_string().contains("either"), "{error}");
    }

    #[test]
    fn blend_setbacks_round_trip_and_name_their_slots() {
        // mitcad#3952: a blend corner's setback, its distance a slot after
        // the sets'.
        let json = r#"{"type":"chamfer","body":"F2.b0","sets":[{"faces":["F2:a"],"size":{"type":"equal_distance","distance":2.0}}],"corner":"blend","setbacks":[{"vertex":"V{F2:a|F2:b|F2:d}","distance":"sb"}]}"#;
        let def = parse(json);
        let written = serde_json::to_string(&def).unwrap();
        assert_eq!(parse(&written), def);
        assert!(
            written.contains(r#""setbacks":[{"vertex":"V{F2:a|F2:b|F2:d}","distance":"sb"}]"#),
            "{written}"
        );
        let mut slots = Vec::new();
        def.map_params(&mut |slot, _| {
            slots.push(slot.to_owned());
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(
            slots.last().map(String::as_str),
            Some("setbacks[0].distance")
        );
        // Without a list nothing is written; another field is refused.
        let short = r#"{"type":"chamfer","body":"F2.b0","edges":["E{F2:a|F2:b}"],"size":{"type":"equal_distance","distance":1.0}}"#;
        assert!(
            !serde_json::to_string(&parse(short))
                .unwrap()
                .contains("setbacks")
        );
        let error = serde_json::from_str::<FeatureDef<ValueInput>>(
            &json.replace(r#""distance":"sb""#, r#""distance":"sb","angle":1.0"#),
        )
        .unwrap_err();
        assert!(error.to_string().contains("unknown field"), "{error}");
    }

    // The vertex form (mitcad#3943).
    const CORNER: &str = "V{F2:a|F2:b|F2:c}";

    fn error_of(json: &str) -> String {
        serde_json::from_str::<FeatureDef<ValueInput>>(json)
            .unwrap_err()
            .to_string()
    }

    #[test]
    fn the_vertex_form_round_trips_with_its_slots() {
        let text = format!(
            r#"{{"type":"chamfer","body":"F2.b0","vertices":[{{"vertex":"{CORNER}","distance":"d1 + 1"}},{{"vertex":"V{{F2:d|F2:e|F2:f}}","distances":[{{"edge":"E{{F2:d|F2:e}}","distance":2.0}},{{"edge":"E{{F2:d|F2:f}}","distance":"d1"}},{{"edge":"E{{F2:e|F2:f}}","distance":6.0}}]}}]}}"#
        );
        let def = parse(&text);
        assert_eq!(serde_json::to_string(&def).unwrap(), text);
        let mut slots = Vec::new();
        def.map_params(&mut |slot, _| {
            slots.push(slot.to_owned());
            Ok::<_, ()>(())
        })
        .unwrap();
        assert_eq!(
            slots,
            [
                "vertices[0].distance",
                "vertices[1].distances[0].distance",
                "vertices[1].distances[1].distance",
                "vertices[1].distances[2].distance"
            ]
        );
    }

    #[test]
    fn the_vertex_form_refuses_mixed_and_missing_fields() {
        for field in [
            r#""edges":["E{F2:a|F2:b}"]"#,
            r#""size":{"type":"equal_distance","distance":1}"#,
            r#""sets":[]"#,
            r#""flip":false"#,
            r#""corner":"chamfer""#,
            r#""setbacks":[]"#,
        ] {
            let error = error_of(&format!(
                r#"{{"type":"chamfer","body":"F2.b0",{field},"vertices":[{{"vertex":"{CORNER}","distance":1}}]}}"#
            ));
            assert!(
                error.contains("a chamfer of `vertices` has no"),
                "{field}: {error}"
            );
        }
        for unknown in [
            r#""reference_face":"F2:a""#,
            r#""faces":["F2:a"]"#,
            r#""all_edges":true"#,
        ] {
            let error = error_of(&format!(
                r#"{{"type":"chamfer","body":"F2.b0",{unknown},"vertices":[{{"vertex":"{CORNER}","distance":1}}]}}"#
            ));
            assert!(error.contains("unknown field"), "{unknown}: {error}");
        }
        let empty = error_of(r#"{"type":"chamfer","body":"F2.b0","vertices":[]}"#);
        assert!(empty.contains("at least one vertex"), "{empty}");
        for corner in [
            format!(r#"{{"vertex":"{CORNER}"}}"#),
            format!(r#"{{"vertex":"{CORNER}","distance":1,"distances":[]}}"#),
            format!(r#"{{"vertex":"{CORNER}","distance":1,"edge":"E{{F2:a|F2:b}}"}}"#),
            format!(
                r#"{{"vertex":"{CORNER}","distances":[{{"edge":"E{{F2:a|F2:b}}","distance":1,"flip":true}}]}}"#
            ),
            r#"{"distance":1}"#.to_owned(),
            r#"{"vertex":"E{F2:a|F2:b}","distance":1}"#.to_owned(),
        ] {
            let error = error_of(&format!(
                r#"{{"type":"chamfer","body":"F2.b0","vertices":[{corner}]}}"#
            ));
            assert!(!error.is_empty(), "{corner}");
        }
    }
}
