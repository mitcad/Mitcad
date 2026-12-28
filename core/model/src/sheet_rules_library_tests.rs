// SPDX-License-Identifier: MIT
//! The files of library sheet rules, their loading and import plans, and
//! the built-in rules (mitcad#6984).

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use super::*;
use crate::sheet::allowance_table::BendTablePreset;

fn folder(name: &str) -> PathBuf {
    let dir = crate::testing::unique_temp_path(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// Rules with every field that is not a default.
fn values(allowance: Value) -> Value {
    json!({"thickness": 1.5, "bend_radius": 2, "allowance": allowance,
           "reference_side": "back",
           "bend_relief": {"type": "slit", "width": 0, "depth": 0},
           "corner_relief": {"type": "rectangular", "width": 1.5, "depth": 3},
           "process": "board", "kerf": 0.2, "flute": "B",
           "flange_corner_relief": false})
}

fn item(id: &str, name: &str, version: u32, allowance: Value) -> Value {
    json!({"id": id, "version": version, "name": name, "category": "Shop press",
           "material": {"id": "steel", "name": "Steel"}, "rules": values(allowance)})
}

fn k(value: f64) -> Value {
    json!({"type": "k_factor", "k": value})
}

fn file(items: &[Value]) -> Vec<u8> {
    json!({"format": FORMAT, "schema": SCHEMA, "rules": items})
        .to_string()
        .into_bytes()
}

fn write(folder: &Path, name: &str, items: &[Value]) {
    std::fs::write(folder.join(name), file(items)).unwrap();
}

fn names(place: &PlaceRules) -> Vec<&str> {
    place.rules.iter().map(|r| r.item.name.as_str()).collect()
}

#[test]
fn a_file_keeps_every_field_of_every_unfold_method() {
    let methods = [
        k(0.38),
        json!({"type": "bend_allowance", "allowance": 3.21}),
        json!({"type": "bend_deduction", "deduction": -0.1}),
        json!({"type": "crease_table", "rows": [
            {"thickness": 3, "flute": "B", "direction": "along", "side": "inner", "deduction": 2.5},
            {"thickness": 4, "allowance": 5.5}]}),
        json!({"type": "kerf_bend", "slit_length": 20, "gap": 3, "pitch": 1.5, "slit_width": 0.15}),
        json!({"type": "bend_table", "values": "deduction", "rows": [
            {"thickness": 1.5, "radius": 2, "angle_deg": 90, "value": 2.9},
            {"thickness": 1.5, "radius": 2, "angle_deg": 45, "value": 1.1}]}),
        json!({"type": "equation", "expression": "angle * (radius + 0.4 * thickness)"}),
    ];
    let items: Vec<Value> = methods
        .iter()
        .enumerate()
        .map(|(i, m)| item(&format!("r{i}"), &format!("Rules {i}"), 3, m.clone()))
        .collect();
    let read = parse_file(&file(&items)).unwrap();
    assert_eq!(read.len(), methods.len());
    for (item, given) in read.iter().zip(&items) {
        let written = serde_json::to_value(item).unwrap();
        assert!(same_value(&written, given), "{written}\n{given}");
    }
    assert_eq!(parse_file(file_text(&read).as_bytes()).unwrap(), read);
}

/// The limits for the Manufacturing Check (mitcad#7292): kept as given, no
/// change of value where a default is written out, and nothing where none is
/// given.
#[test]
fn a_file_keeps_the_limits_for_the_manufacturing_check() {
    let mut given = item("a", "Press", 1, k(0.4));
    given["rules"]["manufacturing"] = json!({
        "hole_to_bend": {"times": 3}, "smallest_hole": {"length": 2.5},
        "largest_blank": {"width": 1250, "length": 2500}, "longest_bend": 2000});
    let read = parse_file(&file(&[given.clone()])).unwrap();
    let written = serde_json::to_value(&read[0]).unwrap();
    assert!(same_value(&written, &given), "{written}\n{given}");
    let plain = parse_file(&file(&[item("a", "Press", 1, k(0.4))])).unwrap();
    assert_eq!(plain[0].rules.manufacturing, None);
    assert!(!plain[0].same_values(&read[0]));
    let mut defaults = item("a", "Press", 1, k(0.4));
    defaults["rules"]["manufacturing"] =
        json!({"hole_to_bend": {"times": 2}, "smallest_web": {"times": 1}});
    let defaults = parse_file(&file(&[defaults])).unwrap();
    assert!(plain[0].same_values(&defaults[0]));
    let mut none = plain[0].clone();
    none.rules.manufacturing = Some(Default::default());
    assert_eq!(none.settled().unwrap().rules.manufacturing, None);
    let mut wrong = item("a", "Press", 1, k(0.4));
    wrong["rules"]["manufacturing"] = json!({"smallest_hole": {"times": 0}});
    let problem = parse_file(&file(&[wrong])).unwrap_err();
    assert!(
        problem.contains("Smallest Hole must be more than 0"),
        "{problem}"
    );
}

/// A long name that is taken is cut: the numbered one still loads.
#[test]
fn a_numbered_name_is_no_longer_than_a_name_may_be() {
    assert_eq!(numbered(" Shop ", |n| n != "Shop (3)"), "Shop (3)");
    let long = "a".repeat(MAX_NAME);
    let free = numbered(&long, |n| n == long);
    assert_eq!(free.chars().count(), MAX_NAME);
    assert!(free.ends_with("a (2)"));
}

#[test]
fn a_bend_table_is_kept_as_its_rows() {
    let csv = "thickness_mm,radius_mm,angle_deg,allowance_mm\n1.5,2,90,4.2\n";
    let read = parse_file(&file(&[
        item(
            "a",
            "From CSV",
            1,
            json!({"type": "bend_table", "csv": csv}),
        ),
        item(
            "b",
            "Shipped",
            1,
            json!({"type": "bend_table", "preset": "steel"}),
        ),
    ]))
    .unwrap();
    let rows = |i: usize| match &read[i].rules.allowance {
        Allowance::BendTable { rows, csv, .. } => {
            assert_eq!(*csv, None);
            rows.clone()
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(rows(0).len(), 1);
    assert_eq!(rows(1), BendTablePreset::find("steel").unwrap().rows());
}

#[test]
fn wrong_files_say_what_is_wrong() {
    let problem = |data: &[u8]| parse_file(data).unwrap_err();
    assert!(problem(b"{").contains("not a JSON file"));
    assert!(problem(b"{\"format\": \"x\"}").contains("not a file of sheet rules"));
    let newer = json!({"format": FORMAT, "schema": SCHEMA + 1, "rules": []});
    assert!(problem(newer.to_string().as_bytes()).contains("newer MitCad"));
    let thin = {
        let mut thin = item("a", "Thin", 1, k(0.4));
        thin["rules"]["thickness"] = json!(0);
        problem(&file(&[thin]))
    };
    assert!(thin.starts_with("rules 1 (Thin)"), "{thin}");
    let nameless = problem(&file(&[item("a", " ", 1, k(0.4))]));
    assert!(nameless.contains("need a name"), "{nameless}");
    let twice = problem(&file(&[
        item("a", "One", 1, k(0.4)),
        item("a", "Two", 1, k(0.4)),
    ]));
    assert!(twice.contains("same id"), "{twice}");
    let mut boxed = item("a", "Box", 1, k(0.4));
    boxed["rules"]["standard_box"] = json!({"style": "fefco_0201"});
    assert!(problem(&file(&[boxed])).contains("standard box"));
}

#[test]
fn a_place_loads_its_good_files_and_reports_the_others() {
    let dir = folder("sheet-rules-load");
    write(&dir, "a.json", &[item("a", "Thick", 1, k(0.4))]);
    let mut other = item("b", "Alone", 2, k(0.4));
    other["category"] = json!("");
    write(&dir, "b.json", &[other]);
    write(&dir, "c.json", &[item("a", "Copied by hand", 1, k(0.4))]);
    write(&dir, "d.json", &[item("d", "Thick", 1, k(0.4))]);
    write(
        &dir,
        "e.json",
        &[item("e", "E", 1, k(0.4)), item("f", "F", 1, k(0.4))],
    );
    std::fs::write(dir.join("notes.txt"), "no rules").unwrap();
    let place = load_place(RulesPlace::User, Some(&dir));
    // Without a category first.
    assert_eq!(names(&place), ["Alone", "Thick"]);
    let problems: Vec<String> = place.problems.iter().map(RulesProblem::text).collect();
    assert_eq!(problems.len(), 3, "{problems:?}");
    assert!(problems[0].starts_with("c.json") && problems[0].contains("same id"));
    assert!(problems[1].starts_with("d.json") && problems[1].contains("same name"));
    assert!(problems[2].starts_with("e.json") && problems[2].contains("Import"));
    // No folder yet: an empty place without problems.
    let none = load_place(RulesPlace::Project, Some(&dir.join("missing")));
    assert!(none.rules.is_empty() && none.problems.is_empty());
}

#[test]
fn an_import_adds_matches_and_asks_about_clashes() {
    let dir = folder("sheet-rules-import");
    write(&dir, "same.json", &[item("same", "Same", 1, k(0.4))]);
    write(&dir, "clash.json", &[item("clash", "Clash", 2, k(0.4))]);
    let place = load_place(RulesPlace::User, Some(&dir));
    // A file has a name only once; the first has another one there.
    let data = file(&[
        item("same", "Renamed", 1, k(0.4)),
        item("clash", "Clash", 2, k(0.5)),
        item("new", "Same", 1, k(0.3)),
    ]);
    let plan = |choice| plan_import(&place, &dir, &data, choice, &|_| 4);
    assert!(plan(None).unwrap_err().contains("Clash"));

    let kept = plan(Some(ClashChoice::KeepExisting)).unwrap();
    assert_eq!(kept.matched, ["Same"]);
    assert_eq!(kept.kept, ["Clash"]);
    // New rules whose name is taken get a number.
    assert_eq!(kept.added, ["Same (2)"]);
    assert_eq!(kept.writes.len(), 1);

    let replaced = plan(Some(ClashChoice::Replace)).unwrap();
    let written = replaced
        .writes
        .iter()
        .find(|(path, _)| path.ends_with("clash.json"))
        .map(|(_, text)| parse_file(text.as_bytes()).unwrap())
        .expect("the clashing file is written over");
    assert_eq!(written[0].id, "clash");
    // Past the version a design knows.
    assert_eq!(written[0].version, 5);

    let both = plan(Some(ClashChoice::KeepBoth)).unwrap();
    assert_eq!(both.added, ["Clash (2)", "Same (2)"]);
    let ids: Vec<String> = both
        .writes
        .iter()
        .map(|(_, text)| parse_file(text.as_bytes()).unwrap().remove(0).id)
        .collect();
    assert_ne!(ids[0], "clash");
    assert_eq!(ids[1], "new");
}

#[test]
fn the_built_in_rules_are_valid_and_match_the_shipped_bend_tables() {
    let items = built_in();
    assert_eq!(items.len(), 12);
    // Written and read back as any other: ids and names each once.
    assert_eq!(parse_file(file_text(items).as_bytes()).unwrap(), items);
    for item in items {
        let material = item.material.as_ref().unwrap();
        assert!(
            crate::material::built_in_material(&material.id).is_some(),
            "{}",
            material.id
        );
        let table = match material.id.as_str() {
            "aluminum" => "aluminium",
            other => other,
        };
        let row = BendTablePreset::find(table)
            .unwrap()
            .rows()
            .into_iter()
            .find(|r| {
                r.thickness == item.rules.thickness
                    && r.radius == item.rules.bend_radius
                    && r.angle_deg == 90.0
            })
            .unwrap_or_else(|| panic!("no shipped row for {}", item.name));
        let fold = item
            .rules
            .fold_allowance(std::f64::consts::FRAC_PI_2, None)
            .unwrap();
        let flat =
            std::f64::consts::FRAC_PI_2 * (item.rules.bend_radius + fold.k * item.rules.thickness);
        // The K-factor has three decimals.
        assert!((flat - row.value).abs() < 0.004, "{}: {flat}", item.name);
    }
}
