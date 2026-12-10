// SPDX-License-Identifier: MIT
//! Taper Edges (mitcad#3910, GitHub mitcad/Mitcad#1349): the Taper Angle
//! of a side leans the walls of picked profile edges only, each set of
//! picks by the side's Taper Angle or by an angle of its own, every other
//! wall straight.
//!
//! A side without picks leans all its walls by its Taper Angle, as before.
//! The picks are sketch curves of the profiles' sketch (`curves`, by their
//! names: each wall swept from a piece of the curve leans; a thin
//! extrusion's walls on both sides of it) or edges of the body whose planar
//! face is the profile (`edges`, by their topological names, found again
//! after an upstream change as other edge picks are). A pick that is no
//! longer an edge of the profile fails the feature in words; the stored
//! picks stay as they are. Angles are measured and signed as the side's
//! Taper Angle: positive moves the wall away from the material as it runs
//! away from the start.
//!
//! Thin Extrude of body geometry and along sketch curves (mitcad#4001)
//! leans the walls of its picks too: a body face's walls by the face's
//! boundary edges, walls along body edges by those edges (`edges`), walls
//! along sketch curves by those curves (`curves`); each pick stands for
//! the wall curve (`c1`, `c2`, … of the face's boundary or of the listed
//! edges, the sketch curve itself) whose walls on both sides lean. A
//! profile offset (mitcad#3211) keeps each offset segment named after the
//! curve it comes from, so a pick leans the walls of the offset profile's
//! pieces of that curve.

use serde::{Deserialize, Serialize};

use super::super::curve_loop;
use super::super::{CheckContext, EvalContext, References};
use super::{Extent, ExtrudeDef, Mapper, map_option};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::{Kernel, WallTaper};
use crate::notice::{NoticePlace, placed, said};
use crate::parameters::ParamId;
use crate::profile::ProfileRegion;
use crate::sweeps::PathCurve;
use crate::topo::{EdgeName, FaceName, RoleKey};

/// The walls each side leans (Taper Edges): side one's picks (a
/// symmetric extent's or one through all both ways leans side two's walls
/// by the same picks, mirrored) and a two-sided extent's side two's. None
/// for a side: all its walls by its Taper Angle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaperEdges<P = ParamId> {
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub side1: Option<Vec<TaperEdgeSet<P>>>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub side2: Option<Vec<TaperEdgeSet<P>>>,
}

/// Picked profile edges that lean by one angle: sketch curves of the
/// profiles' sketch (`c3`) or edges of the profile face's body, by the
/// side's Taper Angle, or by `taper` when given.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaperEdgeSet<P = ParamId> {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub curves: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub taper: Option<P>,
}

/// The words of a pick of a sketch curve that bounds no profile any more.
pub(super) const CURVE_GONE: &str = "a selected taper edge is no longer an edge of the profiles; select the edges to lean again, or set Taper Edges to All Edges";
/// The words of a body edge that is not an edge of the face extruded.
pub(super) const EDGE_NOT_OF_FACE: &str =
    "a selected taper edge is not an edge of the face extruded; select edges of its boundary";
/// The words of a side with Selected Edges and no pick.
pub(super) const NO_PICKS: &str =
    "Taper Edges holds no edge: select the profile edges to lean, or set it to All Edges";
/// The words of a body edge that is not one of the edges thin walls
/// follow (mitcad#4001).
pub(super) const EDGE_NOT_FOLLOWED: &str =
    "a selected taper edge is not one of the edges the thin walls follow; select edges among them";
/// The words of one edge picked twice (also under two names).
const TWICE: &str = "a taper edge is selected twice: each edge leans by one angle";

/// Each side's sets as the walls' own curves name their picks (side one's
/// and side two's, as [`ExtrudeDef::taper_sets`] gives them): a Thin
/// Extrude of body geometry's picks of body edges as the curves `c1`,
/// `c2`, … its walls are swept from (mitcad#4001).
pub(super) type TaperPicks = [Option<Vec<TaperEdgeSet>>; 2];

