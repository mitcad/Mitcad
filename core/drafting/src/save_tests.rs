// SPDX-License-Identifier: MIT
//! Tests of the drafting drawing's saved form (mitcad#4733): chunk files
//! named by their content, a save after one edit writing one chunk file
//! and changing one line of the manifest, chunks read back as saved, the
//! form of a design of one file, and damaged or missing chunk files
//! refused in words.

use mitcad_model_base::Sha256;

use crate::entity::{Common, Entity, EntityKind, Line, Text};
use crate::entity_tests::{Names, every_kind};
use crate::handle::Handle;
use crate::raw::{RawGroup, RawObject};
use crate::save::{
    ChunkStore, MemoryChunkStore, SaveCache, SavedChunk, SavedDrafting, chunk_path, decode_chunk,
    decode_objects, encode_chunk, load, save, save_inline,
};
use crate::space::{Drafting, SpaceId};
use crate::store::{CHUNK_MAX, StoreItem};
use crate::tables::BlockDef;
use crate::test_shapes::Rng;

/// A drawing with `n` lines and texts in its model space.
fn drawing(n: usize) -> Drafting {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let style = d.tables.current_text_style;
    let mut rng = Rng::new(41);
    for i in 0..n {
        let p = rng.point(10_000.0);
        let kind = if i % 10 == 0 {
            EntityKind::Text(Text {
                at: p,
                align_at: None,
                height: 2.5,
                text: format!("T{i}"),
                rotation: 0.0,
                width_factor: 1.0,
                oblique: 0.0,
                style,
                halign: 0,
                valign: 0,
                flags: 0,
            })
        } else {
            EntityKind::Line(Line {
                start: p,
                end: [p[0] + rng.range(-5.0, 5.0), p[1] + rng.range(-5.0, 5.0)],
            })
        };
        d.add(&SpaceId::Model, Common::on(layer), kind);
    }
    d
}

fn shas(chunks: &[SavedChunk]) -> Vec<String> {
    chunks
        .iter()
        .map(|c| c.sha256.clone().unwrap_or_default())
        .collect()
}

#[test]
fn one_edit_of_a_hundred_thousand_entities_writes_one_chunk_file() {
    let mut d = drawing(100_000);
    let store = MemoryChunkStore::new();
    let mut cache = SaveCache::new();
    let (first, report) = save(&d, &store, &mut cache).unwrap();
    let chunks = 100_000usize.div_ceil(CHUNK_MAX);
    assert_eq!(first.model.len(), chunks);
    assert_eq!(
        (report.chunks, report.encoded, report.written),
        (chunks, chunks, chunks)
    );
    assert_eq!(store.written(), chunks);
    assert_eq!(first.references().len(), chunks);
    assert!(first.model.iter().all(|c| c.entities.is_none()));

    // Nothing changed: nothing encoded, nothing written.
    let (again, report) = save(&d, &store, &mut cache).unwrap();
    assert_eq!((report.encoded, report.written), (0, 0));
    assert_eq!(again, first);

    // One entity moved: one chunk encoded and written, one manifest line.
    let h = d.model.handles()[50_000];
    let at = d.model.position(h).unwrap().chunk as usize;
    assert!(d.model.modify(h, |e| {
        if let EntityKind::Line(l) = &mut e.kind {
            l.end[0] += 1.0;
        }
        if let EntityKind::Text(t) = &mut e.kind {
            t.text.push('!');
        }
    }));
    let (second, report) = save(&d, &store, &mut cache).unwrap();
    assert_eq!(
        (report.chunks, report.encoded, report.written),
        (chunks, 1, 1)
    );
    assert_eq!(store.written(), chunks + 1);
    let (before, after) = (shas(&first.model), shas(&second.model));
    let differ: Vec<usize> = (0..chunks).filter(|i| before[*i] != after[*i]).collect();
    assert_eq!(differ, [at]);
    let (a, b) = (
        serde_json::to_string_pretty(&first).unwrap(),
        serde_json::to_string_pretty(&second).unwrap(),
    );
    let changed = a.lines().zip(b.lines()).filter(|(x, y)| x != y).count();
    assert_eq!((a.lines().count(), changed), (b.lines().count(), 1));

    // Read back as saved: equal, the same chunks, and the next save writes
    // and encodes nothing.
    let mut read_cache = SaveCache::new();
    let back = load(&second, Some(&store), Some(&mut read_cache)).unwrap();
    assert!(back == d);
    assert_eq!(back.model.chunk_count(), chunks);
    assert_eq!(read_cache.len(), chunks);
    let (third, report) = save(&back, &store, &mut read_cache).unwrap();
    assert_eq!((report.encoded, report.written), (0, 0));
    assert_eq!(third, second);

    // A fresh cache encodes every chunk again but writes none.
    let (fourth, report) = save(&d, &store, &mut SaveCache::new()).unwrap();
    assert_eq!((report.encoded, report.written), (chunks, 0));
    assert_eq!(fourth, second);
}

