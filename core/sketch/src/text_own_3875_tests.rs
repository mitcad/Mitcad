// SPDX-License-Identifier: MIT
//! A text's own outlines (mitcad#3875): the letters a design file was made
//! with ([`crate::StoredGlyphs::own`]) are used whether the text's font is
//! installed or not, while they fit the text; outlines stored otherwise
//! stand in only for a font that is not installed. And the glyph frames
//! ([`text::glyph_frames`]) are the placement the layout gives the
//! characters' outlines.

use std::collections::BTreeMap;

use crate::geometry::Curve2;
use crate::kernel::{FontGlyphs, Glyph};
use crate::text;
use crate::topo::CurveId;
use crate::{SketchText, StoredGlyphs};

/// A box glyph from `left` to `right` (em), `top` high.
fn square(left: f64, right: f64, top: f64) -> Vec<Vec<[f64; 2]>> {
    vec![
        vec![[left, 0.0], [right, 0.0]],
        vec![[right, 0.0], [right, top]],
        vec![[right, top], [left, top]],
        vec![[left, top], [left, 0.0]],
    ]
}

/// An installed font (not a substitute): every character a box from 0.1 to
/// 0.5 em, 0.7 em high (the capitals' height), with an advance of 0.6 em.
fn installed(content: &str) -> FontGlyphs {
    FontGlyphs {
        family: "Box".into(),
        fallback: false,
        ascender: 0.9,
        descender: -0.2,
        cap_height: 0.7,
        line_spacing: 1.2,
        glyphs: content
            .chars()
            .map(|_| Glyph {
                advance: 0.6,
                contours: vec![square(0.1, 0.5, 0.7)],
            })
            .collect(),
    }
}

/// "38" 3.5 mm high (the capitals'), centred on (10, 5), in the font "Box".
fn label() -> SketchText {
    serde_json::from_value(serde_json::json!({
        "id": "t1", "text": "38", "at": [10.0, 5.0], "height": 3.5,
        "font": "Box", "cap_height": true, "align": "center", "valign": "middle"
    }))
    .unwrap()
}

/// The outlines the text gets from `glyphs`, or from its stored outlines
/// where they stand in.
fn laid_out(t: &SketchText, glyphs: &FontGlyphs) -> Vec<Vec<[f64; 2]>> {
    let stored = text::stored_glyphs(t, glyphs);
    let outline = text::layout(
        t,
        stored.as_ref().unwrap_or(glyphs),
        &BTreeMap::new(),
        &BTreeMap::new(),
    )
    .unwrap();
    outline
        .contours
        .iter()
        .map(|c| {
            c.parts
                .iter()
                .map(|p| match p {
                    Curve2::Line { a, .. } => *a,
                    other => panic!("{other:?}"),
                })
                .collect()
        })
        .collect()
}

/// The installed outlines as the text's stored ones (in units of the
/// text's height), the 3's top right corner 0.015 mm further right:
/// another version of the font.
fn other_version(t: &SketchText, own: bool) -> StoredGlyphs {
    let mut stored = text::to_stored(t, &installed(&t.text));
    let shift = 0.015 / t.height;
    stored.glyphs[0].contours[0][1][1][0] += shift;
    stored.glyphs[0].contours[0][2][0][0] += shift;
    stored.own = own;
    stored
}

#[test]
fn own_outlines_stand_in_for_an_installed_font() {
    let plain = label();
    let before = laid_out(&plain, &installed("38"));
    let mut t = label();
    t.glyphs = Some(other_version(&t, true));
    let after = laid_out(&t, &installed("38"));
    // The 3's top right corner 0.015 mm to the right; everything else
    // where the installed font puts it (the text is centred by its
    // outlines' extent, which the 8 ends, so nothing else moves).
    let moved: Vec<(usize, usize, f64)> = before
        .iter()
        .zip(&after)
        .enumerate()
        .flat_map(|(c, (b, a))| {
            b.iter()
                .zip(a)
                .enumerate()
                .map(move |(k, (p, q))| (c, k, (p[0] - q[0]).hypot(p[1] - q[1])))
        })
        .filter(|(_, _, d)| *d > 1e-12)
        .collect();
    assert_eq!(moved.len(), 1, "{moved:?}");
    assert_eq!((moved[0].0, moved[0].1), (0, 2), "{moved:?}");
    assert!((moved[0].2 - 0.015).abs() < 1e-9, "{moved:?}");
    // Reported as stored outlines, in the text's font.
    let stored = text::stored_glyphs(&t, &installed("38")).unwrap();
    assert_eq!((stored.family.as_str(), stored.fallback), ("Box", false));
}

