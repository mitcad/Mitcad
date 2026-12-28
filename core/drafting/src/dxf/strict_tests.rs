// SPDX-License-Identifier: MIT
//! What a strict DXF reader needs of a written file (mitcad#5033), found
//! by opening the writer's files in such a reader: each layer's plot style
//! (DXF 390) with the plot style name dictionary it names, each class's
//! instance count (DXF 91) from R2004 on, the annotation scale and the
//! model space's line type scaling in the variable dictionary rather than
//! the header, where such a reader calls them unknown, a hatch's pixel
//! size, and annotative texts' and hatches' context data in the shape
//! such a reader takes, each made one at its own representation's scale
//! (mitcad#5085).

use super::tests::dxf;
use super::write_tests::{hatch, text, two_scales};
use super::{WriteOptions, read, write};
use crate::annotation::{AnnoScale, Annotative, ScaleRep, at_representation};
use crate::blocks::Originals;
use crate::entity::{EntityKind, HatchEdge, Insert, Line, MText, PatternLine};
use crate::space::{Drafting, SpaceId};

/// A written file's records: each kind with its groups.
fn records(text: &str) -> Vec<(String, Vec<(i32, String)>)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<(String, Vec<(i32, String)>)> = Vec::new();
    for pair in lines.chunks(2) {
        let [code, value] = pair else {
            continue;
        };
        let code: i32 = code.trim().parse().expect("a group code");
        if code == 0 {
            out.push((value.to_string(), Vec::new()));
        } else if let Some(last) = out.last_mut() {
            last.1.push((code, value.to_string()));
        }
    }
    out
}

fn value(groups: &[(i32, String)], code: i32) -> Option<&str> {
    groups.iter().find(|g| g.0 == code).map(|g| g.1.as_str())
}

/// The records of a kind.
fn of_kind<'r>(
    records: &'r [(String, Vec<(i32, String)>)],
    kind: &str,
) -> Vec<&'r [(i32, String)]> {
    records
        .iter()
        .filter(|r| r.0 == kind)
        .map(|r| r.1.as_slice())
        .collect()
}

/// A drawing read from a file with only its version.
fn of_version(version: &str) -> Drafting {
    read(&dxf(&format!(
        "0|SECTION|2|HEADER|9|$ACADVER|1|{version}|0|ENDSEC|0|EOF"
    )))
    .unwrap()
    .drafting
}

/// Every layer names the default plot style of the root's plot style name
/// dictionary, a placeholder: without DXF 390 a strict reader discards
/// the drawing ("Did not receive PlotStyleName").
#[test]
fn every_layer_names_the_default_plot_style() {
    for d in [Drafting::new(), of_version("AC1015")] {
        let text = write(&d, &WriteOptions::default());
        let all = records(&text);
        let root = all
            .iter()
            .find(|r| r.0 == "DICTIONARY" && value(&r.1, 330) == Some("0"))
            .expect("the root dictionary");
        let names: Vec<&str> = root
            .1
            .iter()
            .filter(|g| g.0 == 3)
            .map(|g| g.1.as_str())
            .collect();
        let at = names
            .iter()
            .position(|n| *n == "ACAD_PLOTSTYLENAME")
            .expect("the plot style name dictionary");
        let dict_handle = root
            .1
            .iter()
            .filter(|g| g.0 == 350)
            .nth(at)
            .unwrap()
            .1
            .clone();
        let dict = of_kind(&all, "ACDBDICTIONARYWDFLT");
        assert_eq!(dict.len(), 1);
        assert_eq!(value(dict[0], 5), Some(dict_handle.as_str()));
        let default = value(dict[0], 340).expect("its default").to_string();
        assert_eq!(value(dict[0], 3), Some("Normal"));
        assert_eq!(value(dict[0], 350), Some(default.as_str()));
        let holders = of_kind(&all, "ACDBPLACEHOLDER");
        assert_eq!(holders.len(), 1);
        assert_eq!(value(holders[0], 5), Some(default.as_str()));
        let layers = of_kind(&all, "LAYER");
        assert!(!layers.is_empty());
        for layer in layers {
            // After the line weight, as the reference order has it.
            let codes: Vec<i32> = layer.iter().map(|g| g.0).collect();
            let weight = codes.iter().position(|c| *c == 370).expect("370");
            assert_eq!(codes.get(weight + 1), Some(&390), "{layer:?}");
            assert_eq!(value(layer, 390), Some(default.as_str()), "{layer:?}");
        }
        let classes: Vec<&str> = of_kind(&all, "CLASS")
            .into_iter()
            .filter_map(|c| value(c, 1))
            .collect();
        assert!(classes.contains(&"ACDBDICTIONARYWDFLT"), "{classes:?}");
        assert!(classes.contains(&"ACDBPLACEHOLDER"), "{classes:?}");

        // Read back and written again: the file's dictionary, no second.
        let back = read(text.as_bytes()).unwrap();
        let again = write(&back.drafting, &WriteOptions::default());
        let all = records(&again);
        assert_eq!(of_kind(&all, "ACDBDICTIONARYWDFLT").len(), 1);
        assert_eq!(of_kind(&all, "ACDBPLACEHOLDER").len(), 1);
        for layer in of_kind(&all, "LAYER") {
            assert_eq!(value(layer, 390), Some(default.as_str()), "{layer:?}");
        }
    }
}

