// SPDX-License-Identifier: MIT
//! Tests of Convert Plot Styles (mitcad#5225) through the command line:
//! a color-dependent drawing offers its color-dependent tables and is
//! converted through the one chosen (its layer and its red line given the
//! styles of their colors, the sheet plotting with the named table), as
//! one undo step with a note; a named drawing asks Yes or No, No by
//! Enter changing nothing, Yes dropping the names.

use super::{CommandLine, Ending, Input, Registry, Response};
use crate::entity::{Color, Common, EntityKind, Line, PlotStyleRef};
use crate::handle::Handle;
use crate::plot::names::style_name;
use crate::plot::{PlotSettings, PlotStyleTable, TableKind, color_dependent};
use crate::space::{Drafting, SpaceId};

fn typed(cl: &mut CommandLine, d: &mut Drafting, text: &str) -> Response {
    cl.input(
        d,
        &SpaceId::Model,
        Input::Text {
            text: text.to_string(),
            cursor: None,
        },
    )
}

fn option_ids(r: &Response) -> Vec<String> {
    r.prompt
        .as_ref()
        .map(|p| p.options.iter().map(|o| o.id.clone()).collect())
        .unwrap_or_default()
}

fn red_line(d: &mut Drafting) -> Handle {
    let mut red = Common::on(d.tables.current_layer);
    red.color = Color::Index(1);
    d.add(
        &SpaceId::Model,
        red,
        EntityKind::Line(Line {
            start: [0.0, 0.0],
            end: [10.0, 0.0],
        }),
    )
    .unwrap()
}

#[test]
fn a_color_dependent_drawing_is_converted_through_the_table_chosen() {
    let mut d = Drafting::new();
    let layer = d.tables.current_layer;
    let red = red_line(&mut d);
    let pens = PlotStyleTable::new_table("pens", TableKind::Color, "").unwrap();
    let names = PlotStyleTable::new_table("names", TableKind::Named, "").unwrap();
    d.tables_mut().plot_style_tables.extend([pens, names]);
    d.tables_mut().plot_settings.insert(
        "P1".to_string(),
        PlotSettings {
            style_table: "pens.ctb".to_string(),
            ..PlotSettings::default()
        },
    );
    let mut cl = CommandLine::new(Registry::standard());
    let r = typed(&mut cl, &mut d, "convertpstyles");
    assert_eq!(r.command.as_deref(), Some("convertpstyles"));
    let prompt = r.prompt.as_ref().expect("a prompt");
    assert_eq!(
        prompt.prompt,
        "Color-dependent plot style table whose colors become the named plot styles"
    );
    // The drawing's color-dependent tables, then MitCad's; no named one.
    assert_eq!(
        option_ids(&r),
        ["pens.ctb", "monochrome.ctb", "grayscale.ctb"]
    );
    let r = typed(&mut cl, &mut d, "pens.ctb");
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_some(), "one undo step");
    assert_eq!(
        r.message.as_deref(),
        Some(
            "Converted to named plot styles: 1 layer and 1 entity given a plot style; 1 sheet \
             now plotted with pens.stb."
        )
    );
    assert!(!color_dependent(&d.header));
    let style = d.tables.layers.get(layer).unwrap().plot_style;
    assert_eq!(style_name(&d, style).as_deref(), Some("Color_7"));
    let PlotStyleRef::Handle(h) = d.model.get(red).unwrap().common.plot_style else {
        panic!("the red line has no plot style of its own");
    };
    assert_eq!(style_name(&d, h).as_deref(), Some("Color_1"));
    assert_eq!(d.tables.plot_settings["P1"].style_table, "pens.stb");
}

#[test]
fn a_named_drawing_is_converted_back_only_with_yes() {
    let mut d = Drafting::new();
    let red = red_line(&mut d);
    let ctb = PlotStyleTable::builtin("monochrome.ctb").unwrap();
    crate::plot::names::convert_to_named(&mut d, &ctb).unwrap();
    let named = d.clone();
    let mut cl = CommandLine::new(Registry::standard());
    let r = typed(&mut cl, &mut d, "CONVERTPSTYLES");
    let prompt = r.prompt.as_ref().expect("a prompt");
    assert_eq!(
        prompt.prompt,
        "Convert the drawing to color-dependent plot styles? Its named plot styles are dropped"
    );
    assert_eq!(option_ids(&r), ["yes", "no"]);
    assert_eq!(prompt.default.as_deref(), Some("No"));
    // Enter: No, nothing changed and no undo step.
    let r = cl.input(&mut d, &SpaceId::Model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_none());
    assert_eq!(r.message.as_deref(), Some("Nothing converted."));
    assert_eq!(d, named);
    // Yes: the names dropped.
    typed(&mut cl, &mut d, "convertpstyles");
    let r = typed(&mut cl, &mut d, "y");
    assert_eq!(r.ended, Some(Ending::Finished));
    assert!(r.before.is_some(), "one undo step");
    assert!(color_dependent(&d.header));
    assert_eq!(
        d.model.get(red).unwrap().common.plot_style,
        PlotStyleRef::ByLayer
    );
    assert_eq!(
        r.message.as_deref(),
        Some(
            "Converted to color-dependent plot styles: the plot styles of 1 layer and 1 entity \
             dropped; 0 sheets plotted without a plot style table."
        )
    );
}
