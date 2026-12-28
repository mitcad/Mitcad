// SPDX-License-Identifier: MIT
//! Save as Single Body (mitcad#3421): the solids an assembly shows, or
//! those of one of its occurrences, written as a design file of its own
//! whose root holds one body.
//!
//! The body is one base feature's body made of every visible solid body
//! as it is placed now (the evaluated placements at the timeline marker:
//! a pose a motion study kept, joints driven, flexible occurrences as
//! they flex), each placement of a repeated component a solid of its own,
//! in the coordinates of the chosen occurrence (its origin and axes; the
//! design's for the root). The solids are put together as they are, not
//! joined: holes, gaps and solids that do not touch stay as they are, and
//! the body holds several solids where they are apart. Surface and mesh
//! bodies are left out and counted, and a wing that is only its
//! structure's reference is left out where anything else is shown
//! (mitcad#7196); the plan lists both. The new design holds nothing else: no
//! components, joints, motion studies or features of the source, and no
//! link back to it, so later changes of the source leave it as saved.
//! This design does not change.

use std::path::{Path, PathBuf};

use super::wing_structures::REFERENCE_WING;
use super::{DocState, Document, ModelError, invalid};
use crate::exchange::{BodyKind, ImportBody};
use crate::features::{BaseDef, FeatureDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;

/// Why a surface or mesh body is left out, in words.
const NOT_SOLID: &str = "only solid bodies go into the single body";

/// What Save as Single Body would take ([`Document::single_body_plan`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SingleBodyPlan {
    /// The name proposed for the design and its body: the design's (the
    /// root) or the chosen occurrence's component's.
    pub name: String,
    /// The visible solid bodies it takes, a body placed twice counted
    /// twice.
    pub solids: usize,
    /// The visible surface bodies it leaves out.
    pub surfaces: usize,
    /// The visible mesh bodies it leaves out.
    pub meshes: usize,
    /// The bodies left out, each once, with why in words: the wings that are
    /// only references, then the surface and mesh bodies.
    pub left_out: Vec<(BodyUid, &'static str)>,
}

impl SingleBodyPlan {
    fn leave_out(&mut self, body: BodyUid, why: &'static str) {
        if !self.left_out.iter().any(|(uid, _)| *uid == body) {
            self.left_out.push((body, why));
        }
    }
}

/// What [`Document::save_as_single_body`] wrote.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedSingleBody {
    /// The design file written.
    pub path: PathBuf,
    /// What it took and left out; its `name` is the body's.
    pub plan: SingleBodyPlan,
}

/// The visible solids under a path, in its coordinates.
struct Gathered<S> {
    plan: SingleBodyPlan,
    shapes: Vec<S>,
}

impl<K: Kernel> Document<K> {
    /// What Save as Single Body of the occurrence at `path` (from the
    /// root; empty for the root) would take and leave out. Nothing
    /// changes. Refused for a path that is no occurrence path and when it
    /// shows no solid body.
    pub fn single_body_plan(&self, path: &[OccurrenceUid]) -> Result<SingleBodyPlan, ModelError> {
        Ok(self.gather_single_body(path, false)?.plan)
    }

    /// Save as Single Body (mitcad#3421): writes the visible solid bodies
    /// of the occurrence at `path` (from the root; empty for the root) and
    /// of everything inside it, as they are placed now, as a design file
    /// of its own at `file` (single file, version 2) whose root holds one
    /// body of them, in the occurrence's coordinates. Nothing is written
    /// when it shows no solid body. This design does not change. `name`
    /// names the body (the plan's name when None or blank).
    pub fn save_as_single_body(
        &self,
        path: &[OccurrenceUid],
        file: &Path,
        name: Option<&str>,
    ) -> Result<SavedSingleBody, ModelError> {
        let absolute = std::path::absolute(file)
            .map_err(|e| invalid(format!("the file's place could not be found: {e}")))?;
        let mut gathered = self.gather_single_body(path, true)?;
        if let Some(name) = name.map(str::trim).filter(|n| !n.is_empty()) {
            gathered.plan.name = name.to_owned();
        }
        let state = self.single_body_design(&gathered, path)?;
        let text = crate::file::single_file(&state);
        // The process's guard right before the file is replaced
        // (mitcad-cli: a destination open in a running MitCad, mitcad#5703).
        crate::file::check_design_write(&absolute).map_err(invalid)?;
        crate::file::write_atomically(&absolute, text.as_bytes())
            .map_err(|e| invalid(format!("the file could not be written: {e}")))?;
        Ok(SavedSingleBody {
            path: absolute,
            plan: gathered.plan,
        })
    }

