// SPDX-License-Identifier: MIT
//! A profile picked by its curves (`ProfileSel::Curves`) whose loop bounds
//! no profile of the sketch exactly (mitcad#4447): other curves cut the
//! region it was picked as, or a curve of it is gone. The profiles it
//! stands for are found as SolidCraft finds them when it evaluates a
//! feature (its `fallback_loop`, `crates/doc/src/profile_refs.rs`):
//!
//! 1. Every curve of the loop is still drawn and they close a loop on
//!    their own: the profiles inside that loop that one of its curves
//!    bounds, whose union is the region that was picked (an island inside
//!    stays a hole, as it was).
//! 2. Otherwise the profile whose outer loop shares the most of the loop's
//!    curves, at least half of them; a tie goes to the one with the fewest
//!    curves the loop does not have, and a tie left after that is not
//!    guessed.
//!
//! A loop of lines, arcs and circles may name a curve more than once (the
//! pieces a circle was cut into when it was picked): the repeats are one
//! curve. A loop with an offset's curves of lines, arcs and circles takes
//! step 1 only; one with the curve of an offset of a spline, an ellipse or
//! a conic, or another loop that names a curve twice, keeps its exact
//! meaning.
//!
//! A profile picked as the whole faces the sketch projects
//! (`linked_faces`, format 76, mitcad#4893) is found here too
//! ([`linked_faces`]).

use std::collections::BTreeSet;

use mitcad_model::sketch::regions::{Region, RegionCurve, regions};
use mitcad_model::sketch::solve::Solved;
use mitcad_model::sketch::svg::interior_point;
use mitcad_solidcraft::sketch::{CurveKind, FreeformOffset, OffsetChain, Sketch};

use super::sketch::{SketchMade, inside};

/// The sorted, distinct MitCad curve ids of a region's outer loop.
pub(super) fn outer_curves(r: &Region) -> Vec<String> {
    let mut c: Vec<String> = r
        .profile
        .key
        .segments()
        .map(|s| s.curve.to_string())
        .collect();
    c.sort();
    c.dedup();
    c
}

/// Whether the file's curve `id` is a line, an arc or a circle that no
/// offset of a spline, an ellipse or a conic made.
fn is_analytic(s: &Sketch, id: &str) -> bool {
    s.curves.iter().any(|c| {
        c.id == id
            && matches!(
                c.kind,
                CurveKind::Line { .. } | CurveKind::Arc { .. } | CurveKind::Circle { .. }
            )
    }) && !freeform_outputs(s).iter().any(|o| o == id)
}

/// The curves the offsets of one spline, ellipse or conic made.
fn freeform_outputs(s: &Sketch) -> Vec<String> {
    s.freeform_offsets
        .iter()
        .filter_map(|v| FreeformOffset::read(v).ok())
        .map(|o| o.output)
        .collect()
}

/// The profiles (indices into `all`, the sketch's regions) the file's loop
/// `loop_ids` stands for when it bounds none of them exactly; None when
/// nothing plausibly matches.
pub(super) fn fallback(
    made: &SketchMade,
    solved: &Solved,
    all: &[&Region],
    loop_ids: &[String],
) -> Option<Vec<usize>> {
    let s = &made.sketch;
    let analytic = !loop_ids.is_empty() && loop_ids.iter().all(|id| is_analytic(s, id));
    let mut seen = BTreeSet::new();
    let curves: Vec<&str> = loop_ids
        .iter()
        .map(String::as_str)
        .filter(|id| !analytic || seen.insert(*id))
        .collect();
    let stored: BTreeSet<&str> = curves.iter().copied().collect();
    if stored.is_empty() || stored.len() != curves.len() || curves.len() > 512 {
        return None;
    }
    let freeform = freeform_outputs(s);
    if stored.iter().any(|id| freeform.iter().any(|o| o == id)) {
        return None;
    }
    let from_offset = stored.iter().any(|id| {
        s.offsets
            .iter()
            .filter_map(|v| OffsetChain::read(v).ok())
            .any(|o| o.owns_output(id))
    });
    if from_offset && !analytic {
        return None;
    }
    // The loop's curves by MitCad's ids (a curve that did not come in
    // bounds nothing).
    let mut want: Vec<String> = curves
        .iter()
        .filter_map(|id| made.curves.get(*id).cloned())
        .collect();
    want.sort();
    want.dedup();
    let touches = |r: &Region| outer_curves(r).iter().any(|c| want.contains(c));
    // 1. The loop alone still closes: the pieces of the region it bounds.
    let drawn = |id: &str| {
        s.curves
            .iter()
            .any(|c| c.id == id && !c.construction && !c.centerline)
    };
    if want.len() == stored.len() && stored.iter().all(|id| drawn(id)) {
        let alone: Vec<RegionCurve> = solved
            .curves
            .iter()
            .map(|(id, c)| RegionCurve::new(*id, c.clone()))
            .filter(|c| want.contains(&c.uid.to_string()))
            .collect();
        let bounded: Vec<Region> = regions(&alone)
            .into_iter()
            .filter(|r| outer_curves(r) == want)
            .collect();
        if let [region] = bounded.as_slice() {
            let pieces: Vec<usize> = all
                .iter()
                .enumerate()
                .filter(|(_, r)| {
                    touches(r)
                        && interior_point(&r.outline, &r.holes, r.centroid)
                            .is_some_and(|p| inside(&region.outline, p))
                })
                .map(|(i, _)| i)
                .collect();
            if !pieces.is_empty() {
                return Some(pieces);
            }
        }
    }
    if from_offset {
        return None;
    }
    // 2. The profile that shares the most of its curves.
    let count = |r: &Region, shared: bool| {
        outer_curves(r)
            .iter()
            .filter(|c| want.contains(c) == shared)
            .count()
    };
    let best = all.iter().map(|r| count(r, true)).max()?;
    if best == 0 || best.saturating_mul(2) < stored.len() {
        return None;
    }
    let fewest = all
        .iter()
        .filter(|r| count(r, true) == best)
        .map(|r| count(r, false))
        .min()?;
    let mut chosen = all
        .iter()
        .enumerate()
        .filter(|(_, r)| count(r, true) == best && count(r, false) == fewest);
    let (index, _) = chosen.next()?;
    if chosen.next().is_some() {
        return None;
    }
    Some(vec![index])
}

