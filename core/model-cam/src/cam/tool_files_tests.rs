// SPDX-License-Identifier: MIT
//! Tools placed on machines, read from and written to files (mitcad#2839).

#[allow(unused_imports)]
use crate::ops::*;

use serde_json::{Value, json};

use super::*;
use crate::cam::library::exported_machine_text;

fn machine(value: Value) -> CamMachine {
    serde_json::from_value(value).expect("a machine")
}

fn tool(number: u32, name: &str, shape: Value) -> CamTool {
    serde_json::from_value(json!({
        "number": number, "name": name, "shape": shape, "diameter": 6, "flute_length": 18, "length": 25
    }))
    .expect("a tool")
}

fn flat(number: u32, name: &str) -> CamTool {
    tool(number, name, json!({"kind": "flat"}))
}

/// A router with tools 1 and 2.
fn router() -> CamMachine {
    machine(json!({
        "id": "router",
        "machine": {
            "name": "Router", "controller": "grbl",
            "travel": {"min": [0, 0, -120], "max": [600, 400, 0]},
            "spindle": {"min_rpm": 8000, "max_rpm": 24000, "nose_diameter": 50, "nose_length": 80},
            "max_feed": 5000, "rapid_feed": 6000
        },
        "tools": {"tools": [
            {"number": 1, "name": "6 mm flat", "shape": {"kind": "flat"}, "diameter": 6,
             "flute_length": 18, "length": 25,
             "cutting": {"spindle_rpm": 18000, "feed": 1200, "plunge_feed": 300}},
            {"number": 2, "name": "Drill, 5 mm", "shape": {"kind": "drill", "point_angle": 118},
             "diameter": 5, "flute_length": 15, "length": 25, "holder": "ER11 \"short\""}
        ]}
    }))
}

/// An 8-station lathe, with live tools when `mills`.
fn lathe(mills: bool) -> CamMachine {
    machine(json!({
        "id": "lathe",
        "machine": {
            "name": "Lathe", "controller": "fanuc_turning",
            "travel": {"min": [-5, 0, -300], "max": [150, 0, 200]},
            "spindle": {"min_rpm": 50, "max_rpm": 3000, "nose_diameter": 0, "nose_length": 0},
            "max_feed": 5000, "rapid_feed": 20000,
            "lathe": {"turret_stations": 8, "axes": {"c": mills, "live_tools": mills}}
        },
        "tools": {"tools": [
            {"number": 1, "name": "Turning", "shape": {"kind": "turning", "nose_radius": 0.4},
             "diameter": 20, "flute_length": 3, "length": 30}
        ]}
    }))
}

fn numbers(machine: &CamMachine) -> Vec<u32> {
    machine.tools.tools.iter().map(|t| t.number).collect()
}

/// A free number is kept; a taken one becomes the next free one above it;
/// a number operations wait for is never given; tools of the file that
/// share a number each get their own.
#[test]
fn tools_keep_free_numbers_and_never_take_a_waited_for_one() {
    let mut target = router();
    let (placed, left_out) = place_tools(
        &mut target,
        vec![
            flat(5, "five"),
            flat(1, "one"),
            flat(1, "one again"),
            flat(3, "three"),
        ],
        &[3, 4],
    );
    assert!(left_out.is_empty(), "{left_out:?}");
    let moves: Vec<(u32, u32)> = placed.iter().map(|p| (p.from, p.to)).collect();
    // 5 is free; 1 is taken: 2 is too, 3 and 4 are waited for, 5 is the
    // first tool's now, so 6; the second 1 then 7; 3 is waited for: 6 and
    // 7 are taken, 8.
    assert_eq!(moves, [(5, 5), (1, 6), (1, 7), (3, 8)]);
    assert_eq!(numbers(&target), [1, 2, 5, 6, 7, 8]);
    assert!(target.check().is_ok());
}

