// SPDX-License-Identifier: MIT
//! Tools moved between machines and files (mitcad#2839, Machines and
//! Tools…' tool table, `docs/cam.md` "Tool tables and files"):
//!
//! - [`place_tools`]: tools added to a machine as Paste, Duplicate, Copy
//!   to Machine, Move to Machine and the imports add them. A tool keeps its
//!   number when that number is free on the machine, within its slots (a
//!   lathe's turret stations, else 1 to 999), and no operation waits for
//!   it (`reserved`: numbers operations use that no tool has, so that a
//!   tool never silently becomes the cutter of an operation whose tool
//!   went away); otherwise it takes the next free number above it. A tool
//!   the machine cannot hold (a lathe tool on a milling machine, a
//!   milling tool on a lathe without live tools) is left out with the
//!   reason in words; a live tool's holder is dropped on a milling
//!   machine.
//! - [`read_tool_file`]: a MitCad tools file (`{"format":
//!   "mitcad-cam-tools", "version": 1, "machine", "lathe", "tools"}`), a
//!   machine file (`mitcad-cam-machine`, as a library keeps it, with its
//!   id), or the milling-tool records of a tool library exported as JSON
//!   (a `data` array whose tools have a `type`, a `unit` and `geometry`
//!   sizes: the cutting diameter `DC`, the shank `SFDM`, the flute length
//!   `LCF`, the length below the holder `LB` or overall `OAL`, the flutes
//!   `NOF`, a corner radius `RE`, a half angle `TA`, a point angle `SIG`;
//!   the number in `post-process`, the holder's `description`, the first
//!   preset's `n`, `v_f` and `v_f_plunge`), or a `.tools` file, a zip
//!   holding such JSON. Records MitCad cannot use (holders, lathe tools,
//!   tapered mills, probes) are listed with the reason.
//! - [`tools_text`] and [`tools_table`]: the tools file and the table a
//!   spreadsheet reads (CSV for a file, tab-separated for the clipboard),
//!   in millimetres, degrees, rpm and millimetres per minute, as the
//!   machine keeps them.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use super::engine::Cutting;
use super::library::{MACHINE_FORMAT, parse_machine_file};
use super::{CamMachine, CamTool, MAX_TOOLS, TaperTip, ToolKind};
use mitcad_cam::Machine;

/// The `format` of a tools file and of the clipboard's tools.
pub const TOOLS_FORMAT: &str = "mitcad-cam-tools";
/// The largest tools file read.
pub const MAX_TOOL_FILE: u64 = 64 << 20;

/// A tool that was not added or read, and why in words.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LeftOut {
    /// Its number where it came from (0: none).
    pub number: u32,
    pub name: String,
    pub reason: String,
}

/// A tool added to a machine: its number where it came from and its
/// number there.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Placed {
    pub from: u32,
    pub to: u32,
    pub name: String,
}

/// A tool given another number on its machine (`cam_machines_put`'s
/// `renumbered`): the operations of the setups on that machine that cut
/// with it follow it to its new number.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ToolRenumber {
    /// The design's machine (its id).
    pub machine: String,
    pub from: u32,
    pub to: u32,
}

/// The highest tool number a machine has a slot for: a lathe's turret
/// stations, else 999.
pub fn top_number(machine: &Machine) -> u32 {
    machine
        .lathe
        .as_ref()
        .map_or(999, |lathe| lathe.turret_stations.clamp(1, 99))
}

/// Why a machine cannot hold a tool, in words.
fn refusal(tool: &CamTool, machine: &Machine) -> Option<&'static str> {
    match &machine.lathe {
        None if tool.shape.is_turning() => {
            Some("it is a lathe tool and this machine takes milling tools only")
        }
        Some(lathe)
            if !tool.shape.is_turning() && !lathe.mills() && !tool.shape.cuts_on_centre() =>
        {
            Some("it is a milling tool and this lathe has no live tools")
        }
        _ => None,
    }
}

/// A tool's name for a message: its own, else the one MitCad gives it.
fn label(tool: &CamTool) -> String {
    if tool.name.trim().is_empty() {
        tool.default_name()
    } else {
        tool.name.clone()
    }
}