/// A file's own plot style of a layer is written back as it was.
#[test]
fn a_layer_s_own_plot_style_is_kept() {
    let file = "
        0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|0|ENDSEC
        0|SECTION|2|TABLES
        0|TABLE|2|LAYER|5|2|330|0|100|AcDbSymbolTable|70|1
        0|LAYER|5|10|330|2|100|AcDbSymbolTableRecord|100|AcDbLayerTableRecord|2|0|70|0
        62|7|6|Continuous|370|-3|390|F
        0|ENDTAB|0|ENDSEC
        0|SECTION|2|OBJECTS
        0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_PLOTSTYLENAME|350|E
        0|ACDBDICTIONARYWDFLT|5|E|330|C|100|AcDbDictionary|281|1|3|Normal|350|F|3|Thin|350|20
        100|AcDbDictionaryWithDefault|340|F
        0|ACDBPLACEHOLDER|5|F|330|E
        0|ACDBPLACEHOLDER|5|20|330|E
        0|ENDSEC|0|EOF";
    let d = read(&dxf(file)).unwrap().drafting;
    let text = write(&d, &WriteOptions::default());
    let all = records(&text);
    assert_eq!(of_kind(&all, "ACDBDICTIONARYWDFLT").len(), 1, "the file's");
    let layers = of_kind(&all, "LAYER");
    assert_eq!(layers.len(), 1);
    assert_eq!(value(layers[0], 390), Some("F"));
}

/// From R2004 (AC1018) on a class has its instance count, DXF 91, after
/// its flags (a strict reader: "Group 91 (db instance count) expected");
/// an R2000 file's classes have none.
#[test]
fn classes_have_their_instance_count_from_r2004() {
    for (version, counted) in [("AC1027", true), ("AC1018", true), ("AC1015", false)] {
        let text = write(&of_version(version), &WriteOptions::default());
        let all = records(&text);
        let classes = of_kind(&all, "CLASS");
        assert!(!classes.is_empty(), "{version}");
        for class in classes {
            let codes: Vec<i32> = class.iter().map(|g| g.0).collect();
            if counted {
                let flags = codes.iter().position(|c| *c == 90).expect("90");
                assert_eq!(codes.get(flags + 1), Some(&91), "{version}: {class:?}");
            } else {
                assert!(!codes.contains(&91), "{version}: {class:?}");
            }
        }
    }
}

