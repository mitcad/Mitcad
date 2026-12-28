// SPDX-License-Identifier: MIT
//! Lofts (`moBlend_c`, `moBlendCut_c`; mitcad#6526): the sketches they run
//! through, in order, and the sketches of their guide curves.
//!
//! A loft's record holds its sections as a u32 and a u16 count, the same
//! number twice, and an object each (`moGeneralCurveRef_w`), then a u16
//! count of its guide curves and an object each (`moWireContact_c`). An
//! object names its sketch by the sketch's id (u32) and stamp (u32), eight
//! zero bytes and a u32 0x65, and ends with the f64 1, a zero byte, eight
//! `ff` and six zero bytes. After them, for each section where it was picked
//! (two u32 each, then a point each), and then an f64 1 and how the loft
//! starts and ends (two u32): 0 free, 6 by the shape of the sections, others
//! held to a direction or to the faces beside it *(the private corpus' lofts
//! of eleven parts: one to four guide curves in four of them, 6 in two of
//! the same four sections, 0 in the rest)*.
//!
//! Connectors, the points of the sections that are joined to each other
//! (`moLoftSynchRef_c`), are not read: the sections' corners are taken in
//! their order, which is told in a note.

use super::archive;

/// A loft as its record tells it: the ids of its sketches.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Loft {
    pub sections: Vec<u32>,
    pub guides: Vec<u32>,
    /// How it starts and ends.
    pub ends: [u32; 2],
    /// Whether it joins points of the sections it names.
    pub connectors: bool,
}

/// The most sections a loft is read with.
const MAX_SECTIONS: u32 = 200;

/// The first stamp a feature has: features are stamped with the time they
/// were made (seconds since 1970), the format is from 1995.
const FIRST_STAMP: u32 = 0x2f00_0000;

/// The sketches named in `d[from..to]`: where each id lies, and the id, one
/// of `ids`.
pub fn sketch_refs(d: &[u8], from: usize, to: usize, ids: &[u32]) -> Vec<(usize, u32)> {
    let to = to.min(d.len());
    (from..to.saturating_sub(20))
        .filter_map(|q| {
            let id = archive::u32_at(d, q).filter(|id| ids.contains(id))?;
            let stamp = archive::u32_at(d, q + 4)?;
            ((FIRST_STAMP..u32::MAX).contains(&stamp)
                && d[q + 8..q + 16].iter().all(|&b| b == 0)
                && archive::u32_at(d, q + 16) == Some(0x65))
            .then_some((q, id))
        })
        .collect()
}

/// Where the object that names a sketch at `q` ends.
fn object_end(d: &[u8], q: usize, to: usize) -> Option<usize> {
    let mut last = [0u8; 11];
    last[0] = 0xf0;
    last[1] = 0x3f;
    last[3..].fill(0xff);
    let to = to.min(d.len()).min(q + 400);
    archive::find(&d[..to], &last, q).map(|at| at + last.len() + 6)
}

