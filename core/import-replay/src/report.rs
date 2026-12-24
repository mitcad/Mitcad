// SPDX-License-Identifier: MIT
//! The import report: per design, how each timeline item came in
//! (parametric, as a fallback body, or not at all, with the reason), the
//! parameters, the ASM history used for verification, and the agreement
//! of the final bodies with the bodies stored in the file.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use mitcad_model::notice::{self, Notice, NoticeLevel};
use serde::{Deserialize, Serialize};

pub use crate::components::ComponentReport;

/// How far (relative) a final body's volume may be from the stored body's
/// before the import warns that they differ (mitcad#1175): 0.01 %, within
/// which the import report shows the body as matching the file's
/// (mitcad#1893, `report_status::BODY_VOLUME_TOLERANCE`).
pub const BODY_VOLUME_TOLERANCE: f64 = mitcad_import_base::report_status::BODY_VOLUME_TOLERANCE;

/// The report of one file (an `.f3z` package has several designs).
#[derive(Debug, Clone, Default, Serialize)]
pub struct ImportReport {
    pub file: String,
    pub designs: Vec<DesignReport>,
}

/// How a timeline item came in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// As a Mitcad feature with its parameters.
    Parametric,
    /// As a feature, but simplified (a sketch without some constraints or
    /// dimensions, a feature with its values fixed).
    Partial,
    /// Replaced by a base feature holding the file's bodies after it.
    Fallback,
    /// Left out: nothing to import (no geometry), or it could not be.
    Skipped,
}

impl Outcome {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Parametric => "parametric",
            Self::Partial => "partial",
            Self::Fallback => "fallback",
            Self::Skipped => "skipped",
        }
    }

    /// The outcome's level (mitcad#1040): an item that came in as asked is
    /// information; one that came in partly, as a fallback or not at all
    /// is a warning.
    pub fn level(self) -> NoticeLevel {
        match self {
            Self::Parametric => NoticeLevel::Info,
            Self::Partial | Self::Fallback | Self::Skipped => NoticeLevel::Warning,
        }
    }
}

/// Where the accepted candidate's design inputs came from. This is
/// independent of whether its geometry matched the stored result.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum InputProvenance {
    /// Every required input is accounted for by a decoded field.
    Read,
    /// At least one input was selected by a heuristic or the history.
    Inferred,
    /// The translation does not yet account for every input's source.
    #[default]
    Unknown,
}

#[derive(Debug, Clone, Serialize)]
pub struct ItemReport {
    /// Timeline index.
    pub index: i64,
    pub name: String,
    /// The item's object type, `?` when unknown.
    #[serde(rename = "type")]
    pub object_type: String,
    pub outcome: Outcome,
    /// The Mitcad feature(s) made for it (`F7`).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub features: Vec<String>,
    /// The bodies after it matched the file's (ASM history); None when not
    /// checked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    /// Input provenance of an accepted modelling candidate; absent when
    /// no candidate was accepted (including a stored-body fallback).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input_provenance: Option<InputProvenance>,
    /// How far the volume it adds or removes is from the file's change for
    /// it, relative to the change ([`crate::history::Change`]); None when
    /// not compared.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub change_difference: Option<f64>,
    /// What its faces said where its change alone did not settle it
    /// (`crate::geometric`, mitcad#138); None when they were not asked.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub geometric_check: Option<String>,
    /// The largest distance (mm) beyond the exact tolerance at which a
    /// lookup of its decoded inputs took the replay's geometry for the
    /// file's (within `geometric_tolerance`, mitcad#224), or a sketch's
    /// solved points lie from the file's (mitcad#396); None when every
    /// lookup was exact.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub geometric_deviation: Option<f64>,
    /// Why it is not parametric, or what was simplified or guessed.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The Mitcad component it went into, when not the root (F6).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    /// Its retry on the file's state before it exactly, when it had one:
    /// the bodies kept and replaced (mitcad#283).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub exact_retry: Option<RetryReport>,
    /// Its decoded definition built a result that deviates from the file's
    /// (mitcad#379): how far off, where the item took the file's bodies
    /// instead. The import keeps it parametric when asked to
    /// (`Options::accept_deviations`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deviation: Option<crate::DeviationReport>,
    /// The deviating result it was kept with, parametric, at the user's
    /// choice (mitcad#379).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub accepted_deviation: Option<crate::DeviationReport>,
    /// How long the replay spent on it, s, to the hundredth, on the
    /// import's clock, which leaves the machine's load out (mitcad#874):
    /// a design that slows down shows which items did (mitcad#4796). None
    /// for an item not replayed one by one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// The part of `seconds` its definitions took to evaluate on the
    /// item's own document, or the replay waited for a worker evaluating
    /// one ahead, s, to the hundredth, on the same clock: the rest is its
    /// translation, its checks and a fallback (mitcad#5048). None when it
    /// evaluated none (or all in under 0.005 s).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub evaluated_seconds: Option<f64>,
    /// The named steps of its translation that took 0.01 s or more, each
    /// with its time, s, to the hundredth, on the same clock, in the order
    /// they first ran (mitcad#2930): where the time before its first
    /// definition was evaluated went (the regions by the stored bodies, the
    /// crossings of each set of bodies, the points classified). A step that
    /// runs inside another counts in both. Empty when none was timed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub step_seconds: Vec<StepSeconds>,
    /// It ran on the bodies of a history state the file stores, with this
    /// many faces narrower than the geometric tolerance taken out
    /// (mitcad#4822); its note says so too.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cleaned_faces: Option<usize>,
}

/// A named step of an item's translation and its time
/// ([`ItemReport::step_seconds`], mitcad#2930).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct StepSeconds {
    pub step: String,
    /// s, to the hundredth, on the import's clock.
    pub seconds: f64,
}

/// An item's retry on the file's state before it exactly (mitcad#283,
/// `crate::retry`).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RetryReport {
    /// The history state.
    pub state: usize,
    /// How the bodies that match the state were treated: `keep` or
    /// `replace`.
    pub bodies: crate::RetryBodies,
    /// The replay's bodies that stayed: they match the state (exactly or
    /// within the geometric tolerance) and stay parametric.
    pub kept: Vec<String>,
    /// The replay's bodies the state's stored bodies replaced for the retry.
    pub replaced: Vec<String>,
    /// Whether the item gave its state on them; else the replacement was
    /// undone (or none was made: nothing differed).
    pub matched: bool,
}

impl RetryReport {
    /// One line for the text report.
    pub fn text(&self) -> String {
        let list = |bodies: &[String]| {
            if bodies.is_empty() {
                "none".to_owned()
            } else {
                bodies.join(", ")
            }
        };
        format!(
            "retry on state {} ({}): kept {}; replaced {}; {}",
            self.state,
            self.bodies.as_str(),
            list(&self.kept),
            list(&self.replaced),
            if self.matched {
                "it gave its state"
            } else if self.replaced.is_empty() {
                "nothing to replace: not tried again"
            } else {
                "no state there either"
            }
        )
    }
}

/// The user's answer to the question what retries on the file's exact
/// state do with the bodies that match it (mitcad#283).
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RetryQuestionReport {
    /// The item the question came at.
    pub item: String,
    pub answer: crate::RetryBodies,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct ParameterReport {
    /// Parameters created with their expressions.
    pub imported: usize,
    /// Created with the value only: the expression did not evaluate.
    pub literal: Vec<String>,
    /// Renamed because Mitcad reserves the name: (name in the file, new name).
    pub renamed: Vec<(String, String)>,
    /// Not created (no expression and no value to fall back on), with the
    /// reason.
    pub skipped: Vec<(String, String)>,
    /// Evaluated to another value than the file stores.
    pub mismatched: Vec<String>,
    /// Parameters of the file the decoder could not read (the dump's
    /// `parameter_failures`, mitcad#3357): not created, so expressions that
    /// use them become values. A warning says so.
    pub undecoded: usize,
}

impl ParameterReport {
    /// The warning when parameters of the file could not be read, in plain
    /// words (mitcad#3357).
    pub fn undecoded_warning(&self) -> Option<String> {
        match self.undecoded {
            0 => None,
            1 => Some(
                "a parameter of the file could not be read: the dimensions and parameters that \
                 use it keep their stored values"
                    .to_owned(),
            ),
            plural_count => Some(format!(
                "{plural_count} parameters of the file could not be read: the dimensions and \
                 parameters that use them keep their stored values"
            )),
        }
    }
}

/// The ASM history (the `.smbh` blobs' rolled-back body states) used to
/// check the replay and to take fallback bodies from.
#[derive(Debug, Clone, Default, Serialize)]
pub struct HistoryReport {
    /// Body states, oldest first (0 when the file has no history).
    pub states: usize,
    /// States built for comparisons.
    pub built: usize,
    /// States whose bodies could not be rebuilt from the rolled-back ASM
    /// data (the items there are not checked).
    pub unbuilt: usize,
    /// Items whose result matched a state.
    pub matched: usize,
    /// The replay followed the history to its last state.
    pub reached_end: bool,
    /// The flat patterns the file keeps in assets of their own (mitcad#4318):
    /// the developed blanks of its sheet-metal components, which are no
    /// bodies of the design. Their bodies are kept out of the states and
    /// of the bodies the replay is compared with; MitCad's Flat Pattern of
    /// a sheet-metal body is derived from the body when it is asked for.
    #[serde(skip_serializing_if = "is_zero")]
    pub flat_patterns: usize,
    /// The import did not use the history (`Options::verify` off,
    /// `mitcad-cli import-f3d --no-verify`; mitcad#5206): it neither
    /// checked the replay against the states nor let them choose the
    /// profiles, edges and bodies the decoded definitions leave open, so
    /// the replay may differ from the file where the history would have
    /// chosen. The report's text and its `replay_message` say so.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub not_used: bool,
}

/// A body's surface deviation measured in part ([`BodyReport::deviation_in_part`],
/// mitcad#4992): both sides' points together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct DeviationPart {
    /// The points measured, of `points` sampled.
    pub measured: usize,
    pub points: usize,
    /// Every face of both bodies had a point measured (each side's points
    /// come one on each face first).
    pub every_face: bool,
}