/// Adds `tools` to `machine` (see the module): what was added with its
/// numbers, and what was left out with the reasons.
pub fn place_tools(
    machine: &mut CamMachine,
    tools: Vec<CamTool>,
    reserved: &[u32],
) -> (Vec<Placed>, Vec<LeftOut>) {
    let top = top_number(&machine.machine);
    let mills = machine.machine.lathe.as_ref().is_some_and(|l| l.mills());
    let mut placed = Vec::new();
    let mut left_out = Vec::new();
    for mut tool in tools {
        let from = tool.number;
        let name = label(&tool);
        // A live tool's holder is only on a lathe with live tools.
        if !mills {
            tool.mount = None;
        }
        if let Some(reason) = refusal(&tool, &machine.machine) {
            left_out.push(LeftOut {
                number: from,
                name,
                reason: reason.to_owned(),
            });
            continue;
        }
        if machine.tools.tools.len() >= MAX_TOOLS {
            left_out.push(LeftOut {
                number: from,
                name,
                reason: format!("the machine has {MAX_TOOLS} tools already"),
            });
            continue;
        }
        let number = {
            let free = |n: u32| {
                (1..=top).contains(&n) && machine.tools.get(n).is_none() && !reserved.contains(&n)
            };
            if free(from) {
                Some(from)
            } else {
                // The next free number above its own, then from the first.
                let above = from.saturating_add(1).max(1);
                (above..=top).chain(1..=from.min(top)).find(|n| free(*n))
            }
        };
        let Some(number) = number else {
            left_out.push(LeftOut {
                number: from,
                name,
                reason: if machine.machine.lathe.is_some() {
                    "no turret station is free".to_owned()
                } else {
                    "no tool number is free".to_owned()
                },
            });
            continue;
        };
        tool.number = number;
        if let Err(reason) = tool.check() {
            left_out.push(LeftOut {
                number: from,
                name,
                reason,
            });
            continue;
        }
        machine.tools.put(tool);
        placed.push(Placed {
            from,
            to: number,
            name,
        });
    }
    (placed, left_out)
}

/// What a tool file gives.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolFile {
    /// `tools` (a tools file), `machine` (a machine file) or `library` (a
    /// tool library's records).
    pub kind: &'static str,
    /// A machine file's machine, under the id the file names.
    pub machine: Option<CamMachine>,
    /// The tools as the file numbers them (0: no number).
    pub tools: Vec<CamTool>,
    /// The records not read, with the reasons.
    pub skipped: Vec<LeftOut>,
    /// The tools read whose record does not say all of them: what to check.
    pub to_check: Vec<LeftOut>,
}

/// What a thread mill's record does not say.
const WHICH_HAND: &str = "the file does not say which way it cuts. It is read as a right-hand cutter: tick Left Hand in Edit Tool if it is a left-hand one";

/// Reads a tool file's bytes (see the module); `stem` is the file's name
/// without its extension, a machine file's id when it names none.
pub fn read_tool_file(bytes: &[u8], stem: &str) -> Result<ToolFile, String> {
    let text = if bytes.starts_with(b"PK") {
        let archive = mitcad_zip::Archive::new(bytes.to_vec())
            .map_err(|_| "The .tools file is damaged: it cannot be opened.".to_owned())?;
        let name = archive
            .entries()
            .iter()
            .map(|e| e.name.clone())
            .find(|n| n.to_ascii_lowercase().ends_with(".json"))
            .ok_or_else(|| "The .tools file holds no tool library.".to_owned())?;
        archive
            .read_by_name_with_limit(&name, MAX_TOOL_FILE)
            .map_err(|_| {
                "The .tools file is damaged: its tool library cannot be read.".to_owned()
            })?
    } else {
        bytes.to_vec()
    };
    let value: Value = serde_json::from_slice(&text).map_err(|_| {
        "The file is neither a tools file, a machine file nor a tool library.".to_owned()
    })?;
    match value.get("format").and_then(Value::as_str) {
        Some(TOOLS_FORMAT) => Ok(read_tools(&value)),
        Some(MACHINE_FORMAT) => {
            let fallback = machine_id_from(stem);
            let (_, machine) = parse_machine_file(value, &fallback)?;
            Ok(ToolFile {
                kind: "machine",
                tools: machine.tools.tools.clone(),
                machine: Some(machine),
                skipped: Vec::new(),
                to_check: Vec::new(),
            })
        }
        _ if value.get("data").is_some_and(Value::is_array) => Ok(read_records(&value)),
        _ => Err("The file is neither a tools file, a machine file nor a tool library.".to_owned()),
    }
}

