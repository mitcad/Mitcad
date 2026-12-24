// SPDX-License-Identifier: MIT
//! Airfoil sections for the flow studies (mitcad#6074, mitcad#6073): a
//! section's outline cut from a triangulation ([`cut`], [`outline`]), its
//! lift, drag and moment over every angle of attack by Reynolds number
//! ([`polar`]) from the outline by a trained model ([`trained`]) or by an
//! estimate ([`estimate`]), or from a table the user gives ([`table`]), a
//! control surface behind a hinge
//! ([`flap`], [`section`]), an outline as shape values ([`kulfan`]) and the
//! air it moves through ([`air`]). Angles are in radians, lengths of an
//! outline in chords.

pub mod air;
pub mod cut;
pub mod estimate;
pub mod flap;
pub mod kulfan;
pub mod outline;
pub mod polar;
pub mod section;
pub mod table;
pub mod trained;

pub use air::Air;
pub use outline::{Outline, SectionPlace};
pub use polar::{Curve, Polar, Reading};
pub use section::{Section, SectionData, Source};
