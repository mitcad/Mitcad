// SPDX-License-Identifier: MIT
//! The setup sheet in the program's units, with the part and the design's
//! version (mitcad#7224): the drilled plate's sheet in millimetres and in
//! inches as stored files (`setup_sheet_7224/`), every length and feed of
//! an inch sheet, a job of both units, a lathe; the parts by the design's
//! properties: its own, a body's, a linked design's, several components, a
//! nest's sheet, a configuration's number, none, another material than the
//! part's; the version on every page.

use super::*;

/// The region of a sketch's first rectangle.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn html(doc: &Document<MockKernel>, asked: Value) -> String {
    let mut ask = asked;
    ask["query"] = json!("cam_setup_sheet");
    query(doc, ask)["html"].as_str().unwrap().to_owned()
}

/// A page's text: a line for each heading, paragraph and table row, the
/// cells of a row apart by `|`, a tool picture's lettering before its
/// caption; the program's code and the times, which are not what these
/// tests are about, as words.
fn text(html: &str, code: Option<&str>) -> String {
    let body = &html[html.find("<body>").unwrap()..html.find("</body>").unwrap()];
    let mut out = String::new();
    let mut rest = body;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let end = start + rest[start..].find('>').unwrap();
        let tag = &rest[start + 1..end];
        out.push_str(match tag {
            "/td" | "/th" | "/text" => " | ",
            "br" => " / ",
            _ => "",
        });
        rest = &rest[end + 1..];
    }
    let time = |cell: &str| {
        cell.contains(':')
            && cell
                .split(':')
                .all(|p| p.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut lines = Vec::new();
    for line in out.lines().filter(|l| !l.trim().is_empty()) {
        let mut cells: Vec<&str> = line.split('|').map(str::trim).collect();
        if cells.len() > 1 && cells.last() == Some(&"") {
            cells.pop();
        }
        let cells: Vec<&str> = cells
            .into_iter()
            .map(|c| if time(c) { "TIME" } else { c })
            .collect();
        let line = cells.join(" | ");
        let line = match code {
            Some(code) => line.replace(code, "CODE"),
            None => line,
        };
        lines.push(line.trim_end().to_owned());
    }
    lines.join("\n") + "\n"
}

/// Whether a page's text has a length or a feed in millimetres.
fn has_millimetres(text: &str) -> bool {
    text.split(|c: char| !c.is_alphabetic()).any(|w| w == "mm")
}

/// The rows of the page's parts, the headings first; none without them.
fn parts(html: &str) -> Vec<Vec<String>> {
    let Some(start) = html.find("<table class=\"parts\">") else {
        return Vec::new();
    };
    let table = &html[start..start + html[start..].find("</table>").unwrap()];
    table
        .split("<tr>")
        .skip(1)
        .map(|row| {
            row.replace("<td class=\"text\">", "<th>")
                .replace("</td>", "</th>")
                .split("<th>")
                .skip(1)
                .map(|cell| cell[..cell.find("</th>").unwrap()].to_owned())
                .collect()
        })
        .collect()
}

fn set(doc: &mut Document<MockKernel>, owner: &str, key: &str, value: &str) {
    command(
        doc,
        json!({"cmd": "set_property", "owner": owner, "set": "Identity",
               "key": key, "value": value}),
    );
}

/// Drills a hole at a point of the design in setup 1.
fn drill_at(doc: &mut Document<MockKernel>, at: [f64; 3]) {
    command(
        doc,
        json!([
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Hole", "kind": {"type": "drill"}, "tool": 2,
                "inputs": [{"kind": "point", "at": {"point": at}}],
                "depths": {"bottom": -5}}},
        ]),
    );
}

/// The plate with its two Ø5 holes drilled by a tool that is named in both
/// units.
fn drilled() -> Document<MockKernel> {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    let mut machine = router();
    machine["tools"]["tools"][1]["name"] = json!("3/16 in drill, 5 mm shank");
    machine["tools"]["tools"][1]["flutes"] = json!(2);
    command(
        &mut doc,
        json!([
            {"cmd": "cam_machine_put", "machine": machine},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "name": "Holes", "kind": {"type": "drill"}, "tool": 2, "coolant": "flood",
                "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}},
                           {"kind": "point", "at": {"body": "F1.b0", "face": "F3:side0"}}],
                "depths": {"bottom": -11}}},
        ]),
    );
    doc
}