/// A machine id made of a file's name: letters, digits, `_` and `-`.
pub fn machine_id_from(stem: &str) -> String {
    let id: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
                c.to_ascii_lowercase()
            } else {
                '-'
            }
        })
        .take(64)
        .collect();
    if id.is_empty() {
        "machine".to_owned()
    } else {
        id
    }
}

/// A tools file's tools: each read and checked on its own.
fn read_tools(value: &Value) -> ToolFile {
    let mut tools = Vec::new();
    let mut skipped = Vec::new();
    for entry in value
        .get("tools")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let number = entry
            .get("number")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .unwrap_or(0);
        let name = entry
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        match serde_json::from_value::<CamTool>(entry.clone()) {
            Ok(tool) => match tool.check() {
                Ok(()) => tools.push(tool),
                Err(reason) => skipped.push(LeftOut {
                    number,
                    name,
                    reason,
                }),
            },
            Err(_) => skipped.push(LeftOut {
                number,
                name,
                reason: "it is not a tool MitCad reads".to_owned(),
            }),
        }
    }
    ToolFile {
        kind: "tools",
        machine: None,
        tools,
        skipped,
        to_check: Vec::new(),
    }
}

/// A tool library's records: the milling tools MitCad has, numbered as
/// the records number them.
fn read_records(value: &Value) -> ToolFile {
    let mut tools = Vec::new();
    let mut to_check = Vec::new();
    let mut skipped = Vec::new();
    for entry in value
        .get("data")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let number = entry
            .pointer("/post-process/number")
            .and_then(Value::as_u64)
            .and_then(|n| u32::try_from(n).ok())
            .filter(|n| (1..=999).contains(n))
            .unwrap_or(0);
        let name = record_name(entry);
        match record_tool(entry, number, &name) {
            Ok(tool) => {
                if matches!(tool.shape, ToolKind::ThreadMill { .. }) {
                    to_check.push(LeftOut {
                        number,
                        name: label(&tool),
                        reason: WHICH_HAND.to_owned(),
                    });
                }
                tools.push(tool);
            }
            Err(reason) => skipped.push(LeftOut {
                number,
                name,
                reason,
            }),
        }
    }
    ToolFile {
        kind: "library",
        machine: None,
        tools,
        skipped,
        to_check,
    }
}

