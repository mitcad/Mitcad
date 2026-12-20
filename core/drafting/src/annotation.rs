// SPDX-License-Identifier: MIT
//! Annotation scaling (mitcad#4901): the drawing's scale list, an
//! annotative object's scales with one representation each, and the
//! representation a view shows.
//!
//! - **The scale list** ([`ScaleEntry`], `Tables::scales`): the annotation
//!   scales a drawing offers, each a name and how many drawing units one
//!   paper unit is (`1:50`, `1/4" = 1'-0"`). An empty list is the standard
//!   one of the drawing's measurement ([`metric_scales`],
//!   [`imperial_scales`]); a DXF file's `SCALE` objects make it the file's.
//! - **An annotative object** carries [`Annotative`] in its common
//!   properties: its scales, the first its default. Its own fields are its
//!   representation at the default scale, as a DXF file writes them; each
//!   other scale's representation is worked out from them
//!   ([`at_representation`]): its sizes (text height, block scale, hatch
//!   pattern scale, arrow size) times the ratio of the scales, about its
//!   anchor, moved by the scale's own offset (a representation moved apart
//!   in one view) and, for a dimension, drawn with that scale's own block.
//! - **A view shows the representation of its scale** ([`shown`]): a model
//!   space viewport of scale `s` (paper per model) shows the
//!   representations of factor `1 / s`, so a 1:50 and a 1:5 viewport of one
//!   model space both show the annotation at its paper size; the model
//!   space's own view shows `$CANNOSCALE`'s; a paper space factor 1. An
//!   object without a representation at the view's scale shows its default
//!   one. Nothing walks every entity: each entity drawn picks its own
//!   representation, and only the entities a command names are changed.
//!
//! **The hook for further annotative kinds** is the trait [`Annotate`],
//! implemented on [`EntityKind`]: a kind that can be annotative says so
//! and gives its anchor, how its sizes scale and how it moves; new objects
//! take `$CANNOSCALE` through [`Drafting::annotate_new`] and a dimension's
//! scale factor (annotative, else `DIMSCALE`) comes from
//! [`Drafting::dimension_scale`].

use std::borrow::Cow;

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::P2;

use crate::entity::{Entity, EntityKind, Text};
use crate::handle::Handle;
use crate::header::Measurement;
use crate::kinds::MLeaderContent;
use crate::raw::{Attached, RawGroup, XData, no_handle};
use crate::rect::{Extent, Rect};
use crate::space::{Drafting, SpaceId};
use crate::tables::DxfValue;
use crate::transform::Similarity;

mod context;
mod dxf;

pub use context::{context_object, context_objects_of, map_context};
pub(crate) use dxf::read_annotative;

/// Two scale factors are one scale when they differ by less than this
/// part of the larger (a viewport's scale worked out from its heights is
/// seldom exact).
const SAME_SCALE: f64 = 1e-6;

/// The application name of the extended data that marks an object, a
/// style or a block annotative in a DXF file.
pub const ANNOTATIVE_APP: &str = "AcadAnnotative";

// --- Scales -----------------------------------------------------------------------

/// An annotation scale: its name and how many drawing units one paper
/// unit is drawn as (`1:50`: 1 paper, 50 drawing).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AnnoScale {
    /// As the list shows it (DXF 300 of a `SCALE`).
    pub name: String,
    /// Paper units (DXF 140).
    pub paper: f64,
    /// Drawing units (DXF 141).
    pub drawing: f64,
}

impl AnnoScale {
    pub fn new(name: impl Into<String>, paper: f64, drawing: f64) -> AnnoScale {
        AnnoScale {
            name: name.into(),
            paper,
            drawing,
        }
    }

    /// Drawing units per paper unit: 50 for `1:50`, 0.5 for `2:1`; 1 for
    /// a scale without two positive numbers.
    pub fn factor(&self) -> f64 {
        if self.paper.is_finite()
            && self.drawing.is_finite()
            && self.paper > 0.0
            && self.drawing > 0.0
        {
            self.drawing / self.paper
        } else {
            1.0
        }
    }

    /// Whether this scale draws at `factor`.
    pub fn is_factor(&self, factor: f64) -> bool {
        same_factor(self.factor(), factor)
    }

    /// A scale typed: `1:50` (paper : drawing) or `1/4" = 1'-0"` (paper
    /// length = drawing length, in inches and feet); its name as typed.
    /// None when it is neither or a side is not above 0.
    pub fn parse(text: &str) -> Option<AnnoScale> {
        let name = text.trim();
        let (paper, drawing) = if let Some((p, d)) = name.split_once(':') {
            (number(p)?, number(d)?)
        } else if let Some((p, d)) = name.split_once('=') {
            (inches(p)?, inches(d)?)
        } else {
            return None;
        };
        let positive = |v: f64| v.is_finite() && v > 0.0;
        (positive(paper) && positive(drawing)).then(|| AnnoScale::new(name, paper, drawing))
    }
}

