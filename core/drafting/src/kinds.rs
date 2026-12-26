// SPDX-License-Identifier: MIT
//! The entity kinds full DXF and DWG support needs beside mitcad#4733's
//! (follow-up of mitcad#4733, for mitcad#4744, mitcad#4747, mitcad#4748
//! and mitcad#4752): attribute definitions (`ATTDEF`), multileaders
//! (`MULTILEADER`), tables (`ACAD_TABLE`), filled triangles and
//! quadrilaterals (`SOLID`, `TRACE`), raster images (`IMAGE`), multilines
//! (`MLINE`), regions (`REGION`, their body kept as the file has it),
//! geometric tolerances (`TOLERANCE`), arc length dimensions
//! (`ARC_DIMENSION`) and a sheet's viewports (`VIEWPORT`), each in DXF's
//! form as [`crate::entity`]'s kinds are, with what each takes on the
//! plane.

use serde::{Deserialize, Serialize};

use mitcad_geom2d::geometry::{Curve2, P2, add, norm, scale, sub};

use crate::entity::{
    Dimension, HatchEdge, MText, Text, TextFace, is_default, is_one, is_true, one, yes,
};
use crate::handle::Handle;
use crate::outline::{Outline, chain, mtext_box, text_box, turned_box};
use crate::raw::{RawGroup, no_handle};
use crate::rect::Rect;

fn one_u8() -> u8 {
    1
}

fn is_one_u8(v: &u8) -> bool {
    *v == 1
}

fn fifty() -> u8 {
    50
}

fn is_fifty(v: &u8) -> bool {
    *v == 50
}

fn x_axis() -> P2 {
    [1.0, 0.0]
}

fn is_x_axis(v: &P2) -> bool {
    *v == [1.0, 0.0]
}

fn z_axis() -> [f64; 3] {
    [0.0, 0.0, 1.0]
}

fn is_z_axis(v: &[f64; 3]) -> bool {
    *v == [0.0, 0.0, 1.0]
}

fn one_span() -> [u32; 2] {
    [1, 1]
}

fn is_one_span(v: &[u32; 2]) -> bool {
    *v == [1, 1]
}

/// The polygon's edges as lines.
fn edges(points: &[P2]) -> Vec<Curve2> {
    chain(points, true)
}

// --- ATTDEF ------------------------------------------------------------------------

/// An attribute definition of a block: the tag a block reference's
/// attribute fills in, with its default value as a text.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct AttDef {
    /// Its default value (DXF 1) and how it is written: DXF 10, 11, 40,
    /// 50, 41, 51, 7, 72, 71 as a `TEXT`'s, and 74 (not 73) its vertical
    /// alignment.
    #[serde(flatten)]
    pub text: Text,
    /// DXF 2.
    pub tag: String,
    /// DXF 3: what the user is asked.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub prompt: String,
    /// DXF 70: 1 invisible, 2 constant, 4 verified, 8 preset.
    #[serde(default, skip_serializing_if = "is_default")]
    pub modes: u8,
    /// DXF 73: the field's length.
    #[serde(default, skip_serializing_if = "is_default")]
    pub field_length: u16,
    /// DXF 280 (the second): its place in the block is locked.
    #[serde(default, skip_serializing_if = "is_default")]
    pub lock_position: bool,
}

impl AttDef {
    /// Its box: the tag's letters, as a block shows it.
    pub(crate) fn outline(&self) -> Outline {
        self.outline_in(None)
    }

    /// Its box in its style's font (mitcad#5015).
    pub(crate) fn outline_in(&self, face: Option<&TextFace>) -> Outline {
        let shown = Text {
            text: self.tag.clone(),
            ..self.text.clone()
        };
        text_box(&shown, face)
    }
}

// --- SOLID and TRACE ---------------------------------------------------------------

/// A filled triangle or quadrilateral (`SOLID`), or a trace (`TRACE`).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Solid {
    /// DXF 10, 11, 12 and 13, in DXF's order: the area is drawn 10, 11,
    /// 13, 12; a triangle's 13 is its 12.
    pub corners: [P2; 4],
    /// DXF 39.
    #[serde(default, skip_serializing_if = "is_default")]
    pub thickness: f64,
}