/// The machine validates the cutter and the slot: a lathe tool is not put
/// on a milling machine, a milling tool not on a lathe without live tools,
/// a lathe's tools take its turret's stations, and a live tool's holder is
/// dropped on a milling machine.
#[test]
fn the_machine_validates_the_cutter_and_the_slot() {
    let mut mill = router();
    let turning = tool(3, "Turning", json!({"kind": "turning", "nose_radius": 0.4}));
    let mut live = flat(4, "Live mill");
    live.mount = Some(crate::cam::LiveMount::Radial);
    let (placed, left_out) = place_tools(&mut mill, vec![turning.clone(), live.clone()], &[]);
    assert_eq!(placed.len(), 1);
    assert_eq!(mill.tools.get(4).and_then(|t| t.mount), None);
    assert_eq!(left_out.len(), 1);
    assert_eq!(left_out[0].number, 3);
    assert_eq!(
        left_out[0].reason,
        "it is a lathe tool and this machine takes milling tools only"
    );

    let mut plain_lathe = lathe(false);
    let (placed, left_out) = place_tools(&mut plain_lathe, vec![flat(2, "Mill")], &[]);
    assert!(placed.is_empty());
    assert_eq!(
        left_out[0].reason,
        "it is a milling tool and this lathe has no live tools"
    );
    // A drill sits there in a static holder, on the spindle's axis.
    let mut drill = tool(5, "Drill", json!({"kind": "drill"}));
    drill.mount = Some(crate::cam::LiveMount::Axial);
    let (placed, left_out) = place_tools(&mut plain_lathe, vec![drill], &[]);
    assert!(left_out.is_empty(), "{left_out:?}");
    assert_eq!(placed[0].to, 5);
    let held = plain_lathe.tools.get(5).unwrap();
    assert_eq!(held.mount, None);
    assert!(crate::cam::tool_fits(held, &plain_lathe.machine).is_ok());

    // Station 20 is no station of an 8-station turret: the next free one.
    let mut turret = lathe(true);
    let mut far = turning.clone();
    far.number = 20;
    let (placed, _) = place_tools(&mut turret, vec![far, live], &[]);
    let moves: Vec<(u32, u32)> = placed.iter().map(|p| (p.from, p.to)).collect();
    assert_eq!(moves, [(20, 2), (4, 4)]);
    assert_eq!(
        turret.tools.get(4).and_then(|t| t.mount),
        Some(crate::cam::LiveMount::Radial)
    );

    // A full turret: no station is free.
    let mut full = lathe(false);
    let tools: Vec<CamTool> = (2..=9)
        .map(|n| tool(n, "T", json!({"kind": "turning", "nose_radius": 0.4})))
        .collect();
    let (placed, left_out) = place_tools(&mut full, tools, &[]);
    assert_eq!(placed.len(), 7);
    assert_eq!(left_out.len(), 1);
    assert_eq!(left_out[0].reason, "no turret station is free");
}

fn records() -> Value {
    json!({"version": 14, "data": [
        {"type": "flat end mill", "unit": "inches", "description": "1/4\" compression",
         "geometry": {"DC": 0.25, "LCF": 1, "LB": 1.5, "OAL": 2.5, "NOF": 2, "SFDM": 0.25},
         "holder": {"description": "ER32 collet"},
         "post-process": {"number": 1},
         "start-values": {"presets": [{"name": "Wood", "n": 16000.000000000002, "v_f": 140, "v_f_plunge": 80}]}},
        {"type": "bull nose end mill", "unit": "inches", "description": "cove nose",
         "geometry": {"DC": 0.25, "LCF": 1, "LB": 1.5, "NOF": 2, "RE": 0.0625},
         "post-process": {"number": 1}},
        {"type": "chamfer mill", "unit": "millimeters", "description": "V 90",
         "geometry": {"DC": 12, "LCF": 6, "LB": 30, "NOF": 2, "TA": 45, "tip-diameter": 0.2},
         "post-process": {"number": 0}},
        {"type": "tapered mill", "unit": "inches", "description": "1 degree taper",
         "geometry": {"DC": 0.0625, "TA": 1, "LCF": 0.5}},
        {"type": "holder", "description": "Set screw holder"},
        {"type": "turning general", "description": "CNMG insert"}
    ]})
}

