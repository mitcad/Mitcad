// SPDX-License-Identifier: MIT
//! Faces that keep the appearance of the body they came from
//! (mitcad#5759): what a feature with Keep Appearances on (a Combine)
//! records of its result. Faces keep their names through the boolean, so a
//! face of the result whose names are those of a tool's face came from that
//! tool: the feature records, per result body, each such face's names and
//! the tool bodies and tool faces it came from. The document finds the
//! appearance each shows from the record (`document/kept_looks.rs`), live:
//! nothing is written into the bodies' attributes, so a feature edited,
//! suppressed or with the option turned off leaves no stale face
//! appearance.
//!
//! A face whose names the bodies the feature changes carry too (the
//! target's own faces, and a face merged from a target face and a tool
//! face) is no tool's: it keeps the result's look. A face of several tools
//! keeps their look only where they agree (decided by the document, never
//! by the tools' order).

use std::collections::BTreeMap;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use super::{BodyChange, EvalContext};
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::topo::{FaceName, RoleKey};

/// A face of a result body that came from other bodies.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeptFace {
    /// The face's names in the result.
    pub names: Vec<String>,
    /// The bodies the face came from, each once, in the feature's order.
    pub from: Vec<FaceSource>,
}

/// A body a kept face came from, with the names of its face (or faces)
/// that the result's face is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FaceSource {
    pub body: BodyUid,
    pub names: Vec<String>,
}

/// The names that parse as face names.
pub(crate) fn parsed(names: &[String]) -> Vec<FaceName> {
    names
        .iter()
        .filter_map(|n| FaceName::from_str(n).ok())
        .collect()
}

/// Whether two faces' names name the same face or a piece of it.
pub(crate) fn names_meet(a: &[FaceName], b: &[FaceName]) -> bool {
    a.iter()
        .any(|x| b.iter().any(|y| x.matches(y) || y.matches(x)))
}

/// A face's names as text and parsed.
type NamedFace = (Vec<String>, Vec<FaceName>);

/// Each face of a shape: its names as text and parsed.
fn faces_of<K: Kernel>(kernel: &K, shape: &K::Shape) -> Vec<NamedFace> {
    kernel
        .faces(shape)
        .unwrap_or_default()
        .into_iter()
        .map(|face| {
            let parsed = parsed(&face.names);
            (face.names, parsed)
        })
        .collect()
}

/// The bodies a feature's changes set, with their shapes.
pub(crate) fn set_shapes<S>(changes: &[BodyChange<S>]) -> Vec<(BodyUid, &S)> {
    changes
        .iter()
        .filter_map(|change| match change {
            BodyChange::Set(uid, shape) => Some((*uid, shape)),
            BodyChange::Remove(_) => None,
        })
        .collect()
}

/// The faces of `results` that came from `sources` (the tool bodies as the
/// feature used them: moved where they were picked, grown by a clearance),
/// by result body. A face whose names a face of `own` (the bodies the
/// feature changes, before it) carries too is left out. A result body
/// without such faces has no entry.
pub(crate) fn kept_faces<K: Kernel>(
    kernel: &K,
    results: &[(BodyUid, &K::Shape)],
    sources: &[(BodyUid, &K::Shape)],
    own: &[&K::Shape],
) -> BTreeMap<BodyUid, Vec<KeptFace>> {
    let own_names: Vec<FaceName> = own
        .iter()
        .flat_map(|shape| faces_of(kernel, shape))
        .flat_map(|(_, parsed)| parsed)
        .collect();
    let source_faces: Vec<(BodyUid, Vec<NamedFace>)> = sources
        .iter()
        .map(|(body, shape)| (*body, faces_of(kernel, shape)))
        .collect();
    let mut kept = BTreeMap::new();
    for (uid, shape) in results {
        let mut faces = Vec::new();
        for (names, parsed) in faces_of(kernel, shape) {
            if parsed.is_empty() || names_meet(&parsed, &own_names) {
                continue;
            }
            let mut from: Vec<FaceSource> = Vec::new();
            for (body, tool_faces) in &source_faces {
                let found: Vec<&String> = tool_faces
                    .iter()
                    .filter(|(_, tool)| names_meet(&parsed, tool))
                    .flat_map(|(text, _)| text.iter())
                    .collect();
                if found.is_empty() {
                    continue;
                }
                let at = match from.iter().position(|s| s.body == *body) {
                    Some(at) => at,
                    None => {
                        from.push(FaceSource {
                            body: *body,
                            names: Vec::new(),
                        });
                        from.len() - 1
                    }
                };
                for name in found {
                    if !from[at].names.contains(name) {
                        from[at].names.push(name.clone());
                    }
                }
            }
            if !from.is_empty() {
                faces.push(KeptFace { names, from });
            }
        }
        if !faces.is_empty() {
            kept.insert(*uid, faces);
        }
    }
    kept
}

// Keep Appearances of the other tools that make one body of several
// (mitcad#5763): Split Body, Boundary Fill, Stitch, Replace Face, Pocket
// Insert and an extrusion's join of several bodies.

/// Adds `more` to `kept`: a face recorded already keeps its first record.
pub(crate) fn add_kept(
    kept: &mut BTreeMap<BodyUid, Vec<KeptFace>>,
    more: BTreeMap<BodyUid, Vec<KeptFace>>,
) {
    for (uid, faces) in more {
        let list = kept.entry(uid).or_default();
        for face in faces {
            if !list.iter().any(|k| k.names == face.names) {
                list.push(face);
            }
        }
    }
}