/// A file's own classes follow the version written: an R2004 class's
/// instance count is left out of an R2000 file (a strict reader: "Group
/// 280 (was-a-zombie-flag) expected") and an R2000 class gets one in an
/// R2013 file.
#[test]
fn a_file_s_classes_take_the_version_s_layout() {
    for (version, file_has, counted) in [("AC1015", true, false), ("AC1027", false, true)] {
        let count = if file_has { "91|3|" } else { "" };
        let d = read(&dxf(&format!(
            "0|SECTION|2|HEADER|9|$ACADVER|1|{version}|0|ENDSEC\n\
             0|SECTION|2|CLASSES|0|CLASS|1|MITCADTHING|2|MitCadThing|3|MitCad test|90|0|{count}280|0|281|0\n\
             0|ENDSEC|0|EOF"
        )))
        .unwrap()
        .drafting;
        let all = records(&write(&d, &WriteOptions::default()));
        let class = of_kind(&all, "CLASS")
            .into_iter()
            .find(|c| value(c, 1) == Some("MITCADTHING"))
            .expect("the file's class");
        let codes: Vec<i32> = class.iter().map(|g| g.0).collect();
        if counted {
            assert_eq!(codes, [1, 2, 3, 90, 91, 280, 281], "{version}");
        } else {
            assert_eq!(codes, [1, 2, 3, 90, 280, 281], "{version}");
        }
    }
}

/// A dimension's version (280, first in `AcDbDimension`, R2010 on) read
/// from a file is written back only from R2010 on: an R2000 reader
/// discards the drawing at it ("Unexpected DXF group code: 280"). It is
/// written once and first: a strict reader discards the drawing when it
/// comes after the other groups. The dimension reads back the same.
#[test]
fn a_dimension_s_version_is_written_from_r2010() {
    for (version, kept) in [
        ("AC1015", false),
        ("AC1024", true),
        ("AC1027", true),
        ("AC1032", true),
    ] {
        let d = read(&dxf(&format!(
            "0|SECTION|2|HEADER|9|$ACADVER|1|{version}|0|ENDSEC\n\
             0|SECTION|2|ENTITIES|0|DIMENSION|5|30|8|0|100|AcDbEntity|100|AcDbDimension\n\
             280|0|10|10|20|5|30|0|11|5|21|6|31|0|70|1|71|5|3|Standard\n\
             100|AcDbAlignedDimension|13|0|23|0|33|0|14|10|24|0|34|0\n\
             0|ENDSEC|0|EOF"
        )))
        .unwrap()
        .drafting;
        let written = write(&d, &WriteOptions::default());
        let all = records(&written);
        let dims = of_kind(&all, "DIMENSION");
        assert_eq!(dims.len(), 1, "{version}");
        let codes: Vec<i32> = dims[0].iter().map(|g| g.0).collect();
        let subclass = dims[0]
            .iter()
            .position(|g| g.0 == 100 && g.1 == "AcDbDimension")
            .expect("AcDbDimension");
        assert_eq!(
            codes.get(subclass + 1) == Some(&280),
            kept,
            "{version}: {:?}",
            dims[0]
        );
        if kept {
            assert_eq!(value(dims[0], 280).map(str::trim), Some("0"), "{version}");
            let versions = codes.iter().filter(|c| **c == 280).count();
            assert_eq!(versions, 1, "{version}: {codes:?}");
            // Read again, the same dimension.
            let again = read(written.as_bytes()).unwrap().drafting;
            let dimension = |d: &Drafting| (**d.model.iter().next().unwrap()).clone();
            assert!(matches!(dimension(&d).kind, EntityKind::Dimension(_)));
            assert_eq!(dimension(&again), dimension(&d), "{version}");
        }
    }
}