impl Solid {
    pub(crate) fn outline(&self) -> Outline {
        let [a, b, c, d] = self.corners;
        Outline::Polygon(vec![a, b, d, c])
    }
}

// --- IMAGE -------------------------------------------------------------------------

/// A raster image: a grid of pixels placed by two vectors, its file
/// named by its image definition ([`crate::styles::ImageDef`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Image {
    /// DXF 10: the outer corner of its first pixel.
    pub at: P2,
    /// DXF 11: one pixel along a row.
    pub u: P2,
    /// DXF 12: one pixel up a column.
    pub v: P2,
    /// DXF 13: its size in pixels.
    pub size: [f64; 2],
    /// DXF 340: its image definition's entry (`Tables::image_defs`).
    pub definition: Handle,
    /// DXF 360: the definition's reactor (a raw object).
    #[serde(default, skip_serializing_if = "no_handle")]
    pub reactor: Handle,
    /// DXF 70: 1 shown, 2 shown when not aligned with the screen, 4
    /// clipped, 8 transparent.
    #[serde(default, skip_serializing_if = "is_default")]
    pub display: u16,
    /// DXF 280.
    #[serde(default, skip_serializing_if = "is_default")]
    pub clipping: bool,
    /// DXF 281.
    #[serde(default = "fifty", skip_serializing_if = "is_fifty")]
    pub brightness: u8,
    /// DXF 282.
    #[serde(default = "fifty", skip_serializing_if = "is_fifty")]
    pub contrast: u8,
    /// DXF 283.
    #[serde(default, skip_serializing_if = "is_default")]
    pub fade: u8,
    /// DXF 71: the clip boundary is 1 a rectangle, 2 a polygon.
    #[serde(default = "one_u8", skip_serializing_if = "is_one_u8")]
    pub clip_type: u8,
    /// DXF 14: the clip boundary's vertices, in pixels.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip: Vec<P2>,
    /// DXF 290: the clip boundary keeps what is outside it.
    #[serde(default, skip_serializing_if = "is_default")]
    pub clip_inverted: bool,
}

impl Image {
    pub(crate) fn outline(&self) -> Outline {
        let w = scale(self.u, self.size[0]);
        let h = scale(self.v, self.size[1]);
        let corners = vec![
            self.at,
            add(self.at, w),
            add(add(self.at, w), h),
            add(self.at, h),
        ];
        if corners
            .iter()
            .any(|p| !(p[0].is_finite() && p[1].is_finite()))
        {
            return Outline::Nothing;
        }
        Outline::Polygon(corners)
    }
}

// --- MLINE -------------------------------------------------------------------------

/// A multiline: parallel lines along a chain of vertices, by its style
/// ([`crate::styles::MLineStyle`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MLine {
    /// DXF 340: its style's entry (`Tables::mline_styles`).
    pub style: Handle,
    /// DXF 40: the factor of the style's offsets.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
    /// DXF 70: 0 top, 1 zero, 2 bottom.
    #[serde(default, skip_serializing_if = "is_default")]
    pub justification: u8,
    /// DXF 71: 2 closed, 4 no start caps, 8 no end caps (1, it has
    /// vertices, follows from them).
    #[serde(default, skip_serializing_if = "is_default")]
    pub flags: u8,
    /// DXF 10: its start point.
    pub start: P2,
    /// DXF 11 and the groups after each.
    pub vertices: Vec<MLineVertex>,
}

/// A vertex of a multiline.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MLineVertex {
    /// DXF 11.
    pub at: P2,
    /// DXF 12: the direction of the segment from it.
    pub direction: P2,
    /// DXF 13: the direction of the miter at it.
    pub miter: P2,
    /// DXF 74 and 75 and their lists: each element's parameters here.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub elements: Vec<MLineParams>,
}

/// An element's parameters at a vertex.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MLineParams {
    /// DXF 41: the distance along the miter to the element, then where
    /// along the segment it is broken.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub params: Vec<f64>,
    /// DXF 42: the fill's parameters.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fill: Vec<f64>,
}

