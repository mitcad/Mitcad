// SPDX-License-Identifier: MIT
//! Loudspeaker studies in the API (mitcad#7998): the box with its Box
//! Response at once (`loudspeaker_box`), the crossover (`loudspeaker_crossover`),
//! what the radiation will take (`loudspeaker_estimate`), the pictures
//! (`loudspeaker_picture`), the solve and its results, Tune To, Fit to
//! Target, the parts for the bill of materials and Save Response. See
//! `reference/simulation.md`, "Simulation: loudspeakers".

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::simulation::{PlacedBody, SectionInput, StudyBodyInput, study_body};
use super::simulation_airflow::plane_of;
use super::simulation_report::{ReportSetup, Units, escape, number, table};
use mitcad_model::acoustics::crossover::Target;
use mitcad_model::acoustics::{Complex, Control, Method, level};
use mitcad_model::driver_data::{DriverGiven, DriverKind, MeasuredCurve, VALUES};
use mitcad_model::features::OccurrencePath;
use mitcad_model::kernel::Kernel;
use mitcad_model::simulation::cache::ResultsFolder;
use mitcad_model::simulation::crossover::{
    CrossoverPart, EqualizerShape, FilterFamily, FilterKind, SoldValues, StudyFit, StudyWay,
};
use mitcad_model::simulation::loudspeaker::{
    DampingMaterial, Standing, StudyLoudspeaker, Surroundings,
};
use mitcad_model::simulation::loudspeaker_box::AirProblem;
use mitcad_model::simulation::loudspeaker_response::{
    BoxResponse, BoxType, StudyDriver, box_setup,
};
use mitcad_model::simulation::loudspeaker_results::{
    Basis, InsideSound, OutsideSound, Solves, crossover_parts, inside_sound, outside_sound,
    part_name,
};
use mitcad_model::simulation::loudspeaker_views::{
    Shown, known, open_places, outside, plane, section,
};
use mitcad_model::simulation::{SimulationStudy, StudyBody, StudyKind};
use mitcad_model::{Document, LoudspeakerStage, PreparedLoudspeaker, ResponsePage, StudyBox};

/// What the results do not know, told wherever they are shown.
pub(super) const LIMITS: [&str; 9] = [
    "The walls' vibration has not been compared with measurements: take the panels' frequencies and levels as a guide.",
    "The walls' materials count alike in every direction, wood too, and glued joints as solid. A real board is stiffer along its grain.",
    "A cone counts as rigid. Above the frequency where its circumference is two wavelengths it breaks up into parts: give its measured curve in Driver Data.",
    "The losses of the box are usual starting values, not this box's: change them when its impedance has been measured.",
    "A sensitivity read from a file is taken as given for 2.83 V, also where the file means 1 W.",
    "Distortion, a warm voice coil, turbulence in a port and the room are left out.",
    "Air and Walls leaves out leaks and the friction in a port between two chambers; Box Response has both. Radiation leaves out the sound of the leaks, as it is not known where they are.",
    "The walls carry each driver's mass as its bodies are drawn, with their materials: a driver drawn too light or too heavy moves the panels' frequencies.",
    "With several driver groups a panel's speed is the sum of what each group gives it: the panel moves at most that much.",
];

/// Whether a study is of this kind.
pub(super) fn is_loudspeaker<K: Kernel>(doc: &Document<K>, name: &str) -> bool {
    doc.simulation_study(name)
        .is_ok_and(|study| study.kind == StudyKind::Loudspeaker)
}

/// A body of the study named by its uid or name alone is the study's own
/// placement of it.
fn own_body<K: Kernel>(
    doc: &Document<K>,
    study: &SimulationStudy,
    value: &Value,
) -> Result<StudyBody, ApiError> {
    let input: StudyBodyInput = serde_json::from_value::<PlacedBody>(value.clone())
        .map(StudyBodyInput::Placed)
        .or_else(|_| serde_json::from_value(value.clone()))
        .map_err(|_| {
            ApiError("a body is given by its name, or by its name and its occurrence".to_owned())
        })?;
    let body = study_body(doc, &input)?;
    if body.occurrence.is_empty() {
        let mut same = study.bodies.iter().filter(|own| own.body == body.body);
        if let (Some(own), None) = (same.next(), same.next()) {
            return Ok(own.clone());
        }
    }
    Ok(body)
}

/// The study's values from a command: their file form, where a body may also
/// be given by its name and a driver by the names of its occurrence.
pub(super) fn parsed<K: Kernel>(
    doc: &Document<K>,
    study: &SimulationStudy,
    mut value: Value,
) -> Result<StudyLoudspeaker, ApiError> {
    /// The items of one of the lists; none of what is no list, which the
    /// reading of the values refuses.
    fn items<'a>(value: &'a mut Value, list: &str) -> &'a mut [Value] {
        value
            .get_mut(list)
            .and_then(Value::as_array_mut)
            .map_or(&mut [], Vec::as_mut_slice)
    }
    for port in items(&mut value, "ports") {
        for rim in ["mouth", "inner"] {
            if let Some(body) = port.get(rim).and_then(|rim| rim.get("body")) {
                port[rim]["body"] = json!(own_body(doc, study, body)?);
            }
        }
    }
    for item in items(&mut value, "damping") {
        if let Some(body) = item.get("body") {
            item["body"] = json!(own_body(doc, study, body)?);
        }
    }
    for driver in items(&mut value, "ways")
        .iter_mut()
        .filter_map(|way| way.get_mut("drivers")?.as_array_mut())
        .flatten()
    {
        if let Some(text) = driver.as_str() {
            let path = doc
                .assembly()
                .find_path(text)
                .ok_or_else(|| ApiError(format!("there is no occurrence {}", text.trim())))?;
            *driver = json!(OccurrencePath(path));
        }
    }
    serde_json::from_value(value)
        .map_err(|e| ApiError(format!("the loudspeaker's values cannot be read: {e}")))
}

fn refused(study: &str) -> impl Fn(String) -> ApiError + '_ {
    move |why| ApiError(format!("{study}: {why}"))
}

/// A study's row in `simulation_studies`: what its box is and how low it
/// plays, while its air is known.
pub(super) fn studies_row<K: Kernel>(doc: &Document<K>, study: &SimulationStudy) -> Option<Value> {
    let now = doc.loudspeaker_known_box(&study.name)?;
    let solves = doc.loudspeaker_solves(&study.name, None).ok()?;
    Some(json!({
        "box_type": now.response.box_type,
        "lower_limit": now.response.lower_limit,
        "tunings": now.response.tunings,
        "solved": doc.loudspeaker_is_solved(&study.name, &solves).ok()?,
        "out_of_date": doc.loudspeaker_is_out_of_date(&study.name, &solves).ok()?,
    }))
}

/// The units of every answer here.
fn units() -> Value {
    json!({
        "frequency": "Hz", "level": "dB", "phase": "°", "group_delay": "ms", "impedance": "Ω",
        "excursion": "mm", "port_speed": "m/s", "volume": "L", "voltage": "V", "distance": "mm",
        "pressure": "Pa", "movement": "mm", "panel_speed": "mm/s", "power": "dB",
    })
}

/// The `loudspeaker_box` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct BoxQuery {
    study: String,
    /// Values to look at in place of the study's, before a command keeps
    /// them.
    #[serde(default)]
    loudspeaker: Option<Value>,
}

/// The study's values, or those given in their place, checked.
fn values_to_see<K: Kernel>(
    doc: &Document<K>,
    study: &SimulationStudy,
    given: Option<&Value>,
) -> Result<StudyLoudspeaker, ApiError> {
    let Some(given) = given else {
        return Ok(study.loudspeaker.clone());
    };
    let values = parsed(doc, study, given.clone())?;
    values.check(study).map_err(ApiError)?;
    Ok(values)
}

/// The `loudspeaker_box` query: the drivers with what each side of them
/// opens to, the chambers and ports found, Box Response and the usual boxes
/// for each driver. A box that is not one answers `problem` with the place of
/// the leak.
pub(super) fn box_json<K: Kernel>(doc: &Document<K>, query: &BoxQuery) -> Result<Value, ApiError> {
    let name = &query.study;
    let study = doc.simulation_study(name)?;
    if study.kind != StudyKind::Loudspeaker {
        return Err(ApiError(format!("{name} is not a loudspeaker study")));
    }
    let values = values_to_see(doc, study, query.loudspeaker.as_ref())?;
    let mut answer = json!({
        "study": name,
        "values": values,
        "units": units(),
        "limits": LIMITS,
    });
    let drivers = doc.loudspeaker_drivers(name);
    if let Ok(drivers) = &drivers {
        answer["drivers"] = drivers
            .iter()
            .map(|driver| {
                json!({
                    "name": driver.name,
                    "component": driver.component,
                    "occurrence": driver.occurrence,
                    "kind": driver.given.kind,
                    "has_cone": !driver.given.cone.is_empty(),
                    "measured_level": driver.given.response.is_some(),
                    "measured_impedance": driver.given.impedance.is_some(),
                })
            })
            .collect();
    }
    match doc.loudspeaker_box_with(name, &values) {
        Ok(now) => {
            answer["found"] = json!(true);
            answer["problem"] = Value::Null;
            for (row, sides) in answer["drivers"]
                .as_array_mut()
                .into_iter()
                .flatten()
                .zip(&now.air.drivers)
            {
                row["front"] = json!(sides.front);
                row["rear"] = json!(sides.rear);
            }
            answer["air"] = json!(*now.air);
            answer["response"] = json!(now.response);
        }
        Err(AirProblem { text, at, width }) => {
            answer["found"] = json!(false);
            answer["problem"] = json!({"text": text, "at": at, "width": width});
        }
    }
    answer["suggested"] = match doc.loudspeaker_suggestions(name) {
        Ok(found) => found
            .into_iter()
            .map(|(driver, boxes)| json!({"driver": driver, "boxes": boxes}))
            .collect(),
        Err(_) => json!([]),
    };
    Ok(answer)
}

