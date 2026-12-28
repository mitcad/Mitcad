// SPDX-License-Identifier: MIT
//! The derived whole-body Flat Pattern (mitcad#208).
//!
//! A Flat Pattern is a document item, not a timeline feature and not a body:
//! it is evaluated on demand from the body's current sheet state at the
//! timeline marker. Every bend is developed while the chosen panel stays
//! fixed; the outline is the union of all developed charts in that panel's
//! material coordinates, so it does not move with the body, and the bends
//! report their centre and tangent lines with their manufacturing data. The
//! developed solid validates the result; it is never added to the bodies.

use super::folded::develop::{
    bend_record, chart_coordinates, chart_point, check_overlaps, chord, domain_label, inverse,
    orient, planar_map, reconfigure, region_area, then,
};
use super::*;
use crate::kernel::Kernel;
use crate::recompute::Recomputed;
use serde_json::{Value, json};
use std::collections::BTreeMap;

/// Changes when the development or its output changes meaning.
pub const FLAT_VERSION: u32 = 1;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum FlatXAxis {
    /// The fixed panel's own material x axis.
    #[default]
    PanelX,
}

fn front() -> SheetReferenceSide {
    SheetReferenceSide::Front
}

/// The persistent settings of one body's Flat Pattern.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FlatPatternDef {
    /// The panel that stays fixed and defines the 2D frame.
    pub stationary: PanelId,
    #[serde(default)]
    pub x_axis: FlatXAxis,
    /// The material side the 2D drawing looks at, from outside the sheet
    /// ([`Self::seen_side`]); the other side mirrors it.
    #[serde(default = "front")]
    pub reference_side: SheetReferenceSide,
    /// The view shows the developed solid in place of the folded body
    /// (mitcad#210): a display choice, not part of the evaluation.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shown: bool,
    /// The order the bends are made in (mitcad#3124, Bend Order), first
    /// first; empty while it is the automatic order. Bends gone from the
    /// sheet are passed over and new ones follow
    /// ([`super::bend_order::numbered`]). Not part of the evaluation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bend_order: Vec<BendId>,
    /// The frame looks at the blank from the side `reference_side` names
    /// (mitcad#4967): from outside the sheet at that material surface,
    /// whichever way the fixed panel's material lies from its front. False
    /// for a Flat Pattern saved before it, which keeps the frame it had
    /// (the fixed panel's front frame, on the back surface with its x axis
    /// reversed for `back`): a panel whose material lies along its front
    /// frame's normal, as a Face's does, was seen from its other side.
    /// Editing the Flat Pattern ([`Self::keeps_frame`]) sets it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seen_side: bool,
    /// The face picked as the Fixed Face of a sheet whose one panel its
    /// feature builds itself (mitcad#5792: a Lofted Flange's, a Contour
    /// Roll's): the blank lies in the plane touching that face where its
    /// centroid's nearest point is (a lofted flange's flat facet itself),
    /// so that the face stays where it is. None, or a face the body no
    /// longer has: the chart's own frame (the plane touching it at its
    /// first ruling, or where the roll's blank starts).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<String>,
}

impl FlatPatternDef {
    /// Whether a `set_flat_pattern` that gives these settings keeps the
    /// item's frame (mitcad#4967): only one that changes none of them (a
    /// display choice, Show Flat Pattern). Any other edit gives the frame
    /// that looks from the Seen From side ([`Self::seen_side`]).
    pub fn keeps_frame(
        stationary: Option<PanelId>,
        x_axis: Option<FlatXAxis>,
        reference_side: Option<SheetReferenceSide>,
    ) -> bool {
        stationary.is_none() && x_axis.is_none() && reference_side.is_none()
    }
}

/// Whether a Flat Pattern's drawing mirrors its fixed panel's chart
/// (mitcad#4967): its frame's x axis reversed, so that the frame looks at
/// the blank from the side `def` names. The side's surface is seen from
/// outside the sheet: the front from against the material direction
/// (`front_to_back_sign` along the front frame's normal), the back from
/// along it. A Flat Pattern saved before (`seen_side` false) mirrors for
/// the back only, as it always did.
fn mirrors_chart(def: &FlatPatternDef, parity: MaterialParity) -> bool {
    let back = def.reference_side == SheetReferenceSide::Back;
    if !def.seen_side {
        return back;
    }
    // The eye along the front frame's normal: the front's for a material
    // lying against the normal, the back's for one lying along it.
    let eye_along_normal = back == (parity == MaterialParity::Positive);
    !eye_along_normal
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatLine {
    pub start: [f64; 2],
    pub end: [f64; 2],
}

/// A Tear bend relief's slit (mitcad#4052, `flat_tears`) as one cut line:
/// from the middle of its mouth on the outline to the middle of its bottom,
/// in flat coordinates, and its length.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatTear {
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub length: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatBend {
    pub bend: BendId,
    pub angle: f64,
    pub radius: f64,
    pub k_factor: f64,
    pub allowance: f64,
    /// `up` when the bend's inside is on the viewed reference side.
    pub direction: &'static str,
    /// Lines at `u = BA/2`, clipped to the bend's remaining material.
    pub centerlines: Vec<FlatLine>,
    /// Lines at `u = 0` and `u = BA`, clipped likewise.
    pub tangents: Vec<FlatLine>,
    /// A kerf bend's slit lattice (mitcad#1939): the slits across its
    /// developed strip, clipped to its material; empty for other bends.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub slits: Vec<FlatLine>,
    /// The crease of a fold along a curved line (mitcad#6787): its lines
    /// and arcs on the material, in place of centre lines (it is no
    /// press-brake bend: the bend order and the bend table leave it out);
    /// empty for other bends.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub crease: Vec<SegmentGeometry>,
    /// Its centre line is a curve drawn as short lines, in order along it
    /// (mitcad#6670: a Swept Flange's bend along a path that turns).
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub curved: bool,
}

/// A bead on the Flat Pattern (mitcad#2645): the blank stays flat, and the
/// bead is drawn as a form, its outline on its face and its centre lines,
/// in flat coordinates.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatBead {
    pub feature: crate::ids::FeatureUid,
    /// `up` when the bead stands out of the viewed side.
    pub direction: &'static str,
    pub outline: Vec<SegmentGeometry>,
    pub centerlines: Vec<SegmentGeometry>,
}

/// A punch's forms on the Flat Pattern (mitcad#3121): the blank stays
/// flat, and each form is drawn as the punch's `flat` says (formed, its
/// footprint, or a mark at its point), in flat coordinates.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatForm {
    pub feature: crate::ids::FeatureUid,
    /// The library form: `louver`, `dimple`, `knockout`, `lance`,
    /// `flanged_hole`.
    pub form: super::punch::PunchForm,
    /// `formed`, `footprint` or `mark`.
    pub flat: super::punch::PunchFlat,
    /// `up` when the forms stand out of the viewed side.
    pub direction: &'static str,
    /// The forms' points.
    pub points: Vec<[f64; 2]>,
    pub curves: Vec<SegmentGeometry>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FlatDomain {
    pub domain: SheetDomainRef,
    /// Chart coordinates to flat coordinates.
    pub to_flat: Isometry2,
}

/// An evaluated Flat Pattern.
#[derive(Debug, Clone)]
pub struct FlatPattern<S> {
    pub body: BodyUid,
    pub sheet_version: String,
    pub def: FlatPatternDef,
    pub thickness: f64,
    /// The flat 2D frame in the body's coordinates: on the fixed panel's
    /// surface the pattern is seen from, its normal towards the eye (outside
    /// the sheet, mitcad#4967; [`FlatPatternDef::seen_side`]).
    pub frame: SketchFrame,
    /// Closed outer contours, each followed by its holes, in flat coordinates.
    pub regions: Vec<MaterialRegion>,
    pub area: f64,
    pub volume: f64,
    pub bends: Vec<FlatBend>,
    /// A Lofted Flange's lines where its flat regions meet regions formed
    /// smooth (mitcad#2512), drawn on their own layer.
    pub facet_lines: Vec<FlatLine>,
    /// The sheet's beads (mitcad#2645), drawn on their own layer.
    pub beads: Vec<FlatBead>,
    /// The sheet's punched forms (mitcad#3121), drawn on their own layer.
    pub forms: Vec<FlatForm>,
    /// Its Tear bend reliefs' slits (mitcad#4052), each one cut line; the
    /// outline keeps their notches.
    pub tears: Vec<FlatTear>,
    /// Its bends' tangent lines as a drawing's Tangent Edges draw them
    /// (mitcad#5719, [`FlatPattern::drawn_tangents`]): on the material,
    /// each once.
    pub tangent_lines: Vec<FlatLine>,
    pub domains: Vec<FlatDomain>,
    /// The developed configuration the outline came from.
    pub developed: SheetState,
    /// The developed solid, for display; not a body of the design.
    pub solid: S,
}