/// The box `length` x 30 x 10 with its corner at `x`; its body.
fn block(doc: &mut Document<MockKernel>, x: f64, length: f64) -> String {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"},
            "corner": [x, 0], "length": length, "width": 30, "height": 10,
            "operation": "new_body"
        }}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned()
        + ".b0"
}

fn blank() -> Document<MockKernel> {
    let doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().copies_by_bounds.set(true);
    doc
}

/// A component `name` of the root with a block at `x`, the root active
/// again: the component, its occurrence and its body.
fn component(doc: &mut Document<MockKernel>, name: &str, x: f64) -> (String, String, String) {
    let made = command(doc, json!({"cmd": "create_component", "name": name}));
    let body = block(doc, x, 40.0);
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    let id = |key: &str| made[key].as_str().unwrap().to_owned();
    (id("component"), id("occurrence"), body)
}

/// The whole page of one setup in either unit, as the files have it: a
/// design without properties has no block of parts, and all the lengths
/// and feeds follow the setup's Program Units, a tool's name as written.
#[test]
fn the_sheet_is_in_the_setups_program_units() {
    let mut doc = drilled();
    let version = json!({"number": 4, "date": "2026-12-20"});
    for (units, expected) in [
        ("millimetres", include_str!("setup_sheet_7224/plate-mm.txt")),
        ("inches", include_str!("setup_sheet_7224/plate-in.txt")),
    ] {
        command(
            &mut doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
                "stock_material": "aluminium_6061", "post": {"units": units}}}),
        );
        let sheet = query(
            &doc,
            json!({"query": "cam_setup_sheet", "setup": 1, "design": "Plate", "version": version}),
        );
        let shown = text(sheet["html"].as_str().unwrap(), sheet["code"].as_str());
        assert_eq!(shown, expected, "{units}:\n{shown}");
        assert_eq!(parts(sheet["html"].as_str().unwrap()).len(), 0, "{units}");
        let without_name = shown.replace("5 mm shank", "");
        assert_eq!(has_millimetres(&without_name), units != "inches", "{shown}");
    }
}

/// What the plate's sheet does not have: a bull nose, a contour's feeds,
/// its stock to leave and step down, the Clamp Height, the copies' shifts
/// and the dimension in the tool's picture.
#[test]
fn an_inch_sheet_has_every_length_and_feed_in_inches() {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    let mut machine = router();
    machine["tools"]["tools"][0] = json!(
        {"number": 1, "name": "Bull nose", "shape": {"kind": "bull", "corner_radius": 1.27},
         "diameter": 6.35, "flute_length": 19.05, "length": 25.4,
         "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}});
    command(
        &mut doc,
        json!({"cmd": "cam_machine_put", "machine": machine}),
    );
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": 60, "height": 40}),
    );
    let contour = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Outside", "kind": {"type": "contour", "side": "outside"}, "tool": 1,
            "inputs": [{"kind": "region", "sketch": sketch, "region": R}],
            "stock_to_leave": 0.508, "depths": {"bottom": -5.08, "step_down": 2.54}}}),
    )["operation"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "post": {"units": "inches"}, "safe_height": 50.8, "clamp_height": 25.4,
            "patterns": [{"name": "Row", "operations": [contour],
                          "kind": {"type": "linear", "count": 2, "direction": [1, 0],
                                   "spacing": 127}}]}}),
    );
    let html = html(&doc, json!({"setup": 1}));
    for words in [
        "<p class=\"unit\">All lengths in inches, feeds in in/min</p>",
        "<th>Safe Height</th><td>Z 2 in</td>",
        "<th>Clamp Height</th><td>Z 1 in</td>",
        "<th>Lowest point</th><td>Z -0.2 in</td>",
        "<td>0.25 in, R0.05</td>",
        "<td>1 in</td><td>0.75 in</td><td>Z -0.2 in</td>",
        // The dimension in the picture, and its caption.
        ">1</text>",
        "Tool stick-out 1 in",
        "<td>47.2441 in/min</td><td>11.811 in/min</td>",
        "<td>On walls 0.02 in</td><td>0.1 in</td>",
        "<td>Row</td><td>2</td><td>G54</td><td>5 in</td><td>0 in</td>",
    ] {
        assert!(html.contains(words), "{words}: {html}");
    }
    assert!(!has_millimetres(&text(&html, None)), "{html}");
}

