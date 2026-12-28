// SPDX-License-Identifier: MIT
//! The `.iam` assembly import's report as text, and its parts' light bulbs
//! summed (mitcad#2709): the bridges' `.iam` import
//! (`core/ffi-imports/src/iam_import.rs`) writes its report as JSON and asks here
//! for the sum and the text, below the bridges, where the tests run
//! (mitcad#4444).

use serde_json::Value;

use crate::report::LightBulbReport;

/// The replayed parts' light-bulb counts summed (each part file's replay
/// report's `light_bulbs` once, regardless of how many times its component
/// is placed; `parts`: the part files' reports), with `copied` and
/// `copies_differ` the parts' sketches and construction features copied
/// into the assembly's components and of them those shown or hidden
/// otherwise than in the part (mitcad#2709). A part without a replay has no
/// counts (none, or null) and adds nothing.
pub fn light_bulbs<'a>(
    parts: impl IntoIterator<Item = &'a Value>,
    copied: usize,
    copies_differ: usize,
) -> LightBulbReport {
    let mut sum = LightBulbReport::default();
    for part in parts {
        let Some(bulbs) = part.get("light_bulbs").filter(|b| b.is_object()) else {
            continue;
        };
        if let Ok(bulbs) = serde_json::from_value::<LightBulbReport>(bulbs.clone()) {
            sum.add_design(&bulbs);
        }
    }
    sum.copied += copied;
    sum.copies_differ += copies_differ;
    sum
}