/// The `loudspeaker_crossover` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct CrossoverQuery {
    study: String,
    /// `box` (Box Response, when left out) or `radiation`.
    #[serde(default)]
    basis: Basis,
    /// Ways to look at in place of the study's, before a command keeps them.
    #[serde(default)]
    ways: Option<Value>,
}

fn part_json(part: &CrossoverPart) -> Value {
    let mut row = json!(part);
    row["name"] = json!(part_name(part));
    row
}

/// The target of Fit to Target over its range, dB: at its own level, else at
/// the mean of what is played there.
fn target_json(values: &StudyLoudspeaker, frequencies: &[f64], played: &[f64]) -> Value {
    let fit = &values.fit;
    let target = Target {
        level: fit.level,
        slope: fit.slope,
        curve: None,
    };
    let shape = |f: f64| target.shape(f, fit.from, fit.to);
    let within = |f: f64| (fit.from..=fit.to).contains(&f);
    let above: Vec<f64> = frequencies
        .iter()
        .zip(played)
        .filter(|(f, _)| within(**f))
        .map(|(f, own)| own - shape(*f))
        .collect();
    let middle = fit
        .level
        .unwrap_or_else(|| above.iter().sum::<f64>() / above.len().max(1) as f64);
    let largest = above
        .iter()
        .map(|own| (own - middle).abs())
        .fold(0.0, f64::max);
    let curve: Vec<Option<f64>> = frequencies
        .iter()
        .map(|f| within(*f).then(|| middle + shape(*f)))
        .collect();
    json!({"level": middle, "curve": curve, "largest_difference": largest})
}

/// The `loudspeaker_crossover` query: the ways with their passive parts and
/// the curves through them, by Box Response or by the solved radiation.
pub(super) fn crossover_json<K: Kernel>(
    doc: &Document<K>,
    query: &CrossoverQuery,
) -> Result<Value, ApiError> {
    let name = &query.study;
    let refused = refused(name);
    let study = doc.simulation_study(name)?;
    let mut values = study.loudspeaker.clone();
    if let Some(ways) = &query.ways {
        values.ways = values_to_see(doc, study, Some(&json!({"ways": ways})))?.ways;
    }
    let values = &values;
    let now = doc
        .loudspeaker_box_with(name, values)
        .map_err(|p| refused(p.text))?;
    let setup = box_setup(values, &now.drivers, &now.air).map_err(&refused)?;
    let mut answer = json!({
        "study": name,
        "basis": query.basis,
        "ways": values.ways,
        "parts": crossover_parts(values, &setup)
            .map_err(&refused)?
            .iter()
            .map(part_json)
            .collect::<Vec<_>>(),
        "listed_parts": values.listed_parts,
        "least_impedance": values.fit.least_impedance,
        "units": units(),
    });
    let mut put = |frequencies: &[f64], level: &[f64], phase: &[f64], ways: Value, z: Value| {
        answer["frequencies"] = json!(frequencies);
        answer["level"] = json!(level);
        answer["phase"] = json!(phase);
        answer["way_curves"] = ways;
        answer["impedance"] = z;
        answer["target"] = target_json(values, frequencies, level);
    };
    match query.basis {
        Basis::Box => {
            let own = &now.response;
            put(
                &own.frequencies,
                &own.level,
                &own.phase,
                json!(own.ways),
                json!(own.impedance),
            );
        }
        Basis::Radiation => {
            let solves = doc.loudspeaker_solves(name, None)?;
            let own = doc
                .loudspeaker_outside_sound_with(name, values, &now, &solves)?
                .ok_or_else(|| refused("the sound around the box is not solved".to_owned()))?;
            put(
                &own.sound.frequencies,
                &own.sound.level,
                &own.sound.phase,
                json!(own.ways),
                json!(own.impedance),
            );
        }
    }
    Ok(answer)
}

/// The `loudspeaker_estimate` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct EstimateQuery {
    study: String,
    /// Whether the GPU may be used (the user's preference; true when left
    /// out).
    #[serde(default)]
    gpu: Option<bool>,
}

/// The `loudspeaker_estimate` query: about how long the sound around the box
/// takes to solve, how, and the memory it needs.
pub(super) fn estimate_json<K: Kernel>(
    doc: &Document<K>,
    query: &EstimateQuery,
) -> Result<Value, ApiError> {
    let found = doc.loudspeaker_estimate(&query.study, query.gpu.unwrap_or(true))?;
    let rows: Vec<Value> = found
        .frequencies
        .iter()
        .map(|own| {
            json!({
                "frequency": own.frequency,
                "elements": own.elements,
                "method": match own.method {
                    Method::Auto => "auto",
                    Method::Direct => "direct",
                    Method::Iterative => "iterative",
                },
                "memory": own.memory,
                "seconds": own.seconds,
            })
        })
        .collect();
    Ok(json!({
        "study": query.study,
        "seconds": found.seconds,
        "memory": found.frequencies.iter().map(|own| own.memory).max().unwrap_or(0),
        "elements": found.frequencies.iter().map(|own| own.elements).max().unwrap_or(0),
        "device": found.device,
        "symmetries": found.symmetries,
        "frequencies": rows,
    }))
}

/// What the results tell besides the curves: `inside` and `outside`, each
/// null while it is not solved.
fn solved_value(
    study: &str,
    values: &StudyLoudspeaker,
    now: &StudyBox,
    solves: &Solves,
) -> Result<Value, ApiError> {
    let words = refused(study);
    let setup = box_setup(values, &now.drivers, &now.air).map_err(&words)?;
    let mut answer = json!({
        "analysis": "loudspeaker",
        "box": now.response,
        "inside": null,
        "outside": null,
        // The crossover's parts, each with the name of its way.
        "parts": crossover_parts(values, &setup)
            .map_err(&words)?
            .iter()
            .map(|part| {
                let mut row = part_json(part);
                row["of"] = json!(values.ways.get(part.way).map(|way| &way.name));
                row
            })
            .collect::<Vec<_>>(),
        "units": units(),
        "limits": LIMITS,
    });
    if let Some(inside) = &solves.inside {
        let own = inside_sound(values, &setup, &now.drivers, inside).map_err(&words)?;
        let mut value = json!(own);
        value["walls_moved"] = json!(inside.walls_moved);
        value["standing_waves"] = json!(inside.standing);
        value["air_resonances"] = json!(inside.open);
        value["wall_modes"] = json!(inside.walls);
        value["elements"] = json!(inside.elements);
        value["notes"] = json!(inside.notes);
        answer["inside"] = value;
    }
    if let Some(outside) = &solves.outside {
        let own = outside_sound(
            values,
            &setup,
            &now.drivers,
            solves.inside.as_deref(),
            outside,
        )
        .map_err(&words)?;
        let mut value = own.map_or_else(
            || json!({}),
            |own| {
                let mut value = json!(own.sound);
                value["ways"] = json!(own.ways);
                value["impedance"] = json!(own.impedance);
                value
            },
        );
        value["solved"] = json!(outside.done());
        value["wanted"] = json!(outside.wanted.len());
        value["complete"] = json!(outside.is_complete());
        value["pictures_up_to"] = json!(outside.pictured_up_to());
        value["distances"] = json!(outside.distances.map(|d| d * 1e3));
        value["notes"] = json!(outside.notes);
        answer["outside"] = value;
    }
    Ok(answer)
}

/// The `simulation_results` of a loudspeaker study: Box Response as the
/// design is now, with the solves that are current.
pub(super) fn results_json<K: Kernel>(
    doc: &Document<K>,
    study: &str,
    load_case: Option<&str>,
    at: Option<[f64; 3]>,
    cache: Option<&str>,
) -> Result<Value, ApiError> {
    if load_case.is_some() {
        return Err(ApiError(format!("{study} has no load cases")));
    }
    if at.is_some() {
        return Err(ApiError(format!(
            "{study} has nothing to probe: its pictures are asked for by frequency"
        )));
    }
    let folder = cache.map(ResultsFolder::new);
    let now = doc
        .loudspeaker_box(study)
        .map_err(|p| refused(study)(p.text))?;
    let solves = doc.loudspeaker_solves(study, folder.as_ref())?;
    let values = &doc.simulation_study(study)?.loudspeaker;
    let mut answer = solved_value(study, values, &now, &solves)?;
    answer["study"] = json!(study);
    answer["solved"] = json!(true);
    answer["current"] = json!(true);
    answer["complete"] = json!(doc.loudspeaker_is_solved(study, &solves)?);
    answer["out_of_date"] = json!(doc.loudspeaker_is_out_of_date(study, &solves)?);
    Ok(answer)
}

