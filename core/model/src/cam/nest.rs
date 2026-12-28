// SPDX-License-Identifier: MIT
//! Nests (mitcad#3362, `docs/cam.md`, "Nest Parts"): parts of the design
//! laid out on stock sheets for a CNC router, kept with the design's CAM.
//!
//! A nest has its inputs (the parts, each a body as an occurrence places
//! it with how many of it, the face it lies on and its grain; the stock,
//! rectangles of several sizes and drawn offcuts; the spacing between
//! parts and from the stock's edges; the job's thickness) and its layout,
//! worked out by the api's `nest_parts` (`model-api/src/cam_nest.rs`) and
//! kept as it is: the sheets, each with a stable id (`S01`), its stock's
//! contour and where it lies in the design, and every placed copy with its
//! source, its key (`S01-3`), its name, its cut size and its placement.
//! Reopening the design gives the same layout; nesting again replaces it.
//!
//! Each sheet has a milling setup of its own ([`super::CamSetup::nest`]):
//! its bodies are the copies on the sheet where the layout places them,
//! its stock the sheet's box as thick as the job, and an operation's face,
//! edges, sketch or point picked on a part's source machines every copy
//! of that part on the sheet (`mitcad-model-cam`'s `document/cam.rs`, `cam_nest_moves`).

use serde::{Deserialize, Serialize};

use super::CamValue;
use crate::features::OccurrencePath;
use crate::ids::{BodyUid, FeatureUid};
use crate::topo::{FaceName, RegionKey};
use crate::transform::Transform;

/// The most parts, copies and sheets a nest has.
pub const MAX_NEST_COPIES: u32 = 5000;

/// A part's grain as set on it: along its length (the longer side of its
/// outline's box), along its width, or free to turn. Left out: a BUILD
/// panel's grain (its own, else along its longer side), else free.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PartGrain {
    Length,
    Width,
    Free,
}

/// Which way a stock's grain runs: along its width (the sheet's X, the
/// default) or its height.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StockGrain {
    #[default]
    Width,
    Height,
}

impl StockGrain {
    /// The grain's direction on the sheet, degrees from its X.
    pub fn degrees(self) -> f64 {
        match self {
            StockGrain::Width => 0.0,
            StockGrain::Height => 90.0,
        }
    }

    pub fn words(self) -> &'static str {
        match self {
            StockGrain::Width => "along the width",
            StockGrain::Height => "along the height",
        }
    }
}

fn one() -> u32 {
    1
}

fn is_one(n: &u32) -> bool {
    *n == 1
}

/// A part of a nest: a body as an occurrence places it, `count` copies.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NestPart {
    pub body: BodyUid,
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    #[serde(default = "one", skip_serializing_if = "is_one")]
    pub count: u32,
    /// The planar face machined from above; its largest when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub face: Option<FaceName>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub grain: Option<PartGrain>,
}

/// A kind of stock: a rectangle of a size, as many as needed or `count`,
/// or an offcut drawn as a closed sketch profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum NestStock {
    Rectangle {
        width: CamValue,
        height: CamValue,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        count: Option<u32>,
        #[serde(default)]
        grain: StockGrain,
    },
    /// Filled before new sheets are taken.
    Offcut {
        sketch: FeatureUid,
        region: RegionKey,
        #[serde(default)]
        grain: StockGrain,
    },
}

impl NestStock {
    pub fn grain(&self) -> StockGrain {
        match self {
            NestStock::Rectangle { grain, .. } | NestStock::Offcut { grain, .. } => *grain,
        }
    }
}

/// A sheet of the layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NestSheet {
    /// `S01`, `S02`, …: the PDF's page and the setup name it.
    pub id: String,
    /// The index of its stock in the nest's.
    pub stock: usize,
    /// The stock's usable contour in the sheet's coordinates (mm).
    pub contour: Vec<[f64; 2]>,
    /// Where the sheet's (0, 0) at the stock's underside lies in the
    /// design; the sheet's X and Y are the design's.
    pub origin: [f64; 3],
}