/// Why there is no usable Flat Pattern: `unavailable`, `invalid` or
/// `blocked`, with the reasons. A sheet that is not valid says why in the
/// user's terms (`diagnostics`, shown in the Browser's Flat Pattern row:
/// the feature by its name, mitcad#1636); its stored diagnostics with the
/// features' ids are the `causes`, for agents. Every reason is in words
/// (mitcad#1639): the body is "this body", walls and features are named as
/// the timeline names them; the same reasons with the ids are the
/// `details`, for agents (empty when they say the same).
#[derive(Debug, Clone, PartialEq)]
pub struct FlatFailure {
    pub status: &'static str,
    pub diagnostics: Vec<String>,
    pub causes: Vec<SheetDiagnostic>,
    pub details: Vec<String>,
}

impl FlatFailure {
    fn new(status: &'static str, message: impl Into<String>) -> Self {
        Self {
            status,
            diagnostics: vec![message.into()],
            causes: Vec::new(),
            details: Vec::new(),
        }
    }

    /// A failure a person reads as `shown`, which agents read as `detail`
    /// with the ids (mitcad#1639).
    pub(crate) fn told(status: &'static str, shown: String, detail: String) -> Self {
        let details = if detail == shown {
            Vec::new()
        } else {
            vec![detail]
        };
        Self {
            status,
            diagnostics: vec![shown],
            causes: Vec::new(),
            details,
        }
    }

    /// A failure of the development, whose `message` may name walls by
    /// their ids (`panel F6 slot 0`) or carry other ids and points: a
    /// person reads the walls named by their features (`name_walls`) and
    /// the rest in words (the model's cleaner, `FeatureError::from_text`);
    /// agents read it as it was.
    fn named(status: &'static str, message: &str, name: &dyn Fn(FeatureUid) -> String) -> Self {
        use crate::notice::FeatureError;
        let shown = FeatureError::from_text(&name_walls(message, name)).message;
        let detail = FeatureError::from_text(message).agent_text().to_owned();
        Self::told(status, shown, detail)
    }

    /// The reasons as agents read them (mitcad#1639): with the ids of the
    /// body, its walls and the features that caused them.
    pub fn agent_reasons(&self) -> String {
        let mut reasons = if self.details.is_empty() {
            self.diagnostics.join("; ")
        } else {
            self.details.join("; ")
        };
        for cause in &self.causes {
            use std::fmt::Write as _;
            let _ = write!(reasons, " [{}: {}]", cause.feature, cause.message);
        }
        reasons
    }
}

/// The cache key of an evaluation: everything the result depends on.
/// `name` gives a feature's name and `noted` an import's note on it, which
/// the reason of a sheet that is not valid says (a renamed feature changes
/// it).
pub(crate) fn fingerprint<S>(
    result: &Recomputed<S>,
    body: BodyUid,
    def: &FlatPatternDef,
    name: &dyn Fn(FeatureUid) -> String,
    noted: &dyn Fn(FeatureUid) -> Option<String>,
) -> u128 {
    // Showing the pattern or its bend order changes nothing it is made
    // of.
    let def = &FlatPatternDef {
        shown: false,
        bend_order: Vec::new(),
        ..def.clone()
    };
    let mut fp = crate::fingerprint::Fingerprint::new("sheet-flat-v1");
    let state = result.sheets.get(&body);
    let rules = state.and_then(|s| result.sheet_rules.get(&s.value.rules));
    let key = json!({
        "body": body,
        "def": def,
        "flat": FLAT_VERSION,
        "algorithm": ALGORITHM_VERSION,
        "state": state.map(|s| format!("{:032x}", s.version)),
        "shape": result.bodies.get(&body).map(|b| format!("{:032x}", b.version)),
        "owner": result.owners.get(&body),
        "rules": rules.map(|r| format!("{:032x}", r.version)),
        "reason": state
            .filter(|s| s.value.status() != "valid")
            .map(|s| refusal_noted(&s.value, name, noted)),
        // The names a failed development's reasons give its walls and
        // overlays (mitcad#1639).
        "names": state.map(|s| {
            let features: std::collections::BTreeSet<FeatureUid> = s
                .value
                .charts
                .iter()
                .map(|p| match p.domain {
                    SheetDomainRef::Panel(id) => id.feature,
                    SheetDomainRef::Bend(id) => id.feature,
                })
                .chain(s.value.overlays.iter().map(|o| o.feature))
                .collect();
            features.into_iter().map(name).collect::<Vec<_>>()
        }),
    });
    serde_json::to_writer(&mut fp, &key).expect("flat key serializes");
    fp.finish()
}

/// The sheet state of a body that is current and valid at the marker.
fn current<S>(
    result: &Recomputed<S>,
    body: BodyUid,
    words: &FeatureWords<'_>,
) -> Result<(SheetState, f64, String), FlatFailure> {
    // In words for a person, the body's id for agents (mitcad#1639).
    let unavailable =
        |shown: &str, detail: String| FlatFailure::told("unavailable", shown.to_owned(), detail);
    let shape = result.bodies.get(&body).ok_or_else(|| {
        unavailable(
            "this body does not exist at the timeline marker",
            format!("body {body} does not exist at the timeline marker"),
        )
    })?;
    let state = result.sheets.get(&body).ok_or_else(|| {
        unavailable(
            "this body is not a sheet-metal body",
            format!("body {body} is not a sheet-metal body"),
        )
    })?;
    if state.value.shape_generation != format!("{:032x}", shape.version)
        || result.owners.get(&body) != Some(&state.value.owner)
    {
        return Err(FlatFailure::new(
            "unavailable",
            "sheet state does not match current geometry",
        ));
    }
    usable(state, result.sheet_rules.get(&state.value.rules), words)
}

/// A sheet state current with its geometry, as a Flat Pattern develops
/// it: valid, with its sheet rules as they were when it was made (`rules`,
/// those its rules feature has now) and charts of this algorithm; its
/// thickness and its version.
fn usable(
    state: &crate::recompute::Versioned<SheetState>,
    rules: Option<&crate::recompute::Versioned<crate::features::sheet::SheetRulesDef<f64>>>,
    words: &FeatureWords<'_>,
) -> Result<(SheetState, f64, String), FlatFailure> {
    let name = words.name;
    let status = state.value.status();
    if status != "valid" {
        return Err(FlatFailure {
            status: if status == "blocked" {
                "blocked"
            } else {
                "invalid"
            },
            // The one text a sheet feature's refusal says too (mitcad#1636).
            // An import's fallback names the import's own reason
            // (mitcad#3560).
            diagnostics: vec![refusal_noted(&state.value, name, words.noted)],
            causes: state
                .value
                .invalidated
                .iter()
                .chain(&state.value.blockers)
                .cloned()
                .collect(),
            details: Vec::new(),
        });
    }
    let rules = rules
        .filter(|r| format!("{:032x}", r.version) == state.value.rules_version)
        .ok_or_else(|| {
            FlatFailure::new(
                "invalid",
                "the sheet's rules changed; its domains are stale",
            )
        })?;
    if state.value.algorithm != ALGORITHM_VERSION || state.value.charts.is_empty() {
        return Err(FlatFailure::new(
            "invalid",
            "sheet material charts require recomputation",
        ));
    }
    Ok((
        state.value.clone(),
        rules.value.thickness,
        format!("{:032x}", state.version),
    ))
}

