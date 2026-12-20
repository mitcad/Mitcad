// SPDX-License-Identifier: MIT
//! Tests of the named views (mitcad#5226): saved, renamed and deleted, read
//! from a DXF file's `VIEW` table with their twist and UCS and written back
//! in every version, a 3D view kept as the file has it, a paper space
//! view's sheet and unit, and the model space's active view read from the
//! `*ACTIVE` viewport and written back.

use std::f64::consts::FRAC_PI_2;

use super::*;
use crate::dxf::{DxfVersion, WriteOptions};

fn near(a: P2, b: P2) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-9
}

fn near_window(a: &ViewWindow, b: &ViewWindow) -> bool {
    near(a.center, b.center)
        && (a.height - b.height).abs() < 1e-9
        && (a.width - b.width).abs() < 1e-9
}

fn g(code: i32, value: &str) -> RawGroup {
    RawGroup(code, value.to_string())
}

fn window(center: P2, height: f64, width: f64) -> ViewWindow {
    ViewWindow::new(center, height, width).unwrap()
}

/// A DXF file of a `VPORT` table with its `*ACTIVE` viewport and a `VIEW`
/// table of a turned model space view with a UCS, a paper space view and a
/// 3D view; `units` its `$INSUNITS`.
fn file(units: &str) -> String {
    let text = format!(
        "0|SECTION|2|HEADER|9|$INSUNITS|70|{units}|0|ENDSEC\
        |0|SECTION|2|TABLES\
        |0|TABLE|2|VPORT|5|8|70|1\
        |0|VPORT|5|30|100|AcDbSymbolTableRecord|100|AcDbViewportTableRecord|2|*ACTIVE|70|0\
        |10|0|20|0|11|1|21|1|12|60|22|40|16|0|26|0|36|1|17|0|27|0|37|0|40|80|41|1.5|51|0\
        |0|ENDTAB\
        |0|TABLE|2|VIEW|5|6|70|3\
        |0|VIEW|5|50|100|AcDbSymbolTableRecord|100|AcDbViewTableRecord|2|Plan|70|0\
        |40|30|10|0|20|20|41|60|11|0|21|0|31|1|12|100|22|50|32|0|42|50|43|0|44|0|50|90\
        |71|0|281|0|72|1|110|5|120|5|130|0|111|0|121|1|131|0|112|-1|122|0|132|0|79|0|146|0\
        |0|VIEW|5|51|100|AcDbSymbolTableRecord|100|AcDbViewTableRecord|2|Title|70|1\
        |40|297|10|210|20|148.5|41|420|11|0|21|0|31|1|12|0|22|0|32|0|42|50|43|0|44|0|50|0\
        |71|0|281|0|72|0\
        |0|VIEW|5|52|100|AcDbSymbolTableRecord|100|AcDbViewTableRecord|2|Side|70|0\
        |40|30|10|0|20|0|41|60|11|1|21|0|31|0|12|0|22|0|32|0|42|50|43|0|44|0|50|0\
        |71|0|281|0|72|0\
        |0|ENDTAB|0|ENDSEC|0|EOF|"
    );
    text.replace('|', "\n")
}

#[test]
fn a_window_by_corners_and_its_corners() {
    let w = ViewWindow::of_corners([10.0, 40.0], [-10.0, 20.0]).unwrap();
    assert!(near(w.center, [0.0, 30.0]));
    assert_eq!((w.height, w.width), (20.0, 20.0));
    assert!(near(w.min(), [-10.0, 20.0]) && near(w.max(), [10.0, 40.0]));
    assert!(ViewWindow::of_corners([0.0, 0.0], [5.0, 0.0]).is_none());
    assert!(ViewWindow::new([0.0, f64::NAN], 1.0, 1.0).is_none());
    assert!(w.same_as(&w.scaled(1.0)));
    assert!(near(w.scaled(2.0).center, [0.0, 60.0]));
}

