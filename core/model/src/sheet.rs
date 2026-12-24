// SPDX-License-Identifier: MIT
//! Immutable material domains paired with the current named body shape.

use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::notice::{Notice, NoticeLevel};
use crate::profile::{SegmentGeometry, SketchFrame};
use crate::transform::Transform;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

mod adapter;
// The sheet-domain adapter of ordinary features (mitcad#242).
mod rederive;
// Patterns and mirrors of sheet features (mitcad#242).
pub(crate) mod replay;
pub(crate) use adapter::planar_joins;
// Micrometre gaps of a sketch region's loop closed for a Face (mitcad#4267).
pub(crate) use adapter::close_loop_gaps;
// Methods of the kernel's sheet types that need the model (mitcad#777).
pub(crate) use adapter::{BoundedCurve2Ext, MaterialRegionExt, SheetPatchExt};
pub(crate) use rederive::adapt;
// Sheet Cut projected along the sketch's normal (mitcad#6262).
pub(crate) use rederive::projected_cut;
pub(crate) mod folded;
// Mirrors and patterns of sheet bodies, as new bodies or joined
// (mitcad#1450).
pub(crate) mod body_copy;
// The derived whole-body Flat Pattern (mitcad#208).
pub mod bend_table;
pub mod flat;
// The order a press brake makes the bends in (mitcad#3124).
pub mod bend_order;
// Its DXF drawing and picks resolved to semantic references (mitcad#210).
pub mod flat_dxf;
// A Tear bend relief's slit as one cut line (mitcad#4052).
pub(crate) mod flat_tears;
pub mod pick;
// Process profiles of sheet parts: metal, board, laser sheet (mitcad#1939).
pub mod process;
// The material charts the kernel's sheet operations take and give, below
// the model (mitcad#777).
pub use mitcad_model_base::sheet_charts::*;
// Beads: ribs pressed into a panel along sketch lines (mitcad#2645).
pub mod bead;
// Punch: library forms placed at points of a panel (mitcad#3121).
pub mod punch;
// Bend tables and unfold equations as allowance methods (mitcad#3122).
pub mod allowance_table;
// A cylindrical or conical face laid flat at its own size for Export Face
// as DXF (mitcad#4131).
pub mod developed_face;