/// Why a sheet with an overlay has no Flat Pattern
/// ([`SheetState::overlay_said`]): the feature that made the overlay by its
/// name and what it does; its id for agents (mitcad#1639, mitcad#1942).
fn overlay_refusal(state: &SheetState, words: &FeatureWords<'_>) -> Result<(), FlatFailure> {
    match state.overlay_said("the Flat Pattern", words) {
        Some((shown, detail)) => Err(FlatFailure::told("invalid", shown, detail)),
        None => Ok(()),
    }
}

fn line(map: Isometry2, u: f64, interval: [f64; 2]) -> FlatLine {
    FlatLine {
        start: map.point([u, interval[0]]),
        end: map.point([u, interval[1]]),
    }
}

/// The Flat Pattern's settings `def` with a fixed panel the sheet `state`
/// has (mitcad#3407): where the fixed panel's feature gives the sheet no
/// panel any more, the sheet was made again (Convert to Sheet Metal on the
/// body an import's fallback stored, which the refusal of such a body
/// suggests), and its first panel is fixed, as for a new Flat Pattern; a
/// panel of a feature that still gives the sheet panels stays, so a wall
/// taken away is refused as before.
fn settled(state: &SheetState, def: &FlatPatternDef) -> FlatPatternDef {
    let panels: Vec<PanelId> = state
        .charts
        .iter()
        .filter_map(|c| match c.domain {
            SheetDomainRef::Panel(id) => Some(id),
            SheetDomainRef::Bend(_) => None,
        })
        .collect();
    let gone = !panels.iter().any(|p| p.feature == def.stationary.feature);
    match panels.iter().min() {
        Some(first) if gone => FlatPatternDef {
            stationary: *first,
            ..def.clone()
        },
        _ => def.clone(),
    }
}

/// Evaluates the Flat Pattern of `body` with `def` at the marker. `words`
/// name a feature, for the reason of a sheet that is not valid and the
/// walls a failed development names (mitcad#1639), and say what a fillet
/// or chamfer the sheet keeps does (mitcad#1942).
pub(crate) fn evaluate<K: Kernel>(
    kernel: &K,
    result: &Recomputed<K::Shape>,
    body: BodyUid,
    def: &FlatPatternDef,
    words: &FeatureWords<'_>,
) -> Result<FlatPattern<K::Shape>, FlatFailure> {
    let (state, thickness, sheet_version) = current(result, body, words)?;
    let picked = picked_point(kernel, result, body, def);
    develop(
        kernel,
        body,
        state,
        thickness,
        sheet_version,
        def,
        picked,
        words,
    )
}

/// What a folding of the body starts from beside its Flat Pattern
/// (mitcad#6759, [`super::folding`]): its sheet as it is folded at the
/// marker, its thickness, and where the Fixed Face of `def` lies.
pub(crate) fn folded_sheet<K: Kernel>(
    kernel: &K,
    result: &Recomputed<K::Shape>,
    body: BodyUid,
    def: &FlatPatternDef,
    words: &FeatureWords<'_>,
) -> Result<(SheetState, f64, Option<[f64; 3]>), FlatFailure> {
    let (state, thickness, _) = current(result, body, words)?;
    Ok((state, thickness, picked_point(kernel, result, body, def)))
}

/// Where the Fixed Face of `def` lies (mitcad#5792): the point of the face
/// nearest its centroid, on the body at the marker. None without a face,
/// or for a face the body no longer has (the chart's own frame is taken).
fn picked_point<K: Kernel>(
    kernel: &K,
    result: &Recomputed<K::Shape>,
    body: BodyUid,
    def: &FlatPatternDef,
) -> Option<[f64; 3]> {
    let name: crate::topo::FaceName = def.face.as_deref()?.parse().ok()?;
    let shape = &result.bodies.get(&body)?.value;
    let centroid = kernel.face_centroid(shape, &name).ok()?;
    kernel
        .face_point_normal(shape, &name, centroid)
        .ok()
        .map(|at| at.point)
}

/// The settings a new Flat Pattern item of a sheet gets: its first panel
/// fixed, that panel's x axis, seen from the front; None for a sheet
/// without a panel.
pub(crate) fn new_settings(state: &SheetState) -> Option<FlatPatternDef> {
    let stationary = state
        .charts
        .iter()
        .filter_map(|p| match p.domain {
            SheetDomainRef::Panel(id) => Some(id),
            SheetDomainRef::Bend(_) => None,
        })
        .min()?;
    Some(FlatPatternDef {
        stationary,
        x_axis: FlatXAxis::PanelX,
        reference_side: SheetReferenceSide::Front,
        shown: false,
        bend_order: Vec::new(),
        seen_side: true,
        face: None,
    })
}

/// The Flat Pattern of a body's sheet as a feature at its place in the
/// timeline reads it (mitcad#5629: a Measured Parameter of its boundary):
/// `state` the sheet there, current with the body's geometry, and `rules`
/// its sheet rules there; developed with the settings a new Flat Pattern
/// item gets ([`new_settings`]). The blank's lengths and areas are the
/// same with any settings: another fixed panel, x axis or side moves or
/// mirrors the blank, which keeps its sizes.
pub(crate) fn evaluate_state<K: Kernel>(
    kernel: &K,
    body: BodyUid,
    state: &crate::recompute::Versioned<SheetState>,
    rules: Option<&crate::recompute::Versioned<crate::features::sheet::SheetRulesDef<f64>>>,
    words: &FeatureWords<'_>,
) -> Result<FlatPattern<K::Shape>, FlatFailure> {
    let (state, thickness, sheet_version) = usable(state, rules, words)?;
    let def = new_settings(&state).ok_or_else(|| {
        FlatFailure::told(
            "invalid",
            "this sheet has no panel".to_owned(),
            format!("sheet {body} has no panel"),
        )
    })?;
    develop(
        kernel,
        body,
        state,
        thickness,
        sheet_version,
        &def,
        None,
        words,
    )
}

