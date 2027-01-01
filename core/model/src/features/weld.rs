// SPDX-License-Identifier: MIT
//! Weld (mitcad#2644; reference/solid-features.md "weld"; the Build tab's Weld command): a
//! weld between two parts as a feature of the 3D model. The first part
//! (`body`) meets the second (`other`) along joint edges: edges of the
//! first part that lie on the second (within the import's geometric
//! tolerance, 0.01 mm), where the first part's contact face lies against
//! the second part's material. The edges are those picked (`edges`), or
//! when none are picked found on the parts as they are now: so the weld
//! follows the parts when they change or move.
//!
//! At a joint edge the first part's contact face meets its side face; `d1`
//! runs from the edge along the second part's face, away from the first
//! part, `d2` up the side face, away from the second part. The kinds:
//!
//! - **Fillet**: a triangular bead in the corner between the parts, its
//!   legs `size` along `d2` (z1) and `leg2` along `d1` (z2; as long as z1
//!   when left out). With a `penetration` (s, mitcad#6571) the bead also
//!   reaches that far under the first part along the second part's face,
//!   straight up from there to the end of z1: a solid bead then cuts what it
//!   takes out of the first part. Its `bevel_height` (c, mitcad#8210) ends
//!   that side lower on the side face, and its gap (`gap_height` g,
//!   `gap_depth` t) goes on under the first part as a slot, filled or left
//!   empty (`fill_gap`; [`contour`]). Without edges picked every joint
//!   edge where a fillet fits is welded (all round a profile's end; an edge
//!   facing into a hollow the part closes round, such as a tube's bore, is
//!   left out). A continuous fillet round a convex corner of the joint is
//!   wrapped round it, as a welder lays it.
//! - **Groove** (a butt joint): the preparation, a V of the included
//!   `angle` (default 60°; 0 for a square groove), half of it in each
//!   part, or of its two bevel angles (`bevel1` in the first part, `bevel2`
//!   in the second, mitcad#6571), opened by the `root_gap`, half of it on
//!   each side of the contact face, or by a gap of each side's own
//!   (`root_gap1` in the first part, `root_gap2` in the second,
//!   mitcad#6702; default 0), `size` deep from the side face's surface.
//!   A solid groove weld cuts the preparation out of both
//!   parts, which must then both be bodies of the weld's own component,
//!   and the bead fills it; a square groove as wide as the gap it is laid
//!   across cuts nothing, and may join parts of other components
//!   (mitcad#7161). Without a root gap of its own a square groove is as
//!   wide as the gap between the parts is, and follows it (mitcad#7511).
//!   Without edges picked it runs along the joint's
//!   longest edge. With a `gap_depth` (t, mitcad#8210) deeper than the
//!   groove its root goes on down to there, filled or left empty
//!   (`fill_gap`). A groove also welds a seam: two faces that look at each
//!   other across a gap, of two parts or of one part named as both (a rolled
//!   tube's lips; mitcad#6562, [`seam`]).
//! - **Spot**: resistance spot welds on a lap joint, nuggets `size` across
//!   and half as high centred on the faying surface, one diameter in from
//!   the joint edge, `pitch` apart (default four diameters) and centred
//!   along it, at least one diameter from its ends.
//! - **Stake**: a weld through the second part into the first (a web
//!   welded through a flange from the far side): `size` wide, centred on the
//!   first part's thickness at the joint, through the second part and
//!   `size` into the first.
//!
//! A fillet lies where the parts touch. With a `root_gap` it also lies where
//! they stand apart by an even gap no wider than that (mitcad#7429: a flange
//! slipped on a pipe, whose bore has play round it): the leg `leg2` runs
//! along the second part from the point across the gap from the joint edge,
//! and the bead fills the corner across the gap. It has no penetration then,
//! and its joint edge is straight or round.
//!
//! The two parts may be two copies of one component (mitcad#7511): they are
//! one body, so `other_link` tells where the second one is seen.
//!
//! `length` and `pitch` make a fillet, groove or stake weld intermittent:
//! welds `length` long, their middles `pitch` apart, centred along each
//! joint edge. `side` is the side of the joint welded: the picked edges
//! (`arrow`), the edges across the first part from them (`other`) or both;
//! a groove on both sides is a double groove, each `size` deep. With no
//! edges picked a fillet welds every joint edge and `side` only says how
//! its weld symbol reads; another kind starts from the joint's longest
//! edge. `process` (an ISO 4063 number or a word) goes to the symbol's
//! tail. `contour` with its `contour_height` (h, mitcad#8210) makes the
//! bead's face an arc: a fillet's convex or concave, a groove's a cap whose
//! toes lie `cap_overlap` beyond the groove's edges.
//!
//! The bead (`bead`) is a solid body of the weld's component (default) or
//! cosmetic: the weld's runs drawn as curves, no body, no part changed.
//! A weld never changes the parts but by a solid groove weld's preparation
//! and a solid fillet weld's penetration, each with its gap.
//!
//! A straight weld is its section extruded along its joint edge, a round
//! one (a round tube's end) the section revolved about the circle's axis.
//! Along any other curve (a spline, an ellipse; mitcad#2745) the weld is
//! its section swept along the edge's own curve, keeping its angle to the
//! edge without twisting about it; the weld reads the edge at points at
//! most [`CURVE_STEP`] apart along its length (the kernel's points and
//! tangents there), which place its section, find its faces' normals along
//! it and measure a cosmetic bead's volume. What the Welds panel, the parts
//! list, the cut list and drawings read of a weld is in its result's inputs
//! ([`WeldRuns`]); a cosmetic bead's outline there is what a drawing view
//! draws of it ([`WeldRuns::bead`]).
//!
//! A fillet follows curved faces (mitcad#5720; reference/solid-features.md
//! "Fillet welds round curved faces"): a toe a leg along a tangent lies off a
//! round face, so a toe not on the faces is checked by laying the leg on
//! the face itself ([`Part::walk`]); and along a curve whose faces turn
//! against each other (a pipe branch's seam) the section is laid on the
//! faces at places along the edge ([`laid_sections`]) and the bead lofted
//! through them instead of carrying one section along. Where the faces there
//! lie nearly flat to each other the bead stops and goes on after the flat
//! place (mitcad#7373, [`stretches`]); the weld warns of what it leaves out.
//! Without such a gap the loft reaches a little into the parts ([`wedge`])
//! and the parts are cut from it ([`fitted`]), so that the bead's legs lie
//! on the parts' own faces (mitcad#7449).
//!
//! Face names: piece `k` (from 0) of the bead has the curves `10 k + 1` on
//! (`20 k + 1` for a fillet with a bevel height below its leg or a gap); a
//! corner wrap after the pieces likewise. A leg cut by a part's face `n` is
//! `<weld>:leg(n)`.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use mitcad_vec3::{add, cross, distance, dot, norm, scale, sub, unit};

use super::base::{apply_tool, body_lumps};
use super::face_refs::kernel_error;
use super::inputs::FeatureInputs;
use super::mapping::map_params;
use super::mortise_tenon::{curve, extrude};
use super::rib::moved_curve;
use super::{
    BodyChange, ChangedBodies, CheckContext, EvalContext, Evaluate, Extras, FeatureInfo,
    FeatureOutput, References,
};
use crate::analysis::Selection;
use crate::assembly::inverse;
use crate::datum::{CurveGeometry, PathParameter};
use crate::drawing::annotate_def::WeldContour;
use crate::ids::{BodyUid, FeatureUid, OccurrenceUid};
use crate::kernel::{Axis, BooleanOp, Curve3, Kernel, RevolveSpec};
use crate::links::OccurrenceLink;
use crate::parameters::ParamId;
use crate::profile::{ProfileLoop, ProfileRegion, ProfileSegment, SegmentGeometry, SketchFrame};
use crate::sweeps::{LoftEnd, LoftSection, LoftSpec, PathCurve, SweepOrientation, SweepSpec};
use crate::topo::{EdgeName, FaceName, RegionKey, SegmentKey, TopoName};
use crate::transform::{Transform, perpendicular, rotation_between};

pub mod between;
mod contour;
mod own_names;
mod reach;
mod seam;
mod stretches;

use contour::Face;
use reach::{FaceLine, LaidLegs, Onward, beyond, bow, flat, into};
use stretches::{Corner, FLAT, Stretch};

type V3 = [f64; 3];

/// The largest weld size, mm.
pub const MAX_SIZE: f64 = 1000.0;
/// The most welds (pieces and spots) of one feature.
pub const MAX_PIECES: usize = 10_000;
/// The longest process text, characters.
pub const MAX_PROCESS: usize = 200;
/// A groove's default included angle: 60°.
pub const DEFAULT_ANGLE: f64 = std::f64::consts::FRAC_PI_3;
/// The largest groove angle: 170°.
pub const MAX_ANGLE: f64 = 170.0 * std::f64::consts::PI / 180.0;
/// The largest bevel angle of a groove: half of [`MAX_ANGLE`].
pub const MAX_BEVEL: f64 = MAX_ANGLE / 2.0;
/// Spots' default pitch, in spot diameters.
pub const SPOT_PITCH: f64 = 4.0;

/// How far (mm) a point may lie off a part's face and still lie on it: the
/// import's geometric tolerance (mitcad#224).
const ON_PART: f64 = 0.01;
/// How far (mm) probes step off a joint edge into the parts.
const STEP: f64 = 0.05;
/// Two points nearer than this (mm) are one.
const SAME_POINT: f64 = 1e-3;
/// How far apart the curve ids of two pieces are.
const CURVE_STRIDE: u32 = 10;
/// The angle step (radians) of an arc's polyline.
const ARC_STEP: f64 = std::f64::consts::PI / 18.0;
/// The farthest apart (mm) the weld reads a curved joint edge's points.
pub const CURVE_STEP: f64 = 1.0;
/// The fewest and the most pieces the weld reads a curved joint edge in
/// (a long edge's points are then farther apart than [`CURVE_STEP`]).
const CURVE_PIECES: (usize, usize) = (16, 1000);
/// How far (mm) beyond a joint edge the weld looks for the face of a part
/// that runs on from it (mitcad#5720).
const FACE_PROBE: f64 = 0.1;
/// The steps a fillet's leg takes along a curved face (mitcad#5720).
const LEG_PIECES: usize = 4;
/// How far a curved face may fall away from a leg's step, as a fraction of
/// the step, and still bear it (mitcad#5720).
const STEP_SAG: f64 = 0.5;
/// How often a point on a face is taken back into a section's plane and
/// onto the face again.
const FOOT_ROUNDS: usize = 3;
/// The farthest apart (mm) a fillet's sections along a curved joint edge
/// whose faces turn against each other (mitcad#5720).
const SECTION_STEP: f64 = 3.0;
/// The fewest and the most of those sections along one weld.
const SECTION_COUNT: (usize, usize) = (8, 400);
/// How far (mm) a section laid on the faces may lie from the one carried
/// along the edge before the weld follows the faces.
const SECTION_DRIFT: f64 = 1e-4;
/// How deep (as a fraction of its shorter leg, at most [`STEP`] mm) a
/// fillet's bead laid on curved faces reaches into the parts before they are
/// cut from it (mitcad#7449). Far more than the loft strays from the faces
/// between its sections (0.0002 mm at a 3 mm leg on a pipe 106 across).
const WEDGE_DEPTH: f64 = 0.05;
/// The least part of that depth the bead's slanted face must reach beyond a
/// toe on a face that bends away from it.
const WEDGE_LEAST: f64 = 0.1;

/// The widest gap between two parts (mm) a groove `size` deep takes for a
/// seam without a root gap as wide (mitcad#6562).
pub fn widest_gap(size: f64) -> f64 {
    seam::SEAM_GAP.max(seam::GAP_DEPTHS * size)
}

/// The kind of weld.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldType {
    /// A triangular bead in the corner between the parts.
    Fillet,
    /// A butt joint's preparation filled.
    Groove,
    /// Resistance spot welds on a lap joint.
    Spot,
    /// A weld through the second part into the first.
    Stake,
}

impl WeldType {
    /// Its name in definitions and answers.
    pub fn key(self) -> &'static str {
        match self {
            WeldType::Fillet => "fillet",
            WeldType::Groove => "groove",
            WeldType::Spot => "spot",
            WeldType::Stake => "stake",
        }
    }

    /// Whether it lays filler metal: a spot or stake weld only fuses the
    /// parts.
    pub fn fills(self) -> bool {
        matches!(self, WeldType::Fillet | WeldType::Groove)
    }
}

/// The side of the joint welded.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldSides {
    /// The picked edges' side (a weld symbol's arrow side).
    #[default]
    Arrow,
    /// The other side of the first part.
    Other,
    /// Both sides.
    Both,
}

impl WeldSides {
    pub fn key(self) -> &'static str {
        match self {
            WeldSides::Arrow => "arrow",
            WeldSides::Other => "other",
            WeldSides::Both => "both",
        }
    }
}

fn is_arrow(side: &WeldSides) -> bool {
    *side == WeldSides::Arrow
}

/// How the bead is modelled.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WeldBead {
    /// A solid body of the weld's component.
    #[default]
    Solid,
    /// The weld's runs drawn as curves; no body.
    Cosmetic,
}

impl WeldBead {
    pub fn key(self) -> &'static str {
        match self {
            WeldBead::Solid => "solid",
            WeldBead::Cosmetic => "cosmetic",
        }
    }
}

fn is_solid(bead: &WeldBead) -> bool {
    *bead == WeldBead::Solid
}

/// Whether a weld fills its gap when it says nothing about it.
fn filled() -> bool {
    true
}

fn is_filled(fill_gap: &bool) -> bool {
    *fill_gap
}

/// A weld between `body` and `other` (see the module's documentation).
/// Lengths in millimetres, the groove's angle in radians.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[serde(bound(deserialize = "P: Deserialize<'de>"))]
pub struct WeldDef<P = ParamId> {
    pub kind: WeldType,
    /// The part whose edges are welded.
    pub body: BodyUid,
    /// The part it is welded to.
    pub other: BodyUid,
    /// Joint edges of `body`; the joint's own when empty.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<EdgeName>,
    /// Where each part of another component and the weld's component are
    /// seen; a part without a link is one of the weld's own component.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub links: BTreeMap<BodyUid, OccurrenceLink>,
    /// Where the second part is seen, instead of its link in `links`
    /// (mitcad#7511): two copies of one component are one body, which has
    /// one link there, the first part's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_link: Option<OccurrenceLink>,
    /// A fillet's leg up the first part (z1), a groove's depth, a spot's
    /// diameter, a stake weld's width.
    pub size: P,
    /// A fillet's leg along the second part (z2, mitcad#6571); as long as
    /// `size` when left out.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub leg2: Option<P>,
    /// How far a fillet reaches under the first part (s, mitcad#6571);
    /// default 0.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub penetration: Option<P>,
    /// A groove's included angle, half of it in each part; default 60°.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub angle: Option<P>,
    /// A groove's bevel angle in the first part, instead of `angle`
    /// (mitcad#6571; both bevels or neither).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bevel1: Option<P>,
    /// A groove's bevel angle in the second part.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bevel2: Option<P>,
    /// A groove's root gap, half of it on each side of the joint; default 0.
    /// A fillet's: the widest gap between the parts that it is laid across
    /// (mitcad#7429); default 0.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub root_gap: Option<P>,
    /// A groove's root gap from the joint into the first part (g1), instead
    /// of `root_gap` (mitcad#6702); default 0.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub root_gap1: Option<P>,
    /// A groove's root gap from the joint into the second part (g2).
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub root_gap2: Option<P>,
    /// Where a fillet's bevel in the first part ends on the side face (c,
    /// mitcad#8210), from the joint edge; default `size`.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub bevel_height: Option<P>,
    /// How high a fillet's gap under the first part is (g, mitcad#8210),
    /// from the other part's face; default 0.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub gap_height: Option<P>,
    /// How deep the gap goes (t, mitcad#8210): a fillet's under the first
    /// part from the joint edge, default `penetration`; a groove's from the
    /// surface, default `size`. No gap where it is no deeper.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub gap_depth: Option<P>,
    /// Whether the bead fills the gap; else it stays empty (mitcad#8210).
    #[serde(default = "filled", skip_serializing_if = "is_filled")]
    pub fill_gap: bool,
    /// The bead's face (mitcad#8210), a groove's flush or convex; flat when
    /// left out, as flush, but its weld symbol then says nothing of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub contour: Option<WeldContour>,
    /// How far a convex or concave face bulges (h): a fillet's from the
    /// straight line between its toes, a groove's over the surface.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub contour_height: Option<P>,
    /// How far a convex groove weld's cap lies on the surface beyond each
    /// edge of the groove (c); default 0.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub cap_overlap: Option<P>,
    /// An intermittent weld's each weld's length.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub length: Option<P>,
    /// An intermittent weld's pitch (middle to middle); spots' pitch.
    #[serde(default = "Default::default", skip_serializing_if = "Option::is_none")]
    pub pitch: Option<P>,
    #[serde(default, skip_serializing_if = "is_arrow")]
    pub side: WeldSides,
    /// The welding process (an ISO 4063 number or a word).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub process: Option<String>,
    #[serde(default, skip_serializing_if = "is_solid")]
    pub bead: WeldBead,
}

impl<P> WeldDef<P> {
    pub const TYPE: &'static str = "weld";
    pub const BASE_NAME: &'static str = "Weld";

    map_params! {
        WeldDef {
            kind: copy,
            body: copy,
            other: copy,
            edges: clone,
            links: clone,
            other_link: clone,
            size: param,
            leg2: option,
            penetration: option,
            angle: option,
            bevel1: option,
            bevel2: option,
            root_gap: option,
            root_gap1: option,
            root_gap2: option,
            bevel_height: option,
            gap_height: option,
            gap_depth: option,
            fill_gap: copy,
            contour: copy,
            contour_height: option,
            cap_overlap: option,
            length: option,
            pitch: option,
            side: copy,
            process: clone,
            bead: copy,
        }
    }

    /// Where the first part is seen; None: in the weld's own component.
    pub fn first_link(&self) -> Option<&OccurrenceLink> {
        self.links.get(&self.body)
    }

    /// Where the second part is seen; None: in the weld's own component.
    pub fn second_link(&self) -> Option<&OccurrenceLink> {
        self.other_link
            .as_ref()
            .or_else(|| self.links.get(&self.other))
    }

    /// Whether both parts are one: one body seen at one place, whose own
    /// seam is welded (mitcad#6562), not two copies of a component.
    pub fn one_part(&self) -> bool {
        self.body == self.other && self.first_link() == self.second_link()
    }

    /// The occurrences below the weld's component to the first part; None
    /// for a part of the weld's own component.
    pub fn first_below(&self) -> Option<&[OccurrenceUid]> {
        self.first_link().map(|link| {
            let (source, target) = (&link.source.0, &link.target.0);
            source
                .strip_prefix(target.as_slice())
                .unwrap_or(source.as_slice())
        })
    }

    /// Refuses fields the kind does not use and fields that do not go
    /// together.
    fn check_fields(&self) -> Result<(), String> {
        if self.kind != WeldType::Groove && self.angle.is_some() {
            return Err("only a groove weld has an angle".to_owned());
        }
        let own_gaps = self.root_gap1.is_some() || self.root_gap2.is_some();
        let bridges = self.kind == WeldType::Fillet;
        if self.kind != WeldType::Groove && (own_gaps || (self.root_gap.is_some() && !bridges)) {
            return Err("only a groove weld has a root gap".to_owned());
        }
        if bridges && self.root_gap.is_some() && self.penetration.is_some() {
            return Err("a fillet weld across a gap has no penetration".to_owned());
        }
        if self.root_gap.is_some() && own_gaps {
            return Err(
                "a groove weld has either one root gap or a root gap on each side".to_owned(),
            );
        }
        if self.kind != WeldType::Fillet && self.leg2.is_some() {
            return Err("only a fillet weld has a second leg".to_owned());
        }
        if self.kind != WeldType::Fillet && self.penetration.is_some() {
            return Err("only a fillet weld has a penetration".to_owned());
        }
        if self.bevel1.is_some() || self.bevel2.is_some() {
            if self.kind != WeldType::Groove {
                return Err("only a groove weld has bevel angles".to_owned());
            }
            if self.bevel1.is_none() || self.bevel2.is_none() {
                return Err("a groove weld needs both its bevel angles".to_owned());
            }
            if self.angle.is_some() {
                return Err("a groove weld has either its angle or its two bevel angles".to_owned());
            }
        }
        self.check_gap()?;
        self.check_contour()?;
        if self.kind == WeldType::Spot {
            if self.length.is_some() {
                return Err("a spot weld has no length; its pitch spaces the spots".to_owned());
            }
        } else if self.length.is_some() != self.pitch.is_some() {
            return Err("an intermittent weld needs both its length and its pitch".to_owned());
        }
        if matches!(self.kind, WeldType::Spot | WeldType::Stake) && self.side != WeldSides::Arrow {
            return Err("a spot or stake weld has no other side".to_owned());
        }
        if let Some(process) = &self.process
            && (process.trim().is_empty()
                || process.trim() != process.as_str()
                || process.chars().count() > MAX_PROCESS)
        {
            return Err(format!(
                "a weld's process is a text of 1 to {MAX_PROCESS} characters"
            ));
        }
        Ok(())
    }

    /// Refuses a bevel height and a gap that do not go with the rest
    /// (mitcad#8210).
    fn check_gap(&self) -> Result<(), String> {
        let gap = self.gap_depth.is_some() || !self.fill_gap;
        let fillets = self.bevel_height.is_some() || self.gap_height.is_some();
        if self.kind != WeldType::Fillet && fillets {
            return Err("only a fillet weld has a bevel height or a gap height".to_owned());
        }
        if !self.kind.fills() && gap {
            return Err("only a fillet or groove weld has a gap to fill".to_owned());
        }
        if self.kind == WeldType::Fillet {
            if self.root_gap.is_some() && (gap || fillets) {
                return Err(
                    "a fillet weld across a root gap has no bevel height and no gap under the part"
                        .to_owned(),
                );
            }
            if self.penetration.is_none() && (self.gap_height.is_some() || self.gap_depth.is_some())
            {
                return Err("a fillet weld's gap under the part needs a penetration".to_owned());
            }
        }
        if self.kind == WeldType::Groove && self.side == WeldSides::Both && gap {
            return Err(
                "a groove weld on both sides has no gap depth and no gap to leave empty".to_owned(),
            );
        }
        Ok(())
    }