/// A job of two setups in different units: each page in its own, named in
/// the summary; the program just posted in the units it was posted in.
#[test]
fn a_job_of_both_units_names_each_setups_unit() {
    let mut doc = drilled();
    // Setups and operations share their ids: Op 2 has the one it is given.
    let second = command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"name": "Op 2", "post": {"units": "inches"}}}),
    )["setup"]
        .clone();
    command(
        &mut doc,
        json!([
            {"cmd": "cam_operation_add", "setup": second, "operation": {
                "name": "Holes", "kind": {"type": "drill"}, "tool": 2,
                "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
                "depths": {"bottom": -11}}},
            {"cmd": "cam_setup_add", "setup": {"name": "Op 3", "post": {"units": "inches"}}},
        ]),
    );
    let page = html(
        &doc,
        json!({"all": true, "design": "Plate", "version": {"number": 7, "date": "2026-12-20"}}),
    );
    for words in [
        "<th>Machine name</th><th>Program units</th><th>Work offset</th>",
        "<td class=\"text\">Setup 1</td><td class=\"text\">Bench router</td><td>mm</td>",
        "<td class=\"text\">Op 2</td><td class=\"text\">Bench router</td><td>in</td>",
        "<td class=\"text\">Op 3</td><td class=\"text\">Bench router</td><td>in</td>",
    ] {
        assert!(page.contains(words), "{words}: {page}");
    }
    let sections: Vec<&str> = page.split("<section ").collect();
    assert_eq!(sections.len(), 4, "{page}");
    assert!(sections[1].contains("All lengths in millimeters"), "{page}");
    assert!(sections[1].contains("Z -11 mm"), "{page}");
    assert!(sections[2].contains("All lengths in inches"), "{page}");
    assert!(sections[2].contains("Z -0.4331 in"), "{page}");
    assert!(
        sections[0].contains("<p class=\"version\">Design version 7, 2026-12-20</p>"),
        "{page}"
    );
    // The version on every page, the refused one's and the summary's too,
    // and at the foot of every sheet of paper.
    for section in &sections[1..] {
        assert!(section.contains("Design version 7, 2026-12-20"), "{page}");
    }
    let style = &page[..page.find("</style>").unwrap()];
    assert!(
        style.contains("@bottom-right{content:\"Plate \u{b7} Design version 7, 2026-12-20\""),
        "{style}"
    );

    // Setup 1 posted in inches, though its Program Units are millimetres.
    let post = query(
        &doc,
        json!({"query": "cam_post", "setup": 1, "units": "inches"}),
    );
    let mut record = post["record"].clone();
    record["text"] = post["text"].clone();
    record["date"] = json!("2026-12-26");
    command(
        &mut doc,
        json!({"cmd": "cam_post_record", "setup": 1, "record": record}),
    );
    let posted = html(&doc, json!({"setup": 1, "current": 1}));
    assert!(posted.contains("All lengths in inches"), "{posted}");
    assert!(
        posted.contains("<th>Post status</th><td>Up to date</td>"),
        "{posted}"
    );
    let later = html(&doc, json!({"setup": 1}));
    assert!(later.contains("All lengths in millimeters"), "{later}");
}