/// Develops a valid sheet state (`sheet_version` its version) with `def`,
/// its Fixed Face where `picked` is (mitcad#5792, [`picked_point`]).
#[allow(clippy::too_many_arguments)]
fn develop<K: Kernel>(
    kernel: &K,
    body: BodyUid,
    state: SheetState,
    thickness: f64,
    sheet_version: String,
    def: &FlatPatternDef,
    picked: Option<[f64; 3]>,
    words: &FeatureWords<'_>,
) -> Result<FlatPattern<K::Shape>, FlatFailure> {
    let name = words.name;
    let def = &settled(&state, def);
    let invalid = |m: String| FlatFailure::named("invalid", &m, name);
    overlay_refusal(&state, words)?;
    let fixed = SheetDomainRef::Panel(def.stationary);
    let fixed_embedding = state
        .charts
        .iter()
        .find(|p| p.domain == fixed)
        .map(|p| p.embedding.clone())
        .ok_or_else(|| {
            invalid(format!(
                "the fixed {} is not a material domain of this sheet",
                domain_label(fixed)
            ))
        })?;
    let mut developed = state.clone();
    // A curved panel's chart is its development already: laid in the
    // plane touching it (mitcad#2435).
    // A Lofted Flange's chart likewise (mitcad#2512). Either laid in the
    // plane touching the face picked as the Fixed Face (mitcad#5792).
    let curved_or_lofted =
        super::folded::curved::developed(&state, def.stationary, thickness, picked)
            .or_else(|| super::folded::lofted::developed(&state, def.stationary, thickness, picked))
            // A sheet with a Swept Flange, the flange laid flat beside the
            // face it is formed from (mitcad#6670).
            .or_else(|| super::folded::swept::developed(&state, def.stationary, thickness, picked));
    let fixed_embedding = match curved_or_lofted {
        Some(result) => {
            developed = result.map_err(invalid)?;
            developed
                .charts
                .iter()
                .find(|p| p.domain == fixed)
                .map(|p| p.embedding.clone())
                .ok_or_else(|| invalid("the curved panel was not developed".into()))?
        }
        None => {
            let all: BTreeMap<BendId, bool> = state.bends.iter().map(|b| (b.id, true)).collect();
            reconfigure(&mut developed, thickness, def.stationary, &all).map_err(invalid)?;
            // A contour roll joined to the sheet (mitcad#3216): its blank in
            // the plane where it starts.
            super::folded::roll::develop_joined(&mut developed).map_err(invalid)?;
            fixed_embedding
        }
    };
    let mirror = Isometry2 {
        origin: [0.0, 0.0],
        x_axis: [-1.0, 0.0],
        y_axis: [0.0, 1.0],
    };
    // Seen from the side the settings name (mitcad#4967): the fixed
    // panel's chart mirrored where its front frame looks from the other
    // side.
    let parity = match &fixed_embedding {
        SheetEmbedding::Plane {
            front_to_back_sign, ..
        } => *front_to_back_sign,
        _ => MaterialParity::Positive,
    };
    let mirrored = mirrors_chart(def, parity);
    let view = |map: Isometry2| if mirrored { then(map, mirror) } else { map };
    let mut domains = Vec::new();
    for patch in &developed.charts {
        // One plane and one front side: anything else is not a flat pattern.
        let map = planar_map(&patch.embedding, &fixed_embedding).map_err(|e| {
            invalid(format!(
                "{} does not develop flat: {e}",
                domain_label(patch.domain)
            ))
        })?;
        domains.push(FlatDomain {
            domain: patch.domain,
            to_flat: map,
        });
    }
    check_overlaps(kernel, &developed).map_err(invalid)?;
    let front_maps: BTreeMap<_, _> = domains.iter().map(|d| (d.domain, d.to_flat)).collect();
    let subject = developed
        .charts
        .iter()
        .find(|p| p.domain == fixed)
        .expect("fixed chart");
    let tools: Vec<MaterialRegion> = developed
        .charts
        .iter()
        .filter(|p| p.domain != fixed)
        .flat_map(|p| super::folded::mapped_regions(&p.regions, front_maps[&p.domain]))
        .collect();
    let mut outline = subject.regions.clone();
    if !tools.is_empty() {
        let union = kernel
            .sheet_trim_domain(&SheetTrimSpec {
                operation: SheetTrimOperation::Union,
                domains: &[TrimDomain {
                    domain: fixed,
                    regions: subject.regions.clone(),
                    to_operation: Isometry2::IDENTITY,
                }],
                tools: &tools,
                seams: &[],
                tolerance: TOLERANCE,
            })
            .map_err(|e| invalid(format!("the developed outline: {e}")))?;
        outline = union
            .domains
            .iter()
            .flat_map(|d| &d.regions)
            .map(|r| MaterialRegion {
                loops: r
                    .loops
                    .iter()
                    .map(|l| MaterialLoop {
                        edges: l
                            .edges
                            .iter()
                            .map(|e| MaterialEdge {
                                piece: e
                                    .lineage
                                    .first()
                                    .map(|s| match &s.source {
                                        TrimSource::Domain { boundary } => boundary.piece.clone(),
                                        TrimSource::Tool { piece } => piece.clone(),
                                    })
                                    .unwrap_or_else(|| {
                                        super::folded::generated(body.feature, e.token)
                                    }),
                                curve: e.curve.clone(),
                            })
                            .collect(),
                    })
                    .collect(),
            })
            .collect();
    }
    for region in &mut outline {
        orient(region).map_err(invalid)?;
    }
    // A pattern laid flat by triangulation whose strip is split into fans
    // touching at points has a region of each fan (mitcad#2600); any other
    // pattern is one region.
    let pieces = if developed.approximation.is_some() {
        subject.regions.len().max(1)
    } else {
        1
    };
    if outline.len() != pieces {
        return Err(invalid(format!(
            "the developed material forms {} separate regions",
            outline.len()
        )));
    }
    let mut area = 0.0;
    for region in &outline {
        area += region_area(region).map_err(invalid)?;
    }
    let regions = if mirrored {
        super::folded::mapped_regions(&outline, mirror)
    } else {
        outline
    };
    // Each Tear's slit as one cut line (mitcad#4052).
    let tears = super::flat_tears::tears(&regions);
    let mut bends = Vec::new();
    for b in &state.bends {
        let record = bend_record(&state, b.id, thickness).map_err(invalid)?;
        let domain = SheetDomainRef::Bend(b.id);
        let patch = developed
            .charts
            .iter()
            .find(|p| p.domain == domain)
            .ok_or_else(|| invalid(format!("{} has no material chart", domain_label(domain))))?;
        let map = view(front_maps[&domain]);
        let ba = record.allowance;
        // Tangent lines lie on chart seams; clip them just inside the strip.
        let inset = 1e-6 * ba.max(1.0);
        let lines = |u: f64, at: f64| -> Result<Vec<FlatLine>, FlatFailure> {
            Ok(chord(&patch.regions, at)
                .map_err(invalid)?
                .into_iter()
                .map(|i| line(map, u, i))
                .collect())
        };
        let mut tangents = lines(0.0, inset)?;
        tangents.extend(lines(ba, ba - inset)?);
        let inside_front = record.folded_embedding.inner_is_front;
        bends.push(FlatBend {
            bend: b.id,
            angle: record.signed_angle,
            radius: record.radius,
            k_factor: record.k_factor,
            allowance: ba,
            direction: if inside_front == (def.reference_side == SheetReferenceSide::Front) {
                "up"
            } else {
                "down"
            },
            centerlines: lines(ba / 2.0, ba / 2.0)?,
            tangents,
            slits: match &b.lattice {
                Some(lattice) => {
                    let mut slits = Vec::new();
                    for (row, u) in lattice.rows(ba).into_iter().enumerate() {
                        let intervals = chord(&patch.regions, u).map_err(invalid)?;
                        slits.extend(
                            lattice
                                .row(row, &intervals)
                                .into_iter()
                                .map(|i| line(map, u, i)),
                        );
                    }
                    slits
                }
                None => Vec::new(),
            },
            crease: Vec::new(),
            curved: false,
        });
    }
    // The crease of a fold along a curved line (mitcad#6787), sharp: no
    // material is taken up in it.
    let mut creases: Vec<(PanelId, SegmentGeometry)> = Vec::new();
    if let Some(crease) = super::folded::creased::crease(&state) {
        let (panel, e, lines) = crease.map_err(invalid)?;
        let map = view(front_maps[&SheetDomainRef::Panel(panel)]);
        let lines: Vec<SegmentGeometry> = lines
            .iter()
            .map(|g| super::bead::mapped_geometry(g, map))
            .collect();
        creases.extend(lines.iter().map(|g| (panel, g.clone())));
        let inside_front = e.angle < 0.0;
        bends.push(FlatBend {
            bend: BendId {
                feature: e.fold,
                slot: 0,
            },
            angle: e.angle,
            radius: 0.0,
            k_factor: 0.0,
            allowance: 0.0,
            direction: if inside_front == (def.reference_side == SheetReferenceSide::Front) {
                "up"
            } else {
                "down"
            },
            centerlines: Vec::new(),
            tangents: Vec::new(),
            slits: Vec::new(),
            crease: lines,
            curved: false,
        });
    }
    // A Lofted Flange's folds between facets are its bend lines, the lines
    // where its flat regions meet formed ones its facet lines
    // (mitcad#2512).
    let mut facet_lines = Vec::new();
    for patch in &state.charts {
        let SheetEmbedding::Lofted(lofted) = &patch.embedding else {
            continue;
        };
        let map = view(front_maps[&patch.domain]);
        let SheetDomainRef::Panel(panel) = patch.domain else {
            continue;
        };
        let mut slot = 0;
        for l in &lofted.lines {
            let flat = FlatLine {
                start: map.point(l.start),
                end: map.point(l.end),
            };
            if !l.fold {
                facet_lines.push(flat);
                continue;
            }
            // A bend of the rules' radius (mitcad#2560): its allowance the
            // arc at the K-factor from its inside, its tangent lines.
            bends.push(FlatBend {
                bend: BendId {
                    feature: panel.feature,
                    slot,
                },
                angle: l.angle,
                radius: l.radius,
                k_factor: lofted.k_factor,
                allowance: if l.radius > 0.0 {
                    l.angle.abs() * (l.radius + lofted.k_factor * thickness)
                } else {
                    0.0
                },
                direction: if l.inside_front == (def.reference_side == SheetReferenceSide::Front) {
                    "up"
                } else {
                    "down"
                },
                centerlines: vec![flat],
                tangents: l
                    .tangents
                    .iter()
                    .map(|t| FlatLine {
                        start: map.point(t[0]),
                        end: map.point(t[1]),
                    })
                    .collect(),
                slits: Vec::new(),
                crease: Vec::new(),
                curved: false,
            });
            slot += 1;
        }
    }
    // A Contour Roll's arcs are bends across its blank, from the roll's
    // start to its end (mitcad#3126): each at the K-factor from its inside.
    // Their tangent lines divide the roll's faces of the developed solid
    // (mitcad#5719), by its panel.
    let mut rolled_tangents: Vec<(PanelId, FlatLine)> = Vec::new();
    for patch in &state.charts {
        let SheetEmbedding::Rolled(rolled) = &patch.embedding else {
            continue;
        };
        let SheetDomainRef::Panel(panel) = patch.domain else {
            continue;
        };
        let map = view(front_maps[&patch.domain]);
        let length = rolled.length();
        let across = |y: f64| FlatLine {
            start: map.point([0.0, y]),
            end: map.point([length, y]),
        };
        let mut slot = 0;
        for piece in &rolled.pieces {
            let Some(rho) = piece.radius() else {
                continue;
            };
            // The material towards the arc's centre: its inside is the back.
            let inside_front = rolled.material_left != (piece.sweep > 0.0);
            let radius = if inside_front { rho } else { rho - thickness };
            bends.push(FlatBend {
                bend: BendId {
                    feature: panel.feature,
                    slot,
                },
                angle: if inside_front {
                    -piece.sweep.abs()
                } else {
                    piece.sweep.abs()
                },
                radius,
                k_factor: rolled.k_factor,
                allowance: piece.to - piece.from,
                direction: if inside_front == (def.reference_side == SheetReferenceSide::Front) {
                    "up"
                } else {
                    "down"
                },
                centerlines: vec![across((piece.from + piece.to) / 2.0)],
                tangents: vec![across(piece.from), across(piece.to)],
                slits: Vec::new(),
                crease: Vec::new(),
                curved: false,
            });
            rolled_tangents.extend([(panel, across(piece.from)), (panel, across(piece.to))]);
            slot += 1;
        }
        // Along a path (mitcad#5243): each arc of the path rolls the whole
        // section, a bend across the blank from its one edge to the other
        // at the roll's start and end: its inside radius the section's
        // least distance from the arc's axis, its K-factor the neutral
        // radius's place across the section; its inside the side the
        // section faces the axis with in the middle of the blank.
        let width = rolled.width();
        let down = |x: f64| FlatLine {
            start: map.point([x, 0.0]),
            end: map.point([x, width]),
        };
        let back = rolled.back_normal(width / 2.0).unwrap_or([0.0, 0.0]);
        for run in rolled.path.iter().filter(|r| r.turn != 0.0) {
            let depth = run.outside - run.inside;
            // The axis lies to the path's left (+a) on a left turn: the
            // front faces it where the back turns away from it.
            let inside_front = back[0] * run.turn.signum() < 0.0;
            bends.push(FlatBend {
                bend: BendId {
                    feature: panel.feature,
                    slot,
                },
                angle: if inside_front {
                    -run.turn.abs()
                } else {
                    run.turn.abs()
                },
                radius: run.inside,
                k_factor: if depth > 0.0 {
                    (run.neutral_radius - run.inside) / depth
                } else {
                    0.0
                },
                allowance: run.to - run.from,
                direction: if inside_front == (def.reference_side == SheetReferenceSide::Front) {
                    "up"
                } else {
                    "down"
                },
                centerlines: vec![down((run.from + run.to) / 2.0)],
                tangents: vec![down(run.from), down(run.to)],
                slits: Vec::new(),
                crease: Vec::new(),
                curved: false,
            });
            rolled_tangents.extend([(panel, down(run.from)), (panel, down(run.to))]);
            slot += 1;
        }
    }
    // A Swept Flange's bends, along it and across it (mitcad#6670), formed
    // or laid flat by an Unfold.
    for (panel, swept) in super::folded::swept::flanges(&state) {
        let map = view(front_maps[&SheetDomainRef::Panel(panel)]);
        bends.extend(
            super::folded::swept::flat_bends(panel, swept, map, def.reference_side, &regions)
                .map_err(invalid)?,
        );
    }
    // Beads as forms on the flat blank (mitcad#2645).
    let mut beads = Vec::new();
    for overlay in &state.overlays {
        let SheetOverlayKind::Bead(bead) = &overlay.kind else {
            continue;
        };
        let domain = SheetDomainRef::Panel(bead.panel);
        let map = view(
            *front_maps
                .get(&domain)
                .ok_or_else(|| invalid("the face of a bead is not developed".into()))?,
        );
        let section = bead.section.section().map_err(invalid)?;
        let drawn = bead.outline(&section).map_err(invalid)?;
        let (outline, centre_lines) = if super::folded::bead::reaches_bend(&state, bead, &section)
            .map_err(invalid)?
        {
            // Across bends (mitcad#2748): through the bends' developed
            // strips onto the faces beyond, on the sheet's material.
            let to_bead = inverse(front_maps[&domain]);
            let maps: BTreeMap<SheetDomainRef, Isometry2> = front_maps
                .iter()
                .map(|(d, m)| (*d, then(*m, to_bead)))
                .collect();
            (
                super::folded::bead::on_sheet(&drawn, &state, &maps).map_err(invalid)?,
                super::folded::bead::on_sheet(&bead.centre_lines(), &state, &maps)
                    .map_err(invalid)?,
            )
        } else {
            // Drawn on the face's material only: a bead may run off the
            // face's edge or across a hole (mitcad#2682).
            let regions = &state
                .charts
                .iter()
                .find(|p| p.domain == domain)
                .ok_or_else(|| invalid("the face of a bead is not developed".into()))?
                .regions;
            (
                super::folded::bead::on_material(&drawn, regions).map_err(invalid)?,
                super::folded::bead::on_material(&bead.centre_lines(), regions).map_err(invalid)?,
            )
        };
        // The side it stands out of: its face's when it stands out.
        let raised = match bead.section.direction {
            super::bead::BeadDirection::Out => bead.side,
            super::bead::BeadDirection::In => match bead.side {
                SheetReferenceSide::Front => SheetReferenceSide::Back,
                SheetReferenceSide::Back => SheetReferenceSide::Front,
            },
        };
        beads.push(FlatBead {
            feature: overlay.feature,
            direction: if raised == def.reference_side {
                "up"
            } else {
                "down"
            },
            outline: outline
                .iter()
                .map(|g| super::bead::mapped_geometry(g, map))
                .collect(),
            centerlines: centre_lines
                .iter()
                .map(|g| super::bead::mapped_geometry(g, map))
                .collect(),
        });
    }
    // A punch's forms as the punch says, on the flat blank (mitcad#3121).
    let mut forms = Vec::new();
    for overlay in &state.overlays {
        let SheetOverlayKind::Punch(punch) = &overlay.kind else {
            continue;
        };
        let domain = SheetDomainRef::Panel(punch.panel);
        let map = view(
            *front_maps
                .get(&domain)
                .ok_or_else(|| invalid("the face of a punch is not developed".into()))?,
        );
        let drawn = punch.drawn().map_err(invalid)?;
        forms.push(FlatForm {
            feature: overlay.feature,
            form: punch.shape.form(),
            flat: punch.flat,
            direction: if punch.side == def.reference_side {
                "up"
            } else {
                "down"
            },
            points: punch.points.iter().map(|p| map.point(*p)).collect(),
            curves: drawn
                .iter()
                .map(|g| super::bead::mapped_geometry(g, map))
                .collect(),
        });
    }
    // The developed solid: one piece of material.
    let blank = |patches: &[SheetPatch], ports: &[ShapePort]| -> Result<K::Shape, FlatFailure> {
        let geometry = kernel
            .sheet_shape(
                &SheetShapeSpec {
                    thickness,
                    patches,
                    ports,
                    tolerance: TOLERANCE,
                },
                &format!("{}:flat", body),
            )
            .map_err(|e| invalid(format!("the developed solid: {e}")))?;
        let count = geometry.solids.len();
        match <[_; 1]>::try_from(geometry.solids) {
            Ok([one]) => Ok(one.shape),
            Err(_) => Err(invalid(format!("the developed solid has {count} pieces"))),
        }
    };
    // The fans of a strip split where its rails meet (mitcad#2600) touch at
    // points: they are pieces of material of their own, a blank of each
    // (the kernel builds no one sheet of material touching at a point,
    // which is no manifold sheet).
    let shapes: Vec<K::Shape> = if pieces > 1 {
        subject
            .regions
            .iter()
            .map(|region| {
                let piece = SheetPatch {
                    regions: vec![region.clone()],
                    ..subject.clone()
                };
                blank(std::slice::from_ref(&piece), &[])
            })
            .collect::<Result<_, _>>()?
    } else {
        vec![blank(&developed.charts, &developed.joins)?]
    };
    let volume = shapes
        .iter()
        .map(|s| kernel.mass_properties(s).map(|m| m.volume))
        .sum::<Result<f64, _>>()
        .unwrap_or(f64::NAN);
    let solid = match <[K::Shape; 1]>::try_from(shapes) {
        Ok([one]) => one,
        Err(shapes) => kernel
            .compound(&shapes)
            .map_err(|e| invalid(format!("the developed solid: {e}")))?,
    };
    let SheetEmbedding::Plane {
        front_frame,
        front_to_back_sign,
    } = fixed_embedding
    else {
        unreachable!("checked by the development");
    };
    // On the surface seen, its x axis reversed where the chart is mirrored
    // (mitcad#4967): its normal towards the eye.
    let origin = match def.reference_side {
        SheetReferenceSide::Front => front_frame.origin,
        SheetReferenceSide::Back => {
            let back = front_frame
                .normal()
                .map(|n| n * front_to_back_sign.sign() * thickness);
            std::array::from_fn(|i| front_frame.origin[i] + back[i])
        }
    };
    let frame = SketchFrame {
        origin,
        x_axis: if mirrored {
            front_frame.x_axis.map(|v| -v)
        } else {
            front_frame.x_axis
        },
        y_axis: front_frame.y_axis,
    };
    // A Contour Roll's straight and bent regions as faces of their own
    // (mitcad#5719), as the charts of a sheet's bends make them.
    let solid = split_at_tangents(
        kernel,
        body,
        solid,
        &frame,
        thickness,
        &regions,
        &rolled_tangents,
    )
    .map_err(invalid)?;
    // A curved fold's crease divides the blank's faces too (mitcad#6787), so
    // that the flat sheet shows it.
    // The other surface lies the thickness into the material from the one
    // seen, whichever way the frame's normal points.
    let into = front_to_back_sign.sign()
        * match def.reference_side {
            SheetReferenceSide::Front => thickness,
            SheetReferenceSide::Back => -thickness,
        };
    let behind = front_frame.normal().map(|n| n * into);
    let solid = split_at_creases(kernel, body, solid, &frame, behind, &creases).map_err(invalid)?;
    let tangent_lines = drawn_tangents(&regions, &bends);
    Ok(FlatPattern {
        body,
        sheet_version,
        def: def.clone(),
        thickness,
        frame,
        regions,
        area,
        volume,
        bends,
        facet_lines,
        beads,
        forms,
        tears,
        tangent_lines,
        domains: domains
            .into_iter()
            .map(|d| FlatDomain {
                to_flat: view(d.to_flat),
                ..d
            })
            .collect(),
        developed,
        solid,
    })
}