/// One side of a body's surface deviation ([`BodyReport::deviation_sides`],
/// mitcad#4992): its points measured to the other body's surface, and
/// where their time went.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize)]
pub struct DeviationSide {
    /// The largest distance of its points measured, mm.
    pub max: f64,
    /// The points measured, of `points` sampled.
    pub measured: usize,
    pub points: usize,
    /// Every face had a point measured.
    pub every_face: bool,
    /// Their time, s.
    pub seconds: f64,
    /// The points not found within the comparison's resolution of a face
    /// (searched through every face and edge near them), and their time.
    pub searched: usize,
    pub searched_seconds: f64,
    /// The time of the kernel's searches on free-form faces, of all points.
    pub free_form_seconds: f64,
    /// The time of the questions whether points lie in a face, of all
    /// points.
    pub classified_seconds: f64,
}

/// One body stored in the file against the replay.
#[derive(Debug, Clone, Default, Serialize)]
pub struct BodyReport {
    /// The body's name in the file, or its blob and record.
    pub file: String,
    pub file_volume: f64,
    /// The Mitcad body matched to it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mitcad: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mitcad_volume: Option<f64>,
    /// (Mitcad − file) / file.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub volume_difference: Option<f64>,
    /// Largest distance between the surfaces, mm (geometric comparison).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub max_deviation: Option<f64>,
    /// The comparison's time ran out before it measured every point of
    /// both sides (mitcad#4992): `max_deviation` is the largest of the
    /// points measured. None when every point was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deviation_in_part: Option<DeviationPart>,
    /// How each side's points were measured, the replay's then the file's
    /// (mitcad#4992): with the deviation, None without.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub deviation_sides: Option<[DeviationSide; 2]>,
    /// (|A − B| + |B − A|) / max(|A|, |B|) from the boolean differences.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub relative_difference: Option<f64>,
    /// The faces of the file's body and of the Mitcad body matched to it
    /// (mitcad#1175).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_faces: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub mitcad_faces: Option<usize>,
    /// Of the file's faces, how many are its splits and slivers that the
    /// replay need not make (mitcad#4832, `file_splits.rs`): faces narrower
    /// than the geometric tolerance, and all but one of the pieces of a face
    /// the replay has whole (on its surface, their areas adding up to its
    /// area within the tolerance). Counted where the replay's body has fewer
    /// faces than the file's; a body with at least `file_faces` less these
    /// and at most `file_faces` has the file's faces
    /// ([`BodyReport::face_difference`]).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file_split_faces: Option<usize>,
    /// Where the Mitcad body lies against the file's, both in their
    /// component's coordinates (mitcad#1802): the distance between their
    /// centres of mass and the largest difference between their bounding
    /// boxes' corners, mm. With the occurrence placements, which place both
    /// alike, they give each body's placement in the design.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub center_distance: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub box_distance: Option<f64>,
    /// The file's stored body came in itself at the end of the replay, in
    /// place of a replayed one that differed (mitcad#3318): it matches
    /// because it is the file's own.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub stored: bool,
    /// The stored body's blob and record (`StoredBody::source`), and the
    /// Mitcad body matched to it: what the appearances join on
    /// (mitcad#228).
    #[serde(skip)]
    pub source: String,
    #[serde(skip)]
    pub uid: Option<mitcad_model::BodyUid>,
}

/// The items, each with `note_message` beside its `note` (mitcad#1741,
/// `docs/ui-conventions.md` "What a text says"): the note in plain words,
/// without the sketch's ids, topological names and coordinates it gives
/// ([`notice::FeatureError::from_text`]), which the import report shows;
/// `note` stays the agents' text.
fn items_with_messages<S: serde::Serializer>(
    items: &[ItemReport],
    serializer: S,
) -> Result<S::Ok, S::Error> {
    use serde::ser::{Error, SerializeSeq};
    let mut seq = serializer.serialize_seq(Some(items.len()))?;
    for item in items {
        let mut value = serde_json::to_value(item).map_err(S::Error::custom)?;
        if let Some(note) = &item.note {
            value["note_message"] = serde_json::json!(note_message(note));
        }
        seq.serialize_element(&value)?;
    }
    seq.end()
}

/// An item's `note` in plain words for the import report
/// ([`items_with_messages`]): the import's internal words said plainly
/// (mitcad#1893), without ids, topological names and coordinates.
fn note_message(note: &str) -> String {
    let plain = mitcad_import_base::report_status::plain_words(note);
    notice::FeatureError::from_text(&plain).message
}

/// One timeline item of a linked document's own import, in the entry of
/// the document in `references` (mitcad#3690): what the design's `items`
/// say of each of its own items, so that a package's report, whose top
/// design places the documents' components and has few items of its own,
/// says item by item how each document's items came in and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ReferenceItemReport {
    /// Its timeline index in its document.
    pub index: i64,
    pub name: String,
    /// The item's object type, `?` when unknown.
    #[serde(rename = "type")]
    pub object_type: String,
    pub outcome: Outcome,
    /// The Mitcad component of the document's import it went into, when
    /// not the root.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub component: Option<String>,
    /// Why it is not parametric, or what was simplified or guessed (the
    /// agents' text, as the design's items have it).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// The note in plain words ([`note_message`]), as `note_message` of the
    /// design's items.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note_message: Option<String>,
}

impl From<&ItemReport> for ReferenceItemReport {
    fn from(item: &ItemReport) -> Self {
        Self {
            index: item.index,
            name: item.name.clone(),
            object_type: item.object_type.clone(),
            outcome: item.outcome,
            component: item.component.clone(),
            note: item.note.clone(),
            note_message: item.note.as_deref().map(note_message),
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct DesignReport {
    /// `name.f3d`, `pkg.f3z!<document>` or the dump file.
    pub label: String,
    /// `f3d_stream` (the file's design streams) or an external dump's mode.
    pub source: String,
    /// The geometric tolerance the import used (mm,
    /// `Options::geometric_tolerance`, mitcad#224).
    pub geometric_tolerance: f64,
    pub parameters: ParameterReport,
    /// Each with `note_message` beside its `note` ([`items_with_messages`]).
    #[serde(serialize_with = "items_with_messages")]
    pub items: Vec<ItemReport>,
    pub history: HistoryReport,
    /// The file's final bodies against the replayed ones.
    pub bodies: Vec<BodyReport>,
    /// Replayed bodies that match no body of the file.
    pub extra_bodies: Vec<String>,
    pub warnings: Vec<String>,
    /// The file's components and occurrences as Mitcad's (F6).
    pub components: ComponentReport,
    /// The light bulbs of sketches and construction geometry (mitcad#6).
    pub light_bulbs: LightBulbReport,
    /// The file's joints, as-built joints, joint origins and ground items
    /// (mitcad#55).
    pub joints: JointReport,
    /// Where the import was stopped on request (T1e), when it was.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stopped: Option<StopReport>,
    /// Where the process ran low on memory (mitcad#80), when it did.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub low_memory: Option<LowMemoryReport>,
    /// The file's assembly relationships (mitcad#155).
    #[serde(skip_serializing_if = "RelationshipReport::is_empty")]
    pub relationships: RelationshipReport,
    /// The modelling items suppressed in the file (mitcad#180).
    #[serde(skip_serializing_if = "crate::SuppressedReport::is_empty")]
    pub suppressed: crate::SuppressedReport,
    /// The documents the design refers to (its components of other
    /// documents, mitcad#196): where their files were found and how they
    /// came in.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<ReferenceReport>,
    /// The file's appearances and physical materials (mitcad#228).
    #[serde(skip_serializing_if = "crate::appearance_report::AppearanceReport::is_empty")]
    pub appearances: crate::appearance_report::AppearanceReport,
    /// The user's answer, when the import asked what retries on the file's
    /// exact state do with the bodies that match it (mitcad#283).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub retry_question: Option<RetryQuestionReport>,
    /// The design's bodies by the body objects the file names them by: what
    /// a design that derives them names (mitcad#324).
    #[serde(skip)]
    pub body_entities: BTreeMap<u64, mitcad_model::BodyUid>,
    /// The control cages kept with Form bodies (mitcad#1365), each with
    /// whether it opens as an editable Form (mitcad#1757: `form.create`
    /// with the primitive `kept_cage`) and, where it does not, why in words.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub form_cages: Vec<FormCageReport>,
    /// A design modelled with another up direction, stood on Z up
    /// (mitcad#1937): absent for a design modelled with Z up.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub upright: Option<crate::upright::UprightReport>,
    /// What the replay came to against the bodies the file stores
    /// (mitcad#3318): matching, replaced by stored bodies, differing, or
    /// not replayed ([`DesignReport::settle_replay`]).
    pub replay_result: ReplayResult,
    /// What `replay_result` means for this design, in words a person reads
    /// (places, no names, ids or coordinates).
    pub replay_message: String,
    /// Where the file's stored bodies replaced replayed ones: present when
    /// `replay_result` is [`ReplayResult::Replaced`].
    #[serde(skip_serializing_if = "Option::is_none")]
    pub replaced: Option<ReplacedReport>,
    /// The most undo steps the replay kept at once (each a copy of the
    /// whole definition), counted before the import's own step merged them
    /// (mitcad#5976): one item's commands at most when the import is one
    /// step (`Options::undo_label`), however many items and occurrences the
    /// design has.
    #[serde(skip)]
    pub undo_steps_held: usize,
}

/// What a design's replay came to against the bodies the file stores
/// (mitcad#3318). Only [`ReplayResult::Matching`] is a full replay: the
/// final comparison runs after the last fallback, which brings the stored
/// bodies in where the replayed ones differ, so matching bodies alone do
/// not tell a full replay from a replaced one.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplayResult {
    /// Replayed, and the replay's own bodies match those the file stores.
    Matching,
    /// Replayed, but the file's stored bodies replace replayed results that
    /// differed: at the end of the replay, for items that fell back, or for
    /// the items after a stop.
    Replaced,
    /// Replayed without fallbacks, and the bodies differ from those the
    /// file stores.
    Differs,
    /// Nothing replayed: no item came in as a feature, or the replay made
    /// no body and the file's bodies came in as they are.
    #[default]
    NotReplayed,
}

impl ReplayResult {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Matching => "matching",
            Self::Replaced => "replaced",
            Self::Differs => "differs",
            Self::NotReplayed => "not_replayed",
        }
    }