/// Why a loudspeaker study has no `simulation_field`.
pub(super) fn no_field(study: &str) -> ApiError {
    ApiError(format!(
        "{study} is a loudspeaker study: loudspeaker_picture gives its pictures by frequency"
    ))
}

/// What a picture shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Picture {
    /// The chambers and ports found.
    Chambers,
    /// The sound pressure in a section through the air inside.
    Air,
    /// The same at the walls.
    AirAtWalls,
    /// How the walls move.
    Walls,
    /// The sound pressure in a plane around the box.
    Around,
    /// The same on the box's outside.
    OnTheBox,
}

/// The `loudspeaker_picture` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PictureQuery {
    study: String,
    show: Picture,
    /// Hz: the nearest solved one is shown.
    #[serde(default)]
    frequency: Option<f64>,
    /// The plane of `air` and `around`; left out: upright through the middle,
    /// the way the first driver looks that looks to a side.
    #[serde(default)]
    section: Option<SectionInput>,
    /// Of `around`: how far from the plane's middle it goes, mm.
    #[serde(default)]
    reach: Option<f64>,
    /// Of `chambers`: values to look at in place of the study's, as in
    /// `loudspeaker_box`.
    #[serde(default)]
    loudspeaker: Option<Value>,
}

fn shown_json(shown: &Shown) -> Value {
    let loudest = shown.values.iter().map(|p| p.norm()).fold(0.0, f64::max);
    json!({
        "points": shown.points.as_flattened(),
        "triangles": shown.triangles.as_flattened(),
        "real": shown.values.iter().map(|p| p.re).collect::<Vec<_>>(),
        "imaginary": shown.values.iter().map(|p| p.im).collect::<Vec<_>>(),
        "largest": loudest,
        "largest_level": if loudest > 0.0 { Some(level(Complex::new(loudest, 0.0))) } else { None },
    })
}

/// The section asked for, else an upright one through the middle of
/// `points` along the look of the first driver that looks to a side.
fn section_plane(
    values: &StudyLoudspeaker,
    now: &StudyBox,
    input: Option<&SectionInput>,
    points: &[[f64; 3]],
) -> Result<([f64; 3], [f64; 3]), ApiError> {
    if let Some(input) = input {
        return plane_of(input, points);
    }
    let up = values.air_and_walls.up;
    // Of a look near the way up nothing is left to stand the plane on.
    let across = |look: [f64; 3]| -> Option<[f64; 3]> {
        let size = |v: [f64; 3]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
        let normal = [
            up[1] * look[2] - up[2] * look[1],
            up[2] * look[0] - up[0] * look[2],
            up[0] * look[1] - up[1] * look[0],
        ];
        (size(normal) > 0.4 * size(up) * size(look)).then_some(normal)
    };
    let normal = now
        .drivers
        .iter()
        .filter_map(|driver| {
            let cone = driver.given.cone.first()?;
            Some(driver.placement.apply_vector(cone.normal))
        })
        // A box that only fires up or down: as the design stands.
        .chain([[0.0, -1.0, 0.0], [0.0, 0.0, 1.0]])
        .find_map(across)
        .unwrap_or([1.0, 0.0, 0.0]);
    plane_of(
        &SectionInput {
            normal,
            origin: None,
            share: None,
        },
        points,
    )
}

/// The `loudspeaker_picture` query: triangles with a phasor (Pa) at each
/// point, or of the walls with a phasor of each axis' movement (mm), so that
/// a picture can be played: what is seen at a phase is the real part of the
/// phasor turned by it.
pub(super) fn picture_json<K: Kernel>(
    doc: &Document<K>,
    query: &PictureQuery,
) -> Result<Value, ApiError> {
    let name = &query.study;
    let words = refused(name);
    let study = doc.simulation_study(name)?;
    let given = query.loudspeaker.as_ref();
    if given.is_some() && query.show != Picture::Chambers {
        return Err(words(
            "only the chambers can be shown with other values than the study's".to_owned(),
        ));
    }
    let now = doc
        .loudspeaker_box_with(name, &values_to_see(doc, study, given)?)
        .map_err(|p| words(p.text))?;
    let values = &study.loudspeaker;
    if query.show == Picture::Chambers {
        let chambers: Vec<Value> = now
            .air
            .chambers
            .iter()
            .map(|chamber| {
                json!({
                    "points": chamber.surface.points.as_flattened(),
                    "triangles": chamber.surface.triangles.as_flattened(),
                    "volume": chamber.volume * 1e-6,
                })
            })
            .collect();
        return Ok(json!({"study": name, "show": "chambers", "chambers": chambers}));
    }
    let solves = doc.loudspeaker_solves(name, None)?;
    let wanted = query
        .frequency
        .ok_or_else(|| words("the picture needs a frequency".to_owned()))?;
    if !(wanted.is_finite() && wanted > 0.0) {
        return Err(words("the frequency must be above zero".to_owned()));
    }
    let around = matches!(query.show, Picture::Around | Picture::OnTheBox);
    let (mut answer, frequency) = if around {
        let own = doc
            .loudspeaker_outside_sound(name, &now, &solves)?
            .ok_or_else(|| words("the sound around the box is not solved".to_owned()))?;
        outside_picture(query, values, &now, &solves, &own)?
    } else {
        let inside = solves
            .inside
            .as_ref()
            .ok_or_else(|| words("the air inside the box is not solved".to_owned()))?;
        let own = doc.loudspeaker_inside_sound(name, &now, inside)?;
        let at = inside.at(wanted);
        (
            inside_picture(query, values, &now, inside, &own, at)?,
            inside.frequencies[at],
        )
    };
    answer["study"] = json!(name);
    answer["frequency"] = json!(frequency);
    Ok(answer)
}

fn inside_picture(
    query: &PictureQuery,
    values: &StudyLoudspeaker,
    now: &StudyBox,
    inside: &mitcad_model::simulation::loudspeaker_inside::InsideResults,
    sound: &InsideSound,
    at: usize,
) -> Result<Value, ApiError> {
    let view = &inside.view;
    let drive = &sound.drives[at];
    if query.show == Picture::Walls {
        if !inside.walls_moved {
            return Err(refused(&query.study)(
                "the walls were solved as if of stone: they do not move".to_owned(),
            ));
        }
        let moved = inside.wall_movement(at, drive);
        let points: Vec<[f64; 3]> = view.wall_nodes.iter().map(|p| p.map(f64::from)).collect();
        let part =
            |of: fn(&Complex) -> f64| -> Vec<f64> { moved.iter().flatten().map(of).collect() };
        // The longest the phasor of a point gets over a period.
        let size: Vec<f64> = moved
            .iter()
            .map(|u| u.iter().map(Complex::norm_sqr).sum::<f64>().sqrt())
            .collect();
        return Ok(json!({
            "show": "walls",
            "points": points.as_flattened(),
            "triangles": view.wall_triangles.as_flattened(),
            "real": part(|z| z.re),
            "imaginary": part(|z| z.im),
            "size": size,
            "largest": size.iter().copied().fold(0.0, f64::max),
        }));
    }
    let pressure = inside.pressure(at, drive);
    if query.show == Picture::AirAtWalls {
        let mut answer = shown_json(&outside(&view.nodes, &view.tets, &pressure));
        answer["show"] = json!("air_at_walls");
        return Ok(answer);
    }
    let points: Vec<[f64; 3]> = view.nodes.iter().map(|p| p.map(f64::from)).collect();
    let (origin, normal) = section_plane(values, now, query.section.as_ref(), &points)?;
    let mut answer = shown_json(&section(&view.nodes, &view.tets, &pressure, origin, normal));
    answer["show"] = json!("air");
    answer["section"] = json!({"origin": origin, "normal": normal});
    Ok(answer)
}

