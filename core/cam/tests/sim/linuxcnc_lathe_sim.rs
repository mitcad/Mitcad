// SPDX-License-Identifier: MIT
//! The LinuxCNC turning post's programs (mitcad#2425) run through
//! LinuxCNC's own interpreter before they ship, as the milling posts' run
//! through grbl and grblHAL (`controller_sim.rs`, docs/cam.md, "Simulation
//! and checks").
//!
//! - `linuxcnc_sim`: LinuxCNC's stand-alone interpreter `rs274`
//!   (`MITCAD_LINUXCNC_SIM`; built from LinuxCNC's source, its rs274ngc
//!   interpreter with the canon layer of `src/emc/sai`), which prints each
//!   canonical machining call a block makes: a line per call, `<count>
//!   N<sequence number or .....> CALL(arguments)`. It runs in batch mode
//!   (`-g`), stops at the first error (`-n 2`, exit status 1), with an INI
//!   that makes the machine a millimetre one, a tool table (a tool per
//!   turret station and per offset number, each with X and Z offsets of
//!   its own) and a parameter file, all in the test's scratch folder (HOME
//!   and TMPDIR too, where it keeps its tool table's shared copy).
//!
//! A shaft is posted (facing, roughing outside and in the bore longhand,
//! finishing with a fillet's arcs, a relief groove, a thread in G33
//! passes, parting off, six tools, one on an offset number of its own), in
//! millimetres, and in inches with line numbers, canned cycles asked for
//! and a remapped M6 (no G43). Checked against the program: every block
//! accepted; the units, the ZX plane and path blending within the arc
//! tolerance; each motion (rapid, feed, arc, spindle-synchronised feed) of
//! the program's toolpaths and the tool change position's rapids in
//! order, its end in X as a radius (diameter mode) and Z, an arc's centre
//! and sense, a thread's K; at each cut the feeds per revolution and the
//! operation's feed, the spindle turning in its sense at its constant
//! surface speed with its limit or at its constant speed (always for a
//! thread), its coolant; each tool change's tool, and with G43 the tool
//! table's offsets of that tool or of its offset number; at the end, after
//! parting off at a constant surface speed, the spindle stopped and the
//! program's own G97 (the constant speed mode, the G97 block's call with
//! line numbers) before the program end (mitcad#2803). The interpreter
//! is a GPL program run apart, never linked; the test is ignored in
//! `core.cam` and run by the ctest `core.cam_linuxcnc_sim`, which prints
//! "simulator: skipped" (and is reported as skipped) without the variable.
//!
//! Resolution: X has three decimals of a diameter in millimetres, four in
//! inches; the interpreter prints four decimals in the program's units
//! (lengths and feeds; the inch feed, written with six, comes back within
//! 0.00005 in/rev).
//! The comparisons allow these, nothing more.
//!
//! A remapped T word (mitcad#2804): the shaft posted for a lathe whose T
//! is remapped to load the tool and apply its geometry and wear offsets,
//! in either order of the T word's two numbers, runs on an INI with that
//! remap (`REMAP = T prolog=… ngc=toolchange`, a Python prolog handing the
//! T number to the remap's own G-code, both written by the test) and a
//! tool table with a geometry entry per station and a wear row (10000 +
//! the offset number) per offset number, all different. Each tool change
//! must load the station's tool with the station's geometry and the
//! offset number's wear added once (the threading tool's station and
//! offset number differ); the T word is the whole change, with no M6
//! after it. The same run in the order of LinuxCNC's own
//! `lathe-fanucy` sample configuration, on that sample's own files where
//! the interpreter's installation has them ("lathe-fanucy sample:
//! skipped" otherwise); and a program of one order run on the other
//! order's remap loads another tool, so the check tells them apart.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use mitcad_cam::turning::ops::{self, GrooveOp, PartOp, ThreadOp};
use mitcad_cam::turning::{
    FaceOp, FinishOp, LinuxCncTurning, PV, PXZ, RoughOp, TurnMove, TurnPart, TurnSide, TurnSpindle,
    TurningProgram, TurningProgramOp, TurningTool, TurningToolKind, face, finish, groove, part_off,
    rough, tap, thread, turning_post,
};
use mitcad_cam::turning::{MillTurn, TapOp, check_program_as};
// A remapped T word (mitcad#2804).
use mitcad_cam::turning::{LinuxCncTurningRemappedT, TRemap, TurningPost};
use mitcad_cam::{Coolant, PostSettings, SpindleDirection, Units};

/// The simulator's path from its variable, or `None` (with the skip
/// message ctest looks for) when it is not set.
fn simulator() -> Option<PathBuf> {
    let var = "MITCAD_LINUXCNC_SIM";
    match std::env::var_os(var) {
        Some(p) if !p.is_empty() => {
            let p = PathBuf::from(p);
            assert!(p.is_file(), "{var} names no file: {}", p.display());
            Some(p)
        }
        _ => {
            println!("{var} is not set: the controller simulator: skipped");
            None
        }
    }
}

