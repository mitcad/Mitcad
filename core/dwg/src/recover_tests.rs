// SPDX-License-Identifier: MIT
//! Recover's tests (mitcad#5229): the test drawing of each version damaged
//! by the tests themselves (cut at a byte, a page's or the object map's
//! bytes changed), read as far as it can be, with the damage counted; a
//! file beyond recovery refused in words.

use super::*;
use crate::sample2d::drawing;
use crate::to_dxf::convert;

fn entities(c: &Converted) -> usize {
    c.entities.values().sum()
}

/// The data pages of an R2004 file, in file order, with their addresses.
fn pages_of(file: &[u8]) -> Vec<(usize, DataPage)> {
    let mut out = Vec::new();
    let mut address = 0x100usize;
    while address + 32 <= file.len() {
        match data_page(file, address) {
            Some(page) => {
                let length = page.length;
                out.push((address, page));
                address += length;
            }
            None => address += 0x20,
        }
    }
    out
}

#[test]
fn a_whole_file_is_recovered_as_it_is_read() {
    for v in [Version::R2000, Version::R2004, Version::R2018] {
        let bytes = drawing(v);
        let read = convert(&bytes).unwrap();
        let recovered = recover(&bytes).unwrap();
        assert!(recovered.damage.is_none(), "{v:?}: {:?}", recovered.damage);
        assert_eq!(entities(&recovered.converted), entities(&read), "{v:?}");
        assert_eq!(recovered.converted.pairs.len(), read.pairs.len(), "{v:?}");
    }
}

#[test]
fn an_r2000_file_cut_short_is_read_up_to_its_end() {
    let bytes = drawing(Version::R2000);
    let whole = entities(&convert(&bytes).unwrap());
    // The object map comes last: cut inside the objects, it is lost.
    let (_, sections) = container::read(&bytes).unwrap();
    let mut offsets: Vec<u64> = crate::objmap::read(&sections.handles)
        .unwrap()
        .into_values()
        .collect();
    offsets.sort_unstable();
    let cut = &bytes[..offsets[offsets.len() * 2 / 3] as usize + 3];
    assert!(convert(cut).is_err());
    let recovered = recover(cut).unwrap();
    let damage = &recovered.damage;
    assert!(damage.cut_short, "{damage:?}");
    assert_eq!(
        damage.sections_missing,
        vec![HANDLES.to_owned()],
        "{damage:?}"
    );
    assert!(damage.objects_found > 0, "{damage:?}");
    let read = entities(&recovered.converted);
    assert!(read > 0 && read <= whole, "{read} of {whole}");
    assert!(!damage.details.is_empty());
}

#[test]
fn an_r2000_object_maps_damaged_run_is_read_up_to_its_fault() {
    let mut bytes = drawing(Version::R2000);
    let whole = entities(&convert(&bytes).unwrap());
    let map_at = le32(&bytes, 0x19 + 2 * 9 + 1).unwrap() as usize;
    // An entry's bytes made a modular char that never ends.
    for b in &mut bytes[map_at + 6..map_at + 16] {
        *b = 0xff;
    }
    let recovered = recover(&bytes).unwrap();
    let damage = &recovered.damage;
    assert_eq!(damage.map_runs_damaged, 1, "{damage:?}");
    assert!(damage.map_entries_skipped > 0, "{damage:?}");
    // The walk finds the objects the map lost.
    assert!(damage.objects_found > 0, "{damage:?}");
    assert_eq!(entities(&recovered.converted), whole);
}

#[test]
fn an_r2004_page_whose_bytes_changed_is_read_as_far_as_it_decodes() {
    let mut bytes = drawing(Version::R2004);
    let whole = entities(&convert(&bytes).unwrap());
    // The objects (section 4) take several pages: change the second's.
    let (address, page) = pages_of(&bytes)
        .into_iter()
        .filter(|(_, p)| p.section == 4)
        .nth(1)
        .expect("the objects take two pages at least");
    let at = address + 32 + page.data.len() / 2;
    bytes[at] ^= 0x5a;
    bytes[at + 1] ^= 0xa5;
    let recovered = recover(&bytes).unwrap();
    let damage = &recovered.damage;
    assert_eq!(damage.checksums_failed, 1, "{damage:?}");
    assert!(!damage.pages_scanned);
    let read = entities(&recovered.converted);
    assert!(read > 0 && read <= whole, "{read} of {whole}");
}

