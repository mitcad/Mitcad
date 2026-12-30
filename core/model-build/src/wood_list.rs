// SPDX-License-Identifier: MIT
//! Sheets in the cut list (mitcad#2604, steps 4 and 5; `reference/build.md`,
//! *Sheets in the cut list*): the BUILD panels grouped by what is cut
//! (source, row, size, thickness, grain, material and joinery), each with
//! its size as cut, the parts in its joints included (a panel grown into a
//! dado or with a tongue, `panel_joint.rs`), its grain direction (the
//! part's own, else along its longer side), its area, volume, board feet
//! and mass, and its edge banding (the banded edges, the band's length and
//! the size to cut before banding).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::cut_list::CutListCrateOps;
use crate::cut_list::MachiningItem;
use crate::parts::{has_text_options, part_number, part_option_values, typed_section};
use crate::prelude::*;
use crate::{BuildRole, MaterialMeta, SourceId};
use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;

/// Board feet in a cubic metre (a board foot is 144 cubic inches).
pub const BOARD_FEET_PER_CUBIC_METRE: f64 = 1.0 / (144.0 * 0.0254 * 0.0254 * 0.0254);

/// Which way a panel's grain runs: along its width (its design's x) or its
/// height (y).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Grain {
    Width,
    Height,
}

impl Grain {
    /// The grain a part's record names (`width`, `height`), if any.
    pub fn named(text: &str) -> Option<Grain> {
        match text.trim() {
            "width" => Some(Grain::Width),
            "height" => Some(Grain::Height),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Grain::Width => "width",
            Grain::Height => "height",
        }
    }
}

/// A group of identical panels: sizes in mm, area in m², volume in m³ and
/// board feet over the quantity, mass each in kg.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SheetRow {
    pub source: SourceId,
    pub designation: String,
    pub supplier: String,
    pub part_number: String,
    pub config: Option<String>,
    /// Its size as cut: its box along its design's x, y and z.
    pub width: f64,
    pub height: f64,
    pub thickness: f64,
    pub grain: Grain,
    /// Whether the grain is the part's own (else along its longer side).
    pub grain_set: bool,
    pub material: MaterialMeta,
    /// Its joinery: the cuts of the joints it is in (dados, rabbets,
    /// grooves, a tongue's shoulders).
    pub machining: Vec<MachiningItem>,
    pub quantity: usize,
    pub components: Vec<ComponentUid>,
    pub area: f64,
    pub volume: f64,
    pub board_feet: f64,
    pub mass: Option<f64>,
    /// Its edge banding (`build_edit`'s `edge_banding`): the banded edges
    /// and the band's thickness; None without.
    pub edge_banding: Option<crate::EdgeBanding>,
    /// The size to cut before banding: its width and height less the
    /// band's thickness for each banded edge across them; its size as cut
    /// without banding.
    pub cut_width: f64,
    pub cut_height: f64,
    /// The bands' length over the quantity, mm.
    pub banding_length: f64,
}

/// The grain a panel has: its record's, else along its longer side (the
/// width on a tie); and whether it is its own.
pub fn grain_of(record: Option<&str>, width: f64, height: f64) -> (Grain, bool) {
    match record.and_then(Grain::named) {
        Some(grain) => (grain, true),
        None if height > width + 1e-9 => (Grain::Height, false),
        None => (Grain::Width, false),
    }
}

