// SPDX-License-Identifier: MIT
//! A validator of the classic Haas mill control (the generation before the
//! Next Generation Control) for the Haas pre-NGC post (mitcad#2960,
//! follow-up of mitcad#2901). The classic control's code is not open, so
//! where the other posts' programs run through their controllers' own code
//! (`controller_sim.rs`), this one runs through a model of the control
//! written from its mill operator's manual (96-8000 Rev Y, December 2009),
//! not from MitCad's writer. It reads a program as the control does, block
//! by block with the control's modal state, traces the path the tool really
//! takes and reports every block that breaks one of the manual's rules:
//!
//! - **Program format** (p. 39): a program sent to the control begins with a
//!   line holding only `%`, then its program number (`O` and up to five
//!   digits), and ends with a line holding only `%`; it ends with `M30` (or
//!   `M02`) and nothing moves after that.
//! - **Units** (Setting 9, p. 211; G20 and G21, p. 141): the program's G20
//!   or G21 is checked against the control's Dimensioning setting, which
//!   decides how lengths are read.
//! - **Decimal points** (Setting 162, p. 228; Setting 77, p. 227; G04,
//!   p. 137): a length (X, Y, Z, I, J, R and the peck depth Q), a feed (F)
//!   or a dwell (P) without its decimal point is read in the control's
//!   least increments (`X2` as 0.002 mm, `F12` as 0.012 mm/min) and a
//!   dwell in milliseconds (`G4 P2` is 2 ms).
//! - **One M code a line** (p. 198): "Only one M code may be programmed per
//!   line of code"; M codes act at the end of their block.
//! - **Feed mode** (G93, G94, G95, p. 173): the control is in feed per
//!   minute (G94) after a reset; G93 (inverse time, an F in every feed
//!   block) and G95 (per revolution) change it until G94; the canned
//!   cycles take their F per minute (G73, G81, G83: "Feedrate in inches
//!   (mm) per minute") and G80 leaves the feed mode and the F as they are
//!   (the F stays in force until another is given, G01 p. 131). The
//!   program's feeds are per minute, so a feed or a cycle in another mode
//!   is reported, and so is a feed move with no F in force (none after a
//!   reset; in G93 one in its own block). After a change of feed mode an F
//!   is given again, as the manual's examples do (`G94 F50.`).
//! - **Feeds** (G01, p. 131): "If an axis is not capable of the programmed
//!   feedrate ... an alarm (max feedrate exceeded)": each axis's share of
//!   the feed is checked against its fastest feed.
//! - **Rapids** (G00, p. 131): "Generally, rapid motion will not be in a
//!   straight line. Each axis specified is moved at the same speed, but all
//!   axes will not necessarily complete their motions at the same time."
//!   Each axis of a rapid starts together and runs at its own rapid rate
//!   (the same rate on every axis of the Mini Mill), so a rapid of several
//!   axes is a dog-leg: the validator traces it corner by corner. A rapid
//!   whose real path leaves its straight line (the line every check,
//!   simulation and preview of the program draws) is reported, and so is a
//!   rapid of several axes from a position the program never set, whose
//!   path cannot be known. The canned cycles position X and Y with rapids
//!   (p. 160) at the plane the last hole returned to.
//! - **Canned cycles** (pp. 160 to 174): "The Z, R, and F addresses are
//!   required data for all canned cycles"; a cycle is done at every X and
//!   Y position after it, until G80, G00 or G01 cancels it; G98 returns to
//!   the Z of the block before the cycle was commanded, G99 to the R plane;
//!   a cycle block without X and Y drills at the present position.
//! - **Length offset** (G43, p. 146; G49, p. 150; tool changes, p. 45):
//!   `M06` brings Z up to machine zero (the work coordinates' Z is then
//!   unknown) with the X and Y axes where they are; a Z move in work
//!   coordinates, and every canned cycle, needs `G43` with a non-zero H
//!   given after the tool change; G49, H0 and M30 cancel it. `G53` moves
//!   (p. 153) are in machine coordinates and need none.
//! - **Fixtures**: with clamps and fixtures given (boxes in work
//!   coordinates, each with its top), the traced path, rapids as they
//!   really go, is checked against them with the tool a cylinder of the
//!   radius given from its tip upward.
//!
//! What the validator does not model (other planes than G17, incremental
//! canned cycles, loop counts, cutter compensation, macros, options) it
//! reports as such, so nothing passes unread. Not modelled either: the
//! work offsets' machine positions (a change of work offset makes the
//! position unknown) and the tool's length (G53 moves leave the work
//! position unknown).
//!
//! The tests run the golden files and the post's representative programs
//! (in millimetres and inches, with tool changes, arcs, dwells, drilling as
//! G81, G83 and G73 cycles with holes across in X and Y, a park, and a
//! program over a clamp that a dog-leg rapid would hit) through it, and a
//! hand-made counter-example of each rule.

use mitcad_cam::machine::{Bounds, Spindle};
use mitcad_cam::ops::{self, Depths, DrillOp, Heights};
use mitcad_cam::{
    Coolant, Cutting, Machine, Move, PostSettings, Program, ProgramOp, SpindleDirection, Tool,
    ToolChanger, ToolShape, Toolpath, Units, dialect, post,
};

type P3 = [f64; 3];

/// Millimetres in an inch.
const INCH: f64 = 25.4;

/// How far a rapid's real path may leave its straight line (mm): below the
/// programs' rounding (a thousandth of a millimetre, a ten-thousandth of
/// an inch).
const STRAIGHT: f64 = 0.005;

/// How far an arc's end may be off its circle (mm), the programs'
/// rounding included.
const ARC_END: f64 = 0.01;

/// The rule a block breaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Rule {
    Format,
    Units,
    DecimalPoint,
    OneMCode,
    FeedMode,
    NoFeed,
    FeedTooFast,
    LengthOffset,
    CannedCycle,
    RapidNotStraight,
    RapidFromUnknown,
    Fixture,
    Arc,
    NotModelled,
}

/// What a block does wrong: its line (from 1), the rule, in words.
#[derive(Clone, Debug)]
struct Problem {
    line: usize,
    rule: Rule,
    message: String,
}

impl std::fmt::Display for Problem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "line {}: {:?}: {}", self.line, self.rule, self.message)
    }
}

/// A clamp or a fixture: its extent in X and Y and its top (work
/// coordinates, mm); it reaches down below everything the tool can reach.
#[derive(Clone, Copy, Debug)]
struct Fixture {
    x: [f64; 2],
    y: [f64; 2],
    top: f64,
}

