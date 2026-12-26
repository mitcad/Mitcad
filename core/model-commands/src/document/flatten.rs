// SPDX-License-Identifier: MIT
//! The folds of a flat body a Flatten made (mitcad#6260;
//! `features/flatten.rs`): which of the body's edges are folds and to which
//! side, for the bend lines of its DXF ([`Document::flat_folds`]).

use super::Document;
use crate::features::FeatureDef;
use crate::ids::BodyUid;
use crate::kernel::{FlattenFold, Kernel, KernelError};
#[allow(unused_imports)]
use crate::ops::*;
use crate::topo::{EdgeName, FaceName, RoleKey};

/// A face's name without the instances it was copied under
/// (`F9:inst1(F5:flat(...))` is `F5:flat(...)`).
fn uncopied(mut face: &FaceName) -> &FaceName {
    while face.role.starts_with("inst") {
        let Some(RoleKey::Face(inner)) = &face.key else {
            break;
        };
        face = inner;
    }
    face
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait FlattenCommands<K: Kernel> {
    /// The edges of `body` that are folds of a Flatten, each by its name in
    /// the body as it is now, with the angle above 0 where the source's
    /// faces rise towards the side the face `seen` is seen from outside. A
    /// copy or a moved body keeps the folds it was made with; Reverse Normal
    /// of the face turns them over. Empty for every other body.
    fn flat_folds(&self, body: BodyUid, seen: &FaceName) -> Result<Vec<FlattenFold>, KernelError>;
}

impl<K: Kernel> FlattenCommands<K> for Document<K> {
    fn flat_folds(&self, body: BodyUid, seen: &FaceName) -> Result<Vec<FlattenFold>, KernelError> {
        if !self
            .features()
            .any(|f| matches!(f.def, FeatureDef::Flatten(_)))
        {
            return Ok(Vec::new());
        }
        let Some(shape) = self.body_shape(body) else {
            return Ok(Vec::new());
        };
        let turned = self
            .features()
            .filter(|f| match &f.def {
                FeatureDef::ReverseNormal(def) => {
                    def.body == body
                        && (def.faces.is_empty() || def.faces.iter().any(|face| seen.matches(face)))
                        && self.succeeded(f.uid)
                }
                _ => false,
            })
            .count()
            % 2
            == 1;
        let mut folds = Vec::new();
        for info in self.kernel().edges(shape)? {
            let Some(edge) = info.name.and_then(|name| name.parse::<EdgeName>().ok()) else {
                continue;
            };
            let [a, b] = edge.faces();
            let (a, b) = (uncopied(a), uncopied(b));
            if a.feature != b.feature || a.role != "flat" || b.role != "flat" {
                continue;
            }
            let source = EdgeName::new(a.clone(), b.clone());
            let Some(output) = self
                .feature_result(a.feature)
                .and_then(|result| result.output.as_deref())
            else {
                continue;
            };
            let Some(fold) = output
                .extras
                .folds
                .iter()
                .find(|fold| fold.edge.faces() == source.faces())
            else {
                continue;
            };
            folds.push(FlattenFold {
                edge,
                angle: if turned { -fold.angle } else { fold.angle },
            });
        }
        Ok(folds)
    }
}

/// This crate's own part of the methods above.
pub(crate) trait FlattenOps<K: Kernel> {
    /// Whether the feature was evaluated and did not fail.
    fn succeeded(&self, uid: crate::ids::FeatureUid) -> bool;
}

impl<K: Kernel> FlattenOps<K> for Document<K> {
    fn succeeded(&self, uid: crate::ids::FeatureUid) -> bool {
        self.feature_result(uid)
            .and_then(|result| result.output.as_deref())
            .is_some_and(|output| output.result.is_ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_copied_face_reads_as_its_source() {
        let face: FaceName = "F9:inst1(F7:inst0(F5:flat(F1:side0)))".parse().unwrap();
        assert_eq!(uncopied(&face).to_string(), "F5:flat(F1:side0)");
        let own: FaceName = "F5:flat(F9:inst1(F1:side0))".parse().unwrap();
        assert_eq!(uncopied(&own), &own);
    }
}