impl<P> TaperEdges<P> {
    // Written by hand: each set's own angle under its side.
    pub(super) fn map_params<Q, E>(&self, f: &mut Mapper<'_, P, Q, E>) -> Result<TaperEdges<Q>, E> {
        Ok(TaperEdges {
            side1: map_sets("side1", &self.side1, f)?,
            side2: map_sets("side2", &self.side2, f)?,
        })
    }
}

/// One side's sets with their angles mapped, under
/// `taper_edges.<side>.sets[<i>].edge_taper` (a second side's "edge taper
/// of side 2").
fn map_sets<P, Q, E>(
    side: &str,
    sets: &Option<Vec<TaperEdgeSet<P>>>,
    f: &mut Mapper<'_, P, Q, E>,
) -> Result<Option<Vec<TaperEdgeSet<Q>>>, E> {
    let Some(sets) = sets else {
        return Ok(None);
    };
    let mut mapped = Vec::with_capacity(sets.len());
    for (i, set) in sets.iter().enumerate() {
        let slot = format!("taper_edges.{side}.sets[{i}].edge_taper");
        mapped.push(TaperEdgeSet {
            curves: set.curves.clone(),
            edges: set.edges.clone(),
            taper: map_option(&slot, &set.taper, &mut *f)?,
        });
    }
    Ok(Some(mapped))
}

impl TaperEdges {
    pub(super) fn add_references(&self, body: Option<BodyUid>, references: &mut References) {
        for set in self.side1.iter().chain(self.side2.iter()).flatten() {
            if !set.edges.is_empty() {
                if let Some(body) = body {
                    references.body(body);
                }
                references.edges(&set.edges);
            }
        }
    }
}

/// Checks Taper Edges: an extrusion of sketch profiles (solid or thin
/// along their boundaries, with or without a profile offset), of a planar
/// body face (solid or thin), or thin walls along sketch curves or body
/// edges (mitcad#4001); sketch curves with sketch profiles or curves,
/// body edges with a face or edges; side two's picks only with two sides;
/// each side with picks, each pick once.
pub(super) fn check(
    def: &ExtrudeDef,
    ctx: &CheckContext<'_>,
    taper_edges: &TaperEdges,
) -> Result<(), String> {
    // What the picks name: sketch curves of the profiles' sketch or of the
    // curves thin walls follow; edges of the face's body or of the edges
    // thin walls follow.
    let sketch = !def.profiles.is_empty() || def.wall_curves().is_some();
    let body = def.profile_face.is_some() || def.wall_edges().is_some();
    if def.surface
        || def.wrap.is_some()
        || def.curves.is_some()
        || !def.profile_curves.is_empty()
        || !(body || sketch)
    {
        return Err("Taper Edges leans the walls of sketch profiles, of a planar body face, or the thin walls along curves or edges; this extrusion has none of them: set Taper Edges to All Edges".to_owned());
    }
    if taper_edges.side2.is_some() && !matches!(def.extent, Extent::TwoSides { .. }) {
        return Err(
            "only an extrusion of two sides has Taper Edges of side 2; a symmetric one leans side 2 as side 1"
                .to_owned(),
        );
    }
    for sets in [&taper_edges.side1, &taper_edges.side2]
        .into_iter()
        .flatten()
    {
        if sets
            .iter()
            .all(|s| s.curves.is_empty() && s.edges.is_empty())
        {
            return Err(NO_PICKS.to_owned());
        }
        let mut curves: Vec<&String> = Vec::new();
        let mut edges: Vec<EdgeName> = Vec::new();
        for set in sets {
            if !set.curves.is_empty() && !sketch {
                return Err(
                    "Taper Edges of a body face or of body edges takes their edges, not sketch curves"
                        .to_owned(),
                );
            }
            if !set.edges.is_empty() && !body {
                return Err(
                    "Taper Edges of sketch profiles or sketch curves takes curves of their sketch, not body edges"
                        .to_owned(),
                );
            }
            for curve in &set.curves {
                if curves.contains(&curve) {
                    return Err(TWICE.to_owned());
                }
                curves.push(curve);
            }
            for edge in &set.edges {
                if edges.contains(edge) {
                    return Err(TWICE.to_owned());
                }
                edges.push(edge.clone());
            }
        }
        if !edges.is_empty() {
            ctx.edges(&edges)?;
        }
    }
    Ok(())
}

