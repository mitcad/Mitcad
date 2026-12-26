// SPDX-License-Identifier: MIT
//! The SVG reader: fill rules, transforms and ellipses (mitcad#473), and a
//! drawing with a DOCTYPE (mitcad#1721): the SVG 1.1 declaration and a small
//! internal subset read as without them; external entities and expansion
//! bombs are refused quickly, in words.

use std::time::{Duration, Instant};

use mitcad_model_base::notice::{FeatureError, PLACED_TAIL};

use crate::svg::{ENTITY_TEXT_LIMIT, Segment, SvgDrawing, SvgOptions, entity_expansion, read};

const SVG11: &str = r#"<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd">"#;

/// A drawing of a square with a hole, a circle and a stroked line, after
/// `prolog` (an XML declaration, a DOCTYPE or nothing).
fn drawing(prolog: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
{prolog}
<svg xmlns="http://www.w3.org/2000/svg" version="1.1" viewBox="0 0 100 60" width="100mm" height="60mm">
  <path fill-rule="evenodd" d="M0 0H40V40H0Z M10 10H30V30H10Z"/>
  <circle cx="70" cy="20" r="10"/>
  <line x1="50" y1="50" x2="90" y2="55" stroke="black"/>
</svg>
"#
    )
}

/// What a person reads of an error: the text before its detail line.
fn user_part(error: &str) -> &str {
    error.find(PLACED_TAIL).map_or(error, |at| &error[..at])
}

fn read_ok(text: &str) -> SvgDrawing {
    read(text, &SvgOptions::default()).unwrap_or_else(|e| panic!("{e}\n{text}"))
}

fn read_err(text: &str) -> String {
    match read(text, &SvgOptions::default()) {
        Ok(drawing) => panic!("must be refused, read {drawing:?}"),
        Err(e) => e,
    }
}

#[test]
fn svg_fill_rules_transforms_and_ellipses() {
    // Two squares one inside the other, the same way round: nonzero fills
    // the inner one too, evenodd leaves it a hole.
    let squares = |rule: &str| {
        format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 100 100" width="100" height="100">
                 <path fill-rule="{rule}" d="M0 0H100V100H0Z M25 25H75V75H25Z"/></svg>"#
        )
    };
    let inner = [50.0, 50.0];
    let nonzero = read(&squares("nonzero"), &SvgOptions::default()).unwrap();
    assert!(nonzero.shapes[0].covers(inner, false));
    let even = read(&squares("evenodd"), &SvgOptions::default()).unwrap();
    assert!(!even.shapes[0].covers(inner, false) && even.shapes[0].covers([10.0, 10.0], false));
    // A circle stretched by the viewport (preserveAspectRatio none) is an
    // ellipse 4 by 2 about (10, 5); a rotated group turns a line.
    let svg = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10" width="20mm" height="10mm"
                     preserveAspectRatio="none">
                   <circle cx="5" cy="5" r="2"/>
                   <g transform="rotate(90 5 5)"><line x1="5" y1="5" x2="7" y2="5" stroke="red"/></g>
                 </svg>"#;
    let drawing = read(svg, &SvgOptions::default()).unwrap();
    let Segment::Conic(c) = &drawing.shapes[0].paths[0].segments[0] else {
        panic!("not a conic");
    };
    let a = c.u[0].hypot(c.u[1]);
    assert!(
        (a - 4.0).abs() < 1e-6 && (c.b - 2.0).abs() < 1e-6 && c.whole,
        "{c:?}"
    );
    assert!((c.center[0] - 10.0).abs() < 1e-6 && (c.center[1] - 5.0).abs() < 1e-6);
    // The line from (5, 5) turned to point down the drawing, so down the
    // sketch: from (10, 5) to (10, 3).
    let Segment::Line(p, q) = drawing.shapes[1].paths[0].segments[0] else {
        panic!("not a line");
    };
    assert!(
        (p[0] - 10.0).abs() < 1e-6 && (p[1] - 5.0).abs() < 1e-6,
        "{p:?}"
    );
    assert!(
        (q[0] - 10.0).abs() < 1e-6 && (q[1] - 3.0).abs() < 1e-6,
        "{q:?}"
    );
    assert!(read("<html/>", &SvgOptions::default()).is_err());
}

#[test]
fn the_svg_11_doctype_reads_as_without_it() {
    let plain = read_ok(&drawing(""));
    assert_eq!(plain.shapes.len(), 3, "{plain:?}");
    let with_doctype = read_ok(&drawing(SVG11));
    assert_eq!(with_doctype, plain);
    // The same with SYSTEM only, and with the declaration on its own lines.
    let system = read_ok(&drawing(
        "<!DOCTYPE svg SYSTEM \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">",
    ));
    assert_eq!(system, plain);
    let split = read_ok(&drawing(
        "<!DOCTYPE svg PUBLIC \"-//W3C//DTD SVG 1.1//EN\"\n  \"http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd\">",
    ));
    assert_eq!(split, plain);
}