/// The import report as text.
pub fn summary(report: &Value) -> String {
    let n = |v: &Value| v.as_u64().unwrap_or(0);
    let o = &report["occurrences"];
    let p = &report["parts"];
    let mut text = format!(
        "Imported assembly {}: {} occurrences placed ({} suppressed, {} hidden, {} of missing files, {} not placed); \
         {} part files ({} imported, {} missing, {} failed; {} identities confirmed, {} differ), {} sub-assemblies; units: {}\n",
        report["file"].as_str().unwrap_or_default(),
        n(&o["placed"]),
        n(&o["suppressed"]),
        n(&o["hidden"]),
        n(&o["of_missing_files"]),
        n(&o["not_placed"]) + n(&o["without_file"]) + n(&o["without_placement"]),
        n(&p["files"]),
        n(&p["imported"]),
        n(&p["missing"]),
        n(&p["failed"]),
        n(&p["identity_confirmed"]),
        n(&p["identity_differs"]),
        n(&report["assemblies"]),
        report["units"].as_str().unwrap_or("mm"),
    );
    let resolution: Vec<String> = report["resolution"]
        .as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| format!("{v} {k}"))
        .collect();
    text += &format!("  files found: {}\n", resolution.join(", "));
    // Parts without geometry (mitcad#1913).
    let (none, not_found) = (n(&p["without_geometry"]), n(&p["bodies_not_found"]));
    if none + not_found > 0 {
        text += &format!(
            "  parts without geometry: {none} ({} as a translation report says); parts that list bodies not found: {not_found}\n",
            n(&p["without_geometry_reported"])
        );
    }
    if report["history"] == true {
        let copied = n(&p["copied_after_replay"]);
        text += &format!(
            "  parts with their design history: {} replayed, {} as their stored bodies",
            n(&p["replayed"]),
            n(&p["as_bodies"]).saturating_sub(copied)
        );
        // Replayed, but not to their stored bodies on their own
        // (mitcad#3318).
        let replaced = n(&p["replaced"]);
        if replaced > 0 {
            text += &format!(
                ", {replaced} replayed with their stored bodies in place of what differed"
            );
        }
        if copied > 0 {
            text += &format!(", {copied} as transformed body copies");
        }
        text.push('\n');
    }
    let light_bulbs: LightBulbReport =
        serde_json::from_value(report["light_bulbs"].clone()).unwrap_or_default();
    light_bulbs.write_summary(&mut text);
    // The copies in the components against their parts (mitcad#2709).
    if light_bulbs.copied > 0 {
        text += &format!(
            "  light bulbs in the components: {} sketches and construction features copied, {} shown or hidden otherwise than in their parts\n",
            light_bulbs.copied, light_bulbs.copies_differ
        );
    }
    for (key, what) in [
        ("display", "placements agree with the displayed ones"),
        ("boxes", "parts' bodies lie within their stored range boxes"),
    ] {
        let c = &report[key];
        // Nothing to compare the placements with is no agreement
        // (mitcad#7093).
        if key == "display" && n(&c["compared"]) == 0 {
            text += "  check: the placements could not be compared: the file does not keep where \
                     it displayed them\n";
            continue;
        }
        text += &format!(
            "  check: {} of {} {} (largest difference {:.3} mm)\n",
            n(&c["agree"]),
            n(&c["compared"]),
            what,
            c["worst"].as_f64().unwrap_or_default()
        );
        for f in c["failures"].as_array().into_iter().flatten() {
            text += &format!("  check failed: {}\n", f.as_str().unwrap_or_default());
        }
    }
    // Information only: the range boxes of parts saved after the assembly,
    // and the stored centres, which the file does not always keep up to
    // date.
    for (key, what) in [
        (
            "stale_boxes",
            "parts saved after the assembly lie within their stored range boxes",
        ),
        ("centers", "stored box centers agree"),
    ] {
        let c = &report[key];
        text += &format!(
            "  {} of {} {} (largest difference {:.3} mm)\n",
            n(&c["agree"]),
            n(&c["compared"]),
            what,
            c["worst"].as_f64().unwrap_or_default()
        );
    }
    for f in report["files"].as_array().into_iter().flatten() {
        let part = &f["part"];
        let detail = if part.is_object() {
            let counts: Vec<String> = part["counts"]
                .as_object()
                .into_iter()
                .flatten()
                .map(|(k, v)| format!("{v} {k}"))
                .collect();
            // With the history: replayed, or the bodies placed and why
            // (mitcad#507).
            let outcome = match (report["history"] == true, part["outcome"].as_str()) {
                // (mitcad#3318) Not replayed to its stored bodies on its own.
                (true, Some("replayed")) if part["replay_result"] == "replaced" => format!(
                    "; replayed, its stored bodies in place of what differed: {} items, {} \
                     verified, {} parameters",
                    n(&part["items"]),
                    n(&part["verified"]),
                    n(&part["parameters"])
                ),
                (true, Some("replayed")) => format!(
                    "; replayed: {} items, {} verified, {} parameters",
                    n(&part["items"]),
                    n(&part["verified"]),
                    n(&part["parameters"])
                ),
                (true, Some("bodies")) if part["copied_after_replay"] == true => format!(
                    "; transformed body copies: {}",
                    part["reason"].as_str().unwrap_or_default()
                ),
                (true, Some(_)) => format!(
                    "; bodies only: {}",
                    part["reason"].as_str().unwrap_or_default()
                ),
                _ => String::new(),
            };
            // Why it has no bodies (mitcad#1913).
            let geometry = match (part["geometry"].as_str(), f["translation"].as_str()) {
                (Some("none"), Some(said)) => {
                    format!("; no geometry: the translation report says: {said}")
                }
                (Some("none"), None) => "; no geometry in the file".to_owned(),
                (Some("not found"), _) => "; the bodies it lists were not found".to_owned(),
                _ => String::new(),
            };
            format!(
                ": {} bodies ({} valid, {} not built){}{}{}",
                n(&part["bodies"]),
                n(&part["valid"]),
                n(&part["not_built"]),
                if counts.is_empty() {
                    String::new()
                } else {
                    format!("; features {}", counts.join(", "))
                },
                outcome,
                geometry
            )
        } else {
            String::new()
        };
        text += &format!(
            "  {} {} ({}, {} occurrences{}): {}{}\n",
            f["kind"].as_str().unwrap_or_default(),
            f["path"]
                .as_str()
                .unwrap_or(f["saved"].as_str().unwrap_or_default()),
            f["found"].as_str().unwrap_or_default(),
            n(&f["occurrences"]),
            match f["identity"].as_bool() {
                Some(true) => ", identity confirmed",
                Some(false) => ", identity differs",
                None => "",
            },
            f["status"].as_str().unwrap_or_default(),
            detail
        );
    }
    for w in report["warnings"].as_array().into_iter().flatten() {
        text += &format!("  warning: {}\n", w.as_str().unwrap_or_default());
    }
    text
}

