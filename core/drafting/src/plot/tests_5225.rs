// SPDX-License-Identifier: MIT
//! Tests of mitcad#5225: plot style tables made, edited, written as
//! `.ctb` and `.stb` files and read back; a named table's styles added,
//! renamed and deleted; a drawing's named plot styles and its current
//! plot style; a drawing converted to named plot styles and back; a
//! layer's named style plotted; a sheet shown with its plot styles; the
//! mode, the names and a sheet's plot settings through DXF.

use std::collections::HashSet;

use serde_json::json;

use super::names::{
    convert_to_color, convert_to_named, current_style, ensure_style, find_style, set_current_style,
    style_name, style_names, style_ref_name, style_ref_of,
};
use super::*;
use crate::dxf::{LayoutOut, WriteOptions, read, write_bytes};
use crate::entity::{Color, Common, EntityKind, Line, PlotStyleRef};
use crate::rect::Rect;
use crate::render::{PenGroup, render_view};
use crate::store::Store;

fn edit(value: serde_json::Value) -> TableEdit {
    serde_json::from_value(value).unwrap()
}

#[test]
fn a_color_dependent_table_is_made_edited_written_and_read_back() {
    let mut ctb = PlotStyleTable::new_table("pens", TableKind::Color, "Pens").unwrap();
    assert_eq!(ctb.name, "pens.ctb");
    assert_eq!(ctb.styles.len(), 255);
    assert_eq!(ctb.styles[6].name, "Color_7");
    assert_eq!(ctb.styles[6], PlotStyle::object("Color_7"));
    ctb.edit(&edit(json!({
        "description": "Black pens",
        "styles": [
            {
                "style": 1, "color": "#000000", "lineweight": 0.7, "screening": 50,
                "dither": false, "grayscale": true, "pen": 3, "virtual_pen": 12,
                "linetype": 2, "adaptive": false, "line_end": "round",
                "line_join": "bevel", "fill": "crosshatch", "description": "Red"
            },
            {"style": "Color_3", "color": "#102030", "lineweight": 0.123},
            {"style": "5", "linetype": "object", "lineweight": "object"}
        ]
    })))
    .unwrap();
    let red = &ctb.styles[0];
    assert_eq!(red.color, Some([0, 0, 0]));
    assert_eq!(red.lineweight, Some(0.7));
    assert_eq!(
        (red.screening, red.dither, red.grayscale),
        (50, false, true)
    );
    assert_eq!((red.pen, red.virtual_pen, red.linetype), (3, 12, Some(2)));
    assert!(!red.adaptive);
    assert_eq!(
        (red.line_end, red.line_join, red.fill),
        (LineEnd::Round, LineJoin::Bevel, FillStyle::Crosshatch)
    );
    assert_eq!(ctb.description, "Black pens");
    // Written as a .ctb file and read back: the same table, a line weight
    // of its own too.
    let bytes = write_table(&ctb).unwrap();
    assert!(bytes.starts_with(b"PIAFILEVERSION_2.0,CTBVER1,compress\r\npmzlibcodec"));
    let back = read_table(&bytes, &ctb.name).unwrap();
    assert_eq!(back, ctb);
    // A color-dependent table's styles are its colors': none added.
    let mut same = ctb.clone();
    assert!(same.edit(&edit(json!({"add": ["Thick"]}))).is_err());
    assert!(same.edit(&edit(json!({"delete": ["Color_1"]}))).is_err());
    // A wrong value is said, and nothing changes.
    let wrong = edit(json!({"description": "x", "styles": [{"style": 2, "pen": 40}]}));
    assert!(same.edit(&wrong).unwrap_err().contains("pen"));
    let wrong = edit(json!({"styles": [{"style": 2, "color": "red"}]}));
    assert!(same.edit(&wrong).is_err());
    let wrong = edit(json!({"styles": [{"style": 256, "pen": 1}]}));
    assert!(same.edit(&wrong).is_err());
    assert_eq!(same, ctb);
    // Not a file name, or the other kind's extension.
    assert!(PlotStyleTable::new_table("a/b", TableKind::Color, "").is_err());
    assert!(PlotStyleTable::new_table("pens.stb", TableKind::Color, "").is_err());
}

