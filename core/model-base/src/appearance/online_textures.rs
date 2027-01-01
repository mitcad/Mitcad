// SPDX-License-Identifier: MIT
//! The CC0 texture sets the library's appearances name (mitcad#4092):
//! photographed or scanned sets of Poly Haven (<https://polyhaven.com>)
//! and, where Poly Haven has none, ambientCG (<https://ambientcg.com>),
//! both under CC0 1.0. The application fetches a look's set when the look
//! is set on a body, a face or a component and the user allows texture
//! sources on the internet, keeps it in the texture cache of the machine
//! and embeds it in the design (`embed_library_texture`,
//! `document/library_textures.rs`), so the design opens with it anywhere.
//! The model only lists which set each look names (the `appearances`
//! query's `online_texture`); it never uses the network.
//!
//! This table is the one list of the sets; the user guide's table ("The
//! library's textures") shows the same rows, which a test checks.
//! Looks whose surface is plain (the gloss paints, glass, the smooth
//! plastics, filaments and resins, the emissive look) name none.

use super::Projection;

/// The resolution fetched: the maps 2048 pixels wide.
pub const RESOLUTION: &str = "2k";

/// The licence of every set (SPDX).
pub const LICENSE: &str = "CC0-1.0";

/// Where a set comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnlineSource {
    /// Poly Haven: its API lists each map's files (`/files/<asset>`).
    PolyHaven,
    /// ambientCG: a zip of the maps per resolution
    /// (`https://ambientcg.com/get?file=<asset>_2K-JPG.zip`).
    AmbientCg,
}

impl OnlineSource {
    /// The id an appearance's texture `source.id` records, the same as
    /// the application's texture source of that id.
    pub fn id(self) -> &'static str {
        match self {
            Self::PolyHaven => "polyhaven",
            Self::AmbientCg => "ambientcg",
        }
    }

    /// Its name as the user sees it.
    pub fn name(self) -> &'static str {
        match self {
            Self::PolyHaven => "Poly Haven",
            Self::AmbientCg => "ambientCG",
        }
    }
}

/// A library look's texture set on the internet.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OnlineTexture {
    /// The library appearance's id.
    pub appearance: &'static str,
    pub source: OnlineSource,
    /// The set's id at its source.
    pub asset: &'static str,
    /// One repeat of the images on the body, mm (square): the source's
    /// own size where it gives one ([`OnlineTexture::size_given`]), else
    /// one chosen for the material.
    pub size: f64,
    pub size_given: bool,
    /// The images' rotation, degrees: 90 where the grain runs along the
    /// images' height, so that the `grain` projection lays it along each
    /// part's length as the built-in woods' (whose grain runs along the
    /// width).
    pub rotation: f64,
    /// The bytes downloaded at [`RESOLUTION`] (Poly Haven: the maps
    /// taken, the height image as 16-bit PNG; ambientCG: the zip), as the
    /// sources listed them in December 2026: what the question before the first fetch names.
    pub bytes: u64,
    /// How deep the relief of the set's height image is, mm (mitcad#6169):
    /// what Print Appearance offers as its Depth, from the image's darkest
    /// to its brightest place, chosen by eye against the surface it shows.
    /// 0 for a set whose height image is flat.
    pub amount: f64,
    /// Why this set where it is not one of the material itself; empty
    /// when it is.
    pub note: &'static str,
}

impl OnlineTexture {
    /// The set's page at its source.
    pub fn url(&self) -> String {
        match self.source {
            OnlineSource::PolyHaven => format!("https://polyhaven.com/a/{}", self.asset),
            OnlineSource::AmbientCg => format!("https://ambientcg.com/view?id={}", self.asset),
        }
    }

    /// How the images are laid on the body: along the grain for the woods
    /// and panels (as the built-in woods', mitcad#2186), from the three
    /// axes for the others.
    pub fn projection(&self) -> Projection {
        if super::library_class(self.appearance) == Some(super::MaterialClass::Wood) {
            Projection::Grain
        } else {
            Projection::Box
        }
    }
}

const fn ph(
    appearance: &'static str,
    asset: &'static str,
    size: f64,
    rotation: f64,
    bytes: u64,
    amount: f64,
    note: &'static str,
) -> OnlineTexture {
    OnlineTexture {
        appearance,
        source: OnlineSource::PolyHaven,
        asset,
        size,
        size_given: true,
        rotation,
        bytes,
        amount,
        note,
    }
}

/// An ambientCG set; `size_given` when ambientCG lists its size.
#[allow(clippy::too_many_arguments)]
const fn acg(
    appearance: &'static str,
    asset: &'static str,
    size: f64,
    size_given: bool,
    rotation: f64,
    bytes: u64,
    amount: f64,
    note: &'static str,
) -> OnlineTexture {
    OnlineTexture {
        appearance,
        source: OnlineSource::AmbientCg,
        asset,
        size,
        size_given,
        rotation,
        bytes,
        amount,
        note,
    }
}