fn outside_picture(
    query: &PictureQuery,
    values: &StudyLoudspeaker,
    now: &StudyBox,
    solves: &Solves,
    sound: &OutsideSound,
) -> Result<(Value, f64), ApiError> {
    /// Points across the plane around the box.
    const ACROSS: usize = 72;
    let words = refused(&query.study);
    let none = || words("no picture can be made around the box at so high a frequency".to_owned());
    let outside = solves.outside.as_ref().ok_or_else(none)?;
    let at = outside
        .pictured(query.frequency.unwrap_or(0.0))
        .ok_or_else(none)?;
    let frequency = outside.frequencies()[at];
    let (points, triangles, pressure) = outside
        .on_the_box(&sound.heard, &sound.volts, at)
        .ok_or_else(none)?;
    if query.show == Picture::OnTheBox {
        // One value to a triangle: its corners are its own.
        let mut shown = Shown::default();
        for (triangle, value) in triangles.iter().zip(&pressure) {
            let first = shown.points.len() as u32;
            shown
                .points
                .extend(triangle.map(|node| points[node as usize]));
            shown.values.extend([*value; 3]);
            shown.triangles.push([first, first + 1, first + 2]);
        }
        let mut answer = shown_json(&shown);
        answer["show"] = json!("on_the_box");
        return Ok((answer, frequency));
    }
    let (origin, normal) = section_plane(values, now, query.section.as_ref(), &points)?;
    let farthest = points
        .iter()
        .map(|p| {
            (0..3)
                .map(|k| (p[k] - origin[k]).powi(2))
                .sum::<f64>()
                .sqrt()
        })
        .fold(0.0, f64::max);
    let reach = query.reach.unwrap_or(3.0 * farthest);
    if !(reach.is_finite() && reach > 0.0 && reach <= 1e5) {
        return Err(words(
            "the picture goes from above zero to at most 100 m around the box".to_owned(),
        ));
    }
    let (places, cells) = plane(origin, normal, reach, ACROSS);
    let is_open = open_places(points, triangles, &places);
    let open: Vec<[f64; 3]> = places
        .iter()
        .zip(&is_open)
        .filter(|(_, open)| **open)
        .map(|(p, _)| *p)
        .collect();
    let mut found = outside
        .around(&sound.heard, &sound.volts, at, &open, &Control::none())
        .map_err(&words)?
        .into_iter();
    let every: Vec<Option<Complex>> = is_open
        .iter()
        .map(|open| if *open { found.next().flatten() } else { None })
        .collect();
    let mut answer = shown_json(&known(&places, &cells, &every));
    answer["show"] = json!("around");
    answer["section"] = json!({"origin": origin, "normal": normal, "reach": reach});
    Ok((answer, frequency))
}

/// Which page Save Response writes.
#[derive(Debug, Clone, Copy, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum PageInput {
    #[default]
    BoxResponse,
    AirAndWalls,
    Radiation,
}

impl PageInput {
    fn page(self) -> ResponsePage {
        match self {
            Self::BoxResponse => ResponsePage::Box,
            Self::AirAndWalls => ResponsePage::Inside,
            Self::Radiation => ResponsePage::Outside,
        }
    }
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum LoudspeakerCommand {
        // A port's length for a tuning, put into the design's parameter.
        "tune_loudspeaker" => TuneLoudspeaker {
            name: String,
            port: String,
            frequency: f64,
        },
        // Fit to Target.
        "fit_loudspeaker" => FitLoudspeaker {
            name: String,
            #[serde(default)]
            basis: Basis,
        },
        // The crossover's passive parts among the purchased items.
        "list_loudspeaker_parts" => ListLoudspeakerParts {
            name: String,
        },
        // Save Response.
        "save_loudspeaker_response" => SaveLoudspeakerResponse {
            name: String,
            #[serde(default)]
            page: PageInput,
            /// Degrees to the side, negative to the left, and up: the
            /// radiation there too.
            #[serde(default)]
            horizontal: Vec<f64>,
            #[serde(default)]
            vertical: Vec<f64>,
            path: String,
            /// Nothing is written: the answer tells which files would be.
            #[serde(default)]
            dry_run: bool,
        },
    }
}

/// The name the files of Save Response start with: the one given without the
/// ending of such a file, any other dot being a part of the name.
fn response_stem(name: &str) -> &str {
    match name.rsplit_once('.') {
        Some((stem, ending))
            if ["frd", "zma", "txt"]
                .iter()
                .any(|own| ending.eq_ignore_ascii_case(own)) =>
        {
            stem
        }
        _ => name,
    }
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: LoudspeakerCommand,
) -> Result<Value, ApiError> {
    Ok(match command {
        LoudspeakerCommand::TuneLoudspeaker {
            name,
            port,
            frequency,
        } => json!(doc.tune_loudspeaker(&name, &port, frequency)?),
        LoudspeakerCommand::FitLoudspeaker { name, basis } => {
            let mut answer = json!(doc.fit_loudspeaker(&name, basis)?);
            answer["ways"] = json!(doc.simulation_study(&name)?.loudspeaker.ways);
            answer
        }
        LoudspeakerCommand::ListLoudspeakerParts { name } => {
            let parts: Vec<Value> = doc
                .list_loudspeaker_parts(&name)?
                .into_iter()
                .map(|(name, quantity)| json!({"name": name, "quantity": quantity}))
                .collect();
            json!({"parts": parts})
        }
        LoudspeakerCommand::SaveLoudspeakerResponse {
            name,
            page,
            horizontal,
            vertical,
            path,
            dry_run,
        } => {
            let angles: Vec<(bool, f64)> = horizontal
                .into_iter()
                .map(|degrees| (false, degrees))
                .chain(vertical.into_iter().map(|degrees| (true, degrees)))
                .collect();
            let files = doc.loudspeaker_files(&name, page.page(), &angles)?;
            let path = Path::new(&path);
            let name = path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            let stem = response_stem(&name);
            if stem.is_empty() {
                return Err(ApiError("the file needs a name".to_owned()));
            }
            let places: Vec<_> = files
                .iter()
                .map(|file| path.with_file_name(format!("{stem}{}", file.suffix)))
                .collect();
            let there: Vec<_> = places
                .iter()
                .filter(|own| own.exists())
                .map(|own| own.to_string_lossy().into_owned())
                .collect();
            if !dry_run {
                for (own, file) in places.iter().zip(&files) {
                    std::fs::write(own, &file.text)
                        .map_err(|e| ApiError(format!("cannot write {}: {e}", own.display())))?;
                }
            }
            let places: Vec<_> = places.iter().map(|own| own.to_string_lossy()).collect();
            json!({"files": places, "existing": there})
        }
    })
}

/// A loudspeaker study's solve prepared on the document's thread.
pub(super) struct LoudspeakerSolve {
    study: String,
    values: StudyLoudspeaker,
    now: StudyBox,
    prepared: PreparedLoudspeaker,
}

impl LoudspeakerSolve {
    pub(super) fn prepare<K: Kernel>(
        doc: &Document<K>,
        name: &str,
        folder: Option<&ResultsFolder>,
        vtk: bool,
        gpu: bool,
    ) -> Result<Self, ApiError> {
        if vtk {
            return Err(ApiError(format!(
                "{name} writes no VTK file: its results are over its frequencies"
            )));
        }
        let mut prepared = doc.prepare_loudspeaker_solve(name, folder)?;
        if let PreparedLoudspeaker::Job(job) = &mut prepared {
            job.set_gpu(gpu);
        }
        Ok(Self {
            study: name.to_owned(),
            values: doc.simulation_study(name)?.loudspeaker.clone(),
            now: doc
                .loudspeaker_box(name)
                .map_err(|p| refused(name)(p.text))?,
            prepared,
        })
    }

    /// Lets the sound around the box end at the first frequency solved after
    /// so long.
    pub(super) fn stop_after(&mut self, time: std::time::Duration) {
        if let PreparedLoudspeaker::Job(job) = &mut self.prepared {
            job.set_stop_after(time);
        }
    }

    /// The answer of `solve_simulation_study` without the study's name. One
    /// stopped while the sound around the box is solved answers with what it
    /// has, `stopped` true.
    pub(super) fn run(&self) -> Result<Value, ApiError> {
        let report = match &self.prepared {
            PreparedLoudspeaker::Current(report) => report.clone(),
            PreparedLoudspeaker::Job(job) => job.run().map_err(ApiError)?,
        };
        let mut answer = solved_value(&self.study, &self.values, &self.now, &report.solves)?;
        answer["from_cache"] = json!(report.from_cache);
        answer["stopped"] = json!(report.stopped);
        answer["complete"] = json!(!report.stopped);
        let files: Vec<_> = report.files.iter().map(|f| f.to_string_lossy()).collect();
        if let Some(file) = files.last() {
            answer["file"] = json!(file);
            answer["files"] = json!(files);
        }
        Ok(answer)
    }

    pub(super) fn cancel(&self) {
        if let PreparedLoudspeaker::Job(job) = &self.prepared {
            job.cancel();
        }
    }

    /// The stage is `mesh` or `solve`; `loudspeaker` tells which part it is
    /// of.
    pub(super) fn progress(&self) -> Value {
        let PreparedLoudspeaker::Job(job) = &self.prepared else {
            return json!({"stage": null, "fraction": 1.0});
        };
        let Some(now) = job.progress() else {
            return json!({"stage": null, "fraction": 0.0});
        };
        let (stage, part) = match now.stage {
            LoudspeakerStage::Reading => ("mesh", "reading"),
            LoudspeakerStage::MeshingAir => ("mesh", "meshing_air"),
            LoudspeakerStage::MeshingWalls => ("mesh", "meshing_walls"),
            LoudspeakerStage::Walls => ("solve", "walls"),
            LoudspeakerStage::Air => ("solve", "air"),
            LoudspeakerStage::MeshingOutside => ("mesh", "meshing_outside"),
            LoudspeakerStage::Radiation => ("solve", "radiation"),
        };
        json!({
            "stage": stage,
            "fraction": now.fraction,
            "loudspeaker": {
                "part": part,
                "seconds_left": now.seconds_left,
                "frequency": now.frequency,
                "solved": now.solved,
                "wanted": now.wanted,
            },
        })
    }
}

