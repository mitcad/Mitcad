// SPDX-License-Identifier: MIT
//! Test flights in the API (mitcad#6077): the `simulation_flight` query (a
//! flight by control inputs over time) and the `simulation_flight_modes`
//! query (the steady flight and the aircraft's own motions). A flight for
//! the 3D view is prepared by [`prepare_flight`] and advanced frame by
//! frame without JSON; a long one by inputs is prepared by
//! [`prepare_simulation_flight`] and flown on any thread. See
//! `reference/simulation.md`, "Simulation studies: test flight".

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::simulation_experimental::marked;
use mitcad_flight::{
    Complex, Control, Controls, End, Event, FlightSession, FlightState, Mode, ModeKind, Script,
    Track, Trim, TrimWanted, find_modes, find_trim, fly,
};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::flight::{StudyFlight, flight_notes};

/// Control inputs at a time (s); one left out is in the middle, the
/// throttle as at the start.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ControlInput {
    t: f64,
    #[serde(default)]
    elevator: f64,
    #[serde(default)]
    ailerons: f64,
    #[serde(default)]
    rudder: f64,
    #[serde(default)]
    throttle: Option<f64>,
}

fn default_every() -> f64 {
    0.1
}

/// The `simulation_flight` query.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct FlightQuery {
    study: String,
    seconds: f64,
    #[serde(default)]
    controls: Vec<ControlInput>,
    /// The flight settings in place of the study's.
    #[serde(default)]
    start: Option<StudyFlight>,
    /// Seconds between the states given.
    #[serde(default = "default_every")]
    every: f64,
}

/// The `simulation_flight_modes` query.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ModesQuery {
    study: String,
    /// The flight settings in place of the study's: its speed and throttle
    /// are read.
    #[serde(default)]
    start: Option<StudyFlight>,
}

fn words(error: impl std::fmt::Display) -> ApiError {
    ApiError(error.to_string())
}

fn trim_json(trim: &Trim) -> Value {
    json!({
        "speed": trim.speed,
        "angle_of_attack": trim.angle_of_attack.to_degrees(),
        "elevator": trim.elevator,
        "throttle": trim.throttle,
        "climb_angle": trim.climb.to_degrees(),
        "neutral_point_behind": 1000.0 * trim.neutral_point_behind,
        "stalled": trim.stalled,
    })
}

fn state_json(s: &FlightState) -> Value {
    let [x, y, _] = s.state.position;
    let [roll, pitch, heading] = s.state.attitude.angles().map(f64::to_degrees);
    json!({
        "time": s.time,
        "forward": x,
        "right": y,
        "height": s.height,
        "roll": roll,
        "pitch": pitch,
        "heading": heading,
        "speed": s.speed,
        "climb_rate": s.climb_rate,
        "angle_of_attack": s.angle_of_attack.to_degrees(),
        "sideslip": s.sideslip.to_degrees(),
        "load_factor": s.load_factor,
        "stalled": s.stalled,
        "controls": {
            "elevator": s.controls.elevator,
            "ailerons": s.controls.ailerons,
            "rudder": s.controls.rudder,
            "throttle": s.controls.throttle,
        },
    })
}

fn event_json(event: &Event) -> Value {
    match event {
        Event::StallBegins { time } => json!({"time": time, "type": "stall"}),
        Event::StallEnds { time } => json!({"time": time, "type": "stall_end"}),
        Event::Ground { time, speed } => json!({"time": time, "type": "ground", "speed": speed}),
    }
}

fn track_json(study: &str, session: &FlightSession, track: &Track) -> Value {
    let (end, text) = match track.end {
        None => ("time", "The time was up.".to_owned()),
        Some(End::Ground { speed }) => (
            "ground",
            format!("The aircraft hit the ground at {speed:.0} m/s."),
        ),
        Some(End::Broken) => (
            "broken",
            "The motion became too fast to compute.".to_owned(),
        ),
    };
    let trim = session.trim();
    json!({
        "study": study,
        "trim": trim.map_or(Value::Null, trim_json),
        "no_trim": trim.err().map(ToString::to_string),
        "states": track.states.iter().map(state_json).collect::<Vec<_>>(),
        "events": track.events.iter().map(event_json).collect::<Vec<_>>(),
        "end": {"reason": end, "text": text},
        "notes": flight_notes(session.aircraft(), trim.ok()),
    })
}