/// The sets, in the library's order of the looks.
const SETS: [OnlineTexture; 28] = [
    // The metals come from ambientCG: Poly Haven has only rusted and
    // painted metals.
    acg(
        "steel_satin",
        "Metal009",
        500.0,
        false,
        0.0,
        16_660_145,
        0.1,
        "",
    ),
    acg(
        "aluminum_anodized",
        "Metal050C",
        500.0,
        false,
        0.0,
        10_684_478,
        0.1,
        "",
    ),
    acg(
        "brass_polished",
        "Metal048A",
        500.0,
        false,
        0.0,
        6_440_847,
        0.0,
        "no brass set: a clean gold of brass's hue",
    ),
    acg(
        "copper",
        "Metal047A",
        500.0,
        false,
        0.0,
        13_373_190,
        0.1,
        "",
    ),
    acg(
        "cast_iron",
        "Metal052B",
        500.0,
        false,
        0.0,
        10_349_502,
        0.3,
        "",
    ),
    // A textured plastic: the black one, as moulded housings are.
    acg(
        "plastic_black",
        "Plastic012A",
        500.0,
        false,
        0.0,
        26_659_883,
        0.1,
        "",
    ),
    acg("rubber", "Rubber004", 750.0, true, 0.0, 30_486_130, 0.2, ""),
    ph(
        "wood_oak",
        "oak_veneer_01",
        1830.0,
        90.0,
        12_594_914,
        0.2,
        "",
    ),
    acg("chrome", "Metal049A", 500.0, false, 0.0, 7_188_932, 0.0, ""),
    acg(
        "gold_polished",
        "Metal034",
        500.0,
        false,
        0.0,
        8_750_881,
        0.05,
        "",
    ),
    acg(
        "steel_polished",
        "Metal044A",
        500.0,
        false,
        0.0,
        9_093_045,
        0.05,
        "",
    ),
    ph(
        "wood_walnut",
        "walnut_veneer",
        1800.0,
        90.0,
        14_462_647,
        0.3,
        "",
    ),
    ph(
        "wood_maple",
        "white_maple_veneer",
        1000.0,
        0.0,
        12_022_481,
        0.15,
        "",
    ),
    ph(
        "wood_beech",
        "romantic_veneer",
        1000.0,
        0.0,
        13_493_611,
        0.15,
        "no beech set: the closest pale, straight-grained veneer",
    ),
    acg(
        "wood_birch",
        "Wood090A",
        1400.0,
        true,
        0.0,
        16_878_767,
        0.2,
        "Poly Haven has no birch",
    ),
    ph(
        "wood_cedar",
        "rosewood_veneer_02",
        1000.0,
        0.0,
        13_222_610,
        0.2,
        "no cedar set: the closest reddish veneer",
    ),
    ph(
        "wood_cherry",
        "cherry_veneer",
        1000.0,
        0.0,
        12_019_731,
        0.2,
        "",
    ),
    acg(
        "wood_douglas_fir",
        "Wood048",
        800.0,
        true,
        0.0,
        24_411_318,
        0.5,
        "no Douglas fir set: a flat-sawn softwood",
    ),
    ph(
        "wood_eucalyptus",
        "okoume_veneer",
        1000.0,
        0.0,
        14_737_015,
        0.2,
        "no eucalyptus set: the closest pale reddish veneer",
    ),
    acg(
        "wood_pine",
        "Wood096",
        500.0,
        true,
        90.0,
        19_620_619,
        0.4,
        "Poly Haven's pines are stained or coated",
    ),
    ph("wood_teak", "teak_veneer", 1000.0, 0.0, 15_377_513, 0.2, ""),
    acg(
        "panel_chipboard",
        "Chipboard005",
        500.0,
        false,
        0.0,
        28_051_349,
        0.5,
        "",
    ),
    acg(
        "panel_mdf",
        "Chipboard002",
        500.0,
        false,
        0.0,
        33_374_021,
        0.3,
        "no MDF set: the finest chipboard",
    ),
    ph(
        "panel_osb",
        "oriented_strand_board",
        2510.0,
        0.0,
        21_278_380,
        1.0,
        "",
    ),
    ph("plywood_birch", "plywood", 500.0, 0.0, 20_478_621, 0.2, ""),
    ph(
        "plywood_eucalyptus",
        "okoume_veneer",
        1000.0,
        0.0,
        14_737_015,
        0.2,
        "no eucalyptus set: okoume, a plywood veneer",
    ),
    acg(
        "plywood_pine",
        "Wood096",
        500.0,
        true,
        90.0,
        19_620_619,
        0.4,
        "Poly Haven's pines are stained or coated",
    ),
    acg(
        "plywood_spruce",
        "Wood032",
        800.0,
        false,
        0.0,
        23_605_108,
        0.4,
        "no spruce set: a light softwood",
    ),
];

