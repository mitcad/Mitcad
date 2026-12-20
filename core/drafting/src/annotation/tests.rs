// SPDX-License-Identifier: MIT
//! Tests of annotation scaling (mitcad#4901): the scale lists and typed
//! scales, each annotative kind's representations, the view's scale
//! picking them (a 1:50 and a 1:5 viewport of one model space), the
//! extent and picking, the object and list edits, new objects at
//! `$CANNOSCALE`, `DIMSCALE`, the commands, a DXF file's scales and
//! context data, and the saved form.

use std::collections::HashSet;
use std::sync::Arc;

use serde_json::json;

use super::*;
use crate::command::{CommandLine, Ending, Input, Registry};
use crate::entity::Common;
use crate::render::{TextRun, ViewSpec, render_view};
use crate::store::StoreItem;

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * a.abs().max(b.abs()).max(1.0)
}

fn scale(name: &str) -> AnnoScale {
    AnnoScale::parse(name).unwrap()
}

/// A text of this height at the origin, on the current layer and style.
fn text(d: &mut Drafting, height: f64) -> Entity {
    let handle = d.next_handle();
    serde_json::from_value(json!({
        "handle": handle, "layer": d.tables.current_layer, "type": "TEXT",
        "at": [10.0, 20.0], "height": height, "text": "NOTE",
        "style": d.tables.current_text_style
    }))
    .unwrap()
}

/// Annotative at these scales, the first the default.
fn annotative(e: &mut Entity, names: &[&str]) {
    e.common.annotative = Some(Box::new(Annotative {
        scales: names.iter().map(|n| ScaleRep::new(scale(n))).collect(),
    }));
}

fn height(e: &Entity) -> f64 {
    match &e.kind {
        EntityKind::Text(t) => t.height,
        other => panic!("no text: {other:?}"),
    }
}

fn text_runs(d: &Drafting, viewport_scale: Option<f64>) -> Vec<TextRun> {
    let spec = ViewSpec {
        window: Rect::new([-1000.0, -1000.0], [1000.0, 1000.0]),
        pixel: 0.01,
        viewport_scale,
        frozen_layers: Vec::new(),
        view_height: None,
    };
    render_view(d, &SpaceId::Model, &spec, &HashSet::new(), &|_| false)
        .unwrap()
        .tiles
        .into_iter()
        .flat_map(|t| t.groups)
        .flat_map(|g| g.texts)
        .collect()
}

#[test]
fn the_scale_lists_and_typed_scales() {
    let metric = metric_scales();
    assert_eq!(metric[0].name, "1:1");
    let s50 = metric.iter().find(|s| s.name == "1:50").unwrap();
    assert_eq!(s50.factor(), 50.0);
    assert_eq!(
        metric.iter().find(|s| s.name == "2:1").unwrap().factor(),
        0.5
    );
    let imperial = imperial_scales();
    assert!(imperial.len() > metric.len());
    let quarter = imperial
        .iter()
        .find(|s| s.name == "1/4\" = 1'-0\"")
        .unwrap();
    assert!(near(quarter.factor(), 48.0));
    for (typed, factor) in [
        ("1:50", 50.0),
        ("1 : 20", 20.0),
        ("2:1", 0.5),
        ("3/8\" = 1'-0\"", 32.0),
        ("1-1/2\" = 1'-0\"", 8.0),
        ("1'-0\" = 1'-0\"", 1.0),
    ] {
        let s = AnnoScale::parse(typed).unwrap_or_else(|| panic!("{typed}"));
        assert!(near(s.factor(), factor), "{typed}: {}", s.factor());
    }
    for bad in ["x", "0:1", "1:", "1/0\" = 1'"] {
        assert!(AnnoScale::parse(bad).is_none(), "{bad}");
    }
    // A new drawing's list is the standard one of its measurement; the
    // current scale is read by it, a feet-and-inches name too.
    let mut d = Drafting::new();
    assert_eq!(d.scale_list().len(), metric.len());
    assert_eq!(d.current_scale().name, "1:1");
    Arc::make_mut(&mut d.header).measurement = Measurement::Imperial;
    Arc::make_mut(&mut d.header).cannoscale = "1/4\" = 1'-0\"".to_string();
    assert!(near(d.annotation_factor(), 48.0));
    assert_eq!(d.find_scale("1:48"), Some(quarter.clone()));
    // The dashes in the model space follow it with $MSLTSCALE.
    let dash = d.header.dash_scale_with(1.0, None, d.annotation_factor());
    assert!(near(dash, 48.0));
}