impl MLine {
    /// Whether it closes back to its first vertex.
    pub fn closed(&self) -> bool {
        self.flags & 2 != 0
    }

    /// Each element's line: the vertices moved along their miters by the
    /// element's first parameter; the vertices themselves when it has no
    /// elements.
    pub(crate) fn outline(&self) -> Outline {
        let count = self
            .vertices
            .iter()
            .map(|v| v.elements.len())
            .max()
            .unwrap_or(0);
        let mut curves: Vec<Curve2> = Vec::new();
        if count == 0 {
            let points: Vec<P2> = self.vertices.iter().map(|v| v.at).collect();
            curves.extend(chain(&points, self.closed()));
        }
        for element in 0..count {
            let points: Vec<P2> = self
                .vertices
                .iter()
                .map(|v| {
                    let offset = v
                        .elements
                        .get(element)
                        .and_then(|e| e.params.first())
                        .copied()
                        .unwrap_or(0.0);
                    add(v.at, scale(v.miter, offset))
                })
                .collect();
            curves.extend(chain(&points, self.closed()));
        }
        if curves.is_empty() {
            return match self.vertices.first() {
                Some(v) => Outline::Point(v.at),
                None => Outline::Nothing,
            };
        }
        Outline::Curves {
            curves,
            half_width: 0.0,
            bands: Vec::new(),
        }
    }
}

// --- REGION ------------------------------------------------------------------------

/// A region: an area bounded by closed loops of curves, held in a file as
/// a solid modeller's body (mitcad#5218, [`crate::region`]). Its loops are
/// read from the body when the file is read (and when a saved form that
/// has only the body is loaded); a body MitCad cannot read leaves it
/// without loops, drawn as nothing and kept as the file has it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(from = "RegionForm")]
pub struct Region {
    /// Its groups after its common properties: the modeller's version
    /// (70) and the body's data (1 and 3, or what a newer file holds), as
    /// the file has them. Empty for a region made or changed in MitCad,
    /// whose body the writer makes from its loops.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub body: Vec<RawGroup>,
    /// Not DXF's: its boundary loops, each with the area on its left (an
    /// outer loop counter-clockwise, a hole clockwise). Empty when its
    /// body was not read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub loops: Vec<RegionLoop>,
    /// The body's binary form as a newer file (R2013 on) keeps it in its
    /// data storage section (mitcad#5251), written back there with the
    /// region; saved as hexadecimal text. Empty for a region of an older
    /// file and one made or changed in MitCad.
    #[serde(
        default,
        skip_serializing_if = "Vec::is_empty",
        serialize_with = "stored_hex::serialize"
    )]
    pub stored: Vec<u8>,
}

/// A region's stored binary body as hexadecimal text in the saved form.
mod stored_hex {
    use serde::{Deserialize, Deserializer, Serializer};

    pub fn serialize<S: Serializer>(bytes: &[u8], s: S) -> Result<S::Ok, S::Error> {
        let mut text = String::with_capacity(bytes.len() * 2);
        for b in bytes {
            text.push_str(&format!("{b:02X}"));
        }
        s.serialize_str(&text)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<u8>, D::Error> {
        let text = String::deserialize(d)?;
        crate::region::sat::hex_bytes(&text)
            .ok_or_else(|| serde::de::Error::custom("a region's stored body is not hexadecimal"))
    }
}

/// A closed loop of a region's boundary: its edges end to end, as a
/// hatch's edges are kept.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct RegionLoop {
    pub edges: Vec<HatchEdge>,
}

/// A region as saved: the loops read from its body when only the body was
/// saved (before mitcad#5218).
#[derive(Deserialize)]
struct RegionForm {
    #[serde(default)]
    body: Vec<RawGroup>,
    #[serde(default)]
    loops: Vec<RegionLoop>,
    #[serde(default, deserialize_with = "stored_hex::deserialize")]
    stored: Vec<u8>,
}

impl From<RegionForm> for Region {
    fn from(form: RegionForm) -> Region {
        let loops = if !form.loops.is_empty() {
            form.loops
        } else {
            let mut loops = crate::region::sat::loops_of_body(&form.body);
            if loops.is_empty() && !form.stored.is_empty() {
                loops = crate::region::sat::loops_of_binary(&form.stored);
            }
            loops
        };
        Region {
            body: form.body,
            loops,
            stored: form.stored,
        }
    }
}