impl<S> FlatPattern<S> {
    /// The box of its outline in flat coordinates: lower left and upper
    /// right corners (the Sheet Metal list's flat size, mitcad#1980).
    pub fn bounds(&self) -> Option<([f64; 2], [f64; 2])> {
        super::folded::bounds(&SheetPatch {
            domain: SheetDomainRef::Panel(self.def.stationary),
            regions: self.regions.clone(),
            embedding: SheetEmbedding::Plane {
                front_frame: SketchFrame::XY,
                front_to_back_sign: MaterialParity::Positive,
            },
        })
        .ok()
    }

    pub fn json(&self) -> Value {
        let (min, max) = self.bounds().unwrap_or(([f64::NAN; 2], [f64::NAN; 2]));
        let mut value = json!({
            "body": self.body,
            "status": "valid",
            "sheet_version": self.sheet_version,
            "stationary": self.def.stationary,
            "x_axis": self.def.x_axis,
            "reference_side": self.def.reference_side,
            "thickness": self.thickness,
            "frame": {"origin": self.frame.origin, "x_axis": self.frame.x_axis,
                      "y_axis": self.frame.y_axis, "normal": self.frame.normal()},
            "regions": self.regions,
            "area": self.area,
            "volume": self.volume,
            "bounds": {"min": min, "max": max},
            "bends": self.bends,
            "facet_lines": self.facet_lines,
            "beads": self.beads,
            "forms": self.forms,
            "tears": self.tears,
            "domains": self.domains,
            "diagnostics": [],
        });
        // A pattern laid flat by triangulation says how approximate it is
        // (mitcad#2442).
        if let Some(approximation) = self.approximation() {
            value["approximation"] = approximation;
        }
        value
    }