#[test]
fn a_view_shows_the_representation_of_its_scale() {
    let mut d = Drafting::new();
    // 2.5 mm on paper at 1:50: 125 in the model.
    let mut e = text(&mut d, 125.0);
    annotative(&mut e, &["1:50", "1:5"]);
    assert_eq!(height(&shown(&e, 50.0)), 125.0);
    assert!(matches!(shown(&e, 50.0), Cow::Borrowed(_)));
    assert!(near(height(&shown(&e, 5.0)), 12.5));
    // A scale it lacks: its default representation.
    assert_eq!(height(&shown(&e, 20.0)), 125.0);
    // A viewport's scale worked out from its heights is seldom exact.
    assert!(near(height(&shown(&e, 1.0 / 0.200_000_000_1)), 12.5));
    // Moved apart at 1:5: there only.
    e.common.annotative.as_mut().unwrap().scales[1].offset = Some([5.0, -3.0]);
    match &shown(&e, 5.0).kind {
        EntityKind::Text(t) => assert_eq!(t.at, [15.0, 17.0]),
        _ => unreachable!(),
    }
    match &shown(&e, 50.0).kind {
        EntityKind::Text(t) => assert_eq!(t.at, [10.0, 20.0]),
        _ => unreachable!(),
    }
    // A text that is not annotative is drawn as it is in every view.
    let plain = text(&mut d, 3.0);
    assert!(matches!(shown(&plain, 5.0), Cow::Borrowed(_)));
}

/// One model space in a 1:50 and a 1:5 viewport: the same text at its
/// paper size (2.5) in both, and in the model space's own view at the
/// current scale.
#[test]
fn viewports_of_two_scales_show_the_text_at_its_paper_size() {
    let mut d = Drafting::new();
    let mut e = text(&mut d, 125.0);
    annotative(&mut e, &["1:50", "1:5"]);
    d.model.push(e);
    let at_50 = text_runs(&d, Some(0.02));
    assert_eq!(at_50.len(), 1);
    assert!(near(at_50[0].height * 0.02, 2.5));
    let at_5 = text_runs(&d, Some(0.2));
    assert!(near(at_5[0].height * 0.2, 2.5));
    // The model space's own view: $CANNOSCALE's representation.
    Arc::make_mut(&mut d.header).cannoscale = "1:5".to_string();
    assert!(near(text_runs(&d, None)[0].height, 12.5));
    // The scale list is part of the style key: a list edited draws the
    // tiles again.
    let before = crate::render::style_key(&d);
    d.add_list_scale(scale("1:25")).unwrap();
    assert_ne!(crate::render::style_key(&d), before);
}

#[test]
fn the_extent_and_picking_take_every_representation() {
    let mut d = Drafting::new();
    let mut e = text(&mut d, 125.0);
    annotative(&mut e, &["1:5", "1:50"]);
    // The default is 12.5 high; the 1:50 one ten times that.
    e.kind = match e.kind {
        EntityKind::Text(mut t) => {
            t.height = 12.5;
            EntityKind::Text(t)
        }
        other => other,
    };
    let own = e.kind.outline().extent().rect().unwrap();
    let all = e.extent().rect().unwrap();
    assert!(all.height() > 9.0 * own.height());
    let handle = e.handle;
    d.model.push(e);
    // A point on the large representation only finds it.
    let far = [10.0 + 1.0, 20.0 + 100.0];
    let stored = d.model.get(handle).unwrap();
    assert!(crate::query::Spatial::distance(&**stored, far) < 1e-9);
}