impl Region {
    /// A region of loops made in MitCad: its body is written from them.
    pub fn of_loops(loops: Vec<RegionLoop>) -> Region {
        Region {
            body: Vec::new(),
            loops,
            stored: Vec::new(),
        }
    }

    /// A region read from a file's groups: its loops from the body when
    /// MitCad reads it.
    pub fn of_body(body: Vec<RawGroup>) -> Region {
        let loops = crate::region::sat::loops_of_body(&body);
        Region {
            body,
            loops,
            stored: Vec::new(),
        }
    }

    /// A region read from a file: its loops from the text its groups hold,
    /// else from the binary form a newer file keeps in its data storage
    /// section (`stored`), which it keeps to be written back
    /// (mitcad#5251).
    pub fn of_file(body: Vec<RawGroup>, stored: Option<&[u8]>) -> Region {
        let mut loops = crate::region::sat::loops_of_body(&body);
        if loops.is_empty()
            && let Some(data) = stored
        {
            loops = crate::region::sat::loops_of_binary(data);
        }
        Region {
            body,
            loops,
            stored: stored.map(<[u8]>::to_vec).unwrap_or_default(),
        }
    }

    /// The curves of its loops.
    pub fn curves(&self) -> Vec<Curve2> {
        self.loops
            .iter()
            .flat_map(|l| l.edges.iter())
            .filter_map(crate::outline::edge_curve)
            .collect()
    }

    /// What it takes on the plane: its loops' curves; nothing when its
    /// body was not read.
    pub fn outline(&self) -> Outline {
        let curves = self.curves();
        if curves.is_empty() {
            return Outline::Nothing;
        }
        Outline::Curves {
            curves,
            half_width: 0.0,
            bands: Vec::new(),
        }
    }
}

// --- TOLERANCE ---------------------------------------------------------------------

/// A geometric tolerance: feature control frames.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Tolerance {
    /// DXF 10.
    pub at: P2,
    /// DXF 1: the frames with their codes (`%%v` between boxes, `^J` a
    /// new frame below).
    pub text: String,
    /// DXF 11: the direction of its x axis.
    #[serde(default = "x_axis", skip_serializing_if = "is_x_axis")]
    pub direction: P2,
    /// DXF 3: its dimension style's entry.
    pub style: Handle,
    /// Not DXF's: the rectangle it takes, worked out from its dimension
    /// style's text height when it is added
    /// ([`crate::Tables::tolerance_extent`]); None until then, when it is
    /// found at its point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extent: Option<Rect>,
}

impl Tolerance {
    pub(crate) fn outline(&self) -> Outline {
        match self.extent {
            Some(r) => Outline::Polygon(r.corners().to_vec()),
            None => Outline::Point(self.at),
        }
    }
}

// --- ARC_DIMENSION -----------------------------------------------------------------

/// An arc length dimension: a dimension's groups (its 13 and 14 the
/// arc's ends, 15 its centre, 16 and 17 the leader's points) and the
/// arc's.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArcDimension {
    #[serde(flatten)]
    pub dimension: Dimension,
    /// DXF 40 (of `AcDbArcDimension`): the arc's start angle, radians.
    pub start_angle: f64,
    /// DXF 41.
    pub end_angle: f64,
    /// DXF 70 (of `AcDbArcDimension`): it measures a part of the arc.
    #[serde(default, skip_serializing_if = "is_default")]
    pub partial: bool,
    /// DXF 71: it has a leader.
    #[serde(default, skip_serializing_if = "is_default")]
    pub has_leader: bool,
    /// DXF 17: the leader's second point.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub p17: Option<P2>,
}

impl ArcDimension {
    pub(crate) fn outline(&self) -> Outline {
        let d = &self.dimension;
        let points = [
            Some(d.definition),
            Some(d.text_at),
            d.p13,
            d.p14,
            d.p15,
            d.p16,
            self.p17,
        ];
        match Rect::of_points(points.into_iter().flatten()) {
            Some(r) => Outline::Polygon(r.corners().to_vec()),
            None => Outline::Nothing,
        }
    }
}

