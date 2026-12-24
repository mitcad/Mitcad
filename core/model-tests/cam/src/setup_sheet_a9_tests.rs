// SPDX-License-Identifier: MIT
//! The setup sheet (idea A9): the plate of `holes_h1a_tests` drilled with
//! a note on the operation: the sheet names the machine, the stock, the
//! tool with its stick-out, the operation with its note (as text, not
//! HTML), and the cycle time.

use super::*;

#[test]
fn the_setup_sheet_names_the_tools_operations_and_notes() {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Holes", "kind": {"type": "drill"}, "tool": 2,
            "notes": "Check the <vise> & clamps",
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
            "depths": {"bottom": -11}}}),
    );
    let sheet = query(
        &doc,
        json!({"query": "cam_setup_sheet", "setup": 1, "design": "Plate"}),
    );
    let html = sheet["html"].as_str().unwrap();
    assert_eq!(sheet["title"], json!("Plate - Setup 1"));
    assert!(html.starts_with("<!DOCTYPE html>"), "{html}");
    for words in [
        "<h1>Plate - Setup 1 <span class=\"code\">",
        "<th>Work offset</th><td>G54</td>",
        "<th>Stock size</th><td>X ",
        "<td>T2</td>",
        "<td class=\"text\">Holes</td>",
        "Check the &lt;vise&gt; &amp; clamps",
        "<th>Cycle time</th>",
    ] {
        assert!(html.contains(words), "{words}: {html}");
    }
    assert!(!html.contains("<vise>"), "{html}");
}