    /// Refuses a contour that does not go with the rest (mitcad#8210).
    fn check_contour(&self) -> Result<(), String> {
        let bulges = !matches!(self.contour, None | Some(WeldContour::Flush));
        if !self.kind.fills() && (self.contour.is_some() || self.contour_height.is_some()) {
            return Err("only a fillet or groove weld has a contour".to_owned());
        }
        if self.kind == WeldType::Groove && self.contour == Some(WeldContour::Concave) {
            return Err("a groove weld's contour is flush or convex".to_owned());
        }
        if bulges && self.contour_height.is_none() {
            return Err("a convex or concave weld needs its contour height".to_owned());
        }
        if !bulges && self.contour_height.is_some() {
            return Err("only a convex or concave weld has a contour height".to_owned());
        }
        if self.cap_overlap.is_some() && !(self.kind == WeldType::Groove && bulges) {
            return Err("only a convex groove weld has a cap overlap".to_owned());
        }
        Ok(())
    }
}

/// The definition's values, mm and radians (defaults filled in).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Values {
    pub(crate) kind: WeldType,
    pub(crate) size: f64,
    /// A fillet's leg along the second part and how far it reaches under
    /// the first (mitcad#6571).
    pub(crate) leg2: f64,
    pub(crate) penetration: f64,
    /// A groove's included angle, when it is given by that.
    pub(crate) angle: Option<f64>,
    /// A groove's bevel angles in the first and the second part.
    pub(crate) bevels: [f64; 2],
    /// A groove's root gaps from the joint into the first and the second
    /// part (mitcad#6702); the widest gap a fillet is laid across in halves
    /// (mitcad#7429).
    pub(crate) gaps: [f64; 2],
    /// An intermittent weld's length and pitch.
    pub(crate) intermittent: Option<(f64, f64)>,
    /// The spots' pitch.
    pub(crate) spot_pitch: f64,
    /// Where a fillet's bevel ends on the side face and how high its gap is
    /// (mitcad#8210).
    pub(crate) bevel: f64,
    pub(crate) gap: f64,
    /// How deep the gap of a fillet or groove goes, and whether it is filled.
    pub(crate) deep: f64,
    pub(crate) fill: bool,
    /// How far the bead's face bulges: more than 0 out of the bead, less into
    /// it.
    pub(crate) rise: f64,
    /// How far a groove's cap lies on the parts beyond the groove.
    pub(crate) cap: f64,
}

impl Values {
    pub(crate) fn new(
        def: &WeldDef,
        value: &mut dyn FnMut(ParamId) -> Result<f64, String>,
    ) -> Result<Self, String> {
        let size = value(def.size)?;
        let mut optional = |id: Option<ParamId>| -> Result<Option<f64>, String> {
            id.map(&mut *value).transpose()
        };
        let leg2 = optional(def.leg2)?.unwrap_or(size);
        let penetration = optional(def.penetration)?.unwrap_or(0.0);
        let angle = optional(def.angle)?;
        let bevels = match (optional(def.bevel1)?, optional(def.bevel2)?) {
            (Some(first), Some(second)) => [first, second],
            _ => [angle.unwrap_or(DEFAULT_ANGLE) / 2.0; 2],
        };
        let gaps = match optional(def.root_gap)? {
            Some(gap) => [gap / 2.0; 2],
            None => [
                optional(def.root_gap1)?.unwrap_or(0.0),
                optional(def.root_gap2)?.unwrap_or(0.0),
            ],
        };
        let length = optional(def.length)?;
        let pitch = optional(def.pitch)?;
        let bevel = optional(def.bevel_height)?.unwrap_or(size);
        let gap = optional(def.gap_height)?.unwrap_or(0.0);
        let deep = optional(def.gap_depth)?;
        let height = optional(def.contour_height)?.unwrap_or(0.0);
        let cap = optional(def.cap_overlap)?.unwrap_or(0.0);
        // (Checked before a hollow face turns it about.)
        if !(height.is_finite() && (0.0..=MAX_SIZE).contains(&height)) {
            let n = super::bearing_sizes::short_number;
            return Err(format!(
                "the weld's contour height must be from 0 to {} mm, got {}",
                n(MAX_SIZE),
                n(height)
            ));
        }
        let values = Values {
            kind: def.kind,
            size,
            leg2,
            penetration,
            angle,
            bevels,
            gaps,
            intermittent: match (def.kind, length, pitch) {
                (WeldType::Spot, _, _) => None,
                (_, Some(l), Some(p)) => Some((l, p)),
                _ => None,
            },
            spot_pitch: if def.kind == WeldType::Spot {
                pitch.unwrap_or(SPOT_PITCH * size)
            } else {
                0.0
            },
            bevel,
            gap,
            deep: deep.unwrap_or(if def.kind == WeldType::Fillet {
                penetration
            } else {
                size
            }),
            fill: def.fill_gap,
            rise: if def.contour == Some(WeldContour::Concave) {
                -height
            } else {
                height
            },
            cap,
        };
        values.check()?;
        Ok(values)
    }

    fn check(&self) -> Result<(), String> {
        let n = super::bearing_sizes::short_number;
        if !(self.size.is_finite() && self.size > 0.0 && self.size <= MAX_SIZE) {
            return Err(format!(
                "the weld's size must be greater than zero and at most {} mm, got {}",
                n(MAX_SIZE),
                n(self.size)
            ));
        }
        if self.kind == WeldType::Fillet {
            if !(self.leg2.is_finite() && self.leg2 > 0.0 && self.leg2 <= MAX_SIZE) {
                return Err(format!(
                    "the weld's second leg must be greater than zero and at most {} mm, got {}",
                    n(MAX_SIZE),
                    n(self.leg2)
                ));
            }
            if !(self.penetration.is_finite() && (0.0..=MAX_SIZE).contains(&self.penetration)) {
                return Err(format!(
                    "the weld's penetration must be from 0 to {} mm, got {}",
                    n(MAX_SIZE),
                    n(self.penetration)
                ));
            }
            if !(self.root().is_finite() && (0.0..=MAX_SIZE).contains(&self.root())) {
                return Err(format!(
                    "the weld's root gap must be from 0 to {} mm, got {}",
                    n(MAX_SIZE),
                    n(self.root())
                ));
            }
        }
        if self.kind == WeldType::Groove {
            if let Some(angle) = self.angle
                && !(angle.is_finite() && (0.0..=MAX_ANGLE).contains(&angle))
            {
                return Err(format!(
                    "the groove's angle must be from 0 to 170 degrees, got {}",
                    n(angle.to_degrees())
                ));
            }
            // 85° as typed is within a rounding of the constant.
            if let Some(bevel) = self
                .bevels
                .iter()
                .find(|b| !(b.is_finite() && (0.0..=MAX_BEVEL + 1e-9).contains(*b)))
            {
                return Err(format!(
                    "each bevel angle of the groove must be from 0 to 85 degrees, got {}",
                    n(bevel.to_degrees())
                ));
            }
            if let Some(gap) = self
                .gaps
                .iter()
                .find(|gap| !(gap.is_finite() && **gap >= 0.0))
            {
                return Err(format!(
                    "the groove's root gap must not be negative, got {}",
                    n(*gap)
                ));
            }
            if self.root() > MAX_SIZE {
                return Err(format!(
                    "the groove's root gap must be at most {} mm, got {}",
                    n(MAX_SIZE),
                    n(self.root())
                ));
            }
        }
        self.check_gap()?;
        if let Some((length, pitch)) = self.intermittent {
            if !(length.is_finite() && length > 0.0) {
                return Err(format!(
                    "each weld's length must be greater than zero, got {}",
                    n(length)
                ));
            }
            if !(pitch.is_finite() && pitch > length) {
                return Err(format!(
                    "an intermittent weld's pitch ({} mm) must be more than each weld's length \
                     ({} mm)",
                    n(pitch),
                    n(length)
                ));
            }
        }
        if self.kind == WeldType::Spot
            && !(self.spot_pitch.is_finite() && self.spot_pitch > self.size)
        {
            return Err(format!(
                "the spots' pitch ({} mm) must be more than their size ({} mm)",
                n(self.spot_pitch),
                n(self.size)
            ));
        }
        Ok(())
    }

    /// The bevel height, the gap and the cap's overlap (mitcad#8210).
    fn check_gap(&self) -> Result<(), String> {
        let n = super::bearing_sizes::short_number;
        if self.kind == WeldType::Fillet {
            if !(self.bevel.is_finite() && self.bevel >= 0.0 && self.bevel <= self.size + 1e-9) {
                return Err(format!(
                    "the weld's bevel height must be from 0 to its leg up the part ({} mm), got {}",
                    n(self.size),
                    n(self.bevel)
                ));
            }
            if !(self.gap.is_finite() && self.gap >= 0.0 && self.gap <= self.bevel + 1e-9) {
                return Err(format!(
                    "the weld's gap must be from 0 to its bevel height ({} mm) high, got {}",
                    n(self.bevel),
                    n(self.gap)
                ));
            }
            if self.penetration <= 0.0 && (self.gap > 0.0 || self.deep > 0.0) {
                return Err("a fillet weld's gap under the part needs a penetration".to_owned());
            }
        }
        if self.kind.fills() {
            let (least, what) = if self.kind == WeldType::Fillet {
                (self.penetration, "penetration")
            } else {
                (self.size, "depth")
            };
            if !(self.deep.is_finite() && self.deep >= least - 1e-9 && self.deep <= MAX_SIZE) {
                return Err(format!(
                    "the weld's gap depth must be from its {what} ({} mm) to {} mm, got {}",
                    n(least),
                    n(MAX_SIZE),
                    n(self.deep)
                ));
            }
        }
        if !(self.cap.is_finite() && (0.0..=MAX_SIZE).contains(&self.cap)) {
            return Err(format!(
                "the weld's cap overlap must be from 0 to {} mm, got {}",
                n(MAX_SIZE),
                n(self.cap)
            ));
        }
        Ok(())
    }

    /// Whether a groove's root goes on below it as a gap (mitcad#8210).
    fn slotted(&self) -> bool {
        self.deep > self.size + 1e-9
    }

    /// How wide the groove's root is: both root gaps together; the widest
    /// gap a fillet is laid across.
    pub(crate) fn root(&self) -> f64 {
        self.gaps[0] + self.gaps[1]
    }

    /// The widest gap between the parts that the weld's joint edges may
    /// have: a fillet's.
    fn bridged(&self) -> f64 {
        if self.kind == WeldType::Fillet {
            self.root()
        } else {
            0.0
        }
    }

    /// A square groove without a root gap of its own: as wide as the gap
    /// between the parts ([`Miss::NoGap`] where there is none).
    pub(crate) fn takes_gap(&self) -> bool {
        self.bevels.iter().all(|b| *b <= 0.0) && self.root() <= 0.0
    }

    /// The fillet's legs.
    pub(crate) fn legs(&self) -> Legs {
        Legs {
            up: self.size,
            along: self.leg2,
            // (A bevel that ends at the joint edge takes nothing out of the
            // part.)
            under: if self.bevel > 1e-9 {
                self.penetration
            } else {
                0.0
            },
            bevel: self.bevel,
            slot: self.gap,
            deep: self.deep,
            fill: self.fill,
            rise: self.rise,
        }
    }
}

/// A fillet's legs, mm (mitcad#6571).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Legs {
    /// Up the first part's side face, along `d2` (z1).
    pub(crate) up: f64,
    /// Along the second part's face, along `d1` (z2).
    pub(crate) along: f64,
    /// Under the first part, against `d1` (s); 0 for none.
    pub(crate) under: f64,
    /// Up the side face to the end of the bevel from `under` (c,
    /// mitcad#8210); `up` for one that goes to the top.
    pub(crate) bevel: f64,
    /// The gap under the first part: how high (g) and how deep (t), and
    /// whether the bead fills it.
    pub(crate) slot: f64,
    pub(crate) deep: f64,
    pub(crate) fill: bool,
    /// How far the bead's face bulges out of the straight line between its
    /// toes (h); less than 0 into the bead.
    pub(crate) rise: f64,
}

impl Legs {
    /// A straight triangle's: no bevel height, gap or contour of its own.
    #[cfg(test)]
    fn plain(up: f64, along: f64, under: f64) -> Self {
        Legs {
            up,
            along,
            under,
            bevel: up,
            slot: 0.0,
            deep: under,
            fill: true,
            rise: 0.0,
        }
    }

    /// Whether the bevel ends below the bead's top: the bead lies on the side
    /// face above it.
    fn bevelled(&self) -> bool {
        self.bevel < self.up - 1e-9
    }

    /// Whether it has a gap under the first part.
    fn slotted(&self) -> bool {
        self.under > 0.0 && self.slot > 1e-9 && self.deep > self.under + 1e-9
    }

    /// Whether what is cut out of the first part is not just the bead.
    fn apart(&self) -> bool {
        self.under > 0.0 && (self.bevelled() || self.slotted())
    }
    /// The middle of the bead outside the first part, from the joint edge.
    fn middle(&self, d1: V3, d2: V3) -> V3 {
        scale(add(scale(d1, self.along), scale(d2, self.up)), 1.0 / 3.0)
    }
}

/// What the Welds panel, the lists and drawings read of a weld, in its
/// result's inputs ([`FeatureInputs::weld`]): its joint edges, its welds
/// along them and their totals.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct WeldRuns {
    /// The joint edges welded (the first part's own names for them), each
    /// once, in the order welded.
    pub edges: Vec<String>,
    /// The welds along them (a spot is one too), in order.
    pub pieces: Vec<WeldPiece>,
    /// The welds' total length along the joint, mm (spots: 0).
    pub length: f64,
    /// The bead's section, mm² (a spot's: its nugget's round section).
    pub section: f64,
    /// The filler metal's volume, mm³: the bead's (a solid bead as the
    /// kernel measures it, a cosmetic one its section along its length and
    /// round its corners); 0 for spot and stake welds, which lay none.
    pub volume: f64,
    /// The number of spots of a spot weld.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub spots: usize,
    /// What a fillet leaves out along the joint, where the parts' faces lie
    /// too flat to each other for it (mitcad#7373).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<WeldGap>,
    /// Whether the joint edges close a loop, with no gap along them: welded
    /// all around.
    #[serde(default, skip_serializing_if = "super::is_false")]
    pub closed: bool,
    /// A fillet's corner, radians (mitcad#6571): the angle between the
    /// parts' faces the bead lies in, at the middle of its first joint edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner: Option<f64>,
    /// A cosmetic bead's outline as a drawing view draws it (mitcad#2745),
    /// polylines in the first part's coordinates (its own component's, so
    /// that a view places them as it places that part): each corner of a
    /// weld's section along it but the joint edge itself, the section at
    /// each end of a weld (not where a corner's wrap goes on or a weld
    /// closes round), the corners' wraps and the spots' circles. Empty for
    /// a solid bead, which views draw as the body it is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bead: Vec<Vec<[f64; 3]>>,
}

fn is_zero(n: &usize) -> bool {
    *n == 0
}

/// One weld (or spot) along a joint edge.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeldPiece {
    /// Its joint edge, by its index in [`WeldRuns::edges`].
    pub edge: usize,
    /// Its length along the edge, mm (a spot's 0).
    pub length: f64,
    /// Its middle, in the weld's component's coordinates.
    pub at: [f64; 3],
    /// Its middle in the first part's coordinates, where the weld leaves a
    /// gap on its joint edge (mitcad#7373): a weld symbol points here, as the
    /// edge's own middle may lie in the gap.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub on_part: Option<[f64; 3]>,
}

/// A gap a fillet leaves along its joint (mitcad#7373).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WeldGap {
    /// Its length along the edge, mm.
    pub length: f64,
    /// Its middle, in the weld's component's coordinates.
    pub at: [f64; 3],
}

impl WeldRuns {
    /// Where on the joint edge `edge` (in the first part's coordinates) its
    /// longest weld has its middle, where the edge has a gap (mitcad#7373).
    pub fn welded_middle(&self, edge: &str) -> Option<[f64; 3]> {
        self.pieces
            .iter()
            .filter(|p| self.edges.get(p.edge).is_some_and(|e| e == edge))
            .filter_map(|p| Some((p.length, p.on_part?)))
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at)| at)
    }
}

impl FeatureInfo for WeldDef {
    fn references(&self) -> References {
        let mut references = References::default();
        references.body(self.body);
        references.body(self.other);
        references.edges(&self.edges);
        references
    }

    fn check(&self, ctx: &CheckContext<'_>) -> Result<(), String> {
        ctx.body(self.body)?;
        ctx.body(self.other)?;
        // A groove may weld a seam of one part (mitcad#6562).
        if self.one_part() && self.kind != WeldType::Groove {
            return Err("the weld needs two different parts".to_owned());
        }
        if !self.edges.is_empty() {
            ctx.edges(&self.edges)?;
        }
        if let Some(stray) = self
            .links
            .keys()
            .find(|b| **b != self.body && **b != self.other)
        {
            return Err(format!("body {stray} is linked but not welded"));
        }
        self.check_fields()
    }

    fn check_values(&self, value: &dyn Fn(ParamId) -> f64) -> Result<(), String> {
        Values::new(self, &mut |id| Ok(value(id))).map(|_| ())
    }

    fn creates_bodies(&self) -> bool {
        true
    }

    fn changed_bodies(&self) -> ChangedBodies {
        let parts = [self.body, self.other];
        // A solid groove weld cuts its preparation out of the parts, but
        // out of none of another component (it is refused then).
        let linked = !self.links.is_empty() || self.other_link.is_some();
        if self.kind == WeldType::Groove && self.bead == WeldBead::Solid && !linked {
            ChangedBodies::these(parts).making_own_bodies()
        } else if self.penetration.is_some() && self.bead == WeldBead::Solid {
            // A solid fillet weld's bead cuts what it reaches under the
            // first part out of it (mitcad#6571).
            ChangedBodies::these([self.body])
                .using([self.other])
                .making_own_bodies()
        } else {
            ChangedBodies::uses(parts)
        }
    }

    fn stored(&self) -> bool {
        // Not stored: its runs, and a cosmetic bead's curves, are made again.
        false
    }
}

// --- Geometry --------------------------------------------------------------

/// A part as the weld sees it: its shape in its own component's
/// coordinates and the transforms between those and the weld's.
struct Part<S> {
    uid: BodyUid,
    shape: S,
    /// From the part's coordinates into the weld's.
    out: Transform,
    /// From the weld's coordinates into the part's.
    into: Transform,
    /// Where a part of another component is seen: a body seen at two places
    /// is two parts (mitcad#7511).
    link: Option<OccurrenceLink>,
}

impl<S> Part<S> {
    fn read<K: Kernel<Shape = S>>(
        ctx: &mut EvalContext<'_, K>,
        uid: BodyUid,
        link: Option<&OccurrenceLink>,
    ) -> Result<Self, String> {
        let (shape, out) = match link {
            Some(link) => {
                let (component, transform) = ctx.linked(link)?;
                let shape = ctx.body_in(component, uid)?;
                ctx.require_surfaces(uid, &shape)?;
                (shape, transform)
            }
            None => (ctx.surface_body(uid)?, Transform::IDENTITY),
        };
        Ok(Part {
            uid,
            shape,
            into: inverse(&out),
            out,
            link: link.cloned(),
        })
    }

    /// A part of another component.
    fn linked(&self) -> bool {
        self.link.is_some()
    }

    /// Whether `other` is this very part (a seam of one part).
    fn is(&self, other: &Self) -> bool {
        self.uid == other.uid && self.link == other.link
    }

    fn local(&self, points: &[V3]) -> Vec<V3> {
        points.iter().map(|p| self.into.apply_point(*p)).collect()
    }

    /// Each point's distance from the part's faces.
    fn distances<K: Kernel<Shape = S>>(&self, k: &K, points: &[V3]) -> Result<Vec<f64>, String> {
        k.boundary_distances(&self.shape, &self.local(points))
            .map_err(kernel_error)
    }

    /// Whether every point lies on the part's faces.
    fn on<K: Kernel<Shape = S>>(&self, k: &K, points: &[V3]) -> Result<bool, String> {
        Ok(self.distances(k, points)?.iter().all(|d| *d <= ON_PART))
    }

    /// Whether each point lies inside the part's material.
    fn inside<K: Kernel<Shape = S>>(&self, k: &K, points: &[V3]) -> Result<Vec<bool>, String> {
        k.points_inside(&self.shape, &self.local(points))
            .map_err(kernel_error)
    }

    /// Where the segment from `from` to `to` crosses the part's faces: the
    /// fraction of the way and whether it enters there.
    fn crossings<K: Kernel<Shape = S>>(
        &self,
        k: &K,
        from: V3,
        to: V3,
    ) -> Result<Vec<(f64, bool)>, String> {
        k.segment_crossings(
            &self.shape,
            self.into.apply_point(from),
            self.into.apply_point(to),
        )
        .map_err(kernel_error)
    }

    /// The outward normal of `face` at the point nearest `near`.
    fn normal<K: Kernel<Shape = S>>(&self, k: &K, face: &FaceName, near: V3) -> Option<V3> {
        let found = k
            .face_point_normal(&self.shape, face, self.into.apply_point(near))
            .ok()?;
        unit(self.out.apply_vector(found.normal))
    }

    /// The point of `face` nearest `near` and the face's unit normal there,
    /// in the weld's coordinates (mitcad#5720).
    fn foot<K: Kernel<Shape = S>>(&self, k: &K, face: &FaceName, near: V3) -> Option<(V3, V3)> {
        let found = k
            .face_point_normal(&self.shape, face, self.into.apply_point(near))
            .ok()?;
        let normal = unit(self.out.apply_vector(found.normal))?;
        Some((self.out.apply_point(found.point), normal))
    }