#[test]
fn views_are_saved_renamed_described_and_deleted() {
    let mut d = Drafting::new();
    let a = window([10.0, 20.0], 30.0, 40.0);
    let h = d.save_named_view("Plan", None, a, 0.0, None).unwrap();
    assert_eq!(d.named_view("plan").unwrap().handle, h);
    // Saving under the same name (any case) gives the view the window.
    let b = window([1.0, 2.0], 3.0, 4.0);
    let ucs = Ucs::new([5.0, 5.0], FRAC_PI_2);
    assert_eq!(
        d.save_named_view("PLAN", None, b, 0.0, Some(ucs)).unwrap(),
        h
    );
    assert_eq!(d.tables.views.iter().count(), 1);
    let v = d.named_view("Plan").unwrap();
    assert!(near_window(&v.window, &b));
    assert!(v.ucs.unwrap().same_as(&ucs));
    // A paper space view.
    let paper = d
        .save_named_view("Title", Some("*Paper_Space".to_string()), a, 0.0, None)
        .unwrap();
    assert_ne!(paper, h);
    assert_eq!(
        d.named_view("title").unwrap().space(),
        SpaceId::Paper("*Paper_Space".to_string())
    );
    // Names DXF does not take.
    assert!(d.save_named_view("a/b", None, a, 0.0, None).is_err());
    assert!(d.save_named_view("  ", None, a, 0.0, None).is_err());
    // Renamed: refused onto another view's name.
    assert!(d.rename_named_view("Plan", "title").is_err());
    d.rename_named_view("Plan", "Floor").unwrap();
    assert!(d.named_view("Plan").is_none());
    assert_eq!(d.named_view("floor").unwrap().handle, h);
    assert!(d.rename_named_view("Nothing", "Else").is_err());
    // Category, description and layer state.
    d.set_named_view_details(
        "Floor",
        Some("Plans"),
        Some("The ground floor"),
        Some("Walls"),
    )
    .unwrap();
    let v = d.named_view("Floor").unwrap();
    assert_eq!(
        (
            v.category.as_str(),
            v.description.as_str(),
            v.layer_state.as_str()
        ),
        ("Plans", "The ground floor", "Walls")
    );
    assert!(
        d.set_named_view_details("Floor", None, Some("two\nlines"), None)
            .is_err()
    );
    // Deleted.
    d.delete_named_view("FLOOR").unwrap();
    assert!(d.named_view("Floor").is_none());
    assert!(d.delete_named_view("Floor").is_err());
    // The handles stay the tables'.
    assert!(d.tables.handles().contains(&paper));
}

#[test]
fn a_view_record_reads_its_twist_and_ucs_and_writes_them_back() {
    let rest = [
        g(100, "AcDbSymbolTableRecord"),
        g(100, "AcDbViewTableRecord"),
        g(2, "Plan"),
        g(70, "0"),
        g(40, "30"),
        g(10, "0"),
        g(20, "20"),
        g(41, "60"),
        g(11, "0"),
        g(21, "0"),
        g(31, "1"),
        g(12, "100"),
        g(22, "50"),
        g(32, "0"),
        g(50, "90"),
        g(72, "1"),
        g(110, "5"),
        g(120, "5"),
        g(130, "0"),
        g(111, "0"),
        g(121, "1"),
        g(131, "0"),
        g(112, "-1"),
        g(122, "0"),
        g(132, "0"),
        g(79, "0"),
    ];
    let read = NamedView::from_dxf(Handle(0x50), Attached::default(), &rest, 1.0).unwrap();
    let v = read.view;
    assert_eq!(v.name, "Plan");
    assert_eq!(v.paper, None);
    // The middle in the model space: (0, 20) turned back a quarter, from
    // the target.
    assert!(near(v.window.center, [120.0, 50.0]), "{:?}", v.window);
    assert_eq!((v.window.height, v.window.width), (30.0, 60.0));
    assert!((v.twist - FRAC_PI_2).abs() < 1e-12);
    let ucs = v.ucs.unwrap();
    assert!(near(ucs.origin, [5.0, 5.0]));
    assert!((ucs.angle - FRAC_PI_2).abs() < 1e-12);
    // Written back: the groups in their order, read again the same.
    let groups = v.dxf_groups(1.0);
    let codes: Vec<i32> = groups.iter().map(|g| g.0).collect();
    let want: Vec<i32> = rest.iter().map(|g| g.0).collect();
    assert_eq!(codes, want);
    let again = NamedView::from_dxf(Handle(0x50), Attached::default(), &groups, 1.0)
        .unwrap()
        .view;
    assert!(near_window(&again.window, &v.window));
    assert!((again.twist - v.twist).abs() < 1e-12);
    assert!(again.ucs.unwrap().same_as(&ucs));
    // Without its UCS: 72 is 0 and the UCS's groups are left out.
    let mut plain = v.clone();
    plain.ucs = None;
    let groups = plain.dxf_groups(1.0);
    assert!(groups.iter().any(|g| g.0 == 72 && g.1 == "0"));
    assert!(!groups.iter().any(|g| UCS_CODES.contains(&g.0) || g.0 == 79));
    // A new view's groups: DXF's order, read back the same.
    let new = NamedView::new(
        Handle(0x60),
        "New".to_string(),
        None,
        window([1.0, 2.0], 3.0, 4.0),
        0.0,
        Some(Ucs::new([1.0, 1.0], 0.5)),
    );
    let groups = new.dxf_groups(1.0);
    assert_eq!(groups[0], g(100, "AcDbSymbolTableRecord"));
    assert_eq!(groups[2], g(2, "New"));
    let again = NamedView::from_dxf(Handle(0x60), Attached::default(), &groups, 1.0)
        .unwrap()
        .view;
    assert!(near_window(&again.window, &new.window));
    assert!(again.ucs.unwrap().same_as(&new.ucs.unwrap()));
}

