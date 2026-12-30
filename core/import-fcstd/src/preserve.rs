// SPDX-License-Identifier: MIT
//! Preserve Parametric History (`FcstdOptions::preserve_history`,
//! mitcad#7372): an object whose definition does not build here, or builds
//! something else than the file's result, stays with that definition at its
//! place in the timeline; no base feature of its stored shape takes its
//! place. The objects after it keep their definitions too, so that
//! repairing the first one brings the chain back.
//!
//! - Of the readings of a definition the one closest to the stored shape
//!   stays, or the first when none builds. After an object that parted the
//!   replay from the file the stored shapes tell the readings apart no
//!   more: the first that builds stays, and the note says so.
//! - A pick is looked for by its geometry as always
//!   ([`Importer::element_names`]), then as the one face or line of the
//!   body the stored one is a part of (what a rounding that failed would
//!   have trimmed; [`Importer::whole_element`]). A pick that is neither
//!   gets a name no geometry has (`FaceName::unresolved`): the feature
//!   fails until it is given another one, and never takes what merely lies
//!   near.
//! - An object no definition is translated for is a suppressed placeholder
//!   with the reason. A plain shape (`Part::Feature`) is no such object: it
//!   is what the file has, and comes in as its stored shape.

use std::collections::{BTreeSet, HashMap, HashSet};

use mitcad_freecad::Object;
use mitcad_import_base::geom::{norm, sub};
use mitcad_import_base::notes::{self, KEPT_DIFFERENT, KEPT_FAILED, KEPT_UNCOMPARED};
use mitcad_import_base::scaffold::substitute;
use mitcad_model::{
    BodyUid, ComponentUid, Curve3, EdgeName, ElementKind, FaceName, FeatureDef, FeatureUid, Kernel,
    ValueInput,
};
use serde_json::Value;

use super::Importer;
use super::elements::{SAME_GEOMETRY, elements, on_curve};
use super::history::{Candidate, Target, result_bodies};
use super::report::{FeatureReport, ObjectOutcome};

/// What the import keeps to preserve the parametric history.
#[derive(Debug, Default)]
pub(super) struct State {
    /// The body an object that does not build yet gives once it does.
    awaited: HashMap<String, BodyUid>,
    /// The bodies that are not the file's any more.
    parted: HashSet<BodyUid>,
    /// The feature that parted the replay from the file last.
    gap: Option<FeatureUid>,
    /// Picks nothing in the design is known to be get names of their own
    /// (the second look for an object's definition).
    pub lost: bool,
    names: u32,
}

/// A definition's readings, or why there are none, and what kind they are.
type Readings = (Result<Vec<Candidate>, String>, &'static str);

/// How a reading of a definition came out.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Tried {
    Failed,
    /// It built, this far from the stored shape.
    Off(f64),
}

/// The types that change the body they work on; a Part object of another
/// type makes a body of its own.
const IN_PLACE: [&str; 3] = ["combine", "fillet", "chamfer"];

impl<K: Kernel> Importer<'_, '_, K> {
    /// A definition's readings by `read`; when it gives none, those with
    /// the picks nothing in the design is known to be as names of their own
    /// (Preserve Parametric History only).
    pub(super) fn readings(&mut self, read: &mut dyn FnMut(&mut Self) -> Readings) -> Readings {
        let (first, kind) = read(self);
        if !self.preserve || first.is_ok() {
            return (first, kind);
        }
        self.kept.lost = true;
        let (again, kind) = read(self);
        self.kept.lost = false;
        (if again.is_ok() { again } else { first }, kind)
    }

    /// The body an object that does not build yet gives once it does.
    pub(super) fn awaited_body(&self, object: &str) -> Option<BodyUid> {
        self.kept
            .awaited
            .get(object)
            .or_else(|| self.replay.bodies.get(object)?.first())
            .copied()
    }