pub const TOLERANCE: f64 = 1.0e-7;
pub const ALGORITHM_VERSION: u32 = 2;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetSegment {
    pub id: SheetCurveId,
    pub geometry: SegmentGeometry,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetLoop {
    pub segments: Vec<SheetSegment>,
}

/// First loop is the exterior, subsequent loops are holes. Curves are exact
/// sketch curves, not a sampled silhouette or a bounding rectangle.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetRegion {
    pub loops: Vec<SheetLoop>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetPlanarPatch {
    pub id: SheetDomainId,
    pub frame: SketchFrame,
    pub region: SheetRegion,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SheetReferenceSide {
    Front,
    Back,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetDiagnostic {
    pub feature: FeatureUid,
    pub message: String,
}

/// A change of a sheet's material its domains cannot hold (mitcad#242),
/// made again on the solid every sheet feature after it rebuilds.
/// `removed` is the volume it removed when it was made; a rebuild in which
/// it would remove more (material added later in its way) is refused.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetOverlay {
    pub feature: FeatureUid,
    #[serde(flatten)]
    pub kind: SheetOverlayKind,
    pub removed: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SheetOverlayKind {
    /// A straight cut (`sheet_cut` mode `straight`) whose walls are not
    /// normal to the material where it crosses a bend or an inclined panel:
    /// its profiles swept along `direction` from `start` to `end`.
    Straight {
        frame: SketchFrame,
        profiles: Vec<(crate::topo::RegionKey, SheetRegion)>,
        direction: [f64; 3],
        start: f64,
        end: f64,
    },
    /// An ordinary fillet or chamfer on the sheet (a countersink at a hole's
    /// edge, a rounded surface edge): the material it removed and added (its
    /// body before it against its result), moved by `placement` since.
    Change {
        placement: Transform,
        /// The body the feature changed, when it is not the sheet's own: a
        /// copy of a sheet body (a mirror or pattern of it) reads the
        /// change from the body it was made on (mitcad#1462).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        source: Option<BodyUid>,
    },
    /// A bead (mitcad#2645): a rib pressed into one flat panel, in the
    /// panel's chart, made again wherever the panel lies (unfolded too);
    /// it may run across the panel's bends onto the faces beyond
    /// (mitcad#2748).
    /// The sheet keeps its developed form: the Flat Pattern draws the bead
    /// as a form on its own layer. `removed` is the volume it removed
    /// less the volume it added when it was made; a rebuild that changes
    /// another volume (a later cut or material in its way) is refused.
    Bead(bead::SheetBead),
    /// A punch (mitcad#3121): library forms at points of one flat panel,
    /// in the panel's chart, made again wherever the panel lies. The sheet
    /// keeps its developed form: the Flat Pattern draws the forms on their
    /// own layer. `removed` as a bead's.
    Punch(punch::SheetPunch),
}

impl SheetOverlayKind {
    /// Whether the sheet keeps its developed form with it: a bead or a
    /// punch lies in its panel's chart and is drawn on the Flat Pattern.
    pub fn develops(&self) -> bool {
        matches!(self, SheetOverlayKind::Bead(_) | SheetOverlayKind::Punch(_))
    }
}

/// A corner gap of the sheet (mitcad#2098): two panels cut apart where
/// they would meet, the gap between them. Convert to Sheet Metal records
/// one at each rip, a flange on several edges one at each corner between
/// its walls. A later flange on several edges treats two edge ends that
/// face each other across a recorded gap as one corner; a gap is never
/// guessed from distances.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetGap {
    /// The two panels on either side of the gap.
    pub panels: [PanelId; 2],
    /// The corner's line in the folded sheet: the rip's edge, or the line
    /// in the flange's bisecting plane along its walls from where their
    /// roots meet.
    pub line: [[f64; 3]; 2],
    /// The corner gap (mm) the panels were cut apart by.
    pub width: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetState {
    pub schema: u32,
    pub algorithm: u32,
    pub body: BodyUid,
    pub owner: ComponentUid,
    /// Hex fingerprint of the exact shape paired with these domains.
    pub shape_generation: String,
    pub rules: FeatureUid,
    pub rules_version: String,
    pub panels: Vec<SheetPlanarPatch>,
    #[serde(default)]
    pub charts: Vec<SheetPatch>,
    #[serde(default)]
    pub bends: Vec<BendDomain>,
    #[serde(default)]
    pub joins: Vec<ShapePort>,
    #[serde(default)]
    pub opened: Vec<OpenedBend>,
    /// Curved panels laid flat by an Unfold of their own (mitcad#3393).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opened_panels: Vec<OpenedPanel>,
    #[serde(default)]
    pub lineage: Vec<CurveLineage>,
    /// Straight cuts the domains cannot hold (mitcad#242), in order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overlays: Vec<SheetOverlay>,
    /// The corner gaps between panels (mitcad#2098); a sheet saved before
    /// them has none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<SheetGap>,
    pub invalidated: Option<SheetDiagnostic>,
    pub blockers: Vec<SheetDiagnostic>,
    /// A sheet laid flat approximately, by triangulation (mitcad#2442):
    /// its one chart is the pattern, not the folded faces.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approximation: Option<SheetApproximation>,
}

/// How a sheet laid flat by triangulation (mitcad#2442,
/// `folded/triangulated.rs`) differs from its faces, and the lines the
/// triangulation folds it along. Lengths are mm at the neutral surface;
/// the lines are in its chart's coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetApproximation {
    /// The triangles laid flat.
    pub triangles: u32,
    /// The largest difference between a length along the pattern's edges
    /// and the same length along the faces' edges.
    pub edges: f64,
    /// The largest difference between a length across the pattern (along
    /// a line of the faces between their edges, a triangle's side, a
    /// diagonal not laid) and the same length on the faces.
    pub across: f64,
    /// The strip closes on itself and is opened at a seam.
    pub seam: bool,
    /// The triangulation's fold lines: where its triangles meet at an
    /// angle (radians; positive: folded towards the front).
    pub folds: Vec<SheetFold>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetFold {
    pub start: [f64; 2],
    pub end: [f64; 2],
    pub angle: f64,
}

impl SheetState {
    pub fn status(&self) -> &'static str {
        if self.invalidated.is_some() {
            "invalid"
        } else if !self.blockers.is_empty() {
            "blocked"
        } else {
            "valid"
        }
    }

    /// Its diagnostics as notices (mitcad#1040), each about the feature
    /// that made it: what invalidated the sheet (its flat state is gone:
    /// an error) and what blocks it (a warning).
    pub fn notices(&self) -> Vec<Notice> {
        let notice = |level, d: &SheetDiagnostic| {
            Notice::new(level, d.message.as_str()).with_target(d.feature)
        };
        self.invalidated
            .iter()
            .map(|d| notice(NoticeLevel::Error, d))
            .chain(
                self.blockers
                    .iter()
                    .map(|d| notice(NoticeLevel::Warning, d)),
            )
            .collect()
    }

    pub(crate) fn transformed(&self, transform: &Transform) -> Self {
        let mut next = self.clone();
        for panel in &mut next.panels {
            panel.frame = transform.apply_frame(&panel.frame);
        }
        for chart in &mut next.charts {
            chart.embedding = chart.embedding.transformed(transform);
        }
        // A panel laid flat folds back where the body is now (mitcad#3393).
        for opened in &mut next.opened_panels {
            opened.folded = opened.folded.transformed(transform);
        }
        for bend in &mut next.bends {
            if let SheetEmbedding::Cylinder(cylinder) =
                SheetEmbedding::Cylinder(bend.folded_embedding.clone()).transformed(transform)
            {
                bend.folded_embedding = cylinder;
            }
        }
        for gap in &mut next.gaps {
            gap.line = gap.line.map(|p| transform.apply_point(p));
        }
        for overlay in &mut next.overlays {
            match &mut overlay.kind {
                SheetOverlayKind::Straight {
                    frame, direction, ..
                } => {
                    *frame = transform.apply_frame(frame);
                    *direction = transform.apply_vector(*direction);
                }
                SheetOverlayKind::Change { placement, .. } => {
                    *placement = transform.after(placement);
                }
                // In its panel's chart, which moves with the charts.
                SheetOverlayKind::Bead(_) | SheetOverlayKind::Punch(_) => {}
            }
        }
        next
    }

    /// Why the sheet has no developed form: a change it keeps as an overlay
    /// (mitcad#242), as a failure's text (mitcad#1942): a person reads the
    /// feature that made it by its name and what it does (`Fillet3 rounds
    /// edges of the sheet's faces`), agents read its id in the detail.
    /// `what` is what needs the developed form ("sheet Unfold").
    pub(crate) fn overlay_refusal(
        &self,
        what: &str,
        words: &FeatureWords<'_>,
    ) -> Result<(), String> {
        match self.overlay_said(what, words) {
            Some((shown, detail)) => Err(crate::notice::FeatureError::new(shown)
                .with_detail(detail)
                .text()),
            None => Ok(()),
        }
    }

    /// The refusal of [`SheetState::overlay_refusal`] as a person reads it
    /// and as agents read it, with the feature's id; None without an
    /// overlay. One whole sentence per kind of overlay, so that each is
    /// translated as one.
    pub(crate) fn overlay_said(
        &self,
        what: &str,
        words: &FeatureWords<'_>,
    ) -> Option<(String, String)> {
        // A bead keeps the developed form (mitcad#2645).
        let o = self.overlays.iter().find(|o| !o.kind.develops())?;
        let feature = (words.name)(o.feature);
        let shown = match (&o.kind, (words.edges)(o.feature)) {
            (SheetOverlayKind::Straight { .. }, _) => format!(
                "{what} needs the sheet's developed form, which {feature} does not have \
                 (a straight cut through a bend or an inclined panel)"
            ),
            (SheetOverlayKind::Change { .. }, EdgeChange::Rounds) => format!(
                "{what} needs the sheet's developed form, but {feature} rounds edges of the \
                 sheet's faces, which cannot be flattened; only corners through the thickness \
                 unfold"
            ),
            (SheetOverlayKind::Change { .. }, EdgeChange::Bevels) => format!(
                "{what} needs the sheet's developed form, but {feature} bevels edges of the \
                 sheet's faces, which cannot be flattened; only corners through the thickness \
                 unfold"
            ),
            // Corners through the thickness the flat outline could not take
            // (mitcad#3456): the explicit tool says why for each corner.
            (SheetOverlayKind::Change { .. }, EdgeChange::RoundsCorners) => format!(
                "{what} needs the sheet's developed form, but {feature} rounds corners through \
                 the thickness that the sheet's flat outline could not take, so they cannot be \
                 flattened; Corner Round on the same corners says why"
            ),
            (SheetOverlayKind::Change { .. }, EdgeChange::BevelsCorners) => format!(
                "{what} needs the sheet's developed form, but {feature} bevels corners through \
                 the thickness that the sheet's flat outline could not take, so they cannot be \
                 flattened; Corner Chamfer on the same corners says why"
            ),
            // A bead or a punch is never found above.
            (SheetOverlayKind::Change { .. }, EdgeChange::Other)
            | (SheetOverlayKind::Bead(_) | SheetOverlayKind::Punch(_), _) => format!(
                "{what} needs the sheet's developed form, but {feature} repeats a fillet or \
                 chamfer on edges of the sheet's faces, which cannot be flattened; only corners \
                 through the thickness unfold"
            ),
        };
        // Agents read the same words with the feature's id (the CLI's and
        // MCP's error text, `FeatureError::agent_text`); a straight cut's
        // as it always read.
        let detail = match o.kind {
            SheetOverlayKind::Straight { .. } => format!(
                "{what} needs the sheet's developed form, which {} does not have (a straight cut through a bend or an inclined panel)",
                o.feature
            ),
            SheetOverlayKind::Change { .. }
            | SheetOverlayKind::Bead(_)
            | SheetOverlayKind::Punch(_) => {
                format!("{shown} (the overlay of {})", o.feature)
            }
        };
        Some((shown, detail))
    }
}

/// What a feature that left a fillet or chamfer on the sheet does to its
/// edges, for the refusal that names it (mitcad#1942).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EdgeChange {
    /// A fillet.
    Rounds,
    /// A chamfer.
    Bevels,
    /// Another feature (a pattern or mirror that repeats one).
    Other,
    /// A fillet whose picked edges are all corners of panels through the
    /// thickness (mitcad#3456).
    RoundsCorners,
    /// A chamfer whose picked edges are all such corners.
    BevelsCorners,
}

impl EdgeChange {
    /// What `def`, the feature's definition, does to edges.
    pub(crate) fn of<P>(def: &crate::features::FeatureDef<P>) -> Self {
        match def {
            crate::features::FeatureDef::Fillet(f) => {
                if f.sets
                    .iter()
                    .all(|s| !s.all_edges && s.faces.is_empty() && thickness_corners(&s.edges))
                    && !f.sets.is_empty()
                {
                    Self::RoundsCorners
                } else {
                    Self::Rounds
                }
            }
            crate::features::FeatureDef::Chamfer(c) => {
                if c.sets
                    .iter()
                    .all(|s| !s.all_edges && s.faces.is_empty() && thickness_corners(&s.edges))
                    && !c.sets.is_empty()
                {
                    Self::BevelsCorners
                } else {
                    Self::Bevels
                }
            }
            _ => Self::Other,
        }
    }
}

/// Whether every edge of `edges` (one at least) is a corner of a panel
/// through the thickness: the edge between two walls of one panel
/// (mitcad#3456).
pub(crate) fn thickness_corners(edges: &[crate::topo::EdgeName]) -> bool {
    !edges.is_empty()
        && edges.iter().all(|edge| {
            let Some((a, b)) = pick::edge_faces(&edge.to_string()) else {
                return false;
            };
            match (pick::parse_face(&a), pick::parse_face(&b)) {
                (
                    Some(pick::PickedFace::Wall(SheetDomainRef::Panel(p), _)),
                    Some(pick::PickedFace::Wall(SheetDomainRef::Panel(q), _)),
                ) => p == q,
                _ => false,
            }
        })
}

/// How the sheet's refusals name features (mitcad#1942, the rule of
/// mitcad#1327): `name` gives a feature's name as the timeline shows it,
/// `edges` what a feature does to the sheet's edges, `noted` the note an
/// import left on a feature (the Flat Pattern names an import's fallback's
/// own reason, mitcad#3560; none where no note is at hand).
pub(crate) struct FeatureWords<'a> {
    pub name: &'a dyn Fn(FeatureUid) -> String,
    pub edges: &'a dyn Fn(FeatureUid) -> EdgeChange,
    pub noted: &'a dyn Fn(FeatureUid) -> Option<String>,
}