fn record_name(entry: &Value) -> String {
    let text = |key: &str| {
        entry
            .get(key)
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let name = text("description")
        .or_else(|| text("product-id"))
        .unwrap_or_default();
    name.chars().take(super::MAX_NAME).collect()
}

/// A record as a tool in millimetres, or why it is not read.
fn record_tool(entry: &Value, number: u32, name: &str) -> Result<CamTool, String> {
    let kind = entry
        .get("type")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let scale = match entry.get("unit").and_then(Value::as_str) {
        Some("inches") => 25.4,
        _ => 1.0,
    };
    let geometry = entry.get("geometry").cloned().unwrap_or(Value::Null);
    let number_of = |key: &str| geometry.get(key).and_then(Value::as_f64);
    let length = |key: &str| number_of(key).map(|v| round(v * scale));
    let mut cutting_diameter = length("DC");
    let mut shank_ends_taper = false;
    let flute = length("LCF").filter(|l| *l > 0.0);
    let pitch = || {
        length("TP")
            .or_else(|| length("thread-pitch"))
            .filter(|p| *p > 0.0)
    };
    let shape = match kind {
        "flat end mill" => ToolKind::Flat,
        // Not end mills: a face mill does not cut at its centre, a slot
        // mill's or lollipop's neck is narrower than its head.
        "face mill" => ToolKind::FaceMill {
            corner_radius: length("RE").unwrap_or(0.0),
        },
        "slot mill" => ToolKind::SlotMill {
            corner_radius: length("RE").unwrap_or(0.0),
        },
        "lollipop mill" => ToolKind::Lollipop,
        "dovetail mill" => ToolKind::DovetailMill {
            angle: number_of("TA").unwrap_or(60.0),
        },
        "ball end mill" => ToolKind::Ball,
        "bull nose end mill" | "radius mill" => match length("RE") {
            Some(r) if r > 0.0 => ToolKind::Bull { corner_radius: r },
            _ => ToolKind::Flat,
        },
        "chamfer mill" | "engrave mill" => ToolKind::Chamfer {
            angle: number_of("TA").map_or(90.0, |a| 2.0 * a),
            tip_diameter: length("tip-diameter").unwrap_or(0.0),
        },
        "counter sink" | "countersink" => ToolKind::Countersink {
            angle: number_of("SIG")
                .or_else(|| number_of("TA").map(|a| 2.0 * a))
                .unwrap_or(90.0),
            tip_diameter: length("tip-diameter").unwrap_or(0.0),
        },
        "drill" | "center drill" => ToolKind::Drill {
            point_angle: number_of("SIG").unwrap_or(118.0),
        },
        "spot drill" => ToolKind::SpotDrill {
            point_angle: number_of("SIG").unwrap_or(90.0),
        },
        // A tool library file's diameter is the tip's; MitCad's the top of the flutes.
        "tapered mill" => {
            let Some(flute) = flute else {
                return Err("it is a tapered mill without its flute length".to_owned());
            };
            let tip_diameter = cutting_diameter.unwrap_or(0.0);
            let taper_angle = number_of("TA").unwrap_or(0.0);
            let corner = length("RE").unwrap_or(0.0);
            let tip = if corner <= 0.0 {
                TaperTip::Flat
            } else if (2.0 * corner - tip_diameter).abs() < 1e-3 {
                TaperTip::Ball
            } else {
                return Err(
                    "it is a tapered mill with a corner radius, which MitCad does not have"
                        .to_owned(),
                );
            };
            let top = tip_diameter + 2.0 * flute * taper_angle.to_radians().tan();
            // Some catalogs list a taper that would pass the shank.
            let shank = length("SFDM").filter(|s| tip == TaperTip::Ball && *s > tip_diameter);
            shank_ends_taper = shank.is_some_and(|s| s < top);
            cutting_diameter = Some(round(top.min(shank.unwrap_or(f64::INFINITY))));
            ToolKind::Tapered {
                taper_angle,
                tip,
                tip_diameter,
            }
        }
        "tap right hand" | "tap left hand" | "tap" => ToolKind::Tap {
            pitch: pitch().ok_or_else(|| "it is a tap without its pitch".to_owned())?,
            left_hand: kind == "tap left hand",
            forming: false,
            tap_drill: None,
        },
        "thread mill" => ToolKind::ThreadMill {
            angle: number_of("thread-profile-angle").unwrap_or(60.0),
            pitch: pitch(),
            left_hand: false,
            tip_radius: None,
        },
        "reamer" => ToolKind::Reamer,
        "counter bore" | "counterbore" => {
            return Err(
                "it is a counterbore, and its pilot's size is not in the file: add it with Add Tool…"
                    .to_owned(),
            );
        }
        "holder" => return Err("it is a holder, not a cutting tool".to_owned()),
        "probe" => ToolKind::Probe,
        k if k.starts_with("turning") || k.starts_with("boring") || k.contains("thread") => {
            return Err("it is a lathe tool: add it to a lathe with Add Tool…".to_owned());
        }
        "" => return Err("it does not say what kind of tool it is".to_owned()),
        _ => return Err("it is a kind of tool MitCad does not have".to_owned()),
    };
    let diameter = cutting_diameter
        .filter(|d| *d > 0.0)
        .ok_or_else(|| "it has no cutting diameter".to_owned())?;
    let flute_length = length("LCF").filter(|l| *l > 0.0).unwrap_or(diameter * 3.0);
    let stick_out = length("LB")
        .or_else(|| length("OAL"))
        .filter(|l| *l >= flute_length)
        .unwrap_or(flute_length);
    // One as wide as the tool says nothing, unless a taper ends at it.
    let shank_diameter =
        length("SFDM").filter(|s| *s > 0.0 && (shank_ends_taper || (s - diameter).abs() > 1e-6));
    let flutes = number_of("NOF")
        .filter(|n| *n >= 1.0)
        .map_or(2, |n| n.round().min(16.0) as u32);
    let holder = entry
        .pointer("/holder/description")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| s.chars().take(super::MAX_NAME).collect::<String>());
    // The first preset: feeds per minute in the record's unit.
    let cutting = entry.pointer("/start-values/presets/0").and_then(|p| {
        let rpm = p.get("n").and_then(Value::as_f64)?;
        let feed = p.get("v_f").and_then(Value::as_f64)? * scale;
        let plunge = p
            .get("v_f_plunge")
            .and_then(Value::as_f64)
            .map_or(feed / 2.0, |f| f * scale);
        (rpm > 0.0 && feed > 0.0 && plunge > 0.0).then(|| Cutting {
            spindle_rpm: rpm.round(),
            feed: round(feed),
            plunge_feed: round(plunge),
            ramp_feed: None,
        })
    });
    let tool = CamTool {
        number,
        name: name.to_owned(),
        shape,
        diameter,
        shank_diameter,
        flute_length,
        length: stick_out,
        flutes,
        holder,
        cutting,
        cutting_data: Vec::new(),
        design_cutting_data: Vec::new(),
        mount: None,
        insert: None,
        offset: None,
        min_bore: None,
        neck: None,
        tool_material: None,
        catalog: None,
        source: None,
        own: Vec::new(),
    };
    // Checked as if numbered: the number is given when it is placed.
    let mut numbered = tool.clone();
    numbered.number = numbered.number.max(1);
    numbered.check()?;
    Ok(tool)
}