    /// A name no geometry has for a pick that is not in the design; None
    /// for a vertex, which has no such name.
    pub(super) fn lost_name(&mut self, kind: ElementKind, body: BodyUid) -> Option<String> {
        let feature = self.kept.gap.unwrap_or(body.feature);
        let mut face = || {
            self.kept.names += 1;
            FaceName::unresolved(feature, self.kept.names)
        };
        match kind {
            ElementKind::Face => Some(face().to_string()),
            ElementKind::Edge => Some(EdgeName::new(face(), face()).to_string()),
            ElementKind::Vertex => None,
        }
    }

    /// The one face of the bodies holding an object's result that every
    /// point of its stored face lies on, or their one straight edge its
    /// stored edge is a part of; None where none is, or more than one.
    pub(super) fn whole_element(
        &mut self,
        object: &str,
        kind: ElementKind,
        index: usize,
        stored: &[Curve3],
    ) -> Option<(BodyUid, String)> {
        let bodies = self.bodies_of_object(object);
        let points = match kind {
            ElementKind::Face => self.stored_face_points(object, index)?,
            ElementKind::Edge => match stored {
                [Curve3::Line { start, end }] => vec![*start, *end],
                _ => return None,
            },
            ElementKind::Vertex => return None,
        };
        let kernel = self.doc.kernel();
        let mut found: Option<(BodyUid, String)> = None;
        for body in bodies {
            let Some(shape) = self.doc.body_shape(body) else {
                continue;
            };
            for (name, curves) in elements(kernel, shape, kind) {
                let Some(name) = name else {
                    continue;
                };
                let holds = match kind {
                    ElementKind::Edge => matches!(curves.as_slice(), [line @ Curve3::Line { .. }]
                        if points.iter().all(|p| on_curve(line, *p))),
                    _ => name.parse::<FaceName>().is_ok_and(|face| {
                        points.iter().all(|p| {
                            kernel.face_point_normal(shape, &face, *p).is_ok_and(|at| {
                                norm(sub(at.point, *p)) <= SAME_GEOMETRY * (1.0 + norm(*p))
                            })
                        })
                    }),
                };
                if holds && found.replace((body, name)).is_some() {
                    return None;
                }
            }
        }
        found
    }

    /// Points inside a face of an object's stored shape, in its component's
    /// coordinates; None when there are none.
    fn stored_face_points(&mut self, object: &str, index: usize) -> Option<Vec<[f64; 3]>> {
        let place = self.place_of(object, true)?;
        let stored = self.stored_in(object, &place.transform)?;
        let kernel = self.doc.kernel();
        let name = kernel
            .indexed_element(&stored, ElementKind::Face, index)
            .ok()??
            .name?;
        kernel
            .face_points(&stored)
            .ok()?
            .into_iter()
            .find(|f| f.name == name)
            .map(|f| f.points)
            .filter(|points| !points.is_empty())
    }

    /// The bodies are the file's (`parted` false) or not any more.
    pub(super) fn bodies_parted(&mut self, bodies: &[BodyUid], parted: bool) {
        for body in bodies {
            if parted {
                self.kept.parted.insert(*body);
            } else {
                self.kept.parted.remove(body);
            }
        }
    }

    /// Adds a reading's definitions for good, whether they build or not;
    /// suppressed when `suppressed`. Err when the model takes one of them
    /// not at all (then none stays).
    fn keep_defs(
        &mut self,
        candidate: &Candidate,
        label: &str,
        component: ComponentUid,
        suppressed: bool,
    ) -> Result<Vec<FeatureUid>, String> {
        let depth = self.doc.undo_depth();
        let mut uids: Vec<FeatureUid> = Vec::new();
        for (i, def) in candidate.defs.iter().enumerate() {
            let mut def = def.clone();
            self.substitute_regions(&mut def, &uids);
            substitute(&mut def, &uids);
            let suffix = candidate.suffixes.get(i).map_or("", |s| s.as_ref());
            match self.keep_def(&def, &format!("{label}{suffix}"), component, suppressed) {
                Ok(uid) => {
                    let helper = def["type"]
                        .as_str()
                        .is_some_and(|t| t.starts_with("construction_") || t == "sketch");
                    if helper && !suffix.is_empty() {
                        let _ = self.doc.set_feature_visible(uid, false);
                    }
                    uids.push(uid);
                }
                Err(e) => {
                    self.undo_to(depth);
                    return Err(e);
                }
            }
        }
        Ok(uids)
    }