/// Whether two scale factors are one scale.
pub fn same_factor(a: f64, b: f64) -> bool {
    a.is_finite() && b.is_finite() && a > 0.0 && b > 0.0 && (a - b).abs() <= SAME_SCALE * a.max(b)
}

/// A number typed: `2`, `0.5`, `1/4`, `1-1/2` or `1 1/2`.
fn number(text: &str) -> Option<f64> {
    let t = text.trim();
    let (whole, part) = match t.rsplit_once(['-', ' ']) {
        Some((w, f)) if f.contains('/') && !w.trim().is_empty() => (w.trim(), f.trim()),
        _ => ("", t),
    };
    let part = match part.split_once('/') {
        Some((a, b)) => {
            let a: f64 = a.trim().parse().ok()?;
            let b: f64 = b.trim().parse().ok()?;
            if b == 0.0 {
                return None;
            }
            a / b
        }
        None => part.parse().ok()?,
    };
    let whole: f64 = if whole.is_empty() {
        0.0
    } else {
        whole.parse().ok()?
    };
    Some(whole + part)
}

/// A length typed in feet and inches, in inches: `1'-0"`, `6"`, `1/4"`,
/// `1'`.
fn inches(text: &str) -> Option<f64> {
    let t = text.trim();
    if let Some((feet, rest)) = t.split_once('\'') {
        let feet = number(feet)?;
        let rest = rest.trim().trim_start_matches('-').trim();
        let rest = rest.trim_end_matches('"').trim();
        let inch = if rest.is_empty() { 0.0 } else { number(rest)? };
        return Some(feet * 12.0 + inch);
    }
    number(t.trim_end_matches('"'))
}

/// The names compared: case and spaces left out.
fn name_key(name: &str) -> String {
    name.chars()
        .filter(|c| !c.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect()
}

/// The standard metric scales of a new drawing's list.
pub fn metric_scales() -> Vec<AnnoScale> {
    let ratios: [(f64, f64); 17] = [
        (1.0, 1.0),
        (1.0, 2.0),
        (1.0, 4.0),
        (1.0, 5.0),
        (1.0, 8.0),
        (1.0, 10.0),
        (1.0, 16.0),
        (1.0, 20.0),
        (1.0, 30.0),
        (1.0, 40.0),
        (1.0, 50.0),
        (1.0, 100.0),
        (2.0, 1.0),
        (4.0, 1.0),
        (8.0, 1.0),
        (10.0, 1.0),
        (100.0, 1.0),
    ];
    ratios
        .iter()
        .map(|(p, d)| AnnoScale::new(format!("{p}:{d}"), *p, *d))
        .collect()
}

/// The standard scales of an imperial drawing's list: the ratios and the
/// architectural scales, paper inches to a foot.
pub fn imperial_scales() -> Vec<AnnoScale> {
    let mut out = metric_scales();
    let architectural: [(&str, f64); 16] = [
        ("1/128\" = 1'-0\"", 1.0 / 128.0),
        ("1/64\" = 1'-0\"", 1.0 / 64.0),
        ("1/32\" = 1'-0\"", 1.0 / 32.0),
        ("1/16\" = 1'-0\"", 1.0 / 16.0),
        ("3/32\" = 1'-0\"", 3.0 / 32.0),
        ("1/8\" = 1'-0\"", 1.0 / 8.0),
        ("3/16\" = 1'-0\"", 3.0 / 16.0),
        ("1/4\" = 1'-0\"", 1.0 / 4.0),
        ("3/8\" = 1'-0\"", 3.0 / 8.0),
        ("1/2\" = 1'-0\"", 1.0 / 2.0),
        ("3/4\" = 1'-0\"", 3.0 / 4.0),
        ("1\" = 1'-0\"", 1.0),
        ("1-1/2\" = 1'-0\"", 1.5),
        ("3\" = 1'-0\"", 3.0),
        ("6\" = 1'-0\"", 6.0),
        ("1'-0\" = 1'-0\"", 12.0),
    ];
    out.extend(
        architectural
            .iter()
            .map(|(name, paper)| AnnoScale::new(*name, *paper, 12.0)),
    );
    out
}

/// A scale of a drawing's list.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScaleEntry {
    #[serde(flatten)]
    pub scale: AnnoScale,
    /// The file's `SCALE` object it was read from, kept among the raw
    /// objects; none for a scale added in MitCad.
    #[serde(default, skip_serializing_if = "no_handle")]
    pub handle: Handle,
}

