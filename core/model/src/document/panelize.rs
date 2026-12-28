// SPDX-License-Identifier: MIT
//! Panelize's panels in the document (mitcad#2005, `features/panelize.rs`):
//! what the feature itself cannot do, since it only makes shapes.
//!
//! - **Materials.** A panel takes the body's material and appearance when
//!   the Panelize is added or edited (each panel that has none of its own
//!   yet); with Result Components also the default material of the body's
//!   component, which the panel's own component would not give it. A body
//!   that is a loose piece of another (mitcad#7514) has the looks of the
//!   body it was split from until it gets its own, and so have its panels.
//! - **Components.** With Result Components each panel gets a
//!   `component_from_bodies` feature right after the Panelize, which moves
//!   it into a component of its own; an edit adds those of new faces and
//!   removes those of faces gone, or all of them with Result Bodies
//!   (refused while such a component holds features, occurrences or
//!   drawings of its own). All in the command's one undo step.
//! - **Names.** After the recompute, a panel without a name is named by its
//!   face's outward normal ([`panel_name`]: Left, Right, Front, Back,
//!   Bottom, Top, else `Panel <n>`), unique among its component's bodies,
//!   and the component made for it takes the same name; a sheet part's by
//!   its sheet's front.
//! - **Sheet rules** (mitcad#3337). With Sheet Parts a Panelize gets a
//!   `sheet_rules` feature right before it (its `rules`), whose thickness
//!   is the Panelize's own thickness parameter and whose process the
//!   material decides; an edit that leaves `rules` out keeps them, one
//!   that turns Sheet Parts off removes them unless another feature uses
//!   them, and so does deleting the Panelize (mitcad#3471,
//!   [`DocState::panel_rules_going`]).

use std::collections::BTreeSet;
use std::sync::Arc;

use super::bodies::BodyAttributes;
use super::{DocState, Document, ModelError, invalid};
use crate::features::panelize::{PIECE_BASE, panel_body, panel_name};
use crate::features::sheet::{Allowance, Relief, ReliefKind};
use crate::features::{
    ComponentFromBodiesDef, FeatureDef, FeatureEntry, PanelResult, SheetRulesDef, ValueInput,
};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::parameters::ParamId;
use crate::sheet::{SheetDomainRef, SheetEmbedding, SheetReferenceSide};

/// The outward normal of a Panelize's sheet part's front (mitcad#3337):
/// its panel's chart is on the face, the material behind it.
fn sheet_front_normal<S>(
    result: &crate::recompute::Recomputed<S>,
    body: BodyUid,
    panelize: FeatureUid,
) -> Option<[f64; 3]> {
    let state = &result.sheets.get(&body)?.value;
    state
        .charts
        .iter()
        .find_map(|chart| match (&chart.domain, &chart.embedding) {
            (
                SheetDomainRef::Panel(id),
                SheetEmbedding::Plane {
                    front_frame,
                    front_to_back_sign,
                },
            ) if id.feature == panelize => {
                let n = front_frame.normal();
                let away = -front_to_back_sign.sign();
                Some([n[0] * away, n[1] * away, n[2] * away])
            }
            _ => None,
        })
}

/// The `component_from_bodies` features that move one panel of `panelize`
/// each, with that panel.
fn panel_makers(state: &DocState, panelize: FeatureUid) -> Vec<(FeatureUid, BodyUid)> {
    state
        .features
        .iter()
        .filter_map(|f| match &f.def {
            FeatureDef::ComponentFromBodies(c)
                if c.bodies.len() == 1 && c.bodies[0].feature == panelize =>
            {
                Some((f.uid, c.bodies[0]))
            }
            _ => None,
        })
        .collect()
}