    /// Adds a definition named `label` for good, whether it builds or not.
    pub(super) fn keep_def(
        &mut self,
        def: &Value,
        label: &str,
        component: ComponentUid,
        suppressed: bool,
    ) -> Result<FeatureUid, String> {
        let def: FeatureDef<ValueInput> =
            serde_json::from_value(def.clone()).map_err(|e| format!("definition: {e}"))?;
        let mut add = |name: Option<&str>| {
            if suppressed {
                self.doc
                    .add_import_suppressed(&def, name, "", Some(component))
            } else {
                self.doc.add_feature_to(&def, name, Some(component))
            }
        };
        let name = Some(label).filter(|l| !l.trim().is_empty());
        let added = match add(name) {
            Err(e) if name.is_some() && e.to_string().contains("already named") => add(None),
            other => other,
        };
        added.map(|a| a.uid).map_err(|e| e.to_string())
    }

    /// Why a feature does not build, if it does not.
    pub(super) fn feature_error(&self, uid: FeatureUid) -> Option<String> {
        self.doc
            .status(uid)
            .and_then(|s| s.error())
            .map(str::to_owned)
    }

    /// An object none of whose readings gives its stored shape: `tried` is
    /// how each came out and `why` what went wrong. It stays with a
    /// definition, or as a placeholder when it has none. The report and the
    /// bodies holding the result, as [`Importer::replay_object`] gives them.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn keep_object(
        &mut self,
        object: &Object,
        target: &Target,
        candidates: &[Candidate],
        tried: &[Tried],
        mitcad_type: &str,
        why: &str,
        mut report: FeatureReport,
    ) -> (FeatureReport, Vec<BodyUid>) {
        let component = target.place.component;
        let suppressed = object.bool("Suppressed") == Some(true);
        let parted = target.current.iter().any(|b| self.kept.parted.contains(b));
        // A definition that fails on the bodies whose shape the file kept
        // for the object changes nothing: it is not needed for the rest.
        let idle = !suppressed && !parted && self.unchanged(object, &target.current, &target.place);
        let aside = if suppressed {
            Some("suppressed in FreeCAD")
        } else if idle {
            Some("FreeCAD's result is the shape before it (it changes nothing)")
        } else {
            None
        };
        let before: BTreeSet<BodyUid> = self.component_bodies(component).into_iter().collect();
        let reading = chosen(tried, parted).filter(|k| *k < candidates.len());
        let kept = match reading {
            Some(k) => self
                .keep_defs(&candidates[k], object.label(), component, aside.is_some())
                .map(|uids| (k, uids)),
            None => Err(why.to_owned()),
        };
        let (k, uids) = match kept {
            Ok(kept) => kept,
            Err(why) => {
                let note = match aside {
                    Some(aside) => format!("{aside}; not replayed: {why}"),
                    None => format!("not replayed: {why}"),
                };
                return self.placeholder(object, target, report, note, aside.is_none());
            }
        };
        let candidate = &candidates[k];
        let main = uids.get(candidate.main()).copied();
        report.features = uids.iter().map(ToString::to_string).collect();
        report.mitcad = candidate.mitcad_type(mitcad_type);
        self.adopt_properties(&object.name, &uids);
        let error = uids.iter().find_map(|uid| self.feature_error(*uid));
        let bodies = match (&aside, &error) {
            (Some(aside), _) => {
                report.outcome = if suppressed {
                    ObjectOutcome::Partial
                } else {
                    ObjectOutcome::Skipped
                };
                report.notes.push(format!(
                    "{aside}; kept suppressed with its definition: {why}"
                ));
                target.current.clone()
            }
            (None, Some(error)) => {
                report.outcome = ObjectOutcome::Failed;
                report.notes.push(format!("{KEPT_FAILED}: {error}"));
                self.awaited_result(object, target, &report.mitcad, main)
            }
            (None, None) => {
                report.outcome = ObjectOutcome::Partial;
                report.notes.push(if parted {
                    KEPT_UNCOMPARED.to_owned()
                } else {
                    format!("{KEPT_DIFFERENT}: {why}")
                });
                result_bodies(&target.current, &before, &self.component_bodies(component))
            }
        };
        report.notes.extend(candidate.notes.iter().cloned());
        if candidates.len() > 1 {
            report.notes.push(format!(
                "reading {} of {} of FreeCAD's definition",
                k + 1,
                candidates.len()
            ));
        }
        if let Some(main) = main {
            self.replay.main.insert(object.name.clone(), main);
        }
        self.replay
            .features
            .insert(object.name.clone(), uids.clone());
        // Patterns and mirrors copy it, also while it does not build.
        self.replay.parametric.insert(object.name.clone());
        if aside.is_none() {
            self.kept.gap = main.or(uids.last().copied());
            self.bodies_parted(&bodies, true);
        }
        self.record(&object.name, &bodies);
        (report, bodies)
    }

    /// The bodies that hold the result of an object that does not build
    /// yet: those it works on, or the one it is to make.
    fn awaited_result(
        &mut self,
        object: &Object,
        target: &Target,
        mitcad: &str,
        main: Option<FeatureUid>,
    ) -> Vec<BodyUid> {
        let bodies = if target.body.is_some() && !target.current.is_empty() {
            target.current.clone()
        } else if IN_PLACE.contains(&mitcad) && !target.current.is_empty() {
            vec![target.current[0]]
        } else {
            main.map(|uid| BodyUid::new(uid, 0)).into_iter().collect()
        };
        if let Some(first) = bodies.first() {
            self.kept.awaited.insert(object.name.clone(), *first);
        }
        bodies
    }

    /// An object no definition is kept of: a suppressed placeholder with
    /// its name and the reason; `parts` when its result is missing from the
    /// bodies from here on.
    fn placeholder(
        &mut self,
        object: &Object,
        target: &Target,
        mut report: FeatureReport,
        note: String,
        parts: bool,
    ) -> (FeatureReport, Vec<BodyUid>) {
        report.outcome = ObjectOutcome::Skipped;
        if let Some(uid) = self.add_placeholder(object, target.place.component, &note)
            && parts
        {
            self.kept.gap = Some(uid);
        }
        report.notes.push(note);
        let current = target.current.clone();
        if parts {
            self.bodies_parted(&current, true);
        }
        // A Part object's operands stay bodies of their own.
        if target.body.is_some() {
            self.record(&object.name, &current);
        }
        (report, current)
    }

    /// A suppressed placeholder for an object, with why it has no
    /// definition here.
    pub(super) fn add_placeholder(
        &mut self,
        object: &Object,
        component: ComponentUid,
        note: &str,
    ) -> Option<FeatureUid> {
        self.doc
            .add_import_placeholder(
                Some(object.label()),
                &object.type_name,
                &notes::sentence(note),
                Some(component),
            )
            .ok()
            .map(|added| added.uid)
    }
}

/// The reading to keep of those tried: the one closest to the stored
/// shape, or, where the stored shape tells nothing (`parted`), the first
/// that builds; else the first. None when none was tried.
fn chosen(tried: &[Tried], parted: bool) -> Option<usize> {
    let built = tried.iter().enumerate().filter_map(|(k, t)| match t {
        Tried::Off(distance) => Some((k, *distance)),
        Tried::Failed => None,
    });
    let best = if parted {
        built.map(|(k, _)| k).next()
    } else {
        built.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(k, _)| k)
    };
    best.or((!tried.is_empty()).then_some(0))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// (mitcad#7372) The closest reading stays; the first that builds where
    /// the stored shape is no measure; a failing one only when all fail.
    #[test]
    fn the_reading_to_keep() {
        use Tried::{Failed, Off};
        let tried = [Failed, Off(0.5), Off(0.1)];
        assert_eq!(chosen(&tried, false), Some(2));
        assert_eq!(chosen(&tried, true), Some(1));
        assert_eq!(chosen(&[Failed, Failed], false), Some(0));
        assert_eq!(chosen(&[], false), None);
    }
}