impl ScaleEntry {
    pub fn new(scale: AnnoScale) -> ScaleEntry {
        ScaleEntry {
            scale,
            handle: Handle::NONE,
        }
    }
}

/// The standard list of a measurement.
pub fn standard_list(measurement: Measurement) -> Vec<ScaleEntry> {
    let scales = match measurement {
        Measurement::Metric => metric_scales(),
        Measurement::Imperial => imperial_scales(),
    };
    scales.into_iter().map(ScaleEntry::new).collect()
}

// --- Annotative objects -------------------------------------------------------------

/// An annotative object's scales: one representation each, the first its
/// default (the one its own fields are). Empty: annotative, with no scale
/// yet (a file's object marked so without its scales).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Annotative {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub scales: Vec<ScaleRep>,
}

impl Annotative {
    /// Annotative at one scale, its default.
    pub fn at(scale: AnnoScale) -> Annotative {
        Annotative {
            scales: vec![ScaleRep::new(scale)],
        }
    }

    /// The representation at a factor, by its place among the scales.
    pub fn position_of(&self, factor: f64) -> Option<usize> {
        self.scales.iter().position(|r| r.scale.is_factor(factor))
    }
}

/// An annotative object's representation at one scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ScaleRep {
    #[serde(flatten)]
    pub scale: AnnoScale,
    /// Where its anchor is moved from the default representation's (the
    /// representation was moved apart in a view of its scale); None at the
    /// same place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offset: Option<P2>,
    /// A dimension's block drawn at this scale (a file's, DXF 2 of its
    /// context data).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<Handle>,
    /// The file's context data object of this representation, kept among
    /// the raw objects; none for one added in MitCad.
    #[serde(default, skip_serializing_if = "no_handle")]
    pub context: Handle,
    /// What the entity was moved, turned, scaled or mirrored by since its
    /// context data object was read (mitcad#5015): the object's points
    /// and sizes are mapped by it where it is written
    /// ([`context_object`]); None when it was not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub moved: Option<Similarity>,
}

impl ScaleRep {
    pub fn new(scale: AnnoScale) -> ScaleRep {
        ScaleRep {
            scale,
            offset: None,
            block: None,
            context: Handle::NONE,
            moved: None,
        }
    }
}

/// What an annotative kind does: the hook every annotative object kind
/// implements (text, multiline text, attribute definitions, dimensions,
/// leaders, multileaders, hatches, block references; further kinds add
/// their arms). A kind that cannot be annotative says so and does
/// nothing.
pub trait Annotate {
    /// Whether it can be annotative.
    fn can_be_annotative(&self) -> bool;
    /// The point its representations are scaled about and placed by;
    /// None when they stay where they are (a hatch, a leader).
    fn anchor(&self) -> Option<P2>;
    /// Its paper-sized parts times `ratio`, about its anchor.
    fn rescale(&mut self, ratio: f64);
    /// Moves its anchor, and what goes with it, by `by`.
    fn move_anchor(&mut self, by: P2);
    /// Draws it with this block (a dimension's representation's own).
    fn use_block(&mut self, block: Handle);
}

fn plus(a: P2, b: P2) -> P2 {
    [a[0] + b[0], a[1] + b[1]]
}