#[test]
fn a_small_internal_subset_with_entities_reads_as_without_it() {
    let plain = read_ok(&drawing(""));
    // The kind drawing programs write: the namespace and a path's data as
    // entities, used in attributes.
    let text = String::from(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE svg PUBLIC "-//W3C//DTD SVG 1.1//EN" "http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd" [
  <!ENTITY ns_svg "http://www.w3.org/2000/svg">
  <!-- a comment in the subset -->
  <!ENTITY outer "M0 0H40V40H0Z">
  <!ENTITY square '&outer; M10 10H30V30H10Z'>
]>
<svg xmlns="&ns_svg;" version="1.1" viewBox="0 0 100 60" width="100mm" height="60mm">
  <path fill-rule="evenodd" d="&square;"/>
  <circle cx="70" cy="20" r="10"/>
  <line x1="50" y1="50" x2="90" y2="55" stroke="black"/>
</svg>
"#,
    );
    assert_eq!(read_ok(&text), plain);
    // Each use counts its value with the entities in it: the namespace
    // (26 bytes), the square (its 24 and the outline's 13), and the
    // outline's use inside the square's declaration once more (13): uses
    // are counted anywhere in the text, never fewer than the parser makes.
    assert_eq!(entity_expansion(&text), 26 + (24 + 13) + 13);
    assert_eq!(entity_expansion(&drawing(SVG11)), 0);
}

#[test]
fn an_external_entity_is_not_read() {
    // The parser never opens what a SYSTEM entity names; a use of one is
    // an unknown entity, so the file is refused as not valid XML.
    let secret = std::env::temp_dir().join(format!(
        "mitcad-svg-external-entity-1721-{}.txt",
        std::process::id()
    ));
    std::fs::write(&secret, "SECRET-CONTENT").unwrap();
    let text = format!(
        r#"<?xml version="1.0"?>
<!DOCTYPE svg [ <!ENTITY leak SYSTEM "file://{}"> ]>
<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 10 10"><text x="1" y="5">&leak;</text></svg>"#,
        secret.display()
    );
    let error = read_err(&text);
    assert_eq!(
        user_part(&error),
        "it is not an SVG drawing: the file is not valid XML"
    );
    assert!(!error.contains("SECRET-CONTENT"), "{error}");
    // Declared but not used, it is no fault.
    let unused = text.replace("&leak;", "plain");
    assert_eq!(read_ok(&unused).texts.len(), 1);
    std::fs::remove_file(&secret).unwrap();
}

#[test]
fn an_entity_expansion_bomb_is_refused_without_hanging() {
    const EXPANDS: &str =
        "it is not an SVG drawing: its entity declarations expand to too much text";
    let start = Instant::now();
    // Ten levels of ten: 10^9 copies of "lol".
    let mut subset = String::from("<!ENTITY lol0 \"lol\">\n");
    for level in 1..=9 {
        let value = format!("&lol{};", level - 1).repeat(10);
        subset.push_str(&format!("<!ENTITY lol{level} \"{value}\">\n"));
    }
    let laughs = format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE svg [\n{subset}]>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><text x=\"1\" y=\"5\">&lol9;</text></svg>"
    );
    assert!(entity_expansion(&laughs) > ENTITY_TEXT_LIMIT);
    let error = read_err(&laughs);
    assert_eq!(user_part(&error), EXPANDS);
    assert!(
        FeatureError::from_text(&error).detail.contains("bytes"),
        "{error}"
    );
    // One large entity used many times at the top level, which the
    // parser's own nesting limits do not stop: 64 KiB used 1024 times.
    let big = "x".repeat(64 << 10);
    let uses = "&big;".repeat(1024);
    let quadratic = format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE svg [ <!ENTITY big \"{big}\"> ]>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 10 10\"><text x=\"1\" y=\"5\">{uses}</text></svg>"
    );
    assert_eq!(entity_expansion(&quadratic), (64 << 10) * 1024);
    assert_eq!(user_part(&read_err(&quadratic)), EXPANDS);
    // Entities that refer to each other.
    let looped = "<?xml version=\"1.0\"?>\n<!DOCTYPE svg [ <!ENTITY a \"&b;\"> <!ENTITY b \"&a;\"> ]>\n\
                  <svg xmlns=\"http://www.w3.org/2000/svg\"><text>&a;</text></svg>";
    assert_eq!(entity_expansion(looped), usize::MAX);
    assert_eq!(user_part(&read_err(looped)), EXPANDS);
    // A long chain of entities, each the one before's only content,
    // declared from the top down so that the count meets the deepest
    // first: deeper than the parser follows, so refused, and the count
    // does not exhaust the stack.
    let mut chain = String::new();
    for i in (1..20_000).rev() {
        chain.push_str(&format!("<!ENTITY e{i} \"&e{};\">\n", i - 1));
    }
    chain.push_str("<!ENTITY e0 \"end\">\n");
    assert_eq!(entity_expansion(&chain), usize::MAX);
    let deep = format!(
        "<?xml version=\"1.0\"?>\n<!DOCTYPE svg [\n{chain}]>\n\
         <svg xmlns=\"http://www.w3.org/2000/svg\"><text>&e19999;</text></svg>"
    );
    assert_eq!(user_part(&read_err(&deep)), EXPANDS);
    // All of it in well under a second's work; a generous bound for a
    // loaded test machine.
    mitcad_test_time::assert_within(
        "refusing the entity expansion bombs",
        start.elapsed(),
        Duration::from_secs(20),
    );
}