impl NestSheet {
    /// The box of its contour, mm.
    pub fn bounds(&self) -> ([f64; 2], [f64; 2]) {
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for p in &self.contour {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        if self.contour.is_empty() {
            return ([0.0; 2], [0.0; 2]);
        }
        (lo, hi)
    }
}

/// A copy of a part placed on a sheet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NestCopy {
    /// `S01-3`: unique in the nest.
    pub key: String,
    /// The index of its part in the nest's.
    pub part: usize,
    pub body: BodyUid,
    #[serde(default, skip_serializing_if = "OccurrencePath::is_empty")]
    pub occurrence: OccurrencePath,
    /// Its source's name: the component's and the body's.
    pub name: String,
    /// The id of its sheet.
    pub sheet: String,
    /// The face machined from above.
    pub face: FaceName,
    /// Its cut size: length, width and thickness, mm.
    pub size: [f64; 3],
    /// On the sheet: the turn (degrees) and the place of its outline's
    /// point (0, 0) in the sheet's coordinates.
    pub rotation: f64,
    pub at: [f64; 2],
    /// From its body's component's coordinates to its place in the design.
    pub placement: Transform,
}

/// Why a part's copies are not placed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NestIssueKind {
    /// Thicker or thinner than the job.
    Thickness,
    /// Not of one thickness: no planar face on each side of it facing
    /// away along the machined face's normal.
    NoNominalThickness,
    /// Larger than every stock (with its grain).
    FitsNoStock,
    /// The stock it fits on has run out.
    NoStockLeft,
    /// Its body, its face or its outline cannot be worked out.
    Unreadable,
}

/// A part, or some of its copies, not on the sheets, with why in words.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NestIssue {
    pub part: usize,
    pub name: String,
    pub copies: u32,
    pub kind: NestIssueKind,
    pub message: String,
}

/// A nest's layout as worked out.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct NestLayout {
    /// The job's thickness, mm.
    pub thickness: f64,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sheets: Vec<NestSheet>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub copies: Vec<NestCopy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<NestIssue>,
    /// The nest's lengths it was worked out with (mitcad#7222), mm, in the
    /// order of [`CamNest::values`]; kept when one of them is an
    /// expression, whose length may change later.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lengths: Vec<f64>,
}

fn default_spacing() -> CamValue {
    CamValue::Number(6.0)
}

fn default_edge() -> CamValue {
    CamValue::Number(10.0)
}

/// A length as a number, none for an expression: what is checked of it
/// without the design's parameters.
fn number(value: &CamValue) -> Option<f64> {
    match value {
        CamValue::Number(number) => Some(*number),
        CamValue::Expression(_) => None,
    }
}

/// A nest: its inputs and its layout.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CamNest {
    /// Unique among the design's nests.
    pub id: u32,
    pub name: String,
    pub parts: Vec<NestPart>,
    pub stocks: Vec<NestStock>,
    /// Between parts.
    #[serde(default = "default_spacing")]
    pub spacing: CamValue,
    /// Between a part and its stock's boundary.
    #[serde(default = "default_edge")]
    pub edge: CamValue,
    /// The job's thickness; the parts' most common one when left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thickness: Option<CamValue>,
    #[serde(default)]
    pub layout: NestLayout,
    /// Fixed places of the copies (mitcad#5795: Insert Sheet Parts' Keep
    /// Layout, the parts as a drawing lays them out): when given, nothing
    /// is packed and every copy lies on one sheet of the first stock where
    /// its place puts it. Empty: the parts are nested.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub places: Vec<NestPlace>,
}

/// A copy's fixed place on the sheet (mitcad#5795): the middle of its
/// outline's box (mm, in the sheet's coordinates from the stock's lower
/// left corner) and its turn about that middle (degrees counter-clockwise),
/// as a cut sheet's part's `place` and `rotation`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NestPlace {
    /// The index of its part in the nest's.
    pub part: usize,
    pub middle: [f64; 2],
    #[serde(default)]
    pub rotation: f64,
}

impl CamNest {
    pub fn sheet(&self, id: &str) -> Option<&NestSheet> {
        self.layout.sheets.iter().find(|s| s.id == id)
    }

