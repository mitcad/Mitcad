// SPDX-License-Identifier: MIT
//! Contour (profile): the tool runs along outlines, beside them or on
//! them, in passes down to the floor. The tool radius compensation is
//! done here: the toolpath is the tool center's (G40 in the program), so
//! every controller cuts the same and the checks see the real path.

use std::ops::Range;

use cavalier_contours::polyline::{PlineSource, Polyline};
use cavalier_contours::shape_algorithms::Shape;
use serde::{Deserialize, Serialize};

use super::entry::{Entry, EntrySpace, enter};
use super::path::{self, Path};
use super::pocket::{open_offset, shape_offset};
use super::slot_feed;
use super::{Depths, Direction, Heights, check_cutter};
use crate::CamError;
use crate::geom::{Contour, Segment};
use crate::ops::adaptive::engagement_of_depth;
use crate::ops::slot_feed::SlotFeed;
use crate::tool::{Cutting, Tool, ToolShape};
use crate::toolpath::{PathBuilder, Toolpath};

/// Which side of the outlines the tool cuts on.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Side {
    /// Outside the closed outlines: cutting a part out; beside an open
    /// one, away from the part.
    Outside,
    /// Inside a closed outline: a hole or an opening; beside an open one,
    /// the part's side.
    Inside,
    /// The tool center on the line (engraving, open outlines).
    On,
}

// An open outline cut outside or inside runs with the part on its left
// (as a closed outline run counter-clockwise has it inside): outside is
// its right, the side away from the part; inside its left.

/// A contour operation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContourOp {
    /// The outlines. Closed outlines cut outside one another must not
    /// overlap. An open one cut outside or inside has the part on its left.
    pub contours: Vec<Contour>,
    pub side: Side,
    #[serde(default)]
    pub direction: Direction,
    pub depths: Depths,
    pub heights: Heights,
    /// Material left on the walls for a finishing pass (mm).
    #[serde(default)]
    pub stock_to_leave: f64,
    pub cutting: Cutting,
    /// How the tool goes down at the start of each pass.
    #[serde(default)]
    pub entry: Entry,
    /// Holding tabs: bridges of material left standing on the outlines,
    /// so that a part cut out stays in the stock.
    #[serde(default)]
    pub tabs: Option<Tabs>,
    /// A ramp down the contour (mitcad#3017) in place of the passes at set
    /// depths and of the entry: the tool goes along each outline going
    /// down all the way, then once along it at the bottom.
    #[serde(default)]
    pub ramp: Option<ContourRamp>,
    /// Arcs into and out of the cut, on the waste side, so that the tool
    /// meets the wall tangentially and leaves no mark where it starts.
    /// Outlines cut outside or inside only (closed and open ones).
    #[serde(default)]
    pub lead: Option<Lead>,
    /// The lead out when it differs from the lead in (`lead`); none: the
    /// same as the lead in. Used only with a lead in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead_out: Option<Lead>,
    /// Entry Positions (LK5a): points in the work plane, each for the
    /// closed outline it is nearest (as drawn): that outline's cut starts
    /// at the place of each pass's loop nearest the point, the lead in
    /// coming in to it from the waste side; refused in words when the leads
    /// do not fit there, never moved. A point nearest an open outline, or
    /// with the tool on the line, is not used ([`unused_entry_positions`]).
    /// None: the cut starts where the tool is nearest, as before.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub entry_points: Vec<[f64; 2]>,
    /// How far an open outline cut outside or inside runs on past each
    /// end, straight along it (mm; the tangential extension), so that the
    /// tool starts and ends clear of the part.
    #[serde(default)]
    pub extension: f64,
    /// Each outline's own side, in the order of `contours` (Outside or
    /// Inside): one flipped from `side` is cut on the other side of its
    /// line. Empty: every outline on `side`; otherwise one for each
    /// outline. With `side` On every outline is cut on its line.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sides: Vec<Side>,
    /// Multiple Finishing Passes: more passes beside each closed
    /// outline, `stepover` apart, outermost first; none: one pass.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finishing: Option<FinishingPasses>,
    /// Finish Feedrate: the feed of the final pass at the wall
    /// (mm/min); none: the cutting feed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finish_feed: Option<f64>,
    /// Repeat Finishing Pass: round each closed outline's final
    /// pass a second time without moving out (a spring pass).
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub repeat_finishing: bool,
    /// Finishing Overlap: how far the final pass runs on past its
    /// start round a closed outline before it leaves the wall (mm), so the
    /// start leaves no mark; it stops short of the first holding tab.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub finishing_overlap: f64,
    /// Finishing Stepdowns and Finishing Stepdown: the last
    /// depths `stepdown` apart, the ones above them even at the step
    /// down; none: all even.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finishing_stepdowns: Option<FinishingStepdowns>,
    /// Finish Only at Final Depth: the final pass (at the wall)
    /// once at the bottom, the full height of the wall; the passes before
    /// it at every depth.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub finish_at_final_depth: bool,
    /// Order by Depth: every pass at one depth before the next
    /// depth; off, each pass down through all its depths before the next.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub order_by_depth: bool,
    /// Slot Feedrate and Feed Reduction (mitcad#8014): slower where the
    /// cutter is buried.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub slot_feed: Option<SlotFeed>,
}

/// The last depths of a contour cut finer (Finishing Stepdowns
/// and Finishing Stepdown).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FinishingStepdowns {
    /// Finishing Stepdowns: how many (0 or more).
    pub count: u32,
    /// Finishing Stepdown: how deep each (mm).
    pub stepdown: f64,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// Multiple Finishing Passes on a contour: `passes` passes in
/// all beside each closed outline, the final one at the wall (the tool's
/// radius plus the stock to leave), the others each `stepover` further out
/// into the waste, cut outermost first.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct FinishingPasses {
    /// Number of Finishing Passes (1 or more).
    pub passes: u32,
    /// The stepover between the finishing passes (mm).
    pub stepover: f64,
}

impl ContourOp {
    /// The side outline `i` is cut on: its own, else the operation's.
    pub fn side_of(&self, i: usize) -> Side {
        match (self.side, self.sides.get(i)) {
            (Side::On, _) | (_, None | Some(Side::On)) => self.side,
            (_, Some(side)) => *side,
        }
    }
}

/// The part's bodies cut level with the work plane (mitcad#3079): the
/// outlines of their section at work Z `z`, in the work plane, the
/// material inside them. The model gives them at the cut's depths, so
/// that the leads and the tangential extension of an open outline cut
/// beside it are checked against the part itself, not only against the
/// operation's outlines.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PartLevel {
    pub z: f64,
    pub outlines: Vec<Contour>,
}

/// How much nearer than the tool's radius (plus the stock to leave) to
/// the part's sections the tool may come and still be clear of the part
/// (mm): the sections and the outlines read from the same bodies agree
/// only within the geometric tolerance (mitcad#224), and the cut itself
/// runs that far from the part's outline.
pub const PART_TOLERANCE: f64 = 0.01;

/// A lead into the part: refused in words.
const LEAD_INTO_PART: &str =
    "A lead in or out runs into the part; make its radius or length smaller.";

/// A tangential extension into the part: refused in words.
const ENTRY_LEAD_INTO_PART: &str = "A lead at the entry position runs into the part; move the \
     entry position or make the lead smaller.";
const TWO_ENTRIES: &str = "Two entry positions are nearest one outline; keep one.";
const EXTENSION_INTO_PART: &str = "The tangential extension runs into the part; make it shorter.";

/// Placed tabs (mitcad#6197) that cannot stand where they were placed:
/// refused in words, with the place, never moved.
const TABS_OVERLAP: &str = "Two placed tabs overlap; move them apart or make the tabs narrower.";
const TAB_DOES_NOT_FIT: &str =
    "A placed tab does not fit on its outline there; move it or make the tabs narrower.";
const TAB_OFF_THE_CUT: &str =
    "The tool does not run along the outline where a tab is placed; move the tab.";
const TAB_AT_ENTRY: &str =
    "A placed tab lies over an entry position; move the tab or the entry position.";
const ENTRY_LEAD_INTO_TAB: &str = "A lead at the entry position runs through a placed tab; move \
     the tab or the entry position, or make the lead smaller.";
const LEAD_INTO_TAB: &str = "A lead in or out has no room beside the placed tabs; make its radius \
     or length smaller, or place fewer tabs.";

/// How far a placed tab may reach past the ends of a cut that starts right
/// beside it (mm): what starting an outline at a point rounds.
const TAB_SLACK: f64 = 1e-4;

/// Where the tabs go along each outline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "by", rename_all = "snake_case")]
pub enum TabLayout {
    /// This many tabs on each outline, evenly spaced.
    Count { count: u32 },
    /// A tab about every `spacing` mm along each outline, at least one.
    Spacing { spacing: f64 },
    /// One tab for each point in the work plane (mitcad#6197), on the
    /// outline it is nearest (as drawn), centered on every pass's loop at
    /// the place nearest the outline's; an outline without a point has no
    /// tabs. Tabs that overlap or do not fit are refused with the place.
    Positions { points: Vec<[f64; 2]> },
}

/// The shape of the tabs along the cut (mitcad#6197).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TabShape {
    /// Level at the tabs' height: the tool goes straight up before a tab
    /// and straight down after it.
    #[default]
    Flat,
    /// A triangle: the tool climbs steadily along the outline to the tabs'
    /// height over a tab's middle and goes down again the same way, over
    /// the span a flat tab takes, at the cutting feed.
    Triangular,
}

impl TabShape {
    pub fn is_flat(&self) -> bool {
        *self == TabShape::Flat
    }
}

/// Holding tabs of a contour.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tabs {
    pub layout: TabLayout,
    /// The width of the material left standing, along the outline (mm).
    pub width: f64,
    /// How high the tabs stand above the bottom of the cut (mm).
    pub height: f64,
    #[serde(default, skip_serializing_if = "TabShape::is_flat")]
    pub shape: TabShape,
}

impl Tabs {
    pub fn validate(&self, depths: &Depths) -> Result<(), CamError> {
        match &self.layout {
            TabLayout::Count { count: 0 } => {
                return Err(CamError::new("Give at least one tab."));
            }
            TabLayout::Positions { points } if points.is_empty() => {
                return Err(CamError::new("Place at least one tab."));
            }
            TabLayout::Positions { points } if !points.iter().flatten().all(|c| c.is_finite()) => {
                return Err(CamError::new("A tab position is not a point."));
            }
            TabLayout::Spacing { spacing } if !(spacing.is_finite() && *spacing > 0.0) => {
                return Err(CamError::new(
                    "The spacing of the tabs must be more than zero.",
                ));
            }
            _ => {}
        }
        if !(self.width.is_finite() && self.width > 0.0) {
            return Err(CamError::new("The tabs must be wider than zero."));
        }
        if !(self.height.is_finite() && self.height > 0.0) {
            return Err(CamError::new("The tabs must be higher than zero."));
        }
        if self.height >= depths.top - depths.bottom {
            return Err(CamError::new(
                "The tabs must be lower than the cut is deep.",
            ));
        }
        Ok(())
    }
}

/// The shape of a lead (LK5a).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LeadKind {
    /// A straight line of `length` square to the outline, then a quarter
    /// circle of `radius` into the cut (out of it: the same mirrored).
    #[default]
    Arc,
    /// One straight line of `length` square to the outline, from the
    /// waste side.
    Perpendicular,
    /// One straight line of `length` in line with the outline where the
    /// cut starts (ends), coming along its direction.
    Straight,
}

impl LeadKind {
    pub fn is_arc(&self) -> bool {
        *self == LeadKind::Arc
    }
}

/// A lead in or out, of its `kind`: by default a straight line of
/// `length` square to the outline, then a quarter circle of `radius` (the
/// tool center's) into the cut; the same mirrored out of it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Lead {
    pub radius: f64,
    #[serde(default)]
    pub length: f64,
    #[serde(default, skip_serializing_if = "LeadKind::is_arc")]
    pub kind: LeadKind,
}