/// A lathe's sheet says its unit, its part and the version as a mill's.
#[test]
fn a_lathes_sheet_has_its_unit_its_part_and_the_version() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {
                "id": "lathe",
                "machine": {
                    "name": "Lathe",
                    "controller": "fanuc_turning",
                    "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
                    "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
                    "max_feed": 5000,
                    "rapid_feed": 20000,
                    "lathe": {"turret_stations": 8, "chuck_diameter": 160, "chuck_length": 50}
                },
                "tools": {"tools": [
                    {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
                     "diameter": 20, "flute_length": 3, "length": 30}
                ]}
            }},
            {"cmd": "cam_setup_add", "setup": {
                "stock": {"kind": "around_bodies", "side": 2, "top": 1, "bottom": 5},
                "post": {"canned_cycles": true, "units": "inches"},
                "lathe": {"program_number": 2001}
            }},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {"kind": {"type": "turn_face"}, "tool": 1}},
        ]),
    );
    set(&mut doc, "C0", "Part number", "SH-20");
    let html = html(
        &doc,
        json!({"setup": 1, "design": "Shaft", "version": {"date": "2026-12-20"}}),
    );
    assert!(
        html.contains(
            "<h1>Shaft - Setup 1 <span class=\"version\">Design saved on 2026-12-20</span></h1>\n\
             <p class=\"unit\">All lengths in inches, feeds in in/min</p>"
        ),
        "{html}"
    );
    assert_eq!(
        parts(&html),
        [["Part name", "Part number"], ["Shaft", "SH-20"]],
        "{html}"
    );
    assert!(!has_millimetres(&text(&html, None)), "{html}");
}

/// The design's own properties, as text and not HTML, the empty ones left
/// out; then a body's own number before the design's.
#[test]
fn the_design_s_properties_head_the_sheet() {
    let mut doc = drilled();
    set(&mut doc, "C0", "Part number", "PL-<1>");
    set(&mut doc, "C0", "Revision", "C");
    set(&mut doc, "C0", "Description", "Base \"A\" & plate");
    set(&mut doc, "C0", "Project", "Jig 7");
    let page = html(&doc, json!({"setup": 1, "design": "Plate"}));
    assert_eq!(
        parts(&page),
        [
            [
                "Part name",
                "Part number",
                "Part revision",
                "Part description",
                "Project name"
            ],
            [
                "Plate",
                "PL-&lt;1&gt;",
                "C",
                "Base &quot;A&quot; &amp; plate",
                "Jig 7"
            ]
        ],
        "{page}"
    );
    // The summary's Author and a typed Quantity, as a title block has them.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Summary",
               "key": "Author", "value": "Workshop"}),
    );
    set(&mut doc, "C0", "Quantity", "12");
    let page = html(&doc, json!({"setup": 1, "design": "Plate"}));
    let rows = parts(&page);
    assert_eq!(
        rows[0][4..],
        ["Part quantity", "Project name", "Part author"],
        "{page}"
    );
    assert_eq!(rows[1][4..], ["12", "Jig 7", "Workshop"], "{page}");

    let name = doc.body_name("F1.b0".parse().unwrap());
    set(&mut doc, "F1.b0", "Part number", "B-7");
    let rows = parts(&html(&doc, json!({"setup": 1, "design": "Plate"})));
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows[1][..2], [name, "B-7".to_owned()], "{rows:?}");
    // The words are the application's to translate.
    let page = html(
        &doc,
        json!({"setup": 1, "labels": {"Part number": "Teilenummer",
               "Design not saved": "Nicht gespeichert"}}),
    );
    assert!(page.contains("<th>Teilenummer</th>"), "{page}");
    assert!(
        page.contains("<span class=\"version\">Nicht gespeichert</span>"),
        "{page}"
    );
}

/// A number that names the size's parameter is the configuration's.
#[test]
fn the_sheet_has_the_configuration_s_number() {
    let mut doc = drilled();
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "Width", "expression": "300 mm"},
            {"cmd": "set_configurations", "configurations": {
                "options": ["Width"],
                "rows": [{"name": "Small", "values": {"Width": "300 mm"}},
                         {"name": "Large", "values": {"Width": "900 mm"}}]}},
        ]),
    );
    set(&mut doc, "C0", "Part number", "PL {param:Width}");
    for (row, number) in [("Large", "PL 900 mm"), ("Small", "PL 300 mm")] {
        command(&mut doc, json!({"cmd": "apply_configuration", "name": row}));
        let rows = parts(&html(&doc, json!({"setup": 1, "design": "Plate"})));
        assert_eq!(rows[1], ["Plate", number], "{row}: {rows:?}");
    }
}