#[cfg(test)]
mod tests {
    //! The replayed parts' light bulbs in the report (mitcad#2709); in the
    //! bridges' crate, where it was first, the test never ran
    //! (mitcad#4444).
    use super::*;
    use serde_json::json;

    /// The placement line (mitcad#7093): how many agree where the file keeps
    /// what it displayed, else that they could not be compared, never "0 of
    /// 0"; the bodies' line stays either way.
    #[test]
    fn placements_without_displayed_ones_are_said_not_to_be_compared() {
        let report = |compared: usize| {
            json!({
                "file": "top.iam",
                "display": {"compared": compared, "agree": compared, "worst": 0.0},
                "boxes": {"compared": 4, "agree": 4, "worst": 0.0},
            })
        };
        let text = summary(&report(7));
        assert!(
            text.contains("check: 7 of 7 placements agree with the displayed ones"),
            "{text}"
        );
        let text = summary(&report(0));
        assert!(
            text.contains(
                "check: the placements could not be compared: the file does not keep where it \
                 displayed them\n"
            ),
            "{text}"
        );
        assert!(!text.contains("0 of 0 placements"), "{text}");
        assert!(text.contains("check: 4 of 4 parts' bodies lie"), "{text}");
    }

    /// Each replayed part file's counts summed once; a part that came in
    /// as its stored bodies (no `light_bulbs`, or null as a bundle once
    /// wrote, which made every `.iam` import panic) adds nothing. The
    /// copies in the components are added, and the summary says the counts
    /// as "shown / in the file shown".
    #[test]
    fn the_parts_light_bulbs_are_summed_and_said() {
        let replayed = |sketches: usize, unknown: usize, shown: usize| {
            let bulbs = LightBulbReport {
                sketch_bulbs: sketches,
                sketch_bulbs_unknown: unknown,
                construction_bulbs: 1,
                bulbs_set: 1,
                sketches_shown: shown,
                sketches_shown_in_file: shown,
                construction_shown: 0,
                construction_shown_in_file: 0,
                ..LightBulbReport::default()
            };
            json!({"outcome": "replayed", "light_bulbs": bulbs})
        };
        let parts = [
            replayed(3, 0, 1),
            replayed(2, 1, 1),
            json!({"outcome": "bodies"}),
            json!({"outcome": "bodies", "light_bulbs": null}),
        ];
        let sum = light_bulbs(&parts, 6, 0);
        assert_eq!(sum.sketch_bulbs, 5);
        assert_eq!(sum.sketch_bulbs_unknown, 1);
        assert_eq!(sum.construction_bulbs, 2);
        assert_eq!(sum.sketches_shown, 2);
        assert_eq!(sum.sketches_shown_in_file, 2);
        assert_eq!(sum.differ_from_file, 0);
        assert_eq!(sum.copied, 6);
        assert_eq!(sum.copies_differ, 0);

        let report = json!({
            "file": "top.iam", "history": true,
            "parts": {"replayed": 2, "as_bodies": 2},
            "light_bulbs": sum,
        });
        let text = summary(&report);
        for line in [
            "light bulbs: 5 sketches (1 unknown), 2 construction features (0 unknown)",
            "light bulbs shown / in the file shown: 2 / 2 sketches, 0 / 0 construction features; \
             0 shown or hidden otherwise than in the file",
            "light bulbs in the components: 6 sketches and construction features copied, 0 shown \
             or hidden otherwise than in their parts",
        ] {
            assert!(text.contains(line), "{line}\n{text}");
        }
        // A report without light bulbs (an older one) is said without them.
        let text = summary(&json!({"file": "top.iam"}));
        assert!(!text.contains("light bulbs"), "{text}");
    }
}