/// The design's panels as sheet rows, and the components they are of.
pub(crate) fn sheet_rows<K: Kernel>(
    doc: &Document<K>,
    quantities: &BTreeMap<ComponentUid, usize>,
) -> (Vec<SheetRow>, Vec<ComponentUid>) {
    let params = doc.parameters();
    let round = |v: f64| format!("{v:.6}");
    let mut groups: BTreeMap<String, SheetRow> = BTreeMap::new();
    let mut cut = Vec::new();
    for info in doc.build_parts_info() {
        if info.meta.role != BuildRole::Panel {
            continue;
        }
        let (Some(source), Some(def)) = (&info.source, &info.def) else {
            continue;
        };
        let Some(bounds) = doc.part_bounds(info.component) else {
            continue;
        };
        let [width, height, thickness] = std::array::from_fn(|i| bounds.max[i] - bounds.min[i]);
        let (grain, grain_set) = grain_of(info.record.grain.as_deref(), width, height);
        let values = part_option_values(def, params);
        let config = def.config.as_deref();
        let machining = doc.part_joinery(&info);
        let material = info.meta.material.clone().unwrap_or_default();
        let banding = info.record.edge_banding.clone();
        let (cut_width, cut_height) = banding
            .as_ref()
            .map_or((width, height), |b| b.cut_size(width, height));
        let key = format!(
            "{}|{config:?}|{}|{}|{}|{}|{}|{}|{:?}|{:?}|{:?}|{:?}",
            source.id,
            round(width),
            round(height),
            round(thickness),
            grain.as_str(),
            material.species,
            material.product,
            machining
                .iter()
                .map(|m| (m.kind.clone(), m.size.map(|s| s.map(round))))
                .collect::<Vec<_>>(),
            banding
                .as_ref()
                .map(|b| (b.edges.clone(), round(b.thickness))),
            // Panels of other texts (a color, a material) are other
            // panels (mitcad#6280).
            has_text_options(source)
                .then(|| typed_section(source, config, &values, None, None))
                .flatten()
                .map(|s| s.size),
            // Panels named by another standard of their row (mitcad#7938).
            info.designation_by_standard(params)
        );
        let volume = width * height * thickness / 1e9;
        let density = info.meta.density();
        let quantity = quantities.get(&info.component).copied().unwrap_or(1).max(1);
        let row = groups.entry(key).or_insert_with(|| SheetRow {
            source: source.id,
            designation: info.designation(params).unwrap_or_default(),
            supplier: source.supplier.clone(),
            part_number: part_number(source, info.row.as_deref()),
            config: def.config.clone(),
            width,
            height,
            thickness,
            grain,
            grain_set,
            material,
            machining,
            quantity: 0,
            components: Vec::new(),
            area: 0.0,
            volume: 0.0,
            board_feet: 0.0,
            mass: density.map(|d| d * volume),
            edge_banding: banding.clone(),
            cut_width,
            cut_height,
            banding_length: 0.0,
        });
        row.quantity += quantity;
        row.components.push(info.component);
        let n = row.quantity as f64;
        row.area = row.width * row.height * n / 1e6;
        row.volume = volume * n;
        row.board_feet = row.volume * BOARD_FEET_PER_CUBIC_METRE;
        row.banding_length = row
            .edge_banding
            .as_ref()
            .map_or(0.0, |b| b.length(row.width, row.height) * n);
        cut.push(info.component);
    }
    (groups.into_values().collect(), cut)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_board_foot_is_144_cubic_inches() {
        // 1 m³ is about 423.776 board feet.
        assert!((BOARD_FEET_PER_CUBIC_METRE - 423.776).abs() < 1e-3);
    }

    #[test]
    fn the_grain_runs_along_the_longer_side_unless_set() {
        assert_eq!(grain_of(None, 800.0, 300.0), (Grain::Width, false));
        assert_eq!(grain_of(None, 300.0, 800.0), (Grain::Height, false));
        assert_eq!(grain_of(None, 300.0, 300.0), (Grain::Width, false));
        assert_eq!(
            grain_of(Some("height"), 800.0, 300.0),
            (Grain::Height, true)
        );
        assert_eq!(
            grain_of(Some("sideways"), 800.0, 300.0),
            (Grain::Width, false)
        );
    }

    /// A shelf 800 wide and 300 high banded 2 mm on its front edge (along
    /// its width) and both ends (along its height): cut 796 x 298 before
    /// banding, 800 + 2 x 300 = 1400 mm of band.
    #[test]
    fn edge_banding_gives_the_size_to_cut_and_the_bands_length() {
        let banding = crate::EdgeBanding {
            edges: vec!["width_1".into(), "height_1".into(), "height_2".into()],
            thickness: 2.0,
        };
        assert_eq!(banding.counts(), (1, 2));
        assert_eq!(banding.cut_size(800.0, 300.0), (796.0, 298.0));
        assert_eq!(banding.length(800.0, 300.0), 1400.0);
        let all = crate::EdgeBanding {
            edges: crate::EDGE_BANDING_EDGES.map(str::to_owned).to_vec(),
            thickness: 1.0,
        };
        assert_eq!(all.cut_size(800.0, 300.0), (798.0, 298.0));
        assert_eq!(all.length(800.0, 300.0), 2200.0);
    }
}