#[test]
fn a_named_table_s_styles_are_added_renamed_and_deleted() {
    let mut stb = PlotStyleTable::new_table("Office.stb", TableKind::Named, "").unwrap();
    assert_eq!(stb.styles.len(), 1);
    assert_eq!(stb.styles[0].name, NORMAL);
    stb.edit(&edit(json!({
        "add": ["Thick", "Thin", "Gone"],
        "styles": [{"style": "Thick", "color": "#ff0000", "lineweight": 1.0}]
    })))
    .unwrap();
    stb.edit(&edit(json!({
        "delete": ["gone"],
        "rename": [{"from": "Thin", "to": "Hairline"}]
    })))
    .unwrap();
    let names: Vec<&str> = stb.styles.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, [NORMAL, "Thick", "Hairline"]);
    // Normal stays first, with its name; names are unique and plain.
    for wrong in [
        json!({"delete": ["Normal"]}),
        json!({"rename": [{"from": "Normal", "to": "Plain"}]}),
        json!({"add": ["thick"]}),
        json!({"rename": [{"from": "Thick", "to": "Hairline"}]}),
        json!({"add": ["A=B"]}),
        json!({"delete": ["Nowhere"]}),
    ] {
        let before = stb.clone();
        assert!(stb.edit(&edit(wrong.clone())).is_err(), "{wrong}");
        assert_eq!(stb, before, "{wrong}");
    }
    // Written as a .stb file and read back.
    let bytes = write_table(&stb).unwrap();
    assert!(bytes.starts_with(b"PIAFILEVERSION_2.0,STBVER1,compress\r\npmzlibcodec"));
    let back = read_table(&bytes, &stb.name).unwrap();
    assert_eq!(back, stb);
    assert_eq!(back.by_name("thick").unwrap().lineweight, Some(1.0));
    // A letter the file's code page lacks is said.
    let mut greek = stb.clone();
    greek.styles[1].description = "\u{3bb}".to_string();
    assert!(write_table(&greek).is_err());
}

fn line(d: &mut Drafting, space: &SpaceId, common: Common, y: f64) -> Handle {
    d.add(
        space,
        common,
        EntityKind::Line(Line {
            start: [0.0, y],
            end: [10.0, y],
        }),
    )
    .unwrap()
}

#[test]
fn named_plot_styles_and_the_current_one() {
    let mut d = Drafting::new();
    assert!(style_names(&d).is_empty());
    // The first name makes the dictionary, with Normal its default.
    let thick = ensure_style(&mut d, "Thick");
    let names: Vec<String> = style_names(&d).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, [NORMAL, "Thick"]);
    assert_eq!(ensure_style(&mut d, "thick"), thick);
    assert_eq!(find_style(&d, "THICK"), Some(thick));
    assert_eq!(style_name(&d, thick).as_deref(), Some("Thick"));
    // The names the plot reads are the same.
    assert_eq!(
        plot_style_names(&d).get(&thick).map(String::as_str),
        Some("Thick")
    );
    // The current plot style: by layer, then a name new entities take.
    assert_eq!(current_style(&d.header), PlotStyleRef::ByLayer);
    let current = style_ref_of(&mut d, "Thick");
    set_current_style(d.header_mut(), current);
    assert_eq!(current_style(&d.header), PlotStyleRef::Handle(thick));
    assert_eq!(style_ref_name(&d, current_style(&d.header)), "Thick");
    let common = d.new_common();
    let h = line(&mut d, &SpaceId::Model, common, 0.0);
    let e = d.model.get(h).unwrap();
    assert_eq!(e.common.plot_style, PlotStyleRef::Handle(thick));
    set_current_style(d.header_mut(), PlotStyleRef::ByLayer);
    assert!(d.header.other("$CEPSNTYPE").is_none());
    assert_eq!(style_ref_of(&mut d, "byblock"), PlotStyleRef::ByBlock);
}