fn minus(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

/// `p` scaled about `about` by `r`.
fn about(p: P2, about: P2, r: f64) -> P2 {
    [
        about[0] + (p[0] - about[0]) * r,
        about[1] + (p[1] - about[1]) * r,
    ]
}

/// Whether a single-line text is placed by its second alignment point
/// (centered, right, middle, or not on its baseline).
fn anchored_by_second(t: &Text) -> bool {
    !matches!(t.halign, 0 | 3 | 5) || t.valign != 0
}

/// A single-line text's anchor: the second alignment point when it is
/// placed by it, else the first.
fn text_anchor(t: &Text) -> P2 {
    match t.align_at {
        Some(b) if anchored_by_second(t) => b,
        _ => t.at,
    }
}

fn rescale_text(t: &mut Text, r: f64) {
    let anchor = text_anchor(t);
    t.height *= r;
    t.at = about(t.at, anchor, r);
    t.align_at = t.align_at.map(|b| about(b, anchor, r));
}

fn move_text(t: &mut Text, by: P2) {
    t.at = plus(t.at, by);
    t.align_at = t.align_at.map(|b| plus(b, by));
}

impl Annotate for EntityKind {
    fn can_be_annotative(&self) -> bool {
        matches!(
            self,
            EntityKind::Text(_)
                | EntityKind::MText(_)
                | EntityKind::AttDef(_)
                | EntityKind::Dimension(_)
                | EntityKind::ArcDimension(_)
                | EntityKind::Leader(_)
                | EntityKind::MLeader(_)
                | EntityKind::Hatch(_)
                | EntityKind::Insert(_)
        )
    }

    fn anchor(&self) -> Option<P2> {
        match self {
            EntityKind::Text(t) => Some(text_anchor(t)),
            EntityKind::AttDef(a) => Some(text_anchor(&a.text)),
            EntityKind::MText(m) => Some(m.at),
            EntityKind::Insert(i) => Some(i.at),
            EntityKind::Dimension(d) => Some(d.text_at),
            EntityKind::ArcDimension(d) => Some(d.dimension.text_at),
            EntityKind::MLeader(m) => match &m.content {
                MLeaderContent::Text { at, .. } | MLeaderContent::Block { at, .. } => Some(*at),
                MLeaderContent::Nothing => None,
            },
            _ => None,
        }
    }

    fn rescale(&mut self, r: f64) {
        if !(r.is_finite() && r > 0.0) {
            return;
        }
        match self {
            EntityKind::Text(t) => rescale_text(t, r),
            EntityKind::AttDef(a) => rescale_text(&mut a.text, r),
            EntityKind::MText(m) => {
                m.height *= r;
                m.width *= r;
                m.defined_height *= r;
                if let Some(c) = m.columns.as_deref_mut() {
                    c.scale(r);
                }
            }
            EntityKind::Hatch(h) => {
                if !h.solid {
                    h.scale *= r;
                    for line in &mut h.pattern_lines {
                        line.base = [line.base[0] * r, line.base[1] * r];
                        line.offset = [line.offset[0] * r, line.offset[1] * r];
                        for d in &mut line.dashes {
                            *d *= r;
                        }
                    }
                }
            }
            EntityKind::Insert(i) => {
                let at = i.at;
                i.scale = [i.scale[0] * r, i.scale[1] * r];
                i.column_spacing *= r;
                i.row_spacing *= r;
                for a in &mut i.attributes {
                    a.at = about(a.at, at, r);
                    a.height *= r;
                }
                i.extent = i
                    .extent
                    .map(|e| Rect::new(about(e.min, at, r), about(e.max, at, r)));
            }
            EntityKind::MLeader(m) => {
                m.arrow_size *= r;
                m.landing_gap *= r;
                m.scale *= r;
                for branch in &mut m.leaders {
                    branch.dogleg_length *= r;
                }
                match &mut m.content {
                    MLeaderContent::Text { height, width, .. } => {
                        *height *= r;
                        *width *= r;
                    }
                    MLeaderContent::Block { scale, .. } => {
                        *scale = [scale[0] * r, scale[1] * r];
                    }
                    MLeaderContent::Nothing => {}
                }
            }
            // A dimension's and a leader's sizes come from their style
            // times the scale they are drawn at ([`Drafting::dimension_scale`]);
            // their geometry stays.
            _ => {}
        }
    }

    fn move_anchor(&mut self, by: P2) {
        match self {
            EntityKind::Text(t) => move_text(t, by),
            EntityKind::AttDef(a) => move_text(&mut a.text, by),
            EntityKind::MText(m) => m.at = plus(m.at, by),
            EntityKind::Insert(i) => {
                i.at = plus(i.at, by);
                for a in &mut i.attributes {
                    a.at = plus(a.at, by);
                }
                i.extent = i
                    .extent
                    .map(|e| Rect::new(plus(e.min, by), plus(e.max, by)));
            }
            EntityKind::Dimension(d) => d.text_at = plus(d.text_at, by),
            EntityKind::ArcDimension(d) => {
                d.dimension.text_at = plus(d.dimension.text_at, by);
            }
            EntityKind::MLeader(m) => match &mut m.content {
                MLeaderContent::Text { at, .. } | MLeaderContent::Block { at, .. } => {
                    *at = plus(*at, by);
                }
                MLeaderContent::Nothing => {}
            },
            _ => {}
        }
    }

    fn use_block(&mut self, block: Handle) {
        match self {
            EntityKind::Dimension(d) => d.block = Some(block),
            EntityKind::ArcDimension(d) => d.dimension.block = Some(block),
            _ => {}
        }
    }
}

/// The entity as its representation at its `index`th scale shows it
/// (the entity itself at 0); None past its scales or when it is not
/// annotative.
pub fn at_representation(entity: &Entity, index: usize) -> Option<Entity> {
    let a = entity.common.annotative.as_deref()?;
    let rep = a.scales.get(index)?;
    let mut out = entity.clone();
    if index == 0 {
        return Some(out);
    }
    let ratio = rep.scale.factor() / a.scales[0].scale.factor();
    if !same_factor(ratio, 1.0) {
        out.kind.rescale(ratio);
    }
    if let Some(by) = rep.offset {
        out.kind.move_anchor(by);
    }
    if let Some(block) = rep.block {
        out.kind.use_block(block);
    }
    Some(out)
}

/// What a view of annotation scale `factor` shows of an entity: an
/// annotative one's representation at that scale, else the entity itself
/// (an annotative object without that scale shows its default
/// representation). Borrowed but for that representation: drawing a
/// non-annotative entity costs nothing more.
pub fn shown(entity: &Entity, factor: f64) -> Cow<'_, Entity> {
    let Some(a) = entity.common.annotative.as_deref() else {
        return Cow::Borrowed(entity);
    };
    match a.position_of(factor) {
        Some(i) if i > 0 => match at_representation(entity, i) {
            Some(rep) => Cow::Owned(rep),
            None => Cow::Borrowed(entity),
        },
        _ => Cow::Borrowed(entity),
    }
}

