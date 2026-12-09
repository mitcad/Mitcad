// SPDX-License-Identifier: MIT
//! Projection Link of projected geometry (mitcad#3836, GitHub
//! mitcad/Mitcad#1337): a Project result's link to its source turned off
//! and on again.
//!
//! Off, the projection's record moves from the sketch's `projections` to
//! its `unlinked_projections`: its entities stay where they are, fixed
//! reference geometry as an unlinked projection's (they were that already),
//! and follow nothing, while the record keeps the source, its body and its
//! link, so that it is saved with the design. On, the record moves back:
//! the entities, with their ids and what uses them, follow the same source
//! again at the next evaluation, each the fresh curve of its kind most like
//! it ([`crate::project::follow_links`]).
//!
//! Project with Projection Link off makes such a record too when asked
//! (`sketch.project` with `keep_source`), so that its result can be linked
//! later; one made without it (designs of earlier versions, the model API's
//! default) has no source to link to, and Projection Link on refuses it in
//! words. Only ordinary Project results take part: not Intersect's section
//! curves, the face outline a sketch got when it was made, projections seen
//! in a saved Position, nor projections of an assembly linked to its file,
//! which have commands of their own.

use std::collections::BTreeSet;

use super::Ref;
use super::edit::SketchEdit;
use crate::Projection;
use crate::ids::EntityUid;

/// What [`SketchEdit::set_projection_link`] did.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LinkChange {
    /// The entities of the projections whose link changed, in the order
    /// the projections list them.
    pub entities: Vec<Ref>,
    /// How many projections changed.
    pub projections: usize,
    /// With Projection Link on: the indices in `projections` of those
    /// linked again (the last ones), for the evaluation's word on whether
    /// they found their sources.
    pub relinked: Vec<usize>,
}

/// Whether a projection is an ordinary Project result whose link the user
/// turns off and on: not section curves, an automatic face outline or a
/// projection seen in a saved Position.
pub fn link_switchable(projection: &Projection) -> bool {
    !projection.section
        && !projection.automatic
        && projection
            .link
            .as_ref()
            .is_none_or(|l| l.position.is_none())
}