/// Every replacement either supplies domains, deliberately transforms them,
/// or invalidates them. Absence also invalidates an existing sheet entry.
// (One change per changed body and feature: the size of a set state is not
// worth a box at every construction site.)
#[allow(clippy::large_enum_variant)]
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum SheetChange {
    Set(SheetState),
    Transform(Transform),
    Invalidate(String),
    Remove,
}

pub(crate) type SheetStates = BTreeMap<BodyUid, crate::recompute::Versioned<SheetState>>;
pub(crate) type SheetRules =
    BTreeMap<FeatureUid, crate::recompute::Versioned<crate::features::sheet::SheetRulesDef<f64>>>;

fn version(state: &SheetState) -> u128 {
    let mut fp = crate::fingerprint::Fingerprint::new("sheet-state-v1");
    serde_json::to_writer(&mut fp, state).expect("sheet state serializes");
    fp.finish()
}

const ORDINARY_MODELLING: &str =
    "ordinary modeling replaced this body without a sheet-domain adapter";

/// The reason an invalidation stored, without the adapter's wording
/// (mitcad#1628): what about the feature's result the sheet cannot hold.
pub(crate) fn user_reason(message: &str) -> String {
    if message == ORDINARY_MODELLING {
        return "the feature has no sheet-metal form".into();
    }
    [
        rederive::NOT_DERIVED,
        rederive::NOT_DERIVED_ADDED,
        rederive::NOT_DERIVED_STORED,
    ]
    .iter()
    .find_map(|start| message.strip_prefix(start)?.strip_prefix(": "))
    .unwrap_or(message)
    .to_string()
}