    /// The face of the part through `root` that runs on from it along
    /// `dir`: of its faces, the one nearest the point [`FACE_PROBE`] along,
    /// within [`ON_PART`] of it (mitcad#5720). None when no face is there.
    fn face_toward<K: Kernel<Shape = S>>(
        &self,
        k: &K,
        root: V3,
        dir: V3,
    ) -> Result<Option<FaceName>, String> {
        let probe = add(root, scale(dir, FACE_PROBE));
        let mut best: Option<(f64, FaceName)> = None;
        for info in k.faces(&self.shape).map_err(kernel_error)? {
            let Some(name) = info.names.first().and_then(|n| n.parse::<FaceName>().ok()) else {
                continue;
            };
            let Some((q, _)) = self.foot(k, &name, probe) else {
                continue;
            };
            let d = distance(q, probe);
            if d <= ON_PART && best.as_ref().is_none_or(|(b, _)| d < *b) {
                best = Some((d, name));
            }
        }
        Ok(best.map(|(_, name)| name))
    }

    /// A fillet's leg laid on `face` from `root` along `dir` (a unit vector
    /// square to `t`), in the plane through `root` square to the unit `t`
    /// (mitcad#5720): `leg` mm in [`LEG_PIECES`] steps, each step's end
    /// taken onto the face (the face's nearest point, kept in the plane) and
    /// the next step going on along the face there, so that the leg follows
    /// a curved face as it bends away from a straight one. The points the
    /// steps end at, the last the toe, each with the face's unit normal
    /// there; None where the face does not bear a
    /// step: its nearest point lies off to the side of the step's end (the
    /// face ends before it) by more than [`ON_PART`], or farther under or
    /// over it than [`STEP_SAG`] of the step.
    fn walk<K: Kernel<Shape = S>>(
        &self,
        k: &K,
        face: &FaceName,
        (root, dir, t): (V3, V3, V3),
        leg: f64,
    ) -> Option<Vec<OnFace>> {
        let step = leg / LEG_PIECES as f64;
        let in_plane = |q: V3| sub(q, scale(t, dot(sub(q, root), t)));
        let mut points = Vec::with_capacity(LEG_PIECES);
        let (mut last, mut way) = (root, dir);
        for _ in 0..LEG_PIECES {
            let target = add(last, scale(way, step));
            let (q, n) = self.foot(k, face, target)?;
            let off = sub(target, q);
            let under = dot(off, n);
            if norm(sub(off, scale(n, under))) > ON_PART || under.abs() > step * STEP_SAG {
                return None;
            }
            let mut p = in_plane(q);
            let mut normal = n;
            for _ in 0..FOOT_ROUNDS {
                let (q, n) = self.foot(k, face, p)?;
                p = in_plane(q);
                normal = n;
            }
            // On along the face: its tangent in the plane, the way it went.
            let on = unit(cross(t, normal)).unwrap_or(way);
            way = if dot(on, way) < 0.0 {
                scale(on, -1.0)
            } else {
                on
            };
            last = p;
            points.push((p, normal));
        }
        Some(points)
    }

    /// Whether the face of the part that runs on from `root` along `dir`
    /// bears a fillet's toe `leg` mm along it (mitcad#5720): the toe on the
    /// part's faces, as on a flat face; else the leg laid on `face` (when
    /// given, else the face found that way) in the plane square to `t`.
    fn bears<K: Kernel<Shape = S>>(
        &self,
        k: &K,
        face: Option<&FaceName>,
        (root, dir, t): (V3, V3, V3),
        leg: f64,
    ) -> Result<bool, String> {
        if self.on(k, &[add(root, scale(dir, leg))])? {
            return Ok(true);
        }
        let found;
        let face = match face {
            Some(face) => face,
            None => match self.face_toward(k, root, dir)? {
                Some(face) => {
                    found = face;
                    &found
                }
                None => return Ok(false),
            },
        };
        Ok(self.walk(k, face, (root, dir, t), leg).is_some())
    }

    /// The edge's length, mm, as the kernel measures it: the listed edge of
    /// that name, else the one edge the name refers to, as the kernel finds
    /// it for the edge's curve (mitcad#5720: a picked name may name a piece
    /// of a face by the whole face's name, `F12:side(c5)` for
    /// `F12:side(c5)#1`, and the edge among the pieces' by its index).
    fn edge_length<K: Kernel<Shape = S>>(&self, k: &K, edge: &EdgeName) -> Result<f64, String> {
        let listed = k
            .edges(&self.shape)
            .map_err(kernel_error)?
            .into_iter()
            .find(|info| {
                info.name
                    .as_deref()
                    .and_then(|n| n.parse::<EdgeName>().ok())
                    .is_some_and(|n| n == *edge)
            })
            .map(|info| info.length);
        if let Some(length) = listed {
            return Ok(length);
        }
        let name = TopoName::Edge(edge.clone());
        k.measure(&Selection {
            shape: &self.shape,
            name: Some(&name),
        })
        .ok()
        .filter(|m| m.kind == "edge")
        .and_then(|m| m.length)
        .ok_or_else(|| "the joint edge's length cannot be measured".to_owned())
    }

    /// The edge's curve in the weld's coordinates.
    fn curve<K: Kernel<Shape = S>>(&self, k: &K, edge: &EdgeName) -> Result<CurveGeometry, String> {
        let curve = k.edge_geometry(&self.shape, edge).map_err(kernel_error)?;
        let p = |q: V3| self.out.apply_point(q);
        Ok(match curve {
            CurveGeometry::Line { start, end } => CurveGeometry::Line {
                start: p(start),
                end: p(end),
            },
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => CurveGeometry::Circle {
                center: p(center),
                normal: self.out.apply_vector(normal),
                radius,
                start: p(start),
                end: p(end),
            },
            CurveGeometry::Other { kind, start, end } => CurveGeometry::Other {
                kind,
                start: p(start),
                end: p(end),
            },
        })
    }

    /// The farthest the part reaches from `from`, mm (for rays).
    fn reach<K: Kernel<Shape = S>>(&self, k: &K, from: V3) -> f64 {
        let local = self.into.apply_point(from);
        match k.bounding_box(&self.shape) {
            Ok(Some(b)) => b.corners().map(|c| distance(c, local)).fold(0.0, f64::max) + 1.0,
            _ => 10.0 * MAX_SIZE,
        }
    }
}

/// A joint edge's path in the weld's coordinates.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Path {
    Line {
        start: V3,
        end: V3,
    },
    /// Counter-clockwise about `axis` from `start` by `sweep` radians.
    Arc {
        center: V3,
        axis: V3,
        radius: f64,
        start: V3,
        sweep: f64,
    },
    /// Along a curve neither straight nor circular (mitcad#2745).
    Curve(Arc<CurvePath>),
}

/// A joint edge's path along a curve neither straight nor circular (a
/// spline, an ellipse): the edge's own curve, its length and points along
/// it from its start to its end, as the kernel gives them.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CurvePath {
    /// The edge's curve in the weld's coordinates, running along the path.
    curve: Curve3,
    length: f64,
    /// At least two, the first at 0 and the last at `length`.
    samples: Vec<Sample>,
}

/// A point of a [`CurvePath`].
#[derive(Debug, Clone, Copy, PartialEq)]
struct Sample {
    /// How far along the path, mm.
    s: f64,
    point: V3,
    /// The unit tangent.
    tangent: V3,
    /// The turn about the origin that carries the path's start's
    /// directions here, turning with the tangent without twisting about it
    /// (from one point to the next the least turn between their tangents),
    /// as a sweep keeps its profile's angle to its path.
    turn: Transform,
}

impl CurvePath {
    /// The path of `curve` (running from the first point to the last)
    /// through `points`: (mm along it, point, tangent), in order from 0 to
    /// `length`. None when a tangent is zero or fewer than two points.
    fn new(curve: Curve3, length: f64, points: &[(f64, V3, V3)]) -> Option<Self> {
        let mut samples: Vec<Sample> = Vec::with_capacity(points.len());
        for &(s, point, tangent) in points {
            let tangent = unit(tangent)?;
            let turn = match samples.last() {
                None => Transform::IDENTITY,
                Some(before) => rotation_between(
                    [0.0; 3],
                    before.tangent,
                    tangent,
                    perpendicular(before.tangent),
                )
                .after(&before.turn),
            };
            samples.push(Sample {
                s,
                point,
                tangent,
                turn,
            });
        }
        (samples.len() >= 2 && length > SAME_POINT).then_some(CurvePath {
            curve,
            length,
            samples,
        })
    }

    /// The points' piece `s` lies on (its first point's index) and how far
    /// along it, 0 to 1.
    fn span(&self, s: f64) -> (usize, f64) {
        let n = self.samples.len();
        let s = s.clamp(0.0, self.length);
        let i = self
            .samples
            .partition_point(|x| x.s <= s)
            .saturating_sub(1)
            .min(n - 2);
        let (a, b) = (&self.samples[i], &self.samples[i + 1]);
        let h = b.s - a.s;
        let u = if h > 0.0 {
            ((s - a.s) / h).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (i, u)
    }

    /// The point `s` mm along: between two points the cubic through them
    /// with their tangents (the curve's own points at the points read).
    fn point(&self, s: f64) -> V3 {
        let (i, u) = self.span(s);
        let (a, b) = (&self.samples[i], &self.samples[i + 1]);
        let h = b.s - a.s;
        let (u2, u3) = (u * u, u * u * u);
        let terms = [
            (a.point, 2.0 * u3 - 3.0 * u2 + 1.0),
            (a.tangent, (u3 - 2.0 * u2 + u) * h),
            (b.point, 3.0 * u2 - 2.0 * u3),
            (b.tangent, (u3 - u2) * h),
        ];
        terms
            .iter()
            .fold([0.0; 3], |sum, (v, w)| add(sum, scale(*v, *w)))
    }

    /// The unit tangent `s` mm along (of the cubic [`Self::point`] takes).
    fn tangent(&self, s: f64) -> V3 {
        let (i, u) = self.span(s);
        let (a, b) = (&self.samples[i], &self.samples[i + 1]);
        let h = b.s - a.s;
        let u2 = u * u;
        let terms = [
            (a.point, 6.0 * u2 - 6.0 * u),
            (a.tangent, (3.0 * u2 - 4.0 * u + 1.0) * h),
            (b.point, 6.0 * u - 6.0 * u2),
            (b.tangent, (3.0 * u2 - 2.0 * u) * h),
        ];
        let d = terms
            .iter()
            .fold([0.0; 3], |sum, (v, w)| add(sum, scale(*v, *w)));
        unit(d).unwrap_or(a.tangent)
    }

    /// The turn of the path's start's directions `s` mm along.
    fn turn(&self, s: f64) -> Transform {
        let (i, _) = self.span(s);
        let a = &self.samples[i];
        rotation_between(
            [0.0; 3],
            a.tangent,
            self.tangent(s),
            perpendicular(a.tangent),
        )
        .after(&a.turn)
    }
}

impl Path {
    /// The path of an edge's curve; None for a curve neither straight nor
    /// circular.
    fn of(curve: &CurveGeometry) -> Option<Self> {
        match *curve {
            CurveGeometry::Line { start, end } => {
                (distance(start, end) > SAME_POINT).then_some(Path::Line { start, end })
            }
            CurveGeometry::Circle {
                center,
                normal,
                radius,
                start,
                end,
            } => {
                let axis = unit(normal)?;
                let sweep = arc_sweep(center, axis, start, end);
                (radius > SAME_POINT).then_some(Path::Arc {
                    center,
                    axis,
                    radius,
                    start,
                    sweep,
                })
            }
            CurveGeometry::Other { .. } => None,
        }
    }

    pub(crate) fn length(&self) -> f64 {
        match self {
            Path::Line { start, end } => distance(*start, *end),
            Path::Arc { radius, sweep, .. } => radius * sweep,
            Path::Curve(c) => c.length,
        }
    }

    /// Whether it closes on itself: a whole circle, a closed curve.
    fn whole(&self) -> bool {
        match self {
            Path::Line { .. } => false,
            Path::Arc { sweep, .. } => *sweep >= std::f64::consts::TAU - 1e-9,
            Path::Curve(c) => {
                let (first, last) = (c.samples[0], c.samples[c.samples.len() - 1]);
                distance(first.point, last.point) <= SAME_POINT
            }
        }
    }

    /// The motion that takes the path's start to `s` mm along it, the
    /// section turned with it.
    fn motion(&self, s: f64) -> Transform {
        match self {
            Path::Line { start, end } => {
                let t = unit(sub(*end, *start)).unwrap_or([1.0, 0.0, 0.0]);
                Transform::translation(scale(t, s))
            }
            Path::Arc {
                center,
                axis,
                radius,
                ..
            } => Transform::rotation(*center, *axis, s / radius).unwrap_or(Transform::IDENTITY),
            Path::Curve(c) => {
                // From the start to the origin, turned, then to the point.
                let start = c.samples[0].point;
                Transform::translation(c.point(s))
                    .after(&c.turn(s).after(&Transform::translation(scale(start, -1.0))))
            }
        }
    }

    pub(crate) fn point(&self, s: f64) -> V3 {
        match self {
            Path::Line { start, .. } | Path::Arc { start, .. } => {
                self.motion(s).apply_point(*start)
            }
            Path::Curve(c) => c.point(s),
        }
    }

    /// The unit tangent at `s`.
    fn tangent(&self, s: f64) -> V3 {
        match self {
            Path::Line { start, end } => unit(sub(*end, *start)).unwrap_or([1.0, 0.0, 0.0]),
            Path::Arc { center, axis, .. } => {
                let p = self.point(s);
                unit(cross(*axis, sub(p, *center))).unwrap_or([1.0, 0.0, 0.0])
            }
            Path::Curve(c) => c.tangent(s),
        }
    }

    /// Places from `from` to `to` mm along it, both included: a line's
    /// ends, an arc's every 10 degrees, a curve's points read between.
    fn stations(&self, from: f64, to: f64) -> Vec<f64> {
        match self {
            Path::Line { .. } => vec![from, to],
            Path::Arc { radius, .. } => {
                let steps = (((to - from) / radius) / ARC_STEP).ceil().max(1.0) as usize;
                (0..=steps)
                    .map(|i| from + (to - from) * i as f64 / steps as f64)
                    .collect()
            }
            Path::Curve(c) => {
                let mut out = vec![from];
                out.extend(
                    c.samples
                        .iter()
                        .map(|x| x.s)
                        .filter(|s| *s > from + SAME_POINT && *s < to - SAME_POINT),
                );
                out.push(to);
                out
            }
        }
    }

    /// Points from `from` to `to` mm along it (at [`Self::stations`]).
    fn points(&self, from: f64, to: f64) -> Vec<V3> {
        self.stations(from, to)
            .into_iter()
            .map(|s| self.point(s))
            .collect()
    }

    /// Its piece from `from` to `to` mm along it as curves: a line, an arc,
    /// a curve's own curve when the piece is the whole of it, else the
    /// lines between its points.
    fn curves(&self, from: f64, to: f64) -> Vec<Curve3> {
        match self {
            Path::Line { .. } => vec![Curve3::Line {
                start: self.point(from),
                end: self.point(to),
            }],
            Path::Arc {
                center,
                axis,
                radius,
                start,
                ..
            } => {
                let x_axis = unit(sub(*start, *center)).unwrap_or([1.0, 0.0, 0.0]);
                let closed = (to - from) >= std::f64::consts::TAU * radius - 1e-9;
                vec![Curve3::Conic {
                    center: *center,
                    normal: *axis,
                    x_axis,
                    major: *radius,
                    minor: *radius,
                    start: from / radius,
                    end: to / radius,
                    closed,
                }]
            }
            Path::Curve(c) if from <= SAME_POINT && to >= c.length - SAME_POINT => {
                vec![c.curve.clone()]
            }
            Path::Curve(_) => self
                .points(from, to)
                .windows(2)
                .map(|pair| Curve3::Line {
                    start: pair[0],
                    end: pair[1],
                })
                .collect(),
        }
    }

    /// Its two ends.
    fn ends(&self) -> (V3, V3) {
        (self.point(0.0), self.point(self.length()))
    }
}

/// The path of the joint edge `edge` of `part` along a curve neither
/// straight nor circular (`length` its length when known): its points at
/// most [`CURVE_STEP`] apart and its own curve, from the kernel. None when
/// the kernel cannot follow it.
fn curve_path<K: Kernel>(
    k: &K,
    part: &Part<K::Shape>,
    edge: &EdgeName,
    length: Option<f64>,
) -> Result<Option<Path>, String> {
    let length = match length {
        Some(length) => length,
        None => part.edge_length(k, edge)?,
    };
    if !(length.is_finite() && length > SAME_POINT) {
        return Ok(None);
    }
    let (fewest, most) = CURVE_PIECES;
    let pieces = ((length / CURVE_STEP).ceil() as usize).clamp(fewest, most);
    let names = std::slice::from_ref(edge);
    let mut points = Vec::with_capacity(pieces + 1);
    for i in 0..=pieces {
        let s = length * i as f64 / pieces as f64;
        let Ok(at) = k.path_point(&part.shape, names, PathParameter::Length(s)) else {
            return Ok(None);
        };
        points.push((
            s,
            part.out.apply_point(at.point),
            part.out.apply_vector(at.tangent),
        ));
    }
    let Ok(curves) = k.curves_of(&part.shape, &TopoName::Edge(edge.clone())) else {
        return Ok(None);
    };
    let [curve] = curves.as_slice() else {
        return Ok(None);
    };
    let curve = moved_curve(&part.out, curve);
    // Running the way the points do: its start nearer the first point than
    // the last (a closed curve: a point a little way along it nearer the
    // path's first points than its last).
    let first = points[0].1;
    let last = points[pieces].1;
    let reversed = match mitcad_model_base::curves::curve_ends(&curve) {
        Some((start, _)) => distance(start, last) < distance(start, first),
        None => match point_along(&curve, 0.01) {
            Some(p) => {
                let nearest = points
                    .iter()
                    .enumerate()
                    .min_by(|a, b| distance(a.1.1, p).total_cmp(&distance(b.1.1, p)))
                    .map_or(0, |(i, _)| i);
                nearest > pieces / 2
            }
            None => false,
        },
    };
    let curve = if reversed {
        mitcad_model_base::curves::reversed(curve)
    } else {
        curve
    };
    Ok(CurvePath::new(curve, length, &points).map(|c| Path::Curve(Arc::new(c))))
}

/// The point of a curve `f` of the way along its parameter from its start.
fn point_along(curve: &Curve3, f: f64) -> Option<V3> {
    use mitcad_model_base::curves::{bspline_point, conic_point, helix_point};
    match curve {
        Curve3::Point(p) => Some(*p),
        Curve3::Line { start, end } => Some(add(*start, scale(sub(*end, *start), f))),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            let span = if *closed && end <= start {
                std::f64::consts::TAU
            } else {
                end - start
            };
            Some(conic_point(
                *center,
                *normal,
                *x_axis,
                (*major, *minor),
                start + f * span,
            ))
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let p = *degree as usize;
            if p == 0 || poles.len() <= p || knots.len() != poles.len() + p + 1 {
                return None;
            }
            let (t0, t1) = (knots[p], knots[poles.len()]);
            Some(bspline_point(p, poles, weights, knots, t0 + f * (t1 - t0)))
        }
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => Some(helix_point(
            *center,
            *axis,
            *x_axis,
            (*radius, *pitch),
            start + f * (end - start),
        )),
    }
}

/// The angle (radians, in (0, 2π]) counter-clockwise about `axis` from
/// `start` to `end` round `center`; a whole turn when they are one point.
fn arc_sweep(center: V3, axis: V3, start: V3, end: V3) -> f64 {
    if distance(start, end) <= SAME_POINT {
        return std::f64::consts::TAU;
    }
    let (u, v) = (sub(start, center), sub(end, center));
    let angle = dot(cross(u, v), axis).atan2(dot(u, v));
    if angle <= 0.0 {
        angle + std::f64::consts::TAU
    } else {
        angle
    }
}

/// `v` without its component along the unit `n`, made a unit vector.
fn across(v: V3, n: V3) -> Option<V3> {
    unit(sub(v, scale(n, dot(v, n))))
}

/// Why an edge is no joint edge for the weld, or the weld does not fit it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Miss {
    /// A curve the kernel cannot follow (its points or its curve).
    Curved,
    /// It does not lie on the other part.
    NotOnOther,
    /// The parts do not meet face to face there.
    NoContact,
    /// The other part's face does not reach under a fillet's toe.
    NoFace,
    /// The part's side face is shorter than the leg.
    NoSide,
    /// The bead would lie inside a part.
    NotOutside,
    /// It faces into a hollow the part closes round.
    Enclosed,
    /// The groove is deeper than the parts.
    TooDeep,
    /// A spot lies off the parts' overlap.
    SpotOff,
    /// The parts' thickness there cannot be found.
    NoThickness,
    /// There is no edge on its other side.
    NoOtherSide,
    /// The parts' faces at the edge lie nearly flat to each other: no
    /// corner for a fillet (mitcad#5720).
    Flat,
    /// The fillet's section cannot be laid in the corner (mitcad#5720).
    NoOutline,
    /// No face looks back at the edge's across a seam (mitcad#6562).
    NoSeam,
    /// The faces across the seam are too far apart (mitcad#6562).
    WideGap,
    /// A square groove without a root gap where the parts have no gap
    /// (mitcad#6562, mitcad#7511).
    NoGap,
    /// The fillet's penetration reaches out of the first part (mitcad#6571).
    TooFarUnder,
    /// The gap a fillet is laid across is not even (mitcad#7429).
    UnevenGap,
    /// A fillet's gap is higher than its bevel in this corner (mitcad#8210).
    GapTooHigh,
    /// A fillet's gap reaches out of the first part (mitcad#8210).
    GapOut,
    /// A groove's gap depth is deeper than the parts (mitcad#8210).
    GapTooDeep,
    /// A groove's gap depth where its root is closed (mitcad#8210).
    NoRoot,
    /// The bead's face would bulge into a part (mitcad#8210).
    ContourTooHigh,
    /// The cap would not rise over the parts' round surface (mitcad#8210).
    ContourTooLow,
    /// The cap's edge finds no surface (mitcad#8210).
    CapOff,
}