impl DocState {
    /// Keeps a Panelize's panels in step with its definition after it was
    /// added or edited (see the module docs); nothing for other features.
    /// `old`: its definition before an edit.
    pub(crate) fn sync_panels(
        &mut self,
        uid: FeatureUid,
        old: Option<&FeatureDef>,
    ) -> Result<(), ModelError> {
        if !matches!(
            self.entry(uid).map(|e| &e.def),
            Some(FeatureDef::Panelize(_))
        ) {
            return Ok(());
        }
        self.sync_panel_rules(uid, old)?;
        let Some(entry) = self.entry(uid) else {
            return Ok(());
        };
        let FeatureDef::Panelize(def) = &entry.def else {
            return Ok(());
        };
        let count = def.faces.len();
        let components = def.result == PanelResult::Components;
        let source = def.body;
        let component = entry.component;
        // Bodies of faces no longer there lose their names and looks; the
        // loose pieces left of the body keep theirs (mitcad#7514).
        let gone =
            |b: &BodyUid| b.feature == uid && b.index < PIECE_BASE && b.index as usize >= count;
        self.body_names.retain(|b, _| !gone(b));
        self.body_attributes.retain(|b, _| !gone(b));
        self.take_source_looks(uid, count, source, component, components);
        // The components of panels that should have none go.
        let makers = panel_makers(self, uid);
        let mut removed = BTreeSet::new();
        for (maker, body) in &makers {
            if components && (body.index as usize) < count {
                continue;
            }
            if let Some(made) = self.assembly.created_by(*maker)
                && (self.features.iter().any(|f| f.component == made)
                    || self.assembly.children(made).next().is_some()
                    || self.has_drawings(made))
            {
                return Err(invalid(format!(
                    "{} has features, occurrences or drawings of its own; delete them first, \
                     or keep Result Components",
                    self.assembly.name(made)
                )));
            }
            removed.insert(*maker);
        }
        if !removed.is_empty() {
            self.remove_features(&removed);
        }
        if !components {
            return Ok(());
        }
        // A component for each panel that has none yet, right after the
        // Panelize.
        for index in 0..count {
            let panel = panel_body(uid, index);
            if makers
                .iter()
                .any(|(m, b)| *b == panel && !removed.contains(m))
            {
                continue;
            }
            // After the Panelize and the components already made for it.
            let position = panel_makers(self, uid)
                .iter()
                .filter_map(|(m, _)| self.position(*m))
                .chain(self.position(uid))
                .max()
                .expect("exists");
            let marker = self.marker;
            self.marker = position + 1;
            let def =
                FeatureDef::<ValueInput>::ComponentFromBodies(ComponentFromBodiesDef::new(vec![
                    panel,
                ]));
            let added = self.add_feature_in(&def, None, component);
            self.marker = match &added {
                Ok(_) if marker > position => marker + 1,
                _ => marker,
            };
            let added = added?;
            // Named after its panel when the panel has a name already (an
            // edit from Result Bodies); else after the recompute names it.
            if let Some(name) = self.body_names.get(&panel).cloned()
                && let Some(made) = self.assembly.created_by(added.uid)
            {
                let free = self.free_component_name(&name);
                if let Some(c) = self.assembly.component_mut(made) {
                    c.name = free;
                }
            }
        }
        Ok(())
    }

    /// A Panelize's sheet rules in step with its Sheet Parts (mitcad#3337,
    /// see the module docs): rules of their own right before it when it
    /// has none, their thickness its thickness; gone with Sheet Parts off
    /// unless another feature uses them.
    fn sync_panel_rules(
        &mut self,
        uid: FeatureUid,
        old: Option<&FeatureDef>,
    ) -> Result<(), ModelError> {
        let Some(entry) = self.entry(uid) else {
            return Ok(());
        };
        let FeatureDef::Panelize(def) = &entry.def else {
            return Ok(());
        };
        let (wanted, given, thickness, component) =
            (def.sheet_parts, def.rules, def.thickness, entry.component);
        // The rules it names, or those it had before an edit that left
        // them out (the panel gives no rules).
        let earlier = match old {
            Some(FeatureDef::Panelize(old)) => old.rules,
            _ => None,
        };
        let had = given.or(earlier).filter(|rules| {
            self.entry(*rules)
                .is_some_and(|e| matches!(e.def, FeatureDef::SheetRules(_)))
        });
        if !wanted {
            if given.is_some() {
                self.set_panel_rules(uid, None);
            }
            if let Some(rules) = had
                && !self.uses_rules(rules, &BTreeSet::from([uid]))
            {
                self.remove_features(&BTreeSet::from([rules]));
            }
            return Ok(());
        }
        let rules = match had {
            Some(rules) => rules,
            None => self.add_panel_rules(uid, component, thickness)?,
        };
        if given != Some(rules) {
            self.set_panel_rules(uid, Some(rules));
        }
        // The rules' thickness is the Panelize's: the same parameter.
        if let Some(position) = self.position(rules)
            && let FeatureDef::SheetRules(def) = &self.features[position].def
            && def.thickness != thickness
        {
            let mut def = def.clone();
            def.thickness = thickness;
            let entry = FeatureEntry {
                def: FeatureDef::SheetRules(def),
                ..(*self.features[position]).clone()
            };
            self.features[position] = Arc::new(entry);
            self.release_params(rules);
        }
        Ok(())
    }