    /// Whether the design was replayed to the stored bodies on its own,
    /// without any of them standing in: what counts as "replayed".
    pub fn is_full(self) -> bool {
        self == Self::Matching
    }
}

/// Where the file's stored bodies replaced replayed results (mitcad#3318),
/// by places: the bodies by their place in the report's `bodies` (the order
/// the file stores them in), the items by their timeline index.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct ReplacedReport {
    /// The places (from 1) of the stored bodies that the last step brought
    /// in for replayed ones that differed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub bodies: Vec<usize>,
    /// The replay's bodies (solids and surface bodies) that last step took
    /// out.
    #[serde(skip_serializing_if = "is_zero")]
    pub taken_out: usize,
    /// The stored surface bodies that last step brought in.
    #[serde(skip_serializing_if = "is_zero")]
    pub sheets: usize,
    /// The replay had made no body at all: the last step brought every
    /// stored body in (the design counts as not replayed).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub nothing_replayed: bool,
    /// The timeline indices of the items that came in as stored bodies
    /// (fallbacks).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fallbacks: Vec<i64>,
    /// The timeline index of the first item whose result deviates from the
    /// file's: it fell back, its bodies did not match the file's history
    /// state after it, or it took or kept a deviating result. None where
    /// the file's history does not show it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_deviation: Option<i64>,
    /// The timeline index of the item the import was stopped at, or where
    /// it ran low on memory: the items from there on took the file's
    /// bodies.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cut_short_at: Option<i64>,
}

/// "1", "1 and 2", "1, 2 and 3".
fn places(list: &[String]) -> String {
    match list {
        [] => String::new(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}

impl DesignReport {
    /// Its items one by one for the entry of its document in the report of
    /// a design that refers to it (mitcad#3690,
    /// [`ReferenceReport::item_notes`]).
    pub fn item_notes(&self) -> Vec<ReferenceItemReport> {
        self.items.iter().map(ReferenceItemReport::from).collect()
    }

    /// Whether an item's result deviates from the file's: it fell back, its
    /// bodies did not match the history state after it, or it took or kept
    /// a deviating result.
    fn deviates(item: &ItemReport) -> bool {
        Self::fell_back(item)
            || item.verified == Some(false)
            || item.deviation.is_some()
            || item.accepted_deviation.is_some()
    }

    /// Whether an item came in as stored bodies for want of a replay: a
    /// fallback, but not one of the file's own base features (bodies the
    /// file stores as they are, which no replay makes).
    fn fell_back(item: &ItemReport) -> bool {
        item.outcome == Outcome::Fallback && item.object_type != "BaseFeature"
    }

    /// Settles [`DesignReport::replay_result`], its message and
    /// [`DesignReport::replaced`] from the items, the final comparison and
    /// what the last step brought in (`replaced`, set by the final
    /// fallback): at the end of the replay, after the bodies were compared.
    pub fn settle_replay(&mut self) {
        let at_end = self.replaced.take().unwrap_or_default();
        let replayed = self
            .items
            .iter()
            .any(|i| matches!(i.outcome, Outcome::Parametric | Outcome::Partial));
        let fallbacks: Vec<i64> = self
            .items
            .iter()
            .filter(|i| Self::fell_back(i))
            .map(|i| i.index)
            .collect();
        let cut_short_at = self.stopped.as_ref().and_then(|s| s.item).or_else(|| {
            self.low_memory
                .as_ref()
                .filter(|l| l.items > 0)
                .and_then(|l| l.item)
        });
        let brought_in = !at_end.bodies.is_empty() || at_end.sheets > 0 || at_end.taken_out > 0;
        self.replay_result = if !replayed || at_end.nothing_replayed {
            ReplayResult::NotReplayed
        } else if brought_in || !fallbacks.is_empty() || cut_short_at.is_some() {
            ReplayResult::Replaced
        } else if self.body_differences().is_some() {
            ReplayResult::Differs
        } else {
            ReplayResult::Matching
        };
        self.replaced = (self.replay_result == ReplayResult::Replaced).then(|| ReplacedReport {
            fallbacks,
            first_deviation: self
                .items
                .iter()
                .find(|i| Self::deviates(i))
                .map(|i| i.index),
            cut_short_at,
            ..at_end
        });
        self.replay_message = self.replay_text();
        // An import told not to use the history says so (mitcad#5206): a
        // replay that differs then is no fault the history would show.
        if self.history.not_used
            && self.history.states > 0
            && self.replay_result != ReplayResult::NotReplayed
        {
            self.replay_message.push(' ');
            self.replay_message.push_str(HISTORY_NOT_USED);
        }
    }

    /// [`DesignReport::replay_message`]: what the replay came to, in words.
    fn replay_text(&self) -> String {
        match self.replay_result {
            ReplayResult::Matching => {
                "Replayed: the replay's own bodies match those stored in the file.".to_owned()
            }
            ReplayResult::Differs => {
                "Replayed, but its bodies differ from those stored in the file.".to_owned()
            }
            ReplayResult::NotReplayed if self.items.is_empty() => {
                "Not replayed: the file has no history to replay.".to_owned()
            }
            ReplayResult::NotReplayed => {
                "Not replayed: the file's stored bodies came in as they are.".to_owned()
            }
            ReplayResult::Replaced => {
                let r = self.replaced.clone().unwrap_or_default();
                let mut what: Vec<String> = Vec::new();
                if !r.bodies.is_empty() {
                    let list: Vec<String> = r.bodies.iter().map(usize::to_string).collect();
                    let stored = self.bodies.len();
                    what.push(match r.bodies.len() {
                        1 => format!("at the end, stored body {} of {stored} came in", list[0]),
                        _ => format!(
                            "at the end, stored bodies {} of {stored} came in",
                            places(&list)
                        ),
                    });
                } else if r.taken_out > 0 {
                    what.push(match r.taken_out {
                        1 => "at the end, 1 replayed body the file does not store was taken out"
                            .to_owned(),
                        n => format!(
                            "at the end, {n} replayed bodies the file does not store were taken out"
                        ),
                    });
                }
                if r.sheets > 0 {
                    what.push(match r.sheets {
                        1 => "at the end, 1 surface body came in as stored".to_owned(),
                        n => format!("at the end, {n} surface bodies came in as stored"),
                    });
                }
                if !r.fallbacks.is_empty() {
                    let list: Vec<String> = r.fallbacks.iter().map(i64::to_string).collect();
                    what.push(match r.fallbacks.len() {
                        1 => format!("timeline item {} came in as stored bodies", list[0]),
                        _ => format!("timeline items {} came in as stored bodies", places(&list)),
                    });
                }
                if let Some(at) = r.cut_short_at {
                    what.push(format!(
                        "the items from timeline item {at} on took the stored bodies"
                    ));
                }
                let mut text = format!(
                    "Replayed, but the file's stored bodies replace results that differed: {}.",
                    what.join("; ")
                );
                match r.first_deviation {
                    Some(at) => text.push_str(&format!(
                        " The replay first deviates from the file at timeline item {at}."
                    )),
                    None => text.push_str(
                        " Where the replay first deviates is not known: the file's history does \
                         not show it.",
                    ),
                }
                text
            }
        }
    }

    /// The replay's result in the summary's first line.
    fn replay_word(&self) -> &'static str {
        match self.replay_result {
            ReplayResult::Matching => "replay matches",
            ReplayResult::Replaced => "replay replaced by stored bodies",
            ReplayResult::Differs => "replay differs",
            ReplayResult::NotReplayed => "not replayed",
        }
    }
}

/// A control cage kept with a Form body (mitcad#1757).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct FormCageReport {
    /// The file's cage entry (`TSpline.<uuid>.tsm`), for agents.
    pub cage: String,
    /// The body that keeps it, by its name where it has one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub body: Option<String>,
    /// Whether it maps onto a Form's cage, so that it opens as a Form.
    pub form: bool,
    /// Why it does not, in words.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
}