#[test]
fn a_chunk_file_holds_one_entity_per_line_and_is_named_by_its_content() {
    let all = every_kind(0x100, &names_of(&Drafting::new()));
    let bytes = encode_chunk(&all).unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(
        lines[0],
        r#"{"format":"mitcad-drafting-chunk","version":2,"entities":["#
    );
    assert_eq!(lines.len(), all.len() + 2);
    assert_eq!(lines[lines.len() - 1], "]}");
    for (line, e) in lines[1..=all.len()].iter().zip(&all) {
        let line = line.strip_suffix(',').unwrap_or(line);
        assert_eq!(&serde_json::from_str::<Entity>(line).unwrap(), e);
    }
    assert_eq!(decode_chunk(&bytes).unwrap(), all);
    assert_eq!(
        encode_chunk(&all).unwrap(),
        bytes,
        "the same bytes every time"
    );
    let sha = Sha256::of(&bytes);
    let path = chunk_path(&sha);
    let name = sha.to_string();
    assert_eq!(path, format!(".mitcad/drafting/{}/{name}.json", &name[..2]));
    let empty = encode_chunk(std::iter::empty()).unwrap();
    let expected = r#"{"format":"mitcad-drafting-chunk","version":2,"entities":[
]}
"#;
    assert_eq!(String::from_utf8(empty.clone()).unwrap(), expected);
    assert!(decode_chunk(&empty).unwrap().is_empty());
}

fn names_of(d: &Drafting) -> Names {
    Names {
        layer: d.tables.current_layer,
        text_style: d.tables.current_text_style,
        dim_style: d.tables.current_dim_style,
        block: Handle(0x13),
    }
}

/// Takes an entity's handles and those of what it owns from the seed.
fn reserve(d: &mut Drafting, e: &Entity) {
    let mut handles = vec![e.handle];
    e.push_owned_handles(&mut handles);
    for h in handles {
        d.seed.reserve(h);
    }
}

/// A drawing with every kind in its model space, a paper space and a
/// block, handles from its seed.
fn full_drawing() -> Drafting {
    let mut d = Drafting::new();
    let block = d.next_handle();
    let mut names = names_of(&d);
    names.block = block;
    let mut def = BlockDef::new(block, "Bolt", [1.0, 1.0]);
    def.description = "M8".to_string();
    let first = d.seed.peek().0;
    for e in every_kind(first, &names) {
        reserve(&mut d, &e);
        def.entities.push(e);
    }
    d.tables_mut().blocks.insert(def);
    for paper in ["Sheet 1", "Sheet 2"] {
        d.papers.insert(paper.to_string(), Default::default());
    }
    for id in [SpaceId::Model, SpaceId::Paper("Sheet 1".to_string())] {
        let first = d.seed.peek().0;
        let entities = every_kind(first, &names);
        for mut e in entities {
            reserve(&mut d, &e);
            d.place(&mut e);
            d.space_mut(&id).unwrap().push(e);
        }
    }
    d
}

#[test]
fn every_kind_spaces_and_blocks_are_saved_and_read_back() {
    let d = full_drawing();
    assert!(d.entity_count() > 40);
    let insert = d
        .model
        .iter()
        .find(|e| matches!(e.kind, EntityKind::Insert(_)))
        .unwrap();
    assert!(
        insert.extent().rect().is_some(),
        "worked out from its block"
    );

    // Chunk files.
    let store = MemoryChunkStore::new();
    let (saved, _) = save(&d, &store, &mut SaveCache::new()).unwrap();
    assert_eq!(saved.papers.len(), 2);
    assert_eq!(saved.papers["Sheet 2"].len(), 0);
    assert_eq!(saved.blocks.len(), 1);
    let text = serde_json::to_string(&saved).unwrap();
    let read: SavedDrafting = serde_json::from_str(&text).unwrap();
    assert_eq!(read, saved);
    let back = load(&read, Some(&store), None).unwrap();
    assert!(back == d);
    assert_eq!(back.seed, d.seed);
    assert_eq!(
        back.tables
            .blocks
            .by_name("bolt")
            .map(|b| b.description.as_str()),
        Some("M8")
    );
    // A chunk file each for the model, the sheet and the block; the empty
    // sheet has none.
    assert_eq!(saved.references().len(), 3);

    // A design of one file: the entities in the manifest.
    let inline = save_inline(&d);
    assert!(inline.references().is_empty());
    assert!(
        inline
            .model
            .iter()
            .all(|c| c.sha256.is_none() && c.entities.is_some())
    );
    let text = serde_json::to_string(&inline).unwrap();
    let read: SavedDrafting = serde_json::from_str(&text).unwrap();
    let back = load(&read, None, None).unwrap();
    assert!(back == d);
    // A seed behind the handles in use is moved past them.
    let mut behind = inline.clone();
    behind.handseed = Default::default();
    let back = load(&behind, None, None).unwrap();
    assert_eq!(back.seed, d.seed);
}