/// Rows of a two-column table.
fn rows(list: Vec<(&str, String)>) -> Vec<Vec<String>> {
    list.into_iter()
        .map(|(name, value)| vec![name.to_owned(), escape(&value)])
        .collect()
}

/// The bodies with the values of their materials the walls move by.
fn bodies_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let or_none = |text: Option<String>| text.unwrap_or_else(|| "not given".to_owned());
    let bodies: Vec<Vec<String>> = setup
        .bodies
        .iter()
        .map(|body| {
            let own = &body.properties;
            vec![
                escape(&body.name),
                escape(&body.material),
                or_none(own.youngs_modulus.map(|v| units.stress.text(v))),
                or_none(own.poissons_ratio.map(number)),
                or_none(own.loss_factor.map(number)),
                units.density.text(body.density),
                escape(body.source.as_deref().unwrap_or("–")),
            ]
        })
        .collect();
    out.push_str("<h3>Bodies and materials</h3>\n");
    table(
        out,
        &[
            "Body",
            "Material",
            "Young's modulus",
            "Poisson's ratio",
            "Loss factor",
            "Density",
            "Source",
        ],
        &bodies,
    );
}

/// The drivers' data as they are given, a column for each component.
fn drivers_html(out: &mut String, drivers: &[StudyDriver]) {
    let mut own: Vec<(&StudyDriver, String)> = Vec::new();
    for driver in drivers {
        let known = own
            .iter()
            .position(|(one, _)| one.component == driver.component);
        if let Some(at) = known {
            own[at].1.push_str(", ");
            own[at].1.push_str(&driver.name);
        } else {
            own.push((driver, driver.name.clone()));
        }
    }
    if own.is_empty() {
        return;
    }
    let mut header = vec!["Value"];
    header.extend(own.iter().map(|(_, names)| names.as_str()));
    let mut list: Vec<Vec<String>> = Vec::new();
    let mut put = |name: &str, of: &dyn Fn(&DriverGiven) -> Option<String>| {
        let cells: Vec<Option<String>> = own.iter().map(|(driver, _)| of(&driver.given)).collect();
        if cells.iter().any(Option::is_some) {
            let mut row = vec![escape(name)];
            row.extend(
                cells
                    .into_iter()
                    .map(|cell| escape(&cell.unwrap_or_default())),
            );
            list.push(row);
        }
    };
    put("Kind", &|given| {
        let kind = match given.kind {
            DriverKind::Driver => "driver",
            DriverKind::PassiveRadiator => "passive radiator",
        };
        Some(kind.to_owned())
    });
    for def in &VALUES {
        put(def.name, &|given| {
            let value = number(*given.values.get(def.key)?);
            Some(if def.unit.is_empty() {
                value
            } else {
                format!("{value} {}", def.unit)
            })
        });
    }
    put("Closed at the back", &|given| {
        given.closed_back.then(|| "yes".to_owned())
    });
    let measured = |curve: Option<&MeasuredCurve>| {
        curve.map(|own| {
            own.used_above.map_or_else(
                || "only compared with".to_owned(),
                |from| format!("used above {} Hz", number(from)),
            )
        })
    };
    put("Measured level", &|given| measured(given.response.as_ref()));
    put("Measured impedance", &|given| {
        measured(given.impedance.as_ref())
    });
    put("Source", &|given| given.source.clone());
    out.push_str("<h3>Drivers</h3>\n");
    table(out, &header, &list);
}

/// The ports, the damping material and the driver groups.
fn parts_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let own = &setup.study.loudspeaker;
    let ports: Vec<Vec<String>> = own
        .ports
        .iter()
        .map(|port| {
            let length = match (port.length, &port.parameter) {
                (Some(length), _) => format!("{}, typed", units.length.text(length)),
                (None, Some(parameter)) => format!("as drawn, by the parameter {parameter}"),
                (None, None) => "as drawn".to_owned(),
            };
            vec![escape(&port.name), escape(&length)]
        })
        .collect();
    if !ports.is_empty() {
        out.push_str("<h3>Ports</h3>\n");
        table(out, &["Port", "Length"], &ports);
    }
    let damping: Vec<Vec<String>> = own
        .damping
        .iter()
        .map(|damping| {
            let mut bodies = setup.study.bodies.iter().zip(&setup.bodies);
            let body = bodies.find(|(own, _)| **own == damping.body);
            let material = match damping.material {
                DampingMaterial::Wool => "wool",
                DampingMaterial::Foam => "foam",
                DampingMaterial::Felt => "felt",
                DampingMaterial::Other { .. } => "another one",
            };
            vec![
                escape(body.map_or("–", |(_, named)| named.name.as_str())),
                material.to_owned(),
                format!("{} N·s/m⁴", number(damping.material.flow_resistivity())),
            ]
        })
        .collect();
    if !damping.is_empty() {
        out.push_str("<h3>Damping material</h3>\n");
        table(out, &["Body", "Material", "Flow resistivity"], &damping);
    }
    let groups: Vec<Vec<String>> = own
        .ways
        .iter()
        .map(|way| {
            let names: Vec<&str> = way
                .drivers
                .iter()
                .map(|wanted| {
                    let mut drivers = setup.extras.drivers.iter();
                    drivers
                        .find(|driver| driver.occurrence == *wanted)
                        .map_or("–", |driver| driver.name.as_str())
                })
                .collect();
            let joined = match (names.len(), way.series) {
                (0 | 1, _) => "",
                (_, true) => "one after another",
                (_, false) => "side by side",
            };
            vec![
                escape(&way.name),
                escape(&names.join(", ")),
                joined.to_owned(),
                way.amplifier.to_string(),
                units.length.text(way.wire),
            ]
        })
        .collect();
    if !groups.is_empty() {
        out.push_str("<h3>Driver groups</h3>\n");
        table(
            out,
            &[
                "Driver group",
                "Drivers",
                "Joined",
                "Amplifier",
                "Coil wire",
            ],
            &groups,
        );
    }
}

/// A loudspeaker study's set-up in the report.
pub(super) fn setup_html(out: &mut String, setup: &ReportSetup, units: &Units) {
    let own = &setup.study.loudspeaker;
    bodies_html(out, setup, units);
    drivers_html(out, &setup.extras.drivers);
    parts_html(out, setup, units);
    let q = |q: f64| {
        if q > 0.0 {
            number(q)
        } else {
            "none".to_owned()
        }
    };
    let yes = |on: bool| if on { "yes" } else { "no" }.to_owned();
    let along = |v: [f64; 3]| format!("({})", v.map(number).join(", "));
    let mut list = vec![
        ("Voltage", format!("{} V", number(own.voltage))),
        ("Distance", units.length.text(own.distance)),
        (
            "Box Response",
            if own.in_wall {
                "in a large wall"
            } else {
                "in the open"
            }
            .to_owned(),
        ),
        ("Q by absorption", q(own.losses.absorption)),
        ("Q by leaks", q(own.losses.leak)),
        ("Q by the ports' friction", q(own.losses.port)),
        ("Air temperature", format!("{} °C", number(own.temperature))),
        ("The way up", along(own.air_and_walls.up)),
        (
            "The way to the listener",
            own.listening
                .map_or_else(|| "where the first driver looks".to_owned(), along),
        ),
        ("Air and Walls", yes(own.air_and_walls.solve)),
    ];
    if own.air_and_walls.solve {
        list.extend([
            (
                "Air and Walls up to",
                format!("{} Hz", number(own.air_and_walls.highest)),
            ),
            ("The walls move", yes(own.air_and_walls.walls_move)),
            (
                "The box stands",
                match own.air_and_walls.standing {
                    Standing::Feet => "on feet",
                    Standing::Floor => "on its whole bottom",
                    Standing::Free => "nowhere: it hangs softly",
                }
                .to_owned(),
            ),
        ]);
    }
    list.push(("Radiation", yes(own.radiation.solve)));
    if own.radiation.solve {
        list.extend([
            (
                "Radiation from and to",
                format!(
                    "{} to {} Hz, {} to an octave",
                    number(own.radiation.lowest),
                    number(own.radiation.highest),
                    own.radiation.per_octave
                ),
            ),
            (
                "Directivity",
                format!(
                    "every {}° at {}",
                    number(own.radiation.angle_step),
                    units.length.text(own.radiation.distance)
                ),
            ),
            (
                "Surroundings",
                match own.surroundings {
                    Surroundings::Open => "in the open",
                    Surroundings::Floor => "on a large floor",
                    Surroundings::Wall => "against a large wall",
                    Surroundings::FloorAndWall => "on a floor and against a wall",
                }
                .to_owned(),
            ),
        ]);
    }
    out.push_str("<h3>Settings</h3>\n");
    table(out, &["Setting", "Value"], &rows(list));
    let filters = filter_rows(&own.ways);
    if !filters.is_empty() {
        out.push_str("<h3>Filters</h3>\n");
        table(out, &["Driver group", "Filter", "Values"], &filters);
        out.push_str("<h3>Fit to Target</h3>\n");
        table(out, &["Setting", "Value"], &rows(target_rows(&own.fit)));
    }
}

