// SPDX-License-Identifier: MIT
//! Wings (mitcad#7196, `docs/wings.md`): the command `edit_wing_sections`
//! and the queries `wing_sections`, the same edits of a definition that is
//! no feature yet, and `wing_info`, the numbers and the lines of a wing: its
//! spans, stations and panels. See `reference/solid-features.md`, "Wing".

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::wing_structures::tell_error;
use mitcad_model::Document;
use mitcad_model::features::primitive::Coord;
use mitcad_model::features::wing::sections::{self, Edited, Inputs, SectionEdit, StationId};
use mitcad_model::features::wing::{Half, SectionId};
use mitcad_model::features::{FeatureDef, ValueInput, WingDef, WingSymmetry};
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::internal::links::OccurrenceLinkExt;
use mitcad_model::kernel::Kernel;
use mitcad_model::parameters::Parameters;
use mitcad_model::profile::SketchFrame;
use mitcad_wing::{ChordLaw, ChordPoint, Station, Transition, Wing, Winglet};

/// What to do with the sections.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum SectionOp {
    Add,
    Insert,
    Split,
    Remove,
    Duplicate,
    Rename,
    Move,
    CopyProfile,
    ResetProfile,
}

/// What a profile is set back to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum FollowedProfile {
    Previous,
    Root,
}

/// An operation with the fields it was sent with.
#[derive(Debug)]
struct Request {
    op: SectionOp,
    section: Option<StationId>,
    at_ratio: Option<ValueInput>,
    name: Option<String>,
    station_name: Option<String>,
    to: Option<usize>,
    from: Option<StationId>,
    profile: Option<FollowedProfile>,
}

named_enum! {
    /// The commands on a wing's sections.
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", deny_unknown_fields)]
    pub(super) enum WingCommand {
        /// An edit of the sections in one undo step.
        "edit_wing_sections" => EditWingSections {
            uid: FeatureUid,
            op: SectionOp,
            #[serde(default)]
            section: Option<StationId>,
            #[serde(default)]
            at_ratio: Option<ValueInput>,
            #[serde(default)]
            name: Option<String>,
            #[serde(default)]
            station_name: Option<String>,
            #[serde(default)]
            to: Option<usize>,
            #[serde(default)]
            from: Option<StationId>,
            #[serde(default)]
            profile: Option<FollowedProfile>,
        },
    }
}

/// The `wing_sections` query: the definition after the edit.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WingSectionsQuery {
    /// A wing of the timeline; beside `def` the wing being edited, whose
    /// parameters the definition's values are.
    #[serde(default)]
    uid: Option<FeatureUid>,
    /// A definition as `add_feature` takes it (a panel's).
    #[serde(default)]
    def: Option<Value>,
    op: SectionOp,
    #[serde(default)]
    section: Option<StationId>,
    #[serde(default)]
    at_ratio: Option<ValueInput>,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    station_name: Option<String>,
    #[serde(default)]
    to: Option<usize>,
    #[serde(default)]
    from: Option<StationId>,
    #[serde(default)]
    profile: Option<FollowedProfile>,
}

/// The `wing_info` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct WingInfoQuery {
    /// A wing of the timeline.
    #[serde(default)]
    uid: Option<FeatureUid>,
    /// Or a definition as `add_feature` takes it (a panel's).
    #[serde(default)]
    def: Option<Value>,
}