impl Miss {
    /// Whether a fillet along a curved edge may leave such a place out and
    /// go on beyond it (mitcad#7373): no corner is left for it there.
    fn leaves_gap(self) -> bool {
        matches!(self, Miss::Flat | Miss::NoOutline)
    }

    /// The words a person reads.
    pub(crate) fn words(self) -> &'static str {
        match self {
            Miss::Curved => "the weld cannot follow the joint edge's curve",
            Miss::NotOnOther => "the edge does not lie on the other part",
            Miss::NoContact => "the parts do not meet face to face at the edge",
            Miss::NoFace => {
                "the other part's face does not reach under the weld's toe; a fillet weld needs a \
                 corner between the parts"
            }
            Miss::NoSide => "the part's face at the edge is shorter than the weld's leg",
            Miss::NotOutside => "the weld would lie inside a part",
            Miss::Enclosed => "the edge faces into a hollow the part closes round",
            Miss::TooDeep => "the groove is deeper than the parts",
            Miss::SpotOff => "a spot lies off where the parts overlap",
            Miss::NoThickness => "the parts' thickness at the joint cannot be found",
            Miss::NoOtherSide => "the joint has no edge on its other side",
            Miss::Flat => {
                "the parts' faces at the edge lie nearly flat to each other; a fillet weld needs a \
                 corner between the parts"
            }
            Miss::NoOutline => "the fillet weld's section cannot be laid in the corner at the edge",
            Miss::NoSeam => "no face of the part faces the edge across a seam",
            Miss::WideGap => {
                "the gap at the edge is too wide for this groove; to weld across it, make the \
                 root gap as wide as the gap"
            }
            Miss::NoGap => "a square groove (an angle of 0) needs a root gap",
            Miss::TooFarUnder => "the weld's penetration reaches out of the part",
            Miss::UnevenGap => "the gap between the parts is not even along the edge",
            Miss::GapTooHigh => "the weld's gap is higher than its bevel in this corner",
            Miss::GapOut => "the weld's gap reaches out of the part",
            Miss::GapTooDeep => "the weld's gap depth is deeper than the parts",
            Miss::NoRoot => {
                "a gap depth deeper than the groove needs a root gap or a gap between the parts"
            }
            Miss::ContourTooHigh => {
                "the weld's contour height is too large: its face would run into a part or be more \
                 than half a circle"
            }
            Miss::ContourTooLow => {
                "the weld's contour height is too small: its face would not rise over the parts' \
                 round surface"
            }
            Miss::CapOff => {
                "the weld's cap does not end on the parts' surface; make its overlap or the groove \
                 smaller"
            }
        }
    }
}

/// A joint edge: where the first part's contact face (normal `nf`, into
/// the other part) meets its side face (normal `ng`), the normals at the
/// path's start, carried back from where they were read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Joint {
    pub(crate) edge: EdgeName,
    pub(crate) path: Path,
    pub(crate) contact: FaceName,
    pub(crate) nf: V3,
    pub(crate) ng: V3,
    /// Where the normals were read, mm along the path: its middle, but on an
    /// edge that lies flat there (mitcad#7373).
    pub(crate) read_at: f64,
    /// A groove's joint across a seam (mitcad#6562); none where the parts
    /// meet face to face.
    pub(crate) seam: Option<seam::Seam>,
    /// How far along `nf` the other part's face is from the edge: the gap a
    /// fillet is laid across (mitcad#7429); 0 where the parts touch.
    pub(crate) gap: f64,
}

impl Joint {
    /// The joint with its normals `nf` and `ng` as read `at` mm along its
    /// path.
    fn read_from(&mut self, at: f64, nf: V3, ng: V3) {
        let back = inverse(&self.path.motion(at));
        self.nf = unit(back.apply_vector(nf)).unwrap_or(nf);
        self.ng = unit(back.apply_vector(ng)).unwrap_or(ng);
        self.read_at = at;
    }

    /// The first part's side face at the edge: its face that is not the
    /// contact face.
    fn side(&self) -> FaceName {
        let [f0, f1] = self.edge.faces();
        if *f0 == self.contact {
            f1.clone()
        } else {
            f0.clone()
        }
    }

    /// Along the other part's face, away from the first part.
    fn d1(&self) -> V3 {
        across(self.ng, self.nf).unwrap_or(self.ng)
    }

    /// Up the side face, away from the other part.
    fn d2(&self) -> V3 {
        across(scale(self.nf, -1.0), self.ng).unwrap_or(scale(self.nf, -1.0))
    }

    /// The point, the unit vectors `d1`, `d2`, `nf` and the tangent `s` mm
    /// along the path.
    fn at(&self, s: f64) -> (V3, V3, V3, V3, V3) {
        let motion = self.path.motion(s);
        (
            self.path.point(s),
            motion.apply_vector(self.d1()),
            motion.apply_vector(self.d2()),
            motion.apply_vector(self.nf),
            self.path.tangent(s),
        )
    }
}

/// Whether the face with the normal `n` at the point `m` of an edge, `side`
/// the normal of the edge's other face, lies on the other part a little back
/// from the edge, with the other part's material behind it. Right at the edge
/// there is none where the other part ends there too and leans back from it
/// (the sharp outer corner of a miter, mitcad#7286).
fn meets_behind<K: Kernel>(
    k: &K,
    other: &Part<K::Shape>,
    m: V3,
    n: V3,
    side: V3,
) -> Result<bool, String> {
    let Some(out) = across(side, n) else {
        return Ok(false);
    };
    let back = add(m, scale(out, -4.0 * STEP));
    Ok(other.on(k, &[back])? && other.inside(k, &[add(back, scale(n, STEP))])?[0])
}

/// The joint edge `edge` of `part` on `other`, or no farther than `widest`
/// from it, or why it is none (`length` the edge's length when known).
fn joint_of<K: Kernel>(
    k: &K,
    (part, other): (&Part<K::Shape>, &Part<K::Shape>),
    edge: &EdgeName,
    other_box: Option<(V3, V3)>,
    length: Option<f64>,
    widest: f64,
) -> Result<Result<Joint, Miss>, String> {
    let [f0, f1] = edge.faces();
    if f0 == f1 {
        return Ok(Err(Miss::NoContact));
    }
    // Quickly: every point within the other part's box.
    let near = ON_PART + widest;
    let within = |points: &[V3]| {
        other_box.is_none_or(|(low, high)| {
            other
                .local(points)
                .iter()
                .all(|p| (0..3).all(|i| p[i] >= low[i] - near && p[i] <= high[i] + near))
        })
    };
    let path = match part.curve(k, edge)? {
        CurveGeometry::Other { start, end, .. } => {
            // Its ends on the other part before it is read along its length.
            if !within(&[start, end]) || !other.on(k, &[start, end])? {
                return Ok(Err(Miss::NotOnOther));
            }
            match curve_path(k, part, edge, length)? {
                Some(path) => path,
                None => return Ok(Err(Miss::Curved)),
            }
        }
        curve => match Path::of(&curve) {
            Some(path) => path,
            None => return Ok(Err(Miss::Curved)),
        },
    };
    let length = path.length();
    let samples: Vec<V3> = [0.0, 0.25, 0.5, 0.75, 1.0]
        .iter()
        .map(|f| path.point(f * length))
        .collect();
    if !within(&samples) {
        return Ok(Err(Miss::NotOnOther));
    }
    let off = other.distances(k, &samples)?;
    let farthest = off.iter().copied().fold(0.0, f64::max);
    let nearest = off.iter().copied().fold(f64::INFINITY, f64::min);
    let gap = if farthest <= ON_PART {
        0.0
    } else if farthest > near {
        return Ok(Err(Miss::NotOnOther));
    } else if farthest - nearest > ON_PART {
        return Ok(Err(Miss::UnevenGap));
    } else if matches!(path, Path::Curve(_)) {
        return Ok(Err(Miss::Curved));
    } else {
        (farthest + nearest) / 2.0
    };
    // The normals in the middle, turned back to the start.
    let middle = samples[2];
    let (Some(n0), Some(n1)) = (part.normal(k, f0, middle), part.normal(k, f1, middle)) else {
        return Ok(Err(Miss::NoContact));
    };
    let probes = [
        add(middle, sub(scale(n0, gap + STEP), scale(n1, STEP))),
        add(middle, sub(scale(n1, gap + STEP), scale(n0, STEP))),
    ];
    let inside = other.inside(k, &probes)?;
    let (contact, nf, ng) = match (inside[0], inside[1]) {
        (true, false) => (f0.clone(), n0, n1),
        (false, true) => (f1.clone(), n1, n0),
        // Right at the edge nothing: the other part may lean back from it.
        (false, false) if gap <= 0.0 => {
            let met = |n, side| meets_behind(k, other, middle, n, side);
            match (met(n0, n1)?, met(n1, n0)?) {
                (true, false) => (f0.clone(), n0, n1),
                (false, true) => (f1.clone(), n1, n0),
                _ => return Ok(Err(Miss::NoContact)),
            }
        }
        // (An edge near the other part that nothing of it lies across from.)
        _ if gap > 0.0 => return Ok(Err(Miss::NotOnOther)),
        _ => return Ok(Err(Miss::NoContact)),
    };
    let back = path.motion(length / 2.0);
    let back = inverse(&back);
    if gap > 0.0 {
        // Straight across the gap the other part's face, all along.
        let start = back.apply_vector(nf);
        let across_gap: Vec<V3> = [0.0, 0.25, 0.5, 0.75, 1.0]
            .iter()
            .zip(&samples)
            .map(|(f, p)| {
                let nf = path.motion(f * length).apply_vector(start);
                add(*p, scale(nf, gap))
            })
            .collect();
        if !other.on(k, &across_gap)? {
            return Ok(Err(Miss::NotOnOther));
        }
    }
    let mut joint = Joint {
        edge: edge.clone(),
        path,
        contact,
        nf,
        ng,
        read_at: 0.0,
        seam: None,
        gap,
    };
    joint.read_from(length / 2.0, nf, ng);
    Ok(Ok(joint))
}

/// A weld's section at a path's start: its frame and its outline there.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Section {
    pub(crate) frame: SketchFrame,
    /// The bead's corners.
    pub(crate) outline: Vec<[f64; 2]>,
    /// Its face where that is an arc (mitcad#8210).
    pub(crate) face: Option<Face>,
    /// What is taken out of the parts, where that is not the bead.
    pub(crate) cut: Option<Vec<[f64; 2]>>,
    /// The bead reaching into the parts beside round surfaces, which are cut
    /// from it; where it is not laid as it is.
    pub(crate) raw: Option<(Vec<[f64; 2]>, Option<Face>)>,
    /// The corners of `outline` that lie under the bead.
    pub(crate) covered: Vec<usize>,
}

impl Section {
    /// The outline's area.
    pub(crate) fn area(&self) -> f64 {
        self.moments().0
    }

    /// The outline's centroid in the weld's coordinates.
    fn centroid(&self) -> V3 {
        self.frame.point(self.moments().1)
    }

    /// The section moved by `motion`.
    fn moved(&self, motion: &Transform) -> Section {
        Section {
            frame: SketchFrame {
                origin: motion.apply_point(self.frame.origin),
                x_axis: motion.apply_vector(self.frame.x_axis),
                y_axis: motion.apply_vector(self.frame.y_axis),
            },
            ..self.clone()
        }
    }
}

/// The signed area of a closed polygon (positive counter-clockwise).
pub(crate) fn polygon_area(points: &[[f64; 2]]) -> f64 {
    let n = points.len();
    (0..n)
        .map(|i| {
            let (a, b) = (points[i], points[(i + 1) % n]);
            a[0] * b[1] - b[0] * a[1]
        })
        .sum::<f64>()
        / 2.0
}

/// The centroid of a closed polygon.
pub(crate) fn polygon_centroid(points: &[[f64; 2]]) -> [f64; 2] {
    let n = points.len();
    let area = polygon_area(points);
    if area.abs() < 1e-12 {
        let k = n.max(1) as f64;
        return [
            points.iter().map(|p| p[0]).sum::<f64>() / k,
            points.iter().map(|p| p[1]).sum::<f64>() / k,
        ];
    }
    let (mut x, mut y) = (0.0, 0.0);
    for i in 0..n {
        let (a, b) = (points[i], points[(i + 1) % n]);
        let c = a[0] * b[1] - b[0] * a[1];
        x += (a[0] + b[0]) * c;
        y += (a[1] + b[1]) * c;
    }
    [x / (6.0 * area), y / (6.0 * area)]
}

/// A fillet's outline in its frame (x along `d1`, y across it towards
/// `d2`): the corner (with a penetration the point that far under the first
/// part), the toe on the other part, the toe on the side face.
pub(crate) fn fillet_outline(legs: Legs, d1: V3, d2: V3) -> Option<(V3, Vec<[f64; 2]>)> {
    let y = across(d2, d1)?;
    let (c, s) = (dot(d2, d1), dot(d2, y));
    (s > 1e-6).then(|| {
        (
            y,
            vec![
                [0.0 - legs.under, 0.0],
                [legs.along, 0.0],
                [legs.up * c, legs.up * s],
            ],
        )
    })
}

/// A fillet's outline across a gap `gap` wide (mitcad#7429), in the frame of
/// [`fillet_outline`] at the point across the gap from the joint edge, the
/// other part's face normal to the unit `nf`: that point, the toe on the
/// other part, the toe on the side face, and the joint edge where it is no
/// point of the line between the first and the last.
fn gap_outline(legs: Legs, (d1, d2, nf): (V3, V3, V3), gap: f64) -> Option<(V3, Vec<[f64; 2]>)> {
    let y = across(d2, d1)?;
    let edge = scale(nf, -gap);
    let toe = add(edge, scale(d2, legs.up));
    let flat = |v: V3| [dot(v, d1), dot(v, y)];
    let mut outline = vec![[0.0, 0.0], [legs.along, 0.0], flat(toe)];
    if norm(cross(edge, toe)) > SAME_POINT * gap {
        outline.push(flat(edge));
    }
    (polygon_area(&outline) > 1e-9).then_some((y, outline))
}

/// A groove's outline in its frame (x along `nf`, across the joint into the
/// second part; y into the depth): the V of the `bevels` in the first and
/// the second part opened by the root `gaps` into each (mitcad#6702), `depth`
/// deep.
pub(crate) fn groove_outline(depth: f64, bevels: [f64; 2], gaps: [f64; 2]) -> Vec<[f64; 2]> {
    let [g1, g2] = gaps;
    let first = g1 + depth * bevels[0].tan();
    let second = g2 + depth * bevels[1].tan();
    if g1 + g2 <= 1e-9 {
        vec![[-first, 0.0], [second, 0.0], [0.0, depth]]
    } else {
        vec![[-first, 0.0], [second, 0.0], [g2, depth], [-g1, depth]]
    }
}

/// The weld's pieces along a joint `length` long: (from, to) mm along it.
/// A continuous weld is one; an intermittent one `l` long at `pitch`,
/// centred; spots (`from == to`) `pitch` apart at least `end` from the
/// ends, centred.
pub(crate) fn pieces(
    length: f64,
    intermittent: Option<(f64, f64)>,
    spots: Option<(f64, f64)>,
) -> Vec<(f64, f64)> {
    if let Some((pitch, end)) = spots {
        let usable = length - 2.0 * end;
        let n = if usable < 0.0 {
            1
        } else {
            (usable / pitch + 1e-9).floor() as usize + 1
        };
        let first = length / 2.0 - (n - 1) as f64 * pitch / 2.0;
        return (0..n)
            .map(|k| {
                let s = first + k as f64 * pitch;
                (s, s)
            })
            .collect();
    }
    match intermittent {
        None => vec![(0.0, length)],
        Some((l, _)) if l >= length => vec![(0.0, length)],
        Some((l, pitch)) => {
            let n = ((length - l) / pitch + 1e-9).floor() as usize + 1;
            let span = (n - 1) as f64 * pitch + l;
            let first = (length - span) / 2.0;
            (0..n)
                .map(|k| {
                    let s = first + k as f64 * pitch;
                    (s, s + l)
                })
                .collect()
        }
    }
}

/// Whether the paths' ends close loops (each met by another's, a whole
/// circle by itself).
pub(crate) fn closes(paths: &[Path]) -> bool {
    if paths.is_empty() {
        return false;
    }
    if paths.iter().all(Path::whole) {
        return true;
    }
    let ends: Vec<V3> = paths
        .iter()
        .filter(|p| !p.whole())
        .flat_map(|p| {
            let (a, b) = p.ends();
            [a, b]
        })
        .collect();
    ends.iter().enumerate().all(|(i, p)| {
        let met = ends
            .iter()
            .enumerate()
            .filter(|(j, q)| *j != i && distance(*p, **q) < SAME_POINT)
            .count();
        met % 2 == 1
    })
}

/// A closed polygon of lines `c<first>` … in the frame's coordinates,
/// counter-clockwise.
fn polygon(first: u32, outline: &[[f64; 2]]) -> ProfileRegion {
    let mut points = outline.to_vec();
    if polygon_area(&points) < 0.0 {
        points.reverse();
    }
    let n = points.len() as u32;
    let id = |i: u32| curve(first + (i % n));
    let segments: Vec<ProfileSegment> = (0..n)
        .map(|i| ProfileSegment {
            key: SegmentKey::between(id(i), id(i + n - 1), id(i + 1)),
            geometry: SegmentGeometry::Line {
                start: points[i as usize],
                end: points[((i + 1) % n) as usize],
            },
        })
        .collect();
    let key = RegionKey::new(segments.iter().map(|s| s.key.clone())).expect("a loop has segments");
    ProfileRegion {
        key,
        loops: vec![ProfileLoop { segments }],
    }
}

/// A circle of `diameter` at the frame's origin, the curve `c<first>`.
fn circle(first: u32, diameter: f64) -> ProfileRegion {
    let segment = ProfileSegment {
        key: SegmentKey::closed(curve(first)),
        geometry: SegmentGeometry::Circle {
            center: [0.0, 0.0],
            radius: diameter / 2.0,
            start: 0.0,
        },
    };
    let key = RegionKey::new([segment.key.clone()]).expect("a loop has segments");
    ProfileRegion {
        key,
        loops: vec![ProfileLoop {
            segments: vec![segment],
        }],
    }
}

/// A point on a part's face and the face's outward unit normal there.
type OnFace = (V3, V3);

/// A fillet's section laid at a point of its joint ([`laid_at`]).
struct LaidSection {
    /// The bead's section.
    section: Section,
    /// Its legs alone: without a bevel height, gap or contour of its own.
    bare: Section,
    /// The bead's middle there.
    centre: V3,
    /// The bead's section reaching into the parts, where it can.
    reaching: Option<Section>,
    /// What is cut out of the first part apart from the bead (mitcad#8210).
    tools: Option<Tools>,
}

/// The sections of the tools that cut a fillet's bevel and its gap out of the
/// first part, where the bead itself does not (mitcad#8210).
#[derive(Debug, Clone, PartialEq)]
struct Tools {
    bevel: Section,
    slot: Option<Section>,
}

/// A fillet's sections laid on the faces at places along its joint edge
/// (mitcad#5720).
#[derive(Debug, Clone, Default, PartialEq)]
struct Sections {
    /// Mm along the edge, the section there.
    laid: Vec<(f64, Section)>,
    /// The same sections reaching into the parts ([`wedge`], mitcad#7449),
    /// which a solid bead of a weld without a gap is lofted through; None
    /// where one of them has no such reach.
    wedges: Option<Vec<Section>>,
    /// A point well inside the bead at each.
    centres: Vec<V3>,
    /// The legs alone at each ([`drift`] reads them).
    bare: Vec<Section>,
    /// The tools that cut the first part at each (mitcad#8210); empty where
    /// the bead cuts it, or where one of them cannot be laid.
    tools: Vec<Tools>,
}

/// A joint and what of the weld goes along it.
struct Laid {
    joint: Joint,
    /// The section at the path's start (none for spots).
    section: Option<Section>,
    /// The stretches the weld runs along, in order: the whole edge, but
    /// where a fillet leaves flat places out (mitcad#7373).
    stretches: Vec<Stretch>,
    /// What it leaves out, (from, to) mm along the path.
    gaps: Vec<(f64, f64)>,
}

/// The faces a fillet's sections along a curved joint edge are laid on
/// (mitcad#5720): the first part's side face, and the other part's face
/// under the first toe, found at the first section and again where a toe
/// leaves it.
struct LegFaces {
    side: FaceName,
    other: Option<FaceName>,
}

/// The places from `from` to `to` mm along a curved joint where a fillet's
/// sections are laid, at most [`SECTION_STEP`] apart, both ends included.
fn section_places(from: f64, to: f64) -> Vec<f64> {
    let (fewest, most) = SECTION_COUNT;
    let count = (((to - from) / SECTION_STEP).ceil().max(0.0) as usize).clamp(fewest, most);
    (0..count)
        .map(|i| from + (to - from) * i as f64 / count as f64)
        .chain([to])
        .collect()
}

