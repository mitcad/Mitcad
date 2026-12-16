// SPDX-License-Identifier: MIT
//! Slicers' per-triangle painting (mitcad#4406): the state a slicer paints
//! on a triangle of a mesh object (a support enforcer or blocker, a
//! filament), written as an attribute of the `<triangle>`, one per
//! painting: the Bambu Studio family (Bambu Studio, OrcaSlicer, QIDI
//! Studio) reads `paint_supports` and `paint_color`, PrusaSlicer
//! `slic3rpe:custom_supports` and `slic3rpe:mmu_segmentation`.
//!
//! The value is the slicers' triangle-selector serialization of the
//! triangle: a stream of bits, the triangle's own first, then (for a
//! triangle split into smaller ones) its children's. A whole triangle in
//! one state is 2 bits of how many sides are split (0), then for a state
//! below 3 its 2 bits, else `11` and 4 bits of the state less 3. The bits
//! go into hexadecimal digits four at a time, the first bit the lowest of
//! its digit, each digit written before the ones of the bits before it: a
//! whole enforcer (state 1) is `4`, a blocker (state 2) `8`, filament 3
//! `0C`, filament 4 `1C`.
//!
//! What was read (the slicers' public sources):
//!
//! - PrusaSlicer 2.9.2, `src/libslic3r/TriangleSelector.cpp`
//!   (`TriangleSelector::serialize`: the bits of a leaf and of a split
//!   triangle), `src/libslic3r/Model.cpp`
//!   (`FacetsAnnotation::get_triangle_as_string` and
//!   `set_triangle_from_string`: the bits into hexadecimal digits and back)
//!   and `src/libslic3r/Format/3mf.cpp` (`CUSTOM_SUPPORTS_ATTR`
//!   `slic3rpe:custom_supports` written on each painted `<triangle>`, the
//!   model's `xmlns:slic3rpe="http://schemas.slic3r.org/3mf/2017/06"`);
//!   the same serialization is in PrusaSlicer's current sources
//!   (`src/slic3r-biz-algorithms/src/Slic3r/Biz/Algorithms/TriangleSelector.cpp`,
//!   `TriangleStateType`: `NONE` 0, `ENFORCER` 1, `BLOCKER` 2);
//! - Bambu Studio, `src/libslic3r/Format/bbs_3mf.cpp` (`CUSTOM_SUPPORTS_ATTR`
//!   `paint_supports`, `MMU_SEGMENTATION_ATTR` `paint_color`, read from
//!   every `<triangle>` of a model part), `src/libslic3r/TriangleSelector.cpp`
//!   and `src/libslic3r/Model.cpp` (the same serialization), and
//!   `src/libslic3r/Model.hpp` (`EnforcerBlockerType`: `NONE` 0, `ENFORCER`
//!   1, `BLOCKER` 2).
//!
//! The 3MF writer writes any painting a mesh carries ([`crate::Mesh::triangle_paint`]),
//! the reader reads back those named here.

/// The Bambu Studio family's support painting of a triangle.
pub const BAMBU_SUPPORTS: &str = "paint_supports";
/// The Bambu Studio family's colour (filament) painting of a triangle.
pub const BAMBU_COLORS: &str = "paint_color";
/// PrusaSlicer's support painting of a triangle.
pub const PRUSA_SUPPORTS: &str = "slic3rpe:custom_supports";
/// PrusaSlicer's colour (filament) painting of a triangle.
pub const PRUSA_COLORS: &str = "slic3rpe:mmu_segmentation";
/// The namespace of PrusaSlicer's `slic3rpe:` prefix.
pub const SLIC3RPE_NAMESPACE: &str = "http://schemas.slic3r.org/3mf/2017/06";

/// The paintings [`crate::read`] reads: (namespace, local name, the name as
/// [`crate::TrianglePaint::attribute`] gives it).
pub(crate) const READ: [(Option<&str>, &str, &str); 4] = [
    (None, BAMBU_SUPPORTS, BAMBU_SUPPORTS),
    (None, BAMBU_COLORS, BAMBU_COLORS),
    (Some(SLIC3RPE_NAMESPACE), "custom_supports", PRUSA_SUPPORTS),
    (Some(SLIC3RPE_NAMESPACE), "mmu_segmentation", PRUSA_COLORS),
];