// --- MULTILEADER -------------------------------------------------------------------

/// A multileader: leaders from their arrows to a landing, and what they
/// point from (a multiline text or a block), by its style
/// ([`crate::styles::MLeaderStyle`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MLeader {
    /// DXF 340: its style's entry (`Tables::mleader_styles`).
    pub style: Handle,
    /// DXF 170: 0 no lines, 1 straight lines, 2 a spline.
    #[serde(default = "one_u8", skip_serializing_if = "is_one_u8")]
    pub leader_type: u8,
    /// DXF 290: the leaders end in a landing.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub landing: bool,
    /// DXF 291: with a dogleg.
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub dogleg: bool,
    /// DXF 342: the arrows' block; None for the closed filled arrow.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub arrow: Option<Handle>,
    /// DXF 140 (of its context data): the arrows' size.
    pub arrow_size: f64,
    /// DXF 145: the gap between the landing and the content.
    #[serde(default, skip_serializing_if = "is_default")]
    pub landing_gap: f64,
    /// DXF 40 (of its context data): its overall scale.
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub scale: f64,
    /// What the leaders point from.
    pub content: MLeaderContent,
    /// DXF 302 `LEADER{`: its leaders.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub leaders: Vec<MLeaderBranch>,
    /// Its other groups as the file has them (mitcad#4744): the context
    /// data's and the annotative scaling's (mitcad#4901) among them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<RawGroup>,
}

/// What a multileader's leaders point from (DXF 172).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum MLeaderContent {
    Nothing,
    /// DXF 290 and the groups after it.
    Text {
        /// DXF 304: with its formatting codes.
        text: String,
        /// DXF 12.
        at: P2,
        /// DXF 41.
        height: f64,
        /// DXF 340 (of the context data): its text style's entry.
        style: Handle,
        /// DXF 43: the width its lines wrap at; 0 for none.
        #[serde(default, skip_serializing_if = "is_default")]
        width: f64,
        /// DXF 171: as a multiline text's attachment, 1 to 9.
        #[serde(default = "one_u8", skip_serializing_if = "is_one_u8")]
        attachment: u8,
        /// DXF 42, radians.
        #[serde(default, skip_serializing_if = "is_default")]
        rotation: f64,
    },
    /// DXF 296 and the groups after it.
    Block {
        /// DXF 341: the block's entry.
        block: Handle,
        /// DXF 15.
        at: P2,
        /// DXF 16.
        scale: [f64; 2],
        /// DXF 46, radians.
        #[serde(default, skip_serializing_if = "is_default")]
        rotation: f64,
    },
}

/// A leader of a multileader: its lines and where they land.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MLeaderBranch {
    /// DXF 10: where its lines end.
    pub landing: P2,
    /// DXF 11: the dogleg's direction from the landing.
    pub direction: P2,
    /// DXF 40.
    #[serde(default, skip_serializing_if = "is_default")]
    pub dogleg_length: f64,
    /// DXF 304 `LEADER_LINE{` and its 10s: each line's vertices from its
    /// arrow on, the landing not among them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lines: Vec<Vec<P2>>,
}

impl MLeader {
    /// Its leader lines, doglegs and the box of its text.
    pub(crate) fn outline(&self) -> Outline {
        self.outline_in(None)
    }