/// A flight by control inputs, prepared on the document's thread: `run`
/// flies it on any thread and answers what `simulation_flight` answers;
/// `cancel` stops it soon after.
pub struct PreparedFlight {
    study: String,
    session: Mutex<FlightSession>,
    script: Script,
    seconds: f64,
    every: f64,
    cancel: AtomicBool,
    /// The share flown, as the bits of a number.
    done: AtomicU64,
}

impl PreparedFlight {
    fn new(session: FlightSession, query: FlightQuery) -> Result<Self, ApiError> {
        let throttle = session.hands_off().throttle;
        let controls = query
            .controls
            .iter()
            .map(|c| Control {
                time: c.t,
                controls: Controls {
                    elevator: c.elevator,
                    ailerons: c.ailerons,
                    rudder: c.rudder,
                    throttle: c.throttle.unwrap_or(throttle),
                },
            })
            .collect();
        Ok(Self {
            script: Script::new(controls).map_err(words)?,
            study: query.study,
            session: Mutex::new(session),
            seconds: query.seconds,
            every: query.every,
            cancel: AtomicBool::new(false),
            done: AtomicU64::new(0),
        })
    }

    pub fn run(&self) -> Result<Value, ApiError> {
        let mut session = self.session.lock().unwrap_or_else(PoisonError::into_inner);
        session.reset();
        let progress = |share: f64| self.done.store(share.to_bits(), Ordering::Relaxed);
        let track = fly(
            &mut session,
            &self.script,
            self.seconds,
            self.every,
            Some(&self.cancel),
            Some(&progress),
        )
        .map_err(words)?;
        Ok(marked(track_json(&self.study, &session, &track)))
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// The share flown, 0 to 1.
    pub fn progress(&self) -> f64 {
        f64::from_bits(self.done.load(Ordering::Relaxed))
    }
}

/// Prepares `{"query": "simulation_flight", ...}` for another thread.
pub fn prepare_simulation_flight<K: Kernel>(
    doc: &Document<K>,
    request: &str,
) -> Result<PreparedFlight, ApiError> {
    let mut request = super::read_json(request)?;
    if let Some(fields) = request.as_object_mut()
        && fields
            .remove("query")
            .is_some_and(|name| name != "simulation_flight")
    {
        return Err(ApiError("only simulation_flight is prepared".to_owned()));
    }
    prepared(doc, super::parse(request, "query")?)
}

fn prepared<K: Kernel>(doc: &Document<K>, query: FlightQuery) -> Result<PreparedFlight, ApiError> {
    let session = doc.prepare_flight(&query.study, query.start.as_ref())?;
    PreparedFlight::new(session, query)
}

/// A flight for the 3D view, from the study's flight settings: the caller
/// advances it by each frame's time and the controls held.
pub fn prepare_flight<K: Kernel>(
    doc: &Document<K>,
    study: &str,
) -> Result<FlightSession, ApiError> {
    Ok(doc.prepare_flight(study, None)?)
}

pub(super) fn flight_json<K: Kernel>(
    doc: &Document<K>,
    query: FlightQuery,
) -> Result<Value, ApiError> {
    prepared(doc, query)?.run()
}

fn kind_name(kind: ModeKind) -> (&'static str, &'static str) {
    match kind {
        ModeKind::FastPitching => ("fast_pitching", "The fast pitching motion"),
        ModeKind::SlowPitching => ("slow_pitching", "The slow pitching motion"),
        ModeKind::SideSwing => ("side_swing", "The swing from side to side"),
        ModeKind::RollDamping => ("roll", "The roll"),
        ModeKind::Spiral => ("spiral", "The slow turn"),
    }
}

/// How the aircraft moves in a motion, along and about its axes as the API
/// gives them: up and not down, the turning in degrees. The crate's 1
/// radian of the largest turning is 1° here, the way with it.
fn shape_json(mode: &Mode) -> Value {
    let [forward, right, down, roll, pitch, yaw] = mode.shape;
    let turns = [roll, pitch, yaw].iter().any(|z| z.abs() > 0.0);
    // A motion that only drifts has its largest way at 1 m.
    let way = if turns { 1.0_f64.to_radians() } else { 1.0 };
    let part = |z: Complex, by: f64| {
        let amplitude = by * z.abs();
        let phase = if amplitude > 0.0 {
            z.phase().to_degrees()
        } else {
            0.0
        };
        json!({"amplitude": amplitude, "phase": phase})
    };
    json!({
        "forward": part(forward, way),
        "right": part(right, way),
        "up": part(down.scaled(-1.0), way),
        "roll": part(roll, 1.0),
        "pitch": part(pitch, 1.0),
        "yaw": part(yaw, 1.0),
    })
}

/// Seconds to a tenth; short ones finer, so that a motion that dies out at
/// once does not take 0.0 s.
fn seconds(time: f64) -> String {
    let decimals = if time < 0.0995 {
        3
    } else if time < 0.995 {
        2
    } else {
        1
    };
    format!("{time:.decimals$}")
}

fn mode_json(mode: &Mode) -> Value {
    let (kind, name) = kind_name(mode.kind);
    let fate = match (
        mode.time_to_half().map(seconds),
        mode.time_to_double().map(seconds),
    ) {
        (Some(half), _) => format!("halves in {half} s"),
        (_, Some(double)) => format!("grows, doubles in {double} s"),
        _ => "stays as it is".to_owned(),
    };
    let text = match mode.period().map(seconds) {
        Some(period) => format!("{name}: {period} s, {fate}"),
        None => format!("{name}: {fate}"),
    };
    json!({
        "kind": kind,
        "text": text,
        "period": mode.period(),
        "time_to_half": mode.time_to_half(),
        "time_to_double": mode.time_to_double(),
        "root": [mode.growth, mode.frequency],
        "shape": shape_json(mode),
    })
}

fn motions_json(
    study: &str,
    aircraft: &mut mitcad_flight::Aircraft,
    settings: &StudyFlight,
) -> Result<Value, ApiError> {
    let throttle = settings.throttle;
    let wanted = match settings.speed {
        Some(speed) => TrimWanted::AtSpeed { speed, throttle },
        None => TrimWanted::HandsOff { throttle },
    };
    let trim = find_trim(aircraft, wanted).map_err(|e| ApiError(format!("{study}: {e}")))?;
    let found = find_modes(aircraft, &trim).map_err(|e| ApiError(format!("{study}: {e}")))?;
    Ok(json!({
        "study": study,
        "trim": trim_json(&trim),
        "modes": found.modes.iter().map(mode_json).collect::<Vec<_>>(),
        "stable": found
            .modes
            .iter()
            .all(|m| m.growth <= 0.0 || m.kind == ModeKind::Spiral),
        "notes": flight_notes(aircraft, Some(&trim)),
    }))
}

pub(super) fn modes_json<K: Kernel>(
    doc: &Document<K>,
    query: &ModesQuery,
) -> Result<Value, ApiError> {
    let settings = match &query.start {
        Some(start) => start,
        None => &doc.simulation_study(&query.study)?.flight,
    };
    settings
        .check_values()
        .map_err(|e| ApiError(format!("{}: {e}", query.study)))?;
    let mut aircraft = doc.simulation_aircraft(&query.study, settings)?;
    motions_json(&query.study, &mut aircraft, settings)
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_flight::linear::{Derivatives, LinearModel};
    use mitcad_flight::{Aircraft, Mass};

    /// A small aeroplane by its derivatives, level at 20 m/s.
    fn aeroplane() -> Aircraft {
        let mass = 2.0;
        let air = LinearModel {
            derivatives: Derivatives {
                x_u: -0.2,
                x_w: 0.3,
                z_u: -1.9,
                z_w: -9.0,
                m_w: -0.4,
                m_q: -0.5,
                y_v: -0.6,
                l_v: -0.05,
                l_p: -1.2,
                l_r: 0.2,
                n_v: 0.1,
                n_p: -0.05,
                n_r: -0.15,
                ..Derivatives::default()
            },
            speed: 20.0,
            weight: mass * mitcad_flight::aircraft::GRAVITY,
            mass,
        };
        let inertia = [[0.1, 0.0, 0.0], [0.0, 0.12, 0.0], [0.0, 0.0, 0.2]];
        Aircraft::new(
            Mass::new(mass, inertia).expect("mass"),
            Box::new(air),
            mitcad_flight::Air::at(0.0, 15.0).expect("air"),
        )
    }

    fn level(height: f64) -> FlightSession {
        let state = mitcad_flight::State {
            position: [0.0, 0.0, -height],
            attitude: mitcad_flight::Quat::LEVEL,
            velocity: [20.0, 0.0, 0.0],
            turn: [0.0; 3],
        };
        FlightSession::from_state(aeroplane(), Default::default(), state, Controls::default())
    }

    fn query(text: &str) -> FlightQuery {
        serde_json::from_str(text).expect("a query")
    }

    #[test]
    fn a_flight_answers_its_states_events_and_end() {
        let asked = query(
            r#"{"study": "Aero", "seconds": 2, "every": 0.5, "controls": [{"t": 0}, {"t": 1, "elevator": 0.5}]}"#,
        );
        let flight = PreparedFlight::new(level(30.0), asked).expect("prepared");
        let answer = flight.run().expect("a flight");
        assert_eq!(answer["states"].as_array().map(Vec::len), Some(5));
        let last = &answer["states"][4];
        assert_eq!(last["time"], 2.0);
        assert!((last["forward"].as_f64().expect("a number") - 40.0).abs() < 1e-6);
        assert!((last["height"].as_f64().expect("a number") - 30.0).abs() < 1e-6);
        assert_eq!(last["controls"]["elevator"], 0.5);
        assert_eq!(answer["end"]["reason"], "time");
        assert!(answer["no_trim"].is_string() && answer["trim"].is_null());
        assert!(flight.progress() > 0.9);
        // The same flight again, then cancelled.
        assert_eq!(flight.run().expect("again"), answer);
        flight.cancel();
        assert_eq!(
            flight.run().expect_err("cancelled").to_string(),
            "the flight was cancelled"
        );
    }

    #[test]
    fn a_flight_ends_at_the_ground_in_words() {
        let mut low = level(1.0).now().state;
        low.velocity[2] = 1.0;
        let session =
            FlightSession::from_state(aeroplane(), Default::default(), low, Controls::default());
        let asked = query(r#"{"study": "Aero", "seconds": 60}"#);
        let answer = PreparedFlight::new(session, asked)
            .expect("prepared")
            .run()
            .expect("a flight");
        assert_eq!(answer["end"]["reason"], "ground");
        let text = answer["end"]["text"].as_str().expect("words");
        assert!(text.starts_with("The aircraft hit the ground at"), "{text}");
        let events = answer["events"].as_array().expect("events");
        assert_eq!(events.last().map(|e| &e["type"]), Some(&json!("ground")));
    }

    #[test]
    fn a_motion_is_told_in_words() {
        let mode = |kind, growth, frequency| {
            mode_json(&Mode {
                kind,
                growth,
                frequency,
                shape: [
                    Complex { re: 3.0, im: 0.0 },
                    Complex::ZERO,
                    Complex { re: 0.0, im: 2.0 },
                    Complex::ZERO,
                    Complex::real(1.0),
                    Complex::ZERO,
                ],
            })
        };
        let slow = mode(ModeKind::SlowPitching, -0.1, std::f64::consts::FRAC_PI_2);
        assert_eq!(
            slow["text"],
            "The slow pitching motion: 4.0 s, halves in 6.9 s"
        );
        // One that is gone in a moment: ln 2 / 20 = 0.0347 s.
        let fast = mode(ModeKind::FastPitching, -20.0, 0.0);
        assert_eq!(fast["text"], "The fast pitching motion: halves in 0.035 s");
        assert_eq!(seconds(0.32), "0.32");
        assert_eq!(seconds(0.997), "1.0");
        // Of 1° of pitch: 3 m a radian forward, 2 m a radian down a quarter
        // of a swing ahead, so up a quarter behind.
        let shape = |direction: &str, value: &str| {
            slow["shape"][direction][value].as_f64().expect("a number")
        };
        let near = |found: f64, wanted: f64| {
            assert!((found - wanted).abs() < 1e-12, "{found} {wanted}");
        };
        let radian = 1.0_f64.to_radians();
        near(shape("pitch", "amplitude"), 1.0);
        near(shape("forward", "amplitude"), 3.0 * radian);
        near(shape("up", "amplitude"), 2.0 * radian);
        near(shape("up", "phase"), -90.0);
        assert_eq!(
            slow["shape"]["roll"],
            json!({"amplitude": 0.0, "phase": 0.0})
        );
        let turn = mode(ModeKind::Spiral, 0.05, 0.0);
        assert_eq!(turn["text"], "The slow turn: grows, doubles in 13.9 s");
        assert!(turn["period"].is_null());
    }

    #[test]
    fn inputs_out_of_range_are_refused() {
        let asked =
            query(r#"{"study": "Aero", "seconds": 2, "controls": [{"t": 0, "elevator": 2}]}"#);
        let refused = PreparedFlight::new(level(30.0), asked);
        assert!(refused.is_err_and(|e| e.to_string().contains("from -1 to 1")));
        assert!(
            serde_json::from_str::<FlightQuery>(r#"{"study": "A", "seconds": 1, "x": 1}"#).is_err()
        );
    }
}