/// The control as it is set up.
#[derive(Clone, Debug)]
struct Control {
    /// Each axis's rapid rate (mm/min).
    rapid: P3,
    /// Each axis's fastest feed (mm/min).
    max_feed: P3,
    /// Setting 9 (Dimensioning): inches when on, else millimetres.
    inches: bool,
    fixtures: Vec<Fixture>,
    /// The tool's radius for the fixtures (mm).
    tool_radius: f64,
}

/// A straight piece of the tool tip's path in work coordinates (mm).
#[derive(Clone, Copy, Debug, PartialEq)]
struct Segment {
    from: P3,
    to: P3,
    rapid: bool,
}

/// What a program did on the control.
#[derive(Debug, Default)]
struct Run {
    problems: Vec<Problem>,
    /// The path where it is known, rapids as they really go.
    path: Vec<Segment>,
    /// The bottom of every hole a canned cycle drilled.
    holes: Vec<P3>,
}

impl Run {
    fn rules(&self) -> Vec<Rule> {
        self.problems.iter().map(|p| p.rule).collect()
    }

    fn report(&self) -> String {
        self.problems
            .iter()
            .map(|p| p.to_string())
            .collect::<Vec<_>>()
            .join("\n")
    }
}

/// A word of a block: its letter, its number as written and its value.
struct Word {
    letter: char,
    text: String,
    value: f64,
}

/// The words of a block whose comments are taken out.
fn words(block: &str) -> Result<Vec<Word>, String> {
    let chars: Vec<char> = block.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if c.is_whitespace() {
            i += 1;
            continue;
        }
        if !c.is_ascii_alphabetic() {
            return Err("a character outside a word".into());
        }
        i += 1;
        let start = i;
        while i < chars.len() && (chars[i].is_ascii_digit() || matches!(chars[i], '.' | '-' | '+'))
        {
            i += 1;
        }
        let text: String = chars[start..i].iter().collect();
        let value = text
            .parse::<f64>()
            .map_err(|_| "a letter without its number".to_string())?;
        out.push(Word {
            letter: c.to_ascii_uppercase(),
            text,
            value,
        });
    }
    Ok(out)
}

/// A block without its comments, or `None` when a comment is not closed.
fn uncommented(line: &str) -> Option<String> {
    let mut out = String::new();
    let mut depth = 0;
    for c in line.chars() {
        match c {
            '(' => depth += 1,
            ')' if depth > 0 => depth -= 1,
            _ if depth == 0 => out.push(c),
            _ => {}
        }
    }
    (depth == 0).then_some(out)
}

/// The corners of a rapid from `from` to `to` with each axis at its own
/// rate, all starting together: one where each axis but the last arrives.
fn rapid_corners(from: P3, to: P3, rates: P3) -> Vec<P3> {
    let d: P3 = std::array::from_fn(|k| to[k] - from[k]);
    let times: P3 = std::array::from_fn(|k| d[k].abs() / rates[k]);
    let last = times.iter().copied().fold(0.0, f64::max);
    let mut stops: Vec<f64> = times
        .iter()
        .copied()
        .filter(|t| *t > 1e-12 && *t < last - 1e-12)
        .collect();
    stops.sort_by(f64::total_cmp);
    stops.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
    stops
        .into_iter()
        .map(|t| std::array::from_fn(|k| from[k] + d[k].signum() * (t * rates[k]).min(d[k].abs())))
        .collect()
}

fn distance_to_segment(p: P3, a: P3, b: P3) -> f64 {
    let ab: P3 = std::array::from_fn(|k| b[k] - a[k]);
    let ap: P3 = std::array::from_fn(|k| p[k] - a[k]);
    let len2: f64 = ab.iter().map(|v| v * v).sum();
    let t = if len2 > 0.0 {
        (ab.iter().zip(&ap).map(|(u, v)| u * v).sum::<f64>() / len2).clamp(0.0, 1.0)
    } else {
        0.0
    };
    ap.iter()
        .zip(&ab)
        .map(|(v, u)| (v - t * u).powi(2))
        .sum::<f64>()
        .sqrt()
}

/// Whether the tool, a cylinder of radius `r` from its tip at the segment
/// upward, enters the fixture: the segment against the fixture's box grown
/// by `r` in X and Y, from below everything to its top (touching is not
/// entering).
fn enters(s: &Segment, f: &Fixture, r: f64) -> bool {
    let lo = [f.x[0] - r, f.y[0] - r, f64::NEG_INFINITY];
    let hi = [f.x[1] + r, f.y[1] + r, f.top];
    let (mut t0, mut t1) = (0.0_f64, 1.0_f64);
    for ((&a, &b), (&l, &h)) in s.from.iter().zip(&s.to).zip(lo.iter().zip(&hi)) {
        let d = b - a;
        if d.abs() < 1e-12 {
            if a <= l || a >= h {
                return false;
            }
        } else {
            let (ta, tb) = ((l - a) / d, (h - a) / d);
            t0 = t0.max(ta.min(tb));
            t1 = t1.min(ta.max(tb));
            if t0 >= t1 {
                return false;
            }
        }
    }
    true
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FeedMode {
    PerMinute,
    InverseTime,
    PerRevolution,
}

/// The control's modal state while it reads a program.
struct Reader<'a> {
    control: &'a Control,
    run: Run,
    /// Millimetres per program unit.
    scale: f64,
    absolute: bool,
    xy_plane: bool,
    feed_mode: FeedMode,
    /// The F in force, as written.
    feed: Option<f64>,
    /// The motion mode (0 to 3), none until a program gives one.
    motion: Option<u32>,
    /// The canned cycle in force (73, 81, 82, 83).
    cycle: Option<u32>,
    cycle_r: Option<f64>,
    cycle_z: Option<f64>,
    /// G98's plane: the Z of the block before the cycle was commanded.
    initial_z: Option<f64>,
    /// G98 (back to the initial plane) or G99 (to the R plane).
    return_initial: bool,
    /// G43 with a non-zero H given since the last tool change.
    offset: bool,
    work_offset: Option<u32>,
    /// The tool tip in work coordinates (mm), per axis where known.
    at: [Option<f64>; 3],
    ended: bool,
}

impl<'a> Reader<'a> {
    /// The control after a reset.
    fn new(control: &'a Control) -> Self {
        Reader {
            control,
            run: Run::default(),
            scale: if control.inches { INCH } else { 1.0 },
            absolute: true,
            xy_plane: true,
            feed_mode: FeedMode::PerMinute,
            feed: None,
            motion: None,
            cycle: None,
            cycle_r: None,
            cycle_z: None,
            initial_z: None,
            return_initial: true,
            offset: false,
            work_offset: None,
            at: [None; 3],
            ended: false,
        }
    }