/// A setup of one linked component has the number its own design gives it,
/// not the assembly's.
#[test]
fn a_linked_component_has_its_own_design_s_number() {
    let dir = mitcad_model::testing::unique_temp_dir("7224-setup-sheet");
    let mut part = blank();
    block(&mut part, 0.0, 40.0);
    set(&mut part, "C0", "Part number", "BR-100");
    set(&mut part, "C0", "Revision", "B");
    std::fs::write(dir.join("bracket.mitcad"), part.to_json()).unwrap();
    let mut doc = blank();
    command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "bracket.mitcad", "base": dir.to_string_lossy(),
               "name": "Bracket", "link": true}),
    );
    set(&mut doc, "C0", "Part number", "AS-1");
    set(&mut doc, "C0", "Project", "Jig 7");
    drill_at(&mut doc, [20.0, 15.0, 10.0]);
    let page = html(&doc, json!({"setup": 1, "design": "Assembly"}));
    assert_eq!(
        parts(&page),
        [
            [
                "Part name",
                "Part number",
                "Part revision",
                "Part quantity",
                "Project name"
            ],
            ["Bracket", "BR-100", "B", "1", "Jig 7"]
        ],
        "{page}"
    );
    mitcad_model::testing::temp::remove_temp(&dir);
}

/// One component without values of its own goes by the design's; several
/// are listed each with how many the setup has, the design's values in a
/// row of their own when a part has none.
#[test]
fn several_components_are_listed_with_how_many_of_each() {
    let mut doc = blank();
    let (arm, occurrence, _) = component(&mut doc, "Arm", 0.0);
    set(&mut doc, "C0", "Part number", "AS-1");
    drill_at(&mut doc, [20.0, 15.0, 10.0]);
    let sheet = |doc: &Document<MockKernel>| {
        let page = html(doc, json!({"setup": 1, "design": "Assembly"}));
        parts(&page)
    };
    assert_eq!(
        sheet(&doc),
        [
            ["Part name", "Part number", "Part quantity"],
            ["Arm", "AS-1", "1"]
        ]
    );
    // Its own number, and placed twice.
    set(&mut doc, &arm, "Part number", "A-1");
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": occurrence}),
    );
    assert_eq!(
        sheet(&doc),
        [
            [
                "Part name",
                "Part number",
                "Part quantity",
                "Count in the setup"
            ],
            ["Arm", "A-1", "2", "2"]
        ]
    );
    let (foot, ..) = component(&mut doc, "Foot", 100.0);
    let mut rows = sheet(&doc);
    assert_eq!(rows.len(), 4, "{rows:?}");
    // The design's last, the parts in the setup's order.
    assert_eq!(rows[3], ["Assembly", "AS-1", "", ""], "{rows:?}");
    rows[1..3].sort();
    assert_eq!(rows[1], ["Arm", "A-1", "2", "2"], "{rows:?}");
    assert_eq!(rows[2], ["Foot", "", "1", "1"], "{rows:?}");
    // With a number of each, the design's is no part's.
    set(&mut doc, &foot, "Part number", "F-1");
    assert_eq!(sheet(&doc).len(), 3);
}

