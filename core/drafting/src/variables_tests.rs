// SPDX-License-Identifier: MIT
//! Tests of the drawing's variables (mitcad#5228): each kind read and set,
//! checked as its command checks it, the file's others read only, an
//! unknown name refused.

use super::*;
use crate::entity::LinetypeRef;
use crate::header::HeaderVar;
use crate::raw::RawGroup;
use crate::space::Drafting;

#[test]
fn numbers_and_switches_are_set_and_checked() {
    let mut d = Drafting::new();
    assert_eq!(value(&d, "ltscale").as_deref(), Some("1"));
    set(&mut d, "LTSCALE", "2.5").unwrap();
    assert_eq!(d.header.ltscale, 2.5);
    assert!(set(&mut d, "LTSCALE", "0").is_err());
    assert!(set(&mut d, "ltscale", "x").is_err());
    assert_eq!(d.header.ltscale, 2.5);
    set(&mut d, "$PSLTSCALE", "0").unwrap();
    assert!(!d.header.psltscale);
    assert!(set(&mut d, "PSLTSCALE", "2").is_err());
    set(&mut d, "PDMODE", "35").unwrap();
    assert_eq!(d.header.pdmode, 35);
    assert!(set(&mut d, "PDMODE", "5").is_err());
    set(&mut d, "MIRRTEXT", "1").unwrap();
    assert!(crate::modify::mirror_text(&d.header));
    assert_eq!(value(&d, "MIRRTEXT").as_deref(), Some("1"));
}

#[test]
fn units_and_angles_are_set() {
    let mut d = Drafting::new();
    set(&mut d, "LUNITS", "4").unwrap();
    assert_eq!(
        d.units().length_format,
        crate::units::LengthFormat::Architectural
    );
    assert!(set(&mut d, "LUNITS", "6").is_err());
    set(&mut d, "LUPREC", "2").unwrap();
    assert_eq!(d.units().length_precision, 2);
    assert!(set(&mut d, "AUPREC", "9").is_err());
    set(&mut d, "ANGBASE", "90").unwrap();
    assert!((d.units().angle_base - std::f64::consts::FRAC_PI_2).abs() < 1e-12);
    assert_eq!(value(&d, "ANGBASE").as_deref(), Some("90"));
    set(&mut d, "INSUNITS", "1").unwrap();
    assert_eq!(d.units().unit.code(), 1);
    assert_eq!(d.header.measurement, crate::header::Measurement::Imperial);
    assert!(set(&mut d, "INSUNITS", "99").is_err());
}

#[test]
fn current_entries_are_set_by_name() {
    let mut d = Drafting::new();
    let mut seed = d.seed;
    let walls = d.tables_mut().add_layer(&mut seed, "Walls").unwrap();
    d.seed = seed;
    set(&mut d, "CLAYER", "walls").unwrap();
    assert_eq!(d.tables.current_layer, walls);
    assert_eq!(value(&d, "CLAYER").as_deref(), Some("Walls"));
    assert!(set(&mut d, "CLAYER", "Nowhere").is_err());
    assert!(set(&mut d, "TEXTSTYLE", "Nowhere").is_err());
    set(&mut d, "DIMSTYLE", "Standard").unwrap();
}

#[test]
fn the_current_line_type_is_loaded_and_taken_by_new_entities() {
    let mut d = Drafting::new();
    assert_eq!(value(&d, "CELTYPE").as_deref(), Some("ByLayer"));
    set(&mut d, "CELTYPE", "hidden").unwrap();
    let hidden = d
        .tables
        .linetype_named("HIDDEN")
        .expect("loaded from the library");
    assert_eq!(value(&d, "CELTYPE").as_deref(), Some("HIDDEN"));
    assert_eq!(d.new_common().linetype, LinetypeRef::Handle(hidden));
    set(&mut d, "CELTYPE", "ByBlock").unwrap();
    assert_eq!(d.new_common().linetype, LinetypeRef::ByBlock);
    assert!(set(&mut d, "CELTYPE", "No Such Type").is_err());
}

