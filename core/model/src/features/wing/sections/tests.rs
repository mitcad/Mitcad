// SPDX-License-Identifier: MIT
//! The edits of a wing's sections on definitions as a panel has them: which
//! inputs change and how they are written, and that a split leaves the wing
//! where it was. The stations' numbers are worked out by hand: a chord, an
//! incidence and a twist axis change evenly along a panel.

use std::collections::BTreeSet;

use serde_json::{Value, json};

use super::*;

fn def(value: Value) -> WingDef<ValueInput> {
    serde_json::from_value(value).unwrap()
}

fn naca(thickness: &str) -> Value {
    json!({"type": "naca_four_digit", "camber_ratio": "2 %",
           "camber_position_ratio": "40 %", "thickness_ratio": thickness})
}

/// A single panel in the old fields; the fields of `extra` beside its own.
fn single(extra: Value) -> Value {
    let mut wing = json!({"plane": "xy", "span": "800 mm", "root_chord": "300 mm",
        "tip_chord": "180 mm", "root_profile": naca("12 %"), "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        wing[key] = item.clone();
    }
    wing
}

/// A wing of the sections.
fn wing(sections: Value) -> Value {
    json!({"plane": "xy", "root_chord": "300 mm", "root_profile": naca("12 %"),
           "sections": sections, "operation": "new_body"})
}

/// The edit without a document: no parameters, no owner.
fn edited(value: &Value, edit: &SectionEdit) -> Result<(Value, String), String> {
    with(&Parameters::default(), None, value, edit)
}

fn with(
    parameters: &Parameters,
    owner: Option<FeatureUid>,
    value: &Value,
    edit: &SectionEdit,
) -> Result<(Value, String), String> {
    let done = apply(
        &def(value.clone()),
        edit,
        &Inputs {
            parameters,
            owner,
            stored: None,
        },
    )?;
    Ok((
        serde_json::to_value(&done.def).unwrap(),
        done.section.to_string(),
    ))
}

fn id(number: u32) -> SectionId {
    SectionId::new(number).unwrap()
}

#[test]
fn a_single_panel_becomes_the_section_p1_with_its_inputs() {
    let before = single(json!({"span": "HalfSpan = 800 mm", "sweep_angle": "12 deg",
        "dihedral_angle": 0.1, "incidence_angle": "2 deg", "twist_angle": "-3 deg",
        "tip_profile": naca("Thin = 9 %")}));
    let rename = SectionEdit::Rename {
        station: StationId::Section(SectionId::FIRST),
        name: Some(" Inner ".to_owned()),
        station_name: None,
    };
    let (after, section) = edited(&before, &rename).unwrap();
    assert_eq!(section, "p1");
    let mut expected = wing(json!([{"id": "p1", "name": "Inner",
        "span": "HalfSpan = 800 mm", "sweep_angle": "12 deg", "dihedral_angle": 0.1,
        "chord": "180 mm", "twist_angle": "-3 deg", "profile": naca("Thin = 9 %")}]));
    expected["center"] = after["center"].clone();
    expected["incidence_angle"] = json!("2 deg");
    assert_eq!(after, expected);
    // An empty name is none; the root's needs no sections.
    let unnamed = SectionEdit::Rename {
        station: StationId::Section(SectionId::FIRST),
        name: Some("  ".to_owned()),
        station_name: Some("Break".to_owned()),
    };
    let (after, _) = edited(&after, &unnamed).unwrap();
    assert_eq!(after["sections"][0]["name"], Value::Null);
    assert_eq!(after["sections"][0]["station_name"], "Break");
    let root = SectionEdit::Rename {
        station: StationId::Root,
        name: Some("Fuselage".to_owned()),
        station_name: None,
    };
    let (after, section) = edited(&before, &root).unwrap();
    assert_eq!(
        (section.as_str(), &after["root_name"]),
        ("root", &json!("Fuselage"))
    );
    assert_eq!(after["span"], before["span"]);
}

#[test]
fn sections_are_added_duplicated_moved_and_removed() {
    let before = wing(json!([
        {"id": "p1", "span": "400 mm", "sweep_angle": "3 deg", "chord": "260 mm"},
        {"id": "p4", "name": "Outer", "span": "Outer / 2", "dihedral_angle": "5 deg",
         "chord": "Outer / 3", "twist_angle": "-2 deg", "profile": naca("Thin / 2")}]));
    let sections = |edit: &SectionEdit| -> (Vec<Value>, String) {
        let (after, section) = edited(&before, edit).unwrap();
        (after["sections"].as_array().unwrap().clone(), section)
    };
    let given = before["sections"].as_array().unwrap();
    // The last one's span and angles; its chord and profile are followed.
    let (after, section) = sections(&SectionEdit::Add);
    assert_eq!(section, "p5");
    assert_eq!(after[..2], given[..]);
    assert_eq!(
        after[2],
        json!({"id": "p5", "span": "Outer / 2", "dihedral_angle": "5 deg",
               "twist_angle": "-2 deg"})
    );
    let (after, section) = sections(&SectionEdit::Duplicate { section: id(4) });
    assert_eq!(section, "p5");
    assert_eq!(after[..2], given[..]);
    let mut copy = given[1].clone();
    copy["id"] = json!("p5");
    copy.as_object_mut().unwrap().remove("name");
    assert_eq!(after[2], copy);
    let (after, section) = sections(&SectionEdit::Move {
        section: id(4),
        to: 0,
    });
    assert_eq!(section, "p4");
    let mut behind = given[0].clone();
    behind["profile"] = json!("root");
    assert_eq!(after, [given[1].clone(), behind]);
    let (after, section) = sections(&SectionEdit::Remove { section: id(1) });
    assert_eq!((after.as_slice(), section.as_str()), (&given[1..], "p4"));
    let (after, section) = sections(&SectionEdit::Remove { section: id(4) });
    assert_eq!((after.as_slice(), section.as_str()), (&given[..1], "p1"));
}

#[test]
fn a_profile_is_copied_from_a_station_or_follows_one() {
    let before = wing(json!([
        {"id": "p1", "span": "400 mm", "profile": naca("Thin / 2")},
        {"id": "p2", "span": "400 mm"},
        {"id": "p3", "span": "400 mm", "profile": "root"}]));
    let profile = |section: u32, from: StationId| {
        let edit = SectionEdit::CopyProfile {
            section: id(section),
            from,
        };
        edited(&before, &edit).unwrap().0["sections"][section as usize - 1]["profile"].clone()
    };
    // `p2` has the profile of `p1`, and so its formula.
    let copied = profile(3, StationId::Section(id(2)));
    assert_eq!(copied["thickness_ratio"], "Thin / 2");
    assert_eq!(copied["camber_ratio"], "2 %");
    let copied = profile(2, StationId::Section(id(3)));
    assert_eq!(copied["thickness_ratio"], "12 %");
    assert_eq!(profile(1, StationId::Root), copied);
    let reset = |root| {
        let edit = SectionEdit::ResetProfile {
            section: id(1),
            root,
        };
        edited(&before, &edit).unwrap().0["sections"][0]["profile"].clone()
    };
    assert_eq!(reset(true), "root");
    // The default is left out.
    assert_eq!(reset(false), Value::Null);
}

/// 300 to 180 mm over 800 mm: 270 mm at a quarter; -4 degrees of twist: -1
/// there.
#[test]
fn a_split_has_the_stations_values_and_keeps_formulas() {
    let mut parameters = Parameters::default();
    parameters
        .add(ParamSpec::model("HalfSpan", "1000 mm", Unit::MM), None)
        .unwrap();
    let split = |value: &Value| {
        let edit = SectionEdit::Split {
            section: id(1),
            at_ratio: 0.25,
        };
        let (after, section) = with(&parameters, None, value, &edit).unwrap();
        assert_eq!(section, "p2");
        after["sections"].clone()
    };
    assert_eq!(
        split(&single(
            json!({"span": "HalfSpan * 0.8", "sweep_angle": "HalfSpan / 100 m",
                             "twist_angle": "-4 deg", "incidence_angle": "1 deg"})
        )),
        json!([
            {"id": "p2", "span": "(HalfSpan * 0.8) * 0.25", "sweep_angle": "HalfSpan / 100 m",
             "chord": "270 mm", "twist_angle": "-1 deg"},
            {"id": "p1", "span": "(HalfSpan * 0.8) * 0.75", "sweep_angle": "HalfSpan / 100 m",
             "chord": "180 mm", "twist_angle": "-3 deg"}])
    );
    // A name stays with the outer part, a plain number is worked out.
    assert_eq!(
        split(&single(
            json!({"span": "Span = 800 mm", "twist_angle": "Wash = HalfSpan / 1 m"})
        )),
        json!([
            {"id": "p2", "span": "200 mm", "chord": "270 mm",
             "twist_angle": "(HalfSpan / 1 m) * 0.25"},
            {"id": "p1", "span": "Span = 600 mm", "chord": "180 mm",
             "twist_angle": "Wash = (HalfSpan / 1 m) * 0.75"}])
    );
    // The station's own incidence, 1 to -3 degrees: 0 at a quarter; the
    // twist axis from 25 to 45 %: 30 % there. A chord left out stays so.
    let mut own = wing(
        json!([{"id": "p1", "span": 800, "incidence_angle": "-3 deg",
                           "twist_axis_ratio": "45 %"}]),
    );
    own["incidence_angle"] = json!("1 deg");
    assert_eq!(
        split(&own),
        json!([
            {"id": "p2", "span": "200 mm", "incidence_angle": "0 deg", "twist_axis_ratio": "0.3"},
            {"id": "p1", "span": "600 mm", "incidence_angle": "-3 deg",
             "twist_axis_ratio": "45 %"}])
    );
}

/// 900 to 500 mm along an ellipse: `√(0.64 · 900² + 0.36 · 500²)` = 780 mm
/// at 60 % of the span. The two parts have their parts of the ellipse.
#[test]
fn a_split_divides_an_elliptical_chord() {
    let panel = |law: Value| {
        let mut wing = wing(json!([{"id": "p1", "span": "800 mm", "chord": "500 mm",
                                    "chord_distribution": law}]));
        wing["root_chord"] = json!("900 mm");
        wing
    };
    let laws = |sections: &Value| -> [Value; 2] {
        [0, 1].map(|i| sections[i]["chord_distribution"].clone())
    };
    let law = |start: &str, end: &str| json!({"type": "elliptical", "start_ratio": start, "end_ratio": end});
    let split = |value: &Value, at_ratio: f64| {
        let edit = SectionEdit::Split {
            section: id(1),
            at_ratio,
        };
        edited(value, &edit).unwrap().0["sections"].clone()
    };
    let whole = panel(json!({"type": "elliptical"}));
    let sections = split(&whole, 0.6);
    assert_eq!(sections[0]["chord"], "780 mm");
    assert_eq!(sections[1]["chord"], "500 mm");
    assert_eq!(laws(&sections), [law("0", "0.6"), law("0.6", "1")]);
    // One that widens is the same seen from its outer end.
    let mut wide = whole.clone();
    wide["root_chord"] = json!("500 mm");
    wide["sections"][0]["chord"] = json!("900 mm");
    let sections = split(&wide, 0.4);
    assert_eq!(sections[0]["chord"], "780 mm");
    assert_eq!(laws(&sections), [law("1", "0.6"), law("0.6", "0")]);
    // The numbers it has are divided, a name stays with the outer part.
    let sections = split(&panel(law("Start = 20 %", "100 %")), 0.25);
    assert_eq!(
        laws(&sections),
        [law("20 %", "0.4"), law("Start = 0.4", "100 %")]
    );
    // A linear one says nothing, and is not kept.
    let sections = split(&panel(json!({"type": "linear"})), 0.5);
    assert_eq!(laws(&sections), [Value::Null, Value::Null]);
}

/// A formula for a ratio gives one for the place of the split; what cannot
/// be followed is refused.
#[test]
fn a_split_keeps_formulas_of_the_ratios() {
    let mut parameters = Parameters::default();
    parameters
        .add(ParamSpec::model("Share", "0.8", Unit::NONE), None)
        .unwrap();
    let split = |start: &str, end: &str, tip: &str| {
        let mut wing = wing(json!([{"id": "p1", "span": "800 mm", "chord": "200 mm",
            "chord_distribution": {"type": "elliptical", "start_ratio": start,
                                   "end_ratio": end}}]));
        wing["wingtip"] = json!({"type": "raked", "chord_ratio": tip});
        let edit = SectionEdit::Split {
            section: id(1),
            at_ratio: 0.25,
        };
        with(&parameters, None, &wing, &edit).map(|(after, _)| {
            let [inner, outer] = [0, 1].map(|i| &after["sections"][i]["chord_distribution"]);
            assert_eq!(outer["end_ratio"], end);
            [
                &inner["start_ratio"],
                &inner["end_ratio"],
                &outer["start_ratio"],
                &after["wingtip"]["chord_ratio"],
            ]
            .map(|value| value.as_str().unwrap().to_owned())
        })
    };
    assert_eq!(
        split("0 %", "Share", "50 %").unwrap(),
        ["0 %", "Share * 0.25", "Share * 0.25", "50 %"]
    );
    assert_eq!(
        split("10 %", "Share", "50 %").unwrap(),
        [
            "10 %",
            "0.075 + Share * 0.25",
            "0.075 + Share * 0.25",
            "50 %"
        ]
    );
    // What uses the start by its name keeps its value: 0.2 before, the
    // start 0.4 after.
    assert_eq!(
        split("From = Share / 4", "100 %", "From + 0.3").unwrap(),
        [
            "Share / 4",
            "(Share / 4) * 0.75 + 0.25",
            "From = (Share / 4) * 0.75 + 0.25",
            "((From - 0.25) / 0.75) + 0.3"
        ]
    );
    // The end of the ellipse's part uses its start, which moves.
    let said = split("From = 0.1", "From + 0.5", "50 %").unwrap_err();
    assert!(said.contains("chord distribution"), "{said}");
}

/// A copy has the distribution, a section added is linear, and the others
/// keep their own.
#[test]
fn the_other_edits_keep_each_sections_distribution() {
    let law = json!({"type": "elliptical", "start_ratio": "20 %", "end_ratio": "90 %"});
    let before = wing(json!([
        {"id": "p1", "span": "400 mm", "chord": "260 mm"},
        {"id": "p2", "span": "300 mm", "chord": "200 mm", "chord_distribution": law},
        {"id": "p3", "span": "300 mm", "chord": "100 mm"}]));
    let laws = |edit: &SectionEdit| -> Vec<(String, bool)> {
        let (after, _) = edited(&before, edit).unwrap();
        after["sections"]
            .as_array()
            .unwrap()
            .iter()
            .map(|section| {
                let own = section.get("chord_distribution");
                assert!(own.is_none_or(|own| *own == law), "{section}");
                (section["id"].as_str().unwrap().to_owned(), own.is_some())
            })
            .collect()
    };
    let known = |list: &[(&str, bool)]| -> Vec<(String, bool)> {
        list.iter()
            .map(|(id, bent)| ((*id).to_owned(), *bent))
            .collect()
    };
    assert_eq!(
        laws(&SectionEdit::Duplicate { section: id(2) }),
        known(&[("p1", false), ("p2", true), ("p4", true), ("p3", false)])
    );
    assert_eq!(
        laws(&SectionEdit::Remove { section: id(1) }),
        known(&[("p2", true), ("p3", false)])
    );
    let to = |section: u32, to: usize| SectionEdit::Move {
        section: id(section),
        to,
    };
    assert_eq!(
        laws(&to(2, 0)),
        known(&[("p2", true), ("p1", false), ("p3", false)])
    );
    // After one with a distribution comes one without.
    let last = to(2, 2);
    let (moved, _) = edited(&before, &last).unwrap();
    let (added, _) = edited(&moved, &SectionEdit::Add).unwrap();
    assert_eq!(added["sections"][2]["chord_distribution"], law);
    assert!(added["sections"][3].get("chord_distribution").is_none());
}

/// A parameter of the wing's own is copied as what it says; another one is
/// used by its name.
#[test]
fn a_copy_takes_the_formula_of_the_wings_own_parameter() {
    let mut parameters = Parameters::default();
    let wing_uid = FeatureUid(1);
    parameters
        .add(ParamSpec::model("HalfSpan", "1000 mm", Unit::MM), None)
        .unwrap();
    parameters
        .add_dimension("HalfSpan * 0.6", Unit::MM, "", Some(wing_uid))
        .unwrap();
    let own = parameters.name(parameters.owned_by(wing_uid)[0]);
    let before = wing(json!([{"id": "p1", "span": own, "chord": "HalfSpan"}]));
    let edit = SectionEdit::Duplicate { section: id(1) };
    let (after, _) = with(&parameters, Some(wing_uid), &before, &edit).unwrap();
    assert_eq!(after["sections"][0]["span"], own);
    assert_eq!(after["sections"][1]["span"], "HalfSpan * 0.6");
    assert_eq!(after["sections"][1]["chord"], "HalfSpan");
    // Of another feature it is a name like any other.
    let (after, _) = with(&parameters, None, &before, &edit).unwrap();
    assert_eq!(after["sections"][1]["span"], own);
}

#[test]
fn a_blend_of_two_profiles_is_a_section_of_its_own() {
    // Two profiles: the station between them is a stored section.
    let before = single(json!({"tip_profile": naca("8 %"), "trailing_edge": {"type": "sharp"}}));
    let insert = SectionEdit::Insert { section: id(1) };
    let (after, _) = edited(&before, &insert).unwrap();
    let [inner, outer] = [0, 1].map(|i| after["sections"][i].clone());
    assert_eq!(inner["profile"]["type"], "file");
    assert_eq!(inner["trailing_edge"]["type"], "standard");
    assert_eq!(outer["profile"], naca("8 %"));
    assert_eq!(outer["trailing_edge"], Value::Null);
    assert_eq!(inner["span"], "400 mm");
    assert_eq!(inner["chord"], "240 mm");
}

/// The surfaces are where they were, within the tolerance of a section's
/// curves on the longest chord.
#[test]
fn a_split_leaves_the_wing_where_it_was() {
    let before = wing(json!([
        {"id": "p1", "span": "400 mm", "sweep_angle": "4 deg", "chord": "260 mm"},
        {"id": "p2", "span": "500 mm", "sweep_angle": "20 deg", "sweep_reference_ratio": "0 %",
         "dihedral_angle": "6 deg", "chord": "140 mm", "twist_angle": "-4 deg",
         "twist_axis_ratio": "40 %", "profile": naca("9 %")}]));
    let edit = SectionEdit::Split {
        section: id(2),
        at_ratio: 0.3,
    };
    let (after, _) = edited(&before, &edit).unwrap();
    let evaluated = |value: &Value| {
        let parameters = Parameters::default();
        let inputs = Inputs {
            parameters: &parameters,
            owner: None,
            stored: None,
        };
        let values = inputs.values(&def(value.clone())).unwrap();
        Wing::new(&values.spec().unwrap()).unwrap()
    };
    let same = |before: &Value, after: &Value| {
        let (before, after) = (evaluated(before), evaluated(after));
        assert_eq!(after.panels().len(), 3);
        for z in [100.0, 400.0, 480.0, 550.0, 700.0, 900.0] {
            for ratio in [0.02, 0.3, 0.9] {
                let (a, b) = (before.at(z, ratio), after.at(z, ratio));
                for (p, q) in [(a.upper, b.upper), (a.lower, b.lower)] {
                    let off = mitcad_vec3::distance(p, q);
                    assert!(off < 300.0 * 4e-6, "{off} at {z}, {ratio}");
                }
            }
        }
    };
    same(&before, &after);
    // Along an ellipse too.
    let mut bent = before.clone();
    bent["sections"][1]["chord_distribution"] = json!({"type": "elliptical"});
    let (after, _) = edited(&bent, &edit).unwrap();
    same(&bent, &after);
}

#[test]
fn what_makes_no_wing_is_refused_in_words() {
    let one = single(json!({}));
    let refused = |value: &Value, edit: SectionEdit| edited(value, &edit).unwrap_err();
    let said = refused(&one, SectionEdit::Remove { section: id(1) });
    assert!(said.contains("one panel or more"), "{said}");
    let said = refused(&one, SectionEdit::Remove { section: id(7) });
    assert_eq!(said, "the wing has no section p7");
    for at_ratio in [0.0, 1.0, -0.2, f64::NAN] {
        let edit = SectionEdit::Split {
            section: id(1),
            at_ratio,
        };
        assert!(refused(&one, edit).contains("between its ends"));
    }
    let said = refused(
        &one,
        SectionEdit::Move {
            section: id(1),
            to: 1,
        },
    );
    assert!(said.contains("no such place"), "{said}");
    let unnamed = SectionEdit::Rename {
        station: StationId::Root,
        name: None,
        station_name: None,
    };
    assert!(refused(&one, unnamed).contains("give the panel's name"));
    let lost = single(json!({"span": "Nowhere * 2"}));
    let said = refused(&lost, SectionEdit::Insert { section: id(1) });
    assert!(said.starts_with("span: "), "{said}");
    // Nothing is left to take after the last number; a free one is.
    let full = wing(json!([{"id": "p499", "span": 100}]));
    let (after, section) = edited(&full, &SectionEdit::Add).unwrap();
    assert_eq!(
        (section.as_str(), &after["sections"][1]["id"]),
        ("p1", &json!("p1"))
    );
}

/// A value that names its parameter can be used by the other fields before
/// the wing exists.
#[test]
fn a_definitions_own_names_are_known() {
    let value = def(single(json!({"root_chord": "RootChord = 300 mm",
        "tip_chord": "RootChord * 0.6", "root_profile": naca("Thick = 12 %"),
        "tip_profile": naca("Thick / 2")})));
    let mut parameters = Parameters::default();
    give_names(&mut parameters, &value);
    let inputs = Inputs {
        parameters: &parameters,
        owner: None,
        stored: None,
    };
    let values = inputs.values(&value).unwrap();
    assert!((values.tip_chord.unwrap() - 180.0).abs() < 1e-9);
    let tip = serde_json::to_value(values.tip_profile.unwrap()).unwrap();
    assert!((tip["thickness_ratio"].as_f64().unwrap() - 0.06).abs() < 1e-12);
}

/// What uses the span or the twist by its name goes on having its value.
#[test]
fn a_split_keeps_what_uses_the_divided_values() {
    let before = |extra: Value| {
        let mut wing = single(json!({"span": "Span = 800 mm", "tip_chord": "Span / 4"}));
        for (key, item) in extra.as_object().unwrap() {
            wing[key] = item.clone();
        }
        wing
    };
    let split = |value: &Value, at_ratio: f64| {
        let edit = SectionEdit::Split {
            section: id(1),
            at_ratio,
        };
        edited(value, &edit).map(|(after, _)| after)
    };
    let after = split(&before(json!({})), 0.25).unwrap();
    let [inner, outer] = [0, 1].map(|i| after["sections"][i].clone());
    assert_eq!(outer["span"], "Span = 600 mm");
    assert_eq!(outer["chord"], "(Span / 0.75) / 4");
    // 300 to 200 mm.
    assert_eq!(inner["chord"], "275 mm");
    // The twist, a value that is only the name, and one outside the sections.
    let value = before(json!({"twist_angle": "Wash = -4 deg",
        "wingtip": {"type": "raked", "extension": "Span / 40", "rotation_angle": "Wash"}}));
    let after = split(&value, 0.3).unwrap();
    let outer = &after["sections"][1];
    assert_eq!(outer["twist_angle"], "Wash = -2.8 deg");
    assert_eq!(after["wingtip"]["extension"], "(Span / 0.7) / 40");
    assert_eq!(after["wingtip"]["rotation_angle"], "Wash / 0.7");
    // A chain: what uses the chord needs no change, its value stays.
    let value = before(json!({"tip_chord": "Tip = Span / 4",
                              "wingtip": {"type": "rounded", "extension": "Tip / 20"}}));
    let after = split(&value, 0.25).unwrap();
    assert_eq!(after["sections"][1]["chord"], "Tip = (Span / 0.75) / 4");
    assert_eq!(after["wingtip"]["extension"], "Tip / 20");
    // A copy in the new section comes before the name: the value itself.
    let value = before(json!({"sweep_angle": "Span / 8 m"}));
    let after = split(&value, 0.25).unwrap();
    let [inner, outer] = [0, 1].map(|i| after["sections"][i].clone());
    assert_eq!(inner["sweep_angle"], "((600 mm) / 0.75) / 8 m");
    assert_eq!(outer["sweep_angle"], "(Span / 0.75) / 8 m");
}

/// The values of a stored wing are the names of its parameters: the
/// formulas are in those.
#[test]
fn a_split_of_a_stored_wing_rewrites_its_parameters_formulas() {
    let mut parameters = Parameters::default();
    let wing_uid = FeatureUid(1);
    let owner = Some(wing_uid);
    let mut stored = Stored::default();
    for (slot, name, expression) in [
        ("span", "Span", "800 mm"),
        ("tip_chord", "Tip", "Span / 4"),
        ("wingtip.extension", "Out", "Tip / 20"),
    ] {
        let spec = ParamSpec::model(name, expression, Unit::MM);
        let id = parameters.add(spec, owner).unwrap();
        stored.slots.insert(slot.to_owned(), id);
    }
    let value = single(json!({"span": "Span", "tip_chord": "Tip",
                              "wingtip": {"type": "rounded", "extension": "Out"}}));
    let split = |stored: &Stored| {
        let edit = SectionEdit::Split {
            section: id(1),
            at_ratio: 0.25,
        };
        let inputs = Inputs {
            parameters: &parameters,
            owner,
            stored: Some(stored),
        };
        let done = apply(&def(value.clone()), &edit, &inputs)?;
        Ok::<_, String>(serde_json::to_value(&done.def).unwrap())
    };
    let after = split(&stored).unwrap();
    assert_eq!(after["sections"][0]["span"], "200 mm");
    assert_eq!(after["sections"][1]["span"], "600 mm");
    assert_eq!(after["sections"][1]["chord"], "(Span / 0.75) / 4");
    assert_eq!(after["wingtip"]["extension"], "Out");
    // Something else has the span too: it would get another value.
    stored.used_outside.insert(stored.slots["span"]);
    let said = split(&stored).unwrap_err();
    assert!(
        said.contains("“Span”") && said.contains("user parameter"),
        "{said}"
    );
    // The tip's chord keeps its value whoever uses it.
    stored.used_outside = BTreeSet::from([stored.slots["tip_chord"]]);
    split(&stored).unwrap();
}

/// A name outlives the section that gave it.
#[test]
fn a_name_of_a_removed_section_moves_to_its_first_user() {
    let remove = |sections: Value| {
        let (after, _) = edited(&wing(sections), &SectionEdit::Remove { section: id(1) }).unwrap();
        after["sections"].clone()
    };
    let first = json!({"id": "p1", "span": "400 mm", "chord": "C1 = 240 mm"});
    // The only user has a formula: the value goes into it.
    let second = json!({"id": "p2", "span": "400 mm", "chord": "C1 * 0.8"});
    let after = remove(json!([first, second]));
    assert_eq!(after[0]["chord"], "(240 mm) * 0.8");
    // One that is only the name gives it now, for the ones after it.
    let second = json!({"id": "p2", "span": "400 mm", "chord": "C1"});
    let third = json!({"id": "p3", "span": "400 mm", "chord": "C1 * 0.5"});
    let after = remove(json!([first, second, third]));
    assert_eq!(after[0]["chord"], "C1 = 240 mm");
    assert_eq!(after[1]["chord"], "C1 * 0.5");
    // So does the next section when it followed the chord.
    let second = json!({"id": "p2", "span": "400 mm"});
    let after = remove(json!([first, second, third]));
    assert_eq!(after[0]["chord"], "C1 = 240 mm");
    assert_eq!(after[1]["chord"], "C1 * 0.5");
    // A chain, and a percentage in a formula.
    let sections = json!([
        {"id": "p1", "span": "Long = 400 mm", "chord": "C1 = Long * 0.6",
         "profile": naca("Thick = 9 %")},
        {"id": "p2", "span": "400 mm", "chord": "C1 / 2", "profile": naca("Thick / 2")}]);
    let after = remove(sections);
    assert_eq!(after[0]["chord"], "((400 mm) * 0.6) / 2");
    assert_eq!(after[0]["profile"]["thickness_ratio"], "0.09 / 2");
}

/// A move can put a use before its name.
#[test]
fn a_name_is_given_before_it_is_used_after_a_move() {
    let move_first = |chord: &str| {
        let sections = json!([
            {"id": "p1", "span": "400 mm", "chord": "C1 = 240 mm"},
            {"id": "p2", "span": "400 mm", "chord": chord}]);
        let edit = SectionEdit::Move {
            section: id(2),
            to: 0,
        };
        let (after, _) = edited(&wing(sections), &edit).unwrap();
        [0, 1].map(|i| after["sections"][i]["chord"].clone())
    };
    assert_eq!(move_first("C1 * 0.8"), ["(240 mm) * 0.8", "C1 = 240 mm"]);
    assert_eq!(move_first("C1"), ["C1 = 240 mm", "C1"]);
}

/// The section after a removed one has what it followed as its own, and so
/// have those that follow another station after a move.
#[test]
fn sections_that_stay_keep_their_shape_and_size() {
    let before = wing(json!([
        {"id": "p1", "span": "400 mm", "chord": "260 mm"},
        {"id": "p2", "span": "300 mm", "chord": "200 mm", "profile": naca("Thin = 10 %")},
        {"id": "p3", "span": "200 mm"},
        {"id": "p4", "span": "100 mm", "profile": "root"}]));
    let after = |edit: &SectionEdit| edited(&before, edit).unwrap().0;
    let removed = after(&SectionEdit::Remove { section: id(2) });
    let third = &removed["sections"][1];
    assert_eq!(third["chord"], "200 mm");
    assert_eq!(third["profile"], naca("Thin = 10 %"));
    // To the root: `p3` followed it and stands after `p1` now.
    let moved = after(&SectionEdit::Move {
        section: id(2),
        to: 0,
    });
    let [second, first, third, last] = [0, 1, 2, 3].map(|i| &moved["sections"][i]);
    assert_eq!((&second["id"], &first["id"]), (&json!("p2"), &json!("p1")));
    assert_eq!(second, &before["sections"][1]);
    assert_eq!(first["profile"], "root");
    assert_eq!(third["chord"], "200 mm");
    assert_eq!(third["profile"], naca("10 %"));
    // It follows `p3`, as before.
    assert_eq!(last, &before["sections"][3]);
    // Every station's own chord and airfoil, before and after.
    let shapes = |value: &Value| {
        let mut parameters = Parameters::default();
        let value = def(value.clone());
        give_names(&mut parameters, &value);
        let inputs = Inputs {
            parameters: &parameters,
            owner: None,
            stored: None,
        };
        let spec = inputs.values(&value).unwrap().spec().unwrap();
        spec.panels
            .into_iter()
            .map(|panel| (panel.number, panel.outer))
            .map(|(number, outer)| (number, (outer.chord, outer.profile, outer.trailing_edge)))
            .collect::<BTreeMap<_, _>>()
    };
    let all = shapes(&before);
    for number in 1..=4 {
        let mut left = all.clone();
        left.remove(&number);
        let removed = after(&SectionEdit::Remove {
            section: id(number),
        });
        assert_eq!(shapes(&removed), left, "without {number}");
        for to in 0..4 {
            let moved = after(&SectionEdit::Move {
                section: id(number),
                to,
            });
            assert_eq!(shapes(&moved), all, "{number} to {to}");
        }
    }
}