#[test]
fn each_kind_scales_its_paper_sized_parts() {
    let d = Drafting::new();
    let layer = d.tables.current_layer;
    let style = d.tables.current_text_style;
    let kinds: Vec<EntityKind> = [
        json!({"type": "MTEXT", "at": [0.0, 0.0], "height": 2.5, "width": 40.0,
               "text": "A", "style": style}),
        json!({"type": "INSERT", "block": "99", "at": [10.0, 0.0], "scale": [1.0, 1.0],
               "attributes": [{"handle": "98", "tag": "T", "text": "V", "at": [12.0, 0.0],
                               "height": 2.0, "style": style}],
               "extent": {"min": [10.0, 0.0], "max": [14.0, 2.0]}}),
        json!({"type": "HATCH", "pattern": "ANSI31", "scale": 1.0, "loops": [],
               "pattern_lines": [{"angle": 0.785, "base": [0.0, 0.0], "offset": [-2.5, 2.5],
                                  "dashes": [1.0, -0.5]}]}),
    ]
    .into_iter()
    .map(|mut v| {
        v["handle"] = json!("50");
        v["layer"] = json!(layer);
        serde_json::from_value::<Entity>(v).unwrap().kind
    })
    .collect();
    let scaled: Vec<EntityKind> = kinds
        .into_iter()
        .map(|mut k| {
            assert!(k.can_be_annotative());
            k.rescale(10.0);
            k
        })
        .collect();
    match &scaled[0] {
        EntityKind::MText(m) => assert_eq!((m.height, m.width), (25.0, 400.0)),
        _ => unreachable!(),
    }
    match &scaled[1] {
        EntityKind::Insert(i) => {
            assert_eq!(i.scale, [10.0, 10.0]);
            assert_eq!(i.at, [10.0, 0.0]);
            assert_eq!(i.attributes[0].at, [30.0, 0.0]);
            assert_eq!(i.attributes[0].height, 20.0);
            assert_eq!(i.extent, Some(Rect::new([10.0, 0.0], [50.0, 20.0])));
        }
        _ => unreachable!(),
    }
    match &scaled[2] {
        EntityKind::Hatch(h) => {
            assert_eq!(h.scale, 10.0);
            assert_eq!(h.pattern_lines[0].offset, [-25.0, 25.0]);
            assert_eq!(h.pattern_lines[0].dashes, [10.0, -5.0]);
        }
        _ => unreachable!(),
    }
    // A line cannot be annotative and keeps its geometry.
    let line: Entity = serde_json::from_value(json!({
        "handle": "51", "layer": layer, "type": "LINE", "start": [0.0, 0.0], "end": [1.0, 0.0]
    }))
    .unwrap();
    assert!(!line.kind.can_be_annotative());
    assert_eq!(line.kind.anchor(), None);
}

/// An entity's representations in the model space.
fn reps(d: &Drafting, h: Handle) -> Vec<ScaleRep> {
    let e = d.model.get(h).unwrap();
    e.common
        .annotative
        .as_deref()
        .map(|a| a.scales.clone())
        .unwrap_or_default()
}

fn names(n: &[&str]) -> Vec<String> {
    n.iter().map(|s| s.to_string()).collect()
}

#[test]
fn object_scales_are_added_removed_and_reset() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut e = text(&mut d, 125.0);
    annotative(&mut e, &["1:50"]);
    let plain = text(&mut d, 3.0);
    let (h, p) = (e.handle, plain.handle);
    d.model.push(e);
    d.model.push(plain);
    let edit = d.add_object_scales(&model, &[h, p], &names(&["1:5", "1:50"]));
    assert_eq!(
        edit,
        Ok(ScaleEdit {
            changed: 1,
            skipped: 1
        })
    );
    let scale_names =
        |d: &Drafting| -> Vec<String> { reps(d, h).into_iter().map(|r| r.scale.name).collect() };
    assert_eq!(scale_names(&d), ["1:50", "1:5"]);
    // A scale the list lacks is refused.
    assert!(d.add_object_scales(&model, &[h], &names(&["1:7"])).is_err());
    // The 1:5 representation moved apart, then the default removed: the
    // 1:5 one is the default, its place and size the text's own.
    d.model.modify(h, |e| {
        e.common.annotative.as_mut().unwrap().scales[1].offset = Some([1.0, 1.0]);
    });
    d.remove_object_scales(&model, &[h], &names(&["1:50"]))
        .unwrap();
    assert_eq!(scale_names(&d), ["1:5"]);
    let now = d.model.get(h).unwrap();
    assert!(near(height(now), 12.5));
    match &now.kind {
        EntityKind::Text(t) => assert_eq!(t.at, [11.0, 21.0]),
        _ => unreachable!(),
    }
    assert_eq!(reps(&d, h)[0].offset, None);
    // The last scale stays.
    let edit = d
        .remove_object_scales(&model, &[h], &names(&["1:5"]))
        .unwrap();
    assert_eq!(edit.changed, 0);
    // Reset puts moved representations back.
    d.add_object_scales(&model, &[h], &names(&["1:10"]))
        .unwrap();
    d.model.modify(h, |e| {
        e.common.annotative.as_mut().unwrap().scales[1].offset = Some([2.0, 0.0]);
    });
    let edit = d.reset_annotation_positions(&model, &[h]).unwrap();
    assert_eq!(edit.changed, 1);
    assert!(reps(&d, h).iter().all(|r| r.offset.is_none()));
    // Annotative on, at the current scale, and off again.
    d.set_annotative(&model, &[p], true).unwrap();
    assert_eq!(reps(&d, p)[0].scale.name, "1:1");
    d.set_annotative(&model, &[p], false).unwrap();
    assert!(d.model.get(p).unwrap().common.annotative.is_none());
    // An entity of another space is refused.
    let other = [Handle(0x7777)];
    assert!(
        d.add_object_scales(&model, &other, &names(&["1:5"]))
            .is_err()
    );
}