#[test]
fn outlines_that_are_not_the_designs_own_stand_in_only_for_a_missing_font() {
    let mut t = label();
    t.glyphs = Some(other_version(&t, false));
    // The font is installed: its outlines.
    assert!(text::stored_glyphs(&t, &installed("38")).is_none());
    // Not installed (the substitute font): the stored ones.
    let substitute = FontGlyphs {
        fallback: true,
        ..installed("38")
    };
    assert!(text::stored_glyphs(&t, &substitute).is_some());
}

#[test]
fn own_outlines_of_another_string_are_not_used() {
    let mut t = label();
    t.glyphs = Some(other_version(&t, true));
    t.text = "39".into();
    assert!(text::stored_glyphs(&t, &installed("39")).is_none());
}

#[test]
fn own_outlines_round_trip_in_the_definition() {
    let mut t = label();
    t.glyphs = Some(other_version(&t, true));
    let value = serde_json::to_value(&t).unwrap();
    assert_eq!(value["glyphs"]["own"], true);
    let back: SketchText = serde_json::from_value(value).unwrap();
    assert!(back.glyphs.unwrap().own);
    // Outlines that are not the design's own do not write the flag.
    let value = serde_json::to_value(other_version(&label(), false)).unwrap();
    assert!(value.get("own").is_none(), "{value}");
}

#[test]
fn glyph_frames_place_the_outlines_where_the_layout_does() {
    for (extra, content) in [
        (serde_json::json!({}), "38"),
        (serde_json::json!({"angle": 0.5, "flip_x": true}), "3 8"),
        (
            serde_json::json!({"align": "right", "valign": "top"}),
            "38\n8",
        ),
    ] {
        let mut value = serde_json::to_value(label()).unwrap();
        value["text"] = serde_json::json!(content);
        for (k, v) in extra.as_object().unwrap() {
            value[k] = v.clone();
        }
        let t: SketchText = serde_json::from_value(value).unwrap();
        let mut glyphs = installed(content);
        for (k, c) in content.chars().enumerate() {
            if c == ' ' || c == '\n' {
                glyphs.glyphs[k].contours.clear();
            }
        }
        let frames: BTreeMap<usize, [f64; 6]> =
            text::glyph_frames(&t, &glyphs, &BTreeMap::new(), &BTreeMap::new())
                .unwrap()
                .into_iter()
                .collect();
        let outline = text::layout(&t, &glyphs, &BTreeMap::new(), &BTreeMap::new()).unwrap();
        assert!(!outline.contours.is_empty());
        for c in &outline.contours {
            let CurveId::Glyph { glyph, contour, .. } = c.id else {
                panic!("{:?}", c.id);
            };
            let m = frames[&(glyph as usize)];
            let source = &glyphs.glyphs[glyph as usize].contours[contour as usize];
            for (part, piece) in c.parts.iter().zip(source) {
                let Curve2::Line { a, .. } = part else {
                    panic!("{part:?}");
                };
                let p = piece[0];
                let q = [
                    m[0] * p[0] + m[1] * p[1] + m[2],
                    m[3] * p[0] + m[4] * p[1] + m[5],
                ];
                assert!(
                    (q[0] - a[0]).abs() < 1e-9 && (q[1] - a[1]).abs() < 1e-9,
                    "{content}: {q:?} against {a:?}"
                );
            }
        }
    }
}