/// Why a sheet that is not valid cannot be used, in the user's terms
/// (mitcad#1628, mitcad#1636, the rule of mitcad#1327): the feature that
/// took its sheet meaning away (or blocks it) by its name, and the stored
/// reason with walls named by their features, and what the person can do
/// (mitcad#3407): a change that removed material points to Sheet Cut,
/// which cuts across bends and keeps the sheet; one that added material to
/// the sheet's own features that add it; an import's fallback, the body
/// its file stores in place of an item it could not rebuild, says so,
/// that the feature's import note gives the import's reason, and that
/// Convert to Sheet Metal can make the finished part sheet metal again.
/// Changes the adapter did not look at (no sheet-metal form) keep the
/// pointer to Sheet Cut. `name` gives a
/// feature's name as the timeline shows it. The one text both a sheet
/// feature's refusal (`EvalContext::require_sheet`) and the Flat Pattern's
/// reason (`flat::evaluate`, the Browser's Flat Pattern row) say; the ids
/// stay in the stored diagnostics (`sheet_state`, the Flat Pattern's
/// `causes`).
pub(crate) fn refusal(state: &SheetState, name: &dyn Fn(FeatureUid) -> String) -> String {
    refusal_noted(state, name, &|_| None)
}

/// [`refusal`] where the notes an import left on features are at hand
/// (`noted`, the Flat Pattern's reason, mitcad#3560): an import's fallback
/// names the import's own reason for not rebuilding the item (its note's,
/// [`stood_in_reason`]), the specific blocker, in place of pointing to the
/// note.
pub(crate) fn refusal_noted(
    state: &SheetState,
    name: &dyn Fn(FeatureUid) -> String,
    noted: &dyn Fn(FeatureUid) -> Option<String>,
) -> String {
    let named = |message: &str| name_walls(message, name);
    if let Some(d) = &state.invalidated {
        let reason = user_reason(&d.message);
        let feature = name(d.feature);
        if d.message.starts_with(rederive::NOT_DERIVED_STORED)
            && let Some(why) = noted(d.feature).as_deref().and_then(stood_in_reason)
        {
            return named(&format!(
                "this body is no longer sheet metal: the import could not rebuild {feature} \
                 ({why}) and took the body the file stores for it, which its sheet metal cannot \
                 hold ({reason}); to unfold the finished part, convert it with Convert to Sheet \
                 Metal"
            ));
        }
        if d.message.starts_with(rederive::NOT_DERIVED_STORED) {
            return named(&format!(
                "this body is no longer sheet metal: the import could not rebuild {feature} and \
                 took the body the file stores for it, which its sheet metal cannot hold \
                 ({reason}); the feature's import note says why it was not rebuilt; to unfold \
                 the finished part, convert it with Convert to Sheet Metal"
            ));
        }
        if d.message.starts_with(rederive::NOT_DERIVED_ADDED) {
            return named(&format!(
                "this body is no longer sheet metal: {feature} changed it in a way its sheet \
                 metal cannot hold ({reason}); to add material to sheet metal, use Face, Flange \
                 or Extend instead"
            ));
        }
        return named(&format!(
            "this body is no longer sheet metal: {feature} changed it in a way its sheet metal \
             cannot hold ({reason}); to cut across bends, use Sheet Cut instead"
        ));
    }
    match state.blockers.first() {
        Some(d) => named(&format!(
            "this body's sheet metal is blocked: {} failed on it",
            name(d.feature)
        )),
        None => "this body's sheet metal is valid".to_string(),
    }
}

/// The import's reason in the note of a base feature that stands in for
/// items of a file (`Stands in for Flange4 (sheet walls Flange4 (bend) and
/// Flange4 (bend 4) pass through each other. Make the Corner Gap larger,
/// ...)`, the imports' shared wording, mitcad#170): the first item's reason
/// in its brackets, its first sentence only (the advice after it is the
/// flange's, not the Flat Pattern's). None for a note without one.
pub(crate) fn stood_in_reason(note: &str) -> Option<String> {
    // (The note's opening words, put together: no message of their own.)
    let opening = ["Stands", "in", "for "].join(" ");
    let rest = &note[note.find(&opening)?..];
    let open = rest.find('(')?;
    let mut depth = 0_usize;
    let mut close = None;
    for (i, c) in rest[open..].char_indices() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    close = Some(open + i);
                    break;
                }
            }
            _ => {}
        }
    }
    let inner = &rest[open + 1..close?];
    let first = inner.split(". ").next().unwrap_or(inner);
    let reason = first.trim().trim_end_matches('.').trim();
    (!reason.is_empty()).then(|| reason.to_owned())
}

/// A message with the walls it names (`panel F6 slot 0`, `bend F4 slot 0`:
/// two walls that meet, mitcad#1409) named by their features as the
/// timeline shows them: `SheetFlange3`, a further wall `SheetFlange3 (wall
/// 2)`, a bend `SheetFlange1 (bend)`. `name` gives a feature's name.
pub(crate) fn name_walls(message: &str, name: &dyn Fn(FeatureUid) -> String) -> String {
    each_wall(message, &mut |panel, feature, slot| {
        let feature_name = name(feature);
        match (panel, slot) {
            (true, 0) => feature_name,
            (true, k) => format!("{feature_name} (wall {})", k + 1),
            (false, 0) => format!("{feature_name} (bend)"),
            (false, k) => format!("{feature_name} (bend {})", k + 1),
        }
    })
}

