// SPDX-License-Identifier: MIT
//! Flat Patterns kept in the document (mitcad#208): one derived item per
//! sheet-metal body, saved in the design file. Setting or removing one is an
//! undo step that recomputes nothing; the pattern itself is evaluated from
//! the body's current sheet state at the timeline marker whenever it is
//! asked for, so edits made after it was set are always included. It is not
//! a body: occurrences, body lists and physical properties never see it.

use std::sync::Arc;

use serde_json::{Value, json};

use super::sheet_walls::Picked;
use super::{Added, Document, ModelError, PreviewReport, invalid};
use crate::features::{FeatureDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::kernel::{Curve3, Kernel};
use crate::sheet::bend_order;
use crate::sheet::flat::{self, FlatFailure, FlatPattern, FlatPatternDef};
use crate::sheet::folding::{FoldingPlan, Source};
use crate::sheet::pick::EdgeEnds;
use crate::sheet::process::SheetProcess;
use crate::sheet::{BendId, EdgeChange, FeatureWords, PanelId, SheetDomainRef, SheetReferenceSide};
use crate::topo::TopoName;

/// The last evaluation of each body's Flat Pattern, by its fingerprint. It
/// is separate from modelling results: evaluating a pattern changes no state.
/// Each side the pattern is seen from has its own (the key's `bool`: seen
/// from the back), so that a drawing's flipped Flat Pattern view
/// (mitcad#4696) and the body's own side are both kept.
pub(crate) struct FlatCache<S> {
    kept: std::sync::Mutex<KeptFlats<S>>,
    /// The sheets unfolded so far ([`Document::flat_unfolds`]).
    unfolds: std::sync::atomic::AtomicU64,
}
type KeptFlats<S> = std::collections::BTreeMap<FlatSlot, (u128, FlatOutcome<S>)>;
type FlatSlot = (BodyUid, bool);

impl<S> Default for FlatCache<S> {
    fn default() -> Self {
        Self {
            kept: std::sync::Mutex::new(KeptFlats::new()),
            unfolds: std::sync::atomic::AtomicU64::new(0),
        }
    }
}

#[doc(hidden)]
pub type FlatOutcome<S> = Arc<Result<FlatPattern<S>, FlatFailure>>;
/// The last folding's plan, with its body and what it was made from.
pub(crate) type FoldingCache = std::sync::Mutex<Option<(BodyUid, u128, Arc<FoldingPlan>)>>;

/// A refusal a person reads as `shown`, in words, and agents read as
/// `detail`, with the body's and the features' ids (mitcad#1639, the rule
/// of mitcad#1327).
fn told(shown: String, detail: String) -> ModelError {
    invalid(
        crate::notice::FeatureError::new(shown)
            .with_detail(detail)
            .text(),
    )
}

impl<K: Kernel> Document<K> {
    /// The Flat Pattern settings, by body.
    pub fn flat_pattern_defs(&self) -> &std::collections::BTreeMap<BodyUid, FlatPatternDef> {
        &self.state.flat_patterns
    }

    /// Creates or changes the Flat Pattern of a sheet-metal body. Without a
    /// fixed panel it keeps the current one while that panel's feature gives
    /// the sheet panels, or takes the body's first panel. `face`: the face
    /// picked as the Fixed Face of a lofted flange's or a contour roll's
    /// sheet (mitcad#5792), whose plane the blank is laid in; a fixed panel
    /// given without one drops the face kept, and neither keeps it.
    pub fn set_flat_pattern(
        &mut self,
        body: BodyUid,
        stationary: Option<PanelId>,
        face: Option<String>,
        x_axis: Option<flat::FlatXAxis>,
        reference_side: Option<SheetReferenceSide>,
        shown: Option<bool>,
    ) -> Result<(), ModelError> {
        let keeps_frame =
            FlatPatternDef::keeps_frame(stationary, x_axis, reference_side) && face.is_none();
        let face = match (face, stationary) {
            (Some(face), _) => Some(face),
            (None, Some(_)) => None,
            (None, None) => self
                .state
                .flat_patterns
                .get(&body)
                .and_then(|d| d.face.clone()),
        };
        let old = self.state.flat_patterns.get(&body).cloned();
        let Some(state) = self.last_result().sheets.get(&body) else {
            return Err(self.not_a_sheet(body));
        };
        let panels: Vec<PanelId> = state
            .value
            .charts
            .iter()
            .filter_map(|p| match p.domain {
                SheetDomainRef::Panel(id) => Some(id),
                SheetDomainRef::Bend(_) => None,
            })
            .collect();
        // The current fixed panel is kept while its feature gives the sheet
        // panels; a sheet made again (Convert to Sheet Metal on the body an
        // import's fallback stored, mitcad#3407) takes its first panel, as
        // its Flat Pattern does (`flat::settled`).
        let kept = old
            .as_ref()
            .map(|d| d.stationary)
            .filter(|p| panels.iter().any(|q| q.feature == p.feature));
        let stationary = match stationary.or(kept) {
            Some(panel) => panel,
            None => *panels.iter().min().ok_or_else(|| self.no_panel(body))?,
        };
        if !panels.contains(&stationary) {
            let detail = format!(
                "panel {} slot {} is not a panel of sheet {body}",
                stationary.feature, stationary.slot
            );
            return Err(told(
                match self.flat_body_name(body) {
                    Some(name) => format!("the chosen fixed panel is not a panel of {name}"),
                    None => "the chosen fixed panel is not a panel of this sheet".to_owned(),
                },
                detail,
            ));
        }
        // Any edit but a display choice gives the frame seen from the Seen
        // From side (mitcad#4967); a new item has it.
        let seen_side = match &old {
            Some(old) if keeps_frame => old.seen_side,
            _ => true,
        };
        let def = FlatPatternDef {
            seen_side,
            stationary,
            x_axis: x_axis
                .or(old.as_ref().map(|d| d.x_axis))
                .unwrap_or_default(),
            reference_side: reference_side
                .or(old.as_ref().map(|d| d.reference_side))
                .unwrap_or(SheetReferenceSide::Front),
            shown: shown.or(old.as_ref().map(|d| d.shown)).unwrap_or(false),
            bend_order: old
                .as_ref()
                .map(|d| d.bend_order.clone())
                .unwrap_or_default(),
            face,
        };
        if old.as_ref() == Some(&def) {
            return Ok(());
        }
        let label = match &old {
            // Only the display choice changed (mitcad#210).
            Some(old)
                if FlatPatternDef {
                    shown: def.shown,
                    ..old.clone()
                } == def =>
            {
                if def.shown {
                    "Show Flat Pattern"
                } else {
                    "Show Folded Body"
                }
            }
            Some(_) => "Edit Flat Pattern",
            None => "Create Flat Pattern",
        };
        self.apply_with(|state| {
            state.flat_patterns.insert(body, def);
            Ok((label.to_owned(), (), false))
        })
    }

    pub fn remove_flat_pattern(&mut self, body: BodyUid) -> Result<(), ModelError> {
        if !self.state.flat_patterns.contains_key(&body) {
            let detail = format!("body {body} has no Flat Pattern");
            return Err(told(
                match self.flat_body_name(body) {
                    Some(name) => format!("{name} has no Flat Pattern"),
                    None => "this body has no Flat Pattern".to_owned(),
                },
                detail,
            ));
        }
        self.apply_with(|state| {
            state.flat_patterns.remove(&body);
            Ok(("Delete Flat Pattern".to_owned(), (), false))
        })
    }

    /// The evaluated Flat Pattern of a body at the marker, or why there is
    /// none. Repeated requests reuse the evaluation while nothing it
    /// depends on changed.
    pub fn flat_pattern(&self, body: BodyUid) -> FlatOutcome<K::Shape> {
        let Some(def) = self.state.flat_patterns.get(&body) else {
            return Arc::new(Err(FlatFailure::told(
                "unavailable",
                "this body has no Flat Pattern".to_owned(),
                format!("body {body} has no Flat Pattern"),
            )));
        };
        self.flat_pattern_with(body, def)
    }

    /// A body's Flat Pattern evaluated with these settings, kept as
    /// [`Document::flat_pattern`] keeps its item's (the last one per body,
    /// by everything it is made of). The model is not changed: a drawing
    /// compares the blank with the settings a change gives to the blank it
    /// shows (mitcad#4827, another fixed panel).
    pub fn flat_pattern_with(&self, body: BodyUid, def: &FlatPatternDef) -> FlatOutcome<K::Shape> {
        let (slot, key) = self.flat_key(body, def);
        if let Some(kept) = self.kept_flat(slot, key) {
            return kept;
        }
        let outcome = Arc::new(self.unfold(body, def));
        // A cancelled job's kernel stops inside the unfolding (the
        // Manufacturing Check, mitcad#7292): its failure is no reason of
        // the sheet's.
        if !self.flat_job_cancelled()
            && let Ok(mut kept) = self.flat_cache.kept.lock()
        {
            kept.insert(slot, (key, outcome.clone()));
        }
        outcome
    }

    /// Works out the Flat Pattern of every sheet at the marker that has one
    /// and whose pattern is not kept, so that what reads them next
    /// ([`Document::sheet_bodies_json`]) unfolds nothing (mitcad#6624): the
    /// last part of a command's job, on the job's thread. Returns how many
    /// it worked out. With a monitor the kernel's long operations stop on
    /// its cancel ([`Kernel::interruptible`]); a cancelled job keeps none of
    /// them, neither the one it stopped in nor those before it, and what
    /// reads them next works them out.
    pub fn keep_flat_patterns(&self) -> usize {
        let monitor = self.monitor();
        let cancelled = || monitor.is_some_and(|m| m.is_cancelled());
        let result = self.last_result();
        let mut made = Vec::new();
        for (body, def) in &self.state.flat_patterns {
            if !result.sheets.contains_key(body) || !result.bodies.contains_key(body) {
                continue; // not a sheet here: nobody asks for its pattern
            }
            let (slot, key) = self.flat_key(*body, def);
            if self.kept_flat(slot, key).is_some() {
                continue;
            }
            if cancelled() {
                return 0;
            }
            let outcome = match monitor {
                Some(m) => self.kernel.interruptible(m, || self.unfold(*body, def)),
                None => self.unfold(*body, def),
            };
            // A stopped operation's failure is no reason of the sheet's.
            if cancelled() {
                return 0;
            }
            made.push((slot, (key, Arc::new(outcome))));
        }
        let count = made.len();
        if let Ok(mut kept) = self.flat_cache.kept.lock() {
            kept.extend(made);
        }
        count
    }

    /// How many times a sheet was unfolded for its Flat Pattern so far; a
    /// kept pattern given again is not counted (mitcad#6624).
    pub fn flat_unfolds(&self) -> u64 {
        self.flat_cache
            .unfolds
            .load(std::sync::atomic::Ordering::Relaxed)
    }

    /// Where a Flat Pattern with these settings is kept, and the
    /// fingerprint of everything it is made of.
    fn flat_key(&self, body: BodyUid, def: &FlatPatternDef) -> (FlatSlot, u128) {
        let name = |feature: FeatureUid| self.flat_feature_name(feature);
        let noted = |feature: FeatureUid| self.flat_feature_note(feature);
        let key = flat::fingerprint(self.last_result(), body, def, &name, &noted);
        ((body, def.reference_side == SheetReferenceSide::Back), key)
    }

    fn kept_flat(&self, slot: FlatSlot, key: u128) -> Option<FlatOutcome<K::Shape>> {
        let kept = self.flat_cache.kept.lock().ok()?;
        kept.get(&slot)
            .filter(|(made_of, _)| *made_of == key)
            .map(|(_, outcome)| outcome.clone())
    }

    /// Whether the job that asks was cancelled, and what the kernel answers
    /// it may be cut short.
    fn flat_job_cancelled(&self) -> bool {
        self.monitor().is_some_and(|m| m.is_cancelled())
    }

    /// Unfolds a sheet (counted), keeping nothing.
    fn unfold(
        &self,
        body: BodyUid,
        def: &FlatPatternDef,
    ) -> Result<FlatPattern<K::Shape>, FlatFailure> {
        self.flat_cache
            .unfolds
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let name = |feature: FeatureUid| self.flat_feature_name(feature);
        let noted = |feature: FeatureUid| self.flat_feature_note(feature);
        let edges = |feature: FeatureUid| self.flat_feature_edges(feature);
        let words = FeatureWords {
            name: &name,
            edges: &edges,
            noted: &noted,
        };
        flat::evaluate(&self.kernel, self.last_result(), body, def, &words)
    }

    /// A feature's name as the timeline shows it, for the reason of a
    /// Flat Pattern whose sheet is not valid (mitcad#1636).
    fn flat_feature_name(&self, feature: FeatureUid) -> String {
        self.feature(feature)
            .map_or_else(|| feature.to_string(), |f| f.name.clone())
    }

    /// The note an import left on a feature, for the reason of a Flat
    /// Pattern whose sheet an import's fallback took (mitcad#3560).
    fn flat_feature_note(&self, feature: FeatureUid) -> Option<String> {
        self.state.import_notes.get(&feature).cloned()
    }

    /// What a fillet or chamfer the sheet keeps does to its edges, for the
    /// reason of a Flat Pattern that cannot develop it (mitcad#1942).
    fn flat_feature_edges(&self, feature: FeatureUid) -> EdgeChange {
        self.feature(feature)
            .map_or(EdgeChange::Other, |f| EdgeChange::of(&f.def))
    }

    /// A body as a Flat Pattern's message names it (mitcad#1639): its name
    /// as the Browser shows it; none when it has no name at the marker
    /// (the message then says "this sheet" or "this body", never its id).
    fn flat_body_name(&self, body: BodyUid) -> Option<String> {
        let name = self.body_name(body);
        (name != body.to_string()).then_some(name)
    }

    /// The refusal of a body that is no sheet at the marker.
    fn not_a_sheet(&self, body: BodyUid) -> ModelError {
        let detail = format!("body {body} is not a sheet-metal body at the timeline marker");
        told(
            match self.flat_body_name(body) {
                Some(name) => format!("{name} is not a sheet-metal body at the timeline marker"),
                None => "this body is not a sheet-metal body at the timeline marker".to_owned(),
            },
            detail,
        )
    }

    /// The refusal of a sheet without a panel.
    fn no_panel(&self, body: BodyUid) -> ModelError {
        let detail = format!("sheet {body} has no panel");
        told(
            match self.flat_body_name(body) {
                Some(name) => format!("{name} has no panel"),
                None => "this sheet has no panel".to_owned(),
            },
            detail,
        )
    }

    /// Why a body's Flat Pattern cannot be exported, as a person reads it
    /// (mitcad#1639): the body by its name, the reasons in words; one
    /// whole message per status. Agents read the body's id and the
    /// reasons with their ids in the detail.
    fn flat_refusal(&self, body: BodyUid, failure: &FlatFailure) -> ModelError {
        let reasons = failure.diagnostics.join("; ");
        let shown = match (self.flat_body_name(body), failure.status) {
            (Some(name), "blocked") => format!("the Flat Pattern of {name} is blocked: {reasons}"),
            (Some(name), "unavailable") => {
                format!("the Flat Pattern of {name} is unavailable: {reasons}")
            }
            (Some(name), _) => format!("the Flat Pattern of {name} is invalid: {reasons}"),
            (None, "blocked") => format!("the Flat Pattern of this sheet is blocked: {reasons}"),
            (None, "unavailable") => {
                format!("the Flat Pattern of this sheet is unavailable: {reasons}")
            }
            (None, _) => format!("the Flat Pattern of this sheet is invalid: {reasons}"),
        };
        let detail = format!(
            "the Flat Pattern of {body} is {}: {}",
            failure.status,
            failure.agent_reasons()
        );
        told(shown, detail)
    }

    /// The developed solid of a body's valid Flat Pattern, for display.
    pub fn flat_pattern_shape(&self, body: BodyUid) -> Option<K::Shape> {
        match &*self.flat_pattern(body) {
            Ok(pattern) => Some(pattern.solid.clone()),
            Err(_) => None,
        }
    }

    /// The lengths of a sheet body's Flat Pattern boundary (mitcad#5421,
    /// GitHub mitcad/Mitcad#1740: the `measure` query of a whole body):
    /// the developed blank's outer contour and its holes and cut-outs, as
    /// the Flat Pattern DXF cuts them (`flat_dxf::boundary_lengths`), with
    /// the item's settings or, without an item, those a new one gets (as an
    /// export takes them). None for a body that is no sheet at the marker;
    /// why in words (with the agent's text) when it cannot be developed.
    pub fn flat_pattern_boundary(
        &self,
        body: BodyUid,
    ) -> Option<Result<crate::sheet::flat_dxf::BoundaryLengths, crate::notice::FeatureError>> {
        if !self.last_result().sheets.contains_key(&body) {
            return None;
        }
        let refusal = |e: ModelError| crate::notice::FeatureError::from_text(&e.to_string());
        let outcome = match self.evaluate_flat_pattern(body, None) {
            Ok((_, outcome)) => outcome,
            Err(e) => return Some(Err(refusal(e))),
        };
        let pattern = outcome.as_ref().as_ref().expect("a valid Flat Pattern");
        Some(
            crate::sheet::flat_dxf::boundary_lengths(&pattern.regions).map_err(|e| {
                crate::notice::FeatureError::new(
                    "the outline of the Flat Pattern could not be measured",
                )
                .with_detail(format!("the outline of the Flat Pattern of {body}: {e}"))
            }),
        )
    }

    /// The `flat_pattern` query: one body's pattern, or all of them.
    pub fn flat_pattern_json(&self, body: Option<BodyUid>) -> Value {
        let one = |body: BodyUid| {
            let def = self.state.flat_patterns.get(&body);
            let mut value = match &*self.flat_pattern(body) {
                Ok(pattern) => {
                    let mut value = pattern.json();
                    // The bends' order and numbers (mitcad#3124): whether
                    // it is set, or automatic.
                    let set = def.map_or(&[][..], |d| d.bend_order.as_slice());
                    let order = bend_order::of_pattern(pattern, set);
                    value["bend_order"] = json!({
                        "set": !set.is_empty(),
                        "bends": order
                            .iter()
                            .enumerate()
                            .map(|(i, bend)| json!({"number": i + 1, "bend": bend}))
                            .collect::<Vec<_>>(),
                        // The automatic order also while one is set: what
                        // Bend Order's Automatic Order numbers the bends in
                        // view before OK (mitcad#3379).
                        "automatic": bend_order::of_pattern(pattern, &[]),
                    });
                    value
                }
                Err(failure) => flat::failure_json(body, failure),
            };
            if let Some(def) = def {
                value["settings"] = json!(def);
            }
            value
        };
        match body {
            Some(body) => one(body),
            None => Value::Array(self.state.flat_patterns.keys().map(|b| one(*b)).collect()),
        }
    }

    /// The settings a body's Flat Pattern has, or those a new one would
    /// get (its lowest panel, the panel's x axis, the front side).
    fn flat_settings(&self, body: BodyUid) -> Result<FlatPatternDef, ModelError> {
        if let Some(def) = self.state.flat_patterns.get(&body) {
            return Ok(def.clone());
        }
        let state = self
            .last_result()
            .sheets
            .get(&body)
            .ok_or_else(|| self.not_a_sheet(body))?;
        let stationary = state
            .value
            .charts
            .iter()
            .filter_map(|p| match p.domain {
                SheetDomainRef::Panel(id) => Some(id),
                SheetDomainRef::Bend(_) => None,
            })
            .min()
            .ok_or_else(|| self.no_panel(body))?;
        Ok(FlatPatternDef {
            stationary,
            x_axis: flat::FlatXAxis::PanelX,
            reference_side: SheetReferenceSide::Front,
            shown: false,
            bend_order: Vec::new(),
            seen_side: true,
            face: None,
        })
    }

    /// The developed blank of a sheet-metal body as the Sheet Metal list
    /// and cut sheets take it (mitcad#1980): its Flat Pattern with its own
    /// settings and side, or a new item's settings when it has none. A
    /// body that is no sheet, or a pattern that is not valid, is the error,
    /// in words (the ids in its detail, as `export_flat_pattern_dxf`'s).
    pub fn developed_flat_pattern(
        &self,
        body: BodyUid,
    ) -> Result<FlatOutcome<K::Shape>, ModelError> {
        self.evaluate_flat_pattern(body, None)
            .map(|(_, pattern)| pattern)
    }

    /// The developed blank as [`Document::developed_flat_pattern`] gives
    /// it, or with `flip` seen from the other side of the body's own Seen
    /// From (mitcad#4696, a drawing's flipped Flat Pattern view): the same
    /// fixed face and x axis setting, the side's frame, outline and bend
    /// directions as the item's own evaluation of that side gives them. The
    /// model is not changed.
    pub fn developed_flat_pattern_seen(
        &self,
        body: BodyUid,
        flip: bool,
    ) -> Result<FlatOutcome<K::Shape>, ModelError> {
        if !flip {
            return self.developed_flat_pattern(body);
        }
        let other = match self.flat_settings(body)?.reference_side {
            SheetReferenceSide::Front => SheetReferenceSide::Back,
            SheetReferenceSide::Back => SheetReferenceSide::Front,
        };
        self.evaluate_flat_pattern(body, Some(other))
            .map(|(_, pattern)| pattern)
    }

    /// The body's valid Flat Pattern with an optional export-side override.
    fn evaluate_flat_pattern(
        &self,
        body: BodyUid,
        reference_side: Option<SheetReferenceSide>,
    ) -> Result<(FlatPatternDef, FlatOutcome<K::Shape>), ModelError> {
        let mut def = self.flat_settings(body)?;
        if let Some(side) = reference_side {
            def.reference_side = side;
        }
        // Kept as the item's own evaluation is, each side apart: the item's
        // own side, a body without an item as the Sheet Metal list, cut
        // sheets and drawings' Flat Pattern views take it (mitcad#2280: a
        // view asks for it many times each time it is drawn), and the other
        // side, as an export or a drawing's flipped view takes it
        // (mitcad#4696).
        let outcome = self.flat_pattern_with(body, &def);
        match &*outcome {
            Ok(_) => Ok((def, outcome)),
            Err(failure) => Err(self.flat_refusal(body, failure)),
        }
    }

    /// The manufacturing table of a sheet's current Flat Pattern.
    pub fn bend_table(
        &self,
        body: BodyUid,
        reference_side: Option<SheetReferenceSide>,
    ) -> Result<(FlatPatternDef, crate::sheet::bend_table::BendTable), ModelError> {
        let (def, outcome) = self.evaluate_flat_pattern(body, reference_side)?;
        let pattern = outcome.as_ref().as_ref().expect("a valid Flat Pattern");
        // In the bends' order, numbered (mitcad#3124).
        let order = bend_order::of_pattern(pattern, &def.bend_order);
        let table = crate::sheet::bend_table::BendTable::in_order(
            &self.body_name(body),
            &self.flat_feature_name(pattern.developed.rules),
            pattern.thickness,
            &pattern.bends,
            &order,
        );
        Ok((def, table))
    }

    /// The order a sheet's bends are made in now (mitcad#3124): its Flat
    /// Pattern's set order with the bends it still has, then the others
    /// in their automatic order; the automatic order while none is set (a
    /// body without a Flat Pattern too). Only a valid pattern has one;
    /// otherwise the reasons are the error, as the bend table's.
    pub fn bend_order(&self, body: BodyUid) -> Result<Vec<BendId>, ModelError> {
        let (def, outcome) = self.evaluate_flat_pattern(body, None)?;
        let pattern = outcome.as_ref().as_ref().expect("a valid Flat Pattern");
        Ok(bend_order::of_pattern(pattern, &def.bend_order))
    }

    /// What the stages between a sheet's flat pattern and the finished part
    /// are made from (mitcad#6759, `sheet/folding.rs`): the body as its
    /// Flat Pattern lays it flat with its own settings (a new item's when
    /// it has none), its folds in the Bend Order in force. Nothing in the
    /// design changes. The last plan is kept while the body, its Flat
    /// Pattern and its Bend Order stay as they are, so each stage of a
    /// slider only moves points. A body that is no sheet, whose Flat
    /// Pattern is not valid or that has no folds is the error, in words.
    pub fn folding(&self, body: BodyUid) -> Result<Arc<FoldingPlan>, ModelError> {
        let (def, outcome) = self.evaluate_flat_pattern(body, None)?;
        let pattern = outcome.as_ref().as_ref().expect("a valid Flat Pattern");
        let result = self.last_result();
        let name = |feature: FeatureUid| self.flat_feature_name(feature);
        let noted = |feature: FeatureUid| self.flat_feature_note(feature);
        let edges = |feature: FeatureUid| self.flat_feature_edges(feature);
        let order = bend_order::of_pattern(pattern, &def.bend_order);
        let mut fp = crate::fingerprint::Fingerprint::new("sheet-folding-v1");
        let made_from = json!([
            format!(
                "{:032x}",
                flat::fingerprint(result, body, &def, &name, &noted)
            ),
            order,
        ]);
        serde_json::to_writer(&mut fp, &made_from).expect("folding key serializes");
        let key = fp.finish();
        if let Ok(cache) = self.folding_cache.lock()
            && let Some((of, cached, plan)) = cache.as_ref()
            && (*of, *cached) == (body, key)
        {
            return Ok(plan.clone());
        }
        let refused = |failure: FlatFailure| {
            told(failure.diagnostics.join("; "), {
                format!("the folding of {body}: {}", failure.agent_reasons())
            })
        };
        let words = FeatureWords {
            name: &name,
            edges: &edges,
            noted: &noted,
        };
        let (state, thickness, picked) =
            flat::folded_sheet(&self.kernel, result, body, &def, &words).map_err(refused)?;
        let mut plan = FoldingPlan::new(&Source {
            state: &state,
            thickness,
            developed: &pattern.developed,
            stationary: pattern.def.stationary,
            angles: pattern.bends.iter().map(|b| (b.bend, b.angle)).collect(),
            order: &order,
            picked,
        })
        .map_err(refused)?;
        if let Some(shape) = result.bodies.get(&body) {
            plan.add_formed(&self.kernel, &shape.value, &state);
        }
        let plan = Arc::new(plan);
        // (A stopped kernel leaves out what is formed on the walls.)
        if !self.flat_job_cancelled()
            && let Ok(mut cache) = self.folding_cache.lock()
        {
            *cache = Some((body, key, plan.clone()));
        }
        Ok(plan)
    }

    /// A wall of a sheet as its messages name it: its feature's name in the
    /// timeline, `(bend)` for a bend, `(wall 2)` for a further wall.
    pub fn sheet_wall_name(&self, domain: SheetDomainRef) -> String {
        let label = match domain {
            SheetDomainRef::Panel(p) => format!("panel {} slot {}", p.feature, p.slot),
            SheetDomainRef::Bend(b) => format!("bend {} slot {}", b.feature, b.slot),
        };
        crate::sheet::name_walls(&label, &|feature| self.flat_feature_name(feature))
    }

    /// Numbers bends of a sheet (mitcad#3124, Bend Order): the `picked`
    /// bends, in the order given, take the numbers from `first` (1 for the
    /// first bend) on, the others keep their order around them. The whole
    /// order is kept with the body's Flat Pattern, which is made with a
    /// new item's settings when the body has none. One undo step; the same
    /// order again is none.
    pub fn set_bend_order(
        &mut self,
        body: BodyUid,
        picked: &[BendId],
        first: usize,
    ) -> Result<(), ModelError> {
        let current = self.bend_order(body)?;
        let order = bend_order::reordered(&current, picked, first).map_err(|refusal| {
            let detail = format!("sheet {body}: {refusal} (picked {picked:?}, first {first})");
            told(refusal.to_string(), detail)
        })?;
        self.store_bend_order(body, order, "Bend Order")
    }

    /// Gives a sheet's bends their automatic order again (mitcad#3124).
    pub fn reset_bend_order(&mut self, body: BodyUid) -> Result<(), ModelError> {
        if !self.state.flat_patterns.contains_key(&body) {
            // No item: the order is automatic already, if it is a sheet.
            self.flat_settings(body)?;
            return Ok(());
        }
        self.store_bend_order(body, Vec::new(), "Automatic Bend Order")
    }

    /// Keeps a bend order with the body's Flat Pattern item (a new item's
    /// settings when it has none): one undo step, none when nothing
    /// changes.
    fn store_bend_order(
        &mut self,
        body: BodyUid,
        order: Vec<BendId>,
        label: &str,
    ) -> Result<(), ModelError> {
        let mut def = self.flat_settings(body)?;
        if self.state.flat_patterns.contains_key(&body) && def.bend_order == order {
            return Ok(());
        }
        def.bend_order = order;
        let label = label.to_owned();
        self.apply_with(|state| {
            state.flat_patterns.insert(body, def);
            Ok((label, (), false))
        })
    }

    /// Writes the Flat Pattern of a sheet-metal body to a DXF file
    /// (mitcad#210): the cut contours and bend lines of its evaluated outline
    /// with the item's settings (or a new item's, when the body has none),
    /// viewed from `reference_side` when given. Only a valid pattern is
    /// written; otherwise the reasons are the error. Returns the drawing.
    pub fn export_flat_pattern_dxf(
        &self,
        body: BodyUid,
        path: &str,
        reference_side: Option<SheetReferenceSide>,
        options: &crate::sheet::flat_dxf::FlatDxfOptions,
        write: &mitcad_dxf::WriteOptions,
    ) -> Result<(FlatPatternDef, mitcad_dxf::Drawing), ModelError> {
        let (def, outcome) = self.evaluate_flat_pattern(body, reference_side)?;
        let pattern = outcome.as_ref().as_ref().expect("a valid Flat Pattern");
        // The layers of the sheet's process profile (mitcad#1939).
        let options = crate::sheet::flat_dxf::FlatDxfOptions {
            process: self.sheet_process_of_rules(pattern.developed.rules),
            ..*options
        };
        // A triangulated pattern's fold lines as bend lines, when asked for
        // (mitcad#2442).
        let mut bends = pattern.bends.clone();
        if options.folds {
            bends.extend(crate::sheet::folded::triangulated::fold_bends(pattern));
        }
        let drawing = crate::sheet::flat_dxf::drawing_with_punches(
            &pattern.regions,
            &bends,
            &pattern.facet_lines,
            &pattern.beads,
            &pattern.forms,
            &options,
        )
        .map_err(|e| {
            // The walls it names by their features, the rest in words
            // (mitcad#1639); the ids for agents.
            let named = |feature: FeatureUid| self.flat_feature_name(feature);
            let error =
                crate::notice::FeatureError::from_text(&crate::sheet::name_walls(&e, &named));
            let detail = format!(
                "the Flat Pattern of {body}: {}",
                crate::notice::FeatureError::from_text(&e).agent_text()
            );
            told(
                match self.flat_body_name(body) {
                    Some(name) => format!("the Flat Pattern of {name}: {}", error.message),
                    None => format!("the Flat Pattern of this sheet: {}", error.message),
                },
                detail,
            )
        })?;
        mitcad_dxf::write_file(&drawing, path, write)
            .map_err(|e| invalid(format!("cannot write {path}: {e}")))?;
        Ok((def, drawing))
    }

    /// The `flat_point` query: a flat position on the body, or the flat
    /// position of a body point.
    pub fn flat_point_json(
        &self,
        body: BodyUid,
        flat: Option<[f64; 2]>,
        model: Option<[f64; 3]>,
    ) -> Result<Value, String> {
        let outcome = self.flat_pattern(body);
        let pattern = match &*outcome {
            Ok(pattern) => pattern,
            Err(failure) => return Err(failure.agent_reasons()),
        };
        let state = &self
            .last_result()
            .sheets
            .get(&body)
            .ok_or("the body has no sheet state")?
            .value;
        pattern.locate(state, flat, model)
    }

    /// Where a straight piece of a body (a cosmetic thread's axis, `from`
    /// to `to`, with its face `ring` from it) lies while the body is shown
    /// flat (mitcad#5757): None when it is not (no Flat Pattern, one not
    /// shown, or none valid: the view shows the folded body); `Some(None)`
    /// when the Flat Pattern has no place for it (on a bend, across a
    /// panel's edge); else its ends on the developed solid, in the body's
    /// coordinates ([`flat::FlatPattern::placed_axis`]).
    pub fn flat_shown_axis(
        &self,
        body: BodyUid,
        from: [f64; 3],
        to: [f64; 3],
        ring: f64,
    ) -> Option<Option<([f64; 3], [f64; 3])>> {
        if !self.state.flat_patterns.get(&body).is_some_and(|d| d.shown) {
            return None;
        }
        let outcome = self.flat_pattern(body);
        let Ok(pattern) = &*outcome else {
            return None;
        };
        Some(
            self.last_result()
                .sheets
                .get(&body)
                .and_then(|state| pattern.placed_axis(&state.value, from, to, ring)),
        )
    }

    /// The sheet state of a body at the marker and its thickness.
    fn sheet_at(&self, body: BodyUid) -> Result<(&crate::sheet::SheetState, f64), String> {
        let result = self.last_result();
        let state = result
            .sheets
            .get(&body)
            .filter(|_| result.bodies.contains_key(&body))
            .ok_or_else(|| {
                format!("body {body} is not a sheet-metal body at the timeline marker")
            })?;
        let thickness = result
            .sheet_rules
            .get(&state.value.rules)
            .map(|r| r.value.thickness)
            .ok_or_else(|| format!("the rules of sheet {body} are not available"))?;
        Ok((&state.value, thickness))
    }

    /// The `sheet_reference` query (mitcad#210): a face or edge of a sheet
    /// body picked in the view as the semantic reference sheet features
    /// take (its panel or bend, the boundary along a wall, the corner of
    /// two walls); `at` chooses among pieces of one curve.
    pub fn sheet_reference_json(
        &self,
        body: BodyUid,
        face: Option<&str>,
        edge: Option<&str>,
        at: Option<[f64; 3]>,
    ) -> Result<Value, String> {
        self.sheet_reference_kept_json(body, face, edge, at, None)
    }

    /// The `sheet_reference` query for a point of a contour roll's blank
    /// (`blank_at`, mitcad#6200): the face of the roll's body it lies on
    /// and the point there.
    pub fn sheet_blank_place_json(&self, body: BodyUid, at: [f64; 2]) -> Result<Value, String> {
        let (state, _) = self.sheet_at(body)?;
        crate::sheet::pick::blank_place(state, at)
            .map_err(|e| self.lost_sheet_said(state).unwrap_or(e))
    }

    /// [`Self::sheet_reference_json`] with the boundary an edit loaded for
    /// the wall (`boundary` of the query, mitcad#3726): without a point
    /// picked, it chooses which piece of a wall of several the answer
    /// names, and a piece that is gone is refused in words.
    pub fn sheet_reference_kept_json(
        &self,
        body: BodyUid,
        face: Option<&str>,
        edge: Option<&str>,
        at: Option<[f64; 3]>,
        stored: Option<&crate::sheet::BoundaryRef>,
    ) -> Result<Value, String> {
        let (state, thickness) = self.sheet_at(body)?;
        let mut answer =
            crate::sheet::pick::reference_kept(state, thickness, face, edge, at, stored);
        // A wall an ordinary feature named (mitcad#7820), and one the body
        // has under another name than the sheet's or in one with more.
        let picked = Picked {
            body,
            face,
            edge,
            at,
        };
        match &mut answer {
            Err(_) => {
                if let Some(placed) = self.placed_wall(state, thickness, picked, stored) {
                    return placed.map_err(|e| self.pick_refusal(state, &e));
                }
            }
            Ok(found) => match (face, stored) {
                (_, None) => self.add_whole_wall(state, thickness, picked, found),
                (Some(face), Some(stored)) if found.get("boundary").is_some() => {
                    if let Some(name) = self.wall_on_body(state, thickness, body, face, stored) {
                        found["face"] = json!(name);
                    }
                }
                _ => {}
            },
        }
        // An edge between the walls of two panels that its names do not
        // place (mitcad#3520: a wall's side named after the panel whose
        // side lies in one plane with it) is placed by where it runs too.
        let unplaced = match &answer {
            Err(_) => true,
            Ok(found) => {
                edge.is_some_and(crate::sheet::pick::between_panel_walls)
                    && found.get("corner").is_none()
                    && found.get("boundary").is_none()
            }
        };
        // An edge named after an ordinary feature on a sheet (mitcad#242):
        // a corner found by where the edge runs.
        if unplaced
            && face.is_none()
            && let Some(name) = edge
            && let Ok(name) = name.parse::<crate::topo::EdgeName>()
            && let Some(shape) = self.last_result().bodies.get(&body)
            && let Ok(curve) = self.kernel().edge_geometry(&shape.value, &name)
        {
            let straight = matches!(curve, crate::datum::CurveGeometry::Line { .. });
            let (start, end) = match curve {
                crate::datum::CurveGeometry::Line { start, end }
                | crate::datum::CurveGeometry::Other { start, end, .. } => (start, end),
                crate::datum::CurveGeometry::Circle { .. } => {
                    return answer.map_err(|e| self.lost_sheet_said(state).unwrap_or(e));
                }
            };
            if let Ok(mut corner) = crate::sheet::pick::corner_at(state, thickness, start, end) {
                corner["body"] = serde_json::json!(body);
                return Ok(corner);
            }
            // A straight edge on a panel's surface along a boundary
            // (mitcad#2117: the outline of material a Join added to a
            // panel, which keeps the Join's own face names).
            if straight
                && let Ok(mut found) = crate::sheet::pick::boundary_at(state, thickness, start, end)
            {
                found["body"] = serde_json::json!(body);
                return Ok(found);
            }
        }
        // A planar face named after an ordinary feature on a sheet
        // (mitcad#2117): the panel whose surface holds the point picked.
        if answer.is_err()
            && edge.is_none()
            && face.is_some()
            && let Some(at) = at
            && let Ok(found) = crate::sheet::pick::panel_at(state, thickness, at)
        {
            return Ok(found);
        }
        answer.map_err(|e| self.pick_refusal(state, &e))
    }

    /// The refusal `error` of a pick on the sheet `state` as the Sheet
    /// commands show it in their panels (mitcad#1942): walls and features by
    /// their names. On a sheet a feature took away, that feature and why
    /// (mitcad#7363), not that the picked wall is none of the sheet's.
    fn pick_refusal(&self, state: &crate::sheet::SheetState, error: &str) -> String {
        self.lost_sheet_said(state)
            .unwrap_or_else(|| crate::sheet::worded(error, &|f| self.flat_feature_name(f)))
    }

    /// Why the sheet `state` is no longer one, as a sheet feature on it is
    /// refused (mitcad#1628); None while no feature took it away.
    fn lost_sheet_said(&self, state: &crate::sheet::SheetState) -> Option<String> {
        state.invalidated.as_ref()?;
        Some(crate::sheet::refusal_noted(
            state,
            &|f| self.flat_feature_name(f),
            &|f| self.flat_feature_note(f),
        ))
    }

    /// The `sheet_corner_edges` query (mitcad#1766): the thickness edge
    /// each stored corner of a Corner Round or Corner Chamfer lies on in
    /// the body at the marker (between two walls, or between a wall and
    /// the side of a bend for a corner beside a bend), null for a corner
    /// the body has no edge for. A corner at a wall an ordinary feature
    /// named is found by where its edge runs (mitcad#7835), as
    /// [`Self::sheet_reference_json`] finds it. An edit highlights the
    /// corners by them.
    pub fn sheet_corner_edges_json(
        &self,
        body: BodyUid,
        corners: &[crate::features::sheet_folded::SheetCorner],
    ) -> Result<Value, String> {
        let (state, thickness) = self.sheet_at(body)?;
        let shape = self.last_result().bodies.get(&body).map(|s| &s.value);
        let names: Vec<String> = shape
            .and_then(|s| self.kernel().edges(s).ok())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|edge| edge.name)
            .collect();
        // A point on an edge: its middle, which chooses among pieces.
        let at = |name: &str| {
            let parsed = name.parse::<crate::topo::EdgeName>().ok()?;
            let half = crate::datum::PathParameter::Fraction(0.5);
            let on = self
                .kernel()
                .path_point(shape?, std::slice::from_ref(&parsed), half)
                .ok()?;
            Some(on.point)
        };
        // Every named edge with its ends, read once, for the corners the
        // names do not tell (mitcad#7835).
        let read = std::cell::OnceCell::new();
        let ends = || {
            read.get_or_init(|| self.edge_ends(shape).unwrap_or_default())
                .as_slice()
        };
        let edges: Vec<Option<String>> = corners
            .iter()
            .map(|corner| {
                crate::sheet::pick::corner_edge(state, thickness, corner, &names, &at, &ends)
            })
            .collect();
        Ok(json!({"body": body, "edges": edges}))
    }

    /// The named open edges of a body with their ends; None without the body
    /// and where the kernel lists no curves.
    fn edge_ends(&self, shape: Option<&K::Shape>) -> Option<Vec<EdgeEnds>> {
        let edges = self.kernel().named_edge_curves(shape?).ok()?;
        let ends = |(name, curve): (TopoName, Curve3)| {
            let (start, end) = mitcad_model_base::curves::curve_ends(&curve)?;
            matches!(name, TopoName::Edge(_)).then(|| EdgeEnds {
                name: name.to_string(),
                start,
                end,
            })
        };
        Some(edges.into_iter().filter_map(ends).collect())
    }

    /// The `sheet_flange_corners` query (mitcad#1877): the corners a
    /// flange on the boundaries `edges` of the sheet `body` would have
    /// (each pair of them that meets, by their indices, and the corner's
    /// point), for the Flange panel's per-corner Miter.
    pub fn sheet_flange_corners_json(
        &self,
        body: BodyUid,
        edges: &[crate::sheet::BoundaryRef],
    ) -> Result<Value, String> {
        let (state, thickness) = self.sheet_at(body)?;
        let corners = crate::sheet::folded::flange_edges::edge_corners(state, thickness, edges)
            .map_err(|e| self.lost_sheet_said(state).unwrap_or(e))?;
        let corners: Vec<Value> = corners
            .into_iter()
            .map(|(edges, at)| json!({"edges": edges, "at": at}))
            .collect();
        Ok(json!({"body": body, "corners": corners}))
    }

    /// The `sheet_seam` query (mitcad#210): the boundaries of the seam two
    /// panels of a sheet share, which a Bend folds.
    pub fn sheet_seam_json(
        &self,
        body: BodyUid,
        stationary: PanelId,
        moving: PanelId,
    ) -> Result<Value, String> {
        let (state, _) = self.sheet_at(body)?;
        // Bend's panel shows the refusal (mitcad#1942): walls by their
        // features' names.
        crate::sheet::pick::seam(state, stationary, moving)
            .map_err(|e| self.pick_refusal(state, &e))
    }

    /// The process profile of sheet rules (mitcad#1939): the one they name,
    /// else the one their component's material class gives
    /// ([`SheetProcess::from_class`]), else metal.
    pub fn sheet_process_of_rules(&self, rules: FeatureUid) -> SheetProcess {
        self.sheet_process_source(rules).0
    }

    /// The process profile of a body (mitcad#1939): its sheet rules', or
    /// for a body that is no sheet its component's material's, else metal.
    pub fn sheet_process_of_body(&self, body: BodyUid) -> SheetProcess {
        if let Some(state) = self.last_result().sheets.get(&body) {
            return self.sheet_process_of_rules(state.value.rules);
        }
        self.body_component(body)
            .and_then(|component| self.component_process(component))
            .unwrap_or_default()
    }

    /// The kerf a body's own Sheet Rules give, mm (mitcad#7222): the one
    /// place where sheet cutting takes a part's kerf from. None for a body
    /// that is no sheet; 0 when its rules set none.
    pub fn rules_kerf_of_body(&self, body: BodyUid) -> Option<f64> {
        let rules = self.last_result().sheets.get(&body)?.value.rules;
        let FeatureDef::SheetRules(def) = &self.feature(rules)?.def else {
            return None;
        };
        let kerf = def.kerf.and_then(|id| self.parameters().value(id));
        Some(kerf.filter(|k| k.is_finite() && *k > 0.0).unwrap_or(0.0))
    }

    /// A sketch's curves and text outlines as 3D polylines in its
    /// component's coordinates (mitcad#1939: the marks of a cut sheet's part
    /// and of a die line), construction curves left out; None for a
    /// feature that is no evaluated sketch.
    pub fn sketch_mark_polylines(&self, sketch: FeatureUid) -> Option<Vec<Vec<[f64; 3]>>> {
        let output = self.sketch_output(sketch)?;
        let construction: Vec<crate::ids::EntityUid> = match self.feature(sketch).map(|f| &f.def) {
            Some(FeatureDef::Sketch(def)) => def
                .entities
                .iter()
                .filter(|e| e.construction)
                .map(|e| e.id)
                .collect(),
            _ => Vec::new(),
        };
        let frame = output.frame;
        let mut out = Vec::new();
        for (id, curve) in &output.solved.curves {
            if construction.contains(id) {
                continue;
            }
            let (t0, t1) = curve.domain();
            out.push(
                curve
                    .sample(t0, t1)
                    .iter()
                    .map(|p| frame.point(*p))
                    .collect(),
            );
        }
        for text in output.texts.iter() {
            for contour in &text.contours {
                for part in &contour.parts {
                    let (t0, t1) = part.domain();
                    out.push(
                        part.sample(t0, t1)
                            .iter()
                            .map(|p| frame.point(*p))
                            .collect(),
                    );
                }
            }
        }
        Some(out)
    }

    /// The profile of sheet rules and where it comes from: `rules`,
    /// `material` or `default`.
    fn sheet_process_source(&self, rules: FeatureUid) -> (SheetProcess, &'static str) {
        let Some(entry) = self.feature(rules) else {
            return (SheetProcess::Metal, "default");
        };
        if let FeatureDef::SheetRules(def) = &entry.def
            && let Some(process) = def.process
        {
            return (process, "rules");
        }
        if let Some(process) = self.panel_rules_process(rules) {
            return (process, "material");
        }
        self.component_process(entry.component)
            .map_or((SheetProcess::Metal, "default"), |p| (p, "material"))
    }

    /// The profile of a Panelize's sheet rules (mitcad#3337): the one its
    /// panels' own material gives (they take the material of the body they
    /// are cut from), if any.
    fn panel_rules_process(&self, rules: FeatureUid) -> Option<SheetProcess> {
        let (panelize, count) = self.features().find_map(|f| match &f.def {
            FeatureDef::Panelize(def) if def.rules == Some(rules) => Some((f.uid, def.faces.len())),
            _ => None,
        })?;
        (0..count).find_map(|i| {
            let body = crate::features::panelize::panel_body(panelize, i);
            match self.body_material(body, None) {
                (material, super::MaterialSource::Body) => {
                    crate::material::material_sheet_process(material)
                }
                _ => None,
            }
        })
    }

    /// The profile a component's material class gives, if any.
    fn component_process(&self, component: ComponentUid) -> Option<SheetProcess> {
        let material = self.material(self.component_material(component)?)?;
        crate::material::material_sheet_process(material)
    }

    /// The `sheet_process` query (mitcad#1939): the process profile of a
    /// component's sheet part (the active component's when None): its
    /// newest sheet rules at the marker, else its material's class; and the
    /// commands the profiles filter, each available or not with the reason
    /// in words. `rules` is null when the component has no sheet rules
    /// (then nothing is filtered: every command is available).
    pub fn sheet_process_json(&self, component: Option<ComponentUid>) -> Value {
        let component = component.unwrap_or(self.state.assembly.active);
        let rules = self
            .features()
            .take(self.marker())
            .filter(|f| {
                f.component == component
                    && !f.suppressed
                    && matches!(f.def, FeatureDef::SheetRules(_))
            })
            .last()
            .map(|f| f.uid);
        let (process, source) = match rules {
            Some(rules) => self.sheet_process_source(rules),
            None => self
                .component_process(component)
                .map_or((SheetProcess::Metal, "default"), |p| (p, "material")),
        };
        let mut commands = crate::sheet::process::commands_json(process);
        if rules.is_none()
            && let Some(list) = commands.as_array_mut()
        {
            for command in list {
                *command = json!({"command": command["command"], "available": true});
            }
        }
        json!({
            "component": component,
            "rules": rules,
            "process": process.id(),
            "label": process.label(),
            "source": source,
            "commands": commands,
            "boards": crate::sheet::process::BOARD_PRESETS,
        })
    }

    /// The `sheet_bodies` query (mitcad#210): each sheet-metal body at the
    /// marker with its rules, its domains and its Flat Pattern's state, for
    /// the browser.
    pub fn sheet_bodies_json(&self) -> Value {
        let result = self.last_result();
        let rows = result
            .sheets
            .iter()
            .filter(|(body, _)| result.bodies.contains_key(body))
            .map(|(body, state)| {
                let state = &state.value;
                let rules = result.sheet_rules.get(&state.rules).map(|r| &r.value);
                let panels = state
                    .charts
                    .iter()
                    .filter(|p| matches!(p.domain, SheetDomainRef::Panel(_)))
                    .count();
                let flat = self.state.flat_patterns.get(body).map(|def| {
                    let mut value = match &*self.flat_pattern(*body) {
                        Ok(pattern) => {
                            let mut value = json!({"status": "valid", "area": pattern.area,
                                                   "bends": pattern.bends.len()});
                            // How approximate a triangulated pattern is
                            // (mitcad#2442), without its fold lines.
                            if let Some(mut a) = pattern.approximation() {
                                if let Some(a) = a.as_object_mut() {
                                    a.remove("folds");
                                }
                                value["approximation"] = a;
                            }
                            value
                        }
                        Err(failure) => json!({"status": failure.status,
                                               "diagnostics": failure.diagnostics}),
                    };
                    value["shown"] = json!(def.shown);
                    value["stationary"] = json!(def.stationary);
                    value["reference_side"] = json!(def.reference_side);
                    // The face picked as the Fixed Face on a lofted flange
                    // or a contour roll (mitcad#5792).
                    value["face"] = json!(def.face);
                    value
                });
                let k = rules.and_then(|r| match r.allowance {
                    crate::features::sheet::Allowance::KFactor { k } => Some(k),
                    _ => None,
                });
                json!({
                    "body": body,
                    "name": self.body_name(*body),
                    "status": state.status(),
                    "reason": self.lost_sheet_said(state),
                    "rules": state.rules,
                    "rules_name": self.feature(state.rules).map(|f| f.name.clone()),
                    "thickness": rules.map(|r| r.thickness),
                    "bend_radius": rules.map(|r| r.bend_radius),
                    "k_factor": k,
                    "allowance": rules.map(|r| r.allowance.kind()),
                    "process": self.sheet_process_of_rules(state.rules).id(),
                    "kerf": rules.map(|r| r.kerf.unwrap_or(0.0)),
                    "panels": panels,
                    "bends": state.bends.len(),
                    "open": state.opened.len(),
                    "flat_pattern": flat,
                })
            })
            .collect();
        Value::Array(rows)
    }

    /// Adds a Face with new rules of its own (mitcad#210): the rules feature
    /// just before it, both in one undo step named after the Face. `face`
    /// makes the Face's definition for the rules' uid.
    pub fn add_face_with_rules(
        &mut self,
        rules: &FeatureDef<ValueInput>,
        face: &dyn Fn(FeatureUid) -> Result<FeatureDef<ValueInput>, ModelError>,
        name: Option<&str>,
        component: Option<ComponentUid>,
    ) -> Result<Added, ModelError> {
        let component = component.unwrap_or(self.state.assembly.active);
        self.state.editable(component)?;
        self.apply(|state| {
            let made = state.add_feature_in(rules, None, component)?;
            let def = face(made.uid)?;
            let added = state.add_feature_in(&def, name, component)?;
            Ok((format!("Add {}", added.name), added))
        })
    }

    /// Previews a Face with new rules of its own: both features on a copy,
    /// reported as the Face.
    pub fn preview_face_with_rules(
        &mut self,
        rules: &FeatureDef<ValueInput>,
        face: &dyn Fn(FeatureUid) -> Result<FeatureDef<ValueInput>, ModelError>,
        name: Option<&str>,
    ) -> Result<PreviewReport, ModelError> {
        let mut state = self.state_to_edit();
        let made = state.add_feature(rules, None)?;
        let def = face(made.uid)?;
        self.check_profiles(&def)?;
        let added = state.add_feature(&def, name)?;
        self.preview_state(state, added.uid)
    }
}