impl Lead {
    pub fn validate(&self) -> Result<(), CamError> {
        if !(self.length.is_finite() && self.length >= 0.0) {
            return Err(CamError::new("The lead length must be zero or more."));
        }
        match self.kind {
            LeadKind::Arc if !(self.radius.is_finite() && self.radius > 0.0) => {
                Err(CamError::new("The lead radius must be more than zero."))
            }
            LeadKind::Perpendicular | LeadKind::Straight if self.length <= 0.0 => Err(
                CamError::new("A straight lead needs a linear distance of more than zero."),
            ),
            _ => Ok(()),
        }
    }
}

/// A ramp down the contour (mitcad#3017): from the top the tool runs along
/// each outline going down steadily, never steeper than `angle` and never
/// more than `max_stepdown` a lap, the same depth each lap, so that it
/// never plunges or stops in the cut; then once along the outline at the
/// bottom to leave the floor level. A closed outline is gone round and
/// round (arcs become helices); an open one is cut back and forth, an even
/// number of laps, so that the level lap at the bottom runs its own way.
/// Beside an open outline the laps run along the outline itself, its
/// tangential extension level at the cutting feed (mitcad#3045).
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct ContourRamp {
    /// The ramp's angle from level (degrees).
    pub angle: f64,
    /// The most it goes down in one lap (mm); the operation's step down
    /// when left out.
    #[serde(default)]
    pub max_stepdown: Option<f64>,
    /// The feed of the laps going down (mm/min); the cutting feed when
    /// left out.
    #[serde(default)]
    pub feed: Option<f64>,
}

/// The most laps a ramp down the contour makes: an outline so short that
/// it needs more cannot be ramped down at the angle.
pub const MAX_RAMP_LAPS: usize = 10_000;

impl ContourRamp {
    pub fn validate(&self) -> Result<(), CamError> {
        if !(self.angle.is_finite() && self.angle > 0.0 && self.angle < 90.0) {
            return Err(CamError::new(
                "The ramping angle must be more than 0 and less than 90 degrees.",
            ));
        }
        if self
            .max_stepdown
            .is_some_and(|d| !(d.is_finite() && d > 0.0))
        {
            return Err(CamError::new(
                "The maximum ramp stepdown must be more than zero.",
            ));
        }
        if self.feed.is_some_and(|f| !(f.is_finite() && f > 0.0)) {
            return Err(CamError::new("The ramp feedrate must be more than zero."));
        }
        Ok(())
    }

    /// How many laps of `length` go down `depth`: as few as the angle and
    /// the most a lap (`max_stepdown`, else `step_down`) let, the same
    /// depth each; an even number on an open outline (`closed` false), so
    /// that the tool is back at its start at the bottom.
    pub fn laps(
        &self,
        length: f64,
        depth: f64,
        step_down: f64,
        closed: bool,
    ) -> Result<usize, CamError> {
        let most =
            (length * self.angle.to_radians().tan()).min(self.max_stepdown.unwrap_or(step_down));
        let n = depth / most;
        if !(n.is_finite() && n <= MAX_RAMP_LAPS as f64) {
            return Err(CamError::new(
                "An outline is too short to ramp down at the ramping angle: make the angle steeper or cut without the ramp down the contour.",
            ));
        }
        let mut n = (n - 1e-9).ceil().max(1.0) as usize;
        if !closed && n % 2 == 1 {
            n += 1;
        }
        Ok(n)
    }
}

/// The tool center's loops of a contour operation at one depth, in
/// cutting order and direction.
pub fn contour_loops(op: &ContourOp, tool: &Tool) -> Result<Vec<Contour>, CamError> {
    if op.contours.is_empty() {
        return Err(CamError::new("The contour has no outlines."));
    }
    for c in &op.contours {
        c.validate().map_err(CamError::new)?;
    }
    if !(op.extension.is_finite() && op.extension >= 0.0) {
        return Err(CamError::new(
            "The tangential extension must be zero or more.",
        ));
    }
    if !(op.stock_to_leave.is_finite() && op.stock_to_leave > -tool.radius()) {
        return Err(CamError::new(
            "The stock to leave must not be more negative than the tool's radius.",
        ));
    }
    if !op.sides.is_empty() {
        if op.sides.len() != op.contours.len() {
            return Err(CamError::new(
                "The contour needs a side for each of its outlines.",
            ));
        }
        if op.sides.contains(&Side::On) {
            return Err(CamError::new(
                "An outline's own side is outside or inside its line.",
            ));
        }
    }
    let d = tool.radius() + op.stock_to_leave;
    // The open outlines beside the line, each on its own side: run on
    // past its ends, then offset to its right (outside, away from the
    // part) or its left, the way that keeps the part on the tool's right
    // (climb).
    let mut open_loops = Vec::new();
    if op.side != Side::On {
        for (i, c) in op.contours.iter().enumerate().filter(|(_, c)| !c.closed) {
            let outside = op.side_of(i) == Side::Outside;
            let extended = extended(c, op.extension);
            let offset = if outside { -d } else { d };
            let found: Vec<Contour> = open_offset(&extended.to_pline(), offset)
                .iter()
                .filter(|p| p.vertex_count() > 1 && p.path_length() > 1e-3)
                .map(|p| pline_contour(p, outside))
                .collect();
            if found.is_empty() {
                return Err(CamError::new(
                    "The tool does not fit beside an open outline.",
                ));
            }
            open_loops.extend(found);
        }
    }
    // The closed outlines on one side, each with its own side.
    let on_side = |side: Side| {
        op.contours
            .iter()
            .enumerate()
            .filter(move |&(i, c)| c.closed && op.side_of(i) == side)
            .map(|(_, c)| c)
    };
    let mut loops: Vec<Contour> = if op.side == Side::On {
        op.contours.clone()
    } else {
        let mut all = Vec::new();
        // Those cut outside grow together as one shape (outlines close
        // together share the material between them).
        if on_side(Side::Outside).next().is_some() {
            let shape =
                Shape::from_plines(on_side(Side::Outside).map(|c| c.oriented(true).to_pline()));
            // The material grows by `d`: the loops run round it the way
            // that leaves it on their right (climb).
            all.extend(shape_loops(&shape_offset(&shape, -d), true));
        }
        // Each cut inside shrinks on its own.
        for c in on_side(Side::Inside) {
            let shape = Shape::from_plines([c.oriented(true).to_pline()]);
            let found = shape_loops(&shape_offset(&shape, d), false);
            if found.is_empty() {
                return Err(CamError::new("The tool does not fit inside an outline."));
            }
            all.extend(found);
        }
        all
    };
    loops.extend(open_loops);
    if op.direction == Direction::Conventional {
        loops = loops.iter().map(Contour::reversed).collect();
    }
    Ok(loops)
}

/// The outlines of an offset shape, reversed when `reverse`. An outline
/// that shrank to a point is left out; one that shrank to a line is kept
/// (the tool running along it clears the middle).
pub(crate) fn shape_loops(shape: &Shape<f64>, reverse: bool) -> Vec<Contour> {
    shape
        .ccw_plines
        .iter()
        .chain(shape.cw_plines.iter())
        .filter(|p| p.polyline.vertex_count() > 1 && p.polyline.path_length() > 1e-3)
        .map(|p| pline_contour(&p.polyline, reverse))
        .collect()
}

/// An open outline run on by `by` past each end, straight along its ends'
/// directions.
pub(crate) fn extended(c: &Contour, by: f64) -> Contour {
    if by <= 0.0 || c.closed || c.vertices.len() < 2 {
        return c.clone();
    }
    let p = Path::of(c);
    let (Some(a), Some(b)) = (p.start(), p.end()) else {
        return c.clone();
    };
    let (ta, tb) = (p.tangent_at(0.0), p.tangent_at(p.length()));
    let mut vertices = c.vertices.clone();
    vertices.insert(
        0,
        crate::geom::Vertex::line(a[0] - by * ta[0], a[1] - by * ta[1]),
    );
    if let Some(last) = vertices.last_mut() {
        last.bulge = 0.0;
    }
    vertices.push(crate::geom::Vertex::line(
        b[0] + by * tb[0],
        b[1] + by * tb[1],
    ));
    Contour::open(vertices)
}

fn pline_contour(p: &Polyline<f64>, reverse: bool) -> Contour {
    let c = Contour::from_pline(p);
    if reverse && p.vertex_count() > 1 {
        c.reversed()
    } else {
        c
    }
}

/// The toolpath of a contour operation. On the line it takes a V-bit (an
/// engraving cutter or a chamfer mill) too, its tip on the outlines
/// (mitcad#2589); beside them only flat and bull nose end mills. The
/// leads and the extension of an open outline are checked against the
/// operation's outlines only: [`contour_with_part`] checks them against
/// the part's bodies too.
pub fn contour(op: &ContourOp, tool: &Tool) -> Result<Toolpath, CamError> {
    contour_with_part(op, tool, &[])
}