impl ExtrudeDef {
    /// The picks of side `k` (0 or 1, as the kernel's sides): side two's
    /// own with two sides, else side one's mirrored. None: all walls.
    pub(super) fn taper_sets(&self, k: usize) -> Option<&[TaperEdgeSet]> {
        let edges = self.taper_edges.as_ref()?;
        let sets = match (k, &self.extent) {
            (0, _) => &edges.side1,
            (_, Extent::TwoSides { .. }) => &edges.side2,
            _ => &edges.side1,
        };
        sets.as_deref()
    }
}

/// Each set's angle: its own, else the side's Taper Angle `shared`.
fn set_angle<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    set: &TaperEdgeSet,
    shared: f64,
) -> Result<f64, String> {
    set.taper.map_or(Ok(shared), |id| ctx.param(id))
}

/// The walls a side with picks of sketch curves leans: each face swept
/// from a piece of a picked curve in `regions` (`side(<segment>)`, a thin
/// wall's `outer(<segment>)` and `inner(<segment>)`; an offset profile's
/// pieces are named after the curves they come from) or a thin wall along
/// a piece of `chains` named so (`outer(<curve>)` and `inner(<curve>)`,
/// mitcad#4001), named after `feature`, by its set's angle. A picked curve
/// that bounds no region and is no piece of a chain fails in words.
pub(super) fn sketch_walls<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    sets: &[TaperEdgeSet],
    regions: &[ProfileRegion],
    chains: &[Vec<PathCurve>],
    feature: FeatureUid,
    shared: f64,
) -> Result<Vec<WallTaper>, String> {
    let mut walls = Vec::new();
    for set in sets {
        let taper = set_angle(ctx, set, shared)?;
        for curve in &set.curves {
            let mut found = false;
            for segment in regions
                .iter()
                .flat_map(|r| &r.loops)
                .flat_map(|l| &l.segments)
            {
                if segment.key.curve.to_string() != *curve {
                    continue;
                }
                found = true;
                for role in ["side", "outer", "inner"] {
                    let face =
                        FaceName::new(feature, role, Some(RoleKey::Segment(segment.key.clone())));
                    walls.push(WallTaper {
                        face: face.to_string(),
                        taper,
                    });
                }
            }
            // The walls on both sides of a chain's piece, named by the
            // piece's name as the geometry kernel names them.
            if chains.iter().flatten().any(|piece| piece.name == *curve) {
                found = true;
                for role in ["outer", "inner"] {
                    walls.push(WallTaper {
                        face: format!("{feature}:{role}({curve})"),
                        taper,
                    });
                }
            }
            if !found {
                return Err(said(
                    CURVE_GONE,
                    format!("curve {curve} bounds none of the extrusion's profiles"),
                ));
            }
        }
    }
    Ok(walls)
}