    fn problem(&mut self, line: usize, rule: Rule, message: &str) {
        self.run.problems.push(Problem {
            line,
            rule,
            message: message.to_string(),
        });
    }

    /// A feed's checks: the mode, an F in force, each axis's share.
    fn check_feed(&mut self, line: usize, here: bool, delta: [Option<f64>; 3], arc: bool) {
        if self.feed_mode != FeedMode::PerMinute {
            self.problem(
                line,
                Rule::FeedMode,
                "a feed while the control is not in feed per minute, which the program's feeds are in",
            );
        }
        let feed = match self.feed {
            Some(f) if f > 0.0 && (here || self.feed_mode != FeedMode::InverseTime) => f,
            _ => {
                self.problem(
                    line,
                    Rule::NoFeed,
                    "a feed move with no feed in force in the control's feed mode",
                );
                return;
            }
        };
        if self.feed_mode != FeedMode::PerMinute {
            return;
        }
        let feed = feed * self.scale;
        let known = delta.iter().all(Option::is_some);
        let length: f64 = delta.iter().flatten().map(|d| d * d).sum::<f64>().sqrt();
        let too_fast = delta
            .iter()
            .zip(&self.control.max_feed)
            .enumerate()
            .any(|(k, (d, max))| {
                let share = match d {
                    // On an arc X and Y each reach the whole feed.
                    _ if arc && k < 2 => feed,
                    Some(d) if known && length > 0.0 => feed * d.abs() / length,
                    // From an unknown position: the whole feed on each
                    // axis that moves.
                    Some(d) if d.abs() > 0.0 => feed,
                    None => feed,
                    Some(_) => 0.0,
                };
                share > max + 0.5
            });
        if too_fast {
            self.problem(
                line,
                Rule::FeedTooFast,
                "a feed faster than an axis can move, which stops the control with an alarm",
            );
        }
    }

    /// A piece of the path: kept where its start is known, and checked
    /// against the fixtures.
    fn segment(&mut self, line: usize, from: [Option<f64>; 3], to: P3, rapid: bool) {
        let [Some(x), Some(y), Some(z)] = from else {
            return;
        };
        let s = Segment {
            from: [x, y, z],
            to,
            rapid,
        };
        let r = self.control.tool_radius;
        if self.control.fixtures.iter().any(|f| enters(&s, f, r)) {
            self.problem(
                line,
                Rule::Fixture,
                "the tool's path runs into a clamp or a fixture",
            );
        }
        self.run.path.push(s);
    }

    /// A rapid to `to` (None: the axis stays), traced as the control moves
    /// it.
    fn rapid(&mut self, line: usize, to: [Option<f64>; 3]) {
        let from = self.at;
        let target: [Option<f64>; 3] = std::array::from_fn(|k| to[k].or(from[k]));
        let moving: Vec<usize> = (0..3)
            .filter(|&k| match (from[k], to[k]) {
                (_, None) => false,
                (Some(a), Some(b)) => (a - b).abs() > 1e-9,
                (None, Some(_)) => true,
            })
            .collect();
        if moving.len() > 1 && moving.iter().any(|&k| from[k].is_none()) {
            self.problem(
                line,
                Rule::RapidFromUnknown,
                "a rapid of several axes from a position the program never set, whose path cannot be known",
            );
        }
        if let ([Some(x0), Some(y0), Some(z0)], [Some(x), Some(y), Some(z)]) = (from, target) {
            let a = [x0, y0, z0];
            let b = [x, y, z];
            let corners = rapid_corners(a, b, self.control.rapid);
            if corners
                .iter()
                .any(|c| distance_to_segment(*c, a, b) > STRAIGHT)
            {
                self.problem(
                    line,
                    Rule::RapidNotStraight,
                    "a rapid of several axes leaves its straight line: each axis moves at its own rapid rate",
                );
            }
            let mut start = a;
            for c in corners.into_iter().chain([b]) {
                self.segment(line, start.map(Some), c, true);
                start = c;
            }
        }
        self.at = target;
    }

    /// A feed in a straight line.
    fn line(&mut self, line: usize, to: [Option<f64>; 3], here: bool) {
        let from = self.at;
        let target: [Option<f64>; 3] = std::array::from_fn(|k| to[k].or(from[k]));
        let delta: [Option<f64>; 3] = std::array::from_fn(|k| match (from[k], target[k]) {
            (Some(a), Some(b)) => Some(b - a),
            (None, None) => Some(0.0),
            _ => None,
        });
        self.check_feed(line, here, delta, false);
        if let [Some(x), Some(y), Some(z)] = target {
            self.segment(line, from, [x, y, z], false);
        }
        self.at = target;
    }