/// A refusal of a sheet operation as a failure's text (mitcad#1942, the
/// rule of mitcad#1327, as the Flat Pattern's reasons of mitcad#1639): a
/// person reads the walls it names (`panel F6 slot 1`) by their features as
/// the timeline names them (`SheetFlange2 (wall 2)`, [`name_walls`]) and
/// other features (`open by F7`) by their names, the rest in words (the
/// model's cleaner); the walls are its places, painted on hover; agents
/// read the text as it was, with the ids. A text that already carries its
/// places and detail (a [`crate::notice::FeatureError`]'s) is kept as its
/// maker wrote it.
pub(crate) fn worded(message: &str, name: &dyn Fn(FeatureUid) -> String) -> String {
    use crate::notice::{FeatureError, PLACED_TAIL};
    if message.contains(PLACED_TAIL) {
        return message.to_owned();
    }
    let shown = FeatureError::from_text(&name_features(&name_walls(message, name), name));
    FeatureError {
        message: shown.message,
        places: shown.places,
        detail: String::new(),
    }
    .with_places(walls_named(message).into_iter().map(wall_place))
    .with_detail(message)
    .text()
}

/// The front face of a panel or a bend: where a refusal that names the
/// wall paints it (mitcad#1877, mitcad#1942).
pub(crate) fn wall_place(domain: SheetDomainRef) -> crate::notice::NoticePlace {
    crate::notice::NoticePlace::face(match domain {
        SheetDomainRef::Panel(p) => format!("{}:sheet_front({})", p.feature, p.slot),
        SheetDomainRef::Bend(b) => format!("{}:sheet_bend_front({})", b.feature, b.slot),
    })
}

/// A message with the features it names by their ids (`open by F7`)
/// named as the timeline shows them (mitcad#1942). Only a whole word is a
/// feature's id: a topological name (`F2:top`, `E{F2:a|F3:b}`) or a body's
/// uid (`F3.b0`) is left to the cleaner, which takes it out into places.
fn name_features(message: &str, name: &dyn Fn(FeatureUid) -> String) -> String {
    let bytes = message.as_bytes();
    let word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let mut named = String::with_capacity(message.len());
    let mut copied = 0;
    let mut i = 0;
    while i < bytes.len() {
        let starts = bytes[i] == b'F' && (i == 0 || (!word(bytes[i - 1]) && bytes[i - 1] != b'.'));
        if !starts {
            i += 1;
            continue;
        }
        let end = i
            + 1
            + bytes[i + 1..]
                .iter()
                .take_while(|b| b.is_ascii_digit())
                .count();
        let next = bytes.get(end).copied();
        let after = bytes.get(end + 1).copied();
        let id = end > i + 1
            && !next.is_some_and(word)
            && next != Some(b':')
            && !(next == Some(b'.') && after == Some(b'b'));
        let parsed = id
            .then(|| message[i + 1..end].parse::<u64>().ok())
            .flatten();
        if let Some(uid) = parsed {
            named.push_str(&message[copied..i]);
            named.push_str(&name(FeatureUid(uid)));
            copied = end;
        }
        i = end.max(i + 1);
    }
    named.push_str(&message[copied..]);
    named
}

/// The walls a message names (`panel F6 slot 0`, `bend F4 slot 0`), in
/// their order: the domains of a refusal of two walls that meet
/// (mitcad#1877, their places).
pub(crate) fn walls_named(message: &str) -> Vec<SheetDomainRef> {
    let mut walls = Vec::new();
    each_wall(message, &mut |panel, feature, slot| {
        let slot = u32::try_from(slot).unwrap_or(u32::MAX);
        walls.push(if panel {
            SheetDomainRef::Panel(PanelId { feature, slot })
        } else {
            SheetDomainRef::Bend(BendId { feature, slot })
        });
        String::new()
    });
    walls
}

/// A message with each wall it names (`panel F6 slot 0`, `bend F4 slot
/// 0`) replaced by what `wall` gives for it: whether a panel, its feature
/// and its slot.
fn each_wall(message: &str, wall: &mut dyn FnMut(bool, FeatureUid, u64) -> String) -> String {
    let digits = |text: &str| text.bytes().take_while(u8::is_ascii_digit).count();
    let mut named = String::new();
    let mut rest = message;
    loop {
        let found = ["panel F", "bend F"]
            .iter()
            .filter_map(|key| rest.find(key).map(|at| (at, *key)))
            .min();
        let Some((at, key)) = found else {
            named.push_str(rest);
            return named;
        };
        named.push_str(&rest[..at]);
        let after = &rest[at + key.len()..];
        let feature_digits = digits(after);
        let slot_text = after[feature_digits..].strip_prefix(" slot ");
        let parsed = slot_text.and_then(|slot_text| {
            let slot_digits = digits(slot_text);
            let feature = after[..feature_digits].parse::<u64>().ok()?;
            let slot = slot_text[..slot_digits].parse::<u64>().ok()?;
            Some((feature, slot, &slot_text[slot_digits..]))
        });
        let Some((feature, slot, tail)) = parsed else {
            named.push_str(&rest[at..at + key.len()]);
            rest = after;
            continue;
        };
        named.push_str(&wall(key.starts_with("panel"), FeatureUid(feature), slot));
        rest = tail;
    }
}

