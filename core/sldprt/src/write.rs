// SPDX-License-Identifier: MIT
//! Writers of both containers and of the compressed blocks, for tests:
//! parts and assemblies made of the XT test bodies and the XML the reader
//! takes, in either container.

use crate::container::{BLOCK_ID, ContainerKind, crc32};

/// A container of the given kind holding the streams (with the version
/// storage its kind has). Compound files keep their `swXmlContents`
/// streams compressed (`__ZLB`), as the real files do.
pub fn container(kind: ContainerKind, streams: &[(&str, Vec<u8>)]) -> Vec<u8> {
    match kind {
        ContainerKind::Compound => {
            let mut w = mitcad_cfb::Writer::new();
            w.stream("_MO_VERSION_7000/History", b"history");
            for (name, data) in streams {
                if name.starts_with("swXmlContents/") {
                    w.stream(&format!("{name}__ZLB"), &zlb(data));
                } else {
                    w.stream(name, data);
                }
            }
            w.finish()
        }
        ContainerKind::Records => {
            let mut out = Vec::new();
            let mut all: Vec<(&str, &[u8])> =
                vec![("_MO_VERSION_12000/History", b"history".as_slice())];
            all.extend(streams.iter().map(|(n, d)| (*n, d.as_slice())));
            for (name, data) in all {
                let packed = miniz_oxide::deflate::compress_to_vec(data, 6);
                out.extend_from_slice(&[0x5a, 0xa5, 0x00, 0x04]);
                out.extend_from_slice(&[0x14, 0x00, 0x06, 0x00, 0x08, 0x00]);
                out.extend_from_slice(&0x1b4f_61fd_u32.to_le_bytes());
                out.extend_from_slice(&crc32(data).to_le_bytes());
                for n in [packed.len(), data.len(), name.len()] {
                    out.extend_from_slice(&u32::try_from(n).expect("a small stream").to_le_bytes());
                }
                out.extend(name.bytes().map(|b| b.rotate_left(4)));
                out.extend_from_slice(&packed);
            }
            out
        }
    }
}

/// A compound file's compressed stream.
fn zlb(data: &[u8]) -> Vec<u8> {
    let packed = miniz_oxide::deflate::compress_to_vec_zlib(data, 6);
    let mut out = BLOCK_ID.to_vec();
    out.extend_from_slice(&u32::try_from(data.len()).expect("small").to_le_bytes());
    out.extend_from_slice(&u32::try_from(packed.len()).expect("small").to_le_bytes());
    out.extend_from_slice(&packed);
    out
}

/// A compressed block of `data` in pieces of `piece` bytes.
pub fn block(data: &[u8], piece: usize) -> Vec<u8> {
    let mut body = BLOCK_ID.to_vec();
    for chunk in data.chunks(piece.max(1)) {
        let packed = miniz_oxide::deflate::compress_to_vec_zlib(chunk, 6);
        body.extend_from_slice(&u32::try_from(chunk.len()).expect("small").to_le_bytes());
        body.extend_from_slice(&u32::try_from(packed.len()).expect("small").to_le_bytes());
        body.extend_from_slice(&packed);
    }
    body.extend_from_slice(&[0; 8]);
    let mut out = u32::try_from(body.len())
        .expect("small")
        .to_le_bytes()
        .to_vec();
    out.extend_from_slice(&body);
    out
}

/// The configuration list of a part (`swXmlContents/Features`): names,
/// ids and which one is active.
pub fn features_xml(configurations: &[(&str, u32, bool)]) -> Vec<u8> {
    let mut x = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<root xmlns=\"urn:test\"><swConfigurationList>",
    );
    for (name, id, active) in configurations {
        x.push_str(&format!(
            "<swConfiguration swName=\"{name}\" swID=\"{id}\" swMostRecentConfiguration=\"{}\"/>",
            if *active { "YES" } else { "NO" }
        ));
    }
    x.push_str("</swConfigurationList></root>");
    x.into_bytes()
}

/// A part: a partition (and a deltas transmit after it, which the reader
/// leaves) for each configuration, and its configuration list.
pub fn part(kind: ContainerKind, configurations: &[(&str, u32, bool, Vec<u8>)]) -> Vec<u8> {
    let deltas =
        b"PS\0\0\0\x3c: TRANSMIT FILE (deltas) created by modeller version 2501213".to_vec();
    let mut streams: Vec<(String, Vec<u8>)> = Vec::new();
    for (_, id, _, xt) in configurations {
        let mut joined = xt.clone();
        joined.extend_from_slice(&deltas);
        streams.push((
            format!("Contents/Config-{id}-Partition"),
            block(&joined, 4096),
        ));
    }
    let list: Vec<(&str, u32, bool)> = configurations
        .iter()
        .map(|(n, i, a, _)| (*n, *i, *a))
        .collect();
    streams.push(("swXmlContents/Features".into(), features_xml(&list)));
    let refs: Vec<(&str, Vec<u8>)> = streams
        .iter()
        .map(|(n, d)| (n.as_str(), d.clone()))
        .collect();
    container(kind, &refs)
}