/// [`contour`], with the part's bodies cut at the cut's depths (`part`,
/// mitcad#3079): beside an open outline cut outside (away from the part)
/// the tangential extension's straight runs and the lead in and out must
/// keep the tool's radius (plus the stock to leave, less
/// [`PART_TOLERANCE`]) from the part's outlines at their depth and above
/// it, and stay out of its material; else the operation is refused in
/// words, with the place (`CamError::at`) where the tool would first cut
/// into the part. An outline cut inside runs on the part's side, through
/// the bodies' material by its choice: there only the operation's outlines
/// are checked, as before.
pub fn contour_with_part(
    op: &ContourOp,
    tool: &Tool,
    part: &[PartLevel],
) -> Result<Toolpath, CamError> {
    if matches!(tool.shape, ToolShape::VBit { .. }) && op.side != Side::On {
        return Err(CamError::new(
            "An engraving cutter or a chamfer mill cuts a contour only with the tool on the line.",
        ));
    }
    check_cutter(tool, &op.cutting, &op.depths, op.side == Side::On)?;
    op.heights.validate(op.depths.top)?;
    let levels = finer_levels(op.depths, op.finishing_stepdowns)?;
    let passes = finishing_passes(op, tool)?;
    if op.finish_at_final_depth && passes.len() < 2 {
        return Err(CamError::new(
            "Finish Only at Final Depth needs multiple finishing passes: the passes before the final one cut the depths above.",
        ));
    }
    op.entry.validate()?;
    if let Some(t) = &op.tabs {
        t.validate(&op.depths)?;
    }
    if let Some(l) = &op.lead {
        l.validate()?;
    }
    if let Some(l) = &op.lead_out {
        l.validate()?;
    }
    let entries = entry_outlines(op)?;
    if let Some(r) = &op.ramp {
        r.validate()?;
        if r.max_stepdown.is_some_and(|d| d > tool.flute_length + 1e-9) {
            return Err(CamError::new(
                "The maximum ramp stepdown is deeper than the tool's flutes are long.",
            ));
        }
        if op.tabs.is_some() {
            return Err(CamError::new(
                "Holding tabs need passes at set depths: cut without the ramp down the contour.",
            ));
        }
        if op.finishing_stepdowns.is_some_and(|f| f.count > 0)
            || op.finish_at_final_depth
            || op.order_by_depth
        {
            return Err(CamError::new(
                "Finishing stepdowns, Finish Only at Final Depth and Order by Depth need passes at set depths: cut without the ramp down the contour.",
            ));
        }
    }
    let d = tool.radius() + op.stock_to_leave;
    let feed = op.cutting.feed;
    let plunge = op.cutting.plunge_feed;
    // Beside an open outline the part's extent is not known, so no helix
    // can be placed clear of it: refused in words, not swapped silently (a
    // ramp down the contour takes no entry).
    let open_beside = op.side != Side::On && op.contours.iter().any(|c| !c.closed);
    if open_beside && op.ramp.is_none() && matches!(op.entry, Entry::Helix { .. }) {
        return Err(CamError::new(
            "A helix entry needs a closed outline: beside an open outline, go down by a ramp or a plunge.",
        ));
    }
    // The tangential extension's straight runs beside each open outline
    // cut outside run at every depth: clear of the part at all of them
    // (mitcad#3079).
    if open_beside && op.extension > 0.0 && !part.is_empty() {
        for (i, c) in op.contours.iter().enumerate() {
            if c.closed || op.side_of(i) != Side::Outside {
                continue;
            }
            for run in extension_runs(c, op.extension, d) {
                if let Some(at) = into_part(part, &run, d, op.depths.bottom) {
                    return Err(CamError::new(EXTENSION_INTO_PART).placed_at(at));
                }
            }
        }
    }
    // The depths a lead in and a lead out run at, the deepest: every
    // level's, but with a ramp down the contour the lead in at the top.
    let (lead_in_z, lead_out_z) = match op.ramp {
        Some(_) => (op.depths.top, op.depths.bottom),
        None => (op.depths.bottom, op.depths.bottom),
    };
    let fits = |c: [f64; 2], radius: f64| clear_of_outlines(op, d, c, radius);
    let space = EntrySpace {
        helix_fits: &fits,
        min_ramp: tool.radius(),
        max_helix_step: None,
    };
    let tab_top = op.tabs.as_ref().map(|t| op.depths.bottom + t.height);
    // Tabs placed by points (mitcad#6197): what they span along the cut.
    let placed_span = op
        .tabs
        .as_ref()
        .filter(|t| matches!(t.layout, TabLayout::Positions { .. }))
        .map(|t| t.width + tool.diameter);
    let mut b = PathBuilder::new();
    let mut at = [0.0, 0.0];
    let count = passes.len();
    // The cuts at the cutting feed that are no finish.
    let mut ordinary = Vec::new();
    for (pass, levels, top) in depth_order(op, &levels, count) {
        let loops = passes[pass].clone();
        // The final pass (at the wall) at the finish feed, its laps and its
        // overlap; the passes before it at the cutting feed.
        let last = pass + 1 == count;
        // One pass alone is an ordinary cut, unless it is given a feed.
        let finish = last && (count > 1 || op.finish_feed.is_some());
        let feed = if last {
            op.finish_feed.unwrap_or(feed)
        } else {
            feed
        };
        let places = tab_places(op, &loops, d, tool.diameter)?;
        let mut remaining: Vec<_> = entry_loops(op, loops, &entries, d)
            .into_iter()
            .zip(places)
            .map(|((c, entry), places)| (c, entry, places))
            .collect();
        while !remaining.is_empty() {
            crate::stop::check()?;
            // The nearest outline next, started where it is nearest (or at
            // its entry position).
            let (i, _) = remaining
                .iter()
                .enumerate()
                .map(|(i, (c, ..))| (i, distance_to(c, at)))
                .fold(
                    (0, f64::INFINITY),
                    |best, x| if x.1 < best.1 { x } else { best },
                );
            let (c, entry, places) = remaining.remove(i);
            let c = if let Some(p) = entry {
                c.started_near(p)
            } else if c.closed {
                // Not over a placed tab: right after it.
                started_off_tabs(c.started_near(at), &places, placed_span)
            } else if op.side == Side::On {
                nearer_end_first(c, at)
            } else {
                // Beside an open outline its direction is the cut's (climb or
                // conventional): from its start.
                c
            };
            let lead_out = op.lead_out.or(op.lead);
            let (c, lead) = match (op.lead, lead_out) {
                // At an entry position: there or refused, with the place.
                (Some(l), Some(lo)) if c.closed && op.side != Side::On && entry.is_some() => {
                    let step = (d * 0.05).clamp(0.005, 0.1);
                    let (whole, spans) = finishing_cut(op, &c, last, tool.diameter, &places)?;
                    let (lead_in, lead_out) =
                        leads(&whole, &l, &lo, op.direction == Direction::Conventional);
                    if let Some(q) = lead_in
                        .samples(step)
                        .into_iter()
                        .chain(lead_out.samples(step))
                        .find(|&q| !fits(q, 0.0))
                    {
                        return Err(
                            CamError::new(ENTRY_LEAD_INTO_PART).placed_at([q[0], q[1], lead_in_z])
                        );
                    }
                    if placed_span.is_some()
                        && let Some(q) = [&lead_in, &lead_out]
                            .into_iter()
                            .find_map(|p| into_tab(&whole, &spans, tool.radius(), p, step))
                    {
                        return Err(
                            CamError::new(ENTRY_LEAD_INTO_TAB).placed_at([q[0], q[1], lead_in_z])
                        );
                    }
                    (c, Some((lead_in, lead_out)))
                }
                (Some(l), Some(lo)) if c.closed && op.side != Side::On => {
                    // Where the tool is nearest, or else at the middle of the
                    // longest side where the leads fit (not into a corner).
                    let step = (d * 0.05).clamp(0.005, 0.1);
                    let clear = |p: &Path| p.samples(step).iter().all(|&q| fits(q, 0.0));
                    let whole = Path::of(&c);
                    let mut middles: Vec<(f64, [f64; 2])> = Vec::new();
                    let mut along = 0.0;
                    for &len in &whole.lens {
                        if let Some(m) = whole.point_at(along + len / 2.0) {
                            middles.push((len, m));
                        }
                        along += len;
                    }
                    middles.sort_by(|a, b| b.0.total_cmp(&a.0));
                    // Between placed tabs too, the widest gap first.
                    if let Some(span) = placed_span {
                        middles.extend(tab_gaps(&whole, &places, span));
                    }
                    let mut by_tabs = false;
                    let found = std::iter::once(c.clone())
                        .chain(middles.iter().map(|(_, m)| c.started_near(*m)))
                        .find_map(|cand| {
                            let (whole, spans) =
                                finishing_cut(op, &cand, last, tool.diameter, &places).ok()?;
                            let (lead_in, lead_out) =
                                leads(&whole, &l, &lo, op.direction == Direction::Conventional);
                            if !(clear(&lead_in) && clear(&lead_out)) {
                                return None;
                            }
                            if placed_span.is_some()
                                && [&lead_in, &lead_out].into_iter().any(|p| {
                                    into_tab(&whole, &spans, tool.radius(), p, step).is_some()
                                })
                            {
                                by_tabs = true;
                                return None;
                            }
                            Some((cand, lead_in, lead_out))
                        });
                    match found {
                        Some((cand, lead_in, lead_out)) => (cand, Some((lead_in, lead_out))),
                        None if by_tabs => {
                            return Err(CamError::new(LEAD_INTO_TAB));
                        }
                        None => {
                            return Err(CamError::new(LEAD_INTO_PART));
                        }
                    }
                }
                // An open outline cut beside the line: its start and end are
                // fixed (run on by the tangential extension); the leads arc in
                // and out on the side it cuts, and are refused when they come
                // nearer the outlines than the tool's radius or cross to the
                // part's side of the outline, or, cut outside, when they run
                // into the part's bodies (mitcad#3079); refused at the first
                // place where they do.
                (Some(l), Some(lo)) if !c.closed && op.side != Side::On => {
                    let (lead_in, lead_out) = leads(
                        &Path::of(&c),
                        &l,
                        &lo,
                        op.direction == Direction::Conventional,
                    );
                    let step = (d * 0.05).clamp(0.005, 0.1);
                    let outside = c.vertices.first().and_then(|v| open_side_near(op, v.pos()))
                        == Some(Side::Outside);
                    for (lead, z) in [(&lead_in, lead_in_z), (&lead_out, lead_out_z)] {
                        if let Some(q) = lead
                            .samples(step)
                            .into_iter()
                            .find(|&q| !beside_open_clear(op, d, q))
                        {
                            return Err(CamError::new(LEAD_INTO_PART).placed_at([q[0], q[1], z]));
                        }
                        if outside && let Some(at) = into_part(part, lead, d, z) {
                            return Err(CamError::new(LEAD_INTO_PART).placed_at(at));
                        }
                    }
                    (c, Some((lead_in, lead_out)))
                }
                _ => (c, None),
            };
            let (mut cut, mut spans) = finishing_cut(op, &c, last, tool.diameter, &places)?;
            // A closed outline's cut that ends away from its start (an
            // overlap): back up between depths. An open outline keeps its own
            // way between depths.
            let off_start = c.closed
                && match (cut.start(), cut.end()) {
                    (Some(s), Some(e)) => (s[0] - e[0]).hypot(s[1] - e[1]) > 1e-6,
                    _ => false,
                };
            // An open outline cut beside the line is always cut the same way
            // (climb or conventional): back to its start between depths too.
            let one_way = !c.closed && op.side != Side::On;
            let start = match &lead {
                Some((lead_in, _)) => lead_in.start().unwrap_or(c.vertices[0].pos()),
                None => c.vertices[0].pos(),
            };
            b.retract_to(start, op.heights.clearance);
            b.rapid([start[0], start[1], op.heights.approach()]);
            if let Some(r) = &op.ramp {
                let level = ramp_down(&mut b, op, r, &c, &cut, feed, lead.as_ref())?;
                if !finish {
                    ordinary.extend(level);
                }
                let end = b.at().expect("the tool is placed");
                b.rapid([end[0], end[1], op.heights.clearance]);
                at = [end[0], end[1]];
                continue;
            }
            let mut top = top;
            for (k, &z) in levels.iter().enumerate() {
                if k > 0 && (lead.is_some() || off_start || one_way) {
                    // Back to the start of the lead in (or of the cut) through
                    // the air at the retract height.
                    b.retract_to(start, op.heights.retract);
                    b.rapid([start[0], start[1], op.heights.approach()]);
                }
                let with_tabs = tab_top.is_some_and(|t| z < t - 1e-9) && !spans.is_empty();
                // A ramp stops short of the first tab.
                let ramp_along = if with_tabs {
                    cut.slice(0.0, spans[0].0)
                } else {
                    cut.clone()
                };
                let entry_path = match &lead {
                    Some((lead_in, _)) => lead_in.joined(&ramp_along),
                    None => ramp_along,
                };
                enter(
                    &mut b,
                    &op.entry,
                    &entry_path,
                    top,
                    z,
                    op.cutting.entry_feeds(),
                    &space,
                );
                let from = b.len();
                if let Some((lead_in, _)) = &lead {
                    lead_in.cut(&mut b, z, z, feed);
                }
                match (tab_top, &op.tabs) {
                    (Some(t), Some(tabs)) if with_tabs => match tabs.shape {
                        TabShape::Flat => {
                            cut_with_tabs(&mut b, &cut, &spans, z, t, feed, plunge);
                        }
                        TabShape::Triangular => {
                            cut_over_triangles(&mut b, &cut, &spans, z, op.depths.bottom, t, feed);
                        }
                    },
                    _ => cut.cut(&mut b, z, z, feed),
                }
                if let Some((_, lead_out)) = &lead {
                    lead_out.cut(&mut b, z, z, feed);
                }
                if !finish {
                    ordinary.push(from..b.len());
                }
                if !c.closed && op.side == Side::On {
                    // An open outline on the line is cut back and forth (its
                    // even tabs lie the same both ways, placed ones the
                    // other way round).
                    cut = cut.reversed();
                    if placed_span.is_some() {
                        let total = cut.length();
                        spans = spans
                            .iter()
                            .rev()
                            .map(|&(a, e)| (total - e, total - a))
                            .collect();
                    }
                }
                top = z;
            }
            let end = b.at().expect("the tool is placed");
            b.rapid([end[0], end[1], op.heights.clearance]);
            at = [end[0], end[1]];
        }
    }
    let radius = slot_feed::radius_at(tool, slot_feed::least_depth(op.depths.top, &levels));
    // A Contour has no stepover of its own: as wide a cut as a Pocket's
    // default takes the full feed.
    slot_feed::slowed(
        b.finish(),
        &ordinary,
        op.slot_feed.as_ref(),
        op.cutting.feed,
        radius,
        engagement_of_depth(0.4 * 2.0 * radius, radius),
    )
}