/// The target the filters are fitted to, and the values their parts are sold
/// in.
fn target_rows(fit: &StudyFit) -> Vec<(&'static str, String)> {
    let sold = |values: SoldValues| {
        match values {
            SoldValues::E12 => "E12",
            SoldValues::E24 => "E24",
            SoldValues::Exact => "exact",
        }
        .to_owned()
    };
    vec![
        (
            "Target from and to",
            format!("{} to {} Hz", number(fit.from), number(fit.to)),
        ),
        (
            "Slope",
            if fit.slope == 0.0 {
                "flat".to_owned()
            } else {
                format!("{} dB per octave", number(fit.slope))
            },
        ),
        (
            "Level in the middle",
            fit.level.map_or_else(
                || "as loud as the drivers can follow".to_owned(),
                |level| format!("{} dB", number(level)),
            ),
        ),
        (
            "Lowest impedance allowed",
            fit.least_impedance
                .map_or_else(|| "any".to_owned(), |z| format!("{} Ω", number(z))),
        ),
        ("Resistors", sold(fit.resistors)),
        ("Coils", sold(fit.coils)),
        ("Capacitors", sold(fit.capacitors)),
    ]
}

/// The crossover's filters as the user set them, the active ones and a turned
/// polarity too, which are no parts to buy.
fn filter_rows(ways: &[StudyWay]) -> Vec<Vec<String>> {
    let pass = |family: FilterFamily, order: u32, at: String| {
        let family = match family {
            FilterFamily::Butterworth => "Butterworth",
            FilterFamily::LinkwitzRiley => "Linkwitz–Riley",
            FilterFamily::Bessel => "Bessel",
        };
        format!("{family}, order {order}, {at}")
    };
    let hertz = |f: f64| format!("{} Hz", number(f));
    let decibels = |value: f64| format!("{} dB", number(value));
    let words = |kind: &FilterKind| match *kind {
        FilterKind::LowPass {
            family,
            order,
            frequency,
            ..
        } => ("Low-Pass", pass(family, order, hertz(frequency))),
        FilterKind::HighPass {
            family,
            order,
            frequency,
            ..
        } => ("High-Pass", pass(family, order, hertz(frequency))),
        FilterKind::BandPass {
            family,
            order,
            from,
            to,
            ..
        } => (
            "Band-Pass",
            pass(family, order, format!("{} to {}", number(from), hertz(to))),
        ),
        FilterKind::Level { reduction, .. } => ("Level Reduction", decibels(reduction)),
        FilterKind::ImpedanceCorrection {} => ("Impedance Correction", String::new()),
        FilterKind::ResonanceCorrection {} => ("Resonance Correction", String::new()),
        FilterKind::Notch {
            frequency,
            depth,
            quality,
            ..
        } => (
            "Notch",
            format!(
                "{}, {} deep, Q {}",
                hertz(frequency),
                decibels(depth),
                number(quality)
            ),
        ),
        FilterKind::Inverted {} => ("Inverted Polarity", String::new()),
        FilterKind::ActiveLowPass {
            family,
            order,
            frequency,
        } => ("Active Low-Pass", pass(family, order, hertz(frequency))),
        FilterKind::ActiveHighPass {
            family,
            order,
            frequency,
        } => ("Active High-Pass", pass(family, order, hertz(frequency))),
        FilterKind::Gain { gain } => ("Active Gain", decibels(gain)),
        FilterKind::Delay { delay } => ("Active Delay", format!("{} ms", number(delay))),
        FilterKind::Equalizer {
            shape,
            frequency,
            gain,
            quality,
        } => {
            let shape = match shape {
                EqualizerShape::Peak => "Peak",
                EqualizerShape::LowShelf => "Low Shelf",
                EqualizerShape::HighShelf => "High Shelf",
            };
            (
                "Active Equalizer",
                format!(
                    "{shape}, {}, {}, Q {}",
                    hertz(frequency),
                    decibels(gain),
                    number(quality)
                ),
            )
        }
    };
    let mut out = Vec::new();
    for way in ways {
        for filter in &way.filters {
            let (name, mut values) = words(&filter.kind);
            if filter.off {
                values = if values.is_empty() {
                    "off".to_owned()
                } else {
                    format!("{values}, off")
                };
            }
            out.push(vec![escape(&way.name), name.to_owned(), values]);
        }
    }
    out
}

fn box_words(kind: BoxType) -> &'static str {
    match kind {
        BoxType::Closed => "closed",
        BoxType::Vented => "vented",
        BoxType::PassiveRadiator => "with a passive radiator",
        BoxType::BandPass => "band-pass",
    }
}

/// Every row of a curve at octaves of 20 Hz, whatever its own steps.
fn at_octaves(frequencies: &[f64]) -> Vec<usize> {
    (0..11)
        .map(|k| 20.0 * f64::from(k).exp2())
        .filter_map(|wanted| {
            let off = |at: usize| (frequencies[at] / wanted).log2().abs();
            (0..frequencies.len())
                .min_by(|a, b| off(*a).total_cmp(&off(*b)))
                .filter(|at| off(*at) < 0.5)
        })
        .collect()
}

/// A list of numbers of an answer; NaN for one that is not known.
fn numbers(value: &Value) -> Vec<f64> {
    let values = value.as_array().into_iter().flatten();
    values.map(|v| v.as_f64().unwrap_or(f64::NAN)).collect()
}

/// A table of curves over the frequencies, a row an octave: each column with
/// its heading and its values, empty where one is not known.
fn curves_html(out: &mut String, frequencies: &[f64], columns: &[(String, Vec<f64>)]) {
    let cell = |own: &[f64], at: usize| {
        own.get(at)
            .filter(|v| v.is_finite())
            .map_or_else(String::new, |v| number(*v))
    };
    let mut header = vec!["Hz"];
    header.extend(columns.iter().map(|(name, _)| name.as_str()));
    let list: Vec<Vec<String>> = at_octaves(frequencies)
        .into_iter()
        .map(|at| {
            let mut row = vec![number(frequencies[at])];
            row.extend(columns.iter().map(|(_, own)| cell(own, at)));
            row
        })
        .collect();
    table(out, &header, &list);
}

/// The levels of the driver groups, when there are more than one.
fn group_columns(ways: &Value) -> Vec<(String, Vec<f64>)> {
    let ways: Vec<&Value> = ways.as_array().into_iter().flatten().collect();
    if ways.len() < 2 {
        return Vec::new();
    }
    ways.into_iter()
        .map(|way| {
            let name = way["name"].as_str().unwrap_or_default();
            (format!("{name}, dB"), numbers(&way["level"]))
        })
        .collect()
}

/// Says why a part is not in the report: the study leaves it out, or it is not
/// solved for the design as it is now. True when it is there.
fn is_there(out: &mut String, value: &Value, wanted: bool, part: &str) -> bool {
    if value.is_object() {
        return true;
    }
    out.push_str(&if wanted {
        format!("<p class=\"warning\">{part} is not solved for the design as it is now.</p>\n")
    } else {
        format!("<p class=\"note\">{part} is turned off in this study.</p>\n")
    });
    false
}

/// The largest value of a curve from 20 Hz up, with its frequency.
fn largest_of(frequencies: &[f64], values: &[f64]) -> Option<(f64, f64)> {
    let pairs = frequencies.iter().copied().zip(values.iter().copied());
    pairs
        .filter(|(f, value)| *f >= 20.0 && value.is_finite())
        .max_by(|a, b| a.1.total_cmp(&b.1))
}