#[test]
fn three_d_views_are_not_read() {
    let base = [
        g(2, "Side"),
        g(70, "0"),
        g(40, "30"),
        g(41, "60"),
        g(11, "1"),
        g(21, "0"),
        g(31, "0"),
    ];
    assert!(NamedView::from_dxf(Handle(1), Attached::default(), &base, 1.0).is_none());
    let mut perspective = base.to_vec();
    perspective[4] = g(11, "0");
    perspective[6] = g(31, "1");
    assert!(NamedView::from_dxf(Handle(1), Attached::default(), &perspective, 1.0).is_some());
    perspective.push(g(71, "1"));
    assert!(NamedView::from_dxf(Handle(1), Attached::default(), &perspective, 1.0).is_none());
    // A UCS out of the plane.
    let mut tilted = base.to_vec();
    tilted[4] = g(11, "0");
    tilted[6] = g(31, "1");
    tilted.extend([g(72, "1"), g(111, "0"), g(121, "0"), g(131, "1")]);
    assert!(NamedView::from_dxf(Handle(1), Attached::default(), &tilted, 1.0).is_none());
}

#[test]
fn a_paper_space_views_sheet_and_details_are_mitcads_extended_data() {
    let mut v = NamedView::new(
        Handle(0x70),
        "Title".to_string(),
        Some("*Paper_Space0".to_string()),
        window([210.0, 148.5], 297.0, 420.0),
        0.0,
        None,
    );
    v.category = "Sheets".to_string();
    v.description = "The title block".to_string();
    v.layer_state = "Print".to_string();
    let x = v.own_xdata(Some("Layout2")).unwrap();
    assert_eq!(x.app, VIEW_APP);
    let mut attached = Attached::default();
    attached.xdata.push(XData {
        app: "OTHER".to_string(),
        groups: vec![g(1000, "kept")],
    });
    attached.xdata.push(x);
    // In inches: the file's numbers are the paper's over 25.4.
    let groups = v.dxf_groups(1.0 / 25.4);
    assert!(groups.iter().any(|g| g.0 == 70 && g.1 == "1"));
    let read = NamedView::from_dxf(Handle(0x70), attached, &groups, 25.4).unwrap();
    assert_eq!(read.layout, "Layout2");
    assert_eq!(read.view.paper.as_deref(), Some(""));
    assert!(near_window(&read.view.window, &v.window));
    assert_eq!(read.view.category, "Sheets");
    assert_eq!(read.view.description, "The title block");
    assert_eq!(read.view.layer_state, "Print");
    // MitCad's extended data is the fields'; another application's stays.
    assert_eq!(read.view.attached.xdata.len(), 1);
    assert_eq!(read.view.attached.xdata[0].app, "OTHER");
    // A model space view without details has none.
    let plain = NamedView::new(
        Handle(0x71),
        "Plain".to_string(),
        None,
        window([0.0, 0.0], 1.0, 1.0),
        0.0,
        None,
    );
    assert!(plain.own_xdata(None).is_none());
}