/// A ramp down the contour along `cut` (mitcad#3017), the tool above its
/// start (or the lead in's) at the retract height: down to the top at the
/// plunge feed (through the air: the material starts there), along the
/// lead in at the top, the laps going down at the ramp feed (the cutting
/// feed when the ramp has none, on every pass: the laps take the depth,
/// mitcad#3109; round and round a closed outline, back and forth along an
/// open one), once along the outline at the bottom and out along the lead
/// out, at the pass's `feed` (the cutting feed, or the Finish Feedrate on
/// the wall pass: its level lap at the bottom cuts the whole wall).
/// Z never rises while it cuts. The laps go down along the loop `c`; the
/// cut at the bottom is `bottom_cut` (the wall pass's repeat and overlap,
/// mitcad#3020). Beside an open outline (mitcad#3045) the tangential
/// extension is no part of the laps: the one before the outline runs
/// level at the top after the lead in, the laps go back and forth along
/// the outline itself, and the one after it ends the level lap at the
/// bottom, both at the pass's `feed` like the leads. The moves at that feed,
/// before the laps and after them.
fn ramp_down(
    b: &mut PathBuilder,
    op: &ContourOp,
    ramp: &ContourRamp,
    c: &Contour,
    bottom_cut: &Path,
    feed: f64,
    lead: Option<&(Path, Path)>,
) -> Result<[Range<usize>; 2], CamError> {
    let (top, bottom) = (op.depths.top, op.depths.bottom);
    let closed = c.closed;
    let whole = Path::of(c);
    let (before, after) = extension_ends(op, c, &whole);
    let cut = &if before > 0.0 || after > 0.0 {
        whole.slice(before, whole.length() - after)
    } else {
        whole.clone()
    };
    let laps = ramp.laps(cut.length(), top - bottom, op.depths.step_down, closed)?;
    let start = b.at().expect("the tool is placed");
    let first = b.len();
    b.line([start[0], start[1], top], op.cutting.plunge_feed);
    if let Some((lead_in, _)) = lead {
        lead_in.cut(b, top, top, feed);
    }
    if before > 0.0 {
        whole.slice(0.0, before).cut(b, top, top, feed);
    }
    let bottom_cut = &if before > 0.0 {
        bottom_cut.slice(before, bottom_cut.length())
    } else {
        bottom_cut.clone()
    };
    let before_laps = first..b.len();
    let back = cut.reversed();
    let ramp_feed = ramp.feed.unwrap_or(op.cutting.feed);
    let drop = (top - bottom) / laps as f64;
    for k in 0..laps {
        let from = top - drop * k as f64;
        let to = if k + 1 == laps {
            bottom
        } else {
            top - drop * (k + 1) as f64
        };
        let way = if !closed && k % 2 == 1 { &back } else { cut };
        way.cut(b, from, to, ramp_feed);
    }
    let after = b.len();
    bottom_cut.cut(b, bottom, bottom, feed);
    if let Some((_, lead_out)) = lead {
        lead_out.cut(b, bottom, bottom, feed);
    }
    Ok([before_laps, after..b.len()])
}

/// How far the loop `c` (its path `p`) of an open outline cut beside the
/// line runs on past the outline at its start and at its end: the
/// tangential extension at each end where the offset kept it
/// (mitcad#3045), else none. On the extension the tool center is farther
/// from the outline than where the extension meets the outline's own
/// offset (by about `hypot(d, e) - d` at its far end). A closed loop, one
/// on the line and one too short to hold both extensions have none.
fn extension_ends(op: &ContourOp, c: &Contour, p: &Path) -> (f64, f64) {
    let e = op.extension;
    let length = p.length();
    if c.closed || op.side == Side::On || e <= 0.0 || length <= 2.0 * e + 1e-6 {
        return (0.0, 0.0);
    }
    let open: Vec<Contour> = op.contours.iter().filter(|o| !o.closed).cloned().collect();
    let runs_on = |end: f64, inner: f64| -> bool {
        let (Some(a), Some(b)) = (p.point_at(end), p.point_at(inner)) else {
            return false;
        };
        let (far, near) = (path::distance_to(&open, a), path::distance_to(&open, b));
        far - near > 0.5 * (near.hypot(e) - near)
    };
    let before = if runs_on(0.0, e) { e } else { 0.0 };
    let after = if runs_on(length, length - e) { e } else { 0.0 };
    (before, after)
}

/// The depths of a cut, top to bottom: its last ones the finishing
/// stepdowns, those above them even at the step down (a Contour's and a
/// Pocket's Finishing Stepdowns).
pub(crate) fn finer_levels(
    d: Depths,
    stepdowns: Option<FinishingStepdowns>,
) -> Result<Vec<f64>, CamError> {
    let Some(f) = stepdowns.filter(|f| f.count > 0) else {
        return d.levels();
    };
    if f.count > 100 {
        return Err(CamError::new(
            "An operation has 0 to 100 finishing stepdowns.",
        ));
    }
    if !(f.stepdown.is_finite() && f.stepdown > 0.0) {
        return Err(CamError::new(
            "The finishing stepdown must be more than zero.",
        ));
    }
    // The whole cut checked as without them first.
    d.levels()?;
    let finishing = f.stepdown * f64::from(f.count);
    let total = d.top - d.bottom;
    if finishing > total + 1e-6 {
        return Err(CamError::new(
            "The finishing stepdowns go deeper than the cut: make them fewer or smaller.",
        ));
    }
    let mut out = if finishing < total - 1e-6 {
        Depths {
            bottom: d.bottom + finishing,
            ..d
        }
        .levels()?
    } else {
        Vec::new()
    };
    out.extend(
        (0..f.count)
            .rev()
            .map(|k| d.bottom + f.stepdown * f64::from(k)),
    );
    Ok(out)
}

/// What each pass cuts in turn: the pass, its depths and the height it
/// goes down from. The final pass only at the bottom with Finish Only at
/// Final Depth, from the top; by depth every pass at one depth before the
/// next, else each pass down through all its depths.
fn depth_order(op: &ContourOp, levels: &[f64], count: usize) -> Vec<(usize, Vec<f64>, f64)> {
    let bottom = *levels.last().expect("a cut has depths");
    let of_pass = |pass: usize| -> Vec<f64> {
        if op.finish_at_final_depth && pass + 1 == count {
            vec![bottom]
        } else {
            levels.to_vec()
        }
    };
    if !op.order_by_depth {
        return (0..count)
            .map(|pass| (pass, of_pass(pass), op.depths.top))
            .collect();
    }
    let mut out = Vec::new();
    for &z in levels {
        for pass in 0..count {
            let own = of_pass(pass);
            if let Some(k) = own.iter().position(|&l| l == z) {
                let top = if k == 0 { op.depths.top } else { own[k - 1] };
                out.push((pass, vec![z], top));
            }
        }
    }
    out
}

/// The tool center's loops of each pass, outermost first (Multiple
/// Finishing Passes), the final one at the wall; one pass without.
fn finishing_passes(op: &ContourOp, tool: &Tool) -> Result<Vec<Vec<Contour>>, CamError> {
    if !op.finish_feed.is_none_or(|f| f.is_finite() && f > 0.0) {
        return Err(CamError::new("The finish feedrate must be more than zero."));
    }
    if !(op.finishing_overlap.is_finite() && op.finishing_overlap >= 0.0) {
        return Err(CamError::new("The finishing overlap must be zero or more."));
    }
    let Some(f) = op.finishing else {
        return Ok(vec![contour_loops(op, tool)?]);
    };
    if !(1..=100).contains(&f.passes) {
        return Err(CamError::new("A contour has 1 to 100 finishing passes."));
    }
    if !(f.stepover.is_finite() && f.stepover > 0.0) {
        return Err(CamError::new(
            "The finishing passes' stepover must be more than zero.",
        ));
    }
    if f.passes == 1 {
        // One pass at the wall: the contour as it is without them.
        return Ok(vec![contour_loops(op, tool)?]);
    }
    if op.side == Side::On {
        return Err(CamError::new(
            "Finishing passes run beside the outline: choose Outside or Inside.",
        ));
    }
    if op.tabs.is_some() {
        return Err(CamError::new(
            "Holding tabs and multiple finishing passes do not go together yet: use one finishing pass with tabs.",
        ));
    }
    // The wall pass first: what it refuses (an outline the tool does not
    // fit inside, a side for each outline) is refused as without passes.
    let wall = contour_loops(op, tool)?;
    // The outlines cut outside (together: they share the material between
    // them) and each cut inside on its own (mitcad#3018's own sides).
    let outside: Vec<Contour> = (0..op.contours.len())
        .filter(|&i| op.side_of(i) == Side::Outside)
        .map(|i| op.contours[i].clone())
        .collect();
    let inside: Vec<Contour> = (0..op.contours.len())
        .filter(|&i| op.side_of(i) == Side::Inside)
        .map(|i| op.contours[i].clone())
        .collect();
    let mut out = Vec::new();
    for k in (1..f.passes).rev() {
        let away = op.stock_to_leave + f.stepover * f64::from(k);
        let part = |contours: Vec<Contour>, side: Side| ContourOp {
            contours,
            side,
            sides: Vec::new(),
            stock_to_leave: away,
            ..op.clone()
        };
        let mut loops = Vec::new();
        if !outside.is_empty() {
            loops.extend(
                contour_loops(&part(outside.clone(), Side::Outside), tool).unwrap_or_default(),
            );
        }
        // A pass an outline has no room for (inside a small hole) is left
        // out for that outline alone; the others still get it.
        for c in &inside {
            if let Ok(found) = contour_loops(&part(vec![c.clone()], Side::Inside), tool) {
                loops.extend(found);
            }
        }
        if !loops.is_empty() {
            out.push(loops);
        }
    }
    out.push(wall);
    Ok(out)
}

/// The cut round one loop: the final pass of a closed outline a second
/// lap (Repeat Finishing Pass) and on past its start by the overlap,
/// short of the first tab; with the holding tabs' spans along it (those of
/// placed tabs round this loop's `places`, [`tab_places`]).
fn finishing_cut(
    op: &ContourOp,
    c: &Contour,
    last: bool,
    diameter: f64,
    places: &[[f64; 2]],
) -> Result<(Path, Vec<(f64, f64)>), CamError> {
    let base = Path::of(c);
    let base_spans = match &op.tabs {
        Some(t) if matches!(t.layout, TabLayout::Positions { .. }) => {
            placed_spans(&base, t.width + diameter, places)
                .map_err(|q| CamError::new(TAB_AT_ENTRY).placed_at([q[0], q[1], op.depths.top]))?
        }
        Some(t) => tab_spans(&base, t, diameter)?,
        None => Vec::new(),
    };
    if !(last && c.closed) {
        return Ok((base, base_spans));
    }
    let length = base.length();
    let mut cut = base.clone();
    let mut spans = base_spans.clone();
    if op.repeat_finishing {
        cut = cut.joined(&base);
        spans.extend(base_spans.iter().map(|&(a, e)| (a + length, e + length)));
    }
    let mut overlap = op.finishing_overlap.min(length);
    if let Some(&(first, _)) = base_spans.first() {
        overlap = overlap.min(first);
    }
    if overlap > 1e-9 {
        cut = cut.joined(&base.slice(0.0, overlap));
    }
    Ok((cut, spans))
}

/// Whether the tool center at `p` with a circle of `radius` round it
/// keeps `d` from the outlines on the side the operation cuts.
fn clear_of_outlines(op: &ContourOp, d: f64, p: [f64; 2], radius: f64) -> bool {
    if op.side == Side::On {
        return false;
    }
    let closed = || op.contours.iter().enumerate().filter(|(_, c)| c.closed);
    // The innermost closed outline round `p` says where it is: inside one
    // cut outside on the part, inside one cut inside in its opening.
    let innermost = closed()
        .filter(|(_, c)| c.contains(p))
        .min_by(|a, b| a.1.area().abs().total_cmp(&b.1.area().abs()));
    let side_ok = match innermost {
        Some((i, _)) => op.side_of(i) == Side::Inside,
        // Outside them all: in the waste round a part cut out, unless an
        // outline cut inside lies in no outline cut outside (the part
        // then lies round that opening).
        None => {
            let outside: Vec<&Contour> = closed()
                .filter(|&(i, _)| op.side_of(i) == Side::Outside)
                .map(|(_, c)| c)
                .collect();
            !outside.is_empty()
                && closed()
                    .filter(|&(i, _)| op.side_of(i) == Side::Inside)
                    .all(|(_, c)| outside.iter().any(|o| o.contains(c.vertices[0].pos())))
        }
    };
    side_ok && path::distance_to(&op.contours, p) >= d + radius - 1e-6
}