/// Box Response in the report.
fn box_html(out: &mut String, own: &BoxResponse, units: &Units) {
    let with = |value: f64, unit: &str| format!("{} {unit}", number(value));
    let volume = |liters: f64| {
        /// Liters in a cubic foot.
        const CUBIC_FOOT: f64 = 28.316_846_592;
        if units.length.size == 1.0 {
            with(liters, "L")
        } else {
            with(liters / CUBIC_FOOT, "ft³")
        }
    };
    out.push_str("<h3>Box Response</h3>\n");
    let mut list = vec![("Box", box_words(own.box_type).to_owned())];
    for chamber in &own.chambers {
        list.push(("Chamber", volume(chamber.volume)));
        if let Some(resonance) = chamber.resonance {
            list.push(("Its resonance", with(resonance, "Hz")));
        }
    }
    for tuning in &own.tunings {
        list.push((
            "Tuning",
            format!("{} by {}", with(tuning.frequency, "Hz"), tuning.by),
        ));
    }
    if let Some(limit) = own.lower_limit {
        list.push(("3 dB down", with(limit, "Hz")));
    }
    for z in &own.impedance {
        list.push((
            "Lowest impedance",
            format!("{} at {}", with(z.lowest, "Ω"), with(z.lowest_at, "Hz")),
        ));
    }
    for driver in &own.drivers {
        if let Some((f, most)) = largest_of(&own.frequencies, &driver.excursion) {
            let mut text = format!(
                "{}: {} at {}",
                driver.name,
                units.length.text(most),
                with(f, "Hz")
            );
            if let Some(xmax) = driver.xmax {
                text.push_str(&format!(", its Xmax is {}", units.length.text(xmax)));
            }
            list.push(("Largest excursion from 20 Hz up", text));
        }
    }
    for port in &own.ports {
        if let Some((f, most)) = largest_of(&own.frequencies, &port.speed) {
            list.push((
                "Fastest air from 20 Hz up",
                format!("{}: {} at {}", port.name, with(most, "m/s"), with(f, "Hz")),
            ));
        }
    }
    table(out, &["Value", "Now"], &rows(list));
    notes_html(out, "warning", &own.warnings);
    notes_html(out, "note", &own.notes);
    let mut columns = vec![("Level, dB".to_owned(), own.level.clone())];
    columns.extend(group_columns(&json!(own.ways)));
    let loudest = own.loudest.iter().map(|v| v.unwrap_or(f64::NAN)).collect();
    columns.extend([
        ("Phase, °".to_owned(), own.phase.clone()),
        ("Group delay, ms".to_owned(), own.group_delay.clone()),
        ("Largest level, dB".to_owned(), loudest),
    ]);
    for (index, z) in own.impedance.iter().enumerate() {
        let name = if own.impedance.len() > 1 {
            format!("Impedance at amplifier {}, Ω", index + 1)
        } else {
            "Impedance, Ω".to_owned()
        };
        columns.push((name, z.size.clone()));
    }
    curves_html(out, &own.frequencies, &columns);
}

/// Air and Walls in the report.
fn inside_html(out: &mut String, inside: &Value, units: &Units) {
    let with = |value: f64, unit: &str| format!("{} {unit}", number(value));
    let first = |list: &str| -> Vec<Value> {
        let own = inside[list].as_array().into_iter().flatten();
        own.take(8).cloned().collect()
    };
    let mut list = Vec::new();
    for wave in first("standing_waves") {
        let mut met = with(wave["frequency"].as_f64().unwrap_or(0.0), "Hz");
        for (share, name) in [("meets", "driver"), ("port_meets", "port")] {
            if let (Some(share), Some(name)) = (wave[share].as_f64(), wave[name].as_str()) {
                met.push_str(&format!(
                    ", {} by {name}",
                    with((100.0 * share).round(), "%")
                ));
            }
        }
        list.push(("Standing wave", met));
    }
    for mode in first("wall_modes") {
        list.push((
            "Panel mode",
            format!(
                "{}: {}",
                with(mode["frequency"].as_f64().unwrap_or(0.0), "Hz"),
                mode["panel"].as_str().unwrap_or_default()
            ),
        ));
    }
    if let Some(most) = inside["liveliest"].as_object() {
        list.push((
            "Panel that moves the most",
            format!(
                "{} at {}, {}/s",
                most["panel"].as_str().unwrap_or_default(),
                with(most["frequency"].as_f64().unwrap_or(0.0), "Hz"),
                units.length.text(most["speed"].as_f64().unwrap_or(0.0))
            ),
        ));
    }
    if !list.is_empty() {
        table(out, &["Value", "Solved"], &rows(list));
    }
    notes_html(out, "note", &texts(&inside["notes"]));
    let columns = [
        (
            "Level with the air and the walls, dB".to_owned(),
            numbers(&inside["level"]),
        ),
        ("Box Response, dB".to_owned(), numbers(&inside["box_level"])),
    ];
    curves_html(out, &numbers(&inside["frequencies"]), &columns);
}

/// The texts of a list of an answer.
fn texts(value: &Value) -> Vec<String> {
    let values = value.as_array().into_iter().flatten();
    values
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// Radiation in the report.
fn outside_html(out: &mut String, outside: &Value, units: &Units) {
    if outside["complete"] == json!(false) {
        out.push_str("<p class=\"warning\">Only a part of the frequencies is solved.</p>\n");
    }
    notes_html(out, "note", &texts(&outside["notes"]));
    let frequencies = numbers(&outside["frequencies"]);
    let mut columns = vec![("Level ahead, dB".to_owned(), numbers(&outside["level"]))];
    columns.extend(group_columns(&outside["ways"]));
    for (name, key) in [
        ("Sound power, dB", "power"),
        ("Directivity index, dB", "directivity_index"),
        ("Walls beside the drivers, dB", "walls"),
    ] {
        columns.push((name.to_owned(), numbers(&outside[key])));
    }
    curves_html(out, &frequencies, &columns);
    let angles = numbers(&outside["angles"]);
    let mut columns = Vec::new();
    for (plane, degrees, way) in [
        ("horizontal", 30.0, "30° to the right, dB"),
        ("horizontal", 60.0, "60° to the right, dB"),
        ("horizontal", 90.0, "90° to the right, dB"),
        ("vertical", 30.0, "30° up, dB"),
        ("vertical", -30.0, "30° down, dB"),
    ] {
        let Some(at) = angles.iter().position(|a| (a - degrees).abs() < 0.01) else {
            continue;
        };
        let by_frequency = outside[plane].as_array().into_iter().flatten();
        let own = by_frequency
            .map(|row| row[at].as_f64().unwrap_or(f64::NAN))
            .collect();
        columns.push((way.to_owned(), own));
    }
    if !columns.is_empty() {
        if let Some(distance) = outside["distances"][1].as_f64() {
            out.push_str(&format!(
                "<p>Off to the side and up, at {}:</p>\n",
                units.length.text(distance)
            ));
        }
        curves_html(out, &frequencies, &columns);
    }
}

/// The largest difference from the fit's target over the part of its range
/// that is known, in words.
fn off_target(values: &StudyLoudspeaker, by: &Value) -> Option<String> {
    let frequencies = numbers(&by["frequencies"]);
    let level = numbers(&by["level"]);
    let within = |f: &&f64| (values.fit.from..=values.fit.to).contains(*f);
    let (first, last) = (
        frequencies.iter().find(within)?,
        frequencies.iter().rfind(within)?,
    );
    let target = target_json(values, &frequencies, &level);
    Some(format!(
        "{} dB from {} to {} Hz",
        number(target["largest_difference"].as_f64()?),
        number(*first),
        number(*last)
    ))
}

/// The crossover's parts, and how near the sum is to the target.
fn crossover_html(out: &mut String, results: &Value, values: &StudyLoudspeaker) {
    let with = |value: f64, unit: &str| format!("{} {unit}", number(value));
    let filtered = values.ways.iter().any(|way| !way.filters.is_empty());
    let parts: Vec<Vec<String>> = results["parts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|part| {
            let text = |key: &str| part[key].as_str().unwrap_or_default();
            let resistance = part["resistance"].as_f64().unwrap_or(0.0);
            vec![
                escape(text("of")),
                text("kind").to_owned(),
                with(part["value"].as_f64().unwrap_or(0.0), text("unit")),
                if resistance > 0.0 && text("kind") == "inductor" {
                    with(resistance, "Ω")
                } else {
                    String::new()
                },
            ]
        })
        .collect();
    if parts.is_empty() && !filtered {
        return;
    }
    out.push_str("<h3>Crossover</h3>\n");
    if !parts.is_empty() {
        table(
            out,
            &["Driver group", "Part", "Value", "The coil's own resistance"],
            &parts,
        );
    }
    if filtered {
        let list: Vec<(&str, String)> = [
            ("By Box Response", &results["box"]),
            ("By Radiation", &results["outside"]),
        ]
        .into_iter()
        .filter_map(|(name, by)| Some((name, off_target(values, by)?)))
        .collect();
        if !list.is_empty() {
            table(
                out,
                &["Farthest from the target", "Difference"],
                &rows(list),
            );
        }
    }
}

/// A loudspeaker study's results in the report.
pub(super) fn results_html(out: &mut String, results: &Value, setup: &ReportSetup, units: &Units) {
    let values = &setup.study.loudspeaker;
    if let Ok(own) = serde_json::from_value::<BoxResponse>(results["box"].clone()) {
        box_html(out, &own, units);
    }
    out.push_str("<h3>Air and Walls</h3>\n");
    let inside = &results["inside"];
    if is_there(out, inside, values.air_and_walls.solve, "Air and Walls") {
        inside_html(out, inside, units);
    }
    out.push_str("<h3>Radiation</h3>\n");
    let outside = &results["outside"];
    if is_there(out, outside, values.radiation.solve, "Radiation") {
        outside_html(out, outside, units);
    }
    crossover_html(out, results, values);
    out.push_str("<h3>Limits</h3>\n");
    let limits: Vec<String> = LIMITS.iter().map(|l| (*l).to_owned()).collect();
    notes_html(out, "note", &limits);
}

