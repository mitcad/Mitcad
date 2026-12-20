// SPDX-License-Identifier: MIT
//! Hatching of the 2D drafting (mitcad#4746): the pattern library and its
//! definition files ([`library`], [`pat`]), a hatch's boundary loops
//! around a picked point or of selected objects ([`boundary`]) and the
//! associative hatch that follows its boundary ([`follow`]). The hatch and
//! gradient commands are in [`crate::command`]; the renderer draws
//! hatches ([`crate::render`]).

pub mod boundary;
pub mod follow;
pub mod library;
pub mod pat;

#[cfg(test)]
mod tests;
