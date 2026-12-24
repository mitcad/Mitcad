// SPDX-License-Identifier: MIT
//! The setup sheet's tool pictures (setup sheets SS3): each milling tool
//! with its holder as an SVG side view for the operator: the tool's
//! revolved outline ([`CamTool::profile`]) mirrored about its axis, the
//! holder's above it (the holder library's or the user's own, as the
//! simulation draws it), the stick-out and the gauge length dimensioned,
//! and a dashed line where the stock's top is when the tool is at its
//! deepest cut. Black lines, the holder filled light grey: sharp in print.
//!
//! All the pictures are drawn to one scale, the longest assembly
//! [`TALL`] mm tall, unless that leaves the shortest under [`SHORTEST`] mm:
//! then each to its own scale (the sheet says so).

use serde_json::Value;

use crate::cam::CamTool;

/// How tall the longest assembly is drawn (mm on paper).
pub(super) const TALL: f64 = 45.0;
/// The shortest an assembly is drawn at one scale (mm on paper).
pub(super) const SHORTEST: f64 = 14.0;
/// The room at the picture's sides for the dimensions (mm on paper).
const SIDE: f64 = 14.0;
/// Lettering height (mm on paper).
const TEXT: f64 = 2.4;

/// A holder's revolved outline `[r, h]` (h up from its nose) and its
/// gauge length, from the holder value of `cam_tool_holder`.
pub(super) fn holder_outline(holder: &Value) -> Option<(Vec<[f64; 2]>, f64)> {
    let gauge = holder.get("gauge_length")?.as_f64()?;
    let profile: Vec<[f64; 2]> = holder
        .get("profile")?
        .as_array()?
        .iter()
        .filter_map(|p| {
            let p = p.as_array()?;
            Some([p.first()?.as_f64()?, p.get(1)?.as_f64()?])
        })
        .collect();
    (profile.len() >= 2 && gauge > 0.0).then_some((profile, gauge))
}

/// How long the assembly is from the tool's tip (mm): to the gauge line
/// with a holder, else the tool's stick-out.
pub(super) fn assembly_length(tool: &CamTool, holder: Option<&(Vec<[f64; 2]>, f64)>) -> f64 {
    tool.length + holder.map_or(0.0, |(_, gauge)| *gauge)
}

/// The tool's picture at `scale` (paper mm per mm): its outline, its
/// holder's, the dimensions, and `depth` (how far below the stock's top
/// its tip goes) dashed. None for a tool without an outline (lathe).
pub(super) fn tool_svg(
    tool: &CamTool,
    holder: Option<&(Vec<[f64; 2]>, f64)>,
    depth: Option<f64>,
    scale: f64,
) -> Option<String> {
    let profile = tool.profile()?;
    let stick_out = tool.length;
    let total = assembly_length(tool, holder);
    let widest = profile
        .iter()
        .chain(holder.map(|(p, _)| p.as_slice()).unwrap_or(&[]))
        .map(|p| p[0])
        .fold(0.0_f64, f64::max);
    // In the drawing's own units (mm of the tool), y down from the top.
    let s = scale.max(1e-6);
    let side = SIDE / s;
    let text = TEXT / s;
    let line = 0.25 / s;
    let left = -widest - side * 0.35;
    let right = widest + side;
    let top = -text * 0.5;
    let bottom = total + text * 1.5;
    let y = |h: f64| total - h;
    let mut svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"{w:.1}mm\" height=\"{hh:.1}mm\" viewBox=\"{x:.3} {t:.3} {vw:.3} {vh:.3}\" font-family=\"sans-serif\" font-size=\"{text:.3}\">",
        w = (right - left) * s,
        hh = (bottom - top) * s,
        x = left,
        t = top,
        vw = right - left,
        vh = bottom - top,
    );
    let outline = |points: &[[f64; 2]], base: f64| -> String {
        // The right side as given, then the left mirrored back down.
        let mut out: Vec<String> = points
            .iter()
            .map(|p| format!("{:.3},{:.3}", p[0], y(base + p[1])))
            .collect();
        out.extend(
            points
                .iter()
                .rev()
                .map(|p| format!("{:.3},{:.3}", -p[0], y(base + p[1]))),
        );
        out.join(" ")
    };
    if let Some((points, _)) = holder {
        svg.push_str(&format!(
            "<polygon points=\"{}\" fill=\"#dddddd\" stroke=\"#000\" stroke-width=\"{line:.3}\"/>",
            outline(points, stick_out)
        ));
    }
    svg.push_str(&format!(
        "<polygon points=\"{}\" fill=\"#fff\" stroke=\"#000\" stroke-width=\"{line:.3}\"/>",
        outline(&profile, 0.0)
    ));
    // The flutes' end, thin across the tool.
    if tool.flute_length > 0.0 && tool.flute_length < stick_out {
        let r = profile
            .iter()
            .filter(|p| p[1] <= tool.flute_length + 1e-9)
            .map(|p| p[0])
            .fold(0.0_f64, f64::max);
        svg.push_str(&format!(
            "<line x1=\"{:.3}\" y1=\"{f:.3}\" x2=\"{r:.3}\" y2=\"{f:.3}\" stroke=\"#000\" stroke-width=\"{:.3}\"/>",
            -r,
            line * 0.6,
            f = y(tool.flute_length),
        ));
    }
    // The axis.
    svg.push_str(&format!(
        "<line x1=\"0\" y1=\"{:.3}\" x2=\"0\" y2=\"{:.3}\" stroke=\"#000\" stroke-width=\"{:.3}\" stroke-dasharray=\"{:.3} {:.3}\"/>",
        y(-text * 0.3),
        y(total + text * 0.3),
        line * 0.5,
        line * 8.0,
        line * 3.0,
    ));
    // The stock's top at the deepest cut, dashed across.
    if let Some(d) = depth.filter(|d| *d > 0.0 && *d < total) {
        svg.push_str(&format!(
            "<line x1=\"{:.3}\" y1=\"{yy:.3}\" x2=\"{:.3}\" y2=\"{yy:.3}\" stroke=\"#000\" stroke-width=\"{line:.3}\" stroke-dasharray=\"{:.3} {:.3}\"/>",
            -widest - side * 0.3,
            widest + side * 0.15,
            line * 6.0,
            line * 4.0,
            yy = y(d),
        ));
    }
    // The dimensions at the right: stick-out, then gauge length.
    let mut dimension = |x: f64, from: f64, to: f64, value: f64| {
        let tick = side * 0.08;
        svg.push_str(&format!(
            "<path d=\"M{a:.3},{y0:.3}H{b:.3}M{a:.3},{y1:.3}H{b:.3}M{x:.3},{y0:.3}V{y1:.3}\" stroke=\"#000\" stroke-width=\"{line:.3}\" fill=\"none\"/>",
            a = x - tick,
            b = x + tick,
            y0 = y(from),
            y1 = y(to),
        ));
        svg.push_str(&format!(
            "<text x=\"{:.3}\" y=\"{:.3}\" text-anchor=\"middle\" transform=\"rotate(-90 {:.3} {:.3})\">{}</text>",
            x - tick * 1.5,
            y((from + to) / 2.0),
            x - tick * 1.5,
            y((from + to) / 2.0),
            number(value)
        ));
    };
    dimension(widest + side * 0.4, 0.0, stick_out, stick_out);
    if holder.is_some() {
        dimension(widest + side * 0.85, 0.0, total, total);
    }
    svg.push_str("</svg>");
    Some(svg)
}

/// A length to 0.1 mm without trailing zeros.
fn number(v: f64) -> String {
    let s = format!("{:.1}", (v * 10.0).round() / 10.0);
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}