/// A tool library's records read in millimetres, numbered as they number
/// them; what is not read is said in words.
#[test]
fn a_tool_library_reads_into_milling_tools_in_millimetres() {
    let file = read_tool_file(records().to_string().as_bytes(), "shop").unwrap();
    assert_eq!(file.kind, "library");
    assert_eq!(file.tools.len(), 4, "{:?}", file.tools);
    let flat = &file.tools[0];
    assert_eq!(flat.number, 1);
    assert_eq!(flat.shape, ToolKind::Flat);
    assert_eq!(flat.diameter, 6.35);
    assert_eq!(flat.flute_length, 25.4);
    assert_eq!(flat.length, 38.1);
    assert_eq!(flat.shank_diameter, None);
    assert_eq!(flat.holder.as_deref(), Some("ER32 collet"));
    let cutting = flat.cutting.unwrap();
    assert_eq!(cutting.spindle_rpm, 16000.0);
    assert_eq!(cutting.feed, 3556.0);
    assert_eq!(cutting.plunge_feed, 2032.0);
    assert_eq!(file.tools[1].number, 1);
    assert_eq!(
        file.tools[1].shape,
        ToolKind::Bull {
            corner_radius: 1.5875
        }
    );
    // No number: placed at the first free one.
    assert_eq!(file.tools[2].number, 0);
    assert_eq!(
        file.tools[2].shape,
        ToolKind::Chamfer {
            angle: 90.0,
            tip_diameter: 0.2
        }
    );
    // A tapered mill: the file's diameter is the tip's, MitCad's the top
    // of the flutes (1/16" + 2 × 1/2" × tan 1°).
    let tapered = &file.tools[3];
    assert_eq!(
        tapered.shape,
        ToolKind::Tapered {
            taper_angle: 1.0,
            tip: TaperTip::Flat,
            tip_diameter: 1.5875
        }
    );
    assert_eq!(tapered.diameter, 2.0309);
    let reasons: Vec<&str> = file.skipped.iter().map(|s| s.reason.as_str()).collect();
    assert_eq!(reasons.len(), 2);
    assert_eq!(reasons[0], "it is a holder, not a cutting tool");
    assert_eq!(
        reasons[1],
        "it is a lathe tool: add it to a lathe with Add Tool…"
    );

    // Onto the router (1 and 2 taken): 3, 4, 5 and 6.
    let mut target = router();
    let (placed, _) = place_tools(&mut target, file.tools, &[]);
    let moves: Vec<(u32, u32)> = placed.iter().map(|p| (p.from, p.to)).collect();
    assert_eq!(moves, [(1, 3), (1, 4), (0, 5), (0, 6)]);
}