#[test]
fn an_r2004_file_cut_short_is_read_through_a_scan_of_its_pages() {
    let bytes = drawing(Version::R2018);
    let whole = entities(&convert(&bytes).unwrap());
    // Cut inside the objects' last page: the maps after it are lost.
    let (address, page) = pages_of(&bytes)
        .into_iter()
        .rev()
        .find(|(_, p)| p.section == 4)
        .unwrap();
    let cut = &bytes[..address + 32 + page.data.len() / 2];
    assert!(convert(cut).is_err());
    let recovered = recover(cut).unwrap();
    let damage = &recovered.damage;
    assert!(damage.pages_scanned, "{damage:?}");
    assert!(damage.cut_short, "{damage:?}");
    assert_eq!(damage.pages_cut, 1, "{damage:?}");
    assert!(damage.sections_missing.is_empty(), "{damage:?}");
    let read = entities(&recovered.converted);
    assert!(read > 0 && read <= whole, "{read} of {whole}");
}

#[test]
fn a_file_beyond_recovery_is_refused_in_words() {
    let error = recover(b"hello, not a drawing").unwrap_err().to_string();
    assert!(error.contains("not a .dwg drawing"), "{error}");
    // A version id and nothing of a drawing after it.
    let mut bytes = b"AC1018".to_vec();
    bytes.extend((0..4000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 24) as u8));
    // Not saved with a password.
    bytes[0x18..0x1c].fill(0);
    let error = recover(&bytes).unwrap_err().to_string();
    assert!(error.contains("could be found"), "{error}");
    let mut bytes = b"AC1015".to_vec();
    bytes.resize(0x30, 0);
    let error = recover(&bytes).unwrap_err().to_string();
    assert!(error.contains("damaged"), "{error}");
}

/// The test drawing as MitCad's writer writes it in R2007 (`from_dxf`:
/// R2007's own container, its pages' checksums and CRCs, the maps' and
/// the file header's copies).
fn r2007_written() -> Vec<u8> {
    let v = Version::R2007;
    let pairs = convert(&drawing(v)).unwrap().pairs;
    let options = crate::from_dxf::Options {
        version: v,
        kept_version: Some(v),
        time: Some(1_800_000_000.0),
    };
    crate::from_dxf::write(&pairs, &options).unwrap().bytes
}

/// The `nth` page of an R2007 file's section `name`: where it starts in
/// the file, its size there, its compressed size and its code words.
fn r2007_page(file: &[u8], name: &str, nth: usize) -> (usize, usize, usize, usize) {
    let (pages, map) = r2007_pages::layout(file);
    let section = map.iter().find(|s| s.name == name).unwrap();
    let [_, _, id, _, compressed, _, _] = section.pages[nth];
    let &(_, at, len) = pages.iter().find(|p| p.0 == id).unwrap();
    let compressed = compressed as usize;
    let blocks = compressed.next_multiple_of(8).div_ceil(251);
    (0x480 + at, len, compressed, blocks)
}

/// Where the data byte `i` of an interleaved data page of `blocks` code
/// words lies from the page's start.
fn coded_at(i: usize, blocks: usize) -> usize {
    (i % 251) * blocks + i / 251
}

#[test]
fn a_whole_r2007_file_is_recovered_as_it_is_read() {
    // The test writer's file (no checksums) and MitCad's writer's.
    for bytes in [drawing(Version::R2007), r2007_written()] {
        let read = convert(&bytes).unwrap();
        let recovered = recover(&bytes).unwrap();
        assert!(recovered.damage.is_none(), "{:?}", recovered.damage);
        assert_eq!(entities(&recovered.converted), entities(&read));
        assert_eq!(recovered.converted.pairs.len(), read.pairs.len());
    }
}