    /// Whether a feature other than `rules` and those of `besides` uses
    /// `rules`.
    fn uses_rules(&self, rules: FeatureUid, besides: &BTreeSet<FeatureUid>) -> bool {
        self.features.iter().any(|f| {
            f.uid != rules
                && !besides.contains(&f.uid)
                && f.def.info().references().features.contains(&rules)
        })
    }

    /// The sheet rules that go when the features of `removed` are deleted
    /// (mitcad#3471): those the Panelizes among them name, unless a
    /// feature that stays uses them, as turning Sheet Parts off removes
    /// them (`sync_panel_rules`).
    pub(crate) fn panel_rules_going(&self, removed: &BTreeSet<FeatureUid>) -> BTreeSet<FeatureUid> {
        self.features
            .iter()
            .filter(|f| removed.contains(&f.uid))
            .filter_map(|f| match &f.def {
                FeatureDef::Panelize(def) => def.rules,
                _ => None,
            })
            .filter(|rules| {
                !removed.contains(rules)
                    && self
                        .entry(*rules)
                        .is_some_and(|e| matches!(e.def, FeatureDef::SheetRules(_)))
                    && !self.uses_rules(*rules, removed)
            })
            .collect()
    }

    /// Sets the sheet rules a Panelize names.
    fn set_panel_rules(&mut self, uid: FeatureUid, rules: Option<FeatureUid>) {
        let Some(position) = self.position(uid) else {
            return;
        };
        let FeatureDef::Panelize(def) = &self.features[position].def else {
            return;
        };
        let mut def = def.clone();
        def.rules = rules;
        let entry = FeatureEntry {
            def: FeatureDef::Panelize(def),
            ..(*self.features[position]).clone()
        };
        self.features[position] = Arc::new(entry);
    }

    /// Adds the sheet rules of a Panelize's sheet parts right before it,
    /// in its component: its thickness parameter, the process left to the
    /// material (laser-cut sheet for wood and plastics), the defaults of
    /// new rules otherwise. Their uid.
    fn add_panel_rules(
        &mut self,
        uid: FeatureUid,
        component: ComponentUid,
        thickness: ParamId,
    ) -> Result<FeatureUid, ModelError> {
        let position = self.position(uid).expect("exists");
        let length = |value: f64| ValueInput::Number(value);
        let def = FeatureDef::<ValueInput>::SheetRules(SheetRulesDef {
            thickness: ValueInput::Name(self.parameters.name(thickness)),
            bend_radius: length(1.0),
            allowance: Allowance::KFactor {
                k: ValueInput::Number(0.44),
            },
            reference_side: SheetReferenceSide::Front,
            bend_relief: Relief {
                kind: ReliefKind::Round,
                width: length(1.0),
                depth: length(2.0),
            },
            corner_relief: Relief {
                kind: ReliefKind::Round,
                width: length(1.0),
                depth: length(2.0),
            },
            process: None,
            kerf: None,
            flute: None,
            standard_box: None,
            flange_corner_relief: None,
            origin: None,
            manufacturing: None,
        });
        let marker = self.marker;
        self.marker = position;
        let added = self.add_feature_in(&def, None, component);
        self.marker = match &added {
            Ok(_) if marker > position => marker + 1,
            _ => marker,
        };
        Ok(added?.uid)
    }

