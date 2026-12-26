// SPDX-License-Identifier: MIT
//! What `print_files/mod.rs` of the model and this crate both use.

use mitcad_model_base::appearance::{Appearance, library_appearance};
use mitcad_print_keys as print_keys;

/// `#RRGGBB` (or `#RRGGBBAA`) as sRGB components in [0, 1].
#[doc(hidden)]
pub fn hex_rgb(text: &str) -> Option<[f64; 3]> {
    let hex = print_keys::color(text)?;
    let byte = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some([byte(1)?, byte(3)?, byte(5)?].map(|c| f64::from(c) / 255.0))
}

/// The alpha byte of `#RRGGBBAA`; None for `#RRGGBB`, which has none
/// (mitcad#6675).
fn hex_alpha(text: &str) -> Option<u8> {
    let hex = print_keys::color(text)?;
    u8::from_str_radix(hex.get(7..9)?, 16).ok()
}

/// The appearance of a filament colour as slicers write it (mitcad#6675):
/// the plastic one of `#RRGGBB` ([`plastic_appearance`]), opaque; with
/// `#RRGGBBAA` its opacity is the alpha, and the colour is written back
/// with it ([`Appearance::filament_rgba`]), `FF` too. None for a text that
/// is no colour.
pub fn filament_appearance(material: &str, name: &str, colour: &str) -> Option<Appearance> {
    let mut look = plastic_appearance(material, name, hex_rgb(colour)?);
    if let Some(alpha) = hex_alpha(colour) {
        look.opacity = f64::from(alpha) / 255.0;
        look.filament_rgba = true;
    }
    Some(look)
}

/// A plastic appearance of a colour for an imported material: the library's
/// white plastic in that colour, its id the material's.
pub fn plastic_appearance(material: &str, name: &str, color: [f64; 3]) -> Appearance {
    let mut look = library_appearance("plastic_white")
        .cloned()
        .unwrap_or_default();
    look.id = own_colour_id(material);
    look.name = format!("{name} color");
    look.base_color = color;
    look.texture = None;
    // A filament's colour: an FDM plastic's look (mitcad#1102).
    look.class = Some(crate::material::MaterialClass::FdmPlastic);
    look
}

/// The id of a material's own colour ([`plastic_appearance`]): the
/// material's id with `-` and `/` as `_`, then `_colour`
/// (`generic-tpu` → `generic_tpu_colour`).
pub fn own_colour_id(material: &str) -> String {
    format!("{}_colour", material.replace(['-', '/'], "_"))
}