    /// The copies on a sheet.
    pub fn copies_on<'a>(&'a self, sheet: &'a str) -> impl Iterator<Item = &'a NestCopy> + 'a {
        self.layout.copies.iter().filter(move |c| c.sheet == sheet)
    }

    /// What is wrong with it by itself.
    pub fn check(&self) -> Result<(), String> {
        super::check_name(&self.name, "nest")?;
        if self.parts.is_empty() {
            return Err("A nest needs a component.".to_owned());
        }
        if self.stocks.is_empty() {
            return Err("A nest needs a stock sheet or an offcut.".to_owned());
        }
        let copies: u64 = self.parts.iter().map(|p| u64::from(p.count)).sum();
        if self.parts.iter().any(|p| p.count == 0) || copies > u64::from(MAX_NEST_COPIES) {
            return Err(format!(
                "A nest has 1 to {MAX_NEST_COPIES} copies of its components."
            ));
        }
        for stock in &self.stocks {
            if let NestStock::Rectangle {
                width,
                height,
                count,
                ..
            } = stock
            {
                if [width, height]
                    .into_iter()
                    .filter_map(number)
                    .any(|v| !(v.is_finite() && v > 0.0))
                {
                    return Err(
                        "A stock sheet's width and height must be more than zero.".to_owned()
                    );
                }
                if *count == Some(0) {
                    return Err("A stock sheet's count must be at least 1.".to_owned());
                }
            }
        }
        let negative = |v: &CamValue| number(v).is_some_and(|v| !(v.is_finite() && v >= 0.0));
        if negative(&self.spacing) {
            return Err("The spacing between components must not be negative.".to_owned());
        }
        if negative(&self.edge) {
            return Err("The clearance from the stock's edges must not be negative.".to_owned());
        }
        if let Some(t) = self.thickness.as_ref().and_then(number)
            && !(t.is_finite() && t > 0.0)
        {
            return Err("The job's thickness must be more than zero.".to_owned());
        }
        // Fixed places (mitcad#5795): one per copy, of a part of the nest.
        if !self.places.is_empty() {
            if self.places.iter().any(|p| {
                p.part >= self.parts.len()
                    || !(p.middle.iter().all(|v| v.is_finite()) && p.rotation.is_finite())
            }) {
                return Err(
                    "A fixed place names a component of the nest and a finite place.".to_owned(),
                );
            }
            for (i, part) in self.parts.iter().enumerate() {
                let placed = self.places.iter().filter(|p| p.part == i).count();
                if placed as u64 != u64::from(part.count) {
                    return Err(
                        "With fixed places, each copy of each component has one place.".to_owned(),
                    );
                }
            }
            if !matches!(self.stocks.first(), Some(NestStock::Rectangle { .. })) {
                return Err(
                    "With fixed places, the first stock is the rectangle sheet they lie on."
                        .to_owned(),
                );
            }
        }
        Ok(())
    }
}

/// The sheet of a nest a setup machines.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NestSheetRef {
    pub nest: u32,
    pub sheet: String,
}