    /// An arc in the XY plane about its centre, with Z along it.
    fn arc(
        &mut self,
        line: usize,
        to: [Option<f64>; 3],
        centre: Option<[f64; 2]>,
        ccw: bool,
        here: bool,
    ) {
        let from = self.at;
        let target: [Option<f64>; 3] = std::array::from_fn(|k| to[k].or(from[k]));
        let ([Some(x0), Some(y0), Some(z0)], [Some(x1), Some(y1), Some(z1)], Some(c)) =
            (from, target, centre)
        else {
            self.problem(
                line,
                Rule::Arc,
                "an arc from a position the program never set, or without its centre",
            );
            self.at = target;
            return;
        };
        let r0 = (x0 - c[0]).hypot(y0 - c[1]);
        let r1 = (x1 - c[0]).hypot(y1 - c[1]);
        if (r0 - r1).abs() > ARC_END {
            self.problem(
                line,
                Rule::Arc,
                "an arc whose end is not on its circle, which the control refuses",
            );
        }
        self.check_feed(
            line,
            here,
            [Some(x1 - x0), Some(y1 - y0), Some(z1 - z0)],
            true,
        );
        let a0 = (y0 - c[1]).atan2(x0 - c[0]);
        let a1 = (y1 - c[1]).atan2(x1 - c[0]);
        let tau = std::f64::consts::TAU;
        let turn = if ccw { a1 - a0 } else { a0 - a1 };
        let mut sweep = turn.rem_euclid(tau);
        if sweep < 1e-9 {
            sweep = tau;
        }
        let steps = ((sweep * r0.max(r1)).ceil() as usize).clamp(8, 2000);
        let sign = if ccw { 1.0 } else { -1.0 };
        let mut start = [x0, y0, z0];
        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let p = if i == steps {
                [x1, y1, z1]
            } else {
                let a = a0 + sign * sweep * t;
                let r = r0 + (r1 - r0) * t;
                [c[0] + r * a.cos(), c[1] + r * a.sin(), z0 + (z1 - z0) * t]
            };
            self.segment(line, start.map(Some), p, false);
            start = p;
        }
        self.at = target;
    }

    /// One hole of the canned cycle in force at `x`, `y` (mm).
    fn hole(&mut self, line: usize, x: Option<f64>, y: Option<f64>, here: bool) {
        if !self.offset {
            self.problem(
                line,
                Rule::LengthOffset,
                "a canned cycle without the length offset of the tool in the spindle",
            );
        }
        let (Some(r), Some(bottom)) = (self.cycle_r, self.cycle_z) else {
            self.problem(
                line,
                Rule::CannedCycle,
                "a canned cycle without its depth or its R plane",
            );
            return;
        };
        if self.feed.is_none() {
            self.problem(line, Rule::CannedCycle, "a canned cycle without its feed");
        }
        // To the hole at the plane the tool is at, then down to R.
        self.rapid(line, [x, y, None]);
        self.rapid(line, [None, None, Some(r)]);
        self.check_feed(line, here, [Some(0.0), Some(0.0), Some(bottom - r)], false);
        if let [Some(x), Some(y), Some(_)] = self.at {
            self.segment(line, self.at, [x, y, bottom], false);
            self.run.holes.push([x, y, bottom]);
        }
        self.at[2] = Some(bottom);
        let back = if self.return_initial {
            self.initial_z
        } else {
            Some(r)
        };
        match back {
            Some(z) => self.rapid(line, [None, None, Some(z)]),
            None => self.at[2] = None,
        }
    }

    fn block(&mut self, line: usize, text: &str) {
        let Some(block) = uncommented(text) else {
            self.problem(line, Rule::Format, "a comment that is not closed");
            return;
        };
        let words = match words(&block) {
            Ok(w) => w,
            Err(message) => {
                self.problem(line, Rule::Format, &message);
                return;
            }
        };
        if words.is_empty() {
            return;
        }
        if self.ended {
            self.problem(line, Rule::Format, "a block after the end of the program");
            return;
        }
        let get = |letter: char| words.iter().find(|w| w.letter == letter).map(|w| w.value);
        let mut m_codes = Vec::new();
        let mut g_codes = Vec::new();
        for w in &words {
            match w.letter {
                'X' | 'Y' | 'Z' | 'I' | 'J' | 'R' | 'Q' | 'F' | 'P' => {
                    if !w.text.contains('.') {
                        self.problem(
                            line,
                            Rule::DecimalPoint,
                            "a length, feed or dwell without its decimal point, which the control reads in its least increments (a dwell in milliseconds)",
                        );
                    }
                }
                'M' => m_codes.push(w.value),
                'G' => g_codes.push(w.value),
                'N' | 'H' | 'T' | 'S' | 'L' => {}
                'O' => self.problem(line, Rule::Format, "a program number inside the program"),
                _ => self.problem(
                    line,
                    Rule::NotModelled,
                    "an address the validator does not model",
                ),
            }
        }
        if m_codes.len() > 1 {
            self.problem(
                line,
                Rule::OneMCode,
                "more than one M code on a line, where the control takes one",
            );
        }
        let mut dwell = false;
        let mut machine = false;
        let mut new_cycle = None;
        let mut g43 = false;
        for g in g_codes {
            if g.fract() != 0.0 || g < 0.0 {
                self.problem(
                    line,
                    Rule::NotModelled,
                    "a G code the validator does not model",
                );
                continue;
            }
            let g = g as u32;
            match g {
                0..=3 => {
                    self.motion = Some(g);
                    // G00 and G01 cancel a canned cycle (p. 161); so does
                    // every motion code of their group.
                    self.cycle = None;
                }
                4 => dwell = true,
                17 => self.xy_plane = true,
                18 | 19 => self.xy_plane = false,
                20 | 21 => {
                    if (g == 20) != self.control.inches {
                        self.problem(
                            line,
                            Rule::Units,
                            "the program's units are not the control's Dimensioning setting",
                        );
                    }
                }
                40 => {}
                43 => g43 = true,
                49 => self.offset = false,
                53 => machine = true,
                54..=59 => {
                    if self.work_offset.is_some_and(|w| w != g) {
                        self.at = [None; 3];
                    }
                    self.work_offset = Some(g);
                }
                73 | 81 | 82 | 83 => new_cycle = Some(g),
                80 => {
                    self.cycle = None;
                    self.cycle_r = None;
                    self.cycle_z = None;
                }
                90 => self.absolute = true,
                91 => self.absolute = false,
                93..=95 => {
                    let mode = match g {
                        93 => FeedMode::InverseTime,
                        94 => FeedMode::PerMinute,
                        _ => FeedMode::PerRevolution,
                    };
                    if mode != self.feed_mode {
                        self.feed_mode = mode;
                        self.feed = None;
                    }
                }
                98 => self.return_initial = true,
                99 => self.return_initial = false,
                _ => self.problem(
                    line,
                    Rule::NotModelled,
                    "a G code the validator does not model",
                ),
            }
        }
        let feed_here = get('F').is_some();
        if let Some(f) = get('F') {
            self.feed = Some(f);
        }
        match (g43, get('H')) {
            (true, Some(h)) if h != 0.0 => self.offset = true,
            (true, _) => self.problem(
                line,
                Rule::LengthOffset,
                "a length offset without a non-zero H",
            ),
            (false, Some(0.0)) => self.offset = false,
            _ => {}
        }
        let axes: [Option<f64>; 3] = ['X', 'Y', 'Z'].map(get);
        let has_axes = axes.iter().any(Option::is_some);
        if dwell {
            // A dwell's block moves nothing; its P was checked above.
        } else if machine {
            if axes.iter().flatten().count() > 1 {
                self.problem(
                    line,
                    Rule::RapidNotStraight,
                    "a move in machine coordinates of several axes, which does not go straight",
                );
            }
            for (at, axis) in self.at.iter_mut().zip(&axes) {
                if axis.is_some() {
                    *at = None;
                }
            }
        } else if (new_cycle.is_some() || (self.cycle.is_some() && has_axes)) && !self.absolute {
            self.problem(
                line,
                Rule::NotModelled,
                "an incremental canned cycle, which the validator does not model",
            );
            self.at = [None; 3];
        } else if new_cycle.is_some() || (self.cycle.is_some() && has_axes) {
            if ['I', 'J', 'K'].iter().any(|&l| get(l).is_some()) {
                self.problem(
                    line,
                    Rule::NotModelled,
                    "a canned cycle's pecks by I, J and K, which the validator does not model",
                );
            }
            if let Some(g) = new_cycle {
                if self.cycle.is_none() {
                    self.initial_z = self.at[2];
                }
                self.cycle = Some(g);
            }
            if let Some(r) = get('R') {
                self.cycle_r = Some(r * self.scale);
            }
            if let Some(z) = axes[2] {
                self.cycle_z = Some(z * self.scale);
            }
            match get('L') {
                Some(0.0) => {}
                Some(_) => self.problem(
                    line,
                    Rule::NotModelled,
                    "a canned cycle's loop count, which the validator does not model",
                ),
                None => {
                    let x = axes[0].map(|v| v * self.scale);
                    let y = axes[1].map(|v| v * self.scale);
                    self.hole(line, x, y, feed_here);
                }
            }
        } else if has_axes {
            let target: [Option<f64>; 3] = std::array::from_fn(|k| {
                axes[k].and_then(|v| {
                    if self.absolute {
                        Some(v * self.scale)
                    } else {
                        self.at[k].map(|a| a + v * self.scale)
                    }
                })
            });
            let z_moves = match (self.at[2], axes[2]) {
                (_, None) => false,
                (Some(a), Some(_)) => target[2].is_none_or(|b| (a - b).abs() > 1e-9),
                (None, Some(_)) => true,
            };
            if z_moves && !self.offset {
                self.problem(
                    line,
                    Rule::LengthOffset,
                    "a move in Z without the length offset of the tool in the spindle",
                );
            }
            match self.motion {
                Some(0) => self.rapid(line, target),
                Some(1) => self.line(line, target, feed_here),
                Some(g) if self.xy_plane => {
                    let centre = match (get('I'), get('J'), get('R'), self.at) {
                        (i, j, _, [Some(x), Some(y), _]) if i.is_some() || j.is_some() => Some([
                            x + i.unwrap_or(0.0) * self.scale,
                            y + j.unwrap_or(0.0) * self.scale,
                        ]),
                        (_, _, Some(r), [Some(x), Some(y), _]) => {
                            arc_centre([x, y], target, r * self.scale, g == 3)
                        }
                        _ => None,
                    };
                    self.arc(line, target, centre, g == 3, feed_here);
                }
                Some(_) => {
                    self.problem(
                        line,
                        Rule::NotModelled,
                        "an arc outside the XY plane, which the validator does not model",
                    );
                    self.at = [None; 3];
                }
                None => {
                    self.problem(
                        line,
                        Rule::NotModelled,
                        "a move with no motion mode in force",
                    );
                    self.at = [None; 3];
                }
            }
        }
        // The M codes act at the end of the block.
        for m in m_codes {
            match m as u32 {
                _ if m.fract() != 0.0 => self.problem(
                    line,
                    Rule::NotModelled,
                    "an M code the validator does not model",
                ),
                0 | 1 | 3 | 4 | 5 | 8 | 9 => {}
                6 => {
                    // Z goes up to machine zero, X and Y stay.
                    self.at[2] = None;
                    self.offset = false;
                }
                2 | 30 => {
                    self.ended = true;
                    self.offset = false;
                }
                _ => self.problem(
                    line,
                    Rule::NotModelled,
                    "an M code the validator does not model",
                ),
            }
        }
    }
}