/// The sheet's facts (SS1): heights, the program's code and whether it was
/// posted, the tools' and operations' new columns, a manual block where it
/// stops the program, a pattern's copies, and its words translated.
#[test]
fn the_setup_sheet_tells_heights_post_state_stops_and_copies() {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    let holes = command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Holes", "kind": {"type": "drill"}, "tool": 2, "coolant": "flood",
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
            "depths": {"bottom": -11}}}),
    )["operation"]
        .clone();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "safe_height": 25, "clamp_height": 20,
            "manual_code": [
                {"name": "Check", "text": "(Clamp the plate) M1"},
                {"name": "Turn over", "after": holes, "text": "M0 (Turn the plate over)\nG0 X0"}
            ],
            "patterns": [{"name": "Row", "operations": [holes],
                          "kind": {"type": "linear", "count": 2, "direction": [1, 0], "spacing": 120},
                          "work_offsets": true}]
        }}),
    );
    let sheet = query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}));
    let html = sheet["html"].as_str().unwrap();
    let code = sheet["code"].as_str().expect("a milling sheet has a code");
    assert_eq!(code.len(), 6, "{code}");
    assert!(
        code.chars()
            .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            && !code.contains(['0', 'O', '1', 'I']),
        "{code}"
    );
    for words in [
        "<th>Safe Height</th><td>Z 25 mm</td>",
        "<th>Clamp Height</th><td>Z 20 mm</td>",
        // Where the program goes: lowest point and range on each axis
        // (the rapids at the Safe Height the top of Z).
        "<th>Lowest point</th><td>Z -11 mm</td>",
        "<th>Range in X</th><td>",
        "<th>Range in Y</th><td>",
        " \u{2026} 25 mm</td></tr>",
        "<th>XY range</th>",
        &format!("<th>Program code</th><td>{code}</td>"),
        &format!("<span class=\"code\">{code}</span>"),
        "<th>Last posted</th><td>Not posted yet</td>",
        "<th>Deepest point</th>",
        // A drilling drills at its plunge feed: no cutting feed.
        "<td>10000 rpm</td><td></td><td>200 mm/min</td><td>Flood coolant</td>",
        // The tools' operations once each, by their names.
        "<td class=\"text\">Holes</td>",
        "<td>Z -11 mm</td>",
        // The blocks: one before the first operation, one after the last
        // copy of Holes.
        "Manual G-code block: Check</b><br><b>Optional stop (M1)</b><br>Clamp the plate",
        "Manual G-code block: Turn over</b><br><b>The program stops here (M0)</b><br>Turn the plate over",
        // The copies, each in its work offset.
        "<h2>Pattern copies</h2>",
        "<td>Row</td><td>1</td><td>G54</td><td>0 mm</td><td>0 mm</td>",
        "<td>Row</td><td>2</td><td>G55</td><td>120 mm</td><td>0 mm</td>",
    ] {
        assert!(html.contains(words), "{words}: {html}");
    }
    assert!(
        !html.contains("G0 X0"),
        "a block's G-code is not on the sheet: {html}"
    );
    let table = html.find("<h2>Operations in order</h2>").unwrap();
    let html = &html[table..];
    let check = html.find("Manual G-code block: Check").unwrap();
    let turn = html.find("Manual G-code block: Turn over").unwrap();
    let first = html.find("Holes, copy 1").unwrap();
    let second = html.find("Holes, copy 2").unwrap();
    assert!(check < first && first < second && second < turn, "{html}");

    // The program posts with the same code at its start.
    let post = query(&doc, json!({"query": "cam_post", "setup": 1}));
    let text = post["text"].as_str().unwrap();
    assert!(
        text.lines()
            .any(|l| l == format!("(MitCad program code {code})")),
        "{text}"
    );
    assert_eq!(post["record"]["code"], json!(code));

    // Posted to a file: its name and day; then changed: post again.
    let mut record = post["record"].clone();
    record["text"] = json!(text);
    record["date"] = json!("2026-12-16");
    record["file"] = json!("plate.ngc");
    command(
        &mut doc,
        json!({"cmd": "cam_post_record", "setup": 1, "record": record}),
    );
    let html = query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}))["html"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        html.contains("<th>Program file</th><td>plate.ngc</td>"),
        "{html}"
    );
    assert!(
        html.contains("<th>Last posted</th><td>2026-12-16, MitCad "),
        "{html}"
    );
    assert!(
        html.contains("<th>Post status</th><td>Up to date</td>"),
        "{html}"
    );
    command(
        &mut doc,
        json!({"cmd": "cam_operation_edit", "operation": holes,
               "changes": {"cutting": {"spindle_rpm": 1234}}}),
    );
    let after = query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}));
    assert_ne!(after["code"], json!(code));
    assert!(
        after["html"]
            .as_str()
            .unwrap()
            .contains("<th>Post status</th><td class=\"warn\">The toolpaths changed after that post: post again before running it</td>"),
        "{after}"
    );

    // Translated words, the rest English.
    let labels = query(&doc, json!({"query": "cam_setup_sheet_labels"}));
    assert!(
        labels["labels"]
            .as_array()
            .unwrap()
            .contains(&json!("Clamp Height"))
    );
    let shown = query(
        &doc,
        json!({"query": "cam_setup_sheet", "setup": 1,
               "labels": {"Clamp Height": "Spannmittelebene", "Tools loaded": "Werkzeuge"}}),
    )["html"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        shown.contains("<th>Spannmittelebene</th><td>Z 20 mm</td>"),
        "{shown}"
    );
    assert!(shown.contains("<h2>Werkzeuge</h2>"), "{shown}");
    assert!(shown.contains("<th>Safe Height</th>"), "{shown}");
}

/// The setup's notes (SS2): on the sheet under the title and a comment
/// line each after the setup's name in the program; cleared, the program
/// as before.
#[test]
fn setup_notes_go_on_the_sheet_and_into_the_program() {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Holes", "kind": {"type": "drill"}, "tool": 2,
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
            "depths": {"bottom": -11}}}),
    );
    let before = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {
            "notes": "Soft jaws, 5 mm in the vise\n\n  Check the stock is flat  \n\n"
        }}),
    );
    let setups = query(&doc, json!({"query": "cam_setups"}));
    assert_eq!(
        setups["setups"][0]["notes"],
        json!("Soft jaws, 5 mm in the vise\n\n  Check the stock is flat")
    );
    let html = query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}))["html"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        html.contains(
            "<div class=\"setup-notes\"><b>Setup notes</b>\nSoft jaws, 5 mm in the vise\n\n  Check the stock is flat</div>"
        ),
        "{html}"
    );
    let text = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(
        text.contains("(Setup 1)\n(Soft jaws, 5 mm in the vise)\n(Check the stock is flat)\n(T"),
        "{text}"
    );
    command(
        &mut doc,
        json!({"cmd": "cam_setup_edit", "setup": 1, "changes": {"notes": ""}}),
    );
    let again = query(&doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(again, before);
    assert!(
        !query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}))["html"]
            .as_str()
            .unwrap()
            .contains("setup-notes\">")
    );
}