/// `$CANNOSCALE` and `$MSLTSCALE` are written as the variable
/// dictionary's `CANNOSCALE` and `MSLTSCALE`, not in the header (a strict
/// reader: "Unknown header variable … ignored"), and read back from it;
/// written again, the file's objects carry the values now.
#[test]
fn the_annotation_scale_and_msltscale_are_dictionary_variables() {
    let mut d = Drafting::new();
    d.header_mut().cannoscale = "1:50".to_string();
    d.header_mut().msltscale = false;
    let text = write(&d, &WriteOptions::default());
    assert!(!text.contains("$CANNOSCALE"), "not in the header");
    assert!(!text.contains("$MSLTSCALE"), "not in the header");
    let all = records(&text);
    let vars = of_kind(&all, "DICTIONARYVAR");
    assert_eq!(vars.len(), 2);
    let named = |all: &[(String, Vec<(i32, String)>)], name: &str| -> String {
        let dict = all
            .iter()
            .filter(|r| r.0 == "DICTIONARY")
            .find_map(|r| {
                let groups = &r.1;
                let at = groups.iter().position(|g| g.0 == 3 && g.1 == name)?;
                groups.get(at + 1).map(|g| g.1.clone())
            })
            .expect("an entry of the name");
        let var = all
            .iter()
            .find(|r| r.0 == "DICTIONARYVAR" && value(&r.1, 5) == Some(dict.as_str()))
            .expect("its object");
        assert_eq!(value(&var.1, 100), Some("DictionaryVariables"));
        value(&var.1, 1).unwrap_or_default().to_string()
    };
    assert_eq!(named(&all, "CANNOSCALE"), "1:50");
    assert_eq!(named(&all, "MSLTSCALE"), "0");
    assert!(
        all.iter().any(|r| r.0 == "DICTIONARY"
            && r.1
                .iter()
                .any(|g| g.0 == 3 && g.1 == "ACAD_VARIABLEDICTIONARY")),
        "named by the root"
    );

    // Read back from the dictionary; changed and written again, the
    // file's objects with the values now, no second of either.
    let mut back = read(text.as_bytes()).unwrap().drafting;
    assert_eq!(back.header.cannoscale, "1:50");
    assert!(!back.header.msltscale);
    back.header_mut().cannoscale = "1:20".to_string();
    back.header_mut().msltscale = true;
    let again = write(&back, &WriteOptions::default());
    let all = records(&again);
    assert_eq!(of_kind(&all, "DICTIONARYVAR").len(), 2);
    assert_eq!(named(&all, "CANNOSCALE"), "1:20");
    assert_eq!(named(&all, "MSLTSCALE"), "1");
    let third = read(again.as_bytes()).unwrap().drafting;
    assert_eq!(third.header.cannoscale, "1:20");
    assert!(third.header.msltscale);
}

/// A header's own `$CANNOSCALE` (an older file's) wins over the variable
/// dictionary's.
#[test]
fn the_header_s_annotation_scale_wins() {
    let file = "
        0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$CANNOSCALE|2|1:5|0|ENDSEC
        0|SECTION|2|OBJECTS
        0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_VARIABLEDICTIONARY|350|D
        0|DICTIONARY|5|D|330|C|100|AcDbDictionary|281|1|3|CANNOSCALE|350|E
        0|DICTIONARYVAR|5|E|330|D|100|DictionaryVariables|280|0|1|1:100
        0|ENDSEC|0|EOF";
    let d = read(&dxf(file)).unwrap().drafting;
    assert_eq!(d.header.cannoscale, "1:5");
    let file = file.replace("9|$CANNOSCALE|2|1:5|", "");
    let d = read(&dxf(&file)).unwrap().drafting;
    assert_eq!(d.header.cannoscale, "1:100");
}

/// The groups after a context data object's scale (DXF 340).
fn after_scale(groups: &[(i32, String)]) -> Vec<i32> {
    let at = groups.iter().position(|g| g.0 == 340).expect("its scale");
    groups[at + 1..].iter().map(|g| g.0).collect()
}