fn scratch(name: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_TARGET_TMPDIR"))
        .join("controller-sim")
        .join("linuxcnc")
        .join(name);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

// ---------------------------------------------------------------------------
// The program.

fn tool(
    number: u32,
    offset: u32,
    name: &str,
    kind: TurningToolKind,
    nose: f64,
    depth: f64,
) -> TurningTool {
    TurningTool {
        number,
        offset,
        name: name.into(),
        kind,
        nose_radius: nose,
        max_depth: depth,
        back_angle: None,
    }
}

fn op(
    name: &str,
    tool: &TurningTool,
    spindle: TurnSpindle,
    coolant: Coolant,
    path: mitcad_cam::TurnPath,
) -> TurningProgramOp {
    TurningProgramOp {
        name: name.into(),
        tool: tool.clone(),
        spindle,
        direction: SpindleDirection::Cw,
        coolant,
        path,
        live: None,
        sub: false,
    }
}

fn css(surface_speed: f64, max_rpm: f64) -> TurnSpindle {
    TurnSpindle::Css {
        surface_speed,
        max_rpm,
    }
}

/// A shaft from a 40 mm bar with 1 mm to face: a chamfer, the 20 mm
/// thread diameter with a 17 mm relief groove behind it, a 28 mm shoulder,
/// 30 mm ending in a 1 mm fillet against a 35 mm shoulder; a 12 mm bore 20
/// deep with a chamfer at its mouth in a tube of 8 mm bore.
fn shaft() -> TurnPart {
    let fillet = (-std::f64::consts::FRAC_PI_8).tan();
    TurnPart {
        outside: vec![
            PV::new(0.0, 0.0),
            PV::new(9.0, 0.0),
            PV::new(10.0, -1.0),
            PV::new(10.0, -14.0),
            PV::new(8.5, -14.0),
            PV::new(8.5, -17.0),
            PV::new(10.0, -17.0),
            PV::new(10.0, -20.0),
            PV::new(14.0, -20.0),
            PV::new(15.0, -21.0),
            PV::arc(15.0, -34.0, fillet),
            PV::new(16.0, -35.0),
            PV::new(17.5, -35.0),
            PV::new(17.5, -50.0),
        ],
        inside: vec![
            PV::new(7.0, 0.0),
            PV::new(6.0, -1.0),
            PV::new(6.0, -20.0),
            PV::new(4.0, -20.0),
            PV::new(4.0, -50.0),
        ],
        stock_radius: 20.0,
        stock_inner_radius: 4.0,
        stock_face: 1.0,
    }
}

/// The threading tool's offset number, a tool table entry of its own.
const THREAD_OFFSET: u32 = 15;

fn shaft_program() -> TurningProgram {
    let part = shaft();
    let rougher = tool(1, 0, "Roughing", TurningToolKind::Turning, 0.4, 4.0);
    let finisher = tool(2, 0, "Finishing", TurningToolKind::Turning, 0.4, 4.0);
    let bar = tool(
        3,
        0,
        "Boring bar",
        TurningToolKind::Boring { bar_diameter: 6.0 },
        0.4,
        2.0,
    );
    let grooving = tool(
        4,
        0,
        "Grooving 2 mm",
        TurningToolKind::Grooving {
            width: 2.0,
            inside: false,
        },
        0.1,
        3.0,
    );
    let threading = tool(
        5,
        THREAD_OFFSET,
        "Thread 60",
        TurningToolKind::Threading {
            angle: 60.0,
            inside: false,
        },
        0.0,
        2.0,
    );
    let parting = tool(
        6,
        0,
        "Parting 3 mm",
        TurningToolKind::Parting { width: 3.0 },
        0.0,
        22.0,
    );
    let rough_op = |side| RoughOp {
        side,
        depth: 1.5,
        retract: 0.5,
        allowance_x: 0.2,
        allowance_z: 0.1,
        clearance: 1.0,
        feed: 0.25,
        plunge: 0.0,
    };
    let finish_op = |side| FinishOp {
        side,
        clearance: 1.0,
        feed: 0.1,
        plunge: 0.0,
        roughed: false,
    };
    let flood = Coolant::Flood;
    let mut program = TurningProgram::new("Shaft", [100.0, 150.0]);
    program.operations = vec![
        op(
            "Face",
            &rougher,
            css(200.0, 3000.0),
            flood,
            face(
                &part,
                &FaceOp {
                    step: 2.0,
                    clearance: 2.0,
                    feed: 0.2,
                },
                &rougher,
            )
            .unwrap(),
        ),
        op(
            "Rough outside",
            &rougher,
            css(200.0, 3000.0),
            flood,
            rough(&part, &rough_op(TurnSide::Outside), &rougher).unwrap(),
        ),
        op(
            "Rough bore",
            &bar,
            css(150.0, 2500.0),
            Coolant::Mist,
            rough(&part, &rough_op(TurnSide::Inside), &bar).unwrap(),
        ),
        op(
            "Finish outside",
            &finisher,
            css(250.0, 3500.0),
            flood,
            finish(&part, &finish_op(TurnSide::Outside), &finisher).unwrap(),
        ),
        op(
            "Finish bore",
            &bar,
            css(150.0, 2500.0),
            flood,
            finish(&part, &finish_op(TurnSide::Inside), &bar).unwrap(),
        ),
        op(
            "Relief groove",
            &grooving,
            css(100.0, 1500.0),
            flood,
            groove(
                &part,
                &GrooveOp {
                    side: TurnSide::Outside,
                    z_from: -14.0,
                    z_to: -17.0,
                    peck: 0.0,
                    clearance: 1.0,
                    feed: 0.05,
                },
                &grooving,
            )
            .unwrap(),
        ),
        op(
            "Thread M20",
            &threading,
            TurnSpindle::Rpm { rpm: 600.0 },
            flood,
            thread(
                &ThreadOp {
                    side: TurnSide::Outside,
                    crest: 10.0,
                    z_start: -1.0,
                    z_end: -13.0,
                    lead: 1.5,
                    height: ops::external_thread_height(1.5),
                    first_depth: 0.35,
                    min_depth: 0.05,
                    finish_allowance: 0.05,
                    spring_passes: 1,
                    run_in: 3.0,
                    clearance: 1.0,
                    crest_end: None,
                },
                &threading,
            )
            .unwrap(),
        ),
        op(
            "Part off",
            &parting,
            css(80.0, 1200.0),
            flood,
            part_off(
                &part,
                &PartOp {
                    z: None,
                    to_x: 0.0,
                    peck: 2.0,
                    clearance: 2.0,
                    feed: 0.05,
                },
                &parting,
            )
            .unwrap(),
        ),
    ];
    program
}

/// A tool table entry's X and Z offsets (mm), different for each.
fn table_offset(number: u32) -> [f64; 2] {
    [
        0.5 + 0.25 * f64::from(number),
        -1.0 - 0.5 * f64::from(number),
    ]
}

/// A wear row's X and Z offsets (mm), small, different for each offset
/// number and from every geometry entry.
fn wear_offset(number: u32) -> [f64; 2] {
    [0.01 * f64::from(number), -0.005 * f64::from(number)]
}

// ---------------------------------------------------------------------------
// The lathe's configuration: stock, or a remapped T word (mitcad#2804).

/// The remap's Python prolog: hands the T word's number to the remap's
/// G-code as `#<t_word>`.
const REMAP_PY: &str = "\
from interpreter import INTERP_OK, INTERP_ERROR


def t_number(self, **words):
    block = self.blocks[self.remap_level]
    if not block.t_flag:
        self.set_errormsg(\"T needs a number\")
        return INTERP_ERROR
    self.params[\"t_word\"] = block.t_number
    return INTERP_OK
";

/// The remap's G-code for an order of the T word: the station and the wear
/// row (10000 + the offset number, none for a bare station below 100), the
/// tool loaded, its geometry offset and the wear row added (G43.2).
fn toolchange_ngc(order: TRemap) -> String {
    let split = match order {
        TRemap::StationOffset => {
            "\
o100 if [#<t_word> GE 100]
  #<station> = FIX[#<t_word> / 100]
  #<wear> = [10000 + [#<t_word> MOD 100]]
o100 else
  #<station> = #<t_word>
  #<wear> = 10000
o100 endif
"
        }
        TRemap::OffsetStation => {
            "\
#<station> = [#<t_word> MOD 100]
#<wear> = [10000 + FIX[#<t_word> / 100]]
"
        }
    };
    format!(
        "o<toolchange> sub\n{split}M6 T#<station>\nG43 H#<station>\n\
         o101 if [#<wear> GT 10000]\n  G43.2 H#<wear>\no101 endif\n\
         o<toolchange> endsub [0]\n"
    )
}

/// LinuxCNC's own `lathe-fanucy` sample configuration (its remap's G-code
/// and Python) and the Python glue it uses, where the interpreter's
/// installation has them: a package's (`<prefix>/bin/rs274`) or a source
/// tree's run in place (`<tree>/bin/rs274`).
fn upstream_sample(sim: &Path) -> Option<(PathBuf, PathBuf)> {
    let prefix = sim.parent()?.parent()?;
    let layouts = [
        (
            prefix.join("share/doc/linuxcnc/examples/sample-configs/sim/axis/lathe-fanucy"),
            prefix.join("share/linuxcnc/ncfiles/remap_lib/python-stdglue"),
        ),
        (
            prefix.join("configs/sim/axis/lathe-fanucy"),
            prefix.join("nc_files/remap_lib/python-stdglue"),
        ),
    ];
    layouts.into_iter().find(|(sample, glue)| {
        ["toolchange.ngc", "remap.py", "toplevel.py"]
            .iter()
            .all(|f| sample.join(f).is_file())
            && glue.join("stdglue.py").is_file()
    })
}

/// The lathe's LinuxCNC configuration a program runs on.
#[derive(Clone, Debug)]
enum Config {
    /// LinuxCNC as it comes: T selects, M6 changes, G43 applies.
    Stock,
    /// The T word remapped in an order, by the test's own remap.
    Remap(TRemap),
    /// LinuxCNC's `lathe-fanucy` sample's own remap (its folder and the
    /// Python glue's).
    Sample(PathBuf, PathBuf),
}

impl Config {
    /// The order of the T word the configuration reads, if remapped.
    fn order(&self) -> Option<TRemap> {
        match self {
            Config::Stock => None,
            Config::Remap(order) => Some(*order),
            Config::Sample(..) => Some(TRemap::OffsetStation),
        }
    }

    /// The dialect that writes for it.
    fn dialect(&self) -> Box<dyn TurningPost> {
        match self.order() {
            None => Box::new(LinuxCncTurning),
            Some(order) => Box::new(LinuxCncTurningRemappedT(order)),
        }
    }

    /// The tool table: an entry per station and per offset number, and
    /// with a remap a wear row per offset number.
    fn table(&self, program: &TurningProgram) -> String {
        let mut table = tool_table(program);
        if self.order().is_some() {
            let mut rows: Vec<u32> = program
                .operations
                .iter()
                .map(|o| 10000 + o.tool.offset_number())
                .collect();
            rows.sort_unstable();
            rows.dedup();
            for n in rows {
                let [x, z] = wear_offset(n - 10000);
                table.push_str(&format!("T{n} P{n} X{x:.4} Z{z:.4} D0.8 Q3 ;wear {n}\n"));
            }
        }
        table
    }

    /// The INI's lines for the remap after `[RS274NGC]`'s parameter file,
    /// its files written into `dir`.
    fn ini_lines(&self, dir: &Path) -> String {
        let (code, python, glue) = match self {
            Config::Stock => return String::new(),
            Config::Remap(order) => {
                std::fs::write(dir.join("toolchange.ngc"), toolchange_ngc(*order)).unwrap();
                std::fs::write(dir.join("remap.py"), REMAP_PY).unwrap();
                std::fs::write(dir.join("toplevel.py"), "import remap\n").unwrap();
                (dir.to_path_buf(), dir.to_path_buf(), None)
            }
            Config::Sample(sample, glue) => (sample.clone(), sample.clone(), Some(glue.clone())),
        };
        let prolog = if glue.is_some() {
            "get_T_number"
        } else {
            "t_number"
        };
        let mut lines = format!(
            "SUBROUTINE_PATH = {}\nREMAP = T prolog={prolog} ngc=toolchange\n\
             [PYTHON]\nPATH_PREPEND = {}\nTOPLEVEL = {}\nLOG_LEVEL = 0\n",
            code.display(),
            python.display(),
            python.join("toplevel.py").display()
        );
        if let Some(glue) = glue {
            lines.push_str(&format!("PATH_APPEND = {}\n", glue.display()));
        }
        lines
    }

    /// The offsets in force after a change to `tool` (mm): with a remap
    /// the station's geometry and its offset number's wear row added once;
    /// stock with G43 the table's offsets of its offset number, none
    /// without (a remapped M6).
    fn offsets(&self, tool: &TurningTool, with_offset: bool) -> Option<[f64; 2]> {
        if self.order().is_some() {
            let [gx, gz] = table_offset(tool.number);
            let [wx, wz] = wear_offset(tool.offset_number());
            Some([gx + wx, gz + wz])
        } else {
            with_offset.then(|| table_offset(tool.offset_number()))
        }
    }
}

/// The tool table: an entry per turret station and per offset number.
fn tool_table(program: &TurningProgram) -> String {
    let mut numbers: Vec<u32> = Vec::new();
    for o in &program.operations {
        for n in [o.tool.number, o.tool.offset_number()] {
            if !numbers.contains(&n) {
                numbers.push(n);
            }
        }
    }
    numbers.sort_unstable();
    numbers
        .iter()
        .map(|&n| {
            let [x, z] = table_offset(n);
            format!("T{n} P{n} X{x:.4} Z{z:.4} D0.8 Q3 ;station {n}\n")
        })
        .collect()
}

// ---------------------------------------------------------------------------
// The interpreter's run and its calls.

/// One canonical call: its name and its arguments, the numbers among
/// them parsed (the rest, as `CANON_PLANE_XZ`, as text), and the line
/// number of the block that made it (none without one: `N.....`).
#[derive(Debug)]
pub(crate) struct Call {
    pub(crate) name: String,
    pub(crate) args: Vec<String>,
    block: Option<u32>,
}

impl Call {
    pub(crate) fn num(&self, i: usize) -> f64 {
        self.args
            .get(i)
            .and_then(|a| a.parse::<f64>().ok())
            .unwrap_or_else(|| panic!("{} has no number {i}: {:?}", self.name, self.args))
    }
}

/// Runs the interpreter on `text` and gives its calls; fails when the
/// interpreter refuses the program.
fn interpret(sim: &Path, name: &str, text: &str, table: &str, config: &Config) -> Vec<Call> {
    run_interpreter_on(sim, name, text, table, "", config).unwrap_or_else(|e| panic!("{e}"))
}

/// Runs the interpreter on `text`: its calls, or what it said when it
/// stopped (a block it refuses: exit status 1) with its calls up to there.
pub(crate) fn run_interpreter(
    sim: &Path,
    name: &str,
    text: &str,
    table: &str,
) -> Result<Vec<Call>, String> {
    run_interpreter_with(sim, name, text, table, "")
}

/// [`run_interpreter`] with `parameters` in the parameter file (lines of
/// `<number> <value>` in increasing order, as rs274 reads them; the
/// parameters it does not name 0).
fn run_interpreter_with(
    sim: &Path,
    name: &str,
    text: &str,
    table: &str,
    parameters: &str,
) -> Result<Vec<Call>, String> {
    run_interpreter_on(sim, name, text, table, parameters, &Config::Stock)
}

/// [`run_interpreter_with`] on the lathe's configuration `config` (a
/// remapped T word, mitcad#2804).
fn run_interpreter_on(
    sim: &Path,
    name: &str,
    text: &str,
    table: &str,
    parameters: &str,
    config: &Config,
) -> Result<Vec<Call>, String> {
    let dir = scratch(name);
    let program = dir.join("program.ngc");
    let out = dir.join("canon.txt");
    let ini = dir.join("lathe.ini");
    let tbl = dir.join("tool.tbl");
    let var = dir.join("lathe.var");
    std::fs::write(&program, text).unwrap();
    std::fs::write(&tbl, table).unwrap();
    // The parameter file, empty but for `parameters` (every other
    // parameter 0, the work offsets too): rs274 reads it at the start and,
    // when it saves the parameters at the end, links the old file to its
    // backup first, which says "link (updating variable file): No such
    // file or directory" when there is none (mitcad#2425).
    std::fs::write(&var, parameters).unwrap();
    // The interpreter is given the parameter file by its name in the
    // scratch folder, where it runs: it keeps the name in 100 characters
    // and quietly cuts a longer path short, then finds no file there and
    // takes every parameter as 0 (mitcad#2765: the G30 position was lost
    // under a check worktree's longer build path).
    const VAR: &str = "lathe.var";
    std::fs::write(
        &ini,
        format!(
            "[EMC]\nMACHINE = MitCad lathe test\n[TRAJ]\nLINEAR_UNITS = mm\n[RS274NGC]\nPARAMETER_FILE = {VAR}\n{}",
            config.ini_lines(&dir)
        ),
    )
    .unwrap();
    let _ = std::fs::write(&out, "");
    let run = Command::new(sim)
        .arg("-g")
        .args(["-n", "2"])
        .arg("-i")
        .arg(&ini)
        .arg("-t")
        .arg(&tbl)
        .arg("-v")
        .arg(VAR)
        .arg(&program)
        .arg(&out)
        .current_dir(&dir)
        .env("HOME", &dir)
        .env("TMPDIR", &dir)
        // A remap's Python writes no compiled files beside its sources.
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdin(Stdio::null())
        .output()
        .expect("the interpreter runs");
    let stderr = String::from_utf8_lossy(&run.stderr);
    let canon = std::fs::read_to_string(&out).unwrap_or_default();
    if !run.status.success() {
        return Err(format!(
            "{name}: the interpreter stopped ({}):\n{stderr}\nits calls up to there:\n{canon}",
            run.status
        ));
    }
    let calls: Vec<Call> = canon
        .lines()
        .filter_map(|l| {
            // `<count> N<…> CALL(arguments)`.
            let mut parts = l.split_whitespace();
            parts.next()?;
            let block = parts
                .next()?
                .strip_prefix('N')
                .and_then(|n| n.parse::<u32>().ok());
            let call: Vec<&str> = parts.collect();
            let call = call.join(" ");
            let open = call.find('(')?;
            let close = call.rfind(')')?;
            let args = call[open + 1..close]
                .split([',', ' '])
                .filter(|a| !a.is_empty())
                .map(str::to_owned)
                .collect();
            Some(Call {
                name: call[..open].to_owned(),
                args,
                block,
            })
        })
        .collect();
    if calls.is_empty() {
        return Err(format!("{name}: no calls:\n{stderr}"));
    }
    if let Some(e) = calls.iter().find(|c| c.name == "CANON_ERROR") {
        return Err(format!("{name}: {e:?}"));
    }
    Ok(calls)
}

/// A motion the interpreter made, with the machine's state at it (lengths
/// in millimetres, X a radius).
#[derive(Debug)]
struct Motion {
    kind: Kind,
    to: PXZ,
    /// Feeds per revolution, and the feed.
    per_rev: bool,
    feed: f64,
    /// The spindle: turning clockwise (`Some(true)`), counter-clockwise,
    /// or stopped; its mode's limit (none: a constant speed) and speed.
    spindle: Option<bool>,
    css_limit: Option<f64>,
    speed: f64,
    flood: bool,
    mist: bool,
    tool: Option<u32>,
    /// In the ZX plane, and the path blending's tolerance (continuous
    /// mode), in the program's units.
    xz: bool,
    blend: Option<f64>,
}

#[derive(Debug, PartialEq)]
enum Kind {
    Rapid,
    Feed,
    /// The centre and whether it runs clockwise as drawn (Z right, X up).
    Arc {
        center: PXZ,
        cw: bool,
    },
    /// A spindle-synchronised feed: the distance along it per revolution.
    Synced {
        per_rev: f64,
    },
}

/// What the run did: its motions, its tool changes (the tool, and the
/// offsets G43 applied before the next motion), whether the program ended.
struct Run {
    motions: Vec<Motion>,
    changes: Vec<(u32, Option<[f64; 2]>)>,
    ended: bool,
}

fn replay(calls: &[Call], inches: bool) -> Run {
    let unit = if inches { 25.4 } else { 1.0 };
    let mut run = Run {
        motions: Vec::new(),
        changes: Vec::new(),
        ended: false,
    };
    let mut per_rev = false;
    let mut feed = 0.0;
    let mut spindle: Option<bool> = None;
    let mut css_limit: Option<f64> = None;
    let mut speed = 0.0;
    let mut flood = false;
    let mut mist = false;
    let mut selected: Option<u32> = None;
    let mut tool: Option<u32> = None;
    let mut synced: Option<f64> = None;
    let mut units_seen = false;
    let mut changing = false;
    let mut xz = false;
    let mut blend: Option<f64> = None;
    for c in calls {
        let motion = move |kind: Kind, to: PXZ| Motion {
            kind,
            to,
            per_rev,
            feed: feed * unit,
            spindle,
            css_limit,
            speed,
            flood,
            mist,
            tool,
            xz,
            blend,
        };
        match c.name.as_str() {
            "USE_LENGTH_UNITS" => {
                let want = if inches {
                    "CANON_UNITS_INCHES"
                } else {
                    "CANON_UNITS_MM"
                };
                units_seen = c.args.first().map(String::as_str) == Some(want);
            }
            "SELECT_PLANE" => xz = c.args.first().map(String::as_str) == Some("CANON_PLANE_XZ"),
            "SET_MOTION_CONTROL_MODE" => {
                blend = (c.args.first().map(String::as_str) == Some("CANON_CONTINUOUS"))
                    .then(|| c.num(1));
            }
            "SET_FEED_MODE" => per_rev = c.num(1) == 1.0,
            "SET_FEED_RATE" => feed = c.num(0),
            "SET_SPINDLE_MODE" => {
                let limit = c.num(1);
                css_limit = (limit > 0.0).then_some(limit);
            }
            "SET_SPINDLE_SPEED" => speed = c.num(1),
            "START_SPINDLE_CLOCKWISE" => spindle = Some(true),
            "START_SPINDLE_COUNTERCLOCKWISE" => spindle = Some(false),
            "STOP_SPINDLE_TURNING" => spindle = None,
            "FLOOD_ON" => flood = true,
            "FLOOD_OFF" => flood = false,
            "MIST_ON" => mist = true,
            "MIST_OFF" => mist = false,
            "SELECT_TOOL" => selected = Some(c.num(0) as u32),
            // Every change counts, a remapped T word's too (mitcad#2804,
            // GitHub mitcad/Mitcad#949): the T word is the whole change, so
            // a second change after the remap's own (an M6 in the block)
            // shows as one change too many against the program's tools.
            "CHANGE_TOOL" => {
                tool = selected;
                run.changes.push((selected.expect("T before M6"), None));
                changing = true;
            }
            "USE_TOOL_LENGTH_OFFSET" => {
                // `x y z, a b c, u v w` between a change and the next
                // motion: G43's offsets.
                if changing && let Some(last) = run.changes.last_mut() {
                    last.1 = Some([c.num(0) * unit, c.num(2) * unit]);
                }
            }
            "START_SPEED_FEED_SYNC" => synced = Some(c.num(0) * unit),
            "STOP_SPEED_FEED_SYNCH" => synced = None,
            "STRAIGHT_TRAVERSE" => {
                assert!(units_seen, "a motion before the program's units: {c:?}");
                let m = motion(Kind::Rapid, [c.num(0) * unit, c.num(2) * unit]);
                run.motions.push(m);
                changing = false;
            }
            "STRAIGHT_FEED" => {
                assert!(units_seen, "a motion before the program's units: {c:?}");
                let kind = match synced {
                    Some(k) => Kind::Synced { per_rev: k },
                    None => Kind::Feed,
                };
                let m = motion(kind, [c.num(0) * unit, c.num(2) * unit]);
                run.motions.push(m);
                changing = false;
            }
            "ARC_FEED" => {
                // In the ZX plane: Z first, X second; the rotation's sign
                // counter-clockwise from Z towards X.
                assert!(xz, "an arc outside the ZX plane: {c:?}");
                let m = motion(
                    Kind::Arc {
                        center: [c.num(3) * unit, c.num(2) * unit],
                        cw: c.num(4) < 0.0,
                    },
                    [c.num(1) * unit, c.num(0) * unit],
                );
                run.motions.push(m);
                changing = false;
            }
            "PROGRAM_END" => run.ended = true,
            _ => {}
        }
    }
    run
}

/// The program's moves as the interpreter must make them: the change
/// position's rapid before each tool change and at the end, every move of
/// the toolpaths but those that move nothing at the program's digits (the
/// post writes the change rapid and the first move after a change always),
/// each with its operation's index (none for the change rapids).
fn wanted(program: &TurningProgram, inches: bool) -> Vec<(Option<usize>, TurnMove)> {
    let change = TurnMove::Rapid {
        to: program.change_position,
    };
    // A place as the program writes it: the diameter and Z in its units
    // and digits.
    let written = |p: PXZ| -> (i64, i64) {
        let (unit, digits) = if inches { (25.4, 1e4) } else { (1.0, 1e3) };
        (
            (2.0 * p[0] / unit * digits).round() as i64,
            (p[1] / unit * digits).round() as i64,
        )
    };
    let mut out: Vec<(Option<usize>, TurnMove)> = Vec::new();
    let mut at: Option<(i64, i64)> = None;
    let mut push = |o: Option<usize>, m: TurnMove, at: &mut Option<(i64, i64)>| {
        let to = written(m.to());
        if *at == Some(to) {
            return;
        }
        *at = Some(to);
        out.push((o, m));
    };
    let mut tool: Option<u32> = None;
    for (i, o) in program.operations.iter().enumerate() {
        if tool != Some(o.tool.number) {
            at = None;
            push(None, change, &mut at);
            at = None;
            tool = Some(o.tool.number);
        }
        for m in &o.path.moves {
            push(Some(i), *m, &mut at);
        }
    }
    push(None, change, &mut at);
    out
}

/// Each tool change of the run: to the tool's station, with the offsets
/// the configuration applies (none without G43 on a stock lathe), within
/// the interpreter's four decimals in the program's units.
fn check_changes(
    name: &str,
    run: &Run,
    tools: &[&TurningTool],
    config: &Config,
    with_offset: bool,
    inches: bool,
) {
    let near = if inches { 2e-3 } else { 1e-3 };
    for ((number, offsets), t) in run.changes.iter().zip(tools) {
        assert_eq!(*number, t.number, "{name}: the tool changed to");
        match config.offsets(t, with_offset) {
            Some([x, z]) => {
                let got = offsets.unwrap_or_else(|| panic!("{name}: no offsets after T{number}"));
                assert!(
                    (got[0] - x).abs() < near && (got[1] - z).abs() < near,
                    "{name}: tool {number}'s offsets {got:?} against {x} {z}"
                );
            }
            None => assert_eq!(*offsets, None, "{name}: G43 after T{number} M6"),
        }
    }
}

/// A tapping on the axis after a facing at a constant surface speed, with
/// a right-hand or a left-hand tap.
fn tapped_program(left_hand: bool) -> TurningProgram {
    let part = TurnPart {
        stock_inner_radius: 4.25,
        ..shaft()
    };
    let facing = tool(1, 0, "Facing", TurningToolKind::Turning, 0.4, 4.0);
    let kind = TurningToolKind::Tap {
        diameter: 10.0,
        pitch: 1.5,
        left_hand,
        drill: 8.5,
    };
    let m10 = tool(6, 0, "M10", kind, 0.0, 30.0);
    let mut program = TurningProgram::new("Tapped", [80.0, 100.0]);
    let face_op = FaceOp {
        step: 1.0,
        clearance: 2.0,
        feed: 0.2,
    };
    let tap_op = TapOp {
        z: -20.0,
        clearance: 2.0,
    };
    program.operations = vec![
        op(
            "Face",
            &facing,
            css(200.0, 2000.0),
            Coolant::Flood,
            face(&part, &face_op, &facing).unwrap(),
        ),
        op(
            "Tapping",
            &m10,
            TurnSpindle::Rpm { rpm: 200.0 },
            Coolant::Flood,
            tap(&part, &tap_op, &m10).unwrap(),
        ),
    ];
    if left_hand {
        program.operations[1].direction = SpindleDirection::Ccw;
    }
    program
}

/// The tapped program through the interpreter: one rigid tap, straight in
/// along Z from the axis in front of the part, the feed locked to the
/// spindle at the pitch, the spindle at its constant speed and the way the
/// tap's hand cuts; the next motion a rapid from where the tap started.
fn check_tapped(sim: &Path, name: &str, left_hand: bool, units: Units) {
    let program = tapped_program(left_hand);
    let settings = PostSettings {
        units,
        ..PostSettings::default()
    };
    let text = turning_post(&program, &LinuxCncTurning, &settings).unwrap();
    check_program_as(&text, &MillTurn::default(), LinuxCncTurning.control()).unwrap();
    let calls = interpret(sim, name, &text, &tool_table(&program), &Config::Stock);
    let unit = if units == Units::Inches { 25.4 } else { 1.0 };
    let taps: Vec<usize> = (0..calls.len())
        .filter(|&i| calls[i].name == "RIGID_TAP")
        .collect();
    assert_eq!(taps.len(), 1, "{name}: {calls:#?}");
    let at = taps[0];
    let last = |names: &[&str]| {
        calls[..at]
            .iter()
            .rfind(|c| names.contains(&c.name.as_str()))
            .unwrap_or_else(|| panic!("{name}: no {names:?} before the tap"))
    };
    // From the axis, in front of the part, straight in.
    let from = last(&["STRAIGHT_TRAVERSE", "STRAIGHT_FEED", "ARC_FEED"]);
    assert_eq!(from.name, "STRAIGHT_TRAVERSE");
    assert!(from.num(0).abs() < 1e-9, "{name}: {from:?}");
    assert!(from.num(2) * unit > 4.0, "{name}: {from:?}");
    let tap = &calls[at];
    assert!(tap.num(0).abs() < 1e-9, "{name}: {tap:?}");
    assert!((tap.num(2) * unit + 20.0).abs() < 2e-3, "{name}: {tap:?}");
    let sync = last(&["START_SPEED_FEED_SYNC"]);
    assert!((sync.num(0) * unit - 1.5).abs() < 2e-3, "{name}: {sync:?}");
    let mode = last(&["SET_SPINDLE_MODE"]);
    assert_eq!(mode.num(1), 0.0, "{name}: a constant speed: {mode:?}");
    assert_eq!(last(&["SET_SPINDLE_SPEED"]).num(1), 200.0);
    let turning = last(&["START_SPINDLE_CLOCKWISE", "START_SPINDLE_COUNTERCLOCKWISE"]);
    assert_eq!(
        turning.name == "START_SPINDLE_COUNTERCLOCKWISE",
        left_hand,
        "{name}: {turning:?}"
    );
    // It is back where it started: the next motion moves across from there.
    let next = calls[at + 1..]
        .iter()
        .find(|c| ["STRAIGHT_TRAVERSE", "STRAIGHT_FEED", "ARC_FEED"].contains(&c.name.as_str()))
        .unwrap();
    assert_eq!(next.name, "STRAIGHT_TRAVERSE");
    assert_eq!(next.num(2), from.num(2), "{name}: {next:?}");
    assert!(next.num(0) * unit > 10.0, "{name}: {next:?}");
}

/// Posts the shaft with `settings`, runs it and checks the run against
/// the program.
/// The program's end after a last operation at a constant surface speed
/// (mitcad#2803): after the last motion the spindle stops (M5), then the
/// program's own G97 sets the constant speed mode (`SET_SPINDLE_MODE`
/// without a limit) before `PROGRAM_END`, apart from what M2 resets. With
/// line numbers that call is told apart by its block: the G97 line's.
fn check_end(name: &str, program: &TurningProgram, text: &str, calls: &[Call]) {
    assert!(
        matches!(
            program.operations.last().map(|o| &o.spindle),
            Some(TurnSpindle::Css { .. })
        ),
        "{name}: the last operation at a constant surface speed"
    );
    let lines: Vec<&str> = text.lines().collect();
    // A block's code without its line number.
    let code = |l: &&str| -> String {
        match l.split_once(' ') {
            Some((n, rest)) if n.starts_with('N') => rest.to_owned(),
            _ => (*l).to_owned(),
        }
    };
    let tail: Vec<String> = lines.iter().rev().take(4).map(code).collect();
    assert_eq!(tail, ["%", "M2", "G97", "M5"], "{name}: the program's end");
    let g97_block = lines[lines.len() - 3]
        .strip_prefix('N')
        .and_then(|l| l.split_once(' '))
        .and_then(|(n, _)| n.parse::<u32>().ok());

    let end = calls
        .iter()
        .position(|c| c.name == "PROGRAM_END")
        .unwrap_or_else(|| panic!("{name}: no PROGRAM_END"));
    let last_motion = calls[..end]
        .iter()
        .rposition(|c| {
            matches!(
                c.name.as_str(),
                "STRAIGHT_TRAVERSE" | "STRAIGHT_FEED" | "ARC_FEED"
            )
        })
        .unwrap_or_else(|| panic!("{name}: no motion before the end"));
    let stop = (last_motion..end)
        .find(|&i| calls[i].name == "STOP_SPINDLE_TURNING")
        .unwrap_or_else(|| panic!("{name}: the spindle not stopped before the end"));
    let mode = (stop..end)
        .find(|&i| calls[i].name == "SET_SPINDLE_MODE")
        .unwrap_or_else(|| {
            panic!(
                "{name}: no spindle mode change between the stop and PROGRAM_END: {:?}",
                &calls[stop..=end]
            )
        });
    assert_eq!(
        calls[mode].num(1),
        0.0,
        "{name}: {:?} is not a constant speed",
        calls[mode]
    );
    if let Some(block) = g97_block {
        // The program's own G97, not the reset at M2.
        assert_eq!(
            calls[mode].block,
            Some(block),
            "{name}: {:?} is not the G97 block's",
            calls[mode]
        );
    }
}

fn check_run(sim: &Path, name: &str, settings: &PostSettings) {
    check_run_on(sim, name, settings, &Config::Stock);
}

/// [`check_run`] for and on the lathe's configuration `config` (a remapped
/// T word, mitcad#2804): each tool change's offsets as the configuration
/// applies them.
fn check_run_on(sim: &Path, name: &str, settings: &PostSettings, config: &Config) {
    let program = shaft_program();
    let text = turning_post(&program, config.dialect().as_ref(), settings).unwrap();
    let inches = settings.units == Units::Inches;
    let calls = interpret(sim, name, &text, &config.table(&program), config);
    let run = replay(&calls, inches);
    assert!(run.ended, "{name}: no program end");
    check_end(name, &program, &text, &calls);
    // Every motion in the ZX plane, blending corners within the arc
    // tolerance.
    for m in &run.motions {
        assert!(m.xz, "{name}: {m:?} outside the ZX plane");
        let blend = m
            .blend
            .unwrap_or_else(|| panic!("{name}: {m:?} without path blending"));
        let blend = blend * if inches { 25.4 } else { 1.0 };
        assert!(
            (blend - settings.arc_tolerance).abs() < 3e-3,
            "{name}: blending within {blend} mm"
        );
    }

    // The G-code's rounding: three decimals of a diameter in millimetres,
    // four in inches; the interpreter's four decimals in its units.
    let tolerance = if inches { 0.003 } else { 0.0006 };
    let wanted = wanted(&program, inches);
    assert_eq!(
        run.motions.len(),
        wanted.len(),
        "{name}: the motions:\n{:#?}\nagainst\n{wanted:#?}",
        run.motions
    );
    let close =
        |p: PXZ, q: PXZ| (p[0] - q[0]).abs() <= tolerance && (p[1] - q[1]).abs() <= tolerance;
    let mut from: Option<PXZ> = None;
    for (k, (got, (index, want))) in run.motions.iter().zip(&wanted).enumerate() {
        let what = format!("{name}: motion {k} {got:?} against {want:?}");
        assert!(close(got.to, want.to()), "{what}: its end");
        match (&got.kind, *want) {
            (Kind::Rapid, TurnMove::Rapid { .. }) | (Kind::Feed, TurnMove::Line { .. }) => {}
            (
                Kind::Arc { center, cw },
                TurnMove::Arc {
                    center: c, cw: w, ..
                },
            ) => {
                // The start's rounding and the centre's own (I, K).
                let near = if inches { 0.004 } else { 0.0012 };
                assert!(
                    (center[0] - c[0]).abs() <= near && (center[1] - c[1]).abs() <= near,
                    "{what}: the arc's centre"
                );
                assert_eq!(*cw, w, "{what}: the arc's sense");
            }
            (Kind::Synced { per_rev }, TurnMove::Thread { lead, to }) => {
                // The lead along the longer axis, K along the move.
                let f = from.expect("a thread from a known place");
                let (dx, dz) = (to[0] - f[0], to[1] - f[1]);
                let along = lead * dx.hypot(dz) / dx.abs().max(dz.abs());
                assert!(
                    (per_rev - along).abs() < 1e-4 * if inches { 25.4 } else { 1.0 },
                    "{what}: the lead"
                );
            }
            _ => panic!("{what}: another kind of motion"),
        }
        from = Some(got.to);
        let Some(i) = *index else {
            continue;
        };
        let o = &program.operations[i];
        // The operation's tool, its spindle and coolant at its cuts.
        assert_eq!(got.tool, Some(o.tool.number), "{what}: the tool");
        if matches!(want, TurnMove::Rapid { .. }) {
            continue;
        }
        assert_eq!(
            got.spindle,
            Some(o.direction == SpindleDirection::Cw),
            "{what}: the spindle"
        );
        match o.spindle {
            TurnSpindle::Css {
                surface_speed,
                max_rpm,
            } => {
                assert_eq!(
                    got.css_limit,
                    Some(max_rpm.round()),
                    "{what}: the spindle's limit"
                );
                let s = if inches {
                    (surface_speed * 3.280_84).round()
                } else {
                    surface_speed.round()
                };
                assert_eq!(got.speed, s, "{what}: the surface speed");
            }
            TurnSpindle::Rpm { rpm } => {
                assert_eq!(got.css_limit, None, "{what}: a constant speed");
                assert_eq!(got.speed, rpm.round(), "{what}: the speed");
            }
        }
        assert_eq!(
            got.flood,
            o.coolant == Coolant::Flood,
            "{what}: flood coolant"
        );
        assert_eq!(got.mist, o.coolant == Coolant::Mist, "{what}: mist coolant");
        if let Some(f) = want.feed()
            && !matches!(want, TurnMove::Thread { .. })
        {
            assert!(got.per_rev, "{what}: feeds per revolution");
            // The interpreter prints the feed with four decimals in the
            // program's units: exact in millimetres (the program's own
            // four decimals), within 0.00005 in/rev in inches, where the
            // program writes six (mitcad#2425).
            let near = if inches { 0.0013 } else { 1e-4 };
            assert!((got.feed - f).abs() < near, "{what}: the feed {}", got.feed);
        }
    }

    // A tool change per change of tool, with G43's offsets of that tool or
    // of its offset number.
    let mut tools: Vec<&TurningTool> = Vec::new();
    for o in &program.operations {
        if tools.last().is_none_or(|t| t.number != o.tool.number) {
            tools.push(&o.tool);
        }
    }
    assert_eq!(run.changes.len(), tools.len(), "{name}: {:?}", run.changes);
    let with_offset = settings.tool_length_offset.unwrap_or(true);
    check_changes(name, &run, &tools, config, with_offset, inches);
    // It ends at the change position.
    let last = run.motions.last().unwrap();
    assert!(
        close(last.to, program.change_position),
        "{name}: it ends at {:?}",
        last.to
    );
}

// ---------------------------------------------------------------------------
// The tool change position by the controller's G30 (mitcad#2765).

/// The G30 position in the parameter file (parameters 5181 and 5183, in
/// the machine's millimetres, X a radius), away from the program's change
/// position so that a move there is told apart.
const G30_AT: PXZ = [80.0, 170.0];

fn g30_parameters() -> String {
    format!("5181\t{:.6}\n5183\t{:.6}\n", G30_AT[0], G30_AT[1])
}

/// A step of the G30 program's run.
#[derive(Debug)]
enum Step {
    /// A toolpath's move, with its operation's index.
    Move(usize, TurnMove),
    /// G30's first rapid: to the point it passes through, where the tool
    /// is when it has no axis words.
    Through,
    /// G30's second rapid: to the G30 position, in the program's
    /// coordinates (less the active tool's offsets).
    Reference(PXZ),
}

/// The G30 program's run as the interpreter must make it: before each tool
/// change and at the end G30's two rapids in place of the change
/// position's, the active tool's table offsets taken off the G30 position
/// when the program applies them (G43); every move of the toolpaths but
/// those that move nothing at the program's digits, the first after each
/// change always.
fn wanted_g30(
    program: &TurningProgram,
    inches: bool,
    with_offset: bool,
    config: &Config,
) -> Vec<Step> {
    let written = |p: PXZ| -> (i64, i64) {
        let (unit, digits) = if inches { (25.4, 1e4) } else { (1.0, 1e3) };
        (
            (2.0 * p[0] / unit * digits).round() as i64,
            (p[1] / unit * digits).round() as i64,
        )
    };
    let reference = |tool: Option<&TurningTool>| -> PXZ {
        let [x, z] = tool
            .and_then(|t| config.offsets(t, with_offset))
            .unwrap_or([0.0, 0.0]);
        [G30_AT[0] - x, G30_AT[1] - z]
    };
    let mut out = Vec::new();
    let mut at: Option<(i64, i64)> = None;
    let mut tool: Option<&TurningTool> = None;
    for (i, o) in program.operations.iter().enumerate() {
        if tool.map(|t| t.number) != Some(o.tool.number) {
            out.push(Step::Through);
            out.push(Step::Reference(reference(tool)));
            at = None;
            tool = Some(&o.tool);
        }
        for m in &o.path.moves {
            let to = written(m.to());
            if at == Some(to) {
                continue;
            }
            at = Some(to);
            out.push(Step::Move(i, *m));
        }
    }
    out.push(Step::Through);
    out.push(Step::Reference(reference(tool)));
    out
}

/// Posts the shaft with the tool change position by G30 and `settings`,
/// runs it with the G30 position in the parameters and checks the run:
/// every block accepted; each G30 a rapid straight on from where the last
/// cut or move left the tool (it passes through nowhere else) and a rapid
/// to the G30 position, none to the setup's change position; the first
/// move after each tool change to where the program says in both axes,
/// every toolpath's move in order with its tool; each tool change's tool
/// and G43's offsets (none with a remapped M6); the end at the G30
/// position.
fn check_g30_run(sim: &Path, name: &str, settings: &PostSettings) {
    check_g30_run_on(sim, name, settings, &Config::Stock);
}

/// [`check_g30_run`] for and on the lathe's configuration `config` (a
/// remapped T word, mitcad#2804): the G30 position less the offsets the
/// configuration applies.
fn check_g30_run_on(sim: &Path, name: &str, settings: &PostSettings, config: &Config) {
    let mut program = shaft_program();
    program.change_g30 = true;
    let text = turning_post(&program, config.dialect().as_ref(), settings).unwrap();
    // Seven tool changes and the end (a block number before it with line
    // numbers).
    let g30s = text
        .lines()
        .filter(|l| *l == "G30" || l.ends_with(" G30"))
        .count();
    assert_eq!(g30s, 8, "{name}: {text}");
    let inches = settings.units == Units::Inches;
    let calls = run_interpreter_on(
        sim,
        name,
        &text,
        &config.table(&program),
        &g30_parameters(),
        config,
    )
    .unwrap_or_else(|e| panic!("{e}"));
    let run = replay(&calls, inches);
    assert!(run.ended, "{name}: no program end");
    let with_offset = settings.tool_length_offset.unwrap_or(true);
    let wanted = wanted_g30(&program, inches, with_offset, config);
    assert_eq!(
        run.motions.len(),
        wanted.len(),
        "{name}: the motions:\n{:#?}\nagainst\n{wanted:#?}",
        run.motions
    );
    let tolerance = if inches { 0.003 } else { 0.0006 };
    let close =
        |p: PXZ, q: PXZ| (p[0] - q[0]).abs() <= tolerance && (p[1] - q[1]).abs() <= tolerance;
    let mut from: Option<PXZ> = None;
    for (k, (got, want)) in run.motions.iter().zip(&wanted).enumerate() {
        let what = format!("{name}: motion {k} {got:?} against {want:?}");
        match want {
            Step::Through => {
                assert_eq!(got.kind, Kind::Rapid, "{what}");
                // The approach from the last cut: straight on from there.
                if let Some(f) = from {
                    assert!(close(got.to, f), "{what}: G30 went elsewhere first");
                }
            }
            Step::Reference(at) => {
                assert_eq!(got.kind, Kind::Rapid, "{what}");
                assert!(close(got.to, *at), "{what}: the G30 position");
                assert!(
                    !close(got.to, program.change_position),
                    "{what}: the setup's change position"
                );
            }
            Step::Move(i, m) => {
                assert!(close(got.to, m.to()), "{what}: its end");
                let same_kind = matches!(
                    (&got.kind, m),
                    (Kind::Rapid, TurnMove::Rapid { .. })
                        | (Kind::Feed, TurnMove::Line { .. })
                        | (Kind::Arc { .. }, TurnMove::Arc { .. })
                        | (Kind::Synced { .. }, TurnMove::Thread { .. })
                );
                assert!(same_kind, "{what}: another kind of motion");
                assert_eq!(
                    got.tool,
                    Some(program.operations[*i].tool.number),
                    "{what}: the tool"
                );
            }
        }
        from = Some(got.to);
    }
    // A tool change per change of tool, with G43's offsets of that tool or
    // of its offset number, none with a remapped M6.
    let mut tools: Vec<&TurningTool> = Vec::new();
    for o in &program.operations {
        if tools.last().is_none_or(|t| t.number != o.tool.number) {
            tools.push(&o.tool);
        }
    }
    assert_eq!(run.changes.len(), tools.len(), "{name}: {:?}", run.changes);
    check_changes(name, &run, &tools, config, with_offset, inches);
    // It ends at the G30 position.
    let last = run.motions.last().unwrap();
    let Some(Step::Reference(end)) = wanted.last() else {
        panic!("{name}: the run does not end with G30");
    };
    assert!(close(last.to, *end), "{name}: it ends at {:?}", last.to);
}

mod linuxcnc_sim {
    use super::*;

    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_shaft_runs_through_linuxcnc_in_millimetres() {
        let Some(sim) = simulator() else {
            return;
        };
        check_run(&sim, "shaft-mm", &PostSettings::default());
    }

    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_shaft_runs_in_inches_with_line_numbers_and_a_remapped_m6() {
        let Some(sim) = simulator() else {
            return;
        };
        check_run(
            &sim,
            "shaft-inch",
            &PostSettings {
                units: Units::Inches,
                line_numbers: true,
                canned_cycles: true,
                tool_length_offset: Some(false),
                ..PostSettings::default()
            },
        );
    }

    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn a_tap_on_center_is_one_rigid_tap() {
        let Some(sim) = simulator() else {
            return;
        };
        for (name, left_hand, units) in [
            ("tap-mm", false, Units::Millimetres),
            ("tap-left", true, Units::Millimetres),
            ("tap-inch", false, Units::Inches),
        ] {
            check_tapped(&sim, name, left_hand, units);
        }
    }

    /// A program LinuxCNC would refuse is seen as refused: a Fanuc
    /// control's thread block (G33 with F and no K), the interpreter's own
    /// refusal, so that the check is known to see one.
    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_interpreter_refuses_a_program_it_cannot_run() {
        let Some(sim) = simulator() else {
            return;
        };
        let refused = run_interpreter(
            &sim,
            "refused",
            "%\nG21 G18 G7 G95\nG0 X20. Z2.\nG33 Z-10. F1.5\nM2\n%\n",
            "T1 P1 X0 Z0 D0.8 Q3 ;\n",
        );
        let Err(message) = refused else {
            panic!("G33 with F and no K was taken");
        };
        // LinuxCNC 2.9: "K word missing with g33/g33.1".
        assert!(
            message.contains("the interpreter stopped") && message.to_lowercase().contains("g33"),
            "{message}"
        );
    }

    /// The tool change position by the controller's G30 (mitcad#2765) in
    /// millimetres with G43: the G30 position less the active tool's
    /// offsets, the first one before any tool's.
    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_shaft_goes_to_the_g30_position_in_millimetres() {
        let Some(sim) = simulator() else {
            return;
        };
        check_g30_run(&sim, "shaft-g30-mm", &PostSettings::default());
    }

    /// G30 with a remapped M6 (no G43, the remap applying the offsets), in
    /// inches with line numbers.
    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_shaft_goes_to_the_g30_position_with_a_remapped_m6() {
        let Some(sim) = simulator() else {
            return;
        };
        check_g30_run(
            &sim,
            "shaft-g30-inch",
            &PostSettings {
                units: Units::Inches,
                line_numbers: true,
                tool_length_offset: Some(false),
                ..PostSettings::default()
            },
        );
    }

    /// LinuxCNC's G30 with axis words passes through them first: a program
    /// with `G30 X…` is refused by MitCad's reading (mitcad#2765), and the
    /// interpreter, taking it, makes the extra move the reading guards
    /// against.
    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn a_g30_with_an_axis_word_passes_through_it_first() {
        let Some(sim) = simulator() else {
            return;
        };
        let text = "%\nG21 G18 G7 G90 G91.1 G40 G80 G95\nG54\nG0 X40. Z5.\nG30 X60.\nM2\n%\n";
        assert!(
            mitcad_cam::turning::check_program_as(
                text,
                &mitcad_cam::turning::MillTurn::default(),
                mitcad_cam::turning::Control::LinuxCnc
            )
            .is_err()
        );
        let calls = run_interpreter_with(
            &sim,
            "g30-through",
            text,
            "T1 P1 X0 Z0 D0.8 Q3 ;\n",
            &g30_parameters(),
        )
        .unwrap_or_else(|e| panic!("{e}"));
        let run = replay(&calls, false);
        let ends: Vec<PXZ> = run.motions.iter().map(|m| m.to).collect();
        // From X20 (radius) Z5 through X30 Z5, then X alone to the G30
        // position's X: Z stays.
        assert_eq!(ends.len(), 3, "{ends:?}");
        assert!(
            (ends[1][0] - 30.0).abs() < 1e-3 && (ends[1][1] - 5.0).abs() < 1e-3,
            "{ends:?}"
        );
        assert!(
            (ends[2][0] - G30_AT[0]).abs() < 1e-3 && (ends[2][1] - 5.0).abs() < 1e-3,
            "{ends:?}"
        );
    }

    // A remapped T word (mitcad#2804).

    /// The station first (`T0515` for the threading tool on offset 15), in
    /// millimetres: each change loads the station's tool with its geometry
    /// and its offset number's wear row added once.
    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_shaft_runs_with_the_station_first_in_the_t_word() {
        let Some(sim) = simulator() else {
            return;
        };
        check_run_on(
            &sim,
            "shaft-t-station-offset",
            &PostSettings::default(),
            &Config::Remap(TRemap::StationOffset),
        );
    }

    /// The offset number first (`T1505`), in inches with line numbers and
    /// canned cycles asked for; the tool length offset setting off changes
    /// nothing (the remap applies the offsets).
    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_shaft_runs_with_the_offset_first_in_the_t_word() {
        let Some(sim) = simulator() else {
            return;
        };
        check_run_on(
            &sim,
            "shaft-t-offset-station",
            &PostSettings {
                units: Units::Inches,
                line_numbers: true,
                canned_cycles: true,
                tool_length_offset: Some(false),
                ..PostSettings::default()
            },
            &Config::Remap(TRemap::OffsetStation),
        );
    }

    /// Both orders with the tool change position by G30: the G30 position
    /// less the geometry and wear in force.
    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_shaft_goes_to_the_g30_position_with_a_remapped_t_word() {
        let Some(sim) = simulator() else {
            return;
        };
        for (name, order) in [
            ("shaft-g30-t-station-offset", TRemap::StationOffset),
            ("shaft-g30-t-offset-station", TRemap::OffsetStation),
        ] {
            check_g30_run_on(&sim, name, &PostSettings::default(), &Config::Remap(order));
        }
    }

    /// The offset number first on LinuxCNC's own `lathe-fanucy` sample
    /// configuration's remap, where the interpreter's installation has it.
    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_lathe_fanucy_sample_reads_the_offset_first_t_word() {
        let Some(sim) = simulator() else {
            return;
        };
        let Some((sample, glue)) = upstream_sample(&sim) else {
            println!("lathe-fanucy sample: skipped (not installed with the interpreter)");
            return;
        };
        check_run_on(
            &sim,
            "shaft-t-lathe-fanucy",
            &PostSettings::default(),
            &Config::Sample(sample, glue),
        );
    }

    /// A program of one order run on the other order's remap loads another
    /// tool for the threading tool (station 5 on offset 15: tool 15), so
    /// the runs above tell the orders apart.
    #[test]
    #[ignore = "needs LinuxCNC's interpreter: ctest core.cam_linuxcnc_sim"]
    fn the_two_orders_are_told_apart() {
        let Some(sim) = simulator() else {
            return;
        };
        let program = shaft_program();
        for (name, written, read) in [
            (
                "t-station-offset-on-offset-station",
                TRemap::StationOffset,
                TRemap::OffsetStation,
            ),
            (
                "t-offset-station-on-station-offset",
                TRemap::OffsetStation,
                TRemap::StationOffset,
            ),
        ] {
            let text = turning_post(
                &program,
                &LinuxCncTurningRemappedT(written),
                &PostSettings::default(),
            )
            .unwrap();
            let config = Config::Remap(read);
            // The wear row the other order reads (the station's, 5).
            let [x, z] = wear_offset(5);
            let table = format!(
                "{}T10005 P10005 X{x:.4} Z{z:.4} D0.8 Q3 ;wear 10005\n",
                config.table(&program)
            );
            let calls = interpret(&sim, name, &text, &table, &config);
            let run = replay(&calls, false);
            let tools: Vec<u32> = run.changes.iter().map(|c| c.0).collect();
            assert!(tools.contains(&THREAD_OFFSET), "{name}: {tools:?}");
            assert!(!tools.contains(&5), "{name}: {tools:?}");
        }
    }
}