/// Face, slot and lollipop mills, spot drills, taps, thread mills,
/// reamers and probes come in as their own kinds, never as end mills or
/// drills an operation would plunge; what MitCad cannot read is said.
#[test]
fn library_file_kinds_come_in_as_their_own_kinds() {
    let record = |kind: &str, geometry: Value| json!({"type": kind, "unit": "millimeters", "description": kind, "geometry": geometry});
    let library = json!({"version": 14, "data": [
        record("face mill", json!({"DC": 50, "LCF": 6, "LB": 40, "RE": 0.8})),
        record("slot mill", json!({"DC": 20, "LCF": 6, "LB": 40, "SFDM": 10})),
        record("lollipop mill", json!({"DC": 8, "LCF": 8, "LB": 40, "SFDM": 6})),
        record("spot drill", json!({"DC": 10, "LCF": 10, "LB": 40})),
        record("tap right hand", json!({"DC": 10, "LCF": 20, "LB": 40, "TP": 1.5})),
        record("tap left hand", json!({"DC": 10, "LCF": 20, "LB": 40, "TP": 1.5})),
        record("thread mill", json!({"DC": 8, "LCF": 12, "LB": 40, "TP": 1.25})),
        record("reamer", json!({"DC": 6, "LCF": 20, "LB": 40})),
        record("probe", json!({"DC": 4, "LCF": 30, "LB": 50})),
        record("tapered mill", json!({"DC": 2, "RE": 1, "TA": 2, "LCF": 15, "LB": 40})),
        record("tap right hand", json!({"DC": 10, "LCF": 20, "LB": 40})),
        record("counter bore", json!({"DC": 11, "LCF": 8, "LB": 40})),
        record("tapered mill", json!({"DC": 2, "RE": 0.5, "TA": 2, "LCF": 15})),
        record("tapered mill", json!({"DC": 2, "TA": 2}))
    ]});
    let file = read_tool_file(library.to_string().as_bytes(), "shop").unwrap();
    let kinds: Vec<&ToolKind> = file.tools.iter().map(|t| &t.shape).collect();
    assert_eq!(
        kinds,
        [
            &ToolKind::FaceMill { corner_radius: 0.8 },
            &ToolKind::SlotMill { corner_radius: 0.0 },
            &ToolKind::Lollipop,
            &ToolKind::SpotDrill { point_angle: 90.0 },
            &ToolKind::Tap {
                pitch: 1.5,
                left_hand: false,
                forming: false,
                tap_drill: None
            },
            &ToolKind::Tap {
                pitch: 1.5,
                left_hand: true,
                forming: false,
                tap_drill: None
            },
            &ToolKind::ThreadMill {
                angle: 60.0,
                pitch: Some(1.25),
                left_hand: false,
                tip_radius: None,
            },
            &ToolKind::Reamer,
            &ToolKind::Probe,
            &ToolKind::Tapered {
                taper_angle: 2.0,
                tip: TaperTip::Ball,
                tip_diameter: 2.0
            },
        ]
    );
    // A catalog's taper that would pass the shank ends there (mitcad#8012).
    let slim = json!({"version": 14, "data": [record(
        "tapered mill",
        json!({"DC": 2, "RE": 1, "TA": 10, "LCF": 15, "LB": 40, "SFDM": 6}),
    )]});
    let slim = read_tool_file(slim.to_string().as_bytes(), "shop").unwrap();
    assert_eq!(slim.skipped.len(), 0, "{:?}", slim.skipped[0].reason);
    assert_eq!(slim.tools[0].diameter, 6.0);
    assert_eq!(slim.tools[0].shank_diameter, Some(6.0));
    // The record of a thread mill does not say its hand: told, as the
    // spindle would turn the wrong way for a left-hand one.
    let told: Vec<&str> = file.to_check.iter().map(|t| t.name.as_str()).collect();
    assert_eq!(told, ["thread mill"]);
    assert!(file.to_check[0].reason.contains("tick Left Hand"));
    // None of the face, slot or lollipop mills is cut with yet.
    for t in &file.tools[..3] {
        let mut t = t.clone();
        t.number = 1;
        assert!(t.engine().is_err(), "{:?}", t.shape);
    }
    let reasons: Vec<&str> = file.skipped.iter().map(|s| s.reason.as_str()).collect();
    assert_eq!(
        reasons,
        [
            "it is a tap without its pitch",
            "it is a counterbore, and its pilot's size is not in the file: add it with Add Tool…",
            "it is a tapered mill with a corner radius, which MitCad does not have",
            "it is a tapered mill without its flute length",
        ]
    );
}