/// A document a design refers to (mitcad#196; filled in by the caller that
/// imports the documents, `mitcad-ffi`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct ReferenceReport {
    /// The document's URN in the design.
    pub document: String,
    /// Its name, where the reference folder gives it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The version the design uses.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    /// Its file, when found.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
    /// How the file was found (`reference folder`, `chosen`, `by its
    /// GUID`, `package`, `beside the design`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub found: Option<String>,
    /// `linked` (its components filled from the file), `missing` (no
    /// file: they stay empty), `skipped` (the user skipped it) or `failed`
    /// (see `note`).
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub note: Option<String>,
    /// Mitcad's components filled from it (or standing for it, empty).
    pub components: Vec<String>,
    /// The design's occurrences of its components.
    pub occurrences: usize,
    /// Its own import's timeline items by outcome.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub items: BTreeMap<String, usize>,
    /// The documents it refers to in turn.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub references: Vec<ReferenceReport>,
    /// Its own import's items that fell back to the file's bodies, each
    /// `name: why` (mitcad#2449: a package's fallbacks are in its linked
    /// documents, whose items the design's report does not list).
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub fallbacks: Vec<String>,
    /// Its own import's light bulbs (mitcad#2449).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub light_bulbs: Option<LightBulbReport>,
    /// Its own import's joints (mitcad#2449), when it has any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub joints: Option<JointReport>,
    /// How long its own import took, s (mitcad#2449); None where this
    /// import had imported it before, for another reference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub seconds: Option<f64>,
    /// The solids its file stores, which its own import compares its
    /// bodies with (mitcad#2966: a package's top design stores none of
    /// its own, so the Import Report's volume line sums these, each
    /// document once).
    #[serde(skip_serializing_if = "is_zero")]
    pub stored_bodies: usize,
    /// Of them, those a body of its import matches by volume
    /// ([`BodyReport::matches_by_volume`]).
    #[serde(skip_serializing_if = "is_zero")]
    pub matching_bodies: usize,
    /// Its own import's timeline items one by one, in its timeline's
    /// order (mitcad#3690): each with its kind, how it came in and why,
    /// as the design's `items` list its own; `items` counts them.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub item_notes: Vec<ReferenceItemReport>,
}

/// The sentence a `replay_message` ends with when the import did not use
/// the history ([`HistoryReport::not_used`], mitcad#5206).
pub const HISTORY_NOT_USED: &str = "The file's history was not used: it did not choose the \
     profiles, edges and bodies the decoded definitions leave open, so the replay may differ \
     from the file.";

fn is_zero(n: &usize) -> bool {
    *n == 0
}

impl BodyReport {
    /// How far (relative) a body's volume may be from the stored one's for
    /// the Import Report's volume line to count it as matching
    /// (`app/files/FileDialogs.cpp`, `showImportReport`).
    pub const VOLUME_LINE_TOLERANCE: f64 = 1e-3;

    /// Whether a body of the import matches it by volume, as the Import
    /// Report's volume line counts it.
    pub fn matches_by_volume(&self) -> bool {
        self.mitcad.is_some()
            && self
                .volume_difference
                .is_some_and(|d| d.abs() < Self::VOLUME_LINE_TOLERANCE)
    }

    /// The face counts (the replay's body's, the file's) where they differ
    /// beyond the file's splits and slivers (mitcad#4832): the replay's
    /// count between the file's less [`BodyReport::file_split_faces`] and
    /// the file's is the file's. None where they agree or one is unknown.
    pub fn face_difference(&self) -> Option<(usize, usize)> {
        let (mine, file) = (self.mitcad_faces?, self.file_faces?);
        let splits = self.file_split_faces.unwrap_or(0);
        (mine > file || mine < file.saturating_sub(splits)).then_some((mine, file))
    }
}

impl ReferenceReport {
    /// Its name and version for messages: `Part (version 2)`; without a
    /// name, `the document of Inserted component (version 2)` (the
    /// component standing for it), else its URN.
    pub fn title(&self) -> String {
        let name = self.name.clone().unwrap_or_else(|| {
            if self.components.is_empty() {
                self.document.clone()
            } else {
                format!("the document of {}", self.components.join(", "))
            }
        });
        match self.version {
            Some(v) => format!("{name} (version {v})"),
            None => name,
        }
    }

    fn text(&self, out: &mut String, depth: usize) {
        let indent = "  ".repeat(depth + 2);
        let items = if self.items.is_empty() {
            String::new()
        } else {
            let n = |o: &str| self.items.get(o).copied().unwrap_or(0);
            format!(
                "; its items: {} parametric, {} partial, {} fallback, {} skipped",
                n("parametric"),
                n("partial"),
                n("fallback"),
                n("skipped")
            )
        };
        let seconds = self
            .seconds
            .map_or(String::new(), |s| format!(", imported in {s:.1} s"));
        let solids = if self.stored_bodies == 0 {
            String::new()
        } else {
            format!(
                "; {} of its {} stored solids match by volume",
                self.matching_bodies, self.stored_bodies
            )
        };
        let _ = writeln!(
            out,
            "{indent}{}: {}, occurrences: {}{}{}{items}{solids}{seconds}{}",
            self.title(),
            self.status,
            self.occurrences,
            self.file
                .as_deref()
                .map_or(String::new(), |f| format!(", from {f}")),
            self.found
                .as_deref()
                .map_or(String::new(), |f| format!(" ({f})")),
            self.note
                .as_deref()
                .map_or(String::new(), |n| format!(": {n}"))
        );
        for fallback in &self.fallbacks {
            let _ = writeln!(out, "{indent}  fallback: {fallback}");
        }
        // Its partial items with their causes (mitcad#3690; the fallbacks
        // are listed above, every item is in the JSON report).
        for item in self
            .item_notes
            .iter()
            .filter(|i| i.outcome == Outcome::Partial)
        {
            let _ = writeln!(
                out,
                "{indent}  partial: {}{}",
                item.name,
                item.note
                    .as_deref()
                    .map_or(String::new(), |n| format!(": {n}"))
            );
        }
        for r in &self.references {
            r.text(out, depth + 1);
        }
    }
}

/// How the file's assembly relationships came in (mitcad#155;
/// `relationships.rs`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct RelationshipReport {
    /// Relationship items that came in as constraint sets.
    pub sets: usize,
    /// The constraints (rows) of the relationship items.
    pub rows: usize,
    /// Of them, those that came in as constraint rows.
    pub translated: usize,
    /// Of their sides, those on fixed geometry (no face or edge of the
    /// component gives the file's plane, axis or point).
    pub fixed_sides: usize,
    /// Of their sides, those on a component of another document (fixed
    /// geometry of the empty component standing for it).
    pub inserted_sides: usize,
    /// Tangent relationships.
    pub tangents: usize,
    /// Rows and tangent relationships left out, by why.
    pub left_out: BTreeMap<String, usize>,
}

impl RelationshipReport {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }

    /// Counts a row or tangent relationship left out.
    pub fn skipped(&mut self, why: &str) {
        *self.left_out.entry(why.to_owned()).or_default() += 1;
    }
}

/// The light bulbs of the imported sketches and construction features
/// (mitcad#6). Where the file's light bulb is not known (not decoded, an
/// older file), Mitcad's default decides: a sketch is hidden while a
/// feature uses it, construction geometry is shown.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LightBulbReport {
    /// Sketches imported (each once, not the copies made for other
    /// components).
    pub sketch_bulbs: usize,
    /// Of them, those whose light bulb the file does not tell.
    pub sketch_bulbs_unknown: usize,
    /// Construction planes, axes and points imported.
    pub construction_bulbs: usize,
    /// Of them, those whose light bulb the file does not tell.
    pub construction_bulbs_unknown: usize,
    /// Source sketches and construction features hidden by the file's
    /// light bulb, even when it agrees with the default.
    pub hidden_by_file: usize,
    /// Source sketches and construction features hidden when the file
    /// does not tell their light bulb.
    pub hidden_by_default: usize,
    /// Light bulbs kept because they differ from the default: a used
    /// sketch shown, an unused one hidden, construction geometry hidden.
    pub bulbs_set: usize,
    /// Sketches and construction features copied into the components of
    /// other documents (mitcad#2449), each copy once.
    pub copied: usize,
    /// Of them, those shown or hidden otherwise than in their document's
    /// own import (mitcad#2449: the copies showed the sketches a document
    /// hides).
    pub copies_differ: usize,
    /// Of the sketches whose light bulb the file tells, those shown after
    /// the import, and those the file shows (mitcad#2709: the counts to
    /// compare, "shown / in the file shown").
    pub sketches_shown: usize,
    pub sketches_shown_in_file: usize,
    /// The same of the construction planes, axes and points.
    pub construction_shown: usize,
    pub construction_shown_in_file: usize,
    /// Sketches and construction features whose light bulb the file tells
    /// that came in shown where the file hides them, or hidden where it
    /// shows them.
    pub differ_from_file: usize,
    /// Fixed planes the import made to carry sketches whose face or plane
    /// it did not find (a copy of a sketch in another component), hidden
    /// as they were made: the file has no such plane (mitcad#2704).
    pub carrier_planes: usize,
    /// Components whose Sketches folder the file hides, hidden by their
    /// folder's eye (mitcad#2966): none of their sketches shows, whatever
    /// their own light bulbs say.
    pub sketch_folders_hidden: usize,
    /// The same of the Bodies folders (none of their bodies shows) and of
    /// the Construction folders (none of their construction planes, axes
    /// and points shows).
    pub body_folders_hidden: usize,
    pub construction_folders_hidden: usize,
}

impl LightBulbReport {
    /// Add counts from another replayed design to an assembly report.
    pub fn add_design(&mut self, design: &Self) {
        self.sketch_bulbs += design.sketch_bulbs;
        self.sketch_bulbs_unknown += design.sketch_bulbs_unknown;
        self.construction_bulbs += design.construction_bulbs;
        self.construction_bulbs_unknown += design.construction_bulbs_unknown;
        self.hidden_by_file += design.hidden_by_file;
        self.hidden_by_default += design.hidden_by_default;
        self.bulbs_set += design.bulbs_set;
        self.copied += design.copied;
        self.copies_differ += design.copies_differ;
        self.carrier_planes += design.carrier_planes;
        self.sketches_shown += design.sketches_shown;
        self.sketches_shown_in_file += design.sketches_shown_in_file;
        self.construction_shown += design.construction_shown;
        self.construction_shown_in_file += design.construction_shown_in_file;
        self.differ_from_file += design.differ_from_file;
        self.sketch_folders_hidden += design.sketch_folders_hidden;
        self.body_folders_hidden += design.body_folders_hidden;
        self.construction_folders_hidden += design.construction_folders_hidden;
    }