/// The centre of an arc given by its radius (positive: the shorter way).
fn arc_centre(from: [f64; 2], to: [Option<f64>; 3], r: f64, ccw: bool) -> Option<[f64; 2]> {
    let (x1, y1) = (to[0]?, to[1]?);
    let (dx, dy) = (x1 - from[0], y1 - from[1]);
    let chord = dx.hypot(dy);
    if chord <= 0.0 || chord > 2.0 * r.abs() + ARC_END {
        return None;
    }
    let h = (r * r - chord * chord / 4.0).max(0.0).sqrt();
    // Left of the chord for a short counter-clockwise arc.
    let side = if (r > 0.0) == ccw { 1.0 } else { -1.0 };
    Some([
        from[0] + dx / 2.0 - side * h * dy / chord,
        from[1] + dy / 2.0 + side * h * dx / chord,
    ])
}

/// Reads a program as the classic control does.
fn validate(program: &str, control: &Control) -> Run {
    let mut reader = Reader::new(control);
    let lines: Vec<(usize, &str)> = program
        .lines()
        .enumerate()
        .map(|(i, l)| (i + 1, l.trim()))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    let first = lines.first().copied().unwrap_or((1, ""));
    let last = lines.last().copied().unwrap_or((1, ""));
    if first.1 != "%" {
        reader.problem(
            first.0,
            Rule::Format,
            "the program does not begin with a line holding only %",
        );
    }
    if lines.len() < 2 || last.1 != "%" || last.0 == first.0 {
        reader.problem(
            last.0,
            Rule::Format,
            "the program does not end with a line holding only %",
        );
    }
    let body_start = usize::from(first.1 == "%");
    let body_end = if last.1 == "%" && lines.len() > 1 {
        lines.len() - 1
    } else {
        lines.len()
    };
    let body = lines.get(body_start..body_end).unwrap_or(&[]);
    let number_ok = body.first().is_some_and(|(_, l)| {
        let number = uncommented(l).unwrap_or_default();
        let number = number.trim();
        (2..=6).contains(&number.len())
            && number.starts_with('O')
            && number[1..].chars().all(|c| c.is_ascii_digit())
    });
    if !number_ok {
        reader.problem(
            body.first().map_or(first.0, |(n, _)| *n),
            Rule::Format,
            "the program number does not follow the first %",
        );
    }
    for (n, l) in body.iter().skip(usize::from(number_ok)) {
        if *l == "%" {
            reader.problem(*n, Rule::Format, "a % inside the program");
            continue;
        }
        reader.block(*n, l);
    }
    if !reader.ended {
        reader.problem(last.0, Rule::Format, "the program does not end with M30");
    }
    reader.run
}

// ---------------------------------------------------------------------------
// The programs.

/// The example Mini Mill as the control knows it: 600 in/min rapids and
/// 500 in/min feeds on every axis.
fn mini_mill_control(inches: bool) -> Control {
    Control {
        rapid: [15240.0; 3],
        max_feed: [12700.0; 3],
        inches,
        fixtures: Vec::new(),
        tool_radius: 0.0,
    }
}