/// A hatch's pixel size (DXF 47) before its seed points when a loop is
/// derived ("expected group code 47"), and not otherwise ("expected group
/// code 98"); annotative texts', multiline texts' and hatches' context
/// data in the groups a strict reader takes: a text's without its height
/// and width factor ("Missing DXF group code: 1"), a multiline text's in
/// three dimensions with its place twice, its extents and no columns
/// ("Missing DXF group code: 32"), a hatch's with its subclass and pattern
/// lines ("Class separator for class AcDbHatchObjectContextData
/// expected").
#[test]
fn hatches_and_annotative_context_data_take_a_strict_reader_s_shape() {
    let mut d = Drafting::new();
    let mut common = d.new_common();
    common.annotative = Some(Box::new(two_scales()));
    let mut words = text([10.0, 20.0], "NOTE");
    if let EntityKind::Text(t) = &mut words {
        t.style = d.tables.current_text_style;
    }
    d.add(&SpaceId::Model, common.clone(), words).unwrap();
    let note = MText {
        at: [10.0, 120.0],
        height: 2.5,
        width: 70.0,
        attachment: 1,
        rotation: 0.0,
        style: d.tables.current_text_style,
        text: "WELD".to_string(),
        line_spacing: 1.0,
        ..Default::default()
    };
    d.add(&SpaceId::Model, common.clone(), EntityKind::MText(note))
        .unwrap();
    let mut fill = hatch(vec![
        HatchEdge::Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        },
        HatchEdge::Line {
            start: [10.0, 0.0],
            end: [0.0, 0.0],
        },
    ]);
    if let EntityKind::Hatch(h) = &mut fill {
        h.pattern = "ANSI31".to_string();
        h.solid = false;
        h.associative = true;
        // A loop the hatch command found: external, derived, outermost.
        h.loops[0].flags = 1 | 4 | 16;
        h.seeds = vec![[5.0, 0.0]];
        h.pattern_lines = vec![PatternLine {
            angle: std::f64::consts::FRAC_PI_4,
            base: [0.0, 0.0],
            offset: [-2.25, 2.25],
            dashes: vec![1.0, -0.5],
        }];
    }
    d.add(&SpaceId::Model, common, fill).unwrap();
    let written = write(&d, &WriteOptions::default());
    let all = records(&written);

    let hatches = of_kind(&all, "HATCH");
    assert_eq!(hatches.len(), 1);
    let codes: Vec<i32> = hatches[0].iter().map(|g| g.0).collect();
    let seeds = codes.iter().position(|c| *c == 98).expect("98");
    assert_eq!(codes[seeds - 1], 47, "{codes:?}");

    // A hatch with no derived loop (a file's, its loop only external) has
    // none.
    let mut plain = Drafting::new();
    let fill = hatch(vec![
        HatchEdge::Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        },
        HatchEdge::Line {
            start: [10.0, 0.0],
            end: [0.0, 0.0],
        },
    ]);
    let common = plain.new_common();
    plain.add(&SpaceId::Model, common, fill).unwrap();
    let plain_written = write(&plain, &WriteOptions::default());
    let plain_all = records(&plain_written);
    let plain_hatches = of_kind(&plain_all, "HATCH");
    assert_eq!(plain_hatches.len(), 1);
    let codes: Vec<i32> = plain_hatches[0].iter().map(|g| g.0).collect();
    assert!(codes.contains(&98) && !codes.contains(&47), "{codes:?}");

    let texts = of_kind(&all, "ACDB_TEXTOBJECTCONTEXTDATA_CLASS");
    assert_eq!(texts.len(), 2);
    for t in texts {
        assert_eq!(after_scale(t), [70, 50, 10, 20, 11, 21]);
    }
    let mtexts = of_kind(&all, "ACDB_MTEXTOBJECTCONTEXTDATA_CLASS");
    assert_eq!(mtexts.len(), 2);
    for m in mtexts {
        assert_eq!(
            after_scale(m),
            [70, 10, 20, 30, 11, 21, 31, 12, 22, 32, 40, 41, 42, 43, 71]
        );
    }
    let fills = of_kind(&all, "ACDB_HATCHSCALECONTEXTDATA_CLASS");
    assert_eq!(fills.len(), 2);
    for f in fills {
        assert_eq!(after_scale(f), [100, 78, 53, 43, 44, 45, 46, 79, 49, 49]);
        assert_eq!(
            f.iter().rfind(|g| g.0 == 100).map(|g| g.1.as_str()),
            Some("AcDbHatchObjectContextData")
        );
    }

    // Read back: the same scales, written again the same.
    let back = read(written.as_bytes()).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    let annotative = back
        .drafting
        .model
        .iter()
        .filter(|e| e.common.annotative.is_some())
        .count();
    assert_eq!(annotative, 3);
    let options = WriteOptions::default();
    let second = write(&back.drafting, &options);
    let third = read(second.as_bytes()).unwrap();
    assert_eq!(second, write(&third.drafting, &options));
}