/// A nest's sheet lists each part with how many of it lie on the sheet.
#[test]
fn a_nests_sheet_lists_its_parts() {
    let mut doc = blank();
    let shelf = block(&mut doc, 0.0, 40.0);
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [10, 10],
             "width": 12, "height": 10},
            {"cmd": "cam_machine_put", "machine": router()},
            {"cmd": "cam_setup_add", "setup": {"name": "Template"}},
            {"cmd": "cam_operation_add", "setup": 1, "operation": {
                "kind": {"type": "pocket"}, "tool": 1,
                "inputs": [{"kind": "region", "sketch": sketch, "region": R}],
                "depths": {"bottom": -4}}},
        ]),
    );
    let (door, occurrence, door_body) = component(&mut doc, "Door", 100.0);
    set(&mut doc, &shelf, "Part number", "S-1");
    set(&mut doc, &door, "Part number", "D-2");
    let nested = command(
        &mut doc,
        json!({"cmd": "nest_parts",
               "parts": [{"body": shelf, "count": 3},
                         {"body": door_body, "occurrence": occurrence, "count": 2}],
               "stocks": [{"kind": "rectangle", "width": 400, "height": 300}],
               "template": 1}),
    );
    assert_eq!(nested["sheets"], json!(["S01"]), "{nested}");
    let shelf_name = doc.body_name(shelf.parse().unwrap());
    let page = html(&doc, json!({"setup": nested["setups"][0]}));
    let mut rows = parts(&page);
    assert_eq!(rows.len(), 3, "{page}");
    assert_eq!(
        rows[0],
        [
            "Part name",
            "Part number",
            "Part quantity",
            "Count in the setup"
        ],
        "{page}"
    );
    rows[1..].sort_by(|a, b| a[1].cmp(&b[1]));
    assert_eq!(rows[1], ["Door", "D-2", "1", "2"], "{page}");
    assert_eq!(rows[2], [shelf_name.as_str(), "S-1", "", "3"], "{page}");
}

/// The material is the one the setup cuts; where the part's own is
/// another the sheet says so, and where that cannot be told it names it.
#[test]
fn another_material_than_the_part_s_is_said() {
    let mut doc = drilled();
    command(
        &mut doc,
        json!({"cmd": "set_body_material", "uid": "F1.b0", "material": "aluminum"}),
    );
    let own = mitcad_model::material::built_in_material("aluminum")
        .unwrap()
        .name
        .clone();
    let sheet = |doc: &Document<MockKernel>| html(doc, json!({"setup": 1, "design": "Plate"}));
    let cut = |doc: &mut Document<MockKernel>, material: &str| {
        command(
            doc,
            json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": material}}),
        );
    };
    // The sheet's Stock material row, which has the same name.
    let row = |name: &str| format!("<th>Stock material</th><td>{name}</td>");
    // From Body, as a new setup is: the part's own is the one it cuts
    // (mitcad#7215).
    let page = sheet(&doc);
    assert_eq!(
        parts(&page),
        [["Part name", "Material cut"], ["Plate", own.as_str()]],
        "{page}"
    );
    assert!(page.contains(&row(&own)), "{page}");
    assert!(!page.contains("own material"), "{page}");
    // The setup names none: the part's own.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"stock_material": null}}),
    );
    let page = sheet(&doc);
    assert_eq!(
        parts(&page),
        [["Part name", "Part material"], ["Plate", own.as_str()]],
        "{page}"
    );
    // The same metal.
    cut(&mut doc, "aluminium_6061");
    let page = sheet(&doc);
    assert_eq!(
        parts(&page),
        [["Part name", "Material cut"], ["Plate", own.as_str()]],
        "{page}"
    );
    assert!(page.contains(&row(&own)), "{page}");
    assert!(!page.contains("own material"), "{page}");
    assert!(!page.contains("cuts another material"), "{page}");
    // One without a cutting group is named too (mitcad#7380), and not
    // compared with the part's.
    command(
        &mut doc,
        json!({"cmd": "create_material", "id": "shop_alloy", "name": "Shop Alloy",
               "density": 2.7}),
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1,
               "changes": {"stock_material": {"material": "shop_alloy"}}}),
    );
    let page = sheet(&doc);
    assert_eq!(parts(&page)[1], ["Plate", "Shop Alloy"], "{page}");
    assert!(page.contains(&row("Shop Alloy")), "{page}");
    assert!(!page.contains("cuts another material"), "{page}");
    // Another one.
    cut(&mut doc, "steel_1040");
    let page = sheet(&doc);
    assert_eq!(parts(&page)[1], ["Plate", "Steel 1040"], "{page}");
    assert!(
        page.contains(&format!(
            "<p class=\"warn\">The setup cuts another material than the part's own: {own}</p>"
        )),
        "{page}"
    );
    // One typed as a property is not judged, only named.
    set(&mut doc, "C0", "Material", "S355");
    let page = sheet(&doc);
    assert!(
        page.contains("<p class=\"own-material\">The part's own material, by the design: S355</p>"),
        "{page}"
    );
    assert!(!page.contains("cuts another material"), "{page}");
}