    /// How a pattern laid flat by triangulation differs from its faces, with
    /// its fold lines in flat coordinates (mitcad#2442), or what the turns of
    /// a Swept Flange stretch and shrink ("method": "area", mitcad#6670);
    /// None for a pattern that is an exact development.
    pub fn approximation(&self) -> Option<Value> {
        if let Some(formed) = super::folded::swept::approximation(&self.developed) {
            return Some(formed);
        }
        let to_flat = self
            .domains
            .iter()
            .find(|d| d.domain == SheetDomainRef::Panel(self.def.stationary))
            .map(|d| d.to_flat);
        super::folded::triangulated::summary(
            &self.developed,
            to_flat,
            self.def.reference_side == SheetReferenceSide::Back,
        )
    }

    /// The flat position of a point of the body, or the body point of a flat
    /// position: the correspondence in both directions.
    pub fn locate(
        &self,
        current: &SheetState,
        flat: Option<[f64; 2]>,
        model: Option<[f64; 3]>,
    ) -> Result<Value, String> {
        // A pattern laid flat by triangulation is no exact development of
        // the body (mitcad#2442).
        if self.developed.approximation.is_some() {
            return Err(
                "the pattern is laid flat approximately, by triangulation: its points have no \
                 exact place on the body"
                    .into(),
            );
        }
        let membership = |patch: &SheetPatch, uv: [f64; 2]| -> bool {
            patch.regions.iter().any(|r| contains(r, uv))
        };
        for d in &self.domains {
            let developed = self
                .developed
                .charts
                .iter()
                .find(|p| p.domain == d.domain)
                .expect("developed chart");
            let Some(patch) = current.charts.iter().find(|p| p.domain == d.domain) else {
                continue;
            };
            let (uv, depth) = match (flat, model) {
                (Some(p), None) => (inverse(d.to_flat).point(p), 0.0),
                (None, Some(x)) => match chart_coordinates(&patch.embedding, x, self.thickness) {
                    Some(found) => found,
                    None => continue,
                },
                _ => return Err("give either a flat or a model point".into()),
            };
            if !(-1e-6..=self.thickness + 1e-6).contains(&depth) || !membership(developed, uv) {
                continue;
            }
            return Ok(json!({
                "domain": d.domain,
                "chart": uv,
                "depth": depth,
                "flat": d.to_flat.point(uv),
                "model": chart_point(&patch.embedding, uv, depth, self.thickness),
            }));
        }
        Err("the point is not on the sheet's material".into())
    }

