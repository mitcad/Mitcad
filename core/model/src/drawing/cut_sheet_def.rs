// SPDX-License-Identifier: MIT
//! Cut sheets (mitcad#853): a drawing of its own kind that collects flat
//! parts at 1:1 for cutting them out of a sheet of material (a laser, a
//! water jet, a plasma cutter). The design keeps the material's size and
//! the parts: each a body seen along the normal of one of its planar faces
//! (its largest when none is chosen), placed and turned on the sheet by
//! hand. Their outlines are worked out from the model whenever they are
//! asked for (`mitcad_model_drawing::cut_sheet`), so a cut sheet follows
//! the model; a part whose body is gone stays, marked as missing.
//!
//! A part can also be a sheet-metal body's Flat Pattern (mitcad#1980):
//! its developed blank, with its bend lines.
//!
//! A part's `place` is where the middle of its outline's box goes on the
//! sheet (millimetres from the sheet's lower left corner), and it turns
//! about that middle by `rotation` (degrees counter-clockwise), so that a
//! part that grows or shrinks stays where it was put.
//!
//! Its lengths (the material's size, its own kerf, the spacing and the
//! edge clearance it was nested with) are numbers or expressions of the
//! design's parameters (mitcad#7222, [`CamValue`]; `cam/values.rs` lists
//! them). Nesting it keeps what it was nested with ([`NestedWith`]): a
//! value or a part that is another size since marks the layout out of
//! date, and nothing moves by itself.
//!
//! **Kerf** (mitcad#7222): *From Rules* (`kerf_from_rules`), each part's
//! own Sheet Rules' kerf, or the sheet's own `kerf` for every part. A file
//! with neither (saved before) has none, as it had.

use serde::{Deserialize, Serialize};

use super::P2;
use crate::cam::CamValue;
use crate::cam::nest::{PartGrain, StockGrain};
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, FeatureUid};
use crate::topo::{FaceName, RegionKey};

/// The material's width of a new cut sheet, mm.
pub const DEFAULT_WIDTH: f64 = 600.0;
/// The material's height of a new cut sheet, mm.
pub const DEFAULT_HEIGHT: f64 = 300.0;
/// The largest side of a sheet of material, mm.
pub const MAX_SIZE: f64 = 100_000.0;
/// How many copies of a part one command adds at most.
pub const MAX_COUNT: u32 = 1000;
/// The room between nested parts and from the sheet's edges when none is
/// given, mm.
pub const DEFAULT_SPACING: f64 = 5.0;

fn is_zero(value: &f64) -> bool {
    *value == 0.0
}

fn is_false(value: &bool) -> bool {
    !*value
}

fn is_default<T: Default + PartialEq>(value: &T) -> bool {
    *value == T::default()
}

/// What a cut sheet keeps besides its drawing's name and folder.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutSheet {
    /// The material's width.
    pub width: CamValue,
    /// The material's height.
    pub height: CamValue,
    /// In the order they were added; a part added with a count is that
    /// many parts.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<CutPart>,
    /// The width the cutting beam takes away (mitcad#1939), the sheet's
    /// own for every part: the export moves each outer boundary out and
    /// each hole in by half of it. None: no compensation, unless
    /// `kerf_from_rules`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kerf: Option<CamValue>,
    /// The plasma torch's settings of its cutting program (mitcad#2553);
    /// the defaults when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cutting: Option<crate::cam::engine::sheet_cut::PlasmaSettings>,
    /// Each part's kerf is its own Sheet Rules' (mitcad#7222); `kerf` is
    /// then none.
    #[serde(default, skip_serializing_if = "is_false")]
    pub kerf_from_rules: bool,
    /// The room between the cuts of nested parts; [`DEFAULT_SPACING`] when
    /// left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<CamValue>,
    /// The room between the cuts and the sheet's edges; as `spacing` when
    /// left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edge: Option<CamValue>,
    /// Which way the material's grain runs.
    #[serde(default, skip_serializing_if = "is_default")]
    pub grain: StockGrain,
    /// The offcut the sheet is cut from in place of a rectangle: `width`
    /// and `height` are then the further sheets' its parts go on to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub offcut: Option<CutOffcut>,
    /// What its layout was nested with; none for one never nested, or
    /// nested before this was kept.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub nested: Option<NestedWith>,
    /// A saw plan (`saw_plan_def.rs`): rectangular parts cut with straight
    /// cuts, on as many sheets as they take. Its `parts` are then none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub saw: Option<super::saw_plan_def::SawPlan>,
}

impl Default for CutSheet {
    fn default() -> Self {
        Self {
            width: DEFAULT_WIDTH.into(),
            height: DEFAULT_HEIGHT.into(),
            parts: Vec::new(),
            kerf: None,
            cutting: None,
            kerf_from_rules: false,
            spacing: None,
            edge: None,
            grain: StockGrain::default(),
            offcut: None,
            nested: None,
            saw: None,
        }
    }
}

/// An offcut a cut sheet is cut from (mitcad#7222): a closed sketch profile
/// without holes, as Nest Parts' (`cam::nest::NestStock::Offcut`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutOffcut {
    pub sketch: FeatureUid,
    pub region: RegionKey,
}