pub(crate) fn publish(
    states: &mut SheetStates,
    body: BodyUid,
    owner: ComponentUid,
    generation: u128,
    feature: FeatureUid,
    change: Option<&SheetChange>,
) {
    let previous = states.get(&body).map(|v| v.value.clone());
    let next = match change {
        Some(SheetChange::Set(state)) => Some(state.clone()),
        Some(SheetChange::Transform(t)) if t.is_rigid() => previous.map(|s| s.transformed(t)),
        Some(SheetChange::Remove) => None,
        _ => previous.map(|mut s| {
            // The operation that first took the sheet meaning away stays
            // named (mitcad#211: the imports' notes name it).
            if s.invalidated.is_none() {
                let message = match change {
                    Some(SheetChange::Invalidate(message)) => message.clone(),
                    _ => ORDINARY_MODELLING.into(),
                };
                s.invalidated = Some(SheetDiagnostic { feature, message });
            }
            s
        }),
    };
    if let Some(mut state) = next {
        state.body = body;
        state.owner = owner;
        state.shape_generation = format!("{generation:032x}");
        states.insert(
            body,
            crate::recompute::Versioned {
                version: version(&state),
                value: state,
            },
        );
    } else {
        states.remove(&body);
    }
}

pub(crate) fn block(
    states: &mut SheetStates,
    bodies: &[BodyUid],
    feature: FeatureUid,
    message: &str,
) {
    for body in bodies {
        if let Some(state) = states.get_mut(body) {
            state.value.blockers.retain(|b| b.feature != feature);
            state.value.blockers.push(SheetDiagnostic {
                feature,
                message: message.into(),
            });
            state.version = version(&state.value);
        }
    }
}

pub(crate) fn state_query<S>(
    result: &crate::recompute::Recomputed<S>,
    body: Option<BodyUid>,
) -> serde_json::Value {
    use serde_json::json;
    let one = |body: BodyUid| {
        let Some(state) = result.sheets.get(&body) else {
            return json!({"body":body,"status":"unavailable"});
        };
        let Some(shape) = result.bodies.get(&body) else {
            return json!({"body":body,"status":"unavailable"});
        };
        if state.value.shape_generation != format!("{:032x}", shape.version)
            || result.owners.get(&body) != Some(&state.value.owner)
        {
            return json!({"body":body,"status":"unavailable","diagnostics":["sheet state does not match current geometry"]});
        }
        let mut value = json!(state.value);
        value["status"] = json!(state.value.status());
        value["version"] = json!(format!("{:032x}", state.version));
        value["diagnostics"] = json!(
            state
                .value
                .invalidated
                .iter()
                .chain(&state.value.blockers)
                .map(|d| &d.message)
                .collect::<Vec<_>>()
        );
        // The diagnostics with their levels (mitcad#1040).
        value["notices"] = crate::notice::to_json(&state.value.notices());
        value
    };
    body.map_or_else(
        || json!(result.sheets.keys().map(|b| one(*b)).collect::<Vec<_>>()),
        one,
    )
}

pub(crate) fn rules_query<S>(
    result: &crate::recompute::Recomputed<S>,
    feature: Option<FeatureUid>,
) -> serde_json::Value {
    use serde_json::json;
    let one = |feature: FeatureUid| match result.sheet_rules.get(&feature) {
        Some(rules) => {
            json!({"feature":feature,"status":"valid","version":format!("{:032x}",rules.version),"rules":rules.value})
        }
        None => json!({"feature":feature,"status":"unavailable"}),
    };
    feature.map_or_else(
        || {
            json!(
                result
                    .sheet_rules
                    .keys()
                    .map(|f| one(*f))
                    .collect::<Vec<_>>()
            )
        },
        one,
    )
}

/// Copies and generic split pieces are ordinary solids until an explicit
/// sheet adapter exists. Keep that invalidity observable on the new body.
pub(crate) fn complete_changes<K: crate::kernel::Kernel>(
    ctx: &crate::features::EvalContext<'_, K>,
    output: &mut crate::features::FeatureOutput<K::Shape>,
) {
    let source = ctx.reads.iter().find_map(|r| match r {
        crate::recompute::Read::Sheet(body, _) => ctx.env.sheets.get(body),
        _ => None,
    });
    for change in &output.changes {
        if let crate::features::BodyChange::Set(body, _) = change
            && !ctx.env.sheets.contains_key(body)
            && !output.sheets.contains_key(body)
            && let Some(source) = source
        {
            let state = invalid_copy(
                &source.value,
                *body,
                ctx.uid,
                "a generic copy or split has no sheet-domain adapter",
            );
            output.sheets.insert(*body, SheetChange::Set(state));
        }
    }
}

/// The sheet of `source` as the no longer valid sheet of the new body
/// `body` the feature `feature` made of it, with the reason `message`: its
/// rules kept, its material gone.
pub(crate) fn invalid_copy(
    source: &SheetState,
    body: BodyUid,
    feature: FeatureUid,
    message: &str,
) -> SheetState {
    let mut state = source.clone();
    state.body = body;
    state.panels.clear();
    state.charts.clear();
    state.bends.clear();
    state.joins.clear();
    state.opened.clear();
    state.opened_panels.clear();
    state.lineage.clear();
    state.overlays.clear();
    state.invalidated = Some(SheetDiagnostic {
        feature,
        message: message.into(),
    });
    state
}