/// The properties new entities take besides their layer and line type
/// (mitcad#5543): CECOLOR, CELWEIGHT and CETRANSPARENCY set, shown as the
/// Properties section names them, taken by a new entity and refused in
/// words; CPLOTSTYLE refused in a drawing that plots by color; CECOLOR and
/// CELWEIGHT written to a DXF file and read back.
#[test]
fn the_current_color_weight_and_transparency_are_taken_by_new_entities() {
    use crate::entity::{Color, Lineweight, Transparency};
    let mut d = Drafting::new();
    for name in ["CECOLOR", "CELWEIGHT", "CETRANSPARENCY"] {
        assert_eq!(value(&d, name).as_deref(), Some("ByLayer"), "{name}");
    }
    let plain = d.new_common();
    assert_eq!(plain.color, Color::ByLayer);
    assert_eq!(plain.lineweight, Lineweight::ByLayer);
    assert_eq!(plain.transparency, Transparency::ByLayer);

    set(&mut d, "cecolor", "red").unwrap();
    assert_eq!(value(&d, "CECOLOR").as_deref(), Some("Red"));
    set(&mut d, "CECOLOR", "Color 30").unwrap();
    assert_eq!(d.new_common().color, Color::Index(30));
    set(&mut d, "CECOLOR", "#336699").unwrap();
    assert_eq!(value(&d, "CECOLOR").as_deref(), Some("#336699"));
    assert_eq!(d.new_common().color, Color::Rgb([0x33, 0x66, 0x99]));
    let refused = set(&mut d, "CECOLOR", "reddish").unwrap_err();
    assert!(refused.contains("CECOLOR is"), "{refused}");
    assert_eq!(d.new_common().color, Color::Rgb([0x33, 0x66, 0x99]));

    set(&mut d, "CELWEIGHT", "0.35 mm").unwrap();
    assert_eq!(value(&d, "CELWEIGHT").as_deref(), Some("0.35 mm"));
    assert_eq!(d.new_common().lineweight, Lineweight::Hundredths(35));
    // As the variable keeps it too.
    set(&mut d, "CELWEIGHT", "-3").unwrap();
    assert_eq!(d.new_common().lineweight, Lineweight::Default);
    set(&mut d, "CELWEIGHT", "50").unwrap();
    assert_eq!(d.new_common().lineweight, Lineweight::Hundredths(50));
    assert!(set(&mut d, "CELWEIGHT", "0.33").is_err());

    set(&mut d, "CETRANSPARENCY", "40").unwrap();
    assert_eq!(value(&d, "CETRANSPARENCY").as_deref(), Some("40"));
    assert!(matches!(
        d.new_common().transparency,
        Transparency::Alpha(_)
    ));
    assert!(set(&mut d, "CETRANSPARENCY", "95").is_err());
    set(&mut d, "CETRANSPARENCY", "ByBlock").unwrap();
    assert_eq!(d.new_common().transparency, Transparency::ByBlock);

    // A new drawing plots by color: no current plot style to set.
    assert_eq!(value(&d, "CPLOTSTYLE").as_deref(), Some("ByColor"));
    assert!(set(&mut d, "CPLOTSTYLE", "Thick").is_err());

    // DXF: the color and weight as the header's own variables.
    set(&mut d, "CELWEIGHT", "0.35").unwrap();
    let text = crate::dxf::write(&d, &crate::dxf::WriteOptions::default());
    assert!(text.contains("$CECOLOR") && text.contains("$CELWEIGHT"));
    assert!(!text.contains("CETRANSPARENCY"));
    let back = crate::dxf::read(text.as_bytes()).unwrap().drafting;
    assert_eq!(value(&back, "CECOLOR").as_deref(), Some("#336699"));
    assert_eq!(value(&back, "CELWEIGHT").as_deref(), Some("0.35 mm"));
}

#[test]
fn a_file_variable_is_read_only_and_an_unknown_one_refused() {
    let mut d = Drafting::new();
    d.header_mut().others.push(HeaderVar {
        name: "$ACADMAINTVER".to_string(),
        groups: vec![RawGroup::new(70, "105")],
    });
    assert!(known(&d, "acadmaintver"));
    assert!(read_only("ACADMAINTVER"));
    assert_eq!(value(&d, "ACADMAINTVER").as_deref(), Some("105"));
    assert!(set(&mut d, "ACADMAINTVER", "1").is_err());
    assert!(!known(&d, "NOSUCHVAR"));
    assert_eq!(value(&d, "NOSUCHVAR"), None);
    let refused = set(&mut d, "NOSUCHVAR", "1").unwrap_err();
    assert!(refused.contains("no variable"), "{refused}");
    assert!(names(&d).contains(&"ACADMAINTVER".to_string()));
}

// --- Edit Polyline's spline fit (mitcad#5320) -------------------------------------