impl Request {
    /// The edit it asks for; a field the operation does not have is
    /// refused, not passed over.
    fn edit(&self, inputs: &Inputs<'_>) -> Result<SectionEdit, ApiError> {
        use SectionOp as Op;
        let fields: [(bool, &str, &[Op]); 7] = [
            (
                self.section.is_some(),
                "section",
                &[
                    Op::Insert,
                    Op::Split,
                    Op::Remove,
                    Op::Duplicate,
                    Op::Rename,
                    Op::Move,
                    Op::CopyProfile,
                    Op::ResetProfile,
                ],
            ),
            (self.at_ratio.is_some(), "at_ratio", &[Op::Split]),
            (self.name.is_some(), "name", &[Op::Rename]),
            (self.station_name.is_some(), "station_name", &[Op::Rename]),
            (self.to.is_some(), "to", &[Op::Move]),
            (self.from.is_some(), "from", &[Op::CopyProfile]),
            (self.profile.is_some(), "profile", &[Op::ResetProfile]),
        ];
        for (given, field, ops) in fields {
            if given && !ops.contains(&self.op) {
                return Err(ApiError(format!(
                    "this edit of a wing's sections takes no {field}"
                )));
            }
        }
        let section = || match self.section {
            Some(StationId::Section(id)) => Ok(id),
            Some(StationId::Root) => Err(ApiError(
                "the root is no section: only its name is edited here".to_owned(),
            )),
            None => Err(needs("section")),
        };
        Ok(match self.op {
            Op::Add => SectionEdit::Add,
            Op::Insert => SectionEdit::Insert {
                section: section()?,
            },
            Op::Split => SectionEdit::Split {
                section: section()?,
                at_ratio: match &self.at_ratio {
                    Some(ratio) => inputs.value("at_ratio", ratio).map_err(ApiError)?,
                    // In the middle, as an insert.
                    None => 0.5,
                },
            },
            Op::Remove => SectionEdit::Remove {
                section: section()?,
            },
            Op::Duplicate => SectionEdit::Duplicate {
                section: section()?,
            },
            Op::Rename => SectionEdit::Rename {
                station: self.section.ok_or_else(|| needs("section"))?,
                name: self.name.clone(),
                station_name: self.station_name.clone(),
            },
            Op::Move => SectionEdit::Move {
                section: section()?,
                to: self.to.ok_or_else(|| needs("to"))?,
            },
            Op::CopyProfile => SectionEdit::CopyProfile {
                section: section()?,
                from: self.from.ok_or_else(|| needs("from"))?,
            },
            Op::ResetProfile => SectionEdit::ResetProfile {
                section: section()?,
                root: self.profile.ok_or_else(|| needs("profile"))? == FollowedProfile::Root,
            },
        })
    }
}

fn needs(field: &str) -> ApiError {
    ApiError(format!("this edit of a wing's sections needs {field}"))
}

/// A definition of a query, with or without its `type`; whether it had one.
fn read_def(def: &Value) -> Result<(WingDef<ValueInput>, bool), ApiError> {
    let mut def = def.clone();
    let kind = def.as_object_mut().and_then(|def| def.remove("type"));
    if kind
        .as_ref()
        .is_some_and(|kind| *kind != WingDef::<()>::TYPE)
    {
        return Err(ApiError("the definition is not a wing's".to_owned()));
    }
    serde_json::from_value(def)
        .map(|def| (def, kind.is_some()))
        .map_err(|e| ApiError(format!("def: {e}")))
}

/// Runs `edit_wing_sections`: one undo step, or an error and the design as
/// it was.
pub(super) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: WingCommand,
) -> Result<Value, ApiError> {
    let WingCommand::EditWingSections {
        uid,
        op,
        section,
        at_ratio,
        name,
        station_name,
        to,
        from,
        profile,
    } = command;
    let request = Request {
        op,
        section,
        at_ratio,
        name,
        station_name,
        to,
        from,
        profile,
    };
    let def = inputs_of(doc, uid)?;
    let done = edited(doc, &parameters(doc)?, Some(uid), &def, &request)?;
    let (created, kept) = doc.edit_feature_keeping(uid, &FeatureDef::Wing(done.def))?;
    let mut reply = json!({"section": done.section, "parameters": created});
    // As `edit_feature` reports them.
    if !kept.is_empty() {
        let moved: Vec<Value> = kept
            .iter()
            .map(|k| json!({"name": k.name, "slot": k.slot, "parameter": k.parameter}))
            .collect();
        reply["user_parameters"] = json!(moved);
        let notes: Vec<&str> = kept.iter().map(|k| k.note.as_str()).collect();
        reply["notes"] = json!(notes);
    }
    let warnings = doc.warnings(uid);
    if !warnings.is_empty() {
        reply["warnings"] = json!(warnings);
    }
    Ok(reply)
}

/// The `wing_sections` query.
pub(super) fn sections_json<K: Kernel>(
    doc: &Document<K>,
    query: WingSectionsQuery,
) -> Result<Value, ApiError> {
    // Beside a definition the uid is a wing's too.
    let own = query.uid.map(|uid| inputs_of(doc, uid)).transpose()?;
    let (def, typed) = match (own, &query.def) {
        (_, Some(def)) => read_def(def)?,
        (Some(own), None) => (own, true),
        (None, None) => return Err(neither("wing_sections")),
    };
    let mut parameters = parameters(doc)?;
    sections::give_names(&mut parameters, &def);
    let request = Request {
        op: query.op,
        section: query.section,
        at_ratio: query.at_ratio,
        name: query.name,
        station_name: query.station_name,
        to: query.to,
        from: query.from,
        profile: query.profile,
    };
    let done = edited(doc, &parameters, query.uid, &def, &request)?;
    let mut def = serde_json::to_value(&done.def).map_err(|e| ApiError(e.to_string()))?;
    if typed {
        def["type"] = json!(WingDef::<()>::TYPE);
    }
    Ok(json!({"def": def, "section": done.section}))
}