#[test]
fn damaged_and_missing_chunk_files_are_refused_in_words() {
    let d = drawing(3000);
    let store = MemoryChunkStore::new();
    let (saved, _) = save(&d, &store, &mut SaveCache::new()).unwrap();
    let sha: Sha256 = saved.model[1].sha256.as_deref().unwrap().parse().unwrap();
    let good = store.get(&sha).unwrap().unwrap();
    let message = |saved: &SavedDrafting, store: Option<&dyn ChunkStore>| {
        load(saved, store, None).unwrap_err().message
    };

    // Damaged: its content is not its name.
    let mut bad = good.clone();
    bad[40] ^= 1;
    store.overwrite(&sha, &bad);
    assert_eq!(
        message(&saved, Some(&store)),
        "A drafting chunk of the design is damaged"
    );
    // Missing.
    store.take(&sha);
    let err = load(&saved, Some(&store), None).unwrap_err();
    assert_eq!(err.message, "A drafting chunk of the design is missing");
    assert_eq!(err.detail, chunk_path(&sha));
    // Not with the design at all.
    store.overwrite(&sha, &good);
    assert_eq!(
        message(&saved, None),
        "The design's drafting chunks are not with it"
    );
    // As many entities as the manifest says.
    let mut wrong = saved.clone();
    wrong.model[1].count += 1;
    assert_eq!(
        message(&wrong, Some(&store)),
        "A drafting chunk of the design is damaged"
    );
    // A name that is no SHA-256.
    let mut wrong = saved.clone();
    wrong.model[0].sha256 = Some("1234".to_string());
    assert_eq!(
        message(&wrong, Some(&store)),
        "A drafting chunk of the design is damaged"
    );
    // A handle in two spaces.
    let mut wrong = saved.clone();
    wrong
        .papers
        .insert("Sheet".to_string(), vec![saved.model[2].clone()]);
    assert_eq!(
        message(&wrong, Some(&store)),
        "The design's drafting uses a handle twice"
    );
    // Saved by a newer MitCad.
    let mut newer = saved.clone();
    newer.version += 1;
    assert_eq!(
        message(&newer, Some(&store)),
        "The design's drafting was saved by a newer MitCad"
    );
    // A file that is not a chunk.
    let other = br#"{"format":"something else","version":1,"entities":[]}"#;
    let err = decode_chunk(other).unwrap_err();
    assert_eq!(err.message, "A drafting chunk of the design is not one");
    // And all is well with the good file back.
    assert!(load(&saved, Some(&store), None).unwrap() == d);
}

#[test]
fn a_file_taken_from_the_store_is_written_again() {
    let d = drawing(2000);
    let store = MemoryChunkStore::new();
    let mut cache = SaveCache::new();
    let (saved, _) = save(&d, &store, &mut cache).unwrap();
    let sha: Sha256 = saved.model[0].sha256.as_deref().unwrap().parse().unwrap();
    store.take(&sha);
    let (again, report) = save(&d, &store, &mut cache).unwrap();
    assert_eq!((report.encoded, report.written), (1, 1));
    assert_eq!(again, saved);
    assert!(store.contains(&sha).unwrap());
}