/// What a cut sheet's layout was nested with (mitcad#7222), mm.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NestedWith {
    /// The material's box: the sheet's size, or the offcut's.
    pub size: [f64; 2],
    pub spacing: f64,
    pub edge: f64,
    /// Each part nested.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parts: Vec<NestedPart>,
}

/// A part as it was nested: its outline's box before it is turned, and its
/// kerf, mm.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NestedPart {
    pub id: u32,
    pub size: [f64; 2],
    #[serde(default, skip_serializing_if = "is_zero")]
    pub kerf: f64,
}

/// One part on a cut sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutPart {
    /// Unique on the cut sheet, from 1 (the `view` of the drawing
    /// commands).
    pub id: u32,
    pub body: BodyUid,
    /// The occurrence that places the body (a path from the drawing's
    /// component); wherever it is shown when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub occurrence: Option<OccurrencePath>,
    /// The planar face it is seen along (from outside the body); its
    /// largest planar face when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceName>,
    /// Where the middle of its outline's box lies on the sheet, mm.
    pub place: P2,
    /// How far it is turned about that middle, degrees counter-clockwise.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub rotation: f64,
    /// The body's Flat Pattern (mitcad#1980): its developed blank from the
    /// body's own Flat Pattern settings and side, its outline as cut edges
    /// and its bend lines, instead of a face's silhouette (`face` is then
    /// unused).
    #[serde(default, skip_serializing_if = "is_false")]
    pub flat: bool,
    /// Sketches whose curves are marked on the part (mitcad#1939): engraved
    /// or scored, laid on it along the face it is seen along (on a Flat
    /// Pattern part, in its developed panel's plane).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<CutMark>,
    /// Its grain (mitcad#7222), as a part of a nest has it: a BUILD panel's
    /// own when left out, else free to turn.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<PartGrain>,
    /// The body's coped end (mitcad#7286): its outside unrolled, a template
    /// to wrap round the tube, instead of a face's silhouette (`face` is
    /// then unused).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub coped: Option<crate::features::end_cap::CapEnd>,
}

/// What a mark does to the part's surface (mitcad#1939).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MarkKind {
    /// Burned into the surface (text, a logo, a picture's lines).
    Engrave,
    /// Cut part of the way through (a fold or tear line).
    Score,
    /// Cut through: a kerf bend's slits on a Flat Pattern part (not a
    /// mark a sketch gives).
    Cut,
}

/// A sketch whose curves mark a part (mitcad#1939).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CutMark {
    pub sketch: crate::ids::FeatureUid,
    pub kind: MarkKind,
}

impl CutSheet {
    pub fn part(&self, id: u32) -> Option<&CutPart> {
        self.parts.iter().find(|p| p.id == id)
    }

    pub fn part_mut(&mut self, id: u32) -> Option<&mut CutPart> {
        self.parts.iter_mut().find(|p| p.id == id)
    }

    /// The id the next part takes.
    pub fn next_part_id(&self) -> u32 {
        self.parts.iter().map(|p| p.id).max().unwrap_or(0) + 1
    }

    /// Why the cut sheet cannot be kept, if it cannot (not its geometry).
    pub fn check(&self) -> Result<(), String> {
        // An expression's length is the parameters': the commands check it.
        if let (CamValue::Number(width), CamValue::Number(height)) = (&self.width, &self.height) {
            check_size(*width, *height)?;
        }
        if self.kerf_from_rules && self.kerf.is_some() {
            return Err("a cut sheet's kerf is its own or its parts' rules', not both".to_owned());
        }
        if let Some(saw) = &self.saw {
            if !self.parts.is_empty() {
                return Err("a saw plan lays its components out itself".to_owned());
            }
            saw.check()?;
        }
        let mut ids: Vec<u32> = Vec::with_capacity(self.parts.len());
        for part in &self.parts {
            if part.id == 0 {
                return Err("a cut sheet's parts are numbered from 1".to_owned());
            }
            if ids.contains(&part.id) {
                return Err(format!("part {} is listed more than once", part.id));
            }
            ids.push(part.id);
            if !(part.place[0].is_finite() && part.place[1].is_finite()) {
                return Err(format!("part {} has no place on the sheet", part.id));
            }
            if !part.rotation.is_finite() {
                return Err(format!("part {} is turned by no number", part.id));
            }
        }
        Ok(())
    }
}

/// Whether a sheet of material of this size can be kept.
pub fn check_size(width: f64, height: f64) -> Result<(), String> {
    let fine = |v: f64| v.is_finite() && v > 0.0 && v <= MAX_SIZE;
    if fine(width) && fine(height) {
        Ok(())
    } else {
        Err(format!(
            "a cut sheet's material is more than 0 and at most {MAX_SIZE} mm each way, not {width} × {height}"
        ))
    }
}

/// An angle in degrees brought into (-180, 180].
pub fn normalized_degrees(degrees: f64) -> f64 {
    let mut d = degrees.rem_euclid(360.0);
    if d > 180.0 {
        d -= 360.0;
    }
    // Whole turns written exactly (a quarter turn stays 90, not 89.99…).
    let rounded = d.round();
    if (d - rounded).abs() < 1e-9 {
        rounded + 0.0
    } else {
        d
    }
}