/// Declares intended mutation targets before resolving parameters or calling
/// the kernel. Failures therefore still block the affected material and keep
/// dependency reads, including empty automatic target sets.
pub(crate) fn footprint<K: crate::kernel::Kernel>(
    def: &crate::features::FeatureDef,
    ctx: &mut crate::features::EvalContext<'_, K>,
) {
    use crate::features::{FeatureDef as F, PatternObjects};
    let mut bodies = Vec::new();
    let mut sources = Vec::new();
    let mut all = false;
    if let Some(tool) = def.info().tool_use()
        && !tool.operation.makes_bodies()
    {
        all = tool.participants.is_empty();
        bodies.extend(tool.participants);
    }
    let objects = match def {
        F::SheetFace(d) => {
            bodies.extend(d.body);
            None
        }
        F::SheetFlange(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetBend(d) => {
            bodies.extend([d.body, d.moving_body.unwrap_or(d.body)]);
            None
        }
        F::SheetFold(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetCornerRound(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetCornerChamfer(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetUnfold(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetRefold(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetCornerRelief(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetCut(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetPerforate(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetConvert(d) => {
            bodies.push(d.body);
            None
        }
        F::Fillet(d) => {
            bodies.push(d.body);
            None
        }
        F::Chamfer(d) => {
            bodies.push(d.body);
            None
        }
        F::Shell(d) => {
            bodies.push(d.body);
            None
        }
        F::Draft(d) => {
            bodies.push(d.body);
            None
        }
        F::OffsetFace(d) => {
            bodies.push(d.body);
            None
        }
        F::PressPull(d) => {
            bodies.push(d.body);
            None
        }
        F::DeleteFace(d) => {
            bodies.push(d.body);
            None
        }
        F::ReplaceFace(d) => {
            bodies.push(d.body);
            None
        }
        F::SplitFace(d) => {
            bodies.push(d.body);
            None
        }
        F::SplitBody(d) => {
            bodies.extend(&d.bodies);
            None
        }
        F::Move(d) => {
            if d.copy {
                sources.extend(&d.bodies);
            } else {
                bodies.extend(&d.bodies);
            }
            None
        }
        F::Align(d) => {
            bodies.extend(&d.bodies);
            None
        }
        F::Scale(d) => {
            bodies.extend(&d.bodies);
            None
        }
        F::ComponentFromBodies(d) => {
            bodies.extend(&d.bodies);
            None
        }
        F::BodyTransfer(d) => {
            bodies.extend(&d.bodies);
            None
        }
        F::RemoveBody(d) => {
            bodies.extend(&d.bodies);
            None
        }
        // A cut across components (mitcad#3176) by its scope, below.
        F::Combine(d) if d.active_cut_scope().is_none() => {
            bodies.extend(d.target);
            None
        }
        F::Thread(d) if d.modeled => {
            bodies.extend(d.faces.iter().map(|f| f.body));
            None
        }
        F::Base(d) => {
            bodies.extend(&d.replaces);
            None
        }
        F::Hole(d) if d.cut_scope.is_none() => {
            all = d.participants.is_empty();
            bodies.extend(&d.participants);
            None
        }
        // Patterns that join copies of bodies to them change those bodies
        // (mitcad#539), as a mirror's `combine` does.
        F::RectangularPattern(d) => {
            if d.combine
                && let PatternObjects::Bodies { bodies: selected } = &d.objects
            {
                bodies.extend(selected);
            }
            Some(&d.objects)
        }
        F::CircularPattern(d) => {
            if d.combine
                && let PatternObjects::Bodies { bodies: selected } = &d.objects
            {
                bodies.extend(selected);
            }
            Some(&d.objects)
        }
        F::PathPattern(d) => {
            if d.combine
                && let PatternObjects::Bodies { bodies: selected } = &d.objects
            {
                bodies.extend(selected);
            }
            Some(&d.objects)
        }
        F::ScalePattern(d) => {
            if d.combine
                && let PatternObjects::Bodies { bodies: selected } = &d.objects
            {
                bodies.extend(selected);
            }
            Some(&d.objects)
        }
        F::Mirror(d) => {
            if d.combine
                && let PatternObjects::Bodies { bodies: selected } = &d.objects
            {
                bodies.extend(selected);
            }
            Some(&d.objects)
        }
        // Their `combine` too (mitcad#5483).
        F::PatternAtPoints(d) => {
            if d.combine
                && let PatternObjects::Bodies { bodies: selected } = &d.objects
            {
                bodies.extend(selected);
            }
            Some(&d.objects)
        }
        // A table pattern's copies (mitcad#2691).
        F::TablePattern(d) => {
            if d.combine
                && let PatternObjects::Bodies { bodies: selected } = &d.objects
            {
                bodies.extend(selected);
            }
            Some(&d.objects)
        }
        _ if def.active_cut_scope().is_some() => {
            all = false;
            let scope = def.active_cut_scope().expect("checked");
            // A saved explicit scope reads only what it names (mitcad#4588):
            // its places, and the bodies of the components it includes.
            let named_only = scope.reads_named_only(ctx);
            if named_only {
                scope.read_places(ctx);
            } else {
                // The open command's preview of an explicit scope's
                // (mitcad#5464).
                scope.read_listing(ctx);
                ctx.reads.push(crate::recompute::Read::Assembly(
                    crate::features::extrude_scope::assembly_key(&ctx.env),
                ));
            }
            let components: Vec<_> = std::iter::once(ComponentUid::ROOT)
                .chain(ctx.env.assembly.components.iter().map(|c| c.uid))
                .filter(|c| !named_only || scope.included().iter().any(|t| t.component == *c))
                .collect();
            for component in components {
                // Discovery reads the set even when empty: a repaired or new
                // participant invalidates the failure cache and its blockers.
                let candidates = ctx.bodies_in(component);
                let selected = match &scope.targets {
                    crate::features::extrude_scope::TargetScope::Automatic { excluded, .. } => {
                        !excluded.iter().any(|t| t.component == component)
                    }
                    crate::features::extrude_scope::TargetScope::Explicit { included, .. } => {
                        included.iter().any(|t| t.component == component)
                    }
                };
                if selected {
                    bodies.extend(
                        candidates
                            .into_iter()
                            .map(|(b, _)| b)
                            .filter(|b| !scope.excluded_bodies().iter().any(|e| e.body == *b)),
                    );
                }
            }
            None
        }
        // Boundary Fill (mitcad#457): its participants, and the tools it
        // removes.
        F::BoundaryFill(d) => {
            if !d.operation.makes_bodies() {
                all = d.participants.is_empty();
                bodies.extend(&d.participants);
            }
            if d.remove_tools {
                bodies.extend(&d.tools);
            }
            None
        }
        // Plastic part features (mitcad#459); Rest and Snap Fit say so by
        // their tool use.
        F::Boss(d) => {
            bodies.push(d.body);
            None
        }
        F::Lip(d) => {
            bodies.push(d.body);
            None
        }
        F::Groove(d) => {
            bodies.push(d.body);
            None
        }
        // Fill Cavity (mitcad#1818): material joined to its body.
        F::FillCavity(d) => {
            bodies.push(d.body);
            None
        }
        // A bead pressed into a sheet (mitcad#2645).
        F::SheetBead(d) => {
            bodies.push(d.body);
            None
        }
        // An edge of a sheet extended (mitcad#3117).
        F::SheetExtend(d) => {
            bodies.push(d.body);
            None
        }
        // Library forms punched into a sheet (mitcad#3121).
        F::SheetPunch(d) => {
            bodies.push(d.body);
            None
        }
        // A contour flange on an edge of a sheet (mitcad#3127).
        F::SheetContourFlange(d) => {
            bodies.push(d.body);
            None
        }
        // Corner Seam and Rip (mitcad#3123).
        F::SheetCornerSeam(d) => {
            bodies.push(d.body);
            None
        }
        F::SheetRip(d) => {
            bodies.push(d.body);
            None
        }
        // A contour roll joined to a sheet (mitcad#3216).
        F::SheetContourRoll(d) => {
            bodies.extend(d.body);
            None
        }
        // A bend of a sheet replaced by bump bends (mitcad#5823).
        F::SheetBumpBend(d) => {
            bodies.extend(d.body);
            None
        }
        _ => None,
    };
    if let Some(objects) = objects {
        match objects {
            PatternObjects::Bodies { bodies: selected } => sources.extend(selected),
            PatternObjects::Faces { body, .. } => bodies.push(*body),
            PatternObjects::Features { features } => {
                for uid in features {
                    if let Some(entry) = ctx.env.feature(*uid).cloned() {
                        footprint(&entry.def, ctx);
                    }
                }
            }
            PatternObjects::Components { .. } => {}
        }
    }
    if all {
        bodies.extend(ctx.bodies().into_iter().map(|(b, _)| b));
    }
    for body in sources {
        ctx.sheet(body);
    }
    bodies.sort();
    bodies.dedup();
    for body in bodies {
        if let Some(owner) = ctx.env.owners.get(&body).copied() {
            let version = ctx
                .env
                .components
                .get(&owner)
                .and_then(|b| b.get(&body))
                .map(|b| b.version);
            ctx.reads
                .push(crate::recompute::Read::BodyIn(owner, body, version));
        } else {
            ctx.reads.push(crate::recompute::Read::Body(body, None));
        }
        ctx.sheet(body);
        ctx.sheet_footprint.insert(body);
    }
}

#[cfg(test)]
mod refusal_tests {
    use super::*;

    /// A sheet an import's fallback (the feature 9) took away.
    fn stored(message: &str) -> SheetState {
        SheetState {
            schema: 2,
            algorithm: 1,
            body: BodyUid::new(FeatureUid(3), 0),
            owner: ComponentUid::ROOT,
            shape_generation: String::new(),
            rules: FeatureUid(2),
            rules_version: String::new(),
            panels: Vec::new(),
            charts: Vec::new(),
            bends: Vec::new(),
            joins: Vec::new(),
            opened: Vec::new(),
            opened_panels: Vec::new(),
            lineage: Vec::new(),
            overlays: Vec::new(),
            gaps: Vec::new(),
            invalidated: Some(SheetDiagnostic {
                feature: FeatureUid(9),
                message: message.to_owned(),
            }),
            blockers: Vec::new(),
            approximation: None,
        }
    }

    /// The import's reason in a fallback's note (mitcad#3560): the first
    /// item's, its first sentence, brackets inside it kept.
    #[test]
    fn a_fallbacks_note_gives_the_imports_reason() {
        let note = "Stands in for Flange4 (sheet walls Flange4 (bend) and Flange4 (bend 4) pass \
                    through each other. Make the Corner Gap larger, or change the flange's angle, \
                    length or position so that its walls clear each other at the corners.)";
        assert_eq!(
            stood_in_reason(note).as_deref(),
            Some("sheet walls Flange4 (bend) and Flange4 (bend 4) pass through each other")
        );
        assert_eq!(
            stood_in_reason(
                "Stands in for Flange5 (its result is not in the file's history), Fillet2"
            )
            .as_deref(),
            Some("its result is not in the file's history")
        );
        assert_eq!(stood_in_reason("Stands in for Flange5"), None);
        assert_eq!(
            stood_in_reason("Partly imported: left out: 3 constraints"),
            None
        );
    }

    /// The Flat Pattern of a sheet an import's fallback took names the
    /// import's own reason where the feature's note is at hand (mitcad#3560),
    /// and points to the note where it is not (mitcad#3407).
    #[test]
    fn a_stored_bodys_refusal_names_the_imports_blocker() {
        let state = stored(&format!(
            "{}: the file's body adds material outside the sheet's flat faces",
            rederive::NOT_DERIVED_STORED
        ));
        let name = |_: FeatureUid| "Flange4".to_owned();
        let note = |_: FeatureUid| {
            Some(
                "Stands in for Flange4 (sheet walls Flange4 (bend) and Flange4 (bend 4) pass \
                 through each other. Make the Corner Gap larger.)"
                    .to_owned(),
            )
        };
        let noted = refusal_noted(&state, &name, &note);
        assert_eq!(
            noted,
            "this body is no longer sheet metal: the import could not rebuild Flange4 (sheet \
             walls Flange4 (bend) and Flange4 (bend 4) pass through each other) and took the \
             body the file stores for it, which its sheet metal cannot hold (the file's body adds \
             material outside the sheet's flat faces); to unfold the finished part, convert it \
             with Convert to Sheet Metal"
        );
        let plain = refusal(&state, &name);
        assert!(
            plain.contains("the feature's import note says why it was not rebuilt"),
            "{plain}"
        );
        assert_eq!(refusal_noted(&state, &name, &|_| None), plain);
    }
}