#[test]
fn the_scale_list_is_edited() {
    let mut d = Drafting::new();
    assert!(d.tables.scales.is_empty());
    d.add_list_scale(scale("1:25")).unwrap();
    assert_eq!(d.tables.scales.len(), metric_scales().len() + 1);
    assert!(d.add_list_scale(scale("1 : 25")).is_err(), "a name it has");
    d.set_annotation_scale("1:25").unwrap();
    assert_eq!(d.header.cannoscale, "1:25");
    assert!(d.remove_list_scale("1:25").is_err(), "the current scale");
    assert!(d.set_annotation_scale("1:7").is_err(), "not in the list");
    d.set_annotation_scale("1:50").unwrap();
    d.remove_list_scale("1:25").unwrap();
    assert!(d.find_scale("1:25").is_none());
    d.add_list_scale(scale("1:3")).unwrap();
    d.set_annotation_scale("1:3").unwrap();
    // Reset: the standard list again, the current scale 1:1 when it went.
    d.reset_scale_list();
    assert!(d.tables.scales.is_empty());
    assert_eq!(d.header.cannoscale, "1:1");
}

#[test]
fn new_objects_of_an_annotative_style_take_the_current_scale() {
    let mut d = Drafting::new();
    let style = d.tables.current_text_style;
    set_annotative_flag(
        &mut d.tables_mut().text_styles.get_mut(style).unwrap().attached,
        true,
    );
    Arc::make_mut(&mut d.header).cannoscale = "1:20".to_string();
    let kind = text(&mut d, 50.0).kind;
    let h = d
        .add(&SpaceId::Model, Common::on(d.tables.current_layer), kind)
        .unwrap();
    let made = d.model.get(h).unwrap();
    let a = made.common.annotative.as_ref().unwrap();
    assert_eq!(a.scales.len(), 1);
    assert_eq!(a.scales[0].scale.name, "1:20");
    // A style marked not annotative: not.
    set_annotative_flag(
        &mut d.tables_mut().text_styles.get_mut(style).unwrap().attached,
        false,
    );
    let kind = text(&mut d, 50.0).kind;
    let h = d
        .add(&SpaceId::Model, Common::on(d.tables.current_layer), kind)
        .unwrap();
    assert!(d.model.get(h).unwrap().common.annotative.is_none());
}

#[test]
fn a_dimension_s_scale_is_its_annotation_scale_or_dimscale() {
    let mut d = Drafting::new();
    let style = d.tables.current_dim_style;
    let layer = d.tables.current_layer;
    let mut dim: Entity = serde_json::from_value(json!({
        "handle": "60", "layer": layer, "type": "DIMENSION", "kind": "linear",
        "definition": [0.0, 0.0], "text_at": [5.0, 5.0], "style": style
    }))
    .unwrap_or_else(|e| panic!("{e}"));
    // Not annotative: DIMSCALE; 0 the viewport's scale.
    d.tables_mut().dim_styles.get_mut(style).unwrap().scale = 4.0;
    assert_eq!(d.dimension_scale(&dim, Some(50.0)), 4.0);
    d.tables_mut().dim_styles.get_mut(style).unwrap().scale = 0.0;
    assert_eq!(d.dimension_scale(&dim, Some(50.0)), 50.0);
    assert_eq!(d.dimension_scale(&dim, None), 1.0);
    // Annotative: the view's scale where it has it, else its default.
    annotative(&mut dim, &["1:10", "1:50"]);
    assert_eq!(d.dimension_scale(&dim, Some(50.0)), 50.0);
    assert_eq!(d.dimension_scale(&dim, Some(20.0)), 10.0);
}