fn notes_html(out: &mut String, class: &str, notes: &[String]) {
    for note in notes {
        out.push_str(&format!("<p class=\"{class}\">{}</p>\n", escape(note)));
    }
}

#[cfg(test)]
mod tests {
    use super::super::simulation_report::{ReportBody, ReportUnits};
    use super::*;
    use mitcad_model::driver_data::DriverBlock;
    use mitcad_model::ids::ComponentUid;
    use mitcad_model::material::MaterialProperties;
    use mitcad_model::transform::Transform;

    /// A study of one body with such values.
    fn setup(loudspeaker: Value) -> ReportSetup {
        ReportSetup {
            study: serde_json::from_value(json!({
                "name": "Loudspeaker1", "kind": "loudspeaker",
                "bodies": [{"body": "F1.b0"}], "loudspeaker": loudspeaker
            }))
            .unwrap(),
            bodies: vec![ReportBody {
                name: "Box <1>".to_owned(),
                material: "Raw MDF".to_owned(),
                density: 0.75,
                properties: MaterialProperties {
                    loss_factor: Some(0.02),
                    ..Default::default()
                },
                source: None,
            }],
            units: ReportUnits::Metric,
            extras: Default::default(),
        }
    }

    /// The report has a row an octave of every curve, tells a stopped solve
    /// and always the limits.
    #[test]
    fn the_report_shows_the_solves() {
        let frequencies: Vec<f64> = (0..=60)
            .map(|k| 50.0 * (f64::from(k) * 0.1).exp2())
            .collect();
        let flat = |value: f64| vec![value; frequencies.len()];
        let results = json!({
            "box": null,
            "inside": {
                "standing_waves": [
                    {"frequency": 428.8, "meets": 0.5, "driver": "Woofer", "port_meets": 0.204, "port": "Port 1"},
                    {"frequency": 571.0, "meets": 1.0, "driver": "Woofer", "port_meets": null, "port": null}],
                "frequencies": [320.0], "level": [81.25], "box_level": [83.5], "notes": ["A note."],
                "wall_modes": [{"frequency": 312.0, "loss_factor": 0.02, "panel": "Side <left>"}],
                "liveliest": {"panel": "Side <left>", "frequency": 310.0, "speed": 1.0, "movement": 0.5}
            },
            "outside": {
                "complete": false, "frequencies": frequencies, "level": flat(84.5),
                "power": flat(95.0), "directivity_index": flat(3.0),
                "angles": [-90.0, 0.0, 90.0], "distances": [1000.0, 2000.0],
                "horizontal": vec![vec![70.0, 78.0, 71.5]; 61], "vertical": vec![vec![70.0, 78.0, 72.5]; 61],
                "walls": vec![Value::Null; 61]
            },
            "parts": [{"of": "Low", "kind": "inductor", "value": 1.2, "unit": "mH", "resistance": 0.35}]
        });
        let mut out = String::new();
        let setup = setup(
            json!({"fit": {"from": 100, "to": 1000, "level": 80}, "ways": [
            {"name": "Low", "drivers": [], "filters": [{"kind": {"type": "inverted"}}]}]}),
        );
        results_html(&mut out, &results, &setup, &Units::of(setup.units));
        for part in [
            "<td>428.8 Hz, 50 % by Woofer, 20 % by Port 1</td>",
            "<td>571 Hz, 100 % by Woofer</td>",
            "Side &lt;left&gt; at 310 Hz, 1 mm/s",
            "<td>320</td><td>81.25</td><td>83.5</td>",
            "A note.",
            "Only a part of the frequencies is solved.",
            // 4.5 dB over a target of 80 dB; 90° to the side but no 30°.
            "<td>By Radiation</td><td>4.5 dB from 100 to",
            "at 2000 mm",
            "<th>90° to the right, dB</th></tr>",
            "<td>71.5</td>",
            "<td>84.5</td>",
            "<td>1.2 mH</td><td>0.35 Ω</td>",
        ] {
            assert!(out.contains(part), "{part} is not in {out}");
        }
        // From 40 to 2560 Hz of 50 to 3200.
        assert_eq!(out.matches("<td>84.5</td>").count(), 7);
        assert!(!out.contains("<h3>Box Response</h3>") && out.contains(&escape(LIMITS[0])));
    }

    /// A reader of the report learns that a part is missing, and why: turned
    /// off, or not solved since the design changed.
    #[test]
    fn the_report_says_what_is_not_solved() {
        let setup = setup(json!({"radiation": {"solve": false}}));
        let results = json!({"box": null, "inside": null, "outside": null, "parts": []});
        let mut out = String::new();
        results_html(&mut out, &results, &setup, &Units::of(setup.units));
        assert!(out.contains("Air and Walls is not solved for the design as it is now."));
        assert!(out.contains("Radiation is turned off in this study."));
        assert!(!out.contains("<h3>Crossover</h3>"));
    }

    /// The set-up has what the numbers follow from: the drivers' data, once
    /// for two of a kind, and the materials' loss factors.
    #[test]
    fn the_report_has_the_drivers_and_the_materials() {
        let driver = |place: &str, name: &str| StudyDriver {
            component: ComponentUid(7),
            occurrence: serde_json::from_value(json!(place)).unwrap(),
            name: name.to_owned(),
            given: DriverBlock::new(json!({
                "values": {"re": 5.6, "sd": 120, "qts": 0.38},
                "response": {"points": [[20, 80, 0], [20000, 80, 0]], "used_above": 900},
                "source": "Data <sheet>"
            }))
            .read()
            .unwrap(),
            placement: Transform::IDENTITY,
        };
        let mut setup =
            setup(json!({"ways": [{"name": "Low", "drivers": ["O1", "O2"], "series": true}]}));
        setup.extras.drivers = vec![driver("O1", "Woofer:1"), driver("O2", "Woofer:2")];
        let mut out = String::new();
        setup_html(&mut out, &setup, &Units::of(setup.units));
        for part in [
            "<td>Box &lt;1&gt;</td><td>Raw MDF</td><td>not given</td><td>not given</td><td>0.02</td><td>0.75 g/cm³</td>",
            "<th>Value</th><th>Woofer:1, Woofer:2</th></tr>",
            "<td>Voice coil resistance (Re)</td><td>5.6 Ω</td>",
            "<td>Total Q (Qts)</td><td>0.38</td>",
            "<td>Measured level</td><td>used above 900 Hz</td>",
            "<td>Data &lt;sheet&gt;</td>",
            "<td>Low</td><td>Woofer:1, Woofer:2</td><td>one after another</td><td>1</td><td>1 mm</td>",
        ] {
            assert!(out.contains(part), "{part} is not in {out}");
        }
        assert!(!out.contains("Closed at the back"));
    }

    /// A dot in the name is no ending: "Box 1.5" stays whole.
    #[test]
    fn the_files_keep_the_name_given() {
        let stems = ["Box 1.5", "Two-way.FRD", ".frd"].map(response_stem);
        assert_eq!(stems, ["Box 1.5", "Two-way", ""]);
    }

    /// The report says what the filters are fitted to.
    #[test]
    fn the_report_has_the_fits_target() {
        let fit = StudyFit {
            from: 300.0,
            to: 12_000.0,
            slope: -1.0,
            least_impedance: Some(4.0),
            coils: SoldValues::Exact,
            ..StudyFit::default()
        };
        let texts: Vec<String> = target_rows(&fit).into_iter().map(|row| row.1).collect();
        assert_eq!(
            texts,
            [
                "300 to 12000 Hz",
                "-1 dB per octave",
                "as loud as the drivers can follow",
                "4 Ω",
                "E24",
                "exact",
                "E12"
            ]
        );
        assert_eq!(target_rows(&StudyFit::default())[1].1, "flat");
    }

    /// The report says every filter, also those that are no parts: without
    /// the turned polarity and the delay nobody can build the crossover.
    #[test]
    fn the_report_has_every_filter() {
        let ways: Vec<StudyWay> = serde_json::from_value(json!([
            {"name": "Low", "drivers": [], "filters": [
                {"kind": {"type": "low_pass", "order": 2, "frequency": 1500}},
                {"kind": {"type": "delay", "delay": 0.1}, "off": true}]},
            {"name": "High <dome>", "drivers": [], "filters": [
                {"kind": {"type": "inverted"}},
                {"kind": {"type": "equalizer", "frequency": 3000, "gain": -2, "quality": 1.5}}]}
        ]))
        .unwrap();
        let row = |cells: [&str; 3]| cells.map(str::to_owned).to_vec();
        assert_eq!(
            filter_rows(&ways),
            [
                row(["Low", "Low-Pass", "Linkwitz–Riley, order 2, 1500 Hz"]),
                row(["Low", "Active Delay", "0.1 ms, off"]),
                row(["High &lt;dome&gt;", "Inverted Polarity", ""]),
                row([
                    "High &lt;dome&gt;",
                    "Active Equalizer",
                    "Peak, 3000 Hz, -2 dB, Q 1.5"
                ]),
            ]
        );
    }
}