/// A support enforcer's state.
pub const ENFORCER: u8 = 1;
/// A support blocker's state.
pub const BLOCKER: u8 = 2;
/// The highest state [`whole_triangle`] writes: filament 16 (the state is
/// the filament's number from 1).
pub const MAX_STATE: u8 = 16;

/// The value of a whole triangle painted in `state` (1 to
/// [`MAX_STATE`]): `4` for an enforcer, `8` for a blocker. None for state
/// 0 (not painted: no attribute) and above [`MAX_STATE`].
pub fn whole_triangle(state: u8) -> Option<String> {
    if state == 0 || state > MAX_STATE {
        return None;
    }
    // Not split: 2 bits of 0 split sides.
    let mut bits = vec![false, false];
    if state < 3 {
        bits.extend([state & 1 != 0, state & 2 != 0]);
    } else {
        let extra = state - 3;
        bits.extend([true, true]);
        bits.extend((0..4).map(|i| extra & (1 << i) != 0));
    }
    Some(digits(&bits))
}

/// The state of a whole triangle's value ([`whole_triangle`]'s inverse);
/// None for a triangle split into smaller ones, a value that is not the
/// serialization of one, or an empty one.
pub fn whole_triangle_state(value: &str) -> Option<u8> {
    let bits = bits(value)?;
    let split = u8::from(bits[0]) | (u8::from(bits[1]) << 1);
    if split != 0 {
        return None;
    }
    let state = u8::from(bits[2]) | (u8::from(bits[3]) << 1);
    if state < 3 {
        // The rest of the last digit is padding.
        return (bits.len() == 4 && state != 0).then_some(state);
    }
    if bits.len() != 8 {
        return None;
    }
    let extra = (0..4).fold(0u8, |e, i| e | (u8::from(bits[4 + i]) << i));
    // 14 and 15 lead to longer forms of higher states.
    (extra < 14).then_some(extra + 3)
}

/// The bits as the slicers write them: four to a hexadecimal digit, the
/// first the lowest, each digit before those of the bits before it.
fn digits(bits: &[bool]) -> String {
    let mut out = String::with_capacity(bits.len().div_ceil(4));
    for nibble in bits.chunks(4) {
        let code = nibble
            .iter()
            .enumerate()
            .fold(0u32, |c, (i, &bit)| c | (u32::from(bit) << i));
        let digit = char::from_digit(code, 16)
            .expect("a nibble")
            .to_ascii_uppercase();
        out.insert(0, digit);
    }
    out
}

/// The bits of a value ([`digits`]' inverse); None for an empty value or
/// a character that is no hexadecimal digit.
fn bits(value: &str) -> Option<Vec<bool>> {
    if value.is_empty() {
        return None;
    }
    let mut out = Vec::with_capacity(value.len() * 4);
    for c in value.chars().rev() {
        let code = c.to_digit(16)?;
        out.extend((0..4).map(|i| code & (1 << i) != 0));
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_whole_enforcer_is_4_and_a_blocker_8() {
        assert_eq!(whole_triangle(ENFORCER).as_deref(), Some("4"));
        assert_eq!(whole_triangle(BLOCKER).as_deref(), Some("8"));
        assert_eq!(whole_triangle(0), None);
        assert_eq!(whole_triangle(MAX_STATE + 1), None);
    }

    #[test]
    fn filaments_from_3_take_a_second_digit() {
        assert_eq!(whole_triangle(3).as_deref(), Some("0C"));
        assert_eq!(whole_triangle(4).as_deref(), Some("1C"));
        assert_eq!(whole_triangle(16).as_deref(), Some("DC"));
    }

    #[test]
    fn every_state_reads_back() {
        for state in 1..=MAX_STATE {
            let value = whole_triangle(state).unwrap();
            assert_eq!(whole_triangle_state(&value), Some(state), "{value}");
        }
    }

    #[test]
    fn split_and_broken_values_are_no_whole_state() {
        // One side split: 2 bits 01 first.
        assert_eq!(whole_triangle_state("1"), None);
        assert_eq!(whole_triangle_state(""), None);
        assert_eq!(whole_triangle_state("G"), None);
        assert_eq!(whole_triangle_state("0"), None);
        // Lower case digits are digits too.
        assert_eq!(whole_triangle_state("1c"), Some(4));
    }
}
