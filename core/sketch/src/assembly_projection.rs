// SPDX-License-Identifier: MIT
//! Assembly projections (mitcad#3496): curves projected from the assembly
//! around a design edited in place, with Link to Assembly, that stay linked
//! to that assembly's file although the design is a file of its own.
//!
//! The design must open on its own, so the source is not part of it: the
//! record says where the source is in the assembly (the assembly's file,
//! relative to the design's folder as a link path is; the linked component
//! that stands for the design and the placement of it the design was
//! edited in; the source's placement, body and edge or face by their names
//! in the assembly) and the transform that took it into the design's
//! coordinates. Its entities are fixed reference entities, as an unlinked
//! projection's: they keep their last geometry at every evaluation, and
//! only an explicit update (`update_assembly_projections`, with the curves
//! the assembly gives) moves them to where the source is now, each the
//! fresh curve of its kind most like it, as a linked projection follows its
//! source ([`crate::project::follow_links`]). Their ids stay, so what later
//! features and constraints use stays.
//!
//! Freeze Projection ([`SketchEdit::freeze_projections`]) takes the
//! dependency away, of an assembly projection or of a linked projection
//! of the design's own geometry: the record goes, its entities stay where
//! they are, reference geometry with the Fix constraint.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::Ref;
use super::edit::SketchEdit;
use crate::ids::{BodyUid, ComponentUid, EntityUid};
use crate::occurrence::OccurrencePath;
use crate::topo::TopoName;
use crate::transform::Transform;

/// The names the source's places had in the assembly when the projection
/// was made: a repair to another file checks them, so that the projection
/// is not bound to another assembly's geometry by chance.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssemblyNames {
    /// The placement of the design edited in place (its occurrence path's
    /// names joined by `/`).
    #[serde(default)]
    pub edited: String,
    /// The placement the source is in.
    #[serde(default)]
    pub occurrence: String,
}

/// A projection of the assembly's geometry linked to the assembly's file
/// (see the module documentation).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AssemblyProjection {
    /// The assembly's file, relative to the design's folder when it is in
    /// the design's project, as a link path is recorded.
    pub assembly: String,
    /// The linked component in the assembly that stands for the design.
    pub component: ComponentUid,
    /// The placement of it the design was edited in, from the assembly's
    /// root: the projection is made relative to it.
    pub edited: OccurrencePath,
    /// The placement the source is in, from the assembly's root.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    /// The source's body in the assembly.
    pub body: BodyUid,
    /// The edge or face, by its name in the assembly.
    pub source: TopoName,
    /// A face is projected as its outline seen along the sketch's normal
    /// (as [`crate::Projection::outline`]).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outline: bool,
    /// The occurrences from the design's root to the sketch's component;
    /// empty for a sketch of the root.
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub target: OccurrencePath,
    /// From the source body's coordinates into the design's, as the last
    /// update found it.
    pub transform: Transform,
    #[serde(default)]
    pub names: AssemblyNames,
    /// The entities made from the source, as the projection listed them.
    #[serde(with = "crate::uids_serde")]
    pub entities: Vec<Ref>,
}

impl AssemblyProjection {
    /// A [`crate::Projection`] with this one's entities that follows by
    /// geometry, for [`crate::project::follow_links`] to move them to the
    /// curves an update gives.
    pub fn as_followed(&self) -> crate::Projection {
        crate::Projection {
            source: crate::ProjectionSource::Topo(self.source.clone()),
            body: None,
            entities: self.entities.clone(),
            link: None,
            by_geometry: true,
            section: false,
            chain: Vec::new(),
            after: None,
            outline: self.outline,
            automatic: false,
            boundaries: Vec::new(),
            part: None,
        }
    }
}

/// What [`SketchEdit::freeze_projections`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Frozen {
    /// The entities that no longer follow a source, in the definition's
    /// order.
    pub frozen: Vec<Ref>,
    /// How many linked projections of the design's own geometry went.
    pub linked: usize,
    /// How many assembly projections went.
    pub assembly: usize,
}

impl SketchEdit<'_> {
    /// Leaves out of the assembly projections the entities among `gone`,
    /// and the projections with nothing left (an entity deleted or
    /// converted, mitcad#3496).
    pub(crate) fn forget_in_assembly_projections(&mut self, gone: &BTreeSet<EntityUid>) {
        if self.def.assembly_projections.is_empty() {
            return;
        }
        for projection in &mut self.def.assembly_projections {
            projection.entities.retain(|r| !gone.contains(&r.uid()));
        }
        self.def
            .assembly_projections
            .retain(|p| !p.entities.is_empty());
    }

    /// Freeze Projection (mitcad#3496): every linked projection and
    /// assembly projection that lists one of `entities` no longer follows
    /// its source; all its entities stay where they are now (an edit starts
    /// from the sketch as it evaluated), reference geometry with the Fix
    /// constraint, so the sketch's shape and what uses its curves stay.
    /// Refused when none of them follows a source.
    pub fn freeze_projections(&mut self, entities: &[Ref]) -> Result<Frozen, String> {
        let picked: BTreeSet<EntityUid> = entities.iter().map(|r| r.uid()).collect();
        for r in entities {
            if self.def.entity(r.uid()).is_none() {
                return Err(format!("{r} does not exist"));
            }
        }
        let lists = |refs: &[Ref]| refs.iter().any(|r| picked.contains(&r.uid()));
        let mut out = Frozen::default();
        let mut frozen: BTreeSet<EntityUid> = BTreeSet::new();
        let projections = std::mem::take(&mut self.def.projections);
        for projection in projections {
            if lists(&projection.entities) {
                frozen.extend(projection.entities.iter().map(|r| r.uid()));
                out.linked += 1;
            } else {
                self.def.projections.push(projection);
            }
        }
        let assembly = std::mem::take(&mut self.def.assembly_projections);
        for projection in assembly {
            if lists(&projection.entities) {
                frozen.extend(projection.entities.iter().map(|r| r.uid()));
                out.assembly += 1;
            } else {
                self.def.assembly_projections.push(projection);
            }
        }
        if frozen.is_empty() {
            return Err(
                "nothing to freeze: none of the selected entities follows a source".to_owned(),
            );
        }
        for e in &mut self.def.entities {
            if frozen.contains(&e.id) {
                e.reference = true;
                e.fixed = true;
                out.frozen.push(e.as_ref());
            }
        }
        Ok(out)
    }
}