/// The `wing_info` query. Values that make no wing are its answer's
/// `error`, as a panel asks while they are typed.
pub(super) fn info_json<K: Kernel>(
    doc: &Document<K>,
    query: &WingInfoQuery,
) -> Result<Value, ApiError> {
    let own = query.uid.map(|uid| inputs_of(doc, uid)).transpose()?;
    let def = match (own, &query.def) {
        (_, Some(def)) => read_def(def)?.0,
        (Some(own), None) => own,
        (None, None) => return Err(neither("wing_info")),
    };
    let mut parameters = parameters(doc)?;
    sections::give_names(&mut parameters, &def);
    let inputs = Inputs {
        parameters: &parameters,
        owner: query.uid,
        stored: None,
    };
    let refused = |error: &str| {
        let mut answer = json!({});
        tell_error(error, &mut answer);
        Ok(answer)
    };
    let values = match inputs.values(&def) {
        Ok(values) => values,
        Err(error) => return refused(&error),
    };
    let component = query
        .uid
        .and_then(|uid| doc.feature(uid))
        .map_or_else(|| doc.active_component(), |entry| entry.component);
    // Without its place, or without the curves and the profile its wingtip
    // is made of, the rest of the wing is told with what is missing.
    let (frame, mut error) = match root_frame(doc, &values, component) {
        Ok(frame) => (Some(frame), None),
        Err(error) => (None, Some(error)),
    };
    let mut geometry = None;
    if let Some(frame) = &frame {
        match doc.tip_geometry(&values, frame) {
            Ok(found) => geometry = found,
            Err(missing) => error = Some(missing),
        }
    }
    let wing = match values.evaluated(geometry.as_ref()) {
        Ok(wing) => wing,
        Err(error) => return refused(&error),
    };
    let mut info = described(&values, &wing, frame.as_ref());
    if let Some(error) = error {
        tell_error(&error, &mut info);
    }
    Ok(info)
}

/// The definition of a wing as Edit Feature sends it: its parameters by
/// their names.
fn inputs_of<K: Kernel>(
    doc: &Document<K>,
    uid: FeatureUid,
) -> Result<WingDef<ValueInput>, ApiError> {
    let entry = doc
        .feature(uid)
        .ok_or_else(|| ApiError(format!("feature {uid} does not exist")))?;
    let FeatureDef::Wing(def) = &entry.def else {
        return Err(ApiError(format!("{} is not a wing", entry.name)));
    };
    let parameters = doc.parameters();
    def.map_params(&mut |_, id| {
        parameters
            .get(*id)
            .map(|parameter| ValueInput::Name(parameter.name().to_owned()))
            .ok_or_else(|| ApiError("a value of the wing is missing".to_owned()))
    })
}

/// The parameters a definition's formulas may use: the design's and those
/// of its printed fits.
fn parameters<K: Kernel>(doc: &Document<K>) -> Result<Parameters, ApiError> {
    mitcad_model::internal::print_fits::evaluation_parameters(doc.parameters())
        .map_err(|e| ApiError(e.to_string()))
}

/// The root's plane with the root's quarter chord as its origin, in the
/// coordinates of the wing's component, at the timeline's marker.
fn root_frame<K: Kernel>(
    doc: &Document<K>,
    values: &WingDef<f64>,
    component: ComponentUid,
) -> Result<SketchFrame, String> {
    if let Some(at) = &values.at {
        at.check_values()?;
        return doc.place_frame(at).map(|placed| placed.frame);
    }
    let plane = values
        .plane
        .as_ref()
        .ok_or("a wing needs a plane or a place for its root")?;
    let mut frame = doc.resolve_plane(plane)?.frame();
    // A face of another component's body.
    if let Some(link) = values.links.values().next() {
        frame = link
            .transform(doc.assembly(), component, &mut |occurrence| {
                doc.path_transform(&[occurrence])
            })?
            .apply_frame(&frame);
    }
    let center = [&values.center[0], &values.center[1]].map(|coord| match coord {
        Coord::Number(value) | Coord::Value(value) => *value,
    });
    frame.origin = frame.point(center);
    Ok(frame)
}