/// Millimetres to 0.1 µm: inches converted without float noise.
fn round(v: f64) -> f64 {
    (v * 10_000.0).round() / 10_000.0
}

/// The tools of `numbers` in that order (every tool, by number, when
/// none).
fn chosen<'a>(machine: &'a CamMachine, numbers: Option<&[u32]>) -> Vec<&'a CamTool> {
    match numbers {
        Some(numbers) => numbers
            .iter()
            .filter_map(|n| machine.tools.get(*n))
            .collect(),
        None => machine.tools.tools.iter().collect(),
    }
}

/// A tools file's text (also the clipboard's tools).
pub fn tools_text(machine: &CamMachine, numbers: Option<&[u32]>) -> String {
    let tools: Vec<&CamTool> = chosen(machine, numbers);
    let file = json!({
        "format": TOOLS_FORMAT,
        "version": 1,
        "machine": machine.machine.name,
        "lathe": machine.machine.lathe.is_some(),
        "tools": tools,
    });
    let mut text = serde_json::to_string_pretty(&file).expect("tools always serialize");
    text.push('\n');
    text
}

/// A number as a spreadsheet takes it: no trailing zeros.
fn plain(value: f64) -> String {
    let text = format!("{value:.4}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" {
        "0".to_owned()
    } else {
        text.to_owned()
    }
}

/// The headings of a tool table (with their units).
fn headings(lathe: bool) -> Vec<&'static str> {
    let mut out = vec![
        if lathe { "Station" } else { "Number" },
        "Name",
        if lathe { "Kind" } else { "Shape" },
        if lathe {
            "Holder Size (mm)"
        } else {
            "Diameter (mm)"
        },
        "Shank Diameter (mm)",
        if lathe {
            "Depth of Cut (mm)"
        } else {
            "Flute Length (mm)"
        },
        if lathe {
            "Overhang (mm)"
        } else {
            "Stick-Out (mm)"
        },
        "Flutes",
        "Corner Radius (mm)",
        "Point Angle (deg)",
        "Angle (deg)",
        "Tip Diameter (mm)",
        "Holder",
        "Spindle Speed (rpm)",
        "Feed (mm/min)",
        "Plunge Feed (mm/min)",
    ];
    if lathe {
        out.extend([
            "Nose Radius (mm)",
            "Width (mm)",
            "Thread Angle (deg)",
            "In a Bore",
            "Insert Code",
            "Holder Code",
            "Hand",
            "Live Mount",
        ]);
    }
    out
}