/// The id of a sheet by its number from 1, as wide as the largest
/// number (at least two digits): `S01`, `S102`.
pub fn sheet_id(number: usize, total: usize) -> String {
    let width = total.to_string().len().max(2);
    format!("S{number:0width$}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sheet_ids_sort_as_numbers() {
        assert_eq!(sheet_id(1, 9), "S01");
        assert_eq!(sheet_id(57, 57), "S57");
        assert_eq!(sheet_id(7, 120), "S007");
    }

    #[test]
    fn a_nest_reads_back_as_written() {
        let nest = CamNest {
            id: 1,
            name: "Nest 1".to_owned(),
            parts: vec![NestPart {
                body: "F2.b0".parse().expect("a body"),
                occurrence: OccurrencePath::default(),
                count: 3,
                face: None,
                grain: Some(PartGrain::Length),
            }],
            stocks: vec![NestStock::Rectangle {
                width: 2440.0.into(),
                height: 1220.0.into(),
                count: None,
                grain: StockGrain::Height,
            }],
            spacing: 6.0.into(),
            edge: 10.0.into(),
            thickness: Some(18.0.into()),
            layout: NestLayout {
                thickness: 18.0,
                sheets: vec![NestSheet {
                    id: "S01".to_owned(),
                    stock: 0,
                    contour: vec![[0.0, 0.0], [2440.0, 0.0], [2440.0, 1220.0], [0.0, 1220.0]],
                    origin: [3000.0, 0.0, 0.0],
                }],
                copies: vec![NestCopy {
                    key: "S01-1".to_owned(),
                    part: 0,
                    body: "F2.b0".parse().expect("a body"),
                    occurrence: OccurrencePath::default(),
                    name: "Side".to_owned(),
                    sheet: "S01".to_owned(),
                    face: "F2:end".parse().expect("a face"),
                    size: [720.0, 560.0, 18.0],
                    rotation: 90.0,
                    at: [600.0, 16.0],
                    placement: Transform::translation([3600.0, 16.0, -100.0]),
                }],
                issues: Vec::new(),
                lengths: Vec::new(),
            },
            places: Vec::new(),
        };
        let text = serde_json::to_string(&nest).expect("written");
        // Numbers are written as before, and nothing new with them.
        assert!(text.contains("\"spacing\":6.0"), "{text}");
        assert!(!text.contains("lengths"), "{text}");
        let back: CamNest = serde_json::from_str(&text).expect("read");
        assert_eq!(back, nest);
        assert!(nest.check().is_ok());
    }

    /// The nest's lengths as expressions (mitcad#7222): listed, renamed in
    /// and read back.
    #[test]
    fn a_nest_s_lengths_take_expressions() {
        let text = r#"{"id": 1, "name": "Nest 1", "parts": [{"body": "F2.b0"}],
            "stocks": [{"kind": "rectangle", "width": "board * 2", "height": 1220}],
            "spacing": "cutter + 1 mm", "thickness": "thickness"}"#;
        let mut nest: CamNest = serde_json::from_str(text).expect("read");
        assert!(nest.check().is_ok());
        let uses = |nest: &CamNest, name: &str| {
            nest.values()
                .iter()
                .filter(|(v, _)| v.uses_parameter(name))
                .count()
        };
        // The stock's width and height, the spacing, the edge clearance and
        // the thickness.
        assert_eq!(nest.values().len(), 5);
        for name in ["board", "cutter", "thickness"] {
            assert_eq!(uses(&nest, name), 1, "{name}");
        }
        for (value, _) in nest.values_mut() {
            value.rename_parameter("thickness", "panel");
        }
        assert_eq!((uses(&nest, "thickness"), uses(&nest, "panel")), (0, 1));
        let written = serde_json::to_string(&nest).expect("written");
        assert_eq!(
            serde_json::from_str::<CamNest>(&written).expect("read"),
            nest
        );
        nest.spacing = (-1.0).into();
        assert!(nest.check().is_err());
    }

    /// Fixed places (mitcad#5795): one per copy, read back as written, on a
    /// rectangle sheet.
    #[test]
    fn fixed_places_are_one_per_copy_and_read_back() {
        let mut nest = CamNest {
            id: 0,
            name: "Nest 1".to_owned(),
            parts: vec![NestPart {
                body: "F2.b0".parse().expect("a body"),
                occurrence: OccurrencePath::default(),
                count: 2,
                face: None,
                grain: None,
            }],
            stocks: vec![NestStock::Rectangle {
                width: 1000.0.into(),
                height: 500.0.into(),
                count: Some(1),
                grain: StockGrain::Width,
            }],
            spacing: 6.0.into(),
            edge: 10.0.into(),
            thickness: None,
            layout: NestLayout::default(),
            places: vec![NestPlace {
                part: 0,
                middle: [100.0, 50.0],
                rotation: 0.0,
            }],
        };
        let refused = nest.check().expect_err("one place for two copies");
        assert!(refused.contains("each copy"), "{refused}");
        nest.places.push(NestPlace {
            part: 0,
            middle: [300.0, 50.0],
            rotation: 90.0,
        });
        assert!(nest.check().is_ok());
        let text = serde_json::to_string(&nest).expect("written");
        assert!(text.contains("\"places\""), "{text}");
        let back: CamNest = serde_json::from_str(&text).expect("read");
        assert_eq!(back, nest);
        nest.places[1].part = 3;
        assert!(nest.check().is_err());
    }
}