    /// Its leader lines, doglegs and the box of its text in its style's
    /// font and look (mitcad#5015).
    pub(crate) fn outline_in(&self, face: Option<&TextFace>) -> Outline {
        let mut curves: Vec<Curve2> = Vec::new();
        for branch in &self.leaders {
            for line in &branch.lines {
                let mut points = line.clone();
                points.push(branch.landing);
                curves.extend(chain(&points, false));
            }
            let length = norm(branch.direction);
            if self.dogleg && branch.dogleg_length > 0.0 && length > 0.0 {
                let end = add(
                    branch.landing,
                    scale(branch.direction, branch.dogleg_length / length),
                );
                curves.push(Curve2::Line {
                    a: branch.landing,
                    b: end,
                });
            }
        }
        if let MLeaderContent::Text {
            text,
            at,
            height,
            style,
            width,
            attachment,
            rotation,
        } = &self.content
        {
            let mtext = MText {
                at: *at,
                height: *height,
                width: *width,
                attachment: *attachment,
                rotation: *rotation,
                style: *style,
                text: text.clone(),
                line_spacing: 1.0,
                ..Default::default()
            };
            if let Outline::Polygon(corners) = mtext_box(&mtext, face) {
                curves.extend(edges(&corners));
            }
        }
        if let MLeaderContent::Block { at, .. } = &self.content
            && curves.is_empty()
        {
            return Outline::Point(*at);
        }
        if curves.is_empty() {
            return Outline::Nothing;
        }
        Outline::Curves {
            curves,
            half_width: 0.0,
            bands: Vec::new(),
        }
    }
}

// --- ACAD_TABLE --------------------------------------------------------------------

/// A table: rows and columns of cells, by its table style
/// ([`crate::styles::TableStyle`]).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableEntity {
    /// DXF 2: the block of its drawn lines and texts, when a file brought
    /// one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<Handle>,
    /// DXF 10: its top left corner.
    pub at: P2,
    /// DXF 11: the direction of its rows.
    #[serde(default = "x_axis", skip_serializing_if = "is_x_axis")]
    pub direction: P2,
    /// DXF 342: its table style's entry (`Tables::table_styles`).
    pub style: Handle,
    /// DXF 141: the rows' heights, from the top.
    pub row_heights: Vec<f64>,
    /// DXF 142: the columns' widths.
    pub column_widths: Vec<f64>,
    /// The cells, row by row (DXF 171 and the groups after it).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub cells: Vec<TableCell>,
    /// Its other groups as the file has them (mitcad#4744): borders,
    /// overrides and the table content's data among them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<RawGroup>,
}

/// A cell of a table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TableCell {
    /// DXF 171: 1 a text, 2 a block.
    #[serde(default = "one_u8", skip_serializing_if = "is_one_u8")]
    pub kind: u8,
    /// DXF 1 (and 2 for its continuation).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// DXF 175 and 176: the columns and rows it spans.
    #[serde(default = "one_span", skip_serializing_if = "is_one_span")]
    pub span: [u32; 2],
    /// DXF 173: merged into another cell.
    #[serde(default, skip_serializing_if = "is_default")]
    pub merged: bool,
    /// DXF 340: a block cell's block.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub block: Option<Handle>,
    /// DXF 145, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: f64,
}

impl TableEntity {
    pub(crate) fn outline(&self) -> Outline {
        let width: f64 = self.column_widths.iter().sum();
        let height: f64 = self.row_heights.iter().sum();
        if !(width.is_finite() && height.is_finite()) || width <= 0.0 || height <= 0.0 {
            return Outline::Point(self.at);
        }
        let rotation = self.direction[1].atan2(self.direction[0]);
        Outline::Polygon(turned_box(self.at, [0.0, -height], width, height, rotation))
    }
}

// --- VIEWPORT ----------------------------------------------------------------------

/// A sheet's viewport (paper space only): a window on the sheet that
/// shows the model space at a scale.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Viewport {
    /// DXF 10: its middle on the sheet.
    pub center: P2,
    /// DXF 40.
    pub width: f64,
    /// DXF 41.
    pub height: f64,
    /// DXF 69: its number (1 is the sheet's own view).
    pub id: u32,
    /// DXF 68: 0 off; else its place in the stack, from 1.
    #[serde(default, skip_serializing_if = "is_default")]
    pub status: i16,
    /// DXF 12: the point at its middle, in the view's coordinates from
    /// `view_target` (`dxf::viewport_middle` gives the model space's).
    pub view_center: P2,
    /// DXF 45: how much of the model space its height shows.
    pub view_height: f64,
    /// DXF 51, radians.
    #[serde(default, skip_serializing_if = "is_default")]
    pub twist: f64,
    /// DXF 16: the direction it looks from (0, 0, 1 from above).
    #[serde(default = "z_axis", skip_serializing_if = "is_z_axis")]
    pub view_direction: [f64; 3],
    /// DXF 17: the model space point it looks at, from which `view_center`
    /// is measured.
    #[serde(default, skip_serializing_if = "is_default")]
    pub view_target: [f64; 3],
    /// DXF 90: its status bits (16384 locked, 65536 clipped by an entity,
    /// …).
    #[serde(default, skip_serializing_if = "is_default")]
    pub flags: u32,
    /// DXF 331: the layers frozen in it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub frozen_layers: Vec<Handle>,
    /// DXF 340: the entity that clips it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub clip: Option<Handle>,
    /// Its other groups (snap, grid, its coordinate system, render and
    /// shade settings), as the file has them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub extra: Vec<RawGroup>,
}