/// An annotative entity's representations but its default one (empty for
/// another entity): what its extent and picking take besides its own.
pub fn other_representations(entity: &Entity) -> Vec<Entity> {
    let n = entity
        .common
        .annotative
        .as_deref()
        .map_or(0, |a| a.scales.len());
    (1..n)
        .filter_map(|i| at_representation(entity, i))
        .collect()
}

/// An entity's extent with all its representations (the spatial index's).
pub fn extent(entity: &Entity) -> Extent {
    other_representations(entity)
        .iter()
        .fold(entity.outline().extent(), |acc, e| {
            acc.union(e.outline().extent())
        })
}

// --- The annotative flag of styles, blocks and a file's objects ------------------

/// Whether extended data marks an owner annotative (`AcadAnnotative`'s
/// `AnnotativeData` flag); None when it carries none.
pub fn annotative_flag(attached: &Attached) -> Option<bool> {
    let x = attached.xdata_of(ANNOTATIVE_APP)?;
    let flags: Vec<&str> = x
        .groups
        .iter()
        .filter(|g| g.0 == 1070)
        .map(|g| g.1.trim())
        .collect();
    // The data's version first, then the flag.
    let flag = flags.get(1).or_else(|| flags.first())?;
    Some(*flag == "1")
}

/// Marks an owner annotative or not, as a DXF file does.
pub fn set_annotative_flag(attached: &mut Attached, on: bool) {
    attached
        .xdata
        .retain(|x| !x.app.eq_ignore_ascii_case(ANNOTATIVE_APP));
    attached.xdata.push(XData {
        app: ANNOTATIVE_APP.to_string(),
        groups: vec![
            RawGroup::new(1000, "AnnotativeData"),
            RawGroup::new(1002, "{"),
            RawGroup::new(1070, "1"),
            RawGroup::new(1070, if on { "1" } else { "0" }),
            RawGroup::new(1002, "}"),
        ],
    });
}

// --- The drawing's scales and its annotative objects ---------------------------

/// What a scale edit of entities did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ScaleEdit {
    /// The entities changed.
    pub changed: usize,
    /// The entities passed over: not annotative (or, made annotative, a
    /// kind that cannot be), or with nothing to change.
    pub skipped: usize,
}

/// An entity's representations after its `index`th scale went: the next
/// one its default (its fields made that one's) when the default went.
fn without_scale(entity: &mut Entity, index: usize) {
    if index == 0 {
        let Some(next) = at_representation(entity, 1) else {
            return;
        };
        let shift = entity
            .common
            .annotative
            .as_deref()
            .and_then(|a| a.scales.get(1))
            .and_then(|r| r.offset);
        entity.kind = next.kind;
        if let Some(a) = entity.common.annotative.as_deref_mut() {
            a.scales.remove(0);
            // The offsets were from the old default's anchor.
            if let Some(shift) = shift {
                for rep in a.scales.iter_mut() {
                    let o = minus(rep.offset.unwrap_or([0.0, 0.0]), shift);
                    rep.offset = (o != [0.0, 0.0]).then_some(o);
                }
            }
            if let Some(first) = a.scales.first_mut() {
                first.offset = None;
            }
        }
    } else if let Some(a) = entity.common.annotative.as_deref_mut() {
        a.scales.remove(index);
    }
}

