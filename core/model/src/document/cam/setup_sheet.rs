// SPDX-License-Identifier: MIT
//! The `cam_setup_sheet` query (idea A9, docs/cam.md "Setup sheet"): a
//! setup's sheet for the operator as one HTML page to print: the machine,
//! the work zero and offset, the stock, the tools in the order they are
//! loaded (stick-out, holder, the operations they cut and their time), the
//! operations with their speeds, times and notes, and the totals. Built
//! from the setup's timeline (`cam_timeline`), so it says what the posted
//! program does.

use serde_json::{Value, json};

use super::super::{Document, ModelError, invalid};
use crate::cam::{SetupRef, StockPoint, WcsOrigin};
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// The `cam_setup_sheet` query (the module's documentation): `{title,
    /// html}`; `title` heads the page (the design's name before it, when
    /// given).
    pub fn cam_setup_sheet_json(
        &self,
        setup: &SetupRef,
        design: Option<&str>,
    ) -> Result<Value, ModelError> {
        let index = self.cam_setup_index(setup)?;
        let timeline = self.cam_timeline_json(setup, None)?;
        let setup = &self.state.cam.setups[index];
        let lathe = self.cam_on_lathe(setup);
        let machine = setup
            .machine
            .as_deref()
            .and_then(|m| self.state.cam.machine(m))
            .ok_or_else(|| invalid(super::NO_MACHINE))?;
        let title = match design.map(str::trim).filter(|d| !d.is_empty()) {
            Some(d) => format!("{d} - {}", setup.name),
            None => setup.name.clone(),
        };
        let mut html = String::new();
        html.push_str(&format!(
            "<!DOCTYPE html>\n<html><head><meta charset=\"utf-8\"><title>{t}</title>\n<style>\n{STYLE}</style></head><body>\n<h1>{t}</h1>\n",
            t = esc(&title)
        ));
        // The setup at a glance.
        let mut rows: Vec<(String, String)> = vec![
            ("Machine".into(), machine.machine.name.clone()),
            (
                "Work offset".into(),
                timeline["work_offset"].as_str().unwrap_or("").to_owned(),
            ),
            (
                "Work zero".into(),
                // On a lathe a stock or model point is the part's front.
                match &setup.wcs.origin {
                    WcsOrigin::Stock { .. } | WcsOrigin::Model { .. } if lathe => {
                        work_zero_words(&WcsOrigin::PartFront)
                    }
                    origin => work_zero_words(origin),
                },
            ),
        ];
        if !lathe && let Some(sf) = self.compute_cam_setup(index, None).frame.as_ref().ok() {
            let size: Vec<String> = (0..3)
                .map(|k| mm(sf.stock_max[k] - sf.stock_min[k]))
                .collect();
            rows.push((
                "Stock".into(),
                format!("X {} x Y {} x Z {} mm", size[0], size[1], size[2]),
            ));
            rows.push(("Stock top".into(), format!("Z {} mm", mm(sf.stock_max[2]))));
        }
        if let Some(material) = setup.stock_material {
            rows.push(("Material".into(), material.word().to_owned()));
        }
        rows.push((
            "Cycle time".into(),
            clock(timeline["total"].as_f64().unwrap_or(0.0)),
        ));
        rows.push((
            "Tool changes".into(),
            timeline["tool_changes"].as_u64().unwrap_or(0).to_string(),
        ));
        html.push_str("<table class=\"facts\">\n");
        for (k, v) in &rows {
            html.push_str(&format!(
                "<tr><th>{}</th><td>{}</td></tr>\n",
                esc(k),
                esc(v)
            ));
        }
        html.push_str("</table>\n");
        // The tools in the order they are loaded.
        html.push_str(
            "<h2>Tools</h2>\n<table>\n<tr><th>Tool</th><th>Description</th><th>Diameter</th><th>Stick-out</th><th>Flutes long</th><th>Holder</th><th>Operations</th><th>Time</th></tr>\n",
        );
        let ops = timeline["operations"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        for t in timeline["tools"].as_array().cloned().unwrap_or_default() {
            let number = t["number"].as_u64().unwrap_or(0) as u32;
            let tool = machine.tools.get(number);
            // A lathe's tools by their description only (no stick-out).
            let cell = |f: &dyn Fn(&crate::cam::CamTool) -> String| {
                tool.filter(|_| !lathe).map(f).unwrap_or_default()
            };
            let mut names: Vec<String> = Vec::new();
            for o in ops
                .iter()
                .filter(|o| o["tool"]["number"].as_u64() == Some(u64::from(number)))
            {
                let name = o["name"].as_str().unwrap_or("").to_owned();
                if !names.contains(&name) {
                    names.push(name);
                }
            }
            html.push_str(&format!(
                "<tr><td>T{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>\n",
                number,
                esc(t["name"].as_str().unwrap_or("")),
                cell(&|c| format!("{} mm", mm(c.diameter))),
                cell(&|c| format!("{} mm", mm(c.length))),
                cell(&|c| format!("{} mm", mm(c.flute_length))),
                esc(&cell(&|c| c.holder.clone().unwrap_or_default())),
                esc(&names.join(", ")),
                clock(t["duration"].as_f64().unwrap_or(0.0)),
            ));
        }
        html.push_str("</table>\n");
        // The operations in the program's order.
        html.push_str(
            "<h2>Operations</h2>\n<table>\n<tr><th>#</th><th>Operation</th><th>Tool</th><th>Speed</th><th>Time</th><th>Notes</th></tr>\n",
        );
        for (k, o) in ops.iter().enumerate() {
            let notes = o["id"]
                .as_u64()
                .and_then(|id| setup.operations.iter().find(|op| u64::from(op.id) == id))
                .map(|op| op.notes.clone())
                .unwrap_or_default();
            let rpm = o["spindle_rpm"].as_f64().unwrap_or(0.0);
            html.push_str(&format!(
                "<tr><td>{}</td><td>{}</td><td>T{}</td><td>{}</td><td>{}</td><td class=\"notes\">{}</td></tr>\n",
                k + 1,
                esc(o["name"].as_str().unwrap_or("")),
                o["tool"]["number"].as_u64().unwrap_or(0),
                if rpm > 0.0 {
                    format!("{} rpm", rpm.round())
                } else {
                    String::new()
                },
                clock(o["duration"].as_f64().unwrap_or(0.0)),
                esc(&notes),
            ));
        }
        html.push_str("</table>\n<p class=\"foot\">Made by MitCad from the setup's program as it posts now.</p>\n</body></html>\n");
        Ok(json!({"setup": setup.id, "title": title, "html": html}))
    }
}