#[test]
fn an_r2007_page_whose_bytes_changed_is_read_as_far_as_it_decodes() {
    let mut bytes = r2007_written();
    let whole = entities(&convert(&bytes).unwrap());
    // Two bytes of the objects' first page changed near the end of its
    // data, each where the interleaved code words keep it.
    let (start, _, compressed, blocks) = r2007_page(&bytes, OBJECTS, 0);
    for i in [compressed - 6, compressed - 5] {
        bytes[start + coded_at(i, blocks)] ^= 0x5a;
    }
    let recovered = recover(&bytes).unwrap();
    let damage = &recovered.damage;
    assert_eq!(damage.checksums_failed, 1, "{damage:?}");
    assert_eq!(damage.pages_skipped, 0, "{damage:?}");
    assert!(!damage.pages_scanned, "{damage:?}");
    assert!(!damage.cut_short, "{damage:?}");
    assert!(damage.sections_missing.is_empty(), "{damage:?}");
    let read = entities(&recovered.converted);
    assert!(read > 0 && read <= whole, "{read} of {whole}");
}

#[test]
fn an_r2007_file_cut_short_is_read_through_its_pages_content() {
    // The test writer's file: the header variables, the classes, the
    // object map and the objects in pages of 0x400 bytes, the section map
    // last.
    let bytes = drawing(Version::R2007);
    let whole = entities(&convert(&bytes).unwrap());
    let (pages, map) = r2007_pages::layout(&bytes);
    let objects = map.iter().find(|s| s.name == OBJECTS).unwrap();
    assert!(
        objects.pages.len() > 1,
        "the objects take two pages at least"
    );
    // Cut inside the objects' last page: the section map after it is lost.
    let last = objects.pages.last().unwrap()[2];
    let &(_, at, len) = pages.iter().find(|p| p.0 == last).unwrap();
    let cut = &bytes[..0x480 + at + len / 2];
    assert!(convert(cut).is_err());
    let recovered = recover(cut).unwrap();
    let damage = &recovered.damage;
    assert!(damage.pages_scanned, "{damage:?}");
    assert!(damage.cut_short, "{damage:?}");
    assert_eq!(damage.pages_cut, 1, "{damage:?}");
    assert_eq!(damage.pages_skipped, 0, "{damage:?}");
    assert!(damage.sections_missing.is_empty(), "{damage:?}");
    let read = entities(&recovered.converted);
    assert!(read > 0 && read <= whole, "{read} of {whole}");
    assert!(!damage.details.is_empty());
}

#[test]
fn an_r2007_file_cut_in_its_section_map_is_read_whole() {
    // MitCad's writer's file: the section map and its copy come after the
    // data pages, the file header's copy last.
    let bytes = r2007_written();
    let read = convert(&bytes).unwrap();
    let (pages, map) = r2007_pages::layout(&bytes);
    // The first page after the last data page is the section map's: cut
    // in its middle.
    let data: Vec<u64> = map
        .iter()
        .flat_map(|s| s.pages.iter().map(|p| p[2]))
        .collect();
    let last_data = pages
        .iter()
        .filter(|p| data.contains(&p.0))
        .map(|p| p.1)
        .max()
        .unwrap();
    let &(_, at, len) = pages.iter().find(|p| p.1 > last_data).unwrap();
    let cut = &bytes[..0x480 + at + len / 2];
    assert!(convert(cut).is_err());
    let recovered = recover(cut).unwrap();
    let damage = &recovered.damage;
    assert!(damage.pages_scanned, "{damage:?}");
    assert!(damage.cut_short, "{damage:?}");
    assert_eq!(damage.pages_cut, 0, "{damage:?}");
    assert_eq!(damage.pages_skipped, 0, "{damage:?}");
    assert!(damage.sections_missing.is_empty(), "{damage:?}");
    assert_eq!(damage.map_runs_damaged, 0, "{damage:?}");
    assert_eq!(damage.objects_damaged, 0, "{damage:?}");
    assert_eq!(entities(&recovered.converted), entities(&read));
}

