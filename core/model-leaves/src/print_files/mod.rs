// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::print_files` that lives in this crate.

pub mod filaments;
pub mod installed;
pub mod source;
pub mod user_preset;

#[allow(unused_imports)]
pub(crate) use crate::print_colour::filament_appearance;
#[allow(unused_imports)]
pub(crate) use crate::print_colour::hex_rgb;
#[allow(unused_imports)]
pub(crate) use crate::print_colour::plastic_appearance;
