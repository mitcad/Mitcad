//! The geometry frame: SolidCraft designs are in millimetres, and the geometry commands and the
//! meshers work in them (mm-t-s-N-MPa) around a model converted from SI. An absolute amount of the
//! frame is written with its unit ([`Typed`]) and expressed in it here.

use std::sync::OnceLock;

use super::{DisplaySystem, Preset, Quantity, Typed};

/// The system the geometry and the meshers work in: millimetres, in mm-t-s-N-MPa.
pub fn geometry_frame() -> &'static DisplaySystem {
    static MM: OnceLock<DisplaySystem> = OnceLock::new();
    MM.get_or_init(|| DisplaySystem::new(Preset::MmTonneS))
}

/// A length of the geometry (millimetres) in SI.
pub fn geometry_length(mm: f64) -> f64 {
    geometry_frame().to_si(Quantity::Length, mm).unwrap_or(f64::NAN)
}

/// A point of the geometry (millimetres) in SI.
pub fn geometry_point(p: [f64; 3]) -> [f64; 3] {
    p.map(geometry_length)
}

/// A length in SI as the geometry (millimetres) has it.
pub fn to_geometry_length(m: f64) -> f64 {
    geometry_frame().express(Quantity::Length, m).unwrap_or(f64::NAN)
}

/// A point in SI as the geometry (millimetres) has it.
pub fn to_geometry_point(p: [f64; 3]) -> [f64; 3] {
    p.map(to_geometry_length)
}

/// An absolute amount of the geometry frame, written with its unit (`Typed::new(1e-9, "mm")`):
/// its value in the frame's millimetres.
pub fn geometry_amount(q: Quantity, t: Typed) -> f64 {
    t.express(q, geometry_frame()).unwrap_or(t.value)
}

/// The length the geometry frame takes for no length at all: a floor that keeps a size off zero.
pub const MIN_GEOMETRY_LENGTH: Typed = Typed::new(1e-9, "mm"); // unit-factors: a floor against a zero size, in the geometry frame's millimetres

/// [`MIN_GEOMETRY_LENGTH`] in the geometry frame.
pub fn min_geometry_length() -> f64 {
    geometry_amount(Quantity::Length, MIN_GEOMETRY_LENGTH)
}