/// A part whose partition is empty and whose bodies an imported feature
/// keeps (`Config-0-FeatureBodies/LocalBodies`).
pub fn imported_part(kind: ContainerKind, body: &[u8]) -> Vec<u8> {
    // A partition of a world without bodies.
    let mut world = mitcad_xt::write::Writer::partition(true);
    world.node(mitcad_xt::write::base_node(
        mitcad_xt::schema::node::WORLD,
        1,
        &[("alive", mitcad_xt::read::Value::Int(1))],
    ));
    let empty = world.finish();
    let mut local = 1u32.to_le_bytes().to_vec();
    // The feature's name as the files keep it (a length-prefixed UTF-16
    // string), then the block.
    local.extend_from_slice(&[0xff, 0xfe, 0xff, 9]);
    for c in "Imported1".encode_utf16() {
        local.extend_from_slice(&c.to_le_bytes());
    }
    local.extend_from_slice(&[0x33, 0, 1, 0, 0, 0]);
    local.extend_from_slice(&block(body, 1 << 20));
    container(
        kind,
        &[
            ("Contents/Config-0-Partition", block(&empty, 4096)),
            ("Config-0-FeatureBodies/LocalBodies", local),
            (
                "swXmlContents/Features",
                features_xml(&[("Default", 0, true)]),
            ),
        ],
    )
}

/// A layout part (mitcad#6674): it keeps no body, and its history is one
/// sketch, a 40 × 100 mm rectangle on the top plane.
pub fn layout_part(kind: ContainerKind) -> Vec<u8> {
    use crate::history::testdata::{Segment, Stream, TOP};
    let mut history = Stream::new(true);
    history.declare("moCommentsFolder_c");
    history.name("Comments", 0x4000_0000);
    history.declare("moProfileFeature_c");
    history.name("Sketch1", 0x4000_0000);
    history.sketch(
        &[(0.0, 0.0), (0.04, -0.1), (0.0, -0.1), (0.04, 0.0)],
        &[
            Segment::Line(0, 3),
            Segment::Line(0, 2),
            Segment::Line(2, 1),
            Segment::Line(3, 1),
        ],
        Some(TOP),
        [0.0, 0.0, 0.0],
    );
    container(
        kind,
        &[
            ("Contents/Config-0-ResolvedFeatures", history.bytes),
            (
                "swXmlContents/Features",
                features_xml(&[("Default", 0, true)]),
            ),
        ],
    )
}

/// An assembly with its instance tree (`swXmlContents/COMPINSTANCETREE`).
pub fn assembly(kind: ContainerKind, tree: &str) -> Vec<u8> {
    container(
        kind,
        &[("swXmlContents/COMPINSTANCETREE", tree.as_bytes().to_vec())],
    )
}

/// An assembly with its instance tree and a mates list for its
/// configuration 0 (`mates::write`, mitcad#2930).
pub fn assembly_with_mates(kind: ContainerKind, tree: &str, mates: Vec<u8>) -> Vec<u8> {
    container(
        kind,
        &[
            ("swXmlContents/COMPINSTANCETREE", tree.as_bytes().to_vec()),
            ("Contents/Config-0-MatesList", mates),
        ],
    )
}

/// Data imploded as plain literals (no copies, a 1 KiB dictionary), which
/// `implode::explode` reads back (mitcad#2929).
pub fn imploded(data: &[u8]) -> Vec<u8> {
    use crate::implode::{LENGTH_LENGTHS, MAX_BITS};
    // The canonical code of the length symbol 15, whose 8 extra bits all
    // set make the end code (519).
    let mut lengths = Vec::new();
    for &b in &LENGTH_LENGTHS {
        for _ in 0..=(b >> 4) {
            lengths.push(usize::from(b & 15));
        }
    }
    let (mut code, mut end) = (0u32, (0u32, 0usize));
    for n in 1..=MAX_BITS {
        for (symbol, &length) in lengths.iter().enumerate() {
            if length == n {
                if symbol == 15 {
                    end = (code, n);
                }
                code += 1;
            }
        }
        code <<= 1;
    }
    let mut out = vec![0u8, 4];
    let (mut held, mut count) = (0u32, 0u32);
    let mut put = |value: u32, bits: u32, out: &mut Vec<u8>| {
        held |= value << count;
        count += bits;
        while count >= 8 {
            out.push((held & 0xff) as u8);
            held >>= 8;
            count -= 8;
        }
    };
    for &b in data {
        put(0, 1, &mut out);
        put(u32::from(b), 8, &mut out);
    }
    put(1, 1, &mut out);
    // A code's bits go first to last, each inverted.
    for i in (0..end.1).rev() {
        put(((end.0 >> i) & 1) ^ 1, 1, &mut out);
    }
    put(0xff, 8, &mut out);
    put(0, 7, &mut out);
    out
}

/// A part of the oldest saves: no partition, its configuration's body in
/// `Contents/Config-0-Body` (a u32 length, then the transmit imploded).
pub fn body_stream_part(kind: ContainerKind, body: &[u8]) -> Vec<u8> {
    let data = imploded(body);
    let mut stream = (data.len() as u32).to_le_bytes().to_vec();
    stream.extend_from_slice(&data);
    container(
        kind,
        &[
            ("Contents/Config-0-Body", stream),
            (
                "swXmlContents/Features",
                features_xml(&[("Default", 0, true)]),
            ),
        ],
    )
}