/// Whether the tool center at `p`, on a lead of an open outline cut beside
/// it, keeps `d` from every outline and stays on the side each is cut on:
/// not inside a closed outline cut outside (the innermost round `p`
/// says), and beside the nearest open outline on its right when cut
/// outside (away from the part, which lies on its left) or on its left
/// when cut inside.
fn beside_open_clear(op: &ContourOp, d: f64, p: [f64; 2]) -> bool {
    if op.side == Side::On || path::distance_to(&op.contours, p) < d - 1e-6 {
        return false;
    }
    let innermost = op
        .contours
        .iter()
        .enumerate()
        .filter(|(_, c)| c.closed && c.contains(p))
        .min_by(|a, b| a.1.area().abs().total_cmp(&b.1.area().abs()));
    if innermost.is_some_and(|(i, _)| op.side_of(i) == Side::Outside) {
        return false;
    }
    let nearest = op
        .contours
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.closed)
        .filter_map(|(i, c)| path::side_of(c, p).map(|(dist, cross)| (dist, cross, i)))
        .fold(None, |best: Option<(f64, f64, usize)>, x| match best {
            Some(b) if b.0 <= x.0 => Some(b),
            _ => Some(x),
        });
    match nearest {
        None => true,
        Some((_, cross, i)) if op.side_of(i) == Side::Outside => cross <= 1e-6,
        Some((_, cross, _)) => cross >= -1e-6,
    }
}

/// The side the open outline nearest `p` is cut on (its own, else the
/// operation's); none without open outlines.
fn open_side_near(op: &ContourOp, p: [f64; 2]) -> Option<Side> {
    op.contours
        .iter()
        .enumerate()
        .filter(|(_, c)| !c.closed)
        .map(|(i, c)| (path::distance_to(std::slice::from_ref(c), p), i))
        .min_by(|a, b| a.0.total_cmp(&b.0))
        .map(|(_, i)| op.side_of(i))
}

/// The tool center's straight runs of the tangential extension beside the
/// open outline `c` cut outside (on its right, the part on its left), `d`
/// off it: on past its start by `by` along its direction there, up to the
/// start of the cut, and from the end of the cut on past its end.
fn extension_runs(c: &Contour, by: f64, d: f64) -> Vec<Path> {
    let p = Path::of(c);
    let (Some(a), Some(b)) = (p.start(), p.end()) else {
        return Vec::new();
    };
    let (ta, tb) = (p.tangent_at(0.0), p.tangent_at(p.length()));
    let right = |q: [f64; 2], t: [f64; 2], along: f64| {
        [
            q[0] + along * t[0] + d * t[1],
            q[1] + along * t[1] - d * t[0],
        ]
    };
    let mut before = Path::default();
    before.line(right(a, ta, -by), right(a, ta, 0.0));
    let mut after = Path::default();
    after.line(right(b, tb, 0.0), right(b, tb, by));
    vec![before, after]
}

/// Where the tool, its center along `run` at work Z `z`, would first cut
/// into the part (mitcad#3079): its center inside the part's material or
/// nearer than `d` (less [`PART_TOLERANCE`]) to an outline of the part's
/// section at a level at or above `z` (the tool reaches up from its end
/// through every level above), the point at that level's height. None
/// when it keeps clear of every level, or without levels.
fn into_part(part: &[PartLevel], run: &Path, d: f64, z: f64) -> Option<[f64; 3]> {
    let levels: Vec<&PartLevel> = part.iter().filter(|l| l.z >= z - 1e-9).collect();
    if levels.is_empty() {
        return None;
    }
    let step = (d * 0.05).clamp(0.005, 0.1);
    run.samples(step).into_iter().find_map(|q| {
        levels.iter().find_map(|level| {
            let inside = level
                .outlines
                .iter()
                .filter(|o| o.closed && o.contains(q))
                .count()
                % 2
                == 1;
            let near = path::distance_to(&level.outlines, q) < d - PART_TOLERANCE;
            (inside || near).then_some([q[0], q[1], level.z])
        })
    })
}

/// The lead in (ending at the start of `cut`, of `lead`'s kind) and the
/// lead out (starting at its end, of `out`'s kind), on the side away from
/// the part: the left of the travel for climb milling, the right for
/// conventional.
fn leads(cut: &Path, lead: &Lead, out: &Lead, conventional: bool) -> (Path, Path) {
    let waste = |t: [f64; 2]| {
        if conventional {
            [t[1], -t[0]]
        } else {
            [-t[1], t[0]]
        }
    };
    // An arc turns about a center on the waste side; it runs
    // counter-clockwise when the waste is on the left.
    let ccw = !conventional;
    let start = cut.start().unwrap_or([0.0, 0.0]);
    let t = cut.tangent_at(0.0);
    let w = waste(t);
    let mut lead_in = Path::default();
    match lead.kind {
        LeadKind::Arc => {
            let r = lead.radius;
            let c = [start[0] + r * w[0], start[1] + r * w[1]];
            let a = [c[0] - r * t[0], c[1] - r * t[1]];
            let p0 = [a[0] + lead.length * w[0], a[1] + lead.length * w[1]];
            lead_in.line(p0, a);
            lead_in.arc(a, start, c, ccw);
        }
        LeadKind::Perpendicular => {
            let p0 = [start[0] + lead.length * w[0], start[1] + lead.length * w[1]];
            lead_in.line(p0, start);
        }
        LeadKind::Straight => {
            let p0 = [start[0] - lead.length * t[0], start[1] - lead.length * t[1]];
            lead_in.line(p0, start);
        }
    }
    let end = cut.end().unwrap_or(start);
    let te = cut.tangent_at(cut.length());
    let we = waste(te);
    let mut lead_out = Path::default();
    match out.kind {
        LeadKind::Arc => {
            let r = out.radius;
            let ce = [end[0] + r * we[0], end[1] + r * we[1]];
            let bq = [ce[0] + r * te[0], ce[1] + r * te[1]];
            let p1 = [bq[0] + out.length * we[0], bq[1] + out.length * we[1]];
            lead_out.arc(end, bq, ce, ccw);
            lead_out.line(bq, p1);
        }
        LeadKind::Perpendicular => {
            lead_out.line(
                end,
                [end[0] + out.length * we[0], end[1] + out.length * we[1]],
            );
        }
        LeadKind::Straight => {
            lead_out.line(
                end,
                [end[0] + out.length * te[0], end[1] + out.length * te[1]],
            );
        }
    }
    (lead_in, lead_out)
}

/// The entry position of each outline of `op.contours` (LK5a): a point
/// belongs to the outline it is nearest; points that are not used (by an
/// open outline, or the tool on the line) are left out. Two on one
/// outline are refused, at the second.
fn entry_outlines(op: &ContourOp) -> Result<Vec<Option<[f64; 2]>>, CamError> {
    let mut out = vec![None; op.contours.len()];
    if op.side == Side::On {
        return Ok(out);
    }
    for &p in &op.entry_points {
        if !(p[0].is_finite() && p[1].is_finite()) {
            return Err(CamError::new("An entry position is not a point."));
        }
        let Some(i) = nearest_outline(op, p) else {
            continue;
        };
        if !op.contours[i].closed {
            continue;
        }
        if out[i].is_some() {
            return Err(CamError::new(TWO_ENTRIES).placed_at([p[0], p[1], op.depths.top]));
        }
        out[i] = Some(p);
    }
    Ok(out)
}