/// Whether `xml` is well formed as far as the sheet's pictures need: every
/// tag closed in order (HTML's empty `br`, `meta`, `hr` and `img`, and
/// comments, apart),
/// attributes quoted.
fn well_formed(xml: &str) -> Result<(), String> {
    let mut open: Vec<String> = Vec::new();
    let mut rest = xml;
    while let Some(start) = rest.find('<') {
        let end = rest[start..].find('>').ok_or("a tag is not closed")? + start;
        let tag = &rest[start + 1..end];
        if !tag.matches('"').count().is_multiple_of(2) {
            return Err(format!("unquoted: {tag}"));
        }
        if let Some(name) = tag.strip_prefix('/') {
            match open.pop() {
                Some(o) if o == name => {}
                o => return Err(format!("</{name}> closes {o:?}")),
            }
        } else if !tag.ends_with('/') {
            let name = tag.split_whitespace().next().unwrap_or("");
            // HTML's empty elements.
            if !["br", "meta", "hr", "img"].contains(&name) && !name.starts_with('!') {
                open.push(name.to_owned());
            }
        }
        rest = &rest[end + 1..];
    }
    if open.is_empty() {
        Ok(())
    } else {
        Err(format!("left open: {open:?}"))
    }
}

/// The tools' pictures (SS3): one SVG side view per milling tool, well
/// formed, its stick-out dimensioned, the stock's top at the deepest cut
/// dashed.
#[test]
fn the_setup_sheet_draws_each_tool_with_its_stick_out() {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Holes", "kind": {"type": "drill"}, "tool": 2,
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
            "depths": {"bottom": -11}}}),
    );
    let html = query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}))["html"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(html.contains("<h2>Tool assemblies</h2>"), "{html}");
    let svgs: Vec<&str> = html
        .split("<svg ")
        .skip(1)
        .map(|s| &s[..s.find("</svg>").unwrap() + 6])
        .collect();
    assert_eq!(svgs.len(), 1, "{html}");
    let svg = format!("<svg {}", svgs[0]);
    well_formed(&svg).unwrap();
    assert!(svg.contains("<polygon "), "{svg}");
    assert!(svg.contains("stroke-dasharray"), "{svg}");
    assert!(html.contains("<b>T2</b><br>Tool stick-out "), "{html}");
    assert!(html.contains("Dashed line: the stock top"), "{html}");
    well_formed(&html[html.find("<body>").unwrap()..html.find("</body>").unwrap() + 7]).unwrap();
}

/// The places of the setup's pictures (SS4): beside the facts when asked,
/// between the markers the application finds them by; none unless asked.
#[test]
fn the_setup_sheet_leaves_places_for_the_pictures_when_asked() {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "cam_operation_add", "setup": 1, "operation": {
            "name": "Holes", "kind": {"type": "drill"}, "tool": 2,
            "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
            "depths": {"bottom": -11}}}),
    );
    let plain = query(&doc, json!({"query": "cam_setup_sheet", "setup": 1}))["html"]
        .as_str()
        .unwrap()
        .to_owned();
    assert!(!plain.contains("data-mitcad-picture"), "{plain}");
    assert!(!plain.contains("mitcad pictures"), "{plain}");
    let html = query(
        &doc,
        json!({"query": "cam_setup_sheet", "setup": 1, "pictures": true}),
    )["html"]
        .as_str()
        .unwrap()
        .to_owned();
    let start = html.find("<!--mitcad pictures 1-->").expect("the places");
    let end = html.find("<!--/mitcad pictures 1-->").expect("their end");
    let places = &html[start..end];
    for words in [
        "<img data-mitcad-picture=\"iso-1\" alt=\"Seen from the front right\">",
        "<img data-mitcad-picture=\"top-1\" alt=\"Seen from above\">",
    ] {
        assert!(places.contains(words), "{words}: {places}");
    }
    // Beside the facts: after their table, in the same row.
    let head = html.find("<div class=\"head\">").unwrap();
    assert!(head < html.find("<table class=\"facts\">").unwrap() && head < start);
    well_formed(&html[html.find("<body>").unwrap()..html.find("</body>").unwrap() + 7]).unwrap();
}