    /// Write the light bulb summary when source items were imported.
    pub fn write_summary(&self, out: &mut String) {
        if self.sketch_bulbs + self.construction_bulbs > 0 {
            let _ = writeln!(
                out,
                "  light bulbs: {} sketches ({} unknown), {} construction features ({} unknown), \
                 {} kept where they differ from Mitcad's default",
                self.sketch_bulbs,
                self.sketch_bulbs_unknown,
                self.construction_bulbs,
                self.construction_bulbs_unknown,
                self.bulbs_set,
            );
            let _ = writeln!(
                out,
                "  visibility: {} hidden by the file, {} hidden by default",
                self.hidden_by_file, self.hidden_by_default,
            );
            if self.sketch_bulbs + self.construction_bulbs
                > self.sketch_bulbs_unknown + self.construction_bulbs_unknown
            {
                let _ = writeln!(
                    out,
                    "  light bulbs shown / in the file shown: {} / {} sketches, {} / {} \
                     construction features; {} shown or hidden otherwise than in the file",
                    self.sketches_shown,
                    self.sketches_shown_in_file,
                    self.construction_shown,
                    self.construction_shown_in_file,
                    self.differ_from_file
                );
            }
        }
        if self.sketch_folders_hidden + self.body_folders_hidden + self.construction_folders_hidden
            > 0
        {
            let _ = writeln!(
                out,
                "  folders hidden as in the file: {} Sketches, {} Bodies, {} Construction",
                self.sketch_folders_hidden,
                self.body_folders_hidden,
                self.construction_folders_hidden
            );
        }
    }
}

/// How the file's joints, as-built joints, joint origins and ground items
/// came in (mitcad#55; `joints.rs`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct JointReport {
    /// Joints that came in as joints: they hold where the file places the
    /// occurrences.
    pub joints: usize,
    /// Of their sides, those on a fixed frame (no face, edge or joint
    /// origin of the replay gives the file's frame).
    pub fixed_sides: usize,
    /// Of their sides, those on a component of another document (on the
    /// origin of the empty component standing for it, mitcad#75).
    pub inserted_sides: usize,
    /// Joints kept as as-built joints: they do not hold where the file
    /// places the occurrences (or their sides are not known).
    pub kept_as_built: usize,
    /// As-built joints that came in as as-built joints.
    pub as_built: usize,
    /// Joint origins that came in as joint origins.
    pub origins: usize,
    /// Ground items whose occurrence is grounded.
    pub grounded: usize,
    /// Captured positions that came in as `capture_position` features
    /// (mitcad#75).
    pub positions: usize,
    /// Joints, as-built joints, joint origins, ground items and captured
    /// positions left out (a level inside a component of another
    /// document, a motion not decoded, ...).
    pub skipped: usize,
    /// Rigid groups that came in as rigid groups (mitcad#81).
    pub rigid_groups: usize,
    /// Ground items that free their occurrence again (unground items,
    /// mitcad#2706).
    pub ungrounded: usize,
}

impl JointReport {
    fn any(&self) -> bool {
        *self != Self::default()
    }
}