fn nearest_outline(op: &ContourOp, p: [f64; 2]) -> Option<usize> {
    op.contours
        .iter()
        .enumerate()
        .map(|(i, c)| (i, c.distance_to(p)))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

/// The entry positions (LK5a) that are not used, each with why, in words
/// for the operation's messages: one nearest an open outline (it starts
/// at its end), or any with the tool on the line.
pub fn unused_entry_positions(op: &ContourOp) -> Vec<([f64; 2], &'static str)> {
    op.entry_points
        .iter()
        .filter_map(|&p| {
            if op.side == Side::On {
                return Some((
                    p,
                    "Entry position not used: with the tool on the line the cut starts at an end \
                     or where the tool is nearest.",
                ));
            }
            let i = nearest_outline(op, p)?;
            (!op.contours[i].closed).then_some((
                p,
                "Entry position not used: an open outline starts at its end.",
            ))
        })
        .collect()
}

/// A pass's loops (tool center), each with the entry position of the
/// outline it runs beside (LK5a): an outline's point goes to the nearest
/// of the loops that run at `d` from that outline (a loop's own outline is
/// the one most of its vertices are `d` from).
fn entry_loops(
    op: &ContourOp,
    loops: Vec<Contour>,
    entries: &[Option<[f64; 2]>],
    d: f64,
) -> Vec<(Contour, Option<[f64; 2]>)> {
    let mut out: Vec<(Contour, Option<[f64; 2]>)> = loops.into_iter().map(|c| (c, None)).collect();
    if entries.iter().all(Option::is_none) {
        return out;
    }
    let own: Vec<Option<usize>> = out
        .iter()
        .map(|(c, _)| {
            if !c.closed {
                return None;
            }
            (0..op.contours.len()).max_by_key(|&i| {
                c.vertices
                    .iter()
                    .filter(|v| (op.contours[i].distance_to(v.pos()) - d).abs() < 1e-3)
                    .count()
            })
        })
        .collect();
    for (i, entry) in entries.iter().enumerate() {
        let Some(p) = *entry else {
            continue;
        };
        if let Some(k) = (0..out.len())
            .filter(|&k| own[k] == Some(i))
            .min_by(|&a, &b| out[a].0.distance_to(p).total_cmp(&out[b].0.distance_to(p)))
        {
            out[k].1 = Some(p);
        }
    }
    out
}

/// Where the tool runs over the tabs along `cut`: `(from, to)` lengths,
/// each the tab's width plus the tool's diameter, centered on the tabs.
pub(crate) fn tab_spans(
    cut: &Path,
    tabs: &Tabs,
    diameter: f64,
) -> Result<Vec<(f64, f64)>, CamError> {
    let total = cut.length();
    let span = tabs.width + diameter;
    let n = match &tabs.layout {
        TabLayout::Count { count } => *count as usize,
        TabLayout::Spacing { spacing } => ((total / spacing).round() as usize).max(1),
        TabLayout::Positions { points } => {
            return placed_spans(cut, span, points).map_err(|_| CamError::new(TAB_DOES_NOT_FIT));
        }
    };
    if n as f64 * span >= total - 1e-9 {
        return Err(CamError::new(
            "The tabs do not fit along an outline; use fewer or narrower tabs.",
        ));
    }
    Ok((0..n)
        .map(|k| {
            let mid = (k as f64 + 0.5) * total / n as f64;
            (mid - span / 2.0, mid + span / 2.0)
        })
        .collect())
}

/// Cuts along `cut` at `z`, up to `tab_top` over the tabs: straight up at
/// the feed before each, straight down at the plunge feed after it.
fn cut_with_tabs(
    b: &mut PathBuilder,
    cut: &Path,
    spans: &[(f64, f64)],
    z: f64,
    tab_top: f64,
    feed: f64,
    plunge: f64,
) {
    let mut from = 0.0;
    for &(a, e) in spans {
        cut.slice(from, a).cut(b, z, z, feed);
        let p = cut.point_at(a).expect("a point on the cut");
        b.line([p[0], p[1], tab_top], feed);
        cut.slice(a, e).cut(b, tab_top, tab_top, feed);
        let q = cut.point_at(e).expect("a point on the cut");
        b.line([q[0], q[1], z], plunge);
        from = e;
    }
    cut.slice(from, cut.length()).cut(b, z, z, feed);
}

/// Cuts along `cut` at `z` over triangular tabs (mitcad#6197): each rises
/// from `bottom` at its span's ends to `tab_top` at its middle, and the tool
/// climbs and goes down along the part of it above `z`, never straight up
/// or down.
fn cut_over_triangles(
    b: &mut PathBuilder,
    cut: &Path,
    spans: &[(f64, f64)],
    z: f64,
    bottom: f64,
    tab_top: f64,
    feed: f64,
) {
    let above = ((tab_top - z) / (tab_top - bottom)).clamp(0.0, 1.0);
    let mut from = 0.0;
    for &(a, e) in spans {
        let mid = (a + e) / 2.0;
        let reach = (e - a) / 2.0 * above;
        cut.slice(from, mid - reach).cut(b, z, z, feed);
        cut.slice(mid - reach, mid).cut(b, z, tab_top, feed);
        cut.slice(mid, mid + reach).cut(b, tab_top, z, feed);
        from = mid + reach;
    }
    cut.slice(from, cut.length()).cut(b, z, z, feed);
}

/// Where the placed tabs (mitcad#6197) go on each of a pass's loops: a
/// point belongs to the outline it is nearest, its tab to the loop beside
/// that outline (on the line: the outline itself), centered at the loop's
/// place nearest the outline's. Refused with the place, never moved: a tab
/// over another or past an open outline's end, and one where the tool does
/// not run along the outline. Nothing for the even layouts.
fn tab_places(
    op: &ContourOp,
    loops: &[Contour],
    d: f64,
    diameter: f64,
) -> Result<Vec<Vec<[f64; 2]>>, CamError> {
    let mut out = vec![Vec::new(); loops.len()];
    let Some(tabs) = &op.tabs else {
        return Ok(out);
    };
    let TabLayout::Positions { points } = &tabs.layout else {
        return Ok(out);
    };
    let span = tabs.width + diameter;
    let refused =
        |why: &str, q: [f64; 2]| Err(CamError::new(why).placed_at([q[0], q[1], op.depths.top]));
    let paths: Vec<Path> = loops.iter().map(Path::of).collect();
    let mut middles: Vec<Vec<f64>> = vec![Vec::new(); loops.len()];
    for &p in points {
        let Some(i) = nearest_outline(op, p) else {
            continue;
        };
        let on = Path::of(&op.contours[i]).nearest(p).map_or(p, |(_, q)| q);
        let Some(k) = loop_by_outline(op, loops, i, on, d) else {
            return refused(TAB_OFF_THE_CUT, on);
        };
        let Some((mid, at)) = paths[k].nearest(on) else {
            return refused(TAB_OFF_THE_CUT, on);
        };
        let total = paths[k].length();
        let closed = loops[k].closed;
        let past_end =
            !closed && (mid < span / 2.0 - TAB_SLACK || mid > total - span / 2.0 + TAB_SLACK);
        if span >= total - 1e-9 || past_end {
            return refused(TAB_DOES_NOT_FIT, at);
        }
        let over_another = middles[k].iter().any(|other| {
            let apart = (mid - other).abs();
            let apart = if closed {
                apart.min(total - apart)
            } else {
                apart
            };
            apart < span - 1e-6
        });
        if over_another {
            return refused(TABS_OVERLAP, at);
        }
        middles[k].push(mid);
        out[k].push(at);
    }
    Ok(out)
}

/// The loop, of a pass's, that runs beside outline `i` nearest its point
/// `on`: at `d` from the outline somewhere (outlines close together share a
/// loop, one with a narrow waist has several). On the line, the outline's
/// own.
fn loop_by_outline(
    op: &ContourOp,
    loops: &[Contour],
    i: usize,
    on: [f64; 2],
    d: f64,
) -> Option<usize> {
    if op.side == Side::On {
        return (i < loops.len()).then_some(i);
    }
    let outline = &op.contours[i];
    let beside = |c: &Contour| {
        let path = Path::of(c);
        let mut along = 0.0;
        path.lens.iter().any(|&len| {
            // Each piece's start and middle.
            let near = [along, along + len / 2.0]
                .into_iter()
                .filter_map(|t| path.point_at(t))
                .any(|q| (outline.distance_to(q) - d).abs() < 1e-3);
            along += len;
            near
        })
    };
    let mut order: Vec<(f64, usize)> = loops
        .iter()
        .enumerate()
        .map(|(k, c)| (c.distance_to(on), k))
        .collect();
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    order
        .into_iter()
        .map(|(_, k)| k)
        .find(|&k| beside(&loops[k]))
}

/// The spans of the tabs placed at `places` along `cut`, in its order; the
/// place of one that reaches past the cut's start or end when there is one.
fn placed_spans(cut: &Path, span: f64, places: &[[f64; 2]]) -> Result<Vec<(f64, f64)>, [f64; 2]> {
    let total = cut.length();
    let mut spans = Vec::with_capacity(places.len());
    for (mid, at) in places.iter().filter_map(|&p| cut.nearest(p)) {
        let (a, e) = (mid - span / 2.0, mid + span / 2.0);
        if a < -TAB_SLACK || e > total + TAB_SLACK {
            return Err(at);
        }
        spans.push((a.max(0.0), e.min(total)));
    }
    spans.sort_by(|x, y| x.0.total_cmp(&y.0));
    Ok(spans)
}

/// The closed loop `c`, started right after the placed tab its start lies
/// over (each `span` long along it); as it is when it lies over none.
fn started_off_tabs(c: Contour, places: &[[f64; 2]], span: Option<f64>) -> Contour {
    let Some(span) = span else {
        return c;
    };
    let path = Path::of(&c);
    let total = path.length();
    let over = places
        .iter()
        .filter_map(|&p| path.nearest(p))
        .map(|(mid, _)| mid)
        .find(|mid| *mid < span / 2.0 || *mid > total - span / 2.0);
    match over.and_then(|mid| path.point_at((mid + span / 2.0) % total)) {
        Some(q) => c.started_near(q),
        None => c,
    }
}

/// The gaps between the tabs placed along the closed loop `path`, the
/// longest first: each its length and the point at its middle.
fn tab_gaps(path: &Path, places: &[[f64; 2]], span: f64) -> Vec<(f64, [f64; 2])> {
    let total = path.length();
    let mut mids: Vec<f64> = places
        .iter()
        .filter_map(|&p| path.nearest(p))
        .map(|(mid, _)| mid)
        .collect();
    mids.sort_by(f64::total_cmp);
    let mut gaps: Vec<(f64, [f64; 2])> = Vec::new();
    for (k, &mid) in mids.iter().enumerate() {
        let next = mids.get(k + 1).copied().unwrap_or(mids[0] + total);
        if let Some(q) = path.point_at(((mid + next) / 2.0) % total) {
            gaps.push((next - mid - span, q));
        }
    }
    gaps.sort_by(|a, b| b.0.total_cmp(&a.0));
    gaps
}

/// Where the tool, its center along `lead`, would first cut into a placed
/// tab of `cut` (its `spans`): the bridge left across the cut, as wide as
/// the tool's diameter `2 r` and a tool's radius shorter at each end than
/// the span the tool runs over it.
fn into_tab(cut: &Path, spans: &[(f64, f64)], r: f64, lead: &Path, step: f64) -> Option<[f64; 2]> {
    // The bridge's two ends: straight across the cut.
    let ends: Vec<Segment> = spans
        .iter()
        .flat_map(|&(a, e)| [a + r, e - r])
        .filter_map(|t| {
            let p = cut.point_at(t)?;
            let w = cut.tangent_at(t);
            Some(Segment {
                start: [p[0] + r * w[1], p[1] - r * w[0]],
                end: [p[0] - r * w[1], p[1] + r * w[0]],
                arc: None,
            })
        })
        .collect();
    lead.samples(step).into_iter().find(|&q| {
        let beside = cut.nearest(q).is_some_and(|(t, p)| {
            path::dist2(p, q) < 2.0 * r - 1e-3 && spans.iter().any(|&(a, e)| t > a + r && t < e - r)
        });
        beside || ends.iter().any(|s| path::seg_distance(s, q) < r - 1e-3)
    })
}

fn distance_to(c: &Contour, at: [f64; 2]) -> f64 {
    if c.closed {
        let s = c.started_near(at).vertices[0].pos();
        (s[0] - at[0]).hypot(s[1] - at[1])
    } else {
        let a = c.vertices[0].pos();
        let b = c.vertices[c.vertices.len() - 1].pos();
        (a[0] - at[0])
            .hypot(a[1] - at[1])
            .min((b[0] - at[0]).hypot(b[1] - at[1]))
    }
}

fn nearer_end_first(c: Contour, at: [f64; 2]) -> Contour {
    let a = c.vertices[0].pos();
    let b = c.vertices[c.vertices.len() - 1].pos();
    if (b[0] - at[0]).hypot(b[1] - at[1]) < (a[0] - at[0]).hypot(a[1] - at[1]) {
        c.reversed()
    } else {
        c
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops::adaptive::EarlierCut;
    use crate::ops::entry::plunged;
    use crate::toolpath::{Move, move_length};

    fn op(contours: Vec<Contour>, side: Side) -> ContourOp {
        ContourOp {
            contours,
            side,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -6.0,
                step_down: 3.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            stock_to_leave: 0.0,
            cutting: Cutting {
                spindle_rpm: 18000.0,
                feed: 1000.0,
                plunge_feed: 300.0,
                ramp_feed: None,
            },
            entry: Entry::Plunge,
            tabs: None,
            ramp: None,
            lead: None,
            extension: 0.0,
            sides: Vec::new(),
            finishing: None,
            finish_feed: None,
            slot_feed: None,
            repeat_finishing: false,
            finishing_overlap: 0.0,
            finishing_stepdowns: None,
            finish_at_final_depth: false,
            order_by_depth: false,
            lead_out: None,
            entry_points: Vec::new(),
        }
    }

    /// GitHub #2077: round a 40 mm square, levels of 0.5 mm with a 6 mm
    /// tool were entered straight down at 5 degrees and ramped at 4.
    #[test]
    fn a_ramp_enters_shallow_levels_no_steeper_than_its_angle() {
        let tool = Tool::flat_end_mill(1, 6.0);
        for angle in [4.0, 5.0, 20.0] {
            let square = Contour::rectangle([0.0, 0.0], [40.0, 40.0]);
            let mut o = op(vec![square], Side::Outside);
            o.depths.bottom = -1.0;
            o.depths.step_down = 0.5;
            o.entry = Entry::Ramp { angle };
            let p = contour(&o, &tool).unwrap();
            let steepest = f64::to_radians(angle).tan();
            let mut at = [0.0, 0.0, 100.0];
            let mut deepest = 0.0;
            for m in &p.moves {
                let to = m.to();
                if to[2] < -1e-9 && to[2] < at[2] {
                    // Z falls evenly along the cut, an arc's own length
                    // (its chord is shorter).
                    let fall = at[2] - to[2];
                    let run = (move_length(at, m).powi(2) - fall * fall).max(0.0).sqrt();
                    assert!(
                        fall <= run * steepest + 1e-9,
                        "{angle} degrees: {at:?} to {to:?}"
                    );
                    deepest = to[2];
                }
                at = to;
            }
            assert_eq!(deepest, -1.0);
        }
    }

    /// A ramp that has no room is told once a place, at its first depth;
    /// a ramp that has it is not, nor the way down after a tab, nor one to
    /// where the middle of the tool meets no material.
    #[test]
    fn a_ramp_without_room_is_told_where_it_plunges() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let told = |p: &Toolpath| plunged(p, &tool, &[], |_| false);
        // The tool's center runs round a square of 0.5 mm in the hole.
        let hole = Contour::rectangle([0.0, 0.0], [6.5, 6.5]);
        let mut o = op(vec![hole], Side::Inside);
        for entry in [
            Entry::Ramp { angle: 5.0 },
            Entry::Helix {
                radius: 2.0,
                angle: 3.0,
            },
        ] {
            o.entry = entry;
            let p = contour(&o, &tool).unwrap();
            let at = told(&p);
            assert_eq!(at.len(), 1, "{at:?}");
            assert_eq!(at[0][2], -3.0);
            // Cut by the operation before, as deep or not so deep; and in
            // the air.
            for (deeper, places) in [(0.0, 0), (0.5, 1)] {
                let mut first = p.clone();
                for m in &mut first.moves {
                    if let Move::Line { to, .. } | Move::Arc { to, .. } = m {
                        to[2] += deeper;
                    }
                }
                let before = [EarlierCut {
                    tool: &tool,
                    path: &first,
                }];
                let at = plunged(&p, &tool, &before, |_| false);
                assert_eq!(at.len(), places, "{at:?}");
            }
            assert!(plunged(&p, &tool, &[], |_| true).is_empty());
        }
        // A finishing pass goes down in what the one before it cut.
        o.finishing = Some(FinishingPasses {
            passes: 2,
            stepover: 0.1,
        });
        assert_eq!(told(&contour(&o, &tool).unwrap()).len(), 1);
        o.finishing = None;
        o.contours = vec![Contour::rectangle([0.0, 0.0], [40.0, 40.0])];
        o.side = Side::Outside;
        o.entry = Entry::Ramp { angle: 5.0 };
        assert_eq!(told(&contour(&o, &tool).unwrap()), [[0.0; 3]; 0]);
        o.tabs = Some(Tabs {
            layout: TabLayout::Count { count: 4 },
            width: 4.0,
            height: 2.0,
            shape: TabShape::Flat,
        });
        assert_eq!(told(&contour(&o, &tool).unwrap()), [[0.0; 3]; 0]);
    }

    /// Points along every move below `z_above`, arcs and lines sampled
    /// finely.
    fn cut_points(p: &Toolpath, z_above: f64) -> Vec<[f64; 3]> {
        let mut out = Vec::new();
        let mut at = [0.0, 0.0, 100.0];
        for m in &p.moves {
            match m {
                Move::Rapid { .. } => {}
                // Points on the arc itself (a chord between them would
                // stray inside it).
                Move::Arc { .. } => out.extend(
                    crate::toolpath::move_points(at, m, 1e-7)
                        .into_iter()
                        .filter(|q| q[2] < z_above),
                ),
                Move::Line { to, .. } => {
                    let n = ((to[0] - at[0]).hypot(to[1] - at[1]) / 0.05)
                        .ceil()
                        .max(1.0) as usize;
                    for k in 0..=n {
                        let t = k as f64 / n as f64;
                        let s = [
                            at[0] + (to[0] - at[0]) * t,
                            at[1] + (to[1] - at[1]) * t,
                            at[2] + (to[2] - at[2]) * t,
                        ];
                        if s[2] < z_above {
                            out.push(s);
                        }
                    }
                }
            }
            at = m.to();
        }
        out
    }

    /// No point of the cut below the top comes closer to the outlines
    /// than the tool's radius (1e-6 mm allowed), on the waste side.
    fn assert_no_gouge(o: &ContourOp, tool: &Tool, p: &Toolpath) {
        let pts = cut_points(p, o.depths.top);
        assert!(!pts.is_empty());
        for q in pts {
            let d = path::distance_to(&o.contours, [q[0], q[1]]);
            assert!(
                d >= tool.radius() + o.stock_to_leave - 1e-6,
                "the tool comes {d} from the outline at {q:?}"
            );
            let inside = o.contours.iter().any(|c| c.contains([q[0], q[1]]));
            assert_eq!(inside, o.side == Side::Inside, "on the wrong side at {q:?}");
        }
    }

    #[test]
    fn tabs_stand_where_asked_and_the_passes_rise_over_them() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let mut o = op(
            vec![Contour::rectangle([0.0, 0.0], [40.0, 20.0])],
            Side::Outside,
        );
        o.depths = Depths {
            top: 0.0,
            bottom: -6.0,
            step_down: 2.0,
        };
        o.tabs = Some(Tabs {
            layout: TabLayout::Count { count: 4 },
            width: 4.0,
            height: 1.5,
            shape: TabShape::Flat,
        });
        let p = contour(&o, &tool).unwrap();
        assert_no_gouge(&o, &tool, &p);
        // The loop: 40x20 grown by 3 with round corners.
        let total = 120.0 + std::f64::consts::TAU * 3.0;
        let lp = Path::of(&contour_loops(&o, &tool).unwrap()[0]);
        assert!((lp.length() - total).abs() < 1e-9);
        // The passes at -2 and -4 are above the tabs' top (-4.5), only the
        // last rises: four times to -4.5.
        let tops: Vec<[f64; 3]> = p
            .moves
            .iter()
            .filter_map(|m| match m {
                Move::Line { to, feed } if *feed == 1000.0 && (to[2] + 4.5).abs() < 1e-12 => {
                    Some(*to)
                }
                _ => None,
            })
            .collect();
        assert!(tops.len() >= 4, "{tops:?}");
        // Over each tab the tool stays at the tab's top for the tab's width
        // plus the diameter, centered at a quarter of the loop apart.
        let mut at: [f64; 3] = [0.0; 3];
        let mut over = 0.0;
        let mut rises = 0;
        for m in &p.moves {
            let to = m.to();
            if (at[2] + 4.5).abs() < 1e-12 && (to[2] + 4.5).abs() < 1e-12 {
                over += crate::toolpath::move_length(at, m);
            }
            if (at[2] + 6.0).abs() < 1e-12 && (to[2] + 4.5).abs() < 1e-12 {
                rises += 1;
            }
            at = to;
        }
        assert_eq!(rises, 4);
        assert!((over - 4.0 * 10.0).abs() < 1e-5, "{over}");
        // Nothing of the last pass runs at the bottom inside a tab's span.
        let spans = tab_spans(&lp, o.tabs.as_ref().unwrap(), 6.0).unwrap();
        for (a, e) in &spans {
            assert!((e - a - 10.0).abs() < 1e-12);
        }
        assert!((spans[1].0 + 5.0 - 1.5 * total / 4.0).abs() < 1e-9);
    }

    #[test]
    fn lead_arcs_are_tangent_to_the_cut_and_on_the_waste_side() {
        let tool = Tool::flat_end_mill(1, 6.0);
        for side in [Side::Outside, Side::Inside] {
            for direction in [Direction::Climb, Direction::Conventional] {
                let mut o = op(vec![Contour::rectangle([0.0, 0.0], [40.0, 30.0])], side);
                o.direction = direction;
                o.lead = Some(Lead {
                    radius: 2.0,
                    length: 1.0,
                    kind: LeadKind::Arc,
                });
                let loops = contour_loops(&o, &tool).unwrap();
                let cut = Path::of(&loops[0].started_near([20.0, -10.0]));
                let (lead_in, lead_out) = leads(
                    &cut,
                    o.lead.as_ref().unwrap(),
                    o.lead.as_ref().unwrap(),
                    direction == Direction::Conventional,
                );
                // The arcs end and start on the cut, going its way there.
                assert_eq!(lead_in.end(), cut.start());
                assert_eq!(lead_out.start(), cut.end());
                let t_in = lead_in.tangent_at(lead_in.length());
                let t_cut = cut.tangent_at(0.0);
                assert!((t_in[0] - t_cut[0]).abs() < 1e-9 && (t_in[1] - t_cut[1]).abs() < 1e-9);
                let t_out = lead_out.tangent_at(0.0);
                let t_end = cut.tangent_at(cut.length());
                assert!((t_out[0] - t_end[0]).abs() < 1e-9 && (t_out[1] - t_end[1]).abs() < 1e-9);
                // A quarter circle of the radius and the straight length.
                assert!((lead_in.length() - (std::f64::consts::PI + 1.0)).abs() < 1e-9);
                let p = contour(&o, &tool).unwrap();
                assert_no_gouge(&o, &tool, &p);
            }
        }
    }

    #[test]
    fn a_lead_into_the_part_is_refused() {
        let tool = Tool::flat_end_mill(1, 6.0);
        // The tool center runs round a circle of radius 5: a lead arc of
        // radius 6 cannot stay inside it.
        let mut o = op(vec![Contour::circle([0.0, 0.0], 8.0)], Side::Inside);
        o.lead = Some(Lead {
            radius: 6.0,
            length: 0.0,
            kind: LeadKind::Arc,
        });
        assert!(contour(&o, &tool).unwrap_err().message.contains("lead"));
    }

    #[test]
    fn a_helix_entry_outside_and_a_ramp_on_an_open_line_keep_off_the_part() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let mut o = op(
            vec![Contour::rectangle([0.0, 0.0], [40.0, 20.0])],
            Side::Outside,
        );
        o.entry = Entry::Helix {
            radius: 2.0,
            angle: 5.0,
        };
        let p = contour(&o, &tool).unwrap();
        assert_no_gouge(&o, &tool, &p);
        let helix_turns = p
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Arc { to, center, .. } if ((center[0] - to[0]).hypot(center[1] - to[1]) - 2.0).abs() < 1e-9))
            .count();
        assert!(helix_turns >= 4, "{helix_turns}");
        // No straight plunge below the top.
        assert!(!p.moves.windows(2).any(|w| {
            let (a, b) = (w[0].to(), w[1].to());
            matches!(w[1], Move::Line { .. })
                && a[0] == b[0]
                && a[1] == b[1]
                && b[2] < -1e-9
                && b[2] < a[2]
        }));
        let mut on = op(
            vec![Contour::open(vec![
                crate::geom::Vertex::line(0.0, 0.0),
                crate::geom::Vertex::line(30.0, 0.0),
            ])],
            Side::On,
        );
        on.entry = Entry::Helix {
            radius: 2.0,
            angle: 5.0,
        };
        let q = contour(&on, &tool).unwrap();
        // On the line a helix would cut beside it: the ramp runs along it.
        assert!(q.moves.iter().all(|m| m.to()[1] == 0.0));
        assert!(
            q.moves
                .iter()
                .any(|m| matches!(m, Move::Line { to, feed } if *feed == 300.0 && to[0] > 1.0))
        );
    }

    #[test]
    fn outside_of_a_square_is_offset_by_the_radius_with_round_corners_clockwise() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let loops = contour_loops(
            &op(
                vec![Contour::rectangle([0.0, 0.0], [40.0, 20.0])],
                Side::Outside,
            ),
            &tool,
        )
        .unwrap();
        assert_eq!(loops.len(), 1);
        let l = &loops[0];
        assert!(!l.is_ccw(), "climb outside runs clockwise");
        // The square grown by 3 with quarter circles: 40x20 + perimeter*3 + pi*9.
        let expected = 800.0 + 120.0 * 3.0 + std::f64::consts::PI * 9.0;
        assert!((l.area().abs() - expected).abs() < 1e-6, "{}", l.area());
        assert_eq!(l.segments().iter().filter(|s| s.arc.is_some()).count(), 4);
    }

    #[test]
    fn inside_of_a_circle_shrinks_by_the_radius_counter_clockwise() {
        let tool = Tool::flat_end_mill(1, 6.0);
        let mut o = op(vec![Contour::circle([0.0, 0.0], 10.0)], Side::Inside);
        let loops = contour_loops(&o, &tool).unwrap();
        assert_eq!(loops.len(), 1);
        assert!(loops[0].is_ccw(), "climb inside runs counter-clockwise");
        assert!((loops[0].area() - std::f64::consts::PI * 49.0).abs() < 1e-6);
        o.direction = Direction::Conventional;
        assert!(!contour_loops(&o, &tool).unwrap()[0].is_ccw());
        o.stock_to_leave = 0.5;
        assert!(
            (contour_loops(&o, &tool).unwrap()[0].area().abs() - std::f64::consts::PI * 6.5 * 6.5)
                .abs()
                < 1e-6
        );
    }

    #[test]
    fn outlines_close_together_do_not_gouge_each_other() {
        // Two squares 2 mm apart, a 6 mm tool outside both: the offsets
        // meet and become one loop round both.
        let tool = Tool::flat_end_mill(1, 6.0);
        let a = Contour::rectangle([0.0, 0.0], [10.0, 10.0]);
        let b = Contour::rectangle([12.0, 0.0], [22.0, 10.0]);
        let loops = contour_loops(&op(vec![a.clone(), b.clone()], Side::Outside), &tool).unwrap();
        assert_eq!(loops.len(), 1);
        for s in loops[0].segments() {
            for c in [&a, &b] {
                assert!(!c.contains(s.start));
            }
        }
    }

    #[test]
    fn an_open_outline_is_cut_on_the_line_back_and_forth() {
        let tool = Tool::flat_end_mill(1, 3.0);
        let line = Contour::open(vec![
            crate::geom::Vertex::line(0.0, 0.0),
            crate::geom::Vertex::line(30.0, 0.0),
        ]);
        let p = contour(&op(vec![line.clone()], Side::On), &tool).unwrap();
        let ends: Vec<[f64; 3]> = p
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Line { feed, .. } if *feed == 1000.0))
            .map(|m| m.to())
            .collect();
        assert_eq!(ends, vec![[30.0, 0.0, -3.0], [0.0, 0.0, -6.0]]);
        // Beside it (away from the part) it is cut too: open_beside_tests.
        assert!(contour(&op(vec![line], Side::Outside), &tool).is_ok());
    }
}