/// The example machine's numbers (`resources/cam/machines`): the Mini
/// Mill's travel, 6000 rpm, its fastest cutting feed below its rapid rate,
/// the carousel, a park position.
fn mini_mill() -> Machine {
    Machine {
        name: "Mini Mill".into(),
        controller: "haas_pre_ngc".into(),
        travel: Bounds {
            min: [-406.4, -304.8, -254.0],
            max: [0.0, 0.0, 0.0],
        },
        spindle: Spindle {
            min_rpm: 100.0,
            max_rpm: 6000.0,
            spin_up_seconds: 2.0,
            nose_diameter: 100.0,
            nose_length: 100.0,
            power_kw: None,
        },
        max_feed: 12700.0,
        rapid_feed: 15240.0,
        rigidity: None,
        zones: vec![],
        tool_changer: ToolChanger::Controller,
        park: Some([-200.0, 0.0, 0.0]),
        table: None,
        lathe: None,
        tool_change_z: None,
        acceleration: None,
        corner_tolerance: None,
    }
}

fn op(name: &str, tool: Tool, rpm: f64, coolant: Coolant, toolpath: Toolpath) -> ProgramOp {
    ProgramOp {
        copy: None,
        name: name.into(),
        tool,
        spindle_rpm: rpm,
        spindle: SpindleDirection::Cw,
        coolant,
        toolpath,
        notes: String::new(),
    }
}

fn path(moves: Vec<Move>) -> Toolpath {
    Toolpath {
        moves,
        ..Toolpath::default()
    }
}

/// A circle cut with tool 1 (across in X and Y to its start, a plunge, two
/// half-turn arcs, a line) and a plunge with tool 2 under flood coolant.
fn bracket() -> Program {
    let mut p = Program::new("Bracket", 15.0);
    p.operations.push(op(
        "Contour 1",
        Tool::flat_end_mill(1, 10.0),
        5000.0,
        Coolant::Off,
        path(vec![
            Move::Rapid {
                to: [10.0, 0.0, 5.0],
            },
            Move::Line {
                to: [10.0, 0.0, -2.0],
                feed: 300.0,
            },
            Move::Arc {
                to: [-10.0, 0.0, -2.0],
                center: [0.0, 0.0],
                ccw: true,
                feed: 1000.0,
            },
            Move::Arc {
                to: [10.0, 0.0, -2.0],
                center: [0.0, 0.0],
                ccw: true,
                feed: 1000.0,
            },
            Move::Line {
                to: [20.0, 0.0, -2.0],
                feed: 1000.0,
            },
            Move::Rapid {
                to: [20.0, 0.0, 15.0],
            },
        ]),
    ));
    p.operations.push(op(
        "Drill",
        Tool::flat_end_mill(2, 6.0),
        4000.0,
        Coolant::Flood,
        path(vec![
            Move::Rapid {
                to: [5.0, 5.0, 15.0],
            },
            Move::Rapid {
                to: [5.0, 5.0, 2.0],
            },
            Move::Line {
                to: [5.0, 5.0, -5.0],
                feed: 200.0,
            },
            Move::Rapid {
                to: [5.0, 5.0, 15.0],
            },
        ]),
    ));
    p
}

fn drill_tool() -> Tool {
    Tool {
        number: 3,
        name: "6.8 mm drill".into(),
        shape: ToolShape::Drill { point_angle: 118.0 },
        diameter: 6.8,
        flute_length: 40.0,
        length: 60.0,
        flutes: 2,
        cutting: None,
        shank: None,
    }
}

/// The holes' bottoms.
const HOLES: [P3; 3] = [[10.0, 10.0, -9.0], [30.0, 25.0, -9.0], [30.0, 40.0, -9.0]];

/// Three holes as one canned cycle (G81, pecked G83, chip-breaking G73):
/// from the first to the second across in X and Y together, from the
/// second to the third along Y only; then a cut with the same tool after
/// the cycle.
fn holes(peck: bool, chip_break: bool) -> Program {
    let drill = DrillOp {
        dwell: 0.0,
        min_peck: 0.0,
        peck_reduction: 0.0,
        points: HOLES.iter().map(|h| [h[0], h[1]]).collect(),
        depths: Depths {
            top: 0.0,
            bottom: -9.0,
            step_down: 3.0,
        },
        heights: Heights {
            clearance: 10.0,
            retract: 2.0,
            feed: None,
        },
        peck,
        chip_break,
        canned_cycle: true,
        cutting: Cutting {
            spindle_rpm: 2000.0,
            feed: 200.0,
            plunge_feed: 150.0,
            ramp_feed: None,
        },
        order: Default::default(),
        tap: None,
        bore: None,
    };
    let mut p = Program::new("Holes", 15.0);
    p.operations.push(op(
        "Drill",
        drill_tool(),
        2000.0,
        Coolant::Flood,
        ops::drill(&drill, &drill_tool()).unwrap(),
    ));
    p.operations.push(op(
        "Spot",
        drill_tool(),
        2000.0,
        Coolant::Flood,
        path(vec![
            Move::Rapid {
                to: [30.0, 40.0, 5.0],
            },
            Move::Line {
                to: [30.0, 40.0, -1.0],
                feed: 120.0,
            },
            Move::Rapid {
                to: [30.0, 40.0, 15.0],
            },
        ]),
    ));
    p
}

/// The clamp of [`over_a_clamp`]: its top above the plane the tool moves
/// across at between the cuts.
const CLAMP: Fixture = Fixture {
    x: [40.0, 60.0],
    y: [34.0, 60.0],
    top: 20.0,
};

/// Two slots with a 10 mm end mill, the tool moving from the first to the
/// second at 5 mm, below the clamp's top: the straight way passes beside
/// the clamp, the dog-leg a rapid would take (45 degrees until Y is there,
/// then along X) runs into it.
fn over_a_clamp() -> Program {
    let mut p = Program::new("Clamped", 25.0);
    p.operations.push(op(
        "Slots",
        Tool::flat_end_mill(1, 10.0),
        5000.0,
        Coolant::Flood,
        path(vec![
            Move::Rapid {
                to: [0.0, 0.0, 5.0],
            },
            Move::Line {
                to: [0.0, 0.0, -1.0],
                feed: 300.0,
            },
            Move::Line {
                to: [10.0, 0.0, -1.0],
                feed: 600.0,
            },
            Move::Rapid {
                to: [10.0, 0.0, 5.0],
            },
            Move::Rapid {
                to: [100.0, 40.0, 5.0],
            },
            Move::Line {
                to: [100.0, 40.0, -1.0],
                feed: 300.0,
            },
            Move::Line {
                to: [110.0, 40.0, -1.0],
                feed: 600.0,
            },
            Move::Rapid {
                to: [110.0, 40.0, 25.0],
            },
        ]),
    ));
    p
}

