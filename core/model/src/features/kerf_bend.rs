// SPDX-License-Identifier: MIT
//! Kerf Bend (mitcad/Mitcad#964; commands.md "Kerf Bend"): a row of
//! parallel kerfs cut into the side of a flat board that ends up inside a
//! bend, so that the board bends to a radius when the kerfs close. The
//! layout is blocklayer.com's kerf spacing calculator's ([`layout`]); the
//! board is not bent.

pub mod layout;
pub mod profile;
