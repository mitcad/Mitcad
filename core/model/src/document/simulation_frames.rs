// SPDX-License-Identifier: MIT
//! Supports' and loads' directions in a chosen coordinate system
//! (mitcad#5178; mitcad#1335 section 14, the support and load panels): a
//! support or load may give its vectors and points in a Coordinate System
//! feature's frame or in a component's own axes where an occurrence places
//! it (`StudyFrame`). The study is turned into the design's axes when it
//! is keyed, solved and drawn ([`Document::simulation_study_in_design`]),
//! so a coordinate system moved or turned makes the results out of date
//! and the glyphs follow it. A coordinate system that is gone, or an
//! occurrence path that no longer leads to a component, is refused when
//! the study is edited and named by its check afterwards.

use std::borrow::Cow;

use super::Document;
use crate::ids::ComponentUid;
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::simulation::{SimulationStudy, StudyFrame, load_in_design, support_in_design};
use crate::transform::Transform;

impl<K: Kernel> Document<K> {
    /// Where `frame` is in the design: a transform from its coordinates
    /// into the design's (its axes as the linear part's columns, its origin
    /// as the translation). A Coordinate System feature is placed by its
    /// component's first placement, as an export in it is
    /// ([`Document::export_frame`]); an occurrence's component by the path.
    pub fn simulation_frame(&self, frame: &StudyFrame) -> Result<Transform, String> {
        frame.check()?;
        if let Some(uid) = frame.coordinate_system {
            let into = self.export_frame(uid).map_err(|e| e.to_string())?;
            return Ok(crate::assembly::inverse(&into));
        }
        let path = &frame.occurrence.0;
        path_component(&self.state.assembly, ComponentUid::ROOT, path)?;
        Ok(self.path_transform(path))
    }

    /// `study` with every support's and load's coordinate system resolved
    /// into the design's axes, and every load that points by the design's
    /// geometry pointed there (mitcad#6149), both dropped: the study itself
    /// when none gives one. What cannot be resolved is left as it is (the
    /// check names it, and the solve refuses through the check).
    pub fn simulation_study_in_design<'a>(
        &self,
        study: &'a SimulationStudy,
    ) -> Cow<'a, SimulationStudy> {
        let framed = study.supports.iter().any(|s| s.frame.is_some())
            || study
                .loads
                .iter()
                .any(|l| l.frame.is_some() || l.direction.is_some());
        // The areas and liquids found in the design (mitcad#6151).
        let conditioned = super::simulation_conditions::has_conditions(study);
        // The axes taken from the design's geometry.
        let follows = super::simulation_axes::has_axis_references(study);
        if !framed && !conditioned && !follows {
            return Cow::Borrowed(study);
        }
        let mut placed = study.clone();
        for support in &mut placed.supports {
            if let Some(Ok(placement)) = support.frame.as_ref().map(|f| self.simulation_frame(f)) {
                support.kind = support_in_design(&support.kind, &placement);
                support.frame = None;
            }
        }
        for load in &mut placed.loads {
            if let Some(Ok(placement)) = load.frame.as_ref().map(|f| self.simulation_frame(f)) {
                load.kind = load_in_design(&load.kind, &placement);
                load.frame = None;
            }
        }
        self.place_simulation_axes(&mut placed);
        if conditioned {
            self.apply_simulation_conditions(&mut placed);
        }
        // Then the forces that point by the design's geometry
        // (mitcad#6149).
        self.point_simulation_loads(&mut placed);
        Cow::Owned(placed)
    }

    /// Each support's and load's coordinate system that cannot be resolved,
    /// in words (`support Wall: ...`).
    pub(super) fn simulation_frame_problems(&self, study: &SimulationStudy) -> Vec<String> {
        let supports = study
            .supports
            .iter()
            .filter_map(|s| s.frame.as_ref().map(|f| (format!("support {}", s.name), f)));
        let loads = study
            .loads
            .iter()
            .filter_map(|l| l.frame.as_ref().map(|f| (format!("load {}", l.name), f)));
        supports
            .chain(loads)
            .filter_map(|(what, frame)| {
                self.simulation_frame(frame)
                    .err()
                    .map(|why| format!("{what}: its coordinate system: {why}"))
            })
            .collect()
    }
}