fn typed(t: &str) -> Input {
    Input::Text {
        text: t.to_string(),
        cursor: None,
    }
}

#[test]
fn the_commands_set_the_scale_and_edit_objects_and_the_list() {
    let mut d = Drafting::new();
    let model = SpaceId::Model;
    let mut e = text(&mut d, 125.0);
    annotative(&mut e, &["1:50"]);
    let h = e.handle;
    d.model.push(e);
    let mut line = CommandLine::new(Registry::standard());
    // CANNOSCALE by its established name; the default is the current one.
    let r = line.input(&mut d, &model, typed("cannoscale"));
    assert_eq!(r.command.as_deref(), Some("cannoscale"));
    let r = line.input(&mut d, &model, typed("1:5"));
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(d.header.cannoscale, "1:5");
    line.input(&mut d, &model, typed("cannoscale"));
    let r = line.input(&mut d, &model, typed("1:7"));
    assert!(r.message.is_some(), "not in the list");
    line.input(&mut d, &model, Input::Cancel);
    // Add Current Scale on the selection.
    line.input(&mut d, &model, typed("aiobjectscaleadd"));
    let r = line.input(&mut d, &model, Input::Selection { handles: vec![h] });
    assert_eq!(r.ended, Some(Ending::Finished));
    let count = |d: &Drafting| {
        d.model
            .get(h)
            .unwrap()
            .common
            .annotative
            .as_ref()
            .unwrap()
            .scales
            .len()
    };
    assert_eq!(count(&d), 2);
    // Object Scale: Add 1:10, Delete 1:50, then Enter.
    line.input(&mut d, &model, typed("objectscale"));
    line.input(&mut d, &model, Input::Selection { handles: vec![h] });
    line.input(&mut d, &model, typed("a"));
    line.input(&mut d, &model, typed("1:10"));
    let r = line.input(&mut d, &model, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));
    assert_eq!(count(&d), 3);
    line.input(&mut d, &model, typed("objectscale"));
    line.input(&mut d, &model, Input::Selection { handles: vec![h] });
    line.input(&mut d, &model, typed("d"));
    line.input(&mut d, &model, typed("1:50"));
    line.input(&mut d, &model, Input::Enter);
    assert_eq!(count(&d), 2);
    // Scale List: Add 1:25, Enter.
    line.input(&mut d, &model, typed("scalelistedit"));
    line.input(&mut d, &model, typed("add"));
    line.input(&mut d, &model, typed("1:25"));
    line.input(&mut d, &model, Input::Enter);
    assert!(d.find_scale("1:25").is_some());
    // The names are commands too.
    let registry = Registry::standard();
    for (id, name) in [
        ("cannoscale", "Annotation Scale"),
        ("objectscale", "Object Scale"),
        ("aiobjectscaleadd", "Add Current Scale"),
        ("aiobjectscaleremove", "Remove Current Scale"),
        ("annoreset", "Reset Annotation Positions"),
        ("scalelistedit", "Scale List"),
    ] {
        assert_eq!(registry.find(id).map(|c| c.name), Some(name));
    }
}

/// A DXF file from `code|value|…`.
fn dxf(text: &str) -> Vec<u8> {
    let flat: String = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("|");
    let parts: Vec<&str> = flat.split('|').collect();
    assert_eq!(parts.len() % 2, 0, "groups come in pairs");
    let mut out = String::new();
    for pair in parts.chunks(2) {
        out.push_str(pair[0]);
        out.push('\n');
        out.push_str(pair[1]);
        out.push('\n');
    }
    out.into_bytes()
}