fn neither(query: &str) -> ApiError {
    ApiError(format!("{query} takes a wing's uid or a definition"))
}

fn edited<K: Kernel>(
    doc: &Document<K>,
    parameters: &Parameters,
    owner: Option<FeatureUid>,
    def: &WingDef<ValueInput>,
    request: &Request,
) -> Result<Edited, ApiError> {
    let stored = owner.map(|uid| doc.state().wing_slots(uid));
    let inputs = Inputs {
        parameters,
        owner,
        stored: stored.as_ref(),
    };
    sections::apply(def, &request.edit(&inputs)?, &inputs).map_err(ApiError)
}

/// Pieces of a line along one side of a section and along a panel's edge,
/// the bent edge of an elliptical one and of one that goes over into its
/// neighbor.
const ALONG_CHORD: usize = 18;
const ALONG_SPAN: usize = 6;
const ALONG_BEND: usize = 18;

/// The shares of the chord a section's line has a point at, close together
/// at both edges, where the section turns.
fn chord_ratios() -> impl DoubleEndedIterator<Item = f64> + Clone {
    (0..=ALONG_CHORD).map(|i| {
        let turn = std::f64::consts::PI * i as f64 / ALONG_CHORD as f64;
        0.5 * (1.0 - turn.cos())
    })
}

/// The whole section at `z`, closed, from the trailing edge over the upper
/// surface to the leading edge and back below, in the wing's coordinates.
fn section_line(wing: &Wing, z: f64) -> Vec<[f64; 3]> {
    let points: Vec<ChordPoint> = chord_ratios().map(|ratio| wing.at(z, ratio)).collect();
    let mut line: Vec<[f64; 3]> = points.iter().rev().map(|p| p.upper).collect();
    // The leading edge is there already.
    line.extend(points.iter().skip(1).map(|p| p.lower));
    line.extend(line.first().copied());
    line
}

/// The shares of the span of the panel `index` that its edges' lines have a
/// point at between its stations: even ones, and along a part of an ellipse
/// those of even angles, close together where the chord narrows fast.
fn span_shares(wing: &Wing, index: usize) -> Vec<f64> {
    let ChordLaw::Elliptical { arc } = wing.spec().panels[index].chord_law else {
        let count = if wing.bends(index) {
            ALONG_BEND
        } else {
            ALONG_SPAN
        };
        return (1..count).map(|i| i as f64 / count as f64).collect();
    };
    let [inner, outer] = [index, index + 1].map(|i| wing.stations()[i].chord);
    let whole = if outer <= inner {
        [0.0, 1.0]
    } else {
        [1.0, 0.0]
    };
    let [from, to] = arc.unwrap_or(whole);
    let (first, last) = (from.asin(), to.asin());
    (1..ALONG_BEND)
        .map(|i| {
            let angle = first + i as f64 / ALONG_BEND as f64 * (last - first);
            (angle.sin() - from) / (to - from)
        })
        .collect()
}

/// Round the panel `index`, closed: the upper line of its inner section to
/// the trailing edge, along that, the outer section back, and the leading
/// edge.
fn panel_line(wing: &Wing, index: usize) -> Vec<[f64; 3]> {
    let panel = &wing.panels()[index];
    let (start, end) = (panel.start, panel.end);
    let shares = span_shares(wing, index);
    let edge = |share: &f64, ratio: f64| wing.at(start + share * (end - start), ratio).upper;
    let mut line: Vec<[f64; 3]> = chord_ratios()
        .map(|ratio| wing.at(start, ratio).upper)
        .collect();
    line.extend(shares.iter().map(|share| edge(share, 1.0)));
    line.extend(chord_ratios().rev().map(|ratio| wing.at(end, ratio).upper));
    line.extend(shares.iter().rev().map(|share| edge(share, 0.0)));
    line.extend(line.first().copied());
    line
}

/// A station's profile by its designation, or the name its file gives.
fn profile_name(station: &Station) -> Option<String> {
    station.profile.designation().or_else(|| {
        station
            .profile
            .file()
            .and_then(|file| file.name().map(str::to_owned))
    })
}