#[test]
fn the_active_view_is_read_from_the_active_viewport_and_written_over_it() {
    let groups = [
        g(2, "*ACTIVE"),
        g(12, "10"),
        g(22, "0"),
        g(17, "5"),
        g(27, "5"),
        g(40, "80"),
        g(41, "1.5"),
        g(51, "90"),
    ];
    let v = active_view_of(&groups).unwrap();
    // (10, 0) turned back a quarter is (0, -10), from the target.
    assert!(near(v.center, [5.0, -5.0]), "{v:?}");
    assert_eq!((v.height, v.width), (80.0, 120.0));
    // The same view: the record as it is.
    assert!(active_view_groups(&groups, &v).is_none());
    // Another: its middle, height and aspect written over the record's.
    let other = window([25.0, 15.0], 50.0, 200.0);
    let written = active_view_groups(&groups, &other).unwrap();
    assert_eq!(written.len(), groups.len());
    assert!(near_window(&active_view_of(&written).unwrap(), &other));
    // Looking from the side: no active view.
    let side = [g(16, "1"), g(26, "0"), g(36, "0"), g(40, "10")];
    assert!(active_view_of(&side).is_none());
}

#[test]
fn a_dxf_file_keeps_its_views_and_active_view_in_every_version() {
    let text = file("4");
    let read = crate::dxf::read(text.as_bytes()).unwrap();
    let d = &read.drafting;
    let plan = d.named_view("plan").unwrap();
    assert_eq!(plan.handle, Handle(0x50));
    assert!(near(plan.window.center, [120.0, 50.0]));
    assert!((plan.twist - FRAC_PI_2).abs() < 1e-12);
    assert!(plan.ucs.is_some());
    // The paper space view is the active layout's.
    let title = d.named_view("Title").unwrap();
    assert_eq!(title.paper.as_deref(), Some("*Paper_Space"));
    assert!(near(title.window.center, [210.0, 148.5]));
    // The 3D view is kept as the file has it.
    assert!(d.named_view("Side").is_none());
    assert!(d.objects.get(Handle(0x52)).is_some());
    // The active view, and the viewport kept.
    let active = d.tables.active_view.unwrap();
    assert!(near_window(&active, &window([60.0, 40.0], 80.0, 120.0)));
    assert!(d.objects.get(Handle(0x30)).is_some());
    // Saving a 3D view's name is refused.
    let mut edited = d.clone();
    assert!(
        edited
            .save_named_view("side", None, active, 0.0, None)
            .is_err()
    );
    // Saved and loaded the same.
    let saved = crate::save::save_inline(d);
    let json = serde_json::to_string(&saved).unwrap();
    let back = crate::save::load(&serde_json::from_str(&json).unwrap(), None, None).unwrap();
    assert_eq!(&back, d);

    // Written in every version and read again: the same views and active
    // view, the 3D one as it was.
    for version in [None]
        .into_iter()
        .chain(DxfVersion::ALL.into_iter().map(Some))
    {
        let options = WriteOptions {
            version,
            ..WriteOptions::default()
        };
        let out = crate::dxf::write(d, &options);
        let again = crate::dxf::read(out.as_bytes()).unwrap().drafting;
        for name in ["Plan", "Title"] {
            let (a, b) = (d.named_view(name).unwrap(), again.named_view(name).unwrap());
            assert!(near_window(&a.window, &b.window), "{version:?} {name}");
            assert!((a.twist - b.twist).abs() < 1e-9, "{version:?} {name}");
            assert_eq!(a.paper, b.paper, "{version:?} {name}");
            assert_eq!(a.ucs.is_some(), b.ucs.is_some(), "{version:?} {name}");
        }
        assert!(again.named_view("Side").is_none());
        assert!(
            again
                .objects
                .iter()
                .any(|o| o.kind == "VIEW" && o.value(2) == Some("Side")),
            "{version:?}"
        );
        assert!(near_window(&again.tables.active_view.unwrap(), &active));
    }

    // The view shown written as the active view.
    let mut shown = d.clone();
    let other = window([-5.0, 7.0], 12.0, 30.0);
    shown.set_active_view(Some(other));
    let out = crate::dxf::write(&shown, &WriteOptions::default());
    let again = crate::dxf::read(out.as_bytes()).unwrap().drafting;
    assert!(near_window(&again.tables.active_view.unwrap(), &other));
    assert_eq!(
        again
            .objects
            .iter()
            .filter(|o| o.kind == "VPORT" && o.value(2) == Some("*ACTIVE"))
            .count(),
        1
    );
}