/// A closed polyline of four vertices: four frame segments.
fn square(d: &mut Drafting) -> crate::handle::Handle {
    let p = crate::entity::Polyline::new(
        [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]]
            .iter()
            .map(|p| crate::entity::Vertex::at(*p))
            .collect(),
        true,
    );
    let common = d.new_common();
    d.add(
        &crate::space::SpaceId::Model,
        common,
        crate::entity::EntityKind::Polyline(p),
    )
    .unwrap()
}

fn polyline(d: &Drafting, h: crate::handle::Handle) -> crate::entity::Polyline {
    match &d.model.get(h).expect("the polyline").kind {
        crate::entity::EntityKind::Polyline(p) => p.clone(),
        other => panic!("not a polyline: {other:?}"),
    }
}

#[test]
fn the_spline_type_and_segments_are_set_shown_and_refused() {
    let mut d = Drafting::new();
    for name in ["SPLINETYPE", "SPLINESEGS"] {
        assert!(known(&d, name) && !read_only(name), "{name}");
        assert!(names(&d).contains(&name.to_string()), "{name}");
    }
    // A new drawing's: cubic, 8 points to a frame segment.
    assert_eq!(value(&d, "splinetype").as_deref(), Some("6"));
    assert_eq!(value(&d, "SPLINESEGS").as_deref(), Some("8"));

    set(&mut d, "splinetype", "5").unwrap();
    assert_eq!(value(&d, "SPLINETYPE").as_deref(), Some("5"));
    assert_eq!(
        crate::pedit::spline_type(&d),
        crate::entity::PolylineFit::Quadratic
    );
    for refused in ["7", "0", "x", "5.0"] {
        assert_eq!(
            set(&mut d, "SPLINETYPE", refused).unwrap_err(),
            "SPLINETYPE is 5 (quadratic) or 6 (cubic).",
            "{refused}"
        );
    }
    assert_eq!(value(&d, "SPLINETYPE").as_deref(), Some("5"));
    set(&mut d, "$SPLINETYPE", "6").unwrap();
    assert_eq!(
        crate::pedit::spline_type(&d),
        crate::entity::PolylineFit::Cubic
    );

    set(&mut d, "SPLINESEGS", "12").unwrap();
    assert_eq!(value(&d, "SPLINESEGS").as_deref(), Some("12"));
    assert_eq!(crate::pedit::spline_segments_of(&d), 12);
    // A negative value is kept as typed; Spline takes its size.
    set(&mut d, "splinesegs", "-4").unwrap();
    assert_eq!(value(&d, "SPLINESEGS").as_deref(), Some("-4"));
    assert_eq!(crate::pedit::spline_segments_of(&d), 4);
    set(&mut d, "SPLINESEGS", "-32768").unwrap();
    set(&mut d, "SPLINESEGS", "32767").unwrap();
    for refused in ["0", "32768", "-32769", "2.5", "many"] {
        let message = set(&mut d, "SPLINESEGS", refused).unwrap_err();
        assert_eq!(
            message,
            "SPLINESEGS is the points a spline fit puts on a frame segment: \
             a whole number from -32768 to 32767, not 0.",
            "{refused}"
        );
    }
    assert_eq!(value(&d, "SPLINESEGS").as_deref(), Some("32767"));
}

