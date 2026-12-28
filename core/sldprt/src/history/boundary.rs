// SPDX-License-Identifier: MIT
//! Boundary features (`moNetBlend_c`, `moNetBlendCut_c`; mitcad#6547): a
//! body between curves one way (its sections) and curves crossing them.
//!
//! The record holds the curves of the first direction as a u16 count and an
//! object each (`moWireContact_c`: its class, 16 zero bytes, an f64 1, a u32
//! 0, a u32 1, a u32 of how the body leaves the curve and a u32), then points
//! of the curves that are joined to each other, then the curves of the second
//! direction likewise. How the body leaves a curve is `ffffffff` where it is
//! free, 2 where it is held to a direction. After it the object names its
//! curve's sketch as a loft's does ([`super::lofts::sketch_refs`]); a chain
//! of a sketch's curves is a group (`moCompEntGroup_c`) that lists their ids
//! *(the private corpus: five boundary features of three parts)*.
//!
//! The record keeps the curves and nothing of the surface between them. Free
//! between two sections it is the straight one a loft between them makes, so
//! that comes in, as a loft. Where curves cross the sections, more than two
//! sections follow each other, or a curve is held, the surface follows a rule
//! of the program that made it, which no byte of the file tells: such a
//! feature is told, not guessed.

use super::archive;
use super::lofts::{Loft, sketch_refs};

/// How a contact word says that the body leaves its curve freely.
const FREE: u32 = u32::MAX;
/// Held to a direction.
const HELD: u32 = 2;

/// How far after its contact a curve that is a whole sketch names it.
const SKETCH_WITHIN: usize = 200;

/// The curves' contacts in `d[from..to]`: where each one's f64 1 lies, and
/// whether the body leaves it freely.
fn contacts(d: &[u8], from: usize, to: usize) -> Vec<(usize, bool)> {
    (from..to.min(d.len()).saturating_sub(26))
        .filter_map(|p| {
            let start = archive::f64_at(d, p)? == 1.0
                && archive::u32_at(d, p + 8)? == 0
                && archive::u32_at(d, p + 12)? == 1
                && archive::u32_at(d, p + 20)? <= 1
                && archive::u16_at(d, p + 24)? >= 0x8000;
            match archive::u32_at(d, p + 16)? {
                FREE if start => Some((p, true)),
                HELD if start => Some((p, false)),
                _ => None,
            }
        })
        .collect()
}

/// The boundary feature whose record is `d[from..to]`, as the loft between
/// its two sections; `ids` are the sketches before it. An error in words for
/// one whose surface the file does not tell.
pub(crate) fn read(d: &[u8], from: usize, to: usize, ids: &[u32]) -> Result<Loft, String> {
    let to = to.min(d.len());
    let curves = contacts(d, from, to);
    let not_read = "its curves were not read";
    let &(first, _) = curves.first().ok_or(not_read)?;
    if curves.iter().any(|&(_, free)| !free) {
        return Err(
            "a curve of it is held to a direction, and the file does not keep the surface that gives: not translated"
                .to_owned(),
        );
    }
    let class = first
        .checked_sub(16)
        .filter(|&c| c >= from && d[c..first].iter().all(|&b| b == 0))
        .ok_or(not_read)?;
    let count = super::surface_ops::count_before(d, class, from)
        .map(usize::from)
        .filter(|n| (1..=curves.len()).contains(n))
        .ok_or(not_read)?;
    if curves.len() > count {
        return Err(
            "curves cross its sections, and the file keeps the curves but not the surface between them: not translated"
                .to_owned(),
        );
    }
    if count != 2 {
        return Err(
            "it runs through more than two sections, and the file keeps the sections but not the surface between them: not translated"
                .to_owned(),
        );
    }
    let sections = curves
        .iter()
        .enumerate()
        .map(|(k, &(at, _))| {
            // (Not the next curve's, where this one's is not read.)
            let next = curves.get(k + 1).map_or(to, |c| c.0);
            sketch_refs(d, at, next.min(at + SKETCH_WITHIN), ids)
                .first()
                .map(|r| r.1)
                .ok_or("a section of it is not a whole sketch read")
        })
        .collect::<Result<Vec<u32>, &str>>()?;
    if sections[0] == sections[1] {
        return Err("a section of it is not a whole sketch read".to_owned());
    }
    Ok(Loft {
        sections,
        guides: Vec::new(),
        ends: [0, 0],
        connectors: true,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A curve: its count (0 after the first), its contact and its sketch.
    fn curve(d: &mut Vec<u8>, count: u16, contact: u32, sketch: u32) {
        d.extend_from_slice(&count.to_le_bytes());
        if count > 0 && d.len() < 100 {
            d.extend_from_slice(&[0xff, 0xff, 1, 0, 15, 0]);
            d.extend_from_slice(b"moWireContact_c");
        } else {
            d.extend_from_slice(&[0x31, 0x8f]);
        }
        d.extend_from_slice(&[0; 16]);
        d.extend_from_slice(&1f64.to_le_bytes());
        for v in [0, 1, contact, 0] {
            d.extend_from_slice(&u32::to_le_bytes(v));
        }
        d.extend_from_slice(&[0x37, 0x8f, 0x39, 0x8f, 0xa3, 0x81, 2, 0, 0, 0]);
        d.extend_from_slice(&[0; 33]);
        d.extend_from_slice(&sketch.to_le_bytes());
        d.extend_from_slice(&0x6682_6a3eu32.to_le_bytes());
        d.extend_from_slice(&[0; 8]);
        d.extend_from_slice(&0x65u32.to_le_bytes());
        d.extend_from_slice(&[0; 90]);
    }

    fn read_all(d: &[u8]) -> Result<Loft, String> {
        read(d, 0, d.len(), &[9, 24, 32])
    }

    #[test]
    fn two_free_sections_are_a_loft_between_them() {
        let mut d = vec![0; 40];
        curve(&mut d, 2, FREE, 24);
        curve(&mut d, 0, FREE, 9);
        let loft = read_all(&d).expect("the boundary");
        assert_eq!(loft.sections, [24, 9]);
        assert!(loft.guides.is_empty() && loft.connectors);
    }

    #[test]
    fn a_surface_the_file_does_not_keep_is_told() {
        let sections = |contact: u32, more: &[(u16, u32)]| {
            let mut d = vec![0; 40];
            let count = 2 + more.iter().filter(|m| m.0 == 0).count();
            curve(&mut d, count as u16, FREE, 24);
            curve(&mut d, 0, contact, 9);
            for &(count, sketch) in more {
                curve(&mut d, count, FREE, sketch);
            }
            read_all(&d).unwrap_err()
        };
        assert!(sections(HELD, &[]).contains("held to a direction"));
        assert!(sections(FREE, &[(1, 32)]).contains("cross its sections"));
        assert!(sections(FREE, &[(0, 32)]).contains("more than two sections"));
        // A section that is no sketch read, and no curve at all.
        let mut d = vec![0; 40];
        curve(&mut d, 2, FREE, 24);
        curve(&mut d, 0, FREE, 77);
        assert!(read_all(&d).unwrap_err().contains("whole sketch"));
        assert!(read_all(&[0; 300]).is_err());
    }
}