    /// The body point of a flat position on the front surface of a wall or
    /// a bend the caller knows it is on (the Manufacturing Check,
    /// mitcad#7292: many points, each looked up once by its own outlines);
    /// None for a pattern laid flat by triangulation.
    pub fn front_point(
        &self,
        current: &SheetState,
        domain: SheetDomainRef,
        flat: [f64; 2],
    ) -> Option<[f64; 3]> {
        if self.developed.approximation.is_some() {
            return None;
        }
        let placed = self.domains.iter().find(|d| d.domain == domain)?;
        let patch = current.charts.iter().find(|p| p.domain == domain)?;
        let uv = inverse(placed.to_flat).point(flat);
        Some(chart_point(&patch.embedding, uv, 0.0, self.thickness))
    }
}

impl<S> FlatPattern<S> {
    /// Where a straight piece of the folded body, `from` to `to` (a
    /// cosmetic thread's axis), lies on the developed solid (mitcad#5757):
    /// carried with the planar panel whose material it crosses, as that
    /// panel is laid out flat, in the body's coordinates (where the
    /// developed solid is shown). The points `ring` from the axis where it
    /// crosses the panel's middle (a tapped hole's material around its
    /// thread) must all lie on that panel's material. None where no planar
    /// panel takes the piece: one on a bend or across a panel's edge, one
    /// along the sheet, or a pattern laid flat by triangulation, which has
    /// no exact place for its points (mitcad#2442).
    pub fn placed_axis(
        &self,
        current: &SheetState,
        from: [f64; 3],
        to: [f64; 3],
        ring: f64,
    ) -> Option<([f64; 3], [f64; 3])> {
        use mitcad_vec3::{add, cross, scale, sub, unit};
        if self.developed.approximation.is_some() || ring.is_nan() || ring <= 0.0 {
            return None;
        }
        let t = self.thickness;
        let axis = unit(sub(to, from))?;
        // Two directions square to the axis, for the ring's points.
        let helper = if axis[0].abs() < 0.9 {
            [1.0, 0.0, 0.0]
        } else {
            [0.0, 1.0, 0.0]
        };
        let u = unit(cross(axis, helper))?;
        let v = cross(axis, u);
        for patch in &current.charts {
            if !matches!(patch.domain, SheetDomainRef::Panel(_))
                || !matches!(patch.embedding, SheetEmbedding::Plane { .. })
            {
                continue;
            }
            let Some(developed) = self
                .developed
                .charts
                .iter()
                .find(|p| p.domain == patch.domain)
                .filter(|p| matches!(p.embedding, SheetEmbedding::Plane { .. }))
            else {
                continue;
            };
            let (Some((_, d0)), Some((_, d1))) = (
                chart_coordinates(&patch.embedding, from, t),
                chart_coordinates(&patch.embedding, to, t),
            ) else {
                continue;
            };
            // The piece crosses the panel's thickness, not along it.
            let (low, high) = (d0.min(d1), d0.max(d1));
            if high < -TOLERANCE || low > t + TOLERANCE || high - low <= TOLERANCE {
                continue;
            }
            let middle = (low.max(0.0) + high.min(t)) / 2.0;
            let centre = add(from, scale(sub(to, from), (middle - d0) / (d1 - d0)));
            let on_panel = (0..8).all(|k| {
                let angle = f64::from(k) * std::f64::consts::TAU / 8.0;
                let p = add(
                    centre,
                    add(scale(u, ring * angle.cos()), scale(v, ring * angle.sin())),
                );
                chart_coordinates(&patch.embedding, p, t)
                    .is_some_and(|(uv, _)| developed.regions.iter().any(|r| contains(r, uv)))
            });
            if !on_panel {
                continue;
            }
            let carry = |p: [f64; 3]| {
                chart_coordinates(&patch.embedding, p, t)
                    .map(|(uv, depth)| chart_point(&developed.embedding, uv, depth, t))
            };
            return Some((carry(from)?, carry(to)?));
        }
        None
    }
}

/// Point membership of a region, from dense samples of its exact curves.
pub(crate) fn contains(region: &MaterialRegion, p: [f64; 2]) -> bool {
    let mut inside = false;
    for l in &region.loops {
        let mut points = Vec::new();
        for e in &l.edges {
            let Ok(support) = e.curve.support() else {
                return false;
            };
            let n = if matches!(e.curve.geometry, SegmentGeometry::Line { .. }) {
                1
            } else {
                256
            };
            let (t0, t1) = (e.curve.range.first, e.curve.range.last);
            for i in 0..n {
                points.push(support.point(t0 + (t1 - t0) * f64::from(i) / f64::from(n)));
            }
        }
        // Points on a boundary belong to the material.
        if points
            .iter()
            .zip(points.iter().cycle().skip(1))
            .any(|(a, b)| segment_distance(*a, *b, p) <= 1e-7)
        {
            return true;
        }
        if crate::sketch::geometry::polygon_contains(&points, p) {
            inside = !inside;
        }
    }
    inside
}

/// How far to each side of a tangent line its material is looked for
/// (mitcad#5719): well above the 1e-7 within which [`contains`] counts a
/// point of the outline as material, well below any feature of a blank.
const TANGENT_SIDE: f64 = 1e-5;

/// Pieces of lines shorter than this (mm) are no lines of a drawing.
const TANGENT_PIECE: f64 = 1e-6;

impl<S> FlatPattern<S> {
    /// Its bends' tangent lines as a drawing's Tangent Edges show them
    /// (mitcad#5719), in flat coordinates ([`drawn_tangents`], worked out
    /// once with the pattern).
    pub fn drawn_tangents(&self) -> &[FlatLine] {
        &self.tangent_lines
    }
}

/// The bends' tangent lines a drawing shows (mitcad#5719): of every bend
/// that has a strip (not a kerf bend, whose slits stand in for it, nor a
/// sharp one of no allowance), only where material lies on both sides of
/// them ([`interior_lines`]), each once.
fn drawn_tangents(regions: &[MaterialRegion], bends: &[FlatBend]) -> Vec<FlatLine> {
    interior_lines(
        regions,
        bends
            .iter()
            .filter(|b| b.slits.is_empty() && b.allowance > TANGENT_PIECE)
            .flat_map(|b| &b.tangents),
    )
}

/// The lines where they run inside the material of `regions` (mitcad#5719):
/// each cut where it crosses an outline or a hole, a piece kept where there
/// is material on both its sides ([`TANGENT_SIDE`] away), so that no piece
/// runs over a cut-out or along the outline (a relief's bottom); each piece
/// once (two bends meeting at one tangent line, two arcs of a path one after
/// the other).
pub(crate) fn interior_lines<'a>(
    regions: &[MaterialRegion],
    lines: impl IntoIterator<Item = &'a FlatLine>,
) -> Vec<FlatLine> {
    let same = |p: [f64; 2], q: [f64; 2]| (p[0] - q[0]).hypot(p[1] - q[1]) <= TANGENT_PIECE;
    let mut out: Vec<FlatLine> = Vec::new();
    for line in lines {
        for piece in on_material(regions, line) {
            let known = out.iter().any(|o| {
                (same(o.start, piece.start) && same(o.end, piece.end))
                    || (same(o.start, piece.end) && same(o.end, piece.start))
            });
            if !known {
                out.push(piece);
            }
        }
    }
    out
}