#[cfg(test)]
mod v_bit_tests;

/// Open outlines cut beside the line: away from the part (outside) or on
/// its side (inside), run on past their ends, always the same way.
#[cfg(test)]
mod open_beside_tests {
    use super::*;
    use crate::geom::Vertex;
    use crate::toolpath::Move;

    /// The line (0, 0) to (40, 0) with the part on its left (y > 0).
    fn edge() -> Contour {
        Contour::open(vec![Vertex::line(0.0, 0.0), Vertex::line(40.0, 0.0)])
    }

    fn op(side: Side, extension: f64) -> ContourOp {
        ContourOp {
            contours: vec![edge()],
            side,
            direction: Direction::Climb,
            depths: Depths {
                top: 0.0,
                bottom: -6.0,
                step_down: 3.0,
            },
            heights: Heights {
                clearance: 10.0,
                retract: 2.0,
                feed: None,
            },
            stock_to_leave: 0.0,
            cutting: Cutting {
                spindle_rpm: 18000.0,
                feed: 1000.0,
                plunge_feed: 300.0,
                ramp_feed: None,
            },
            entry: Entry::Plunge,
            tabs: None,
            ramp: None,
            lead: None,
            extension,
            sides: Vec::new(),
            finishing: None,
            finish_feed: None,
            slot_feed: None,
            repeat_finishing: false,
            finishing_overlap: 0.0,
            finishing_stepdowns: None,
            finish_at_final_depth: false,
            order_by_depth: false,
            lead_out: None,
            entry_points: Vec::new(),
        }
    }

