// SPDX-License-Identifier: MIT
//! A body's Infill Zones in a slicer's 3MF (mitcad#6068): each zone as the
//! slicer's modifier volume with the zone's infill density
//! ([`mitcad_3mf::modifiers`] says the formats and where they are read
//! from), put into a model and its settings files that the dialect's writer
//! has made, whether they carry a print project or the geometry alone
//! ([`super::Delivery`]).
//!
//! The zones are written in their order, and in every slicer a later volume
//! counts where two overlap: PrusaSlicer's and the Bambu family's regions
//! chain a modifier over the volumes before it (`PrintApply.cpp`,
//! `generate_print_object_regions`, and `PrintObjectSlice.cpp`), and Cura
//! goes by `infill_mesh_order`. A modifier sets the density alone: the
//! pattern, the walls and the filament stay the part's.

use std::collections::BTreeMap;
use std::fmt::Write as _;

use serde_json::json;

use super::{bambu, dialect_texts, prusa, xml_escape};
use crate::print_keys::{self, Dialect};

/// The warning of a 3MF without a slicer's settings whose bodies have
/// Infill Zones.
pub(crate) const PLAIN: &str = "the infill zones go into a slicer's 3MF as its modifier volumes: give the slicer \
                               (dialect) to write them";

/// A zone of a part of the model.
pub(crate) struct ZoneVolume {
    /// The index of its part.
    pub part: usize,
    /// Percent.
    pub density: f64,
    /// Closed, in the part's coordinates and the model's unit.
    pub mesh: mitcad_3mf::Mesh,
}

/// The slicer's key of the infill density and its text for `density`.
fn density_setting(dialect: Dialect, density: f64) -> Option<(String, String)> {
    let def = print_keys::key("fill_density")?;
    let mut warnings = Vec::new();
    dialect_texts(
        dialect,
        def,
        &json!(density),
        &BTreeMap::new(),
        &mut warnings,
    )
    .into_iter()
    .next()
    .map(|(key, text)| (key.to_owned(), text))
}

/// Puts `block` into `text` after each `end` that follows a `start`.
fn insert_after(text: &str, start: &str, end: &str, block: &str) -> String {
    let mut out = String::with_capacity(text.len() + block.len());
    let mut rest = text;
    while let Some(at) = rest.find(start) {
        let Some(stop) = rest[at..].find(end) else {
            break;
        };
        let cut = at + stop + end.len();
        out.push_str(&rest[..cut]);
        out.push_str(block);
        rest = &rest[cut..];
    }
    out.push_str(rest);
    out
}