/// A fillet's sections laid on the parts' faces at places from `from` to
/// `to` mm along the curved joint `joint` (mitcad#5720; [`section_places`],
/// [`laid_at`]). Or why the fillet does not fit there.
fn laid_sections<K: Kernel>(
    k: &K,
    legs: Legs,
    joint: &Joint,
    (part, other): (&Part<K::Shape>, &Part<K::Shape>),
    faces: &mut LegFaces,
    (from, to): (f64, f64),
) -> Result<Result<Sections, Miss>, String> {
    let places = section_places(from, to);
    let mut out = Vec::with_capacity(places.len());
    let mut wedges = Some(Vec::with_capacity(places.len()));
    let mut centres = Vec::with_capacity(places.len());
    let mut bare = Vec::with_capacity(places.len());
    let mut tools = Vec::new();
    for s in places {
        match laid_at(k, legs, joint, (part, other), faces, s)? {
            Ok(here) => {
                out.push((s, here.section));
                centres.push(here.centre);
                bare.push(here.bare);
                tools.extend(here.tools);
                match (&mut wedges, here.reaching) {
                    (Some(all), Some(one)) => all.push(one),
                    _ => wedges = None,
                }
            }
            Err(miss) => return Ok(Err(miss)),
        }
    }
    let outside = |inside: Vec<bool>| inside.iter().all(|b| !b);
    if !outside(part.inside(k, &centres)?) || !outside(other.inside(k, &centres)?) {
        return Ok(Err(Miss::NotOutside));
    }
    if tools.len() < out.len() {
        tools.clear();
    }
    Ok(Ok(Sections {
        laid: out,
        wedges,
        centres,
        bare,
        tools,
    }))
}

/// The corner a fillet's section stands in: the joint edge's point `root`
/// and unit tangent `t`, and the outward unit normals there of the other
/// part's face and the first part's side face.
struct WedgeCorner {
    root: V3,
    t: V3,
    other: V3,
    side: V3,
}

/// A laid fillet's section reaching `depth` mm into the parts (mitcad#7449),
/// its points in the order of the section's outline (`laid_sections`: the
/// first leg on the other part, the second on the side face, `under` along
/// the contact face), in the plane square to `t`.
///
/// Straight steps along a curved face lie beside it: on a round pipe a
/// 3 mm leg's four steps dip 0.001 mm into the pipe, and between two sections
/// the loft swings 0.0002 mm to either side of it, both far more than the
/// faces' tolerance. A bead of such steps crosses the pipe all along, and a
/// join with the pipe or a cut fails. So each point on a leg goes straight
/// into its part, deeper where the face bows towards the bead between two
/// points; the corner goes into both; and the slanted face runs on along its
/// own line beyond both toes. The parts cut from it leave the legs on their
/// own faces ([`fitted`]). With a penetration (mitcad#6571) the bead lies
/// inside the first part, and reaches into the other part only.
///
/// None where a leg's face stands along the section or the slanted face
/// leaves a toe along the part's face instead of out of it.
///
/// A face `rise` mm out of the straight line (mitcad#8210) goes on round its
/// circle beyond the toes; with the points, how far it rises out of the line
/// between where it ends then. (The bead's first and last steps are longer
/// than the leg's by about the depth, and lie that little less deep in the
/// middle.)
fn wedge(
    corner: &WedgeCorner,
    first: &[OnFace],
    second: &[OnFace],
    under: &[OnFace],
    depth: f64,
    rise: f64,
) -> Option<(Vec<V3>, f64)> {
    let t = corner.t;
    let flat = |n: V3| flat(t, n);
    let into = |at: &OnFace, by: f64| into(t, at, by);
    let [.., before_toe, toe] = first else {
        return None;
    };
    let [.., before_top, top] = second else {
        return None;
    };
    let line = FaceLine::new(toe.0, top.0, corner.root, t, rise)?;
    let other_root = (corner.root, corner.other);
    let mut points = Vec::with_capacity(first.len() + second.len() + under.len() + 1);
    if under.is_empty() {
        let down = depth + bow(other_root, first);
        let back = depth + bow((corner.root, corner.side), second);
        // The corner as deep under both faces.
        let (m1, part1) = flat(corner.other)?;
        let (m2, part2) = flat(corner.side)?;
        let (r1, r2) = (-down / part1, -back / part2);
        let c = dot(m1, m2);
        let det = 1.0 - c * c;
        if det < 1e-4 {
            return None;
        }
        points.push(add(
            corner.root,
            add(
                scale(m1, (r1 - c * r2) / det),
                scale(m2, (r2 - c * r1) / det),
            ),
        ));
        for at in &first[..first.len() - 1] {
            points.push(into(at, down)?);
        }
        let to = beyond(before_toe, toe, line.at_toe, down, depth)?;
        let up_to = beyond(before_top, top, line.at_top, back, depth)?;
        points.push(to);
        points.push(up_to);
        for at in second[..second.len() - 1].iter().rev() {
            points.push(into(at, back)?);
        }
        Some((points, line.rise(to, up_to)))
    } else {
        // The contact face looks into the other part.
        let under: Vec<OnFace> = under.iter().map(|(p, n)| (*p, scale(*n, -1.0))).collect();
        let [.., before_far, far] = under.as_slice() else {
            return None;
        };
        let down = depth + bow(other_root, first).max(bow(other_root, &under));
        points.push(into(&other_root, down)?);
        for at in &first[..first.len() - 1] {
            points.push(into(at, down)?);
        }
        let to = beyond(before_toe, toe, line.at_toe, down, depth)?;
        points.push(to);
        points.push(top.0);
        let side = Onward {
            dir: unit(sub(far.0, top.0))?,
            round: None,
        };
        points.push(beyond(before_far, far, side, down, depth)?);
        for at in under[..under.len() - 1].iter().rev() {
            points.push(into(at, down)?);
        }
        Some((points, line.rise(to, top.0)))
    }
}

/// A part's shape in the weld's coordinates.
fn placed_shape<K: Kernel>(k: &K, part: &Part<K::Shape>) -> Result<K::Shape, String> {
    if part.linked() {
        k.transform_shape(&part.shape, &part.out, None)
            .map_err(kernel_error)
    } else {
        Ok(part.shape.clone())
    }
}

/// What `tool` leaves of `pieces`.
fn cut_by<K: Kernel>(k: &K, pieces: &[K::Shape], tool: &K::Shape) -> Result<Vec<K::Shape>, String> {
    let targets: Vec<&K::Shape> = pieces.iter().collect();
    let output = k
        .boolean(BooleanOp::Cut, &targets, tool)
        .map_err(kernel_error)?;
    let mut left: Vec<K::Shape> = pieces
        .iter()
        .zip(&output.touched)
        .filter(|(_, touched)| !**touched)
        .map(|(piece, _)| piece.clone())
        .collect();
    left.extend(output.pieces.into_iter().map(|p| p.shape));
    Ok(left)
}

/// What `tools` leave of a part's `shape` (mitcad#8210).
fn without<K: Kernel>(
    k: &K,
    shape: &K::Shape,
    tools: &[&K::Shape],
) -> Result<Vec<K::Shape>, String> {
    let mut pieces = body_lumps(k, shape);
    for tool in tools {
        pieces = cut_by(k, &pieces, tool)?;
    }
    Ok(pieces)
}

/// The beads of a fillet laid on curved faces (mitcad#7449): the lofts
/// through its sections reaching into the parts ([`wedge`]), united, less
/// the `parts` they reach into (in the weld's coordinates), so that the
/// bead's legs lie on the parts'
/// own faces and a join with a part or a cut has the same faces on both
/// sides (each cut by a copy of the part on surfaces of its own,
/// [`Kernel::own_surfaces`]). A groove's cap beside round surfaces likewise
/// (mitcad#8210). The leg's faces are named
/// `<weld>:leg(<the part's face>)`. What a loft reaches through a part
/// thinner than that depth is no bead: only the pieces that hold one of
/// `centres`, points well inside the bead, stay.
fn fitted<K: Kernel>(
    k: &K,
    feature: FeatureUid,
    lofts: &[K::Shape],
    centres: &[V3],
    parts: &[K::Shape],
) -> Result<Vec<K::Shape>, String> {
    let united = if let [one] = lofts {
        one.clone()
    } else {
        let refs: Vec<&K::Shape> = lofts.iter().collect();
        k.unite(&refs).map_err(kernel_error)?
    };
    let mut pieces = body_lumps(k, &united);
    let lumps = pieces.len();
    for shape in parts {
        // On surfaces of its own: the bead's legs then lie on copies of the
        // part's faces, not on the very surfaces the part has, which a later
        // join with the part or a cut may take wrongly
        // ([`Kernel::own_surfaces`]). A precaution: no fault of a bead has
        // been traced to a shared surface.
        let tool = k
            .rename_faces(shape, &format!("{feature}:leg"), &[])
            .and_then(|named| k.own_surfaces(&named))
            .map_err(kernel_error)?;
        pieces = cut_by(k, &pieces, &tool)?;
    }
    if pieces.len() > lumps {
        let mut beads = Vec::with_capacity(lumps);
        for piece in pieces {
            let inside = k.points_inside(&piece, centres).map_err(kernel_error)?;
            if inside.iter().any(|b| *b) {
                beads.push(piece);
            }
        }
        pieces = beads;
    }
    if pieces.is_empty() {
        return Err(Miss::NotOutside.words().to_owned());
    }
    Ok(pieces)
}

/// A fillet's section laid on the parts' faces `s` mm along the curved joint
/// `joint` (mitcad#5720), and the bead's middle there: the faces' own normals
/// there give `d1` and `d2` square to the edge, and each leg is laid on its
/// face ([`Part::walk`]), so that the section stands in the corner the faces
/// make there, however they turn along the edge. The outline: the corner, the
/// first leg's points to its toe on the other part, the second leg's from
/// its toe on the side face back; with a penetration (mitcad#6571) that
/// toe, then the points laid under the first part along its contact face
/// from the farthest back. With them the same section reaching into the
/// parts ([`wedge`], mitcad#7449), where it can. A bevel height below the
/// second leg, and a gap, are laid on the faces the same way, with the tools
/// that cut them (mitcad#8210). Or why the fillet does not fit there.
fn laid_at<K: Kernel>(
    k: &K,
    legs: Legs,
    joint: &Joint,
    (part, other): (&Part<K::Shape>, &Part<K::Shape>),
    faces: &mut LegFaces,
    s: f64,
) -> Result<Result<LaidSection, Miss>, String> {
    let Some(corner) = Corner::at(k, part, joint, &faces.side, s) else {
        return Ok(Err(Miss::NoContact));
    };
    let (d1, d2) = match corner.legs() {
        Ok(directions) => directions,
        Err(miss) => return Ok(Err(miss)),
    };
    let (p, t) = (corner.p, corner.t);
    // The first leg on the other part's face under it.
    let mut first = match &faces.other {
        Some(face) => other.walk(k, face, (p, d1, t), legs.along),
        None => None,
    };
    if first.is_none() {
        faces.other = other.face_toward(k, p, d1)?;
        first = match &faces.other {
            Some(face) => other.walk(k, face, (p, d1, t), legs.along),
            None => None,
        };
    }
    let Some(first_on) = first else {
        return Ok(Err(Miss::NoFace));
    };
    let Some(second_on) = part.walk(k, &faces.side, (p, d2, t), legs.up) else {
        return Ok(Err(Miss::NoSide));
    };
    let under = if legs.under > 0.0 {
        let back = scale(d1, -1.0);
        match part.walk(k, &joint.contact, (p, back, t), legs.under) {
            Some(points) => points,
            None => return Ok(Err(Miss::TooFarUnder)),
        }
    } else {
        Vec::new()
    };
    let Some(y) = across(d2, d1) else {
        return Ok(Err(Miss::NoOutline));
    };
    let frame = SketchFrame {
        origin: p,
        x_axis: d1,
        y_axis: y,
    };
    let flat = |q: &V3| {
        let v = sub(*q, p);
        [dot(v, d1), dot(v, y)]
    };
    let on = |(q, _): &OnFace| flat(q);
    let first: Vec<[f64; 2]> = first_on.iter().map(on).collect();
    let second: Vec<[f64; 2]> = second_on.iter().map(on).collect();
    // Round faces that bend away from a wide corner faster than the legs
    // rise out of it leave no bead between them (mitcad#7373).
    if !stretches::clears(&first, &second) {
        return Ok(Err(Miss::NoOutline));
    }
    // What the bead lies on: the legs but for their toes.
    let lies_on: Vec<[f64; 2]> = first[..LEG_PIECES - 1]
        .iter()
        .chain(&second[..LEG_PIECES - 1])
        .copied()
        .collect();
    let beside = [first[LEG_PIECES - 2], second[LEG_PIECES - 2]];
    let mut outline = vec![[0.0, 0.0]];
    outline.extend(first);
    if under.is_empty() {
        outline.extend(second.into_iter().rev());
    } else {
        outline.extend(second.last());
        outline.extend(under.iter().rev().map(on));
    }
    if polygon_area(&outline) <= 1e-9 {
        return Ok(Err(Miss::NoOutline));
    }
    let bare = Section::new(frame, outline);
    let face = match contour::face_of(&bare.outline, LEG_PIECES, legs.rise, beside) {
        Ok(face) => face,
        Err(miss) => return Ok(Err(miss)),
    };
    if face.is_some_and(|face| !contour::clears_hollow(&bare.outline, face, &lies_on)) {
        return Ok(Err(Miss::ContourTooHigh));
    }
    let shorter = legs.along.min(legs.up);
    let depth = STEP.min(WEDGE_DEPTH * shorter);
    let laid = |(points, rise): (Vec<V3>, f64)| Section {
        face: face.map(|_| Face {
            from: LEG_PIECES,
            rise,
        }),
        ..Section::new(frame, points.iter().map(flat).collect())
    };
    let at_edge = WedgeCorner {
        root: p,
        t,
        other: scale(corner.nf, -1.0),
        side: corner.ng,
    };
    let centre = add(p, legs.middle(d1, d2));
    if !legs.apart() {
        let reaching = wedge(&at_edge, &first_on, &second_on, &under, depth, legs.rise).map(laid);
        return Ok(Ok(LaidSection {
            section: Section {
                face,
                ..bare.clone()
            },
            bare,
            centre,
            reaching,
            tools: None,
        }));
    }
    // The bevel's end on the side face, and the gap's under the part.
    let Some(bevel) = part.walk(k, &faces.side, (p, d2, t), legs.bevel) else {
        return Ok(Err(Miss::NoSide));
    };
    let deep = if legs.slotted() {
        match part.walk(k, &joint.contact, (p, scale(d1, -1.0), t), legs.deep) {
            Some(points) => points,
            None => return Ok(Err(Miss::GapOut)),
        }
    } else {
        Vec::new()
    };
    let on_faces = LaidLegs {
        first: &first_on,
        second: &second_on,
        bevel: &bevel,
        under: &under,
        deep: &deep,
    };
    let mut outline = bare.outline[..=LEG_PIECES + 1].to_vec();
    outline.extend(on_faces.above_bevel(legs).map(on));
    if legs.bevelled() {
        outline.extend(bevel.last().map(on));
    }
    let gap = if legs.slotted() {
        let Some(gap) = on_faces.gap(t, legs.slot) else {
            return Ok(Err(Miss::GapTooHigh));
        };
        let up = scale(corner.nf, -1.0);
        if !part
            .inside(k, &contour::over_gap(legs, &deep, d1, up))?
            .iter()
            .all(|b| *b)
        {
            return Ok(Err(Miss::GapOut));
        }
        Some(gap)
    } else {
        None
    };
    match gap.filter(|_| legs.fill) {
        Some((meets, end)) => {
            outline.extend([flat(&meets), flat(&end)]);
            outline.extend(deep.iter().rev().map(on));
        }
        None => outline.extend(under.iter().rev().map(on)),
    }
    let section = Section {
        face,
        ..Section::new(frame, outline)
    };
    let straight = |points: Vec<V3>| Section::new(frame, points.iter().map(flat).collect());
    let slot = match gap {
        Some(_) => at_edge
            .slot(&on_faces, (d1, d2), legs.slot, depth)
            .map(|points| Some(straight(points))),
        None => Some(None),
    };
    let tools = at_edge
        .bevel(&on_faces, depth)
        .zip(slot)
        .map(|(bevel, slot)| Tools {
            bevel: straight(bevel),
            slot,
        });
    let reaching = FaceLine::new(
        first_on[LEG_PIECES - 1].0,
        second_on[LEG_PIECES - 1].0,
        p,
        t,
        legs.rise,
    )
    .and_then(|line| at_edge.bead(&on_faces, legs, &line, depth))
    .map(laid);
    Ok(Ok(LaidSection {
        section,
        bare,
        centre,
        reaching,
        tools,
    }))
}

/// How far (mm) the section laid on the faces (`here`, its legs in
/// [`LEG_PIECES`] steps) lies from the fillet's triangle `section` moved by
/// `motion`, its legs cut in as many steps: the farthest corner. With a
/// penetration (mitcad#6571) the second row of steps is the one under the
/// first part, after the toe on the side face.
fn drift(section: &Section, motion: &Transform, here: &Section) -> f64 {
    let carried = section.moved(motion);
    let root = carried.frame.origin;
    let [under, a, b] = match carried.outline.as_slice() {
        [u, a, b] => [u, a, b].map(|c| carried.frame.point(*c)),
        _ => return f64::INFINITY,
    };
    let penetrates = distance(under, root) > SAME_POINT;
    let n = here.outline.len();
    if n != 2 * LEG_PIECES + 1 + usize::from(penetrates) {
        return f64::INFINITY;
    }
    let at = |i: usize| here.frame.point(here.outline[i]);
    let back = if penetrates { under } else { b };
    let mut far = distance(root, at(0)).max(distance(b, at(LEG_PIECES + 1)));
    for j in 1..=LEG_PIECES {
        let f = j as f64 / LEG_PIECES as f64;
        far = far.max(distance(add(root, scale(sub(a, root), f)), at(j)));
        far = far.max(distance(add(root, scale(sub(back, root), f)), at(n - j)));
    }
    far
}

/// Whether the first part bears a fillet's penetration at the point `m` of
/// the joint edge (mitcad#6571): its contact face runs on under the part as
/// far as the bead reaches (not over a bore), the bead's slanted side runs
/// inside the part, and on a round joint the bead stays short of the axis
/// it is revolved about.
fn bears_penetration<K: Kernel>(
    k: &K,
    joint: &Joint,
    part: &Part<K::Shape>,
    legs: Legs,
    (m, d1, d2, t): (V3, V3, V3, V3),
) -> Result<bool, String> {
    if let Path::Arc { center, radius, .. } = &joint.path
        && dot(sub(*center, m), d1) < 0.0
        && legs.under > radius - STEP
    {
        return Ok(false);
    }
    let back = scale(d1, -1.0);
    if part
        .walk(k, &joint.contact, (m, back, t), legs.under)
        .is_none()
    {
        return Ok(false);
    }
    // The slanted side's middle, a little towards the joint edge.
    let slant = add(scale(back, legs.under), scale(d2, legs.up));
    Ok(part.inside(k, &[add(m, scale(slant, 0.49))])?[0])
}

/// Whether the first part bears a fillet's gap at the point `m` of the joint
/// edge (mitcad#8210): its contact face runs on under the part to the gap's
/// end, the part goes on over the gap there, and on a round joint the gap
/// stays short of the axis it is revolved about.
fn bears_gap<K: Kernel>(
    k: &K,
    joint: &Joint,
    part: &Part<K::Shape>,
    legs: Legs,
    (m, d1, nf, t): (V3, V3, V3, V3),
) -> Result<bool, String> {
    if let Path::Arc { center, radius, .. } = &joint.path
        && dot(sub(*center, m), d1) < 0.0
        && legs.deep > radius - STEP
    {
        return Ok(false);
    }
    let back = (m, scale(d1, -1.0), t);
    let Some(deep) = part.walk(k, &joint.contact, back, legs.deep) else {
        return Ok(false);
    };
    let over = contour::over_gap(legs, &deep, d1, scale(nf, -1.0));
    Ok(part.inside(k, &over)?.iter().all(|b| *b))
}

/// The bead (or a tool) of a piece from `from` to `to` mm along a straight or
/// round joint, or one along a curve that carries its section: `region` in
/// `frame`, the section's place at `from`, extruded, revolved or swept. `n`
/// is the piece's number.
fn along_path<K: Kernel>(
    ctx: &mut EvalContext<'_, K>,
    path: &Path,
    (from, to): (f64, f64),
    n: usize,
    frame: SketchFrame,
    region: ProfileRegion,
) -> Result<K::Shape, String> {
    let length = to - from;
    let regions = [region];
    match path {
        Path::Line { .. } => extrude(ctx, frame, &regions, path.tangent(from), 0.0, length),
        Path::Arc {
            center,
            axis,
            radius,
            ..
        } => ctx
            .kernel
            .revolve(&RevolveSpec {
                feature: ctx.uid,
                frame,
                regions: &regions,
                axis: Axis {
                    origin: *center,
                    direction: *axis,
                },
                angle1: length / radius,
                angle2: None,
                target: None,
            })
            .map_err(kernel_error),
        Path::Curve(c) => {
            // The section at the piece's start swept along the edge's curve
            // to its end: the extent is a fraction of the curve beyond the
            // section (of a closed curve, of its whole length).
            let beyond = if path.whole() {
                c.length
            } else {
                c.length - from
            };
            let along = [PathCurve {
                name: format!("{}:path{}", ctx.uid, n + 1),
                curve: c.curve.clone(),
            }];
            ctx.kernel
                .sweep(&SweepSpec {
                    feature: ctx.uid,
                    frame,
                    regions: &regions,
                    path: &along,
                    extent1: (length / beyond).clamp(0.0, 1.0),
                    extent2: 0.0,
                    orientation: SweepOrientation::Perpendicular,
                    twist: 0.0,
                    taper: 0.0,
                    guide: None,
                    binormal: None,
                    end_scale: 1.0,
                    path_frame: None,
                    tips: [None, None],
                    older_start: false,
                })
                .map_err(kernel_error)
        }
    }
}