/// Every pen group a plot of the model space draws.
fn plotted(d: &Drafting, pens: &PlotPens) -> Vec<PenGroup> {
    let spec = ViewSpec {
        window: Rect::new([-100.0, -100.0], [100.0, 100.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    plot_view(d, &SpaceId::Model, &spec, pens, &|_| false)
        .unwrap()
        .tiles
        .into_iter()
        .flat_map(|t| t.groups)
        .collect()
}

#[test]
fn a_drawing_is_converted_to_named_plot_styles_and_back() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    // The layer white (7), a line by layer and a red one.
    line(&mut d, &SpaceId::Model, Common::on(layer), 0.0);
    let mut red = Common::on(layer);
    red.color = Color::Index(1);
    let red = line(&mut d, &SpaceId::Model, red, 5.0);
    let mut ctb = PlotStyleTable::new_table("pens", TableKind::Color, "").unwrap();
    ctb.edit(&edit(json!({"styles": [{"style": 1, "color": "#0000ff"}]})))
        .unwrap();
    d.tables_mut().plot_settings.insert(
        "P1".to_string(),
        PlotSettings {
            style_table: "pens.ctb".to_string(),
            ..PlotSettings::default()
        },
    );
    // A named table cannot convert.
    let stb = PlotStyleTable::new_table("x", TableKind::Named, "").unwrap();
    assert!(convert_to_named(&mut d, &stb).is_err());
    let done = convert_to_named(&mut d, &ctb).unwrap();
    assert_eq!(done.table.as_deref(), Some("pens.stb"));
    assert_eq!((done.layers, done.entities, done.sheets), (1, 1, 1));
    assert!(!color_dependent(&d.header));
    let layer_style = d.tables.layers.get(layer).unwrap().plot_style;
    assert_eq!(style_name(&d, layer_style).as_deref(), Some("Color_7"));
    let PlotStyleRef::Handle(h) = d.model.get(red).unwrap().common.plot_style else {
        panic!("the red line has no style of its own");
    };
    assert_eq!(style_name(&d, h).as_deref(), Some("Color_1"));
    assert_eq!(d.tables.plot_settings["P1"].style_table, "pens.stb");
    let stb = find_table(&d, "pens.stb").unwrap();
    assert_eq!(stb.kind, TableKind::Named);
    assert_eq!(stb.styles[0].name, NORMAL);
    // The red line plots blue, by its named style.
    let pens = PlotPens::new(&d, Some(stb.clone()), true, 1.0);
    assert!(
        plotted(&d, &pens)
            .iter()
            .any(|g| g.color.as_deref() == Some("#0000ff"))
    );
    // Converted again: refused, in words.
    assert!(convert_to_named(&mut d, &ctb).is_err());

    // Back to color-dependent: the names dropped.
    let done = convert_to_color(&mut d, "monochrome.ctb").unwrap();
    assert_eq!((done.layers, done.entities, done.sheets), (1, 1, 1));
    assert!(color_dependent(&d.header));
    assert!(d.tables.layers.get(layer).unwrap().plot_style.is_none());
    let style = d.model.get(red).unwrap().common.plot_style;
    assert_eq!(style, PlotStyleRef::ByLayer);
    assert_eq!(d.tables.plot_settings["P1"].style_table, "monochrome.ctb");
    assert!(convert_to_color(&mut d, "").is_err());
}

#[test]
fn a_layer_s_named_style_is_plotted() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let mut green = Common::on(layer);
    green.color = Color::Index(3);
    line(&mut d, &SpaceId::Model, green, 0.0);
    let mut stb = PlotStyleTable::new_table("office", TableKind::Named, "").unwrap();
    stb.edit(&edit(json!({
        "add": ["Thick"],
        "styles": [{"style": "Thick", "color": "#ff0000", "lineweight": 1.0}]
    })))
    .unwrap();
    // Without the layer's style: Normal, the object's own color.
    let pens = PlotPens::new(&d, Some(stb.clone()), true, 1.0);
    assert!(
        plotted(&d, &pens)
            .iter()
            .all(|g| g.color.as_deref() == Some("#00ff00"))
    );
    let thick = ensure_style(&mut d, "Thick");
    d.tables_mut().layers.get_mut(layer).unwrap().plot_style = thick;
    let pens = PlotPens::new(&d, Some(stb), true, 1.0);
    let groups = plotted(&d, &pens);
    assert!(groups.iter().all(|g| g.color.as_deref() == Some("#ff0000")));
    assert!(groups.iter().all(|g| g.weight == Some(1.0)));
}

/// What a view of a sheet's paper space shows.
fn shown(d: &Drafting) -> (String, Vec<PenGroup>) {
    let space = SpaceId::Paper("P1".to_string());
    let spec = ViewSpec {
        window: Rect::new([-100.0, -100.0], [100.0, 100.0]),
        pixel: 0.01,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    let known = HashSet::new();
    let skip = |_: &Entity| false;
    let tiles = match PlotPens::display(d, &settings_of(d, "P1")) {
        Some(pens) => display_view(d, &space, &spec, &known, &[], &skip, None, &pens),
        None => render_view(d, &space, &spec, &known, &skip),
    }
    .unwrap();
    let groups = tiles.tiles.into_iter().flat_map(|t| t.groups).collect();
    (tiles.style, groups)
}

#[test]
fn a_sheet_is_shown_with_its_plot_styles() {
    let mut d = Drafting::new();
    d.papers.insert("P1".to_string(), Store::new());
    let layer = d.tables.current_layer;
    // A red line on a layer that does not plot.
    d.tables_mut().layers.get_mut(layer).unwrap().plot = false;
    let mut red = Common::on(layer);
    red.color = Color::Index(1);
    line(&mut d, &SpaceId::Paper("P1".to_string()), red, 0.0);
    let mut settings = PlotSettings {
        style_table: "monochrome.ctb".to_string(),
        ..PlotSettings::default()
    };
    d.tables_mut()
        .plot_settings
        .insert("P1".to_string(), settings.clone());
    // Not shown with its plot styles: red.
    let (plain_style, groups) = shown(&d);
    assert!(!groups.is_empty());
    assert!(groups.iter().all(|g| g.color.as_deref() == Some("#ff0000")));
    // Shown with them: black, and the layer that does not plot still
    // shown.
    settings.display_plot_styles = true;
    d.tables_mut()
        .plot_settings
        .insert("P1".to_string(), settings.clone());
    let (style, groups) = shown(&d);
    assert!(!groups.is_empty());
    assert!(groups.iter().all(|g| g.color.as_deref() == Some("#000000")));
    assert_ne!(style, plain_style, "the tiles are asked for again");
    // Saved with the sheet's settings.
    let text = serde_json::to_value(&settings).unwrap();
    assert_eq!(text["display_plot_styles"], json!(true));
    let back: PlotSettings = serde_json::from_value(text).unwrap();
    assert_eq!(back, settings);
    // A table the drawing lacks: shown as it is.
    settings.style_table = "nowhere.ctb".to_string();
    assert!(PlotPens::display(&d, &settings).is_none());
}

#[test]
fn the_mode_names_and_sheet_settings_go_through_dxf() {
    let mut d = Drafting::new();
    d.papers.insert("P1".to_string(), Store::new());
    let layer = d.tables.current_layer;
    let mut ctb = PlotStyleTable::new_table("pens", TableKind::Color, "").unwrap();
    ctb.edit(&edit(json!({"styles": [{"style": 7, "lineweight": 0.5}]})))
        .unwrap();
    convert_to_named(&mut d, &ctb).unwrap();
    let thick = ensure_style(&mut d, "Thick");
    d.tables_mut().layers.get_mut(layer).unwrap().plot_style = thick;
    set_current_style(d.header_mut(), PlotStyleRef::Handle(thick));
    let common = d.new_common();
    line(&mut d, &SpaceId::Paper("P1".to_string()), common, 0.0);
    d.tables_mut().plot_settings.insert(
        "P1".to_string(),
        PlotSettings {
            style_table: "pens.stb".to_string(),
            display_plot_styles: true,
            scale_lineweights: true,
            ..PlotSettings::default()
        },
    );
    let options = WriteOptions {
        layouts: vec![LayoutOut {
            key: "P1".to_string(),
            name: "Plan".to_string(),
            viewports: None,
            paper: None,
        }],
        ..WriteOptions::default()
    };
    let bytes = write_bytes(&d, &options);
    let back = read(&bytes)
        .unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)))
        .drafting;
    // $PSTYLEMODE: named.
    assert!(!color_dependent(&back.header));
    // The layer's style and the current one, by name.
    let layer = back.tables.layers.by_name("0").unwrap();
    assert_eq!(
        style_name(&back, layer.plot_style).as_deref(),
        Some("Thick")
    );
    assert_eq!(style_ref_name(&back, current_style(&back.header)), "Thick");
    // The sheet's plot settings as its layout's.
    let plan = page_setups(&back)
        .into_iter()
        .find(|p| p.name == "Plan")
        .unwrap();
    assert_eq!(plan.style_table, "pens.stb");
    assert!(plan.display_plot_styles && plan.plot_styles && plan.scale_lineweights);
    assert!(plan.lineweights);
}