/// The most face projections one selection may name (SolidCraft's
/// `MAX_SELECTIONS` bounds it too).
const MAX_LINKED_FACES: usize = 512;

/// Whether `link` (one of the file's sketch links) projects a model face's
/// outline: `kind` `project` with a `face` source.
fn is_face_link(link: &serde_json::Value) -> bool {
    link.get("kind").and_then(serde_json::Value::as_str) == Some("project")
        && link
            .pointer("/source/type")
            .and_then(serde_json::Value::as_str)
            == Some("face")
}

/// The profiles (indices into `all`, the sketch's regions) of a
/// `linked_faces` selection (format 76, mitcad#4893): every profile inside
/// the faces the sketch's face projections `links` outline, found as
/// SolidCraft finds them (`linked_face_indices` and `linked_face_regions`
/// in its `crates/doc/src/profile_refs.rs`). A projection's curves alone
/// make regions; those inside no other of them are the face, its holes
/// kept. A profile is taken when a point inside it lies inside one of the
/// faces: a curve drawn across a face splits it into profiles that are all
/// taken, as together they are the face.
pub(super) fn linked_faces(
    made: &SketchMade,
    solved: &Solved,
    all: &[&Region],
    links: &[String],
) -> Result<Vec<usize>, String> {
    let distinct: BTreeSet<&String> = links.iter().collect();
    if links.is_empty() || links.len() > MAX_LINKED_FACES || distinct.len() != links.len() {
        return Err(
            "a face profile selection needs a bounded list of different projected faces".to_owned(),
        );
    }
    let s = &made.sketch;
    let mut faces: Vec<Region> = Vec::new();
    for id in links {
        let projects_a_face = s.links.iter().any(|l| {
            l.get("id").and_then(serde_json::Value::as_str) == Some(id.as_str()) && is_face_link(l)
        });
        if !projects_a_face {
            return Err(
                "the sketch has no projection of the face the profile was picked on".to_owned(),
            );
        }
        // The projection's curves by MitCad's ids.
        let mut want: Vec<String> = s
            .curves
            .iter()
            .filter(|c| c.link.as_deref() == Some(id.as_str()))
            .filter_map(|c| made.curves.get(&c.id).cloned())
            .collect();
        want.sort();
        want.dedup();
        if want.is_empty() {
            return Err("the outline of the face the sketch projects did not come in".to_owned());
        }
        let alone: Vec<RegionCurve> = solved
            .curves
            .iter()
            .map(|(id, c)| RegionCurve::new(*id, c.clone()))
            .filter(|c| want.contains(&c.uid.to_string()))
            .collect();
        let found = regions(&alone);
        let outer: Vec<Region> = found
            .iter()
            .enumerate()
            .filter(|(k, r)| {
                interior_point(&r.outline, &r.holes, r.centroid).is_some_and(|p| {
                    !found
                        .iter()
                        .enumerate()
                        .any(|(j, other)| j != *k && inside(&other.outline, p))
                })
            })
            .map(|(_, r)| r.clone())
            .collect();
        if outer.is_empty() {
            return Err("the outline of the face the sketch projects makes no profile".to_owned());
        }
        faces.extend(outer);
    }
    let in_face = |p: [f64; 2]| {
        faces
            .iter()
            .any(|f| inside(&f.outline, p) && !f.holes.iter().any(|h| inside(h, p)))
    };
    let picked: Vec<usize> = all
        .iter()
        .enumerate()
        .filter(|(_, r)| interior_point(&r.outline, &r.holes, r.centroid).is_some_and(in_face))
        .map(|(i, _)| i)
        .collect();
    if picked.is_empty() {
        return Err("no profile of the sketch lies inside the face it projects".to_owned());
    }
    Ok(picked)
}