/// The shapes, before the feature, of the bodies its changes set that were
/// there before it: what [`kept_faces`] takes as `own`.
pub(crate) fn before_shapes<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    changes: &[BodyChange<K::Shape>],
) -> Vec<K::Shape> {
    let uids: Vec<BodyUid> = changes
        .iter()
        .filter_map(|change| match change {
            BodyChange::Set(uid, _) if ctx.env.bodies.contains_key(uid) => Some(*uid),
            _ => None,
        })
        .collect();
    uids.into_iter()
        .filter_map(|uid| ctx.body(uid).ok())
        .collect()
}

/// What a feature that merges bodies into others records (Stitch, an
/// extrusion's join of several bodies): the faces of the bodies it sets
/// that came from the bodies it removes, read as they were before it. A
/// face of a body it sets keeps that body's look.
pub(crate) fn kept_merged<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    changes: &[BodyChange<K::Shape>],
) -> BTreeMap<BodyUid, Vec<KeptFace>> {
    let removed: Vec<BodyUid> = changes
        .iter()
        .filter_map(|change| match change {
            BodyChange::Remove(uid) if ctx.env.bodies.contains_key(uid) => Some(*uid),
            _ => None,
        })
        .collect();
    if removed.is_empty() {
        return BTreeMap::new();
    }
    let sources: Vec<(BodyUid, K::Shape)> = removed
        .into_iter()
        .filter_map(|uid| ctx.body(uid).ok().map(|shape| (uid, shape)))
        .collect();
    let own = before_shapes(ctx, changes);
    let sources: Vec<(BodyUid, &K::Shape)> = sources.iter().map(|(u, s)| (*u, s)).collect();
    let own: Vec<&K::Shape> = own.iter().collect();
    kept_faces(ctx.kernel, &set_shapes(changes), &sources, &own)
}

/// The faces of `results` the feature named after a face of a source
/// (`<feature>:<role>(<source face>)`: Split Body's cut faces after its
/// tool's faces), each with the source bodies whose faces it is named
/// after.
pub(crate) fn named_after<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    role: &str,
    results: &[(BodyUid, &K::Shape)],
    sources: &[(BodyUid, &K::Shape)],
) -> BTreeMap<BodyUid, Vec<KeptFace>> {
    let source_faces: Vec<(BodyUid, Vec<NamedFace>)> = sources
        .iter()
        .map(|(body, shape)| (*body, faces_of(kernel, shape)))
        .collect();
    let mut kept = BTreeMap::new();
    for (uid, shape) in results {
        let mut faces = Vec::new();
        for (names, parsed) in faces_of(kernel, shape) {
            let keys: Vec<FaceName> = parsed
                .iter()
                .filter(|name| name.feature == feature && name.role == role)
                .filter_map(|name| match &name.key {
                    Some(RoleKey::Face(face)) => Some((**face).clone()),
                    _ => None,
                })
                .collect();
            if keys.is_empty() {
                continue;
            }
            let mut from: Vec<FaceSource> = Vec::new();
            for (body, tool_faces) in &source_faces {
                let mut found: Vec<String> = Vec::new();
                for (text, tool) in tool_faces {
                    if names_meet(&keys, tool) {
                        for name in text {
                            if !found.contains(name) {
                                found.push(name.clone());
                            }
                        }
                    }
                }
                if !found.is_empty() && !from.iter().any(|s| s.body == *body) {
                    from.push(FaceSource {
                        body: *body,
                        names: found,
                    });
                }
            }
            if !from.is_empty() {
                faces.push(KeptFace { names, from });
            }
        }
        if !faces.is_empty() {
            kept.insert(*uid, faces);
        }
    }
    kept
}

/// The faces of `results` the feature made itself with one of `roles`
/// (Replace Face's new face on its target, Pocket Insert's slot swept from
/// the seated part), each recorded as coming from `from`. Nothing when
/// `from` is empty.
pub(crate) fn made_from<K: Kernel>(
    kernel: &K,
    feature: FeatureUid,
    roles: &[&str],
    results: &[(BodyUid, &K::Shape)],
    from: &[FaceSource],
) -> BTreeMap<BodyUid, Vec<KeptFace>> {
    let mut kept = BTreeMap::new();
    if from.is_empty() {
        return kept;
    }
    for (uid, shape) in results {
        let faces: Vec<KeptFace> = faces_of(kernel, shape)
            .into_iter()
            .filter(|(_, parsed)| {
                parsed
                    .iter()
                    .any(|name| name.feature == feature && roles.contains(&name.role.as_str()))
            })
            .map(|(names, _)| KeptFace {
                names,
                from: from.to_vec(),
            })
            .collect();
        if !faces.is_empty() {
            kept.insert(*uid, faces);
        }
    }
    kept
}

/// A body as a face source: the names of the face picked on it, else those
/// of its only face (a surface body of one face), else none (the body's
/// own look).
pub(crate) fn body_source<K: Kernel>(
    kernel: &K,
    body: BodyUid,
    shape: &K::Shape,
    face: Option<&FaceName>,
) -> FaceSource {
    let names = match face {
        Some(face) => faces_of(kernel, shape)
            .into_iter()
            .filter(|(_, parsed)| names_meet(parsed, std::slice::from_ref(face)))
            .flat_map(|(text, _)| text)
            .collect::<Vec<_>>(),
        None => {
            let faces = faces_of(kernel, shape);
            match faces.as_slice() {
                [(text, _)] => text.clone(),
                _ => Vec::new(),
            }
        }
    };
    let names = if names.is_empty() {
        face.map(|f| vec![f.to_string()]).unwrap_or_default()
    } else {
        names
    };
    FaceSource { body, names }
}