#[test]
fn an_r2007_object_map_cut_short_is_read_up_to_its_cut() {
    // MitCad's writer's file cut inside the object map's page: the
    // classes, the auxiliary header and the header variables after it are
    // lost with the section map.
    let bytes = r2007_written();
    let whole = entities(&convert(&bytes).unwrap());
    let (_, map) = r2007_pages::layout(&bytes);
    let handles = map.iter().find(|s| s.name == HANDLES).unwrap();
    assert_eq!(handles.pages.len(), 1);
    let (start, _, compressed, blocks) = r2007_page(&bytes, HANDLES, 0);
    let cut = &bytes[..start + coded_at((compressed / 2).min(250), blocks)];
    let recovered = recover(cut).unwrap();
    let damage = &recovered.damage;
    assert!(damage.pages_scanned, "{damage:?}");
    assert!(damage.cut_short, "{damage:?}");
    assert_eq!(damage.pages_cut, 1, "{damage:?}");
    // The data pages after it (the classes', the auxiliary header's and
    // the header variables'), each skipped.
    assert!(damage.pages_skipped >= 3, "{damage:?}");
    assert_eq!(
        damage.sections_missing,
        vec![HEADER.to_owned(), CLASSES.to_owned()],
        "{damage:?}"
    );
    // The map's run read up to the cut, the objects it lost found again
    // by the walk.
    assert_eq!(damage.map_runs_damaged, 1, "{damage:?}");
    assert!(damage.objects_found > 0, "{damage:?}");
    let read = entities(&recovered.converted);
    assert!(read > 0 && read <= whole, "{read} of {whole}");
}

#[test]
fn an_r2007_file_header_damaged_is_read_from_its_copy() {
    let mut bytes = r2007_written();
    let read = convert(&bytes).unwrap();
    // The first copy's code words garbled.
    for b in &mut bytes[0x80..0x180] {
        *b ^= 0x3c;
    }
    let recovered = recover(&bytes).unwrap();
    let damage = &recovered.damage;
    assert_eq!(damage.pages_skipped, 1, "{damage:?}");
    assert!(!damage.pages_scanned && !damage.cut_short, "{damage:?}");
    assert_eq!(damage.checksums_failed, 0, "{damage:?}");
    assert_eq!(damage.objects_damaged, 0, "{damage:?}");
    assert_eq!(entities(&recovered.converted), entities(&read));
}

#[test]
fn r2007_data_cut_short_decodes_as_far_as_it_goes() {
    // 100 bytes no two alike: one literal run (its opcode, its length's
    // byte, the bytes).
    let data: Vec<u8> = (0..100u8).collect();
    let compressed = crate::r2007::compress(&data);
    assert_eq!(compressed.len(), 102);
    let (whole, ok) = crate::r2007::decompress_partial(&compressed, data.len());
    assert!(ok);
    assert_eq!(whole, data);
    // Cut 70 bytes into the run: its two whole pieces of 32 bytes.
    let (part, ok) = crate::r2007::decompress_partial(&compressed[..72], data.len());
    assert!(!ok);
    assert_eq!(part[..], data[..64]);
}

#[test]
fn compressed_data_cut_short_decodes_as_far_as_it_goes() {
    let data: Vec<u8> = (0..5000u32)
        .map(|i| (i % 251) as u8 ^ (i / 97) as u8)
        .collect();
    let compressed = lz::compress(&data);
    let (whole, ok) = lz::decompress_partial(&compressed, data.len());
    assert!(ok);
    assert_eq!(whole, data);
    let (part, ok) = lz::decompress_partial(&compressed[..compressed.len() / 2], data.len());
    assert!(!ok);
    assert!(!part.is_empty() && part.len() < data.len());
    assert_eq!(part[..], data[..part.len()]);
}