/// An annotative text at 1:50 (default) and 1:5 (moved by 5, -3), and a
/// block reference marked annotative without its scales.
const ANNOTATIVE_DXF: &str = "
    0|SECTION|2|ENTITIES
    0|TEXT|5|20|102|{ACAD_XDICTIONARY|360|21|102|}|8|0|10|0|20|0|40|125|1|NOTE
    1001|AcadAnnotative|1000|AnnotativeData|1002|{|1070|1|1070|1|1002|}
    0|ENDSEC
    0|SECTION|2|OBJECTS
    0|DICTIONARY|5|40|330|0|3|A0|350|30|3|A1|350|31
    0|DICTIONARY|5|21|330|20|3|AcDbContextDataManager|360|22
    0|DICTIONARY|5|22|330|21|3|ACDB_ANNOTATIONSCALES|360|23
    0|DICTIONARY|5|23|330|22|3|*A1|360|24|3|*A2|360|25
    0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|24|330|23|100|AcDbObjectContextData|70|4|290|1
    100|AcDbAnnotScaleObjectContextData|340|30|70|0|50|0|10|0|20|0|30|0|11|0|21|0|31|0
    0|ACDB_TEXTOBJECTCONTEXTDATA_CLASS|5|25|330|23|100|AcDbObjectContextData|70|4|290|0
    100|AcDbAnnotScaleObjectContextData|340|31|70|0|50|0|10|5|20|-3|30|0|11|0|21|0|31|0
    0|SCALE|5|30|330|40|100|AcDbScale|70|0|300|1:50|140|1|141|50|290|0
    0|SCALE|5|31|330|40|100|AcDbScale|70|0|300|1:5|140|1|141|5|290|0
    0|ENDSEC
    0|EOF";

#[test]
fn a_dxf_file_s_scales_and_context_data_are_read() {
    let read = crate::dxf::read(&dxf(ANNOTATIVE_DXF)).unwrap();
    let d = &read.drafting;
    // The file's SCALE objects are the list; they stay raw objects.
    let list: Vec<(&str, Handle)> = d
        .tables
        .scales
        .iter()
        .map(|e| (e.scale.name.as_str(), e.handle))
        .collect();
    assert_eq!(list, [("1:50", Handle(0x30)), ("1:5", Handle(0x31))]);
    assert!(d.objects.contains(Handle(0x30)));
    let text = d.model.get(Handle(0x20)).unwrap();
    let a = text.common.annotative.as_ref().expect("annotative");
    let reps: Vec<(&str, Option<P2>, Handle)> = a
        .scales
        .iter()
        .map(|r| (r.scale.name.as_str(), r.offset, r.context))
        .collect();
    assert_eq!(
        reps,
        [
            ("1:50", None, Handle(0x24)),
            ("1:5", Some([5.0, -3.0]), Handle(0x25))
        ]
    );
    // The marking is the scales now; the extension dictionary stays.
    assert!(text.common.attached.xdata_of(ANNOTATIVE_APP).is_none());
    assert_eq!(text.common.attached.xdictionary, Handle(0x21));
    // At 1:5: 12.5 high, moved.
    let at_5 = shown(text, 5.0);
    assert!(near(height(&at_5), 12.5));
    match &at_5.kind {
        EntityKind::Text(t) => assert_eq!(t.at, [5.0, -3.0]),
        _ => unreachable!(),
    }
    // Saved and read again: the same scales and list.
    let json = serde_json::to_value(&**text).unwrap();
    assert_eq!(json["annotative"]["scales"][1]["name"], "1:5");
    let back: Entity = serde_json::from_value(json).unwrap();
    assert_eq!(&back, &**text);
    let tables = serde_json::to_value(&*d.tables).unwrap();
    let back: crate::tables::Tables = serde_json::from_value(tables).unwrap();
    assert_eq!(back.scales, d.tables.scales);
    // An older saved entity (no annotative field) reads as not annotative.
    let mut old = serde_json::to_value(&**text).unwrap();
    old.as_object_mut().unwrap().remove("annotative");
    let old: Entity = serde_json::from_value(old).unwrap();
    assert!(old.common.annotative.is_none());
}

#[test]
fn a_list_scale_removed_takes_its_scale_object_and_entry() {
    let mut read = crate::dxf::read(&dxf(ANNOTATIVE_DXF)).unwrap();
    let d = &mut read.drafting;
    d.set_annotation_scale("1:50").unwrap();
    d.remove_list_scale("1:5").unwrap();
    assert!(!d.objects.contains(Handle(0x31)));
    let dict = d.objects.get(Handle(0x40)).unwrap();
    let names: Vec<&str> = dict
        .groups
        .iter()
        .filter(|g| g.0 == 3)
        .map(|g| g.1.as_str())
        .collect();
    assert_eq!(names, ["A0"]);
    // The text keeps its 1:5 representation.
    let text = d.model.get(Handle(0x20)).unwrap();
    assert_eq!(text.common.annotative.as_ref().unwrap().scales.len(), 2);
}