    /// The body and the bodies it is a piece of, nearest first, as the
    /// features that split them remember it (mitcad#408): a piece without
    /// looks of its own has those of the body it was split from.
    fn split_chain(&self, body: BodyUid) -> Vec<BodyUid> {
        let mut chain = vec![body];
        let mut at = body;
        while let Some(from) = self
            .split_pieces
            .get(&at.feature)
            .into_iter()
            .flat_map(|groups| groups.iter())
            .find(|g| g.body != at && g.pieces.iter().any(|p| p.body == at))
            .map(|g| g.body)
            .filter(|from| !chain.contains(from))
        {
            chain.push(from);
            at = from;
        }
        chain
    }

    /// The body's material and appearance given to each panel that has no
    /// looks of its own; with Result Components the material its component
    /// gives it too.
    fn take_source_looks(
        &mut self,
        uid: FeatureUid,
        count: usize,
        source: BodyUid,
        component: ComponentUid,
        components: bool,
    ) {
        let chain = self.split_chain(source);
        let looks = || chain.iter().filter_map(|b| self.body_attributes.get(b));
        let mut material = looks().find_map(|a| a.material.clone());
        let appearance = looks().find_map(|a| a.appearance.clone());
        if material.is_none() && components {
            material = self.component_materials.get(&component).cloned();
        }
        if material.is_none() && appearance.is_none() {
            return;
        }
        for index in 0..count {
            let panel = panel_body(uid, index);
            if self.body_attributes.contains_key(&panel) {
                continue;
            }
            self.body_attributes.insert(
                panel,
                BodyAttributes {
                    material: material.clone(),
                    appearance: appearance.clone(),
                    ..BodyAttributes::default()
                },
            );
        }
    }
}

impl<K: Kernel> Document<K> {
    /// Names the panels that have no name yet by their faces' outward
    /// normals, and the components made for them after them (see the
    /// module docs). Run after a recompute, before the default names.
    pub(super) fn name_panels(&mut self) {
        let mut named: Vec<(BodyUid, String)> = Vec::new();
        for entry in &self.state.features {
            let FeatureDef::Panelize(def) = &entry.def else {
                continue;
            };
            for (index, face) in def.faces.iter().enumerate() {
                let body = panel_body(entry.uid, index);
                if self.state.body_names.contains_key(&body) {
                    continue;
                }
                let Some(shape) = self.result.bodies.get(&body) else {
                    continue;
                };
                // A sheet part's face is its sheet's front (mitcad#3337):
                // the outward normal is away from the material.
                let normal = self
                    .kernel
                    .face_plane(&shape.value, face)
                    .ok()
                    .map(|p| p.normal)
                    .or_else(|| sheet_front_normal(&self.result, body, entry.uid));
                named.push((body, panel_name(normal, index)));
            }
        }
        for (body, name) in named {
            let owner = self.result.owners.get(&body).copied();
            let taken: BTreeSet<&String> = self
                .state
                .body_names
                .iter()
                .filter(|(b, _)| self.result.owners.get(b).copied() == owner)
                .map(|(_, n)| n)
                .collect();
            let mut free = name.clone();
            let mut k = 2;
            while taken.contains(&free) {
                free = format!("{name} ({k})");
                k += 1;
            }
            self.state.body_names.insert(body, free.clone());
            // The component made for it, still with its default name.
            let maker = panel_makers(&self.state, body.feature)
                .into_iter()
                .find(|(_, b)| *b == body)
                .map(|(m, _)| m);
            if let Some(made) = maker.and_then(|m| self.state.assembly.created_by(m)) {
                let component = self.state.free_component_name(&free);
                if let Some(c) = self.state.assembly.component_mut(made) {
                    c.name = component;
                }
            }
        }
    }
}