/// The loft whose record is `d[from..to]`; `ids` are the sketches before it.
pub fn read(d: &[u8], from: usize, to: usize, ids: &[u32]) -> Result<Loft, String> {
    let to = to.min(d.len());
    let named = sketch_refs(d, from, to, ids);
    let first = named.first().ok_or("its sections are not sketches read")?.0;
    // The count of the sections before the first one: the last pair of
    // counts, followed by a class or a class's tag.
    let count = (from..first.saturating_sub(8))
        .rev()
        .find_map(|q| {
            let n = archive::u32_at(d, q).filter(|n| (2..=MAX_SECTIONS).contains(n))?;
            (archive::u16_at(d, q + 4).map(u32::from) == Some(n)
                && archive::u16_at(d, q + 6)? >= 0x8000)
                .then_some(n as usize)
        })
        .ok_or("how many sections it has was not read")?;
    let not_named = "a section of it is not a sketch read";
    let sections = named.get(..count).ok_or(not_named)?;
    // Each section's object names one sketch: they follow each other.
    let mut end = 0;
    for (k, &(at, _)) in sections.iter().enumerate() {
        // (Another object between them names one that was not read.)
        if k > 0 && (at > end + 200 || object_end(d, end, at).is_some()) {
            return Err(not_named.into());
        }
        end = object_end(d, at, to).ok_or("a section of it was not read")?;
    }
    let guides = usize::from(archive::u16_at(d, end).ok_or("its guide curves were not read")?);
    let guided = named
        .get(count..count + guides)
        .ok_or("a guide curve of it is not a sketch read")?;
    if let Some(&(at, _)) = guided.last() {
        end = object_end(d, at, to).ok_or("a guide curve of it was not read")?;
    }
    let one = 1f64.to_le_bytes();
    let ends = archive::find(&d[..to], &one, end)
        .and_then(|at| Some([archive::u32_at(d, at + 8)?, archive::u32_at(d, at + 12)?]))
        .ok_or("how it starts and ends was not read")?;
    if ends.iter().any(|e| ![0, 6].contains(e)) {
        return Err(
            "its start or end is held to a direction or to the faces beside it: not translated yet"
                .into(),
        );
    }
    let ids = |list: &[(usize, u32)]| list.iter().map(|r| r.1).collect::<Vec<_>>();
    Ok(Loft {
        sections: ids(sections),
        guides: ids(guided),
        ends,
        connectors: named.len() > count + guides,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(d: &mut Vec<u8>, sketch: u32) {
        d.extend_from_slice(&[0x8a, 0x83, 0x8c, 0x83, 0x28, 0x82, 2, 0, 0, 0]);
        d.extend_from_slice(&[0; 32]);
        d.extend_from_slice(&sketch.to_le_bytes());
        d.extend_from_slice(&0x4f91_266du32.to_le_bytes());
        d.extend_from_slice(&[0; 8]);
        d.extend_from_slice(&0x65u32.to_le_bytes());
        d.extend_from_slice(&[0; 30]);
        d.extend_from_slice(&1f64.to_le_bytes());
        d.push(0);
        d.extend_from_slice(&[0xff; 8]);
        d.extend_from_slice(&[0; 6]);
    }

    /// A loft through `sections` along `guides`, its ends as given, with a
    /// connector naming the first section again.
    fn record(sections: &[u32], guides: &[u32], ends: [u32; 2], connector: bool) -> Vec<u8> {
        let mut d = vec![0; 60];
        d.extend_from_slice(&(sections.len() as u32).to_le_bytes());
        d.extend_from_slice(&(sections.len() as u16).to_le_bytes());
        for &s in sections {
            object(&mut d, s);
        }
        d.extend_from_slice(&(guides.len() as u16).to_le_bytes());
        for &g in guides {
            // A wire contact, whose own f64 1 comes before its sketch.
            d.extend_from_slice(&[0x8f, 0x83, 0, 0, 0, 0]);
            d.extend_from_slice(&1f64.to_le_bytes());
            object(&mut d, g);
        }
        d.extend_from_slice(&[0, 0]);
        for k in 0..2 * sections.len() as u32 {
            d.extend_from_slice(&k.to_le_bytes());
        }
        for _ in sections {
            for x in [0.01f64, -0.02, 0.0] {
                d.extend_from_slice(&x.to_le_bytes());
            }
        }
        d.extend_from_slice(&[0; 30]);
        d.extend_from_slice(&[1, 0]);
        d.extend_from_slice(&1f64.to_le_bytes());
        for e in ends {
            d.extend_from_slice(&e.to_le_bytes());
        }
        d.extend_from_slice(&[0; 40]);
        if connector {
            object(&mut d, sections[0]);
        }
        d
    }

    #[test]
    fn a_loft_names_its_sections_and_its_guides() {
        let ids = [9, 24, 32, 33];
        let d = record(&[24, 9], &[33], [0, 0], false);
        assert_eq!(
            read(&d, 0, d.len(), &ids),
            Ok(Loft {
                sections: vec![24, 9],
                guides: vec![33],
                ends: [0, 0],
                connectors: false,
            })
        );
        let d = record(&[9, 32, 24], &[], [6, 6], true);
        let loft = read(&d, 0, d.len(), &ids).expect("the loft");
        assert_eq!(loft.sections, [9, 32, 24]);
        assert!(loft.guides.is_empty() && loft.connectors);
    }

    #[test]
    fn a_loft_of_what_is_not_read_is_told_so() {
        // A section or a guide curve of a sketch that was not read.
        let d = record(&[24, 9], &[33], [0, 0], false);
        assert!(read(&d, 0, d.len(), &[24, 33]).is_err());
        let e = read(&d, 0, d.len(), &[24, 9]).unwrap_err();
        assert!(e.contains("guide curve"), "{e}");
        // An end held to a direction.
        let d = record(&[24, 9], &[], [0, 1], false);
        let e = read(&d, 0, d.len(), &[24, 9]).unwrap_err();
        assert!(e.contains("start or end"), "{e}");
        assert!(read(&[0; 200], 0, 200, &[24, 9]).is_err());
    }
}