#[test]
fn raw_objects_are_saved_in_chunk_files_of_their_own() {
    let mut d = full_drawing();
    let first = d.seed.peek().0;
    for i in 0..3u64 {
        let object = RawObject {
            kind: "XRECORD".to_string(),
            handle: Handle(first + i),
            groups: vec![
                RawGroup::new(330, "C"),
                RawGroup::new(100, "AcDbXrecord"),
                RawGroup::new(1, format!("value {i}")),
            ],
        };
        d.seed.reserve(object.handle);
        d.objects.push(object);
    }
    let store = MemoryChunkStore::new();
    let mut cache = SaveCache::new();
    let (saved, _) = save(&d, &store, &mut cache).unwrap();
    assert_eq!(saved.objects.len(), 1);
    assert_eq!(saved.objects[0].count, 3);
    // The model's, the sheet's, the block's and the objects' files.
    assert_eq!(saved.references().len(), 4);
    assert!(!saved.is_inline());
    let sha: Sha256 = saved.objects[0].sha256.as_deref().unwrap().parse().unwrap();
    let bytes = store.get(&sha).unwrap().unwrap();
    let text = String::from_utf8(bytes.clone()).unwrap();
    assert_eq!(
        text.lines().next().unwrap(),
        r#"{"format":"mitcad-drafting-objects","version":2,"objects":["#
    );
    assert_eq!(decode_objects(&bytes).unwrap().len(), 3);
    let err = decode_chunk(&bytes).unwrap_err();
    assert_eq!(err.message, "A drafting chunk of the design is not one");
    let back = load(&saved, Some(&store), None).unwrap();
    assert!(back == d);
    // Nothing changed: nothing written again.
    let (_, report) = save(&d, &store, &mut cache).unwrap();
    assert_eq!((report.encoded, report.written), (0, 0));

    // A design of one file keeps them in the manifest.
    let inline = save_inline(&d);
    assert!(inline.is_inline());
    let text = serde_json::to_string(&inline).unwrap();
    assert!(
        text.contains(r#""objects":[{"count":3,"objects":[{"type":"XRECORD","handle":"#),
        "{text}"
    );
    let read: SavedDrafting = serde_json::from_str(&text).unwrap();
    assert!(load(&read, None, None).unwrap() == d);

    // An object with an entity's handle is refused.
    let mut wrong = inline.clone();
    let taken = d.model.handles()[0];
    if let Some(objects) = &mut wrong.objects[0].objects {
        objects[0].handle = taken;
    }
    assert_eq!(
        load(&wrong, None, None).unwrap_err().message,
        "The design's drafting uses a handle twice"
    );
}

#[test]
fn a_saved_form_of_the_first_version_still_loads() {
    let d = drawing(50);
    let mut value = serde_json::to_value(save_inline(&d)).unwrap();
    value["version"] = serde_json::json!(1);
    // The first version had none of the later fields.
    assert!(value.get("objects").is_none(), "left out when empty");
    let old: SavedDrafting = serde_json::from_value(value).unwrap();
    assert!(load(&old, None, None).unwrap() == d);

    // A chunk file of the first version.
    let all: Vec<Entity> = d.model.iter().map(|e| (**e).clone()).collect();
    let text = String::from_utf8(encode_chunk(&all).unwrap()).unwrap();
    let old = text.replacen("\"version\":2", "\"version\":1", 1);
    assert_eq!(decode_chunk(old.as_bytes()).unwrap(), all);
    let newer = text.replacen("\"version\":2", "\"version\":3", 1);
    assert_eq!(
        decode_chunk(newer.as_bytes()).unwrap_err().message,
        "A drafting chunk of the design was saved by a newer MitCad"
    );
}

#[test]
fn a_saved_form_of_version_2_loads_in_millimetres_with_its_chain_named_center() {
    let mut d = drawing(20);
    // What a new drawing had before mitcad#4900: `CHAIN`, no standard name.
    let chain = d.tables.linetypes.by_name("CENTER").unwrap().handle;
    {
        let lt = d.tables_mut().linetypes.get_mut(chain).unwrap();
        lt.name = "CHAIN".to_string();
        lt.pattern = crate::tables::OLD_CHAIN.1.to_vec();
    }
    let mut value = serde_json::to_value(save_inline(&d)).unwrap();
    value["version"] = serde_json::json!(2);
    value.as_object_mut().unwrap().remove("header");
    let old: SavedDrafting = serde_json::from_value(value).unwrap();
    let back = load(&old, None, None).unwrap();
    assert_eq!(
        *back.header,
        crate::header::Header::default(),
        "millimetres"
    );
    let center = back.tables.linetypes.get(chain).unwrap();
    assert_eq!(center.name, "CENTER");
    assert_eq!(center.pattern, crate::tables::OLD_CHAIN.1);
    assert_eq!(back.model, d.model, "the entities as they were");

    // The saved form of now keeps a `CHAIN` of its own (a file's) and the
    // header.
    let mut inches = d.clone();
    inches.header_mut().units = crate::units::DrawingUnits::of(crate::units::Units::Inches);
    let saved = save_inline(&inches);
    assert_eq!(saved.version, crate::save::DRAFTING_VERSION);
    let json = serde_json::to_value(&saved).unwrap();
    assert_eq!(json["header"]["unit"], "inches");
    let back = load(&saved, None, None).unwrap();
    assert_eq!(back.tables.linetypes.get(chain).unwrap().name, "CHAIN");
    assert_eq!(back, inches);
}
