// SPDX-License-Identifier: MIT
//! Preserve Parametric History (`SolidcraftOptions::preserve_history`,
//! mitcad#7372): a feature that has a counterpart here but does not build
//! stays active with its definition and its error, and so do the features
//! that depend on it. The file keeps no bodies, so there is nothing to
//! compare with and nothing to bring in instead.
//!
//! A feature is mapped as always first. When that fails it is mapped once
//! more, keeping: a definition that does not evaluate stays
//! ([`Importer::add`]), the body a feature that failed before is to make
//! is known by its name ([`Importer::body`]), and a pick no face or edge
//! lies at gets a name no geometry has (`FaceName::unresolved`), so that
//! the feature waits for another pick. What still cannot be mapped is a
//! placeholder with the reason, as always.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use mitcad_model::{BodyUid, ComponentUid, EdgeName, FaceName, FeatureUid, Kernel};
use serde_json::Value;

use super::Importer;

/// What the import keeps to preserve the parametric history.
#[derive(Debug, Default)]
pub(crate) struct State {
    /// The option is on.
    pub on: bool,
    /// The second mapping of a feature: what fails stays.
    pub keeping: Cell<bool>,
    /// The errors of the definitions kept for the feature being mapped.
    pub errors: RefCell<Vec<String>>,
    /// The bodies features that do not build yet are to make, by the
    /// file's names.
    awaited: BTreeMap<String, BodyUid>,
    /// The feature that did not build last, and the body it works on or is
    /// to make.
    gap: Option<(FeatureUid, Option<BodyUid>)>,
    /// Picks given names of their own.
    lost: Cell<u32>,
}

impl State {
    pub fn new(on: bool) -> Self {
        Self {
            on,
            ..Self::default()
        }
    }

    /// The body of that name a feature that does not build yet is to make.
    pub fn awaited(&self, name: &str) -> Option<BodyUid> {
        self.keeping
            .get()
            .then(|| self.awaited.get(name).copied())?
    }

    /// Forgets what features taken back were to make.
    pub fn forget_undone(&mut self, there: impl Fn(FeatureUid) -> bool) {
        self.awaited.retain(|_, body| there(body.feature));
        self.gap = self.gap.filter(|(uid, _)| there(*uid));
    }

    /// The picks given names of their own so far.
    pub fn lost(&self) -> u32 {
        self.lost.get()
    }
}

/// The first body a definition names at its top level.
fn first_body(def: &Value) -> Option<BodyUid> {
    let body = |v: &Value| v.as_str().and_then(|s| s.parse::<BodyUid>().ok());
    def.as_object()?.values().find_map(|v| match v {
        Value::Array(items) => items.iter().find_map(body),
        other => body(other),
    })
}

/// Whether a definition makes a body of its own.
fn makes_a_body(def: &Value) -> bool {
    let kind = def.get("type").and_then(Value::as_str).unwrap_or_default();
    match def.get("operation").and_then(Value::as_str) {
        Some(operation) => operation == "new_body",
        None => {
            kind != "sketch"
                && !kind.starts_with("construction_")
                && !kind.ends_with("joint")
                && first_body(def).is_none()
        }
    }
}

impl<K: Kernel> Importer<'_, '_, K> {
    /// A definition that does not build was kept as `uid`: the features
    /// after it find the body it is to make by its name.
    pub(crate) fn keep_failed(&mut self, def: &Value, uid: FeatureUid, error: String) {
        self.keep.errors.borrow_mut().push(error);
        let mut body = first_body(def);
        if makes_a_body(def) {
            let made = BodyUid::new(uid, 0);
            if let Some(f) = self.current_file_feature(uid) {
                let name = self.new_body_name(&f, 0);
                self.keep.awaited.insert(name, made);
                self.feature_bodies.entry(f.id).or_default().push(made);
            }
            body = Some(made);
        }
        self.keep.gap = Some((uid, body));
    }

    /// The body and the name of its own for a pick that is on no face
    /// (`edge`: on no edge): on the body the file names, else on the one
    /// the feature that failed last works on, else on the component's only
    /// one. None when the feature is not being kept, or no body is told.
    pub(crate) fn lost_pick(
        &self,
        component: ComponentUid,
        body: Option<&str>,
        edge: bool,
    ) -> Option<(BodyUid, String)> {
        if !self.keep.keeping.get() {
            return None;
        }
        let own = self.component_bodies(component);
        let on = match body.filter(|b| !b.is_empty()) {
            Some(name) => self.body(name).ok()?,
            None => self
                .keep
                .gap
                .and_then(|(_, body)| body)
                .or(match own.as_slice() {
                    [only] => Some(*only),
                    _ => None,
                })?,
        };
        let feature = self.keep.gap.map_or(on.feature, |(uid, _)| uid);
        let face = || {
            let n = self.keep.lost.get() + 1;
            self.keep.lost.set(n);
            FaceName::unresolved(feature, n)
        };
        let name = if edge {
            EdgeName::new(face(), face()).to_string()
        } else {
            face().to_string()
        };
        Some((on, name))
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    /// (mitcad#7372) Which definitions are awaited to make a body.
    #[test]
    fn what_makes_a_body() {
        for (def, makes) in [
            (json!({"type": "extrude", "operation": "new_body"}), true),
            (
                json!({"type": "extrude", "operation": "join", "targets": ["F2.b0"]}),
                false,
            ),
            (json!({"type": "fillet", "body": "F2.b0"}), false),
            (json!({"type": "primitive", "shape": {"type": "box"}}), true),
            (json!({"type": "sketch", "plane": "xy"}), false),
        ] {
            assert_eq!(makes_a_body(&def), makes, "{def}");
        }
    }
}