/// A class's two context data objects, the default representation's
/// first: the groups after their scale.
fn default_and_other(all: &[(String, Vec<(i32, String)>)], class: &str) -> [Vec<(i32, String)>; 2] {
    let objects = of_kind(all, class);
    assert_eq!(objects.len(), 2, "{class}");
    let after = |flag: &str| -> Vec<(i32, String)> {
        let o = objects
            .iter()
            .find(|o| value(o, 290) == Some(flag))
            .unwrap_or_else(|| panic!("{class}: 290 {flag}"));
        let at = o.iter().position(|g| g.0 == 340).expect("its scale");
        o[at + 1..].to_vec()
    };
    [after("1"), after("0")]
}

/// The numbers of a code among groups.
fn reals(groups: &[(i32, String)], code: i32) -> Vec<f64> {
    groups
        .iter()
        .filter(|g| g.0 == code)
        .map(|g| g.1.trim().parse().expect("a number"))
        .collect()
}

/// Each made context data object is written from its representation
/// (mitcad#5085): of an annotative hatch, multiline text and block
/// reference at 1:10 (the default) and 1:20 (moved apart), the 1:20
/// object's pattern line offsets and dashes, sizes and scale factors are
/// twice the 1:10 one's, its place the representation's; the default's
/// are the entity's own. Read back, the drawing is the same; written
/// again, the file's objects are kept as they are. In `AC1027` and
/// `AC1015`.
#[test]
fn made_context_data_is_written_at_its_representation_s_scale() {
    for version in ["AC1027", "AC1015"] {
        let mut d = of_version(version);
        // The text's style is the drawing's Standard, as a file's is; a
        // file of a header alone has none, and the one the writer makes
        // for it would come back as another handle.
        let mut seed = d.seed;
        let standard = d
            .tables_mut()
            .add_text_style(&mut seed, "Standard")
            .unwrap();
        d.seed = seed;
        d.tables_mut().current_text_style = standard;
        let mut common = d.new_common();
        common.annotative = Some(Box::new(Annotative {
            scales: vec![
                ScaleRep::new(AnnoScale::new("1:10", 1.0, 10.0)),
                ScaleRep {
                    offset: Some([4.0, 2.0]),
                    ..ScaleRep::new(AnnoScale::new("1:20", 1.0, 20.0))
                },
            ],
        }));
        let note = MText {
            at: [10.0, 120.0],
            height: 2.5,
            width: 70.0,
            attachment: 1,
            rotation: 0.0,
            style: d.tables.current_text_style,
            text: "WELD".to_string(),
            line_spacing: 1.0,
            ..Default::default()
        };
        let m = d
            .add(&SpaceId::Model, common.clone(), EntityKind::MText(note))
            .unwrap();
        let mut fill = hatch(vec![
            HatchEdge::Line {
                start: [0.0, 0.0],
                end: [10.0, 0.0],
            },
            HatchEdge::Line {
                start: [10.0, 0.0],
                end: [0.0, 0.0],
            },
        ]);
        if let EntityKind::Hatch(h) = &mut fill {
            h.pattern = "ANSI31".to_string();
            h.solid = false;
            h.pattern_lines = vec![PatternLine {
                angle: 0.0,
                base: [1.0, 0.5],
                offset: [0.0, 3.0],
                dashes: vec![2.0, -1.0],
            }];
        }
        let h = d.add(&SpaceId::Model, common.clone(), fill).unwrap();
        let line_common = d.new_common();
        let line = d
            .add(
                &SpaceId::Model,
                line_common,
                EntityKind::Line(Line {
                    start: [0.0, 0.0],
                    end: [10.0, 0.0],
                }),
            )
            .unwrap();
        let (block, _) = d
            .define_block(
                &SpaceId::Model,
                "Mark",
                [0.0, 0.0],
                &[line],
                Originals::Delete,
            )
            .unwrap();
        let reference = Insert {
            block,
            at: [50.0, 50.0],
            scale: [1.0, 1.0],
            rotation: 0.0,
            columns: 1,
            rows: 1,
            column_spacing: 0.0,
            row_spacing: 0.0,
            attributes: Vec::new(),
            extent: None,
        };
        let r = d
            .add(&SpaceId::Model, common, EntityKind::Insert(reference))
            .unwrap();
        let written = write(&d, &WriteOptions::default());
        let all = records(&written);

        let twice = |pair: &[Vec<(i32, String)>; 2], code: i32| {
            let (one, two) = (reals(&pair[0], code), reals(&pair[1], code));
            assert!(!one.is_empty(), "{version} {code}");
            assert_eq!(one.len(), two.len(), "{version} {code}");
            for (a, b) in one.iter().zip(&two) {
                assert!((b - 2.0 * a).abs() < 1e-9, "{version} {code}: {a} {b}");
            }
        };
        let same = |pair: &[Vec<(i32, String)>; 2], code: i32| {
            assert_eq!(
                reals(&pair[0], code),
                reals(&pair[1], code),
                "{version} {code}"
            );
        };

        let fills = default_and_other(&all, "ACDB_HATCHSCALECONTEXTDATA_CLASS");
        assert_eq!(reals(&fills[0], 43), [1.0], "{version}");
        assert_eq!(reals(&fills[0], 44), [0.5], "{version}");
        assert_eq!(reals(&fills[0], 46), [3.0], "{version}");
        assert_eq!(reals(&fills[0], 49), [2.0, -1.0], "{version}");
        for code in [43, 44, 46, 49] {
            twice(&fills, code);
        }
        for code in [45, 53, 78, 79] {
            same(&fills, code);
        }

        let notes = default_and_other(&all, "ACDB_MTEXTOBJECTCONTEXTDATA_CLASS");
        assert_eq!(reals(&notes[0], 40), [70.0], "{version}");
        assert_eq!(reals(&notes[0], 41), [2.5], "{version}");
        for code in [40, 41, 42, 43] {
            twice(&notes, code);
        }
        for (code, at) in [(11, [10.0, 14.0]), (21, [120.0, 122.0])] {
            assert_eq!(reals(&notes[0], code), [at[0]], "{version} {code}");
            assert_eq!(reals(&notes[1], code), [at[1]], "{version} {code}");
        }

        let refs = default_and_other(&all, "ACDB_BLKREFOBJECTCONTEXTDATA_CLASS");
        assert_eq!(reals(&refs[0], 41), [1.0], "{version}");
        for code in [41, 42] {
            twice(&refs, code);
        }
        for (code, at) in [(10, [50.0, 54.0]), (20, [50.0, 52.0])] {
            assert_eq!(reals(&refs[0], code), [at[0]], "{version} {code}");
            assert_eq!(reals(&refs[1], code), [at[1]], "{version} {code}");
        }

        // Read back: the same objects at the same scales, each
        // representation as before.
        let back = read(written.as_bytes()).unwrap().drafting;
        for handle in [m, h] {
            let a = d.model.get(handle).unwrap();
            let b = back.model.get(handle).unwrap();
            assert_eq!(b.kind, a.kind, "{version}");
            assert_eq!(
                at_representation(b, 1).map(|e| e.kind),
                at_representation(a, 1).map(|e| e.kind),
                "{version}"
            );
        }
        for handle in [m, r] {
            let names: Vec<(String, Option<[f64; 2]>)> = back
                .model
                .get(handle)
                .unwrap()
                .common
                .annotative
                .as_ref()
                .expect("annotative")
                .scales
                .iter()
                .map(|s| (s.scale.name.clone(), s.offset))
                .collect();
            assert_eq!(
                names,
                [
                    ("1:10".to_string(), None),
                    ("1:20".to_string(), Some([4.0, 2.0])),
                ],
                "{version}"
            );
        }
        match &back.model.get(r).unwrap().kind {
            EntityKind::Insert(i) => {
                assert_eq!((i.at, i.scale), ([50.0, 50.0], [1.0, 1.0]), "{version}");
            }
            other => panic!("{version}: {other:?}"),
        }

        // Written again: the file's objects as they were.
        let again = records(&write(&back, &WriteOptions::default()));
        for class in [
            "ACDB_HATCHSCALECONTEXTDATA_CLASS",
            "ACDB_MTEXTOBJECTCONTEXTDATA_CLASS",
            "ACDB_BLKREFOBJECTCONTEXTDATA_CLASS",
        ] {
            assert_eq!(
                default_and_other(&again, class),
                default_and_other(&all, class),
                "{version} {class}"
            );
        }
    }
}