    /// The visible bodies under `path` sorted by kind, without a reference
    /// wing where there is anything else (mitcad#7196); with `shapes`, the
    /// solids placed in the occurrence's coordinates.
    fn gather_single_body(
        &self,
        path: &[OccurrenceUid],
        shapes: bool,
    ) -> Result<Gathered<K::Shape>, ModelError> {
        let a = &self.state.assembly;
        // Each occurrence placed in the component of the one before it.
        let mut parent = ComponentUid::ROOT;
        for o in path {
            match a.occurrence(*o) {
                Some(o) if o.parent == parent => parent = o.component,
                _ => {
                    return Err(invalid(
                        "the chosen occurrence is not in the design any more",
                    ));
                }
            }
        }
        let name = match path.last().and_then(|o| a.occurrence(*o)) {
            Some(o) => a.name(o.component),
            None => a.root_name.clone(),
        };
        // The occurrence's origin and axes, as it is placed now.
        let into = crate::assembly::inverse(&self.path_transform(path));
        let mut gathered = Gathered {
            plan: SingleBodyPlan {
                name,
                ..SingleBodyPlan::default()
            },
            shapes: Vec::new(),
        };
        let mut shown = self.instances();
        shown.retain(|i| i.visible && i.path.starts_with(path));
        for wing in self.leave_references(&mut shown) {
            gathered.plan.leave_out(wing, REFERENCE_WING);
        }
        for instance in shown {
            let Some(shape) = self.body_shape(instance.body) else {
                continue;
            };
            let kind = self
                .kernel()
                .body_kind(shape)
                .map_err(|e| invalid(format!("a body could not be read: {e}")))?;
            match kind {
                BodyKind::Solid => gathered.plan.solids += 1,
                BodyKind::Sheet => {
                    gathered.plan.surfaces += 1;
                    gathered.plan.leave_out(instance.body, NOT_SOLID);
                    continue;
                }
                BodyKind::Mesh => {
                    gathered.plan.meshes += 1;
                    gathered.plan.leave_out(instance.body, NOT_SOLID);
                    continue;
                }
                BodyKind::Empty => continue,
            }
            if !shapes {
                continue;
            }
            let placed = into.after(&instance.transform);
            let shape = if placed.is_identity() {
                shape.clone()
            } else {
                self.kernel()
                    .transform_shape(shape, &placed, None)
                    .map_err(|e| invalid(format!("a body could not be placed: {e}")))?
            };
            gathered.shapes.push(shape);
        }
        if gathered.plan.solids == 0 {
            let others = gathered.plan.surfaces + gathered.plan.meshes > 0;
            return Err(invalid(match (path.is_empty(), others) {
                (true, false) => {
                    "the design shows no solid body to save as a single body: show the bodies \
                     to keep first"
                }
                (false, false) => {
                    "the chosen occurrence shows no solid body to save as a single body: show \
                     the bodies to keep first"
                }
                (true, true) => {
                    "the design shows only surface or mesh bodies: only solid bodies go into a \
                     single body"
                }
                (false, true) => {
                    "the chosen occurrence shows only surface or mesh bodies: only solid bodies \
                     go into a single body"
                }
            }));
        }
        Ok(gathered)
    }

    /// The new design: its root holds one base feature with one body of
    /// the gathered solids, in this design's units.
    fn single_body_design(
        &self,
        gathered: &Gathered<K::Shape>,
        path: &[OccurrenceUid],
    ) -> Result<DocState, ModelError> {
        let shape = match gathered.shapes.as_slice() {
            [one] => one.clone(),
            many => self
                .kernel()
                .compound(many)
                .map_err(|e| invalid(format!("the solids could not be put together: {e}")))?,
        };
        let a = &self.state.assembly;
        // Where it came from, as a label only: nothing follows it.
        let source = if path.is_empty() {
            a.root_name.clone()
        } else {
            format!("{} {}", a.root_name, a.path_name(path))
        };
        self.design_of_bodies(
            &[ImportBody {
                name: Some(gathered.plan.name.clone()),
                color: None,
                shape,
                face_colors: Vec::new(),
            }],
            &source,
        )
    }

    /// A new design in this design's units whose root holds one base
    /// feature of `bodies`, each body named as it is here; `source` labels
    /// where they came from.
    #[doc(hidden)]
    pub fn design_of_bodies(
        &self,
        bodies: &[ImportBody<K::Shape>],
        source: &str,
    ) -> Result<DocState, ModelError> {
        let mut design = DocState::default();
        design
            .parameters
            .set_context(self.state.parameters.context())
            .map_err(|e| invalid(e.to_string()))?;
        let def = FeatureDef::<ValueInput>::Base(BaseDef {
            source: Some(source.trim().to_owned()).filter(|s| !s.is_empty()),
            ..BaseDef::new(self.base_bodies(bodies)?)
        });
        let added = design.add_feature_in(&def, None, ComponentUid::ROOT)?;
        for (i, body) in bodies.iter().enumerate() {
            let name = body.name.as_deref().unwrap_or_default().trim();
            if !name.is_empty() {
                let number = u32::try_from(i).expect("a body's number fits");
                design
                    .body_names
                    .insert(BodyUid::new(added.uid, number), name.to_owned());
            }
        }
        Ok(design)
    }
}