impl SketchEdit<'_> {
    /// Projection Link (mitcad#3836): with `linked` false every linked
    /// projection that lists one of `entities` keeps its entities where
    /// they are and no longer follows its source, which it remembers;
    /// with `linked` true every such remembered projection follows its
    /// source again. Refused in words when none of them can change: the
    /// geometry has no recorded source, or its link is already as asked.
    pub fn set_projection_link(
        &mut self,
        entities: &[Ref],
        linked: bool,
    ) -> Result<LinkChange, String> {
        for r in entities {
            if self.def.entity(r.uid()).is_none() {
                return Err(format!("{r} does not exist"));
            }
        }
        let picked: BTreeSet<EntityUid> = entities.iter().map(|r| r.uid()).collect();
        let lists = |p: &Projection| p.entities.iter().any(|r| picked.contains(&r.uid()));
        let (from, to) = if linked {
            (
                std::mem::take(&mut self.def.unlinked_projections),
                std::mem::take(&mut self.def.projections),
            )
        } else {
            (
                std::mem::take(&mut self.def.projections),
                std::mem::take(&mut self.def.unlinked_projections),
            )
        };
        let mut stay: Vec<Projection> = Vec::new();
        let mut moved: Vec<Projection> = Vec::new();
        for projection in from {
            if lists(&projection) && link_switchable(&projection) {
                moved.push(projection);
            } else {
                stay.push(projection);
            }
        }
        let mut out = LinkChange {
            projections: moved.len(),
            ..LinkChange::default()
        };
        for projection in &moved {
            out.entities.extend(projection.entities.iter().copied());
        }
        let mut to = to;
        let first = to.len();
        to.extend(moved);
        if linked {
            out.relinked = (first..to.len()).collect();
            self.def.unlinked_projections = stay;
            self.def.projections = to;
        } else {
            self.def.projections = stay;
            self.def.unlinked_projections = to;
        }
        if out.projections == 0 {
            return Err(self.link_refusal(&picked, linked));
        }
        Ok(out)
    }

    /// Why Projection Link changes nothing for the entities `picked`, in
    /// words.
    fn link_refusal(&self, picked: &BTreeSet<EntityUid>, linked: bool) -> String {
        let lists = |p: &Projection| p.entities.iter().any(|r| picked.contains(&r.uid()));
        let in_linked = self.def.projections.iter().any(lists);
        let in_unlinked = self.def.unlinked_projections.iter().any(lists);
        let in_assembly = self
            .def
            .assembly_projections
            .iter()
            .any(|p| p.entities.iter().any(|r| picked.contains(&r.uid())));
        if in_assembly && !in_linked && !in_unlinked {
            return "the selected geometry is linked to the assembly's file: Freeze Projection or \
                    Update Assembly Projections change it"
                .to_owned();
        }
        match (linked, in_linked, in_unlinked) {
            (true, true, false) => "the selected geometry follows its source already".to_owned(),
            (false, false, true) => {
                "the selected geometry does not follow its source already".to_owned()
            }
            (_, true, _) | (_, _, true) => "the link of the selected geometry is not switched \
                 here: section curves, a sketch's face outline and geometry seen in a saved \
                 Position keep theirs"
                .to_owned(),
            _ => "the selected geometry has no recorded source to link to: project its source \
                  again"
                .to_owned(),
        }
    }

    /// Leaves out of the projections with Projection Link off the entities
    /// among `gone`, and the projections with nothing left (an entity
    /// deleted or converted, mitcad#3836).
    pub(crate) fn forget_in_unlinked_projections(&mut self, gone: &BTreeSet<EntityUid>) {
        if self.def.unlinked_projections.is_empty() {
            return;
        }
        for projection in &mut self.def.unlinked_projections {
            projection.entities.retain(|r| !gone.contains(&r.uid()));
            projection.keep_listed_boundaries();
        }
        self.def
            .unlinked_projections
            .retain(|p| !p.entities.is_empty());
    }

    /// The linked projections that lost their last curve in a removal and
    /// keep only points the curves of other linked projections use (a
    /// Project pick taken back whose corner a later pick joined to,
    /// mitcad#3836): each point goes to the first such projection of the
    /// same kind, which follows it with its curve, and the emptied record
    /// goes. `had_curves` says, per projection, whether it listed a curve
    /// before the removal. A projection with a point no other projection's
    /// curve uses keeps its points, as before.
    pub(crate) fn hand_over_shared_points(&mut self, had_curves: &[bool]) {
        let projections = &self.def.projections;
        let alike = |a: &Projection, b: &Projection| {
            b.by_geometry
                && a.section == b.section
                && a.automatic == b.automatic
                && a.link == b.link
                && a.body == b.body
        };
        // The points each projection's listed curves end on or use.
        let used: Vec<BTreeSet<EntityUid>> = projections
            .iter()
            .map(|p| {
                p.entities
                    .iter()
                    .filter(|r| !r.is_point())
                    .filter_map(|r| self.def.entity(r.uid()))
                    .flat_map(|e| e.kind.points())
                    .collect()
            })
            .collect();
        let mut moves: Vec<(usize, Vec<(usize, Ref)>)> = Vec::new();
        for (k, projection) in projections.iter().enumerate() {
            if !had_curves.get(k).copied().unwrap_or(false)
                || projection.entities.is_empty()
                || projection.entities.iter().any(|r| !r.is_point())
            {
                continue;
            }
            let owners: Option<Vec<(usize, Ref)>> = projection
                .entities
                .iter()
                .map(|r| {
                    (0..projections.len())
                        .find(|&j| {
                            j != k
                                && used[j].contains(&r.uid())
                                && alike(projection, &projections[j])
                        })
                        .map(|j| (j, *r))
                })
                .collect();
            if let Some(owners) = owners {
                moves.push((k, owners));
            }
        }
        for (k, owners) in moves {
            for (j, r) in owners {
                if !self.def.projections[j].entities.contains(&r) {
                    self.def.projections[j].entities.push(r);
                }
            }
            self.def.projections[k].entities.clear();
        }
    }
}