fn settings(units: Units, line_numbers: bool) -> PostSettings {
    PostSettings {
        units,
        line_numbers,
        canned_cycles: true,
        ..PostSettings::default()
    }
}

fn haas(program: &Program, settings: &PostSettings) -> String {
    let d = dialect("haas_pre_ngc").expect("the Haas pre-NGC dialect");
    post(program, d.as_ref(), settings, Some(&mini_mill())).expect("the program posts")
}

fn assert_clean(what: &str, g: &str, run: &Run) {
    assert!(
        run.problems.is_empty(),
        "{what}: the classic control's rules are broken:\n{}\n{g}",
        run.report()
    );
}

/// The program with its first line `old` (trimmed) replaced by `new` (no
/// line when empty).
fn swap(g: &str, old: &str, new: &str) -> String {
    let mut found = false;
    let out: Vec<&str> = g
        .lines()
        .filter_map(|l| {
            if !found && l.trim() == old {
                found = true;
                (!new.is_empty()).then_some(new)
            } else {
                Some(l)
            }
        })
        .collect();
    assert!(found, "no line {old:?} in\n{g}");
    out.join("\n") + "\n"
}

/// The program with its first line starting with `prefix` replaced.
fn swap_starting(g: &str, prefix: &str, new: &str) -> String {
    let old = g
        .lines()
        .find(|l| l.starts_with(prefix))
        .unwrap_or_else(|| panic!("no line starting {prefix:?} in\n{g}"))
        .to_string();
    swap(g, &old, new)
}

fn near(a: P3, b: P3, tolerance: f64) -> bool {
    a.iter().zip(&b).all(|(u, v)| (u - v).abs() <= tolerance)
}

// ---------------------------------------------------------------------------
// The tests.

#[test]
fn a_rapid_moves_each_axis_at_its_own_rate() {
    // The same rate on X and Y: 45 degrees until Y is there, then along X.
    let rates = [15240.0; 3];
    let corners_near = |got: &[P3], want: &[P3]| {
        got.len() == want.len() && got.iter().zip(want).all(|(g, w)| near(*g, *w, 1e-9))
    };
    let corners = rapid_corners([0.0; 3], [100.0, 40.0, 0.0], rates);
    assert!(corners_near(&corners, &[[40.0, 40.0, 0.0]]), "{corners:?}");
    // Three axes: a corner where each of the first two arrives.
    let corners = rapid_corners([0.0; 3], [10.0, -20.0, 30.0], rates);
    assert!(
        corners_near(&corners, &[[10.0, -10.0, 10.0], [10.0, -20.0, 20.0]]),
        "{corners:?}"
    );
    // X twice as fast as Y: across a square, X arrives at half of Y.
    let corners = rapid_corners([0.0; 3], [50.0, 50.0, 0.0], [30000.0, 15000.0, 15000.0]);
    assert!(corners_near(&corners, &[[50.0, 25.0, 0.0]]), "{corners:?}");
    // The real path leaves the straight line by far more than the rounding.
    assert!(distance_to_segment(corners[0], [0.0; 3], [50.0, 50.0, 0.0]) > 10.0);
    // One axis, or every axis arriving together: no corner.
    assert!(rapid_corners([0.0; 3], [0.0, 0.0, -30.0], rates).is_empty());
    assert!(rapid_corners([0.0; 3], [20.0, -20.0, 0.0], rates).is_empty());
}

#[test]
fn the_golden_programs_run_as_the_classic_control_reads_them() {
    let inch = include_str!("../../src/post/golden/haas_pre_ngc-inch.nc");
    let peck = include_str!("../../src/post/golden/haas_pre_ngc-peck.nc");
    let run = validate(inch, &mini_mill_control(true));
    assert_clean("the golden program in inches", inch, &run);
    assert!(!run.path.is_empty());
    let run = validate(peck, &mini_mill_control(false));
    assert_clean("the golden pecked holes", peck, &run);
    let expected = [[10.0, 10.0, -9.0], [30.0, 10.0, -9.0]];
    assert_eq!(run.holes.len(), expected.len(), "{:?}", run.holes);
    for (got, want) in run.holes.iter().zip(&expected) {
        assert!(near(*got, *want, 0.01), "{got:?} {want:?}");
    }
}

#[test]
fn the_posts_programs_run_as_the_classic_control_reads_them() {
    for units in [Units::Millimetres, Units::Inches] {
        let control = mini_mill_control(units == Units::Inches);
        for line_numbers in [false, true] {
            let s = settings(units, line_numbers);
            let g = haas(&bracket(), &s);
            let run = validate(&g, &control);
            assert_clean("the circle and the plunge", &g, &run);
            // The arcs and the plunge are traced where the control goes.
            assert!(
                run.path
                    .iter()
                    .any(|seg| !seg.rapid && near(seg.to, [5.0, 5.0, -5.0], 0.01)),
                "{:?}",
                run.path
            );
            for (peck, chip_break) in [(false, false), (true, false), (true, true)] {
                let g = haas(&holes(peck, chip_break), &s);
                let run = validate(&g, &control);
                assert_clean("the holes", &g, &run);
                assert_eq!(run.holes.len(), HOLES.len(), "{:?}\n{g}", run.holes);
                for (got, want) in run.holes.iter().zip(&HOLES) {
                    assert!(near(*got, *want, 0.01), "{got:?} {want:?}\n{g}");
                }
                // No rapid of the cycle went across in X and Y together.
                assert!(
                    run.path.iter().filter(|seg| seg.rapid).all(|seg| {
                        let moved = seg
                            .from
                            .iter()
                            .zip(&seg.to)
                            .filter(|(a, b)| (*a - *b).abs() > 1e-6)
                            .count();
                        moved <= 1
                    }),
                    "{g}"
                );
            }
        }
    }
}