/// The wing's numbers, in mm, mm² and radians; its lines when `frame` says
/// where it is.
fn described(values: &WingDef<f64>, wing: &Wing, frame: Option<&SketchFrame>) -> Value {
    let halves = values.halves();
    let spec = wing.spec();
    let placed = |half: Half, line: &[[f64; 3]]| -> Option<Vec<[f64; 3]>> {
        frame.map(|frame| line.iter().map(|p| half.point(frame, *p)).collect())
    };
    let first = halves[0];
    let ids: Vec<String> = std::iter::once(StationId::Root.to_string())
        .chain(
            spec.panels
                .iter()
                .filter_map(|panel| SectionId::new(panel.number))
                .map(|id| id.to_string()),
        )
        .collect();
    let specs: Vec<&Station> = std::iter::once(&spec.root)
        .chain(spec.panels.iter().map(|panel| &panel.outer))
        .collect();
    let lines: Vec<Vec<[f64; 3]>> = wing
        .stations()
        .iter()
        .map(|station| section_line(wing, station.z))
        .collect();
    let stations: Vec<Value> = wing
        .stations()
        .iter()
        .enumerate()
        .map(|(i, place)| {
            let inner = i.checked_sub(1).map(|i| wing.stations()[i].incidence);
            json!({
                "id": ids[i],
                "name": specs[i].name,
                "at": place.z,
                "point": frame.map(|f| first.point(f, [place.x, place.y, place.z])),
                "chord": place.chord,
                "incidence_angle": place.incidence,
                "twist_angle": inner.map(|inner| place.incidence - inner),
                "profile": profile_name(specs[i]),
                "outline": placed(first, &lines[i]),
            })
        })
        .collect();
    let outlines: Vec<Vec<[f64; 3]>> = (0..wing.panels().len())
        .map(|i| panel_line(wing, i))
        .collect();
    let panels = |half: Half| -> Vec<Value> {
        wing.panels()
            .iter()
            .enumerate()
            .map(|(i, panel)| {
                json!({
                    "id": ids[i + 1],
                    "name": panel.name,
                    "start": panel.start,
                    "end": panel.end,
                    "chord_distribution": match spec.panels[i].chord_law {
                        ChordLaw::Linear | ChordLaw::Joined(_) => "linear",
                        ChordLaw::Elliptical { .. } => "elliptical",
                    },
                    "transition": match spec.panels[i].chord_law {
                        ChordLaw::Joined(Transition::Tangent) => "tangent",
                        ChordLaw::Joined(Transition::Smooth) => "smooth",
                        _ => "break",
                    },
                    "outline": placed(half, &outlines[i]),
                    "station": placed(half, &lines[i + 1]),
                })
            })
            .collect()
    };
    let count = halves.len() as f64;
    let mut info = json!({
        "half_span": wing.half_span(),
        "half_span_with_tip": wing.overall_half_span(),
        "wingspan": wing.overall_half_span() * count,
        "developed_half_span": wing.developed_half_span(),
        "developed_wingspan": wing.developed_half_span() * count,
        "planform_area": wing.planform_area() * count,
        "stations": stations,
        "panels": panels(first),
    });
    if values.symmetry == WingSymmetry::Both {
        info["mirrored_panels"] = json!(panels(halves[1]));
    }
    if let Some(alignment) = wing.tip_alignment() {
        info["tip_alignment"] = json!({
            "chord_ratio": alignment.ratio,
            "line": placed(first, &alignment.line),
            "end_point": frame.map(|frame| first.point(frame, alignment.end_point)),
        });
    }
    if let Some(winglet) = wing.winglet() {
        info["winglet"] = winglet_json(winglet, first, frame);
        if values.symmetry == WingSymmetry::Both {
            info["mirrored_winglet"] = winglet_json(winglet, halves[1], frame);
        }
    }
    info
}

/// A winglet's lengths and its stations with their own frames, on one half.
fn winglet_json(winglet: &Winglet, half: Half, frame: Option<&SketchFrame>) -> Value {
    let point = |at: [f64; 3]| frame.map(|frame| half.point(frame, at));
    let direction = |along: [f64; 3]| frame.map(|frame| half.direction(frame, along));
    let stations: Vec<Value> = winglet
        .stations
        .iter()
        .map(|station| {
            let outline: Option<Vec<[f64; 3]>> =
                station.outline.iter().map(|at| point(*at)).collect();
            json!({
                "along": station.along,
                "point": point(station.point),
                "x_axis": direction(station.x_axis),
                "y_axis": direction(station.y_axis),
                "normal": direction(station.normal),
                "chord": station.chord,
                "incidence_angle": station.incidence,
                "outline": outline,
            })
        })
        .collect();
    json!({
        "developed_length": winglet.developed_length,
        "junction_length": winglet.junction_length,
        "projected_span": winglet.projected_span,
        "projected_height": winglet.projected_height,
        "stations": stations,
    })
}