/// Where an import was stopped on request (T1e, `Options::stop`).
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct StopReport {
    /// The timeline index of the modelling item it stopped at: it and the
    /// ones after it took the file's bodies without being replayed. None:
    /// stopped after the last one (only the final comparison was cut
    /// short, by volume only).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<i64>,
    /// That item's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Where an import first ran low on memory (mitcad#80,
/// `Progress::low_memory`): the definition being tried then was cut short,
/// and the modelling items after it took the file's bodies without being
/// replayed while the memory stayed low.
#[derive(Debug, Clone, Default, PartialEq, Serialize)]
pub struct LowMemoryReport {
    /// The timeline index of the item being replayed; None before the
    /// first item or after the last one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub item: Option<i64>,
    /// That item's name.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// How much memory was in use, against what limit.
    pub memory: String,
    /// How many modelling items took the file's bodies while it was low
    /// (their notes say "the import ran low on memory").
    pub items: usize,
}

impl DesignReport {
    /// Items per outcome.
    pub fn counts(&self) -> BTreeMap<Outcome, usize> {
        let mut counts = BTreeMap::new();
        for item in &self.items {
            *counts.entry(item.outcome).or_default() += 1;
        }
        counts
    }

    /// The import's notices (mitcad#1040): what its items' outcomes left
    /// out, the worst first, then its warnings.
    pub fn notices(&self) -> Vec<Notice> {
        let items = |n| notice::count(n, "item", "items");
        let mut notices = notice::outcome_notices(self.counts(), Outcome::level, |o, n| match o {
            Outcome::Parametric => format!("{} imported", items(n)),
            Outcome::Partial => format!("{} imported partly", items(n)),
            Outcome::Fallback => format!("{} replaced by the file's bodies", items(n)),
            Outcome::Skipped => format!("{} skipped", items(n)),
        });
        notices.extend(self.warnings.iter().map(|w| Notice::warning(w.as_str())));
        notices
    }

    /// (type, outcome) → count, for coverage tables.
    pub fn coverage(&self) -> BTreeMap<(String, Outcome), usize> {
        let mut counts = BTreeMap::new();
        for item in &self.items {
            *counts
                .entry((item.object_type.clone(), item.outcome))
                .or_default() += 1;
        }
        counts
    }

    /// Accepted modelling candidates by input provenance. Unknown is
    /// counted explicitly; a low candidate rank is not proof of decoding.
    pub fn input_counts(&self) -> BTreeMap<InputProvenance, usize> {
        let mut counts = BTreeMap::new();
        for provenance in self.items.iter().filter_map(|i| i.input_provenance) {
            *counts.entry(provenance).or_default() += 1;
        }
        counts
    }

    /// The warning when the final bodies are not those stored in the file
    /// (mitcad#1175): a stored body the replay has none for, one whose
    /// volume differs by more than [`BODY_VOLUME_TOLERANCE`] or whose
    /// faces differ in number, a replayed body the file does not store.
    /// The first few are named. None when they agree.
    pub fn body_differences(&self) -> Option<String> {
        let mut found: Vec<String> = Vec::new();
        for body in &self.bodies {
            let Some(mitcad) = &body.mitcad else {
                found.push(format!("the file's {} is not in the replay", body.file));
                continue;
            };
            let name = mitcad.split_once(' ').map_or(mitcad.as_str(), |(_, n)| n);
            let volume = body
                .volume_difference
                .filter(|d| d.abs() > BODY_VOLUME_TOLERANCE);
            // (The file's splits and slivers are its faces, mitcad#4832.)
            let faces = body.face_difference();
            if volume.is_none() && faces.is_none() {
                continue;
            }
            let mut text = format!("{name}:");
            if let Some(d) = volume {
                text.push_str(&format!(" volume {:+.4} %", d * 100.0));
            }
            if let Some((m, f)) = faces {
                text.push_str(&format!(" {m} faces against the file's {f}"));
            }
            found.push(text);
        }
        for extra in &self.extra_bodies {
            let name = extra.split_once(' ').map_or(extra.as_str(), |(_, n)| n);
            found.push(format!("{name} is not in the file"));
        }
        if found.is_empty() {
            return None;
        }
        const NAMED: usize = 5;
        let more = found.len().saturating_sub(NAMED);
        found.truncate(NAMED);
        let mut warning = format!(
            "the final bodies differ from those stored in the file: {}",
            found.join("; ")
        );
        if more > 0 {
            warning.push_str(&format!("; and {more} more"));
        }
        Some(warning)
    }

    /// The largest relative volume difference of the final bodies, None
    /// when no body was compared.
    pub fn worst_volume_difference(&self) -> Option<f64> {
        self.bodies
            .iter()
            .map(|b| b.volume_difference.map_or(1.0, f64::abs))
            .reduce(f64::max)
    }

    /// A readable summary.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let counts = self.counts();
        let n = |o: Outcome| counts.get(&o).copied().unwrap_or(0);
        // The replay's result after the counts (mitcad#3318): the line's
        // start stays as scripts and tests read it.
        let _ = writeln!(
            out,
            "{}: {} timeline items: {} parametric, {} partial, {} fallback, {} skipped; {}",
            self.label,
            self.items.len(),
            n(Outcome::Parametric),
            n(Outcome::Partial),
            n(Outcome::Fallback),
            n(Outcome::Skipped),
            self.replay_word()
        );
        if !self.replay_message.is_empty() {
            let _ = writeln!(out, "  replay: {}", self.replay_message);
        }
        let p = &self.parameters;
        let inputs = self.input_counts();
        if !inputs.is_empty() {
            let n = |p| inputs.get(&p).copied().unwrap_or(0);
            let _ = writeln!(
                out,
                "  modeling inputs: {} read, {} inferred, {} unknown",
                n(InputProvenance::Read),
                n(InputProvenance::Inferred),
                n(InputProvenance::Unknown)
            );
        }
        let deviations: Vec<f64> = self
            .items
            .iter()
            .filter_map(|i| i.geometric_deviation)
            .collect();
        if !deviations.is_empty() {
            let _ = writeln!(
                out,
                "  geometric tolerance {} mm: {} items took inputs beyond 0.001 mm (up to {:.4} mm)",
                self.geometric_tolerance,
                deviations.len(),
                deviations.iter().copied().fold(0.0, f64::max)
            );
        }
        let _ = writeln!(
            out,
            "  parameters: {} imported, {} as values, {} renamed, {} skipped, {} mismatched",
            p.imported,
            p.literal.len(),
            p.renamed.len(),
            p.skipped.len(),
            p.mismatched.len()
        );
        // Parameters of the file the decoder could not read (mitcad#3357).
        if p.undecoded > 0 {
            let _ = writeln!(out, "  parameters not decoded: {}", p.undecoded);
        }
        if self.history.states > 0 && self.history.not_used {
            let _ = writeln!(
                out,
                "  ASM history: {} states, not used: the replay was not checked against them, \
                 and they did not choose the profiles, edges and bodies the decoded \
                 definitions leave open",
                self.history.states
            );
        } else if self.history.states > 0 {
            let _ = writeln!(
                out,
                "  ASM history: {} states, {} built, {} not rebuilt, {} items matched{}",
                self.history.states,
                self.history.built,
                self.history.unbuilt,
                self.history.matched,
                if self.history.reached_end {
                    ", reached the stored design"
                } else {
                    ""
                }
            );
        } else {
            let _ = writeln!(
                out,
                "  no ASM history: the replay is not verified step by step"
            );
        }
        let c = &self.components;
        if c.components + c.occurrences + c.external > 0 {
            let _ = writeln!(
                out,
                "  components: {} made, {} occurrences placed, {} of other documents ({} filled \
                 from their files){}",
                c.components,
                c.occurrences,
                c.external,
                c.linked,
                if c.placed_inside > 0 {
                    format!(
                        ", {} captured positions inside them placed",
                        c.placed_inside
                    )
                } else {
                    String::new()
                }
            );
            // What the design hides inside them (mitcad#2966).
            if c.hidden_inside_applied + c.hidden_inside_left_out > 0 {
                let _ = writeln!(
                    out,
                    "  occurrences inside components of other documents hidden as in the file: \
                     {} ({} not found)",
                    c.hidden_inside_applied, c.hidden_inside_left_out
                );
            }
        }
        if !self.references.is_empty() {
            let linked = self
                .references
                .iter()
                .filter(|r| r.status == "linked")
                .count();
            let _ = writeln!(
                out,
                "  documents referred to: {} linked from their files, {} not",
                linked,
                self.references.len() - linked
            );
            for r in &self.references {
                r.text(&mut out, 0);
            }
        }
        let a = &self.appearances;
        if !a.is_empty() {
            let _ = writeln!(
                out,
                "  appearances: bodies {}/{}, faces {}/{}, occurrence overrides {}/{}; {} \
                 appearances made; materials set {}/{} ({} materials, Mitcad's for {}); {} \
                 body records of bodies not in the stored design",
                a.bodies_set,
                a.bodies,
                a.faces_set,
                a.faces,
                a.overrides_set,
                a.overrides,
                a.appearances.len(),
                a.materials_set,
                a.materials,
                a.physical_materials.len(),
                a.physical_materials
                    .iter()
                    .filter(|m| m.mitcad.is_some())
                    .count(),
                a.not_in_design
            );
            if a.hidden > 0 {
                let _ = writeln!(
                    out,
                    "  hidden bodies: {}/{} of the file's hidden bodies hidden",
                    a.hidden_set, a.hidden
                );
            }
            if a.removed_left > 0 {
                let _ = writeln!(
                    out,
                    "  bodies the file took out of the design: {} still in it, hidden (their removals did not come in)",
                    a.removed_left
                );
            }
            if a.unnamed_hidden > 0 {
                let _ = writeln!(
                    out,
                    "  stored solids no body record names: {} hidden (no bodies of the design)",
                    a.unnamed_hidden
                );
            }
            if a.named + a.in_folders > 0 {
                let _ = writeln!(
                    out,
                    "  body names: {}/{} of the file's names kept, {}/{} bodies in their folders",
                    a.named_set, a.named, a.in_folders_set, a.in_folders
                );
            }
            for g in &a.gaps {
                let _ = writeln!(out, "    {g}");
            }
        }
        let b = &self.light_bulbs;
        b.write_summary(&mut out);
        if b.copied > 0 {
            let _ = writeln!(
                out,
                "  light bulbs of components of other documents: {} sketches and construction \
                 features copied, {} shown or hidden otherwise than in their documents",
                b.copied, b.copies_differ
            );
        }
        if b.carrier_planes > 0 {
            let _ = writeln!(
                out,
                "  planes made to carry sketches: {}, hidden",
                b.carrier_planes
            );
        }
        let j = &self.joints;
        if j.any() {
            let _ = writeln!(
                out,
                "  joints: {} as joints ({} sides on fixed frames, {} on components of other \
                 documents), {} kept as as-built joints, {} as-built joints, {} joint origins, {} \
                 grounded, {} freed again, {} captured positions, {} rigid groups, {} left out",
                j.joints,
                j.fixed_sides,
                j.inserted_sides,
                j.kept_as_built,
                j.as_built,
                j.origins,
                j.grounded,
                j.ungrounded,
                j.positions,
                j.rigid_groups,
                j.skipped
            );
        }
        let r = &self.relationships;
        if !r.is_empty() {
            let _ = writeln!(
                out,
                "  relationships: {} constraint sets, {} of {} constraints as rows ({} sides on \
                 fixed geometry, {} on components of other documents), {} tangent relationships, \
                 {} left out",
                r.sets,
                r.translated,
                r.rows,
                r.fixed_sides,
                r.inserted_sides,
                r.tangents,
                r.left_out.values().sum::<usize>()
            );
        }
        let s = &self.suppressed;
        if s.rolled_back_as_features + s.rolled_back_as_placeholders > 0 {
            let _ = writeln!(
                out,
                "  rolled back in the file: {} modeling items as features after the marker, {} \
                 as placeholders",
                s.rolled_back_as_features, s.rolled_back_as_placeholders
            );
        }
        if s.suppressed_as_features + s.suppressed_as_placeholders > 0 {
            let indirect = if s.suppressed_indirectly > 0 {
                format!(
                    " ({} of them through another suppressed item)",
                    s.suppressed_indirectly
                )
            } else {
                String::new()
            };
            let _ = writeln!(
                out,
                "  suppressed in the file: {} modeling items as suppressed features, {} as \
                 placeholders{indirect}",
                s.suppressed_as_features, s.suppressed_as_placeholders
            );
        }
        for item in &self.items {
            let features = if item.features.is_empty() {
                String::new()
            } else {
                format!(" -> {}", item.features.join(", "))
            };
            let verified = match item.verified {
                Some(true) => " (verified)",
                Some(false) => " (not verified)",
                None => "",
            };
            let features = match &item.component {
                Some(c) => format!("{features} in {c}"),
                None => features,
            };
            let _ = writeln!(
                out,
                "  {:>4} {:<24} {:<26} {:<10}{features}{verified}{}",
                item.index,
                truncate(&item.name, 24),
                truncate(&item.object_type, 26),
                item.outcome.as_str(),
                item.note
                    .as_deref()
                    .map_or(String::new(), |n| format!(": {n}"))
            );
            if let Some(retry) = &item.exact_retry {
                let _ = writeln!(out, "       {}", retry.text());
            }
            if let Some(d) = &item.deviation {
                let _ = writeln!(out, "       deviating result (not kept): {}", d.summary());
            }
        }
        if let Some(q) = &self.retry_question {
            let _ = writeln!(
                out,
                "  asked at {} what retries on the file's exact state do with the bodies that \
                 match it: {}",
                q.item,
                q.answer.as_str()
            );
        }
        for body in &self.bodies {
            let _ = match (&body.mitcad, body.volume_difference) {
                (Some(m), Some(dv)) => writeln!(
                    out,
                    "  body {}: {} {:.3} mm3, volume {:+.4} %{}",
                    body.file,
                    m,
                    body.mitcad_volume.unwrap_or_default(),
                    dv * 100.0,
                    body.max_deviation
                        .map_or(String::new(), |d| match body.deviation_in_part {
                            Some(part) => format!(
                                ", deviation {d:.4} mm (measured in part: {} of {} points{})",
                                part.measured,
                                part.points,
                                if part.every_face {
                                    ", every face"
                                } else {
                                    ", not every face"
                                }
                            ),
                            None => format!(", deviation {d:.4} mm"),
                        })
                ),
                _ => writeln!(
                    out,
                    "  body {}: {:.3} mm3, not in the replay",
                    body.file, body.file_volume
                ),
            };
        }
        for extra in &self.extra_bodies {
            let _ = writeln!(out, "  extra body in the replay: {extra}");
        }
        for cage in &self.form_cages {
            let body = cage.body.as_deref().unwrap_or("a Form body");
            let _ = match &cage.why {
                None => writeln!(out, "  control cage of {body}: opens as an editable Form"),
                Some(why) => writeln!(
                    out,
                    "  control cage of {body}: does not open as a Form, the body stays as stored: {why}"
                ),
            };
        }
        for warning in &self.warnings {
            let _ = writeln!(out, "  warning: {warning}");
        }
        out
    }
}

impl ImportReport {
    pub fn text(&self) -> String {
        self.designs.iter().map(DesignReport::text).collect()
    }
}

fn truncate(text: &str, width: usize) -> String {
    if text.chars().count() <= width {
        text.to_owned()
    } else {
        let mut t: String = text.chars().take(width - 1).collect();
        t.push('~');
        t
    }
}

#[cfg(test)]
mod notice_tests {
    use super::*;

    #[test]
    fn outcomes_map_onto_the_levels() {
        // (mitcad#1040) Partial and fallback items and skipped ones are
        // warnings; the import's notices from them are tested on a real
        // import in the import's `timeline_note_tests`.
        assert_eq!(Outcome::Parametric.level(), NoticeLevel::Info);
        assert_eq!(Outcome::Partial.level(), NoticeLevel::Warning);
        assert_eq!(Outcome::Fallback.level(), NoticeLevel::Warning);
        assert_eq!(Outcome::Skipped.level(), NoticeLevel::Warning);
    }