impl Viewport {
    /// The model space's millimetres per sheet millimetre it shows; None
    /// when it shows nothing.
    pub fn scale(&self) -> Option<f64> {
        if self.height > 0.0 && self.view_height > 0.0 {
            Some(self.view_height / self.height)
        } else {
            None
        }
    }

    pub(crate) fn outline(&self) -> Outline {
        let half = [self.width / 2.0, self.height / 2.0];
        match Rect::of_points([sub(self.center, half), add(self.center, half)]) {
            Some(r) if r.is_finite() => Outline::Polygon(r.corners().to_vec()),
            _ => Outline::Nothing,
        }
    }
}

// --- PDFUNDERLAY (mitcad#5219) -------------------------------------------------------

fn unit_scale() -> [f64; 2] {
    [1.0, 1.0]
}

fn is_unit_scale(v: &[f64; 2]) -> bool {
    *v == [1.0, 1.0]
}

fn shown_flags() -> u8 {
    UNDERLAY_SHOWN
}

fn is_shown_flags(v: &u8) -> bool {
    *v == UNDERLAY_SHOWN
}

fn full_contrast() -> u8 {
    100
}

fn is_full_contrast(v: &u8) -> bool {
    *v == 100
}

/// [`PdfUnderlay::flags`]: its clip boundary clips it.
pub const UNDERLAY_CLIPPED: u8 = 1;
/// [`PdfUnderlay::flags`]: it is shown.
pub const UNDERLAY_SHOWN: u8 = 2;
/// [`PdfUnderlay::flags`]: it is drawn in the ink alone (monochrome).
pub const UNDERLAY_MONOCHROME: u8 = 4;
/// [`PdfUnderlay::flags`]: its colors are adjusted for the background.
pub const UNDERLAY_ADJUSTED: u8 = 8;
/// [`PdfUnderlay::flags`]: its clip boundary keeps what is outside it.
pub const UNDERLAY_INVERTED: u8 = 16;

/// A page of a PDF file placed in the drawing (`PDFUNDERLAY`,
/// mitcad#5219): its definition's page ([`crate::styles::PdfDef`]) drawn
/// from its point, scaled and turned. Its own coordinates are the page's
/// in millimetres over [`PdfUnderlay::unit_mm`], from the page's lower
/// left corner.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PdfUnderlay {
    /// DXF 340: its definition (`Tables::pdf_defs`).
    pub definition: Handle,
    /// DXF 10: where the page's lower left corner is placed.
    pub at: P2,
    /// DXF 41 and 42.
    #[serde(default = "unit_scale", skip_serializing_if = "is_unit_scale")]
    pub scale: [f64; 2],
    /// DXF 50: radians, counter-clockwise.
    #[serde(default, skip_serializing_if = "is_default")]
    pub rotation: f64,
    /// DXF 280: [`UNDERLAY_CLIPPED`], [`UNDERLAY_SHOWN`],
    /// [`UNDERLAY_MONOCHROME`], [`UNDERLAY_ADJUSTED`],
    /// [`UNDERLAY_INVERTED`].
    #[serde(default = "shown_flags", skip_serializing_if = "is_shown_flags")]
    pub flags: u8,
    /// DXF 281: 20 to 100.
    #[serde(default = "full_contrast", skip_serializing_if = "is_full_contrast")]
    pub contrast: u8,
    /// DXF 282: 0 to 80.
    #[serde(default, skip_serializing_if = "is_default")]
    pub fade: u8,
    /// DXF 11: its clip boundary in its own coordinates (two corners of a
    /// rectangle, or a polygon of three points or more).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub clip: Vec<P2>,
    /// The page's layers turned off in it, by name (`ulayers`): MitCad's
    /// own, kept in its extended data in a file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub layers_off: Vec<String>,
    /// Millimetres per unit of its own coordinates: the millimetres of
    /// its space's unit when it was placed (1 in a paper space).
    #[serde(
        default = "crate::entity::one",
        skip_serializing_if = "crate::entity::is_one"
    )]
    pub unit_mm: f64,
    /// The page's width and height in millimetres, from its definition
    /// when it was read ([0, 0] until then: it then shows nothing).
    #[serde(default, skip_serializing_if = "is_default")]
    pub page: [f64; 2],
}