/// The walls a side of a body face's extrusion leans: the face swept from
/// each picked edge of `body` (found again by its name, as other edge
/// picks are), named after `feature`, by its set's angle. An edge that is
/// gone or not of the face `found_face` fails in words.
pub(super) fn face_walls<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    sets: &[TaperEdgeSet],
    body_uid: BodyUid,
    body: &K::Shape,
    found_face: &FaceName,
    feature: FeatureUid,
    shared: f64,
) -> Result<Vec<WallTaper>, String> {
    let mut walls = Vec::new();
    for set in sets {
        let taper = set_angle(ctx, set, shared)?;
        for stored in &set.edges {
            let edge = ctx.edge_on(body_uid, body, stored)?;
            if !edge
                .faces()
                .iter()
                .any(|f| f.matches(found_face) || found_face.matches(f))
            {
                return Err(placed(
                    EDGE_NOT_OF_FACE,
                    NoticePlace::edge(stored.to_string()),
                    format!("edge {stored} does not bound face {found_face}"),
                ));
            }
            let face = FaceName::new(feature, "side", Some(RoleKey::Edge(Box::new(edge))));
            walls.push(WallTaper {
                face: face.to_string(),
                taper,
            });
        }
    }
    Ok(walls)
}

/// Where the thin walls of body geometry come from (mitcad#4001): a planar
/// face's boundary or edges the walls follow, for [`body_picks`].
pub(super) enum WallSource<'a> {
    /// The face's boundary edges in the order the walls' curves are
    /// numbered (an edge without a name of its own: None).
    Boundary {
        edges: &'a [Option<EdgeName>],
        face: &'a FaceName,
    },
    /// The edges the walls follow as found now, in their listed order.
    Edges(&'a [EdgeName]),
}

/// Each side's picks of a Thin Extrude of body geometry (mitcad#4001):
/// every picked edge of `body` (found again by its name, as other edge
/// picks are) as the curve `c<k>` of the wall swept along the `k`-th edge
/// of `source`, the sets' angles as they are. None without Taper Edges;
/// a pick that is not among the source's edges, or one edge picked twice,
/// fails in words.
pub(super) fn body_picks<K: Kernel>(
    def: &ExtrudeDef,
    ctx: &mut EvalContext<'_, K>,
    body_uid: BodyUid,
    body: &K::Shape,
    source: &WallSource<'_>,
) -> Result<Option<TaperPicks>, String> {
    if def.taper_edges.is_none() {
        return Ok(None);
    }
    let mut picks: TaperPicks = [None, None];
    for (k, slot) in picks.iter_mut().enumerate() {
        let Some(sets) = def.taper_sets(k) else {
            continue;
        };
        let mut taken: Vec<String> = Vec::new();
        let mut mapped = Vec::with_capacity(sets.len());
        for set in sets {
            let mut curves = set.curves.clone();
            for stored in &set.edges {
                let edge = ctx.edge_on(body_uid, body, stored)?;
                let index = match source {
                    WallSource::Boundary { edges, .. } => edges
                        .iter()
                        .position(|e| e.as_ref().is_some_and(|e| same_edge(e, &edge))),
                    WallSource::Edges(edges) => edges.iter().position(|e| same_edge(e, &edge)),
                };
                let Some(index) = index else {
                    return Err(match source {
                        WallSource::Boundary { face, .. } => placed(
                            EDGE_NOT_OF_FACE,
                            NoticePlace::edge(stored.to_string()),
                            format!("edge {stored} does not bound face {face}"),
                        ),
                        WallSource::Edges(_) => placed(
                            EDGE_NOT_FOLLOWED,
                            NoticePlace::edge(stored.to_string()),
                            format!("edge {stored} is not one of the edges the thin walls follow"),
                        ),
                    });
                };
                let curve = curve_loop::boundary_curve(index).curve_name();
                if taken.contains(&curve) {
                    return Err(TWICE.to_owned());
                }
                taken.push(curve.clone());
                curves.push(curve);
            }
            mapped.push(TaperEdgeSet {
                curves,
                edges: Vec::new(),
                taper: set.taper,
            });
        }
        *slot = Some(mapped);
    }
    Ok(Some(picks))
}

/// Whether two names stand for one edge: the same, or between the same
/// faces where one face's name is a piece of the other's.
fn same_edge(a: &EdgeName, b: &EdgeName) -> bool {
    a == b
        || (a.index == b.index
            && a.faces()
                .iter()
                .zip(b.faces())
                .all(|(x, y)| x.matches(y) || y.matches(x)))
}