    /// (mitcad#1175) Final bodies that are not the stored ones are one
    /// warning naming them: past 0.01 % in volume (mitcad#1893: +0.0002 %
    /// is the same body), other faces, a stored body without a body in the
    /// replay, a replayed body the file does not store; within it, none.
    #[test]
    fn final_bodies_that_differ_are_a_warning() {
        let body = |file: &str, mitcad: Option<&str>, dv: f64, faces: (usize, usize)| BodyReport {
            file: file.to_owned(),
            file_volume: 1000.0,
            mitcad: mitcad.map(str::to_owned),
            mitcad_volume: mitcad.map(|_| 1000.0 * (1.0 + dv)),
            volume_difference: mitcad.map(|_| dv),
            file_faces: Some(faces.1),
            mitcad_faces: mitcad.map(|_| faces.0),
            ..BodyReport::default()
        };
        let mut report = DesignReport {
            bodies: vec![
                body("Body1", Some("F2.b0 Body1"), 5e-7, (5, 5)),
                body("Body2", Some("F5.b0 Body2"), -1e-6, (12, 12)),
                body("Body5", Some("F7.b0 Body5"), 2e-6, (8, 8)),
                body("Body6", Some("F8.b0 Body6"), -9e-5, (8, 8)),
            ],
            ..DesignReport::default()
        };
        assert_eq!(report.body_differences(), None);
        report.bodies.truncate(2);
        report.bodies[0].volume_difference = Some(1.5e-4);
        report.bodies[1].mitcad_faces = Some(40);
        report.bodies.push(body("Body3", None, 0.0, (6, 6)));
        report.extra_bodies.push("F9.b0 Body4".to_owned());
        assert_eq!(
            report.body_differences().as_deref(),
            Some(
                "the final bodies differ from those stored in the file: Body1: volume +0.0150 %; \
                 Body2: 40 faces against the file's 12; the file's Body3 is not in the replay; \
                 Body4 is not in the file"
            )
        );
        for k in 0..4 {
            report.extra_bodies.push(format!("F1{k}.b0 Extra{k}"));
        }
        assert!(
            report
                .body_differences()
                .unwrap()
                .ends_with("Extra0 is not in the file; and 3 more")
        );
    }

    /// (mitcad#4832) The file's splits and slivers are its faces: a body
    /// with the file's 97 faces less up to its 17 splits and slivers has
    /// the file's faces, and is no difference; one with fewer still, or
    /// with more than the file's, is.
    #[test]
    fn the_files_splits_and_slivers_are_its_faces() {
        let body = |mine: usize, splits: Option<usize>| BodyReport {
            file: "Body1".to_owned(),
            file_volume: 1000.0,
            mitcad: Some("F2.b0 Body1".to_owned()),
            mitcad_volume: Some(1000.0),
            volume_difference: Some(-5e-7),
            file_faces: Some(97),
            mitcad_faces: Some(mine),
            file_split_faces: splits,
            ..BodyReport::default()
        };
        assert_eq!(body(80, Some(17)).face_difference(), None);
        assert_eq!(body(90, Some(17)).face_difference(), None);
        assert_eq!(body(97, None).face_difference(), None);
        assert_eq!(body(79, Some(17)).face_difference(), Some((79, 97)));
        assert_eq!(body(80, None).face_difference(), Some((80, 97)));
        assert_eq!(body(98, Some(17)).face_difference(), Some((98, 97)));
        let report = |mine: usize| DesignReport {
            bodies: vec![body(mine, Some(17))],
            ..DesignReport::default()
        };
        assert_eq!(report(80).body_differences(), None);
        assert_eq!(
            report(79).body_differences().as_deref(),
            Some(
                "the final bodies differ from those stored in the file: Body1: 79 faces against the file's 97"
            )
        );
    }

    /// (mitcad#2966) A package's top design stores no solids of its own:
    /// each linked document carries the solids its file stores and those
    /// its import's bodies match by volume (within 0.1 %, as the Import
    /// Report's volume line counts them), in its report entry and its
    /// line of the text; a document that stores none says nothing.
    #[test]
    fn linked_documents_carry_their_stored_and_matching_solids() {
        let body = |mitcad: Option<&str>, dv: Option<f64>| BodyReport {
            file: "Body1".to_owned(),
            file_volume: 1000.0,
            mitcad: mitcad.map(str::to_owned),
            volume_difference: dv,
            ..BodyReport::default()
        };
        assert!(body(Some("F2.b0 Body1"), Some(5e-4)).matches_by_volume());
        assert!(body(Some("F2.b0 Body1"), Some(-9.9e-4)).matches_by_volume());
        assert!(!body(Some("F2.b0 Body1"), Some(2e-3)).matches_by_volume());
        assert!(!body(Some("F2.b0 Body1"), None).matches_by_volume());
        assert!(!body(None, None).matches_by_volume());

        let entry = |stored: usize, matching: usize| ReferenceReport {
            document: "urn:document:1".to_owned(),
            name: Some("Plate".to_owned()),
            status: "linked".to_owned(),
            occurrences: 2,
            stored_bodies: stored,
            matching_bodies: matching,
            ..ReferenceReport::default()
        };
        let report = DesignReport {
            references: vec![entry(3, 2), entry(0, 0)],
            ..DesignReport::default()
        };
        let text = report.text();
        let lines: Vec<&str> = text
            .lines()
            .filter(|l| l.contains("Plate: linked"))
            .collect();
        assert_eq!(lines.len(), 2, "{text}");
        assert!(
            lines[0].contains("; 2 of its 3 stored solids match by volume"),
            "{}",
            lines[0]
        );
        assert!(!lines[1].contains("stored solids"), "{}", lines[1]);
        let json = serde_json::to_value(&report.references).unwrap();
        assert_eq!(json[0]["stored_bodies"], 3);
        assert_eq!(json[0]["matching_bodies"], 2);
        assert!(json[1].get("stored_bodies").is_none());
        assert!(json[1].get("matching_bodies").is_none());
    }

    /// (mitcad#3690) A linked document's entry lists its own import's items
    /// one by one, as the design's `items` list its own: index, name, kind,
    /// outcome, component, the note and the note in plain words; the text
    /// names its partial items with their causes under its line (its
    /// fallbacks are listed already). A document with no items lists none.
    #[test]
    fn linked_documents_list_their_items_with_their_causes() {
        let item =
            |index: i64, name: &str, object_type: &str, outcome: Outcome, note: Option<&str>| {
                ItemReport {
                    index,
                    name: name.to_owned(),
                    object_type: object_type.to_owned(),
                    outcome,
                    features: vec![format!("F{index}")],
                    verified: None,
                    input_provenance: None,
                    change_difference: None,
                    geometric_check: None,
                    geometric_deviation: None,
                    note: note.map(str::to_owned),
                    component: (index == 3).then(|| "Bracket".to_owned()),
                    exact_retry: None,
                    deviation: None,
                    accepted_deviation: None,
                    seconds: None,
                    evaluated_seconds: None,
                    step_seconds: Vec::new(),
                    cleaned_faces: None,
                }
            };
        let partial_note = "sketch without 2 of its constraints: their entities are not in it";
        let own = DesignReport {
            label: "pkg.f3z!plate".to_owned(),
            items: vec![
                item(0, "Sketch1", "Sketch", Outcome::Partial, Some(partial_note)),
                item(1, "Extrude1", "ExtrudeFeature", Outcome::Parametric, None),
                item(
                    2,
                    "Fillet1",
                    "FilletFeature",
                    Outcome::Fallback,
                    Some("its edges are not in the replay"),
                ),
                item(
                    3,
                    "Joint1",
                    "Joint",
                    Outcome::Skipped,
                    Some("no geometry to import"),
                ),
            ],
            ..DesignReport::default()
        };
        let notes = own.item_notes();
        assert_eq!(notes.len(), 4);
        assert_eq!(notes[0].index, 0);
        assert_eq!(notes[0].name, "Sketch1");
        assert_eq!(notes[0].object_type, "Sketch");
        assert_eq!(notes[0].outcome, Outcome::Partial);
        assert_eq!(notes[0].note.as_deref(), Some(partial_note));
        assert_eq!(
            notes[0].note_message.as_deref(),
            Some(note_message(partial_note).as_str())
        );
        assert_eq!(notes[1].note, None);
        assert_eq!(notes[1].note_message, None);
        assert_eq!(notes[3].component.as_deref(), Some("Bracket"));

        let entry = ReferenceReport {
            document: "urn:document:1".to_owned(),
            name: Some("Plate".to_owned()),
            status: "linked".to_owned(),
            occurrences: 1,
            items: own
                .counts()
                .into_iter()
                .map(|(o, n)| (o.as_str().to_owned(), n))
                .collect(),
            fallbacks: vec!["Fillet1: its edges are not in the replay".to_owned()],
            item_notes: notes,
            ..ReferenceReport::default()
        };
        let empty = ReferenceReport {
            document: "urn:document:2".to_owned(),
            name: Some("Bolt".to_owned()),
            status: "linked".to_owned(),
            ..ReferenceReport::default()
        };
        let report = DesignReport {
            references: vec![entry, empty],
            ..DesignReport::default()
        };

        let json = serde_json::to_value(&report.references).unwrap();
        let listed = json[0]["item_notes"].as_array().expect("its items");
        assert_eq!(listed.len(), 4);
        assert_eq!(
            listed[0],
            serde_json::json!({
                "index": 0, "name": "Sketch1", "type": "Sketch", "outcome": "partial",
                "note": partial_note, "note_message": note_message(partial_note)
            })
        );
        assert_eq!(
            listed[1],
            serde_json::json!({
                "index": 1, "name": "Extrude1", "type": "ExtrudeFeature",
                "outcome": "parametric"
            })
        );
        assert_eq!(listed[2]["outcome"], "fallback");
        assert_eq!(listed[3]["outcome"], "skipped");
        assert_eq!(listed[3]["component"], "Bracket");
        assert_eq!(
            listed[3]["note_message"],
            note_message("no geometry to import")
        );
        // As many as its counts say.
        let counted: u64 = json[0]["items"]
            .as_object()
            .unwrap()
            .values()
            .map(|n| n.as_u64().unwrap())
            .sum();
        assert_eq!(counted, 4);
        assert!(json[1].get("item_notes").is_none());

        let text = report.text();
        let lines: Vec<&str> = text.lines().collect();
        let at = lines
            .iter()
            .position(|l| l.contains("Plate: linked"))
            .unwrap_or_else(|| panic!("{text}"));
        assert!(
            lines[at].contains("; its items: 1 parametric, 1 partial, 1 fallback, 1 skipped"),
            "{text}"
        );
        assert_eq!(
            lines[at + 1].trim(),
            "fallback: Fillet1: its edges are not in the replay"
        );
        assert_eq!(
            lines[at + 2].trim(),
            format!("partial: Sketch1: {partial_note}")
        );
        assert!(lines[at + 3].contains("Bolt: linked"), "{text}");
        assert_eq!(text.matches("partial: ").count(), 1, "{text}");
    }