/// The whole job on one sheet (SS5): a summary of the setups (code, cycle
/// time, post state), the total time and every tool with its setups, then
/// each setup on a page of its own, the one just posted marked.
#[test]
fn the_whole_job_goes_on_one_sheet() {
    let mut doc = plate_with(false);
    doc.kernel().copies_by_bounds.set(true);
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"name": "Op 2"}}),
    );
    for setup in [1, 2] {
        command(
            &mut doc,
            json!({"cmd": "cam_operation_add", "setup": setup, "operation": {
                "name": "Holes", "kind": {"type": "drill"}, "tool": 2,
                "inputs": [{"kind": "point", "at": {"body": "F1.b0", "face": "F2:side0"}}],
                "depths": {"bottom": -11}}}),
        );
    }
    let one = query(&doc, json!({"query": "cam_setup_sheet", "setup": 2}));
    assert_eq!(one["setup"], json!(2));
    assert!(!one["html"].as_str().unwrap().contains("Job summary"));
    let sheet = query(
        &doc,
        json!({"query": "cam_setup_sheet", "all": true, "design": "Plate", "current": 2,
               "pictures": true}),
    );
    assert_eq!(sheet["setups"], json!([1, 2]));
    assert_eq!(sheet["title"], json!("Plate"));
    assert!(sheet.get("setup").is_none(), "{sheet}");
    let codes = sheet["codes"].as_object().unwrap();
    assert_eq!(codes.len(), 2, "{sheet}");
    let html = sheet["html"].as_str().unwrap();
    for words in [
        "<h1>Plate</h1>\n<h2>Job summary</h2>",
        "<td class=\"text\">Setup 1</td>",
        "<td class=\"text\">Op 2</td>",
        "<th>Total cycle time</th>",
        "<h2>Tools in the job</h2>",
        "<td class=\"text\">Setup 1, Op 2</td>",
        "<section class=\"setup paged\">\n<h1>Plate - Setup 1 <span class=\"code\">",
        "<h1>Plate - Op 2 <span class=\"this\">This program</span>",
        "data-mitcad-picture=\"iso-1\"",
        "data-mitcad-picture=\"top-2\"",
    ] {
        assert!(html.contains(words), "{words}: {html}");
    }
    for (id, code) in codes {
        assert!(
            html.contains(&format!(
                "<td class=\"code-cell\">{}</td>",
                code.as_str().unwrap()
            )),
            "{id}: {html}"
        );
    }
    assert_eq!(html.matches("<section ").count(), 2);
    assert_eq!(html.matches("Made by MitCad").count(), 1);
    well_formed(&html[html.find("<body>").unwrap()..html.find("</body>").unwrap() + 7]).unwrap();
    // A setup that cannot go on paper is a page saying why; alone it is
    // refused as before.
    command(
        &mut doc,
        json!({"cmd": "cam_setup_add", "setup": {"name": "Op 3"}}),
    );
    let sheet = query(&doc, json!({"query": "cam_setup_sheet", "all": true}));
    let third = sheet["setups"][2].clone();
    assert_eq!(sheet["setups"].as_array().unwrap().len(), 3, "{sheet}");
    assert_eq!(sheet["codes"].as_object().unwrap().len(), 2, "{sheet}");
    let html = sheet["html"].as_str().unwrap();
    assert!(
        html.contains("<h1>Op 3</h1>\n<p class=\"warn\">The setup has no operations to write."),
        "{html}"
    );
    let alone = doc
        .query(&json!({"query": "cam_setup_sheet", "setup": third}).to_string())
        .expect_err("a setup without operations alone");
    assert!(alone.to_string().contains("no operations"), "{alone}");
    // A list in its order; a setup twice once.
    let listed = query(
        &doc,
        json!({"query": "cam_setup_sheet", "setups": [2, "Setup 1", 2]}),
    );
    assert_eq!(listed["setups"], json!([2, 1]));
}