/// The weld's section at a joint's start, checked against the parts.
fn section_of<K: Kernel>(
    k: &K,
    values: &Values,
    joint: &Joint,
    part: &Part<K::Shape>,
    other: &Part<K::Shape>,
    found: bool,
) -> Result<Result<Option<Section>, Miss>, String> {
    let size = values.size;
    let (m, d1, d2, nf, t) = joint.at(joint.read_at);
    let (p0, d1s, d2s, nfs, _) = joint.at(0.0);
    match values.kind {
        WeldType::Fillet => {
            let legs = values.legs();
            if dot(d1, d2) < FLAT {
                return Ok(Err(Miss::Flat));
            }
            // Across a gap the first leg starts at the point across from the
            // edge (mitcad#7429).
            let root = add(m, scale(nf, joint.gap));
            // Each toe on its face, also where the face is curved
            // (mitcad#5720): a toe a leg along a tangent lies off a round
            // pipe by the face's bend, though the face bears it.
            if !other.bears(k, None, (root, d1, t), legs.along)? {
                return Ok(Err(Miss::NoFace));
            }
            if !part.bears(k, Some(&joint.side()), (m, d2, t), legs.up)? {
                return Ok(Err(Miss::NoSide));
            }
            let centre = add(
                add(m, legs.middle(d1, d2)),
                scale(nf, 2.0 * joint.gap / 3.0),
            );
            if other.inside(k, &[centre])?[0] || part.inside(k, &[centre])?[0] {
                return Ok(Err(Miss::NotOutside));
            }
            if legs.under > 0.0 && !bears_penetration(k, joint, part, legs, (m, d1, d2, t))? {
                return Ok(Err(Miss::TooFarUnder));
            }
            if legs.slotted() && !bears_gap(k, joint, part, legs, (m, d1, nf, t))? {
                return Ok(Err(Miss::GapOut));
            }
            if found {
                // A hollow the part closes round (a tube's bore): a ray from
                // the toe on along d1, just above the other part's face,
                // meets the part again.
                let from = add(add(root, scale(d1, legs.along)), scale(nf, -STEP));
                let reach = part.reach(k, from);
                if !part
                    .crossings(k, from, add(from, scale(d1, reach)))?
                    .is_empty()
                {
                    return Ok(Err(Miss::Enclosed));
                }
            }
            if joint.gap <= 0.0 {
                return Ok(contour::fillet_section(legs, p0, d1s, d2s).map(Some));
            }
            let Some((y, outline)) = gap_outline(legs, (d1s, d2s, nfs), joint.gap) else {
                return Ok(Err(Miss::NoOutline));
            };
            let edge = outline.get(3).copied().unwrap_or([0.0; 2]);
            let face = match contour::face_of(&outline, 1, legs.rise, [[0.0; 2], edge]) {
                Ok(face) => face,
                Err(miss) => return Ok(Err(miss)),
            };
            let frame = SketchFrame {
                origin: add(p0, scale(nfs, joint.gap)),
                x_axis: d1s,
                y_axis: y,
            };
            Ok(Ok(Some(Section {
                face,
                ..Section::new(frame, outline)
            })))
        }
        WeldType::Groove => {
            if let Some(seam) = &joint.seam {
                return Ok(seam::groove_section(k, values, joint, seam, (part, other))?.map(Some));
            }
            if values.takes_gap() {
                return Ok(Err(Miss::NoGap));
            }
            let Some(depth_dir) = across(scale(joint.ng, -1.0), joint.nf) else {
                return Ok(Err(Miss::NoContact));
            };
            let motion = joint.path.motion(joint.read_at);
            let y_mid = motion.apply_vector(depth_dir);
            let deep = size - STEP;
            let probes = [
                add(add(m, scale(nf, -STEP)), scale(y_mid, deep)),
                add(add(m, scale(nf, STEP)), scale(y_mid, deep)),
            ];
            if !part.inside(k, &probes[..1])?[0] || !other.inside(k, &probes[1..])?[0] {
                return Ok(Err(Miss::TooDeep));
            }
            let mut outline = groove_outline(size, values.bevels, values.gaps);
            // The gap under the groove's root (mitcad#8210).
            let slotted = values.slotted();
            if slotted {
                if outline.len() < 4 {
                    return Ok(Err(Miss::NoRoot));
                }
                let lower = probes.map(|p| add(p, scale(y_mid, values.deep - size)));
                if !part.inside(k, &lower[..1])?[0] || !other.inside(k, &lower[1..])?[0] {
                    return Ok(Err(Miss::GapTooDeep));
                }
                let bottom = [-values.gaps[0], values.gaps[1]];
                outline = contour::deepened(outline, bottom, values.deep);
            }
            let frame = SketchFrame {
                origin: p0,
                x_axis: nfs,
                y_axis: depth_dir,
            };
            let prepared = (outline, slotted);
            Ok(contour::capped(k, values, joint, (part, other), frame, prepared)?.map(Some))
        }
        WeldType::Spot => {
            // The overlap: the first spot place in from the edge on both
            // parts' faces.
            let c = add(m, scale(d1, -size));
            if !other.on(k, &[c])? || !part.on(k, &[c])? {
                return Ok(Err(Miss::SpotOff));
            }
            Ok(Ok(None))
        }
        WeldType::Stake => {
            // The first part's thickness across the joint, the other's
            // through it.
            let reach = part.reach(k, m).max(other.reach(k, m));
            let into_part = add(add(m, scale(nf, -STEP)), scale(d1, -STEP));
            let width = part
                .crossings(k, into_part, add(into_part, scale(d1, -reach)))?
                .into_iter()
                .find(|(_, enters)| !enters)
                .map(|(t, _)| STEP + t * reach);
            let into_other = add(add(m, scale(nf, STEP)), scale(d1, -STEP));
            let through = other
                .crossings(k, into_other, add(into_other, scale(nf, reach)))?
                .into_iter()
                .find(|(_, enters)| !enters)
                .map(|(t, _)| STEP + t * reach);
            let (Some(width), Some(through)) = (width, through) else {
                return Ok(Err(Miss::NoThickness));
            };
            let u = width / 2.0;
            let half = size / 2.0;
            Ok(Ok(Some(Section::new(
                SketchFrame {
                    origin: p0,
                    x_axis: scale(d1s, -1.0),
                    y_axis: nfs,
                },
                vec![
                    [u - half, -size],
                    [u + half, -size],
                    [u + half, through],
                    [u - half, through],
                ],
            ))))
        }
    }
}

/// The joint edge across the first part from `joint`: of `candidates`
/// (the part's joint edges), one on the same contact face running the
/// same way, its `d1` the opposite, nearest to it.
fn opposite<'j>(joint: &Joint, candidates: &'j [Joint]) -> Option<&'j Joint> {
    let length = joint.path.length();
    let (m, d1, _, _, t) = joint.at(length / 2.0);
    candidates
        .iter()
        .filter(|c| c.edge != joint.edge && c.contact == joint.contact)
        .filter(|c| {
            let (_, d1c, _, _, tc) = c.at(c.path.length() / 2.0);
            dot(d1c, d1) < -0.9 && dot(tc, t).abs() > 0.99
        })
        .min_by(|a, b| {
            let da = distance(a.path.point(a.path.length() / 2.0), m);
            let db = distance(b.path.point(b.path.length() / 2.0), m);
            da.total_cmp(&db)
        })
}

/// The part's joint edges on the other part, or no farther than `widest`
/// from it (each with why it is none).
fn all_joints<K: Kernel>(
    k: &K,
    part: &Part<K::Shape>,
    other: &Part<K::Shape>,
    widest: f64,
) -> Result<Vec<Result<Joint, Miss>>, String> {
    let other_box = k
        .bounding_box(&other.shape)
        .ok()
        .flatten()
        .map(|b| (b.min, b.max));
    let mut out = Vec::new();
    for info in k.edges(&part.shape).map_err(kernel_error)? {
        let Some(name) = info.name else {
            continue;
        };
        let Ok(edge) = name.parse::<EdgeName>() else {
            continue;
        };
        // A seam (a round face meeting itself) is no joint edge to look
        // for, nor why none fits (mitcad#5720).
        let [f0, f1] = edge.faces();
        if f0 == f1 {
            continue;
        }
        out.push(joint_of(
            k,
            (part, other),
            &edge,
            other_box,
            Some(info.length),
            widest,
        )?);
    }
    Ok(out)
}

/// A refusal at an edge: the words a person reads with the edge's place,
/// and the agents' detail naming it.
fn refused(miss: Miss, body: BodyUid, edge: &EdgeName) -> String {
    crate::notice::placed(
        miss.words(),
        crate::notice::NoticePlace::edge(edge.to_string()).in_body(&body.to_string()),
        format!("edge {edge} of {body}: {}", miss.words()),
    )
}

impl<K: Kernel> Evaluate<K> for WeldDef {
    fn evaluate(&self, ctx: &mut EvalContext<'_, K>) -> Result<FeatureOutput<K::Shape>, String> {
        let values = Values::new(self, &mut |id| ctx.param(id))?;
        let part = Part::read(ctx, self.body, self.first_link())?;
        let other = Part::read(ctx, self.other, self.second_link())?;
        let k = ctx.kernel;
        let found = self.edges.is_empty();
        let solid = self.bead == WeldBead::Solid;
        // What a solid fillet weld reaches under the first part it takes
        // out of it (mitcad#6571).
        let legs = values.legs();
        let penetrates = self.kind == WeldType::Fillet && legs.under > 0.0;
        // The tools cut it where the bead is not what is taken out
        // (mitcad#8210).
        let apart = self.kind == WeldType::Fillet && legs.apart();
        if penetrates && solid && part.linked() {
            return Err(
                "a solid fillet weld with penetration cuts into the part it welds, so that part \
                 must be one of the weld's own component"
                    .to_owned(),
            );
        }
        // The joint edges; one part has none on itself, but a seam
        // (mitcad#6562).
        let one_part = part.is(&other);
        let candidates = if one_part {
            Vec::new()
        } else {
            all_joints(k, &part, &other, values.bridged())?
        };
        let usable: Vec<Joint> = candidates.iter().filter_map(|c| c.clone().ok()).collect();
        // A groove where the parts do not meet face to face anywhere: a seam
        // across a gap (mitcad#6562).
        let (seam_joint, seam_miss) = if found && self.kind == WeldType::Groove && usable.is_empty()
        {
            match seam::found(k, &values, (&part, &other))? {
                Ok(joint) => (Some(joint), None),
                Err(miss) => (None, miss),
            }
        } else {
            (None, None)
        };
        // Curved edges of the joint a fillet leaves out whole (mitcad#7373).
        let mut omitted: Vec<Joint> = Vec::new();
        // The edges the weld's side starts from: those picked, or found.
        let picked: Vec<Joint> = if let Some(joint) = seam_joint {
            vec![joint]
        } else if found {
            let mut ok: Vec<Joint> = Vec::new();
            let mut first_miss = None;
            let mut flat: Vec<Joint> = Vec::new();
            for candidate in &candidates {
                match candidate {
                    Ok(j) => {
                        // The section where it is checked, then along a
                        // curved edge on the faces (mitcad#5720) wherever
                        // they leave a corner (mitcad#7373).
                        let fits =
                            stretches::laid_of(k, &values, j.clone(), (&part, &other), true)?;
                        match fits {
                            Ok(_) => ok.push(j.clone()),
                            Err(miss) => {
                                if miss.leaves_gap() && j.follows_faces(values.kind) {
                                    flat.push(j.clone());
                                }
                                first_miss.get_or_insert(miss);
                            }
                        }
                    }
                    Err(miss) if *miss != Miss::NotOnOther => {
                        first_miss.get_or_insert(*miss);
                    }
                    Err(_) => {}
                }
            }
            if ok.is_empty() {
                let why = match first_miss.or(seam_miss) {
                    Some(miss) if miss != Miss::Enclosed => format!(": {}", miss.words()),
                    _ => String::new(),
                };
                if one_part {
                    return Err(format!("no seam of the part fits this groove{why}"));
                }
                return Err(format!(
                    "no edge of the part lies on the other part where this weld fits{why}"
                ));
            }
            if self.kind == WeldType::Fillet {
                omitted = stretches::beside_welded(flat, &ok);
                ok
            } else {
                // The joint's longest edge.
                let longest = ok
                    .iter()
                    .max_by(|a, b| a.path.length().total_cmp(&b.path.length()))
                    .cloned()
                    .expect("one at least");
                vec![longest]
            }
        } else {
            let names = ctx.edges_on(self.body, &part.shape, &self.edges)?;
            // As the part itself and a drawing name them (mitcad#7373).
            let names = part.own_names(k, names);
            let other_box = k
                .bounding_box(&other.shape)
                .ok()
                .flatten()
                .map(|b| (b.min, b.max));
            let mut picked = Vec::with_capacity(names.len());
            for name in &names {
                let met = if one_part {
                    Err(Miss::NoSeam)
                } else {
                    joint_of(k, (&part, &other), name, other_box, None, values.bridged())?
                };
                let miss = match met {
                    Ok(joint) => {
                        picked.push(joint);
                        continue;
                    }
                    Err(miss) => miss,
                };
                if self.kind != WeldType::Groove {
                    return Err(refused(miss, self.body, name));
                }
                // Not on the other part: across a seam (mitcad#6562).
                match seam::seam_of(k, &values, (&part, &other), name, None, MAX_SIZE)? {
                    Ok(joint) => picked.push(joint),
                    Err(across) => {
                        let why = if across == Miss::NoSeam { miss } else { across };
                        return Err(refused(why, self.body, name));
                    }
                }
            }
            picked
        };
        // A found fillet welds every joint edge; otherwise the side picks.
        let sided = found && self.kind == WeldType::Fillet;
        let mut joints = Vec::with_capacity(picked.len());
        for joint in picked {
            let far = if sided || self.side == WeldSides::Arrow {
                None
            } else {
                let beside = match &joint.seam {
                    Some(_) => seam::beside(k, &values, (&part, &other), &joint)?,
                    None => Vec::new(),
                };
                let candidates = match &joint.seam {
                    Some(_) => &beside,
                    None => &usable,
                };
                Some(
                    opposite(&joint, candidates)
                        .cloned()
                        .ok_or_else(|| refused(Miss::NoOtherSide, self.body, &joint.edge))?,
                )
            };
            if sided || self.side != WeldSides::Other {
                joints.push(joint);
            }
            joints.extend(far);
        }
        let mut unique: Vec<Joint> = Vec::with_capacity(joints.len());
        for joint in joints {
            // (A seam picked on both its lips is one weld, mitcad#6562.)
            if !unique
                .iter()
                .any(|u| u.edge == joint.edge || seam::one_seam(u, &joint))
            {
                unique.push(joint);
            }
        }
        let joints = unique;
        // Each joint's section, checked.
        let mut laid = Vec::with_capacity(joints.len());
        let mut nowhere = None;
        for joint in joints {
            match stretches::laid_of(k, &values, joint.clone(), (&part, &other), false)? {
                Ok(l) => laid.push(l),
                // A curved edge without a corner anywhere along it: left out
                // where another edge is welded (mitcad#7373).
                Err(miss) if miss.leaves_gap() && joint.follows_faces(values.kind) => {
                    nowhere.get_or_insert_with(|| refused(miss, self.body, &joint.edge));
                    omitted.push(joint);
                }
                Err(miss) => return Err(refused(miss, self.body, &joint.edge)),
            }
        }
        if let (true, Some(why)) = (laid.is_empty(), nowhere) {
            return Err(why);
        }
        // What the weld leaves out, said with where it is (mitcad#7373).
        let mut gaps: Vec<WeldGap> = Vec::new();
        let mut places: Vec<crate::notice::NoticePlace> = Vec::new();
        for l in &laid {
            for &(from, to) in &l.gaps {
                gaps.push(WeldGap {
                    length: to - from,
                    at: l.joint.path.point((from + to) / 2.0),
                });
                places.push(gap_place(&l.joint.path.points(from, to)));
            }
        }
        for joint in &omitted {
            let length = joint.path.length();
            gaps.push(WeldGap {
                length,
                at: joint.path.point(length / 2.0),
            });
            places.push(
                crate::notice::NoticePlace::edge(joint.edge.to_string())
                    .in_body(&self.body.to_string()),
            );
        }
        if !gaps.is_empty() {
            ctx.warn_at(LEFT_OUT, places);
        }
        // A groove that only fills the gap between the parts leaves them as
        // they are, so they may be of other components (mitcad#7161).
        let prepared =
            self.kind == WeldType::Groove && solid && prepares(k, &laid, (&part, &other))?;
        if prepared && (part.linked() || other.linked()) {
            return Err(
                "a solid groove weld cuts its preparation into both parts, so both must be \
                 parts of the weld's own component"
                    .to_owned(),
            );
        }
        // The pieces along each joint.
        let spots = (values.kind == WeldType::Spot).then_some((values.spot_pitch, values.size));
        let mut runs = WeldRuns {
            edges: laid.iter().map(|l| l.joint.edge.to_string()).collect(),
            // (Two edges that meet where both lie flat close no loop: their
            // welds end before it.)
            closed: gaps.is_empty()
                && closes(
                    &laid
                        .iter()
                        .map(|l| l.joint.path.clone())
                        .collect::<Vec<_>>(),
                ),
            gaps,
            corner: laid
                .first()
                .filter(|_| values.kind == WeldType::Fillet)
                .map(|l| {
                    let (_, d1, d2, _, _) = l.joint.at(l.joint.read_at);
                    dot(d1, d2).clamp(-1.0, 1.0).acos()
                }),
            ..WeldRuns::default()
        };
        // (the joint, its stretch, from, to), each stretch by itself.
        let mut placed: Vec<(usize, usize, f64, f64)> = Vec::new();
        for (i, l) in laid.iter().enumerate() {
            for (j, stretch) in l.stretches.iter().enumerate() {
                let start = stretch.from;
                for (from, to) in pieces(stretch.to - start, values.intermittent, spots) {
                    placed.push((i, j, start + from, start + to));
                }
            }
        }
        if placed.len() > MAX_PIECES {
            return Err(format!(
                "the weld has {} welds or spots, more than {MAX_PIECES}; make its pitch larger",
                placed.len()
            ));
        }
        // A continuous fillet wrapped round the joint's convex corners.
        let mut wraps: Vec<Wrap> = Vec::new();
        if values.kind == WeldType::Fillet && values.intermittent.is_none() {
            for (a, la) in laid.iter().enumerate() {
                for lb in laid.iter().skip(a + 1) {
                    wraps.extend(corner_wrap(la, lb));
                }
            }
        }
        // The shapes, their curves, a cosmetic bead's outline (in the weld's
        // coordinates) and the totals.
        let mut shapes: Vec<K::Shape> = Vec::new();
        // What is cut out of the parts where that is not the bead: the
        // preparations, the bevels and the gaps (mitcad#8210).
        let mut cutters: Vec<K::Shape> = Vec::new();
        let mut slots: Vec<K::Shape> = Vec::new();
        // Beads that reach into the parts beside a groove's cap, and points
        // inside them.
        let mut raws: Vec<K::Shape> = Vec::new();
        let mut inside: Vec<V3> = Vec::new();
        // A fillet's lofts laid on curved faces, reaching into the parts, and
        // points inside its bead (mitcad#7449).
        let mut lofts: Vec<K::Shape> = Vec::new();
        let mut centres: Vec<V3> = Vec::new();
        let mut curves: Vec<Curve3> = Vec::new();
        let mut lines: Vec<Vec<V3>> = Vec::new();
        let mut outline: Vec<Vec<V3>> = Vec::new();
        let mut volume = 0.0;
        let stride = if apart {
            2 * CURVE_STRIDE
        } else {
            CURVE_STRIDE
        };
        for (n, (i, j, from, to)) in placed.iter().copied().enumerate() {
            let l = &laid[i];
            let stretch = &l.stretches[j];
            let path = &l.joint.path;
            let first = 1 + stride * n as u32;
            if values.kind == WeldType::Spot {
                let (p, d1, _, nf, t) = l.joint.at(from);
                let c = add(p, scale(d1, -values.size));
                runs.pieces.push(WeldPiece {
                    edge: i,
                    length: 0.0,
                    at: c,
                    on_part: None,
                });
                runs.spots += 1;
                let radius = values.size / 2.0;
                runs.section = std::f64::consts::PI * radius * radius;
                curves.push(Curve3::Conic {
                    center: c,
                    normal: nf,
                    x_axis: d1,
                    major: radius,
                    minor: radius,
                    start: 0.0,
                    end: std::f64::consts::TAU,
                    closed: true,
                });
                let round = Path::of(&CurveGeometry::Circle {
                    center: c,
                    normal: nf,
                    radius,
                    start: add(c, scale(d1, radius)),
                    end: add(c, scale(d1, radius)),
                })
                .map_or_else(Vec::new, |p| p.points(0.0, p.length()));
                if !solid {
                    outline.push(round.clone());
                }
                lines.push(round);
                if solid {
                    // Its normal along `nf`: the kernel starts an extrusion
                    // along the sketch's normal.
                    let (frame, _) = facing(
                        SketchFrame {
                            origin: c,
                            x_axis: d1,
                            y_axis: t,
                        },
                        &[],
                        nf,
                    );
                    let height = values.size / 2.0;
                    shapes.push(extrude(
                        ctx,
                        frame,
                        &[circle(first, values.size)],
                        nf,
                        -height / 2.0,
                        height,
                    )?);
                }
                continue;
            }
            let section = l
                .section
                .as_ref()
                .expect("a section of a weld along a joint");
            let length = to - from;
            let at = path.point((from + to) / 2.0);
            runs.pieces.push(WeldPiece {
                edge: i,
                length,
                at,
                on_part: (!l.gaps.is_empty()).then(|| part.into.apply_point(at)),
            });
            runs.length += length;
            curves.extend(path.curves(from, to));
            lines.push(path.points(from, to));
            if let Some(along) = &stretch.along {
                // Along a curved edge whose faces turn against each other
                // (mitcad#5720): the sections laid on the faces, the whole
                // stretch's or the piece's own.
                let whole = from <= stretch.from + SAME_POINT && to >= stretch.to - SAME_POINT;
                let own;
                let sections = if whole {
                    along
                } else {
                    let mut faces = LegFaces {
                        side: l.joint.side(),
                        other: None,
                    };
                    match laid_sections(
                        k,
                        values.legs(),
                        &l.joint,
                        (&part, &other),
                        &mut faces,
                        (from, to),
                    )? {
                        Ok(sections) => {
                            own = sections;
                            &own
                        }
                        Err(miss) => return Err(refused(miss, self.body, &l.joint.edge)),
                    }
                };
                let (way, filled) = laid_volume(&sections.laid);
                volume += way;
                runs.section = if length > 0.0 {
                    filled / length
                } else {
                    sections.laid[0].1.area()
                };
                if solid {
                    if apart && sections.tools.is_empty() {
                        return Err(refused(Miss::NoOutline, self.body, &l.joint.edge));
                    }
                    if apart {
                        let bevels: Vec<Section> =
                            sections.tools.iter().map(|t| t.bevel.clone()).collect();
                        cutters.push(laid_bead(k, ctx.uid, first, &bevels, false)?);
                        let gaps: Vec<Section> = sections
                            .tools
                            .iter()
                            .filter_map(|t| t.slot.clone())
                            .collect();
                        if !gaps.is_empty() {
                            let first = first + CURVE_STRIDE;
                            slots.push(laid_bead(k, ctx.uid, first, &gaps, false)?);
                        }
                    }
                    if runs.gaps.is_empty() || apart {
                        // Reaching into the parts, which are cut from the
                        // lofts below (mitcad#7449).
                        let Some(wedges) = &sections.wedges else {
                            return Err(refused(Miss::NoOutline, self.body, &l.joint.edge));
                        };
                        lofts.push(laid_bead(k, ctx.uid, first, wedges, false)?);
                        // (Not the ends', on the bead's end faces.)
                        let inner = sections.centres.len().saturating_sub(1);
                        centres.extend(sections.centres.iter().take(inner).skip(1));
                    } else {
                        // A weld with a gap: its legs bent with the faces
                        // (mitcad#7373).
                        let laid: Vec<Section> =
                            sections.laid.iter().map(|(_, s)| s.clone()).collect();
                        shapes.push(laid_bead(k, ctx.uid, first, &laid, true)?);
                    }
                } else {
                    // Its ends drawn but where the weld goes on along
                    // another edge laid on the faces (the joint's loop
                    // split in edges) or closes round; at a gap they are
                    // (mitcad#7373).
                    let closed = path.whole() && whole && l.gaps.is_empty();
                    let open = |s: f64| {
                        let on = values.intermittent.is_none()
                            && stretches::goes_on(&laid, (i, j), path.point(s));
                        !closed && !on
                    };
                    outline.extend(laid_outline(&sections.laid, [open(from), open(to)]));
                }
                continue;
            }
            let area = section.area();
            runs.section = area;
            volume += match path {
                Path::Line { .. } => area * length,
                Path::Arc {
                    center,
                    axis,
                    radius,
                    ..
                } => {
                    // Pappus: the centroid's way round the axis.
                    area * off_axis(section.centroid(), *center, *axis) * length / radius
                }
                // The centroid's way along the curve.
                Path::Curve(_) => area * way_along(path, section.centroid(), from, to),
            };
            if !solid {
                // Its ends drawn but where a corner's wrap goes on or the
                // weld closes round.
                let whole = path.whole() && from <= SAME_POINT && to >= path.length() - SAME_POINT;
                let open = |s: f64| {
                    let p = path.point(s);
                    !whole
                        && !wraps
                            .iter()
                            .any(|w| distance(w.axis.origin, p) < SAME_POINT)
                };
                outline.extend(piece_outline(
                    path,
                    section,
                    (from, to),
                    [open(from), open(to)],
                ));
            }
            if solid {
                let tangent = path.tangent(from);
                let here = section.moved(&path.motion(from)).facing(tangent);
                let mut made = |region| along_path(ctx, path, (from, to), n, here.frame, region);
                if let Some(cut) = here.cut.as_ref().filter(|_| prepared || penetrates) {
                    cutters.push(made(polygon(first, cut))?);
                }
                if let Some((outline, face)) = &here.raw {
                    raws.push(made(contour::profile(first, outline, *face))?);
                    // Half way down the groove, between its walls.
                    let middle = |i: usize| {
                        let corners = section.prepared();
                        (corners[0][i] + corners[1][i] + 2.0 * corners[2][i]) / 4.0
                    };
                    let centre = section.frame.point([middle(0), middle(1)]);
                    inside.push(path.motion((from + to) / 2.0).apply_point(centre));
                } else {
                    shapes.push(made(here.region(first))?);
                }
            }
        }
        let mut n = placed.len();
        for wrap in &wraps {
            volume += wrap.volume;
            if solid {
                let region = wrap.section.region(1 + stride * n as u32);
                n += 1;
                shapes.push(
                    k.revolve(&RevolveSpec {
                        feature: ctx.uid,
                        frame: wrap.section.frame,
                        regions: &[region],
                        axis: wrap.axis,
                        angle1: wrap.angle,
                        angle2: None,
                        target: None,
                    })
                    .map_err(kernel_error)?,
                );
            } else {
                outline.extend(wrap_outline(wrap));
            }
        }
        if !lofts.is_empty() {
            // With a penetration (mitcad#6571) the first part is cut by the
            // bead below, not the bead by it; but where its bevel and its gap
            // are cut by tools the bead is cut by what these leave of it, an
            // empty gap still in place (mitcad#8210).
            let mut parts = vec![placed_shape(k, &other)?];
            if apart {
                let filled = if legs.fill { slots.as_slice() } else { &[] };
                let tools: Vec<&K::Shape> = cutters.iter().chain(filled).collect();
                parts.extend(without(k, &part.shape, &tools)?);
            } else if !penetrates {
                parts.insert(0, placed_shape(k, &part)?);
            }
            shapes.extend(fitted(k, ctx.uid, &lofts, &centres, &parts)?);
        }
        if !raws.is_empty() {
            // The parts as the preparation leaves them (mitcad#8210).
            let tools: Vec<&K::Shape> = cutters.iter().collect();
            let mut parts = without(k, &placed_shape(k, &part)?, &tools)?;
            if !one_part {
                parts.extend(without(k, &placed_shape(k, &other)?, &tools)?);
            }
            shapes.extend(fitted(k, ctx.uid, &raws, &inside, &parts)?);
        }
        cutters.append(&mut slots);
        // The outline in the first part's coordinates, where a view places
        // that part.
        runs.bead = outline.iter().map(|line| part.local(line)).collect();
        let mut changes = Vec::new();
        if solid && !shapes.is_empty() {
            let bead = if shapes.len() == 1 {
                shapes.remove(0)
            } else {
                let refs: Vec<&K::Shape> = shapes.iter().collect();
                k.unite(&refs).map_err(kernel_error)?
            };
            if let Ok(measured) = k.mass_properties(&bead)
                && measured.volume.is_finite()
                && measured.volume > 0.0
                && values.kind.fills()
            {
                volume = measured.volume;
            }
            // What is taken out of the parts: the bead, or what the tools
            // cut (mitcad#8210).
            let taken = match cutters.as_slice() {
                [] => bead.clone(),
                [one] => one.clone(),
                more => {
                    let refs: Vec<&K::Shape> = more.iter().collect();
                    k.unite(&refs).map_err(kernel_error)?
                }
            };
            if prepared {
                // The preparation out of both parts (one part's two lips).
                let mut cut = vec![(part.uid, part.shape.clone())];
                if !one_part {
                    cut.push((other.uid, other.shape.clone()));
                }
                changes.extend(apply_tool(ctx, BooleanOp::Cut, &cut, &taken, "weld")?);
            }
            if penetrates {
                // What the bead reaches under the first part, out of it.
                changes.extend(apply_tool(
                    ctx,
                    BooleanOp::Cut,
                    &[(part.uid, part.shape.clone())],
                    &taken,
                    "weld",
                )?);
            }
            // The bead last: the name `WeldBody<n>` goes by it
            // (`display_names`, mitcad#6571).
            changes.push(BodyChange::Set(ctx.new_body(), bead));
        }
        runs.volume = if values.kind.fills() { volume } else { 0.0 };
        let uid = ctx.uid;
        let curve: Option<Vec<PathCurve>> = (!solid).then(|| {
            curves
                .into_iter()
                .enumerate()
                .map(|(i, curve)| PathCurve {
                    name: format!("{uid}:curve{}", i + 1),
                    curve,
                })
                .collect()
        });
        Ok(FeatureOutput {
            changes,
            extras: Extras {
                curve: curve.map(Arc::new),
                ..Extras::default()
            },
            inputs: Some(FeatureInputs {
                edges: lines,
                weld: Some(runs),
            }),
            ..FeatureOutput::default()
        })
    }
}