    /// (mitcad#3318) What a replay came to, settled at its end: matching
    /// on its own; replaced where the last step brought stored bodies in,
    /// items fell back (the file's own base features aside) or the import
    /// was cut short, though every body then matches the file's; differing
    /// without fallbacks; not replayed when nothing came in as a feature.
    /// The message names places, never names.
    #[test]
    fn the_replay_result_tells_a_replaced_replay_from_a_matching_one() {
        let item =
            |index: i64, object_type: &str, outcome: Outcome, verified: Option<bool>| ItemReport {
                index,
                name: format!("Item{index}"),
                object_type: object_type.to_owned(),
                outcome,
                features: Vec::new(),
                verified,
                input_provenance: None,
                change_difference: None,
                geometric_check: None,
                geometric_deviation: None,
                note: None,
                component: None,
                exact_retry: None,
                deviation: None,
                accepted_deviation: None,
                seconds: None,
                evaluated_seconds: None,
                step_seconds: Vec::new(),
                cleaned_faces: None,
            };
        let body = |file: &str| BodyReport {
            file: file.to_owned(),
            file_volume: 1000.0,
            mitcad: Some(format!("F2.b0 {file}")),
            mitcad_volume: Some(1000.0),
            volume_difference: Some(0.0),
            ..BodyReport::default()
        };
        let design = |items: Vec<ItemReport>, replaced: Option<ReplacedReport>| {
            let mut report = DesignReport {
                label: "part.f3d".to_owned(),
                items,
                bodies: vec![body("Body1"), body("Body2"), body("Body3")],
                replaced,
                ..DesignReport::default()
            };
            report.settle_replay();
            report
        };
        let replayed = || {
            vec![
                item(0, "Sketch", Outcome::Parametric, None),
                item(1, "ExtrudeFeature", Outcome::Parametric, Some(true)),
                item(2, "FilletFeature", Outcome::Parametric, Some(false)),
            ]
        };

        // Matching on its own.
        let mut items = replayed();
        items[2].verified = Some(true);
        let matching = design(items, None);
        assert_eq!(matching.replay_result, ReplayResult::Matching);
        assert!(matching.replay_result.is_full());
        assert_eq!(matching.replaced, None);
        assert_eq!(
            matching.replay_message,
            "Replayed: the replay's own bodies match those stored in the file."
        );
        assert!(
            matching.text().starts_with(
                "part.f3d: 3 timeline items: 3 parametric, 0 partial, 0 fallback, 0 skipped; \
                 replay matches\n"
            ),
            "{}",
            matching.text()
        );

        // The last step brought stored bodies 2 and 3 in: every body matches
        // the file's, but the replay is not a full one.
        let swapped = ReplacedReport {
            bodies: vec![2, 3],
            taken_out: 1,
            ..ReplacedReport::default()
        };
        let replaced = design(replayed(), Some(swapped));
        assert_eq!(replaced.body_differences(), None);
        assert_eq!(replaced.replay_result, ReplayResult::Replaced);
        assert!(!replaced.replay_result.is_full());
        let r = replaced.replaced.as_ref().expect("where it was replaced");
        assert_eq!(r.bodies, vec![2, 3]);
        assert_eq!(r.first_deviation, Some(2));
        assert_eq!(
            replaced.replay_message,
            "Replayed, but the file's stored bodies replace results that differed: at the end, \
             stored bodies 2 and 3 of 3 came in. The replay first deviates from the file at \
             timeline item 2."
        );
        assert!(
            replaced.text().starts_with(
                "part.f3d: 3 timeline items: 3 parametric, 0 partial, 0 fallback, 0 skipped; \
                 replay replaced by stored bodies\n"
            ),
            "{}",
            replaced.text()
        );
        let json = serde_json::to_value(&replaced).unwrap();
        assert_eq!(json["replay_result"], "replaced");
        assert_eq!(json["replaced"]["bodies"], serde_json::json!([2, 3]));
        assert_eq!(json["replaced"]["first_deviation"], 2);

        // An item that fell back: replaced, from that item on.
        let mut items = replayed();
        items[2].verified = None;
        items[1].outcome = Outcome::Fallback;
        let fell = design(items, None);
        assert_eq!(fell.replay_result, ReplayResult::Replaced);
        assert_eq!(
            fell.replay_message,
            "Replayed, but the file's stored bodies replace results that differed: timeline item \
             1 came in as stored bodies. The replay first deviates from the file at timeline item \
             1."
        );

        // The file's own base feature comes in as stored bodies: not a
        // fallback of the replay.
        let mut items = replayed();
        items[2].verified = Some(true);
        items.push(item(3, "BaseFeature", Outcome::Fallback, None));
        assert_eq!(design(items, None).replay_result, ReplayResult::Matching);

        // No fallback asked: the bodies differ.
        let mut items = replayed();
        items[2].verified = Some(true);
        let mut differs = DesignReport {
            items,
            bodies: vec![body("Body1")],
            ..DesignReport::default()
        };
        differs.bodies[0].volume_difference = Some(0.01);
        differs.settle_replay();
        assert_eq!(differs.replay_result, ReplayResult::Differs);

        // Nothing replayed: the file's bodies came in as they are.
        let nothing = ReplacedReport {
            bodies: vec![1, 2, 3],
            nothing_replayed: true,
            ..ReplacedReport::default()
        };
        let not = design(
            vec![item(0, "Sketch", Outcome::Parametric, None)],
            Some(nothing),
        );
        assert_eq!(not.replay_result, ReplayResult::NotReplayed);
        assert_eq!(not.replaced, None);
        assert_eq!(
            not.replay_message,
            "Not replayed: the file's stored bodies came in as they are."
        );
    }

    /// (mitcad#5206) An import that did not use the history (`--no-verify`)
    /// says so: the history line names its states as not used, without
    /// the counts of states built and items matched, the replay message
    /// ends with the sentence that the replay may differ from the file,
    /// and the JSON carries `history.not_used`. With the history used,
    /// none of it.
    #[test]
    fn an_import_without_the_history_says_so() {
        let design = |not_used: bool| {
            let mut report = DesignReport {
                label: "part.f3d".to_owned(),
                items: vec![ItemReport {
                    index: 0,
                    name: "Item0".to_owned(),
                    object_type: "ExtrudeFeature".to_owned(),
                    outcome: Outcome::Parametric,
                    features: Vec::new(),
                    verified: None,
                    input_provenance: None,
                    change_difference: None,
                    geometric_check: None,
                    geometric_deviation: None,
                    note: None,
                    component: None,
                    exact_retry: None,
                    deviation: None,
                    accepted_deviation: None,
                    seconds: None,
                    evaluated_seconds: None,
                    step_seconds: Vec::new(),
                    cleaned_faces: None,
                }],
                bodies: vec![BodyReport {
                    file: "Body1".to_owned(),
                    file_volume: 1000.0,
                    mitcad: Some("F1.b0 Body1".to_owned()),
                    mitcad_volume: Some(1400.0),
                    volume_difference: Some(0.4),
                    ..BodyReport::default()
                }],
                history: HistoryReport {
                    states: 27,
                    not_used,
                    ..HistoryReport::default()
                },
                ..DesignReport::default()
            };
            report.settle_replay();
            report
        };
        let off = design(true);
        assert_eq!(off.replay_result, ReplayResult::Differs);
        assert_eq!(
            off.replay_message,
            format!(
                "Replayed, but its bodies differ from those stored in the file. {HISTORY_NOT_USED}"
            )
        );
        let text = off.text();
        assert!(
            text.contains("\n  ASM history: 27 states, not used: the replay was not checked"),
            "{text}"
        );
        assert!(!text.contains("items matched"), "{text}");
        let json = serde_json::to_value(&off).unwrap();
        assert_eq!(json["history"]["not_used"], true);

        let on = design(false);
        assert_eq!(
            on.replay_message,
            "Replayed, but its bodies differ from those stored in the file."
        );
        assert!(
            on.text()
                .contains("\n  ASM history: 27 states, 0 built, 0 not rebuilt, 0 items matched\n"),
            "{}",
            on.text()
        );
        assert!(
            serde_json::to_value(&on).unwrap()["history"]
                .get("not_used")
                .is_none()
        );
    }
}