#[test]
fn the_spline_type_and_segments_are_written_and_read_back() {
    let mut d = Drafting::new();
    set(&mut d, "SPLINETYPE", "5").unwrap();
    set(&mut d, "SPLINESEGS", "-12").unwrap();
    // DXF.
    let text = crate::dxf::write(&d, &crate::dxf::WriteOptions::default());
    assert!(text.contains("$SPLINETYPE") && text.contains("$SPLINESEGS"));
    let back = crate::dxf::read(text.as_bytes()).unwrap().drafting;
    assert_eq!(value(&back, "SPLINETYPE").as_deref(), Some("5"));
    assert_eq!(value(&back, "SPLINESEGS").as_deref(), Some("-12"));
    // DWG, in every version written.
    for v in mitcad_dwg::from_dxf::VERSIONS {
        let written = crate::dwg::write(&d, &crate::dxf::WriteOptions::default(), Some(v))
            .unwrap_or_else(|e| panic!("{v}: {e}"));
        let back = crate::dwg::read(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        let back = &back.dxf.drafting;
        assert_eq!(value(back, "SPLINETYPE").as_deref(), Some("5"), "{v}");
        assert_eq!(value(back, "SPLINESEGS").as_deref(), Some("-12"), "{v}");
    }
    // A drawing that never set them reads back with a new drawing's.
    let plain = Drafting::new();
    let written = crate::dwg::write(&plain, &crate::dxf::WriteOptions::default(), None).unwrap();
    let back = crate::dwg::read(&written.bytes).unwrap();
    assert_eq!(
        value(&back.dxf.drafting, "SPLINETYPE").as_deref(),
        Some("6")
    );
    assert_eq!(
        value(&back.dxf.drafting, "SPLINESEGS").as_deref(),
        Some("8")
    );
}

#[test]
fn edit_polyline_spline_after_splinetype_5_gives_a_quadratic_frame() {
    use crate::command::{CommandLine, Ending, Input, Registry};
    use crate::entity::PolylineFit;
    let mut d = Drafting::new();
    let h = square(&mut d);
    let original = polyline(&d, h);
    let mut line = CommandLine::new(Registry::standard());
    let mut give =
        |d: &mut Drafting, input: Input| line.input(d, &crate::space::SpaceId::Model, input);
    let typed = |t: &str| Input::Text {
        text: t.to_string(),
        cursor: None,
    };

    // The names typed alone, each with its default; a value refused in
    // words and asked again.
    let r = give(&mut d, typed("splinetype"));
    let prompt = r.prompt.expect("asked");
    assert_eq!(prompt.prompt, "New value for SPLINETYPE");
    assert_eq!(prompt.default.as_deref(), Some("6"));
    let r = give(&mut d, typed("4"));
    assert_eq!(
        r.message.as_deref(),
        Some("SPLINETYPE is 5 (quadratic) or 6 (cubic).")
    );
    assert!(r.ended.is_none());
    let r = give(&mut d, typed("5"));
    assert_eq!(r.ended, Some(Ending::Finished));
    let r = give(&mut d, typed("set"));
    assert!(r.message.is_none(), "{r:?}");
    let r = give(&mut d, typed("splinesegs"));
    assert_eq!(r.prompt.expect("asked").default.as_deref(), Some("8"));
    let r = give(&mut d, typed("0"));
    assert!(r.message.is_some() && r.ended.is_none(), "{r:?}");
    give(&mut d, typed("3"));
    assert_eq!(value(&d, "SPLINESEGS").as_deref(), Some("3"));

    // Edit Polyline › Spline takes them: a quadratic B-spline of the
    // frame, 3 points to each of its 4 segments.
    for input in [
        typed("pe"),
        Input::Pick {
            handle: h,
            at: [0.0, 0.0],
        },
        typed("s"),
    ] {
        let r = give(&mut d, input.clone());
        assert!(r.message.is_none(), "{input:?} refused: {r:?}");
    }
    let p = polyline(&d, h);
    assert_eq!(crate::pedit::fit_of(&p), Some(PolylineFit::Quadratic));
    assert_eq!(p.vertices.len(), 12);
    assert_eq!(crate::pedit::frame(&p).len(), 4);
    let mut expected = original.clone();
    crate::pedit::spline(&mut expected, PolylineFit::Quadratic, 3);
    assert_eq!(p.vertices.len(), expected.vertices.len());
    assert!(
        p.vertices
            .iter()
            .zip(&expected.vertices)
            .all(|(a, b)| mitcad_geom2d::geometry::dist(a.at, b.at) < 1e-9)
    );
    let mut cubic = original.clone();
    crate::pedit::spline(&mut cubic, PolylineFit::Cubic, 3);
    assert!(
        p.vertices
            .iter()
            .zip(&cubic.vertices)
            .any(|(a, b)| mitcad_geom2d::geometry::dist(a.at, b.at) > 1e-6),
        "a quadratic fit, not the cubic one"
    );
    let r = give(&mut d, Input::Enter);
    assert_eq!(r.ended, Some(Ending::Finished));

    // The model's Edit Polyline without a type takes the drawing's too.
    let mut d2 = Drafting::new();
    let h2 = square(&mut d2);
    set(&mut d2, "SPLINETYPE", "5").unwrap();
    crate::pedit::edit_polylines(
        &mut d2,
        &crate::space::SpaceId::Model,
        &[h2],
        "spline",
        &crate::pedit::EditValues::default(),
        true,
    )
    .unwrap();
    let p2 = polyline(&d2, h2);
    assert_eq!(crate::pedit::fit_of(&p2), Some(PolylineFit::Quadratic));
    assert_eq!(p2.vertices.len(), 4 * 8);
}