/// Puts the zones into a slicer's model: its meshes, its settings files.
/// `slots` each part's filament slot (Cura's extruder).
pub(crate) fn write_zones(
    dialect: Dialect,
    model: &mut mitcad_3mf::Model,
    slots: &[usize],
    zones: Vec<ZoneVolume>,
) {
    let settings_file = match dialect {
        Dialect::PrusaSlicer => prusa::MODEL_SETTINGS,
        Dialect::BambuStudio | Dialect::OrcaSlicer | Dialect::QidiStudio => bambu::MODEL_SETTINGS,
        Dialect::Cura => "",
    };
    let mut settings = model
        .files
        .iter()
        .find(|(path, _)| path == settings_file)
        .and_then(|(_, data)| String::from_utf8(data.clone()).ok())
        .unwrap_or_default();
    let objects = model.objects.len();
    let parts = model.parts.len();
    for part in 0..parts {
        let mut block = String::new();
        let mut rank = 0;
        for zone in zones.iter().filter(|z| z.part == part) {
            let Some((key, text)) = density_setting(dialect, zone.density) else {
                continue;
            };
            rank += 1;
            let name = format!(
                "{} infill {} %",
                model.parts[part].name,
                print_keys::number_text(zone.density)
            );
            match dialect {
                Dialect::PrusaSlicer => {
                    let (first, last) =
                        mitcad_3mf::modifiers::join(&mut model.parts[part].mesh, &zone.mesh);
                    let _ = write!(
                        block,
                        "  <volume firstid=\"{first}\" lastid=\"{last}\">\n   \
                         <metadata type=\"volume\" key=\"name\" value=\"{}\"/>\n   \
                         <metadata type=\"volume\" key=\"modifier\" value=\"1\"/>\n   \
                         <metadata type=\"volume\" key=\"volume_type\" value=\"ParameterModifier\"/>\n   \
                         <metadata type=\"volume\" key=\"{key}\" value=\"{text}\"/>\n  </volume>\n",
                        xml_escape(&name)
                    );
                }
                Dialect::BambuStudio | Dialect::OrcaSlicer | Dialect::QidiStudio => {
                    let id = mitcad_3mf::modifier_object_id(parts, objects, model.modifiers.len());
                    let _ = write!(
                        block,
                        "    <part id=\"{id}\" subtype=\"modifier_part\">\n      \
                         <metadata key=\"name\" value=\"{}\"/>\n      \
                         <metadata key=\"{key}\" value=\"{text}\"/>\n    </part>\n",
                        xml_escape(&name)
                    );
                    model.modifiers.push(mitcad_3mf::Modifier {
                        name,
                        part,
                        mesh: zone.mesh.clone(),
                        density: zone.density,
                        metadata: Vec::new(),
                    });
                }
                Dialect::Cura => {
                    // No walls and no skin of its own, as Cura itself sets an
                    // infill mesh (`PerObjectSettingsTool.py`,
                    // `setMeshType`).
                    let metadata = [
                        (
                            "extruder_nr",
                            slots.get(part).copied().unwrap_or(0).to_string(),
                        ),
                        ("infill_mesh", "True".to_owned()),
                        ("infill_mesh_order", rank.to_string()),
                        (key.as_str(), text),
                        ("wall_thickness", "0".to_owned()),
                        ("wall_line_count", "0".to_owned()),
                        ("top_bottom_thickness", "0".to_owned()),
                        ("top_layers", "0".to_owned()),
                        ("bottom_layers", "0".to_owned()),
                    ];
                    model.modifiers.push(mitcad_3mf::Modifier {
                        name,
                        part,
                        mesh: zone.mesh.clone(),
                        density: zone.density,
                        metadata: metadata
                            .into_iter()
                            .map(|(key, value)| (format!("cura:{key}"), value))
                            .collect(),
                    });
                }
            }
        }
        if block.is_empty() {
            continue;
        }
        let id = mitcad_3mf::part_object_id(part);
        settings = match dialect {
            Dialect::PrusaSlicer => insert_after(
                &settings,
                &format!(" <object id=\"{id}\" "),
                "  </volume>\n",
                &block,
            ),
            _ => insert_after(
                &settings,
                &format!("    <part id=\"{id}\" "),
                "    </part>\n",
                &block,
            ),
        };
    }
    if let Some((_, data)) = model
        .files
        .iter_mut()
        .find(|(path, _)| path == settings_file)
    {
        *data = settings.into_bytes();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_slicers_density_is_its_own_key() {
        let one = |dialect| density_setting(dialect, 42.5).expect("a key");
        assert_eq!(
            one(Dialect::PrusaSlicer),
            ("fill_density".to_owned(), "42.5%".to_owned())
        );
        for family in [
            Dialect::BambuStudio,
            Dialect::OrcaSlicer,
            Dialect::QidiStudio,
        ] {
            assert_eq!(
                one(family),
                ("sparse_infill_density".to_owned(), "42.5%".to_owned())
            );
        }
        assert_eq!(
            one(Dialect::Cura),
            ("infill_sparse_density".to_owned(), "42.5".to_owned())
        );
    }

    #[test]
    fn a_block_goes_after_every_part_of_its_id() {
        let text = "<a id=\"2\" x>1</a>\n<a id=\"3\" x>2</a>\n<a id=\"2\" y>3</a>\n";
        assert_eq!(
            insert_after(text, "<a id=\"2\" ", "</a>\n", "+\n"),
            "<a id=\"2\" x>1</a>\n+\n<a id=\"3\" x>2</a>\n<a id=\"2\" y>3</a>\n+\n"
        );
    }
}