/// A tool's row of the table, as the machine keeps it.
fn row(tool: &CamTool, lathe: bool) -> Vec<String> {
    let value = serde_json::to_value(tool).unwrap_or(Value::Null);
    let empty = Map::new();
    let shape = value
        .get("shape")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let cutting = value
        .get("cutting")
        .and_then(Value::as_object)
        .unwrap_or(&empty);
    let number = |object: &Map<String, Value>, key: &str| {
        object
            .get(key)
            .and_then(Value::as_f64)
            .map(plain)
            .unwrap_or_default()
    };
    let angled = matches!(
        tool.shape,
        ToolKind::Chamfer { .. } | ToolKind::Engraver { .. } | ToolKind::Countersink { .. }
    );
    let mut out = vec![
        tool.number.to_string(),
        tool.name.clone(),
        tool.shape.words().to_owned(),
        plain(tool.diameter),
        tool.shank_diameter.map(plain).unwrap_or_default(),
        plain(tool.flute_length),
        plain(tool.length),
        tool.flutes.to_string(),
        number(shape, "corner_radius"),
        number(shape, "point_angle"),
        if angled {
            number(shape, "angle")
        } else {
            String::new()
        },
        number(shape, "tip_diameter"),
        tool.holder.clone().unwrap_or_default(),
        number(cutting, "spindle_rpm"),
        number(cutting, "feed"),
        number(cutting, "plunge_feed"),
    ];
    if lathe {
        let text = |object: Option<&Value>, key: &str| {
            object
                .and_then(|o| o.get(key))
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned()
        };
        let insert = value.get("insert");
        out.extend([
            number(shape, "nose_radius"),
            number(shape, "width"),
            if matches!(tool.shape, ToolKind::Threading { .. }) {
                number(shape, "angle")
            } else {
                String::new()
            },
            if shape.get("inside").and_then(Value::as_bool) == Some(true) {
                "yes".to_owned()
            } else {
                String::new()
            },
            text(insert, "insert"),
            text(insert, "holder"),
            text(insert, "hand"),
            text(Some(&value), "mount"),
        ]);
    }
    out
}

/// The tools as a table a spreadsheet reads: CSV (`separator` `,`, lines
/// ended by CR LF, fields with a comma, a quote or a line break quoted)
/// or tab-separated for the clipboard (`\t`, tabs and line breaks in a
/// field made spaces).
pub fn tools_table(machine: &CamMachine, numbers: Option<&[u32]>, separator: char) -> String {
    let lathe = machine.machine.lathe.is_some();
    let csv = separator != '\t';
    let line = |fields: Vec<String>| {
        fields
            .into_iter()
            .map(|field| {
                if !csv {
                    field.replace(['\t', '\n', '\r'], " ")
                } else if field.contains([separator, '"', '\n', '\r']) {
                    format!("\"{}\"", field.replace('"', "\"\""))
                } else {
                    field
                }
            })
            .collect::<Vec<_>>()
            .join(&separator.to_string())
    };
    let end = if csv { "\r\n" } else { "\n" };
    let mut text = line(headings(lathe).into_iter().map(str::to_owned).collect());
    text.push_str(end);
    for tool in chosen(machine, numbers) {
        text.push_str(&line(row(tool, lathe)));
        text.push_str(end);
    }
    text
}

#[cfg(test)]
#[path = "tool_files_tests.rs"]
mod tool_files_tests;