// The sheet state and rules at the marker (mitcad#778: the api's
// `sheet_state` and `sheet_rules` queries answer with these, and the import
// calls them without the api).

impl<K: Kernel> Document<K> {
    /// The `sheet_state` query: one sheet body's state at the marker, or
    /// every sheet body's, as the query answers it.
    pub fn sheet_state_json(&self, body: Option<BodyUid>) -> Value {
        crate::sheet::state_query(self.last_result(), body)
    }

    /// The `sheet_rules` query: one sheet-metal rules feature's rules at
    /// the marker, or every one's, as the query answers it.
    pub fn sheet_rules_json(&self, feature: Option<FeatureUid>) -> Value {
        crate::sheet::rules_query(self.last_result(), feature)
    }

    /// The `contour_roll_join` query (mitcad#3216): the sheet body at the
    /// marker that a Contour Roll whose profile is `curves` of `sketch`
    /// would join: its profile one line along a free straight edge of a
    /// flat face of that sheet, on the edge's end face, from one end of the
    /// edge to the other. `{"body": null}` when no sheet's edge holds it or
    /// the profile is not one line.
    pub fn contour_roll_join_json(&self, sketch: FeatureUid, curves: &[String]) -> Value {
        let result = self.last_result();
        let none = json!({ "body": null });
        let [curve] = curves else {
            return none;
        };
        let Ok(id) = crate::ids::EntityUid::parse_curve(curve) else {
            return none;
        };
        let Some(output) = result.sketches.get(&sketch) else {
            return none;
        };
        let output = &output.value;
        if output.developed.is_some() {
            return none;
        }
        let Some(crate::sketch::geometry::Curve2::Line { a, b }) =
            crate::features::sketch::curve_of(&output.solved, id)
        else {
            return none;
        };
        let (a, b) = (output.frame.point(*a), output.frame.point(*b));
        let sheets: Vec<(BodyUid, &crate::sheet::SheetState, f64)> = result
            .sheets
            .iter()
            .filter(|(_, state)| state.value.status() == "valid")
            .filter_map(|(body, state)| {
                let rules = result.sheet_rules.get(&state.value.rules)?;
                Some((*body, &state.value, rules.value.thickness))
            })
            .collect();
        json!({ "body": crate::sheet::folded::roll::joined_by(&sheets, a, b) })
    }
}