    fn ends(c: &Contour) -> ([f64; 2], [f64; 2]) {
        let p = Path::of(c);
        (p.start().unwrap(), p.end().unwrap())
    }

    fn near(a: [f64; 2], b: [f64; 2]) -> bool {
        (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
    }

    #[test]
    fn outside_is_away_from_the_part_and_climbs() {
        let loops = contour_loops(&op(Side::Outside, 0.0), &Tool::flat_end_mill(1, 6.0)).unwrap();
        assert_eq!(loops.len(), 1);
        // 3 mm below the line, run right to left: the part on the right.
        let (a, b) = ends(&loops[0]);
        assert!(near(a, [40.0, -3.0]) && near(b, [0.0, -3.0]), "{a:?} {b:?}");
        // Inside is the part's side, the part on the right there too.
        let loops = contour_loops(&op(Side::Inside, 0.0), &Tool::flat_end_mill(1, 6.0)).unwrap();
        let (a, b) = ends(&loops[0]);
        assert!(near(a, [0.0, 3.0]) && near(b, [40.0, 3.0]), "{a:?} {b:?}");
    }

    #[test]
    fn leads_arc_in_and_out_on_the_waste_side_of_an_open_outline() {
        let mut o = op(Side::Outside, 0.0);
        o.lead = Some(Lead {
            radius: 5.0,
            length: 0.0,
            kind: LeadKind::Arc,
        });
        let p = contour(&o, &Tool::flat_end_mill(1, 6.0)).unwrap();
        let cut: Vec<[f64; 3]> = p
            .moves
            .iter()
            .filter(|m| !matches!(m, crate::toolpath::Move::Rapid { .. }))
            .map(|m| m.to())
            .collect();
        // In from (45, -8) to the start (40, -3), out from the end (0, -3)
        // to (-5, -8), at each depth; never on the part's side of the cut.
        for z in [-3.0, -6.0] {
            assert!(
                cut.iter()
                    .any(|q| near([q[0], q[1]], [-5.0, -8.0]) && q[2] == z),
                "{cut:?}"
            );
        }
        assert!(
            p.moves
                .iter()
                .any(|m| near([m.to()[0], m.to()[1]], [45.0, -8.0]))
        );
        assert!(cut.iter().all(|q| q[1] <= -3.0 + 1e-6), "{cut:?}");
    }

    #[test]
    fn the_extension_runs_on_past_both_ends() {
        let loops = contour_loops(&op(Side::Outside, 5.0), &Tool::flat_end_mill(1, 6.0)).unwrap();
        let (a, b) = ends(&loops[0]);
        assert!(
            near(a, [45.0, -3.0]) && near(b, [-5.0, -3.0]),
            "{a:?} {b:?}"
        );
        let mut conventional = op(Side::Outside, 5.0);
        conventional.direction = Direction::Conventional;
        let loops = contour_loops(&conventional, &Tool::flat_end_mill(1, 6.0)).unwrap();
        let (a, b) = ends(&loops[0]);
        assert!(
            near(a, [-5.0, -3.0]) && near(b, [45.0, -3.0]),
            "{a:?} {b:?}"
        );
        let mut negative = op(Side::Outside, -1.0);
        negative.extension = -1.0;
        assert!(contour_loops(&negative, &Tool::flat_end_mill(1, 6.0)).is_err());
    }

    #[test]
    fn every_level_runs_the_same_way() {
        let path = contour(&op(Side::Outside, 0.0), &Tool::flat_end_mill(1, 6.0)).unwrap();
        // The cutting lines at each level run from x 40 to x 0.
        let mut at = [0.0, 0.0, 100.0];
        let mut cuts = Vec::new();
        for m in &path.moves {
            if let Move::Line { to, .. } = m
                && (to[2] - at[2]).abs() < 1e-9
                && to[2] < 0.0
            {
                cuts.push((at, *to));
            }
            at = m.to();
        }
        assert_eq!(cuts.len(), 2, "{cuts:?}");
        for (from, to) in cuts {
            assert!(from[0] > to[0], "{from:?} -> {to:?}");
            assert!((from[1] + 3.0).abs() < 1e-6 && (to[1] + 3.0).abs() < 1e-6);
        }
        // Never down into the part's side.
        assert!(path.moves.iter().all(|m| m.to()[1] < 1e-6));
        // Between the depths up to the retract height and back to the
        // start through the air.
        let back = path
            .moves
            .iter()
            .filter(|m| matches!(m, Move::Rapid { to } if near([to[0], to[1]], [40.0, -3.0]) && to[2] == 2.0))
            .count();
        assert!(back >= 2, "{:?}", path.moves);
    }

    /// A concave end of a part: an arc of radius 53 about the origin from
    /// +30° to -30° (clockwise), the part outside the circle (on the
    /// arc's left), the waste inside it.
    fn concave_end() -> Contour {
        let (s, c) = 30.0_f64.to_radians().sin_cos();
        Contour::open(vec![
            Vertex::new(53.0 * c, 53.0 * s, -(15.0_f64.to_radians().tan())),
            Vertex::line(53.0 * c, -53.0 * s),
        ])
    }

    fn polar(r: f64, degrees: f64) -> [f64; 2] {
        let (s, c) = degrees.to_radians().sin_cos();
        [r * c, r * s]
    }

    #[test]
    fn a_concave_arc_outside_runs_half_the_tool_into_the_waste_and_climbs_at_each_depth() {
        let tool = Tool::flat_end_mill(1, 10.0);
        let mut o = op(Side::Outside, 0.0);
        o.contours = vec![concave_end()];
        let path = contour(&o, &tool).unwrap();
        // At each depth one arc of radius 48 about the origin from -30° to
        // +30°, counter-clockwise: the part on the tool's right (climb).
        let mut at = [0.0, 0.0, 100.0];
        let mut arcs = Vec::new();
        for m in &path.moves {
            if let Move::Arc {
                to, center, ccw, ..
            } = m
                && (to[2] - at[2]).abs() < 1e-9
            {
                arcs.push((at, *to, *center, *ccw));
            }
            at = m.to();
        }
        for z in [-3.0, -6.0] {
            let level: Vec<_> = arcs.iter().filter(|a| a.1[2] == z).collect();
            assert!(!level.is_empty(), "{:?}", path.moves);
            for (from, to, center, ccw) in &level {
                assert!(*ccw && near(*center, [0.0, 0.0]), "{center:?}");
                let r = |p: &[f64; 3]| p[0].hypot(p[1]);
                assert!((r(from) - 48.0).abs() < 1e-6 && (r(to) - 48.0).abs() < 1e-6);
            }
            let (first, last) = (level[0].0, level[level.len() - 1].1);
            assert!(near([first[0], first[1]], polar(48.0, -30.0)), "{first:?}");
            assert!(near([last[0], last[1]], polar(48.0, 30.0)), "{last:?}");
        }
        assert!(arcs.iter().all(|a| a.1[2] == -3.0 || a.1[2] == -6.0));
        // Inside: the part's side, 5 mm out at radius 58, the other way.
        o.side = Side::Inside;
        let loops = contour_loops(&o, &tool).unwrap();
        let (a, b) = ends(&loops[0]);
        assert!(
            near(a, polar(58.0, 30.0)) && near(b, polar(58.0, -30.0)),
            "{a:?} {b:?}"
        );
        // A 5 mm extension: straight on along the tangents at both ends.
        o.side = Side::Outside;
        o.extension = 5.0;
        let (a, b) = ends(&contour_loops(&o, &tool).unwrap()[0]);
        let (start, end) = (polar(48.0, -30.0), polar(48.0, 30.0));
        // The tangents of the climb at -30° and +30°.
        let (t0, t1) = (polar(1.0, 60.0), polar(1.0, 120.0));
        assert!(
            near(a, [start[0] - 5.0 * t0[0], start[1] - 5.0 * t0[1]]),
            "{a:?}"
        );
        assert!(
            near(b, [end[0] + 5.0 * t1[0], end[1] + 5.0 * t1[1]]),
            "{b:?}"
        );
    }

    #[test]
    fn a_lead_into_the_part_beside_an_open_outline_is_refused() {
        // A channel 10 mm wide with its mouth at x = 0: the part above
        // y = 10 (its wall running on to x = -20), right of x = 40 and
        // below y = 0.
        let channel = Contour::open(vec![
            Vertex::line(-20.0, 10.0),
            Vertex::line(40.0, 10.0),
            Vertex::line(40.0, 0.0),
            Vertex::line(0.0, 0.0),
        ]);
        let tool = Tool::flat_end_mill(1, 6.0);
        let mut o = op(Side::Outside, 0.0);
        o.contours = vec![channel.clone()];
        // The cut starts at the mouth, (0, 3): a lead arc of 5 mm into it
        // comes up to y = 8, 2 mm from the upper wall.
        o.lead = Some(Lead {
            radius: 5.0,
            length: 0.0,
            kind: LeadKind::Arc,
        });
        let e = contour(&o, &tool).unwrap_err();
        assert!(e.message.contains("lead"), "{}", e.message);
        // A 1 mm one fits, arcs tangent to the cut at both ends.
        o.lead = Some(Lead {
            radius: 1.0,
            length: 0.0,
            kind: LeadKind::Arc,
        });
        let p = contour(&o, &tool).unwrap();
        let channel = [channel];
        for m in &p.moves {
            let q = m.to();
            assert!(
                q[2] >= 0.0 || path::distance_to(&channel, [q[0], q[1]]) >= 3.0 - 1e-6,
                "{q:?}"
            );
        }
        assert!(
            p.moves
                .iter()
                .any(|m| matches!(m, Move::Arc { to, .. } if near([to[0], to[1]], [0.0, 3.0])))
        );
        let lp = contour_loops(&o, &tool).unwrap();
        let (lead_in, lead_out) = leads(
            &Path::of(&lp[0]),
            o.lead.as_ref().unwrap(),
            o.lead.as_ref().unwrap(),
            false,
        );
        let cut = Path::of(&lp[0]);
        let (ti, tc) = (lead_in.tangent_at(lead_in.length()), cut.tangent_at(0.0));
        assert!(near(ti, tc), "{ti:?} {tc:?}");
        let (to, te) = (lead_out.tangent_at(0.0), cut.tangent_at(cut.length()));
        assert!(near(to, te), "{to:?} {te:?}");
    }
}

#[cfg(test)]
mod ramp_tests;

#[cfg(test)]
mod sides_tests;

#[cfg(test)]
mod finishing_tests;

// The leads and the extension against the part's bodies (mitcad#3079).
#[cfg(test)]
mod part_tests;

// Entry Positions and the lead kinds (LK5a).
#[cfg(test)]
mod entry_tests;

// Tabs placed by points and triangular tabs (mitcad#6197).
#[cfg(test)]
mod tab_tests;