impl Drafting {
    /// The drawing's scale list: its own, or the standard one of its
    /// measurement.
    pub fn scale_list(&self) -> Cow<'_, [ScaleEntry]> {
        if self.tables.scales.is_empty() {
            Cow::Owned(standard_list(self.header.measurement))
        } else {
            Cow::Borrowed(&self.tables.scales)
        }
    }

    /// The list's scale of this name (case and spaces aside) or, typed as a
    /// ratio or a feet-and-inches scale, of its factor.
    pub fn find_scale(&self, text: &str) -> Option<AnnoScale> {
        let list = self.scale_list();
        let key = name_key(text);
        if let Some(e) = list.iter().find(|e| name_key(&e.scale.name) == key) {
            return Some(e.scale.clone());
        }
        let typed = AnnoScale::parse(text)?;
        list.iter()
            .find(|e| e.scale.is_factor(typed.factor()))
            .map(|e| e.scale.clone())
    }

    /// The annotation scale `$CANNOSCALE` names: the list's, or read from
    /// its name; `1:1` when neither.
    pub fn current_scale(&self) -> AnnoScale {
        let name = &self.header.cannoscale;
        self.find_scale(name)
            .or_else(|| AnnoScale::parse(name))
            .unwrap_or_else(|| AnnoScale::new("1:1", 1.0, 1.0))
    }

    /// The current annotation scale's factor (`1:50` is 50): the model
    /// space's own view shows its representations, and `$MSLTSCALE` scales
    /// its dashes by it.
    pub fn annotation_factor(&self) -> f64 {
        self.current_scale().factor()
    }

    /// The annotation scale factor a view shows: a sheet's paper space 1, a
    /// model space viewport of scale `viewport_scale` (paper per model) its
    /// inverse, the model space's own view the current scale's.
    pub fn view_annotation_factor(&self, space: &SpaceId, viewport_scale: Option<f64>) -> f64 {
        match (space, viewport_scale) {
            (SpaceId::Paper(_), _) => 1.0,
            (SpaceId::Model, Some(vs)) if vs.is_finite() && vs > 0.0 => 1.0 / vs,
            _ => self.annotation_factor(),
        }
    }

    /// Sets the current annotation scale (`$CANNOSCALE`) to a scale of the
    /// list, by name or ratio; refused for one the list lacks.
    pub fn set_annotation_scale(&mut self, text: &str) -> Result<AnnoScale, String> {
        let scale = self.find_scale(text).ok_or_else(|| {
            format!(
                "“{}” is not in the scale list: add it to the list first.",
                text.trim()
            )
        })?;
        self.header_mut().cannoscale = scale.name.clone();
        Ok(scale)
    }

    /// Whether a new object of this kind is annotative by its style or
    /// block: a text's or an attribute definition's text style, a
    /// dimension's or a leader's dimension style, a multileader's style, a
    /// block reference's block.
    pub fn annotative_by_style(&self, kind: &EntityKind) -> bool {
        let t = &self.tables;
        let flag = |a: Option<&Attached>| a.and_then(annotative_flag).unwrap_or(false);
        match kind {
            EntityKind::Text(x) => flag(t.text_styles.get(x.style).map(|s| &s.attached)),
            EntityKind::AttDef(x) => flag(t.text_styles.get(x.text.style).map(|s| &s.attached)),
            EntityKind::MText(x) => flag(t.text_styles.get(x.style).map(|s| &s.attached)),
            EntityKind::Dimension(x) => flag(t.dim_styles.get(x.style).map(|s| &s.attached)),
            EntityKind::ArcDimension(x) => {
                flag(t.dim_styles.get(x.dimension.style).map(|s| &s.attached))
            }
            EntityKind::Leader(x) => flag(t.dim_styles.get(x.style).map(|s| &s.attached)),
            EntityKind::Insert(x) => flag(t.blocks.get(x.block).map(|b| &b.attached)),
            EntityKind::MLeader(x) => t.mleader_styles.get(x.style).is_some_and(|s| {
                matches!(s.extra.get(&296), Some(DxfValue::Int(1)))
                    || annotative_flag(&s.attached).unwrap_or(false)
            }),
            _ => false,
        }
    }

    /// Makes a new object annotative at the current annotation scale when
    /// its style or block is annotative and it has no scales of its own:
    /// its fields are then its representation at that scale. Every
    /// command that makes text, dimensions, leaders, hatches or block
    /// references calls it (`Drafting::add` does).
    pub fn annotate_new(&self, entity: &mut Entity) {
        if entity.common.annotative.is_none()
            && entity.kind.can_be_annotative()
            && self.annotative_by_style(&entity.kind)
        {
            entity.common.annotative = Some(Box::new(Annotative::at(self.current_scale())));
        }
    }

    /// The factor a dimension's (or a leader's) style sizes are drawn
    /// times, in a view of annotation scale `view_factor` (None: the
    /// model space's own): an annotative one's the view's scale when it
    /// has a representation there, else its default's; another's its
    /// style's `DIMSCALE`, whose 0 means the view's scale (a viewport's)
    /// or 1.
    pub fn dimension_scale(&self, entity: &Entity, view_factor: Option<f64>) -> f64 {
        let view = view_factor.unwrap_or_else(|| self.annotation_factor());
        if let Some(a) = entity.common.annotative.as_deref() {
            return match a.position_of(view) {
                Some(_) => view,
                None => a.scales.first().map_or(view, |r| r.scale.factor()),
            };
        }
        let style = match &entity.kind {
            EntityKind::Dimension(d) => d.style,
            EntityKind::ArcDimension(d) => d.dimension.style,
            EntityKind::Leader(l) => l.style,
            _ => Handle::NONE,
        };
        match self.tables.dim_styles.get(style).map(|s| s.scale) {
            Some(s) if s.is_finite() && s > 0.0 => s,
            Some(_) => view_factor.unwrap_or(1.0),
            None => 1.0,
        }
    }

    /// Changes the named entities of a space with `edit`, each counted
    /// changed when it says so; touches no other entity.
    fn edit_annotative(
        &mut self,
        space: &SpaceId,
        handles: &[Handle],
        mut edit: impl FnMut(&mut Entity) -> bool,
    ) -> Result<ScaleEdit, String> {
        let store = self
            .space_mut(space)
            .ok_or_else(|| "The space is not there.".to_string())?;
        let mut done = ScaleEdit::default();
        for h in handles {
            let Some(entity) = store.get(*h) else {
                return Err("An entity selected is not in this space.".to_string());
            };
            let mut changed = (**entity).clone();
            if edit(&mut changed) {
                store.replace(changed);
                done.changed += 1;
            } else {
                done.skipped += 1;
            }
        }
        Ok(done)
    }

    /// Adds scales to annotative entities (each scale the list's, by name
    /// or ratio); an entity that has a scale already keeps it, one that is
    /// not annotative is passed over.
    pub fn add_object_scales(
        &mut self,
        space: &SpaceId,
        handles: &[Handle],
        names: &[String],
    ) -> Result<ScaleEdit, String> {
        let scales = self.scales_named(names)?;
        self.edit_annotative(space, handles, |e| {
            let Some(a) = e.common.annotative.as_deref_mut() else {
                return false;
            };
            let mut added = false;
            for s in &scales {
                if a.position_of(s.factor()).is_none() {
                    a.scales.push(ScaleRep::new(s.clone()));
                    added = true;
                }
            }
            added
        })
    }

    /// Takes scales from annotative entities; each keeps at least one (the
    /// last is not taken). When the default scale goes, the next is the
    /// default and the entity's fields become its representation.
    pub fn remove_object_scales(
        &mut self,
        space: &SpaceId,
        handles: &[Handle],
        names: &[String],
    ) -> Result<ScaleEdit, String> {
        let factors: Vec<f64> = names
            .iter()
            .map(|n| {
                self.find_scale(n)
                    .or_else(|| AnnoScale::parse(n))
                    .map(|s| s.factor())
                    .ok_or_else(|| format!("“{}” is no scale.", n.trim()))
            })
            .collect::<Result<_, _>>()?;
        self.edit_annotative(space, handles, |e| {
            let mut removed = false;
            for f in &factors {
                let Some(a) = e.common.annotative.as_deref() else {
                    return false;
                };
                if a.scales.len() < 2 {
                    break;
                }
                if let Some(i) = a.position_of(*f) {
                    without_scale(e, i);
                    removed = true;
                }
            }
            removed
        })
    }

    /// Makes entities annotative at the current scale (their fields its
    /// representation), or not annotative (their default representation
    /// kept). Kinds that cannot be annotative are passed over.
    pub fn set_annotative(
        &mut self,
        space: &SpaceId,
        handles: &[Handle],
        on: bool,
    ) -> Result<ScaleEdit, String> {
        let current = self.current_scale();
        self.edit_annotative(space, handles, |e| {
            match (on, e.common.annotative.is_some()) {
                (true, false) if e.kind.can_be_annotative() => {
                    e.common.annotative = Some(Box::new(Annotative::at(current.clone())));
                    true
                }
                (false, true) => {
                    e.common.annotative = None;
                    true
                }
                _ => false,
            }
        })
    }

    /// Puts every representation of annotative entities back at the
    /// default one's place.
    pub fn reset_annotation_positions(
        &mut self,
        space: &SpaceId,
        handles: &[Handle],
    ) -> Result<ScaleEdit, String> {
        self.edit_annotative(space, handles, |e| {
            let Some(a) = e.common.annotative.as_deref_mut() else {
                return false;
            };
            let moved = a.scales.iter().any(|r| r.offset.is_some());
            for r in a.scales.iter_mut() {
                r.offset = None;
            }
            moved
        })
    }

    /// The list's scales of these names, refused at the first it lacks.
    fn scales_named(&self, names: &[String]) -> Result<Vec<AnnoScale>, String> {
        names
            .iter()
            .map(|n| {
                self.find_scale(n).ok_or_else(|| {
                    format!(
                        "“{}” is not in the scale list: add it to the list first.",
                        n.trim()
                    )
                })
            })
            .collect()
    }

    /// The list to edit: the standard one written out first when the
    /// drawing has none of its own.
    fn own_scale_list(&mut self) -> &mut Vec<ScaleEntry> {
        if self.tables.scales.is_empty() {
            let standard = standard_list(self.header.measurement);
            self.tables_mut().scales = standard;
        }
        &mut self.tables_mut().scales
    }

    /// Adds a scale to the list (typed `1:25` or `3/8" = 1'-0"`, or a name
    /// with its paper and drawing units); refused for a name the list has.
    pub fn add_list_scale(&mut self, scale: AnnoScale) -> Result<(), String> {
        if !(scale.paper.is_finite()
            && scale.drawing.is_finite()
            && scale.paper > 0.0
            && scale.drawing > 0.0)
        {
            return Err("A scale's paper and drawing units are above 0.".to_string());
        }
        if scale.name.trim().is_empty() {
            return Err("A scale needs a name.".to_string());
        }
        let key = name_key(&scale.name);
        let list = self.own_scale_list();
        if list.iter().any(|e| name_key(&e.scale.name) == key) {
            return Err(format!(
                "The scale list has “{}” already.",
                scale.name.trim()
            ));
        }
        list.push(ScaleEntry::new(scale));
        Ok(())
    }

    /// Takes a scale from the list (its `SCALE` object from the raw
    /// objects); refused for the current annotation scale. Objects that
    /// have the scale keep their representation.
    pub fn remove_list_scale(&mut self, name: &str) -> Result<(), String> {
        let key = name_key(name);
        if name_key(&self.current_scale().name) == key {
            return Err(format!(
                "“{}” is the current annotation scale: make another current first.",
                name.trim()
            ));
        }
        let list = self.own_scale_list();
        let Some(i) = list.iter().position(|e| name_key(&e.scale.name) == key) else {
            return Err(format!("“{}” is not in the scale list.", name.trim()));
        };
        if list.len() < 2 {
            return Err("The scale list keeps at least one scale.".to_string());
        }
        let gone = list.remove(i);
        self.drop_raw_scale(gone.handle);
        Ok(())
    }

    /// Puts the standard list of the drawing's measurement back; a file's
    /// scales it does not have go with their `SCALE` objects.
    pub fn reset_scale_list(&mut self) {
        let standard = standard_list(self.header.measurement);
        let old = std::mem::take(&mut self.tables_mut().scales);
        let mut kept = Vec::with_capacity(standard.len());
        for mut entry in standard {
            let key = name_key(&entry.scale.name);
            if let Some(file) = old.iter().find(|e| name_key(&e.scale.name) == key) {
                entry.handle = file.handle;
            }
            kept.push(entry);
        }
        for e in &old {
            if !kept
                .iter()
                .any(|k| k.handle == e.handle && !e.handle.is_none())
            {
                self.drop_raw_scale(e.handle);
            }
        }
        // The standard list with no file's scale in it is no list of its
        // own.
        if kept.iter().any(|e| !e.handle.is_none()) {
            self.tables_mut().scales = kept;
        }
        let current = self.header.cannoscale.clone();
        if self.find_scale(&current).is_none() {
            self.header_mut().cannoscale = "1:1".to_string();
        }
    }

    /// Takes a file's `SCALE` object out of the raw objects, with its entry
    /// in the dictionary that owns it (its DXF 330).
    fn drop_raw_scale(&mut self, handle: Handle) {
        if handle.is_none() {
            return;
        }
        let Some(gone) = self.objects.remove(handle) else {
            return;
        };
        let owner = gone
            .value(330)
            .and_then(Handle::parse_hex)
            .unwrap_or(Handle::NONE);
        self.objects.modify(owner, |dict| {
            let mut out: Vec<RawGroup> = Vec::with_capacity(dict.groups.len());
            for g in dict.groups.drain(..) {
                let refers = matches!(g.0, 350 | 360) && Handle::parse_hex(&g.1) == Some(handle);
                if refers {
                    // The entry's name before it goes too.
                    if out.last().is_some_and(|n| n.0 == 3) {
                        out.pop();
                    }
                    continue;
                }
                out.push(g);
            }
            dict.groups = out;
        });
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod context_tests;