#[test]
fn a_paper_space_view_is_written_in_the_drawings_unit() {
    // Inches ($INSUNITS 1): the file's 297 by 420 inches are paper
    // millimetres times 25.4.
    let text = file("1");
    let d = crate::dxf::read(text.as_bytes()).unwrap().drafting;
    let title = d.named_view("Title").unwrap();
    assert!(near(title.window.center, [210.0 * 25.4, 148.5 * 25.4]));
    assert!((title.window.height - 297.0 * 25.4).abs() < 1e-9);
    // The model space view is in the drawing's unit as it is.
    assert!(near(
        d.named_view("Plan").unwrap().window.center,
        [120.0, 50.0]
    ));
    let out = crate::dxf::write(&d, &WriteOptions::default());
    let again = crate::dxf::read(out.as_bytes()).unwrap().drafting;
    let back = again.named_view("Title").unwrap();
    assert!(
        near_window(&back.window, &title.window),
        "{:?}",
        back.window
    );
}

#[test]
fn a_dwg_files_views_are_read_in_every_version() {
    for v in mitcad_dwg::Version::ALL {
        let bytes = mitcad_dwg::sample2d::drawing_with_views(v);
        let read = crate::dwg::read(&bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        let d = &read.dxf.drafting;
        let detail = d
            .named_view("Detail")
            .unwrap_or_else(|| panic!("{v}: no view Detail"));
        // Its middle (30, 20) in display coordinates turned back by its
        // twist, from its target (10, 0).
        let twist = 30f64.to_radians();
        let (s, c) = (-twist).sin_cos();
        let middle = [10.0 + 30.0 * c - 20.0 * s, 30.0 * s + 20.0 * c];
        assert!(
            near_window(&detail.window, &window(middle, 40.0, 60.0)),
            "{v}: {:?}",
            detail.window
        );
        assert!((detail.twist - twist).abs() < 1e-9, "{v}");
        assert_eq!(detail.paper, None, "{v}");
        match detail.ucs {
            Some(ucs) => {
                assert!(v >= mitcad_dwg::Version::R2000, "{v}");
                assert!(near(ucs.origin, [5.0, 5.0]), "{v}: {ucs:?}");
                assert!(
                    (ucs.angle - std::f64::consts::FRAC_PI_4).abs() < 1e-9,
                    "{v}"
                );
            }
            None => assert!(v < mitcad_dwg::Version::R2000, "{v}: no UCS"),
        }
        let title = d
            .named_view("Title")
            .unwrap_or_else(|| panic!("{v}: no view Title"));
        assert!(title.paper.is_some(), "{v}");
        assert!(
            near_window(&title.window, &window([200.0, 40.0], 50.0, 80.0)),
            "{v}"
        );
        // Written as DXF and read again: the same views.
        let out = crate::dxf::write(d, &WriteOptions::default());
        let again = crate::dxf::read(out.as_bytes()).unwrap().drafting;
        assert!(near_window(
            &again.named_view("Detail").unwrap().window,
            &detail.window
        ));
        assert_eq!(again.named_view("Title").unwrap().paper, title.paper);
    }
    // A drawing without views has none.
    let bytes = mitcad_dwg::sample2d::drawing(mitcad_dwg::Version::R2018);
    let read = crate::dwg::read(&bytes).unwrap();
    assert!(read.dxf.drafting.tables.views.is_empty());
}

#[test]
fn a_new_drawings_views_and_active_view_are_written() {
    let mut d = Drafting::new();
    d.save_named_view(
        "Detail",
        None,
        window([3.0, 4.0], 10.0, 20.0),
        0.0,
        Some(Ucs::new([1.0, 2.0], 0.25)),
    )
    .unwrap();
    d.set_named_view_details("Detail", Some("Details"), None, None)
        .unwrap();
    d.set_active_view(Some(window([0.0, 0.0], 100.0, 160.0)));
    for version in DxfVersion::ALL {
        let options = WriteOptions {
            version: Some(version),
            ..WriteOptions::default()
        };
        let out = crate::dxf::write(&d, &options);
        assert!(out.contains(VIEW_APP), "{version:?}");
        let again = crate::dxf::read(out.as_bytes()).unwrap().drafting;
        let v = again.named_view("Detail").unwrap();
        assert!(near_window(&v.window, &window([3.0, 4.0], 10.0, 20.0)));
        assert_eq!(v.category, "Details");
        assert!((v.ucs.unwrap().angle - 0.25).abs() < 1e-12);
        let active = again.tables.active_view.unwrap();
        assert!(near_window(&active, &window([0.0, 0.0], 100.0, 160.0)));
    }
}