/// The pieces of one line inside the material ([`interior_lines`]).
fn on_material(regions: &[MaterialRegion], line: &FlatLine) -> Vec<FlatLine> {
    let (a, b) = (line.start, line.end);
    let d = [b[0] - a[0], b[1] - a[1]];
    let length = d[0].hypot(d[1]);
    if length <= TANGENT_PIECE {
        return Vec::new();
    }
    let across = [-d[1] / length, d[0] / length];
    // Where the line crosses the outlines (their exact curves sampled as
    // `contains` samples them), as fractions of it.
    let mut cuts = vec![0.0, 1.0];
    for edge in regions.iter().flat_map(|r| &r.loops).flat_map(|l| &l.edges) {
        let Ok(support) = edge.curve.support() else {
            continue;
        };
        let n = if matches!(edge.curve.geometry, SegmentGeometry::Line { .. }) {
            1
        } else {
            256
        };
        let (t0, t1) = (edge.curve.range.first, edge.curve.range.last);
        let at = |i: u32| support.point(t0 + (t1 - t0) * f64::from(i) / f64::from(n));
        for i in 0..n {
            let (p, q) = (at(i), at(i + 1));
            let e = [q[0] - p[0], q[1] - p[1]];
            let det = d[0] * -e[1] + e[0] * d[1];
            if det.abs() <= 1e-12 * length * e[0].hypot(e[1]).max(1e-12) {
                continue;
            }
            let w = [p[0] - a[0], p[1] - a[1]];
            let t = (w[0] * -e[1] + e[0] * w[1]) / det;
            let s = (d[0] * w[1] - d[1] * w[0]) / det;
            if (-1e-12..=1.0 + 1e-12).contains(&t) && (-1e-9..=1.0 + 1e-9).contains(&s) {
                cuts.push(t.clamp(0.0, 1.0));
            }
        }
    }
    cuts.sort_by(f64::total_cmp);
    let point = |t: f64| [a[0] + t * d[0], a[1] + t * d[1]];
    let inside = |p: [f64; 2]| regions.iter().any(|r| contains(r, p));
    let mut out: Vec<FlatLine> = Vec::new();
    let mut open: Option<f64> = None;
    let mut last = 0.0;
    for pair in cuts.windows(2) {
        let (t0, t1) = (pair[0], pair[1]);
        if (t1 - t0) * length <= TANGENT_PIECE {
            continue;
        }
        let m = point((t0 + t1) / 2.0);
        let side = |sign: f64| {
            [
                m[0] + sign * TANGENT_SIDE * across[0],
                m[1] + sign * TANGENT_SIDE * across[1],
            ]
        };
        if inside(side(1.0)) && inside(side(-1.0)) {
            // A piece running on from the last one is one line with it.
            if open.is_none() || (t0 - last) * length > TANGENT_PIECE {
                if let Some(from) = open {
                    out.push(FlatLine {
                        start: point(from),
                        end: point(last),
                    });
                }
                open = Some(t0);
            }
            last = t1;
        }
    }
    if let Some(from) = open {
        out.push(FlatLine {
            start: point(from),
            end: point(last),
        });
    }
    out
}

/// The developed solid with the faces of each Contour Roll's panel divided
/// at its bends' tangent lines (mitcad#5719): its straight and bent regions
/// faces of their own (`#k` pieces of the panel's front and back), as the
/// charts of a sheet's bends make them; the solid's shape is the same.
/// `tangents` are in flat coordinates, which `frame` places on the surface
/// the pattern is seen from; the other surface lies the thickness behind
/// it. Only the lines inside the material divide ([`interior_lines`]).
fn split_at_tangents<K: Kernel>(
    kernel: &K,
    body: BodyUid,
    solid: K::Shape,
    frame: &SketchFrame,
    thickness: f64,
    regions: &[MaterialRegion],
    tangents: &[(PanelId, FlatLine)],
) -> Result<K::Shape, String> {
    let mut panels: Vec<PanelId> = tangents.iter().map(|(p, _)| *p).collect();
    panels.sort();
    panels.dedup();
    let (x, y) = (frame.x_axis, frame.y_axis);
    let n = [
        x[1] * y[2] - x[2] * y[1],
        x[2] * y[0] - x[0] * y[2],
        x[0] * y[1] - x[1] * y[0],
    ];
    let size = (n[0] * n[0] + n[1] * n[1] + n[2] * n[2]).sqrt();
    if size <= 0.0 {
        return Err("the Flat Pattern has no frame".into());
    }
    // The other surface: behind the one seen, away from the eye.
    let behind = n.map(|v| -v / size * thickness);
    let place = |p: [f64; 2], depth: f64| -> [f64; 3] {
        std::array::from_fn(|i| frame.origin[i] + p[0] * x[i] + p[1] * y[i] + depth * behind[i])
    };
    let mut solid = solid;
    for panel in panels {
        let lines = interior_lines(
            regions,
            tangents.iter().filter(|(p, _)| *p == panel).map(|(_, l)| l),
        );
        if lines.is_empty() {
            continue;
        }
        let mut chains = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            for (side, depth) in [("seen", 0.0), ("behind", 1.0)] {
                chains.push(vec![crate::sweeps::PathCurve {
                    name: format!("tangent {i} {side}"),
                    curve: crate::kernel::Curve3::Line {
                        start: place(line.start, depth),
                        end: place(line.end, depth),
                    },
                }]);
            }
        }
        let faces = ["sheet_front", "sheet_back"]
            .iter()
            .map(|role| {
                format!("{}:{role}({})", panel.feature, panel.slot)
                    .parse::<crate::topo::FaceName>()
                    .map_err(|e| format!("the faces of the rolled blank: {e}"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        solid = kernel
            .split_faces_along_curves(body.feature, &solid, &faces, &chains, false)
            .map_err(|e| {
                format!(
                    "the rolled blank's faces could not be divided at its bends: {}",
                    crate::notice::user_message(&e.to_string())
                )
            })?;
    }
    Ok(solid)
}

/// The developed solid with its panel's faces divided along the crease of a
/// fold along a curved line (mitcad#6787), `creases` in flat coordinates, as
/// [`split_at_tangents`] divides a roll's; `behind` leads from the surface
/// seen to the other one.
fn split_at_creases<K: Kernel>(
    kernel: &K,
    body: BodyUid,
    solid: K::Shape,
    frame: &SketchFrame,
    behind: [f64; 3],
    creases: &[(PanelId, SegmentGeometry)],
) -> Result<K::Shape, String> {
    use crate::kernel::Curve3;
    let Some((panel, _)) = creases.first() else {
        return Ok(solid);
    };
    let normal = frame.normal();
    let mut chains = Vec::new();
    for (i, (_, piece)) in creases.iter().enumerate() {
        for (side, depth) in [("seen", 0.0), ("behind", 1.0)] {
            let place = |p: [f64; 2]| -> [f64; 3] {
                let at = frame.point(p);
                std::array::from_fn(|k| at[k] + depth * behind[k])
            };
            let curve = match piece {
                SegmentGeometry::Line { start, end } => Curve3::Line {
                    start: place(*start),
                    end: place(*end),
                },
                SegmentGeometry::Arc {
                    center,
                    radius,
                    start_angle,
                    end_angle,
                } => Curve3::Conic {
                    center: place(*center),
                    normal,
                    x_axis: frame.x_axis,
                    major: *radius,
                    minor: *radius,
                    start: *start_angle,
                    end: *end_angle,
                    closed: false,
                },
                _ => return Err("the crease has a curve that is no line or arc".into()),
            };
            chains.push(vec![crate::sweeps::PathCurve {
                name: format!("crease {i} {side}"),
                curve,
            }]);
        }
    }
    let faces = ["sheet_front", "sheet_back"].map(|role| {
        crate::topo::FaceName::new(
            panel.feature,
            role,
            Some(crate::topo::RoleKey::Index(panel.slot)),
        )
    });
    kernel
        .split_faces_along_curves(body.feature, &solid, &faces, &chains, false)
        .map_err(|e| {
            format!(
                "the flat sheet's faces could not be divided at its crease: {}",
                crate::notice::user_message(&e.to_string())
            )
        })
}

fn segment_distance(a: [f64; 2], b: [f64; 2], p: [f64; 2]) -> f64 {
    use crate::sketch::geometry as g;
    let d = g::sub(b, a);
    let len = g::dot(d, d);
    let t = if len > 0.0 {
        (g::dot(g::sub(p, a), d) / len).clamp(0.0, 1.0)
    } else {
        0.0
    };
    g::dist(g::add(a, g::scale(d, t)), p)
}

/// The JSON of a failure; it has no usable export payload. The `causes`
/// (the sheet's stored diagnostics, with the features' ids) are for
/// agents; the `diagnostics` say why in words (mitcad#1636), the `details`
/// the same with the ids where they differ (mitcad#1639).
pub(crate) fn failure_json(body: BodyUid, failure: &FlatFailure) -> Value {
    let mut value =
        json!({"body": body, "status": failure.status, "diagnostics": failure.diagnostics});
    if !failure.causes.is_empty() {
        value["causes"] = json!(failure.causes);
    }
    if !failure.details.is_empty() {
        value["details"] = json!(failure.details);
    }
    value
}

#[cfg(test)]
#[path = "flat_tests.rs"]
mod tests;
