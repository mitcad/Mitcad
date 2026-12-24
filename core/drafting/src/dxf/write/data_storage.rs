// SPDX-License-Identifier: MIT
//! The data storage section (`ACDSDATA`) of a file of R2013 or later
//! (mitcad#5251, mitcad#5369): where such a file keeps its regions'
//! bodies, in their binary form, by their entities' handles.
//!
//! The section opens with its version (70, 2) and a number of its writer
//! (71, 8, mitcad#6288: no count of its schemas), then its six schemas
//! (`ACDSSCHEMA`) as files of these versions have them: the bodies'
//! (`AcDb3DSolid_ASM_Data`: an identifier, `AcDbDs::ID` of type 10, and the data, `ASM_Data` of type 15, with
//! the properties it takes from the four schemas after it), the
//! thumbnails' (`AcDb_Thumbnail_Schema`, the same with `Thumbnail_Data`)
//! and the four schemas of single properties (`TreatedAsObjectData`,
//! `Legacy`, `Indexable` and `HandleAttribute`). A data record
//! (`ACDSRECORD`) per body follows: the bodies' schema (90, 0), the
//! identifier naming the entity by its handle (320), and the data (94 its
//! size in bytes, 310 the bytes in hexadecimal, 127 to a group). The
//! section is written only when the file has a body to keep (the reader
//! takes it, `dxf/read.rs` `asm_data`). Every group is as in the files of
//! R2013 and R2018 a strict writer saved (mitcad#6288), which number the
//! two schemas with data as they come: the bodies' is 0 here, and 1 in a
//! file whose thumbnail came first.

use crate::raw::RawGroup;

use super::W;

/// The bytes a 310 group holds at most.
const CHUNK: usize = 127;

/// The section's groups before its data records: its version and its
/// writer's number, then the schemas.
const SCHEMAS: &[(i32, &str)] = &[
    (70, "2"),
    (71, "8"),
    // The bodies' schema.
    (0, "ACDSSCHEMA"),
    (90, "0"),
    (1, "AcDb3DSolid_ASM_Data"),
    (2, "AcDbDs::ID"),
    (280, "10"),
    (91, "8"),
    (2, "ASM_Data"),
    (280, "15"),
    (91, "0"),
    (101, "ACDSRECORD"),
    (95, "0"),
    (90, "2"),
    (2, "AcDbDs::TreatedAsObjectData"),
    (280, "1"),
    (291, "1"),
    (101, "ACDSRECORD"),
    (95, "0"),
    (90, "3"),
    (2, "AcDbDs::Legacy"),
    (280, "1"),
    (291, "1"),
    (101, "ACDSRECORD"),
    (1, "AcDbDs::ID"),
    (90, "4"),
    (2, "AcDs:Indexable"),
    (280, "1"),
    (291, "1"),
    (101, "ACDSRECORD"),
    (1, "AcDbDs::ID"),
    (90, "5"),
    (2, "AcDbDs::HandleAttribute"),
    (280, "7"),
    (282, "1"),
    // The thumbnails' schema.
    (0, "ACDSSCHEMA"),
    (90, "1"),
    (1, "AcDb_Thumbnail_Schema"),
    (2, "AcDbDs::ID"),
    (280, "10"),
    (91, "8"),
    (2, "Thumbnail_Data"),
    (280, "15"),
    (91, "0"),
    (101, "ACDSRECORD"),
    (95, "1"),
    (90, "2"),
    (2, "AcDbDs::TreatedAsObjectData"),
    (280, "1"),
    (291, "1"),
    (101, "ACDSRECORD"),
    (95, "1"),
    (90, "3"),
    (2, "AcDbDs::Legacy"),
    (280, "1"),
    (291, "1"),
    (101, "ACDSRECORD"),
    (1, "AcDbDs::ID"),
    (90, "4"),
    (2, "AcDs:Indexable"),
    (280, "1"),
    (291, "1"),
    (101, "ACDSRECORD"),
    (1, "AcDbDs::ID"),
    (90, "5"),
    (2, "AcDbDs::HandleAttribute"),
    (280, "7"),
    (282, "1"),
    // The schemas of single properties.
    (0, "ACDSSCHEMA"),
    (90, "2"),
    (1, "AcDbDs::TreatedAsObjectDataSchema"),
    (2, "AcDbDs::TreatedAsObjectData"),
    (280, "1"),
    (91, "0"),
    (0, "ACDSSCHEMA"),
    (90, "3"),
    (1, "AcDbDs::LegacySchema"),
    (2, "AcDbDs::Legacy"),
    (280, "1"),
    (91, "0"),
    (0, "ACDSSCHEMA"),
    (90, "4"),
    (1, "AcDbDs::IndexedPropertySchema"),
    (2, "AcDs:Indexable"),
    (280, "1"),
    (91, "0"),
    (0, "ACDSSCHEMA"),
    (90, "5"),
    (1, "AcDbDs::HandleAttributeSchema"),
    (2, "AcDbDs::HandleAttribute"),
    (280, "7"),
    (91, "1"),
    (284, "1"),
];

/// The hexadecimal text of bytes, as 310 groups hold it.
fn hex(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        out.push_str(&format!("{b:02X}"));
    }
    out
}

impl W<'_> {
    /// The data storage section: its schemas and a data record per body
    /// kept or made for a region; nothing when there is none.
    pub(super) fn data_storage_section(&mut self) -> String {
        if self.asm_data.is_empty() {
            return String::new();
        }
        self.section("ACDSDATA");
        for (code, value) in SCHEMAS {
            self.pair(*code, value);
        }
        let g = |code: i32, value: &str| RawGroup::new(code, value);
        let bodies = std::mem::take(&mut self.asm_data);
        for (handle, data) in &bodies {
            let mut groups = vec![
                g(90, "0"),
                g(2, "AcDbDs::ID"),
                g(280, "10"),
                g(320, &handle.hex()),
                g(2, "ASM_Data"),
                g(280, "15"),
                g(94, &data.len().to_string()),
            ];
            groups.extend(data.chunks(CHUNK).map(|c| g(310, &hex(c))));
            self.record("ACDSRECORD", &groups);
        }
        self.end_section();
        self.take()
    }
}
