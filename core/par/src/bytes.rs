// SPDX-License-Identifier: MIT
//! Little-endian values at offsets of a byte slice: None past its end.

pub fn array<const N: usize>(b: &[u8], at: usize) -> Option<[u8; N]> {
    b.get(at..at.checked_add(N)?)?.try_into().ok()
}

pub fn u16_at(b: &[u8], at: usize) -> Option<u16> {
    array(b, at).map(u16::from_le_bytes)
}

pub fn u32_at(b: &[u8], at: usize) -> Option<u32> {
    array(b, at).map(u32::from_le_bytes)
}

/// A count or length kept in four bytes.
pub fn count_at(b: &[u8], at: usize) -> Option<usize> {
    usize::try_from(u32_at(b, at)?).ok()
}

pub fn f32_at(b: &[u8], at: usize) -> Option<f32> {
    array(b, at).map(f32::from_le_bytes)
}

pub fn f64_at(b: &[u8], at: usize) -> Option<f64> {
    array(b, at).map(f64::from_le_bytes)
}

/// `N` doubles in a row, each of them finite.
pub fn f64s_at<const N: usize>(b: &[u8], at: usize) -> Option<[f64; N]> {
    let mut out = [0.0; N];
    for (i, v) in out.iter_mut().enumerate() {
        *v = f64_at(b, at.checked_add(8 * i)?).filter(|v| v.is_finite())?;
    }
    Some(out)
}

/// `units` UTF-16 code units, without the zeros at their end.
pub fn utf16_at(b: &[u8], at: usize, units: usize) -> Option<String> {
    let raw = b.get(at..at.checked_add(units.checked_mul(2)?)?)?;
    let units: Vec<u16> = raw
        .as_chunks::<2>()
        .0
        .iter()
        .map(|c| u16::from_le_bytes(*c))
        .collect();
    let text = String::from_utf16(&units).ok()?;
    Some(text.trim_end_matches('\0').to_owned())
}