/// What a fillet weld says that leaves places of its joint out
/// (mitcad#7373).
const LEFT_OUT: &str = "the weld is not complete: it leaves out the places where the parts' faces \
                        lie too flat to each other for a fillet weld of this size";

/// The place of a gap along `points`: a box about them, a little wider than
/// the gap, as the view paints a box.
fn gap_place(points: &[V3]) -> crate::notice::NoticePlace {
    const AROUND: f64 = 0.5;
    let bound = |start: f64, pick: fn(f64, f64) -> f64, out: f64| -> V3 {
        std::array::from_fn(|i| points.iter().map(|p| p[i]).fold(start, pick) + out)
    };
    crate::notice::NoticePlace::Box {
        min: bound(f64::INFINITY, f64::min, -AROUND),
        max: bound(f64::NEG_INFINITY, f64::max, AROUND),
    }
}

/// Whether a solid groove weld cuts a preparation: always where the parts
/// meet; along seams, where the groove is wider than the gap anywhere
/// (mitcad#6562).
fn prepares<K: Kernel>(
    k: &K,
    laid: &[Laid],
    pair: seam::Pair<'_, K::Shape>,
) -> Result<bool, String> {
    for l in laid {
        let Some(section) = l.section.as_ref().filter(|_| l.joint.seam.is_some()) else {
            return Ok(true);
        };
        if seam::takes_metal(k, &l.joint, section, pair)? {
            return Ok(true);
        }
    }
    Ok(false)
}

/// The section's frame and outline turned, when need be, so that the
/// frame's normal runs along `along`: the kernel offsets an extrusion's
/// start along the sketch's normal. Its y axis and the outline's y are
/// then reversed: the same section in space.
fn facing(frame: SketchFrame, outline: &[[f64; 2]], along: V3) -> (SketchFrame, Vec<[f64; 2]>) {
    if dot(frame.normal(), along) >= 0.0 {
        return (frame, outline.to_vec());
    }
    (
        SketchFrame {
            y_axis: scale(frame.y_axis, -1.0),
            ..frame
        },
        outline.iter().map(|p| [p[0], -p[1]]).collect(),
    )
}

/// A cosmetic weld's outline from `from` to `to` mm along its path, as a
/// drawing draws its bead (mitcad#2745): each corner of its section (at
/// the path's start) carried along the piece, but the corner on the joint
/// edge itself, which the part's own edge draws, and those the bead covers,
/// and a convex face's middle; and the section closed at each end `ends`
/// marks.
fn piece_outline(
    path: &Path,
    section: &Section,
    (from, to): (f64, f64),
    ends: [bool; 2],
) -> Vec<Vec<V3>> {
    let motions: Vec<Transform> = path
        .stations(from, to)
        .into_iter()
        .map(|s| path.motion(s))
        .collect();
    let mut out: Vec<Vec<V3>> = section
        .drawn()
        .into_iter()
        .filter(|c| c[0].hypot(c[1]) > SAME_POINT)
        .map(|c| {
            let p = section.frame.point(c);
            motions.iter().map(|m| m.apply_point(p)).collect()
        })
        .collect();
    for (at, end) in [from, to].into_iter().zip(ends) {
        if end && section.outline.len() >= 3 {
            let motion = path.motion(at);
            out.push(
                section
                    .ring()
                    .into_iter()
                    .map(|p| motion.apply_point(p))
                    .collect(),
            );
        }
    }
    out
}

/// A fillet's bead through its sections laid on the faces (mitcad#5720) or
/// reaching into the parts ([`wedge`], mitcad#7449): a smooth solid loft
/// through them in order, each section the polygon of the curves `c<first>`
/// …, its legs `bent` with the faces when asked (mitcad#7373), its ends the
/// first and the last section.
fn laid_bead<K: Kernel>(
    k: &K,
    feature: FeatureUid,
    first: u32,
    sections: &[Section],
    bent: bool,
) -> Result<K::Shape, String> {
    let regions: Vec<ProfileRegion> = sections
        .iter()
        .map(|section| {
            if bent {
                let region = stretches::bent_profile(first, &section.outline);
                contour::bowed(region, &section.outline, section.face)
            } else {
                section.region(first)
            }
        })
        .collect();
    let spec = LoftSpec {
        feature,
        sections: sections
            .iter()
            .zip(&regions)
            .map(|(section, region)| LoftSection::Region {
                frame: section.frame,
                region,
            })
            .collect(),
        ruled: false,
        closed: false,
        solid: true,
        centerline: None,
        rails: Vec::new(),
        start: LoftEnd::default(),
        end: LoftEnd::default(),
        centerline_frame: None,
        centerline_parallel: false,
        merge_tangent_edges: false,
        start_face: None,
        end_face: None,
        reverse_pairing: false,
        keep_opening: false,
        matches: Vec::new(),
        perpendicular_at: Vec::new(),
    };
    k.loft(&spec).map_err(kernel_error)
}

/// A fillet's filler through its sections laid on the faces (mitcad#5720):
/// its volume, each two neighbouring sections' mean area along the way
/// between their centroids, and its sections' areas along the edge (the
/// same between the places along it), whose mean is its section.
fn laid_volume(sections: &[(f64, Section)]) -> (f64, f64) {
    sections.windows(2).fold((0.0, 0.0), |(way, along), pair| {
        let ((s0, a), (s1, b)) = (&pair[0], &pair[1]);
        let mean = (a.area() + b.area()) / 2.0;
        (
            way + mean * distance(a.centroid(), b.centroid()),
            along + mean * (s1 - s0),
        )
    })
}

/// A cosmetic fillet's outline through its sections laid on the faces, as
/// a drawing draws its bead (mitcad#5720): its two toes along the piece (the
/// corner on the joint edge the part's own edge draws, the legs' points
/// between lie on the faces), a convex face's highest place between them
/// (mitcad#8210), and the section closed at each end `ends` marks.
fn laid_outline(sections: &[(f64, Section)], ends: [bool; 2]) -> Vec<Vec<V3>> {
    let toes = [LEG_PIECES, LEG_PIECES + 1];
    let mut out: Vec<Vec<V3>> = toes
        .iter()
        .map(|&i| {
            sections
                .iter()
                .filter_map(|(_, s)| s.outline.get(i).map(|c| s.frame.point(*c)))
                .collect()
        })
        .collect();
    let (Some(start), Some(end)) = (sections.first(), sections.last()) else {
        return out;
    };
    let crown: Option<Vec<V3>> = sections
        .iter()
        .map(|(_, s)| s.crown().map(|c| s.frame.point(c)))
        .collect();
    out.extend(crown);
    for ((_, section), closed) in [start, end].into_iter().zip(ends) {
        if closed {
            out.push(section.ring());
        }
    }
    out
}

/// How far the point `p` (where it is at the path's start) goes as the
/// path's motion carries it from `from` to `to` mm along: the length of its
/// way through eight places between each two of the path's stations.
fn way_along(path: &Path, p: V3, from: f64, to: f64) -> f64 {
    const BETWEEN: usize = 8;
    let stations = path.stations(from, to);
    let mut way = 0.0;
    let mut last = path.motion(from).apply_point(p);
    for pair in stations.windows(2) {
        for i in 1..=BETWEEN {
            let s = pair[0] + (pair[1] - pair[0]) * i as f64 / BETWEEN as f64;
            let here = path.motion(s).apply_point(p);
            way += distance(last, here);
            last = here;
        }
    }
    way
}

/// A corner's wrap as a drawing draws it: each corner of its section but
/// the one on the joint's corner, revolved round the wrap's axis.
fn wrap_outline(wrap: &Wrap) -> Vec<Vec<V3>> {
    let steps = (wrap.angle / ARC_STEP).ceil().max(1.0) as usize;
    let turns: Vec<Transform> = (0..=steps)
        .filter_map(|i| {
            Transform::rotation(
                wrap.axis.origin,
                wrap.axis.direction,
                wrap.angle * i as f64 / steps as f64,
            )
        })
        .collect();
    wrap.section
        .drawn()
        .into_iter()
        .map(|c| wrap.section.frame.point(c))
        // A corner on the axis stays where it is.
        .filter(|p| off_axis(*p, wrap.axis.origin, wrap.axis.direction) > SAME_POINT)
        .map(|p| turns.iter().map(|t| t.apply_point(p)).collect())
        .collect()
}

/// The distance of `point` from the axis through `origin` along the unit
/// `axis`.
fn off_axis(point: V3, origin: V3, axis: V3) -> f64 {
    let v = sub(point, origin);
    norm(sub(v, scale(axis, dot(v, axis))))
}

/// A fillet's bead revolved round a convex corner of the joint.
struct Wrap {
    section: Section,
    axis: Axis,
    angle: f64,
    volume: f64,
}

