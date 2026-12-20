// SPDX-License-Identifier: MIT
//! A layout's paper read as its sheet's size and written back
//! (mitcad#5032): the paper size (DXF 44, 45) turned by its rotation
//! (73), in millimeters, in inches where a layout plotted in inches gives
//! a size too small for millimeters, the limits where no size is given,
//! nothing where neither is; a new layout written with its sheet's paper
//! and limits, a file's layout written back as it was, or with its
//! paper and limits changed and the rest of its plot settings kept.

use super::tests::dxf;
use super::{
    LayoutOut, LayoutPaper, PaperOut, WriteOptions, layout_object, layout_paper, read, write_bytes,
};
use crate::entity::{EntityKind, Point};
use crate::handle::Handle;
use crate::plot::page_setup;
use crate::space::{Drafting, SpaceId};

/// A layout of a test file: its name and the groups (`code|value|…`) of
/// its plot settings and of its layout before its block record.
struct L<'a> {
    name: &'a str,
    plot: &'a str,
    layout: &'a str,
}

/// The handle of the `LAYOUT` object of a test file's layout `i`.
fn layout_handle(i: usize) -> Handle {
    Handle(0x104 + 0x10 * i as u64)
}

/// A file in a unit (`$INSUNITS`) with these layouts, each with a line on
/// its paper space: the first `*Paper_Space`, the next `*Paper_Space0`, …
fn file(unit: i64, layouts: &[L<'_>]) -> Vec<u8> {
    // The pieces' lines, read by `dxf`, which keeps empty values
    // (mitcad#5066).
    let mut parts: Vec<String> = Vec::new();
    let mut add = |text: &str| parts.push(text.to_owned());
    add(&format!(
        "0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|{unit}|0|ENDSEC"
    ));
    let block = |i: usize| {
        if i == 0 {
            "*Paper_Space".to_string()
        } else {
            format!("*Paper_Space{}", i - 1)
        }
    };
    add("0|SECTION|2|TABLES|0|TABLE|2|BLOCK_RECORD|5|1|70|3");
    for i in 0..layouts.len() {
        let record = 0x100 + 0x10 * i;
        add(&format!(
            "0|BLOCK_RECORD|5|{record:X}|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord
             2|{}|340|{:X}",
            block(i),
            record + 4
        ));
    }
    add("0|ENDTAB|0|ENDSEC|0|SECTION|2|BLOCKS");
    for i in 0..layouts.len() {
        let record = 0x100 + 0x10 * i;
        add(&format!(
            "0|BLOCK|5|{:X}|330|{record:X}|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|{}
             70|0|10|0|20|0|30|0
             0|LINE|5|{:X}|330|{record:X}|100|AcDbEntity|67|1|8|0|100|AcDbLine
             10|10|20|10|30|0|11|50|21|10|31|0
             0|ENDBLK|5|{:X}|330|{record:X}|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd",
            record + 1,
            block(i),
            record + 2,
            record + 3
        ));
    }
    add("0|ENDSEC|0|SECTION|2|OBJECTS");
    for (i, l) in layouts.iter().enumerate() {
        let record = 0x100 + 0x10 * i;
        add(&format!(
            "0|LAYOUT|5|{:X}|100|AcDbPlotSettings|{}|100|AcDbLayout|1|{}|70|1|71|{}|{}
             330|{record:X}",
            record + 4,
            l.plot,
            l.name,
            i + 1,
            l.layout
        ));
    }
    add("0|ENDSEC|0|EOF");
    dxf(&parts.join("\n"))
}

fn near(paper: Option<LayoutPaper>, width: f64, height: f64, from_limits: bool) {
    let Some(paper) = paper else {
        panic!("no paper, not {width} x {height}");
    };
    assert!(
        (paper.width - width).abs() < 1e-9 && (paper.height - height).abs() < 1e-9,
        "{paper:?}, not {width} x {height}"
    );
    assert_eq!(paper.from_limits, from_limits, "{paper:?}");
}

/// An A1 sheet, A3 landscape and portrait (its paper turned a quarter),
/// A4 given portrait and turned to landscape, one with only its limits,
/// one with nothing.
fn millimeter_file() -> Vec<u8> {
    file(
        4,
        &[
            L {
                name: "A1",
                plot: "2|PDF writer|4|ISO_A1_(841.00_x_594.00_MM)|40|7.5|41|20|42|7.5|43|20
                       44|841|45|594|72|1|73|0",
                layout: "10|0|20|0|11|420|21|297",
            },
            L {
                name: "A3 landscape",
                plot: "44|420|45|297|72|1|73|0",
                layout: "10|0|20|0|11|420|21|297",
            },
            L {
                name: "A3 portrait",
                plot: "44|420|45|297|72|1|73|3",
                layout: "10|0|20|0|11|297|21|420",
            },
            L {
                name: "A4 turned",
                plot: "2|PDF writer|4|ISO_A4_(210.00_x_297.00_MM)|40|7.5|41|20|42|7.5|43|20
                       44|210|45|297|72|1|73|1",
                layout: "10|0|20|0|11|297|21|210",
            },
            L {
                name: "Limits",
                plot: "44|0|45|0|72|1|73|0",
                layout: "10|-10|20|-5|11|584|21|415",
            },
            L {
                name: "Nothing",
                plot: "72|1|73|0",
                layout: "12|0|22|0",
            },
        ],
    )
}

#[test]
fn a_layouts_paper_is_read_as_its_sheets_size() {
    let read = read(&millimeter_file()).unwrap();
    let names: Vec<&str> = read.layouts.iter().map(|l| l.name.as_str()).collect();
    assert_eq!(
        names,
        [
            "A1",
            "A3 landscape",
            "A3 portrait",
            "A4 turned",
            "Limits",
            "Nothing",
        ]
    );
    let paper = |i: usize| read.layouts[i].paper;
    near(paper(0), 841.0, 594.0, false);
    near(paper(1), 420.0, 297.0, false);
    near(paper(2), 297.0, 420.0, false);
    near(paper(3), 297.0, 210.0, false);
    // No paper size: the limits, 594 by 420 from their lower left.
    near(paper(4), 594.0, 420.0, true);
    assert_eq!(paper(5), None);
    // The margins stay with the layout's page setup.
    let d = &read.drafting;
    let a1 = layout_object(d, "*Paper_Space").expect("the A1 layout");
    assert_eq!(a1.handle, layout_handle(0));
    assert_eq!(layout_paper(d, a1), read.layouts[0].paper);
    let setup = page_setup(a1).unwrap();
    assert_eq!(setup.margins, [7.5, 20.0, 7.5, 20.0]);
    assert_eq!(setup.device, "PDF writer");
    assert_eq!(
        layout_object(d, "*paper_space0").map(|o| o.handle),
        Some(layout_handle(1))
    );
    assert!(layout_object(d, "P1").is_none(), "made in MitCad");
}

#[test]
fn an_inch_files_layouts_are_read_in_millimeters() {
    let bytes = file(
        1,
        &[
            // ANSI D, given in millimeters as files have it, turned.
            L {
                name: "D",
                plot: "4|ANSI_D_(22.00_x_34.00_Inches)|44|558.8|45|863.6|72|0|73|1",
                layout: "10|0|20|0|11|34|21|22",
            },
            // ANSI B given in inches by its writer.
            L {
                name: "B",
                plot: "44|11|45|17|72|0|73|1",
                layout: "10|0|20|0|11|17|21|11",
            },
            // Only the limits, in the drawing's inches.
            L {
                name: "Limits",
                plot: "72|0|73|0",
                layout: "10|0|20|0|11|17|21|11",
            },
        ],
    );
    let read = read(&bytes).unwrap();
    near(read.layouts[0].paper, 863.6, 558.8, false);
    near(read.layouts[1].paper, 431.8, 279.4, false);
    near(read.layouts[2].paper, 431.8, 279.4, true);
}

/// A drawing with a line on the paper space `P1`, in a unit.
fn drawing_with_paper(unit: i64) -> Drafting {
    let header = format!("0|SECTION|2|HEADER|9|$INSUNITS|70|{unit}|0|ENDSEC|0|EOF");
    let mut d = read(&dxf(&header)).unwrap().drafting;
    d.papers.insert("P1".to_string(), Default::default());
    let common = d.new_common();
    d.add(
        &SpaceId::Paper("P1".to_string()),
        common,
        EntityKind::Point(Point {
            at: [10.0, 10.0],
            angle: 0.0,
        }),
    )
    .unwrap();
    d
}

fn a2() -> PaperOut {
    PaperOut {
        width: 594.0,
        height: 420.0,
        standard: "A2".to_string(),
        inches: false,
    }
}

fn layout_value(o: &crate::raw::RawObject, code: i32, after_layout: bool) -> Option<String> {
    let at = o
        .groups
        .iter()
        .position(|g| g.0 == 100 && g.1.trim() == "AcDbLayout")
        .unwrap();
    let groups = if after_layout {
        &o.groups[at + 1..]
    } else {
        &o.groups[..at]
    };
    groups
        .iter()
        .find(|g| g.0 == code)
        .map(|g| g.1.trim().to_string())
}

#[test]
fn a_new_sheets_size_is_written_as_its_layouts_paper() {
    for (unit, per_mm) in [(4, 1.0), (1, 1.0 / 25.4)] {
        let d = drawing_with_paper(unit);
        let options = WriteOptions {
            layouts: vec![LayoutOut {
                key: "P1".to_string(),
                name: "Plan".to_string(),
                viewports: None,
                paper: Some(a2()),
            }],
            ..Default::default()
        };
        let bytes = write_bytes(&d, &options);
        let text = String::from_utf8_lossy(&bytes);
        assert!(text.contains("ISO_A2_(594.00_x_420.00_MM)"));
        let back = read(&bytes).unwrap();
        let plan = back.layouts.iter().find(|l| l.name == "Plan").unwrap();
        near(plan.paper, 594.0, 420.0, false);
        // Its limits are the sheet, in the drawing's unit.
        let o = layout_object(&back.drafting, &plan.key).unwrap();
        let limit = |code| {
            layout_value(o, code, true)
                .and_then(|v| v.parse::<f64>().ok())
                .unwrap()
        };
        assert!((limit(11) - 594.0 * per_mm).abs() < 1e-9, "{}", limit(11));
        assert!((limit(21) - 420.0 * per_mm).abs() < 1e-9, "{}", limit(21));
        assert_eq!(layout_value(o, 72, false).as_deref(), Some("1"));
    }
    // An inch size is plotted in inches.
    let d = drawing_with_paper(1);
    let options = WriteOptions {
        layouts: vec![LayoutOut {
            key: "P1".to_string(),
            name: "Plan".to_string(),
            viewports: None,
            paper: Some(PaperOut {
                width: 279.4,
                height: 431.8,
                standard: "ANSI_B".to_string(),
                inches: true,
            }),
        }],
        ..Default::default()
    };
    let back = read(&write_bytes(&d, &options)).unwrap();
    let o = layout_object(&back.drafting, &back.layouts[0].key).unwrap();
    assert_eq!(layout_value(o, 72, false).as_deref(), Some("0"));
    assert_eq!(
        layout_value(o, 4, false).as_deref(),
        Some("ANSI_B_(11.00_x_17.00_Inches)")
    );
    near(back.layouts[0].paper, 279.4, 431.8, false);
}

#[test]
fn a_files_layout_keeps_its_plot_settings_unless_its_size_is_changed() {
    let first = read(&millimeter_file()).unwrap();
    let d = &first.drafting;
    let original = |i: usize| {
        d.objects
            .get(layout_handle(i))
            .map(|o| o.groups.clone())
            .unwrap()
    };
    let layout = |key: &str, name: &str, paper: Option<PaperOut>| LayoutOut {
        key: key.to_string(),
        name: name.to_string(),
        viewports: None,
        paper,
    };
    // Its size not changed: every layout as the file had it.
    let options = WriteOptions {
        layouts: vec![
            layout("*Paper_Space", "A1", None),
            layout("*Paper_Space2", "A4 turned", None),
        ],
        ..Default::default()
    };
    let same = read(&write_bytes(d, &options)).unwrap();
    for i in 0..6 {
        let back = same.drafting.objects.get(layout_handle(i)).unwrap();
        assert_eq!(back.groups, original(i), "layout {i}");
    }

    // The turned A4 made A2: its paper as it lies before the turn, its
    // name and limits; the device, margins, units and rotation the file's.
    let options = WriteOptions {
        layouts: vec![layout("*Paper_Space2", "A4 turned", Some(a2()))],
        ..Default::default()
    };
    let changed = read(&write_bytes(d, &options)).unwrap();
    let o = changed.drafting.objects.get(layout_handle(3)).unwrap();
    let value = |code, after| layout_value(o, code, after).unwrap();
    assert_eq!(value(44, false), "420.0");
    assert_eq!(value(45, false), "594.0");
    assert_eq!(value(4, false), "ISO_A2_(420.00_x_594.00_MM)");
    assert_eq!(value(73, false), "1");
    assert_eq!(value(72, false), "1");
    assert_eq!(value(11, true), "594.0");
    assert_eq!(value(21, true), "420.0");
    let setup = page_setup(o).unwrap();
    assert_eq!(setup.device, "PDF writer");
    assert_eq!(setup.margins, [7.5, 20.0, 7.5, 20.0]);
    let turned = changed
        .layouts
        .iter()
        .find(|l| l.name == "A4 turned")
        .unwrap();
    near(turned.paper, 594.0, 420.0, false);
    // The other layouts as they were.
    let a1 = changed.drafting.objects.get(layout_handle(0)).unwrap();
    assert_eq!(a1.groups, original(0));
    // A layout without a paper size or limits gets both.
    let options = WriteOptions {
        layouts: vec![layout("*Paper_Space4", "Nothing", Some(a2()))],
        ..Default::default()
    };
    let filled = read(&write_bytes(d, &options)).unwrap();
    let nothing = filled.layouts.iter().find(|l| l.name == "Nothing").unwrap();
    near(nothing.paper, 594.0, 420.0, false);
    let o = filled.drafting.objects.get(layout_handle(5)).unwrap();
    assert_eq!(layout_value(o, 11, true).as_deref(), Some("594.0"));
    assert_eq!(
        o.groups.last().map(|g| g.0),
        Some(330),
        "the block record's handle stays last"
    );
}
