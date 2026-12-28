// SPDX-License-Identifier: MIT
//! The deletion of bodies (`moDeleteBody_c`, mitcad#6526): the bodies its
//! record names, taken out of the design or the only ones left in it, as the
//! dump's `RemoveFeature`.
//!
//! The record names each body by a face record of one of its faces
//! ([`faces::faces_named`]) and ends with a list of numbers *(a u32 count
//! and as many u32 under 65536; what they number is not read)*, a word and
//! two more. In the files of the later versions the word is `ffffffff`, and
//! a fourth word after the two says which: 1 where the named bodies are kept
//! and every other one goes, 0 where the named ones go *(the private corpus:
//! 14 parts, 133 of their 134 records in all configurations end so, and
//! every record a designer named "KEEP …" has the 1)*. In older files the
//! word is a time and there is no fourth: the named bodies go.
//!
//! A removed body is not among the stored ones, so nothing there tells which
//! body of the replay it is: the features that made the named face do, the
//! replay's body with a face they made.

use serde_json::{Value, json};

use super::archive;
use super::faces::{self, FaceKey};

/// What a deletion's record says.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Deletion {
    /// The named bodies stay and the others go.
    pub keep: bool,
    /// A face of each named body.
    pub faces: Vec<FaceKey>,
}

/// The most numbers the list at a record's end is read with.
const MAX_NUMBERS: usize = 400;

/// How many bytes may follow the last word before the next feature's node
/// (its class tag, and up to three zero words at the end of the tree).
const REST: usize = 10;

/// The deletion whose record lies in `d[from..to]`; None where its end is
/// not as described above, or it names no face.
pub(crate) fn read(d: &[u8], from: usize, to: usize) -> Option<Deletion> {
    let to = to.min(d.len());
    let faces = faces::faces_named(d, from, to);
    let mut last = None;
    let mut at = from;
    while let Some(m) = archive::find(&d[..to], &faces::MARKER, at) {
        last = Some(m + faces::MARKER.len());
        at = m + 1;
    }
    let ends = |end: usize| end <= to && to - end <= REST;
    let keep = (last?..to).find_map(|p| {
        let count = usize::try_from(archive::u32_at(d, p)?).ok()?;
        if count == 0 || count > MAX_NUMBERS {
            return None;
        }
        let after = p + 4 + 4 * count;
        if after + 12 > to
            || !(0..count)
                .all(|i| archive::u32_at(d, p + 4 + 4 * i).is_some_and(|v| v > 0 && v < 0x1_0000))
        {
            return None;
        }
        if archive::u32_at(d, after)? == u32::MAX {
            let flag = archive::u32_at(d, after + 12)?;
            (flag <= 1 && ends(after + 16)).then_some(flag == 1)
        } else {
            ends(after + 12).then_some(false)
        }
    })?;
    (!faces.is_empty()).then_some(Deletion { keep, faces })
}

/// The timeline items that made a face, its own first, then those of the
/// faces it was made from; None where one is not translated.
pub(crate) fn makers_of(key: &FaceKey, maker: &dyn Fn(u32) -> Option<i64>) -> Option<Vec<i64>> {
    std::iter::once(key.feature)
        .chain(key.from.iter().map(|&(feature, _)| feature))
        .map(maker)
        .collect()
}

/// The dump's detail of a deletion: each named body by the timeline items
/// (`maker`, of a feature's id) that made its named face, the face's own
/// first, then those of the faces it was made from.
pub(crate) fn detail(
    deletion: &Deletion,
    maker: &dyn Fn(u32) -> Option<i64>,
) -> Result<Value, String> {
    let bodies = deletion
        .faces
        .iter()
        .map(|key| {
            makers_of(key, maker).ok_or_else(|| {
                "a body it names was made by a feature that is not translated".to_owned()
            })
        })
        .collect::<Result<Vec<_>, String>>()?;
    Ok(json!({"_bodies_by_makers": bodies, "_keep": deletion.keep}))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A record naming one face of the feature 0x37, then `end`.
    fn record(end: &[u32]) -> Vec<u8> {
        let mut d = vec![0u8; 16];
        d.extend_from_slice(&faces::MARKER);
        d.extend_from_slice(&[
            0x00, 0x00, 0x9a, 0xc5, 0x00, 0x00, 0x34, 0x8b, 0x75, 0x2a, 0x37, 0x00, 0x00, 0x00,
            0xa8, 0x7f, 0x24, 0x65, 0x79, 0x01, 0x00, 0x00, 0x97, 0xc5, 0x00, 0x00, 0x34, 0x8b,
            0x75, 0x2a, 0x37, 0x00, 0x00, 0x00, 0xa8, 0x7f, 0x24, 0x65, 0x00, 0x00, 0x00, 0x00,
        ]);
        d.extend_from_slice(&[0u8; 24]);
        for v in end {
            d.extend_from_slice(&v.to_le_bytes());
        }
        // The next node's class tag.
        d.extend_from_slice(&[0x56, 0x82]);
        d
    }

    #[test]
    fn a_record_says_whether_its_bodies_stay() {
        let read = |end: &[u32]| {
            let d = record(end);
            read(&d, 0, d.len())
        };
        let kept = read(&[2, 0x65, 0x66, u32::MAX, 0x66, 0x30, 1]).expect("read");
        assert!(kept.keep);
        assert_eq!(kept.faces[0].feature, 0x37);
        let gone = read(&[1, 0x65, u32::MAX, 0, 0, 0]).expect("read");
        assert!(!gone.keep);
        // An older file's: a time in the word's place, no flag.
        let older = read(&[2, 0x6b, 0x6a, 0x7119_af04, 0, 0]).expect("read");
        assert!(!older.keep);
        assert_eq!(read(&[1, 0x65, u32::MAX, 0, 0, 7]), None);
        assert_eq!(read(&[]), None);
    }

    #[test]
    fn a_body_is_known_by_the_features_of_its_face() {
        let key = |feature, from: &[u32]| FaceKey {
            feature,
            stamp: 1,
            from: from.iter().map(|&f| (f, 1)).collect(),
            tail: vec![0],
            delimited: true,
        };
        let maker = |id: u32| (id < 100).then_some(i64::from(id) + 1);
        let deletion = Deletion {
            keep: true,
            faces: vec![key(3, &[]), key(9, &[3])],
        };
        assert_eq!(
            detail(&deletion, &maker),
            Ok(json!({"_bodies_by_makers": [[4], [10, 4]], "_keep": true}))
        );
        let unknown = Deletion {
            keep: false,
            faces: vec![key(200, &[])],
        };
        assert!(detail(&unknown, &maker).is_err());
    }
}