impl PdfUnderlay {
    /// A point of its own coordinates in its space.
    pub fn place(&self, p: P2) -> P2 {
        let (s, c) = self.rotation.sin_cos();
        let x = p[0] * self.scale[0];
        let y = p[1] * self.scale[1];
        [self.at[0] + x * c - y * s, self.at[1] + x * s + y * c]
    }

    /// A point of its space in its own coordinates; None for a scale of
    /// 0.
    pub fn unplace(&self, p: P2) -> Option<P2> {
        if self.scale[0] == 0.0 || self.scale[1] == 0.0 {
            return None;
        }
        let (s, c) = self.rotation.sin_cos();
        let d = sub(p, self.at);
        let x = d[0] * c + d[1] * s;
        let y = -d[0] * s + d[1] * c;
        Some([x / self.scale[0], y / self.scale[1]])
    }

    /// The page's corners in its own coordinates; None before the page
    /// was read.
    pub fn page_corners(&self) -> Option<[P2; 4]> {
        let unit = if self.unit_mm > 0.0 {
            self.unit_mm
        } else {
            1.0
        };
        let (w, h) = (self.page[0] / unit, self.page[1] / unit);
        if !(w > 0.0 && h > 0.0 && w.is_finite() && h.is_finite()) {
            return None;
        }
        Some([[0.0, 0.0], [w, 0.0], [w, h], [0.0, h]])
    }

    /// Its clip boundary as a polygon in its own coordinates (a rectangle's
    /// four corners); None without one.
    pub fn clip_polygon(&self) -> Option<Vec<P2>> {
        clip_polygon(&self.clip)
    }

    /// Whether its clip boundary clips it.
    pub fn clipped(&self) -> bool {
        self.flags & UNDERLAY_CLIPPED != 0 && self.clip_polygon().is_some()
    }

    pub(crate) fn outline(&self) -> Outline {
        let corners: Vec<P2> = match (self.clipped(), self.flags & UNDERLAY_INVERTED != 0) {
            (true, false) => self.clip_polygon().unwrap_or_default(),
            _ => match self.page_corners() {
                Some(c) => c.to_vec(),
                None => return Outline::Nothing,
            },
        };
        let placed: Vec<P2> = corners.iter().map(|p| self.place(*p)).collect();
        if placed.len() < 3
            || placed
                .iter()
                .any(|p| !(p[0].is_finite() && p[1].is_finite()))
        {
            return Outline::Nothing;
        }
        Outline::Polygon(placed)
    }
}

/// A clip boundary as a polygon: two points are a rectangle's corners, a
/// closing point repeating the first is left out; None for fewer than two
/// points or a polygon of fewer than three.
pub fn clip_polygon(clip: &[P2]) -> Option<Vec<P2>> {
    match clip {
        [a, b] => {
            let (x0, x1) = (a[0].min(b[0]), a[0].max(b[0]));
            let (y0, y1) = (a[1].min(b[1]), a[1].max(b[1]));
            (x1 > x0 && y1 > y0).then(|| vec![[x0, y0], [x1, y0], [x1, y1], [x0, y1]])
        }
        _ => {
            let mut points = clip.to_vec();
            if points.len() > 1 && points.first() == points.last() {
                points.pop();
            }
            (points.len() >= 3).then_some(points)
        }
    }
}
