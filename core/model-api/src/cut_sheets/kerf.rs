// SPDX-License-Identifier: MIT
//! The kerf of a cut sheet's parts (mitcad#7222; reference/manufacturing.md,
//! "Kerf compensation on cut sheets"): the one place where sheet cutting
//! finds out how wide a part's cut is.
//!
//! A cut sheet's kerf is its own, one value for every part, or *From
//! Rules*: each part's is the one its body's own Sheet Rules give
//! (`Document::rules_kerf_of_body`). The layout, the DXF and SVG files, the
//! plasma program and the nesting all take it from [`part_kerf`].
//!
//! What a person has to know about it is said in [`notes`]: parts whose
//! rules differ (one cut has one width), rules without a kerf, bodies
//! without Sheet Rules, and a kerf of the sheet's own that is not the
//! rules'.

use serde_json::{Value, json};

use super::{Layout, PartState};
use crate::ApiError;
use mitcad_model::Document;
use mitcad_model::cam::{CamValue, ValueKind};
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::cut_sheet_def::CutSheet;

/// How near two kerfs are the same, mm.
const SAME: f64 = 1e-9;

/// Where a part's kerf comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Source {
    /// The cut sheet's own value, 0 for none.
    Sheet,
    /// The part's Sheet Rules.
    Rules,
    /// The part's Sheet Rules, which set none.
    RulesWithout,
    /// The part has no Sheet Rules.
    NoRules,
}

/// A part's kerf.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct PartKerf {
    /// How wide its cut is, mm; 0 when it is not compensated.
    pub(super) width: f64,
    pub(super) source: Source,
    /// Its Sheet Rules' kerf, whatever the sheet uses; none without rules.
    pub(super) rules: Option<f64>,
}

/// A length of a cut sheet in millimetres.
pub(super) fn length<K: Kernel>(doc: &Document<K>, value: &CamValue) -> Result<f64, String> {
    value.evaluate(doc.parameters(), ValueKind::Length)
}

/// A kerf from 0 to 10 mm, or why it is none.
fn checked<K: Kernel>(doc: &Document<K>, value: &CamValue) -> Result<f64, String> {
    let kerf = length(doc, value)?;
    if (0.0..10.0).contains(&kerf) {
        Ok(kerf)
    } else {
        Err(format!("the kerf must be from 0 to 10 mm, got {kerf}"))
    }
}

/// A kerf as a command gives it, set on the cut sheet: null is From Rules,
/// 0 none; what is left out changes nothing.
pub(super) fn set<K: Kernel>(
    doc: &Document<K>,
    cut: &mut CutSheet,
    given: Option<&Option<CamValue>>,
) -> Result<(), ApiError> {
    let Some(given) = given else {
        return Ok(());
    };
    cut.kerf_from_rules = given.is_none();
    cut.kerf = match given {
        None => None,
        Some(value) => {
            let kerf = checked(doc, value).map_err(ApiError)?;
            let none = matches!(value, CamValue::Number(_)) && kerf == 0.0;
            (!none).then(|| value.clone())
        }
    };
    Ok(())
}

/// The cut sheet's own kerf, mm; none when it is From Rules.
pub(super) fn own<K: Kernel>(doc: &Document<K>, cut: &CutSheet) -> Result<Option<f64>, String> {
    if cut.kerf_from_rules {
        return Ok(None);
    }
    match &cut.kerf {
        None => Ok(Some(0.0)),
        Some(value) => checked(doc, value).map(Some),
    }
}

/// How wide the cut of a body's part is. `own` is [`own`]'s answer.
pub(super) fn part_kerf<K: Kernel>(doc: &Document<K>, own: Option<f64>, body: BodyUid) -> PartKerf {
    let rules = doc.rules_kerf_of_body(body);
    let (width, source) = match (own, rules) {
        (Some(own), _) => (own, Source::Sheet),
        (None, Some(kerf)) if kerf > 0.0 => (kerf, Source::Rules),
        (None, Some(_)) => (0.0, Source::RulesWithout),
        (None, None) => (0.0, Source::NoRules),
    };
    PartKerf {
        width,
        source,
        rules,
    }
}

/// What is to be known about a sheet's kerf, for the person cutting.
pub(super) struct Note {
    /// `different`, `not_set`, `no_rules` or `not_the_rules`.
    pub(super) kind: &'static str,
    pub(super) message: &'static str,
    /// The parts it concerns.
    pub(super) parts: Vec<u32>,
}

impl Note {
    /// Whether the parts have no kerf though one is wanted: the plasma
    /// program is not written then.
    pub(super) fn missing(&self) -> bool {
        matches!(self.kind, "not_set" | "no_rules")
    }
}

/// The one kerf of all parts; none when they differ. 0 without parts.
pub(super) fn common(parts: &[PartState]) -> Option<f64> {
    let mut worked = parts.iter().filter(|s| s.view.is_ok());
    let first = worked.next().map_or(0.0, |s| s.kerf.width);
    worked
        .all(|s| (s.kerf.width - first).abs() <= SAME)
        .then_some(first)
}

/// The notes of a laid out sheet.
pub(super) fn notes(parts: &[PartState]) -> Vec<Note> {
    let worked: Vec<&PartState> = parts.iter().filter(|s| s.view.is_ok()).collect();
    let ids = |of: &dyn Fn(&PartKerf) -> bool| -> Vec<u32> {
        worked
            .iter()
            .filter(|s| of(&s.kerf))
            .map(|s| s.part.id)
            .collect()
    };
    let mut notes = Vec::new();
    let mut add = |kind: &'static str, message: &'static str, parts: Vec<u32>| {
        if !parts.is_empty() {
            notes.push(Note {
                kind,
                message,
                parts,
            });
        }
    };
    if common(parts).is_none() {
        add(
            "different",
            "The components' Sheet Rules have different kerfs: each component is cut with its own, but one cut has one width.",
            ids(&|_| true),
        );
    }
    add(
        "not_set",
        "No kerf is set in the Sheet Rules of a component: set it there, or give the cut sheet a kerf of its own.",
        ids(&|k| k.source == Source::RulesWithout),
    );
    add(
        "no_rules",
        "A component has no Sheet Rules to take the kerf from: give the cut sheet a kerf of its own.",
        ids(&|k| k.source == Source::NoRules),
    );
    add(
        "not_the_rules",
        "The cut sheet's kerf is not the one in the components' Sheet Rules.",
        ids(&|k| {
            k.source == Source::Sheet
                && k.rules
                    .is_some_and(|r| r > 0.0 && (r - k.width).abs() > SAME)
        }),
    );
    notes
}

/// The kerf in a query's answer: `kerf` (the sheet's own, else the one its
/// parts' rules give; null when they differ), `kerf_from_rules` and
/// `kerf_notes`.
pub(super) fn put_json(answer: &mut Value, cut: &CutSheet, layout: &Layout) {
    let parts = &layout.parts;
    answer["kerf"] = json!(layout.own_kerf.or_else(|| common(parts)));
    answer["kerf_from_rules"] = json!(cut.kerf_from_rules);
    answer["kerf_notes"] = json!(
        notes(parts)
            .iter()
            .map(|n| json!({"kind": n.kind, "message": n.message, "parts": n.parts}))
            .collect::<Vec<_>>()
    );
}