#[test]
fn a_program_over_a_clamp_passes_it_where_a_dog_leg_rapid_would_hit_it() {
    let clamped = |inches| Control {
        fixtures: vec![CLAMP],
        tool_radius: 5.0,
        ..mini_mill_control(inches)
    };
    for units in [Units::Millimetres, Units::Inches] {
        let control = clamped(units == Units::Inches);
        let g = haas(&over_a_clamp(), &settings(units, false));
        let run = validate(&g, &control);
        assert_clean("the slots beside the clamp", &g, &run);
        // The way from the first slot to the second is traced (its start
        // is known) and goes straight, as a feed.
        assert!(
            run.path.iter().any(|seg| !seg.rapid
                && near(seg.from, [10.0, 0.0, 5.0], 0.01)
                && near(seg.to, [100.0, 40.0, 5.0], 0.01)),
            "{:?}\n{g}",
            run.path
        );
    }
    // The same way as a rapid: the control's dog-leg runs into the clamp.
    let g = haas(&over_a_clamp(), &settings(Units::Millimetres, false));
    let bad = swap_starting(&g, "G1 X100. Y40.", "G0 X100. Y40.");
    let run = validate(&bad, &clamped(false));
    for rule in [Rule::Fixture, Rule::RapidNotStraight] {
        assert!(
            run.rules().contains(&rule),
            "{rule:?}: {}\n{bad}",
            run.report()
        );
    }
}

#[test]
fn each_rule_of_the_classic_control_rejects_its_counter_example() {
    let mm = mini_mill_control(false);
    let g = haas(&bracket(), &settings(Units::Millimetres, false));
    assert_clean("the circle and the plunge", &g, &validate(&g, &mm));
    let h = haas(&holes(false, false), &settings(Units::Millimetres, false));
    assert_clean("the holes", &h, &validate(&h, &mm));
    // The cycle's F stays in force after G80 in feed per minute.
    let after = swap(&h, "G1 Z-1. F120.", "G1 Z-1.");
    assert_clean("a cut on the cycle's feed", &after, &validate(&after, &mm));

    let cases: Vec<(&str, String, Rule)> = vec![
        // The program's format.
        ("no first %", swap(&g, "%", ""), Rule::Format),
        ("no program number", swap(&g, "O1000", ""), Rule::Format),
        ("no end", swap(&g, "M30", ""), Rule::Format),
        // Units against Setting 9.
        (
            "inches on a metric control",
            swap(&g, "G21", "G20"),
            Rule::Units,
        ),
        // Decimal points.
        (
            "a length",
            swap(&g, "G1 Z-2. F300.", "G1 Z-2 F300."),
            Rule::DecimalPoint,
        ),
        (
            "a feed",
            swap(&g, "G1 Z-2. F300.", "G1 Z-2. F300"),
            Rule::DecimalPoint,
        ),
        ("a dwell", swap(&g, "G4 P2.", "G4 P2"), Rule::DecimalPoint),
        (
            "an arc's centre",
            swap(&g, "G3 X10. Y0. I10. J0.", "G3 X10. Y0. I10 J0."),
            Rule::DecimalPoint,
        ),
        (
            "a peck",
            swap_starting(
                &haas(&holes(true, false), &settings(Units::Millimetres, false)),
                "G98 G83 X10. Y10.",
                "G98 G83 X10. Y10. Z-9. R2. Q3 F150.",
            ),
            Rule::DecimalPoint,
        ),
        // One M code a line.
        (
            "two M codes",
            swap(&g, "S4000 M3", "S4000 M3 M8"),
            Rule::OneMCode,
        ),
        // The feed mode after a reset and after the canned cycles.
        (
            "no F after a reset",
            swap(&g, "G1 X10. Y0. F12700.", "G1 X10. Y0."),
            Rule::NoFeed,
        ),
        (
            "feed per revolution",
            swap(&g, "G54", "G54 G95"),
            Rule::FeedMode,
        ),
        ("inverse time", swap(&g, "G54", "G54 G93"), Rule::FeedMode),
        (
            "a cycle per revolution",
            swap(&h, "G0 Z10.", "G95 G0 Z10."),
            Rule::FeedMode,
        ),
        (
            "inverse time after the cycle",
            swap(&after, "G80", "G80 G93"),
            Rule::NoFeed,
        ),
        (
            "too fast",
            swap(&g, "G1 Z-2. F300.", "G1 Z-2. F20000."),
            Rule::FeedTooFast,
        ),
        // The length offset before the first Z move, and after each change.
        (
            "no offset for the first tool",
            swap(&g, "G43 H1", ""),
            Rule::LengthOffset,
        ),
        (
            "the first tool's offset for the second",
            swap(&g, "G43 H2", ""),
            Rule::LengthOffset,
        ),
        (
            "an offset without H",
            swap(&g, "G43 H1", "G43"),
            Rule::LengthOffset,
        ),
        (
            "no offset for the cycle",
            swap(&h, "G43 H3", ""),
            Rule::LengthOffset,
        ),
        // The rapids' real path.
        (
            "a dog-leg",
            swap(&g, "G1 X5. Y5. F12700.", "G0 X5. Y5."),
            Rule::RapidNotStraight,
        ),
        (
            "from nowhere",
            swap(&g, "G1 X10. Y0. F12700.", "G0 X10. Y0."),
            Rule::RapidFromUnknown,
        ),
        (
            "a cycle across in X and Y",
            swap(
                &swap(&h, "G1 X30. Y25. F12700.", ""),
                "G98 G81 X30. Y25. Z-9. R2. F150.",
                "X30. Y25.",
            ),
            Rule::RapidNotStraight,
        ),
        (
            "a park of two axes",
            swap(&g, "G53 G0 X-200.", "G53 G0 X-200. Y0."),
            Rule::RapidNotStraight,
        ),
        // The canned cycles' data.
        (
            "a cycle without R",
            swap(
                &h,
                "G98 G81 X10. Y10. Z-9. R2. F150.",
                "G98 G81 X10. Y10. Z-9. F150.",
            ),
            Rule::CannedCycle,
        ),
        // Arcs.
        (
            "an arc's end off its circle",
            swap(
                &g,
                "G3 X-10. Y0. I-10. J0. F1000.",
                "G3 X-10. Y0. I-12. J0. F1000.",
            ),
            Rule::Arc,
        ),
        // What the validator does not read is not passed.
        ("shower coolant", swap(&g, "M8", "M7"), Rule::NotModelled),
        (
            "a return to machine zero",
            swap(&g, "M5", "G28"),
            Rule::NotModelled,
        ),
    ];
    for (what, program, rule) in cases {
        let run = validate(&program, &mm);
        assert!(
            run.rules().contains(&rule),
            "{what}: {rule:?} not reported; reported:\n{}\n{program}",
            run.report()
        );
    }
}