/// The sheet's look: plain, black on white, fits a printed page.
const STYLE: &str = "body{font-family:sans-serif;font-size:11pt;margin:1.5cm;color:#000}\n\
h1{font-size:16pt;margin:0 0 .4cm}h2{font-size:13pt;margin:.6cm 0 .2cm}\n\
table{border-collapse:collapse;width:100%}th,td{border:1px solid #888;padding:3px 6px;text-align:left;vertical-align:top}\n\
th{background:#eee}table.facts{width:auto}table.facts th{width:8em}\n\
td.notes{white-space:pre-wrap}p.foot{font-size:8pt;color:#555;margin-top:.6cm}\n\
@media print{body{margin:0}}\n";

/// A length to 0.01 mm, without trailing zeros.
fn mm(v: f64) -> String {
    let r = (v * 100.0).round() / 100.0;
    let s = format!("{r:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// Seconds as m:ss (h:mm:ss from an hour).
fn clock(seconds: f64) -> String {
    let s = seconds.max(0.0).round() as u64;
    if s >= 3600 {
        format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
    } else {
        format!("{}:{:02}", s / 60, s % 60)
    }
}

/// Text for HTML.
fn esc(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// The work zero in words for the operator.
fn work_zero_words(origin: &WcsOrigin) -> String {
    let corner = |p: &StockPoint| {
        let x = ["left (X min)", "centre (X)", "right (X max)"][(p.x + 1).clamp(0, 2) as usize];
        let y = ["front (Y min)", "centre (Y)", "back (Y max)"][(p.y + 1).clamp(0, 2) as usize];
        let z = ["bottom", "middle (Z)", "top"][(p.z + 1).clamp(0, 2) as usize];
        format!("{z}, {x}, {y}")
    };
    match origin {
        WcsOrigin::Stock { corner: p } => format!("Stock box: {}", corner(p)),
        WcsOrigin::Model { corner: p } => format!("Part (model box): {}", corner(p)),
        WcsOrigin::Point { .. } => "A point picked on the model".to_owned(),
        WcsOrigin::PartFront => "The part's front (away from the chuck)".to_owned(),
        WcsOrigin::StockFront => "The stock's front".to_owned(),
        WcsOrigin::PartBack => "The part's back (towards the chuck)".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_text_for_the_sheet() {
        assert_eq!(mm(10.0), "10");
        assert_eq!(mm(2.505), "2.51");
        assert_eq!(mm(0.1), "0.1");
        assert_eq!(clock(65.4), "1:05");
        assert_eq!(clock(3725.0), "1:02:05");
        assert_eq!(esc("<a & \"b\">"), "&lt;a &amp; &quot;b&quot;&gt;");
        assert_eq!(
            work_zero_words(&WcsOrigin::Stock {
                corner: StockPoint::TOP_FRONT_LEFT
            }),
            "Stock box: top, left (X min), front (Y min)"
        );
    }
}