/// Every set, one per library look that has one.
pub fn online_textures() -> &'static [OnlineTexture] {
    &SETS
}

/// The set a library look names, if it names one.
pub fn online_texture(appearance: &str) -> Option<&'static OnlineTexture> {
    SETS.iter().find(|s| s.appearance == appearance)
}

#[cfg(test)]
mod tests {
    use super::super::{MaterialClass, library, library_appearance};
    use super::*;

    /// Every set names a library look once, an id its source could have,
    /// a positive size and download; the woods and panels lay along the
    /// grain.
    #[test]
    fn every_set_names_one_library_look() {
        let mut seen = std::collections::BTreeSet::new();
        for set in online_textures() {
            assert!(
                library_appearance(set.appearance).is_some(),
                "{}",
                set.appearance
            );
            assert!(seen.insert(set.appearance), "{} twice", set.appearance);
            assert!(
                !set.asset.is_empty()
                    && set
                        .asset
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || c == '_'),
                "{}",
                set.asset
            );
            assert!(set.size > 0.0 && set.bytes > 0, "{}", set.appearance);
            assert!((0.0..=1.0).contains(&set.amount), "{}", set.appearance);
            assert!(set.rotation == 0.0 || set.rotation == 90.0);
            let wood =
                library_appearance(set.appearance).unwrap().material_class() == MaterialClass::Wood;
            assert_eq!(set.projection() == Projection::Grain, wood);
            // A set that is not of the material itself says why.
            if set.source == OnlineSource::AmbientCg && set.appearance.starts_with("wood_") {
                assert!(!set.note.is_empty(), "{}", set.appearance);
            }
        }
        // Every wood, plywood and panel and every metal has one, but for
        // the metals' finishes, which have MitCad's own images
        // (mitcad#8222).
        for look in library() {
            if super::super::metal_finishes::is_finish(&look.id) {
                continue;
            }
            let class = look.material_class();
            if matches!(class, MaterialClass::Wood | MaterialClass::Metal) {
                assert!(online_texture(&look.id).is_some(), "{}", look.id);
            }
        }
        // The plain looks have none.
        for id in [
            "paint_red",
            "glass",
            "glass_clear",
            "plastic_white",
            "filament_red",
        ] {
            assert!(online_texture(id).is_none(), "{id}");
        }
        assert_eq!(
            online_texture("wood_walnut").unwrap().url(),
            "https://polyhaven.com/a/walnut_veneer"
        );
        assert_eq!(
            online_texture("steel_satin").unwrap().url(),
            "https://ambientcg.com/view?id=Metal009"
        );
    }

    /// The user guide's table of the sets has the same rows as this one,
    /// in the same order. The guide is one file per chapter
    /// (docs/user-guide/*.md, mitcad#5699): the table is in the chapter
    /// that marks it.
    #[test]
    fn the_user_guide_lists_the_same_sets() {
        let chapters =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/user-guide");
        let mut files: Vec<std::path::PathBuf> = std::fs::read_dir(&chapters)
            .expect("the user guide's chapters")
            .map(|entry| entry.expect("a chapter of the user guide").path())
            .filter(|path| path.extension().is_some_and(|ext| ext == "md"))
            .collect();
        files.sort();
        let text = files
            .iter()
            .map(|path| std::fs::read_to_string(path).expect("a chapter of the user guide"))
            .find(|text| text.contains("<!-- library-textures -->"))
            .expect("a chapter of the user guide marks the table of the library's textures");
        let start = text
            .find("<!-- library-textures -->")
            .expect("the user guide marks the table of the library's textures");
        let rows: Vec<Vec<String>> = text[start..]
            .lines()
            .skip_while(|line| !line.starts_with('|'))
            .take_while(|line| line.starts_with('|'))
            .skip(2)
            .map(|line| {
                line.trim_matches('|')
                    .split('|')
                    .map(|cell| cell.trim().to_owned())
                    .collect()
            })
            .collect();
        assert_eq!(rows.len(), online_textures().len());
        for (row, set) in rows.iter().zip(online_textures()) {
            let look = library_appearance(set.appearance).unwrap();
            let page = format!("[{} {}]({})", set.source.name(), set.asset, set.url());
            let size = if set.size_given {
                format!("{} mm", set.size)
            } else {
                format!("{} mm (chosen)", set.size)
            };
            let expected = [
                look.name.clone(),
                page,
                size,
                format!("{:.1} MB", set.bytes as f64 / 1_000_000.0),
                if set.amount > 0.0 {
                    format!("{} mm", set.amount)
                } else {
                    "flat".to_owned()
                },
                LICENSE.to_owned(),
                if set.note.is_empty() {
                    String::new()
                } else {
                    format!("{}{}", set.note[..1].to_uppercase(), &set.note[1..])
                },
            ];
            assert_eq!(row, &expected, "{}", set.appearance);
        }
    }
}