/// A `.tools` file is a zip holding the records.
#[test]
fn a_tools_archive_holds_the_records() {
    let bytes = records().to_string().into_bytes();
    let zip = mitcad_zip::stored_zip(&[("tools.json", bytes.as_slice())]);
    let file = read_tool_file(&zip, "shop").unwrap();
    assert_eq!(file.tools.len(), 4);
    assert_eq!(
        read_tool_file(b"{}", "x").unwrap_err(),
        "The file is neither a tools file, a machine file nor a tool library."
    );
    assert_eq!(
        read_tool_file(b"PK not a zip", "x").unwrap_err(),
        "The .tools file is damaged: it cannot be opened."
    );
}

/// A tools file and a machine file read back as they were written.
#[test]
fn tools_and_machine_files_round_trip() {
    let router = router();
    let text = tools_text(&router, Some(&[2, 1]));
    let file = read_tool_file(text.as_bytes(), "router-tools").unwrap();
    assert_eq!(file.kind, "tools");
    let read: Vec<u32> = file.tools.iter().map(|t| t.number).collect();
    assert_eq!(read, [2, 1]);
    assert_eq!(file.tools[0], router.tools.tools[1]);
    assert_eq!(file.tools[1], router.tools.tools[0]);

    let exported = exported_machine_text(&router, 3);
    let file = read_tool_file(exported.as_bytes(), "other-name").unwrap();
    assert_eq!(file.kind, "machine");
    let machine = file.machine.unwrap();
    assert_eq!(machine.id, "router");
    assert_eq!(machine.machine, router.machine);
    assert_eq!(machine.tools, router.tools);

    // A broken tool in a tools file is left out with the reason.
    let broken = json!({"format": TOOLS_FORMAT, "version": 1, "tools": [
        {"number": 4, "name": "No flutes", "shape": {"kind": "flat"}, "diameter": 6,
         "flute_length": 0, "length": 25},
        {"number": 5, "name": "Odd"}
    ]});
    let file = read_tool_file(broken.to_string().as_bytes(), "x").unwrap();
    assert!(file.tools.is_empty());
    assert_eq!(
        file.skipped[0].reason,
        "Tool 4 needs a flute length above zero."
    );
    assert_eq!(file.skipped[1].reason, "it is not a tool MitCad reads");
}

/// The table a spreadsheet reads: the values and units the machine keeps,
/// a field with a comma or a quote quoted; the clipboard's tabs.
#[test]
fn the_spreadsheet_has_the_tools_values_and_units() {
    let router = router();
    let csv = tools_table(&router, None, ',');
    let lines: Vec<&str> = csv.split("\r\n").collect();
    assert_eq!(
        lines[0],
        "Number,Name,Shape,Diameter (mm),Shank Diameter (mm),Flute Length (mm),Stick-Out (mm),\
         Flutes,Corner Radius (mm),Point Angle (deg),Angle (deg),Tip Diameter (mm),Holder,\
         Spindle Speed (rpm),Feed (mm/min),Plunge Feed (mm/min)"
    );
    assert_eq!(
        lines[1],
        "1,6 mm flat,flat end mill,6,,18,25,2,,,,,,18000,1200,300"
    );
    assert_eq!(
        lines[2],
        "2,\"Drill, 5 mm\",drill,5,,15,25,2,,118,,,\"ER11 \"\"short\"\"\",,,"
    );
    assert_eq!(lines.len(), 4);
    let tsv = tools_table(&router, Some(&[2]), '\t');
    assert_eq!(
        tsv.lines().nth(1),
        Some("2\tDrill, 5 mm\tdrill\t5\t\t15\t25\t2\t\t118\t\t\tER11 \"short\"\t\t\t")
    );

    let lathe = lathe(false);
    let csv = tools_table(&lathe, None, ',');
    assert!(
        csv.starts_with("Station,Name,Kind,Holder Size (mm),"),
        "{csv}"
    );
    assert!(
        csv.contains("1,Turning,turning tool,20,,3,30,2,,,,,,,,,0.4,,,,,,,\r\n"),
        "{csv}"
    );
}