/// The wrap round the corner where straight joints `a` and `b` meet, when
/// it is convex and both side faces stand alike on the other part.
fn corner_wrap(a: &Laid, b: &Laid) -> Option<Wrap> {
    let (Path::Line { .. }, Path::Line { .. }) = (&a.joint.path, &b.joint.path) else {
        return None;
    };
    let (sa, sb) = (a.section.as_ref()?, b.section.as_ref()?);
    let la = a.joint.path.length();
    let (a0, a1) = a.joint.path.ends();
    let (b0, b1) = b.joint.path.ends();
    let (ta, tb) = (a.joint.path.tangent(0.0), b.joint.path.tangent(0.0));
    let (minus_a, minus_b) = (scale(ta, -1.0), scale(tb, -1.0));
    // The shared corner, where along `a` it is, and from it the way back
    // along each joint.
    let (corner, sa_at, back_a, back_b) = if distance(a1, b0) < SAME_POINT {
        (a1, la, minus_a, tb)
    } else if distance(a0, b1) < SAME_POINT {
        (a0, 0.0, ta, minus_b)
    } else if distance(a1, b1) < SAME_POINT {
        (a1, la, minus_a, minus_b)
    } else if distance(a0, b0) < SAME_POINT {
        (a0, 0.0, ta, tb)
    } else {
        return None;
    };
    let (d1a, d1b) = (a.joint.d1(), b.joint.d1());
    // Convex: each bead turns away from the other joint.
    if dot(d1b, back_a) >= -1e-6 || dot(d1a, back_b) >= -1e-6 {
        return None;
    }
    let turn = cross(d1a, d1b);
    let axis = unit(turn)?;
    if dot(sa.frame.y_axis, axis).abs() < 0.999 || dot(sb.frame.y_axis, axis).abs() < 0.999 {
        return None;
    }
    let angle = dot(d1a, d1b).clamp(-1.0, 1.0).acos();
    if angle < 1e-6 {
        return None;
    }
    let mut section = sa.moved(&a.joint.path.motion(sa_at));
    // The bead outside the part goes round the corner: what it reaches
    // under the part (mitcad#6571) meets inside the corner by itself, and so
    // do its bevel and its gap (mitcad#8210).
    if a.joint.gap <= 0.0 {
        section.outline.truncate(3);
        section.cut = None;
        section.covered.clear();
    }
    if let Some(root) = section.outline.first_mut() {
        *root = [0.0, 0.0];
    }
    let r = off_axis(section.centroid(), corner, axis);
    Some(Wrap {
        volume: section.area() * r * angle,
        section,
        axis: Axis {
            origin: corner,
            direction: axis,
        },
        angle,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-9
    }

    /// A fillet of two equal legs without penetration.
    fn equal(leg: f64) -> Legs {
        Legs::plain(leg, leg, 0.0)
    }

    #[test]
    fn a_groove_is_its_v_opened_by_the_gap() {
        // 60°, 6 deep, no gap: a triangle 2 6 tan 30° wide.
        let v = groove_outline(6.0, [DEFAULT_ANGLE / 2.0; 2], [0.0; 2]);
        assert_eq!(v.len(), 3);
        let top = 6.0 * (30f64).to_radians().tan();
        assert!(near(polygon_area(&v).abs(), top * 6.0));
        // A 2 mm gap: a trapezoid.
        let v = groove_outline(6.0, [DEFAULT_ANGLE / 2.0; 2], [1.0; 2]);
        assert_eq!(v.len(), 4);
        assert!(near(
            polygon_area(&v).abs(),
            (2.0 * (top + 1.0) + 2.0) / 2.0 * 6.0
        ));
        // A square groove: the gap's rectangle.
        let v = groove_outline(6.0, [0.0; 2], [1.0; 2]);
        assert!(near(polygon_area(&v).abs(), 12.0));
    }

    #[test]
    fn a_fillets_two_legs_and_penetration() {
        // z1 = 6 up, z2 = 4 along, s = 1 under (mitcad#6571): a triangle 5
        // wide and 6 high.
        let legs = Legs::plain(6.0, 4.0, 1.0);
        let (_, outline) = fillet_outline(legs, [0.0, -1.0, 0.0], [0.0, 0.0, 1.0]).unwrap();
        assert_eq!(outline, vec![[-1.0, 0.0], [4.0, 0.0], [0.0, 6.0]]);
        assert!(near(polygon_area(&outline), 15.0));
    }

    #[test]
    fn a_grooves_root_gaps_open_each_part_by_itself() {
        // The reported sizes (mitcad#6702): 8 deep, 30 and 15 degrees,
        // g1 = 1 and g2 = 2: a root 3 wide, 1 of it in the first part.
        let bevels = [30f64.to_radians(), 15f64.to_radians()];
        let v = groove_outline(8.0, bevels, [1.0, 2.0]);
        let n1 = 1.0 + 8.0 / 3f64.sqrt();
        let n2 = 2.0 + 8.0 * (2.0 - 3f64.sqrt());
        assert_eq!(v.len(), 4);
        assert!(near(v[0][0], -n1) && near(v[1][0], n2), "{v:?}");
        assert_eq!(v[2..], [[2.0, 8.0], [-1.0, 8.0]]);
        assert!(near(polygon_area(&v).abs(), (n1 + n2 + 3.0) * 4.0));
        // On one side only: the other side's flank ends at the joint.
        let v = groove_outline(8.0, bevels, [0.0, 2.0]);
        assert_eq!(v[2], [2.0, 8.0]);
        assert!(v[3][0].abs() < 1e-12 && near(v[0][0], 1.0 - n1), "{v:?}");
    }

    #[test]
    fn a_section_faces_the_way_it_is_extruded() {
        // x along -y, y along -x: the normal is -z, against an extrusion up z.
        let frame = SketchFrame {
            origin: [0.0, -5.0, 0.0],
            x_axis: [0.0, -1.0, 0.0],
            y_axis: [-1.0, 0.0, 0.0],
        };
        let outline = vec![[0.0, 0.0], [5.0, 0.0], [0.0, 5.0]];
        let (turned, mirrored) = facing(frame, &outline, [0.0, 0.0, 1.0]);
        assert_eq!(turned.y_axis, [1.0, -0.0, -0.0]);
        assert!(dot(turned.normal(), [0.0, 0.0, 1.0]) > 0.0);
        // The same points in space.
        for (a, b) in outline.iter().zip(&mirrored) {
            assert!(distance(frame.point(*a), turned.point(*b)) < 1e-12);
        }
        // Already along it: as it was.
        let (same, kept) = facing(frame, &outline, [0.0, 0.0, -1.0]);
        assert_eq!((same, kept), (frame, outline));
    }

    #[test]
    fn intermittent_welds_and_spots_are_centred() {
        assert_eq!(pieces(100.0, None, None), vec![(0.0, 100.0)]);
        // 30 long at 50: 100 takes two, 80 apart in all, from 10.
        assert_eq!(
            pieces(100.0, Some((30.0, 50.0)), None),
            vec![(10.0, 40.0), (60.0, 90.0)]
        );
        // A joint shorter than a weld is welded whole.
        assert_eq!(pieces(20.0, Some((30.0, 50.0)), None), vec![(0.0, 20.0)]);
        // Spots 20 apart at least 5 from the ends of 100: 5 spots, 80
        // apart in all, centred.
        let s = pieces(100.0, None, Some((20.0, 5.0)));
        assert_eq!(s.len(), 5);
        assert!(near(s[0].0, 10.0) && near(s[4].0, 90.0));
        // Too short for two: one in the middle.
        assert_eq!(pieces(8.0, None, Some((20.0, 5.0))), vec![(4.0, 4.0)]);
    }

    #[test]
    fn a_square_posts_corner_is_wrapped_by_a_quarter_cone() {
        // A post's two bottom edges meeting at (15, -15, 0): along +x at
        // y = -15 (its bead towards -y) and along +y at x = 15 (towards +x).
        let joint = |start: V3, end: V3, ng: V3| Laid {
            stretches: Vec::new(),
            gaps: Vec::new(),
            section: {
                let d1 = ng;
                let (y, outline) = fillet_outline(equal(5.0), d1, [0.0, 0.0, 1.0]).unwrap();
                let frame = SketchFrame {
                    origin: start,
                    x_axis: d1,
                    y_axis: y,
                };
                Some(Section::new(frame, outline))
            },
            joint: Joint {
                edge: EdgeName::new(
                    "F1:side0".parse().unwrap(),
                    format!("F1:side{}", if ng[0] > 0.0 { 1 } else { 3 })
                        .parse()
                        .unwrap(),
                ),
                path: Path::Line { start, end },
                contact: "F1:bottom".parse().unwrap(),
                nf: [0.0, 0.0, -1.0],
                ng,
                read_at: 0.0,
                seam: None,
                gap: 0.0,
            },
        };
        let a = joint([-15.0, -15.0, 0.0], [15.0, -15.0, 0.0], [0.0, -1.0, 0.0]);
        let b = joint([15.0, -15.0, 0.0], [15.0, 15.0, 0.0], [1.0, 0.0, 0.0]);
        let wrap = corner_wrap(&a, &b).expect("a convex corner");
        assert!(near(wrap.angle, std::f64::consts::FRAC_PI_2));
        assert_eq!(wrap.axis.origin, [15.0, -15.0, 0.0]);
        assert!(distance(wrap.axis.direction, [0.0, 0.0, 1.0]) < 1e-12);
        // A quarter of a cone 5 across and 5 high.
        assert!((wrap.volume - std::f64::consts::PI * 125.0 / 12.0).abs() < 1e-9);
        // An inside corner (the beads turned towards each other) is not.
        let c = joint([15.0, -15.0, 0.0], [15.0, 15.0, 0.0], [-1.0, 0.0, 0.0]);
        assert!(corner_wrap(&a, &c).is_none());
        // With a penetration (mitcad#6571) only the bead outside the post
        // goes round its corner: the same quarter cone.
        let mut deep = joint([-15.0, -15.0, 0.0], [15.0, -15.0, 0.0], [0.0, -1.0, 0.0]);
        if let Some(section) = &mut deep.section {
            section.outline[0] = [-2.0, 0.0];
        }
        let outside = corner_wrap(&deep, &b).expect("a convex corner");
        assert!(near(outside.volume, wrap.volume));
        assert_eq!(outside.section.outline, wrap.section.outline);
        // Drawn: the toe on the other part turned a quarter round the
        // corner; the toe up the post lies on the axis and draws nothing.
        let drawn = wrap_outline(&wrap);
        assert_eq!(drawn.len(), 1, "{drawn:?}");
        let toe = &drawn[0];
        assert!(distance(toe[0], [15.0, -20.0, 0.0]) < 1e-9, "{toe:?}");
        assert!(
            distance(toe[toe.len() - 1], [20.0, -15.0, 0.0]) < 1e-9,
            "{toe:?}"
        );
    }

    /// A quarter of a circle of radius 20 round the z axis from (20, 0, 0),
    /// read as a curve at 33 points (about a millimetre apart).
    fn quarter() -> Path {
        let r = 20.0;
        let n = 32;
        let points: Vec<(f64, V3, V3)> = (0..=n)
            .map(|i| {
                let a = std::f64::consts::FRAC_PI_2 * i as f64 / n as f64;
                (
                    r * a,
                    [r * a.cos(), r * a.sin(), 0.0],
                    [-a.sin(), a.cos(), 0.0],
                )
            })
            .collect();
        let curve = Curve3::Conic {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: r,
            minor: r,
            start: 0.0,
            end: std::f64::consts::FRAC_PI_2,
            closed: false,
        };
        let path = CurvePath::new(curve, r * std::f64::consts::FRAC_PI_2, &points).unwrap();
        Path::Curve(Arc::new(path))
    }

    #[test]
    fn a_curved_path_runs_through_its_points_and_turns_with_them() {
        let path = quarter();
        let r = 20.0;
        assert!(near(path.length(), 10.0 * std::f64::consts::PI));
        assert!(!path.whole());
        // Between the points read too: on the circle within a micrometre.
        for k in 0..=100 {
            let s = path.length() * k as f64 / 100.0;
            let a = s / r;
            let p = path.point(s);
            assert!(
                distance(p, [r * a.cos(), r * a.sin(), 0.0]) < 1e-6,
                "{s}: {p:?}"
            );
            let t = path.tangent(s);
            assert!(distance(t, [-a.sin(), a.cos(), 0.0]) < 1e-5, "{s}: {t:?}");
        }
        // Half way it has carried the start round 45 degrees, its
        // directions with it, without twisting about the tangent.
        let half = path.motion(path.length() / 2.0);
        let c = std::f64::consts::FRAC_1_SQRT_2;
        assert!(distance(half.apply_point([r, 0.0, 0.0]), [r * c, r * c, 0.0]) < 1e-6);
        assert!(distance(half.apply_vector([1.0, 0.0, 0.0]), [c, c, 0.0]) < 1e-6);
        assert!(distance(half.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]) < 1e-9);
        // Its stations: the ends and the points read between.
        let stations = path.stations(0.0, path.length());
        assert_eq!(stations.len(), 33);
        assert_eq!(path.stations(1.0, 2.5).len(), 3);
        // Its whole piece is its own curve; a part of it lines.
        assert!(matches!(
            path.curves(0.0, path.length()).as_slice(),
            [Curve3::Conic { .. }]
        ));
        assert!(
            path.curves(1.0, 2.5)
                .iter()
                .all(|c| matches!(c, Curve3::Line { .. }))
        );
    }

    #[test]
    fn a_cosmetic_fillet_along_a_curve_has_its_centroids_way_and_its_outline() {
        let path = quarter();
        // A 5 mm fillet on the outside of the bend: its centroid 5 / 3 out
        // from the edge, so its way is (20 + 5 / 3) pi / 2 (Pappus).
        let section = Section::new(
            SketchFrame {
                origin: [20.0, 0.0, 0.0],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 0.0, 1.0],
            },
            vec![[0.0, 0.0], [5.0, 0.0], [0.0, 5.0]],
        );
        let way = way_along(&path, section.centroid(), 0.0, path.length());
        let expected = (20.0 + 5.0 / 3.0) * std::f64::consts::FRAC_PI_2;
        assert!((way - expected).abs() < 1e-5 * expected, "{way} {expected}");
        // Drawn: the two toes along it and the section at both ends.
        let drawn = piece_outline(&path, &section, (0.0, path.length()), [true, true]);
        assert_eq!(drawn.len(), 4, "{drawn:?}");
        let toe = &drawn[0];
        assert_eq!(toe.len(), 33);
        assert!(distance(toe[0], [25.0, 0.0, 0.0]) < 1e-9);
        assert!(distance(toe[32], [0.0, 25.0, 0.0]) < 1e-6, "{:?}", toe[32]);
        let up = &drawn[1];
        assert!(distance(up[32], [0.0, 20.0, 5.0]) < 1e-6, "{:?}", up[32]);
        // A ring of the section's three corners, closed.
        assert_eq!(drawn[3].len(), 4);
        assert!(distance(drawn[3][0], [0.0, 20.0, 0.0]) < 1e-6);
        // Without its ends: the toes alone.
        assert_eq!(
            piece_outline(&path, &section, (0.0, path.length()), [false, false]).len(),
            2
        );
    }

    #[test]
    fn fields_are_checked_against_the_kind() {
        let def = |more: serde_json::Value| -> WeldDef<f64> {
            let mut value = serde_json::json!({
                "kind": "fillet", "body": "F1.b0", "other": "F2.b0", "size": 5
            });
            for (key, v) in more.as_object().unwrap() {
                value[key] = v.clone();
            }
            serde_json::from_value(value).unwrap()
        };
        assert!(def(serde_json::json!({})).check_fields().is_ok());
        assert_eq!(
            def(serde_json::json!({"angle": 1.0}))
                .check_fields()
                .unwrap_err(),
            "only a groove weld has an angle"
        );
        for (more, words) in [
            (
                serde_json::json!({"kind": "groove", "leg2": 4}),
                "only a fillet weld has a second leg",
            ),
            (
                serde_json::json!({"kind": "stake", "penetration": 1}),
                "only a fillet weld has a penetration",
            ),
            (
                serde_json::json!({"bevel1": 0.5, "bevel2": 0.5}),
                "only a groove weld has bevel angles",
            ),
            (
                serde_json::json!({"kind": "groove", "bevel1": 0.5}),
                "a groove weld needs both its bevel angles",
            ),
            (
                serde_json::json!({"kind": "groove", "angle": 1.0, "bevel1": 0.5, "bevel2": 0.5}),
                "a groove weld has either its angle or its two bevel angles",
            ),
            (
                serde_json::json!({"root_gap1": 1}),
                "only a groove weld has a root gap",
            ),
            (
                serde_json::json!({"kind": "groove", "root_gap": 2, "root_gap2": 1}),
                "a groove weld has either one root gap or a root gap on each side",
            ),
        ] {
            assert_eq!(def(more).check_fields().unwrap_err(), words);
        }
        assert_eq!(
            def(serde_json::json!({"length": 30}))
                .check_fields()
                .unwrap_err(),
            "an intermittent weld needs both its length and its pitch"
        );
        assert_eq!(
            def(serde_json::json!({"kind": "spot", "side": "both"}))
                .check_fields()
                .unwrap_err(),
            "a spot or stake weld has no other side"
        );
        assert_eq!(
            def(serde_json::json!({"process": " 135"}))
                .check_fields()
                .unwrap_err(),
            "a weld's process is a text of 1 to 200 characters"
        );
    }

    /// A fillet's section laid on the faces at `origin` (mitcad#5720): the
    /// corner, the first leg's points along x, the second's along y back,
    /// each leg in [`LEG_PIECES`] steps and bent by `sag` at its toe (the
    /// face falling away from the straight leg as the square of the way).
    fn laid(origin: V3, leg: f64, sag: f64) -> Section {
        let mut outline = vec![[0.0, 0.0]];
        let f = |j: usize| j as f64 / LEG_PIECES as f64;
        outline.extend((1..=LEG_PIECES).map(|j| [leg * f(j), -sag * f(j) * f(j)]));
        outline.extend(
            (1..=LEG_PIECES)
                .rev()
                .map(|j| [-sag * f(j) * f(j), leg * f(j)]),
        );
        Section::new(
            SketchFrame {
                origin,
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
            },
            outline,
        )
    }

    #[test]
    fn a_fillet_follows_the_faces_where_its_section_drifts_from_them() {
        // The triangle carried along a straight edge (along z) against the
        // section laid on two flat faces: no drift; on faces bending away
        // 0.064 mm at the toes (a 3 mm leg on a pipe 70 round): that much.
        let (_, outline) = fillet_outline(equal(3.0), [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]).unwrap();
        let triangle = Section::new(
            SketchFrame {
                origin: [0.0; 3],
                x_axis: [1.0, 0.0, 0.0],
                y_axis: [0.0, 1.0, 0.0],
            },
            outline,
        );
        let along = Transform::translation([0.0, 0.0, 10.0]);
        let flat = laid([0.0, 0.0, 10.0], 3.0, 0.0);
        assert!(drift(&triangle, &along, &flat) < 1e-12);
        let bent = laid([0.0, 0.0, 10.0], 3.0, 0.064);
        assert!((drift(&triangle, &along, &bent) - 0.064).abs() < 1e-12);
        assert!(drift(&triangle, &along, &bent) > SECTION_DRIFT);
        // With a penetration of 1 (mitcad#6571): the steps under the part
        // after the toe on the side face, on flat faces no drift; a section
        // without them is another kind.
        let mut under = triangle.clone();
        under.outline[0] = [-1.0, 0.0];
        assert!(drift(&under, &along, &flat).is_infinite());
        let mut outline = flat.outline[..=LEG_PIECES + 1].to_vec();
        outline.extend(
            (1..=LEG_PIECES)
                .rev()
                .map(|j| [-(j as f64) / LEG_PIECES as f64, 0.0]),
        );
        let reaching = Section {
            outline,
            ..flat.clone()
        };
        assert!(drift(&under, &along, &reaching) < 1e-12);
        // A section of another kind is never taken for the triangle.
        let short = Section {
            outline: vec![[0.0, 0.0], [3.0, 0.0], [0.0, 3.0]],
            ..flat.clone()
        };
        assert!(drift(&triangle, &along, &short).is_infinite());
    }

    #[test]
    fn a_laid_fillets_bead_reaches_into_both_parts() {
        // (mitcad#7449) An upright side face (x = 0, the part at x < 0) on a
        // round pipe 70 across its radius and in the bore of one: the leg's
        // straight steps lie to one side of the round face, the bead's ones
        // 0.05 mm under it all along, and its slanted face on the same line.
        // The first and the last step run on past the leg by about that
        // depth. The bead allows for the bore's bow over the leg's own
        // steps; over these two it is up to 0.00015 mm more.
        let depth = 0.05;
        let corner = WedgeCorner {
            root: [0.0; 3],
            t: [0.0, 0.0, 1.0],
            other: [0.0, 1.0, 0.0],
            side: [1.0, 0.0, 0.0],
        };
        let up: Vec<OnFace> = (1..=LEG_PIECES)
            .map(|j| ([0.0, 0.75 * j as f64, 0.0], corner.side))
            .collect();
        let side_of = |a: V3, b: V3, p: V3| norm(cross(unit(sub(b, a)).unwrap(), sub(p, a)));
        let bow = |step: f64| step * step / (8.0 * 70.0);
        let least = depth - (bow(0.75 + 1.1 * depth) - bow(0.75));
        for bends_away in [true, false] {
            let r = 70.0;
            let way = if bends_away { 1.0 } else { -1.0 };
            let along: Vec<OnFace> = (1..=LEG_PIECES)
                .map(|j| {
                    let (s, c) = (0.75 * j as f64 / r).sin_cos();
                    ([r * s, way * r * (c - 1.0), 0.0], [way * s, c, 0.0])
                })
                .collect();
            let centre = [0.0, -way * r, 0.0];
            let under = |p: V3| way * (r - distance(p, centre));
            let (points, _) = wedge(&corner, &along, &up, &[], depth, 0.0).unwrap();
            assert_eq!(points.len(), 2 * LEG_PIECES + 1);
            for pair in points[..=LEG_PIECES + 1].windows(2).take(LEG_PIECES) {
                for f in [0.0, 0.25, 0.5, 0.75, 1.0] {
                    let p = add(pair[0], scale(sub(pair[1], pair[0]), f));
                    assert!(under(p) > least, "{bends_away} {p:?} {}", under(p));
                }
            }
            for p in &points[LEG_PIECES + 1..] {
                assert!(near(p[0], -depth), "{p:?}");
            }
            assert!(near(points[0][0], -depth), "{:?}", points[0]);
            let (toe, top) = (along[LEG_PIECES - 1].0, up[LEG_PIECES - 1].0);
            for p in &points[LEG_PIECES..=LEG_PIECES + 1] {
                assert!(side_of(toe, top, *p) < 1e-9, "{p:?}");
            }
        }
        // A penetration of 1 (mitcad#6571) on a flat part: into that part
        // only, the toe on the side face where it is.
        let flat: Vec<OnFace> = (1..=LEG_PIECES)
            .map(|j| ([0.75 * j as f64, 0.0, 0.0], corner.other))
            .collect();
        let back: Vec<OnFace> = (1..=LEG_PIECES)
            .map(|j| ([-0.25 * j as f64, 0.0, 0.0], [0.0, -1.0, 0.0]))
            .collect();
        let (points, _) = wedge(&corner, &flat, &up, &back, depth, 0.0).unwrap();
        assert_eq!(points.len(), 2 * LEG_PIECES + 2);
        for (i, p) in points.iter().enumerate() {
            let y = if i == LEG_PIECES + 1 { 3.0 } else { -depth };
            assert!(near(p[1], y), "{i} {p:?}");
        }
        let (top, far) = (up[LEG_PIECES - 1].0, back[LEG_PIECES - 1].0);
        assert!(side_of(top, far, points[LEG_PIECES + 2]) < 1e-9);
        // A slanted face that runs along the other part's face at its toe has
        // nowhere to go in.
        let level: Vec<OnFace> = up.iter().map(|_| ([0.0; 3], corner.side)).collect();
        assert!(wedge(&corner, &flat, &level, &[], depth, 0.0).is_none());
    }

    #[test]
    fn a_laid_fillets_volume_outline_and_section() {
        // Two flat sections 10 apart along z, the second's legs 2: the mean
        // area 6.5 along 10 between the corners, and as far between their
        // centroids (sqrt(10^2 + 2 (1/3)^2) away: 1 and 2/3 out).
        let a = laid([0.0, 0.0, 0.0], 3.0, 0.0);
        let b = laid([0.0, 0.0, 10.0], 2.0, 0.0);
        assert!(near(a.area(), 4.5) && near(b.area(), 2.0));
        let sections = [(0.0, a.clone()), (10.0, b.clone())];
        let (volume, along) = laid_volume(&sections);
        assert!(near(along, 32.5), "{along}");
        let way = distance(a.centroid(), b.centroid());
        assert!(near(way, (100.0 + 2.0 / 9.0_f64).sqrt()), "{way}");
        assert!(near(volume, 3.25 * way), "{volume}");
        // Drawn: the two toes from section to section, and each end closed
        // when it is marked.
        let drawn = laid_outline(&sections, [true, false]);
        assert_eq!(drawn.len(), 3, "{drawn:?}");
        assert_eq!(drawn[0], vec![[3.0, 0.0, 0.0], [2.0, 0.0, 10.0]]);
        assert_eq!(drawn[1], vec![[0.0, 3.0, 0.0], [0.0, 2.0, 10.0]]);
        assert_eq!(drawn[2].len(), 2 * LEG_PIECES + 2);
        assert_eq!(drawn[2][0], drawn[2][2 * LEG_PIECES + 1]);
        assert_eq!(laid_outline(&sections, [false, false]).len(), 2);
        // A convex face's highest place goes along between the toes, also
        // where no end is drawn; a hollow one has none.
        let faced = |rise: f64| {
            [(0.0, &a), (10.0, &b)].map(|(at, section)| {
                let face = Some(Face {
                    from: LEG_PIECES,
                    rise,
                });
                (
                    at,
                    Section {
                        face,
                        ..section.clone()
                    },
                )
            })
        };
        let drawn = laid_outline(&faced(1.0), [false, false]);
        assert_eq!(drawn.len(), 3, "{drawn:?}");
        let out = std::f64::consts::FRAC_1_SQRT_2;
        let crown = [[1.5 + out, 1.5 + out, 0.0], [1.0 + out, 1.0 + out, 10.0]];
        assert_eq!(drawn[2].len(), 2);
        for (p, q) in drawn[2].iter().zip(crown) {
            assert!(distance(*p, q) < 1e-9, "{drawn:?}");
        }
        assert_eq!(laid_outline(&faced(-0.5), [false, false]).len(), 2);
    }
}
